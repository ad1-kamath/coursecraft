use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use coursecraft_course::{Value, ValueKind};
use coursecraft_logic::Input;

fn player_exe() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_coursecraft-player"))
}

fn run_in_child(
    code: &str,
    kinds: HashMap<String, ValueKind>,
    values: HashMap<String, Value>,
    timeout: Duration,
) -> (Vec<Input>, Vec<String>) {
    let payload = serde_json::to_vec(&serde_json::json!({
        "code": code,
        "kinds": kinds,
        "values": values,
    }))
    .expect("encode request");

    let mut child = Command::new(player_exe())
        .arg("--run-script")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn player --run-script");

    let mut stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.take(1024 * 1024 + 1).read_to_end(&mut buf);
        buf
    });
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&payload);
        let _ = stdin.flush();
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait().expect("try_wait") {
            Some(status) => break Ok(status),
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break Err("The script took too long".to_owned());
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    let _ = writer.join();
    let bytes = reader.join().unwrap_or_default();

    match status {
        Err(msg) => (Vec::new(), vec![msg]),
        Ok(st) => {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                let inputs = val
                    .get("inputs")
                    .cloned()
                    .and_then(|v| serde_json::from_value(v).ok())
                    .unwrap_or_default();
                let warnings = val
                    .get("warnings")
                    .cloned()
                    .and_then(|v| serde_json::from_value(v).ok())
                    .unwrap_or_default();
                (inputs, warnings)
            } else {
                (Vec::new(), vec![format!("child exited ({st})")])
            }
        }
    }
}

#[test]
fn m100_s17e_desktop_js_limits_stop_infinite_loop_recursion_time_and_memory() {
    let mut kinds = HashMap::new();
    kinds.insert("x".to_owned(), ValueKind::Number);
    let mut values = HashMap::new();
    values.insert("x".to_owned(), Value::Number(1.0));

    // 1. Infinite loop stops cleanly via boa loop limit or 1s child timeout.
    let start = Instant::now();
    let (inputs, warnings) = run_in_child(
        "while (true) {}",
        kinds.clone(),
        values.clone(),
        Duration::from_secs(1),
    );
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(inputs.is_empty());
    assert!(!warnings.is_empty(), "expected warning for infinite loop");

    // 2. Heavy built-in calls exceeding timeout are killed by parent with "The script took too long".
    let (inputs, warnings) = run_in_child(
        "for (let i = 0; i < 200; i++) { 'a'.repeat(200000).split('').sort(); }",
        kinds.clone(),
        values.clone(),
        Duration::from_millis(50),
    );
    assert!(inputs.is_empty());
    assert_eq!(warnings, vec!["The script took too long".to_owned()]);

    // 3. Infinite recursion stops cleanly (no stack overflow crash).
    let (inputs, warnings) = run_in_child(
        "function f() { return f(); } f();",
        kinds.clone(),
        values.clone(),
        Duration::from_secs(1),
    );
    assert!(inputs.is_empty());
    assert!(!warnings.is_empty(), "expected warning for recursion");

    // 4. Memory bomb ("a".repeat(2 ** 30) and doubling loop) fails cleanly without crashing parent.
    let (inputs, warnings) = run_in_child(
        "let s = 'a'; for (let i = 0; i < 40; i++) s += s;",
        kinds.clone(),
        values.clone(),
        Duration::from_secs(1),
    );
    assert!(inputs.is_empty());
    assert!(
        !warnings.is_empty(),
        "expected warning for string doubling bomb"
    );

    let (inputs, warnings) = run_in_child(
        "const a = 'a'.repeat(Math.pow(2, 30));",
        kinds,
        values,
        Duration::from_secs(1),
    );
    assert!(inputs.is_empty());
    assert!(!warnings.is_empty(), "expected warning for repeat(2**30)");
}
