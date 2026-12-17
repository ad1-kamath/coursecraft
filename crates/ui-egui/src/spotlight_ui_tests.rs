//! Insert › Spotlight and the spotlight on the canvas (docs/ui/ribbon.md › Insert,
//! docs/superpowers/specs/2026-12-03-spotlight-design.md › Editor).

use crate::test_harness::TestHarness;
use crate::{PlacementTool, canvas_fit_rect, canvas_rect};
use coursecraft_course::{Course, ObjectKind, ShapeKind};
use coursecraft_render::{Hit, SlideTransform, Visual};
use egui::{Modifiers, Pos2, pos2, vec2};

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

/// Two shapes, a group of two shapes, and (when `spot`) a spotlight linked to `sh1`.
fn harness(spot: bool) -> TestHarness {
    let extra = if spot {
        serde_json::json!([{
            "id": "sp1",
            "name": "Spotlight 1",
            "kind": { "type": "spotlight", "targets": ["sh1"], "padding": 10.0 },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
        }])
    } else {
        serde_json::json!([])
    };
    harness_with(extra, None)
}

/// The shapes of [`harness`] followed by `extra` objects, in a window of `size`.
fn harness_with(extra: serde_json::Value, size: Option<(f32, f32)>) -> TestHarness {
    let mut objects = serde_json::json!([
        {
            "id": "sh1",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
        },
        {
            "id": "sh2",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#445566" },
            "frame": { "x": 500, "y": 100, "w": 100, "h": 80 }
        },
        {
            "id": "ga",
            "group": "g1",
            "kind": { "type": "shape", "shape": "ellipse", "fill": "#778899" },
            "frame": { "x": 600, "y": 350, "w": 80, "h": 60 }
        },
        {
            "id": "gb",
            "group": "g1",
            "kind": { "type": "shape", "shape": "ellipse", "fill": "#778899" },
            "frame": { "x": 720, "y": 350, "w": 80, "h": 60 }
        }
    ]);
    if let (Some(list), Some(more)) = (objects.as_array_mut(), extra.as_array()) {
        list.extend(more.iter().cloned());
    }
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "spot",
        "title": "Spotlight",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [{
            "id": "sl1",
            "title": "Slide 1",
            "duration_ms": 5000,
            "objects": objects,
            "groups": [{ "id": "g1" }]
        }]}]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut h = match size {
        Some(size) => TestHarness::new_with_size(course, size),
        None => TestHarness::new(course),
    };
    h.editor.ui.snap_to_guides = false;
    h.editor.selection = crate::Selection::new("sl1");
    frames(&mut h, 2);
    h
}

fn transform(h: &TestHarness) -> SlideTransform {
    SlideTransform::fit(
        canvas_fit_rect(canvas_rect(h.central_panel_rect())),
        h.editor.session.course.slide_size,
    )
    .expect("transform")
}

fn screen(h: &TestHarness, x: f32, y: f32) -> Pos2 {
    transform(h).to_screen_pos(pos2(x, y))
}

fn spotlights(h: &TestHarness) -> Vec<coursecraft_course::Object> {
    h.editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .objects
        .iter()
        .filter(|o| matches!(o.kind, ObjectKind::Spotlight { .. }))
        .cloned()
        .collect()
}

fn targets_of(obj: &coursecraft_course::Object) -> Vec<String> {
    match &obj.kind {
        ObjectKind::Spotlight { targets, .. } => targets.clone(),
        _ => Vec::new(),
    }
}

#[test]
fn insert_with_selection_links_selected() {
    let mut h = harness(false);
    h.editor.selection.set_many(["sh1", "sh2"]);
    let mut requests = Vec::new();
    crate::toolbar::insert_spotlight(&mut h.editor, &mut requests);
    let spots = spotlights(&h);
    assert_eq!(spots.len(), 1, "one spotlight inserted");
    assert_eq!(targets_of(&spots[0]), vec!["sh1", "sh2"]);
    assert_eq!(
        h.editor.selection.object.as_deref(),
        Some(spots[0].id.as_str()),
        "the new spotlight is selected"
    );
    assert!(!h.editor.ui.show_shape_gallery_window);
}

#[test]
fn insert_with_group_selected_links_group_id() {
    let mut h = harness(false);
    h.editor.select_object_group("ga");
    assert_eq!(
        h.editor.selection.ids().len(),
        2,
        "the whole group is selected"
    );
    let mut requests = Vec::new();
    crate::toolbar::insert_spotlight(&mut h.editor, &mut requests);
    let spots = spotlights(&h);
    assert_eq!(spots.len(), 1);
    assert_eq!(targets_of(&spots[0]), vec!["g1"]);
}

#[test]
fn insert_without_selection_arms_gallery() {
    let mut h = harness(false);
    h.editor.selection.clear_objects();
    let mut requests = Vec::new();
    crate::toolbar::insert_spotlight(&mut h.editor, &mut requests);
    assert!(spotlights(&h).is_empty(), "nothing inserted yet");
    assert!(
        h.editor.ui.show_shape_gallery_window,
        "the shape gallery opens"
    );
    assert!(h.editor.ui.shape_gallery_spotlight, "in spotlight mode");
    frames(&mut h, 2);
    assert!(
        h.editor.ui.shape_gallery_draw_rects.is_empty(),
        "the draw tools are hidden"
    );
    let (kind, rect) = h
        .editor
        .ui
        .shape_gallery_rects
        .iter()
        .find(|(k, _)| *k == ShapeKind::Ellipse)
        .copied()
        .expect("ellipse tile");
    assert_eq!(kind, ShapeKind::Ellipse);
    h.click_at(rect.center());
    frames(&mut h, 1);
    assert_eq!(
        h.editor.ui.placement_tool,
        Some(PlacementTool::Spotlight(ShapeKind::Ellipse))
    );
    assert!(!h.editor.ui.show_shape_gallery_window);
    assert!(!h.editor.ui.shape_gallery_spotlight);
}

#[test]
fn placing_spotlight_shape_creates_standalone() {
    let mut h = harness(false);
    h.editor.selection.clear_objects();
    h.editor.ui.placement_tool = Some(PlacementTool::Spotlight(ShapeKind::Ellipse));
    frames(&mut h, 1);
    let before = h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .objects
        .len();
    let scale = transform(&h).scale();
    let start = screen(&h, 200.0, 400.0);
    h.drag_by(start, vec2(100.0 * scale, 80.0 * scale), 4, Modifiers::NONE);
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert_eq!(slide.objects.len(), before + 1, "one object added");
    let placed = slide.objects.last().expect("placed");
    let ObjectKind::Spotlight { targets, shape, .. } = &placed.kind else {
        panic!("expected a spotlight, got {:?}", placed.kind);
    };
    assert!(targets.is_empty(), "standalone");
    assert_eq!(*shape, Some(ShapeKind::Ellipse));
    assert!(
        (placed.frame.w - 100.0).abs() <= 1.0,
        "w {}",
        placed.frame.w
    );
    assert!((placed.frame.h - 80.0).abs() <= 1.0, "h {}", placed.frame.h);
    assert!(
        !slide.objects.iter().any(|o| matches!(
            o.kind,
            ObjectKind::Shape {
                shape: ShapeKind::Ellipse,
                ..
            }
        ) && o.group.is_none()),
        "no shape object added"
    );
    assert_eq!(h.editor.ui.placement_tool, None);
}

#[test]
fn canvas_keeps_veil_placeholder_for_spotlight() {
    let h = harness(true);
    let course = &h.editor.session.course;
    let slide = course.slide("sl1").expect("slide");
    let items = coursecraft_render::compose_authoring(course, slide, None);
    let veil = items
        .iter()
        .find(|i| matches!(i.visual, Visual::Spotlight { .. }))
        .expect("the authoring canvas keeps the veil's place in the drawing order");
    assert_eq!(veil.hit, Hit::None, "the veil is never hit");
    assert!(
        veil.opacity <= 0.0,
        "at rest the veil is not drawn: it shows only on the timeline"
    );
    let Visual::Spotlight { sample, .. } = &veil.visual else {
        panic!("the veil item draws a spotlight");
    };
    assert_eq!(sample.holes.len(), 1, "one hole for sh1");
    let hole = &sample.holes[0];
    // At rest: the resting frame grown by the padding, no movement.
    assert!((hole.frame.x - 90.0).abs() < 0.01, "{:?}", hole.frame);
    assert!((hole.frame.w - 220.0).abs() < 0.01, "{:?}", hole.frame);
    assert_eq!(hole.scale, (1.0, 1.0));
    assert_eq!(hole.offset, (0.0, 0.0));
    assert!(
        (sample.veil_alpha - 0.6).abs() < 1e-4,
        "{}",
        sample.veil_alpha
    );
    // The veil sits above its target.
    let at_veil = items
        .iter()
        .position(|i| matches!(i.visual, Visual::Spotlight { .. }));
    let at_target = items
        .iter()
        .position(|i| i.hit == Hit::Object("sh1".into()));
    assert!(at_target < at_veil);
}

#[test]
fn click_on_veil_selects_object_below() {
    let mut h = harness(true);
    h.editor.selection.clear_objects();
    frames(&mut h, 1);
    // sh2 is under the veil (outside every hole).
    h.click_at(screen(&h, 550.0, 140.0));
    frames(&mut h, 1);
    assert_eq!(h.editor.selection.object.as_deref(), Some("sh2"));
}

#[test]
fn click_on_hole_outline_selects_spotlight() {
    let mut h = harness(true);
    // A selected spotlight's outline keeps it: the hole is sh1's frame grown by 10, so its
    // left edge is at x = 90, outside sh1.
    h.editor.selection.set_many(["sp1"]);
    frames(&mut h, 1);
    // Away from the selection's resize handles (corners and edge midpoints).
    h.click_at(screen(&h, 90.0, 125.0));
    frames(&mut h, 1);
    assert_eq!(h.editor.selection.object.as_deref(), Some("sp1"));
    // Inside the hole the target itself is picked.
    h.click_at(screen(&h, 200.0, 160.0));
    frames(&mut h, 1);
    assert_eq!(h.editor.selection.object.as_deref(), Some("sh1"));
    // The outline of a spotlight that is not selected takes no click.
    h.editor.selection.clear_objects();
    frames(&mut h, 1);
    h.click_at(screen(&h, 90.0, 160.0));
    frames(&mut h, 1);
    assert_eq!(h.editor.selection.object, None);
}

#[test]
fn click_on_target_edge_at_low_zoom_selects_target() {
    // A narrow window: the slide fits at about half size, so the outline's hit band
    // reaches past the 10 px padding onto sh1's own border.
    let extra = serde_json::json!([{
        "id": "sp1",
        "kind": { "type": "spotlight", "targets": ["sh1"], "padding": 10.0 },
        "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
    }]);
    let mut h = harness_with(extra, Some((1100.0, 800.0)));
    let scale = transform(&h).scale();
    assert!(scale <= 0.6, "the slide fits small ({scale})");
    h.editor.selection.set_many(["sp1"]);
    frames(&mut h, 1);
    h.click_at(screen(&h, 101.0, 160.0));
    frames(&mut h, 1);
    assert_eq!(h.editor.selection.object.as_deref(), Some("sh1"));
}

#[test]
fn click_on_target_edge_with_zero_padding_selects_target() {
    let extra = serde_json::json!([{
        "id": "sp1",
        "kind": { "type": "spotlight", "targets": ["sh1"], "padding": 0.0 },
        "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
    }]);
    let mut h = harness_with(extra, None);
    h.editor.selection.set_many(["sp1"]);
    frames(&mut h, 1);
    h.click_at(screen(&h, 101.0, 160.0));
    frames(&mut h, 1);
    assert_eq!(h.editor.selection.object.as_deref(), Some("sh1"));
}

#[test]
fn object_above_spotlight_takes_click_on_outline() {
    let extra = serde_json::json!([
        {
            "id": "sp1",
            "kind": { "type": "spotlight", "targets": ["sh1"], "padding": 10.0 },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
        },
        {
            "id": "top",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#ABCDEF" },
            "frame": { "x": 70, "y": 140, "w": 40, "h": 40 }
        }
    ]);
    let mut h = harness_with(extra, None);
    h.editor.selection.set_many(["sp1"]);
    frames(&mut h, 1);
    h.click_at(screen(&h, 90.0, 160.0));
    frames(&mut h, 1);
    assert_eq!(h.editor.selection.object.as_deref(), Some("top"));
}

#[test]
fn locked_top_spotlight_lets_the_next_one_take_the_outline() {
    let extra = serde_json::json!([
        {
            "id": "sp1",
            "kind": { "type": "spotlight", "targets": ["sh1"], "padding": 10.0 },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
        },
        {
            "id": "sp_locked",
            "locked": true,
            "kind": { "type": "spotlight", "targets": ["sh1"], "padding": 10.0 },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
        }
    ]);
    let mut h = harness_with(extra, None);
    // Pressing the canvas drops a selected locked object, so only sp1 is selected; the
    // locked spotlight drawn above it must not stop the walk.
    h.editor.selection.set_many(["sp1"]);
    frames(&mut h, 1);
    // Away from the selection's resize handles (corners and edge midpoints).
    h.click_at(screen(&h, 90.0, 125.0));
    frames(&mut h, 1);
    assert_eq!(h.editor.selection.object.as_deref(), Some("sp1"));
}

#[test]
fn ribbon_spotlight_button_enabled() {
    let h = harness(false);
    let item = crate::ribbon::spec::all_items()
        .find(|i| i.id == "insert.spotlight")
        .expect("insert.spotlight in the ribbon spec");
    assert_eq!(
        item.action,
        crate::ribbon::spec::Action::Ui(crate::ribbon::spec::UiAction::Spotlight)
    );
    assert_eq!(item.label, "Spotlight");
    assert!(
        crate::ribbon::availability(&h.editor, item.action, None).is_ok(),
        "enabled on a slide"
    );
    // It sits right after Marker in Insert › Interactive Objects.
    let ids: Vec<&str> = crate::ribbon::spec::all_items().map(|i| i.id).collect();
    let marker = ids
        .iter()
        .position(|id| *id == "insert.marker")
        .expect("marker");
    assert_eq!(ids.get(marker + 1), Some(&"insert.spotlight"));
}

#[test]
fn timeline_icon_for_spotlight() {
    let kind = ObjectKind::Spotlight {
        targets: Vec::new(),
        hole: coursecraft_course::SpotlightHole::Match,
        shape: Some(ShapeKind::Ellipse),
        adjust: Vec::new(),
        veil: coursecraft_course::Color("#000000".into()),
        opacity: 0.6,
        padding: 8.0,
    };
    assert_ne!(
        crate::timeline_bars::kind_icon(&kind),
        coursecraft_render::Icon::Square,
        "a spotlight row has its own icon"
    );
}

/// Press at `at`, move by `by` (without releasing) and return the canvas drag that started.
fn drag_started(h: &mut TestHarness, at: Pos2, by: egui::Vec2) -> Option<crate::canvas::DragOp> {
    h.frame(vec![egui::Event::PointerMoved(at)]);
    h.frame(vec![egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    for i in 1..=3 {
        h.frame(vec![egui::Event::PointerMoved(at + by * (i as f32 / 3.0))]);
    }
    let op = h.editor.ui.canvas_drag.as_ref().map(|d| d.op.clone());
    h.frame(vec![egui::Event::PointerButton {
        pos: at + by,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    frames(h, 1);
    op
}

/// A spotlight `sp1` over g1 (600,350 to 800,410), linked or standalone.
fn group_spotlight(linked: bool) -> TestHarness {
    let kind = if linked {
        serde_json::json!({ "type": "spotlight", "targets": ["g1"], "padding": 10.0 })
    } else {
        serde_json::json!({ "type": "spotlight", "shape": "ellipse", "padding": 10.0 })
    };
    let extra = serde_json::json!([{
        "id": "sp1",
        "kind": kind,
        "frame": { "x": 600, "y": 350, "w": 200, "h": 60 }
    }]);
    let mut h = harness_with(extra, None);
    h.editor.selection.set_many(["sp1"]);
    frames(&mut h, 1);
    h
}

#[test]
fn linked_spotlight_has_no_resize_handles() {
    // The top-middle handle of sp1's frame sits between ga and gb, over nothing.
    let mut h = group_spotlight(true);
    let at = screen(&h, 700.0, 350.0);
    let op = drag_started(&mut h, at, vec2(0.0, -60.0));
    assert!(
        !matches!(op, Some(crate::canvas::DragOp::Resize { .. })),
        "{op:?}"
    );
    let mut h = group_spotlight(false);
    let at = screen(&h, 700.0, 350.0);
    let op = drag_started(&mut h, at, vec2(0.0, -60.0));
    assert!(
        matches!(op, Some(crate::canvas::DragOp::Resize { .. })),
        "a standalone spotlight keeps its handles: {op:?}"
    );
}

#[test]
fn linked_spotlight_outline_does_not_start_a_move() {
    let mut h = harness(true);
    h.editor.selection.set_many(["sp1"]);
    frames(&mut h, 1);
    let before = h.editor.session.course.clone();
    // On the hole outline (x = 90), away from the handles.
    let at = screen(&h, 90.0, 125.0);
    let op = drag_started(&mut h, at, vec2(80.0, 60.0));
    assert!(!matches!(op, Some(crate::canvas::DragOp::Move)), "{op:?}");
    assert_eq!(h.editor.session.course, before);
    assert_eq!(h.editor.selection.object.as_deref(), Some("sp1"));
}

/// The timeline preview draws the veil only inside the spotlight's timing.
#[test]
fn timeline_preview_shows_veil_only_inside_its_timing() {
    let h = harness_with(
        serde_json::json!([{
            "id": "sp1",
            "kind": { "type": "spotlight", "targets": ["sh1"], "padding": 10.0 },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 120 },
            "timing": { "start_ms": 2000 }
        }]),
        None,
    );
    let course = &h.editor.session.course;
    let slide = course.slide("sl1").expect("slide");
    let items = coursecraft_render::compose_authoring(course, slide, None);
    let veil_at = |ms| {
        crate::canvas::timeline_animated_items(&items, slide, &[], course.slide_size, ms)
            .into_iter()
            .find(|i| matches!(i.visual, Visual::Spotlight { .. }))
    };
    assert!(
        veil_at(1000).is_none(),
        "no veil before the spotlight starts"
    );
    let veil = veil_at(3000).expect("veil once the spotlight has started");
    assert!((veil.opacity - 1.0).abs() < 1e-6, "{}", veil.opacity);
    let Visual::Spotlight { sample, .. } = &veil.visual else {
        return;
    };
    assert_eq!(sample.holes.len(), 1);
}

/// Animations › Entrance with a spotlight selected: None and the spotlight's own effects can
/// be picked; every other effect is drawn disabled with its reason.
#[test]
fn animations_gallery_allows_only_spotlight_effects() {
    use crate::ribbon::gallery::{apply, tiles};
    use crate::ribbon::spec::Gallery;
    let mut h = harness(true);
    h.editor.selection.set_many(["sp1"]);
    let list = tiles(&h.editor, Gallery::Entrance);
    let enabled: Vec<&str> = list
        .iter()
        .filter(|t| t.disabled.is_none())
        .map(|t| t.spotlight.map_or(t.label, |(id, _)| id))
        .collect();
    assert_eq!(enabled, ["None", "appear", "fade", "grow", "shrink"]);
    assert!(
        list.iter().any(|t| t.disabled.is_some()),
        "the other effects stay listed, disabled"
    );
    // A disabled tile changes nothing; a spotlight tile sets the spotlight's entrance.
    let disabled = list
        .iter()
        .position(|t| t.disabled.is_some())
        .expect("a disabled tile");
    apply(&mut h.editor, Gallery::Entrance, disabled);
    let entrance = |h: &TestHarness| {
        spotlights(h)
            .first()
            .and_then(|s| s.entrance.as_ref().map(|a| a.effect.id.clone()))
    };
    assert_eq!(entrance(&h), None);
    let shrink = list
        .iter()
        .position(|t| t.spotlight.is_some_and(|(id, _)| id == "shrink"))
        .expect("shrink tile");
    apply(&mut h.editor, Gallery::Entrance, shrink);
    assert_eq!(entrance(&h).as_deref(), Some("shrink"));
    // Emphasis is not for a spotlight.
    assert!(crate::ribbon::gallery::available(&h.editor, Gallery::Emphasis).is_err());
}

/// A spotlight selected with another object: its own effects are disabled too (they would
/// not apply to the other object).
#[test]
fn animations_gallery_mixed_selection_disables_spotlight_effects() {
    use crate::ribbon::gallery::tiles;
    use crate::ribbon::spec::Gallery;
    let mut h = harness(true);
    h.editor.selection.set_many(["sp1", "sh2"]);
    let list = tiles(&h.editor, Gallery::Exit);
    assert!(
        list.iter()
            .filter(|t| t.spotlight.is_some())
            .all(|t| t.disabled.is_some())
    );
    assert!(
        list.first().is_some_and(|t| t.disabled.is_none()),
        "None stays"
    );
}

/// ▶ Preview (and a pick) plays the spotlight's own effect: Grow opens the hole from
/// nothing, Close shrinks it to nothing and fades the veil.
#[test]
fn preview_plays_spotlight_grow_and_close() {
    let h = harness_with(
        serde_json::json!([{
            "id": "sp1",
            "kind": { "type": "spotlight", "targets": ["sh1"], "padding": 0.0 },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
        }]),
        None,
    );
    let course = &h.editor.session.course;
    let slide = course.slide("sl1").expect("slide");
    let items = coursecraft_render::compose_authoring(course, slide, None);
    let ids = vec!["sp1".to_owned()];
    let veil_at = |slot, effect: &str, ms: f64| {
        let mut pv = crate::anim_preview::PreviewState::default();
        pv.play(
            "sl1",
            ids.clone(),
            slot,
            coursecraft_course::Animation {
                effect: coursecraft_course::AnimEffect::new(effect),
                duration_ms: 1000,
                easing: coursecraft_course::Easing::Linear,
                sequence: Default::default(),
                paragraph_starts_ms: None,
            },
        );
        let _ = pv.items(course, ("sl1", &ids), &items, 0.0, 1);
        pv.items(course, ("sl1", &ids), &items, ms / 1000.0, 1)
            .and_then(|out| {
                out.into_iter()
                    .find(|i| matches!(i.visual, Visual::Spotlight { .. }))
            })
    };
    // 150 ms lead, then half way through the effect.
    let grow = veil_at(crate::anim_preview::Slot::Entrance, "grow", 650.0).expect("veil");
    assert!(grow.opacity > 0.99, "the previewed veil is drawn");
    let Visual::Spotlight { sample, .. } = &grow.visual else {
        return;
    };
    assert!(
        (sample.holes[0].scale.0 - 0.5).abs() < 0.01,
        "{:?}",
        sample.holes[0].scale
    );
    let close = veil_at(crate::anim_preview::Slot::Exit, "shrink", 550.0).expect("veil");
    let Visual::Spotlight { sample, .. } = &close.visual else {
        return;
    };
    assert!(
        (sample.holes[0].scale.0 - 0.5).abs() < 0.01,
        "{:?}",
        sample.holes[0].scale
    );
}
