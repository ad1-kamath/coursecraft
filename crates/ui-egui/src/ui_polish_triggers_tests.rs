//! Display names, the Triggers and Variables panels, the trigger dialog and "Add trigger…" in
//! the object menu.

use crate::dock::Panel;
use crate::object_names::{display_name, name_without_author};
use crate::test_harness::TestHarness;
use crate::trigger_pickers::{ACTION_GROUPS, EVENT_GROUPS};
use crate::triggers::{
    ActionTag, EventKindTag, TriggerFormState, TriggerGrouping, describe, object_label,
};
use coursecraft_course::{Course, Event};
use egui::{Modifiers, Pos2, Rect};

fn button(id: &str, name: &str, label: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "name": name,
        "kind": { "type": "button", "label": label },
        "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 80.0 }
    })
}

fn picture(id: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "kind": { "type": "image", "src": "assets/a.png" },
        "frame": { "x": 300.0, "y": 100.0, "w": 160.0, "h": 80.0 }
    })
}

fn course(objects: Vec<serde_json::Value>, triggers: serde_json::Value) -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "names",
            "title": "Names",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": objects,
                    "layers": [{
                        "id": "layer1",
                        "name": "Help",
                        "objects": [picture("image3"), button("button9", "", "Next")]
                    }],
                    "triggers": triggers
                }]
            }]
        })
        .to_string(),
    )
    .expect("course")
}

fn name(course: &Course, id: &str) -> String {
    display_name(course.slide("s1").expect("slide"), id).expect("object")
}

#[test]
fn an_object_is_called_by_its_name_then_its_text_then_its_kind() {
    let long = "A label that is far too long to fit in a timeline row";
    let c = course(
        vec![
            button("button1", "Go back", "Back"),
            button("button2", "  ", "\n  Next page \nmore"),
            button("button3", "", ""),
            button("button4", "", long),
            picture("image10"),
            picture("image2"),
        ],
        serde_json::json!([]),
    );
    assert_eq!(name(&c, "button1"), "Go back");
    assert_eq!(name(&c, "button2"), "Next page");
    assert_eq!(name(&c, "button3"), "Button 3");
    let short = name(&c, "button4");
    assert!(
        short.ends_with('…') && short.chars().count() <= 33,
        "{short}"
    );
    // Numbered in the order of the ids, whatever the stacking order, layers included.
    assert_eq!(name(&c, "image2"), "Picture 1");
    assert_eq!(name(&c, "image3"), "Picture 2");
    assert_eq!(name(&c, "image10"), "Picture 3");

    let slide = c.slide("s1").expect("slide");
    assert_eq!(display_name(slide, "gone"), None);
    assert_eq!(crate::triggers::object_name(slide, "gone"), "gone");
    let (named, _) = slide.object("button1").expect("button1");
    assert_eq!(name_without_author(slide, named), "Back");
}

#[test]
fn objects_that_read_the_same_stay_tellable_apart() {
    let c = course(
        vec![
            button("button1", "", "Next"),
            button("button2", "Next", "Other"),
            button("button3", "", "Next"),
            button("button4", "", ""),
            button("button5", "Button 4", ""),
        ],
        serde_json::json!([]),
    );
    assert_eq!(name(&c, "button1"), "Next");
    assert_eq!(name(&c, "button2"), "Next (2)");
    assert_eq!(name(&c, "button3"), "Next (3)");
    // A name the author typed wins over a number the editor gave.
    assert_eq!(name(&c, "button5"), "Button 4");
    assert_eq!(name(&c, "button4"), "Button 4 (2)");
    let slide = c.slide("s1").expect("slide");
    assert_eq!(object_label(slide, "button9"), "Next (Help)");
    let labels: std::collections::BTreeSet<String> = slide
        .objects
        .iter()
        .chain(&slide.layers[0].objects)
        .map(|o| object_label(slide, &o.id))
        .collect();
    assert_eq!(labels.len(), 7, "{labels:?}");
}

#[test]
fn unnamed_objects_never_show_their_id() {
    let c = course(
        vec![button("button1", "", "Start"), picture("image1")],
        serde_json::json!([{
            "when": { "event": "click", "object": "image1" },
            "action": { "action": "change_state", "object": "button1", "state": "hidden" }
        }]),
    );
    let slide = c.slide("s1").expect("slide");
    assert_eq!(
        describe(&slide.triggers[0], slide),
        "Set Start state to Hidden when the user clicks Picture 1"
    );
    let mut h = TestHarness::new_with_size(c, (1400.0, 900.0));
    h.editor.selection.slide = "s1".into();
    h.editor.selection.object = Some("button1".into());
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("Picture 1").is_some(), "timeline row");
    for id in ["button1", "image1"] {
        assert!(h.find_text(id).is_none(), "{id} is shown");
    }
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();
    assert!(h.find_text("button1").is_none());
}

fn many_triggers() -> Course {
    let first = "A button with quite a long name to read";
    course(
        vec![
            button("button1", first, "One"),
            button("button2", "Second button", "Two"),
        ],
        serde_json::json!([
            {
                "when": { "event": "click", "object": "button1" },
                "action": { "action": "change_state", "object": "button2", "state": "disabled" },
                "condition": {
                    "object_state": {
                        "object": "button2", "state": "visited", "is": true
                    }
                }
            },
            {
                "when": { "event": "click", "object": "button2" },
                "action": { "action": "jump_to_slide", "target": "next" },
                "disabled": true
            },
            {
                "when": { "event": "timeline_starts" },
                "action": { "action": "pause_timeline" }
            }
        ]),
    )
}

/// The default layout with `panel` open and the right column `width` wide.
fn docked(course: Course, size: (f32, f32), panel: Panel, width: f32) -> (TestHarness, Rect) {
    let mut h = TestHarness::new_with_size(course, size);
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "s1".into();
    crate::dock::apply(
        &mut h.editor,
        vec![craft_ui::docking::Action::ResizeSplit {
            path: vec![true],
            size: craft_ui::layout::SplitSize::FixedSecond(width),
        }],
    );
    crate::panels::open_at(&mut h.editor, panel, None);
    for _ in 0..5 {
        h.idle_frame();
    }
    let rect = h.editor.ui.dock.rect(panel).expect("panel shown");
    (h, rect)
}

/// Every text painted inside `panel`, with its rect. Fails when one is cut short or leaves
/// the panel sideways.
fn whole_texts(h: &mut TestHarness, panel: Rect) -> Vec<(String, Rect)> {
    fn walk(shape: &egui::Shape, panel: Rect, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(t) => {
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                if panel.contains(rect.center())
                    && clip.contains(rect.center())
                    && !t.galley.text().trim().is_empty()
                {
                    assert!(!t.galley.elided, "{:?} is cut", t.galley.text());
                    assert!(
                        rect.min.x >= panel.min.x && rect.max.x <= panel.max.x + 0.5,
                        "{:?} {rect:?} leaves {panel:?}",
                        t.galley.text()
                    );
                    out.push((t.galley.text().to_owned(), rect));
                }
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, panel, clip, out)),
            _ => {}
        }
    }
    let shapes = h.frame_shapes(Vec::new());
    let mut out = Vec::new();
    for clipped in &shapes {
        walk(&clipped.shape, panel, clipped.clip_rect, &mut out);
    }
    out
}

fn assert_no_overlap(texts: &[(String, Rect)]) {
    for (i, (a, ra)) in texts.iter().enumerate() {
        for (b, rb) in &texts[i + 1..] {
            let both = ra.shrink(1.5).intersect(rb.shrink(1.5));
            assert!(!both.is_positive(), "{a:?} {ra:?} overlaps {b:?} {rb:?}");
        }
    }
}

#[test]
fn trigger_rows_wrap_and_show_action_event_and_condition() {
    for size in [(1920.0, 1080.0), (1366.0, 768.0)] {
        for width in [346.0, 300.0] {
            let (mut h, panel) = docked(many_triggers(), size, Panel::Triggers, width);
            let texts = whole_texts(&mut h, panel);
            assert_no_overlap(&texts);
            let line = |text: &str| {
                texts
                    .iter()
                    .find(|(t, _)| t == text)
                    .unwrap_or_else(|| panic!("{text:?} at {size:?}/{width}: {texts:?}"))
                    .1
            };
            let action = line("Set Second button state to Disabled");
            let event = line("When the user clicks A button with quite a long name to read");
            let condition = line("If Second button is Visited");
            assert!(action.max.y <= event.min.y + 1.0 && event.max.y <= condition.min.y + 1.0);
            assert!(event.min.x > action.min.x && (condition.min.x - event.min.x).abs() < 0.5);
        }
    }
}

#[test]
fn links_in_a_wrapped_trigger_row_open_their_picker() {
    let (mut h, _) = docked(many_triggers(), (1366.0, 768.0), Panel::Triggers, 300.0);
    let link = h
        .editor
        .ui
        .triggers
        .inline_token_rects
        .iter()
        .filter(|((row, _), _)| *row == 0)
        .map(|(_, rect)| *rect)
        .max_by(|a, b| a.min.y.total_cmp(&b.min.y))
        .expect("a link");
    h.click_at(link.center());
    h.idle_frame();
    assert!(h.editor.ui.triggers.inline_picker.is_some());
}

#[test]
fn the_selected_row_has_its_actions_in_a_narrow_panel() {
    let (mut h, panel) = docked(many_triggers(), (1366.0, 768.0), Panel::Triggers, 300.0);
    assert!(h.find_text_in("+ Add trigger", panel).is_some());
    let row = h.editor.ui.triggers.row_rects[&0];
    h.click_at(Pos2::new(row.min.x + 12.0, row.min.y + 10.0));
    // The line of actions scrolls into view.
    for _ in 0..30 {
        h.advance_time(0.05);
        h.idle_frame();
    }
    let texts = whole_texts(&mut h, panel);
    assert_no_overlap(&texts);
    let trash = coursecraft_render::Icon::Trash.codepoint().to_string();
    let delete = texts.iter().find(|(t, _)| *t == trash).expect("Delete").1;
    h.click_at(delete.center());
    h.idle_frame();
    assert_eq!(
        h.editor
            .session
            .course
            .slide("s1")
            .expect("s")
            .triggers
            .len(),
        2
    );
    h.editor.session.undo().expect("one undo step");
    assert_eq!(
        h.editor
            .session
            .course
            .slide("s1")
            .expect("s")
            .triggers
            .len(),
        3
    );
}

#[test]
fn the_filter_and_the_grouping_menu_come_with_several_triggers() {
    let mut c = many_triggers();
    let (mut h, panel) = docked(c.clone(), (1366.0, 768.0), Panel::Triggers, 346.0);
    assert!(h.find_text_in("No grouping", panel).is_some());
    assert!(h.find_text_in("Filter triggers…", panel).is_some());

    c.slide_mut("s1").expect("s1").triggers.truncate(1);
    let (mut h, panel) = docked(c, (1366.0, 768.0), Panel::Triggers, 346.0);
    // A grouping chosen on a longer list does not act where it cannot be seen.
    h.editor.ui.triggers.grouping = TriggerGrouping::Event;
    h.idle_frame();
    assert!(h.find_text_in("By event", panel).is_none());
    assert!(h.find_text_in("Filter triggers…", panel).is_none());
    assert!(h.editor.ui.triggers.last_event_headers.is_empty());
}

#[test]
fn a_new_trigger_without_a_selection_asks_for_its_object() {
    let c = many_triggers();
    let slide = c.slide("s1").expect("s1");
    let mut form = TriggerFormState::new_for_owner(slide, None, &c);
    form.event_tag = EventKindTag::Click;
    assert_eq!(form.build_trigger(&c), Err("Choose an object".to_owned()));
    // An event that is about no object does not ask.
    form.event_tag = EventKindTag::TimelineStarts;
    assert!(form.build_trigger(&c).is_ok());
    form.action_tag = ActionTag::ChangeState;
    assert_eq!(form.build_trigger(&c), Err("Choose an object".to_owned()));
    // With a selection the event and the action are about it.
    let mut form = TriggerFormState::new_for_owner(slide, None, &c)
        .with_selected_object(slide, Some("button2"));
    form.event_tag = EventKindTag::Click;
    form.action_tag = ActionTag::ChangeState;
    let built = form.build_trigger(&c).expect("complete");
    assert_eq!(built.when.subject_object(), Some("button2"));

    let (mut h, _) = docked(c, (1366.0, 768.0), Panel::Triggers, 346.0);
    let add = h.find_text("+ Add trigger").expect("add");
    h.click_at(add);
    h.idle_frame();
    h.editor.ui.trigger_form.as_mut().expect("open").event_tag = EventKindTag::Click;
    h.idle_frame();
    let ok = h.find_text("Add").expect("Add");
    let cancel = h.find_text("Cancel").expect("Cancel");
    assert!(ok.x > cancel.x, "Add is last on the right");
    let tip = h.probe_tooltip(ok);
    let node = h.last_widgets.iter().find(|n| n.bounds.contains(ok));
    assert_eq!(tip.as_deref(), Some("Choose an object"), "{ok:?} {node:?}");
    h.click_at(ok);
    h.idle_frame();
    assert!(h.editor.ui.trigger_form.is_some(), "Add is off");
    let field = h.find_texts("Choose an object");
    let field = field
        .into_iter()
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("the Object field");
    h.click_at(field);
    h.idle_frame();
    let choice = h.find_text_last("Second button").expect("choice");
    h.click_at(choice);
    h.idle_frame();
    let ok = h.find_text("Add").expect("Add");
    h.click_at(ok);
    h.idle_frame();
    assert!(h.editor.ui.trigger_form.is_none(), "saved");
    let slide = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(
        slide.triggers.last().expect("new").when,
        Event::Click {
            object: "button2".into()
        }
    );
}

#[test]
fn every_action_and_event_is_under_exactly_one_heading() {
    let actions: Vec<ActionTag> = ACTION_GROUPS
        .iter()
        .flat_map(|(_, t)| *t)
        .copied()
        .collect();
    assert_eq!(actions.len(), ActionTag::ALL.len());
    for tag in ActionTag::ALL {
        assert!(actions.contains(&tag), "{tag:?}");
    }
    let events: Vec<EventKindTag> = EVENT_GROUPS.iter().flat_map(|(_, t)| *t).copied().collect();
    assert_eq!(events.len(), EventKindTag::ALL.len());
    for tag in EventKindTag::ALL {
        assert!(events.contains(&tag), "{tag:?}");
    }
}

#[test]
fn a_pick_list_opens_at_its_current_choice() {
    let (mut h, _) = docked(many_triggers(), (1366.0, 768.0), Panel::Triggers, 346.0);
    let add = h.find_text("+ Add trigger").expect("add");
    h.click_at(add);
    for (tag, name) in [
        (EventKindTag::ChoiceSelected, "User selects a choice"),
        (EventKindTag::Click, "User clicks"),
    ] {
        h.editor.ui.trigger_form.as_mut().expect("open").event_tag = tag;
        h.idle_frame();
        h.idle_frame();
        let combo = h.find_text_last(name).expect("the Event field");
        h.click_at(combo);
        h.idle_frame();
        h.idle_frame();
        let seen = h.find_texts_clipped(name);
        let seen = seen.iter().filter(|(at, clip)| clip.contains(*at)).count();
        assert_eq!(seen, 2, "{name}: the field and the choice in the list");
        h.press(egui::Key::Escape, Modifiers::NONE);
        h.idle_frame();
    }
}

#[test]
fn the_dialog_lists_the_actions_at_the_side_and_keeps_its_size() {
    for size in [(1920.0, 1080.0), (1366.0, 768.0)] {
        let (mut h, _) = docked(many_triggers(), size, Panel::Triggers, 346.0);
        let add = h.find_text("+ Add trigger").expect("add");
        h.click_at(add);
        for _ in 0..6 {
            h.idle_frame();
        }
        let ok = h.find_text("Add").expect("Add");
        // The most used actions are in view, and one click sets one.
        let show_layer = h.find_text_last("Show layer").expect("the side list");
        h.click_at(show_layer);
        h.idle_frame();
        let form = h.editor.ui.trigger_form.as_ref().expect("open");
        assert_eq!(form.action_tag, ActionTag::ShowLayer);
        let summary = h.find_text("Trigger summary").expect("summary");
        for tag in ActionTag::ALL {
            h.editor.ui.trigger_form.as_mut().expect("open").action_tag = tag;
            h.idle_frame();
            h.idle_frame();
            assert_eq!(h.find_text("Add"), Some(ok), "{tag:?} moves the footer");
            assert_eq!(h.find_text("Trigger summary"), Some(summary), "{tag:?}");
        }
    }
}

#[test]
fn the_object_menu_starts_with_add_trigger() {
    let (mut h, _) = docked(many_triggers(), (1366.0, 768.0), Panel::Triggers, 346.0);
    h.editor.selection.object = Some("button2".into());
    let ctx = h.ctx.clone();
    let menu = |h: &mut TestHarness, events: Vec<egui::Event>| {
        let raw = h.next_raw_input(events);
        let mut texts: Vec<(String, Pos2)> = Vec::new();
        let output = ctx.run_ui(raw, |ui| {
            crate::menu::show_object_row_menu(&mut h.editor, ui);
        });
        for clipped in &output.shapes {
            if let egui::Shape::Text(t) = &clipped.shape {
                texts.push((
                    t.galley.text().to_owned(),
                    crate::test_harness::text_center(t),
                ));
            }
        }
        output.drop_without_applying_deltas();
        texts
    };
    let texts = menu(&mut h, Vec::new());
    assert_eq!(texts[0].0, "Add trigger…");
    assert_eq!(texts[1].0, "Triggers on this object (1)");
    let at = texts[0].1;
    for pressed in [true, false] {
        menu(
            &mut h,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    let form = h.editor.ui.trigger_form.as_ref().expect("dialog open");
    assert_eq!(form.event_object, "button2");
}

fn with_variables(c: Course) -> Course {
    let mut s = coursecraft_engine::Session::new(c);
    for (name, value) in [
        ("score_total", serde_json::json!(3)),
        ("visited_everything", serde_json::json!(true)),
        ("learner_answer", serde_json::json!("none")),
    ] {
        s.execute(
            "variable.add",
            &serde_json::json!({ "name": name, "value": value }),
        )
        .expect("variable added");
    }
    s.course
}

#[test]
fn the_variables_panel_fits_a_narrow_column() {
    for size in [(1920.0, 1080.0), (1366.0, 768.0)] {
        for width in [346.0, 300.0] {
            let c = with_variables(many_triggers());
            let (mut h, panel) = docked(c, size, Panel::Variables, width);
            let texts = whole_texts(&mut h, panel);
            assert_no_overlap(&texts);
            assert!(texts.iter().any(|(t, _)| t == "Built-in (41)"));
            assert!(texts.iter().any(|(t, _)| t == "+ Add variable"));
            assert!(texts.iter().all(|(_, r)| r.min.x >= panel.min.x + 8.0));
            let builtin = h.find_text("Built-in (41)").expect("tab");
            h.click_at(builtin);
            h.idle_frame();
            h.idle_frame();
            assert_no_overlap(&whole_texts(&mut h, panel));
        }
    }
}

#[test]
fn one_button_opens_the_form_that_adds_a_variable() {
    let (mut h, panel) = docked(many_triggers(), (1366.0, 768.0), Panel::Variables, 300.0);
    assert_eq!(h.find_texts("+ Add variable").len(), 1);
    let add = h.find_text("+ Add variable").expect("add");
    h.click_at(add);
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("+ Add variable").is_none(), "one way at a time");
    assert_no_overlap(&whole_texts(&mut h, panel));
    // The Name field has the keyboard, and Enter adds.
    h.type_text("points");
    h.press(egui::Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.session.course.variable("points").is_some());
    assert!(!h.editor.ui.variables.adding);
}

#[test]
fn the_variables_open_in_a_window_and_come_back() {
    let c = with_variables(many_triggers());
    let (mut h, panel) = docked(c, (1366.0, 768.0), Panel::Variables, 300.0);
    let open = h
        .find_texts_clipped(
            &coursecraft_render::Icon::ArrowSquareOut
                .codepoint()
                .to_string(),
        )
        .into_iter()
        .map(|(at, _)| at)
        .find(|at| panel.contains(*at))
        .expect("Open in window");
    h.click_at(open);
    for _ in 0..3 {
        h.idle_frame();
    }
    assert!(h.editor.ui.variables.window_open);
    let row = h.find_text("score_total").expect("the table in the window");
    assert!(!panel.contains(row));
    assert!(h.find_text("Initial value").is_some(), "the full table");
    let back = h.find_text_in("Show here", panel).expect("Show here");
    h.click_at(back);
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text_in("score_total", panel).is_some());
}

/// The labels of the object menu's first level for `ids`.
fn object_menu_rows(h: &mut TestHarness, ids: &[&str]) -> Vec<String> {
    h.editor.selection.set_many(ids.iter().copied());
    let ctx = h.ctx.clone();
    let raw = h.next_raw_input(Vec::new());
    let output = ctx.run_ui(raw, |ui| {
        crate::menu::show_object_row_menu(&mut h.editor, ui);
    });
    let mut rows: Vec<(f32, f32, String)> = Vec::new();
    for clipped in &output.shapes {
        if let egui::Shape::Text(t) = &clipped.shape {
            rows.push((t.pos.y, t.pos.x, t.galley.text().to_owned()));
        }
    }
    output.drop_without_applying_deltas();
    let left = rows.iter().map(|row| row.1).fold(f32::MAX, f32::min);
    // Shortcuts and submenu arrows stand at the right of the labels.
    rows.retain(|row| row.1 < left + 4.0);
    rows.into_iter().map(|row| row.2).collect()
}

#[test]
fn the_object_menu_is_short_and_offers_only_what_suits_the_selection() {
    let shape = |id: &str| {
        serde_json::json!({
            "id": id,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
            "frame": { "x": 500.0, "y": 300.0, "w": 160.0, "h": 80.0 }
        })
    };
    let c = course(
        vec![
            shape("shape1"),
            shape("shape2"),
            picture("image1"),
            button("button1", "", "Go"),
        ],
        serde_json::json!([]),
    );
    let (mut h, _) = docked(c, (1366.0, 768.0), Panel::Triggers, 346.0);
    let clipboard = [
        "Add trigger…",
        "Cut",
        "Copy",
        "Paste",
        "Duplicate",
        "Delete",
    ];
    for (ids, rest) in [
        (
            &["shape1"][..],
            &[
                "Edit Text",
                "Arrange",
                "Edit states…",
                "Timing and animation",
                "Accessibility…",
                "Shape",
            ][..],
        ),
        (
            &["image1"],
            &[
                "Arrange",
                "States",
                "Timing and animation",
                "Accessibility…",
                "Picture",
            ],
        ),
        (
            &["button1"],
            &[
                "Edit Text",
                "Arrange",
                "States",
                "Timing and animation",
                "Accessibility…",
                "Save as Picture",
            ],
        ),
        (
            &["shape1", "shape2"],
            &["Arrange", "Group", "Timing and animation", "Shapes"],
        ),
        (
            &["shape1", "image1"],
            &[
                "Arrange",
                "Group",
                "Timing and animation",
                "Save as Picture",
            ],
        ),
    ] {
        let mut expected = clipboard.to_vec();
        expected.extend(rest);
        assert_eq!(object_menu_rows(&mut h, ids), expected, "{ids:?}");
    }
}

#[test]
fn an_incomplete_trigger_reads_as_a_sentence_with_gaps() {
    let c = course(vec![button("button1", "", "Go")], serde_json::json!([]));
    let (mut h, _) = docked(c, (1366.0, 768.0), Panel::Triggers, 346.0);
    h.editor.selection.object = None;
    crate::triggers::open_new_trigger(&mut h.editor);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("Jump to next slide when the user clicks …")
            .is_some()
    );
    let form = h.editor.ui.trigger_form.as_mut().expect("form");
    form.action_tag = ActionTag::ChangeState;
    form.change_state_state.clear();
    form.change_state_object.clear();
    let form = form.clone();
    let course = &h.editor.session.course;
    assert_eq!(
        crate::triggers::live_summary_text(&form, course.slide("s1").expect("slide"), course),
        "Set … state to … when the user clicks …"
    );
    // The gaps are only words: the form still has nothing chosen and Add stays off.
    assert!(form.event_object.is_empty());
    assert!(form.build_trigger(course).is_err());
}

#[test]
fn the_question_panel_says_where_the_question_goes() {
    let c = course(vec![button("button1", "", "Go")], serde_json::json!([]));
    let (mut h, _) = docked(c, (1366.0, 768.0), Panel::Question, 346.0);
    let slides = |h: &TestHarness| h.editor.session.course.scenes[0].slides.len();
    assert!(h.find_text("This slide has no question.").is_some());
    let convert = h
        .find_text("Convert to Custom Question…")
        .expect("the way to use what is on the slide");
    h.click_at(convert);
    h.idle_frame();
    assert!(h.editor.ui.convert_dialog.is_some());
    h.editor.ui.convert_dialog = None;
    h.idle_frame();
    let before = slides(&h);
    let add = h.find_text("Add a question slide").expect("button");
    h.click_at(add);
    h.idle_frame();
    assert_eq!(slides(&h), before + 1);
}
