//! M96 T1 UI tests: Regroup (`object.regroup`) in the command adapter, canvas context menu, and ribbon.

use crate::canvas::object_screen_rect;
use crate::menu::{adapter, adapter_reason};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Key, Modifiers};

fn course_with_shapes() -> Course {
    let mut session = coursecraft_engine::Session::blank("Regroup UI");
    session
        .execute(
            "object.add",
            &serde_json::json!({
                "slide": "slide1",
                "id": "shp_a",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                "frame": { "x": 100, "y": 100, "w": 120, "h": 80 }
            }),
        )
        .expect("shp_a");
    session
        .execute(
            "object.add",
            &serde_json::json!({
                "slide": "slide1",
                "id": "shp_b",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#669933" },
                "frame": { "x": 260, "y": 100, "w": 120, "h": 80 }
            }),
        )
        .expect("shp_b");
    session
        .execute(
            "object.add",
            &serde_json::json!({
                "slide": "slide1",
                "id": "shp_c",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#993366" },
                "frame": { "x": 420, "y": 100, "w": 120, "h": 80 }
            }),
        )
        .expect("shp_c");
    session.course
}

#[test]
fn m96_t1_regroup_adapter_enabled_only_on_former_members() {
    let mut h = TestHarness::new(course_with_shapes());
    h.editor.selection.set_many(["shp_a"]);
    h.idle_frame();

    assert!(
        adapter(&h.editor, "object.regroup").is_none(),
        "fresh ungrouped object must not enable Regroup"
    );
    assert!(
        !adapter_reason(&h.editor, "object.regroup").is_empty(),
        "disabled Regroup must have a non-empty reason"
    );

    // Group shp_a and shp_b: while grouped, Regroup stays disabled.
    h.editor
        .run(
            "object.group",
            serde_json::json!({ "slide": "slide1", "objects": ["shp_a", "shp_b"] }),
        )
        .expect("group");
    h.editor.selection.set_many(["shp_a"]);
    assert!(
        adapter(&h.editor, "object.regroup").is_none(),
        "currently grouped object must not enable Regroup"
    );

    // Ungroup: now selecting a single former member enables Regroup.
    h.editor
        .run(
            "object.ungroup",
            serde_json::json!({ "slide": "slide1", "objects": ["shp_a"] }),
        )
        .expect("ungroup");
    h.editor.selection.set_many(["shp_a"]);
    let params = adapter(&h.editor, "object.regroup").expect("former member enables Regroup");

    // Selecting an unrelated object alongside a former member disables Regroup.
    h.editor.selection.set_many(["shp_a", "shp_c"]);
    assert!(
        adapter(&h.editor, "object.regroup").is_none(),
        "mixed selection with non-former object must disable Regroup"
    );

    // Run Regroup with the single former member selected -> regroups both in one undo step.
    h.editor.selection.set_many(["shp_a"]);
    h.editor
        .run("object.regroup", params)
        .expect("regroup executes");

    let slide = h.editor.session.course.slide("slide1").expect("slide1");
    let ga = slide.object("shp_a").expect("shp_a").0.group.as_deref();
    let gb = slide.object("shp_b").expect("shp_b").0.group.as_deref();
    assert!(ga.is_some() && ga == gb, "surviving members regrouped");
    assert!(
        adapter(&h.editor, "object.regroup").is_none(),
        "Regroup is disabled again once regrouped"
    );

    // Undo restores the ungrouped state in one step.
    h.editor
        .run("edit.undo", serde_json::json!({}))
        .expect("undo");
    let slide = h.editor.session.course.slide("slide1").expect("slide1");
    assert!(slide.object("shp_a").expect("shp_a").0.group.is_none());
    assert!(slide.object("shp_b").expect("shp_b").0.group.is_none());
}

#[test]
fn m96_t1_regroup_context_menu_and_ribbon_reachability() {
    let mut h = TestHarness::new_with_size(course_with_shapes(), (1280.0, 720.0));
    h.editor.ui.ribbon.visible = true;

    // Group then ungroup shp_a and shp_b.
    h.editor
        .run(
            "object.group",
            serde_json::json!({ "slide": "slide1", "objects": ["shp_a", "shp_b"] }),
        )
        .expect("group");
    h.editor
        .run(
            "object.ungroup",
            serde_json::json!({ "slide": "slide1", "objects": ["shp_a"] }),
        )
        .expect("ungroup");

    // 1. On a non-former object (shp_c), ribbon ctx.regroup is present and disabled with tooltip.
    h.editor.selection.set_many(["shp_c"]);
    h.editor.ui.ribbon.tab = "drawing_format";
    h.idle_frame();
    let ribbon_rect = h.editor.ui.ribbon.rect;
    let regroup_disabled = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Regroup") && ribbon_rect.intersects(w.bounds))
        .expect("ctx.regroup must render in Drawing Tools › Format at 1280x720")
        .clone();
    assert!(
        regroup_disabled.disabled,
        "ctx.regroup must be disabled for non-former object"
    );
    assert!(
        ribbon_rect.contains_rect(regroup_disabled.bounds),
        "ctx.regroup must fit inside ribbon at 1280x720: {:?} vs {:?}",
        regroup_disabled.bounds,
        ribbon_rect
    );
    assert!(
        !adapter_reason(&h.editor, "object.regroup").is_empty(),
        "disabled ctx.regroup has a tooltip reason"
    );

    // 2. On a former member (shp_a), ribbon ctx.regroup is enabled.
    h.editor.selection.set_many(["shp_a"]);
    h.editor.ui.ribbon.tab = "drawing_format";
    h.idle_frame();
    let regroup_enabled = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Regroup") && ribbon_rect.intersects(w.bounds))
        .expect("ctx.regroup must render for former member");
    assert!(
        !regroup_enabled.disabled,
        "ctx.regroup must be enabled when a former member is selected"
    );

    // 3. Open canvas context menu on shp_a -> "Regroup" is clickable and regroups.
    let mut menu_h = TestHarness::new(course_with_shapes());
    menu_h
        .editor
        .run(
            "object.group",
            serde_json::json!({ "slide": "slide1", "objects": ["shp_a", "shp_b"] }),
        )
        .expect("group");
    menu_h
        .editor
        .run(
            "object.ungroup",
            serde_json::json!({ "slide": "slide1", "objects": ["shp_a"] }),
        )
        .expect("ungroup");
    menu_h.editor.selection.set_many(["shp_a"]);
    menu_h.idle_frame();

    let shp_a_rect = object_screen_rect(
        &menu_h.editor.session.course,
        "slide1",
        "shp_a",
        menu_h.central_panel_rect(),
    )
    .expect("shp_a screen rect");
    menu_h.right_click_at(shp_a_rect.center());
    menu_h.idle_frame();
    let group = menu_h.find_text_last("Group").expect("Group submenu");
    menu_h.click_at(group);
    menu_h.idle_frame();
    let regroup_pos = menu_h
        .find_text_last("Regroup")
        .expect("Regroup item in canvas context menu");
    menu_h.click_at(regroup_pos);
    menu_h.idle_frame();
    menu_h.press(Key::Escape, Modifiers::NONE);
    menu_h.idle_frame();

    let slide = menu_h
        .editor
        .session
        .course
        .slide("slide1")
        .expect("slide1");
    let ga = slide.object("shp_a").expect("shp_a").0.group.as_deref();
    let gb = slide.object("shp_b").expect("shp_b").0.group.as_deref();
    assert!(
        ga.is_some() && ga == gb,
        "clicking Regroup in canvas context menu must regroup shp_a and shp_b"
    );
}
