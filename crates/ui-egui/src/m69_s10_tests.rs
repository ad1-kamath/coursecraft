//! M69 Step S10 tests: Settings menu tabs, web `Ctrl+Alt+N` shortcut with AltGr
//! text-focus guard, web-mode gating (Open recent, CSV import, Quit, Connect AI agent),
//! expanded `SYMBOL_GROUPS`, and inline-edit Escape keeping typed text in one undo step.

use crate::EditorRequest;
use crate::course_settings::CourseSettingsTab;
use crate::i18n::{Lang, set_current};
use crate::insert_text::SYMBOL_GROUPS;
use crate::ribbon;
use crate::ribbon::spec::{Action, UiAction};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};
use coursecraft_engine::Session;
use coursecraft_render::{ThemeMode, ThemePref};
use egui::{Event, Key, Modifiers, pos2};

fn sample_course() -> Course {
    let mut course = Session::blank("S10 Course").course;
    let slide = &mut course.scenes[0].slides[0];
    slide.objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "obj_text",
            "frame": { "x": 100.0, "y": 100.0, "w": 300.0, "h": 120.0 },
            "kind": { "type": "text", "text": "Original text" }
        }))
        .expect("valid text object"),
    );
    course
}

#[test]
fn course_menu_settings_items_open_respective_tabs() {
    let mut h = TestHarness::new_with_size(sample_course(), (1280.0, 800.0));
    h.editor.ui.ribbon.visible = false;
    h.idle_frame();

    for (item_label, expected_tab) in [
        ("Course settings…", CourseSettingsTab::General),
        ("Player settings…", CourseSettingsTab::Player),
        ("Quiz settings…", CourseSettingsTab::Quiz),
    ] {
        h.editor.ui.show_course_settings_window = false;
        h.editor.ui.course_settings.open_resources = true;
        h.idle_frame();

        let project_menu = h.find_text("Project").expect("Project menu");
        h.click_at(project_menu);
        h.idle_frame();
        let item_pos = h
            .find_text_last(item_label)
            .unwrap_or_else(|| panic!("expected {item_label:?} in Project menu"));
        h.click_at(item_pos);
        h.idle_frame();

        assert!(
            h.editor.ui.show_course_settings_window,
            "{item_label} should open Course settings window"
        );
        assert!(
            !h.editor.ui.course_settings.open_resources,
            "{item_label} should clear open_resources"
        );
        assert_eq!(
            h.editor.ui.course_settings.tab, expected_tab,
            "{item_label} should select {expected_tab:?}"
        );
    }
}

#[test]
fn ctrl_alt_n_triggers_new_and_respects_text_focus_and_modals() {
    let mut h = TestHarness::new_with_size(sample_course(), (1280.0, 800.0));
    h.idle_frame();

    let ctrl_alt_n = Event::Key {
        key: Key::N,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL | Modifiers::ALT,
    };

    // 1. Triggers New when no text field or modal is active.
    let reqs = h.frame(vec![ctrl_alt_n.clone()]);
    assert!(
        reqs.iter().any(|r| matches!(r, EditorRequest::New)),
        "Ctrl+Alt+N should emit EditorRequest::New when canvas is active"
    );

    // 2. Does NOT fire inside a modal dialog.
    h.editor.ui.show_course_settings_window = true;
    h.idle_frame();
    let reqs = h.frame(vec![ctrl_alt_n.clone()]);
    assert!(
        !reqs.iter().any(|r| matches!(r, EditorRequest::New)),
        "Ctrl+Alt+N must not fire while a modal dialog is open"
    );
    h.editor.ui.show_course_settings_window = false;
    h.idle_frame();

    // 3. Does NOT fire when an inline text edit / text field has keyboard focus (AltGr guard).
    let slide_rect = h.editor.ui.last_slide_rect.expect("slide rect");
    let obj_center = pos2(
        slide_rect.min.x + slide_rect.width() * (250.0 / 1280.0),
        slide_rect.min.y + slide_rect.height() * (160.0 / 720.0),
    );
    h.double_click_at(obj_center);
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "double-click should enter inline_edit"
    );
    let reqs = h.frame(vec![ctrl_alt_n]);
    assert!(
        !reqs.iter().any(|r| matches!(r, EditorRequest::New)),
        "Ctrl+Alt+N must not fire while a text field has keyboard focus"
    );
}

#[test]
fn web_mode_disables_open_recent_quit_and_connect_agent_with_tooltips() {
    let mut h = TestHarness::new_with_config(
        sample_course(),
        (1280.0, 800.0),
        ThemeMode::Dark,
        1.0,
        false,
    );
    h.editor.ui.ribbon.visible = false;
    h.idle_frame();

    // File ▸ Open recent & File ▸ Quit
    let file_pos = h.find_text("File").expect("File menu");
    h.click_at(file_pos);
    h.idle_frame();

    let recent_pos = h.find_text_last("Open recent").expect("Open recent");
    h.hover_at(recent_pos);
    let recent_tip = h.probe_tooltip(recent_pos);
    assert!(
        recent_tip
            .as_deref()
            .is_some_and(|t| t.contains("desktop-only")),
        "expected desktop-only tooltip on Open recent, got {recent_tip:?}"
    );

    let quit_pos = h.find_text_last("Quit").expect("Quit");
    h.hover_at(quit_pos);
    let quit_tip = h.probe_tooltip(quit_pos);
    assert!(
        quit_tip
            .as_deref()
            .is_some_and(|t| t.contains("desktop-only")),
        "expected desktop-only tooltip on Quit, got {quit_tip:?}"
    );
    let reqs = h.click_at_requests(quit_pos);
    assert!(reqs.is_empty(), "clicking disabled Quit must not emit Quit");

    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    // Help ▸ Connect an AI agent…
    let help_pos = h.find_text("Help").expect("Help menu");
    h.click_at(help_pos);
    h.idle_frame();
    let agent_pos = h
        .find_text_last("Connect an AI agent…")
        .expect("Connect an AI agent…");
    h.hover_at(agent_pos);
    let agent_tip = h.probe_tooltip(agent_pos);
    assert!(
        agent_tip
            .as_deref()
            .is_some_and(|t| t.contains("desktop-only")),
        "expected desktop-only tooltip on Connect an AI agent…, got {agent_tip:?}"
    );
    h.click_at(agent_pos);
    h.idle_frame();
    assert!(
        !h.editor.ui.ai.open,
        "clicking disabled Connect an AI agent… must not open AI settings"
    );
}

#[test]
fn expanded_symbol_groups_counts_and_maths_index() {
    assert_eq!(SYMBOL_GROUPS.len(), 4);
    assert_eq!(SYMBOL_GROUPS[3].label, "Maths");
    assert!(SYMBOL_GROUPS[0].symbols.len() >= 45);
    assert!(SYMBOL_GROUPS[1].symbols.len() >= 4);
    assert!(SYMBOL_GROUPS[2].symbols.len() >= 4);
    assert!(SYMBOL_GROUPS[3].symbols.len() >= 7);
}

#[test]
fn inline_edit_escape_commits_typed_text_in_one_undo_step_and_keeps_selection() {
    let mut h = TestHarness::new_with_size(sample_course(), (1280.0, 800.0));
    h.idle_frame();

    let slide_rect = h.editor.ui.last_slide_rect.expect("slide rect");
    let obj_center = pos2(
        slide_rect.min.x + slide_rect.width() * (250.0 / 1280.0),
        slide_rect.min.y + slide_rect.height() * (160.0 / 720.0),
    );
    h.double_click_at(obj_center);
    assert!(h.editor.ui.inline_edit.is_some());

    // Type new text while placeholder/existing text is selected.
    h.frame(vec![Event::Text("Kept on escape".to_owned())]);

    // First Escape commits and exits inline_edit, keeping object selected.
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.inline_edit.is_none());
    assert!(h.editor.selection.contains("obj_text"));

    let committed_text = match &h.editor.session.course.scenes[0].slides[0].objects[0].kind {
        ObjectKind::Text { text, .. } => text.clone(),
        other => panic!("expected Text object, got {other:?}"),
    };
    assert_eq!(committed_text, "Kept on escape");

    // One undo restores original text.
    h.editor.session.undo().expect("undo");
    let undone_text = match &h.editor.session.course.scenes[0].slides[0].objects[0].kind {
        ObjectKind::Text { text, .. } => text.clone(),
        other => panic!("expected Text object, got {other:?}"),
    };
    assert_eq!(undone_text, "Original text");

    // Second Escape clears object selection.
    h.press(Key::Escape, Modifiers::NONE);
    assert!(h.editor.selection.object.is_none() && h.editor.selection.also.is_empty());
}

#[test]
fn ribbon_availability_gates_import_questions_and_connect_agent_and_player_opens_tab() {
    let mut h = TestHarness::new_with_config(
        sample_course(),
        (1280.0, 800.0),
        ThemeMode::Dark,
        1.0,
        false,
    );
    h.editor.set_automation_available(false);

    assert_eq!(
        ribbon::availability(&h.editor, Action::Ui(UiAction::ImportQuestions), None),
        Err(crate::menu::FILE_OPS_DISABLED_MSG.to_owned())
    );
    assert_eq!(
        ribbon::availability(&h.editor, Action::Ui(UiAction::ConnectAgent), None),
        Err("AI agent connection is desktop-only".to_owned())
    );

    set_current(Lang::PSEUDO);
    assert_eq!(
        ribbon::availability(&h.editor, Action::Ui(UiAction::ConnectAgent), None),
        Err("⟦AI agent connection is desktop-only⟧".to_owned())
    );
    assert_eq!(
        ribbon::availability(&h.editor, Action::Ui(UiAction::ImportQuestions), None),
        Err(format!("⟦{}⟧", crate::menu::FILE_OPS_DISABLED_MSG))
    );
    set_current(Lang::EN);

    let mut requests = Vec::new();
    ribbon::dispatch_action(
        &mut h.editor,
        Action::Ui(UiAction::Player),
        &h.ctx,
        &mut requests,
    );
    assert_eq!(h.editor.ui.properties_tab, crate::PropertiesTab::Course);
    assert_eq!(
        h.editor.ui.panels.hint,
        Some(crate::panels::Section::CoursePlayerFeatures)
    );
}

#[test]
fn old_toolbar_publish_button_respects_publish_available_when_file_ops_disabled() {
    let mut h = TestHarness::new_with_config(
        sample_course(),
        (1280.0, 800.0),
        ThemeMode::Dark,
        1.0,
        false,
    );
    h.editor.ui.ribbon.visible = false;
    assert!(!h.editor.file_ops_available);

    // 1. file_ops_available == false, publish_available == true:
    // Publish button remains visible, is disabled with FILE_OPS_DISABLED_MSG, and
    // clicking it does not open the Publish dialog.
    h.editor.set_publish_available(true);
    h.idle_frame();
    let publish_pos = h
        .find_text("Publish")
        .expect("Publish button in toolbar when file_ops_available is false");
    h.hover_at(publish_pos);
    let tip = h.probe_tooltip(publish_pos);
    assert!(
        tip.as_deref()
            .is_some_and(|t| t.contains(crate::menu::FILE_OPS_DISABLED_MSG)),
        "expected FILE_OPS_DISABLED_MSG tooltip, got {tip:?}"
    );
    let disabled_node = h
        .last_widgets
        .iter()
        .find(|n| {
            n.label
                .as_deref()
                .is_some_and(|l| l.contains(crate::menu::FILE_OPS_DISABLED_MSG))
        })
        .expect("disabled Publish widget node when file_ops_available is false");
    assert!(
        disabled_node.disabled,
        "Publish toolbar button should be disabled when file_ops_available is false"
    );
    h.click_at(publish_pos);
    h.idle_frame();
    assert!(
        !h.editor.ui.publish.open,
        "disabled Publish button must not open Publish dialog when file_ops_available is false"
    );

    // 2. file_ops_available == true, publish_available == true:
    // Publish button is enabled with "Publish course" tooltip and opens the dialog on click.
    h.editor.file_ops_available = true;
    h.editor.set_publish_available(true);
    h.idle_frame();
    let publish_pos = h
        .find_text("Publish")
        .expect("enabled Publish button in toolbar");
    h.hover_at(publish_pos);
    let tip = h.probe_tooltip(publish_pos);
    assert!(
        tip.as_deref().is_some_and(|t| t.contains("Publish course")),
        "expected enabled Publish tooltip, got {tip:?}"
    );
    let enabled_node = h
        .last_widgets
        .iter()
        .find(|n| {
            n.label
                .as_deref()
                .is_some_and(|l| l.starts_with("Publish course"))
        })
        .expect("enabled Publish widget node");
    assert!(
        !enabled_node.disabled,
        "Publish toolbar button should be enabled when file_ops_available and publish_available are true"
    );
    h.click_at(publish_pos);
    h.idle_frame();
    assert!(
        h.editor.ui.publish.open,
        "clicking enabled Publish button should open Publish dialog"
    );

    // 3. file_ops_available == true, publish_available == false:
    // Publish button remains visible, is disabled with build-availability tooltip,
    // and clicking it does not open the Publish dialog.
    h.editor.ui.publish.open = false;
    h.editor.set_publish_available(false);
    h.idle_frame();
    let publish_pos = h
        .find_text("Publish")
        .expect("disabled Publish button in toolbar when publish_available is false");
    h.hover_at(publish_pos);
    let tip = h.probe_tooltip(publish_pos);
    assert!(
        tip.as_deref()
            .is_some_and(|t| t.contains("Publishing is not available in this build")),
        "expected disabled Publish tooltip, got {tip:?}"
    );
    let disabled_node = h
        .last_widgets
        .iter()
        .find(|n| {
            n.label
                .as_deref()
                .is_some_and(|l| l.contains("Publishing is not available in this build"))
        })
        .expect("disabled Publish widget node when publish_available is false");
    assert!(
        disabled_node.disabled,
        "Publish toolbar button should be disabled when publish_available is false"
    );
    h.click_at(publish_pos);
    h.idle_frame();
    assert!(
        !h.editor.ui.publish.open,
        "disabled Publish button must not open Publish dialog when publish_available is false"
    );
}

#[test]
fn manual_theme_pref_overrides_system_resolution() {
    let mut h = TestHarness::new_with_size(sample_course(), (1280.0, 800.0));
    h.editor.set_theme_pref(ThemePref::System);
    assert_eq!(h.editor.theme_pref.resolve(&h.ctx), ThemeMode::Dark);

    h.editor.set_theme_pref(ThemePref::Light);
    assert_eq!(h.editor.theme_pref.resolve(&h.ctx), ThemeMode::Light);

    h.editor.set_theme_pref(ThemePref::Dark);
    assert_eq!(h.editor.theme_pref.resolve(&h.ctx), ThemeMode::Dark);
}
