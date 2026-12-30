//! Properties › Object › Accessibility and Properties › Slide › Accessibility
//! (`docs/ui/panels.md`): the Accessibility panel's rows moved into the two sections.
//! Object: Description and Decorative are common rows; More… adds the object's focus
//! order and Bulk alt text…. Slide: the slide's focus and tab order are the common rows;
//! More… adds the contrast check. The context menu's Accessibility… opens the Object one.

use crate::PropertiesTab;
use crate::dock::{self, Panel};
use crate::panels::{self, Section};
use crate::test_harness::TestHarness;
use coursecraft_course::{Color, Course, Object, ObjectKind, Rect, TextStyle, Timing};

fn base_course() -> Course {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("example course parses");
    let slide = &mut course.scenes[0].slides[0];
    slide.background = Some(Color("#FFFFFF".to_owned()));
    slide.objects.clear();
    course
}

fn make_obj(id: &str, name: &str, kind: ObjectKind, y: f32) -> Object {
    Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: id.to_owned(),
        name: name.to_owned(),
        kind,
        frame: Rect {
            x: 40.0,
            y,
            w: 240.0,
            h: 48.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".to_owned(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    }
}

fn make_text(id: &str, text: &str, color: &str, y: f32) -> Object {
    make_obj(
        id,
        id,
        ObjectKind::Text {
            fill: None,
            text: text.to_owned(),
            style: TextStyle {
                size: 16.0,
                color: Color(color.to_owned()),
                ..TextStyle::default()
            },
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: coursecraft_course::Autofit::None,
            text_style: None,
            outline: None,
            point_text: false,
        },
        y,
    )
}

fn make_button(id: &str, label: &str, y: f32) -> Object {
    make_obj(
        id,
        label,
        ObjectKind::Button {
            label: label.to_owned(),
            fill: Color("#1D4ED8".to_owned()),
            fill_style: None,
            style: None,
            outline: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            icon: None,
        },
        y,
    )
}

fn make_image(id: &str, alt: &str, y: f32) -> Object {
    make_obj(
        id,
        "Picture",
        ObjectKind::Image {
            src: "pic.png".to_owned(),
            alt: alt.to_owned(),
            crop: None,
            shape: None,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            outline: None,
            zoomable: false,
            frame: None,
            compression: None,
        },
        y,
    )
}

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn harness(objects: Vec<Object>, selected: &str) -> (TestHarness, String) {
    let mut course = base_course();
    let slide_id = course.scenes[0].slides[0].id.clone();
    course.scenes[0].slides[0].objects = objects;
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.inspectors_take_the_right_column();
    h.editor.selection.slide = slide_id.clone();
    h.editor.selection.object = Some(selected.to_owned());
    frames(&mut h, 3);
    (h, slide_id)
}

fn properties_rect(h: &TestHarness) -> egui::Rect {
    h.editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn")
}

fn open(h: &mut TestHarness, section: Section) -> egui::Rect {
    panels::open_at(&mut h.editor, Panel::Properties, Some(section));
    frames(h, 4);
    properties_rect(h)
}

fn object<'a>(h: &'a TestHarness, slide: &str, id: &str) -> &'a Object {
    h.editor
        .session
        .course
        .slide(slide)
        .expect("slide")
        .object(id)
        .expect("object")
        .0
}

#[test]
fn context_menu_accessibility_opens_properties_at_object_a11y_with_more_open() {
    let (mut h, _) = harness(vec![make_image("img1", "Alt", 40.0)], "img1");
    h.editor
        .ui
        .panels
        .sections
        .set_collapsed(Section::ObjectA11y, true);
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    dock::reveal(&mut h.editor, Panel::Timeline);
    h.idle_frame();
    let timeline_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Timeline)
        .expect("Timeline panel visible");
    let row_pos = h
        .find_text_in("Picture", timeline_rect)
        .expect("Picture row in timeline");
    h.right_click_at(row_pos);
    h.idle_frame();
    let item = h
        .find_text_last("Accessibility…")
        .expect("Accessibility… context menu item");
    h.click_at(item);
    frames(&mut h, 4);
    assert!(dock::is_open(&h.editor, Panel::Properties));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
    let state = &h.editor.ui.panels;
    let sections = &state.sections;
    assert!(!sections.is_collapsed(Section::ObjectA11y));
    assert!(sections.is_more_open(Section::ObjectA11y));
    // Accessibility is the section brought into view: scrolled to, then flashed.
    assert!(
        state.flash.map(|(s, _)| s) == Some(Section::ObjectA11y)
            || state.focus == Some(Section::ObjectA11y),
        "revealed {:?} / {:?}",
        state.flash,
        state.focus
    );
    assert!(h.scroll_right_panel_to("Focus order").is_some());
}

#[test]
fn a11y_launcher_without_an_object_shows_the_hint_and_no_section() {
    let (mut h, _) = harness(vec![make_image("img1", "Alt", 40.0)], "img1");
    h.editor.selection.object = None;
    frames(&mut h, 3);
    open(&mut h, Section::ObjectA11y);
    assert!(
        h.find_text("Select an object to change its accessibility")
            .is_some()
    );
    assert!(h.find_text("Decorative").is_none());
    assert!(h.find_text("Focus order").is_none());
}

#[test]
fn slide_a11y_launcher_with_no_slide_shows_the_hint_and_no_section() {
    let (mut h, _) = harness(vec![make_image("img1", "Alt", 40.0)], "img1");
    h.editor.selection.slide = "gone".to_owned();
    h.editor.selection.object = None;
    frames(&mut h, 3);
    open(&mut h, Section::SlideA11y);
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Slide);
    assert!(
        h.find_text("Select a slide to change its settings")
            .is_some()
    );
    assert!(h.find_text("Check contrast").is_none());
}

#[test]
fn object_a11y_rows_drawn_once() {
    let (mut h, _) = harness(vec![make_image("img1", "Alt", 40.0)], "img1");
    open(&mut h, Section::ObjectA11y);
    for label in ["Description", "Decorative", "Focus order", "Bulk alt text…"] {
        assert!(h.scroll_right_panel_to(label).is_some(), "{label} drawn");
        assert_eq!(h.find_texts(label).len(), 1, "{label} drawn once");
    }
}

#[test]
fn a11y_common_rows_set_description_and_decorative_and_undo() {
    let (mut h, slide_id) = harness(vec![make_image("img1", "Old alt", 40.0)], "img1");
    let panel = open(&mut h, Section::ObjectA11y);
    let label = h
        .scroll_right_panel_to("Description")
        .expect("Description row");
    let x =
        panel.left() + coursecraft_render::PANEL_MARGIN + crate::properties::LABEL_COL_WIDTH + 24.0;
    h.type_field_then_enter(egui::pos2(x, label.y), "Detailed chart");
    h.idle_frame();
    assert_eq!(
        object(&h, &slide_id, "img1").description.as_deref(),
        Some("Detailed chart")
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    h.idle_frame();
    assert_eq!(object(&h, &slide_id, "img1").description, None);

    let dec = h
        .scroll_right_panel_to("Decorative")
        .expect("Decorative row");
    let x =
        panel.left() + coursecraft_render::PANEL_MARGIN + crate::properties::LABEL_COL_WIDTH + 14.0;
    h.click_at(egui::pos2(x, dec.y));
    h.idle_frame();
    assert!(object(&h, &slide_id, "img1").decorative);
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert!(!object(&h, &slide_id, "img1").decorative);
}

#[test]
fn a11y_more_row_clear_focus_order_dispatches_object_update_and_undo_restores() {
    let (mut h, slide_id) = harness(vec![make_button("btn1", "First", 40.0)], "btn1");
    assert!(
        h.editor
            .run(
                "object.update",
                serde_json::json!({"slide": slide_id, "object": "btn1", "focus_order": 3}),
            )
            .is_some()
    );
    open(&mut h, Section::ObjectA11y);
    frames(&mut h, 2);
    assert_eq!(object(&h, &slide_id, "btn1").focus_order, Some(3));
    h.scroll_right_panel_to("Focus order")
        .expect("Focus order row");
    let clear = h.find_text("Clear").expect("Clear button");
    h.click_at(clear);
    frames(&mut h, 2);
    assert_eq!(object(&h, &slide_id, "btn1").focus_order, None);
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(object(&h, &slide_id, "btn1").focus_order, Some(3));
}

#[test]
fn slide_a11y_moves_focus_order_and_undo_restores() {
    let (mut h, slide_id) = harness(
        vec![
            make_image("img1", "Old alt", 40.0),
            make_button("btn1", "First", 120.0),
            make_button("btn2", "Second", 200.0),
        ],
        "img1",
    );
    open(&mut h, Section::SlideA11y);
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Slide);
    let row2 = h
        .scroll_right_panel_to("2.  Second")
        .or_else(|| h.find_text_containing("2.  Second"))
        .expect("second focus row");
    h.click_at(row2);
    h.idle_frame();
    let up = h.scroll_right_panel_to("Move Up").expect("Move Up button");
    h.click_at(up);
    h.idle_frame();
    assert_eq!(object(&h, &slide_id, "btn2").focus_order, Some(1));
    assert_eq!(object(&h, &slide_id, "btn1").focus_order, Some(2));
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    h.idle_frame();
    assert_eq!(object(&h, &slide_id, "btn2").focus_order, None);
    assert_eq!(object(&h, &slide_id, "btn1").focus_order, None);

    h.scroll_right_panel_to("1.  First")
        .expect("first focus row");
    let row1 = h
        .find_text_containing("1.  First")
        .expect("first focus row");
    h.click_at(row1);
    h.idle_frame();
    let down = h
        .scroll_right_panel_to("Move Down")
        .expect("Move Down button");
    h.click_at(down);
    h.idle_frame();
    assert_eq!(object(&h, &slide_id, "btn2").focus_order, Some(1));
    assert_eq!(object(&h, &slide_id, "btn1").focus_order, Some(2));
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(object(&h, &slide_id, "btn1").focus_order, None);
}

#[test]
fn slide_a11y_contrast_is_a_more_row_and_shows_pass_and_fail() {
    let (mut h, _) = harness(
        vec![
            make_text("t_pass", "High contrast", "#000000", 40.0),
            make_text("t_fail", "Low contrast", "#BBBBBB", 120.0),
        ],
        "t_pass",
    );
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::SlideA11y, false);
    frames(&mut h, 3);
    assert!(h.find_text("Check contrast").is_none(), "More-only row");
    open(&mut h, Section::SlideA11y);
    assert!(h.scroll_right_panel_to("Check contrast").is_some());
    assert_eq!(h.find_texts("Check contrast").len(), 1);
    assert!(h.scroll_right_panel_to("Pass").is_some());
    assert!(h.scroll_right_panel_to("21.0 : 1").is_some());

    h.editor.selection.object = Some("t_fail".to_owned());
    frames(&mut h, 3);
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    frames(&mut h, 3);
    assert!(h.scroll_right_panel_to("Check contrast").is_some());
    assert!(h.scroll_right_panel_to("Fail").is_some());
}

#[test]
fn a11y_sections_reachable_on_laptop_sizes() {
    for (width, height) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut course = base_course();
        let slide_id = course.scenes[0].slides[0].id.clone();
        course.scenes[0].slides[0].objects = vec![
            make_button("btn1", "First", 120.0),
            make_text("txt1", "Sample text", "#000000", 280.0),
        ];
        let mut h = TestHarness::new_with_size(course, (width, height));
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        h.editor.selection.slide = slide_id;
        h.editor.selection.object = Some("txt1".to_owned());
        frames(&mut h, 3);

        for (section, labels) in [
            (
                Section::ObjectA11y,
                &["Description", "Decorative", "Focus order", "Bulk alt text…"][..],
            ),
            (
                Section::SlideA11y,
                &[
                    "Move Up",
                    "Move Down",
                    "Reset to default order",
                    "Check contrast",
                ][..],
            ),
        ] {
            let panel = open(&mut h, section);
            for label in labels {
                let pos = h
                    .scroll_right_panel_to(label)
                    .unwrap_or_else(|| panic!("{label} drawn at {width}x{height}"));
                assert!(panel.contains(pos), "{label} at {pos:?} in {panel:?}");
            }
        }
    }
}

fn make_hotspot(id: &str, label: &str, y: f32) -> Object {
    make_obj(
        id,
        "Hotspot 1",
        ObjectKind::Hotspot {
            shape: coursecraft_course::HotspotObjectShape::Rect,
            points: Vec::new(),
            label: label.to_owned(),
        },
        y,
    )
}

fn hotspot_label(h: &TestHarness, slide: &str) -> String {
    match &object(h, slide, "hs1").kind {
        ObjectKind::Hotspot { label, .. } => label.clone(),
        other => panic!("expected hotspot, got {other:?}"),
    }
}

struct InputInfo {
    disabled: bool,
    center: egui::Pos2,
}

/// The text input on the row of `label` inside Properties.
fn input_on_row(h: &mut TestHarness, label: &str) -> InputInfo {
    let panel = properties_rect(h);
    let row = h
        .scroll_right_panel_to(label)
        .unwrap_or_else(|| panic!("{label} row"));
    h.last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::TextInput
                && panel.contains(w.bounds.center())
                && (w.bounds.center().y - row.y).abs() < 16.0
        })
        .map(|w| InputInfo {
            disabled: w.disabled,
            center: w.bounds.center(),
        })
        .unwrap_or_else(|| panic!("{label} text input"))
}

/// The first text field under the `label` row, for a field as wide as the panel.
fn input_under_row(h: &mut TestHarness, label: &str) -> InputInfo {
    let panel = properties_rect(h);
    let row = h
        .scroll_right_panel_to(label)
        .unwrap_or_else(|| panic!("{label} row"));
    h.last_widgets
        .iter()
        .filter(|w| {
            matches!(
                w.role,
                egui::accesskit::Role::TextInput | egui::accesskit::Role::MultilineTextInput
            ) && panel.contains(w.bounds.center())
                && w.bounds.center().y > row.y
        })
        .min_by(|a, b| a.bounds.min.y.total_cmp(&b.bounds.min.y))
        .map(|w| InputInfo {
            disabled: w.disabled,
            center: w.bounds.center(),
        })
        .unwrap_or_else(|| panic!("{label} text input"))
}

#[test]
fn hotspot_name_and_image_alt_state_lock_and_context_menu_launcher() {
    let mut img = make_image("img1", "Original alt", 40.0);
    img.states.push(coursecraft_course::StateDef {
        name: "hover".to_owned(),
        ..Default::default()
    });
    let mut hs = make_hotspot("hs1", "Old area", 140.0);
    hs.states.push(coursecraft_course::StateDef {
        name: "hover".to_owned(),
        ..Default::default()
    });
    let (mut h, slide_id) = harness(vec![img, hs], "hs1");

    // Edit the hotspot's accessible name in Properties, and undo.
    let field = input_on_row(&mut h, "Accessible name");
    assert!(!field.disabled);
    h.type_field_then_enter(field.center, "Door trigger");
    h.idle_frame();
    assert_eq!(hotspot_label(&h, &slide_id), "Door trigger");

    // Edit-state mode locks the hotspot's Accessible name.
    h.editor.enter_edit_state(&slide_id, "hs1", "hover");
    frames(&mut h, 3);
    let field = input_on_row(&mut h, "Accessible name");
    assert!(
        field.disabled,
        "Hotspot Accessible name must be disabled during state editing"
    );
    h.type_field_then_enter(field.center, "Should not apply");
    h.idle_frame();
    assert_eq!(hotspot_label(&h, &slide_id), "Door trigger");

    h.editor.exit_edit_state();
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    h.idle_frame();
    assert_eq!(hotspot_label(&h, &slide_id), "Old area");

    // ... and the image's Alt text and Suggest.
    h.editor.selection.object = Some("img1".to_owned());
    h.editor.enter_edit_state(&slide_id, "img1", "hover");
    frames(&mut h, 3);
    let alt = input_under_row(&mut h, "Alt");
    assert!(
        alt.disabled,
        "Image Alt text input must be disabled during state editing"
    );
    let panel = properties_rect(&h);
    let suggest = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::Button
                && w.label.as_deref() == Some("Suggest")
                && panel.contains(w.bounds.center())
        })
        .expect("Suggest button widget");
    assert!(
        suggest.disabled,
        "Image Suggest button must be disabled during state editing"
    );
    h.editor.exit_edit_state();

    // The timeline row's Accessibility… reopens Properties at Object › Accessibility.
    frames(&mut h, 2);
    panels::close(&mut h.editor, Panel::Properties);
    frames(&mut h, 2);
    assert!(!panels::is_shown(&h.editor, Panel::Properties));
    dock::reveal(&mut h.editor, Panel::Timeline);
    h.idle_frame();
    let timeline_rect = h.editor.ui.dock.rect(Panel::Timeline).expect("Timeline");
    let row_pos = h
        .find_text_in("Picture", timeline_rect)
        .expect("Picture row in timeline");
    h.right_click_at(row_pos);
    h.idle_frame();
    let item = h
        .find_text_last("Accessibility…")
        .expect("Accessibility… context menu item");
    h.click_at(item);
    frames(&mut h, 3);
    assert!(panels::is_shown(&h.editor, Panel::Properties));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
}
