use crate::{Course, Event, Severity, Trigger};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

fn m100_s15b_course() -> Course {
    Course::from_json(&serde_json::json!({
        "schema_version":1,"id":"c","title":"Course","slide_size":{"w":800,"h":600},
        "masters":[{"id":"layout","title":"Layout","objects":[{"id":"title","placeholder":"title","kind":{"type":"text","text":"Title"},"frame":{"x":10,"y":10,"w":700,"h":40}}]}],
        "scenes":[{"id":"scene","title":"Scene","slides":[{"id":"s","title":"Slide 1","master":"layout","question":crate::scaffold::default_multiple_choice_question(),"triggers":[{"action":{"action":"submit_question"},"when":{"event":"submit"}}]}]}]
    }).to_string()).unwrap()
}

#[test]
fn m100_s15c_model_omits_empty_and_validates_hidden_placeholders() {
    let mut c = Course::from_json(HELLO).unwrap();
    assert!(!c.to_json().unwrap().contains("hidden_placeholders"));
    let mut m = c.scenes[0].slides[0].clone();
    m.id = "layout".into();
    m.objects = vec![serde_json::from_value(serde_json::json!({"id":"ph","placeholder":"text","kind":{"type":"text","text":""},"frame":{"x":10,"y":10,"w":200,"h":80}})).unwrap()];
    c.masters.push(m.clone());
    let slide = &mut c.scenes[0].slides[0];
    slide.master = Some(m.id.clone());
    slide.hidden_placeholders = vec!["ph".into()];
    let slide = &c.scenes[0].slides[0];
    assert_eq!(c.all_slide_placeholders(slide).len(), 1);
    assert!(c.slide_placeholders(slide).is_empty());
    let issue = |course: &Course, severity| {
        course
            .validate()
            .iter()
            .any(|i| i.severity == severity && i.path.ends_with("/hidden_placeholders"))
    };
    for ids in [
        vec!["".into()],
        vec![" ".into()],
        vec!["x".repeat(129)],
        vec!["ph".into(); 2],
        (0..257).map(|n| n.to_string()).collect(),
    ] {
        c.scenes[0].slides[0].hidden_placeholders = ids;
        assert!(issue(&c, crate::Severity::Error));
    }
    c.scenes[0].slides[0].hidden_placeholders = vec!["unknown".into()];
    assert!(issue(&c, crate::Severity::Warning));
    c.masters[0].hidden_placeholders.push("ph".into());
    assert!(issue(&c, crate::Severity::Error));
    c.masters[0].hidden_placeholders.clear();
    m.id = crate::FEEDBACK_LAYOUTS_ID.into();
    m.hidden_placeholders.push("ph".into());
    c.feedback_layouts = Some(m);
    assert!(issue(&c, crate::Severity::Error));
}

#[test]
fn m100_s15b_old_course_opens_unchanged_and_unmoved() {
    let c = m100_s15b_course();
    let slide = c.slide("s").unwrap();
    assert!(c.slide_title_placeholder(slide).is_some());
    assert!(c.question_claimed_placeholder_ids(slide).is_empty());
    let json = serde_json::to_value(slide.question.as_ref().unwrap()).unwrap();
    for key in [
        "layout_prompt_frame",
        "answers_frame",
        "prompt_style",
        "answer_style",
    ] {
        assert!(json.get(key).is_none());
    }
    let layout = crate::question_layout::question_layout(slide, 800., 600., &[]).unwrap();
    assert_eq!(
        layout.prompt,
        crate::Rect {
            x: 80.,
            y: 60.,
            w: 640.,
            h: 80.
        }
    );
    for (i, c) in layout.choices.iter().enumerate() {
        assert_eq!(
            c.rect,
            crate::Rect {
                x: 80.,
                y: 160. + 72. * i as f32,
                w: 640.,
                h: 56.
            }
        );
    }
}

#[test]
fn m100_s15b_validation_rejects_bad_layout_frames_and_styles() {
    let mut c = m100_s15b_course();
    let sl = c.play_slide_mut("s").unwrap();
    sl.master = None;
    sl.title_from_slide = Some(true);
    assert!(
        !c.validate()
            .iter()
            .any(|i| i.path.contains("title_from_slide") || i.severity == Severity::Error),
        "{:?}",
        c.validate()
    );
    for prompt in [true, false] {
        for value in [f32::NAN, f32::INFINITY, 0., -1., 100001.] {
            let mut copy = c.clone();
            let q = copy.play_slide_mut("s").unwrap().question.as_mut().unwrap();
            let frame = Some(crate::Rect {
                x: 10.,
                y: 10.,
                w: value,
                h: 40.,
            });
            if prompt {
                q.layout_prompt_frame = frame;
            } else {
                q.answers_frame = frame;
            }
            assert!(
                copy.validate()
                    .iter()
                    .any(|i| i.severity == Severity::Error)
            );
        }
        let mut copy = c.clone();
        let q = copy.play_slide_mut("s").unwrap().question.as_mut().unwrap();
        let style = Some(crate::TextStyle {
            size: f32::NAN,
            ..Default::default()
        });
        if prompt {
            q.prompt_style = style;
        } else {
            q.answer_style = style;
        }
        assert!(
            copy.validate()
                .iter()
                .any(|i| i.severity == Severity::Error)
        );
    }
}

#[test]
fn m100_s15b_hand_moved_prompt_does_not_shift_grid_and_explicit_font_weight() {
    let mut c = m100_s15b_course();
    let slide = c.play_slide_mut("s").unwrap();
    let q = slide.question.as_mut().unwrap();
    q.layout_prompt_frame = Some(crate::Rect {
        x: 40.0,
        y: 40.0,
        w: 700.0,
        h: 80.0,
    });
    q.answers_frame = None;
    q.prompt_frame = None;
    let baseline = crate::question_layout::question_layout(slide, 800.0, 600.0, &[]).unwrap();
    assert_eq!(baseline.grid.row_top, 160.0);

    slide.question.as_mut().unwrap().prompt_frame = Some(crate::Rect {
        x: 40.0,
        y: 500.0,
        w: 700.0,
        h: 80.0,
    });
    let moved = crate::question_layout::question_layout(slide, 800.0, 600.0, &[]).unwrap();
    assert_eq!(moved.prompt.y, 500.0);
    assert_eq!(moved.grid.row_top, 160.0);
    assert_eq!(moved.choices, baseline.choices);

    let theme = crate::Theme {
        font: "Inter".to_owned(),
        font_weight: Some(600),
        heading_font: Some("Montserrat".to_owned()),
        heading_font_weight: Some(800),
        ..crate::Theme::default()
    };
    let explicit = crate::TextStyle {
        font: "Georgia".to_owned(),
        bold: false,
        weight: None,
        ..crate::TextStyle::default()
    };
    assert_eq!(
        crate::question_layout::question_face(&explicit, Some(&theme), true),
        (Some("Georgia"), 400)
    );
    assert_eq!(
        crate::question_layout::question_face(&explicit, Some(&theme), false),
        (Some("Georgia"), 400)
    );
    let themed_heading = crate::TextStyle {
        font: "Montserrat".to_owned(),
        bold: false,
        weight: None,
        ..crate::TextStyle::default()
    };
    assert_eq!(
        crate::question_layout::question_face(&themed_heading, Some(&theme), true),
        (Some("Montserrat"), 800)
    );
    let legacy = crate::TextStyle {
        font: "Open Sans".to_owned(),
        bold: false,
        weight: None,
        ..crate::TextStyle::default()
    };
    assert_eq!(
        crate::question_layout::question_face(&legacy, Some(&theme), true),
        (Some("Montserrat"), 800)
    );
    assert_eq!(
        crate::question_layout::question_face(&legacy, Some(&theme), false),
        (Some("Inter"), 600)
    );
}

#[test]
fn m100_50_paragraph_starts_validation_and_alignment() {
    use crate::{align_paragraph_starts, bullet_paragraph_texts, even_paragraph_starts_ms};
    use serde_json::json;

    assert_eq!(bullet_paragraph_texts("\n A \n \t\n B\n"), ["A", "B"]);
    assert_eq!(even_paragraph_starts_ms(3, 100), [0, 33, 66]);
    assert_eq!(
        align_paragraph_starts("A\nC", "A\nB\nC", &[100, 500], 200),
        [100, 300, 500]
    );
    assert_eq!(
        align_paragraph_starts("A\nB\nC", "A\nC", &[100, 300, 500], 200),
        [100, 500]
    );
    assert_eq!(
        align_paragraph_starts("A B\nC", "A\nB\nC", &[100, 250], 200),
        [100, 250, 250]
    );

    let mut model = json!({
        "schema_version": 1, "id": "c", "title": "Course",
        "slide_size": {"w": 800, "h": 600},
        "scenes": [{"id": "scene", "title": "Scene", "slides": [{
            "id": "slide", "title": "Slide", "duration_ms": 2000, "objects": [{
                "id": "text", "kind": {"type": "text", "text": "A\nB"},
                "frame": {"x": 0, "y": 0, "w": 200, "h": 100},
                "entrance": {"effect": {"type": "fade"}, "sequence": "by_paragraph", "paragraph_starts_ms": [400, 300, 800]}
            }]
        }]}]
    });
    let issues =
        |model: &serde_json::Value| Course::from_json(&model.to_string()).unwrap().validate();
    assert!(
        issues(&model)
            .iter()
            .any(|issue| issue.path.ends_with("paragraph_starts_ms")
                && issue.severity == Severity::Warning)
    );
    assert!(
        !issues(&model)
            .iter()
            .any(|issue| issue.severity == Severity::Error)
    );
    let object = "/scenes/0/slides/0/objects/0";
    for sequence in ["as_one", "by_letter"] {
        let mut invalid = model.clone();
        *invalid
            .pointer_mut(&format!("{object}/entrance/sequence"))
            .unwrap() = json!(sequence);
        assert!(
            issues(&invalid)
                .iter()
                .any(|issue| issue.path.ends_with("paragraph_starts_ms")
                    && issue.severity == Severity::Error)
        );
    }
    let mut spotlight = model.clone();
    spotlight.pointer_mut(object).unwrap()["kind"] =
        json!({"type": "spotlight", "shape": "ellipse"});
    assert!(
        issues(&spotlight)
            .iter()
            .any(|issue| issue.path.ends_with("paragraph_starts_ms")
                && issue.severity == Severity::Error)
    );
    let mut group = model.clone();
    group.pointer_mut(object).unwrap()["group"] = json!("group");
    let animation = group
        .pointer_mut(object)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("entrance")
        .unwrap();
    group["scenes"][0]["slides"][0]["groups"] = json!([{"id": "group", "entrance": animation}]);
    assert!(
        issues(&group)
            .iter()
            .any(|issue| issue.path.ends_with("paragraph_starts_ms")
                && issue.severity == Severity::Error)
    );
    let text = model.pointer_mut(object).unwrap().as_object_mut().unwrap();
    let anim = text.remove("entrance").unwrap();
    text.insert("exit".into(), anim);
    assert!(
        issues(&model)
            .iter()
            .any(|issue| issue.path.ends_with("exit/paragraph_starts_ms")
                && issue.severity == Severity::Error)
    );
}

fn errors(c: &Course) -> Vec<String> {
    c.validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect()
}

#[test]
fn example_course_is_valid() {
    let c = Course::from_json(HELLO).unwrap();
    assert_eq!(errors(&c), Vec::<String>::new());
    assert!(c.validate().is_empty(), "{:#?}", c.validate());
}

#[test]
fn round_trips_through_json() {
    let c = Course::from_json(HELLO).unwrap();
    let again = Course::from_json(&c.to_json().unwrap()).unwrap();
    assert_eq!(c, again);
}

#[test]
fn existing_example_save_is_stable_and_omits_the_new_group_field() {
    let c = Course::from_json(HELLO).unwrap();
    let saved = c.to_json().unwrap();
    let again = Course::from_json(&saved).unwrap();
    assert_eq!(c, again);
    assert_eq!(again.to_json().unwrap(), saved);
    assert!(!saved.contains("\"group\""));
    assert!(!saved.contains("\"crop\""));
}

#[test]
fn showcase_media_files_are_all_referenced() {
    let c = Course::from_json(include_str!("../../../examples/showcase/course.json")).unwrap();
    let references = crate::media_references(&c);
    for file in [
        "banner.png",
        "chime.wav",
        "chime.vtt",
        "floorplan.png",
        "intro.mp4",
        "intro.vtt",
    ] {
        assert!(
            references.iter().any(|reference| {
                reference.src == file
                    || (reference.src.ends_with('/') && file.starts_with(&reference.src))
            }),
            "{file} must be referenced; got {references:#?}"
        );
    }
}

#[test]
fn background_audio_defaults_are_omitted_from_json() {
    let mut c = Course::from_json(HELLO).unwrap();
    assert!(c.background_audio.is_none());
    let saved = c.to_json().unwrap();
    assert!(!saved.contains("background_audio"));

    c.background_audio = Some(crate::BackgroundAudio {
        src: "music.mp3".into(),
        volume: 0.5,
        looping: true,
        duck_to: None,
    });
    let value = serde_json::to_value(&c).unwrap();
    let audio = &value["background_audio"];
    assert_eq!(audio["src"], "music.mp3");
    assert!(audio.get("volume").is_none(), "default volume is omitted");
    assert!(audio.get("loop").is_none(), "default loop is omitted");

    let audio: crate::BackgroundAudio =
        serde_json::from_value(serde_json::json!({ "src": "music.mp3" })).unwrap();
    assert_eq!(audio.volume, 0.5);
    assert!(audio.looping);

    let audio: crate::BackgroundAudio = serde_json::from_value(serde_json::json!({
        "src": "music.mp3", "volume": 0.35, "loop": false
    }))
    .unwrap();
    assert_eq!(audio.volume, 0.35);
    assert!(!audio.looping);

    assert!(
        serde_json::from_value::<crate::BackgroundAudio>(
            serde_json::json!({ "src": "music.mp3", "unknown": true })
        )
        .is_err(),
        "unknown background audio fields are rejected"
    );
}

#[test]
fn background_audio_validation_checks_path_and_volume() {
    let e = mutate(|c| {
        c.background_audio = Some(crate::BackgroundAudio {
            src: "../music.mp3".into(),
            volume: 0.5,
            looping: true,
            duck_to: None,
        });
    });
    assert!(
        e.iter().any(|m| m.contains("/background_audio/src")),
        "{e:?}"
    );

    let e = mutate(|c| {
        c.background_audio = Some(crate::BackgroundAudio {
            src: "music.mp3".into(),
            volume: 1.5,
            looping: true,
            duck_to: None,
        });
    });
    assert!(
        e.iter().any(|m| m.contains("/background_audio/volume")),
        "{e:?}"
    );

    let e = mutate(|c| {
        c.background_audio = Some(crate::BackgroundAudio {
            src: "music.mp3".into(),
            volume: f32::NAN,
            looping: true,
            duck_to: None,
        });
    });
    assert!(
        e.iter().any(|m| m.contains("/background_audio/volume")),
        "{e:?}"
    );

    let e = mutate(|c| {
        c.background_audio = Some(crate::BackgroundAudio {
            src: "   ".into(),
            volume: 0.5,
            looping: true,
            duck_to: None,
        });
    });
    assert!(
        e.iter().any(|m| m.contains("/background_audio/src")),
        "{e:?}"
    );
}

#[test]
fn background_audio_triggers_need_a_course_track() {
    let reserved = crate::BACKGROUND_AUDIO_ID.to_owned();
    let mut c = Course::from_json(HELLO).unwrap();
    c.background_audio = Some(crate::BackgroundAudio {
        src: "music.mp3".into(),
        volume: 0.5,
        looping: true,
        duck_to: None,
    });
    c.slide_mut("s-intro").unwrap().triggers.push(Trigger {
        when: Event::MediaEnds {
            object: reserved.clone(),
        },
        action: crate::Action::PlayMedia {
            object: reserved.clone(),
        },
        condition: None,
        disabled: false,
    });
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));

    let mut c = Course::from_json(HELLO).unwrap();
    c.slide_mut("s-intro").unwrap().triggers.push(Trigger {
        when: Event::MediaEnds {
            object: reserved.clone(),
        },
        action: crate::Action::PauseMedia {
            object: reserved.clone(),
        },
        condition: None,
        disabled: false,
    });
    let e = errors(&c);
    assert!(
        e.iter()
            .filter(|m| m.contains("the course has no background audio"))
            .count()
            >= 2,
        "{e:?}"
    );
}

#[test]
fn unknown_fields_are_rejected() {
    let bad = HELLO.replacen(
        "\"title\": \"Workplace",
        "\"titel\": \"x\", \"title\": \"Workplace",
        1,
    );
    assert!(Course::from_json(&bad).is_err());
}

#[test]
fn lookups() {
    let c = Course::from_json(HELLO).unwrap();
    assert_eq!(c.slide_index("s-quiz"), Some(2));
    assert_eq!(c.start_index(), Some(0));
    let s = c.slide("s-intro").unwrap();
    assert_eq!(s.object("btn-close").map(|(_, l)| l), Some(Some("about")));
    assert_eq!(s.object("btn-start").map(|(_, l)| l), Some(None));
    assert!(s.object("nope").is_none());
}

fn mutate(f: impl FnOnce(&mut Course)) -> Vec<String> {
    let mut c = Course::from_json(HELLO).unwrap();
    f(&mut c);
    errors(&c)
}

#[test]
fn catches_broken_references() {
    let e = mutate(|c| {
        let s = c.slide_mut("s-intro").unwrap();
        s.triggers[1].action = crate::Action::ShowLayer {
            layer: "ghost".into(),
            others: None,
        };
    });
    assert!(e.iter().any(|m| m.contains("layer \"ghost\"")), "{e:?}");

    let e = mutate(|c| c.start_slide = Some("nowhere".into()));
    assert!(e.iter().any(|m| m.contains("start_slide")), "{e:?}");

    let e = mutate(|c| {
        let s = c.slide_mut("s-intro").unwrap();
        s.triggers.push(crate::Trigger {
            action: crate::Action::HideLayer { layer: None },
            when: crate::Event::Click {
                object: "title".into(),
            },
            condition: None,
            disabled: false,
        });
    });
    assert!(e.iter().any(|m| m.contains("base layer")), "{e:?}");
}

#[test]
fn scene_start_slide_defaults_to_first_slide_and_validates() {
    // Old files (HELLO has no scene start_slide) load with None and the
    // effective start is the scene's first slide, which is also the course
    // start when no course start_slide is set.
    let c = Course::from_json(HELLO).unwrap();
    assert_eq!(c.scenes[0].start_slide, None);
    assert_eq!(c.scenes[0].start_slide_id(), Some("s-intro"));
    assert!(c.scenes[0].is_start_slide("s-intro"));
    assert!(!c.scenes[0].is_start_slide("s-tabs"));
    assert_eq!(c.start_index(), Some(0));
    // And it is omitted again when saved, so old files stay byte-stable.
    assert!(
        !c.to_json()
            .unwrap()
            .contains("\"start_slide\": \"s-intro\"")
    );

    // A slide in the scene is a valid effective start and drives the
    // course start when the course has no start_slide.
    let e = mutate(|c| c.scenes[0].start_slide = Some("s-quiz".into()));
    assert!(e.is_empty(), "{e:?}");
    let mut c = Course::from_json(HELLO).unwrap();
    c.scenes[0].start_slide = Some("s-quiz".into());
    assert_eq!(c.scenes[0].start_slide_id(), Some("s-quiz"));
    assert_eq!(c.start_index(), Some(2));
    // A course start_slide still wins over the scene start.
    c.start_slide = Some("s-tabs".into());
    assert_eq!(c.start_index(), Some(1));

    // A start slide that is not in this scene is a validation error, even
    // when it names a slide elsewhere (here: nowhere at all).
    let e = mutate(|c| c.scenes[0].start_slide = Some("nowhere".into()));
    assert!(
        e.iter()
            .any(|m| m.contains("start_slide") && m.contains("nowhere")),
        "{e:?}"
    );
    // A slide in another scene is not a valid start for this scene.
    let e = mutate(|c| {
        let mut other = c.scenes[0].slides[0].clone();
        other.id = "s-other".into();
        other.triggers.clear();
        c.scenes.push(crate::Scene {
            id: "sc-other".into(),
            title: "Other".into(),
            start_slide: None,
            slides: vec![other],
        });
        c.scenes[0].start_slide = Some("s-other".into());
    });
    assert!(
        e.iter()
            .any(|m| m.contains("start_slide") && m.contains("s-other")),
        "{e:?}"
    );

    // An invalid stored start falls back to the first slide for display.
    let mut c = Course::from_json(HELLO).unwrap();
    c.scenes[0].start_slide = Some("nowhere".into());
    assert_eq!(c.scenes[0].start_slide_id(), Some("s-intro"));
}

#[test]
fn empty_first_scene_does_not_hide_the_next_scenes_start_slide() {
    // sc1 is empty (`scene.add` makes such scenes); the course start
    // resolves through the first non-empty scene's start slide.
    let c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "empty-first",
        "title": "Empty First",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            { "id": "sc1", "title": "Scene 1", "slides": [] },
            { "id": "sc2", "title": "Scene 2", "start_slide": "s2", "slides": [
                { "id": "s1", "title": "One", "duration_ms": 5000 },
                { "id": "s2", "title": "Two", "duration_ms": 5000 }
            ] }
        ]
    }))
    .unwrap();
    assert!(
        c.validate()
            .iter()
            .all(|i| !matches!(i.severity, crate::Severity::Error)),
        "{:?}",
        c.validate()
    );
    assert_eq!(c.start_index(), Some(1));
}

#[test]
fn master_placeholders_contribute_no_media_references() {
    // A master Picture/Media placeholder carries an (empty) src on its
    // underlying kind, but it never draws or plays: no media reference
    // may be emitted for it, even with a non-empty src.
    let c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "ph-media",
        "title": "Placeholders",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1", "title": "Master 1",
            "objects": [
                { "id": "ph_pic", "placeholder": "picture",
                  "kind": { "type": "image", "src": "", "alt": "" },
                  "frame": { "x": 0, "y": 0, "w": 100, "h": 100 } },
                { "id": "ph_media", "placeholder": "media",
                  "kind": { "type": "video", "src": "clip.mp4" },
                  "frame": { "x": 0, "y": 120, "w": 100, "h": 100 } },
                { "id": "ph_text", "placeholder": "text",
                  "kind": { "type": "text", "text": "" },
                  "frame": { "x": 0, "y": 240, "w": 100, "h": 60 } }
            ]
        }],
        "scenes": [{
            "id": "sc1", "title": "Scene 1",
            "slides": [{ "id": "s1", "title": "One", "duration_ms": 5000, "master": "m1" }]
        }]
    }))
    .unwrap();
    assert!(
        c.validate()
            .iter()
            .all(|i| !matches!(i.severity, crate::Severity::Error)),
        "{:?}",
        c.validate()
    );
    let refs = crate::media_references(&c);
    assert!(
        refs.iter().all(|r| !r.src.is_empty()),
        "no empty-src media references: {refs:?}"
    );
    assert!(
        refs.iter().all(|r| r.src != "clip.mp4"),
        "placeholder src is never packaged: {refs:?}"
    );
    let mut visited: Vec<String> = Vec::new();
    crate::visit_course_media(&c, crate::MediaScope::Publishable, &mut |r| {
        visited.push(r.src.to_owned());
    });
    assert!(visited.iter().all(|src| !src.is_empty()), "{visited:?}");
    assert!(!visited.iter().any(|src| src == "clip.mp4"), "{visited:?}");
}

#[test]
fn catches_type_errors() {
    let e = mutate(|c| {
        let s = c.slide_mut("s-tabs").unwrap();
        s.triggers[0].action = crate::Action::SetVariable {
            variable: "tabs_seen".into(),
            op: crate::VarOp::Toggle,
            value: None,
        };
    });
    assert!(e.iter().any(|m| m.contains("toggle")), "{e:?}");

    let e = mutate(|c| {
        let s = c.slide_mut("s-tabs").unwrap();
        s.triggers[6].condition = Some(crate::Condition::Compare {
            variable: "tabs_seen".into(),
            op: crate::CmpOp::Ge,
            value: crate::Value::Text("3".into()).into(),
        });
    });
    assert!(e.iter().any(|m| m.contains("compared with")), "{e:?}");
}

#[test]
fn catches_bad_questions_and_ids() {
    let e = mutate(|c| {
        let q = c.slide_mut("s-quiz").unwrap().question.as_mut().unwrap();
        q.choices[0].correct = true;
    });
    assert!(e.iter().any(|m| m.contains("exactly 1 correct")), "{e:?}");

    let e = mutate(|c| {
        let s = c.slide_mut("s-tabs").unwrap();
        s.objects[1].id = "tab1".into();
    });
    assert!(
        e.iter().any(|m| m.contains("duplicate object/layer id")),
        "{e:?}"
    );
}

#[test]
fn deep_conditions_are_rejected_not_overflowed() {
    let e = mutate(|c| {
        let mut cond = crate::Condition::Compare {
            variable: "tabs_seen".into(),
            op: crate::CmpOp::Eq,
            value: crate::Value::Number(1.0).into(),
        };
        // serde_json's recursion limit (128) already caps parsed input; this
        // checks courses built in code (engine, importers) too.
        for _ in 0..200 {
            cond = crate::Condition::Not(Box::new(cond));
        }
        c.slide_mut("s-tabs").unwrap().triggers[0].condition = Some(cond);
    });
    assert!(e.iter().any(|m| m.contains("nested deeper")), "{e:?}");
}

#[test]
fn random_values_need_a_number_variable_finite_bounds_and_no_condition() {
    use crate::{RandomRange, ValueSource};
    let random = |min: f64, max: f64| ValueSource::Random {
        random: RandomRange {
            min: min.into(),
            max: max.into(),
        },
    };
    let set = |variable: &str, value: ValueSource| crate::Action::SetVariable {
        variable: variable.into(),
        op: crate::VarOp::Assign,
        value: Some(value),
    };
    let e = mutate(|c| {
        c.slide_mut("s-tabs").unwrap().triggers[0].action = set("tabs_seen", random(1.0, 6.0));
    });
    assert!(e.is_empty(), "{e:?}");
    // The JSON form.
    let v: ValueSource = serde_json::from_str(r#"{"random":{"min":1,"max":6}}"#).unwrap();
    assert_eq!(v, random(1.0, 6.0));

    let e = mutate(|c| {
        c.variables.push(crate::VariableDef {
            name: "Word".into(),
            value: crate::Value::Text(String::new()),
            random_start: None,
            empty_when_zero: false,
        });
        c.slide_mut("s-tabs").unwrap().triggers[0].action = set("Word", random(1.0, 6.0));
    });
    assert!(
        e.iter().any(|m| m.contains("needs a number variable")),
        "{e:?}"
    );

    let e = mutate(|c| {
        c.slide_mut("s-tabs").unwrap().triggers[0].action =
            set("tabs_seen", random(f64::INFINITY, 6.0));
    });
    assert!(e.iter().any(|m| m.contains("random range bounds")), "{e:?}");

    let e = mutate(|c| {
        c.slide_mut("s-tabs").unwrap().triggers[6].condition = Some(crate::Condition::Compare {
            variable: "tabs_seen".into(),
            op: crate::CmpOp::Eq,
            value: random(1.0, 6.0),
        });
    });
    assert!(
        e.iter().any(|m| m.contains("cannot compare with a random")),
        "{e:?}"
    );
}

#[test]
fn emphasize_checks_its_object_effect_and_timing() {
    let emphasize = |object: &str, effect: &str, duration_ms: u32| crate::Action::Emphasize {
        object: object.into(),
        emphasis: crate::Emphasis {
            effect: crate::EmphasisEffect { id: effect.into() },
            start_ms: 0,
            duration_ms,
            easing: crate::Easing::Linear,
            repeat: 1,
        },
    };
    let first_object = |c: &Course| {
        c.slide("s-tabs")
            .and_then(|s| s.objects.first())
            .map(|o| o.id.clone())
            .unwrap()
    };
    let e = mutate(|c| {
        let id = first_object(c);
        c.slide_mut("s-tabs").unwrap().triggers[0].action = emphasize(&id, "pulse", 500);
    });
    assert!(e.is_empty(), "{e:?}");
    // The JSON form.
    let a: crate::Action = serde_json::from_str(
        r#"{"action":"emphasize","object":"o","emphasis":{"effect":{"type":"pulse"},"duration_ms":500}}"#,
    )
    .unwrap();
    assert!(matches!(a, crate::Action::Emphasize { .. }));

    let e = mutate(|c| {
        c.slide_mut("s-tabs").unwrap().triggers[0].action = emphasize("ghost", "pulse", 500);
    });
    assert!(e.iter().any(|m| m.contains("ghost")), "{e:?}");

    let e = mutate(|c| {
        let id = first_object(c);
        c.slide_mut("s-tabs").unwrap().triggers[0].action = emphasize(&id, "pulse", 0);
    });
    assert!(e.iter().any(|m| m.contains("duration_ms")), "{e:?}");
}

#[test]
fn builtin_variables_validation() {
    // compare on a built-in variable with a number is valid
    let e = mutate(|c| {
        let s = c.slide_mut("s-tabs").unwrap();
        s.triggers[6].condition = Some(crate::Condition::Compare {
            variable: "Course.Progress".into(),
            op: crate::CmpOp::Ge,
            value: crate::Value::Number(50.0).into(),
        });
    });
    assert!(e.is_empty(), "expected valid compare on built-in: {e:?}");

    // compare on a built-in with a non-number is an error
    let e = mutate(|c| {
        let s = c.slide_mut("s-tabs").unwrap();
        s.triggers[6].condition = Some(crate::Condition::Compare {
            variable: "Course.Progress".into(),
            op: crate::CmpOp::Eq,
            value: crate::Value::Bool(true).into(),
        });
    });
    assert!(e.iter().any(|m| m.contains("compared with")), "{e:?}");

    // set_variable on a built-in is an error
    let e = mutate(|c| {
        let s = c.slide_mut("s-tabs").unwrap();
        s.triggers[0].action = crate::Action::SetVariable {
            variable: "Course.SlideNumber".into(),
            op: crate::VarOp::Assign,
            value: Some(crate::Value::Number(2.0).into()),
        };
    });
    assert!(
        e.iter().any(|m| m.contains("read-only built-in variable")),
        "{e:?}"
    );

    // variable_changes trigger on a built-in is allowed: built-ins fire on change
    let e = mutate(|c| {
        let s = c.slide_mut("s-tabs").unwrap();
        s.triggers[0].when = crate::Event::VariableChanges {
            variable: "Slide.ElapsedMs".into(),
        };
    });
    assert!(!e.iter().any(|m| m.contains("variable_changes")), "{e:?}");

    // declaring a variable named like a built-in is rejected by the name rule
    let e = mutate(|c| {
        c.variables.push(crate::VariableDef {
            name: "Course.Progress".into(),
            value: crate::Value::Number(0.0),
            random_start: None,
            empty_when_zero: false,
        });
    });
    assert!(
        e.iter().any(|m| m.contains("[A-Za-z0-9_-]")),
        "expected name error for dot in user variable: {e:?}"
    );
}

#[test]
fn text_style_italic_round_trip() {
    let mut style = crate::TextStyle::default();
    assert!(!style.italic);
    let json = serde_json::to_string(&style).unwrap();
    assert!(
        !json.contains("italic"),
        "italic: false should be omitted in serialization"
    );

    style.italic = true;
    let json = serde_json::to_string(&style).unwrap();
    assert!(
        json.contains("\"italic\":true"),
        "italic: true should be serialized"
    );

    let parsed: crate::TextStyle = serde_json::from_str(&json).unwrap();
    assert!(parsed.italic);
}

#[test]
fn hello_course_serializes_unchanged() {
    let c = Course::from_json(HELLO).unwrap();
    let json = c.to_json().unwrap();
    assert!(!json.contains("underline"), "underline should not appear");
    assert!(!json.contains("align"), "align should not appear");
    assert!(!json.contains("valign"), "valign should not appear");
    assert!(!json.contains("runs"), "runs should not appear");
    assert!(!json.contains("theme"), "theme should not appear");
    assert!(!json.contains("background"), "background should not appear");
    assert!(!json.contains("\"accepted\""), "accepted should not appear");
    assert!(
        !json.contains("case_sensitive"),
        "case_sensitive should not appear"
    );
    assert!(!json.contains("\"pairs\""), "pairs should not appear");
    assert!(!json.contains("true_false"), "true_false should not appear");
    assert!(
        !json.contains("hotspot_image"),
        "hotspot_image should not appear"
    );
    assert!(!json.contains("\"regions\""), "regions should not appear");
    assert!(!json.contains("drag_items"), "drag_items should not appear");
    assert!(
        !json.contains("drop_targets"),
        "drop_targets should not appear"
    );
    assert!(
        !json.contains("snap_to_center"),
        "snap_to_center should not appear"
    );
    assert!(
        !json.contains("return_if_wrong"),
        "return_if_wrong should not appear"
    );
    assert!(
        !json.contains("one_per_target"),
        "one_per_target should not appear"
    );
    assert!(!json.contains("drag_drop"), "drag_drop should not appear");
    assert!(!json.contains("\"markers\""), "markers should not appear");
    assert_eq!(json, c.to_json().unwrap());
    let roundtripped = Course::from_json(&json).unwrap();
    assert_eq!(c, roundtripped);
}

#[test]
fn text_style_underline_align_valign_round_trip() {
    let mut style = crate::TextStyle::default();
    assert!(!style.underline);
    assert_eq!(style.align, crate::Align::Left);
    assert_eq!(style.valign, crate::VAlign::Top);

    let json = serde_json::to_string(&style).unwrap();
    assert!(!json.contains("underline"));
    assert!(!json.contains("align"));
    assert!(!json.contains("valign"));

    style.underline = true;
    style.align = crate::Align::Center;
    style.valign = crate::VAlign::Middle;

    let json = serde_json::to_string(&style).unwrap();
    assert!(json.contains("\"underline\":true"));
    assert!(json.contains("\"align\":\"center\""));
    assert!(json.contains("\"valign\":\"middle\""));

    let parsed: crate::TextStyle = serde_json::from_str(&json).unwrap();
    assert!(parsed.underline);
    assert_eq!(parsed.align, crate::Align::Center);
    assert_eq!(parsed.valign, crate::VAlign::Middle);
}

#[test]
fn text_run_serialization_and_round_trip() {
    let run = crate::TextRun {
        weight: None,
        text: "hello".into(),
        bold: Some(true),
        italic: None,
        underline: Some(false),
        size: Some(24.0),
        color: Some(crate::Color("#123456".into())),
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
    };
    let json = serde_json::to_string(&run).unwrap();
    assert!(json.contains("\"bold\":true"));
    assert!(!json.contains("italic"));
    assert!(json.contains("\"underline\":false"));
    assert!(json.contains("\"size\":24.0"));
    assert!(json.contains("\"#123456\""));

    let parsed: crate::TextRun = serde_json::from_str(&json).unwrap();
    assert_eq!(run, parsed);
}

#[test]
fn theme_serialization_and_default_skipped() {
    let course = Course::from_json(HELLO).unwrap();
    assert_eq!(course.theme, crate::Theme::default());
    let json = serde_json::to_string(&course).unwrap();
    assert!(
        !json.contains("\"theme\""),
        "default theme should be skipped in serialization"
    );

    let mut custom_course = course.clone();
    custom_course.theme.accent = crate::Color("#112233".into());
    let json_custom = serde_json::to_string(&custom_course).unwrap();
    assert!(json_custom.contains("\"theme\""));
    let parsed: Course = serde_json::from_str(&json_custom).unwrap();
    assert_eq!(parsed.theme.accent.0, "#112233");
}

#[test]
fn hostile_validation_theme_and_runs() {
    // Bad theme accent color
    let e = mutate(|c| {
        c.theme.accent = crate::Color("bad".into());
    });
    assert!(e.iter().any(|m| m.contains("/theme/accent")), "{e:?}");

    // Bad slide background color
    let e = mutate(|c| {
        let s = c.slide_mut("s-intro").unwrap();
        s.background = Some(crate::Color("not-a-color".into()));
    });
    assert!(e.iter().any(|m| m.contains("/background")), "{e:?}");

    // More than 1000 runs
    let e = mutate(|c| {
        let s = c.slide_mut("s-intro").unwrap();
        if let crate::ObjectKind::Text { runs, text, .. } = &mut s.objects[0].kind {
            *runs = (0..1001)
                .map(|i| crate::TextRun {
                    weight: None,
                    text: format!("{i}"),
                    bold: None,
                    italic: None,
                    underline: None,
                    size: None,
                    color: None,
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
                })
                .collect();
            *text = runs.iter().map(|r| r.text.as_str()).collect();
        }
    });
    assert!(e.iter().any(|m| m.contains("/kind/runs")), "{e:?}");

    // Text mismatch warning (not error)
    let c = {
        let mut course = Course::from_json(HELLO).unwrap();
        let s = course.slide_mut("s-intro").unwrap();
        if let crate::ObjectKind::Text { runs, text, .. } = &mut s.objects[0].kind {
            *runs = vec![crate::TextRun {
                weight: None,
                text: "Part A".into(),
                bold: Some(true),
                italic: None,
                underline: None,
                size: None,
                color: None,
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
            }];
            *text = "Something else".into();
        }
        course
    };
    let issues = c.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.severity == crate::Severity::Warning && i.message.contains("concatenation"))
    );
    assert!(c.is_playable(), "warnings do not prevent playability");
}

#[test]
fn normalize_runs_table() {
    use crate::text::normalize_runs;

    let empty = vec![
        crate::TextRun {
            weight: None,
            text: "".into(),
            bold: Some(true),
            italic: None,
            underline: None,
            size: None,
            color: None,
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
        crate::TextRun {
            weight: None,
            text: "Hello ".into(),
            bold: Some(true),
            italic: None,
            underline: None,
            size: None,
            color: None,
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
        crate::TextRun {
            weight: None,
            text: "World".into(),
            bold: Some(true),
            italic: None,
            underline: None,
            size: None,
            color: None,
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
    ];
    let norm = normalize_runs(&empty);
    assert_eq!(norm.len(), 1);
    assert_eq!(norm[0].text, "Hello World");
    assert_eq!(norm[0].bold, Some(true));
}

#[test]
fn apply_text_edit_table() {
    use crate::text::apply_text_edit;

    let runs = vec![
        crate::TextRun {
            weight: None,
            text: "Hello ".into(),
            bold: Some(true),
            italic: None,
            underline: None,
            size: None,
            color: None,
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
        crate::TextRun {
            weight: None,
            text: "World".into(),
            bold: None,
            italic: Some(true),
            underline: None,
            size: None,
            color: None,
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
    ];

    // Insert at start: position 0 -> takes first run overrides (bold: true)
    let edited = apply_text_edit(&runs, "Hello World", "Say: Hello World");
    assert_eq!(edited[0].text, "Say: Hello ");
    assert_eq!(edited[0].bold, Some(true));

    // Insert in middle of run 0
    let edited = apply_text_edit(&runs, "Hello World", "Hel--lo World");
    assert_eq!(edited[0].text, "Hel--lo ");
    assert_eq!(edited[0].bold, Some(true));
    assert_eq!(edited[1].text, "World");
    assert_eq!(edited[1].italic, Some(true));

    // Insert in middle of run 1
    let edited = apply_text_edit(&runs, "Hello World", "Hello Wo--rld");
    assert_eq!(edited.len(), 2);
    assert_eq!(edited[1].text, "Wo--rld");
    assert_eq!(edited[1].italic, Some(true));

    // Delete across runs
    let edited = apply_text_edit(&runs, "Hello World", "Held");
    assert_eq!(edited.len(), 2);
    assert_eq!(edited[0].text, "Hel");
    assert_eq!(edited[0].bold, Some(true));
    assert_eq!(edited[1].text, "d");
    assert_eq!(edited[1].italic, Some(true));

    // Multibyte characters safe
    let runs_mb = vec![
        crate::TextRun {
            weight: None,
            text: "🦀".into(),
            bold: Some(true),
            italic: None,
            underline: None,
            size: None,
            color: None,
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
        crate::TextRun {
            weight: None,
            text: "🚀".into(),
            bold: None,
            italic: Some(true),
            underline: None,
            size: None,
            color: None,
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
    ];
    let edited_mb = apply_text_edit(&runs_mb, "🦀🚀", "🦀✨🚀");
    assert_eq!(edited_mb.len(), 2);
    assert_eq!(edited_mb[0].text, "🦀✨");
    assert_eq!(edited_mb[0].bold, Some(true));
    assert_eq!(edited_mb[1].text, "🚀");
    assert_eq!(edited_mb[1].italic, Some(true));
}

#[test]
fn apply_style_to_range_table() {
    use crate::text::{TextRunPatch, apply_style_to_range};

    let plain = "Hello World";
    // Range (0, 5) gets bold
    let styled = apply_style_to_range(
        &[],
        plain,
        (0, 5),
        &TextRunPatch {
            bold: Some(true),
            ..Default::default()
        },
    );
    assert_eq!(styled.len(), 2);
    assert_eq!(styled[0].text, "Hello");
    assert_eq!(styled[0].bold, Some(true));
    assert_eq!(styled[1].text, " World");
    assert_eq!(styled[1].bold, None);

    // Empty range applies to whole text
    let styled_all = apply_style_to_range(
        &styled,
        plain,
        (0, 0),
        &TextRunPatch {
            italic: Some(true),
            ..Default::default()
        },
    );
    assert_eq!(styled_all.len(), 2);
    assert_eq!(styled_all[0].bold, Some(true));
    assert_eq!(styled_all[0].italic, Some(true));
    assert_eq!(styled_all[1].bold, None);
    assert_eq!(styled_all[1].italic, Some(true));

    // If every run has no overrides, returns empty vec
    let styled_none = apply_style_to_range(&[], plain, (0, 5), &TextRunPatch::default());
    assert!(styled_none.is_empty());
}

#[test]
fn animation_and_transition_serialization_and_validation() {
    use crate::{
        Action, AnimEffect, Animation, Direction, Easing, Event, MotionPath, Point, Transition,
        TransitionEffect, Trigger,
    };

    let mut c = Course::from_json(HELLO).unwrap();
    let s = c.slide_mut("s-intro").unwrap();
    s.transition = Some(Transition {
        effect: TransitionEffect::Push {
            from: Direction::Left,
        },
        duration_ms: 600,
    });

    let obj = s.objects.iter_mut().find(|o| o.id == "btn-start").unwrap();
    obj.entrance = Some(Animation {
        effect: AnimEffect::with_from("fly_in", Direction::Bottom),
        duration_ms: 400,
        easing: Easing::EaseOut,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });
    obj.exit = Some(Animation {
        effect: AnimEffect::new("fade"),
        duration_ms: 300,
        easing: Easing::EaseIn,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });
    obj.motion_paths = vec![MotionPath {
        clock: Default::default(),
        start_ms: None,
        id: "path1".into(),
        points: vec![Point { x: 0.0, y: 0.0 }, Point { x: 150.0, y: 50.0 }],
        duration_ms: 1200,
        easing: Easing::EaseInOut,
        relative: true,
        controls: Vec::new(),
        orient: false,
        reverse: false,
        auto_reverse: false,
        restart: Default::default(),
        repeat: 1,
        speed_px_s: None,
    }];

    // Add triggers using move_on_path and animation_completes
    s.triggers.push(Trigger {
        action: Action::MoveOnPath {
            object: "btn-start".into(),
            path: "path1".into(),
        },
        when: Event::Click {
            object: "btn-start".into(),
        },
        condition: None,
        disabled: false,
    });
    s.triggers.push(Trigger {
        action: Action::PlayMedia {
            object: "audio-welcome".into(),
        },
        when: Event::AnimationCompletes {
            object: "btn-start".into(),
            path: Some("path1".into()),
        },
        condition: None,
        disabled: false,
    });
    // Add audio object so PlayMedia is valid
    s.objects.push(crate::Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "audio-welcome".into(),
        name: "Audio Welcome".into(),
        kind: crate::ObjectKind::Audio {
            src: "media/welcome.mp3".into(),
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
        frame: crate::Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        timing: crate::Timing::default(),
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
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });

    assert_eq!(errors(&c), Vec::<String>::new());

    // Round-trip through JSON
    let json_str = c.to_json().unwrap();
    let reloaded = Course::from_json(&json_str).unwrap();
    assert_eq!(c, reloaded);

    // Hostile validation tests
    let mut bad_c = c.clone();
    let bad_s = bad_c.slide_mut("s-intro").unwrap();
    bad_s.transition = Some(Transition {
        effect: TransitionEffect::Fade,
        duration_ms: 0,
    });
    assert!(
        errors(&bad_c)
            .iter()
            .any(|m| m.contains("transition duration_ms"))
    );

    let mut bad_c2 = c.clone();
    let bad_s2 = bad_c2.slide_mut("s-intro").unwrap();
    let bad_obj = bad_s2
        .objects
        .iter_mut()
        .find(|o| o.id == "btn-start")
        .unwrap();
    bad_obj.entrance = Some(Animation {
        effect: AnimEffect::new("fade"),
        duration_ms: 70000,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });
    assert!(
        errors(&bad_c2)
            .iter()
            .any(|m| m.contains("animation duration_ms"))
    );

    // Path with bad coordinates (NaN / out-of-range)
    let mut bad_c3 = c.clone();
    let bad_s3 = bad_c3.slide_mut("s-intro").unwrap();
    let bad_obj3 = bad_s3
        .objects
        .iter_mut()
        .find(|o| o.id == "btn-start")
        .unwrap();
    bad_obj3.motion_paths[0].points[1].x = 200_000.0;
    assert!(
        errors(&bad_c3)
            .iter()
            .any(|m| m.contains("path coordinates"))
    );

    // Bad action referring to non-existent path
    let mut bad_c4 = c.clone();
    let bad_s4 = bad_c4.slide_mut("s-intro").unwrap();
    bad_s4.triggers[2].action = Action::MoveOnPath {
        object: "btn-start".into(),
        path: "ghost_path".into(),
    };
    assert!(
        errors(&bad_c4)
            .iter()
            .any(|m| m.contains("motion path \"ghost_path\""))
    );

    // Bad event referring to non-existent path
    let mut bad_c5 = c.clone();
    let bad_s5 = bad_c5.slide_mut("s-intro").unwrap();
    bad_s5.triggers[3].when = Event::AnimationCompletes {
        object: "btn-start".into(),
        path: Some("ghost_path".into()),
    };
    assert!(
        errors(&bad_c5)
            .iter()
            .any(|m| m.contains("motion path \"ghost_path\""))
    );
}

fn set_quiz(mut q: serde_json::Value) -> Vec<String> {
    mutate(|c| {
        let parsed = serde_json::from_value(q.take()).unwrap();
        c.slide_mut("s-quiz").unwrap().question = Some(parsed);
    })
}

fn issues_of(mut q: serde_json::Value) -> Vec<crate::Issue> {
    let mut c = Course::from_json(HELLO).unwrap();
    let parsed = serde_json::from_value(q.take()).unwrap();
    c.slide_mut("s-quiz").unwrap().question = Some(parsed);
    c.validate()
}

#[test]
fn true_false_requires_two_choices_and_one_correct() {
    let e = set_quiz(serde_json::json!({
        "kind": "true_false",
        "prompt": "The sky is blue.",
        "choices": [{ "id": "true", "text": "True", "correct": true }]
    }));
    assert!(e.iter().any(|m| m.contains("exactly 2 choices")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "true_false",
        "prompt": "The sky is blue.",
        "choices": [
            { "id": "true", "text": "True", "correct": true },
            { "id": "false", "text": "False", "correct": true }
        ]
    }));
    assert!(
        e.iter().any(|m| m.contains("exactly 1 correct choice")),
        "{e:?}"
    );

    let e = set_quiz(serde_json::json!({
        "kind": "true_false",
        "prompt": "The sky is blue.",
        "choices": [
            { "id": "true", "text": "True", "correct": true },
            { "id": "false", "text": "False" }
        ]
    }));
    assert!(e.is_empty(), "{e:?}");
}

#[test]
fn fill_in_rules_reject_choices_and_bad_answers() {
    let e = set_quiz(serde_json::json!({
        "kind": "fill_in",
        "prompt": "Capital?",
        "choices": [{ "id": "a", "text": "A", "correct": true }],
        "accepted": ["Paris"]
    }));
    assert!(
        e.iter().any(|m| m.contains("must not have choices")),
        "{e:?}"
    );

    let e = set_quiz(serde_json::json!({
        "kind": "fill_in",
        "prompt": "Capital?",
        "choices": [],
        "accepted": []
    }));
    assert!(e.iter().any(|m| m.contains("1 to 50 accepted")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "fill_in",
        "prompt": "Capital?",
        "choices": [],
        "accepted": ["   "]
    }));
    assert!(e.iter().any(|m| m.contains("1 to 500 characters")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "fill_in",
        "prompt": "Capital?",
        "choices": [],
        "accepted": ["Paris"],
        "case_sensitive": true
    }));
    assert!(e.is_empty(), "{e:?}");
}

#[test]
fn numeric_rules_check_answers_and_bounds() {
    let e = set_quiz(serde_json::json!({
        "kind": "numeric",
        "prompt": "How many?",
        "choices": [],
        "numeric_answers": [
            { "condition": "equal_to", "value": 42 },
            { "condition": "between", "value": 10, "upper": 20 },
            { "condition": "greater_than", "value": 5 },
            { "condition": "less_than_or_equal", "value": 100 }
        ]
    }));
    assert!(e.is_empty(), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "numeric",
        "prompt": "How many?",
        "choices": [{ "id": "a", "text": "A", "correct": true }],
        "numeric_answers": [{ "condition": "equal_to", "value": 42 }]
    }));
    assert!(
        e.iter().any(|m| m.contains("must not have choices")),
        "{e:?}"
    );

    let e = set_quiz(serde_json::json!({
        "kind": "numeric",
        "prompt": "How many?",
        "choices": [],
        "numeric_answers": []
    }));
    assert!(e.iter().any(|m| m.contains("1 to 50 accepted")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "numeric",
        "prompt": "How many?",
        "choices": [],
        "numeric_answers": [{ "condition": "between", "value": 20, "upper": 10 }]
    }));
    assert!(e.iter().any(|m| m.contains("lower bound")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "numeric",
        "prompt": "How many?",
        "choices": [],
        "numeric_answers": [{ "condition": "between", "value": 10 }]
    }));
    assert!(e.iter().any(|m| m.contains("upper bound")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "numeric",
        "prompt": "How many?",
        "choices": [],
        "numeric_answers": [{ "condition": "equal_to", "value": 10, "upper": 20 }]
    }));
    assert!(e.iter().any(|m| m.contains("only a between")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "fill_in",
        "prompt": "How many?",
        "choices": [],
        "accepted": ["42"],
        "numeric_answers": [{ "condition": "equal_to", "value": 42 }]
    }));
    assert!(
        e.iter().any(|m| m.contains("only allowed on numeric")),
        "{e:?}"
    );

    // A non-finite bound cannot come from a JSON file, so set it directly.
    let mut c = Course::from_json(HELLO).unwrap();
    let mut q: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "numeric",
        "prompt": "How many?",
        "choices": [],
        "numeric_answers": [{ "condition": "equal_to", "value": 42 }]
    }))
    .unwrap();
    q.numeric_answers[0].value = f64::NAN;
    c.slide_mut("s-quiz").unwrap().question = Some(q);
    let e: Vec<String> = c
        .validate()
        .into_iter()
        .filter(|i| i.severity == crate::Severity::Error)
        .map(|i| i.message)
        .collect();
    assert!(e.iter().any(|m| m.contains("finite number")), "{e:?}");
}

#[test]
fn word_bank_rules_check_blanks_bank_and_words() {
    let e = set_quiz(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in the blanks",
        "choices": [],
        "word_bank_text": "The cat {sat} on the mat and the dog {ran} home.",
        "word_bank_distractors": ["slept", "jumped"]
    }));
    assert!(e.is_empty(), "{e:?}");

    // No blank at all.
    let e = set_quiz(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in",
        "choices": [],
        "word_bank_text": "Nothing to fill.",
        "word_bank_distractors": ["slept"]
    }));
    assert!(e.iter().any(|m| m.contains("1 to 20 blanks")), "{e:?}");

    // An unclosed, empty and stray-braced blank.
    for text in ["The {cat sat.", "The {} sat.", "The cat} sat."] {
        let e = set_quiz(serde_json::json!({
            "kind": "word_bank",
            "prompt": "Fill in",
            "choices": [],
            "word_bank_text": text,
            "word_bank_distractors": ["slept"]
        }));
        assert!(!e.is_empty(), "{text}: {e:?}");
    }

    // Choices and accepted answers do not belong on a word bank.
    let e = set_quiz(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in",
        "choices": [{ "id": "a", "text": "A", "correct": true }],
        "word_bank_text": "The cat {sat}.",
        "word_bank_distractors": ["ran"]
    }));
    assert!(
        e.iter().any(|m| m.contains("must not have choices")),
        "{e:?}"
    );

    // An empty extra word.
    let e = set_quiz(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in",
        "choices": [],
        "word_bank_text": "The cat {sat}.",
        "word_bank_distractors": ["  "]
    }));
    assert!(e.iter().any(|m| m.contains("extra bank word")), "{e:?}");

    // More bank words than 40 in all.
    let many: Vec<String> = (0..41).map(|i| format!("w{i}")).collect();
    let e = set_quiz(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in",
        "choices": [],
        "word_bank_text": "The cat {sat}.",
        "word_bank_distractors": many
    }));
    assert!(e.iter().any(|m| m.contains("at most 40 words")), "{e:?}");

    // Word bank fields on another kind are refused.
    let e = set_quiz(serde_json::json!({
        "kind": "fill_in",
        "prompt": "Fill in",
        "choices": [],
        "accepted": ["cat"],
        "word_bank_text": "The cat {sat}."
    }));
    assert!(
        e.iter().any(|m| m.contains("only allowed on word_bank")),
        "{e:?}"
    );
}

#[test]
fn word_bank_serde_round_trip_and_old_files_still_load() {
    let q: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in",
        "choices": [],
        "word_bank_text": "The {big} cat {sat} down.",
        "word_bank_distractors": ["small", "ran"],
        "word_bank_reuse": true
    }))
    .unwrap();
    assert_eq!(q.word_bank_blanks(), ["big", "sat"]);
    assert_eq!(q.word_bank_words(), ["big", "sat", "small", "ran"]);
    let text = serde_json::to_string(&q).unwrap();
    assert!(text.contains("\"word_bank_text\""), "{text}");
    assert!(text.contains("\"word_bank_reuse\":true"), "{text}");
    let back: crate::Question = serde_json::from_str(&text).unwrap();
    assert_eq!(back, q);

    // A question without the fields (every file before word bank existed)
    // loads with an empty sentence and serializes without them again.
    let plain: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Pick?",
        "choices": [
            { "id": "a", "text": "A", "correct": true },
            { "id": "b", "text": "B" }
        ]
    }))
    .unwrap();
    assert!(plain.word_bank_text.is_empty() && !plain.word_bank_reuse);
    let text = serde_json::to_string(&plain).unwrap();
    assert!(!text.contains("word_bank"), "{text}");
}

#[test]
fn numeric_answers_serde_round_trip_and_old_files_still_load() {
    let e = set_quiz(serde_json::json!({
        "kind": "numeric",
        "prompt": "How many?",
        "choices": [],
        "numeric_answers": [{ "condition": "between", "value": 10, "upper": 20.5 }]
    }));
    assert!(e.is_empty(), "{e:?}");

    let mut c = Course::from_json(HELLO).unwrap();
    let q: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "numeric",
        "prompt": "How many?",
        "choices": [],
        "numeric_answers": [{ "condition": "between", "value": 10, "upper": 20.5 }]
    }))
    .unwrap();
    c.slide_mut("s-quiz").unwrap().question = Some(q);
    let text = serde_json::to_string(&c.slide("s-quiz").unwrap().question).unwrap();
    assert!(text.contains("\"numeric_answers\""), "{text}");

    // A question without the field (every file before numeric existed)
    // loads with no answers, and serializes without the field again.
    let plain: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Pick?",
        "choices": [
            { "id": "a", "text": "A", "correct": true },
            { "id": "b", "text": "B" }
        ]
    }))
    .unwrap();
    assert!(plain.numeric_answers.is_empty());
    let text = serde_json::to_string(&plain).unwrap();
    assert!(!text.contains("numeric_answers"), "{text}");
}

fn numeric_answer(
    condition: crate::NumericCondition,
    value: f64,
    upper: Option<f64>,
) -> crate::NumericAnswer {
    crate::NumericAnswer {
        condition,
        value,
        upper,
        tolerance: None,
    }
}

#[test]
fn numeric_answers_match_at_their_edges() {
    use crate::NumericCondition;
    let eq = numeric_answer(NumericCondition::EqualTo, 42.0, None);
    assert!(eq.matches(42.0));
    assert!(!eq.matches(41.9));
    assert!(!eq.matches(f64::NAN));

    let between = numeric_answer(NumericCondition::Between, 10.0, Some(20.0));
    assert!(between.matches(10.0));
    assert!(between.matches(20.0));
    assert!(between.matches(15.0));
    assert!(!between.matches(9.9));
    assert!(!between.matches(20.1));

    let gt = numeric_answer(NumericCondition::GreaterThan, 5.0, None);
    assert!(!gt.matches(5.0));
    assert!(gt.matches(5.1));
    let ge = numeric_answer(NumericCondition::GreaterThanOrEqual, 5.0, None);
    assert!(ge.matches(5.0));
    assert!(!ge.matches(4.9));

    let lt = numeric_answer(NumericCondition::LessThan, 5.0, None);
    assert!(!lt.matches(5.0));
    assert!(lt.matches(4.9));
    let le = numeric_answer(NumericCondition::LessThanOrEqual, 5.0, None);
    assert!(le.matches(5.0));
    assert!(!le.matches(5.1));

    let ne = numeric_answer(NumericCondition::NotEqualTo, 7.0, None);
    assert!(!ne.matches(7.0));
    assert!(ne.matches(8.0));
    assert!(!numeric_answer(NumericCondition::EqualTo, f64::INFINITY, None).matches(1.0));
}

#[test]
fn numeric_answer_patterns_and_shown_text() {
    use crate::NumericCondition;
    let eq = numeric_answer(NumericCondition::EqualTo, 42.0, None);
    assert_eq!(eq.pattern().as_deref(), Some("42[:]42"));
    assert_eq!(eq.shown(), "42");

    let between = numeric_answer(NumericCondition::Between, 10.0, Some(20.0));
    assert_eq!(between.pattern().as_deref(), Some("10[:]20"));
    assert_eq!(between.shown(), "10\u{2013}20");

    let gt = numeric_answer(NumericCondition::GreaterThan, 5.0, None);
    assert_eq!(gt.pattern().as_deref(), Some("5[:]"));
    assert_eq!(gt.shown(), "> 5");
    let ge = numeric_answer(NumericCondition::GreaterThanOrEqual, 5.0, None);
    assert_eq!(ge.pattern().as_deref(), Some("5[:]"));

    let lt = numeric_answer(NumericCondition::LessThan, 5.0, None);
    assert_eq!(lt.pattern().as_deref(), Some("[:]5"));
    let le = numeric_answer(NumericCondition::LessThanOrEqual, 5.0, None);
    assert_eq!(le.pattern().as_deref(), Some("[:]5"));

    let ne = numeric_answer(NumericCondition::NotEqualTo, 7.0, None);
    assert_eq!(ne.pattern(), None, "no single range pattern exists");
    assert_eq!(ne.shown(), "\u{2260} 7");

    assert_eq!(crate::format_numeric_value(-0.0), "0");
    assert_eq!(crate::format_numeric_value(2.5), "2.5");
    assert!(crate::language_uses_decimal_comma(Some("de-DE")));
    assert!(crate::language_uses_decimal_comma(Some("fr")));
    assert!(!crate::language_uses_decimal_comma(Some("en-US")));
    assert!(!crate::language_uses_decimal_comma(None));
}

#[test]
fn sequence_warns_on_correct_flags_and_shuffle() {
    let issues = issues_of(serde_json::json!({
        "kind": "sequence",
        "prompt": "Order these.",
        "choices": [
            { "id": "a", "text": "First", "correct": true },
            { "id": "b", "text": "Second" }
        ],
        "shuffle": true
    }));
    assert!(
        issues.iter().all(|i| i.severity != Severity::Error),
        "{issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i.message.contains("ignores correct flags")),
        "{issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i.message.contains("shuffle is ignored for sequence")),
        "{issues:?}"
    );

    let e = set_quiz(serde_json::json!({
        "kind": "sequence",
        "prompt": "Order these.",
        "choices": [{ "id": "a", "text": "Only" }]
    }));
    assert!(e.iter().any(|m| m.contains("2 to 20 choices")), "{e:?}");
}

#[test]
fn matching_requires_pairs_and_warns_when_shuffle_is_set() {
    let e = set_quiz(serde_json::json!({
        "kind": "matching",
        "prompt": "Match them.",
        "choices": [{ "id": "a", "text": "A", "correct": true }],
        "pairs": [
            { "id": "p1", "left": "A", "right": "1" },
            { "id": "p2", "left": "B", "right": "2" }
        ]
    }));
    assert!(
        e.iter().any(|m| m.contains("must not have choices")),
        "{e:?}"
    );

    let e = set_quiz(serde_json::json!({
        "kind": "matching",
        "prompt": "Match them.",
        "choices": [],
        "pairs": [
            { "id": "p1", "left": "A", "right": "1" },
            { "id": "p1", "left": "B", "right": "2" }
        ]
    }));
    assert!(e.iter().any(|m| m.contains("duplicate pair id")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "matching",
        "prompt": "Match them.",
        "choices": [],
        "pairs": [
            { "id": "p1", "left": "", "right": "1" },
            { "id": "p2", "left": "B", "right": "2" }
        ]
    }));
    assert!(e.iter().any(|m| m.contains("non-empty")), "{e:?}");

    let issues = issues_of(serde_json::json!({
        "kind": "matching",
        "prompt": "Match them.",
        "choices": [],
        "shuffle": true,
        "pairs": [
            { "id": "p1", "left": "A", "right": "1" },
            { "id": "p2", "left": "B", "right": "2" }
        ]
    }));
    assert!(
        issues.iter().all(|i| i.severity != Severity::Error),
        "{issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i.message.contains("shuffle is ignored for matching")),
        "{issues:?}"
    );
}

#[test]
fn new_question_kinds_round_trip() {
    let raw = serde_json::json!({
        "kind": "matching",
        "prompt": "Match %name%",
        "choices": [],
        "pairs": [
            { "id": "p1", "left": "Left", "right": "Right" },
            { "id": "p2", "left": "L2", "right": "R2" }
        ],
        "points": 4,
        "attempts": 0
    });
    let q: crate::Question = serde_json::from_value(raw).unwrap();
    let again: crate::Question = serde_json::from_str(&serde_json::to_string(&q).unwrap()).unwrap();
    assert_eq!(q, again);
    assert!(q.choices.is_empty());
    assert!(!q.case_sensitive);
    assert!(q.hotspot_image.is_none());
    assert!(q.regions.is_empty());
    assert_eq!(q.markers, 1);
    assert!(q.drag_items.is_empty());
    assert!(q.drop_targets.is_empty());
    assert!(q.snap_to_center);
    assert!(!q.return_if_wrong);
    assert!(q.one_per_target);
    let json = serde_json::to_string(&q).unwrap();
    assert!(!json.contains("hotspot_image"));
    assert!(!json.contains("snap_to_center"));
    assert!(!json.contains("one_per_target"));
    assert!(!json.contains("markers"));
}

#[test]
fn freeform_question_round_trips_and_omits_an_absent_condition() {
    let raw = serde_json::json!({
        "kind": "freeform",
        "prompt": "Show your working.",
        "choices": [],
        "points": 7,
        "correct_when": { "compare": { "variable": "tabs_seen", "op": "ge", "value": 0 } }
    });
    let q: crate::Question = serde_json::from_value(raw.clone()).expect("freeform");
    assert_eq!(q.kind, crate::QuestionKind::Freeform);
    assert!(!q.is_survey());
    assert_eq!(q.max_points(), 7);
    let json = serde_json::to_string(&q).unwrap();
    assert!(json.contains("correct_when"), "{json}");
    let again: crate::Question = serde_json::from_str(&json).unwrap();
    assert_eq!(q, again);

    let mc: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Q?",
        "choices": [
            { "id": "a", "text": "A", "correct": true },
            { "id": "b", "text": "B" }
        ]
    }))
    .unwrap();
    assert!(!serde_json::to_string(&mc).unwrap().contains("correct_when"));
}

#[test]
fn freeform_validation_requires_a_slide_condition_and_no_other_payload() {
    let good = serde_json::json!({
        "kind": "freeform",
        "prompt": "Show your working.",
        "choices": [],
        "correct_when": { "compare": { "variable": "tabs_seen", "op": "ge", "value": 0 } }
    });
    let issues = set_quiz(good);
    assert!(issues.is_empty(), "{issues:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "freeform",
        "prompt": "No condition.",
        "choices": []
    }));
    assert!(e.iter().any(|m| m.contains("correct_when")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "freeform",
        "prompt": "Wrong slide.",
        "choices": [],
        "correct_when": {
            "object_state": { "object": "tab1", "state": "visited", "is": true }
        }
    }));
    assert!(e.iter().any(|m| m.contains("not on slide")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "freeform",
        "prompt": "Choices?",
        "choices": [{ "id": "a", "text": "A" }],
        "correct_when": { "compare": { "variable": "tabs_seen", "op": "ge", "value": 0 } }
    }));
    assert!(
        e.iter().any(|m| m.contains("must not have choices")),
        "{e:?}"
    );

    let e = set_quiz(serde_json::json!({
        "kind": "freeform",
        "prompt": "Per answer?",
        "choices": [],
        "scoring": "per_answer",
        "correct_when": { "compare": { "variable": "tabs_seen", "op": "ge", "value": 0 } }
    }));
    assert!(e.iter().any(|m| m.contains("all_or_nothing")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Q?",
        "choices": [
            { "id": "a", "text": "A", "correct": true },
            { "id": "b", "text": "B" }
        ],
        "correct_when": { "compare": { "variable": "tabs_seen", "op": "ge", "value": 0 } }
    }));
    assert!(
        e.iter().any(|m| m.contains("only allowed on freeform")),
        "{e:?}"
    );
}

#[test]
fn freeform_object_feedback_names_slide_objects_and_layers_once_and_only_on_freeform() {
    let cond =
        serde_json::json!({ "compare": { "variable": "tabs_seen", "op": "ge", "value": 0 } });
    let freeform = |feedback: serde_json::Value| {
        serde_json::json!({
            "kind": "freeform",
            "prompt": "Pick.",
            "choices": [],
            "correct_when": cond,
            "object_feedback": feedback
        })
    };
    let good = set_quiz(freeform(serde_json::json!([
        { "object": "btn-submit", "layer": "correct" }
    ])));
    assert!(good.is_empty(), "{good:?}");

    let e = set_quiz(freeform(serde_json::json!([
        { "object": "nowhere", "layer": "correct" }
    ])));
    assert!(e.iter().any(|m| m.contains("object_feedback/0")), "{e:?}");

    let e = set_quiz(freeform(serde_json::json!([
        { "object": "btn-submit", "layer": "correct" },
        { "object": "btn-submit", "layer": "incorrect" }
    ])));
    assert!(e.iter().any(|m| m.contains("listed twice")), "{e:?}");

    let e = set_quiz(freeform(serde_json::json!([
        { "object": "btn-submit", "layer": "gone" }
    ])));
    assert!(e.iter().any(|m| m.contains("gone")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Q?",
        "choices": [
            { "id": "a", "text": "A", "correct": true },
            { "id": "b", "text": "B" }
        ],
        "object_feedback": [{ "object": "btn-submit", "layer": "correct" }]
    }));
    assert!(
        e.iter()
            .any(|m| m.contains("object_feedback is only allowed on freeform")),
        "{e:?}"
    );

    // Omitted when empty, kept when set.
    let q: crate::Question = serde_json::from_value(freeform(serde_json::json!([]))).unwrap();
    assert!(
        !serde_json::to_string(&q)
            .unwrap()
            .contains("object_feedback")
    );
    assert_eq!(q.feedback_mode(), crate::FeedbackMode::None);
    let q: crate::Question = serde_json::from_value(freeform(serde_json::json!([
        { "object": "btn-submit", "layer": "correct" }
    ])))
    .unwrap();
    assert_eq!(q.feedback_mode(), crate::FeedbackMode::ByChoice);
}

fn quiz_with_objects(objects: serde_json::Value, question: serde_json::Value) -> Vec<String> {
    mutate(|c| {
        let slide = c.slide_mut("s-quiz").unwrap();
        let extra: Vec<crate::Object> = serde_json::from_value(objects).unwrap();
        slide.objects.extend(extra);
        slide.question = Some(serde_json::from_value(question).unwrap());
    })
}

#[test]
fn hotspot_rules_require_an_image_and_one_correct_region() {
    let e = set_quiz(serde_json::json!({
        "kind": "hotspot",
        "prompt": "Click it.",
        "choices": [],
        "hotspot_image": "btn-submit",
        "regions": [{ "id": "r1", "shape": "rect", "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0, "correct": true }]
    }));
    assert!(e.iter().any(|m| m.contains("not an image")), "{e:?}");

    let e = quiz_with_objects(
        serde_json::json!([{
            "id": "photo",
            "kind": { "type": "image", "src": "spill.png", "alt": "spill" },
            "frame": { "x": 40.0, "y": 40.0, "w": 200.0, "h": 120.0 }
        }]),
        serde_json::json!({
            "kind": "hotspot",
            "prompt": "Click it.",
            "choices": [{ "id": "a", "text": "A", "correct": true }],
            "hotspot_image": "photo",
            "regions": [{ "id": "r1", "shape": "rect", "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0, "correct": true }]
        }),
    );
    assert!(
        e.iter().any(|m| m.contains("must not have choices")),
        "{e:?}"
    );

    let e = quiz_with_objects(
        serde_json::json!([{
            "id": "photo",
            "kind": { "type": "image", "src": "spill.png", "alt": "spill" },
            "frame": { "x": 40.0, "y": 40.0, "w": 200.0, "h": 120.0 }
        }]),
        serde_json::json!({
            "kind": "hotspot",
            "prompt": "Click it.",
            "choices": [],
            "hotspot_image": "photo",
            "regions": [
                { "id": "r1", "shape": "rect", "x": 0.0, "y": 0.0, "w": 0.0, "h": 10.0, "correct": false },
                { "id": "r1", "shape": "ellipse", "x": 100000.0, "y": -100000.0, "w": 10.0, "h": 10.0, "correct": false }
            ],
            "markers": 0
        }),
    );
    assert!(
        e.iter().any(|m| m.contains("at least one correct")),
        "{e:?}"
    );
    assert!(e.iter().any(|m| m.contains("duplicate region")), "{e:?}");
    assert!(e.iter().any(|m| m.contains("w and h")), "{e:?}");
    assert!(
        e.iter().any(|m| m.contains("markers must be 1 to 10")),
        "{e:?}"
    );

    let e = quiz_with_objects(
        serde_json::json!([{
            "id": "photo",
            "kind": { "type": "image", "src": "spill.png", "alt": "spill" },
            "frame": { "x": 40.0, "y": 40.0, "w": 200.0, "h": 120.0 }
        }]),
        serde_json::json!({
            "kind": "hotspot",
            "prompt": "Click it.",
            "choices": [],
            "hotspot_image": "photo",
            "regions": [
                { "id": "r1", "shape": "ellipse", "x": 10.0, "y": 10.0, "w": 40.0, "h": 20.0, "correct": true }
            ]
        }),
    );
    assert!(e.is_empty(), "{e:?}");
}

fn hotspot_issues(question: serde_json::Value) -> Vec<crate::Issue> {
    let mut c = Course::from_json(HELLO).unwrap();
    let slide = c.slide_mut("s-quiz").unwrap();
    let extra: Vec<crate::Object> = serde_json::from_value(serde_json::json!([{
        "id": "photo",
        "kind": { "type": "image", "src": "spill.png", "alt": "spill" },
        "frame": { "x": 40.0, "y": 40.0, "w": 200.0, "h": 120.0 }
    }]))
    .unwrap();
    slide.objects.extend(extra);
    slide.question = Some(serde_json::from_value(question).unwrap());
    c.validate()
}

fn three_region_hotspot(markers: u32, require_all: Option<bool>) -> serde_json::Value {
    let mut q = serde_json::json!({
        "kind": "hotspot",
        "prompt": "Find the hazards.",
        "choices": [],
        "hotspot_image": "photo",
        "regions": [
            { "id": "r1", "shape": "rect", "x": 40.0, "y": 40.0, "w": 20.0, "h": 20.0, "correct": true },
            { "id": "r2", "shape": "rect", "x": 80.0, "y": 40.0, "w": 20.0, "h": 20.0, "correct": true },
            { "id": "r3", "shape": "rect", "x": 120.0, "y": 40.0, "w": 20.0, "h": 20.0, "correct": true },
            { "id": "r4", "shape": "rect", "x": 160.0, "y": 40.0, "w": 20.0, "h": 20.0 }
        ],
        "markers": markers
    });
    if let Some(v) = require_all {
        q["require_all_regions"] = serde_json::json!(v);
    }
    q
}

#[test]
fn hotspot_require_all_regions_defaults_true_and_is_omitted_when_true() {
    let q: crate::Question = serde_json::from_value(three_region_hotspot(3, None)).unwrap();
    assert!(q.require_all_regions);
    let json = serde_json::to_string(&q).unwrap();
    assert!(!json.contains("require_all_regions"), "{json}");

    let q: crate::Question = serde_json::from_value(three_region_hotspot(3, Some(false))).unwrap();
    assert!(!q.require_all_regions);
    let json = serde_json::to_string(&q).unwrap();
    assert!(json.contains("\"require_all_regions\":false"), "{json}");
    let again: crate::Question = serde_json::from_str(&json).unwrap();
    assert_eq!(q, again);
}

#[test]
fn hotspot_warns_when_markers_cannot_cover_every_correct_region() {
    let issues = hotspot_issues(three_region_hotspot(1, None));
    assert!(
        issues.iter().all(|i| i.severity != Severity::Error),
        "{issues:?}"
    );
    assert!(
        issues.iter().any(|i| i.severity == Severity::Warning
            && i.message.contains("must find all 3 correct regions")),
        "{issues:?}"
    );

    for q in [
        three_region_hotspot(3, None),
        three_region_hotspot(1, Some(false)),
    ] {
        let issues = hotspot_issues(q);
        assert!(
            !issues.iter().any(|i| i.message.contains("must find all")),
            "{issues:?}"
        );
    }
}

#[test]
fn drag_drop_rules_reject_shared_ids_and_missing_targets() {
    let e = quiz_with_objects(
        serde_json::json!([
            { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }, "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
            { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" }, "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 } }
        ]),
        serde_json::json!({
            "kind": "drag_drop",
            "prompt": "Sort them.",
            "choices": [{ "id": "a", "text": "A" }],
            "drag_items": [{ "item": "card", "target": "card" }],
            "drop_targets": ["card"]
        }),
    );
    assert!(
        e.iter().any(|m| m.contains("must not have choices")),
        "{e:?}"
    );
    assert!(
        e.iter()
            .any(|m| m.contains("cannot target") || m.contains("both a drag item")),
        "{e:?}"
    );

    let e = quiz_with_objects(
        serde_json::json!([
            { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }, "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
            { "id": "chip", "kind": { "type": "shape", "shape": "rectangle", "fill": "#223344" }, "frame": { "x": 0.0, "y": 80.0, "w": 40.0, "h": 40.0 } },
            { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" }, "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 } }
        ]),
        serde_json::json!({
            "kind": "drag_drop",
            "prompt": "Sort them.",
            "choices": [],
            "drag_items": [
                { "item": "card", "target": "box" },
                { "item": "card", "target": "missing" }
            ],
            "drop_targets": ["box", "box"]
        }),
    );
    assert!(e.iter().any(|m| m.contains("duplicate drag item")), "{e:?}");
    assert!(
        e.iter().any(|m| m.contains("duplicate drop target")),
        "{e:?}"
    );
    assert!(
        e.iter().any(|m| m.contains("not a base-layer object")),
        "{e:?}"
    );

    let e = quiz_with_objects(
        serde_json::json!([
            { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }, "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
            { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" }, "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 } },
            { "id": "decoy", "kind": { "type": "shape", "shape": "ellipse", "fill": "#556677" }, "frame": { "x": 400.0, "y": 0.0, "w": 80.0, "h": 80.0 } }
        ]),
        serde_json::json!({
            "kind": "drag_drop",
            "prompt": "Sort them.",
            "choices": [],
            "drag_items": [{ "item": "card", "target": "box" }],
            "drop_targets": ["box", "decoy"],
            "snap_to_center": false,
            "return_if_wrong": true,
            "one_per_target": false
        }),
    );
    assert!(e.is_empty(), "{e:?}");
}

fn drag_drop_issues(
    one_per_target: bool,
    second_target: &str,
    group_the_box: bool,
) -> Vec<crate::Issue> {
    let mut c = Course::from_json(HELLO).unwrap();
    let slide = c.slide_mut("s-quiz").unwrap();
    let mut objects: Vec<crate::Object> = serde_json::from_value(serde_json::json!([
        { "id": "card1", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }, "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
        { "id": "card2", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }, "frame": { "x": 0.0, "y": 80.0, "w": 40.0, "h": 40.0 } },
        { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" }, "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 } },
        { "id": "box2", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" }, "frame": { "x": 400.0, "y": 0.0, "w": 80.0, "h": 80.0 } }
    ]))
    .unwrap();
    if group_the_box {
        for o in objects
            .iter_mut()
            .filter(|o| o.id == "box" || o.id == "box2")
        {
            o.group = Some("g1".into());
        }
        slide.groups.push(
            serde_json::from_value(serde_json::json!({ "id": "g1", "interactive": true })).unwrap(),
        );
    }
    slide.objects.extend(objects);
    slide.question = Some(
        serde_json::from_value(serde_json::json!({
            "kind": "drag_drop",
            "prompt": "Sort them.",
            "choices": [],
            "drag_items": [
                { "item": "card1", "target": "box" },
                { "item": "card2", "target": second_target }
            ],
            "drop_targets": ["box", "box2"],
            "one_per_target": one_per_target
        }))
        .unwrap(),
    );
    c.validate()
}

#[test]
fn drag_drop_warns_when_items_share_a_target_under_one_per_target() {
    let issues = drag_drop_issues(true, "box", false);
    assert!(
        issues.iter().all(|i| i.severity != Severity::Error),
        "{issues:?}"
    );
    assert!(
        issues.iter().any(|i| i.severity == Severity::Warning
            && i.message.contains("only one item can stay on a target")),
        "{issues:?}"
    );
    for issues in [
        drag_drop_issues(false, "box", false),
        drag_drop_issues(true, "box2", false),
    ] {
        assert!(
            !issues
                .iter()
                .any(|i| i.message.contains("only one item can stay")),
            "{issues:?}"
        );
    }
}

#[test]
fn drag_drop_warns_when_a_drop_target_is_in_an_interactive_group() {
    let issues = drag_drop_issues(true, "box2", true);
    assert!(
        issues.iter().all(|i| i.severity != Severity::Error),
        "{issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains("interactive group")),
        "{issues:?}"
    );
    let issues = drag_drop_issues(true, "box2", false);
    assert!(
        !issues
            .iter()
            .any(|i| i.message.contains("interactive group")),
        "{issues:?}"
    );
}

fn course_with_image_crop(crop: Option<crate::CropRect>) -> Course {
    course_with_media(crate::ObjectKind::Image {
        zoomable: false,
        adjust: None,
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        frame: None,
        src: "media/pic.png".into(),
        alt: "A picture".into(),
        crop,
        outline: None,
        shape: None,
        compression: None,
    })
}

#[test]
fn image_crop_round_trips_and_is_omitted_when_unset() {
    let mut c = course_with_image_crop(None);
    let saved = c.to_json().unwrap();
    assert!(!saved.contains("\"crop\""));
    assert_eq!(Course::from_json(&saved).unwrap(), c);

    let crop = crate::CropRect {
        x: 0.1,
        y: 0.2,
        w: 0.5,
        h: 0.6,
    };
    c = course_with_image_crop(Some(crop));
    let saved = c.to_json().unwrap();
    assert!(saved.contains("\"crop\""));
    let reloaded = Course::from_json(&saved).unwrap();
    assert_eq!(reloaded, c);
    assert_eq!(reloaded.to_json().unwrap(), saved);
}

#[test]
fn object_stretch_round_trips_and_is_omitted_when_false() {
    let mut c = course_with_image_crop(None);
    let saved = c.to_json().unwrap();
    assert!(!saved.contains("\"stretch\""));
    if let Some(media) = c.scenes[0].slides[0].objects.last_mut() {
        media.stretch = true;
    }
    let saved = c.to_json().unwrap();
    assert!(saved.contains("\"stretch\": true"));
    let reloaded = Course::from_json(&saved).unwrap();
    assert!(reloaded.scenes[0].slides[0].objects.last().unwrap().stretch);
    assert_eq!(reloaded.to_json().unwrap(), saved);
}

#[test]
fn hostile_image_crops_are_validation_errors() {
    let bad = [
        crate::CropRect {
            x: f32::NAN,
            y: 0.0,
            w: 0.5,
            h: 0.5,
        },
        crate::CropRect {
            x: -0.1,
            y: 0.0,
            w: 0.5,
            h: 0.5,
        },
        crate::CropRect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.5,
        },
        crate::CropRect {
            x: 0.0,
            y: 0.0,
            w: 0.5,
            h: -0.2,
        },
        crate::CropRect {
            x: 0.8,
            y: 0.0,
            w: 0.5,
            h: 0.5,
        },
        crate::CropRect {
            x: 0.0,
            y: 0.8,
            w: 0.5,
            h: 0.5,
        },
    ];
    for crop in bad {
        let e = errors(&course_with_image_crop(Some(crop)));
        assert!(
            e.iter().any(|m| m.contains("/kind/crop")),
            "crop {crop:?} not refused: {e:?}"
        );
    }
}

#[test]
fn slide_notes_round_trip_and_omitted_when_empty() {
    let mut c = Course::from_json(HELLO).unwrap();
    assert_eq!(c.slide("s-intro").unwrap().notes, "");
    let json = c.to_json().unwrap();
    assert!(!json.contains("\"notes\""));

    c.slide_mut("s-intro").unwrap().notes = "Welcome speaker notes".to_owned();
    let json_with_notes = c.to_json().unwrap();
    assert!(json_with_notes.contains("\"notes\": \"Welcome speaker notes\""));

    let restored = Course::from_json(&json_with_notes).unwrap();
    assert_eq!(
        restored.slide("s-intro").unwrap().notes,
        "Welcome speaker notes"
    );
}

fn course_with_media(kind: crate::ObjectKind) -> Course {
    let mut course = Course::from_json(HELLO).unwrap();
    let slide = &mut course.scenes[0].slides[0];
    slide.objects.push(crate::Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "media1".into(),
        name: "Media".into(),
        kind,
        frame: crate::Rect {
            x: 0.0,
            y: 0.0,
            w: 48.0,
            h: 48.0,
        },
        timing: crate::Timing::default(),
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
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    course
}

#[test]
fn valid_caption_paths_are_accepted_for_audio_and_video() {
    for kind in [
        crate::ObjectKind::Audio {
            src: "sound.wav".into(),
            autoplay: false,
            captions: Some("captions/sound.VTT".into()),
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
        crate::ObjectKind::Video {
            src: "clip.mp4".into(),
            autoplay: false,
            captions: Some("clip.vtt".into()),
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
            rate: 1.0,
            loop_playback: false,
            caption_tracks: Vec::new(),
        },
    ] {
        let course = course_with_media(kind);
        assert_eq!(errors(&course), Vec::<String>::new());
    }
}

#[test]
fn web_urls_must_be_https_with_a_host() {
    for url in [
        "http://example.com",
        "https://",
        "https:///path",
        "https://user@example.com",
        "https://exa mple.com",
    ] {
        let course = course_with_media(crate::ObjectKind::Web {
            source: crate::WebSource::Url { url: url.into() },
            trusted: false,
            single_file: false,
        });
        assert!(
            errors(&course)
                .iter()
                .any(|error| error.contains("https://")),
            "{url:?} must be rejected: {:?}",
            errors(&course)
        );
    }

    let course = course_with_media(crate::ObjectKind::Web {
        source: crate::WebSource::Url {
            url: "https://example.com/lesson?x=1".into(),
        },
        trusted: false,
        single_file: false,
    });
    assert_eq!(errors(&course), Vec::<String>::new());
}

#[test]
fn web_folder_paths_must_stay_inside_media_web_and_entry_must_be_relative() {
    let bad_paths = [
        "/web/site",
        "../web/site",
        "web/../site",
        "web",
        "other/site",
    ];
    for path in bad_paths {
        let course = course_with_media(crate::ObjectKind::Web {
            source: crate::WebSource::Folder {
                path: path.into(),
                entry: "index.html".into(),
            },
            trusted: false,
            single_file: false,
        });
        assert!(
            errors(&course)
                .iter()
                .any(|error| error.contains("web folder path")),
            "{path:?} must be rejected: {:?}",
            errors(&course)
        );
    }

    for entry in ["", "../index.html", "/index.html", "nested/../index.html"] {
        let course = course_with_media(crate::ObjectKind::Web {
            source: crate::WebSource::Folder {
                path: "web/site".into(),
                entry: entry.into(),
            },
            trusted: false,
            single_file: false,
        });
        assert!(
            errors(&course)
                .iter()
                .any(|error| error.contains("web folder entry")),
            "{entry:?} must be rejected: {:?}",
            errors(&course)
        );
    }

    let course = course_with_media(crate::ObjectKind::Web {
        source: crate::WebSource::Folder {
            path: "web/site".into(),
            entry: "index.html".into(),
        },
        trusted: false,
        single_file: false,
    });
    assert_eq!(errors(&course), Vec::<String>::new());
}

#[test]
fn web_folder_entry_defaults_to_index_html_and_round_trips() {
    let kind: crate::ObjectKind = serde_json::from_value(serde_json::json!({
        "type": "web",
        "source": { "type": "folder", "path": "web/site" }
    }))
    .expect("folder without an entry");
    assert_eq!(
        kind,
        crate::ObjectKind::Web {
            source: crate::WebSource::Folder {
                path: "web/site".into(),
                entry: "index.html".into()
            },
            trusted: false,
            single_file: false,
        }
    );
    let value = serde_json::to_value(&kind).expect("serialize");
    assert!(
        value["source"].get("entry").is_none(),
        "the default entry is omitted"
    );
}

#[test]
fn m55b_b42_web_trusted_round_trip() {
    let untrusted: crate::ObjectKind = serde_json::from_value(serde_json::json!({
        "type": "web",
        "source": { "type": "folder", "path": "web/site" }
    }))
    .expect("missing trusted deserializes");
    assert_eq!(
        untrusted,
        crate::ObjectKind::Web {
            source: crate::WebSource::Folder {
                path: "web/site".into(),
                entry: "index.html".into(),
            },
            trusted: false,
            single_file: false,
        }
    );
    let untrusted_val = serde_json::to_value(&untrusted).expect("serialize untrusted");
    assert!(
        untrusted_val.get("trusted").is_none(),
        "trusted: false is omitted on serialization"
    );

    let trusted = crate::ObjectKind::Web {
        source: crate::WebSource::Folder {
            path: "web/site".into(),
            entry: "index.html".into(),
        },
        trusted: true,
        single_file: false,
    };
    let trusted_val = serde_json::to_value(&trusted).expect("serialize trusted");
    assert_eq!(trusted_val.get("trusted"), Some(&serde_json::json!(true)));
    let round_tripped: crate::ObjectKind =
        serde_json::from_value(trusted_val).expect("round-trip trusted");
    assert_eq!(round_tripped, trusted);
}

#[test]
fn web_folder_caps_are_inclusive() {
    assert!(crate::web_folder_within_caps(
        crate::WEB_MAX_FILES,
        crate::WEB_MAX_BYTES
    ));
    assert!(!crate::web_folder_within_caps(crate::WEB_MAX_FILES + 1, 0));
    assert!(!crate::web_folder_within_caps(0, crate::WEB_MAX_BYTES + 1));
}

#[test]
fn lottie_defaults_load_and_serialise_away() {
    let kind: crate::ObjectKind =
        serde_json::from_value(serde_json::json!({ "type": "lottie", "src": "anim.json" }))
            .expect("Lottie defaults");
    let crate::ObjectKind::Lottie {
        loop_playback,
        autoplay,
        speed,
        ..
    } = &kind
    else {
        panic!("expected a Lottie kind");
    };
    assert!(*loop_playback);
    assert!(*autoplay);
    assert!((*speed - 1.0).abs() < f32::EPSILON);

    let value = serde_json::to_value(&kind).expect("serialize");
    assert!(value.get("loop").is_none(), "default loop is omitted");
    assert!(
        value.get("autoplay").is_none(),
        "default autoplay is omitted"
    );
    assert!(value.get("speed").is_none(), "default speed is omitted");

    // The model field is named `loop` in JSON.
    let explicit: crate::ObjectKind = serde_json::from_value(serde_json::json!({
        "type": "lottie",
        "src": "anim.json",
        "loop": false,
        "autoplay": false,
        "speed": 2.0
    }))
    .expect("explicit Lottie settings");
    let value = serde_json::to_value(&explicit).expect("serialize");
    assert_eq!(value.get("loop"), Some(&serde_json::json!(false)));
    assert_eq!(value.get("autoplay"), Some(&serde_json::json!(false)));
    assert_eq!(value.get("speed"), Some(&serde_json::json!(2.0)));
}

#[test]
fn lottie_speed_outside_the_range_is_a_validation_error() {
    let course = course_with_media(crate::ObjectKind::Lottie {
        src: "anim.json".into(),
        loop_playback: true,
        autoplay: true,
        speed: 5.0,
    });
    assert!(
        errors(&course).iter().any(|e| e.contains("Lottie speed")),
        "{:?}",
        errors(&course)
    );
}

#[test]
fn unsafe_or_non_vtt_caption_paths_name_the_object_for_audio_and_video() {
    for kind in [
        crate::ObjectKind::Audio {
            src: "sound.wav".into(),
            autoplay: false,
            captions: Some("../sound.vtt".into()),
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
        crate::ObjectKind::Video {
            src: "clip.mp4".into(),
            autoplay: false,
            captions: Some("clip.srt".into()),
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
            rate: 1.0,
            loop_playback: false,
            caption_tracks: Vec::new(),
        },
    ] {
        let course = course_with_media(kind);
        let found = errors(&course);
        assert!(
            found.iter().any(|e| e.contains("media1")),
            "object must be named: {found:?}"
        );
    }
}

#[test]
fn caption_field_is_omitted_when_unset_and_round_trips_when_set() {
    let mut course = course_with_media(crate::ObjectKind::Video {
        src: "clip.mp4".into(),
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
        controls: crate::VideoControls::None,
        rate: 1.0,
        loop_playback: false,
        caption_tracks: Vec::new(),
    });
    let json = course.to_json().unwrap();
    assert!(!json.contains("captions"));

    if let crate::ObjectKind::Video { captions, .. } =
        &mut course.scenes[0].slides[0].objects.last_mut().unwrap().kind
    {
        *captions = Some("clip.vtt".into());
    }
    let json = course.to_json().unwrap();
    assert!(json.contains("\"captions\""));
    assert!(json.contains("clip.vtt"));
    let restored = Course::from_json(&json).unwrap();
    assert_eq!(restored, course);
}

#[test]
fn default_media_volume_and_trim_serialize_exactly_as_before() {
    let course = course_with_media(crate::ObjectKind::Audio {
        src: "sound.wav".into(),
        autoplay: false,
        captions: Some("sound.vtt".into()),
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
    });
    let object = course.scenes[0].slides[0].objects.last().unwrap();
    assert_eq!(
        serde_json::to_value(object).unwrap(),
        serde_json::json!({
            "id": "media1",
            "name": "Media",
            "kind": {
                "type": "audio",
                "src": "sound.wav",
                "autoplay": false,
                "captions": "sound.vtt"
            },
            "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
            "timing": { "start_ms": 0 },
            "initial_state": "normal"
        })
    );
    let json = course.to_json().unwrap();
    assert!(!json.contains("\"volume\""));
    assert!(!json.contains("\"trim\""));
}

#[test]
fn media_volume_and_trim_round_trip() {
    let mut course = course_with_media(crate::ObjectKind::Video {
        src: "clip.mp4".into(),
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
        controls: crate::VideoControls::None,
        rate: 1.0,
        loop_playback: false,
        caption_tracks: Vec::new(),
    });
    if let crate::ObjectKind::Video { volume, trim, .. } =
        &mut course.scenes[0].slides[0].objects.last_mut().unwrap().kind
    {
        *volume = 0.35;
        *trim = Some(crate::Trim {
            start_ms: 1000,
            end_ms: Some(4000),
        });
    }
    let json = course.to_json().unwrap();
    assert!(json.contains("\"volume\": 0.35"));
    assert!(json.contains("\"start_ms\": 1000"));
    assert!(json.contains("\"end_ms\": 4000"));
    let restored = Course::from_json(&json).unwrap();
    assert_eq!(restored, course);
}

#[test]
fn media_volume_and_trim_validation_rejects_hostile_values() {
    let with = |volume: f32, trim: Option<crate::Trim>| {
        course_with_media(crate::ObjectKind::Audio {
            src: "sound.wav".into(),
            autoplay: false,
            captions: None,
            volume,
            trim,
            cuts: Vec::new(),
            splits: Vec::new(),
            compression: None,
            fade_in_ms: 0,
            fade_out_ms: 0,
            loop_playback: false,
            rate: 1.0,
            caption_tracks: Vec::new(),
            narration: None,
        })
    };

    for volume in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.1, 1.1] {
        let e = errors(&with(volume, None));
        assert!(
            e.iter().any(|m| m.contains("/kind/volume")),
            "volume {volume} not refused: {e:?}"
        );
    }
    assert_eq!(
        errors(&with(
            0.0,
            Some(crate::Trim {
                start_ms: 0,
                end_ms: Some(crate::MAX_TRIM_MS),
            }),
        )),
        Vec::<String>::new()
    );

    let e = errors(&with(
        1.0,
        Some(crate::Trim {
            start_ms: crate::MAX_TRIM_MS + 1,
            end_ms: None,
        }),
    ));
    assert!(e.iter().any(|m| m.contains("/kind/trim/start_ms")), "{e:?}");

    let e = errors(&with(
        1.0,
        Some(crate::Trim {
            start_ms: 1000,
            end_ms: Some(crate::MAX_TRIM_MS + 1),
        }),
    ));
    assert!(e.iter().any(|m| m.contains("/kind/trim/end_ms")), "{e:?}");

    for end_ms in [0, 1000] {
        let e = errors(&with(
            1.0,
            Some(crate::Trim {
                start_ms: 1000,
                end_ms: Some(end_ms),
            }),
        ));
        assert!(
            e.iter().any(|m| m.contains("must be after its start")),
            "end {end_ms} not refused: {e:?}"
        );
    }
}

#[test]
fn m109_s1_cuts_and_splits_omit_when_empty_and_round_trip_sorted() {
    let plain = course_with_media(crate::ObjectKind::Audio {
        src: "sound.wav".into(),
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
    });
    let json = plain.to_json().unwrap();
    assert!(!json.contains("\"cuts\""), "{json}");
    assert!(!json.contains("\"splits\""), "{json}");

    let course = course_with_media(crate::ObjectKind::Video {
        src: "clip.mp4".into(),
        autoplay: false,
        captions: None,
        volume: 1.0,
        trim: Some(crate::Trim {
            start_ms: 1000,
            end_ms: Some(10_000),
        }),
        cuts: vec![
            crate::MediaCut {
                start_ms: 3000,
                end_ms: 4000,
            },
            crate::MediaCut {
                start_ms: 1000,
                end_ms: 2000,
            },
        ],
        splits: vec![5000, 2000],
        cues: Vec::new(),
        poster: None,
        compression: None,
        new_window: false,
        fade_in_ms: 0,
        fade_out_ms: 0,
        controls: crate::VideoControls::None,
        rate: 1.0,
        loop_playback: false,
        caption_tracks: Vec::new(),
    });
    let json = course.to_json().unwrap();
    assert!(json.contains("\"cuts\""), "{json}");
    assert!(json.contains("\"splits\""), "{json}");
    let restored = Course::from_json(&json).unwrap();
    let crate::ObjectKind::Video { cuts, splits, .. } =
        &restored.scenes[0].slides[0].objects.last().unwrap().kind
    else {
        panic!("expected video");
    };
    assert_eq!(
        *cuts,
        vec![
            crate::MediaCut {
                start_ms: 1000,
                end_ms: 2000
            },
            crate::MediaCut {
                start_ms: 3000,
                end_ms: 4000
            },
        ]
    );
    assert_eq!(*splits, vec![2000, 5000]);
}

#[test]
fn m109_s1_media_cut_validation_rejects_hostile_and_degenerate_cuts() {
    fn cut(start_ms: u64, end_ms: u64) -> crate::MediaCut {
        crate::MediaCut { start_ms, end_ms }
    }
    let with = |trim: Option<crate::Trim>, cuts: Vec<crate::MediaCut>, splits: Vec<u64>| {
        course_with_media(crate::ObjectKind::Audio {
            src: "sound.wav".into(),
            autoplay: false,
            captions: None,
            volume: 1.0,
            trim,
            cuts,
            splits,
            compression: None,
            fade_in_ms: 0,
            fade_out_ms: 0,
            loop_playback: false,
            rate: 1.0,
            caption_tracks: Vec::new(),
            narration: None,
        })
    };
    let trim = |start_ms: u64, end_ms: u64| {
        Some(crate::Trim {
            start_ms,
            end_ms: Some(end_ms),
        })
    };

    // A plain valid cut, and touching cuts, pass.
    assert_eq!(
        errors(&with(trim(0, 10_000), vec![cut(2000, 3000)], vec![1500])),
        Vec::<String>::new()
    );
    assert_eq!(
        errors(&with(
            trim(0, 10_000),
            vec![cut(1000, 2000), cut(2000, 3000)],
            Vec::new()
        )),
        Vec::<String>::new()
    );

    // Too many cuts and splits.
    let many_cuts: Vec<crate::MediaCut> = (0..65u64).map(|i| cut(i * 200, i * 200 + 100)).collect();
    let e = errors(&with(None, many_cuts, Vec::new()));
    assert!(e.iter().any(|m| m.contains("at most 64 cuts")), "{e:?}");
    let e = errors(&with(None, Vec::new(), (0..65u64).collect()));
    assert!(e.iter().any(|m| m.contains("at most 64 splits")), "{e:?}");

    // Empty, reversed, zero-length and hostile times.
    for bad in [cut(1000, 1000), cut(2000, 1000), cut(0, 0), cut(1000, 1050)] {
        let e = errors(&with(None, vec![bad], Vec::new()));
        assert!(!e.is_empty(), "cut {bad:?} was accepted");
    }
    let e = errors(&with(None, vec![cut(0, u64::MAX)], Vec::new()));
    assert!(e.iter().any(|m| m.contains("/kind/cuts/0/end_ms")), "{e:?}");
    let e = errors(&with(None, Vec::new(), vec![crate::MAX_TRIM_MS + 1]));
    assert!(e.iter().any(|m| m.contains("/kind/splits/0")), "{e:?}");
    let e = errors(&with(
        None,
        vec![cut(crate::MAX_TRIM_MS + 1, crate::MAX_TRIM_MS + 500)],
        Vec::new(),
    ));
    assert!(
        e.iter().any(|m| m.contains("/kind/cuts/0/start_ms")),
        "{e:?}"
    );

    // Overlap, including stored out of order.
    for cuts in [
        vec![cut(0, 2000), cut(1000, 3000)],
        vec![cut(1000, 3000), cut(0, 2000)],
    ] {
        let e = errors(&with(trim(0, 10_000), cuts, Vec::new()));
        assert!(e.iter().any(|m| m.contains("overlaps")), "{e:?}");
    }

    // A kept part shorter than the minimum, and nothing kept at all.
    let e = errors(&with(trim(0, 1000), vec![cut(50, 950)], Vec::new()));
    assert!(e.iter().any(|m| m.contains("kept part")), "{e:?}");
    let e = errors(&with(trim(0, 1000), vec![cut(0, 1000)], Vec::new()));
    assert!(
        e.iter().any(|m| m.contains("at least one kept part")),
        "{e:?}"
    );
}

#[test]
fn m109_s1_cue_in_removed_part_warns_by_name_and_outside_trim_cut_warns() {
    fn cue(id: &str, name: &str, at_ms: f64) -> crate::Cue {
        crate::Cue {
            id: id.into(),
            at_ms,
            name: name.into(),
            pause: false,
        }
    }
    let course = course_with_media(crate::ObjectKind::Video {
        src: "clip.mp4".into(),
        autoplay: false,
        captions: None,
        volume: 1.0,
        trim: Some(crate::Trim {
            start_ms: 0,
            end_ms: Some(10_000),
        }),
        cuts: vec![crate::MediaCut {
            start_ms: 1000,
            end_ms: 2000,
        }],
        splits: Vec::new(),
        cues: vec![
            cue("at_start", "At Start", 1000.0),
            cue("inside", "Inside", 1500.0),
            cue("at_end", "At End", 2000.0),
        ],
        poster: None,
        compression: None,
        new_window: false,
        fade_in_ms: 0,
        fade_out_ms: 0,
        controls: crate::VideoControls::None,
        rate: 1.0,
        loop_playback: false,
        caption_tracks: Vec::new(),
    });
    let warnings: Vec<String> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == crate::Severity::Warning)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("At Start") && w.contains("removed part")),
        "{warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("Inside") && w.contains("removed part")),
        "{warnings:?}"
    );
    assert!(
        !warnings.iter().any(|w| w.contains("At End")),
        "a cue exactly at a cut end is kept: {warnings:?}"
    );

    // Fractional cue boundaries match runtime half-open `[start, end)` semantics.
    let fractional_course = course_with_media(crate::ObjectKind::Video {
        src: "clip.mp4".into(),
        autoplay: false,
        captions: None,
        volume: 1.0,
        trim: None,
        cuts: vec![crate::MediaCut {
            start_ms: 2000,
            end_ms: 5000,
        }],
        splits: Vec::new(),
        cues: vec![
            cue("before_cut", "Before Cut", 1999.7),
            cue("inside_cut_end", "Inside Cut End", 4999.7),
        ],
        poster: None,
        compression: None,
        new_window: false,
        fade_in_ms: 0,
        fade_out_ms: 0,
        controls: crate::VideoControls::None,
        rate: 1.0,
        loop_playback: false,
        caption_tracks: Vec::new(),
    });
    let frac_warnings: Vec<String> = fractional_course
        .validate()
        .into_iter()
        .filter(|i| i.severity == crate::Severity::Warning)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect();
    assert!(
        frac_warnings.iter().any(|w| w.contains("Inside Cut End")
            && w.contains("removed part")
            && w.contains("4999.7 ms")),
        "a fractional cue at 4999.7 ms inside [2000, 5000) must warn: {frac_warnings:?}"
    );
    assert!(
        !frac_warnings.iter().any(|w| w.contains("Before Cut")),
        "a fractional cue at 1999.7 ms outside [2000, 5000) must not warn: {frac_warnings:?}"
    );

    let course = course_with_media(crate::ObjectKind::Audio {
        src: "sound.wav".into(),
        autoplay: false,
        captions: None,
        volume: 1.0,
        trim: Some(crate::Trim {
            start_ms: 1000,
            end_ms: Some(5000),
        }),
        cuts: vec![crate::MediaCut {
            start_ms: 6000,
            end_ms: 7000,
        }],
        splits: Vec::new(),
        compression: None,
        fade_in_ms: 0,
        fade_out_ms: 0,
        loop_playback: false,
        rate: 1.0,
        caption_tracks: Vec::new(),
        narration: None,
    });
    let warnings: Vec<String> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == crate::Severity::Warning)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("/kind/cuts/0") && w.contains("wholly outside")),
        "{warnings:?}"
    );
    assert_eq!(errors(&course), Vec::<String>::new());
}

#[test]
fn language_and_strings_are_omitted_when_unset_and_validated_when_set() {
    let mut course = Course::from_json(HELLO).unwrap();
    let json = course.to_json().unwrap();
    assert!(!json.contains("\"language\""));
    assert!(!json.contains("\"strings\""));

    course.language = Some("fr-CA".to_owned());
    course
        .strings
        .insert("courseComplete".to_owned(), "Cours terminé".to_owned());
    course.strings.insert("notAKey".to_owned(), "x".to_owned());
    let json = course.to_json().unwrap();
    assert!(json.contains("fr-CA"));
    let issues = course.validate();
    assert!(issues.iter().any(
        |issue| issue.path == "/strings/notAKey" && issue.severity == crate::Severity::Warning
    ));
    assert!(
        !issues
            .iter()
            .any(|issue| issue.severity == crate::Severity::Error)
    );

    course.language = Some("31".to_owned());
    assert!(
        course
            .validate()
            .iter()
            .any(|issue| issue.path == "/language" && issue.severity == crate::Severity::Error)
    );
}

#[test]
fn chrome_strings_fall_back_to_english_and_fill_placeholders() {
    let mut course = Course::from_json(HELLO).unwrap();
    assert_eq!(course.chrome_string("courseComplete"), "Course complete");
    assert_eq!(course.chrome_string("unknown"), "");
    course
        .strings
        .insert("markersPlaced".to_owned(), "{n} placé(s)".to_owned());
    assert_eq!(course.chrome_string("markersPlaced"), "{n} placé(s)");
    assert_eq!(
        crate::fill(course.chrome_string("markersPlaced"), &[("n", "3")]),
        "3 placé(s)"
    );
    assert_eq!(crate::fill("a {x} b", &[]), "a {x} b");
}

#[test]
fn m43_s2_chrome_strings_list_matches_fallback_table() {
    let course = Course::from_json(HELLO).unwrap();
    let mut seen = std::collections::HashSet::new();
    for &(key, english) in crate::CHROME_STRINGS {
        assert!(seen.insert(key), "duplicate CHROME_STRINGS key: {key}");
        assert_eq!(crate::chrome_string_default(key), Some(english));
        assert_eq!(course.chrome_string(key), english);
    }
    assert_eq!(crate::chrome_string_default("unknown"), None);
    assert_eq!(course.chrome_string("unknown"), "");
}

#[test]
fn m90b_3_captions_and_aa_have_distinct_accessible_names_and_tooltips() {
    let course = Course::from_json(HELLO).unwrap();
    assert_eq!(course.chrome_string("captions"), "Captions on/off");
    assert_eq!(
        course.chrome_string("captionsTooltip"),
        "Captions on/off (C)"
    );
    assert_eq!(course.chrome_string("captionStyle"), "Caption text size");
    assert_ne!(
        course.chrome_string("captions"),
        course.chrome_string("captionStyle")
    );
    assert_ne!(
        course.chrome_string("captionsTooltip"),
        course.chrome_string("captionStyle")
    );
}

#[test]
fn m43_s2_validate_warns_when_override_drops_placeholder() {
    let mut course = Course::from_json(HELLO).unwrap();
    // Keeping the placeholder emits no warning.
    course
        .strings
        .insert("speedValue".to_owned(), "{n}x".to_owned());
    let warnings: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|i| i.path == "/strings/speedValue" && i.severity == crate::Severity::Warning)
        .collect();
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    // Dropping {n} emits a warning at /strings/speedValue.
    course
        .strings
        .insert("speedValue".to_owned(), "Fast".to_owned());
    let warnings: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|i| i.path == "/strings/speedValue" && i.severity == crate::Severity::Warning)
        .collect();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].message.contains("{n}"));
}

#[test]
fn m104_s7_arabic_and_japanese_text_validate_without_script_warning() {
    let mut course = Course::from_json(HELLO).unwrap();
    let slide = &mut course.scenes[0].slides[0];
    slide.title = "مرحبا بالعالم こんにちは".to_owned();
    let issues = course.validate();
    assert!(
        !issues.iter().any(|issue| {
            issue.message.contains("complex shaping") || issue.message.contains("no glyphs for")
        }),
        "plain validation must not warn about scripts: {issues:?}"
    );
}

#[test]
fn a_question_only_submitted_by_the_submit_event_warns_about_no_control() {
    use crate::Event;

    let mut course = Course::from_json(HELLO).unwrap();
    let slide = course
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
        .find(|slide| slide.question.is_some())
        .expect("a question slide");
    for trigger in &mut slide.triggers {
        if trigger.action == crate::Action::SubmitQuestion {
            trigger.when = Event::Submit;
        }
    }
    assert!(course.validate().iter().any(|issue| {
        issue.severity == Severity::Warning
            && issue
                .message
                .contains("no control on this slide submits the question")
    }));
    assert!(course.is_playable());
}

#[test]
fn a_course_with_questions_but_no_results_trigger_warns() {
    let mut course = Course::from_json(HELLO).unwrap();
    for scene in &mut course.scenes {
        for slide in &mut scene.slides {
            slide
                .triggers
                .retain(|trigger| trigger.action != crate::Action::SubmitResults);
            for layer in &mut slide.layers {
                layer
                    .triggers
                    .retain(|trigger| trigger.action != crate::Action::SubmitResults);
            }
        }
    }
    assert!(course.validate().iter().any(|issue| {
        issue.severity == Severity::Warning
            && issue
                .message
                .contains("this course never reports a result to the LMS")
    }));
}

#[test]
fn complete_course_counts_as_reporting_a_result() {
    let mut course = Course::from_json(HELLO).unwrap();
    for scene in &mut course.scenes {
        for slide in &mut scene.slides {
            slide
                .triggers
                .retain(|trigger| trigger.action != crate::Action::SubmitResults);
            for layer in &mut slide.layers {
                layer
                    .triggers
                    .retain(|trigger| trigger.action != crate::Action::SubmitResults);
            }
        }
    }
    let first = course
        .scenes
        .first_mut()
        .and_then(|scene| scene.slides.first_mut())
        .expect("first slide");
    first.triggers.push(Trigger {
        action: crate::Action::CompleteCourse {
            status: crate::CompletionStatus::Completed,
        },
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    assert!(course.reports_result());
    assert!(!course.validate().iter().any(|issue| {
        issue
            .message
            .contains("this course never reports a result to the LMS")
    }));
}

#[test]
fn survey_question_kinds_round_trip_and_validate() {
    // Round-trip each new kind through JSON.
    for kind in ["likert", "short_answer", "essay"] {
        let choices = if kind == "likert" {
            serde_json::json!([{ "id": "1", "text": "A" }, { "id": "2", "text": "B" }])
        } else {
            serde_json::json!([])
        };
        let raw = serde_json::json!({
            "kind": kind,
            "prompt": "Survey?",
            "choices": choices,
            "points": 10
        });
        let q: crate::Question = serde_json::from_value(raw).unwrap();
        assert!(q.is_survey(), "{kind} should be survey");
        assert_eq!(q.max_points(), 0, "{kind} max_points");
        let again: crate::Question =
            serde_json::from_str(&serde_json::to_string(&q).unwrap()).unwrap();
        assert_eq!(q, again, "{kind} round trip");
        assert!(
            serde_json::to_string(&q).unwrap().contains(kind),
            "{kind} serialized"
        );
    }

    // is_survey is false for FillIn.
    let fi: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "fill_in",
        "prompt": "x",
        "choices": [],
        "accepted": ["a"]
    }))
    .unwrap();
    assert!(!fi.is_survey());

    // max_points is 0 even with points: 10.
    let q: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "likert",
        "prompt": "x",
        "choices": [{ "id": "1", "text": "A" }, { "id": "2", "text": "B" }],
        "points": 10
    }))
    .unwrap();
    assert_eq!(q.max_points(), 0);

    // Validation rejections for Likert.
    let e = set_quiz(serde_json::json!({
        "kind": "likert",
        "prompt": "x",
        "choices": [{ "id": "1", "text": "A" }]
    }));
    assert!(e.iter().any(|m| m.contains("2 to 11 choices")), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "likert",
        "prompt": "x",
        "choices": [
            { "id": "1", "text": "A", "correct": true },
            { "id": "2", "text": "B" }
        ]
    }));
    assert!(
        e.iter().any(|m| m.contains("must not be marked correct")),
        "{e:?}"
    );

    // Validation rejections for ShortAnswer and Essay: choices not allowed.
    let e = set_quiz(serde_json::json!({
        "kind": "short_answer",
        "prompt": "x",
        "choices": [{ "id": "a", "text": "A" }]
    }));
    assert!(
        e.iter().any(|m| m.contains("must not have choices")),
        "{e:?}"
    );

    let e = set_quiz(serde_json::json!({
        "kind": "essay",
        "prompt": "x",
        "choices": [{ "id": "a", "text": "A" }]
    }));
    assert!(
        e.iter().any(|m| m.contains("must not have choices")),
        "{e:?}"
    );

    // Valid cases.
    let e = set_quiz(serde_json::json!({
        "kind": "likert",
        "prompt": "x",
        "choices": [{ "id": "1", "text": "A" }, { "id": "2", "text": "B" }]
    }));
    assert!(e.is_empty(), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "short_answer",
        "prompt": "x",
        "choices": []
    }));
    assert!(e.is_empty(), "{e:?}");

    let e = set_quiz(serde_json::json!({
        "kind": "essay",
        "prompt": "x",
        "choices": []
    }));
    assert!(e.is_empty(), "{e:?}");
}

// ---------------------------------------------------------------- masters

fn with_master<'a>(course: &'a mut Course, id: &str) -> &'a mut crate::Slide {
    let mut master = course.scenes[0].slides[0].clone();
    master.id = id.to_owned();
    master.title = format!("Master {id}");
    master.triggers.clear();
    master.layers.clear();
    master.question = None;
    master.objects.clear();
    master.background = None;
    master.master = None;
    course.masters.push(master);
    course.masters.last_mut().expect("master just pushed")
}

#[test]
fn masters_are_not_in_play_order_but_slide_finds_them() {
    let mut c = Course::from_json(HELLO).unwrap();
    let play_slides = c.slides().count();
    with_master(&mut c, "m1");
    assert_eq!(c.slides().count(), play_slides);
    assert_eq!(c.slide_index("m1"), None);
    assert!(c.play_slide("m1").is_none());
    assert!(c.slide("m1").is_some());
    assert!(c.slide_mut("m1").is_some());
    assert!(c.template("m1").is_none());
}

#[test]
fn background_is_slide_then_master_then_theme() {
    let mut c = Course::from_json(HELLO).unwrap();
    with_master(&mut c, "m1").background = Some(crate::Color("#112233".into()));
    c.scenes[0].slides[0].master = Some("m1".into());
    let slide = c.scenes[0].slides[0].clone();
    assert_eq!(c.slide_background(&slide).0, "#112233");
    c.scenes[0].slides[0].background = Some(crate::Color("#445566".into()));
    let slide = c.scenes[0].slides[0].clone();
    assert_eq!(c.slide_background(&slide).0, "#445566");
    c.scenes[0].slides[0].background = None;
    c.scenes[0].slides[0].master = None;
    let slide = c.scenes[0].slides[0].clone();
    assert_eq!(c.slide_background(&slide).0, c.theme.background.0);
}

#[test]
fn a_jump_to_a_master_is_a_validation_error() {
    let mut c = Course::from_json(HELLO).unwrap();
    with_master(&mut c, "m1");
    let slide = &mut c.scenes[0].slides[0];
    slide.triggers.push(Trigger {
        action: crate::Action::JumpToSlide {
            target: crate::SlideTarget::Id("m1".into()),
        },
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    let errors = errors(&c);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("slide \"m1\" does not exist")),
        "{errors:?}"
    );
}

fn master_button(id: &str) -> crate::Object {
    let mut o = Course::from_json(HELLO).unwrap().scenes[0].slides[0].objects[1].clone();
    o.id = id.to_owned();
    o.timing = crate::Timing::default();
    o
}

fn click_trigger(object: &str, action: crate::Action) -> Trigger {
    Trigger {
        action,
        when: Event::Click {
            object: object.into(),
        },
        condition: None,
        disabled: false,
    }
}

fn interactive_group(id: &str) -> crate::Group {
    serde_json::from_value(serde_json::json!({ "id": id, "interactive": true })).unwrap()
}

#[test]
fn master_with_triggers_states_media_and_interactive_group_is_valid() {
    let mut c = Course::from_json(HELLO).unwrap();
    let m = with_master(&mut c, "m1");
    let mut audio = master_button("m-audio");
    audio.kind = crate::ObjectKind::Audio {
        src: "a.mp3".into(),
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
    };
    let mut stateful = master_button("m-state");
    stateful.states = vec![crate::StateDef {
        name: "done".into(),
        ..Default::default()
    }];
    let mut member = master_button("m-member");
    member.group = Some("m-group".into());
    m.objects = vec![master_button("m-btn"), audio, stateful, member];
    m.groups = vec![interactive_group("m-group")];
    m.triggers = vec![
        click_trigger(
            "m-btn",
            crate::Action::JumpToSlide {
                target: crate::SlideTarget::Next,
            },
        ),
        click_trigger("m-group", crate::Action::PauseTimeline { timeline: None }),
    ];
    let e = errors(&c);
    assert!(e.is_empty(), "{e:?}");
    assert!(
        c.validate()
            .iter()
            .all(|i| !i.message.contains("master objects do not have states"))
    );
}

#[test]
fn master_with_layers_question_or_draw_is_still_an_error() {
    let mut c = Course::from_json(HELLO).unwrap();
    with_master(&mut c, "m1").layers.push(crate::Layer {
        id: "l1".into(),
        name: "Layer".into(),
        duration_ms: 1000,
        objects: Vec::new(),
        triggers: Vec::new(),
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
    });
    assert!(
        errors(&c)
            .iter()
            .any(|e| e.contains("must not have layers"))
    );

    let mut c = Course::from_json(HELLO).unwrap();
    with_master(&mut c, "m1").question = c.slide("s-quiz").unwrap().question.clone();
    assert!(
        errors(&c)
            .iter()
            .any(|e| e.contains("must not have a question"))
    );

    let mut c = Course::from_json(HELLO).unwrap();
    with_master(&mut c, "m1").draw = Some(crate::BankDraw {
        bank: "b".into(),
        count: 1,
        ..crate::BankDraw::default()
    });
    assert!(errors(&c).iter().any(|e| e.contains("must not have draw")));
}

#[test]
fn master_trigger_naming_unknown_object_is_an_error() {
    let mut c = Course::from_json(HELLO).unwrap();
    with_master(&mut c, "m1").triggers.push(click_trigger(
        "nope",
        crate::Action::PauseTimeline { timeline: None },
    ));
    let e = errors(&c);
    assert!(
        e.iter().any(|e| e.starts_with("/masters/0/triggers/0")
            && e.contains("object \"nope\" is not on slide \"m1\"")),
        "{e:?}"
    );
}

#[test]
fn master_id_clash_with_using_slide_is_valid_and_resolution_renames() {
    // object id clash, scene slide
    let mut c = Course::from_json(HELLO).unwrap();
    with_master(&mut c, "m1").objects = vec![master_button("x")];
    c.scenes[0].slides[0].master = Some("m1".into());
    c.scenes[0].slides[0].objects.push(master_button("x"));
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
    let r = c.for_play();
    assert!(
        r.scenes[0].slides[0].object("x_m").is_some(),
        "renamed copy"
    );
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));

    // group id clashing with a slide object id
    let mut c = Course::from_json(HELLO).unwrap();
    let m = with_master(&mut c, "m1");
    let mut member = master_button("m-member");
    member.group = Some("title".into());
    m.objects = vec![member];
    m.groups = vec![interactive_group("title")];
    c.scenes[0].slides[0].master = Some("m1".into());
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
    let r = c.for_play();
    let s = &r.scenes[0].slides[0];
    assert!(s.groups.iter().any(|g| g.id == "title_m"));
    assert_eq!(
        s.object("m-member").map(|(o, _)| o.group.clone()),
        Some(Some("title_m".to_owned()))
    );
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));

    // object id clashing with a slide layer id
    let mut c = Course::from_json(HELLO).unwrap();
    with_master(&mut c, "m1").objects = vec![master_button("about")];
    c.scenes[0].slides[0].master = Some("m1".into());
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
    let r = c.for_play();
    assert!(r.scenes[0].slides[0].object("about_m").is_some());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));

    // bank slide using the master; `x_m` is taken too, so the copy is `x_m2`
    let mut c = Course::from_json(HELLO).unwrap();
    with_master(&mut c, "m1").objects = vec![master_button("x")];
    let mut bank_slide = c.slide("s-quiz").unwrap().clone();
    bank_slide.id = "bq1".into();
    bank_slide.uid = "bq1-uid".into();
    bank_slide.master = Some("m1".into());
    bank_slide.objects.push(master_button("x"));
    bank_slide.objects.push(master_button("x_m"));
    c.banks.push(crate::QuestionBank {
        id: "bank".into(),
        title: "Bank".into(),
        slides: vec![bank_slide],
    });
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
    let r = c.for_play();
    assert!(r.banks[0].slides[0].object("x_m2").is_some());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
}

#[test]
fn old_course_with_clashing_master_button_resolves_trigger_to_renamed_copy() {
    // An older saved course: `button1` on the master (with a master click trigger) and
    // on the slide using it.
    let mut c = Course::from_json(HELLO).unwrap();
    let m = with_master(&mut c, "m1");
    let mut state_btn = master_button("button1");
    state_btn.states = vec![serde_json::from_value(serde_json::json!({"name": "on"})).unwrap()];
    m.objects = vec![state_btn];
    m.triggers = vec![click_trigger(
        "button1",
        crate::Action::ChangeState {
            object: "button1".into(),
            state: "on".into(),
        },
    )];
    m.triggers[0].condition = Some(crate::Condition::ObjectState {
        object: "button1".into(),
        state: "on".into(),
        is: false,
    });
    c.scenes[0].slides[0].master = Some("m1".into());
    c.scenes[0].slides[0].objects.push(master_button("button1"));
    c.scenes[0].slides[1].master = Some("m1".into());
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
    let r = c.for_play();
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let s0 = &r.scenes[0].slides[0];
    assert!(s0.object("button1_m").is_some());
    assert!(
        s0.object("button1").is_some(),
        "the slide's own button stays"
    );
    let t = &s0.triggers[0];
    assert_eq!(
        t.when,
        Event::Click {
            object: "button1_m".into()
        }
    );
    assert!(
        matches!(&t.action, crate::Action::ChangeState { object, .. } if object == "button1_m")
    );
    assert!(matches!(
        &t.condition,
        Some(crate::Condition::ObjectState { object, .. }) if object == "button1_m"
    ));
    // A slide without the clash keeps the master's id.
    let s1 = &r.scenes[0].slides[1];
    assert!(s1.object("button1").is_some());
    assert_eq!(
        s1.triggers[0].when,
        Event::Click {
            object: "button1".into()
        }
    );
}

#[test]
fn master_id_clash_with_slide_not_using_master_is_fine() {
    let mut c = Course::from_json(HELLO).unwrap();
    with_master(&mut c, "m1").objects = vec![master_button("x")];
    c.scenes[0].slides[0].objects.push(master_button("x"));
    let e = errors(&c);
    assert!(e.is_empty(), "{e:?}");
}

#[test]
fn resolved_course_validates() {
    let mut c = Course::from_json(HELLO).unwrap();
    let m = with_master(&mut c, "m1");
    m.objects = vec![master_button("m-btn")];
    m.triggers = vec![click_trigger(
        "m-btn",
        crate::Action::JumpToSlide {
            target: crate::SlideTarget::Next,
        },
    )];
    c.scenes[0].slides[0].master = Some("m1".into());
    c.scenes[0].slides[1].master = Some("m1".into());
    assert!(c.masters_need_play());
    let e = errors(&c);
    assert!(e.is_empty(), "{e:?}");
    let resolved = c.for_play();
    assert!(matches!(resolved, std::borrow::Cow::Owned(_)));
    assert!(
        resolved.scenes[0].slides[0].object("m-btn").is_some(),
        "button moved onto the slide"
    );
    let e = errors(&resolved);
    assert!(e.is_empty(), "{e:?}");
}

fn master_video(id: &str, cue_ms: f64) -> crate::Object {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "kind": {"type": "video", "src": "v.mp4", "cues": [{"id": "c", "at_ms": cue_ms, "name": "C"}]},
        "frame": {"x": 0, "y": 0, "w": 100, "h": 100}
    }))
    .unwrap()
}

/// A master `m1` used by `s-intro` (4000 ms) and `s-tabs` (3000 ms).
fn course_with_used_master(edit: impl FnOnce(&mut crate::Slide)) -> Course {
    let mut c = Course::from_json(HELLO).unwrap();
    let m = with_master(&mut c, "m1");
    m.objects = vec![master_button("m-btn")];
    edit(m);
    c.scenes[0].slides[0].master = Some("m1".into());
    c.scenes[0].slides[1].master = Some("m1".into());
    c
}

fn lightbox_master_course() -> Course {
    course_with_used_master(|m| {
        m.triggers = vec![click_trigger(
            "m-btn",
            crate::Action::LightboxSlide {
                slide: "s-tabs".into(),
            },
        )];
    })
}

#[test]
fn master_lightbox_of_a_using_slide_is_skipped_on_that_slide() {
    let c = lightbox_master_course();
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
    let r = c.for_play();
    let is_lightbox = |t: &Trigger| matches!(t.action, crate::Action::LightboxSlide { .. });
    assert!(
        r.scenes[0].slides[0].triggers.iter().any(is_lightbox),
        "other slides keep it"
    );
    assert!(
        !r.scenes[0].slides[1].triggers.iter().any(is_lightbox),
        "skipped on s-tabs"
    );
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
}

#[test]
fn master_timeline_reaches_cue_is_an_error() {
    let c = course_with_used_master(|m| {
        m.cue_points = vec![crate::SlideCue {
            id: "mc".into(),
            name: "Cue".into(),
            at_ms: 500,
        }];
        m.triggers = vec![Trigger {
            when: Event::TimelineReaches {
                ms: 500,
                layer: None,
                cue: Some("mc".into()),
            },
            action: crate::Action::PauseTimeline { timeline: None },
            condition: None,
            disabled: false,
        }];
    });
    let e = errors(&c);
    assert!(
        e.iter()
            .any(|e| e.starts_with("/masters/0/triggers/0/when") && e.contains("cue")),
        "{e:?}"
    );
    // A plain time stays allowed.
    let c = course_with_used_master(|m| {
        m.triggers = vec![Trigger {
            when: Event::TimelineReaches {
                ms: 500,
                layer: None,
                cue: None,
            },
            action: crate::Action::PauseTimeline { timeline: None },
            condition: None,
            disabled: false,
        }];
    });
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
}

#[test]
fn master_question_events_are_errors() {
    for when in [Event::ChoiceSelected { choice: None }, Event::Submit] {
        let c = course_with_used_master(|m| {
            m.triggers = vec![Trigger {
                when: when.clone(),
                action: crate::Action::PauseTimeline { timeline: None },
                condition: None,
                disabled: false,
            }];
        });
        let e = errors(&c);
        assert!(
            e.iter()
                .any(|e| e.starts_with("/masters/0/triggers/0/when") && e.contains("question")),
            "{when:?}: {e:?}"
        );
    }
}

#[test]
fn master_video_cue_past_a_using_slide_is_an_error_at_that_slide() {
    // Master 4000 ms; s-tabs is 3000 ms long.
    let c = course_with_used_master(|m| m.objects.push(master_video("m-vid", 3500.0)));
    let e = errors(&c);
    assert!(
        e.iter().any(|e| e.starts_with("/scenes/0/slides/1/master")
            && e.contains("m-vid")
            && e.contains("3000")),
        "{e:?}"
    );
    assert!(
        !e.iter().any(|e| e.starts_with("/scenes/0/slides/0/")),
        "{e:?}"
    );
    let c = course_with_used_master(|m| m.objects.push(master_video("m-vid", 2500.0)));
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
}

#[test]
fn valid_course_resolves_to_valid_course() {
    let timeline_cue = course_with_used_master(|m| {
        m.cue_points = vec![crate::SlideCue {
            id: "mc".into(),
            name: "Cue".into(),
            at_ms: 500,
        }];
        m.triggers = vec![Trigger {
            when: Event::TimelineReaches {
                ms: 500,
                layer: None,
                cue: Some("mc".into()),
            },
            action: crate::Action::PauseTimeline { timeline: None },
            condition: None,
            disabled: false,
        }];
    });
    let choice = course_with_used_master(|m| {
        m.triggers = vec![Trigger {
            when: Event::ChoiceSelected { choice: None },
            action: crate::Action::PauseTimeline { timeline: None },
            condition: None,
            disabled: false,
        }];
    });
    let mut on_quiz = choice.clone();
    on_quiz.scenes[0].slides[2].master = Some("m1".into());
    let long_cue = course_with_used_master(|m| m.objects.push(master_video("m-vid", 3500.0)));
    let short_cue = course_with_used_master(|m| m.objects.push(master_video("m-vid", 2500.0)));
    let mut clash = course_with_used_master(|m| {
        m.triggers = vec![click_trigger(
            "m-btn",
            crate::Action::JumpToSlide {
                target: crate::SlideTarget::Next,
            },
        )];
    });
    clash.scenes[0].slides[0]
        .objects
        .push(master_button("m-btn"));
    let cases = [
        ("lightbox", lightbox_master_course(), true),
        ("timeline cue", timeline_cue, false),
        ("choice_selected", on_quiz, false),
        ("long video cue", long_cue, false),
        ("short video cue", short_cue, true),
        ("id clash", clash, true),
    ];
    for (name, c, valid) in cases {
        let e = errors(&c);
        assert_eq!(e.is_empty(), valid, "{name}: {e:?}");
        if e.is_empty() {
            let r = c.for_play();
            assert!(matches!(r, std::borrow::Cow::Owned(_)), "{name}");
            assert!(errors(&r).is_empty(), "{name}: {:?}", errors(&r));
        }
    }
}

#[test]
fn a_slide_naming_a_missing_master_warns() {
    let mut c = Course::from_json(HELLO).unwrap();
    c.scenes[0].slides[0].master = Some("ghost".into());
    assert!(errors(&c).is_empty());
    assert!(c.validate().iter().any(|i| {
        i.severity == Severity::Warning
            && i.message.contains("ghost")
            && i.message.contains("no master")
    }));
}

#[test]
fn existing_example_round_trips_without_master_or_template_keys() {
    let c = Course::from_json(HELLO).unwrap();
    let saved = c.to_json().unwrap();
    assert!(!saved.contains("\"masters\""));
    assert!(!saved.contains("\"templates\""));
    assert!(!saved.contains("\"master\""));
    assert_eq!(Course::from_json(&saved).unwrap(), c);
}

fn shape_with_outline_and_text() -> crate::ObjectKind {
    crate::ObjectKind::Shape {
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        shape: crate::ShapeKind::Rectangle,
        fill: crate::Color("#00000000".to_owned()),
        fill_style: None,
        outline: Some(crate::Outline {
            color: crate::Color("#2F6FEB".to_owned()),
            width: 3.0,
            dash: crate::DashStyle::Dash,
            dash_pattern: None,
            join: crate::LineJoin::Miter,
            miter_limit: None,
            cap: Default::default(),
            gradient: None,
        }),
        text: Some(crate::ShapeText {
            text: "Hello".to_owned(),
            style: crate::TextStyle::default(),
            runs: vec![crate::TextRun {
                weight: None,
                text: "Hello".to_owned(),
                bold: Some(true),
                italic: None,
                underline: None,
                size: None,
                color: None,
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
            }],
            paragraphs: Vec::new(),
            autofit: crate::Autofit::None,
        }),
        adjust: Vec::new(),
    }
}

#[test]
fn shape_outline_and_text_round_trip() {
    let mut c = Course::from_json(HELLO).unwrap();
    c.scenes[0].slides[0].objects.push(crate::Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "outlined".to_owned(),
        name: "Outlined".to_owned(),
        kind: shape_with_outline_and_text(),
        frame: crate::Rect {
            x: 10.0,
            y: 10.0,
            w: 200.0,
            h: 120.0,
        },
        timing: crate::Timing::default(),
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
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
    let json = c.to_json().unwrap();
    let back = Course::from_json(&json).unwrap();
    assert_eq!(back, c);
    let kind = serde_json::to_value(shape_with_outline_and_text()).unwrap();
    assert_eq!(kind["outline"]["dash"], "dash");
    assert_eq!(kind["text"]["text"], "Hello");
}

#[test]
fn a_plain_shape_omits_the_new_fields_and_stays_byte_identical() {
    let plain = crate::ObjectKind::Shape {
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        shape: crate::ShapeKind::Ellipse,
        fill: crate::Color("#D0D7DE".to_owned()),
        fill_style: None,
        outline: None,
        text: None,
        adjust: Vec::new(),
    };
    let value = serde_json::to_value(plain).unwrap();
    assert!(value.get("outline").is_none());
    assert!(value.get("text").is_none());
    assert!(value.get("adjust").is_none());
}

#[test]
fn shape_adjust_round_trips_and_clamps_per_kind() {
    let mut kind = crate::ObjectKind::Shape {
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        shape: crate::ShapeKind::RoundedRectangle,
        fill: crate::Color("#D0D7DE".to_owned()),
        fill_style: None,
        outline: None,
        text: None,
        adjust: vec![0.2],
    };
    let value = serde_json::to_value(&kind).unwrap();
    assert_eq!(value["adjust"].as_array().map(Vec::len), Some(1));
    let back: crate::ObjectKind = serde_json::from_value(value).unwrap();
    assert_eq!(back, kind);

    if let crate::ObjectKind::Shape { adjust, .. } = &mut kind {
        *adjust = crate::clamp_adjust(crate::ShapeKind::RoundedRectangle, &[f32::NAN, 9.0]);
    }
    let crate::ObjectKind::Shape { adjust, .. } = &kind else {
        panic!("shape");
    };
    assert_eq!(adjust, &vec![0.1]);
}

#[test]
fn invalid_outline_and_shape_text_are_rejected() {
    let mut c = Course::from_json(HELLO).unwrap();
    let mut kind = shape_with_outline_and_text();
    if let crate::ObjectKind::Shape { outline, .. } = &mut kind
        && let Some(outline) = outline
    {
        outline.width = 51.0;
    }
    c.scenes[0].slides[0].objects.push(crate::Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "bad-outline".to_owned(),
        name: String::new(),
        kind,
        frame: crate::Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        timing: crate::Timing::default(),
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
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    assert!(errors(&c).iter().any(|e| e.contains("outline width")));

    c.scenes[0].slides[0].objects.last_mut().unwrap().kind = crate::ObjectKind::Shape {
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        shape: crate::ShapeKind::LineHorizontal,
        fill: crate::Color("#00000000".to_owned()),
        fill_style: None,
        outline: None,
        text: Some(crate::ShapeText {
            text: "nope".to_owned(),
            style: crate::TextStyle::default(),
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: crate::Autofit::None,
        }),
        adjust: Vec::new(),
    };
    assert!(
        errors(&c)
            .iter()
            .any(|e| e.contains("line shapes cannot carry text"))
    );
}

fn default_path() -> crate::Path {
    crate::Path {
        points: vec![
            crate::PathPoint { x: 0.0, y: 0.0 },
            crate::PathPoint { x: 1.0, y: 1.0 },
        ],
        style: crate::PathStyle::Straight,
        closed: false,
        subpaths: Vec::new(),
        fill: None,
        fill_style: None,
        outline: crate::Outline {
            color: crate::Color("#1F1F1F".into()),
            width: 2.0,
            dash: crate::DashStyle::Solid,
            dash_pattern: None,
            join: crate::LineJoin::Miter,
            miter_limit: None,
            cap: Default::default(),
            gradient: None,
        },
        start_end: crate::LineEnd::None,
        end_end: crate::LineEnd::None,
        connector: None,
        start_glue: None,
        end_glue: None,
        text: None,
    }
}

#[test]
fn path_frame_and_points_round_trip_including_flat_lines() {
    let points = vec![
        crate::Point { x: 10.0, y: 20.0 },
        crate::Point { x: 210.0, y: 120.0 },
    ];
    let (frame, fractions) = crate::path_frame_and_points(&points).unwrap();
    assert_eq!(
        frame,
        crate::Rect {
            x: 10.0,
            y: 20.0,
            w: 200.0,
            h: 100.0
        }
    );
    assert_eq!(fractions.first().map(|p| (p.x, p.y)), Some((0.0, 0.0)));
    assert_eq!(fractions.last().map(|p| (p.x, p.y)), Some((1.0, 1.0)));

    let horizontal = vec![
        crate::Point { x: 10.0, y: 20.0 },
        crate::Point { x: 210.0, y: 20.0 },
    ];
    let (frame, fractions) = crate::path_frame_and_points(&horizontal).unwrap();
    assert!(frame.h >= 1.0);
    for point in &fractions {
        let slide_y = frame.y + point.y * frame.h;
        assert!((slide_y - 20.0).abs() < 0.001);
    }

    let vertical = vec![
        crate::Point { x: 30.0, y: 40.0 },
        crate::Point { x: 30.0, y: 240.0 },
    ];
    let (frame, fractions) = crate::path_frame_and_points(&vertical).unwrap();
    assert!(frame.w >= 1.0);
    for point in &fractions {
        let slide_x = frame.x + point.x * frame.w;
        assert!((slide_x - 30.0).abs() < 0.001);
    }
}

#[test]
fn path_validation_refuses_hostile_points_and_shapes() {
    let mut path = default_path();
    path.points = vec![crate::PathPoint { x: 0.0, y: 0.0 }];
    let e = errors(&course_with_media(crate::ObjectKind::Path {
        path: path.clone(),
    }));
    assert!(e.iter().any(|m| m.contains("at least")), "{e:?}");

    path.points = (0..=crate::PATH_MAX_POINTS)
        .map(|i| crate::PathPoint {
            #[allow(clippy::cast_precision_loss)]
            x: i as f32 / crate::PATH_MAX_POINTS as f32,
            y: 0.5,
        })
        .collect();
    let e = errors(&course_with_media(crate::ObjectKind::Path {
        path: path.clone(),
    }));
    assert!(e.iter().any(|m| m.contains("at most")), "{e:?}");

    path = default_path();
    path.points[0].x = 1.5;
    let e = errors(&course_with_media(crate::ObjectKind::Path {
        path: path.clone(),
    }));
    assert!(e.iter().any(|m| m.contains("fractions")), "{e:?}");

    path = default_path();
    path.fill = Some(crate::Color("#2F6FEB".into()));
    let e = errors(&course_with_media(crate::ObjectKind::Path {
        path: path.clone(),
    }));
    assert!(e.iter().any(|m| m.contains("only have a fill")), "{e:?}");

    path = default_path();
    path.connector = Some(crate::ConnectorStyle::Elbow);
    path.points.push(crate::PathPoint { x: 0.5, y: 0.5 });
    let e = errors(&course_with_media(crate::ObjectKind::Path { path }));
    assert!(e.is_empty(), "a routed connector keeps its polyline: {e:?}");
}

#[test]
fn path_defaults_are_omitted_and_closed_fill_round_trips() {
    let mut path = default_path();
    path.closed = true;
    path.fill = Some(crate::Color("#2F6FEB".into()));
    path.end_end = crate::LineEnd::Arrow;
    let course = course_with_media(crate::ObjectKind::Path { path });
    assert_eq!(errors(&course), Vec::<String>::new());
    let saved = course.to_json().unwrap();
    assert!(saved.contains("\"closed\": true"));
    assert!(saved.contains("\"fill\""));
    assert!(saved.contains("\"end_end\": \"arrow\""));
    assert!(!saved.contains("\"start_end\""));
    assert!(!saved.contains("\"connector\""));
    assert_eq!(Course::from_json(&saved).unwrap(), course);
}

#[test]
fn rotation_defaults_are_omitted_and_normalised() {
    let course = course_with_media(crate::ObjectKind::Path {
        path: default_path(),
    });
    let saved = course.to_json().unwrap();
    assert!(!saved.contains("\"rotation\""));
    assert!(!saved.contains("\"flip_h\""));
    assert!(!saved.contains("\"flip_v\""));

    let mut value: serde_json::Value = serde_json::from_str(&saved).unwrap();
    let object = &mut value["scenes"][0]["slides"][0]["objects"][0];
    object["rotation"] = serde_json::json!(-30);
    object["flip_h"] = serde_json::json!(true);
    let loaded = Course::from_json(&serde_json::to_string(&value).unwrap()).unwrap();
    let object = &loaded.scenes[0].slides[0].objects[0];
    assert!(
        (object.rotation - 330.0).abs() < 0.001,
        "{:?}",
        object.rotation
    );
    assert!(object.flip_h);
    assert!(!object.flip_v);

    assert!((crate::normalize_rotation(370.0) - 10.0).abs() < 0.001);
    assert!((crate::normalize_rotation(-90.0) - 270.0).abs() < 0.001);
    assert_eq!(crate::normalize_rotation(f32::NAN), 0.0);
    assert_eq!(crate::normalize_rotation(f32::INFINITY), 0.0);
    assert_eq!(crate::normalize_rotation(360.0), 0.0);
}

#[test]
fn connector_glue_is_optional_and_sites_wrap() {
    let mut path = default_path();
    path.connector = Some(crate::ConnectorStyle::Straight);
    path.start_glue = Some(crate::Glue {
        object: "shape1".into(),
        site: 7,
    });
    path.end_glue = Some(crate::Glue {
        object: "shape2".into(),
        site: 2,
    });
    let course = course_with_media(crate::ObjectKind::Path { path });
    assert_eq!(errors(&course), Vec::<String>::new());
    let saved = course.to_json().unwrap();
    assert!(saved.contains("\"start_glue\""));
    assert!(saved.contains("\"end_glue\""));
    let loaded = Course::from_json(&saved).unwrap();
    assert_eq!(loaded, course);
    let path = loaded.scenes[0].slides[0]
        .objects
        .iter()
        .find_map(|object| match &object.kind {
            crate::ObjectKind::Path { path } => Some(path),
            _ => None,
        })
        .expect("expected a path");
    assert_eq!(path.start_glue.as_ref().map(crate::Glue::site), Some(3));

    let mut free = default_path();
    free.connector = Some(crate::ConnectorStyle::Straight);
    let saved = course_with_media(crate::ObjectKind::Path { path: free })
        .to_json()
        .unwrap();
    assert!(!saved.contains("start_glue"));
    assert!(!saved.contains("end_glue"));
}

#[test]
fn opacity_and_effects_round_trip_and_old_files_omit_them() {
    let old = Course::from_json(HELLO).unwrap();
    let saved = old.to_json().unwrap();
    assert!(!saved.contains("\"opacity\""));
    assert!(!saved.contains("\"shadow\""));
    assert!(!saved.contains("\"glow\""));
    assert!(!saved.contains("\"fill_style\""));
    assert_eq!(Course::from_json(&saved).unwrap(), old);

    let mut course = course_with_media(crate::ObjectKind::Shape {
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        shape: crate::ShapeKind::Ellipse,
        fill: crate::Color("#112233".into()),
        fill_style: Some(crate::FillStyle::Linear {
            angle: 30.0,
            stops: vec![
                crate::GradientStop {
                    color: crate::Color("#FF0000".into()),
                    position: 0.0,
                },
                crate::GradientStop {
                    color: crate::Color("#0000FF".into()),
                    position: 1.0,
                },
            ],
        }),
        outline: None,
        text: None,
        adjust: Vec::new(),
    });
    if let Some(object) = course.scenes[0].slides[0].objects.last_mut() {
        object.opacity = 0.5;
        object.shadow = Some(crate::Shadow {
            color: crate::Color("#00000080".into()),
            offset_x: 8.0,
            offset_y: 6.0,
            blur: 12.0,
            inner: false,
            more: Vec::new(),
        });
        object.glow = Some(crate::Glow {
            color: crate::Color("#2F6FEBCC".into()),
            size: 10.0,
        });
    }
    let saved = course.to_json().unwrap();
    assert!(saved.contains("\"opacity\""));
    assert!(saved.contains("\"shadow\""));
    assert!(saved.contains("\"glow\""));
    assert!(saved.contains("\"fill_style\""));
    let loaded = Course::from_json(&saved).unwrap();
    assert_eq!(loaded, course);
}

#[test]
fn opacity_effects_and_gradient_stops_are_repaired_on_load() {
    let mut course = course_with_media(crate::ObjectKind::Shape {
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        shape: crate::ShapeKind::Rectangle,
        fill: crate::Color("#000000".into()),
        fill_style: Some(crate::FillStyle::Linear {
            angle: -30.0,
            stops: vec![
                crate::GradientStop {
                    color: crate::Color("#FFFFFF".into()),
                    position: 2.0,
                },
                crate::GradientStop {
                    color: crate::Color("#000000".into()),
                    position: -1.0,
                },
                crate::GradientStop {
                    color: crate::Color("#FF0000".into()),
                    position: 0.5,
                },
            ],
        }),
        outline: None,
        text: None,
        adjust: Vec::new(),
    });
    if let Some(object) = course.scenes[0].slides[0].objects.last_mut() {
        object.opacity = 4.0;
        object.shadow = Some(crate::Shadow {
            color: crate::Color("#000000".into()),
            offset_x: 999.0,
            offset_y: -999.0,
            blur: 500.0,
            inner: false,
            more: Vec::new(),
        });
        object.glow = Some(crate::Glow {
            color: crate::Color("#FFFFFF".into()),
            size: 500.0,
        });
    }

    let reparsed = Course::from_json(&course.to_json().unwrap()).unwrap();
    let object = reparsed.scenes[0].slides[0]
        .objects
        .last()
        .expect("shape object");
    assert!((object.opacity - 1.0).abs() < f32::EPSILON);
    let shadow = object.shadow.as_ref().expect("shadow");
    assert!((shadow.offset_x - 200.0).abs() < f32::EPSILON);
    assert!((shadow.offset_y + 200.0).abs() < f32::EPSILON);
    assert!((shadow.blur - 100.0).abs() < f32::EPSILON);
    let glow = object.glow.as_ref().expect("glow");
    assert!((glow.size - 100.0).abs() < f32::EPSILON);
    let crate::ObjectKind::Shape {
        fill_style: Some(crate::FillStyle::Linear { angle, stops }),
        ..
    } = &object.kind
    else {
        panic!("expected a linear fill");
    };
    assert!((*angle - 330.0).abs() < f32::EPSILON);
    let positions: Vec<f32> = stops.iter().map(|stop| stop.position).collect();
    assert_eq!(positions, vec![0.0, 0.5, 1.0]);
}

#[test]
fn paragraph_and_link_serde_defaults_and_omission() {
    let paragraph: crate::Paragraph =
        serde_json::from_str(r#"{"list":"bullet","level":2}"#).expect("paragraph");
    assert_eq!(paragraph.list, crate::ListKind::Bullet);
    assert_eq!(paragraph.level, 2);
    assert_eq!(paragraph.line_spacing, 1.0);
    assert_eq!(paragraph.space_before, 0.0);
    assert_eq!(paragraph.space_after, 0.0);
    assert_eq!(
        serde_json::to_string(&crate::Paragraph::default()).expect("json"),
        "{}"
    );

    let plain = crate::TextRun {
        weight: None,
        text: "plain".into(),
        bold: None,
        italic: None,
        underline: None,
        size: None,
        color: None,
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
    };
    assert!(
        !serde_json::to_string(&plain)
            .expect("json")
            .contains("link")
    );

    let linked: crate::TextRun =
        serde_json::from_str(r#"{"text":"go","link":{"type":"url","url":"https://example.com"}}"#)
            .expect("linked run");
    assert_eq!(
        linked.link,
        Some(crate::Link::Url {
            url: "https://example.com".into()
        })
    );

    let kind = crate::ObjectKind::Text {
        fill: None,
        text: "Line".into(),
        style: crate::TextStyle::default(),
        runs: Vec::new(),
        paragraphs: Vec::new(),
        autofit: crate::Autofit::None,
        text_style: None,
        outline: None,
        point_text: false,
    };
    let json = serde_json::to_value(&kind).expect("kind json");
    assert!(json.get("paragraphs").is_none());
    assert!(json.get("autofit").is_none());

    let with_paragraphs = crate::ObjectKind::Text {
        fill: None,
        text: "Line".into(),
        style: crate::TextStyle::default(),
        runs: Vec::new(),
        paragraphs: vec![crate::Paragraph {
            list: crate::ListKind::Number,
            ..crate::Paragraph::default()
        }],
        autofit: crate::Autofit::Shrink,
        text_style: None,
        outline: None,
        point_text: false,
    };
    let json = serde_json::to_value(&with_paragraphs).expect("kind json");
    assert_eq!(json["paragraphs"][0]["list"], "number");
    assert_eq!(json["autofit"], "shrink");
}

#[test]
fn editing_newlines_keeps_paragraph_styles_aligned() {
    use crate::text::align_paragraphs;

    let styles = vec![
        crate::Paragraph {
            list: crate::ListKind::Bullet,
            ..crate::Paragraph::default()
        },
        crate::Paragraph {
            list: crate::ListKind::Number,
            level: 1,
            ..crate::Paragraph::default()
        },
    ];

    // Split the first paragraph: both halves keep its style.
    let split = align_paragraphs("onetwo\nthree", &styles, "one\ntwo\nthree");
    assert_eq!(split.len(), 3);
    assert_eq!(split[0].list, crate::ListKind::Bullet);
    assert_eq!(split[1].list, crate::ListKind::Bullet);
    assert_eq!(split[2].list, crate::ListKind::Number);

    // Split at a paragraph boundary: the new line copies the paragraph it
    // starts from.
    let boundary = align_paragraphs("one\ntwo", &styles, "one\nnew\ntwo");
    assert_eq!(boundary.len(), 3);
    assert_eq!(boundary[0].list, crate::ListKind::Bullet);
    assert_eq!(boundary[1].list, crate::ListKind::Number);
    assert_eq!(boundary[2].list, crate::ListKind::Number);

    // Joining keeps the first paragraph's style.
    let joined = align_paragraphs("one\ntwo", &styles, "onetwo");
    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].list, crate::ListKind::Bullet);
}

#[test]
fn fonts_are_omitted_when_empty_and_round_trip() {
    let course = Course::from_json(HELLO).unwrap();
    let json = course.to_json().unwrap();
    assert!(!json.contains("\"fonts\""), "empty fonts must be omitted");

    let mut with_font = course;
    with_font.fonts.push(crate::FontFace {
        weight: None,
        family: "Lato".into(),
        style: crate::FontStyle::BoldItalic,
        src: "fonts/lato-bold-italic.ttf".into(),
        fallback: false,
    });
    let json = with_font.to_json().unwrap();
    assert!(json.contains("\"bold_italic\""));
    let parsed = Course::from_json(&json).unwrap();
    assert_eq!(parsed.fonts, with_font.fonts);
}

#[test]
fn font_validation_rejects_duplicates_too_many_and_bad_names() {
    let mut course = Course::from_json(HELLO).unwrap();
    course.fonts.push(crate::FontFace {
        weight: None,
        family: "Lato".into(),
        style: crate::FontStyle::Regular,
        src: "fonts/lato.ttf".into(),
        fallback: false,
    });
    course.fonts.push(crate::FontFace {
        weight: None,
        family: "lato".into(),
        style: crate::FontStyle::Regular,
        src: "fonts/lato-2.ttf".into(),
        fallback: false,
    });
    let issues = course.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.severity == crate::Severity::Error && i.message.contains("duplicate font")),
        "{issues:#?}"
    );

    let mut course = Course::from_json(HELLO).unwrap();
    for i in 0..=crate::MAX_FONT_FACES {
        course.fonts.push(crate::FontFace {
            weight: None,
            family: format!("Family{i}"),
            style: crate::FontStyle::Regular,
            src: format!("fonts/font{i}.ttf"),
            fallback: false,
        });
    }
    let issues = course.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.severity == crate::Severity::Error && i.message.contains("at most")),
        "{issues:#?}"
    );

    let mut course = Course::from_json(HELLO).unwrap();
    course.fonts.push(crate::FontFace {
        weight: None,
        family: "Bad\u{7}Name".into(),
        style: crate::FontStyle::Regular,
        src: "fonts/not-a-font.png".into(),
        fallback: false,
    });
    let issues = course.validate();
    assert!(issues.iter().any(|i| i.message.contains("control")));
    assert!(issues.iter().any(|i| i.message.contains(".ttf or .otf")));
}

#[test]
fn unknown_font_names_warn_and_known_course_families_do_not() {
    let mut course = Course::from_json(HELLO).unwrap();
    course.theme.font = "Lato".into();
    let issues = course.validate();
    assert!(
        issues.iter().any(|i| i.severity == crate::Severity::Warning
            && i.path == "/theme/font"
            && i.message.contains("Inter is used instead")),
        "{issues:#?}"
    );

    course.fonts.push(crate::FontFace {
        weight: None,
        family: "Lato".into(),
        style: crate::FontStyle::Regular,
        src: "fonts/lato.ttf".into(),
        fallback: false,
    });
    let issues = course.validate();
    assert!(
        !issues
            .iter()
            .any(|i| i.path == "/theme/font" && i.message.contains("Inter is used instead")),
        "{issues:#?}"
    );
}

#[test]
fn links_are_validated_by_scheme_and_slide() {
    let mut course = Course::from_json(HELLO).unwrap();
    let make_text = |link: crate::Link| crate::ObjectKind::Text {
        fill: None,
        text: "Go".into(),
        style: crate::TextStyle::default(),
        runs: vec![crate::TextRun {
            weight: None,
            text: "Go".into(),
            bold: None,
            italic: None,
            underline: None,
            size: None,
            color: None,
            link: Some(link),
            font: None,
            strikethrough: None,
            baseline: None,
            letter_spacing: None,
            highlight: None,
            shadow: None,
            caps: None,
            underline_style: None,
            underline_color: None,
        }],
        paragraphs: Vec::new(),
        autofit: crate::Autofit::None,
        text_style: None,
        outline: None,
        point_text: false,
    };
    course.scenes[0].slides[0].objects[0].kind = make_text(crate::Link::Url {
        url: "javascript:alert(1)".into(),
    });
    let issues = course.validate();
    assert!(
        issues.iter().any(|issue| issue.message.contains("http://")),
        "{issues:#?}"
    );

    course.scenes[0].slides[0].objects[0].kind = make_text(crate::Link::Slide {
        slide: "missing".into(),
    });
    let issues = course.validate();
    assert!(
        issues
            .iter()
            .any(|issue| issue.message.contains("does not exist")),
        "{issues:#?}"
    );

    course.scenes[0].slides[0].objects[0].kind = make_text(crate::Link::Slide {
        slide: "s-tabs".into(),
    });
    assert!(course.is_playable());
}

fn table_cell(text: &str) -> crate::TableCell {
    crate::TableCell {
        text: text.into(),
        ..crate::TableCell::default()
    }
}

fn table_kind(columns: Vec<f32>, rows: Vec<crate::TableRow>) -> crate::ObjectKind {
    crate::ObjectKind::Table {
        columns,
        rows,
        borders: crate::TableBorders::default(),
        header_row: false,
        plain_header: false,
        total_row: false,
        first_column: false,
        last_column: false,
        banded_rows: false,
        banded_columns: false,
        style: None,
    }
}

#[test]
fn table_fractions_are_repaired_on_load() {
    let object: crate::Object = serde_json::from_value(serde_json::json!({
        "id": "table1",
        "kind": {
            "type": "table",
            "columns": [2.0, 2.0],
            "rows": [
                {
                    "height": 3.0,
                    "cells": [
                        { "text": "A" },
                        { "text": "B" }
                    ]
                },
                {
                    "height": 1.0,
                    "cells": [
                        { "text": "C" },
                        { "text": "D" }
                    ]
                }
            ]
        },
        "frame": { "x": 0, "y": 0, "w": 400, "h": 200 }
    }))
    .expect("table object");
    let crate::ObjectKind::Table { columns, rows, .. } = &object.kind else {
        panic!("expected a table");
    };
    assert!((columns.iter().sum::<f32>() - 1.0).abs() < 1e-5);
    assert!((columns[0] - 0.5).abs() < 1e-5);
    assert!((rows.iter().map(|row| row.height).sum::<f32>() - 1.0).abs() < 1e-5);
    assert!((rows[0].height - 0.75).abs() < 1e-5);
    assert!((rows[1].height - 0.25).abs() < 1e-5);
}

#[test]
fn table_fraction_repair_handles_non_finite_values() {
    let mut values = vec![f32::NAN, f32::INFINITY, 2.0];
    crate::normalize_table_fractions(&mut values);
    assert!(values.iter().all(|value| value.is_finite()));
    assert!((values.iter().sum::<f32>() - 1.0).abs() < 1e-5);
}

#[test]
fn table_validation_rejects_spans_past_the_grid() {
    let mut course = Course::from_json(HELLO).unwrap();
    let mut cell = table_cell("wide");
    cell.col_span = 3;
    course.scenes[0].slides[0].objects[0].kind = table_kind(
        vec![0.5, 0.5],
        vec![crate::TableRow {
            height: 1.0,
            cells: vec![cell, table_cell("")],
        }],
    );
    let issues = course.validate();
    assert!(
        issues
            .iter()
            .any(|issue| issue.message.contains("column span runs past")),
        "{issues:#?}"
    );
}

#[test]
fn table_validation_accepts_a_merged_header_table() {
    let mut course = Course::from_json(HELLO).unwrap();
    let mut header = table_cell("Merged");
    header.col_span = 2;
    course.scenes[0].slides[0].objects[0].kind = crate::ObjectKind::Table {
        columns: vec![0.4, 0.6],
        rows: vec![
            crate::TableRow {
                height: 0.4,
                cells: vec![header, table_cell("")],
            },
            crate::TableRow {
                height: 0.6,
                cells: vec![table_cell("A"), table_cell("B")],
            },
        ],
        borders: crate::TableBorders::default(),
        header_row: true,
        plain_header: false,
        total_row: false,
        first_column: false,
        last_column: false,
        banded_rows: false,
        banded_columns: false,
        style: None,
    };
    assert!(course.is_playable(), "{:#?}", course.validate());
}

#[test]
fn run_javascript_action_uses_its_spec_name_in_json() {
    let action: crate::Action =
        serde_json::from_str(r#"{"action":"run_javascript","code":"1"}"#).unwrap();
    assert!(matches!(action, crate::Action::RunJavaScript { .. }));
    let json = serde_json::to_string(&action).unwrap();
    assert!(json.contains("\"run_javascript\""), "{json}");
}

#[test]
fn print_slide_action_uses_its_spec_name_and_validates_anywhere() {
    let action: crate::Action = serde_json::from_str(r#"{"action":"print_slide"}"#).unwrap();
    assert_eq!(action, crate::Action::PrintSlide);
    assert_eq!(
        serde_json::to_string(&action).unwrap(),
        r#"{"action":"print_slide"}"#
    );

    let mut c = Course::from_json(HELLO).unwrap();
    c.scenes[0].slides[0].triggers.push(Trigger {
        action: crate::Action::PrintSlide,
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    assert!(c.is_playable(), "{:#?}", c.validate());
}

#[test]
fn input_objects_validate_variable_kinds_and_ranges() {
    use crate::{ObjectKind, RadioOption, Value, VariableDef};

    let mut c = Course::from_json(HELLO).unwrap();
    c.variables.push(VariableDef {
        name: "input_text".into(),
        value: Value::Text(String::new()),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "input_number".into(),
        value: Value::Number(0.0),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "input_bool".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    c.scenes[0].slides[0].objects[0].kind = ObjectKind::TextEntry {
        variable: "input_text".into(),
        placeholder: "Name".into(),
        multiline: false,
        max_chars: 10,
    };
    assert!(errors(&c).is_empty(), "{:#?}", errors(&c));

    // Wrong variable kind is an error.
    c.scenes[0].slides[0].objects[0].kind = ObjectKind::Checkbox {
        variable: "input_number".into(),
        label: "Agree".into(),
    };
    assert!(errors(&c).iter().any(|e| e.contains("needs Bool")));

    // A missing variable is an error.
    c.scenes[0].slides[0].objects[0].kind = ObjectKind::Slider {
        variable: "nope".into(),
        min: 0.0,
        max: 10.0,
        step: 1.0,
        orientation: crate::Orientation::Horizontal,
        handle_size: None,
    };
    assert!(errors(&c).iter().any(|e| e.contains("does not exist")));

    c.scenes[0].slides[0].objects[0].kind = ObjectKind::RadioGroup {
        variable: "input_text".into(),
        options: vec![RadioOption {
            label: "Only".into(),
            value: "one".into(),
        }],
    };
    assert!(errors(&c).iter().any(|e| e.contains("2 to 20 options")));
}

#[test]
fn slider_dial_and_text_entry_ranges_are_checked() {
    use crate::{ObjectKind, Value, VariableDef};

    let mut c = Course::from_json(HELLO).unwrap();
    c.variables.push(VariableDef {
        name: "input_number".into(),
        value: Value::Number(0.0),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "input_text".into(),
        value: Value::Text(String::new()),
        random_start: None,
        empty_when_zero: false,
    });
    c.scenes[0].slides[0].objects[0].kind = ObjectKind::Slider {
        variable: "input_number".into(),
        min: 10.0,
        max: 10.0,
        step: -1.0,
        orientation: crate::Orientation::Vertical,
        handle_size: None,
    };
    let e = errors(&c);
    assert!(e.iter().any(|m| m.contains("min must be less")), "{e:?}");
    assert!(e.iter().any(|m| m.contains("at least 0")), "{e:?}");

    c.scenes[0].slides[0].objects[0].kind = ObjectKind::Dial {
        variable: "input_number".into(),
        min: 0.0,
        max: 10.0,
        step: 1.0,
        start_angle: 90.0,
        end_angle: -90.0,
    };
    assert!(
        errors(&c)
            .iter()
            .any(|m| m.contains("start_angle must be less")),
        "{:#?}",
        errors(&c)
    );

    c.scenes[0].slides[0].objects[0].kind = ObjectKind::TextEntry {
        variable: "input_text".into(),
        placeholder: String::new(),
        multiline: true,
        max_chars: crate::MAX_INPUT_CHARS + 1,
    };
    assert!(errors(&c).iter().any(|m| m.contains("max_chars")));
}

#[test]
fn input_string_locations_resolve_for_find_and_translate() {
    use crate::{ObjectKind, RadioOption};

    let mut c = Course::from_json(HELLO).unwrap();
    let object_id = {
        let object = &mut c.scenes[0].slides[0].objects[0];
        object.kind = ObjectKind::TextEntry {
            variable: "text".into(),
            placeholder: "Type here".into(),
            multiline: false,
            max_chars: 0,
        };
        object.description = None;
        object.id.clone()
    };
    let fields: Vec<String> = crate::course_strings(&c)
        .into_iter()
        .filter(|item| item.location.object.as_deref() == Some(object_id.as_str()))
        .map(|item| item.location.field)
        .collect();
    assert!(
        fields.iter().any(|field| field == "placeholder"),
        "{fields:?}"
    );
    for field in &fields {
        let location = crate::Location {
            slide: Some(c.scenes[0].slides[0].id.clone()),
            object: Some(c.scenes[0].slides[0].objects[0].id.clone()),
            layer: None,
            field: field.clone(),
        };
        assert!(
            crate::string_mut(&mut c, &location).is_some(),
            "string_mut must resolve {field}"
        );
    }

    c.scenes[0].slides[0].objects[0].kind = ObjectKind::RadioGroup {
        variable: "text".into(),
        options: vec![
            RadioOption {
                label: "First".into(),
                value: "first".into(),
            },
            RadioOption {
                label: "Second".into(),
                value: "second".into(),
            },
        ],
    };
    let fields: Vec<String> = crate::course_strings(&c)
        .into_iter()
        .filter(|item| item.location.object.as_deref() == Some(object_id.as_str()))
        .map(|item| item.location.field)
        .collect();
    assert!(
        fields.iter().any(|field| field == "options/1/label"),
        "{fields:?}"
    );
    for field in &fields {
        let location = crate::Location {
            slide: Some(c.scenes[0].slides[0].id.clone()),
            object: Some(c.scenes[0].slides[0].objects[0].id.clone()),
            layer: None,
            field: field.clone(),
        };
        assert!(
            crate::string_mut(&mut c, &location).is_some(),
            "string_mut must resolve {field}"
        );
    }
}

#[test]
fn m100_53_marker_label_width_and_side_validation() {
    use crate::{MarkerLabelSide, ObjectKind};

    let mut course = Course::from_json(HELLO).unwrap();
    let marker: ObjectKind = serde_json::from_value(serde_json::json!({"type": "marker"})).unwrap();
    assert_eq!(
        serde_json::to_value(&marker).unwrap(),
        serde_json::json!({"type": "marker"})
    );
    for (side, name) in [
        (MarkerLabelSide::TopLeft, "top_left"),
        (MarkerLabelSide::Top, "top"),
        (MarkerLabelSide::TopRight, "top_right"),
        (MarkerLabelSide::Right, "right"),
        (MarkerLabelSide::BottomRight, "bottom_right"),
        (MarkerLabelSide::Bottom, "bottom"),
        (MarkerLabelSide::BottomLeft, "bottom_left"),
        (MarkerLabelSide::Left, "left"),
    ] {
        let kind: ObjectKind = serde_json::from_value(serde_json::json!({
            "type": "marker", "label_width": 80.0, "label_side": name
        }))
        .unwrap();
        assert!(
            matches!(&kind, ObjectKind::Marker { label_side: Some(value), .. } if *value == side)
        );
        assert_eq!(serde_json::to_value(kind).unwrap()["label_side"], name);
    }

    for width in [
        80.0,
        120.5,
        800.0,
        79.9,
        800.1,
        -10.0,
        f32::NAN,
        f32::INFINITY,
    ] {
        let mut kind = marker.clone();
        let ObjectKind::Marker { label_width, .. } = &mut kind else {
            panic!("expected marker");
        };
        *label_width = Some(width);
        course.scenes[0].slides[0].objects[0].kind = kind;
        assert_eq!(
            course
                .validate()
                .iter()
                .any(|issue| issue.severity == Severity::Error
                    && issue.path.ends_with("/kind/label_width")),
            !(80.0..=800.0).contains(&width),
            "{width}"
        );
    }
}

#[test]
fn marker_and_scroll_panel_defaults_round_trip() {
    let marker: crate::ObjectKind =
        serde_json::from_str(r#"{"type":"marker"}"#).expect("a marker with defaults parses");
    let crate::ObjectKind::Marker {
        title,
        body,
        icon,
        color,
        ..
    } = &marker
    else {
        panic!("marker");
    };
    assert!(title.is_empty() && body.is_empty());
    assert_eq!(*icon, crate::MarkerIcon::Info);
    assert!(color.is_none());
    let saved = serde_json::to_string(&marker).expect("serialise");
    assert!(!saved.contains("icon"), "{saved}");
    assert!(!saved.contains("color"), "{saved}");

    let panel: crate::ObjectKind =
        serde_json::from_str(r#"{"type":"scroll_panel","content_height":900}"#)
            .expect("a panel parses");
    let crate::ObjectKind::ScrollPanel {
        content_height,
        bar,
    } = &panel
    else {
        panic!("panel");
    };
    assert!((*content_height - 900.0).abs() < 1e-6);
    assert_eq!(*bar, crate::ScrollBar::Visible);
    let saved = serde_json::to_string(&panel).expect("serialise");
    assert!(!saved.contains("\"bar\""), "{saved}");
}

#[test]
fn scroll_panel_content_height_is_repaired_on_load() {
    let kind: crate::ObjectKind =
        serde_json::from_str(r#"{"type":"scroll_panel","content_height":1e39}"#)
            .expect("a hostile panel still parses");
    let crate::ObjectKind::ScrollPanel { content_height, .. } = kind else {
        panic!("panel");
    };
    assert!(content_height.is_finite());
    assert!(content_height <= crate::MAX_SCROLL_CONTENT_HEIGHT);

    let kind: crate::ObjectKind =
        serde_json::from_str(r#"{"type":"scroll_panel","content_height":-5}"#)
            .expect("a negative panel still parses");
    let crate::ObjectKind::ScrollPanel { content_height, .. } = kind else {
        panic!("panel");
    };
    assert!(content_height >= 0.0);
}

#[test]
fn marker_title_and_body_are_findable_and_replaceable() {
    let mut c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "marker-strings",
            "title": "Marker strings",
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [{
                    "id": "m1",
                    "kind": { "type": "marker", "title": "Title", "body": "Body" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 32.0, "h": 32.0 }
                }]
            }] }]
        })
        .to_string(),
    )
    .expect("marker course");
    let items: Vec<crate::StringItem> = crate::course_strings(&c)
        .into_iter()
        .filter(|item| item.location.object.as_deref() == Some("m1"))
        .collect();
    let fields: Vec<&str> = items
        .iter()
        .map(|item| item.location.field.as_str())
        .collect();
    assert!(fields.contains(&"title"), "{fields:?}");
    assert!(fields.contains(&"body"), "{fields:?}");

    for item in &items {
        let location = item.location.clone();
        let Some(crate::StringTarget::Plain(text)) = crate::string_mut(&mut c, &location) else {
            continue;
        };
        if text == "Title" {
            *text = "New title".to_owned();
        } else if text == "Body" {
            *text = "New body".to_owned();
        }
    }
    let object = c
        .slide("s1")
        .and_then(|slide| slide.object("m1"))
        .map(|(object, _)| object.kind.clone())
        .expect("marker");
    assert!(matches!(
        object,
        crate::ObjectKind::Marker { title, body, .. }
            if title == "New title" && body == "New body"
    ));
}

#[test]
fn panel_membership_and_nesting_are_validated() {
    use crate::{ObjectKind, Rect, ScrollBar};

    let mut c = Course::from_json(HELLO).unwrap();
    {
        let slide = &mut c.scenes[0].slides[0];
        slide.objects.clear();
        slide.triggers.clear();
        slide.objects.push(crate::Object {
            former_group: None,
            place: None,
            phone: None,
            button_set: None,
            id: "panel".into(),
            name: String::new(),
            kind: ObjectKind::ScrollPanel {
                content_height: 1200.0,
                bar: ScrollBar::Visible,
            },
            frame: Rect {
                x: 100.0,
                y: 100.0,
                w: 300.0,
                h: 400.0,
            },
            timing: Default::default(),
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
            backdrop: None,
            glow: None,
            drag: None,
            locked: false,
            editor_hidden: false,
            placeholder: None,
            stretch: false,
        });
        let mut child = slide.objects[0].clone();
        child.id = "child".into();
        child.kind = ObjectKind::Text {
            fill: None,
            text: "Child".into(),
            style: Default::default(),
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: Default::default(),
            text_style: None,
            outline: None,
            point_text: false,
        };
        child.panel = Some("panel".into());
        slide.objects.push(child);
    }

    assert!(errors(&c).is_empty(), "{:#?}", errors(&c));

    c.scenes[0].slides[0].objects[1].panel = Some("missing".into());
    assert!(
        errors(&c)
            .iter()
            .any(|message| message.contains("not a scrolling panel")),
        "{:#?}",
        errors(&c)
    );

    c.scenes[0].slides[0].objects[1].panel = Some("panel".into());
    c.scenes[0].slides[0].objects[0].panel = Some("panel".into());
    assert!(
        errors(&c)
            .iter()
            .any(|message| message.contains("cannot be inside another")),
        "{:#?}",
        errors(&c)
    );

    c.scenes[0].slides[0].objects[0].panel = None;
    if let ObjectKind::ScrollPanel { content_height, .. } =
        &mut c.scenes[0].slides[0].objects[0].kind
    {
        *content_height = 20_001.0;
    }
    assert!(
        errors(&c)
            .iter()
            .any(|message| message.contains("content_height")),
        "{:#?}",
        errors(&c)
    );
}

#[test]
fn dial_angles_and_slider_numbers_are_repaired_on_load() {
    let kind: crate::ObjectKind = serde_json::from_str(
        r#"{"type":"dial","variable":"n","min":0,"max":10,"start_angle":1e39,"end_angle":-1e39}"#,
    )
    .expect("a hostile dial still parses");
    let crate::ObjectKind::Dial {
        start_angle,
        end_angle,
        ..
    } = kind
    else {
        panic!("dial");
    };
    assert!(start_angle.is_finite() && end_angle.is_finite());

    assert_eq!(crate::snap_to_step(0.0, 10.0, 2.0, 7.4), 8.0);
    assert_eq!(crate::snap_to_step(0.0, 10.0, 0.0, 7.4), 7.4);
    assert_eq!(crate::snap_to_step(0.0, 10.0, 2.0, 99.0), 10.0);
    assert_eq!(crate::snap_to_step(0.0, 10.0, 2.0, -99.0), 0.0);
}

#[test]
fn m97_t2_slider_handle_size_round_trip_and_default_omission() {
    use crate::ObjectKind;

    let slider = |handle_size| ObjectKind::Slider {
        variable: "n".into(),
        min: 0.0,
        max: 10.0,
        step: 1.0,
        orientation: crate::Orientation::Horizontal,
        handle_size,
    };

    for kind in [slider(None), slider(Some(20.0))] {
        let saved = serde_json::to_string(&kind).expect("serialize");
        assert!(
            !saved.contains("handle_size"),
            "default handle_size must be omitted: {saved}"
        );
    }

    let saved = serde_json::to_string(&slider(Some(44.0))).expect("serialize");
    assert!(saved.contains("\"handle_size\":44.0"), "{saved}");
    let again: ObjectKind = serde_json::from_str(&saved).expect("deserialize");
    assert_eq!(again, slider(Some(44.0)));

    let legacy: ObjectKind =
        serde_json::from_str(r#"{"type":"slider","variable":"n","min":0,"max":10,"step":1}"#)
            .expect("legacy slider");
    let ObjectKind::Slider { handle_size, .. } = legacy else {
        panic!("slider");
    };
    assert_eq!(handle_size, None);
    assert_eq!(crate::effective_slider_handle_size(handle_size), 20.0);
    assert_eq!(crate::DEFAULT_SLIDER_HANDLE_SIZE, 20.0);
    assert_eq!(crate::MIN_SLIDER_HANDLE_SIZE, 8.0);
    assert_eq!(crate::MAX_SLIDER_HANDLE_SIZE, 96.0);
    assert_eq!(crate::clamp_slider_handle_size(f32::NAN), 20.0);
}

#[test]
fn m97_t2_slider_handle_size_clamps_on_deserialize_and_validates_hostile_values() {
    use crate::{ObjectKind, Value, VariableDef};

    for (raw, expected) in [("2.0", 8.0), ("200.0", 96.0)] {
        let json = format!(
            r#"{{"type":"slider","variable":"n","min":0,"max":10,"step":1,"handle_size":{raw}}}"#
        );
        let kind: ObjectKind = serde_json::from_str(&json).expect("slider");
        let ObjectKind::Slider { handle_size, .. } = kind else {
            panic!("slider");
        };
        assert_eq!(handle_size, Some(expected));
    }

    for hostile in [f32::NAN, 200.0, f32::INFINITY] {
        let mut c = Course::from_json(HELLO).expect("hello");
        c.variables.push(VariableDef {
            name: "input_number".into(),
            value: Value::Number(0.0),
            random_start: None,
            empty_when_zero: false,
        });
        c.scenes[0].slides[0].objects[0].kind = ObjectKind::Slider {
            variable: "input_number".into(),
            min: 0.0,
            max: 10.0,
            step: 1.0,
            orientation: crate::Orientation::Horizontal,
            handle_size: Some(hostile),
        };
        let errors = errors(&c);
        assert!(
            errors.iter().any(|e| e.contains("kind/handle_size")),
            "hostile handle_size {hostile} must fail validation: {errors:?}"
        );
    }
}

#[test]
fn key_pressed_events_accept_only_the_listed_keys() {
    let mut c = Course::from_json(HELLO).unwrap();
    {
        let slide = c.slide_mut("s-intro").unwrap();
        slide.triggers.push(Trigger {
            action: crate::Action::JumpToSlide {
                target: crate::SlideTarget::Next,
            },
            when: Event::KeyPressed {
                key: "arrow_up".into(),
                object: None,
            },
            condition: None,
            disabled: false,
        });
    }
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));

    c.slide_mut("s-intro")
        .unwrap()
        .triggers
        .last_mut()
        .unwrap()
        .when = Event::KeyPressed {
        key: "F1".into(),
        object: None,
    };
    assert!(
        errors(&c).iter().any(|e| e.contains("invalid key")),
        "{:?}",
        errors(&c)
    );

    c.slide_mut("s-intro")
        .unwrap()
        .triggers
        .last_mut()
        .unwrap()
        .when = Event::KeyPressed {
        key: "A".into(),
        object: None,
    };
    assert!(
        errors(&c).iter().any(|e| e.contains("invalid key")),
        "keys are lower-case names: {:?}",
        errors(&c)
    );
}

#[test]
fn drag_specs_reject_unknown_targets_and_question_widgets() {
    let mut c = Course::from_json(HELLO).unwrap();
    {
        let slide = c.slide_mut("s-intro").unwrap();
        let object = slide
            .objects
            .iter_mut()
            .find(|o| o.id == "btn-start")
            .expect("button");
        object.drag = Some(crate::DragSpec {
            targets: vec!["missing".into()],
            ..crate::DragSpec::default()
        });
    }
    assert!(
        errors(&c).iter().any(|e| e.contains("target \"missing\"")),
        "{:?}",
        errors(&c)
    );

    c.slide_mut("s-intro")
        .unwrap()
        .objects
        .iter_mut()
        .find(|o| o.id == "btn-start")
        .unwrap()
        .drag = Some(crate::DragSpec::default());
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));

    let drag_question = serde_json::json!({
        "schema_version": 1,
        "id": "drag-validation",
        "title": "Drag validation",
        "scenes": [{
            "id": "scene",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [
                    { "id": "item", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                      "frame": { "x": 0, "y": 0, "w": 40, "h": 40 },
                      "drag": { "targets": ["box"] } },
                    { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                      "frame": { "x": 200, "y": 0, "w": 80, "h": 80 } }
                ],
                "question": {
                    "kind": "drag_drop",
                    "prompt": "Sort",
                    "choices": [],
                    "drag_items": [{ "item": "item", "target": "box" }],
                    "drop_targets": ["box"]
                }
            }]
        }]
    });
    let c = Course::from_json(&drag_question.to_string()).expect("parses");
    assert!(
        errors(&c)
            .iter()
            .any(|e| e.contains("not allowed on question widget")),
        "{:?}",
        errors(&c)
    );
}

#[test]
fn drag_specs_and_new_events_serialize_with_the_documented_names() {
    let mut c = Course::from_json(HELLO).unwrap();
    let slide = c.slide_mut("s-intro").unwrap();
    slide.objects[0].drag = Some(crate::DragSpec {
        targets: Vec::new(),
        snap: true,
        return_on_miss: true,
    });
    let json = c.to_json().unwrap();
    assert!(!json.contains("\"targets\""), "empty targets are omitted");
    assert!(!json.contains("\"snap\""), "default snap is omitted");
    assert!(
        !json.contains("\"return_on_miss\""),
        "default return is omitted"
    );

    let events = [
        (
            Event::KeyPressed {
                key: "enter".into(),
                object: Some("title".into()),
            },
            "key_pressed",
        ),
        (
            Event::DroppedOn {
                object: "a".into(),
                target: "b".into(),
            },
            "dropped_on",
        ),
        (
            Event::ObjectsIntersect {
                a: "a".into(),
                b: "b".into(),
            },
            "objects_intersect",
        ),
        (
            Event::ObjectsStopIntersecting {
                a: "a".into(),
                b: "b".into(),
            },
            "objects_stop_intersecting",
        ),
    ];
    for (event, name) in events {
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["event"], name, "{value}");
    }
}

fn timer_meter_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "timer-meter",
            "title": "Timer and meter",
            "variables": [
                { "name": "score", "value": 0 },
                { "name": "label", "value": "hi" }
            ],
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [
                    { "id": "t1", "kind": { "type": "timer", "duration_ms": 90000 }, "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 60.0 } },
                    { "id": "m1", "kind": { "type": "progress_meter", "variable": "score", "min": 0, "max": 10 }, "frame": { "x": 0.0, "y": 80.0, "w": 200.0, "h": 40.0 } }
                ]
            }] }]
        })
        .to_string(),
    )
    .expect("timer/meter course")
}

#[test]
fn timer_and_meter_defaults_round_trip() {
    let c = timer_meter_course();
    let slide = &c.scenes[0].slides[0];
    let crate::ObjectKind::Timer {
        duration_ms,
        format,
        autostart,
        ..
    } = slide.objects[0].kind
    else {
        panic!("timer");
    };
    assert_eq!(duration_ms, 90_000);
    assert_eq!(format, crate::TimerFormat::MmSs);
    assert!(autostart);
    let crate::ObjectKind::ProgressMeter {
        style, show_value, ..
    } = slide.objects[1].kind
    else {
        panic!("meter");
    };
    assert_eq!(style, crate::MeterStyle::Bar);
    assert!(!show_value);
    let saved = c.to_json().unwrap();
    assert!(!saved.contains("\"format\""), "{saved}");
    assert!(!saved.contains("\"autostart\""), "{saved}");
    assert!(!saved.contains("\"style\": \"bar\""), "{saved}");
    assert!(saved.contains("\"progress_meter\""), "{saved}");
    assert_eq!(Course::from_json(&saved).unwrap(), c);
}

#[test]
fn timer_duration_is_repaired_on_load() {
    let kind: crate::ObjectKind =
        serde_json::from_str(r#"{"type":"timer","duration_ms":0}"#).expect("zero duration parses");
    let crate::ObjectKind::Timer { duration_ms, .. } = kind else {
        panic!("timer");
    };
    assert_eq!(duration_ms, 1);

    let kind: crate::ObjectKind =
        serde_json::from_str(r#"{"type":"timer","duration_ms":99999999999}"#)
            .expect("huge duration parses");
    let crate::ObjectKind::Timer { duration_ms, .. } = kind else {
        panic!("timer");
    };
    assert_eq!(duration_ms, crate::MAX_TIMER_DURATION_MS);

    let kind: crate::ObjectKind =
        serde_json::from_str(r#"{"type":"timer"}"#).expect("missing duration parses");
    let crate::ObjectKind::Timer { duration_ms, .. } = kind else {
        panic!("timer");
    };
    assert_eq!(duration_ms, crate::DEFAULT_TIMER_DURATION_MS);
}

#[test]
fn timer_text_formats_roll_hours_up() {
    use crate::TimerFormat;
    assert_eq!(crate::format_timer_text(90_000, TimerFormat::MmSs), "01:30");
    assert_eq!(
        crate::format_timer_text(5_400_000, TimerFormat::MmSs),
        "90:00"
    );
    assert_eq!(crate::format_timer_text(5_000, TimerFormat::MmSs), "00:05");
    assert_eq!(crate::format_timer_text(999, TimerFormat::MmSs), "00:01");
    assert_eq!(crate::format_timer_text(0, TimerFormat::MmSs), "00:00");
    assert_eq!(crate::format_timer_text(61_000, TimerFormat::Seconds), "61");
    assert_eq!(crate::format_timer_text(61_000, TimerFormat::Hidden), "");
    assert_eq!(crate::timer_remaining_seconds(1), 1);
    assert_eq!(crate::timer_remaining_seconds(1000), 1);
    assert_eq!(crate::timer_remaining_seconds(1001), 2);
}

#[test]
fn timer_and_meter_are_validated() {
    let mut c = timer_meter_course();
    assert!(errors(&c).is_empty(), "{:#?}", errors(&c));

    // A meter needs a number variable and a finite min < max.
    c.scenes[0].slides[0].objects[1].kind = crate::ObjectKind::ProgressMeter {
        variable: "label".into(),
        min: 10.0,
        max: 0.0,
        style: crate::MeterStyle::Ring,
        show_value: true,
    };
    let e = errors(&c);
    assert!(e.iter().any(|m| m.contains("is Text")), "{e:?}");
    assert!(e.iter().any(|m| m.contains("min must be less")), "{e:?}");

    c.scenes[0].slides[0].objects[1].kind = crate::ObjectKind::ProgressMeter {
        variable: "missing".into(),
        min: 0.0,
        max: 10.0,
        style: crate::MeterStyle::Bar,
        show_value: false,
    };
    assert!(errors(&c).iter().any(|m| m.contains("does not exist")));

    // Timer actions and the timer_ends event need a real timer.
    c.scenes[0].slides[0].triggers = vec![
        Trigger {
            action: crate::Action::StartTimer { timer: "m1".into() },
            when: Event::Click {
                object: "t1".into(),
            },
            condition: None,
            disabled: false,
        },
        Trigger {
            action: crate::Action::PauseTimer { timer: "t1".into() },
            when: Event::TimerEnds { timer: "m1".into() },
            condition: None,
            disabled: false,
        },
    ];
    let e = errors(&c);
    assert!(e.iter().any(|m| m.contains("is not a timer")), "{e:?}");
}

#[test]
fn timer_remaining_variable_is_read_only_but_comparable() {
    let mut c = timer_meter_course();
    assert_eq!(crate::timer_remaining_variable("t1"), "Timer.t1.Remaining");
    assert_eq!(
        crate::timer_id_for_remaining_variable("Timer.t1.Remaining"),
        Some("t1")
    );
    assert!(crate::timer_id_for_remaining_variable("Timer..Remaining").is_none());
    assert!(crate::timer_id_for_remaining_variable("Course.Progress").is_none());

    // Writing it is rejected; comparing it and listening for its changes are fine.
    c.scenes[0].slides[0].triggers = vec![
        Trigger {
            action: crate::Action::SetVariable {
                variable: "Timer.t1.Remaining".into(),
                op: crate::VarOp::Assign,
                value: Some(crate::Value::Number(3.0).into()),
            },
            when: Event::Click {
                object: "t1".into(),
            },
            condition: None,
            disabled: false,
        },
        Trigger {
            action: crate::Action::PauseTimer { timer: "t1".into() },
            when: Event::VariableChanges {
                variable: "Timer.t1.Remaining".into(),
            },
            condition: Some(crate::Condition::Compare {
                variable: "Timer.t1.Remaining".into(),
                op: crate::CmpOp::Le,
                value: crate::Value::Number(5.0).into(),
            }),
            disabled: false,
        },
    ];
    let e = errors(&c);
    assert!(e.iter().any(|m| m.contains("read-only")), "{e:?}");
    assert_eq!(e.len(), 1, "{e:?}");
}

#[test]
fn video_cues_sort_on_load_and_repair_bad_times() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "cue-load",
        "title": "Cue load",
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "video1",
                    "kind": {
                        "type": "video",
                        "src": "clip.mp4",
                        "cues": [
                            { "id": "c3", "at_ms": 3000, "name": "Third" },
                            { "id": "c1", "at_ms": -50, "name": "First" },
                            { "id": "c2", "at_ms": 1000, "name": "Second", "pause": true }
                        ]
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                }]
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).unwrap();
    let crate::ObjectKind::Video { cues, .. } = &course.scenes[0].slides[0].objects[0].kind else {
        panic!("video");
    };
    let ids: Vec<&str> = cues.iter().map(|cue| cue.id.as_str()).collect();
    assert_eq!(ids, vec!["c1", "c2", "c3"]);
    assert_eq!(cues[0].at_ms, 0.0, "a negative time is repaired to 0");
    assert!(cues[1].pause);
    let saved = course.to_json().unwrap();
    assert!(saved.contains("\"cues\""));
}

#[test]
fn video_cue_validation_rejects_duplicates_empty_names_bad_times_and_too_many() {
    let mut course = course_with_media(crate::ObjectKind::Video {
        src: "clip.mp4".into(),
        autoplay: false,
        captions: None,
        volume: 1.0,
        trim: None,
        cuts: Vec::new(),
        splits: Vec::new(),
        cues: vec![
            crate::Cue {
                id: "cue1".into(),
                at_ms: 1000.0,
                name: "One".into(),
                pause: false,
            },
            crate::Cue {
                id: "cue1".into(),
                at_ms: f64::NAN,
                name: "  ".into(),
                pause: false,
            },
            crate::Cue {
                id: "cue3".into(),
                at_ms: 99_999.0,
                name: "Past the end".into(),
                pause: false,
            },
        ],
        poster: None,
        compression: None,
        new_window: false,
        fade_in_ms: 0,
        fade_out_ms: 0,
        controls: crate::VideoControls::None,
        rate: 1.0,
        loop_playback: false,
        caption_tracks: Vec::new(),
    });
    let e = errors(&course);
    assert!(e.iter().any(|m| m.contains("duplicate cue id")), "{e:?}");
    assert!(e.iter().any(|m| m.contains("cue name is empty")), "{e:?}");
    assert!(e.iter().any(|m| m.contains("finite")), "{e:?}");
    assert!(
        e.iter()
            .any(|m| m.contains("slide or layer timeline duration")),
        "{e:?}"
    );

    let crate::ObjectKind::Video { cues, .. } =
        &mut course.scenes[0].slides[0].objects.last_mut().unwrap().kind
    else {
        panic!("video");
    };
    *cues = (0..crate::MAX_CUES + 1)
        .map(|i| crate::Cue {
            id: format!("c{i}"),
            at_ms: i as f64,
            name: format!("Cue {i}"),
            pause: false,
        })
        .collect();
    let e = errors(&course);
    assert!(e.iter().any(|m| m.contains("at most")), "{e:?}");
}

#[test]
fn cue_reached_requires_a_video_with_that_cue() {
    let mut course = course_with_media(crate::ObjectKind::Video {
        src: "clip.mp4".into(),
        autoplay: false,
        captions: None,
        volume: 1.0,
        trim: None,
        cuts: Vec::new(),
        splits: Vec::new(),
        cues: vec![crate::Cue {
            id: "cue1".into(),
            at_ms: 1000.0,
            name: "One".into(),
            pause: false,
        }],
        poster: None,
        compression: None,
        new_window: false,
        fade_in_ms: 0,
        fade_out_ms: 0,
        controls: crate::VideoControls::None,
        rate: 1.0,
        loop_playback: false,
        caption_tracks: Vec::new(),
    });
    course.scenes[0].slides[0].triggers.push(Trigger {
        action: crate::Action::PauseMedia {
            object: "media1".into(),
        },
        when: Event::CueReached {
            object: "media1".into(),
            cue: "cue1".into(),
        },
        condition: None,
        disabled: false,
    });
    assert_eq!(errors(&course), Vec::<String>::new());

    course.scenes[0].slides[0].triggers[0].when = Event::CueReached {
        object: "media1".into(),
        cue: "missing".into(),
    };
    let e = errors(&course);
    assert!(
        e.iter().any(|m| m.contains("not defined on video")),
        "{e:?}"
    );

    course.scenes[0].slides[0].triggers[0].when = Event::CueReached {
        object: "not-a-video".into(),
        cue: "cue1".into(),
    };
    let e = errors(&course);
    assert!(e.iter().any(|m| m.contains("not on slide")), "{e:?}");
}

#[test]
fn a_non_finite_or_negative_cue_time_is_repaired_and_sorted() {
    let mut cues = vec![
        crate::Cue {
            id: "c3".into(),
            at_ms: 3000.0,
            name: "Three".into(),
            pause: false,
        },
        crate::Cue {
            id: "c2".into(),
            at_ms: f64::NAN,
            name: "Bad".into(),
            pause: false,
        },
        crate::Cue {
            id: "c1".into(),
            at_ms: -10.0,
            name: "Negative".into(),
            pause: false,
        },
    ];
    crate::sort_and_repair_cues(&mut cues);
    let ids: Vec<&str> = cues.iter().map(|cue| cue.id.as_str()).collect();
    assert_eq!(ids, vec!["c2", "c1", "c3"]);
    assert_eq!(cues[0].at_ms, 0.0);
    assert_eq!(cues[1].at_ms, 0.0);
}

#[test]
fn answer_points_default_round_trip_is_stable() {
    let c = Course::from_json(HELLO).unwrap();
    let saved = c.to_json().unwrap();
    assert!(!saved.contains("\"scoring\""));
    let again = Course::from_json(&saved).unwrap();
    assert_eq!(c, again);
    assert_eq!(again.to_json().unwrap(), saved);
}

#[test]
fn answer_points_and_scoring_round_trip() {
    let raw = serde_json::json!({
        "kind": "multiple_response",
        "prompt": "Pick",
        "choices": [
            { "id": "a", "text": "A", "correct": true, "points": 3 },
            { "id": "b", "text": "B", "correct": false, "points": -1 }
        ],
        "points": 5,
        "scoring": "per_answer"
    });
    let q: crate::Question = serde_json::from_value(raw).unwrap();
    let again: crate::Question = serde_json::from_str(&serde_json::to_string(&q).unwrap()).unwrap();
    assert_eq!(q, again);
    assert_eq!(q.scoring, crate::Scoring::PerAnswer);
    assert_eq!(q.choices[0].points, 3);
    assert_eq!(q.choices[1].points, -1);
}

#[test]
fn max_points_per_answer_multiple_response_sums_positive() {
    let q: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "multiple_response",
        "prompt": "p",
        "choices": [
            { "id": "a", "text": "A", "correct": true, "points": 3 },
            { "id": "b", "text": "B", "correct": false, "points": -2 },
            { "id": "c", "text": "C", "correct": true, "points": 4 }
        ],
        "points": 10,
        "scoring": "per_answer"
    }))
    .unwrap();
    assert_eq!(q.max_points(), 7);
}

#[test]
fn max_points_per_answer_other_kind_uses_largest_or_zero() {
    let q: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "p",
        "choices": [
            { "id": "a", "text": "A", "correct": true, "points": 5 },
            { "id": "b", "text": "B", "correct": false, "points": -3 }
        ],
        "points": 10,
        "scoring": "per_answer"
    }))
    .unwrap();
    assert_eq!(q.max_points(), 5);

    let q: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "p",
        "choices": [
            { "id": "a", "text": "A", "correct": true, "points": -3 },
            { "id": "b", "text": "B", "correct": false, "points": -1 }
        ],
        "points": 10,
        "scoring": "per_answer"
    }))
    .unwrap();
    assert_eq!(q.max_points(), 0);

    let q: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "p",
        "choices": [],
        "points": 10,
        "scoring": "per_answer"
    }))
    .unwrap();
    assert_eq!(q.max_points(), 0);
}

#[test]
fn max_points_otherwise_uses_points() {
    let q: crate::Question = serde_json::from_value(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "p",
        "choices": [
            { "id": "a", "text": "A", "correct": true, "points": 5 }
        ],
        "points": 7,
        "scoring": "all_or_nothing"
    }))
    .unwrap();
    assert_eq!(q.max_points(), 7);
}

#[test]
fn answer_points_validation_rejections() {
    // choice points out of range
    let e = mutate(|c| {
        let q = c.slide_mut("s-quiz").unwrap().question.as_mut().unwrap();
        q.choices[0].points = 2000;
    });
    assert!(e.iter().any(|m| m.contains("/points")), "{e:?}");

    // per_answer not allowed for fill_in
    let e = mutate(|c| {
        let q = c.slide_mut("s-quiz").unwrap().question.as_mut().unwrap();
        q.kind = crate::QuestionKind::FillIn;
        q.scoring = crate::Scoring::PerAnswer;
    });
    assert!(e.iter().any(|m| m.contains("per_answer scoring")), "{e:?}");

    // partial not allowed for multiple_choice
    let e = mutate(|c| {
        let q = c.slide_mut("s-quiz").unwrap().question.as_mut().unwrap();
        q.scoring = crate::Scoring::Partial;
    });
    assert!(e.iter().any(|m| m.contains("partial scoring")), "{e:?}");
}

// ---------------------------------------------------------------- question banks

fn bank_question_slide(id: &str) -> crate::Slide {
    let course = Course::from_json(HELLO).unwrap();
    let mut slide = course.slide("s-quiz").expect("quiz slide").clone();
    slide.id = id.to_owned();
    slide.uid.clear();
    slide
}

fn course_with_bank() -> Course {
    let mut course = Course::from_json(HELLO).unwrap();
    course.banks.push(crate::QuestionBank {
        id: "bank1".into(),
        title: "Bank One".into(),
        slides: vec![bank_question_slide("bq1"), bank_question_slide("bq2")],
    });
    course
}

#[test]
fn banks_and_draw_round_trip_and_are_omitted_when_unused() {
    let plain = Course::from_json(HELLO).unwrap();
    let saved = plain.to_json().unwrap();
    assert!(!saved.contains("\"banks\""));
    assert!(!saved.contains("\"draw\""));
    assert_eq!(Course::from_json(&saved).unwrap(), plain);

    let mut course = course_with_bank();
    // A draw slide: no question, count within the bank size.
    let draw_slide = course
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
        .find(|slide| slide.id == "s-intro")
        .expect("intro slide");
    draw_slide.question = None;
    draw_slide.draw = Some(crate::BankDraw {
        bank: "bank1".into(),
        count: 1,
        ..crate::BankDraw::default()
    });
    assert_eq!(errors(&course), Vec::<String>::new());
    let saved = course.to_json().unwrap();
    assert!(saved.contains("\"banks\""));
    assert!(saved.contains("\"draw\""));
    assert!(saved.contains("\"bank\": \"bank1\""));
    let reloaded = Course::from_json(&saved).unwrap();
    assert_eq!(reloaded, course);
    assert_eq!(reloaded.to_json().unwrap(), saved);
}

#[test]
fn bank_lookups_find_bank_and_bank_slides() {
    let course = course_with_bank();
    let play_count = course.slides().count();
    assert_eq!(
        course.bank("bank1").map(|bank| bank.id.as_str()),
        Some("bank1")
    );
    assert!(course.bank("missing").is_none());
    assert_eq!(
        course.bank_slide("bq1").map(|slide| slide.id.as_str()),
        Some("bq1")
    );
    assert!(course.bank_slide("missing").is_none());
    // Item 4: play_slide finds bank slides after scene slides.
    assert_eq!(
        course.play_slide("bq2").map(|slide| slide.id.as_str()),
        Some("bq2")
    );
    assert!(course.play_slide("s-intro").is_some());
    // slides() and slide_index() stay scene slides only.
    assert_eq!(course.slides().count(), play_count);
    assert_eq!(course.slide_index("bq1"), None);
    assert_eq!(course.slide_index("s-intro"), Some(0));
    // Item 5: slide finds bank slides through play_slide, slide_mut too,
    // and all_slide_ids includes them.
    assert_eq!(
        course.slide("bq1").map(|slide| slide.id.as_str()),
        Some("bq1")
    );
    let mut course = course;
    assert!(course.slide_mut("bq1").is_some());
    assert!(course.slide_mut("bq2").is_some());
    assert!(course.all_slide_ids().any(|id| id == "bq1"));
    assert!(course.all_slide_ids().any(|id| id == "bq2"));
}

#[test]
fn bank_ids_and_titles_are_validated() {
    let mut course = course_with_bank();
    assert_eq!(errors(&course), Vec::<String>::new());

    course.banks[0].id = "bad id".into();
    assert!(
        errors(&course)
            .iter()
            .any(|e| e.contains("bank id") && e.contains("[A-Za-z0-9_-]")),
        "{:?}",
        errors(&course)
    );

    course = course_with_bank();
    course.banks.push(crate::QuestionBank {
        id: "bank1".into(),
        title: "Duplicate".into(),
        slides: Vec::new(),
    });
    assert!(
        errors(&course)
            .iter()
            .any(|e| e.contains("duplicate bank id")),
        "{:?}",
        errors(&course)
    );

    course = course_with_bank();
    course.banks[0].title = "   ".into();
    assert!(
        errors(&course)
            .iter()
            .any(|e| e.contains("bank title is empty")),
        "{:?}",
        errors(&course)
    );
}

#[test]
fn bank_slides_are_checked_like_scene_slides_and_ids_are_unique() {
    let course = course_with_bank();
    assert_eq!(errors(&course), Vec::<String>::new());

    // A bad question on a bank slide is reported at the bank path.
    let mut course = course_with_bank();
    let slide = &mut course.banks[0].slides[1];
    if let Some(question) = &mut slide.question {
        question.choices[0].correct = true;
    }
    let issues = course.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.path == "/banks/0/slides/1/question"
                && i.message.contains("exactly 1 correct")),
        "{issues:?}"
    );

    // Duplicate with a scene slide.
    let mut course = course_with_bank();
    course.banks[0].slides[0].id = "s-intro".into();
    assert!(
        errors(&course)
            .iter()
            .any(|e| e.contains("/banks/0/slides/0") && e.contains("duplicate slide id")),
        "{:?}",
        errors(&course)
    );

    // Duplicate with another bank slide.
    let mut course = course_with_bank();
    course.banks[0].slides[1].id = "bq1".into();
    assert!(
        errors(&course)
            .iter()
            .any(|e| e.contains("duplicate slide id")),
        "{:?}",
        errors(&course)
    );

    // Duplicate with a master.
    let mut course = course_with_bank();
    with_master(&mut course, "bq1");
    assert!(!errors(&course).is_empty(), "{:?}", errors(&course));

    // Duplicate with a template.
    let mut course = course_with_bank();
    let mut template = bank_question_slide("bq1");
    template.question = None;
    course.templates.push(template);
    assert!(!errors(&course).is_empty(), "{:?}", errors(&course));
}

#[test]
fn bank_slides_must_have_a_question_and_no_draw() {
    let mut course = course_with_bank();
    course.banks[0].slides[0].question = None;
    assert!(
        errors(&course)
            .iter()
            .any(|e| e.contains("/banks/0/slides/0/question")
                && e.contains("must have a question")),
        "{:?}",
        errors(&course)
    );

    let mut course = course_with_bank();
    course.banks[0].slides[0].draw = Some(crate::BankDraw {
        bank: "bank1".into(),
        count: 1,
        ..crate::BankDraw::default()
    });
    assert!(
        errors(&course)
            .iter()
            .any(|e| e.contains("/banks/0/slides/0/draw") && e.contains("must not have draw")),
        "{:?}",
        errors(&course)
    );
}

#[test]
fn draw_needs_an_existing_bank_a_sane_count_and_no_question() {
    let mut course = course_with_bank();
    let set_draw = |course: &mut Course, draw: crate::BankDraw| {
        let slide = course
            .scenes
            .iter_mut()
            .flat_map(|scene| scene.slides.iter_mut())
            .find(|slide| slide.id == "s-intro")
            .expect("intro slide");
        slide.question = None;
        slide.draw = Some(draw);
    };
    set_draw(
        &mut course,
        crate::BankDraw {
            bank: "bank1".into(),
            count: 2,
            ..crate::BankDraw::default()
        },
    );
    assert_eq!(errors(&course), Vec::<String>::new());

    set_draw(
        &mut course,
        crate::BankDraw {
            bank: "ghost".into(),
            count: 1,
            ..crate::BankDraw::default()
        },
    );
    assert!(
        errors(&course)
            .iter()
            .any(|e| e.contains("draw bank \"ghost\" does not exist")),
        "{:?}",
        errors(&course)
    );

    set_draw(
        &mut course,
        crate::BankDraw {
            bank: "bank1".into(),
            count: 0,
            ..crate::BankDraw::default()
        },
    );
    assert!(
        errors(&course).iter().any(|e| e.contains("at least 1")),
        "{:?}",
        errors(&course)
    );

    set_draw(
        &mut course,
        crate::BankDraw {
            bank: "bank1".into(),
            count: 3,
            ..crate::BankDraw::default()
        },
    );
    assert!(
        errors(&course).iter().any(|e| e.contains("more than bank")),
        "{:?}",
        errors(&course)
    );

    set_draw(
        &mut course,
        crate::BankDraw {
            bank: "bank1".into(),
            count: 1,
            ..crate::BankDraw::default()
        },
    );
    course
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
        .find(|slide| slide.id == "s-intro")
        .expect("intro slide")
        .question = Some(bank_question_slide("tmp").question.expect("question"));
    assert!(
        errors(&course)
            .iter()
            .any(|e| e.contains("must not have a question")),
        "{:?}",
        errors(&course)
    );
}

#[test]
fn draw_counts_from_one_bank_may_not_add_up_past_its_size() {
    let mut course = course_with_bank();
    // Two draws of 1 from a bank of 2: fine. A third would not be.
    for id in ["s-intro", "s-tabs"] {
        let slide = course
            .scenes
            .iter_mut()
            .flat_map(|scene| scene.slides.iter_mut())
            .find(|slide| slide.id == id)
            .expect("scene slide");
        slide.question = None;
        slide.draw = Some(crate::BankDraw {
            bank: "bank1".into(),
            count: 1,
            ..crate::BankDraw::default()
        });
    }
    assert_eq!(errors(&course), Vec::<String>::new());

    let slide = course
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
        .find(|slide| slide.id == "s-quiz")
        .expect("quiz slide");
    slide.question = None;
    slide.draw = Some(crate::BankDraw {
        bank: "bank1".into(),
        count: 1,
        ..crate::BankDraw::default()
    });
    assert!(
        errors(&course).iter().any(|e| e.contains("add up to")),
        "{:?}",
        errors(&course)
    );
}

#[test]
fn masters_and_templates_must_not_carry_draw() {
    let mut course = course_with_bank();
    with_master(&mut course, "m1").draw = Some(crate::BankDraw {
        bank: "bank1".into(),
        count: 1,
        ..crate::BankDraw::default()
    });
    assert!(
        errors(&course)
            .iter()
            .any(|e| e.contains("must not have draw")),
        "{:?}",
        errors(&course)
    );

    let mut course = course_with_bank();
    let mut template = bank_question_slide("t1");
    template.draw = Some(crate::BankDraw {
        bank: "bank1".into(),
        count: 1,
        ..crate::BankDraw::default()
    });
    course.templates.push(template);
    assert!(
        errors(&course)
            .iter()
            .any(|e| e.contains("/templates/0/draw") && e.contains("must not have draw")),
        "{:?}",
        errors(&course)
    );
}

#[test]
fn text_effects_default_omitted_and_letter_spacing_repaired() {
    use crate::{TextRun, TextStyle};
    let style = TextStyle::default();
    let json = serde_json::to_value(&style).expect("json");
    assert!(json.get("strikethrough").is_none());
    assert!(json.get("baseline").is_none());
    assert!(json.get("letter_spacing").is_none());
    let style: TextStyle = serde_json::from_str(
        r#"{"strikethrough": true, "baseline": "superscript", "letter_spacing": 1000}"#,
    )
    .expect("style");
    assert!(style.strikethrough);
    assert_eq!(style.baseline, crate::Baseline::Superscript);
    assert_eq!(style.letter_spacing, 50.0);
    let low: TextStyle = serde_json::from_str(r#"{"letter_spacing": -99}"#).expect("style");
    assert_eq!(low.letter_spacing, -5.0);
    assert_eq!(crate::clamp_letter_spacing(f32::NAN), 0.0);
    assert_eq!(crate::clamp_letter_spacing(f32::INFINITY), 0.0);
    let run: TextRun = serde_json::from_str(r#"{"text": "a", "letter_spacing": 99}"#).expect("run");
    assert_eq!(run.letter_spacing, Some(50.0));
    let back = serde_json::to_value(&TextRun {
        weight: None,
        text: "a".into(),
        bold: None,
        italic: None,
        underline: None,
        strikethrough: None,
        baseline: None,
        letter_spacing: None,
        highlight: None,
        shadow: None,
        size: None,
        color: None,
        link: None,
        font: None,
        caps: None,
        underline_style: None,
        underline_color: None,
    })
    .expect("json");
    assert_eq!(back, serde_json::json!({ "text": "a" }));
}

#[test]
fn trigger_disabled_round_trips_and_is_omitted_when_false() {
    let json = r#"{"action": {"action": "submit_results"}, "when": {"event": "timeline_starts"}}"#;
    let trigger: Trigger = serde_json::from_str(json).expect("trigger");
    assert!(!trigger.disabled);
    let out = serde_json::to_value(&trigger).expect("json");
    assert!(out.get("disabled").is_none());
    let mut off = trigger.clone();
    off.disabled = true;
    let out = serde_json::to_value(&off).expect("json");
    assert_eq!(out["disabled"], true);
    let back: Trigger = serde_json::from_value(out).expect("trigger");
    assert_eq!(back, off);
}

#[test]
fn an_old_course_without_navigation_fields_loads_with_free_and_nothing() {
    let c = Course::from_json(HELLO).unwrap();
    assert_eq!(c.player.navigation, crate::NavMode::Free);
    assert_eq!(c.player.next_requires, crate::NextRequirement::Nothing);
    assert!(c.slides().all(|slide| slide.player.is_none()));
    let saved = c.to_json().unwrap();
    assert!(!saved.contains("navigation"));
    assert!(!saved.contains("next_requires"));
}

#[test]
fn navigation_fields_round_trip_and_unknown_variables_are_errors() {
    let mut c = Course::from_json(HELLO).unwrap();
    c.player.navigation = crate::NavMode::Locked;
    c.player.next_requires = crate::NextRequirement::TimelineEnds;
    let again = Course::from_json(&c.to_json().unwrap()).unwrap();
    assert_eq!(again.player, c.player);
    c.player.next_requires = crate::NextRequirement::Variable {
        name: "ghost".into(),
    };
    assert!(
        c.validate()
            .iter()
            .any(|i| i.path == "/player/next_requires")
    );
}

#[test]
fn resources_glossary_and_transcript_round_trip_and_old_json_loads_empty() {
    let mut c = Course::from_json(HELLO).unwrap();
    assert!(c.resources.is_empty() && c.glossary.is_empty());
    assert!(!c.player.show_transcript);
    let saved = c.to_json().unwrap();
    assert!(!saved.contains("resources") && !saved.contains("glossary"));
    assert!(!saved.contains("show_transcript"));

    c.resources = vec![
        crate::Resource {
            id: "r1".into(),
            title: "Guide".into(),
            target: crate::ResourceTarget::File {
                src: "guide.pdf".into(),
            },
        },
        crate::Resource {
            id: "r2".into(),
            title: "Site".into(),
            target: crate::ResourceTarget::Url {
                url: "mailto:help@example.com".into(),
            },
        },
    ];
    c.glossary = vec![crate::GlossaryEntry {
        id: "g1".into(),
        term: "SCORM".into(),
        definition: "A packaging standard.".into(),
    }];
    c.player.show_transcript = true;
    assert!(
        c.validate()
            .iter()
            .all(|i| i.severity != crate::Severity::Error)
    );
    let again = Course::from_json(&c.to_json().unwrap()).unwrap();
    assert_eq!(again.resources, c.resources);
    assert_eq!(again.glossary, c.glossary);
    assert!(again.player.show_transcript);
}

#[test]
fn old_set_variable_and_compare_json_loads_unchanged_and_new_variants_round_trip() {
    // Old JSON with literal constants loads as ValueSource::Constant and round-trips identically.
    let old_trig = r#"{"action":{"action":"set_variable","variable":"tabs_seen","op":"assign","value":3},"when":{"event":"timeline_starts"},"condition":{"compare":{"variable":"tabs_seen","op":"ge","value":1}}}"#;
    let t: Trigger = serde_json::from_str(old_trig).expect("old trigger");
    let round = serde_json::to_string(&t).expect("serialize");
    let t2: Trigger = serde_json::from_str(&round).expect("reload");
    assert_eq!(t, t2);
    assert_eq!(
        t.action,
        crate::Action::SetVariable {
            variable: "tabs_seen".into(),
            op: crate::VarOp::Assign,
            value: Some(crate::ValueSource::Constant(crate::Value::Number(3.0))),
        }
    );

    // New JSON: variable-to-variable, ignore-case ops, LastVisited, Scene.
    let new_trigs = r#"[
        {"action":{"action":"set_variable","variable":"Score","op":"assign","value":{"variable":"BestScore"}},"when":{"event":"timeline_starts"},"condition":{"compare":{"variable":"Score","op":"eq","value":{"variable":"BestScore"}}}},
        {"action":{"action":"jump_to_slide","target":"last_visited"},"when":{"event":"timeline_starts"},"condition":{"compare":{"variable":"Name","op":"eq_ignore_case","value":"alice"}}},
        {"action":{"action":"jump_to_slide","target":{"scene":"sc1"}},"when":{"event":"timeline_starts"},"condition":{"compare":{"variable":"Name","op":"contains_ignore_case","value":"LIC"}}}
    ]"#;
    let parsed: Vec<Trigger> = serde_json::from_str(new_trigs).expect("new triggers");
    let back: Vec<Trigger> =
        serde_json::from_str(&serde_json::to_string(&parsed).expect("ser")).expect("de");
    assert_eq!(parsed, back);
}

#[test]
fn variable_source_and_scene_target_validation() {
    let mut c = Course::from_json(HELLO).unwrap();
    c.variables.push(crate::VariableDef {
        name: "Score".into(),
        value: crate::Value::Number(0.0),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(crate::VariableDef {
        name: "Label".into(),
        value: crate::Value::Text("hi".into()),
        random_start: None,
        empty_when_zero: false,
    });

    // 1. Comparing a number variable to a text variable is a warning (not an error).
    c.scenes[0].slides[0].triggers.push(Trigger {
        action: crate::Action::PauseTimeline { timeline: None },
        when: Event::TimelineStarts { layer: None },
        condition: Some(crate::Condition::Compare {
            variable: "Score".into(),
            op: crate::CmpOp::Eq,
            value: crate::ValueSource::Variable {
                variable: "Label".into(),
            },
        }),
        disabled: false,
    });
    let issues = c.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.severity == crate::Severity::Warning && i.message.contains("compared with")),
        "expected warning for number vs text variable: {issues:?}"
    );
    assert!(
        !issues.iter().any(|i| i.severity == crate::Severity::Error),
        "mismatch in Compare should be a warning, not error: {issues:?}"
    );

    // 2. Unknown variable in ValueSource::Variable is an error.
    c.scenes[0].slides[0].triggers.push(Trigger {
        action: crate::Action::SetVariable {
            variable: "Score".into(),
            op: crate::VarOp::Assign,
            value: Some(crate::ValueSource::Variable {
                variable: "MissingVar".into(),
            }),
        },
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    // 3. Unknown scene in SlideTarget::Scene is an error.
    c.scenes[0].slides[0].triggers.push(Trigger {
        action: crate::Action::JumpToSlide {
            target: crate::SlideTarget::Scene("no-such-scene".into()),
        },
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    let errs = errors(&c);
    assert!(errs.iter().any(|m| m.contains("MissingVar")), "{errs:?}");
    assert!(errs.iter().any(|m| m.contains("no-such-scene")), "{errs:?}");
}

#[test]
fn bad_resources_and_glossary_entries_are_errors() {
    let mut c = Course::from_json(HELLO).unwrap();
    c.resources = vec![
        crate::Resource {
            id: "r1".into(),
            title: " ".into(),
            target: crate::ResourceTarget::Url {
                url: "ftp://example.com".into(),
            },
        },
        crate::Resource {
            id: "r2".into(),
            title: "File".into(),
            target: crate::ResourceTarget::File {
                src: "../secret.pdf".into(),
            },
        },
    ];
    c.glossary = vec![crate::GlossaryEntry {
        id: "g1".into(),
        term: "".into(),
        definition: String::new(),
    }];
    let paths: Vec<String> = c.validate().into_iter().map(|i| i.path).collect();
    assert!(paths.contains(&"/resources/0".to_owned()));
    assert!(paths.contains(&"/resources/0/target".to_owned()));
    assert!(paths.contains(&"/resources/1/target".to_owned()));
    assert!(paths.contains(&"/glossary/0".to_owned()));
}

#[test]
fn old_json_loads_with_the_default_player_look_and_new_fields_round_trip() {
    let mut c = Course::from_json(HELLO).unwrap();
    assert!(c.player.show_title && c.player.show_volume && c.player.show_captions);
    assert!(c.player.logo.is_none());
    let saved = c.to_json().unwrap();
    for key in ["logo", "show_title", "show_volume", "show_captions"] {
        assert!(!saved.contains(key), "{key} should be omitted by default");
    }
    c.player.logo = Some("logo.svg".into());
    c.player.show_title = false;
    c.slide_mut("s-intro").unwrap().player = Some(crate::SlidePlayerOverrides {
        show_seekbar: Some(false),
        ..Default::default()
    });
    let again = Course::from_json(&c.to_json().unwrap()).unwrap();
    assert_eq!(again.player, c.player);
    assert_eq!(
        again.slide("s-intro").unwrap().player,
        c.slide("s-intro").unwrap().player
    );
    c.player.logo = Some("narration.mp3".into());
    assert!(c.validate().iter().any(|i| i.path == "/player/logo"));
}

#[test]
fn newer_schema_version_gives_a_plain_message() {
    // A version above the one this build reads, with a field it does not know.
    let text =
        r#"{"schema_version": 99, "id": "x", "title": "T", "scenes": [], "from_the_future": 1}"#;
    let error = Course::from_json(text).unwrap_err().to_string();
    assert!(error.contains("newer CourseCraft"), "{error}");
    assert!(error.contains("version 99"), "{error}");
    assert!(error.contains("update CourseCraft"), "{error}");
    assert!(!error.contains("unknown field"), "{error}");
    // Known fields only: still refused, not left to validation.
    let v_next = crate::SCHEMA_VERSION + 1;
    let text = format!(r#"{{"schema_version": {v_next}, "id": "x", "title": "T", "scenes": []}}"#);
    let error = Course::from_json(&text).unwrap_err().to_string();
    assert!(
        error.contains("newer CourseCraft") && error.contains(&format!("version {v_next}")),
        "{error}"
    );
    // Schema version 2 is read by this build.
    let text = r#"{"schema_version": 2, "id": "x", "title": "T", "scenes": []}"#;
    assert_eq!(Course::from_json(text).unwrap().schema_version, 2);
    // Same version with a typo keeps the serde message naming the field.
    let text = r#"{"schema_version": 1, "id": "x", "title": "T", "scenes": [], "typo": 1}"#;
    let error = Course::from_json(text).unwrap_err().to_string();
    assert!(error.contains("unknown field `typo`"), "{error}");
}

#[test]
fn every_example_course_opens_and_validates() {
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut found = 0;
    for entry in std::fs::read_dir(examples).unwrap() {
        let path = entry.unwrap().path().join("course.json");
        if !path.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let course = Course::from_json(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(errors(&course), Vec::<String>::new(), "{}", path.display());
        found += 1;
    }
    assert!(found >= 2, "expected the shipped examples, found {found}");
}

#[test]
fn try_again_layer_round_trips_and_missing_layer_warns() {
    let mut course = Course::from_json(HELLO).expect("hello");
    assert_eq!(
        course
            .slide("s-quiz")
            .and_then(|s| s.question.as_ref())
            .and_then(|q| q.try_again_layer.as_ref()),
        None
    );

    // Omitted from JSON when None.
    let raw = course.to_json().expect("serialize");
    assert!(!raw.contains("try_again_layer"));

    // Missing layer produces a warning, not an error.
    let slide = course.slide_mut("s-quiz").expect("quiz slide");
    let question = slide.question.as_mut().expect("question");
    question.try_again_layer = Some("missing-layer".into());
    let raw = course.to_json().expect("serialize");
    assert!(raw.contains("\"try_again_layer\": \"missing-layer\""));
    let round_tripped = Course::from_json(&raw).expect("round-trip");
    assert_eq!(
        round_tripped
            .slide("s-quiz")
            .and_then(|s| s.question.as_ref())
            .and_then(|q| q.try_again_layer.as_deref()),
        Some("missing-layer")
    );
    assert!(errors(&round_tripped).is_empty());
    let warnings: Vec<String> = round_tripped
        .validate()
        .into_iter()
        .filter(|d| d.severity == Severity::Warning)
        .map(|d| d.message)
        .collect();
    assert!(
        warnings
            .iter()
            .any(|m| m.contains("try_again_layer") && m.contains("missing-layer")),
        "expected missing try_again_layer warning, got {warnings:?}"
    );
}

#[test]
fn slide_and_layer_duration_over_24h_is_validation_error() {
    let mut course = Course::from_json(HELLO).expect("hello");
    course.scenes[0].slides[0].duration_ms = 86_400_001;
    let errs = errors(&course);
    assert!(
        errs.iter().any(|e| e.contains("duration_ms")),
        "expected slide duration_ms error, got {errs:?}"
    );

    let mut course = Course::from_json(HELLO).expect("hello");
    let layer: crate::Layer = serde_json::from_value(serde_json::json!({
        "id": "l1",
        "name": "Layer",
        "duration_ms": 86_400_001
    }))
    .expect("layer");
    course.scenes[0].slides[0].layers.push(layer);
    let errs = errors(&course);
    assert!(
        errs.iter().any(|e| e.contains("duration_ms")),
        "expected layer duration_ms error, got {errs:?}"
    );
}

#[test]
fn object_frame_over_100k_px_is_validation_error() {
    let mut course = Course::from_json(HELLO).expect("hello");
    course.scenes[0].slides[0].objects[0].frame.w = 100_001.0;
    let errs = errors(&course);
    assert!(
        errs.iter().any(|e| e.contains("100000")),
        "expected frame width error, got {errs:?}"
    );

    let mut course = Course::from_json(HELLO).expect("hello");
    course.scenes[0].slides[0].objects[0].frame.h = 100_001.0;
    let errs = errors(&course);
    assert!(
        errs.iter().any(|e| e.contains("100000")),
        "expected frame height error, got {errs:?}"
    );
}

#[test]
fn safe_clamp_orders_inverted_bounds_and_handles_non_finite() {
    assert_eq!(crate::safe_clamp(5.0, 0.0, 10.0), 5.0);
    assert_eq!(crate::safe_clamp(-3.0, 0.0, 10.0), 0.0);
    assert_eq!(crate::safe_clamp(500.0, 20_000.4, 20_000.0), 20_000.0);
    assert_eq!(crate::safe_clamp(f32::NAN, 10.0, 2.0), 2.0);
    assert_eq!(crate::safe_clamp(f32::INFINITY, 1.0, 5.0), 1.0);
    assert_eq!(crate::safe_clamp(f32::NAN, f32::NAN, 3.0), 3.0);
    assert_eq!(crate::safe_clamp(1.0, f32::NAN, f32::NAN), 0.0);
    assert_eq!(crate::safe_clamp_ord(5020_i64, 5050, 5000), 5000);
}

#[test]
fn timer_longer_than_owning_timeline_emits_validation_warning() {
    let mut c = timer_meter_course();
    c.scenes[0].slides[0].duration_ms = 5000;
    if let crate::ObjectKind::Timer { duration_ms, .. } = &mut c.scenes[0].slides[0].objects[0].kind
    {
        *duration_ms = 60_000;
    }
    let issues = c.validate();
    assert!(c.is_playable(), "warning must not block playability");
    assert!(
        issues.iter().any(|i| {
            i.severity == crate::Severity::Warning
                && i.message.contains("t1")
                && i.message.contains("60")
                && i.message.contains("5")
        }),
        "expected timer duration warning, got {issues:?}"
    );

    if let crate::ObjectKind::Timer { duration_ms, .. } = &mut c.scenes[0].slides[0].objects[0].kind
    {
        *duration_ms = 5_000;
    }
    let issues_ok = c.validate();
    assert!(
        !issues_ok
            .iter()
            .any(|i| i.severity == crate::Severity::Warning && i.message.contains("t1")),
        "expected no warning when timer fits timeline, got {issues_ok:?}"
    );
}

#[test]
fn course_string_locations_matches_course_strings() {
    let mut c = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    c.masters.push(c.scenes[0].slides[0].clone());
    let mut bank_slide = c.scenes[0].slides[0].clone();
    bank_slide.id = "bank_s1".into();
    c.banks.push(crate::QuestionBank {
        id: "b1".into(),
        title: "Bank 1".into(),
        slides: vec![bank_slide],
    });
    let expected: Vec<crate::Location> = crate::course_strings(&c)
        .into_iter()
        .map(|item| item.location)
        .collect();
    assert_eq!(crate::course_string_locations(&c), expected);
}

#[test]
fn apply_style_to_range_with_base_merges_cleanly_on_off_on() {
    use crate::text::{TextRunPatch, apply_style_to_range_with_base};
    use crate::{Baseline, TextStyle};

    let base = TextStyle::default();
    let plain = "bold+ italic + underline\nsecond line";
    // Start with "bold+ " italic+bold, "italic" bold, " + underline" italic.
    let initial = apply_style_to_range_with_base(
        &[],
        plain,
        (0, 12),
        &TextRunPatch {
            bold: Some(true),
            ..Default::default()
        },
        Some(&base),
    );
    let initial = apply_style_to_range_with_base(
        &initial,
        plain,
        (0, 6),
        &TextRunPatch {
            italic: Some(true),
            ..Default::default()
        },
        Some(&base),
    );
    let initial = apply_style_to_range_with_base(
        &initial,
        plain,
        (12, 24),
        &TextRunPatch {
            italic: Some(true),
            ..Default::default()
        },
        Some(&base),
    );

    // Toggle each style ON -> OFF -> ON on "italic" (6..12) and across two paragraphs (15..31).
    for (range, patch_on, patch_off) in [
        (
            (6, 12),
            TextRunPatch {
                bold: Some(true),
                ..Default::default()
            },
            TextRunPatch {
                bold: Some(false),
                ..Default::default()
            },
        ),
        (
            (6, 12),
            TextRunPatch {
                italic: Some(true),
                ..Default::default()
            },
            TextRunPatch {
                italic: Some(false),
                ..Default::default()
            },
        ),
        (
            (6, 12),
            TextRunPatch {
                underline: Some(true),
                ..Default::default()
            },
            TextRunPatch {
                underline: Some(false),
                ..Default::default()
            },
        ),
        (
            (15, 31),
            TextRunPatch {
                strikethrough: Some(true),
                ..Default::default()
            },
            TextRunPatch {
                strikethrough: Some(false),
                ..Default::default()
            },
        ),
        (
            (15, 31),
            TextRunPatch {
                baseline: Some(Baseline::Superscript),
                ..Default::default()
            },
            TextRunPatch {
                baseline: Some(Baseline::Normal),
                ..Default::default()
            },
        ),
        (
            (15, 31),
            TextRunPatch {
                baseline: Some(Baseline::Subscript),
                ..Default::default()
            },
            TextRunPatch {
                baseline: Some(Baseline::Normal),
                ..Default::default()
            },
        ),
    ] {
        // For bold on (6..12), it starts true, so off -> on; for others, starts false, so on -> off.
        let toggled_once = if patch_on.bold == Some(true) {
            apply_style_to_range_with_base(&initial, plain, range, &patch_off, Some(&base))
        } else {
            apply_style_to_range_with_base(&initial, plain, range, &patch_on, Some(&base))
        };
        let toggled_back = if patch_on.bold == Some(true) {
            apply_style_to_range_with_base(&toggled_once, plain, range, &patch_on, Some(&base))
        } else {
            apply_style_to_range_with_base(&toggled_once, plain, range, &patch_off, Some(&base))
        };
        assert_eq!(
            toggled_back, initial,
            "toggling {patch_on:?} on/off over {range:?} must restore exact runs"
        );
    }
}

#[test]
fn player_settings_show_bar_defaults_true_and_omits_when_true_and_old_json_round_trips() {
    let course = Course::from_json(HELLO).expect("hello course");
    assert!(course.player.show_bar);
    let json = serde_json::to_string(&course).expect("serialize");
    assert!(
        !json.contains("show_bar"),
        "default show_bar=true must be omitted from JSON"
    );
    let round_tripped = Course::from_json(&json).expect("round-trip");
    assert!(round_tripped.player.show_bar);

    let mut off_course = course.clone();
    off_course.player.show_bar = false;
    off_course.scenes[0].slides[0].player = Some(crate::SlidePlayerOverrides {
        show_bar: Some(true),
        ..Default::default()
    });
    let off_json = serde_json::to_string(&off_course).expect("serialize off");
    assert!(off_json.contains("\"show_bar\":false"));
    let off_rt = Course::from_json(&off_json).expect("round-trip off");
    assert!(!off_rt.player.show_bar);
    assert_eq!(
        off_rt.scenes[0].slides[0]
            .player
            .as_ref()
            .and_then(|o| o.show_bar),
        Some(true)
    );
}

#[test]
fn check_course_warns_when_bar_off_and_no_way_forward() {
    let mut course = Course::from_json(HELLO).expect("hello course");
    // Remove all triggers on slide 0 so it has no Next/Jump/Exit trigger.
    course.scenes[0].slides[0].triggers.clear();
    for layer in &mut course.scenes[0].slides[0].layers {
        layer.triggers.clear();
    }
    course.player.show_bar = false;
    let issues = course.validate();
    let title = &course.scenes[0].slides[0].title;
    assert!(
        issues.iter().any(|i| {
            i.severity == Severity::Warning
                && i.message.contains(title)
                && i.message.contains("player bar")
        }),
        "expected warning naming {title:?}, got: {issues:#?}"
    );
}

#[test]
fn check_course_does_not_warn_on_last_slide_or_slide_with_next_trigger() {
    let mut course = Course::from_json(HELLO).expect("hello course");
    course.player.show_bar = false;
    // Clear triggers on all slides, then add a Next trigger only on non-last slides.
    let last_scene_idx = course.scenes.len() - 1;
    let last_slide_idx = course.scenes[last_scene_idx].slides.len() - 1;
    for (si, scene) in course.scenes.iter_mut().enumerate() {
        for (li, slide) in scene.slides.iter_mut().enumerate() {
            slide.triggers.clear();
            for layer in &mut slide.layers {
                layer.triggers.clear();
            }
            if !(si == last_scene_idx && li == last_slide_idx) {
                slide.triggers.push(crate::Trigger {
                    action: crate::Action::JumpToSlide {
                        target: crate::SlideTarget::Next,
                    },
                    when: crate::Event::TimelineEnds { layer: None },
                    condition: None,
                    disabled: false,
                });
            }
        }
    }
    let issues = course.validate();
    assert!(
        !issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains("player bar")),
        "unexpected player bar warning: {issues:#?}"
    );
}

#[test]
fn off_slide_object_warnings_cover_base_layer_master_and_exclusions() {
    use crate::{Color, Issue, ObjectKind, Rect, ScrollBar, ShapeKind, Size};
    let mut course = Course::from_json(HELLO).expect("hello course");
    course.slide_size = Size { w: 640, h: 360 };
    let layer_template = course.scenes[0].slides[1].layers[0].clone();
    let master_template = course.scenes[0].slides[0].clone();
    course.scenes.truncate(1);
    course.scenes[0].slides.truncate(1);
    // Clear existing objects so only our test objects are evaluated.
    course.scenes[0].slides[0].objects.clear();
    course.scenes[0].slides[0].layers.clear();
    course.scenes[0].slides[0].triggers.clear();

    let template = master_template.objects[0].clone();

    let make_shape = |id: &str, frame: Rect, rotation: f32| {
        let mut obj = template.clone();
        obj.id = id.to_owned();
        obj.name = id.to_owned();
        obj.kind = ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: ShapeKind::Rectangle,
            fill: Color("#2F6FEB".to_owned()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: Vec::new(),
        };
        obj.frame = frame;
        obj.rotation = rotation;
        obj.panel = None;
        obj.group = None;
        obj
    };

    // 0: completely outside to the right (warn)
    course.scenes[0].slides[0].objects.push(make_shape(
        "off-right",
        Rect {
            x: 700.0,
            y: 40.0,
            w: 100.0,
            h: 80.0,
        },
        0.0,
    ));
    // 1: completely outside to the left (warn)
    course.scenes[0].slides[0].objects.push(make_shape(
        "off-left",
        Rect {
            x: -100.0,
            y: 40.0,
            w: 100.0,
            h: 80.0,
        },
        0.0,
    ));
    // 2: completely outside above (warn)
    course.scenes[0].slides[0].objects.push(make_shape(
        "off-top",
        Rect {
            x: 40.0,
            y: -120.0,
            w: 100.0,
            h: 80.0,
        },
        0.0,
    ));
    // 3: completely outside below (warn)
    course.scenes[0].slides[0].objects.push(make_shape(
        "off-bottom",
        Rect {
            x: 40.0,
            y: 360.0,
            w: 100.0,
            h: 80.0,
        },
        0.0,
    ));
    // 4: partially overlapping left edge (0 warnings)
    course.scenes[0].slides[0].objects.push(make_shape(
        "partial-edge",
        Rect {
            x: -64.0,
            y: 40.0,
            w: 281.6,
            h: 80.0,
        },
        0.0,
    ));
    // 5: Audio completely outside (0 warnings)
    let mut audio = make_shape(
        "off-audio",
        Rect {
            x: -500.0,
            y: -500.0,
            w: 40.0,
            h: 40.0,
        },
        0.0,
    );
    audio.kind = ObjectKind::Audio {
        src: "media/welcome.mp3".to_owned(),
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
    };
    course.scenes[0].slides[0].objects.push(audio);
    // 6: ScrollPanel on slide + 7: ScrollPanel child completely outside (0 warnings)
    let mut panel = make_shape(
        "scroll-panel",
        Rect {
            x: 20.0,
            y: 20.0,
            w: 200.0,
            h: 200.0,
        },
        0.0,
    );
    panel.kind = ObjectKind::ScrollPanel {
        content_height: 1200.0,
        bar: ScrollBar::Visible,
    };
    course.scenes[0].slides[0].objects.push(panel);
    let mut panel_child = make_shape(
        "panel-child",
        Rect {
            x: 30.0,
            y: 900.0,
            w: 150.0,
            h: 40.0,
        },
        0.0,
    );
    panel_child.panel = Some("scroll-panel".to_owned());
    course.scenes[0].slides[0].objects.push(panel_child);
    // 8: unrotated frame is outside [-18, -6] x [100, 200], but rotated 45 deg
    // its AABB reaches x > 0 so it touches the slide (0 warnings)
    course.scenes[0].slides[0].objects.push(make_shape(
        "rotated-touches",
        Rect {
            x: -18.0,
            y: 100.0,
            w: 12.0,
            h: 100.0,
        },
        45.0,
    ));
    // 9: rotated object still completely outside (warn)
    course.scenes[0].slides[0].objects.push(make_shape(
        "rotated-outside",
        Rect {
            x: -200.0,
            y: 100.0,
            w: 40.0,
            h: 40.0,
        },
        45.0,
    ));

    // Layer object completely outside (warn)
    let mut layer = layer_template;
    layer.id = "layer-off".to_owned();
    layer.name = "Layer".to_owned();
    layer.objects = vec![make_shape(
        "layer-off-obj",
        Rect {
            x: 800.0,
            y: 40.0,
            w: 80.0,
            h: 60.0,
        },
        0.0,
    )];
    layer.triggers.clear();
    course.scenes[0].slides[0].layers.push(layer);

    // Master object completely outside (warn)
    let mut master = master_template;
    master.id = "m-test".to_owned();
    master.title = "Master".to_owned();
    master.objects = vec![make_shape(
        "master-off-obj",
        Rect {
            x: 800.0,
            y: 40.0,
            w: 80.0,
            h: 60.0,
        },
        0.0,
    )];
    master.triggers.clear();
    master.layers.clear();
    master.question = None;
    master.draw = None;
    master.master = None;
    course.masters.push(master);

    let issues = course.validate();
    let off_slide: Vec<&Issue> = issues
        .iter()
        .filter(|i| i.severity == Severity::Note)
        .collect();
    assert_eq!(
        off_slide.len(),
        2,
        "one note per slide and master: {off_slide:#?}"
    );
    let paths: Vec<&str> = off_slide.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        paths,
        vec!["/scenes/0/slides/0", "/masters/0"],
        "unexpected off-slide notes: {off_slide:#?}"
    );
    assert_eq!(
        off_slide[0].objects,
        vec![
            "off-right",
            "off-left",
            "off-top",
            "off-bottom",
            "rotated-outside",
            "layer-off-obj",
        ]
    );
    assert_eq!(off_slide[1].objects, vec!["master-off-obj"]);
}

#[test]
fn all_bundled_examples_emit_zero_off_slide_warnings() {
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in [
        "hello-course",
        "showcase",
        "reference-course",
        "rich-states",
        "healthy-habits",
    ] {
        let path = examples.join(name).join("course.json");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        let course =
            Course::from_json(&text).unwrap_or_else(|e| panic!("failed to parse {name}: {e}"));
        let off_slide: Vec<_> = course
            .validate()
            .into_iter()
            .filter(|i| i.severity == Severity::Note)
            .collect();
        assert!(
            off_slide.is_empty(),
            "{name} emitted unexpected off-slide notes: {off_slide:#?}"
        );
    }
}

/// U-04: `Course::first_error()` must match `Course::validate().into_iter().find(Error)`
/// identically across valid courses, warning-only courses, and a broad matrix of invalid courses.
#[test]
fn u04_first_error_matches_validate_across_valid_and_invalid_courses() {
    let assert_parity = |label: &str, course: &Course, expect_playable: bool| {
        let full_first = course
            .validate()
            .into_iter()
            .find(|i| i.severity == Severity::Error);
        let fast_first = course.first_error();
        assert_eq!(
            fast_first, full_first,
            "first_error mismatch for case {label}"
        );
        assert_eq!(
            course.is_playable(),
            expect_playable,
            "is_playable mismatch for case {label} (error: {fast_first:?})"
        );
        assert_eq!(
            course.is_playable(),
            full_first.is_none(),
            "is_playable disagrees with validate for case {label}"
        );
    };

    // Valid bundled examples
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in [
        "hello-course",
        "reference-course",
        "showcase",
        "rich-states",
        "healthy-habits",
    ] {
        let text = std::fs::read_to_string(examples.join(name).join("course.json")).unwrap();
        let course = Course::from_json(&text).unwrap();
        assert_parity(name, &course, true);
    }

    let hello = Course::from_json(HELLO).unwrap();

    // Warnings-only courses (unknown chrome string, unsupported script, missing master, off-slide)
    {
        let mut c = hello.clone();
        c.strings.insert("not_a_real_key".into(), "oops".into());
        c.theme.font = "NotARealFont".into();
        c.scenes[0].slides[0].title = "مرحبا العالم".into();
        c.scenes[0].slides[0].master = Some("missing-master".into());
        assert!(
            c.validate().iter().any(|i| i.severity == Severity::Warning),
            "expected warnings-only course to emit warnings"
        );
        assert_parity("warnings_only", &c, true);
    }

    // Warnings preceding an error (first_error must skip warnings and find the exact error)
    {
        let mut c = hello.clone();
        c.strings.insert("unknown_chrome".into(), "x".into());
        c.scenes[0].slides[0].title = "مرحبا".into();
        c.scenes[0].slides[0].objects[0].frame.w = -10.0;
        assert_parity("warnings_then_error", &c, false);
    }

    // Invalid matrix
    type CourseMutator = fn(&mut Course);
    let invalid_cases: Vec<(&str, CourseMutator)> = vec![
        ("bad_schema_version", |c| {
            c.schema_version = 99;
        }),
        ("bad_course_id", |c| {
            c.id = "bad id!".into();
        }),
        ("duplicate_slide_id", |c| {
            let first_id = c.scenes[0].slides[0].id.clone();
            c.scenes[0].slides[1].id = first_id;
        }),
        ("bad_theme_color", |c| {
            c.theme.accent = crate::Color("not-hex".into());
        }),
        ("bad_object_color", |c| {
            c.scenes[0].slides[0].background = Some(crate::Color("#12345".into()));
        }),
        ("bad_frame_nan", |c| {
            c.scenes[0].slides[0].objects[0].frame.x = f32::NAN;
        }),
        ("bad_frame_negative", |c| {
            c.scenes[0].slides[0].objects[0].frame.h = -1.0;
        }),
        ("bad_frame_zero_scroll_panel", |c| {
            c.scenes[0].slides[0].objects[0].frame.w = 0.0;
            c.scenes[0].slides[0].objects[0].frame.h = 100.0;
            c.scenes[0].slides[0].objects[0].kind = crate::ObjectKind::ScrollPanel {
                content_height: 10.0,
                bar: crate::ScrollBar::Visible,
            };
        }),
        ("invalid_jump_target", |c| {
            c.scenes[0].slides[0].triggers.push(Trigger {
                when: Event::TimelineStarts { layer: None },
                action: crate::Action::JumpToSlide {
                    target: crate::SlideTarget::Id("ghost-slide".into()),
                },
                condition: None,
                disabled: false,
            });
        }),
        ("invalid_variable_ref", |c| {
            c.scenes[0].slides[0].triggers.push(Trigger {
                when: Event::VariableChanges {
                    variable: "missing_var".into(),
                },
                action: crate::Action::PauseTimeline { timeline: None },
                condition: None,
                disabled: false,
            });
        }),
        ("bad_condition_depth", |c| {
            let mut cond = crate::Condition::Compare {
                variable: "tabs_seen".into(),
                op: crate::CmpOp::Eq,
                value: crate::Value::Number(1.0).into(),
            };
            for _ in 0..40 {
                cond = crate::Condition::Not(Box::new(cond));
            }
            c.scenes[0].slides[1].triggers[0].condition = Some(cond);
        }),
        ("bad_master_trigger", |c| {
            let mut master = c.scenes[0].slides[0].clone();
            master.id = "m-bad".into();
            master.title = "Bad Master".into();
            master.layers.clear();
            master.question = None;
            master.triggers[0] = Trigger {
                action: crate::Action::PauseTimeline { timeline: None },
                when: Event::Click {
                    object: "nope".into(),
                },
                condition: None,
                disabled: false,
            };
            c.masters.push(master);
        }),
        ("bad_master_object_frame", |c| {
            let mut master = c.scenes[0].slides[0].clone();
            master.id = "m-frame".into();
            master.title = "Frame Master".into();
            master.triggers.clear();
            master.layers.clear();
            master.question = None;
            master.objects[0].frame.w = f32::INFINITY;
            c.masters.push(master);
        }),
        ("bad_bank_draw_missing_bank", |c| {
            c.scenes[0].slides[0].draw = Some(crate::BankDraw {
                bank: "no-bank".into(),
                count: 1,
                ..crate::BankDraw::default()
            });
        }),
        ("bad_bank_draw_count_exceeds", |c| {
            let mut q_slide = c.slide("s-quiz").unwrap().clone();
            q_slide.id = "b-q1".into();
            c.banks.push(crate::QuestionBank {
                id: "bank-1".into(),
                title: "Bank 1".into(),
                slides: vec![q_slide],
            });
            c.scenes[0].slides[0].draw = Some(crate::BankDraw {
                bank: "bank-1".into(),
                count: 2,
                ..crate::BankDraw::default()
            });
        }),
        ("bad_quiz_passing_percent", |c| {
            c.quiz = Some(crate::QuizSettings {
                passing_percent: 120,
                ..crate::QuizSettings::default()
            });
        }),
        ("bad_quiz_question_choices", |c| {
            let q = c.slide_mut("s-quiz").unwrap().question.as_mut().unwrap();
            q.choices[0].correct = true;
        }),
    ];

    for (label, mutate_fn) in invalid_cases {
        let mut c = hello.clone();
        mutate_fn(&mut c);
        assert_parity(label, &c, false);
    }
}

/// U-04: `Course::validate_slide_errors()` catches the exact same error (path + message)
/// as `Course::first_error()` for single-slide mutations across scene slides, masters,
/// bank slides, and templates.
#[test]
fn u04_validate_slide_errors_matches_full_validate_for_slide_mutations() {
    let hello = Course::from_json(HELLO).unwrap();

    // Valid slide (even with warnings-only) returns None
    {
        let mut c = hello.clone();
        c.scenes[0].slides[0].title = "مرحبا العالم".into();
        assert_eq!(
            c.validate_slide_errors(&c.scenes[0].slides[0], "/scenes/0/slides/0"),
            None
        );
    }

    // Scene slide mutations
    type CourseMutator = fn(&mut Course);
    let scene_mutations: Vec<(&str, usize, CourseMutator)> = vec![
        ("bad_object_frame", 0, |c| {
            c.scenes[0].slides[0].objects[0].frame.w = f32::NAN;
        }),
        ("bad_object_color", 0, |c| {
            if let crate::ObjectKind::Text { style, .. } =
                &mut c.scenes[0].slides[0].objects[0].kind
            {
                style.color = crate::Color("invalid".into());
            }
        }),
        ("invalid_jump_target", 0, |c| {
            c.scenes[0].slides[0].triggers.push(Trigger {
                when: Event::TimelineStarts { layer: None },
                action: crate::Action::JumpToSlide {
                    target: crate::SlideTarget::Id("does-not-exist".into()),
                },
                condition: None,
                disabled: false,
            });
        }),
        ("invalid_trigger_variable", 1, |c| {
            c.scenes[0].slides[1].triggers[0].action = crate::Action::SetVariable {
                variable: "nonexistent_var".into(),
                op: crate::VarOp::Assign,
                value: Some(crate::Value::Number(1.0).into()),
            };
        }),
        ("bad_slide_next_requires", 0, |c| {
            c.scenes[0].slides[0].player = Some(crate::SlidePlayerOverrides {
                next_requires: Some(crate::NextRequirement::Variable {
                    name: "tabs_seen".into(),
                }),
                ..Default::default()
            });
        }),
        ("bad_slide_draw", 0, |c| {
            c.scenes[0].slides[0].draw = Some(crate::BankDraw {
                bank: "missing-bank".into(),
                count: 1,
                ..crate::BankDraw::default()
            });
        }),
    ];

    for (label, slide_idx, mutate_fn) in scene_mutations {
        let mut c = hello.clone();
        mutate_fn(&mut c);
        let prefix = format!("/scenes/0/slides/{slide_idx}");
        let expected = c.first_error();
        assert!(expected.is_some(), "expected an error for {label}");
        let actual = c.validate_slide_errors(&c.scenes[0].slides[slide_idx], &prefix);
        assert_eq!(
            actual, expected,
            "validate_slide_errors mismatch for scene slide case {label}"
        );
    }

    // Master slide mutation (including master label prefix on object errors)
    {
        let mut c = hello.clone();
        let mut master = c.scenes[0].slides[0].clone();
        master.id = "m-custom".into();
        master.title = "Custom Master".into();
        master.triggers.clear();
        master.layers.clear();
        master.question = None;
        master.objects[0].frame.h = -5.0;
        c.masters.push(master);
        let expected = c.first_error();
        assert!(expected.is_some());
        let actual = c.validate_slide_errors(&c.masters[0], "/masters/0");
        assert_eq!(actual, expected, "master validate_slide_errors mismatch");
    }

    // Bank slide mutation (missing question)
    {
        let mut c = hello.clone();
        let mut b_slide = c.scenes[0].slides[0].clone();
        b_slide.id = "b-no-q".into();
        b_slide.question = None;
        c.banks.push(crate::QuestionBank {
            id: "bank-a".into(),
            title: "Bank A".into(),
            slides: vec![b_slide],
        });
        let expected = c.first_error();
        assert!(expected.is_some());
        let actual = c.validate_slide_errors(&c.banks[0].slides[0], "/banks/0/slides/0");
        assert_eq!(
            actual, expected,
            "bank slide validate_slide_errors mismatch"
        );
    }

    // Template slide mutation (draw not allowed)
    {
        let mut c = hello.clone();
        let mut tmpl = c.scenes[0].slides[0].clone();
        tmpl.id = "t-bad".into();
        tmpl.draw = Some(crate::BankDraw {
            bank: "any".into(),
            count: 1,
            ..crate::BankDraw::default()
        });
        c.templates.push(tmpl);
        let expected = c.first_error();
        assert!(expected.is_some());
        let actual = c.validate_slide_errors(&c.templates[0], "/templates/0");
        assert_eq!(actual, expected, "template validate_slide_errors mismatch");
    }
}

fn r1_01_comprehensive_media_course() -> Course {
    let json = r##"{
        "schema_version": 1,
        "id": "r1-01-course",
        "title": "R1-01 Media Course",
        "slide_size": { "w": 1280, "h": 720 },
        "fonts": [
            { "family": "Lato", "style": "regular", "src": "fonts/lato.ttf" },
            { "family": "   ", "style": "bold", "src": "fonts/unnamed.ttf" },
            { "family": "EmptySrc", "style": "italic", "src": "" }
        ],
        "background_audio": { "src": "bgm.mp3" },
        "player": { "logo": "logo.png" },
        "resources": [
            { "id": "res-file", "title": "Handout", "target": { "kind": "file", "src": "handout.pdf" } },
            { "id": "res-url", "title": "Docs", "target": { "kind": "url", "url": "https://example.com" } }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide One",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "obj-img",
                        "name": "Hero",
                        "kind": { "type": "image", "src": "hero.png", "alt": "Hero" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "obj-lot",
                        "name": "Anim",
                        "kind": { "type": "lottie", "src": "anim.json" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "obj-aud",
                        "name": "Voice",
                        "kind": { "type": "audio", "src": "voice.mp3", "captions": "voice.vtt" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                    },
                    {
                        "id": "obj-vid",
                        "name": "Clip",
                        "kind": {
                            "type": "video",
                            "src": "clip.mp4",
                            "captions": "clip.vtt",
                            "poster": "clip-poster.png"
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                    },
                    {
                        "id": "obj-shp",
                        "name": "ShapePic",
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#ffffff",
                            "fill_style": { "type": "picture", "src": "shape-fill.png" }
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "obj-btn",
                        "name": "BtnPic",
                        "kind": {
                            "type": "button",
                            "label": "Go",
                            "fill_style": { "type": "picture", "src": "btn-fill.png" }
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 44.0 }
                    },
                    {
                        "id": "obj-path",
                        "name": "PathPic",
                        "kind": {
                            "type": "path",
                            "points": [
                                { "x": 0.0, "y": 0.0 },
                                { "x": 1.0, "y": 0.0 },
                                { "x": 0.5, "y": 1.0 }
                            ],
                            "closed": true,
                            "fill": "#ffffff",
                            "fill_style": { "type": "picture", "src": "path-fill.png" },
                            "outline": { "color": "#000000", "width": 1.0 }
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "obj-web",
                        "name": "DemoWeb",
                        "kind": {
                            "type": "web",
                            "source": { "type": "folder", "path": "web/demo", "entry": "index.html" }
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0 }
                    },
                    {
                        "id": "obj-st",
                        "name": "Stateful",
                        "kind": { "type": "image", "src": "base-state.png", "alt": "" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 },
                        "states": [{
                            "name": "hover",
                            "src": "state-img.png",
                            "fill_style": { "type": "picture", "src": "state-fill.png" },
                            "extras": [
                                {
                                    "id": "ex-img",
                                    "kind": { "type": "image", "src": "extra-img.png" },
                                    "frame": { "x": 0.0, "y": 0.0, "w": 24.0, "h": 24.0 }
                                },
                                {
                                    "id": "ex-shp",
                                    "kind": {
                                        "type": "shape",
                                        "shape": "ellipse",
                                        "fill": "#ffffff",
                                        "fill_style": { "type": "picture", "src": "extra-shape-fill.png" }
                                    },
                                    "frame": { "x": 0.0, "y": 0.0, "w": 24.0, "h": 24.0 }
                                },
                                {
                                    "id": "ex-path",
                                    "kind": {
                                        "type": "path",
                                        "points": [
                                            { "x": 0.0, "y": 0.0 },
                                            { "x": 1.0, "y": 0.0 },
                                            { "x": 0.5, "y": 1.0 }
                                        ],
                                        "closed": true,
                                        "fill": "#ffffff",
                                        "fill_style": { "type": "picture", "src": "extra-path-fill.png" },
                                        "outline": { "color": "#000000", "width": 1.0 }
                                    },
                                    "frame": { "x": 0.0, "y": 0.0, "w": 24.0, "h": 24.0 }
                                },
                                {
                                    "id": "ex-txt",
                                    "kind": { "type": "text", "text": "Caption" },
                                    "frame": { "x": 0.0, "y": 0.0, "w": 60.0, "h": 20.0 }
                                }
                            ]
                        }]
                    }
                ],
                "layers": [{
                    "id": "l1",
                    "name": "Layer One",
                    "objects": [{
                        "id": "l-img",
                        "name": "LayerPic",
                        "kind": { "type": "image", "src": "layer-pic.png", "alt": "" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 80.0 }
                    }]
                }]
            }]
        }],
        "masters": [{
            "id": "m1",
            "title": "Main Master",
            "duration_ms": 5000,
            "objects": [{
                "id": "m-img",
                "name": "MasterBg",
                "kind": { "type": "image", "src": "master-base.png", "alt": "" },
                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
            }],
            "layers": [{
                "id": "ml1",
                "name": "Master Overlay",
                "objects": [{
                    "id": "ml-img",
                    "name": "MasterBadge",
                    "kind": { "type": "image", "src": "master-layer.png", "alt": "" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
                }]
            }]
        }],
        "templates": [{
            "id": "t1",
            "title": "Card Template",
            "duration_ms": 5000,
            "objects": [{
                "id": "t-img",
                "name": "TemplateHero",
                "kind": { "type": "image", "src": "template-pic.png", "alt": "" },
                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
            }]
        }],
        "banks": [{
            "id": "b1",
            "title": "Quiz Bank",
            "slides": [{
                "id": "bs1",
                "title": "Bank Q1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "b-img",
                    "name": "BankPic",
                    "kind": { "type": "image", "src": "bank-base.png", "alt": "" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                }],
                "layers": [{
                    "id": "bl1",
                    "name": "Feedback",
                    "objects": [{
                        "id": "bl-img",
                        "name": "BankLayerPic",
                        "kind": { "type": "image", "src": "bank-layer.png", "alt": "" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 50.0, "h": 50.0 }
                    }]
                }]
            }]
        }]
    }"##;
    Course::from_json(json).expect("valid R1-01 test course")
}

#[test]
fn r1_01_media_references_golden_and_visitors() {
    let course = r1_01_comprehensive_media_course();
    let refs = crate::media_references(&course);

    let m =
        |src: &str, place: &str, slide: Option<&str>, object: Option<&str>| crate::MediaReference {
            src: src.to_owned(),
            place: place.to_owned(),
            slide: slide.map(str::to_owned),
            object: object.map(str::to_owned),
        };

    let expected = vec![
        m("fonts/lato.ttf", "Fonts › Lato", None, None),
        m("fonts/unnamed.ttf", "Fonts › fonts/unnamed.ttf", None, None),
        m("bgm.mp3", "Course › Background audio", None, None),
        m("logo.png", "Course › Player logo", None, None),
        m("handout.pdf", "Resources › Handout", None, None),
        m("hero.png", "Slide 1 › Hero", Some("s1"), Some("obj-img")),
        m("anim.json", "Slide 1 › Anim", Some("s1"), Some("obj-lot")),
        m("voice.mp3", "Slide 1 › Voice", Some("s1"), Some("obj-aud")),
        m("voice.vtt", "Slide 1 › Voice", Some("s1"), Some("obj-aud")),
        m("clip.mp4", "Slide 1 › Clip", Some("s1"), Some("obj-vid")),
        m("clip.vtt", "Slide 1 › Clip", Some("s1"), Some("obj-vid")),
        m(
            "clip-poster.png",
            "Slide 1 › Clip",
            Some("s1"),
            Some("obj-vid"),
        ),
        m(
            "shape-fill.png",
            "Slide 1 › ShapePic",
            Some("s1"),
            Some("obj-shp"),
        ),
        m(
            "btn-fill.png",
            "Slide 1 › BtnPic",
            Some("s1"),
            Some("obj-btn"),
        ),
        m(
            "path-fill.png",
            "Slide 1 › PathPic",
            Some("s1"),
            Some("obj-path"),
        ),
        m(
            "web/demo/",
            "Slide 1 › DemoWeb",
            Some("s1"),
            Some("obj-web"),
        ),
        m(
            "base-state.png",
            "Slide 1 › Stateful",
            Some("s1"),
            Some("obj-st"),
        ),
        m(
            "state-img.png",
            "Slide 1 › Stateful › State \"hover\"",
            Some("s1"),
            Some("obj-st"),
        ),
        m(
            "state-fill.png",
            "Slide 1 › Stateful › State \"hover\"",
            Some("s1"),
            Some("obj-st"),
        ),
        m(
            "extra-img.png",
            "Slide 1 › Stateful › State \"hover\"",
            Some("s1"),
            Some("obj-st"),
        ),
        m(
            "extra-shape-fill.png",
            "Slide 1 › Stateful › State \"hover\"",
            Some("s1"),
            Some("obj-st"),
        ),
        m(
            "extra-path-fill.png",
            "Slide 1 › Stateful › State \"hover\"",
            Some("s1"),
            Some("obj-st"),
        ),
        m(
            "layer-pic.png",
            "Slide 1 › Layer \"Layer One\" › LayerPic",
            Some("s1"),
            Some("l-img"),
        ),
        m(
            "master-base.png",
            "Master \"Main Master\" › MasterBg",
            Some("m1"),
            Some("m-img"),
        ),
        m(
            "master-layer.png",
            "Master \"Main Master\" › Layer \"Master Overlay\" › MasterBadge",
            Some("m1"),
            Some("ml-img"),
        ),
        m(
            "template-pic.png",
            "Template \"Card Template\" › TemplateHero",
            Some("t1"),
            Some("t-img"),
        ),
        m(
            "bank-base.png",
            "Bank \"Quiz Bank\" › BankPic",
            Some("bs1"),
            Some("b-img"),
        ),
        m(
            "bank-layer.png",
            "Bank \"Quiz Bank\" › Layer \"Feedback\" › BankLayerPic",
            Some("bs1"),
            Some("bl-img"),
        ),
    ];

    assert_eq!(refs, expected);
}

#[test]
fn r1_01_visit_media_scopes_and_roles() {
    use crate::{
        MediaOwner, MediaRole, MediaScope, SlideContainer, visit_course_media, visit_object_media,
        visit_slide_media,
    };

    let course = r1_01_comprehensive_media_course();

    // AllIncludingTemplates includes template refs and empty-src font slot.
    let mut all_srcs = Vec::new();
    visit_course_media(&course, MediaScope::AllIncludingTemplates, &mut |r| {
        all_srcs.push((r.src.to_owned(), r.role, r.web_entry.map(str::to_owned)));
    });
    assert!(
        all_srcs
            .iter()
            .any(|(src, role, _)| src == "template-pic.png" && *role == MediaRole::Image),
        "AllIncludingTemplates must include template media"
    );
    assert!(
        all_srcs
            .iter()
            .any(|(src, role, _)| src.is_empty() && *role == MediaRole::Font),
        "visitor must emit populated empty-src slots"
    );
    assert!(
        all_srcs.iter().any(|(src, role, entry)| {
            src == "web/demo"
                && *role == MediaRole::WebFolder
                && entry.as_deref() == Some("index.html")
        }),
        "WebFolder must carry folder path and web_entry"
    );

    // Publishable excludes templates while keeping scenes, masters, banks, and course-level refs.
    let mut pub_srcs = Vec::new();
    visit_course_media(&course, MediaScope::Publishable, &mut |r| {
        pub_srcs.push(r.src.to_owned());
    });
    assert!(
        !pub_srcs.iter().any(|src| src == "template-pic.png"),
        "Publishable must exclude templates"
    );
    assert!(pub_srcs.iter().any(|src| src == "hero.png"));
    assert!(pub_srcs.iter().any(|src| src == "master-base.png"));
    assert!(pub_srcs.iter().any(|src| src == "bank-base.png"));
    assert!(pub_srcs.iter().any(|src| src == "bgm.mp3"));

    // visit_slide_media visits base and layer objects with SlideContainer::Detached and slide: Some(slide).
    let slide = &course.scenes[0].slides[0];
    let mut slide_seen = Vec::new();
    visit_slide_media(slide, &mut |r| match r.owner {
        MediaOwner::Object {
            container,
            slide: owner_slide,
            layer,
            object,
            state_name,
        } => {
            assert_eq!(container, SlideContainer::Detached);
            assert_eq!(owner_slide, Some(slide));
            slide_seen.push((
                r.src.to_owned(),
                layer.map(|l| l.id.clone()),
                object.id.clone(),
                state_name.map(str::to_owned),
            ));
        }
        other => panic!("unexpected non-object owner from visit_slide_media: {other:?}"),
    });
    assert!(
        slide_seen
            .iter()
            .any(|(src, layer, obj, st)| src == "hero.png"
                && layer.is_none()
                && obj == "obj-img"
                && st.is_none())
    );
    assert!(
        slide_seen
            .iter()
            .any(|(src, layer, obj, st)| src == "layer-pic.png"
                && layer.as_deref() == Some("l1")
                && obj == "l-img"
                && st.is_none())
    );
    assert!(
        slide_seen
            .iter()
            .any(|(src, layer, obj, st)| src == "extra-path-fill.png"
                && layer.is_none()
                && obj == "obj-st"
                && st.as_deref() == Some("hover"))
    );

    // visit_object_media visits the object and its states/extras with SlideContainer::Detached and slide: None.
    let stateful_obj = slide
        .objects
        .iter()
        .find(|o| o.id == "obj-st")
        .expect("stateful object");
    let mut obj_seen = Vec::new();
    visit_object_media(stateful_obj, &mut |r| match r.owner {
        MediaOwner::Object {
            container,
            slide: owner_slide,
            layer,
            object,
            state_name,
        } => {
            assert_eq!(container, SlideContainer::Detached);
            assert!(owner_slide.is_none());
            assert!(layer.is_none());
            assert_eq!(object.id, "obj-st");
            obj_seen.push((r.src.to_owned(), r.role, state_name.map(str::to_owned)));
        }
        other => panic!("unexpected non-object owner from visit_object_media: {other:?}"),
    });
    assert_eq!(
        obj_seen,
        vec![
            ("base-state.png".into(), MediaRole::Image, None),
            (
                "state-img.png".into(),
                MediaRole::StateImage,
                Some("hover".into())
            ),
            (
                "state-fill.png".into(),
                MediaRole::PictureFill,
                Some("hover".into())
            ),
            (
                "extra-img.png".into(),
                MediaRole::StateExtraImage,
                Some("hover".into())
            ),
            (
                "extra-shape-fill.png".into(),
                MediaRole::StateExtraImage,
                Some("hover".into())
            ),
            (
                "extra-path-fill.png".into(),
                MediaRole::StateExtraImage,
                Some("hover".into())
            ),
        ]
    );

    // Exhaustive check of MediaRole::is_player_image and MediaRole::is_player_fetched.
    let roles = [
        (MediaRole::Image, true, true),
        (MediaRole::PictureFill, true, true),
        (MediaRole::StateImage, true, true),
        (MediaRole::StateExtraImage, true, true),
        (MediaRole::VideoPoster, true, true),
        (MediaRole::Lottie, false, true),
        (MediaRole::Caption, false, true),
        (MediaRole::Audio, false, false),
        (MediaRole::Video, false, false),
        (MediaRole::WebFolder, false, false),
        (MediaRole::Font, false, false),
        (MediaRole::BackgroundAudio, false, false),
        (MediaRole::PlayerLogo, false, false),
        (MediaRole::PlayerCover, false, false),
        (MediaRole::PlayerBackdrop, false, false),
        (MediaRole::ResourceFile, false, false),
        (MediaRole::CursorPicture, true, true),
        (MediaRole::ChoicePicture, true, true),
    ];
    for (role, expect_image, expect_fetched) in roles {
        // Exhaustive match ensures a compile error if a new MediaRole variant is added without updating this test.
        match role {
            MediaRole::Image
            | MediaRole::PictureFill
            | MediaRole::StateImage
            | MediaRole::StateExtraImage
            | MediaRole::VideoPoster
            | MediaRole::Lottie
            | MediaRole::Audio
            | MediaRole::Video
            | MediaRole::Caption
            | MediaRole::WebFolder
            | MediaRole::Font
            | MediaRole::BackgroundAudio
            | MediaRole::PlayerLogo
            | MediaRole::PlayerCover
            | MediaRole::PlayerBackdrop
            | MediaRole::ResourceFile
            | MediaRole::CursorPicture
            | MediaRole::ChoicePicture => {}
        }
        assert_eq!(
            role.is_player_image(),
            expect_image,
            "is_player_image mismatch for {role:?}"
        );
        assert_eq!(
            role.is_player_fetched(),
            expect_fetched,
            "is_player_fetched mismatch for {role:?}"
        );
    }
}

#[test]
fn m37_golden_course_json_roundtrip() {
    fn fnv1a64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    const SHOWCASE: &str = include_str!("../../../examples/showcase/course.json");
    let expected: [(&str, usize, u64); 2] = [
        ("hello-course", 19_888, 0x6819_e385_e25b_2c1d),
        ("showcase", 92_522, 0x6f5c_2ed0_e4bd_8a69),
    ];

    let mut actual = Vec::new();
    for (name, raw) in [("hello-course", HELLO), ("showcase", SHOWCASE)] {
        let course = Course::from_json(raw).expect("parse example course");
        let first = course.to_json().expect("canonical serialize");
        let reparsed = Course::from_json(&first).expect("reparse canonical course");
        let second = reparsed.to_json().expect("second serialize");

        assert_eq!(
            first, second,
            "{name}: second round-trip must be byte-identical"
        );
        assert_eq!(course, reparsed, "{name}: model must round-trip cleanly");
        assert!(
            !first.contains("\"point_text\""),
            "{name}: pre-M37 course must not emit point_text"
        );
        assert!(
            !first.contains("\"groups\""),
            "{name}: pre-M37 course must not emit groups"
        );

        let bytes = first.as_bytes();
        actual.push((name, bytes.len(), fnv1a64(bytes)));
    }

    assert_eq!(
        actual.as_slice(),
        &expected,
        "canonical course.json changed: {actual:#x?}"
    );
}

#[test]
fn pt_01_old_course_json_defaults_point_text_false_and_roundtrips() {
    fn fnv1a64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    fn check_objects(objects: &[crate::Object], count: &mut usize) {
        for obj in objects {
            if let crate::ObjectKind::Text { point_text, .. } = &obj.kind {
                assert!(
                    !point_text,
                    "pre-M37 ObjectKind::Text '{}' must default point_text to false",
                    obj.id
                );
                *count += 1;
            }
            for state in &obj.states {
                for extra in &state.extras {
                    if let crate::StateExtraKind::Text { point_text, .. } = &extra.kind {
                        assert!(
                            !point_text,
                            "pre-M37 StateExtraKind::Text '{}/{}' must default point_text to false",
                            obj.id, extra.id
                        );
                    }
                }
            }
        }
    }

    fn check_slide(slide: &crate::Slide, count: &mut usize) {
        check_objects(&slide.objects, count);
        for layer in &slide.layers {
            check_objects(&layer.objects, count);
        }
    }

    const SHOWCASE: &str = include_str!("../../../examples/showcase/course.json");
    let expected: [(&str, &str, usize, u64); 2] = [
        ("hello-course", HELLO, 19_888, 0x6819_e385_e25b_2c1d),
        ("showcase", SHOWCASE, 92_522, 0x6f5c_2ed0_e4bd_8a69),
    ];

    for (name, raw, expected_len, expected_hash) in expected {
        let course = Course::from_json(raw).expect("parse example course");
        let mut text_count = 0usize;
        for scene in &course.scenes {
            for slide in &scene.slides {
                check_slide(slide, &mut text_count);
            }
        }
        for slide in &course.masters {
            check_slide(slide, &mut text_count);
        }
        for slide in &course.templates {
            check_slide(slide, &mut text_count);
        }
        for bank in &course.banks {
            for slide in &bank.slides {
                check_slide(slide, &mut text_count);
            }
        }
        assert!(text_count > 0, "{name}: expected at least one Text object");

        let serialized = course.to_json().expect("serialize example course");
        assert!(
            !serialized.contains("\"point_text\""),
            "{name}: pre-M37 course must not emit point_text key"
        );
        let bytes = serialized.as_bytes();
        assert_eq!(
            (bytes.len(), fnv1a64(bytes)),
            (expected_len, expected_hash),
            "{name}: re-serialization must match m37_golden_course_json_roundtrip byte-for-byte"
        );
    }
}

#[test]
fn pt_01_point_text_true_roundtrips() {
    let mut course = Course::from_json(HELLO).expect("parse hello course");
    let slide = &mut course.scenes[0].slides[0];

    let mut point_obj = slide.objects[0].clone();
    point_obj.id = "pt-text".into();
    point_obj.kind = crate::ObjectKind::Text {
        fill: None,
        text: "Point text".into(),
        style: crate::TextStyle {
            wrap: false,
            ..crate::TextStyle::default()
        },
        runs: Vec::new(),
        paragraphs: Vec::new(),
        autofit: crate::Autofit::None,
        text_style: None,
        outline: None,
        point_text: true,
    };
    point_obj.states.push(crate::StateDef {
        name: "hover".into(),
        fill: None,
        text: None,
        description: None,
        src: None,
        fill_style: None,
        clear_fill_style: false,
        outline: None,
        clear_outline: false,
        text_style: None,
        runs: None,
        paragraphs: None,
        autofit: None,
        opacity: None,
        shadow: None,
        clear_shadow: false,
        glow: None,
        clear_glow: false,
        crop: None,
        clear_crop: false,
        image_shape: None,
        clear_image_shape: false,
        rotation: None,
        flip_h: None,
        flip_v: None,
        scale: None,
        frame: None,
        extras: vec![
            crate::StateExtra {
                id: "extra-pt".into(),
                name: String::new(),
                kind: crate::StateExtraKind::Text {
                    text: "Extra point".into(),
                    style: crate::TextStyle {
                        wrap: false,
                        ..crate::TextStyle::default()
                    },
                    runs: Vec::new(),
                    paragraphs: Vec::new(),
                    autofit: crate::Autofit::None,
                    outline: None,
                    point_text: true,
                },
                frame: crate::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 100.0,
                    h: 30.0,
                },
                rotation: 0.0,
                flip_h: false,
                flip_v: false,
                opacity: 1.0,
                shadow: None,
                glow: None,
            },
            crate::StateExtra {
                id: "extra-area".into(),
                name: String::new(),
                kind: crate::StateExtraKind::Text {
                    text: "Extra area".into(),
                    style: crate::TextStyle::default(),
                    runs: Vec::new(),
                    paragraphs: Vec::new(),
                    autofit: crate::Autofit::None,
                    outline: None,
                    point_text: false,
                },
                frame: crate::Rect {
                    x: 0.0,
                    y: 40.0,
                    w: 100.0,
                    h: 30.0,
                },
                rotation: 0.0,
                flip_h: false,
                flip_v: false,
                opacity: 1.0,
                shadow: None,
                glow: None,
            },
        ],
    });

    let mut area_obj = slide.objects[0].clone();
    area_obj.id = "area-text".into();
    area_obj.kind = crate::ObjectKind::Text {
        fill: None,
        text: "Area text".into(),
        style: crate::TextStyle::default(),
        runs: Vec::new(),
        paragraphs: Vec::new(),
        autofit: crate::Autofit::None,
        text_style: None,
        outline: None,
        point_text: false,
    };

    slide.objects.push(point_obj);
    slide.objects.push(area_obj);

    let json = course.to_json().expect("serialize course with point_text");
    let value: serde_json::Value = serde_json::from_str(&json).expect("parse json value");
    let objects = value["scenes"][0]["slides"][0]["objects"]
        .as_array()
        .expect("objects array");

    let pt_json = objects
        .iter()
        .find(|o| o["id"] == "pt-text")
        .expect("pt-text json");
    assert_eq!(pt_json["kind"]["point_text"], serde_json::json!(true));

    let extras_json = pt_json["states"][0]["extras"]
        .as_array()
        .expect("extras array");
    let extra_pt_json = extras_json
        .iter()
        .find(|e| e["id"] == "extra-pt")
        .expect("extra-pt json");
    assert_eq!(extra_pt_json["kind"]["point_text"], serde_json::json!(true));
    let extra_area_json = extras_json
        .iter()
        .find(|e| e["id"] == "extra-area")
        .expect("extra-area json");
    assert!(
        extra_area_json["kind"].get("point_text").is_none(),
        "StateExtraKind::Text with point_text: false must omit point_text from JSON"
    );

    let area_json = objects
        .iter()
        .find(|o| o["id"] == "area-text")
        .expect("area-text json");
    assert!(
        area_json["kind"].get("point_text").is_none(),
        "ObjectKind::Text with point_text: false must omit point_text from JSON"
    );

    let reparsed = Course::from_json(&json).expect("reparse course with point_text");
    let reparsed_slide = &reparsed.scenes[0].slides[0];
    let reparsed_pt = reparsed_slide
        .objects
        .iter()
        .find(|o| o.id == "pt-text")
        .expect("reparsed pt-text");
    assert!(matches!(
        reparsed_pt.kind,
        crate::ObjectKind::Text {
            point_text: true,
            ..
        }
    ));
    let reparsed_extra_pt = reparsed_pt.states[0]
        .extras
        .iter()
        .find(|e| e.id == "extra-pt")
        .expect("reparsed extra-pt");
    assert!(matches!(
        reparsed_extra_pt.kind,
        crate::StateExtraKind::Text {
            point_text: true,
            ..
        }
    ));
    let reparsed_extra_area = reparsed_pt.states[0]
        .extras
        .iter()
        .find(|e| e.id == "extra-area")
        .expect("reparsed extra-area");
    assert!(matches!(
        reparsed_extra_area.kind,
        crate::StateExtraKind::Text {
            point_text: false,
            ..
        }
    ));
    let reparsed_area = reparsed_slide
        .objects
        .iter()
        .find(|o| o.id == "area-text")
        .expect("reparsed area-text");
    assert!(matches!(
        reparsed_area.kind,
        crate::ObjectKind::Text {
            point_text: false,
            ..
        }
    ));
    assert_eq!(course, reparsed);
}

#[test]
fn gb_01_courses_without_groups_serialize_byte_identically() {
    fn fnv1a64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    fn check_slide(slide: &crate::Slide, name: &str) {
        assert!(
            slide.groups.is_empty(),
            "{name}: pre-M37 slide '{}' must load with empty groups",
            slide.id
        );
        for layer in &slide.layers {
            assert!(
                layer.groups.is_empty(),
                "{name}: pre-M37 layer '{}/{}' must load with empty groups",
                slide.id,
                layer.id
            );
        }
    }

    const SHOWCASE: &str = include_str!("../../../examples/showcase/course.json");
    let expected: [(&str, &str, usize, u64); 2] = [
        ("hello-course", HELLO, 19_888, 0x6819_e385_e25b_2c1d),
        ("showcase", SHOWCASE, 92_522, 0x6f5c_2ed0_e4bd_8a69),
    ];

    for (name, raw, expected_len, expected_hash) in expected {
        let course = Course::from_json(raw).expect("parse example course");
        for scene in &course.scenes {
            for slide in &scene.slides {
                check_slide(slide, name);
            }
        }
        for slide in &course.masters {
            check_slide(slide, name);
        }
        for slide in &course.templates {
            check_slide(slide, name);
        }
        for bank in &course.banks {
            for slide in &bank.slides {
                check_slide(slide, name);
            }
        }

        let serialized = course.to_json().expect("serialize example course");
        assert!(
            !serialized.contains("\"groups\""),
            "{name}: pre-M37 course must not emit groups key"
        );
        let bytes = serialized.as_bytes();
        assert_eq!(
            (bytes.len(), fnv1a64(bytes)),
            (expected_len, expected_hash),
            "{name}: re-serialization must remain byte-identical"
        );
    }
}

#[test]
fn gb_01_plain_group_and_interactive_group_serde() {
    // 1. Plain authoring group (Object.group = Some("g1"), slide.groups = []) omits "groups".
    let mut plain = Course::from_json(HELLO).expect("parse hello course");
    plain.scenes[0].slides[0].objects[0].group = Some("g1".into());
    assert!(plain.scenes[0].slides[0].groups.is_empty());

    let plain_json = plain.to_json().expect("serialize plain group course");
    assert!(
        !plain_json.contains("\"groups\""),
        "slide with plain Object.group and empty groups vec must omit \"groups\""
    );
    let plain_reparsed = Course::from_json(&plain_json).expect("reparse plain group course");
    assert_eq!(plain, plain_reparsed);
    assert_eq!(
        plain_reparsed.scenes[0].slides[0].objects[0]
            .group
            .as_deref(),
        Some("g1")
    );
    assert!(plain_reparsed.scenes[0].slides[0].groups.is_empty());

    // 2. Interactive Group with default fields omits name, initial_state, focus_order, description.
    let mut course = Course::from_json(HELLO).expect("parse hello course");
    let minimal_group = crate::Group {
        id: "g-btn".into(),
        name: String::new(),
        interactive: true,
        initial_state: "normal".into(),
        focus_order: None,
        description: None,
        entrance: None,
        exit: None,
        emphasis: Vec::new(),
    };
    let full_group = crate::Group {
        id: "g-full".into(),
        name: "Back button".into(),
        interactive: true,
        initial_state: "disabled".into(),
        focus_order: Some(3),
        description: Some("Returns to previous slide".into()),
        entrance: None,
        exit: None,
        emphasis: Vec::new(),
    };
    course.scenes[0].slides[0]
        .groups
        .push(minimal_group.clone());
    course.scenes[0].slides[0].groups.push(full_group.clone());

    let json = course.to_json().expect("serialize interactive groups");
    let value: serde_json::Value = serde_json::from_str(&json).expect("parse json value");
    let groups_arr = value["scenes"][0]["slides"][0]["groups"]
        .as_array()
        .expect("groups array");
    assert_eq!(groups_arr.len(), 2);

    let min_obj = groups_arr[0].as_object().expect("minimal group object");
    assert_eq!(min_obj.get("id"), Some(&serde_json::json!("g-btn")));
    assert_eq!(min_obj.get("interactive"), Some(&serde_json::json!(true)));
    assert!(
        min_obj.get("name").is_none(),
        "empty name must be omitted from JSON"
    );
    assert!(
        min_obj.get("initial_state").is_none(),
        "default initial_state \"normal\" must be omitted from JSON"
    );
    assert!(
        min_obj.get("focus_order").is_none(),
        "None focus_order must be omitted from JSON"
    );
    assert!(
        min_obj.get("description").is_none(),
        "None description must be omitted from JSON"
    );

    let full_obj = groups_arr[1].as_object().expect("full group object");
    assert_eq!(full_obj.get("id"), Some(&serde_json::json!("g-full")));
    assert_eq!(
        full_obj.get("name"),
        Some(&serde_json::json!("Back button"))
    );
    assert_eq!(full_obj.get("interactive"), Some(&serde_json::json!(true)));
    assert_eq!(
        full_obj.get("initial_state"),
        Some(&serde_json::json!("disabled"))
    );
    assert_eq!(full_obj.get("focus_order"), Some(&serde_json::json!(3)));
    assert_eq!(
        full_obj.get("description"),
        Some(&serde_json::json!("Returns to previous slide"))
    );

    let reparsed = Course::from_json(&json).expect("reparse interactive groups");
    assert_eq!(course, reparsed);
    assert_eq!(
        reparsed.scenes[0].slides[0].groups,
        vec![minimal_group, full_group]
    );
}

fn make_group(id: &str, interactive: bool, initial_state: &str) -> crate::Group {
    crate::Group {
        id: id.into(),
        name: String::new(),
        interactive,
        initial_state: initial_state.into(),
        focus_order: None,
        description: None,
        entrance: None,
        exit: None,
        emphasis: Vec::new(),
    }
}

fn make_state_def(name: &str) -> crate::StateDef {
    crate::StateDef {
        name: name.into(),
        fill: None,
        text: None,
        description: None,
        src: None,
        fill_style: None,
        clear_fill_style: false,
        outline: None,
        clear_outline: false,
        text_style: None,
        runs: None,
        paragraphs: None,
        autofit: None,
        opacity: None,
        shadow: None,
        clear_shadow: false,
        glow: None,
        clear_glow: false,
        crop: None,
        clear_crop: false,
        image_shape: None,
        clear_image_shape: false,
        rotation: None,
        flip_h: None,
        flip_v: None,
        scale: None,
        frame: None,
        extras: Vec::new(),
    }
}

fn make_obj(id: &str, kind: crate::ObjectKind, group: Option<&str>) -> crate::Object {
    let mut obj: crate::Object = serde_json::from_value(serde_json::json!({
        "id": id,
        "name": id,
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
        "frame": { "x": 10.0, "y": 10.0, "w": 120.0, "h": 48.0 }
    }))
    .expect("base object");
    obj.kind = kind;
    obj.group = group.map(str::to_owned);
    obj
}

#[test]
fn gb_02_validation_rejects_invalid_groups_and_plain_group_triggers() {
    // 1. Invalid group id, colliding object id, colliding layer id, duplicate group id, 0-member group.
    let mut c = Course::from_json(HELLO).expect("hello");
    let slide = &mut c.scenes[0].slides[0];
    let existing_obj_id = slide.objects[0].id.clone();
    slide.layers.push(
        serde_json::from_value(serde_json::json!({
            "id": "layer-1",
            "name": "Layer 1"
        }))
        .expect("layer"),
    );
    slide.objects[0].group = Some("g-dup".into());
    slide.groups.push(make_group("", true, "normal"));
    slide
        .groups
        .push(make_group(&existing_obj_id, false, "normal"));
    slide.groups.push(make_group("layer-1", false, "normal"));
    slide.groups.push(make_group("g-dup", false, "normal"));
    slide.groups.push(make_group("g-dup", false, "normal"));
    slide.groups.push(make_group("g-empty", true, "normal"));
    slide.layers[0]
        .groups
        .push(make_group("g-dup", false, "normal"));

    let errs = errors(&c);
    assert!(
        errs.iter()
            .any(|e| e.contains("group id \"\"") && e.contains("1-128")),
        "expected invalid empty group id error, got {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains(&existing_obj_id) && e.contains("duplicated or collides")),
        "expected group/object id collision error, got {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("layer-1") && e.contains("duplicated or collides")),
        "expected group/layer id collision error, got {errs:?}"
    );
    assert!(
        errs.iter()
            .filter(|e| e.contains("g-dup") && e.contains("duplicated or collides"))
            .count()
            >= 2,
        "expected duplicate group id errors (same layer + cross-layer), got {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("g-empty") && e.contains("no member objects")),
        "expected 0-member group error, got {errs:?}"
    );

    // 2. Interactive group on a master slide is allowed (M76).
    let mut c = Course::from_json(HELLO).expect("hello");
    let master = with_master(&mut c, "m1");
    master.objects.push(make_obj(
        "m-rect",
        crate::ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: crate::ShapeKind::Rectangle,
            fill: crate::Color("#2F6FEB".into()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: Vec::new(),
        },
        Some("g-master"),
    ));
    master.groups.push(make_group("g-master", true, "normal"));
    let errs = errors(&c);
    assert!(
        errs.iter().all(|e| !e.contains("g-master")),
        "interactive group on a master must be valid, got {errs:?}"
    );

    // 3. Disallowed member kinds in interactive groups.
    let disallowed_cases: Vec<(&str, crate::ObjectKind)> = vec![
        (
            "bad-text-entry",
            crate::ObjectKind::TextEntry {
                variable: "v_text".into(),
                placeholder: String::new(),
                multiline: false,
                max_chars: 0,
            },
        ),
        (
            "bad-slider",
            crate::ObjectKind::Slider {
                variable: "v_num".into(),
                min: 0.0,
                max: 100.0,
                step: 1.0,
                orientation: crate::Orientation::Horizontal,
                handle_size: None,
            },
        ),
        (
            "bad-dial",
            crate::ObjectKind::Dial {
                variable: "v_num".into(),
                min: 0.0,
                max: 100.0,
                step: 1.0,
                start_angle: -135.0,
                end_angle: 135.0,
            },
        ),
        (
            "bad-checkbox",
            crate::ObjectKind::Checkbox {
                variable: "v_bool".into(),
                label: "Check".into(),
            },
        ),
        (
            "bad-radio",
            crate::ObjectKind::RadioGroup {
                variable: "v_text".into(),
                options: vec![
                    crate::RadioOption {
                        label: "A".into(),
                        value: "a".into(),
                    },
                    crate::RadioOption {
                        label: "B".into(),
                        value: "b".into(),
                    },
                ],
            },
        ),
        (
            "bad-scroll",
            crate::ObjectKind::ScrollPanel {
                content_height: 400.0,
                bar: crate::ScrollBar::Visible,
            },
        ),
        (
            "bad-web",
            crate::ObjectKind::Web {
                source: crate::WebSource::Url {
                    url: "https://example.com".into(),
                },
                trusted: false,
                single_file: false,
            },
        ),
        (
            "bad-audio",
            crate::ObjectKind::Audio {
                src: "clip.mp3".into(),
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
        ),
        (
            "bad-video",
            crate::ObjectKind::Video {
                src: "clip.mp4".into(),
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
                controls: crate::VideoControls::None,
                rate: 1.0,
                loop_playback: false,
                caption_tracks: Vec::new(),
            },
        ),
        (
            "bad-marker",
            crate::ObjectKind::Marker {
                title: "Info".into(),
                body: "Body".into(),
                runs: Vec::new(),
                paragraphs: Vec::new(),
                icon: crate::MarkerIcon::Info,
                color: None,
                label_width: None,
                label_side: None,
            },
        ),
        (
            "bad-table",
            crate::ObjectKind::Table {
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
        ),
    ];

    for (obj_id, kind) in disallowed_cases {
        let mut c = Course::from_json(HELLO).expect("hello");
        c.variables.push(crate::VariableDef {
            name: "v_text".into(),
            value: crate::Value::Text(String::new()),
            random_start: None,
            empty_when_zero: false,
        });
        c.variables.push(crate::VariableDef {
            name: "v_num".into(),
            value: crate::Value::Number(0.0),
            random_start: None,
            empty_when_zero: false,
        });
        c.variables.push(crate::VariableDef {
            name: "v_bool".into(),
            value: crate::Value::Bool(false),
            random_start: None,
            empty_when_zero: false,
        });
        let slide = &mut c.scenes[0].slides[0];
        slide
            .objects
            .push(make_obj(obj_id, kind, Some("g-disallowed")));
        slide
            .groups
            .push(make_group("g-disallowed", true, "normal"));
        let errs = errors(&c);
        assert!(
            errs.iter()
                .any(|e| e.contains("g-disallowed") && e.contains(obj_id)),
            "expected disallowed member error for {obj_id}, got {errs:?}"
        );
    }

    // Draggable object in interactive group is rejected.
    {
        let mut c = Course::from_json(HELLO).expect("hello");
        let slide = &mut c.scenes[0].slides[0];
        let mut obj = make_obj(
            "bad-drag",
            crate::ObjectKind::Shape {
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                shape: crate::ShapeKind::Rectangle,
                fill: crate::Color("#2F6FEB".into()),
                fill_style: None,
                outline: None,
                text: None,
                adjust: Vec::new(),
            },
            Some("g-drag"),
        );
        obj.drag = Some(crate::DragSpec::default());
        slide.objects.push(obj);
        slide.groups.push(make_group("g-drag", true, "normal"));
        let errs = errors(&c);
        assert!(
            errs.iter()
                .any(|e| e.contains("g-drag") && e.contains("bad-drag")),
            "expected draggable member error, got {errs:?}"
        );
    }

    // Hotspot image in interactive group is rejected.
    {
        let mut c = Course::from_json(HELLO).expect("hello");
        let slide = &mut c.scenes[0].slides[0];
        slide.objects.push(make_obj(
            "hs-img",
            crate::ObjectKind::Image {
                zoomable: false,
                adjust: None,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                frame: None,
                src: "pic.png".into(),
                alt: "Map".into(),
                crop: None,
                outline: None,
                shape: None,
                compression: None,
            },
            Some("g-hotspot"),
        ));
        slide.groups.push(make_group("g-hotspot", true, "normal"));
        slide.question = Some(
            serde_json::from_value(serde_json::json!({
                "kind": "hotspot",
                "prompt": "Click the area",
                "choices": [],
                "hotspot_image": "hs-img",
                "regions": [{
                    "id": "r1",
                    "shape": "rect",
                    "x": 10.0,
                    "y": 10.0,
                    "w": 50.0,
                    "h": 50.0,
                    "correct": true
                }]
            }))
            .expect("hotspot question"),
        );
        let errs = errors(&c);
        assert!(
            errs.iter()
                .any(|e| e.contains("g-hotspot") && e.contains("hs-img")),
            "expected hotspot_image member error, got {errs:?}"
        );
    }

    // Drag-drop question drag item in interactive group is rejected.
    {
        let mut c = Course::from_json(HELLO).expect("hello");
        let slide = &mut c.scenes[0].slides[0];
        slide.objects.push(make_obj(
            "dd-item",
            crate::ObjectKind::Shape {
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                shape: crate::ShapeKind::Rectangle,
                fill: crate::Color("#2F6FEB".into()),
                fill_style: None,
                outline: None,
                text: None,
                adjust: Vec::new(),
            },
            Some("g-dd"),
        ));
        slide.objects.push(make_obj(
            "dd-target",
            crate::ObjectKind::Shape {
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                shape: crate::ShapeKind::Rectangle,
                fill: crate::Color("#CCCCCC".into()),
                fill_style: None,
                outline: None,
                text: None,
                adjust: Vec::new(),
            },
            None,
        ));
        slide.groups.push(make_group("g-dd", true, "normal"));
        slide.question = Some(
            serde_json::from_value(serde_json::json!({
                "kind": "drag_drop",
                "prompt": "Drag it",
                "choices": [],
                "drag_items": [{ "item": "dd-item", "target": "dd-target" }],
                "drop_targets": ["dd-target"]
            }))
            .expect("drag_drop question"),
        );
        let errs = errors(&c);
        assert!(
            errs.iter()
                .any(|e| e.contains("g-dd") && e.contains("dd-item")),
            "expected drag item member error, got {errs:?}"
        );
    }

    // 4. Triggers targeting plain (non-interactive) groups are rejected, and invalid states on
    //    interactive groups (initial_state, ChangeState, StateChanges, ObjectState) are rejected.
    {
        let mut c = Course::from_json(HELLO).expect("hello");
        let slide = &mut c.scenes[0].slides[0];
        let rect_kind = || crate::ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: crate::ShapeKind::Rectangle,
            fill: crate::Color("#2F6FEB".into()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: Vec::new(),
        };
        // Plain group without Group record
        slide
            .objects
            .push(make_obj("p1", rect_kind(), Some("g-plain-norec")));
        slide
            .objects
            .push(make_obj("p2", rect_kind(), Some("g-plain-norec")));
        // Plain group with interactive: false
        slide
            .objects
            .push(make_obj("p3", rect_kind(), Some("g-plain-rec")));
        slide
            .objects
            .push(make_obj("p4", rect_kind(), Some("g-plain-rec")));
        slide
            .groups
            .push(make_group("g-plain-rec", false, "normal"));
        // Interactive group with invalid initial_state
        slide
            .objects
            .push(make_obj("i1", rect_kind(), Some("g-inter")));
        slide
            .objects
            .push(make_obj("i2", rect_kind(), Some("g-inter")));
        slide
            .groups
            .push(make_group("g-inter", true, "no-such-initial"));

        slide.triggers.push(Trigger {
            when: Event::Click {
                object: "g-plain-norec".into(),
            },
            action: crate::Action::PauseTimeline { timeline: None },
            condition: None,
            disabled: false,
        });
        slide.triggers.push(Trigger {
            when: Event::HoverStart {
                object: "g-plain-rec".into(),
                restore_on_end: false,
            },
            action: crate::Action::ChangeState {
                object: "g-inter".into(),
                state: "missing-action-state".into(),
            },
            condition: Some(crate::Condition::ObjectState {
                object: "g-inter".into(),
                state: "missing-cond-state".into(),
                is: true,
            }),
            disabled: false,
        });
        slide.triggers.push(Trigger {
            when: Event::StateChanges {
                object: "g-inter".into(),
                to: Some("missing-event-state".into()),
            },
            action: crate::Action::PauseTimeline { timeline: None },
            condition: None,
            disabled: false,
        });

        let errs = errors(&c);
        assert!(
            errs.iter()
                .any(|e| e.contains("g-plain-norec") && e.contains("not an interactive group")),
            "expected plain group (no record) error, got {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.contains("g-plain-rec") && e.contains("not an interactive group")),
            "expected plain group (interactive=false) error, got {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.contains("no-such-initial") && e.contains("g-inter")),
            "expected invalid initial_state error, got {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.contains("missing-action-state") && e.contains("g-inter")),
            "expected ChangeState unknown state error, got {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.contains("missing-cond-state") && e.contains("g-inter")),
            "expected ObjectState unknown state error, got {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.contains("missing-event-state") && e.contains("g-inter")),
            "expected StateChanges unknown state error, got {errs:?}"
        );
    }
}

#[test]
fn gb_02_validation_accepts_valid_interactive_group_and_triggers() {
    let mut c = Course::from_json(HELLO).expect("hello");
    let slide = &mut c.scenes[0].slides[0];

    let mut shape_obj = make_obj(
        "btn-bg",
        crate::ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: crate::ShapeKind::RoundedRectangle,
            fill: crate::Color("#2F6FEB".into()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: Vec::new(),
        },
        Some("g-btn"),
    );
    shape_obj.states.push(make_state_def("hover"));
    shape_obj.states.push(make_state_def("down"));
    shape_obj.states.push(make_state_def("custom_glow"));

    let text_obj = make_obj(
        "btn-label",
        crate::ObjectKind::Text {
            fill: None,
            text: "Continue".into(),
            style: crate::TextStyle::default(),
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: crate::Autofit::None,
            text_style: None,
            outline: None,
            point_text: false,
        },
        Some("g-btn"),
    );
    let image_obj = make_obj(
        "btn-icon",
        crate::ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            src: "arrow.png".into(),
            alt: "Arrow".into(),
            crop: None,
            outline: None,
            shape: None,
            compression: None,
        },
        Some("g-btn"),
    );
    let path_obj = make_obj(
        "btn-line",
        crate::ObjectKind::Path {
            path: crate::Path {
                points: vec![
                    crate::PathPoint { x: 0.0, y: 0.5 },
                    crate::PathPoint { x: 1.0, y: 0.5 },
                ],
                subpaths: Vec::new(),
                style: crate::PathStyle::Straight,
                closed: false,
                fill: None,
                fill_style: None,
                text: None,
                outline: crate::Outline {
                    color: crate::Color("#FFFFFF".into()),
                    width: 2.0,
                    dash: crate::DashStyle::Solid,
                    dash_pattern: None,
                    join: crate::LineJoin::Miter,
                    miter_limit: None,
                    cap: Default::default(),
                    gradient: None,
                },
                start_end: crate::LineEnd::None,
                end_end: crate::LineEnd::Arrow,
                connector: None,
                start_glue: None,
                end_glue: None,
            },
        },
        Some("g-btn"),
    );
    let button_obj = make_obj(
        "btn-sub",
        crate::ObjectKind::Button {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            icon: None,
            label: "Go".into(),
            fill: crate::Color("#2F6FEB".into()),
            fill_style: None,
            style: None,
            outline: None,
        },
        Some("g-btn"),
    );
    let lottie_obj = make_obj(
        "btn-anim",
        crate::ObjectKind::Lottie {
            src: "spark.json".into(),
            loop_playback: true,
            autoplay: true,
            speed: 1.0,
        },
        Some("g-btn"),
    );

    slide.objects.extend([
        shape_obj, text_obj, image_obj, path_obj, button_obj, lottie_obj,
    ]);
    slide.groups.push(crate::Group {
        id: "g-btn".into(),
        name: "Continue button".into(),
        interactive: true,
        initial_state: "normal".into(),
        focus_order: Some(1),
        description: Some("Continue to next section".into()),
        entrance: None,
        exit: None,
        emphasis: Vec::new(),
    });

    // Interactive group on a Layer as well.
    let mut layer: crate::Layer = serde_json::from_value(serde_json::json!({
        "id": "layer-nav",
        "name": "Nav Layer"
    }))
    .expect("layer");
    let mut layer_shape = make_obj(
        "l-bg",
        crate::ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: crate::ShapeKind::Rectangle,
            fill: crate::Color("#1F1F1F".into()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: Vec::new(),
        },
        Some("g-layer-btn"),
    );
    layer_shape.states.push(make_state_def("selected"));
    let layer_text = make_obj(
        "l-txt",
        crate::ObjectKind::Text {
            fill: None,
            text: "Close".into(),
            style: crate::TextStyle::default(),
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: crate::Autofit::None,
            text_style: None,
            outline: None,
            point_text: false,
        },
        Some("g-layer-btn"),
    );
    layer.objects.extend([layer_shape, layer_text]);
    layer
        .groups
        .push(make_group("g-layer-btn", true, "disabled"));
    layer.triggers.push(Trigger {
        when: Event::Click {
            object: "g-layer-btn".into(),
        },
        action: crate::Action::ChangeState {
            object: "g-layer-btn".into(),
            state: "selected".into(),
        },
        condition: Some(crate::Condition::ObjectState {
            object: "g-layer-btn".into(),
            state: "disabled".into(),
            is: false,
        }),
        disabled: false,
    });
    slide.layers.push(layer);

    // Base triggers exercising all interactive-group-compatible events, actions, and conditions.
    slide.triggers.extend([
        Trigger {
            when: Event::Click {
                object: "g-btn".into(),
            },
            action: crate::Action::ChangeState {
                object: "g-btn".into(),
                state: "custom_glow".into(),
            },
            condition: Some(crate::Condition::ObjectState {
                object: "g-btn".into(),
                state: "normal".into(),
                is: true,
            }),
            disabled: false,
        },
        Trigger {
            when: Event::HoverStart {
                object: "g-btn".into(),
                restore_on_end: false,
            },
            action: crate::Action::PauseTimeline { timeline: None },
            condition: None,
            disabled: false,
        },
        Trigger {
            when: Event::HoverEnd {
                object: "g-btn".into(),
            },
            action: crate::Action::ResumeTimeline { timeline: None },
            condition: None,
            disabled: false,
        },
        Trigger {
            when: Event::StateChanges {
                object: "g-btn".into(),
                to: Some("custom_glow".into()),
            },
            action: crate::Action::ChangeState {
                object: "g-btn".into(),
                state: "disabled".into(),
            },
            condition: None,
            disabled: false,
        },
        Trigger {
            when: Event::StateChanges {
                object: "g-btn".into(),
                to: Some("visited".into()),
            },
            action: crate::Action::PauseTimeline { timeline: None },
            condition: None,
            disabled: false,
        },
        Trigger {
            when: Event::KeyPressed {
                key: "enter".into(),
                object: Some("g-btn".into()),
            },
            action: crate::Action::ShowLayer {
                layer: "layer-nav".into(),
                others: None,
            },
            condition: Some(crate::Condition::ObjectState {
                object: "g-btn".into(),
                state: "custom_glow".into(),
                is: true,
            }),
            disabled: false,
        },
    ]);

    assert_eq!(errors(&c), Vec::<String>::new());

    // Verify Slide helper methods directly.
    let s = &c.scenes[0].slides[0];
    assert_eq!(
        s.group("g-btn").map(|(g, o)| (g.id.as_str(), o)),
        Some(("g-btn", None))
    );
    assert_eq!(
        s.group("g-layer-btn").map(|(g, o)| (g.id.as_str(), o)),
        Some(("g-layer-btn", Some("layer-nav")))
    );
    assert!(s.group("missing").is_none());
    assert!(s.interactive_group("g-btn").is_some());
    assert!(s.interactive_group("g-layer-btn").is_some());
    assert_eq!(
        s.interactive_group_of_object("btn-label")
            .map(|(g, o)| (g.id.as_str(), o)),
        Some(("g-btn", None))
    );
    assert_eq!(
        s.interactive_group_of_object("l-txt")
            .map(|(g, o)| (g.id.as_str(), o)),
        Some(("g-layer-btn", Some("layer-nav")))
    );
    assert!(s.interactive_group_of_object(&s.objects[0].id).is_none());
    assert_eq!(s.group_members("g-btn").len(), 6);
    assert_eq!(s.group_members("g-layer-btn").len(), 2);
    assert!(s.group_has_state("g-btn", "normal"));
    assert!(s.group_has_state("g-btn", "hidden"));
    assert!(s.group_has_state("g-btn", "disabled"));
    assert!(s.group_has_state("g-btn", "custom_glow"));
    assert!(!s.group_has_state("g-btn", "nonexistent"));
    assert!(s.group_has_state("g-layer-btn", "selected"));
    assert!(s.local_ids().any(|id| id == "g-btn"));
    assert!(s.local_ids().any(|id| id == "g-layer-btn"));
}

#[test]
fn autofit_grow_roundtrip_and_existing_examples_byte_identical() {
    // 1. Existing example courses serialize byte-identically and never emit `"grow"`.
    let examples: &[(&str, &str)] = &[
        (
            "hello-course",
            include_str!("../../../examples/hello-course/course.json"),
        ),
        (
            "showcase",
            include_str!("../../../examples/showcase/course.json"),
        ),
        (
            "healthy-habits",
            include_str!("../../../examples/healthy-habits/course.json"),
        ),
        (
            "reference-course",
            include_str!("../../../examples/reference-course/course.json"),
        ),
        (
            "rich-states",
            include_str!("../../../examples/rich-states/course.json"),
        ),
    ];
    for &(name, raw) in examples {
        let course = Course::from_json(raw).expect("parse example course");
        let first = course.to_json().expect("first serialize");
        let reparsed = Course::from_json(&first).expect("reparse example course");
        let second = reparsed.to_json().expect("second serialize");
        assert_eq!(
            first, second,
            "{name}: canonical re-serialization must remain byte-identical"
        );
        assert_eq!(
            course, reparsed,
            "{name}: model must round-trip identically"
        );
        assert!(
            !first.contains("\"grow\""),
            "{name}: existing example must not emit autofit grow"
        );
        for slide in course.slides() {
            for obj in &slide.objects {
                if let crate::ObjectKind::Text { autofit, .. } = &obj.kind {
                    assert_ne!(
                        *autofit,
                        crate::Autofit::Grow,
                        "{name}/{}/{}: existing text object must not default to Grow",
                        slide.id,
                        obj.id
                    );
                }
            }
        }
    }

    // 2. Autofit::Grow serializes as "grow" and deserializes back cleanly; None stays omitted.
    let mut c = Course::from_json(HELLO).expect("hello course");
    let obj = &mut c.scenes[0].slides[0].objects[0];
    let crate::ObjectKind::Text { autofit, .. } = &mut obj.kind else {
        panic!("expected text object");
    };
    *autofit = crate::Autofit::Grow;
    let json = c.to_json().expect("serialize grow");
    assert!(json.contains("\"autofit\": \"grow\""), "must emit grow");
    let parsed = Course::from_json(&json).expect("parse grow");
    assert_eq!(parsed, c);
}

#[test]
fn tr_01_existing_courses_round_trip_byte_identically_and_tracking_serde() {
    fn fnv1a64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    const SHOWCASE: &str = include_str!("../../../examples/showcase/course.json");
    let expected: [(&str, &str, usize, u64); 2] = [
        ("hello-course", HELLO, 19_888, 0x6819_e385_e25b_2c1d),
        ("showcase", SHOWCASE, 92_522, 0x6f5c_2ed0_e4bd_8a69),
    ];

    for (name, raw, expected_len, expected_hash) in expected {
        let course = Course::from_json(raw).expect("parse example course");
        assert_eq!(
            course.tracking,
            crate::TrackingSettings::default(),
            "{name}: existing course must default tracking"
        );
        let serialized = course.to_json().expect("serialize");
        assert!(
            !serialized.contains("\"tracking\""),
            "{name}: default tracking must be omitted"
        );
        let bytes = serialized.as_bytes();
        assert_eq!(bytes.len(), expected_len, "{name}: byte length");
        assert_eq!(fnv1a64(bytes), expected_hash, "{name}: fnv1a64");
    }

    // Round-trip every TrackingSettings variant.
    let base = Course::from_json(HELLO).expect("parse hello");
    let variants = [
        crate::TrackingSettings {
            slides_viewed: Some(crate::SlidesViewedTracking::All),
            quiz: None,
            ..Default::default()
        },
        crate::TrackingSettings {
            slides_viewed: Some(crate::SlidesViewedTracking::AtLeast { count: 2 }),
            quiz: None,
            ..Default::default()
        },
        crate::TrackingSettings {
            slides_viewed: None,
            quiz: Some(crate::QuizTracking {
                slide: Some("s-results".into()),
            }),
            ..Default::default()
        },
        crate::TrackingSettings {
            slides_viewed: None,
            quiz: Some(crate::QuizTracking { slide: None }),
            ..Default::default()
        },
        crate::TrackingSettings {
            slides_viewed: Some(crate::SlidesViewedTracking::AtLeast { count: 3 }),
            quiz: Some(crate::QuizTracking {
                slide: Some("s-results".into()),
            }),
            ..Default::default()
        },
    ];
    for tracking in variants {
        let mut c = base.clone();
        c.tracking = tracking.clone();
        let json = c.to_json().expect("serialize tracking variant");
        assert!(json.contains("\"tracking\""));
        let reparsed = Course::from_json(&json).expect("reparse tracking variant");
        assert_eq!(reparsed.tracking, tracking);
    }

    // Unknown fields inside tracking, slides_viewed, and quiz are rejected.
    for bad in [
        r#"{"slides_viewed":{"mode":"all"},"unknown":true}"#,
        r#"{"slides_viewed":{"mode":"at_least","count":1,"extra":1}}"#,
        r#"{"quiz":{"slide":null,"extra":1}}"#,
    ] {
        let err = serde_json::from_str::<crate::TrackingSettings>(bad).unwrap_err();
        assert!(
            err.to_string().contains("unknown field"),
            "expected unknown field error for {bad}: {err}"
        );
    }
}

#[test]
fn tracking_rule_and_variable_round_trip_and_are_checked() {
    use crate::{CmpOp, Condition, TrackingMode, TrackingSettings};
    let finished = |name: &str| Condition::Compare {
        variable: name.into(),
        op: CmpOp::Eq,
        value: crate::Value::Bool(true).into(),
    };

    let mut c = Course::from_json(HELLO).expect("parse hello");
    c.tracking = TrackingSettings::default();
    assert!(!c.to_json().expect("json").contains("\"tracking\""));

    c.tracking.variable = Some(finished("no-such-variable"));
    c.tracking.mode = TrackingMode::All;
    let json = c.to_json().expect("json");
    assert!(json.contains("\"mode\": \"all\""), "{json}");
    let issue = c.first_error().expect("a missing variable is an error");
    assert_eq!(issue.path, "/tracking/variable");

    c.variables.push(crate::VariableDef {
        name: "finished".into(),
        value: crate::Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    c.tracking.variable = Some(finished("finished"));
    assert!(c.first_error().is_none());
    let uses = crate::rename_variable(&mut c, "finished", "all-done");
    assert_eq!(uses, 1);
    assert_eq!(c.tracking.variable, Some(finished("all-done")));
}

#[test]
fn tr_02_tracking_validation_reports_result_and_diff() {
    let base = Course::from_json(HELLO).expect("parse hello");

    // 1. AtLeast { count: 0 } -> Error at /tracking/slides_viewed/count (blocks first_error).
    let mut zero_count = base.clone();
    zero_count.tracking.slides_viewed = Some(crate::SlidesViewedTracking::AtLeast { count: 0 });
    assert!(
        zero_count
            .first_error()
            .is_some_and(|i| i.path == "/tracking/slides_viewed/count"),
        "{:#?}",
        zero_count.first_error()
    );
    assert!(
        zero_count
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Error
                && i.path == "/tracking/slides_viewed/count"
                && i.message.contains("at least 1")),
        "{:#?}",
        zero_count.validate()
    );

    // 2. count > play_slide_count() (including bank-draw counts) -> Warning, never blocks first_error.
    let mut bank_course = course_with_bank();
    let raw_slide_count = bank_course.slides().count();
    let draw_slide = bank_course
        .scenes
        .iter_mut()
        .flat_map(|s| s.slides.iter_mut())
        .find(|s| s.id == "s-intro")
        .expect("s-intro");
    draw_slide.question = None;
    draw_slide.draw = Some(crate::BankDraw {
        bank: "bank1".into(),
        count: 2,
        ..crate::BankDraw::default()
    });
    let total = bank_course.play_slide_count();
    assert_eq!(
        total,
        raw_slide_count - 1 + 2,
        "bank draw of 2 must replace 1 placeholder with 2 play-order slides"
    );
    // Exact expanded count does not warn.
    bank_course.tracking.slides_viewed = Some(crate::SlidesViewedTracking::AtLeast {
        count: total as u32,
    });
    assert!(
        !bank_course
            .validate()
            .iter()
            .any(|i| i.path == "/tracking/slides_viewed/count"),
        "{:#?}",
        bank_course.validate()
    );
    // Exceeding expanded count warns, and does not produce a hard error.
    bank_course.tracking.slides_viewed = Some(crate::SlidesViewedTracking::AtLeast {
        count: (total as u32) + 1,
    });
    assert_eq!(bank_course.first_error(), None);
    assert!(
        bank_course
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Warning
                && i.path == "/tracking/slides_viewed/count"
                && i.message
                    .contains(&format!("exceeds the course slide count ({total})"))),
        "{:#?}",
        bank_course.validate()
    );

    // 3. quiz.slide missing / master / bank -> Warning.
    for bad_id in ["missing-slide", "m-master", "bq1"] {
        let mut c = course_with_bank();
        with_master(&mut c, "m-master");
        c.quiz = Some(crate::QuizSettings {
            passing_percent: 80,
            ..crate::QuizSettings::default()
        });
        c.tracking.quiz = Some(crate::QuizTracking {
            slide: Some(bad_id.into()),
        });
        assert!(
            c.validate().iter().any(|i| i.severity == Severity::Warning
                && i.path == "/tracking/quiz/slide"
                && i.message.contains("does not exist in play order")),
            "expected warning for {bad_id}: {:#?}",
            c.validate()
        );
    }

    // 4. quiz.slide without submit_results or question -> Warning.
    let mut no_trigger = base.clone();
    let first_id = no_trigger.scenes[0].slides[0].id.clone();
    no_trigger.scenes[0].slides[0].question = None;
    no_trigger.scenes[0].slides[0].triggers.clear();
    no_trigger.quiz = Some(crate::QuizSettings {
        passing_percent: 80,
        ..crate::QuizSettings::default()
    });
    no_trigger.tracking.quiz = Some(crate::QuizTracking {
        slide: Some(first_id),
    });
    assert!(
        no_trigger
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Warning
                && i.path == "/tracking/quiz/slide"
                && i.message.contains("no Submit results trigger or question")),
        "{:#?}",
        no_trigger.validate()
    );

    // 5. quiz: { slide: None } with no graded questions or results slide -> Warning.
    let mut no_quiz_content = base.clone();
    for scene in &mut no_quiz_content.scenes {
        for slide in &mut scene.slides {
            slide.question = None;
            slide.triggers.clear();
            for layer in &mut slide.layers {
                layer.triggers.clear();
            }
        }
    }
    no_quiz_content.quiz = Some(crate::QuizSettings {
        passing_percent: 80,
        ..crate::QuizSettings::default()
    });
    no_quiz_content.tracking.quiz = Some(crate::QuizTracking { slide: None });
    assert!(
        no_quiz_content
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Warning
                && i.path == "/tracking/quiz"
                && i.message.contains("no graded questions or results slide")),
        "{:#?}",
        no_quiz_content.validate()
    );

    // 6. quiz.is_some() with course.quiz.is_none() -> Warning.
    let mut no_passing = base.clone();
    no_passing.quiz = None;
    no_passing.tracking.quiz = Some(crate::QuizTracking { slide: None });
    assert!(
        no_passing
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Warning
                && i.path == "/tracking/quiz"
                && i.message.contains("no passing score is set")),
        "{:#?}",
        no_passing.validate()
    );

    // 7. reports_result() returns true for valid slides_viewed or quiz tracking,
    //    suppressing "this course never reports a result".
    let mut plain = base.clone();
    for scene in &mut plain.scenes {
        for slide in &mut scene.slides {
            slide.triggers.clear();
            for layer in &mut slide.layers {
                layer.triggers.clear();
            }
        }
    }
    assert!(!plain.reports_result());
    assert!(
        plain
            .validate()
            .iter()
            .any(|i| i.message.contains("never reports a result"))
    );

    plain.tracking.slides_viewed = Some(crate::SlidesViewedTracking::All);
    assert!(plain.reports_result());
    assert!(
        !plain
            .validate()
            .iter()
            .any(|i| i.message.contains("never reports a result"))
    );

    // 8. diff reports tracking changes.
    let mut updated = base.clone();
    updated.tracking.slides_viewed = Some(crate::SlidesViewedTracking::All);
    let changes = crate::diff(&base, &updated);
    assert!(
        changes.iter().any(|c| c.path.contains("tracking")),
        "{changes:#?}"
    );
}

#[test]
fn tr_02_reports_result_quiz_tracking_and_helpers() {
    let base = Course::from_json(HELLO).expect("parse hello");
    let mut plain = base.clone();
    for scene in &mut plain.scenes {
        for slide in &mut scene.slides {
            slide.triggers.clear();
            for layer in &mut slide.layers {
                layer.triggers.clear();
            }
        }
    }

    // Quiz tracking with a valid play-order slide satisfies reports_result().
    let mut quiz_slide = plain.clone();
    let first_slide_id = quiz_slide.scenes[0].slides[0].id.clone();
    quiz_slide.tracking.quiz = Some(crate::QuizTracking {
        slide: Some(first_slide_id),
    });
    assert!(quiz_slide.reports_result());
    assert!(
        !quiz_slide
            .validate()
            .iter()
            .any(|i| i.message.contains("never reports a result"))
    );
    // Missing quiz.slide does not satisfy reports_result().
    quiz_slide.tracking.quiz = Some(crate::QuizTracking {
        slide: Some("missing-slide".into()),
    });
    assert!(!quiz_slide.reports_result());

    // Quiz tracking with slide: None satisfies reports_result() iff graded questions exist
    // (on a scene slide or in a drawn question bank).
    let mut quiz_course = plain.clone();
    quiz_course.tracking.quiz = Some(crate::QuizTracking { slide: None });
    assert!(quiz_course.has_graded_questions());
    assert!(quiz_course.reports_result());
    assert!(
        !quiz_course
            .validate()
            .iter()
            .any(|i| i.message.contains("never reports a result"))
    );
    for scene in &mut quiz_course.scenes {
        for slide in &mut scene.slides {
            slide.question = None;
        }
    }
    assert!(!quiz_course.has_graded_questions());
    assert!(!quiz_course.reports_result());
    // Undrawn bank does not count as graded questions in play order; drawn bank does.
    quiz_course.banks.push(crate::QuestionBank {
        id: "bank1".into(),
        title: "Bank One".into(),
        slides: vec![bank_question_slide("bq1")],
    });
    assert!(!quiz_course.has_graded_questions());
    quiz_course.scenes[0].slides[0].draw = Some(crate::BankDraw {
        bank: "bank1".into(),
        count: 1,
        ..crate::BankDraw::default()
    });
    assert!(quiz_course.has_graded_questions());
    assert!(quiz_course.reports_result());

    // Disabled SubmitResults triggers are ignored by has_submit_results_trigger / results_slides.
    let mut disabled_res = base;
    assert!(disabled_res.results_slides().next().is_some());
    for scene in &mut disabled_res.scenes {
        for slide in &mut scene.slides {
            for t in &mut slide.triggers {
                if matches!(t.action, crate::Action::SubmitResults) {
                    t.disabled = true;
                }
            }
        }
    }
    assert!(disabled_res.results_slides().next().is_none());
}

#[test]
fn m100_51_theme_font_weights_roundtrip_and_validation() {
    let mut course = Course::from_json(HELLO).unwrap();
    assert_eq!(
        (course.theme.font_weight, course.theme.heading_font_weight),
        (None, None)
    );
    let theme = serde_json::to_value(&course.theme).unwrap();
    assert!(theme.get("font_weight").is_none());
    assert!(theme.get("heading_font_weight").is_none());

    for weight in (100..=900).step_by(100) {
        course.theme.font_weight = Some(weight);
        course.theme.heading_font_weight = Some(1000 - weight);
        let loaded = Course::from_json(&course.to_json().unwrap()).unwrap();
        assert_eq!(loaded.theme, course.theme);
        assert!(loaded.is_playable());
        for id in ["normal", "h1", "h2", "h3", "h4"] {
            let style = crate::builtin_text_style(id, &loaded.theme).unwrap().style;
            assert_eq!(style.font, loaded.theme.font);
            assert_eq!(
                style.weight,
                Some(if id == "normal" {
                    weight
                } else {
                    1000 - weight
                })
            );
        }
    }
    for invalid in [0, 50, 250, 950, 1000] {
        course.theme.font_weight = Some(invalid);
        course.theme.heading_font_weight = Some(invalid);
        let loaded = Course::from_json(&course.to_json().unwrap()).unwrap();
        let issues = loaded.validate();
        for path in ["/theme/font_weight", "/theme/heading_font_weight"] {
            assert!(
                issues
                    .iter()
                    .any(|issue| issue.path == path && issue.severity == Severity::Error)
            );
        }
    }
}

#[test]
fn m39_heading_font_is_omitted_when_none_and_old_files_load_unchanged() {
    let c = Course::from_json(HELLO).unwrap();
    assert_eq!(c.theme.heading_font, None);
    assert!(!c.to_json().unwrap().contains("heading_font"));
    assert_eq!(c.theme.heading_font_or_body(), c.theme.font);
}

#[test]
fn m39_heading_font_round_trips_and_blank_falls_back_to_body() {
    let mut c = Course::from_json(HELLO).unwrap();
    c.theme.heading_font = Some("Lora".into());
    let json = c.to_json().unwrap();
    assert!(json.contains("\"heading_font\": \"Lora\""), "{json}");
    let again = Course::from_json(&json).unwrap();
    assert_eq!(again.theme.heading_font.as_deref(), Some("Lora"));
    assert_eq!(again.theme.heading_font_or_body(), "Lora");
    c.theme.heading_font = Some("  ".into());
    assert_eq!(c.theme.heading_font_or_body(), c.theme.font);
}

#[test]
fn m39_heading_font_is_validated_like_the_body_font() {
    let mut c = Course::from_json(HELLO).unwrap();
    c.theme.heading_font = Some("Nonexistent Sans".into());
    let issues = c.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.path == "/theme/heading_font" && i.severity == Severity::Warning),
        "{issues:#?}"
    );
    assert!(c.is_playable(), "an unknown heading font only warns");
    c.theme.heading_font = Some("Inter".into());
    assert!(c.validate().iter().all(|i| i.path != "/theme/heading_font"));
}

#[test]
fn image_shape_circle_is_an_alias_of_ellipse_and_saves_as_ellipse() {
    let json = r##"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},"scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide","objects":[
        {"id":"pic","kind":{"type":"image","src":"media/a.png","alt":"A","shape":"circle"},"frame":{"x":0,"y":0,"w":100,"h":100}}
    ]}]}]}"##;
    let course = Course::from_json(json).expect("circle is accepted");
    let saved = serde_json::to_string(&course).expect("serialise");
    assert!(saved.contains(r#""shape":"ellipse""#), "{saved}");
    assert!(!saved.contains("circle"), "{saved}");
    let again = Course::from_json(&saved).expect("reload");
    assert_eq!(again, course);

    let bad = json.replace("\"circle\"", "\"blob\"");
    let err = Course::from_json(&bad)
        .expect_err("unknown shape")
        .to_string();
    assert!(err.contains("blob"), "{err}");
    assert!(err.contains("ellipse") && err.contains("circle"), "{err}");
}

#[test]
fn huge_paragraph_start_at_is_a_warning_not_an_error() {
    let json = r##"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},"scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide","objects":[
        {"id":"t","kind":{"type":"text","text":"Item","paragraphs":[{"list":"number","number_scheme":"roman_uc_period","start_at":4294967295}]},"frame":{"x":0,"y":0,"w":100,"h":100}}
    ]}]}]}"##;
    let course = Course::from_json(json).expect("old files with a large start_at still load");
    let issues = course.validate();
    assert!(
        !issues.iter().any(|i| i.severity == Severity::Error),
        "{issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.path.ends_with("start_at")),
        "{issues:?}"
    );
}

#[test]
fn m47_s1_unknown_variable_reference_warns() {
    let json = r##"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},"scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide","objects":[
        {"id":"t","kind":{"type":"text","text":"Score: %Results.ScorePercent%"},"frame":{"x":0,"y":0,"w":200,"h":60}}
    ]}]}]}"##;
    let course = Course::from_json(json).expect("valid json");
    let issues = course.validate();
    assert!(
        issues.iter().any(|i| i.severity == Severity::Warning
            && i.path == "/scenes/0/slides/0/objects/0"
            && i.message
                == "Text uses %Results.ScorePercent%, but the course has no variable called Results.ScorePercent."),
        "{issues:?}"
    );
    assert!(course.is_playable());
}

#[test]
fn m47_s1_declared_builtin_timer_and_escaped_percent_do_not_warn() {
    let json = r##"{
        "schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},
        "variables":[{"name":"score","value":0}],
        "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide","objects":[
            {"id":"t1","kind":{"type":"timer","duration_ms":5000,"autostart":true},"frame":{"x":0,"y":0,"w":100,"h":40}},
            {"id":"txt","kind":{"type":"text","text":"User %score%, built-in %Course.ScorePercent%%%, timer %Timer.t1.Remaining%, escaped %%Nope%% and 100%%."},"frame":{"x":0,"y":60,"w":400,"h":60}}
        ]}]}]
    }"##;
    let course = Course::from_json(json).expect("valid json");
    let issues = course.validate();
    assert!(
        !issues
            .iter()
            .any(|i| i.message.contains("has no variable called")),
        "{issues:?}"
    );
}

#[test]
fn m47_s1_lone_percent_does_not_warn() {
    let json = r##"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},"scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide","objects":[
        {"id":"t1","kind":{"type":"text","text":"Pass mark 80%"},"frame":{"x":0,"y":0,"w":200,"h":40}},
        {"id":"t2","kind":{"type":"text","text":"80% to 90%"},"frame":{"x":0,"y":50,"w":200,"h":40}},
        {"id":"t3","kind":{"type":"text","text":"Pass mark 80% (%Missing%)"},"frame":{"x":0,"y":100,"w":200,"h":40}}
    ]}]}]}"##;
    let course = Course::from_json(json).expect("valid json");
    let issues = course.validate();
    let var_warnings: Vec<_> = issues
        .iter()
        .filter(|i| i.message.contains("has no variable called"))
        .collect();
    assert_eq!(var_warnings.len(), 1, "{var_warnings:?}");
    assert_eq!(var_warnings[0].path, "/scenes/0/slides/0/objects/2");
    assert!(var_warnings[0].message.contains("Missing"));
}

#[test]
fn m47_s1_layer_button_state_marker_question_master_and_template_refs_are_found() {
    let json = r##"{
        "schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},
        "masters":[{"id":"m0","title":"Master","objects":[
            {"id":"m_txt","kind":{"type":"text","text":"%MasterMissing%"},"frame":{"x":0,"y":0,"w":100,"h":40}}
        ]}],
        "templates":[{"id":"tpl0","title":"Template","objects":[
            {"id":"tpl_txt","kind":{"type":"text","text":"%TemplateMissing%"},"frame":{"x":0,"y":0,"w":100,"h":40}}
        ]}],
        "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide",
            "objects":[
                {"id":"btn","kind":{"type":"button","label":"%BtnMissing%"},"frame":{"x":0,"y":0,"w":120,"h":40}},
                {"id":"shp","kind":{"type":"shape","shape":"rectangle","fill":"#000000","text":{"text":"%ShapeMissing%","style":{}}},"frame":{"x":0,"y":50,"w":120,"h":40}},
                {"id":"runs","kind":{"type":"text","text":"ignored","runs":[{"text":"%RunMissing%"}]},"frame":{"x":0,"y":100,"w":120,"h":40}},
                {"id":"st","kind":{"type":"text","text":"ok"},"states":[{"name":"hover","text":"%StateMissing%"}],"frame":{"x":0,"y":150,"w":120,"h":40}},
                {"id":"mk","kind":{"type":"marker","title":"%MarkerTitleMissing%","body":"%MarkerBodyMissing%"},"frame":{"x":0,"y":200,"w":40,"h":40}}
            ],
            "layers":[{"id":"l0","name":"Layer","objects":[
                {"id":"l_txt","kind":{"type":"text","text":"%LayerMissing%"},"frame":{"x":0,"y":0,"w":100,"h":40}}
            ]}],
            "question":{
                "kind":"multiple_choice",
                "prompt":"%PromptMissing%",
                "choices":[
                    {"id":"c0","text":"%ChoiceMissing%","correct":true},
                    {"id":"c1","text":"Other","correct":false}
                ]
            }
        }]}]
    }"##;
    let course = Course::from_json(json).expect("valid json");
    let issues = course.validate();
    let var_warnings: Vec<_> = issues
        .iter()
        .filter(|i| i.severity == Severity::Warning && i.message.contains("has no variable called"))
        .map(|i| (i.path.as_str(), i.message.as_str()))
        .collect();

    for (expected_path, expected_var) in [
        ("/scenes/0/slides/0/objects/0", "BtnMissing"),
        ("/scenes/0/slides/0/objects/1", "ShapeMissing"),
        ("/scenes/0/slides/0/objects/2", "RunMissing"),
        ("/scenes/0/slides/0/objects/3", "StateMissing"),
        ("/scenes/0/slides/0/objects/4", "MarkerTitleMissing"),
        ("/scenes/0/slides/0/objects/4", "MarkerBodyMissing"),
        ("/scenes/0/slides/0/layers/0/objects/0", "LayerMissing"),
        ("/scenes/0/slides/0/question/prompt", "PromptMissing"),
        ("/scenes/0/slides/0/question/choices/0", "ChoiceMissing"),
        ("/masters/0/objects/0", "MasterMissing"),
        ("/templates/0/objects/0", "TemplateMissing"),
    ] {
        assert!(
            var_warnings
                .iter()
                .any(|(p, m)| *p == expected_path && m.contains(expected_var)),
            "missing warning for {expected_var} at {expected_path}; got: {var_warnings:#?}"
        );
    }
}

#[test]
fn m47_s1_examples_and_templates_have_no_unknown_variable_warnings() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");
    let paths = [
        "examples/hello-course/course.json",
        "examples/showcase/course.json",
        "examples/healthy-habits/course.json",
        "examples/reference-course/course.json",
        "examples/reference-course/completion-only.json",
        "examples/rich-states/course.json",
        "examples/templates/blank.json",
        "examples/templates/branching-scenario.json",
        "examples/templates/linear-lesson.json",
        "examples/templates/quick-knowledge-check.json",
    ];
    for rel in paths {
        let full = root.join(rel);
        let raw = std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        let course = Course::from_json(&raw).unwrap_or_else(|e| panic!("parse {rel}: {e}"));
        let issues = course.validate();
        let bad: Vec<_> = issues
            .iter()
            .filter(|i| i.message.contains("has no variable called"))
            .collect();
        assert!(
            bad.is_empty(),
            "{rel} has unknown variable warnings: {bad:#?}"
        );
    }
}

#[test]
fn m47_s1_state_extra_path_table_bank_and_pairs_refs_are_found_without_run_duplicates() {
    let json = r##"{
        "schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},
        "banks":[{"id":"b0","title":"Bank","slides":[{
            "id":"bs0","title":"Bank slide",
            "objects":[{"id":"bt","kind":{"type":"text","text":"%BankMissing%"},"frame":{"x":0,"y":0,"w":100,"h":40}}],
            "question":{
                "kind":"matching",
                "prompt":"Match",
                "choices":[],
                "pairs":[{"id":"p0","left":"%PairLeftMissing%","right":"%PairRightMissing%"}]
            }
        }]}],
        "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide","objects":[
            {"id":"runs","kind":{"type":"text","text":"%FallbackIgnored%","runs":[{"text":"%RunOnlyMissing%"}]},"frame":{"x":0,"y":0,"w":120,"h":40}},
            {"id":"tbl","kind":{"type":"table","columns":[1.0],"rows":[{"height":1.0,"cells":[{"text":"%CellMissing%"}]}]},"frame":{"x":0,"y":50,"w":200,"h":60}},
            {"id":"st","kind":{"type":"text","text":"ok"},"states":[{"name":"hover","extras":[
                {"id":"ex_path","kind":{"type":"path","points":[{"x":0,"y":0},{"x":10,"y":0}],"outline":{"color":"#000000","width":1},"text":{"text":"%ExtraPathMissing%","style":{}}},"frame":{"x":0,"y":0,"w":40,"h":40}}
            ]}],"frame":{"x":0,"y":120,"w":120,"h":40}}
        ]}]}]
    }"##;
    let course = Course::from_json(json).expect("valid json");
    let issues = course.validate();
    let var_warnings: Vec<_> = issues
        .iter()
        .filter(|i| i.severity == Severity::Warning && i.message.contains("has no variable called"))
        .map(|i| (i.path.as_str(), i.message.as_str()))
        .collect();

    assert!(
        !var_warnings
            .iter()
            .any(|(_, m)| m.contains("FallbackIgnored")),
        "runs should suppress scanning fallback text: {var_warnings:#?}"
    );
    for (expected_path, expected_var) in [
        ("/scenes/0/slides/0/objects/0", "RunOnlyMissing"),
        ("/scenes/0/slides/0/objects/1", "CellMissing"),
        ("/scenes/0/slides/0/objects/2", "ExtraPathMissing"),
        ("/banks/0/slides/0/objects/0", "BankMissing"),
        ("/banks/0/slides/0/question/pairs/0", "PairLeftMissing"),
        ("/banks/0/slides/0/question/pairs/0", "PairRightMissing"),
    ] {
        assert!(
            var_warnings
                .iter()
                .any(|(p, m)| *p == expected_path && m.contains(expected_var)),
            "missing warning for {expected_var} at {expected_path}; got: {var_warnings:#?}"
        );
    }
}

#[test]
fn a_prompt_object_round_trips_and_a_missing_one_warns() {
    let mut course = Course::from_json(HELLO).expect("hello");
    let raw = course.to_json().expect("serialize");
    assert!(!raw.contains("prompt_object"), "omitted when unset");
    let slide = course.slide_mut("s-quiz").expect("quiz slide");
    let first = slide.objects.first().map(|o| o.id.clone());
    let question = slide.question.as_mut().expect("question");
    question.prompt_object = Some("missing".into());
    let warns = |c: &Course| {
        c.validate()
            .into_iter()
            .filter(|d| d.severity == Severity::Warning && d.message.contains("prompt_object"))
            .count()
    };
    let round_tripped = Course::from_json(&course.to_json().expect("serialize")).expect("parse");
    assert_eq!(warns(&round_tripped), 1);
    assert!(errors(&round_tripped).is_empty());
    if let Some(id) = first {
        let slide = course.slide_mut("s-quiz").expect("quiz slide");
        if let Some(q) = slide.question.as_mut() {
            q.prompt_object = Some(id);
        }
        assert_eq!(warns(&course), 0, "a base-layer object");
    }
}

#[test]
fn an_input_object_round_trips_and_bad_ones_are_errors() {
    let mut course = Course::from_json(HELLO).expect("hello");
    let raw = course.to_json().expect("serialize");
    assert!(!raw.contains("input_object"), "omitted when unset");

    let slide = course.slide_mut("s-quiz").expect("quiz slide");
    let question = slide.question.as_mut().expect("question");
    question.kind = crate::QuestionKind::FillIn;
    question.choices.clear();
    question.accepted = vec!["Paris".to_owned()];
    question.input_object = Some("missing".into());
    let round_tripped = Course::from_json(&course.to_json().expect("serialize")).expect("parse");
    assert!(
        round_tripped
            .validate()
            .iter()
            .any(|d| d.severity == Severity::Error && d.message.contains("input_object")),
        "{:?}",
        round_tripped.validate()
    );

    // On another kind it is refused as well.
    let slide = course.slide_mut("s-quiz").expect("quiz slide");
    let question = slide.question.as_mut().expect("question");
    question.kind = crate::QuestionKind::MultipleChoice;
    assert!(
        course
            .validate()
            .iter()
            .any(|d| d.severity == Severity::Error && d.message.contains("input_object")),
        "{:?}",
        course.validate()
    );
}

#[test]
fn m49_s1_group_animation_roundtrips_and_omits_when_unset() {
    let mut course = Course::from_json(HELLO).expect("parse hello");
    let minimal = make_group("g-min", false, "normal");
    assert!(!minimal.has_animation());
    assert!(minimal.is_plain_empty());

    let animated = crate::Group {
        id: "g-anim".into(),
        name: String::new(),
        interactive: false,
        initial_state: "normal".into(),
        focus_order: None,
        description: None,
        entrance: Some(crate::Animation {
            effect: crate::AnimEffect::new("fade"),
            duration_ms: 400,
            easing: crate::Easing::EaseOut,
            sequence: Default::default(),
            paragraph_starts_ms: None,
        }),
        exit: Some(crate::Animation {
            effect: crate::AnimEffect::new("zoom"),
            duration_ms: 300,
            easing: crate::Easing::EaseIn,
            sequence: Default::default(),
            paragraph_starts_ms: None,
        }),
        emphasis: vec![crate::Emphasis::new("pulse", 500)],
    };
    assert!(animated.has_animation());
    assert!(!animated.is_plain_empty());

    course.scenes[0].slides[0].groups = vec![minimal.clone(), animated.clone()];
    let json = course.to_json().expect("serialize");
    let value: serde_json::Value = serde_json::from_str(&json).expect("json");
    let arr = value["scenes"][0]["slides"][0]["groups"]
        .as_array()
        .expect("groups array");
    let min_obj = arr[0].as_object().expect("min group");
    assert!(!min_obj.contains_key("entrance"));
    assert!(!min_obj.contains_key("exit"));
    assert!(!min_obj.contains_key("emphasis"));

    let reparsed = Course::from_json(&json).expect("reparse");
    assert_eq!(reparsed.scenes[0].slides[0].groups, vec![minimal, animated]);
}

#[test]
fn m49_s1_group_animation_validation_checks_durations_and_windows() {
    let mut course = Course::from_json(HELLO).expect("parse hello");
    let slide = &mut course.scenes[0].slides[0];
    slide.duration_ms = 2000;
    for i in 0..2 {
        let mut o = slide.objects[0].clone();
        o.id = format!("m{i}");
        o.group = Some("g-anim".into());
        o.timing = crate::Timing {
            start_ms: 100,
            end_ms: Some(400),
        };
        slide.objects.push(o);
    }

    // Duration 0 and 60001 errors + window overflow warning.
    let mut bad_emp = crate::Emphasis::new("pulse", 1500);
    bad_emp.duration_ms = 60_001;
    slide.groups.push(crate::Group {
        id: "g-anim".into(),
        name: String::new(),
        interactive: false,
        initial_state: "normal".into(),
        focus_order: None,
        description: None,
        entrance: Some(crate::Animation {
            effect: crate::AnimEffect::new("fade"),
            duration_ms: 0,
            easing: crate::Easing::EaseOut,
            sequence: Default::default(),
            paragraph_starts_ms: None,
        }),
        exit: Some(crate::Animation {
            effect: crate::AnimEffect::new("fade"),
            duration_ms: 500,
            easing: crate::Easing::EaseIn,
            sequence: Default::default(),
            paragraph_starts_ms: None,
        }),
        emphasis: vec![bad_emp],
    });
    let report = course.validate();
    assert!(
        report
            .iter()
            .any(|e| e.severity == Severity::Error && e.path.ends_with("entrance/duration_ms"))
    );
    assert!(
        report
            .iter()
            .any(|e| e.severity == Severity::Error && e.path.ends_with("emphasis/0/duration_ms"))
    );
    assert!(
        report
            .iter()
            .any(|w| w.severity == Severity::Warning && w.message.contains("group \"g-anim\""))
    );

    // Valid non-interactive animated group on a master is allowed; interactive is rejected.
    let mut master = course.scenes[0].slides[0].clone();
    master.id = "master1".into();
    master.triggers.clear();
    master.layers.clear();
    master.question = None;
    master.groups[0].entrance = Some(crate::Animation {
        effect: crate::AnimEffect::new("fade"),
        duration_ms: 200,
        easing: crate::Easing::EaseOut,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });
    master.groups[0].exit = None;
    master.groups[0].emphasis.clear();

    let mut clean_course = Course::from_json(HELLO).expect("parse hello");
    clean_course.masters.push(master);
    let master_errors: Vec<_> = clean_course
        .validate()
        .into_iter()
        .filter(|e| e.severity == Severity::Error)
        .collect();
    assert!(
        master_errors.is_empty(),
        "non-interactive animated group on master should be valid: {master_errors:?}"
    );

    clean_course.masters[0].groups[0].interactive = true;
    let interactive_master_report = clean_course.validate();
    assert!(
        interactive_master_report
            .iter()
            .all(|e| e.severity != Severity::Error),
        "interactive group on a master is valid (M76): {interactive_master_report:?}"
    );
}

#[test]
fn m49_s1_group_frame_and_timing_handle_hostile_bounds() {
    let mut course = Course::from_json(HELLO).expect("parse hello");
    let slide = &mut course.scenes[0].slides[0];

    let mut o1 = slide.objects[0].clone();
    o1.id = "gm1".into();
    o1.group = Some("g-bounds".into());
    o1.frame = crate::Rect {
        x: 10.0,
        y: 20.0,
        w: 30.0,
        h: 40.0,
    };
    o1.timing = crate::Timing {
        start_ms: 500,
        end_ms: Some(1500),
    };

    let mut o2 = o1.clone();
    o2.id = "gm2".into();
    o2.frame = crate::Rect {
        x: f32::MAX,
        y: 0.0,
        w: f32::MAX,
        h: 10.0,
    };
    o2.timing = crate::Timing {
        start_ms: 200,
        end_ms: None,
    };

    slide.objects.push(o1);
    slide.objects.push(o2);

    // Overflowing member frame is skipped; valid member frame is preserved.
    let frame = slide.group_frame("g-bounds", None).expect("finite frame");
    assert_eq!(
        frame,
        crate::Rect {
            x: 10.0,
            y: 20.0,
            w: 30.0,
            h: 40.0,
        }
    );
    let timing = slide.group_timing("g-bounds", None).expect("group timing");
    assert_eq!(timing.start_ms, 200);
    assert_eq!(timing.end_ms, None);

    // Two finite frames whose span overflows f32 return None rather than inf width.
    let mut o3 = slide.objects[0].clone();
    o3.id = "gm3".into();
    o3.group = Some("g-span".into());
    o3.frame = crate::Rect {
        x: -2.0e38,
        y: 0.0,
        w: 10.0,
        h: 10.0,
    };
    let mut o4 = o3.clone();
    o4.id = "gm4".into();
    o4.frame = crate::Rect {
        x: 2.0e38,
        y: 0.0,
        w: 10.0,
        h: 10.0,
    };
    slide.objects.push(o3);
    slide.objects.push(o4);
    assert_eq!(slide.group_frame("g-span", None), None);
}

#[test]
fn m53_b21_video_poster_rejects_traversal_empty_and_non_image() {
    for bad in ["", "../evil.png", "/abs.png", "clip.mp4"] {
        let mut c = Course::from_json(HELLO).unwrap();
        let slide = &mut c.scenes[0].slides[0];
        let mut v = slide.objects[0].clone();
        v.id = "vid-1".into();
        v.kind = serde_json::from_value(serde_json::json!({
            "type": "video",
            "src": "intro.mp4",
            "poster": bad
        }))
        .unwrap();
        slide.objects.push(v);
        let issues = c.validate();
        assert!(
            issues
                .iter()
                .any(|i| i.severity == Severity::Error && i.path.ends_with("/kind/poster")),
            "expected kind/poster error for {bad:?}, got {issues:#?}"
        );
    }
}

#[test]
fn m53_b21_video_poster_accepts_valid_image_paths() {
    for good in ["media/poster.png", "poster.svg", "thumb.jpg", "frame.webp"] {
        let mut c = Course::from_json(HELLO).unwrap();
        let slide = &mut c.scenes[0].slides[0];
        let mut v = slide.objects[0].clone();
        v.id = "vid-1".into();
        v.kind = serde_json::from_value(serde_json::json!({
            "type": "video",
            "src": "intro.mp4",
            "poster": good
        }))
        .unwrap();
        slide.objects.push(v);
        let errs = errors(&c);
        assert!(
            errs.is_empty(),
            "expected no errors for poster {good:?}, got {errs:#?}"
        );
    }
}

#[test]
fn m53_b56_non_finite_opacity_and_shadow_repair_to_defaults() {
    assert_eq!(crate::clamp_opacity(f32::INFINITY), 1.0);
    assert_eq!(crate::clamp_opacity(f32::NEG_INFINITY), 1.0);
    assert_eq!(crate::clamp_opacity(f32::NAN), 1.0);
    assert_eq!(crate::clamp_opacity(0.5), 0.5);
    assert_eq!(crate::clamp_opacity(2.0), 1.0);
    assert_eq!(crate::clamp_opacity(-1.0), 0.0);

    // Shadow offset_x, offset_y, and blur use finite_clamp(..., 0.0) when deserialized.
    #[derive(Clone)]
    enum Val {
        Str(&'static str),
        F32(f32),
    }
    impl<'de> serde::de::IntoDeserializer<'de, serde::de::value::Error> for Val {
        type Deserializer = Self;
        fn into_deserializer(self) -> Self {
            self
        }
    }
    impl<'de> serde::Deserializer<'de> for Val {
        type Error = serde::de::value::Error;
        fn deserialize_any<V: serde::de::Visitor<'de>>(
            self,
            visitor: V,
        ) -> Result<V::Value, Self::Error> {
            match self {
                Self::Str(s) => visitor.visit_str(s),
                Self::F32(f) => visitor.visit_f32(f),
            }
        }
        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
            bytes byte_buf option unit unit_struct newtype_struct seq tuple
            tuple_struct map struct enum identifier ignored_any
        }
    }
    let de = serde::de::value::MapDeserializer::<_, serde::de::value::Error>::new(
        [
            ("color", Val::Str("#000000")),
            ("offset_x", Val::F32(f32::INFINITY)),
            ("offset_y", Val::F32(f32::NEG_INFINITY)),
            ("blur", Val::F32(f32::INFINITY)),
        ]
        .into_iter(),
    );
    let shadow: crate::Shadow = serde::Deserialize::deserialize(de).unwrap();
    assert_eq!(shadow.offset_x, 0.0);
    assert_eq!(shadow.offset_y, 0.0);
    assert_eq!(shadow.blur, 0.0);
}

#[test]
fn m53_b56_open_path_fill_style_and_no_duplicate_state_extra_error() {
    let mut c = Course::from_json(HELLO).unwrap();
    let slide = &mut c.scenes[0].slides[0];
    let mut path_obj = slide.objects[0].clone();
    path_obj.id = "open-path".into();
    path_obj.kind = serde_json::from_value(serde_json::json!({
        "type": "path",
        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 }],
        "closed": false,
        "outline": { "color": "#000000", "width": 2.0 },
        "fill_style": {
            "type": "linear",
            "angle": 0.0,
            "stops": [
                { "color": "#FF0000", "position": 0.0 },
                { "color": "#0000FF", "position": 1.0 }
            ]
        }
    }))
    .unwrap();
    slide.objects.push(path_obj);
    let errs = errors(&c);
    assert!(
        errs.iter().any(|e| e.contains("fill_style")),
        "expected open path fill_style error, got {errs:#?}"
    );

    // StateExtraKind::Path with invalid fill_style (1 stop) must report the fill_style error once, not twice.
    let mut c2 = Course::from_json(HELLO).unwrap();
    let obj = &mut c2.scenes[0].slides[0].objects[0];
    let state_def: crate::StateDef = serde_json::from_value(serde_json::json!({
        "name": "Hover",
        "extras": [{
            "id": "ex-1",
            "frame": { "x": 0, "y": 0, "w": 100, "h": 100 },
            "kind": {
                "type": "path",
                "points": [
                    { "x": 0.0, "y": 0.0 },
                    { "x": 1.0, "y": 0.0 },
                    { "x": 1.0, "y": 1.0 }
                ],
                "closed": true,
                "outline": { "color": "#000000", "width": 2.0 },
                "fill_style": {
                    "type": "linear",
                    "angle": 0.0,
                    "stops": [{ "color": "#FF0000", "position": 0.0 }]
                }
            }
        }]
    }))
    .unwrap();
    obj.states.push(state_def);
    let stop_errs: Vec<_> = errors(&c2)
        .into_iter()
        .filter(|e| e.contains("stops"))
        .collect();
    assert_eq!(
        stop_errs.len(),
        1,
        "expected exactly 1 stops error, got {stop_errs:#?}"
    );
}

#[test]
fn m53_b56_clock_transition_spokes_and_slide_layer_cue_points_validation() {
    let mut c = Course::from_json(HELLO).unwrap();
    let slide = &mut c.scenes[0].slides[0];
    slide.transition = Some(crate::Transition {
        effect: crate::TransitionEffect::Clock { spokes: 5 },
        duration_ms: 500,
    });
    slide.cue_points = vec![
        crate::SlideCue {
            id: "bad id!".into(),
            name: "   ".into(),
            at_ms: 100,
        },
        crate::SlideCue {
            id: "dup".into(),
            name: "First".into(),
            at_ms: 200,
        },
        crate::SlideCue {
            id: "dup".into(),
            name: "Second".into(),
            at_ms: 300,
        },
    ];
    let layer_idx = slide.layers.len();
    let layer: crate::Layer = serde_json::from_value(serde_json::json!({
        "id": "layer-1",
        "name": "Layer 1",
        "cue_points": [{ "id": "", "name": "", "at_ms": 50 }]
    }))
    .unwrap();
    slide.layers.push(layer);
    let errs = errors(&c);
    assert!(
        errs.iter().any(|e| e.contains("transition/spokes")),
        "expected transition/spokes error, got {errs:#?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("/cue_points/0/id") && e.contains("must be 1-128")),
        "expected slide cue 0 id error, got {errs:#?}"
    );
    assert!(
        errs.iter().any(|e| e.contains("/cue_points/0/name")),
        "expected slide cue 0 name error, got {errs:#?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("/cue_points/2/id") && e.contains("duplicate")),
        "expected slide cue 2 duplicate id error, got {errs:#?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains(&format!("/layers/{layer_idx}/cue_points/0/id"))),
        "expected layer cue 0 id error, got {errs:#?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains(&format!("/layers/{layer_idx}/cue_points/0/name"))),
        "expected layer cue 0 name error, got {errs:#?}"
    );

    // Valid spokes (1, 2, 3, 4, 8) and valid cue_points pass.
    for spokes in [1, 2, 3, 4, 8] {
        let mut valid = Course::from_json(HELLO).unwrap();
        valid.scenes[0].slides[0].transition = Some(crate::Transition {
            effect: crate::TransitionEffect::Clock { spokes },
            duration_ms: 500,
        });
        valid.scenes[0].slides[0].cue_points = vec![crate::SlideCue {
            id: "cue-1".into(),
            name: "Intro".into(),
            at_ms: 100,
        }];
        assert_eq!(errors(&valid), Vec::<String>::new(), "spokes={spokes}");
    }
}

#[test]
fn m54_i03_validate_cue_past_timeline_names_slide_or_layer_timeline() {
    let mut course = course_with_media(crate::ObjectKind::Video {
        src: "clip.mp4".into(),
        autoplay: false,
        captions: None,
        volume: 1.0,
        trim: None,
        cuts: Vec::new(),
        splits: Vec::new(),
        cues: vec![crate::Cue {
            id: "cue1".into(),
            at_ms: 10_000.0,
            name: "Past timeline".into(),
            pause: false,
        }],
        poster: None,
        compression: None,
        new_window: false,
        fade_in_ms: 0,
        fade_out_ms: 0,
        controls: crate::VideoControls::None,
        rate: 1.0,
        loop_playback: false,
        caption_tracks: Vec::new(),
    });
    course.scenes[0].slides[0].duration_ms = 5_000;
    let e = errors(&course);
    assert!(
        e.iter()
            .any(|m| m.contains("timeline") && m.contains("5000 ms")),
        "{e:?}"
    );
    assert!(
        e.iter().all(|m| !m.contains("video's known duration")),
        "{e:?}"
    );
}

fn m109_s9_cue_course(
    trim: Option<crate::Trim>,
    cuts: Vec<crate::MediaCut>,
    cue_ms: f64,
) -> Course {
    let mut course = course_with_media(crate::ObjectKind::Video {
        src: "clip.mp4".into(),
        autoplay: false,
        captions: None,
        volume: 1.0,
        trim,
        cuts,
        splits: Vec::new(),
        cues: vec![crate::Cue {
            id: "cue1".into(),
            at_ms: cue_ms,
            name: "Late cue".into(),
            pause: false,
        }],
        poster: None,
        compression: None,
        new_window: false,
        fade_in_ms: 0,
        fade_out_ms: 0,
        controls: crate::VideoControls::None,
        rate: 1.0,
        loop_playback: false,
        caption_tracks: Vec::new(),
    });
    course.scenes[0].slides[0].duration_ms = 40_000;
    course
}

fn m109_s9_warnings(c: &Course) -> Vec<String> {
    c.validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Warning)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect()
}

#[test]
fn m109_s9_cue_after_removed_part_validates_against_clip_time() {
    // File time 45000 with 22700 ms removed plays at clip time 22300,
    // well inside a 40 s slide: valid, where file time was past it.
    let course = m109_s9_cue_course(
        None,
        vec![crate::MediaCut {
            start_ms: 10_000,
            end_ms: 32_700,
        }],
        45_000.0,
    );
    let e = errors(&course);
    assert!(
        !e.iter()
            .any(|m| m.contains("cue") && m.contains("timeline duration")),
        "{e:?}"
    );
    assert!(e.is_empty(), "{e:?}");
}

#[test]
fn m109_s9_cue_whose_clip_time_is_past_timeline_is_still_an_error() {
    // File 65000, removed 22700 -> clip 42300 > 40000 timeline.
    let course = m109_s9_cue_course(
        None,
        vec![crate::MediaCut {
            start_ms: 10_000,
            end_ms: 32_700,
        }],
        65_000.0,
    );
    let e = errors(&course);
    assert!(
        e.iter().any(|m| m.contains("42300") && m.contains("40000")),
        "{e:?}"
    );
    // Trim start alone also moves the author-seen time.
    let course = m109_s9_cue_course(
        Some(crate::Trim {
            start_ms: 20_000,
            end_ms: None,
        }),
        Vec::new(),
        65_000.0,
    );
    let e = errors(&course);
    assert!(
        e.iter().any(|m| m.contains("45000") && m.contains("40000")),
        "{e:?}"
    );
}

#[test]
fn m109_s9_removed_and_trimmed_off_cues_only_warn() {
    // Inside the removed part: only the removed-part warning, no error.
    let course = m109_s9_cue_course(
        None,
        vec![crate::MediaCut {
            start_ms: 10_000,
            end_ms: 32_700,
        }],
        20_000.0,
    );
    assert!(errors(&course).is_empty(), "{:?}", errors(&course));
    let w = m109_s9_warnings(&course);
    assert!(
        w.iter()
            .any(|m| m.contains("inside a removed part") && m.contains("cue1")),
        "{w:?}"
    );
    // Before the trim start: warns by name, never blocks publishing.
    let course = m109_s9_cue_course(
        Some(crate::Trim {
            start_ms: 20_000,
            end_ms: Some(90_000),
        }),
        Vec::new(),
        10_000.0,
    );
    assert!(errors(&course).is_empty(), "{:?}", errors(&course));
    let w = m109_s9_warnings(&course);
    assert!(
        w.iter()
            .any(|m| m.contains("outside the trimmed clip") && m.contains("cue1")),
        "{w:?}"
    );
    // Exactly at a cut's end is kept: file 32700 is clip 10000 here.
    let course = m109_s9_cue_course(
        None,
        vec![crate::MediaCut {
            start_ms: 10_000,
            end_ms: 32_700,
        }],
        32_700.0,
    );
    assert!(errors(&course).is_empty(), "{:?}", errors(&course));
}

#[test]
fn m109_s9_plain_clip_cue_comparison_is_unchanged() {
    let course = m109_s9_cue_course(None, Vec::new(), 45_000.0);
    let e = errors(&course);
    assert!(
        e.iter().any(|m| m
            .contains("cue at 45000 ms is past the slide or layer timeline duration of 40000 ms")),
        "{e:?}"
    );
    let course = m109_s9_cue_course(None, Vec::new(), 39_000.0);
    assert!(errors(&course).is_empty(), "{:?}", errors(&course));
}

#[test]
fn a_timeline_target_round_trips_and_must_name_a_layer_of_the_slide() {
    use crate::TimelineTarget;
    let mut course = Course::from_json(HELLO).expect("hello");
    let slide = course.slide_mut("s-intro").expect("intro slide");
    slide.triggers.push(crate::Trigger {
        when: crate::Event::TimelineStarts { layer: None },
        action: crate::Action::ResumeTimeline {
            timeline: Some(TimelineTarget::Slide),
        },
        condition: None,
        disabled: false,
    });
    slide.triggers.push(crate::Trigger {
        when: crate::Event::TimelineStarts { layer: None },
        action: crate::Action::PauseTimeline {
            timeline: Some(TimelineTarget::Layer("missing-layer".into())),
        },
        condition: None,
        disabled: false,
    });
    let raw = course.to_json().expect("serialize");
    assert!(raw.contains("\"timeline\": \"slide\""));
    assert!(raw.contains("\"layer\": \"missing-layer\""));
    let back = Course::from_json(&raw).expect("round-trip");
    let errs = errors(&back);
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("missing-layer"));
}

#[test]
fn a_media_address_names_its_file_and_never_one_outside_the_folder() {
    let src = "docs/my guide é#1.pdf";
    assert_eq!(
        crate::media_url_src(&crate::media_url(src)).as_deref(),
        Some(src)
    );
    for bad in [
        "https://example.com/a.pdf",
        "media/",
        "media/../a.pdf",
        "media/%2e%2E/a.pdf",
        "media/%2Fetc/a.pdf",
        "media/C%3A/a.pdf",
        "media/a%5Cb.pdf",
        "media/a%2",
        "media/a%zz",
        "media/%FF",
    ] {
        assert_eq!(crate::media_url_src(bad), None, "{bad}");
    }
}

#[test]
fn m55c_p1_percent_encode_url_path_keeps_unreserved_and_slashes() {
    let raw = "web/demo-1_a.b~c/AZaz09/index.html";
    assert_eq!(crate::percent_encode_url_path(raw), raw);
    assert_eq!(crate::media_url(raw), format!("media/{raw}"));
}

#[test]
fn m55c_p1_percent_encode_url_path_encodes_special_and_utf8() {
    assert_eq!(
        crate::percent_encode_url_path("a#b%c?d e/café (1).mp4"),
        "a%23b%25c%3Fd%20e/caf%C3%A9%20%281%29.mp4"
    );
    assert_eq!(
        crate::media_url("dir/my video #2 100%?café.mp4"),
        "media/dir/my%20video%20%232%20100%25%3Fcaf%C3%A9.mp4"
    );
}

#[test]
fn m66_button_unstyled_round_trip_is_byte_identical() {
    let raw_course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "btn-unstyled",
            "title": "Unstyled Button",
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "b1",
                        "kind": { "type": "button", "label": "Next", "fill": "#2F6FEB" },
                        "frame": { "x": 10.0, "y": 10.0, "w": 160.0, "h": 48.0 }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");
    let serialized = raw_course.to_json().expect("serialize");
    assert!(!serialized.contains("\"style\""), "{serialized}");
    let back = Course::from_json(&serialized).expect("round-trip");
    assert_eq!(back.to_json().expect("reserialize"), serialized);
}

#[test]
fn m66_button_styled_round_trip_keeps_all_fields() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "btn-styled",
            "title": "Styled Button",
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "b1",
                        "kind": {
                            "type": "button",
                            "label": "Submit",
                            "fill": "#2F6FEB",
                            "style": {
                                "font": "Inter",
                                "size": 24.0,
                                "color": "#FFEEAA",
                                "bold": true,
                                "weight": 700,
                                "italic": true,
                                "underline": true,
                                "strikethrough": true,
                                "letter_spacing": 1.5,
                                "align": "right",
                                "valign": "bottom",
                                "wrap": false,
                                "insets": { "left": 8.0, "top": 4.0, "right": 12.0, "bottom": 6.0 },
                                "direction": "vertical"
                            }
                        },
                        "frame": { "x": 10.0, "y": 10.0, "w": 180.0, "h": 56.0 }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid styled course");
    let raw = course.to_json().expect("serialize");
    let back = Course::from_json(&raw).expect("round-trip");
    let crate::ObjectKind::Button { style, .. } = &back.scenes[0].slides[0].objects[0].kind else {
        panic!("expected button");
    };
    let st = style.as_ref().expect("style preserved");
    assert_eq!(st.font, "Inter");
    assert_eq!(st.size, 24.0);
    assert_eq!(st.color.0, "#FFEEAA");
    assert!(st.bold);
    assert_eq!(st.weight, Some(700));
    assert!(st.italic);
    assert!(st.underline);
    assert!(st.strikethrough);
    assert_eq!(st.letter_spacing, 1.5);
    assert_eq!(st.align, crate::Align::Right);
    assert_eq!(st.valign, crate::VAlign::Bottom);
    assert!(!st.wrap);
    assert_eq!(
        st.insets,
        Some(crate::TextInsets {
            left: 8.0,
            top: 4.0,
            right: 12.0,
            bottom: 6.0
        })
    );
    assert_eq!(st.direction, crate::TextDirection::Vertical);
}

#[test]
fn m66_button_default_style_uses_inter_and_slide_backdrop() {
    let white_bg = crate::effective_slide_background(
        Some(&crate::Color("#FFFFFF".to_owned())),
        Some(&crate::Color("#000000".to_owned())),
    );
    let style = crate::button_default_style(&crate::Color("#00000000".to_owned()), white_bg);
    assert_eq!(style.font, "Inter");
    assert_eq!(style.size, 20.0);
    assert_eq!(style.color.0, "#1F1F1F");
    assert_eq!(style.align, crate::Align::Center);
    assert_eq!(style.valign, crate::VAlign::Middle);
    assert!(style.wrap);
    assert_eq!(style.insets, None);
    assert_eq!(style.direction, crate::TextDirection::Horizontal);
}

#[test]
fn m66_button_validation_rejects_bad_color_size_and_nonfinite_insets() {
    let mut course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "btn-val",
            "title": "Button Validation",
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "b1",
                        "kind": {
                            "type": "button",
                            "label": "Go",
                            "fill": "not-a-color",
                            "style": {
                                "font": "UnknownFont",
                                "size": 0.0,
                                "color": "bad-color",
                                "insets": { "left": -2.0, "top": 0.0, "right": 0.0, "bottom": 0.0 }
                            }
                        },
                        "frame": { "x": 10.0, "y": 10.0, "w": 160.0, "h": 48.0 }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("deserialize");
    let errs = errors(&course);
    assert!(errs.iter().any(|e| e.contains("kind/fill")), "{errs:?}");
    assert!(
        errs.iter().any(|e| e.contains("kind/style/color")),
        "{errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.contains("kind/style/size")),
        "{errs:?}"
    );

    let warnings: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|issue| issue.severity == crate::Severity::Warning)
        .collect();
    assert!(
        warnings.iter().any(|w| w.path.contains("kind/style/font")),
        "{warnings:?}"
    );
    // BH-B11: negative insets are now rejected as errors rather than warnings.
    assert!(
        errs.iter().any(|e| e.contains("kind/style/insets/left")),
        "{errs:?}"
    );

    if let crate::ObjectKind::Button {
        fill,
        style: Some(st),
        ..
    } = &mut course.scenes[0].slides[0].objects[0].kind
    {
        *fill = crate::Color("#2F6FEB".to_owned());
        st.color = crate::Color("#FFFFFF".to_owned());
        st.size = 401.0;
        st.insets = Some(crate::TextInsets {
            left: f32::NAN,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        });
    }
    let errs2 = errors(&course);
    assert!(
        errs2.iter().any(|e| e.contains("kind/style/size")),
        "{errs2:?}"
    );
    assert!(
        errs2.iter().any(|e| e.contains("kind/style/insets/left")),
        "{errs2:?}"
    );

    if let crate::ObjectKind::Button {
        style: Some(st), ..
    } = &mut course.scenes[0].slides[0].objects[0].kind
    {
        st.size = f32::NAN;
        st.insets = None;
    }
    let errs3 = errors(&course);
    assert!(
        errs3.iter().any(|e| e.contains("kind/style/size")),
        "{errs3:?}"
    );
}

#[test]
fn m66_button_find_replace_preserves_style() {
    let mut c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "btn-replace",
            "title": "Button replace",
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [{
                    "id": "b1",
                    "kind": {
                        "type": "button",
                        "label": "Old Label",
                        "fill": "#2F6FEB",
                        "style": { "font": "Inter", "size": 28.0, "color": "#FFFFFF", "bold": true }
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 48.0 }
                }]
            }] }]
        })
        .to_string(),
    )
    .expect("button course");
    let items: Vec<crate::StringItem> = crate::course_strings(&c)
        .into_iter()
        .filter(|item| item.location.object.as_deref() == Some("b1"))
        .collect();
    for item in &items {
        let location = item.location.clone();
        if let Some(crate::StringTarget::Plain(text)) = crate::string_mut(&mut c, &location) {
            *text = "New Label".to_owned();
        }
    }
    let crate::ObjectKind::Button { label, style, .. } = &c.scenes[0].slides[0].objects[0].kind
    else {
        panic!("expected button");
    };
    assert_eq!(label, "New Label");
    let st = style.as_ref().expect("style must be preserved");
    assert_eq!(st.size, 28.0);
    assert!(st.bold);
}

#[test]
fn m67_s2_hotspot_region_label_roundtrip_omits_empty() {
    let empty = crate::HotspotRegion {
        id: "r1".to_owned(),
        shape: crate::HotspotShape::Rect,
        x: 10.0,
        y: 20.0,
        w: 30.0,
        h: 40.0,
        correct: true,
        label: String::new(),
    };
    let empty_json = serde_json::to_string(&empty).expect("serialize empty label region");
    assert!(
        !empty_json.contains("\"label\""),
        "empty label must be omitted: {empty_json}"
    );
    let back_empty: crate::HotspotRegion =
        serde_json::from_str(&empty_json).expect("deserialize empty label region");
    assert_eq!(back_empty, empty);

    let labelled = crate::HotspotRegion {
        id: "r2".to_owned(),
        shape: crate::HotspotShape::Ellipse,
        x: 50.0,
        y: 60.0,
        w: 80.0,
        h: 40.0,
        correct: false,
        label: "Emergency stop".to_owned(),
    };
    let labelled_json = serde_json::to_string(&labelled).expect("serialize labelled region");
    assert!(labelled_json.contains("\"label\":\"Emergency stop\""));
    let back_labelled: crate::HotspotRegion =
        serde_json::from_str(&labelled_json).expect("deserialize labelled region");
    assert_eq!(back_labelled, labelled);
}

#[test]
fn m67_s2_hotspot_region_contains_point_rect_and_ellipse() {
    let rect = crate::HotspotRegion {
        id: "r1".to_owned(),
        shape: crate::HotspotShape::Rect,
        x: 10.0,
        y: 20.0,
        w: 100.0,
        h: 50.0,
        correct: true,
        label: String::new(),
    };
    assert!(rect.contains_point(10.0, 20.0));
    assert!(rect.contains_point(110.0, 70.0));
    assert!(rect.contains_point(60.0, 45.0));
    assert!(!rect.contains_point(9.9, 45.0));
    assert!(!rect.contains_point(60.0, 70.1));
    assert!(!rect.contains_point(f32::NAN, 45.0));
    assert!(!rect.contains_point(60.0, f32::INFINITY));
    assert_eq!(rect.center(), (60.0, 45.0));

    let ellipse = crate::HotspotRegion {
        id: "r2".to_owned(),
        shape: crate::HotspotShape::Ellipse,
        x: 0.0,
        y: 0.0,
        w: 100.0,
        h: 60.0,
        correct: false,
        label: String::new(),
    };
    assert!(ellipse.contains_point(50.0, 30.0));
    assert!(ellipse.contains_point(100.0, 30.0));
    assert!(!ellipse.contains_point(0.0, 0.0));
    assert!(!ellipse.contains_point(95.0, 5.0));

    let zero_w = crate::HotspotRegion {
        w: 0.0,
        ..rect.clone()
    };
    assert!(!zero_w.contains_point(10.0, 20.0));
}

#[test]
fn m76_s2_normalize_youtube_watch_short_and_shorts_with_time() {
    assert_eq!(
        crate::normalize_web_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
        Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://youtu.be/dQw4w9WgXcQ?t=90"),
        Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=90".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://youtube.com/watch?v=dQw4w9WgXcQ&t=1m30s"),
        Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=90".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://youtube.com/shorts/dQw4w9WgXcQ"),
        Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://m.youtube.com/watch?v=dQw4w9WgXcQ&start=45"),
        Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=45".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1h2m3s"),
        Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=3723".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=0"),
        Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=0".to_owned())
    );
}

#[test]
fn m76_s2_normalize_vimeo_and_google_links() {
    assert_eq!(
        crate::normalize_web_url("https://vimeo.com/123456789"),
        Some("https://player.vimeo.com/video/123456789".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://www.vimeo.com/987654/?share=copy"),
        Some("https://player.vimeo.com/video/987654".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://drive.google.com/file/d/ABC_123-xyz/view?usp=sharing"),
        Some("https://drive.google.com/file/d/ABC_123-xyz/preview".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://drive.google.com/file/d/ABC_123/edit"),
        Some("https://drive.google.com/file/d/ABC_123/preview".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://docs.google.com/document/d/doc_1/edit?usp=sharing"),
        Some("https://docs.google.com/document/d/doc_1/preview".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://docs.google.com/spreadsheets/d/sheet-2/edit#gid=0"),
        Some("https://docs.google.com/spreadsheets/d/sheet-2/preview".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://docs.google.com/presentation/d/slide_3/edit"),
        Some("https://docs.google.com/presentation/d/slide_3/preview".to_owned())
    );
}

#[test]
fn m76_s2_normalize_iframe_embed_code_and_amp_decoding() {
    assert_eq!(
        crate::normalize_web_url(
            r#"<iframe width="560" height="315" src="https://www.youtube.com/watch?v=dQw4w9WgXcQ&amp;t=42" title="Video" allowfullscreen></iframe>"#
        ),
        Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=42".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url(
            "<iframe data-src='https://bad.example.com' src='https://example.com/embed?a=1&amp;b=2'></iframe>"
        ),
        Some("https://example.com/embed?a=1&b=2".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("<IFRAME SRC=https://example.com/unquoted>"),
        Some("https://example.com/unquoted".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url(
            r#"  <iframe src="https://example.com/a?x=1&#38;y=2&#x26;z=3"></iframe>  "#
        ),
        Some("https://example.com/a?x=1&y=2&z=3".to_owned())
    );
}

#[test]
fn m76_s2_normalize_rejects_junk_and_non_https() {
    let long_junk = "x".repeat(4096);
    for bad in [
        "",
        "   ",
        "not a url",
        "http://youtube.com/watch?v=abc",
        "javascript:alert(1)",
        "data:text/html,<script>alert(1)</script>",
        "ftp://example.com/file",
        "//example.com/embed",
        "example.com",
        "<iframe></iframe>",
        "<",
        "<a>",
        "<ifram",
        r#"<iframe data-src="https://example.com"></iframe>"#,
        r#"<iframe src="http://example.com"></iframe>"#,
        r#"<iframe src="https://example.com"></iframe>"#[..20].as_ref(),
        "<div>https://example.com</div>",
        long_junk.as_str(),
    ] {
        assert_eq!(
            crate::normalize_web_url(bad),
            None,
            "{bad:?} must be rejected"
        );
    }
}

#[test]
fn m76_s2_web_source_label_shows_site_or_file_name() {
    assert_eq!(
        crate::WebSource::Url {
            url: "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ".into()
        }
        .label(),
        "YouTube"
    );
    assert_eq!(
        crate::WebSource::Url {
            url: "https://player.vimeo.com/video/123456".into()
        }
        .label(),
        "Vimeo"
    );
    assert_eq!(
        crate::WebSource::Url {
            url: "https://drive.google.com/file/d/abc/preview".into()
        }
        .label(),
        "Google Drive"
    );
    assert_eq!(
        crate::WebSource::Url {
            url: "https://docs.google.com/document/d/abc/preview".into()
        }
        .label(),
        "Google Docs"
    );
    assert_eq!(
        crate::WebSource::Url {
            url: "https://docs.google.com/spreadsheets/d/abc/preview".into()
        }
        .label(),
        "Google Sheets"
    );
    assert_eq!(
        crate::WebSource::Url {
            url: "https://docs.google.com/presentation/d/abc/preview".into()
        }
        .label(),
        "Google Slides"
    );
    assert_eq!(
        crate::WebSource::Url {
            url: "https://www.example.com/a".into()
        }
        .label(),
        "example.com"
    );
    assert_eq!(
        crate::WebSource::Folder {
            path: "web/phasor".into(),
            entry: "shm_clockwise_phasor.html".into(),
        }
        .label(),
        "shm_clockwise_phasor.html"
    );
    assert_eq!(
        crate::WebSource::Folder {
            path: "web/site".into(),
            entry: "index.html".into(),
        }
        .label(),
        "site"
    );
    assert_eq!(
        crate::WebSource::Url {
            url: "https://www./a".into()
        }
        .label(),
        "www."
    );
}

#[test]
fn m76_s2_normalize_youtube_edge_cases_and_fragment_time() {
    assert_eq!(
        crate::normalize_web_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ#t=1m10s"),
        Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=70".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ&start=bad&t=30"),
        Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=30".to_owned())
    );
    assert_eq!(
        crate::normalize_web_url("https://www.youtube.com/embed/videoseries?list=PL12345"),
        Some("https://www.youtube.com/embed/videoseries?list=PL12345".to_owned())
    );
}

#[test]
fn m76_s4_toggle_media_serde_and_validation() {
    let raw = r#"{"action":"toggle_media","object":"vid1"}"#;
    let parsed: crate::Action = serde_json::from_str(raw).expect("parse toggle_media");
    assert_eq!(
        parsed,
        crate::Action::ToggleMedia {
            object: "vid1".into()
        }
    );
    let back = serde_json::to_string(&parsed).expect("serialize toggle_media");
    assert_eq!(back, raw);

    let mut c = Course::from_json(HELLO).unwrap();
    let slide = c.slide_mut("s-intro").unwrap();
    for (id, kind) in [
        (
            "aud1",
            serde_json::json!({"type": "audio", "src": "a.mp3", "autoplay": false}),
        ),
        (
            "vid1",
            serde_json::json!({"type": "video", "src": "v.mp4", "autoplay": false}),
        ),
        (
            "lot1",
            serde_json::json!({"type": "lottie", "src": "l.json", "autoplay": false}),
        ),
        ("btn1", serde_json::json!({"type": "button", "label": "Go"})),
    ] {
        let obj: crate::Object = serde_json::from_value(serde_json::json!({
            "id": id,
            "name": id,
            "kind": kind,
            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 }
        }))
        .unwrap();
        slide.objects.push(obj);
    }

    for valid_id in ["aud1", "vid1", "lot1"] {
        let mut c2 = c.clone();
        c2.slide_mut("s-intro").unwrap().triggers.push(Trigger {
            when: Event::TimelineStarts { layer: None },
            action: crate::Action::ToggleMedia {
                object: valid_id.into(),
            },
            condition: None,
            disabled: false,
        });
        assert!(errors(&c2).is_empty(), "{valid_id}: {:?}", errors(&c2));
    }

    // Course.BackgroundAudio: invalid when unset, valid when set.
    let mut c_bg = c.clone();
    c_bg.slide_mut("s-intro").unwrap().triggers.push(Trigger {
        when: Event::TimelineStarts { layer: None },
        action: crate::Action::ToggleMedia {
            object: crate::BACKGROUND_AUDIO_ID.into(),
        },
        condition: None,
        disabled: false,
    });
    assert!(
        errors(&c_bg)
            .iter()
            .any(|m| m.contains("the course has no background audio")),
        "{:?}",
        errors(&c_bg)
    );
    c_bg.background_audio = Some(crate::BackgroundAudio {
        src: "music.mp3".into(),
        volume: 0.5,
        looping: true,
        duck_to: None,
    });
    assert!(errors(&c_bg).is_empty(), "{:?}", errors(&c_bg));

    // Reject missing object and non-media object.
    for bad_id in ["missing-id", "btn1"] {
        let mut c_bad = c.clone();
        c_bad.slide_mut("s-intro").unwrap().triggers.push(Trigger {
            when: Event::TimelineStarts { layer: None },
            action: crate::Action::ToggleMedia {
                object: bad_id.into(),
            },
            condition: None,
            disabled: false,
        });
        assert!(
            !errors(&c_bad).is_empty(),
            "{bad_id} should fail validation"
        );
    }
}

// ---- M76 curved motion paths ------------------------------------------------

fn m76_path(points: &[(f32, f32)]) -> crate::MotionPath {
    crate::MotionPath {
        clock: Default::default(),
        start_ms: None,
        id: "path1".into(),
        points: points.iter().map(|&(x, y)| crate::Point { x, y }).collect(),
        controls: Vec::new(),
        duration_ms: 1000,
        easing: crate::Easing::EaseOut,
        relative: true,
        orient: false,
        reverse: false,
        auto_reverse: false,
        restart: Default::default(),
        repeat: 1,
        speed_px_s: None,
    }
}

fn m76_with_path(path: crate::MotionPath) -> Course {
    let mut c = Course::from_json(HELLO).unwrap();
    let s = c.slide_mut("s-intro").unwrap();
    let obj = s.objects.iter_mut().find(|o| o.id == "btn-start").unwrap();
    obj.motion_paths = vec![path];
    c
}

#[test]
fn motion_path_without_new_keys_round_trips_byte_identical() {
    // The course-model example, as 0.8.7 saved it.
    let src = r#"{"id":"path1","points":[{"x":0.0,"y":0.0},{"x":200.0,"y":0.0}],"duration_ms":1000,"easing":"ease_out","relative":true}"#;
    let path: crate::MotionPath = serde_json::from_str(src).unwrap();
    assert!(path.controls.is_empty());
    assert!(!path.orient && !path.reverse && !path.auto_reverse);
    assert_eq!(serde_json::to_string(&path).unwrap(), src);

    // A whole course with that path saves byte-identical.
    let saved = m76_with_path(path).to_json().unwrap();
    for key in ["controls", "orient", "\"reverse\"", "auto_reverse"] {
        assert!(!saved.contains(key), "{key} written for an old path");
    }
    let again = Course::from_json(&saved).unwrap().to_json().unwrap();
    assert_eq!(again, saved);
}

#[test]
fn motion_path_controls_must_match_segments() {
    let mut path = m76_path(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0)]);
    path.controls = vec![None];
    let e = errors(&m76_with_path(path.clone()));
    assert!(
        e.iter().any(|m| m.contains("motion_paths/0/controls")),
        "{e:?}"
    );
    path.controls = vec![None, None];
    assert_eq!(errors(&m76_with_path(path)), Vec::<String>::new());
}

#[test]
fn motion_path_control_must_be_finite() {
    // JSON has no NaN: serde refuses it.
    let src = r#"{"id":"p","points":[{"x":0.0,"y":0.0},{"x":1.0,"y":0.0}],"controls":[[{"x":NaN,"y":0.0},{"x":0.0,"y":0.0}]]}"#;
    assert!(serde_json::from_str::<crate::MotionPath>(src).is_err());
    // A NaN set in memory, and a control out of range, are validator errors.
    let mut path = m76_path(&[(0.0, 0.0), (100.0, 0.0)]);
    path.controls = vec![Some([
        crate::Point {
            x: f32::NAN,
            y: 0.0,
        },
        crate::Point { x: 0.0, y: 0.0 },
    ])];
    let e = errors(&m76_with_path(path.clone()));
    assert!(
        e.iter().any(|m| m.contains("motion_paths/0/controls/0")),
        "{e:?}"
    );
    path.controls = vec![Some([
        crate::Point { x: 10.0, y: 0.0 },
        crate::Point { x: 0.0, y: 1e6 },
    ])];
    let e = errors(&m76_with_path(path));
    assert!(
        e.iter().any(|m| m.contains("motion_paths/0/controls/0")),
        "{e:?}"
    );
}

#[test]
fn flattened_curve_has_24_steps_per_curve() {
    let mut path = m76_path(&[(0.0, 0.0), (100.0, 100.0)]);
    assert_eq!(path.flattened(), path.points);
    path.controls = vec![Some([
        crate::Point { x: 55.0, y: 0.0 },
        crate::Point { x: 100.0, y: 45.0 },
    ])];
    let flat = path.flattened();
    assert_eq!(flat.len(), 1 + crate::MOTION_CURVE_STEPS);
    assert_eq!(flat.len(), 25);
    assert_eq!(flat.first(), path.points.first());
    assert_eq!(flat.last(), path.points.last());
    assert_eq!(path.segment_controls(0), path.controls[0]);
    assert_eq!(path.segment_controls(1), None);
}

#[test]
fn run_ms_doubles_for_auto_reverse() {
    let mut path = m76_path(&[(0.0, 0.0), (100.0, 0.0)]);
    path.duration_ms = 60_000;
    assert_eq!(path.run_ms(), 60_000);
    path.auto_reverse = true;
    assert_eq!(path.run_ms(), 120_000);
    path.duration_ms = u32::MAX;
    assert_eq!(path.run_ms(), u32::MAX);
}

#[test]
fn restart_course_round_trips() {
    let json = r#"{"action":"restart_course"}"#;
    let action: crate::Action = serde_json::from_str(json).expect("parse");
    assert_eq!(action, crate::Action::RestartCourse { confirm: false });
    assert_eq!(serde_json::to_string(&action).expect("write"), json);
}

// ------------------------------------------------- M76 slide background fill

fn m76_linear(stops: usize) -> crate::FillStyle {
    let stops = (0..stops)
        .map(|i| crate::GradientStop {
            color: crate::Color("#1B3A5C".into()),
            position: i as f32 / (stops.max(2) - 1) as f32,
        })
        .collect();
    crate::FillStyle::Linear { angle: 90.0, stops }
}

#[test]
fn slide_without_background_fill_round_trips() {
    // A 0.8.7 save (no `background_fill`) loads and saves byte-identical.
    let c = Course::from_json(HELLO).unwrap();
    let saved = c.to_json().unwrap();
    assert!(!saved.contains("background_fill"));
    let again = Course::from_json(&saved).unwrap();
    assert_eq!(again.to_json().unwrap(), saved);
    assert!(again.slides().all(|s| s.background_fill.is_none()));

    let mut with_fill = c.clone();
    with_fill.scenes[0].slides[0].background_fill = Some(m76_linear(2));
    let json = with_fill.to_json().unwrap();
    assert!(json.contains("\"background_fill\""));
    assert_eq!(Course::from_json(&json).unwrap(), with_fill);
}

#[test]
fn background_fill_is_validated_like_a_shape_fill() {
    let e = mutate(|c| c.scenes[0].slides[0].background_fill = Some(m76_linear(11)));
    assert!(
        e.iter()
            .any(|m| m.contains("background_fill") && m.contains("stops")),
        "{e:?}"
    );
    let e = mutate(|c| c.scenes[0].slides[0].background_fill = Some(m76_linear(2)));
    assert!(e.is_empty(), "{e:?}");
    let e = mutate(|c| {
        with_master(c, "m1").background_fill = Some(m76_linear(11));
    });
    assert!(
        e.iter()
            .any(|m| m.contains("background_fill") && m.contains("stops")),
        "{e:?}"
    );
    let e = mutate(|c| {
        c.scenes[0].slides[0].background_fill = Some(crate::FillStyle::Picture {
            src: "../escape.png".into(),
            mode: crate::PictureFillMode::Stretch,
            tile_scale: [1.0, 1.0],
        });
    });
    assert!(
        e.iter()
            .any(|m| m.contains("background_fill") && m.contains("src")),
        "{e:?}"
    );
}

#[test]
fn picture_background_is_a_media_reference() {
    use crate::{MediaOwner, MediaRole, MediaScope, visit_course_media};
    let mut c = Course::from_json(HELLO).unwrap();
    c.scenes[0].slides[0].background_fill = Some(crate::FillStyle::Picture {
        src: "media/bg.png".into(),
        mode: crate::PictureFillMode::Fill,
        tile_scale: [1.0, 1.0],
    });
    with_master(&mut c, "m1").background_fill = Some(crate::FillStyle::Picture {
        src: "media/master-bg.png".into(),
        mode: crate::PictureFillMode::Stretch,
        tile_scale: [1.0, 1.0],
    });
    let mut found = Vec::new();
    visit_course_media(&c, MediaScope::AllIncludingTemplates, &mut |r| {
        if let MediaOwner::SlideBackground { slide, .. } = r.owner {
            found.push((r.src.to_owned(), r.role, slide.id.clone()));
        }
    });
    let first = c.scenes[0].slides[0].id.clone();
    assert_eq!(
        found,
        vec![
            ("media/bg.png".to_owned(), MediaRole::PictureFill, first),
            (
                "media/master-bg.png".to_owned(),
                MediaRole::PictureFill,
                "m1".to_owned()
            ),
        ]
    );
    let (files, _) = crate::referenced_media_keys(&c);
    assert!(files.contains("media/bg.png"));
    assert!(files.contains("media/master-bg.png"));
}

#[test]
fn slide_colour_hides_master_fill() {
    let mut c = Course::from_json(HELLO).unwrap();
    with_master(&mut c, "m1").background_fill = Some(m76_linear(2));
    c.scenes[0].slides[0].master = Some("m1".into());
    let slide = c.scenes[0].slides[0].clone();
    assert_eq!(c.slide_background_fill(&slide), Some(&m76_linear(2)));

    c.scenes[0].slides[0].background = Some(crate::Color("#FFFFFF".into()));
    let slide = c.scenes[0].slides[0].clone();
    assert_eq!(c.slide_background_fill(&slide), None);

    let mut own = m76_linear(3);
    if let crate::FillStyle::Linear { angle, .. } = &mut own {
        *angle = 45.0;
    }
    c.scenes[0].slides[0].background_fill = Some(own.clone());
    let slide = c.scenes[0].slides[0].clone();
    assert_eq!(c.slide_background_fill(&slide), Some(&own));
}

#[test]
fn diff_reports_feedback_layout_changes() {
    let a = Course::from_json(HELLO).unwrap();
    let b = crate::diff(&a, &a);
    assert!(b.is_empty(), "identical courses have no diff: {b:#?}");
    let mut with_layouts = a.clone();
    let mut session_course = a.clone();
    // Build layouts through the scaffold the engine's init uses.
    let mut scratch = crate::scaffold::question_slide(
        &a.theme,
        a.slide_size,
        crate::FEEDBACK_LAYOUTS_ID.to_owned(),
        crate::QuestionKind::MultipleChoice,
        "Feedback layouts".to_owned(),
        &|_| {},
    )
    .unwrap();
    scratch.objects.clear();
    scratch.triggers.clear();
    scratch.question = None;
    with_layouts.feedback_layouts = Some(scratch);
    let _ = &mut session_course;
    let changes = crate::diff(&a, &with_layouts);
    assert!(
        changes
            .iter()
            .any(|c| c.summary.contains("feedback layouts")),
        "adding feedback layouts is a diff: {changes:#?}"
    );
    let removed = crate::diff(&with_layouts, &a);
    assert!(
        removed
            .iter()
            .any(|c| c.summary.contains("feedback layouts")),
        "removing feedback layouts is a diff: {removed:#?}"
    );
}

#[test]
fn diff_names_a_background_fill_change_once() {
    let a = Course::from_json(HELLO).unwrap();
    let mut b = a.clone();
    b.scenes[0].slides[0].background_fill = Some(m76_linear(3));
    let changes = crate::diff(&a, &b);
    let fills: Vec<_> = changes
        .iter()
        .filter(|c| c.summary.contains("background fill"))
        .collect();
    assert_eq!(fills.len(), 1, "{changes:#?}");
    assert_eq!(fills[0].summary, "background fill added");
    assert!(!changes.iter().any(|c| c.summary.contains("stops")));
}

/// M76: the font-usage collector lives here (publish calls it); it lists each
/// non-Inter, non-Open Sans face once, in first-use order.
#[test]
fn used_font_weights_matches_publish() {
    let mut c = Course::from_json(HELLO).unwrap();
    c.theme.font = "Century Gothic".into();
    c.theme.heading_font = Some("Open Sans".into());
    c.text_styles.push(crate::NamedTextStyle {
        id: "quote".into(),
        name: "Quote".into(),
        style: crate::TextStyle {
            font: " Lato ".into(),
            bold: true,
            italic: true,
            ..crate::TextStyle::default()
        },
        paragraphs: None,
    });
    c.text_styles.push(crate::NamedTextStyle {
        id: "body".into(),
        name: "Body".into(),
        style: crate::TextStyle {
            font: "Inter".into(),
            ..crate::TextStyle::default()
        },
        paragraphs: None,
    });
    let used = crate::used_font_weights(&c);
    assert_eq!(
        used.first(),
        Some(&("Century Gothic".to_string(), 400, false))
    );
    assert!(used.contains(&("Lato".to_string(), 700, true)), "{used:?}");
    assert!(
        !used
            .iter()
            .any(|(f, _, _)| f == "Inter" || f == "Open Sans"),
        "{used:?}"
    );
    let mut dedup = used.clone();
    dedup.dedup();
    assert_eq!(dedup.len(), used.len());
}

/// M88 review: the caption font is a used font, and a caption style built in code is validated.
#[test]
fn the_caption_font_is_used_and_a_bad_caption_style_is_an_error() {
    let mut c = Course::from_json(HELLO).unwrap();
    c.player.caption_style.font = Some("Georgia".into());
    let used = crate::used_font_weights(&c);
    assert!(
        used.contains(&("Georgia".to_owned(), 400, false)),
        "{used:?}"
    );
    assert!(
        !c.validate()
            .iter()
            .any(|i| i.path.contains("caption_style/font") && i.severity == crate::Severity::Error),
        "an unknown font is a warning, not an error"
    );
    c.player.caption_style.size_permille = 60_000;
    c.player.caption_style.text_color = "red".into();
    let issues = c.validate();
    assert!(
        issues.iter().any(
            |i| i.path.contains("player/caption_style") && i.severity == crate::Severity::Error
        ),
        "{issues:?}"
    );
}

/// M76: the licence beside a course font in its own folder is kept with it.
#[test]
fn font_licence_keys_name_the_ofl_beside_folder_fonts() {
    let mut c = Course::from_json(HELLO).unwrap();
    for src in [
        "fonts/calibri/regular.ttf",
        "fonts/calibri/bold.ttf",
        "fonts/lato.ttf",
        "fonts/a/b/c.ttf",
    ] {
        c.fonts.push(crate::FontFace {
            family: src.into(),
            style: crate::FontStyle::Regular,
            weight: None,
            src: src.into(),
            fallback: false,
        });
    }
    let keys: Vec<String> = crate::font_licence_keys(&c).into_iter().collect();
    assert_eq!(keys, vec!["fonts/calibri/OFL.txt".to_string()]);
}

#[test]
fn static_checks_count_master_triggers() {
    // Player bar off, every slide's own triggers gone; Next and Finish live on the master.
    let mut c = Course::from_json(HELLO).unwrap();
    c.player.show_bar = false;
    c.tracking.quiz = None;
    let m = with_master(&mut c, "m1");
    m.objects = vec![master_button("m-next"), master_button("m-finish")];
    m.triggers = vec![
        click_trigger(
            "m-next",
            crate::Action::JumpToSlide {
                target: crate::SlideTarget::Next,
            },
        ),
        click_trigger("m-finish", crate::Action::SubmitResults),
    ];
    for scene in &mut c.scenes {
        for slide in &mut scene.slides {
            slide.triggers.clear();
            for layer in &mut slide.layers {
                layer.triggers.clear();
            }
            slide.master = Some("m1".into());
        }
    }
    let issues = c.validate();
    assert!(
        !issues.iter().any(|i| i.message.contains("player bar")),
        "{issues:#?}"
    );
    assert!(c.reports_result());
    assert!(
        c.results_slides().next().is_some(),
        "a slide using the master submits results"
    );
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
}

#[test]
fn m87_s1_embed_referrer_policy_video_hosts_only() {
    let send = "strict-origin-when-cross-origin";
    for url in [
        "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
        "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=90",
        "https://www.youtube.com/embed/dQw4w9WgXcQ",
        "https://youtube.com/embed/dQw4w9WgXcQ",
        "https://youtube-nocookie.com/embed/dQw4w9WgXcQ",
        "https://player.vimeo.com/video/123456789",
        "https://vimeo.com/123456789",
        "HTTPS://WWW.YouTube.com/embed/abc",
    ] {
        assert_eq!(crate::embed_referrer_policy(url), send, "{url}");
    }
    for url in [
        "https://example.com/page",
        "https://youtube.com.evil.test/embed/dQw4w9WgXcQ",
        "https://evil.test/youtube.com/embed/dQw4w9WgXcQ",
        "https://notyoutube.com/embed/x",
        "https://youtube.com@evil.test/embed/x",
        "https://vimeo.com.evil.test/123",
        "https://drive.google.com/file/d/abc/preview",
        "http://www.youtube.com/embed/x",
        "",
    ] {
        assert_eq!(crate::embed_referrer_policy(url), "no-referrer", "{url}");
    }
}

#[test]
fn m87_s1_video_watch_url_maps_embeds_to_watch_pages() {
    assert_eq!(
        crate::video_watch_url("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ").as_deref(),
        Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
    );
    assert_eq!(
        crate::video_watch_url("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=90")
            .as_deref(),
        Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=90s")
    );
    assert_eq!(
        crate::video_watch_url("https://www.youtube.com/embed/dQw4w9WgXcQ?start=0").as_deref(),
        Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
    );
    assert_eq!(
        crate::video_watch_url("https://player.vimeo.com/video/123456789").as_deref(),
        Some("https://vimeo.com/123456789")
    );
    assert_eq!(
        crate::youtube_embed_id("https://www.youtube-nocookie.com/embed/abc_-1?start=3").as_deref(),
        Some("abc_-1")
    );
    assert_eq!(
        crate::youtube_embed_id("https://player.vimeo.com/video/1"),
        None
    );
    for url in [
        "https://example.com/embed/abc",
        "https://youtube.com.evil.test/embed/abc",
        "https://www.youtube.com/embed/videoseries?list=PL1",
        "https://www.youtube.com/watch?v=abc",
        "https://player.vimeo.com/video/abc",
        "https://player.vimeo.com/other/12",
        "not a url",
    ] {
        assert_eq!(crate::video_watch_url(url), None, "{url}");
    }
}

#[test]
fn m87_s1_video_chrome_strings_have_defaults() {
    for key in ["videoFileNotice", "watchOnYouTube", "watchOnVimeo"] {
        assert!(crate::chrome_string_default(key).is_some(), "{key}");
    }
}

#[test]
fn set_scoring_per_answer_seeds_points_only_when_all_zero() {
    let mk = |kind: &str, points: u32| -> crate::Question {
        serde_json::from_value(serde_json::json!({
            "kind": kind,
            "prompt": "p",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B", "correct": kind == "multiple_response" },
                { "id": "c", "text": "C", "correct": false }
            ],
            "points": points
        }))
        .unwrap()
    };
    // Multiple choice: the correct choice takes the question's points.
    let mut q = mk("multiple_choice", 10);
    q.set_scoring(crate::Scoring::PerAnswer);
    assert_eq!(q.choices[0].points, 10);
    assert_eq!(q.choices[1].points, 0);
    assert_eq!(q.max_points(), 10);
    // Multiple response: shared among the correct choices, remainder to the first.
    let mut q = mk("multiple_response", 7);
    q.set_scoring(crate::Scoring::PerAnswer);
    assert_eq!((q.choices[0].points, q.choices[1].points), (4, 3));
    assert_eq!(q.max_points(), 7);
    // Already priced choices are kept.
    let mut q = mk("multiple_choice", 10);
    q.choices[2].points = -2;
    q.set_scoring(crate::Scoring::PerAnswer);
    assert_eq!(q.choices[0].points, 0);
    // A mode the kind does not offer is ignored.
    let mut q = mk("multiple_choice", 10);
    q.set_scoring(crate::Scoring::Partial);
    assert_eq!(q.scoring, crate::Scoring::AllOrNothing);
}

#[test]
fn per_answer_worth_nothing_and_misordered_points_warn() {
    let warns = |mutate_q: &dyn Fn(&mut crate::Question)| -> Vec<String> {
        let mut c = Course::from_json(HELLO).unwrap();
        let q = c.slide_mut("s-quiz").unwrap().question.as_mut().unwrap();
        q.scoring = crate::Scoring::PerAnswer;
        mutate_q(q);
        c.validate()
            .iter()
            .filter(|i| i.severity == crate::Severity::Warning)
            .map(|i| i.message.clone())
            .collect()
    };
    let w = warns(&|q| q.choices.iter_mut().for_each(|c| c.points = 0));
    assert!(w.iter().any(|m| m.contains("worth 0")), "{w:?}");
    let w = warns(&|q| {
        for (i, c) in q.choices.iter_mut().enumerate() {
            c.points = if c.correct { 1 } else { 5 + i as i32 };
        }
    });
    assert!(w.iter().any(|m| m.contains("fewer points")), "{w:?}");
    let w = warns(&|q| {
        for c in &mut q.choices {
            c.points = if c.correct { 5 } else { 0 };
        }
    });
    assert!(
        !w.iter()
            .any(|m| m.contains("per_answer") || m.contains("fewer points")),
        "{w:?}"
    );
    // A practice question is worth nothing on purpose: no "worth 0" warning.
    let w = warns(&|q| {
        q.practice = true;
        q.choices.iter_mut().for_each(|c| c.points = 0);
    });
    assert!(!w.iter().any(|m| m.contains("worth 0")), "{w:?}");
}

#[test]
fn m91_t2_audio_video_fade_and_loop_round_trip_and_defaults() {
    let mut course = course_with_media(crate::ObjectKind::Audio {
        src: "sound.wav".into(),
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
    });
    let default_json = course.to_json().unwrap();
    assert!(!default_json.contains("fade_in_ms"));
    assert!(!default_json.contains("fade_out_ms"));
    assert!(!default_json.contains("\"loop\""));

    if let crate::ObjectKind::Audio {
        fade_in_ms,
        fade_out_ms,
        loop_playback,
        ..
    } = &mut course.scenes[0].slides[0].objects.last_mut().unwrap().kind
    {
        *fade_in_ms = 750;
        *fade_out_ms = 1200;
        *loop_playback = true;
    }
    let json = course.to_json().unwrap();
    assert!(json.contains("\"fade_in_ms\": 750"));
    assert!(json.contains("\"fade_out_ms\": 1200"));
    assert!(json.contains("\"loop\": true"));
    let restored = Course::from_json(&json).unwrap();
    assert_eq!(restored, course);

    // Hostile fade > MAX_TRIM_MS clamps on load.
    let hostile = json
        .replace("\"fade_in_ms\": 750", "\"fade_in_ms\": 999999999")
        .replace("\"fade_out_ms\": 1200", "\"fade_out_ms\": 999999999");
    let clamped = Course::from_json(&hostile).unwrap();
    let crate::ObjectKind::Audio {
        fade_in_ms,
        fade_out_ms,
        ..
    } = &clamped.scenes[0].slides[0].objects.last().unwrap().kind
    else {
        panic!("expected audio");
    };
    assert_eq!(*fade_in_ms, crate::MAX_TRIM_MS);
    assert_eq!(*fade_out_ms, crate::MAX_TRIM_MS);

    // Video round-trips fades and `loop`.
    let mut vid_course = course_with_media(crate::ObjectKind::Video {
        src: "clip.mp4".into(),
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
        fade_in_ms: 400,
        fade_out_ms: 600,
        controls: crate::VideoControls::None,
        rate: 1.0,
        loop_playback: false,
        caption_tracks: Vec::new(),
    });
    let vjson = vid_course.to_json().unwrap();
    assert!(vjson.contains("\"fade_in_ms\": 400"));
    assert!(vjson.contains("\"fade_out_ms\": 600"));
    assert!(!vjson.contains("\"loop\""));
    assert_eq!(Course::from_json(&vjson).unwrap(), vid_course);

    let loop_json = vjson.replace("\"fade_in_ms\": 400", "\"fade_in_ms\": 400, \"loop\": true");
    let looping = Course::from_json(&loop_json).unwrap();
    let crate::ObjectKind::Video { loop_playback, .. } =
        &looping.scenes[0].slides[0].objects.last().unwrap().kind
    else {
        panic!("expected video");
    };
    assert!(*loop_playback);
    assert!(looping.to_json().unwrap().contains("\"loop\": true"));

    // Default video omits fade fields.
    if let crate::ObjectKind::Video {
        fade_in_ms,
        fade_out_ms,
        ..
    } = &mut vid_course.scenes[0].slides[0]
        .objects
        .last_mut()
        .unwrap()
        .kind
    {
        *fade_in_ms = 0;
        *fade_out_ms = 0;
    }
    let vdefault = vid_course.to_json().unwrap();
    assert!(!vdefault.contains("fade_in_ms"));
    assert!(!vdefault.contains("fade_out_ms"));
}

#[test]
fn m91_t4_text_caps_underline_tabs_columns_round_trip_and_compat() {
    use crate::{
        Color, Paragraph, TabStop, TabStopKind, TextCaps, TextRun, TextStyle, UnderlineStyle,
    };

    // Legacy JSON with `"underline": true` loads cleanly with new fields defaulted.
    let legacy: TextStyle = serde_json::from_str(r#"{"underline": true}"#).unwrap();
    assert!(legacy.underline);
    assert_eq!(legacy.caps, TextCaps::None);
    assert_eq!(legacy.underline_style, None);
    assert_eq!(legacy.underline_color, None);
    assert_eq!(legacy.columns, 1);
    assert_eq!(legacy.column_gap, None);

    // Defaults are omitted on serialization.
    let default_style_json = serde_json::to_string(&TextStyle::default()).unwrap();
    assert!(!default_style_json.contains("caps"));
    assert!(!default_style_json.contains("underline_style"));
    assert!(!default_style_json.contains("underline_color"));
    assert!(!default_style_json.contains("columns"));
    assert!(!default_style_json.contains("column_gap"));
    assert_eq!(serde_json::to_string(&Paragraph::default()).unwrap(), "{}");

    // Round-trip of all new fields on TextStyle, TextRun, and Paragraph.
    let style = TextStyle {
        underline: true,
        caps: TextCaps::SmallCaps,
        underline_style: Some(UnderlineStyle::Wavy),
        underline_color: Some(Color("#D92D20".into())),
        columns: 3,
        column_gap: Some(16.0),
        ..TextStyle::default()
    };
    let style_json = serde_json::to_string(&style).unwrap();
    assert_eq!(
        serde_json::from_str::<TextStyle>(&style_json).unwrap(),
        style
    );

    let run = TextRun {
        text: "Hello".into(),
        bold: None,
        weight: None,
        italic: None,
        underline: Some(true),
        strikethrough: None,
        baseline: None,
        letter_spacing: None,
        size: None,
        color: None,
        link: None,
        font: None,
        highlight: None,
        shadow: None,
        caps: Some(TextCaps::AllCaps),
        underline_style: Some(UnderlineStyle::Double),
        underline_color: Some(Color("#123456".into())),
    };
    assert!(!run.is_plain());
    let run_json = serde_json::to_string(&run).unwrap();
    assert_eq!(serde_json::from_str::<TextRun>(&run_json).unwrap(), run);

    let para = Paragraph {
        tab_stops: vec![
            TabStop {
                pos: 72.0,
                kind: TabStopKind::Center,
            },
            TabStop {
                pos: 180.0,
                kind: TabStopKind::Decimal,
            },
        ],
        default_tab_stop: Some(36.0),
        ..Paragraph::default()
    };
    let para_json = serde_json::to_string(&para).unwrap();
    assert_eq!(serde_json::from_str::<Paragraph>(&para_json).unwrap(), para);

    // Hostile JSON values clamp safely on deserialize.
    let clamped_style: TextStyle =
        serde_json::from_str(r#"{"columns": 99, "column_gap": -12.0}"#).unwrap();
    assert_eq!(clamped_style.columns, 3);
    assert_eq!(clamped_style.column_gap, Some(0.0));

    let clamped_zero: TextStyle = serde_json::from_str(r#"{"columns": 0}"#).unwrap();
    assert_eq!(clamped_zero.columns, 1);

    let many_stops: Vec<String> = (0..70)
        .map(|i| format!(r#"{{"pos": {}}}"#, (70 - i) as f32))
        .collect();
    let clamped_para: Paragraph = serde_json::from_str(&format!(
        r#"{{"tab_stops": [{}, {{"pos": -5.0, "kind": "right"}}], "default_tab_stop": 9999.0}}"#,
        many_stops.join(",")
    ))
    .unwrap();
    assert_eq!(clamped_para.tab_stops.len(), crate::MAX_TAB_STOPS);
    assert_eq!(clamped_para.tab_stops[0].pos, 0.0);
    assert_eq!(clamped_para.tab_stops[0].kind, TabStopKind::Right);
    assert_eq!(clamped_para.default_tab_stop, Some(crate::MAX_TAB_INTERVAL));
    assert_m91_t4_hostile_text_validation();
}

fn assert_m91_t4_hostile_text_validation() {
    use crate::{
        Color, NamedTextStyle, ObjectKind, Paragraph, StyleLink, TabStop, TabStopKind, TextRun,
        TextStyle, TimerFormat, apply_named_style, style_link,
    };

    // Hostile programmatic values fail course validation cleanly.
    let mut course = Course::from_json(HELLO).unwrap();
    if let ObjectKind::Text {
        style,
        runs,
        paragraphs,
        ..
    } = &mut course.scenes[0].slides[0].objects[0].kind
    {
        style.underline_color = Some(Color("bad-hex".into()));
        style.columns = 99;
        style.column_gap = Some(f32::NAN);
        runs.push(TextRun {
            text: "x".into(),
            bold: None,
            weight: None,
            italic: None,
            underline: None,
            strikethrough: None,
            baseline: None,
            letter_spacing: None,
            size: None,
            color: None,
            link: None,
            font: None,
            highlight: None,
            shadow: None,
            caps: None,
            underline_style: None,
            underline_color: Some(Color("nope".into())),
        });
        paragraphs.push(Paragraph {
            tab_stops: vec![TabStop {
                pos: f32::NAN,
                kind: TabStopKind::Left,
            }],
            default_tab_stop: Some(0.5),
            ..Paragraph::default()
        });
    }
    let timer_idx = course.scenes[0].slides[0].objects.len();
    let mut timer_obj = course.scenes[0].slides[0].objects[0].clone();
    timer_obj.id = "t-bad-timer".into();
    timer_obj.name = "Bad timer".into();
    timer_obj.kind = ObjectKind::Timer {
        duration_ms: 5_000,
        format: TimerFormat::MmSs,
        autostart: false,
        style: TextStyle {
            underline_color: Some(Color("not-a-color".into())),
            columns: 4,
            column_gap: Some(f32::NAN),
            ..TextStyle::default()
        },
    };
    course.scenes[0].slides[0].objects.push(timer_obj);
    let errs: Vec<String> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == crate::Severity::Error)
        .map(|i| i.path)
        .collect();
    assert!(
        errs.iter().any(|p| p.contains("underline_color")),
        "{errs:?}"
    );
    assert!(errs.iter().any(|p| p.contains("columns")), "{errs:?}");
    assert!(errs.iter().any(|p| p.contains("column_gap")), "{errs:?}");
    assert!(errs.iter().any(|p| p.contains("tab_stops")), "{errs:?}");
    assert!(
        errs.iter().any(|p| p.contains("default_tab_stop")),
        "{errs:?}"
    );
    let timer_prefix = format!("/scenes/0/slides/0/objects/{timer_idx}/kind/style");
    assert!(
        errs.iter()
            .any(|p| p == &format!("{timer_prefix}/underline_color")),
        "{errs:?}"
    );
    assert!(
        errs.iter().any(|p| p == &format!("{timer_prefix}/columns")),
        "{errs:?}"
    );
    assert!(
        errs.iter()
            .any(|p| p == &format!("{timer_prefix}/column_gap")),
        "{errs:?}"
    );

    // Named text style applies and tracks tab_stops and default_tab_stop.
    let mut style_course = Course::from_json(HELLO).unwrap();
    let tab_style = NamedTextStyle {
        id: "tabbed".into(),
        name: "Tabbed".into(),
        style: TextStyle::default(),
        paragraphs: Some(Paragraph {
            tab_stops: vec![TabStop {
                pos: 96.0,
                kind: TabStopKind::Right,
            }],
            default_tab_stop: Some(32.0),
            ..Paragraph::default()
        }),
    };
    style_course.text_styles.push(tab_style.clone());
    assert!(apply_named_style(
        &mut style_course.scenes[0].slides[0].objects[0].kind,
        &tab_style,
        true
    ));
    if let ObjectKind::Text { paragraphs, .. } = &style_course.scenes[0].slides[0].objects[0].kind {
        assert_eq!(
            paragraphs[0].tab_stops,
            vec![TabStop {
                pos: 96.0,
                kind: TabStopKind::Right,
            }]
        );
        assert_eq!(paragraphs[0].default_tab_stop, Some(32.0));
    } else {
        panic!("expected text object");
    }
    assert_eq!(
        style_link(&style_course, &style_course.scenes[0].slides[0].objects[0]),
        StyleLink::Matches
    );
    if let ObjectKind::Text { paragraphs, .. } =
        &mut style_course.scenes[0].slides[0].objects[0].kind
    {
        paragraphs[0].tab_stops[0].pos = 128.0;
    }
    assert_eq!(
        style_link(&style_course, &style_course.scenes[0].slides[0].objects[0]),
        StyleLink::Modified
    );
    if let ObjectKind::Text { paragraphs, .. } =
        &mut style_course.scenes[0].slides[0].objects[0].kind
    {
        paragraphs[0].tab_stops[0].pos = 96.0;
        paragraphs[0].default_tab_stop = Some(64.0);
    }
    assert_eq!(
        style_link(&style_course, &style_course.scenes[0].slides[0].objects[0]),
        StyleLink::Modified
    );
}

#[test]
fn m92_t3_table_flags_round_trip_and_default_omission() {
    let default_table = table_kind(
        vec![0.5, 0.5],
        vec![crate::TableRow {
            height: 1.0,
            cells: vec![table_cell("A"), table_cell("B")],
        }],
    );
    let default_json = serde_json::to_string(&default_table).expect("serialize default table");
    assert!(!default_json.contains("total_row"));
    assert!(!default_json.contains("first_column"));
    assert!(!default_json.contains("last_column"));
    assert!(!default_json.contains("banded_columns"));

    let legacy_json = serde_json::json!({
        "type": "table",
        "columns": [0.5, 0.5],
        "rows": [{ "height": 1.0, "cells": [{ "text": "A" }, { "text": "B" }] }]
    });
    let loaded_legacy: crate::ObjectKind =
        serde_json::from_value(legacy_json).expect("load legacy table");
    let crate::ObjectKind::Table {
        total_row,
        first_column,
        last_column,
        banded_columns,
        ..
    } = loaded_legacy
    else {
        panic!("expected table");
    };
    assert!(!total_row && !first_column && !last_column && !banded_columns);

    let flagged = crate::ObjectKind::Table {
        columns: vec![0.5, 0.5],
        rows: vec![crate::TableRow {
            height: 1.0,
            cells: vec![table_cell("A"), table_cell("B")],
        }],
        borders: crate::TableBorders::default(),
        header_row: true,
        plain_header: false,
        total_row: true,
        first_column: true,
        last_column: true,
        banded_rows: true,
        banded_columns: true,
        style: None,
    };
    let flagged_json = serde_json::to_string(&flagged).expect("serialize flagged table");
    let round_tripped: crate::ObjectKind =
        serde_json::from_str(&flagged_json).expect("deserialize flagged table");
    assert_eq!(round_tripped, flagged);
}

#[test]
fn m92b_t1_motion_path_restart_defaults_omits_and_rejects_unknown() {
    let without_restart = serde_json::json!({
        "id": "p1",
        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 100.0, "y": 0.0 }]
    });
    let parsed: crate::MotionPath =
        serde_json::from_value(without_restart).expect("load MotionPath without restart");
    assert_eq!(parsed.restart, crate::MotionPathRestart::Stay);
    let encoded = serde_json::to_value(&parsed).expect("serialize default restart");
    assert!(
        encoded.get("restart").is_none(),
        "default restart must omit on save: {encoded}"
    );

    for (raw, expected) in [
        ("start_over", crate::MotionPathRestart::StartOver),
        ("continue", crate::MotionPathRestart::Continue),
    ] {
        let json = serde_json::json!({
            "id": "p1",
            "points": [{ "x": 0.0, "y": 0.0 }, { "x": 100.0, "y": 0.0 }],
            "restart": raw
        });
        let mp: crate::MotionPath = serde_json::from_value(json).expect("load restart variant");
        assert_eq!(mp.restart, expected);
        let back = serde_json::to_value(&mp).expect("serialize restart variant");
        assert_eq!(back.get("restart").and_then(|v| v.as_str()), Some(raw));
    }

    let unknown = serde_json::json!({
        "id": "p1",
        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 100.0, "y": 0.0 }],
        "restart": "bogus_mode"
    });
    assert!(
        serde_json::from_value::<crate::MotionPath>(unknown).is_err(),
        "unknown restart value must be rejected"
    );
}

#[test]
fn m92b_t2_move_to_start_defaults_and_validation() {
    let raw = serde_json::json!({
        "action": "move_to_start",
        "object": "o"
    });
    let action: crate::Action = serde_json::from_value(raw).expect("parse move_to_start defaults");
    assert_eq!(
        action,
        crate::Action::MoveToStart {
            object: "o".into(),
            duration_ms: 500,
            easing: crate::Easing::EaseOut,
        }
    );

    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m92b-t2-val",
        "title": "M92b T2 Validation",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1",
            "title": "Master 1",
            "objects": [
                { "id": "mo", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 10.0, "y": 10.0, "w": 50.0, "h": 50.0 } }
            ],
            "triggers": [
                { "when": { "event": "timeline_starts" }, "action": { "action": "move_to_start", "object": "mo" } }
            ]
        }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "master": "m1",
                "objects": [
                    { "id": "o", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 100.0, "y": 100.0, "w": 50.0, "h": 50.0 } },
                    { "id": "mo", "kind": { "type": "shape", "shape": "rectangle", "fill": "#0000FF" }, "frame": { "x": 200.0, "y": 100.0, "w": 50.0, "h": 50.0 } }
                ],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "objects": [
                        { "id": "lo", "kind": { "type": "shape", "shape": "rectangle", "fill": "#00FF00" }, "frame": { "x": 100.0, "y": 100.0, "w": 50.0, "h": 50.0 } }
                    ]
                }],
                "triggers": [
                    { "when": { "event": "timeline_starts" }, "action": { "action": "move_to_start", "object": "o", "duration_ms": 0 } },
                    { "when": { "event": "timeline_starts" }, "action": { "action": "move_to_start", "object": "lo", "duration_ms": 60000 } }
                ]
            }]
        }]
    });
    let course = crate::Course::from_json(&json.to_string()).expect("valid course");
    assert!(
        course
            .validate()
            .iter()
            .all(|i| i.severity != crate::Severity::Error),
        "expected no validation errors: {:?}",
        course.validate()
    );

    // Master resolution renames the master object id inside `MoveToStart`.
    let play = course.for_play();
    let resolved_master_trigger = play.scenes[0].slides[0]
        .triggers
        .iter()
        .find_map(|t| match &t.action {
            crate::Action::MoveToStart { object, .. } if object != "o" && object != "lo" => {
                Some(object.clone())
            }
            _ => None,
        })
        .expect("resolved master move_to_start trigger");
    assert_ne!(resolved_master_trigger, "mo");
    assert!(
        play.scenes[0].slides[0]
            .objects
            .iter()
            .any(|o| o.id == resolved_master_trigger),
        "renamed object {resolved_master_trigger:?} should exist on resolved slide"
    );

    // `duration_ms > 60_000` is rejected.
    let mut bad_dur = course.clone();
    bad_dur.scenes[0].slides[0].triggers[0].action = crate::Action::MoveToStart {
        object: "o".into(),
        duration_ms: 60_001,
        easing: crate::Easing::Linear,
    };
    assert!(
        bad_dur
            .validate()
            .iter()
            .any(|i| i.severity == crate::Severity::Error && i.message.contains("60000")),
        "expected duration_ms > 60000 error"
    );

    // Missing object is rejected.
    let mut bad_obj = course;
    bad_obj.scenes[0].slides[0].triggers[0].action = crate::Action::MoveToStart {
        object: "missing".into(),
        duration_ms: 500,
        easing: crate::Easing::EaseOut,
    };
    assert!(
        bad_obj
            .validate()
            .iter()
            .any(|i| i.severity == crate::Severity::Error && i.message.contains("missing")),
        "expected missing object error"
    );
}

#[test]
fn m96_t1_former_group_round_trips_and_omits_when_none() {
    let mut obj = make_obj(
        "o1",
        crate::ObjectKind::Shape {
            shape: crate::ShapeKind::Rectangle,
            fill: crate::Color("#112233".into()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: vec![],
            reflection: None,
            soft_edge: None,
            effect_3d: None,
        },
        None,
    );

    let json_without = serde_json::to_value(&obj).expect("serialize object without former_group");
    assert!(
        json_without.get("former_group").is_none(),
        "former_group should be omitted when None: {json_without}"
    );
    let back_without: crate::Object =
        serde_json::from_value(json_without).expect("deserialize legacy");
    assert_eq!(back_without.former_group, None);

    obj.former_group = Some("group_7".into());
    let json_with = serde_json::to_value(&obj).expect("serialize object with former_group");
    assert_eq!(json_with["former_group"], "group_7");
    let back_with: crate::Object =
        serde_json::from_value(json_with).expect("deserialize former_group");
    assert_eq!(back_with.former_group.as_deref(), Some("group_7"));
}

#[test]
fn m100_54_normalize_and_automatic_title_rules() {
    assert!(crate::is_automatic_slide_title(""));
    assert!(crate::is_automatic_slide_title("   "));
    assert!(crate::is_automatic_slide_title("Untitled"));
    assert!(crate::is_automatic_slide_title("Untitled slide"));
    assert!(crate::is_automatic_slide_title("Slide 1"));
    assert!(crate::is_automatic_slide_title("  Slide 42  "));
    assert!(!crate::is_automatic_slide_title("Slide"));
    assert!(!crate::is_automatic_slide_title("Slide one"));
    assert!(!crate::is_automatic_slide_title("Slide 1a"));
    assert!(!crate::is_automatic_slide_title("Welcome"));

    assert_eq!(crate::normalize_slide_title_from_text(""), None);
    assert_eq!(crate::normalize_slide_title_from_text("   \n\t  "), None);
    assert_eq!(
        crate::normalize_slide_title_from_text("  Hello   world \n  %user_name%! "),
        Some("Hello world %user_name%!".to_owned())
    );

    let long = format!(
        "{} word",
        "a".repeat(crate::MAX_SLIDE_TITLE_FROM_TEXT_CHARS)
    );
    let normalized = crate::normalize_slide_title_from_text(&long).expect("non-empty");
    assert_eq!(
        normalized.chars().count(),
        crate::MAX_SLIDE_TITLE_FROM_TEXT_CHARS
    );

    let boundary_space = format!(
        "{}   next",
        "a".repeat(crate::MAX_SLIDE_TITLE_FROM_TEXT_CHARS - 1)
    );
    let normalized_boundary =
        crate::normalize_slide_title_from_text(&boundary_space).expect("non-empty");
    assert_eq!(
        normalized_boundary.chars().count(),
        crate::MAX_SLIDE_TITLE_FROM_TEXT_CHARS - 1
    );
    assert!(!normalized_boundary.ends_with(' '));
}

#[test]
fn m100_54_validation_rejects_master_and_warns_without_placeholder() {
    let mut course = Course::from_json(HELLO).expect("valid hello");
    let saved = course.to_json().expect("serialize");
    assert!(
        !saved.contains("title_from_slide"),
        "title_from_slide must be omitted when None"
    );

    let mut master = course.scenes[0].slides[0].clone();
    master.id = "m1".to_owned();
    master.title = "Master 1".to_owned();
    master.objects.clear();
    master.layers.clear();
    master.triggers.clear();
    master.title_from_slide = Some(true);
    course.masters.push(master);
    let issues = course.validate();
    assert!(
        issues.iter().any(|i| {
            i.severity == crate::Severity::Error && i.path.ends_with("/title_from_slide")
        }),
        "master with title_from_slide must be an error: {issues:?}"
    );
    course.masters.clear();

    let mut fb = course.scenes[0].slides[0].clone();
    fb.id = crate::FEEDBACK_LAYOUTS_ID.to_owned();
    fb.objects.clear();
    fb.layers.clear();
    fb.triggers.clear();
    fb.groups.clear();
    fb.cue_points.clear();
    fb.title_from_slide = Some(false);
    course.feedback_layouts = Some(fb);
    let issues = course.validate();
    assert!(
        issues.iter().any(|i| {
            i.severity == crate::Severity::Error && i.path.ends_with("/title_from_slide")
        }),
        "feedback_layouts with title_from_slide must be an error: {issues:?}"
    );
    course.feedback_layouts = None;

    course.scenes[0].slides[0].title_from_slide = Some(true);
    let issues = course.validate();
    assert!(
        issues.iter().any(|i| {
            i.severity == crate::Severity::Warning && i.path.ends_with("/title_from_slide")
        }),
        "play slide with title_from_slide=true and no title placeholder must warn: {issues:?}"
    );
}

#[test]
fn m100_s13a_default_shape_serde_omitted_validation_and_media_ref() {
    use crate::{Autofit, Color, DashStyle, DefaultShapeStyle, FillStyle, Outline, TextStyle};

    let mut course = Course::from_json(HELLO).expect("hello course");
    let json_unset = serde_json::to_string(&course).expect("serialize");
    assert!(
        !json_unset.contains("default_shape"),
        "default_shape must be omitted when None"
    );

    course.editor.default_shape = Some(DefaultShapeStyle {
        fill: Color("#225588".to_owned()),
        fill_style: Some(FillStyle::Picture {
            src: "media/pattern.png".to_owned(),
            mode: crate::PictureFillMode::Tile,
            tile_scale: [1.0, 1.0],
        }),
        outline: Some(Outline {
            color: Color("#112233".to_owned()),
            width: 2.0,
            dash: DashStyle::Solid,
            dash_pattern: None,
            join: crate::LineJoin::Miter,
            miter_limit: Some(4.0),
            cap: Default::default(),
            gradient: None,
        }),
        shadow: None,
        glow: None,
        reflection: None,
        soft_edge: Some(4.0),
        effect_3d: None,
        opacity: 0.85,
        text_style: Some(TextStyle::default()),
        autofit: Some(Autofit::Shrink),
    });

    let json_set = serde_json::to_string(&course).expect("serialize set");
    assert!(json_set.contains("default_shape"));
    let roundtrip: Course = serde_json::from_str(&json_set).expect("deserialize");
    assert_eq!(roundtrip.editor.default_shape, course.editor.default_shape);

    // Media reference tracking in AllIncludingTemplates scope
    let refs = crate::media_references(&course);
    assert!(
        refs.iter().any(|r| r.src == "media/pattern.png"),
        "default_shape picture fill must appear in media_references: {refs:?}"
    );

    // Validation catches invalid opacity, soft_edge, outline, fill color, effect_3d, and text_style insets
    let ds = course.editor.default_shape.as_mut().expect("ds");
    ds.fill = Color("not-a-color".to_owned());
    ds.opacity = 1.5;
    ds.soft_edge = Some(-1.0);
    ds.outline.as_mut().expect("outline").width = 999.0;
    ds.effect_3d = Some(crate::Effect3d {
        rot_x: 999.0,
        ..crate::Effect3d::default()
    });
    ds.text_style.as_mut().expect("text_style").insets = Some(crate::TextInsets {
        left: -5.0,
        ..crate::TextInsets::default()
    });
    let issues = course.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.path == "/editor/default_shape/fill")
    );
    assert!(
        issues
            .iter()
            .any(|i| i.path == "/editor/default_shape/opacity")
    );
    assert!(
        issues
            .iter()
            .any(|i| i.path == "/editor/default_shape/soft_edge")
    );
    assert!(
        issues
            .iter()
            .any(|i| i.path == "/editor/default_shape/outline/width")
    );
    assert!(
        issues
            .iter()
            .any(|i| i.path == "/editor/default_shape/effect_3d/rot_x"),
        "expected /editor/default_shape/effect_3d/rot_x, got: {issues:#?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i.path == "/editor/default_shape/text_style/insets/left"),
        "expected /editor/default_shape/text_style/insets/left, got: {issues:#?}"
    );
}

#[test]
fn m100_s15a_used_fonts_includes_question_only_theme_fonts() {
    let mut course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m100-s15a-qfonts",
        "title": "Question Fonts",
        "theme": {
            "font": "Lato",
            "font_weight": 500,
            "heading_font": "Merriweather",
            "heading_font_weight": 800
        },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "q1",
                "title": "Q1",
                "objects": [],
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Pick one",
                    "choices": [
                        { "id": "a", "text": "Alpha", "correct": true },
                        { "id": "b", "text": "Beta", "correct": false }
                    ]
                }
            }]
        }]
    }))
    .expect("valid course");

    let used = crate::used_font_weights(&course);
    assert!(
        used.contains(&("Lato".to_owned(), 500, false)),
        "expected body font Lato 500 in {used:?}"
    );
    assert!(
        used.contains(&("Merriweather".to_owned(), 800, false)),
        "expected heading font Merriweather 800 in {used:?}"
    );

    // Even when heading_font_weight is unset, question prompt uses bold (700) on heading_font.
    course.theme.heading_font_weight = None;
    let used_default_heading_weight = crate::used_font_weights(&course);
    assert!(
        used_default_heading_weight.contains(&("Merriweather".to_owned(), 700, false)),
        "expected Merriweather 700 for question prompt in {used_default_heading_weight:?}"
    );
}

#[test]
fn a_text_box_fill_saves_only_when_set_and_must_be_a_colour() {
    let course = |fill: serde_json::Value| {
        Course::from_json(
            &serde_json::json!({
                "schema_version": 1,
                "id": "text-fill",
                "title": "Text fill",
                "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                    "id": "s1", "title": "Slide",
                    "objects": [{
                        "id": "t1",
                        "kind": { "type": "text", "text": "Hi", "fill": fill },
                        "frame": { "x": 10.0, "y": 10.0, "w": 160.0, "h": 48.0 }
                    }]
                }]}]
            })
            .to_string(),
        )
        .expect("deserialize")
    };
    let filled = course(serde_json::json!("#D70064"));
    assert!(errors(&filled).is_empty(), "{:?}", errors(&filled));
    assert!(filled.to_json().unwrap().contains("\"fill\": \"#D70064\""));
    let plain = course(serde_json::Value::Null);
    assert!(!plain.to_json().unwrap().contains("\"fill\""));
    let bad = course(serde_json::json!("pink"));
    assert!(
        errors(&bad).iter().any(|e| e.contains("kind/fill")),
        "{:?}",
        errors(&bad)
    );
}

#[test]
fn the_resume_choice_reads_writes_and_is_left_out_when_always() {
    let mut course = Course::from_json(HELLO).expect("hello");
    assert_eq!(course.player.resume, crate::ResumeMode::Always);
    assert!(!course.to_json().expect("json").contains("\"resume\""));
    for (mode, word) in [
        (crate::ResumeMode::Never, "never"),
        (crate::ResumeMode::Ask, "ask"),
    ] {
        course.player.resume = mode;
        let text = course.to_json().expect("json");
        assert!(text.contains(&format!("\"resume\": \"{word}\"")), "{text}");
        let back = Course::from_json(&text).expect("read back");
        assert_eq!(back.player.resume, mode);
    }
    assert!(!course.chrome_string("resumePrompt").is_empty());
}

#[test]
fn m112_s1_default_tracking_saves_byte_identical() {
    use crate::{
        CmpOp, Condition, QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings,
        Value, ValueSource,
    };
    let mut c = Course::from_json(HELLO).expect("parse hello");
    c.tracking = TrackingSettings {
        slides_viewed: Some(SlidesViewedTracking::AtLeast { count: 2 }),
        quiz: Some(QuizTracking {
            slide: Some("s-results".into()),
        }),
        ..Default::default()
    };
    let json = c.to_json().expect("serialize");
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("json");
    let tracking = parsed.get("tracking").expect("tracking present");
    assert!(
        tracking.get("mode").is_none(),
        "default mode=any must be omitted: {tracking}"
    );
    assert!(
        tracking.get("variable").is_none(),
        "default variable=None must be omitted: {tracking}"
    );

    let mut def = Course::from_json(HELLO).expect("parse hello");
    def.tracking = TrackingSettings::default();
    assert!(def.tracking.is_default());
    assert_eq!(def.tracking.enabled_rule_count(), 0);
    assert!(!def.tracking.has_non_quiz_rule());
    let def_json = def.to_json().expect("serialize default");
    assert!(!def_json.contains("\"tracking\""));

    // All mode with a Percent rule and variable condition round-trips cleanly.
    let mut full = Course::from_json(HELLO).expect("parse hello");
    full.variables.push(crate::VariableDef {
        name: "attested".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    full.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::Percent { percent: 80 }),
        quiz: Some(QuizTracking {
            slide: Some("s-results".into()),
        }),
        variable: Some(Condition::Compare {
            variable: "attested".into(),
            op: CmpOp::Eq,
            value: ValueSource::Constant(Value::Bool(true)),
        }),
    };
    assert_eq!(full.tracking.enabled_rule_count(), 3);
    assert!(full.tracking.has_non_quiz_rule());
    assert!(full.reports_result());
    let full_json = full.to_json().expect("serialize full");
    let reparsed = Course::from_json(&full_json).expect("reparse full");
    assert_eq!(reparsed.tracking, full.tracking);
}

#[test]
fn m112_s1_percent_validation_bounds() {
    let base = Course::from_json(HELLO).expect("parse hello");
    for bad in [0u8, 101, 255] {
        let mut c = base.clone();
        c.tracking.slides_viewed = Some(crate::SlidesViewedTracking::Percent { percent: bad });
        let issues = c.validate();
        assert!(
            issues.iter().any(|i| {
                i.severity == Severity::Error && i.path == "/tracking/slides_viewed/percent"
            }),
            "percent {bad} should error at /tracking/slides_viewed/percent: {issues:?}"
        );
    }
    for good in [1u8, 50, 100] {
        let mut c = base.clone();
        c.tracking.slides_viewed = Some(crate::SlidesViewedTracking::Percent { percent: good });
        let errs: Vec<_> = c
            .validate()
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .collect();
        assert!(errs.is_empty(), "percent {good} should validate: {errs:?}");
    }
}

#[test]
fn m112_s1_variable_condition_rejects_object_state_timer_random_empty() {
    use crate::{CmpOp, Condition, Value, ValueSource};
    let mut base = Course::from_json(HELLO).expect("parse hello");
    base.variables.push(crate::VariableDef {
        name: "flag".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    base.variables.push(crate::VariableDef {
        name: "count".into(),
        value: Value::Number(0.0),
        random_start: None,
        empty_when_zero: false,
    });

    let cases: [(&str, Condition); 6] = [
        (
            "object_state",
            Condition::ObjectState {
                object: "obj".into(),
                state: "normal".into(),
                is: true,
            },
        ),
        (
            "timer_var",
            Condition::Compare {
                variable: "Timer.t1.Remaining".into(),
                op: CmpOp::Eq,
                value: ValueSource::Constant(Value::Number(0.0)),
            },
        ),
        (
            "random_rhs",
            Condition::Compare {
                variable: "count".into(),
                op: CmpOp::Eq,
                value: ValueSource::Random {
                    random: crate::RandomRange {
                        min: 1.0.into(),
                        max: 5.0.into(),
                    },
                },
            },
        ),
        ("empty_all", Condition::All(vec![])),
        ("empty_any", Condition::Any(vec![])),
        (
            "unknown_var",
            Condition::Compare {
                variable: "missing_var".into(),
                op: CmpOp::Eq,
                value: ValueSource::Constant(Value::Bool(true)),
            },
        ),
    ];

    for (label, cond) in cases {
        let mut c = base.clone();
        c.tracking.variable = Some(cond);
        let issues = c.validate();
        assert!(
            issues.iter().any(|i| {
                i.severity == Severity::Error && i.path.starts_with("/tracking/variable")
            }),
            "{label}: expected error at /tracking/variable, got {issues:?}"
        );
    }

    // Valid nested depth 32 passes; depth 33 errors.
    let mut ok_cond = Condition::Compare {
        variable: "flag".into(),
        op: CmpOp::Eq,
        value: ValueSource::Constant(Value::Bool(true)),
    };
    for _ in 1..crate::MAX_CONDITION_DEPTH {
        ok_cond = Condition::Not(Box::new(ok_cond));
    }
    let mut ok_c = base.clone();
    ok_c.tracking.variable = Some(ok_cond.clone());
    assert!(ok_c.first_error().is_none(), "{:?}", ok_c.first_error());

    let mut too_deep = base.clone();
    too_deep.tracking.variable = Some(Condition::Not(Box::new(ok_cond)));
    assert!(
        too_deep
            .validate()
            .iter()
            .any(|i| { i.severity == Severity::Error && i.path.starts_with("/tracking/variable") })
    );

    // reports_result() is true when only tracking.variable is set.
    let mut var_only = Course::from_json(
        r#"{
        "schema_version": 1,
        "id": "var-only",
        "title": "Var Only",
        "variables": [{ "name": "done", "value": false }],
        "tracking": {
            "variable": { "compare": { "variable": "done", "op": "eq", "value": true } }
        },
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{ "id": "s1", "title": "One" }] }]
    }"#,
    )
    .expect("var only course");
    assert!(var_only.reports_result());
    var_only.tracking.variable = None;
    assert!(!var_only.reports_result());
}

#[test]
fn m112_s1_all_mode_warns_with_complete_course_trigger() {
    use crate::{Action, CompletionStatus, Event, Trigger};
    let mut base = Course::from_json(HELLO).expect("parse hello");
    base.tracking.mode = crate::TrackingMode::All;

    // No rules enabled under mode=all -> Warning at /tracking.
    let issues = base.validate();
    assert!(
        issues.iter().any(|i| i.severity == Severity::Warning
            && i.path == "/tracking"
            && i.message.contains("no completion rules")),
        "expected no-rules warning: {issues:?}"
    );

    // Enabled complete_course trigger under mode=all -> Warning at /tracking.
    base.tracking.slides_viewed = Some(crate::SlidesViewedTracking::All);
    base.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::TimelineStarts { layer: None },
        action: Action::CompleteCourse {
            status: CompletionStatus::Completed,
        },
        condition: None,
        disabled: false,
    });
    let issues = base.validate();
    assert!(
        issues.iter().any(|i| {
            i.severity == Severity::Warning
                && i.path == "/tracking"
                && i.message.contains("complete_course")
        }),
        "expected complete_course override warning: {issues:?}"
    );
}

#[test]
fn m112_s1_variable_refs_rename_and_logic_guard_cover_tracking_variable() {
    use crate::{
        CmpOp, Condition, PublishScope, SlidesViewedTracking, TrackingMode, Value, ValueSource,
    };
    let mut c = Course::from_json(
        r#"{
        "schema_version": 1,
        "id": "refs-test",
        "title": "Refs Test",
        "variables": [{ "name": "attested", "value": false }],
        "tracking": {
            "mode": "all",
            "slides_viewed": { "mode": "percent", "percent": 50 },
            "quiz": { "slide": "missing_quiz" },
            "variable": { "compare": { "variable": "attested", "op": "eq", "value": true } }
        },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                { "id": "s1", "title": "One" },
                { "id": "s2", "title": "Two" }
            ]
        }]
    }"#,
    )
    .expect("refs course");

    assert_eq!(crate::variable_use_counts(&c).get("attested"), Some(&1));

    // Logic Guard warns about unchanged user variable in tracking.variable.
    let guard_issues = c.validate();
    assert!(
        guard_issues.iter().any(|i| {
            i.severity == Severity::Warning
                && i.path == "/tracking/variable"
                && i.message.contains("attested")
        }),
        "expected Logic Guard unchanged variable warning: {guard_issues:?}"
    );

    // Rename variable updates tracking.variable.
    let renamed = crate::rename_variable(&mut c, "attested", "confirmed");
    assert!(renamed > 0);
    assert_eq!(
        c.tracking.variable,
        Some(Condition::Compare {
            variable: "confirmed".into(),
            op: CmpOp::Eq,
            value: ValueSource::Constant(Value::Bool(true)),
        })
    );
    assert_eq!(crate::variable_use_counts(&c).get("attested"), None);
    assert_eq!(crate::variable_use_counts(&c).get("confirmed"), Some(&1));

    // scoped_for_publish keeps Percent and variable even when quiz is cleared.
    let scoped = c
        .scoped_for_publish(&PublishScope::Slide("s1".into()))
        .expect("scope");
    assert_eq!(scoped.tracking.mode, TrackingMode::All);
    assert_eq!(
        scoped.tracking.slides_viewed,
        Some(SlidesViewedTracking::Percent { percent: 50 })
    );
    assert!(scoped.tracking.variable.is_some());
    assert!(scoped.tracking.quiz.is_none());

    // theme_pack rejects non-default mode=all or variable condition at /tracking.
    let pack_json = r#"{"schema_version":1,"id":"pack-test","title":"Pack","scenes":[]}"#;
    let mut pack_mode = Course::from_json(pack_json).expect("pack");
    pack_mode.tracking.mode = TrackingMode::All;
    assert!(
        crate::theme_pack_course_issues(&pack_mode, &[], &|_| false)
            .iter()
            .any(|i| i.severity == Severity::Error && i.path == "/tracking")
    );
    let mut pack_var = Course::from_json(pack_json).expect("pack");
    pack_var.tracking.variable = Some(Condition::Compare {
        variable: "confirmed".into(),
        op: CmpOp::Eq,
        value: ValueSource::Constant(Value::Bool(true)),
    });
    assert!(
        crate::theme_pack_course_issues(&pack_var, &[], &|_| false)
            .iter()
            .any(|i| i.severity == Severity::Error && i.path == "/tracking")
    );
}

#[test]
fn m112_s3_videos_watched_warns_on_web_video_and_explicit_empty_slide() {
    use crate::{
        NextRequirement, ObjectKind, Severity, SlidePlayerOverrides, WebSource,
        chrome_string_default,
    };

    // Chrome string and JSON round-trip.
    assert_eq!(
        chrome_string_default("nextLockedVideosTooltip"),
        Some("Watch all videos on this slide to continue")
    );
    let encoded = serde_json::to_string(&NextRequirement::VideosWatched).expect("serialize");
    assert_eq!(encoded, r#"{"kind":"videos_watched"}"#);
    let decoded: NextRequirement = serde_json::from_str(&encoded).expect("deserialize");
    assert_eq!(decoded, NextRequirement::VideosWatched);

    // Course-wide VideosWatched on a text-only slide must NOT warn.
    let mut c = Course::from_json(HELLO).expect("hello");
    c.player.next_requires = NextRequirement::VideosWatched;
    let issues = c.validate();
    assert!(
        !issues
            .iter()
            .any(|i| i.message.contains("has no video objects")),
        "course-wide videos_watched must not warn on text-only slides: {issues:?}"
    );

    // Explicit slide override with 0 video objects MUST warn at player/next_requires.
    c.player.next_requires = NextRequirement::Nothing;
    c.scenes[0].slides[0].player = Some(SlidePlayerOverrides {
        next_requires: Some(NextRequirement::VideosWatched),
        ..SlidePlayerOverrides::default()
    });
    let issues = c.validate();
    assert!(
        issues.iter().any(|i| {
            i.severity == Severity::Warning
                && i.path.ends_with("/player/next_requires")
                && i.message.contains("has no video objects")
        }),
        "expected empty-slide warning, got: {issues:?}"
    );

    // Incremental slide validation emits the same warning.
    let mut inc = Course::from_json(HELLO).expect("hello");
    let mut cache = inc.validate_cached();
    inc.scenes[0].slides[0].player = Some(SlidePlayerOverrides {
        next_requires: Some(NextRequirement::VideosWatched),
        ..SlidePlayerOverrides::default()
    });
    let slide_id = inc.scenes[0].slides[0].id.clone();
    assert!(inc.revalidate_slide(&slide_id, &mut cache));
    assert!(
        cache.issues().iter().any(|i| {
            i.severity == Severity::Warning
                && i.path.ends_with("/player/next_requires")
                && i.message.contains("has no video objects")
        }),
        "incremental revalidate_slide should report warning on empty guarded slide: {:?}",
        cache.issues()
    );

    // YouTube and Vimeo web objects warn naming the object.
    for (id, url) in [
        ("yt_obj", "https://www.youtube.com/embed/dQw4w9WgXcQ"),
        ("vm_obj", "https://player.vimeo.com/video/123456"),
    ] {
        let mut wc = Course::from_json(HELLO).expect("hello");
        wc.player.next_requires = NextRequirement::VideosWatched;
        let obj: crate::Object = serde_json::from_value(serde_json::json!({
            "id": id,
            "name": id,
            "kind": {
                "type": "web",
                "source": { "type": "url", "url": url }
            },
            "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
        }))
        .expect("web object");
        assert!(matches!(
            obj.kind,
            ObjectKind::Web {
                source: WebSource::Url { .. },
                ..
            }
        ));
        wc.scenes[0].slides[0].objects.push(obj);
        let issues = wc.validate();
        assert!(
            issues.iter().any(|i| {
                i.severity == Severity::Warning
                    && i.message.contains(id)
                    && i.message.contains(
                        "Web videos (YouTube or Vimeo) cannot be tracked by 'When videos are watched' and will not hold Next."
                    )
            }),
            "expected web video warning for {id}, got: {issues:?}"
        );
    }
}

#[test]
fn m112_s3_videos_watched_warns_on_unstartable_video() {
    use crate::{Action, Event, NextRequirement, Severity, Trigger};

    let make_video = |extra: serde_json::Value| -> crate::Object {
        let mut v = serde_json::json!({
            "id": "v1",
            "name": "Intro Video",
            "kind": {
                "type": "video",
                "src": "assets/intro.mp4"
            },
            "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
        });
        if let Some(obj) = extra.as_object() {
            for (k, val) in obj {
                if k == "editor_hidden" {
                    v[k] = val.clone();
                } else if let Some(kind) = v.get_mut("kind").and_then(|k| k.as_object_mut()) {
                    kind.insert(k.clone(), val.clone());
                }
            }
        }
        serde_json::from_value(v).expect("video object")
    };

    // Plain video with no author click trigger is click-to-play -> does NOT warn (B5).
    let mut c = Course::from_json(HELLO).expect("hello");
    c.player.next_requires = NextRequirement::VideosWatched;
    c.scenes[0].slides[0]
        .objects
        .push(make_video(serde_json::json!({})));
    let issues = c.validate();
    assert!(
        !issues
            .iter()
            .any(|i| i.message.contains("cannot be started")),
        "click-to-play video must not warn as unstartable, got: {issues:?}"
    );

    // An enabled author click trigger that does not play/toggle it blocks click-to-play -> warns.
    let mut intercepted = c.clone();
    intercepted.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::Click {
            object: "v1".into(),
        },
        condition: None,
        action: Action::JumpToSlide {
            target: crate::SlideTarget::Next,
        },
        disabled: false,
    });
    assert!(
        intercepted
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains("cannot be started")),
        "expected unstartable video warning when click trigger intercepts click"
    );

    // Disabled play_media trigger on timeline_starts leaves click-to-play working -> no warning.
    let mut disabled_trig = c.clone();
    disabled_trig.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::TimelineStarts { layer: None },
        condition: None,
        action: Action::PlayMedia {
            object: "v1".into(),
        },
        disabled: true,
    });
    assert!(
        !disabled_trig
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains("cannot be started"))
    );

    // Any start mechanism suppresses the warning.
    for extra in [
        serde_json::json!({ "autoplay": true }),
        serde_json::json!({ "controls": "always" }),
        serde_json::json!({ "controls": "on_hover" }),
        serde_json::json!({ "new_window": true }),
        serde_json::json!({ "editor_hidden": true }),
    ] {
        let mut ok = Course::from_json(HELLO).expect("hello");
        ok.player.next_requires = NextRequirement::VideosWatched;
        ok.scenes[0].slides[0]
            .objects
            .push(make_video(extra.clone()));
        let issues = ok.validate();
        assert!(
            !issues
                .iter()
                .any(|i| i.message.contains("cannot be started")),
            "did not expect warning for {extra}: {issues:?}"
        );
    }

    // Enabled play_media trigger suppresses the warning.
    let mut with_trig = c.clone();
    with_trig.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::TimelineStarts { layer: None },
        condition: None,
        action: Action::PlayMedia {
            object: "v1".into(),
        },
        disabled: false,
    });
    assert!(
        !with_trig
            .validate()
            .iter()
            .any(|i| i.message.contains("cannot be started"))
    );
}

#[test]
fn m112_f1_10_cmi5_all_zero_rules_keeps_mastery_score() {
    let mut c = Course::from_json(HELLO).expect("hello");
    c.quiz = Some(crate::QuizSettings {
        passing_percent: 80,
        ..Default::default()
    });
    c.tracking = crate::TrackingSettings {
        mode: crate::TrackingMode::All,
        slides_viewed: None,
        quiz: None,
        variable: None,
    };
    assert_eq!(c.tracking.enabled_rule_count(), 0);
    assert_eq!(c.cmi5_move_on_and_mastery(), ("Auto", Some(80)));
}

#[test]
fn m112_f2_5_disabled_video_without_enable_or_play_warns() {
    use crate::{Action, Event, NextRequirement, Severity, Trigger};

    let make_video = |extra: serde_json::Value| -> crate::Object {
        let mut v = serde_json::json!({
            "id": "v1",
            "name": "Locked Video",
            "initial_state": "disabled",
            "kind": {
                "type": "video",
                "src": "assets/locked.mp4",
                "controls": "always"
            },
            "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
        });
        if let Some(obj) = extra.as_object() {
            for (k, val) in obj {
                if let Some(kind) = v.get_mut("kind").and_then(|k| k.as_object_mut()) {
                    kind.insert(k.clone(), val.clone());
                }
            }
        }
        serde_json::from_value(v).expect("video")
    };

    let mut c = Course::from_json(HELLO).expect("hello");
    c.player.next_requires = NextRequirement::VideosWatched;
    c.scenes[0].slides[0]
        .objects
        .push(make_video(serde_json::json!({})));
    let issues = c.validate();
    assert!(
        issues.iter().any(|i| {
            i.severity == Severity::Warning
                && i.message.contains("Locked Video")
                && i.message.contains("starts disabled")
        }),
        "expected disabled video warning, got: {issues:?}"
    );

    // An enabled ChangeState trigger that enables it suppresses the warning.
    let mut with_enable = c.clone();
    with_enable.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::TimelineStarts { layer: None },
        condition: None,
        action: Action::ChangeState {
            object: "v1".into(),
            state: "normal".into(),
        },
        disabled: false,
    });
    assert!(
        !with_enable
            .validate()
            .iter()
            .any(|i| i.message.contains("starts disabled")),
        "enabled ChangeState trigger must suppress warning"
    );

    // An enabled ChangeState trigger that sets it back to disabled still warns.
    let mut still_disabled = c.clone();
    still_disabled.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::TimelineStarts { layer: None },
        condition: None,
        action: Action::ChangeState {
            object: "v1".into(),
            state: "disabled".into(),
        },
        disabled: false,
    });
    assert!(
        still_disabled
            .validate()
            .iter()
            .any(|i| i.message.contains("starts disabled"))
    );

    // Autoplay suppresses the warning.
    let mut with_auto = Course::from_json(HELLO).expect("hello");
    with_auto.player.next_requires = NextRequirement::VideosWatched;
    with_auto.scenes[0].slides[0]
        .objects
        .push(make_video(serde_json::json!({ "autoplay": true })));
    assert!(
        !with_auto
            .validate()
            .iter()
            .any(|i| i.message.contains("starts disabled"))
    );
}

#[test]
fn m112_f5_b3_free_nav_menu_note_only_when_menu_shown_and_free() {
    use crate::{NavMode, NextRequirement};
    let mut c = Course::from_json(HELLO).expect("hello");
    c.player.next_requires = NextRequirement::VideosWatched;
    c.player.show_menu = true;
    c.player.navigation = NavMode::Free;
    let issues = c.validate();
    assert!(
        issues.iter().any(|i| {
            i.severity == Severity::Note
                && i.message == "Learners can still pick another slide in the menu. Set navigation to Restricted to prevent this."
        }),
        "expected free navigation note, got: {issues:?}"
    );

    c.player.navigation = NavMode::Restricted;
    assert!(
        !c.validate()
            .iter()
            .any(|i| i.message.contains("Set navigation to Restricted"))
    );

    c.player.navigation = NavMode::Free;
    c.player.show_menu = false;
    assert!(
        !c.validate()
            .iter()
            .any(|i| i.message.contains("Set navigation to Restricted"))
    );
}

#[test]
fn m112_f5_b4_guard_videos_helper_includes_master_and_drawn_respecting_overrides() {
    let c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m112-f5-b4",
            "title": "B4",
            "masters": [{
                "id": "m1",
                "title": "Master",
                "objects": [{
                    "id": "mv",
                    "kind": { "type": "video", "src": "assets/m.mp4" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                }]
            }],
            "banks": [{
                "id": "b1",
                "title": "Bank",
                "slides": [{
                    "id": "bq1",
                    "title": "BQ1",
                    "objects": [{
                        "id": "bv1",
                        "kind": { "type": "video", "src": "assets/b1.mp4" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                    }]
                }, {
                    "id": "bq2",
                    "title": "BQ2 overridden",
                    "player": { "next_requires": { "kind": "nothing" } },
                    "objects": [{
                        "id": "bv2",
                        "kind": { "type": "video", "src": "assets/b2.mp4" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                    }]
                }]
            }],
            "scenes": [{
                "id": "sc1",
                "title": "S",
                "slides": [{
                    "id": "s_master",
                    "title": "Master slide",
                    "master": "m1"
                }, {
                    "id": "s_draw",
                    "title": "Draw slide",
                    "draw": { "bank": "b1", "count": 1 }
                }]
            }]
        })
        .to_string(),
    )
    .expect("course");

    let mv = c.guard_videos_for_slide(&c.scenes[0].slides[0]);
    assert_eq!(mv.len(), 1);
    assert_eq!(mv[0].object.id, "mv");
    assert_eq!(mv[0].source, crate::GuardVideoSource::Master);

    let dv = c.guard_videos_for_slide(&c.scenes[0].slides[1]);
    assert_eq!(dv.len(), 1);
    assert_eq!(dv[0].object.id, "bv1");
    assert_eq!(dv[0].source, crate::GuardVideoSource::DrawnQuestion);
}
