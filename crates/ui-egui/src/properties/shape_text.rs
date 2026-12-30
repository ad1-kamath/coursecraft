use super::{
    PropertiesState, StateEditCtx, add_drag_left, color_swatch_picker, color_to_hex,
    flush_state_extra_pending_edits, inspector_row, inspector_row_state, inspector_section_header,
    inspector_separator, is_committed, patch_state_action, route_text_set_to_state,
    show_color_field,
};
use crate::Editor;
use coursecraft_course::{
    Align, Autofit, Color, ListKind, ObjectKind, Paragraph, ShapeKind, TabStop, TabStopKind,
    TextCaps, TextRun, TextStyle, UnderlineStyle, VAlign, paragraphs_for,
};
use coursecraft_render::parse_color;
use egui::{Color32, DragValue, FontId, Rect, RichText, Sense, TextEdit, Ui, vec2};
use serde_json::Value as Json;

/// Pending style overrides toggled while a caret (with no selection) is active.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingCaretStyle {
    pub slide: String,
    pub object: String,
    pub cell: Option<(usize, usize)>,
    pub cursor: usize,
    pub patch: coursecraft_course::TextRunPatch,
}

/// The run that typing at `cursor_char` would inherit: at `0`, the first
/// non-empty run; otherwise the run containing the character before the caret.
/// The weight text draws at in `range` (an empty range reads the run at the
/// caret); `None` where it is mixed.
pub(crate) fn weight_for_range(
    runs: &[TextRun],
    style: &TextStyle,
    range: (usize, usize),
) -> Option<u16> {
    let of = |run: Option<&TextRun>| match run {
        Some(r) => coursecraft_course::effective_weight(
            r.bold.unwrap_or(style.bold),
            coursecraft_course::run_weight(style, r),
        ),
        None => coursecraft_course::effective_weight(style.bold, style.weight),
    };
    let (start, end) = (range.0.min(range.1), range.0.max(range.1));
    if runs.is_empty() {
        return Some(of(None));
    }
    if start == end {
        return Some(of(run_at_caret(runs, start)));
    }
    let mut offset = 0usize;
    let mut found: Option<u16> = None;
    for run in runs {
        let run_start = offset;
        offset = offset.saturating_add(run.text.chars().count());
        if offset <= start || run_start >= end {
            continue;
        }
        let w = of(Some(run));
        match found {
            None => found = Some(w),
            Some(f) if f != w => return None,
            Some(_) => {}
        }
    }
    found.or(Some(of(None)))
}

/// The displayed font family text draws in for `range` (an empty range reads
/// the run at the caret); `None` where it is mixed.
pub(crate) fn font_for_range(
    runs: &[TextRun],
    style: &TextStyle,
    range: (usize, usize),
) -> Option<String> {
    let of = |run: Option<&TextRun>| {
        let raw = run
            .and_then(|r| r.font.as_deref())
            .unwrap_or(style.font.as_str());
        crate::font_picker::displayed_font(raw)
    };
    let (start, end) = (range.0.min(range.1), range.0.max(range.1));
    if runs.is_empty() {
        return Some(of(None));
    }
    if start == end {
        return Some(of(run_at_caret(runs, start)));
    }
    let mut offset = 0usize;
    let mut found: Option<String> = None;
    for run in runs {
        let run_start = offset;
        offset = offset.saturating_add(run.text.chars().count());
        if offset <= start || run_start >= end {
            continue;
        }
        let f = of(Some(run));
        match &found {
            None => found = Some(f),
            Some(prev) if !prev.eq_ignore_ascii_case(&f) => return None,
            Some(_) => {}
        }
    }
    found.or_else(|| Some(of(None)))
}

/// Font weights and their names, lightest first.
pub(crate) const WEIGHTS: [(u16, &str); 9] = [
    (100, "Thin"),
    (200, "Extra Light"),
    (300, "Light"),
    (400, "Regular"),
    (500, "Medium"),
    (600, "Semibold"),
    (700, "Bold"),
    (800, "Extra Bold"),
    (900, "Black"),
];

/// The name of a weight, with its number (`Light (300)`).
pub(crate) fn weight_label(weight: u16) -> String {
    let name = WEIGHTS
        .iter()
        .find(|(w, _)| *w == weight)
        .map_or("", |(_, name)| crate::tc!("font weight", name));
    craft_i18n::fmt(
        tl!("{name} ({weight})"),
        &[("name", name), ("weight", &weight.to_string())],
    )
}

/// A weight picker listing the weights `family` has (all nine when they are not
/// known here), each drawn in that weight. Returns the weight picked.
pub(crate) fn weight_combo(
    ui: &mut Ui,
    id_prefix: &str,
    family: &str,
    italic: bool,
    current: Option<u16>,
) -> Option<u16> {
    let mut offered = coursecraft_render::font_weights(ui.ctx(), family, italic);
    if offered.is_empty() {
        offered = WEIGHTS.iter().map(|(w, _)| *w).collect();
    }
    if let Some(c) = current
        && !offered.contains(&c)
    {
        offered.push(c);
        offered.sort_unstable();
    }
    let shown = current.map_or_else(|| tl!("Mixed").to_owned(), weight_label);
    let mut picked = None;
    crate::widgets::styled_combo(ui, ("prop_font_weight", id_prefix), 120.0)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for w in offered {
                let font = coursecraft_render::slide_font_weighted(
                    ui.ctx(),
                    Some(family),
                    w,
                    italic,
                    ui.text_style_height(&egui::TextStyle::Body),
                );
                let label = RichText::new(weight_label(w)).font(font);
                if ui.selectable_label(current == Some(w), label).clicked() {
                    picked = Some(w);
                }
            }
        });
    picked.filter(|w| current != Some(*w))
}

pub(crate) fn run_at_caret(runs: &[TextRun], cursor_char: usize) -> Option<&TextRun> {
    if cursor_char == 0 {
        return runs.iter().find(|r| !r.text.is_empty());
    }
    let target = cursor_char - 1;
    let mut offset = 0usize;
    let mut last = None;
    for run in runs.iter().filter(|r| !r.text.is_empty()) {
        let len = run.text.chars().count();
        let next = offset.saturating_add(len);
        if target < next {
            return Some(run);
        }
        offset = next;
        last = Some(run);
    }
    last
}

/// Strikethrough, baseline and letter spacing in effect at the cursor.
fn effects_at_cursor(
    runs: &[TextRun],
    style: &TextStyle,
    cursor_char: usize,
) -> (bool, coursecraft_course::Baseline, f32) {
    let Some(run) = run_at_caret(runs, cursor_char) else {
        return (style.strikethrough, style.baseline, style.letter_spacing);
    };
    (
        run.strikethrough.unwrap_or(style.strikethrough),
        run.baseline.unwrap_or(style.baseline),
        run.letter_spacing.unwrap_or(style.letter_spacing),
    )
}

pub(crate) fn style_at_cursor(
    runs: &[TextRun],
    style: &TextStyle,
    cursor_char: usize,
) -> (bool, bool, bool, f32, String) {
    let Some(found_run) = run_at_caret(runs, cursor_char) else {
        return (
            style.bold,
            style.italic,
            style.underline,
            style.size,
            style.color.0.clone(),
        );
    };

    (
        found_run.bold.unwrap_or(style.bold),
        found_run.italic.unwrap_or(style.italic),
        found_run.underline.unwrap_or(style.underline),
        found_run.size.unwrap_or(style.size),
        found_run
            .color
            .as_ref()
            .map_or_else(|| style.color.0.clone(), |c| c.0.clone()),
    )
}

/// Effective `(bold, italic, underline, size, color)` for a character range
/// `[start, end)`. A boolean style is `true` only if every selected character
/// has it; neighbours outside `[start, end)` never count.
pub(crate) fn style_for_range(
    runs: &[TextRun],
    style: &TextStyle,
    range: (usize, usize),
) -> (bool, bool, bool, f32, String) {
    let (start, end) = (range.0.min(range.1), range.0.max(range.1));
    if start == end {
        return style_at_cursor(runs, style, start);
    }
    if runs.is_empty() {
        return (
            style.bold,
            style.italic,
            style.underline,
            style.size,
            style.color.0.clone(),
        );
    }
    let mut offset = 0usize;
    let mut any = false;
    let mut all_bold = true;
    let mut all_italic = true;
    let mut all_underline = true;
    let mut first_size = None;
    let mut first_color = None;
    for run in runs {
        let len = run.text.chars().count();
        let run_start = offset;
        let run_end = offset.saturating_add(len);
        offset = run_end;
        if run_end <= start || run_start >= end {
            continue;
        }
        any = true;
        all_bold &= run.bold.unwrap_or(style.bold);
        all_italic &= run.italic.unwrap_or(style.italic);
        all_underline &= run.underline.unwrap_or(style.underline);
        if first_size.is_none() {
            first_size = Some(run.size.unwrap_or(style.size));
        }
        if first_color.is_none() {
            first_color = Some(
                run.color
                    .as_ref()
                    .map_or_else(|| style.color.0.clone(), |c| c.0.clone()),
            );
        }
    }
    if !any {
        return style_at_cursor(runs, style, start);
    }
    (
        all_bold,
        all_italic,
        all_underline,
        first_size.unwrap_or(style.size),
        first_color.unwrap_or_else(|| style.color.0.clone()),
    )
}

fn tri_bool(all_true: bool, any_true: bool) -> Option<bool> {
    if all_true {
        Some(true)
    } else if any_true {
        None
    } else {
        Some(false)
    }
}

/// Tri-state `(bold, italic, underline)` for a character range `[start, end)`.
/// Returns `Some(true)` if all selected chars have the style, `Some(false)` if
/// none do, and `None` (Mixed) when runs disagree.
pub(crate) fn style_tri_for_range(
    runs: &[TextRun],
    style: &TextStyle,
    range: (usize, usize),
) -> (Option<bool>, Option<bool>, Option<bool>) {
    let (start, end) = (range.0.min(range.1), range.0.max(range.1));
    if start == end {
        let (b, i, u, _, _) = style_at_cursor(runs, style, start);
        return (Some(b), Some(i), Some(u));
    }
    if runs.is_empty() {
        return (Some(style.bold), Some(style.italic), Some(style.underline));
    }
    let mut offset = 0usize;
    let mut any = false;
    let (mut all_b, mut any_b) = (true, false);
    let (mut all_i, mut any_i) = (true, false);
    let (mut all_u, mut any_u) = (true, false);
    for run in runs {
        let len = run.text.chars().count();
        let run_start = offset;
        let run_end = offset.saturating_add(len);
        offset = run_end;
        if run_end <= start || run_start >= end {
            continue;
        }
        any = true;
        let b = run.bold.unwrap_or(style.bold);
        let i = run.italic.unwrap_or(style.italic);
        let u = run.underline.unwrap_or(style.underline);
        all_b &= b;
        any_b |= b;
        all_i &= i;
        any_i |= i;
        all_u &= u;
        any_u |= u;
    }
    if !any {
        let (b, i, u, _, _) = style_at_cursor(runs, style, start);
        return (Some(b), Some(i), Some(u));
    }
    (
        tri_bool(all_b, any_b),
        tri_bool(all_i, any_i),
        tri_bool(all_u, any_u),
    )
}

/// Tri-state `(strikethrough, superscript, subscript)` for `[start, end)`.
pub(crate) fn effects_tri_for_range(
    runs: &[TextRun],
    style: &TextStyle,
    range: (usize, usize),
) -> (Option<bool>, Option<bool>, Option<bool>) {
    let (start, end) = (range.0.min(range.1), range.0.max(range.1));
    if start == end {
        let (st, base, _) = effects_at_cursor(runs, style, start);
        return (
            Some(st),
            Some(base == coursecraft_course::Baseline::Superscript),
            Some(base == coursecraft_course::Baseline::Subscript),
        );
    }
    if runs.is_empty() {
        return (
            Some(style.strikethrough),
            Some(style.baseline == coursecraft_course::Baseline::Superscript),
            Some(style.baseline == coursecraft_course::Baseline::Subscript),
        );
    }
    let mut offset = 0usize;
    let mut any = false;
    let (mut all_s, mut any_s) = (true, false);
    let (mut all_sup, mut any_sup) = (true, false);
    let (mut all_sub, mut any_sub) = (true, false);
    for run in runs {
        let len = run.text.chars().count();
        let run_start = offset;
        let run_end = offset.saturating_add(len);
        offset = run_end;
        if run_end <= start || run_start >= end {
            continue;
        }
        any = true;
        let s = run.strikethrough.unwrap_or(style.strikethrough);
        let b = run.baseline.unwrap_or(style.baseline);
        let is_sup = b == coursecraft_course::Baseline::Superscript;
        let is_sub = b == coursecraft_course::Baseline::Subscript;
        all_s &= s;
        any_s |= s;
        all_sup &= is_sup;
        any_sup |= is_sup;
        all_sub &= is_sub;
        any_sub |= is_sub;
    }
    if !any {
        let (st, base, _) = effects_at_cursor(runs, style, start);
        return (
            Some(st),
            Some(base == coursecraft_course::Baseline::Superscript),
            Some(base == coursecraft_course::Baseline::Subscript),
        );
    }
    (
        tri_bool(all_s, any_s),
        tri_bool(all_sup, any_sup),
        tri_bool(all_sub, any_sub),
    )
}

/// Effective `(strikethrough, common_baseline, letter_spacing)` for `[start, end)`.
/// `common_baseline` is `Some(b)` only when every selected character has `b`.
fn effects_for_range(
    runs: &[TextRun],
    style: &TextStyle,
    range: (usize, usize),
) -> (bool, Option<coursecraft_course::Baseline>, f32) {
    let (start, end) = (range.0.min(range.1), range.0.max(range.1));
    if start == end {
        let (strike, base, spacing) = effects_at_cursor(runs, style, start);
        return (strike, Some(base), spacing);
    }
    if runs.is_empty() {
        return (
            style.strikethrough,
            Some(style.baseline),
            style.letter_spacing,
        );
    }
    let mut offset = 0usize;
    let mut any = false;
    let mut all_strike = true;
    let mut common_baseline: Option<Option<coursecraft_course::Baseline>> = None;
    let mut first_spacing = None;
    for run in runs {
        let len = run.text.chars().count();
        let run_start = offset;
        let run_end = offset.saturating_add(len);
        offset = run_end;
        if run_end <= start || run_start >= end {
            continue;
        }
        any = true;
        all_strike &= run.strikethrough.unwrap_or(style.strikethrough);
        let b = run.baseline.unwrap_or(style.baseline);
        common_baseline = match common_baseline {
            None => Some(Some(b)),
            Some(Some(prev)) if prev == b => Some(Some(prev)),
            _ => Some(None),
        };
        if first_spacing.is_none() {
            first_spacing = Some(run.letter_spacing.unwrap_or(style.letter_spacing));
        }
    }
    if !any {
        let (strike, base, spacing) = effects_at_cursor(runs, style, start);
        return (strike, Some(base), spacing);
    }
    (
        all_strike,
        common_baseline.flatten(),
        first_spacing.unwrap_or(style.letter_spacing),
    )
}

/// The font named by the run at `cursor_char`, if any.
pub(crate) fn font_at_cursor(runs: &[TextRun], cursor_char: usize) -> Option<String> {
    run_at_caret(runs, cursor_char)
        .and_then(|run| run.font.clone())
        .or_else(|| runs.iter().rev().find_map(|run| run.font.clone()))
}

/// The link on the run at `cursor_char`, if any.
fn link_at_char(runs: &[TextRun], cursor_char: usize) -> Option<coursecraft_course::Link> {
    run_at_caret(runs, cursor_char)
        .and_then(|run| run.link.clone())
        .or_else(|| runs.iter().rev().find_map(|run| run.link.clone()))
}

/// What Properties › Object › Text › More… needs beside the editor's own state.
pub(super) struct TextMoreCtx<'a> {
    pub course: &'a coursecraft_course::Course,
    pub slide: &'a coursecraft_course::Slide,
    pub obj: &'a coursecraft_course::Object,
    pub state_ctx: Option<&'a StateEditCtx<'a>>,
    pub inline_edit: Option<&'a crate::canvas::InlineEdit>,
    pub slides: &'a [(String, String)],
}

/// The text the More… rows edit, with any state being edited applied.
struct TextTarget<'a> {
    style: std::borrow::Cow<'a, TextStyle>,
    runs: std::borrow::Cow<'a, [TextRun]>,
    paragraphs: &'a [Paragraph],
    text: std::borrow::Cow<'a, str>,
    autofit: Option<Autofit>,
    /// True for a point-text object (width fits content, no fixed wrap width).
    point_text: bool,
    /// Shape text that has no text yet: the paragraph controls wait for some.
    empty_shape: bool,
    is_button: bool,
}

fn show_font_caps_and_underline(
    ui: &mut Ui,
    props: &mut PropertiesState,
    (slide_id, obj_id): (&str, &str),
    target: &TextTarget<'_>,
    prefix: &str,
    route: &impl Fn((&'static str, Json), &TextTarget<'_>) -> (&'static str, Json),
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let mut run_or_route = |action: (&'static str, Json)| {
        actions_to_run.push(if target.is_button {
            action
        } else {
            route(action, target)
        });
    };
    if let Some(action) = show_caps_row(
        ui,
        props,
        slide_id,
        obj_id,
        &target.style,
        &target.runs,
        &target.text,
        prefix,
        target.is_button,
    ) {
        run_or_route(action);
    }
    if let Some(action) = show_underline_row(
        ui,
        props,
        slide_id,
        obj_id,
        &target.style,
        &target.runs,
        &target.text,
        prefix,
        target.is_button,
    ) {
        run_or_route(action);
    }
}

/// The id prefix of the Common rows' text box, so the More… rows read the same
/// selection and keep their widgets apart from the table cell rows.
fn text_rows_prefix(obj: &coursecraft_course::Object) -> &'static str {
    match obj.kind {
        ObjectKind::Button { .. } => "button",
        ObjectKind::Shape { .. } => "shape",
        _ => "text",
    }
}

/// The text a text box, shape or button holds, with the state being edited (or the live
/// inline edit) applied. `None` for objects without text.
fn text_more_target<'a>(ctx: &TextMoreCtx<'a>) -> Option<TextTarget<'a>> {
    use std::borrow::Cow;
    let obj = ctx.obj;
    let state = ctx.state_ctx.map(|c| c.state);
    let slide_bg = coursecraft_course::effective_slide_background(
        ctx.slide.background.as_ref(),
        Some(&ctx.course.theme.background),
    );
    let inline_live = if state.is_none() {
        ctx.inline_edit.filter(|e| {
            e.slide == ctx.slide.id
                && e.object == obj.id
                && e.state_name.is_none()
                && e.extra_id.is_none()
                && e.cell.is_none()
        })
    } else {
        None
    };
    let live_runs = |runs: &'a [TextRun]| -> Cow<'a, [TextRun]> {
        match (state, inline_live) {
            (Some(s), _) => crate::states::effective_state_runs(s, runs),
            (None, Some(e))
                if !e.live_runs.is_empty()
                    && e.live_runs
                        .iter()
                        .map(|r| r.text.as_str())
                        .collect::<String>()
                        == e.buffer =>
            {
                Cow::Borrowed(e.live_runs.as_slice())
            }
            _ => Cow::Borrowed(runs),
        }
    };
    let live_paragraphs = |paragraphs: &'a [Paragraph]| -> &'a [Paragraph] {
        match (state, inline_live) {
            (Some(s), _) => s.paragraphs.as_deref().unwrap_or(paragraphs),
            (None, Some(e)) => e.live_paragraphs.as_slice(),
            _ => paragraphs,
        }
    };
    let live_text = |text: &'a str| -> Cow<'a, str> {
        match (state.and_then(crate::states::state_plain_text), inline_live) {
            (Some(t), _) => Cow::Owned(t),
            (None, Some(e)) => Cow::Borrowed(e.buffer.as_str()),
            _ => Cow::Borrowed(text),
        }
    };
    match &obj.kind {
        ObjectKind::Text {
            text,
            style,
            runs,
            paragraphs,
            autofit,
            point_text,
            ..
        } => {
            let mut eff = state
                .and_then(|s| s.text_style.as_ref())
                .unwrap_or(style)
                .clone();
            if let Some(state) = state
                && state.text_style.is_none()
                && let Some(c) = &state.fill
            {
                eff.color = c.clone();
            }
            Some(TextTarget {
                style: Cow::Owned(eff),
                runs: live_runs(runs),
                paragraphs: live_paragraphs(paragraphs),
                text: live_text(text),
                autofit: Some(state.and_then(|s| s.autofit).unwrap_or(*autofit)),
                point_text: *point_text,
                empty_shape: false,
                is_button: false,
            })
        }
        ObjectKind::Shape {
            shape, fill, text, ..
        } if coursecraft_course::shape_allows_text(*shape) => {
            let fill = state.and_then(|s| s.fill.as_ref()).unwrap_or(fill);
            let (base, runs, paragraphs, body, autofit): (Cow<'_, TextStyle>, _, _, &str, _) =
                match text {
                    Some(t) => (
                        Cow::Borrowed(&t.style),
                        t.runs.as_slice(),
                        t.paragraphs.as_slice(),
                        t.text.as_str(),
                        Some(t.autofit),
                    ),
                    None => {
                        let (style, _) = crate::properties::default_shape_text_style_for_default(
                            ctx.course.editor.default_shape.as_ref(),
                            fill,
                        );
                        (Cow::Owned(style), &[][..], &[][..], "", None)
                    }
                };
            Some(TextTarget {
                style: match state.and_then(|s| s.text_style.as_ref()) {
                    Some(style) => Cow::Borrowed(style),
                    None => base,
                },
                runs: live_runs(runs),
                paragraphs: live_paragraphs(paragraphs),
                text: live_text(body),
                autofit: state.and_then(|s| s.autofit).or(autofit),
                point_text: false,
                empty_shape: text.is_none(),
                is_button: false,
            })
        }
        ObjectKind::Button {
            label, fill, style, ..
        } => Some(TextTarget {
            style: match style {
                Some(st) => Cow::Borrowed(st),
                None => Cow::Owned(coursecraft_course::button_default_style(fill, slide_bg)),
            },
            runs: Cow::Borrowed(state.and_then(|s| s.runs.as_deref()).unwrap_or(&[])),
            paragraphs: &[],
            text: match state.and_then(crate::states::state_plain_text) {
                Some(t) => Cow::Owned(t),
                None => Cow::Borrowed(label),
            },
            autofit: None,
            point_text: false,
            empty_shape: false,
            is_button: true,
        }),
        _ => None,
    }
}

/// Properties › Object › Text › More…: the rows the Common ones leave out, under the
/// Font, Paragraph and Text Box sub-headings (`docs/ui/panels.md`). Font adds
/// character spacing, shadow and highlight, caps and underline; Paragraph the full
/// paragraph rows and tab stops; Text Box autofit, margins, wrap and columns.
#[allow(clippy::too_many_lines)]
pub(super) fn show_text_more_rows(
    ui: &mut Ui,
    props: &mut PropertiesState,
    ctx: &TextMoreCtx<'_>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let Some(target) = text_more_target(ctx) else {
        return;
    };
    let (slide, obj) = (ctx.slide, ctx.obj);
    let state_ctx = ctx.state_ctx;
    let route = |action: (&'static str, Json), target: &TextTarget<'_>| match state_ctx {
        Some(sctx) => {
            let view = crate::state_text_route::StateTextView {
                style: &target.style,
                runs: target.runs.clone(),
                paragraphs: target.paragraphs,
                text: target.text.clone(),
            };
            route_text_set_to_state(action, sctx, &view)
        }
        None => action,
    };
    let prefix = text_rows_prefix(obj);
    let opts = TextControlsOptions {
        include_box_controls: false,
        button_mode: target.is_button,
        hide_text_content: true,
        content_locked: obj.locked,
        text_translation: None,
        rows: Some(super::SectionRows::More),
    };
    // The More rows of the font controls never pick a font: nothing to collect.
    let mut no_font_requests = Vec::new();

    ui.add_space(4.0);
    inspector_section_header(ui, "Character");
    if target.is_button && state_ctx.is_some() {
        let mut unused_preview = None;
        ui.add_enabled_ui(false, |ui| {
            let _ = show_text_controls(
                ui,
                props,
                &slide.id,
                &obj.id,
                &target.style,
                &target.runs,
                &target.text,
                prefix,
                &[],
                None,
                target.autofit,
                target.point_text,
                opts,
                None,
                &mut no_font_requests,
                &mut unused_preview,
            );
            let _ = show_caps_row(
                ui,
                props,
                &slide.id,
                &obj.id,
                &target.style,
                &target.runs,
                &target.text,
                prefix,
                true,
            );
            let _ = show_underline_row(
                ui,
                props,
                &slide.id,
                &obj.id,
                &target.style,
                &target.runs,
                &target.text,
                prefix,
                true,
            );
        })
        .response
        .on_disabled_hover_text(tl!("Button text style is shared by all states"));
    } else {
        let mut preview = None;
        if let Some(action) = show_text_controls(
            ui,
            props,
            &slide.id,
            &obj.id,
            &target.style,
            &target.runs,
            &target.text,
            prefix,
            &[],
            None,
            target.autofit,
            target.point_text,
            opts,
            None,
            &mut no_font_requests,
            &mut preview,
        ) {
            actions_to_run.push(if target.is_button {
                action
            } else {
                route(action, &target)
            });
        }
        if let Some((wid, cmd)) = preview {
            let routed = if target.is_button {
                cmd
            } else {
                route(cmd, &target)
            };
            crate::drag_preview::submit_preview(ui.ctx(), wid, &slide.id, vec![routed]);
        }
        show_font_caps_and_underline(
            ui,
            props,
            (&slide.id, &obj.id),
            &target,
            prefix,
            &route,
            actions_to_run,
        );
    }

    ui.add_space(4.0);
    inspector_section_header(ui, "Paragraph");
    if target.is_button {
        let mut unused_preview = None;
        ui.add_enabled_ui(false, |ui| {
            let _ = show_paragraph_controls(
                ui,
                props,
                &slide.id,
                &obj.id,
                &target.runs,
                target.paragraphs,
                ctx.slides,
                &target.text,
                prefix,
                None,
                true,
                &mut unused_preview,
            );
        })
        .response
        .on_disabled_hover_text(tl!("Not available on buttons"));
    } else if target.empty_shape {
        ui.label(
            RichText::new(tl!("Type some text first."))
                .color(coursecraft_render::palette(ui.ctx()).text_secondary),
        );
    } else {
        let mut preview = None;
        if let Some(action) = show_paragraph_controls(
            ui,
            props,
            &slide.id,
            &obj.id,
            &target.runs,
            target.paragraphs,
            ctx.slides,
            &target.text,
            prefix,
            None,
            true,
            &mut preview,
        ) {
            actions_to_run.push(route(action, &target));
        }
        if let Some((wid, cmd)) = preview {
            let routed = route(cmd, &target);
            crate::drag_preview::submit_preview(ui.ctx(), wid, &slide.id, vec![routed]);
        }
        if let Some(action) = show_tab_stops_rows(
            ui,
            props,
            &slide.id,
            &obj.id,
            &target.text,
            target.paragraphs,
            prefix,
        ) {
            actions_to_run.push(route(action, &target));
        }
    }

    ui.add_space(4.0);
    inspector_section_header(ui, "Text Box");
    if target.is_button {
        ui.add_enabled_ui(false, |ui| {
            let _ = show_autofit_row(ui, &slide.id, &obj.id, prefix, Autofit::None);
        })
        .response
        .on_disabled_hover_text(tl!("Not available on buttons"));
        let mut preview = None;
        let box_resp = ui.add_enabled_ui(state_ctx.is_none(), |ui| {
            show_text_box_rows(
                ui,
                &slide.id,
                &obj.id,
                &target.style,
                target.point_text,
                false,
                &mut preview,
            )
        });
        if state_ctx.is_none() {
            if let Some(action) = box_resp.inner {
                actions_to_run.push(action);
            }
            if let Some((wid, cmd)) = preview {
                crate::drag_preview::submit_preview(ui.ctx(), wid, &slide.id, vec![cmd]);
            }
        } else {
            box_resp
                .response
                .on_disabled_hover_text(tl!("Button text style is shared by all states"));
        }
        ui.add_enabled_ui(false, |ui| {
            let _ = show_columns_rows(ui, "", "", &TextStyle::default(), prefix);
        })
        .response
        .on_disabled_hover_text(tl!("Not available on buttons"));
    } else {
        let mut preview = None;
        if let Some(action) = show_text_box_controls(
            ui,
            &slide.id,
            &obj.id,
            &target.style,
            prefix,
            target.autofit,
            target.point_text,
            &mut preview,
        ) {
            actions_to_run.push(route(action, &target));
        }
        if let Some((wid, cmd)) = preview {
            let routed = route(cmd, &target);
            crate::drag_preview::submit_preview(ui.ctx(), wid, &slide.id, vec![routed]);
        }
        if let Some(action) = show_columns_rows(ui, &slide.id, &obj.id, &target.style, prefix) {
            actions_to_run.push(route(action, &target));
        }
    }
}

pub(super) fn show_state_extras_list(
    editor: &mut Editor,
    ui: &mut Ui,
    session: &crate::StateEditSession,
    state: &coursecraft_course::StateDef,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let len = state.extras.len();
    for (idx, extra) in state.extras.iter().enumerate() {
        let is_selected = session.selected_extra.as_deref() == Some(extra.id.as_str());
        let kind_tag = match &extra.kind {
            coursecraft_course::StateExtraKind::Shape { .. } => tl!("Shape"),
            coursecraft_course::StateExtraKind::Image { .. } => tl!("Image"),
            coursecraft_course::StateExtraKind::Text { .. } => tl!("Text"),
            coursecraft_course::StateExtraKind::Path { .. } => tl!("Path"),
        };
        let extra_name = if extra.name.trim().is_empty() {
            extra.id.as_str()
        } else {
            extra.name.as_str()
        };
        let label = crate::i18n::translate_with(
            "{name} ({kind})",
            &[("name", extra_name), ("kind", kind_tag)],
        );
        ui.horizontal(|ui| {
            ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                let del_resp = crate::widgets::icon_button_danger(
                    ui,
                    coursecraft_render::Icon::X,
                    true,
                    tl!("Delete extra"),
                );
                if del_resp.clicked() {
                    actions_to_run.push((
                        "object.state_delete_extra",
                        serde_json::json!({
                            "slide": session.slide_id,
                            "object": session.object_id,
                            "state": session.state_name,
                            "extra": extra.id,
                        }),
                    ));
                    if is_selected && let Some(active) = editor.ui.editing_state.as_mut() {
                        active.selected_extra = None;
                    }
                }

                let down_resp = crate::widgets::icon_button_enabled_reason(
                    ui,
                    coursecraft_render::Icon::ArrowDown,
                    idx + 1 < len,
                    tl!("Move forward"),
                    tl!("Already last"),
                );
                if down_resp.clicked() {
                    actions_to_run.push((
                        "object.state_reorder_extra",
                        serde_json::json!({
                            "slide": session.slide_id,
                            "object": session.object_id,
                            "state": session.state_name,
                            "extra": extra.id,
                            "index": idx + 1,
                        }),
                    ));
                }

                let up_resp = crate::widgets::icon_button_enabled_reason(
                    ui,
                    coursecraft_render::Icon::ArrowUp,
                    idx > 0,
                    tl!("Move backward"),
                    tl!("Already first"),
                );
                if up_resp.clicked() {
                    actions_to_run.push((
                        "object.state_reorder_extra",
                        serde_json::json!({
                            "slide": session.slide_id,
                            "object": session.object_id,
                            "state": session.state_name,
                            "extra": extra.id,
                            "index": idx - 1,
                        }),
                    ));
                }

                let row_w = ui.available_width().max(32.0);
                let sel_resp = ui.add_sized(
                    [row_w, coursecraft_render::CONTROL_COMPACT],
                    egui::Button::selectable(is_selected, label),
                );
                if sel_resp.clicked()
                    && let Some(active) = editor.ui.editing_state.as_mut()
                {
                    active.selected_extra = Some(extra.id.clone());
                }
            });
        });
    }
    if session.selected_extra.is_some() {
        ui.add_space(4.0);
        if ui
            .add(
                egui::Button::new(RichText::new(tl!("Edit parent")).color(p.accent_text))
                    .frame(false)
                    .min_size(egui::vec2(24.0, 24.0)),
            )
            .clicked()
            && let Some(active) = editor.ui.editing_state.as_mut()
        {
            active.selected_extra = None;
        }
    }
}

/// Format inspector routed to a selected `StateExtra` via `object.state_update_extra`.
#[allow(clippy::too_many_arguments)]
pub(super) fn show_state_extra_properties(
    editor: &mut Editor,
    ui: &mut Ui,
    slide_id: &str,
    object_id: &str,
    state_name: &str,
    extra: &coursecraft_course::StateExtra,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let mut replace_image_requested = false;
    let rev = editor.session.revision;
    let extra_language = editor
        .ui
        .languages
        .canvas_language(&editor.session.course)
        .map(ToOwned::to_owned);
    let extra_changed = editor.ui.properties.extra_language != extra_language || {
        let props = &editor.ui.properties;
        props.extra_cache_key.0 != rev
            || props.extra_cache_key.1 != slide_id
            || props.extra_cache_key.2 != object_id
            || props.extra_cache_key.3 != state_name
            || props.extra_cache_key.4 != extra.id
    };
    if extra_changed {
        if editor.ui.properties.extra_cache_key.0 == rev
            && !editor.ui.properties.extra_cache_key.1.is_empty()
        {
            flush_state_extra_pending_edits(editor);
        }
        let rev = editor.session.revision;
        let props = &mut editor.ui.properties;
        props.extra_language = extra_language;
        props.extra_cache_key = (
            rev,
            slide_id.to_owned(),
            object_id.to_owned(),
            state_name.to_owned(),
            extra.id.clone(),
        );
        props.extra_name = extra.name.clone();
        props.extra_x = extra.frame.x;
        props.extra_y = extra.frame.y;
        props.extra_w = extra.frame.w;
        props.extra_h = extra.frame.h;
        props.extra_rotation = extra.rotation;
        props.extra_opacity = extra.opacity;
        props.extra_text = match &extra.kind {
            coursecraft_course::StateExtraKind::Text { text, .. } => text.clone(),
            coursecraft_course::StateExtraKind::Shape { text: Some(t), .. } => t.text.clone(),
            _ => String::new(),
        };
        props.extra_alt = match &extra.kind {
            coursecraft_course::StateExtraKind::Image { alt, .. } => alt.clone(),
            _ => String::new(),
        };
    }
    let extra_text_tr = crate::languages::property_translation(
        editor,
        &crate::languages::object_unit_id(
            &editor.session.course,
            slide_id,
            object_id,
            &format!("state/{state_name}/extra/{}/text", extra.id),
        ),
        coursecraft_course::LanguagePart::Slides,
    );
    let extra_alt_tr = crate::languages::property_translation(
        editor,
        &crate::languages::object_unit_id(
            &editor.session.course,
            slide_id,
            object_id,
            &format!("state/{state_name}/extra/{}/alt", extra.id),
        ),
        coursecraft_course::LanguagePart::Slides,
    );
    if extra_changed {
        crate::languages::PropertyLanguage::sync_field(
            extra_text_tr.clone(),
            &mut editor.ui.properties.extra_text,
        );
        crate::languages::PropertyLanguage::sync_field(
            extra_alt_tr.clone(),
            &mut editor.ui.properties.extra_alt,
        );
    }
    let default_shape = editor.session.course.editor.default_shape.as_ref();
    let props = &mut editor.ui.properties;

    let build_patch = |patch: Json| {
        (
            "object.state_update_extra",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "state": state_name,
                "extra": extra.id,
                "patch": patch,
            }),
        )
    };
    let push_patch = |patch: Json, actions_to_run: &mut Vec<(&'static str, Json)>| {
        actions_to_run.push(build_patch(patch));
    };

    inspector_row(ui, "ID", |ui| {
        ui.label(RichText::new(&extra.id).monospace().strong());
    });

    inspector_row(ui, "Name", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let r = crate::widgets::text_field_sized(
            ui,
            [rem_w, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut props.extra_name)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt("prop_extra_name"),
        );
        if is_committed(&r, ui) && props.extra_name != extra.name {
            push_patch(
                serde_json::json!({ "name": props.extra_name.trim() }),
                actions_to_run,
            );
        }
    });

    inspector_row(ui, "Opacity", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let r = ui.add_sized(
            [rem_w, coursecraft_render::CONTROL_COMPACT],
            egui::Slider::new(&mut props.extra_opacity, 0.0..=1.0)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(super::parse_opacity_percent),
        );
        let phase =
            crate::drag_preview::track_drag_value(ui, &r, &mut props.extra_opacity, extra.opacity);
        let op = coursecraft_course::clamp_opacity(props.extra_opacity);
        let valid = (op - extra.opacity).abs() > 1e-4;
        match phase {
            crate::drag_preview::DragPhase::Preview => {
                if valid {
                    crate::drag_preview::submit_preview(
                        ui.ctx(),
                        r.id,
                        slide_id,
                        vec![build_patch(serde_json::json!({ "opacity": op }))],
                    );
                } else {
                    crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
                }
            }
            crate::drag_preview::DragPhase::Commit if valid => {
                props.extra_opacity = op;
                push_patch(serde_json::json!({ "opacity": op }), actions_to_run);
            }
            _ => {}
        }
    });

    inspector_separator(ui);
    inspector_section_header(ui, "Position & size");

    let mut frame_changed = false;
    let mut frame_preview_id: Option<egui::Id> = None;
    inspector_row(ui, "X / Y", |ui| {
        let w = ((ui.available_width() - 8.0) * 0.5).max(30.0);
        let rx = ui.add_sized(
            [w, coursecraft_render::CONTROL_COMPACT],
            egui::DragValue::new(&mut props.extra_x)
                .speed(1.0)
                .prefix("X ")
                .suffix(" px"),
        );
        match crate::drag_preview::track_drag_value(ui, &rx, &mut props.extra_x, extra.frame.x) {
            crate::drag_preview::DragPhase::Preview => frame_preview_id = Some(rx.id),
            crate::drag_preview::DragPhase::Commit => frame_changed = true,
            _ => {}
        }
        let ry = ui.add_sized(
            [w, coursecraft_render::CONTROL_COMPACT],
            egui::DragValue::new(&mut props.extra_y)
                .speed(1.0)
                .prefix("Y ")
                .suffix(" px"),
        );
        match crate::drag_preview::track_drag_value(ui, &ry, &mut props.extra_y, extra.frame.y) {
            crate::drag_preview::DragPhase::Preview => frame_preview_id = Some(ry.id),
            crate::drag_preview::DragPhase::Commit => frame_changed = true,
            _ => {}
        }
    });
    inspector_row(ui, "W / H", |ui| {
        let w = ((ui.available_width() - 8.0) * 0.5).max(30.0);
        let rw = ui.add_sized(
            [w, coursecraft_render::CONTROL_COMPACT],
            egui::DragValue::new(&mut props.extra_w)
                .speed(1.0)
                .range(1.0..=10000.0)
                .prefix("W ")
                .suffix(" px"),
        );
        match crate::drag_preview::track_drag_value(ui, &rw, &mut props.extra_w, extra.frame.w) {
            crate::drag_preview::DragPhase::Preview => frame_preview_id = Some(rw.id),
            crate::drag_preview::DragPhase::Commit => frame_changed = true,
            _ => {}
        }
        let rh = ui.add_sized(
            [w, coursecraft_render::CONTROL_COMPACT],
            egui::DragValue::new(&mut props.extra_h)
                .speed(1.0)
                .range(1.0..=10000.0)
                .prefix("H ")
                .suffix(" px"),
        );
        match crate::drag_preview::track_drag_value(ui, &rh, &mut props.extra_h, extra.frame.h) {
            crate::drag_preview::DragPhase::Preview => frame_preview_id = Some(rh.id),
            crate::drag_preview::DragPhase::Commit => frame_changed = true,
            _ => {}
        }
    });
    let frame_finite = props.extra_x.is_finite()
        && props.extra_y.is_finite()
        && props.extra_w.is_finite()
        && props.extra_h.is_finite();
    let new_frame = coursecraft_course::Rect {
        x: props.extra_x,
        y: props.extra_y,
        w: props.extra_w.max(1.0),
        h: props.extra_h.max(1.0),
    };
    if let Some(wid) = frame_preview_id {
        if frame_finite && new_frame != extra.frame {
            crate::drag_preview::submit_preview(
                ui.ctx(),
                wid,
                slide_id,
                vec![build_patch(serde_json::json!({ "frame": new_frame }))],
            );
        } else {
            crate::drag_preview::clear_preview_for(ui.ctx(), wid);
        }
    }
    if frame_changed && frame_finite && new_frame != extra.frame {
        push_patch(serde_json::json!({ "frame": new_frame }), actions_to_run);
    }

    inspector_row(ui, "Rotation", |ui| {
        let r = ui.add_sized(
            [72.0, coursecraft_render::CONTROL_COMPACT],
            egui::DragValue::new(&mut props.extra_rotation)
                .speed(1.0)
                .suffix("°"),
        );
        let phase = crate::drag_preview::track_drag_value(
            ui,
            &r,
            &mut props.extra_rotation,
            extra.rotation,
        );
        let valid = props.extra_rotation.is_finite()
            && (props.extra_rotation - extra.rotation).abs() > 1e-3;
        match phase {
            crate::drag_preview::DragPhase::Preview => {
                if valid {
                    crate::drag_preview::submit_preview(
                        ui.ctx(),
                        r.id,
                        slide_id,
                        vec![build_patch(
                            serde_json::json!({ "rotation": props.extra_rotation }),
                        )],
                    );
                } else {
                    crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
                }
            }
            crate::drag_preview::DragPhase::Commit if valid => {
                push_patch(
                    serde_json::json!({ "rotation": props.extra_rotation }),
                    actions_to_run,
                );
            }
            _ => {}
        }
        let mut fh = extra.flip_h;
        if ui
            .selectable_label(fh, tl!("Flip H"))
            .on_hover_text(tl!("Flip horizontally"))
            .clicked()
        {
            fh = !fh;
            push_patch(serde_json::json!({ "flip_h": fh }), actions_to_run);
        }
        let mut fv = extra.flip_v;
        if ui
            .selectable_label(fv, tl!("Flip V"))
            .on_hover_text(tl!("Flip vertically"))
            .clicked()
        {
            fv = !fv;
            push_patch(serde_json::json!({ "flip_v": fv }), actions_to_run);
        }
    });

    inspector_separator(ui);
    match &extra.kind {
        coursecraft_course::StateExtraKind::Shape {
            shape,
            fill,
            outline,
            text,
            ..
        } => {
            inspector_section_header(ui, "Shape");
            inspector_row(ui, "Fill", |ui| {
                let mut c = fill.0.clone();
                if color_swatch_picker(ui, &mut c, "extra_shape_fill", 20.0, 4) {
                    let mut new_kind = extra.kind.clone();
                    if let coursecraft_course::StateExtraKind::Shape {
                        fill: ref mut f, ..
                    } = new_kind
                    {
                        *f = Color(c);
                    }
                    push_patch(serde_json::json!({ "kind": new_kind }), actions_to_run);
                }
            });
            let mut has_outline = outline.is_some();
            inspector_row(ui, "Outline", |ui| {
                if crate::widgets::checkbox(ui, &mut has_outline, tl!("Enabled")).changed() {
                    let mut new_kind = extra.kind.clone();
                    if let coursecraft_course::StateExtraKind::Shape {
                        outline: ref mut out,
                        ..
                    } = new_kind
                    {
                        *out = if has_outline {
                            Some(coursecraft_course::Outline {
                                color: Color("#222222".to_owned()),
                                width: 2.0,
                                dash: coursecraft_course::DashStyle::Solid,
                                dash_pattern: None,
                                join: coursecraft_course::LineJoin::Miter,
                                miter_limit: None,
                                cap: Default::default(),
                                gradient: None,
                            })
                        } else {
                            None
                        };
                    }
                    push_patch(serde_json::json!({ "kind": new_kind }), actions_to_run);
                }
                if let Some(out) = outline {
                    let mut c = out.color.0.clone();
                    if color_swatch_picker(ui, &mut c, "extra_shape_outline", 20.0, 4) {
                        let mut new_kind = extra.kind.clone();
                        if let coursecraft_course::StateExtraKind::Shape {
                            outline: Some(ref mut o),
                            ..
                        } = new_kind
                        {
                            o.color = Color(c);
                        }
                        push_patch(serde_json::json!({ "kind": new_kind }), actions_to_run);
                    }
                }
            });
            if coursecraft_course::shape_allows_text(*shape) {
                inspector_row(ui, "Text", |ui| match &extra_text_tr {
                    Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                        crate::languages::show_needs_main_language_notice(ui);
                    }
                    Some(
                        tr @ crate::languages::PropertyTranslation::Unit {
                            language,
                            unit_id,
                            value,
                            source,
                        },
                    ) => {
                        let rem_w = ui.available_width().max(30.0);
                        let mut edit = TextEdit::singleline(&mut props.extra_text)
                            .align(egui::Align2::LEFT_CENTER)
                            .id_salt("prop_extra_shape_text");
                        if let Some(hint) = tr.hint() {
                            edit = edit.hint_text(hint);
                        }
                        let r = crate::widgets::text_field_sized(
                            ui,
                            [rem_w, coursecraft_render::CONTROL_COMPACT],
                            edit,
                        );
                        if is_committed(&r, ui) && props.extra_text != *value {
                            actions_to_run.push(crate::languages::set_property_translation_action(
                                language,
                                unit_id,
                                source,
                                &props.extra_text,
                            ));
                        }
                    }
                    None => {
                        let rem_w = ui.available_width().max(30.0);
                        let r = crate::widgets::text_field_sized(
                            ui,
                            [rem_w, coursecraft_render::CONTROL_COMPACT],
                            TextEdit::singleline(&mut props.extra_text)
                                .align(egui::Align2::LEFT_CENTER)
                                .id_salt("prop_extra_shape_text"),
                        );
                        let cur = text.as_ref().map_or("", |t| t.text.as_str());
                        if is_committed(&r, ui) && props.extra_text != cur {
                            let fill_color = fill.clone();
                            let mut new_kind = extra.kind.clone();
                            if let coursecraft_course::StateExtraKind::Shape {
                                text: ref mut st,
                                ..
                            } = new_kind
                            {
                                let (default_style, default_autofit) =
                                    crate::properties::default_shape_text_style_for_default(
                                        default_shape,
                                        &fill_color,
                                    );
                                let entry =
                                    st.get_or_insert_with(|| coursecraft_course::ShapeText {
                                        text: String::new(),
                                        style: default_style,
                                        runs: Vec::new(),
                                        paragraphs: Vec::new(),
                                        autofit: default_autofit,
                                    });
                                entry.text = props.extra_text.clone();
                                entry.runs.clear();
                            }
                            push_patch(serde_json::json!({ "kind": new_kind }), actions_to_run);
                        }
                    }
                });
            }
        }
        coursecraft_course::StateExtraKind::Text { text, style, .. } => {
            inspector_section_header(ui, "Text");
            inspector_row(ui, "Text", |ui| match &extra_text_tr {
                Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                    crate::languages::show_needs_main_language_notice(ui);
                }
                Some(
                    tr @ crate::languages::PropertyTranslation::Unit {
                        language,
                        unit_id,
                        value,
                        source,
                    },
                ) => {
                    let rem_w = ui.available_width().max(30.0);
                    let mut edit =
                        TextEdit::multiline(&mut props.extra_text).id_salt("prop_extra_text_body");
                    if let Some(hint) = tr.hint() {
                        edit = edit.hint_text(hint);
                    }
                    let r = crate::widgets::text_field_sized(ui, [rem_w, 56.0], edit);
                    if is_committed(&r, ui) && props.extra_text != *value {
                        actions_to_run.push(crate::languages::set_property_translation_action(
                            language,
                            unit_id,
                            source,
                            &props.extra_text,
                        ));
                    }
                }
                None => {
                    let rem_w = ui.available_width().max(30.0);
                    let r = crate::widgets::text_field_sized(
                        ui,
                        [rem_w, 56.0],
                        TextEdit::multiline(&mut props.extra_text).id_salt("prop_extra_text_body"),
                    );
                    if is_committed(&r, ui) && props.extra_text != *text {
                        let mut new_kind = extra.kind.clone();
                        if let coursecraft_course::StateExtraKind::Text {
                            text: ref mut t,
                            runs: ref mut rns,
                            ..
                        } = new_kind
                        {
                            *t = props.extra_text.clone();
                            rns.clear();
                        }
                        push_patch(serde_json::json!({ "kind": new_kind }), actions_to_run);
                    }
                }
            });
            inspector_row(ui, "Colour", |ui| {
                let mut c = style.color.0.clone();
                if color_swatch_picker(ui, &mut c, "extra_text_color", 20.0, 4) {
                    let mut new_kind = extra.kind.clone();
                    if let coursecraft_course::StateExtraKind::Text {
                        style: ref mut st, ..
                    } = new_kind
                    {
                        st.color = Color(c);
                    }
                    push_patch(serde_json::json!({ "kind": new_kind }), actions_to_run);
                }
            });
        }
        coursecraft_course::StateExtraKind::Image { src, alt, .. } => {
            inspector_section_header(ui, "Image");
            inspector_row(ui, "File", |ui| {
                let name = src.rsplit('/').next().unwrap_or(src);
                ui.label(name).on_hover_text(src);
                if ui
                    .add(egui::Button::new(tl!("Replace…")).min_size(egui::vec2(24.0, 24.0)))
                    .clicked()
                {
                    replace_image_requested = true;
                }
            });
            inspector_row(ui, "Alt text", |ui| match &extra_alt_tr {
                Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                    crate::languages::show_needs_main_language_notice(ui);
                }
                Some(
                    tr @ crate::languages::PropertyTranslation::Unit {
                        language,
                        unit_id,
                        value,
                        source,
                    },
                ) => {
                    let rem_w = ui.available_width().max(30.0);
                    let mut edit = TextEdit::singleline(&mut props.extra_alt)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt("prop_extra_alt");
                    if let Some(hint) = tr.hint() {
                        edit = edit.hint_text(hint);
                    }
                    let r = crate::widgets::text_field_sized(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        edit,
                    );
                    if is_committed(&r, ui) && props.extra_alt != *value {
                        actions_to_run.push(crate::languages::set_property_translation_action(
                            language,
                            unit_id,
                            source,
                            &props.extra_alt,
                        ));
                    }
                }
                None => {
                    let rem_w = ui.available_width().max(30.0);
                    let r = crate::widgets::text_field_sized(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        TextEdit::singleline(&mut props.extra_alt)
                            .align(egui::Align2::LEFT_CENTER)
                            .id_salt("prop_extra_alt"),
                    );
                    if is_committed(&r, ui) && props.extra_alt != *alt {
                        let mut new_kind = extra.kind.clone();
                        if let coursecraft_course::StateExtraKind::Image {
                            alt: ref mut a, ..
                        } = new_kind
                        {
                            *a = props.extra_alt.clone();
                        }
                        push_patch(serde_json::json!({ "kind": new_kind }), actions_to_run);
                    }
                }
            });
        }
        coursecraft_course::StateExtraKind::Path { path } => {
            inspector_section_header(ui, "Path");
            inspector_row(ui, "Stroke", |ui| {
                let mut c = path.outline.color.0.clone();
                if color_swatch_picker(ui, &mut c, "extra_path_stroke", 20.0, 4) {
                    let mut new_kind = extra.kind.clone();
                    if let coursecraft_course::StateExtraKind::Path { path: ref mut pt } = new_kind
                    {
                        pt.outline.color = Color(c);
                    }
                    push_patch(serde_json::json!({ "kind": new_kind }), actions_to_run);
                }
            });
        }
    }

    inspector_separator(ui);
    inspector_section_header(ui, "Effects");
    let mut has_shadow = extra.shadow.is_some();
    inspector_row(ui, "Shadow", |ui| {
        if crate::widgets::checkbox(ui, &mut has_shadow, tl!("Enabled")).changed() {
            let val = if has_shadow {
                serde_json::json!({ "color": "#00000044", "offset_x": 0.0, "offset_y": 4.0, "blur": 8.0 })
            } else {
                Json::Null
            };
            push_patch(serde_json::json!({ "shadow": val }), actions_to_run);
        }
    });
    let mut has_glow = extra.glow.is_some();
    inspector_row(ui, "Glow", |ui| {
        if crate::widgets::checkbox(ui, &mut has_glow, tl!("Enabled")).changed() {
            let val = if has_glow {
                serde_json::json!({ "color": "#1166CC88", "size": 8.0 })
            } else {
                Json::Null
            };
            push_patch(serde_json::json!({ "glow": val }), actions_to_run);
        }
    });
    if replace_image_requested {
        editor.pending_image_pick = Some(crate::PendingImagePick::StateExtraReplace {
            slide: slide_id.to_owned(),
            object: object_id.to_owned(),
            state: state_name.to_owned(),
            extra: extra.id.clone(),
        });
        editor.request(crate::EditorRequest::PickImage);
    }
}

fn show_autofit_row(
    ui: &mut Ui,
    slide_id: &str,
    obj_id: &str,
    id_prefix: &str,
    autofit: Autofit,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    let allow_grow = !id_prefix.starts_with("shape");
    inspector_row(ui, "Autofit", |ui| {
        let selected = match autofit {
            Autofit::None => tl!("Off"),
            Autofit::Shrink => tl!("Shrink text on overflow"),
            Autofit::Grow => tl!("Resize box to fit text"),
            Autofit::Scroll => tl!("Scroll text on overflow"),
        };
        let mut chosen = None;
        let rem_w = ui.available_width().max(30.0);
        crate::widgets::styled_combo(ui, ("autofit", id_prefix, obj_id), rem_w)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(autofit == Autofit::None, tl!("Off"))
                    .clicked()
                {
                    chosen = Some(Autofit::None);
                }
                if ui
                    .selectable_label(autofit == Autofit::Shrink, tl!("Shrink text on overflow"))
                    .clicked()
                {
                    chosen = Some(Autofit::Shrink);
                }
                if allow_grow
                    && ui
                        .selectable_label(autofit == Autofit::Grow, tl!("Resize box to fit text"))
                        .clicked()
                {
                    chosen = Some(Autofit::Grow);
                }
                if allow_grow
                    && ui
                        .selectable_label(
                            autofit == Autofit::Scroll,
                            tl!("Scroll text on overflow"),
                        )
                        .on_hover_text(tl!(
                            "The learner scrolls text that is taller than its box. Text in columns, turned text and a turned or draggable box do not scroll."
                        ))
                        .clicked()
                {
                    chosen = Some(Autofit::Scroll);
                }
            });
        if let Some(value) = chosen
            && value != autofit
        {
            let autofit_str = match value {
                Autofit::None => "none",
                Autofit::Shrink => "shrink",
                Autofit::Grow => "grow",
                Autofit::Scroll => "scroll",
            };
            action_to_run = Some((
                "object.set_autofit",
                serde_json::json!({
                    "slide": slide_id,
                    "object": obj_id,
                    "autofit": autofit_str,
                }),
            ));
        }
    });
    action_to_run
}

fn show_text_box_rows(
    ui: &mut Ui,
    slide_id: &str,
    obj_id: &str,
    style: &TextStyle,
    point_text: bool,
    hide_valign: bool,
    preview_out: &mut Option<(egui::Id, (&'static str, Json))>,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    if hide_valign {
        // A table cell's vertical alignment lives in Table › Layout, where
        // it applies across the selected range; the style's own valign is
        // not the cell's.
    } else {
        inspector_row(ui, "Vertical align", |ui| {
            let cur_valign = style.valign;
            for (valign, name) in [
                (VAlign::Top, "top"),
                (VAlign::Middle, "middle"),
                (VAlign::Bottom, "bottom"),
            ] {
                let label = match valign {
                    VAlign::Top => tl!("Top"),
                    VAlign::Middle => tl!("Middle"),
                    VAlign::Bottom => tl!("Bottom"),
                };
                if ui.selectable_label(cur_valign == valign, label).clicked()
                    && cur_valign != valign
                {
                    action_to_run = Some((
                        "text.set_paragraph",
                        serde_json::json!({ "slide": slide_id, "object": obj_id, "valign": name }),
                    ));
                }
            }
        });
    }

    inspector_row(ui, "Wrap", |ui| {
        let mut wrap = style.wrap;
        let resp = crate::widgets::checkbox(ui, &mut wrap, tl!("Wrap text"));
        let resp = if point_text {
            resp.on_hover_text(tl!(
                "Fits width to text. Turn on wrap or drag a side handle for fixed width."
            ))
        } else {
            resp
        };
        if resp.changed() {
            action_to_run = Some((
                "text.set_paragraph",
                serde_json::json!({ "slide": slide_id, "object": obj_id, "wrap": wrap }),
            ));
        }
    });

    inspector_row(ui, "Direction", |ui| {
        let cur_dir = style.direction;
        ui.horizontal_wrapped(|ui| {
        for (dir, name, label) in [
            (
                coursecraft_course::TextDirection::Horizontal,
                "horizontal",
                tl!("Horizontal"),
            ),
            (
                coursecraft_course::TextDirection::Vertical,
                "vertical",
                tl!("Rotate all text 90°"),
            ),
            (
                coursecraft_course::TextDirection::Vertical270,
                "vertical270",
                tl!("Rotate all text 270°"),
            ),
            (
                coursecraft_course::TextDirection::Stacked,
                "stacked",
                tl!("Stacked"),
            ),
        ] {
            if ui.selectable_label(cur_dir == dir, label).clicked() && cur_dir != dir {
                action_to_run = Some((
                    "text.set_paragraph",
                    serde_json::json!({ "slide": slide_id, "object": obj_id, "direction": name }),
                ));
            }
        }});
    });

    inspector_row(ui, "Insets", |ui| {
        let base_ins = style.insets.unwrap_or_default();
        let mut ins = base_ins;
        let mut changed = false;
        let mut preview_side: Option<(egui::Id, coursecraft_course::TextInsets)> = None;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for pair in [
                [(0, "L", base_ins.left), (1, "T", base_ins.top)],
                [(2, "R", base_ins.right), (3, "B", base_ins.bottom)],
            ] {
                ui.horizontal(|ui| {
                    for (idx, label, orig) in pair {
                        ui.label(label);
                        // The insets come from the document every frame: edit a buffer and
                        // commit once, so a drag or a typed number is one undo step.
                        let id = ui.make_persistent_id(("prop_text_inset", obj_id, label));
                        let mut value = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(orig);
                        let resp = ui.add(
                            DragValue::new(&mut value)
                                .speed(0.5)
                                .range(0.0..=200.0)
                                .max_decimals(1)
                                .suffix(" px"),
                        );
                        let phase =
                            crate::drag_preview::track_drag_value(ui, &resp, &mut value, orig);
                        let valid_and_changed = value.is_finite() && value != orig;
                        match phase {
                            crate::drag_preview::DragPhase::Preview => {
                                ui.data_mut(|d| d.insert_temp(id, value));
                                if valid_and_changed {
                                    let mut preview_ins = base_ins;
                                    match idx {
                                        0 => preview_ins.left = value,
                                        1 => preview_ins.top = value,
                                        2 => preview_ins.right = value,
                                        _ => preview_ins.bottom = value,
                                    }
                                    preview_side = Some((resp.id, preview_ins));
                                } else {
                                    crate::drag_preview::clear_preview_for(ui.ctx(), resp.id);
                                }
                            }
                            crate::drag_preview::DragPhase::Commit => {
                                ui.data_mut(|d| d.remove::<f32>(id));
                                if valid_and_changed {
                                    match idx {
                                        0 => ins.left = value,
                                        1 => ins.top = value,
                                        2 => ins.right = value,
                                        _ => ins.bottom = value,
                                    }
                                    changed = true;
                                }
                            }
                            crate::drag_preview::DragPhase::Cancelled
                            | crate::drag_preview::DragPhase::Idle => {
                                ui.data_mut(|d| d.remove::<f32>(id));
                            }
                        }
                    }
                });
            }
        });
        if let Some((wid, preview_ins)) = preview_side {
            *preview_out = Some((
                wid,
                (
                    "text.set_paragraph",
                    serde_json::json!({ "slide": slide_id, "object": obj_id, "insets": preview_ins }),
                ),
            ));
        }
        if changed {
            action_to_run = Some((
                "text.set_paragraph",
                serde_json::json!({ "slide": slide_id, "object": obj_id, "insets": ins }),
            ));
        }
    });
    action_to_run
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show_text_box_controls(
    ui: &mut Ui,
    slide_id: &str,
    obj_id: &str,
    style: &TextStyle,
    id_prefix: &str,
    autofit: Option<Autofit>,
    point_text: bool,
    preview_out: &mut Option<(egui::Id, (&'static str, Json))>,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    if let Some(autofit) = autofit
        && let Some(action) = show_autofit_row(ui, slide_id, obj_id, id_prefix, autofit)
    {
        action_to_run = Some(action);
    }
    if let Some(action) =
        show_text_box_rows(ui, slide_id, obj_id, style, point_text, false, preview_out)
    {
        action_to_run = Some(action);
    }
    action_to_run
}

fn caps_label(caps: TextCaps) -> &'static str {
    match caps {
        TextCaps::None => tl!("None"),
        TextCaps::AllCaps => tl!("All caps"),
        TextCaps::SmallCaps => tl!("Small caps"),
    }
}

fn caps_name(caps: TextCaps) -> &'static str {
    match caps {
        TextCaps::None => "none",
        TextCaps::AllCaps => "all_caps",
        TextCaps::SmallCaps => "small_caps",
    }
}

fn underline_style_label(style: Option<UnderlineStyle>) -> &'static str {
    match style {
        None => tl!("None"),
        Some(UnderlineStyle::Single) => tl!("Single"),
        Some(UnderlineStyle::Double) => tl!("Double"),
        Some(UnderlineStyle::Dotted) => tl!("Dotted"),
        Some(UnderlineStyle::Dashed) => tl!("Dashed"),
        Some(UnderlineStyle::Thick) => tl!("Thick"),
        Some(UnderlineStyle::Wavy) => tl!("Wavy"),
    }
}

fn underline_style_name(style: UnderlineStyle) -> &'static str {
    match style {
        UnderlineStyle::Single => "single",
        UnderlineStyle::Double => "double",
        UnderlineStyle::Dotted => "dotted",
        UnderlineStyle::Dashed => "dashed",
        UnderlineStyle::Thick => "thick",
        UnderlineStyle::Wavy => "wavy",
    }
}

fn tab_kind_label(kind: TabStopKind) -> &'static str {
    match kind {
        TabStopKind::Left => tl!("Left"),
        TabStopKind::Center => tl!("Centre"),
        TabStopKind::Right => tl!("Right"),
        TabStopKind::Decimal => tl!("Decimal"),
    }
}

fn resolve_char_target(
    ui: &Ui,
    props: &PropertiesState,
    slide_id: &str,
    obj_id: &str,
    id_prefix: &str,
    button_mode: bool,
    current_text: &str,
) -> (TextStyleTarget, (usize, usize), usize) {
    let text_edit_id = egui::Id::unique(("prop_text_body", id_prefix));
    let target = resolve_text_style_target(ui, props, text_edit_id, slide_id, obj_id, button_mode);
    let total_chars = current_text.chars().count();
    let (char_range, cursor_pos) = match target {
        TextStyleTarget::Selection(s, e) => ((s, e), s),
        TextStyleTarget::Caret(pos) => ((0, 0), pos),
        TextStyleTarget::WholeObject => ((0, total_chars), total_chars),
    };
    (target, char_range, cursor_pos)
}

fn pending_caret_patch<'a>(
    props: &'a mut PropertiesState,
    slide_id: &str,
    obj_id: &str,
    cursor: usize,
) -> &'a mut coursecraft_course::TextRunPatch {
    let entry = props
        .pending_caret_style
        .get_or_insert_with(|| PendingCaretStyle {
            slide: slide_id.to_owned(),
            object: obj_id.to_owned(),
            cell: None,
            cursor,
            patch: coursecraft_course::TextRunPatch::default(),
        });
    if entry.slide != slide_id
        || entry.object != obj_id
        || entry.cell.is_some()
        || entry.cursor != cursor
    {
        *entry = PendingCaretStyle {
            slide: slide_id.to_owned(),
            object: obj_id.to_owned(),
            cell: None,
            cursor,
            patch: coursecraft_course::TextRunPatch::default(),
        };
    }
    &mut entry.patch
}

fn range_uniform<T: PartialEq>(
    runs: &[TextRun],
    range: (usize, usize),
    f: impl Fn(Option<&TextRun>) -> T,
) -> Option<T> {
    if runs.is_empty() {
        return Some(f(None));
    }
    let (start, end) = (range.0.min(range.1), range.0.max(range.1));
    if start == end {
        return Some(f(run_at_caret(runs, start)));
    }
    let mut offset = 0usize;
    let mut first: Option<T> = None;
    for run in runs {
        let run_start = offset;
        offset = offset.saturating_add(run.text.chars().count());
        if offset > start && run_start < end {
            let val = f(Some(run));
            match &first {
                None => first = Some(val),
                Some(prev) if *prev != val => return None,
                Some(_) => {}
            }
        }
    }
    first.or_else(|| Some(f(None)))
}

#[allow(clippy::too_many_arguments)]
fn show_caps_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    obj_id: &str,
    style: &TextStyle,
    runs: &[TextRun],
    current_text: &str,
    id_prefix: &str,
    button_mode: bool,
) -> Option<(&'static str, Json)> {
    let (target, char_range, cursor_pos) = resolve_char_target(
        ui,
        props,
        slide_id,
        obj_id,
        id_prefix,
        button_mode,
        current_text,
    );
    let mut current_caps = match target {
        TextStyleTarget::Selection(s, e) => range_uniform(runs, (s, e), |r| {
            r.and_then(|r| r.caps).unwrap_or(style.caps)
        }),
        TextStyleTarget::Caret(pos) => {
            let from_run = run_at_caret(runs, pos)
                .and_then(|r| r.caps)
                .unwrap_or(style.caps);
            Some(from_run)
        }
        TextStyleTarget::WholeObject => range_uniform(runs, (0, char_range.1), |r| {
            r.and_then(|r| r.caps).unwrap_or(style.caps)
        }),
    };
    if let TextStyleTarget::Caret(pos) = target
        && let Some(pending) = props.pending_caret_style.as_ref().filter(|p| {
            p.slide == slide_id && p.object == obj_id && p.cell.is_none() && p.cursor == pos
        })
        && let Some(c) = pending.patch.caps
    {
        current_caps = Some(c);
    }
    let selected_text = current_caps.map_or_else(|| tl!("Mixed"), caps_label);
    let mut action = None;
    inspector_row(ui, "Caps", |ui| {
        egui::ComboBox::from_id_salt((id_prefix, "caps"))
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                for option in [TextCaps::None, TextCaps::AllCaps, TextCaps::SmallCaps] {
                    if ui
                        .selectable_label(current_caps == Some(option), caps_label(option))
                        .clicked()
                    {
                        if let TextStyleTarget::Caret(_) = target {
                            pending_caret_patch(props, slide_id, obj_id, cursor_pos).caps =
                                Some(option);
                        } else {
                            let (start, end) = match target {
                                TextStyleTarget::Selection(s, e) => (s, e),
                                _ => (0, 0),
                            };
                            action = Some((
                                "text.style_range",
                                serde_json::json!({
                                    "slide": slide_id,
                                    "object": obj_id,
                                    "start": start,
                                    "end": end,
                                    "caps": caps_name(option),
                                }),
                            ));
                        }
                    }
                }
            });
    });
    action
}

#[allow(clippy::too_many_arguments)]
fn show_underline_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    obj_id: &str,
    style: &TextStyle,
    runs: &[TextRun],
    current_text: &str,
    id_prefix: &str,
    button_mode: bool,
) -> Option<(&'static str, Json)> {
    let (target, char_range, cursor_pos) = resolve_char_target(
        ui,
        props,
        slide_id,
        obj_id,
        id_prefix,
        button_mode,
        current_text,
    );
    let style_of = |r: Option<&TextRun>| {
        let u = r.and_then(|r| r.underline).unwrap_or(style.underline);
        if !u {
            None
        } else {
            Some(
                r.and_then(|r| r.underline_style)
                    .or(style.underline_style)
                    .unwrap_or(UnderlineStyle::Single),
            )
        }
    };
    let color_of = |r: Option<&TextRun>| {
        r.and_then(|r| r.underline_color.as_ref())
            .or(style.underline_color.as_ref())
            .map(|c| c.0.clone())
    };
    let mut current_style: Option<Option<UnderlineStyle>> = match target {
        TextStyleTarget::Selection(s, e) => range_uniform(runs, (s, e), style_of),
        TextStyleTarget::Caret(pos) => Some(style_of(run_at_caret(runs, pos))),
        TextStyleTarget::WholeObject => range_uniform(runs, (0, char_range.1), style_of),
    };
    let mut color_uniform: Option<Option<String>> = match target {
        TextStyleTarget::Selection(s, e) => range_uniform(runs, (s, e), color_of),
        TextStyleTarget::Caret(pos) => Some(color_of(run_at_caret(runs, pos))),
        TextStyleTarget::WholeObject => range_uniform(runs, (0, char_range.1), color_of),
    };
    if let TextStyleTarget::Caret(pos) = target
        && let Some(pending) = props.pending_caret_style.as_ref().filter(|p| {
            p.slide == slide_id && p.object == obj_id && p.cell.is_none() && p.cursor == pos
        })
    {
        if pending.patch.underline == Some(false) {
            current_style = Some(None);
        } else if let Some(Some(s)) = pending.patch.underline_style {
            current_style = Some(Some(s));
        } else if pending.patch.underline == Some(true) {
            let eff = if pending.patch.underline_style == Some(None) {
                UnderlineStyle::Single
            } else {
                current_style.flatten().unwrap_or(UnderlineStyle::Single)
            };
            current_style = Some(Some(eff));
        } else if pending.patch.underline_style == Some(None) {
            current_style = Some(current_style.flatten().map(|_| UnderlineStyle::Single));
        }
        if let Some(uc) = &pending.patch.underline_color {
            color_uniform = Some(uc.as_ref().map(|c| c.0.clone()));
        }
    }
    let current_color = color_uniform.as_ref().and_then(Clone::clone);
    let can_reset_color = color_uniform != Some(None);
    let selected_text = current_style.map_or_else(|| tl!("Mixed"), underline_style_label);
    let mut action = None;
    let (start, end) = match target {
        TextStyleTarget::Selection(s, e) => (s, e),
        _ => (0, 0),
    };
    inspector_row(ui, "Underline", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            egui::ComboBox::from_id_salt((id_prefix, "underline_style"))
                .width(76.0)
                .height(260.0)
                .selected_text(selected_text)
                .show_ui(ui, |ui| {
                    let options = [
                        None,
                        Some(UnderlineStyle::Single),
                        Some(UnderlineStyle::Double),
                        Some(UnderlineStyle::Dotted),
                        Some(UnderlineStyle::Dashed),
                        Some(UnderlineStyle::Thick),
                        Some(UnderlineStyle::Wavy),
                    ];
                    for opt in options {
                        if ui
                            .selectable_label(
                                current_style == Some(opt),
                                underline_style_label(opt),
                            )
                            .clicked()
                        {
                            if let TextStyleTarget::Caret(_) = target {
                                let patch =
                                    pending_caret_patch(props, slide_id, obj_id, cursor_pos);
                                match opt {
                                    None => {
                                        patch.underline = Some(false);
                                        patch.underline_style = Some(None);
                                    }
                                    Some(s) => {
                                        patch.underline = Some(true);
                                        patch.underline_style = Some(Some(s));
                                    }
                                }
                            } else {
                                action = Some(match opt {
                                    None => (
                                        "text.style_range",
                                        serde_json::json!({
                                            "slide": slide_id,
                                            "object": obj_id,
                                            "start": start,
                                            "end": end,
                                            "underline": false,
                                            "underline_style": Json::Null,
                                        }),
                                    ),
                                    Some(s) => (
                                        "text.style_range",
                                        serde_json::json!({
                                            "slide": slide_id,
                                            "object": obj_id,
                                            "start": start,
                                            "end": end,
                                            "underline": true,
                                            "underline_style": underline_style_name(s),
                                        }),
                                    ),
                                });
                            }
                        }
                    }
                });
            let mut hex = current_color.unwrap_or_default();
            if color_swatch_picker(ui, &mut hex, "prop_underline_color", 18.0, 4) && !hex.is_empty()
            {
                if let TextStyleTarget::Caret(_) = target {
                    pending_caret_patch(props, slide_id, obj_id, cursor_pos).underline_color =
                        Some(Some(Color(hex)));
                } else {
                    action = Some((
                        "text.style_range",
                        serde_json::json!({
                            "slide": slide_id,
                            "object": obj_id,
                            "start": start,
                            "end": end,
                            "underline_color": hex,
                        }),
                    ));
                }
            }
            if ui
                .add_enabled(
                    can_reset_color,
                    egui::Button::new(tl!("Reset"))
                        .small()
                        .min_size(vec2(24.0, 24.0)),
                )
                .on_hover_text(tl!("Match text colour"))
                .clicked()
            {
                if let TextStyleTarget::Caret(_) = target {
                    pending_caret_patch(props, slide_id, obj_id, cursor_pos).underline_color =
                        Some(None);
                } else {
                    action = Some((
                        "text.style_range",
                        serde_json::json!({
                            "slide": slide_id,
                            "object": obj_id,
                            "start": start,
                            "end": end,
                            "underline_color": Json::Null,
                        }),
                    ));
                }
            }
        });
    });
    action
}

fn show_tab_stops_rows(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    obj_id: &str,
    current_text: &str,
    paragraphs: &[Paragraph],
    id_prefix: &str,
) -> Option<(&'static str, Json)> {
    let text_edit_id = egui::Id::unique(("prop_text_body", id_prefix));
    let cursor_range =
        egui::TextEdit::load_state(ui.ctx(), text_edit_id).and_then(|s| s.cursor.char_range());
    let matching_inline = props
        .inline_selection
        .as_ref()
        .filter(|(s, o, _, _)| s == slide_id && o == obj_id);
    let has_selection = cursor_range.is_some() || matching_inline.is_some();
    let (para_start, para_end) = if let Some(cr) = cursor_range
        && !cr.is_empty()
    {
        let sorted = cr.as_sorted_char_range();
        coursecraft_course::text::paragraph_range_at(current_text, sorted.start.0, sorted.end.0)
    } else if let Some((_, _, inline_range, inline_cursor)) = matching_inline {
        let (s, e) = inline_range.unwrap_or((*inline_cursor, *inline_cursor));
        coursecraft_course::text::paragraph_range_at(current_text, s, e)
    } else if let Some(cr) = cursor_range {
        let sorted = cr.as_sorted_char_range();
        coursecraft_course::text::paragraph_range_at(current_text, sorted.start.0, sorted.end.0)
    } else {
        (0, coursecraft_course::text::paragraph_count(current_text))
    };
    let paragraph_styles = paragraphs_for(current_text, paragraphs);
    let current_para = paragraph_styles
        .get(para_start)
        .cloned()
        .unwrap_or_default();

    let mut action = None;
    let interval = current_para
        .default_tab_stop
        .unwrap_or(coursecraft_course::DEFAULT_TAB_INTERVAL);
    let interval_id =
        ui.make_persistent_id(("prop_tab_interval", id_prefix, slide_id, obj_id, para_start));
    inspector_row(ui, "Tab interval", |ui| {
        let (_, committed) = crate::grid_panel::committed_drag(ui, interval_id, interval, |d| {
            d.range(coursecraft_course::MIN_TAB_INTERVAL..=coursecraft_course::MAX_TAB_INTERVAL)
                .speed(1.0)
                .max_decimals(1)
                .suffix(" px")
        });
        if let Some(new_val) = committed
            && new_val.is_finite()
        {
            let clamped = new_val.clamp(
                coursecraft_course::MIN_TAB_INTERVAL,
                coursecraft_course::MAX_TAB_INTERVAL,
            );
            if (clamped - interval).abs() > 0.01 {
                let mut params = serde_json::json!({
                    "slide": slide_id,
                    "object": obj_id,
                    "default_tab_stop": clamped,
                });
                if has_selection {
                    params["start"] = serde_json::json!(para_start);
                    params["end"] = serde_json::json!(para_end.max(para_start + 1));
                }
                action = Some(("text.set_paragraphs", params));
            }
        }
    });

    let mut stops = current_para.tab_stops.clone();
    let mut stops_changed = false;
    let mut remove_idx: Option<usize> = None;
    inspector_row(ui, "Tab stops", |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (idx, stop) in stops.iter_mut().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let pos_id = ui.make_persistent_id((
                        "prop_tab_stop_pos",
                        id_prefix,
                        slide_id,
                        obj_id,
                        para_start,
                        idx,
                    ));
                    let (_, committed_pos) =
                        crate::grid_panel::committed_drag(ui, pos_id, stop.pos, |d| {
                            d.range(0.0..=coursecraft_course::MAX_TAB_POS)
                                .speed(1.0)
                                .max_decimals(1)
                                .suffix(" px")
                        });
                    if let Some(new_pos) = committed_pos
                        && new_pos.is_finite()
                    {
                        let clamped = new_pos.clamp(0.0, coursecraft_course::MAX_TAB_POS);
                        if (clamped - stop.pos).abs() > 0.01 {
                            stop.pos = clamped;
                            stops_changed = true;
                        }
                    }
                    egui::ComboBox::from_id_salt((id_prefix, "tab_kind", idx))
                        .width(66.0)
                        .selected_text(tab_kind_label(stop.kind))
                        .show_ui(ui, |ui| {
                            for kind in [
                                TabStopKind::Left,
                                TabStopKind::Center,
                                TabStopKind::Right,
                                TabStopKind::Decimal,
                            ] {
                                if ui
                                    .selectable_label(stop.kind == kind, tab_kind_label(kind))
                                    .clicked()
                                    && stop.kind != kind
                                {
                                    stop.kind = kind;
                                    stops_changed = true;
                                }
                            }
                        });
                    if ui
                        .add(egui::Button::new("×").small().min_size(vec2(24.0, 24.0)))
                        .on_hover_text(tl!("Remove tab stop"))
                        .clicked()
                    {
                        remove_idx = Some(idx);
                    }
                });
            }
            if let Some(idx) = remove_idx {
                stops.remove(idx);
                stops_changed = true;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add(
                    DragValue::new(&mut props.new_tab_stop_pos)
                        .range(0.0..=coursecraft_course::MAX_TAB_POS)
                        .speed(1.0)
                        .suffix(" px"),
                );
                egui::ComboBox::from_id_salt((id_prefix, "new_tab_kind"))
                    .width(66.0)
                    .selected_text(tab_kind_label(props.new_tab_stop_kind))
                    .show_ui(ui, |ui| {
                        for kind in [
                            TabStopKind::Left,
                            TabStopKind::Center,
                            TabStopKind::Right,
                            TabStopKind::Decimal,
                        ] {
                            if ui
                                .selectable_label(
                                    props.new_tab_stop_kind == kind,
                                    tab_kind_label(kind),
                                )
                                .clicked()
                            {
                                props.new_tab_stop_kind = kind;
                            }
                        }
                    });
                if ui
                    .add_enabled(
                        stops.len() < coursecraft_course::MAX_TAB_STOPS,
                        egui::Button::new(tl!("+ Add"))
                            .small()
                            .min_size(vec2(24.0, 24.0)),
                    )
                    .clicked()
                {
                    let pos = if props.new_tab_stop_pos.is_finite() {
                        props
                            .new_tab_stop_pos
                            .clamp(0.0, coursecraft_course::MAX_TAB_POS)
                    } else {
                        coursecraft_course::DEFAULT_TAB_INTERVAL
                    };
                    if let Some(existing) = stops.iter_mut().find(|s| (s.pos - pos).abs() < 0.01) {
                        existing.kind = props.new_tab_stop_kind;
                    } else {
                        stops.push(TabStop {
                            pos,
                            kind: props.new_tab_stop_kind,
                        });
                    }
                    stops_changed = true;
                }
            });
        });
    });
    if stops_changed {
        stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        let mut params = serde_json::json!({
            "slide": slide_id,
            "object": obj_id,
            "tab_stops": stops,
        });
        if has_selection {
            params["start"] = serde_json::json!(para_start);
            params["end"] = serde_json::json!(para_end.max(para_start + 1));
        }
        action = Some(("text.set_paragraphs", params));
    }
    action
}

fn show_columns_rows(
    ui: &mut Ui,
    slide_id: &str,
    obj_id: &str,
    style: &TextStyle,
    id_prefix: &str,
) -> Option<(&'static str, Json)> {
    let mut action = None;
    let cur_cols = style.columns.clamp(1, coursecraft_course::MAX_TEXT_COLUMNS);
    inspector_row(ui, "Columns", |ui| {
        egui::ComboBox::from_id_salt((id_prefix, "columns"))
            .selected_text(format!("{cur_cols}"))
            .show_ui(ui, |ui| {
                for count in 1..=coursecraft_course::MAX_TEXT_COLUMNS {
                    if ui
                        .selectable_label(cur_cols == count, format!("{count}"))
                        .clicked()
                        && cur_cols != count
                    {
                        action = Some((
                            "text.set_paragraph",
                            serde_json::json!({
                                "slide": slide_id,
                                "object": obj_id,
                                "columns": count,
                            }),
                        ));
                    }
                }
            });
    });

    let cur_gap = style
        .column_gap
        .unwrap_or(coursecraft_course::DEFAULT_COLUMN_GAP);
    let gap_id = ui.make_persistent_id(("prop_column_gap", id_prefix, slide_id, obj_id));
    inspector_row(ui, "Column gap", |ui| {
        let (_, committed) = ui
            .add_enabled_ui(cur_cols > 1, |ui| {
                crate::grid_panel::committed_drag(ui, gap_id, cur_gap, |d| {
                    d.range(0.0..=coursecraft_course::MAX_COLUMN_GAP)
                        .speed(1.0)
                        .max_decimals(1)
                        .suffix(" px")
                })
            })
            .inner;
        if let Some(new_gap) = committed
            && new_gap.is_finite()
        {
            let clamped = new_gap.clamp(0.0, coursecraft_course::MAX_COLUMN_GAP);
            if (clamped - cur_gap).abs() > 0.01 {
                action = Some((
                    "text.set_paragraph",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "column_gap": clamped,
                    }),
                ));
            }
        }
    });
    action
}

/// Overrides the toolbar's tri-states (bold, italic, underline, strike, super, sub)
/// with what a pending caret style sets.
fn apply_pending_tri(
    patch: &coursecraft_course::TextRunPatch,
    [bold, italic, underline, strike, sup, sub]: [&mut Option<bool>; 6],
) {
    if let Some(b) = patch.bold {
        *bold = Some(b);
    }
    if let Some(it) = patch.italic {
        *italic = Some(it);
    }
    if let Some(u) = patch.underline {
        *underline = Some(u);
    }
    if let Some(st) = patch.strikethrough {
        *strike = Some(st);
    }
    if let Some(base) = patch.baseline {
        *sup = Some(base == coursecraft_course::Baseline::Superscript);
        *sub = Some(base == coursecraft_course::Baseline::Subscript);
    }
}

/// A pending-caret-style setter: `(props, caret, patch edit)`.
type SetPending<'a> =
    dyn Fn(&mut PropertiesState, usize, &dyn Fn(&mut coursecraft_course::TextRunPatch)) + 'a;

/// The Text › More… row with the Shadow toggle, the highlight swatch and No Color.
/// Returns the command to run for a range; at a caret it records a pending style instead.
fn show_shadow_highlight_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    (tri_shadow, run_highlight): (Option<bool>, Option<String>),
    caret: Option<usize>,
    char_range: (usize, usize),
    (slide_id, obj_id): (&str, &str),
    set_pending: &SetPending<'_>,
) -> Option<(&'static str, serde_json::Value)> {
    let mut action_to_run = None;
    inspector_row(ui, "Highlight", |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if crate::widgets::mixed_toggle(ui, "Sh", tri_shadow, tl!("Text shadow")).clicked() {
            let next = tri_shadow != Some(true);
            if let Some(pos) = caret {
                set_pending(props, pos, &|p| p.shadow = Some(next));
            } else {
                action_to_run = Some((
                    "text.style_range",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "start": char_range.0,
                        "end": char_range.1,
                        "shadow": next,
                    }),
                ));
            }
        }
        let mut hex = run_highlight.clone().unwrap_or_default();
        let picked = color_swatch_picker(ui, &mut hex, "prop_run_highlight", 18.0, 4);
        let none_resp = ui.add_enabled(
            run_highlight.is_some(),
            egui::Button::new(tl!("No Colour"))
                .small()
                .min_size(vec2(24.0, 24.0)),
        );
        let none_resp = if ui.is_enabled() {
            none_resp.on_disabled_hover_text(tl!("The text has no highlight."))
        } else {
            none_resp
        };
        let none = none_resp.clicked();
        let next: Option<Option<String>> = if none {
            Some(None)
        } else if picked && parse_color(&Color(hex.trim().to_owned())).is_some() {
            Some(Some(hex.trim().to_owned()))
        } else {
            None
        };
        if let Some(next) = next {
            if let Some(pos) = caret {
                set_pending(props, pos, &|p| {
                    p.highlight = Some(next.clone().map(Color));
                });
            } else {
                action_to_run = Some((
                    "text.style_range",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "start": char_range.0,
                        "end": char_range.1,
                        "highlight": next,
                    }),
                ));
            }
        }
    });
    action_to_run
}

/// The shadow state and highlight colour the text controls show: from the runs in `range`,
/// overridden by a pending caret style at `caret`.
fn shadow_and_highlight(
    runs: &[TextRun],
    range: (usize, usize),
    caret: Option<usize>,
    props: &PropertiesState,
    slide_id: &str,
    obj_id: &str,
    cell: Option<(usize, usize)>,
) -> (Option<bool>, Option<String>) {
    let mut tri_shadow = crate::text_format::shadow_for_range(runs, range);
    let mut run_highlight = crate::text_format::highlight_for_range(runs, range);
    if let Some(pos) = caret
        && let Some(pending) = props.pending_caret_style.as_ref().filter(|p| {
            p.slide == slide_id && p.object == obj_id && p.cell == cell && p.cursor == pos
        })
    {
        tri_shadow = pending.patch.shadow.or(tri_shadow);
        if let Some(highlight) = &pending.patch.highlight {
            run_highlight = highlight.as_ref().map(|c| c.0.clone());
        }
    }
    (tri_shadow, run_highlight)
}

fn set_pending_caret_patch(
    props: &mut PropertiesState,
    slide_id: &str,
    obj_id: &str,
    cell: Option<(usize, usize)>,
    pos: usize,
    apply: impl FnOnce(&mut coursecraft_course::TextRunPatch),
) {
    let entry = props
        .pending_caret_style
        .get_or_insert_with(|| PendingCaretStyle {
            slide: slide_id.to_owned(),
            object: obj_id.to_owned(),
            cell,
            cursor: pos,
            patch: coursecraft_course::TextRunPatch::default(),
        });
    entry.slide = slide_id.to_owned();
    entry.object = obj_id.to_owned();
    entry.cell = cell;
    entry.cursor = pos;
    apply(&mut entry.patch);
}

/// Handles a font-picker choice when the inline cursor is a caret (no selection),
/// storing it in `pending_caret_style` so typing inherits it instead of restyling the whole box.
fn apply_caret_font_pick(
    picked: crate::font_picker::FontPickerAction,
    slide_id: &str,
    obj_id: &str,
    cell: Option<(usize, usize)>,
    pos: usize,
    props: &mut PropertiesState,
    font_requests: &mut Vec<crate::EditorRequest>,
) {
    use crate::font_picker::FontPickerAction;
    match picked {
        FontPickerAction::PickCourseOrRecent {
            family,
            weight: Some(weight),
        } => {
            set_pending_caret_patch(props, slide_id, obj_id, cell, pos, |patch| {
                patch.font = Some(family);
                patch.weight = Some(Some(weight));
                patch.bold = Some(weight >= 600);
            });
        }
        FontPickerAction::PickSystem {
            family,
            weight: Some(weight),
        } => {
            set_pending_caret_patch(props, slide_id, obj_id, cell, pos, |patch| {
                patch.font = Some(family.clone());
                patch.weight = Some(Some(weight));
                patch.bold = Some(weight >= 600);
            });
            font_requests.push(crate::EditorRequest::AddWeightedSystemFont {
                family,
                weight,
                steps: Vec::new(),
            });
        }
        FontPickerAction::PickCourseOrRecent {
            family,
            weight: None,
        } => {
            set_pending_caret_patch(props, slide_id, obj_id, cell, pos, |patch| {
                patch.font = Some(family);
            });
        }
        FontPickerAction::PickSystem {
            family,
            weight: None,
        } => {
            set_pending_caret_patch(props, slide_id, obj_id, cell, pos, |patch| {
                patch.font = Some(family.clone());
            });
            font_requests.push(crate::EditorRequest::AddSystemFont {
                family,
                apply: None,
            });
        }
        FontPickerAction::AddFont => {
            props.add_font_requested = true;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn show_run_color_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    obj_id: &str,
    cell: Option<(usize, usize)>,
    target: TextStyleTarget,
    char_range: (usize, usize),
    eff_color: &str,
) -> Option<(&'static str, Json)> {
    let scope = egui::Id::unique((
        slide_id,
        obj_id,
        &props.last_synced_editing_state,
        cell,
        target,
    ));
    let outcome = super::show_color_draft(ui, "Colour", eff_color, "prop_run_color", scope);
    props.color_rect = Some(outcome.response.rect);
    if !matches!(target, TextStyleTarget::Caret(_)) {
        super::sync_pending_color_draft(props, ui, "prop_run_color", &outcome, eff_color, |hex| {
            let mut params = serde_json::json!({
                "slide": slide_id,
                "object": obj_id,
                "start": char_range.0,
                "end": char_range.1,
                "color": hex,
            });
            if let Some((row, column)) = cell
                && let Some(map) = params.as_object_mut()
            {
                map.insert("row".to_owned(), serde_json::json!(row));
                map.insert("column".to_owned(), serde_json::json!(column));
            }
            ("text.style_range", params)
        });
    }
    let hex = outcome.committed?;
    if let TextStyleTarget::Caret(pos) = target {
        set_pending_caret_patch(props, slide_id, obj_id, cell, pos, |patch| {
            patch.color = Some(Color(hex));
        });
        None
    } else {
        Some((
            "text.style_range",
            serde_json::json!({
                "slide": slide_id,
                "object": obj_id,
                "start": char_range.0,
                "end": char_range.1,
                "color": hex,
            }),
        ))
    }
}

/// Turns a font-picker choice in the text controls into the command to run (or a request).
#[allow(clippy::too_many_arguments)]
fn font_pick_action(
    picked: crate::font_picker::FontPickerAction,
    shown_font: &str,
    slide_id: &str,
    obj_id: &str,
    char_range: (usize, usize),
    cell: Option<(usize, usize)>,
    props: &mut PropertiesState,
    font_requests: &mut Vec<crate::EditorRequest>,
) -> Option<(&'static str, serde_json::Value)> {
    let params = |family: &str, weight| {
        let mut params = crate::font_picker::font_fields(family, weight);
        params["slide"] = serde_json::json!(slide_id);
        params["object"] = serde_json::json!(obj_id);
        params["start"] = serde_json::json!(char_range.0);
        params["end"] = serde_json::json!(char_range.1);
        if let Some((row, column)) = cell {
            params["row"] = serde_json::json!(row);
            params["column"] = serde_json::json!(column);
        }
        params
    };
    match picked {
        crate::font_picker::FontPickerAction::PickCourseOrRecent { family, weight } => {
            (shown_font != family || weight.is_some())
                .then(|| ("text.style_range", params(&family, weight)))
        }
        crate::font_picker::FontPickerAction::PickSystem {
            family,
            weight: Some(weight),
        } => {
            let step = params(&family, Some(weight));
            font_requests.push(crate::EditorRequest::AddWeightedSystemFont {
                family,
                weight,
                steps: vec![("text.style_range".to_owned(), step)],
            });
            None
        }
        crate::font_picker::FontPickerAction::PickSystem {
            family,
            weight: None,
        } => {
            font_requests.push(crate::EditorRequest::AddSystemFont {
                apply: Some(("text.style_range".to_owned(), params(&family, None))),
                family,
            });
            None
        }
        crate::font_picker::FontPickerAction::AddFont => {
            props.add_font_requested = true;
            None
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct TextControlsOptions {
    pub include_box_controls: bool,
    pub button_mode: bool,
    pub hide_text_content: bool,
    /// The object is locked, so its text content cannot be edited here.
    pub content_locked: bool,
    /// When the canvas shows another language, how Text content edits that language.
    pub text_translation: Option<crate::languages::PropertyTranslation>,
    /// Properties › Object › Text draws these controls in two calls: `Common` gives
    /// font, weight, style, size, colour, alignment and the text itself; `More` gives
    /// character spacing, shadow and highlight. `None` draws the one list a table cell
    /// shows.
    pub rows: Option<super::SectionRows>,
}

/// The text controls, shared by text objects, shape text, buttons and table cells.
///
/// `current_text` is the text being edited and `id_prefix` keeps the text box's
/// egui state separate for different owners. The caller applies the returned
/// command after the panel finishes drawing.
#[allow(clippy::too_many_arguments)]
pub(super) fn show_text_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    obj_id: &str,
    style: &TextStyle,
    runs: &[TextRun],
    current_text: &str,
    id_prefix: &str,
    font_families: &[String],
    cell: Option<(usize, usize)>,
    autofit: Option<Autofit>,
    point_text: bool,
    opts: TextControlsOptions,
    system_fonts: Option<&[crate::SystemFontChoice]>,
    font_requests: &mut Vec<crate::EditorRequest>,
    preview_out: &mut Option<(egui::Id, (&'static str, Json))>,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    let text_edit_id = egui::Id::unique(("prop_text_body", id_prefix));
    let target =
        resolve_text_style_target(ui, props, text_edit_id, slide_id, obj_id, opts.button_mode);

    let (char_range, cursor_pos): ((usize, usize), usize) = match target {
        TextStyleTarget::Selection(s, e) => ((s, e), s),
        TextStyleTarget::Caret(pos) => ((0, 0), pos),
        TextStyleTarget::WholeObject => ((0, 0), 0),
    };

    let total_chars = current_text.chars().count();
    let (eff_bold, eff_italic, eff_underline, eff_size, eff_color) = match target {
        TextStyleTarget::Selection(s, e) => style_for_range(runs, style, (s, e)),
        TextStyleTarget::Caret(pos) => style_at_cursor(runs, style, pos),
        TextStyleTarget::WholeObject => style_for_range(runs, style, (0, total_chars)),
    };
    let (eff_strike, eff_baseline, eff_spacing) = match target {
        TextStyleTarget::Selection(s, e) => effects_for_range(runs, style, (s, e)),
        TextStyleTarget::Caret(pos) => {
            let (st, base, sp) = effects_at_cursor(runs, style, pos);
            (st, Some(base), sp)
        }
        TextStyleTarget::WholeObject => effects_for_range(runs, style, (0, total_chars)),
    };
    let (mut tri_bold, mut tri_italic, mut tri_underline) = match target {
        TextStyleTarget::Selection(s, e) => style_tri_for_range(runs, style, (s, e)),
        TextStyleTarget::Caret(_) => (Some(eff_bold), Some(eff_italic), Some(eff_underline)),
        TextStyleTarget::WholeObject => style_tri_for_range(runs, style, (0, total_chars)),
    };
    let (mut tri_strike, mut tri_super, mut tri_sub) = match target {
        TextStyleTarget::Selection(s, e) => effects_tri_for_range(runs, style, (s, e)),
        TextStyleTarget::Caret(_) => (
            Some(eff_strike),
            Some(eff_baseline == Some(coursecraft_course::Baseline::Superscript)),
            Some(eff_baseline == Some(coursecraft_course::Baseline::Subscript)),
        ),
        TextStyleTarget::WholeObject => effects_tri_for_range(runs, style, (0, total_chars)),
    };

    sync_pending_caret_style(
        props,
        target,
        slide_id,
        obj_id,
        cell,
        [
            &mut tri_bold,
            &mut tri_italic,
            &mut tri_underline,
            &mut tri_strike,
            &mut tri_super,
            &mut tri_sub,
        ],
    );

    let weight_range = match target {
        TextStyleTarget::Selection(s, e) => (s, e),
        TextStyleTarget::Caret(pos) => (pos, pos),
        TextStyleTarget::WholeObject => (0, total_chars),
    };
    let mut weight_now = weight_for_range(runs, style, weight_range);
    let pending = props.pending_caret_style.as_ref().filter(|p| {
        matches!(target, TextStyleTarget::Caret(pos) if pos == p.cursor)
            && p.slide == slide_id
            && p.object == obj_id
            && p.cell == cell
    });
    if let Some(w) = pending.and_then(|p| p.patch.weight) {
        weight_now = Some(w.unwrap_or(if tri_bold == Some(true) { 700 } else { 400 }));
    }
    let current_font = pending
        .and_then(|p| p.patch.font.clone())
        .or_else(|| font_at_cursor(runs, cursor_pos))
        .unwrap_or_else(|| style.font.clone());
    let shown_font = crate::font_picker::displayed_font(&current_font);
    let set_pending =
        |props: &mut PropertiesState,
         pos: usize,
         apply: &dyn Fn(&mut coursecraft_course::TextRunPatch)| {
            let entry = props
                .pending_caret_style
                .get_or_insert_with(|| PendingCaretStyle {
                    slide: slide_id.to_owned(),
                    object: obj_id.to_owned(),
                    cell,
                    cursor: pos,
                    patch: coursecraft_course::TextRunPatch::default(),
                });
            entry.slide = slide_id.to_owned();
            entry.object = obj_id.to_owned();
            entry.cell = cell;
            entry.cursor = pos;
            apply(&mut entry.patch);
        };
    let more_rows = opts.rows == Some(super::SectionRows::More);
    let main_rows = !more_rows;
    let unsectioned = opts.rows.is_none();
    if main_rows {
        inspector_row(ui, "Font", |ui| {
            if let Some(picked) = crate::font_picker::show_font_picker(
                ui,
                id_prefix,
                &shown_font,
                weight_now,
                true,
                font_families,
                &mut props.recent_fonts,
                system_fonts,
                &mut props.system_fonts_list_requested,
                &mut props.system_font_search,
                font_requests,
            ) {
                if let TextStyleTarget::Caret(pos) = target {
                    apply_caret_font_pick(
                        picked,
                        slide_id,
                        obj_id,
                        cell,
                        pos,
                        props,
                        font_requests,
                    );
                } else if let Some(action) = font_pick_action(
                    picked,
                    &shown_font,
                    slide_id,
                    obj_id,
                    char_range,
                    cell,
                    props,
                    font_requests,
                ) {
                    action_to_run = Some(action);
                }
            }
        });

        inspector_row(ui, "Weight", |ui| {
            if let Some(w) = weight_combo(
                ui,
                id_prefix,
                &current_font,
                tri_italic == Some(true),
                weight_now,
            ) {
                if let TextStyleTarget::Caret(pos) = target {
                    let entry =
                        props
                            .pending_caret_style
                            .get_or_insert_with(|| PendingCaretStyle {
                                slide: slide_id.to_owned(),
                                object: obj_id.to_owned(),
                                cell,
                                cursor: pos,
                                patch: coursecraft_course::TextRunPatch::default(),
                            });
                    entry.slide = slide_id.to_owned();
                    entry.object = obj_id.to_owned();
                    entry.cell = cell;
                    entry.cursor = pos;
                    entry.patch.weight = Some(Some(w));
                    entry.patch.bold = Some(w >= 600);
                } else {
                    action_to_run = Some((
                        "text.style_range",
                        serde_json::json!({
                            "slide": slide_id,
                            "object": obj_id,
                            "start": char_range.0,
                            "end": char_range.1,
                            "weight": w,
                            "bold": w >= 600,
                        }),
                    ));
                }
            }
        });

        if opts.include_box_controls
            && unsectioned
            && let Some(autofit) = autofit
            && let Some(action) = show_autofit_row(ui, slide_id, obj_id, id_prefix, autofit)
        {
            action_to_run = Some(action);
        }

        // Formatting toolbar
        if let Some(action) = show_style_toggles_row(
            ui,
            props,
            [
                tri_bold,
                tri_italic,
                tri_underline,
                tri_strike,
                tri_super,
                tri_sub,
            ],
            match target {
                TextStyleTarget::Caret(pos) => Some(pos),
                _ => None,
            },
            char_range,
            (slide_id, obj_id),
            opts.button_mode,
            &set_pending,
        ) {
            action_to_run = Some(action);
        }

        // The size sits on its own row: seven controls do not fit one row of the panel.
        inspector_row(ui, "Font size", |ui| {
            if props.text_size_seen.is_nan() || (eff_size - props.text_size_seen).abs() > 0.001 {
                props.text_size = eff_size;
                props.text_size_seen = eff_size;
            }
            let rem_w = ui.available_width();
            let unit = props.text_unit;
            let r_size = ui
                .allocate_ui_with_layout(
                    vec2(rem_w, coursecraft_render::CONTROL_COMPACT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| unit.drag_px(ui, &mut props.text_size, 1.0, 1.0..=200.0, false),
                )
                .inner;
            let phase =
                crate::drag_preview::track_drag_value(ui, &r_size, &mut props.text_size, eff_size);
            let valid = props.text_size.is_finite()
                && props.text_size > 0.0
                && !unit.same(props.text_size, eff_size);
            let build_cmd = |size: f32| {
                (
                    "text.style_range",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "start": char_range.0,
                        "end": char_range.1,
                        "size": size,
                    }),
                )
            };
            match phase {
                crate::drag_preview::DragPhase::Preview => {
                    if valid && !matches!(target, TextStyleTarget::Caret(_)) {
                        *preview_out = Some((r_size.id, build_cmd(props.text_size)));
                    } else {
                        crate::drag_preview::clear_preview_for(ui.ctx(), r_size.id);
                    }
                }
                crate::drag_preview::DragPhase::Commit if valid => {
                    if let TextStyleTarget::Caret(pos) = target {
                        let size = props.text_size;
                        set_pending(props, pos, &|patch| {
                            patch.size = Some(size);
                        });
                    } else {
                        action_to_run = Some(build_cmd(props.text_size));
                    }
                }
                _ => {}
            }
        });
    }

    let unit = props.text_unit;
    if more_rows || unsectioned {
        inspector_row(ui, "Spacing", |ui| {
            if props.text_letter_spacing_seen.is_nan()
                || (eff_spacing - props.text_letter_spacing_seen).abs() > 0.0001
            {
                props.text_letter_spacing = eff_spacing;
                props.text_letter_spacing_seen = eff_spacing;
            }
            let r = unit.drag_px(
                ui,
                &mut props.text_letter_spacing,
                0.1,
                coursecraft_course::MIN_LETTER_SPACING..=coursecraft_course::MAX_LETTER_SPACING,
                false,
            );
            let phase = crate::drag_preview::track_drag_value(
                ui,
                &r,
                &mut props.text_letter_spacing,
                eff_spacing,
            );
            let valid = props.text_letter_spacing.is_finite()
                && !unit.same(props.text_letter_spacing, eff_spacing);
            let build_cmd = |letter_spacing: f32| {
                (
                    "text.style_range",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "start": char_range.0,
                        "end": char_range.1,
                        "letter_spacing": letter_spacing,
                    }),
                )
            };
            match phase {
                crate::drag_preview::DragPhase::Preview => {
                    if valid && !matches!(target, TextStyleTarget::Caret(_)) {
                        *preview_out = Some((r.id, build_cmd(props.text_letter_spacing)));
                    } else {
                        crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
                    }
                }
                crate::drag_preview::DragPhase::Commit if valid => {
                    if let TextStyleTarget::Caret(pos) = target {
                        let letter_spacing = props.text_letter_spacing;
                        set_pending(props, pos, &|patch| {
                            patch.letter_spacing = Some(letter_spacing);
                        });
                    } else {
                        action_to_run = Some(build_cmd(props.text_letter_spacing));
                    }
                }
                _ => {}
            }
        });
    }

    // Shadow and highlight, from the runs under the selection or caret.
    let shadow_range = match target {
        TextStyleTarget::Selection(s, e) => (s, e),
        TextStyleTarget::Caret(pos) => (pos, pos),
        TextStyleTarget::WholeObject => (0, total_chars),
    };
    let caret = match target {
        TextStyleTarget::Caret(pos) => Some(pos),
        _ => None,
    };
    let (tri_shadow, run_highlight) =
        shadow_and_highlight(runs, shadow_range, caret, props, slide_id, obj_id, cell);
    // One row holds both: the highlight swatch with No Color, and the shadow toggle.
    // More… shows it; the Common rows and a table cell keep their shorter list.
    if more_rows {
        if opts.button_mode {
            ui.add_enabled_ui(false, |ui| {
                let _ = show_shadow_highlight_row(
                    ui,
                    props,
                    (tri_shadow, run_highlight),
                    caret,
                    char_range,
                    (slide_id, obj_id),
                    &set_pending,
                );
            })
            .response
            .on_disabled_hover_text(tl!("Not available on buttons"));
        } else if let Some(action) = show_shadow_highlight_row(
            ui,
            props,
            (tri_shadow, run_highlight),
            caret,
            char_range,
            (slide_id, obj_id),
            &set_pending,
        ) {
            action_to_run = Some(action);
        }
    }

    if main_rows
        && let Some(action) = show_run_color_row(
            ui, props, slide_id, obj_id, cell, target, char_range, &eff_color,
        )
    {
        action_to_run = Some(action);
    }

    // Paragraph alignment
    if main_rows && let Some(action) = show_text_align_row(ui, slide_id, obj_id, style.align) {
        action_to_run = Some(action);
    }

    if opts.include_box_controls
        && unsectioned
        && let Some(action) = show_text_box_rows(
            ui,
            slide_id,
            obj_id,
            style,
            point_text,
            cell.is_some(),
            preview_out,
        )
    {
        action_to_run = Some(action);
    }

    if !opts.hide_text_content
        && main_rows
        && action_to_run.is_none()
        && let Some(action) = show_text_content_row(
            ui,
            props,
            text_edit_id,
            slide_id,
            obj_id,
            current_text,
            opts.content_locked,
            opts.text_translation.as_ref(),
        )
    {
        action_to_run = Some(action);
    }

    tag_table_cell(cell, &mut action_to_run, preview_out);
    action_to_run
}

/// For a table cell's text, name the cell in the command and in the live preview.
fn tag_table_cell(
    cell: Option<(usize, usize)>,
    action_to_run: &mut Option<(&'static str, Json)>,
    preview_out: &mut Option<(egui::Id, (&'static str, Json))>,
) {
    let Some((row, column)) = cell else {
        return;
    };
    if let Some((_, params)) = action_to_run.as_mut()
        && let Some(map) = params.as_object_mut()
    {
        map.insert("row".to_owned(), serde_json::json!(row));
        map.insert("column".to_owned(), serde_json::json!(column));
    }
    if let Some((_, (_, params))) = preview_out.as_mut()
        && let Some(map) = params.as_object_mut()
    {
        map.insert("row".to_owned(), serde_json::json!(row));
        map.insert("column".to_owned(), serde_json::json!(column));
    }
}

fn sync_pending_caret_style(
    props: &mut PropertiesState,
    target: TextStyleTarget,
    slide_id: &str,
    obj_id: &str,
    cell: Option<(usize, usize)>,
    tris: [&mut Option<bool>; 6],
) {
    if let TextStyleTarget::Caret(pos) = target {
        let matches_pending = props.pending_caret_style.as_ref().is_some_and(|p| {
            p.slide == slide_id && p.object == obj_id && p.cell == cell && p.cursor == pos
        });
        if matches_pending {
            if let Some(pending) = &props.pending_caret_style {
                apply_pending_tri(&pending.patch, tris);
            }
            return;
        }
    }
    if props
        .pending_caret_style
        .as_ref()
        .is_some_and(|p| p.slide == slide_id && p.object == obj_id && p.cell == cell)
    {
        props.pending_caret_style = None;
    }
}

#[derive(Clone, Copy, Debug, Hash)]
enum TextStyleTarget {
    Selection(usize, usize),
    Caret(usize),
    WholeObject,
}

fn resolve_text_style_target(
    ui: &Ui,
    props: &PropertiesState,
    text_edit_id: egui::Id,
    slide_id: &str,
    obj_id: &str,
    button_mode: bool,
) -> TextStyleTarget {
    if button_mode {
        return TextStyleTarget::WholeObject;
    }
    let text_edit_state = egui::TextEdit::load_state(ui.ctx(), text_edit_id);
    let cursor_range = text_edit_state.as_ref().and_then(|s| s.cursor.char_range());
    let text_edit_has_focus = ui.ctx().memory(|m| m.has_focus(text_edit_id));
    if let Some(cr) = cursor_range
        && !cr.is_empty()
    {
        let sorted = cr.as_sorted_char_range();
        TextStyleTarget::Selection(sorted.start.0, sorted.end.0)
    } else if let Some((_, _, inline_range, inline_cursor)) = props
        .inline_selection
        .as_ref()
        .filter(|(s, o, _, _)| s == slide_id && o == obj_id)
    {
        if let Some((s, e)) = inline_range
            && s != e
        {
            TextStyleTarget::Selection((*s).min(*e), (*s).max(*e))
        } else {
            TextStyleTarget::Caret(*inline_cursor)
        }
    } else if let Some(cr) = cursor_range
        && text_edit_has_focus
    {
        TextStyleTarget::Caret(cr.primary.index.0)
    } else {
        TextStyleTarget::WholeObject
    }
}

#[allow(clippy::too_many_arguments)]
fn show_style_toggles_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    [
        tri_bold,
        tri_italic,
        tri_underline,
        tri_strike,
        tri_super,
        tri_sub,
    ]: [Option<bool>; 6],
    caret: Option<usize>,
    char_range: (usize, usize),
    (slide_id, obj_id): (&str, &str),
    button_mode: bool,
    set_pending: &SetPending<'_>,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    inspector_row(ui, "Style", |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let bold_tip = crate::menu::tooltip_with_shortcut(
            ui.ctx(),
            tl!("Bold"),
            Some(crate::shortcuts::shortcut_for_action(
                crate::shortcuts::ShortcutAction::Bold,
            )),
        );
        if crate::widgets::mixed_toggle(ui, RichText::new("B").strong(), tri_bold, &bold_tip)
            .clicked()
        {
            let next = tri_bold != Some(true);
            if let Some(pos) = caret {
                set_pending(props, pos, &|p| {
                    p.bold = Some(next);
                    p.weight = Some(None);
                });
            } else {
                action_to_run = Some((
                    "text.style_range",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "start": char_range.0,
                        "end": char_range.1,
                        "bold": next,
                        "weight": null,
                    }),
                ));
            }
        }
        let italic_tip = crate::menu::tooltip_with_shortcut(
            ui.ctx(),
            tl!("Italic"),
            Some(crate::shortcuts::shortcut_for_action(
                crate::shortcuts::ShortcutAction::Italic,
            )),
        );
        if crate::widgets::mixed_toggle(ui, RichText::new("I").italics(), tri_italic, &italic_tip)
            .clicked()
        {
            let next = tri_italic != Some(true);
            if let Some(pos) = caret {
                set_pending(props, pos, &|p| p.italic = Some(next));
            } else {
                action_to_run = Some((
                    "text.style_range",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "start": char_range.0,
                        "end": char_range.1,
                        "italic": next,
                    }),
                ));
            }
        }
        let underline_tip = crate::menu::tooltip_with_shortcut(
            ui.ctx(),
            tl!("Underline"),
            Some(crate::shortcuts::shortcut_for_action(
                crate::shortcuts::ShortcutAction::Underline,
            )),
        );
        if crate::widgets::mixed_toggle(
            ui,
            RichText::new("U").underline(),
            tri_underline,
            &underline_tip,
        )
        .clicked()
        {
            let next = tri_underline != Some(true);
            if let Some(pos) = caret {
                set_pending(props, pos, &|p| p.underline = Some(next));
            } else {
                action_to_run = Some((
                    "text.style_range",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "start": char_range.0,
                        "end": char_range.1,
                        "underline": next,
                    }),
                ));
            }
        }

        if crate::widgets::mixed_toggle(
            ui,
            RichText::new("S").strikethrough(),
            tri_strike,
            tl!("Strikethrough"),
        )
        .clicked()
        {
            let next = tri_strike != Some(true);
            if let Some(pos) = caret {
                set_pending(props, pos, &|p| p.strikethrough = Some(next));
            } else {
                action_to_run = Some((
                    "text.style_range",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "start": char_range.0,
                        "end": char_range.1,
                        "strikethrough": next,
                    }),
                ));
            }
        }
        ui.add_enabled_ui(!button_mode, |ui| {
            ui.horizontal(|ui| {
                if let Some(action) = show_baseline_toggles(
                    ui,
                    props,
                    (tri_super, tri_sub),
                    caret,
                    char_range,
                    (slide_id, obj_id),
                    set_pending,
                ) && !button_mode
                {
                    action_to_run = Some(action);
                }
            });
        })
        .response
        .on_disabled_hover_text(tl!("Not available on buttons"));
    });
    action_to_run
}

fn show_baseline_toggles(
    ui: &mut Ui,
    props: &mut PropertiesState,
    (tri_super, tri_sub): (Option<bool>, Option<bool>),
    caret: Option<usize>,
    char_range: (usize, usize),
    (slide_id, obj_id): (&str, &str),
    set_pending: &SetPending<'_>,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    for (label, tip, tri_val, target_base) in [
        (
            egui::WidgetText::from("x\u{b2}"),
            tl!("Superscript"),
            tri_super,
            coursecraft_course::Baseline::Superscript,
        ),
        (
            crate::glyphs::subscript_mark().into(),
            tl!("Subscript"),
            tri_sub,
            coursecraft_course::Baseline::Subscript,
        ),
    ] {
        if crate::widgets::mixed_toggle(ui, label, tri_val, tip).clicked() {
            let next = if tri_val == Some(true) {
                coursecraft_course::Baseline::Normal
            } else {
                target_base
            };
            if let Some(pos) = caret {
                set_pending(props, pos, &|p| p.baseline = Some(next));
            } else {
                action_to_run = Some((
                    "text.style_range",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "start": char_range.0,
                        "end": char_range.1,
                        "baseline": next,
                    }),
                ));
            }
        }
    }
    action_to_run
}

fn show_text_align_row(
    ui: &mut Ui,
    slide_id: &str,
    obj_id: &str,
    cur_align: Align,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    inspector_row(ui, "Align", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding.x = 2.0;
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().item_spacing.y = 2.0;
            for (align, name) in [
                (Align::Left, "left"),
                (Align::Center, "center"),
                (Align::Right, "right"),
                (Align::Justify, "justify"),
            ] {
                let label = match align {
                    Align::Left => tl!("Left"),
                    Align::Center => tl!("Centre"),
                    Align::Right => tl!("Right"),
                    Align::Justify => tl!("Justify"),
                };
                if ui.selectable_label(cur_align == align, label).clicked() && cur_align != align {
                    action_to_run = Some((
                        "text.set_paragraph",
                        serde_json::json!({ "slide": slide_id, "object": obj_id, "align": name }),
                    ));
                }
            }
        });
    });
    action_to_run
}

#[allow(clippy::too_many_arguments)]
fn show_text_content_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    text_edit_id: egui::Id,
    slide_id: &str,
    obj_id: &str,
    current_text: &str,
    content_locked: bool,
    text_translation: Option<&crate::languages::PropertyTranslation>,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    inspector_row(ui, "Text content", |ui| {
        if matches!(
            text_translation,
            Some(crate::languages::PropertyTranslation::NeedsMainLanguage)
        ) {
            crate::languages::show_needs_main_language_notice(ui);
            return;
        }
        let rem_w = ui.available_width().max(30.0);
        let added = ui.add_enabled_ui(!content_locked, |ui| {
            let mut edit = TextEdit::multiline(&mut props.text_body)
                .id(text_edit_id)
                .desired_rows(3)
                .min_size(vec2(rem_w, 60.0));
            if let Some(hint) =
                text_translation.and_then(crate::languages::PropertyTranslation::hint)
            {
                edit = edit.hint_text(hint);
            }
            crate::widgets::text_field_show(ui, edit)
        });
        added.response.on_disabled_hover_text(tl!(
            "A locked object can't be moved, resized, rotated, flipped, text-edited or deleted until you unlock it."
        ));
        let output = added.inner;
        if let Some(crate::languages::PropertyTranslation::Unit {
            language,
            unit_id,
            value,
            source,
        }) = text_translation
        {
            if !content_locked && output.response.lost_focus() && props.text_body != *value {
                action_to_run = Some(crate::languages::set_property_translation_action(
                    language,
                    unit_id,
                    source,
                    &props.text_body,
                ));
            }
            return;
        }
        if !props.spell_words.is_empty() {
            let words = crate::spell_check::underline_rects(
                &output.galley,
                output.galley_pos,
                &props.text_body,
                &props.spell_words,
            );
            crate::spell_check::spell_underlines(
                ui.painter(),
                &output.galley,
                output.galley_pos,
                &props.text_body,
                &props.spell_words,
                crate::spell_check::squiggle_color(ui.ctx()),
            );
            let secondary = ui.input(|i| {
                i.pointer.secondary_pressed()
                    || i.pointer.secondary_clicked()
                    || i.pointer.secondary_released()
            });
            if secondary {
                props.spell_menu_pos =
                    ui.input(|i| i.pointer.press_origin().or_else(|| i.pointer.latest_pos()));
            } else if !output.response.context_menu_opened() {
                props.spell_menu_pos = None;
            }
            if let Some(click_pos) = props.spell_menu_pos {
                let mut choice = crate::spell_check::WordMenuOutcome::default();
                let _ = output.response.context_menu(|menu_ui| {
                    choice = crate::spell_check::show_word_menu(
                        menu_ui,
                        click_pos,
                        &words,
                        &props.spell_suggestions,
                    );
                });
                let (changed, added, ignored) =
                    crate::spell_check::apply_word_menu(choice, &mut props.text_body);
                if changed {
                    action_to_run = Some((
                        "text.set",
                        serde_json::json!({
                            "slide": slide_id,
                            "object": obj_id,
                            "text": props.text_body,
                        }),
                    ));
                }
                props.spell_add.extend(added);
                props.spell_ignore.extend(ignored);
            }
        }
        let r = &output.response;
        if !content_locked
            && (r.lost_focus() || r.changed())
            && props.text_body != current_text
            && action_to_run.is_none()
        {
            action_to_run = Some((
                "text.set",
                serde_json::json!({
                    "slide": slide_id,
                    "object": obj_id,
                    "text": props.text_body,
                }),
            ));
        }
    });
    action_to_run
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show_paragraph_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    obj_id: &str,
    runs: &[TextRun],
    paragraphs: &[Paragraph],
    slides: &[(String, String)],
    current_text: &str,
    id_prefix: &str,
    cell: Option<(usize, usize)>,
    full: bool,
    preview_out: &mut Option<(egui::Id, (&'static str, Json))>,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    let text_edit_id = egui::Id::unique(("prop_text_body", id_prefix));
    let text_edit_state = egui::TextEdit::load_state(ui.ctx(), text_edit_id);
    let cursor_range = text_edit_state.as_ref().and_then(|s| s.cursor.char_range());
    let matching_inline = props
        .inline_selection
        .as_ref()
        .filter(|(s, o, _, _)| s == slide_id && o == obj_id);
    let has_selection = cursor_range.is_some() || matching_inline.is_some();
    let (char_range, cursor_pos): ((usize, usize), usize) = if let Some(cr) = cursor_range
        && !cr.is_empty()
    {
        let sorted = cr.as_sorted_char_range();
        ((sorted.start.0, sorted.end.0), sorted.start.0)
    } else if let Some((_, _, inline_range, inline_cursor)) = matching_inline {
        (
            inline_range.unwrap_or((*inline_cursor, *inline_cursor)),
            *inline_cursor,
        )
    } else if let Some(cr) = cursor_range {
        ((0, 0), cr.primary.index.0)
    } else {
        ((0, 0), 0)
    };
    let (para_start, para_end) = if has_selection {
        coursecraft_course::text::paragraph_range_at(current_text, char_range.0, char_range.1)
    } else {
        (0, coursecraft_course::text::paragraph_count(current_text))
    };
    let paragraph_styles = paragraphs_for(current_text, paragraphs);
    let current_paragraph = paragraph_styles
        .get(para_start)
        .cloned()
        .unwrap_or_default();
    let link_range = if has_selection {
        (char_range.0, char_range.1)
    } else {
        (0, 0)
    };
    let current_link = link_at_char(runs, cursor_pos);

    let paragraph_base = || {
        serde_json::json!({
            "slide": slide_id,
            "object": obj_id,
            "start": para_start,
            "end": para_end,
        })
    };

    inspector_row(ui, "Lists", |ui| {
        for (kind, label) in [
            (ListKind::Bullet, tl!("Bullets")),
            (ListKind::Number, tl!("Numbering")),
        ] {
            if ui
                .selectable_label(current_paragraph.list == kind, label)
                .clicked()
            {
                let list = if current_paragraph.list == kind {
                    "none"
                } else if kind == ListKind::Bullet {
                    "bullet"
                } else {
                    "number"
                };
                let mut params = paragraph_base();
                params["list"] = serde_json::json!(list);
                action_to_run = Some(("text.set_paragraphs", params));
            }
        }
    });
    inspector_row(ui, "Reading direction", |ui| {
        let mut chosen = None;
        crate::widgets::styled_combo(ui, ("reading_direction", id_prefix, obj_id), 150.0)
            .selected_text(tl!(current_paragraph.direction.label()))
            .show_ui(ui, |ui| {
                for dir in coursecraft_course::ParagraphDirection::ALL {
                    if ui
                        .selectable_label(current_paragraph.direction == dir, tl!(dir.label()))
                        .clicked()
                    {
                        chosen = Some(dir);
                        ui.close();
                    }
                }
            });
        if let Some(dir) = chosen {
            let mut params = paragraph_base();
            params["direction"] = serde_json::json!(dir.id());
            action_to_run = Some(("text.set_paragraphs", params));
        }
    });

    inspector_row(ui, "Bullet style", |ui| {
        if ui
            .button(crate::tl!("Bullet…"))
            .on_hover_text(crate::tl!("Bullets and Numbering…"))
            .clicked()
        {
            props.open_bullets = true;
        }
    });

    inspector_row(ui, "Indent", |ui| {
        let level = current_paragraph.level.min(4);
        if ui
            .add_enabled(level > 0, egui::Button::new(tl!("Decrease")))
            .on_hover_text(tl!("Decrease indent"))
            .on_disabled_hover_text(tl!("Already at minimum indent"))
            .clicked()
        {
            let mut params = paragraph_base();
            params["level"] = serde_json::json!(level.saturating_sub(1));
            action_to_run = Some(("text.set_paragraphs", params));
        }
        if ui
            .add_enabled(level < 4, egui::Button::new(tl!("Increase")))
            .on_hover_text(tl!("Increase indent"))
            .on_disabled_hover_text(tl!("Already at maximum indent"))
            .clicked()
        {
            let mut params = paragraph_base();
            params["level"] = serde_json::json!(level + 1);
            action_to_run = Some(("text.set_paragraphs", params));
        }
    });

    inspector_row(ui, "Spacing", |ui| {
        let current = current_paragraph.line_spacing;
        if props.line_spacing_seen.is_nan() || (current - props.line_spacing_seen).abs() > 0.001 {
            props.line_spacing_custom = current;
            props.line_spacing_seen = current;
        }
        let id = egui::Id::unique(("line_spacing", id_prefix, obj_id));
        let mut chosen = None;
        let mut popup_was_drawn = false;
        let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let rem_w = ui.available_width().max(30.0);
        crate::widgets::styled_combo(ui, id, rem_w)
            .selected_text(format!("{current:.2}x"))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                popup_was_drawn = true;
                for value in [1.0_f32, 1.15, 1.5, 2.0] {
                    if ui
                        .selectable_label((current - value).abs() < 0.001, format!("{value}x"))
                        .clicked()
                    {
                        chosen = Some(value);
                        props.line_spacing_editing = false;
                        ui.close();
                    }
                }
                ui.separator();
                let response = ui.add(
                    DragValue::new(&mut props.line_spacing_custom)
                        .speed(0.05)
                        .range(0.8..=3.0)
                        .prefix(tl!("custom "))
                        .suffix("×"),
                );
                let phase = crate::drag_preview::track_drag_value(
                    ui,
                    &response,
                    &mut props.line_spacing_custom,
                    current,
                );
                let valid = props.line_spacing_custom.is_finite()
                    && (props.line_spacing_custom - current).abs() > 0.001;
                match phase {
                    crate::drag_preview::DragPhase::Preview => {
                        props.line_spacing_editing = true;
                        if valid {
                            let mut params = paragraph_base();
                            params["line_spacing"] = serde_json::json!(props.line_spacing_custom);
                            *preview_out = Some((response.id, ("text.set_paragraphs", params)));
                        } else {
                            crate::drag_preview::clear_preview_for(ui.ctx(), response.id);
                        }
                    }
                    crate::drag_preview::DragPhase::Commit => {
                        props.line_spacing_editing = false;
                        if valid {
                            chosen = Some(props.line_spacing_custom);
                            ui.close();
                        }
                    }
                    crate::drag_preview::DragPhase::Cancelled => {
                        props.line_spacing_editing = false;
                    }
                    crate::drag_preview::DragPhase::Idle => {
                        if response.has_focus() || response.changed() || response.dragged() {
                            props.line_spacing_editing = true;
                        }
                    }
                }
            });
        if chosen.is_none() && props.line_spacing_editing && !popup_was_drawn {
            props.line_spacing_editing = false;
            let cancelled = esc_pressed
                || ui.input(|i| i.key_pressed(egui::Key::Escape))
                || crate::drag_preview::cancelled_this_pass(
                    ui.ctx(),
                    ui.ctx().cumulative_pass_nr(),
                );
            if cancelled {
                props.line_spacing_custom = current;
                let _ = crate::drag_preview::cancel_active_drag(ui.ctx());
            } else if props.line_spacing_custom.is_finite()
                && (props.line_spacing_custom - current).abs() > 0.001
            {
                chosen = Some(props.line_spacing_custom);
            }
        }
        if let Some(value) = chosen {
            let mut params = paragraph_base();
            params["line_spacing"] = serde_json::json!(value);
            action_to_run = Some(("text.set_paragraphs", params));
        }
    });

    if full {
        let before = current_paragraph.space_before;
        let after = current_paragraph.space_after;
        for (label, key, value) in [
            ("Space before", "space_before", before),
            ("Space after", "space_after", after),
        ] {
            let (buf, seen) = if key == "space_before" {
                (&mut props.space_before, &mut props.space_before_seen)
            } else {
                (&mut props.space_after, &mut props.space_after_seen)
            };
            if seen.is_nan() || (value - *seen).abs() > 0.001 {
                *buf = value;
                *seen = value;
            }
            inspector_row(ui, label, |ui| {
                let r = ui.add(
                    DragValue::new(buf)
                        .speed(0.5)
                        .range(0.0..=200.0)
                        .suffix(" px"),
                );
                let phase = crate::drag_preview::track_drag_value(ui, &r, buf, value);
                let valid = buf.is_finite() && (*buf - value).abs() > 0.001;
                match phase {
                    crate::drag_preview::DragPhase::Preview => {
                        if valid {
                            let mut params = paragraph_base();
                            params[key] = serde_json::json!(*buf);
                            *preview_out = Some((r.id, ("text.set_paragraphs", params)));
                        } else {
                            crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
                        }
                    }
                    crate::drag_preview::DragPhase::Commit if valid => {
                        let mut params = paragraph_base();
                        params[key] = serde_json::json!(*buf);
                        action_to_run = Some(("text.set_paragraphs", params));
                    }
                    _ => {}
                }
            });
        }
    }

    inspector_row(ui, "Link", |ui| {
        if ui.button(tl!("Link…")).clicked() {
            props.link_dialog_open = true;
            props.link_use_slide = false;
            props.link_url.clear();
            props.link_slide.clear();
            match &current_link {
                Some(coursecraft_course::Link::Url { url }) => {
                    props.link_url = url.clone();
                }
                Some(coursecraft_course::Link::Slide { slide }) => {
                    props.link_use_slide = true;
                    props.link_slide = slide.clone();
                }
                None => {}
            }
        }
    });

    if props.link_dialog_open {
        let mut open = true;
        let mut close = false;
        let mut apply = false;
        let mut remove = false;
        crate::dialog::Dialog::new(
            tl!("Link"),
            egui::Id::unique(("link_dialog", id_prefix, obj_id)),
        )
        .open(&mut open)
        .width(crate::dialog::DIALOG_SMALL)
        .show_with_footer(ui.ctx(), |dialog| {
            dialog.body(|ui| {
                let form =
                    crate::dialog::Form::new(ui, &[tl!("Link to"), tl!("Address"), tl!("Slide")]);
                form.row(ui, tl!("Link to"), |ui, _| {
                    ui.selectable_value(&mut props.link_use_slide, false, tl!("URL"));
                    ui.selectable_value(&mut props.link_use_slide, true, tl!("Slide"));
                });
                if props.link_use_slide {
                    let chosen = slides
                        .iter()
                        .find(|(id, _)| id == &props.link_slide)
                        .map(|(_, title)| title.clone())
                        .unwrap_or_else(|| tl!("Choose a slide…").to_owned());
                    form.row(ui, tl!("Slide"), |ui, width| {
                        crate::widgets::styled_combo(
                            ui,
                            ("link_slide_pick", id_prefix, obj_id),
                            width,
                        )
                        .selected_text(chosen)
                        .show_ui(ui, |ui| {
                            for (id, title) in slides {
                                ui.selectable_value(&mut props.link_slide, id.clone(), title);
                            }
                        });
                    });
                } else {
                    form.row(ui, tl!("Address"), |ui, width| {
                        crate::widgets::text_field(
                            ui,
                            TextEdit::singleline(&mut props.link_url)
                                .align(egui::Align2::LEFT_CENTER)
                                .hint_text("https://example.com")
                                .desired_width(width),
                        );
                    });
                }
            });
            let actions = crate::dialog::Actions::cancel_and(tl!("Apply"));
            let (removed, clicked) =
                dialog.actions_with(actions, |ui| ui.button(tl!("Remove link")).clicked());
            remove = removed;
            match clicked {
                Some(crate::dialog::Action::Primary) => apply = true,
                Some(_) => close = true,
                None => {}
            }
        });
        if apply {
            let link = if props.link_use_slide {
                serde_json::json!({ "type": "slide", "slide": props.link_slide })
            } else {
                serde_json::json!({ "type": "url", "url": props.link_url.trim() })
            };
            action_to_run = Some((
                "text.set_link",
                serde_json::json!({
                    "slide": slide_id,
                    "object": obj_id,
                    "start": link_range.0,
                    "end": link_range.1,
                    "link": link,
                }),
            ));
            props.link_dialog_open = false;
        } else if remove {
            action_to_run = Some((
                "text.set_link",
                serde_json::json!({
                    "slide": slide_id,
                    "object": obj_id,
                    "start": link_range.0,
                    "end": link_range.1,
                    "link": null,
                }),
            ));
            props.link_dialog_open = false;
        } else if close {
            props.link_dialog_open = false;
        }
    }

    if let Some((row, column)) = cell {
        if let Some((_, params)) = action_to_run.as_mut()
            && let Some(map) = params.as_object_mut()
        {
            map.insert("row".to_owned(), serde_json::json!(row));
            map.insert("column".to_owned(), serde_json::json!(column));
        }
        if let Some((_, (_, params))) = preview_out.as_mut()
            && let Some(map) = params.as_object_mut()
        {
            map.insert("row".to_owned(), serde_json::json!(row));
            map.insert("column".to_owned(), serde_json::json!(column));
        }
    }
    action_to_run
}

#[allow(clippy::cognitive_complexity)]
pub(super) fn default_gradient_stops(solid: &str) -> Vec<coursecraft_course::GradientStop> {
    let start = if solid.trim().is_empty() {
        "#D0D7DE"
    } else {
        solid.trim()
    };
    vec![
        coursecraft_course::GradientStop {
            color: Color(start.to_owned()),
            position: 0.0,
        },
        coursecraft_course::GradientStop {
            color: Color("#FFFFFF".to_owned()),
            position: 1.0,
        },
    ]
}

pub(super) fn fill_style_kind(style: &Option<coursecraft_course::FillStyle>) -> &'static str {
    match style {
        None => "Solid",
        Some(coursecraft_course::FillStyle::Linear { .. }) => "Linear gradient",
        Some(coursecraft_course::FillStyle::Radial { .. }) => "Radial gradient",
        Some(coursecraft_course::FillStyle::Picture { .. }) => "Picture",
        Some(coursecraft_course::FillStyle::Pattern { .. }) => "Pattern",
    }
}

pub(super) fn fill_style_json(style: &Option<coursecraft_course::FillStyle>) -> Json {
    style
        .as_ref()
        .and_then(|style| serde_json::to_value(style).ok())
        .unwrap_or(Json::Null)
}

/// Fill-type picker, gradient stop editor and picture chooser for shapes and buttons.
#[allow(clippy::too_many_arguments)]
pub(super) fn show_fill_style_editor(
    ui: &mut Ui,
    props: &mut PropertiesState,
    solid: &str,
    slide_id: &str,
    object_id: &str,
    media_names: &[String],
    state_ctx: Option<&StateEditCtx<'_>>,
    base_fill_style_some: bool,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let mut changed = false;
    let mut live_changed = false;
    // A stop hex field was typed in but not yet committed: its (possibly invalid)
    // text must be kept in the edit buffer instead of being dropped with
    // `next_style` at the end of the frame (BH-A6).
    let mut text_changed = false;
    let mut preview_id: Option<egui::Id> = None;
    let mut next_style: Option<coursecraft_course::FillStyle> = props.fill_style.clone();

    let fill_style_overridden =
        state_ctx.is_some_and(|ctx| ctx.state.fill_style.is_some() || ctx.state.clear_fill_style);
    inspector_row_state(
        ui,
        "Fill type",
        state_ctx,
        fill_style_overridden,
        "Fill style",
        serde_json::json!({ "fill_style": null, "clear_fill_style": false }),
        actions,
        |ui| {
            let rem_w = ui.available_width().max(30.0);
            let current = fill_style_kind(&props.fill_style);
            crate::widgets::styled_combo(ui, "prop_fill_type", rem_w)
                .selected_text(tl!(current))
                .show_ui(ui, |ui| {
                    for label in ["Solid", "Linear gradient", "Radial gradient", "Picture"] {
                        if ui.selectable_label(current == label, tl!(label)).clicked()
                            && current != label
                        {
                            next_style = match label {
                                "Solid" => None,
                                "Linear gradient" => Some(coursecraft_course::FillStyle::Linear {
                                    angle: 0.0,
                                    stops: default_gradient_stops(solid),
                                }),
                                "Radial gradient" => Some(coursecraft_course::FillStyle::Radial {
                                    center: [0.5, 0.5],
                                    stops: default_gradient_stops(solid),
                                }),
                                _ => {
                                    let first = media_names
                                        .iter()
                                        .find(|name| coursecraft_course::is_image_src(name))
                                        .cloned();
                                    match first {
                                        Some(src) => Some(coursecraft_course::FillStyle::Picture {
                                            src,
                                            mode: coursecraft_course::PictureFillMode::Stretch,
                                            tile_scale: [1.0, 1.0],
                                        }),
                                        None => {
                                            // No picture in the course yet: go straight to the
                                            // file picker. The fill changes when a file arrives,
                                            // so cancelling the picker leaves it as it was.
                                            props.pick_picture_fill = true;
                                            continue;
                                        }
                                    }
                                }
                            };
                            changed = true;
                        }
                    }
                });
        },
    );

    match &mut next_style {
        Some(coursecraft_course::FillStyle::Linear { angle, stops }) => {
            inspector_row(ui, "Angle", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let orig = *angle;
                let r = add_drag_left(
                    ui,
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    DragValue::new(angle)
                        .speed(1.0)
                        .range(0.0..=360.0)
                        .suffix("°"),
                );
                match crate::drag_preview::track_drag_value(ui, &r, angle, orig) {
                    crate::drag_preview::DragPhase::Preview => {
                        live_changed = true;
                        if angle.is_finite() {
                            preview_id = Some(r.id);
                        }
                    }
                    crate::drag_preview::DragPhase::Commit => {
                        changed = true;
                    }
                    crate::drag_preview::DragPhase::Cancelled => {
                        live_changed = true;
                    }
                    crate::drag_preview::DragPhase::Idle => {}
                }
            });
            show_gradient_stops(
                ui,
                stops,
                &mut changed,
                &mut live_changed,
                &mut text_changed,
                &mut preview_id,
                &mut props.fill_add_stop_rect,
            );
        }
        Some(coursecraft_course::FillStyle::Radial { center, stops }) => {
            inspector_row(ui, "Centre X", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let orig = center[0];
                let r = add_drag_left(
                    ui,
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    DragValue::new(&mut center[0]).speed(0.01).range(0.0..=1.0),
                );
                match crate::drag_preview::track_drag_value(ui, &r, &mut center[0], orig) {
                    crate::drag_preview::DragPhase::Preview => {
                        live_changed = true;
                        if center[0].is_finite() {
                            preview_id = Some(r.id);
                        }
                    }
                    crate::drag_preview::DragPhase::Commit => {
                        changed = true;
                    }
                    crate::drag_preview::DragPhase::Cancelled => {
                        live_changed = true;
                    }
                    crate::drag_preview::DragPhase::Idle => {}
                }
            });
            inspector_row(ui, "Centre Y", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let orig = center[1];
                let r = add_drag_left(
                    ui,
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    DragValue::new(&mut center[1]).speed(0.01).range(0.0..=1.0),
                );
                match crate::drag_preview::track_drag_value(ui, &r, &mut center[1], orig) {
                    crate::drag_preview::DragPhase::Preview => {
                        live_changed = true;
                        if center[1].is_finite() {
                            preview_id = Some(r.id);
                        }
                    }
                    crate::drag_preview::DragPhase::Commit => {
                        changed = true;
                    }
                    crate::drag_preview::DragPhase::Cancelled => {
                        live_changed = true;
                    }
                    crate::drag_preview::DragPhase::Idle => {}
                }
            });
            show_gradient_stops(
                ui,
                stops,
                &mut changed,
                &mut live_changed,
                &mut text_changed,
                &mut preview_id,
                &mut props.fill_add_stop_rect,
            );
        }
        Some(coursecraft_course::FillStyle::Picture { src, mode, .. }) => {
            inspector_row(ui, "Image", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let selected = if src.is_empty() {
                    tl!("Choose an image").to_owned()
                } else {
                    src.clone()
                };
                crate::widgets::styled_combo(ui, "prop_picture_src", rem_w)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(false, tl!("Choose a file…")).clicked() {
                            props.pick_picture_fill = true;
                        }
                        let pictures: Vec<&String> = media_names
                            .iter()
                            .filter(|name| coursecraft_course::is_image_src(name))
                            .collect();
                        if !pictures.is_empty() {
                            ui.separator();
                        }
                        for name in pictures {
                            if ui.selectable_label(src == name, name).clicked() && src != name {
                                *src = name.clone();
                                changed = true;
                            }
                        }
                    });
            });
            inspector_row(ui, "Picture fit", |ui| {
                let rem_w = ui.available_width().max(30.0);
                crate::widgets::styled_combo(ui, "prop_picture_mode", rem_w)
                    .selected_text(match mode {
                        coursecraft_course::PictureFillMode::Stretch => tl!("Stretch"),
                        coursecraft_course::PictureFillMode::Fill => tl!("Fill"),
                        coursecraft_course::PictureFillMode::Tile => tl!("Tile"),
                    })
                    .show_ui(ui, |ui| {
                        for (value, label) in [
                            (coursecraft_course::PictureFillMode::Stretch, tl!("Stretch")),
                            (coursecraft_course::PictureFillMode::Fill, tl!("Fill")),
                            (coursecraft_course::PictureFillMode::Tile, tl!("Tile")),
                        ] {
                            if ui.selectable_label(*mode == value, label).clicked()
                                && *mode != value
                            {
                                *mode = value;
                                changed = true;
                            }
                        }
                    });
            });
        }
        Some(coursecraft_course::FillStyle::Pattern { preset, .. }) => {
            inspector_row(ui, "Pattern", |ui| {
                ui.label(preset.as_str());
            });
        }
        None => {}
    }

    let build_fill_cmd =
        |fill_style: &Option<coursecraft_course::FillStyle>| -> (&'static str, Json) {
            if let Some(ctx) = state_ctx {
                let patch = match fill_style {
                    Some(_) => serde_json::json!({
                        "fill_style": fill_style_json(fill_style),
                    }),
                    None if base_fill_style_some => serde_json::json!({
                        "clear_fill_style": true,
                    }),
                    None => serde_json::json!({
                        "fill_style": null,
                        "clear_fill_style": false,
                    }),
                };
                patch_state_action(ctx, patch)
            } else {
                (
                    "object.set_fill_style",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "fill_style": fill_style_json(fill_style),
                    }),
                )
            }
        };

    if changed {
        if let Some(
            coursecraft_course::FillStyle::Linear { stops, .. }
            | coursecraft_course::FillStyle::Radial { stops, .. },
        ) = &mut next_style
        {
            stops.sort_by(|a, b| a.position.total_cmp(&b.position));
        }
        props.fill_style = next_style;
        actions.push(build_fill_cmd(&props.fill_style));
    } else if live_changed {
        props.fill_style = next_style;
        if let Some(wid) = preview_id {
            crate::drag_preview::submit_preview(
                ui.ctx(),
                wid,
                slide_id,
                vec![build_fill_cmd(&props.fill_style)],
            );
        }
    } else if text_changed {
        // Keep the typed hex in the buffer (commit happens on a valid colour with
        // Enter/focus loss, via `changed` above); do not push a command yet (BH-A6).
        props.fill_style = next_style;
    }
}

/// Choose a position in `0.0..=1.0` for a newly added gradient stop by splitting
/// the largest open gap between existing stops (or the `[0.0, 1.0]` endpoints).
fn next_gradient_stop_position(stops: &[coursecraft_course::GradientStop]) -> f32 {
    if stops.is_empty() {
        return 0.5;
    }
    let mut positions: Vec<f32> = stops.iter().map(|s| s.position.clamp(0.0, 1.0)).collect();
    positions.sort_by(f32::total_cmp);

    let mut best_pos = 0.5;
    let mut best_gap = -1.0_f32;
    let mut consider = |a: f32, b: f32| {
        let gap = b - a;
        if gap > best_gap {
            best_gap = gap;
            best_pos = ((a + b) * 0.5).clamp(0.0, 1.0);
        }
    };
    if let Some(&first) = positions.first() {
        consider(0.0, first);
    }
    for pair in positions.windows(2) {
        if let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) {
            consider(a, b);
        }
    }
    if let Some(&last) = positions.last() {
        consider(last, 1.0);
    }
    best_pos
}

fn gradient_stop_row<R>(ui: &mut Ui, label: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    use egui::text::{LayoutJob, TextWrapping};
    let p = coursecraft_render::palette(ui.ctx());
    let row_h = coursecraft_render::CONTROL_COMPACT;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), row_h),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let (label_rect, _) = ui.allocate_exact_size(vec2(56.0, row_h), Sense::hover());
            if ui.is_rect_visible(label_rect) {
                let mut job = LayoutJob::simple_singleline(
                    label.to_owned(),
                    FontId::proportional(coursecraft_render::SIZE_BODY),
                    p.text_secondary,
                );
                job.wrap = TextWrapping::truncate_at_width(label_rect.width());
                let galley = ui.painter().layout_job(job);
                let pos = egui::pos2(
                    label_rect.min.x,
                    label_rect.center().y - galley.size().y * 0.5,
                );
                ui.painter().galley(pos, galley, p.text_secondary);
            }
            add_contents(ui)
        },
    )
    .inner
}

pub(super) fn show_gradient_stops(
    ui: &mut Ui,
    stops: &mut Vec<coursecraft_course::GradientStop>,
    changed: &mut bool,
    live_changed: &mut bool,
    text_changed: &mut bool,
    preview_id: &mut Option<egui::Id>,
    add_stop_rect: &mut Option<Rect>,
) {
    let mut remove: Option<usize> = None;
    let mut move_up: Option<usize> = None;
    let mut move_down: Option<usize> = None;
    let mut add = false;
    let len = stops.len();
    let can_remove = len > 2;
    for i in 0..len {
        let Some(stop) = stops.get_mut(i) else {
            continue;
        };
        ui.push_id(("fill_stop", i), |ui| {
            gradient_stop_row(
                ui,
                &craft_i18n::fmt(tl!("Colour {n}"), &[("n", &(i + 1).to_string())]),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.spacing_mut().button_padding = vec2(3.0, 1.0);
                    // Leave room for the position field (42+2), move up/down icon buttons (26+2 each)
                    // and optional remove icon button (26+2), so the whole row stays inside the panel.
                    let reserve = 44.0 + 58.0 + if can_remove { 28.0 } else { 0.0 };
                    let field_w = (ui.available_width() - reserve).max(40.0);
                    let (color_response, valid) = ui
                        .allocate_ui_with_layout(
                            vec2(field_w, coursecraft_render::CONTROL_COMPACT),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| show_color_field(ui, "", &mut stop.color.0, "prop_stop_color"),
                        )
                        .inner;
                    if color_response.changed() {
                        *text_changed = true;
                    }
                    if is_committed(&color_response, ui) && valid {
                        *changed = true;
                    }
                    let orig_percent = stop.position * 100.0;
                    let mut percent = orig_percent;
                    let response = ui
                        .add_sized(
                            [42.0, coursecraft_render::CONTROL_COMPACT],
                            DragValue::new(&mut percent)
                                .speed(1.0)
                                .range(0.0..=100.0)
                                .suffix("%"),
                        )
                        .on_hover_text(tl!("Where this colour sits along the gradient"));
                    match crate::drag_preview::track_drag_value(
                        ui,
                        &response,
                        &mut percent,
                        orig_percent,
                    ) {
                        crate::drag_preview::DragPhase::Preview => {
                            stop.position = (percent / 100.0).clamp(0.0, 1.0);
                            *live_changed = true;
                            if percent.is_finite() {
                                *preview_id = Some(response.id);
                            }
                        }
                        crate::drag_preview::DragPhase::Commit => {
                            stop.position = (percent / 100.0).clamp(0.0, 1.0);
                            *changed = true;
                        }
                        crate::drag_preview::DragPhase::Cancelled => {
                            stop.position = (percent / 100.0).clamp(0.0, 1.0);
                            *live_changed = true;
                        }
                        crate::drag_preview::DragPhase::Idle => {}
                    }
                    if crate::widgets::icon_button_enabled_reason(
                        ui,
                        coursecraft_render::Icon::ArrowUp,
                        i > 0,
                        tl!("Move colour up"),
                        tl!("Already first colour"),
                    )
                    .clicked()
                    {
                        move_up = Some(i);
                    }
                    if crate::widgets::icon_button_enabled_reason(
                        ui,
                        coursecraft_render::Icon::ArrowDown,
                        i + 1 < len,
                        tl!("Move colour down"),
                        tl!("Already last colour"),
                    )
                    .clicked()
                    {
                        move_down = Some(i);
                    }
                    if can_remove
                        && crate::widgets::icon_button_danger(
                            ui,
                            coursecraft_render::Icon::X,
                            true,
                            tl!("Remove this colour"),
                        )
                        .clicked()
                    {
                        remove = Some(i);
                    }
                },
            );
        });
    }
    if let Some(i) = move_up
        && i > 0
        && i < stops.len()
    {
        let (left, right) = stops.split_at_mut(i);
        std::mem::swap(&mut left[i - 1].color, &mut right[0].color);
        *changed = true;
    }
    if let Some(i) = move_down
        && i + 1 < stops.len()
    {
        let (left, right) = stops.split_at_mut(i + 1);
        std::mem::swap(&mut left[i].color, &mut right[0].color);
        *changed = true;
    }
    if let Some(index) = remove
        && stops.len() > 2
    {
        stops.remove(index);
        *changed = true;
    }
    if stops.len() < coursecraft_course::MAX_GRADIENT_STOPS {
        let response = ui.button(tl!("Add colour"));
        *add_stop_rect = Some(response.rect);
        if response.clicked() {
            add = true;
        }
    }
    if add && stops.len() < coursecraft_course::MAX_GRADIENT_STOPS {
        let position = next_gradient_stop_position(stops);
        let color = stops
            .last()
            .map_or_else(|| Color("#D0D7DE".to_owned()), |last| last.color.clone());
        stops.push(coursecraft_course::GradientStop { color, position });
        *changed = true;
    }
}

pub(super) fn alpha_to_percent(alpha: u8) -> f32 {
    (f32::from(alpha) / 255.0 * 100.0).round()
}

pub(super) fn set_color_alpha_percent(color: &mut Color, percent: f32) -> u8 {
    let [r, g, b, _] = parse_color(color)
        .unwrap_or(Color32::BLACK)
        .to_srgba_unmultiplied();
    let a = (percent.clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8;
    color.0 = color_to_hex(Color32::from_rgba_unmultiplied(r, g, b, a));
    a
}

pub(super) fn apply_color_alpha(color: &mut Color, alpha: u8) {
    if let Some(c) = parse_color(color) {
        let [r, g, b, _] = c.to_srgba_unmultiplied();
        color.0 = color_to_hex(Color32::from_rgba_unmultiplied(r, g, b, alpha));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EffectsHiddenReason {
    Visible,
    NoFillOrOutline,
    NoFill,
    /// A chart, which draws neither.
    Chart,
}

fn effective_fill_style<'a>(
    base: Option<&'a coursecraft_course::FillStyle>,
    state: Option<&'a coursecraft_course::StateDef>,
) -> Option<&'a coursecraft_course::FillStyle> {
    match state {
        Some(s) if s.fill_style.is_some() => s.fill_style.as_ref(),
        // ST-05: solid `fill` without `fill_style` suppresses the base `fill_style`.
        Some(s) if s.clear_fill_style || s.fill.is_some() => None,
        _ => base,
    }
}

fn fill_style_visible(style: &coursecraft_course::FillStyle) -> bool {
    match style {
        coursecraft_course::FillStyle::Linear { stops, .. }
        | coursecraft_course::FillStyle::Radial { stops, .. } => {
            stops
                .iter()
                .take(coursecraft_course::MAX_GRADIENT_STOPS)
                .filter(|stop| parse_color(&stop.color).is_some())
                .count()
                >= 2
        }
        coursecraft_course::FillStyle::Picture { src, .. } => !src.trim().is_empty(),
        coursecraft_course::FillStyle::Pattern { .. } => true,
    }
}

fn outline_visible(outline: &coursecraft_course::Outline) -> bool {
    outline.width.is_finite()
        && outline.width > 0.0
        && outline.width <= 50.0
        && parse_color(&outline.color).is_some_and(|c| c.a() > 0)
}

pub(super) fn effects_hidden_reason(
    obj: &coursecraft_course::Object,
    state_ctx: Option<&StateEditCtx<'_>>,
) -> EffectsHiddenReason {
    let state = state_ctx.map(|ctx| ctx.state);
    match &obj.kind {
        ObjectKind::Shape {
            shape,
            fill,
            fill_style,
            outline,
            ..
        } => {
            let eff_fill = state.and_then(|s| s.fill.as_ref()).unwrap_or(fill);
            let eff_fill_style = effective_fill_style(fill_style.as_ref(), state);
            let eff_outline = if !coursecraft_course::shape_allows_text(*shape) {
                None
            } else {
                match state {
                    Some(s) if s.outline.is_some() => s.outline.as_ref(),
                    Some(s) if s.clear_outline => None,
                    _ => outline.as_ref(),
                }
            };
            let has_fill = eff_fill_style.is_some_and(fill_style_visible)
                || parse_color(eff_fill).is_some_and(|c| c.a() > 0);
            let has_outline = eff_outline.is_some_and(outline_visible);
            if !has_fill && !has_outline {
                EffectsHiddenReason::NoFillOrOutline
            } else {
                EffectsHiddenReason::Visible
            }
        }
        ObjectKind::Button {
            fill, fill_style, ..
        } => {
            let eff_fill = state.and_then(|s| s.fill.as_ref()).unwrap_or(fill);
            let eff_fill_style = effective_fill_style(fill_style.as_ref(), state);
            let has_fill = eff_fill_style.is_some_and(fill_style_visible)
                || parse_color(eff_fill).is_some_and(|c| c.a() > 0);
            if !has_fill {
                EffectsHiddenReason::NoFill
            } else {
                EffectsHiddenReason::Visible
            }
        }
        ObjectKind::Path { path } => {
            let eff_fill = state.and_then(|s| s.fill.as_ref()).or(path.fill.as_ref());
            let eff_fill_style = effective_fill_style(path.fill_style.as_ref(), state);
            let eff_outline = match state {
                Some(s) if s.outline.is_some() => s.outline.as_ref(),
                Some(s) if s.clear_outline => None,
                _ => Some(&path.outline),
            };
            let has_fill = path.closed
                && (eff_fill_style.is_some_and(fill_style_visible)
                    || eff_fill.is_some_and(|f| parse_color(f).is_some_and(|c| c.a() > 0)));
            let has_outline = eff_outline.is_some_and(outline_visible);
            if !has_fill && !has_outline {
                EffectsHiddenReason::NoFillOrOutline
            } else {
                EffectsHiddenReason::Visible
            }
        }
        ObjectKind::Chart { .. } => EffectsHiddenReason::Chart,
        _ => EffectsHiddenReason::Visible,
    }
}

/// Why a shadow inside `obj` would not be drawn, or `None` when it is. It falls over a fill,
/// so it needs one that shows, on the object's plain outline.
pub(crate) fn no_inner_shadow_reason(
    obj: &coursecraft_course::Object,
    state: Option<&coursecraft_course::StateDef>,
) -> Option<&'static str> {
    let colour_shows = |fill: Option<&Color>| {
        state
            .and_then(|s| s.fill.as_ref())
            .or(fill)
            .is_some_and(|f| parse_color(f).is_some_and(|c| c.a() > 0))
    };
    let filled = |fill: Option<&Color>, style: Option<&coursecraft_course::FillStyle>| {
        effective_fill_style(style, state).is_some_and(fill_style_visible) || colour_shows(fill)
    };
    let (filled, tilted) = match &obj.kind {
        ObjectKind::Shape {
            fill,
            fill_style,
            effect_3d,
            ..
        }
        | ObjectKind::Button {
            fill,
            fill_style,
            effect_3d,
            ..
        } => (filled(Some(fill), fill_style.as_ref()), effect_3d.is_some()),
        ObjectKind::Path { path } if path.closed => {
            (filled(path.fill.as_ref(), path.fill_style.as_ref()), false)
        }
        ObjectKind::Image { frame: Some(_), .. } => {
            return Some(tl!("A picture with a frame has no shadow inside"));
        }
        ObjectKind::Image { effect_3d, .. } => (true, effect_3d.is_some()),
        ObjectKind::Table { .. } => (true, false),
        _ => {
            return Some(tl!(
                "Only shapes, buttons, pictures, tables and closed drawings have a shadow inside"
            ));
        }
    };
    if tilted {
        Some(tl!("An object with a 3-D look has no shadow inside"))
    } else if !filled {
        Some(tl!("Add a fill to see a shadow inside"))
    } else {
        None
    }
}

/// Shadow and glow toggles with their values.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn show_effect_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    object_id: &str,
    state_ctx: Option<&StateEditCtx<'_>>,
    base_shadow_some: bool,
    base_glow_some: bool,
    hidden_reason: EffectsHiddenReason,
    no_inner: Option<&'static str>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let mut shadow_changed = false;
    let mut glow_changed = false;
    let mut shadow_preview_id: Option<egui::Id> = None;
    let mut glow_preview_id: Option<egui::Id> = None;
    ui.add_space(4.0);
    inspector_section_header(ui, "Effects");

    let shadow_overridden =
        state_ctx.is_some_and(|ctx| ctx.state.shadow.is_some() || ctx.state.clear_shadow);
    let mut draw_shadow = |ui: &mut Ui| {
        inspector_row_state(
            ui,
            "Shadow",
            state_ctx,
            shadow_overridden,
            "Shadow",
            serde_json::json!({ "shadow": null, "clear_shadow": false }),
            actions,
            |ui| {
                if crate::widgets::checkbox(ui, &mut props.shadow_enabled, "").changed() {
                    shadow_changed = true;
                }
            },
        );
        if props.shadow_enabled {
            inspector_row(ui, "Inside", |ui| {
                shadow_changed |=
                    super::shadows::inside_checkbox(ui, &mut props.shadow.inner, no_inner);
            });
            inspector_row(ui, "Colour", |ui| {
                let (response, valid) =
                    show_color_field(ui, "", &mut props.shadow.color.0, "prop_shadow_color");
                if is_committed(&response, ui) && valid {
                    apply_color_alpha(&mut props.shadow.color, props.shadow_alpha);
                    shadow_changed = true;
                }
            });
            inspector_row(ui, "Opacity", |ui| {
                let orig_pct = alpha_to_percent(props.shadow_alpha);
                let mut opacity_pct = orig_pct;
                let rem_w = ui.available_width().max(30.0);
                let response = add_drag_left(
                    ui,
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    DragValue::new(&mut opacity_pct)
                        .speed(1.0)
                        .range(0.0..=100.0)
                        .fixed_decimals(0)
                        .suffix(" %"),
                );
                match crate::drag_preview::track_drag_value(
                    ui,
                    &response,
                    &mut opacity_pct,
                    orig_pct,
                ) {
                    crate::drag_preview::DragPhase::Preview => {
                        props.shadow_alpha =
                            set_color_alpha_percent(&mut props.shadow.color, opacity_pct);
                        if opacity_pct.is_finite() {
                            shadow_preview_id = Some(response.id);
                        }
                    }
                    crate::drag_preview::DragPhase::Commit => {
                        props.shadow_alpha =
                            set_color_alpha_percent(&mut props.shadow.color, opacity_pct);
                        shadow_changed = true;
                    }
                    crate::drag_preview::DragPhase::Cancelled => {
                        props.shadow_alpha =
                            set_color_alpha_percent(&mut props.shadow.color, opacity_pct);
                    }
                    crate::drag_preview::DragPhase::Idle => {}
                }
            });
            for (label, value, range) in [
                ("Offset X", &mut props.shadow.offset_x, -200.0..=200.0),
                ("Offset Y", &mut props.shadow.offset_y, -200.0..=200.0),
                ("Blur", &mut props.shadow.blur, 0.0..=100.0),
            ] {
                inspector_row(ui, label, |ui| {
                    let rem_w = ui.available_width().max(30.0);
                    let orig = *value;
                    let response = add_drag_left(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        DragValue::new(value).speed(0.5).range(range).suffix(" px"),
                    );
                    match crate::drag_preview::track_drag_value(ui, &response, value, orig) {
                        crate::drag_preview::DragPhase::Preview if value.is_finite() => {
                            shadow_preview_id = Some(response.id);
                        }
                        crate::drag_preview::DragPhase::Commit if value.is_finite() => {
                            shadow_changed = true;
                        }
                        _ => {}
                    }
                });
            }
            let more = super::shadows::show_more_shadows(ui, &mut props.shadow, no_inner);
            shadow_changed |= more.changed;
            shadow_preview_id = more.preview.or(shadow_preview_id);
        }
    };
    let shadow_note = match hidden_reason {
        EffectsHiddenReason::NoFillOrOutline => {
            Some(tl!("Add a fill or outline to see the shadow."))
        }
        EffectsHiddenReason::NoFill => Some(tl!("Add a fill to see the shadow.")),
        EffectsHiddenReason::Chart => Some(tl!("A chart draws no shadow.")),
        EffectsHiddenReason::Visible => None,
    };
    if let Some(note) = shadow_note {
        ui.scope(|ui| {
            if hidden_reason == EffectsHiddenReason::Chart {
                ui.disable();
            } else {
                ui.multiply_opacity(0.6);
            }
            draw_shadow(ui);
        });
        let p = coursecraft_render::palette(ui.ctx());
        ui.add(
            egui::Label::new(
                RichText::new(note)
                    .size(coursecraft_render::SIZE_CAPTION)
                    .color(p.text_secondary),
            )
            .wrap(),
        );
    } else {
        draw_shadow(ui);
    }

    let glow_overridden =
        state_ctx.is_some_and(|ctx| ctx.state.glow.is_some() || ctx.state.clear_glow);
    let mut draw_glow = |ui: &mut Ui| {
        inspector_row_state(
            ui,
            "Glow",
            state_ctx,
            glow_overridden,
            "Glow",
            serde_json::json!({ "glow": null, "clear_glow": false }),
            actions,
            |ui| {
                if crate::widgets::checkbox(ui, &mut props.glow_enabled, "").changed() {
                    glow_changed = true;
                }
            },
        );
        if props.glow_enabled {
            inspector_row(ui, "Colour", |ui| {
                let (response, valid) =
                    show_color_field(ui, "", &mut props.glow.color.0, "prop_glow_color");
                if is_committed(&response, ui) && valid {
                    apply_color_alpha(&mut props.glow.color, props.glow_alpha);
                    glow_changed = true;
                }
            });
            inspector_row(ui, "Opacity", |ui| {
                let orig_pct = alpha_to_percent(props.glow_alpha);
                let mut opacity_pct = orig_pct;
                let rem_w = ui.available_width().max(30.0);
                let response = add_drag_left(
                    ui,
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    DragValue::new(&mut opacity_pct)
                        .speed(1.0)
                        .range(0.0..=100.0)
                        .fixed_decimals(0)
                        .suffix(" %"),
                );
                match crate::drag_preview::track_drag_value(
                    ui,
                    &response,
                    &mut opacity_pct,
                    orig_pct,
                ) {
                    crate::drag_preview::DragPhase::Preview => {
                        props.glow_alpha =
                            set_color_alpha_percent(&mut props.glow.color, opacity_pct);
                        if opacity_pct.is_finite() {
                            glow_preview_id = Some(response.id);
                        }
                    }
                    crate::drag_preview::DragPhase::Commit => {
                        props.glow_alpha =
                            set_color_alpha_percent(&mut props.glow.color, opacity_pct);
                        glow_changed = true;
                    }
                    crate::drag_preview::DragPhase::Cancelled => {
                        props.glow_alpha =
                            set_color_alpha_percent(&mut props.glow.color, opacity_pct);
                    }
                    crate::drag_preview::DragPhase::Idle => {}
                }
            });
            inspector_row(ui, "Size", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let orig = props.glow.size;
                let response = add_drag_left(
                    ui,
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    DragValue::new(&mut props.glow.size)
                        .speed(0.5)
                        .range(0.0..=100.0)
                        .suffix(" px"),
                );
                match crate::drag_preview::track_drag_value(
                    ui,
                    &response,
                    &mut props.glow.size,
                    orig,
                ) {
                    crate::drag_preview::DragPhase::Preview if props.glow.size.is_finite() => {
                        glow_preview_id = Some(response.id);
                    }
                    crate::drag_preview::DragPhase::Commit if props.glow.size.is_finite() => {
                        glow_changed = true;
                    }
                    _ => {}
                }
            });
        }
    };
    let glow_note = match hidden_reason {
        EffectsHiddenReason::NoFillOrOutline => Some(tl!("Add a fill or outline to see the glow.")),
        EffectsHiddenReason::NoFill => Some(tl!("Add a fill to see the glow.")),
        EffectsHiddenReason::Chart => Some(tl!("A chart draws no glow.")),
        EffectsHiddenReason::Visible => None,
    };
    if let Some(note) = glow_note {
        ui.scope(|ui| {
            if hidden_reason == EffectsHiddenReason::Chart {
                ui.disable();
            } else {
                ui.multiply_opacity(0.6);
            }
            draw_glow(ui);
        });
        let p = coursecraft_render::palette(ui.ctx());
        ui.add(
            egui::Label::new(
                RichText::new(note)
                    .size(coursecraft_render::SIZE_CAPTION)
                    .color(p.text_secondary),
            )
            .wrap(),
        );
    } else {
        draw_glow(ui);
    }

    let build_shadow_cmd = |props: &PropertiesState| -> (&'static str, Json) {
        if let Some(ctx) = state_ctx {
            let patch = if props.shadow_enabled {
                serde_json::json!({
                    "shadow": serde_json::to_value(&props.shadow).unwrap_or(Json::Null),
                })
            } else if base_shadow_some {
                serde_json::json!({ "clear_shadow": true })
            } else {
                serde_json::json!({ "shadow": null, "clear_shadow": false })
            };
            patch_state_action(ctx, patch)
        } else {
            let shadow = if props.shadow_enabled {
                serde_json::to_value(&props.shadow).unwrap_or(Json::Null)
            } else {
                Json::Null
            };
            (
                "object.set_shadow",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "shadow": shadow,
                }),
            )
        }
    };
    if shadow_changed {
        actions.push(build_shadow_cmd(props));
    } else if let Some(wid) = shadow_preview_id {
        crate::drag_preview::submit_preview(ui.ctx(), wid, slide_id, vec![build_shadow_cmd(props)]);
    }

    let build_glow_cmd = |props: &PropertiesState| -> (&'static str, Json) {
        if let Some(ctx) = state_ctx {
            let patch = if props.glow_enabled {
                serde_json::json!({
                    "glow": serde_json::to_value(&props.glow).unwrap_or(Json::Null),
                })
            } else if base_glow_some {
                serde_json::json!({ "clear_glow": true })
            } else {
                serde_json::json!({ "glow": null, "clear_glow": false })
            };
            patch_state_action(ctx, patch)
        } else {
            let glow = if props.glow_enabled {
                serde_json::to_value(&props.glow).unwrap_or(Json::Null)
            } else {
                Json::Null
            };
            (
                "object.set_glow",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "glow": glow,
                }),
            )
        }
    };
    if glow_changed {
        actions.push(build_glow_cmd(props));
    } else if let Some(wid) = glow_preview_id {
        crate::drag_preview::submit_preview(ui.ctx(), wid, slide_id, vec![build_glow_cmd(props)]);
    }
}

/// What Properties › Object › Style › More… draws for.
pub(super) struct StyleMoreCtx<'a> {
    pub slide: &'a coursecraft_course::Slide,
    pub obj: &'a coursecraft_course::Object,
    pub state_ctx: Option<&'a StateEditCtx<'a>>,
    pub media_names: &'a [String],
}

/// A shape's, button's or picture's reflection, soft edge and 3-D rows. They are not
/// part of a state, so they wait while one is being edited.
fn style_extra_effects(
    ui: &mut Ui,
    slide_id: &str,
    obj: &coursecraft_course::Object,
    state_ctx_ref: Option<&StateEditCtx<'_>>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    if state_ctx_ref.is_some() {
        return;
    }
    let (reflection, soft_edge, effect_3d, cmd) = match &obj.kind {
        ObjectKind::Shape {
            reflection,
            soft_edge,
            effect_3d,
            ..
        }
        | ObjectKind::Button {
            reflection,
            soft_edge,
            effect_3d,
            ..
        } => (
            reflection.as_ref(),
            *soft_edge,
            effect_3d.as_ref(),
            "object.set_effects",
        ),
        ObjectKind::Image {
            reflection,
            soft_edge,
            effect_3d,
            ..
        } => (
            reflection.as_ref(),
            *soft_edge,
            effect_3d.as_ref(),
            "image.set_style",
        ),
        _ => return,
    };
    crate::picture_style::effect_rows(
        ui,
        slide_id,
        &obj.id,
        reflection,
        soft_edge,
        cmd,
        actions_to_run,
    );
    crate::effect_3d_ui::rows(ui, slide_id, &obj.id, effect_3d, cmd, actions_to_run);
}

/// Properties › Object › Style › More… (`docs/ui/panels.md`): the gradient or picture
/// fill, the outline's dashes and corners, a picture's frame and shape, then the
/// effects (shadow, glow, and for shapes, buttons and pictures reflection, soft edges
/// and 3-D). The Common rows above hold the shape, fill and outline.
pub(super) fn show_style_more_rows(
    ui: &mut Ui,
    props: &mut PropertiesState,
    ctx: &StyleMoreCtx<'_>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let (slide, obj, state_ctx_ref) = (ctx.slide, ctx.obj, ctx.state_ctx);
    let more = super::SectionRows::More;
    match &obj.kind {
        ObjectKind::Shape {
            shape,
            fill,
            outline,
            ..
        } => {
            shape_fill_rows(
                ui,
                props,
                slide,
                obj,
                shape,
                fill,
                state_ctx_ref,
                ctx.media_names,
                more,
                actions_to_run,
            );
            shape_outline_rows(
                ui,
                props,
                slide,
                obj,
                Some(shape),
                fill,
                outline,
                state_ctx_ref,
                more,
                actions_to_run,
            );
        }
        ObjectKind::Button {
            fill,
            fill_style,
            outline,
            ..
        } => {
            super::button_fill_rows(
                ui,
                props,
                slide,
                obj,
                fill,
                fill_style,
                state_ctx_ref,
                ctx.media_names,
                more,
                actions_to_run,
            );
            shape_outline_rows(
                ui,
                props,
                slide,
                obj,
                None,
                fill,
                outline,
                state_ctx_ref,
                more,
                actions_to_run,
            );
        }
        ObjectKind::Image {
            shape,
            outline,
            frame,
            ..
        } => {
            crate::picture_gallery::frame_picker_row(
                ui,
                &slide.id,
                &obj.id,
                frame.as_ref(),
                state_ctx_ref,
                actions_to_run,
            );
            super::media::image_shape_row(
                ui,
                &slide.id,
                &obj.id,
                &obj.kind,
                *shape,
                state_ctx_ref,
                actions_to_run,
            );
            let transparent = Color("#00000000".into());
            shape_outline_rows(
                ui,
                props,
                slide,
                obj,
                None,
                &transparent,
                outline,
                state_ctx_ref,
                more,
                actions_to_run,
            );
        }
        _ => {}
    }
    // Draws its own Effects caption.
    show_effect_controls(
        ui,
        props,
        &slide.id,
        &obj.id,
        state_ctx_ref,
        obj.shadow.is_some(),
        obj.glow.is_some(),
        effects_hidden_reason(obj, state_ctx_ref),
        no_inner_shadow_reason(obj, state_ctx_ref.map(|ctx| ctx.state)),
        actions_to_run,
    );
    style_extra_effects(ui, &slide.id, obj, state_ctx_ref, actions_to_run);
    // Not part of a state either.
    if state_ctx_ref.is_none() {
        super::backdrop::show_backdrop_rows(ui, slide, obj, actions_to_run);
    }
}

/// A shape's Fill rows: `Common` the fill on or off and its colour, `More` the fill
/// style (gradient, picture). Properties › Object › Style draws both.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn shape_fill_rows(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    shape: &ShapeKind,
    fill: &Color,
    state_ctx_ref: Option<&StateEditCtx<'_>>,
    media_names: &[String],
    rows: super::SectionRows,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let base_kind = serde_json::to_value(&obj.kind).unwrap_or(Json::Null);
    let kind_with = |shape: ShapeKind, fill: &str| -> Json {
        let mut kind = base_kind.clone();
        kind["shape"] = serde_json::json!(shape);
        kind["fill"] = serde_json::json!(fill);
        kind
    };
    let eff_fill = state_ctx_ref
        .and_then(|ctx| ctx.state.fill.as_ref())
        .unwrap_or(fill);
    // A gradient/picture `fill_style` counts as a fill even when the solid fallback
    // colour is transparent, or its controls would be hidden while it still draws (BH-A14).
    let has_fill = eff_fill.0 != "#00000000" || props.fill_style.is_some();
    let fill_overridden = state_ctx_ref.is_some_and(|ctx| ctx.state.fill.is_some());
    if rows == super::SectionRows::Common {
        let mut row_actions: Vec<(&'static str, Json)> = Vec::new();
        inspector_row_state(
            ui,
            "Fill",
            state_ctx_ref,
            fill_overridden,
            "Fill",
            serde_json::json!({ "fill": null }),
            actions_to_run,
            |ui| {
                let actions_to_run = &mut row_actions;
                let mut checked = has_fill;
                if crate::widgets::checkbox(ui, &mut checked, "").changed() {
                    let base_fill_style = match &obj.kind {
                        ObjectKind::Shape { fill_style, .. } => fill_style.clone(),
                        _ => None,
                    };
                    let state_name = state_ctx_ref.map(|ctx| ctx.state_name);
                    if !checked {
                        let current_fill_style = if state_ctx_ref.is_some() {
                            props.fill_style.clone()
                        } else {
                            base_fill_style
                        };
                        props.remember_fill(
                            &slide.id,
                            &obj.id,
                            state_name,
                            &eff_fill.0,
                            current_fill_style,
                        );
                        props.shape_fill = "#00000000".to_owned();
                        props.fill_style = None;
                        if let Some(ctx) = state_ctx_ref {
                            actions_to_run.push(patch_state_action(
                                ctx,
                                serde_json::json!({
                                    "fill": "#00000000",
                                    "fill_style": null,
                                    "clear_fill_style": false,
                                }),
                            ));
                        } else {
                            let mut kind = kind_with(*shape, "#00000000");
                            kind["fill_style"] = Json::Null;
                            actions_to_run.push((
                                "object.update",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "kind": kind,
                                }),
                            ));
                        }
                    } else {
                        let (next_color, next_style) = props.restore_fill(
                            &slide.id,
                            &obj.id,
                            state_name,
                            &props.shape_fill,
                            "#D0D7DE",
                        );
                        props.shape_fill = next_color.clone();
                        props.fill_style = next_style.clone();
                        if let Some(ctx) = state_ctx_ref {
                            actions_to_run.push(patch_state_action(
                                ctx,
                                serde_json::json!({
                                    "fill": next_color,
                                    "fill_style": fill_style_json(&next_style),
                                    "clear_fill_style": false,
                                }),
                            ));
                        } else {
                            let mut kind = kind_with(*shape, &next_color);
                            kind["fill_style"] = fill_style_json(&next_style);
                            actions_to_run.push((
                                "object.update",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "kind": kind,
                                }),
                            ));
                        }
                    }
                }
                if has_fill {
                    let (cr, valid_color) =
                        show_color_field(ui, "", &mut props.shape_fill, "prop_shape_fill");
                    props.color_rect = Some(cr.rect);
                    if is_committed(&cr, ui) && valid_color && props.shape_fill.trim() != eff_fill.0
                    {
                        if let Some(ctx) = state_ctx_ref {
                            actions_to_run.push(patch_state_action(
                                ctx,
                                serde_json::json!({ "fill": props.shape_fill.trim() }),
                            ));
                        } else {
                            actions_to_run.push((
                                "object.update",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "kind": kind_with(*shape, props.shape_fill.trim()),
                                }),
                            ));
                        }
                    }
                }
            },
        );
        actions_to_run.extend(row_actions);
    }

    if has_fill && rows == super::SectionRows::More {
        let base_fill_style_some = matches!(
            &obj.kind,
            ObjectKind::Shape {
                fill_style: Some(_),
                ..
            }
        );
        show_fill_style_editor(
            ui,
            props,
            &eff_fill.0,
            &slide.id,
            &obj.id,
            media_names,
            state_ctx_ref,
            base_fill_style_some,
            actions_to_run,
        );
    }
}

/// A shape's, button's or picture's Outline rows: `Common` on or off, colour and
/// width, `More` dash and corners. Properties › Object › Style draws both.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn shape_outline_rows(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    shape: Option<&ShapeKind>,
    fill: &Color,
    outline: &Option<coursecraft_course::Outline>,
    state_ctx_ref: Option<&StateEditCtx<'_>>,
    rows: super::SectionRows,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let base_kind = serde_json::to_value(&obj.kind).unwrap_or(Json::Null);
    // A button has no shape of its own: its kind is sent as it is.
    let kind_with = |shape: Option<ShapeKind>, fill: &str| -> Json {
        let mut kind = base_kind.clone();
        if let Some(shape) = shape {
            kind["shape"] = serde_json::json!(shape);
            kind["fill"] = serde_json::json!(fill);
        }
        kind
    };
    let is_shape = shape.is_some();
    let shape = shape.copied();
    let shape_outline_overridden =
        state_ctx_ref.is_some_and(|ctx| ctx.state.outline.is_some() || ctx.state.clear_outline);
    let build_shape_outline = |props: &PropertiesState| {
        outline_json(
            &props.shape_outline_color,
            props.shape_outline_width,
            props.shape_outline_dash,
            &props.shape_outline_dash_pattern,
            props.shape_outline_join,
            &props.shape_outline_extra,
        )
    };
    let common = rows == super::SectionRows::Common;
    if common {
        let mut row_actions: Vec<(&'static str, Json)> = Vec::new();
        inspector_row_state(
            ui,
            "Outline",
            state_ctx_ref,
            shape_outline_overridden,
            "Outline",
            serde_json::json!({ "outline": null, "clear_outline": false }),
            actions_to_run,
            |ui| {
                let actions_to_run = &mut row_actions;
                let mut has_outline = props.shape_outline_enabled;
                if crate::widgets::checkbox(ui, &mut has_outline, "").changed() {
                    props.shape_outline_enabled = has_outline;
                    if let Some(ctx) = state_ctx_ref {
                        let patch = if has_outline {
                            serde_json::json!({ "outline": build_shape_outline(props) })
                        } else if outline.is_some() {
                            serde_json::json!({ "clear_outline": true })
                        } else {
                            serde_json::json!({ "outline": null, "clear_outline": false })
                        };
                        actions_to_run.push(patch_state_action(ctx, patch));
                    } else {
                        let out_json = if has_outline {
                            build_shape_outline(props)
                        } else {
                            Json::Null
                        };
                        let mut kind = kind_with(shape, &fill.0);
                        kind["outline"] = out_json;
                        actions_to_run.push((
                            "object.update",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "kind": kind,
                            }),
                        ));
                    }
                }
            },
        );
        actions_to_run.extend(row_actions);
    }

    if props.shape_outline_enabled {
        if common {
            inspector_row(ui, "Colour", |ui| {
                let (cr, valid_color) = show_color_field(
                    ui,
                    "",
                    &mut props.shape_outline_color,
                    "prop_shape_outline_color",
                );
                props.color_rect = Some(cr.rect);
                if is_committed(&cr, ui) && valid_color {
                    let before = state_ctx_ref
                        .and_then(|ctx| ctx.state.outline.as_ref())
                        .or(outline.as_ref());
                    props.shape_outline_extra = props
                        .shape_outline_extra
                        .with_colour(&props.shape_outline_color, before.map(|o| &o.color));
                    if let Some(ctx) = state_ctx_ref {
                        actions_to_run.push(patch_state_action(
                            ctx,
                            serde_json::json!({ "outline": build_shape_outline(props) }),
                        ));
                    } else {
                        let mut kind = kind_with(shape, &fill.0);
                        kind["outline"] = build_shape_outline(props);
                        actions_to_run.push((
                            "object.update",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "kind": kind,
                            }),
                        ));
                    }
                }
            });
        }

        let build_outline_cmd = |props: &PropertiesState| -> (&'static str, Json) {
            if let Some(ctx) = state_ctx_ref {
                patch_state_action(
                    ctx,
                    serde_json::json!({ "outline": build_shape_outline(props) }),
                )
            } else {
                let mut kind = kind_with(shape, &fill.0);
                kind["outline"] = build_shape_outline(props);
                (
                    "object.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "kind": kind,
                    }),
                )
            }
        };

        if common {
            inspector_row(ui, "Width", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let orig = props.shape_outline_width;
                let r = add_drag_left(
                    ui,
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    DragValue::new(&mut props.shape_outline_width)
                        .speed(0.25)
                        .range(0.0..=50.0)
                        .suffix(" px"),
                );
                let phase = crate::drag_preview::track_drag_value(
                    ui,
                    &r,
                    &mut props.shape_outline_width,
                    orig,
                );
                let valid = props.shape_outline_width.is_finite()
                    && (0.0..=50.0).contains(&props.shape_outline_width);
                match phase {
                    crate::drag_preview::DragPhase::Preview => {
                        if valid {
                            crate::drag_preview::submit_preview(
                                ui.ctx(),
                                r.id,
                                &slide.id,
                                vec![build_outline_cmd(props)],
                            );
                        } else {
                            crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
                        }
                    }
                    crate::drag_preview::DragPhase::Commit if valid => {
                        actions_to_run.push(build_outline_cmd(props));
                    }
                    _ => {}
                }
            });
        }

        if !common {
            let mut dash_preview_id = None;
            if show_dash_controls(
                ui,
                "prop_shape_outline",
                &mut props.shape_outline_dash,
                &mut props.shape_outline_dash_pattern,
                &mut props.shape_outline_dash_length,
                &mut props.shape_outline_gap,
                &mut dash_preview_id,
            ) {
                actions_to_run.push(build_outline_cmd(props));
            } else if let Some(wid) = dash_preview_id {
                crate::drag_preview::submit_preview(
                    ui.ctx(),
                    wid,
                    &slide.id,
                    vec![build_outline_cmd(props)],
                );
            }
            let extra = super::outline_extra::show_outline_extra(
                ui,
                "prop_shape_outline",
                &props.shape_outline_color,
                &mut props.shape_outline_extra,
            );
            if extra.changed {
                actions_to_run.push(build_outline_cmd(props));
            } else if let Some(wid) = extra.preview {
                crate::drag_preview::submit_preview(
                    ui.ctx(),
                    wid,
                    &slide.id,
                    vec![build_outline_cmd(props)],
                );
            }
            // `object.set_outline_join` only knows shapes and freeforms; a button's rounded
            // corners are fixed, so the control is for shapes.
            if is_shape
                && show_corners_control(ui, "prop_shape_outline", &mut props.shape_outline_join)
            {
                if let Some(ctx) = state_ctx_ref {
                    actions_to_run.push(patch_state_action(
                        ctx,
                        serde_json::json!({ "outline": build_shape_outline(props) }),
                    ));
                } else {
                    actions_to_run.push((
                        "object.set_outline_join",
                        serde_json::json!({
                            "slide": slide.id,
                            "object": obj.id,
                            "join": props.shape_outline_join,
                        }),
                    ));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_dash_fields(
    outline: &coursecraft_course::Outline,
    dash: &mut coursecraft_course::DashStyle,
    pattern: &mut Option<Vec<f32>>,
    dash_len: &mut f32,
    gap: &mut f32,
) {
    *dash = outline.dash;
    *pattern = outline.dash_pattern.clone();
    let effective = outline.effective_dash_pattern();
    *dash_len = effective.first().copied().unwrap_or(3.0);
    *gap = effective.get(1).copied().unwrap_or(2.0);
}

pub(super) fn outline_json(
    color: &str,
    width: f32,
    dash: coursecraft_course::DashStyle,
    dash_pattern: &Option<Vec<f32>>,
    join: coursecraft_course::LineJoin,
    extra: &super::OutlineExtra,
) -> Json {
    let mut obj = match dash_pattern {
        Some(pattern) => serde_json::json!({
            "color": color.trim(),
            "width": width,
            "dash": dash,
            "dash_pattern": pattern,
        }),
        None => serde_json::json!({
            "color": color.trim(),
            "width": width,
            "dash": dash,
        }),
    };
    if !join.is_default() {
        obj["join"] = serde_json::json!(join);
    }
    if !extra.cap.is_default() {
        obj["cap"] = serde_json::json!(extra.cap);
    }
    if let Some(gradient) = &extra.gradient {
        obj["gradient"] = serde_json::json!(gradient);
    }
    obj
}

pub(super) fn show_corners_control(
    ui: &mut Ui,
    id_prefix: &str,
    join: &mut coursecraft_course::LineJoin,
) -> bool {
    let mut changed = false;
    inspector_row(ui, "Corners", |ui| {
        let label = match *join {
            coursecraft_course::LineJoin::Miter => tl!("Sharp"),
            coursecraft_course::LineJoin::Round => tl!("Round"),
            coursecraft_course::LineJoin::Bevel => tl!("Bevel"),
        };
        let rem_w = ui.available_width().max(30.0);
        crate::widgets::styled_combo(ui, format!("{id_prefix}_corners"), rem_w)
            .selected_text(label)
            .show_ui(ui, |ui| {
                for (choice, choice_label) in [
                    (coursecraft_course::LineJoin::Miter, tl!("Sharp")),
                    (coursecraft_course::LineJoin::Round, tl!("Round")),
                    (coursecraft_course::LineJoin::Bevel, tl!("Bevel")),
                ] {
                    if ui.selectable_value(join, choice, choice_label).clicked() {
                        changed = true;
                    }
                }
            });
    });
    changed
}

pub(super) fn show_dash_controls(
    ui: &mut Ui,
    id_prefix: &str,
    dash: &mut coursecraft_course::DashStyle,
    dash_pattern: &mut Option<Vec<f32>>,
    dash_len: &mut f32,
    gap: &mut f32,
    preview_id: &mut Option<egui::Id>,
) -> bool {
    let mut changed = false;
    inspector_row(ui, "Dash", |ui| {
        let label = match *dash {
            coursecraft_course::DashStyle::Solid => tl!("Solid"),
            coursecraft_course::DashStyle::Dash => tl!("Dash"),
            coursecraft_course::DashStyle::Dot => tl!("Dot"),
            coursecraft_course::DashStyle::DashDot => tl!("Dash-dot"),
            coursecraft_course::DashStyle::Custom => tl!("Custom"),
        };
        let rem_w = ui.available_width().max(30.0);
        crate::widgets::styled_combo(ui, format!("{id_prefix}_dash"), rem_w)
            .selected_text(label)
            .show_ui(ui, |ui| {
                for (choice, choice_label) in [
                    (coursecraft_course::DashStyle::Solid, tl!("Solid")),
                    (coursecraft_course::DashStyle::Dash, tl!("Dash")),
                    (coursecraft_course::DashStyle::Dot, tl!("Dot")),
                    (coursecraft_course::DashStyle::DashDot, tl!("Dash-dot")),
                    (coursecraft_course::DashStyle::Custom, tl!("Custom")),
                ] {
                    if ui.selectable_value(dash, choice, choice_label).clicked() {
                        if choice == coursecraft_course::DashStyle::Custom {
                            if dash_pattern.is_none() {
                                *dash_pattern = Some(vec![*dash_len, *gap]);
                            }
                        } else {
                            *dash_pattern = None;
                            let def = choice.default_pattern();
                            if def.len() >= 2 {
                                *dash_len = def[0];
                                *gap = def[1];
                            }
                        }
                        changed = true;
                    }
                }
            });
    });

    if *dash != coursecraft_course::DashStyle::Solid {
        let mut spacing_committed = false;
        let mut spacing_preview = None;
        let mut spacing_cancelled = false;
        for (label, value) in [("Dash length", &mut *dash_len), ("Gap", &mut *gap)] {
            inspector_row(ui, label, |ui| {
                let rem_w = ui.available_width().max(30.0);
                let orig = *value;
                let r = add_drag_left(
                    ui,
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    DragValue::new(value)
                        .speed(0.1)
                        .range(0.2..=50.0)
                        .suffix("×"),
                );
                let phase = crate::drag_preview::track_drag_value(ui, &r, value, orig);
                let valid = value.is_finite() && (0.2..=50.0).contains(value);
                match phase {
                    crate::drag_preview::DragPhase::Preview => {
                        if valid {
                            spacing_preview = Some(r.id);
                        } else {
                            crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
                        }
                    }
                    crate::drag_preview::DragPhase::Commit if valid => {
                        spacing_committed = true;
                    }
                    crate::drag_preview::DragPhase::Cancelled => {
                        spacing_cancelled = true;
                    }
                    _ => {}
                }
            });
        }
        if spacing_committed || spacing_preview.is_some() || spacing_cancelled {
            let d = dash_len.clamp(0.2, 50.0);
            let g = gap.clamp(0.2, 50.0);
            *dash_pattern = if *dash == coursecraft_course::DashStyle::DashDot {
                let dot = dash_pattern
                    .as_ref()
                    .and_then(|p| p.get(2).copied())
                    .unwrap_or(1.0);
                Some(vec![d, g, dot, g])
            } else {
                Some(vec![d, g])
            };
            if let Some(wid) = spacing_preview {
                *preview_id = Some(wid);
            }
            if spacing_committed {
                changed = true;
            }
        }
    }
    changed
}

fn line_end_label(end: coursecraft_course::LineEnd) -> &'static str {
    match end {
        coursecraft_course::LineEnd::None => "None",
        coursecraft_course::LineEnd::Arrow => "Arrow",
        coursecraft_course::LineEnd::OpenArrow => "Open arrow",
        coursecraft_course::LineEnd::Dot => "Dot",
        coursecraft_course::LineEnd::Diamond => "Diamond",
    }
}

pub(super) fn show_line_end_combo(ui: &mut Ui, id: &str, value: &mut coursecraft_course::LineEnd) {
    let rem_w = ui.available_width().max(30.0);
    crate::widgets::styled_combo(ui, id, rem_w)
        .selected_text(tl!(line_end_label(*value)))
        .show_ui(ui, |ui| {
            for end in [
                coursecraft_course::LineEnd::None,
                coursecraft_course::LineEnd::Arrow,
                coursecraft_course::LineEnd::OpenArrow,
                coursecraft_course::LineEnd::Dot,
                coursecraft_course::LineEnd::Diamond,
            ] {
                ui.selectable_value(value, end, tl!(line_end_label(end)));
            }
        });
}
