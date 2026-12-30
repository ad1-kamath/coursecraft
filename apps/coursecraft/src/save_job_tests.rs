//! M69 S15: the "Saving…" state machine for manual saves.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use coursecraft_ui_egui::EditorRequest;
use egui::{Context, RawInput, Rect, pos2, vec2};

use crate::{EditorApp, PendingAction, initial_course, should_intercept_close};

fn scratch_dir(sub: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/agy-scratch")
        .join(sub);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn styled_ctx() -> Context {
    let ctx = Context::default();
    coursecraft_ui_egui::coursecraft_render::apply_style(
        &ctx,
        coursecraft_ui_egui::coursecraft_render::ThemeMode::Dark,
    );
    ctx
}

fn dirty_app(cfg: Option<PathBuf>) -> EditorApp {
    let mut app = EditorApp::new_desktop(initial_course(true), cfg);
    app.editor.ui.show_welcome = false;
    app.editor.ui.has_loaded_course = true;
    app.editor
        .run("course.set_title", serde_json::json!({ "title": "Saved" }));
    assert!(app.project.is_dirty(&app.editor.session));
    app
}

fn frame(ctx: &Context, app: &mut EditorApp, t: f64) {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 900.0))),
        time: Some(t),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| app.show_app(ui));
    out.drop_without_applying_deltas();
}

fn poll_until_done(app: &mut EditorApp) -> Option<PendingAction> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.is_saving() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        if let Some(action) = app.poll_save() {
            return Some(action);
        }
    }
    assert!(!app.is_saving(), "save did not finish in time");
    None
}

#[test]
fn autosave_never_shows_the_saving_modal() {
    let dir = scratch_dir("s15-autosave");
    let ctx = styled_ctx();
    let mut app = dirty_app(Some(dir.join("cfg")));
    let mut t = 1.0;
    frame(&ctx, &mut app, t);
    t += 65.0;
    frame(&ctx, &mut app, t);
    assert!(
        app.autosave_rx.is_some(),
        "an autosave must start for this test to mean anything"
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.autosave_rx.is_some() && Instant::now() < deadline {
        assert!(!app.is_saving(), "autosave must not use the Saving modal");
        std::thread::sleep(Duration::from_millis(5));
        t += 0.02;
        frame(&ctx, &mut app, t);
    }
    assert!(app.autosave_rx.is_none());
    assert!(!app.is_saving());
    let auto = crate::autosave::autosave_target_path(None, Some(dir.join("cfg").as_path()));
    assert!(auto.is_some_and(|p| p.is_file()), "autosave file written");
}

#[test]
fn manual_save_runs_in_background_then_cleans_up() {
    let dir = scratch_dir("s15-manual");
    let target = dir.join("course.ccraft");
    let ctx = styled_ctx();
    let mut app = dirty_app(Some(dir.join("cfg")));
    app.test_save_as_path = Some(target.clone());
    assert!(app.begin_save_as(None, None));
    assert!(app.is_saving());
    // The window keeps painting, with the dialog, while the worker runs.
    frame(&ctx, &mut app, 1.0);
    assert!(poll_until_done(&mut app).is_none());
    assert!(!app.is_saving());
    assert!(target.is_file());
    assert!(!app.project.is_dirty(&app.editor.session));
    assert_eq!(app.project.path.as_deref(), Some(target.as_path()));
}

#[test]
fn requests_are_ignored_while_saving() {
    let dir = scratch_dir("s15-ignore");
    let ctx = styled_ctx();
    let mut app = dirty_app(Some(dir.join("cfg")));
    app.test_save_as_path = Some(dir.join("a.ccraft"));
    assert!(app.begin_save_as(None, None));
    app.test_save_as_path = Some(dir.join("b.ccraft"));
    app.handle_request(EditorRequest::SaveAs, &ctx);
    app.handle_request(EditorRequest::Save, &ctx);
    app.handle_request(EditorRequest::New, &ctx);
    assert!(app.pending_action.is_none());
    assert!(app.is_saving());
    poll_until_done(&mut app);
    assert!(dir.join("a.ccraft").is_file());
    assert!(!dir.join("b.ccraft").exists());
}

#[test]
fn close_during_save_waits_for_the_save_then_closes() {
    let dir = scratch_dir("s15-close");
    let ctx = styled_ctx();
    let mut app = dirty_app(Some(dir.join("cfg")));
    app.test_save_as_path = Some(dir.join("c.ccraft"));
    assert!(app.begin_save_as(None, None));
    // A close request while saving is intercepted even if the project looks clean.
    assert!(should_intercept_close(true, app.is_saving(), false));
    app.close_after_save();
    assert!(!app.allow_close, "the window must not close mid-save");
    let then = poll_until_done(&mut app);
    assert_eq!(then, Some(PendingAction::CloseRequested));
    assert!(dir.join("c.ccraft").is_file(), "saved before closing");
    app.execute_pending_action(then.unwrap(), &ctx);
    assert!(app.allow_close);
}

#[test]
fn failed_save_returns_to_the_question_and_keeps_changes() {
    let dir = scratch_dir("s15-fail");
    let blocker = dir.join("not-a-dir");
    std::fs::write(&blocker, b"x").unwrap();
    let mut app = dirty_app(Some(dir.join("cfg")));
    app.test_save_as_path = Some(blocker.join("bad.ccraft"));
    assert!(app.begin_save_as(Some(PendingAction::New), None));
    assert!(poll_until_done(&mut app).is_none());
    assert!(app.error_modal.is_some());
    assert_eq!(app.pending_action, Some(PendingAction::New));
    assert!(app.project.path.is_none());
    assert!(app.project.is_dirty(&app.editor.session));
}

fn close_frame(ctx: &Context, app: &mut EditorApp, t: f64) {
    let mut info = egui::ViewportInfo::default();
    info.events.push(egui::ViewportEvent::Close);
    let mut raw = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 900.0))),
        time: Some(t),
        ..Default::default()
    };
    raw.viewports.insert(egui::ViewportId::ROOT, info);
    let out = ctx.run_ui(raw, |ui| app.show_app(ui));
    out.drop_without_applying_deltas();
}

#[test]
fn close_event_in_show_app_during_save_closes_after_the_save() {
    let dir = scratch_dir("s15-close-frame");
    let ctx = styled_ctx();
    let mut app = dirty_app(Some(dir.join("cfg")));
    app.test_save_as_path = Some(dir.join("d.ccraft"));
    assert!(app.begin_save_as(None, None));
    close_frame(&ctx, &mut app, 1.0);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut t = 2.0;
    while !app.allow_close && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        t += 0.02;
        frame(&ctx, &mut app, t);
    }
    assert!(app.allow_close, "closes once the save has finished");
    assert!(dir.join("d.ccraft").is_file());
    assert!(!app.project.is_dirty(&app.editor.session));
}

#[test]
fn edit_during_save_is_asked_about_before_the_close() {
    let dir = scratch_dir("s15-close-edit");
    let ctx = styled_ctx();
    let mut app = dirty_app(Some(dir.join("cfg")));
    app.test_save_as_path = Some(dir.join("e.ccraft"));
    assert!(app.begin_save_as(Some(PendingAction::CloseRequested), None));
    app.editor
        .run("course.set_title", serde_json::json!({ "title": "Later" }));
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut t = 1.0;
    while app.is_saving() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        t += 0.02;
        frame(&ctx, &mut app, t);
    }
    assert!(!app.is_saving());
    assert!(!app.allow_close, "an edit made during the save is not lost");
    assert_eq!(app.pending_action, Some(PendingAction::CloseRequested));
}

#[test]
fn bare_course_json_save_and_open_round_trips_checks_json() {
    use coursecraft_course::{CHECKS_FILE, Course};

    let dir = scratch_dir("bare-json-checks");
    let json_path = dir.join("course.json");
    let course = Course::from_json(
        r#"{"schema_version":1,"id":"c","title":"Course","scenes":[{"id":"sc","title":"S","slides":[{"id":"s1","title":"One","objects":[{"id":"img1","kind":{"type":"image","src":"a.png","alt":""},"frame":{"x":10,"y":10,"w":100,"h":100}}]}]}]}"#,
    )
    .expect("course");
    std::fs::write(&json_path, format!("{}\n", course.to_json().expect("json")))
        .expect("write course.json");

    let mut app = EditorApp::new_desktop(course, Some(dir.join("cfg")));
    app.editor.ui.show_welcome = false;
    app.editor.ui.has_loaded_course = true;
    app.project.path = Some(json_path.clone());
    app.project.folder = None;
    app.project.record_disk_stamp();

    app.editor.run(
        "course.accept_finding",
        serde_json::json!({ "check": "alt-text", "slide": "s1", "object": "img1", "accept": true }),
    );
    assert!(app.begin_save(None));
    let _ = poll_until_done(&mut app);
    assert!(
        dir.join(CHECKS_FILE).is_file(),
        "saving bare course.json must write sibling checks.json"
    );

    let (reopened, _) = crate::files::open_from(&json_path).expect("open_from bare course.json");
    assert_eq!(
        reopened.accepted_checks.len(),
        1,
        "files::open_from on bare course.json must read sibling checks.json"
    );

    // Clearing accepted findings and saving again must remove checks.json.
    app.editor.run(
        "course.accept_finding",
        serde_json::json!({ "check": "alt-text", "slide": "s1", "object": "img1", "accept": false }),
    );
    assert!(app.begin_save(None));
    let _ = poll_until_done(&mut app);
    assert!(
        !dir.join(CHECKS_FILE).exists(),
        "clearing accepted findings must remove sibling checks.json on bare course.json save"
    );
}
