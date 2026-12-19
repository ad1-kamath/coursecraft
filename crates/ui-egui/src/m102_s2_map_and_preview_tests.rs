//! M102 step s2: Course Map slide-title rename (double-click title and F2),
//! thumbnail double-click still opens the slide, and "Preview this scene".

use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Key, Modifiers};

fn two_slide_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "m102-s2-map", "title": "M102 S2 Map",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            { "id": "sc1", "title": "Scene One", "slides": [
                { "id": "s1", "title": "First Slide", "duration_ms": 3000 },
                { "id": "s2", "title": "Second Slide", "duration_ms": 3000 } ] }
        ]
    });
    Course::from_json(&json.to_string()).expect("valid two-slide course")
}

fn two_scene_course() -> Course {
    let slide = |id: &str, body: &str| {
        serde_json::json!({
            "id": id,
            "title": body,
            "duration_ms": 5000,
            "objects": [
                { "id": format!("txt_{id}"), "kind": { "type": "text", "text": body },
                  "frame": { "x": 80, "y": 60, "w": 300, "h": 50 } }
            ]
        })
    };
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m102-s2-preview",
        "title": "M102 S2 Preview",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            { "id": "sc1", "title": "Scene 1", "slides": [
                slide("s1", "Slide One Body"),
                slide("s2", "Slide Two Body") ] },
            { "id": "sc2", "title": "Scene 2", "slides": [
                slide("s3", "Slide Three Body"),
                slide("s4", "Slide Four Body") ] }
        ]
    });
    Course::from_json(&json.to_string()).expect("valid two-scene course")
}

fn open_map(course: Course) -> TestHarness {
    let mut h = TestHarness::new(course);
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
fn m102_s2_course_map_double_click_title_renames_and_thumbnail_opens_slide() {
    let mut h = open_map(two_slide_course());
    assert!(h.editor.ui.story_view);

    // Double-click slide 2's title: inline rename opens and we stay in the map.
    let title_center = h
        .editor
        .ui
        .course_map
        .title_rects
        .iter()
        .find(|(id, _)| id == "s2")
        .map(|(_, rect)| rect.center())
        .expect("slide 2 title rect in Course Map");
    h.double_click_at(title_center);
    h.idle_frame();
    assert!(
        h.editor.ui.story_view,
        "double-clicking a slide title must stay in Course Map"
    );
    let rename = h
        .editor
        .ui
        .course_map
        .slide_rename
        .as_ref()
        .expect("title double-click should start inline slide rename");
    assert_eq!(rename.scene, "s2");

    h.type_text("Renamed Slide");
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.course_map.slide_rename.is_none());
    assert!(h.editor.ui.story_view);
    assert_eq!(slide_title(&h, "s2"), "Renamed Slide");

    // One undo restores the original title.
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(slide_title(&h, "s2"), "Second Slide");

    // Double-clicking the thumbnail itself opens the slide in the editor.
    // Let the title double-click expire so the thumbnail clicks count on their own.
    h.advance_time(1.0);
    h.idle_frame();
    let thumb_center = h
        .editor
        .ui
        .course_map
        .thumb_rects
        .iter()
        .find(|(id, _)| id == "s2")
        .map(|(_, rect)| rect.center())
        .expect("slide 2 thumbnail rect in Course Map");
    h.double_click_at(thumb_center);
    h.idle_frame();
    assert!(
        !h.editor.ui.story_view,
        "double-clicking a thumbnail must open the slide and leave Course Map"
    );
    assert_eq!(h.editor.selection.slide, "s2");
}

#[test]
fn m102_s2_course_map_title_hit_target_is_at_least_24px() {
    let h = open_map(two_slide_course());
    let titles = &h.editor.ui.course_map.title_rects;
    assert_eq!(titles.len(), 2, "both slide titles are laid out");
    for (slide_id, rect) in titles {
        assert!(
            rect.width() >= 24.0 && rect.height() >= 24.0,
            "title hit target for {slide_id} is {rect:?}, smaller than 24x24"
        );
    }
    // The taller title still fits its row: it ends before the next thumbnail.
    let next_thumb_top = h
        .editor
        .ui
        .course_map
        .thumb_rects
        .iter()
        .find(|(id, _)| id == "s2")
        .map(|(_, rect)| rect.min.y)
        .expect("slide 2 thumbnail rect");
    let first_title_bottom = titles
        .iter()
        .find(|(id, _)| id == "s1")
        .map(|(_, rect)| rect.max.y)
        .expect("slide 1 title rect");
    assert!(
        first_title_bottom <= next_thumb_top,
        "slide 1 title bottom {first_title_bottom} overlaps slide 2 thumbnail top {next_thumb_top}"
    );
}

#[test]
fn m102_s2_course_map_f2_starts_slide_rename_and_commits_in_one_undo() {
    let mut h = open_map(two_slide_course());
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();

    h.press(Key::F2, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.story_view, "F2 rename must stay in Course Map");
    let rename = h
        .editor
        .ui
        .course_map
        .slide_rename
        .as_ref()
        .expect("F2 should start inline slide rename in Course Map");
    assert_eq!(rename.scene, "s1");

    h.type_text("Welcome");
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.course_map.slide_rename.is_none());
    assert_eq!(slide_title(&h, "s1"), "Welcome");

    // One undo restores the original title.
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(slide_title(&h, "s1"), "First Slide");

    // F2 is ignored while a text field has keyboard focus.
    h.editor.ui.inspector_tab = crate::InspectorTab::Slide;
    h.idle_frame();
    let title_field = h
        .find_text("Slide title")
        .map(|p| p + egui::vec2(110.0, 0.0))
        .expect("Slide title field");
    h.click_at(title_field);
    h.idle_frame();
    assert!(
        h.ctx.egui_wants_keyboard_input(),
        "Slide title field should own keyboard focus"
    );
    h.press(Key::F2, Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor.ui.course_map.slide_rename.is_none(),
        "F2 must not start Course Map rename while a text field has focus"
    );
    assert_eq!(slide_title(&h, "s1"), "First Slide");
}

#[test]
fn m102_s2_preview_this_scene_menu_item_previews_only_current_scene_slides() {
    let mut h = TestHarness::new(two_scene_course());
    h.editor.selection.slide = "s4".to_owned();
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
        "Preview this scene should be a partial (subset) preview"
    );
    assert!(
        h.find_text("Partial preview (2 slides)").is_some(),
        "scene 2 has exactly two slides"
    );
    assert!(h.find_text("1 / 2").is_some());
    assert!(
        h.find_text_last("Slide Three Body").is_some(),
        "preview starts at the first slide of scene 2"
    );
    assert!(
        h.find_text_last("Slide One Body").is_none(),
        "scene 1 slides must not be in the scene preview"
    );
    assert!(
        h.find_text_last("Slide Two Body").is_none(),
        "scene 1 slides must not be in the scene preview"
    );

    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.preview.is_none());

    // Disabled in Master View with the masters reason.
    h.editor.enter_master_view();
    h.idle_frame();
    open_top_preview_menu(&mut h);
    let pos = h
        .find_text_last("Preview this scene")
        .expect("Preview this scene menu item in masters");
    h.hover_at(pos);
    let tip = h.probe_tooltip(pos);
    assert_eq!(
        tip.as_deref(),
        Some("Not available in slide masters"),
        "expected slide-masters disabled reason, got {tip:?}"
    );
    h.click_at(pos);
    h.idle_frame();
    assert!(
        h.editor.preview.is_none(),
        "clicking disabled Preview this scene in slide masters must not open preview"
    );
}
