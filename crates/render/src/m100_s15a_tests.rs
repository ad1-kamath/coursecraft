//! M100 s15a: question text uses theme heading/body fonts, long prompts wrap
//! without overlapping choices, and empty Submit shows a visible, once-announced
//! `answerRequired` notice near Submit.

use coursecraft_course::{Course, Theme};
use coursecraft_logic::{Input, Player};
use serde_json::json;

use crate::access::{announcement, build_access_tree};
use crate::compose::{Visual, adjust_question_prompt_layout, compose_authoring};
use crate::font::{install_fonts, question_body_font, question_prompt_font, slide_font_weighted};
use crate::media::{MediaCache, MediaFetch, MediaSource};
use crate::offscreen::{OffscreenRenderer, RenderOptions, render_slide_rgba, render_ui};
use crate::player_frame::PlayerFrame;
use crate::view::SlideView;

struct EmptyMedia;
impl MediaSource for EmptyMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

#[test]
fn m100_s15a_question_visuals_use_theme_fonts_and_weights() {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    let theme = Theme {
        font: "Inter".to_owned(),
        font_weight: Some(500),
        heading_font: Some("Inter".to_owned()),
        heading_font_weight: Some(800),
        ..Theme::default()
    };
    let expected_prompt = slide_font_weighted(&ctx, Some("Inter"), 800, false, 28.0);
    let expected_body = slide_font_weighted(&ctx, Some("Inter"), 500, false, 22.0);
    assert_eq!(
        question_prompt_font(&ctx, Some(&theme), 28.0),
        expected_prompt
    );
    assert_eq!(question_body_font(&ctx, Some(&theme), 22.0), expected_body);

    // Fallback when theme is None matches Inter 700 / 400.
    assert_eq!(
        question_prompt_font(&ctx, None, 28.0),
        slide_font_weighted(&ctx, None, 700, false, 28.0)
    );
    assert_eq!(
        question_body_font(&ctx, None, 22.0),
        slide_font_weighted(&ctx, None, 400, false, 22.0)
    );

    // Render every question kind offscreen (covers thumbnails/PDF/Word/video) without panicking.
    let kinds = [
        json!({
            "kind": "multiple_choice",
            "prompt": "MC prompt",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B", "correct": false }
            ]
        }),
        json!({
            "kind": "matching",
            "prompt": "Match prompt",
            "choices": [],
            "pairs": [{ "id": "p1", "left": "Left", "right": "Right" }]
        }),
        json!({
            "kind": "sequence",
            "prompt": "Seq prompt",
            "choices": [
                { "id": "s1", "text": "First", "correct": true },
                { "id": "s2", "text": "Second", "correct": false }
            ]
        }),
        json!({
            "kind": "word_bank",
            "prompt": "WB prompt",
            "choices": [],
            "word_bank_text": "Hello {world}!",
            "word_bank_distractors": ["mars"]
        }),
        json!({
            "kind": "fill_in",
            "prompt": "Fill prompt",
            "choices": [],
            "accepted": ["yes"]
        }),
        json!({
            "kind": "likert",
            "prompt": "Likert prompt",
            "choices": [
                { "id": "l1", "text": "Agree", "correct": true }
            ]
        }),
    ];
    for q in kinds {
        let course: Course = serde_json::from_value(json!({
            "schema_version": 1,
            "id": "m100-s15a-render-q",
            "title": "Render Q",
            "theme": {
                "font": "Inter",
                "font_weight": 500,
                "heading_font": "Inter",
                "heading_font_weight": 800
            },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Q",
                    "objects": [{
                        "id": "submit_btn",
                        "name": "Submit",
                        "kind": { "type": "button", "label": "Submit" },
                        "frame": { "x": 1000, "y": 620, "w": 180, "h": 48 }
                    }],
                    "question": q
                }]
            }]
        }))
        .expect("valid course");
        let slide = &course.scenes[0].slides[0];
        let img = render_slide_rgba(
            &course,
            &slide.id,
            &RenderOptions {
                width: 640,
                ..Default::default()
            },
            &EmptyMedia,
        )
        .expect("renders");
        assert_eq!(img.width, 640);
    }
}

#[test]
fn m100_s15a_long_prompt_wraps_without_overlapping_choices() {
    let short_course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m100-s15a-short",
        "title": "Short",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Q",
                "objects": [],
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Short prompt?",
                    "choices": [
                        { "id": "a", "text": "Alpha", "correct": true },
                        { "id": "b", "text": "Beta", "correct": false }
                    ]
                }
            }]
        }]
    }))
    .expect("short course");
    let short_slide = &short_course.scenes[0].slides[0];
    let mut short_items = compose_authoring(&short_course, short_slide, None);

    let long_prompt = "This is a very long question prompt that wraps across many lines in the standard slide width so that a fixed 80-pixel prompt box would otherwise overlap the first answer choice row below it. Please read all of this carefully before selecting your answer.";
    let long_course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m100-s15a-long",
        "title": "Long",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Q",
                "objects": [],
                "question": {
                    "kind": "multiple_choice",
                    "prompt": long_prompt,
                    "choices": [
                        { "id": "a", "text": "Alpha", "correct": true },
                        { "id": "b", "text": "Beta", "correct": false },
                        { "id": "c", "text": "Gamma", "correct": false }
                    ]
                }
            }]
        }]
    }))
    .expect("long course");
    let long_slide = &long_course.scenes[0].slides[0];
    let mut long_items = compose_authoring(&long_course, long_slide, None);

    render_ui(1280, 720, 1.0, install_fonts, |ctx| {
        adjust_question_prompt_layout(
            ctx,
            &mut short_items,
            short_slide,
            Some(&short_course.theme),
            short_course.slide_size,
        );
        adjust_question_prompt_layout(
            ctx,
            &mut long_items,
            long_slide,
            Some(&long_course.theme),
            long_course.slide_size,
        );
    })
    .expect("render_ui");

    let short_prompt = short_items
        .iter()
        .find(|it| matches!(it.visual, Visual::Prompt { .. }))
        .expect("prompt");
    let short_choice0 = short_items
        .iter()
        .find(|it| matches!(it.visual, Visual::ChoiceRow { .. }))
        .expect("choice0");
    assert!((short_prompt.rect.min.y - 60.0).abs() < 0.01);
    assert!((short_prompt.rect.height() - 80.0).abs() < 0.01);
    assert!((short_choice0.rect.min.y - 160.0).abs() < 0.01);

    let prompt_item = long_items
        .iter()
        .find(|it| matches!(it.visual, Visual::Prompt { .. }))
        .expect("prompt");
    let choice0_item = long_items
        .iter()
        .find(|it| matches!(it.visual, Visual::ChoiceRow { .. }))
        .expect("choice0");
    assert!(
        prompt_item.rect.height() > 80.0,
        "expected wrapped prompt height > 80, got {}",
        prompt_item.rect.height()
    );
    assert!(
        prompt_item.rect.max.y < choice0_item.rect.min.y,
        "prompt bottom {} must be above choice0 top {}",
        prompt_item.rect.max.y,
        choice0_item.rect.min.y
    );

    // Accessibility tree must also use the adjusted prompt rect so a11y hit
    // boxes match the drawn prompt and do not overlap the shifted choices.
    let mut player = Player::new(&long_course).expect("player");
    player.handle(&Input::Start);
    let mut player_items = crate::compose::compose(&player);
    render_ui(1280, 720, 1.0, install_fonts, |ctx| {
        adjust_question_prompt_layout(
            ctx,
            &mut player_items,
            long_slide,
            Some(&long_course.theme),
            long_course.slide_size,
        );
    })
    .expect("render_ui");
    let frame = PlayerFrame::new();
    let tree = build_access_tree(&player, &frame, &player_items, false, false);
    let prompt_node = tree
        .nodes
        .iter()
        .find(|n| n.key == "prompt:s1")
        .expect("prompt access node");
    let choice_a_node = tree
        .nodes
        .iter()
        .find(|n| n.target == Some(crate::focus::FocusTarget::Choice("a".to_owned())))
        .expect("choice a access node");
    let player_prompt_item = player_items
        .iter()
        .find(|it| matches!(it.visual, Visual::Prompt { .. }))
        .expect("player prompt item");
    assert_eq!(prompt_node.rect, player_prompt_item.rect);
    assert!(
        prompt_node.rect.height() > 80.0,
        "expected a11y prompt height > 80, got {}",
        prompt_node.rect.height()
    );
    assert!(
        prompt_node.rect.max.y < choice_a_node.rect.min.y,
        "a11y prompt bottom {} must be above choice a top {}",
        prompt_node.rect.max.y,
        choice_a_node.rect.min.y
    );
}

#[test]
fn m100_s15a_offscreen_renderer_first_frame_question_slide() {
    let long_prompt = "This is a very long question prompt on the very first slide of a quiz course so that a fresh OffscreenRenderer must measure and render it safely on frame zero without panicking inside egui.";
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m100-s15a-first-frame",
        "title": "First Frame Question",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Q1",
                "objects": [],
                "question": {
                    "kind": "multiple_choice",
                    "prompt": long_prompt,
                    "choices": [
                        { "id": "a", "text": "Alpha", "correct": true },
                        { "id": "b", "text": "Beta", "correct": false }
                    ]
                }
            }]
        }]
    }))
    .expect("valid course");

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    let mut renderer = OffscreenRenderer::new();
    let img = renderer
        .render_player(&player, 640, &[], &EmptyMedia, None)
        .expect("fresh OffscreenRenderer must render a first-frame question slide");
    assert_eq!((img.width, img.height), (640, 360));
}

#[test]
fn m100_s15a_answer_required_notice_near_submit_never_over_choices_and_announced_once() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m100-s15a-notice",
        "title": "Notice",
        "slide_size": { "w": 1280, "h": 720 },
        "strings": {
            "answerRequired": "Bitte wähle eine Antwort"
        },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Q",
                "objects": [{
                    "id": "submit_btn",
                    "name": "Submit",
                    "kind": { "type": "button", "label": "Submit" },
                    "frame": { "x": 1000, "y": 620, "w": 180, "h": 48 }
                }],
                "triggers": [{
                    "when": { "event": "click", "object": "submit_btn" },
                    "action": { "action": "submit_question" }
                }],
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

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    let mut frame = PlayerFrame::new();
    frame.notice = Some("Tracking unavailable".to_owned());
    let mut view = SlideView::new();
    let media = EmptyMedia;
    let mut cache = MediaCache::new();

    let render_frame =
        |p: &Player<'_>, f: &mut PlayerFrame, v: &mut SlideView, c: &mut MediaCache| {
            render_ui(1280, 720, 1.0, install_fonts, |ctx| {
                ctx.root_ui(|ui| {
                    f.show(ui, p, v, Some((c, &media)));
                });
            })
            .expect("render_ui");
        };

    // Before empty Submit: no answer_required_rect, persistent notice is shown.
    render_frame(&player, &mut frame, &mut view, &mut cache);
    assert!(frame.answer_required_rect().is_none());
    assert_eq!(frame.showing_notice(), Some("Tracking unavailable"));
    let tree_before = build_access_tree(&player, &frame, view.last_items(), false, false);

    // Click Submit with nothing selected.
    player.handle(&Input::Click {
        object: "submit_btn".into(),
    });
    assert!(player.answer_required());
    render_frame(&player, &mut frame, &mut view, &mut cache);
    let notice_rect = frame
        .answer_required_rect()
        .expect("answer_required_rect must be Some");
    // Persistent LMS notice is preserved alongside answerRequired.
    assert_eq!(frame.showing_notice(), Some("Tracking unavailable"));

    // Must not intersect any choice row or the Submit button.
    let t = view.last_transform().expect("transform");
    for item in view.last_items() {
        if matches!(item.visual, Visual::ChoiceRow { .. }) {
            let r = t.to_screen_rect(item.rect);
            assert!(
                !notice_rect.intersects(r),
                "notice {notice_rect:?} intersected choice {r:?}"
            );
        }
        if matches!(&item.hit, crate::compose::Hit::Object(id) if id == "submit_btn") {
            let sr = t.to_screen_rect(item.rect);
            assert!(
                !notice_rect.intersects(sr),
                "notice {notice_rect:?} intersected submit {sr:?}"
            );
        }
    }

    // Announced once on appearance, and not re-announced on the next frame while still shown.
    let tree_shown = build_access_tree(&player, &frame, view.last_items(), false, false);
    let ann1 = announcement(Some(&tree_before), &tree_shown, &player);
    assert_eq!(ann1.as_deref(), Some("Bitte wähle eine Antwort"));
    render_frame(&player, &mut frame, &mut view, &mut cache);
    let tree_still_shown = build_access_tree(&player, &frame, view.last_items(), false, false);
    let ann2 = announcement(Some(&tree_shown), &tree_still_shown, &player);
    assert!(ann2.is_none(), "must not re-announce: {ann2:?}");

    // Selecting a choice clears it.
    player.handle(&Input::SelectChoice { choice: "a".into() });
    render_frame(&player, &mut frame, &mut view, &mut cache);
    assert!(frame.answer_required_rect().is_none());
}
