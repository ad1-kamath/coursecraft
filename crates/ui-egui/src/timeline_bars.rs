//! Timeline bar extras: animation-length handles, the kind icon and text preview
//! drawn on each bar, and the horizontal scrollbar under the track.

use crate::Editor;
use coursecraft_course::{Animation, Object, ObjectKind, Timing};
use coursecraft_render::Icon;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, Sense, Stroke, Ui, pos2, vec2,
};
use serde_json::Value as Json;

/// Height of the horizontal scrollbar strip under the timeline rows.
pub const TIMELINE_HSCROLL_HEIGHT: f32 = 12.0;
/// The shortest an animation can be dragged to, in milliseconds.
const MIN_ANIM_MS: u32 = 100;
/// The longest animation the course model accepts, in milliseconds.
const MAX_ANIM_MS: u32 = 60_000;
/// Hit target around an animation handle: wide enough to grab, low on the bar so
/// the bar's own move and trim areas stay above it.
const ANIM_HANDLE_SIZE: egui::Vec2 = egui::Vec2::new(10.0, 12.0);

/// Which animation an animation-length handle changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimEnd {
    /// The entrance: its handle sits where the entrance ends.
    Entrance,
    /// The exit: its handle sits where the exit starts.
    Exit,
}

impl AnimEnd {
    fn which(self) -> &'static str {
        match self {
            Self::Entrance => "entrance",
            Self::Exit => "exit",
        }
    }
}

/// Active drag of an entrance or exit animation's length on a timeline bar.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimDurationDrag {
    pub object_id: String,
    pub end: AnimEnd,
    /// The animation as it was when the drag began.
    pub animation: Animation,
    /// The bar's length in milliseconds: an animation never outlasts its object.
    pub bar_len_ms: u32,
    pub start_pointer_x: f32,
    pub current_duration_ms: u32,
}

/// Active drag of the horizontal scrollbar's thumb.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HScrollDrag {
    pub start_pointer_x: f32,
    pub start_scroll_x: f32,
}

/// The object's entrance and exit, with a drag in progress applied.
pub(crate) fn effective_animations(
    editor: &Editor,
    oid: &str,
    obj: &Object,
) -> (Option<Animation>, Option<Animation>) {
    let mut entrance = obj.entrance.clone();
    let mut exit = obj.exit.clone();
    if let Some(drag) = editor
        .ui
        .timeline
        .anim_drag
        .as_ref()
        .filter(|d| d.object_id == oid)
    {
        let slot = match drag.end {
            AnimEnd::Entrance => &mut entrance,
            AnimEnd::Exit => &mut exit,
        };
        if let Some(a) = slot.as_mut() {
            a.duration_ms = drag.current_duration_ms;
        }
    }
    (entrance, exit)
}

/// Where an animation handle sits on a bar, as an x position.
fn handle_x(
    end: AnimEnd,
    animation: &Animation,
    start_ms: u32,
    end_ms: u32,
    ms_to_x: &dyn Fn(u32) -> f32,
) -> f32 {
    match end {
        AnimEnd::Entrance => ms_to_x(start_ms.saturating_add(animation.duration_ms).min(end_ms)),
        AnimEnd::Exit => ms_to_x(end_ms.saturating_sub(animation.duration_ms).max(start_ms)),
    }
}

/// Hit rects of a bar's animation handles.
pub(crate) fn anim_handle_rects(
    entrance: Option<&Animation>,
    exit: Option<&Animation>,
    timing: &Timing,
    duration_ms: u32,
    bar_rect: Rect,
    ms_to_x: &dyn Fn(u32) -> f32,
) -> Vec<(AnimEnd, Rect)> {
    let start = timing.start_ms;
    let end = timing.end_ms.unwrap_or(duration_ms).max(start);
    let mut out = Vec::new();
    for (which, anim) in [(AnimEnd::Entrance, entrance), (AnimEnd::Exit, exit)] {
        if let Some(a) = anim {
            let x = handle_x(which, a, start, end, ms_to_x);
            let center = pos2(x, bar_rect.max.y - ANIM_HANDLE_SIZE.y * 0.5 + 1.0);
            out.push((which, Rect::from_center_size(center, ANIM_HANDLE_SIZE)));
        }
    }
    out
}

/// Start an animation-length drag when the pointer presses on a handle. Returns
/// true when the pointer is over a handle, so the bar's own drags stand aside.
#[allow(clippy::too_many_arguments)]
pub(crate) fn press_anim_handle(
    editor: &mut Editor,
    ui: &Ui,
    oid: &str,
    timing: &Timing,
    duration_ms: u32,
    bar_rect: Rect,
    pos: egui::Pos2,
    primary_pressed: bool,
    ms_to_x: &dyn Fn(u32) -> f32,
) -> bool {
    let Some(obj) = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|s| s.object(oid))
        .map(|(o, _)| o.clone())
    else {
        return false;
    };
    let handles = anim_handle_rects(
        obj.entrance.as_ref(),
        obj.exit.as_ref(),
        timing,
        duration_ms,
        bar_rect,
        ms_to_x,
    );
    // The exit is checked first: on a bar the entrance fills, its handle sits on top.
    let Some((which, _)) = handles.iter().rev().find(|(_, r)| r.contains(pos)) else {
        return false;
    };
    let animation = match which {
        AnimEnd::Entrance => obj.entrance,
        AnimEnd::Exit => obj.exit,
    };
    let Some(animation) = animation else {
        return false;
    };
    // Handles are drawn only on a selected (or dragged) bar; an unselected bar shows
    // no resize cursor over a handle it does not draw.
    let handles_drawn = editor.selection.contains(oid)
        || editor
            .ui
            .timeline
            .anim_drag
            .as_ref()
            .is_some_and(|d| d.object_id == oid);
    if handles_drawn {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if primary_pressed {
        let end = timing.end_ms.unwrap_or(duration_ms);
        editor.ui.timeline.anim_drag = Some(AnimDurationDrag {
            object_id: oid.to_owned(),
            end: *which,
            current_duration_ms: animation.duration_ms,
            animation,
            bar_len_ms: end.saturating_sub(timing.start_ms),
            start_pointer_x: pos.x,
        });
    }
    true
}

/// The new length of a dragged animation, snapped to 100 ms (10 ms with Shift)
/// and kept between 100 ms and the bar's length (and the model's 60 s).
pub(crate) fn dragged_anim_duration(drag: &AnimDurationDrag, delta_ms: i64, fine: bool) -> u32 {
    let step: i64 = if fine { 10 } else { 100 };
    let signed = match drag.end {
        AnimEnd::Entrance => delta_ms,
        AnimEnd::Exit => -delta_ms,
    };
    let raw = i64::from(drag.animation.duration_ms).saturating_add(signed);
    let snapped = (raw / step) * step;
    let hi = drag.bar_len_ms.clamp(1, MAX_ANIM_MS);
    let lo = MIN_ANIM_MS.min(hi);
    coursecraft_course::safe_clamp_ord(snapped, i64::from(lo), i64::from(hi)) as u32
}

/// Follow the pointer during an animation-length drag and dispatch
/// `object.set_animation` on release.
pub(crate) fn handle_anim_drag(
    editor: &mut Editor,
    ui: &Ui,
    duration_ms: u32,
    track_width: f32,
    slide_id: &str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    if editor.ui.timeline.anim_drag.is_none() {
        return;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        editor.ui.timeline.anim_drag = None;
        return;
    }
    ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    let (pointer, down, fine) = ui.input(|i| {
        (
            i.pointer.interact_pos(),
            i.pointer.primary_down(),
            i.modifiers.shift,
        )
    });
    if down {
        if let (Some(pos), Some(drag)) = (pointer, editor.ui.timeline.anim_drag.as_mut())
            && track_width > 0.0
        {
            let delta_x = pos.x - drag.start_pointer_x;
            let delta_ms = (delta_x / track_width * duration_ms as f32).round();
            let delta_ms = if delta_ms.is_finite() {
                delta_ms as i64
            } else {
                0
            };
            drag.current_duration_ms = dragged_anim_duration(drag, delta_ms, fine);
        }
        return;
    }
    if let Some(drag) = editor.ui.timeline.anim_drag.take()
        && drag.current_duration_ms != drag.animation.duration_ms
    {
        let mut animation = drag.animation;
        animation.duration_ms = drag.current_duration_ms;
        actions.push((
            "object.set_animation",
            serde_json::json!({
                "slide": slide_id,
                "object": drag.object_id,
                "which": drag.end.which(),
                "animation": animation,
            }),
        ));
    }
}

/// Paint the animation handles of a selected (or dragged) bar, and the length
/// readout while one is dragged.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_anim_handles(
    editor: &Editor,
    painter: &egui::Painter,
    oid: &str,
    timing: &Timing,
    duration_ms: u32,
    bar_rect: Rect,
    is_selected: bool,
    ms_to_x: &dyn Fn(u32) -> f32,
) {
    let dragging = editor
        .ui
        .timeline
        .anim_drag
        .as_ref()
        .filter(|d| d.object_id == oid);
    if !is_selected && dragging.is_none() {
        return;
    }
    let Some((obj, _)) = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|s| s.object(oid))
    else {
        return;
    };
    let (entrance, exit) = effective_animations(editor, oid, obj);
    let p = coursecraft_render::palette(painter.ctx());
    for (which, rect) in anim_handle_rects(
        entrance.as_ref(),
        exit.as_ref(),
        timing,
        duration_ms,
        bar_rect,
        ms_to_x,
    ) {
        let color = match which {
            AnimEnd::Entrance => p.success,
            AnimEnd::Exit => p.danger,
        };
        let knob =
            Rect::from_center_size(pos2(rect.center().x, bar_rect.max.y - 5.0), vec2(4.0, 10.0));
        painter.rect_filled(knob, CornerRadius::same(2), Color32::WHITE);
        painter.rect_stroke(
            knob,
            CornerRadius::same(2),
            Stroke::new(1.0, color),
            egui::StrokeKind::Outside,
        );
        if let Some(drag) = dragging.filter(|d| d.end == which) {
            let label = format!("{:.1} s", f64::from(drag.current_duration_ms) / 1000.0);
            painter.text(
                pos2(knob.center().x, bar_rect.min.y - 1.0),
                Align2::CENTER_BOTTOM,
                label,
                FontId::proportional(10.0),
                p.text,
            );
        }
    }
}

/// The icon for an object's kind on its timeline bar.
#[must_use]
pub fn kind_icon(kind: &ObjectKind) -> Icon {
    match kind {
        ObjectKind::Text { .. } => Icon::TextT,
        ObjectKind::Shape { .. } => Icon::Shapes,
        ObjectKind::Image { .. } => Icon::Image,
        ObjectKind::Audio { .. } => Icon::SpeakerHigh,
        ObjectKind::Video { .. } => Icon::VideoCamera,
        ObjectKind::Web { .. } => Icon::Link,
        ObjectKind::TextEntry { .. } => Icon::Keyboard,
        ObjectKind::Slider { .. } => Icon::SlidersHorizontal,
        ObjectKind::Dial { .. } => Icon::ArrowClockwise,
        ObjectKind::Checkbox { .. } => Icon::CheckSquare,
        ObjectKind::RadioGroup { .. } => Icon::RadioButton,
        ObjectKind::Marker { .. } => Icon::Target,
        ObjectKind::ScrollPanel { .. } => Icon::Article,
        ObjectKind::Timer { .. } => Icon::Timer,
        ObjectKind::ProgressMeter { .. } => Icon::Clock,
        ObjectKind::Lottie { .. } => Icon::Sparkle,
        ObjectKind::Button { .. } => Icon::CursorClick,
        ObjectKind::Path { .. } => Icon::Path,
        ObjectKind::Icon { .. } => Icon::Circle,
        ObjectKind::Table { .. } => Icon::Rows,
        ObjectKind::Spotlight { .. } => Icon::Sun,
        ObjectKind::Hotspot { .. } => Icon::Target,
        #[allow(unreachable_patterns)]
        _ => Icon::Square,
    }
}

/// The text a bar previews: an object's own text, a button's label, or a media
/// file's name. First line only, trimmed; `None` when there is nothing to show.
#[must_use]
pub fn bar_preview_text(kind: &ObjectKind) -> Option<String> {
    let raw = match kind {
        ObjectKind::Text { text, .. } => text.as_str(),
        ObjectKind::Shape { text, .. } => text.as_ref().map_or("", |t| t.text.as_str()),
        ObjectKind::Button { label, .. } => label.as_str(),
        ObjectKind::Hotspot { label, .. } => label.as_str(),
        ObjectKind::Image { src, .. }
        | ObjectKind::Audio { src, .. }
        | ObjectKind::Video { src, .. } => src.rsplit(['/', '\\']).next().unwrap_or(src),
        _ => "",
    };
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.chars().take(200).collect())
}

/// Paint the kind icon and the text preview at the start of a bar's visible part.
pub(crate) fn paint_bar_label(
    painter: &egui::Painter,
    obj: &Object,
    bar_rect: Rect,
    is_selected: bool,
    show_text: bool,
) {
    let visible = painter.clip_rect().intersect(bar_rect);
    if !visible.is_positive() || visible.width() < 18.0 {
        return;
    }
    let p = coursecraft_render::palette(painter.ctx());
    let color = if is_selected {
        Color32::WHITE
    } else {
        p.text_secondary
    };
    let painter = painter.with_clip_rect(visible.shrink2(vec2(2.0, 0.0)));
    // Clear of the trim grip drawn 4 px inside a selected bar's start.
    let x = visible.min.x + 8.0;
    let cy = bar_rect.center().y - 1.0;
    painter.text(
        pos2(x, cy),
        Align2::LEFT_CENTER,
        kind_icon(&obj.kind).codepoint().to_string(),
        FontId::new(11.0, egui::FontFamily::Name("phosphor".into())),
        color,
    );
    if !show_text {
        return;
    }
    let Some(text) = bar_preview_text(&obj.kind) else {
        return;
    };
    let text_x = x + 15.0;
    let max_w = visible.max.x - 8.0 - text_x;
    if max_w < 12.0 {
        return;
    }
    coursecraft_render::ensure_family_coverage(
        painter.ctx(),
        &egui::FontFamily::Proportional,
        &text,
    );
    let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::proportional(11.0), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let galley = painter.layout_job(job);
    painter.galley(pos2(text_x, cy - galley.size().y * 0.5), galley, color);
}

/// The horizontal scrollbar under the timeline rows: drag the thumb to pan,
/// click the trough to page. Always drawn, so the rows never jump when zooming.
pub(crate) fn horizontal_scrollbar(editor: &mut Editor, ui: &Ui, rect: Rect) {
    if !rect.is_positive() {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let width = rect.width();
    let zoom = editor.ui.timeline.zoom.max(1.0);
    let max_scroll = (width * (zoom - 1.0)).max(0.0);
    let thumb_w = (width / zoom).max(24.0).min(width);
    let free = (width - thumb_w).max(0.0);
    let thumb_of = |scroll: f32| -> Rect {
        let frac = if max_scroll > 0.0 {
            (scroll / max_scroll).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Rect::from_min_size(
            pos2(rect.min.x + frac * free, rect.center().y - 3.0),
            vec2(thumb_w, 6.0),
        )
    };

    let response = ui.interact(
        rect,
        ui.scope_id().with("timeline_hscroll"),
        Sense::click_and_drag(),
    );
    let thumb = thumb_of(editor.ui.timeline.scroll_x);
    let pointer = ui.input(|i| i.pointer.interact_pos());
    if max_scroll > 0.0 {
        if response.drag_started()
            && let Some(pos) = pointer
        {
            if thumb.expand2(vec2(0.0, 4.0)).contains(pos) {
                editor.ui.timeline.hscroll_drag = Some(HScrollDrag {
                    start_pointer_x: pos.x,
                    start_scroll_x: editor.ui.timeline.scroll_x,
                });
            }
        } else if response.clicked()
            && let Some(pos) = pointer
            && !thumb.contains(pos)
        {
            // Page one screen toward the click.
            let page = if pos.x < thumb.min.x { -width } else { width };
            editor.ui.timeline.scroll_x =
                (editor.ui.timeline.scroll_x + page).clamp(0.0, max_scroll);
        }
        if response.dragged()
            && let (Some(pos), Some(drag)) = (pointer, editor.ui.timeline.hscroll_drag)
            && free > 0.0
        {
            let per_px = max_scroll / free;
            editor.ui.timeline.scroll_x = (drag.start_scroll_x
                + (pos.x - drag.start_pointer_x) * per_px)
                .clamp(0.0, max_scroll);
        }
    }
    if response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
        editor.ui.timeline.hscroll_drag = None;
    }

    let thumb = thumb_of(editor.ui.timeline.scroll_x);
    editor.ui.timeline.hscroll_thumb_rect = Some(thumb);
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        Rect::from_min_size(pos2(rect.min.x, rect.center().y - 3.0), vec2(width, 6.0)),
        CornerRadius::same(3),
        p.hover,
    );
    let active = editor.ui.timeline.hscroll_drag.is_some() || response.hovered();
    let thumb_color = if max_scroll <= 0.0 {
        p.border
    } else if active {
        p.text_secondary
    } else {
        p.text_tertiary
    };
    painter.rect_filled(thumb, CornerRadius::same(3), thumb_color);
    if max_scroll > 0.0 {
        // Closed hand while the thumb is dragged, open hand over the thumb.
        if editor.ui.timeline.hscroll_drag.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if response.hovered()
            && pointer.is_some_and(|pos| thumb.expand2(vec2(0.0, 4.0)).contains(pos))
        {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_course::{AnimEffect, Easing, Sequence};

    fn drag(end: AnimEnd, dur: u32, bar: u32) -> AnimDurationDrag {
        AnimDurationDrag {
            object_id: "o".into(),
            end,
            animation: Animation {
                effect: AnimEffect::new("fade"),
                duration_ms: dur,
                easing: Easing::default(),
                sequence: Sequence::default(),
                paragraph_starts_ms: None,
            },
            bar_len_ms: bar,
            start_pointer_x: 0.0,
            current_duration_ms: dur,
        }
    }

    #[test]
    fn entrance_grows_rightward_exit_grows_leftward() {
        assert_eq!(
            dragged_anim_duration(&drag(AnimEnd::Entrance, 500, 5000), 340, false),
            800
        );
        assert_eq!(
            dragged_anim_duration(&drag(AnimEnd::Exit, 500, 5000), -340, false),
            800
        );
        assert_eq!(
            dragged_anim_duration(&drag(AnimEnd::Exit, 500, 5000), 340, false),
            100
        );
        assert_eq!(
            dragged_anim_duration(&drag(AnimEnd::Entrance, 500, 5000), 37, true),
            530
        );
    }

    #[test]
    fn duration_stays_inside_bar_and_model_limits() {
        assert_eq!(
            dragged_anim_duration(&drag(AnimEnd::Entrance, 500, 2000), 9000, false),
            2000
        );
        assert_eq!(
            dragged_anim_duration(&drag(AnimEnd::Entrance, 500, 2000), -9000, false),
            100
        );
        assert_eq!(
            dragged_anim_duration(&drag(AnimEnd::Entrance, 500, 900_000), i64::MAX, false),
            MAX_ANIM_MS
        );
        // A bar shorter than the minimum still gives a valid, non-zero length.
        assert_eq!(
            dragged_anim_duration(&drag(AnimEnd::Entrance, 50, 40), -9000, false),
            40
        );
        assert_eq!(
            dragged_anim_duration(&drag(AnimEnd::Entrance, 50, 0), 10, false),
            1
        );
    }

    #[test]
    fn preview_text_takes_first_non_empty_line_or_file_name() {
        let text = ObjectKind::Text {
            fill: None,
            text: "\n  Hello world \nsecond".into(),
            style: Default::default(),
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: Default::default(),
            text_style: None,
            outline: None,
            point_text: false,
        };
        assert_eq!(bar_preview_text(&text).as_deref(), Some("Hello world"));
        let image = ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            src: "media/5c15cb.png".into(),
            alt: String::new(),
            crop: None,
            outline: None,
            shape: None,
            compression: None,
        };
        assert_eq!(bar_preview_text(&image).as_deref(), Some("5c15cb.png"));
        assert_eq!(kind_icon(&image), Icon::Image);
    }
}
