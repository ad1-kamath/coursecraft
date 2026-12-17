//! Question authoring, feedback layers, and question-kind commands.

use std::collections::BTreeSet;

use coursecraft_course::{
    Action, Autofit, CmpOp, Condition, Course, DragItem, Event, FeedbackKind, HotspotRegion,
    HotspotShape, Layer, LayerPresentation, MatchPair, NumericAnswer, NumericCondition, Object,
    ObjectKind, Question, QuestionKind, Rect, RevisitMode, SeekMode, Size, Slide, Theme, Timing,
    Trigger, Value,
};
use serde_json::{Value as Json, json};

use super::{bad, fresh_id, keep_valid, opt, req, results_button, slide_mut, text};
use crate::{EngineError, Result, Session};

use coursecraft_course::scaffold::feedback_text_frame;
pub(super) use coursecraft_course::scaffold::{
    add_feedback_layers, add_submit_button, default_multiple_choice_question, drag_excluded,
    ensure_question_support,
};

/// Switch a question to `kind`; the builder's message becomes an invalid-input error.
pub(super) fn apply_question_kind(
    base_objects: &[Object],
    excluded: &BTreeSet<String>,
    q: &mut Question,
    kind: QuestionKind,
) -> Result<()> {
    coursecraft_course::scaffold::apply_question_kind(base_objects, excluded, q, kind)
        .map_err(EngineError::Invalid)
}

fn frames_overlap(a: Rect, b: Rect) -> bool {
    let finite = |r: Rect| r.x.is_finite() && r.y.is_finite() && r.w.is_finite() && r.h.is_finite();
    finite(a)
        && finite(b)
        && a.w > 0.0
        && a.h > 0.0
        && b.w > 0.0
        && b.h > 0.0
        && a.x < b.x + b.w
        && b.x < a.x + a.w
        && a.y < b.y + b.h
        && b.y < a.y + a.h
}

/// Bottom-right Finish button, shifted left of any button it would cover.
fn finish_button_frame(slide: &Slide, slide_size: Size) -> Rect {
    const MARGIN: f32 = 40.0;
    const W: f32 = 160.0;
    const H: f32 = 48.0;
    const GAP: f32 = 12.0;
    let mut x = (slide_size.w as f32 - MARGIN - W).max(0.0);
    let y = (slide_size.h as f32 - MARGIN - H).max(0.0);
    for _ in 0..64 {
        let candidate = Rect { x, y, w: W, h: H };
        let covering = slide
            .objects
            .iter()
            .filter(|object| matches!(object.kind, ObjectKind::Button { .. }))
            .map(|object| object.frame)
            .find(|frame| frames_overlap(candidate, *frame));
        let Some(frame) = covering else {
            break;
        };
        x = (frame.x - GAP - W).max(MARGIN);
    }
    Rect { x, y, w: W, h: H }
}

pub(super) fn add_finish_button(slide: &mut Slide, theme: &Theme, slide_size: Size) -> String {
    let id = fresh_id("button", slide.local_ids());
    slide.objects.push(Object {
        former_group: None,
        button_set: None,
        id: id.clone(),
        name: "Finish".to_owned(),
        kind: ObjectKind::Button {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            icon: None,
            label: "Finish".to_owned(),
            fill: theme.accent.clone(),
            fill_style: None,
            style: None,
            outline: None,
        },
        frame: finish_button_frame(slide, slide_size),
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
    });
    slide.triggers.push(Trigger {
        action: Action::SubmitResults,
        when: Event::Click { object: id.clone() },
        condition: None,
        disabled: false,
    });
    slide.triggers.push(Trigger {
        action: Action::ExitCourse,
        when: Event::Click { object: id.clone() },
        condition: None,
        disabled: false,
    });
    id
}

/// Add a hidden Try Again layer with a message and a "Try Again" button wired
/// to hide the layer, and point the question's `try_again_layer` at it.
pub(super) fn add_try_again_layer(slide: &mut Slide, theme: &Theme, slide_size: Size) -> String {
    let text_frame = feedback_text_frame(slide_size, slide.question.as_ref());
    let button_w = 160.0_f32.min(text_frame.w.max(80.0));
    let button_h = 44.0;
    let slide_h = slide_size.h.max(1) as f32;
    let button_y = (text_frame.y + text_frame.h + 12.0).min((slide_h - button_h - 16.0).max(0.0));
    let button_frame = Rect {
        x: text_frame.x,
        y: button_y,
        w: button_w,
        h: button_h,
    };
    let layer_id = fresh_id("try_again", slide.local_ids());
    let text_id = fresh_id("try_again_text", slide.local_ids());
    let button_id = fresh_id("try_again_button", slide.local_ids());
    let objects = vec![
        Object {
            former_group: None,
            button_set: None,
            id: text_id,
            name: "Try Again feedback".to_owned(),
            kind: ObjectKind::Text {
                text: "Not quite — give it another try.".to_owned(),
                style: coursecraft_course::TextStyle {
                    size: 28.0,
                    bold: true,
                    color: theme.text.clone(),
                    ..coursecraft_course::TextStyle::default()
                },
                runs: Vec::new(),
                paragraphs: Vec::new(),
                autofit: Autofit::None,
                text_style: None,
                outline: None,
                point_text: false,
            },
            frame: text_frame,
            timing: Timing::default(),
            states: Vec::new(),
            initial_state: "normal".into(),
            state_transition_ms: 0,
            entrance: None,
            exit: None,
            motion_paths: Vec::new(),
            emphasis: Vec::new(),
            focus_order: None,
            decorative: false,
            description: None,
            group: None,
            panel: None,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            opacity: 1.0,
            shadow: None,
            glow: None,
            drag: None,
            locked: false,
            editor_hidden: false,
            placeholder: None,
        },
        results_button(
            button_id.clone(),
            "Try Again",
            theme.accent.clone(),
            button_frame,
        ),
    ];
    let triggers = vec![Trigger {
        when: Event::Click { object: button_id },
        action: Action::HideLayer { layer: None },
        condition: None,
        disabled: false,
    }];
    slide.layers.push(Layer {
        id: layer_id.clone(),
        name: "Try Again".to_owned(),
        duration_ms: 5000,
        objects,
        triggers,
        hide_other_layers: true,
        pause_base_timeline: false,
        prevent_base_clicks: true,
        hide_base_objects: false,
        hidden_base_objects: Vec::new(),
        hide_when_timeline_ends: false,
        allow_seek: SeekMode::Auto,
        revisit: RevisitMode::Auto,
        cue_points: Vec::new(),
        groups: Vec::new(),
        presentation: LayerPresentation::Standard,
        dialog_label: None,
        dialog_description: None,
    });
    if let Some(question) = slide.question.as_mut() {
        question.try_again_layer = Some(layer_id.clone());
    }
    layer_id
}

pub(super) fn question_add_feedback_layers(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.add_feedback_layers";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let theme = s.course.theme.clone();
    let slide_size = s.course.slide_size;
    let slide = slide_mut(s, &sid)?;
    if slide.question.is_none() {
        return Err(EngineError::NotFound(format!(
            "slide {sid:?} has no question"
        )));
    }
    let (correct, incorrect) = add_feedback_layers(slide, &theme, slide_size);
    super::feedback_layouts::fill_generated(
        s,
        &sid,
        &[FeedbackKind::Correct, FeedbackKind::Incorrect],
    )?;
    keep_valid(s, was_valid)?;
    Ok(json!({ "correct": correct, "incorrect": incorrect }))
}

/// Set a question's feedback mode (`by_question`, `by_choice` or `none`) in one
/// undo step. A mode that needs the correct and incorrect layers first points the
/// question at them (reconnecting an existing layer with the generated name when
/// nothing points at it, creating a missing one otherwise, and reconnecting a
/// `Try Again` layer by name the same way), so switching to None and back keeps
/// the author's layers. Layers are never deleted.
pub(super) fn question_set_feedback_mode(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_feedback_mode";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let mode_name: String = req(C, p, "mode")?;
    let mode = match mode_name.as_str() {
        "by_question" => coursecraft_course::FeedbackMode::ByQuestion,
        "by_choice" => coursecraft_course::FeedbackMode::ByChoice,
        "none" => coursecraft_course::FeedbackMode::None,
        _ => {
            return Err(EngineError::Invalid(format!(
                "\"mode\" must be \"by_question\", \"by_choice\" or \"none\", found {mode_name:?}"
            )));
        }
    };
    let theme = s.course.theme.clone();
    let slide_size = s.course.slide_size;
    let slide = slide_mut(s, &sid)?;
    let Some(question) = slide.question.as_ref() else {
        return Err(EngineError::NotFound(format!(
            "slide {sid:?} has no question"
        )));
    };
    if mode == coursecraft_course::FeedbackMode::ByChoice && !question.takes_choice_feedback() {
        return Err(EngineError::Invalid(
            "feedback by choice is only for multiple choice and true/false questions".into(),
        ));
    }
    let mut created: Vec<FeedbackKind> = Vec::new();
    let (correct, incorrect) = if mode == coursecraft_course::FeedbackMode::None {
        (String::new(), String::new())
    } else {
        let (correct, incorrect, made) =
            coursecraft_course::scaffold::ensure_feedback_layers(slide, &theme, slide_size);
        created = made;
        // Reconnect a Try Again layer left behind by feedback None, by its
        // generated name, when nothing points at it.
        let try_again = slide
            .question
            .as_ref()
            .and_then(|q| q.try_again_layer.clone());
        if try_again.is_none()
            && let Some(q) = slide.question.as_ref()
        {
            let mut referenced: BTreeSet<String> = BTreeSet::new();
            for reference in [
                q.correct_layer.as_ref(),
                q.incorrect_layer.as_ref(),
                q.try_again_layer.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                referenced.insert(reference.clone());
            }
            for choice in &q.choices {
                if let Some(layer) = &choice.feedback_layer {
                    referenced.insert(layer.clone());
                }
            }
            let orphan = slide
                .layers
                .iter()
                .find(|l| {
                    l.name.trim().eq_ignore_ascii_case("Try Again") && !referenced.contains(&l.id)
                })
                .map(|l| l.id.clone());
            if let Some(id) = orphan
                && let Some(q) = slide.question.as_mut()
            {
                q.try_again_layer = Some(id);
            }
        }
        (correct, incorrect)
    };
    if let Some(q) = slide.question.as_mut() {
        q.set_feedback_mode(mode);
    }
    if !created.is_empty() {
        super::feedback_layouts::fill_generated(s, &sid, &created)?;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({
        "mode": mode_name,
        "correct": correct,
        "incorrect": incorrect,
    }))
}

pub(super) fn question_add_try_again_layer(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.add_try_again_layer";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let theme = s.course.theme.clone();
    let slide_size = s.course.slide_size;
    let slide = slide_mut(s, &sid)?;
    if slide.question.is_none() {
        return Err(EngineError::NotFound(format!(
            "slide {sid:?} has no question"
        )));
    }
    let layer = add_try_again_layer(slide, &theme, slide_size);
    super::feedback_layouts::fill_generated(s, &sid, &[FeedbackKind::TryAgain])?;
    keep_valid(s, was_valid)?;
    Ok(json!({ "layer": layer }))
}

/// The condition a new freeform question starts with: the first user variable
/// (if any) compared with zero, else the built-in score percent.
pub(super) fn freeform_default_condition(course: &Course) -> Condition {
    match course.variables.first() {
        Some(v) => match &v.value {
            Value::Bool(_) => Condition::Compare {
                variable: v.name.clone(),
                op: CmpOp::Eq,
                value: Value::Bool(true).into(),
            },
            Value::Number(_) => Condition::Compare {
                variable: v.name.clone(),
                op: CmpOp::Ge,
                value: Value::Number(0.0).into(),
            },
            Value::Text(_) => Condition::Compare {
                variable: v.name.clone(),
                op: CmpOp::Eq,
                value: Value::Text(String::new()).into(),
            },
        },
        None => Condition::Compare {
            variable: "Course.ScorePercent".to_owned(),
            op: CmpOp::Ge,
            value: Value::Number(0.0).into(),
        },
    }
}

/// Put `text` in the first text object of `layer`, when the layer has one.
fn set_layer_feedback_text(slide: &mut Slide, layer: Option<&str>, text: &str) {
    let Some(layer) = layer else { return };
    let Some(object) = slide
        .layers
        .iter_mut()
        .find(|l| l.id == layer)
        .and_then(|l| {
            l.objects
                .iter_mut()
                .find(|o| matches!(o.kind, ObjectKind::Text { .. }))
        })
    else {
        return;
    };
    if let ObjectKind::Text {
        text: shown, runs, ..
    } = &mut object.kind
    {
        *shown = text.to_owned();
        runs.clear();
    }
}

pub(super) fn question_insert(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.insert";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let kind: QuestionKind = opt(C, p, "kind")?.unwrap_or(QuestionKind::MultipleChoice);
    let correct_feedback: Option<String> = match opt::<String>(C, p, "correct_feedback")? {
        Some(feedback) => Some(text(C, feedback, "correct_feedback")?),
        None => None,
    };
    let incorrect_feedback: Option<String> = match opt::<String>(C, p, "incorrect_feedback")? {
        Some(feedback) => Some(text(C, feedback, "incorrect_feedback")?),
        None => None,
    };
    let follow = super::slide::TitleFollowBefore::capture(&s.course, &sid);
    let prompt: Option<String> = opt(C, p, "prompt")?;
    let freeform_default = freeform_default_condition(&s.course);
    let theme = s.course.theme.clone();
    let slide_size = s.course.slide_size;

    let slide = slide_mut(s, &sid)?;
    if slide.question.is_some() {
        return Err(EngineError::Invalid(format!(
            "slide {sid:?} already has a question"
        )));
    }
    ensure_question_support(slide, kind, &theme);
    let mut question = default_multiple_choice_question();
    let excluded = drag_excluded(slide);
    apply_question_kind(&slide.objects, &excluded, &mut question, kind)?;
    if kind == QuestionKind::Freeform {
        question.correct_when = Some(freeform_default);
    }
    let custom = prompt.is_some() && prompt.as_ref() != Some(&question.prompt);
    if let Some(prompt) = prompt {
        question.prompt = text(C, prompt, "prompt")?;
    }
    slide.question = Some(question);
    super::slide::apply_layout_to_question(&mut s.course, &sid, false, true);
    if custom && let Some(follow) = follow {
        follow.apply_source(&mut s.course, &sid);
    }
    let slide = slide_mut(s, &sid)?;
    add_feedback_layers(slide, &theme, slide_size);
    let button = add_submit_button(slide, &theme, slide_size);
    super::feedback_layouts::fill_generated(
        s,
        &sid,
        &[FeedbackKind::Correct, FeedbackKind::Incorrect],
    )?;
    // Drafted feedback text lands in the generated layers' first text
    // objects, whatever ids the layout copy minted for them.
    if correct_feedback.is_some() || incorrect_feedback.is_some() {
        let (correct_layer, incorrect_layer) = {
            let slide = slide_mut(s, &sid)?;
            let question = slide.question.as_ref();
            (
                question.and_then(|q| q.correct_layer.clone()),
                question.and_then(|q| q.incorrect_layer.clone()),
            )
        };
        let slide = slide_mut(s, &sid)?;
        if let Some(feedback) = &correct_feedback {
            set_layer_feedback_text(slide, correct_layer.as_deref(), feedback);
        }
        if let Some(feedback) = &incorrect_feedback {
            set_layer_feedback_text(slide, incorrect_layer.as_deref(), feedback);
        }
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "button": button }))
}

pub(super) fn question_add_submit_button(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.add_submit_button";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let theme = s.course.theme.clone();
    let slide_size = s.course.slide_size;
    let slide = slide_mut(s, &sid)?;
    if slide.question.is_none() {
        return Err(EngineError::NotFound(format!(
            "slide {sid:?} has no question"
        )));
    }
    let button = add_submit_button(slide, &theme, slide_size);
    keep_valid(s, was_valid)?;
    Ok(json!({ "button": button }))
}

pub(super) fn question_set(s: &mut Session, p: &Json) -> Result<Json> {
    let was_valid = s.is_playable();
    let sid: String = req("question.set", p, "slide")?;
    let question: Question = req("question.set", p, "question")?;
    let follow = super::slide::TitleFollowBefore::capture(&s.course, &sid);
    let creating = slide_mut(s, &sid)?.question.is_none();
    let slide = slide_mut(s, &sid)?;
    slide.question = Some(question);
    let graded = slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .any(|t| t.action == Action::SubmitQuestion);
    if !graded {
        slide.triggers.push(Trigger {
            action: Action::SubmitQuestion,
            when: Event::Submit,
            condition: None,
            disabled: false,
        });
    }
    if creating {
        super::slide::apply_layout_to_question(&mut s.course, &sid, false, true);
    }
    if let Some(follow) = follow {
        follow.apply_source(&mut s.course, &sid);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

fn question_of<'a>(s: &'a mut Session, sid: &str) -> Result<&'a mut Question> {
    let slide = slide_mut(s, sid)?;
    slide
        .question
        .as_mut()
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} has no question")))
}

fn require_kind(q: &Question, kind: QuestionKind, cmd: &str) -> Result<()> {
    if q.kind == kind {
        Ok(())
    } else {
        Err(bad(cmd, format!("{cmd} does not apply to this question")))
    }
}

fn index_of(cmd: &str, p: &Json, len: usize) -> Result<usize> {
    let raw: u64 = req(cmd, p, "index")?;
    let idx = usize::try_from(raw).map_err(|_| bad(cmd, "`index` is out of range"))?;
    if idx >= len {
        return Err(bad(cmd, "`index` is out of range"));
    }
    Ok(idx)
}

fn dest_index(cmd: &str, p: &Json, len: usize) -> Result<usize> {
    let raw: u64 = req(cmd, p, "to")?;
    let idx = usize::try_from(raw).map_err(|_| bad(cmd, "`to` is out of range"))?;
    if idx >= len {
        return Err(bad(cmd, "`to` is out of range"));
    }
    Ok(idx)
}

fn base_object<'a>(slide: &'a Slide, id: &str) -> Option<&'a Object> {
    match slide.object(id) {
        Some((object, None)) => Some(object),
        _ => None,
    }
}

pub(super) fn move_to<T>(items: &mut Vec<T>, from: usize, to: usize) {
    if from >= items.len() || to >= items.len() {
        return;
    }
    let item = items.remove(from);
    let dest = to.min(items.len());
    items.insert(dest, item);
}

pub(super) fn question_set_kind(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_kind";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let kind: QuestionKind = req(C, p, "kind")?;
    let freeform_default = freeform_default_condition(&s.course);
    let theme = s.course.theme.clone();
    let slide = slide_mut(s, &sid)?;
    let switching_to_drag = slide
        .question
        .as_ref()
        .is_some_and(|q| q.kind != kind && kind == QuestionKind::DragDrop);
    if switching_to_drag {
        // Without two objects that can be dragged or dropped on, add the same
        // placeholders a new drag-and-drop question starts with.
        let excluded = drag_excluded(slide);
        let free = slide
            .objects
            .iter()
            .filter(|o| !excluded.contains(&o.id))
            .count();
        if free < 2 {
            ensure_question_support(slide, kind, &theme);
        }
    }
    let excluded = drag_excluded(slide);
    let q = slide
        .question
        .as_mut()
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} has no question")))?;
    apply_question_kind(&slide.objects, &excluded, q, kind)?;
    if kind == QuestionKind::Freeform {
        q.correct_when = Some(freeform_default);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_add_accepted(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.add_accepted";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let value = match opt::<String>(C, p, "text")? {
        Some(t) => text(C, t, "text")?,
        None => "answer".to_owned(),
    };
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::FillIn, C)?;
        q.accepted.push(value);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_remove_accepted(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.remove_accepted";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::FillIn, C)?;
        let idx = index_of(C, p, q.accepted.len())?;
        q.accepted.remove(idx);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_update_accepted(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.update_accepted";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let value = text(C, req(C, p, "text")?, "text")?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::FillIn, C)?;
        let idx = index_of(C, p, q.accepted.len())?;
        if let Some(slot) = q.accepted.get_mut(idx) {
            *slot = value;
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_set_case_sensitive(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_case_sensitive";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let flag: bool = req(C, p, "case_sensitive")?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::FillIn, C)?;
        q.case_sensitive = flag;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// A numeric accepted answer from command params, checked before it can
/// reach the course: finite numbers, an upper bound only (and always) for
/// `between`, and its lower bound no greater than the upper.
fn numeric_answer_from(
    cmd: &str,
    condition: NumericCondition,
    value: f64,
    upper: Option<f64>,
) -> Result<NumericAnswer> {
    if !value.is_finite() {
        return Err(bad(cmd, "`value` must be a finite number"));
    }
    let upper = match condition {
        NumericCondition::Between => {
            let upper = upper.unwrap_or(value);
            if !upper.is_finite() {
                return Err(bad(cmd, "`upper` must be a finite number"));
            }
            if value > upper {
                return Err(bad(
                    cmd,
                    "a between answer needs `value` no greater than `upper`",
                ));
            }
            Some(upper)
        }
        _ => {
            if upper.is_some() {
                return Err(bad(cmd, "`upper` is only allowed for a between answer"));
            }
            None
        }
    };
    Ok(NumericAnswer {
        condition,
        value,
        upper,
    })
}

pub(super) fn question_add_numeric_answer(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.add_numeric_answer";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let condition: NumericCondition = opt(C, p, "condition")?.unwrap_or(NumericCondition::EqualTo);
    let value: f64 = opt(C, p, "value")?.unwrap_or(0.0);
    let upper: Option<f64> = opt(C, p, "upper")?;
    let answer = numeric_answer_from(C, condition, value, upper)?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::Numeric, C)?;
        if q.numeric_answers.len() >= 50 {
            return Err(bad(C, "numeric questions take at most 50 accepted answers"));
        }
        q.numeric_answers.push(answer);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_remove_numeric_answer(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.remove_numeric_answer";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::Numeric, C)?;
        let idx = index_of(C, p, q.numeric_answers.len())?;
        if q.numeric_answers.len() <= 1 {
            return Err(bad(C, "numeric needs at least one accepted answer"));
        }
        q.numeric_answers.remove(idx);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_update_numeric_answer(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.update_numeric_answer";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let condition: Option<NumericCondition> = opt(C, p, "condition")?;
    let value: Option<f64> = opt(C, p, "value")?;
    let upper: Option<f64> = opt(C, p, "upper")?;
    if condition.is_none() && value.is_none() && upper.is_none() {
        return Err(bad(
            C,
            "give `condition`, `value`, `upper`, or some of them",
        ));
    }
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::Numeric, C)?;
        let idx = index_of(C, p, q.numeric_answers.len())?;
        let Some(current) = q.numeric_answers.get(idx).copied() else {
            return Err(bad(C, "`index` is out of range"));
        };
        let merged_condition = condition.unwrap_or(current.condition);
        let merged_value = value.unwrap_or(current.value);
        // Changing away from `between` drops the upper bound; changing to it
        // without one starts from the value itself.
        let merged_upper = if merged_condition == NumericCondition::Between {
            upper.or(current.upper).or(Some(merged_value))
        } else {
            // Forward a caller-supplied `upper` so `numeric_answer_from`
            // refuses it for a non-between answer; switching away from
            // `between` without one (`upper` is `None`) still clears it.
            upper
        };
        let answer = numeric_answer_from(C, merged_condition, merged_value, merged_upper)?;
        if let Some(slot) = q.numeric_answers.get_mut(idx) {
            *slot = answer;
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Byte range (braces included) of the `index`th blank in a word bank
/// sentence, or `None` when there is no such blank.
fn word_bank_blank_span(text: &str, index: usize) -> Option<(usize, usize)> {
    let mut seen = 0usize;
    let mut rest_start = 0usize;
    loop {
        let rest = text.get(rest_start..)?;
        let open = rest.find('{')? + rest_start;
        let close = text.get(open + 1..)?.find('}')? + open + 1;
        if seen == index {
            return Some((open, close + 1));
        }
        seen += 1;
        rest_start = close + 1;
    }
}

/// A word bank word from command params: trimmed, non-empty, and without
/// braces (a brace would read as a blank).
fn word_bank_word(cmd: &str, word: String) -> Result<String> {
    let word = text(cmd, word, "word")?.trim().to_owned();
    if word.is_empty() {
        return Err(bad(cmd, "`word` must not be empty"));
    }
    if word.contains(['{', '}']) {
        return Err(bad(cmd, "`word` must not contain braces"));
    }
    Ok(word)
}

pub(super) fn question_set_word_bank_text(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_word_bank_text";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let value: String = req(C, p, "text")?;
    if value.chars().count() > 4000 {
        return Err(bad(C, "`text` must be at most 4000 characters"));
    }
    if let Err(problem) = coursecraft_course::word_bank_segments(&value) {
        return Err(bad(C, format!("`text`: {problem}")));
    }
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::WordBank, C)?;
        q.word_bank_text = value;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_insert_word_bank_blank(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.insert_word_bank_blank";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let word = match opt::<String>(C, p, "word")? {
        Some(w) => word_bank_word(C, w)?,
        None => "word".to_owned(),
    };
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::WordBank, C)?;
        let blanks = q.word_bank_blanks().len();
        if blanks >= 20 {
            return Err(bad(C, "word_bank questions take at most 20 blanks"));
        }
        if blanks.saturating_add(q.word_bank_distractors.len()) >= 40 {
            return Err(bad(C, "a word_bank bank takes at most 40 words in all"));
        }
        if q.word_bank_text.is_empty() || q.word_bank_text.ends_with(char::is_whitespace) {
            q.word_bank_text.push_str(&format!("{{{word}}}"));
        } else {
            q.word_bank_text.push_str(&format!(" {{{word}}}"));
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_update_word_bank_blank(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.update_word_bank_blank";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let word = word_bank_word(C, req(C, p, "word")?)?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::WordBank, C)?;
        let idx = index_of(C, p, q.word_bank_blanks().len())?;
        let Some((open, close)) = word_bank_blank_span(&q.word_bank_text, idx) else {
            return Err(bad(C, "`index` is out of range"));
        };
        q.word_bank_text = format!(
            "{}{{{}}}{}",
            &q.word_bank_text[..open],
            word,
            &q.word_bank_text[close..]
        );
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_remove_word_bank_blank(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.remove_word_bank_blank";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::WordBank, C)?;
        let blanks = q.word_bank_blanks().len();
        let idx = index_of(C, p, blanks)?;
        if blanks <= 1 {
            return Err(bad(C, "word_bank needs at least one blank"));
        }
        let Some((open, close)) = word_bank_blank_span(&q.word_bank_text, idx) else {
            return Err(bad(C, "`index` is out of range"));
        };
        // Removing a blank unwraps its braces: the word stays as plain
        // sentence text.
        let word = q.word_bank_text[open + 1..close - 1].trim().to_owned();
        let mut text = q.word_bank_text.clone();
        text.replace_range(open..close, &word);
        q.word_bank_text = text;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_add_word_bank_distractor(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.add_word_bank_distractor";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let word = match opt::<String>(C, p, "word")? {
        Some(w) => word_bank_word(C, w)?,
        None => "word".to_owned(),
    };
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::WordBank, C)?;
        if q.word_bank_words().len() >= 40 {
            return Err(bad(C, "a word_bank bank takes at most 40 words"));
        }
        q.word_bank_distractors.push(word);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_update_word_bank_distractor(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.update_word_bank_distractor";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let word = word_bank_word(C, req(C, p, "word")?)?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::WordBank, C)?;
        let idx = index_of(C, p, q.word_bank_distractors.len())?;
        if let Some(slot) = q.word_bank_distractors.get_mut(idx) {
            *slot = word;
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_remove_word_bank_distractor(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.remove_word_bank_distractor";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::WordBank, C)?;
        let idx = index_of(C, p, q.word_bank_distractors.len())?;
        q.word_bank_distractors.remove(idx);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_set_word_bank_reuse(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_word_bank_reuse";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let reuse: bool = req(C, p, "reuse")?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::WordBank, C)?;
        q.word_bank_reuse = reuse;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_add_pair(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.add_pair";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let left = match opt::<String>(C, p, "left")? {
        Some(v) => text(C, v, "left")?,
        None => "Left".to_owned(),
    };
    let right = match opt::<String>(C, p, "right")? {
        Some(v) => text(C, v, "right")?,
        None => "Right".to_owned(),
    };
    let id = {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::Matching, C)?;
        let id = fresh_id("p", q.pairs.iter().map(|pair| pair.id.as_str()));
        q.pairs.push(MatchPair {
            id: id.clone(),
            left,
            right,
        });
        id
    };
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

pub(super) fn question_remove_pair(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.remove_pair";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let id: String = req(C, p, "id")?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::Matching, C)?;
        let Some(pos) = q.pairs.iter().position(|pair| pair.id == id) else {
            return Err(EngineError::NotFound(format!("pair {id:?} does not exist")));
        };
        q.pairs.remove(pos);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_update_pair(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.update_pair";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let id: String = req(C, p, "id")?;
    let left: Option<String> = opt(C, p, "left")?;
    let right: Option<String> = opt(C, p, "right")?;
    if left.is_none() && right.is_none() {
        return Err(bad(C, "missing `left` or `right`"));
    }
    let left = left.map(|v| text(C, v, "left")).transpose()?;
    let right = right.map(|v| text(C, v, "right")).transpose()?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::Matching, C)?;
        let Some(pair) = q.pairs.iter_mut().find(|pair| pair.id == id) else {
            return Err(EngineError::NotFound(format!("pair {id:?} does not exist")));
        };
        if let Some(v) = left {
            pair.left = v;
        }
        if let Some(v) = right {
            pair.right = v;
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_reorder_pair(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.reorder_pair";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let id: String = req(C, p, "id")?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::Matching, C)?;
        let to = dest_index(C, p, q.pairs.len())?;
        let Some(from) = q.pairs.iter().position(|pair| pair.id == id) else {
            return Err(EngineError::NotFound(format!("pair {id:?} does not exist")));
        };
        move_to(&mut q.pairs, from, to);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_reorder_sequence(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.reorder_sequence";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let id: String = req(C, p, "id")?;
    {
        let q = question_of(s, &sid)?;
        require_kind(q, QuestionKind::Sequence, C)?;
        let to = dest_index(C, p, q.choices.len())?;
        let Some(from) = q.choices.iter().position(|c| c.id == id) else {
            return Err(EngineError::NotFound(format!(
                "choice {id:?} does not exist"
            )));
        };
        move_to(&mut q.choices, from, to);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// A frame given to a layout command: finite, inside ±100000, with a positive size.
fn layout_frame(cmd: &str, p: &Json, key: &str) -> Result<Option<Rect>> {
    let Some(frame) = opt::<Rect>(cmd, p, key)? else {
        return Ok(None);
    };
    let coord = |v: f32| v.is_finite() && (-100_000.0..=100_000.0).contains(&v);
    let extent = |v: f32| v.is_finite() && v > 0.0 && v <= 100_000.0;
    if !coord(frame.x) || !coord(frame.y) || !extent(frame.w) || !extent(frame.h) {
        return Err(bad(
            cmd,
            format!("`{key}` must be finite, within ±100000, and have a width and height above 0"),
        ));
    }
    Ok(Some(frame))
}

fn require_placeable(q: &Question, cmd: &str) -> Result<()> {
    if coursecraft_course::question_layout::kind_has_placeable_choices(q.kind) {
        Ok(())
    } else {
        Err(bad(
            cmd,
            format!(
                "{cmd} only applies to multiple choice, multiple response, true/false and likert questions"
            ),
        ))
    }
}

pub(super) fn question_set_choice_frame(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_choice_frame";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let id: String = req(C, p, "choice")?;
    let frame = layout_frame(C, p, "frame")?;
    {
        let q = question_of(s, &sid)?;
        require_placeable(q, C)?;
        let Some(choice) = q.choices.iter_mut().find(|c| c.id == id) else {
            return Err(EngineError::NotFound(format!(
                "choice {id:?} does not exist"
            )));
        };
        choice.frame = frame;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_set_choice_picture(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_choice_picture";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let id: String = req(C, p, "choice")?;
    if p.get("src").is_none() {
        return Err(bad(C, "`src` is required: a media path, or null to clear"));
    }
    let src: Option<String> = opt(C, p, "src")?;
    let alt: Option<String> = opt(C, p, "alt")?;
    let picture = match src {
        None => {
            if alt.is_some() {
                return Err(bad(C, "`alt` needs a `src`"));
            }
            None
        }
        Some(src) => {
            if src.trim().is_empty() || !coursecraft_course::is_safe_media_path(&src) {
                return Err(bad(C, "`src` is not a safe relative media path"));
            }
            if !coursecraft_course::is_image_src(&src) {
                return Err(bad(C, "`src` must be an image file"));
            }
            let alt = alt.unwrap_or_default();
            if alt.len() > coursecraft_course::CHOICE_PICTURE_MAX_ALT {
                return Err(bad(
                    C,
                    format!(
                        "`alt` is longer than {} bytes",
                        coursecraft_course::CHOICE_PICTURE_MAX_ALT
                    ),
                ));
            }
            Some(coursecraft_course::ChoicePicture { src, alt })
        }
    };
    {
        let q = question_of(s, &sid)?;
        require_placeable(q, C)?;
        let Some(choice) = q.choices.iter_mut().find(|c| c.id == id) else {
            return Err(EngineError::NotFound(format!(
                "choice {id:?} does not exist"
            )));
        };
        choice.picture = picture;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_set_prompt_frame(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_prompt_frame";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let frame = layout_frame(C, p, "frame")?;
    {
        let q = question_of(s, &sid)?;
        require_placeable(q, C)?;
        q.prompt_frame = frame;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_set_choice_object(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_choice_object";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let id: String = req(C, p, "choice")?;
    let object: Option<String> = opt(C, p, "object")?;
    {
        let slide = slide_mut(s, &sid)?;
        if let Some(object) = &object {
            match slide.object(object) {
                Some((o, None))
                    if matches!(o.kind, ObjectKind::Text { .. } | ObjectKind::Button { .. }) => {}
                Some(_) => {
                    return Err(bad(
                        C,
                        format!("object {object:?} must be a base-layer text or button object"),
                    ));
                }
                None => {
                    return Err(EngineError::NotFound(format!(
                        "object {object:?} is not on slide {sid:?}"
                    )));
                }
            }
        }
        let q = slide
            .question
            .as_mut()
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} has no question")))?;
        require_placeable(q, C)?;
        let Some(choice) = q.choices.iter_mut().find(|c| c.id == id) else {
            return Err(EngineError::NotFound(format!(
                "choice {id:?} does not exist"
            )));
        };
        choice.object = object;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_reset_layout(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.reset_layout";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    {
        let q = question_of(s, &sid)?;
        q.prompt_frame = None;
        for choice in &mut q.choices {
            choice.frame = None;
            choice.object = None;
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_set_hotspot_image(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_hotspot_image";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let image: String = req(C, p, "image")?;
    let slide = slide_mut(s, &sid)?;
    let obj = base_object(slide, &image)
        .ok_or_else(|| bad(C, format!("image {image:?} must name a base-layer object")))?;
    if !matches!(obj.kind, ObjectKind::Image { .. }) {
        return Err(bad(C, format!("object {image:?} is not an image")));
    }
    let q = slide
        .question
        .as_mut()
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} has no question")))?;
    require_kind(q, QuestionKind::Hotspot, C)?;
    q.hotspot_image = Some(image);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_add_region(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.add_region";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let shape = opt::<HotspotShape>(C, p, "shape")?.unwrap_or(HotspotShape::Rect);
    let slide_size = s.course.slide_size;
    let slide = slide_mut(s, &sid)?;
    let (default_x, default_y) = if let Some(q) = &slide.question
        && let Some(ref img_id) = q.hotspot_image
        && let Some(img) = base_object(slide, img_id)
    {
        let cx = img.frame.x + img.frame.w * 0.5;
        let cy = img.frame.y + img.frame.h * 0.5;
        ((cx - 60.0).max(0.0), (cy - 40.0).max(0.0))
    } else {
        (
            ((slide_size.w as f32) * 0.5 - 60.0).max(0.0),
            ((slide_size.h as f32) * 0.5 - 40.0).max(0.0),
        )
    };
    let x = opt::<f32>(C, p, "x")?.unwrap_or(default_x);
    let y = opt::<f32>(C, p, "y")?.unwrap_or(default_y);
    let w = opt::<f32>(C, p, "w")?.unwrap_or(120.0);
    let h = opt::<f32>(C, p, "h")?.unwrap_or(80.0);

    if !x.is_finite()
        || !y.is_finite()
        || !w.is_finite()
        || !h.is_finite()
        || x < -100_000.0
        || x > 100_000.0
        || y < -100_000.0
        || y > 100_000.0
        || w <= 0.0
        || w > 100_000.0
        || h <= 0.0
        || h > 100_000.0
    {
        return Err(bad(C, "invalid coordinates or dimensions"));
    }

    let q = slide
        .question
        .as_mut()
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} has no question")))?;
    require_kind(q, QuestionKind::Hotspot, C)?;
    if q.regions.len() >= 20 {
        return Err(bad(C, "cannot exceed 20 regions"));
    }
    let correct = opt::<bool>(C, p, "correct")?
        .unwrap_or(q.regions.is_empty() || !q.regions.iter().any(|r| r.correct));
    let label = opt::<String>(C, p, "label")?
        .map(|value| normalize_region_label(&value))
        .unwrap_or_default();
    let id = fresh_id("r", q.regions.iter().map(|r| r.id.as_str()));
    q.regions.push(HotspotRegion {
        id: id.clone(),
        shape,
        x,
        y,
        w,
        h,
        correct,
        label,
    });
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

pub(super) fn question_update_region(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.update_region";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let id: String = req(C, p, "id")?;
    let shape: Option<HotspotShape> = opt(C, p, "shape")?;
    let x: Option<f32> = opt(C, p, "x")?;
    let y: Option<f32> = opt(C, p, "y")?;
    let w: Option<f32> = opt(C, p, "w")?;
    let h: Option<f32> = opt(C, p, "h")?;
    let correct: Option<bool> = opt(C, p, "correct")?;
    let label: Option<String> = opt(C, p, "label")?;

    for v in [&x, &y].into_iter().flatten() {
        if !v.is_finite() || *v < -100_000.0 || *v > 100_000.0 {
            return Err(bad(C, "coordinate out of range or not finite"));
        }
    }
    for v in [&w, &h].into_iter().flatten() {
        if !v.is_finite() || *v <= 0.0 || *v > 100_000.0 {
            return Err(bad(C, "dimension must be > 0 and <= 100000"));
        }
    }

    let q = question_of(s, &sid)?;
    require_kind(q, QuestionKind::Hotspot, C)?;
    let Some(pos) = q.regions.iter().position(|r| r.id == id) else {
        return Err(EngineError::NotFound(format!(
            "region {id:?} does not exist"
        )));
    };
    if correct == Some(false)
        && q.regions[pos].correct
        && q.regions.iter().filter(|r| r.correct).count() <= 1
    {
        return Err(bad(C, "hotspot needs at least one correct region"));
    }
    let region = &mut q.regions[pos];
    if let Some(sh) = shape {
        region.shape = sh;
    }
    if let Some(v) = x {
        region.x = v;
    }
    if let Some(v) = y {
        region.y = v;
    }
    if let Some(v) = w {
        region.w = v;
    }
    if let Some(v) = h {
        region.h = v;
    }
    if let Some(c) = correct {
        region.correct = c;
    }
    if let Some(value) = label {
        region.label = normalize_region_label(&value);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

fn normalize_region_label(label: &str) -> String {
    label.trim().chars().take(200).collect()
}

pub(super) fn question_remove_region(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.remove_region";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let id: String = req(C, p, "id")?;
    let q = question_of(s, &sid)?;
    require_kind(q, QuestionKind::Hotspot, C)?;
    if q.regions.len() <= 1 {
        return Err(bad(C, "hotspot needs at least one region"));
    }
    let Some(pos) = q.regions.iter().position(|r| r.id == id) else {
        return Err(EngineError::NotFound(format!(
            "region {id:?} does not exist"
        )));
    };
    if q.regions[pos].correct && q.regions.iter().filter(|r| r.correct).count() <= 1 {
        return Err(bad(C, "cannot remove the only correct region"));
    }
    q.regions.remove(pos);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_set_markers(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_markers";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let markers: Option<u32> = opt(C, p, "markers")?;
    let require_all_regions: Option<bool> = opt(C, p, "require_all_regions")?;
    if markers.is_none() && require_all_regions.is_none() {
        return Err(bad(C, "give markers, require_all_regions, or both"));
    }
    if let Some(markers) = markers
        && !(1..=10).contains(&markers)
    {
        return Err(bad(C, "markers must be between 1 and 10"));
    }
    let q = question_of(s, &sid)?;
    require_kind(q, QuestionKind::Hotspot, C)?;
    if let Some(markers) = markers {
        q.markers = markers;
    }
    if let Some(v) = require_all_regions {
        q.require_all_regions = v;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_add_drag_item(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.add_drag_item";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let item: String = req(C, p, "item")?;
    let target: String = req(C, p, "target")?;
    if item == target {
        return Err(bad(C, "drag item cannot target itself"));
    }
    let slide = slide_mut(s, &sid)?;
    if base_object(slide, &item).is_none() {
        return Err(bad(C, format!("item {item:?} is not a base-layer object")));
    }
    if base_object(slide, &target).is_none() {
        return Err(bad(
            C,
            format!("target {target:?} is not a base-layer object"),
        ));
    }
    let q = slide
        .question
        .as_mut()
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} has no question")))?;
    require_kind(q, QuestionKind::DragDrop, C)?;
    if q.drag_items.len() >= 20 {
        return Err(bad(C, "cannot exceed 20 drag items"));
    }
    if q.drag_items.iter().any(|d| d.item == item) {
        return Err(bad(C, format!("drag item {item:?} already exists")));
    }
    if q.drag_items.iter().any(|d| d.item == target) {
        return Err(bad(C, format!("target {target:?} is a drag item")));
    }
    if q.drop_targets.contains(&item) {
        return Err(bad(C, format!("item {item:?} is already a drop target")));
    }
    if !q.drop_targets.contains(&target) {
        if q.drop_targets.len() >= 20 {
            return Err(bad(C, "cannot exceed 20 drop targets"));
        }
        q.drop_targets.push(target.clone());
    }
    q.drag_items.push(DragItem { item, target });
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_update_drag_item(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.update_drag_item";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let item: String = req(C, p, "item")?;
    let target: String = req(C, p, "target")?;
    // Optional: replace the dragged object with another one.
    let new_item: Option<String> = opt(C, p, "new_item")?;
    let final_item = new_item.clone().unwrap_or_else(|| item.clone());
    if final_item == target {
        return Err(bad(C, "drag item cannot target itself"));
    }
    let slide = slide_mut(s, &sid)?;
    if base_object(slide, &target).is_none() {
        return Err(bad(
            C,
            format!("target {target:?} is not a base-layer object"),
        ));
    }
    if base_object(slide, &final_item).is_none() {
        return Err(bad(
            C,
            format!("item {final_item:?} is not a base-layer object"),
        ));
    }
    if final_item != item && drag_excluded(slide).contains(&final_item) {
        return Err(bad(
            C,
            format!(
                "object {final_item:?} is clickable (or the prompt), so it cannot be a drag item"
            ),
        ));
    }
    let q = slide
        .question
        .as_mut()
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} has no question")))?;
    require_kind(q, QuestionKind::DragDrop, C)?;
    if q.drag_items.iter().any(|d| d.item == target) {
        return Err(bad(C, format!("target {target:?} is a drag item")));
    }
    if final_item != item {
        if q.drag_items.iter().any(|d| d.item == final_item) {
            return Err(bad(C, format!("drag item {final_item:?} already exists")));
        }
        if q.drop_targets.contains(&final_item) {
            return Err(bad(
                C,
                format!("item {final_item:?} is already a drop target"),
            ));
        }
    }
    let Some(drag) = q.drag_items.iter_mut().find(|d| d.item == item) else {
        return Err(EngineError::NotFound(format!(
            "drag item {item:?} does not exist"
        )));
    };
    drag.item = final_item;
    drag.target = target.clone();
    if !q.drop_targets.contains(&target) {
        if q.drop_targets.len() >= 20 {
            return Err(bad(C, "cannot exceed 20 drop targets"));
        }
        q.drop_targets.push(target);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_remove_drag_item(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.remove_drag_item";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let item: String = req(C, p, "item")?;
    let q = question_of(s, &sid)?;
    require_kind(q, QuestionKind::DragDrop, C)?;
    if q.drag_items.len() <= 1 {
        return Err(bad(C, "drag_drop needs at least one drag item"));
    }
    let Some(pos) = q.drag_items.iter().position(|d| d.item == item) else {
        return Err(EngineError::NotFound(format!(
            "drag item {item:?} does not exist"
        )));
    };
    q.drag_items.remove(pos);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_set_drop_targets(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_drop_targets";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let targets: Vec<String> = req(C, p, "targets")?;
    if targets.is_empty() || targets.len() > 20 {
        return Err(bad(C, "drop_targets must have 1 to 20 targets"));
    }
    let mut set = std::collections::BTreeSet::new();
    for t in &targets {
        if !set.insert(t.as_str()) {
            return Err(bad(C, format!("duplicate drop target {t:?}")));
        }
    }
    let slide = slide_mut(s, &sid)?;
    for t in &targets {
        if base_object(slide, t).is_none() {
            return Err(bad(
                C,
                format!("drop target {t:?} is not a base-layer object"),
            ));
        }
    }
    let q = slide
        .question
        .as_mut()
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} has no question")))?;
    require_kind(q, QuestionKind::DragDrop, C)?;
    for d in &q.drag_items {
        if targets.contains(&d.item) {
            return Err(bad(
                C,
                format!(
                    "object {:?} cannot be both drag item and drop target",
                    d.item
                ),
            ));
        }
        if !targets.contains(&d.target) {
            return Err(bad(
                C,
                format!(
                    "target {:?} used by drag item {:?} must be in drop_targets",
                    d.target, d.item
                ),
            ));
        }
    }
    q.drop_targets = targets;
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn question_set_drag_options(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.set_drag_options";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let snap_to_center: Option<bool> = opt(C, p, "snap_to_center")?;
    let return_if_wrong: Option<bool> = opt(C, p, "return_if_wrong")?;
    let one_per_target: Option<bool> = opt(C, p, "one_per_target")?;
    let drop_states_on_submit: Option<bool> = opt(C, p, "drop_states_on_submit")?;

    let q = question_of(s, &sid)?;
    require_kind(q, QuestionKind::DragDrop, C)?;
    if let Some(v) = snap_to_center {
        q.snap_to_center = v;
    }
    if let Some(v) = return_if_wrong {
        q.return_if_wrong = v;
    }
    if let Some(v) = one_per_target {
        q.one_per_target = v;
    }
    if let Some(v) = drop_states_on_submit {
        q.drop_states_on_submit = v;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// True when a trigger only makes sense on a slide that has a question.
///
/// Validation rejects `submit_question` on a slide without a question, and a
/// `submit` event can never fire once the question is gone.
fn trigger_needs_question(t: &Trigger) -> bool {
    t.action == Action::SubmitQuestion || t.when == Event::Submit
}

/// The object id a trigger's event fires from, when the event has one.
fn event_object(event: &Event) -> Option<&str> {
    match event {
        Event::Click { object }
        | Event::DoubleClick { object }
        | Event::ClickOutside { object }
        | Event::HoverStart { object, .. }
        | Event::HoverEnd { object }
        | Event::MediaEnds { object }
        | Event::StateChanges { object, .. }
        | Event::AnimationCompletes { object, .. } => Some(object),
        _ => None,
    }
}

/// Remove a question and everything that cannot exist without it, in one edit:
/// submit triggers, dead submit events, and Submit buttons that have nothing
/// else to do. Layers, feedback layers and all other objects stay.
pub(super) fn question_delete(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "question.delete";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let layouts = [
        s.course.feedback_layout(FeedbackKind::Correct).cloned(),
        s.course.feedback_layout(FeedbackKind::Incorrect).cloned(),
    ];
    let has_title_ph = s
        .course
        .slide(&sid)
        .is_some_and(|slide| s.course.slide_title_placeholder(slide).is_some());
    let slide = slide_mut(s, &sid)?;
    if slide.question.is_none() {
        return Err(EngineError::NotFound(format!(
            "slide {sid:?} has no question"
        )));
    }
    slide.question = None;
    if slide.title_from_slide == Some(true) && !has_title_ph {
        slide.title_from_slide = None;
    }

    // Objects named by submit_question triggers may have been there only to
    // submit. Remember them before the triggers go.
    let mut submit_objects: BTreeSet<String> = BTreeSet::new();
    for trigger in slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.triggers.iter()))
    {
        if trigger.action == Action::SubmitQuestion
            && let Some(object) = event_object(&trigger.when)
        {
            submit_objects.insert(object.to_owned());
        }
    }

    slide.triggers.retain(|t| !trigger_needs_question(t));
    for layer in &mut slide.layers {
        layer.triggers.retain(|t| !trigger_needs_question(t));
    }

    // A button that had a submit_question trigger and now has no trigger (and
    // is not named by any other trigger) was only there to submit.
    let mut lonely_buttons: BTreeSet<String> = BTreeSet::new();
    let all_objects = slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()));
    for object in all_objects {
        if !submit_objects.contains(&object.id) || !matches!(object.kind, ObjectKind::Button { .. })
        {
            continue;
        }
        let referenced = slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.triggers.iter()));
        if !referenced
            .into_iter()
            .any(|t| super::object::trigger_references_target(t, &object.id))
        {
            lonely_buttons.insert(object.id.clone());
        }
    }
    slide
        .objects
        .retain(|object| !lonely_buttons.contains(&object.id));
    for layer in &mut slide.layers {
        layer
            .objects
            .retain(|object| !lonely_buttons.contains(&object.id));
    }

    // Feedback layers made for this question, if nobody edited them or points at them.
    let unused_feedback: Vec<String> = slide
        .layers
        .iter()
        .filter(|layer| is_untouched_feedback_layer(layer, &layouts))
        .map(|layer| layer.id.clone())
        .filter(|id| {
            !slide
                .triggers
                .iter()
                .chain(slide.layers.iter().flat_map(|layer| layer.triggers.iter()))
                .any(|t| {
                    matches!(&t.action, Action::ShowLayer { layer } if layer == id)
                        || matches!(&t.action, Action::HideLayer { layer: Some(layer) } if layer == id)
                        || matches!(
                            &t.when,
                            Event::TimelineStarts { layer: Some(layer) }
                                | Event::TimelineEnds { layer: Some(layer) }
                                | Event::TimelineReaches { layer: Some(layer), .. }
                            if layer == id
                        )
                })
        })
        .collect();
    slide
        .layers
        .retain(|layer| !unused_feedback.contains(&layer.id));

    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// A `Correct` or `Incorrect` layer still exactly as `add_feedback_layers` made it.
///
/// Also a layer made from the course's feedback layout and not changed since (`layouts` holds
/// the Correct and Incorrect layout layers, when the course has them).
fn is_untouched_feedback_layer(layer: &Layer, layouts: &[Option<Layer>; 2]) -> bool {
    let (expected, layout) = match layer.name.as_str() {
        "Correct" => ("Correct!", layouts[0].as_ref()),
        "Incorrect" => ("Not quite.", layouts[1].as_ref()),
        _ => return false,
    };
    if layout.is_some_and(|layout| super::feedback_layouts::same_design(layer, layout)) {
        return true;
    }
    layer.triggers.is_empty()
        && matches!(
            layer.objects.as_slice(),
            [Object { kind: ObjectKind::Text { text, .. }, .. }] if text == expected
        )
}
