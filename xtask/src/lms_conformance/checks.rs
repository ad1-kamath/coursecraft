//! Comparisons shared by every stage: what the course sent, what the runtime
//! or LMS accepted and stored, against the in-process expectation.

use std::collections::BTreeMap;

use serde_json::Value;

use super::oracle::{Expected, timing_dependent};

/// One API call the course made, as a host page recorded it.
#[derive(Debug, Clone)]
pub struct Call {
    pub launch: u64,
    pub method: String,
    pub args: Vec<String>,
    pub result: String,
    pub error: String,
}

impl Call {
    /// Read the JSON list a host page returns.
    pub fn list(value: &Value) -> Vec<Self> {
        let text = value.as_str().unwrap_or("[]");
        let parsed: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        parsed
            .as_array()
            .map(|calls| calls.iter().map(Self::from_json).collect())
            .unwrap_or_default()
    }

    fn from_json(call: &Value) -> Self {
        let text = |key: &str| {
            call.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Self {
            launch: call.get("launch").and_then(Value::as_u64).unwrap_or(0),
            method: text("method"),
            args: call
                .get("args")
                .and_then(Value::as_array)
                .map(|args| {
                    args.iter()
                        .map(|a| a.as_str().unwrap_or_default().to_owned())
                        .collect()
                })
                .unwrap_or_default(),
            result: text("result"),
            error: text("error"),
        }
    }

    fn is_set(&self) -> bool {
        self.method == "LMSSetValue" || self.method == "SetValue"
    }
}

/// Every problem found, one line each. Empty means the check passed.
pub type Findings = Vec<String>;

/// Calls the runtime refused. `GetValue` errors are left out: reading an
/// element that was never set is how a course asks whether it is resuming.
pub fn refused(calls: &[Call]) -> Findings {
    calls
        .iter()
        .filter(|call| !call.method.ends_with("GetValue") && call.error != "0")
        .map(|call| {
            format!(
                "launch {}: {}({}) returned {} with error {}",
                call.launch,
                call.method,
                call.args.join(", "),
                call.result,
                call.error
            )
        })
        .collect()
}

/// Each launch must start and end its session exactly once.
pub fn lifecycle(calls: &[Call], launches: u64) -> Findings {
    let mut findings = Vec::new();
    for launch in 1..=launches {
        let count = |names: [&str; 2]| {
            calls
                .iter()
                .filter(|c| c.launch == launch && names.contains(&c.method.as_str()))
                .count()
        };
        let starts = count(["LMSInitialize", "Initialize"]);
        let ends = count(["LMSFinish", "Terminate"]);
        if starts != 1 {
            findings.push(format!("launch {launch}: initialized {starts} times"));
        }
        if ends != 1 {
            findings.push(format!("launch {launch}: finished {ends} times"));
        }
    }
    findings
}

/// The last value the course wrote to each element.
pub fn sent(calls: &[Call]) -> BTreeMap<String, String> {
    let mut writes = BTreeMap::new();
    for call in calls.iter().filter(|c| c.is_set() && c.result == "true") {
        if let [key, value, ..] = call.args.as_slice() {
            writes.insert(key.clone(), value.clone());
        }
    }
    writes
}

/// Compare `actual` element values with the expectation. `what` names the
/// side being checked ("sent", "stored").
pub fn against(expected: &Expected, actual: &BTreeMap<String, String>, what: &str) -> Findings {
    let mut findings: Findings = expected
        .violations
        .iter()
        .map(|v| format!("strict engine: {v}"))
        .collect();
    for (key, want) in &expected.writes {
        match actual.get(key) {
            None => findings.push(format!("{key}: expected {want:?}, not {what}")),
            Some(got) if timing_dependent(key) => {
                if got.is_empty() && !want.is_empty() {
                    findings.push(format!("{key}: {what} empty"));
                }
            }
            Some(got) if same(want, got) => {}
            Some(got) => findings.push(format!("{key}: expected {want:?}, {what} {got:?}")),
        }
    }
    findings
}

/// Equal as text, or as numbers ("10" and "10.0").
pub fn same(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() < 1e-6,
        _ => false,
    }
}

/// Flatten a nested data model into dotted element names
/// (`{"cmi": {"core": {"lesson_status": "passed"}}}` → `cmi.core.lesson_status`).
pub fn flatten(value: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let root = match value.get("cmi") {
        Some(cmi) => cmi,
        None => value,
    };
    walk(root, "cmi", &mut out, 0);
    out
}

fn walk(value: &Value, path: &str, out: &mut BTreeMap<String, String>, depth: usize) {
    if depth > 16 || out.len() > 100_000 {
        return;
    }
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if key.starts_with('_') && key != "_count" {
                    continue;
                }
                walk(child, &format!("{path}.{key}"), out, depth + 1);
            }
        }
        Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                walk(child, &format!("{path}.{i}"), out, depth + 1);
            }
        }
        Value::String(s) => {
            out.insert(path.to_owned(), s.clone());
        }
        Value::Number(n) => {
            out.insert(path.to_owned(), n.to_string());
        }
        Value::Bool(b) => {
            out.insert(path.to_owned(), b.to_string());
        }
        Value::Null => {}
    }
}

/// Compare what an LMS stored with the expectation. An LMS folds each
/// session's `session_time` into `total_time`, so `session_time` is not
/// looked for; `total_time` must be there instead when a session time was sent.
pub fn against_stored(
    expected: &Expected,
    stored: &BTreeMap<String, String>,
    what: &str,
) -> Findings {
    let mut trimmed = Expected::default();
    trimmed.violations.clone_from(&expected.violations);
    let mut sent_session_time = false;
    for (key, value) in &expected.writes {
        // An LMS keeps no row for an empty value (a normal `exit` is "").
        if value.is_empty() && !stored.contains_key(key) {
            continue;
        }
        if key.ends_with("session_time") {
            sent_session_time = true;
        } else {
            trimmed.writes.insert(key.clone(), value.clone());
        }
    }
    let mut findings = against(&trimmed, stored, what);
    if sent_session_time && !stored.keys().any(|k| k.ends_with("total_time")) {
        findings.push(format!(
            "total_time: not {what} although session_time was sent"
        ));
    }
    findings
}
