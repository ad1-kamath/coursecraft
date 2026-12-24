use super::*;
use crate::{
    Action, Choice, Question, QuestionKind, Scoring, ShapeKind, TextRun, TextStyle, Timing, Trigger,
};

const BASE: &str = r#"{
  "schema_version": 1,
  "id": "course",
  "title": "Course",
  "scenes": [{
    "id": "scene",
    "title": "Scene",
    "slides": [{ "id": "slide", "title": "Slide" }]
  }]
}"#;

fn empty_course() -> Course {
    Course::from_json(BASE).expect("base course parses")
}

fn slide(course: &mut Course) -> &mut Slide {
    &mut course.scenes[0].slides[0]
}

fn findings(course: &Course) -> Vec<AuditFinding> {
    course.audit().findings
}

fn has(course: &Course, check: &str) -> bool {
    findings(course).iter().any(|f| f.check == check)
}

fn object(id: &str, kind: ObjectKind, (x, y, w, h): (f32, f32, f32, f32)) -> Object {
    Object {
        former_group: None,
        place: None,
        button_set: None,
        id: id.to_owned(),
        name: String::new(),
        kind,
        frame: Rect { x, y, w, h },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".to_owned(),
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
    }
}

fn text(id: &str, content: &str, size: f32, color: &str) -> Object {
    object(
        id,
        ObjectKind::Text {
            fill: None,
            text: content.to_owned(),
            style: TextStyle {
                size,
                color: Color(color.to_owned()),
                ..TextStyle::default()
            },
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: crate::Autofit::None,
            text_style: None,
            outline: None,
            point_text: false,
        },
        (0.0, 0.0, 400.0, 100.0),
    )
}

fn button(id: &str, label: &str, fill: &str) -> Object {
    object(
        id,
        ObjectKind::Button {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            icon: None,
            label: label.to_owned(),
            fill: Color(fill.to_owned()),
            fill_style: None,
            style: None,
            outline: None,
        },
        (0.0, 0.0, 200.0, 56.0),
    )
}

fn image(id: &str, alt: &str) -> Object {
    object(
        id,
        ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            src: "image.png".to_owned(),
            alt: alt.to_owned(),
            crop: None,
            outline: None,
            shape: None,
            compression: None,
        },
        (600.0, 0.0, 200.0, 200.0),
    )
}

fn shape(id: &str, fill: &str, frame: (f32, f32, f32, f32)) -> Object {
    object(
        id,
        ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: ShapeKind::Rectangle,
            fill: Color(fill.to_owned()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: Vec::new(),
        },
        frame,
    )
}

fn shape_with_text(id: &str, fill: &str, color: &str, content: &str) -> Object {
    object(
        id,
        ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: ShapeKind::Rectangle,
            fill: Color(fill.to_owned()),
            fill_style: None,
            outline: None,
            adjust: Vec::new(),
            text: Some(crate::ShapeText {
                text: content.to_owned(),
                style: TextStyle {
                    size: 20.0,
                    color: Color(color.to_owned()),
                    ..TextStyle::default()
                },
                runs: Vec::new(),
                paragraphs: Vec::new(),
                autofit: crate::Autofit::None,
            }),
        },
        (0.0, 0.0, 400.0, 100.0),
    )
}

fn video(id: &str, autoplay: bool, captions: Option<&str>) -> Object {
    object(
        id,
        ObjectKind::Video {
            src: "video.mp4".to_owned(),
            autoplay,
            captions: captions.map(str::to_owned),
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
            controls: crate::VideoControls::None,
        },
        (0.0, 0.0, 400.0, 300.0),
    )
}

fn audio(id: &str, autoplay: bool, captions: Option<&str>) -> Object {
    object(
        id,
        ObjectKind::Audio {
            src: "audio.wav".to_owned(),
            autoplay,
            captions: captions.map(str::to_owned),
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            compression: None,
            fade_in_ms: 0,
            fade_out_ms: 0,
            loop_playback: false,
        },
        (0.0, 0.0, 400.0, 40.0),
    )
}

fn question(kind: QuestionKind, prompt: &str, choices: Vec<Choice>) -> Question {
    Question {
        practice: false,
        entrance: None,
        timing: Default::default(),
        kind,
        prompt: prompt.to_owned(),
        choices,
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

fn click_trigger(id: &str) -> Trigger {
    Trigger {
        action: Action::PauseTimeline { timeline: None },
        when: Event::Click {
            object: id.to_owned(),
        },
        condition: None,
        disabled: false,
    }
}

// ------------------------------------------------------------ course title

#[test]
fn empty_course_title_is_an_error() {
    let mut course = empty_course();
    course.title = "   ".to_owned();
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "course-title")
        .expect("course-title finding");
    assert_eq!(finding.severity, AuditSeverity::Error);
    assert_eq!(finding.criterion, "WCAG 2.4.2");
    assert!(finding.slide.is_none());
    assert!(finding.object.is_none());
}

#[test]
fn a_named_course_has_no_course_title_finding() {
    assert!(!has(&empty_course(), "course-title"));
}

// ------------------------------------------------------------- slide title

#[test]
fn empty_slide_title_is_an_error() {
    let mut course = empty_course();
    slide(&mut course).title = String::new();
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "slide-title")
        .expect("slide-title finding");
    assert_eq!(finding.severity, AuditSeverity::Error);
    assert_eq!(finding.slide.as_deref(), Some("slide"));
}

#[test]
fn a_titled_slide_has_no_slide_title_finding() {
    assert!(!has(&empty_course(), "slide-title"));
}

// ---------------------------------------------------------------- alt text

#[test]
fn an_image_without_alt_text_or_description_is_an_error() {
    let mut course = empty_course();
    slide(&mut course).objects.push(image("img", "  "));
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "alt-text")
        .expect("alt-text finding");
    assert_eq!(finding.severity, AuditSeverity::Error);
    assert_eq!(finding.criterion, "WCAG 1.1.1");
    assert_eq!(finding.object.as_deref(), Some("img"));
}

#[test]
fn alt_text_or_description_satisfies_alt_text() {
    let mut course = empty_course();
    slide(&mut course).objects.push(image("img", "A cat"));
    assert!(!has(&course, "alt-text"));

    let mut course = empty_course();
    let mut picture = image("img", "");
    picture.description = Some("A cat asleep".to_owned());
    slide(&mut course).objects.push(picture);
    assert!(!has(&course, "alt-text"));
}

#[test]
fn decorative_images_skip_alt_text() {
    let mut course = empty_course();
    let mut picture = image("img", "");
    picture.decorative = true;
    slide(&mut course).objects.push(picture);
    assert!(!has(&course, "alt-text"));
}

// ----------------------------------------------------------- control names

#[test]
fn a_button_without_a_label_is_an_error() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(button("btn", "", "#2563EB"));
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "control-name")
        .expect("control-name finding");
    assert_eq!(finding.severity, AuditSeverity::Error);
    assert_eq!(finding.criterion, "WCAG 4.1.2");
}

#[test]
fn a_labelled_button_is_named() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(button("btn", "Continue", "#2563EB"));
    assert!(!has(&course, "control-name"));
}

#[test]
fn a_pointer_target_without_a_description_is_an_error() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(shape("hot", "#2563EB", (0.0, 0.0, 200.0, 56.0)));
    slide(&mut course).triggers.push(click_trigger("hot"));
    assert!(has(&course, "control-name"));
}

#[test]
fn a_pointer_target_with_a_description_is_named() {
    let mut course = empty_course();
    let mut target = shape("hot", "#2563EB", (0.0, 0.0, 200.0, 56.0));
    target.description = Some("Open the menu".to_owned());
    slide(&mut course).objects.push(target);
    slide(&mut course).triggers.push(click_trigger("hot"));
    assert!(!has(&course, "control-name"));
}

#[test]
fn question_targets_count_as_controls() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(shape("drop", "#E0E7FF", (600.0, 0.0, 320.0, 96.0)));
    let mut q = question(QuestionKind::DragDrop, "Drop it", Vec::new());
    q.drop_targets.push("drop".to_owned());
    slide(&mut course).question = Some(q);
    assert!(has(&course, "control-name"));
}

// ---------------------------------------------------------------- contrast

#[test]
fn contrast_threshold_treats_the_exact_minimum_as_passing() {
    assert!(contrast_passes(4.5, false));
    assert!(!contrast_passes(4.4998, false));
    assert!(contrast_passes(3.0, true));
    assert!(!contrast_passes(2.9998, true));
}

#[test]
fn body_text_just_below_4_5_fails_and_just_above_passes() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(text("t", "Readable", 20.0, "#767676"));
    assert!(!has(&course, "contrast"));

    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(text("t", "Faint", 20.0, "#777777"));
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "contrast")
        .expect("contrast finding");
    assert_eq!(finding.severity, AuditSeverity::Error);
    assert_eq!(finding.criterion, "WCAG 1.4.3");
}

#[test]
fn large_text_uses_the_3_to_1_threshold() {
    let mut passes = empty_course();
    slide(&mut passes)
        .objects
        .push(text("t", "Large", 24.0, "#949494"));
    assert!(!has(&passes, "contrast"));

    let mut fails = empty_course();
    slide(&mut fails)
        .objects
        .push(text("t", "Small", 23.0, "#949494"));
    assert!(has(&fails, "contrast"));
}

#[test]
fn bold_text_becomes_large_at_18_66_px() {
    let mut passes = empty_course();
    let mut object = text("t", "Bold large", 19.0, "#949494");
    if let ObjectKind::Text { style, .. } = &mut object.kind {
        style.bold = true;
    }
    slide(&mut passes).objects.push(object);
    assert!(!has(&passes, "contrast"));

    let mut fails = empty_course();
    let mut object = text("t", "Bold small", 18.0, "#949494");
    if let ObjectKind::Text { style, .. } = &mut object.kind {
        style.bold = true;
    }
    slide(&mut fails).objects.push(object);
    assert!(has(&fails, "contrast"));
}

#[test]
fn translucent_shapes_are_composited_over_the_slide_background() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(shape("back", "#00000080", (0.0, 0.0, 400.0, 100.0)));
    slide(&mut course)
        .objects
        .push(text("t", "White", 20.0, "#FFFFFF"));
    assert!(has(&course, "contrast"));

    let mut opaque = empty_course();
    slide(&mut opaque)
        .objects
        .push(shape("back", "#000000FF", (0.0, 0.0, 400.0, 100.0)));
    slide(&mut opaque)
        .objects
        .push(text("t", "White", 20.0, "#FFFFFF"));
    assert!(!has(&opaque, "contrast"));
}

#[test]
fn a_transparent_shape_changes_nothing() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(shape("back", "#00000000", (0.0, 0.0, 400.0, 100.0)));
    slide(&mut course)
        .objects
        .push(text("t", "White", 20.0, "#FFFFFF"));
    assert!(has(&course, "contrast"));
}

#[test]
fn a_fully_covered_text_over_an_image_is_unknown_not_a_guess() {
    // An opaque solid shape between the image and the text hides the image completely,
    // so white text on an opaque black card is known-good (no false contrast-unknown).
    let mut covered = empty_course();
    slide(&mut covered).objects.push(object(
        "img",
        ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            src: "photo.png".to_owned(),
            alt: "A photo".to_owned(),
            crop: None,
            outline: None,
            shape: None,
            compression: None,
        },
        (0.0, 0.0, 400.0, 100.0),
    ));
    slide(&mut covered)
        .objects
        .push(shape("back", "#000000", (0.0, 0.0, 400.0, 100.0)));
    slide(&mut covered)
        .objects
        .push(text("t", "White", 20.0, "#FFFFFF"));
    let covered_findings = findings(&covered);
    assert!(
        !covered_findings
            .iter()
            .any(|f| f.check == "contrast-unknown")
    );
    assert!(!covered_findings.iter().any(|f| f.check == "contrast"));

    // With a translucent scrim (not opaque), the image still shows through -> unknown.
    let mut translucent = empty_course();
    slide(&mut translucent).objects.push(object(
        "img",
        ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            src: "photo.png".to_owned(),
            alt: "A photo".to_owned(),
            crop: None,
            outline: None,
            shape: None,
            compression: None,
        },
        (0.0, 0.0, 400.0, 100.0),
    ));
    slide(&mut translucent)
        .objects
        .push(shape("back", "#00000080", (0.0, 0.0, 400.0, 100.0)));
    slide(&mut translucent)
        .objects
        .push(text("t", "White", 20.0, "#FFFFFF"));
    let findings = findings(&translucent);
    assert!(findings.iter().any(|f| f.check == "contrast-unknown"));
    assert!(!findings.iter().any(|f| f.check == "contrast"));
}

#[test]
fn a_partly_covering_shape_makes_contrast_unknown() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(shape("back", "#000000", (0.0, 0.0, 200.0, 100.0)));
    slide(&mut course)
        .objects
        .push(text("t", "White", 20.0, "#FFFFFF"));
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "contrast-unknown")
        .expect("contrast-unknown finding");
    assert_eq!(finding.severity, AuditSeverity::Note);
    assert!(!findings.iter().any(|f| f.check == "contrast"));
}

#[test]
fn runs_are_checked_separately_with_their_own_colours() {
    let mut course = empty_course();
    let mut object = text("t", "ReadableFaint", 20.0, "#1F1F1F");
    object.kind = ObjectKind::Text {
        fill: None,
        text: "ReadableFaint".to_owned(),
        style: TextStyle {
            size: 20.0,
            color: Color("#1F1F1F".to_owned()),
            ..TextStyle::default()
        },
        runs: vec![
            TextRun {
                weight: None,
                text: "Readable".to_owned(),
                bold: None,
                italic: None,
                underline: None,
                size: None,
                color: Some(Color("#1F1F1F".to_owned())),
                link: None,
                font: None,
                strikethrough: None,
                baseline: None,
                letter_spacing: None,
                highlight: None,
                shadow: None,
                caps: None,
                underline_style: None,
                underline_color: None,
            },
            TextRun {
                weight: None,
                text: "Faint".to_owned(),
                bold: None,
                italic: None,
                underline: None,
                size: None,
                color: Some(Color("#DDDDDD".to_owned())),
                link: None,
                font: None,
                strikethrough: None,
                baseline: None,
                letter_spacing: None,
                highlight: None,
                shadow: None,
                caps: None,
                underline_style: None,
                underline_color: None,
            },
        ],
        paragraphs: Vec::new(),
        autofit: crate::Autofit::None,
        text_style: None,
        outline: None,
        point_text: false,
    };
    slide(&mut course).objects.push(object);
    let findings = findings(&course);
    let contrast: Vec<_> = findings.iter().filter(|f| f.check == "contrast").collect();
    assert_eq!(contrast.len(), 1, "{findings:?}");
    assert!(contrast[0].message.contains("Faint"), "{contrast:?}");
}

#[test]
fn variable_references_count_as_text() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(text("t", "%learner_name%", 20.0, "#DDDDDD"));
    assert!(has(&course, "contrast"));
}

#[test]
fn question_prompts_and_choices_use_theme_colours() {
    let mut course = empty_course();
    course.theme.text = Color("#FFFFFF".to_owned());
    slide(&mut course).question = Some(question(
        QuestionKind::MultipleChoice,
        "Pick one",
        vec![
            Choice {
                feedback_layer: None,
                picture: None,
                frame: None,
                object: None,
                id: "a".to_owned(),
                text: "First".to_owned(),
                correct: true,
                points: 0,
            },
            Choice {
                feedback_layer: None,
                picture: None,
                frame: None,
                object: None,
                id: "b".to_owned(),
                text: "Second".to_owned(),
                correct: false,
                points: 0,
            },
        ],
    ));
    let findings = findings(&course);
    let contrast: Vec<_> = findings.iter().filter(|f| f.check == "contrast").collect();
    assert_eq!(contrast.len(), 3, "{findings:?}");
    assert!(contrast.iter().all(|f| f.object.is_none()));
}

// --------------------------------------------------------------- text size

#[test]
fn text_under_16_px_warns() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(text("t", "Tiny", 12.0, "#1F1F1F"));
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "text-size")
        .expect("text-size finding");
    assert_eq!(finding.severity, AuditSeverity::Warning);
    assert_eq!(finding.criterion, "Best practice");
}

#[test]
fn text_at_16_px_or_larger_is_fine() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(text("t", "Fine", 16.0, "#1F1F1F"));
    assert!(!has(&course, "text-size"));
}

// ------------------------------------------------------------- target size

#[test]
fn interactive_objects_under_24_px_warn() {
    let mut course = empty_course();
    let mut small = button("btn", "Go", "#2563EB");
    small.frame = Rect {
        x: 0.0,
        y: 0.0,
        w: 23.0,
        h: 24.0,
    };
    slide(&mut course).objects.push(small);
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "target-size")
        .expect("target-size finding");
    assert_eq!(finding.severity, AuditSeverity::Warning);
    assert_eq!(finding.criterion, "WCAG 2.5.8 (WCAG 2.2)");
}

#[test]
fn interactive_objects_at_24_px_are_fine() {
    let mut course = empty_course();
    let mut size = button("btn", "Go", "#2563EB");
    size.frame = Rect {
        x: 0.0,
        y: 0.0,
        w: 24.0,
        h: 24.0,
    };
    slide(&mut course).objects.push(size);
    assert!(!has(&course, "target-size"));
}

#[test]
fn untouched_media_is_not_measured_for_target_size() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(video("v", false, Some("v.vtt")));
    assert!(!has(&course, "target-size"));
}

// ---------------------------------------------------------------- captions

#[test]
fn a_video_without_captions_is_an_error() {
    let mut course = empty_course();
    slide(&mut course).objects.push(video("v", false, None));
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "video-captions")
        .expect("video-captions finding");
    assert_eq!(finding.severity, AuditSeverity::Error);
    assert_eq!(finding.criterion, "WCAG 1.2.2");
}

#[test]
fn a_video_with_captions_is_fine() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(video("v", false, Some("v.vtt")));
    assert!(!has(&course, "video-captions"));
}

#[test]
fn audio_without_captions_warns() {
    let mut course = empty_course();
    slide(&mut course).objects.push(audio("a", false, None));
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "audio-captions")
        .expect("audio-captions finding");
    assert_eq!(finding.severity, AuditSeverity::Warning);
    assert_eq!(finding.criterion, "WCAG 1.2.1");
}

#[test]
fn audio_with_captions_is_fine() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(audio("a", false, Some("a.vtt")));
    assert!(!has(&course, "audio-captions"));
}

#[test]
fn autoplay_without_a_pause_trigger_warns() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(video("v", true, Some("v.vtt")));
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "autoplay-control")
        .expect("autoplay-control finding");
    assert_eq!(finding.severity, AuditSeverity::Warning);
    assert_eq!(finding.criterion, "WCAG 1.4.2");
}

#[test]
fn a_pause_trigger_satisfies_autoplay_control() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(video("v", true, Some("v.vtt")));
    slide(&mut course).triggers.push(Trigger {
        action: Action::PauseMedia {
            object: "v".to_owned(),
        },
        when: Event::TimelineEnds { layer: None },
        condition: None,
        disabled: false,
    });
    assert!(!has(&course, "autoplay-control"));
}

#[test]
fn a_pause_trigger_on_a_layer_also_counts() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(audio("a", true, Some("a.vtt")));
    let mut layer = crate::Layer {
        id: "layer".to_owned(),
        name: "Layer".to_owned(),
        duration_ms: 5000,
        objects: Vec::new(),
        triggers: vec![Trigger {
            action: Action::StopMedia {
                object: "a".to_owned(),
            },
            when: Event::TimelineEnds { layer: None },
            condition: None,
            disabled: false,
        }],
        hide_other_layers: true,
        pause_base_timeline: false,
        prevent_base_clicks: false,
        hide_base_objects: false,
        hidden_base_objects: Vec::new(),
        hide_when_timeline_ends: false,
        allow_seek: crate::SeekMode::Auto,
        revisit: crate::RevisitMode::Auto,
        cue_points: Vec::new(),
        groups: Vec::new(),
        presentation: crate::LayerPresentation::Standard,
        dialog_label: None,
        dialog_description: None,
    };
    layer.duration_ms = 5000;
    slide(&mut course).layers.push(layer);
    assert!(!has(&course, "autoplay-control"));
}

// ------------------------------------------------------------- focus order

#[test]
fn duplicate_focus_order_warns() {
    let mut course = empty_course();
    let mut first = text("a", "One", 20.0, "#1F1F1F");
    first.focus_order = Some(2);
    let mut second = text("b", "Two", 20.0, "#1F1F1F");
    second.focus_order = Some(2);
    let objects = slide(&mut course);
    objects.objects.push(first);
    objects.objects.push(second);
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "focus-order")
        .expect("focus-order finding");
    assert_eq!(finding.severity, AuditSeverity::Warning);
    assert_eq!(finding.criterion, "WCAG 2.4.3");
    assert!(finding.message.contains("\"a\"") && finding.message.contains("\"b\""));
}

#[test]
fn distinct_focus_orders_are_fine() {
    let mut course = empty_course();
    let mut first = text("a", "One", 20.0, "#1F1F1F");
    first.focus_order = Some(1);
    let mut second = text("b", "Two", 20.0, "#1F1F1F");
    second.focus_order = Some(2);
    let objects = slide(&mut course);
    objects.objects.push(first);
    objects.objects.push(second);
    assert!(!has(&course, "focus-order"));
}

// -------------------------------------------------- decorative interactive

#[test]
fn a_decorative_button_is_an_error() {
    let mut course = empty_course();
    let mut object = button("btn", "Continue", "#2563EB");
    object.decorative = true;
    slide(&mut course).objects.push(object);
    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|f| f.check == "decorative-interactive")
        .expect("decorative-interactive finding");
    assert_eq!(finding.severity, AuditSeverity::Error);
    assert_eq!(finding.criterion, "WCAG 4.1.2");
    assert!(!findings.iter().any(|f| f.check == "control-name"));
}

#[test]
fn a_decorative_object_skips_the_other_checks() {
    let mut course = empty_course();
    let mut object = text("t", "Tiny faint", 10.0, "#EEEEEE");
    object.decorative = true;
    slide(&mut course).objects.push(object);
    let findings = findings(&course);
    assert!(!findings.iter().any(|f| f.check == "contrast"));
    assert!(!findings.iter().any(|f| f.check == "text-size"));
    assert!(!findings.iter().any(|f| f.check == "target-size"));
}

// ------------------------------------------------------------ hostile data

#[test]
fn hostile_frames_never_panic() {
    let frames = [
        (f32::NAN, 0.0, 100.0, 100.0),
        (0.0, f32::INFINITY, 100.0, 100.0),
        (0.0, 0.0, -100.0, 100.0),
        (f32::MAX, f32::MAX, f32::MAX, f32::MAX),
        (0.0, 0.0, f32::INFINITY, f32::INFINITY),
    ];
    for frame in frames {
        let mut course = empty_course();
        slide(&mut course)
            .objects
            .push(shape("back", "#000000", frame));
        let mut object = text("t", "Text", 20.0, "#1F1F1F");
        object.frame = Rect {
            x: 0.0,
            y: 0.0,
            w: 400.0,
            h: 100.0,
        };
        slide(&mut course).objects.push(object);
        let report = course.audit();
        assert_eq!(report.manual_checks.len(), 7);
    }
}

// ------------------------------------------------------------ honest words

fn crowded_course() -> Course {
    let mut course = empty_course();
    course.title = String::new();
    let objects = slide(&mut course);
    objects.title = String::new();
    objects.objects.push(image("img", ""));
    objects.objects.push(button("empty-button", "", "#2563EB"));
    objects
        .objects
        .push(text("small", "Tiny faint", 10.0, "#DDDDDD"));
    let mut small_button = button("small-button", "Go", "#2563EB");
    small_button.frame = Rect {
        x: 0.0,
        y: 0.0,
        w: 10.0,
        h: 10.0,
    };
    objects.objects.push(small_button);
    objects.objects.push(video("video", true, None));
    objects.objects.push(audio("audio", true, None));
    let mut first = text("first", "One", 20.0, "#1F1F1F");
    first.focus_order = Some(1);
    let mut second = text("second", "Two", 20.0, "#1F1F1F");
    second.focus_order = Some(1);
    objects.objects.push(first);
    objects.objects.push(second);
    let mut decorative = button("decorative", "Decorative", "#2563EB");
    decorative.decorative = true;
    objects.objects.push(decorative);
    objects.objects.push(object(
        "photo",
        ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            src: "photo.png".to_owned(),
            alt: "A photo".to_owned(),
            crop: None,
            outline: None,
            shape: None,
            compression: None,
        },
        (0.0, 150.0, 400.0, 100.0),
    ));
    let mut over_photo = text("over", "Over a photo", 20.0, "#FFFFFF");
    over_photo.frame = Rect {
        x: 0.0,
        y: 150.0,
        w: 400.0,
        h: 100.0,
    };
    objects.objects.push(over_photo);
    objects.question = Some(
        serde_json::from_value(serde_json::json!({
            "kind": "hotspot",
            "prompt": "Pick the target",
            "choices": [],
            "hotspot_image": "photo",
            "regions": [{
                "id": "r1",
                "shape": "rect",
                "x": 10.0,
                "y": 160.0,
                "w": 40.0,
                "h": 40.0,
                "correct": true
            }]
        }))
        .expect("hotspot question"),
    );
    objects.triggers.push(crate::Trigger {
        when: crate::Event::TimelineEnds { layer: None },
        action: crate::Action::JumpToSlide {
            target: crate::SlideTarget::Next,
        },
        condition: None,
        disabled: false,
    });
    course
}

#[test]
fn every_row_of_the_table_can_fire() {
    let findings = findings(&crowded_course());
    let checks: std::collections::BTreeSet<&str> = findings.iter().map(|f| f.check).collect();
    for expected in [
        "course-title",
        "slide-title",
        "alt-text",
        "control-name",
        "contrast",
        "contrast-unknown",
        "text-size",
        "target-size",
        "video-captions",
        "audio-captions",
        "autoplay-control",
        "focus-order",
        "decorative-interactive",
        "hotspot-alternative",
        "timed-advance",
    ] {
        assert!(checks.contains(expected), "missing {expected}: {checks:?}");
    }
}

#[test]
fn no_output_claims_a_course_is_accessible() {
    let report = crowded_course().audit();
    let mut texts: Vec<String> = report
        .findings
        .iter()
        .flat_map(|f| [f.message.clone(), f.fix.clone()])
        .collect();
    texts.extend(MANUAL_CHECKS.iter().map(|s| (*s).to_owned()));
    for text in texts {
        let lower = text.to_ascii_lowercase();
        assert!(!lower.contains("compliant"), "{text}");
        assert!(!lower.contains("passes wcag"), "{text}");
        assert!(!lower.contains("accessible course"), "{text}");
    }
}

#[test]
fn a_well_formed_slide_has_no_findings() {
    let mut course = empty_course();
    let objects = slide(&mut course);
    objects.objects.push(text("t", "Readable", 20.0, "#1F1F1F"));
    objects.objects.push(button("btn", "Continue", "#2563EB"));
    objects.objects.push(image("img", "A cat"));
    let mut demo_video = video("v", false, Some("v.vtt"));
    demo_video.description = Some("Demo video".to_owned());
    objects.objects.push(demo_video);
    objects.objects.push(audio("a", false, Some("a.vtt")));
    assert_eq!(findings(&course), Vec::new());
}

#[test]
fn report_always_includes_the_manual_checks() {
    let report = empty_course().audit();
    assert_eq!(report.manual_checks, MANUAL_CHECKS);
    assert_eq!(report.manual_checks.len(), 7);
}

#[test]
fn audit_covers_master_objects_and_names_the_master() {
    let mut course = empty_course();
    let mut master = course.scenes[0].slides[0].clone();
    master.id = "m1".to_owned();
    master.title = "Brand master".to_owned();
    master.triggers.clear();
    master.layers.clear();
    master.question = None;
    master.objects = vec![image("master-img", "")];
    course.masters.push(master);

    let findings = findings(&course);
    let finding = findings
        .iter()
        .find(|finding| finding.object.as_deref() == Some("master-img"))
        .expect("master image is audited");
    assert_eq!(finding.slide.as_deref(), Some("m1"));
    assert_eq!(finding.check, "alt-text");
    assert!(
        finding.message.contains("Brand master"),
        "{:?}",
        finding.message
    );
}

#[test]
fn audit_contrast_uses_the_master_background() {
    let mut course = empty_course();
    let mut master = course.scenes[0].slides[0].clone();
    master.id = "m1".to_owned();
    master.title = "Dark master".to_owned();
    master.triggers.clear();
    master.layers.clear();
    master.question = None;
    master.background = Some(Color("#FFFFFF".to_owned()));
    let mut text = text("master-text", "White on white", 20.0, "#FFFFFF");
    text.frame = Rect {
        x: 0.0,
        y: 0.0,
        w: 200.0,
        h: 40.0,
    };
    master.objects = vec![text];
    course.masters.push(master);
    course.scenes[0].slides[0].master = Some("m1".to_owned());
    course.scenes[0].slides[0].objects.clear();

    let findings = findings(&course);
    assert!(
        findings.iter().any(|finding| finding.check == "contrast"
            && finding.object.as_deref() == Some("master-text")),
        "{findings:#?}"
    );
}

#[test]
fn shape_text_contrast_uses_the_shape_fill_or_the_slide_when_unfilled() {
    let mut course = empty_course();
    slide(&mut course).objects.push(shape_with_text(
        "on-fill",
        "#FFFFFF",
        "#FFFFFF",
        "White on white",
    ));
    let on_fill = findings(&course);
    assert!(
        on_fill
            .iter()
            .any(|finding| finding.check == "contrast"
                && finding.object.as_deref() == Some("on-fill")),
        "{on_fill:#?}"
    );

    let mut course = empty_course();
    slide(&mut course).objects.push(shape_with_text(
        "no-fill-dark",
        "#00000000",
        "#1F1F1F",
        "Dark on the slide",
    ));
    assert!(
        !findings(&course)
            .iter()
            .any(|finding| finding.check == "contrast"
                && finding.object.as_deref() == Some("no-fill-dark")),
        "{:#?}",
        findings(&course)
    );

    let mut course = empty_course();
    slide(&mut course).objects.push(shape_with_text(
        "no-fill-light",
        "#00000000",
        "#FFFFFF",
        "White on the slide",
    ));
    assert!(
        findings(&course)
            .iter()
            .any(|finding| finding.check == "contrast"
                && finding.object.as_deref() == Some("no-fill-light")),
        "{:#?}",
        findings(&course)
    );
}

#[test]
fn m47_s2_button_label_color_picks_white_on_dark_and_dark_ink_on_light() {
    let parse = |hex: &str| parse_color(&Color(hex.to_owned())).expect("valid color");
    assert_eq!(button_label_color(parse("#1F4E8C"), None), WHITE);
    assert_eq!(button_label_color(parse("#2F6FEB"), None), WHITE);
    assert_eq!(button_label_color(parse("#F2B705"), None), BUTTON_DARK_INK);
    assert_eq!(button_label_color(parse("#FFFFFF"), None), BUTTON_DARK_INK);
}

#[test]
fn m47_s2_button_label_color_handles_transparent_fills() {
    let parse = |hex: &str| parse_color(&Color(hex.to_owned())).expect("valid color");
    let transparent = parse("#00000000");
    let white = parse("#FFFFFF");
    let navy = parse("#1F4E8C");
    let yellow_half = parse("#F2B70580");

    assert_eq!(
        button_label_color(transparent, Some(white)),
        BUTTON_DARK_INK
    );
    assert_eq!(button_label_color(transparent, Some(navy)), WHITE);
    assert_eq!(button_label_color(transparent, None), WHITE);
    assert_eq!(
        button_label_color(yellow_half, Some(white)),
        BUTTON_DARK_INK
    );
}

#[test]
fn m47_s2_audit_yellow_button_passes_and_mid_grey_button_fails_contrast() {
    let make_button = |id: &str, fill: &str| {
        object(
            id,
            ObjectKind::Button {
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                icon: None,
                label: "Continue".to_owned(),
                fill: Color(fill.to_owned()),
                fill_style: None,
                style: None,
                outline: None,
            },
            (100.0, 100.0, 180.0, 48.0),
        )
    };

    let mut yellow_course = empty_course();
    slide(&mut yellow_course)
        .objects
        .push(make_button("yellow-btn", "#F2B705"));
    assert!(
        !findings(&yellow_course)
            .iter()
            .any(|f| f.check == "contrast" && f.object.as_deref() == Some("yellow-btn")),
        "{:#?}",
        findings(&yellow_course)
    );

    let mut grey_course = empty_course();
    slide(&mut grey_course)
        .objects
        .push(make_button("grey-btn", "#7D7D7D"));
    let grey_findings = findings(&grey_course);
    assert!(
        grey_findings.iter().any(|f| {
            f.check == "contrast"
                && f.object.as_deref() == Some("grey-btn")
                && f.severity == AuditSeverity::Error
                && f.criterion == "WCAG 1.4.3"
        }),
        "{grey_findings:#?}"
    );
}

#[test]
fn m50_s4_video_audit_fix_has_no_internal_command_id() {
    let course = Course::from_json(
        r#"{
            "schema_version": 1,
            "id": "course",
            "title": "Course",
            "scenes": [{
                "id": "scene",
                "title": "Scene",
                "slides": [{
                    "id": "slide",
                    "title": "Slide",
                    "objects": [{
                        "id": "vid1",
                        "name": "Video 1",
                        "frame": { "x": 10.0, "y": 10.0, "w": 320.0, "h": 180.0 },
                        "kind": { "type": "video", "src": "video.mp4" }
                    }]
                }]
            }]
        }"#,
    )
    .expect("video course parses");
    let video_finding = findings(&course)
        .into_iter()
        .find(|f| f.check == "video-captions")
        .expect("video-captions finding");
    assert!(
        !video_finding.fix.contains("object.set_captions"),
        "unexpected internal command id in fix: {}",
        video_finding.fix
    );
}

#[test]
fn m50_s4_question_contrast_audit_checks_sequence_matching_likert_and_fillin() {
    let mut course = empty_course();
    course.theme.text = crate::Color("#FFFFFF".into());
    slide(&mut course).question = Some(
        serde_json::from_str(
            r#"{
                "kind": "sequence",
                "prompt": "Order these",
                "choices": [{ "id": "c1", "text": "First", "correct": true }]
            }"#,
        )
        .expect("sequence question"),
    );
    assert!(
        findings(&course)
            .iter()
            .any(|f| f.check == "contrast" && f.message.contains("Choice \"First\"")),
        "expected sequence choice contrast finding"
    );

    slide(&mut course).question = Some(
        serde_json::from_str(
            r#"{
                "kind": "matching",
                "prompt": "Match",
                "choices": [],
                "pairs": [{ "id": "p1", "left": "Alpha", "right": "Beta" }]
            }"#,
        )
        .expect("matching question"),
    );
    let match_findings = findings(&course);
    assert!(
        match_findings
            .iter()
            .any(|f| f.check == "contrast" && f.message.contains("Match item \"Alpha\"")),
        "expected matching left item contrast finding"
    );
    assert!(
        match_findings
            .iter()
            .any(|f| f.check == "contrast" && f.message.contains("Match target \"Beta\"")),
        "expected matching right target contrast finding"
    );

    slide(&mut course).question = Some(
        serde_json::from_str(
            r#"{
                "kind": "likert",
                "prompt": "Rate",
                "points": 0,
                "choices": [{ "id": "l1", "text": "Agree", "correct": false }]
            }"#,
        )
        .expect("likert question"),
    );
    assert!(
        findings(&course)
            .iter()
            .any(|f| f.check == "contrast" && f.message.contains("Choice \"Agree\"")),
        "expected likert choice contrast finding"
    );

    slide(&mut course).question = Some(
        serde_json::from_str(
            r#"{
                "kind": "fill_in",
                "prompt": "Type",
                "choices": [],
                "accepted": ["42"]
            }"#,
        )
        .expect("fill_in question"),
    );
    assert!(
        findings(&course)
            .iter()
            .any(|f| f.check == "contrast" && f.message.contains("Answer input")),
        "expected fill-in answer input contrast finding"
    );
}

#[test]
fn m54_i17_disabled_triggers_ignored_by_autoplay_and_decorative_checks() {
    let mut autoplay_course = empty_course();
    slide(&mut autoplay_course)
        .objects
        .push(audio("narration", true, Some("n.vtt")));
    slide(&mut autoplay_course).triggers.push(Trigger {
        action: Action::PauseMedia {
            object: "narration".to_owned(),
        },
        when: Event::TimelineEnds { layer: None },
        condition: None,
        disabled: true,
    });
    assert!(
        has(&autoplay_course, "autoplay-control"),
        "disabled PauseMedia trigger must not suppress autoplay-control"
    );

    let mut decorative_course = empty_course();
    let mut deco_shape = shape("deco", "#2563EB", (0.0, 0.0, 120.0, 60.0));
    deco_shape.decorative = true;
    slide(&mut decorative_course).objects.push(deco_shape);
    let mut click = click_trigger("deco");
    click.disabled = true;
    slide(&mut decorative_course).triggers.push(click);
    assert!(
        !has(&decorative_course, "decorative-interactive"),
        "disabled Click trigger must not flag decorative object as decorative-interactive"
    );
}

#[test]
fn m54_i17_input_widgets_and_draggables_checked_as_interactive() {
    let widgets: Vec<(&str, Object)> = vec![
        (
            "text_entry",
            object(
                "text_entry",
                ObjectKind::TextEntry {
                    variable: "v_text".to_owned(),
                    placeholder: String::new(),
                    multiline: false,
                    max_chars: 0,
                },
                (0.0, 0.0, 20.0, 20.0),
            ),
        ),
        (
            "slider",
            object(
                "slider",
                ObjectKind::Slider {
                    variable: "v_slider".to_owned(),
                    min: 0.0,
                    max: 10.0,
                    step: 1.0,
                    orientation: crate::Orientation::Horizontal,
                    handle_size: None,
                },
                (0.0, 0.0, 20.0, 20.0),
            ),
        ),
        (
            "dial",
            object(
                "dial",
                ObjectKind::Dial {
                    variable: "v_dial".to_owned(),
                    min: 0.0,
                    max: 10.0,
                    step: 1.0,
                    start_angle: 0.0,
                    end_angle: 270.0,
                },
                (0.0, 0.0, 20.0, 20.0),
            ),
        ),
        (
            "checkbox",
            object(
                "checkbox",
                ObjectKind::Checkbox {
                    variable: "v_check".to_owned(),
                    label: String::new(),
                },
                (0.0, 0.0, 20.0, 20.0),
            ),
        ),
        (
            "radio",
            object(
                "radio",
                ObjectKind::RadioGroup {
                    variable: "v_radio".to_owned(),
                    options: Vec::new(),
                },
                (0.0, 0.0, 20.0, 20.0),
            ),
        ),
        ("draggable", {
            let mut obj = shape("draggable", "#2563EB", (0.0, 0.0, 20.0, 20.0));
            obj.drag = Some(crate::DragSpec::default());
            obj
        }),
    ];

    for (name, obj) in widgets {
        let mut course = empty_course();
        slide(&mut course).objects.push(obj.clone());
        let list = findings(&course);
        assert!(
            list.iter().any(|f| f.check == "control-name"),
            "{name} without label/description must emit control-name"
        );
        assert!(
            list.iter().any(|f| f.check == "target-size"),
            "{name} under 24x24 must emit target-size"
        );

        let mut labelled = empty_course();
        let mut fixed = obj;
        match &mut fixed.kind {
            ObjectKind::Checkbox { label, .. } => *label = "Accept".to_owned(),
            _ => fixed.description = Some("Input control".to_owned()),
        }
        slide(&mut labelled).objects.push(fixed);
        assert!(
            !has(&labelled, "control-name"),
            "{name} with label/description must clear control-name"
        );
    }

    let mut scroll_course = empty_course();
    let mut scroll = object(
        "scroll",
        ObjectKind::ScrollPanel {
            content_height: 400.0,
            bar: crate::ScrollBar::Visible,
        },
        (0.0, 0.0, 200.0, 120.0),
    );
    scroll.name = "Lesson content".to_owned();
    scroll.focus_order = Some(1);
    slide(&mut scroll_course).objects.push(scroll);
    assert!(
        !has(&scroll_course, "control-name"),
        "ScrollPanel with non-empty name must pass control-name"
    );

    slide(&mut scroll_course).groups.push(crate::Group {
        id: "grp".to_owned(),
        name: "Button group".to_owned(),
        interactive: true,
        initial_state: "normal".to_owned(),
        focus_order: Some(1),
        description: None,
        entrance: None,
        exit: None,
        emphasis: Vec::new(),
    });
    let focus_findings = findings(&scroll_course);
    let dup = focus_findings
        .iter()
        .find(|f| f.check == "focus-order")
        .expect("duplicate focus_order between object and Group must warn");
    assert!(dup.message.contains("\"scroll\"") && dup.message.contains("\"grp\""));
}

#[test]
fn m54_i17_contrast_skips_hidden_shapes_and_marks_gradients_and_translucent_unknown() {
    // 1. Text over a hidden dark shape measures contrast against the white slide background.
    let mut hidden_bg_course = empty_course();
    let mut hidden_dark = shape("hidden_dark", "#000000", (0.0, 0.0, 400.0, 100.0));
    hidden_dark.initial_state = "hidden".to_owned();
    slide(&mut hidden_bg_course).objects.push(hidden_dark);
    slide(&mut hidden_bg_course)
        .objects
        .push(text("white_txt", "White", 20.0, "#FFFFFF"));
    assert!(
        has(&hidden_bg_course, "contrast"),
        "white text over hidden dark shape on white slide must fail contrast"
    );

    // 2. Text over a gradient shape produces contrast-manual instead of a bogus solid contrast.
    let mut grad_bg_course = empty_course();
    let mut grad_shape = shape("grad_bg", "#000000", (0.0, 0.0, 400.0, 100.0));
    if let ObjectKind::Shape { fill_style, .. } = &mut grad_shape.kind {
        *fill_style = Some(crate::FillStyle::Linear {
            angle: 0.0,
            stops: vec![
                crate::GradientStop {
                    position: 0.0,
                    color: Color("#000000".to_owned()),
                },
                crate::GradientStop {
                    position: 1.0,
                    color: Color("#FFFFFF".to_owned()),
                },
            ],
        });
    }
    slide(&mut grad_bg_course).objects.push(grad_shape);
    slide(&mut grad_bg_course)
        .objects
        .push(text("txt", "Hello", 20.0, "#FFFFFF"));
    assert!(
        has(&grad_bg_course, "contrast-unknown") && !has(&grad_bg_course, "contrast"),
        "text over gradient shape must emit contrast-unknown"
    );

    // 3. Text inside a translucent (opacity < 1.0) or gradient shape produces contrast-unknown.
    let mut translucent_shape_course = empty_course();
    let mut trans_shape = shape("trans", "#000000", (0.0, 0.0, 400.0, 100.0));
    trans_shape.opacity = 0.5;
    if let ObjectKind::Shape { text, .. } = &mut trans_shape.kind {
        *text = Some(crate::ShapeText {
            text: "Hello".to_owned(),
            style: TextStyle {
                size: 20.0,
                color: Color("#FFFFFF".to_owned()),
                ..TextStyle::default()
            },
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: crate::Autofit::None,
        });
    }
    slide(&mut translucent_shape_course)
        .objects
        .push(trans_shape);
    assert!(
        has(&translucent_shape_course, "contrast-unknown")
            && !has(&translucent_shape_course, "contrast"),
        "text inside translucent shape must emit contrast-unknown"
    );
}

#[test]
fn m66_button_audit_uses_styled_color_size_and_weight() {
    // Low-contrast explicit grey on white button fails contrast.
    let mut low = empty_course();
    let mut btn_low = button("b-low", "Go", "#FFFFFF");
    if let ObjectKind::Button { style, .. } = &mut btn_low.kind {
        *style = Some(TextStyle {
            color: Color("#999999".to_owned()),
            size: 16.0,
            ..TextStyle::default()
        });
    }
    slide(&mut low).objects.push(btn_low);
    assert!(
        has(&low, "contrast"),
        "low-contrast explicit button text colour must fail contrast"
    );

    // 3.1:1 contrast passes at 24px (large text) or 19px bold, fails at 16px normal.
    let mut mid_small = empty_course();
    let mut btn_small = button("b-small", "Go", "#FFFFFF");
    if let ObjectKind::Button { style, .. } = &mut btn_small.kind {
        *style = Some(TextStyle {
            color: Color("#949494".to_owned()), // ~3.03:1 on white
            size: 16.0,
            ..TextStyle::default()
        });
    }
    slide(&mut mid_small).objects.push(btn_small);
    assert!(has(&mid_small, "contrast"));

    let mut mid_large = empty_course();
    let mut btn_large = button("b-large", "Go", "#FFFFFF");
    if let ObjectKind::Button { style, .. } = &mut btn_large.kind {
        *style = Some(TextStyle {
            color: Color("#949494".to_owned()),
            size: 24.0,
            ..TextStyle::default()
        });
    }
    slide(&mut mid_large).objects.push(btn_large);
    assert!(
        !has(&mid_large, "contrast"),
        "24px large button text should pass 3:1 contrast"
    );

    // 19px text fails at weight 400 and passes at weight 700 (effective bold >= 600).
    let mut mid_19_normal = empty_course();
    let mut btn_19_normal = button("b-19-norm", "Go", "#FFFFFF");
    if let ObjectKind::Button { style, .. } = &mut btn_19_normal.kind {
        *style = Some(TextStyle {
            color: Color("#949494".to_owned()),
            size: 19.0,
            bold: false,
            weight: Some(400),
            ..TextStyle::default()
        });
    }
    slide(&mut mid_19_normal).objects.push(btn_19_normal);
    assert!(
        has(&mid_19_normal, "contrast"),
        "19px regular button text should fail 4.5:1 contrast"
    );

    let mut mid_19_heavy = empty_course();
    let mut btn_19_heavy = button("b-19-heavy", "Go", "#FFFFFF");
    if let ObjectKind::Button { style, .. } = &mut btn_19_heavy.kind {
        *style = Some(TextStyle {
            color: Color("#949494".to_owned()),
            size: 19.0,
            bold: false,
            weight: Some(700),
            ..TextStyle::default()
        });
    }
    slide(&mut mid_19_heavy).objects.push(btn_19_heavy);
    assert!(
        !has(&mid_19_heavy, "contrast"),
        "19px weight-700 button text should pass 3:1 large-bold contrast"
    );

    // Translucent foreground is composited over the button fill.
    let mut trans_fg = empty_course();
    let mut btn_trans = button("b-trans", "Go", "#000000");
    if let ObjectKind::Button { style, .. } = &mut btn_trans.kind {
        *style = Some(TextStyle {
            color: Color("#FFFFFF40".to_owned()), // 25% white over black -> low contrast
            size: 16.0,
            ..TextStyle::default()
        });
    }
    slide(&mut trans_fg).objects.push(btn_trans);
    assert!(
        has(&trans_fg, "contrast"),
        "translucent white text over black button must be composited and fail contrast"
    );
}

#[test]
fn m67_s2_audit_hotspot_alternative_none_only_correct_mixed_outside_overlap() {
    let make_hotspot = |regions: Vec<crate::HotspotRegion>| {
        let mut c = empty_course();
        let s = slide(&mut c);
        s.objects.push(object(
            "img1",
            ObjectKind::Image {
                zoomable: false,
                adjust: None,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                frame: None,
                src: "map.png".to_owned(),
                alt: "Map".to_owned(),
                crop: None,
                outline: None,
                shape: None,
                compression: None,
            },
            (100.0, 100.0, 400.0, 300.0),
        ));
        s.question = Some(
            serde_json::from_value(serde_json::json!({
                "kind": "hotspot",
                "prompt": "Select the port",
                "choices": [],
                "hotspot_image": "img1",
                "regions": regions
            }))
            .expect("hotspot question"),
        );
        c
    };
    let hotspot_findings = |c: &Course| -> Vec<AuditFinding> {
        findings(c)
            .into_iter()
            .filter(|f| f.check == "hotspot-alternative")
            .collect()
    };

    // 1. Zero labels -> warning.
    let c_none = make_hotspot(vec![crate::HotspotRegion {
        id: "r1".to_owned(),
        shape: crate::HotspotShape::Rect,
        x: 150.0,
        y: 150.0,
        w: 60.0,
        h: 40.0,
        correct: true,
        label: String::new(),
    }]);
    let f_none = hotspot_findings(&c_none);
    assert_eq!(f_none.len(), 1);
    assert_eq!(f_none[0].severity, AuditSeverity::Warning);

    // 2. Only correct regions labelled -> warning.
    let c_only_correct = make_hotspot(vec![
        crate::HotspotRegion {
            id: "r1".to_owned(),
            shape: crate::HotspotShape::Rect,
            x: 150.0,
            y: 150.0,
            w: 60.0,
            h: 40.0,
            correct: true,
            label: "Harbor".to_owned(),
        },
        crate::HotspotRegion {
            id: "r2".to_owned(),
            shape: crate::HotspotShape::Rect,
            x: 250.0,
            y: 150.0,
            w: 60.0,
            h: 40.0,
            correct: false,
            label: String::new(),
        },
    ]);
    let f_only_correct = hotspot_findings(&c_only_correct);
    assert_eq!(f_only_correct.len(), 1);
    assert!(f_only_correct[0].message.contains("incorrect"));

    // 3. Outside hotspot image centre -> warning.
    let c_outside = make_hotspot(vec![
        crate::HotspotRegion {
            id: "r1".to_owned(),
            shape: crate::HotspotShape::Rect,
            x: 150.0,
            y: 150.0,
            w: 60.0,
            h: 40.0,
            correct: true,
            label: "Harbor".to_owned(),
        },
        crate::HotspotRegion {
            id: "r2".to_owned(),
            shape: crate::HotspotShape::Rect,
            x: 10.0,
            y: 10.0,
            w: 40.0,
            h: 40.0,
            correct: false,
            label: "Off-image".to_owned(),
        },
    ]);
    let f_outside = hotspot_findings(&c_outside);
    assert_eq!(f_outside.len(), 1);
    assert!(f_outside[0].message.contains("outside"));

    // 4. Incorrect region whose centre overlaps a correct region -> warning.
    let c_overlap = make_hotspot(vec![
        crate::HotspotRegion {
            id: "r1".to_owned(),
            shape: crate::HotspotShape::Rect,
            x: 150.0,
            y: 150.0,
            w: 100.0,
            h: 100.0,
            correct: true,
            label: "Harbor".to_owned(),
        },
        crate::HotspotRegion {
            id: "r2".to_owned(),
            shape: crate::HotspotShape::Rect,
            x: 170.0,
            y: 170.0,
            w: 40.0,
            h: 40.0,
            correct: false,
            label: "Dock".to_owned(),
        },
    ]);
    let f_overlap = hotspot_findings(&c_overlap);
    assert_eq!(f_overlap.len(), 1);
    assert!(f_overlap[0].message.contains("grade as correct"));

    // 5. Valid mixed labels inside image and non-overlapping -> zero warnings.
    let c_valid = make_hotspot(vec![
        crate::HotspotRegion {
            id: "r1".to_owned(),
            shape: crate::HotspotShape::Rect,
            x: 150.0,
            y: 150.0,
            w: 60.0,
            h: 40.0,
            correct: true,
            label: "Harbor".to_owned(),
        },
        crate::HotspotRegion {
            id: "r2".to_owned(),
            shape: crate::HotspotShape::Ellipse,
            x: 300.0,
            y: 200.0,
            w: 60.0,
            h: 40.0,
            correct: false,
            label: "Lighthouse".to_owned(),
        },
    ]);
    assert!(hotspot_findings(&c_valid).is_empty());
}

#[test]
fn m67_s7_control_name_warns_on_undescribed_video_and_unnamed_interactive_group() {
    // 1. Bare undescribed video -> Warning; described video -> clean.
    let mut c = empty_course();
    let s = slide(&mut c);
    s.objects.push(video("v_bare", false, Some("v.vtt")));
    let mut v_desc = video("v_desc", false, Some("v.vtt"));
    v_desc.description = Some("Safety demonstration".to_owned());
    s.objects.push(v_desc);

    let f = findings(&c);
    let bare_findings: Vec<_> = f
        .iter()
        .filter(|x| x.check == "control-name" && x.object.as_deref() == Some("v_bare"))
        .collect();
    assert_eq!(bare_findings.len(), 1);
    assert_eq!(bare_findings[0].severity, AuditSeverity::Warning);
    assert!(!f.iter().any(|x| x.object.as_deref() == Some("v_desc")));

    // 2. Clickable undescribed video -> Error.
    let mut c_click = empty_course();
    let s_click = slide(&mut c_click);
    s_click.objects.push(video("v_click", false, Some("v.vtt")));
    s_click.triggers.push(click_trigger("v_click"));
    let f_click = findings(&c_click);
    let click_findings: Vec<_> = f_click
        .iter()
        .filter(|x| x.check == "control-name" && x.object.as_deref() == Some("v_click"))
        .collect();
    assert_eq!(click_findings.len(), 1);
    assert_eq!(click_findings[0].severity, AuditSeverity::Error);

    // 3. Unnamed interactive group -> Warning; group with labelled member -> clean.
    let mut c_grp = empty_course();
    let s_grp = slide(&mut c_grp);
    s_grp.groups.push(crate::Group {
        id: "g_unnamed".to_owned(),
        name: String::new(),
        description: None,
        interactive: true,
        initial_state: "normal".to_owned(),
        focus_order: None,
        entrance: None,
        exit: None,
        emphasis: Vec::new(),
    });
    let mut shape_obj = button("m_unnamed", "", "#2563EB");
    shape_obj.group = Some("g_unnamed".to_owned());
    s_grp.objects.push(shape_obj);

    s_grp.groups.push(crate::Group {
        id: "g_named".to_owned(),
        name: String::new(),
        description: None,
        interactive: true,
        initial_state: "normal".to_owned(),
        focus_order: None,
        entrance: None,
        exit: None,
        emphasis: Vec::new(),
    });
    let mut labelled_member = button("m_named", "Continue", "#2563EB");
    labelled_member.group = Some("g_named".to_owned());
    s_grp.objects.push(labelled_member);

    let f_grp = findings(&c_grp);
    let grp_warnings: Vec<_> = f_grp
        .iter()
        .filter(|x| x.check == "control-name" && x.severity == AuditSeverity::Warning)
        .collect();
    assert_eq!(grp_warnings.len(), 1);
    assert!(grp_warnings[0].message.contains("g_unnamed"));
}

#[test]
fn m67_s8_timed_advance_warns_on_auto_jump_and_timer_end_skips_paused_and_next_requirement() {
    let timed_findings = |c: &Course| -> Vec<_> {
        findings(c)
            .into_iter()
            .filter(|f| f.check == "timed-advance")
            .collect()
    };

    // 1. TimelineEnds -> JumpToSlide warns.
    let mut c = empty_course();
    let s = slide(&mut c);
    s.duration_ms = 5000;
    s.triggers.push(crate::Trigger {
        when: crate::Event::TimelineEnds { layer: None },
        action: crate::Action::JumpToSlide {
            target: crate::SlideTarget::Next,
        },
        condition: None,
        disabled: false,
    });
    let f = timed_findings(&c);
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].severity, AuditSeverity::Warning);
    assert_eq!(f[0].criterion, "WCAG 2.2.1");

    // 2. Same with Click -> PauseTimeline suppresses warning.
    c.scenes[0].slides[0].triggers.push(crate::Trigger {
        when: crate::Event::Click {
            object: "btn".to_owned(),
        },
        action: crate::Action::PauseTimeline { timeline: None },
        condition: None,
        disabled: false,
    });
    assert!(timed_findings(&c).is_empty());

    // 3. TimelineReaches -> ExitCourse warns.
    let mut c2 = empty_course();
    let s2 = slide(&mut c2);
    s2.duration_ms = 5000;
    s2.triggers.push(crate::Trigger {
        when: crate::Event::TimelineReaches {
            ms: 4000,
            layer: None,
            cue: None,
        },
        action: crate::Action::ExitCourse,
        condition: None,
        disabled: false,
    });
    assert_eq!(timed_findings(&c2).len(), 1);

    // 4. TimerEnds -> SubmitQuestion without pause/reset warns.
    let mut c3 = empty_course();
    let s3 = slide(&mut c3);
    s3.triggers.push(crate::Trigger {
        when: crate::Event::TimerEnds {
            timer: "quiz_timer".to_owned(),
        },
        action: crate::Action::SubmitQuestion,
        condition: None,
        disabled: false,
    });
    assert_eq!(timed_findings(&c3).len(), 1);

    // 5. TimerEnds with PauseTimer for the same timer suppresses warning.
    c3.scenes[0].slides[0].triggers.push(crate::Trigger {
        when: crate::Event::Click {
            object: "pause_btn".to_owned(),
        },
        action: crate::Action::PauseTimer {
            timer: "quiz_timer".to_owned(),
        },
        condition: None,
        disabled: false,
    });
    assert!(timed_findings(&c3).is_empty());

    // 6. TimerEnds with ResetTimer for the same timer suppresses warning.
    c3.scenes[0].slides[0].triggers[1].action = crate::Action::ResetTimer {
        timer: "quiz_timer".to_owned(),
    };
    assert!(timed_findings(&c3).is_empty());

    // 7. TimerEnds -> ShowLayer does not warn.
    let mut c4 = empty_course();
    let s4 = slide(&mut c4);
    s4.triggers.push(crate::Trigger {
        when: crate::Event::TimerEnds {
            timer: "hint_timer".to_owned(),
        },
        action: crate::Action::ShowLayer {
            layer: "hint".to_owned(),
        },
        condition: None,
        disabled: false,
    });
    assert!(timed_findings(&c4).is_empty());

    // 8. NextRequirement::TimelineEnds does not warn.
    let mut c5 = empty_course();
    let s5 = slide(&mut c5);
    s5.duration_ms = 5000;
    s5.player = Some(crate::SlidePlayerOverrides {
        next_requires: Some(crate::NextRequirement::TimelineEnds),
        ..Default::default()
    });
    assert!(timed_findings(&c5).is_empty());
}

#[test]
fn media_that_start_hidden_do_not_need_autoplay_control() {
    for (initial, eye) in [("hidden", false), ("normal", true)] {
        let mut course = empty_course();
        let mut v = video("v", true, Some("v.vtt"));
        v.initial_state = initial.to_owned();
        v.editor_hidden = eye;
        slide(&mut course).objects.push(v);
        assert!(!has(&course, "autoplay-control"), "{initial} {eye}");
    }
}

#[test]
fn m76_s4_toggle_media_satisfies_autoplay_control_audit() {
    let mut course = empty_course();
    slide(&mut course)
        .objects
        .push(audio("narration", true, Some("n.vtt")));
    assert!(
        has(&course, "autoplay-control"),
        "autoplay audio without control should warn"
    );

    slide(&mut course).triggers.push(Trigger {
        action: Action::ToggleMedia {
            object: "narration".to_owned(),
        },
        when: Event::Click {
            object: "narration".to_owned(),
        },
        condition: None,
        disabled: true,
    });
    assert!(
        has(&course, "autoplay-control"),
        "disabled ToggleMedia trigger must not suppress autoplay-control"
    );

    slide(&mut course).triggers[0].disabled = false;
    assert!(
        !has(&course, "autoplay-control"),
        "enabled ToggleMedia trigger should satisfy autoplay-control"
    );
}

#[test]
fn master_placeholders_are_not_audited() {
    // Placeholders never draw and have no accessibility node: an empty-src
    // picture placeholder is not missing alt text, and a media placeholder
    // is not missing captions.
    let mut course = empty_course();
    let mut master = slide(&mut course).clone();
    master.id = "m1".into();
    let mut picture = image("ph_pic", "");
    if let ObjectKind::Image { src, .. } = &mut picture.kind {
        src.clear();
    }
    picture.placeholder = Some(crate::PlaceholderKind::Picture);
    let mut media = video("ph_media", false, None);
    media.placeholder = Some(crate::PlaceholderKind::Media);
    let mut text_ph = text("ph_text", "", 24.0, "#FF0000");
    text_ph.placeholder = Some(crate::PlaceholderKind::Text);
    master.objects = vec![picture, media, text_ph];
    slide(&mut course).master = Some("m1".into());
    course.masters.push(master);
    let found = findings(&course);
    assert!(
        found
            .iter()
            .all(|f| f.object.as_deref().is_none_or(|id| !id.starts_with("ph_"))),
        "no finding may reference a placeholder: {found:?}"
    );
}

#[test]
fn m91_t3_contrast_check_pass_fail_large_text_and_unknown_backdrop() {
    let mut course = empty_course();
    let s = slide(&mut course);
    s.background = Some(Color("#FFFFFF".to_owned()));

    // Black on white passes normal 4.5:1 threshold.
    let black_text = text("t_pass", "Hello", 16.0, "#000000");
    // Light grey on white fails 4.5:1 threshold.
    let low_text = text("t_fail", "Faint", 16.0, "#BBBBBB");
    // 24px bold grey (~3.95:1) passes large-text 3.0:1 threshold.
    let mut large_text = text("t_large", "Large", 24.0, "#808080");
    if let ObjectKind::Text { style, .. } = &mut large_text.kind {
        style.bold = true;
    }

    // Text over an opaque dark shape uses the shape fill as backdrop.
    let dark_shape = object(
        "bg_shape",
        ObjectKind::Shape {
            shape: ShapeKind::Rectangle,
            fill: Color("#111111".to_owned()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: Vec::new(),
            reflection: None,
            soft_edge: None,
            effect_3d: None,
        },
        (0.0, 0.0, 400.0, 100.0),
    );
    let white_on_dark = text("t_on_dark", "On dark", 16.0, "#FFFFFF");

    // Text over an image returns Unknown.
    let mut bg_img = object(
        "bg_img",
        ObjectKind::Image {
            src: "pic.png".to_owned(),
            alt: "Photo".to_owned(),
            crop: None,
            shape: None,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            outline: None,
            zoomable: false,
            frame: None,
            compression: None,
        },
        (500.0, 0.0, 300.0, 100.0),
    );
    bg_img.frame = Rect {
        x: 500.0,
        y: 0.0,
        w: 300.0,
        h: 100.0,
    };
    let mut text_on_img = text("t_on_img", "Over photo", 16.0, "#000000");
    text_on_img.frame = Rect {
        x: 520.0,
        y: 10.0,
        w: 200.0,
        h: 40.0,
    };

    s.objects = vec![
        black_text,
        low_text,
        large_text,
        dark_shape,
        white_on_dark,
        bg_img,
        text_on_img,
    ];

    let s_ref = &course.scenes[0].slides[0];
    let pass = check_selection_contrast(&course, s_ref, "t_pass");
    assert_eq!(pass.status, ContrastStatus::Pass);
    assert!(pass.ratio.is_some_and(|r| r > 20.0));
    assert!(!pass.large_text);

    let fail = check_selection_contrast(&course, s_ref, "t_fail");
    assert_eq!(fail.status, ContrastStatus::Fail);
    assert!(fail.ratio.is_some_and(|r| r < 2.5));

    let large = check_selection_contrast(&course, s_ref, "t_large");
    assert!(large.large_text);
    assert_eq!(large.required_ratio, LARGE_CONTRAST);
    assert_eq!(large.status, ContrastStatus::Pass);

    let on_dark = check_selection_contrast(&course, s_ref, "t_on_dark");
    assert_eq!(on_dark.status, ContrastStatus::Pass);
    assert_eq!(
        on_dark.background,
        Some(Rgba {
            r: 17,
            g: 17,
            b: 17,
            a: 255
        })
    );

    let on_img = check_selection_contrast(&course, s_ref, "t_on_img");
    assert!(matches!(on_img.status, ContrastStatus::Unknown { .. }));
}

#[test]
fn m91_t3_contrast_check_table_style_empty_cells_and_opacity() {
    let mut course = empty_course();
    let s = slide(&mut course);
    s.background = Some(Color("#FFFFFF".to_owned()));

    let mut bg_img = image("bg_img", "Photo");
    bg_img.frame = Rect {
        x: 0.0,
        y: 0.0,
        w: 400.0,
        h: 300.0,
    };

    // (a) Dark1 styled table with header_row: true and default TextStyle header text
    // uses the table style's white text colour over the dark header fill -> Pass.
    let dark_table = object(
        "tbl_dark",
        ObjectKind::Table {
            columns: vec![1.0],
            rows: vec![crate::TableRow {
                height: 1.0,
                cells: vec![crate::TableCell {
                    text: "Header".to_owned(),
                    style: TextStyle::default(),
                    ..crate::TableCell::default()
                }],
            }],
            borders: crate::TableBorders::default(),
            header_row: true,
            plain_header: false,
            total_row: false,
            first_column: false,
            last_column: false,
            banded_rows: false,
            banded_columns: false,
            style: Some(crate::TableStyle {
                preset: crate::TablePreset::Dark1,
                color: Color("#2F6FEB".to_owned()),
            }),
        },
        (500.0, 20.0, 200.0, 80.0),
    );

    // (b) Table over an image whose only populated cell has an opaque solid fill:
    // empty transparent cells must not trigger premature Unknown.
    let partial_table = object(
        "tbl_partial",
        ObjectKind::Table {
            columns: vec![1.0, 1.0],
            rows: vec![crate::TableRow {
                height: 1.0,
                cells: vec![
                    crate::TableCell::default(),
                    crate::TableCell {
                        text: "Visible".to_owned(),
                        style: TextStyle {
                            size: 16.0,
                            color: Color("#000000".to_owned()),
                            ..TextStyle::default()
                        },
                        fill: Some(Color("#FFFFFF".to_owned())),
                        ..crate::TableCell::default()
                    },
                ],
            }],
            borders: crate::TableBorders::default(),
            header_row: false,
            plain_header: false,
            total_row: false,
            first_column: false,
            last_column: false,
            banded_rows: false,
            banded_columns: false,
            style: None,
        },
        (20.0, 20.0, 200.0, 80.0),
    );

    // (c) Empty table over an image reports "Table has no text to check."
    let empty_table = object(
        "tbl_empty",
        ObjectKind::Table {
            columns: vec![1.0],
            rows: vec![crate::TableRow {
                height: 1.0,
                cells: vec![crate::TableCell::default()],
            }],
            borders: crate::TableBorders::default(),
            header_row: false,
            plain_header: false,
            total_row: false,
            first_column: false,
            last_column: false,
            banded_rows: false,
            banded_columns: false,
            style: None,
        },
        (20.0, 120.0, 200.0, 80.0),
    );

    // (d) Translucent table reports Unknown.
    let mut translucent_table = dark_table.clone();
    translucent_table.id = "tbl_translucent".to_owned();
    translucent_table.opacity = 0.5;

    s.objects = vec![
        bg_img,
        dark_table,
        partial_table,
        empty_table,
        translucent_table,
    ];
    let s_ref = &course.scenes[0].slides[0];

    let dark = check_selection_contrast(&course, s_ref, "tbl_dark");
    assert_eq!(dark.status, ContrastStatus::Pass);
    assert_eq!(dark.foreground, Some(WHITE));

    let partial = check_selection_contrast(&course, s_ref, "tbl_partial");
    assert_eq!(partial.status, ContrastStatus::Pass);
    assert_eq!(partial.background, Some(WHITE));

    let empty = check_selection_contrast(&course, s_ref, "tbl_empty");
    assert_eq!(
        empty.status,
        ContrastStatus::Unknown {
            reason: "Table has no text to check.".to_owned()
        }
    );

    let translucent = check_selection_contrast(&course, s_ref, "tbl_translucent");
    assert_eq!(
        translucent.status,
        ContrastStatus::Unknown {
            reason: "Table is translucent.".to_owned()
        }
    );
}

#[test]
fn m91_t3_contrast_check_button_fill_style_hide_base_layer_and_marker_runs() {
    let mut course = empty_course();
    let s = slide(&mut course);
    s.background = Some(Color("#FFFFFF".to_owned()));

    // Button with gradient fill_style returns Unknown.
    let mut grad_btn = button("btn_grad", "Continue", "#1D4ED8");
    if let ObjectKind::Button { fill_style, .. } = &mut grad_btn.kind {
        *fill_style = Some(crate::FillStyle::Linear {
            angle: 90.0,
            stops: vec![
                crate::GradientStop {
                    position: 0.0,
                    color: Color("#1D4ED8".to_owned()),
                },
                crate::GradientStop {
                    position: 1.0,
                    color: Color("#9333EA".to_owned()),
                },
            ],
        });
    }

    // Translucent button returns Unknown.
    let mut translucent_btn = button("btn_trans", "Continue", "#1D4ED8");
    translucent_btn.opacity = 0.7;

    // Base-layer image covering (0, 0, 400, 100).
    let mut bg_img = image("base_img", "Photo");
    bg_img.frame = Rect {
        x: 0.0,
        y: 0.0,
        w: 400.0,
        h: 100.0,
    };

    // Marker whose text lives only in `runs` (empty title and body) with hostile run.size.
    let runs_marker = object(
        "m_runs",
        ObjectKind::Marker {
            title: String::new(),
            body: String::new(),
            runs: vec![TextRun {
                text: "Run-only note".to_owned(),
                bold: Some(false),
                weight: None,
                italic: None,
                underline: None,
                strikethrough: None,
                baseline: None,
                letter_spacing: None,
                size: Some(f32::NAN),
                color: Some(Color("#000000".to_owned())),
                link: None,
                font: None,
                highlight: None,
                shadow: None,
                caps: None,
                underline_style: None,
                underline_color: None,
            }],
            paragraphs: Vec::new(),
            icon: crate::MarkerIcon::Info,
            color: None,
            label_width: None,
            label_side: None,
        },
        (500.0, 20.0, 32.0, 32.0),
    );

    s.objects = vec![grad_btn, translucent_btn, bg_img, runs_marker];

    // Layer with hide_base_objects: true holding black text positioned over base_img.
    s.layers.push(crate::Layer {
        id: "layer_hide".to_owned(),
        name: "Modal".to_owned(),
        duration_ms: 5000,
        objects: vec![text("layer_txt", "Layer text", 16.0, "#000000")],
        triggers: Vec::new(),
        hide_other_layers: true,
        pause_base_timeline: false,
        prevent_base_clicks: false,
        hide_base_objects: true,
        hidden_base_objects: Vec::new(),
        hide_when_timeline_ends: false,
        allow_seek: crate::SeekMode::Auto,
        revisit: crate::RevisitMode::Auto,
        cue_points: Vec::new(),
        groups: Vec::new(),
        presentation: crate::LayerPresentation::Standard,
        dialog_label: None,
        dialog_description: None,
    });

    let s_ref = &course.scenes[0].slides[0];

    let grad = check_selection_contrast(&course, s_ref, "btn_grad");
    assert!(matches!(grad.status, ContrastStatus::Unknown { .. }));

    let trans = check_selection_contrast(&course, s_ref, "btn_trans");
    assert!(matches!(trans.status, ContrastStatus::Unknown { .. }));

    let layer_txt = check_selection_contrast(&course, s_ref, "layer_txt");
    assert_eq!(layer_txt.status, ContrastStatus::Pass);
    assert_eq!(layer_txt.background, Some(WHITE));

    let marker = check_selection_contrast(&course, s_ref, "m_runs");
    assert_eq!(marker.status, ContrastStatus::Pass);
    assert!(marker.ratio.is_some_and(|r| r > 20.0));
}

#[test]
fn m92_t3_table_contrast_follows_total_first_last_and_banded_columns() {
    let mut course = empty_course();
    let cell = |text: &str, fill: Option<&str>| crate::TableCell {
        text: text.to_owned(),
        style: TextStyle {
            size: 14.0,
            color: Color("#000000".to_owned()),
            ..TextStyle::default()
        },
        fill: fill.map(|c| Color(c.to_owned())),
        ..crate::TableCell::default()
    };

    // 1. first_column + cell.fill override:
    //    Light2 gives first_column #2F6FEB fill + white text -> Pass, while overriding
    //    cell.fill to #FFFFFF keeps Light2's white style text -> Fail.
    let styled_table = object(
        "tbl_opts",
        ObjectKind::Table {
            columns: vec![0.25, 0.25, 0.25, 0.25],
            rows: vec![
                crate::TableRow {
                    height: 0.34,
                    cells: vec![
                        cell("First", None),
                        cell("Body", None),
                        cell("BandCol", None),
                        cell("Last", None),
                    ],
                },
                crate::TableRow {
                    height: 0.33,
                    cells: vec![
                        cell("First2", None),
                        cell("Mid", None),
                        cell("Band2", None),
                        cell("Last2", None),
                    ],
                },
                crate::TableRow {
                    height: 0.33,
                    cells: vec![
                        cell("TotFirst", None),
                        cell("Total", None),
                        cell("Total2", None),
                        cell("TotLast", None),
                    ],
                },
            ],
            borders: crate::TableBorders::default(),
            header_row: false,
            plain_header: false,
            total_row: true,
            first_column: true,
            last_column: true,
            banded_rows: false,
            banded_columns: true,
            style: Some(crate::TableStyle {
                preset: crate::TablePreset::Light2,
                color: Color("#2F6FEB".to_owned()),
            }),
        },
        (40.0, 40.0, 400.0, 180.0),
    );

    let mut override_table = styled_table.clone();
    override_table.id = "tbl_override".to_owned();
    if let ObjectKind::Table { rows, .. } = &mut override_table.kind {
        rows[0].cells[0].fill = Some(Color("#FFFFFF".to_owned()));
    }

    // 2. last_column isolated: Light2 with only last_column toggled and white cell.fill on col 1.
    let make_last_col = |id: &str, last_column: bool| {
        object(
            id,
            ObjectKind::Table {
                columns: vec![0.5, 0.5],
                rows: vec![crate::TableRow {
                    height: 1.0,
                    cells: vec![cell("", None), cell("Last", Some("#FFFFFF"))],
                }],
                borders: crate::TableBorders::default(),
                header_row: false,
                plain_header: false,
                total_row: false,
                first_column: false,
                last_column,
                banded_rows: false,
                banded_columns: false,
                style: Some(crate::TableStyle {
                    preset: crate::TablePreset::Light2,
                    color: Color("#2F6FEB".to_owned()),
                }),
            },
            (40.0, 230.0, 200.0, 60.0),
        )
    };

    // 3. total_row fill isolated: 2-row Dark2 with mid-light accent #60A5FA and text only in row 1.
    //    Plain body fill (#60A5FA) fails white text contrast (~2.54:1); total_row shade(0.5) passes.
    let make_total_fill = |id: &str, total_row: bool| {
        object(
            id,
            ObjectKind::Table {
                columns: vec![1.0],
                rows: vec![
                    crate::TableRow {
                        height: 0.5,
                        cells: vec![cell("", None)],
                    },
                    crate::TableRow {
                        height: 0.5,
                        cells: vec![cell("Total", None)],
                    },
                ],
                borders: crate::TableBorders::default(),
                header_row: false,
                plain_header: false,
                total_row,
                first_column: false,
                last_column: false,
                banded_rows: false,
                banded_columns: false,
                style: Some(crate::TableStyle {
                    preset: crate::TablePreset::Dark2,
                    color: Color("#60A5FA".to_owned()),
                }),
            },
            (260.0, 230.0, 200.0, 100.0),
        )
    };

    // 4. total_row bold isolated: 2-row Light1 with 19 px non-bold #808080 text (~3.95:1 on white)
    //    only in row 1. Style bold lowers WCAG AA threshold from 4.5 to 3.0 (large_text = true).
    let make_total_bold = |id: &str, total_row: bool| {
        let mut total_cell = cell("Total", None);
        total_cell.style.size = 19.0;
        total_cell.style.bold = false;
        total_cell.style.color = Color("#808080".to_owned());
        object(
            id,
            ObjectKind::Table {
                columns: vec![1.0],
                rows: vec![
                    crate::TableRow {
                        height: 0.5,
                        cells: vec![cell("", None)],
                    },
                    crate::TableRow {
                        height: 0.5,
                        cells: vec![total_cell],
                    },
                ],
                borders: crate::TableBorders::default(),
                header_row: false,
                plain_header: false,
                total_row,
                first_column: false,
                last_column: false,
                banded_rows: false,
                banded_columns: false,
                style: Some(crate::TableStyle {
                    preset: crate::TablePreset::Light1,
                    color: Color("#2F6FEB".to_owned()),
                }),
            },
            (40.0, 350.0, 200.0, 100.0),
        )
    };

    // 5. banded_columns isolated: 1x2 Light2 with text only in col 1 (no other options).
    let make_banded_col = |id: &str, banded_columns: bool| {
        object(
            id,
            ObjectKind::Table {
                columns: vec![0.5, 0.5],
                rows: vec![crate::TableRow {
                    height: 1.0,
                    cells: vec![cell("", None), cell("BandCol", None)],
                }],
                borders: crate::TableBorders::default(),
                header_row: false,
                plain_header: false,
                total_row: false,
                first_column: false,
                last_column: false,
                banded_rows: false,
                banded_columns,
                style: Some(crate::TableStyle {
                    preset: crate::TablePreset::Light2,
                    color: Color("#2F6FEB".to_owned()),
                }),
            },
            (260.0, 350.0, 200.0, 60.0),
        )
    };

    course.scenes[0].slides[0].objects = vec![
        styled_table,
        override_table,
        make_last_col("tbl_last_on", true),
        make_last_col("tbl_last_off", false),
        make_total_fill("tbl_tot_fill_on", true),
        make_total_fill("tbl_tot_fill_off", false),
        make_total_bold("tbl_tot_bold_on", true),
        make_total_bold("tbl_tot_bold_off", false),
        make_banded_col("tbl_band_col_on", true),
        make_banded_col("tbl_band_col_off", false),
    ];
    let s_ref = &course.scenes[0].slides[0];

    let check_opts = check_selection_contrast(&course, s_ref, "tbl_opts");
    assert_eq!(check_opts.status, ContrastStatus::Pass);

    let check_override = check_selection_contrast(&course, s_ref, "tbl_override");
    assert_eq!(check_override.status, ContrastStatus::Fail);

    let last_on = check_selection_contrast(&course, s_ref, "tbl_last_on");
    let last_off = check_selection_contrast(&course, s_ref, "tbl_last_off");
    assert_eq!(last_on.status, ContrastStatus::Fail);
    assert_eq!(last_off.status, ContrastStatus::Pass);

    let tot_fill_on = check_selection_contrast(&course, s_ref, "tbl_tot_fill_on");
    let tot_fill_off = check_selection_contrast(&course, s_ref, "tbl_tot_fill_off");
    assert_eq!(tot_fill_on.status, ContrastStatus::Pass);
    assert_eq!(tot_fill_off.status, ContrastStatus::Fail);
    assert_ne!(tot_fill_on.background, tot_fill_off.background);

    let tot_bold_on = check_selection_contrast(&course, s_ref, "tbl_tot_bold_on");
    let tot_bold_off = check_selection_contrast(&course, s_ref, "tbl_tot_bold_off");
    assert!(tot_bold_on.large_text);
    assert_eq!(tot_bold_on.status, ContrastStatus::Pass);
    assert!(!tot_bold_off.large_text);
    assert_eq!(tot_bold_off.status, ContrastStatus::Fail);

    let band_col_on = check_selection_contrast(&course, s_ref, "tbl_band_col_on");
    let band_col_off = check_selection_contrast(&course, s_ref, "tbl_band_col_off");
    assert_eq!(band_col_off.background, Some(WHITE));
    assert_ne!(band_col_on.background, Some(WHITE));
    assert_ne!(band_col_on.background, band_col_off.background);
    assert!(band_col_on.ratio < band_col_off.ratio);
}
