//! Settings panels (`docs/ui/panels.md`): launchers, the Text panel, opening by
//! itself for the work in hand, and saved layouts that survive new panels.

use crate::dock::{self, Panel};
use crate::panels::{self, Family, Section};
use crate::ribbon::spec::{self, Action, UiAction};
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

fn select_title(h: &mut TestHarness) {
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some("title".into());
    h.idle_frame();
}

fn start_editing_title(h: &mut TestHarness) {
    select_title(h);
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: "title".into(),
        buffer: "Welcome".into(),
        original: "Welcome".into(),
        is_button: false,
        is_shape: false,
        cell: None,
        just_entered: true,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: 0,
        state_name: None,
        extra_id: None,
    });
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
fn every_panel_has_a_family_and_settings_panels_have_sections() {
    for panel in Panel::ALL {
        let sections = panels::sections(panel);
        match panels::family(panel) {
            Family::Settings | Family::Tools => {
                assert!(!sections.is_empty(), "{panel:?} has sections");
                for section in sections {
                    assert_eq!(section.panel(), panel, "{section:?} belongs to {panel:?}");
                }
            }
            Family::Inspectors => {
                assert!(!sections.is_empty(), "{panel:?} has sections");
                for section in sections {
                    assert_eq!(section.panel(), panel, "{section:?} belongs to {panel:?}");
                    assert!(section.tab().is_some(), "{section:?} is drawn in a tab");
                }
            }
            Family::Workspace => {
                assert!(sections.is_empty(), "{panel:?} has no sections");
            }
        }
    }
}

#[test]
fn every_launcher_opens_a_panel_or_says_why_not() {
    let mut launchers = 0;
    for tab in spec::TABS
        .iter()
        .chain(spec::CONTEXT_TABS.iter().map(|c| &c.tab))
    {
        for group in tab
            .groups
            .iter()
            .chain(tab.map_groups.unwrap_or(&[]).iter())
        {
            let Some(action) = group.launcher else {
                continue;
            };
            launchers += 1;
            match action {
                Action::Ui(UiAction::PanelAt(panel, section)) => {
                    if let Some(section) = section {
                        assert!(
                            panels::sections(panel).contains(&section),
                            "{}: {section:?} is a section of {panel:?}",
                            group.id
                        );
                    }
                }
                Action::NotYet(_) | Action::NotPlanned(_) => {}
                other => panic!("{}: a launcher opens a panel, not {other:?}", group.id),
            }
        }
    }
    assert!(launchers >= 5, "the launchers are all checked: {launchers}");
}

#[test]
fn font_and_paragraph_launchers_open_the_text_panel_at_their_section() {
    let home = spec::tab("home").expect("home tab");
    let launcher = |id: &str| {
        home.groups
            .iter()
            .find(|g| g.id == id)
            .and_then(|g| g.launcher)
    };
    assert_eq!(
        launcher("font"),
        Some(Action::Ui(UiAction::PanelAt(
            Panel::Text,
            Some(Section::Font)
        )))
    );
    assert_eq!(
        launcher("paragraph"),
        Some(Action::Ui(UiAction::PanelAt(
            Panel::Text,
            Some(Section::Paragraph)
        )))
    );
}

#[test]
fn a_launcher_opens_the_text_panel_beside_the_inspectors_and_scrolls_to_its_section() {
    let mut h = harness(true);
    assert!(
        !dock::is_open(&h.editor, Panel::Text),
        "not in the default layout"
    );
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::Paragraph));
    assert_eq!(h.editor.ui.panels.focus, Some(Section::Paragraph));
    frames(&mut h, 2);
    assert!(dock::is_open(&h.editor, Panel::Text));
    assert!(
        h.editor.ui.dock.rect(Panel::Text).is_some(),
        "drawn in front"
    );
    assert!(
        group_of(&h, Panel::Text).contains(&Panel::Properties),
        "a tab of the inspectors' group: {:?}",
        group_of(&h, Panel::Text)
    );
    assert_eq!(h.editor.ui.panels.focus, None, "scrolled to, once");
}

#[test]
fn a_launcher_never_closes_its_panel() {
    let mut h = harness(true);
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::Font));
    frames(&mut h, 2);
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::Font));
    frames(&mut h, 2);
    assert!(dock::is_open(&h.editor, Panel::Text));
}

#[test]
fn the_text_panel_closes_and_comes_back_from_view_panels() {
    let mut h = harness(true);
    panels::open_at(&mut h.editor, Panel::Text, None);
    frames(&mut h, 1);
    panels::close(&mut h.editor, Panel::Text);
    frames(&mut h, 1);
    assert!(!dock::is_open(&h.editor, Panel::Text));
    let view = spec::tab("view").expect("view tab");
    let toggle = view
        .groups
        .iter()
        .flat_map(|g| g.items.iter())
        .any(|item| item.action == Action::Ui(UiAction::Panel(Panel::Text)));
    assert!(toggle, "View › Panels lists Text");
    crate::panels::open_at(&mut h.editor, Panel::Text, None);
    frames(&mut h, 1);
    assert!(dock::is_open(&h.editor, Panel::Text));
}

#[test]
fn editing_text_opens_the_text_panel_by_itself() {
    let mut h = harness(true);
    start_editing_title(&mut h);
    frames(&mut h, 3);
    assert!(dock::is_open(&h.editor, Panel::Text));
    assert!(h.editor.ui.dock.rect(Panel::Text).is_some(), "in front");
}

#[test]
fn a_text_panel_closed_while_editing_stays_closed() {
    let mut h = harness(true);
    start_editing_title(&mut h);
    frames(&mut h, 3);
    panels::close(&mut h.editor, Panel::Text);
    frames(&mut h, 3);
    assert!(
        !dock::is_open(&h.editor, Panel::Text),
        "only the start of the work opens it"
    );
}

#[test]
fn with_docking_off_a_launcher_floats_the_text_panel_and_editing_does_not() {
    let mut h = harness(false);
    start_editing_title(&mut h);
    frames(&mut h, 3);
    assert!(
        h.editor.ui.panels.floating.is_empty(),
        "no window over the canvas being edited"
    );
    h.editor.ui.inline_edit = None;
    frames(&mut h, 1);
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::TextBox));
    frames(&mut h, 3);
    assert_eq!(h.editor.ui.panels.floating, vec![Panel::Text], "one window");
    assert!(h.find_text("Columns").is_some(), "the panel is drawn");
    panels::close(&mut h.editor, Panel::Text);
    assert!(h.editor.ui.panels.floating.is_empty(), "closes");
}

#[test]
fn the_text_panel_holds_the_text_controls_and_the_ones_only_it_has() {
    let mut h = harness(true);
    select_title(&mut h);
    for (section, labels) in [
        (Section::Font, &["Caps", "Highlight"][..]),
        (
            Section::Paragraph,
            &["Space before", "Space after", "Tab stops"][..],
        ),
        (Section::TextBox, &["Text Box", "Columns"][..]),
    ] {
        panels::open_at(&mut h.editor, Panel::Text, Some(section));
        frames(&mut h, 3);
        for label in labels {
            assert!(h.find_text(label).is_some(), "{label} shown at {section:?}");
        }
    }
}

#[test]
fn with_nothing_to_edit_the_text_panel_says_what_to_select() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    panels::open_at(&mut h.editor, Panel::Text, None);
    frames(&mut h, 3);
    assert!(
        h.find_text("Select a text box, button, or shape that holds text, to change its text.")
            .is_some()
    );
    assert!(
        h.find_text("Columns").is_some(),
        "settings still drawn, disabled"
    );
}

#[test]
fn a_layout_saved_before_a_panel_existed_loads_unchanged() {
    let mut h = harness(true);
    dock::set_open(&mut h.editor, Panel::Slides, false);
    let saved = serde_json::to_value(&h.editor.ui.dock.workspace).expect("serializes");
    let loaded = dock::load_workspace(Some(&saved));
    assert!(
        !loaded.layout.contains(&Panel::Slides),
        "kept the user's layout"
    );
    assert!(
        !loaded.layout.contains(&Panel::Text),
        "settings panels open on demand"
    );
}

#[test]
fn a_layout_naming_a_panel_this_build_does_not_know_still_loads() {
    let mut h = harness(true);
    dock::set_open(&mut h.editor, Panel::Slides, false);
    panels::open_at(&mut h.editor, Panel::Text, None);
    let shown = serde_json::to_value(&h.editor.ui.dock.workspace).expect("serializes");
    panels::close(&mut h.editor, Panel::Text);
    let hidden = serde_json::to_value(&h.editor.ui.dock.workspace).expect("serializes");
    for saved in [shown, hidden] {
        let text = saved.to_string().replace("\"text\"", "\"future_panel\"");
        let value: serde_json::Value = serde_json::from_str(&text).expect("still JSON");
        let loaded = dock::load_workspace(Some(&value));
        assert_eq!(loaded.validate(), Ok(()));
        assert!(
            !loaded.layout.contains(&Panel::Slides),
            "not reset to the default: {value}"
        );
        assert!(loaded.layout.contains(&Panel::Properties));
    }
}

#[test]
fn the_bottom_tabs_are_dock_panels_tabbed_with_the_timeline() {
    let h = harness(true);
    let group = group_of(&h, Panel::Timeline);
    let mut expected = Panel::BOTTOM.to_vec();
    expected.push(Panel::Notes);
    assert_eq!(group, expected, "one tab group: {group:?}");
    for panel in Panel::BOTTOM {
        assert_eq!(panels::family(panel), Family::Workspace, "{panel:?}");
    }
    assert!(
        !h.editor.ui.timeline.tab_rects.contains_key("Triggers"),
        "the timeline header has no tab strip of its own"
    );
}

#[test]
fn asking_for_a_bottom_tab_brings_its_panel_forward() {
    let mut h = harness(true);
    h.editor.ui.bottom_tab = crate::BottomTab::Triggers;
    frames(&mut h, 2);
    assert!(h.editor.ui.dock.rect(Panel::Triggers).is_some(), "in front");
    assert!(
        h.editor.ui.dock.rect(Panel::Timeline).is_some(),
        "the right column is a group of its own"
    );
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    frames(&mut h, 2);
    assert!(h.editor.ui.dock.rect(Panel::States).is_some(), "in front");
    assert!(
        h.editor.ui.dock.rect(Panel::Timeline).is_none(),
        "same group"
    );
    dock::set_open(&mut h.editor, Panel::Variables, false);
    h.editor.ui.bottom_tab = crate::BottomTab::Variables;
    frames(&mut h, 2);
    assert!(dock::is_open(&h.editor, Panel::Variables), "reopened");
    assert!(h.editor.ui.dock.rect(Panel::Variables).is_some());
    assert!(
        group_of(&h, Panel::Variables).contains(&Panel::Triggers),
        "beside Triggers"
    );
}

#[test]
fn in_master_view_the_triggers_panel_works_and_the_question_panel_says_why_it_is_empty() {
    let mut h = harness(true);
    h.editor.ui.master_view = true;
    h.editor.ui.bottom_tab = crate::BottomTab::Triggers;
    frames(&mut h, 2);
    assert!(h.find_text("Slide masters have no triggers.").is_none());
    h.editor.ui.bottom_tab = crate::BottomTab::Question;
    frames(&mut h, 2);
    assert!(h.find_text("Slide masters have no question.").is_some());
}

#[test]
fn a_layout_saved_with_the_old_bottom_tab_strip_gains_the_new_panels() {
    let h = harness(true);
    let mut saved = serde_json::to_value(&h.editor.ui.dock.workspace).expect("serializes");
    let text = saved
        .to_string()
        .replace(r#""timeline","states","notes""#, r#""timeline""#);
    assert_ne!(text, saved.to_string(), "the group was found");
    saved = serde_json::from_str(&text).expect("still JSON");
    let loaded = dock::load_workspace(Some(&saved));
    for panel in Panel::BOTTOM {
        assert!(loaded.layout.contains(&panel), "{panel:?} added");
    }
}

#[test]
fn slide_layers_is_a_panel_of_its_own_beside_the_timeline() {
    let mut h = harness(true);
    frames(&mut h, 2);
    assert_eq!(group_of(&h, Panel::Layers), vec![Panel::Layers]);
    assert_eq!(panels::family(Panel::Layers), Family::Workspace);
    let layers = h.editor.ui.dock.rect(Panel::Layers).expect("drawn");
    let timeline = h.editor.ui.dock.rect(Panel::Timeline).expect("drawn");
    assert!(
        layers.min.x >= timeline.max.x,
        "to the right of the timeline"
    );
    // Closed, the timeline does not draw its own copy.
    dock::set_open(&mut h.editor, Panel::Layers, false);
    frames(&mut h, 2);
    assert!(h.editor.ui.dock.rect(Panel::Layers).is_none());
}

#[test]
fn the_notes_panel_edits_the_slides_notes_and_the_slide_inspector_leaves_them_to_it() {
    let mut h = harness(true);
    dock::reveal(&mut h.editor, Panel::Notes);
    frames(&mut h, 2);
    let rect = h.editor.ui.dock.rect(Panel::Notes).expect("drawn");
    h.click_at(rect.center());
    h.type_text("Say hello");
    // Commit by clicking away, on the canvas.
    let canvas = h.editor.ui.dock.rect(Panel::Canvas).expect("canvas");
    h.click_at(canvas.left_top() + egui::vec2(4.0, 4.0));
    frames(&mut h, 2);
    let slide = h.editor.selection.slide.clone();
    let notes = h
        .editor
        .session
        .course
        .slide(&slide)
        .map(|s| s.notes.clone())
        .unwrap_or_default();
    assert!(notes.contains("Say hello"), "notes: {notes:?}");
    h.editor.ui.properties_tab = crate::PropertiesTab::Slide;
    frames(&mut h, 2);
    let inspector = h.editor.ui.dock.rect(Panel::Properties).expect("drawn");
    assert!(
        h.find_text_in("Narrate…", inspector).is_none(),
        "the Slide inspector leaves the notes to the Notes panel"
    );
}

#[test]
fn a_layout_saved_before_layers_and_notes_gains_them() {
    let h = harness(true);
    let saved = serde_json::to_value(&h.editor.ui.dock.workspace).expect("serializes");
    let text = saved
        .to_string()
        .replace(r#","notes""#, "")
        .replace(r#""layers""#, r#""future_panel""#);
    let value: serde_json::Value = serde_json::from_str(&text).expect("still JSON");
    let loaded = dock::load_workspace(Some(&value));
    assert_eq!(loaded.validate(), Ok(()));
    assert!(loaded.layout.contains(&Panel::Notes), "Notes added");
    assert!(loaded.layout.contains(&Panel::Layers), "Layers added");
}

#[test]
fn view_show_launcher_opens_grid_and_guides_and_its_settings_undo() {
    let mut h = harness(true);
    let launcher = crate::ribbon::spec::tab("view")
        .and_then(|t| t.groups.iter().find(|g| g.id == "view.show"))
        .and_then(|g| g.launcher);
    assert_eq!(
        launcher,
        Some(crate::ribbon::spec::Action::Ui(
            crate::ribbon::spec::UiAction::PanelAt(Panel::GridGuides, Some(panels::Section::Grid))
        ))
    );
    panels::open_at(
        &mut h.editor,
        Panel::GridGuides,
        Some(panels::Section::Grid),
    );
    frames(&mut h, 3);
    assert!(dock::is_open(&h.editor, Panel::GridGuides));
    assert_eq!(panels::family(Panel::GridGuides), Family::Tools);
    let rect = h.editor.ui.dock.rect(Panel::GridGuides).expect("drawn");
    let show = h.find_text_in("Show grid", rect).expect("Show grid");
    h.click_at(show);
    frames(&mut h, 1);
    assert!(h.editor.session.course.editor.show_grid);
    let add = h
        .find_text_in("Add vertical guide", rect)
        .expect("Add vertical guide");
    h.click_at(add);
    frames(&mut h, 2);
    assert_eq!(h.editor.session.course.editor.guides.len(), 1);
    let remove_icon = coursecraft_render::Icon::X.codepoint().to_string();
    let remove = h.find_text_in(&remove_icon, rect).expect("the guide's ×");
    h.click_at(remove);
    frames(&mut h, 2);
    assert!(h.editor.session.course.editor.guides.is_empty());
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course.editor.guides.len(), 1, "undone");
}

fn shape_harness() -> TestHarness {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "panels-shape",
        "title": "Shape panels",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "sh1",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                    "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
                }]
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("sh1".into());
    frames(&mut h, 3);
    h
}

fn shape(h: &TestHarness) -> coursecraft_course::Object {
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    slide.object("sh1").expect("shape").0.clone()
}

#[test]
fn size_and_position_sets_the_frame_with_the_aspect_locked_and_flips() {
    let mut h = shape_harness();
    h.inspectors_take_the_right_column();
    let spec = crate::ribbon::spec::tab("animations")
        .and_then(|t| t.groups.iter().find(|g| g.id == "animations.size"))
        .expect("group");
    let opens = crate::ribbon::spec::Action::Ui(crate::ribbon::spec::UiAction::PanelAt(
        Panel::Properties,
        Some(panels::Section::ObjectSize),
    ));
    assert_eq!(spec.launcher, Some(opens));
    assert_eq!(spec.items[0].action, opens);
    panels::open_at(
        &mut h.editor,
        Panel::Properties,
        Some(panels::Section::ObjectSize),
    );
    frames(&mut h, 3);
    let rect = h.editor.ui.dock.rect(Panel::Properties).expect("drawn");
    let lock = h.scroll_right_panel_to("Lock aspect ratio").expect("lock");
    h.click_at(lock);
    h.scroll_right_panel_to("Position").expect("position");
    let width = h
        .find_text_containing("200")
        .filter(|p| rect.contains(*p))
        .expect("the width field");
    h.set_field(width, "400");
    frames(&mut h, 2);
    let frame = shape(&h).frame;
    assert!((frame.w - 400.0).abs() < 0.01, "{frame:?}");
    assert!((frame.h - 240.0).abs() < 0.01, "height follows: {frame:?}");
    h.scroll_right_panel_to("Flip").expect("flip row");
    let flip = h
        .last_widgets
        .iter()
        .find(|n| n.label.as_deref() == Some("Flip horizontal"))
        .map(|n| n.bounds.center())
        .expect("flip");
    h.click_at(flip);
    frames(&mut h, 2);
    assert!(shape(&h).flip_h);
    let locked = h.scroll_right_panel_to("Lock").expect("lock");
    h.click_at(locked);
    frames(&mut h, 2);
    assert!(shape(&h).locked);
}

#[test]
fn shape_style_opens_from_drawing_and_edits_the_shapes_outline() {
    let mut h = shape_harness();
    let drawing = crate::ribbon::spec::tab("home")
        .and_then(|t| t.groups.iter().find(|g| g.id == "drawing"))
        .expect("group");
    assert_eq!(
        drawing.launcher,
        Some(crate::ribbon::spec::Action::Ui(
            crate::ribbon::spec::UiAction::PanelAt(Panel::ShapeStyle, Some(panels::Section::Fill))
        ))
    );
    panels::open_at(
        &mut h.editor,
        Panel::ShapeStyle,
        Some(panels::Section::Fill),
    );
    frames(&mut h, 3);
    let rect = h.editor.ui.dock.rect(Panel::ShapeStyle).expect("drawn");
    for heading in ["Fill", "Outline", "Effects"] {
        assert!(h.find_text_in(heading, rect).is_some(), "{heading}");
    }
    assert!(!matches!(
        shape(&h).kind,
        coursecraft_course::ObjectKind::Shape {
            outline: Some(_),
            ..
        }
    ));
    // The Outline row's checkbox sits to the right of its label.
    let outline = h.find_text_in("Outline", rect).expect("Outline");
    let rows = h.find_texts("Outline");
    let label = rows
        .into_iter()
        .find(|p| rect.contains(*p) && p.y > outline.y + 1.0)
        .expect("the Outline row under its heading");
    let checkbox = egui::pos2(label.x + crate::properties::LABEL_COL_WIDTH + 4.0, label.y);
    h.click_at(checkbox);
    frames(&mut h, 2);
    assert!(
        matches!(
            shape(&h).kind,
            coursecraft_course::ObjectKind::Shape {
                outline: Some(_),
                ..
            }
        ),
        "outline switched on"
    );
}

#[test]
fn the_timeline_can_take_the_whole_width_at_the_bottom() {
    use craft_ui::docking::{Action as DockAction, Placement, Zone};
    let mut h = harness(true);
    let slides = h.editor.ui.dock.rect(Panel::Slides).expect("slides drawn");
    let inspector = h
        .editor
        .ui
        .dock
        .rects
        .iter()
        .find(|(p, _)| *p == Panel::Properties)
        .map(|(_, r)| *r)
        .expect("inspector drawn");
    // What a drop on the window's bottom edge band asks for.
    dock::apply(
        &mut h.editor,
        vec![DockAction::Move {
            panel: Panel::Timeline,
            anchor: Panel::Slides,
            placement: Placement::Edge(Zone::Bottom),
        }],
    );
    frames(&mut h, 3);
    let timeline = h
        .editor
        .ui
        .dock
        .rect(Panel::Timeline)
        .expect("timeline drawn");
    assert!(
        timeline.left() <= slides.left() + 1.0 && timeline.right() >= inspector.right() - 1.0,
        "the timeline spans the window: {timeline:?}, slides {slides:?}, inspector {inspector:?}"
    );
    let slides_now = h.editor.ui.dock.rect(Panel::Slides).expect("slides drawn");
    assert!(
        slides_now.bottom() <= timeline.top() + 1.0,
        "the slides end above it: {slides_now:?}"
    );
}

#[test]
fn a_layout_saved_with_dock_columns_loads_as_plain_splits() {
    use craft_ui::docking::{Column, Group, Layout, Node, Side, Workspace};
    use craft_ui::layout::{SplitAxis, SplitSize};
    let old = Layout {
        root: Some(Node::Split {
            axis: SplitAxis::Horizontal,
            size: SplitSize::FixedFirst(220.0),
            first: Box::new(Node::Dock {
                side: Side::Start,
                columns: vec![Column::new(vec![Group::new(vec![Panel::Slides], 0)], 220.0)],
            }),
            second: Box::new(Node::Split {
                axis: SplitAxis::Horizontal,
                size: SplitSize::FixedSecond(300.0),
                first: Box::new(Node::Tabs {
                    panels: vec![Panel::Canvas],
                    active: 0,
                }),
                second: Box::new(Node::Dock {
                    side: Side::End,
                    columns: vec![Column::new(
                        vec![
                            Group::new(Panel::INSPECTORS.to_vec(), 0),
                            Group::new(vec![Panel::Timeline], 0),
                        ],
                        300.0,
                    )],
                }),
            }),
        }),
        floating: Vec::new(),
    };
    old.validate().expect("the old layout is valid");
    let saved = serde_json::to_value(Workspace::new(old)).expect("serializes");
    let loaded = dock::load_workspace(Some(&saved));
    loaded
        .layout
        .validate()
        .expect("the converted layout is valid");
    assert!(loaded.layout.contains(&Panel::Slides));
    assert!(loaded.layout.contains(&Panel::Timeline));
    let text = serde_json::to_string(&loaded.layout).expect("serializes");
    assert!(!text.contains("\"Dock\""), "no dock columns left: {text}");
}

#[test]
fn dragging_the_timeline_tab_to_the_bottom_edge_spans_the_window() {
    let mut h = harness(true);
    let slides = h.editor.ui.dock.rect(Panel::Slides).expect("slides drawn");
    let bottom = h
        .editor
        .ui
        .dock
        .rects
        .iter()
        .map(|(_, r)| r.bottom())
        .fold(f32::MIN, f32::max);
    let timeline_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Timeline)
        .expect("timeline drawn");
    let tab = h
        .find_texts("Timeline")
        .into_iter()
        .filter(|p| p.y < timeline_rect.top() && p.y > timeline_rect.top() - 40.0)
        .min_by(|a, b| a.x.total_cmp(&b.x))
        .expect("the Timeline tab");
    let target = egui::pos2(slides.center().x + 60.0, bottom - 2.0);
    h.drag_by(tab, target - tab, 12, egui::Modifiers::NONE);
    frames(&mut h, 3);
    let timeline = h
        .editor
        .ui
        .dock
        .rect(Panel::Timeline)
        .expect("timeline drawn");
    assert!(
        timeline.left() <= slides.left() + 1.0,
        "the timeline starts at the window's left edge: {timeline:?}, slides were {slides:?}"
    );
}

#[test]
fn point_text_wrap_from_text_panel_and_ribbon_converts_to_area_text() {
    use coursecraft_course::ObjectKind;

    let json = serde_json::json!({
        "schema_version": 1,
        "id": "pt-panel",
        "title": "Point text panel",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "pt1",
                    "kind": {
                        "type": "text",
                        "text": "Headline",
                        "point_text": true,
                        "style": { "wrap": false }
                    },
                    "frame": { "x": 120, "y": 100, "w": 110, "h": 34 }
                }]
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (1800.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("pt1".into());
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::TextBox));
    frames(&mut h, 3);

    let text_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Text)
        .expect("Text panel drawn");
    let wrap_pos = h
        .find_text_in("Wrap text", text_rect)
        .expect("Wrap text checkbox in Text panel › Text Box");

    // Verify pseudo-locale translation on Text panel and ribbon Wrap Text.
    h.editor.set_language("pseudo");
    frames(&mut h, 2);
    assert!(h.find_text_in("⟦Wrap text⟧", text_rect).is_some());
    assert!(
        h.find_text_in("⟦Wrap Text⟧", h.editor.ui.ribbon.rect)
            .is_some()
    );
    h.editor.set_language("en");
    frames(&mut h, 2);

    // 1. Turning Wrap text on in the Text panel converts point text to area text.
    h.click_at(wrap_pos);
    frames(&mut h, 2);
    let is_point_and_wrap = |h: &TestHarness| {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("pt1").expect("pt1").0.kind {
            ObjectKind::Text {
                point_text, style, ..
            } => (*point_text, style.wrap),
            other => panic!("expected text, got {other:?}"),
        }
    };
    assert_eq!(
        is_point_and_wrap(&h),
        (false, true),
        "Text panel Wrap text must convert point text to area text"
    );

    // 1-step undo restores point text.
    h.editor.run("edit.undo", serde_json::json!({}));
    frames(&mut h, 2);
    assert_eq!(is_point_and_wrap(&h), (true, false));

    // 2. Turning Wrap Text on from the Home › Paragraph ribbon converts point text to area text too.
    let ribbon_wrap = h
        .find_text_in("Wrap Text", h.editor.ui.ribbon.rect)
        .expect("Wrap Text on Home › Paragraph ribbon");
    h.click_at(ribbon_wrap);
    frames(&mut h, 2);
    assert_eq!(
        is_point_and_wrap(&h),
        (false, true),
        "Ribbon Wrap Text must convert point text to area text via text.set_paragraph"
    );
    h.editor.run("edit.undo", serde_json::json!({}));
    frames(&mut h, 2);
    assert_eq!(is_point_and_wrap(&h), (true, false));
}

fn button_course_json(with_style: bool, with_hover_state: bool) -> serde_json::Value {
    let mut btn_kind = serde_json::json!({
        "type": "button",
        "label": "Click me",
        "fill": "#2F6FEB"
    });
    if with_style {
        btn_kind["style"] = serde_json::json!({
            "font": "Inter",
            "size": 24.0,
            "color": "#FF0000",
            "bold": true
        });
    }
    let states = if with_hover_state {
        serde_json::json!([{ "name": "Hover" }])
    } else {
        serde_json::json!([])
    };
    serde_json::json!({
        "schema_version": 1,
        "id": "btn-test",
        "title": "Button Test",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "btn1",
                    "kind": btn_kind,
                    "frame": { "x": 100, "y": 100, "w": 200, "h": 60 },
                    "states": states
                }]
            }]
        }]
    })
}

#[test]
fn m66_text_panel_formats_button_and_disables_unsupported_controls() {
    let course =
        Course::from_json(&button_course_json(false, false).to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (1800.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("btn1".into());
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::Font));
    frames(&mut h, 3);

    assert!(
        h.find_text("Select a text box, button, or shape that holds text, to change its text.")
            .is_none(),
        "button selection must not show empty-selection message"
    );
    let text_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Text)
        .expect("Text panel drawn");

    // Bold, Font size, and Align are active for buttons.
    let bold_pos = h.find_text_in("B", text_rect).expect("Bold toggle");
    h.click_at(bold_pos);
    frames(&mut h, 2);
    let size_label = h
        .find_text_in("Font size", text_rect)
        .expect("Font size label");
    let size_pos = egui::pos2(text_rect.min.x + 155.0, size_label.y);
    h.type_field_then_enter(size_pos, "28");
    frames(&mut h, 2);
    let left_pos = h.find_text_in("Left", text_rect).expect("Left align");
    h.click_at(left_pos);
    frames(&mut h, 2);

    // Unsupported controls in Font & Paragraph are disabled.
    let rev_before_disabled = h.editor.session.revision;
    h.advance_time(0.2);
    let sup_pos = h
        .find_text_in("x\u{b2}", text_rect)
        .expect("Superscript toggle");
    let sup_tip = h.probe_tooltip(sup_pos);
    h.click_at(sup_pos);
    frames(&mut h, 2);

    h.advance_time(0.2);
    let sub_pos = h
        .find_text_in("x\u{2082}", text_rect)
        .expect("Subscript toggle");
    let sub_tip = h.probe_tooltip(sub_pos);
    h.click_at(sub_pos);
    frames(&mut h, 2);

    h.advance_time(0.2);
    let shadow_pos = h.find_text_in("Sh", text_rect).expect("Shadow toggle");
    let shadow_tip = h.probe_tooltip(shadow_pos);
    h.click_at(shadow_pos);
    frames(&mut h, 2);

    h.advance_time(0.2);
    let no_color_pos = h
        .find_text_in("No Colour", text_rect)
        .expect("Highlight No Colour button");
    let no_color_tip = h.probe_tooltip(no_color_pos);
    h.click_at(no_color_pos);
    frames(&mut h, 2);

    assert_eq!(
        (
            sup_tip.as_deref(),
            sub_tip.as_deref(),
            shadow_tip.as_deref(),
            no_color_tip.as_deref(),
        ),
        (
            Some("Not available on buttons"),
            Some("Not available on buttons"),
            Some("Not available on buttons"),
            Some("Not available on buttons"),
        ),
    );
    assert_eq!(
        h.editor.session.revision, rev_before_disabled,
        "clicking disabled Superscript/Subscript/Shadow/Highlight must not dispatch commands"
    );

    panels::open_at(&mut h.editor, Panel::Text, Some(Section::Paragraph));
    frames(&mut h, 3);
    h.advance_time(0.2);
    let space_before_pos = h
        .find_text_in("Space before", text_rect)
        .expect("Space before label");
    assert_eq!(
        h.probe_tooltip(space_before_pos).as_deref(),
        Some("Not available on buttons")
    );

    panels::open_at(&mut h.editor, Panel::Text, Some(Section::TextBox));
    frames(&mut h, 3);
    h.advance_time(0.2);
    let autofit_pos = h.find_text_in("Off", text_rect).expect("Autofit combo");
    assert_eq!(
        h.probe_tooltip(autofit_pos).as_deref(),
        Some("Not available on buttons")
    );
    let top_pos = h.find_text_in("Top", text_rect).expect("VAlign Top");
    h.click_at(top_pos);
    frames(&mut h, 2);
    let top_inset_label = h.find_text_in("T", text_rect).expect("Top inset label");
    h.type_field_then_enter(egui::pos2(top_inset_label.x + 25.0, top_inset_label.y), "8");
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    match &slide.object("btn1").expect("btn1").0.kind {
        coursecraft_course::ObjectKind::Button { style, .. } => {
            let st = style.as_ref().expect("style materialized");
            assert!(st.bold);
            assert!((st.size - 28.0).abs() < 0.01);
            assert_eq!(st.align, coursecraft_course::Align::Left);
            assert_eq!(st.valign, coursecraft_course::VAlign::Top);
            assert_eq!(st.insets.map(|i| i.top), Some(8.0));
            assert_eq!(st.baseline, coursecraft_course::Baseline::Normal);
        }
        other => panic!("expected button, got {other:?}"),
    }
}

#[test]
fn m66_format_inspector_shows_button_text_section_and_edits_insets() {
    let course =
        Course::from_json(&button_course_json(false, false).to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (1800.0, 1500.0));
    h.inspectors_take_the_right_column();
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("btn1".into());
    panels::open_at(&mut h.editor, Panel::Properties, None);
    frames(&mut h, 3);

    let fmt_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Format inspector drawn");
    for label in [
        "Font",
        "Font size",
        "Colour",
        "Align",
        "VAlign",
        "Wrap",
        "Direction",
        "Insets",
    ] {
        assert!(
            h.find_text_in(label, fmt_rect).is_some(),
            "{label} must appear in button Format inspector"
        );
    }
    assert!(
        h.find_text_in("Text content", fmt_rect).is_none(),
        "Format inspector must not duplicate Label with Text content"
    );

    let right_pos = h.find_text_in("Right", fmt_rect).expect("Right align");
    h.click_at(right_pos);
    frames(&mut h, 2);

    let left_inset_label = h.find_text_in("L", fmt_rect).expect("Left inset label");
    let inset_pos = egui::pos2(left_inset_label.x + 25.0, left_inset_label.y);
    h.type_field_then_enter(inset_pos, "12");
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    match &slide.object("btn1").expect("btn1").0.kind {
        coursecraft_course::ObjectKind::Button { style, .. } => {
            let st = style.as_ref().expect("style materialized");
            assert_eq!(st.align, coursecraft_course::Align::Right);
            assert_eq!(st.insets.map(|i| i.left), Some(12.0));
        }
        other => panic!("expected button, got {other:?}"),
    }
}

#[test]
fn m66_button_label_and_nofill_edits_in_inspector_preserve_style() {
    let course =
        Course::from_json(&button_course_json(true, false).to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (1800.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("btn1".into());
    panels::open_at(&mut h.editor, Panel::Properties, None);
    frames(&mut h, 3);

    // 1. Edit Label (in the Text section, below the Style section)
    h.scroll_right_panel_to("Label");
    let label_rect = h
        .editor
        .ui
        .properties
        .btn_label_rect
        .expect("btn_label_rect");
    h.type_field_then_enter(label_rect.center(), "Submit");
    frames(&mut h, 2);

    // 2. Uncheck Fill (No Fill)
    let fmt_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Format inspector drawn");
    let fill_label = h.scroll_right_panel_to("Fill").expect("Fill label");
    assert!(fmt_rect.contains(fill_label), "Fill row inside Properties");
    let color_rect = h.editor.ui.properties.color_rect.expect("color_rect");
    let fill_checkbox = egui::pos2(color_rect.min.x - 32.0, fill_label.y);
    h.click_at(fill_checkbox);
    frames(&mut h, 2);

    let check_btn = |h: &TestHarness| {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("btn1").expect("btn1").0.kind {
            coursecraft_course::ObjectKind::Button {
                label, fill, style, ..
            } => (label.clone(), fill.0.clone(), style.clone()),
            other => panic!("expected button, got {other:?}"),
        }
    };
    let (lbl, fill_hex, st) = check_btn(&h);
    assert_eq!(lbl, "Submit");
    assert_eq!(fill_hex, "#00000000");
    let st = st.expect("style preserved after No Fill");
    assert!(st.bold);
    assert_eq!(st.size, 24.0);
    assert_eq!(st.color.0, "#FF0000");

    // 3. Re-check Fill
    h.click_at(fill_checkbox);
    frames(&mut h, 2);
    let (_, fill_hex, st) = check_btn(&h);
    assert_ne!(fill_hex, "#00000000");
    assert!(st.is_some_and(|s| s.bold && s.size == 24.0 && s.color.0 == "#FF0000"));

    // 4. Edit Fill colour
    let fill_color_pos = h
        .find_text_in("#2F6FEB", fmt_rect)
        .expect("fill color field");
    h.type_field_then_enter(fill_color_pos, "#112233");
    frames(&mut h, 2);
    let (_, fill_hex, st) = check_btn(&h);
    assert_eq!(fill_hex, "#112233");
    assert!(st.is_some_and(|s| s.bold && s.size == 24.0 && s.color.0 == "#FF0000"));
}

#[test]
fn m66_button_state_editing_disables_text_style_in_both_panels() {
    let course =
        Course::from_json(&button_course_json(false, true).to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (1800.0, 900.0));
    h.inspectors_take_the_right_column();
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("btn1".into());
    h.editor.ui.editing_state = Some(crate::StateEditSession {
        slide_id: "sl1".into(),
        object_id: "btn1".into(),
        state_name: "Hover".into(),
        selected_extra: None,
    });

    // Format inspector disables button text controls
    panels::open_at(&mut h.editor, Panel::Properties, None);
    frames(&mut h, 3);
    let fmt_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Format inspector drawn");
    let fmt_bold = h
        .find_text_in("B", fmt_rect)
        .expect("Bold in Format inspector");
    assert_eq!(
        h.probe_tooltip(fmt_bold).as_deref(),
        Some("Button text style is shared by all states")
    );
    h.click_at(fmt_bold);
    frames(&mut h, 2);

    // Text panel disables button text controls in Font and Text Box sections
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::Font));
    frames(&mut h, 3);
    let text_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Text)
        .expect("Text panel drawn");
    h.advance_time(0.2);
    let txt_bold = h.find_text_in("B", text_rect).expect("Bold in Text panel");
    assert_eq!(
        h.probe_tooltip(txt_bold).as_deref(),
        Some("Button text style is shared by all states")
    );
    h.click_at(txt_bold);
    frames(&mut h, 2);

    panels::open_at(&mut h.editor, Panel::Text, Some(Section::TextBox));
    frames(&mut h, 3);
    h.advance_time(0.2);
    let txt_top = h
        .find_text_in("Top", text_rect)
        .expect("VAlign Top in Text panel");
    assert_eq!(
        h.probe_tooltip(txt_top).as_deref(),
        Some("Button text style is shared by all states")
    );
    h.click_at(txt_top);
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let (obj, _) = slide.object("btn1").expect("btn1");
    assert!(
        obj.states[0].text_style.is_none(),
        "must never write state.text_style on a button"
    );
    match &obj.kind {
        coursecraft_course::ObjectKind::Button { style, .. } => {
            assert!(
                style.is_none(),
                "button style must remain untouched while editing state"
            );
        }
        other => panic!("expected button, got {other:?}"),
    }
}

#[test]
fn m66_text_panel_commits_dirty_inline_button_edit_in_one_undo_step() {
    let course =
        Course::from_json(&button_course_json(false, false).to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (1800.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("btn1".into());
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::Font));
    frames(&mut h, 3);

    // Simulate an active dirty inline edit on the button with a partial selection.
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "sl1".into(),
        object: "btn1".into(),
        buffer: "Go".into(),
        original: "Click me".into(),
        is_button: true,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: h.editor.session.revision,
        state_name: None,
        extra_id: None,
    });
    h.editor.ui.inline_edit_selection = Some(("sl1".into(), "btn1".into(), Some((0, 1)), 1));
    frames(&mut h, 2);

    let text_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Text)
        .expect("Text panel drawn");
    let bold_pos = h.find_text_in("B", text_rect).expect("Bold toggle");
    h.click_at(bold_pos);
    frames(&mut h, 2);

    assert!(
        h.editor.ui.properties.pending_caret_style.is_none(),
        "button mode must never write pending_caret_style"
    );
    let read_btn = |h: &TestHarness| {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("btn1").expect("btn1").0.kind {
            coursecraft_course::ObjectKind::Button { label, style, .. } => {
                (label.clone(), style.clone())
            }
            other => panic!("expected button, got {other:?}"),
        }
    };
    let (label, style) = read_btn(&h);
    assert_eq!(label, "Go");
    assert!(style.as_ref().is_some_and(|st| st.bold));

    // One undo must revert both the committed label and the bold style together.
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    let (label, style) = read_btn(&h);
    assert_eq!(label, "Click me");
    assert!(style.is_none());
}

fn media_harness() -> TestHarness {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "panels-media",
        "title": "Media panels",
        "slide_size": { "w": 1000, "h": 600 },
        "variables": [{ "name": "aud_ended", "value": false }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 6000,
                "objects": [
                    {
                        "id": "aud1",
                        "kind": { "type": "audio", "src": "media/clip.mp3", "autoplay": true },
                        "frame": { "x": 40.0, "y": 40.0, "w": 64.0, "h": 64.0 },
                        "timing": { "start_ms": 0, "end_ms": 5000 }
                    },
                    {
                        "id": "img1",
                        "kind": { "type": "image", "src": "media/pic.png" },
                        "frame": { "x": 100.0, "y": 80.0, "w": 200.0, "h": 120.0 }
                    },
                    {
                        "id": "vid1",
                        "kind": { "type": "video", "src": "media/clip.mp4" },
                        "frame": { "x": 320.0, "y": 80.0, "w": 240.0, "h": 135.0 },
                        "timing": { "start_ms": 0, "end_ms": 6000 }
                    }
                ],
                "triggers": [{
                    "when": { "event": "media_ends", "object": "aud1" },
                    "action": {
                        "action": "set_variable",
                        "variable": "aud_ended",
                        "op": "assign",
                        "value": true
                    }
                }]
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    frames(&mut h, 3);
    h
}

fn find_any_text_clipped_in(
    h: &mut TestHarness,
    in_rect: egui::Rect,
) -> Option<(String, egui::Pos2, egui::Rect)> {
    fn walk(shape: &egui::epaint::Shape, in_rect: egui::Rect) -> Option<(String, egui::Pos2)> {
        match shape {
            egui::epaint::Shape::Text(t) => {
                let center = crate::test_harness::text_center(t);
                in_rect
                    .contains(center)
                    .then(|| (t.galley.text().to_owned(), center))
            }
            egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, in_rect)),
            _ => None,
        }
    }
    let shapes = h.frame_shapes(Vec::new());
    shapes
        .iter()
        .find_map(|cs| walk(&cs.shape, in_rect).map(|(text, p)| (text, p, cs.clip_rect)))
}

fn find_text_clipped_in(
    h: &mut TestHarness,
    label: &str,
    in_rect: egui::Rect,
) -> Option<(egui::Pos2, egui::Rect)> {
    fn walk(shape: &egui::epaint::Shape, label: &str, in_rect: egui::Rect) -> Option<egui::Pos2> {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                let center = crate::test_harness::text_center(t);
                in_rect.contains(center).then_some(center)
            }
            egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, label, in_rect)),
            _ => None,
        }
    }
    let shapes = h.frame_shapes(Vec::new());
    shapes
        .iter()
        .find_map(|cs| walk(&cs.shape, label, in_rect).map(|p| (p, cs.clip_rect)))
}

#[test]
fn m91_t2_media_panel_audio_fades_loop_and_preview_agreement() {
    let mut h = media_harness();
    h.editor.selection.object = Some("aud1".into());
    frames(&mut h, 1);

    let audio_tab = crate::ribbon::spec::CONTEXT_TABS
        .iter()
        .find(|t| t.context == crate::ribbon::spec::Context::Audio)
        .expect("audio context tab");
    let audio_opts = audio_tab
        .tab
        .groups
        .iter()
        .find(|g| g.id == "audio_options")
        .expect("audio_options group");
    assert_eq!(
        audio_opts.launcher,
        Some(crate::ribbon::spec::Action::Ui(
            crate::ribbon::spec::UiAction::PanelAt(Panel::Media, Some(panels::Section::MediaAudio))
        ))
    );

    panels::open_at(
        &mut h.editor,
        Panel::Media,
        Some(panels::Section::MediaAudio),
    );
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Media)
        .expect("Media panel drawn");

    // Edit Fade in and Fade out in the Audio section.
    let fade_in_label = h.find_text_in("Fade in", rect).expect("Fade in label");
    h.set_field(egui::pos2(rect.min.x + 145.0, fade_in_label.y), "2.0");
    frames(&mut h, 2);

    let fade_out_label = h.find_text_in("Fade out", rect).expect("Fade out label");
    h.set_field(egui::pos2(rect.min.x + 145.0, fade_out_label.y), "1.5");
    frames(&mut h, 2);

    // Toggle Loop checkbox to the right of the Loop label.
    let loop_label = h.find_text_in("Loop", rect).expect("Loop label");
    h.click_at(egui::pos2(rect.min.x + 138.0, loop_label.y));
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let (fade_in_ms, fade_out_ms, loop_playback) = match &slide.object("aud1").expect("aud1").0.kind
    {
        coursecraft_course::ObjectKind::Audio {
            fade_in_ms,
            fade_out_ms,
            loop_playback,
            ..
        } => (*fade_in_ms, *fade_out_ms, *loop_playback),
        other => panic!("expected audio, got {other:?}"),
    };
    assert_eq!(fade_in_ms, 2000);
    assert_eq!(fade_out_ms, 1500);
    assert!(loop_playback);

    // Editor preview (Player + MediaDriver) applies the same fade & loop rule.
    struct DummyMediaSource;
    impl coursecraft_render::MediaSource for DummyMediaSource {
        fn get(&self, _src: &str) -> coursecraft_render::MediaFetch {
            coursecraft_render::MediaFetch::Ready(std::sync::Arc::from(b"dummy".as_slice()))
        }
    }
    #[derive(Default)]
    struct PreviewMockState {
        fade_gains: Vec<f32>,
        seeks: Vec<u64>,
        plays: usize,
        position: Option<u64>,
        ended: Vec<String>,
    }
    struct PreviewMockBackend(std::rc::Rc<std::cell::RefCell<PreviewMockState>>);
    impl coursecraft_playback::MediaBackend for PreviewMockBackend {
        fn play(
            &mut self,
            _object: &str,
            _src: &str,
            _kind: coursecraft_playback::MediaKind,
            _bytes: std::sync::Arc<[u8]>,
        ) {
            self.0.borrow_mut().plays += 1;
        }
        fn pause(&mut self, _object: &str) {}
        fn stop(&mut self, _object: &str) {}
        fn stop_all(&mut self) {}
        fn seek(&mut self, _object: &str, ms: u64) {
            let mut s = self.0.borrow_mut();
            s.seeks.push(ms);
            s.position = Some(ms);
        }
        fn set_volume(&mut self, _volume: f32) {}
        fn set_object_fade_gain(&mut self, _object: &str, gain: f32) {
            self.0.borrow_mut().fade_gains.push(gain);
        }
        fn take_ended(&mut self) -> Vec<String> {
            std::mem::take(&mut self.0.borrow_mut().ended)
        }
        fn position_ms(&self, _object: &str) -> Option<u64> {
            self.0.borrow().position
        }
        fn duration_ms(&self, _object: &str) -> Option<u64> {
            Some(5000)
        }
        fn layout_video(&mut self, _object: &str, _rect: Option<[f32; 4]>) {}
    }

    let state = std::rc::Rc::new(std::cell::RefCell::new(PreviewMockState::default()));
    let mut driver = coursecraft_render::MediaDriver::new()
        .with_backend(Box::new(PreviewMockBackend(std::rc::Rc::clone(&state))));
    let mut player = coursecraft_logic::Player::new(&h.editor.session.course).expect("player");
    let step1 = player.handle(&coursecraft_logic::Input::Start);
    let _ = driver.apply(&player, &step1, Some(&DummyMediaSource));
    assert_eq!(state.borrow().plays, 1);
    assert_eq!(state.borrow().fade_gains.first().copied(), Some(0.0));

    // At 1000 ms (half of 2000 ms fade_in_ms), fade gain is 0.5.
    state.borrow_mut().fade_gains.clear();
    state.borrow_mut().position = Some(1000);
    for input in driver.media_time_inputs(&player, 1000) {
        let effects = player.handle(&input);
        let _ = driver.apply(&player, &effects, Some(&DummyMediaSource));
    }
    assert!(
        state
            .borrow()
            .fade_gains
            .iter()
            .any(|g| (*g - 0.5).abs() < 0.05),
        "expected fade-in gain ~0.5 at 1000 ms, got: {:?}",
        state.borrow().fade_gains
    );

    // At 4250 ms (half of 1500 ms fade_out_ms on a 5000 ms clip), fade gain ramps down to ~0.5.
    state.borrow_mut().fade_gains.clear();
    state.borrow_mut().position = Some(4250);
    for input in driver.media_time_inputs(&player, 3250) {
        let effects = player.handle(&input);
        let _ = driver.apply(&player, &effects, Some(&DummyMediaSource));
    }
    assert!(
        state
            .borrow()
            .fade_gains
            .iter()
            .any(|g| (*g - 0.5).abs() < 0.05),
        "expected fade-out gain ~0.5 at 4250 ms, got: {:?}",
        state.borrow().fade_gains
    );

    // When backend reports ended, looping audio restarts at 0 without firing OnMediaEnds.
    state.borrow_mut().ended.push("aud1".into());
    for signal in driver.poll(Some(&DummyMediaSource)) {
        let input = driver.current_input(signal).expect("current audio");
        let effects = player.handle(&input);
        let _ = driver.apply(&player, &effects, Some(&DummyMediaSource));
    }
    assert!(
        !state.borrow().seeks.is_empty() || state.borrow().plays >= 2,
        "expected loop restart (seek or replay), got seeks={:?} plays={}",
        state.borrow().seeks,
        state.borrow().plays
    );
    assert_eq!(
        player.variable("aud_ended"),
        Some(&coursecraft_course::Value::Bool(false)),
        "looping audio must not fire OnMediaEnds triggers"
    );
}

#[test]
fn m91_t2_media_fade_and_crop_drag_commit_single_undo_and_type_then_enter() {
    let mut h = media_harness();

    // 1. Dragging Fade in over 5 frames commits once (one undo step) and
    //    multi-frame typing into Fade out commits cleanly on Enter.
    h.editor.selection.object = Some("aud1".into());
    frames(&mut h, 1);
    panels::open_at(
        &mut h.editor,
        Panel::Media,
        Some(panels::Section::MediaAudio),
    );
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Media)
        .expect("Media panel drawn");

    let fade_in_label = h.find_text_in("Fade in", rect).expect("Fade in label");
    h.drag_value_by(egui::pos2(rect.min.x + 145.0, fade_in_label.y), 25.0, 5);
    frames(&mut h, 2);

    let read_audio_fades = |h: &TestHarness| {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("aud1").expect("aud1").0.kind {
            coursecraft_course::ObjectKind::Audio {
                fade_in_ms,
                fade_out_ms,
                ..
            } => (*fade_in_ms, *fade_out_ms),
            other => panic!("expected audio, got {other:?}"),
        }
    };
    let (fade_in_after_drag, _) = read_audio_fades(&h);
    assert!(
        fade_in_after_drag > 0,
        "dragging Fade in should update fade_in_ms, got {fade_in_after_drag}"
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(
        read_audio_fades(&h).0,
        0,
        "one undo must restore fade_in_ms after a multi-frame drag"
    );

    let fade_out_label = h.find_text_in("Fade out", rect).expect("Fade out label");
    h.type_field_then_enter(egui::pos2(rect.min.x + 145.0, fade_out_label.y), "1.5");
    frames(&mut h, 2);
    assert_eq!(
        read_audio_fades(&h).1,
        1500,
        "multi-frame typing then Enter must commit Fade out"
    );

    // 2. Dragging Crop left over 5 frames commits once (one undo step) and
    //    multi-frame typing into Crop top commits cleanly on Enter.
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("img1".into());
    frames(&mut h, 1);
    panels::open_at(
        &mut h.editor,
        Panel::Media,
        Some(panels::Section::MediaPicture),
    );
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Media)
        .expect("Media panel drawn");

    let crop_left_label = h.find_text_in("Crop left", rect).expect("Crop left label");
    h.drag_value_by(egui::pos2(rect.min.x + 145.0, crop_left_label.y), 30.0, 5);
    frames(&mut h, 2);

    let read_crop = |h: &TestHarness| {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("img1").expect("img1").0.kind {
            coursecraft_course::ObjectKind::Image { crop, .. } => *crop,
            other => panic!("expected image, got {other:?}"),
        }
    };
    let after_drag = read_crop(&h).expect("crop set by drag");
    assert!(
        after_drag.x > 0.0,
        "expected positive crop.x, got {after_drag:?}"
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert!(
        read_crop(&h).is_none(),
        "one undo must restore crop after a multi-frame drag"
    );

    let crop_top_label = h.find_text_in("Crop top", rect).expect("Crop top label");
    h.type_field_then_enter(egui::pos2(rect.min.x + 145.0, crop_top_label.y), "15");
    frames(&mut h, 2);
    let after_type = read_crop(&h).expect("crop set by typing");
    assert!(
        (after_type.y - 0.15).abs() < 1e-3,
        "expected crop.y ~ 0.15 after type_field_then_enter, got {after_type:?}"
    );
}

#[test]
fn m91_t3_media_panel_picture_single_reset_crop_and_locked_guard() {
    let mut h = media_harness();
    h.editor.selection.object = Some("img1".into());
    assert!(
        h.editor
            .run(
                "object.set_crop",
                serde_json::json!({
                    "slide": "sl1",
                    "object": "img1",
                    "crop": { "x": 0.1, "y": 0.0, "w": 0.9, "h": 1.0 },
                    "frame": { "x": 120.0, "y": 80.0, "w": 180.0, "h": 120.0 }
                }),
            )
            .is_some()
    );
    frames(&mut h, 1);
    panels::open_at(
        &mut h.editor,
        Panel::Media,
        Some(panels::Section::MediaPicture),
    );
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Media)
        .expect("Media panel drawn");

    // Only one reset button is shown ("Reset crop"); no duplicate "Reset" button.
    let reset_crop_positions: Vec<_> = h
        .find_texts("Reset crop")
        .into_iter()
        .filter(|p| rect.contains(*p))
        .collect();
    assert_eq!(
        reset_crop_positions.len(),
        1,
        "expected exactly one Reset crop button, got {reset_crop_positions:?}"
    );
    assert!(
        h.find_text_in("Reset", rect).is_none(),
        "duplicate Reset button must not appear below Reset crop"
    );

    // Clicking Reset crop clears the crop and restores the original frame.
    h.click_at(reset_crop_positions[0]);
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let img = slide.object("img1").expect("img1").0;
    match &img.kind {
        coursecraft_course::ObjectKind::Image { crop, .. } => {
            assert!(crop.is_none(), "Reset crop must clear crop");
        }
        other => panic!("expected image, got {other:?}"),
    }
    assert!(
        (img.frame.x - 100.0).abs() < 0.5,
        "frame.x = {}",
        img.frame.x
    );
    assert!(
        (img.frame.w - 200.0).abs() < 0.5,
        "frame.w = {}",
        img.frame.w
    );

    // Locking the picture disables Scale width/height and numeric crop so edits cannot mutate frame/crop.
    assert!(
        h.editor
            .run(
                "object.lock",
                serde_json::json!({ "slide": "sl1", "object": "img1", "locked": true }),
            )
            .is_some()
    );
    assert!(
        h.editor
            .session
            .course
            .slide("sl1")
            .expect("slide")
            .object("img1")
            .expect("img1")
            .0
            .locked
    );
    frames(&mut h, 2);
    let scale_w_label = h
        .find_text_in("Scale width", rect)
        .expect("Scale width label");
    let crop_left_label = h.find_text_in("Crop left", rect).expect("Crop left label");
    let scale_w_pos = egui::pos2(rect.min.x + 145.0, scale_w_label.y);
    let crop_left_pos = egui::pos2(rect.min.x + 145.0, crop_left_label.y);
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.bounds.contains(scale_w_pos) && w.disabled),
        "Scale width control must be disabled when picture is locked"
    );
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.bounds.contains(crop_left_pos) && w.disabled),
        "Crop left control must be disabled when picture is locked"
    );
    h.set_field(scale_w_pos, "200");
    h.set_field(crop_left_pos, "20");
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let img = slide.object("img1").expect("img1").0;
    assert!(
        (img.frame.w - 200.0).abs() < 0.5,
        "locked picture frame changed"
    );
    match &img.kind {
        coursecraft_course::ObjectKind::Image { crop, .. } => {
            assert!(crop.is_none(), "locked picture crop changed");
        }
        other => panic!("expected image, got {other:?}"),
    }
}

#[test]
fn m91_t3_media_panel_picture_numeric_crop_and_video_fades() {
    let mut h = media_harness();

    // 1. Picture numeric crop dispatches object.set_crop.
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("img1".into());
    frames(&mut h, 1);
    panels::open_at(
        &mut h.editor,
        Panel::Media,
        Some(panels::Section::MediaPicture),
    );
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Media)
        .expect("Media panel drawn");
    let crop_left_label = h.find_text_in("Crop left", rect).expect("Crop left label");
    h.set_field(egui::pos2(rect.min.x + 145.0, crop_left_label.y), "10");
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let img = slide.object("img1").expect("img1").0;
    let crop = match &img.kind {
        coursecraft_course::ObjectKind::Image { crop, .. } => crop.expect("crop set"),
        other => panic!("expected image, got {other:?}"),
    };
    assert!((crop.x - 0.1).abs() < 1e-3, "crop.x = {}", crop.x);
    assert!((crop.w - 0.9).abs() < 1e-3, "crop.w = {}", crop.w);
    assert!(
        (img.frame.x - 120.0).abs() < 0.5,
        "frame.x = {}",
        img.frame.x
    );

    // 2. Video fades dispatch object.set_media.
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("vid1".into());
    frames(&mut h, 1);
    panels::open_at(
        &mut h.editor,
        Panel::Media,
        Some(panels::Section::MediaVideo),
    );
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Media)
        .expect("Media panel drawn");
    let fade_in_label = h.find_text_in("Fade in", rect).expect("Fade in label");
    h.set_field(egui::pos2(rect.min.x + 145.0, fade_in_label.y), "1.0");
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let fade_in_ms = match &slide.object("vid1").expect("vid1").0.kind {
        coursecraft_course::ObjectKind::Video { fade_in_ms, .. } => *fade_in_ms,
        other => panic!("expected video, got {other:?}"),
    };
    assert_eq!(fade_in_ms, 1000);
}

#[test]
fn m92_t2_media_panel_picture_compression_edits_and_undoes() {
    let mut h = media_harness();
    h.editor.selection.object = Some("img1".into());
    frames(&mut h, 1);
    panels::open_at(
        &mut h.editor,
        Panel::Media,
        Some(panels::Section::MediaPicture),
    );
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Media)
        .expect("Media panel drawn");

    let read_compression = |h: &TestHarness| -> Option<coursecraft_course::MediaCompression> {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("img1").expect("img1").0.kind {
            coursecraft_course::ObjectKind::Image { compression, .. } => *compression,
            other => panic!("expected image, got {other:?}"),
        }
    };
    assert_eq!(read_compression(&h), None);

    let comp_label = h
        .find_text_in("Compression", rect)
        .expect("Compression label");
    let find_combo = |h: &mut TestHarness, current: &str| {
        h.find_texts(current)
            .into_iter()
            .find(|p| rect.contains(*p) && (p.y - comp_label.y).abs() < 16.0)
            .unwrap_or_else(|| panic!("Compression combo showing {current:?}"))
    };

    let u0 = h.editor.undo_len_for_test();
    let combo_pos = find_combo(&mut h, "Course setting");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let light_opt = h.find_text("Light").expect("Light option");
    h.click_at(light_opt);
    frames(&mut h, 2);
    assert_eq!(
        read_compression(&h),
        Some(coursecraft_course::MediaCompression::Light)
    );
    assert_eq!(h.editor.undo_len_for_test(), u0 + 1, "Light = 1 undo step");

    let combo_pos = find_combo(&mut h, "Light");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let original_opt = h.find_text("Original").expect("Original option");
    h.click_at(original_opt);
    frames(&mut h, 2);
    assert_eq!(
        read_compression(&h),
        Some(coursecraft_course::MediaCompression::Original)
    );
    assert_eq!(
        h.editor.undo_len_for_test(),
        u0 + 2,
        "Original = 1 undo step"
    );

    let combo_pos = find_combo(&mut h, "Original");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let course_opt = h
        .find_texts("Course setting")
        .into_iter()
        .find(|p| !rect.contains(*p) || (p.y - comp_label.y).abs() >= 16.0)
        .expect("Course setting option in popup");
    h.click_at(course_opt);
    frames(&mut h, 2);
    assert_eq!(read_compression(&h), None);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u0 + 3,
        "Course setting = 1 undo step"
    );

    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(
        read_compression(&h),
        Some(coursecraft_course::MediaCompression::Original)
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(
        read_compression(&h),
        Some(coursecraft_course::MediaCompression::Light)
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(read_compression(&h), None);

    assert!(
        h.editor
            .run(
                "object.lock",
                serde_json::json!({ "slide": "sl1", "object": "img1", "locked": true }),
            )
            .is_some()
    );
    frames(&mut h, 2);
    let combo_pos = find_combo(&mut h, "Course setting");
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.bounds.contains(combo_pos) && w.disabled),
        "Compression combo must be disabled when picture is locked"
    );
}

#[test]
fn m92_t4_media_panel_and_ribbon_video_controls_edit_undo_and_guards() {
    use coursecraft_course::VideoControls;

    let mut h = media_harness();
    h.editor.selection.object = Some("vid1".into());
    frames(&mut h, 1);
    panels::open_at(
        &mut h.editor,
        Panel::Media,
        Some(panels::Section::MediaVideo),
    );
    frames(&mut h, 4);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Media)
        .expect("Media panel drawn");

    let read_controls = |h: &TestHarness| -> VideoControls {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("vid1").expect("vid1").0.kind {
            coursecraft_course::ObjectKind::Video { controls, .. } => *controls,
            other => panic!("expected video, got {other:?}"),
        }
    };
    assert_eq!(read_controls(&h), VideoControls::None);

    let ctrl_label = h
        .find_text_in("Player controls", rect)
        .expect("Player controls label");
    let find_combo = |h: &mut TestHarness, current: &str| {
        h.find_texts(current)
            .into_iter()
            .find(|p| rect.contains(*p) && (p.y - ctrl_label.y).abs() < 16.0)
            .unwrap_or_else(|| panic!("Player controls combo showing {current:?}"))
    };

    let u0 = h.editor.undo_len_for_test();
    let combo_pos = find_combo(&mut h, "None");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let on_hover_opt = h.find_text("On hover").expect("On hover option");
    h.click_at(on_hover_opt);
    frames(&mut h, 2);
    assert_eq!(read_controls(&h), VideoControls::OnHover);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u0 + 1,
        "On hover = 1 undo step"
    );

    let combo_pos = find_combo(&mut h, "On hover");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let always_opt = h.find_text("Always").expect("Always option");
    h.click_at(always_opt);
    frames(&mut h, 2);
    assert_eq!(read_controls(&h), VideoControls::Always);
    assert_eq!(h.editor.undo_len_for_test(), u0 + 2, "Always = 1 undo step");

    let combo_pos = find_combo(&mut h, "Always");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let none_opt = h
        .find_texts("None")
        .into_iter()
        .find(|p| !rect.contains(*p) || (p.y - ctrl_label.y).abs() >= 16.0)
        .expect("None option in popup");
    h.click_at(none_opt);
    frames(&mut h, 2);
    assert_eq!(read_controls(&h), VideoControls::None);
    assert_eq!(h.editor.undo_len_for_test(), u0 + 3, "None = 1 undo step");

    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(read_controls(&h), VideoControls::Always);
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(read_controls(&h), VideoControls::OnHover);
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(read_controls(&h), VideoControls::None);

    // Ribbon Video Tools › Video Options › Video Controls menu.
    h.editor.ui.ribbon.tab = "video_options";
    frames(&mut h, 2);
    assert!(
        crate::ribbon::contextual::available(
            &h.editor,
            crate::ribbon::spec::ContextOp::VideoControls
        )
        .is_ok()
    );
    let ribbon_btn = h
        .find_text_in("Video Controls", h.editor.ui.ribbon.rect)
        .expect("Video Controls ribbon button");
    h.click_at(ribbon_btn);
    frames(&mut h, 2);
    let on_hover_menu = h
        .find_texts("On hover")
        .into_iter()
        .find(|p| !rect.contains(*p))
        .expect("On hover menu item");
    h.click_at(on_hover_menu);
    frames(&mut h, 2);
    assert_eq!(read_controls(&h), VideoControls::OnHover);

    // Locked video disables both Media panel combo and ribbon op.
    assert!(
        h.editor
            .run(
                "object.lock",
                serde_json::json!({ "slide": "sl1", "object": "vid1", "locked": true }),
            )
            .is_some()
    );
    frames(&mut h, 2);
    let combo_pos = find_combo(&mut h, "On hover");
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.bounds.contains(combo_pos) && w.disabled),
        "Player controls combo must be disabled when video is locked"
    );
    assert!(
        crate::ribbon::contextual::available(
            &h.editor,
            crate::ribbon::spec::ContextOp::VideoControls
        )
        .is_err()
    );
    assert!(
        h.editor
            .run(
                "object.lock",
                serde_json::json!({ "slide": "sl1", "object": "vid1", "locked": false }),
            )
            .is_some()
    );

    // Edit-State Mode disables both Media panel combo and ribbon op.
    assert!(
        h.editor
            .run(
                "object.add_state",
                serde_json::json!({
                    "slide": "sl1",
                    "object": "vid1",
                    "state": { "name": "Hover" }
                }),
            )
            .is_some()
    );
    h.editor.enter_edit_state("sl1", "vid1", "Hover");
    panels::open_at(
        &mut h.editor,
        Panel::Media,
        Some(panels::Section::MediaVideo),
    );
    frames(&mut h, 2);
    let combo_pos = find_combo(&mut h, "On hover");
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.bounds.contains(combo_pos) && w.disabled),
        "Player controls combo must be disabled in Edit-State Mode"
    );
    assert!(
        crate::ribbon::contextual::available(
            &h.editor,
            crate::ribbon::spec::ContextOp::VideoControls
        )
        .is_err()
    );
    h.editor.ui.editing_state = None;

    // Course settings › Text labels lists videoPlay and videoPosition.
    // Assert both the grid key (>= 2 occurrences: search box + grid row) and the
    // English label so the search box text alone cannot satisfy the check.
    h.editor.ui.show_course_settings_window = true;
    h.editor.ui.course_settings.tab = crate::course_settings::CourseSettingsTab::Labels;
    assert_text_label_listed(&mut h, "videoPlay", "Play video");
    assert_text_label_listed(&mut h, "videoPosition", "Video position");
}

fn assert_text_label_listed(h: &mut TestHarness, key: &str, english: &str) {
    h.editor.ui.course_settings.label_search = key.into();
    frames(h, 2);
    assert!(
        h.find_texts(key).len() >= 2,
        "{key} row missing in Text labels grid"
    );
    assert!(
        h.find_text(english).is_some(),
        "{english} English label missing in Text labels grid"
    );
}

#[test]
fn m91_t3_media_panel_reachable_on_laptop_sizes() {
    let course = media_harness().editor.session.course;
    for (w, h_px) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = TestHarness::new_with_size(course.clone(), (w, h_px));
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        h.editor.selection = crate::Selection::new("sl1");
        frames(&mut h, 2);

        let checks: [(&str, panels::Section, &[&str]); 3] = [
            (
                "img1",
                panels::Section::MediaPicture,
                &["Scale width", "Crop left", "Compression"],
            ),
            (
                "vid1",
                panels::Section::MediaVideo,
                &["Volume", "Fade in", "Fade out", "Player controls"],
            ),
            (
                "aud1",
                panels::Section::MediaAudio,
                &["Volume", "Fade in", "Loop"],
            ),
        ];

        for (obj_id, section, labels) in checks {
            h.editor.selection.object = Some(obj_id.into());
            frames(&mut h, 1);
            panels::open_at(&mut h.editor, Panel::Media, Some(section));
            frames(&mut h, 4);
            let panel_rect = h
                .editor
                .ui
                .dock
                .rect(Panel::Media)
                .expect("Media panel drawn");
            for label in labels {
                scroll_label_into_view(&mut h, panel_rect, label);
                let (pos, clip) = find_text_clipped_in(&mut h, label, panel_rect)
                    .unwrap_or_else(|| panic!("{label} missing for {obj_id} at {w}x{h_px}"));
                assert!(
                    panel_rect.contains(pos) && clip.contains(pos),
                    "{label} at {pos:?} outside panel {panel_rect:?} / clip {clip:?} at {w}x{h_px}"
                );
                if *label == "Crop left" {
                    let control_pos = egui::pos2(panel_rect.min.x + 145.0, pos.y);
                    let widget = h
                        .last_widgets
                        .iter()
                        .find(|node| node.bounds.contains(control_pos))
                        .unwrap_or_else(|| {
                            panic!("Crop left control widget missing at {w}x{h_px}")
                        });
                    let widget_bounds = widget.bounds;
                    let (text, ctrl_pos, ctrl_clip) = find_any_text_clipped_in(
                        &mut h,
                        widget_bounds,
                    )
                    .unwrap_or_else(|| {
                        panic!(
                            "Crop left value text missing inside {widget_bounds:?} at {w}x{h_px}"
                        )
                    });
                    assert!(
                        text.starts_with('0'),
                        "expected Crop left value starting with '0', got {text:?} at {w}x{h_px}"
                    );
                    assert!(
                        panel_rect.contains_rect(widget_bounds) && ctrl_clip.contains(ctrl_pos),
                        "Crop left control {widget_bounds:?} overflows panel {panel_rect:?} or clip {ctrl_clip:?} at {w}x{h_px}"
                    );
                }
            }
        }
    }
}

#[test]
fn m91_t3_table_panel_banded_rows_margins_borders_and_merge_split() {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    h.editor.ui.table_cell = Some((0, 0));

    let get_table = |h: &TestHarness| -> coursecraft_course::ObjectKind {
        h.editor
            .session
            .course
            .slide("s-intro")
            .expect("slide")
            .object(&table_id)
            .expect("table")
            .0
            .kind
            .clone()
    };

    panels::open_at(&mut h.editor, Panel::Table, Some(Section::TableStyle));
    frames(&mut h, 4);
    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Table)
        .expect("Table panel drawn");
    let banded_label = h
        .find_text_in("Banded rows", panel_rect)
        .expect("Banded rows label");
    let banded_pos = egui::pos2(panel_rect.min.x + 145.0, banded_label.y);
    h.click_at(banded_pos);
    frames(&mut h, 2);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { banded_rows, .. } => {
            assert!(!banded_rows, "clicking Banded rows toggles it off");
        }
        other => panic!("expected table, got {other:?}"),
    }
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { banded_rows, .. } => {
            assert!(banded_rows, "undo restores Banded rows");
        }
        other => panic!("expected table, got {other:?}"),
    }

    panels::open_at(&mut h.editor, Panel::Table, Some(Section::TableLayout));
    frames(&mut h, 4);
    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Table)
        .expect("Table panel drawn");
    let margin_label = h
        .find_text_in("Margin top", panel_rect)
        .expect("Margin top label");
    let margin_pos = egui::pos2(panel_rect.min.x + 145.0, margin_label.y);
    h.set_field(margin_pos, "14");
    frames(&mut h, 2);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            let m = rows[0].cells[0].margins.expect("cell margins set");
            assert!((m.top - 14.0).abs() < 0.01);
        }
        other => panic!("expected table, got {other:?}"),
    }
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert!(rows[0].cells[0].margins.is_none());
        }
        other => panic!("expected table, got {other:?}"),
    }

    let merge_pos = h
        .find_text_in("Merge right", panel_rect)
        .expect("Merge right button");
    h.click_at(merge_pos);
    frames(&mut h, 2);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert_eq!(rows[0].cells[0].col_span, 2);
        }
        other => panic!("expected table, got {other:?}"),
    }

    let split_pos = h
        .find_text_in("Split cell", panel_rect)
        .expect("Split cell button");
    h.click_at(split_pos);
    frames(&mut h, 2);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert_eq!(rows[0].cells[0].col_span, 1);
        }
        other => panic!("expected table, got {other:?}"),
    }
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert_eq!(rows[0].cells[0].col_span, 2);
        }
        other => panic!("expected table, got {other:?}"),
    }

    panels::open_at(&mut h.editor, Panel::Table, Some(Section::TableBorders));
    frames(&mut h, 4);
    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Table)
        .expect("Table panel drawn");
    let all_borders_pos = h
        .find_text_in("All borders", panel_rect)
        .expect("All borders button");
    h.click_at(all_borders_pos);
    frames(&mut h, 2);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert!(rows[0].cells[0].borders.top.is_some());
        }
        other => panic!("expected table, got {other:?}"),
    }
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert!(rows[0].cells[0].borders.top.is_none());
        }
        other => panic!("expected table, got {other:?}"),
    }
}

#[test]
fn m91_t3_table_panel_opens_when_editing_table_cell() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");

    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: table_id,
        buffer: String::new(),
        original: String::new(),
        is_button: false,
        is_shape: false,
        cell: Some((0, 0)),
        just_entered: true,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: 0,
        state_name: None,
        extra_id: None,
    });
    assert_eq!(
        panels::wanted(&h.editor),
        Some((Panel::Table, Some(Section::TableLayout)))
    );
    frames(&mut h, 3);
    assert!(dock::is_open(&h.editor, Panel::Table));
    assert!(h.editor.ui.dock.rect(Panel::Table).is_some());
}

#[test]
fn m91_t3_table_panel_reachable_on_laptop_sizes() {
    let base_course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    for (w, h_px) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = TestHarness::new_with_size(base_course.clone(), (w, h_px));
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        h.editor.selection = crate::Selection::new("s-intro");
        frames(&mut h, 2);
        crate::toolbar::insert_table(&mut h.editor);
        frames(&mut h, 2);
        h.editor.ui.table_cell = Some((0, 0));

        let checks: [(panels::Section, &[&str]); 3] = [
            (
                panels::Section::TableStyle,
                &[
                    "Header row",
                    "Banded rows",
                    "Total row",
                    "First column",
                    "Last column",
                    "Banded columns",
                ],
            ),
            (
                panels::Section::TableLayout,
                &["Row", "Insert above", "Column"],
            ),
            (
                panels::Section::TableBorders,
                &["Pen colour", "All borders", "Outer"],
            ),
        ];

        for (section, labels) in checks {
            panels::open_at(&mut h.editor, Panel::Table, Some(section));
            frames(&mut h, 4);
            let panel_rect = h
                .editor
                .ui
                .dock
                .rect(Panel::Table)
                .expect("Table panel drawn");
            for label in labels {
                let (pos, clip) = find_text_clipped_in(&mut h, label, panel_rect)
                    .unwrap_or_else(|| panic!("{label} missing at {w}x{h_px}"));
                assert!(
                    panel_rect.contains(pos) && clip.contains(pos),
                    "{label} at {pos:?} outside panel {panel_rect:?} / clip {clip:?} at {w}x{h_px}"
                );
            }
        }
    }
}

#[test]
fn m92_t3_table_panel_toggles_total_first_last_banded_columns_and_undoes() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    h.editor.ui.table_cell = Some((0, 0));

    let read_flags = |h: &TestHarness| -> (bool, bool, bool, bool) {
        match &h
            .editor
            .session
            .course
            .slide("s-intro")
            .expect("slide")
            .object(&table_id)
            .expect("table")
            .0
            .kind
        {
            coursecraft_course::ObjectKind::Table {
                total_row,
                first_column,
                last_column,
                banded_columns,
                ..
            } => (*total_row, *first_column, *last_column, *banded_columns),
            other => panic!("expected table, got {other:?}"),
        }
    };

    panels::open_at(&mut h.editor, Panel::Table, Some(Section::TableStyle));
    frames(&mut h, 4);
    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Table)
        .expect("Table panel drawn");

    assert_eq!(read_flags(&h), (false, false, false, false));

    let cases = [
        ("Total row", (true, false, false, false)),
        ("First column", (false, true, false, false)),
        ("Last column", (false, false, true, false)),
        ("Banded columns", (false, false, false, true)),
    ];

    for (label, expected) in cases {
        let label_pos = h
            .find_text_in(label, panel_rect)
            .unwrap_or_else(|| panic!("{label} label missing"));
        h.click_at(egui::pos2(panel_rect.min.x + 145.0, label_pos.y));
        frames(&mut h, 2);
        assert_eq!(read_flags(&h), expected, "toggling {label}");

        assert!(h.editor.session.undo().is_ok());
        frames(&mut h, 1);
        assert_eq!(
            read_flags(&h),
            (false, false, false, false),
            "undo restores {label}"
        );
    }

    assert!(
        h.editor
            .run(
                "object.add_state",
                serde_json::json!({
                    "slide": "s-intro",
                    "object": table_id,
                    "state": { "name": "Hover" },
                }),
            )
            .is_some()
    );
    h.editor.ui.editing_state = Some(crate::StateEditSession {
        slide_id: "s-intro".into(),
        object_id: table_id.clone(),
        state_name: "Hover".into(),
        selected_extra: None,
    });
    frames(&mut h, 3);
    assert!(
        h.find_text_in(crate::STATE_LOCK_TOOLTIP, panel_rect)
            .is_some(),
        "Edit-State Mode note must be shown in Table panel"
    );
    for (label, _) in cases {
        let label_pos = h
            .find_text_in(label, panel_rect)
            .unwrap_or_else(|| panic!("{label} label missing in Edit-State Mode"));
        let pos = egui::pos2(panel_rect.min.x + 145.0, label_pos.y);
        assert!(
            h.last_widgets
                .iter()
                .any(|w| w.bounds.contains(pos) && w.disabled),
            "{label} checkbox must be disabled in Edit-State Mode"
        );
        h.click_at(pos);
        frames(&mut h, 2);
        assert_eq!(
            read_flags(&h),
            (false, false, false, false),
            "clicking disabled {label} in Edit-State Mode must not mutate table"
        );
    }
}

#[test]
fn m91_t3_table_panel_switching_cells_does_not_overwrite_new_cell_margins() {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");

    assert!(
        h.editor
            .run(
                "table.format_cells",
                serde_json::json!({
                    "slide": "s-intro",
                    "object": table_id,
                    "row": 0,
                    "column": 0,
                    "rows": 1,
                    "columns": 1,
                    "margins": { "left": 6.0, "top": 14.0, "right": 6.0, "bottom": 6.0 },
                }),
            )
            .is_some()
    );
    h.editor.ui.table_cell = Some((0, 0));

    panels::open_at(&mut h.editor, Panel::Table, Some(Section::TableLayout));
    frames(&mut h, 4);
    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Table)
        .expect("Table panel drawn");
    let margin_label = h
        .find_text_in("Margin top", panel_rect)
        .expect("Margin top label");
    let margin_pos = egui::pos2(panel_rect.min.x + 145.0, margin_label.y);

    // Focus Margin top on (0, 0) (which holds 14.0), then switch to (0, 1) and blur.
    h.click_at(margin_pos);
    h.idle_frame();
    h.editor.ui.table_cell = Some((0, 1));
    h.click_at(margin_label);
    frames(&mut h, 3);

    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    match &slide.object(&table_id).expect("table").0.kind {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert!(
                rows[0].cells[1].margins.is_none(),
                "switching cells must not overwrite (0, 1) margins, got {:?}",
                rows[0].cells[1].margins
            );
            let m0 = rows[0].cells[0].margins.expect("(0, 0) keeps its margin");
            assert!((m0.top - 14.0).abs() < 0.01);
        }
        other => panic!("expected table, got {other:?}"),
    }
}

#[test]
fn m91_t3_table_panel_disabled_in_edit_state_mode() {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    h.editor.ui.table_cell = Some((0, 0));
    assert!(
        h.editor
            .run(
                "object.add_state",
                serde_json::json!({
                    "slide": "s-intro",
                    "object": table_id,
                    "state": { "name": "Hover" },
                }),
            )
            .is_some()
    );
    h.editor.ui.editing_state = Some(crate::StateEditSession {
        slide_id: "s-intro".into(),
        object_id: table_id.clone(),
        state_name: "Hover".into(),
        selected_extra: None,
    });

    panels::open_at(&mut h.editor, Panel::Table, Some(Section::TableStyle));
    frames(&mut h, 4);
    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Table)
        .expect("Table panel drawn");
    assert!(
        h.find_text_in(crate::STATE_LOCK_TOOLTIP, panel_rect)
            .is_some(),
        "Edit-State Mode note must be shown in Table panel"
    );
    let banded_label = h
        .find_text_in("Banded rows", panel_rect)
        .expect("Banded rows label");
    h.click_at(egui::pos2(panel_rect.min.x + 145.0, banded_label.y));
    frames(&mut h, 2);

    panels::open_at(&mut h.editor, Panel::Table, Some(Section::TableLayout));
    frames(&mut h, 4);
    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Table)
        .expect("Table panel drawn");
    h.scroll_over(panel_rect.center(), -200.0);
    frames(&mut h, 2);
    let merge_pos = h
        .find_text_in("Merge right", panel_rect)
        .expect("Merge right button");
    h.click_at(merge_pos);
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    match &slide.object(&table_id).expect("table").0.kind {
        coursecraft_course::ObjectKind::Table {
            banded_rows, rows, ..
        } => {
            assert!(
                *banded_rows,
                "Banded rows must stay unchanged in state mode"
            );
            assert_eq!(
                rows[0].cells[0].col_span, 1,
                "Merge right must stay unchanged in state mode"
            );
        }
        other => panic!("expected table, got {other:?}"),
    }
}

#[test]
fn m91_t3_table_panel_covered_cell_targets_merge_owner() {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");

    assert!(
        h.editor
            .run(
                "table.merge",
                serde_json::json!({
                    "slide": "s-intro",
                    "object": table_id,
                    "row": 0,
                    "column": 0,
                    "rows": 1,
                    "columns": 2,
                }),
            )
            .is_some()
    );
    // Point selection at the covered cell (0, 1) inside the merged (0, 0)..=(0, 1) span.
    h.editor.ui.table_cell = Some((0, 1));

    panels::open_at(&mut h.editor, Panel::Table, Some(Section::TableLayout));
    frames(&mut h, 4);
    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Table)
        .expect("Table panel drawn");
    let margin_label = h
        .find_text_in("Margin top", panel_rect)
        .expect("Margin top label");
    h.set_field(egui::pos2(panel_rect.min.x + 145.0, margin_label.y), "12");
    frames(&mut h, 2);

    panels::open_at(&mut h.editor, Panel::Table, Some(Section::TableBorders));
    frames(&mut h, 4);
    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Table)
        .expect("Table panel drawn");
    let all_borders_pos = h
        .find_text_in("All borders", panel_rect)
        .expect("All borders button");
    h.click_at(all_borders_pos);
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    match &slide.object(&table_id).expect("table").0.kind {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            let m = rows[0].cells[0]
                .margins
                .expect("owner (0, 0) receives margin update");
            assert!((m.top - 12.0).abs() < 0.01);
            assert!(
                rows[0].cells[0].borders.top.is_some(),
                "owner (0, 0) receives border preset"
            );
        }
        other => panic!("expected table, got {other:?}"),
    }
}

#[test]
fn m91_t3_table_panel_pen_and_style_color_normalize_short_and_padded_hex() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    h.editor.ui.table_cell = Some((0, 0));

    // 1. Pen colour accepts trimmed 3-digit hex and dispatches canonical #RRGGBB.
    panels::open_at(&mut h.editor, Panel::Table, Some(Section::TableBorders));
    frames(&mut h, 4);
    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Table)
        .expect("Table panel drawn");
    let pen_label = h
        .find_text_in("Pen colour", panel_rect)
        .expect("Pen colour label");
    h.set_field(egui::pos2(panel_rect.min.x + 170.0, pen_label.y), " #f00 ");
    frames(&mut h, 2);
    assert_eq!(h.editor.ui.table_pen.color, "#FF0000");

    let all_borders_pos = h
        .find_text_in("All borders", panel_rect)
        .expect("All borders button");
    h.click_at(all_borders_pos);
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    match &slide.object(&table_id).expect("table").0.kind {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            let border = rows[0].cells[0]
                .borders
                .top
                .as_ref()
                .expect("border applied");
            assert_eq!(border.color.0, "#FF0000");
        }
        other => panic!("expected table, got {other:?}"),
    }

    // 2. Style colour also normalizes 3-digit padded hex for table.set_style.
    assert!(
        h.editor
            .run(
                "table.set_style",
                serde_json::json!({
                    "slide": "s-intro",
                    "object": table_id,
                    "style": { "preset": "grid", "color": "#112233" },
                }),
            )
            .is_some()
    );
    panels::open_at(&mut h.editor, Panel::Table, Some(Section::TableStyle));
    frames(&mut h, 4);
    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Table)
        .expect("Table panel drawn");
    let style_color_label = h
        .find_text_in("Style colour", panel_rect)
        .expect("Style colour label");
    h.set_field(
        egui::pos2(panel_rect.min.x + 170.0, style_color_label.y),
        " #0f0 ",
    );
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    match &slide.object(&table_id).expect("table").0.kind {
        coursecraft_course::ObjectKind::Table { style, .. } => {
            let style = style.as_ref().expect("table style set");
            assert_eq!(style.color.0, "#00FF00");
        }
        other => panic!("expected table, got {other:?}"),
    }
}

#[test]
fn m91_t3_slide_properties_theme_and_course_panels_dispatch_commands() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    frames(&mut h, 2);

    // 1. Slide Properties: edit Background colour and undo cleanly.
    let orig_bg = h
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("slide")
        .background
        .clone();
    panels::open_at(
        &mut h.editor,
        Panel::SlideProperties,
        Some(Section::SlideBackground),
    );
    frames(&mut h, 4);
    let slide_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::SlideProperties)
        .expect("SlideProperties panel drawn");
    let bg_header = h
        .find_text_in("Background", slide_rect)
        .expect("Background section header");
    let below_header = egui::Rect::from_min_max(
        egui::pos2(slide_rect.min.x, bg_header.y + 12.0),
        slide_rect.max,
    );
    let bg_label = h
        .find_text_in("Background", below_header)
        .expect("Background row label");
    h.set_field(egui::pos2(slide_rect.min.x + 170.0, bg_label.y), "#112233");
    frames(&mut h, 2);
    assert_eq!(
        h.editor
            .session
            .course
            .slide("s-intro")
            .expect("slide")
            .background
            .as_ref()
            .map(|c| c.0.as_str()),
        Some("#112233"),
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    frames(&mut h, 2);
    assert_eq!(
        h.editor
            .session
            .course
            .slide("s-intro")
            .expect("slide")
            .background,
        orig_bg,
    );

    // 2. Theme: switch Player chrome preset to Light and undo cleanly.
    let orig_mode = h.editor.session.course.theme.player.mode;
    panels::open_at(&mut h.editor, Panel::Theme, Some(Section::ThemeColors));
    frames(&mut h, 4);
    let theme_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Theme)
        .expect("Theme panel drawn");
    let light_pos = h.find_text_in("Light", theme_rect).expect("Light preset");
    h.click_at(light_pos);
    frames(&mut h, 2);
    assert_eq!(
        h.editor.session.course.theme.player.mode,
        coursecraft_course::ChromeMode::Light,
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    frames(&mut h, 2);
    assert_eq!(h.editor.session.course.theme.player.mode, orig_mode);

    // 3. Course and Player: edit Course title and undo cleanly.
    let orig_title = h.editor.session.course.title.clone();
    panels::open_at(
        &mut h.editor,
        Panel::CoursePlayer,
        Some(Section::CourseGeneral),
    );
    frames(&mut h, 4);
    let course_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::CoursePlayer)
        .expect("CoursePlayer panel drawn");
    let title_label = h
        .find_text_in("Course title", course_rect)
        .expect("Course title label");
    h.set_field(
        egui::pos2(course_rect.max.x - 40.0, title_label.y),
        "Updated Title",
    );
    frames(&mut h, 2);
    assert_eq!(h.editor.session.course.title, "Updated Title");
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    frames(&mut h, 2);
    assert_eq!(h.editor.session.course.title, orig_title);
}

#[test]
fn m91_t3_slide_theme_course_panels_reachable_on_laptop_sizes() {
    let base_course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    for (w, h_px) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = TestHarness::new_with_size(base_course.clone(), (w, h_px));
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        h.editor.selection = crate::Selection::new("s-intro");
        assert!(
            h.editor
                .run(
                    "theme.set_palette",
                    serde_json::json!({
                        "colors": [{ "name": "Brand", "color": "#224466" }]
                    }),
                )
                .is_some()
        );
        assert!(
            h.editor
                .run(
                    "resource.add",
                    serde_json::json!({
                        "title": "Guide",
                        "target": { "kind": "url", "url": "https://example.com" }
                    }),
                )
                .is_some()
        );
        assert!(
            h.editor
                .run(
                    "glossary.add",
                    serde_json::json!({
                        "term": "SCORM",
                        "definition": "Packaging standard"
                    }),
                )
                .is_some()
        );
        h.editor.ui.course_settings.open_resources = true;
        frames(&mut h, 2);

        let checks: [(Panel, Section, &[&str]); 9] = [
            (
                Panel::SlideProperties,
                Section::SlideBackground,
                &["Background", "Hide background graphics"],
            ),
            (
                Panel::SlideProperties,
                Section::SlideOptions,
                &["Slide title", "Duration"],
            ),
            (
                Panel::SlideProperties,
                Section::SlidePlayer,
                &["Next unlocks", "Player bar"],
            ),
            (Panel::Theme, Section::ThemeColors, &["Accent", "Light"]),
            (
                Panel::Theme,
                Section::ThemeFonts,
                &["Delete", "Theme fonts…", "Reset to defaults"],
            ),
            (
                Panel::CoursePlayer,
                Section::CourseGeneral,
                &["Course title", "Change…", "Add…", "Clear"],
            ),
            (Panel::CoursePlayer, Section::CoursePlayer, &["Player bar"]),
            (
                Panel::CoursePlayer,
                Section::CourseLabels,
                &["Reset All", "Live sample"],
            ),
            (
                Panel::CoursePlayer,
                Section::CourseQuiz,
                &[
                    "Enable quiz grading and passing percentage",
                    "Slides viewed",
                ],
            ),
        ];

        for (panel, section, labels) in checks {
            panels::open_at(&mut h.editor, panel, Some(section));
            frames(&mut h, 8);
            let panel_rect = h
                .editor
                .ui
                .dock
                .rect(panel)
                .unwrap_or_else(|| panic!("{panel:?} panel drawn at {w}x{h_px}"));
            if panel == Panel::CoursePlayer && section == Section::CourseLabels {
                let layers = crate::test_harness::capture_layers(&h.ctx);
                let scrolls = crate::scroll_audit::last_recorded_scrolls(&h.ctx);
                assert!(
                    !scrolls.is_empty(),
                    "CoursePlayer panel must record its outer ScrollArea at {w}x{h_px}"
                );
                let nested = crate::test_harness::check_nested_scrolls(&layers, &scrolls);
                assert!(
                    nested.is_empty(),
                    "CoursePlayer panel must have zero nested scroll areas at {w}x{h_px}: {nested:?}"
                );
            }
            for label in labels {
                let (pos, clip) =
                    find_text_clipped_in(&mut h, label, panel_rect).unwrap_or_else(|| {
                        panic!("{label} missing in {panel:?} ({section:?}) at {w}x{h_px}")
                    });
                assert!(
                    panel_rect.contains(pos) && clip.contains(pos),
                    "{label} at {pos:?} outside {panel:?} {panel_rect:?} / clip {clip:?} at {w}x{h_px}"
                );
            }
        }

        // Scroll down inside CoursePlayer › Player so Save Player… and the expanded
        // Resources & glossary rows (with their remove ✕ buttons) stay inside the panel.
        panels::open_at(
            &mut h.editor,
            Panel::CoursePlayer,
            Some(Section::CoursePlayer),
        );
        frames(&mut h, 8);
        let panel_rect = h
            .editor
            .ui
            .dock
            .rect(Panel::CoursePlayer)
            .expect("CoursePlayer panel drawn");
        let mut found_save = false;
        let mut found_remove = false;
        for _ in 0..12 {
            if let Some((pos, clip)) = find_text_clipped_in(&mut h, "Save Player…", panel_rect)
                && panel_rect.contains(pos)
                && clip.contains(pos)
            {
                found_save = true;
            }
            if let Some((pos, clip)) = find_text_clipped_in(&mut h, "✕", panel_rect)
                && panel_rect.contains(pos)
                && clip.contains(pos)
            {
                found_remove = true;
            }
            if found_save && found_remove {
                break;
            }
            h.scroll_over(panel_rect.center(), -160.0);
            frames(&mut h, 2);
        }
        assert!(
            found_save,
            "Save Player… must remain reachable inside CoursePlayer at {w}x{h_px}"
        );
        assert!(
            found_remove,
            "Resource/glossary ✕ button must remain reachable inside CoursePlayer at {w}x{h_px}"
        );
    }
}

#[test]
fn m91_t3_theme_panel_close_clears_confirm_reset() {
    let mut h = harness(true);
    panels::open_at(&mut h.editor, Panel::Theme, Some(Section::ThemeFonts));
    frames(&mut h, 8);
    let theme_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Theme)
        .expect("Theme panel drawn");
    let reset_pos = h
        .find_text_in("Reset to defaults", theme_rect)
        .expect("Reset to defaults button");
    h.click_at(reset_pos);
    frames(&mut h, 2);
    assert!(h.editor.ui.theme_dialog.confirm_reset);
    assert!(
        h.find_text("Reset theme").is_some(),
        "Reset theme confirm modal should appear"
    );

    // Closing Panel::Theme without confirming must clear the pending modal.
    panels::close(&mut h.editor, Panel::Theme);
    frames(&mut h, 3);
    assert!(!h.editor.ui.theme_dialog.confirm_reset);
    panels::open_at(&mut h.editor, Panel::Theme, Some(Section::ThemeFonts));
    frames(&mut h, 4);
    assert!(!h.editor.ui.theme_dialog.confirm_reset);
    assert!(
        h.find_text("Reset theme").is_none(),
        "Reopening Panel::Theme must not revive a stale Reset theme modal"
    );

    // Switching away to another tab in the same group also clears confirm_reset.
    let theme_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Theme)
        .expect("Theme panel drawn");
    let reset_pos = h
        .find_text_in("Reset to defaults", theme_rect)
        .expect("Reset to defaults button");
    h.click_at(reset_pos);
    frames(&mut h, 2);
    assert!(h.editor.ui.theme_dialog.confirm_reset);
    panels::open_at(
        &mut h.editor,
        Panel::CoursePlayer,
        Some(Section::CourseGeneral),
    );
    frames(&mut h, 3);
    assert!(!h.editor.ui.theme_dialog.confirm_reset);
    panels::open_at(&mut h.editor, Panel::Theme, Some(Section::ThemeFonts));
    frames(&mut h, 4);
    assert!(h.find_text("Reset theme").is_none());
}

#[test]
fn m91_t3_slide_inspector_launcher_opens_slide_properties_in_docked_and_undocked_ribbon() {
    // 1. Docked mode: Slide inspector header ↘ launcher opens Panel::SlideProperties at SlideBackground.
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    dock::reveal(&mut h.editor, Panel::Properties);
    frames(&mut h, 4);
    let slide_insp = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("SlideInspector drawn");
    // The pinned header: the tab row, then (on the Slide tab) the ↘ launcher at the right.
    let mut launcher_pos = None;
    let tabs_y = h.find_text_in("Slide", slide_insp).expect("Slide tab").y;
    for row_dy in [24.0, 28.0, 32.0, 36.0] {
        let candidate = egui::pos2(slide_insp.max.x - 24.0, tabs_y + row_dy);
        if h.probe_tooltip(candidate).as_deref() == Some("Open Slide Properties panel") {
            launcher_pos = Some(candidate);
            break;
        }
    }
    let pos = launcher_pos.expect("docked Slide inspector header must show ↘ launcher tooltip");
    h.click_at(pos);
    frames(&mut h, 4);
    assert!(
        panels::is_shown(&h.editor, Panel::SlideProperties),
        "clicking docked Slide inspector ↘ launcher opens SlideProperties"
    );

    // 2. Undocked-ribbon mode: Slide inspector header ↘ launcher opens floating SlideProperties.
    let mut h = harness(false);
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.ui.properties_tab = crate::PropertiesTab::Slide;
    frames(&mut h, 4);
    let right = h.right_panel_rect();
    let slide_tab = h
        .find_text_in("Slide", right)
        .expect("Slide inspector tab in undocked-ribbon mode");
    let mut launcher_pos = None;
    for row_dy in [24.0, 28.0, 32.0, 36.0] {
        let candidate = egui::pos2(right.max.x - 24.0, slide_tab.y + row_dy);
        if h.probe_tooltip(candidate).as_deref() == Some("Open Slide Properties panel") {
            launcher_pos = Some(candidate);
            break;
        }
    }
    let pos =
        launcher_pos.expect("undocked-ribbon Slide inspector header must show ↘ launcher tooltip");
    h.click_at(pos);
    frames(&mut h, 4);
    assert!(
        panels::is_shown(&h.editor, Panel::SlideProperties),
        "clicking undocked-ribbon Slide inspector ↘ launcher opens SlideProperties"
    );
}

fn assert_s10_ribbon_launchers() {
    let find_group = |id: &str| {
        spec::TABS
            .iter()
            .chain(spec::CONTEXT_TABS.iter().map(|c| &c.tab))
            .flat_map(|t| t.groups.iter().chain(t.map_groups.unwrap_or(&[]).iter()))
            .find(|g| g.id == id)
            .unwrap_or_else(|| panic!("ribbon group {id} missing"))
    };
    let find_item = |id: &str| {
        spec::TABS
            .iter()
            .chain(spec::CONTEXT_TABS.iter().map(|c| &c.tab))
            .flat_map(|t| t.groups.iter().chain(t.map_groups.unwrap_or(&[]).iter()))
            .flat_map(|g| g.items.iter())
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("ribbon item {id} missing"))
    };
    assert_eq!(
        find_group("insert.interactive").launcher,
        Some(Action::Ui(UiAction::PanelAt(Panel::Triggers, None)))
    );
    assert_eq!(
        find_item("insert.variables").action,
        Action::Ui(UiAction::PanelAt(Panel::Variables, None))
    );
    assert_eq!(
        find_group("slides.questions").launcher,
        Some(Action::Ui(UiAction::PanelAt(Panel::Question, None)))
    );
    assert_eq!(
        find_group("button_styles").launcher,
        Some(Action::Ui(UiAction::PanelAt(
            Panel::ShapeStyle,
            Some(Section::Fill)
        )))
    );
    assert_eq!(
        find_item("button_fmt.fill").action,
        Action::Ui(UiAction::PanelAt(Panel::ShapeStyle, Some(Section::Fill)))
    );
    assert_eq!(
        find_item("button_fmt.border").action,
        Action::Ui(UiAction::PanelAt(Panel::ShapeStyle, Some(Section::Outline)))
    );
    assert_eq!(
        find_group("picture_styles").launcher,
        Some(Action::Ui(UiAction::PanelAt(
            Panel::ShapeStyle,
            Some(Section::Fill)
        )))
    );
}

#[test]
fn m91_t3_triggers_variables_question_launchers_reveal_panels() {
    // 0. Verify ribbon spec launchers and items wired in s10.
    assert_s10_ribbon_launchers();

    // 1. Docked mode: PanelAt reveals each workspace panel and updates bottom_tab.
    let mut h = harness(true);
    for (panel, tab) in [
        (Panel::Triggers, crate::BottomTab::Triggers),
        (Panel::Variables, crate::BottomTab::Variables),
        (Panel::Question, crate::BottomTab::Question),
    ] {
        dock::set_open(&mut h.editor, panel, false);
        frames(&mut h, 2);
        assert!(!dock::is_open(&h.editor, panel));
        panels::open_at(&mut h.editor, panel, None);
        frames(&mut h, 3);
        assert!(dock::is_open(&h.editor, panel), "{panel:?} reopened");
        assert!(
            h.editor.ui.dock.rect(panel).is_some(),
            "{panel:?} brought to front"
        );
        assert_eq!(
            h.editor.ui.bottom_tab, tab,
            "docked open_at({panel:?}) must sync bottom_tab to {tab:?}"
        );
    }

    // 2. Clicking the Triggers panel header "Variables" button opens Panel::Variables.
    dock::set_open(&mut h.editor, Panel::Variables, false);
    panels::open_at(&mut h.editor, Panel::Triggers, None);
    frames(&mut h, 3);
    let triggers_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Triggers)
        .expect("Triggers panel visible");
    let vars_btn = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::Button
                && w.label.as_deref() == Some("Variables")
                && triggers_rect.contains(w.bounds.center())
        })
        .expect("Triggers header Variables button")
        .bounds
        .center();
    h.click_at(vars_btn);
    frames(&mut h, 3);
    assert!(dock::is_open(&h.editor, Panel::Variables));
    assert!(h.editor.ui.dock.rect(Panel::Variables).is_some());
    assert_eq!(h.editor.ui.bottom_tab, crate::BottomTab::Variables);

    // 3. Undocked mode: PanelAt expands a collapsed bottom bar and switches bottom_tab.
    let mut h = harness(false);
    for (panel, tab) in [
        (Panel::Triggers, crate::BottomTab::Triggers),
        (Panel::Variables, crate::BottomTab::Variables),
        (Panel::Question, crate::BottomTab::Question),
    ] {
        dock::set_edge_collapsed(&mut h.editor, dock::CollapseEdge::Bottom, true);
        frames(&mut h, 2);
        assert!(h.editor.ui.dock.collapsed.bottom);
        panels::open_at(&mut h.editor, panel, None);
        frames(&mut h, 2);
        assert!(
            !h.editor.ui.dock.collapsed.bottom,
            "undocked open_at({panel:?}) must expand collapsed bottom bar"
        );
        assert_eq!(h.editor.ui.bottom_tab, tab, "{panel:?} selects {tab:?}");
    }

    // 4. Edit-State Mode auto-reveals Panel::States and updates bottom_tab.
    let mut h = harness(true);
    let shape_id = "m91-state-shape";
    h.editor.run(
        "object.add",
        serde_json::json!({
            "slide": "s-intro",
            "id": shape_id,
            "name": "State Target",
            "frame": { "x": 40, "y": 40, "w": 120, "h": 80 },
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" }
        }),
    );
    h.editor.run(
        "object.add_state",
        serde_json::json!({
            "slide": "s-intro",
            "object": shape_id,
            "state": { "name": "Hover" }
        }),
    );
    h.editor.enter_edit_state("s-intro", shape_id, "Hover");
    assert_eq!(panels::wanted(&h.editor), Some((Panel::States, None)));
    frames(&mut h, 3);
    assert!(dock::is_open(&h.editor, Panel::States));
    assert!(h.editor.ui.dock.rect(Panel::States).is_some());
    assert_eq!(h.editor.ui.bottom_tab, crate::BottomTab::States);
    h.editor.exit_edit_state();

    // 5. Object row context menu "Size and Position…" opens Panel::Properties.
    panels::close(&mut h.editor, Panel::Properties);
    frames(&mut h, 2);
    assert!(!panels::is_shown(&h.editor, Panel::Properties));
    panels::open_at(&mut h.editor, Panel::Timeline, None);
    frames(&mut h, 3);
    let timeline_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Timeline)
        .expect("Timeline panel visible");
    let row_pos = h
        .find_text_in("State Target", timeline_rect)
        .expect("State Target row in timeline");
    h.right_click_at(row_pos);
    frames(&mut h, 2);
    let size_item = h
        .find_text_last("Size and Position…")
        .expect("Size and Position… item in object row menu");
    h.click_at(size_item);
    frames(&mut h, 3);
    assert!(panels::is_shown(&h.editor, Panel::Properties));
    assert!(h.editor.ui.dock.rect(Panel::Properties).is_some());
}

#[test]
fn m91_t3_shape_style_panel_edits_button_picture_and_picture_fill() {
    let base_course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(base_course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    let btn_id = "m91-style-btn";
    let img_id = "m91-style-img";
    let shape_id = "m91-style-shape";
    h.editor.run(
        "object.add",
        serde_json::json!({
            "slide": "s-intro",
            "id": btn_id,
            "frame": { "x": 40, "y": 40, "w": 140, "h": 48 },
            "kind": { "type": "button", "label": "Click", "fill": "#2F6FEB" }
        }),
    );
    h.editor.run(
        "object.add",
        serde_json::json!({
            "slide": "s-intro",
            "id": img_id,
            "frame": { "x": 200, "y": 40, "w": 120, "h": 90 },
            "kind": { "type": "image", "src": "missing.png", "alt": "pic" }
        }),
    );
    h.editor.run(
        "object.add",
        serde_json::json!({
            "slide": "s-intro",
            "id": shape_id,
            "frame": { "x": 40, "y": 140, "w": 120, "h": 80 },
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" }
        }),
    );

    let checkbox_on_row = |h: &mut TestHarness, row_label: &str, panel_rect: egui::Rect| {
        let label_y = h
            .find_texts(row_label)
            .into_iter()
            .filter(|p| panel_rect.contains(*p))
            .map(|p| p.y)
            .fold(None, |acc: Option<f32>, y| {
                Some(acc.map_or(y, |prev| prev.max(y)))
            })
            .unwrap_or_else(|| panic!("row label {row_label} not found in ShapeStyle"));
        h.last_widgets
            .iter()
            .find(|w| {
                w.role == egui::accesskit::Role::CheckBox
                    && panel_rect.contains(w.bounds.center())
                    && (w.bounds.center().y - label_y).abs() < 16.0
            })
            .unwrap_or_else(|| panic!("checkbox for row {row_label} not found in ShapeStyle"))
            .bounds
            .center()
    };

    let combo_on_row = |h: &mut TestHarness, row_label: &str, panel_rect: egui::Rect| {
        let label_y = h
            .find_text_in(row_label, panel_rect)
            .unwrap_or_else(|| panic!("row label {row_label} not found in ShapeStyle"))
            .y;
        h.last_widgets
            .iter()
            .find(|w| {
                w.role == egui::accesskit::Role::ComboBox
                    && panel_rect.contains(w.bounds.center())
                    && (w.bounds.center().y - label_y).abs() < 16.0
            })
            .unwrap_or_else(|| panic!("combo for row {row_label} not found in ShapeStyle"))
            .bounds
            .center()
    };

    // 1. Button in ShapeStyle: edit Fill type (Solid -> Linear gradient) and toggle Outline on.
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some(btn_id.into());
    panels::open_at(&mut h.editor, Panel::ShapeStyle, Some(Section::Fill));
    frames(&mut h, 4);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::ShapeStyle)
        .expect("ShapeStyle open for Button");
    assert!(
        h.find_text_in("only for shapes", rect).is_none(),
        "Button must not fall back to notice"
    );
    let fill_combo = combo_on_row(&mut h, "Fill type", rect);
    h.click_at(fill_combo);
    frames(&mut h, 2);
    let lin_pos = h
        .find_text_last("Linear gradient")
        .expect("Linear gradient option");
    h.click_at(lin_pos);
    frames(&mut h, 3);
    let btn_outline_cb = checkbox_on_row(&mut h, "Outline", rect);
    h.click_at(btn_outline_cb);
    frames(&mut h, 3);
    let (btn_obj, _) = h
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("slide")
        .object(btn_id)
        .expect("button");
    match &btn_obj.kind {
        coursecraft_course::ObjectKind::Button {
            fill_style,
            outline,
            ..
        } => {
            assert!(
                matches!(
                    fill_style,
                    Some(coursecraft_course::FillStyle::Linear { .. })
                ),
                "Button Fill type edit in ShapeStyle must set Linear fill_style, got {fill_style:?}"
            );
            assert!(
                outline.is_some(),
                "Button Outline toggle in ShapeStyle must set outline"
            );
        }
        other => panic!("expected Button, got {other:?}"),
    }

    // 2. Picture (Image) in ShapeStyle: edit Frame, Image shape, Outline, and Show reflection.
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some(img_id.into());
    panels::open_at(&mut h.editor, Panel::ShapeStyle, Some(Section::Fill));
    frames(&mut h, 4);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::ShapeStyle)
        .expect("ShapeStyle open for Image");
    assert!(
        h.find_text_in("only for shapes", rect).is_none(),
        "Image must not fall back to notice"
    );
    let frame_combo = combo_on_row(&mut h, "Frame", rect);
    h.click_at(frame_combo);
    frames(&mut h, 2);
    let frame_choice = h
        .find_text_last("Instant print")
        .expect("Instant print frame option");
    h.click_at(frame_choice);
    frames(&mut h, 3);

    let shape_combo = combo_on_row(&mut h, "Image shape", rect);
    h.click_at(shape_combo);
    frames(&mut h, 2);
    let ellipse_choice = h
        .find_text_last("Ellipse")
        .expect("Ellipse image shape option");
    h.click_at(ellipse_choice);
    frames(&mut h, 3);

    let img_outline_cb = checkbox_on_row(&mut h, "Outline", rect);
    h.click_at(img_outline_cb);
    frames(&mut h, 3);

    let mut refl_pos = None;
    for _ in 0..8 {
        if let Some((pos, clip)) = find_text_clipped_in(&mut h, "Show reflection", rect)
            && rect.contains(pos)
            && clip.contains(pos)
        {
            refl_pos = Some(pos);
            break;
        }
        h.scroll_over(rect.center(), -160.0);
        frames(&mut h, 2);
    }
    h.click_at(refl_pos.expect("Show reflection checkbox visible in ShapeStyle"));
    frames(&mut h, 3);

    let (img_obj, _) = h
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("slide")
        .object(img_id)
        .expect("image");
    match &img_obj.kind {
        coursecraft_course::ObjectKind::Image {
            frame,
            shape,
            outline,
            reflection,
            ..
        } => {
            assert_eq!(
                frame.as_ref().map(|f| f.kind),
                Some(coursecraft_course::FrameKind::InstantPhoto),
                "Picture Frame picker must apply InstantPhoto frame"
            );
            assert_eq!(
                *shape,
                Some(coursecraft_course::ShapeKind::Ellipse),
                "Picture Image shape picker must apply Ellipse"
            );
            assert!(outline.is_some(), "Picture Outline toggle must set outline");
            assert!(
                reflection.is_some(),
                "Picture Show reflection toggle must set reflection"
            );
        }
        other => panic!("expected Image, got {other:?}"),
    }

    // 3. Shape picture-fill request with no course images emits PickImage + PendingImagePick.
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some(shape_id.into());
    h.editor.pending_image_pick = None;
    panels::open_at(&mut h.editor, Panel::ShapeStyle, Some(Section::Fill));
    frames(&mut h, 4);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::ShapeStyle)
        .expect("ShapeStyle open for Shape");
    assert!(
        h.editor.ui.dock.rect(Panel::Properties).is_none(),
        "ShapeStyle must cover Format in docked mode"
    );
    let fill_combo = combo_on_row(&mut h, "Fill type", rect);
    h.click_at(fill_combo);
    frames(&mut h, 2);
    let pic_option = h.find_text_last("Picture").expect("Picture fill option");
    let mut requests = h.click_at_requests(pic_option);
    requests.extend(h.idle_frame());
    assert!(
        matches!(
            h.editor.pending_image_pick,
            Some(crate::PendingImagePick::PictureFill { ref object, .. }) if object == shape_id
        ),
        "Fill type > Picture with no course images must set PendingImagePick::PictureFill"
    );
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, crate::EditorRequest::PickImage)),
        "Fill type > Picture with no course images must emit EditorRequest::PickImage"
    );

    // 4. Regression (Finding 1): importing a new picture while ShapeStyle covers Format
    // refreshes properties_lists.media_names so Fill type > Picture applies it immediately.
    h.editor.pending_image_pick = None;
    h.editor.media.push(
        "fresh-fill.png".to_owned(),
        std::sync::Arc::from(b"png".as_slice()),
    );
    frames(&mut h, 2);
    assert!(
        h.editor.ui.dock.rect(Panel::Properties).is_none(),
        "Format still covered by ShapeStyle"
    );
    let fill_combo = combo_on_row(&mut h, "Fill type", rect);
    h.click_at(fill_combo);
    frames(&mut h, 2);
    let pic_option = h.find_text_last("Picture").expect("Picture fill option");
    h.click_at(pic_option);
    frames(&mut h, 3);
    let (shape_obj, _) = h
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("slide")
        .object(shape_id)
        .expect("shape");
    match &shape_obj.kind {
        coursecraft_course::ObjectKind::Shape { fill_style, .. } => {
            assert!(
                matches!(
                    fill_style,
                    Some(coursecraft_course::FillStyle::Picture { src, .. })
                        if src == "fresh-fill.png"
                ),
                "Shape Fill type > Picture must pick imported image immediately, got {fill_style:?}"
            );
        }
        other => panic!("expected Shape, got {other:?}"),
    }
    assert!(
        h.find_text_in("fresh-fill.png", rect).is_some(),
        "Image dropdown in ShapeStyle must list newly imported course picture"
    );
}

/// Scroll the panel at `rect` (down, then back up) until `label` is drawn well inside it,
/// its whole row in view and not cut by the panel's edge.
fn scroll_label_into_view(h: &mut TestHarness, rect: egui::Rect, label: &str) {
    for dy in std::iter::repeat_n(-40.0, 40).chain(std::iter::repeat_n(40.0, 80)) {
        if h.find_text_in(label, rect.shrink2(egui::vec2(0.0, 24.0)))
            .is_some()
        {
            return;
        }
        h.scroll_over(rect.center(), dy);
    }
}

fn assert_panel_controls_reachable(
    h: &mut TestHarness,
    panel: Panel,
    labels: &[&str],
    w: f32,
    h_px: f32,
) {
    let is_interactive = |role: egui::accesskit::Role| {
        matches!(
            role,
            egui::accesskit::Role::Button
                | egui::accesskit::Role::CheckBox
                | egui::accesskit::Role::ComboBox
                | egui::accesskit::Role::TextInput
                | egui::accesskit::Role::SpinButton
                | egui::accesskit::Role::Slider
                | egui::accesskit::Role::RadioButton
        )
    };
    let rect = h
        .editor
        .ui
        .dock
        .rect(panel)
        .unwrap_or_else(|| panic!("{panel:?} dock rect missing at {w}x{h_px}"));
    let layers = crate::test_harness::capture_layers(&h.ctx);
    let scrolls = crate::scroll_audit::last_recorded_scrolls(&h.ctx);
    let nested = crate::test_harness::check_nested_scrolls(&layers, &scrolls);
    assert!(
        nested.is_empty(),
        "{panel:?} must have zero nested scroll areas at {w}x{h_px}: {nested:?}"
    );
    let interactive_in_panel: Vec<(egui::accesskit::Role, Option<String>, egui::Rect)> = h
        .last_widgets
        .iter()
        .filter(|widget| is_interactive(widget.role) && rect.contains(widget.bounds.center()))
        .map(|widget| (widget.role, widget.label.clone(), widget.bounds))
        .collect();
    assert!(
        interactive_in_panel.len() >= 3,
        "{panel:?} must expose interactive controls inside {rect:?} at {w}x{h_px}, found {}",
        interactive_in_panel.len()
    );
    for (role, label, bounds) in &interactive_in_panel {
        assert!(
            bounds.min.x >= rect.min.x - 1.5 && bounds.max.x <= rect.max.x + 1.5,
            "widget {role:?} ({label:?}) at {bounds:?} overflows {panel:?} horizontally {rect:?} at {w}x{h_px}",
        );
    }
    for label in labels {
        // The panel is a scroll area: a control is reachable when scrolling brings it in.
        scroll_label_into_view(h, rect, label);
        let interactive_in_panel: Vec<(egui::accesskit::Role, Option<String>, egui::Rect)> = h
            .last_widgets
            .iter()
            .filter(|widget| is_interactive(widget.role) && rect.contains(widget.bounds.center()))
            .map(|widget| (widget.role, widget.label.clone(), widget.bounds))
            .collect();
        let shapes = h.frame_shapes(Vec::new());
        let mut matches = Vec::new();
        fn collect_text(
            shape: &egui::epaint::Shape,
            label: &str,
            in_rect: egui::Rect,
            clip: egui::Rect,
            out: &mut Vec<(egui::Pos2, egui::Rect)>,
        ) {
            match shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                    let center = crate::test_harness::text_center(t);
                    if in_rect.contains(center) {
                        out.push((center, clip));
                    }
                }
                egui::epaint::Shape::Vec(v) => {
                    for s in v {
                        collect_text(s, label, in_rect, clip, out);
                    }
                }
                _ => {}
            }
        }
        for cs in &shapes {
            collect_text(&cs.shape, label, rect, cs.clip_rect, &mut matches);
        }
        let (pos, clip) = matches
            .into_iter()
            .max_by(|(a, _), (b, _)| a.y.total_cmp(&b.y))
            .unwrap_or_else(|| panic!("{label} missing in {panel:?} at {w}x{h_px}"));
        assert!(
            clip.contains(pos),
            "{label} at {pos:?} clipped outside {clip:?} in {panel:?} at {w}x{h_px}"
        );
        let (role, _, bounds) = interactive_in_panel
            .iter()
            .find(|(_, _, bounds)| (bounds.center().y - pos.y).abs() < 20.0)
            .unwrap_or_else(|| {
                panic!("no interactive control on {label:?} row in {panel:?} at {w}x{h_px}")
            });
        assert!(
            rect.expand(1.5).contains_rect(*bounds),
            "control for {label:?} ({role:?}) at {bounds:?} overflows {panel:?} {rect:?} at {w}x{h_px}",
        );
    }
}

#[test]
fn m91_t3_shape_style_and_size_panels_reachable_on_laptop_sizes() {
    let base_course = Course::from_json(HELLO_COURSE).expect("hello course parses");

    for (w, h_px) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = TestHarness::new_with_size(base_course.clone(), (w, h_px));
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        for (id, kind) in [
            (
                "s-shape",
                serde_json::json!({ "type": "shape", "shape": "rectangle", "fill": "#3B82F6" }),
            ),
            (
                "s-btn",
                serde_json::json!({ "type": "button", "label": "Go", "fill": "#2F6FEB" }),
            ),
            (
                "s-img",
                serde_json::json!({ "type": "image", "src": "pic.png", "alt": "pic" }),
            ),
        ] {
            h.editor.run(
                "object.add",
                serde_json::json!({
                    "slide": "s-intro",
                    "id": id,
                    "frame": { "x": 40, "y": 40, "w": 120, "h": 80 },
                    "kind": kind
                }),
            );
        }

        for (id, labels) in [
            ("s-shape", &["Fill", "Fill type", "Outline"][..]),
            ("s-btn", &["Fill", "Fill type", "Outline"][..]),
            ("s-img", &["Frame", "Image shape", "Outline"][..]),
        ] {
            h.editor.selection = crate::Selection::new("s-intro");
            h.editor.selection.object = Some(id.into());
            panels::open_at(&mut h.editor, Panel::ShapeStyle, Some(Section::Fill));
            frames(&mut h, 4);
            assert_panel_controls_reachable(&mut h, Panel::ShapeStyle, labels, w, h_px);
        }

        h.editor.selection = crate::Selection::new("s-intro");
        h.editor.selection.object = Some("s-shape".into());
        panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectSize));
        frames(&mut h, 4);
        assert_panel_controls_reachable(
            &mut h,
            Panel::Properties,
            &["Position", "Size", "Rotation"],
            w,
            h_px,
        );
        panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectSize));
        frames(&mut h, 6);
        assert_panel_controls_reachable(
            &mut h,
            Panel::Properties,
            &["Lock aspect ratio", "From", "Flip"],
            w,
            h_px,
        );
    }
}

fn assert_text_panel_tab_stops_edits(h: &mut TestHarness, obj_id: &str) {
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::Paragraph));
    frames(h, 4);
    let panel_rect = h.editor.ui.dock.rect(Panel::Text).expect("Text panel rect");
    let interval_label = h
        .find_text_in("Tab interval", panel_rect)
        .expect("Tab interval label");
    let interval_field = egui::pos2(panel_rect.min.x + 150.0, interval_label.y);
    let u_blur = h.editor.undo_len_for_test();
    h.click_at(interval_field);
    frames(h, 1);
    h.click_at(interval_label);
    frames(h, 2);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u_blur,
        "unchanged Tab interval blur must not push an undo step"
    );
    h.drag_value_by(interval_field, 24.0, 6);
    frames(h, 2);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u_blur + 1,
        "dragging Tab interval = 1 undo step"
    );
    let title = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object(obj_id))
        .expect("title")
        .0;
    let coursecraft_course::ObjectKind::Text { paragraphs, .. } = &title.kind else {
        panic!("expected text object");
    };
    let def_tab = paragraphs[0].default_tab_stop.expect("default_tab_stop");
    assert!(
        (def_tab - 48.0).abs() > 0.5,
        "dragged Tab interval: {def_tab}"
    );

    let u_add = h.editor.undo_len_for_test();
    let add_tab = h
        .find_text_in("+ Add", panel_rect)
        .expect("+ Add tab stop button");
    h.click_at(add_tab);
    frames(h, 2);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u_add + 1,
        "+ Add tab stop = 1 undo step"
    );

    let tab_stops_label = h
        .find_text_in("Tab stops", panel_rect)
        .expect("Tab stops label");
    let existing_stop_field = egui::pos2(panel_rect.min.x + 150.0, tab_stops_label.y);
    let u_edit_stop = h.editor.undo_len_for_test();
    h.set_field(existing_stop_field, "120");
    frames(h, 2);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u_edit_stop + 1,
        "editing existing tab stop pos = 1 undo step"
    );
    let title = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object(obj_id))
        .expect("title")
        .0;
    let coursecraft_course::ObjectKind::Text { paragraphs, .. } = &title.kind else {
        panic!("expected text object");
    };
    assert_eq!(paragraphs[0].tab_stops.len(), 1);
    assert!(
        (paragraphs[0].tab_stops[0].pos - 120.0).abs() < 0.05,
        "existing tab stop pos should update to 120, got {}",
        paragraphs[0].tab_stops[0].pos
    );

    let u_rm = h.editor.undo_len_for_test();
    let remove_btn = h
        .find_text_in("×", panel_rect)
        .expect("remove tab stop × button");
    h.click_at(remove_btn);
    frames(h, 2);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u_rm + 1,
        "removing tab stop = 1 undo step"
    );
    let title = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object(obj_id))
        .expect("title")
        .0;
    let coursecraft_course::ObjectKind::Text { paragraphs, .. } = &title.kind else {
        panic!("expected text object");
    };
    assert!(
        paragraphs.first().is_none_or(|p| p.tab_stops.is_empty()),
        "removing tab stop must empty tab_stops"
    );
}

fn assert_text_panel_columns_and_undo(h: &mut TestHarness, obj_id: &str, u0: usize) {
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::TextBox));
    frames(h, 4);
    let panel_rect = h.editor.ui.dock.rect(Panel::Text).expect("Text panel rect");
    let cols_combo = h.find_text_in("1", panel_rect).expect("Columns combo");
    let u_cols = h.editor.undo_len_for_test();
    h.click_at(cols_combo);
    frames(h, 2);
    let two_cols = h.find_text_last("2").expect("2 columns option");
    h.click_at(two_cols);
    frames(h, 2);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u_cols + 1,
        "Columns = 1 undo step"
    );

    let gap_label = h
        .find_text_in("Column gap", panel_rect)
        .expect("Column gap label");
    let gap_field = egui::pos2(panel_rect.min.x + 150.0, gap_label.y);
    let u_gap_blur = h.editor.undo_len_for_test();
    h.click_at(gap_field);
    frames(h, 1);
    h.click_at(gap_label);
    frames(h, 2);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u_gap_blur,
        "unchanged Column gap blur must push 0 undo steps"
    );
    h.set_field(gap_field, "28");
    frames(h, 2);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u_gap_blur + 1,
        "Column gap edit = 1 undo step"
    );
    let title = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object(obj_id))
        .expect("title")
        .0;
    let coursecraft_course::ObjectKind::Text { style, runs, .. } = &title.kind else {
        panic!("expected text object");
    };
    assert_eq!(style.columns, 2);
    assert_eq!(style.column_gap, Some(28.0));
    assert!(
        runs.iter()
            .any(|r| r.caps == Some(coursecraft_course::TextCaps::AllCaps)),
        "expected AllCaps on run, got {runs:?}"
    );

    assert!(h.editor.session.undo().is_ok()); // undo column_gap
    assert!(h.editor.session.undo().is_ok()); // undo columns
    let title = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object(obj_id))
        .expect("title")
        .0;
    let coursecraft_course::ObjectKind::Text { style, .. } = &title.kind else {
        panic!("expected text object");
    };
    assert_eq!(style.columns, 1, "undo must restore columns = 1");
    assert_eq!(
        style.column_gap, None,
        "undo must restore column_gap = None"
    );

    while h.editor.undo_len_for_test() > u0 {
        assert!(h.editor.session.undo().is_ok());
    }
    let title = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object(obj_id))
        .expect("title")
        .0;
    let coursecraft_course::ObjectKind::Text { runs, style, .. } = &title.kind else {
        panic!("expected text object");
    };
    assert_eq!(style.caps, coursecraft_course::TextCaps::None);
    assert!(
        runs.iter().all(|r| r.caps.is_none()),
        "undoing back to u0 must clear AllCaps, got {runs:?}"
    );
}

#[test]
fn m91_t4_text_panel_edits_caps_underline_tabs_and_columns() {
    let mut h = harness(true);
    select_title(&mut h);
    let obj_id = h.editor.selection.object.clone().expect("selected title");
    frames(&mut h, 3);

    // 0. Format › Text ↘ launcher opens Panel::Text.
    let prop_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Format panel rect");
    let text_hdr = h
        .find_text_in("Text", prop_rect)
        .expect("Text section header in Format panel");
    h.click_at(egui::pos2(prop_rect.max.x - 22.0, text_hdr.y));
    frames(&mut h, 4);
    assert!(
        dock::is_open(&h.editor, Panel::Text),
        "Format › Text ↘ must open Panel::Text"
    );

    // 1. Caps: change to All caps via UI ComboBox.
    let panel_rect = h.editor.ui.dock.rect(Panel::Text).expect("Text panel rect");
    let caps_label = h.find_text_in("Caps", panel_rect).expect("Caps label");
    let caps_combo = h
        .find_texts("None")
        .into_iter()
        .find(|p| panel_rect.contains(*p) && (p.y - caps_label.y).abs() < 16.0)
        .expect("Caps combo");
    let u0 = h.editor.undo_len_for_test();
    h.click_at(caps_combo);
    frames(&mut h, 2);
    let all_caps = h.find_text("All caps").expect("All caps option");
    h.click_at(all_caps);
    frames(&mut h, 2);
    assert_eq!(h.editor.undo_len_for_test(), u0 + 1, "Caps = 1 undo step");

    // 2. Underline style + colour + Reset via UI.
    let ul_label = h
        .find_text_in("Underline", panel_rect)
        .expect("Underline label");
    let ul_combo = h
        .find_texts("None")
        .into_iter()
        .find(|p| panel_rect.contains(*p) && (p.y - ul_label.y).abs() < 16.0)
        .expect("Underline combo");
    let u1 = h.editor.undo_len_for_test();
    h.click_at(ul_combo);
    frames(&mut h, 2);
    let wavy = h.find_text("Wavy").expect("Wavy underline option");
    h.click_at(wavy);
    frames(&mut h, 2);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u1 + 1,
        "Underline style = 1 undo step"
    );
    h.editor.run(
        "text.style_range",
        serde_json::json!({
            "slide": "s-intro",
            "object": &obj_id,
            "start": 0,
            "end": 0,
            "underline_color": "#FF0000",
        }),
    );
    frames(&mut h, 2);
    let reset_btn = h
        .find_text_in("Reset", panel_rect)
        .expect("Underline Reset button");
    let u_color = h.editor.undo_len_for_test();
    h.click_at(reset_btn);
    frames(&mut h, 2);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u_color + 1,
        "Underline Reset = 1 undo step"
    );
    let title = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object(&obj_id))
        .expect("title")
        .0;
    let coursecraft_course::ObjectKind::Text { runs, .. } = &title.kind else {
        panic!("expected text object");
    };
    assert!(
        runs.iter().all(|r| r.underline_color.is_none()),
        "Reset must clear underline_color, got {runs:?}"
    );
    assert!(
        runs.iter()
            .any(|r| r.underline_style == Some(coursecraft_course::UnderlineStyle::Wavy)),
        "expected Wavy underline_style, got {runs:?}"
    );

    assert_text_panel_tab_stops_edits(&mut h, &obj_id);
    assert_text_panel_columns_and_undo(&mut h, &obj_id, u0);
}

#[test]
fn m91_t4_text_panel_edit_state_routing_and_button_disabled() {
    let mut h = harness(true);
    select_title(&mut h);
    let obj_id = h.editor.selection.object.clone().expect("selected title");

    // Edit-State Mode routing for caps, underline_style (inferring underline: true),
    // columns, column_gap, tab_stops, default_tab_stop.
    let view = crate::state_text_route::StateTextView {
        style: &coursecraft_course::TextStyle::default(),
        runs: std::borrow::Cow::Borrowed(&[]),
        paragraphs: &[],
        text: std::borrow::Cow::Borrowed("Hello"),
    };
    let styled = crate::state_text_route::patch_for(
        &(
            "text.style_range",
            serde_json::json!({
                "slide": "s-intro",
                "object": &obj_id,
                "start": 0,
                "end": 0,
                "caps": "small_caps",
                "underline_style": "dashed",
            }),
        ),
        &view,
    )
    .expect("style_range patch");
    let patched_runs: Vec<coursecraft_course::TextRun> =
        serde_json::from_value(styled["runs"].clone()).expect("runs json");
    assert_eq!(
        patched_runs[0].caps,
        Some(coursecraft_course::TextCaps::SmallCaps)
    );
    assert_eq!(
        patched_runs[0].underline,
        Some(true),
        "underline_style without explicit underline must infer underline: true"
    );
    assert_eq!(
        patched_runs[0].underline_style,
        Some(coursecraft_course::UnderlineStyle::Dashed)
    );

    let para_patch = crate::state_text_route::patch_for(
        &(
            "text.set_paragraph",
            serde_json::json!({
                "slide": "s-intro",
                "object": &obj_id,
                "columns": 3,
                "column_gap": 24.0,
            }),
        ),
        &view,
    )
    .expect("set_paragraph patch");
    assert_eq!(para_patch["text_style"]["columns"], 3);
    assert_eq!(para_patch["text_style"]["column_gap"], 24.0);

    let paras_patch = crate::state_text_route::patch_for(
        &(
            "text.set_paragraphs",
            serde_json::json!({
                "slide": "s-intro",
                "object": &obj_id,
                "default_tab_stop": 64.0,
                "tab_stops": [{ "pos": 100.0, "kind": "right" }],
            }),
        ),
        &view,
    )
    .expect("set_paragraphs patch");
    assert_eq!(paras_patch["paragraphs"][0]["default_tab_stop"], 64.0);
    assert_eq!(paras_patch["paragraphs"][0]["tab_stops"][0]["pos"], 100.0);

    // Button Edit-State Mode keeps Caps and Underline drawn (disabled) in Panel::Text.
    h.editor.run(
        "object.add",
        serde_json::json!({
            "slide": "s-intro",
            "id": "t4-btn",
            "frame": { "x": 40, "y": 40, "w": 140, "h": 48 },
            "kind": { "type": "button", "label": "Next", "fill": "#2F6FEB" },
        }),
    );
    h.editor.run(
        "object.add_state",
        serde_json::json!({ "slide": "s-intro", "object": "t4-btn", "name": "Hover" }),
    );
    h.editor.selection.object = Some("t4-btn".into());
    h.editor.ui.editing_state = Some(crate::StateEditSession {
        slide_id: "s-intro".into(),
        object_id: "t4-btn".into(),
        state_name: "Hover".into(),
        selected_extra: None,
    });
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::Font));
    frames(&mut h, 4);
    let panel_rect = h.editor.ui.dock.rect(Panel::Text).expect("Text panel rect");
    assert!(
        h.find_text_in("Caps", panel_rect).is_some(),
        "Button Edit-State Mode must still draw Caps (disabled)"
    );
    assert!(
        h.find_text_in("Underline", panel_rect).is_some(),
        "Button Edit-State Mode must still draw Underline (disabled)"
    );
}

#[test]
fn m91_t4_text_panel_mixed_runs_and_pending_caret_style() {
    let mut h = harness(true);
    select_title(&mut h);
    let obj_id = h.editor.selection.object.clone().expect("selected title");
    h.editor.run(
        "text.set",
        serde_json::json!({
            "slide": "s-intro",
            "object": &obj_id,
            "text": "Hello world",
        }),
    );
    h.editor.run(
        "text.style_range",
        serde_json::json!({
            "slide": "s-intro",
            "object": &obj_id,
            "start": 0,
            "end": 6,
            "caps": "all_caps",
            "underline": true,
            "underline_style": "wavy",
            "underline_color": "#FF0000",
        }),
    );
    panels::open_at(&mut h.editor, Panel::Text, Some(Section::Font));
    frames(&mut h, 4);

    let panel_rect = h.editor.ui.dock.rect(Panel::Text).expect("Text panel rect");
    let caps_label = h.find_text_in("Caps", panel_rect).expect("Caps label");
    let ul_label = h
        .find_text_in("Underline", panel_rect)
        .expect("Underline label");
    let mixed = h.find_texts("Mixed");
    assert!(
        mixed
            .iter()
            .any(|p| panel_rect.contains(*p) && (p.y - caps_label.y).abs() < 16.0),
        "Caps combo must show Mixed across multi-run WholeObject, found {mixed:?}"
    );
    assert!(
        mixed
            .iter()
            .any(|p| panel_rect.contains(*p) && (p.y - ul_label.y).abs() < 16.0),
        "Underline combo must show Mixed across multi-run WholeObject, found {mixed:?}"
    );

    // Seed a stale PendingCaretStyle for another object, enter inline caret edit on obj_id
    // inside the plain "world" run (cursor 9), and change Caps via Panel::Text; the stale entry
    // must be replaced, not mutated.
    let live_runs = match &h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object(&obj_id))
        .expect("title")
        .0
        .kind
    {
        coursecraft_course::ObjectKind::Text { runs, .. } => runs.clone(),
        _ => panic!("expected text"),
    };
    h.editor.ui.properties.pending_caret_style = Some(crate::properties::PendingCaretStyle {
        slide: "s-intro".into(),
        object: "other-obj".into(),
        cell: None,
        cursor: 0,
        patch: coursecraft_course::TextRunPatch {
            bold: Some(true),
            ..Default::default()
        },
    });
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: obj_id.clone(),
        buffer: "Hello world".into(),
        original: "Hello world".into(),
        is_button: false,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs,
        live_paragraphs: Vec::new(),
        last_revision: h.editor.session.revision,
        state_name: None,
        extra_id: None,
    });
    h.editor.ui.inline_edit_selection = Some(("s-intro".into(), obj_id.clone(), None, 9));
    h.editor.ui.properties.inline_selection = Some(("s-intro".into(), obj_id.clone(), None, 9));
    frames(&mut h, 2);

    let caps_combo = h
        .find_texts("None")
        .into_iter()
        .find(|p| panel_rect.contains(*p) && (p.y - caps_label.y).abs() < 16.0)
        .expect("Caps combo at caret on plain run");
    h.click_at(caps_combo);
    frames(&mut h, 2);
    let small_caps = h.find_text("Small caps").expect("Small caps option");
    h.click_at(small_caps);
    frames(&mut h, 2);

    let pending = h
        .editor
        .ui
        .properties
        .pending_caret_style
        .as_ref()
        .expect("pending caret style");
    assert_eq!(pending.object, obj_id, "must replace stale object entry");
    assert_eq!(
        pending.patch.bold, None,
        "stale patch fields must not bleed into current object"
    );
    assert_eq!(
        pending.patch.caps,
        Some(coursecraft_course::TextCaps::SmallCaps)
    );

    // Pending caret underline: Some(true) without underline_style on the plain run reports Single.
    let cursor = pending.cursor;
    h.editor.ui.inline_edit_selection = Some(("s-intro".into(), obj_id.clone(), None, cursor));
    h.editor.ui.properties.inline_selection =
        Some(("s-intro".into(), obj_id.clone(), None, cursor));
    h.editor.ui.properties.pending_caret_style = Some(crate::properties::PendingCaretStyle {
        slide: "s-intro".into(),
        object: obj_id.clone(),
        cell: None,
        cursor,
        patch: coursecraft_course::TextRunPatch {
            underline: Some(true),
            ..Default::default()
        },
    });
    let st_on = crate::text_format::state(&h.editor).expect("text_format state");
    assert_eq!(
        st_on.underline_style,
        Some(coursecraft_course::UnderlineStyle::Single)
    );
    frames(&mut h, 2);
    assert!(
        h.find_texts("Single")
            .into_iter()
            .any(|p| panel_rect.contains(p) && (p.y - ul_label.y).abs() < 16.0),
        "Panel::Text Underline must show Single when pending caret has underline = Some(true)"
    );

    // Pending caret underline: Some(false) without underline_style on the Wavy run (cursor 3)
    // must clear underline_style to None.
    h.editor.ui.inline_edit_selection = Some(("s-intro".into(), obj_id.clone(), None, 3));
    h.editor.ui.properties.inline_selection = Some(("s-intro".into(), obj_id.clone(), None, 3));
    h.editor.ui.properties.pending_caret_style = Some(crate::properties::PendingCaretStyle {
        slide: "s-intro".into(),
        object: obj_id,
        cell: None,
        cursor: 3,
        patch: coursecraft_course::TextRunPatch {
            underline: Some(false),
            ..Default::default()
        },
    });
    let st_off = crate::text_format::state(&h.editor).expect("text_format state");
    assert_eq!(st_off.underline_style, None);
}

#[test]
fn m91_t4_inline_text_editor_tab_key_inserts_tab() {
    let mut h = harness(false);
    select_title(&mut h);
    let title_id = h.editor.selection.object.clone().expect("selected title");
    start_editing_title(&mut h);
    frames(&mut h, 3);
    assert!(h.editor.ui.inline_edit.is_some(), "inline edit active");
    h.press(egui::Key::Tab, egui::Modifiers::NONE);
    frames(&mut h, 2);
    let edit = h
        .editor
        .ui
        .inline_edit
        .as_ref()
        .expect("inline edit remains focused after Tab");
    assert!(
        edit.buffer.contains('\t'),
        "expected Tab key to insert '\\t', got {:?}",
        edit.buffer
    );
    // Committing persists the inserted tab in the course model.
    crate::canvas::commit_inline_edit(&mut h.editor);
    frames(&mut h, 2);
    let title_obj = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object(&title_id))
        .expect("title object")
        .0;
    if let coursecraft_course::ObjectKind::Text { text, .. } = &title_obj.kind {
        assert!(
            text.contains('\t'),
            "committed text must contain '\\t', got {text:?}"
        );
    } else {
        panic!("expected text object");
    }

    // Table cell editing must still move to the next cell on Tab.
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: table_id,
        buffer: "A1".into(),
        original: String::new(),
        is_button: false,
        is_shape: false,
        cell: Some((0, 0)),
        just_entered: true,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: h.editor.session.revision,
        state_name: None,
        extra_id: None,
    });
    frames(&mut h, 2);
    h.press(egui::Key::Tab, egui::Modifiers::NONE);
    frames(&mut h, 2);
    let next_edit = h
        .editor
        .ui
        .inline_edit
        .as_ref()
        .expect("table inline edit moves to next cell");
    assert_eq!(
        next_edit.cell,
        Some((0, 1)),
        "Tab in table cell (0, 0) must advance to (0, 1)"
    );
    assert!(
        !next_edit.buffer.contains('\t'),
        "table cell Tab must navigate instead of inserting '\\t'"
    );
}

#[test]
fn m91_t4_text_panel_reachable_on_laptop_sizes() {
    let base_course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    for (w, h_px) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = TestHarness::new_with_size(base_course.clone(), (w, h_px));
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        select_title(&mut h);
        let obj_id = h.editor.selection.object.clone().expect("selected title");
        // Seed an existing tab stop so × is rendered alongside + Add.
        h.editor.run(
            "text.set_paragraphs",
            serde_json::json!({
                "slide": "s-intro",
                "object": &obj_id,
                "tab_stops": [{ "pos": 96.0, "kind": "left" }],
            }),
        );
        panels::open_at(&mut h.editor, Panel::Text, Some(Section::Font));
        frames(&mut h, 4);
        assert_panel_controls_reachable(&mut h, Panel::Text, &["Caps", "Underline"], w, h_px);
        let font_rect = h.editor.ui.dock.rect(Panel::Text).expect("Text panel rect");
        scroll_label_into_view(&mut h, font_rect, "Reset");
        let reset_pos = h
            .find_text_in("Reset", font_rect)
            .expect("Underline Reset visible inside Panel::Text");
        assert!(
            font_rect.contains(reset_pos),
            "Underline Reset {reset_pos:?} must stay inside {font_rect:?} at {w}x{h_px}"
        );

        panels::open_at(&mut h.editor, Panel::Text, Some(Section::Paragraph));
        frames(&mut h, 4);
        assert_panel_controls_reachable(
            &mut h,
            Panel::Text,
            &["Tab interval", "Tab stops", "+ Add"],
            w,
            h_px,
        );
        let para_rect = h.editor.ui.dock.rect(Panel::Text).expect("Text panel rect");
        for btn in ["×", "+ Add"] {
            scroll_label_into_view(&mut h, para_rect, btn);
            let pos = h
                .find_text_in(btn, para_rect)
                .unwrap_or_else(|| panic!("{btn:?} must be inside Panel::Text at {w}x{h_px}"));
            assert!(
                para_rect.contains(pos),
                "{btn:?} at {pos:?} must stay inside {para_rect:?} at {w}x{h_px}"
            );
        }

        panels::open_at(&mut h.editor, Panel::Text, Some(Section::TextBox));
        frames(&mut h, 4);
        assert_panel_controls_reachable(&mut h, Panel::Text, &["Columns", "Column gap"], w, h_px);
    }
}
