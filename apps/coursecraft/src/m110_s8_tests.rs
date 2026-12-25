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

#[test]
fn m110_s8_web_pick_theme_pack_never_replaces_course() {
    let course = Course::from_json(HELLO).unwrap();
    let mut editor = coursecraft_ui_egui::Editor::new(course);
    let mut unsaved = crate::web_state::WebUnsavedState::new(editor.session.revision);
    editor.run("slide.add", serde_json::json!({ "title": "Unsaved Work" }));
    assert!(unsaved.is_dirty(editor.session.revision));
    let before_rev = editor.session.revision;
    let before_slides: Vec<String> = editor
        .session
        .course
        .slides()
        .map(|s| s.title.clone())
        .collect();

    // Picking a `.ccraft` or `course.json` via "Open theme pack…" must NEVER replace the course.
    let other_course = Course::from_json(HELLO).unwrap();
    let ccraft_bytes = coursecraft_format::save_project::<Vec<u8>>(&other_course, &[]).unwrap();
    assert!(!crate::web_state::is_theme_pack_upload(
        "other.ccraft",
        &ccraft_bytes
    ));
    crate::web_state::open_web_theme_pack_bytes(&mut editor, &ccraft_bytes);
    assert_eq!(editor.session.revision, before_rev);
    assert_eq!(
        editor
            .session
            .course
            .slides()
            .map(|s| s.title.clone())
            .collect::<Vec<_>>(),
        before_slides
    );
    assert!(!editor.has_open_theme_pack());
    assert!(editor.theme_pack_error().is_some());

    crate::web_state::open_web_theme_pack_bytes(&mut editor, HELLO.as_bytes());
    assert_eq!(editor.session.revision, before_rev);
    assert!(!editor.has_open_theme_pack());
    assert!(editor.theme_pack_error().is_some());

    // Dropping a `.ccraft` on a dirty web course must go through the unsaved-changes prompt.
    let dropped = unsaved.request_dropped_or_run(
        crate::web_state::WebPendingAction::OpenDroppedProject,
        "other.ccraft".to_owned(),
        ccraft_bytes,
        editor.session.revision,
    );
    assert!(dropped.is_none());
    assert_eq!(
        unsaved.pending,
        Some(crate::web_state::WebPendingAction::OpenDroppedProject)
    );

    // Picking a real `.cctheme` pack opens the pack dialog and leaves the dirty course untouched.
    let pack_bytes = bytes("Ocean");
    assert!(crate::web_state::is_theme_pack_upload(
        "ocean.cctheme",
        &pack_bytes
    ));
    crate::web_state::open_web_theme_pack_bytes(&mut editor, &pack_bytes);
    assert_eq!(editor.session.revision, before_rev);
    assert!(editor.has_open_theme_pack());
    assert!(editor.theme_pack_error().is_none());
}

#[test]
fn m110_s8_stale_or_out_of_order_pack_open_is_discarded() {
    let dir = scratch("stale_ooo");
    let small_path = dir.join("small.cctheme");
    std::fs::write(&small_path, bytes("Small")).unwrap();

    // Build a heavier pack with incompressible data so it finishes after the small pack.
    let mut big_noise = vec![0u8; 8 * 1024 * 1024];
    let mut x: u64 = 0x1234_5678_9abc_def0;
    for b in &mut big_noise {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
        *b = (x >> 56) as u8;
    }
    let course = Course::from_json(HELLO).unwrap();
    let choice = PackChoice {
        description: coursecraft_course::PackDescription {
            format_version: coursecraft_course::PACK_FORMAT_VERSION,
            id: "pack-huge".to_owned(),
            name: "Huge".to_owned(),
            ..Default::default()
        },
        masters: Default::default(),
        templates: Default::default(),
    };
    let mut built = build_theme_pack(&course, [], &choice).unwrap();
    built.pack.course.masters[0].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "big-img",
            "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
            "kind": { "type": "image", "src": "images/big.png", "alt": "" }
        }))
        .unwrap(),
    );
    built
        .pack
        .media
        .push(("images/big.png".to_owned(), big_noise));
    let huge_path = dir.join("huge.cctheme");
    std::fs::write(
        &huge_path,
        coursecraft_format::write_theme_pack(&built.pack).unwrap(),
    )
    .unwrap();

    // 1. Closing the course while a pack read is in flight discards the read.
    let mut app = EditorApp::new_desktop(Course::from_json(HELLO).unwrap(), Some(dir.clone()));
    app.editor.ui.show_welcome = false;
    app.editor.ui.has_loaded_course = true;
    app.initiate_open(huge_path.clone());
    app.handle_request(EditorRequest::Close, &egui::Context::default());
    assert!(!app.editor.has_loaded_course());
    wait(&mut app, |app| !app.theme_packs.busy());
    assert!(!app.editor.has_open_theme_pack());

    // 2. Switching to another course while a pack read is in flight discards the read.
    let mut app2 = EditorApp::new_desktop(Course::from_json(HELLO).unwrap(), Some(dir.clone()));
    app2.editor.ui.show_welcome = false;
    app2.editor.ui.has_loaded_course = true;
    app2.initiate_open(huge_path.clone());
    app2.editor
        .replace_course(Course::from_json(HELLO).unwrap());
    wait(&mut app2, |app| !app.theme_packs.busy());
    assert!(!app2.editor.has_open_theme_pack());

    // 3. Opening huge then small: only small arrives; huge is dropped and never overwrites it.
    let mut jobs = Jobs::default();
    jobs.open(huge_path, true, Some(0));
    jobs.open(small_path, true, Some(0));
    let mut arrived = Vec::new();
    for _ in 0..2000 {
        if let Some((read, _)) = jobs.opened(Some(0)) {
            arrived.push(read.map(|l| l.pack.description.name.clone()));
        }
        if !jobs.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(arrived, vec![Ok("Small".to_owned())]);
}

#[test]
fn m110_s8_library_refuses_symlinks_unseen_mutations_and_cleans_rename() {
    // 1. Symlink pack files inside theme-packs/ are refused; a symlinked library folder works.
    #[cfg(unix)]
    {
        let dir = scratch("symlinks");
        let lib = theme_packs_dir(&dir);
        std::fs::create_dir_all(&lib).unwrap();
        let outside = dir.join("outside.cctheme");
        std::fs::write(&outside, bytes("Outside")).unwrap();
        std::os::unix::fs::symlink(&outside, lib.join("linked.cctheme")).unwrap();

        let listed = list(&dir, &Default::default());
        assert!(listed.is_empty(), "symlinked pack file must not be listed");
        assert!(
            pack_path(&dir, "linked.cctheme").is_none(),
            "pack_path must refuse symlinked pack file"
        );

        // A library folder that is itself a symlink (e.g., synced config folder) keeps working.
        let real_lib = dir.join("synced-packs");
        std::fs::create_dir_all(&real_lib).unwrap();
        std::fs::write(real_lib.join("real.cctheme"), bytes("Real")).unwrap();
        let cfg_with_link = dir.join("cfg-link");
        std::fs::create_dir_all(&cfg_with_link).unwrap();
        std::os::unix::fs::symlink(&real_lib, theme_packs_dir(&cfg_with_link)).unwrap();

        let mut linked_jobs = Jobs::default();
        let found = scanned(&mut linked_jobs, &cfg_with_link);
        assert_eq!(found, ["real.cctheme"]);
        assert!(pack_path(&cfg_with_link, "real.cctheme").is_some());
        linked_jobs
            .library(&cfg_with_link)
            .rename("real.cctheme", "Synced")
            .unwrap();
        let saved_key = linked_jobs
            .library(&cfg_with_link)
            .save("Added.cctheme", &bytes("Added"), None)
            .unwrap();
        assert_eq!(saved_key, "added.cctheme");
    }

    // 2. Unseen keys (never scanned) cannot be deleted, renamed, or replaced.
    let dir2 = scratch("unseen");
    let lib2 = theme_packs_dir(&dir2);
    std::fs::create_dir_all(&lib2).unwrap();
    let target = lib2.join("fresh.cctheme");
    std::fs::write(&target, bytes("Fresh")).unwrap();
    let fresh_jobs = Jobs::default();
    assert!(fresh_jobs.library(&dir2).delete("fresh.cctheme").is_err());
    assert!(
        fresh_jobs
            .library(&dir2)
            .rename("fresh.cctheme", "Renamed")
            .is_err()
    );
    assert!(
        fresh_jobs
            .library(&dir2)
            .save("fresh.cctheme", &bytes("Other"), Some("fresh.cctheme"))
            .is_err()
    );
    assert!(target.exists(), "unseen file must stay untouched");

    // 3. Rename cleans bidi/control characters, and free_name strips uppercase `.CCTHEME`.
    let dir3 = scratch("rename_clean");
    let mut jobs = Jobs::default();
    jobs.library(&dir3)
        .save("a.cctheme", &bytes("Alpha"), None)
        .unwrap();
    scanned(&mut jobs, &dir3);
    jobs.library(&dir3)
        .rename("a.cctheme", "Clean\u{202E}Name\tHere")
        .unwrap();
    let path = pack_path(&dir3, "a.cctheme").unwrap();
    let renamed = coursecraft_format::read_theme_pack(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(renamed.description.name, "CleanNameHere");

    let upper_key = jobs
        .library(&dir3)
        .save("Look.CCTHEME", &bytes("Look"), None)
        .unwrap();
    assert_eq!(upper_key, "look.cctheme");
}

#[test]
fn m110_s8_background_pack_writes_report_errors_and_finish_atomically_on_exit() {
    let dir = scratch("bg_writes");
    let mut app = dirty_app(&dir);

    // Background export to a non-existent parent directory delivers the error to the author.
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

    app.test_save_as_path = Some(dir.join("no-such-folder/out.cctheme"));
    app.handle_request(
        EditorRequest::ExportThemePack {
            key: "look.cctheme".to_owned(),
        },
        &egui::Context::default(),
    );
    wait(&mut app, |app| !app.theme_packs.busy());
    assert!(
        app.editor.theme_pack_error().is_some(),
        "background export error must reach the author"
    );

    // Background save finishes atomically on wait_for_writes() with no partial/temp file.
    let dest = dir.join("exported.cctheme");
    app.theme_packs.save_to_file(dest.clone(), bytes("Atomic"));
    app.theme_packs.wait_for_writes();
    assert!(dest.is_file());
    assert!(
        coursecraft_format::read_theme_pack(&std::fs::read(&dest).unwrap()).is_ok(),
        "written pack must be complete and readable"
    );
    let temps: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
        .collect();
    assert!(temps.is_empty(), "no temp files left behind: {temps:?}");
}
