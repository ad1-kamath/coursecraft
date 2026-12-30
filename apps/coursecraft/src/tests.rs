//! Tests for desktop editor app: prefs, autosave, project files, and dirty state.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::autosave::{
    AutosaveTarget, Autosaver, autosave_path_for_project, delete_autosave, is_autosave_newer,
    write_autosave,
};
use crate::export::{ExportMp4Outcome, ExportUpdate};
use crate::files::{
    Project, WebFolderOutcome, import_web_file, import_web_folder, import_web_folder_or_choose,
    import_web_pdf, open_from, save_to,
};
use crate::prefs::{AiPrefs, ElevenLabsPrefs, Prefs, SpeechSourcePref, load_prefs, save_prefs};
use crate::publish::{PublishJob, package_files, run_publish_job};
use crate::{EditorApp, initial_course};
use coursecraft_course::Course;
use coursecraft_engine::Session;
use coursecraft_publish::{PACKAGE_MARKER, PackageFile, PackageStandard};
use coursecraft_scorm::Standard;
use coursecraft_ui_egui::{EditorRequest, PendingImagePick, SpeechSource};
use coursecraft_xapi::Flavor;
use std::path::{Path, PathBuf};

const HELLO_JSON: &str = include_str!("../../../examples/hello-course/course.json");

fn scratch_dir(sub: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/agy-scratch")
        .join(sub);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[test]
fn prefs_round_trip_and_dedupe_cap() {
    let dir = scratch_dir("test-prefs-round-trip");
    let mut prefs = Prefs::default();

    // Add 10 different paths
    for i in 0..10 {
        let p = PathBuf::from(format!("/path/to/project_{i}.ccraft"));
        prefs.add_recent(&p);
    }

    // Should be capped at 8
    assert_eq!(prefs.recent.len(), 8);
    // Most recent is project_9
    assert_eq!(prefs.recent[0], "/path/to/project_9.ccraft");

    // Re-adding project_4 deduplicates and brings it to front
    prefs.add_recent(Path::new("/path/to/project_4.ccraft"));
    assert_eq!(prefs.recent.len(), 8);
    assert_eq!(prefs.recent[0], "/path/to/project_4.ccraft");

    // Ensure all items are unique
    let mut deduped = prefs.recent.clone();
    deduped.sort();
    deduped.dedup();
    assert_eq!(deduped.len(), prefs.recent.len());

    // Save and load
    save_prefs(&dir, &prefs).expect("save prefs");
    let loaded = load_prefs(&dir);
    assert_eq!(loaded, prefs);
    assert!(loaded.automation_enabled);
}

#[test]
fn automation_starts_when_enabled_and_stops_on_drop() {
    let dir = scratch_dir("test-automation-startup");
    let app = EditorApp::new_desktop(initial_course(true), Some(dir.clone()));

    assert!(app.control_server.is_some());
    assert!(app.editor.automation_port.is_some());
    assert!(dir.join("control.json").exists());

    drop(app);
    assert!(!dir.join("control.json").exists());
}

#[test]
fn corrupt_prefs_gives_defaults() {
    let dir = scratch_dir("test-prefs-corrupt");
    let prefs_file = dir.join("prefs.json");
    std::fs::write(&prefs_file, b"{ \"recent\": [ invalid json").expect("write corrupt prefs");

    let loaded = load_prefs(&dir);
    assert_eq!(loaded, Prefs::default());
}

fn ai_prefs() -> AiPrefs {
    AiPrefs {
        source: coursecraft_ai::AiSource::Endpoint,
        base_url: "https://api.example.com/v1".to_string(),
        model: "test-model".to_string(),
        api_key: "sk-very-secret-key-value".to_string(),
        speech_to_text_model: "whisper-1".to_string(),
        text_to_speech_model: "tts-1".to_string(),
        voice: "alloy".to_string(),
    }
}

fn elevenlabs_prefs() -> ElevenLabsPrefs {
    ElevenLabsPrefs {
        api_key: "el-very-secret-key-value".to_string(),
        voice_id: "voice123".to_string(),
        voice_name: "Rachel".to_string(),
        model_id: "eleven_multilingual_v2".to_string(),
    }
}

#[test]
fn elevenlabs_prefs_round_trip_and_old_files_load_without_it() {
    let dir = scratch_dir("test-elevenlabs-prefs-round-trip");
    let old = dir.join("prefs.json");
    std::fs::write(
        &old,
        br#"{"recent":[],"automation_enabled":true,"theme":"dark","coach_marks_done":false}"#,
    )
    .expect("write old prefs");
    let loaded = load_prefs(&dir);
    assert!(loaded.elevenlabs.is_none());
    assert_eq!(loaded.speech_source, SpeechSourcePref::AiProvider);

    let mut prefs = loaded;
    prefs.elevenlabs = Some(elevenlabs_prefs());
    prefs.speech_source = SpeechSourcePref::ElevenLabs;
    save_prefs(&dir, &prefs).expect("save prefs");
    let loaded = load_prefs(&dir);
    assert_eq!(loaded, prefs);
    assert_eq!(loaded.elevenlabs, Some(elevenlabs_prefs()));
    assert_eq!(loaded.speech_source, SpeechSourcePref::ElevenLabs);

    // Removing it omits the field entirely, so an older reader is unaffected.
    prefs.elevenlabs = None;
    save_prefs(&dir, &prefs).expect("save without elevenlabs");
    let text = std::fs::read_to_string(dir.join("prefs.json")).expect("read prefs");
    assert!(!text.contains("\"elevenlabs\""), "{text}");
    assert!(
        text.contains("\"speech_source\": \"eleven-labs\""),
        "{text}"
    );
}

#[test]
fn tutorials_done_round_trips_and_old_prefs_load_without_it() {
    let dir = scratch_dir("test-tutorials-done-prefs");
    let old = dir.join("prefs.json");
    std::fs::write(
        &old,
        br#"{"recent":[],"automation_enabled":true,"theme":"dark","coach_marks_done":false}"#,
    )
    .expect("write old prefs");
    let loaded = load_prefs(&dir);
    assert!(loaded.tutorials_done.is_empty());

    let mut prefs = loaded;
    prefs.tutorials_done = vec!["first-slide".to_owned()];
    save_prefs(&dir, &prefs).expect("save prefs");
    let reloaded = load_prefs(&dir);
    assert_eq!(reloaded.tutorials_done, vec!["first-slide".to_owned()]);

    // Empty list is omitted from JSON so older versions stay unaffected.
    prefs.tutorials_done.clear();
    save_prefs(&dir, &prefs).expect("save without tutorials_done");
    let text = std::fs::read_to_string(dir.join("prefs.json")).expect("read prefs");
    assert!(!text.contains("\"tutorials_done\""), "{text}");
}

#[test]
fn start_tutorial_asks_about_unsaved_changes_and_blocks_while_modal_open() {
    let ctx = egui::Context::default();
    let mut app = test_app(None);
    let slide = app.editor.selection.slide.clone();
    let original_title = app.editor.session.course.title.clone();

    // Make an unsaved edit to the user's course.
    app.editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide,
                "kind": { "type": "text", "text": "Unsaved work" },
                "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 50.0 }
            }),
        )
        .expect("add unsaved text");
    assert!(app.has_unsaved_work());

    // Requesting a tutorial asks about unsaved changes first and never touches the user's course.
    app.handle_request(EditorRequest::StartTutorial("first-slide".to_owned()), &ctx);
    assert_eq!(
        app.pending_action,
        Some(crate::PendingAction::StartTutorial(
            "first-slide".to_owned()
        ))
    );
    assert_eq!(app.editor.session.course.title, original_title);
    assert!(app.editor.ui.tutorials.active.is_none());

    // While another modal (e.g. pending New) is already open, StartTutorial must be ignored
    // rather than overwriting the pending action.
    app.pending_action = Some(crate::PendingAction::New);
    app.handle_request(EditorRequest::StartTutorial("first-slide".to_owned()), &ctx);
    assert_eq!(
        app.pending_action,
        Some(crate::PendingAction::New),
        "StartTutorial must be blocked while another modal is open"
    );

    // Accepting the prompt opens a clean practice course.
    app.pending_action = None;
    app.execute_pending_action(
        crate::PendingAction::StartTutorial("first-slide".to_owned()),
        &ctx,
    );
    assert!(app.editor.ui.tutorials.active.is_some());
    assert!(app.editor.session.course.title.contains("Your first slide"));
    assert!(!app.has_unsaved_work());
}

#[test]
fn saving_one_provider_never_removes_the_other() {
    let dir = scratch_dir("test-prefs-provider-independence");
    let ctx = egui::Context::default();
    let mut app = test_app(Some(dir.clone()));
    app.prefs.ai = Some(ai_prefs());
    app.prefs.elevenlabs = Some(elevenlabs_prefs());

    app.handle_request(EditorRequest::SaveAiConfig(None), &ctx);
    assert!(app.prefs.ai.is_none());
    assert_eq!(app.prefs.elevenlabs, Some(elevenlabs_prefs()));
    assert_eq!(
        load_prefs(&dir).elevenlabs,
        Some(elevenlabs_prefs()),
        "the removal was written without touching ElevenLabs"
    );

    app.prefs.ai = Some(ai_prefs());
    app.editor.set_speech_source(SpeechSource::ElevenLabs);
    app.handle_request(EditorRequest::SaveElevenLabs(None), &ctx);
    assert!(app.prefs.elevenlabs.is_none());
    assert_eq!(app.prefs.ai, Some(ai_prefs()), "the AI provider is kept");
    assert_eq!(app.prefs.speech_source, SpeechSourcePref::ElevenLabs);
    let loaded = load_prefs(&dir);
    assert_eq!(loaded.ai, Some(ai_prefs()));
    assert!(loaded.elevenlabs.is_none());
    assert_eq!(loaded.speech_source, SpeechSourcePref::ElevenLabs);
}

#[test]
fn saving_an_agent_source_keeps_the_endpoint_and_is_persisted() {
    let dir = scratch_dir("test-prefs-ai-source");
    let ctx = egui::Context::default();
    let mut app = test_app(Some(dir.clone()));
    app.prefs.ai = Some(ai_prefs());

    app.handle_request(
        EditorRequest::SaveAiSource(coursecraft_ai::AiSource::Codex),
        &ctx,
    );
    assert_eq!(
        app.prefs.ai.as_ref().map(|ai| ai.source),
        Some(coursecraft_ai::AiSource::Codex)
    );
    assert_eq!(
        app.prefs.ai.as_ref().map(|ai| ai.base_url.as_str()),
        Some("https://api.example.com/v1"),
        "the endpoint values are kept"
    );
    assert_eq!(
        load_prefs(&dir).ai.as_ref().map(|ai| ai.source),
        Some(coursecraft_ai::AiSource::Codex)
    );

    // With no stored AI settings, an agent choice creates the prefs object.
    app.prefs.ai = None;
    app.handle_request(
        EditorRequest::SaveAiSource(coursecraft_ai::AiSource::ClaudeCode),
        &ctx,
    );
    assert_eq!(
        app.prefs.ai.as_ref().map(|ai| ai.source),
        Some(coursecraft_ai::AiSource::ClaudeCode)
    );
}

#[test]
fn elevenlabs_key_is_hidden_and_never_enters_the_course() {
    const KEY: &str = "el-very-secret-key-value";
    let mut app = test_app(None);
    app.prefs.elevenlabs = Some(elevenlabs_prefs());
    app.editor
        .set_elevenlabs_config(Some(elevenlabs_prefs().to_config()));

    let course_json = app.editor.session.course.to_json().expect("course json");
    assert!(!course_json.contains(KEY), "{course_json}");

    let printed = format!("{:?}", app.prefs);
    assert!(!printed.contains(KEY), "{printed}");
    assert!(printed.contains("***"), "{printed}");

    let printed = format!("{:?}", app.editor.ui.elevenlabs);
    assert!(!printed.contains(KEY), "{printed}");
    assert!(printed.contains("***"), "{printed}");

    let config = elevenlabs_prefs().to_config();
    let printed = format!("{config:?}");
    assert!(!printed.contains(KEY), "{printed}");
    assert!(printed.contains("***"), "{printed}");
}

#[test]
fn ai_prefs_round_trip_and_old_files_load_without_it() {
    let dir = scratch_dir("test-ai-prefs-round-trip");
    let old = dir.join("prefs.json");
    std::fs::write(
        &old,
        br#"{"recent":[],"automation_enabled":true,"theme":"dark","coach_marks_done":false}"#,
    )
    .expect("write old prefs");
    let loaded = load_prefs(&dir);
    assert!(loaded.ai.is_none());
    assert_eq!(loaded, Prefs::default());

    let mut prefs = loaded;
    prefs.ai = Some(ai_prefs());
    save_prefs(&dir, &prefs).expect("save prefs");
    let loaded = load_prefs(&dir);
    assert_eq!(loaded, prefs);
    assert_eq!(loaded.ai, Some(ai_prefs()));

    // A source without an endpoint still round trips, so a plan-only author
    // keeps the choice.
    let mut agent = ai_prefs();
    agent.source = coursecraft_ai::AiSource::ClaudeCode;
    agent.base_url.clear();
    agent.model.clear();
    agent.api_key.clear();
    prefs.ai = Some(agent.clone());
    save_prefs(&dir, &prefs).expect("save agent prefs");
    let loaded = load_prefs(&dir);
    assert_eq!(loaded.ai, Some(agent));
    let text = std::fs::read_to_string(dir.join("prefs.json")).expect("read prefs");
    assert!(text.contains("\"source\": \"claude-code\""), "{text}");

    // An old prefs file without the field loads as the endpoint.
    let old_ai = dir.join("prefs.json");
    std::fs::write(
        &old_ai,
        br#"{"ai":{"base_url":"https://api.example.com/v1","model":"m","api_key":""}}"#,
    )
    .expect("write old ai prefs");
    let loaded = load_prefs(&dir);
    assert_eq!(
        loaded.ai.as_ref().map(|ai| ai.source),
        Some(coursecraft_ai::AiSource::Endpoint)
    );

    // Removing it omits the field entirely, so an older reader is unaffected.
    prefs.ai = None;
    save_prefs(&dir, &prefs).expect("save without ai");
    let text = std::fs::read_to_string(dir.join("prefs.json")).expect("read prefs");
    assert!(!text.contains("\"ai\""), "{text}");
}

#[test]
fn ai_key_is_hidden_from_debug_output() {
    const KEY: &str = "sk-very-secret-key-value";
    let prefs = Prefs {
        ai: Some(ai_prefs()),
        ..Prefs::default()
    };
    let printed = format!("{prefs:?}");
    assert!(!printed.contains(KEY), "{printed}");
    assert!(printed.contains("***"), "{printed}");

    let config = ai_prefs().to_config();
    let printed = format!("{config:?}");
    assert!(!printed.contains(KEY), "{printed}");
    assert!(printed.contains("***"), "{printed}");

    let mut bad = config.clone();
    bad.base_url = "http://api.example.com/v1".to_string();
    let error = coursecraft_ai::check_config(&bad)
        .expect_err("remote plain http must fail")
        .to_string();
    assert!(!error.contains(KEY), "{error}");
    let error = coursecraft_ai::build_chat_call(
        &bad,
        &coursecraft_ai::ChatRequest {
            messages: Vec::new(),
            max_tokens: None,
            temperature: None,
        },
    )
    .expect_err("build must fail")
    .to_string();
    assert!(!error.contains(KEY), "{error}");
}

#[cfg(unix)]
#[test]
fn prefs_with_a_key_are_owner_only_on_unix() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch_dir("test-ai-prefs-mode");
    let prefs = Prefs {
        ai: Some(ai_prefs()),
        ..Prefs::default()
    };
    save_prefs(&dir, &prefs).expect("save prefs");
    let mode = std::fs::metadata(dir.join("prefs.json"))
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn the_ai_key_never_enters_a_course_project_package_or_xliff() {
    const KEY: &str = "sk-very-secret-key-value";
    let dir = scratch_dir("test-ai-key-leak");
    let course = Course::from_json(HELLO_JSON).expect("valid course");

    let mut app = test_app(None);
    app.prefs.ai = Some(ai_prefs());

    // The course model has no AI fields.
    let course_json = app.editor.session.course.to_json().expect("course json");
    assert!(!course_json.contains(KEY));

    // A saved .ccraft.
    let path = dir.join("course.ccraft");
    app.project.path = Some(path.clone());
    assert!(app.perform_save(), "save project");
    let bytes = std::fs::read(&path).expect("read .ccraft");
    assert!(!String::from_utf8_lossy(&bytes).contains(KEY));

    // An exported XLIFF.
    let xliff = app
        .editor
        .run(
            "course.export_xliff",
            serde_json::json!({ "target_language": "fr" }),
        )
        .and_then(|value| value.as_str().map(str::to_string))
        .expect("xliff");
    assert!(!xliff.contains(KEY));

    // A published package.
    let job = PublishJob {
        course,
        media: Vec::new(),
        standard: PackageStandard::Scorm(Standard::Scorm12),
        player: fake_player(),
        out: dir.join("course.zip"),
    };
    let files = package_files(&job).expect("package files");
    for file in &files {
        assert!(
            !String::from_utf8_lossy(&file.bytes).contains(KEY),
            "{} carries the key",
            file.path
        );
    }
}

#[test]
fn autosave_path_for_named_and_untitled() {
    let config_dir = Path::new("/app/config/coursecraft");

    // Named project
    let named = Path::new("/projects/courses/biology_101.ccraft");
    let auto_named = autosave_path_for_project(Some(named), config_dir);
    assert_eq!(
        auto_named,
        PathBuf::from("/projects/courses/biology_101.autosave.ccraft")
    );

    // Untitled project
    let auto_untitled = autosave_path_for_project(None, config_dir);
    let (pid, start) = *crate::autosave::session_id();
    assert_eq!(
        auto_untitled,
        PathBuf::from(format!(
            "/app/config/coursecraft/untitled-{pid}-{start}.autosave.ccraft"
        ))
    );
}

/// A process id no system hands out, for a window that has ended.
const DEAD_PID: u32 = 2_000_000_000;

#[test]
fn each_untitled_session_gets_its_own_autosave_file() {
    use crate::autosave::untitled_autosave_path_for;
    let cfg = Path::new("/cfg");
    let a = untitled_autosave_path_for(cfg, 100, 5);
    let b = untitled_autosave_path_for(cfg, 101, 5);
    let c = untitled_autosave_path_for(cfg, 100, 6);
    assert_eq!(a, PathBuf::from("/cfg/untitled-100-5.autosave.ccraft"));
    assert!(a != b && a != c && b != c);
}

#[test]
fn the_restore_filter_offers_only_autosaves_of_ended_sessions() {
    use crate::autosave::{
        orphaned_untitled_autosaves, untitled_autosave_path_for, write_owner_marker,
    };
    let dir = scratch_dir("test-orphan-filter");
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    let live = untitled_autosave_path_for(&dir, 111, 1);
    let ended = untitled_autosave_path_for(&dir, 222, 1);
    write_autosave(&course, &[], &live).unwrap();
    write_autosave(&course, &[], &ended).unwrap();
    // An unrelated file is never offered.
    std::fs::write(dir.join("prefs.json"), b"{}").unwrap();
    let alive = |pid: u32| pid == 111;
    let offered = orphaned_untitled_autosaves(&dir, &alive);
    assert_eq!(offered, vec![ended.clone()]);
    // The owner marker wins over the pid in the name.
    std::fs::write(dir.join("untitled-222-1.autosave.ccraft.owner"), b"111").unwrap();
    assert!(orphaned_untitled_autosaves(&dir, &alive).is_empty());
    let _ = write_owner_marker;
}

#[test]
fn an_unreadable_liveness_check_never_offers_the_autosave() {
    use crate::autosave::{orphaned_untitled_autosaves, untitled_autosave_path_for};
    let dir = scratch_dir("test-orphan-unknown-alive");
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    write_autosave(&course, &[], &untitled_autosave_path_for(&dir, 333, 1)).unwrap();
    // The check reports "alive" when it cannot tell.
    assert!(orphaned_untitled_autosaves(&dir, &|_| true).is_empty());
}

#[test]
fn the_shared_autosave_of_older_builds_is_offered_once() {
    use crate::autosave::orphaned_untitled_autosaves;
    let dir = scratch_dir("test-legacy-untitled");
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    let legacy = dir.join("untitled.autosave.ccraft");
    write_autosave(&course, &[], &legacy).unwrap();
    let offered = orphaned_untitled_autosaves(&dir, &crate::autosave::process_is_alive);
    assert_eq!(offered.len(), 1);
    assert!(!legacy.exists(), "the legacy file was migrated");
    // The migrated file keeps being offered until it is restored or discarded.
    assert_eq!(
        orphaned_untitled_autosaves(&dir, &crate::autosave::process_is_alive),
        offered
    );
}

#[test]
fn a_second_window_does_not_offer_the_first_windows_live_autosave() {
    let dir = scratch_dir("test-second-window");
    let cfg = dir.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    // The autosave of this very process counts as a live window.
    let own = autosave_path_for_project(None, &cfg);
    write_autosave(&course, &[], &own).unwrap();
    let mut app = test_app(Some(cfg));
    app.startup(None, false);
    assert!(app.restore_prompt.is_none());
    assert!(own.is_file(), "the live autosave is untouched");
}

#[test]
fn dirty_flag_after_edit_and_simulated_save() {
    let mut session = Session::blank("Blank Course");
    let mut project = Project::new(session.revision);

    // Fresh project is not dirty
    assert!(!project.is_dirty(&session));
    assert_eq!(project.file_name_display(), "Untitled");

    // An edit makes it dirty
    session
        .execute("slide.add", &serde_json::json!({ "scene": "scene1" }))
        .expect("add slide");
    assert!(project.is_dirty(&session));

    // Simulated save updates saved_revision
    project.saved_revision = session.revision;
    assert!(!project.is_dirty(&session));

    // Setting a path updates file_name_display
    project.path = Some(PathBuf::from("/courses/my_module.ccraft"));
    assert_eq!(project.file_name_display(), "my_module.ccraft");
}

#[test]
fn save_open_round_trip() {
    let dir = scratch_dir("test-save-open");
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    let media = vec![
        ("media/sample.png".to_string(), vec![0x89, 0x50, 0x4E, 0x47]),
        ("media/doc.pdf".to_string(), vec![0x25, 0x50, 0x44, 0x46]),
    ];

    let ccraft_path = dir.join("course.ccraft");
    save_to(&ccraft_path, &course, &media).expect("save_to");
    assert!(ccraft_path.exists());

    let (loaded_course, loaded_media) = open_from(&ccraft_path).expect("open_from");
    assert_eq!(loaded_course, course);
    assert_eq!(loaded_media, media);

    // Also test bare .json loading
    let json_path = dir.join("bare.json");
    let course_json = serde_json::to_string_pretty(&course).expect("json");
    std::fs::write(&json_path, course_json).expect("write json");

    let (json_course, json_media) = open_from(&json_path).expect("open_from json");
    assert_eq!(json_course, course);
    assert!(json_media.is_empty());
}

#[test]
fn autosave_timer_and_newer_check() {
    let dir = scratch_dir("test-autosave-timer");
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    let media = Vec::new();

    let project_path = dir.join("my_course.ccraft");
    save_to(&project_path, &course, &media).expect("save project");

    let mut autosaver = Autosaver::new();

    // At t = 10s: too early (< 60s), returns false
    let auto1 = autosaver.maybe_autosave(
        10.0,
        true,
        2,
        AutosaveTarget {
            project_path: Some(&project_path),
            config_dir: Some(&dir),
            course: &course,
        },
        || media.clone(),
    );
    assert!(!auto1);

    // At t = 65s: dirty with new revision -> writes autosave
    let auto2 = autosaver.maybe_autosave(
        65.0,
        true,
        2,
        AutosaveTarget {
            project_path: Some(&project_path),
            config_dir: Some(&dir),
            course: &course,
        },
        || media.clone(),
    );
    assert!(auto2);

    let auto_path = autosave_path_for_project(Some(&project_path), &dir);
    assert!(auto_path.exists());

    // Direct write_autosave verification
    write_autosave(&course, &media, &auto_path).expect("direct write_autosave");
    assert!(auto_path.exists());

    // Small delay to ensure timestamp difference if needed
    let is_newer = is_autosave_newer(&project_path, &auto_path);
    // autosave was written after project_path
    assert!(is_newer || !is_autosave_newer(&auto_path, &project_path));

    // Delete autosave
    delete_autosave(&auto_path);
    assert!(!auto_path.exists());
    assert!(!is_autosave_newer(&project_path, &auto_path));
}

#[test]
fn save_image_writes_the_png_to_the_chosen_path() {
    let dir = scratch_dir("test-save-image");
    let target = dir.join("certificate.png");
    let png = b"\x89PNG\r\n\x1a\nrendered".to_vec();
    let mut app = test_app(None);
    app.save_image_to(&target, &png);
    assert_eq!(std::fs::read(&target).unwrap(), png);
}

#[test]
fn write_atomic_replaces_and_leaves_no_temp() {
    let dir = scratch_dir("test-atomic");
    let target = dir.join("a.ccraft");
    std::fs::write(&target, b"old").unwrap();
    crate::files::write_atomic(&target, b"new content").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"new content");
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(leftovers, vec!["a.ccraft".to_string()]);

    // Failure (target is a directory) cleans up the temp file.
    let bad = dir.join("sub");
    std::fs::create_dir_all(bad.join("x")).unwrap();
    assert!(crate::files::write_atomic(&bad, b"data").is_err());
    assert!(
        !std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains(".tmp-"))
    );
}

#[test]
fn untitled_autosave_skipped_without_config_dir() {
    use crate::autosave::autosave_target_path;
    assert_eq!(autosave_target_path(None, None), None);
    assert_eq!(
        autosave_target_path(None, Some(Path::new("/cfg"))),
        Some(crate::autosave::untitled_autosave_path(Path::new("/cfg")))
    );
    assert_eq!(
        autosave_target_path(Some(Path::new("/p/a.ccraft")), None),
        Some(PathBuf::from("/p/a.autosave.ccraft"))
    );

    let course = Course::from_json(HELLO_JSON).expect("valid course");
    let mut autosaver = Autosaver::new();
    let wrote = autosaver.maybe_autosave(
        100.0,
        true,
        2,
        AutosaveTarget {
            project_path: None,
            config_dir: None,
            course: &course,
        },
        Vec::new,
    );
    assert!(!wrote);
}

#[test]
fn autosave_requests_media_only_when_a_write_is_due() {
    use std::cell::Cell;
    let dir = scratch_dir("test-autosave-lazy-media");
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    let project_path = dir.join("lazy.ccraft");
    let calls = Cell::new(0u32);
    let media = || {
        calls.set(calls.get() + 1);
        Vec::new()
    };
    let target = || AutosaveTarget {
        project_path: Some(&project_path),
        config_dir: Some(&dir),
        course: &course,
    };
    let mut autosaver = Autosaver::new();
    // Too early, then clean, must not touch media.
    assert!(!autosaver.maybe_autosave(10.0, true, 2, target(), media));
    assert!(!autosaver.maybe_autosave(65.0, false, 2, target(), media));
    assert_eq!(calls.get(), 0);
    // Due and dirty: media requested exactly once.
    assert!(autosaver.maybe_autosave(130.0, true, 3, target(), media));
    assert_eq!(calls.get(), 1);
    // Same revision again: no write, no media request.
    assert!(!autosaver.maybe_autosave(200.0, true, 3, target(), media));
    assert_eq!(calls.get(), 1);
}

#[test]
fn next_autosave_wait_is_clamped() {
    use crate::autosave::secs_until_next_autosave;
    assert!((secs_until_next_autosave(10.0, 0.0) - 50.0).abs() < 1e-9);
    assert_eq!(secs_until_next_autosave(500.0, 0.0), 0.0);
}

#[test]
fn close_interception_and_title_dedupe() {
    use crate::{should_intercept_close, title_changed, window_title};
    assert!(should_intercept_close(true, true, false));
    assert!(!should_intercept_close(true, true, true));
    assert!(!should_intercept_close(true, false, false));
    assert!(!should_intercept_close(false, true, false));

    let mut last = None;
    let t = window_title("a.ccraft", true);
    assert_eq!(t, "a.ccraft* - CourseCraft");
    assert_eq!(window_title("a.ccraft", false), "a.ccraft - CourseCraft");
    assert!(title_changed(&mut last, &t));
    assert!(!title_changed(&mut last, &t));
    assert!(title_changed(&mut last, &window_title("a.ccraft", false)));
}

#[test]
fn m52_b03_flush_marks_clean_project_dirty_for_close_intercept() {
    use crate::should_intercept_close;

    let mut app = test_app(None);
    assert!(!app.project.is_dirty(&app.editor.session));

    // Simulate syncing PropertiesState on slide 1 at the clean revision, then
    // buffering an edit in slide_notes without losing focus.
    let slide_id = app.editor.selection.slide.clone();
    app.editor.ui.properties.sync(
        &app.editor.session.course,
        &app.editor.selection,
        app.editor.session.revision,
        None,
    );
    app.editor.ui.properties.slide_notes = "Uncommitted notes before close".to_owned();
    assert!(!app.project.is_dirty(&app.editor.session));

    app.editor.flush_pending_edits();

    assert!(app.project.is_dirty(&app.editor.session));
    assert!(should_intercept_close(
        true,
        app.project.is_dirty(&app.editor.session),
        false
    ));
    let slide = app.editor.session.course.slide(&slide_id).expect("slide");
    assert_eq!(slide.notes, "Uncommitted notes before close");
}

fn test_app(config: Option<PathBuf>) -> crate::EditorApp {
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    crate::EditorApp::new_desktop(course, config)
}

#[test]
fn cli_open_keeps_media_and_path() {
    let dir = scratch_dir("test-cli-open-ok");
    let cfg = dir.join("cfg");
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    let media = vec![("media/a.png".to_string(), vec![1, 2, 3])];
    let path = dir.join("c.ccraft");
    save_to(&path, &course, &media).unwrap();

    let mut app = test_app(Some(cfg));
    app.startup(Some(path.clone()), false);
    assert_eq!(app.project.path.as_deref(), Some(path.as_path()));
    let loaded: Vec<(String, Vec<u8>)> = app
        .editor
        .media()
        .iter()
        .map(|(k, v)| (k.clone(), v.to_vec()))
        .collect();
    assert_eq!(loaded, media);
    assert!(!app.project.is_dirty(&app.editor.session));
    assert!(app.error_modal.is_none());
    assert_eq!(
        app.prefs.recent.first(),
        Some(&path.to_string_lossy().into_owned())
    );
}

#[test]
fn cli_open_failure_starts_untitled_with_error() {
    let dir = scratch_dir("test-cli-open-bad");
    let bad = dir.join("broken.ccraft");
    std::fs::write(&bad, b"not a zip").unwrap();

    let mut app = test_app(None);
    app.startup(Some(bad.clone()), false);
    assert!(app.project.path.is_none());
    assert!(app.error_modal.is_some());
    assert_eq!(std::fs::read(&bad).unwrap(), b"not a zip");
}

#[test]
fn untitled_recovery_prompt_and_restore() {
    let dir = scratch_dir("test-untitled-recovery");
    let cfg = dir.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();

    // Nothing to recover.
    let mut app = test_app(Some(cfg.clone()));
    app.startup(None, false);
    assert!(app.restore_prompt.is_none());

    // Leftover autosave triggers a prompt with no file path.
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    let (pid, start) = (DEAD_PID, 1);
    let auto = crate::autosave::untitled_autosave_path_for(&cfg, pid, start);
    write_autosave(&course, &[], &auto).unwrap();
    let mut app = test_app(Some(cfg.clone()));
    app.startup(None, false);
    let prompt = app.restore_prompt.clone().expect("prompt");
    assert!(prompt.file_path.is_none());
    assert_eq!(prompt.autosave_path, auto);

    // Restore opens it untitled and dirty.
    app.finish_open(&prompt.autosave_path, prompt.file_path.clone(), true);
    assert!(app.project.path.is_none());
    assert!(app.project.is_dirty(&app.editor.session));

    // Restore through the prompt moves the ended session's file to this session.
    app.restore_autosave(&prompt);
    assert!(!auto.exists(), "the ended session's file is gone");
    assert!(autosave_path_for_project(None, &cfg).is_file());

    // No config dir: never prompts.
    let mut app = test_app(None);
    app.startup(None, false);
    assert!(app.restore_prompt.is_none());
}

#[test]
fn saved_then_reopened_project_preserves_and_shows_image() {
    let dir = scratch_dir("test-save-reopen-image");
    let cfg = dir.join("cfg");
    let path = dir.join("image_course.ccraft");

    let pixels = [255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 0, 255];
    let png_bytes = coursecraft_ui_egui::coursecraft_media::encode_png_rgba(2, 2, &pixels).unwrap();

    let mut app = test_app(Some(cfg));
    let src = app.editor.import_image("photo.png", &png_bytes).unwrap();

    let first_slide = app
        .editor
        .session
        .course
        .slides()
        .next()
        .unwrap()
        .id
        .clone();
    app.editor.selection.slide = first_slide.clone();
    app.editor.run(
        "object.add",
        serde_json::json!({
            "slide": first_slide,
            "kind": { "type": "image", "src": src, "alt": "A test photo" },
            "frame": { "x": 10.0, "y": 10.0, "w": 2.0, "h": 2.0 }
        }),
    );

    app.project.path = Some(path.clone());
    assert!(app.perform_save());

    let mut reopened_app = test_app(None);
    reopened_app.finish_open(&path, Some(path.clone()), false);

    assert_eq!(reopened_app.editor.media().len(), 1);
    assert_eq!(reopened_app.editor.media()[0].0, "photo.png");
    assert_eq!(&*reopened_app.editor.media()[0].1, &png_bytes[..]);

    let size = reopened_app.editor.natural_image_size("photo.png");
    assert_eq!(size, Some((2.0, 2.0)));
}

#[test]
fn test_import_pptx_replaces_project_with_untitled_dirty() {
    let dir = scratch_dir("test-editor-import-pptx");
    let pptx_path = dir.join("presentation.pptx");

    let mut file = std::fs::File::create(&pptx_path).unwrap();
    let mut zip = coursecraft_pptx::zip::ZipWriter::new(&mut file);
    let opt = coursecraft_pptx::zip::write::SimpleFileOptions::default();

    let pres_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
    <p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                    xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
                    xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
        <p:sldSz cx="9144000" cy="5143500"/>
        <p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst>
    </p:presentation>"#;
    zip.start_file("ppt/presentation.xml", opt).unwrap();
    std::io::Write::write_all(&mut zip, pres_xml.as_bytes()).unwrap();

    let pres_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
    <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
    </Relationships>"#;
    zip.start_file("ppt/_rels/presentation.xml.rels", opt)
        .unwrap();
    std::io::Write::write_all(&mut zip, pres_rels.as_bytes()).unwrap();

    let slide_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
    <p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
           xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
        <p:cSld>
            <p:spTree>
                <p:sp>
                    <p:nvSpPr><p:cNvPr id="2" name="Title"/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
                    <p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1000" cy="1000"/></a:xfrm><a:prstGeom prst="rect"/></p:spPr>
                    <p:txBody><a:bodyPr/><a:p><a:r><a:t>Imported Deck Slide</a:t></a:r></a:p></p:txBody>
                </p:sp>
            </p:spTree>
        </p:cSld>
    </p:sld>"#;
    zip.start_file("ppt/slides/slide1.xml", opt).unwrap();
    std::io::Write::write_all(&mut zip, slide_xml.as_bytes()).unwrap();
    zip.finish().unwrap();

    let pptx_bytes = std::fs::read(&pptx_path).unwrap();

    let mut app = test_app(None);
    app.project.path = Some(dir.join("existing.ccraft"));
    app.project.saved_revision = app.editor.session.revision;
    assert!(!app.project.is_dirty(&app.editor.session));

    app.finish_import_pptx(&pptx_bytes, "Imported Deck");

    assert_eq!(app.project.path, None);
    assert_eq!(app.project.file_name_display(), "Untitled");
    assert!(app.project.is_dirty(&app.editor.session));
    assert_eq!(app.editor.session.course.title, "Imported Deck");
    assert_eq!(
        app.editor.session.course.scenes[0].slides[0].title,
        "Imported Deck Slide"
    );
    assert!(app.editor.ui.pptx_import_report.is_some());
}

#[test]
fn opening_a_story_project_imports_it_as_a_new_unsaved_course_marked_experimental() {
    let dir = scratch_dir("test-app-open-story");
    let story_path = dir.join("Old Course.story");
    let file = std::fs::File::create(&story_path).unwrap();
    let mut zip = coursecraft_pptx::zip::ZipWriter::new(file);
    let opt = coursecraft_pptx::zip::write::SimpleFileOptions::default();
    let parts: [(&str, &str); 3] = [
        (
            "story/story.xml",
            r#"<story><sceneLst><scene name="Intro"><sldIdLst><sldId>R1</sldId></sldIdLst></scene></sceneLst></story>"#,
        ),
        (
            "story/_rels/story.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="slide" Target="/story/slides/slide.xml" Id="R1" /></Relationships>"#,
        ),
        (
            "story/slides/slide.xml",
            r#"<sld g="a" name="Welcome"><shapeLst /></sld>"#,
        ),
    ];
    for (name, body) in parts {
        zip.start_file(name, opt).unwrap();
        std::io::Write::write_all(&mut zip, body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();

    let mut app = test_app(None);
    app.project.path = Some(dir.join("existing.ccraft"));
    app.project.saved_revision = app.editor.session.revision;

    app.initiate_open(story_path);

    assert_eq!(
        app.project.path, None,
        "Save must ask where to write the .ccraft"
    );
    assert!(app.project.is_dirty(&app.editor.session));
    assert_eq!(app.editor.session.course.title, "Old Course");
    assert_eq!(
        app.editor.session.course.scenes[0].slides[0].title,
        "Welcome"
    );
    assert!(
        app.editor
            .ui
            .pptx_import_report
            .as_deref()
            .is_some_and(|r| r.starts_with(coursecraft_story::EXPERIMENTAL_NOTE))
    );
    assert!(app.editor.ui.import_report.available());
}

#[test]
fn app_starts_in_welcome_mode_unless_blank_or_path() {
    let dir = scratch_dir("test-app-welcome-startup");
    let mut app = EditorApp::new_desktop(initial_course(false), Some(dir));
    app.startup(None, false);

    assert!(app.editor.is_welcome());
    assert!(!app.editor.ui.has_loaded_course);
}

#[test]
fn app_clicking_new_leaves_welcome_mode_with_blank_course() {
    let dir = scratch_dir("test-app-welcome-new");
    let mut app = EditorApp::new_desktop(initial_course(false), Some(dir));
    app.startup(None, false);
    assert!(app.editor.is_welcome());

    let ctx = egui::Context::default();
    app.handle_request(coursecraft_ui_egui::EditorRequest::New, &ctx);

    assert!(!app.editor.is_welcome());
    assert_eq!(app.editor.session.course.title, "Untitled course");
}

#[test]
fn app_explore_example_feature_showcase_loads_with_media() {
    let dir = scratch_dir("test-app-welcome-showcase");
    let mut app = EditorApp::new_desktop(initial_course(false), Some(dir));
    app.startup(None, false);
    assert!(app.editor.is_welcome());

    let ctx = egui::Context::default();
    app.handle_request(
        coursecraft_ui_egui::EditorRequest::OpenExample(
            coursecraft_ui_egui::ExampleId::FeatureShowcase,
        ),
        &ctx,
    );

    assert!(!app.editor.is_welcome());
    assert_eq!(app.editor.session.course.id, "coursecraft-feature-tour");
    assert_eq!(app.editor.media().len(), 10);
    assert!(app.editor.media().iter().any(|(s, _)| s == "intro.mp4"));
}

/// Every example is valid, embeds every file it uses and nothing it does not use.
#[test]
fn every_example_embeds_exactly_the_media_it_uses() {
    use coursecraft_ui_egui::ExampleId;
    for id in [
        ExampleId::HealthyHabits,
        ExampleId::HelloCourse,
        ExampleId::FeatureShowcase,
    ] {
        let (course, media) =
            coursecraft_ui_egui::example_course_and_media(id).expect("example loads");
        assert!(
            course.validate().is_empty(),
            "{}: {:?}",
            id.name(),
            course.validate()
        );
        let names: std::collections::HashSet<&str> =
            media.iter().map(|(n, _)| n.as_str()).collect();
        let referenced = coursecraft_ui_egui::referenced_media_srcs(&course);
        for src in &referenced {
            assert!(
                names.contains(src.as_str()),
                "{}: {src} is used but not embedded",
                id.name()
            );
        }
        for name in &names {
            assert!(
                referenced.contains(*name)
                    || name.ends_with(".vtt")
                    || name.ends_with(".transcript.json"),
                "{}: {name} is embedded but never used",
                id.name()
            );
        }
        assert!(media.iter().all(|(_, bytes)| !bytes.is_empty()));
    }
}

#[test]
fn fresh_launch_opens_healthy_habits_with_all_its_media() {
    let (course, media) = crate::initial_course_and_media(false);
    assert_eq!(course.id, "healthy-habits-at-work");
    assert_eq!(initial_course(false).id, course.id);
    assert!(course.validate().is_empty(), "{:?}", course.validate());
    let names: std::collections::HashSet<&str> = media.iter().map(|(n, _)| n.as_str()).collect();
    let referenced = coursecraft_ui_egui::referenced_media_srcs(&course);
    for src in &referenced {
        assert!(
            names.contains(src.as_str()),
            "{src} is used but not embedded"
        );
    }
    for name in &names {
        assert!(
            referenced.contains(*name) || name.ends_with(".vtt"),
            "{name} is embedded but never used"
        );
    }
    assert!(media.iter().all(|(_, bytes)| !bytes.is_empty()));

    let (blank, blank_media) = crate::initial_course_and_media(true);
    assert_eq!(blank.title, "Untitled course");
    assert!(blank_media.is_empty());
}

#[test]
fn app_explore_example_healthy_habits_loads_with_media() {
    let dir = scratch_dir("test-app-welcome-healthy-habits");
    let mut app = EditorApp::new_desktop(initial_course(false), Some(dir));
    app.startup(None, false);
    let ctx = egui::Context::default();
    app.handle_request(
        coursecraft_ui_egui::EditorRequest::OpenExample(
            coursecraft_ui_egui::ExampleId::HealthyHabits,
        ),
        &ctx,
    );
    assert!(!app.editor.is_welcome());
    assert_eq!(app.editor.session.course.id, "healthy-habits-at-work");
    assert!(app.editor.media().iter().any(|(s, _)| s == "stretch.mp4"));
    assert!(app.editor.media().iter().any(|(s, _)| s == "welcome.mp3"));
}

fn fake_player() -> Vec<PackageFile> {
    vec![
        PackageFile {
            path: "index.html".to_string(),
            bytes: std::sync::Arc::from(b"<!doctype html><html></html>".as_slice()),
        },
        PackageFile {
            path: "assets/app.js".to_string(),
            bytes: std::sync::Arc::from(b"console.log('player');".as_slice()),
        },
    ]
}

fn find_file<'a>(files: &'a [PackageFile], path: &str) -> Option<&'a PackageFile> {
    files.iter().find(|file| file.path == path)
}

fn course_with_image() -> Course {
    use coursecraft_course::{Object, ObjectKind, Rect};
    let mut course = Course::from_json(HELLO_JSON).expect("valid course");
    let slide_id = course
        .slides()
        .next()
        .expect("hello course has a slide")
        .id
        .clone();
    course
        .slide_mut(&slide_id)
        .expect("slide")
        .objects
        .push(Object {
            former_group: None,
            place: None,
            phone: None,
            button_set: None,
            id: "photo".to_string(),
            name: String::new(),
            kind: ObjectKind::Image {
                zoomable: false,
                adjust: None,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                frame: None,
                src: "photo.png".to_string(),
                alt: "A photo".to_string(),
                crop: None,
                outline: None,
                shape: None,
                compression: None,
            },
            frame: Rect {
                x: 10.0,
                y: 10.0,
                w: 100.0,
                h: 100.0,
            },
            timing: Default::default(),
            states: Vec::new(),
            initial_state: "normal".to_string(),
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
        });
    course
}

fn assert_comment_visibility(files: &[PackageFile], standard: PackageStandard, slug: &str) {
    if slug == "review" {
        assert_eq!(standard, PackageStandard::Review);
        let html = find_file(files, "review.html").expect("review copy");
        assert!(String::from_utf8_lossy(&html.bytes).contains("Private reviewer note"));
    } else if slug == "cartridge" {
        // Pages and quizzes only: no player, no course file, no comments.
        assert!(find_file(files, "index.html").is_none());
        assert!(
            files
                .iter()
                .all(|f| { !String::from_utf8_lossy(&f.bytes).contains("Private reviewer note") })
        );
    } else {
        assert!(find_file(files, "index.html").is_some());
        let json = find_file(files, "course.json").expect("learner copy");
        assert!(!String::from_utf8_lossy(&json.bytes).contains("Private reviewer note"));
        assert!(find_file(files, "assets/app.js").is_some());
    }
}

#[test]
fn publish_job_builds_all_standards_with_correct_marker_and_manifest() {
    let dir = scratch_dir("test-publish-all-standards");
    let mut session = Session::new(Course::from_json(HELLO_JSON).expect("valid course"));
    session
        .execute(
            "comment.add",
            &serde_json::json!({
                "slide_id":"s-intro", "text":"Private reviewer note"
            }),
        )
        .expect("add note");
    let course = session.course;
    let cases = [
        (PackageStandard::Scorm(Standard::Scorm12), "scorm12"),
        (PackageStandard::Scorm(Standard::Scorm2004), "scorm2004"),
        (PackageStandard::Xapi(Flavor::Cmi5), "cmi5"),
        (PackageStandard::Xapi(Flavor::Xapi), "xapi"),
        (PackageStandard::Lti, "lti"),
        (PackageStandard::Web, "web"),
        (PackageStandard::Cartridge, "cartridge"),
        (
            crate::publish::package_standard(coursecraft_ui_egui::PublishStandard::Review),
            "review",
        ),
    ];

    for (standard, slug) in cases {
        let out = dir.join(format!("{slug}.zip"));
        let mut player = fake_player();
        player[0].bytes =
            std::sync::Arc::from(b"<html><head></head><body></body></html>".as_slice());
        player.push(PackageFile {
            path: "app.wasm".into(),
            bytes: std::sync::Arc::from(b"wasm".as_slice()),
        });
        let job = PublishJob {
            course: course.clone(),
            media: Vec::new(),
            standard,
            player,
            out: out.clone(),
        };
        let files = package_files(&job).expect("package files");
        assert_comment_visibility(&files, standard, slug);
        match standard {
            PackageStandard::Scorm(Standard::Scorm12) => {
                assert!(find_file(&files, PACKAGE_MARKER).is_none());
                let manifest = find_file(&files, "imsmanifest.xml").expect("manifest");
                let xml = std::str::from_utf8(&manifest.bytes).expect("manifest is UTF-8");
                assert!(xml.contains("<schemaversion>1.2</schemaversion>"));
            }
            PackageStandard::Scorm(Standard::Scorm2004) => {
                let marker = find_file(&files, PACKAGE_MARKER).expect("marker");
                assert_eq!(marker.bytes.as_ref(), br#"{"standard":"scorm2004"}"#);
                let manifest = find_file(&files, "imsmanifest.xml").expect("manifest");
                let xml = std::str::from_utf8(&manifest.bytes).expect("manifest is UTF-8");
                assert!(xml.contains("<schemaversion>2004 4th Edition</schemaversion>"));
            }
            PackageStandard::Xapi(Flavor::Cmi5) => {
                let marker = find_file(&files, PACKAGE_MARKER).expect("marker");
                assert_eq!(marker.bytes.as_ref(), br#"{"standard":"cmi5"}"#);
                assert!(find_file(&files, "cmi5.xml").is_some());
                assert!(find_file(&files, "imsmanifest.xml").is_none());
            }
            PackageStandard::Xapi(Flavor::Xapi) => {
                let marker = find_file(&files, PACKAGE_MARKER).expect("marker");
                assert_eq!(marker.bytes.as_ref(), br#"{"standard":"xapi"}"#);
                assert!(find_file(&files, "tincan.xml").is_some());
                assert!(find_file(&files, "imsmanifest.xml").is_none());
            }
            PackageStandard::Lti => {
                let marker = find_file(&files, PACKAGE_MARKER).expect("marker");
                assert_eq!(marker.bytes.as_ref(), br#"{"standard":"lti"}"#);
                assert!(find_file(&files, "imsmanifest.xml").is_none());
            }
            PackageStandard::Review => assert!(find_file(&files, "review.html").is_some()),
            PackageStandard::Cartridge => {
                assert_eq!(files[0].path, "imsmanifest.xml");
                let xml = std::str::from_utf8(&files[0].bytes).expect("manifest is UTF-8");
                assert!(xml.contains("<schema>IMS Common Cartridge</schema>"));
            }
            PackageStandard::Web => {
                let marker = find_file(&files, PACKAGE_MARKER).expect("marker");
                assert_eq!(marker.bytes.as_ref(), br#"{"standard":"web"}"#);
                assert!(find_file(&files, "imsmanifest.xml").is_none());
            }
        }

        let outcome = run_publish_job(job).expect("publish");
        assert_eq!(outcome.path, out);
        assert!(outcome.bytes > 0);
        let bytes = std::fs::read(&out).expect("written zip");
        assert_eq!(&bytes[..2], b"PK");
        assert_eq!(bytes.len() as u64, outcome.bytes);
    }
}

#[test]
fn publish_job_puts_in_memory_media_under_media_prefix() {
    let dir = scratch_dir("test-publish-media");
    let course = course_with_image();
    let image = vec![0x89, 0x50, 0x4E, 0x47, 0x01];
    let job = PublishJob {
        course,
        media: vec![(
            "photo.png".to_string(),
            std::sync::Arc::from(image.as_slice()),
        )],
        standard: PackageStandard::Scorm(Standard::Scorm12),
        player: fake_player(),
        out: dir.join("media.zip"),
    };
    let files = package_files(&job).expect("package files");
    let packaged = find_file(&files, "media/photo.png").expect("media file");
    assert_eq!(packaged.bytes.as_ref(), image.as_slice());

    let outcome = run_publish_job(job).expect("publish");
    assert!(outcome.path.exists());
    assert!(outcome.bytes > 0);
}

#[test]
fn publish_job_missing_media_names_the_object_and_file() {
    let dir = scratch_dir("test-publish-missing-media");
    let job = PublishJob {
        course: course_with_image(),
        media: Vec::new(),
        standard: PackageStandard::Scorm(Standard::Scorm12),
        player: fake_player(),
        out: dir.join("missing.zip"),
    };
    let error = package_files(&job).expect_err("missing media must fail");
    assert!(error.contains("photo.png"), "error names the file: {error}");
    assert!(error.contains("photo"), "error names the object: {error}");
}

#[test]
fn web_folder_import_copies_files_and_skips_hidden_and_symlinks() {
    let dir = scratch_dir("test-web-folder-import");
    let folder = dir.join("My Site");
    std::fs::create_dir_all(folder.join("assets")).unwrap();
    std::fs::write(folder.join("index.html"), b"<html></html>").unwrap();
    std::fs::write(folder.join("style.css"), b"body{}").unwrap();
    std::fs::write(folder.join(".secret"), b"hidden").unwrap();
    std::fs::write(folder.join("assets/app.js"), b"run()").unwrap();
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    std::fs::write(folder.join(".git/config"), b"hidden dir").unwrap();

    #[cfg(unix)]
    {
        let outside = dir.join("outside.txt");
        std::fs::write(&outside, b"outside").unwrap();
        std::os::unix::fs::symlink(&outside, folder.join("link.txt")).unwrap();
        std::os::unix::fs::symlink(dir.join("assets"), folder.join("linked-dir")).unwrap();
    }

    let import = import_web_folder(&folder, &[]).expect("import folder");
    assert_eq!(import.path, "web/My-Site");
    assert_eq!(import.entry, "index.html");
    let names: Vec<&str> = import.files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "web/My-Site/assets/app.js",
            "web/My-Site/index.html",
            "web/My-Site/style.css"
        ]
    );
    assert!(
        !import.files.iter().any(|(name, _)| name.contains("secret")
            || name.contains(".git")
            || name.contains("link")),
        "hidden and symlink entries are skipped: {names:?}"
    );

    let second = import_web_folder(&folder, &[import.files[0].0.clone()]).expect("second import");
    assert_eq!(second.path, "web/My-Site-2");
}

#[test]
fn web_folder_import_rejects_folder_over_the_file_cap() {
    let dir = scratch_dir("test-web-folder-cap");
    let folder = dir.join("big");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("index.html"), b"<html></html>").unwrap();
    for i in 0..coursecraft_course::WEB_MAX_FILES {
        std::fs::write(folder.join(format!("file-{i}.txt")), b"x").unwrap();
    }
    let error = import_web_folder(&folder, &[]).expect_err("over the cap must fail");
    assert!(error.contains("more than"), "{error}");
}

#[test]
fn pick_background_audio_goes_through_the_file_dialog_seam() {
    let dir = scratch_dir("test-pick-background-audio");
    let path = dir.join("theme.mp3");
    std::fs::write(&path, b"ID3 background").unwrap();

    let mut app = test_app(None);
    app.test_picked_audio = Some(path);
    let ctx = egui::Context::default();
    app.handle_request(EditorRequest::PickBackgroundAudio, &ctx);

    assert!(
        app.editor
            .media()
            .iter()
            .any(|(src, bytes)| src == "theme.mp3" && bytes.as_ref() == b"ID3 background"),
        "the picked file is stored in the media library"
    );
    let audio = app
        .editor
        .session
        .course
        .background_audio
        .as_ref()
        .expect("background audio set");
    assert_eq!(audio.src, "theme.mp3");
    assert!((audio.volume - 0.5).abs() < f32::EPSILON);
    assert!(audio.looping);
}

#[test]
fn pick_media_files_goes_through_the_file_dialog_seam() {
    let dir = scratch_dir("test-pick-media-files");
    let image = dir.join("picture.png");
    std::fs::write(
        &image,
        include_bytes!("../../../examples/showcase/media/banner.png"),
    )
    .unwrap();
    let audio = dir.join("theme.mp3");
    std::fs::write(&audio, b"ID3 background").unwrap();

    let mut app = test_app(None);
    app.test_picked_media_files = Some(vec![image, audio]);
    let ctx = egui::Context::default();
    app.handle_request(EditorRequest::PickMediaFiles, &ctx);

    assert!(
        app.editor
            .media()
            .iter()
            .any(|(src, bytes)| src == "picture.png" && !bytes.is_empty()),
        "the picked image is stored"
    );
    assert!(
        app.editor
            .media()
            .iter()
            .any(|(src, bytes)| src == "theme.mp3" && bytes.as_ref() == b"ID3 background"),
        "the picked audio is stored"
    );
    assert!(app.project.is_dirty(&app.editor.session));
    assert!(
        app.editor
            .session
            .course
            .slides()
            .all(|slide| slide.objects.iter().all(|object| !matches!(
                object.kind,
                coursecraft_course::ObjectKind::Image { .. }
                    | coursecraft_course::ObjectKind::Audio { .. }
            ))),
        "importing places nothing"
    );
}

#[test]
fn replace_media_file_goes_through_the_file_dialog_seam() {
    let dir = scratch_dir("test-replace-media-file");
    let replacement = dir.join("new.bin");
    std::fs::write(&replacement, b"new bytes").unwrap();

    let mut app = test_app(None);
    let original = include_bytes!("../../../examples/showcase/media/banner.png");
    let src = app
        .editor
        .add_media_bytes("photo.png", original)
        .expect("add media");
    app.test_picked_media_file = Some(replacement);
    let ctx = egui::Context::default();
    app.handle_request(EditorRequest::ReplaceMediaFile { src: src.clone() }, &ctx);

    let (name, bytes) = app
        .editor
        .media()
        .iter()
        .find(|(name, _)| name == &src)
        .expect("entry keeps its name");
    assert_eq!(name, &src);
    assert_eq!(bytes.as_ref(), b"new bytes");
}

#[test]
fn export_media_saves_the_entry_bytes_to_the_picked_file() {
    let dir = scratch_dir("test-export-media-file");
    let target = dir.join("saved.png");

    let mut app = test_app(None);
    let original = include_bytes!("../../../examples/showcase/media/banner.png");
    let src = app
        .editor
        .add_media_bytes("photo.png", original)
        .expect("add media");
    app.test_export_media_path = Some(target.clone());
    let ctx = egui::Context::default();
    app.handle_request(EditorRequest::ExportMedia { src }, &ctx);

    assert_eq!(std::fs::read(&target).expect("file written"), original);
}

#[test]
fn m105_b1_desktop_exports_refuse_open_course_and_localize_message() {
    let dir = scratch_dir("m105-b1-desktop-export-conflict");
    let course_path = dir.join("course.json");
    let original_course = std::fs::read("examples/hello-course/course.json")
        .or_else(|_| std::fs::read("../../examples/hello-course/course.json"))
        .expect("read hello course");
    std::fs::write(&course_path, &original_course).expect("write course");
    let hard_link = dir.join("course-link.json");
    let linked = std::fs::hard_link(&course_path, &hard_link).is_ok();

    let mut app = test_app(None);
    app.project.path = Some(course_path.clone());

    // Refusal message goes through tl! so pseudo-localization wraps it.
    let prev_lang = coursecraft_ui_egui::i18n::current();
    coursecraft_ui_egui::i18n::set_current(coursecraft_ui_egui::i18n::Lang::PSEUDO);
    let pseudo_msg = app.course_output_conflict(&course_path);
    coursecraft_ui_egui::i18n::set_current(prev_lang);
    let pseudo_msg = pseudo_msg.expect("conflict on open course");
    assert!(
        pseudo_msg.starts_with('⟦'),
        "refusal must be localized: {pseudo_msg}"
    );

    let targets: Vec<&Path> = if linked {
        vec![course_path.as_path(), hard_link.as_path()]
    } else {
        vec![course_path.as_path()]
    };
    let media_bytes = include_bytes!("../../../examples/showcase/media/banner.png");
    let src = app
        .editor
        .add_media_bytes("photo.png", media_bytes)
        .expect("add media");
    let ctx = egui::Context::default();

    for target in targets {
        app.error_modal = None;
        app.save_text_to(target, "comment_id,comment\n", "comments.csv");
        assert!(
            app.error_modal.is_some(),
            "save_text must refuse {target:?}"
        );

        app.error_modal = None;
        app.write_translation(target, "<xliff/>");
        assert!(
            app.error_modal.is_some(),
            "write_translation must refuse {target:?}"
        );

        app.error_modal = None;
        app.save_image_to(target, media_bytes);
        assert!(
            app.error_modal.is_some(),
            "save_image_to must refuse {target:?}"
        );

        app.error_modal = None;
        app.test_export_media_path = Some(target.to_path_buf());
        app.handle_request(EditorRequest::ExportMedia { src: src.clone() }, &ctx);
        assert!(
            app.error_modal.is_some(),
            "export_media_file must refuse {target:?}"
        );
    }

    assert_eq!(
        std::fs::read(&course_path).expect("course unchanged"),
        original_course
    );
}

#[test]
fn replace_media_file_preserves_shrunk_picture_notice() {
    let dir = scratch_dir("test-replace-media-shrunk");
    let replacement = dir.join("wide.png");
    let pixels = vec![120u8; 9000 * 10 * 4];
    let wide_png =
        coursecraft_ui_egui::coursecraft_media::encode_png_rgba(9000, 10, &pixels).expect("png");
    std::fs::write(&replacement, &wide_png).expect("write png");

    let mut app = test_app(None);
    let original = include_bytes!("../../../examples/showcase/media/banner.png");
    let src = app
        .editor
        .add_media_bytes("photo.png", original)
        .expect("add media");
    app.test_picked_media_file = Some(replacement);
    let ctx = egui::Context::default();
    app.handle_request(EditorRequest::ReplaceMediaFile { src }, &ctx);

    let status = app
        .editor
        .ui
        .status_message
        .as_ref()
        .map(|(m, _)| m.as_str())
        .unwrap_or("");
    assert!(status.contains("8192"), "status was: {status}");
}

#[test]
fn publish_job_unwritable_path_reports_an_error() {
    let dir = scratch_dir("test-publish-unwritable");
    let job = PublishJob {
        course: Course::from_json(HELLO_JSON).expect("valid course"),
        media: Vec::new(),
        standard: PackageStandard::Scorm(Standard::Scorm12),
        player: fake_player(),
        out: dir.clone(),
    };
    let error = run_publish_job(job).expect_err("writing over a directory must fail");
    assert!(error.contains("Couldn't write"), "readable error: {error}");
}

#[test]
fn export_mp4_goes_through_the_save_dialog_seam() {
    let dir = scratch_dir("test-export-seam");
    let out = dir.join("course.mp4");
    let mut app = test_app(None);
    app.test_export_path = Some(out.clone());
    let ctx = egui::Context::default();
    app.handle_request(
        EditorRequest::ExportMp4 {
            width: 1280,
            fps: 30,
            captions: coursecraft_ui_egui::VideoCaptions::None,
            scope: coursecraft_course::PublishScope::EntireCourse,
        },
        &ctx,
    );

    assert!(
        app.test_export_path.is_none(),
        "the seam supplied the destination"
    );
    assert!(app.export_rx.is_some(), "a background export started");
    let job = app.editor.ui.export_job.as_ref().expect("job view");
    assert_eq!(job.slide_total, 1);
    assert!(!job.cancel.load(std::sync::atomic::Ordering::Relaxed));
    // Stop the worker at its first frame so the test does not encode the course.
    job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[test]
fn an_existing_caption_file_is_replaced_only_after_the_user_agrees() {
    let dir = scratch_dir("test-export-replace-captions");
    let out = dir.join("course.mp4");
    let srt = dir.join("course.srt");
    std::fs::write(&srt, "mine").expect("write the older captions");
    let mut app = test_app(None);
    let ctx = egui::Context::default();
    for agree in [false, true] {
        app.test_export_path = Some(out.clone());
        app.handle_request(
            EditorRequest::ExportMp4 {
                width: 1280,
                fps: 30,
                captions: coursecraft_ui_egui::VideoCaptions::File,
                scope: coursecraft_course::PublishScope::EntireCourse,
            },
            &ctx,
        );
        assert!(app.pending_caption_replace.is_some(), "the user is asked");
        assert!(app.export_rx.is_none(), "nothing runs before the answer");
        app.answer_replace_captions(agree);
        assert!(app.pending_caption_replace.is_none());
        assert_eq!(app.export_rx.is_some(), agree);
    }
    if let Some(job) = &app.editor.ui.export_job {
        job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    assert_eq!(std::fs::read_to_string(&srt).expect("read"), "mine");
}

#[test]
fn a_finished_export_shows_its_warnings() {
    let mut app = test_app(None);
    app.finish_export(Ok(ExportMp4Outcome {
        path: PathBuf::from("course.mp4"),
        report: coursecraft_export::ExportReport {
            warnings: vec!["no caption was shown, so no caption file was written".to_string()],
            ..Default::default()
        },
    }));
    let status = app.editor.ui.export_status.as_deref().expect("a status");
    assert!(status.contains("no caption file was written"), "{status}");
}

#[test]
fn export_review_goes_through_the_save_dialog_seam_and_writes_the_bytes() {
    let dir = scratch_dir("test-export-review-seam");
    let out = dir.join("Hello Course.docx");
    let mut app = test_app(None);
    app.test_export_path = Some(out.clone());
    let ctx = egui::Context::default();
    app.handle_request(
        EditorRequest::ExportReview {
            format: coursecraft_ui_egui::ReviewFormat::Word,
            options: coursecraft_ui_egui::ReviewOptionsView::default(),
            scope: coursecraft_course::PublishScope::EntireCourse,
        },
        &ctx,
    );

    assert!(
        app.test_export_path.is_none(),
        "the seam supplied the destination"
    );
    let rx = app
        .export_review_rx
        .take()
        .expect("a background review export started");
    let result = rx
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("the review export finished");
    assert_eq!(result.expect("review export succeeds"), out);
    let bytes = std::fs::read(&out).expect("read the exported document");
    assert!(bytes.starts_with(b"PK"), "the Word file is a zip");
}

#[test]
fn finished_export_sets_the_status() {
    let dir = scratch_dir("test-export-finished");
    let path = dir.join("Hello Course.mp4");
    let mut app = test_app(None);
    let (tx, rx) = std::sync::mpsc::channel();
    app.export_rx = Some(rx);
    app.editor.ui.export_job = Some(coursecraft_ui_egui::ExportJobView {
        slide_index: 11,
        slide_total: 12,
        frames: 300,
        cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    });
    let report = coursecraft_export::ExportReport {
        duration_ms: 83_000,
        frames: 2_490,
        skipped_questions: vec!["q1".to_string(), "q2".to_string()],
        branch_slides: Vec::new(),
        warnings: Vec::new(),
        caption_file: None,
    };
    tx.send(ExportUpdate::Finished(Ok(ExportMp4Outcome {
        path: path.clone(),
        report,
    })))
    .expect("send finished");
    let ctx = egui::Context::default();
    app.poll_export(&ctx);

    assert!(app.editor.ui.export_job.is_none(), "the progress is gone");
    let status = app
        .editor
        .ui
        .export_status
        .as_deref()
        .expect("a finished status");
    assert!(
        status.contains("Exported Hello Course.mp4 (1:23, 2 questions skipped)"),
        "{status}"
    );
    assert_eq!(app.exported_path.as_deref(), Some(path.as_path()));
    assert_eq!(app.published_path, None);
}

#[test]
fn preferences_round_trip_and_bad_values_fall_back() {
    use crate::prefs::{DefaultSlideSize, SlidePreset};
    let dir = scratch_dir("prefs-m16");
    let prefs = Prefs {
        autosave_minutes: 5,
        default_slide: DefaultSlideSize::from(SlidePreset::Standard4x3),
        ..Prefs::default()
    };
    save_prefs(&dir, &prefs).unwrap();
    let loaded = load_prefs(&dir);
    assert_eq!(loaded.autosave_minutes, 5);
    assert_eq!(loaded.default_slide.size(), (960, 720));

    // Old files without the keys load with defaults; broken files too.
    std::fs::write(dir.join("prefs.json"), "{\"recent\": []}").unwrap();
    let old = load_prefs(&dir);
    assert_eq!(old.autosave_minutes, 1);
    assert_eq!(old.default_slide.size(), (1280, 720));
    std::fs::write(dir.join("prefs.json"), "{ not json").unwrap();
    assert_eq!(load_prefs(&dir), Prefs::default());
    std::fs::write(dir.join("prefs.json"), "{\"autosave_minutes\": 9999}").unwrap();
    assert_eq!(load_prefs(&dir).autosave_minutes_clamped(), 60);
}

#[test]
fn preferences_default_slide_backward_compatible_and_custom_sizes() {
    use crate::prefs::DefaultSlideSize;
    let dir = scratch_dir("prefs-m30-a09");

    // Legacy preset strings load accurately.
    for (legacy, expected) in [
        ("wide16x9", (1280, 720)),
        ("standard4x3", (960, 720)),
        ("wide16x10", (1280, 800)),
        ("square", (1080, 1080)),
    ] {
        std::fs::write(
            dir.join("prefs.json"),
            format!("{{\"default_slide\": \"{legacy}\"}}"),
        )
        .unwrap();
        assert_eq!(load_prefs(&dir).default_slide.size(), expected);
    }

    // Full HD, Portrait, and Custom sizes save and reload.
    for custom in [(1920, 1080), (1080, 1920), (1600, 900)] {
        let prefs = Prefs {
            default_slide: DefaultSlideSize::from_valid_size(custom).expect("valid custom size"),
            ..Prefs::default()
        };
        save_prefs(&dir, &prefs).unwrap();
        assert_eq!(load_prefs(&dir).default_slide.size(), custom);
    }

    // Out-of-range size falls back cleanly to (1280, 720).
    std::fs::write(
        dir.join("prefs.json"),
        "{\"default_slide\": {\"w\": 50, \"h\": 99999}}",
    )
    .unwrap();
    assert_eq!(load_prefs(&dir).default_slide.size(), (1280, 720));
}

#[test]
fn preferences_default_slide_hostile_inputs_never_panic() {
    let dir = scratch_dir("prefs-m30-fz03");
    let hostile_payloads = [
        "{\"default_slide\": {\"w\": -10, \"h\": 720}}",
        "{\"default_slide\": {\"w\": 0, \"h\": 0}}",
        "{\"default_slide\": {\"w\": 999999, \"h\": 720}}",
        "{\"default_slide\": 12345}",
        "{\"default_slide\": true}",
        "{\"default_slide\": [1920, 1080]}",
        "{\"default_slide\": \"unknownPreset\"}",
        "{\"default_slide\": {\"w\": \"1920\", \"h\": \"1080\"}}",
    ];
    for payload in hostile_payloads {
        std::fs::write(dir.join("prefs.json"), payload).unwrap();
        assert_eq!(
            load_prefs(&dir).default_slide.size(),
            (1280, 720),
            "hostile payload must fall back to 1280x720: {payload}"
        );
    }
}

#[test]
fn spelling_preferences_round_trip_and_default_when_absent() {
    let dir = scratch_dir("prefs-spelling");
    let mut prefs = Prefs {
        spell_check_as_you_type: false,
        spell_words: vec!["recieve".to_owned(), "CourseCraft".to_owned()],
        ..Prefs::default()
    };
    save_prefs(&dir, &prefs).expect("save prefs");
    let loaded = load_prefs(&dir);
    assert_eq!(loaded, prefs);
    assert!(!loaded.spell_check_as_you_type);
    assert_eq!(loaded.spell_words, prefs.spell_words);

    // An older prefs.json without the keys still checks spelling as you type.
    std::fs::write(dir.join("prefs.json"), "{\"recent\": []}").unwrap();
    let old = load_prefs(&dir);
    assert!(old.spell_check_as_you_type);
    assert!(old.spell_words.is_empty());

    prefs.spell_check_as_you_type = true;
    save_prefs(&dir, &prefs).expect("save prefs again");
    assert!(load_prefs(&dir).spell_check_as_you_type);
}

#[test]
fn autosave_interval_is_respected_and_zero_turns_it_off() {
    let dir = scratch_dir("autosave-interval");
    let course = Session::blank("Interval").course;
    let project_path = dir.join("interval.ccraft");
    let target = || AutosaveTarget {
        project_path: Some(&project_path),
        config_dir: Some(&dir),
        course: &course,
    };
    let mut autosaver = Autosaver::new();
    autosaver.interval_minutes = Some(5);
    assert!(!autosaver.maybe_autosave(200.0, true, 2, target(), Vec::new));
    assert!(autosaver.maybe_autosave(301.0, true, 2, target(), Vec::new));
    assert_eq!(autosaver.secs_until_next(301.0), Some(300.0));

    let mut off = Autosaver::new();
    off.interval_minutes = Some(0);
    assert!(!off.maybe_autosave(100_000.0, true, 2, target(), Vec::new));
    assert_eq!(off.secs_until_next(10.0), None);
}

#[test]
fn a_new_course_uses_the_default_slide_size() {
    use crate::prefs::{DefaultSlideSize, SlidePreset};
    let prefs = Prefs {
        default_slide: DefaultSlideSize::from(SlidePreset::Square),
        ..Prefs::default()
    };
    let course = prefs.blank_course();
    assert_eq!((course.slide_size.w, course.slide_size.h), (1080, 1080));

    let custom_prefs = Prefs {
        default_slide: DefaultSlideSize { w: 1600, h: 900 },
        ..Prefs::default()
    };
    let custom_course = custom_prefs.blank_course();
    assert_eq!(
        (custom_course.slide_size.w, custom_course.slide_size.h),
        (1600, 900)
    );

    let default = Prefs::default().blank_course();
    assert_eq!((default.slide_size.w, default.slide_size.h), (1280, 720));
}

#[test]
fn m90b_4_new_course_with_size_scales_standard_layouts() {
    use crate::prefs::{DefaultSlideSize, SlidePreset};

    let wide_course = Prefs {
        default_slide: DefaultSlideSize { w: 1280, h: 720 },
        ..Prefs::default()
    }
    .blank_course();
    let square_course = Prefs {
        default_slide: DefaultSlideSize::from(SlidePreset::Square),
        ..Prefs::default()
    }
    .blank_course();

    let wide_layouts: Vec<_> = wide_course.layouts_of("master1").collect();
    let square_layouts: Vec<_> = square_course.layouts_of("master1").collect();
    assert_eq!(wide_layouts.len(), 9);
    assert_eq!(square_layouts.len(), 9);

    let wide_title = &wide_layouts[0].objects[0];
    let sq_title = &square_layouts[0].objects[0];
    assert!((wide_title.frame.w - 1280.0 * 0.84).abs() < 1.0);
    assert!((sq_title.frame.w - 1080.0 * 0.84).abs() < 1.0);
    assert!((wide_title.frame.h - 720.0 * 0.22).abs() < 1.0);
    assert!((sq_title.frame.h - 1080.0 * 0.22).abs() < 1.0);
}

#[test]
fn write_autosave_streams_arc_media_byte_identical_to_save_project() {
    let dir = std::env::temp_dir().join("cc_test_streaming_autosave");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let auto_path = dir.join("course.autosave.ccraft");
    let course = Course::from_json(HELLO_JSON).unwrap();
    let arc_media: Vec<(String, std::sync::Arc<[u8]>)> = vec![
        (
            "a.png".to_string(),
            std::sync::Arc::from(b"pngdata".as_slice()),
        ),
        (
            "b.txt".to_string(),
            std::sync::Arc::from(b"hello".as_slice()),
        ),
    ];
    crate::autosave::write_autosave_arc(&course, &arc_media, &auto_path).unwrap();
    let on_disk = std::fs::read(&auto_path).unwrap();
    let expected = coursecraft_format::save_project(&course, &arc_media).unwrap();
    assert_eq!(on_disk, expected);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn into_arc_media_preserves_entries_without_extra_vec_copies() {
    let input = vec![
        ("one.png".to_string(), vec![1_u8, 2, 3]),
        ("two.mp3".to_string(), vec![4_u8, 5]),
    ];
    let arcs = crate::into_arc_media(input);
    assert_eq!(arcs.len(), 2);
    assert_eq!(arcs[0].0, "one.png");
    assert_eq!(&*arcs[0].1, &[1, 2, 3]);
    assert_eq!(arcs[1].0, "two.mp3");
    assert_eq!(&*arcs[1].1, &[4, 5]);
}

#[test]
fn language_preference_round_trips_and_defaults_to_auto() {
    let dir = scratch_dir("prefs-language");
    std::fs::write(dir.join("prefs.json"), "{\"recent\": []}").unwrap();
    assert_eq!(load_prefs(&dir).language, "auto");
    let prefs = Prefs {
        language: "fr".to_owned(),
        ..Prefs::default()
    };
    save_prefs(&dir, &prefs).expect("save prefs");
    assert_eq!(load_prefs(&dir).language, "fr");
}

#[test]
fn layout_preferences_default_on_and_round_trip() {
    let dir = scratch_dir("prefs-layout");
    std::fs::write(dir.join("prefs.json"), "{\"recent\": []}").unwrap();
    let loaded = load_prefs(&dir);
    assert!(loaded.ribbon && loaded.docked_panels && loaded.panel_layout.is_none());
    let course = coursecraft_course::Course::from_json(include_str!(
        "../../../examples/hello-course/course.json"
    ))
    .expect("hello course parses");
    let mut editor = coursecraft_ui_egui::Editor::new(course.clone());
    editor.ui.ribbon.visible = false;
    coursecraft_ui_egui::dock::set_open(
        &mut editor,
        coursecraft_ui_egui::dock::Panel::Timeline,
        false,
    );
    let mut prefs = Prefs::default();
    prefs.set_layout(editor.layout_prefs());
    save_prefs(&dir, &prefs).expect("save prefs");
    let back = load_prefs(&dir);
    assert!(!back.ribbon && back.docked_panels);
    let mut reopened = coursecraft_ui_egui::Editor::new(course);
    reopened.set_layout_prefs(&back.layout());
    assert!(!coursecraft_ui_egui::dock::is_open(
        &reopened,
        coursecraft_ui_egui::dock::Panel::Timeline
    ));
    assert!(!reopened.ui.ribbon.visible);
}

#[test]
fn m90_t6_collapsed_edges_round_trip_in_prefs() {
    let dir = scratch_dir("prefs-collapsed-edges");
    std::fs::write(dir.join("prefs.json"), "{\"recent\": []}").unwrap();
    let legacy = load_prefs(&dir);
    assert_eq!(
        legacy.collapsed_panels,
        coursecraft_ui_egui::dock::CollapsedEdges::default()
    );

    let course = coursecraft_course::Course::from_json(include_str!(
        "../../../examples/hello-course/course.json"
    ))
    .expect("hello course parses");
    let mut editor = coursecraft_ui_egui::Editor::new(course.clone());
    coursecraft_ui_egui::dock::set_edge_collapsed(
        &mut editor,
        coursecraft_ui_egui::dock::CollapseEdge::Bottom,
        true,
    );
    coursecraft_ui_egui::dock::set_edge_collapsed(
        &mut editor,
        coursecraft_ui_egui::dock::CollapseEdge::Left,
        true,
    );
    let mut prefs = Prefs::default();
    prefs.set_layout(editor.layout_prefs());
    save_prefs(&dir, &prefs).expect("save prefs");

    let back = load_prefs(&dir);
    assert!(back.collapsed_panels.bottom);
    assert!(back.collapsed_panels.left);
    assert!(!back.collapsed_panels.right);

    let mut reopened = coursecraft_ui_egui::Editor::new(course);
    reopened.set_layout_prefs(&back.layout());
    assert!(reopened.ui.dock.collapsed.bottom);
    assert!(reopened.ui.dock.collapsed.left);
    assert!(!reopened.ui.dock.collapsed.right);
}

#[test]
fn m90_t6_quick_access_round_trips_in_prefs() {
    let dir = scratch_dir("prefs-quick-access");
    std::fs::write(dir.join("prefs.json"), "{\"recent\": []}").unwrap();
    let legacy = load_prefs(&dir);
    assert!(legacy.quick_access.is_empty());

    let course = coursecraft_course::Course::from_json(include_str!(
        "../../../examples/hello-course/course.json"
    ))
    .expect("hello course parses");
    let mut editor = coursecraft_ui_egui::Editor::new(course.clone());
    let mut layout = editor.layout_prefs();
    layout.quick_access = vec!["slide.new".to_owned(), "publish.publish".to_owned()];
    editor.set_layout_prefs(&layout);

    let mut prefs = Prefs::default();
    prefs.set_layout(editor.layout_prefs());
    save_prefs(&dir, &prefs).expect("save prefs");

    let back = load_prefs(&dir);
    assert_eq!(back.quick_access, vec!["slide.new", "publish.publish"]);

    let mut reopened = coursecraft_ui_egui::Editor::new(course);
    reopened.set_layout_prefs(&back.layout());
    assert_eq!(
        reopened.ui.ribbon.quick_access,
        vec!["slide.new", "publish.publish"]
    );
}

#[test]
fn m31_19_web_unsaved_clean_runs_immediately_and_dirty_queues_pending() {
    use crate::web_state::{WebPendingAction, WebUnsavedState};
    use coursecraft_ui_egui::{ExampleId, TemplateId};

    let actions = [
        WebPendingAction::New,
        WebPendingAction::Open,
        WebPendingAction::OpenExample(ExampleId::HealthyHabits),
        WebPendingAction::OpenTemplate(TemplateId::Blank),
        WebPendingAction::ImportPptx,
    ];

    for action in actions {
        let mut state = WebUnsavedState::new(10);
        assert!(!state.is_dirty(10));
        assert_eq!(state.file_name_display(), "Untitled");
        assert_eq!(state.request_or_run(action, 10), Some(action));
        assert_eq!(state.pending, None);

        // Advance revision -> dirty -> queues pending instead of running immediately
        assert!(state.is_dirty(11));
        assert_eq!(state.request_or_run(action, 11), None);
        assert_eq!(state.pending, Some(action));
    }
}

#[test]
fn m31_19_web_unsaved_save_dont_save_cancel_and_pptx_import() {
    use crate::web_state::{WebPendingAction, WebUnsavedState};

    let mut state = WebUnsavedState::new(0);
    assert_eq!(state.request_or_run(WebPendingAction::New, 3), None);
    assert_eq!(state.pending, Some(WebPendingAction::New));

    // Cancel / Escape clears pending without marking clean
    state.cancel();
    assert_eq!(state.pending, None);
    assert!(state.is_dirty(3));

    // Save marks clean, updates display name, and continues with pending action
    assert_eq!(state.request_or_run(WebPendingAction::Open, 3), None);
    state.mark_saved_as(3, "course.ccraft");
    assert!(!state.is_dirty(3));
    assert_eq!(state.file_name_display(), "course.ccraft");
    assert_eq!(state.take_pending(), Some(WebPendingAction::Open));
    assert_eq!(state.pending, None);

    // Don't Save discards changes and continues, then reset_for_new clears file name
    assert_eq!(state.request_or_run(WebPendingAction::New, 5), None);
    assert_eq!(state.take_pending(), Some(WebPendingAction::New));
    state.reset_for_new(0);
    assert!(!state.is_dirty(0));
    assert_eq!(state.file_name_display(), "Untitled");

    // PPTX import marks dirty even at revision 0 and clears file name
    state.mark_saved_as(0, "old.ccraft");
    state.mark_dirty_after_import();
    assert!(state.is_dirty(0));
    assert_eq!(state.file_name_display(), "Untitled");
    assert_eq!(state.request_or_run(WebPendingAction::ImportPptx, 0), None);
    assert_eq!(state.pending, Some(WebPendingAction::ImportPptx));

    // mark_saved preserves existing file name
    state.mark_saved_as(1, "saved.ccraft");
    state.mark_saved(2);
    assert!(!state.is_dirty(2));
    assert_eq!(state.file_name_display(), "saved.ccraft");
}

#[test]
fn parse_launch_args_handles_ccraft_path_and_spaces() {
    assert_eq!(
        crate::parse_launch_args(["coursecraft", "/tmp/project.ccraft"]),
        (false, Some(PathBuf::from("/tmp/project.ccraft")))
    );
    assert_eq!(
        crate::parse_launch_args(["coursecraft", "/tmp/My Courses/Lesson 1.ccraft"]),
        (
            false,
            Some(PathBuf::from("/tmp/My Courses/Lesson 1.ccraft"))
        )
    );
    assert_eq!(
        crate::parse_launch_args(["coursecraft", "--blank"]),
        (true, None)
    );
    assert_eq!(
        crate::parse_launch_args(["coursecraft", "--blank", "C:\\My Courses\\Unit 1.ccraft"]),
        (true, Some(PathBuf::from("C:\\My Courses\\Unit 1.ccraft")))
    );
}

#[test]
fn startup_opens_ccraft_project_with_spaces_in_path() {
    let dir = scratch_dir("test open with spaces");
    let cfg = dir.join("cfg");
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    let expected_title = course.title.clone();
    let path = dir.join("My Course 01.ccraft");
    save_to(&path, &course, &[]).expect("save project");

    let mut app = test_app(Some(cfg));
    app.startup(Some(path.clone()), false);
    assert_eq!(app.project.path.as_deref(), Some(path.as_path()));
    assert!(!app.editor.ui.show_welcome);
    assert_eq!(app.editor.session.course.title, expected_title);
}

#[test]
fn bare_course_json_opens_with_its_web_folder_files() {
    let dir = scratch_dir("test-bare-json-web-folder");
    let course = r#"{
      "schema_version": 1, "id": "web", "title": "Web",
      "scenes": [{ "id": "sc1", "title": "S", "slides": [{ "id": "s1", "title": "S",
        "duration_ms": 1000, "objects": [{ "id": "site",
          "kind": { "type": "web", "source": { "type": "folder", "path": "web/site" } },
          "frame": { "x": 0, "y": 0, "w": 100, "h": 100 } }] }] }]
    }"#;
    std::fs::write(dir.join("course.json"), course).unwrap();
    std::fs::create_dir_all(dir.join("media/web/site/js")).unwrap();
    std::fs::write(dir.join("media/web/site/index.html"), b"<html></html>").unwrap();
    std::fs::write(dir.join("media/web/site/js/app.js"), b"run()").unwrap();

    let (_, media) = open_from(&dir.join("course.json")).expect("opens");
    let mut names: Vec<&str> = media.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, vec!["web/site/index.html", "web/site/js/app.js"]);
}

#[cfg(unix)]
#[test]
fn web_folder_import_rejects_a_name_that_cannot_be_saved() {
    let dir = scratch_dir("test-web-folder-unsafe-name");
    let folder = dir.join("site");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("index.html"), b"<html></html>").unwrap();
    std::fs::write(folder.join("note:1.txt"), b"x").unwrap();
    let error = import_web_folder(&folder, &[]).expect_err("an unsafe name must fail");
    assert!(error.contains("can't be used"), "{error}");
}

#[test]
fn m53_b30_host_drops_stale_course_ai_reply_after_course_epoch_changes() {
    use std::sync::{Arc, Mutex};

    type DoneCb = Box<dyn FnOnce(crate::ai::FetchOutcome) + Send>;

    #[derive(Clone, Default)]
    struct TestTransport {
        callbacks: Arc<Mutex<Vec<DoneCb>>>,
    }

    impl TestTransport {
        fn answer_ok(&self, content: &str) {
            let cb = self.callbacks.lock().expect("lock").pop();
            if let Some(cb) = cb {
                let body = format!(
                    "{{\"choices\":[{{\"message\":{{\"content\":\"{content}\"}},\"finish_reason\":\"stop\"}}]}}"
                )
                .into_bytes();
                cb(crate::ai::FetchOutcome::Response { status: 200, body });
            }
        }
    }

    impl crate::ai::AiTransport for TestTransport {
        fn send(&self, _call: coursecraft_ai::HttpCall, done: DoneCb) {
            self.callbacks.lock().expect("lock").push(done);
        }
    }

    let transport = TestTransport::default();
    let mut app = test_app(None);
    app.ai = crate::ai::AiClient::with_transport(Box::new(transport.clone()));
    app.editor.ui.ai.config = coursecraft_ai::AiConfig {
        base_url: "https://api.example.com/v1".to_string(),
        model: "test-model".to_string(),
        api_key: "sk-secret".to_string(),
        speech_to_text_model: "whisper-1".to_string(),
        text_to_speech_model: "tts-1".to_string(),
        voice: "alloy".to_string(),
    };
    let req = coursecraft_ai::ChatRequest {
        messages: vec![coursecraft_ai::ChatMessage {
            role: coursecraft_ai::Role::User,
            content: coursecraft_ai::MessageContent::Text("Hello".to_string()),
        }],
        max_tokens: Some(16),
        temperature: None,
    };
    let ctx = egui::Context::default();

    // Start a real course-bound AI job on course epoch 0.
    assert_eq!(app.editor.course_epoch(), 0);
    app.start_ai(
        coursecraft_ui_egui::AiPurpose::Translate { batch: 0 },
        req.clone(),
        &ctx,
    );
    assert!(app.ai.is_pending());
    assert_eq!(app.ai_course_epoch, Some(0));

    // A rejected concurrent request must NOT clobber the active request's ai_course_epoch.
    app.start_ai(
        coursecraft_ui_egui::AiPurpose::TestConnection,
        req.clone(),
        &ctx,
    );
    assert!(app.ai.is_pending());
    assert_eq!(
        app.ai_course_epoch,
        Some(0),
        "failed start_ai must not overwrite ai_course_epoch of the in-flight request"
    );

    // Replace the course and complete the epoch-0 transport response; poll_ai must cancel & drop it.
    let next_course = Course::from_json(HELLO_JSON).expect("valid course");
    app.editor.replace_course(next_course);
    assert_eq!(app.editor.course_epoch(), 1);
    transport.answer_ok("stale translation");
    app.poll_ai(&ctx);
    assert_eq!(
        app.ai_course_epoch, None,
        "poll_ai must clear stale ai_course_epoch after course epoch changes"
    );
    assert!(!app.ai.is_pending());

    // Conversely, a non-course-bound Outline request must survive a rejected course-bound
    // request AND survive replace_course.
    app.editor.ui.document.open = true;
    app.editor.ui.document.state = coursecraft_ui_egui::document::DocumentRequestState::Running;
    app.start_ai(coursecraft_ui_egui::AiPurpose::Outline, req.clone(), &ctx);
    assert!(app.ai.is_pending());
    assert_eq!(app.ai_course_epoch, None);

    app.start_ai(
        coursecraft_ui_egui::AiPurpose::AltText {
            src: "a.png".to_string(),
        },
        req,
        &ctx,
    );
    assert_eq!(
        app.ai_course_epoch, None,
        "failed course-bound start_ai must not tag an in-flight Outline request with an epoch"
    );

    let third_course = Course::from_json(HELLO_JSON).expect("valid course");
    app.editor.replace_course(third_course);
    assert_eq!(app.editor.course_epoch(), 2);
    transport.answer_ok("# Outline Title");
    app.poll_ai(&ctx);
    assert!(!app.ai.is_pending());
    assert_eq!(
        app.editor.ui.outline_text, "# Outline Title",
        "Outline reply must still be delivered after replace_course"
    );
}

#[derive(Debug)]
struct TestDroppedFile(PathBuf);
impl egui::DroppedFile for TestDroppedFile {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }
}

#[test]
fn m105_mixed_drop_reports_bad_files_and_merges_once() {
    let dir = scratch_dir("m105-mixed-drop");
    let mut input = egui::RawInput::default();
    for (name, bytes) in [
        ("header.csv", &b"wrong"[..]),
        ("bad.csv", &[0xff][..]),
        (
            "ok.CSV",
            &b"comment_id,slide_id,comment,status\nc1,s-intro,Fix this,open\n"[..],
        ),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        input
            .dropped_files
            .push(std::sync::Arc::new(TestDroppedFile(path)));
    }
    let mut app = test_app(None);
    let ctx = egui::Context::default();
    ctx.begin_pass(input);
    app.handle_dropped_files(&ctx);
    ctx.end_pass().textures_delta.clear();
    let report = app.editor.ui.feedback_report.as_ref().unwrap();
    assert_eq!((report.new_count, report.rejected_count), (1, 2));
    assert!(report.text().contains("bad.csv"));
    assert!(report.text().contains("header.csv"));
    assert_eq!(app.editor.session.course.comments[0].text, "Fix this");
    app.editor.session.undo().unwrap();
    assert!(app.editor.session.course.comments.is_empty());
}

#[test]
fn m53_b29_drop_pptx_and_project_folder_respects_unsaved_guard() {
    let dir = scratch_dir("m53-b29-drop-guard");
    let folder = dir.join("lesson.ccraft-folder");
    std::fs::create_dir_all(&folder).expect("create project folder");
    std::fs::write(folder.join("course.json"), HELLO_JSON).expect("write course.json");
    let pptx = dir.join("slides.pptx");

    let mut app = test_app(None);
    app.editor.session.revision = app.project.saved_revision.saturating_add(1);
    let ctx = egui::Context::default();

    let mut drop_folder = egui::RawInput::default();
    drop_folder
        .dropped_files
        .push(std::sync::Arc::new(TestDroppedFile(folder.clone())));
    ctx.begin_pass(drop_folder);
    app.handle_dropped_files(&ctx);
    ctx.end_pass().textures_delta.clear();
    assert_eq!(
        app.pending_action,
        Some(crate::PendingAction::OpenPath(folder)),
        "dropping a .ccraft-folder on a dirty course must trigger the unsaved guard"
    );

    app.pending_action = None;
    let mut drop_pptx = egui::RawInput::default();
    drop_pptx
        .dropped_files
        .push(std::sync::Arc::new(TestDroppedFile(pptx.clone())));
    ctx.begin_pass(drop_pptx);
    app.handle_dropped_files(&ctx);
    ctx.end_pass().textures_delta.clear();
    assert_eq!(
        app.pending_action,
        Some(crate::PendingAction::ImportPptxPath(pptx)),
        "dropping a .pptx on a dirty course must trigger the unsaved guard"
    );
}

#[test]
fn m53_b29_web_unsaved_drop_ccraft_and_pptx() {
    use crate::web_state::{WebPendingAction, WebUnsavedState};

    for (action, name) in [
        (WebPendingAction::OpenDroppedProject, "course.ccraft"),
        (WebPendingAction::ImportDroppedPptx, "deck.pptx"),
    ] {
        let mut state = WebUnsavedState::new(1);
        let payload = b"bytes".to_vec();

        // Clean: runs immediately without buffering.
        assert_eq!(
            state.request_dropped_or_run(action, name.to_owned(), payload.clone(), 1),
            Some((name.to_owned(), payload.clone()))
        );
        assert_eq!(state.pending, None);
        assert_eq!(state.pending_drop, None);

        // Dirty: buffers payload and queues pending action.
        assert_eq!(
            state.request_dropped_or_run(action, name.to_owned(), payload.clone(), 2),
            None
        );
        assert_eq!(state.pending, Some(action));
        assert_eq!(state.pending_drop, Some((name.to_owned(), payload.clone())));

        // Cancel clears both.
        state.cancel();
        assert_eq!(state.pending, None);
        assert_eq!(state.pending_drop, None);

        // Take returns both and clears them.
        assert_eq!(
            state.request_dropped_or_run(action, name.to_owned(), payload.clone(), 2),
            None
        );
        assert_eq!(state.take_pending(), Some(action));
        assert_eq!(
            state.take_pending_drop(),
            Some((name.to_owned(), payload.clone()))
        );
        assert_eq!(state.pending, None);
        assert_eq!(state.pending_drop, None);

        // Replacing a buffered drop with a non-drop action drops the buffered bytes.
        assert_eq!(
            state.request_dropped_or_run(action, name.to_owned(), payload, 2),
            None
        );
        assert_eq!(state.request_or_run(WebPendingAction::New, 2), None);
        assert_eq!(state.pending, Some(WebPendingAction::New));
        assert_eq!(state.pending_drop, None);
    }
}

#[test]
fn m53_b46_export_does_not_clobber_published_path() {
    let dir = scratch_dir("m53-b46-export-path");
    let pub_zip = dir.join("published.zip");
    let mp4_path = dir.join("video.mp4");
    let pdf_path = dir.join("review.pdf");

    let mut app = test_app(None);
    app.published_path = Some(pub_zip.clone());

    let report = coursecraft_export::ExportReport {
        duration_ms: 12_000,
        frames: 360,
        skipped_questions: Vec::new(),
        branch_slides: Vec::new(),
        warnings: Vec::new(),
        caption_file: None,
    };
    app.finish_export(Ok(ExportMp4Outcome {
        path: mp4_path.clone(),
        report,
    }));
    assert_eq!(app.exported_path.as_deref(), Some(mp4_path.as_path()));
    assert_eq!(app.published_path.as_deref(), Some(pub_zip.as_path()));

    app.finish_export_review(Ok(pdf_path.clone()));
    assert_eq!(app.exported_path.as_deref(), Some(pdf_path.as_path()));
    assert_eq!(app.published_path.as_deref(), Some(pub_zip.as_path()));
}

#[test]
fn pick_player_image_adds_the_picture_and_sets_the_logo_or_course_image() {
    let dir = scratch_dir("test-pick-player-image");
    let picture = dir.join("cover.png");
    std::fs::write(
        &picture,
        include_bytes!("../../../examples/showcase/media/banner.png"),
    )
    .unwrap();
    let ctx = egui::Context::default();

    let mut app = test_app(None);
    app.test_picked_media_file = Some(picture.clone());
    app.handle_request(
        EditorRequest::PickPlayerImage {
            target: coursecraft_ui_egui::PlayerImage::Cover,
        },
        &ctx,
    );
    let cover = app
        .editor
        .session
        .course
        .player
        .cover
        .clone()
        .expect("course image set");
    assert!(app.editor.media().iter().any(|(name, _)| name == &cover));

    app.test_picked_media_file = Some(picture);
    app.handle_request(
        EditorRequest::PickPlayerImage {
            target: coursecraft_ui_egui::PlayerImage::Logo,
        },
        &ctx,
    );
    assert!(app.editor.session.course.player.logo.is_some());

    // A file that is not a picture is refused and changes nothing.
    let text = dir.join("notes.txt");
    std::fs::write(&text, b"hello").unwrap();
    app.test_picked_media_file = Some(text);
    app.handle_request(
        EditorRequest::PickPlayerImage {
            target: coursecraft_ui_egui::PlayerImage::Cover,
        },
        &ctx,
    );
    assert_eq!(
        app.editor.session.course.player.cover.as_deref(),
        Some(cover.as_str())
    );
}

#[test]
fn pick_audio_records_read_error_in_last_error_and_error_history() {
    let dir = scratch_dir("test-pick-audio-read-error");
    let ctx = egui::Context::default();
    let mut app = test_app(None);

    let missing_slide_audio = dir.join("missing-slide.mp3");
    app.test_picked_audio = Some(missing_slide_audio);
    app.handle_request(EditorRequest::PickAudio, &ctx);

    let last = app
        .editor
        .ui
        .last_error
        .as_ref()
        .map(|(msg, _)| msg.as_str())
        .expect("last_error recorded for slide audio");
    assert!(
        last.starts_with("Failed to read missing-slide.mp3: "),
        "{last}"
    );
    assert_eq!(app.editor.ui.error_history, vec![last.to_string()]);

    let missing_bg_audio = dir.join("missing-bg.mp3");
    app.test_picked_audio = Some(missing_bg_audio);
    app.handle_request(EditorRequest::PickBackgroundAudio, &ctx);

    let last_bg = app
        .editor
        .ui
        .last_error
        .as_ref()
        .map(|(msg, _)| msg.as_str())
        .expect("last_error recorded for background audio");
    assert!(
        last_bg.starts_with("Failed to read missing-bg.mp3: "),
        "{last_bg}"
    );
    assert_eq!(app.editor.ui.error_history.len(), 2);
    assert_eq!(app.editor.ui.error_history[1], last_bg);
}

#[test]
fn cancelled_or_unreadable_audio_and_video_picks_clear_the_pending_form_pick() {
    let dir = scratch_dir("test-pick-cancel-clears-form-pick");
    let ctx = egui::Context::default();
    let mut app = test_app(None);
    let armed = || {
        Some(PendingImagePick::FormMedia {
            slide: "slide1".into(),
            layer: None,
            kind: coursecraft_ui_egui::question_media::PickKind::Audio,
        })
    };

    // Audio read error clears an armed form pick.
    app.editor.pending_image_pick = armed();
    app.test_picked_audio = Some(dir.join("missing-slide.mp3"));
    app.handle_request(EditorRequest::PickAudio, &ctx);
    assert!(
        app.editor.pending_image_pick.is_none(),
        "unreadable audio cleared the pick"
    );

    // Audio cancelled (no test seam path) clears it too.
    app.editor.pending_image_pick = armed();
    app.test_picked_audio = None;
    app.handle_request(EditorRequest::PickAudio, &ctx);
    assert!(
        app.editor.pending_image_pick.is_none(),
        "cancelled audio cleared the pick"
    );

    // Video read error and cancel (through the test seam) clear it as well.
    app.editor.pending_image_pick = armed();
    app.test_picked_video = Some(dir.join("missing-clip.mp4"));
    app.handle_request(EditorRequest::PickVideo, &ctx);
    assert!(
        app.editor.pending_image_pick.is_none(),
        "unreadable video cleared the pick"
    );
    app.editor.pending_image_pick = armed();
    app.test_picked_video = None;
    app.handle_request(EditorRequest::PickVideo, &ctx);
    assert!(
        app.editor.pending_image_pick.is_none(),
        "cancelled video cleared the pick"
    );
}

#[test]
fn pick_player_image_and_resource_file_record_read_errors() {
    let dir = scratch_dir("test-pick-image-resource-read-error");
    let ctx = egui::Context::default();
    let mut app = test_app(None);

    app.test_picked_media_file = Some(dir.join("missing-logo.png"));
    app.handle_request(
        EditorRequest::PickPlayerImage {
            target: coursecraft_ui_egui::PlayerImage::Logo,
        },
        &ctx,
    );
    let last_img = app
        .editor
        .ui
        .last_error
        .as_ref()
        .map(|(msg, _)| msg.as_str())
        .expect("last_error recorded for player image");
    assert!(
        last_img.starts_with("Failed to read missing-logo.png: "),
        "{last_img}"
    );
    assert_eq!(app.editor.ui.error_history, vec![last_img.to_string()]);

    app.test_picked_media_file = Some(dir.join("missing-handout.pdf"));
    app.handle_request(
        EditorRequest::PickResourceFile {
            resource: "res-1".to_string(),
        },
        &ctx,
    );
    let last_res = app
        .editor
        .ui
        .last_error
        .as_ref()
        .map(|(msg, _)| msg.as_str())
        .expect("last_error recorded for resource file");
    assert!(
        last_res.starts_with("Failed to read missing-handout.pdf: "),
        "{last_res}"
    );
    assert_eq!(app.editor.ui.error_history.len(), 2);
    assert_eq!(app.editor.ui.error_history[1], last_res);
}

#[test]
fn m76_s1_import_web_file_with_any_name_copies_folder_and_sets_entry() {
    let dir = scratch_dir("m76_s1_import_web_file_any_name");
    let folder = dir.join("phasor");
    std::fs::create_dir_all(&folder).unwrap();
    let html_path = folder.join("shm_clockwise_phasor.html");
    std::fs::write(
        &html_path,
        b"<html><script src=\"helper.js\"></script></html>",
    )
    .unwrap();
    std::fs::write(folder.join("helper.js"), b"console.log(1);").unwrap();

    let import = import_web_file(&html_path, &[]).expect("import single html file");
    assert_eq!(import.path, "web/shm_clockwise_phasor");
    assert_eq!(import.entry, "shm_clockwise_phasor.html");
    let names: Vec<&str> = import.files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "web/shm_clockwise_phasor/helper.js",
            "web/shm_clockwise_phasor/shm_clockwise_phasor.html",
        ]
    );
}

#[test]
fn m76_s1_import_web_file_over_cap_copies_only_html_and_local_refs() {
    let dir = scratch_dir("m76_s1_import_web_file_over_cap");
    let folder = dir.join("downloads");
    std::fs::create_dir_all(folder.join("css")).unwrap();
    for i in 0..coursecraft_course::WEB_MAX_FILES {
        std::fs::write(folder.join(format!("filler-{i}.txt")), b"x").unwrap();
    }

    let html = concat!(
        "<!doctype html><html><head>",
        "<link rel=\"stylesheet\" href=\"css/style.css?v=2#top\">",
        "<script src=\"https://cdn.example.com/three.js\"></script>",
        "<script src=\"//cdn.example.com/a.js\"></script>",
        "<script src=\"../outside.js\"></script>",
        "<script src=\"/abs.js\"></script>",
        "<img src=\"data:image/png;base64,AA==\" data-src=\"ignored.png\">",
        "<img src=icon.png/>",
        "<script src=app.js></script>",
        "</head><body></body></html>",
    );
    let html_path = folder.join("sim.html");
    std::fs::write(&html_path, html.as_bytes()).unwrap();
    std::fs::write(dir.join("outside.js"), b"parent secret").unwrap();
    std::fs::write(folder.join("app.js"), b"run()").unwrap();
    std::fs::write(folder.join("icon.png"), b"icon").unwrap();
    std::fs::write(folder.join("css/style.css"), b"body{}").unwrap();
    std::fs::write(folder.join("ignored.png"), b"png").unwrap();

    #[cfg(unix)]
    {
        let outside = dir.join("outside-secret.js");
        std::fs::write(&outside, b"secret").unwrap();
        std::os::unix::fs::symlink(&outside, folder.join("sym.js")).unwrap();
        let html_with_sym = format!("{html}<script src=\"sym.js\"></script>");
        std::fs::write(&html_path, html_with_sym.as_bytes()).unwrap();
    }

    let import = import_web_file(&html_path, &[]).expect("fallback copy succeeds");
    assert_eq!(import.path, "web/sim");
    assert_eq!(import.entry, "sim.html");
    let mut names: Vec<&str> = import.files.iter().map(|(n, _)| n.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec![
            "web/sim/app.js",
            "web/sim/css/style.css",
            "web/sim/icon.png",
            "web/sim/sim.html",
        ]
    );
}

#[test]
fn m76_s1_import_web_folder_single_non_index_html_uses_it() {
    let dir = scratch_dir("m76_s1_folder_single_htm");
    let folder = dir.join("lab");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("demo.htm"), b"<html></html>").unwrap();
    std::fs::write(folder.join("style.css"), b"body{}").unwrap();

    let outcome = import_web_folder_or_choose(&folder, &[]).expect("single htm auto-selected");
    match outcome {
        WebFolderOutcome::Ready(import) => {
            assert_eq!(import.path, "web/lab");
            assert_eq!(import.entry, "demo.htm");
        }
        other => panic!("expected Ready, got {other:?}"),
    }
}

#[test]
fn m76_s1_import_web_folder_multiple_html_returns_choices() {
    let dir = scratch_dir("m76_s1_folder_multiple_html");
    let folder = dir.join("multi");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("b.htm"), b"<html>b</html>").unwrap();
    std::fs::write(folder.join("a.html"), b"<html>a</html>").unwrap();

    let outcome = import_web_folder_or_choose(&folder, &[]).expect("multiple htmls");
    match outcome {
        WebFolderOutcome::ChooseEntry { path, entries, .. } => {
            assert_eq!(path, "web/multi");
            assert_eq!(entries, vec!["a.html", "b.htm"]);
        }
        other => panic!("expected ChooseEntry, got {other:?}"),
    }

    let mut app = test_app(None);
    app.test_picked_media_file = Some(folder);
    let ctx = egui::Context::default();
    app.handle_request(EditorRequest::PickWebFolder, &ctx);

    let pending = app
        .editor
        .ui
        .web_pending_folder
        .as_ref()
        .expect("picker opened for multiple HTML files");
    assert_eq!(pending.path, "web/multi");
    assert_eq!(pending.entries, vec!["a.html", "b.htm"]);
    assert!(app.editor.ui.show_web_window);
}

#[test]
fn m76_s1_import_web_folder_no_html_returns_plain_error() {
    let dir = scratch_dir("m76_s1_folder_no_html");
    let folder = dir.join("assets");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("style.css"), b"body{}").unwrap();

    let err = import_web_folder_or_choose(&folder, &[]).expect_err("no html must fail");
    assert!(err.contains("no HTML file"), "{err}");
}

#[test]
fn m76_s1_import_web_file_rejects_hostile_name_and_oversized_file() {
    let dir = scratch_dir("m76_s1_hostile_and_oversized");
    let big_path = dir.join("huge.html");
    let f = std::fs::File::create(&big_path).unwrap();
    f.set_len(coursecraft_course::WEB_MAX_BYTES + 1).unwrap();
    let err = import_web_file(&big_path, &[]).expect_err("oversized file must fail");
    assert!(err.contains("larger than"), "{err}");

    #[cfg(unix)]
    {
        let bad_path = dir.join("bad:name.html");
        std::fs::write(&bad_path, b"<html></html>").unwrap();
        let err = import_web_file(&bad_path, &[]).expect_err("unsafe name must fail");
        assert!(err.contains("can't be used"), "{err}");
    }
}

#[test]
fn m76_s1_pick_web_file_request_inserts_web_object() {
    let dir = scratch_dir("m76_s1_pick_web_file_request");
    let folder = dir.join("sim_dir");
    std::fs::create_dir_all(&folder).unwrap();
    let html_path = folder.join("wave.html");
    std::fs::write(&html_path, b"<html>wave</html>").unwrap();

    let mut app = test_app(None);
    app.test_picked_media_file = Some(html_path);
    let ctx = egui::Context::default();
    app.handle_request(EditorRequest::PickWebFile, &ctx);

    let slide = app.editor.session.course.slides().next().unwrap();
    let web_obj = slide.objects.iter().find_map(|obj| match &obj.kind {
        coursecraft_course::ObjectKind::Web { source, .. } => Some(source),
        _ => None,
    });
    assert_eq!(
        web_obj,
        Some(&coursecraft_course::WebSource::Folder {
            path: "web/wave".to_owned(),
            entry: "wave.html".to_owned(),
        })
    );
    assert!(
        app.editor
            .media()
            .iter()
            .any(|(name, _)| name == "web/wave/wave.html"),
        "html file was added to media"
    );
}

#[test]
fn m76_s1_pick_web_file_and_folder_failed_insert_keep_media_clean() {
    let dir = scratch_dir("m76_s1_pick_failed_insert_clean");
    let folder = dir.join("sim_dir");
    std::fs::create_dir_all(&folder).unwrap();
    let html_path = folder.join("wave.html");
    std::fs::write(&html_path, b"<html>wave</html>").unwrap();

    let mut app = test_app(None);
    app.editor.ui.master_view = true;
    let ctx = egui::Context::default();

    app.test_picked_media_file = Some(html_path);
    app.handle_request(EditorRequest::PickWebFile, &ctx);
    assert!(
        app.editor.media().is_empty(),
        "failed PickWebFile must not leak media"
    );

    app.test_picked_media_file = Some(folder);
    app.handle_request(EditorRequest::PickWebFolder, &ctx);
    assert!(
        app.editor.media().is_empty(),
        "failed PickWebFolder must not leak media"
    );
}

#[test]
fn m76_s1_import_web_file_fallback_respects_depth_cap() {
    let dir = scratch_dir("m76_s1_fallback_depth_cap");
    let folder = dir.join("deep");
    let mut deep_dir = folder.clone();
    let mut rel_parts = Vec::new();
    for i in 0..34 {
        let seg = format!("d{i}");
        deep_dir.push(&seg);
        rel_parts.push(seg);
    }
    std::fs::create_dir_all(&deep_dir).unwrap();
    std::fs::write(deep_dir.join("deep.js"), b"deep()").unwrap();
    let deep_rel = format!("{}/deep.js", rel_parts.join("/"));
    let html_path = folder.join("sim.html");
    std::fs::write(
        &html_path,
        format!("<html><script src=\"{deep_rel}\"></script></html>").as_bytes(),
    )
    .unwrap();

    let import = import_web_file(&html_path, &[]).expect("fallback copy succeeds");
    let names: Vec<&str> = import.files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["web/sim/sim.html"]);
}

#[test]
fn m76_s3_import_web_pdf_creates_single_file_folder_and_avoids_collisions() {
    let dir = scratch_dir("m76_s3_import_pdf_collisions");
    let pdf_path = dir.join("handout.pdf");
    std::fs::write(&pdf_path, b"%PDF-1.4\n%test\n").unwrap();

    let first = import_web_pdf(&pdf_path, &[]).expect("first pdf import");
    assert_eq!(first.path, "web/handout");
    assert_eq!(first.entry, "handout.pdf");
    assert_eq!(first.files.len(), 1);
    assert_eq!(first.files[0].0, "web/handout/handout.pdf");
    assert_eq!(first.files[0].1, b"%PDF-1.4\n%test\n");

    let existing = vec![first.files[0].0.clone()];
    let second = import_web_pdf(&pdf_path, &existing).expect("second pdf import");
    assert_eq!(second.path, "web/handout-2");
    assert_eq!(second.entry, "handout.pdf");
    assert_eq!(second.files.len(), 1);
    assert_eq!(second.files[0].0, "web/handout-2/handout.pdf");
}

#[test]
fn m76_s3_import_web_pdf_rejects_non_pdf_and_hostile_name() {
    let dir = scratch_dir("m76_s3_import_pdf_reject");
    let txt_path = dir.join("notes.txt");
    std::fs::write(&txt_path, b"not a pdf").unwrap();
    let err = import_web_pdf(&txt_path, &[]).expect_err("non-pdf must fail");
    assert!(err.contains(".pdf"), "{err}");

    #[cfg(unix)]
    {
        let bad_path = dir.join("bad:doc.pdf");
        std::fs::write(&bad_path, b"%PDF-1.4\n").unwrap();
        let err = import_web_pdf(&bad_path, &[]).expect_err("unsafe name must fail");
        assert!(err.contains("can't be used"), "{err}");
    }
}

#[test]
fn m76_s3_pick_web_pdf_request_inserts_web_object() {
    let dir = scratch_dir("m76_s3_pick_web_pdf_request");
    let pdf_path = dir.join("guide.pdf");
    std::fs::write(&pdf_path, b"%PDF-1.4\n%guide\n").unwrap();

    let mut app = test_app(None);
    app.test_picked_media_file = Some(pdf_path);
    let ctx = egui::Context::default();
    app.handle_request(EditorRequest::PickWebPdf, &ctx);

    let slide = app.editor.session.course.slides().next().unwrap();
    let web_obj = slide.objects.iter().find_map(|obj| match &obj.kind {
        coursecraft_course::ObjectKind::Web { source, .. } => Some(source),
        _ => None,
    });
    assert_eq!(
        web_obj,
        Some(&coursecraft_course::WebSource::Folder {
            path: "web/guide".to_owned(),
            entry: "guide.pdf".to_owned(),
        })
    );
    assert!(
        app.editor
            .media()
            .iter()
            .any(|(name, _)| name == "web/guide/guide.pdf"),
        "pdf file was added to media"
    );
}

#[test]
fn parse_launch_args_skips_the_renderer_value() {
    assert_eq!(
        crate::parse_launch_args(["coursecraft", "--renderer", "gl", "/tmp/a.ccraft"]),
        (false, Some(PathBuf::from("/tmp/a.ccraft")))
    );
    assert_eq!(
        crate::parse_launch_args(["coursecraft", "--renderer=gl"]),
        (false, None)
    );
    assert_eq!(
        crate::parse_launch_args(["coursecraft", "--renderer", "gl"]),
        (false, None)
    );
}

#[test]
fn renderer_pref_defaults_to_automatic_and_round_trips() {
    use coursecraft_ui_egui::renderer::RendererPref;
    let dir = scratch_dir("test-renderer-pref");
    assert_eq!(
        crate::prefs::load_prefs(&dir).renderer,
        RendererPref::Automatic
    );
    let prefs = crate::prefs::Prefs {
        renderer: RendererPref::OpenGl,
        ..Default::default()
    };
    crate::prefs::save_prefs(&dir, &prefs).unwrap();
    assert_eq!(
        crate::prefs::load_prefs(&dir).renderer,
        RendererPref::OpenGl
    );
}

#[test]
fn set_renderer_request_is_saved() {
    use coursecraft_ui_egui::renderer::RendererPref;
    let dir = scratch_dir("test-renderer-request");
    let mut app = test_app(Some(dir.clone()));
    app.handle_request(
        coursecraft_ui_egui::EditorRequest::SetRenderer(RendererPref::OpenGl),
        &egui::Context::default(),
    );
    assert_eq!(
        crate::prefs::load_prefs(&dir).renderer,
        RendererPref::OpenGl
    );
}

/// M79-3: Desktop SCORM zip reader checks file size against the cap before reading bytes.
#[test]
fn m79_read_scorm_zip_refuses_file_over_cap_before_read() {
    let dir = scratch_dir("m79-read-scorm-cap");
    let path = dir.join("oversized.zip");
    std::fs::write(&path, vec![b'x'; 64]).expect("write oversized dummy zip");
    assert_eq!(
        crate::desktop_app::read_scorm_zip_with_cap(&path, 32),
        crate::desktop_app::ScormZipRead::TooLarge(64)
    );
}

/// M79-2: Desktop SCORM import runs on a background worker thread and updates editor state on poll.
#[test]
fn m79_desktop_scorm_import_runs_on_worker_thread_and_finishes() {
    use std::io::Write as _;

    let mut writer = coursecraft_pptx::zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = coursecraft_pptx::zip::write::SimpleFileOptions::default();
    for (name, data) in [
        (
            "imsmanifest.xml",
            "<manifest><schemaversion>1.2</schemaversion></manifest>",
        ),
        ("course.json", HELLO_JSON),
    ] {
        writer.start_file(name, options).expect("start file");
        writer.write_all(data.as_bytes()).expect("write file");
    }
    let bytes = writer.finish().expect("finish zip").into_inner();

    let mut app = test_app(None);
    app.start_import_scorm_bytes(bytes, "Worker Test".to_string());
    assert!(
        app.scorm_import_job_rx.is_some(),
        "background SCORM import receiver should be active"
    );
    assert_eq!(
        app.editor
            .ui
            .status_message
            .as_ref()
            .map(|(msg, _)| msg.as_str()),
        Some("Importing SCORM package…")
    );

    let ctx = egui::Context::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.scorm_import_job_rx.is_some() && std::time::Instant::now() < deadline {
        app.poll_scorm_import(&ctx);
        if app.scorm_import_job_rx.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    assert!(
        app.scorm_import_job_rx.is_none(),
        "worker thread should finish within timeout"
    );
    assert!(
        app.editor.ui.pptx_import_report.is_some(),
        "import report should be set after worker finishes"
    );
    assert!(!app.editor.session.course.scenes.is_empty());
}

// ---- M89 T2: a damaged prefs.json is kept and reported ----

#[test]
fn m89_t2_damaged_prefs_is_kept_reported_and_keeps_automation_off() {
    use crate::prefs::load_prefs_recovering;
    let dir = scratch_dir("m89-t2-prefs-corrupt");
    let prefs_file = dir.join("prefs.json");
    let junk = b"{ \"recent\": [ invalid json";
    std::fs::write(&prefs_file, junk).expect("write corrupt prefs");

    let (prefs, notice) = load_prefs_recovering(&dir);
    assert!(!prefs.automation_enabled, "automation stays off");
    assert!(notice.is_some(), "the author is told");
    assert!(prefs_file.exists(), "a fresh file holds what was kept");
    let kept: Vec<_> = std::fs::read_dir(&dir)
        .expect("dir")
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("prefs.json.corrupt-")
        })
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read(kept[0].path()).expect("read"), junk);

    // Told once: with the file moved aside the next start is quiet.
    let (_, again) = load_prefs_recovering(&dir);
    assert!(again.is_none());
}

#[test]
fn m89_t2_recovered_prefs_are_written_back_so_a_quit_loses_nothing() {
    use crate::prefs::load_prefs_recovering;
    let dir = scratch_dir("m89-t2-prefs-written-back");
    std::fs::write(
        dir.join("prefs.json"),
        br#"{"recent":["a.ccraft"],"ai":{"api_key":"sk-test"},"elevenlabs":{"api_key":"el-test"},"autosave_minutes":"bad"}"#,
    )
    .expect("write");
    let (first, notice) = load_prefs_recovering(&dir);
    assert!(notice.is_some());
    assert!(!first.automation_enabled);
    // Second start without any save in between: nothing lost, automation still off.
    let (second, again) = load_prefs_recovering(&dir);
    assert!(again.is_none(), "told once");
    assert_eq!(second.recent, ["a.ccraft"]);
    assert_eq!(second, first);
    assert!(!second.automation_enabled);
}

#[test]
fn m89_t2_one_bad_field_does_not_drop_the_others() {
    use crate::prefs::load_prefs_recovering;
    let dir = scratch_dir("m89-t2-prefs-one-bad-field");
    std::fs::write(
        dir.join("prefs.json"),
        br#"{"recent":["a.ccraft","b.ccraft"],"automation_enabled":"yes please","autosave_minutes":7,"theme":"light"}"#,
    )
    .expect("write");
    let (prefs, notice) = load_prefs_recovering(&dir);
    assert_eq!(prefs.recent, ["a.ccraft", "b.ccraft"]);
    assert_eq!(prefs.autosave_minutes, 7);
    assert_eq!(prefs.theme, crate::prefs::ThemePref::Light);
    assert!(
        !prefs.automation_enabled,
        "the bad field is not trusted, and automation stays off"
    );
    assert!(notice.is_some());
    // The plain loader (used to peek at the renderer) never touches the file.
    std::fs::write(
        dir.join("prefs.json"),
        br#"{"autosave_minutes":"x","recent":["z"]}"#,
    )
    .expect("write");
    assert_eq!(crate::prefs::load_prefs(&dir).recent, ["z"]);
    assert!(dir.join("prefs.json").exists());
}

#[test]
fn m89_t2_a_good_prefs_file_is_left_alone() {
    use crate::prefs::load_prefs_recovering;
    let dir = scratch_dir("m89-t2-prefs-good");
    let mut prefs = Prefs::default();
    prefs.recent.push("a.ccraft".to_owned());
    save_prefs(&dir, &prefs).expect("save");
    let (loaded, notice) = load_prefs_recovering(&dir);
    assert_eq!(loaded, prefs);
    assert!(notice.is_none());
    assert!(dir.join("prefs.json").exists());
}

#[cfg(unix)]
#[test]
fn m89_t2_prefs_are_never_readable_by_others() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch_dir("m89-t2-prefs-mode");
    // No keys in the prefs: the file is still private.
    save_prefs(&dir, &Prefs::default()).expect("save");
    let mode = std::fs::metadata(dir.join("prefs.json"))
        .expect("meta")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
    // The temp file it was written through is created private too.
    let (path, file) =
        crate::files::create_unique_temp(&dir.join("probe.json"), true).expect("temp");
    drop(file);
    let probe_mode = std::fs::metadata(&path).expect("meta").permissions().mode() & 0o777;
    assert_eq!(probe_mode, 0o600);
}
