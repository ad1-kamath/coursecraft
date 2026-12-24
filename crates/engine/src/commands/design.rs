//! Changing a slide's design: `slide.set_design`, the `slide.design_fit` query, and keeping
//! pictures and videos undistorted when they move into a place.

use std::collections::{BTreeMap, BTreeSet};

use coursecraft_course::{
    Course, CropRect, Fit, Object, ObjectKind, PlaceholderKind, Rect, Size, TextRun,
    design_contrast_snapshot, design_fit, fix_design_contrast,
};
use serde_json::{Value as Json, json};

use super::slide::apply_layout_to_question;
use super::{bad, builtin_designs, keep_valid, opt, req, slide_mut};
use crate::{EngineError, Result, Session};

/// The crop of a picture, when the renderer honours it.
fn used_crop(object: &Object) -> Option<CropRect> {
    match &object.kind {
        ObjectKind::Image { crop, .. } => crop.filter(|c| c.is_valid() && !c.is_full()),
        _ => None,
    }
}

/// Whether a picture or video fills its frame, so the frame's proportions are what show.
/// Otherwise the renderer fits it inside the frame and centres it.
pub(super) fn fills_its_frame(object: &Object) -> bool {
    match &object.kind {
        ObjectKind::Image { shape, .. } => {
            object.stretch || shape.is_some() || used_crop(object).is_some()
        }
        ObjectKind::Video { .. } => object.stretch,
        _ => false,
    }
}

fn aspect(w: f32, h: f32) -> Option<f32> {
    let a = w / h;
    (a.is_finite() && a > 0.0).then_some(a)
}

/// The largest rectangle of proportions `ratio` (width over height) centred in `place`.
pub(super) fn fit_inside(place: Rect, ratio: f32) -> Rect {
    let Some(place_ratio) = aspect(place.w, place.h) else {
        return place;
    };
    if !ratio.is_finite() || ratio <= 0.0 {
        return place;
    }
    let (w, h) = if ratio > place_ratio {
        (place.w, (place.w / ratio).max(0.01))
    } else {
        ((place.h * ratio).max(0.01), place.h)
    };
    // Snap to the place's edges so that going back gives the same numbers.
    let (x, w) = if (place.w - w).abs() < 0.01 {
        (place.x, place.w)
    } else {
        (place.x + (place.w - w) * 0.5, w)
    };
    let (y, h) = if (place.h - h).abs() < 0.01 {
        (place.y, place.h)
    } else {
        (place.y + (place.h - h) * 0.5, h)
    };
    Rect { x, y, w, h }
}

/// The frame for a picture or video entering `place` without distortion.
fn fitted_frame(object: &Object, place: Rect) -> Rect {
    if !fills_its_frame(object) {
        return place;
    }
    aspect(object.frame.w, object.frame.h).map_or(place, |ratio| fit_inside(place, ratio))
}

/// A place that touches two or more slide edges.
fn is_full_bleed(frame: Rect, slide: Size) -> bool {
    let (w, h) = (slide.w as f32, slide.h as f32);
    let edges = [
        frame.x <= 0.5,
        frame.y <= 0.5,
        frame.x + frame.w >= w - 0.5,
        frame.y + frame.h >= h - 0.5,
    ];
    edges.into_iter().filter(|touching| *touching).count() >= 2
}

/// The part of `window` (whose visible proportions are `from`) with proportions `to`, cut
/// evenly from both sides.
fn cover_window(window: CropRect, from: f32, to: f32) -> Option<CropRect> {
    if ![from, to].iter().all(|v| v.is_finite() && *v > 0.0) {
        return None;
    }
    let mut out = window;
    if from > to {
        out.w = window.w * (to / from);
        out.x = window.x + (window.w - out.w) * 0.5;
    } else {
        out.h = window.h * (from / to);
        out.y = window.y + (window.h - out.h) * 0.5;
    }
    out.is_valid().then_some(out)
}

fn same_window(a: CropRect, b: CropRect) -> bool {
    [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h]
        .iter()
        .all(|d| d.abs() < 0.001)
}

fn set_crop(object: &mut Object, value: Option<CropRect>) {
    if let ObjectKind::Image { crop, .. } = &mut object.kind {
        *crop = value;
    }
}

/// Whether a picture carries a shape mask.
fn has_shape(object: &Object) -> bool {
    matches!(object.kind, ObjectKind::Image { shape: Some(_), .. })
}

/// Undo the crop that filled a full-bleed place: only when the object has no shape mask,
/// still sits exactly in that place and its crop is exactly the centred cover of the whole
/// picture.
fn uncrop_full_bleed(object: &mut Object, old_place: Rect, slide: Size, natural: Option<f32>) {
    if has_shape(object) || !is_full_bleed(old_place, slide) || object.frame != old_place {
        return;
    }
    let (Some(crop), Some(natural), Some(ratio)) =
        (used_crop(object), natural, aspect(old_place.w, old_place.h))
    else {
        return;
    };
    if cover_window(CropRect::FULL, natural, ratio).is_some_and(|ours| same_window(ours, crop)) {
        set_crop(object, None);
    }
}

/// Move a picture or video into `place`. Returns whether it is a picture in a full-bleed
/// place whose proportions are unknown, so it could only be fitted inside.
///
/// A picture that already carries an author crop or shape mask is never recropped or
/// reshaped; it is fitted inside `place` instead.
pub(super) fn place_media(
    object: &mut Object,
    place: Rect,
    slide: Size,
    natural: Option<f32>,
) -> bool {
    let is_picture = matches!(object.kind, ObjectKind::Image { .. });
    if !is_picture
        || !is_full_bleed(place, slide)
        || used_crop(object).is_some()
        || has_shape(object)
    {
        let frame = fitted_frame(object, place);
        object.set_frame_moving_states(frame);
        return false;
    }
    let visible = if fills_its_frame(object) {
        aspect(object.frame.w, object.frame.h)
    } else {
        natural
    };
    let (Some(visible), Some(wanted)) = (visible, aspect(place.w, place.h)) else {
        let frame = fitted_frame(object, place);
        object.set_frame_moving_states(frame);
        return true;
    };
    let window = used_crop(object).unwrap_or(CropRect::FULL);
    match cover_window(window, visible, wanted) {
        Some(crop) => {
            set_crop(object, (!crop.is_full()).then_some(crop));
            object.set_frame_moving_states(place);
            false
        }
        None => {
            let frame = fitted_frame(object, place);
            object.set_frame_moving_states(frame);
            true
        }
    }
}

/// Place a newly filled picture or video whose natural proportions are `natural`.
/// When the picture already carries a crop or shape mask, fit its visible proportions
/// inside `place` without touching its crop or shape.
pub(super) fn place_filled_media(object: &mut Object, place: Rect, slide: Size, natural: f32) {
    if matches!(object.kind, ObjectKind::Image { .. })
        && (used_crop(object).is_some() || has_shape(object))
    {
        let visible = match used_crop(object) {
            Some(c) => natural * (c.w / c.h),
            None => natural,
        };
        let frame = fit_inside(place, visible);
        object.set_frame_moving_states(frame);
        return;
    }
    place_media(object, place, slide, Some(natural));
}

/// Text formatting set on the whole text is the box's and gives way to the new place's;
/// set on part of the text it stays, a partial size scaled with the box size.
fn restyle_runs(runs: &mut [TextRun], old_size: f32, new_size: f32) {
    fn whole<T: PartialEq>(runs: &[TextRun], get: impl Fn(&TextRun) -> Option<T>) -> bool {
        let mut values = runs.iter().filter(|r| !r.text.is_empty()).map(get);
        match values.next() {
            Some(Some(first)) => values.all(|v| v.as_ref() == Some(&first)),
            _ => false,
        }
    }
    let font = whole(runs, |r| r.font.clone());
    let size = whole(runs, |r| r.size);
    let color = whole(runs, |r| r.color.clone());
    let weight = whole(runs, |r| r.weight);
    let scale = new_size / old_size;
    for run in runs {
        if font {
            run.font = None;
        }
        if size {
            run.size = None;
        } else if let Some(value) = run.size
            && scale.is_finite()
            && scale > 0.0
            && (scale - 1.0).abs() > f32::EPSILON
        {
            // Rounded so that changing back gives the same number.
            run.size = Some(
                ((value * scale * 1000.0).round() / 1000.0)
                    .clamp(1.0, coursecraft_course::MAX_TEXT_SIZE),
            );
        }
        if color {
            run.color = None;
        }
        if weight {
            run.weight = None;
        }
    }
}

/// Move one content object into place `place`, keeping its content.
fn place_object(object: &mut Object, place: &Object, slide: Size, natural: Option<f32>) -> bool {
    object.rotation = place.rotation;
    object.flip_h = place.flip_h;
    object.flip_v = place.flip_v;
    object.opacity = place.opacity;
    object.shadow.clone_from(&place.shadow);
    object.glow.clone_from(&place.glow);
    if matches!(
        object.kind,
        ObjectKind::Image { .. } | ObjectKind::Video { .. }
    ) {
        return place_media(object, place.frame, slide, natural);
    }
    object.set_frame_moving_states(place.frame);
    if let (
        ObjectKind::Text {
            style,
            runs,
            autofit,
            outline,
            fill,
            text_style,
            point_text,
            ..
        },
        ObjectKind::Text {
            style: m_style,
            autofit: m_autofit,
            outline: m_outline,
            fill: m_fill,
            text_style: m_text_style,
            point_text: m_point,
            ..
        },
    ) = (&mut object.kind, &place.kind)
    {
        restyle_runs(runs, style.size, m_style.size);
        style.clone_from(m_style);
        *autofit = *m_autofit;
        outline.clone_from(m_outline);
        fill.clone_from(m_fill);
        text_style.clone_from(m_text_style);
        *point_text = *m_point;
    }
    false
}

fn layout_param(cmd: &str, course: &Course, design: &str) -> Result<()> {
    if course.master(design).is_none() {
        return Err(EngineError::NotFound(format!(
            "design {design:?} does not exist"
        )));
    }
    if !course.is_layout(design) {
        return Err(bad(
            cmd,
            format!("{design:?} is not a layout; a design is a master with a parent"),
        ));
    }
    Ok(())
}

pub(super) fn natural_sizes(cmd: &str, p: &Json) -> Result<BTreeMap<String, f32>> {
    let sizes: Option<BTreeMap<String, [f32; 2]>> = opt(cmd, p, "sizes")?;
    sizes
        .unwrap_or_default()
        .into_iter()
        .map(|(src, [w, h])| {
            (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0)
                .then(|| aspect(w, h))
                .flatten()
                .map(|ratio| (src, ratio))
                .ok_or_else(|| bad(cmd, "`sizes` must be positive finite [width, height] pairs"))
        })
        .collect()
}

pub(super) struct Changed {
    stayed: Vec<String>,
    removed: Vec<String>,
    pub(super) unsized_pictures: Vec<String>,
}

pub(super) fn apply_design(
    s: &mut Session,
    sid: &str,
    design: &str,
    fit: &Fit,
    sizes: &BTreeMap<String, f32>,
) -> Result<Changed> {
    let slide_size = s.course.slide_size;
    let contrast_before = design_contrast_snapshot(&s.course, sid);
    let places: Vec<Object> = s
        .course
        .design_places(design)
        .into_iter()
        .cloned()
        .collect();
    // Where each object sat on the old design, to undo a crop made for a full-bleed place.
    let old_places: BTreeMap<String, Rect> = s
        .course
        .play_slide(sid)
        .and_then(|slide| {
            let master = slide.master.as_deref()?;
            Some(
                s.course
                    .design_places(master)
                    .into_iter()
                    .filter_map(|p| {
                        let filler = slide.place_filler(&p.id, p.placeholder?)?;
                        Some((filler.id.clone(), p.frame))
                    })
                    .collect(),
            )
        })
        .unwrap_or_default();
    let assigned: BTreeMap<&str, &str> = fit
        .assignments
        .iter()
        .map(|a| (a.object.as_str(), a.place.as_str()))
        .collect();
    let given: BTreeSet<&str> = assigned.values().copied().collect();
    let leftovers: BTreeSet<&str> = fit.leftovers.iter().map(String::as_str).collect();
    let removed: BTreeSet<&str> = fit.removed.iter().map(String::as_str).collect();
    let mut unsized_pictures = Vec::new();

    let slide = slide_mut(s, sid)?;
    slide.objects.retain(|o| !removed.contains(o.id.as_str()));
    for object in &mut slide.objects {
        let Some(&place_id) = assigned.get(object.id.as_str()) else {
            if leftovers.contains(object.id.as_str()) {
                // Leftovers wait with `place: ""` so they do not claim a stale or
                // colliding place, yet re-enter a later design with a fitting free place.
                object.place = Some(String::new());
            } else if object.place.as_deref().is_some_and(|p| {
                given.contains(p)
                    || !places.iter().any(|pl| {
                        pl.id == p && pl.placeholder.is_some_and(|k| k.matches_kind(&object.kind))
                    })
            }) {
                object.place = None;
            }
            continue;
        };
        let Some(place) = places.iter().find(|p| p.id == place_id) else {
            continue;
        };
        let natural = match &object.kind {
            ObjectKind::Image { src, .. } => sizes.get(src).copied(),
            _ => None,
        };
        if let Some(old) = old_places.get(&object.id) {
            uncrop_full_bleed(object, *old, slide_size, natural);
        }
        object.place = (object.id != place_id).then(|| place_id.to_owned());
        if place_object(object, place, slide_size, natural) {
            unsized_pictures.push(object.id.clone());
        }
    }
    slide
        .hidden_placeholders
        .retain(|id| !given.contains(id.as_str()) && places.iter().any(|p| p.id == *id));
    slide.master = Some(design.to_owned());
    let lost_title_source = s.course.play_slide(sid).is_some_and(|slide| {
        slide.title_from_slide == Some(true) && !s.course.slide_has_title_source(slide)
    });
    if lost_title_source {
        slide_mut(s, sid)?.title_from_slide = None;
    }
    let placed_ids: BTreeSet<String> = fit.assignments.iter().map(|a| a.object.clone()).collect();
    apply_layout_to_question(&mut s.course, sid, false, false);
    builtin_designs::order_by_places(&mut s.course, sid);
    super::spotlight::sync_frames(slide_mut(s, sid)?);
    fix_design_contrast(&mut s.course, sid, &placed_ids, &contrast_before);
    Ok(Changed {
        stayed: fit.leftovers.clone(),
        removed: fit.removed.clone(),
        unsized_pictures,
    })
}

pub(super) fn slide_set_design(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.set_design";
    let was_valid = s.is_playable();
    let slides: Vec<String> = req(C, p, "slides")?;
    let design: String = req(C, p, "design")?;
    let leftovers: Option<String> = opt(C, p, "leftovers")?;
    let keep = match leftovers.as_deref() {
        None | Some("refuse") => false,
        Some("keep") => true,
        Some(other) => {
            return Err(bad(
                C,
                format!("`leftovers` must be \"refuse\" or \"keep\" (was {other:?})"),
            ));
        }
    };
    let sizes = natural_sizes(C, p)?;
    if slides.is_empty() {
        return Err(bad(C, "`slides` is empty"));
    }
    let builtin = builtin_designs::requested(C, &design)?;
    if builtin.is_none() {
        layout_param(C, &s.course, &design)?;
    }
    let mut seen = BTreeSet::new();
    let mut fits: Vec<(String, String, Fit)> = Vec::new();
    for id in slides {
        if !seen.insert(id.clone()) {
            continue;
        }
        let master = s
            .course
            .play_slide(&id)
            .ok_or_else(|| EngineError::NotFound(format!("slide {id:?} does not exist")))?
            .master
            .clone();
        // A built-in design is added under each slide's own master family; a refusal
        // below rolls the whole command back.
        let layout = match builtin {
            Some(b) => builtin_designs::ensure(&mut s.course, b, master.as_deref()),
            None => design.clone(),
        };
        let slide = s
            .course
            .play_slide(&id)
            .ok_or_else(|| EngineError::NotFound(format!("slide {id:?} does not exist")))?;
        let fit = design_fit(&s.course, slide, &layout)
            .ok_or_else(|| bad(C, format!("{layout:?} is not a layout")))?;
        if !keep && !fit.fits() {
            return Err(EngineError::Invalid(format!(
                "slide {id:?} does not fit this design: {}",
                fit.reason.as_deref().unwrap_or("content has no place")
            )));
        }
        fits.push((id, layout, fit));
    }
    let mut out = Vec::with_capacity(fits.len());
    for (id, layout, fit) in fits {
        let changed = apply_design(s, &id, &layout, &fit, &sizes)?;
        out.push(json!({
            "slide": id,
            "design": layout,
            "stayed": changed.stayed,
            "removed": changed.removed,
            "fitted_inside": changed.unsized_pictures,
        }));
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "slides": out }))
}

#[cfg(test)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DesignFitWork {
    pub(crate) slides_copied: usize,
    pub(crate) masters_copied: usize,
    pub(crate) layouts_built: usize,
}

#[cfg(test)]
thread_local! {
    static DESIGN_FIT_WORK: std::cell::Cell<DesignFitWork> = const {
        std::cell::Cell::new(DesignFitWork {
            slides_copied: 0,
            masters_copied: 0,
            layouts_built: 0,
        })
    };
}

#[cfg(test)]
pub(crate) fn reset_design_fit_work() {
    DESIGN_FIT_WORK.set(DesignFitWork::default());
}

#[cfg(test)]
pub(crate) fn design_fit_work() -> DesignFitWork {
    DESIGN_FIT_WORK.get()
}

/// Read-only: what one design, or every design, would do with a slide.
pub(super) fn slide_design_fit(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.design_fit";
    let sid: String = req(C, p, "slide")?;
    let design: Option<String> = opt(C, p, "design")?;
    let slide = s
        .course
        .play_slide(&sid)
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
    // A built-in design the course already has is judged straight on `&s.course`; a missing
    // one uses a minimal course shell with no scenes, banks or templates cloned.
    let mut preview: Option<Course> = None;
    let mut asked: Option<(String, String)> = None;
    if let Some(name) = &design {
        match builtin_designs::requested(C, name)? {
            Some(b) => {
                if let Some(layout) =
                    builtin_designs::existing_layout(&s.course, b, slide.master.as_deref())
                {
                    asked = Some((name.clone(), layout));
                } else {
                    let (shell, layout, copied_masters) =
                        builtin_designs::preview_for_fit(&s.course, slide, b);
                    #[cfg(test)]
                    DESIGN_FIT_WORK.with(|cell| {
                        let mut w = cell.get();
                        let slides_in_shell =
                            shell.scenes.iter().map(|sc| sc.slides.len()).sum::<usize>()
                                + shell.banks.iter().map(|bk| bk.slides.len()).sum::<usize>()
                                + shell.templates.len();
                        w.slides_copied += slides_in_shell;
                        w.masters_copied += copied_masters;
                        w.layouts_built += 1;
                        cell.set(w);
                    });
                    #[cfg(not(test))]
                    let _ = copied_masters;
                    preview = Some(shell);
                    asked = Some((name.clone(), layout));
                }
            }
            None => {
                layout_param(C, &s.course, name)?;
                asked = Some((name.clone(), name.clone()));
            }
        }
    }
    let course = preview.as_ref().unwrap_or(&s.course);
    let designs: Vec<(&str, &str)> = match &asked {
        Some((name, layout)) => vec![(name.as_str(), layout.as_str())],
        None => course
            .masters
            .iter()
            .filter(|m| course.layout_parent(m).is_some())
            .map(|m| (m.id.as_str(), m.id.as_str()))
            .collect(),
    };
    let mut out = Vec::with_capacity(designs.len());
    for (name, layout) in designs {
        let Some(fit) = design_fit(course, slide, layout) else {
            continue;
        };
        let title = course.master(layout).map(|m| m.title.clone());
        out.push(json!({
            "design": name,
            "title": title,
            "fits": fit.fits(),
            "reason": fit.reason,
            "assignments": fit.assignments,
            "leftovers": fit.leftovers,
            "removed": fit.removed,
            "shortfalls": fit.shortfalls,
        }));
    }
    Ok(json!({ "designs": out }))
}

/// After `slide.reset_to_master` put a picture or video that fills its frame into a place
/// of other proportions, fit it inside the place instead; a picture that was cropped to fill
/// a full-bleed place of the same proportions keeps that crop. `before` is the object as it
/// was.
pub(super) fn keep_proportions_after_reset(object: &mut Object, before: &Object, slide: Size) {
    if let Some(crop) = used_crop(before)
        && used_crop(object).is_none()
        && is_full_bleed(object.frame, slide)
        && let (Some(was), Some(now)) = (
            aspect(before.frame.w, before.frame.h),
            aspect(object.frame.w, object.frame.h),
        )
        && (was - now).abs() < 0.001
    {
        set_crop(object, Some(crop));
        return;
    }
    if !matches!(
        object.kind,
        ObjectKind::Image { .. } | ObjectKind::Video { .. }
    ) || !fills_its_frame(object)
        || !fills_its_frame(before)
    {
        return;
    }
    let Some(mut ratio) = aspect(before.frame.w, before.frame.h) else {
        return;
    };
    // What the whole source would show, then through the window kept now.
    if let Some(old) = used_crop(before) {
        ratio *= old.h / old.w;
    }
    if let Some(new) = used_crop(object) {
        ratio *= new.w / new.h;
    }
    let frame = fit_inside(object.frame, ratio);
    object.set_frame_moving_states(frame);
}

/// The frame a picture or video that fills its frame should take when its master place
/// moves from `before` to `after`, when it still sits fitted in the old place.
pub(super) fn refit_after_place_edit(object: &Object, before: Rect, after: Rect) -> Option<Rect> {
    if before == after
        || !matches!(
            object.kind,
            ObjectKind::Image { .. } | ObjectKind::Video { .. }
        )
        || !fills_its_frame(object)
    {
        return None;
    }
    let ratio = aspect(object.frame.w, object.frame.h)?;
    let fitted = fit_inside(before, ratio);
    let close = [
        fitted.x - object.frame.x,
        fitted.y - object.frame.y,
        fitted.w - object.frame.w,
        fitted.h - object.frame.h,
    ]
    .iter()
    .all(|d| d.abs() < 0.01);
    close.then(|| fit_inside(after, ratio))
}

/// Whether an object pasted or copied onto a slide must drop its place: the place is missing
/// there or something already fills it (`taken` holds the places claimed so far).
pub(super) fn place_unavailable(
    places: &BTreeMap<String, PlaceholderKind>,
    taken: &BTreeSet<String>,
    object: &Object,
) -> bool {
    object.place.as_ref().is_some_and(|p| {
        !places
            .get(p)
            .is_some_and(|kind| kind.matches_kind(&object.kind))
            || taken.contains(p)
    })
}

/// The places of a slide, by id.
pub(super) fn slide_places(course: &Course, slide_id: &str) -> BTreeMap<String, PlaceholderKind> {
    course
        .play_slide(slide_id)
        .and_then(|slide| slide.master.as_deref())
        .map_or_else(Vec::new, |id| course.design_places(id))
        .into_iter()
        .filter_map(|p| Some((p.id.clone(), p.placeholder?)))
        .collect()
}
