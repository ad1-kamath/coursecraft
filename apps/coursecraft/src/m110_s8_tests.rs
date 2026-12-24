//! M110 s8: theme pack files in the desktop app. Everything happens in scratch folders.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use coursecraft_course::Course;
use coursecraft_engine::{PackChoice, build_theme_pack};
use coursecraft_ui_egui::EditorRequest;

use crate::EditorApp;
use crate::theme_library::{Jobs, is_pack_file, list, pack_path, theme_packs_dir};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

fn scratch(sub: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/agy-scratch")
        .join(format!("m110-s8-{sub}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn bytes(name: &str) -> Vec<u8> {
    let course = Course::from_json(HELLO).unwrap();
    let description = coursecraft_course::PackDescription {
        format_version: coursecraft_course::PACK_FORMAT_VERSION,
        id: "pack-test".to_owned(),
        name: name.to_owned(),
        ..Default::default()
    };
    let choice = PackChoice {
        description,
        masters: Default::default(),
        templates: Default::default(),
    };
    let built = build_theme_pack(&course, [], &choice).unwrap();
    coursecraft_format::write_theme_pack(&built.pack).unwrap()
}

fn scanned(jobs: &mut Jobs, dir: &Path) -> Vec<String> {
    jobs.scan(dir);
    loop {
        if let Some(found) = jobs.scanned() {
            return found.into_iter().map(|e| e.key).collect();
        }
        if !jobs.busy() {
            return Vec::new();
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn m110_s8_two_packs_of_one_name_get_two_files() {
    let dir = scratch("names");
    let jobs = Jobs::default();
    let one = jobs
        .library(&dir)
        .save("Look.cctheme", &bytes("Look"), None);
    let two = jobs
        .library(&dir)
        .save("look.cctheme", &bytes("Look"), None);
    assert_eq!(one.unwrap(), "look.cctheme");
    assert_eq!(two.unwrap(), "look-2.cctheme");
    let out = jobs
        .library(&dir)
        .save("../../out.cctheme", &bytes("x"), None);
    assert!(theme_packs_dir(&dir).join(out.unwrap()).is_file());
}

#[test]
fn m110_s8_a_damaged_file_is_listed_and_kept() {
    let dir = scratch("damaged");
    let folder = theme_packs_dir(&dir);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("broken one é.cctheme"), b"nonsense").unwrap();
    std::fs::write(folder.join("notes.txt"), b"nonsense").unwrap();
    let found = list(&dir, &Default::default());
    assert_eq!(found.len(), 1);
    assert!(found["broken one é.cctheme"].1.damaged.is_some());
    assert!(folder.join("broken one é.cctheme").is_file());
}

#[test]
fn m110_s8_rename_keeps_the_file_and_the_id() {
    let dir = scratch("rename");
    let mut jobs = Jobs::default();
    jobs.library(&dir)
        .save("old.cctheme", &bytes("Old"), None)
        .unwrap();
    scanned(&mut jobs, &dir);
    jobs.library(&dir).rename("old.cctheme", " New ").unwrap();
    let path = pack_path(&dir, "old.cctheme").unwrap();
    let pack = coursecraft_format::read_theme_pack(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(pack.description.name, "New");
    assert_eq!(pack.description.id, "pack-test");
}

#[test]
fn m110_s8_a_file_changed_on_disk_is_not_deleted_or_replaced() {
    let dir = scratch("changed");
    let mut jobs = Jobs::default();
    jobs.library(&dir)
        .save("a.cctheme", &bytes("A"), None)
        .unwrap();
    assert_eq!(scanned(&mut jobs, &dir), ["a.cctheme"]);
    let path = theme_packs_dir(&dir).join("a.cctheme");
    std::fs::write(&path, b"someone else wrote this").unwrap();
    assert!(jobs.library(&dir).delete("a.cctheme").is_err());
    let replaced = jobs
        .library(&dir)
        .save("a.cctheme", &bytes("A"), Some("a.cctheme"));
    assert!(replaced.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"someone else wrote this");
    scanned(&mut jobs, &dir);
    jobs.library(&dir).delete("a.cctheme").unwrap();
    assert!(!path.exists());
}

#[test]
fn m110_s8_only_files_of_the_folder_can_be_named() {
    let dir = scratch("keys");
    std::fs::create_dir_all(theme_packs_dir(&dir)).unwrap();
    std::fs::write(dir.join("secret.cctheme"), b"x").unwrap();
    for key in ["../secret.cctheme", "/etc/passwd", "", "..", "a/b.cctheme"] {
        assert!(pack_path(&dir, key).is_none(), "{key}");
    }
}

#[test]
fn m110_s8_a_renamed_pack_is_still_a_pack() {
    let dir = scratch("renamed");
    let pack = dir.join("look.ccraft");
    std::fs::write(&pack, bytes("Look")).unwrap();
    assert!(is_pack_file(&pack));
    let course = dir.join("course.ccraft");
    let saved =
        coursecraft_format::save_project::<Vec<u8>>(&Course::from_json(HELLO).unwrap(), &[])
            .unwrap();
    std::fs::write(&course, saved).unwrap();
    assert!(!is_pack_file(&course));
    assert!(!is_pack_file(&dir.join("missing.cctheme")));
    let Err(error) = crate::files::open_from(&pack) else {
        panic!("a pack opened as a course");
    };
    assert!(
        error.contains("theme pack") && !error.contains("damaged"),
        "{error}"
    );
}

/// An app with unsaved changes and a course open.
fn dirty_app(config: &Path) -> EditorApp {
    let course = Course::from_json(HELLO).unwrap();
    let mut app = EditorApp::new_desktop(course, Some(config.to_owned()));
    app.editor.ui.show_welcome = false;
    app.editor.ui.has_loaded_course = true;
    app.editor
        .run("slide.add", serde_json::json!({ "title": "Unsaved" }));
    app
}

fn wait(app: &mut EditorApp, done: impl Fn(&EditorApp) -> bool) {
    let ctx = egui::Context::default();
    for _ in 0..2000 {
        app.poll_theme_packs(&ctx);
        if done(app) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the theme pack job did not finish");
}

#[test]
fn m110_s8_opening_a_pack_leaves_the_project_alone() {
    let dir = scratch("open");
    let path = dir.join("look.cctheme");
    std::fs::write(&path, bytes("Look")).unwrap();
    let mut app = dirty_app(&dir);
    let saved = app.project.saved_revision;
    let revision = app.editor.session.revision;
    app.initiate_open(path);
    wait(&mut app, |app| !app.theme_packs.busy());
    assert!(app.error_modal.is_none());
    assert_eq!(app.project.path, None);
    assert_eq!(app.project.saved_revision, saved);
    assert_eq!(app.editor.session.revision, revision);
    assert!(app.editor.has_open_theme_pack());
}

#[test]
fn m110_s8_a_pack_given_at_launch_shows_over_the_start_page() {
    let dir = scratch("launch");
    let path = dir.join("look.cctheme");
    std::fs::write(&path, bytes("Look")).unwrap();
    let mut app = EditorApp::new_desktop(Course::from_json(HELLO).unwrap(), Some(dir.clone()));
    app.startup(Some(path), false);
    wait(&mut app, |app| app.editor.has_open_theme_pack());
    assert!(app.editor.ui.show_welcome);
    assert!(!app.editor.has_loaded_course());
    app.handle_request(
        EditorRequest::NewCourseWithThemePack,
        &egui::Context::default(),
    );
    assert!(app.editor.has_loaded_course());
    assert!(!app.editor.has_open_theme_pack());
    assert!(!app.editor.session.course.masters.is_empty());
}

#[test]
fn m110_s8_saving_to_the_library_shows_the_pack_in_the_app() {
    let dir = scratch("library");
    let mut app = dirty_app(&dir);
    app.handle_request(
        EditorRequest::SaveThemePack {
            file_name: "look.cctheme".to_owned(),
            bytes: bytes("Look"),
            target: coursecraft_ui_egui::PackTarget::Library { replace: None },
        },
        &egui::Context::default(),
    );
    wait(&mut app, |app| !app.theme_packs.busy());
    assert_eq!(app.editor.theme_pack_names(), ["Look"]);
}

#[test]
fn m110_s8_a_library_template_keeps_no_pack_stamp() {
    let dir = scratch("template");
    let course = Course::from_json(HELLO).unwrap();
    let mut slide = course.slides().next().unwrap().clone();
    "pack-test|t|0".clone_into(&mut slide.pack);
    let saved = crate::template_library::save_template(
        &dir,
        &slide,
        coursecraft_course::Size { w: 1280, h: 720 },
        &[],
    )
    .unwrap();
    let (back, _) = crate::template_library::load_template(&dir, &saved.id).unwrap();
    assert_eq!(back.pack, "");
}

#[derive(Debug)]
struct Dropped(PathBuf);
impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }
}

#[test]
fn m110_s8_a_dropped_pack_does_not_ask_about_unsaved_work() {
    let dir = scratch("drop");
    let path = dir.join("look.cctheme");
    std::fs::write(&path, bytes("Look")).unwrap();
    let mut app = dirty_app(&dir);
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    input.dropped_files.push(std::sync::Arc::new(Dropped(path)));
    ctx.begin_pass(input);
    app.handle_dropped_files(&ctx);
    ctx.end_pass().textures_delta.clear();
    wait(&mut app, |app| app.editor.has_open_theme_pack());
}

#[test]
fn m110_s8_a_recent_pack_does_not_ask_about_unsaved_work() {
    let dir = scratch("recent");
    let path = dir.join("look.cctheme");
    std::fs::write(&path, bytes("Look")).unwrap();
    let mut app = dirty_app(&dir);
    app.prefs.recent = vec![path.to_string_lossy().into_owned()];
    app.handle_request(EditorRequest::OpenRecent(0), &egui::Context::default());
    wait(&mut app, |app| app.editor.has_open_theme_pack());
}
