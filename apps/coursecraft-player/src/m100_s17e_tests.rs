use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use coursecraft_course::{Course, Value, ValueKind};
use coursecraft_logic::{Input, Player};

use crate::app::{MAX_FOLLOWUP_DISPATCHES, Playing};
use crate::js_bridge::{JsHostState, MAX_JS_INPUTS};
use crate::js_native::{
    JsRunResult, MAX_CHILD_REPLY_BYTES, MAX_SCRIPT_WALL_TIME, decode_child_request,
    encode_child_request, run_javascript_in_child, run_javascript_in_process,
};

#[test]
fn m100_s17e_shared_bridge_get_set_jump_builtins_timers_and_cap() {
    let json = r##"{
      "schema_version": 1,
      "id": "m100-s17e-bridge",
      "title": "Bridge Test",
      "slide_size": { "w": 960, "h": 540 },
      "variables": [
        { "name": "flag", "value": false },
        { "name": "score", "value": 10 },
        { "name": "note", "value": "hi" }
      ],
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [{
          "id": "s1",
          "title": "Slide 1",
          "duration_ms": 5000,
          "objects": [
            {
              "id": "tm1",
              "kind": { "type": "timer", "duration_ms": 3000, "autostart": true },
              "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 40.0 }
            }
          ]
        }]
      }]
    }"##;
    let course = Course::from_json(json).expect("valid course");
    let mut player = Player::new(&course).expect("valid player");
    let _ = player.handle(&Input::Start);

    let mut host = JsHostState::from_player(&player);
    assert_eq!(host.get_var("flag"), Some(&Value::Bool(false)));
    assert_eq!(host.get_var("score"), Some(&Value::Number(10.0)));
    assert_eq!(host.get_var("note"), Some(&Value::Text("hi".to_owned())));
    assert_eq!(
        host.get_var("Slide.Id"),
        Some(&Value::Text("s1".to_owned()))
    );
    assert!(host.get_var("Course.Progress").is_some());
    assert!(host.get_var("Learner.Name").is_some());
    assert!(host.get_var("Timer.tm1.Remaining").is_some());
    assert_eq!(host.get_var("does_not_exist"), None);

    host.set_var("flag", Value::Bool(true));
    assert_eq!(host.get_var("flag"), Some(&Value::Bool(true)));
    host.set_var("score", Value::Number(42.0));
    assert_eq!(host.get_var("score"), Some(&Value::Number(42.0)));
    host.set_var("note", Value::Text("updated".to_owned()));
    assert_eq!(
        host.get_var("note"),
        Some(&Value::Text("updated".to_owned()))
    );

    // Reject built-ins, unknown names, wrong types, and non-finite numbers.
    host.set_var("Course.Progress", Value::Number(100.0));
    host.set_var("unknown", Value::Bool(true));
    host.set_var("score", Value::Text("42".to_owned()));
    host.set_var("score", Value::Number(f64::NAN));
    host.set_var("score", Value::Number(f64::INFINITY));
    host.set_var("flag", Value::Number(1.0));

    // Fill up to MAX_JS_INPUTS (3 already accepted above) and overflow.
    for _ in 3..MAX_JS_INPUTS {
        host.jump("s1".to_owned());
    }
    // Two extra calls should emit only ONE cap warning.
    host.jump("s1".to_owned());
    host.set_var("flag", Value::Bool(false));

    let (inputs, warnings) = host.into_results();
    assert_eq!(inputs.len(), MAX_JS_INPUTS);
    assert_eq!(
        warnings.len(),
        7,
        "expected 6 invalid writes + 1 cap warning: {warnings:?}"
    );
}

#[test]
fn m100_s17e_desktop_js_getvar_setvar_jump_and_variable_changes_trigger() {
    let json = r##"{
      "schema_version": 1,
      "id": "m100-s17e-desktop-e2e",
      "title": "Desktop JS E2E",
      "slide_size": { "w": 960, "h": 540 },
      "variables": [
        { "name": "score", "value": 5 },
        { "name": "reacted", "value": false },
        { "name": "slide_seen", "value": "" }
      ],
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [
          {
            "id": "s1",
            "title": "Slide 1",
            "duration_ms": 5000,
            "objects": [
              {
                "id": "btn",
                "kind": { "type": "button", "label": "Run" },
                "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 60.0 }
              }
            ],
            "triggers": [
              {
                "when": { "event": "click", "object": "btn" },
                "action": {
                  "action": "run_javascript",
                  "code": "const cur = CourseCraft.getVar('score'); const sid = CourseCraft.getVar('Slide.Id'); CourseCraft.setVar('score', cur + 7); CourseCraft.setVar('slide_seen', sid); CourseCraft.jump('s2'); return; CourseCraft.setVar('score', 999);"
                }
              },
              {
                "when": { "event": "variable_changes", "variable": "score" },
                "action": { "action": "set_variable", "variable": "reacted", "value": true }
              }
            ]
          },
          {
            "id": "s2",
            "title": "Slide 2",
            "duration_ms": 5000,
            "objects": []
          }
        ]
      }]
    }"##;
    let course = Course::from_json(json).expect("valid course");
    let mut playing = Playing::from_course(course, false)
        .expect("valid playing")
        .with_backend(Box::new(coursecraft_playback::NullBackend::new()));
    playing.handle_input(&Input::Start, None);
    playing.handle_input(
        &Input::Click {
            object: "btn".to_owned(),
        },
        None,
    );

    assert_eq!(playing.player.value("score"), Some(Value::Number(12.0)));
    assert_eq!(playing.player.value("reacted"), Some(Value::Bool(true)));
    assert_eq!(
        playing.player.value("slide_seen"),
        Some(Value::Text("s1".to_owned()))
    );
    assert_eq!(
        playing.player.current_slide().map(|s| s.id.as_str()),
        Some("s2")
    );
}

#[test]
fn m100_s17e_desktop_js_browser_globals_and_errors_log_and_keep_playing() {
    let json = r##"{
      "schema_version": 1,
      "id": "m100-s17e-errors",
      "title": "Errors",
      "slide_size": { "w": 960, "h": 540 },
      "variables": [
        { "name": "ok", "value": false },
        { "name": "after", "value": false }
      ],
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [{
          "id": "s1",
          "title": "Slide 1",
          "duration_ms": 5000,
          "objects": [
            { "id": "b_win", "kind": { "type": "button", "label": "Win" }, "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 } },
            { "id": "b_doc", "kind": { "type": "button", "label": "Doc" }, "frame": { "x": 10.0, "y": 60.0, "w": 80.0, "h": 40.0 } },
            { "id": "b_syn", "kind": { "type": "button", "label": "Syn" }, "frame": { "x": 10.0, "y": 110.0, "w": 80.0, "h": 40.0 } },
            { "id": "b_thr", "kind": { "type": "button", "label": "Thr" }, "frame": { "x": 10.0, "y": 160.0, "w": 80.0, "h": 40.0 } },
            { "id": "b_req", "kind": { "type": "button", "label": "Req" }, "frame": { "x": 10.0, "y": 210.0, "w": 80.0, "h": 40.0 } },
            { "id": "b_fetch", "kind": { "type": "button", "label": "Fetch" }, "frame": { "x": 10.0, "y": 260.0, "w": 80.0, "h": 40.0 } },
            { "id": "b_after", "kind": { "type": "button", "label": "After" }, "frame": { "x": 10.0, "y": 310.0, "w": 80.0, "h": 40.0 } }
          ],
          "triggers": [
            { "when": { "event": "click", "object": "b_win" }, "action": { "action": "run_javascript", "code": "CourseCraft.setVar('ok', true); void window.location;" } },
            { "when": { "event": "click", "object": "b_doc" }, "action": { "action": "run_javascript", "code": "void document.body;" } },
            { "when": { "event": "click", "object": "b_syn" }, "action": { "action": "run_javascript", "code": "{{{" } },
            { "when": { "event": "click", "object": "b_thr" }, "action": { "action": "run_javascript", "code": "throw new Error('boom');" } },
            { "when": { "event": "click", "object": "b_req" }, "action": { "action": "run_javascript", "code": "require('fs');" } },
            { "when": { "event": "click", "object": "b_fetch" }, "action": { "action": "run_javascript", "code": "fetch('https://example.com');" } },
            { "when": { "event": "click", "object": "b_after" }, "action": { "action": "set_variable", "variable": "after", "value": true } }
          ]
        }]
      }]
    }"##;
    let course = Course::from_json(json).expect("valid course");
    let mut playing = Playing::from_course(course, false)
        .expect("valid playing")
        .with_backend(Box::new(coursecraft_playback::NullBackend::new()));
    playing.show_log = true;
    playing.handle_input(&Input::Start, None);

    for (btn, expected_error) in [
        ("b_win", "ReferenceError"),
        ("b_doc", "ReferenceError"),
        ("b_syn", "SyntaxError"),
        ("b_thr", "boom"),
        ("b_req", "ReferenceError"),
        ("b_fetch", "ReferenceError"),
    ] {
        let log_before = playing.log.len();
        playing.handle_input(
            &Input::Click {
                object: btn.to_owned(),
            },
            None,
        );
        let added = &playing.log[log_before..];
        assert!(
            added
                .iter()
                .any(|entry| entry.contains("JavaScript failed") && entry.contains(expected_error)),
            "expected '{expected_error}' warning for {btn}, got {added:?}"
        );
    }
    // Write before exception in b_win is preserved.
    assert_eq!(playing.player.value("ok"), Some(Value::Bool(true)));
    // Subsequent clicks still work.
    playing.handle_input(
        &Input::Click {
            object: "b_after".to_owned(),
        },
        None,
    );
    assert_eq!(playing.player.value("after"), Some(Value::Bool(true)));

    let mut kinds = HashMap::new();
    kinds.insert("ok".to_owned(), ValueKind::Bool);
    let mut values = HashMap::new();
    values.insert("ok".to_owned(), Value::Bool(false));

    // Static import fails with a SyntaxError warning.
    let res = run_javascript_in_process("import fs from 'fs';", kinds.clone(), values.clone());
    assert!(res.inputs.is_empty());
    assert!(
        res.warnings
            .iter()
            .any(|w| w.contains("JavaScript failed") && w.contains("SyntaxError")),
        "expected static import syntax error, got {:?}",
        res.warnings
    );

    // Dynamic import() is rejected by RejectingModuleLoader and cannot write back.
    let res = run_javascript_in_process(
        "import('fs').then(() => CourseCraft.setVar('ok', true));",
        kinds.clone(),
        values.clone(),
    );
    assert!(res.inputs.is_empty());

    // Async Promise callbacks cannot write after the script returns (bridge revoked).
    let res = run_javascript_in_process(
        "Promise.resolve().then(() => CourseCraft.setVar('ok', true));",
        kinds,
        values,
    );
    assert!(res.inputs.is_empty());
}

#[test]
fn m100_s17e_desktop_js_rejects_oversized_script_and_caps_trigger_loop() {
    let huge = "x".repeat(coursecraft_course::MAX_JAVASCRIPT_BYTES + 1);
    let res = run_javascript_in_process(&huge, HashMap::new(), HashMap::new());
    assert!(res.inputs.is_empty());
    assert_eq!(res.warnings.len(), 1);
    assert!(res.warnings[0].contains("exceeds"));

    // Trigger loop: RunJavaScript -> setVar -> variable_changes -> RunJavaScript
    // stops at MAX_FOLLOWUP_DISPATCHES (64) with Effect::Warning.
    let json = r##"{
      "schema_version": 1,
      "id": "m100-s17e-loop",
      "title": "Loop",
      "slide_size": { "w": 960, "h": 540 },
      "variables": [
        { "name": "n", "value": 0 }
      ],
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [{
          "id": "s1",
          "title": "Slide 1",
          "duration_ms": 5000,
          "objects": [
            { "id": "btn", "kind": { "type": "button", "label": "Go" }, "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 } }
          ],
          "triggers": [
            {
              "when": { "event": "click", "object": "btn" },
              "action": { "action": "run_javascript", "code": "CourseCraft.setVar('n', CourseCraft.getVar('n') + 1);" }
            },
            {
              "when": { "event": "variable_changes", "variable": "n" },
              "action": { "action": "run_javascript", "code": "CourseCraft.setVar('n', CourseCraft.getVar('n') + 1);" }
            }
          ]
        }]
      }]
    }"##;
    let course = Course::from_json(json).expect("valid course");
    let mut playing = Playing::from_course(course, false)
        .expect("valid playing")
        .with_backend(Box::new(coursecraft_playback::NullBackend::new()));
    playing.show_log = true;
    playing.handle_input(&Input::Start, None);
    playing.handle_input(
        &Input::Click {
            object: "btn".to_owned(),
        },
        None,
    );

    assert_eq!(
        playing.player.value("n"),
        Some(Value::Number(MAX_FOLLOWUP_DISPATCHES as f64))
    );
    assert!(
        playing.log.iter().any(
            |line| line.contains(&format!("({MAX_FOLLOWUP_DISPATCHES})"))
                && line.contains("warning")
        ),
        "expected loop-limit warning in log, got {:?}",
        playing.log
    );
}

#[test]
fn m100_s17e_child_ipc_request_reply_and_pre_spawn_guards() {
    assert_eq!(MAX_CHILD_REPLY_BYTES, 1024 * 1024);

    // encode_child_request filters non-finite numbers so decode_child_request never fails on them.
    let mut kinds = HashMap::new();
    kinds.insert("ok".to_owned(), ValueKind::Bool);
    kinds.insert("score".to_owned(), ValueKind::Number);
    kinds.insert("note".to_owned(), ValueKind::Text);

    let mut values = HashMap::new();
    values.insert("ok".to_owned(), Value::Bool(true));
    values.insert("score".to_owned(), Value::Number(42.5));
    values.insert("note".to_owned(), Value::Text("hello".to_owned()));
    values.insert("bad_nan".to_owned(), Value::Number(f64::NAN));
    values.insert("bad_inf".to_owned(), Value::Number(f64::INFINITY));
    values.insert("bad_ninf".to_owned(), Value::Number(f64::NEG_INFINITY));

    let encoded = encode_child_request("CourseCraft.jump('s2');", &kinds, &values)
        .expect("encode child request");
    let decoded = decode_child_request(&encoded).expect("decode child request");
    assert_eq!(decoded.code, "CourseCraft.jump('s2');");
    assert_eq!(decoded.kinds, kinds);
    assert_eq!(decoded.values.get("ok"), Some(&Value::Bool(true)));
    assert_eq!(decoded.values.get("score"), Some(&Value::Number(42.5)));
    assert_eq!(
        decoded.values.get("note"),
        Some(&Value::Text("hello".to_owned()))
    );
    assert!(!decoded.values.contains_key("bad_nan"));
    assert!(!decoded.values.contains_key("bad_inf"));
    assert!(!decoded.values.contains_key("bad_ninf"));

    // Non-object JSON is rejected for both requests and replies.
    for bad in [
        b"null".as_slice(),
        b"123".as_slice(),
        b"[]".as_slice(),
        b"\"text\"".as_slice(),
    ] {
        assert!(
            decode_child_request(bad).is_err(),
            "expected decode_child_request to reject {bad:?}"
        );
        assert!(
            JsRunResult::from_json_slice(bad).is_err(),
            "expected from_json_slice to reject {bad:?}"
        );
    }

    let parsed = JsRunResult::from_json_slice(
        br#"{"inputs":[{"input":"jump","slide":"s2"}],"warnings":["warn"]}"#,
    )
    .expect("valid reply object");
    assert_eq!(
        parsed,
        JsRunResult {
            inputs: vec![Input::Jump {
                slide: "s2".to_owned()
            }],
            warnings: vec!["warn".to_owned()],
        }
    );

    // Expired turn_deadline or zero per_script_timeout returns before spawning
    // (proven by passing a non-existent executable path and still getting the timeout warning).
    let missing_exe = Path::new("/nonexistent/coursecraft-player-missing-binary");
    let expired = Instant::now()
        .checked_sub(Duration::from_millis(5))
        .unwrap_or_else(Instant::now);
    let res = run_javascript_in_child(
        missing_exe,
        "1 + 1;",
        &kinds,
        &values,
        MAX_SCRIPT_WALL_TIME,
        Some(expired),
    );
    assert!(res.inputs.is_empty());
    assert_eq!(res.warnings, vec!["The script took too long".to_owned()]);

    let res = run_javascript_in_child(missing_exe, "1 + 1;", &kinds, &values, Duration::ZERO, None);
    assert!(res.inputs.is_empty());
    assert_eq!(res.warnings, vec!["The script took too long".to_owned()]);

    // With a positive timeout, a missing executable logs a clean spawn error.
    let res = run_javascript_in_child(
        missing_exe,
        "1 + 1;",
        &kinds,
        &values,
        MAX_SCRIPT_WALL_TIME,
        None,
    );
    assert!(res.inputs.is_empty());
    assert!(
        res.warnings
            .iter()
            .any(|w| w.contains("could not start script process")),
        "expected spawn failure warning, got {:?}",
        res.warnings
    );
}
