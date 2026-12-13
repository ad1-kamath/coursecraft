//! M41 task 12: media per answer, per question and per feedback layer in the question form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::question_media::{ListedKind, listed_media};
use crate::test_harness::TestHarness;
use crate::{EditorRequest, PendingImagePick};
use coursecraft_course::{ChoicePicture, ObjectKind, Question};
use coursecraft_engine::Session;
use serde_json::json;

fn png(w: u32, h: u32) -> Vec<u8> {
    let pixels = vec![200u8; (w as usize) * (h as usize) * 4];
    coursecraft_media::encode_png_rgba(w, h, &pixels).expect("png encodes")
}

fn harness(kind: &str) -> TestHarness {
    let mut s = Session::blank("Media form");
    s.execute(
        "question.insert",
        &json!({ "slide": "slide1", "kind": kind }),
    )
    .expect("question.insert");
    let mut h = TestHarness::new_with_size(s.course.clone(), (1600.0, 1000.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "slide1".into();
    h.editor.ui.question_form_view = true;
    h.idle_frame();
    h.idle_frame();
    h
}

fn question(h: &TestHarness) -> Question {
    h.editor
        .session
        .course
        .slide("slide1")
        .unwrap()
        .question
        .clone()
        .unwrap()
}

fn slide(h: &TestHarness) -> coursecraft_course::Slide {
    h.editor.session.course.slide("slide1").unwrap().clone()
}

/// Run `f`, and check it was one undo step that `edit.undo` takes back.
fn one_undo_step(h: &mut TestHarness, f: impl FnOnce(&mut TestHarness)) {
    let before = h.editor.session.course.clone();
    let rev = h.editor.session.revision;
    f(h);
    assert_ne!(
        h.editor.session.course, before,
        "the edit changed the course"
    );
    assert_eq!(
        h.editor.session.revision,
        rev + 1,
        "exactly one command ran"
    );
    h.editor.run("edit.undo", json!({})).expect("undo");
    assert_eq!(h.editor.session.course, before, "one undo restores it");
    h.editor.run("edit.redo", json!({})).expect("redo");
    h.idle_frame();
}

fn has_pick(requests: &[EditorRequest], wanted: &EditorRequest) -> bool {
    requests
        .iter()
        .any(|r| std::mem::discriminant(r) == std::mem::discriminant(wanted))
}

#[test]
fn answer_picture_is_added_through_the_image_picker_and_removed_in_one_undo_step() {
    let mut h = harness("multiple_choice");
    h.idle_frame();
    let adds = h.editor.ui.question_form.choice_picture_add_rects.clone();
    assert_eq!(adds.len(), 2, "every answer offers Add picture");
    assert!(
        h.editor
            .ui
            .question_form
            .choice_picture_remove_rects
            .is_empty()
    );

    let requests = h.click_at_requests(adds[1].center());
    assert!(
        has_pick(&requests, &EditorRequest::PickImage),
        "{requests:?}"
    );
    let choice = question(&h).choices[1].id.clone();
    assert_eq!(
        h.editor.pending_image_pick,
        Some(PendingImagePick::ChoicePicture {
            slide: "slide1".into(),
            choice: choice.clone()
        })
    );

    one_undo_step(&mut h, |h| {
        let src = h.editor.import_image("apple.png", &png(16, 16));
        assert_eq!(src.as_deref(), Some("apple.png"));
        h.idle_frame();
    });
    assert!(h.editor.pending_image_pick.is_none());
    let q = question(&h);
    assert!(q.choices[0].picture.is_none());
    assert_eq!(
        q.choices[1].picture,
        Some(ChoicePicture {
            src: "apple.png".into(),
            alt: String::new()
        })
    );
    assert!(h.editor.media_get("apple.png").is_some());
    // The picture now has an alt field and a Remove button, not an Add button.
    assert_eq!(h.editor.ui.question_form.choice_picture_add_rects.len(), 1);
    assert_eq!(h.editor.ui.question_form.choice_picture_alt_rects.len(), 1);
    assert_eq!(
        h.editor.ui.question_form.choice_picture_remove_rects.len(),
        1
    );

    // Alt text: one command.
    let alt = h.editor.ui.question_form.choice_picture_alt_rects[0].center();
    one_undo_step(&mut h, |h| h.set_field(alt, "A red apple"));
    assert_eq!(
        question(&h).choices[1]
            .picture
            .as_ref()
            .map(|p| p.alt.as_str()),
        Some("A red apple")
    );

    // The picture is a media reference and survives a save.
    assert!(
        coursecraft_course::media_references(&h.editor.session.course)
            .iter()
            .any(|r| r.src == "apple.png" && r.place.contains("Answer picture"))
    );

    // Save keeps the file: it is what `used_media` returns.
    assert!(
        h.editor
            .used_media()
            .iter()
            .any(|(name, _)| name == "apple.png")
    );

    // Remove.
    let remove = h.editor.ui.question_form.choice_picture_remove_rects[0].center();
    one_undo_step(&mut h, |h| {
        h.click_at(remove);
        h.idle_frame();
    });
    assert!(question(&h).choices[1].picture.is_none());
}

#[test]
fn replacing_an_answer_picture_keeps_its_alt_text_and_a_failed_import_keeps_no_media() {
    let mut h = harness("multiple_choice");
    let choice = question(&h).choices[0].id.clone();
    h.editor.pending_image_pick = Some(PendingImagePick::ChoicePicture {
        slide: "slide1".into(),
        choice: choice.clone(),
    });
    assert_eq!(
        h.editor.import_image("a.png", &png(8, 8)).as_deref(),
        Some("a.png")
    );
    h.editor
        .run(
            "question.set_choice_picture",
            json!({ "slide": "slide1", "choice": choice, "src": "a.png", "alt": "Kept" }),
        )
        .unwrap();
    h.editor.pending_image_pick = Some(PendingImagePick::ChoicePicture {
        slide: "slide1".into(),
        choice: choice.clone(),
    });
    assert_eq!(
        h.editor.import_image("a.png", &png(8, 8)).as_deref(),
        Some("a-2.png")
    );
    let picture = question(&h).choices[0].picture.clone().unwrap();
    assert_eq!(picture.src, "a-2.png");
    assert_eq!(picture.alt, "Kept");

    // A question slide that no longer exists: the command fails and the bytes are dropped.
    h.editor.pending_image_pick = Some(PendingImagePick::ChoicePicture {
        slide: "gone".into(),
        choice,
    });
    let before = h.editor.media.len();
    assert!(h.editor.import_image("b.png", &png(8, 8)).is_none());
    assert_eq!(h.editor.media.len(), before, "failed import keeps no media");
}

#[test]
fn an_answer_drawn_by_a_text_box_says_its_picture_is_not_shown() {
    let mut h = harness("multiple_choice");
    h.editor
        .run(
            "object.add",
            json!({ "slide": "slide1",
                "kind": { "type": "text", "text": "Mine" },
                "frame": { "x": 100.0, "y": 400.0, "w": 300.0, "h": 60.0 } }),
        )
        .unwrap();
    let object = slide(&h).objects.last().unwrap().id.clone();
    let choice = question(&h).choices[0].id.clone();
    h.editor
        .run(
            "question.set_choice_object",
            json!({ "slide": "slide1", "choice": choice, "object": object }),
        )
        .unwrap();
    h.idle_frame();
    // No Add picture for it, only for the other answer.
    assert_eq!(h.editor.ui.question_form.choice_picture_add_rects.len(), 1);
    assert!(h.find_text("Drawn by a text box").is_some());
    h.editor
        .run(
            "question.set_choice_picture",
            json!({ "slide": "slide1", "choice": choice, "src": "a.png", "alt": "x" }),
        )
        .unwrap();
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("Not shown: an object on the slide draws this answer")
            .is_some()
    );
    assert_eq!(
        h.editor.ui.question_form.choice_picture_remove_rects.len(),
        1
    );
}

#[test]
fn true_false_and_likert_forms_offer_answer_pictures_and_other_kinds_do_not() {
    for kind in ["true_false", "likert"] {
        let h = harness(kind);
        assert!(
            !h.editor
                .ui
                .question_form
                .choice_picture_add_rects
                .is_empty(),
            "{kind}"
        );
    }
    let h = harness("fill_in");
    assert!(
        h.editor
            .ui
            .question_form
            .choice_picture_add_rects
            .is_empty()
    );
}

#[test]
fn insert_media_adds_a_picture_or_video_to_the_base_layer_and_the_form_lists_it() {
    let mut h = harness("multiple_choice");
    let menu = h
        .editor
        .ui
        .question_form
        .media_menu_rect
        .expect("Media menu");
    h.click_at(menu.center());
    h.idle_frame();
    let picture = h.find_text("Picture…").expect("Picture entry");
    let requests = h.click_at_requests(picture);
    assert!(
        has_pick(&requests, &EditorRequest::PickImage),
        "{requests:?}"
    );
    assert_eq!(
        h.editor.pending_image_pick,
        Some(PendingImagePick::FormMedia {
            slide: "slide1".into(),
            layer: None,
            kind: crate::question_media::PickKind::Picture
        })
    );
    let objects_before = slide(&h).objects.len();
    one_undo_step(&mut h, |h| {
        assert!(h.editor.import_image("photo.png", &png(640, 480)).is_some());
        h.idle_frame();
    });
    let s = slide(&h);
    assert_eq!(s.objects.len(), objects_before + 1);
    let added = s.objects.last().unwrap();
    assert!(matches!(&added.kind, ObjectKind::Image { src, .. } if src == "photo.png"));
    // A free spot inside the slide, clear of the question text and the answer rows.
    let size = h.editor.session.course.slide_size;
    assert!(added.frame.x >= 0.0 && added.frame.y >= 0.0);
    assert!(added.frame.x + added.frame.w <= size.w as f32);
    assert!(added.frame.y + added.frame.h <= size.h as f32);
    let order: Vec<String> = question(&h).choices.iter().map(|c| c.id.clone()).collect();
    let layout = coursecraft_course::question_layout::question_layout(
        &s,
        size.w as f32,
        size.h as f32,
        &order,
    )
    .unwrap();
    for rect in std::iter::once(layout.prompt).chain(layout.choices.iter().map(|c| c.rect)) {
        let apart = added.frame.x + added.frame.w <= rect.x
            || rect.x + rect.w <= added.frame.x
            || added.frame.y + added.frame.h <= rect.y
            || rect.y + rect.h <= added.frame.y;
        assert!(apart, "{:?} overlaps {rect:?}", added.frame);
    }
    // Listed with a Remove button.
    let listed = listed_media(&s, None);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].kind, ListedKind::Picture);
    assert_eq!(h.editor.ui.question_form.media_remove_rects.len(), 1);

    // Alt text of the picture: one `object.update`.
    let alt = h.editor.ui.question_form.media_alt_rects[0].center();
    one_undo_step(&mut h, |h| h.set_field(alt, "Mountains"));
    assert!(matches!(
        &slide(&h).objects.last().unwrap().kind,
        ObjectKind::Image { alt, .. } if alt == "Mountains"
    ));

    // Video.
    let menu = h
        .editor
        .ui
        .question_form
        .media_menu_rect
        .expect("Media menu");
    h.click_at(menu.center());
    h.idle_frame();
    let video = h.find_text("Video…").expect("Video entry");
    let requests = h.click_at_requests(video);
    assert!(
        has_pick(&requests, &EditorRequest::PickVideo),
        "{requests:?}"
    );
    assert!(
        h.editor
            .import_video("clip.mp4", b"not a real video")
            .is_some()
    );
    h.idle_frame();
    let kinds: Vec<ListedKind> = listed_media(&slide(&h), None)
        .iter()
        .map(|m| m.kind)
        .collect();
    assert_eq!(kinds, vec![ListedKind::Picture, ListedKind::Video]);
    assert!(matches!(
        &slide(&h).objects.last().unwrap().kind,
        ObjectKind::Video { src, .. } if src == "clip.mp4"
    ));

    // Remove the picture: one undo step.
    let remove = h.editor.ui.question_form.media_remove_rects[0].center();
    one_undo_step(&mut h, |h| {
        h.click_at(remove);
        h.idle_frame();
    });
    let kinds: Vec<ListedKind> = listed_media(&slide(&h), None)
        .iter()
        .map(|m| m.kind)
        .collect();
    assert_eq!(kinds, vec![ListedKind::Video]);
}

#[test]
fn audio_menu_adds_an_autoplaying_clip_to_the_question_slide() {
    let mut h = harness("multiple_choice");
    let menu = h
        .editor
        .ui
        .question_form
        .audio_menu_rect
        .expect("Audio menu");
    h.click_at(menu.center());
    h.idle_frame();
    let entry = h.find_text("Audio clip…").expect("Audio clip entry");
    let requests = h.click_at_requests(entry);
    assert!(
        has_pick(&requests, &EditorRequest::PickAudio),
        "{requests:?}"
    );
    assert!(
        h.editor
            .import_audio("hello.mp3", b"not real audio")
            .is_some()
    );
    h.idle_frame();
    let s = slide(&h);
    assert!(matches!(
        &s.objects.last().unwrap().kind,
        ObjectKind::Audio { src, autoplay: true, .. } if src == "hello.mp3"
    ));
    assert_eq!(listed_media(&s, None)[0].kind, ListedKind::Audio);
}

#[test]
fn feedback_rows_add_and_remove_pictures_and_audio_on_their_layer() {
    let mut h = harness("multiple_choice");
    let q = question(&h);
    let correct = q.correct_layer.clone().expect("correct layer");
    let incorrect = q.incorrect_layer.clone().expect("incorrect layer");
    let menus = h.editor.ui.question_form.feedback_media_menu_rects.clone();
    assert_eq!(menus.len(), 2, "Correct and Incorrect rows");

    // Picture on the Correct layer.
    h.click_at(menus[0].center());
    h.idle_frame();
    let picture = h.find_text("Picture…").expect("Picture entry");
    let requests = h.click_at_requests(picture);
    assert!(
        has_pick(&requests, &EditorRequest::PickImage),
        "{requests:?}"
    );
    assert_eq!(
        h.editor.pending_image_pick,
        Some(PendingImagePick::FormMedia {
            slide: "slide1".into(),
            layer: Some(correct.clone()),
            kind: crate::question_media::PickKind::Picture
        })
    );
    let base_before = slide(&h).objects.len();
    one_undo_step(&mut h, |h| {
        assert!(h.editor.import_image("star.png", &png(100, 100)).is_some());
        h.idle_frame();
    });
    let s = slide(&h);
    assert_eq!(s.objects.len(), base_before, "the base layer is untouched");
    let layer = s.layers.iter().find(|l| l.id == correct).unwrap();
    assert!(
        layer
            .objects
            .iter()
            .any(|o| matches!(&o.kind, ObjectKind::Image { src, .. } if src == "star.png"))
    );
    assert_eq!(listed_media(&s, Some(&correct)).len(), 1);
    assert!(listed_media(&s, Some(&incorrect)).is_empty());

    // Audio on the Incorrect layer.
    let menus = h.editor.ui.question_form.feedback_media_menu_rects.clone();
    h.click_at(menus[1].center());
    h.idle_frame();
    let audio = h.find_text("Audio clip…").expect("Audio entry");
    let requests = h.click_at_requests(audio);
    assert!(
        has_pick(&requests, &EditorRequest::PickAudio),
        "{requests:?}"
    );
    assert!(
        h.editor
            .import_audio("oops.mp3", b"not real audio")
            .is_some()
    );
    h.idle_frame();
    let s = slide(&h);
    let layer = s.layers.iter().find(|l| l.id == incorrect).unwrap();
    assert!(layer.objects.iter().any(|o| matches!(
        &o.kind,
        ObjectKind::Audio { src, autoplay: true, .. } if src == "oops.mp3"
    )));
    assert_eq!(
        s.objects.len(),
        base_before,
        "audio is on the layer, not the base"
    );

    // Remove the picture from the Correct layer.
    let remove = h.editor.ui.question_form.feedback_media_remove_rects[0].center();
    one_undo_step(&mut h, |h| {
        h.click_at(remove);
        h.idle_frame();
    });
    assert!(listed_media(&slide(&h), Some(&correct)).is_empty());
    assert_eq!(listed_media(&slide(&h), Some(&incorrect)).len(), 1);
}

#[test]
fn feedback_media_follows_the_layer_picked_for_each_choice() {
    let mut h = harness("multiple_choice");
    crate::question_form::apply_feedback_mode(
        &mut h.editor,
        coursecraft_course::FeedbackMode::ByChoice,
    );
    h.idle_frame();
    h.idle_frame();
    // One row per choice; a row without a layer has no media menu.
    let q = question(&h);
    let with_layer = q
        .choices
        .iter()
        .filter(|c| c.feedback_layer.is_some())
        .count();
    assert_eq!(
        h.editor.ui.question_form.feedback_media_menu_rects.len(),
        with_layer
    );
}

#[test]
fn hotspot_image_is_not_listed_as_question_media() {
    let mut s = Session::blank("Hotspot");
    s.execute(
        "object.add",
        &json!({ "slide": "slide1",
            "kind": { "type": "image", "src": "map.png", "alt": "" },
            "frame": { "x": 100.0, "y": 100.0, "w": 400.0, "h": 300.0 } }),
    )
    .unwrap();
    s.execute(
        "question.insert",
        &json!({ "slide": "slide1", "kind": "hotspot" }),
    )
    .unwrap();
    let slide = s.course.slide("slide1").unwrap();
    assert!(slide.question.as_ref().unwrap().hotspot_image.is_some());
    assert!(listed_media(slide, None).is_empty());
}

#[test]
fn renaming_media_on_paste_follows_answer_pictures() {
    let mut h = harness("multiple_choice");
    let choice = question(&h).choices[0].id.clone();
    h.editor
        .run(
            "question.set_choice_picture",
            json!({ "slide": "slide1", "choice": choice, "src": "apple.png", "alt": "x" }),
        )
        .unwrap();
    let mut copy = slide(&h);
    let renames =
        std::collections::HashMap::from([("apple.png".to_owned(), "apple-2.png".to_owned())]);
    crate::rewrite_slide_media_srcs(&mut copy, &renames);
    assert_eq!(
        copy.question.unwrap().choices[0]
            .picture
            .clone()
            .unwrap()
            .src,
        "apple-2.png"
    );
}

#[test]
fn a_pick_for_one_kind_is_not_consumed_by_another_kind() {
    let mut h = harness("multiple_choice");
    let correct = question(&h).correct_layer.clone().expect("correct layer");
    // Arm the feedback row's Audio pick through the menu.
    let menus = h.editor.ui.question_form.feedback_media_menu_rects.clone();
    h.click_at(menus[0].center());
    h.idle_frame();
    let audio = h.find_text("Audio clip…").expect("Audio entry");
    let requests = h.click_at_requests(audio);
    assert!(
        has_pick(&requests, &EditorRequest::PickAudio),
        "{requests:?}"
    );
    assert_eq!(
        h.editor.pending_image_pick,
        Some(PendingImagePick::FormMedia {
            slide: "slide1".into(),
            layer: Some(correct.clone()),
            kind: crate::question_media::PickKind::Audio
        })
    );
    let before = slide(&h);
    // A video and a picture import must leave the audio pick alone.
    assert!(
        h.editor
            .import_video("clip.mp4", b"not a real video")
            .is_some()
    );
    assert_eq!(
        h.editor.pending_image_pick,
        Some(PendingImagePick::FormMedia {
            slide: "slide1".into(),
            layer: Some(correct.clone()),
            kind: crate::question_media::PickKind::Audio
        }),
        "the video import did not consume the audio pick"
    );
    assert!(h.editor.import_image("pic.png", &png(8, 8)).is_some());
    assert!(
        h.editor.pending_image_pick.is_some(),
        "the picture import did not consume the audio pick"
    );
    let after = slide(&h);
    let layer = after.layers.iter().find(|l| l.id == correct).unwrap();
    assert!(
        layer.objects.iter().all(|o| {
            !matches!(&o.kind, ObjectKind::Video { .. })
                && !matches!(&o.kind, ObjectKind::Image { src, .. } if src == "pic.png")
        }),
        "neither wrong-kind file landed on the feedback layer"
    );
    // Both went onto the question slide itself, as an insert does.
    assert_eq!(after.objects.len(), before.objects.len() + 2);
    // The audio pick still works when the clip arrives.
    assert!(
        h.editor
            .import_audio("oops.mp3", b"not real audio")
            .is_some()
    );
    assert!(h.editor.pending_image_pick.is_none());
    let after = slide(&h);
    let layer = after.layers.iter().find(|l| l.id == correct).unwrap();
    assert!(layer.objects.iter().any(|o| matches!(
        &o.kind,
        ObjectKind::Audio { src, .. } if src == "oops.mp3"
    )));
}

#[test]
fn half_typed_alt_text_is_flushed_by_set_form_view_and_flush_pending_edits() {
    let mut h = harness("multiple_choice");
    let choice = question(&h).choices[0].id.clone();
    h.editor.pending_image_pick = Some(PendingImagePick::ChoicePicture {
        slide: "slide1".into(),
        choice: choice.clone(),
    });
    assert!(h.editor.import_image("apple.png", &png(16, 16)).is_some());
    h.idle_frame();
    h.idle_frame();
    // Half-type the answer picture alt text (no Enter, no blur).
    let alt = h.editor.ui.question_form.choice_picture_alt_rects[0].center();
    h.click_at(alt);
    h.idle_frame();
    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.type_text("A red apple");
    h.idle_frame();
    crate::question_form::set_form_view(&mut h.editor, false);
    assert_eq!(
        question(&h).choices[0]
            .picture
            .as_ref()
            .map(|p| p.alt.as_str()),
        Some("A red apple"),
        "set_form_view flushed the alt text"
    );
    assert!(!h.editor.ui.question_form_view);

    // Half-type the question picture alt text, then flush_pending_edits.
    crate::question_form::set_form_view(&mut h.editor, true);
    h.idle_frame();
    h.idle_frame();
    h.editor.pending_image_pick = Some(PendingImagePick::FormMedia {
        slide: "slide1".into(),
        layer: None,
        kind: crate::question_media::PickKind::Picture,
    });
    assert!(h.editor.import_image("photo.png", &png(64, 48)).is_some());
    h.idle_frame();
    h.idle_frame();
    let media_alt = h.editor.ui.question_form.media_alt_rects[0].center();
    h.click_at(media_alt);
    h.idle_frame();
    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.type_text("Mountains");
    h.idle_frame();
    h.editor.flush_pending_edits();
    assert!(
        matches!(
            &slide(&h).objects.last().unwrap().kind,
            ObjectKind::Image { alt, .. } if alt == "Mountains"
        ),
        "flush_pending_edits committed the media alt text"
    );
}

#[test]
fn remove_tooltips_draw_through_tl_in_the_pseudo_locale() {
    let mut h = harness("multiple_choice");
    let choice = question(&h).choices[0].id.clone();
    h.editor.pending_image_pick = Some(PendingImagePick::ChoicePicture {
        slide: "slide1".into(),
        choice,
    });
    assert!(h.editor.import_image("apple.png", &png(16, 16)).is_some());
    h.idle_frame();
    h.idle_frame();
    h.editor.set_language("pseudo");
    h.idle_frame();
    h.idle_frame();
    // The accessible name of the answer-picture Remove button is localized.
    let names: Vec<String> = h
        .last_widgets
        .iter()
        .filter_map(|w| w.label.clone())
        .collect();
    assert!(
        names.iter().any(|n| n == "⟦Remove picture⟧"),
        "Remove picture not localized: {names:?}"
    );
    assert!(
        !names.iter().any(|n| n == "Remove picture"),
        "Remove picture drawn without tl!: {names:?}"
    );
}

#[test]
fn free_frame_terminates_on_a_huge_unvalidated_slide_size() {
    let taken = [coursecraft_course::Rect {
        x: 0.0,
        y: 0.0,
        w: u32::MAX as f32,
        h: 720.0,
    }];
    let frame = crate::question_media::free_frame_for_test(
        (u32::MAX as f32, 720.0),
        (320.0, 200.0),
        &taken,
    );
    assert!(frame.x.is_finite() && frame.y.is_finite());
    assert!(frame.w.is_finite() && frame.h.is_finite());
    assert!(frame.x >= 0.0 && frame.y >= 0.0);
}
