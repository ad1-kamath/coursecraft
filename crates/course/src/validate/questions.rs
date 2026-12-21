use std::collections::BTreeSet;

use crate::{
    Action, Course, Event, NumericCondition, Object, ObjectKind, QuestionKind, Scoring, Slide,
    word_bank_segments,
};

use super::objects::check_animations;
use super::triggers::{check_condition, check_layer_ref};
use super::{Ctx, valid_name};

pub(super) fn coord_ok(v: f32) -> bool {
    v.is_finite() && (-100_000.0..=100_000.0).contains(&v)
}

pub(super) fn extent_ok(v: f32) -> bool {
    v.is_finite() && v > 0.0 && v <= 100_000.0
}

fn base_object<'a>(slide: &'a Slide, id: &str) -> Option<&'a Object> {
    match slide.object(id) {
        Some((object, None)) => Some(object),
        _ => None,
    }
}

fn check_hotspot(cx: &mut Ctx<'_>, slide: &Slide, q: &crate::Question) {
    if !q.choices.is_empty() {
        cx.err("hotspot must not have choices");
    }
    match q.hotspot_image.as_deref() {
        Some(id) => match base_object(slide, id) {
            Some(object) if matches!(object.kind, ObjectKind::Image { .. }) => {}
            Some(_) => cx.err(format!("hotspot_image {id:?} is not an image object")),
            None => cx.err(format!(
                "hotspot_image {id:?} must name a base-layer image object"
            )),
        },
        None => cx.err("hotspot_image must name a base-layer image object"),
    }
    let n = q.regions.len();
    if !(1..=20).contains(&n) {
        cx.err(format!("hotspot needs 1 to 20 regions, found {n}"));
    }
    if !q.regions.iter().any(|r| r.correct) {
        cx.err("hotspot needs at least one correct region");
    }
    if cx.should_stop() {
        return;
    }
    let mut ids = BTreeSet::new();
    for region in &q.regions {
        if !valid_name(&region.id) {
            cx.err(format!(
                "region id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                region.id
            ));
        }
        if !ids.insert(region.id.as_str()) {
            cx.err(format!("duplicate region id {:?}", region.id));
        }
        if !coord_ok(region.x)
            || !coord_ok(region.y)
            || !extent_ok(region.w)
            || !extent_ok(region.h)
        {
            cx.err(format!(
                "region {:?} coordinates must be finite, x and y within ±100000, and w and h greater than 0 and at most 100000",
                region.id
            ));
        }
        if cx.should_stop() {
            return;
        }
    }
    if !(1..=10).contains(&q.markers) {
        cx.err(format!("markers must be 1 to 10, found {}", q.markers));
    }
    let correct_regions = q.regions.iter().filter(|r| r.correct).count();
    if q.require_all_regions && (q.markers as usize) < correct_regions {
        cx.warn(format!(
            "markers is {} but the learner must find all {correct_regions} correct regions, so the question can never be answered correctly",
            q.markers
        ));
    }
}

fn check_drag_drop(cx: &mut Ctx<'_>, slide: &Slide, q: &crate::Question) {
    if !q.choices.is_empty() {
        cx.err("drag_drop must not have choices");
    }
    let n = q.drag_items.len();
    if !(1..=20).contains(&n) {
        cx.err(format!("drag_drop needs 1 to 20 drag items, found {n}"));
    }
    if cx.should_stop() {
        return;
    }
    let mut items = BTreeSet::new();
    for drag in &q.drag_items {
        if !items.insert(drag.item.as_str()) {
            cx.err(format!("duplicate drag item {:?}", drag.item));
        }
        if base_object(slide, &drag.item).is_none() {
            cx.err(format!(
                "drag item {:?} is not a base-layer object",
                drag.item
            ));
        }
        // An item without a target is a distractor: nothing more to check.
        let Some(target) = &drag.target else {
            if cx.should_stop() {
                return;
            }
            continue;
        };
        if base_object(slide, target).is_none() {
            cx.err(format!("drag target {target:?} is not a base-layer object"));
        }
        if drag.item == *target || q.drag_items.iter().any(|other| other.item == *target) {
            cx.err(format!(
                "drag item {:?} cannot target itself or another drag item",
                drag.item
            ));
        }
        if !q.drop_targets.iter().any(|id| id == target) {
            cx.err(format!(
                "drag item {:?} target {target:?} is not in drop_targets",
                drag.item
            ));
        }
        if cx.should_stop() {
            return;
        }
    }
    if n > 0 && q.drag_items.iter().all(|drag| drag.target.is_none()) {
        cx.err("drag_drop needs at least one drag item with a target");
    }
    let t = q.drop_targets.len();
    if !(1..=20).contains(&t) {
        cx.err(format!("drop_targets needs 1 to 20 ids, found {t}"));
    }
    if cx.should_stop() {
        return;
    }
    let mut targets = BTreeSet::new();
    for id in &q.drop_targets {
        if !targets.insert(id.as_str()) {
            cx.err(format!("duplicate drop target {id:?}"));
        }
        if base_object(slide, id).is_none() {
            cx.err(format!("drop target {id:?} is not a base-layer object"));
        }
        if items.contains(id.as_str()) {
            cx.err(format!(
                "object {id:?} is both a drag item and a drop target"
            ));
        }
        if slide.interactive_group_of_object(id).is_some() {
            cx.warn(format!(
                "drop target {id:?} is in an interactive group, so a drop on it is read as a drop on the group and never reaches the target; ungroup it or make the group not interactive"
            ));
        }
        if cx.should_stop() {
            return;
        }
    }
    if q.one_per_target {
        let mut used = BTreeSet::new();
        let mut shared = BTreeSet::new();
        for target in q
            .drag_items
            .iter()
            .filter_map(|drag| drag.target.as_deref())
        {
            if !used.insert(target) {
                shared.insert(target);
            }
        }
        for target in shared {
            cx.warn(format!(
                "more than one drag item uses target {target:?}, but only one item can stay on a target; turn off One per target or give each item its own target"
            ));
        }
    }
}

fn check_scoring(cx: &mut Ctx<'_>, q: &crate::Question) {
    for (i, c) in q.choices.iter().enumerate() {
        if !(-1000..=1000).contains(&c.points) {
            cx.with_field_index("choices", i, |cx| {
                cx.err_at("points", "choice points must be within -1000..=1000");
            });
            if cx.should_stop() {
                return;
            }
        }
    }
    match q.scoring {
        Scoring::PerAnswer => {
            if !matches!(
                q.kind,
                QuestionKind::MultipleChoice
                    | QuestionKind::MultipleResponse
                    | QuestionKind::TrueFalse
            ) {
                cx.err(
                    "per_answer scoring is only allowed for multiple_choice, multiple_response and true_false questions",
                );
            } else if !q.practice {
                if q.max_points() == 0 {
                    cx.warn(
                        "per_answer scoring but no choice is worth more than 0 points, so the question is worth 0 and counts for nothing",
                    );
                } else if q.kind != QuestionKind::MultipleResponse {
                    let best = q.choices.iter().map(|c| c.points).max().unwrap_or(0);
                    if q.choices.iter().any(|c| c.correct && c.points < best) {
                        cx.warn(
                            "the correct choice earns fewer points than another choice, so a wrong answer can score higher than the right one",
                        );
                    }
                }
            }
        }
        Scoring::Partial => {
            if !matches!(
                q.kind,
                QuestionKind::MultipleResponse
                    | QuestionKind::Sequence
                    | QuestionKind::Matching
                    | QuestionKind::Hotspot
                    | QuestionKind::DragDrop
                    | QuestionKind::WordBank
            ) {
                cx.err(
                    "partial scoring is only allowed for multiple_response, sequence, matching, hotspot, drag_drop and word_bank questions",
                );
            }
        }
        Scoring::AllOrNothing => {}
    }
}

fn check_likert(cx: &mut Ctx<'_>, q: &crate::Question) {
    let n = q.choices.len();
    if !(2..=11).contains(&n) {
        cx.err(format!("likert needs 2 to 11 choices, found {n}"));
    }
    if q.choices.iter().any(|c| c.correct) {
        cx.err("likert choices must not be marked correct");
    }
}

fn check_numeric(cx: &mut Ctx<'_>, q: &crate::Question) {
    if !q.choices.is_empty() {
        cx.err("numeric must not have choices");
    }
    if !q.accepted.is_empty() {
        cx.err("numeric must not have accepted answers");
    }
    let n = q.numeric_answers.len();
    if !(1..=50).contains(&n) {
        cx.err(format!("numeric needs 1 to 50 accepted answers, found {n}"));
    }
    if cx.should_stop() {
        return;
    }
    for (i, answer) in q.numeric_answers.iter().enumerate() {
        cx.with_field_index("numeric_answers", i, |cx| {
            if !answer.value.is_finite() {
                cx.err("numeric answer value must be a finite number");
            }
            match answer.condition {
                NumericCondition::Between => match answer.upper {
                    None => cx.err("a between answer needs an upper bound"),
                    Some(upper) => {
                        if !upper.is_finite() {
                            cx.err("numeric answer upper bound must be a finite number");
                        } else if answer.value.is_finite() && answer.value > upper {
                            cx.err("a between answer needs its lower bound no greater than its upper bound");
                        }
                    }
                },
                _ => {
                    if answer.upper.is_some() {
                        cx.err("only a between answer may have an upper bound");
                    }
                }
            }
        });
        if cx.should_stop() {
            return;
        }
    }
}

/// Most characters in one bank word (a blank's correct word or a distractor),
/// after trimming.
const WORD_BANK_WORD_MAX: usize = 500;
/// Most characters in a word bank sentence.
const WORD_BANK_TEXT_MAX: usize = 4000;

fn check_word_bank(cx: &mut Ctx<'_>, q: &crate::Question) {
    if !q.choices.is_empty() {
        cx.err("word_bank must not have choices");
    }
    if !q.accepted.is_empty() {
        cx.err("word_bank must not have accepted answers");
    }
    if q.word_bank_text.chars().count() > WORD_BANK_TEXT_MAX {
        cx.err(format!(
            "word_bank sentence must be at most {WORD_BANK_TEXT_MAX} characters"
        ));
    }
    let blanks = match word_bank_segments(&q.word_bank_text) {
        Ok(segments) => segments
            .into_iter()
            .filter_map(|segment| match segment {
                crate::WordBankSegment::Blank(word) => Some(word),
                crate::WordBankSegment::Text(_) => None,
            })
            .collect::<Vec<String>>(),
        Err(problem) => {
            cx.err(format!("word_bank sentence: {problem}"));
            Vec::new()
        }
    };
    if cx.should_stop() {
        return;
    }
    let n = blanks.len();
    if !(1..=20).contains(&n) {
        cx.err(format!(
            "word_bank needs 1 to 20 blanks, found {n} (write each correct word in braces in the sentence)"
        ));
    }
    if cx.should_stop() {
        return;
    }
    for (i, word) in blanks.iter().enumerate() {
        let len = word.chars().count();
        if !(1..=WORD_BANK_WORD_MAX).contains(&len) {
            cx.with_field_index("word_bank_text", i, |cx| {
                cx.err(format!(
                    "a blank's word must be 1 to {WORD_BANK_WORD_MAX} characters"
                ));
            });
            if cx.should_stop() {
                return;
            }
        }
    }
    let distractors = q.word_bank_distractors.len();
    let bank = n.saturating_add(distractors);
    if bank > 40 {
        cx.err(format!(
            "word_bank bank must have at most 40 words ({n} correct and {distractors} extra), found {bank}"
        ));
    }
    if cx.should_stop() {
        return;
    }
    // Every blank's correct word is in the bank by construction (the bank is
    // the correct words followed by the distractors); what validation can
    // still refuse is an empty or over-long extra word.
    for (i, word) in q.word_bank_distractors.iter().enumerate() {
        let len = word.trim().chars().count();
        if !(1..=WORD_BANK_WORD_MAX).contains(&len) {
            cx.with_field_index("word_bank_distractors", i, |cx| {
                cx.err(format!(
                    "an extra bank word must be 1 to {WORD_BANK_WORD_MAX} characters after trimming"
                ));
            });
            if cx.should_stop() {
                return;
            }
        }
    }
    if !cx.skip_warnings && q.shuffle {
        cx.warn("shuffle is ignored for word_bank; the bank is shuffled every attempt");
    }
}

/// A fill-in bound to a text entry object: it must name a base-layer text
/// entry, and not the prompt object too.
fn check_input_object(cx: &mut Ctx<'_>, slide: &Slide, q: &crate::Question) {
    let Some(id) = &q.input_object else {
        return;
    };
    match base_object(slide, id) {
        Some(object) if matches!(object.kind, ObjectKind::TextEntry { .. }) => {}
        Some(_) => {
            cx.err(format!("input_object {id:?} is not a text entry object"));
        }
        None => cx.err(format!(
            "input_object {id:?} must name a base-layer text entry object"
        )),
    }
    if q.prompt_object.as_deref() == Some(id.as_str()) {
        cx.err(format!(
            "object {id:?} cannot be both the prompt object and the input object"
        ));
    }
}

fn check_text_answer(cx: &mut Ctx<'_>, q: &crate::Question) {
    if !q.choices.is_empty() {
        cx.err("short_answer and essay must not have choices");
    }
}

fn check_freeform(course: &Course, cx: &mut Ctx<'_>, slide: &Slide, q: &crate::Question) {
    match &q.correct_when {
        Some(condition) => {
            cx.with_field("correct_when", |cx| {
                check_condition(course, cx, slide, condition, 1);
            });
        }
        None => cx.err("freeform needs a correct_when condition"),
    }
    if cx.should_stop() {
        return;
    }
    if !q.choices.is_empty() {
        cx.err("freeform must not have choices");
    }
    if !q.accepted.is_empty() {
        cx.err("freeform must not have accepted answers");
    }
    if !q.pairs.is_empty() {
        cx.err("freeform must not have pairs");
    }
    if !q.regions.is_empty() {
        cx.err("freeform must not have regions");
    }
    if !q.drag_items.is_empty() {
        cx.err("freeform must not have drag items");
    }
    if !q.drop_targets.is_empty() {
        cx.err("freeform must not have drop targets");
    }
    if q.scoring != Scoring::AllOrNothing {
        cx.err("freeform scoring must be all_or_nothing");
    }
    let mut seen = BTreeSet::new();
    for (i, entry) in q.object_feedback.iter().enumerate() {
        if slide.object(&entry.object).is_none() && slide.interactive_group(&entry.object).is_none()
        {
            cx.err(format!(
                "object_feedback/{i} object {:?} is not on slide {:?}",
                entry.object, slide.id
            ));
        }
        if !seen.insert(entry.object.as_str()) {
            cx.err(format!(
                "object_feedback/{i} object {:?} is listed twice",
                entry.object
            ));
        }
    }
}

/// Fields only one kind may carry: `correct_when` (freeform),
/// `input_object` (fill-in), `numeric_answers` (numeric) and the word bank
/// fields (word bank).
fn check_kind_only_fields(cx: &mut Ctx<'_>, q: &crate::Question) {
    if q.kind != QuestionKind::Freeform && q.correct_when.is_some() {
        cx.err("correct_when is only allowed on freeform questions");
    }
    if q.kind != QuestionKind::Freeform && !q.object_feedback.is_empty() {
        cx.err("object_feedback is only allowed on freeform questions");
    }
    if q.kind != QuestionKind::FillIn && q.input_object.is_some() {
        cx.err("input_object is only allowed on fill_in questions");
    }
    if q.kind != QuestionKind::Numeric && !q.numeric_answers.is_empty() {
        cx.err("numeric_answers is only allowed on numeric questions");
    }
    if q.kind != QuestionKind::WordBank
        && (!q.word_bank_text.is_empty()
            || !q.word_bank_distractors.is_empty()
            || q.word_bank_reuse)
    {
        cx.err("word_bank fields are only allowed on word_bank questions");
    }
}

pub(super) fn check_question(course: &Course, cx: &mut Ctx<'_>, slide: &Slide) {
    let Some(q) = &slide.question else { return };
    cx.with_field("question", |cx| {
        let mut ids = BTreeSet::new();
        for c in &q.choices {
            if !valid_name(&c.id) {
                cx.err(format!(
                    "choice id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                    c.id
                ));
            }
            if !ids.insert(c.id.as_str()) {
                cx.err(format!("duplicate choice id {:?}", c.id));
                if cx.should_stop() {
                    return;
                }
            }
        }
        check_scoring(cx, q);
        if cx.should_stop() {
            return;
        }
        check_question_layout(course, cx, slide, q);
        if cx.should_stop() {
            return;
        }
        let correct = q.choices.iter().filter(|c| c.correct).count();
        match q.kind {
            QuestionKind::MultipleChoice | QuestionKind::MultipleResponse => {
                if q.choices.len() < 2 {
                    cx.err("a question needs at least 2 choices");
                }
                if q.kind == QuestionKind::MultipleChoice && correct != 1 {
                    cx.err(format!(
                        "multiple_choice needs exactly 1 correct choice, found {correct}"
                    ));
                }
                if q.kind == QuestionKind::MultipleResponse && correct == 0 {
                    cx.err("multiple_response needs at least 1 correct choice");
                }
            }
            QuestionKind::TrueFalse => {
                if q.choices.len() != 2 {
                    cx.err(format!(
                        "true_false needs exactly 2 choices, found {}",
                        q.choices.len()
                    ));
                }
                if correct != 1 {
                    cx.err(format!(
                        "true_false needs exactly 1 correct choice, found {correct}"
                    ));
                }
            }
            QuestionKind::FillIn => {
                if !q.choices.is_empty() {
                    cx.err("fill_in must not have choices");
                }
                check_input_object(cx, slide, q);
                let n = q.accepted.len();
                if !(1..=50).contains(&n) {
                    cx.err(format!("fill_in needs 1 to 50 accepted answers, found {n}"));
                }
                if !cx.should_stop() {
                    for (i, answer) in q.accepted.iter().enumerate() {
                        let len = answer.trim().chars().count();
                        if !(1..=500).contains(&len) {
                            cx.with_field_index("accepted", i, |cx| {
                                cx.err(
                                    "accepted answer must be 1 to 500 characters after trimming",
                                );
                            });
                            if cx.should_stop() {
                                return;
                            }
                        }
                    }
                }
            }
            QuestionKind::Sequence => {
                let n = q.choices.len();
                if !(2..=20).contains(&n) {
                    cx.err(format!("sequence needs 2 to 20 choices, found {n}"));
                }
                if !cx.skip_warnings {
                    if q.choices.iter().any(|c| c.correct) {
                        cx.warn(
                            "sequence ignores correct flags; list choices in the correct order",
                        );
                    }
                    if q.shuffle {
                        cx.warn(
                            "shuffle is ignored for sequence; items are shuffled every attempt",
                        );
                    }
                }
            }
            QuestionKind::Numeric => check_numeric(cx, q),
            QuestionKind::WordBank => check_word_bank(cx, q),
            QuestionKind::Matching => check_matching(cx, q),
            QuestionKind::Hotspot => check_hotspot(cx, slide, q),
            QuestionKind::DragDrop => check_drag_drop(cx, slide, q),
            QuestionKind::Likert => check_likert(cx, q),
            QuestionKind::ShortAnswer | QuestionKind::Essay => check_text_answer(cx, q),
            QuestionKind::Freeform => check_freeform(course, cx, slide, q),
        }
        if cx.should_stop() {
            return;
        }
        check_kind_only_fields(cx, q);
        if !cx.should_stop() {
            check_question_layers(cx, slide, q);
        }
        if !cx.skip_warnings && !cx.should_stop() {
            check_question_submit(course, cx, slide);
        }
    });
}

/// Answer pictures: only on kinds with generated answer rows, a safe image path and a
/// bounded alt text.
fn check_choice_pictures(cx: &mut Ctx<'_>, q: &crate::Question, placeable: bool) {
    for choice in &q.choices {
        let Some(picture) = &choice.picture else {
            continue;
        };
        if !placeable {
            cx.err(format!(
                "choice {:?} has a picture, which only applies to multiple choice, multiple response, true/false and likert questions",
                choice.id
            ));
        } else if picture.src.trim().is_empty() || !crate::is_safe_media_path(&picture.src) {
            cx.err(format!(
                "choice {:?} picture path {:?} is not a safe relative media path",
                choice.id, picture.src
            ));
        } else if !crate::is_image_src(&picture.src) {
            cx.err(format!(
                "choice {:?} picture {:?} must be an image file",
                choice.id, picture.src
            ));
        }
        if picture.alt.len() > crate::CHOICE_PICTURE_MAX_ALT {
            cx.err(format!(
                "choice {:?} picture alt text is longer than {} bytes",
                choice.id,
                crate::CHOICE_PICTURE_MAX_ALT
            ));
        }
        if cx.should_stop() {
            return;
        }
    }
}

/// Placed prompt, answer frames and answer objects (`docs/spec/course-model.md` › Question layout).
fn check_question_layout(course: &Course, cx: &mut Ctx<'_>, slide: &Slide, q: &crate::Question) {
    use crate::Rect;
    use crate::question_layout::{kind_has_placeable_choices, question_layout};
    let frame_ok = |f: &Rect| coord_ok(f.x) && coord_ok(f.y) && extent_ok(f.w) && extent_ok(f.h);
    for (name, frame) in [
        ("layout_prompt_frame", q.layout_prompt_frame),
        ("answers_frame", q.answers_frame),
    ] {
        if frame.as_ref().is_some_and(|f| !frame_ok(f)) {
            cx.err_at(name,"coordinates must be finite within ±100000 and dimensions positive and at most 100000");
        }
    }
    for (style, value) in [
        ("prompt_style", &q.prompt_style),
        ("answer_style", &q.answer_style),
    ] {
        if let Some(s) = value {
            if !s.color.is_valid() {
                cx.err(format!("{style} has an invalid color"));
            }
            super::objects::check_font_size(cx, &format!("{style}/size"), s.size);
            super::check_font_name(course, cx, &s.font, &format!("{style}/font"));
            super::objects::check_insets_at(cx, &format!("{style}/insets"), s.insets.as_ref());
            super::objects::check_text_style_extras(cx, style, s);
        }
    }
    let placeable = kind_has_placeable_choices(q.kind);
    check_choice_pictures(cx, q, placeable);
    let any_choice_layout = q
        .choices
        .iter()
        .any(|c| c.frame.is_some() || c.object.is_some());
    if !placeable {
        if q.prompt_frame.is_some() || any_choice_layout {
            cx.err(
                "prompt_frame, choice frame and choice object only apply to multiple choice, multiple response, true/false and likert questions",
            );
        }
        return;
    }
    if let Some(f) = &q.prompt_frame
        && !frame_ok(f)
    {
        cx.err(
            "prompt_frame must be finite, x and y within ±100000, and w and h greater than 0 and at most 100000",
        );
    }
    let mut used = BTreeSet::new();
    for choice in &q.choices {
        if let Some(f) = &choice.frame
            && !frame_ok(f)
        {
            cx.err(format!(
                "choice {:?} frame must be finite, x and y within ±100000, and w and h greater than 0 and at most 100000",
                choice.id
            ));
        }
        let Some(id) = choice.object.as_deref() else {
            continue;
        };
        match base_object(slide, id) {
            None => cx.err(format!(
                "choice {:?} object {id:?} must name a base-layer object on slide {:?}",
                choice.id, slide.id
            )),
            Some(object) => {
                if !matches!(
                    object.kind,
                    ObjectKind::Text { .. } | ObjectKind::Button { .. }
                ) {
                    cx.err(format!(
                        "choice {:?} object {id:?} must be a text or button object",
                        choice.id
                    ));
                }
                if object.drag.is_some() {
                    cx.err(format!(
                        "choice {:?} object {id:?} cannot also be draggable",
                        choice.id
                    ));
                }
            }
        }
        if !used.insert(id) {
            cx.err(format!(
                "object {id:?} is used by more than one choice; each answer needs its own object"
            ));
        }
        if q.prompt_object.as_deref() == Some(id) {
            cx.err(format!(
                "object {id:?} cannot be both the prompt object and a choice object"
            ));
        }
        let clicked = slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
            .any(|t| matches!(&t.when, Event::Click { object } if object == id));
        if clicked {
            cx.err(format!(
                "choice {:?} object {id:?} has its own click trigger; a click on it already picks the answer",
                choice.id
            ));
        }
        if cx.should_stop() {
            return;
        }
    }
    if cx.skip_warnings || cx.should_stop() || !(any_choice_layout || q.prompt_frame.is_some()) {
        return;
    }
    let order: Vec<String> = q.choices.iter().map(|c| c.id.clone()).collect();
    let Some(layout) = question_layout(
        slide,
        course.slide_size.w as f32,
        course.slide_size.h as f32,
        &order,
    ) else {
        return;
    };
    let (w, h) = (course.slide_size.w as f32, course.slide_size.h as f32);
    for slot in layout.choices.iter().filter(|s| s.placed) {
        let r = slot.rect;
        if r.x < 0.0 || r.y < 0.0 || r.x + r.w > w || r.y + r.h > h {
            cx.warn(format!(
                "choice {:?} is not fully inside the slide",
                slot.id
            ));
        }
    }
    if layout.choices.len() <= 200 {
        for (i, a) in layout.choices.iter().enumerate() {
            for b in &layout.choices[i + 1..] {
                let (ra, rb) = (a.rect, b.rect);
                if ra.x < rb.x + rb.w
                    && rb.x < ra.x + ra.w
                    && ra.y < rb.y + rb.h
                    && rb.y < ra.y + ra.h
                {
                    cx.warn(format!("choices {:?} and {:?} overlap", a.id, b.id));
                }
            }
        }
    }
}

fn check_question_layers(cx: &mut Ctx<'_>, slide: &Slide, q: &crate::Question) {
    let by_choice = q
        .choices
        .iter()
        .filter_map(|c| c.feedback_layer.as_ref())
        .chain(q.object_feedback.iter().map(|f| &f.layer));
    for l in [&q.correct_layer, &q.incorrect_layer]
        .into_iter()
        .flatten()
        .chain(by_choice)
    {
        check_layer_ref(cx, slide, l);
        if cx.should_stop() {
            return;
        }
    }
    if !cx.skip_warnings
        && let Some(l) = &q.try_again_layer
        && slide.layer(l).is_none()
    {
        cx.warn(format!(
            "try_again_layer {l:?} is not on slide {:?}",
            slide.id
        ));
    }
    if let Some(end) = q.timing.end_ms
        && end <= q.timing.start_ms
    {
        cx.err("question timing end_ms must be after start_ms");
    }
    check_animations(cx, q.entrance.as_ref(), None, &[], "a question", false);
    if !cx.skip_warnings
        && let Some(id) = &q.prompt_object
        && !matches!(slide.object(id), Some((_, None)))
    {
        cx.warn(format!(
            "prompt_object {id:?} is not a base-layer object on slide {:?}",
            slide.id
        ));
    }
}

fn check_matching(cx: &mut Ctx<'_>, q: &crate::Question) {
    if !q.choices.is_empty() {
        cx.err("matching must not have choices");
    }
    let n = q.pairs.len();
    if !(2..=20).contains(&n) {
        cx.err(format!("matching needs 2 to 20 pairs, found {n}"));
    }
    if cx.should_stop() {
        return;
    }
    let mut pair_ids = BTreeSet::new();
    for pair in &q.pairs {
        if !valid_name(&pair.id) {
            cx.err(format!(
                "pair id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                pair.id
            ));
        }
        if !pair_ids.insert(pair.id.as_str()) {
            cx.err(format!("duplicate pair id {:?}", pair.id));
        }
        if pair.left.is_empty() || pair.right.is_empty() {
            cx.err(format!(
                "pair {:?} needs non-empty left and right text",
                pair.id
            ));
        }
        if cx.should_stop() {
            return;
        }
    }
    if !cx.skip_warnings && q.shuffle {
        cx.warn("shuffle is ignored for matching; the right-hand column is shuffled every attempt");
    }
}

pub(super) fn check_question_submit(course: &Course, cx: &mut Ctx<'_>, slide: &Slide) {
    if cx.skip_warnings || cx.should_stop() || course.bar_submits(slide) {
        return;
    }
    let mut has_submit = false;
    let mut all_from_submit_event = true;
    for trigger in slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
    {
        if trigger.action == Action::SubmitQuestion && !trigger.disabled {
            has_submit = true;
            if trigger.when != Event::Submit {
                all_from_submit_event = false;
            }
        }
    }
    if !has_submit {
        cx.warn("no trigger runs submit_question, so this question can never be graded");
    } else if all_from_submit_event {
        cx.warn("no control on this slide submits the question: add a Submit button or turn on the player bar's Submit");
    }
}
