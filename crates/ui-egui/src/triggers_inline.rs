//! Inline value editing in the Triggers panel list (M95 T3).
//!
//! Lays out each trigger row's sentence as an action line, a "When ..." line and, with a
//! condition, an "If ..." line, and makes each value token clickable to open an
//! anchored inline picker that dispatches `trigger.update` in one undo step.

#[cfg(test)]
use crate::triggers::render_trigger;
use crate::triggers::{
    RenderedArg, RenderedText, TriggersState, all_interactive_groups, all_objects,
    available_states_for_state_change_event, available_states_for_target, describe_condition,
    fmt_rendered, is_marker_object, is_media_object, layer_name, media_object_label,
    media_object_name, object_label, object_name, render_action, render_event, resolve_var_kind,
    scene_title_or_id, slide_label, slide_timer_remaining_vars, slide_title_or_id, trigger_params,
};
use coursecraft_course::{
    Action, BACKGROUND_AUDIO_ID, BUILTINS, Course, Event, ObjectKind, Slide, SlideTarget,
    TimelineTarget, Trigger, Value, ValueKind, ValueSource, VarOp,
};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    CornerRadius, CursorIcon, Frame, Id, Key, Margin, Order, Pos2, Rect, ScrollArea, Sense, Stroke,
    TextEdit, Ui,
};
use serde_json::Value as Json;
use std::ops::Range;

/// Which slot in a trigger a clickable inline token represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InlineSlotKind {
    ActionObject,
    EventObject,
    EventSecondObject,
    ActionState,
    EventState,
    ActionLayer,
    EventLayer,
    ActionSlide,
    ActionVariable,
    EventVariable,
    ActionValue,
}

/// A clickable value span inside a trigger's rendered description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineSpan {
    pub slot_index: usize,
    pub kind: InlineSlotKind,
    /// Character range (Unicode scalar indices for `CCursor::new`) inside `desc`.
    pub char_range: Range<usize>,
    /// Byte range inside `desc` for slicing.
    pub byte_range: Range<usize>,
    pub missing: bool,
    pub current_label: String,
}

/// State of the open anchored inline picker popup.
#[derive(Debug, Clone, PartialEq)]
pub struct InlinePickerState {
    pub owner_key: String,
    pub opened_revision: u64,
    pub trigger_index: usize,
    pub slot: InlineSlotKind,
    pub anchor: Rect,
    pub text_buf: String,
    pub num_buf: String,
    pub error: Option<String>,
    pub just_opened: bool,
}

pub(crate) fn is_valid_timer_target(slide: &Slide, id: &str) -> bool {
    all_objects(slide)
        .into_iter()
        .any(|o| o.id == id && matches!(o.kind, ObjectKind::Timer { .. }))
}

pub(crate) fn is_valid_media_target(slide: &Slide, course: Option<&Course>, id: &str) -> bool {
    (id == BACKGROUND_AUDIO_ID && course.is_some_and(|c| c.background_audio.is_some()))
        || all_objects(slide)
            .into_iter()
            .any(|o| o.id == id && is_media_object(o))
}

pub(crate) fn is_valid_video_with_cues(slide: &Slide, id: &str) -> bool {
    slide
        .object(id)
        .is_some_and(|(o, _)| matches!(&o.kind, ObjectKind::Video { cues, .. } if !cues.is_empty()))
}

pub(crate) fn is_valid_marker_target(slide: &Slide, id: &str) -> bool {
    all_objects(slide)
        .into_iter()
        .any(|o| o.id == id && is_marker_object(o))
}

pub(crate) fn is_valid_object_or_group(slide: &Slide, id: &str) -> bool {
    slide.object(id).is_some() || slide.interactive_group(id).is_some()
}

/// Extract clickable inline value spans from `desc` for `trigger`.
///
/// Spans are recorded directly from `{placeholder}` positions while formatting
/// the localized trigger template, so translations can freely reorder words and
/// clauses without breaking inline editing.
#[cfg(test)]
#[must_use]
pub fn extract_inline_spans(
    trigger: &Trigger,
    slide: &Slide,
    course: &Course,
    desc: &str,
) -> Vec<InlineSpan> {
    let rendered = render_trigger(trigger, slide, Some(course));
    if rendered.text != desc {
        return Vec::new();
    }
    rendered
        .spans
        .into_iter()
        .enumerate()
        .filter_map(|(slot_index, sp)| {
            let needle = desc.get(sp.byte_range.clone())?;
            let char_start = desc.get(..sp.byte_range.start)?.chars().count();
            let char_end = char_start + needle.chars().count();
            Some(InlineSpan {
                slot_index,
                kind: sp.kind,
                char_range: char_start..char_end,
                byte_range: sp.byte_range,
                missing: sp.missing,
                current_label: needle.to_owned(),
            })
        })
        .collect()
}

fn span_line_rects(
    galley: &egui::Galley,
    origin: Pos2,
    clip_rect: Rect,
    clip_right: f32,
    char_start: usize,
    char_end: usize,
) -> Vec<Rect> {
    let mut rects = Vec::new();
    let mut row_char_start = 0usize;
    for placed in &galley.rows {
        let row_chars = placed.row.glyphs.len();
        let row_char_end = row_char_start + row_chars;
        let overlap_start = char_start.max(row_char_start);
        let overlap_end = char_end.min(row_char_end);
        if overlap_start < overlap_end {
            let row_rect = placed.rect().translate(origin.to_vec2());
            // Use the shaped glyphs' actual visual positions so RTL runs inside LTR lines,
            // LTR runs inside RTL lines, and mixed-direction names all get click areas.
            let lo = overlap_start - row_char_start;
            let hi = overlap_end - row_char_start;
            let mut intervals: Vec<(f32, f32)> = Vec::new();
            for g in placed.row.glyphs.iter().take(hi).skip(lo) {
                let x0 = origin.x + placed.pos.x + g.pos.x;
                let x1 = x0 + g.advance_width.max(0.0);
                if x1 > x0 {
                    intervals.push((x0, x1));
                }
            }
            intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut merged: Vec<(f32, f32)> = Vec::new();
            for (x0, x1) in intervals {
                if let Some(last) = merged.last_mut()
                    && x0 <= last.1 + 1.0
                {
                    last.1 = last.1.max(x1);
                } else {
                    merged.push((x0, x1));
                }
            }
            for (left, right) in merged {
                let right = right.min(clip_right);
                if right - left >= 3.0 && left < clip_right - 4.0 {
                    let rect = Rect::from_min_max(
                        Pos2::new(left, row_rect.min.y),
                        Pos2::new(right, row_rect.max.y),
                    )
                    .intersect(clip_rect);
                    if rect.is_positive() && rect.width() >= 3.0 && rect.height() >= 3.0 {
                        rects.push(rect);
                    }
                }
            }
        }
        row_char_start += row_chars + usize::from(placed.ends_with_newline);
    }
    rects
}

/// How far the event and condition lines stand in from the action.
const SUB_LINE_INDENT: f32 = coursecraft_render::SPACE_LG;
/// Room between the action, event and condition lines.
const LINE_GAP: f32 = 1.0;

/// One of a trigger's lines: its laid out text and the clickable spans in it.
struct DescriptionLine {
    galley: std::sync::Arc<egui::Galley>,
    offset: egui::Vec2,
    /// Index into [`TriggerDescription::spans`] and the characters of `galley` it covers.
    tokens: Vec<(usize, Range<usize>)>,
}

/// A trigger's sentence laid out for a row: the action on top, "When ..." below it, then
/// "If ..." when it has a condition. Every line wraps; nothing is cut.
pub(crate) struct TriggerDescription {
    lines: Vec<DescriptionLine>,
    spans: Vec<InlineSpan>,
    height: f32,
    width: f32,
}

impl TriggerDescription {
    pub(crate) fn height(&self) -> f32 {
        self.height
    }

    /// The height of the first line of text, for what stands beside it.
    pub(crate) fn first_line_height(&self) -> f32 {
        self.lines
            .first()
            .and_then(|line| line.galley.rows.first())
            .map_or(0.0, |row| row.size.y)
    }
}

/// Lay out `trig`'s sentence in lines at most `width` wide.
///
/// Uses the localized template renderers (`render_action`, `render_event`,
/// `describe_condition`) directly so translations can reorder words freely
/// while keeping every clickable token range exact.
pub(crate) fn layout_trigger_description(
    ui: &Ui,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    _desc: &str,
    width: f32,
    p: &coursecraft_render::Palette,
) -> TriggerDescription {
    let strong = if trig.disabled {
        p.text_tertiary
    } else {
        ui.visuals().strong_text_color()
    };
    let secondary = if trig.disabled {
        p.text_tertiary
    } else {
        p.text_secondary
    };

    let action_rendered = render_action(&trig.action, slide, Some(course));
    let event_inner = render_event(&trig.when, slide, Some(course));
    let event_rendered = fmt_rendered(
        "When {event}",
        &[("event", RenderedArg::Nested(&event_inner))],
    );
    let mut sources: Vec<(RenderedText, egui::Color32, f32)> = vec![
        (action_rendered, strong, 0.0),
        (event_rendered, secondary, SUB_LINE_INDENT),
    ];
    if let Some(cond) = &trig.condition {
        let cond_text = describe_condition(cond, slide);
        let cond_rendered = fmt_rendered(
            "If {condition}",
            &[("condition", RenderedArg::Text(&cond_text))],
        );
        sources.push((cond_rendered, secondary, SUB_LINE_INDENT));
    }

    let font_id = egui::TextStyle::Body.resolve(ui.style());
    let line_height = coursecraft_render::ui_line_height(ui.ctx(), font_id.size);
    let rtl = crate::i18n::is_rtl();
    let mut spans = Vec::new();
    let mut lines = Vec::with_capacity(sources.len());
    let mut y = 0.0;

    for (rendered, base_color, indent) in sources {
        let plain = TextFormat {
            font_id: font_id.clone(),
            color: base_color,
            line_height,
            ..Default::default()
        };
        let mut job = LayoutJob {
            wrap: TextWrapping::wrap_at_width((width - indent).max(24.0)),
            halign: if rtl {
                egui::Align::Max
            } else {
                egui::Align::Min
            },
            ..Default::default()
        };
        let text = &rendered.text;
        let mut tokens = Vec::new();
        let mut byte_cursor = 0usize;
        let mut char_cursor = 0usize;

        for sp in &rendered.spans {
            if sp.byte_range.start < byte_cursor || sp.byte_range.end > text.len() {
                continue;
            }
            let (Some(between), Some(tok)) = (
                text.get(byte_cursor..sp.byte_range.start),
                text.get(sp.byte_range.clone()),
            ) else {
                continue;
            };
            job.append(between, 0.0, plain.clone());
            char_cursor += between.chars().count();
            let color = if sp.missing {
                p.danger
            } else if trig.disabled {
                p.text_secondary
            } else {
                p.accent_text
            };
            // Paint the underline directly from the baseline after layout so
            // extra inter-line spacing never pushes it down (epaint's built-in
            // underline sits at the bottom of `line_height`).
            job.append(
                tok,
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color,
                    line_height,
                    ..Default::default()
                },
            );
            let char_count = tok.chars().count();
            let char_range = char_cursor..char_cursor + char_count;
            let span_index = spans.len();
            spans.push(InlineSpan {
                slot_index: span_index,
                kind: sp.kind,
                char_range: char_range.clone(),
                byte_range: sp.byte_range.clone(),
                missing: sp.missing,
                current_label: tok.to_owned(),
            });
            tokens.push((span_index, char_range));
            char_cursor += char_count;
            byte_cursor = sp.byte_range.end;
        }
        job.append(text.get(byte_cursor..).unwrap_or_default(), 0.0, plain);

        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let height = galley.size().y;
        lines.push(DescriptionLine {
            galley,
            offset: egui::vec2(indent, y),
            tokens,
        });
        y += height + LINE_GAP;
    }

    TriggerDescription {
        lines,
        spans,
        height: (y - LINE_GAP).max(0.0),
        width,
    }
}

/// Compute the pixel-snapped underline Y coordinate below every glyph in `rect`,
/// anchored to Inter's baseline descent and pushed below any CJK fallback glyphs.
fn fragment_underline_y(
    galley: &egui::Galley,
    galley_origin: Pos2,
    rect: Rect,
    base_row_h: f32,
    ppp: f32,
) -> Option<f32> {
    let placed = galley.rows.iter().find(|r| {
        let rr = r.rect().translate(galley_origin.to_vec2());
        rect.center().y >= rr.min.y - 0.5 && rect.center().y <= rr.max.y + 0.5
    })?;
    let ref_glyph = placed.row.glyphs.first()?;
    let row_y = galley_origin.y + placed.pos.y;
    let baseline_y =
        row_y + ref_glyph.font_ascent + 0.5 * (ref_glyph.line_height - ref_glyph.font_height);
    let mut y = baseline_y + (base_row_h - ref_glyph.font_ascent).max(2.0);
    for g in &placed.row.glyphs {
        let gx0 = galley_origin.x + placed.pos.x + g.pos.x;
        let gx1 = gx0 + g.advance_width;
        if gx1 < rect.min.x - 0.5 || gx0 > rect.max.x + 0.5 {
            continue;
        }
        if g.font_face_align == egui::epaint::text::FallbackAlign::Center
            && g.uv_rect.size.y > 0.0
            && g.uv_rect.offset.y.is_finite()
            && g.uv_rect.size.y.is_finite()
        {
            let g_bottom = row_y + g.pos.y + g.uv_rect.offset.y + g.uv_rect.size.y;
            y = y.max(g_bottom + 0.5);
        }
    }
    // Match epaint's `Stroke::round_center_to_pixel` (half-pixel center at 1px).
    Some(((y * ppp).floor() + 0.5) / ppp)
}

/// Paint `layout` with its top-left corner at `origin` (or right-aligned inside
/// `origin.x..origin.x + layout.width` in RTL) and handle clicks on its values:
/// a click opens the inline picker (Shift and Ctrl clicks go to the row, for
/// multi-select) and a double click opens the trigger editor.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_trigger_description(
    ui: &Ui,
    layout: &TriggerDescription,
    origin: Pos2,
    triggers_state: &mut TriggersState,
    owner_key: &str,
    revision: u64,
    idx: usize,
    trig: &Trigger,
    form_open: bool,
    drag_moved_now: bool,
    p: &coursecraft_render::Palette,
    open_editor_for_row: &mut bool,
) {
    let no_mod_keys = ui.input(|i| !i.modifiers.shift && !i.modifiers.command);
    let rtl = crate::i18n::is_rtl();
    let font_id = egui::TextStyle::Body.resolve(ui.style());
    let base_row_h = ui.fonts_mut(|f| f.row_height(&font_id));
    let ppp = ui.ctx().pixels_per_point();

    for line in &layout.lines {
        let max_w = (layout.width - line.offset.x).max(24.0);
        // When `halign == Align::Max`, egui lays out rows left of `origin.x`
        // (`galley.rect.max.x == 0`). If a line has no strong RTL char (e.g. an ASCII
        // fallback or variable name), align its actual row right edge to `line_right`.
        let line_origin = if rtl {
            let line_right = origin.x + layout.width - line.offset.x;
            let row_max_x = line
                .galley
                .rows
                .iter()
                .map(|r| r.rect().max.x)
                .fold(f32::NEG_INFINITY, f32::max);
            let align_shift = if row_max_x.is_finite() {
                -row_max_x
            } else {
                0.0
            };
            Pos2::new(line_right + align_shift, origin.y + line.offset.y)
        } else {
            origin + line.offset
        };
        let clip_right = if rtl {
            line_origin.x
        } else {
            line_origin.x + max_w
        };
        ui.painter()
            .galley(line_origin, line.galley.clone(), p.text_secondary);

        for (index, chars) in &line.tokens {
            let Some(span) = layout.spans.get(*index) else {
                continue;
            };
            let color = if span.missing {
                p.danger
            } else if trig.disabled {
                p.text_secondary
            } else {
                p.accent_text
            };
            let underline_color = if span.missing {
                p.danger
            } else {
                color.gamma_multiply(0.55)
            };
            let rects = span_line_rects(
                &line.galley,
                line_origin,
                ui.clip_rect(),
                clip_right,
                chars.start,
                chars.end,
            );
            let underline_stroke = Stroke::new(1.0, underline_color);
            for rect in &rects {
                if let Some(y) =
                    fragment_underline_y(&line.galley, line_origin, *rect, base_row_h, ppp)
                {
                    ui.painter().line_segment(
                        [Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y)],
                        underline_stroke,
                    );
                }
            }
            let Some(&first) = rects.first() else {
                continue;
            };
            triggers_state
                .inline_token_rects
                .insert((idx, span.slot_index), first);
            triggers_state
                .inline_token_kinds
                .insert((idx, span.slot_index), span.kind);
            if !no_mod_keys {
                continue;
            }

            let mut hovered_any = false;
            let mut clicked_rect = None;
            let mut double_clicked = false;
            for (line_i, token_rect) in rects.iter().enumerate() {
                let token_id = ui
                    .scope_id()
                    .with(("inline_tok", idx, span.slot_index, line_i));
                let token_resp = ui
                    .interact(*token_rect, token_id, Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if token_resp.hovered() {
                    hovered_any = true;
                }
                if span.missing {
                    token_resp
                        .clone()
                        .on_hover_text(crate::tl!("Missing target — click to choose a valid one"));
                }
                if token_resp.double_clicked() {
                    double_clicked = true;
                } else if token_resp.clicked() && !form_open && !drag_moved_now {
                    clicked_rect = Some(*token_rect);
                }
            }
            if hovered_any {
                let stroke_color = if span.missing { p.danger } else { p.accent };
                for token_rect in &rects {
                    let y = fragment_underline_y(
                        &line.galley,
                        line_origin,
                        *token_rect,
                        base_row_h,
                        ppp,
                    )
                    .unwrap_or(token_rect.max.y - 1.0);
                    ui.painter().line_segment(
                        [
                            Pos2::new(token_rect.min.x, y),
                            Pos2::new(token_rect.max.x, y),
                        ],
                        Stroke::new(1.5, stroke_color),
                    );
                }
            }

            if double_clicked {
                triggers_state.inline_picker = None;
                *open_editor_for_row = true;
            } else if let Some(anchor) = clicked_rect {
                triggers_state.list_focused = true;
                triggers_state.selected_rows.clear();
                triggers_state.selected_rows.insert(idx);
                triggers_state.selection_anchor = Some(idx);
                triggers_state.selection_cursor = Some(idx);

                let (text_buf, num_buf) = initial_value_buffers(trig);
                triggers_state.inline_picker = Some(InlinePickerState {
                    owner_key: owner_key.to_owned(),
                    opened_revision: revision,
                    trigger_index: idx,
                    slot: span.kind,
                    anchor,
                    text_buf,
                    num_buf,
                    error: None,
                    just_opened: true,
                });
            }
        }
    }
}

fn initial_value_buffers(trig: &Trigger) -> (String, String) {
    if let Action::SetVariable {
        value: Some(ValueSource::Constant(v)),
        ..
    } = &trig.action
    {
        match v {
            Value::Text(t) => return (t.clone(), String::new()),
            Value::Number(n) => {
                let s = if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                };
                return (String::new(), s);
            }
            Value::Bool(_) => {}
        }
    }
    (String::new(), "1".to_owned())
}

/// Draw the anchored inline picker popup if open, and dispatch `trigger.update`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_inline_picker(
    ctx: &egui::Context,
    triggers_state: &mut TriggersState,
    owner_key: &str,
    revision: u64,
    slide: &Slide,
    course: &Course,
    triggers: &[Trigger],
    selected_layer: Option<&str>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let Some(mut picker) = triggers_state.inline_picker.take() else {
        return;
    };
    if picker.owner_key != owner_key
        || picker.opened_revision != revision
        || picker.trigger_index >= triggers.len()
    {
        return;
    }
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        return;
    }

    let trig = &triggers[picker.trigger_index];
    let p = coursecraft_render::palette(ctx);
    let frame = Frame::new()
        .fill(p.raised)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(coursecraft_render::RADIUS_MD as u8))
        .inner_margin(Margin::same(coursecraft_render::SPACE_SM as i8))
        .shadow(ctx.global_style().visuals.popup_shadow);

    let max_h = (ctx.content_rect().height() * 0.5).clamp(160.0, 320.0);
    let mut updated_trigger: Option<Trigger> = None;
    let mut close_picker = false;

    let screen = ctx.content_rect();
    let space_below = screen.max.y - picker.anchor.max.y;
    let space_above = picker.anchor.min.y - screen.min.y;
    let open_above = space_below < max_h.min(220.0) && space_above > space_below;
    let (pivot, fixed_pos) = if open_above {
        (
            egui::Align2::LEFT_BOTTOM,
            picker.anchor.left_top() - egui::vec2(0.0, 2.0),
        )
    } else {
        (
            egui::Align2::LEFT_TOP,
            picker.anchor.left_bottom() + egui::vec2(0.0, 2.0),
        )
    };

    if picker.just_opened {
        ctx.request_repaint();
    }
    let area_id = Id::NULL.with(("trigger_inline_picker", picker.trigger_index, picker.slot));
    let scroll_salt = (
        "trigger_inline_picker_scroll",
        picker.trigger_index,
        picker.slot,
    );

    let area_resp = egui::Area::new(area_id)
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(fixed_pos)
        .constrain(true)
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_min_width(200.0);
                ui.set_max_width(340.0);
                if picker.slot == InlineSlotKind::ActionValue {
                    render_picker_contents(
                        ui,
                        &mut picker,
                        trig,
                        slide,
                        course,
                        selected_layer,
                        &p,
                        &mut updated_trigger,
                        &mut close_picker,
                    );
                } else {
                    ScrollArea::vertical()
                        .id_salt(scroll_salt)
                        .max_height(max_h)
                        .show(ui, |ui| {
                            render_picker_contents(
                                ui,
                                &mut picker,
                                trig,
                                slide,
                                course,
                                selected_layer,
                                &p,
                                &mut updated_trigger,
                                &mut close_picker,
                            );
                        });
                }
            });
        });

    if let Some(updated) = updated_trigger {
        actions.push((
            "trigger.update",
            trigger_params(
                &slide.id,
                selected_layer,
                &updated,
                None,
                Some(picker.trigger_index),
            ),
        ));
        return;
    }
    if close_picker {
        return;
    }

    let clicked_outside = !picker.just_opened
        && ctx.input(|i| i.pointer.primary_pressed())
        && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|pos| {
            !area_resp.response.rect.contains(pos) && !picker.anchor.contains(pos)
        });
    if clicked_outside {
        return;
    }

    picker.just_opened = false;
    triggers_state.inline_picker = Some(picker);
}

fn missing_header(ui: &mut Ui, label: &str, p: &coursecraft_render::Palette) {
    let msg = craft_i18n::fmt(crate::tl!("{name} (missing)"), &[("name", label)]);
    ui.label(coursecraft_render::small(msg).color(p.danger));
    ui.separator();
}

#[allow(clippy::too_many_arguments)]
fn render_picker_contents(
    ui: &mut Ui,
    picker: &mut InlinePickerState,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    selected_layer: Option<&str>,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
    close_picker: &mut bool,
) {
    match picker.slot {
        InlineSlotKind::ActionObject
        | InlineSlotKind::EventObject
        | InlineSlotKind::EventSecondObject => {
            render_object_picker(ui, picker.slot, trig, slide, course, p, updated_trigger);
        }
        InlineSlotKind::ActionState => {
            render_action_state_picker(ui, trig, slide, p, updated_trigger);
        }
        InlineSlotKind::EventState => {
            render_event_state_picker(ui, trig, slide, p, updated_trigger);
        }
        InlineSlotKind::ActionLayer => {
            render_action_layer_picker(ui, trig, slide, selected_layer, p, updated_trigger);
        }
        InlineSlotKind::EventLayer => {
            render_event_layer_picker(ui, trig, slide, p, updated_trigger);
        }
        InlineSlotKind::ActionSlide => {
            render_slide_picker(ui, trig, slide, course, p, updated_trigger);
        }
        InlineSlotKind::ActionVariable => {
            render_action_variable_picker(ui, trig, slide, course, p, updated_trigger);
        }
        InlineSlotKind::EventVariable => {
            render_event_variable_picker(ui, trig, slide, course, p, updated_trigger);
        }
        InlineSlotKind::ActionValue => {
            render_value_picker(
                ui,
                picker,
                trig,
                slide,
                course,
                p,
                updated_trigger,
                close_picker,
            );
        }
    }
}

fn render_action_state_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    if let Action::ChangeState { object, state } = &trig.action {
        let states = available_states_for_target(slide, object);
        if !states.iter().any(|s| s == state) {
            missing_header(ui, &crate::states::state_label(state), p);
        }
        for s in states {
            if ui
                .selectable_label(*state == s, crate::states::state_label(&s))
                .clicked()
            {
                let mut next = trig.clone();
                next.action = Action::ChangeState {
                    object: object.clone(),
                    state: s,
                };
                *updated_trigger = Some(next);
            }
        }
    }
}

fn render_event_state_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    if let Event::StateChanges { object, to } = &trig.when {
        let states = available_states_for_state_change_event(slide, object);
        if let Some(st) = to
            && !states.iter().any(|s| s == st)
        {
            missing_header(ui, &crate::states::state_label(st), p);
        }
        if ui
            .selectable_label(to.is_none(), crate::tl!("Any state"))
            .clicked()
        {
            let mut next = trig.clone();
            next.when = Event::StateChanges {
                object: object.clone(),
                to: None,
            };
            *updated_trigger = Some(next);
        }
        for s in states {
            if ui
                .selectable_label(
                    to.as_deref() == Some(s.as_str()),
                    crate::states::state_label(&s),
                )
                .clicked()
            {
                let mut next = trig.clone();
                next.when = Event::StateChanges {
                    object: object.clone(),
                    to: Some(s),
                };
                *updated_trigger = Some(next);
            }
        }
    }
}

fn resolve_known_var_kind(var_name: &str, slide: &Slide, course: &Course) -> Option<ValueKind> {
    coursecraft_course::builtin_variable_kind(var_name)
        .or_else(|| {
            slide_timer_remaining_vars(slide)
                .iter()
                .any(|v| v == var_name)
                .then_some(ValueKind::Number)
        })
        .or_else(|| course.variable(var_name).map(|v| v.value.kind()))
}

fn is_set_var_compatible(
    op: VarOp,
    value: Option<&ValueSource>,
    target_kind: ValueKind,
    slide: &Slide,
    course: &Course,
) -> bool {
    match op {
        VarOp::Toggle => target_kind == ValueKind::Bool,
        VarOp::Assign => match value {
            Some(ValueSource::Constant(v)) => v.kind() == target_kind,
            Some(ValueSource::Variable { variable: src }) => {
                resolve_known_var_kind(src, slide, course) == Some(target_kind)
            }
            Some(ValueSource::Random { .. }) => target_kind == ValueKind::Number,
            None => false,
        },
        VarOp::Add | VarOp::Subtract | VarOp::Multiply | VarOp::Divide => {
            if target_kind != ValueKind::Number {
                return false;
            }
            match value {
                Some(ValueSource::Constant(Value::Number(n))) => {
                    n.is_finite() && (op != VarOp::Divide || *n != 0.0)
                }
                Some(ValueSource::Variable { variable: src }) => {
                    resolve_known_var_kind(src, slide, course) == Some(ValueKind::Number)
                }
                Some(ValueSource::Random { .. }) => true,
                _ => false,
            }
        }
    }
}

fn render_action_variable_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    if let Action::SetVariable {
        variable,
        op,
        value,
    } = &trig.action
    {
        if course.variable(variable).is_none() {
            missing_header(ui, variable, p);
        }
        if course.variables.is_empty() {
            ui.label(
                coursecraft_render::small(crate::tl!("No variables defined"))
                    .color(p.text_secondary),
            );
        }
        for v in &course.variables {
            if ui.selectable_label(*variable == v.name, &v.name).clicked() {
                let new_kind = v.value.kind();
                let mut next = trig.clone();
                let (next_op, next_val) =
                    if is_set_var_compatible(*op, value.as_ref(), new_kind, slide, course) {
                        (*op, value.clone())
                    } else {
                        let coerced = match new_kind {
                            ValueKind::Bool => Value::Bool(false),
                            ValueKind::Number => Value::Number(0.0),
                            ValueKind::Text => Value::Text(String::new()),
                        };
                        (VarOp::Assign, Some(ValueSource::Constant(coerced)))
                    };
                next.action = Action::SetVariable {
                    variable: v.name.clone(),
                    op: next_op,
                    value: next_val,
                };
                *updated_trigger = Some(next);
            }
        }
    }
}

fn render_event_variable_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    if let Event::VariableChanges { variable } = &trig.when {
        let timer_vars = slide_timer_remaining_vars(slide);
        let exists = course.variable(variable).is_some()
            || coursecraft_course::builtin_variable_kind(variable).is_some()
            || timer_vars.iter().any(|v| v == variable);
        if !exists {
            missing_header(ui, variable, p);
        }
        for v in &course.variables {
            if ui.selectable_label(*variable == v.name, &v.name).clicked() {
                let mut next = trig.clone();
                next.when = Event::VariableChanges {
                    variable: v.name.clone(),
                };
                *updated_trigger = Some(next);
            }
        }
        for tv in &timer_vars {
            if ui.selectable_label(variable == tv, tv).clicked() {
                let mut next = trig.clone();
                next.when = Event::VariableChanges {
                    variable: tv.clone(),
                };
                *updated_trigger = Some(next);
            }
        }
        for b in BUILTINS {
            let b_name = b.name();
            if ui.selectable_label(variable == b_name, b_name).clicked() {
                let mut next = trig.clone();
                next.when = Event::VariableChanges {
                    variable: b_name.to_owned(),
                };
                *updated_trigger = Some(next);
            }
        }
    }
}

/// Which of a slide's objects a picker offers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObjectFilter {
    AllWithGroups,
    ObjectsOnly,
    EmphasizeTargets,
    WithMotionPathsOnly,
    MediaWithBackground,
    VideoWithCuesOnly,
    MarkerOnly,
    TimerOnly,
    DraggableOnly,
}

/// The objects (and groups) `filter` lets through, as `(id, label)`.
pub(crate) fn collect_object_choices(
    slide: &Slide,
    course: &Course,
    filter: ObjectFilter,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    match filter {
        ObjectFilter::AllWithGroups => {
            for obj in all_objects(slide) {
                out.push((obj.id.clone(), object_label(slide, &obj.id)));
            }
            for grp in all_interactive_groups(slide) {
                out.push((grp.id.clone(), object_label(slide, &grp.id)));
            }
        }
        ObjectFilter::ObjectsOnly => {
            for obj in all_objects(slide) {
                out.push((obj.id.clone(), object_label(slide, &obj.id)));
            }
        }
        ObjectFilter::EmphasizeTargets => {
            for obj in all_objects(slide) {
                if !matches!(obj.kind, ObjectKind::Spotlight { .. }) {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
        ObjectFilter::WithMotionPathsOnly => {
            for obj in all_objects(slide) {
                if !obj.motion_paths.is_empty() {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
        ObjectFilter::MediaWithBackground => {
            for obj in all_objects(slide) {
                if is_media_object(obj) {
                    out.push((obj.id.clone(), media_object_label(slide, &obj.id)));
                }
            }
            if course.background_audio.is_some() {
                out.push((
                    BACKGROUND_AUDIO_ID.to_owned(),
                    media_object_label(slide, BACKGROUND_AUDIO_ID),
                ));
            }
        }
        ObjectFilter::VideoWithCuesOnly => {
            for obj in all_objects(slide) {
                if matches!(&obj.kind, ObjectKind::Video { cues, .. } if !cues.is_empty()) {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
        ObjectFilter::MarkerOnly => {
            for obj in all_objects(slide) {
                if is_marker_object(obj) {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
        ObjectFilter::TimerOnly => {
            for obj in all_objects(slide) {
                if matches!(obj.kind, ObjectKind::Timer { .. }) {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
        ObjectFilter::DraggableOnly => {
            for obj in all_objects(slide) {
                if obj.drag.is_some() {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
    }
    out
}

fn render_object_picker(
    ui: &mut Ui,
    slot: InlineSlotKind,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    let (current_id, filter): (&str, ObjectFilter) = match slot {
        InlineSlotKind::ActionObject => match &trig.action {
            Action::ChangeState { object, .. } => (object, ObjectFilter::AllWithGroups),
            Action::PlayMedia { object }
            | Action::PauseMedia { object }
            | Action::ToggleMedia { object }
            | Action::StopMedia { object } => (object, ObjectFilter::MediaWithBackground),
            Action::MoveOnPath { object, .. } => (object, ObjectFilter::WithMotionPathsOnly),
            Action::MoveToStart { object, .. } => (object, ObjectFilter::ObjectsOnly),
            Action::Emphasize { object, .. } => (object, ObjectFilter::EmphasizeTargets),
            Action::StartTimer { timer }
            | Action::PauseTimer { timer }
            | Action::ResetTimer { timer } => (timer, ObjectFilter::TimerOnly),
            _ => return,
        },
        InlineSlotKind::EventObject => match &trig.when {
            Event::Click { object }
            | Event::DoubleClick { object }
            | Event::ClickOutside { object }
            | Event::HoverStart { object, .. }
            | Event::HoverEnd { object }
            | Event::StateChanges { object, .. } => (object, ObjectFilter::AllWithGroups),
            Event::KeyPressed {
                object: Some(obj), ..
            } => (obj, ObjectFilter::AllWithGroups),
            Event::MediaEnds { object } => (object, ObjectFilter::MediaWithBackground),
            Event::CueReached { object, .. } => (object, ObjectFilter::VideoWithCuesOnly),
            Event::DroppedOn { object, .. } => (object, ObjectFilter::DraggableOnly),
            Event::ObjectsIntersect { a, .. } | Event::ObjectsStopIntersecting { a, .. } => {
                (a, ObjectFilter::ObjectsOnly)
            }
            Event::AnimationCompletes { object, .. } => (object, ObjectFilter::ObjectsOnly),
            Event::MarkerOpened { object } | Event::MarkerClosed { object } => {
                (object, ObjectFilter::MarkerOnly)
            }
            Event::TimerEnds { timer } => (timer, ObjectFilter::TimerOnly),
            _ => return,
        },
        InlineSlotKind::EventSecondObject => match &trig.when {
            Event::DroppedOn { target, .. } => (target, ObjectFilter::ObjectsOnly),
            Event::ObjectsIntersect { b, .. } | Event::ObjectsStopIntersecting { b, .. } => {
                (b, ObjectFilter::ObjectsOnly)
            }
            _ => return,
        },
        _ => return,
    };

    let choices = match (slot, &trig.when) {
        (InlineSlotKind::EventSecondObject, Event::DroppedOn { object, .. }) => {
            let explicit: Vec<(String, String)> = slide
                .object(object)
                .and_then(|(o, _)| o.drag.as_ref())
                .map(|drag| {
                    drag.targets
                        .iter()
                        .filter(|tid| slide.object(tid).is_some())
                        .map(|tid| (tid.clone(), object_label(slide, tid)))
                        .collect()
                })
                .unwrap_or_default();
            if explicit.is_empty() {
                collect_object_choices(slide, course, filter)
            } else {
                explicit
            }
        }
        (
            InlineSlotKind::EventObject,
            Event::ObjectsIntersect { b, .. } | Event::ObjectsStopIntersecting { b, .. },
        ) => collect_object_choices(slide, course, filter)
            .into_iter()
            .filter(|(id, _)| id != b)
            .collect(),
        (
            InlineSlotKind::EventSecondObject,
            Event::ObjectsIntersect { a, .. } | Event::ObjectsStopIntersecting { a, .. },
        ) => collect_object_choices(slide, course, filter)
            .into_iter()
            .filter(|(id, _)| id != a)
            .collect(),
        _ => collect_object_choices(slide, course, filter),
    };
    if !choices.iter().any(|(id, _)| id == current_id) {
        let missing_label = if filter == ObjectFilter::MediaWithBackground {
            media_object_name(slide, current_id)
        } else {
            object_name(slide, current_id)
        };
        missing_header(ui, &missing_label, p);
    }
    if choices.is_empty() {
        ui.label(
            coursecraft_render::small(crate::tl!("No matching objects on this slide"))
                .color(p.text_secondary),
        );
        return;
    }

    for (id, label) in choices {
        if ui.selectable_label(current_id == id, &label).clicked() {
            let mut next = trig.clone();
            match slot {
                InlineSlotKind::ActionObject => match &mut next.action {
                    Action::ChangeState { object, state } => {
                        *object = id.clone();
                        if !available_states_for_target(slide, &id)
                            .iter()
                            .any(|s| s == state)
                        {
                            *state = "normal".to_owned();
                        }
                    }
                    Action::MoveOnPath { object, path } => {
                        *object = id.clone();
                        if let Some((obj, _)) = slide.object(&id)
                            && !obj.motion_paths.iter().any(|mp| mp.id == *path)
                            && let Some(first_path) = obj.motion_paths.first()
                        {
                            *path = first_path.id.clone();
                        }
                    }
                    Action::PlayMedia { object }
                    | Action::PauseMedia { object }
                    | Action::ToggleMedia { object }
                    | Action::StopMedia { object }
                    | Action::MoveToStart { object, .. }
                    | Action::Emphasize { object, .. } => *object = id,
                    Action::StartTimer { timer }
                    | Action::PauseTimer { timer }
                    | Action::ResetTimer { timer } => *timer = id,
                    _ => {}
                },
                InlineSlotKind::EventObject => match &mut next.when {
                    Event::Click { object }
                    | Event::DoubleClick { object }
                    | Event::ClickOutside { object }
                    | Event::HoverStart { object, .. }
                    | Event::HoverEnd { object }
                    | Event::MediaEnds { object }
                    | Event::MarkerOpened { object }
                    | Event::MarkerClosed { object } => *object = id,
                    Event::CueReached { object, cue } => {
                        *object = id.clone();
                        if let Some((obj, _)) = slide.object(&id)
                            && let ObjectKind::Video { cues, .. } = &obj.kind
                            && !cues.iter().any(|c| c.id == *cue)
                            && let Some(first_cue) = cues.first()
                        {
                            *cue = first_cue.id.clone();
                        }
                    }
                    Event::DroppedOn { object, target } => {
                        *object = id.clone();
                        if let Some((obj, _)) = slide.object(&id)
                            && let Some(drag) = &obj.drag
                            && !drag.targets.is_empty()
                            && !drag.targets.iter().any(|t| t == target)
                            && let Some(first_target) = drag.targets.first()
                        {
                            *target = first_target.clone();
                        }
                    }
                    Event::AnimationCompletes { object, path } => {
                        *object = id.clone();
                        if let Some(path_id) = path.as_deref() {
                            let has_path = slide.object(&id).is_some_and(|(o, _)| {
                                o.motion_paths.iter().any(|mp| mp.id == path_id)
                            });
                            if !has_path {
                                *path = slide.object(&id).and_then(|(o, _)| {
                                    o.motion_paths.first().map(|mp| mp.id.clone())
                                });
                            }
                        }
                    }
                    Event::StateChanges { object, to } => {
                        *object = id.clone();
                        if let Some(st) = to.as_deref()
                            && !available_states_for_state_change_event(slide, &id)
                                .iter()
                                .any(|s| s == st)
                        {
                            *to = None;
                        }
                    }
                    Event::KeyPressed { object, .. } => *object = Some(id),
                    Event::ObjectsIntersect { a, .. }
                    | Event::ObjectsStopIntersecting { a, .. } => *a = id,
                    Event::TimerEnds { timer } => *timer = id,
                    _ => {}
                },
                InlineSlotKind::EventSecondObject => match &mut next.when {
                    Event::DroppedOn { target, .. } => *target = id,
                    Event::ObjectsIntersect { b, .. }
                    | Event::ObjectsStopIntersecting { b, .. } => *b = id,
                    _ => {}
                },
                _ => {}
            }
            *updated_trigger = Some(next);
        }
    }
}

fn render_action_layer_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    selected_layer: Option<&str>,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    match &trig.action {
        Action::ShowLayer { layer } => {
            if slide.layer(layer).is_none() {
                missing_header(ui, &layer_name(slide, layer), p);
            }
            if slide.layers.is_empty() {
                ui.label(
                    coursecraft_render::small(crate::tl!("No layers on this slide"))
                        .color(p.text_secondary),
                );
            }
            for l in &slide.layers {
                if ui
                    .selectable_label(*layer == l.id, layer_name(slide, &l.id))
                    .clicked()
                {
                    let mut next = trig.clone();
                    next.action = Action::ShowLayer {
                        layer: l.id.clone(),
                    };
                    *updated_trigger = Some(next);
                }
            }
        }
        Action::HideLayer { layer } => {
            if let Some(l) = layer
                && slide.layer(l).is_none()
            {
                missing_header(ui, &layer_name(slide, l), p);
            }
            if selected_layer.is_some()
                && ui
                    .selectable_label(layer.is_none(), crate::tl!("This layer"))
                    .clicked()
            {
                let mut next = trig.clone();
                next.action = Action::HideLayer { layer: None };
                *updated_trigger = Some(next);
            }
            for l in &slide.layers {
                if ui
                    .selectable_label(
                        layer.as_deref() == Some(l.id.as_str()),
                        layer_name(slide, &l.id),
                    )
                    .clicked()
                {
                    let mut next = trig.clone();
                    next.action = Action::HideLayer {
                        layer: Some(l.id.clone()),
                    };
                    *updated_trigger = Some(next);
                }
            }
        }
        Action::PauseTimeline { timeline } | Action::ResumeTimeline { timeline } => {
            let is_pause = matches!(trig.action, Action::PauseTimeline { .. });
            if let Some(TimelineTarget::Layer(l)) = timeline
                && slide.layer(l).is_none()
            {
                missing_header(ui, &layer_name(slide, l), p);
            }
            if selected_layer.is_some()
                && ui
                    .selectable_label(timeline.is_none(), crate::tl!("This layer"))
                    .clicked()
            {
                let mut next = trig.clone();
                next.action = if is_pause {
                    Action::PauseTimeline { timeline: None }
                } else {
                    Action::ResumeTimeline { timeline: None }
                };
                *updated_trigger = Some(next);
            }
            let base_selected = if selected_layer.is_some() {
                matches!(timeline, Some(TimelineTarget::Slide))
            } else {
                matches!(timeline, None | Some(TimelineTarget::Slide))
            };
            if ui
                .selectable_label(base_selected, crate::tl!("Base slide"))
                .clicked()
            {
                let mut next = trig.clone();
                let t = Some(TimelineTarget::Slide);
                next.action = if is_pause {
                    Action::PauseTimeline { timeline: t }
                } else {
                    Action::ResumeTimeline { timeline: t }
                };
                *updated_trigger = Some(next);
            }
            for l in &slide.layers {
                let selected = matches!(timeline, Some(TimelineTarget::Layer(id)) if id == &l.id);
                if ui
                    .selectable_label(selected, layer_name(slide, &l.id))
                    .clicked()
                {
                    let mut next = trig.clone();
                    let t = Some(TimelineTarget::Layer(l.id.clone()));
                    next.action = if is_pause {
                        Action::PauseTimeline { timeline: t }
                    } else {
                        Action::ResumeTimeline { timeline: t }
                    };
                    *updated_trigger = Some(next);
                }
            }
        }
        _ => {}
    }
}

fn render_event_layer_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    let current_layer = match &trig.when {
        Event::TimelineStarts { layer }
        | Event::TimelineEnds { layer }
        | Event::TimelineReaches { layer, .. } => layer.as_deref(),
        _ => return,
    };
    if let Some(l) = current_layer
        && slide.layer(l).is_none()
    {
        missing_header(ui, &layer_name(slide, l), p);
    }
    if ui
        .selectable_label(current_layer.is_none(), crate::tl!("Base slide"))
        .clicked()
    {
        let mut next = trig.clone();
        match &mut next.when {
            Event::TimelineStarts { layer } | Event::TimelineEnds { layer } => *layer = None,
            Event::TimelineReaches { layer, cue, .. } => {
                *layer = None;
                if let Some(cid) = cue.as_deref()
                    && !slide.cue_points.iter().any(|c| c.id == cid)
                {
                    *cue = None;
                }
            }
            _ => {}
        }
        *updated_trigger = Some(next);
    }
    for l in &slide.layers {
        if ui
            .selectable_label(
                current_layer == Some(l.id.as_str()),
                layer_name(slide, &l.id),
            )
            .clicked()
        {
            let mut next = trig.clone();
            match &mut next.when {
                Event::TimelineStarts { layer } | Event::TimelineEnds { layer } => {
                    *layer = Some(l.id.clone());
                }
                Event::TimelineReaches { layer, cue, .. } => {
                    *layer = Some(l.id.clone());
                    if let Some(cid) = cue.as_deref()
                        && !l.cue_points.iter().any(|c| c.id == cid)
                    {
                        *cue = None;
                    }
                }
                _ => {}
            }
            *updated_trigger = Some(next);
        }
    }
}

fn render_slide_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    match &trig.action {
        Action::JumpToSlide { target } => {
            match target {
                SlideTarget::Id(sid) if course.play_slide(sid).is_none() => {
                    missing_header(ui, &slide_title_or_id(course, sid), p);
                }
                SlideTarget::Scene(sid) if !course.scenes.iter().any(|s| s.id == *sid) => {
                    missing_header(ui, &scene_title_or_id(course, sid), p);
                }
                _ => {}
            }
            for (rel_target, label) in [
                (SlideTarget::Next, crate::tl!("Next slide")),
                (SlideTarget::Previous, crate::tl!("Previous slide")),
                (SlideTarget::LastVisited, crate::tl!("Last visited slide")),
            ] {
                if ui.selectable_label(*target == rel_target, label).clicked() {
                    let mut next = trig.clone();
                    next.action = Action::JumpToSlide { target: rel_target };
                    *updated_trigger = Some(next);
                }
            }
            ui.separator();
            for scene in &course.scenes {
                for sl in &scene.slides {
                    let selected = matches!(target, SlideTarget::Id(id) if id == &sl.id);
                    if ui
                        .selectable_label(selected, slide_label(course, &sl.id))
                        .clicked()
                    {
                        let mut next = trig.clone();
                        next.action = Action::JumpToSlide {
                            target: SlideTarget::Id(sl.id.clone()),
                        };
                        *updated_trigger = Some(next);
                    }
                }
            }
            if !course.scenes.is_empty() {
                ui.separator();
                for scene in &course.scenes {
                    let selected = matches!(target, SlideTarget::Scene(id) if id == &scene.id);
                    let label = craft_i18n::fmt(
                        crate::tl!("Scene: {title}"),
                        &[("title", scene_title_or_id(course, &scene.id).as_str())],
                    );
                    if ui.selectable_label(selected, label).clicked() {
                        let mut next = trig.clone();
                        next.action = Action::JumpToSlide {
                            target: SlideTarget::Scene(scene.id.clone()),
                        };
                        *updated_trigger = Some(next);
                    }
                }
            }
        }
        Action::LightboxSlide { slide: target } => {
            if target == &slide.id || course.play_slide(target).is_none() {
                missing_header(ui, &slide_title_or_id(course, target), p);
            }
            let mut offered = 0usize;
            for scene in &course.scenes {
                for sl in &scene.slides {
                    if sl.id == slide.id {
                        continue;
                    }
                    offered += 1;
                    if ui
                        .selectable_label(*target == sl.id, slide_label(course, &sl.id))
                        .clicked()
                    {
                        let mut next = trig.clone();
                        next.action = Action::LightboxSlide {
                            slide: sl.id.clone(),
                        };
                        *updated_trigger = Some(next);
                    }
                }
            }
            if offered == 0 {
                ui.label(
                    coursecraft_render::small(crate::tl!("No other slides in this course"))
                        .color(p.text_secondary),
                );
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn render_value_picker(
    ui: &mut Ui,
    picker: &mut InlinePickerState,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
    close_picker: &mut bool,
) {
    let Action::SetVariable {
        variable,
        op,
        value,
    } = &trig.action
    else {
        return;
    };
    let kind = if let Some(v) = course.variable(variable) {
        v.value.kind()
    } else if let Some(ValueSource::Constant(v)) = value {
        v.kind()
    } else {
        resolve_var_kind(variable, slide, course)
    };
    match kind {
        ValueKind::Bool => {
            let cur = matches!(value, Some(ValueSource::Constant(Value::Bool(true))));
            let cur_false = matches!(value, Some(ValueSource::Constant(Value::Bool(false))));
            for (val, label, is_cur) in [
                (true, crate::tl!("True"), cur),
                (false, crate::tl!("False"), cur_false),
            ] {
                if ui.selectable_label(is_cur, label).clicked() {
                    let mut next = trig.clone();
                    next.action = Action::SetVariable {
                        variable: variable.clone(),
                        op: *op,
                        value: Some(ValueSource::Constant(Value::Bool(val))),
                    };
                    *updated_trigger = Some(next);
                }
            }
        }
        ValueKind::Number => {
            ui.label(coursecraft_render::small(crate::tl!("Number value")).color(p.text_secondary));
            let resp = crate::widgets::text_field(
                ui,
                TextEdit::singleline(&mut picker.num_buf)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(160.0)
                    .id_salt("inline_num_edit"),
            );
            if picker.just_opened {
                resp.request_focus();
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                if ui.button(crate::tl!("Apply")).clicked() || enter {
                    match picker.num_buf.trim().parse::<f64>() {
                        Ok(n) if n.is_finite() => {
                            if *op == VarOp::Divide && n == 0.0 {
                                picker.error = Some(crate::tl!("Cannot divide by zero").to_owned());
                            } else {
                                let mut next = trig.clone();
                                next.action = Action::SetVariable {
                                    variable: variable.clone(),
                                    op: *op,
                                    value: Some(ValueSource::Constant(Value::Number(n))),
                                };
                                *updated_trigger = Some(next);
                            }
                        }
                        _ => {
                            picker.error = Some(crate::tl!("Enter a valid number").to_owned());
                        }
                    }
                }
                if ui.button(crate::tl!("Cancel")).clicked() {
                    *close_picker = true;
                }
            });
            if let Some(err) = &picker.error {
                ui.label(coursecraft_render::small(err).color(p.danger));
            }
        }
        ValueKind::Text => {
            ui.label(coursecraft_render::small(crate::tl!("Text value")).color(p.text_secondary));
            let resp = crate::widgets::text_field(
                ui,
                TextEdit::singleline(&mut picker.text_buf)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(180.0)
                    .id_salt("inline_text_edit"),
            );
            if picker.just_opened {
                resp.request_focus();
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                if ui.button(crate::tl!("Apply")).clicked() || enter {
                    let mut next = trig.clone();
                    next.action = Action::SetVariable {
                        variable: variable.clone(),
                        op: *op,
                        value: Some(ValueSource::Constant(Value::Text(picker.text_buf.clone()))),
                    };
                    *updated_trigger = Some(next);
                }
                if ui.button(crate::tl!("Cancel")).clicked() {
                    *close_picker = true;
                }
            });
        }
    }
}
