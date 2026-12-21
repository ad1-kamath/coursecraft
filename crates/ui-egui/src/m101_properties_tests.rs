//! The Properties panel skeleton (`docs/ui/panels.md`, step 2): one panel with
//! tabs Object, Animations, Slide and Course replaces the four inspectors; its
//! sections collapse and remember it; launchers reveal a section or hint at it;
//! an older saved layout is reset once.

use crate::PropertiesTab;
use crate::dock::{self, Panel};
use crate::panels::{self, Section};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn harness(docked: bool) -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = docked;
    h.editor.ui.ribbon.visible = true;
    frames(&mut h, 3);
    h
}

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn select(h: &mut TestHarness, object: &str) {
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some(object.into());
    frames(h, 2);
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

fn properties_rect(h: &TestHarness) -> egui::Rect {
    h.editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn")
}

/// Every text painted inside `rect` this frame, with its center.
fn texts_in(h: &mut TestHarness, rect: egui::Rect) -> Vec<(String, egui::Pos2)> {
    fn walk(shape: &egui::epaint::Shape, rect: egui::Rect, out: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            egui::epaint::Shape::Text(t) => {
                let center = crate::test_harness::text_center(t);
                if rect.contains(center) {
                    out.push((t.galley.text().to_owned(), center));
                }
            }
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, rect, out)),
            _ => {}
        }
    }
    let shapes = h.frame_shapes(Vec::new());
    let mut out = Vec::new();
    for clipped in &shapes {
        walk(&clipped.shape, rect, &mut out);
    }
    out
}

#[test]
fn default_layout_has_properties_over_triggers() {
    let h = harness(true);
    assert_eq!(group_of(&h, Panel::Properties), vec![Panel::Properties]);
    assert_eq!(group_of(&h, Panel::Triggers), vec![Panel::Triggers]);
    let properties = properties_rect(&h);
    let triggers = h.editor.ui.dock.rect(Panel::Triggers).expect("drawn");
    assert!(triggers.min.y >= properties.max.y - 1.0, "Triggers below");
    assert!(
        (triggers.center().x - properties.center().x).abs() < 1.0,
        "same column"
    );
}

#[test]
fn properties_tab_follows_selection() {
    let mut h = harness(true);
    select(&mut h, "title");
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
    h.editor.ui.properties_tab = PropertiesTab::Animations;
    frames(&mut h, 1);
    select(&mut h, "btn-start");
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Animations);
    h.editor.selection.clear_objects();
    frames(&mut h, 2);
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Slide);
}

#[test]
fn properties_tab_names_whole_at_min_width() {
    let mut h = harness(true);
    // Triggers is wider at its minimum; alone, the column takes Properties' minimum.
    h.inspectors_take_the_right_column();
    dock::apply(
        &mut h.editor,
        vec![craft_ui::docking::Action::ResizeSplit {
            path: vec![true],
            size: craft_ui::layout::SplitSize::FixedSecond(
                crate::properties::PROPERTIES_PANEL_MIN_WIDTH,
            ),
        }],
    );
    frames(&mut h, 3);
    let rect = properties_rect(&h);
    assert!(
        rect.width() <= crate::properties::PROPERTIES_PANEL_MIN_WIDTH + 1.0,
        "at the minimum width: {rect:?}"
    );
    for name in ["Object", "Animations", "Slide", "Course"] {
        assert!(h.find_text_in(name, rect).is_some(), "{name} whole");
    }
    // The tab row is the top of the panel: no cut name there.
    let tab_row = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 60.0));
    let cut: Vec<String> = texts_in(&mut h, tab_row)
        .into_iter()
        .map(|(text, _)| text)
        .filter(|text| text.contains('…'))
        .collect();
    assert!(cut.is_empty(), "no tab label cut: {cut:?}");
}

#[test]
fn object_tab_header_first_id_last() {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    select(&mut h, "title");
    let rect = properties_rect(&h);
    let name_field = h.find_text_in("Name", rect).expect("Name row");
    let style = h.find_text_in("Style", rect).expect("Style header");
    assert!(name_field.y < style.y, "name above Style");
    // Scroll to the end of the tab.
    for _ in 0..20 {
        h.scroll_over(rect.center(), -400.0);
    }
    frames(&mut h, 2);
    let a11y = h
        .find_text_in("Accessibility", rect)
        .expect("Accessibility header");
    let id = h.find_text_in("ID", rect).expect("ID row");
    assert!(id.y > a11y.y, "ID after Accessibility");
}

#[test]
fn object_tab_has_no_align_icon_bar() {
    let mut h = harness(true);
    select(&mut h, "title");
    let rect = properties_rect(&h);
    for icon in [
        coursecraft_render::Icon::TextAlignLeft,
        coursecraft_render::Icon::DotsThree,
    ] {
        let text = icon.codepoint().to_string();
        assert!(
            h.find_text_in(&text, rect).is_none(),
            "no {icon:?} icon bar in Properties"
        );
    }
}

#[test]
fn section_collapse_and_more_survive_selection_and_prefs() {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    select(&mut h, "title");
    let rect = properties_rect(&h);
    let header = h.find_text_in("Text", rect).expect("Text header");
    h.click_at(header);
    frames(&mut h, 2);
    assert!(
        h.editor
            .ui
            .panels
            .sections
            .is_collapsed(Section::ObjectText),
        "collapsed"
    );
    assert!(h.find_text_in("Font size", rect).is_none(), "rows hidden");
    // Another object with text: still collapsed.
    select(&mut h, "btn-start");
    assert!(
        h.editor
            .ui
            .panels
            .sections
            .is_collapsed(Section::ObjectText)
    );
    assert!(h.find_text_in("Font size", rect).is_none(), "still hidden");

    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::ObjectStyle, true);
    let prefs = h.editor.layout_prefs();
    let mut other = harness(true);
    other.editor.set_layout_prefs(&prefs);
    assert!(
        other
            .editor
            .ui
            .panels
            .sections
            .is_collapsed(Section::ObjectText)
    );
    assert!(
        other
            .editor
            .ui
            .panels
            .sections
            .is_more_open(Section::ObjectStyle)
    );
    // Expanding again shows the rows.
    select(&mut h, "title");
    let header = h.find_text_in("Text", rect).expect("Text header");
    h.click_at(header);
    frames(&mut h, 2);
    assert!(h.find_text_in("Font size", rect).is_some(), "rows back");
}

#[test]
fn old_layout_resets_once_with_toast() {
    let mut h = harness(true);
    // A layout saved by an older build: the four inspectors, Format and others.
    let saved = serde_json::json!({
        "layout": { "root": { "Split": {
            "axis": "Horizontal",
            "size": { "FixedFirst": 220.0 },
            "first": { "Tabs": { "panels": ["slides", "format", "animate"], "active": 0 } },
            "second": { "Tabs": { "panels": ["canvas", "timeline"], "active": 0 } }
        } } }
    });
    let prefs = dock::LayoutPrefs {
        workspace: Some(saved),
        layout_generation: 0,
        ..dock::LayoutPrefs::default()
    };
    h.editor.set_layout_prefs(&prefs);
    assert_eq!(h.editor.ui.dock.workspace.layout, dock::default_layout());
    assert_eq!(
        h.editor.ui.status_message.as_ref().map(|(m, _)| m.as_str()),
        Some(
            "Panel layout updated to the new arrangement. View › Reset Panel Layout restores it any time."
        )
    );
    let requests = h.idle_frame();
    let saved_now = requests
        .iter()
        .find_map(|r| match r {
            crate::EditorRequest::SaveLayout(prefs) => Some(prefs.clone()),
            _ => None,
        })
        .expect("the new layout is saved at once");
    assert_eq!(saved_now.layout_generation, dock::LAYOUT_GENERATION);
    assert_eq!(h.editor.layout_prefs().layout_generation, 2);

    let mut again = harness(true);
    again.editor.ui.status_message = None;
    again.editor.set_layout_prefs(&saved_now);
    assert!(again.editor.ui.status_message.is_none(), "no second toast");
    assert_eq!(
        again.editor.ui.dock.workspace.layout,
        dock::default_layout()
    );
}

#[test]
fn generation_2_layout_is_kept() {
    let mut h = harness(true);
    dock::set_open(&mut h.editor, Panel::Slides, false);
    let prefs = h.editor.layout_prefs();
    assert_eq!(prefs.layout_generation, 2);
    let mut other = harness(true);
    other.editor.ui.status_message = None;
    other.editor.set_layout_prefs(&prefs);
    assert_eq!(other.editor.ui.dock.workspace, h.editor.ui.dock.workspace);
    assert!(!dock::is_open(&other.editor, Panel::Slides), "custom kept");
    assert!(other.editor.ui.status_message.is_none(), "no toast");
}

#[test]
fn launcher_for_absent_section_shows_hint() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    frames(&mut h, 2);
    panels::open_at(
        &mut h.editor,
        Panel::Properties,
        Some(Section::ObjectPicture),
    );
    frames(&mut h, 3);
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
    assert!(dock::is_open(&h.editor, Panel::Properties));
    let rect = properties_rect(&h);
    assert!(
        h.find_text_containing("Select a picture").is_some(),
        "hint shown"
    );
    assert!(
        h.find_text_in("Picture", rect).is_none(),
        "no Picture section"
    );
}

#[test]
fn multi_selection_object_tab_draws_and_more_toggles() {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor
        .selection
        .set_many(["title".to_owned(), "btn-start".to_owned()]);
    frames(&mut h, 3);
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
    let rect = properties_rect(&h);
    let label = "2 objects selected";
    assert_eq!(
        texts_in(&mut h, rect)
            .iter()
            .filter(|(t, _)| t == label)
            .count(),
        1
    );
    // Size and Position has a More… on a multi-selection: it opens in place and no row is
    // drawn twice.
    let more: Vec<egui::Pos2> = texts_in(&mut h, rect)
        .into_iter()
        .filter(|(t, _)| t == "More…")
        .map(|(_, p)| p)
        .collect();
    assert!(!more.is_empty(), "the Size and Position More… is drawn");
    let more_open = |h: &TestHarness| {
        h.editor
            .ui
            .panels
            .sections
            .is_more_open(Section::ObjectSize)
    };
    let was_open = more_open(&h);
    h.click_at(more[0]);
    frames(&mut h, 2);
    assert_ne!(more_open(&h), was_open, "More… toggled");
    for text in [label, "Rotation"] {
        assert_eq!(
            texts_in(&mut h, rect)
                .iter()
                .filter(|(t, _)| t == text)
                .count(),
            1,
            "{text} drawn once"
        );
    }
}

#[test]
fn docking_off_fixed_inspector_draws_properties() {
    let mut h = harness(false);
    frames(&mut h, 2);
    let right = h.right_panel_rect();
    for name in ["Object", "Animations", "Slide", "Course"] {
        assert!(h.find_text_in(name, right).is_some(), "{name} tab drawn");
    }
}

/// Add `extra` to the tab group holding `anchor` in a serialized layout.
fn add_to_group(v: &mut serde_json::Value, anchor: &str, extra: &str) -> bool {
    match v {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::Array(panels)) = map.get_mut("panels")
                && panels.iter().any(|p| p == anchor)
            {
                panels.push(serde_json::Value::from(extra));
                return true;
            }
            map.values_mut().any(|v| add_to_group(v, anchor, extra))
        }
        serde_json::Value::Array(items) => items.iter_mut().any(|v| add_to_group(v, anchor, extra)),
        _ => false,
    }
}

#[test]
fn layout_naming_removed_settings_panels_loads() {
    let mut h = harness(true);
    dock::set_open(&mut h.editor, Panel::Slides, false);
    let mut saved = serde_json::to_value(&h.editor.ui.dock.workspace).expect("serializes");
    // A generation-2 layout saved while Shape Style was docked beside Properties and
    // Media floated on its own.
    assert!(add_to_group(&mut saved, "properties", "shape_style"));
    saved["layout"]["floating"] = serde_json::json!([
        { "id": 7, "panels": ["media"], "active": 0, "rect": [200.0, 200.0, 300.0, 400.0] }
    ]);
    let prefs = dock::LayoutPrefs {
        workspace: Some(saved),
        layout_generation: 2,
        ..dock::LayoutPrefs::default()
    };
    let mut other = harness(true);
    other.editor.ui.status_message = None;
    other.editor.set_layout_prefs(&prefs);
    frames(&mut other, 2);
    let layout = serde_json::to_string(&other.editor.ui.dock.workspace.layout).expect("json");
    assert!(!layout.contains("shape_style"), "Shape Style dropped");
    assert!(!layout.contains("\"media\""), "Media dropped");
    assert!(other.editor.ui.dock.workspace.layout.floating.is_empty());
    assert!(dock::is_open(&other.editor, Panel::Properties));
    assert!(!dock::is_open(&other.editor, Panel::Slides), "custom kept");
    assert!(other.editor.ui.status_message.is_none(), "no toast");
}

#[test]
fn no_panel_title_uses_old_names() {
    const OLD: [&str; 6] = [
        "Format",
        "Animate",
        "Slide Properties",
        "Course and Player",
        "Shape Style",
        "Animation",
    ];
    for panel in Panel::ALL {
        assert!(
            !OLD.contains(&panel.label()),
            "{panel:?} is called {:?}",
            panel.label()
        );
    }
}
