use std::collections::BTreeMap;

use coursecraft_course::{CompletionStatus, Course, QuestionKind, Value, VariableDef};
use coursecraft_logic::{
    Answer, Effect, Input, LearnerResponse, Player, PlayerState, encode_suspend,
};

use crate::api::CmiApi;
use crate::bridge::{LOCATION_LIMIT_2004, LmsBridge, SUSPEND_LIMIT, SUSPEND_LIMIT_2004, StartPlan};
use crate::interaction::{InteractionKind, Response, interaction_record, sanitize_identifier};
use crate::time::{format_scaled_score, format_session_time, format_session_time_iso};
use coursecraft_scorm::Standard;

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");
const PASS_INPUTS: &str = include_str!("../../../examples/hello-course/pass.inputs.json");
const SHOWCASE: &str = include_str!("../../../examples/showcase/course.json");

fn hello_course() -> Course {
    Course::from_json(HELLO).expect("valid hello course")
}

fn showcase_course() -> Course {
    Course::from_json(SHOWCASE).expect("valid showcase course")
}

fn answered_state(
    slide: &str,
    response: LearnerResponse,
    attempts: u32,
    correct: bool,
) -> PlayerState {
    let mut state = PlayerState {
        last_response: Some(response),
        ..PlayerState::default()
    };
    state.answers.insert(
        slide.to_string(),
        Answer {
            correct,
            attempts,
            points: 10,
        },
    );
    state
}

fn click(id: &str) -> Input {
    Input::Click {
        object: id.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Initialize,
    GetValue(String),
    SetValue(String, String),
    Commit,
    Finish,
}

#[derive(Debug, Default)]
pub struct FakeApi {
    pub calls: Vec<Call>,
    pub store: BTreeMap<String, String>,
    pub fail_initialize: bool,
    pub fail_set_value: bool,
    pub last_err: String,
}

impl FakeApi {
    pub fn new() -> Self {
        let mut store = BTreeMap::new();
        store.insert("cmi.core.lesson_status".into(), "not attempted".into());
        store.insert("cmi.interactions._count".into(), "0".into());
        Self {
            store,
            last_err: "no error".into(),
            ..Self::default()
        }
    }
}

impl CmiApi for FakeApi {
    fn initialize(&mut self) -> bool {
        self.calls.push(Call::Initialize);
        if self.fail_initialize {
            self.last_err = "101: General Exception".into();
            false
        } else {
            true
        }
    }

    fn get_value(&mut self, key: &str) -> String {
        self.calls.push(Call::GetValue(key.to_string()));
        self.store.get(key).cloned().unwrap_or_default()
    }

    fn set_value(&mut self, key: &str, value: &str) -> bool {
        self.calls
            .push(Call::SetValue(key.to_string(), value.to_string()));
        if self.fail_set_value {
            self.last_err = "401: General Set Failure".into();
            false
        } else {
            self.store.insert(key.to_string(), value.to_string());
            true
        }
    }

    fn commit(&mut self) -> bool {
        self.calls.push(Call::Commit);
        true
    }

    fn finish(&mut self) -> bool {
        self.calls.push(Call::Finish);
        true
    }

    fn last_error(&mut self) -> String {
        self.last_err.clone()
    }
}

fn passed_status_writes(api: &FakeApi) -> usize {
    api.calls
        .iter()
        .filter(|c| **c == Call::SetValue("cmi.core.lesson_status".into(), "passed".into()))
        .count()
}

#[test]
fn fresh_start_sets_incomplete_and_returns_fresh() {
    let course = hello_course();
    let mut api = FakeApi::new();
    assert_eq!(
        api.store.get("cmi.core.lesson_status").map(String::as_str),
        Some("not attempted")
    );

    let mut bridge = LmsBridge::new();
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert!(warnings.is_empty());
    assert_eq!(
        api.store.get("cmi.core.lesson_status").map(String::as_str),
        Some("incomplete")
    );
    assert!(bridge.is_active());
    assert!(!bridge.is_completed());
}

#[test]
fn start_reads_the_scorm12_learner_name() {
    let course = hello_course();
    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let (plan, _) = bridge.start(&mut api, &course);
    assert_eq!(plan.learner_name, None);

    api.store
        .insert("cmi.core.student_name".into(), "Ada Lovelace".into());
    let mut bridge = LmsBridge::new();
    let (plan, _) = bridge.start(&mut api, &course);
    assert_eq!(plan.learner_name.as_deref(), Some("Ada Lovelace"));
}

#[test]
fn start_reads_the_scorm2004_learner_name() {
    let course = hello_course();
    let mut api = Fake2004Api::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (plan, _) = bridge.start(&mut api, &course);
    assert_eq!(plan.learner_name.as_deref(), Some("Learner, Test"));

    api.store.insert("cmi.learner_name".into(), String::new());
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (plan, _) = bridge.start(&mut api, &course);
    assert_eq!(plan.learner_name, None);
}

#[test]
fn pass_script_reports_passed_score_and_location() {
    let course = hello_course();
    let mut player = Player::new(&course).expect("player new");
    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert!(warnings.is_empty());

    let inputs: Vec<Input> = serde_json::from_str(PASS_INPUTS).expect("deserialize pass inputs");
    let mut expected_commits = 0;
    let mut dual_status_inputs = 0;
    for input in &inputs {
        let effects = player.handle(input);
        let has_score = effects.iter().any(|e| matches!(e, Effect::Score { .. }));
        let has_completion = effects
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }));
        let passed_writes_before = passed_status_writes(&api);
        if effects.iter().any(|e| {
            matches!(
                e,
                Effect::SlideEntered { .. }
                    | Effect::Score { .. }
                    | Effect::Completion { .. }
                    | Effect::QuestionAnswered { .. }
            )
        }) {
            expected_commits += 1;
        }
        let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
        assert!(warnings.is_empty());
        if has_score && has_completion {
            dual_status_inputs += 1;
            assert_eq!(passed_status_writes(&api) - passed_writes_before, 1);
        }
    }
    assert_eq!(dual_status_inputs, 1);
    assert_eq!(passed_status_writes(&api), 1);

    assert_eq!(
        api.store.get("cmi.core.lesson_status").map(String::as_str),
        Some("passed")
    );
    assert_eq!(
        api.store.get("cmi.core.score.raw").map(String::as_str),
        Some("100")
    );
    assert_eq!(
        api.store.get("cmi.core.score.min").map(String::as_str),
        Some("0")
    );
    assert_eq!(
        api.store.get("cmi.core.score.max").map(String::as_str),
        Some("100")
    );
    assert_eq!(
        api.store
            .get("cmi.core.lesson_location")
            .map(String::as_str),
        Some("s-results")
    );
    let suspend = api
        .store
        .get("cmi.suspend_data")
        .expect("suspend_data present");
    assert!(suspend.starts_with("cc2:"));

    let commit_count = api.calls.iter().filter(|c| **c == Call::Commit).count();
    assert_eq!(commit_count, expected_commits);
    assert_eq!(commit_count, 5);
}

#[test]
fn fail_path_reports_failed_zero() {
    let course = hello_course();
    let mut player = Player::new(&course).expect("player new");
    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert!(warnings.is_empty());

    let fail_inputs = [
        Input::Start,
        Input::Tick { ms: 1000 },
        click("btn-start"),
        click("tab1"),
        click("tab2"),
        click("tab3"),
        click("btn-next"),
        Input::SelectChoice {
            choice: "a".to_string(),
        },
        click("btn-submit"),
        click("btn-try-again"),
        Input::SelectChoice {
            choice: "c".to_string(),
        },
        click("btn-submit"),
        Input::Next,
    ];

    for input in &fail_inputs {
        let effects = player.handle(input);
        let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
        assert!(warnings.is_empty());
    }

    assert_eq!(
        api.store.get("cmi.core.lesson_status").map(String::as_str),
        Some("failed")
    );
    assert_eq!(
        api.store.get("cmi.core.score.raw").map(String::as_str),
        Some("0")
    );
    assert_eq!(
        api.store.get("cmi.core.score.min").map(String::as_str),
        Some("0")
    );
    assert_eq!(
        api.store.get("cmi.core.score.max").map(String::as_str),
        Some("100")
    );
    assert_eq!(
        api.store
            .get("cmi.core.lesson_location")
            .map(String::as_str),
        Some("s-results")
    );
}

#[test]
fn resume_returns_saved_state_and_lands_on_same_slide() {
    let course = hello_course();
    let mut player = Player::new(&course).expect("player new");
    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let (plan, _) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );

    let inputs: Vec<Input> = serde_json::from_str(PASS_INPUTS).expect("deserialize pass inputs");
    // Run half of pass script
    for input in &inputs[..5] {
        let effects = player.handle(input);
        bridge.after_input(&mut api, &course, player.state(), &effects, 0);
    }
    let mid_slide_id = player.current_slide().expect("current slide").id.clone();

    let mut new_api = FakeApi {
        store: api.store.clone(),
        ..FakeApi::new()
    };
    let mut new_bridge = LmsBridge::new();
    let (plan, warnings) = new_bridge.start(&mut new_api, &course);
    assert!(warnings.is_empty());

    match plan.resume {
        Some(saved_state) => {
            let mut resumed_player = Player::resume(&course, saved_state).expect("resume player");
            let effects = resumed_player.handle(&Input::Start);
            assert_eq!(
                resumed_player.current_slide().expect("slide").id,
                mid_slide_id
            );
            assert_eq!(
                effects.first(),
                Some(&Effect::SlideEntered {
                    slide: mid_slide_id
                })
            );
        }
        None => panic!("expected a resume plan"),
    }
}

#[test]
fn oversized_suspend_data_is_skipped_with_warning() {
    let mut course = hello_course();
    course.variables.push(VariableDef {
        name: "long_text".into(),
        value: Value::Text(String::new()),
    });
    let mut player = Player::new(&course).expect("player new");
    let _ = player.handle(&Input::Start);

    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert!(warnings.is_empty());

    let big_string = "x".repeat(5000);
    let mut state = player.state().clone();
    state
        .variables
        .insert("long_text".into(), Value::Text(big_string));

    let encoded = encode_suspend(&course, &state);
    assert!(encoded.len() > SUSPEND_LIMIT);

    let effects = [Effect::VariableChanged {
        variable: "long_text".into(),
        value: state.variables["long_text"].clone(),
    }];
    let warnings = bridge.after_input(&mut api, &course, &state, &effects, 0);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("exceeds limit 4096"));
    assert!(!api.store.contains_key("cmi.suspend_data"));
}

#[test]
fn failed_initialize_makes_bridge_inactive() {
    let course = hello_course();
    let mut api = FakeApi::new();
    api.fail_initialize = true;

    let mut bridge = LmsBridge::new();
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("LMSInitialize failed"));
    assert!(!bridge.is_active());
    assert_eq!(api.calls.len(), 1);

    let player = Player::new(&course).expect("player new");
    let effects = [Effect::SlideEntered {
        slide: "s-intro".into(),
    }];
    let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
    assert!(warnings.is_empty());
    assert_eq!(api.calls.len(), 1);

    let warnings = bridge.finish_session(&mut api, 1000);
    assert!(warnings.is_empty());
    assert_eq!(api.calls.len(), 1);
}

#[test]
fn finish_sets_exit_and_session_time_once() {
    // Incomplete case:
    let course = hello_course();
    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert!(warnings.is_empty());

    let warnings = bridge.finish_session(&mut api, 5000);
    assert!(warnings.is_empty());
    assert_eq!(
        api.store.get("cmi.core.exit").map(String::as_str),
        Some("suspend")
    );
    assert_eq!(
        api.store.get("cmi.core.session_time").map(String::as_str),
        Some("0000:00:05.00")
    );
    assert!(bridge.is_finished());

    // Second call does nothing
    let calls_before = api.calls.len();
    let warnings = bridge.finish_session(&mut api, 10000);
    assert!(warnings.is_empty());
    assert_eq!(api.calls.len(), calls_before);

    // Passed case:
    let mut api2 = FakeApi::new();
    let mut bridge2 = LmsBridge::new();
    let (plan, warnings) = bridge2.start(&mut api2, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert!(warnings.is_empty());

    let player = Player::new(&course).expect("player new");
    let effects = [
        Effect::Score {
            raw: 10,
            max: 10,
            percent: 100,
            status: CompletionStatus::Passed,
        },
        Effect::Completion {
            status: CompletionStatus::Passed,
        },
    ];
    let warnings = bridge2.after_input(&mut api2, &course, player.state(), &effects, 0);
    assert!(warnings.is_empty());
    assert!(bridge2.is_completed());

    let warnings = bridge2.finish_session(&mut api2, 120_000);
    assert!(warnings.is_empty());
    assert_eq!(
        api2.store.get("cmi.core.exit").map(String::as_str),
        Some("")
    );
    assert_eq!(
        api2.store.get("cmi.core.session_time").map(String::as_str),
        Some("0000:02:00.00")
    );

    let calls_before2 = api2.calls.len();
    let warnings = bridge2.finish_session(&mut api2, 130_000);
    assert!(warnings.is_empty());
    assert_eq!(api2.calls.len(), calls_before2);
}

#[test]
fn session_time_formats_and_saturates() {
    assert_eq!(format_session_time(0), "0000:00:00.00");
    assert_eq!(format_session_time(3_723_450), "0001:02:03.45");
    assert_eq!(format_session_time(u64::MAX), "9999:59:59.99");
    assert_eq!(format_session_time(10_000 * 3600 * 1000), "9999:59:59.99");
}

#[test]
fn corrupt_suspend_data_warns_and_starts_fresh() {
    let course = hello_course();
    let mut api = FakeApi::new();
    api.store
        .insert("cmi.suspend_data".into(), "cc1:corrupted-bytes".into());
    let mut bridge = LmsBridge::new();
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("failed to decode suspend_data"));
}

#[test]
fn set_value_failure_produces_warning() {
    let course = hello_course();
    let mut api = FakeApi::new();
    api.fail_set_value = true;
    let mut bridge = LmsBridge::new();
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("401: General Set Failure"));
}

#[test]
fn unchanged_suspend_data_is_not_rewritten() {
    let course = hello_course();
    let mut player = Player::new(&course).expect("player new");
    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let _ = bridge.start(&mut api, &course);

    let effects1 = player.handle(&Input::Start);
    let _ = bridge.after_input(&mut api, &course, player.state(), &effects1, 0);
    let sets_before = api
        .calls
        .iter()
        .filter(|c| matches!(c, Call::SetValue(k, _) if k == "cmi.suspend_data"))
        .count();
    assert_eq!(sets_before, 1);

    // Call after_input with an effect that changes durable state, but state itself didn't change
    let effects2 = [Effect::StateChanged {
        object: "dummy".into(),
        state: "normal".into(),
    }];
    let _ = bridge.after_input(&mut api, &course, player.state(), &effects2, 0);
    let sets_after = api
        .calls
        .iter()
        .filter(|c| matches!(c, Call::SetValue(k, _) if k == "cmi.suspend_data"))
        .count();
    assert_eq!(sets_after, sets_before);
}

#[test]
fn exit_effect_finishes_session_with_session_time() {
    const EXIT_COURSE: &str = r##"{
  "schema_version": 1,
  "id": "exit-course",
  "title": "Exit",
  "slide_size": { "w": 1280, "h": 720 },
  "scenes": [
    {
      "id": "sc",
      "title": "Main",
      "slides": [
        {
          "id": "s1",
          "title": "One",
          "objects": [
            { "id": "btn-exit", "kind": { "type": "button", "label": "Exit" }, "frame": { "x": 80, "y": 520, "w": 200, "h": 60 } }
          ],
          "triggers": [
            { "action": { "action": "exit_course" }, "when": { "event": "click", "object": "btn-exit" } }
          ]
        }
      ]
    }
  ]
}"##;
    let course = Course::from_json(EXIT_COURSE).expect("valid exit course");
    let mut player = Player::new(&course).expect("player new");
    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert!(warnings.is_empty());

    let started = player.handle(&Input::Start);
    let warnings = bridge.after_input(&mut api, &course, player.state(), &started, 0);
    assert!(warnings.is_empty());
    assert!(!bridge.is_finished());

    let effects = player.handle(&click("btn-exit"));
    assert!(effects.iter().any(|e| matches!(e, Effect::Exit)));
    let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 3_723_450);
    assert!(warnings.is_empty());
    assert!(bridge.is_finished());
    assert_eq!(
        api.store.get("cmi.core.session_time").map(String::as_str),
        Some("0001:02:03.45")
    );
    assert_eq!(api.calls.last(), Some(&Call::Finish));

    let calls_before = api.calls.len();
    let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 9_999);
    assert!(warnings.is_empty());
    assert_eq!(api.calls.len(), calls_before);
}

/// A SCORM 2004 fake that enforces the 2004 data-model vocabulary, so a
/// 1.2 element name or an out-of-range value shows up as a warning.
#[derive(Debug, Default)]
pub struct Fake2004Api {
    pub calls: Vec<Call>,
    pub store: BTreeMap<String, String>,
    pub last_err: String,
}

impl Fake2004Api {
    pub fn new() -> Self {
        let mut store = BTreeMap::new();
        store.insert("cmi.completion_status".into(), "unknown".into());
        store.insert("cmi.success_status".into(), "unknown".into());
        store.insert("cmi.entry".into(), "ab-initio".into());
        store.insert("cmi.exit".into(), String::new());
        store.insert("cmi.location".into(), String::new());
        store.insert("cmi.session_time".into(), String::new());
        store.insert("cmi.suspend_data".into(), String::new());
        store.insert("cmi.score.min".into(), String::new());
        store.insert("cmi.score.max".into(), String::new());
        store.insert("cmi.score.raw".into(), String::new());
        store.insert("cmi.score.scaled".into(), String::new());
        store.insert("cmi.learner_id".into(), "learner-1".into());
        store.insert("cmi.learner_name".into(), "Learner, Test".into());
        store.insert("cmi.total_time".into(), "PT0S".into());
        store.insert("cmi.interactions._count".into(), "0".into());
        Self {
            store,
            last_err: "0: No error".into(),
            ..Self::default()
        }
    }

    fn read_only(key: &str) -> bool {
        matches!(
            key,
            "cmi.entry" | "cmi.learner_id" | "cmi.learner_name" | "cmi.total_time"
        )
    }

    fn interaction_field(key: &str) -> Option<(&str, &str)> {
        let rest = key.strip_prefix("cmi.interactions.")?;
        let (index, field) = rest.split_once('.')?;
        if index.is_empty() || !index.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        Some((index, field))
    }

    fn known(key: &str) -> bool {
        key == "cmi.interactions._count"
            || Self::interaction_field(key).is_some()
            || matches!(
                key,
                "cmi.completion_status"
                    | "cmi.success_status"
                    | "cmi.location"
                    | "cmi.exit"
                    | "cmi.session_time"
                    | "cmi.suspend_data"
                    | "cmi.score.min"
                    | "cmi.score.max"
                    | "cmi.score.raw"
                    | "cmi.score.scaled"
                    | "cmi.learner_id"
                    | "cmi.learner_name"
                    | "cmi.entry"
                    | "cmi.total_time"
            )
    }

    fn valid_value(key: &str, value: &str) -> bool {
        if let Some((_, field)) = Self::interaction_field(key) {
            return match field {
                "result" => {
                    matches!(value, "correct" | "incorrect" | "unanticipated" | "neutral")
                        || plain_decimal(value).is_some()
                }
                _ => true,
            };
        }
        match key {
            "cmi.completion_status" => {
                matches!(
                    value,
                    "completed" | "incomplete" | "not attempted" | "unknown"
                )
            }
            "cmi.success_status" => matches!(value, "passed" | "failed" | "unknown"),
            "cmi.exit" => matches!(value, "" | "timeout" | "suspend" | "logout" | "normal"),
            "cmi.session_time" => valid_time_interval(value),
            "cmi.suspend_data" => value.chars().count() <= SUSPEND_LIMIT_2004,
            "cmi.location" => value.chars().count() <= LOCATION_LIMIT_2004,
            "cmi.score.scaled" => plain_decimal(value).is_some_and(|n| (-1.0..=1.0).contains(&n)),
            "cmi.score.min" | "cmi.score.max" | "cmi.score.raw" => {
                plain_decimal(value).is_some_and(|n| (0.0..=100.0).contains(&n))
            }
            _ => true,
        }
    }
}

impl CmiApi for Fake2004Api {
    fn initialize(&mut self) -> bool {
        self.calls.push(Call::Initialize);
        self.last_err = "0: No error".into();
        true
    }

    fn get_value(&mut self, key: &str) -> String {
        self.calls.push(Call::GetValue(key.to_string()));
        match self.store.get(key).cloned() {
            Some(value) => value,
            None => {
                self.last_err = "401: Not implemented".into();
                String::new()
            }
        }
    }

    fn set_value(&mut self, key: &str, value: &str) -> bool {
        self.calls
            .push(Call::SetValue(key.to_string(), value.to_string()));
        let interaction_error = Self::interaction_field(key).and_then(|(index, field)| {
            let id_key = format!("cmi.interactions.{index}.id");
            let type_key = format!("cmi.interactions.{index}.type");
            let needs_type = field.starts_with("correct_responses.") || field == "learner_response";
            if (field != "id" && !self.store.contains_key(&id_key))
                || (needs_type && !self.store.contains_key(&type_key))
            {
                Some("408")
            } else if needs_type
                && self.store.get(&type_key).map(String::as_str) == Some("true-false")
                && !matches!(value, "true" | "false")
            {
                Some("406")
            } else {
                None
            }
        });
        if Self::read_only(key) {
            self.last_err = "403: Element is read only".into();
            false
        } else if let Some(code) = interaction_error {
            self.last_err = format!("{code}: Data model dependency not established");
            false
        } else if !Self::known(key) || !Self::valid_value(key, value) {
            self.last_err = "406: Data model element value out of range".into();
            false
        } else {
            self.store.insert(key.to_string(), value.to_string());
            if let Some((index, "id")) = Self::interaction_field(key) {
                let count = self
                    .store
                    .get("cmi.interactions._count")
                    .and_then(|count| count.parse::<u64>().ok())
                    .unwrap_or(0);
                let index = index.parse::<u64>().unwrap_or(0);
                if index >= count {
                    self.store.insert(
                        "cmi.interactions._count".into(),
                        index.saturating_add(1).to_string(),
                    );
                }
            }
            self.last_err = "0: No error".into();
            true
        }
    }

    fn commit(&mut self) -> bool {
        self.calls.push(Call::Commit);
        true
    }

    fn finish(&mut self) -> bool {
        self.calls.push(Call::Finish);
        true
    }

    fn last_error(&mut self) -> String {
        self.last_err.clone()
    }
}

fn plain_decimal(value: &str) -> Option<f64> {
    if value.is_empty() || value.contains('e') || value.contains('E') {
        return None;
    }
    value.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn valid_time_interval(value: &str) -> bool {
    let Some(mut rest) = value.strip_prefix("PT") else {
        return false;
    };
    if rest.is_empty() {
        return false;
    }
    let mut any = false;
    if let Some(index) = rest.find('H') {
        if !all_digits(&rest[..index]) {
            return false;
        }
        rest = &rest[index + 1..];
        any = true;
    }
    if let Some(index) = rest.find('M') {
        if !all_digits(&rest[..index]) {
            return false;
        }
        rest = &rest[index + 1..];
        any = true;
    }
    if !rest.is_empty() {
        let Some(seconds) = rest.strip_suffix('S') else {
            return false;
        };
        let mut parts = seconds.split('.');
        let Some(whole) = parts.next() else {
            return false;
        };
        if !all_digits(whole) {
            return false;
        }
        if let Some(fraction) = parts.next()
            && (fraction.len() > 2 || !all_digits(fraction))
        {
            return false;
        }
        if parts.next().is_some() {
            return false;
        }
        any = true;
    }
    any
}

fn all_digits(value: &str) -> bool {
    !value.is_empty() && value.chars().all(|c| c.is_ascii_digit())
}

fn failed_status_writes_2004(api: &Fake2004Api) -> usize {
    api.calls
        .iter()
        .filter(|c| **c == Call::SetValue("cmi.success_status".into(), "failed".into()))
        .count()
}

#[test]
fn scorm2004_first_launch_writes_incomplete_completion() {
    let course = hello_course();
    let mut api = Fake2004Api::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    assert_eq!(bridge.standard(), Standard::Scorm2004);

    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: Some("Learner, Test".into())
        }
    );
    assert!(warnings.is_empty());
    assert_eq!(
        api.store.get("cmi.completion_status").map(String::as_str),
        Some("incomplete")
    );
    assert_eq!(
        api.store.get("cmi.success_status").map(String::as_str),
        Some("unknown")
    );
    assert!(
        !api.store.keys().any(|key| key.starts_with("cmi.core.")),
        "2004 bridge must not touch 1.2 elements"
    );
}

#[test]
fn scorm2004_resume_returns_saved_state() {
    let course = hello_course();
    let mut player = Player::new(&course).expect("player new");
    let mut api = Fake2004Api::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (plan, _) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: Some("Learner, Test".into())
        }
    );

    let inputs: Vec<Input> = serde_json::from_str(PASS_INPUTS).expect("deserialize pass inputs");
    for input in &inputs[..5] {
        let effects = player.handle(input);
        let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
        assert!(warnings.is_empty());
    }
    let mid_slide_id = player.current_slide().expect("current slide").id.clone();

    let mut new_api = Fake2004Api {
        store: api.store.clone(),
        ..Fake2004Api::new()
    };
    let mut new_bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (plan, warnings) = new_bridge.start(&mut new_api, &course);
    assert!(warnings.is_empty());

    match plan.resume {
        Some(saved_state) => {
            let mut resumed = Player::resume(&course, saved_state).expect("resume player");
            let effects = resumed.handle(&Input::Start);
            assert_eq!(resumed.current_slide().expect("slide").id, mid_slide_id);
            assert_eq!(
                effects.first(),
                Some(&Effect::SlideEntered {
                    slide: mid_slide_id
                })
            );
        }
        None => panic!("expected a resume plan"),
    }
}

#[test]
fn scorm2004_pass_reports_completed_passed_and_scaled() {
    let course = hello_course();
    let mut player = Player::new(&course).expect("player new");
    let mut api = Fake2004Api::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: Some("Learner, Test".into())
        }
    );
    assert!(warnings.is_empty());

    let inputs: Vec<Input> = serde_json::from_str(PASS_INPUTS).expect("deserialize pass inputs");
    for input in &inputs {
        let effects = player.handle(input);
        let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    }

    assert_eq!(
        api.store.get("cmi.completion_status").map(String::as_str),
        Some("completed")
    );
    assert_eq!(
        api.store.get("cmi.success_status").map(String::as_str),
        Some("passed")
    );
    assert_eq!(
        api.store.get("cmi.score.raw").map(String::as_str),
        Some("100")
    );
    assert_eq!(
        api.store.get("cmi.score.scaled").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        api.store.get("cmi.location").map(String::as_str),
        Some("s-results")
    );
    let suspend = api
        .store
        .get("cmi.suspend_data")
        .expect("suspend_data present");
    assert!(suspend.starts_with("cc2:"));
    assert!(bridge.is_completed());
}

#[test]
fn scorm2004_fail_reports_completed_failed_zero() {
    let course = hello_course();
    let mut player = Player::new(&course).expect("player new");
    let mut api = Fake2004Api::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: Some("Learner, Test".into())
        }
    );
    assert!(warnings.is_empty());

    let fail_inputs = [
        Input::Start,
        Input::Tick { ms: 1000 },
        click("btn-start"),
        click("tab1"),
        click("tab2"),
        click("tab3"),
        click("btn-next"),
        Input::SelectChoice {
            choice: "a".to_string(),
        },
        click("btn-submit"),
        click("btn-try-again"),
        Input::SelectChoice {
            choice: "c".to_string(),
        },
        click("btn-submit"),
        Input::Next,
    ];

    for input in &fail_inputs {
        let effects = player.handle(input);
        let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
        assert!(warnings.is_empty());
    }

    assert_eq!(
        api.store.get("cmi.completion_status").map(String::as_str),
        Some("completed")
    );
    assert_eq!(
        api.store.get("cmi.success_status").map(String::as_str),
        Some("failed")
    );
    assert_eq!(
        api.store.get("cmi.score.raw").map(String::as_str),
        Some("0")
    );
    assert_eq!(
        api.store.get("cmi.score.scaled").map(String::as_str),
        Some("0")
    );
    assert_eq!(failed_status_writes_2004(&api), 1);
}

#[test]
fn scorm2004_completion_without_quiz_leaves_success_untouched() {
    let course = hello_course();
    let player = Player::new(&course).expect("player new");
    let mut api = Fake2004Api::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: Some("Learner, Test".into())
        }
    );
    assert!(warnings.is_empty());

    let effects = [Effect::Completion {
        status: CompletionStatus::Completed,
    }];
    let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
    assert!(warnings.is_empty());
    assert_eq!(
        api.store.get("cmi.completion_status").map(String::as_str),
        Some("completed")
    );
    assert_eq!(
        api.store.get("cmi.success_status").map(String::as_str),
        Some("unknown")
    );
}

#[test]
fn scorm2004_finish_uses_normal_after_completion_and_iso_time() {
    let course = hello_course();
    let player = Player::new(&course).expect("player new");
    let mut api = Fake2004Api::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: Some("Learner, Test".into())
        }
    );
    assert!(warnings.is_empty());

    let effects = [
        Effect::Score {
            raw: 10,
            max: 10,
            percent: 100,
            status: CompletionStatus::Passed,
        },
        Effect::Completion {
            status: CompletionStatus::Passed,
        },
    ];
    let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
    assert!(warnings.is_empty());

    let warnings = bridge.finish_session(&mut api, 3_723_450);
    assert!(warnings.is_empty());
    assert_eq!(
        api.store.get("cmi.exit").map(String::as_str),
        Some("normal")
    );
    assert_eq!(
        api.store.get("cmi.session_time").map(String::as_str),
        Some("PT1H2M3.45S")
    );

    // An unfinished session suspends instead.
    let mut api2 = Fake2004Api::new();
    let mut bridge2 = LmsBridge::for_standard(Standard::Scorm2004);
    let _ = bridge2.start(&mut api2, &course);
    let warnings = bridge2.finish_session(&mut api2, 5000);
    assert!(warnings.is_empty());
    assert_eq!(
        api2.store.get("cmi.exit").map(String::as_str),
        Some("suspend")
    );
    assert_eq!(
        api2.store.get("cmi.session_time").map(String::as_str),
        Some("PT5S")
    );
}

#[test]
fn iso_session_time_formats_and_handles_max() {
    assert_eq!(format_session_time_iso(0), "PT0S");
    assert_eq!(format_session_time_iso(3_723_450), "PT1H2M3.45S");
    assert_eq!(format_session_time_iso(120_000), "PT2M");
    let max = format_session_time_iso(u64::MAX);
    assert!(max.starts_with("PT"));
    assert!(max.ends_with('S'));
    assert!(max.contains('H'));
}

#[test]
fn scaled_score_is_plain_decimal() {
    assert_eq!(format_scaled_score(85), "0.85");
    assert_eq!(format_scaled_score(100), "1");
    assert_eq!(format_scaled_score(0), "0");
    assert_eq!(format_scaled_score(50), "0.5");
    assert_eq!(format_scaled_score(5), "0.05");
    assert!(!format_scaled_score(85).contains('e'));
}

#[test]
fn scorm2004_accepts_large_suspend_payload_that_12_refuses() {
    let mut course = hello_course();
    course.variables.push(VariableDef {
        name: "long_text".into(),
        value: Value::Text(String::new()),
    });
    let mut player = Player::new(&course).expect("player new");
    let _ = player.handle(&Input::Start);

    let big_string = "x".repeat(5000);
    let mut state = player.state().clone();
    state
        .variables
        .insert("long_text".into(), Value::Text(big_string));
    let encoded = encode_suspend(&course, &state);
    assert!(encoded.len() > SUSPEND_LIMIT);
    assert!(encoded.len() <= SUSPEND_LIMIT_2004);

    let effects = [Effect::VariableChanged {
        variable: "long_text".into(),
        value: state.variables["long_text"].clone(),
    }];

    let mut api2004 = Fake2004Api::new();
    let mut bridge2004 = LmsBridge::for_standard(Standard::Scorm2004);
    let _ = bridge2004.start(&mut api2004, &course);
    let warnings = bridge2004.after_input(&mut api2004, &course, &state, &effects, 0);
    assert!(warnings.is_empty());
    assert_eq!(
        api2004.store.get("cmi.suspend_data").map(String::as_str),
        Some(encoded.as_str())
    );

    let mut api12 = FakeApi::new();
    let mut bridge12 = LmsBridge::new();
    let _ = bridge12.start(&mut api12, &course);
    let warnings = bridge12.after_input(&mut api12, &course, &state, &effects, 0);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("exceeds limit 4096"));
    assert!(!api12.store.contains_key("cmi.suspend_data"));
}

#[test]
fn scorm2004_warns_for_location_over_limit_without_refused_write() {
    let course = hello_course();
    let player = Player::new(&course).expect("player new");
    let mut api = Fake2004Api::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let _ = bridge.start(&mut api, &course);

    let effects = [Effect::SlideEntered {
        slide: "s".repeat(LOCATION_LIMIT_2004 + 1),
    }];
    let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("exceeds limit 1000"));
    assert_eq!(api.store.get("cmi.location").map(String::as_str), Some(""));
    assert!(
        !api.calls
            .iter()
            .any(|c| matches!(c, Call::SetValue(k, _) if k == "cmi.location"))
    );

    let at_limit = "s".repeat(LOCATION_LIMIT_2004);
    let effects = [Effect::SlideEntered {
        slide: at_limit.clone(),
    }];
    let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
    assert!(warnings.is_empty());
    assert_eq!(
        api.store.get("cmi.location").map(String::as_str),
        Some(at_limit.as_str())
    );
}

fn answered_effect(slide: &str) -> Effect {
    Effect::QuestionAnswered {
        slide: slide.into(),
        correct: true,
        points: 10,
        attempts_left: None,
    }
}

fn write_12(course: &Course, slide: &str, state: &PlayerState) -> (FakeApi, Vec<String>) {
    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let (plan, warnings) = bridge.start(&mut api, course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert!(warnings.is_empty());
    let warnings = bridge.after_input(&mut api, course, state, &[answered_effect(slide)], 0);
    (api, warnings)
}

fn write_2004(course: &Course, slide: &str, state: &PlayerState) -> (Fake2004Api, Vec<String>) {
    let mut api = Fake2004Api::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (plan, warnings) = bridge.start(&mut api, course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: Some("Learner, Test".into())
        }
    );
    assert!(warnings.is_empty());
    let warnings = bridge.after_input(&mut api, course, state, &[answered_effect(slide)], 0);
    (api, warnings)
}

#[test]
fn interaction_record_covers_every_question_kind_on_the_showcase() {
    let course = showcase_course();

    let state = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-b".into()]),
        1,
        true,
    );
    let record = interaction_record(&course, "s-q-mc", &state).expect("mc record");
    assert_eq!(record.id, "s-q-mc_a1");
    assert_eq!(record.kind, InteractionKind::Choice);
    assert_eq!(
        record.learner,
        Response::Ids(vec!["Never_crash_no_unwrap_panic_in_non_test_code".into()])
    );
    assert_eq!(
        record.correct,
        vec![Response::Ids(vec![
            "Never_crash_no_unwrap_panic_in_non_test_code".into()
        ])]
    );
    assert!(!record.case_sensitive);
    assert!(record.is_correct);
    assert_eq!(record.weighting, 10);

    let state = answered_state(
        "s-q-mr",
        LearnerResponse::Choices(vec!["mr-png".into(), "mr-mp4".into(), "mr-wav".into()]),
        1,
        true,
    );
    let record = interaction_record(&course, "s-q-mr", &state).expect("mr record");
    assert_eq!(record.kind, InteractionKind::Choice);
    assert_eq!(
        record.correct,
        vec![Response::Ids(vec![
            "PNG_images".into(),
            "MP4_video".into(),
            "WAV_audio".into()
        ])]
    );

    let state = answered_state(
        "s-q-tf",
        LearnerResponse::Choices(vec!["true".into()]),
        1,
        true,
    );
    let record = interaction_record(&course, "s-q-tf", &state).expect("tf record");
    assert_eq!(record.kind, InteractionKind::TrueFalse);
    assert_eq!(record.correct, vec![Response::Bool(true)]);

    let state = answered_state("s-q-fi", LearnerResponse::Text("Rust".into()), 1, true);
    let record = interaction_record(&course, "s-q-fi", &state).expect("fill-in record");
    assert_eq!(record.kind, InteractionKind::FillIn);
    assert_eq!(
        record.correct,
        vec![
            Response::Text("Rust".into()),
            Response::Text("Rust only".into())
        ]
    );

    let state = answered_state(
        "s-q-seq",
        LearnerResponse::Sequence(vec![
            "seq-spec".into(),
            "seq-logic".into(),
            "seq-verify".into(),
        ]),
        1,
        true,
    );
    let record = interaction_record(&course, "s-q-seq", &state).expect("sequence record");
    assert_eq!(record.kind, InteractionKind::Sequencing);
    assert_eq!(
        record.correct,
        vec![Response::Ids(vec![
            "Update_spec_in_triggers_md".into(),
            "Implement_in_pure_logic_runtime".into(),
            "Verify_with_cargo_xtask_ci".into()
        ])]
    );

    let pairs = vec![
        ("p-scorm".into(), "p-scorm".into()),
        ("p-logic".into(), "p-logic".into()),
        ("p-publish".into(), "p-publish".into()),
    ];
    let state = answered_state("s-q-mat", LearnerResponse::Pairs(pairs.clone()), 1, true);
    let record = interaction_record(&course, "s-q-mat", &state).expect("matching record");
    assert_eq!(record.kind, InteractionKind::Matching);
    let labelled: Vec<(String, String)> = [
        ("coursecraft_scorm_L0", "SCORM_1_2_data_model_and_manifest"),
        ("coursecraft_logic_L2", "Pure_runtime_state_machine"),
        ("coursecraft_publish_L4", "Packages_player_and_media"),
    ]
    .iter()
    .map(|(l, r)| ((*l).to_owned(), (*r).to_owned()))
    .collect();
    assert_eq!(pairs.len(), labelled.len());
    assert_eq!(record.correct, vec![Response::Pairs(labelled)]);

    let state = answered_state(
        "s-q-hs",
        LearnerResponse::Regions(vec!["r-red".into()]),
        1,
        true,
    );
    let record = interaction_record(&course, "s-q-hs", &state).expect("hotspot record");
    assert_eq!(record.kind, InteractionKind::Choice);
    // Response tokens are `[A-Za-z0-9_]` only: Moodle's SCORM 2004 runtime
    // drops a response with `-` in it.
    assert_eq!(record.learner, Response::Ids(vec!["r_red".into()]));
    assert_eq!(record.correct, vec![Response::Ids(vec!["r_red".into()])]);

    let drops = vec![
        ("item-scorm".into(), "box-l0".into()),
        ("item-logic".into(), "box-l2".into()),
        ("item-engine".into(), "box-l5".into()),
    ];
    let state = answered_state("s-q-dd", LearnerResponse::Pairs(drops.clone()), 1, true);
    let record = interaction_record(&course, "s-q-dd", &state).expect("drag record");
    assert_eq!(record.kind, InteractionKind::Matching);
    let tokens: Vec<(String, String)> = drops
        .iter()
        .map(|(item, target): &(String, String)| (item.replace('-', "_"), target.replace('-', "_")))
        .collect();
    assert_eq!(record.correct, vec![Response::Pairs(tokens.clone())]);
    assert_eq!(record.learner, Response::Pairs(tokens));
}

#[test]
fn freeform_interaction_reports_other_with_a_correct_response() {
    let mut course = hello_course();
    course.slide_mut("s-quiz").expect("s-quiz").question = Some(
        serde_json::from_value(serde_json::json!({
            "kind": "freeform",
            "prompt": "Show your working.",
            "choices": [],
            "points": 10,
            "correct_when": { "compare": { "variable": "tabs_seen", "op": "ge", "value": 0 } }
        }))
        .expect("freeform"),
    );
    let state = answered_state("s-quiz", LearnerResponse::Text("correct".into()), 1, true);
    let record = interaction_record(&course, "s-quiz", &state).expect("freeform record");
    assert_eq!(record.kind, InteractionKind::Other);
    assert_eq!(record.kind.as_cmi_type(), "other");
    assert_eq!(record.learner, Response::Text("correct".into()));
    assert_eq!(record.correct, vec![Response::Text("correct".into())]);
    assert_eq!(record.weighting, 10);
    assert!(record.is_correct);
    assert!(!record.survey);
}

#[test]
fn interaction_record_marks_a_wrong_answer_and_rejects_missing_inputs() {
    let course = showcase_course();
    let state = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-a".into()]),
        2,
        false,
    );
    let record = interaction_record(&course, "s-q-mc", &state).expect("wrong record");
    assert!(!record.is_correct);
    assert_eq!(record.id, "s-q-mc_a2");

    let mut no_response = state.clone();
    no_response.last_response = None;
    assert!(interaction_record(&course, "s-q-mc", &no_response).is_none());
    assert!(interaction_record(&course, "s-missing", &state).is_none());
    let no_question = PlayerState {
        last_response: Some(LearnerResponse::Text("x".into())),
        ..PlayerState::default()
    };
    assert!(interaction_record(&course, "s-welcome", &no_question).is_none());
}

#[test]
fn scorm12_writes_exact_choice_interaction_elements() {
    let course = showcase_course();
    let state = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-b".into()]),
        1,
        true,
    );
    let (api, warnings) = write_12(&course, "s-q-mc", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    assert_eq!(
        api.store.get("cmi.interactions.0.id").map(String::as_str),
        Some("s-q-mc_a1")
    );
    assert_eq!(
        api.store.get("cmi.interactions.0.type").map(String::as_str),
        Some("choice")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.weighting")
            .map(String::as_str),
        Some("10")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("Never_crash_no_unwrap_panic_in_non_test_code")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.student_response")
            .map(String::as_str),
        Some("Never_crash_no_unwrap_panic_in_non_test_code")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("correct")
    );
    assert!(!api.store.contains_key("cmi.interactions.0.description"));
    assert!(
        !api.store
            .contains_key("cmi.interactions.0.learner_response")
    );
}

#[test]
fn scorm12_writes_exact_matching_and_fill_in_interactions() {
    let course = showcase_course();
    let pairs = vec![
        ("p-scorm".into(), "p-logic".into()),
        ("p-logic".into(), "p-scorm".into()),
        ("p-publish".into(), "p-publish".into()),
    ];
    let state = answered_state("s-q-mat", LearnerResponse::Pairs(pairs), 1, false);
    let (api, warnings) = write_12(&course, "s-q-mat", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some(
            "coursecraft_scorm_L0.SCORM_1_2_data_model_and_manifest,coursecraft_logic_L2.Pure_runtime_state_machine,coursecraft_publish_L4.Packages_player_and_media"
        )
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.student_response")
            .map(String::as_str),
        Some(
            "coursecraft_scorm_L0.Pure_runtime_state_machine,coursecraft_logic_L2.SCORM_1_2_data_model_and_manifest,coursecraft_publish_L4.Packages_player_and_media"
        )
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("wrong")
    );

    let state = answered_state("s-q-fi", LearnerResponse::Text("Rust".into()), 1, true);
    let (api, warnings) = write_12(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("Rust")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.1.pattern")
            .map(String::as_str),
        Some("Rust only")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.student_response")
            .map(String::as_str),
        Some("Rust")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("correct")
    );
}

#[test]
fn scorm2004_writes_exact_choice_interaction_elements() {
    let course = showcase_course();
    let state = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-a".into()]),
        1,
        false,
    );
    let (api, warnings) = write_2004(&course, "s-q-mc", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    assert_eq!(
        api.store.get("cmi.interactions.0.id").map(String::as_str),
        Some("s-q-mc_a1")
    );
    assert_eq!(
        api.store.get("cmi.interactions.0.type").map(String::as_str),
        Some("choice")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.description")
            .map(String::as_str),
        Some("What is the primary design rule for CourseCraft code?")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.weighting")
            .map(String::as_str),
        Some("10")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("Never_crash_no_unwrap_panic_in_non_test_code")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.learner_response")
            .map(String::as_str),
        Some("Allow_panics_in_production_builds")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("incorrect")
    );
    assert!(
        !api.store
            .contains_key("cmi.interactions.0.student_response")
    );
}

#[test]
fn scorm2004_writes_exact_matching_and_fill_in_interactions() {
    let course = showcase_course();
    let pairs = vec![
        ("p-scorm".into(), "p-logic".into()),
        ("p-logic".into(), "p-scorm".into()),
        ("p-publish".into(), "p-publish".into()),
    ];
    let state = answered_state("s-q-mat", LearnerResponse::Pairs(pairs), 1, false);
    let (api, warnings) = write_2004(&course, "s-q-mat", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some(
            "coursecraft_scorm_L0[.]SCORM_1_2_data_model_and_manifest[,]coursecraft_logic_L2[.]Pure_runtime_state_machine[,]coursecraft_publish_L4[.]Packages_player_and_media"
        )
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.learner_response")
            .map(String::as_str),
        Some(
            "coursecraft_scorm_L0[.]Pure_runtime_state_machine[,]coursecraft_logic_L2[.]SCORM_1_2_data_model_and_manifest[,]coursecraft_publish_L4[.]Packages_player_and_media"
        )
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("incorrect")
    );

    let mut course = showcase_course();
    course
        .slide_mut("s-q-fi")
        .and_then(|s| s.question.as_mut())
        .expect("fill-in question")
        .case_sensitive = true;
    let state = answered_state("s-q-fi", LearnerResponse::Text("Rust".into()), 1, true);
    let (api, warnings) = write_2004(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("{case_matters=true}Rust")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.1.pattern")
            .map(String::as_str),
        Some("{case_matters=true}Rust only")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.learner_response")
            .map(String::as_str),
        Some("Rust")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("correct")
    );
}

fn numeric_showcase_course() -> Course {
    let mut course = showcase_course();
    let question: coursecraft_course::Question = serde_json::from_value(serde_json::json!({
        "kind": "numeric",
        "prompt": "How many?",
        "choices": [],
        "points": 10,
        "numeric_answers": [
            { "condition": "between", "value": 10, "upper": 20 },
            { "condition": "greater_than", "value": 5 },
            { "condition": "not_equal_to", "value": 7 },
            { "condition": "equal_to", "value": 42.5 }
        ]
    }))
    .expect("numeric question");
    course.slide_mut("s-q-fi").expect("fill-in slide").question = Some(question);
    course
}

#[test]
fn numeric_interaction_record_uses_numeric_patterns() {
    let course = numeric_showcase_course();
    let state = answered_state("s-q-fi", LearnerResponse::Text(" +15 ".into()), 1, true);
    let record = interaction_record(&course, "s-q-fi", &state).expect("numeric record");
    assert_eq!(record.kind, InteractionKind::Numeric);
    assert_eq!(record.kind.as_cmi_type(), "numeric");
    assert_eq!(
        record.correct,
        vec![
            Response::Text("10[:]20".into()),
            Response::Text("5[:]".into()),
            Response::Text("42.5[:]42.5".into()),
        ],
        "not_equal_to has no single range pattern; an exact answer is a collapsed range"
    );
    assert_eq!(record.learner, Response::Text("15".into()));
    assert!(!record.case_sensitive);
    assert_eq!(
        crate::interaction::format_response_2004(&record.correct[0], true, record.case_sensitive),
        "10[:]20"
    );
}

fn word_bank_showcase_course() -> Course {
    let mut course = showcase_course();
    let question: coursecraft_course::Question = serde_json::from_value(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in the blanks.",
        "choices": [],
        "points": 10,
        "word_bank_text": "The cat {sat} and the dog {ran}.",
        "word_bank_distractors": ["slept", "jumped"]
    }))
    .expect("word bank question");
    course.slide_mut("s-q-fi").expect("slide").question = Some(question);
    course
}

#[test]
fn word_bank_reports_as_fill_in_with_one_word_per_blank() {
    let course = word_bank_showcase_course();
    let state = answered_state(
        "s-q-fi",
        LearnerResponse::Words(vec!["sat".into(), "slept".into()]),
        1,
        false,
    );
    let record = interaction_record(&course, "s-q-fi", &state).expect("word bank record");
    assert_eq!(record.kind, InteractionKind::FillIn);
    assert_eq!(record.kind.as_cmi_type(), "fill-in");
    assert_eq!(
        record.correct,
        vec![Response::Words(vec!["sat".to_owned(), "ran".to_owned()])]
    );
    assert_eq!(
        record.learner,
        Response::Words(vec!["sat".to_owned(), "slept".to_owned()])
    );
    // SCORM 2004 / xAPI join the blanks with `[,]`.
    assert_eq!(
        crate::interaction::format_response_2004(&record.correct[0], true, record.case_sensitive),
        "sat[,]ran"
    );
    assert_eq!(
        crate::interaction::format_response_2004(&record.learner, false, record.case_sensitive),
        "sat[,]slept"
    );

    let (api, warnings) = write_2004(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store.get("cmi.interactions.0.type").map(String::as_str),
        Some("fill-in")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("sat[,]ran")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.learner_response")
            .map(String::as_str),
        Some("sat[,]slept")
    );

    let (api, warnings) = write_12(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("sat,ran")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.student_response")
            .map(String::as_str),
        Some("sat,slept")
    );
}

#[test]
fn word_bank_reports_duplicate_and_phrase_words_verbatim_in_every_standard() {
    // Repeated correct words, a multi-word phrase and non-ASCII text:
    // fill-in items are plain text, so none of it may be dropped as a
    // duplicate or mangled into an identifier token.
    let mut course = showcase_course();
    let question: coursecraft_course::Question = serde_json::from_value(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in the blanks.",
        "choices": [],
        "points": 10,
        "case_sensitive": true,
        "word_bank_text": "To {be} or not to {be} in {New York}.",
        "word_bank_reuse": true,
        "word_bank_distractors": ["café"]
    }))
    .expect("word bank question");
    course.slide_mut("s-q-fi").expect("slide").question = Some(question);
    let state = answered_state(
        "s-q-fi",
        LearnerResponse::Words(vec!["be".into(), "be".into(), "café".into()]),
        1,
        false,
    );
    let record = interaction_record(&course, "s-q-fi", &state).expect("word bank record");
    assert_eq!(
        record.correct,
        vec![Response::Words(vec![
            "be".to_owned(),
            "be".to_owned(),
            "New York".to_owned()
        ])]
    );
    assert_eq!(
        record.learner,
        Response::Words(vec!["be".to_owned(), "be".to_owned(), "café".to_owned()])
    );
    assert!(
        !record.case_sensitive,
        "a leftover case rule from another kind never marks a word bank pattern"
    );
    assert_eq!(
        crate::interaction::format_response_2004(&record.correct[0], true, record.case_sensitive),
        "be[,]be[,]New York"
    );
    assert_eq!(
        crate::interaction::format_response_2004(&record.learner, false, record.case_sensitive),
        "be[,]be[,]café"
    );

    let (api, warnings) = write_2004(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("be[,]be[,]New York")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.learner_response")
            .map(String::as_str),
        Some("be[,]be[,]café")
    );

    let (api, warnings) = write_12(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("be,be,New York")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.student_response")
            .map(String::as_str),
        Some("be,be,café")
    );
}

#[test]
fn word_bank_over_ten_blanks_caps_items_for_scorm2004_only() {
    // A word bank may hold up to 20 blanks, but a SCORM 2004 fill-in array
    // (pattern and learner response alike) carries at most 10 items.
    let mut course = showcase_course();
    let words = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
        "twelve",
    ];
    let sentence = words
        .iter()
        .map(|w| format!("{{{w}}}"))
        .collect::<Vec<_>>()
        .join(" ");
    let question: coursecraft_course::Question = serde_json::from_value(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in the blanks.",
        "choices": [],
        "points": 10,
        "word_bank_text": sentence,
        "word_bank_distractors": ["other"]
    }))
    .expect("word bank question");
    course.slide_mut("s-q-fi").expect("slide").question = Some(question);
    let state = answered_state(
        "s-q-fi",
        LearnerResponse::Words(words.iter().map(|w| (*w).to_owned()).collect()),
        1,
        true,
    );
    // The standard-neutral record keeps every blank.
    let record = interaction_record(&course, "s-q-fi", &state).expect("word bank record");
    assert_eq!(record.correct.len(), 1);
    assert_eq!(
        crate::interaction::format_response_2004(&record.correct[0], true, false)
            .split("[,]")
            .count(),
        12
    );

    let (api, warnings) = write_2004(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    let pattern = api
        .store
        .get("cmi.interactions.0.correct_responses.0.pattern")
        .map(String::as_str)
        .expect("2004 pattern");
    assert_eq!(pattern.split("[,]").count(), 10, "{pattern}");
    assert!(pattern.ends_with("ten"), "{pattern}");
    let learner = api
        .store
        .get("cmi.interactions.0.learner_response")
        .map(String::as_str)
        .expect("2004 learner response");
    assert_eq!(learner.split("[,]").count(), 10, "{learner}");

    // SCORM 1.2 has no item limit: all twelve words ride in the pattern.
    let (api, warnings) = write_12(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    let pattern = api
        .store
        .get("cmi.interactions.0.correct_responses.0.pattern")
        .map(String::as_str)
        .expect("1.2 pattern");
    assert_eq!(pattern.split(',').count(), 12, "{pattern}");
}

#[test]
fn numeric_writes_scorm2004_and_scorm12_interactions() {
    let course = numeric_showcase_course();
    let state = answered_state("s-q-fi", LearnerResponse::Text("15".into()), 1, true);

    let (api, warnings) = write_2004(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store.get("cmi.interactions.0.type").map(String::as_str),
        Some("numeric")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("10[:]20")
    );
    // SCORM 2004 allows one numeric correct response only (SPM 1): no
    // second pattern is written, whatever answers the question accepts.
    assert!(
        !api.store
            .contains_key("cmi.interactions.0.correct_responses.1.pattern"),
        "SCORM 2004 numeric writes a single correct_responses pattern"
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.learner_response")
            .map(String::as_str),
        Some("15")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("correct")
    );

    let (api, warnings) = write_12(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store.get("cmi.interactions.0.type").map(String::as_str),
        Some("numeric")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("42.5")
    );
    // A SCORM 1.2 pattern is a plain decimal: only the exact answer is
    // written (as `42.5`); the range and the open range are left out.
    assert!(
        !api.store
            .contains_key("cmi.interactions.0.correct_responses.1.pattern"),
        "SCORM 1.2 numeric writes only exact values"
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.student_response")
            .map(String::as_str),
        Some("15")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("correct")
    );
}

#[test]
fn a_second_attempt_gets_the_next_index_and_attempt_suffix() {
    let course = showcase_course();
    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let _ = bridge.start(&mut api, &course);

    let first = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-a".into()]),
        1,
        false,
    );
    let warnings = bridge.after_input(&mut api, &course, &first, &[answered_effect("s-q-mc")], 0);
    assert!(warnings.is_empty());
    let second = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-b".into()]),
        2,
        true,
    );
    let warnings = bridge.after_input(&mut api, &course, &second, &[answered_effect("s-q-mc")], 0);
    assert!(warnings.is_empty());

    assert_eq!(
        api.store.get("cmi.interactions.0.id").map(String::as_str),
        Some("s-q-mc_a1")
    );
    assert_eq!(
        api.store.get("cmi.interactions.1.id").map(String::as_str),
        Some("s-q-mc_a2")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("wrong")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.1.result")
            .map(String::as_str),
        Some("correct")
    );
}

#[test]
fn resume_appends_interactions_after_the_saved_count() {
    let course = showcase_course();
    let state = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-b".into()]),
        1,
        true,
    );
    let (api, warnings) = write_2004(&course, "s-q-mc", &state);
    assert!(warnings.is_empty());
    assert_eq!(
        api.store.get("cmi.interactions._count").map(String::as_str),
        Some("1")
    );

    let mut resumed = Fake2004Api {
        store: api.store.clone(),
        ..Fake2004Api::new()
    };
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let _ = bridge.start(&mut resumed, &course);
    let warnings = bridge.after_input(
        &mut resumed,
        &course,
        &state,
        &[answered_effect("s-q-mc")],
        0,
    );
    assert!(warnings.is_empty());
    assert_eq!(
        resumed
            .store
            .get("cmi.interactions.1.id")
            .map(String::as_str),
        Some("s-q-mc_a1")
    );
    assert_eq!(
        resumed
            .store
            .get("cmi.interactions._count")
            .map(String::as_str),
        Some("2")
    );
}

#[test]
fn an_unparseable_count_disables_interactions_with_one_warning() {
    let course = showcase_course();
    let state = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-b".into()]),
        1,
        true,
    );

    let mut api = FakeApi::new();
    api.store
        .insert("cmi.interactions._count".into(), String::new());
    let mut bridge = LmsBridge::new();
    let (plan, warnings) = bridge.start(&mut api, &course);
    assert_eq!(
        plan,
        StartPlan {
            resume: None,
            learner_name: None
        }
    );
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("interaction reporting disabled"));

    let effects = [
        answered_effect("s-q-mc"),
        Effect::Score {
            raw: 10,
            max: 10,
            percent: 100,
            status: CompletionStatus::Passed,
        },
        Effect::Completion {
            status: CompletionStatus::Passed,
        },
    ];
    let warnings = bridge.after_input(&mut api, &course, &state, &effects, 0);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert!(
        !api.store.keys().any(|key| {
            key.starts_with("cmi.interactions.") && key != "cmi.interactions._count"
        })
    );
    assert_eq!(
        api.store.get("cmi.core.score.raw").map(String::as_str),
        Some("100")
    );
    assert_eq!(
        api.store.get("cmi.core.lesson_status").map(String::as_str),
        Some("passed")
    );
}

#[test]
fn hostile_interaction_values_are_sanitized_and_cut() {
    let mut course = showcase_course();
    if let Some(question) = course
        .slide_mut("s-q-mc")
        .and_then(|slide| slide.question.as_mut())
    {
        for choice in &mut question.choices {
            if choice.correct {
                // No text to name it by: the id itself is reported, sanitized.
                choice.id = "bad id\"two".into();
                choice.text.clear();
            }
        }
    }

    let state = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["bad id\"two".into()]),
        1,
        true,
    );
    let (api, warnings) = write_12(&course, "s-q-mc", &state);
    assert!(warnings.is_empty());
    assert_eq!(
        api.store
            .get("cmi.interactions.0.student_response")
            .map(String::as_str),
        Some(sanitize_identifier("bad id\"two").as_str())
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("bad_id_two")
    );
    assert_eq!(
        sanitize_identifier("bad id\"two"),
        "bad_id_two",
        "only safe identifier characters remain"
    );

    let long_text = "é".repeat(10_000);
    let state = answered_state("s-q-fi", LearnerResponse::Text(long_text.clone()), 1, false);
    let (api, warnings) = write_12(&course, "s-q-fi", &state);
    assert!(warnings.is_empty());
    let value = api
        .store
        .get("cmi.interactions.0.student_response")
        .expect("student response");
    assert_eq!(value.chars().count(), 255);
    assert!(value.starts_with('é'));

    let (api, warnings) = write_2004(&course, "s-q-fi", &state);
    assert!(warnings.is_empty());
    let value = api
        .store
        .get("cmi.interactions.0.learner_response")
        .expect("learner response");
    assert_eq!(value.chars().count(), 250);
    assert!(value.chars().all(|c| c == 'é'));

    let escaped = answered_state(
        "s-q-fi",
        LearnerResponse::Text("left[,]right[.]end\u{7}".into()),
        1,
        false,
    );
    let (api, warnings) = write_2004(&course, "s-q-fi", &escaped);
    assert!(warnings.is_empty());
    assert_eq!(
        api.store
            .get("cmi.interactions.0.learner_response")
            .map(String::as_str),
        Some("left,right.end")
    );
}

#[test]
fn true_false_answers_use_each_standards_boolean_vocabulary() {
    let course = showcase_course();
    let state = answered_state(
        "s-q-tf",
        LearnerResponse::Choices(vec!["false".into()]),
        1,
        false,
    );

    let (api, warnings) = write_12(&course, "s-q-tf", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("t")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.student_response")
            .map(String::as_str),
        Some("f")
    );

    let (api, warnings) = write_2004(&course, "s-q-tf", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store
            .get("cmi.interactions.0.correct_responses.0.pattern")
            .map(String::as_str),
        Some("true")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.learner_response")
            .map(String::as_str),
        Some("false")
    );
}

#[test]
fn true_false_values_follow_the_choice_ids_not_just_their_order() {
    let mut course = showcase_course();
    let question = course
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
        .find(|slide| slide.id == "s-q-tf")
        .and_then(|slide| slide.question.as_mut())
        .expect("true/false question");

    // `false` listed first and correct: the first position must not read as true.
    question.choices.reverse();
    for choice in &mut question.choices {
        choice.correct = choice.id == "false";
    }
    let state = answered_state(
        "s-q-tf",
        LearnerResponse::Choices(vec!["false".into()]),
        1,
        true,
    );
    let record = interaction_record(&course, "s-q-tf", &state).expect("reversed record");
    assert_eq!(record.correct, vec![Response::Bool(false)]);
    assert_eq!(record.learner, Response::Bool(false));

    // Custom ids fall back to position: the first choice is true.
    let question = course
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
        .find(|slide| slide.id == "s-q-tf")
        .and_then(|slide| slide.question.as_mut())
        .expect("true/false question");
    let mut ids = ["no", "yes"].into_iter();
    for choice in &mut question.choices {
        choice.id = ids.next().unwrap_or_default().to_owned();
        choice.correct = choice.id == "no";
    }
    let state = answered_state(
        "s-q-tf",
        LearnerResponse::Choices(vec!["yes".into()]),
        1,
        false,
    );
    let record = interaction_record(&course, "s-q-tf", &state).expect("custom id record");
    assert_eq!(record.correct, vec![Response::Bool(true)]);
    assert_eq!(record.learner, Response::Bool(false));
}

#[test]
fn likert_survey_writes_likert_neutral_without_correct_responses() {
    let mut course = showcase_course();
    let question = course
        .slide_mut("s-q-mc")
        .and_then(|slide| slide.question.as_mut())
        .expect("likert question");
    question.kind = QuestionKind::Likert;
    for choice in &mut question.choices {
        choice.correct = false;
    }
    let state = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-b".into()]),
        1,
        true,
    );
    let record = interaction_record(&course, "s-q-mc", &state).expect("likert record");
    assert_eq!(record.kind, InteractionKind::Likert);
    assert!(record.survey);
    assert_eq!(record.weighting, 0);
    assert!(record.correct.is_empty());

    let (api, warnings) = write_12(&course, "s-q-mc", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store.get("cmi.interactions.0.type").map(String::as_str),
        Some("likert")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.weighting")
            .map(String::as_str),
        Some("0")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("neutral")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.student_response")
            .map(String::as_str),
        Some("Never_crash_no_unwrap_panic_in_non_test_code")
    );
    assert!(
        !api.store
            .contains_key("cmi.interactions.0.correct_responses.0.pattern")
    );

    let (api, warnings) = write_2004(&course, "s-q-mc", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store.get("cmi.interactions.0.type").map(String::as_str),
        Some("likert")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.weighting")
            .map(String::as_str),
        Some("0")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("neutral")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.learner_response")
            .map(String::as_str),
        Some("Never_crash_no_unwrap_panic_in_non_test_code")
    );
    assert!(
        !api.store
            .contains_key("cmi.interactions.0.correct_responses.0.pattern")
    );
}

#[test]
fn essay_survey_writes_fill_in_neutral_and_cuts_text_to_250_characters() {
    let mut course = showcase_course();
    let question = course
        .slide_mut("s-q-fi")
        .and_then(|slide| slide.question.as_mut())
        .expect("essay question");
    question.kind = QuestionKind::Essay;
    let long_text = "é".repeat(1000);
    let state = answered_state("s-q-fi", LearnerResponse::Text(long_text), 1, true);
    let record = interaction_record(&course, "s-q-fi", &state).expect("essay record");
    assert!(record.survey);
    assert_eq!(record.kind, InteractionKind::FillIn);

    let (api, warnings) = write_12(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store.get("cmi.interactions.0.type").map(String::as_str),
        Some("fill-in")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("neutral")
    );
    assert!(
        !api.store
            .contains_key("cmi.interactions.0.correct_responses.0.pattern")
    );

    let (api, warnings) = write_2004(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store.get("cmi.interactions.0.type").map(String::as_str),
        Some("fill-in")
    );
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("neutral")
    );
    let value = api
        .store
        .get("cmi.interactions.0.learner_response")
        .expect("learner response");
    assert_eq!(value.chars().count(), 250);
    assert!(value.chars().all(|c| c == 'é'));
}

#[test]
fn graded_question_still_writes_correct_result() {
    let course = showcase_course();
    let state = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-b".into()]),
        1,
        true,
    );
    let record = interaction_record(&course, "s-q-mc", &state).expect("graded record");
    assert!(!record.survey);

    let (api, warnings) = write_12(&course, "s-q-mc", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("correct")
    );

    let (api, warnings) = write_2004(&course, "s-q-mc", &state);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        api.store
            .get("cmi.interactions.0.result")
            .map(String::as_str),
        Some("correct")
    );
}

#[test]
fn scorm_does_not_overwrite_a_pass_with_a_later_fail_or_lower_score() {
    let course = showcase_course();
    let state = PlayerState::default();
    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let _ = bridge.start(&mut api, &course);

    let pass_85 = [Effect::Score {
        raw: 85,
        max: 100,
        percent: 85,
        status: CompletionStatus::Passed,
    }];
    let _ = bridge.after_input(&mut api, &course, &state, &pass_85, 100);
    assert_eq!(
        api.store.get("cmi.core.lesson_status").map(String::as_str),
        Some("passed")
    );
    assert_eq!(
        api.store.get("cmi.core.score.raw").map(String::as_str),
        Some("85")
    );

    let fail_40 = [Effect::Score {
        raw: 40,
        max: 100,
        percent: 40,
        status: CompletionStatus::Failed,
    }];
    let _ = bridge.after_input(&mut api, &course, &state, &fail_40, 200);
    assert_eq!(
        api.store.get("cmi.core.lesson_status").map(String::as_str),
        Some("passed")
    );
    assert_eq!(
        api.store.get("cmi.core.score.raw").map(String::as_str),
        Some("85")
    );

    let pass_70 = [Effect::Score {
        raw: 70,
        max: 100,
        percent: 70,
        status: CompletionStatus::Passed,
    }];
    let _ = bridge.after_input(&mut api, &course, &state, &pass_70, 300);
    assert_eq!(
        api.store.get("cmi.core.score.raw").map(String::as_str),
        Some("85")
    );

    let pass_95 = [Effect::Score {
        raw: 95,
        max: 100,
        percent: 95,
        status: CompletionStatus::Passed,
    }];
    let _ = bridge.after_input(&mut api, &course, &state, &pass_95, 400);
    assert_eq!(
        api.store.get("cmi.core.lesson_status").map(String::as_str),
        Some("passed")
    );
    assert_eq!(
        api.store.get("cmi.core.score.raw").map(String::as_str),
        Some("95")
    );
}

fn course_with_lms_status(lms_status: coursecraft_course::LmsStatus) -> Course {
    let mut course = hello_course();
    course.editor.last_publish = Some(coursecraft_course::PublishSettings {
        standard: "scorm12".to_string(),
        lms_status,
        image_quality: None,
        output: None,
        external_lrs: None,
    });
    course
}

#[test]
fn tr_08_scorm12_monotonic_all_lms_status_modes() {
    use coursecraft_course::LmsStatus;
    let state = PlayerState::default();

    // (mode, after slides, slides then fail, after pass, fail+slides batch, relaunch then fail)
    let modes = [
        // Quiz result wins: a fail outranks a plain completion.
        (
            LmsStatus::Auto,
            "completed",
            "failed",
            "passed",
            "failed",
            "failed",
        ),
        // Completion stays.
        (
            LmsStatus::AutoKeepCompleted,
            "completed",
            "completed",
            "passed",
            "completed",
            "completed",
        ),
        (
            LmsStatus::PassedIncomplete,
            "passed",
            "passed",
            "passed",
            "passed",
            "passed",
        ),
        (
            LmsStatus::PassedFailed,
            "passed",
            "passed",
            "passed",
            "passed",
            "passed",
        ),
        (
            LmsStatus::CompletedIncomplete,
            "completed",
            "completed",
            "completed",
            "completed",
            "completed",
        ),
        (
            LmsStatus::CompletedFailed,
            "completed",
            "completed",
            "completed",
            "completed",
            "completed",
        ),
    ];

    for (mode, after_slides, after_slides_then_fail, after_pass, after_batch, after_relaunch) in
        modes
    {
        let course = course_with_lms_status(mode);

        // 1. Slides viewed -> then quiz fail (40%) -> never downgrades -> then quiz pass (90%).
        let mut api = crate::strict_adapters::StrictScorm12Adapter::new();
        let mut bridge = LmsBridge::new();
        let (_, w) = bridge.start(&mut api, &course);
        assert!(w.is_empty(), "{mode:?}: {w:?}");

        let w = bridge.after_input(
            &mut api,
            &course,
            &state,
            &[Effect::Completion {
                status: CompletionStatus::Completed,
            }],
            100,
        );
        assert!(w.is_empty(), "{mode:?}: {w:?}");
        assert_eq!(
            api.get_value("cmi.core.lesson_status"),
            after_slides,
            "{mode:?} after slides"
        );

        let w = bridge.after_input(
            &mut api,
            &course,
            &state,
            &[
                Effect::Score {
                    raw: 40,
                    max: 100,
                    percent: 40,
                    status: CompletionStatus::Failed,
                },
                Effect::Completion {
                    status: CompletionStatus::Failed,
                },
            ],
            200,
        );
        assert!(w.is_empty(), "{mode:?}: {w:?}");
        assert_eq!(
            api.get_value("cmi.core.lesson_status"),
            after_slides_then_fail,
            "{mode:?} slides-then-fail"
        );
        if matches!(mode, LmsStatus::Auto | LmsStatus::AutoKeepCompleted) {
            assert_eq!(api.get_value("cmi.core.score.raw"), "40");
        }

        let w = bridge.after_input(
            &mut api,
            &course,
            &state,
            &[
                Effect::Score {
                    raw: 90,
                    max: 100,
                    percent: 90,
                    status: CompletionStatus::Passed,
                },
                Effect::Completion {
                    status: CompletionStatus::Passed,
                },
            ],
            300,
        );
        assert!(w.is_empty(), "{mode:?}: {w:?}");
        assert_eq!(
            api.get_value("cmi.core.lesson_status"),
            after_pass,
            "{mode:?} after pass"
        );
        assert_eq!(api.get_value("cmi.core.score.raw"), "90");

        // Retry pass (90) -> fail (20) or bare Completed: never downgrades.
        let _ = bridge.after_input(
            &mut api,
            &course,
            &state,
            &[
                Effect::Score {
                    raw: 20,
                    max: 100,
                    percent: 20,
                    status: CompletionStatus::Failed,
                },
                Effect::Completion {
                    status: CompletionStatus::Completed,
                },
            ],
            400,
        );
        assert_eq!(api.get_value("cmi.core.lesson_status"), after_pass);
        assert_eq!(api.get_value("cmi.core.score.raw"), "90");
        let w = bridge.finish_session(&mut api, 500);
        assert!(w.is_empty(), "{mode:?} finish: {w:?}");
        assert!(
            api.borrow().violations().is_empty(),
            "{mode:?}: {:?}",
            api.borrow().violations()
        );

        // 2. Same-batch [Score(40, Failed), Completion(Failed), Completion(Completed)].
        let mut api2 = crate::strict_adapters::StrictScorm12Adapter::new();
        let mut bridge2 = LmsBridge::new();
        let _ = bridge2.start(&mut api2, &course);
        let _ = bridge2.after_input(
            &mut api2,
            &course,
            &state,
            &[
                Effect::Score {
                    raw: 40,
                    max: 100,
                    percent: 40,
                    status: CompletionStatus::Failed,
                },
                Effect::Completion {
                    status: CompletionStatus::Failed,
                },
                Effect::Completion {
                    status: CompletionStatus::Completed,
                },
            ],
            100,
        );
        assert_eq!(
            api2.get_value("cmi.core.lesson_status"),
            after_batch,
            "{mode:?} fail+slides batch"
        );
        assert_eq!(api2.get_value("cmi.core.score.raw"), "40");
        let _ = bridge2.finish_session(&mut api2, 200);
        assert!(
            api2.borrow().violations().is_empty(),
            "{mode:?}: {:?}",
            api2.borrow().violations()
        );

        // 3. Resume after relaunch when already completed: never downgrades on fail.
        let mut relaunch_strict = coursecraft_strict_lms::StrictScorm12::new();
        relaunch_strict.seed_status(after_slides, Some("40"));
        let mut relaunch =
            crate::strict_adapters::StrictScorm12Adapter::from_strict(relaunch_strict);
        let mut bridge3 = LmsBridge::new();
        let (_, w) = bridge3.start(&mut relaunch, &course);
        assert!(w.is_empty(), "{mode:?} relaunch: {w:?}");
        let _ = bridge3.after_input(
            &mut relaunch,
            &course,
            &state,
            &[
                Effect::Score {
                    raw: 15,
                    max: 100,
                    percent: 15,
                    status: CompletionStatus::Failed,
                },
                Effect::Completion {
                    status: CompletionStatus::Incomplete,
                },
            ],
            100,
        );
        assert_eq!(
            relaunch.get_value("cmi.core.lesson_status"),
            after_relaunch,
            "{mode:?} relaunch no downgrade"
        );
        let _ = bridge3.finish_session(&mut relaunch, 200);
        assert!(
            relaunch.borrow().violations().is_empty(),
            "{mode:?} relaunch: {:?}",
            relaunch.borrow().violations()
        );
    }
}

#[test]
fn tr_09_scorm2004_monotonic_completion_and_success_status() {
    let course = hello_course();
    let state = PlayerState::default();

    let mut api = crate::strict_adapters::StrictScorm2004Adapter::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (_, w) = bridge.start(&mut api, &course);
    assert!(w.is_empty(), "{w:?}");

    // 1. Slides viewed -> completion_status = "completed", success_status untouched ("unknown").
    let w = bridge.after_input(
        &mut api,
        &course,
        &state,
        &[Effect::Completion {
            status: CompletionStatus::Completed,
        }],
        100,
    );
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(api.get_value("cmi.completion_status"), "completed");
    assert_eq!(api.get_value("cmi.success_status"), "unknown");

    // 2. Quiz fail (40%) -> completion stays "completed", success = "failed", score = 40 / 0.4.
    let w = bridge.after_input(
        &mut api,
        &course,
        &state,
        &[
            Effect::Score {
                raw: 40,
                max: 100,
                percent: 40,
                status: CompletionStatus::Failed,
            },
            Effect::Completion {
                status: CompletionStatus::Failed,
            },
        ],
        200,
    );
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(api.get_value("cmi.completion_status"), "completed");
    assert_eq!(api.get_value("cmi.success_status"), "failed");
    assert_eq!(api.get_value("cmi.score.raw"), "40");
    assert_eq!(api.get_value("cmi.score.scaled"), "0.4");

    // 3. Retry -> pass (90%) -> upgrades success_status "failed" -> "passed".
    let w = bridge.after_input(
        &mut api,
        &course,
        &state,
        &[
            Effect::Score {
                raw: 90,
                max: 100,
                percent: 90,
                status: CompletionStatus::Passed,
            },
            Effect::Completion {
                status: CompletionStatus::Passed,
            },
        ],
        300,
    );
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(api.get_value("cmi.completion_status"), "completed");
    assert_eq!(api.get_value("cmi.success_status"), "passed");
    assert_eq!(api.get_value("cmi.score.raw"), "90");
    assert_eq!(api.get_value("cmi.score.scaled"), "0.9");

    // 4. Later fail/incomplete never downgrades "passed" or "completed".
    let _ = bridge.after_input(
        &mut api,
        &course,
        &state,
        &[
            Effect::Score {
                raw: 20,
                max: 100,
                percent: 20,
                status: CompletionStatus::Failed,
            },
            Effect::Completion {
                status: CompletionStatus::Incomplete,
            },
        ],
        400,
    );
    assert_eq!(api.get_value("cmi.completion_status"), "completed");
    assert_eq!(api.get_value("cmi.success_status"), "passed");
    assert_eq!(api.get_value("cmi.score.raw"), "90");

    let w = bridge.finish_session(&mut api, 500);
    assert!(w.is_empty(), "{w:?}");
    assert!(
        api.borrow().violations().is_empty(),
        "{:?}",
        api.borrow().violations()
    );

    // 5. Resume preserves both and never downgrades.
    let persisted = api.borrow().export_persisted_json();
    let mut relaunch_strict = coursecraft_strict_lms::StrictScorm2004::new();
    relaunch_strict
        .import_persisted_json(&persisted)
        .expect("import persisted");
    let mut relaunch = crate::strict_adapters::StrictScorm2004Adapter::from_strict(relaunch_strict);
    let mut bridge2 = LmsBridge::for_standard(Standard::Scorm2004);
    let (_, w) = bridge2.start(&mut relaunch, &course);
    assert!(w.is_empty(), "{w:?}");
    let _ = bridge2.after_input(
        &mut relaunch,
        &course,
        &state,
        &[
            Effect::Score {
                raw: 10,
                max: 100,
                percent: 10,
                status: CompletionStatus::Failed,
            },
            Effect::Completion {
                status: CompletionStatus::Incomplete,
            },
        ],
        100,
    );
    assert_eq!(relaunch.get_value("cmi.completion_status"), "completed");
    assert_eq!(relaunch.get_value("cmi.success_status"), "passed");
    assert_eq!(relaunch.get_value("cmi.score.raw"), "90");
    let _ = bridge2.finish_session(&mut relaunch, 200);
    assert!(
        relaunch.borrow().violations().is_empty(),
        "{:?}",
        relaunch.borrow().violations()
    );
}

#[test]
fn tr_08_scorm12_cross_batch_fail_then_slides_viewed() {
    use coursecraft_course::LmsStatus;
    let state = PlayerState::default();
    let modes = [
        // Quiz result wins: viewing the remaining slides never hides the fail.
        (LmsStatus::Auto, "failed", "failed"),
        // Completion stays: viewing the remaining slides upgrades to completed.
        (LmsStatus::AutoKeepCompleted, "failed", "completed"),
        (LmsStatus::PassedIncomplete, "incomplete", "passed"),
        (LmsStatus::PassedFailed, "failed", "passed"),
        (LmsStatus::CompletedIncomplete, "incomplete", "completed"),
        (LmsStatus::CompletedFailed, "failed", "completed"),
    ];

    for (mode, after_fail, after_slides) in modes {
        let course = course_with_lms_status(mode);
        let mut api = crate::strict_adapters::StrictScorm12Adapter::new();
        let mut bridge = LmsBridge::new();
        let (_, w) = bridge.start(&mut api, &course);
        assert!(w.is_empty(), "{mode:?}: {w:?}");

        let _ = bridge.after_input(
            &mut api,
            &course,
            &state,
            &[
                Effect::Score {
                    raw: 40,
                    max: 100,
                    percent: 40,
                    status: CompletionStatus::Failed,
                },
                Effect::Completion {
                    status: CompletionStatus::Failed,
                },
            ],
            100,
        );
        assert_eq!(
            api.get_value("cmi.core.lesson_status"),
            after_fail,
            "{mode:?} fail alone"
        );
        assert_eq!(api.get_value("cmi.core.score.raw"), "40");

        let _ = bridge.after_input(
            &mut api,
            &course,
            &state,
            &[Effect::Completion {
                status: CompletionStatus::Completed,
            }],
            200,
        );
        assert_eq!(
            api.get_value("cmi.core.lesson_status"),
            after_slides,
            "{mode:?} fail then slides"
        );
        assert_eq!(api.get_value("cmi.core.score.raw"), "40");

        let _ = bridge.finish_session(&mut api, 300);
        assert!(
            api.borrow().violations().is_empty(),
            "{mode:?}: {:?}",
            api.borrow().violations()
        );
    }
}

#[test]
fn tr_09_scorm2004_ever_completed_blocks_incomplete_and_resumes() {
    let course = hello_course();
    let state = PlayerState::default();

    let mut api = crate::strict_adapters::StrictScorm2004Adapter::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (_, w) = bridge.start(&mut api, &course);
    assert!(w.is_empty(), "{w:?}");

    let _ = bridge.after_input(
        &mut api,
        &course,
        &state,
        &[Effect::Completion {
            status: CompletionStatus::Completed,
        }],
        100,
    );
    assert_eq!(api.get_value("cmi.completion_status"), "completed");
    assert_eq!(api.get_value("cmi.success_status"), "unknown");

    // Incomplete (both completion and score) while not yet passed must not downgrade completion_status.
    let _ = bridge.after_input(
        &mut api,
        &course,
        &state,
        &[
            Effect::Completion {
                status: CompletionStatus::Incomplete,
            },
            Effect::Score {
                raw: 0,
                max: 100,
                percent: 0,
                status: CompletionStatus::Incomplete,
            },
        ],
        150,
    );
    assert_eq!(api.get_value("cmi.completion_status"), "completed");
    assert_eq!(api.get_value("cmi.success_status"), "unknown");

    let _ = bridge.finish_session(&mut api, 200);
    assert!(api.borrow().violations().is_empty());

    // Resume when completed-only (not passed) seeds ever_completed and blocks Incomplete.
    let persisted = api.borrow().export_persisted_json();
    let mut strict = coursecraft_strict_lms::StrictScorm2004::new();
    strict
        .import_persisted_json(&persisted)
        .expect("import persisted");
    let mut relaunch = crate::strict_adapters::StrictScorm2004Adapter::from_strict(strict);
    let mut bridge2 = LmsBridge::for_standard(Standard::Scorm2004);
    let (_, w) = bridge2.start(&mut relaunch, &course);
    assert!(w.is_empty(), "{w:?}");

    let _ = bridge2.after_input(
        &mut relaunch,
        &course,
        &state,
        &[Effect::Completion {
            status: CompletionStatus::Incomplete,
        }],
        100,
    );
    assert_eq!(relaunch.get_value("cmi.completion_status"), "completed");
    assert_eq!(relaunch.get_value("cmi.success_status"), "unknown");

    let _ = bridge2.finish_session(&mut relaunch, 200);
    assert!(
        relaunch.borrow().violations().is_empty(),
        "{:?}",
        relaunch.borrow().violations()
    );
}

#[test]
fn m53_b38_truncate_counts_utf16_units_for_emojis() {
    // Each 😀 is 1 char / 4 UTF-8 bytes / 2 UTF-16 code units.
    // 200 emojis = 400 UTF-16 units; SCORM 2004 text limit is 250 UTF-16 units,
    // so truncation must stop at 125 emojis (250 UTF-16 units), not 200.
    let mut course = showcase_course();
    if let Some(question) = course
        .slide_mut("s-q-fi")
        .and_then(|slide| slide.question.as_mut())
    {
        question.prompt = "😀".repeat(200);
        question.accepted = vec!["😀".repeat(200)];
    }

    let state = answered_state("s-q-fi", LearnerResponse::Text("😀".repeat(200)), 1, true);
    let (api, warnings) = write_2004(&course, "s-q-fi", &state);
    assert!(warnings.is_empty(), "{warnings:?}");

    let learner = api
        .store
        .get("cmi.interactions.0.learner_response")
        .expect("learner_response");
    assert!(learner.encode_utf16().count() <= 250);
    assert_eq!(learner.encode_utf16().count(), 250);

    let desc = api
        .store
        .get("cmi.interactions.0.description")
        .expect("description");
    assert!(desc.encode_utf16().count() <= 250);
    assert_eq!(desc.encode_utf16().count(), 250);

    // Also verify SCORM 2004 location limit rejects >1000 UTF-16 units even when chars <= 1000.
    let mut loc_api = crate::strict_adapters::StrictScorm2004Adapter::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (_, w) = bridge.start(&mut loc_api, &course);
    assert!(w.is_empty(), "{w:?}");
    let emoji_loc = "😀".repeat(600); // 600 chars, 1200 UTF-16 units > 1000
    let w = bridge.after_input(
        &mut loc_api,
        &course,
        &state,
        &[Effect::SlideEntered { slide: emoji_loc }],
        10,
    );
    assert!(
        w.iter().any(|m| m.contains("location length 1200")),
        "{w:?}"
    );
}

#[test]
fn m53_b38_colliding_choice_ids_and_interaction_ids_pass_strict_scorm2004() {
    let mut course = showcase_course();
    if let Some(slide) = course.slide_mut("s-q-mr") {
        slide.id = "q.1".into();
        if let Some(question) = slide.question.as_mut() {
            question.choices = vec![
                coursecraft_course::Choice {
                    id: "opt.1".into(),
                    text: "One".into(),
                    correct: true,
                    points: 0,
                    feedback_layer: None,
                    picture: None,
                    frame: None,
                    object: None,
                },
                coursecraft_course::Choice {
                    id: "opt/1".into(),
                    text: "Two".into(),
                    correct: true,
                    points: 0,
                    feedback_layer: None,
                    picture: None,
                    frame: None,
                    object: None,
                },
            ];
        }
    }
    if let Some(slide) = course.slide_mut("s-q-mc") {
        slide.id = "q/1".into();
        if let Some(question) = slide.question.as_mut() {
            question.choices = vec![coursecraft_course::Choice {
                id: "a".into(),
                text: "A".into(),
                correct: true,
                points: 0,
                feedback_layer: None,
                picture: None,
                frame: None,
                object: None,
            }];
        }
    }

    let mut api = crate::strict_adapters::StrictScorm2004Adapter::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (_, w) = bridge.start(&mut api, &course);
    assert!(w.is_empty(), "{w:?}");

    let mut state1 = answered_state(
        "q.1",
        LearnerResponse::Choices(vec!["opt.1".into(), "opt/1".into()]),
        1,
        true,
    );
    let w1 = bridge.after_input(&mut api, &course, &state1, &[answered_effect("q.1")], 100);
    assert!(w1.is_empty(), "{w1:?}");

    state1.answers.insert(
        "q/1".into(),
        coursecraft_logic::Answer {
            attempts: 1,
            correct: true,
            points: 1,
        },
    );
    state1.last_response = Some(LearnerResponse::Choices(vec!["a".into()]));
    let w2 = bridge.after_input(&mut api, &course, &state1, &[answered_effect("q/1")], 200);
    assert!(w2.is_empty(), "{w2:?}");
    assert_ne!(
        api.get_value("cmi.interactions.0.id"),
        api.get_value("cmi.interactions.1.id")
    );
    let learner0 = api.get_value("cmi.interactions.0.learner_response");
    let parts: Vec<&str> = learner0.split("[,]").collect();
    assert_eq!(parts.len(), 2);
    assert_ne!(parts[0], parts[1]);
    assert_eq!(
        learner0,
        api.get_value("cmi.interactions.0.correct_responses.0.pattern")
    );

    let _ = bridge.finish_session(&mut api, 300);

    assert!(
        api.borrow().violations().is_empty(),
        "strict SCORM 2004 violations: {:?}",
        api.borrow().violations()
    );
}

#[test]
fn m53_b38_unique_sanitized_id_small_limit_terminates_and_long_choice_ids_pass_strict_2004() {
    use std::collections::HashSet;

    use crate::interaction::unique_sanitized_id;

    // Small max_len (< hash suffix length) must terminate quickly and produce distinct IDs.
    let mut seen = HashSet::new();
    let mut produced = HashSet::new();
    for raw in ["ab.1", "ab/1", "ab?1", "ab*1"] {
        let id = unique_sanitized_id(raw, &mut seen, 4);
        assert!(id.encode_utf16().count() <= 4, "id too long: {id}");
        assert!(produced.insert(id.clone()), "duplicate id: {id}");
    }
    let mut empty_seen = HashSet::new();
    assert_eq!(unique_sanitized_id("abc", &mut empty_seen, 0), "");

    // Choice IDs exceeding SCORM 2004's 250-unit short_identifier_type limit that collide
    // after truncation (plus an unknown colliding learner ID) must stay <= 250 and unique.
    let long_a = format!("{}.1", "c".repeat(255));
    let long_b = format!("{}/1", "c".repeat(255));
    let long_unknown = format!("{}?1", "c".repeat(255));
    let mut course = showcase_course();
    if let Some(question) = course
        .slide_mut("s-q-mr")
        .and_then(|slide| slide.question.as_mut())
    {
        question.choices = vec![
            coursecraft_course::Choice {
                id: long_a.clone(),
                text: "One".into(),
                correct: true,
                points: 0,
                feedback_layer: None,
                picture: None,
                frame: None,
                object: None,
            },
            coursecraft_course::Choice {
                id: long_b.clone(),
                text: "Two".into(),
                correct: true,
                points: 0,
                feedback_layer: None,
                picture: None,
                frame: None,
                object: None,
            },
        ];
    }

    let mut api = crate::strict_adapters::StrictScorm2004Adapter::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let (_, w) = bridge.start(&mut api, &course);
    assert!(w.is_empty(), "{w:?}");

    let state = answered_state(
        "s-q-mr",
        LearnerResponse::Choices(vec![long_a, long_b, long_unknown]),
        1,
        false,
    );
    let w1 = bridge.after_input(&mut api, &course, &state, &[answered_effect("s-q-mr")], 100);
    assert!(w1.is_empty(), "{w1:?}");

    let learner = api.get_value("cmi.interactions.0.learner_response");
    let parts: Vec<&str> = learner.split("[,]").collect();
    assert_eq!(parts.len(), 3);
    let unique_parts: HashSet<&str> = parts.iter().copied().collect();
    assert_eq!(unique_parts.len(), 3);
    assert!(parts.iter().all(|p| p.encode_utf16().count() <= 250));

    let _ = bridge.finish_session(&mut api, 200);
    assert!(
        api.borrow().violations().is_empty(),
        "strict SCORM 2004 violations: {:?}",
        api.borrow().violations()
    );
}

fn timed_answer<A: CmiApi>(api: &mut A, standard: Standard, course: &Course) {
    let mut bridge = LmsBridge::for_standard(standard);
    let _ = bridge.start(api, course);
    let state = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-b".into()]),
        1,
        true,
    );
    let entered = Effect::SlideEntered {
        slide: "s-q-mc".into(),
    };
    let _ = bridge.after_input(api, course, &state, &[entered], 1_000);
    // 2026-11-30 00:20:35 UTC, read on a clock one hour ahead of UTC.
    bridge.set_clock(crate::WallClock {
        unix_ms: 1_795_998_035_000,
        utc_offset_minutes: 60,
    });
    let _ = bridge.after_input(api, course, &state, &[answered_effect("s-q-mc")], 8_250);
}

#[test]
fn scorm12_interactions_report_latency_time_of_day_and_objective() {
    let course = showcase_course();
    let mut api = FakeApi::new();
    timed_answer(&mut api, Standard::Scorm12, &course);
    let get = |k: &str| api.store.get(k).cloned();
    assert_eq!(
        get("cmi.interactions.0.latency").as_deref(),
        Some("0000:00:07.25")
    );
    assert_eq!(get("cmi.interactions.0.time").as_deref(), Some("01:20:35"));
    assert_eq!(
        get("cmi.interactions.0.objectives.0.id"),
        Some(crate::interaction::label_of(&course.title))
    );
}

#[test]
fn scorm2004_interactions_report_latency_timestamp_and_objective() {
    let course = showcase_course();
    let mut api = Fake2004Api::new();
    timed_answer(&mut api, Standard::Scorm2004, &course);
    let get = |k: &str| api.store.get(k).cloned();
    assert_eq!(
        get("cmi.interactions.0.latency").as_deref(),
        Some("PT7.25S")
    );
    assert_eq!(
        get("cmi.interactions.0.timestamp").as_deref(),
        Some("2026-11-30T01:20:35+01:00")
    );
    assert!(get("cmi.interactions.0.objectives.0.id").is_some());
}

#[test]
fn labels_drop_accents_and_punctuation_and_fall_back_to_ids() {
    use crate::interaction::label_of;
    assert_eq!(
        label_of("Saldo positivo, ma in calo lavori d'ufficio"),
        "Saldo_positivo_ma_in_calo_lavori_d_ufficio"
    );
    assert_eq!(label_of("È già così"), "E_gia_cosi");
    assert_eq!(label_of("«»"), "");
    assert!(label_of(&"x".repeat(200)).chars().count() <= 64);

    // Two choices with the same text keep their ids.
    let mut course = showcase_course();
    if let Some(q) = course.slide_mut("s-q-mc").and_then(|s| s.question.as_mut()) {
        for c in &mut q.choices {
            c.text = "Same".into();
        }
    }
    let state = answered_state(
        "s-q-mc",
        LearnerResponse::Choices(vec!["mc-b".into()]),
        1,
        true,
    );
    let record = interaction_record(&course, "s-q-mc", &state).expect("record");
    assert_eq!(record.learner, Response::Ids(vec!["mc_b".into()]));
}

#[test]
fn scorm2004_location_and_suspend_stay_on_the_base_slide_inside_a_lightbox() {
    let course = Course::from_json(
        r#"{ "schema_version": 1, "id": "lb", "title": "LB",
        "variables": [{ "name": "v", "value": 0 }],
        "scenes": [{ "id": "sc", "title": "Sc", "slides": [
          { "id": "base", "title": "Base", "duration_ms": 1000,
            "objects": [{ "id": "open", "kind": { "type": "button", "label": "Open" },
                "frame": { "x": 0, "y": 0, "w": 10, "h": 10 } }],
            "triggers": [{ "action": { "action": "lightbox_slide", "slide": "box" },
                "when": { "event": "click", "object": "open" } }] },
          { "id": "box", "title": "Box", "duration_ms": 1000,
            "objects": [{ "id": "set", "kind": { "type": "button", "label": "Set" },
                "frame": { "x": 0, "y": 0, "w": 10, "h": 10 } }],
            "triggers": [{ "action": { "action": "set_variable", "variable": "v", "value": 5 },
                "when": { "event": "click", "object": "set" } }] } ] }] }"#,
    )
    .expect("lightbox course");
    let mut player = Player::new(&course).expect("player");
    let mut api = Fake2004Api::new();
    let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
    let _ = bridge.start(&mut api, &course);
    for input in [
        Input::Start,
        Input::Click {
            object: "open".into(),
        },
        Input::Click {
            object: "set".into(),
        },
    ] {
        let effects = player.handle(&input);
        let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
        assert!(warnings.is_empty(), "{warnings:?}");
    }
    assert!(player.lightbox_open());
    assert_eq!(
        api.store.get("cmi.location").map(String::as_str),
        Some("base")
    );
    let suspend = api.store.get("cmi.suspend_data").expect("suspend data");
    let state = coursecraft_logic::decode_suspend(&course, suspend).expect("decode");
    assert_eq!(state.slide, course.slide_index("base").expect("base"));
    assert!(state.lightbox.is_none());
    assert_eq!(state.variables.get("v"), Some(&Value::Number(5.0)));
}

#[test]
fn m69_s7_with_lms_status_survives_start() {
    use coursecraft_course::LmsStatus;
    let state = PlayerState::default();
    let completion = [Effect::Completion {
        status: CompletionStatus::Completed,
    }];
    // (course's saved mode, explicit override, lesson_status after completion)
    let cases = [
        (
            LmsStatus::CompletedFailed,
            Some(LmsStatus::PassedIncomplete),
            "passed",
        ),
        (LmsStatus::PassedFailed, Some(LmsStatus::Auto), "completed"),
        (LmsStatus::PassedFailed, None, "passed"),
    ];
    for (saved, over, expected) in cases {
        let course = course_with_lms_status(saved);
        let mut api = crate::strict_adapters::StrictScorm12Adapter::new();
        let mut bridge = LmsBridge::new();
        if let Some(mode) = over {
            bridge = bridge.with_lms_status(mode);
        }
        let _ = bridge.start(&mut api, &course);
        let _ = bridge.after_input(&mut api, &course, &state, &completion, 100);
        assert_eq!(
            api.get_value("cmi.core.lesson_status"),
            expected,
            "{saved:?} / {over:?}"
        );
    }
}

#[test]
fn restart_writes_fresh_suspend_data_and_commits() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "restart-lms",
            "title": "Restart",
            "variables": [{ "name": "count", "value": 1 }],
            "scenes": [{
                "id": "sc",
                "title": "Main",
                "slides": [
                    {
                        "id": "s1",
                        "title": "One",
                        "objects": [
                            { "id": "next", "kind": { "type": "button", "label": "Next" }, "frame": { "x": 0, "y": 0, "w": 100, "h": 40 } },
                            { "id": "set", "kind": { "type": "button", "label": "Set" }, "frame": { "x": 0, "y": 50, "w": 100, "h": 40 } }
                        ],
                        "triggers": [
                            { "action": { "action": "jump_to_slide", "target": "next" }, "when": { "event": "click", "object": "next" } },
                            { "action": { "action": "set_variable", "variable": "count", "op": "assign", "value": 7 }, "when": { "event": "click", "object": "set" } }
                        ]
                    },
                    {
                        "id": "s2",
                        "title": "Two",
                        "objects": [
                            { "id": "restart", "kind": { "type": "button", "label": "Restart" }, "frame": { "x": 0, "y": 0, "w": 100, "h": 40 } }
                        ],
                        "triggers": [
                            { "action": { "action": "restart_course" }, "when": { "event": "click", "object": "restart" } }
                        ]
                    }
                ]
            }]
        })
        .to_string(),
    )
    .expect("valid restart course");
    let mut player = Player::new(&course).expect("player");
    let mut api = FakeApi::new();
    let mut bridge = LmsBridge::new();
    let _ = bridge.start(&mut api, &course);
    for input in [Input::Start, click("set"), click("next")] {
        let effects = player.handle(&input);
        let _ = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
    }
    let effects = player.handle(&click("restart"));
    assert!(effects.contains(&Effect::Restarted), "{effects:?}");
    let calls_before = api.calls.len();
    let warnings = bridge.after_input(&mut api, &course, player.state(), &effects, 0);
    assert!(warnings.is_empty(), "{warnings:?}");
    let new_calls = &api.calls[calls_before..];
    let suspend_at = new_calls
        .iter()
        .rposition(|c| matches!(c, Call::SetValue(k, _) if k == "cmi.suspend_data"))
        .expect("suspend_data written");
    let commit_at = new_calls
        .iter()
        .rposition(|c| *c == Call::Commit)
        .expect("committed");
    assert!(suspend_at < commit_at);
    assert!(!bridge.is_finished());
    let saved = api.store.get("cmi.suspend_data").expect("saved");
    let state = coursecraft_logic::decode_suspend(&course, saved).expect("decodes");
    assert_eq!(state.slide, 0);
    assert_eq!(state.visited.len(), 1);
    assert!(state.visited.contains("s1"));
    assert_eq!(state.variables.get("count"), Some(&Value::Number(1.0)));
    assert_eq!(
        api.store
            .get("cmi.core.lesson_location")
            .map(String::as_str),
        Some("s1")
    );
}

#[test]
fn m89_scorm2004_never_lowers_a_finished_status_on_reopen() {
    let course = hello_course();
    // (completion_status, success_status) a reopened finished course can carry.
    let reopened = [
        ("completed", "passed"),
        ("completed", "unknown"),
        ("completed", "failed"),
        ("incomplete", "passed"),
        ("unknown", "passed"),
        ("not attempted", "passed"),
        ("incomplete", "failed"),
    ];
    let state = PlayerState::default();
    for (completion, success) in reopened {
        let mut api = Fake2004Api::new();
        api.store
            .insert("cmi.completion_status".into(), completion.into());
        api.store
            .insert("cmi.success_status".into(), success.into());
        let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
        let _ = bridge.start(&mut api, &course);
        let effects = [
            Effect::Completion {
                status: CompletionStatus::Incomplete,
            },
            Effect::Score {
                raw: 2,
                max: 10,
                percent: 20,
                status: CompletionStatus::Failed,
            },
            Effect::Completion {
                status: CompletionStatus::Incomplete,
            },
        ];
        for effect in effects {
            let _ = bridge.after_input(&mut api, &course, &state, &[effect], 0);
        }
        // Writing `incomplete` over an `incomplete` status lowers nothing; only a
        // completed or passed course must never see it.
        let finished = completion == "completed" || success == "passed";
        let lowered = finished
            && api.calls.iter().any(|call| {
                matches!(
                    call,
                    Call::SetValue(key, value)
                        if key == "cmi.completion_status" && value == "incomplete"
                )
            });
        assert!(
            !lowered,
            "{completion}/{success}: wrote incomplete over a finished status: {:?}",
            api.calls
        );
        // A passed course stays passed.
        if success == "passed" {
            assert_eq!(
                api.store.get("cmi.success_status").map(String::as_str),
                Some("passed"),
                "{completion}/{success}"
            );
        }
    }
}

#[test]
fn m89_checkpoint_commits_without_finishing_and_finish_still_runs_once() {
    for standard in [Standard::Scorm12, Standard::Scorm2004] {
        let course = hello_course();
        let mut api = FakeApi::new();
        let mut bridge = LmsBridge::for_standard(standard);
        let _ = bridge.start(&mut api, &course);
        api.calls.clear();

        let warnings = bridge.checkpoint(&mut api, 5_000);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(api.calls.contains(&Call::Commit), "{standard:?}");
        assert!(
            !api.calls.contains(&Call::Finish),
            "{standard:?}: a checkpoint must not terminate: {:?}",
            api.calls
        );
        // Checkpointing twice is fine and still never finishes.
        let _ = bridge.checkpoint(&mut api, 6_000);
        assert!(!api.calls.contains(&Call::Finish));

        // The real end still runs exactly once.
        let _ = bridge.finish_session(&mut api, 7_000);
        let _ = bridge.finish_session(&mut api, 7_000);
        let finishes = api.calls.iter().filter(|c| **c == Call::Finish).count();
        assert_eq!(finishes, 1, "{standard:?}");
        // After the end a checkpoint writes nothing.
        let before = api.calls.len();
        assert!(bridge.checkpoint(&mut api, 8_000).is_empty());
        assert_eq!(api.calls.len(), before);
    }
}
