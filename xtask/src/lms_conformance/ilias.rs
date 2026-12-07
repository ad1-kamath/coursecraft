//! Stage `ilias`: add each SCORM package to a real ILIAS 10 as a learning
//! module, play it as a learner, then read what ILIAS stored from its database
//! and compare it with the in-process run.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};

use super::checks;
use super::webdriver::Session;
use super::{Compose, Outcome, Run, Scenario, driver};

/// ILIAS as the browser container sees it.
const ILIAS: &str = "http://ilias";
const LEARNER: &str = "learner";
const LEARNER_PASSWORD: &str = "Learner#12345";
/// The account Apache runs as in the ILIAS image.
const WEB_USER: &str = "www-data";

const LOGIN: &str = "document.querySelector('input[name$=\"input_4\"]').value = arguments[0]; \
    const password = document.querySelector('input[type=password]'); \
    password.value = arguments[1]; password.form.submit(); return true;";
const LOGGED_IN: &str = "return !location.pathname.endsWith('login.php') \
    && document.readyState === 'complete';";

/// Wait for ILIAS's first-run setup to finish.
pub fn wait_ready(port: u16) -> Result<(), String> {
    super::wait_http(
        &format!("http://127.0.0.1:{port}/login.php"),
        Duration::from_secs(900),
        "ILIAS",
    )
}

/// Play `scenario` as `standard` on ILIAS.
pub fn run(
    run: &Run,
    session: &Session,
    compose: &Compose,
    scenario: &Scenario,
    standard: &str,
) -> Outcome {
    let mut outcome = Outcome::new("ilias", scenario, standard);
    let expected = scenario.expected(standard);
    outcome.compared = expected.writes.len();
    let sub_type = if standard == "scorm2004" {
        "scorm2004"
    } else {
        "scorm"
    };
    let module = match add_module(compose, scenario, standard, sub_type) {
        Ok(module) => module,
        Err(err) => {
            outcome.fail("add the learning module", err);
            return outcome;
        }
    };
    if let Err(err) = play(session, scenario, module.ref_id) {
        outcome.fail("play", err);
        let shot = run
            .out
            .join(format!("{}-{standard}-ilias.png", scenario.name));
        if session.top_frame().is_ok() && session.screenshot(&shot).is_ok() {
            outcome.note(format!("screenshot: {}", shot.display()));
        }
        return outcome;
    }
    match results(compose, module.obj_id, sub_type) {
        Ok(stored) => {
            let path = run
                .out
                .join(format!("{}-{standard}-ilias.stored.json", scenario.name));
            let _ = std::fs::write(&path, stored.to_string());
            let values = stored_values(&stored);
            let mut findings = Vec::new();
            let mut known = Vec::new();
            let patterns_kept = standard != "scorm2004" || {
                let lost = patterns_lost(&expected, &values);
                let kept = lost.is_empty();
                outcome.check("every correct response pattern stored by ILIAS", lost);
                kept
            };
            for finding in checks::against_stored(&expected, &values, "stored") {
                match known_difference(&expected, &values, &finding, patterns_kept) {
                    Some(why) => known.push(format!("known ILIAS difference: {finding} ({why})")),
                    None => findings.push(finding),
                }
            }
            outcome.check("values stored by ILIAS", findings);
            for note in known {
                outcome.note(note);
            }
        }
        Err(err) => outcome.fail("read ILIAS's tracking data", err),
    }
    outcome
}

struct Module {
    ref_id: u64,
    obj_id: u64,
}

fn add_module(
    compose: &Compose,
    scenario: &Scenario,
    standard: &str,
    sub_type: &str,
) -> Result<Module, String> {
    let package = scenario.package(standard);
    let out = compose.exec(
        "ilias",
        WEB_USER,
        &[
            "php",
            "/conformance/setup.php",
            &format!("/packages/zips/{package}.zip"),
            &format!("{}-{standard}", scenario.name),
            sub_type,
        ],
    )?;
    let line = out.lines().rev().find(|l| l.starts_with('{')).unwrap_or("");
    let value: Value =
        serde_json::from_str(line).map_err(|e| format!("setup.php said {out:?}: {e}"))?;
    let field = |name: &str| {
        value
            .get(name)
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("setup.php: no {name} in {line}"))
    };
    Ok(Module {
        ref_id: field("ref_id")?,
        obj_id: field("obj_id")?,
    })
}

fn play(session: &Session, scenario: &Scenario, ref_id: u64) -> Result<(), String> {
    session.navigate(&format!("{ILIAS}/login.php"))?;
    session.run_script(LOGIN, &[json!(LEARNER), json!(LEARNER_PASSWORD)])?;
    session.wait_for(LOGGED_IN, Duration::from_secs(60), "the learner to log in")?;
    for (i, inputs) in scenario.launches.iter().enumerate() {
        session.navigate(&format!(
            "{ILIAS}/ilias.php?baseClass=ilSAHSPresentationGUI&ref_id={ref_id}"
        ))?;
        driver::enter_player(session)?;
        driver::play(session, inputs).map_err(|e| {
            format!(
                "launch {}: {e} (slide {:?})",
                i + 1,
                driver::current_slide(session)
            )
        })?;
        session.top_frame()?;
        // Leave the way a learner does; the player finishes on `pagehide`.
        session.navigate(&format!("{ILIAS}/ilias.php?baseClass=ilDashboardGUI"))?;
        std::thread::sleep(Duration::from_secs(2));
    }
    Ok(())
}

fn results(compose: &Compose, obj_id: u64, sub_type: &str) -> Result<Value, String> {
    let out = compose.exec(
        "ilias",
        WEB_USER,
        &[
            "php",
            "/conformance/results.php",
            &obj_id.to_string(),
            sub_type,
        ],
    )?;
    let line = out.lines().rev().find(|l| l.starts_with('{')).unwrap_or("");
    serde_json::from_str(line).map_err(|e| format!("results.php said {out:?}: {e}"))
}

/// Why a finding is a known ILIAS 10 SCORM 2004 storage difference rather
/// than a fault of the course, or `None`. Each case was traced to ILIAS's
/// `ilSCORM2004StoreData`, and scorm-again and Moodle store the same calls
/// as sent:
/// - interaction objectives are kept as node objectives;
/// - correct response patterns are filed under the wrong interaction (the
///   patterns themselves are checked as a whole by [`patterns_lost`]);
/// - a true-false response is kept as `1`, or empty for `false`.
fn known_difference(
    expected: &super::oracle::Expected,
    stored: &BTreeMap<String, String>,
    finding: &str,
    patterns_kept: bool,
) -> Option<&'static str> {
    let (key, _) = finding.split_once(':')?;
    if detached_objective(expected, stored, finding) {
        return Some("ILIAS keeps it as a node objective, without its interaction");
    }
    if patterns_kept && key.contains(".correct_responses.") && key.ends_with(".pattern") {
        return Some(
            "ILIAS files correct responses under another interaction; every pattern is stored",
        );
    }
    let want = expected.writes.get(key)?;
    if !key.ends_with(".learner_response") {
        return None;
    }
    match stored.get(key) {
        Some(got) => (boolean(got) == Some(want.as_str()))
            .then_some("ILIAS keeps a true-false response as 1 or 0"),
        // PHP turns `false` into an empty string, which leaves no value.
        None => {
            let kind = key.replace(".learner_response", ".type");
            (want == "false" && stored.get(&kind).map(String::as_str) == Some("true-false"))
                .then_some("ILIAS keeps a false true-false response as an empty value")
        }
    }
}

fn boolean(value: &str) -> Option<&'static str> {
    match value {
        "1" => Some("true"),
        "0" => Some("false"),
        _ => None,
    }
}

/// Correct response patterns the course sent that ILIAS did not keep under
/// any interaction (compared as a multiset; `1` / `0` read as `true` / `false`).
fn patterns_lost(
    expected: &super::oracle::Expected,
    stored: &BTreeMap<String, String>,
) -> Vec<String> {
    let is_pattern = |k: &str| k.contains(".correct_responses.") && k.ends_with(".pattern");
    let normal = |v: &str| boolean(v).map_or_else(|| v.to_owned(), str::to_owned);
    let mut remaining: Vec<String> = stored
        .iter()
        .filter(|(k, _)| is_pattern(k))
        .map(|(_, v)| normal(v))
        .collect();
    let mut lost = Vec::new();
    for (key, want) in expected.writes.iter().filter(|(k, _)| is_pattern(k)) {
        let want = normal(want);
        match remaining.iter().position(|got| *got == want) {
            Some(pos) => {
                remaining.remove(pos);
            }
            None => lost.push(format!("{key}: {want:?} not stored under any interaction")),
        }
    }
    lost
}

/// ILIAS stores `cmi.interactions.n.objectives.m.id` in its objectives table
/// with no interaction id, so the value survives as a node objective. A
/// finding about one is known when that value is among the node objectives.
fn detached_objective(
    expected: &super::oracle::Expected,
    stored: &BTreeMap<String, String>,
    finding: &str,
) -> bool {
    let Some((key, _)) = finding.split_once(':') else {
        return false;
    };
    let is_interaction_objective = key.starts_with("cmi.interactions.")
        && key.contains(".objectives.")
        && key.ends_with(".id");
    let Some(want) = expected.writes.get(key) else {
        return false;
    };
    is_interaction_objective
        && stored
            .iter()
            .any(|(k, v)| k.starts_with("cmi.objectives.") && k.ends_with(".id") && v == want)
}

fn stored_values(stored: &Value) -> BTreeMap<String, String> {
    stored
        .get("values")
        .and_then(Value::as_object)
        .map(|values| {
            values
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        v.as_str().map_or_else(|| v.to_string(), str::to_owned),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}
