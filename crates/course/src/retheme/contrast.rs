//! After the colours move: derived button states follow their new base, and
//! text that became hard to read takes the theme's text or background colour.
//! Old and new courses have the same shape, so they are walked side by side.

use super::with_alpha_of;
use crate::audit::{Background, Frame, composite_above, measure_background, opaque_cover};
use crate::table_style::{CellPlace, TableStyleOptions, cell_look};
use crate::{
    Color, Course, Object, ObjectKind, Rect, Rgba, Slide, StateDef, StateExtra, StateExtraKind,
    TextRun, TextStyle, Theme, contrast_ratio, default_button_states, default_selected_state,
    parse_color,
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
        .chain(old.feedback_layouts.as_ref());
    let news = new
        .scenes
        .iter_mut()
        .flat_map(|s| &mut s.slides)
        .chain(new.banks.iter_mut().flat_map(|b| &mut b.slides))
        .chain(new.masters.iter_mut())
        .chain(new.templates.iter_mut())
        .chain(new.feedback_layouts.as_mut());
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
            if course.slide_background_fill(slide).is_some() {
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

struct Fix<'a> {
    theme: &'a Theme,
    count: usize,
}

impl Fix<'_> {
    /// The colour `new` should be replaced with, when this command changed it
    /// or its backdrop and it is now hard to read.
    fn pick(&self, old: (&Color, Rgba), new: (&Color, Rgba)) -> Option<Color> {
        let (old_color, new_color) = (parse_color(old.0)?, parse_color(new.0)?);
        let (old_bg, bg) = (old.1, new.1);
        if old_color == new_color && old_bg == bg {
            return None;
        }
        let ratio = |c: Rgba| contrast_ratio(c.over(bg), bg);
        let current = ratio(new_color);
        if current >= MINIMUM {
            return None;
        }
        let text = with_alpha_of(&self.theme.text, new.0)?;
        let background = with_alpha_of(&self.theme.background, new.0)?;
        let score = |c: &Color| parse_color(c).map_or(0.0, ratio);
        let best = if score(&text) >= score(&background) {
            text
        } else {
            background
        };
        (score(&best) > current).then_some(best)
    }

    fn color(&mut self, color: &mut Color, old: (&Color, Rgba), bg: Rgba) {
        if let Some(best) = self.pick(old, (color, bg)) {
            *color = best;
            self.count = self.count.saturating_add(1);
        }
    }

    /// A text style and its runs on one backdrop. Runs with a link and no
    /// colour follow the theme's link colour and are left.
    fn text(
        &mut self,
        (old_style, old_runs, old_bg): (&TextStyle, &[TextRun], Rgba),
        style: &mut TextStyle,
        runs: &mut [TextRun],
        bg: Rgba,
    ) {
        if runs.is_empty() || runs.iter().any(|r| r.color.is_none() && r.link.is_none()) {
            self.color(&mut style.color, (&old_style.color, old_bg), bg);
        }
        for (before, run) in old_runs.iter().zip(runs) {
            if let (Some(was), Some(color)) = (&before.color, run.color.as_mut()) {
                self.color(color, (was, old_bg), bg);
            }
        }
    }
}

struct Backdrop {
    old: Option<Rgba>,
    new: Option<Rgba>,
}

fn shown_text(object: &Object) -> Option<(&TextStyle, &[TextRun])> {
    match &object.kind {
        ObjectKind::Text { style, runs, .. } => Some((style, runs)),
        ObjectKind::Shape { text: Some(t), .. } => Some((&t.style, &t.runs)),
        ObjectKind::Path { path } => path.text.as_ref().map(|t| (&t.style, t.runs.as_slice())),
        ObjectKind::Timer { style, .. } => Some((style, &[])),
        // A button without its own style picks its label colour by itself.
        ObjectKind::Button { style: Some(s), .. } => Some((s, &[])),
        _ => None,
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

fn fix_object(
    fix: &mut Fix<'_>,
    old_ctx: SlideCtx<'_>,
    new_ctx: SlideCtx<'_>,
    old: &Object,
    seen: &Object,
    new: &mut Object,
    under: &Backdrop,
) {
    if !new.opacity.is_finite() || new.opacity < 1.0 {
        return;
    }
    let backdrop = |object: &Object, under: Option<Rgba>| {
        let fill = own_fill(object)?;
        on_fill(fill, under)
    };
    let (old_bg, bg) = (backdrop(old, under.old), backdrop(new, under.new));
    if let (Some(old_bg), Some(bg), Some((old_style, old_runs))) = (old_bg, bg, shown_text(old)) {
        match &mut new.kind {
            ObjectKind::Text { style, runs, .. } => {
                fix.text((old_style, old_runs, old_bg), style, runs, bg);
            }
            ObjectKind::Shape { text: Some(t), .. } => {
                fix.text((old_style, old_runs, old_bg), &mut t.style, &mut t.runs, bg);
            }
            ObjectKind::Path { path } => {
                if let Some(t) = path.text.as_mut() {
                    fix.text((old_style, old_runs, old_bg), &mut t.style, &mut t.runs, bg);
                }
            }
            ObjectKind::Timer { style, .. } => {
                fix.text((old_style, old_runs, old_bg), style, &mut [], bg);
            }
            ObjectKind::Button { style: Some(s), .. } => {
                fix.text((old_style, old_runs, old_bg), s, &mut [], bg);
            }
            _ => {}
        }
    }
    fix_states(fix, old_ctx, new_ctx, old, seen, new, under);
}

fn fix_button_state(
    fix: &mut Fix<'_>,
    old_button: &Object,
    (label, new_style, base_new_fill): (&str, Option<&TextStyle>, Option<Option<&Color>>),
    before: &StateDef,
    state: &mut StateDef,
    under: &Backdrop,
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
        (None, None) => return,
    };
    let new_fill = match (&state.fill, base_new_fill) {
        (Some(f), _) => Some(f),
        (None, Some(f)) => f,
        (None, None) => return,
    };
    let (Some(old_bg), Some(bg)) = (on_fill(old_fill, under.old), on_fill(new_fill, under.new))
    else {
        return;
    };
    match (old_style.as_ref(), new_style) {
        (Some(old_style), Some(new_style)) => {
            if let Some(runs) = state.runs.as_mut().filter(|r| !r.is_empty()) {
                let old_runs = before.runs.as_deref().unwrap_or(&[]);
                for (i, run) in runs.iter_mut().enumerate() {
                    if let Some(color) = run.color.as_mut() {
                        if let Some(was) = old_runs.get(i).and_then(|r| r.color.as_ref()) {
                            fix.color(color, (was, old_bg), bg);
                        }
                    } else if run.link.is_none()
                        && let Some(best) =
                            fix.pick((&old_style.color, old_bg), (&new_style.color, bg))
                    {
                        run.color = Some(best);
                        fix.count = fix.count.saturating_add(1);
                    }
                }
            } else if let Some(best) = fix.pick((&old_style.color, old_bg), (&new_style.color, bg))
            {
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
            if let (Some(old_runs), Some(runs)) = (before.runs.as_deref(), state.runs.as_mut()) {
                for (old_run, run) in old_runs.iter().zip(runs.iter_mut()) {
                    if let (Some(was), Some(color)) = (&old_run.color, run.color.as_mut()) {
                        fix.color(color, (was, old_bg), bg);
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
                if let (Some(old_bg), Some(bg)) =
                    (backdrop(Some(old_fill), true), backdrop(Some(fill), false))
                {
                    fix.text(
                        (&old_t.style, &old_t.runs, old_bg),
                        &mut t.style,
                        &mut t.runs,
                        bg,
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
                if let (Some(old_bg), Some(bg)) = (backdrop(None, true), backdrop(None, false)) {
                    fix.text((old_style, old_runs, old_bg), style, runs, bg);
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
                    if let (Some(old_bg), Some(bg)) =
                        (backdrop(old_fill, true), backdrop(new_fill, false))
                    {
                        fix.text(
                            (&old_t.style, &old_t.runs, old_bg),
                            &mut t.style,
                            &mut t.runs,
                            bg,
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

/// The state's own fill, style and runs laid over the base ones.
fn fix_states(
    fix: &mut Fix<'_>,
    old_ctx: SlideCtx<'_>,
    new_ctx: SlideCtx<'_>,
    old: &Object,
    seen: &Object,
    new: &mut Object,
    under: &Backdrop,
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
        if let Some((label, style)) = button_info.as_ref() {
            let fill = base_new_fill.as_ref().map(|f| f.as_ref());
            fix_button_state(
                fix,
                old,
                (label, style.as_ref(), fill),
                before,
                state,
                under,
            );
        } else if is_timer {
            if let (Some((old_base_style, _)), Some(old_bg), Some(bg)) =
                (shown_text(old), under.old, under.new)
            {
                if let Some(ts) = state.text_style.as_mut() {
                    let old_color = before
                        .text_style
                        .as_ref()
                        .map_or(&old_base_style.color, |s| &s.color);
                    fix.color(&mut ts.color, (old_color, old_bg), bg);
                } else if let Some(fill) = state.fill.as_mut() {
                    let old_color = before.fill.as_ref().unwrap_or(&old_base_style.color);
                    fix.color(fill, (old_color, old_bg), bg);
                }
            }
        } else if let Some(((old_base_style, old_base_runs), (base_style, base_runs))) =
            base_text.as_ref()
            && (open_path || state.fill_style.is_none())
        {
            let bg_pair = if open_path {
                under.old.zip(under.new)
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
                let has_fill = before.fill.is_some() || base_old_fill.is_some();
                let has_new_fill = state.fill.is_some() || base_new_fill.is_some();
                if has_fill && has_new_fill {
                    on_fill(old_fill, under.old).zip(on_fill(new_fill, under.new))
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
                fix.text((old_style, old_runs, old_bg), &mut style, &mut runs, bg);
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
            let (Some(old_bg), Some(bg)) = (on_fill(old_fill, under.old), on_fill(fill, under.new))
            else {
                continue;
            };
            // A style that names the text colour draws it instead of the cell's style
            // colour, but explicit per-run colours still override it.
            if look.as_ref().is_some_and(|l| l.text.is_some()) {
                for (old_run, run) in before.runs.iter().zip(&mut cell.runs) {
                    if let (Some(was), Some(color)) = (&old_run.color, run.color.as_mut()) {
                        fix.color(color, (was, old_bg), bg);
                    }
                }
            } else {
                fix.text(
                    (&before.style, &before.runs, old_bg),
                    &mut cell.style,
                    &mut cell.runs,
                    bg,
                );
            }
        }
    }
}

/// Fix one object, with `below` naming what lies under it on each course.
fn fix_one(
    fix: &mut Fix<'_>,
    old_ctx: SlideCtx<'_>,
    new_ctx: SlideCtx<'_>,
    before: &Object,
    seen: &Object,
    after: &mut Object,
) {
    let is_table = matches!(before.kind, ObjectKind::Table { .. });
    let has_text = shown_text(before).is_some()
        || matches!(before.kind, ObjectKind::Button { .. })
        || before.states.iter().any(|s| !s.extras.is_empty());
    if !has_text && !is_table {
        return;
    }
    let Some(frame) = Frame::from_rect(&before.frame) else {
        return;
    };
    let under = Backdrop {
        old: behind(old_ctx.0, old_ctx.1, frame, old_ctx.2),
        new: behind(new_ctx.0, new_ctx.1, frame, new_ctx.2),
    };
    if is_table {
        let texts = (&old_ctx.0.theme.text, &new_ctx.0.theme.text);
        fix_table(fix, before, after, &under, texts);
    } else {
        fix_object(fix, old_ctx, new_ctx, before, seen, after, &under);
    }
}

fn masters_below<'a>(course: &'a Course, slide: &Slide) -> Vec<&'a Object> {
    course
        .slide_masters(slide)
        .into_iter()
        .flat_map(|m| m.objects.iter().filter(|o| !o.is_placeholder()))
        .collect()
}

/// Fix text that `old` to `new` made hard to read; how many colours changed.
pub(super) fn fix(old: &Course, new: &mut Course) -> usize {
    let theme = new.theme.clone();
    let mut fix = Fix {
        theme: &theme,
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
        .chain(mapped.feedback_layouts.as_ref());
    for ((old_slide, slide), mapped_slide) in pairs(old, new).zip(mapped_slides) {
        // What lies under an object: the masters, then for a layer object the
        // base objects, then the objects before it in its own list.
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
            let mut old_stack = old_under.clone();
            let mut new_stack = new_under.clone();
            if old_layer.hide_base_objects {
                old_stack.truncate(old_masters.len());
                new_stack.truncate(new_masters.len());
            }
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
                );
                old_stack.push(before);
                new_stack.push(seen);
            }
        }
        fix_question(&mut fix, old, &mapped, old_slide, mapped_slide, slide);
    }
    fix.count
}

/// The question's own prompt and answer styles, drawn on the slide background.
fn fix_question(
    fix: &mut Fix<'_>,
    old: &Course,
    mapped: &Course,
    old_slide: &Slide,
    mapped_slide: &Slide,
    slide: &mut Slide,
) {
    if old.slide_background_fill(old_slide).is_some()
        || mapped.slide_background_fill(mapped_slide).is_some()
    {
        return;
    }
    let background = |course: &Course, slide: &Slide| {
        parse_color(course.slide_background(slide)).map(|c| c.over(WHITE))
    };
    let (Some(old_bg), Some(bg), Some(before), Some(question)) = (
        background(old, old_slide),
        background(mapped, mapped_slide),
        old_slide.question.as_ref(),
        slide.question.as_mut(),
    ) else {
        return;
    };
    for (was, style) in [
        (&before.prompt_style, question.prompt_style.as_mut()),
        (&before.answer_style, question.answer_style.as_mut()),
    ] {
        if let (Some(was), Some(style)) = (was, style) {
            fix.color(&mut style.color, (&was.color, old_bg), bg);
        }
    }
}
