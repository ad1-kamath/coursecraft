//! M69 Step S9 tests: pseudo-locale coverage for Format/Media/Inputs properties,
//! `record_narration`, and `states` tabs; singular/plural slide paste & slide count;
//! and Close footers on Media Library, Preferences, and Version History.

use crate::clipboard::{self, PasteMode};
use crate::dock::{Panel, request_bottom_tab, request_properties_tab};
use crate::test_harness::TestHarness;
use crate::{BottomTab, PropertiesTab};
use coursecraft_course::Course;
use coursecraft_engine::Session;

fn blank_harness() -> TestHarness {
    TestHarness::new_with_size(Session::blank("Course").course, (1400.0, 900.0))
}

fn assert_pseudo_labels_in(
    h: &mut TestHarness,
    in_rect: Option<egui::Rect>,
    labels: &[&str],
    surface: &str,
) {
    let find = |h: &mut TestHarness, text: &str| match in_rect {
        Some(rect) => h.find_text_in(text, rect),
        None => h.find_text(text),
    };
    for text in labels {
        let wrapped = format!("⟦{text}⟧");
        let double = format!("⟦⟦{text}⟧⟧");
        assert!(
            find(h, &wrapped).is_some(),
            "{text:?} is not drawn through tl! in {surface}"
        );
        assert!(
            find(h, text).is_none(),
            "{text:?} is drawn without tl! in {surface}"
        );
        assert!(
            find(h, &double).is_none(),
            "{text:?} is double-wrapped in {surface}"
        );
    }
}

fn assert_pseudo_labels(h: &mut TestHarness, labels: &[&str], surface: &str) {
    assert_pseudo_labels_in(h, None, labels, surface);
}

#[test]
fn s9_media_and_input_properties_draw_through_tl_without_double_wrap() {
    let mut h = blank_harness();
    h.inspectors_take_the_right_column();
    let slide_id = h.editor.selection.slide.clone();
    let img1_id = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "id": "img1",
                "frame": { "x": 40.0, "y": 40.0, "w": 200.0, "h": 120.0 },
                "kind": { "type": "image", "src": "pic.png", "alt": "" }
            }),
        )
        .and_then(|v| v.get("id").and_then(|id| id.as_str()).map(str::to_owned))
        .expect("add img1");
    h.editor
        .run(
            "variable.add",
            serde_json::json!({ "name": "choice", "value": "1" }),
        )
        .expect("add choice variable");
    let rg1_id = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "id": "rg1",
                "frame": { "x": 40.0, "y": 200.0, "w": 240.0, "h": 120.0 },
                "kind": {
                    "type": "radio_group",
                    "variable": "choice",
                    "options": [
                        { "label": "One", "value": "1" },
                        { "label": "Two", "value": "2" }
                    ]
                }
            }),
        )
        .and_then(|v| v.get("id").and_then(|id| id.as_str()).map(str::to_owned))
        .expect("add rg1");
    let tm1_id = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "id": "tm1",
                "frame": { "x": 300.0, "y": 40.0, "w": 160.0, "h": 60.0 },
                "kind": { "type": "timer", "duration_ms": 5000 }
            }),
        )
        .and_then(|v| v.get("id").and_then(|id| id.as_str()).map(str::to_owned))
        .expect("add tm1");

    h.editor.set_language("pseudo");
    h.editor.ui.dock.enabled = true;
    request_properties_tab(&mut h.editor, PropertiesTab::Object);
    // The picture, input and timer rows: the sections above them are collapsed.
    h.collapse_sections_except(&[
        crate::panels::Section::ObjectPicture,
        crate::panels::Section::ObjectKind,
        crate::panels::Section::ObjectText,
    ]);

    // 1. Image properties
    h.editor.selection.object = Some(img1_id);
    h.idle_frame();
    h.idle_frame();
    let inspector_rect = h.editor.ui.dock.inspector_rect();
    assert!(inspector_rect.is_some(), "expected inspector panel rect");
    assert_pseudo_labels_in(
        &mut h,
        inspector_rect,
        &[
            "File",
            "Replace image…",
            "Reset to natural size",
            "Alt",
            "Suggest",
        ],
        "Image Format inspector",
    );
    // The Picture section runs on below the fold: scroll to its last rows. The picture's
    // shape is a row of Object › Style › More….
    h.scroll_right_panel_to("⟦Crop⟧");
    assert_pseudo_labels_in(&mut h, inspector_rect, &["Crop"], "Image Format inspector");
    let kept = [
        crate::panels::Section::ObjectPicture,
        crate::panels::Section::ObjectKind,
        crate::panels::Section::ObjectText,
    ];
    h.collapse_sections_except(&[crate::panels::Section::ObjectStyle]);
    h.scroll_right_panel_to("⟦Image shape⟧");
    assert_pseudo_labels_in(
        &mut h,
        inspector_rect,
        &["Image shape"],
        "Image Format inspector",
    );
    h.collapse_sections_except(&kept);

    // 2. RadioGroup properties
    h.editor.selection.object = Some(rg1_id);
    h.idle_frame();
    h.idle_frame();
    let inspector_rect = h.editor.ui.dock.inspector_rect();
    assert!(inspector_rect.is_some(), "expected inspector panel rect");
    assert_pseudo_labels_in(
        &mut h,
        inspector_rect,
        &["Variable", "Options", "+ Add option"],
        "RadioGroup Format inspector",
    );

    // 3. Timer properties (including UK Colour and non-double-wrapped Vertical align)
    h.editor.selection.object = Some(tm1_id);
    h.idle_frame();
    h.idle_frame();
    let inspector_rect = h.editor.ui.dock.inspector_rect();
    assert!(inspector_rect.is_some(), "expected inspector panel rect");
    assert_pseudo_labels_in(
        &mut h,
        inspector_rect,
        &[
            "Duration",
            "Format",
            "Autostart",
            "Colour",
            "Vertical align",
        ],
        "Timer Format inspector",
    );
}

#[test]
fn s9_record_narration_draws_through_tl() {
    let mut h = blank_harness();
    h.editor.set_language("pseudo");
    h.editor.open_record_narration();
    h.idle_frame();
    assert_pseudo_labels(
        &mut h,
        &["Record narration", "Microphone", "Default", "Record"],
        "Record Narration window",
    );
}

#[test]
fn s9_states_tab_draws_through_tl() {
    let mut h = blank_harness();
    let slide_id = h.editor.selection.slide.clone();
    h.editor.run(
        "object.add",
        serde_json::json!({
            "slide": slide_id,
            "id": "btn1",
            "frame": { "x": 100.0, "y": 100.0, "w": 180.0, "h": 60.0 },
            "kind": { "type": "button", "label": "Next", "fill": "#1166CC" }
        }),
    );
    h.editor.selection.object = Some("btn1".to_owned());
    h.editor.ui.dock.enabled = true;
    request_bottom_tab(&mut h.editor, BottomTab::States);
    h.editor.set_language("pseudo");
    h.idle_frame();
    h.idle_frame();

    assert_pseudo_labels(
        &mut h,
        &["Normal", "Initial", "+ Add state", "1 state"],
        "States tab",
    );
}

#[test]
fn s9_clipboard_paste_toast_is_singular_for_one_slide_and_plural_for_many() {
    let mut h = blank_harness();
    let payload_one = clipboard::copy_slide(&h.editor).expect("copy 1 slide");
    clipboard::write(&mut h.editor, payload_one, String::new());
    clipboard::paste_private_with(&mut h.editor, PasteMode::KeepSource);
    let status_one = h
        .editor
        .ui
        .status_message
        .as_ref()
        .map(|(s, _)| s.as_str())
        .unwrap_or("");
    assert_eq!(status_one, "Pasted 1 slide");

    // Now select 2 slides and copy/paste them together.
    let ids: Vec<String> = h
        .editor
        .session
        .course
        .slides()
        .map(|s| s.id.clone())
        .collect();
    assert!(ids.len() >= 2);
    h.editor.selection.slide = ids[0].clone();
    h.editor.selection.also_slides = vec![ids[1].clone()];
    let payload_two = clipboard::copy_slide(&h.editor).expect("copy 2 slides");
    clipboard::write(&mut h.editor, payload_two, String::new());
    clipboard::paste_private_with(&mut h.editor, PasteMode::KeepSource);
    let status_two = h
        .editor
        .ui
        .status_message
        .as_ref()
        .map(|(s, _)| s.as_str())
        .unwrap_or("");
    assert_eq!(status_two, "Pasted 2 slides");
}

#[test]
fn s9_course_info_shows_singular_1_slide() {
    let mut h = blank_harness();
    h.editor
        .open_course_info(crate::course_settings::CourseSettingsTab::General);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("1 slide").is_some(),
        "expected singular '1 slide' in Course Info"
    );
    assert!(
        h.find_text("1 slides").is_none(),
        "unexpected plural '1 slides' for single-slide course"
    );
}

#[test]
fn s9_dialogs_have_working_close_footers() {
    // 1. Media Library
    let mut h = blank_harness();
    h.editor.ui.show_media_library = true;
    h.idle_frame();
    let close = h
        .find_text_last("Close")
        .expect("Close footer button in Media Library");
    h.click_at(close);
    h.idle_frame();
    assert!(
        !h.editor.ui.show_media_library,
        "Media Library Close footer must close the dialog"
    );

    // 2. Preferences
    h.editor.open_preferences();
    h.idle_frame();
    let close = h
        .find_text_last("Close")
        .expect("Close footer button in Preferences");
    h.click_at(close);
    h.idle_frame();
    assert!(
        !h.editor.ui.prefs.open,
        "Preferences Close footer must close the dialog"
    );

    // 3. Version History
    let course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    let mut h = TestHarness::new_with_size(course, (1400.0, 900.0));
    h.editor.ui.versions.open = true;
    h.idle_frame();
    let close = h
        .find_text_last("Close")
        .expect("Close footer button in Version History");
    h.click_at(close);
    h.idle_frame();
    assert!(
        !h.editor.ui.versions.open,
        "Version History Close footer must close the dialog"
    );
}

#[test]
fn s9_settings_panel_section_headers_draw_through_tl_without_double_wrap() {
    let mut h = blank_harness();
    h.editor.set_language("pseudo");
    crate::panels::open_at(&mut h.editor, Panel::GridGuides, None);
    h.idle_frame();
    h.idle_frame();
    assert_pseudo_labels(&mut h, &["Grid", "Guides"], "GridGuides settings panel");

    // Rulers sits below the initial 480 px floating-window fold; scroll to it
    // via `open_at(..., Some(Section::Rulers))` so it is painted on screen.
    crate::panels::open_at(
        &mut h.editor,
        Panel::GridGuides,
        Some(crate::panels::Section::Rulers),
    );
    h.idle_frame();
    h.idle_frame();
    assert_pseudo_labels(&mut h, &["Rulers"], "GridGuides settings panel (Rulers)");
}

#[test]
fn s9_theme_dialog_draws_through_tl_without_double_wrap() {
    let mut h = blank_harness();
    h.editor.set_language("pseudo");
    h.editor.ui.show_theme_window = true;
    h.idle_frame();
    h.idle_frame();
    assert_pseudo_labels(
        &mut h,
        &[
            "Theme colours",
            "Accents",
            "Slide background",
            "Text colour",
            "Reset to defaults…",
        ],
        "Theme colours window",
    );
}

#[test]
fn a_copied_slide_keeps_its_own_guides_through_the_clipboard() {
    let mut h = blank_harness();
    let source = h.editor.selection.slide.clone();
    h.editor
        .run(
            "view.guides.add",
            serde_json::json!({ "vertical": true, "at": 90.0, "slide": source }),
        )
        .expect("guide");
    let payload = clipboard::copy_slide(&h.editor).expect("copy");
    let payload = clipboard::Clipboard::from_text(&payload.to_text()).expect("payload");
    clipboard::write(&mut h.editor, payload, String::new());
    clipboard::paste_private_with(&mut h.editor, PasteMode::KeepSource);
    let pasted = h.editor.selection.slide.clone();
    assert_ne!(pasted, source);
    let guides = &h.editor.session.course.editor.slide_guides;
    assert_eq!(guides.get(&pasted), guides.get(&source));
    assert!(guides.contains_key(&pasted));
}
