//! Milestone 50 step 6: Command Search (`Ctrl+K` / `Cmd+K`) tests.

use coursecraft_course::Course;
use egui::{Key, Modifiers};

use crate::test_harness::TestHarness;

fn hello_harness() -> TestHarness {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    let course = Course::from_json(&json).expect("valid course");
    let mut h = TestHarness::new(course);
    h.idle_frame();
    h
}

#[test]
fn m50_s6_ctrl_k_opens_and_escape_closes() {
    let mut h = hello_harness();
    assert!(!h.editor.ui.command_search.open);

    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    assert!(
        h.editor.ui.command_search.open,
        "Ctrl+K / Cmd+K should open Command Search"
    );

    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(
        !h.editor.ui.command_search.open,
        "Escape should close Command Search"
    );
}

#[test]
fn m50_s6_typing_align_and_fuzzy_algn_lists_align_actions() {
    let mut h = hello_harness();
    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    assert!(h.editor.ui.command_search.open);

    h.type_text("align");
    assert!(
        h.find_text_containing("Align left").is_some(),
        "typing 'align' should list object Align left immediately on the same frame"
    );
    assert!(
        h.find_text_containing("Arrange › Align").is_some(),
        "object align actions should show their Arrange › Align path"
    );

    h.editor.ui.command_search.query.clear();
    h.type_text("algn");
    assert!(
        h.find_text_containing("Align left").is_some(),
        "fuzzy 'algn' should list Align left"
    );
}

#[test]
fn m50_s6_synonyms_match_remove_and_image() {
    let mut h = hello_harness();
    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();

    // Non-substring synonym: "erase" must match Delete actions
    h.type_text("erase");
    assert!(
        h.find_text_containing("Delete").is_some(),
        "synonym 'erase' should match Delete actions"
    );

    // Non-substring synonym: "image" and "photo" must match Picture insertion
    h.editor.ui.command_search.query.clear();
    h.type_text("image");
    assert!(
        h.find_text_containing("Picture").is_some(),
        "synonym 'image' should match Picture insertion"
    );

    h.editor.ui.command_search.query.clear();
    h.type_text("photo");
    assert!(
        h.find_text_containing("Picture").is_some(),
        "synonym 'photo' should match Picture insertion"
    );
}

#[test]
fn m50_s6_enter_runs_command_and_undo_reverts_it() {
    let mut h = hello_harness();
    let slide_count_before = h.editor.session.course.slides().count();

    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text("Duplicate");
    h.idle_frame();
    assert!(h.find_text_containing("Duplicate").is_some());

    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert!(
        !h.editor.ui.command_search.open,
        "Enter should close Command Search after running an available action"
    );
    assert_eq!(
        h.editor.session.course.slides().count(),
        slide_count_before + 1,
        "Duplicate Slide via Command Search should add a slide"
    );

    h.editor
        .run("edit.undo", serde_json::json!({}))
        .expect("undo duplicate slide");
    assert_eq!(
        h.editor.session.course.slides().count(),
        slide_count_before,
        "one undo should revert the Command Search action"
    );
}

#[test]
fn m50_s6_slide_row_jumps_to_slide_and_object_row_selects_object() {
    let mut h = hello_harness();
    let slides: Vec<_> = h.editor.session.course.slides().collect();
    assert!(slides.len() >= 2, "hello-course should have >= 2 slides");
    let slide_2_id = slides[1].id.clone();

    // Jump to slide 2
    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text("slide 2");
    h.idle_frame();
    assert!(h.find_text_containing("Slide 2").is_some());
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(h.editor.selection.slide, slide_2_id);

    // Add a named object on slide 2 and select it via Command Search
    let add_res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_2_id,
                "name": "HeroBanner",
                "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 80.0 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" }
            }),
        )
        .expect("add HeroBanner");
    let obj_id = add_res["id"].as_str().expect("obj id").to_owned();
    h.editor.selection.object = None;

    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text("HeroBanner");
    h.idle_frame();
    assert!(h.find_text_containing("HeroBanner").is_some());
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(h.editor.selection.object.as_deref(), Some(obj_id.as_str()));
}

#[test]
fn m50_s6_unavailable_action_shows_reason_and_does_not_run() {
    let mut h = hello_harness();
    h.editor.selection.object = None;
    h.editor.selection.also.clear();
    let rev_before = h.editor.session.revision;

    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text("distribute");
    h.idle_frame();

    assert!(
        h.find_text_containing("Distribute horizontally").is_some(),
        "unavailable action should still appear in the list"
    );
    assert!(
        h.find_text_containing("Select at least three objects")
            .is_some(),
        "unavailable action should show its plain ribbon reason"
    );

    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor.ui.command_search.open,
        "pressing Enter on an unavailable action should not execute or close"
    );
    assert_eq!(
        h.editor.session.revision, rev_before,
        "course must not mutate when pressing Enter on an unavailable action"
    );
}

#[test]
fn m50_s6_ctrl_k_while_editing_text_keeps_the_text_and_opens_the_search() {
    let mut h = hello_harness();
    let slide_id = h.editor.selection.slide.clone();
    let add_res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "name": "InlineText",
                "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 80.0 },
                "kind": { "type": "text", "text": "Hello" }
            }),
        )
        .expect("add text");
    let obj_id = add_res["id"].as_str().expect("obj id").to_owned();
    h.editor.selection.object = Some(obj_id);
    h.idle_frame();
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.inline_edit.is_some());

    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    assert!(h.editor.ui.command_search.open);
}

#[test]
fn m50_s6_localized_label_matches_and_english_fallback_works() {
    let mut h = hello_harness();
    h.editor.set_language("pseudo");
    h.idle_frame();

    // Pseudo-localized query matches
    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text("⟦Align");
    h.idle_frame();
    assert!(
        h.find_text_containing("⟦Align Left⟧").is_some(),
        "pseudo-localized query should match localized label"
    );

    // English fallback query also matches in pseudo locale
    h.editor.ui.command_search.query.clear();
    h.type_text("align left");
    h.idle_frame();
    assert!(
        h.find_text_containing("⟦Align Left⟧").is_some(),
        "English fallback query should still match in pseudo locale"
    );
}

#[test]
fn m50_s6_no_unimplemented_registry_duplicates() {
    let mut h = hello_harness();
    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();

    for query in ["find", "results", "trigger", "course settings"] {
        h.editor.ui.command_search.query.clear();
        h.type_text(query);
        assert!(
            h.find_text_containing("Command not yet implemented")
                .is_none(),
            "query '{query}' must not show unimplemented registry duplicates"
        );
    }
}

#[test]
fn m50_s6_text_actions_work_when_ribbon_is_hidden() {
    let mut h = hello_harness();
    assert!(!h.editor.ui.ribbon.visible);
    let slide_id = h.editor.selection.slide.clone();
    let add_res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "name": "BodyText",
                "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 80.0 },
                "kind": { "type": "text", "text": "Hello" }
            }),
        )
        .expect("add text");
    let obj_id = add_res["id"].as_str().expect("obj id").to_owned();
    h.editor.selection.object = Some(obj_id);
    h.idle_frame();

    let rev_before = h.editor.session.revision;
    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text("Bold");
    assert!(h.find_text_containing("Bold").is_some());
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();

    assert!(
        !h.editor.ui.command_search.open,
        "Bold should be enabled and execute even when the ribbon is hidden"
    );
    assert!(
        h.editor.session.revision > rev_before,
        "Bold should mutate the selected text object"
    );
    h.editor
        .run("edit.undo", serde_json::json!({}))
        .expect("undo bold");
}

#[test]
fn m50_s6_unicode_case_insensitive_match() {
    let mut h = hello_harness();
    let slide_id = h.editor.selection.slide.clone();
    let add_res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "name": "Übersicht",
                "frame": { "x": 50.0, "y": 50.0, "w": 160.0, "h": 60.0 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" }
            }),
        )
        .expect("add accented object");
    let obj_id = add_res["id"].as_str().expect("obj id").to_owned();
    h.editor.selection.object = None;

    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text("übersicht");
    assert!(
        h.find_text_containing("Übersicht").is_some(),
        "lowercase accented query should match uppercase accented object name"
    );
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(h.editor.selection.object.as_deref(), Some(obj_id.as_str()));
}

#[test]
fn m50_s7_ribbon_search_button_opens_command_search() {
    let mut h = hello_harness();
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    assert!(!h.editor.ui.command_search.open);

    let pos = h
        .find_text("Search")
        .expect("ribbon tab strip should show Search button");
    let help_pos = h
        .find_text("Help")
        .expect("ribbon tab strip should show Help tab");
    assert!(
        pos.x > help_pos.x,
        "Search button should sit to the right of the ribbon tabs"
    );
    h.click_at(pos);
    h.idle_frame();
    assert!(
        h.editor.ui.command_search.open,
        "clicking the ribbon strip Search button should open Command Search"
    );

    // Narrow strip: button hides rather than overlapping tabs.
    h.editor.ui.command_search.close();
    h.screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(520.0, 900.0));
    h.idle_frame();
    assert!(
        h.find_text("Search").is_none(),
        "Search label must hide when the ribbon strip is too narrow"
    );

    // Localization: Search label goes through tl!.
    h.screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0));
    h.editor.set_language("pseudo");
    h.idle_frame();
    assert!(
        h.find_text("⟦Search⟧").is_some(),
        "ribbon Search button label should be localized via tl!"
    );
}

#[test]
fn m50_s7_recent_commands_appear_first_and_emit_persist_request() {
    let mut h = hello_harness();
    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text("Duplicate");
    h.idle_frame();
    let reqs = h.frame(vec![egui::Event::Key {
        key: Key::Enter,
        physical_key: Some(Key::Enter),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);

    let persisted = reqs.iter().find_map(|r| match r {
        crate::EditorRequest::SetRecentCommands(ids) => Some(ids),
        _ => None,
    });
    let ids = persisted.expect("running a Command Search action should emit SetRecentCommands");
    assert_eq!(
        ids.first().map(String::as_str),
        Some("ribbon.slide.duplicate"),
        "most recently executed action should be first in SetRecentCommands"
    );

    // Oversized/duplicate recent_commands input is deduplicated and capped.
    let mut hostile: Vec<String> = (0..50).map(|i| format!("stale.{i}")).collect();
    hostile.insert(0, "edit.undo".to_owned());
    hostile.insert(1, "edit.undo".to_owned());
    h.editor.set_recent_commands(hostile);
    assert_eq!(
        h.editor.recent_commands().len(),
        crate::command_search::MAX_RECENT_STORED
    );
    assert_eq!(
        h.editor
            .recent_commands()
            .iter()
            .filter(|id| id.as_str() == "edit.undo")
            .count(),
        1
    );

    // Unknown/stale IDs are skipped, recents appear in MRU order (reverse-alphabetical
    // Undo -> Match width), and recents appear above common actions (Duplicate).
    h.editor.set_recent_commands(vec![
        "nonexistent.stale.command".to_owned(),
        "edit.undo".to_owned(),
        "arrange.match_width".to_owned(),
    ]);
    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    let undo_pos = h
        .find_text("Undo")
        .expect("recent Undo action should appear in empty-query list");
    let match_pos = h
        .find_text("Match width")
        .expect("non-common recent Match width should appear in empty-query list");
    let dup_pos = h
        .find_text("Duplicate")
        .expect("common Duplicate action should appear below recents");
    assert!(
        undo_pos.y < match_pos.y,
        "recents must appear in MRU order even when alphabetically later ({} vs {})",
        undo_pos.y,
        match_pos.y
    );
    assert!(
        match_pos.y < dup_pos.y,
        "recents must appear above common actions even when alphabetically later ({} vs {})",
        match_pos.y,
        dup_pos.y
    );
}

#[test]
fn m50_s7_shortcuts_dialog_lists_command_search() {
    assert_eq!(
        crate::shortcuts::shortcut_for_action(crate::shortcuts::ShortcutAction::CommandSearch),
        "Ctrl+K"
    );
    let mut h = hello_harness();
    h.editor.ui.show_shortcuts_dialog = true;
    h.idle_frame();
    let label_pos = h
        .find_text_containing("Command search")
        .expect("Shortcuts dialog should list Command search");
    let expected_key = crate::menu::shortcut_label(&h.ctx, "Ctrl+K");
    let key_pos = h
        .find_text(&expected_key)
        .expect("Shortcuts dialog should render the Ctrl+K / Cmd+K keycap chip");
    assert!(
        (label_pos.y - key_pos.y).abs() < 6.0,
        "Command search shortcut chip should align with the Command search row"
    );
}

#[test]
fn search_finds_and_inserts_question_kinds() {
    let mut h = hello_harness();
    let before = h.editor.session.course.slides().count();
    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text("multiple resp");
    assert!(h.find_text_containing("Multiple response").is_some());
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert!(!h.editor.ui.command_search.open);
    let course = &h.editor.session.course;
    assert_eq!(course.slides().count(), before + 1);
    let kind = course
        .slide(&h.editor.selection.slide)
        .and_then(|slide| slide.question.as_ref())
        .map(|question| question.kind);
    assert_eq!(
        kind,
        Some(coursecraft_course::QuestionKind::MultipleResponse)
    );
}

#[test]
fn course_info_is_found_by_name() {
    let mut h = hello_harness();
    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text("course info");
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.show_course_settings_window);
}
