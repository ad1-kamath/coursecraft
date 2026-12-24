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
    fresh_id_in(prefix, &taken.collect())
}

fn fresh_id_in(prefix: &str, taken: &std::collections::BTreeSet<&str>) -> String {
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
        object_feedback: Vec::new(),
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
                    place: None,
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
                    stretch: false,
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
                    place: None,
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
                    stretch: false,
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
                    place: None,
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
                    stretch: false,
                });
                let label_id = fresh_id("text", slide.local_ids());
                slide.objects.push(Object {
                    former_group: None,
                    place: None,
                    button_set: None,
                    id: label_id,
                    name: "Drop target label".to_owned(),
                    kind: ObjectKind::Text {
                        fill: None,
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
                    stretch: false,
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

/// Remove submit-event `submit_question` triggers, which only the player bar's
/// Submit button could fire, and add a Submit button plus a click trigger that grades the question.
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
        place: None,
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
        stretch: false,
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

struct CardLayout {
    panel: Rect,
    icon: Rect,
    heading: Rect,
    body: Rect,
    button: Rect,
}

fn feedback_card_layout(size: Size) -> CardLayout {
    let sw = (size.w as f32).max(120.0);
    let sh = (size.h as f32).max(120.0);
    let margin = (sw.min(sh) * 0.06).clamp(12.0, 48.0);
    let w = (sw - 2.0 * margin).clamp((sw - 16.0).min(240.0), 560.0);
    let h = (sh - 2.0 * margin).clamp((sh - 16.0).min(200.0), 320.0);
    let x = (sw - w) * 0.5;
    let y = (sh - h) * 0.5;
    let pad = (w * 0.06).clamp(16.0, 32.0);
    let side = (h * 0.13).clamp(24.0, 36.0);
    let heading = Rect {
        x: x + pad + side + 12.0,
        y: y + pad,
        w: (w - 2.0 * pad - side - 12.0).max(40.0),
        h: side.max(32.0),
    };
    let bw = 148.0_f32.min((w - 2.0 * pad).max(80.0));
    let bh = (h * 0.16).clamp(36.0, 44.0);
    let button = Rect {
        x: x + w - pad - bw,
        y: y + h - pad - bh,
        w: bw,
        h: bh,
    };
    let top = heading.y + heading.h + 12.0;
    CardLayout {
        panel: Rect { x, y, w, h },
        icon: Rect {
            x: x + pad,
            y: y + pad,
            w: side,
            h: side,
        },
        heading,
        button,
        body: Rect {
            x: x + pad,
            y: top,
            w: w - 2.0 * pad,
            h: (button.y - 14.0 - top).max(36.0),
        },
    }
}

fn readable(color: &Color, bg: crate::Rgba) -> bool {
    crate::parse_color(color)
        .is_some_and(|ink| crate::contrast_passes(crate::contrast_ratio(ink.over(bg), bg), false))
}

fn semantic_hue(color: &Color, kind: FeedbackKind) -> bool {
    let Some(rgb) = crate::parse_color(color) else {
        return false;
    };
    let [r, g, b] = [rgb.r, rgb.g, rgb.b].map(f32::from);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    // HSL saturation in the 0..255 channel space.
    if delta == 0.0 || delta < 0.25 * (255.0 - (max + min - 255.0).abs()) {
        return false;
    }
    let sector = if max == r {
        (g - b) / delta
    } else if max == g {
        2.0 + (b - r) / delta
    } else {
        4.0 + (r - g) / delta
    };
    let hue = (sector * 60.0).rem_euclid(360.0);
    match kind {
        FeedbackKind::Correct => (95.0..=165.0).contains(&hue),
        FeedbackKind::Incorrect => hue <= 20.0 || hue >= 340.0,
        FeedbackKind::TryAgain => false,
    }
}

fn feedback_accent_color(theme: &Theme, kind: FeedbackKind, bg: crate::Rgba) -> Color {
    let dark = crate::relative_luminance(bg) < 0.18;
    if kind == FeedbackKind::TryAgain {
        if readable(&theme.accent, bg) {
            return theme.accent.clone();
        }
        return Color(if dark { "#FFD60A" } else { "#854F00" }.into());
    }
    let slots = [
        &theme.accent_2,
        &theme.accent_3,
        &theme.accent_4,
        &theme.accent_5,
        &theme.accent_6,
    ];
    theme
        .palette
        .iter()
        .map(|p| &p.color)
        .chain(slots.into_iter().flatten())
        .find(|c| semantic_hue(c, kind) && readable(c, bg))
        .cloned()
        .unwrap_or_else(|| {
            Color(
                match (kind == FeedbackKind::Correct, dark) {
                    (true, false) => "#1B7A34",
                    (true, true) => "#30D158",
                    (false, false) => "#AD0012",
                    (false, true) => "#FF8A84",
                }
                .into(),
            )
        })
}

/// Prefer the dialog description, with the original first-text convention for older layers.
#[must_use]
pub fn feedback_body_object_id(layer: &Layer) -> Option<&str> {
    let mut texts = layer
        .objects
        .iter()
        .filter(|o| matches!(o.kind, ObjectKind::Text { .. }));
    texts
        .clone()
        .find(|o| Some(&o.id) == layer.dialog_description.as_ref())
        .or_else(|| texts.next())
        .map(|o| o.id.as_str())
}

/// Add an editable modal feedback card. Navigation uses ordinary layer triggers.
pub fn make_feedback_card_layer(
    slide: &mut Slide,
    theme: &Theme,
    slide_size: Size,
    kind: FeedbackKind,
) -> String {
    // Filled Material paths from crates/icons/data/material.tsv.
    let (title, message, glyph, path) = match kind {
        FeedbackKind::Correct => (
            "Correct!",
            "That's the right answer.",
            "check_circle",
            "M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm-2 15-5-5 1.41-1.41L10 14.17l7.59-7.59L19 8l-9 9z",
        ),
        FeedbackKind::Incorrect => (
            "Not quite",
            "That isn't the right answer.",
            "cancel",
            "M12 2C6.47 2 2 6.47 2 12s4.47 10 10 10 10-4.47 10-10S17.53 2 12 2zm5 13.59L15.59 17 12 13.41 8.41 17 7 15.59 10.59 12 7 8.41 8.41 7 12 10.59 15.59 7 17 8.41 13.41 12 17 15.59z",
        ),
        FeedbackKind::TryAgain => (
            "Try again",
            "Have another go.",
            "replay",
            "M12 5V1L7 6l5 5V7c3.31 0 6 2.69 6 6s-2.69 6-6 6-6-2.69-6-6H4c0 4.42 3.58 8 8 8s8-3.58 8-8-3.58-8-8-8z",
        ),
    };
    let name = kind.generated_name();
    // Each component has a distinct prefix, so one snapshot covers the whole card.
    let taken = slide.local_ids().collect();
    let layer_id = fresh_id_in(
        if kind == FeedbackKind::TryAgain {
            "try_again"
        } else {
            name
        },
        &taken,
    );
    let layout = feedback_card_layout(slide_size);
    let bg = crate::parse_color(&theme.background).unwrap_or(crate::Rgba {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    });
    let dark = crate::relative_luminance(bg) < 0.18;
    let mut ink = theme.text.clone();
    if !readable(&ink, bg) {
        ink = Color(if dark { "#F5F6F8" } else { "#111111" }.into());
        if !readable(&ink, bg) {
            ink = Color(
                if crate::relative_luminance(bg) < 0.175 {
                    "#FFFFFF"
                } else {
                    "#000000"
                }
                .into(),
            );
        }
    }
    let border = crate::Rgba {
        a: 46,
        ..crate::parse_color(&ink).unwrap_or(bg)
    }
    .over(bg);
    let mut accent = feedback_accent_color(theme, kind, bg);
    if !readable(&accent, bg) {
        accent = ink.clone();
    }
    let object = |prefix: &str, label: &str, frame: Rect, kind: ObjectKind| Object {
        id: fresh_id_in(prefix, &taken),
        name: format!("{name} {label}"),
        kind,
        frame,
        former_group: None,
        place: None,
        button_set: None,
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
        stretch: false,
    };
    let mut panel = object(
        "feedback_panel",
        "panel",
        layout.panel,
        ObjectKind::Shape {
            shape: ShapeKind::RoundedRectangle,
            fill: theme.background.clone(),
            fill_style: None,
            outline: Some(crate::Outline {
                color: Color(format!("#{:02X}{:02X}{:02X}", border.r, border.g, border.b)),
                width: 1.5,
                dash: crate::DashStyle::Solid,
                dash_pattern: None,
                join: Default::default(),
                miter_limit: None,
            }),
            text: None,
            adjust: Vec::new(),
            reflection: None,
            soft_edge: None,
            effect_3d: None,
        },
    );
    panel.decorative = true;
    panel.shadow = Some(crate::Shadow {
        color: Color("#00000033".into()),
        offset_x: 0.0,
        offset_y: 8.0,
        blur: 24.0,
    });
    let mut icon = object(
        "feedback_icon",
        "icon",
        layout.icon,
        ObjectKind::Icon {
            name: glyph.into(),
            style: Default::default(),
            path: path.into(),
            even_odd: false,
            fill: accent.clone(),
            outline: None,
            background: None,
        },
    );
    icon.decorative = true;
    let text = |value: &str, style| ObjectKind::Text {
        fill: None,
        text: value.into(),
        style,
        runs: Vec::new(),
        paragraphs: Vec::new(),
        autofit: Autofit::Shrink,
        text_style: None,
        outline: None,
        point_text: false,
    };
    let scale = (layout.panel.w / 360.0).clamp(0.7, 1.0);
    let heading = object(
        "feedback_heading",
        "heading",
        layout.heading,
        text(
            title,
            crate::TextStyle {
                font: theme.heading_font_or_body().to_owned(),
                weight: theme.heading_font_weight,
                size: 24.0 * scale,
                bold: true,
                color: accent,
                valign: VAlign::Middle,
                ..Default::default()
            },
        ),
    );
    let body = object(
        "feedback_text",
        "feedback",
        layout.body,
        text(
            message,
            crate::TextStyle {
                font: theme.font.clone(),
                weight: theme.font_weight,
                size: 18.0 * scale,
                bold: false,
                color: ink,
                wrap: true,
                ..Default::default()
            },
        ),
    );
    let retry = kind == FeedbackKind::TryAgain;
    let mut button = object(
        if retry {
            "try_again_button"
        } else {
            "feedback_button"
        },
        "button",
        layout.button,
        ObjectKind::Button {
            label: if retry { "Try again" } else { "Continue" }.into(),
            fill: theme.accent.clone(),
            style: None,
            fill_style: None,
            outline: None,
            icon: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
        },
    );
    button.states = crate::default_button_states(theme, &theme.accent);
    let click = |action| Trigger {
        when: Event::Click {
            object: button.id.clone(),
        },
        action,
        condition: None,
        disabled: false,
    };
    let mut triggers = vec![click(Action::HideLayer { layer: None })];
    if !retry {
        triggers.push(click(Action::JumpToSlide {
            target: crate::SlideTarget::Next,
        }))
    }
    slide.layers.push(Layer {
        id: layer_id.clone(),
        name: name.into(),
        duration_ms: 5000,
        presentation: LayerPresentation::Dialog,
        dialog_label: Some(heading.id.clone()),
        dialog_description: Some(body.id.clone()),
        objects: vec![panel, icon, heading, body, button],
        triggers,
        hide_other_layers: true,
        pause_base_timeline: true,
        prevent_base_clicks: true,
        hide_base_objects: false,
        hidden_base_objects: Vec::new(),
        hide_when_timeline_ends: false,
        allow_seek: SeekMode::Auto,
        revisit: RevisitMode::Auto,
        cue_points: Vec::new(),
        groups: Vec::new(),
    });
    layer_id
}

/// Attach a retry card to the question.
pub fn add_try_again_layer(slide: &mut Slide, theme: &Theme, slide_size: Size) -> String {
    let id = make_feedback_card_layer(slide, theme, slide_size, FeedbackKind::TryAgain);
    if let Some(q) = slide.question.as_mut() {
        q.try_again_layer = Some(id.clone())
    }
    id
}

/// Add the two hidden feedback layers and point the question at them.
pub fn add_feedback_layers(slide: &mut Slide, theme: &Theme, slide_size: Size) -> (String, String) {
    let correct = make_feedback_card_layer(slide, theme, slide_size, FeedbackKind::Correct);
    let incorrect = make_feedback_card_layer(slide, theme, slide_size, FeedbackKind::Incorrect);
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
    let mut created = Vec::new();
    let mut assigned: Vec<String> = Vec::new();
    for kind in [FeedbackKind::Correct, FeedbackKind::Incorrect] {
        let name = kind.generated_name();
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
                make_feedback_card_layer(slide, theme, slide_size, kind)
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
    q.object_feedback.clear();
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
                target: Some(target_id.clone()),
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
        pack: String::new(),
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

    fn cards(theme: &Theme, size: Size) -> Slide {
        let mut slide = question_slide(
            theme,
            size,
            "s".into(),
            QuestionKind::MultipleChoice,
            "Q".into(),
            &|_| {},
        )
        .unwrap();
        add_try_again_layer(&mut slide, theme, size);
        slide
    }

    #[test]
    fn m100_s15d_card_passes_contrast_on_light_and_dark_themes_and_uses_theme_slots() {
        let dark = Theme {
            background: Color("#181A1F".into()),
            text: Color("#F5F6F8".into()),
            ..Default::default()
        };
        let branded = Theme {
            palette: vec![crate::PaletteColor {
                id: "green".into(),
                name: "Green".into(),
                color: Color("#006622".into()),
            }],
            accent_2: Some(Color("#FF9999".into())),
            accent_6: Some(Color("#990011".into())),
            ..Default::default()
        };
        for (theme, expected) in [
            (Theme::default(), ["#1B7A34", "#AD0012"]),
            (dark, ["#30D158", "#FF8A84"]),
            (branded, ["#006622", "#990011"]),
        ] {
            let mut course=Course::from_json(r#"{"schema_version":1,"id":"c","title":"T","scenes":[{"id":"sc","title":"Main","slides":[]}]}"#).unwrap();
            course.theme = theme;
            let slide = cards(&course.theme, course.slide_size);
            let bg = crate::parse_color(&course.theme.background).unwrap();
            for (index, layer) in slide.layers.iter().enumerate() {
                let ObjectKind::Icon { fill, .. } = &layer.objects[1].kind else {
                    panic!("icon")
                };
                if let Some(value) = expected.get(index) {
                    assert_eq!(&fill.0, value)
                }
                for obj in &layer.objects[2..4] {
                    let ObjectKind::Text { style, .. } = &obj.kind else {
                        panic!("text")
                    };
                    assert!(readable(&style.color, bg));
                }
            }
            course.scenes[0].slides.push(slide);
            let report = course.audit();
            assert!(
                !report.findings.iter().any(|f| f.check == "contrast"),
                "{report:?}"
            );
        }
    }

    #[test]
    fn m100_s15d_card_fits_standard_small_and_portrait_slides() {
        for (w, h) in [(1280, 720), (640, 360), (400, 300), (540, 960), (360, 640)] {
            for layer in cards(&Theme::default(), Size { w, h }).layers {
                assert_eq!(layer.presentation, LayerPresentation::Dialog);
                assert_eq!(layer.objects.len(), 5);
                assert_eq!(layer.dialog_label.as_ref(), Some(&layer.objects[2].id));
                assert_eq!(
                    layer.dialog_description.as_ref(),
                    Some(&layer.objects[3].id)
                );
                for (i, obj) in layer.objects.iter().enumerate() {
                    let a = obj.frame;
                    assert!(a.x > 0.0 && a.y > 0.0 && a.x + a.w < w as f32 && a.y + a.h < h as f32);
                    // The panel intentionally contains all four foreground objects.
                    for other in layer.objects[..i].iter().skip(1) {
                        let b = other.frame;
                        assert!(
                            a.x + a.w <= b.x
                                || b.x + b.w <= a.x
                                || a.y + a.h <= b.y
                                || b.y + b.h <= a.y
                        );
                    }
                }
            }
        }
    }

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
