//! After the colours move: derived button states follow their new base, and
//! text that became hard to read takes the theme's text or background colour.
//! Old and new courses have the same shape, so they are walked side by side.

use std::collections::{BTreeMap, BTreeSet};

use super::with_alpha_of;
use crate::audit::{Background, Frame, composite_above, measure_background, opaque_cover};
use crate::recolor::normalize_hex;
use crate::table_style::{CellPlace, TableStyleOptions, cell_look};
use crate::{
    ALL_THEME_COLOR_SLOTS, Color, Course, Layer, Object, ObjectKind, PlayerSettings, Rect, Rgba,
    SCHEMA_VERSION, Slide, StateDef, StateExtra, StateExtraKind, TextRun, TextStyle, Theme,
    ThemeColorSlot, contrast_ratio, default_button_states, default_selected_state, parse_color,
};

/// The least contrast text must keep.
const MINIMUM: f64 = 4.5;

const WHITE: Rgba = Rgba {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

fn pairs<'a>(
    old: &'a Course,
    new: &'a mut Course,
) -> impl Iterator<Item = (&'a Slide, &'a mut Slide)> {
    let scenes = old.scenes.iter().flat_map(|s| &s.slides);
    let banks = old.banks.iter().flat_map(|b| &b.slides);
    let olds = scenes
        .chain(banks)
        .chain(&old.masters)
        .chain(&old.templates)
        .chain(old.feedback_layouts.as_ref())
        .chain(&old.components);
    let news = new
        .scenes
        .iter_mut()
        .flat_map(|s| &mut s.slides)
        .chain(new.banks.iter_mut().flat_map(|b| &mut b.slides))
        .chain(new.masters.iter_mut())
        .chain(new.templates.iter_mut())
        .chain(new.feedback_layouts.as_mut())
        .chain(new.components.iter_mut());
    olds.zip(news)
}

fn object_pairs<'a>(
    old: &'a Slide,
    new: &'a mut Slide,
) -> impl Iterator<Item = (&'a Object, &'a mut Object)> {
    let olds = old
        .objects
        .iter()
        .chain(old.layers.iter().flat_map(|l| &l.objects));
    let news = new
        .objects
        .iter_mut()
        .chain(new.layers.iter_mut().flat_map(|l| &mut l.objects));
    olds.zip(news)
}

fn base_fill(object: &Object) -> Option<&Color> {
    match &object.kind {
        ObjectKind::Button { fill, .. } | ObjectKind::Shape { fill, .. } => Some(fill),
        ObjectKind::Path { path } if path.closed => path.fill.as_ref(),
        _ => None,
    }
}

/// The states a new button or button-set member gets for `theme`.
fn derived_states(theme: &Theme, object: &Object) -> Vec<StateDef> {
    let mut states = base_fill(object)
        .map(|fill| default_button_states(theme, fill))
        .unwrap_or_default();
    states.push(default_selected_state(theme, &object.kind));
    states
}

/// State colours the editor worked out from the old theme follow the new one.
/// A state colour that differs from the derived one is the author's and stays
/// (after the plain colour mapping).
pub(super) fn button_states(old: &Course, new: &mut Course) -> usize {
    let new_theme = new.theme.clone();
    let mut changed: usize = 0;
    for (old_slide, new_slide) in pairs(old, new) {
        for (before, after) in object_pairs(old_slide, new_slide) {
            if base_fill(before).is_none() || before.states.is_empty() {
                continue;
            }
            let was = derived_states(&old.theme, before);
            let now = derived_states(&new_theme, after);
            for (old_state, state) in before.states.iter().zip(after.states.iter_mut()) {
                let (Some(d_old), Some(d_new)) = (
                    was.iter().find(|s| s.name == old_state.name),
                    now.iter().find(|s| s.name == old_state.name),
                ) else {
                    continue;
                };
                if old_state.fill.is_some()
                    && old_state.fill == d_old.fill
                    && state.fill != d_new.fill
                {
                    state.fill.clone_from(&d_new.fill);
                    changed = changed.saturating_add(1);
                }
                if let (Some(a), Some(b), Some(c)) =
                    (&old_state.outline, &d_old.outline, &d_new.outline)
                    && a.color == b.color
                    && let Some(outline) = state.outline.as_mut()
                    && outline.color != c.color
                {
                    outline.color = c.color.clone();
                    changed = changed.saturating_add(1);
                }
            }
        }
    }
    changed
}

/// The solid colour behind `frame` on `slide`, or `None` when a picture,
/// gradient, pattern or anything else that cannot be measured is there.
fn behind(course: &Course, slide: &Slide, frame: Frame, below: &[&Object]) -> Option<Rgba> {
    let cover = below
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, o)| opaque_cover(o, frame).map(|color| (i, color)));
    let rest = match cover {
        Some((i, _)) => below.get(i + 1..).unwrap_or(&[]),
        None => {
            if !course.slide_background_is_plain(slide) {
                return None;
            }
            below
        }
    };
    let unmeasured = rest.iter().any(|o| {
        !matches!(
            o.kind,
            ObjectKind::Shape { .. } | ObjectKind::Text { .. } | ObjectKind::Spotlight { .. }
        ) && !o.is_placeholder()
            && o.start_state() != "hidden"
            && Frame::from_rect(&o.frame).is_some_and(|f| f.overlaps(frame))
    });
    if unmeasured {
        return None;
    }
    let measured = match cover {
        Some((_, color)) => composite_above(color, frame, rest),
        None => measure_background(course, slide, frame, below),
    };
    match measured {
        Background::Known(color) => Some(color),
        Background::Unknown => None,
    }
}

/// `fill` as the backdrop of the text on it: itself when opaque, over what is
/// behind when translucent, and just what is behind when fully clear.
fn on_fill(fill: Option<&Color>, under: Option<Rgba>) -> Option<Rgba> {
    match fill.and_then(parse_color) {
        Some(f) if f.a == 255 => Some(f),
        Some(f) if f.a > 0 => Some(f.over(under?)),
        _ => under,
    }
}

fn is_theme_color(theme: &Theme, color: &Color) -> bool {
    let Some(normal) = normalize_hex(&color.0) else {
        return false;
    };
    let Some(rgb) = normal.get(1..7) else {
        return false;
    };
    ALL_THEME_COLOR_SLOTS
        .into_iter()
        .any(|slot| theme.effective_slot(slot).0.get(1..7) == Some(rgb))
}

/// Between `theme.text` and `theme.background` (preserving `color`'s alpha), the one
/// with strictly higher worst-case contrast across `bgs`, when `color` is under `MINIMUM`.
fn best_theme_ink_multi(theme: &Theme, color: &Color, bgs: &[Rgba]) -> Option<Color> {
    if bgs.is_empty() {
        return None;
    }
    let current_rgba = parse_color(color)?;
    let min_ratio = |c: Rgba| {
        bgs.iter()
            .map(|&bg| contrast_ratio(c.over(bg), bg))
            .fold(f64::INFINITY, f64::min)
    };
    let current = min_ratio(current_rgba);
    if current >= MINIMUM {
        return None;
    }
    let text = with_alpha_of(&theme.text, color)?;
    let background = with_alpha_of(&theme.background, color)?;
    let score = |c: &Color| parse_color(c).map_or(0.0, min_ratio);
    let best = if score(&text) >= score(&background) {
        text
    } else {
        background
    };
    (score(&best) > current).then_some(best)
}

fn best_theme_ink(theme: &Theme, color: &Color, bg: Rgba) -> Option<Color> {
    best_theme_ink_multi(theme, color, &[bg])
}

struct Fix<'a> {
    old_theme: &'a Theme,
    theme: &'a Theme,
    /// When true (`slide.set_design` / pack layout updates), unchanged author colours
    /// that are not theme colours are left alone unless `force` is set.
    theme_colors_only: bool,
    count: usize,
}

impl Fix<'_> {
    /// The colour `new` should be replaced with, when this command changed it
    /// or its backdrop (or `force` is set) and it is now hard to read.
    fn pick(&self, old: (&Color, Option<Rgba>), new: (&Color, Rgba), force: bool) -> Option<Color> {
        let (old_color, new_color) = (parse_color(old.0)?, parse_color(new.0)?);
        let (old_bg, bg) = (old.1, new.1);
        if !force {
            if old_color == new_color && old_bg == Some(bg) {
                return None;
            }
            if old_color == new_color
                && (self.theme_colors_only || old_bg.is_none())
                && !is_theme_color(self.theme, new.0)
            {
                return None;
            }
        }
        best_theme_ink(self.theme, new.0, bg)
    }

    fn color(&mut self, color: &mut Color, old: (&Color, Option<Rgba>), bg: Rgba, force: bool) {
        if let Some(best) = self.pick(old, (color, bg), force) {
            *color = best;
            self.count = self.count.saturating_add(1);
        }
    }

    /// The box's readable ink for an uncoloured link when the theme's link colour is
    /// unreadable on `bg`: the box's text colour if it reads on `bg`, else the theme's
    /// text or background colour.
    fn link_fallback(&self, box_color: &Color, link_color: &Color, bg: Rgba) -> Option<Color> {
        let link_rgba = parse_color(link_color)?;
        if contrast_ratio(link_rgba.over(bg), bg) >= MINIMUM {
            return None;
        }
        if let Some(box_rgba) = parse_color(box_color)
            && contrast_ratio(box_rgba.over(bg), bg) >= MINIMUM
        {
            return Some(box_color.clone());
        }
        best_theme_ink(self.theme, link_color, bg)
    }

    /// A text style and its runs on one backdrop. An uncoloured link on a ground where the
    /// theme's link colour is unreadable takes the box's text colour (staying underlined).
    fn text(
        &mut self,
        (old_style, old_runs, old_bg): (&TextStyle, &[TextRun], Option<Rgba>),
        style: &mut TextStyle,
        runs: &mut [TextRun],
        bg: Rgba,
        force_style: bool,
    ) {
        if runs.is_empty() || runs.iter().any(|r| r.color.is_none() && r.link.is_none()) {
            self.color(
                &mut style.color,
                (&old_style.color, old_bg),
                bg,
                force_style,
            );
        }
        let old_link = self.old_theme.effective_slot(ThemeColorSlot::Link);
        let new_link = self.theme.effective_slot(ThemeColorSlot::Link);
        for (i, run) in runs.iter_mut().enumerate() {
            let before = old_runs.get(i);
            let Some(run_bg) = on_fill(run.highlight.as_ref(), Some(bg)) else {
                continue;
            };
            let old_run_bg = on_fill(before.and_then(|r| r.highlight.as_ref()), old_bg);
            if let Some(color) = run.color.as_mut() {
                let was = before
                    .and_then(|r| r.color.as_ref())
                    .unwrap_or(&old_style.color);
                self.color(color, (was, old_run_bg), run_bg, false);
            } else if run.link.is_some() {
                let was_link = before.and_then(|r| r.color.as_ref()).unwrap_or(&old_link);
                let changed = force_style
                    || parse_color(was_link) != parse_color(&new_link)
                    || old_run_bg != Some(run_bg);
                if changed && let Some(chosen) = self.link_fallback(&style.color, &new_link, run_bg)
                {
                    run.color = Some(chosen);
                    self.count = self.count.saturating_add(1);
                }
            }
        }
    }
}

struct Backdrop {
    old: Option<Rgba>,
    new: Option<Rgba>,
}

/// Classification of every [`ObjectKind`] for the contrast rule.
/// Exhaustive on purpose: adding a new object kind with coloured text forces a decision here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContrastTextKind {
    /// Carries `(TextStyle, &[TextRun])` (or button states) over `own_fill` + backdrop.
    Styled,
    /// Table: per-cell `(TextStyle, &[TextRun])` over cell/style fill + backdrop.
    Table,
    /// Chart: optional `text_color` over `background` + backdrop.
    Chart,
    /// Carries no slide-backdrop coloured text (no text, or widget/card sets its own ground).
    None,
}

pub(crate) fn contrast_text_kind(kind: &ObjectKind) -> ContrastTextKind {
    match kind {
        ObjectKind::Text { .. }
        | ObjectKind::Shape { .. }
        | ObjectKind::Path { .. }
        | ObjectKind::Timer { .. }
        | ObjectKind::Button { .. } => ContrastTextKind::Styled,
        ObjectKind::Table { .. } => ContrastTextKind::Table,
        ObjectKind::Chart { .. } => ContrastTextKind::Chart,
        ObjectKind::Image { .. }
        | ObjectKind::Audio { .. }
        | ObjectKind::Video { .. }
        | ObjectKind::Web { .. }
        | ObjectKind::TextEntry { .. }
        | ObjectKind::Slider { .. }
        | ObjectKind::Dial { .. }
        | ObjectKind::Checkbox { .. }
        | ObjectKind::RadioGroup { .. }
        | ObjectKind::Marker { .. }
        | ObjectKind::ScrollPanel { .. }
        | ObjectKind::ProgressMeter { .. }
        | ObjectKind::Lottie { .. }
        | ObjectKind::Icon { .. }
        | ObjectKind::Spotlight { .. }
        | ObjectKind::Hotspot { .. } => ContrastTextKind::None,
    }
}

fn shown_text(object: &Object) -> Option<(&TextStyle, &[TextRun])> {
    match &object.kind {
        ObjectKind::Text { style, runs, .. } => Some((style, runs)),
        ObjectKind::Shape { text: Some(t), .. } => Some((&t.style, &t.runs)),
        ObjectKind::Path { path } => path.text.as_ref().map(|t| (&t.style, t.runs.as_slice())),
        ObjectKind::Timer { style, .. } => Some((style, &[])),
        // A button without its own style picks its label colour by itself.
        ObjectKind::Button { style: Some(s), .. } => Some((s, &[])),
        ObjectKind::Shape { text: None, .. }
        | ObjectKind::Button { style: None, .. }
        | ObjectKind::Table { .. }
        | ObjectKind::Image { .. }
        | ObjectKind::Audio { .. }
        | ObjectKind::Video { .. }
        | ObjectKind::Web { .. }
        | ObjectKind::TextEntry { .. }
        | ObjectKind::Slider { .. }
        | ObjectKind::Dial { .. }
        | ObjectKind::Checkbox { .. }
        | ObjectKind::RadioGroup { .. }
        | ObjectKind::Marker { .. }
        | ObjectKind::ScrollPanel { .. }
        | ObjectKind::ProgressMeter { .. }
        | ObjectKind::Lottie { .. }
        | ObjectKind::Icon { .. }
        | ObjectKind::Spotlight { .. }
        | ObjectKind::Hotspot { .. }
        | ObjectKind::Chart { .. } => None,
    }
}

fn shown_text_mut(object: &mut Object) -> Option<(&mut TextStyle, &mut [TextRun])> {
    match &mut object.kind {
        ObjectKind::Text { style, runs, .. } => Some((style, runs.as_mut_slice())),
        ObjectKind::Shape { text: Some(t), .. } => Some((&mut t.style, t.runs.as_mut_slice())),
        ObjectKind::Path { path } => path
            .text
            .as_mut()
            .map(|t| (&mut t.style, t.runs.as_mut_slice())),
        ObjectKind::Timer { style, .. } => Some((style, &mut [])),
        ObjectKind::Button { style: Some(s), .. } => Some((s, &mut [])),
        ObjectKind::Shape { text: None, .. }
        | ObjectKind::Button { style: None, .. }
        | ObjectKind::Table { .. }
        | ObjectKind::Image { .. }
        | ObjectKind::Audio { .. }
        | ObjectKind::Video { .. }
        | ObjectKind::Web { .. }
        | ObjectKind::TextEntry { .. }
        | ObjectKind::Slider { .. }
        | ObjectKind::Dial { .. }
        | ObjectKind::Checkbox { .. }
        | ObjectKind::RadioGroup { .. }
        | ObjectKind::Marker { .. }
        | ObjectKind::ScrollPanel { .. }
        | ObjectKind::ProgressMeter { .. }
        | ObjectKind::Lottie { .. }
        | ObjectKind::Icon { .. }
        | ObjectKind::Spotlight { .. }
        | ObjectKind::Hotspot { .. }
        | ObjectKind::Chart { .. } => None,
    }
}

/// The fill the object draws its own text on, if it has one; `None` inside when
/// the fill is a gradient, picture or pattern.
fn own_fill(object: &Object) -> Option<Option<&Color>> {
    match &object.kind {
        ObjectKind::Text { fill, .. } => Some(fill.as_ref()),
        ObjectKind::Timer { .. } => Some(None),
        ObjectKind::Shape {
            fill, fill_style, ..
        }
        | ObjectKind::Button {
            fill, fill_style, ..
        } => fill_style.is_none().then_some(Some(fill)),
        ObjectKind::Path { path } => {
            if !path.closed {
                Some(None)
            } else if path.fill_style.is_some() {
                None
            } else {
                Some(path.fill.as_ref())
            }
        }
        _ => None,
    }
}

type SlideCtx<'a> = (&'a Course, &'a Slide, &'a [&'a Object]);

#[allow(clippy::too_many_arguments)]
fn fix_object(
    fix: &mut Fix<'_>,
    old_ctx: SlideCtx<'_>,
    new_ctx: SlideCtx<'_>,
    old: &Object,
    seen: &Object,
    new: &mut Object,
    under: &Backdrop,
    force_style: bool,
) {
    if !new.opacity.is_finite() || new.opacity < 1.0 {
        return;
    }
    let backdrop = |object: &Object, under: Option<Rgba>| {
        let fill = own_fill(object)?;
        on_fill(fill, under)
    };
    let (old_bg, bg) = (backdrop(old, under.old), backdrop(new, under.new));
    if let (Some(bg), Some((old_style, old_runs))) = (bg, shown_text(old))
        && let Some((style, runs)) = shown_text_mut(new)
    {
        fix.text((old_style, old_runs, old_bg), style, runs, bg, force_style);
    }
    fix_states(fix, old_ctx, new_ctx, old, seen, new, under, force_style);
}

fn fix_button_state(
    fix: &mut Fix<'_>,
    old_button: &Object,
    (label, new_style, base_new_fill): (&str, Option<&TextStyle>, Option<Option<&Color>>),
    before: &StateDef,
    state: &mut StateDef,
    under: &Backdrop,
    force_style: bool,
) {
    let ObjectKind::Button {
        style: old_style, ..
    } = &old_button.kind
    else {
        return;
    };
    if state.fill_style.is_some() {
        return;
    }
    let old_fill = match (&before.fill, own_fill(old_button)) {
        (Some(f), _) => Some(f),
        (None, Some(f)) => f,
        (None, None) => None,
    };
    let new_fill = match (&state.fill, base_new_fill) {
        (Some(f), _) => Some(f),
        (None, Some(f)) => f,
        (None, None) => return,
    };
    let Some(bg) = on_fill(new_fill, under.new) else {
        return;
    };
    let old_bg = on_fill(old_fill, under.old);
    let old_link = fix.old_theme.effective_slot(ThemeColorSlot::Link);
    let new_link = fix.theme.effective_slot(ThemeColorSlot::Link);
    match (old_style.as_ref(), new_style) {
        (Some(old_style), Some(new_style)) => {
            if let Some(runs) = state.runs.as_mut().filter(|r| !r.is_empty()) {
                let old_runs = before.runs.as_deref().unwrap_or(&[]);
                for (i, run) in runs.iter_mut().enumerate() {
                    let before_run = old_runs.get(i);
                    let Some(run_bg) = on_fill(run.highlight.as_ref(), Some(bg)) else {
                        continue;
                    };
                    let old_run_bg = on_fill(before_run.and_then(|r| r.highlight.as_ref()), old_bg);
                    if let Some(color) = run.color.as_mut() {
                        let was = before_run
                            .and_then(|r| r.color.as_ref())
                            .unwrap_or(&old_style.color);
                        fix.color(color, (was, old_run_bg), run_bg, false);
                    } else if run.link.is_some() {
                        let was_link = before_run
                            .and_then(|r| r.color.as_ref())
                            .unwrap_or(&old_link);
                        let changed = force_style
                            || parse_color(was_link) != parse_color(&new_link)
                            || old_run_bg != Some(run_bg);
                        if changed
                            && let Some(chosen) =
                                fix.link_fallback(&new_style.color, &new_link, run_bg)
                        {
                            run.color = Some(chosen);
                            fix.count = fix.count.saturating_add(1);
                        }
                    } else if let Some(best) = fix.pick(
                        (&old_style.color, old_run_bg),
                        (&new_style.color, run_bg),
                        force_style,
                    ) {
                        run.color = Some(best);
                        fix.count = fix.count.saturating_add(1);
                    }
                }
            } else if let Some(best) = fix.pick(
                (&old_style.color, old_bg),
                (&new_style.color, bg),
                force_style,
            ) {
                // The renderer ignores `state.text_style` on buttons; `state.runs` applies.
                let text = state.text.as_deref().unwrap_or(label).to_owned();
                state.runs = Some(vec![TextRun {
                    text,
                    bold: None,
                    weight: None,
                    italic: None,
                    underline: None,
                    strikethrough: None,
                    baseline: None,
                    letter_spacing: None,
                    size: None,
                    color: Some(best),
                    link: None,
                    font: None,
                    highlight: None,
                    shadow: None,
                    caps: None,
                    underline_style: None,
                    underline_color: None,
                }]);
                fix.count = fix.count.saturating_add(1);
            }
        }
        (None, None) => {
            if let Some(runs) = state.runs.as_mut() {
                let old_runs = before.runs.as_deref().unwrap_or(&[]);
                for (i, run) in runs.iter_mut().enumerate() {
                    let before_run = old_runs.get(i);
                    let Some(run_bg) = on_fill(run.highlight.as_ref(), Some(bg)) else {
                        continue;
                    };
                    let old_run_bg = on_fill(before_run.and_then(|r| r.highlight.as_ref()), old_bg);
                    if let Some(color) = run.color.as_mut() {
                        if let Some(was) = before_run.and_then(|r| r.color.as_ref()) {
                            fix.color(color, (was, old_run_bg), run_bg, false);
                        }
                    } else if run.link.is_some() {
                        let was_link = before_run
                            .and_then(|r| r.color.as_ref())
                            .unwrap_or(&old_link);
                        let changed = force_style
                            || parse_color(was_link) != parse_color(&new_link)
                            || old_run_bg != Some(run_bg);
                        if changed
                            && let Some(chosen) =
                                fix.link_fallback(&fix.theme.text, &new_link, run_bg)
                        {
                            run.color = Some(chosen);
                            fix.count = fix.count.saturating_add(1);
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

/// Solid backdrop directly beneath `extra_rect` in slide coordinates: earlier `extras` in
/// the state, then `parent` in `state`, then `ctx` beneath `parent`.
fn extra_under(
    ctx: SlideCtx<'_>,
    parent: &Object,
    state: &StateDef,
    extras_before: &[StateExtra],
    parent_rect: Rect,
    extra_rect: Rect,
) -> Option<Rgba> {
    let target = Frame::from_rect(&extra_rect)?;
    let extra_abs = |e: &StateExtra| {
        Frame::from_rect(&Rect {
            x: parent_rect.x + e.frame.x,
            y: parent_rect.y + e.frame.y,
            w: e.frame.w,
            h: e.frame.h,
        })
    };
    let mut translucent: Vec<Rgba> = Vec::new();
    for prev in extras_before.iter().rev() {
        if !prev.opacity.is_finite() || prev.opacity <= 0.0 {
            continue;
        }
        let Some(candidate) = extra_abs(prev) else {
            continue;
        };
        if !candidate.overlaps(target) {
            continue;
        }
        match &prev.kind {
            StateExtraKind::Shape {
                fill,
                fill_style: None,
                ..
            } => {
                let Some(color) = parse_color(fill) else {
                    continue;
                };
                if color.a == 0 {
                    continue;
                }
                if prev.opacity < 1.0 || !candidate.contains(target) {
                    return None;
                }
                if color.a == 255 {
                    let mut bg = color;
                    for layer in translucent.into_iter().rev() {
                        bg = layer.over(bg);
                    }
                    return Some(bg);
                }
                translucent.push(color);
            }
            StateExtraKind::Text { .. } => {}
            _ => return None,
        }
    }
    let parent_frame = Frame::from_rect(&parent_rect)?;
    let mut bg = if !parent_frame.overlaps(target) {
        behind(ctx.0, ctx.1, target, ctx.2)?
    } else {
        match &parent.kind {
            ObjectKind::Text { fill: None, .. }
            | ObjectKind::Timer { .. }
            | ObjectKind::Spotlight { .. } => behind(ctx.0, ctx.1, target, ctx.2)?,
            ObjectKind::Shape { .. }
            | ObjectKind::Button { .. }
            | ObjectKind::Text { fill: Some(_), .. } => {
                if state.fill_style.is_some() || !parent_frame.contains(target) {
                    return None;
                }
                let fill = match (&state.fill, own_fill(parent)) {
                    (Some(f), _) => Some(f),
                    (None, Some(f)) => f,
                    (None, None) => return None,
                };
                match fill.and_then(parse_color) {
                    Some(f) if f.a == 255 => f,
                    Some(f) if f.a > 0 => f.over(behind(ctx.0, ctx.1, target, ctx.2)?),
                    _ => behind(ctx.0, ctx.1, target, ctx.2)?,
                }
            }
            _ => return None,
        }
    };
    for layer in translucent.into_iter().rev() {
        bg = layer.over(bg);
    }
    Some(bg)
}

struct StateSnapshot<'a> {
    ctx: SlideCtx<'a>,
    parent: &'a Object,
    state: &'a StateDef,
}

fn fix_state_extras(
    fix: &mut Fix<'_>,
    old: StateSnapshot<'_>,
    seen: StateSnapshot<'_>,
    state: &mut StateDef,
) {
    let old_parent_rect = old.state.frame.unwrap_or(old.parent.frame);
    let new_parent_rect = seen.state.frame.unwrap_or(seen.parent.frame);
    for (idx, (old_extra, extra)) in old
        .state
        .extras
        .iter()
        .zip(state.extras.iter_mut())
        .enumerate()
    {
        if !extra.opacity.is_finite() || extra.opacity < 1.0 {
            continue;
        }
        let old_rect = Rect {
            x: old_parent_rect.x + old_extra.frame.x,
            y: old_parent_rect.y + old_extra.frame.y,
            w: old_extra.frame.w,
            h: old_extra.frame.h,
        };
        let new_rect = Rect {
            x: new_parent_rect.x + extra.frame.x,
            y: new_parent_rect.y + extra.frame.y,
            w: extra.frame.w,
            h: extra.frame.h,
        };
        let old_prev = old.state.extras.get(..idx).unwrap_or(&[]);
        let new_prev = seen.state.extras.get(..idx).unwrap_or(&[]);
        let backdrop = |fill: Option<&Color>, is_old: bool| {
            if let Some(f) = fill.and_then(parse_color)
                && f.a == 255
            {
                return Some(f);
            }
            let under = if is_old {
                extra_under(
                    old.ctx,
                    old.parent,
                    old.state,
                    old_prev,
                    old_parent_rect,
                    old_rect,
                )
            } else {
                extra_under(
                    seen.ctx,
                    seen.parent,
                    seen.state,
                    new_prev,
                    new_parent_rect,
                    new_rect,
                )
            };
            on_fill(fill, under)
        };
        match (&old_extra.kind, &mut extra.kind) {
            (
                StateExtraKind::Shape {
                    fill: old_fill,
                    fill_style: None,
                    text: Some(old_t),
                    ..
                },
                StateExtraKind::Shape {
                    fill,
                    fill_style: None,
                    text: Some(t),
                    ..
                },
            ) => {
                if let Some(bg) = backdrop(Some(fill), false) {
                    let old_bg = backdrop(Some(old_fill), true);
                    fix.text(
                        (&old_t.style, &old_t.runs, old_bg),
                        &mut t.style,
                        &mut t.runs,
                        bg,
                        false,
                    );
                }
            }
            (
                StateExtraKind::Text {
                    style: old_style,
                    runs: old_runs,
                    ..
                },
                StateExtraKind::Text { style, runs, .. },
            ) => {
                if let Some(bg) = backdrop(None, false) {
                    let old_bg = backdrop(None, true);
                    fix.text((old_style, old_runs, old_bg), style, runs, bg, false);
                }
            }
            (StateExtraKind::Path { path: old_path }, StateExtraKind::Path { path }) => {
                if let (Some(old_t), Some(t)) = (old_path.text.as_ref(), path.text.as_mut()) {
                    let (old_fill, new_fill) = if path.closed {
                        if old_path.fill_style.is_some() || path.fill_style.is_some() {
                            continue;
                        }
                        (old_path.fill.as_ref(), path.fill.as_ref())
                    } else {
                        (None, None)
                    };
                    if let Some(bg) = backdrop(new_fill, false) {
                        let old_bg = backdrop(old_fill, true);
                        fix.text(
                            (&old_t.style, &old_t.runs, old_bg),
                            &mut t.style,
                            &mut t.runs,
                            bg,
                            false,
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

/// The state's own fill, style and runs laid over the base ones.
#[allow(clippy::too_many_arguments)]
fn fix_states(
    fix: &mut Fix<'_>,
    old_ctx: SlideCtx<'_>,
    new_ctx: SlideCtx<'_>,
    old: &Object,
    seen: &Object,
    new: &mut Object,
    under: &Backdrop,
    force_style: bool,
) {
    let base_text = shown_text(old).zip(shown_text(new).map(|(s, r)| (s.clone(), r.to_vec())));
    let base_old_fill = own_fill(old);
    let base_new_fill = own_fill(new).map(|f| f.cloned());
    let button_info = match &new.kind {
        ObjectKind::Button { label, style, .. } => Some((label.clone(), style.clone())),
        _ => None,
    };
    let is_timer = matches!(new.kind, ObjectKind::Timer { .. });
    let open_path = matches!(&new.kind, ObjectKind::Path { path } if !path.closed);
    for ((before, seen_state), state) in old
        .states
        .iter()
        .zip(&seen.states)
        .zip(new.states.iter_mut())
    {
        // Disabled text needs no contrast, and hidden text is not read.
        if matches!(state.name.as_str(), "disabled" | "hidden")
            || state.opacity.is_some_and(|o| !o.is_finite() || o < 1.0)
        {
            continue;
        }
        let state_under = if before.frame.is_some() || seen_state.frame.is_some() {
            Backdrop {
                old: before
                    .frame
                    .and_then(|r| Frame::from_rect(&r))
                    .map_or(under.old, |f| behind(old_ctx.0, old_ctx.1, f, old_ctx.2)),
                new: seen_state
                    .frame
                    .and_then(|r| Frame::from_rect(&r))
                    .map_or(under.new, |f| behind(new_ctx.0, new_ctx.1, f, new_ctx.2)),
            }
        } else {
            Backdrop {
                old: under.old,
                new: under.new,
            }
        };
        if let Some((label, style)) = button_info.as_ref() {
            let fill = base_new_fill.as_ref().map(|f| f.as_ref());
            fix_button_state(
                fix,
                old,
                (label, style.as_ref(), fill),
                before,
                state,
                &state_under,
                force_style,
            );
        } else if is_timer {
            if let (Some((old_base_style, _)), Some(bg)) = (shown_text(old), state_under.new) {
                if let Some(ts) = state.text_style.as_mut() {
                    let old_color = before
                        .text_style
                        .as_ref()
                        .map_or(&old_base_style.color, |s| &s.color);
                    fix.color(&mut ts.color, (old_color, state_under.old), bg, force_style);
                } else if let Some(fill) = state.fill.as_mut() {
                    let old_color = before.fill.as_ref().unwrap_or(&old_base_style.color);
                    fix.color(fill, (old_color, state_under.old), bg, force_style);
                }
            }
        } else if let Some(((old_base_style, old_base_runs), (base_style, base_runs))) =
            base_text.as_ref()
            && (open_path || state.fill_style.is_none())
        {
            let bg_pair = if open_path {
                state_under.new.map(|bg| (state_under.old, bg))
            } else {
                let old_fill = match (&before.fill, base_old_fill) {
                    (Some(f), _) => Some(f),
                    (None, Some(f)) => f,
                    (None, None) => None,
                };
                let new_fill = match (&state.fill, &base_new_fill) {
                    (Some(f), _) => Some(f),
                    (None, Some(f)) => f.as_ref(),
                    (None, None) => None,
                };
                let has_new_fill = state.fill.is_some() || base_new_fill.is_some();
                if has_new_fill {
                    on_fill(new_fill, state_under.new).map(|bg| {
                        let old_bg = if before.fill.is_some() || base_old_fill.is_some() {
                            on_fill(old_fill, state_under.old)
                        } else {
                            None
                        };
                        (old_bg, bg)
                    })
                } else {
                    None
                }
            };
            if let Some((old_bg, bg)) = bg_pair {
                let old_style = before.text_style.as_ref().unwrap_or(old_base_style);
                let old_runs = before.runs.as_deref().unwrap_or(old_base_runs);
                let mut style = state
                    .text_style
                    .clone()
                    .unwrap_or_else(|| base_style.clone());
                let mut runs = state.runs.clone().unwrap_or_else(|| {
                    if state.text.is_some() {
                        Vec::new()
                    } else {
                        base_runs.clone()
                    }
                });
                let (style_was, runs_were) = (style.clone(), runs.clone());
                fix.text(
                    (old_style, old_runs, old_bg),
                    &mut style,
                    &mut runs,
                    bg,
                    false,
                );
                if style != style_was {
                    state.text_style = Some(style);
                }
                if runs != runs_were {
                    state.runs = Some(runs);
                }
            }
        }
        if !state.extras.is_empty() {
            fix_state_extras(
                fix,
                StateSnapshot {
                    ctx: old_ctx,
                    parent: old,
                    state: before,
                },
                StateSnapshot {
                    ctx: new_ctx,
                    parent: seen,
                    state: seen_state,
                },
                state,
            );
        }
    }
}

fn fix_table(
    fix: &mut Fix<'_>,
    old: &Object,
    new: &mut Object,
    under: &Backdrop,
    texts: (&Color, &Color),
) {
    let ObjectKind::Table {
        rows: old_rows,
        style: old_table_style,
        ..
    } = &old.kind
    else {
        return;
    };
    let ObjectKind::Table {
        columns,
        rows,
        header_row,
        total_row,
        first_column,
        last_column,
        banded_rows,
        banded_columns,
        style: table_style,
        ..
    } = &mut new.kind
    else {
        return;
    };
    let options = TableStyleOptions {
        header_row: *header_row,
        total_row: *total_row,
        first_column: *first_column,
        last_column: *last_column,
        banded_rows: *banded_rows,
        banded_columns: *banded_columns,
    };
    let row_count = rows.len();
    let column_count = columns.len();
    for (r, (old_row, row)) in old_rows.iter().zip(rows.iter_mut()).enumerate() {
        let cells = column_count.max(row.cells.len());
        for (c, (before, cell)) in old_row.cells.iter().zip(row.cells.iter_mut()).enumerate() {
            let place = CellPlace::at(r, c, row_count, cells, options);
            let look = table_style.as_ref().map(|s| cell_look(s, place, texts.1));
            let old_look = old_table_style
                .as_ref()
                .map(|s| cell_look(s, place, texts.0));
            let fill = cell
                .fill
                .as_ref()
                .or(look.as_ref().and_then(|l| l.fill.as_ref()));
            let old_fill = before
                .fill
                .as_ref()
                .or(old_look.as_ref().and_then(|l| l.fill.as_ref()));
            let Some(bg) = on_fill(fill, under.new) else {
                continue;
            };
            let old_bg = on_fill(old_fill, under.old);
            // A style that names the text colour draws it instead of the cell's style
            // colour, but explicit per-run colours still override it.
            if let Some(style_text) = look.as_ref().and_then(|l| l.text.as_ref()) {
                let old_link = fix.old_theme.effective_slot(ThemeColorSlot::Link);
                let new_link = fix.theme.effective_slot(ThemeColorSlot::Link);
                for (i, run) in cell.runs.iter_mut().enumerate() {
                    let old_run = before.runs.get(i);
                    let Some(run_bg) = on_fill(run.highlight.as_ref(), Some(bg)) else {
                        continue;
                    };
                    let old_run_bg = on_fill(old_run.and_then(|r| r.highlight.as_ref()), old_bg);
                    if let Some(color) = run.color.as_mut() {
                        if let Some(was) = old_run.and_then(|r| r.color.as_ref()) {
                            fix.color(color, (was, old_run_bg), run_bg, false);
                        }
                    } else if run.link.is_some() {
                        let was_link = old_run.and_then(|r| r.color.as_ref()).unwrap_or(&old_link);
                        let changed = parse_color(was_link) != parse_color(&new_link)
                            || old_run_bg != Some(run_bg);
                        if changed
                            && let Some(chosen) = fix.link_fallback(style_text, &new_link, run_bg)
                        {
                            run.color = Some(chosen);
                            fix.count = fix.count.saturating_add(1);
                        }
                    }
                }
            } else {
                fix.text(
                    (&before.style, &before.runs, old_bg),
                    &mut cell.style,
                    &mut cell.runs,
                    bg,
                    false,
                );
            }
        }
    }
}

fn fix_chart(
    fix: &mut Fix<'_>,
    old: &Object,
    new: &mut Object,
    under: &Backdrop,
    texts: (&Color, &Color),
    force: bool,
) {
    let ObjectKind::Chart {
        text_color: old_tc,
        background: old_bg_fill,
        ..
    } = &old.kind
    else {
        return;
    };
    let ObjectKind::Chart {
        text_color,
        background,
        ..
    } = &mut new.kind
    else {
        return;
    };
    let Some(bg) = on_fill(background.as_ref(), under.new) else {
        return;
    };
    let old_bg = on_fill(old_bg_fill.as_ref(), under.old);
    let old_color = old_tc.as_ref().unwrap_or(texts.0);
    if let Some(tc) = text_color.as_mut() {
        fix.color(tc, (old_color, old_bg), bg, force);
    } else if let Some(best) = fix.pick((old_color, old_bg), (texts.1, bg), force) {
        *text_color = Some(best);
        fix.count = fix.count.saturating_add(1);
    }
}

/// Fix one object, with `below` naming what lies under it on each course.
#[allow(clippy::too_many_arguments)]
fn fix_one(
    fix: &mut Fix<'_>,
    old_ctx: SlideCtx<'_>,
    new_ctx: SlideCtx<'_>,
    before: &Object,
    seen: &Object,
    after: &mut Object,
    force_style: bool,
) {
    let kind = contrast_text_kind(&after.kind);
    let has_state_extras = after.states.iter().any(|s| !s.extras.is_empty());
    if kind == ContrastTextKind::None && !has_state_extras {
        return;
    }
    let Some(new_frame) = Frame::from_rect(&seen.frame) else {
        return;
    };
    let old_under =
        Frame::from_rect(&before.frame).and_then(|f| behind(old_ctx.0, old_ctx.1, f, old_ctx.2));
    let under = Backdrop {
        old: old_under,
        new: behind(new_ctx.0, new_ctx.1, new_frame, new_ctx.2),
    };
    match kind {
        ContrastTextKind::Table => {
            let texts = (&old_ctx.0.theme.text, &new_ctx.0.theme.text);
            fix_table(fix, before, after, &under, texts);
        }
        ContrastTextKind::Chart => {
            let texts = (&old_ctx.0.theme.text, &new_ctx.0.theme.text);
            fix_chart(fix, before, after, &under, texts, force_style);
        }
        ContrastTextKind::Styled | ContrastTextKind::None => {
            fix_object(
                fix,
                old_ctx,
                new_ctx,
                before,
                seen,
                after,
                &under,
                force_style,
            );
        }
    }
}

fn masters_below<'a>(course: &'a Course, slide: &Slide) -> Vec<&'a Object> {
    course
        .slide_masters(slide)
        .into_iter()
        .flat_map(|m| m.objects.iter().filter(|o| !o.is_placeholder()))
        .collect()
}

fn layer_under<'a>(masters: &[&'a Object], base: &'a [Object], layer: &Layer) -> Vec<&'a Object> {
    let mut stack = masters.to_vec();
    if !layer.hide_base_objects {
        stack.extend(base.iter().filter(|o| !layer.hides_base_object(&o.id)));
    }
    stack
}

/// Fix text that `old` to `new` made hard to read; how many colours changed.
pub(super) fn fix(old: &Course, new: &mut Course) -> usize {
    let theme = new.theme.clone();
    let mut fix = Fix {
        old_theme: &old.theme,
        theme: &theme,
        theme_colors_only: false,
        count: 0,
    };
    // Backdrops are measured on the mapped course as it stands before any text
    // changes; the fixes only touch text colours.
    let mapped = new.clone();
    let mapped_slides = mapped
        .scenes
        .iter()
        .flat_map(|s| &s.slides)
        .chain(mapped.banks.iter().flat_map(|b| &b.slides))
        .chain(&mapped.masters)
        .chain(&mapped.templates)
        .chain(mapped.feedback_layouts.as_ref())
        .chain(&mapped.components);
    for ((old_slide, slide), mapped_slide) in pairs(old, new).zip(mapped_slides) {
        // What lies under an object: the masters, then for a layer object the
        // base objects not hidden by the layer, then the objects before it in its own list.
        let old_masters = masters_below(old, old_slide);
        let new_masters = masters_below(&mapped, mapped_slide);
        let mut old_under = old_masters.clone();
        let mut new_under = new_masters.clone();
        for ((before, seen), after) in old_slide
            .objects
            .iter()
            .zip(&mapped_slide.objects)
            .zip(slide.objects.iter_mut())
        {
            fix_one(
                &mut fix,
                (old, old_slide, &old_under),
                (&mapped, mapped_slide, &new_under),
                before,
                seen,
                after,
                false,
            );
            old_under.push(before);
            new_under.push(seen);
        }
        for ((old_layer, mapped_layer), layer) in old_slide
            .layers
            .iter()
            .zip(&mapped_slide.layers)
            .zip(slide.layers.iter_mut())
        {
            let mut old_stack = layer_under(&old_masters, &old_slide.objects, old_layer);
            let mut new_stack = layer_under(&new_masters, &mapped_slide.objects, mapped_layer);
            for ((before, seen), after) in old_layer
                .objects
                .iter()
                .zip(&mapped_layer.objects)
                .zip(layer.objects.iter_mut())
            {
                fix_one(
                    &mut fix,
                    (old, old_slide, &old_stack),
                    (&mapped, mapped_slide, &new_stack),
                    before,
                    seen,
                    after,
                    false,
                );
                old_stack.push(before);
                new_stack.push(seen);
            }
        }
        fix_question(
            &mut fix,
            (old, old_slide, &old_masters),
            (&mapped, mapped_slide, &new_masters),
            slide,
            false,
            false,
        );
    }
    fix.count
}

fn question_prompt_backdrop(course: &Course, slide: &Slide, masters: &[&Object]) -> Option<Rgba> {
    let q = slide.question.as_ref()?;
    if q.prompt_object.is_some() {
        return None;
    }
    let q_layout = crate::question_layout::question_layout(
        slide,
        course.slide_size.w as f32,
        course.slide_size.h as f32,
        &[],
    );
    if let Some(frame) = q_layout
        .as_ref()
        .and_then(|ql| Frame::from_rect(&ql.prompt))
    {
        behind(course, slide, frame, masters)
    } else if course.slide_background_is_plain(slide) {
        parse_color(course.slide_background(slide)).map(|c| c.over(WHITE))
    } else {
        None
    }
}

fn question_answer_backdrops(
    course: &Course,
    slide: &Slide,
    masters: &[&Object],
) -> Option<Vec<Rgba>> {
    let q = slide.question.as_ref()?;
    const QUESTION_BOX: Rgba = Rgba {
        r: 0xF7,
        g: 0xF8,
        b: 0xFA,
        a: 255,
    };
    match q.kind {
        crate::QuestionKind::MultipleChoice
        | crate::QuestionKind::MultipleResponse
        | crate::QuestionKind::TrueFalse
        | crate::QuestionKind::Likert => {
            let q_layout = crate::question_layout::question_layout(
                slide,
                course.slide_size.w as f32,
                course.slide_size.h as f32,
                &[],
            );
            let mut bgs = Vec::new();
            if let Some(ql) = &q_layout {
                for slot in &ql.choices {
                    if slot.object.is_some() {
                        continue;
                    }
                    let frame = Frame::from_rect(&slot.rect)?;
                    bgs.push(behind(course, slide, frame, masters)?);
                }
            }
            if bgs.is_empty() {
                let fallback = q
                    .answers_frame
                    .as_ref()
                    .and_then(Frame::from_rect)
                    .map_or_else(
                        || {
                            if course.slide_background_is_plain(slide) {
                                parse_color(course.slide_background(slide)).map(|c| c.over(WHITE))
                            } else {
                                None
                            }
                        },
                        |frame| behind(course, slide, frame, masters),
                    )?;
                bgs.push(fallback);
            }
            Some(bgs)
        }
        crate::QuestionKind::Sequence
        | crate::QuestionKind::FillIn
        | crate::QuestionKind::Numeric
        | crate::QuestionKind::ShortAnswer
        | crate::QuestionKind::Essay
        | crate::QuestionKind::WordBank => Some(vec![QUESTION_BOX]),
        crate::QuestionKind::Matching => Some(vec![QUESTION_BOX, WHITE]),
        crate::QuestionKind::DragDrop
        | crate::QuestionKind::Hotspot
        | crate::QuestionKind::Freeform => None,
    }
}

/// The question's own prompt and answer styles, drawn over their resolved solid backdrops.
fn fix_question(
    fix: &mut Fix<'_>,
    old_ctx: SlideCtx<'_>,
    new_ctx: SlideCtx<'_>,
    slide: &mut Slide,
    force_prompt: bool,
    force_answer: bool,
) {
    let Some(question) = slide.question.as_mut() else {
        return;
    };
    let before = old_ctx.1.question.as_ref();
    if let (Some(style), Some(bg)) = (
        question.prompt_style.as_mut(),
        question_prompt_backdrop(new_ctx.0, new_ctx.1, new_ctx.2),
    ) {
        let old_bg = question_prompt_backdrop(old_ctx.0, old_ctx.1, old_ctx.2);
        let was_color = before
            .and_then(|q| q.prompt_style.as_ref())
            .map_or(&fix.old_theme.text, |s| &s.color);
        fix.color(&mut style.color, (was_color, old_bg), bg, force_prompt);
    }
    if let (Some(style), Some(bgs)) = (
        question.answer_style.as_mut(),
        question_answer_backdrops(new_ctx.0, new_ctx.1, new_ctx.2),
    ) {
        let old_bgs = question_answer_backdrops(old_ctx.0, old_ctx.1, old_ctx.2);
        let was_color = before
            .and_then(|q| q.answer_style.as_ref())
            .map_or(&fix.old_theme.text, |s| &s.color);
        let color_changed = parse_color(was_color) != parse_color(&style.color);
        let bg_changed = old_bgs.as_deref() != Some(bgs.as_slice());
        let eligible = force_answer
            || color_changed
            || (bg_changed
                && ((!fix.theme_colors_only && old_bgs.is_some())
                    || is_theme_color(fix.theme, &style.color)));
        if eligible && let Some(best) = best_theme_ink_multi(fix.theme, &style.color, &bgs) {
            style.color = best;
            fix.count = fix.count.saturating_add(1);
        }
    }
}

/// Tiny shell holding only `theme`, `slide_size`, and one slide's 0..=2 masters so
/// backdrop measurement runs without cloning the rest of the course.
fn slide_shell(course: &Course, slide: &Slide) -> Course {
    Course {
        schema_version: SCHEMA_VERSION,
        build_id: None,
        id: String::new(),
        title: String::new(),
        slide_size: course.slide_size,
        theme: course.theme.clone(),
        variables: Vec::new(),
        scenes: Vec::new(),
        masters: course.slide_masters(slide).into_iter().cloned().collect(),
        templates: Vec::new(),
        feedback_layouts: None,
        components: Vec::new(),
        banks: Vec::new(),
        start_slide: None,
        quiz: None,
        tracking: Default::default(),
        player: PlayerSettings::default(),
        language: None,
        strings: BTreeMap::new(),
        fonts: Vec::new(),
        background_audio: None,
        text_styles: Vec::new(),
        resources: Vec::new(),
        glossary: Vec::new(),
        quizzes: Vec::new(),
        question_defaults: crate::QuestionDefaults::default(),
        editor: Default::default(),
        comments: Vec::new(),
        menu: None,
        languages: Vec::new(),
        shown: None,
        accepted_checks: Vec::new(),
    }
}

#[derive(Debug)]
struct BeforeSlide {
    course: Course,
    slide: Slide,
}

/// Snapshot of one slide and its masters before `slide.set_design` or a pack layout update.
#[derive(Debug, Default)]
pub struct DesignContrastSnapshot {
    before: Option<BeforeSlide>,
}

/// Capture the state of `slide_id` before changing its design or layout.
#[must_use]
pub fn design_contrast_snapshot(course: &Course, slide_id: &str) -> DesignContrastSnapshot {
    let Some(slide) = course.play_slide(slide_id) else {
        return DesignContrastSnapshot::default();
    };
    DesignContrastSnapshot {
        before: Some(BeforeSlide {
            course: slide_shell(course, slide),
            slide: slide.clone(),
        }),
    }
}

/// After `slide.set_design` or a pack layout change, keep every object with coloured text
/// (using the same object-kind list and state/table/link/question rules as `theme.apply`)
/// readable against its new solid backdrop by choosing between `theme.text` and
/// `theme.background`.
pub fn fix_design_contrast(
    course: &mut Course,
    slide_id: &str,
    placed: &BTreeSet<String>,
    snapshot: &DesignContrastSnapshot,
) -> usize {
    let Some(before) = snapshot.before.as_ref() else {
        return 0;
    };
    let (seen_course, seen_slide, prompt_copied, answer_copied) = {
        let Some(slide) = course.play_slide(slide_id) else {
            return 0;
        };
        let prompt_copied = slide
            .question
            .as_ref()
            .is_some_and(|q| q.prompt_object.is_none())
            && course
                .slide_title_placeholder(slide)
                .is_some_and(|p| !slide.place_is_filled(&p.id));
        let answer_copied = course
            .slide_body_placeholder(slide)
            .is_some_and(|p| !slide.place_is_filled(&p.id));
        (
            slide_shell(course, slide),
            slide.clone(),
            prompt_copied,
            answer_copied,
        )
    };
    let theme = course.theme.clone();
    let Some(slide) = course.play_slide_mut(slide_id) else {
        return 0;
    };
    let mut fix = Fix {
        old_theme: &before.course.theme,
        theme: &theme,
        theme_colors_only: true,
        count: 0,
    };
    let old_masters = masters_below(&before.course, &before.slide);
    let new_masters = masters_below(&seen_course, &seen_slide);

    let mut new_under = new_masters.clone();
    for (seen, after) in seen_slide.objects.iter().zip(slide.objects.iter_mut()) {
        let force = placed.contains(&after.id);
        let old_pos = before.slide.objects.iter().position(|o| o.id == after.id);
        let mut old_under = old_masters.clone();
        let before_obj = match old_pos {
            Some(idx) => {
                if let Some(prev) = before.slide.objects.get(..idx) {
                    old_under.extend(prev.iter());
                }
                before.slide.objects.get(idx).unwrap_or(seen)
            }
            None => seen,
        };
        fix_one(
            &mut fix,
            (&before.course, &before.slide, &old_under),
            (&seen_course, &seen_slide, &new_under),
            before_obj,
            seen,
            after,
            force,
        );
        new_under.push(seen);
    }

    for (mapped_layer, layer) in seen_slide.layers.iter().zip(slide.layers.iter_mut()) {
        let old_layer = before.slide.layers.iter().find(|l| l.id == layer.id);
        let mut new_stack = layer_under(&new_masters, &seen_slide.objects, mapped_layer);
        for (seen, after) in mapped_layer.objects.iter().zip(layer.objects.iter_mut()) {
            let (old_stack, before_obj) = match old_layer {
                Some(ol) => {
                    let mut stack = layer_under(&old_masters, &before.slide.objects, ol);
                    let pos = ol.objects.iter().position(|o| o.id == after.id);
                    let obj = match pos {
                        Some(idx) => {
                            if let Some(prev) = ol.objects.get(..idx) {
                                stack.extend(prev.iter());
                            }
                            ol.objects.get(idx).unwrap_or(seen)
                        }
                        None => seen,
                    };
                    (stack, obj)
                }
                None => (old_masters.clone(), seen),
            };
            fix_one(
                &mut fix,
                (&before.course, &before.slide, &old_stack),
                (&seen_course, &seen_slide, &new_stack),
                before_obj,
                seen,
                after,
                false,
            );
            new_stack.push(seen);
        }
    }

    fix_question(
        &mut fix,
        (&before.course, &before.slide, &old_masters),
        (&seen_course, &seen_slide, &new_masters),
        slide,
        prompt_copied,
        answer_copied,
    );
    fix.count
}

#[cfg(test)]
mod contrast_coverage_tests {
    use super::*;
    use crate::{ShapeKind, ShapeText, WebSource};

    /// Fails if a new [`ObjectKind`] variant with text is added without being classified in
    /// [`contrast_text_kind`] (and checked by both `contrast::fix` and `fix_design_contrast`).
    #[test]
    fn m110_b2_every_object_kind_with_colored_text_is_in_contrast_list() {
        let style = TextStyle {
            color: Color("#111111".to_owned()),
            size: 20.0,
            ..TextStyle::default()
        };
        let shape_text = ShapeText {
            text: "Words".to_owned(),
            style: style.clone(),
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: crate::Autofit::None,
        };
        let path_kind: ObjectKind = serde_json::from_value(serde_json::json!({
            "type": "path",
            "points": [{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 }],
            "outline": { "color": "#111111", "width": 2.0 },
            "text": { "text": "Words", "style": { "color": "#111111", "size": 20.0 } }
        }))
        .expect("path");
        let timer_kind: ObjectKind = serde_json::from_value(serde_json::json!({
            "type": "timer",
            "duration_ms": 60000,
            "style": { "color": "#111111", "size": 20.0 }
        }))
        .expect("timer");
        let table_kind: ObjectKind = serde_json::from_value(serde_json::json!({
            "type": "table",
            "columns": [1.0],
            "rows": [{ "height": 1.0, "cells": [{ "text": "Cell", "style": { "color": "#111111", "size": 20.0 } }] }]
        }))
        .expect("table");
        let samples: Vec<(&str, ObjectKind, ContrastTextKind)> = vec![
            (
                "text",
                ObjectKind::Text {
                    text: "Hi".to_owned(),
                    style: style.clone(),
                    runs: Vec::new(),
                    paragraphs: Vec::new(),
                    autofit: crate::Autofit::None,
                    text_style: None,
                    outline: None,
                    fill: None,
                    point_text: false,
                },
                ContrastTextKind::Styled,
            ),
            (
                "shape",
                ObjectKind::Shape {
                    shape: ShapeKind::Rectangle,
                    fill: Color("#FFFFFF00".to_owned()),
                    fill_style: None,
                    outline: None,
                    text: Some(shape_text),
                    adjust: Vec::new(),
                    reflection: None,
                    soft_edge: None,
                    effect_3d: None,
                },
                ContrastTextKind::Styled,
            ),
            ("path", path_kind, ContrastTextKind::Styled),
            ("timer", timer_kind, ContrastTextKind::Styled),
            (
                "button",
                ObjectKind::Button {
                    label: "Go".to_owned(),
                    fill: Color("#FFFFFF00".to_owned()),
                    fill_style: None,
                    style: Some(style),
                    icon: None,
                    outline: None,
                    reflection: None,
                    soft_edge: None,
                    effect_3d: None,
                },
                ContrastTextKind::Styled,
            ),
            ("table", table_kind, ContrastTextKind::Table),
            (
                "chart",
                ObjectKind::Chart {
                    chart_kind: crate::ChartKind::Column,
                    title: Some("Sales".to_owned()),
                    categories: vec!["Q1".to_owned()],
                    series: vec![crate::ChartSeries {
                        name: "North".to_owned(),
                        values: vec![Some(10.0)],
                        color: Some(Color("#2F6FEB".to_owned())),
                        point_colors: Vec::new(),
                    }],
                    legend: crate::ChartLegendPosition::Bottom,
                    category_axis_title: None,
                    value_axis_title: None,
                    show_values: false,
                    slice_labels: None,
                    patterns: false,
                    number_format: crate::ChartNumberFormat::Auto,
                    prefix: None,
                    suffix: None,
                    min: None,
                    max: None,
                    font: None,
                    text_size: None,
                    bold: false,
                    italic: false,
                    text_color: Some(Color("#111111".to_owned())),
                    background: None,
                },
                ContrastTextKind::Chart,
            ),
            (
                "image",
                ObjectKind::Image {
                    src: "a.png".to_owned(),
                    alt: String::new(),
                    crop: None,
                    outline: None,
                    shape: None,
                    adjust: None,
                    reflection: None,
                    soft_edge: None,
                    effect_3d: None,
                    zoomable: false,
                    frame: None,
                    compression: None,
                },
                ContrastTextKind::None,
            ),
            (
                "audio",
                ObjectKind::Audio {
                    src: "a.mp3".to_owned(),
                    autoplay: false,
                    captions: None,
                    volume: 1.0,
                    trim: None,
                    cuts: Vec::new(),
                    splits: Vec::new(),
                    compression: None,
                    fade_in_ms: 0,
                    fade_out_ms: 0,
                    loop_playback: false,
                    rate: 1.0,
                    caption_tracks: Vec::new(),
                    narration: None,
                },
                ContrastTextKind::None,
            ),
            (
                "video",
                ObjectKind::Video {
                    src: "v.mp4".to_owned(),
                    autoplay: false,
                    captions: None,
                    volume: 1.0,
                    trim: None,
                    cuts: Vec::new(),
                    splits: Vec::new(),
                    cues: Vec::new(),
                    poster: None,
                    compression: None,
                    new_window: false,
                    fade_in_ms: 0,
                    fade_out_ms: 0,
                    controls: Default::default(),
                    rate: 1.0,
                    loop_playback: false,
                    caption_tracks: Vec::new(),
                },
                ContrastTextKind::None,
            ),
            (
                "web",
                ObjectKind::Web {
                    source: WebSource::Url {
                        url: "https://example.com".to_owned(),
                    },
                    trusted: false,
                    single_file: false,
                },
                ContrastTextKind::None,
            ),
            (
                "text_entry",
                ObjectKind::TextEntry {
                    variable: "v".to_owned(),
                    placeholder: String::new(),
                    multiline: false,
                    max_chars: 0,
                },
                ContrastTextKind::None,
            ),
            (
                "slider",
                ObjectKind::Slider {
                    variable: "v".to_owned(),
                    min: 0.0,
                    max: 100.0,
                    step: 1.0,
                    orientation: Default::default(),
                    handle_size: None,
                },
                ContrastTextKind::None,
            ),
            (
                "dial",
                ObjectKind::Dial {
                    variable: "v".to_owned(),
                    min: 0.0,
                    max: 100.0,
                    step: 1.0,
                    start_angle: 0.0,
                    end_angle: 360.0,
                },
                ContrastTextKind::None,
            ),
            (
                "checkbox",
                ObjectKind::Checkbox {
                    variable: "v".to_owned(),
                    label: "Check".to_owned(),
                },
                ContrastTextKind::None,
            ),
            (
                "radio_group",
                ObjectKind::RadioGroup {
                    variable: "v".to_owned(),
                    options: Vec::new(),
                },
                ContrastTextKind::None,
            ),
            (
                "marker",
                ObjectKind::Marker {
                    title: "M".to_owned(),
                    body: "B".to_owned(),
                    runs: Vec::new(),
                    paragraphs: Vec::new(),
                    icon: Default::default(),
                    color: None,
                    label_width: None,
                    label_side: None,
                },
                ContrastTextKind::None,
            ),
            (
                "scroll_panel",
                ObjectKind::ScrollPanel {
                    content_height: 400.0,
                    bar: Default::default(),
                },
                ContrastTextKind::None,
            ),
            (
                "progress_meter",
                ObjectKind::ProgressMeter {
                    variable: "v".to_owned(),
                    min: 0.0,
                    max: 100.0,
                    style: Default::default(),
                    show_value: false,
                },
                ContrastTextKind::None,
            ),
            (
                "lottie",
                ObjectKind::Lottie {
                    src: "a.json".to_owned(),
                    loop_playback: true,
                    autoplay: true,
                    speed: 1.0,
                },
                ContrastTextKind::None,
            ),
            (
                "icon",
                ObjectKind::Icon {
                    name: "star".to_owned(),
                    style: Default::default(),
                    path: "M0 0".to_owned(),
                    even_odd: false,
                    fill: Color("#111111".to_owned()),
                    outline: None,
                    background: None,
                },
                ContrastTextKind::None,
            ),
            (
                "spotlight",
                ObjectKind::Spotlight {
                    targets: Vec::new(),
                    hole: Default::default(),
                    shape: Some(ShapeKind::Rectangle),
                    adjust: Vec::new(),
                    veil: Color("#000000".to_owned()),
                    opacity: 0.5,
                    padding: 8.0,
                },
                ContrastTextKind::None,
            ),
            (
                "hotspot",
                ObjectKind::Hotspot {
                    shape: Default::default(),
                    points: Vec::new(),
                    label: String::new(),
                },
                ContrastTextKind::None,
            ),
        ];
        // Exhaustive check: every ObjectKind variant appears in `samples` and matches
        // `contrast_text_kind`; every Styled variant exposes its style via `shown_text`.
        let mut seen = BTreeSet::new();
        for (name, kind, expected) in samples {
            let tag = match &kind {
                ObjectKind::Text { .. } => "text",
                ObjectKind::Shape { .. } => "shape",
                ObjectKind::Path { .. } => "path",
                ObjectKind::Timer { .. } => "timer",
                ObjectKind::Button { .. } => "button",
                ObjectKind::Table { .. } => "table",
                ObjectKind::Chart { .. } => "chart",
                ObjectKind::Image { .. } => "image",
                ObjectKind::Audio { .. } => "audio",
                ObjectKind::Video { .. } => "video",
                ObjectKind::Web { .. } => "web",
                ObjectKind::TextEntry { .. } => "text_entry",
                ObjectKind::Slider { .. } => "slider",
                ObjectKind::Dial { .. } => "dial",
                ObjectKind::Checkbox { .. } => "checkbox",
                ObjectKind::RadioGroup { .. } => "radio_group",
                ObjectKind::Marker { .. } => "marker",
                ObjectKind::ScrollPanel { .. } => "scroll_panel",
                ObjectKind::ProgressMeter { .. } => "progress_meter",
                ObjectKind::Lottie { .. } => "lottie",
                ObjectKind::Icon { .. } => "icon",
                ObjectKind::Spotlight { .. } => "spotlight",
                ObjectKind::Hotspot { .. } => "hotspot",
            };
            assert_eq!(tag, name);
            assert!(seen.insert(tag));
            assert_eq!(
                contrast_text_kind(&kind),
                expected,
                "kind {name} classification mismatch"
            );
            let mut obj = Object {
                id: name.to_owned(),
                kind,
                frame: Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 200.0,
                    h: 60.0,
                },
                ..serde_json::from_value(serde_json::json!({
                    "id": name,
                    "kind": { "type": "text", "text": "" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 60.0 }
                }))
                .expect("object")
            };
            if expected == ContrastTextKind::Styled {
                assert!(
                    shown_text(&obj).is_some() && shown_text_mut(&mut obj).is_some(),
                    "styled kind {name} must expose style/runs in shown_text and shown_text_mut"
                );
            }
        }
        assert_eq!(seen.len(), 23);
    }
}
