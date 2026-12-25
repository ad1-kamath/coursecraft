//! Questions on their own slide, the New Slide gallery, the start page, the status bar chip,
//! the empty-slide card and spelling in other languages.

use crate::test_harness::TestHarness;
use crate::{BottomTab, spell_check, toolbar};
use coursecraft_course::{Course, QuestionKind};
use coursecraft_engine::Session;
use coursecraft_render::ThemeMode;
use egui::{Key, Modifiers};
use serde_json::json;

fn new_course() -> Course {
    Session::new_course("Course").course
}

fn with_ribbon(course: Course, size: (f32, f32), mode: ThemeMode) -> TestHarness {
    let mut h = TestHarness::new_with_theme(course, size, mode);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        ..crate::dock::LayoutPrefs::default()
    });
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

fn add_text(h: &mut TestHarness, text: &str) {
    let slide = h.editor.selection.slide.clone();
    h.editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "kind": { "type": "text", "text": text },
                "frame": { "x": 100, "y": 100, "w": 900, "h": 200 },
            }),
        )
        .expect("text added");
    h.editor.selection.clear_objects();
}

// ---------------------------------------------------------------- questions

#[test]
fn a_question_gets_a_new_slide_after_the_current_one_in_one_undo_step() {
    for kind in crate::question::ALL_QUESTION_KINDS {
        let mut h = TestHarness::new(new_course());
        add_text(&mut h, "Content");
        h.editor.run("slide.add", json!({ "id": "last" }));
        let first = h.editor.session.course.scenes[0].slides[0].id.clone();
        h.editor.selection.slide = first.clone();
        let before = h.editor.session.course.clone();

        toolbar::insert_question(&mut h.editor, kind);

        let slides = &h.editor.session.course.scenes[0].slides;
        assert_eq!(slides.len(), 3, "{kind:?}: {:?}", h.editor.ui.last_error);
        assert_eq!(slides[0], before.scenes[0].slides[0], "{kind:?}: untouched");
        assert_eq!(slides[1].id, h.editor.selection.slide, "{kind:?}: selected");
        assert_eq!(
            slides[1].question.as_ref().map(|q| q.kind),
            Some(kind),
            "{kind:?}"
        );
        assert_eq!(slides[2].id, "last");
        assert_eq!(h.editor.ui.bottom_tab, BottomTab::Question);
        h.editor.run("edit.undo", json!({}));
        assert_eq!(h.editor.session.course, before, "{kind:?}: one undo");
    }
}

#[test]
fn a_question_uses_a_slide_with_nothing_on_it() {
    let mut h = TestHarness::new(new_course());
    let slide = h.editor.selection.slide.clone();
    toolbar::insert_question(&mut h.editor, QuestionKind::TrueFalse);
    assert_eq!(h.editor.session.course.slides().count(), 1);
    assert_eq!(h.editor.selection.slide, slide);
    assert!(
        h.editor
            .session
            .course
            .slides()
            .all(|s| s.question.is_some())
    );
    // The slide now has a question, so the next one goes on a slide of its own.
    toolbar::insert_question(&mut h.editor, QuestionKind::MultipleChoice);
    assert_eq!(h.editor.session.course.slides().count(), 2);
    assert_ne!(h.editor.selection.slide, slide);
}

#[test]
fn a_question_leaves_an_open_layer_and_joins_an_open_bank() {
    let mut h = TestHarness::new(new_course());
    add_text(&mut h, "Content");
    let slide = h.editor.selection.slide.clone();
    h.editor.run("layer.add", json!({ "slide": slide }));
    assert!(h.editor.selection.layer.is_some());
    toolbar::insert_question(&mut h.editor, QuestionKind::Matching);
    assert!(h.editor.selection.layer.is_none());

    let bank = h
        .editor
        .run("bank.create", json!({ "title": "Pool" }))
        .unwrap()["id"]
        .clone();
    let in_bank = h
        .editor
        .run("bank.add_question", json!({ "bank": bank }))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    h.editor.selection.slide = in_bank;
    let slides = h.editor.session.course.slides().count();
    toolbar::insert_question(&mut h.editor, QuestionKind::Sequence);
    assert_eq!(h.editor.session.course.slides().count(), slides);
    assert_eq!(h.editor.session.course.banks[0].slides.len(), 2);
    assert_eq!(
        h.editor.session.course.banks[0].slides[1].id,
        h.editor.selection.slide
    );
}

#[test]
fn the_question_menu_is_grouped_with_one_browse_entry() {
    for size in [(1366.0, 768.0), (1920.0, 1080.0)] {
        let mut h = with_ribbon(new_course(), size, ThemeMode::Dark);
        add_text(&mut h, "Content");
        h.editor.ui.ribbon.tab = "slides";
        h.idle_frame();
        let button = h.find_text_containing("Question").expect("Question button");
        h.click_at(button);
        for _ in 0..3 {
            h.idle_frame();
        }
        for text in ["Graded", "Survey", "Custom", "Browse questions…", "Essay"] {
            let at = h.find_text_last(text).unwrap_or_else(|| panic!("{text}"));
            assert!(h.screen_rect.contains(at), "{text} at {at:?} in {size:?}");
        }
        assert!(h.find_text("Browse survey questions…").is_none());
        assert!(h.find_text("Insert slide…").is_none());
        let pick = h.find_text_last("Likert scale").expect("a survey kind");
        h.click_at(pick);
        h.idle_frame();
        assert_eq!(h.editor.session.course.slides().count(), 2);
    }
}

// ---------------------------------------------------------------- New Slide

#[test]
fn the_gallery_shows_basic_layouts_only_where_the_course_has_no_like() {
    let names = |course: &Course| -> Vec<(String, bool)> {
        crate::new_slide_menu::gallery_entries(course)
            .into_iter()
            .map(|e| (e.name, e.builtin))
            .collect()
    };
    // A new course has its own standard layouts for everything.
    let own = names(&new_course());
    assert!(own.iter().all(|(_, basic)| !basic), "{own:?}");
    assert_eq!(own.iter().filter(|(name, _)| name == "Blank").count(), 1);
    // The same layouts under other names still stand for the basic ones.
    let mut renamed = new_course();
    for (i, master) in renamed.masters.iter_mut().enumerate() {
        master.title = format!("Disposizione {i}");
    }
    assert!(names(&renamed).iter().all(|(_, basic)| !basic));
    // Without masters the basic layouts are all there is.
    let bare = names(&Session::blank("Bare").course);
    assert_eq!(bare.len(), 5, "{bare:?}");
    assert!(bare.iter().all(|(_, basic)| *basic));
}

#[test]
fn the_new_slide_menu_fits_and_adds_the_picked_layout() {
    for size in [(1024.0, 600.0), (1366.0, 768.0), (1920.0, 1080.0)] {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let mut h = with_ribbon(new_course(), size, mode);
            h.editor.ui.ribbon.tab = "home";
            h.idle_frame();
            let arrow = h.find_text("New\nSlide").expect("New Slide");
            h.click_at(arrow);
            for _ in 0..5 {
                h.idle_frame();
            }
            for text in [
                "Layouts in this course",
                "Title Slide",
                "Slide designs",
                "Question",
                "Import",
                "Browse all slides & questions…",
            ] {
                let at = h
                    .find_text_containing_last(text)
                    .unwrap_or_else(|| panic!("{text} at {size:?}"));
                assert!(
                    at.y < size.1 - 8.0 && at.x < size.0 - 8.0,
                    "{text} at {at:?} in {size:?}"
                );
            }
            let report = h.layout_report(2);
            assert!(report.findings.is_empty(), "{size:?} {:?}", report.findings);
            let tile = h.find_text_last("Two Content").expect("a layout");
            if tile.y < size.1 * 0.6 {
                h.click_at(tile);
                h.idle_frame();
                assert_eq!(h.editor.session.course.slides().count(), 2, "{size:?}");
                let slide = h.editor.selection.slide.clone();
                let master = h
                    .editor
                    .session
                    .course
                    .slide(&slide)
                    .unwrap()
                    .master
                    .clone();
                let title = h
                    .editor
                    .session
                    .course
                    .master(&master.unwrap())
                    .unwrap()
                    .title
                    .clone();
                assert_eq!(title, "Two Content");
            }
        }
    }
}

// ---------------------------------------------------------------- empty slides

#[test]
fn the_empty_card_leaves_placeholders_alone() {
    let mut h = with_ribbon(new_course(), (1366.0, 768.0), ThemeMode::Dark);
    let slide = h.editor.selection.slide.clone();
    assert!(h.find_text("Add something to this slide").is_none());
    assert!(h.find_text("Click to add title").is_some());
    assert!(h.find_text("Click to add text").is_some());

    h.editor.run("layer.add", json!({ "slide": slide }));
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("Add something to this layer").is_some());
    assert!(h.find_text("Add something to this slide").is_none());

    let mut h = TestHarness::new(Session::blank("Bare").course);
    h.idle_frame();
    assert!(h.find_text("Add something to this slide").is_some());
}

// ---------------------------------------------------------------- the chip

#[test]
fn unfinished_work_does_not_light_the_chip_but_check_course_lists_it() {
    let mut h = TestHarness::new(new_course());
    h.idle_frame();
    assert!(
        h.editor.ui.validation_warnings > 0,
        "validation itself still advises a Finish button"
    );
    assert!(h.find_text("No problems").is_some());

    let slide = h.editor.selection.slide.clone();
    h.editor.run("layer.add", json!({ "slide": slide }));
    let layer = h.editor.selection.layer.clone().unwrap();
    h.editor.run("slide.add", json!({}));
    h.editor.refresh_validation();
    h.idle_frame();
    assert!(
        h.find_text("No problems").is_some(),
        "{:?}",
        h.editor.ui.validation_issues
    );
    assert!(
        h.editor
            .ui
            .validation_issues
            .iter()
            .any(|i| i.message.contains("never shown")),
        "still listed"
    );

    // A layer with something on it that nothing shows is worth a look.
    h.editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "layer": layer,
                "kind": { "type": "text", "text": "Feedback" },
                "frame": { "x": 100, "y": 100, "w": 300, "h": 80 },
            }),
        )
        .expect("object on the layer");
    h.editor.refresh_validation();
    h.idle_frame();
    assert!(h.find_text("1 thing to check").is_some());
    assert_eq!(crate::status::check_summary(2), "2 things to check");
}

// ---------------------------------------------------------------- start page

#[test]
fn the_start_page_fits_with_and_without_recent_courses() {
    for size in [(1366.0, 768.0), (1920.0, 1080.0)] {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            for recent in [0usize, 1, 7] {
                let mut h = with_ribbon(new_course(), size, mode);
                h.editor.ui.show_welcome = true;
                h.editor.ui.has_loaded_course = false;
                h.editor.recent_files = (0..recent)
                    .map(|i| {
                        format!("/home/author/Documents/A long folder name {i}/Course {i}.ccraft")
                    })
                    .collect();
                let report = h.layout_report(3);
                assert!(
                    report.findings.is_empty(),
                    "{size:?} {mode:?} {recent}: {:?}",
                    report.findings
                );
                assert!(h.find_text("Quit").is_some_and(|at| at.y < size.1));
                if recent > 0 {
                    let card = h.find_text("Course 0.ccraft").expect("recent card");
                    let tile = h.find_text("New blank course").expect("tile");
                    assert!(card.y < tile.y, "recent courses come first");
                    let requests = h.click_at_requests(card);
                    assert!(
                        requests
                            .iter()
                            .any(|r| matches!(r, crate::EditorRequest::OpenRecent(0)))
                    );
                }
            }
        }
    }
}

#[test]
fn the_file_column_fits_a_small_window_with_a_course_open() {
    let mut h = with_ribbon(new_course(), (1366.0, 768.0), ThemeMode::Dark);
    crate::file_page::open(&mut h.editor);
    for _ in 0..3 {
        h.idle_frame();
    }
    for text in ["Back", "Save", "Fonts", "Check Course", "Close", "Quit"] {
        let at = h.find_text(text).unwrap_or_else(|| panic!("{text}"));
        assert!(at.y < 760.0, "{text} at {at:?}");
    }
    h.press(Key::Escape, Modifiers::NONE);
    assert!(!h.editor.ui.file_page.open);
}

// ---------------------------------------------------------------- spelling

const ITALIAN: &[&str] = &[
    "Benvenuti al corso di formazione sulla sicurezza",
    "In questa lezione impariamo a riconoscere i rischi in ufficio",
    "Fai clic su Avanti per continuare",
    "Non toccare la macchina quando è in funzione.",
];
const GERMAN: &[&str] = &[
    "Willkommen zum Kurs über Sicherheit am Arbeitsplatz",
    "Klicken Sie auf Weiter, um die Lektion zu starten",
    "Der Notausgang ist hinter der Tür",
];
const ENGLISH: &[&str] = &[
    "Teh fire exit is behind the secnd door on the left.",
    "Click Next to contniue with the lesson",
    "Welcom to the safety course for new staff",
];

fn marked(h: &mut TestHarness, text: &str) -> Vec<String> {
    h.editor
        .spell_words(text)
        .into_iter()
        .map(|w| w.misspelling.word)
        .collect()
}

#[test]
fn foreign_sentences_are_not_marked_and_english_typos_are() {
    let mut h = TestHarness::new(new_course());
    for text in ITALIAN.iter().chain(GERMAN) {
        assert_eq!(marked(&mut h, text), Vec::<String>::new(), "{text}");
    }
    assert_eq!(marked(&mut h, ENGLISH[0]), ["Teh", "secnd"]);
    assert_eq!(marked(&mut h, ENGLISH[1]), ["contniue"]);
    assert_eq!(marked(&mut h, ENGLISH[2]), ["Welcom"]);
    // One word alone in a course that says nothing yet is checked.
    assert_eq!(marked(&mut h, "Welcom"), ["Welcom"]);

    // Told that the course is English, it marks every unknown word.
    h.editor
        .run("course.update", json!({ "language": "en" }))
        .expect("language set");
    assert!(marked(&mut h, ITALIAN[0]).len() > 2);
}

#[test]
fn a_short_text_is_judged_with_its_course() {
    let mut h = TestHarness::new(new_course());
    for text in ITALIAN {
        add_text(&mut h, text);
    }
    assert_eq!(marked(&mut h, "Avanti"), Vec::<String>::new());
    spell_check::open(&mut h.editor);
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.spell_check.issues.is_empty());
    assert!(h.editor.ui.spell_check.skipped > 0);
    assert!(h.find_text_containing("does not look English").is_some());

    let mut h = TestHarness::new(new_course());
    for text in ENGLISH {
        add_text(&mut h, text);
    }
    assert_eq!(marked(&mut h, "Welcom"), ["Welcom"]);
    assert_eq!(spell_check::collect_issues(&mut h.editor).len(), 4);
}
