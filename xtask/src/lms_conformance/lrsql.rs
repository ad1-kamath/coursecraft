//! Stage `lrsql`: play each xAPI package against lrsql, an independent xAPI
//! LRS, then read the statements back and compare them with an in-process run
//! against the strict LRS.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use coursecraft_course::Course;
use coursecraft_lms::strict_adapters::StrictLrsAdapter;
use coursecraft_lms::{Flavor, LaunchParams, Tick, XapiBridge};
use coursecraft_logic::{Input, Player};
use coursecraft_strict_lms::{LaunchSpec, StrictLrs};
use serde_json::{Value, json};

use super::webdriver::Session;
use super::{Outcome, Run, Scenario, driver};

const KEY: &str = "conformance-key";
const SECRET: &str = "conformance-secret";
/// The LRS as the browser container sees it.
const ENDPOINT_IN_NET: &str = "http://lrs:8080/xapi";
/// Most statement pages read back from the LRS.
const MAX_PAGES: usize = 50;
/// The State document the player keeps its progress in.
const PROGRESS: &str = "coursecraft.progress";

fn auth() -> String {
    format!("Basic {}", base64(format!("{KEY}:{SECRET}").as_bytes()))
}

fn actor() -> Value {
    json!({
        "objectType": "Agent",
        "name": "Conformance Learner",
        "mbox": "mailto:learner@example.invalid",
    })
}

/// A registration id unique to this run, so statements from earlier runs
/// against a kept LRS never mix in.
fn registration(scenario: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in scenario.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    let low = (nanos as u64) ^ hash;
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        (low >> 32) as u32,
        (low >> 16) & 0xffff,
        low & 0x0fff,
        (hash >> 4) & 0x0fff,
        hash & 0xffff_ffff_ffff
    )
}

fn launch_query(endpoint: &str, auth: &str, registration: &str, activity: &str) -> String {
    let pairs = [
        ("endpoint", endpoint.to_owned()),
        ("auth", auth.to_owned()),
        ("actor", actor().to_string()),
        ("registration", registration.to_owned()),
        ("activity_id", activity.to_owned()),
    ];
    pairs
        .iter()
        .map(|(k, v)| format!("{k}={}", encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Play `scenario` as an xAPI package against lrsql.
pub fn run(run: &Run, session: &Session, scenario: &Scenario, lrs_from_host: &str) -> Outcome {
    let mut outcome = Outcome::new("lrsql", scenario, "xapi");
    let registration = registration(&scenario.name);
    let activity = format!("urn:coursecraft:conformance:{}", scenario.course_key);
    let launch_query = launch_query(ENDPOINT_IN_NET, &auth(), &registration, &activity);
    let expected = expected(scenario, &registration, &activity);
    outcome.compared = expected.statements.len();
    outcome.check(
        "strict LRS accepted the in-process run",
        expected.violations.clone(),
    );
    if let Err(err) = play(run, session, scenario, &launch_query) {
        outcome.fail("play", err);
        for line in session.console().into_iter().rev().take(20).rev() {
            outcome.note(format!("console {line}"));
        }
        return outcome;
    }
    match read_back(lrs_from_host, &registration) {
        Ok(stored) => {
            let path = run
                .out
                .join(format!("{}-xapi-lrsql.statements.json", scenario.name));
            let _ = std::fs::write(&path, Value::Array(stored.clone()).to_string());
            let want: Vec<String> = expected.statements.iter().map(signature).collect();
            let got: Vec<String> = stored.iter().map(signature).collect();
            outcome.check("statements stored by lrsql", compare(&want, &got));
        }
        Err(err) => outcome.fail("read back", err),
    }
    match read_state(lrs_from_host, &registration, &activity) {
        Ok(saved) => outcome.check(
            "progress State document saved",
            compare_progress(expected.progress.as_ref(), saved.as_ref()),
        ),
        Err(err) => outcome.fail("read the State document", err),
    }
    if !outcome.passed() {
        for line in session
            .console()
            .into_iter()
            .filter(|l| l.starts_with("SEVERE"))
            .take(20)
        {
            outcome.note(format!("console {line}"));
        }
    }
    outcome
}

fn play(
    run: &Run,
    session: &Session,
    scenario: &Scenario,
    launch_query: &str,
) -> Result<(), String> {
    let url = format!(
        "{}/packages/{}/index.html?{launch_query}",
        run.harness_in_net,
        scenario.package("xapi")
    );
    for (i, inputs) in scenario.launches.iter().enumerate() {
        session.navigate(&url)?;
        driver::play(session, inputs).map_err(|e| {
            format!(
                "launch {}: {e} (slide {:?})",
                i + 1,
                driver::current_slide(session)
            )
        })?;
        // Let queued statements go out, then leave the page so the player
        // sends its last statements on `pagehide`.
        std::thread::sleep(Duration::from_millis(1500));
        session.navigate("about:blank")?;
        std::thread::sleep(Duration::from_millis(1500));
    }
    Ok(())
}

/// The in-process expectation.
struct Expected {
    statements: Vec<Value>,
    violations: Vec<String>,
    /// The `coursecraft.progress` State document left at the end.
    progress: Option<Value>,
}

fn expected(scenario: &Scenario, registration: &str, activity: &str) -> Expected {
    let shared = Rc::new(RefCell::new(StrictLrs::new()));
    let seq = Rc::new(Cell::new(0));
    for (i, inputs) in scenario.parsed.iter().enumerate() {
        // The strict LRS tells sessions apart by their credentials, as an
        // LMS that hands out one token per launch would; lrsql gets the same
        // statements under one key.
        let token = format!("Basic launch-{}", i + 1);
        shared.borrow_mut().register_launch(
            LaunchSpec {
                flavor: coursecraft_strict_lms::Flavor::Xapi,
                activity_id: activity.to_owned(),
                actor: actor(),
                registration: Some(registration.to_owned()),
                launch_mode: "Normal".to_owned(),
                mastery_score: None,
                session_id: format!("{registration}-{}", i + 1),
                grouping_ids: Vec::new(),
                fetch_id: None,
                auth_token: Some(token.clone()),
            },
            None,
        );
        let query = launch_query(ENDPOINT_IN_NET, &token, registration, activity);
        let Ok(params) = LaunchParams::parse(&query, Flavor::Xapi) else {
            return Expected {
                statements: Vec::new(),
                violations: vec!["the launch query does not parse".to_owned()],
                progress: None,
            };
        };
        let mut api = StrictLrsAdapter::from_shared(Rc::clone(&shared), Rc::clone(&seq));
        play_in_process(&scenario.course, &params, inputs, &mut api);
    }
    let lrs = shared.borrow();
    let progress = lrs
        .get_state(PROGRESS, activity, &actor(), Some(registration))
        .and_then(|body| serde_json::from_slice(body).ok());
    Expected {
        progress,
        statements: lrs.statements().to_vec(),
        violations: lrs
            .violations()
            .iter()
            .map(|v| format!("{}: {}", v.rule, v.message))
            .collect(),
    }
}

fn play_in_process(
    course: &Course,
    params: &LaunchParams,
    inputs: &[Input],
    api: &mut StrictLrsAdapter,
) {
    let mut bridge = XapiBridge::new(params.clone(), Flavor::Xapi, course);
    bridge.start(api);
    let mut now = 0u64;
    let mut plan = None;
    for _ in 0..100 {
        let Tick { plan: ready, .. } = bridge.tick(api, course, now);
        now += 100;
        if ready.is_some() {
            plan = ready;
            break;
        }
    }
    let resume = plan.and_then(|plan| plan.resume);
    let player = resume.and_then(|state| Player::resume(course, state).ok());
    let Some(mut player) = player.or_else(|| Player::with_draw_seed(course, 0).ok()) else {
        return;
    };
    for input in inputs {
        let effects = player.handle(input);
        if let Input::Tick { ms } = input {
            now = now.saturating_add(u64::from(*ms));
        }
        now = now.saturating_add(100);
        let _ = bridge.after_input(api, course, player.state(), &effects, now, now);
    }
    for _ in 0..100 {
        let _ = bridge.tick(api, course, now);
        now += 50;
        if !bridge.is_busy() {
            break;
        }
    }
    let _ = bridge.finish_session(api, course, Some(player.state()), now);
}

/// Read every statement of `registration` back, oldest first.
fn read_back(lrs: &str, registration: &str) -> Result<Vec<Value>, String> {
    let agent: ureq::Agent = ureq::config::Config::builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let mut url =
        format!("{lrs}/xapi/statements?registration={registration}&ascending=true&limit=200");
    let mut out = Vec::new();
    for _ in 0..MAX_PAGES {
        let mut response = agent
            .get(&url)
            .header("Authorization", auth())
            .header("X-Experience-API-Version", "1.0.3")
            .call()
            .map_err(|e| format!("lrsql: {e}"))?;
        let status = response.status();
        let text = response
            .body_mut()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| format!("lrsql: {e}"))?;
        if !status.is_success() {
            return Err(format!("lrsql answered {status}: {text}"));
        }
        let body: Value = serde_json::from_str(&text).map_err(|e| format!("lrsql: {e}"))?;
        if let Some(statements) = body.get("statements").and_then(Value::as_array) {
            out.extend(statements.iter().cloned());
        }
        match body.get("more").and_then(Value::as_str) {
            Some(more) if !more.is_empty() => url = format!("{lrs}{more}"),
            _ => return Ok(out),
        }
    }
    Ok(out)
}

/// Read the player's progress State document back (`None` when absent).
fn read_state(lrs: &str, registration: &str, activity: &str) -> Result<Option<Value>, String> {
    let agent: ureq::Agent = ureq::config::Config::builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let url = format!(
        "{lrs}/xapi/activities/state?stateId={PROGRESS}&activityId={}&agent={}&registration={registration}",
        encode(activity),
        encode(&actor().to_string()),
    );
    let mut response = agent
        .get(&url)
        .header("Authorization", auth())
        .header("X-Experience-API-Version", "1.0.3")
        .call()
        .map_err(|e| format!("lrsql: {e}"))?;
    let status = response.status();
    if status.as_u16() == 404 {
        return Ok(None);
    }
    let text = response
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("lrsql: {e}"))?;
    if !status.is_success() {
        return Err(format!("lrsql answered {status}: {text}"));
    }
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| format!("lrsql State document: {e}"))
}

/// The saved flags must match; the saved suspend data must be there when
/// the in-process run left some (its bytes hold timeline positions).
fn compare_progress(want: Option<&Value>, got: Option<&Value>) -> Vec<String> {
    match (want, got) {
        (None, None) => Vec::new(),
        (Some(_), None) => vec!["not saved".to_owned()],
        (None, Some(got)) => vec![format!("unexpected document {got}")],
        (Some(want), Some(got)) => {
            let mut findings = Vec::new();
            for flag in ["completed", "passed"] {
                if want.get(flag) != got.get(flag) {
                    findings.push(format!(
                        "{flag}: expected {}, saved {}",
                        want.get(flag).unwrap_or(&Value::Null),
                        got.get(flag).unwrap_or(&Value::Null)
                    ));
                }
            }
            let has_suspend = |v: &Value| {
                v.get("suspend")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty())
            };
            if has_suspend(want) != has_suspend(got) {
                findings.push(format!(
                    "suspend: expected {}, saved {}",
                    if has_suspend(want) { "some" } else { "none" },
                    if has_suspend(got) { "some" } else { "none" }
                ));
            }
            findings
        }
    }
}

/// What a statement says, without ids and times.
fn signature(statement: &Value) -> String {
    let text = |v: Option<&Value>| match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => "-".to_owned(),
        Some(other) => other.to_string(),
    };
    let result = statement.get("result");
    let field = |name: &str| text(result.and_then(|r| r.get(name)));
    let scaled = text(
        result
            .and_then(|r| r.get("score"))
            .and_then(|s| s.get("scaled")),
    );
    format!(
        "{} {} success={} completion={} scaled={} response={}",
        text(statement.get("verb").and_then(|v| v.get("id"))),
        text(statement.get("object").and_then(|o| o.get("id"))),
        field("success"),
        field("completion"),
        scaled,
        field("response"),
    )
}

/// Compare as multisets; order inside a batch is not part of the contract.
fn compare(want: &[String], got: &[String]) -> Vec<String> {
    let mut remaining: Vec<&String> = got.iter().collect();
    let mut findings = Vec::new();
    for statement in want {
        if let Some(pos) = remaining.iter().position(|g| *g == statement) {
            remaining.remove(pos);
        } else {
            findings.push(format!("missing: {statement}"));
        }
    }
    findings.extend(remaining.iter().map(|g| format!("unexpected: {g}")));
    findings
}

fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk.first().copied().unwrap_or(0),
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                let index = ((n >> (18 - 6 * i)) & 63) as usize;
                out.push(char::from(TABLE.get(index).copied().unwrap_or(b'A')));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(
            base64(b"conformance-key:conformance-secret"),
            "Y29uZm9ybWFuY2Uta2V5OmNvbmZvcm1hbmNlLXNlY3JldA=="
        );
        assert_eq!(base64(b"ab"), "YWI=");
    }

    #[test]
    fn compare_reports_missing_and_extra() {
        let want = vec!["a".to_owned(), "b".to_owned()];
        let got = vec!["b".to_owned(), "c".to_owned()];
        assert_eq!(compare(&want, &got), vec!["missing: a", "unexpected: c"]);
    }
}
