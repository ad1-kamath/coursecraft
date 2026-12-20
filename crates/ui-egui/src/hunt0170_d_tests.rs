//! Area D adversarial tests for M102 s1-s3: picture multi-select styles,
//! Course Map rename / Preview this scene, layer media auto-extend and blank
//! new text boxes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::test_harness::TestHarness;
use crate::{PlacementTool, canvas_fit_rect, canvas_rect};
use coursecraft_course::{Course, ObjectKind};
use coursecraft_render::SlideTransform;
use egui::{Event, Key, Modifiers, Pos2, pos2};

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn simple_slide_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "hunt-d-simple", "title": "Hunt D",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "s1", "title": "Slide", "duration_ms": 5000, "objects": []
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid simple course")
}

fn slide_transform(h: &TestHarness) -> SlideTransform {
    SlideTransform::fit(
        canvas_fit_rect(canvas_rect(h.central_panel_rect())),
        h.editor.session.course.slide_size,
    )
    .expect("slide transform")
}

fn screen_pos(h: &TestHarness, slide_pt: Pos2) -> Pos2 {
    slide_transform(h).to_screen_pos(slide_pt)
}

fn place_text_by_click(h: &mut TestHarness) -> String {
    h.editor.ui.placement_tool = Some(PlacementTool::TextBox);
    h.idle_frame();
    h.click_at(screen_pos(h, pos2(300.0, 220.0)));
    h.idle_frame();
    let edit = h
        .editor
        .ui
        .inline_edit
        .as_ref()
        .expect("clicking TextBox must enter inline edit")
        .clone();
    assert_eq!(edit.buffer, "", "a new text box starts empty");
    edit.object
}

fn click_away(h: &mut TestHarness) {
    h.click_at(screen_pos(h, pos2(950.0, 620.0)));
    h.idle_frame();
    h.idle_frame();
}

fn text_object(h: &TestHarness, id: &str) -> Option<String> {
    let slide = h.editor.session.course.slide("s1")?;
    let (object, _) = slide.object(id)?;
    match &object.kind {
        ObjectKind::Text { text, .. } => Some(text.clone()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// s2: Preview this scene with a draw-from-bank slide
// ---------------------------------------------------------------------------

pub(crate) fn draw_scene_course() -> Course {
    let bank_question = |id: &str, prompt: &str| {
        serde_json::json!({
            "id": id,
            "title": id,
            "duration_ms": 5000,
            "question": {
                "kind": "multiple_choice",
                "prompt": prompt,
                "points": 1,
                "choices": [
                    { "id": "a", "text": "Right", "correct": true },
                    { "id": "b", "text": "Wrong" }
                ]
            }
        })
    };
    let json = serde_json::json!({
        "schema_version": 1, "id": "hunt-d-draw", "title": "Hunt D Draw",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            { "id": "sc1", "title": "Scene One", "slides": [
                { "id": "s1", "title": "Intro", "duration_ms": 5000, "objects": [
                    { "id": "t1", "kind": { "type": "text", "text": "Scene One Intro" },
                      "frame": { "x": 80, "y": 60, "w": 300, "h": 50 } }
                ] }
            ] },
            { "id": "sc2", "title": "Scene Two", "slides": [
                { "id": "s2", "title": "Draw", "draw": { "bank": "bank1", "count": 2 } }
            ] }
        ],
        "banks": [{
            "id": "bank1", "title": "Bank One",
            "slides": [
                bank_question("bq1", "Bank Q1"),
                bank_question("bq2", "Bank Q2"),
                bank_question("bq3", "Bank Q3")
            ]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid draw course")
}

fn open_top_preview_menu(harness: &mut TestHarness) {
    let menu_bar = egui::Rect::from_min_max(
        egui::pos2(0.0, 0.0),
        egui::pos2(harness.screen_rect.max.x, crate::TOP_BAR_HEIGHT),
    );
    let pos = harness
        .find_text_in("Preview", menu_bar)
        .expect("top-level Preview menu");
    harness.click_at(pos);
    harness.idle_frame();
    harness.idle_frame();
}

#[test]
fn hunt0170_d_preview_scene_draw_slide_opens_whole_course() {
    let mut h = TestHarness::new(draw_scene_course());
    h.editor.selection.slide = "s2".to_owned();
    h.editor.selection.also_slides.clear();
    h.idle_frame();

    open_top_preview_menu(&mut h);
    let item = h
        .find_text_last("Preview this scene")
        .expect("Preview this scene menu item");
    h.click_at(item);
    h.idle_frame();
    h.idle_frame();

    let preview = h.editor.preview.as_ref().expect("preview open");
    assert!(
        preview.is_partial_preview(),
        "Preview this scene on a scene holding a draw slide must be a partial preview, not the whole course"
    );
    let order = preview.preview_play_order_for_test().unwrap_or(&[]);
    assert_eq!(
        order.len(),
        2,
        "scene 2 draws two bank questions; preview order was {order:?}"
    );
    assert!(
        order.iter().all(|id| id.starts_with("bq")),
        "scene preview must hold only drawn bank questions, got {order:?}"
    );
}

#[test]
fn m103_s3_preview_scene_mixed_draw_and_normal_slides() {
    let bank_question = |id: &str, prompt: &str| {
        serde_json::json!({
            "id": id,
            "title": id,
            "duration_ms": 5000,
            "question": {
                "kind": "multiple_choice",
                "prompt": prompt,
                "points": 1,
                "choices": [
                    { "id": "a", "text": "Right", "correct": true },
                    { "id": "b", "text": "Wrong" }
                ]
            }
        })
    };
    let json = serde_json::json!({
        "schema_version": 1, "id": "hunt-d-draw-mixed", "title": "Hunt D Draw Mixed",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            { "id": "sc1", "title": "Scene One", "slides": [
                { "id": "s1", "title": "Intro", "duration_ms": 5000 }
            ] },
            { "id": "sc2", "title": "Scene Two", "slides": [
                { "id": "s2", "title": "Normal", "duration_ms": 5000 },
                { "id": "sdraw", "title": "Draw", "draw": { "bank": "bank1", "count": 2 } }
            ] }
        ],
        "banks": [{
            "id": "bank1", "title": "Bank One",
            "slides": [
                bank_question("bq1", "Bank Q1"),
                bank_question("bq2", "Bank Q2"),
                bank_question("bq3", "Bank Q3")
            ]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid mixed draw course");
    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "sdraw".to_owned();
    h.editor.selection.also_slides.clear();
    h.idle_frame();

    open_top_preview_menu(&mut h);
    let item = h
        .find_text_last("Preview this scene")
        .expect("Preview this scene menu item");
    h.click_at(item);
    h.idle_frame();
    h.idle_frame();

    let preview = h.editor.preview.as_ref().expect("preview open");
    assert!(
        preview.is_partial_preview(),
        "a mixed scene preview must be a partial preview"
    );
    let order = preview.preview_play_order_for_test().unwrap_or(&[]);
    assert_eq!(
        order.len(),
        3,
        "normal slide plus two drawn questions: {order:?}"
    );
    assert_eq!(order.first().map(String::as_str), Some("s2"));
    assert!(
        order[1..].iter().all(|id| id.starts_with("bq")),
        "drawn questions must follow the normal slide, got {order:?}"
    );
}

fn two_slide_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "hunt-d-map", "title": "Hunt D Map",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            { "id": "sc1", "title": "Scene One", "slides": [
                { "id": "s1", "title": "First Slide", "duration_ms": 3000 },
                { "id": "s2", "title": "Second Slide", "duration_ms": 3000 } ] }
        ]
    });
    Course::from_json(&json.to_string()).expect("valid two-slide course")
}

fn open_map(course: Course) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    h.editor.ui.story_view = true;
    h.idle_frame();
    h.idle_frame();
    h
}

fn slide_title(h: &TestHarness, slide_id: &str) -> String {
    h.editor
        .session
        .course
        .slide(slide_id)
        .map(|slide| slide.title.clone())
        .unwrap_or_default()
}

#[test]
fn hunt0170_d_map_rename_accepts_newline_title() {
    let mut h = open_map(two_slide_course());
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();
    h.press(Key::F2, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.course_map.slide_rename.is_some());
    h.type_text("Line One\nLine Two");
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    let title = slide_title(&h, "s1");
    assert!(
        !title.contains('\n'),
        "a slide title must stay single-line; got {title:?}"
    );
}

#[test]
fn hunt0170_d_preview_scene_starts_at_scene_start_slide() {
    let json = serde_json::json!({
        "schema_version": 1, "id": "hunt-d-scene-start", "title": "Hunt D Scene Start",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1", "title": "Scene One", "start_slide": "s2",
            "slides": [
                { "id": "s1", "title": "First Slide", "duration_ms": 5000 },
                { "id": "s2", "title": "Second Slide", "duration_ms": 5000 }
            ]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid scene-start course");
    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();

    open_top_preview_menu(&mut h);
    let item = h
        .find_text_last("Preview this scene")
        .expect("Preview this scene menu item");
    h.click_at(item);
    h.idle_frame();
    h.idle_frame();

    let preview = h.editor.preview.as_ref().expect("preview open");
    assert_eq!(
        preview.preview_play_order_for_test(),
        Some(&["s1".to_owned(), "s2".to_owned()][..])
    );
    assert_eq!(
        preview.state.as_ref().map(|s| s.slide),
        Some(1),
        "Preview this scene must start on the scene's start slide (s2), not the scene's first row"
    );
    let preview = h.editor.preview.as_mut().unwrap();
    preview.restart();
    assert_eq!(preview.state.as_ref().unwrap().slide, 1);
}

// ---------------------------------------------------------------------------
// s3: blank new text boxes once another command runs while they are open
// ---------------------------------------------------------------------------

fn ribbon_harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(simple_slide_course(), (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.ui.ribbon.tab = "home";
    h.editor.selection.slide = "s1".to_owned();
    frames(&mut h, 2);
    h
}

#[test]
fn hunt0170_d_blank_text_box_with_empty_bullet_is_discarded() {
    check_blank_bullets(0);
    check_blank_bullets(199);
}

fn with_history(count: usize) -> TestHarness {
    let mut h = ribbon_harness();
    for i in 0..count {
        h.editor
            .run(
                "course.update",
                serde_json::json!({"title": format!("Title {i}")}),
            )
            .unwrap();
    }
    h
}

fn check_blank_bullets(count: usize) {
    let mut h = with_history(count);
    let undo_before = h.editor.session.undo_len();
    let id = place_text_by_click(&mut h);
    // Placing a box auto-opens Drawing Tools › Format; Bullets lives on Home.
    h.editor.ui.ribbon.tab = "home";
    frames(&mut h, 2);

    // Apply Bullets from the ribbon while the blank box is still being edited.
    let ribbon_rect = h.editor.ui.ribbon.rect;
    let bullets_arrow = h
        .last_widgets
        .iter()
        .find(|w| {
            w.label.as_deref() == Some("Bullets options")
                && ribbon_rect.contains(w.bounds.center())
        })
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| {
            let labels: Vec<_> = h
                .last_widgets
                .iter()
                .filter(|w| ribbon_rect.contains(w.bounds.center()))
                .filter_map(|w| w.label.clone())
                .collect();
            panic!(
                "Bullets options arrow in the ribbon (rect {ribbon_rect:?}, tab {:?}, visible {}, labels {labels:?})",
                h.editor.ui.ribbon.tab, h.editor.ui.ribbon.visible
            )
        });
    h.click_at(bullets_arrow);
    h.idle_frame();
    let tile = h
        .find_text_last("Item")
        .expect("bullet sample tile in the Bullets popup");
    h.click_at(tile);
    frames(&mut h, 2);

    click_away(&mut h);

    assert!(
        text_object(&h, &id).is_none(),
        "a new text box left blank with an empty bullet must be discarded"
    );
    assert_eq!(
        h.editor.session.undo_position(),
        undo_before,
        "discarding it must leave no undo step"
    );
}

#[test]
fn hunt0170_d_blank_text_box_not_discarded_after_ribbon_new_slide() {
    check_new_slide(0);
    check_new_slide(199);
}

fn check_new_slide(count: usize) {
    let mut h = with_history(count);
    let undo_before = h.editor.session.undo_len();
    let id = place_text_by_click(&mut h);
    // Placing a box auto-opens Drawing Tools › Format; New Slide lives on Home.
    h.editor.ui.ribbon.tab = "home";
    frames(&mut h, 2);

    // Click the main New Slide button in the ribbon while the blank box is open.
    let top_h = h.top_bars_height();
    let new_slide = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("New Slide") && w.bounds.center().y <= top_h)
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| {
            let labels: Vec<_> = h
                .last_widgets
                .iter()
                .filter(|w| w.bounds.center().y <= top_h)
                .filter_map(|w| w.label.clone())
                .collect();
            panic!(
                "New Slide ribbon button (top_h {top_h}, tab {:?}, visible {}, labels {labels:?})",
                h.editor.ui.ribbon.tab, h.editor.ui.ribbon.visible
            )
        });
    h.click_at(new_slide);
    frames(&mut h, 3);

    assert!(
        text_object(&h, &id).is_none(),
        "a new blank text box must be discarded after New Slide, not left behind on the old slide"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before + 1,
        "only the new slide may add an undo step; the discarded text box must leave none"
    );
    h.editor.session.undo().unwrap();
    assert!(text_object(&h, &id).is_none());
}

// ---------------------------------------------------------------------------
// s3: Escape during IME composition on a new blank text box
// ---------------------------------------------------------------------------

#[test]
fn hunt0170_d_blank_text_box_escape_during_ime_does_not_commit_preedit() {
    let mut h = TestHarness::new(simple_slide_course());
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();
    let id = place_text_by_click(&mut h);
    frames(&mut h, 2);

    // Start an IME composition with unfinished pre-edit text.
    h.frame(vec![Event::Ime(egui::ImeEvent::Preedit {
        text: "にほん".to_owned(),
        active_range_chars: None,
    })]);
    h.idle_frame();
    // Escape cancels the IME composition; the unfinished pre-edit must not be
    // saved as the text of the box (the box was left blank and should go).
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    h.idle_frame();

    if let Some(text) = text_object(&h, &id) {
        assert!(
            text.trim().is_empty(),
            "Escape during IME composition committed unfinished pre-edit text {text:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// s2: Course Map rename: scrolling the editor offscreen leaves it stuck
// ---------------------------------------------------------------------------

fn long_scene_course(count: usize) -> Course {
    let slides: Vec<serde_json::Value> = (1..=count)
        .map(|i| {
            serde_json::json!({
                "id": format!("s{i}"),
                "title": format!("Slide {i}"),
                "duration_ms": 3000,
            })
        })
        .collect();
    let json = serde_json::json!({
        "schema_version": 1, "id": "hunt-d-long", "title": "Hunt D Long",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc1", "title": "Long Scene", "slides": slides }]
    });
    Course::from_json(&json.to_string()).expect("valid long-scene course")
}

#[test]
fn hunt0170_d_map_rename_scrolled_offscreen_stays_stuck() {
    let mut h = TestHarness::new_with_size(long_scene_course(12), (1280.0, 720.0));
    h.editor.ui.story_view = true;
    h.editor.selection.slide = "s12".to_owned();
    frames(&mut h, 2);

    h.press(Key::F2, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.course_map.slide_rename.is_some());
    assert!(
        h.editor.ui.course_map.slide_rename_edit_rect.is_some(),
        "rename editor should start visible"
    );

    h.type_text("Changed slide");
    let viewport = h.editor.ui.course_map.view.viewport_rect;
    for _ in 0..60 {
        h.scroll_over(viewport.center(), 20.0);
        if h.editor.ui.course_map.slide_rename_edit_rect.is_none() {
            break;
        }
    }
    assert!(
        h.editor.ui.course_map.slide_rename_edit_rect.is_none(),
        "scrolling up should cull the rename editor offscreen"
    );

    let thumb = h
        .editor
        .ui
        .course_map
        .thumb_rects
        .iter()
        .find(|(id, _)| id == "s12")
        .unwrap()
        .1;
    assert!(viewport.intersects(thumb));
    assert_eq!(slide_title(&h, "s12"), "Changed slide");
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor.ui.course_map.slide_rename.is_none(),
        "Escape must still cancel a Course Map rename whose editor is scrolled offscreen"
    );
    frames(&mut h, 3);
    h.press(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(h.editor.selection.slide, "s11");
    h.press(Key::F2, Modifiers::NONE);
    assert!(h.editor.ui.course_map.slide_rename.is_some());
}

// ---------------------------------------------------------------------------
// s1: Picture Styles frame controls when only a secondary picture is framed
// ---------------------------------------------------------------------------

fn picture_harness() -> TestHarness {
    let json = serde_json::json!({
        "schema_version": 1, "id": "hunt-d-pics", "title": "Hunt D Pictures",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "sl1", "title": "Slide", "duration_ms": 5000,
            "objects": [
                { "id": "pic1", "kind": { "type": "image", "src": "media/pic1.png", "alt": "One" },
                  "frame": { "x": 60, "y": 100, "w": 200, "h": 120 } },
                { "id": "pic2", "kind": { "type": "image", "src": "media/pic2.png", "alt": "Two" },
                  "frame": { "x": 320, "y": 100, "w": 200, "h": 120 } }
            ]
        }] }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid picture course");
    let mut h = TestHarness::new_with_size(course, (2400.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    frames(&mut h, 2);
    h
}

#[test]
fn hunt0170_d_picture_styles_frame_submenus_when_second_picture_is_framed() {
    let mut h = picture_harness();
    h.editor.run(
        "image.set_style",
        serde_json::json!({
            "slide": "sl1", "object": "pic2",
            "frame": { "kind": "gallery_mat" }
        }),
    );
    h.editor.selection.set_many(["pic1", "pic2"]);
    h.editor.ui.ribbon.tab = "picture_format";
    frames(&mut h, 3);

    let button = h
        .find_icon(coursecraft_render::Icon::FrameCorners)
        .expect("Picture Styles button");
    h.click_at(button);
    frames(&mut h, 2);

    let thickness = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Thickness"))
        .cloned()
        .expect("Thickness entry in Picture Styles menu");
    assert!(
        !thickness.disabled,
        "Thickness must be enabled for a multi-picture selection when one selected picture is framed"
    );

    for ids in [["pic1", "pic2"], ["pic2", "pic1"]] {
        h.editor.selection.set_many(ids);
        for property in 0..3 {
            let before = h.editor.session.course.clone();
            let target = crate::picture_style::target(&h.editor).unwrap();
            crate::picture_gallery::set_frame_property(&mut h.editor, &target, |frame| {
                let color = Some(coursecraft_course::Color("#123456".into()));
                match property {
                    0 => frame.color = color,
                    1 => frame.accent = color,
                    _ => frame.thickness = 2.0,
                }
            });
            let slide = h.editor.session.course.slide("sl1").unwrap();
            let old = before.slide("sl1").unwrap();
            assert_eq!(slide.object("pic1"), old.object("pic1"));
            assert_ne!(slide.object("pic2"), old.object("pic2"));
            h.editor.session.undo().unwrap();
            assert_eq!(h.editor.session.course, before);
        }
    }
}

#[test]
fn hidden_scene_rename_releases_map_keys() {
    let mut h = TestHarness::new_with_size(long_scene_course(12), (1280.0, 720.0));
    h.editor.ui.story_view = true;
    h.editor.selection.slide = "s1".into();
    frames(&mut h, 3);
    let header = h.editor.ui.course_map.scene_header_rects[0].1;
    h.double_click_at(header.center());
    frames(&mut h, 2);
    assert!(h.editor.ui.course_map.rename.is_some());
    h.type_text("Changed scene");
    let viewport = h.editor.ui.course_map.view.viewport_rect;
    for _ in 0..20 {
        h.scroll_over(viewport.center(), -80.0);
        if h.editor.ui.course_map.rename.is_none() {
            break;
        }
    }
    assert_eq!(h.editor.session.course.scenes[0].title, "Changed scene");
    frames(&mut h, 3);
    h.press(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(h.editor.selection.slide, "s2");
    h.press(Key::F2, Modifiers::NONE);
    assert!(h.editor.ui.course_map.slide_rename.is_some());
}
