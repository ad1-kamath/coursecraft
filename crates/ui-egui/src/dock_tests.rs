//! The docked panel workspace (M37 step 1): default arrangement, drawing, and
//! layout changes through the workspace.

use craft_ui::docking::{Action, Placement};

use crate::dock::{self, Panel};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

/// The panels of the default layout: all but the tools and settings panels and
/// Variables, Question and Comments, which open on demand.
fn laid_out() -> impl Iterator<Item = Panel> {
    Panel::ALL.into_iter().filter(|p| {
        !crate::panels::family(*p).floats_undocked()
            && !matches!(
                p,
                Panel::Variables | Panel::Question | Panel::Comments | Panel::Phone
            )
    })
}

fn docked() -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

#[test]
fn default_layout_is_valid_and_has_every_panel_once() {
    let state = dock::DockState::default();
    assert!(state.enabled, "docking is the default");
    assert_eq!(state.workspace.validate(), Ok(()));
    let panels: Vec<Panel> = state
        .workspace
        .layout
        .panels()
        .into_iter()
        .copied()
        .collect();
    for panel in laid_out() {
        assert_eq!(
            panels.iter().filter(|p| **p == panel).count(),
            1,
            "{panel:?} must be in the layout once"
        );
    }
}

#[test]
fn every_panel_is_drawn_where_today_s_panels_are() {
    let h = docked();
    let rect = |p| {
        h.editor
            .ui
            .dock
            .rect(p)
            .unwrap_or_else(|| panic!("{p:?} not drawn"))
    };
    let (slides, canvas, timeline, inspector) = (
        rect(Panel::Slides),
        rect(Panel::Canvas),
        rect(Panel::Timeline),
        h.editor
            .ui
            .dock
            .inspector_rect()
            .expect("an inspector is drawn"),
    );
    assert!(
        slides.max.x <= canvas.min.x + 1.0,
        "slides left of the canvas"
    );
    assert!(
        canvas.max.x <= inspector.min.x + 1.0,
        "Inspector right of the canvas"
    );
    assert!(
        canvas.max.y <= timeline.min.y + 1.0,
        "timeline under the canvas"
    );
    assert!(
        canvas.width() > 400.0 && canvas.height() > 200.0,
        "canvas has room: {canvas:?}"
    );
    assert_eq!(h.editor.ui.timeline.panel_rect, Some(timeline));
}

#[test]
fn panel_contents_still_draw_inside_the_dock() {
    let mut h = docked();
    // The Properties panel's dock tab and tab row, and the timeline's header.
    assert!(h.find_text("Properties").is_some(), "Properties panel");
    assert!(h.find_text("Animations").is_some(), "Properties tab row");
    assert!(h.find_text("Timeline").is_some(), "timeline tab");
}

#[test]
fn panels_move_through_the_workspace() {
    let mut h = docked();
    dock::apply(
        &mut h.editor,
        vec![Action::Move {
            panel: Panel::Properties,
            anchor: Panel::Slides,
            placement: Placement::Tab { before: None },
        }],
    );
    h.idle_frame();
    let location: Vec<Panel> = h
        .editor
        .ui
        .dock
        .workspace
        .layout
        .panels()
        .into_iter()
        .copied()
        .collect();
    assert!(location.contains(&Panel::Properties));
    // Tabbed with Slides, only the active one of the two is drawn.
    let drawn: Vec<Panel> = h.editor.ui.dock.rects.iter().map(|(p, _)| *p).collect();
    assert!(drawn.contains(&Panel::Canvas));
    assert!(!(drawn.contains(&Panel::Slides) && drawn.contains(&Panel::Properties)));
}

#[test]
fn the_canvas_stays_docked_and_open() {
    let mut h = docked();
    let before = h.editor.ui.dock.workspace.clone();
    dock::apply(
        &mut h.editor,
        vec![Action::Close {
            panel: Panel::Canvas,
        }],
    );
    dock::apply(
        &mut h.editor,
        vec![Action::Move {
            panel: Panel::Canvas,
            anchor: Panel::Slides,
            placement: Placement::Tab { before: None },
        }],
    );
    assert_eq!(h.editor.ui.dock.workspace, before);
}

#[test]
fn panels_close_and_reopen_where_they_were() {
    let mut h = docked();
    dock::apply(
        &mut h.editor,
        vec![Action::Move {
            panel: Panel::Timeline,
            anchor: Panel::Properties,
            placement: Placement::Tab { before: None },
        }],
    );
    let moved = h.editor.ui.dock.workspace.layout.clone();
    dock::set_open(&mut h.editor, Panel::Timeline, false);
    assert!(!dock::is_open(&h.editor, Panel::Timeline));
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.panel_rect, None,
        "a closed timeline has no rect"
    );
    dock::set_open(&mut h.editor, Panel::Timeline, true);
    assert!(dock::is_open(&h.editor, Panel::Timeline));
    assert_eq!(
        h.editor.ui.dock.workspace.layout.panels().len(),
        moved.panels().len()
    );
    let tabbed_with_inspector = h
        .editor
        .ui
        .dock
        .workspace
        .layout
        .location(&Panel::Timeline)
        .ok()
        .and_then(|l| l.anchor)
        == Some(Panel::Properties);
    assert!(tabbed_with_inspector, "reopened beside the Inspector");
}

#[test]
fn the_canvas_cannot_be_hidden() {
    let mut h = docked();
    dock::set_open(&mut h.editor, Panel::Canvas, false);
    assert!(dock::is_open(&h.editor, Panel::Canvas));
}

#[test]
fn reset_reopens_every_panel() {
    let mut h = docked();
    for panel in [Panel::Slides, Panel::Timeline, Panel::Properties] {
        dock::set_open(&mut h.editor, panel, false);
    }
    dock::reset(&mut h.editor);
    for panel in laid_out() {
        assert!(dock::is_open(&h.editor, panel), "{panel:?}");
    }
}

#[test]
fn layout_round_trips_through_the_preferences() {
    let mut h = docked();
    dock::set_open(&mut h.editor, Panel::Slides, false);
    let prefs = h.editor.layout_prefs();
    assert!(prefs.ribbon == h.editor.ui.ribbon.visible && prefs.docked);
    let mut other = TestHarness::new(Course::from_json(HELLO_COURSE).expect("parses"));
    other.editor.set_layout_prefs(&prefs);
    assert_eq!(other.editor.ui.dock.workspace, h.editor.ui.dock.workspace);
    assert!(other.editor.ui.dock.enabled);
}

#[test]
fn a_bad_saved_layout_falls_back_to_the_default() {
    for saved in [
        serde_json::json!("not a layout"),
        serde_json::json!({ "version": 99, "layout": {} }),
        serde_json::json!({ "layout": { "root": { "Tabs": { "panels": ["slides", "slides"], "active": 0 } } } }),
    ] {
        let workspace = dock::load_workspace(Some(&saved));
        assert_eq!(workspace.validate(), Ok(()));
        for panel in laid_out() {
            assert!(workspace.layout.contains(&panel), "{panel:?} after {saved}");
        }
    }
}

#[test]
fn a_saved_layout_without_the_canvas_gets_it_back() {
    let mut workspace = craft_ui::docking::Workspace::new(dock::default_layout());
    workspace.hidden.clear();
    let mut value = serde_json::to_value(&workspace).expect("serializes");
    // An edited file: every panel but the canvas.
    let text = value.to_string().replace("\"canvas\"", "\"slides\"");
    value = serde_json::from_str(&text).expect("still JSON");
    let loaded = dock::load_workspace(Some(&value));
    assert!(loaded.layout.contains(&Panel::Canvas));
}

#[test]
fn a_layout_change_is_sent_once_the_gesture_ends() {
    let mut h = docked();
    let _ = h.editor.layout_prefs();
    dock::set_open(&mut h.editor, Panel::Properties, false);
    let first = h.idle_frame();
    let saves = |r: &[crate::EditorRequest]| {
        r.iter()
            .filter(|r| matches!(r, crate::EditorRequest::SaveLayout(_)))
            .count()
    };
    assert_eq!(saves(&first), 1);
    let second = h.idle_frame();
    assert_eq!(saves(&second), 0, "sent once");
}

#[test]
fn master_view_shows_the_timeline_states_and_triggers_panels_but_no_layers() {
    let mut h = docked();
    h.editor.toggle_master_view();
    h.idle_frame();
    assert!(h.find_text("Slide masters have no timeline.").is_none());
    assert!(h.editor.ui.timeline.panel_rect.is_some());

    dock::reveal(&mut h.editor, Panel::States);
    h.idle_frame();
    assert!(h.find_text("Slide masters have no states.").is_none());

    dock::request_bottom_tab(&mut h.editor, crate::BottomTab::Triggers);
    h.idle_frame();
    assert!(h.find_text("Slide masters have no triggers.").is_none());

    dock::set_open(&mut h.editor, Panel::Layers, true);
    h.idle_frame();
    assert!(h.find_text("Slide masters have no layers.").is_some());
}

#[test]
fn the_properties_panel_holds_the_three_tabs_in_one_group() {
    let mut h = docked();
    // One panel, not three: the three tabs are drawn inside it (its own group is checked in
    // `m101_properties_tests`).
    assert!(
        Panel::ALL
            .iter()
            .filter(|p| crate::panels::family(**p) == crate::panels::Family::Inspectors)
            .eq([Panel::Properties].iter()),
        "Properties is the one inspector"
    );
    assert!(h.editor.ui.dock.rect(Panel::Properties).is_some(), "drawn");
    let rect = h.editor.ui.dock.rect(Panel::Properties).expect("drawn");
    for tab in ["Object", "Animations", "Slide"] {
        assert!(h.find_text_in(tab, rect).is_some(), "{tab} tab drawn");
    }
}

#[test]
fn choosing_a_properties_tab_brings_the_panel_forward() {
    let mut h = docked();
    dock::set_open(&mut h.editor, Panel::Properties, false);
    h.editor.ui.properties_tab = crate::PropertiesTab::Animations;
    h.idle_frame();
    assert!(dock::is_open(&h.editor, Panel::Properties), "reopened");
    assert!(h.editor.ui.dock.rect(Panel::Properties).is_some(), "active");
}

#[test]
fn properties_moved_beside_the_slides_still_draws_its_tabs() {
    let mut h = docked();
    dock::apply(
        &mut h.editor,
        vec![Action::Move {
            panel: Panel::Properties,
            anchor: Panel::Slides,
            placement: Placement::Tab { before: None },
        }],
    );
    dock::apply(
        &mut h.editor,
        vec![Action::Activate {
            panel: Panel::Properties,
        }],
    );
    h.idle_frame();
    h.idle_frame();
    let rect = h.editor.ui.dock.rect(Panel::Properties).expect("drawn");
    let slides_x = h
        .editor
        .ui
        .dock
        .rect(Panel::Canvas)
        .expect("canvas drawn")
        .min
        .x;
    assert!(rect.max.x <= slides_x + 1.0, "at the left: {rect:?}");
    assert!(
        h.find_text_in("Animations", rect).is_some(),
        "tab row drawn"
    );
}

fn space_press() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Space,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn forwarded_space_toggles_playback() {
    let mut h = docked();
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.idle_frame();
    assert!(h.editor.timeline_visible());
    assert!(!h.editor.timeline_playback.is_playing());
    h.editor.ui.dock.forwarded.push(space_press());
    h.idle_frame();
    assert!(
        h.editor.timeline_playback.is_playing(),
        "a Space passed on from a detached window starts playback"
    );
}

#[test]
fn floating_timeline_space_works_with_other_bottom_tab() {
    let mut h = docked();
    dock::apply(
        &mut h.editor,
        vec![Action::Float {
            panel: Panel::Timeline,
            rect: [200.0, 200.0, 700.0, 300.0],
        }],
    );
    h.editor.ui.bottom_tab = crate::BottomTab::Triggers;
    for _ in 0..3 {
        h.idle_frame();
    }
    assert_eq!(
        h.editor.ui.dock.workspace.layout.floating.len(),
        1,
        "the timeline floats"
    );
    assert!(
        h.editor.timeline_visible(),
        "a floating timeline is visible"
    );
    h.editor.ui.dock.forwarded.push(space_press());
    h.idle_frame();
    assert!(h.editor.timeline_playback.is_playing());
}

#[test]
fn timeline_focus_from_its_own_body() {
    let mut h = docked();
    h.editor.ui.timeline.focused = false;
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Timeline)
        .expect("timeline drawn");
    h.click_at(rect.center());
    h.idle_frame();
    assert!(h.editor.ui.timeline.focused, "a click inside takes focus");
    h.click_at(egui::pos2(rect.center().x, rect.min.y - 40.0));
    h.idle_frame();
    assert!(!h.editor.ui.timeline.focused, "a click elsewhere drops it");
}

fn widget_center(h: &TestHarness, label: &str) -> Option<egui::Pos2> {
    h.last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(label))
        .map(|w| w.bounds.center())
}

fn widget_center_in(h: &TestHarness, label: &str, rect: egui::Rect) -> Option<egui::Pos2> {
    h.last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(label) && rect.contains(w.bounds.center()))
        .map(|w| w.bounds.center())
}

/// The one button that folds the bottom panel, in the tab strip over the body `rect`.
fn fold_button(h: &TestHarness, rect: egui::Rect) -> Option<egui::Pos2> {
    let strip = egui::Rect::from_min_max(
        egui::pos2(rect.min.x, rect.min.y - 32.0),
        egui::pos2(rect.max.x, rect.min.y),
    );
    assert!(
        widget_center_in(h, "Collapse bottom panel", rect).is_none(),
        "no second button in the panel"
    );
    widget_center_in(h, "Collapse bottom panel", strip)
}

#[test]
fn m90_t6_collapse_and_expand_bottom_and_side_panels_docked() {
    let mut h = docked();
    let canvas_before = h
        .editor
        .ui
        .dock
        .rect(Panel::Canvas)
        .expect("canvas drawn before collapse");

    // Collapse all three edges via their actual chevron buttons.
    let timeline_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Timeline)
        .expect("timeline drawn before collapse");
    let collapse_bottom =
        fold_button(&h, timeline_rect).expect("Collapse bottom panel button in Timeline");
    h.click_at(collapse_bottom);
    h.idle_frame();

    let collapse_left =
        widget_center(&h, "Collapse Scenes panel").expect("Collapse Scenes panel button");
    h.click_at(collapse_left);
    h.idle_frame();

    let collapse_right =
        widget_center(&h, "Collapse Properties panel").expect("Collapse Properties panel button");
    let reqs = h.click_at_requests(collapse_right);
    let mut all_reqs = reqs;
    all_reqs.extend(h.idle_frame());
    let saved = all_reqs.iter().rev().find_map(|r| match r {
        crate::EditorRequest::SaveLayout(prefs) => Some(prefs.clone()),
        _ => None,
    });
    let saved = saved.expect("collapsing edges emits SaveLayout");
    assert!(saved.collapsed.bottom && saved.collapsed.left && saved.collapsed.right);

    let canvas_after = h
        .editor
        .ui
        .dock
        .rect(Panel::Canvas)
        .expect("canvas drawn after collapse");
    assert!(
        canvas_after.width() > canvas_before.width() + 100.0
            && canvas_after.height() > canvas_before.height() + 100.0,
        "canvas grows when edges collapse: before={canvas_before:?}, after={canvas_after:?}"
    );
    assert!(h.editor.ui.dock.rect(Panel::Slides).is_none());
    assert!(h.editor.ui.dock.rect(Panel::Timeline).is_none());
    assert!(h.editor.ui.dock.inspector_rect().is_none());

    // Bottom one-line bar renders clickable tab chips; clicking "States" expands and activates it.
    let states_chip = h.find_text("States").expect("States chip in collapsed bar");
    h.click_at(states_chip);
    h.idle_frame();
    h.idle_frame();
    assert!(!h.editor.ui.dock.collapsed.bottom);
    assert_eq!(h.editor.ui.bottom_tab, crate::BottomTab::States);
    assert!(dock::is_open(&h.editor, Panel::States));

    // Expanding left and right via the collapsed side rails restores Slides and Inspector panels.
    let expand_left =
        widget_center(&h, "Expand Scenes panel").expect("Expand Scenes panel button on left rail");
    h.click_at(expand_left);
    h.idle_frame();

    let expand_animate = widget_center(&h, "Properties › Animations")
        .expect("Animate inspector button on collapsed right rail");
    h.click_at(expand_animate);
    h.idle_frame();
    h.idle_frame();

    assert!(!h.editor.ui.dock.collapsed.left);
    assert!(!h.editor.ui.dock.collapsed.right);
    assert_eq!(h.editor.ui.properties_tab, crate::PropertiesTab::Animations);

    let canvas_restored = h
        .editor
        .ui
        .dock
        .rect(Panel::Canvas)
        .expect("canvas drawn after expand");
    let slides_restored = h
        .editor
        .ui
        .dock
        .rect(Panel::Slides)
        .expect("Slides panel restored");
    let inspector_restored = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Animate inspector restored");
    let states_restored = h
        .editor
        .ui
        .dock
        .rect(Panel::States)
        .expect("States panel restored");
    assert!(
        slides_restored.max.x <= canvas_restored.min.x + 2.0,
        "Slides stays left of Canvas: slides={slides_restored:?}, canvas={canvas_restored:?}"
    );
    assert!(
        inspector_restored.min.x >= canvas_restored.max.x - 2.0,
        "Inspector stays right of Canvas: inspector={inspector_restored:?}, canvas={canvas_restored:?}"
    );
    assert!(
        states_restored.min.y >= canvas_restored.max.y - 2.0,
        "Bottom panel stays below Canvas: bottom={states_restored:?}, canvas={canvas_restored:?}"
    );
}

#[test]
fn m90_t6_collapse_and_expand_panels_fixed_mode() {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = false;
    h.editor.ui.ribbon.visible = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    let saved_height = h.editor.ui.timeline.panel_height;
    assert!(saved_height > 100.0);
    h.editor.ui.timeline.focused = true;
    assert!(h.editor.timeline_visible());

    let collapse_bottom =
        widget_center(&h, "Collapse bottom panel").expect("Collapse bottom panel in fixed mode");
    h.click_at(collapse_bottom);
    h.idle_frame();

    let collapse_left =
        widget_center(&h, "Collapse Scenes panel").expect("Collapse Scenes panel in fixed mode");
    h.click_at(collapse_left);
    h.idle_frame();

    let collapse_right = widget_center(&h, "Collapse Properties panel")
        .expect("Collapse Properties panel in fixed mode");
    h.click_at(collapse_right);
    h.idle_frame();

    assert!(h.editor.ui.timeline.panel_rect.is_none());
    assert!(
        !h.editor.timeline_visible(),
        "timeline_visible must be false while bottom panel is collapsed in fixed mode"
    );
    assert!(
        !h.editor.ui.timeline.focused,
        "timeline focus must clear while bottom panel is collapsed in fixed mode"
    );
    assert_eq!(
        h.editor.ui.timeline.panel_height, saved_height,
        "saved timeline height is preserved while collapsed"
    );
    assert!(h.find_text("States").is_some(), "bottom bar chip renders");

    let states_chip = h.find_text("States").expect("States chip in fixed mode");
    h.click_at(states_chip);
    h.idle_frame();
    assert!(!h.editor.ui.dock.collapsed.bottom);
    assert_eq!(h.editor.ui.bottom_tab, crate::BottomTab::States);
    assert!(h.editor.ui.timeline.panel_rect.is_some());

    let expand_left =
        widget_center(&h, "Expand Scenes panel").expect("Expand Scenes panel in fixed mode");
    h.click_at(expand_left);
    h.idle_frame();

    let expand_animate =
        widget_center(&h, "Properties › Animations").expect("Animate inspector on right rail");
    h.click_at(expand_animate);
    h.idle_frame();
    assert!(!h.editor.ui.dock.collapsed.left);
    assert!(!h.editor.ui.dock.collapsed.right);
    assert_eq!(h.editor.ui.properties_tab, crate::PropertiesTab::Animations);
}

#[test]
fn m90_t6_collapse_button_in_other_docked_bottom_tabs_and_empty_course() {
    let mut h = docked();

    // Activate States in docked mode and collapse via its own collapse button.
    dock::reveal(&mut h.editor, Panel::States);
    h.idle_frame();
    h.idle_frame();
    let states_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::States)
        .expect("States panel active");
    let collapse_btn =
        fold_button(&h, states_rect).expect("Collapse bottom panel button in States tab");
    h.click_at(collapse_btn);
    h.idle_frame();
    assert!(h.editor.ui.dock.collapsed.bottom);
    assert!(h.editor.ui.dock.rect(Panel::States).is_none());

    // Expand onto Notes via the collapsed bottom bar, then collapse again from Notes.
    let notes_chip = h.find_text("Notes").expect("Notes chip in collapsed bar");
    h.click_at(notes_chip);
    h.idle_frame();
    h.idle_frame();
    let notes_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Notes)
        .expect("Notes panel active");
    let notes_collapse =
        fold_button(&h, notes_rect).expect("Collapse bottom panel button in Notes tab");
    h.click_at(notes_collapse);
    h.idle_frame();
    assert!(h.editor.ui.dock.collapsed.bottom);
    assert!(h.editor.ui.dock.rect(Panel::Notes).is_none());

    // Empty course (no slides) still shows the collapse button in Timeline.
    let mut empty_course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    empty_course.scenes.clear();
    let mut h_empty = TestHarness::new_with_size(empty_course, (1600.0, 900.0));
    h_empty.editor.ui.dock.enabled = true;
    for _ in 0..3 {
        h_empty.idle_frame();
    }
    let tl_rect = h_empty
        .editor
        .ui
        .dock
        .rect(Panel::Timeline)
        .expect("Timeline drawn on empty course");
    let empty_collapse =
        fold_button(&h_empty, tl_rect).expect("Collapse bottom panel button on empty course");
    h_empty.click_at(empty_collapse);
    h_empty.idle_frame();
    assert!(h_empty.editor.ui.dock.collapsed.bottom);
    assert!(h_empty.editor.ui.dock.rect(Panel::Timeline).is_none());
}

#[test]
fn m90_t6_collapsed_state_stays_in_sync_across_mode_toggle_and_prefs_fallback() {
    let mut h = docked();
    h.editor.ui.dock.enabled = false;
    h.idle_frame();

    // Collapse Bottom in fixed mode, then switch to docked mode: workspace must match.
    dock::set_edge_collapsed(&mut h.editor, dock::CollapseEdge::Bottom, true);
    h.editor.ui.dock.enabled = true;
    h.idle_frame();
    assert!(h.editor.ui.dock.collapsed.bottom);
    assert!(
        h.editor.ui.dock.rect(Panel::Timeline).is_none(),
        "Timeline must stay hidden after collapsing in fixed mode and toggling docked on"
    );

    // Switch back to fixed mode, expand Bottom, then switch back to docked mode: must restore.
    h.editor.ui.dock.enabled = false;
    h.idle_frame();
    dock::set_edge_collapsed(&mut h.editor, dock::CollapseEdge::Bottom, false);
    h.editor.ui.dock.enabled = true;
    h.idle_frame();
    assert!(!h.editor.ui.dock.collapsed.bottom);
    assert!(
        h.editor.ui.dock.rect(Panel::Timeline).is_some(),
        "Timeline must restore after expanding in fixed mode and toggling docked on"
    );

    // Loading prefs with workspace=None (default fallback) and collapsed edges reconciles cleanly.
    let prefs = dock::LayoutPrefs {
        docked: true,
        workspace: None,
        collapsed: dock::CollapsedEdges {
            bottom: true,
            left: true,
            right: false,
        },
        ..dock::LayoutPrefs::default()
    };
    h.editor.set_layout_prefs(&prefs);
    let reqs = h.idle_frame();
    assert!(h.editor.ui.dock.rect(Panel::Timeline).is_none());
    assert!(h.editor.ui.dock.rect(Panel::Slides).is_none());
    assert!(h.editor.ui.dock.inspector_rect().is_some());
    assert!(
        !reqs
            .iter()
            .any(|r| matches!(r, crate::EditorRequest::SaveLayout(_))),
        "reconciling on set_layout_prefs must not emit a spurious SaveLayout"
    );
}

#[test]
fn m90_t6_scenes_collapse_button_pinned_after_scroll_and_in_master_view() {
    let mut session = coursecraft_engine::Session::blank("Many Slides");
    let scene_id = session.course.scenes[0].id.clone();
    for i in 2..=12 {
        session
            .execute(
                "slide.add",
                &serde_json::json!({ "scene": scene_id, "title": format!("Slide {i}") }),
            )
            .expect("slide.add");
    }
    let mut h = TestHarness::new_with_size(session.course, (1600.0, 700.0));
    h.editor.ui.dock.enabled = true;
    for _ in 0..3 {
        h.idle_frame();
    }

    // Scroll the Scenes list down so scene 0's header scrolls off-screen.
    let left_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Slides)
        .expect("Slides panel drawn");
    for _ in 0..8 {
        h.scroll_over(left_rect.center(), -200.0);
    }
    assert!(
        h.editor.ui.slides_scroll_y > 50.0,
        "expected Scenes list to scroll down, got {}",
        h.editor.ui.slides_scroll_y
    );

    let collapse_left = widget_center_in(&h, "Collapse Scenes panel", left_rect)
        .expect("Collapse Scenes panel button stays pinned after scrolling");
    h.click_at(collapse_left);
    h.idle_frame();
    assert!(h.editor.ui.dock.collapsed.left);
    assert!(h.editor.ui.dock.rect(Panel::Slides).is_none());

    // Expand Left, enter Master View, and verify the collapse button is still present.
    dock::set_edge_collapsed(&mut h.editor, dock::CollapseEdge::Left, false);
    h.editor.enter_master_view();
    h.idle_frame();
    h.idle_frame();
    let master_left = h
        .editor
        .ui
        .dock
        .rect(Panel::Slides)
        .expect("Slides panel drawn in Master View");
    let master_collapse = widget_center_in(&h, "Collapse Scenes panel", master_left)
        .expect("Collapse Scenes panel button in Master View");
    h.click_at(master_collapse);
    h.idle_frame();
    assert!(h.editor.ui.dock.collapsed.left);

    // Collapsing Bottom in Master View hides the Layers chip (masters have no layers).
    dock::set_edge_collapsed(&mut h.editor, dock::CollapseEdge::Bottom, true);
    h.idle_frame();
    assert!(
        h.find_text("Layers").is_none(),
        "Layers chip must be hidden in collapsed bottom bar while in Master View"
    );
}
