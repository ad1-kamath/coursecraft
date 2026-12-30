//! Paragraph timing rows and their editor interactions.

use super::{
    ActiveDragContext, CachedTimelineObject, GROUP_INDENT, OBJECT_ROW_HEIGHT, RowGeometry,
    format_timeline_ms, group_drag_shift, nearest_cue_ms, select_timeline_row, shifted_ms,
};
use crate::Editor;
use coursecraft_course::{
    Object, ObjectKind, Sequence, bullet_paragraph_texts, even_paragraph_starts_ms,
    resolve_paragraph_start_ms,
};
use egui::{Align2, CornerRadius, CursorIcon, FontId, Key, Rect, Sense, Stroke, Ui, pos2};
use serde_json::{Value as Json, json};

impl From<&Object> for CachedTimelineObject {
    fn from(object: &Object) -> Self {
        let mut cached = Self {
            id: object.id.clone(),
            name: object.name.clone(),
            timing: object.timing,
            group: object.group.clone(),
            video_cues: match &object.kind {
                ObjectKind::Video { cues, .. } => cues.clone(),
                _ => Vec::new(),
            },
            media_src: match &object.kind {
                ObjectKind::Audio { src, .. } | ObjectKind::Video { src, .. } => Some(src.clone()),
                _ => None,
            },
            media_trim: match &object.kind {
                ObjectKind::Audio { trim, .. } | ObjectKind::Video { trim, .. } => *trim,
                _ => None,
            },
            media_cuts: match &object.kind {
                ObjectKind::Audio { cuts, .. } | ObjectKind::Video { cuts, .. } => cuts.clone(),
                _ => Vec::new(),
            },
            media_splits: match &object.kind {
                ObjectKind::Audio { splits, .. } | ObjectKind::Video { splits, .. } => {
                    splits.clone()
                }
                _ => Vec::new(),
            },
            media_map: object.clip_map(None),
            has_transcript: false,
            ..Self::default()
        };
        if let Some(entrance) = &object.entrance
            && entrance.sequence == Sequence::ByParagraph
            && object.kind.allows_paragraph_starts()
        {
            cached.by_paragraph_entrance = true;
            cached.entrance_duration_ms = entrance.duration_ms;
            if let Some(text) = object.kind.paragraph_animation_text() {
                cached.bullet_previews = bullet_paragraph_texts(&text);
                cached.bullet_previews.retain(|preview| !preview.is_empty());
                cached.bullet_preview_labels = cached
                    .bullet_previews
                    .iter()
                    .map(|preview| {
                        preview
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .chars()
                            .take(120)
                            .collect()
                    })
                    .collect();
            }
            let count = cached.bullet_previews.len();
            cached.bullet_starts_ms = if let Some(starts) = entrance.custom_paragraph_starts() {
                cached.has_custom_bullet_starts = true;
                let mut sorted = starts.to_vec();
                sorted.sort_unstable();
                (0..count)
                    .map(|index| resolve_paragraph_start_ms(&sorted, index, entrance.duration_ms))
                    .collect()
            } else {
                even_paragraph_starts_ms(count, entrance.duration_ms)
            };
        }
        cached
    }
}

impl CachedTimelineObject {
    pub(crate) fn bullet_end(&self, duration_ms: u32) -> u32 {
        self.timing.end_ms.unwrap_or(duration_ms).min(duration_ms)
    }

    pub(crate) fn bounded_bullet_starts(&self, duration_ms: u32) -> Vec<u32> {
        let len = self
            .bullet_end(duration_ms)
            .saturating_sub(self.timing.start_ms);
        self.bullet_starts_ms
            .iter()
            .map(|&start| start.min(len))
            .collect()
    }

    /// `starts` with paragraph `part` moved to `offset`, kept inside the object's time on
    /// screen. Paragraphs it reaches are pushed along with it, so the order stays; the others
    /// stay where they are.
    pub(crate) fn push_bullets(
        &self,
        starts: &[u32],
        part: usize,
        offset: u32,
        duration: u32,
    ) -> Vec<u32> {
        let len = self
            .bullet_end(duration)
            .saturating_sub(self.timing.start_ms);
        let offset = offset.min(len);
        starts
            .iter()
            .enumerate()
            .map(|(i, &start)| match i.cmp(&part) {
                std::cmp::Ordering::Less => start.min(offset),
                std::cmp::Ordering::Equal => offset,
                std::cmp::Ordering::Greater => start.max(offset),
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BulletDragState {
    object_id: String,
    part: usize,
    /// Every paragraph's start when the drag began.
    starts: Vec<u32>,
    /// Every paragraph's start as the drag leaves them.
    preview: Vec<u32>,
    pointer_x: f32,
}

pub(crate) fn command_params(slide: &str, object: &str, starts: Option<&[u32]>) -> Json {
    json!({"slide": slide, "object": object, "starts_ms": starts})
}

pub(crate) fn set_bullet(
    editor: &mut Editor,
    object: &CachedTimelineObject,
    part: usize,
    offset: u32,
) {
    // A locked object never moves, whatever path asked to retime a bullet.
    let locked = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|slide| slide.object(&object.id))
        .is_some_and(|(obj, _)| obj.locked);
    if locked {
        return;
    }
    let duration_ms = editor.ui.timeline.duration_ms;
    let before = object.bounded_bullet_starts(duration_ms);
    let starts = object.push_bullets(&before, part, offset, duration_ms);
    if starts != before {
        editor.run(
            "object.set_paragraph_starts",
            command_params(&editor.selection.slide, &object.id, Some(&starts)),
        );
    }
}

pub(crate) fn handle_bullet_shortcuts(editor: &mut Editor, ui: &Ui) {
    if !editor.timeline_visible() {
        return;
    }
    let tl = &mut editor.ui.timeline;
    if tl.bullet_drag.is_some()
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
    {
        tl.bullet_drag = None;
        return;
    }
    if egui::Popup::is_any_open(ui.ctx()) || !tl.focused {
        return;
    }
    let focused_is_bullet = tl
        .bullet_focus_id
        .is_some_and(|id| ui.memory(|m| m.has_focus(id)));
    if !focused_is_bullet
        && (ui.ctx().egui_wants_keyboard_input() || ui.memory(|m| m.focused().is_some()))
    {
        return;
    }
    if focused_is_bullet && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::C)) {
        crate::timeline_menu::add_cue_at_playhead(editor);
        return;
    }
    if tl.bullet_drag.is_some() {
        return;
    }
    tl.sync(
        &editor.session.course,
        &editor.selection,
        editor.session.revision,
    );
    let Some((id, part)) = &tl.focused_bullet else {
        return;
    };
    if !tl.expanded_bullets.contains(id) {
        return;
    }
    let objects = std::sync::Arc::clone(&tl.cached_objects);
    let Some(object) = objects.iter().find(|object| &object.id == id) else {
        return;
    };
    if !object.by_paragraph_entrance {
        return;
    }
    if let Some(group) = object.group.as_deref()
        && tl.collapsed_groups.contains(group)
        && objects
            .iter()
            .filter(|other| other.group.as_deref() == Some(group))
            .count()
            >= 2
    {
        return;
    }
    let Some(&start) = object.bullet_starts_ms.get(*part) else {
        return;
    };
    let start = start.min(
        object
            .bullet_end(tl.duration_ms)
            .saturating_sub(object.timing.start_ms),
    );
    let part = *part;
    let nudge = ui.input_mut(|input| {
        let (key, modifiers) = input.events.iter().find_map(|event| match event {
            egui::Event::Key {
                key: key @ (Key::ArrowLeft | Key::ArrowRight),
                pressed: true,
                modifiers,
                ..
            } if *modifiers == egui::Modifiers::NONE || *modifiers == egui::Modifiers::SHIFT => {
                Some((*key, *modifiers))
            }
            _ => None,
        })?;
        input.consume_key(modifiers, key);
        let step = if modifiers.shift { 10 } else { 100 };
        Some(if key == Key::ArrowLeft {
            start.saturating_sub(step)
        } else {
            start.saturating_add(step)
        })
    });
    if let Some(offset) = nudge {
        // Egui queues directional focus navigation before the editor consumes keys.
        ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
        set_bullet(editor, object, part, offset);
    }
}

pub(super) fn handle_drag(
    editor: &mut Editor,
    ui: &Ui,
    objects: &[CachedTimelineObject],
    ctx: &ActiveDragContext<'_>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let Some(mut drag) = editor.ui.timeline.bullet_drag.take() else {
        return;
    };
    let Some(object) = objects.iter().find(|o| o.id == drag.object_id) else {
        return;
    };
    let Some(&original) = drag.starts.get(drag.part) else {
        return;
    };
    let (pointer, down, shift, escape) = ui.input(|i| {
        (
            i.pointer.interact_pos(),
            i.pointer.primary_down(),
            i.modifiers.shift,
            i.key_pressed(Key::Escape),
        )
    });
    if escape {
        return;
    }
    if let Some(pos) = pointer {
        let delta =
            ((pos.x - drag.pointer_x) / ctx.track_width * ctx.duration_ms as f32).round() as i64;
        let start = object.timing.start_ms;
        let absolute = start.saturating_add(original);
        let step = if shift { 10 } else { 100 };
        let mut target = i64::from(absolute).saturating_add(delta / step * step);
        if !shift {
            let raw = i64::from(absolute).saturating_add(delta);
            let x = ctx.track_x + raw as f32 / ctx.duration_ms as f32 * ctx.track_width;
            let mut snaps = ctx.cue_ms.to_vec();
            snaps.extend_from_slice(ctx.word_snap_ms);
            snaps.push(editor.ui.timeline.playhead_ms);
            for other in objects.iter().filter(|other| other.id != object.id) {
                snaps.extend([other.timing.start_ms, other.bullet_end(ctx.duration_ms)]);
            }
            if let Some(snap) =
                nearest_cue_ms(x, ctx.track_x, ctx.track_width, ctx.duration_ms, &snaps)
            {
                if down {
                    editor.ui.timeline.active_snap_ms = Some(snap);
                }
                target = i64::from(snap);
            }
        }
        let offset = target
            .saturating_sub(i64::from(start))
            .clamp(0, i64::from(u32::MAX)) as u32;
        drag.preview = object.push_bullets(&drag.starts, drag.part, offset, ctx.duration_ms);
    }
    if down {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        editor.ui.timeline.bullet_drag = Some(drag);
    } else if drag.preview != drag.starts {
        actions.push((
            "object.set_paragraph_starts",
            command_params(ctx.slide_id, &drag.object_id, Some(&drag.preview)),
        ));
    }
}

pub(super) fn render_toggle(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    object: &CachedTimelineObject,
    rect: Rect,
) {
    let tl = &mut editor.ui.timeline;
    let expanded = tl.expanded_bullets.contains(&object.id);
    let (label, icon) = if expanded {
        (tl!("Collapse bullets"), coursecraft_render::Icon::CaretDown)
    } else {
        (tl!("Expand bullets"), coursecraft_render::Icon::CaretRight)
    };
    let response = ui
        .interact(
            rect,
            ui.scope_id().with("bullet_toggle").with(&object.id),
            Sense::click(),
        )
        .on_hover_text(label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_expanded(expanded));
    let p = coursecraft_render::palette(ui.ctx());
    let radius = CornerRadius::same(4);
    if response.hovered() {
        painter.rect_filled(rect.shrink(2.0), radius, p.hover);
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon.codepoint().to_string(),
        FontId::new(12.0, egui::FontFamily::Name("phosphor".into())),
        p.text,
    );
    crate::widgets::paint_focus_ring(ui, rect, radius, &response);
    let response = crate::widgets::with_pointer(response, true);
    tl.bullet_toggle_rects.insert(object.id.clone(), rect);
    if response.clicked() {
        if expanded {
            tl.expanded_bullets.remove(&object.id);
            if tl
                .focused_bullet
                .as_ref()
                .is_some_and(|(id, _)| id == &object.id)
            {
                tl.clear_bullet_focus(ui.ctx());
            }
        } else {
            tl.expanded_bullets.insert(object.id.clone());
        }
        ui.ctx().request_repaint();
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_row(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    bar_painter: &egui::Painter,
    objects: &[CachedTimelineObject],
    object: &CachedTimelineObject,
    part: usize,
    indented: bool,
    y: f32,
    g: &RowGeometry,
) {
    let (Some(preview), Some(&offset)) = (
        object.bullet_previews.get(part),
        object.bullet_starts_ms.get(part),
    ) else {
        return;
    };
    let p = coursecraft_render::palette(ui.ctx());
    let row = Rect::from_min_max(
        pos2(g.total_area.left(), y),
        pos2(g.total_area.right(), y + OBJECT_ROW_HEIGHT),
    );
    let key = (object.id.clone(), part);
    let row_id = ui.scope_id().with("bullet_row").with(&key);
    let response = ui.interact(row, row_id, Sense::click());
    let selected = editor.selection.contains(&object.id);
    painter.rect_filled(
        row,
        CornerRadius::ZERO,
        if selected { p.accent_subtle } else { p.panel },
    );
    painter.line_segment(
        [row.left_bottom(), row.right_bottom()],
        Stroke::new(1.0, p.border),
    );
    let shift = group_drag_shift(editor, &object.id);
    let tl = &mut editor.ui.timeline;
    let (start, end) = tl
        .active_drag
        .as_ref()
        .filter(|drag| drag.object_id == object.id)
        .map_or_else(
            || {
                (
                    shifted_ms(object.timing.start_ms, shift),
                    object
                        .timing
                        .end_ms
                        .map_or(g.duration_ms, |end| shifted_ms(end, shift)),
                )
            },
            |drag| {
                (
                    drag.current_start_ms,
                    drag.current_end_ms.unwrap_or(g.duration_ms),
                )
            },
        );
    let offset = tl
        .bullet_drag
        .as_ref()
        .filter(|drag| drag.object_id == object.id)
        .and_then(|drag| drag.preview.get(part).copied())
        .unwrap_or(offset);
    let x = |ms: u32| g.track_rect.left() + ms as f32 / g.duration_ms as f32 * g.track_width;
    let end = end.min(g.duration_ms);
    let absolute = start.saturating_add(offset).min(end);
    // A start at the object's end still needs a reachable handle.
    let bar = Rect::from_min_max(
        pos2(
            x(absolute).min(x(end) - 6.0).max(g.track_rect.left()),
            y + 7.0,
        ),
        pos2(x(end).max(g.track_rect.left() + 6.0), y + 21.0),
    );
    let hit = Rect::from_min_max(
        pos2((bar.right() - 24.0).min(bar.left()), y + 2.0),
        pos2(bar.right(), y + OBJECT_ROW_HEIGHT - 2.0),
    )
    .intersect(g.visible_track);
    let bar_response = ui.interact(hit, row_id.with("start"), Sense::click_and_drag());
    let label = craft_i18n::fmt(
        tl!("Bullet {number} start time"),
        &[("number", &(part + 1).to_string())],
    );
    bar_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    ui.ctx()
        .accesskit_node_builder(bar_response.id, |node| node.set_description(preview));
    let pointer_released = ui.input(|i| i.pointer.primary_released());
    let pointer_activated = ((response.clicked() || bar_response.clicked()) && pointer_released)
        || bar_response.drag_started();
    if pointer_activated {
        if let Some(old_id) = tl.bullet_focus_id.take() {
            ui.memory_mut(|m| m.surrender_focus(old_id));
        }
        tl.focused = true;
        tl.focused_bullet = Some(key.clone());
        tl.media_selection = None;
        tl.media_focus = None;
        tl.media_focus_id = None;
        tl.media_key_burst = None;
    }
    if bar_response.has_focus() && !pointer_activated {
        tl.focused = true;
        tl.focused_bullet = Some(key.clone());
        tl.media_selection = None;
        tl.media_focus = None;
        tl.media_focus_id = None;
        tl.media_key_burst = None;
        tl.bullet_focus_id = Some(bar_response.id);
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                bar_response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
    }
    if bar_response.drag_started()
        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
    {
        let starts = object.bounded_bullet_starts(g.duration_ms);
        tl.bullet_drag = Some(BulletDragState {
            object_id: object.id.clone(),
            part,
            preview: starts.clone(),
            starts,
            pointer_x: origin.x,
        });
        ui.ctx().request_repaint();
    }
    let is_active_bullet = tl.focused
        && tl.focused_bullet.as_ref() == Some(&key)
        && ui.memory(|m| m.focused().is_none());
    tl.bullet_row_rects.insert(key.clone(), row);
    if hit.is_positive() {
        tl.bullet_bar_rects.insert(key, hit);
        let radius = CornerRadius::same(3);
        bar_painter.rect_filled(bar, radius, p.accent);
        if bar_response.has_focus() {
            crate::widgets::paint_focus_ring(ui, hit, radius, &bar_response);
        } else if is_active_bullet {
            bar_painter.rect_stroke(
                hit.expand(1.0),
                CornerRadius::same(4),
                Stroke::new(2.0, p.accent_text),
                egui::StrokeKind::Outside,
            );
        }
    }
    if response.clicked() || bar_response.clicked() || bar_response.drag_started() {
        select_timeline_row(editor, objects, &object.id, g.modifiers);
    }
    let text_x = row.left() + GROUP_INDENT + if indented { GROUP_INDENT } else { 0.0 } + 24.0;
    let preview_label = object
        .bullet_preview_labels
        .get(part)
        .cloned()
        .unwrap_or_default();
    coursecraft_render::ensure_family_coverage(
        painter.ctx(),
        &egui::FontFamily::Proportional,
        &preview_label,
    );
    let mut job = egui::text::LayoutJob::simple_singleline(
        preview_label,
        FontId::proportional(12.0),
        p.text_secondary,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(
        (g.visible_track.left() - text_x - 6.0).max(0.0),
    );
    let galley = painter.layout_job(job);
    painter.galley(
        pos2(text_x, row.center().y - galley.size().y * 0.5),
        galley,
        p.text_secondary,
    );
    response
        .on_hover_ui(|ui| {
            ui.label(preview);
        })
        .container_context_menu(|ui| {
            crate::timeline_menu::show_bullet_menu(editor, ui, object, part);
        });
    let bullet_menu_active = is_active_bullet && !ui.ctx().egui_wants_keyboard_input();
    crate::timeline_menu::keyboard_menu(ui, &bar_response, bullet_menu_active, |ui| {
        crate::timeline_menu::show_bullet_menu(editor, ui, object, part);
    });
    bar_response
        .on_hover_cursor(CursorIcon::ResizeHorizontal)
        .on_hover_text(format_timeline_ms(absolute));
}
