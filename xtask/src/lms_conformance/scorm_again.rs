//! Stage `scorm-again`: play each SCORM package inside the harness page,
//! where scorm-again (an independent SCORM 1.2 / 2004 runtime) is the LMS.

use std::time::Duration;

use serde_json::{Value, json};

use super::checks::{self, Call};
use super::webdriver::Session;
use super::{Outcome, Run, Scenario, driver};

const START: &str = "return window.__conformance.start(arguments[0], arguments[1], arguments[2]);";
const UNLOAD: &str = "return window.__conformance.unload();";
const CALLS: &str = "return window.__conformance.calls();";
const CMI: &str = "return window.__conformance.cmi();";
const HARNESS_READY: &str = "return typeof window.__conformance === 'object' \
    && typeof window.Scorm12API === 'function';";

/// Play `scenario` as `standard` ("scorm12" or "scorm2004").
pub fn run(run: &Run, session: &Session, scenario: &Scenario, standard: &str) -> Outcome {
    let mut outcome = Outcome::new("scorm-again", scenario, standard);
    match play(run, session, scenario, standard) {
        Ok((calls, cmi, raw_calls)) => {
            let stem = run
                .out
                .join(format!("{}-{standard}-scorm-again", scenario.name));
            let _ = std::fs::write(stem.with_extension("calls.json"), raw_calls);
            let _ = std::fs::write(stem.with_extension("stored.json"), cmi.to_string());
            let expected = scenario.expected(standard);
            let launches = scenario.launches.len() as u64;
            outcome.compared = expected.writes.len();
            if expected.writes.is_empty() {
                outcome.fail("expectation", "the in-process run wrote nothing".to_owned());
            }
            outcome.check("runtime accepted every call", checks::refused(&calls));
            outcome.check(
                "one session per launch",
                checks::lifecycle(&calls, launches),
            );
            outcome.check(
                "values sent match the in-process run",
                checks::against(&expected, &checks::sent(&calls), "sent"),
            );
            let stored = checks::flatten(&cmi);
            outcome.check(
                "values stored by scorm-again",
                checks::against(&expected, &stored, "stored"),
            );
        }
        Err(err) => {
            outcome.fail("play", err);
            let shot = run
                .out
                .join(format!("{}-{standard}-scorm-again.png", scenario.name));
            if session.top_frame().is_ok() && session.screenshot(&shot).is_ok() {
                outcome.note(format!("screenshot: {}", shot.display()));
            }
            for line in session.console().into_iter().rev().take(20).rev() {
                outcome.note(format!("console {line}"));
            }
        }
    }
    outcome
}

fn play(
    run: &Run,
    session: &Session,
    scenario: &Scenario,
    standard: &str,
) -> Result<(Vec<Call>, Value, String), String> {
    session.navigate(&format!("{}/index.html", run.harness_in_net))?;
    session.wait_for(HARNESS_READY, Duration::from_secs(20), "the harness page")?;
    let launch_url = format!("packages/{}/index.html", scenario.package(standard));
    let mut previous = String::new();
    for (i, inputs) in scenario.launches.iter().enumerate() {
        session.top_frame()?;
        session.run_script(
            START,
            &[json!(standard), json!(launch_url), json!(previous)],
        )?;
        driver::enter_player(session)?;
        driver::play(session, inputs).map_err(|e| {
            format!(
                "launch {}: {e} (slide {:?})",
                i + 1,
                driver::current_slide(session)
            )
        })?;
        session.top_frame()?;
        session.run_script(UNLOAD, &[])?;
        let finished = format!(
            "return JSON.parse(window.__conformance.calls()).some(c => c.launch === {} && \
             (c.method === 'LMSFinish' || c.method === 'Terminate'));",
            i + 1
        );
        session.wait_for(&finished, Duration::from_secs(10), "the course to finish")?;
        let cmi = session.run_script(CMI, &[])?;
        cmi.as_str().unwrap_or("null").clone_into(&mut previous);
    }
    let raw = session.run_script(CALLS, &[])?;
    let calls = Call::list(&raw);
    let stored = serde_json::from_str(&previous).unwrap_or(Value::Null);
    Ok((calls, stored, raw.as_str().unwrap_or("[]").to_owned()))
}
