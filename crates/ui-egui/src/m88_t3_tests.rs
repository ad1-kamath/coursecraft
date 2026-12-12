//! M88 T3: layouts in the editor: the masters panel, the Slide Master ribbon, New Slide and
//! Apply Layout, and the canvas placeholder hints through a layout.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::ribbon::spec::UiAction;
use crate::slides::{layout_groups, master_panel_rows, selected_top_level_master};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, PlaceholderKind};
use egui::pos2;
use serde_json::json;

/// Master `m1` (a text placeholder `ph_parent`) with layouts `l1` ("Title only", own
/// placeholder `ph_layout`) and `l2` ("Plain"), a second master `m2` with no layouts, and
/// slides `s1` on `l1`, `s2` on `l2`, `s3` on `m2`.
fn course() -> Course {
    serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m88-t3",
        "title": "Layouts",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [
            { "id": "m1", "title": "Master One", "objects": [
                { "id": "ph_parent", "placeholder": "text",
                  "kind": { "type": "text", "text": "",
                            "style": { "font": "Inter", "size": 30, "color": "#00AA00" } },
                  "frame": { "x": 100, "y": 400, "w": 400, "h": 100 } },
                { "id": "bar", "kind": { "type": "text", "text": "Parent bar" },
                  "frame": { "x": 0, "y": 0, "w": 200, "h": 40 } }
            ] },
            { "id": "l1", "title": "Title only", "master": "m1", "objects": [
                { "id": "ph_layout", "placeholder": "title",
                  "kind": { "type": "text", "text": "",
                            "style": { "font": "Inter", "size": 40, "color": "#AA0000" } },
                  "frame": { "x": 100, "y": 100, "w": 600, "h": 120 } }
            ] },
            { "id": "l2", "title": "Plain", "master": "m1", "objects": [] },
            { "id": "m2", "title": "Master Two", "objects": [] }
        ],
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [
            { "id": "s1", "title": "One", "master": "l1", "objects": [] },
            { "id": "s2", "title": "Two", "master": "l2", "objects": [] },
            { "id": "s3", "title": "Three", "master": "m2", "objects": [] }
        ] }]
    }))
    .expect("valid course")
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(course(), (1600.0, 1000.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    h
}

fn slide_point(h: &TestHarness, x: f32, y: f32) -> egui::Pos2 {
    let rect = h.editor.ui.last_slide_rect.expect("slide rect");
    pos2(
        rect.min.x + x * rect.width() / 1280.0,
        rect.min.y + y * rect.height() / 720.0,
    )
}

#[test]
fn panel_rows_put_each_layout_under_its_master_in_any_stored_order() {
    let mut c = course();
    // Store the layouts before their master: the rows still follow the family.
    let m1 = c.masters.remove(0);
    c.masters.push(m1);
    let rows = master_panel_rows(&c);
    let ids: Vec<(&str, bool)> = rows
        .iter()
        .map(|(i, layout)| (c.masters[*i].id.as_str(), *layout))
        .collect();
    assert_eq!(
        ids,
        [("m2", false), ("m1", false), ("l1", true), ("l2", true)]
    );
    // A layout whose parent is missing is a top-level row, shown once.
    let mut c = course();
    c.masters.remove(0);
    let rows = master_panel_rows(&c);
    assert_eq!(rows.len(), c.masters.len());
    assert!(rows.iter().all(|(_, layout)| !layout));
}

#[test]
fn layout_groups_list_masters_with_their_layouts() {
    let groups = layout_groups(&course());
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].master.0, "m1");
    assert_eq!(
        groups[0].layouts,
        [
            ("l1".to_owned(), "Title only".to_owned()),
            ("l2".to_owned(), "Plain".to_owned())
        ]
    );
    assert!(groups[1].layouts.is_empty());
    let c = course();
    assert_eq!(selected_top_level_master(&c, "l2").as_deref(), Some("m1"));
    assert_eq!(selected_top_level_master(&c, "m2").as_deref(), Some("m2"));
    assert_eq!(selected_top_level_master(&c, "s1"), None);
}

#[test]
fn masters_panel_draws_layouts_under_their_master() {
    let mut h = harness();
    h.editor.enter_master_view();
    h.idle_frame();
    h.idle_frame();
    let master = h.find_text("Master One").expect("master title");
    let layout = h.find_text("Title only").expect("layout title");
    assert!(layout.y > master.y, "the layout sits below its master");
    assert!(
        layout.x > master.x,
        "the layout is indented under its master"
    );
}

#[test]
fn insert_layout_adds_under_the_master_and_selects_it_in_one_undo_step() {
    let mut h = harness();
    h.editor.enter_master_view();
    h.editor.selection.slide = "l1".into();
    h.idle_frame();
    assert!(crate::ribbon::ui_available(&h.editor, UiAction::InsertLayout).is_ok());
    let before = h.editor.session.course.clone();
    let button = h
        .find_text("Insert\nLayout")
        .or_else(|| h.find_text("Insert Layout"));
    h.click_at(button.expect("Insert Layout button"));
    h.idle_frame();
    let course = &h.editor.session.course;
    assert_eq!(
        course.layouts_of("m1").count(),
        3,
        "added under the layout's master"
    );
    let new_id = h.editor.selection.slide.clone();
    assert!(course.is_layout(&new_id));
    assert!(!before.masters.iter().any(|m| m.id == new_id));
    h.editor.run("edit.undo", json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn duplicate_layout_needs_a_layout_and_copies_it() {
    let mut h = harness();
    h.editor.enter_master_view();
    h.editor.selection.slide = "m1".into();
    h.idle_frame();
    assert_eq!(
        crate::ribbon::ui_available(&h.editor, UiAction::DuplicateLayout),
        Err("Select a layout first")
    );
    h.editor.selection.slide = "l1".into();
    h.idle_frame();
    assert!(crate::ribbon::ui_available(&h.editor, UiAction::DuplicateLayout).is_ok());
    crate::slides::run_layout_command(&mut h.editor, "master.duplicate_layout", "l1");
    let copy = h.editor.selection.slide.clone();
    assert_ne!(copy, "l1");
    let c = &h.editor.session.course;
    assert!(c.is_layout(&copy));
    assert_eq!(c.master(&copy).unwrap().objects.len(), 1);
}

#[test]
fn hide_background_graphics_in_master_view_belongs_to_the_layout() {
    let mut h = harness();
    h.editor.enter_master_view();
    h.editor.selection.slide = "m1".into();
    h.idle_frame();
    assert!(crate::ribbon::ui_available(&h.editor, UiAction::HideMasterGraphics).is_err());
    h.editor.selection.slide = "l1".into();
    h.idle_frame();
    assert!(crate::ribbon::ui_available(&h.editor, UiAction::HideMasterGraphics).is_ok());
    let button = h
        .find_text("Hide Background\nGraphics")
        .or_else(|| h.find_text("Hide Background Graphics"))
        .expect("Hide Background Graphics");
    h.click_at(button);
    h.idle_frame();
    assert!(
        h.editor
            .session
            .course
            .master("l1")
            .unwrap()
            .hide_master_graphics
    );
    assert!(
        !h.editor
            .session
            .course
            .master("m1")
            .unwrap()
            .hide_master_graphics
    );
    // The slide on that layout now draws the layout only.
    let c = &h.editor.session.course;
    let s1 = c.slide("s1").unwrap();
    assert_eq!(c.slide_masters(s1).len(), 1);
}

#[test]
fn apply_layout_gives_every_selected_slide_the_layout() {
    let mut h = harness();
    h.editor.selection.slide = "s1".into();
    h.editor.selection.also_slides = vec!["s3".into()];
    crate::slides::apply_layout(&mut h.editor, "l2");
    let c = &h.editor.session.course;
    assert_eq!(c.slide("s1").unwrap().master.as_deref(), Some("l2"));
    assert_eq!(c.slide("s3").unwrap().master.as_deref(), Some("l2"));
    assert_eq!(c.slide("s2").unwrap().master.as_deref(), Some("l2"));
    h.editor.run("edit.undo", json!({}));
    assert_eq!(
        h.editor
            .session
            .course
            .slide("s3")
            .unwrap()
            .master
            .as_deref(),
        Some("m2")
    );
}

#[test]
fn apply_layout_is_disabled_without_masters_or_in_master_view() {
    let mut h = harness();
    assert!(crate::ribbon::ui_available(&h.editor, UiAction::ApplyLayout).is_ok());
    h.editor.enter_master_view();
    assert!(crate::ribbon::ui_available(&h.editor, UiAction::ApplyLayout).is_err());
    h.editor.leave_master_view();
    let ids: Vec<String> = h
        .editor
        .session
        .course
        .masters
        .iter()
        .map(|m| m.id.clone())
        .collect();
    for slide in ["s1", "s2", "s3"] {
        h.editor.run(
            "slide.set_master",
            json!({ "slides": [slide], "master": null }),
        );
    }
    for id in ids.iter().rev() {
        h.editor.run("master.delete", json!({ "master": id }));
    }
    assert!(h.editor.session.course.masters.is_empty());
    assert_eq!(
        crate::ribbon::ui_available(&h.editor, UiAction::ApplyLayout),
        Err("This course has no masters")
    );
}

#[test]
fn placeholder_hints_and_clicks_reach_the_layout_and_its_parent() {
    let mut h = harness();
    h.editor.selection.slide = "s1".into();
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("Click to add title").is_some(),
        "the layout's title placeholder hint"
    );
    assert!(
        h.find_text("Click to add text").is_some(),
        "the parent master's text placeholder hint through the layout"
    );
    // Clicking the parent's hint fills it on the slide.
    h.click_at(slide_point(&h, 300.0, 450.0));
    h.idle_frame();
    let slide = h.editor.session.course.slide("s1").unwrap();
    assert!(
        slide.object("ph_parent").is_some(),
        "filled from the parent"
    );
    // Clicking the layout's title hint fills the title.
    h.click_at(slide_point(&h, 300.0, 160.0));
    h.idle_frame();
    let slide = h.editor.session.course.slide("s1").unwrap();
    let title = slide.object("ph_layout").expect("filled from the layout").0;
    assert_eq!(title.placeholder, None);
    // A layout that hides master graphics shows no parent hint.
    h.editor.run(
        "master.update",
        json!({ "master": "l2", "hide_master_graphics": true }),
    );
    h.editor.selection.slide = "s2".into();
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("Click to add text").is_none());
}

#[test]
fn new_slide_from_a_layout_fills_the_title_and_selects_the_slide() {
    let mut h = harness();
    h.editor.selection.slide = "s1".into();
    let result = h
        .editor
        .run(
            "slide.add_with_layout",
            json!({ "layout": "l1", "after": "s1" }),
        )
        .expect("add");
    let id = result["id"].as_str().unwrap().to_owned();
    assert_eq!(h.editor.selection.slide, id);
    let slide = h.editor.session.course.slide(&id).unwrap();
    assert_eq!(slide.master.as_deref(), Some("l1"));
    let (title, _) = slide.object("ph_layout").expect("title placeholder filled");
    assert!(title.placeholder.is_none());
    assert_eq!(PlaceholderKind::Title.id(), "title");
}

#[test]
fn delete_dialog_counts_slides_on_the_layouts_of_the_master() {
    let c = course();
    // m1 has no slide of its own, but two use its layouts: deleting it asks first.
    let mut h = TestHarness::new_with_size(c, (1600.0, 1000.0));
    h.idle_frame();
    crate::slides::request_master_delete(&mut h.editor, "m1");
    assert_eq!(h.editor.ui.pending_delete_master.as_deref(), Some("m1"));
}

#[test]
fn fixa_delete_dialog_counts_question_bank_slides() {
    let mut c = course();
    // Only a bank slide uses m2: the confirmation must still appear.
    for sc in &mut c.scenes {
        for sl in &mut sc.slides {
            if sl.master.as_deref() == Some("m2") {
                sl.master = None;
            }
        }
    }
    c.banks = serde_json::from_value(json!([{ "id": "b1", "title": "Bank", "slides": [
        { "id": "bs1", "title": "Q", "master": "m2", "objects": [] }
    ] }]))
    .expect("bank");
    let mut h = TestHarness::new_with_size(c, (1600.0, 1000.0));
    h.idle_frame();
    crate::slides::request_master_delete(&mut h.editor, "m2");
    assert_eq!(h.editor.ui.pending_delete_master.as_deref(), Some("m2"));
}

#[test]
fn thumbnail_of_a_slide_on_a_layout_follows_the_parent_master() {
    let mut h = harness();
    h.idle_frame();
    let before = h.editor.ui.thumbnail_cache.len();
    assert!(before > 0);
    // Changing only the parent master's objects must refresh a slide that uses a layout.
    h.editor.run(
        "object.add",
        json!({ "slide": "m1", "id": "extra",
                "kind": { "type": "text", "text": "Extra" },
                "frame": { "x": 0, "y": 600, "w": 100, "h": 40 } }),
    );
    let course = h.editor.session.course.clone();
    let revision = h.editor.session.revision;
    let slide = course.slide("s1").unwrap();
    let last = h.editor.session.last_changed_slide().map(str::to_owned);
    let (_, items) =
        h.editor
            .ui
            .thumbnail_cache
            .get_or_compose(revision, last.as_deref(), &course, slide);
    assert!(
        items
            .iter()
            .any(|item| format!("{:?}", item.visual).contains("Extra")),
        "the parent master's new object is in the layout slide's thumbnail"
    );
}

#[test]
fn context_menu_new_slide_params_name_layout_after_and_scene() {
    assert_eq!(
        crate::slides::new_slide_with_layout_params("l1", "s2", "sc1"),
        json!({ "layout": "l1", "after": "s2", "scene": "sc1" })
    );
    let mut h = harness();
    let params = crate::slides::new_slide_with_layout_params("l1", "s2", "sc1");
    let out = h.editor.run("slide.add_with_layout", params).expect("add");
    let c = &h.editor.session.course;
    let order: Vec<&str> = c.scenes[0].slides.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(order[2], out["id"].as_str().unwrap(), "{order:?}");
}

#[test]
fn a_layout_row_thumbnail_draws_its_parent_underneath() {
    let mut h = harness();
    let course = h.editor.session.course.clone();
    let layout = course.master("l1").unwrap();
    let revision = h.editor.session.revision;
    let (_, items) = h
        .editor
        .ui
        .thumbnail_cache
        .get_or_compose(revision, None, &course, layout);
    assert!(
        items
            .iter()
            .any(|item| format!("{:?}", item.visual).contains("Parent bar")),
        "the parent master's object is under the layout's thumbnail"
    );
}

#[test]
fn fixa_timeline_scrub_animates_parent_and_layout_objects_each_at_its_own_time() {
    // The parent's and the layout's first object share kind and frame; the parent fades in
    // from 0 ms, the layout's only at 4000 ms. At 500 ms the parent is mid-fade and the
    // layout's object is not on yet.
    let fade = json!({ "effect": { "type": "fade" }, "duration_ms": 1000, "easing": "linear" });
    let obj = |id: &str, start: u32| {
        json!({ "id": id, "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
            "frame": { "x": 100, "y": 80, "w": 300, "h": 120 },
            "timing": { "start_ms": start }, "entrance": fade })
    };
    let c: Course = serde_json::from_value(json!({
        "schema_version": 1, "id": "fixa", "title": "T",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [
            { "id": "m1", "title": "Parent", "duration_ms": 5000, "objects": [obj("pa", 0)] },
            { "id": "l1", "title": "Layout", "master": "m1", "duration_ms": 5000,
              "objects": [obj("la", 4000)] }
        ],
        "scenes": [{ "id": "sc", "title": "S", "slides": [
            { "id": "s1", "title": "One", "master": "l1", "duration_ms": 5000 } ] }]
    }))
    .expect("course");
    let slide = c.slide("s1").expect("s1");
    let base = coursecraft_render::compose_authoring_layers_opts(&c, slide, None, &[], false, true);
    let masters = c.slide_masters(slide);
    assert_eq!(masters.len(), 2);
    let played = crate::canvas::timeline_animated_items(&base, slide, &masters, c.slide_size, 500);
    let mids = played
        .iter()
        .filter(|i| (i.opacity - 0.5).abs() < 0.05)
        .count();
    assert_eq!(mids, 1, "the parent object is mid-fade");
    assert!(
        played.iter().all(|i| i.opacity < 0.9),
        "no object is fully on yet: {:?}",
        played.iter().map(|i| i.opacity).collect::<Vec<_>>()
    );
}

fn open_apply_layout_menu(h: &mut TestHarness) {
    let top_h = h.top_bars_height();
    let arrow = h
        .last_widgets
        .iter()
        .find(|w| {
            w.label.as_deref() == Some("Apply Layout options") && w.bounds.center().y <= top_h
        })
        .map(|w| w.bounds)
        .expect("Apply Layout options arrow");
    h.click_at(arrow.center());
    h.idle_frame();
}

#[test]
fn m90b_4_apply_layout_menu_offers_add_standard_layouts_for_empty_master() {
    let mut h = harness();
    assert_eq!(h.editor.session.course.layouts_of("m2").count(), 0);
    open_apply_layout_menu(&mut h);
    let add_pos = h
        .find_text("Add standard layouts")
        .expect("Add standard layouts should be shown for empty master m2");
    h.click_at(add_pos);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.layouts_of("m2").count(),
        9,
        "clicking Add standard layouts should add the 9 standard layouts"
    );
    h.editor.run("edit.undo", json!({}));
    assert_eq!(
        h.editor.session.course.layouts_of("m2").count(),
        0,
        "one undo should remove all 9 added layouts"
    );
}

#[test]
fn m90b_4_apply_layout_menu_hides_add_standard_layouts_when_master_has_layouts() {
    let mut h = harness();
    h.editor
        .run("master.add_standard_layouts", json!({ "master": "m2" }))
        .expect("populate m2");
    h.idle_frame();
    open_apply_layout_menu(&mut h);
    assert!(
        h.find_text("Add standard layouts").is_none(),
        "Add standard layouts must not appear when every master already has layouts"
    );
}

#[test]
fn m90b_6_master_edits_show_after_leaving_master_view() {
    let mut h = harness();
    // Fill `ph_layout` on slide `s1` (which uses layout `l1` under parent `m1`) with custom text.
    h.editor
        .run(
            "slide.fill_placeholder",
            json!({ "slide": "s1", "placeholder": "ph_layout" }),
        )
        .expect("fill placeholder");
    h.editor
        .run(
            "object.update",
            json!({
                "slide": "s1",
                "object": "ph_layout",
                "kind": {
                    "type": "text",
                    "text": "Keep This Title",
                    "style": { "font": "Inter", "size": 40, "color": "#AA0000" }
                }
            }),
        )
        .expect("set slide title text");
    h.idle_frame();

    // Enter Master View, edit parent master `m1`'s background and layout `l1`'s placeholder frame.
    h.editor.enter_master_view();
    h.idle_frame();
    h.editor
        .run(
            "slide.set_background",
            json!({ "slide": "m1", "background": "#224466" }),
        )
        .expect("set master background");
    h.editor
        .run(
            "object.set_frame",
            json!({
                "slide": "l1",
                "object": "ph_layout",
                "frame": { "x": 220, "y": 160, "w": 540, "h": 110 }
            }),
        )
        .expect("move layout placeholder");
    h.idle_frame();

    // Leave Master View back to Normal view on `s1`.
    h.editor.leave_master_view();
    h.idle_frame();

    // Verify `s1`'s filled placeholder moved while keeping its text.
    let course = h.editor.session.course.clone();
    let slide = course.slide("s1").expect("s1");
    let obj = slide.object("ph_layout").expect("ph_layout").0;
    assert_eq!(obj.frame.x, 220.0);
    assert_eq!(obj.frame.y, 160.0);
    assert_eq!(obj.frame.w, 540.0);
    assert_eq!(obj.frame.h, 110.0);
    match &obj.kind {
        coursecraft_course::ObjectKind::Text { text, .. } => {
            assert_eq!(text, "Keep This Title");
        }
        other => panic!("expected text, got {other:?}"),
    }

    // Verify thumbnail cache reflects the new master background and placeholder position + text.
    let revision = h.editor.session.revision;
    let last = h.editor.session.last_changed_slide().map(str::to_owned);
    let (bg, thumb_items) =
        h.editor
            .ui
            .thumbnail_cache
            .get_or_compose(revision, last.as_deref(), &course, slide);
    assert_eq!(bg, egui::Color32::from_rgb(0x22, 0x44, 0x66));
    assert!(
        thumb_items
            .iter()
            .any(|item| (item.rect.min.x - 220.0).abs() < 1.0
                && format!("{:?}", item.visual).contains("Keep This Title")),
        "thumbnail should show moved placeholder with kept text"
    );

    // Verify Normal view canvas compose output reflects the new background and moved placeholder.
    let canvas_items =
        coursecraft_render::compose_authoring_layers_opts(&course, slide, None, &[], false, true);
    assert!(
        canvas_items
            .iter()
            .any(|item| (item.rect.min.x - 220.0).abs() < 1.0
                && format!("{:?}", item.visual).contains("Keep This Title")),
        "canvas should show moved placeholder with kept text"
    );
}

#[test]
fn m90b_6_master_background_and_layout_placeholder_edit_reach_render_and_publish() {
    use std::sync::Arc;

    let initial: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m90b-6-e2e",
        "title": "Master Edit End-to-End",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [
            {
                "id": "m1",
                "title": "Parent",
                "background": "#FFFFFF",
                "objects": []
            },
            {
                "id": "l1",
                "title": "Title",
                "master": "m1",
                "objects": [
                    {
                        "id": "ph_title",
                        "placeholder": "title",
                        "kind": { "type": "text", "text": "", "style": { "size": 36, "color": "#FFFFFF" } },
                        "frame": { "x": 50, "y": 40, "w": 600, "h": 90 }
                    }
                ]
            }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "master": "l1",
                "objects": [{
                    "id": "ph_title",
                    "kind": { "type": "text", "text": "Slide Title", "style": { "size": 36, "color": "#FFFFFF" } },
                    "frame": { "x": 50, "y": 40, "w": 600, "h": 90 }
                }]
            }]
        }]
    }))
    .expect("valid initial course");

    let mut session = coursecraft_engine::Session::new(initial);
    session
        .execute(
            "slide.set_background",
            &json!({ "slide": "m1", "background": "#224466" }),
        )
        .expect("set parent master background");
    session
        .execute(
            "object.set_frame",
            &json!({
                "slide": "l1",
                "object": "ph_title",
                "frame": { "x": 210, "y": 150, "w": 600, "h": 90 }
            }),
        )
        .expect("move layout placeholder");

    let slide = session.course.slide("s1").expect("s1");
    assert_eq!(session.course.slide_background(slide).0, "#224466");
    assert_eq!(
        coursecraft_render::slide_background_with_override(
            &session.course,
            slide,
            &coursecraft_render::AuthoringPreviewOverride::default(),
        )
        .0,
        "#224466"
    );
    let authoring = coursecraft_render::compose_authoring(&session.course, slide, None);
    assert!(
        authoring
            .iter()
            .any(|item| (item.rect.min.x - 210.0).abs() < 1.0
                && (item.rect.min.y - 150.0).abs() < 1.0
                && format!("{:?}", item.visual).contains("Slide Title")),
        "compose_authoring should render propagated placeholder rect with slide text"
    );

    let player = coursecraft_logic::Player::new(&session.course).expect("player");
    let played = coursecraft_render::compose(&player);
    assert!(
        played
            .iter()
            .any(|item| (item.rect.min.x - 210.0).abs() < 1.0
                && (item.rect.min.y - 150.0).abs() < 1.0
                && format!("{:?}", item.visual).contains("Slide Title")),
        "compose(&player) should render propagated placeholder rect with slide text"
    );

    let player_files = vec![coursecraft_publish::PackageFile {
        path: "index.html".to_owned(),
        bytes: Arc::from(b"<!doctype html><html></html>".as_slice()),
    }];
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let json_text = session.course.to_json_compact().expect("compact json");
    let input = coursecraft_publish::PackageInput {
        course: &session.course,
        course_json: &json_text,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let web_files = coursecraft_publish::build_package_standard(
        &input,
        coursecraft_publish::PackageStandard::Web,
    )
    .expect("web publish");
    let course_bytes = &web_files
        .iter()
        .find(|f| f.path == "course.json")
        .expect("published course.json")
        .bytes;
    let published_json = std::str::from_utf8(course_bytes).expect("utf-8 course.json");
    let published = Course::from_json(published_json).expect("parse published course");

    let published_slide = published.slide("s1").expect("published s1");
    assert_eq!(published.slide_background(published_slide).0, "#224466");
    let published_player = coursecraft_logic::Player::new(&published).expect("published player");
    let published_played = coursecraft_render::compose(&published_player);
    assert!(
        published_played
            .iter()
            .any(|item| (item.rect.min.x - 210.0).abs() < 1.0
                && (item.rect.min.y - 150.0).abs() < 1.0
                && format!("{:?}", item.visual).contains("Slide Title")),
        "published course should render propagated placeholder rect with slide text"
    );
}
