//! The scoped dock layout (`docs/ui/panels.md`): Properties and Triggers as tabs
//! over Slide Layers in the right column, Timeline, States and Notes along the
//! bottom, Variables and Question opened beside Triggers, Grid and Guides and AI as tools.

use crate::BottomTab;
use crate::dock::{self, Panel};
use crate::panels::{self, Family};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn harness(docked: bool) -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = docked;
    h.editor.ui.ribbon.visible = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

/// The panels sharing a tab group with `panel`.
fn group_of(h: &TestHarness, panel: Panel) -> Vec<Panel> {
    let value = serde_json::to_value(&h.editor.ui.dock.workspace.layout).expect("serializes");
    let id = serde_json::to_value(panel).expect("id");
    let mut found = Vec::new();
    fn walk(v: &serde_json::Value, id: &serde_json::Value, found: &mut Vec<Panel>) {
        match v {
            serde_json::Value::Object(map) => {
                if let Some(serde_json::Value::Array(panels)) = map.get("panels")
                    && panels.contains(id)
                {
                    found.extend(
                        panels
                            .iter()
                            .filter_map(|p| serde_json::from_value::<Panel>(p.clone()).ok()),
                    );
                }
                map.values().for_each(|v| walk(v, id, found));
            }
            serde_json::Value::Array(items) => items.iter().for_each(|v| walk(v, id, found)),
            _ => {}
        }
    }
    walk(&value, &id, &mut found);
    found
}

#[test]
fn default_layout_right_column_is_tabs_over_layers() {
    let h = harness(true);
    assert_eq!(
        group_of(&h, Panel::Triggers),
        vec![Panel::Properties, Panel::Triggers]
    );
    let layers = h.editor.ui.dock.rect(Panel::Layers).expect("drawn");
    let canvas = h.editor.ui.dock.rect(Panel::Canvas).expect("drawn");
    let format = h
        .editor
        .ui
        .dock
        .inspector_rect()
        .expect("an inspector is drawn");
    assert!(layers.min.x >= canvas.max.x, "right of the canvas");
    assert!(layers.min.y >= format.max.y, "below the inspectors");
}

#[test]
fn default_bottom_group_is_timeline_states_notes() {
    let h = harness(true);
    assert_eq!(
        group_of(&h, Panel::Timeline),
        vec![Panel::Timeline, Panel::States, Panel::Notes]
    );
}

#[test]
fn variables_and_question_closed_by_default_open_beside_triggers() {
    let mut h = harness(true);
    assert!(!dock::is_open(&h.editor, Panel::Variables));
    assert!(!dock::is_open(&h.editor, Panel::Question));
    panels::open_at(&mut h.editor, Panel::Variables, None);
    frames(&mut h, 2);
    assert!(group_of(&h, Panel::Variables).contains(&Panel::Triggers));
}

#[test]
fn bottom_tab_request_for_triggers_reveals_right_column() {
    let mut h = harness(true);
    let before = group_of(&h, Panel::Timeline);
    dock::request_bottom_tab(&mut h.editor, BottomTab::Triggers);
    frames(&mut h, 2);
    assert!(dock::is_open(&h.editor, Panel::Triggers));
    assert!(h.editor.ui.dock.rect(Panel::Triggers).is_some(), "active");
    assert_eq!(group_of(&h, Panel::Timeline), before);
}

#[test]
fn docking_off_keeps_triggers_as_bottom_tab() {
    let mut h = harness(false);
    assert_eq!(Panel::Triggers.bottom_tab(false), Some(BottomTab::Triggers));
    assert_eq!(Panel::Triggers.bottom_tab(true), None);
    assert_eq!(Panel::Variables.bottom_tab(true), None);
    assert_eq!(Panel::Question.bottom_tab(true), None);
    assert_eq!(Panel::Timeline.bottom_tab(true), Some(BottomTab::Timeline));
    assert_eq!(Panel::States.bottom_tab(true), Some(BottomTab::States));
    let bottom = h
        .editor
        .ui
        .timeline
        .panel_rect
        .expect("the fixed bottom area is drawn");
    assert!(h.find_text_in("Triggers", bottom).is_some());
}

#[test]
fn grid_and_ai_are_tools_family() {
    assert_eq!(panels::family(Panel::GridGuides), Family::Tools);
    assert_eq!(panels::family(Panel::Ai), Family::Tools);
    assert_eq!(Family::Tools.label(), "Tools");
}

#[test]
fn triggers_request_re_expands_a_collapsed_right_edge() {
    let mut h = harness(true);
    dock::set_edge_collapsed(&mut h.editor, dock::CollapseEdge::Right, true);
    frames(&mut h, 2);
    assert!(!dock::is_open(&h.editor, Panel::Triggers));
    dock::request_bottom_tab(&mut h.editor, BottomTab::Triggers);
    frames(&mut h, 2);
    assert!(!h.editor.ui.dock.collapsed.right, "the right edge expands");
    assert!(dock::is_open(&h.editor, Panel::Triggers));
    assert!(h.editor.ui.dock.rect(Panel::Triggers).is_some());
    assert!(
        !dock::is_open(&h.editor, Panel::Variables),
        "Variables stays closed"
    );
}

#[test]
fn docking_off_triggers_request_expands_a_collapsed_bottom_area() {
    let mut h = harness(false);
    dock::set_edge_collapsed(&mut h.editor, dock::CollapseEdge::Bottom, true);
    frames(&mut h, 2);
    assert!(h.editor.ui.dock.collapsed.bottom);
    dock::request_bottom_tab(&mut h.editor, BottomTab::Triggers);
    frames(&mut h, 3);
    assert!(
        !h.editor.ui.dock.collapsed.bottom,
        "the bottom area expands"
    );
    assert_eq!(h.editor.ui.bottom_tab, BottomTab::Triggers);
    let bottom = h
        .editor
        .ui
        .timeline
        .panel_rect
        .expect("the fixed bottom area is drawn");
    assert!(
        h.find_text_in("Triggers", bottom).is_some(),
        "Triggers shown"
    );
}

#[test]
fn docking_off_properties_launcher_expands_a_collapsed_right_edge() {
    let mut h = harness(false);
    dock::set_edge_collapsed(&mut h.editor, dock::CollapseEdge::Right, true);
    frames(&mut h, 2);
    assert!(h.editor.ui.dock.collapsed.right);
    panels::open_at(
        &mut h.editor,
        Panel::Properties,
        Some(panels::Section::SlideBackground),
    );
    frames(&mut h, 3);
    assert!(!h.editor.ui.dock.collapsed.right, "the right edge expands");
    assert_eq!(h.editor.ui.properties_tab, crate::PropertiesTab::Slide);
}
