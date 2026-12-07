//! The expected result of a scenario: the same inputs played in process
//! through `coursecraft-logic`, the LMS bridge and the strict LMS engines.
//!
//! What the strict engine was asked to store is what an independent runtime
//! or a real LMS must end up storing too, apart from times.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use coursecraft_course::Course;
use coursecraft_lms::strict_adapters::{StrictScorm12Adapter, StrictScorm2004Adapter};
use coursecraft_lms::{CmiApi, LmsBridge, Standard, StartPlan};
use coursecraft_logic::{Input, Player};
use coursecraft_strict_lms::{CallRecord, StrictScorm12, StrictScorm2004};

/// What a SCORM scenario should leave in the LMS.
#[derive(Debug, Default)]
pub struct Expected {
    /// The last value written to each data model element, over every launch.
    pub writes: BTreeMap<String, String>,
    /// Strict engine violations (each one fails the scenario).
    pub violations: Vec<String>,
}

/// Play `launches` (one input list per launch) for `standard`.
pub fn scorm(course: &Course, launches: &[Vec<Input>], standard: Standard) -> Expected {
    match standard {
        Standard::Scorm12 => {
            let shared = Rc::new(RefCell::new(StrictScorm12::new()));
            for (i, inputs) in launches.iter().enumerate() {
                if i > 0 {
                    shared.borrow_mut().relaunch();
                }
                let mut api = StrictScorm12Adapter::from_shared(Rc::clone(&shared));
                play(course, inputs, standard, &mut api);
            }
            let lms = shared.borrow();
            summarize(
                lms.calls(),
                lms.violations()
                    .iter()
                    .map(|v| format!("{}: {}", v.rule, v.message)),
            )
        }
        Standard::Scorm2004 => {
            let shared = Rc::new(RefCell::new(StrictScorm2004::new()));
            for (i, inputs) in launches.iter().enumerate() {
                if i > 0 {
                    shared.borrow_mut().relaunch();
                }
                let mut api = StrictScorm2004Adapter::from_shared(Rc::clone(&shared));
                play(course, inputs, standard, &mut api);
            }
            let lms = shared.borrow();
            summarize(
                lms.calls(),
                lms.violations()
                    .iter()
                    .map(|v| format!("{}: {}", v.rule, v.message)),
            )
        }
    }
}

fn play(course: &Course, inputs: &[Input], standard: Standard, api: &mut impl CmiApi) {
    let mut bridge = LmsBridge::for_standard(standard);
    let (plan, _) = bridge.start(api, course);
    let StartPlan { resume, .. } = plan;
    let player = match resume {
        Some(state) => Player::resume(course, state).ok(),
        None => None,
    };
    let Some(mut player) = player.or_else(|| Player::with_draw_seed(course, 0).ok()) else {
        return;
    };
    for input in inputs {
        let effects = player.handle(input);
        let _ = bridge.after_input(api, course, player.state(), &effects, 0);
    }
    let _ = bridge.finish_session(api, 0);
}

fn summarize(calls: &[CallRecord], violations: impl Iterator<Item = String>) -> Expected {
    let mut writes = BTreeMap::new();
    for call in calls {
        if (call.method == "LMSSetValue" || call.method == "SetValue")
            && call.error_code == "0"
            && let [key, value, ..] = call.args.as_slice()
        {
            writes.insert(key.clone(), value.clone());
        }
    }
    Expected {
        writes,
        violations: violations.collect(),
    }
}

/// Elements whose value depends on wall-clock time or on how long a run took:
/// only their presence is compared.
pub fn timing_dependent(key: &str) -> bool {
    let last = key.rsplit('.').next().unwrap_or(key);
    matches!(
        last,
        "session_time" | "total_time" | "latency" | "time" | "timestamp" | "suspend_data"
    )
}
