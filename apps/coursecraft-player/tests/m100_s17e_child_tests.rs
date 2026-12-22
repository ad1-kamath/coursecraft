#![cfg(not(target_arch = "wasm32"))]

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use coursecraft_course::{Value, ValueKind};
use coursecraft_logic::Input;

#[allow(dead_code)]
#[path = "../src/js_bridge.rs"]
mod js_bridge;
#[allow(dead_code)]
#[path = "../src/js_native.rs"]
mod js_native;

fn player_exe() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_coursecraft-player"))
}

#[test]
fn m100_s17e_child_process_runs_normal_script_and_returns_inputs() {
    let mut kinds = HashMap::new();
    kinds.insert("score".to_owned(), ValueKind::Number);
    kinds.insert("note".to_owned(), ValueKind::Text);
    kinds.insert("done".to_owned(), ValueKind::Bool);

    let mut values = HashMap::new();
    values.insert("score".to_owned(), Value::Number(5.0));
    values.insert("note".to_owned(), Value::Text(String::new()));
    values.insert("done".to_owned(), Value::Bool(false));
    values.insert("bad_nan".to_owned(), Value::Number(f64::NAN));
    values.insert("Slide.Id".to_owned(), Value::Text("s1".to_owned()));

    let code = "if (CourseCraft.getVar('bad_nan') !== undefined) throw new Error('expected undefined'); \
                const cur = CourseCraft.getVar('score'); \
                const sid = CourseCraft.getVar('Slide.Id'); \
                CourseCraft.setVar('score', cur + 7); \
                CourseCraft.setVar('note', sid + ':ok'); \
                CourseCraft.setVar('done', true); \
                CourseCraft.jump('s2');";
    let result = js_native::run_javascript_in_child(
        player_exe(),
        code,
        &kinds,
        &values,
        js_native::MAX_SCRIPT_WALL_TIME,
        Some(Instant::now() + js_native::MAX_TURN_JS_TIME),
    );
    assert!(
        result.warnings.is_empty(),
        "expected no warnings for valid script, got {:?}",
        result.warnings
    );
    assert_eq!(
        result.inputs,
        vec![
            Input::SetVariable {
                variable: "score".to_owned(),
                value: Value::Number(12.0),
            },
            Input::SetVariable {
                variable: "note".to_owned(),
                value: Value::Text("s1:ok".to_owned()),
            },
            Input::SetVariable {
                variable: "done".to_owned(),
                value: Value::Bool(true),
            },
            Input::Jump {
                slide: "s2".to_owned(),
            },
        ]
    );
}

#[test]
fn m100_s17e_desktop_js_limits_stop_infinite_loop_recursion_time_and_memory() {
    let mut kinds = HashMap::new();
    kinds.insert("x".to_owned(), ValueKind::Number);
    let mut values = HashMap::new();
    values.insert("x".to_owned(), Value::Number(1.0));

    // 1. Infinite loop stops cleanly via boa loop limit or 1 s child timeout.
    let start = Instant::now();
    let result = js_native::run_javascript_in_child(
        player_exe(),
        "while (true) {}",
        &kinds,
        &values,
        js_native::MAX_SCRIPT_WALL_TIME,
        None,
    );
    // Hang guard only: the warning and empty inputs below prove the loop
    // was stopped; the child timeout itself is 1 s.
    assert!(start.elapsed() < Duration::from_secs(10));
    assert!(result.inputs.is_empty());
    assert!(
        !result.warnings.is_empty(),
        "expected warning for infinite loop"
    );

    // 2. Heavy built-in calls exceeding timeout are killed by parent with "The script took too long".
    let result = js_native::run_javascript_in_child(
        player_exe(),
        "for (let i = 0; i < 200; i++) { 'a'.repeat(200000).split('').sort(); }",
        &kinds,
        &values,
        Duration::from_millis(50),
        None,
    );
    assert!(result.inputs.is_empty());
    assert_eq!(result.warnings, vec!["The script took too long".to_owned()]);

    // 3. Infinite recursion stops cleanly via boa recursion limit (no stack overflow crash).
    let result = js_native::run_javascript_in_child(
        player_exe(),
        "function f() { return f(); } f();",
        &kinds,
        &values,
        js_native::MAX_SCRIPT_WALL_TIME,
        None,
    );
    assert!(result.inputs.is_empty());
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.contains("JavaScript failed")),
        "expected recursion-limit warning, got {:?}",
        result.warnings
    );

    // 4. Memory bombs (string doubling, repeat(2**30), giant array) fail cleanly without crashing parent.
    let result = js_native::run_javascript_in_child(
        player_exe(),
        "let s = 'a'; for (let i = 0; i < 40; i++) s += s;",
        &kinds,
        &values,
        js_native::MAX_SCRIPT_WALL_TIME,
        None,
    );
    assert!(result.inputs.is_empty());
    assert!(
        !result.warnings.is_empty(),
        "expected warning for string doubling bomb"
    );

    let result = js_native::run_javascript_in_child(
        player_exe(),
        "const a = 'a'.repeat(Math.pow(2, 30));",
        &kinds,
        &values,
        js_native::MAX_SCRIPT_WALL_TIME,
        None,
    );
    assert!(result.inputs.is_empty());
    assert!(
        !result.warnings.is_empty(),
        "expected warning for repeat(2**30)"
    );

    let result = js_native::run_javascript_in_child(
        player_exe(),
        "const arr = new Array(1e8).fill(1);",
        &kinds,
        &values,
        js_native::MAX_SCRIPT_WALL_TIME,
        None,
    );
    assert!(result.inputs.is_empty());
    assert!(
        !result.warnings.is_empty(),
        "expected warning for giant array allocation"
    );
}

#[test]
fn m100_s17e_child_process_enforces_one_mib_reply_cap() {
    let mut kinds = HashMap::new();
    kinds.insert("note".to_owned(), ValueKind::Text);
    let mut values = HashMap::new();
    values.insert("note".to_owned(), Value::Text(String::new()));

    // Emit > 1 MiB of serialized SetVariable inputs so the parent drops the reply.
    let code = "const chunk = 'x'.repeat(200000); \
                for (let i = 0; i < 8; i++) CourseCraft.setVar('note', chunk);";
    let result = js_native::run_javascript_in_child(
        player_exe(),
        code,
        &kinds,
        &values,
        js_native::MAX_SCRIPT_WALL_TIME,
        None,
    );
    assert!(result.inputs.is_empty());
    assert_eq!(
        result.warnings,
        vec!["JavaScript output exceeded 1 MiB limit; ignored".to_owned()]
    );
}

#[test]
fn m100_s17e_child_process_enforces_turn_deadline() {
    let kinds = HashMap::new();
    let values = HashMap::new();

    // Already-expired turn deadline returns immediately without running the script.
    let expired = Instant::now()
        .checked_sub(Duration::from_millis(10))
        .unwrap_or_else(Instant::now);
    let start = Instant::now();
    let result = js_native::run_javascript_in_child(
        player_exe(),
        "CourseCraft.jump('s2');",
        &kinds,
        &values,
        js_native::MAX_SCRIPT_WALL_TIME,
        Some(expired),
    );
    // Hang guard only: empty inputs below prove nothing was spawned or run.
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(result.inputs.is_empty());
    assert_eq!(result.warnings, vec!["The script took too long".to_owned()]);

    // Zero per-script timeout returns immediately without spawning.
    let start = Instant::now();
    let result = js_native::run_javascript_in_child(
        player_exe(),
        "CourseCraft.jump('s2');",
        &kinds,
        &values,
        Duration::ZERO,
        None,
    );
    // Hang guard only: empty inputs below prove nothing was spawned or run.
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(result.inputs.is_empty());
    assert_eq!(result.warnings, vec!["The script took too long".to_owned()]);

    // A short turn_deadline caps a slow script even when per_script_timeout is
    // wide (10 s). The 5 s bound leaves ample room for slow CI child startup
    // while still decisively failing if turn_deadline is ignored (which lets
    // the script run to the 10 s per-script timeout).
    let start = Instant::now();
    let result = js_native::run_javascript_in_child(
        player_exe(),
        "const s = 'a'.repeat(100000); for (let i = 0; i < 400000; i++) { s.indexOf('b'); }",
        &kinds,
        &values,
        Duration::from_secs(10),
        Some(Instant::now() + Duration::from_millis(100)),
    );
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "expected turn_deadline to stop script well before 10 s per_script_timeout, took {:?}",
        start.elapsed()
    );
    assert!(result.inputs.is_empty());
    assert_eq!(result.warnings, vec!["The script took too long".to_owned()]);
}
