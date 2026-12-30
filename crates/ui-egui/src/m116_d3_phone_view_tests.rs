//! Step d3: the Phone view panel beside the slide.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::dock::{self, Panel};
use crate::panels;
use crate::ribbon::spec::{Action, UiAction};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, PhoneLayout};
use coursecraft_render::{DrawItem, Hit, ItemOwner, SlideTransform, Visual};
use egui::{Event, Modifiers, MouseWheelUnit, Pos2, Rect, vec2};
use serde_json::{Value, json};

fn text(id: &str, words: &str, x: f32, y: f32, w: f32, h: f32) -> Value {
    json!({
        "id": id, "name": id,
        "kind": { "type": "text", "text": words, "style": { "size": 22.0 } },
        "frame": { "x": x, "y": y, "w": w, "h": h }
    })
}

fn course_with(player: Value, slide_extra: Value, objects: Value) -> Course {
    let mut slide = json!({
        "id": "s1",
        "title": "Slide 1",
        "duration_ms": 5000,
        "objects": objects
    });
    if let (Some(target), Some(extra)) = (slide.as_object_mut(), slide_extra.as_object()) {
        for (key, value) in extra {
            target.insert(key.clone(), value.clone());
        }
    }
    serde_json::from_value(json!({
        "schema_version": 1,
        "id": "phone-view-test",
        "title": "Phone view test",
        "slide_size": { "w": 1280, "h": 720 },
        "player": player,
        "scenes": [{ "id": "scene1", "title": "Scene 1", "slides": [slide] }]
    }))
    .expect("valid course")
}

fn phone_course(objects: Value) -> Course {
    course_with(json!({ "phone_layout": "column" }), json!({}), objects)
}

fn harness(course: Course) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, (1500.0, 1000.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("s1");
    frames(&mut h, 3);
    h
}

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn open_phone(h: &mut TestHarness) {
    panels::open_at(&mut h.editor, Panel::Phone, None);
    frames(h, 3);
}

fn phone_rect(h: &TestHarness) -> Rect {
    h.editor
        .ui
        .dock
        .rect(Panel::Phone)
        .expect("Phone view panel drawn")
}

fn item_screen_center(h: &TestHarness, item: &DrawItem) -> Pos2 {
    let state = &h.editor.ui.phone_view;
    let frame = state.frame().expect("phone frame");
    let picture = state.picture_rect.expect("phone picture");
    let transform = SlideTransform::fit(picture, frame.size).expect("phone transform");
    transform.to_screen_pos(item.rect.center())
}

fn click_item(h: &mut TestHarness, find: impl Fn(&DrawItem) -> bool) {
    let pos = {
        let frame = h.editor.ui.phone_view.frame().expect("phone frame").clone();
        let item = frame.items.iter().find(|item| find(item)).expect("item");
        item_screen_center(h, item)
    };
    h.click_at(pos);
    frames(h, 2);
}

fn click_phone_text(h: &mut TestHarness, label: &str) {
    frames(h, 1);
    let rect = phone_rect(h);
    let pos = h
        .find_text_in(label, rect)
        .unwrap_or_else(|| panic!("{label:?} in the Phone view panel"));
    h.click_at(pos);
    frames(h, 2);
}

/// Scroll the Phone view panel itself (over its heading, not the phone picture).
fn scroll_phone_panel(h: &mut TestHarness, dy: f32) {
    let rect = phone_rect(h);
    h.scroll_over(egui::pos2(rect.center().x, rect.top() + 24.0), dy);
}

#[test]
fn phone_view_starts_closed_and_opens_from_view_panels() {
    let mut h = harness(phone_course(json!([text(
        "a", "First", 80.0, 80.0, 400.0, 50.0
    )])));
    assert!(!dock::is_open(&h.editor, Panel::Phone));
    assert!(!panels::is_shown(&h.editor, Panel::Phone));
    assert!(matches!(
        panels::family(Panel::Phone),
        panels::Family::Workspace
    ));
    let _ = h.idle_frame();
    let mut requests = Vec::new();
    crate::ribbon::dispatch_action(
        &mut h.editor,
        Action::Ui(UiAction::Panel(Panel::Phone)),
        &h.ctx,
        &mut requests,
    );
    frames(&mut h, 3);
    assert!(panels::is_shown(&h.editor, Panel::Phone));
    assert!(phone_rect(&h).width() > 100.0);

    // A layout saved before the panel existed loads without it.
    let saved = serde_json::to_value(&h.editor.ui.dock.workspace).expect("serializes");
    let loaded = dock::load_workspace(Some(&saved));
    assert!(loaded.layout.contains(&Panel::Phone));
    // An older build drops the name it does not know, as it does Comments.
    let text = saved.to_string().replace("\"phone\"", "\"future_panel\"");
    let unknown: serde_json::Value = serde_json::from_str(&text).expect("json");
    let loaded = dock::load_workspace(Some(&unknown));
    assert_eq!(loaded.validate(), Ok(()));
    assert!(!loaded.layout.contains(&Panel::Phone));
    assert!(loaded.layout.contains(&Panel::Properties));
}

#[test]
fn phone_view_shows_the_learner_column_inside_the_phone_frame() {
    let mut h = harness(phone_course(json!([
        text(
            "left",
            "A long sentence on the left side of the slide",
            40.0,
            100.0,
            560.0,
            60.0
        ),
        text(
            "right",
            "Another long sentence on the right side",
            680.0,
            100.0,
            560.0,
            60.0
        )
    ])));
    open_phone(&mut h);
    let (frame, picture) = {
        let state = &h.editor.ui.phone_view;
        (
            state.frame().expect("frame").clone(),
            state.picture_rect.expect("picture"),
        )
    };
    assert!(frame.column);
    assert!(frame.stage.is_some());
    let ratio = picture.width() / picture.height();
    let phone_ratio = 390.0 / 844.0;
    assert!(
        (ratio - phone_ratio).abs() < 0.02,
        "phone proportions: {ratio} vs {phone_ratio}"
    );
    let item = |id: &str| {
        frame
            .items
            .iter()
            .find(|item| item.owner == ItemOwner::Object(id.to_owned()) && item.opacity > 0.0)
            .unwrap_or_else(|| panic!("{id} drawn"))
    };
    let left = item("left").rect;
    let right = item("right").rect;
    assert!(
        right.top() >= left.bottom() - 1.0,
        "the column stacks them: left {left:?}, right {right:?}"
    );
}

#[test]
fn phone_view_click_selects_objects_layers_and_question_items() {
    let layer_course = course_with(
        json!({ "phone_layout": "column" }),
        json!({
            "layers": [{
                "id": "layer1",
                "name": "Layer 1",
                "objects": [text("on-layer", "Layer text", 80.0, 260.0, 400.0, 50.0)]
            }]
        }),
        json!([text("base", "Base text", 80.0, 80.0, 400.0, 50.0)]),
    );
    let mut h = harness(layer_course);
    h.editor.selection.layer = Some("layer1".to_owned());
    open_phone(&mut h);
    // Base object while a layer is open: selected on its own layer.
    click_item(&mut h, |item| {
        item.owner == ItemOwner::Object("base".to_owned()) && item.opacity > 0.0
    });
    assert_eq!(h.editor.selection.object.as_deref(), Some("base"));
    assert_eq!(h.editor.selection.layer, None);
    // Reopen the layer and click its object.
    h.editor.selection.layer = Some("layer1".to_owned());
    frames(&mut h, 2);
    click_item(&mut h, |item| {
        item.owner == ItemOwner::Object("on-layer".to_owned()) && item.opacity > 0.0
    });
    assert_eq!(h.editor.selection.object.as_deref(), Some("on-layer"));
    assert_eq!(h.editor.selection.layer.as_deref(), Some("layer1"));

    let question_course = course_with(
        json!({ "phone_layout": "column" }),
        json!({
            "question": {
                "kind": "multiple_choice",
                "prompt": "Pick one",
                "choices": [
                    { "id": "c1", "text": "First answer", "correct": true },
                    { "id": "c2", "text": "Second answer", "correct": false }
                ]
            }
        }),
        json!([]),
    );
    let mut h = harness(question_course);
    open_phone(&mut h);
    click_item(&mut h, |item| matches!(item.visual, Visual::Prompt { .. }));
    assert_eq!(
        h.editor.ui.question.selected_item.as_deref(),
        Some("qi:prompt")
    );
    assert_eq!(h.editor.selection.object, None);
    click_item(&mut h, |item| {
        matches!(item.visual, Visual::ChoiceRow { .. })
            && matches!(&item.hit, Hit::Choice(id) if id == "c1")
    });
    assert_eq!(
        h.editor.ui.question.selected_item.as_deref(),
        Some("qi:choice:c1")
    );
    assert_eq!(h.editor.selection.object, None);
}

#[test]
fn phone_view_hide_show_and_move_controls_change_the_course_in_one_undo_step() {
    let mut h = harness(phone_course(json!([
        text("a", "Alpha", 80.0, 40.0, 400.0, 50.0),
        text("b", "Beta", 80.0, 140.0, 400.0, 50.0),
        text("c", "Gamma", 80.0, 240.0, 400.0, 50.0)
    ])));
    open_phone(&mut h);
    h.editor.selection.object = Some("b".to_owned());
    frames(&mut h, 2);
    click_phone_text(&mut h, "Hide on phones");
    let hidden = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|slide| slide.object("b"))
        .and_then(|(object, _)| object.phone)
        .is_some_and(|phone| phone.hide);
    assert!(hidden, "b is hidden on phones");
    scroll_phone_panel(&mut h, -500.0);
    assert!(
        h.find_text_in("Show", phone_rect(&h)).is_some(),
        "hidden object listed with Show"
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    let hidden = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|slide| slide.object("b"))
        .and_then(|(object, _)| object.phone)
        .is_some_and(|phone| phone.hide);
    assert!(!hidden, "one undo shows it again");
    frames(&mut h, 2);
    scroll_phone_panel(&mut h, 500.0);
    click_phone_text(&mut h, "Hide on phones");
    frames(&mut h, 2);
    scroll_phone_panel(&mut h, -500.0);
    click_phone_text(&mut h, "Show");
    let hidden = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|slide| slide.object("b"))
        .and_then(|(object, _)| object.phone)
        .is_some_and(|phone| phone.hide);
    assert!(!hidden, "Show brings it back");

    h.editor.selection.object = Some("b".to_owned());
    frames(&mut h, 2);
    scroll_phone_panel(&mut h, 500.0);
    click_phone_text(&mut h, "Move up");
    let order = |h: &TestHarness, id: &str| {
        h.editor
            .session
            .course
            .slide("s1")
            .and_then(|slide| slide.object(id))
            .and_then(|(object, _)| object.phone)
            .and_then(|phone| phone.order)
    };
    assert_eq!(order(&h, "a"), None);
    assert_eq!(order(&h, "b"), Some(1));
    assert_eq!(order(&h, "c"), None);
    let plan = coursecraft_course::phone_plan_at_rest(
        &h.editor.session.course,
        h.editor.session.course.slide("s1").unwrap(),
        &[],
    );
    let ids: Vec<Vec<String>> = plan.blocks.into_iter().map(|b| b.objects).collect();
    assert_eq!(ids, [vec!["b"], vec!["a"], vec!["c"]]);
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(order(&h, "b"), None);
    frames(&mut h, 2);
    scroll_phone_panel(&mut h, 500.0);
    click_phone_text(&mut h, "Move down");
    assert_eq!(order(&h, "b"), Some(3));
    assert_eq!(order(&h, "a"), None);
    assert_eq!(order(&h, "c"), None);
}

#[test]
fn phone_view_off_and_fallback_show_the_whole_slide_and_say_why() {
    let mut h = harness(course_with(
        json!({}),
        json!({}),
        json!([text("a", "Alpha", 80.0, 40.0, 400.0, 50.0)]),
    ));
    open_phone(&mut h);
    assert!(!h.editor.ui.phone_view.frame().expect("frame").column);
    assert!(
        h.find_text_containing("Phone layout is off, so this slide shows whole on a phone.")
            .is_some()
    );
    click_phone_text(&mut h, "Turn on Phone layout");
    assert_eq!(
        h.editor.session.course.player.phone_layout,
        PhoneLayout::Column
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(
        h.editor.session.course.player.phone_layout,
        PhoneLayout::Scale
    );

    // A slide's own Whole slide override while the course asks for a column.
    let mut slide_off = course_with(
        json!({ "phone_layout": "column" }),
        json!({ "player": { "phone_layout": "scale" } }),
        json!([text("a", "Alpha", 80.0, 40.0, 400.0, 50.0)]),
    );
    slide_off.player.phone_layout = PhoneLayout::Column;
    let mut h = harness(slide_off);
    open_phone(&mut h);
    assert!(!h.editor.ui.phone_view.frame().expect("frame").column);
    click_phone_text(&mut h, "Turn on Phone layout");
    assert!(coursecraft_course::phone_column_wanted(
        &h.editor.session.course,
        h.editor.session.course.slide("s1").unwrap()
    ));
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert!(!coursecraft_course::phone_column_wanted(
        &h.editor.session.course,
        h.editor.session.course.slide("s1").unwrap()
    ));

    // The slide falls back to whole because everything is one wide block.
    let mut h = harness(phone_course(json!([{
        "id": "wide",
        "name": "Wide",
        "kind": { "type": "shape", "shape": "ellipse", "fill": "#336699" },
        "frame": { "x": 40.0, "y": 60.0, "w": 1180.0, "h": 500.0 }
    }])));
    open_phone(&mut h);
    assert!(!h.editor.ui.phone_view.frame().expect("frame").column);
    assert!(
        h.find_text_containing("everything on it overlaps or belongs together")
            .is_some()
    );
    assert!(
        h.find_text_in("Turn on Phone layout", phone_rect(&h))
            .is_none()
    );
}

#[test]
fn phone_view_says_it_has_nothing_to_show_in_master_view() {
    let mut h = harness(phone_course(json!([text(
        "a", "Alpha", 80.0, 40.0, 400.0, 50.0
    )])));
    h.editor.ui.master_view = true;
    panels::open_at(&mut h.editor, Panel::Phone, None);
    frames(&mut h, 3);
    assert!(h.find_text_containing("not slide masters").is_some());
    assert_eq!(h.editor.ui.phone_view.computed, 0);
}

#[test]
fn phone_view_draws_only_while_visible_and_throttles_fast_edits() {
    let mut h = harness(phone_course(json!([text(
        "a", "Alpha", 80.0, 40.0, 400.0, 50.0
    )])));
    open_phone(&mut h);
    let initial = h.editor.ui.phone_view.computed;
    assert!(initial >= 1);
    frames(&mut h, 5);
    assert_eq!(
        h.editor.ui.phone_view.computed, initial,
        "idle frames do not recompute"
    );

    // One edit after rest updates at once.
    h.editor
        .run(
            "object.update",
            serde_json::json!({ "slide": "s1", "object": "a", "name": "Renamed" }),
        )
        .expect("rename");
    frames(&mut h, 1);
    let after_edit = h.editor.ui.phone_view.computed;
    assert_eq!(after_edit, initial + 1);

    // Rapid edits while the revision keeps changing are held to about ten a second.
    for n in 0..5 {
        h.editor
            .run(
                "object.update",
                serde_json::json!({ "slide": "s1", "object": "a", "name": format!("Name {n}") }),
            )
            .expect("rename");
        frames(&mut h, 1);
    }
    assert!(
        h.editor.ui.phone_view.computed <= after_edit + 1,
        "fast edits throttled: {} after {after_edit}",
        h.editor.ui.phone_view.computed
    );
    h.advance_time(0.2);
    frames(&mut h, 1);
    assert_eq!(h.editor.ui.phone_view.computed, after_edit + 1);

    // Behind another tab and closed: nothing is computed.
    let behind = h.editor.ui.phone_view.computed;
    let _ = h.idle_frame();
    dock::apply(
        &mut h.editor,
        vec![craft_ui::docking::Action::Activate {
            panel: Panel::Properties,
        }],
    );
    frames(&mut h, 2);
    h.editor
        .run(
            "object.update",
            serde_json::json!({ "slide": "s1", "object": "a", "name": "Behind" }),
        )
        .expect("rename");
    frames(&mut h, 2);
    assert_eq!(h.editor.ui.phone_view.computed, behind);
    panels::close(&mut h.editor, Panel::Phone);
    frames(&mut h, 2);
    h.editor
        .run(
            "object.update",
            serde_json::json!({ "slide": "s1", "object": "a", "name": "Closed" }),
        )
        .expect("rename");
    frames(&mut h, 2);
    assert_eq!(h.editor.ui.phone_view.computed, behind);
    open_phone(&mut h);
    assert_eq!(h.editor.ui.phone_view.computed, behind + 1);
}

#[test]
fn phone_view_scrolls_the_column_with_the_wheel() {
    let mut objects = Vec::new();
    for n in 0..8 {
        let words = format!("Paragraph {n} with enough words to wrap on a narrow phone column. ")
            .repeat(10);
        objects.push(text(
            &format!("p{n}"),
            &words,
            80.0,
            20.0 + n as f32 * 85.0,
            1000.0,
            60.0,
        ));
    }
    let mut h = harness(phone_course(Value::Array(objects)));
    open_phone(&mut h);
    let (picture, before) = {
        let state = &h.editor.ui.phone_view;
        let frame = state.frame().expect("frame");
        let item = frame
            .items
            .iter()
            .find(|item| item.owner == ItemOwner::Object("p0".to_owned()))
            .expect("p0");
        (state.picture_rect.expect("picture"), item.rect.top())
    };
    let centre = picture.center();
    h.frame(vec![Event::PointerMoved(centre)]);
    h.idle_frame();
    h.frame(vec![Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, -4.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();
    h.idle_frame();
    let frame = h.editor.ui.phone_view.frame().expect("frame");
    assert!(
        frame.scroll.column > 0.0,
        "the wheel scrolled the column: {:?}",
        frame.scroll
    );
    let after = frame
        .items
        .iter()
        .find(|item| item.owner == ItemOwner::Object("p0".to_owned()))
        .expect("p0")
        .rect
        .top();
    assert!(
        after < before - 1.0,
        "the column moved up: before {before}, after {after}"
    );
}

#[test]
fn phone_view_measure_200_objects_in_a_300_slide_course() {
    let mut objects = Vec::new();
    for n in 0..200 {
        let column = n % 4;
        let row = n / 4;
        objects.push(text(
            &format!("o{n}"),
            &format!("Object {n} on a busy slide"),
            40.0 + column as f32 * 310.0,
            20.0 + row as f32 * 52.0,
            290.0,
            44.0,
        ));
    }
    let mut slides = vec![json!({
        "id": "s1",
        "title": "Busy",
        "duration_ms": 5000,
        "objects": objects
    })];
    for n in 2..=300 {
        slides.push(json!({
            "id": format!("s{n}"),
            "title": format!("Slide {n}"),
            "duration_ms": 5000,
            "objects": [text(&format!("t{n}"), "A placeholder", 80.0, 80.0, 400.0, 50.0)]
        }));
    }
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "phone-view-perf",
        "title": "Phone view performance",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "phone_layout": "column" },
        "scenes": [{ "id": "scene1", "title": "Scene 1", "slides": slides }]
    }))
    .expect("course");
    let mut h = harness(course);
    coursecraft_render::install_fonts(&h.ctx);
    // One layout composition on its own.
    let slide = h.editor.session.course.slide("s1").expect("slide");
    let start = std::time::Instant::now();
    let frame = coursecraft_render::compose_phone_view(
        &h.ctx,
        &h.editor.session.course,
        slide,
        &[],
        coursecraft_render::PhoneScroll::default(),
    )
    .expect("phone frame");
    let compose_ms = start.elapsed().as_secs_f64() * 1000.0;
    assert!(frame.column);
    let start = std::time::Instant::now();
    let _again = coursecraft_render::compose_phone_view(
        &h.ctx,
        &h.editor.session.course,
        slide,
        &[],
        coursecraft_render::PhoneScroll::default(),
    )
    .expect("phone frame");
    let compose_ms_2 = start.elapsed().as_secs_f64() * 1000.0;

    open_phone(&mut h);
    let initial = h.editor.ui.phone_view.computed;
    assert_eq!(initial, 1, "opening the panel computes once");
    let start = std::time::Instant::now();
    frames(&mut h, 20);
    let idle_per_frame = start.elapsed().as_secs_f64() / 20.0 * 1000.0;
    assert_eq!(h.editor.ui.phone_view.computed, initial);
    let start = std::time::Instant::now();
    h.editor
        .run(
            "object.update",
            serde_json::json!({ "slide": "s1", "object": "o0", "name": "Changed" }),
        )
        .expect("edit");
    frames(&mut h, 1);
    let edit_frame = start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(h.editor.ui.phone_view.computed, initial + 1);
    eprintln!(
        "phone view 200 objects / 300 slides: compose {compose_ms:.3} ms (again {compose_ms_2:.3} ms), idle frame {idle_per_frame:.3} ms, edit + recompute frame {edit_frame:.3} ms"
    );
}

#[test]
fn phone_view_interactive_group_respects_initial_state_and_click_selects_group() {
    let mut visible_member = text("vg1", "Visible group", 80.0, 40.0, 400.0, 50.0);
    visible_member["group"] = json!("g_vis");
    let mut visible_member2 = text("vg2", "Visible group 2", 80.0, 100.0, 400.0, 50.0);
    visible_member2["group"] = json!("g_vis");
    let mut hidden_member = text("hg1", "Hidden group", 80.0, 220.0, 400.0, 50.0);
    hidden_member["group"] = json!("g_hid");

    let c = course_with(
        json!({ "phone_layout": "column" }),
        json!({
            "groups": [
                { "id": "g_vis", "name": "Visible Group", "interactive": true },
                { "id": "g_hid", "name": "Hidden Group", "interactive": true, "initial_state": "hidden" }
            ]
        }),
        json!([
            visible_member,
            visible_member2,
            hidden_member,
            text("other", "Other text", 80.0, 340.0, 400.0, 50.0)
        ]),
    );
    let mut h = harness(c);
    open_phone(&mut h);
    let frame = h.editor.ui.phone_view.frame().expect("frame").clone();
    assert!(
        !frame
            .items
            .iter()
            .any(|item| item.owner == ItemOwner::Object("hg1".to_owned()) && item.opacity > 0.0),
        "an interactive group starting hidden must not draw in Phone view"
    );
    click_item(&mut h, |item| {
        item.owner == ItemOwner::Object("vg1".to_owned()) && item.opacity > 0.0
    });
    assert_eq!(
        h.editor.selection.object.as_deref(),
        Some("vg1"),
        "clicking an interactive group in Phone view must select it"
    );
    assert!(h.editor.selection.contains("vg2"));
}

#[test]
fn phone_view_wheel_does_not_steal_outside_clipped_picture_and_scrolls_panel_at_limit() {
    // Tall phone column in a short window so the phone picture is clipped at the bottom
    // of the Phone view panel (above Slide Layers).
    let mut objects = Vec::new();
    for n in 0..8 {
        let words = format!("Paragraph {n} with enough words to wrap on a narrow phone column. ")
            .repeat(10);
        objects.push(text(
            &format!("p{n}"),
            &words,
            80.0,
            20.0 + n as f32 * 85.0,
            1000.0,
            60.0,
        ));
    }
    let mut h = TestHarness::new_with_size(phone_course(Value::Array(objects)), (1300.0, 680.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("s1");
    frames(&mut h, 3);
    open_phone(&mut h);

    let panel_rect = phone_rect(&h);
    let picture = h.editor.ui.phone_view.picture_rect.expect("picture");
    assert!(
        picture.bottom() > panel_rect.bottom() + 10.0,
        "test setup needs picture extending past panel bottom: picture {picture:?}, panel {panel_rect:?}"
    );
    let below_panel = egui::pos2(panel_rect.center().x, panel_rect.bottom() + 20.0);
    assert!(picture.contains(below_panel));
    h.frame(vec![Event::PointerMoved(below_panel)]);
    h.idle_frame();
    h.frame(vec![Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, -4.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();
    h.idle_frame();
    let scroll_after = h.editor.ui.phone_view.frame().expect("frame").scroll.column;
    assert_eq!(
        scroll_after, 0.0,
        "scrolling below the Phone view panel must not steal wheel events to scroll Phone view"
    );

    // On a short slide with a hidden object below the picture, scrolling down over the
    // phone picture (when the column itself cannot scroll) must scroll the panel to reveal Show.
    let mut hidden_b = text("b", "Hidden", 80.0, 140.0, 400.0, 50.0);
    hidden_b["phone"] = json!({ "hide": true });
    let mut h = TestHarness::new_with_size(
        phone_course(json!([
            text("a", "Short text", 80.0, 40.0, 400.0, 50.0),
            hidden_b
        ])),
        (1300.0, 680.0),
    );
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("s1");
    frames(&mut h, 3);
    open_phone(&mut h);
    let panel_rect = phone_rect(&h);
    let inside_visible_picture = egui::pos2(
        panel_rect.center().x,
        (panel_rect.top() + panel_rect.bottom()) * 0.5,
    );
    assert!(
        h.find_text_in("Show", panel_rect).is_none(),
        "Show starts scrolled below the fold"
    );
    for _ in 0..4 {
        h.scroll_over(inside_visible_picture, -200.0);
    }
    frames(&mut h, 2);
    assert!(
        h.find_text_in("Show", panel_rect).is_some(),
        "wheel over a non-scrolling phone picture must scroll the panel to reveal Show"
    );
}

#[test]
fn phone_view_hide_on_phones_hides_whole_selected_group_in_one_undo_step() {
    let mut g1 = text("g1", "Group part 1", 80.0, 40.0, 400.0, 50.0);
    g1["group"] = json!("grp");
    let mut g2 = text("g2", "Group part 2", 80.0, 110.0, 400.0, 50.0);
    g2["group"] = json!("grp");
    let c = course_with(
        json!({ "phone_layout": "column" }),
        json!({ "groups": [{ "id": "grp", "name": "My Group" }] }),
        json!([g1, g2, text("other", "Other", 80.0, 260.0, 400.0, 50.0)]),
    );
    let mut h = harness(c);
    open_phone(&mut h);
    click_item(&mut h, |item| {
        item.owner == ItemOwner::Object("g1".to_owned()) && item.opacity > 0.0
    });
    assert!(h.editor.selection.contains("g1"));
    assert!(h.editor.selection.contains("g2"));
    click_phone_text(&mut h, "Hide on phones");
    let hidden = |h: &TestHarness, id: &str| {
        h.editor
            .session
            .course
            .slide("s1")
            .and_then(|slide| slide.object(id))
            .and_then(|(object, _)| object.phone)
            .is_some_and(|phone| phone.hide)
    };
    assert!(hidden(&h, "g1"), "g1 hidden");
    assert!(hidden(&h, "g2"), "g2 in the same group must also be hidden");
    assert!(h.editor.run("edit.undo", json!({})).is_some());
    assert!(!hidden(&h, "g1"), "one undo restores g1");
    assert!(!hidden(&h, "g2"), "one undo restores g2");
}

#[test]
fn phone_view_handles_feedback_master_component_draw_slide_and_bank_slide() {
    let c: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "phone-view-special",
        "title": "Phone view special",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "phone_layout": "column" },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [text("a", "Alpha", 80.0, 40.0, 400.0, 50.0)]
                },
                {
                    "id": "s_draw",
                    "title": "Draw",
                    "duration_ms": 5000,
                    "draw": { "bank": "bank1", "count": 1 }
                }
            ]
        }],
        "banks": [{
            "id": "bank1",
            "title": "Bank 1",
            "slides": [{
                "id": "bs1",
                "title": "Bank Slide",
                "duration_ms": 5000,
                "objects": [
                    text("ba", "Bank Alpha", 80.0, 40.0, 400.0, 50.0),
                    text("bb", "Bank Beta", 80.0, 140.0, 400.0, 50.0)
                ]
            }]
        }],
        "feedback_layouts": {
            "id": "fb1",
            "title": "Feedback Master",
            "duration_ms": 5000,
            "objects": [text("fa", "Feedback", 80.0, 40.0, 400.0, 50.0)]
        },
        "components": [{
            "id": "comp1",
            "title": "Component 1",
            "duration_ms": 5000,
            "objects": [text("ca", "Component", 80.0, 40.0, 400.0, 50.0)]
        }]
    }))
    .expect("valid course");

    let mut h = harness(c);
    // Feedback Master: nothing to show, zero recomputes.
    h.editor.ui.feedback_layouts_view = true;
    h.editor.selection = crate::Selection::new("fb1");
    open_phone(&mut h);
    assert_eq!(h.editor.ui.phone_view.computed, 0);
    assert!(h.find_text_in("Hide on phones", phone_rect(&h)).is_none());

    // Component: nothing to show, zero recomputes.
    h.editor.ui.feedback_layouts_view = false;
    h.editor.selection = crate::Selection::new("comp1");
    frames(&mut h, 2);
    assert_eq!(h.editor.ui.phone_view.computed, 0);

    // Draw slide: explains it draws from a bank instead of claiming "nothing but a background".
    h.editor.selection = crate::Selection::new("s_draw");
    frames(&mut h, 2);
    assert_eq!(h.editor.ui.phone_view.computed, 0);
    assert!(h.find_text_containing("question bank").is_some());

    // Bank slide: renders and works normally.
    h.editor.selection = crate::Selection::new("bs1");
    frames(&mut h, 2);
    assert!(h.editor.ui.phone_view.computed >= 1);
    assert!(h.editor.ui.phone_view.frame().expect("bank frame").column);
}

#[test]
fn phone_view_throttles_alternating_frame_edits_and_updates_immediately_on_slide_switch() {
    let c: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "phone-view-throttle",
        "title": "Throttle",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "phone_layout": "column" },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [text("a", "Slide one", 80.0, 40.0, 400.0, 50.0)]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": [text("b", "Slide two", 80.0, 40.0, 400.0, 50.0)]
                }
            ]
        }]
    }))
    .expect("valid course");
    let mut h = harness(c);
    open_phone(&mut h);
    h.advance_time(0.2);
    frames(&mut h, 1);
    let base = h.editor.ui.phone_view.computed;

    // Alternating edit / idle frames (30Hz) within < 100ms must still be throttled.
    for n in 0..3 {
        h.editor
            .run(
                "object.update",
                json!({ "slide": "s1", "object": "a", "name": format!("Alt {n}") }),
            )
            .expect("rename");
        frames(&mut h, 1);
        frames(&mut h, 1); // idle frame between edits
    }
    assert!(
        h.editor.ui.phone_view.computed <= base + 1,
        "alternating 30Hz edits must stay throttled: {} vs base {base}",
        h.editor.ui.phone_view.computed
    );

    // Switching to another slide right after an edit must update immediately, not show Slide 1.
    h.editor.selection = crate::Selection::new("s2");
    frames(&mut h, 1);
    let frame = h.editor.ui.phone_view.frame().expect("s2 frame");
    assert!(
        frame
            .items
            .iter()
            .any(|item| item.owner == ItemOwner::Object("b".to_owned())),
        "switching slides must immediately show the new slide's frame"
    );
}

#[test]
fn phone_view_clicks_question_with_non_hiding_layer_and_works_in_rtl_narrow_window() {
    let q_course = course_with(
        json!({ "phone_layout": "column" }),
        json!({
            "question": {
                "kind": "multiple_choice",
                "prompt": "Pick one",
                "choices": [
                    { "id": "c1", "text": "First answer", "correct": true },
                    { "id": "c2", "text": "Second answer", "correct": false }
                ]
            },
            "layers": [{
                "id": "hint",
                "name": "Hint",
                "hide_base_objects": false,
                "objects": [text("hint_text", "A small hint", 80.0, 620.0, 300.0, 40.0)]
            }]
        }),
        json!([]),
    );
    let mut h = harness(q_course);
    h.editor.selection.layer = Some("hint".to_owned());
    open_phone(&mut h);
    click_item(&mut h, |item| matches!(item.visual, Visual::Prompt { .. }));
    assert_eq!(
        h.editor.selection.layer, None,
        "clicking visible question prompt switches to base layer"
    );
    assert_eq!(
        h.editor.ui.question.selected_item.as_deref(),
        Some("qi:prompt")
    );

    // RTL course in a narrow window.
    let rtl_course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "phone-view-rtl",
        "title": "RTL",
        "language": "ar",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "phone_layout": "column" },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    text("right_col", "العمود الأيمن", 700.0, 60.0, 480.0, 50.0),
                    text("left_col", "العمود الأيسر", 80.0, 60.0, 480.0, 50.0)
                ]
            }]
        }]
    }))
    .expect("rtl course");
    let mut h = TestHarness::new_with_size(rtl_course, (960.0, 640.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("s1");
    frames(&mut h, 3);
    open_phone(&mut h);
    let frame = h.editor.ui.phone_view.frame().expect("rtl frame").clone();
    assert!(frame.column);
    let rect_of = |id: &str| {
        frame
            .items
            .iter()
            .find(|item| item.owner == ItemOwner::Object(id.to_owned()) && item.opacity > 0.0)
            .expect(id)
            .rect
    };
    assert!(
        rect_of("right_col").top() < rect_of("left_col").top(),
        "RTL puts the right column above the left column"
    );
    click_item(&mut h, |item| {
        item.owner == ItemOwner::Object("left_col".to_owned()) && item.opacity > 0.0
    });
    assert_eq!(h.editor.selection.object.as_deref(), Some("left_col"));
    click_phone_text(&mut h, "Move up");
    let frame = h
        .editor
        .ui
        .phone_view
        .frame()
        .expect("rtl frame after move");
    let rect_of = |id: &str| {
        frame
            .items
            .iter()
            .find(|item| item.owner == ItemOwner::Object(id.to_owned()) && item.opacity > 0.0)
            .expect(id)
            .rect
    };
    assert!(
        rect_of("left_col").top() < rect_of("right_col").top(),
        "Move up swaps them in RTL too"
    );
}
