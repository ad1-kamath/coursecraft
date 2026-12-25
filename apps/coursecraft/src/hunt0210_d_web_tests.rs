//! Hunt0210 area D probes for the web editor's on-demand language catalogs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::wasm_app::{WebCatalogOutcome, apply_web_catalog_outcome};

#[test]
fn hunt0210_d_web_catalog_failed_outcome_restores_loaded_language() {
    let course = coursecraft_engine::Session::blank("Course").course;
    let mut editor = coursecraft_ui_egui::Editor::new(course);
    editor.set_language("de");
    // The UI (Preferences / start-screen language button) sets the requested
    // language on the editor before emitting SetLanguage, so the web host
    // captures "previous" *after* that change: previous == the code being fetched.
    editor.set_language("ta");
    let previous = editor.language.clone();
    assert_eq!(previous, "ta");
    let mut installed = Vec::new();
    let mut saved = Vec::new();
    apply_web_catalog_outcome(
        &mut editor,
        WebCatalogOutcome::Failed {
            code: "ta".to_owned(),
            previous,
        },
        |code, _| installed.push(code.to_owned()),
        |lang| saved.push(lang.to_owned()),
    );
    assert!(installed.is_empty());
    assert!(saved.is_empty());
    assert_eq!(
        editor.language, "de",
        "after a failed catalog fetch the editor must return to the loaded language de, not stay on ta"
    );
}

#[test]
fn hunt0210_d_web_invalid_catalog_body_restores_loaded_language() {
    let course = coursecraft_engine::Session::blank("Course").course;
    let mut editor = coursecraft_ui_egui::Editor::new(course);
    editor.set_language("de");
    editor.set_language("ta");
    let mut installed = Vec::new();
    let mut saved = Vec::new();
    apply_web_catalog_outcome(
        &mut editor,
        WebCatalogOutcome::Loaded {
            setting: "ta".to_owned(),
            code: "ta".to_owned(),
            tsv: "<!doctype html><html>404</html>".to_owned(),
        },
        |code, _| installed.push(code.to_owned()),
        |lang| saved.push(lang.to_owned()),
    );
    assert!(installed.is_empty());
    assert!(saved.is_empty());
    assert_eq!(
        editor.language, "de",
        "a 200 response with an HTML body must return to de, not leave ta selected with English UI"
    );
}

#[test]
fn hunt0210_d_web_stale_catalog_response_does_not_override_newer_choice() {
    let course = coursecraft_engine::Session::blank("Course").course;
    let mut editor = coursecraft_ui_egui::Editor::new(course);
    editor.set_language("de");
    // User picks ta (fetch in flight), then changes their mind to fr, whose
    // catalog is already loaded and applies at once.
    editor.set_language("fr");
    let mut installed = Vec::new();
    let mut saved = Vec::new();
    apply_web_catalog_outcome(
        &mut editor,
        WebCatalogOutcome::Loaded {
            setting: "ta".to_owned(),
            code: "ta".to_owned(),
            tsv: "# header\n\tFile\tملف\n".to_owned(),
        },
        |code, _| installed.push(code.to_owned()),
        |lang| saved.push(lang.to_owned()),
    );
    assert_eq!(
        editor.language, "fr",
        "a late response for the abandoned ta request must not replace the newer fr choice"
    );
    assert!(
        saved.is_empty(),
        "the abandoned ta response must not be persisted as the language (saved {saved:?})"
    );
}

#[test]
fn hunt0210_d_web_html_with_tabs_accepted_as_catalog() {
    let course = coursecraft_engine::Session::blank("Course").course;
    let mut editor = coursecraft_ui_egui::Editor::new(course);
    editor.set_language("de");
    editor.set_language("ta");
    let html = "<html>\n\t<head>\t<title>404</title>\n\t</head>\n</html>\n";
    let mut installed = Vec::new();
    let mut saved = Vec::new();
    apply_web_catalog_outcome(
        &mut editor,
        WebCatalogOutcome::Loaded {
            setting: "ta".to_owned(),
            code: "ta".to_owned(),
            tsv: html.to_owned(),
        },
        |code, _| installed.push(code.to_owned()),
        |lang| saved.push(lang.to_owned()),
    );
    assert!(
        installed.is_empty(),
        "an HTML page with tab-indented markup is not a catalog and must be rejected"
    );
    assert!(
        saved.is_empty(),
        "a rejected HTML body must never persist the language"
    );
}

#[test]
fn hunt0210_d_web_cut_catalog_accepted_and_persisted() {
    let course = coursecraft_engine::Session::blank("Course").course;
    let mut editor = coursecraft_ui_egui::Editor::new(course);
    editor.set_language("de");
    editor.set_language("ta");
    // A transfer cut part-way through a row: valid UTF-8, one complete row, then
    // a line whose translation stops mid-word with no final newline.
    let cut = "# header\n\tFile\tகோப்பு\n\tSave\tசே";
    let mut installed = Vec::new();
    let mut saved = Vec::new();
    apply_web_catalog_outcome(
        &mut editor,
        WebCatalogOutcome::Loaded {
            setting: "ta".to_owned(),
            code: "ta".to_owned(),
            tsv: cut.to_owned(),
        },
        |code, _| installed.push(code.to_owned()),
        |lang| saved.push(lang.to_owned()),
    );
    assert!(
        installed.is_empty(),
        "a catalog cut off mid-row must not be installed as a full catalog"
    );
    assert!(
        saved.is_empty(),
        "a cut catalog must never persist the language (saved {saved:?})"
    );
}
