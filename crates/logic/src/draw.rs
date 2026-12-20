//! Random draw from question banks at play time.
//!
//! A scene slide carrying `draw` is replaced by `count` slides from its bank.
//! The expansion is a pure function of the course and a draw seed, so preview,
//! published packages and resume all show the same questions.

use std::collections::BTreeMap;

use coursecraft_course::{Course, Slide};

use crate::run;

/// Play order with every draw slide expanded.
///
/// Slides without `draw` are kept in course order. Each bank is shuffled once
/// with a seed mixed from `seed` and the bank id; draws take from the front of
/// that shuffled list in course order, so two draws from one bank never pick
/// the same question. A missing or short bank draws what exists and never panics.
pub(crate) fn play_order(course: &Course, seed: u32) -> Vec<&Slide> {
    play_order_with_origin(course, seed)
        .into_iter()
        .map(|(slide, _)| slide)
        .collect()
}

/// The draw slide that put bank slide `id` in the play order for `seed`, or
/// `None` when `id` was not drawn (a scene slide, or not picked).
pub(crate) fn draw_origin<'c>(course: &'c Course, seed: u32, id: &str) -> Option<&'c Slide> {
    play_order_with_origin(course, seed)
        .into_iter()
        .find(|(slide, _)| slide.id == id)
        .and_then(|(_, origin)| origin)
}

/// [`play_order`], each slide paired with the draw slide that drew it.
pub(crate) fn play_order_with_origin(course: &Course, seed: u32) -> Vec<(&Slide, Option<&Slide>)> {
    let mut out: Vec<(&Slide, Option<&Slide>)> = Vec::new();
    // Per bank: (shuffled ids, how many already taken from the front).
    let mut per_bank: BTreeMap<String, (Vec<String>, usize)> = BTreeMap::new();

    for slide in course.slides() {
        let Some(draw) = &slide.draw else {
            out.push((slide, None));
            continue;
        };
        let Some(bank) = course.bank(&draw.bank) else {
            continue;
        };
        let bank_id = bank.id.clone();
        let (shuffled, taken) = per_bank.entry(bank_id.clone()).or_insert_with(|| {
            let ids: Vec<String> = bank.slides.iter().map(|s| s.id.clone()).collect();
            let mixed = run::seed_for(&bank_id, seed);
            (run::shuffled_ids(&ids, mixed), 0)
        });
        let want = draw.count as usize;
        let start = *taken;
        let end = start.saturating_add(want).min(shuffled.len());
        let picks: Vec<String> = shuffled
            .iter()
            .skip(start)
            .take(end.saturating_sub(start))
            .cloned()
            .collect();
        *taken = end;
        for id in picks {
            if let Some(picked) = course.bank_slide(&id) {
                out.push((picked, Some(slide)));
            }
        }
    }
    out
}

/// The expanded play order restricted to `ids`, in play order. A slide is
/// kept when its own id is in `ids`, or when the draw slide that drew it is
/// in `ids` (a drawn bank question carries its draw slide's id in a preview
/// subset, never its own).
pub(crate) fn filter_subset<'c>(
    course: &'c Course,
    seed: u32,
    ids: &[String],
) -> Vec<(&'c Slide, Option<&'c Slide>)> {
    play_order_with_origin(course, seed)
        .into_iter()
        .filter(|(slide, origin)| {
            ids.iter().any(|id| id == &slide.id)
                || origin.is_some_and(|o| ids.iter().any(|id| id == &o.id))
        })
        .collect()
}

/// Position of `id` in `slides` (the play order, which a partial preview may
/// narrow to a subset): the slide itself if present, else the first slide that
/// the draw slide `id` drew and that is also in `slides`, else `None`.
pub(crate) fn position_in_expanded(
    course: &Course,
    slides: &[&Slide],
    draw_seed: u32,
    id: &str,
) -> Option<usize> {
    if let Some(pos) = slides.iter().position(|s| s.id == id) {
        return Some(pos);
    }
    // Not in the play order. Only a draw slide has an indirect position.
    play_order_with_origin(course, draw_seed)
        .into_iter()
        .filter(|(_, origin)| origin.is_some_and(|o| o.id == id))
        .find_map(|(drawn, _)| slides.iter().position(|s| s.id == drawn.id))
}

/// Expanded start position: the course `start_slide` mapped through the
/// expansion when set; otherwise the first non-empty scene's start slide
/// (`Scene.start_slide`, or its first slide when unset) mapped through the
/// expansion; otherwise 0.
/// A course `start_slide` or a scene start naming a draw slide lands on its
/// first drawn question, exactly as a jump to that slide does.
pub(crate) fn expanded_start(course: &Course, slides: &[&Slide], draw_seed: u32) -> usize {
    match &course.start_slide {
        Some(id) => position_in_expanded(course, slides, draw_seed, id).unwrap_or(0),
        None => course
            .scenes
            .iter()
            .find_map(|scene| scene.start_slide_id())
            .and_then(|id| position_in_expanded(course, slides, draw_seed, id))
            .unwrap_or(0),
    }
}
