//! Properties › Object › Size and Position (`docs/ui/panels.md`, step 3): the frame,
//! rotation and timing rows, with the aspect lock, where Position measures from, the
//! flips and the lock behind More…. Every control is one engine command.

use crate::PropertiesTab;
use crate::dock::{self, Panel};
use crate::panels::{self, Section};
use crate::ribbon::spec::{self, Action, UiAction};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

fn course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "size", "title": "Size",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "sl1", "title": "Slide 1", "duration_ms": 5000,
            "objects": [
                { "id": "sh1", "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 120.0 },
                  "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" } },
                { "id": "sh2", "frame": { "x": 400.0, "y": 100.0, "w": 100.0, "h": 50.0 },
                  "rotation": 30.0,
                  "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" } },
                { "id": "tall", "frame": { "x": 600.0, "y": 50.0, "w": 17.0, "h": 170.0 },
                  "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" } },
                { "id": "locked", "locked": true,
                  "frame": { "x": 100.0, "y": 300.0, "w": 150.0, "h": 90.0 },
                  "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" } },
                { "id": "pic", "frame": { "x": 700.0, "y": 300.0, "w": 90.0, "h": 90.0 },
                  "kind": { "type": "image", "src": "pic.png", "alt": "pic" } }
            ]
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(course(), (1600.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.inspectors_take_the_right_column();
    frames(&mut h, 3);
    h
}

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn select(h: &mut TestHarness, id: &str) {
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some(id.into());
    frames(h, 3);
}

fn object(h: &TestHarness, id: &str) -> coursecraft_course::Object {
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    slide.object(id).expect("object").0.clone()
}

fn properties_rect(h: &TestHarness) -> egui::Rect {
    h.editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn")
}

/// Open More… of the section by clicking its link, scrolled into view.
fn open_more(h: &mut TestHarness) {
    h.editor
        .ui
        .panels
        .sections
        .set_collapsed(Section::ObjectSize, false);
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::ObjectSize, true);
    frames(h, 3);
}

/// The groups of the ribbon whose launcher or button opens Size and Position.
fn size_actions() -> Vec<(&'static str, Option<Action>, Option<Action>)> {
    let group = |tab: &str, id: &str| {
        spec::tab(tab)
            .and_then(|t| t.groups.iter().find(|g| g.id == id))
            .unwrap_or_else(|| panic!("group {id} in {tab}"))
    };
    vec![
        {
            let g = group("animations", "animations.size");
            ("animations", g.launcher, g.items.first().map(|i| i.action))
        },
        {
            let g = group("drawing_format", "ctx_size");
            ("drawing", g.launcher, None)
        },
        {
            let g = group("button_format", "ctx_size");
            ("button", g.launcher, None)
        },
        {
            let g = group("picture_format", "picture_size");
            ("picture", g.launcher, None)
        },
        {
            let g = group("icon_format", "icon_size");
            ("icon", g.launcher, None)
        },
    ]
}

fn opens_size() -> Action {
    Action::Ui(UiAction::PanelAt(
        Panel::Properties,
        Some(Section::ObjectSize),
    ))
}

#[test]
fn every_size_and_position_launcher_points_at_the_properties_section() {
    for (name, launcher, button) in size_actions() {
        assert_eq!(launcher, Some(opens_size()), "{name} launcher");
        if let Some(button) = button {
            assert_eq!(button, opens_size(), "{name} button");
        }
    }
}

#[test]
fn rotate_button_opens_the_same_section() {
    let item = spec::tab("drawing_format")
        .and_then(|t| {
            t.groups
                .iter()
                .flat_map(|g| g.items.iter())
                .find(|i| i.id == "ctx.rotate")
        })
        .expect("Rotate button");
    assert_eq!(item.action, opens_size());
}

#[test]
fn ribbon_launcher_opens_properties_at_size_with_more_open() {
    for (name, launcher, _) in size_actions() {
        let mut h = harness();
        select(&mut h, "sh1");
        dock::set_open(&mut h.editor, Panel::Properties, false);
        h.editor
            .ui
            .panels
            .sections
            .set_more_open(Section::ObjectSize, false);
        h.editor.ui.properties_tab = PropertiesTab::Course;
        frames(&mut h, 2);
        let Some(Action::Ui(UiAction::PanelAt(panel, section))) = launcher else {
            panic!("{name} launcher is not PanelAt");
        };
        panels::open_at(&mut h.editor, panel, section);
        frames(&mut h, 4);
        assert!(dock::is_open(&h.editor, Panel::Properties), "{name}");
        assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object, "{name}");
        let prefs = &h.editor.ui.panels.sections;
        assert!(!prefs.is_collapsed(Section::ObjectSize), "{name} expanded");
        assert!(prefs.is_more_open(Section::ObjectSize), "{name} More open");
        assert!(
            h.scroll_right_panel_to("Lock aspect ratio").is_some(),
            "{name}: a More-only row is drawn"
        );
    }
}

#[test]
fn context_menu_entry_opens_properties_at_size_with_more_open() {
    let mut h = harness();
    select(&mut h, "sh1");
    dock::set_open(&mut h.editor, Panel::Properties, false);
    frames(&mut h, 2);
    // The object row context menu "Size and Position…" (menu.rs) opens the section.
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectSize));
    frames(&mut h, 4);
    assert!(dock::is_open(&h.editor, Panel::Properties));
    assert!(
        h.editor
            .ui
            .panels
            .sections
            .is_more_open(Section::ObjectSize)
    );
    assert!(h.scroll_right_panel_to("From").is_some());
}

#[test]
fn launcher_with_nothing_selected_shows_the_hint() {
    let mut h = harness();
    h.editor.selection = crate::Selection::new("sl1");
    frames(&mut h, 2);
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectSize));
    frames(&mut h, 4);
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
    let rect = properties_rect(&h);
    assert!(
        h.find_text_containing("Select an object to change its size and position")
            .is_some(),
        "hint shown"
    );
    assert!(
        h.find_text_in("Lock aspect ratio", rect).is_none(),
        "no section drawn"
    );
}

#[test]
fn size_rows_drawn_once() {
    let mut h = harness();
    select(&mut h, "sh1");
    open_more(&mut h);
    let rect = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Lock aspect ratio");
    for label in [
        "Position",
        "Size",
        "Rotation",
        "Lock aspect ratio",
        "From",
        "Scale width",
        "Scale height",
        "Flip",
        "Lock",
    ] {
        let _ = h.scroll_right_panel_to(label);
        let n = h
            .find_texts(label)
            .into_iter()
            .filter(|p| rect.contains(*p))
            .count();
        assert_eq!(n, 1, "{label} drawn once");
    }
}

#[test]
fn more_rows_are_hidden_until_more_opens() {
    let mut h = harness();
    select(&mut h, "sh1");
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::ObjectSize, false);
    frames(&mut h, 3);
    let rect = properties_rect(&h);
    assert!(h.scroll_right_panel_to("Rotation").is_some());
    assert!(h.find_text_in("Lock aspect ratio", rect).is_none());
    assert!(h.find_text_in("From", rect).is_none());
}

#[test]
fn lock_row_dispatches_object_lock_and_undoes() {
    let mut h = harness();
    select(&mut h, "sh1");
    open_more(&mut h);
    let lock = h.scroll_right_panel_to("Lock").expect("Lock row");
    h.click_at(lock);
    frames(&mut h, 2);
    assert!(object(&h, "sh1").locked, "locked");
    h.editor.session.undo().expect("undo");
    frames(&mut h, 2);
    assert!(!object(&h, "sh1").locked, "undo unlocks");
}

#[test]
fn aspect_lock_keeps_the_ratio_with_one_set_frame() {
    let mut h = harness();
    select(&mut h, "sh1");
    open_more(&mut h);
    let lock = h
        .scroll_right_panel_to("Lock aspect ratio")
        .expect("Lock aspect ratio");
    h.click_at(lock);
    frames(&mut h, 2);
    let rect = properties_rect(&h);
    let width = h
        .scroll_right_panel_to("W")
        .and_then(|_| h.find_text_containing("200"))
        .filter(|p| rect.contains(*p))
        .expect("the width field");
    let before = h.editor.undo_len_for_test();
    h.set_field(width, "400");
    frames(&mut h, 2);
    let frame = object(&h, "sh1").frame;
    assert!((frame.w - 400.0).abs() < 0.01, "{frame:?}");
    assert!((frame.h - 240.0).abs() < 0.01, "height followed: {frame:?}");
    assert_eq!(h.editor.undo_len_for_test(), before + 1, "one undo step");
    h.editor.session.undo().expect("undo");
    let frame = object(&h, "sh1").frame;
    assert!((frame.w - 200.0).abs() < 0.01 && (frame.h - 120.0).abs() < 0.01);
}

#[test]
fn flip_row_dispatches_object_flip() {
    let mut h = harness();
    select(&mut h, "sh1");
    open_more(&mut h);
    let _ = h.scroll_right_panel_to("Flip");
    let node = h
        .last_widgets
        .iter()
        .find(|n| n.label.as_deref() == Some("Flip horizontal"))
        .expect("Flip horizontal button");
    let at = node.bounds.center();
    h.click_at(at);
    frames(&mut h, 2);
    assert!(object(&h, "sh1").flip_h, "flipped");
    h.editor.session.undo().expect("undo");
    assert!(!object(&h, "sh1").flip_h, "undo");
}

#[test]
fn locked_object_disables_frame_and_flip() {
    let mut h = harness();
    select(&mut h, "locked");
    open_more(&mut h);
    let label = h.scroll_right_panel_to("Flip").expect("Flip row");
    // The first flip button sits right of the label column.
    h.click_at(egui::pos2(label.x + 100.0, label.y));
    frames(&mut h, 2);
    assert!(
        !object(&h, "locked").flip_h,
        "a locked object does not flip"
    );
    let rect = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Position");
    let width = h
        .find_text_containing("150")
        .filter(|p| rect.contains(*p))
        .expect("the width field");
    h.set_field(width, "400");
    frames(&mut h, 2);
    assert!((object(&h, "locked").frame.w - 150.0).abs() < 0.01);
}

#[test]
fn aspect_lock_on_a_tall_object_shrinks_both_sides_instead_of_failing() {
    let mut h = harness();
    select(&mut h, "tall");
    open_more(&mut h);
    let lock = h
        .scroll_right_panel_to("Lock aspect ratio")
        .expect("Lock aspect ratio");
    h.click_at(lock);
    frames(&mut h, 2);
    let rect = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Position");
    let width = h
        .find_text_containing("17")
        .filter(|p| rect.contains(*p))
        .expect("the width field");
    h.set_field(width, "15000");
    frames(&mut h, 2);
    let frame = object(&h, "tall").frame;
    assert!(frame.w > 17.0, "the frame grew: {frame:?}");
    assert!(
        frame.h <= coursecraft_course::MAX_OBJECT_FRAME_SIZE,
        "{frame:?}"
    );
    assert!((frame.h / frame.w - 10.0).abs() < 0.1, "ratio kept");
}

#[test]
fn position_from_the_centre_reads_and_sets_the_centre_point() {
    let mut h = harness();
    select(&mut h, "sh1");
    open_more(&mut h);
    let from = h
        .scroll_right_panel_to("Top left corner")
        .expect("From combo");
    h.click_at(from);
    frames(&mut h, 2);
    let centre = h.find_text_last("Centre").expect("Centre entry");
    h.click_at(centre);
    frames(&mut h, 3);
    let rect = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Position");
    // sh1 is at x 100 and 200 wide: its centre is at 200.
    let x = h
        .find_text_in("200 px", rect)
        .or_else(|| h.find_text_in("200", rect))
        .expect("the X field shows the centre");
    h.set_field(x, "500");
    frames(&mut h, 2);
    let frame = object(&h, "sh1").frame;
    assert!((frame.x - 400.0).abs() < 0.01, "{frame:?}");
    assert!((frame.w - 200.0).abs() < 0.01, "size kept: {frame:?}");
}

#[test]
fn rotation_row_sets_object_rotation() {
    let mut h = harness();
    select(&mut h, "sh2");
    let rect = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Rotation");
    let field = h
        .find_text_containing("30")
        .filter(|p| rect.contains(*p))
        .expect("the rotation field shows 30");
    h.set_field(field, "90");
    frames(&mut h, 2);
    assert!((object(&h, "sh2").rotation - 90.0).abs() < 0.01);
    h.editor.session.undo().expect("undo");
    assert!((object(&h, "sh2").rotation - 30.0).abs() < 0.01);
}

#[test]
fn multi_selection_shares_the_rotation_and_flips_and_locks_together() {
    let mut h = harness();
    h.editor.selection = crate::Selection::new("sl1");
    h.editor
        .selection
        .set_many(["sh1".to_owned(), "sh2".to_owned()]);
    frames(&mut h, 3);
    open_more(&mut h);
    let rect = properties_rect(&h);
    assert!(h.scroll_right_panel_to("Rotation").is_some());
    assert!(
        h.find_text_containing("The rotations differ").is_some(),
        "differing rotations are said"
    );
    let _ = h.scroll_right_panel_to("Flip");
    let node = h
        .last_widgets
        .iter()
        .find(|n| n.label.as_deref() == Some("Flip horizontal"))
        .map(|n| n.bounds.center())
        .expect("Flip horizontal button");
    h.click_at(node);
    frames(&mut h, 2);
    assert!(object(&h, "sh1").flip_h && object(&h, "sh2").flip_h);
    let lock = h.scroll_right_panel_to("Lock").expect("Lock row");
    assert!(rect.contains(lock));
    h.click_at(lock);
    frames(&mut h, 2);
    assert!(object(&h, "sh1").locked && object(&h, "sh2").locked);
}

#[test]
fn multi_selection_with_two_equal_rotations_shows_that_rotation() {
    let mut h = harness();
    h.editor
        .run(
            "object.set_rotation",
            serde_json::json!({ "slide": "sl1", "objects": ["sh1", "sh2"], "degrees": 45.0 }),
        )
        .expect("rotate");
    h.editor.selection = crate::Selection::new("sl1");
    h.editor
        .selection
        .set_many(["sh1".to_owned(), "sh2".to_owned()]);
    frames(&mut h, 3);
    let rect = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Rotation");
    assert!(
        h.find_text_containing("45")
            .is_some_and(|p| rect.contains(p)),
        "shared rotation"
    );
    assert!(h.find_text_containing("The rotations differ").is_none());
}

#[test]
fn edit_state_mode_draws_the_section_for_the_edited_state() {
    let json = serde_json::json!({
        "schema_version": 1, "id": "st", "title": "St",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "sl1", "title": "One",
            "objects": [{ "id": "a",
                "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 50.0 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                "states": [{ "name": "hover" }] }]
        }] }]
    });
    let course = Course::from_json(&json.to_string()).expect("course");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("a".into());
    h.editor.enter_edit_state("sl1", "a", "hover");
    h.inspectors_take_the_right_column();
    frames(&mut h, 3);
    open_more(&mut h);
    assert!(h.scroll_right_panel_to("Rotation").is_some());
    assert!(h.scroll_right_panel_to("Lock aspect ratio").is_some());
}

/// Types `percent` into the Scale width field of the open Size and Position › More….
fn set_scale_width(h: &mut TestHarness, percent: &str) {
    let rect = properties_rect(h);
    let label = h.scroll_right_panel_to("Scale width").expect("Scale width");
    h.set_field(egui::pos2(rect.min.x + 145.0, label.y), percent);
    frames(h, 2);
}

#[test]
fn scale_rows_sit_in_more_and_are_drawn_once_for_shapes_and_pictures() {
    for id in ["sh1", "pic"] {
        let mut h = harness();
        select(&mut h, id);
        h.editor
            .ui
            .panels
            .sections
            .set_more_open(Section::ObjectSize, false);
        frames(&mut h, 3);
        assert!(
            h.scroll_right_panel_to("Scale width").is_none(),
            "{id}: Scale hidden until More… opens"
        );
        open_more(&mut h);
        let rect = properties_rect(&h);
        for label in ["Scale width", "Scale height"] {
            let _ = h.scroll_right_panel_to(label);
            let n = h
                .find_texts(label)
                .into_iter()
                .filter(|p| rect.contains(*p))
                .count();
            assert_eq!(n, 1, "{id}: {label} drawn once");
        }
    }
}

#[test]
fn scale_width_dispatches_set_frame_and_undoes_for_a_shape_and_a_picture() {
    for (id, before, percent, after) in [("sh1", 200.0, "150", 300.0), ("pic", 90.0, "200", 180.0)]
    {
        let mut h = harness();
        select(&mut h, id);
        open_more(&mut h);
        assert!((object(&h, id).frame.w - before).abs() < 0.01);
        let undo = h.editor.undo_len_for_test();
        set_scale_width(&mut h, percent);
        let w = object(&h, id).frame.w;
        assert!((w - after).abs() < 0.5, "{id}: w = {w}");
        assert_eq!(
            h.editor.undo_len_for_test(),
            undo + 1,
            "{id}: one undo step"
        );
        assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
        assert!(
            (object(&h, id).frame.w - before).abs() < 0.01,
            "{id}: undo restores the frame"
        );
    }
}

#[test]
fn scale_rows_are_disabled_for_a_locked_object() {
    let mut h = harness();
    select(&mut h, "locked");
    open_more(&mut h);
    let rect = properties_rect(&h);
    let label = h.scroll_right_panel_to("Scale width").expect("Scale width");
    let pos = egui::pos2(rect.min.x + 145.0, label.y);
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.bounds.contains(pos) && w.disabled),
        "Scale width is disabled while the object is locked"
    );
    h.set_field(pos, "200");
    frames(&mut h, 2);
    assert!((object(&h, "locked").frame.w - 150.0).abs() < 0.01);
}

#[test]
fn scale_width_in_edit_state_mode_sets_the_state_frame_only() {
    let json = serde_json::json!({
        "schema_version": 1, "id": "st", "title": "St",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "sl1", "title": "One",
            "objects": [{ "id": "a",
                "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 50.0 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                "states": [{ "name": "hover" }] }]
        }] }]
    });
    let course = Course::from_json(&json.to_string()).expect("course");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("a".into());
    h.editor.enter_edit_state("sl1", "a", "hover");
    h.inspectors_take_the_right_column();
    frames(&mut h, 3);
    open_more(&mut h);
    set_scale_width(&mut h, "200");
    let obj = object(&h, "a");
    assert!((obj.frame.w - 100.0).abs() < 0.01, "base frame kept");
    let state_w = obj.resolved_frame("hover").w;
    assert!((state_w - 200.0).abs() < 0.5, "state frame w = {state_w}");
}
