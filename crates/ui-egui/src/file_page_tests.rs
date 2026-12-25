//! The File page, opened from the ribbon's File tab (ribbon.md › File).

use crate::EditorRequest;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Key, Modifiers};

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn with_ribbon() -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

fn open_page(h: &mut TestHarness) {
    let pos = h.find_text("File").expect("File tab");
    h.click_at(pos);
    h.idle_frame();
    assert!(h.editor.ui.file_page.open, "the File tab opens the page");
}

#[test]
fn the_ribbon_replaces_the_menu_bar() {
    let mut h = with_ribbon();
    let file = h.find_text("File").expect("File tab");
    assert!(
        file.y < crate::ribbon::STRIP_H,
        "the File tab is at the very top: {file:?}"
    );
    assert!(h.find_text("Edit").is_none(), "no Edit menu");
}

#[test]
fn the_page_lists_the_file_commands() {
    let mut h = with_ribbon();
    open_page(&mut h);
    for text in [
        "Back",
        "New",
        "Save As…",
        "Recent",
        "Import",
        "Export",
        "Translation",
        "Publish…",
        "Preferences…",
        "Quit",
    ] {
        assert!(h.find_text(text).is_some(), "{text:?} missing");
    }
}

#[test]
fn escape_and_back_return_to_the_editor() {
    let mut h = with_ribbon();
    open_page(&mut h);
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(!h.editor.ui.file_page.open, "Esc closes");
    open_page(&mut h);
    let back = h.find_text("Back").expect("Back");
    h.click_at(back);
    h.idle_frame();
    assert!(!h.editor.ui.file_page.open, "Back closes");
}

#[test]
fn an_action_closes_the_page_and_runs() {
    let mut h = with_ribbon();
    open_page(&mut h);
    let prefs = h.find_text("Preferences…").expect("Preferences");
    h.click_at(prefs);
    h.idle_frame();
    assert!(!h.editor.ui.file_page.open);
    assert!(h.editor.ui.prefs.open, "Preferences opened");
}

#[test]
fn a_section_shows_its_choices() {
    let mut h = with_ribbon();
    open_page(&mut h);
    let import = h.find_text("Import").expect("Import entry");
    h.click_at(import);
    h.idle_frame();
    assert!(h.editor.ui.file_page.open, "a section keeps the page open");
    let pptx = h.find_text("PowerPoint…").expect("PowerPoint choice");
    let requests = h.click_at_requests(pptx);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::PickPptx)),
        "{requests:?}"
    );
}

#[test]
fn file_import_lists_scorm_package() {
    let mut h = with_ribbon();
    open_page(&mut h);
    let import = h.find_text("Import").expect("Import entry");
    h.click_at(import);
    h.idle_frame();
    let scorm = h.find_text("SCORM Package…").expect("SCORM choice");
    let requests = h.click_at_requests(scorm);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::PickScorm)),
        "{requests:?}"
    );
}

fn welcome() -> TestHarness {
    let mut h = with_ribbon();
    h.editor.ui.show_welcome = true;
    h.editor.ui.has_loaded_course = false;
    h.editor.ui.file_page.section = crate::file_page::FileSection::Start;
    for _ in 0..2 {
        h.idle_frame();
    }
    h
}

#[test]
fn the_welcome_screen_is_the_file_page_at_start() {
    let mut h = welcome();
    for text in [
        "Start",
        "New blank course",
        "Explore an example",
        "Start from a template",
        "Recent courses",
        "Preferences…",
    ] {
        assert!(h.find_text(text).is_some(), "{text:?} missing");
    }
    // Nothing to save, publish or go back to yet: those entries are left out.
    for text in [
        "Back to course",
        "Save",
        "Save As…",
        "Save Slide as Template",
        "Version History…",
        "Export",
        "Translation",
        "Fonts",
        "Publish…",
        "Course Info…",
        "Check Course",
        "Close",
    ] {
        assert!(h.find_text(text).is_none(), "{text:?} needs a course");
    }
    // One way to a blank course besides New, and Open once.
    assert_eq!(h.find_texts("New blank course").len(), 1);
    assert!(h.find_text("Blank").is_none());
    assert_eq!(h.find_texts("Open…").len(), 1);
    // Esc doesn't leave the welcome screen either.
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.show_welcome);
}

#[test]
fn new_on_the_welcome_page_starts_a_course() {
    let mut h = welcome();
    let new = h.find_text("New").expect("New entry");
    let reqs = h.click_at_requests(new);
    assert!(reqs.iter().any(|r| matches!(r, EditorRequest::New)));
    // The page closes when the course has really loaded (the shell replaces it).
    assert!(h.editor.ui.show_welcome);
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    h.editor.replace_course(course);
    assert!(!h.editor.ui.show_welcome);
    assert!(h.editor.ui.has_loaded_course);
}

#[test]
fn a_template_on_the_start_section_opens_from_the_file_tab_too() {
    let mut h = with_ribbon();
    h.editor.ui.file_page.section = crate::file_page::FileSection::Start;
    open_page(&mut h);
    let name = crate::welcome::TemplateId::QuickKnowledgeCheck.name();
    let card = h.find_text(name).expect("template card");
    h.click_at(card);
    h.idle_frame();
    assert!(!h.editor.ui.file_page.open, "the page closes");
    assert_eq!(h.editor.session.course.id, "quick-knowledge-check");
}

#[test]
fn recent_courses_get_a_thumbnail_and_drop_it_when_they_leave_the_list() {
    let mut h = welcome();
    let path = "/courses/hello.ccraft".to_owned();
    h.editor.set_recent(vec![path.clone()]);
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    h.editor.set_recent_preview(path.clone(), &course);
    assert_eq!(h.editor.recent_previews.len(), 1);
    for _ in 0..2 {
        h.idle_frame();
    }
    assert!(h.find_text("hello.ccraft").is_some(), "the recent row");
    h.editor.set_recent(Vec::new());
    assert!(h.editor.recent_previews.is_empty());
}

#[test]
fn m54_i02_file_page_disables_desktop_only_entries_when_file_ops_unavailable() {
    assert!(crate::file_page::desktop_only_enabled(true, false));
    assert!(!crate::file_page::desktop_only_enabled(false, false));
    assert!(!crate::file_page::desktop_only_enabled(true, true));
    assert!(!crate::file_page::desktop_only_enabled(false, true));

    let mut h = with_ribbon();
    h.editor.file_ops_available = false;
    assert!(!crate::file_page::desktop_file_ops(&h.editor));
    open_page(&mut h);

    let quit = h.find_text("Quit").expect("Quit entry");
    let reqs = h.click_at_requests(quit);
    assert!(
        !reqs.iter().any(|r| matches!(r, EditorRequest::Quit)),
        "Quit must be disabled when file_ops_available is false: {reqs:?}"
    );
    assert!(h.editor.ui.file_page.open);

    let import = h.find_text("Import").expect("Import entry");
    h.click_at(import);
    h.idle_frame();
    let csv = h
        .find_text("Questions from CSV…")
        .expect("Questions from CSV choice");
    let reqs = h.click_at_requests(csv);
    assert!(
        !reqs
            .iter()
            .any(|r| matches!(r, EditorRequest::ImportQuestionsCsv)),
        "Questions from CSV must be disabled when file_ops_available is false: {reqs:?}"
    );
    assert!(h.editor.ui.file_page.open);

    let export = h.find_text("Export").expect("Export entry");
    h.click_at(export);
    h.idle_frame();
    for label in ["Video (MP4)…", "PDF for review…", "Word for review…"] {
        let pos = h.find_text(label).expect(label);
        let reqs = h.click_at_requests(pos);
        assert!(
            reqs.is_empty(),
            "{label} must be disabled when file_ops_available is false: {reqs:?}"
        );
        assert!(
            h.editor.ui.file_page.open,
            "{label} must not close the file page when disabled"
        );
        assert!(
            !h.editor.ui.show_export_video && !h.editor.ui.show_export_review,
            "{label} must not open export dialog when disabled"
        );
    }
}
