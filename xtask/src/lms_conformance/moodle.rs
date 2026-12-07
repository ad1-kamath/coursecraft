//! Stage `moodle`: upload each SCORM package to a real Moodle 4.5 as a SCORM
//! activity, play it as an enrolled learner, then read what Moodle stored from
//! its database and compare it with the in-process run.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};

use super::checks;
use super::webdriver::Session;
use super::{Compose, Outcome, Run, Scenario, driver};

/// Moodle as the browser container sees it.
const MOODLE: &str = "http://moodle:8080";
const LEARNER: &str = "learner";
/// The account Apache runs as in the Bitnami image.
const WEB_USER: &str = "daemon";
const LEARNER_PASSWORD: &str = "Learner#12345";

const LOGIN: &str = "document.getElementById('username').value = arguments[0]; \
    document.getElementById('password').value = arguments[1]; \
    document.getElementById('login').submit(); return true;";
const LOGGED_IN: &str = "return document.body && document.body.classList.contains('pagelayout-mydashboard') \
    || !!document.querySelector('.usermenu .userbutton, #user-menu-toggle');";

/// Wait for Moodle's first-run install to finish.
pub fn wait_ready(port: u16) -> Result<(), String> {
    super::wait_http(
        &format!("http://127.0.0.1:{port}/login/index.php"),
        Duration::from_secs(900),
        "Moodle",
    )
}

/// Play `scenario` as `standard` on Moodle.
pub fn run(
    run: &Run,
    session: &Session,
    compose: &Compose,
    scenario: &Scenario,
    standard: &str,
) -> Outcome {
    let mut outcome = Outcome::new("moodle", scenario, standard);
    let expected = scenario.expected(standard);
    outcome.compared = expected.writes.len();
    let activity = match add_activity(compose, scenario, standard) {
        Ok(activity) => activity,
        Err(err) => {
            outcome.fail("add the SCORM activity", err);
            return outcome;
        }
    };
    if let Err(err) = play(session, scenario, activity.cmid) {
        outcome.fail("play", err);
        let shot = run
            .out
            .join(format!("{}-{standard}-moodle.png", scenario.name));
        if session.top_frame().is_ok() && session.screenshot(&shot).is_ok() {
            outcome.note(format!("screenshot: {}", shot.display()));
        }
        return outcome;
    }
    match results(compose, activity.scormid) {
        Ok(stored) => {
            let path = run
                .out
                .join(format!("{}-{standard}-moodle.stored.json", scenario.name));
            let _ = std::fs::write(&path, stored.to_string());
            let values = stored_values(&stored);
            let launches = scenario.launches.len() as u64;
            let attempts = stored.get("attempts").and_then(Value::as_u64).unwrap_or(0);
            outcome.check(
                "one Moodle attempt (resume continues it)",
                if attempts == 1 {
                    Vec::new()
                } else {
                    vec![format!("{attempts} attempts after {launches} launch(es)")]
                },
            );
            outcome.check(
                "values stored by Moodle",
                checks::against_stored(&expected, &values, "stored"),
            );
            if let Some(grade) = stored.get("grade").filter(|g| !g.is_null()) {
                outcome.note(format!("gradebook: {grade}"));
            }
        }
        Err(err) => outcome.fail("read Moodle's tracking data", err),
    }
    outcome
}

struct Activity {
    cmid: u64,
    scormid: u64,
}

fn add_activity(
    compose: &Compose,
    scenario: &Scenario,
    standard: &str,
) -> Result<Activity, String> {
    let package = scenario.package(standard);
    let out = compose.exec(
        "moodle",
        WEB_USER,
        &[
            "php",
            "/conformance/setup.php",
            &format!("--package=/packages/zips/{package}.zip"),
            &format!("--name={}-{standard}", scenario.name),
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
    Ok(Activity {
        cmid: field("cmid")?,
        scormid: field("scormid")?,
    })
}

fn play(session: &Session, scenario: &Scenario, cmid: u64) -> Result<(), String> {
    session.navigate(&format!("{MOODLE}/login/index.php"))?;
    session.run_script(LOGIN, &[json!(LEARNER), json!(LEARNER_PASSWORD)])?;
    session.wait_for(LOGGED_IN, Duration::from_secs(60), "the learner to log in")?;
    for (i, inputs) in scenario.launches.iter().enumerate() {
        session.navigate(&format!("{MOODLE}/mod/scorm/view.php?id={cmid}"))?;
        driver::enter_player(session)?;
        driver::play(session, inputs).map_err(|e| {
            format!(
                "launch {}: {e} (slide {:?})",
                i + 1,
                driver::current_slide(session)
            )
        })?;
        session.top_frame()?;
        // Leave the activity the way a learner does; the player finishes on
        // `pagehide`, then give Moodle a moment to store it.
        session.navigate(&format!("{MOODLE}/my/"))?;
        std::thread::sleep(Duration::from_secs(2));
    }
    Ok(())
}

fn results(compose: &Compose, scormid: u64) -> Result<Value, String> {
    let out = compose.exec(
        "moodle",
        WEB_USER,
        &[
            "php",
            "/conformance/results.php",
            &format!("--scormid={scormid}"),
        ],
    )?;
    let line = out.lines().rev().find(|l| l.starts_with('{')).unwrap_or("");
    serde_json::from_str(line).map_err(|e| format!("results.php said {out:?}: {e}"))
}

/// Moodle's element names, in the dotted form the course wrote them
/// (`cmi.interactions_0.id` → `cmi.interactions.0.id`).
fn stored_values(stored: &Value) -> BTreeMap<String, String> {
    stored
        .get("values")
        .and_then(Value::as_object)
        .map(|values| {
            values
                .iter()
                .map(|(k, v)| {
                    (
                        dotted(k),
                        v.as_str().map_or_else(|| v.to_string(), str::to_owned),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn dotted(key: &str) -> String {
    key.split('.')
        .flat_map(|part| match part.rsplit_once('_') {
            Some((name, index))
                if matches!(name, "interactions" | "objectives" | "correct_responses")
                    && !index.is_empty()
                    && index.bytes().all(|b| b.is_ascii_digit()) =>
            {
                vec![name.to_owned(), index.to_owned()]
            }
            _ => vec![part.to_owned()],
        })
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::dotted;

    #[test]
    fn moodle_names_become_dotted() {
        assert_eq!(dotted("cmi.interactions_0.id"), "cmi.interactions.0.id");
        assert_eq!(
            dotted("cmi.interactions_12.correct_responses_0.pattern"),
            "cmi.interactions.12.correct_responses.0.pattern"
        );
        assert_eq!(dotted("cmi.core.lesson_status"), "cmi.core.lesson_status");
        assert_eq!(dotted("cmi.suspend_data"), "cmi.suspend_data");
    }
}
