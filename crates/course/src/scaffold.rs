//! Question-slide scaffolding: the objects, layers and defaults a new question slide
//! starts with. Pure builders, shared by the editor commands and importers.

use crate::{
    Action, Align, Autofit, Choice, CmpOp, Color, Condition, DragItem, Event, FeedbackKind,
    HotspotRegion, HotspotShape, Layer, LayerPresentation, MatchPair, NumericAnswer,
    NumericCondition, Object, ObjectKind, Question, QuestionKind, Rect, RevisitMode, Scoring,
    SeekMode, ShapeKind, Size, Slide, Theme, Timing, Trigger, VAlign, Value,
};

/// The first `prefix<N>` not in `taken`.
fn fresh_id<'a>(prefix: &str, taken: impl Iterator<Item = &'a str>) -> String {
    let taken: std::collections::BTreeSet<&str> = taken.collect();
    (1u64..)
        .map(|n| format!("{prefix}{n}"))
        .find(|id| !taken.contains(id.as_str()))
        .unwrap_or_else(|| prefix.to_owned())
}

/// The default question `question.insert` starts from, matching the editor's old
/// `insert_question` defaults.
pub fn default_multiple_choice_question() -> Question {
    Question {
        practice: false,
        entrance: None,
        timing: Default::default(),
        kind: QuestionKind::MultipleChoice,
        prompt: "Enter question prompt here".to_owned(),
        choices: vec![
            Choice {
                feedback_layer: None,
                picture: None,
                frame: None,
                object: None,
                id: "a".to_owned(),
                text: "Choice 1".to_owned(),
                correct: true,
                points: 0,
            },
            Choice {
                feedback_layer: None,
                picture: None,
                frame: None,
                object: None,
                id: "b".to_owned(),
                text: "Choice 2".to_owned(),
                correct: false,
                points: 0,
            },
        ],
        points: 10,
        scoring: Scoring::default(),
        attempts: 1,
        shuffle: false,
        correct_layer: None,
        incorrect_layer: None,
        try_again_layer: None,
        accepted: Vec::new(),
        case_sensitive: false,
        numeric_answers: Vec::new(),
        word_bank_text: String::new(),
        word_bank_distractors: Vec::new(),
        word_bank_reuse: false,
        pairs: Vec::new(),
        hotspot_image: None,
        regions: Vec::new(),
        markers: 1,
        require_all_regions: true,
        drag_items: Vec::new(),
        drop_targets: Vec::new(),
        snap_to_center: true,
        return_if_wrong: false,
        one_per_target: true,
        drop_states_on_submit: false,
        correct_when: None,
        frame: None,
        prompt_object: None,
        input_object: None,
        prompt_frame: None,
        layout_prompt_frame: None,
        answers_frame: None,
        prompt_style: None,
        answer_style: None,
    }
}

/// Ids of base-layer objects that must never become a drag item or a drop
/// target: anything that has a click trigger (on the slide or on a layer, so the
/// submit button is always in), and the question's prompt object. A drag item's
/// press starts a drag, so a clickable object would stop working.
#[must_use]
pub fn drag_excluded(slide: &Slide) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    for trigger in slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
    {
        if let Event::Click { object } = &trigger.when {
            out.insert(object.clone());
        }
    }
    if let Some(prompt) = slide
        .question
        .as_ref()
        .and_then(|q| q.prompt_object.as_ref())
    {
        out.insert(prompt.clone());
    }
    // An object that draws an answer's text is clicked to pick that answer.
    if let Some(question) = slide.question.as_ref() {
        out.extend(question.choices.iter().filter_map(|c| c.object.clone()));
    }
    out
}

/// Add the placeholder objects a hotspot or drag-and-drop question needs so the
/// course stays valid before the author picks real content in the panel.
pub fn ensure_question_support(slide: &mut Slide, kind: QuestionKind, theme: &Theme) {
    match kind {
        QuestionKind::Hotspot => {
            let has_image = slide
                .objects
                .iter()
                .any(|object| matches!(object.kind, ObjectKind::Image { .. }));
            if !has_image {
                let id = fresh_id("image", slide.local_ids());
                slide.objects.push(Object {
                    former_group: None,
                    button_set: None,
                    id,
                    name: "Hotspot image".to_owned(),
                    kind: ObjectKind::Image {
                        zoomable: false,
                        adjust: None,
                        reflection: None,
                        soft_edge: None,
                        effect_3d: None,
                        frame: None,
                        src: "placeholder.png".to_owned(),
                        alt: "Choose an image for the hotspot".to_owned(),
                        crop: None,
                        outline: None,
                        shape: None,
                        compression: None,
                    },
                    frame: Rect {
                        x: 240.0,
                        y: 180.0,
                        w: 800.0,
                        h: 360.0,
                    },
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
            }
        }
        QuestionKind::DragDrop => {
            // A same-named object that is the submit control (or has any click
            // trigger) cannot serve as the drag item or target, so it does not count.
            let has_named = |slide: &Slide, name: &str| {
                let excluded = drag_excluded(slide);
                slide
                    .objects
                    .iter()
                    .any(|object| object.name == name && !excluded.contains(&object.id))
            };
            if !has_named(slide, "Drag me") {
                let id = fresh_id("button", slide.local_ids());
                slide.objects.push(Object {
                    former_group: None,
                    button_set: None,
                    id,
                    name: "Drag me".to_owned(),
                    kind: ObjectKind::Button {
                        reflection: None,
                        soft_edge: None,
                        effect_3d: None,
                        icon: None,
                        label: "Drag me".to_owned(),
                        fill: theme.accent.clone(),
                        fill_style: None,
                        style: None,
                        outline: None,
                    },
                    frame: Rect {
                        x: 200.0,
                        y: 240.0,
                        w: 200.0,
                        h: 100.0,
                    },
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
            }
            if !has_named(slide, "Drop target") {
                let target_frame = Rect {
                    x: 560.0,
                    y: 210.0,
                    w: 280.0,
                    h: 160.0,
                };
                let id = fresh_id("shape", slide.local_ids());
                slide.objects.push(Object {
                    former_group: None,
                    button_set: None,
                    id,
                    name: "Drop target".to_owned(),
                    kind: ObjectKind::Shape {
                        reflection: None,
                        soft_edge: None,
                        effect_3d: None,
                        shape: ShapeKind::RoundedRectangle,
                        fill: theme.accent.clone(),
                        fill_style: None,
                        outline: None,
                        text: None,
                        adjust: Vec::new(),
                    },
                    frame: target_frame,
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
                    // A drop target is a control, so it needs an accessible name.
                    description: Some("Drop target".to_owned()),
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
                let label_id = fresh_id("text", slide.local_ids());
                slide.objects.push(Object {
                    former_group: None,
                    button_set: None,
                    id: label_id,
                    name: "Drop target label".to_owned(),
                    kind: ObjectKind::Text {
                        text: "Drop here".to_owned(),
                        style: crate::TextStyle {
                            size: 18.0,
                            bold: true,
                            color: Color("#FFFFFF".to_owned()),
                            align: Align::Center,
                            valign: VAlign::Middle,
                            ..crate::TextStyle::default()
                        },
                        runs: Vec::new(),
                        paragraphs: Vec::new(),
                        autofit: Autofit::None,
                        text_style: None,
                        outline: None,
                        point_text: false,
                    },
                    frame: Rect {
                        x: target_frame.x + 40.0,
                        y: target_frame.y + target_frame.h * 0.5 - 20.0,
                        w: target_frame.w - 80.0,
                        h: 40.0,
                    },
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
            }
        }
        _ => {}
    }
}

fn submit_button_frame(slide_size: Size) -> Rect {
    const MARGIN: f32 = 40.0;
    const W: f32 = 160.0;
    const H: f32 = 48.0;
    let max_x = (slide_size.w as f32 - MARGIN - W).max(0.0);
    let max_y = (slide_size.h as f32 - MARGIN - H).max(0.0);
    Rect {
        x: max_x,
        y: max_y,
        w: W,
        h: H,
    }
}

/// Remove submit-event `submit_question` triggers, which no player control can
/// ever fire, and add a Submit button plus a click trigger that grades the question.
pub fn add_submit_button(slide: &mut Slide, theme: &Theme, slide_size: Size) -> String {
    let is_dead_submit = |trigger: &Trigger| {
        trigger.action == Action::SubmitQuestion && trigger.when == Event::Submit
    };
    slide.triggers.retain(|trigger| !is_dead_submit(trigger));
    for layer in &mut slide.layers {
        layer.triggers.retain(|trigger| !is_dead_submit(trigger));
    }

    let id = fresh_id("button", slide.local_ids());
    slide.objects.push(Object {
        former_group: None,
        button_set: None,
        id: id.clone(),
        name: "Submit".to_owned(),
        kind: ObjectKind::Button {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            icon: None,
            label: "Submit".to_owned(),
            fill: theme.accent.clone(),
            fill_style: None,
            style: None,
            outline: None,
        },
        frame: submit_button_frame(slide_size),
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
        action: Action::SubmitQuestion,
        when: Event::Click { object: id.clone() },
        condition: None,
        disabled: false,
    });
    id
}

/// Where a feedback message can sit without covering the question's response
/// rows. Falls back above the prompt when a tall question leaves no room below.
pub fn feedback_text_frame(slide_size: Size, question: Option<&Question>) -> Rect {
    const MARGIN: f32 = 24.0;
    const ROW_START: f32 = 160.0;
    const ROW_H: f32 = 56.0;
    const ROW_GAP: f32 = 16.0;
    const MIN_H: f32 = 28.0;
    const MIN_GAP: f32 = 4.0;
    let w = (slide_size.w as f32 - 160.0).clamp(1.0, 900.0);
    let slide_h = slide_size.h as f32;
    let below = question.map_or(ROW_START - 20.0, |q| {
        let rows = match q.kind {
            QuestionKind::MultipleChoice
            | QuestionKind::MultipleResponse
            | QuestionKind::TrueFalse
            | QuestionKind::Sequence
            | QuestionKind::Likert => q.choices.len(),
            QuestionKind::FillIn
            | QuestionKind::Numeric
            | QuestionKind::Matching
            | QuestionKind::ShortAnswer
            | QuestionKind::Essay => q.pairs.len().max(1),
            QuestionKind::WordBank => q.word_bank_blanks().len().max(1),
            QuestionKind::Hotspot | QuestionKind::DragDrop => 0,
            QuestionKind::Freeform => 0,
        };
        if rows == 0 {
            ROW_START - 20.0
        } else {
            let available = (slide_h - ROW_START - MARGIN).max(0.0);
            let (row_h, stride) = if (rows as f32) * (ROW_H + ROW_GAP) <= available {
                (ROW_H, ROW_H + ROW_GAP)
            } else {
                let min_stride = MIN_H + MIN_GAP;
                if !available.is_finite() || (rows as f32) * min_stride > available {
                    (MIN_H, min_stride)
                } else {
                    let stride = available / rows as f32;
                    let h = (stride - MIN_GAP).clamp(MIN_H, ROW_H);
                    (h, h + (stride - h).max(0.0))
                }
            };
            ROW_START + stride * (rows.saturating_sub(1)) as f32 + row_h
        }
    });
    let h = 60.0;
    let y = below + 16.0;
    if y + h <= slide_h - MARGIN {
        Rect { x: 80.0, y, w, h }
    } else {
        Rect {
            x: 80.0,
            y: 10.0,
            w,
            h: 40.0,
        }
    }
}

/// One hidden feedback layer named `name` holding `text`, pushed on `slide`.
fn make_feedback_layer(
    slide: &mut Slide,
    theme: &Theme,
    frame: Rect,
    name: &str,
    text: &str,
) -> String {
    let layer_id = fresh_id(name, slide.local_ids());
    let text_id = fresh_id("feedback_text", slide.local_ids());
    slide.layers.push(Layer {
        id: layer_id.clone(),
        name: name.to_owned(),
        duration_ms: 5000,
        objects: vec![Object {
            former_group: None,
            button_set: None,
            id: text_id,
            name: format!("{name} feedback"),
            kind: ObjectKind::Text {
                text: text.to_owned(),
                style: crate::TextStyle {
                    size: 28.0,
                    bold: true,
                    color: theme.text.clone(),
                    ..crate::TextStyle::default()
                },
                runs: Vec::new(),
                paragraphs: Vec::new(),
                autofit: Autofit::None,
                text_style: None,
                outline: None,
                point_text: false,
            },
            frame,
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
        }],
        triggers: Vec::new(),
        hide_other_layers: true,
        pause_base_timeline: false,
        prevent_base_clicks: false,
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
    layer_id
}

/// Add the two hidden feedback layers and point the question at them.
pub fn add_feedback_layers(slide: &mut Slide, theme: &Theme, slide_size: Size) -> (String, String) {
    let frame = feedback_text_frame(slide_size, slide.question.as_ref());
    let correct = make_feedback_layer(slide, theme, frame, "Correct", "Correct!");
    let incorrect = make_feedback_layer(slide, theme, frame, "Incorrect", "Not quite.");
    if let Some(question) = slide.question.as_mut() {
        question.correct_layer = Some(correct.clone());
        question.incorrect_layer = Some(incorrect.clone());
    }
    (correct, incorrect)
}

/// Point the question at its correct and incorrect layers, creating any that are
/// missing. A side whose reference is missing or dangling first reconnects an
/// existing layer with that side's generated name that nothing points at (so
/// switching feedback off and back on keeps the layers the author already has,
/// edited text and all) and only mints a new layer when there is none. Returns
/// the two layer ids and the kinds whose layer was newly created.
pub fn ensure_feedback_layers(
    slide: &mut Slide,
    theme: &Theme,
    slide_size: Size,
) -> (String, String, Vec<FeedbackKind>) {
    let frame = feedback_text_frame(slide_size, slide.question.as_ref());
    let mut created = Vec::new();
    let mut assigned: Vec<String> = Vec::new();
    for kind in [FeedbackKind::Correct, FeedbackKind::Incorrect] {
        let name = kind.generated_name();
        let text = if kind == FeedbackKind::Correct {
            "Correct!"
        } else {
            "Not quite."
        };
        let existing = slide.question.as_ref().and_then(|q| match kind {
            FeedbackKind::Correct => q.correct_layer.clone(),
            FeedbackKind::Incorrect => q.incorrect_layer.clone(),
            FeedbackKind::TryAgain => q.try_again_layer.clone(),
        });
        if let Some(id) = existing
            .as_ref()
            .filter(|id| slide.layers.iter().any(|l| &l.id == *id))
        {
            assigned.push(id.clone());
            continue;
        }
        let mut referenced: std::collections::BTreeSet<String> = assigned.iter().cloned().collect();
        if let Some(q) = slide.question.as_ref() {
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
        }
        let orphan = slide
            .layers
            .iter()
            .find(|l| l.name.trim().eq_ignore_ascii_case(name) && !referenced.contains(&l.id))
            .map(|l| l.id.clone());
        let id = match orphan {
            Some(id) => id,
            None => {
                created.push(kind);
                make_feedback_layer(slide, theme, frame, name, text)
            }
        };
        if let Some(q) = slide.question.as_mut() {
            match kind {
                FeedbackKind::Correct => q.correct_layer = Some(id.clone()),
                FeedbackKind::Incorrect => q.incorrect_layer = Some(id.clone()),
                FeedbackKind::TryAgain => q.try_again_layer = Some(id.clone()),
            }
        }
        assigned.push(id);
    }
    let (correct, incorrect) = slide.question.as_ref().map_or_else(
        || (String::new(), String::new()),
        |q| {
            (
                q.correct_layer.clone().unwrap_or_default(),
                q.incorrect_layer.clone().unwrap_or_default(),
            )
        },
    );
    (correct, incorrect, created)
}

fn fresh_choice_id(choices: &[Choice]) -> String {
    for ch in 'a'..='z' {
        let id = ch.to_string();
        if !choices.iter().any(|c| c.id == id) {
            return id;
        }
    }
    fresh_id("choice_", choices.iter().map(|c| c.id.as_str()))
}

fn push_choice(choices: &mut Vec<Choice>, label: &str, correct: bool) {
    let n = choices.len().saturating_add(1);
    let id = fresh_choice_id(choices);
    choices.push(Choice {
        feedback_layer: None,
        picture: None,
        frame: None,
        object: None,
        id,
        text: format!("{label} {n}"),
        correct,
        points: 0,
    });
}

fn clear_kind_payload(q: &mut Question) {
    q.accepted.clear();
    q.numeric_answers.clear();
    q.word_bank_text.clear();
    q.word_bank_distractors.clear();
    q.word_bank_reuse = false;
    q.pairs.clear();
    q.case_sensitive = false;
    q.hotspot_image = None;
    q.regions.clear();
    q.markers = 1;
    q.require_all_regions = true;
    q.drag_items.clear();
    q.drop_targets.clear();
    q.snap_to_center = true;
    q.return_if_wrong = false;
    q.one_per_target = true;
    q.drop_states_on_submit = false;
    q.correct_when = None;
    q.input_object = None;
}

fn keep_one_correct(choices: &mut [Choice]) {
    let mut seen = false;
    for c in choices.iter_mut() {
        if c.correct && !seen {
            seen = true;
        } else {
            c.correct = false;
        }
    }
    if !seen && let Some(first) = choices.first_mut() {
        first.correct = true;
    }
}

fn keep_some_correct(choices: &mut [Choice]) {
    if choices.iter().any(|c| c.correct) {
        return;
    }
    if let Some(first) = choices.first_mut() {
        first.correct = true;
    }
}

pub fn apply_question_kind(
    base_objects: &[Object],
    excluded: &std::collections::BTreeSet<String>,
    q: &mut Question,
    kind: QuestionKind,
) -> Result<(), String> {
    if q.kind == kind {
        return Ok(());
    }
    match kind {
        QuestionKind::TrueFalse => {
            q.choices = vec![
                Choice {
                    feedback_layer: None,
                    picture: None,
                    frame: None,
                    object: None,
                    id: "true".into(),
                    text: "True".into(),
                    correct: true,
                    points: 0,
                },
                Choice {
                    feedback_layer: None,
                    picture: None,
                    frame: None,
                    object: None,
                    id: "false".into(),
                    text: "False".into(),
                    correct: false,
                    points: 0,
                },
            ];
            clear_kind_payload(q);
        }
        QuestionKind::FillIn => {
            q.choices.clear();
            clear_kind_payload(q);
            q.accepted = vec!["answer".into()];
            q.shuffle = false;
        }
        QuestionKind::Numeric => {
            q.choices.clear();
            clear_kind_payload(q);
            q.numeric_answers = vec![NumericAnswer {
                condition: NumericCondition::EqualTo,
                value: 0.0,
                upper: None,
            }];
            q.shuffle = false;
        }
        QuestionKind::WordBank => {
            q.choices.clear();
            clear_kind_payload(q);
            q.word_bank_text = "The cat {sat} on the mat.".to_owned();
            q.word_bank_distractors = vec!["ran".to_owned(), "slept".to_owned()];
            q.shuffle = false;
        }
        QuestionKind::Sequence => {
            for c in &mut q.choices {
                c.correct = false;
            }
            clear_kind_payload(q);
            q.shuffle = false;
            while q.choices.len() < 2 {
                push_choice(&mut q.choices, "Item", false);
            }
            if q.choices.len() > 20 {
                q.choices.truncate(20);
            }
        }
        QuestionKind::Matching => {
            q.choices.clear();
            clear_kind_payload(q);
            q.shuffle = false;
            q.pairs = vec![
                MatchPair {
                    id: "p1".into(),
                    left: "Left 1".into(),
                    right: "Right 1".into(),
                },
                MatchPair {
                    id: "p2".into(),
                    left: "Left 2".into(),
                    right: "Right 2".into(),
                },
            ];
        }
        QuestionKind::MultipleChoice => {
            clear_kind_payload(q);
            while q.choices.len() < 2 {
                let correct = !q.choices.iter().any(|c| c.correct);
                push_choice(&mut q.choices, "Choice", correct);
            }
            keep_one_correct(&mut q.choices);
        }
        QuestionKind::MultipleResponse => {
            clear_kind_payload(q);
            while q.choices.len() < 2 {
                let correct = !q.choices.iter().any(|c| c.correct);
                push_choice(&mut q.choices, "Choice", correct);
            }
            keep_some_correct(&mut q.choices);
        }
        QuestionKind::Hotspot => {
            let img = base_objects
                .iter()
                .find(|o| matches!(o.kind, ObjectKind::Image { .. }));
            let Some(img) = img else {
                return Err(
                    "hotspot requires at least one base-layer image on the slide".to_owned(),
                );
            };
            q.choices.clear();
            clear_kind_payload(q);
            let cx = img.frame.x + img.frame.w * 0.5;
            let cy = img.frame.y + img.frame.h * 0.5;
            let rx = (cx - 60.0).max(0.0);
            let ry = (cy - 40.0).max(0.0);
            q.hotspot_image = Some(img.id.clone());
            q.regions = vec![HotspotRegion {
                id: "r1".into(),
                shape: HotspotShape::Rect,
                x: rx,
                y: ry,
                w: 120.0,
                h: 80.0,
                correct: true,
                label: String::new(),
            }];
            q.markers = 1;
            q.shuffle = false;
        }
        QuestionKind::DragDrop => {
            let suitable: Vec<&Object> = base_objects
                .iter()
                .filter(|o| !excluded.contains(&o.id))
                .collect();
            if suitable.len() < 2 {
                return Err(
                    "drag_drop requires at least two base-layer objects on the slide that are not clickable"
                        .to_owned(),
                );
            }
            let by_name = |name: &str| {
                suitable
                    .iter()
                    .find(|o| o.name == name)
                    .map(|o| o.id.clone())
            };
            let item_id = by_name("Drag me")
                .or_else(|| suitable.first().map(|o| o.id.clone()))
                .ok_or_else(|| "drag_drop requires a drag item".to_owned())?;
            let target_id = by_name("Drop target")
                .filter(|id| id != &item_id)
                .or_else(|| {
                    suitable
                        .iter()
                        .map(|o| o.id.clone())
                        .find(|id| id != &item_id)
                })
                .ok_or_else(|| "drag_drop requires a drop target".to_owned())?;
            q.choices.clear();
            clear_kind_payload(q);
            q.drag_items = vec![DragItem {
                item: item_id,
                target: target_id.clone(),
            }];
            q.drop_targets = vec![target_id];
            q.snap_to_center = true;
            q.return_if_wrong = false;
            q.one_per_target = true;
            q.shuffle = false;
        }
        QuestionKind::Likert => {
            q.choices = vec![
                Choice {
                    feedback_layer: None,
                    picture: None,
                    frame: None,
                    object: None,
                    id: "1".into(),
                    text: "Strongly disagree".into(),
                    correct: false,
                    points: 0,
                },
                Choice {
                    feedback_layer: None,
                    picture: None,
                    frame: None,
                    object: None,
                    id: "2".into(),
                    text: "Disagree".into(),
                    correct: false,
                    points: 0,
                },
                Choice {
                    feedback_layer: None,
                    picture: None,
                    frame: None,
                    object: None,
                    id: "3".into(),
                    text: "Neutral".into(),
                    correct: false,
                    points: 0,
                },
                Choice {
                    feedback_layer: None,
                    picture: None,
                    frame: None,
                    object: None,
                    id: "4".into(),
                    text: "Agree".into(),
                    correct: false,
                    points: 0,
                },
                Choice {
                    feedback_layer: None,
                    picture: None,
                    frame: None,
                    object: None,
                    id: "5".into(),
                    text: "Strongly agree".into(),
                    correct: false,
                    points: 0,
                },
            ];
            clear_kind_payload(q);
            q.shuffle = false;
        }
        QuestionKind::ShortAnswer | QuestionKind::Essay => {
            q.choices.clear();
            clear_kind_payload(q);
            q.shuffle = false;
        }
        QuestionKind::Freeform => {
            q.choices.clear();
            clear_kind_payload(q);
            q.shuffle = false;
            q.correct_when = Some(Condition::Compare {
                variable: "Course.ScorePercent".into(),
                op: CmpOp::Ge,
                value: Value::Number(0.0).into(),
            });
        }
    }
    q.kind = kind;
    // Answer pictures are drawn only in the generated rows of the four answer-row kinds.
    if !crate::question_layout::kind_has_placeable_choices(kind) {
        for choice in &mut q.choices {
            choice.picture = None;
        }
    }
    // Reset scoring if it is no longer allowed for the new kind.
    match q.scoring {
        Scoring::PerAnswer
            if !matches!(
                kind,
                QuestionKind::MultipleChoice
                    | QuestionKind::MultipleResponse
                    | QuestionKind::TrueFalse
            ) =>
        {
            q.scoring = Scoring::AllOrNothing;
        }
        Scoring::Partial
            if !matches!(
                kind,
                QuestionKind::MultipleResponse
                    | QuestionKind::Sequence
                    | QuestionKind::Matching
                    | QuestionKind::Hotspot
                    | QuestionKind::DragDrop
                    | QuestionKind::WordBank
            ) =>
        {
            q.scoring = Scoring::AllOrNothing;
        }
        _ => {}
    }
    Ok(())
}

/// A question slide as the editor builds it: the question, its choice objects, hidden
/// Correct and Incorrect feedback layers and a Submit button. `customise` edits the
/// question before the feedback layers are laid out.
///
/// # Errors
/// A message when `kind` needs objects the new slide does not have (hotspot, drag and drop).
pub fn question_slide(
    theme: &Theme,
    slide_size: Size,
    id: String,
    kind: QuestionKind,
    title: String,
    customise: &dyn Fn(&mut Question),
) -> Result<Slide, String> {
    let mut slide = Slide {
        hide_from_menu: false,
        hide_master_graphics: false,
        hidden_placeholders: Vec::new(),
        preserve: false,
        cursor: None,
        title_from_slide: None,
        id,
        uid: String::new(),
        title,
        duration_ms: 5000,
        background: None,
        background_fill: None,
        objects: Vec::new(),
        layers: Vec::new(),
        groups: Vec::new(),
        triggers: Vec::new(),
        cue_points: Vec::new(),
        transition: None,
        question: None,
        draw: None,
        notes: String::new(),
        master: None,
        revisit: RevisitMode::Auto,
        player: None,
    };
    ensure_question_support(&mut slide, kind, theme);
    let mut question = default_multiple_choice_question();
    let excluded = drag_excluded(&slide);
    apply_question_kind(&slide.objects, &excluded, &mut question, kind)?;
    customise(&mut question);
    slide.question = Some(question);
    add_feedback_layers(&mut slide, theme, slide_size);
    add_submit_button(&mut slide, theme, slide_size);
    Ok(slide)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Course;

    #[test]
    fn question_slide_matches_the_editor_scaffold() {
        let kinds = [
            QuestionKind::MultipleChoice,
            QuestionKind::MultipleResponse,
            QuestionKind::TrueFalse,
            QuestionKind::FillIn,
            QuestionKind::Numeric,
            QuestionKind::WordBank,
            QuestionKind::Matching,
            QuestionKind::Sequence,
            QuestionKind::Likert,
            QuestionKind::ShortAnswer,
            QuestionKind::Essay,
            QuestionKind::Freeform,
        ];
        for kind in kinds {
            let result = question_slide(
                &Theme::default(),
                Size { w: 1280, h: 720 },
                "s1".into(),
                kind,
                "Q".into(),
                &|_| {},
            );
            let Ok(slide) = result else {
                panic!("{kind:?} should build: {result:?}");
            };
            assert_eq!(slide.question.as_ref().map(|q| q.kind), Some(kind));
            assert_eq!(slide.layers.len(), 2, "{kind:?}");
            let text = r#"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},
                "scenes":[{"id":"sc","title":"Main","slides":[]}]}"#;
            let Ok(mut course) = Course::from_json(text) else {
                panic!("fixture course parses");
            };
            course.scenes[0].slides = vec![slide];
            // The LMS-reporting warning is about the one-slide fixture, not the scaffold.
            let errors: Vec<_> = course
                .validate()
                .into_iter()
                .filter(|issue| issue.severity == crate::Severity::Error)
                .collect();
            assert!(errors.is_empty(), "{kind:?}: {errors:?}");
        }
    }
}
