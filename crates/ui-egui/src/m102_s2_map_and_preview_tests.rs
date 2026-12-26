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
        "schema_version": 1,
        "id": "m102-s2-long",
        "title": "M102 S2 Long",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            { "id": "sc1", "title": "Long Scene", "slides": slides }
        ]
    });
    Course::from_json(&json.to_string()).expect("valid long-scene course")
}

fn open_map(course: Course) -> TestHarness {
    open_map_with_size(course, (1280.0, 900.0))
}

fn open_map_with_size(course: Course, size: (f32, f32)) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, size);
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
        .or_else(|| harness.find_text_in("⟦Preview⟧", menu_bar))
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
    let mut h = open_map(two_slide_course());
    for zoom in [1.0_f32, 0.6_f32] {
        h.editor.ui.course_map.view.zoom = zoom;
        h.idle_frame();
        let titles = &h.editor.ui.course_map.title_rects;
        assert_eq!(
            titles.len(),
            2,
            "both slide titles should be laid out at zoom {zoom}"
        );
        for (slide_id, rect) in titles {
            assert!(
                rect.width() >= 24.0 && rect.height() >= 24.0,
                "title hit target for {slide_id} at zoom {zoom} is {rect:?}, smaller than 24x24"
            );
        }
        let s1_thumb = h
            .editor
            .ui
            .course_map
            .thumb_rects
            .iter()
            .find(|(id, _)| id == "s1")
            .map(|(_, rect)| *rect)
            .expect("slide 1 thumbnail rect");
        let s2_thumb = h
            .editor
            .ui
            .course_map
            .thumb_rects
            .iter()
            .find(|(id, _)| id == "s2")
            .map(|(_, rect)| *rect)
            .expect("slide 2 thumbnail rect");
        let s1_title = titles
            .iter()
            .find(|(id, _)| id == "s1")
            .map(|(_, rect)| *rect)
            .expect("slide 1 title rect");
        let s2_title = titles
            .iter()
            .find(|(id, _)| id == "s2")
            .map(|(_, rect)| *rect)
            .expect("slide 2 title rect");
        assert!(
            s1_title.min.y >= s1_thumb.max.y,
            "at zoom {zoom}, slide 1 title top {} overlaps slide 1 thumbnail bottom {}",
            s1_title.min.y,
            s1_thumb.max.y
        );
        assert!(
            s1_title.max.y <= s2_thumb.min.y,
            "at zoom {zoom}, slide 1 title bottom {} overlaps slide 2 thumbnail top {}",
            s1_title.max.y,
            s2_thumb.min.y
        );
        assert!(
            s2_title.min.y >= s2_thumb.max.y,
            "at zoom {zoom}, slide 2 title top {} overlaps slide 2 thumbnail bottom {}",
            s2_title.min.y,
            s2_thumb.max.y
        );
    }
}

#[test]
fn m102_s2_f2_reveals_hidden_slide() {
    let mut h = open_map_with_size(long_scene_course(12), (1280.0, 720.0));
    h.editor
        .ui
        .course_map
        .view
        .collapsed
        .insert("sc1".to_owned());
    h.editor.selection.slide = "s12".to_owned();
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.course_map.view.collapsed.contains("sc1"));

    // F2 expands the collapsed scene, scrolls the offscreen last slide into view,
    // and focuses a visible rename field.
    h.press(Key::F2, Modifiers::NONE);
    h.idle_frame();
    assert!(
        !h.editor.ui.course_map.view.collapsed.contains("sc1"),
        "F2 on a hidden slide in a collapsed scene must expand the scene"
    );
    let rename = h
        .editor
        .ui
        .course_map
        .slide_rename
        .as_ref()
        .expect("F2 should open inline slide rename for s12");
    assert_eq!(rename.scene, "s12");
    let viewport = h.editor.ui.course_map.view.viewport_rect;
    let edit_rect = h
        .editor
        .ui
        .course_map
        .slide_rename_edit_rect
        .expect("rename editor must be drawn (not culled)");
    assert!(
        viewport.contains_rect(edit_rect),
        "rename editor {edit_rect:?} must be visible inside map viewport {viewport:?}"
    );
    assert!(
        h.ctx.egui_wants_keyboard_input(),
        "visible rename field must hold keyboard focus"
    );

    h.type_text("Twelfth Slide");
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.course_map.slide_rename.is_none());
    assert_eq!(slide_title(&h, "s12"), "Twelfth Slide");

    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(slide_title(&h, "s12"), "Slide 12");

    // Scroll back up until only a slide's title (not its thumbnail) is visible at the top of the
    // viewport, then verify double-clicking that visible title starts inline rename.
    let viewport = h.editor.ui.course_map.view.viewport_rect;
    let mut only_title_slide: Option<(String, egui::Rect)> = None;
    for _ in 0..80 {
        h.scroll_over(viewport.center(), 15.0);
        h.idle_frame();
        let vp = h.editor.ui.course_map.view.viewport_rect;
        if let Some((id, title_rect)) =
            h.editor.ui.course_map.title_rects.iter().find(|(id, tr)| {
                let thumb = h
                    .editor
                    .ui
                    .course_map
                    .thumb_rects
                    .iter()
                    .find(|(tid, _)| tid == id)
                    .map(|(_, r)| *r);
                thumb.is_some_and(|r| r.max.y < vp.min.y - 2.0) && vp.contains(tr.center())
            })
        {
            only_title_slide = Some((id.clone(), *title_rect));
            break;
        }
    }
    let (slide_id, title_rect) = only_title_slide
        .expect("scrolling should expose a slide whose thumbnail is above the clip while its title stays visible");
    let orig_title = slide_title(&h, &slide_id);
    h.double_click_at(title_rect.center());
    h.idle_frame();
    assert!(h.editor.ui.story_view);
    assert_eq!(
        h.editor
            .ui
            .course_map
            .slide_rename
            .as_ref()
            .map(|r| r.scene.as_str()),
        Some(slide_id.as_str())
    );
    assert!(
        h.editor.ui.course_map.slide_rename_edit_rect.is_some(),
        "rename editor should be visible after double-clicking title-only row"
    );
    h.type_text("Title Only Rename");
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(slide_title(&h, &slide_id), "Title Only Rename");
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(slide_title(&h, &slide_id), orig_title);
}

#[test]
fn m102_s2_f2_at_minimum_zoom_and_collapsed_first_slide_unobstructed() {
    // 1. Minimum zoom (25%): F2 opens an unobstructed, focused editor that does not overlap
    //    either its own thumbnail, the next slide's thumbnail, or the adjacent scene column.
    let mut h = open_map_with_size(two_scene_course(), (1280.0, 720.0));
    h.editor.ui.course_map.view.zoom = crate::course_map_view::MAP_ZOOM_MIN;
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();

    h.press(Key::F2, Modifiers::NONE);
    h.idle_frame();
    let edit_rect = h
        .editor
        .ui
        .course_map
        .slide_rename_edit_rect
        .expect("F2 at minimum zoom must open a visible rename editor");
    let viewport = h.editor.ui.course_map.view.viewport_rect;
    assert!(
        viewport.contains_rect(edit_rect),
        "rename editor {edit_rect:?} must be visible in viewport {viewport:?}"
    );
    let s1_thumb = h
        .editor
        .ui
        .course_map
        .thumb_rects
        .iter()
        .find(|(id, _)| id == "s1")
        .map(|(_, r)| *r)
        .expect("s1 thumb");
    let s2_thumb = h
        .editor
        .ui
        .course_map
        .thumb_rects
        .iter()
        .find(|(id, _)| id == "s2")
        .map(|(_, r)| *r)
        .expect("s2 thumb");
    let sc2_card = h
        .editor
        .ui
        .course_map
        .view
        .card_rects
        .iter()
        .find(|(id, _)| id == "sc2")
        .map(|(_, r)| *r)
        .expect("sc2 card");
    assert!(
        edit_rect.min.y >= s1_thumb.max.y,
        "rename editor top {} overlaps s1 thumbnail bottom {}",
        edit_rect.min.y,
        s1_thumb.max.y
    );
    assert!(
        edit_rect.max.y <= s2_thumb.min.y,
        "rename editor bottom {} overlaps s2 thumbnail top {}",
        edit_rect.max.y,
        s2_thumb.min.y
    );
    assert!(
        edit_rect.max.x <= sc2_card.min.x,
        "rename editor right {} overlaps adjacent scene card left {}",
        edit_rect.max.x,
        sc2_card.min.x
    );
    assert!(h.ctx.egui_wants_keyboard_input());
    h.type_text("Zoomed Rename");
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(slide_title(&h, "s1"), "Zoomed Rename");
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(slide_title(&h, "s1"), "Slide One Body");

    // 2. Collapsed first slide: F2 keeps the scene collapsed, the slide count stays in the
    //    card's header, clear of the editor, and the rename commits in one undo.
    h.editor.ui.course_map.view.zoom = 1.0;
    h.editor
        .ui
        .course_map
        .view
        .collapsed
        .insert("sc1".to_owned());
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();
    assert!(
        h.find_text("2 slides").is_some(),
        "collapsed scene should show its slide count before rename"
    );

    h.press(Key::F2, Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor.ui.course_map.view.collapsed.contains("sc1"),
        "renaming a collapsed scene's first slide keeps the scene collapsed"
    );
    let count = h.find_text("2 slides").expect("slide count in the header");
    let collapsed_edit = h
        .editor
        .ui
        .course_map
        .slide_rename_edit_rect
        .expect("collapsed first-slide rename editor");
    assert!(
        !collapsed_edit.expand(4.0).contains(count),
        "the slide count {count:?} must stay clear of the editor {collapsed_edit:?}"
    );
    let sc1_card = h
        .editor
        .ui
        .course_map
        .view
        .card_rects
        .iter()
        .find(|(id, _)| id == "sc1")
        .map(|(_, r)| *r)
        .expect("sc1 card");
    assert!(
        sc1_card.contains_rect(collapsed_edit),
        "collapsed rename editor {collapsed_edit:?} should sit inside scene card {sc1_card:?}"
    );
    assert!(h.ctx.egui_wants_keyboard_input());
    h.type_text("Collapsed First");
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(slide_title(&h, "s1"), "Collapsed First");
    assert!(
        h.find_text("2 slides").is_some(),
        "slide count stays after the rename commits"
    );
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(slide_title(&h, "s1"), "Slide One Body");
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
    h.editor.ui.properties_tab = crate::PropertiesTab::Slide;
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
    assert_eq!(
        preview.preview_play_order_for_test(),
        Some(&["s3".to_owned(), "s4".to_owned()][..]),
        "Preview this scene must play exactly scene 2's slides [s3, s4]"
    );
    assert_eq!(
        preview.state.as_ref().map(|s| s.slide),
        Some(0),
        "preview starts on index 0 (s3)"
    );
    let preview_rect = preview.window_rect.expect("preview window rect");
    assert!(
        h.find_text_in("Previewing 2 slides only", preview_rect)
            .is_some(),
        "scene 2 has exactly two slides"
    );
    assert!(h.find_text_in("1 / 2", preview_rect).is_some());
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

    // Advance inside the preview to slide 2 / 2 and verify the preview itself shows Slide Four Body.
    let next_rect = h
        .editor
        .preview
        .as_ref()
        .and_then(|p| p.frame.chrome_rect(&coursecraft_render::ChromeButton::Next))
        .expect("Next button rect in preview");
    h.click_at(next_rect.center());
    h.idle_frame();
    h.idle_frame();
    let preview = h.editor.preview.as_ref().expect("preview still open");
    assert_eq!(
        preview.state.as_ref().map(|s| s.slide),
        Some(1),
        "preview should advance to index 1 (s4)"
    );
    assert!(
        h.find_text_in("2 / 2", preview_rect).is_some(),
        "preview counter should advance to 2 / 2"
    );
    // Check the preview's own painted shapes (above the backdrop), not the background editor canvas.
    let shapes = h.frame_shapes(Vec::new());
    let has_text_in_shape = |shape: &egui::epaint::Shape, needle: &str| -> bool {
        fn walk(shape: &egui::epaint::Shape, needle: &str) -> bool {
            match shape {
                egui::epaint::Shape::Text(t) => t.galley.text() == needle,
                egui::epaint::Shape::Vec(v) => v.iter().any(|s| walk(s, needle)),
                _ => false,
            }
        }
        walk(shape, needle)
    };
    let preview_backdrop_idx = shapes
        .iter()
        .position(|cs| {
            matches!(
                &cs.shape,
                egui::epaint::Shape::Rect(r) if r.fill == crate::preview::PREVIEW_BACKDROP_COLOR
            )
        })
        .expect("preview backdrop painted");
    let preview_shapes = &shapes[preview_backdrop_idx..];
    assert!(
        preview_shapes
            .iter()
            .any(|cs| has_text_in_shape(&cs.shape, "Slide Four Body")),
        "preview itself must render Slide Four Body on slide 2 / 2"
    );
    assert!(
        !preview_shapes
            .iter()
            .any(|cs| has_text_in_shape(&cs.shape, "Slide Three Body")),
        "preview should no longer render Slide Three Body on slide 2 / 2"
    );

    // Close the preview (clicking Next moved focus into player chrome, so click the backdrop outside).
    h.click_at(egui::pos2(2.0, 2.0));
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

#[test]
fn m102_s2_preview_this_scene_is_localized_in_menu_and_ribbon() {
    let mut h = TestHarness::new_with_size(two_scene_course(), (1280.0, 800.0));
    h.editor.set_language("pseudo");
    h.idle_frame();

    // 1. Top-level Preview menu draws "Preview this scene" through tl!.
    open_top_preview_menu(&mut h);
    assert!(
        h.find_text_last("⟦Preview this scene⟧").is_some(),
        "Preview this scene must be localized in the top-level Preview menu"
    );
    assert!(
        h.find_text_last("Preview this scene").is_none(),
        "raw English 'Preview this scene' must not appear under pseudo locale"
    );
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    // 2. Top-level Preview menu in Master View localizes the disabled tooltip too.
    h.editor.enter_master_view();
    h.idle_frame();
    open_top_preview_menu(&mut h);
    let disabled_item = h
        .find_text_last("⟦Preview this scene⟧")
        .expect("localized Preview this scene item in masters");
    h.hover_at(disabled_item);
    let tip = h.probe_tooltip(disabled_item);
    assert_eq!(
        tip.as_deref(),
        Some("⟦Not available in slide masters⟧"),
        "Master View disabled tooltip must be localized, got {tip:?}"
    );
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    h.editor.leave_master_view();
    h.idle_frame();

    // 3. Ribbon Preview split dropdown shares show_preview_menu_items and localizes both label and reason.
    h.screen_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1920.0, 800.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    h.idle_frame();
    let preview_arrow = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("⟦⟦Preview⟧ options⟧"))
        .map(|w| w.bounds.center())
        .expect("localized Preview split button dropdown arrow in ribbon");
    h.click_at(preview_arrow);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text_last("⟦Preview this scene⟧").is_some(),
        "Preview this scene must be localized in the ribbon Preview dropdown"
    );
    assert!(
        h.find_text_last("Preview this scene").is_none(),
        "raw English 'Preview this scene' must not appear in the ribbon dropdown"
    );
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    // Empty slide selection in the ribbon Preview dropdown localizes the disabled reason.
    h.editor.selection.slide.clear();
    h.idle_frame();
    let preview_arrow = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("⟦⟦Preview⟧ options⟧"))
        .map(|w| w.bounds.center())
        .expect("localized Preview split button dropdown arrow in ribbon");
    h.click_at(preview_arrow);
    h.idle_frame();
    h.idle_frame();
    let ribbon_item = h
        .find_text_last("⟦Preview this scene⟧")
        .expect("localized Preview this scene item in ribbon dropdown");
    h.hover_at(ribbon_item);
    let ribbon_tip = h.probe_tooltip(ribbon_item);
    assert_eq!(
        ribbon_tip.as_deref(),
        Some("⟦Select a slide first⟧"),
        "ribbon dropdown disabled reason must be localized, got {ribbon_tip:?}"
    );
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    // Question bank slide in the ribbon Preview dropdown localizes the bank disabled reason.
    let bank_out = h
        .editor
        .run("bank.create", serde_json::json!({ "title": "Bank One" }))
        .expect("bank.create");
    let bank_id = bank_out["id"].as_str().expect("bank id").to_owned();
    let bank_slide_out = h
        .editor
        .run(
            "bank.add_question",
            serde_json::json!({ "bank": bank_id, "kind": "multiple_choice", "prompt": "Bank Question" }),
        )
        .expect("bank.add_question");
    let bank_slide_id = bank_slide_out["id"]
        .as_str()
        .expect("bank slide id")
        .to_owned();
    h.editor.selection.slide = bank_slide_id;
    h.idle_frame();
    let preview_arrow = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("⟦⟦Preview⟧ options⟧"))
        .map(|w| w.bounds.center())
        .expect("localized Preview split button dropdown arrow in ribbon (bank)");
    h.click_at(preview_arrow);
    h.idle_frame();
    h.idle_frame();
    let bank_item = h
        .find_text_last("⟦Preview this scene⟧")
        .expect("localized Preview this scene item in ribbon dropdown (bank)");
    h.hover_at(bank_item);
    let bank_tip = h.probe_tooltip(bank_item);
    assert_eq!(
        bank_tip.as_deref(),
        Some("⟦Question bank slides can't be previewed directly⟧"),
        "bank slide disabled reason must be localized, got {bank_tip:?}"
    );
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    // Master View in the ribbon disables Preview on the Home tab with a localized tooltip.
    h.editor.enter_master_view();
    h.idle_frame();
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();
    let preview_main = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("⟦Preview⟧"))
        .map(|w| w.bounds.center())
        .expect("localized Preview button in ribbon (masters)");
    let master_ribbon_tip = h.probe_tooltip(preview_main);
    assert!(
        master_ribbon_tip
            .as_deref()
            .is_some_and(|tip| tip.contains("⟦Not available in Master View⟧")),
        "Master View ribbon Preview tooltip must be localized, got {master_ribbon_tip:?}"
    );
}
