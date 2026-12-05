//! Wasm-safe, reusable Pretend LMS session for testing courses against
//! [`coursecraft_strict_lms`] via the real [`coursecraft_lms`] bridges.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use coursecraft_course::Course;
use coursecraft_lms::strict_adapters::{
    StrictScorm12Adapter, StrictScorm2004Adapter, dispatch_lrs_request, lrs_method_str,
};
use coursecraft_lms::{
    LmsBridge, LrsApi, LrsRequest, LrsResponse, PROGRESS_INTERVAL_MS, SUSPEND_LIMIT,
    SUSPEND_LIMIT_2004, StartPlan, XapiBridge,
};
use coursecraft_logic::{Effect, Player, PlayerState, decode_suspend, encode_suspend};
use coursecraft_scorm::Standard;
use coursecraft_strict_lms::{
    Flavor as StrictFlavor, LaunchSpec, Scorm12Config, Scorm2004Config, StrictLrs, StrictScorm12,
    StrictScorm2004, Violation, build_cmi5_launch_data,
};
use coursecraft_xapi::{Flavor, LaunchParams, activity_id_for};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const MAX_RAW_CALLS: usize = 500;
const CMI5_XAPI_SUSPEND_LIMIT: usize = 64_000;
const REGISTRATION_ID: &str = "11111111-1111-4111-8111-111111111111";

/// LMS/LRS standard simulated by [`PretendLmsSession`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LmsTestStandard {
    #[default]
    Scorm12,
    Scorm2004,
    Cmi5,
    Xapi,
}

impl LmsTestStandard {
    /// Map a publish target stem (`"scorm12"`, `"scorm2004"`, `"cmi5"`, `"xapi"`) to a standard.
    #[must_use]
    pub fn from_publish_stem(stem: &str) -> Self {
        match stem {
            "scorm2004" => Self::Scorm2004,
            "cmi5" => Self::Cmi5,
            "xapi" => Self::Xapi,
            _ => Self::Scorm12,
        }
    }

    /// Human-readable label for UI and reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Scorm12 => "SCORM 1.2",
            Self::Scorm2004 => "SCORM 2004",
            Self::Cmi5 => "cmi5",
            Self::Xapi => "xAPI",
        }
    }

    /// Suspend-data character limit for this standard.
    #[must_use]
    pub const fn suspend_limit(self) -> usize {
        match self {
            Self::Scorm12 => SUSPEND_LIMIT,
            Self::Scorm2004 => SUSPEND_LIMIT_2004,
            Self::Cmi5 | Self::Xapi => CMI5_XAPI_SUSPEND_LIMIT,
        }
    }
}

/// Latest reported answer for a question slide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReportedInteraction {
    pub id: String,
    pub kind: String,
    pub response: String,
    pub result: String,
}

/// A strict-LMS specification violation or bridge warning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LmsViolationView {
    pub standard: String,
    pub rule: String,
    pub element: String,
    pub message: String,
    pub error_code: Option<String>,
}

/// Recorded raw API or HTTP call made against the strict LMS/LRS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RawLmsCall {
    pub index: usize,
    pub method: String,
    pub args: Vec<String>,
    pub result: String,
    pub error_code: String,
}

/// Result of closing and reopening the LMS session to verify resume fidelity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResumeCheckResult {
    pub ok: bool,
    pub expected_slide: String,
    pub restored_slide: String,
    pub variables_match: bool,
    pub answers_match: bool,
    pub detail: String,
}

/// Read-only status snapshot of the simulated LMS/LRS session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LmsStatusSnapshot {
    pub standard: LmsTestStandard,
    pub completion: String,
    pub outcome: String,
    pub score_percent: Option<u8>,
    pub location: String,
    pub suspend_len: usize,
    pub suspend_limit: usize,
    pub suspend_overflow: bool,
    pub interactions: Vec<ReportedInteraction>,
    pub violations: Vec<LmsViolationView>,
    pub raw_calls: Vec<RawLmsCall>,
}

#[derive(Clone)]
struct StrictLrsApi {
    lrs: Rc<RefCell<StrictLrs>>,
    responses: Vec<LrsResponse>,
    seq: Rc<Cell<u32>>,
    calls: Rc<RefCell<Vec<RawLmsCall>>>,
}

impl StrictLrsApi {
    fn new(
        lrs: Rc<RefCell<StrictLrs>>,
        seq: Rc<Cell<u32>>,
        calls: Rc<RefCell<Vec<RawLmsCall>>>,
    ) -> Self {
        Self {
            lrs,
            responses: Vec::new(),
            seq,
            calls,
        }
    }

    fn record_call(&self, method: &str, url: &str, status: u16) {
        let mut calls = self.calls.borrow_mut();
        let index = calls.last().map_or(1, |c| c.index.saturating_add(1));
        calls.push(RawLmsCall {
            index,
            method: method.to_owned(),
            args: vec![url.to_owned()],
            result: status.to_string(),
            error_code: if status < 400 {
                "0".to_owned()
            } else {
                status.to_string()
            },
        });
        if calls.len() > MAX_RAW_CALLS {
            let overflow = calls.len().saturating_sub(MAX_RAW_CALLS);
            calls.drain(..overflow);
        }
    }
}

impl LrsApi for StrictLrsApi {
    fn send(&mut self, request: LrsRequest) {
        let method = lrs_method_str(request.method);
        let resp = dispatch_lrs_request(&mut self.lrs.borrow_mut(), &request);
        self.record_call(method, &request.url, resp.status);
        self.responses.push(LrsResponse {
            id: request.id,
            status: resp.status,
            body: String::from_utf8_lossy(&resp.body).into_owned(),
        });
    }

    fn poll(&mut self) -> Vec<LrsResponse> {
        std::mem::take(&mut self.responses)
    }

    fn now_iso(&mut self) -> String {
        "2026-11-21T12:00:00Z".to_owned()
    }

    fn new_uuid(&mut self) -> String {
        let next = self.seq.get().wrapping_add(1);
        self.seq.set(next);
        format!("00000000-0000-4000-8000-{next:012x}")
    }
}

enum Backend {
    Scorm12 {
        store: Rc<RefCell<StrictScorm12>>,
        api: StrictScorm12Adapter,
        bridge: LmsBridge,
    },
    Scorm2004 {
        store: Rc<RefCell<StrictScorm2004>>,
        api: StrictScorm2004Adapter,
        bridge: LmsBridge,
    },
    Lrs {
        store: Rc<RefCell<StrictLrs>>,
        api: StrictLrsApi,
        bridge: Box<XapiBridge>,
        flavor: Flavor,
        activity_id: String,
        actor: Value,
        calls: Rc<RefCell<Vec<RawLmsCall>>>,
    },
}

/// Reusable simulated LMS/LRS session backed by `coursecraft-strict-lms`.
pub struct PretendLmsSession {
    standard: LmsTestStandard,
    backend: Backend,
    bridge_warnings: Vec<String>,
    suspend_overflow: bool,
    peak_suspend_len: usize,
    last_location: String,
    synthetic_now_ms: u64,
    uuid_seq: Rc<Cell<u32>>,
    launch_seq: u32,
}

impl PretendLmsSession {
    /// Start a new simulated LMS/LRS session for `course` under `standard`.
    ///
    /// Every `course` passed to a session is the course the player plays: the authored
    /// course resolved with [`Course::for_play`], so suspend data names master objects.
    #[must_use]
    pub fn new(standard: LmsTestStandard, course: &Course) -> Self {
        let uuid_seq = Rc::new(Cell::new(0));
        let mut bridge_warnings = Vec::new();
        let backend = match standard {
            LmsTestStandard::Scorm12 => {
                let config = Scorm12Config {
                    mastery_score: course.quiz.map(|q| f64::from(q.passing_percent.min(100))),
                    clear_on_normal_exit: false,
                    ..Scorm12Config::default()
                };
                let store = Rc::new(RefCell::new(StrictScorm12::with_config(config)));
                let mut api = StrictScorm12Adapter::from_shared(Rc::clone(&store));
                let mut bridge = LmsBridge::for_standard(Standard::Scorm12);
                let (_plan, warnings) = bridge.start(&mut api, course);
                bridge_warnings.extend(warnings);
                Backend::Scorm12 { store, api, bridge }
            }
            LmsTestStandard::Scorm2004 => {
                let config = Scorm2004Config {
                    scaled_passing_score: course
                        .quiz
                        .map(|q| f64::from(q.passing_percent.min(100)) / 100.0),
                    clear_on_normal_exit: false,
                    ..Scorm2004Config::default()
                };
                let store = Rc::new(RefCell::new(StrictScorm2004::with_config(config)));
                let mut api = StrictScorm2004Adapter::from_shared(Rc::clone(&store));
                let mut bridge = LmsBridge::for_standard(Standard::Scorm2004);
                let (_plan, warnings) = bridge.start(&mut api, course);
                bridge_warnings.extend(warnings);
                Backend::Scorm2004 { store, api, bridge }
            }
            LmsTestStandard::Cmi5 => {
                let store = Rc::new(RefCell::new(StrictLrs::new()));
                let calls = Rc::new(RefCell::new(Vec::new()));
                let mut api =
                    StrictLrsApi::new(Rc::clone(&store), Rc::clone(&uuid_seq), Rc::clone(&calls));
                let activity_id = activity_id_for(&course.id);
                let actor = default_actor();
                let (mut bridge, warnings) = start_lrs_bridge(
                    &store,
                    &mut api,
                    course,
                    Flavor::Cmi5,
                    &activity_id,
                    &actor,
                    1,
                );
                bridge_warnings.extend(warnings);
                let _ = drain_handshake(&mut bridge, &mut api, course, &mut bridge_warnings);
                Backend::Lrs {
                    store,
                    api,
                    bridge: Box::new(bridge),
                    flavor: Flavor::Cmi5,
                    activity_id,
                    actor,
                    calls,
                }
            }
            LmsTestStandard::Xapi => {
                let store = Rc::new(RefCell::new(StrictLrs::new()));
                let calls = Rc::new(RefCell::new(Vec::new()));
                let mut api =
                    StrictLrsApi::new(Rc::clone(&store), Rc::clone(&uuid_seq), Rc::clone(&calls));
                let activity_id = activity_id_for(&course.id);
                let actor = default_actor();
                let (mut bridge, warnings) = start_lrs_bridge(
                    &store,
                    &mut api,
                    course,
                    Flavor::Xapi,
                    &activity_id,
                    &actor,
                    1,
                );
                bridge_warnings.extend(warnings);
                let _ = drain_handshake(&mut bridge, &mut api, course, &mut bridge_warnings);
                Backend::Lrs {
                    store,
                    api,
                    bridge: Box::new(bridge),
                    flavor: Flavor::Xapi,
                    activity_id,
                    actor,
                    calls,
                }
            }
        };

        Self {
            standard,
            backend,
            bridge_warnings,
            suspend_overflow: false,
            peak_suspend_len: 0,
            last_location: String::new(),
            synthetic_now_ms: 100,
            uuid_seq,
            launch_seq: 1,
        }
    }

    /// Feed player effects from one input into the LMS/LRS bridge.
    pub fn on_effects(
        &mut self,
        course: &Course,
        player: &Player<'_>,
        effects: &[Effect],
        elapsed_ms: u64,
    ) {
        for effect in effects {
            if let Effect::SlideEntered { slide } = effect {
                self.last_location = slide.clone();
            }
        }
        let encoded_len = encode_suspend(course, player.state()).len();
        self.peak_suspend_len = self.peak_suspend_len.max(encoded_len);
        if encoded_len > self.standard.suspend_limit() {
            self.suspend_overflow = true;
        }

        let warnings = match &mut self.backend {
            Backend::Scorm12 { api, bridge, .. } => {
                bridge.after_input(api, course, player.state(), effects, elapsed_ms)
            }
            Backend::Scorm2004 { api, bridge, .. } => {
                bridge.after_input(api, course, player.state(), effects, elapsed_ms)
            }
            Backend::Lrs { api, bridge, .. } => {
                let mut w = bridge.after_input(
                    api,
                    course,
                    player.state(),
                    effects,
                    elapsed_ms,
                    self.synthetic_now_ms,
                );
                // Advance past PROGRESS_INTERVAL_MS so progress PUTs flush immediately.
                self.synthetic_now_ms = self
                    .synthetic_now_ms
                    .max(elapsed_ms)
                    .saturating_add(PROGRESS_INTERVAL_MS + 1);
                for _ in 0..3 {
                    let tick = bridge.tick(api, course, self.synthetic_now_ms);
                    w.extend(tick.warnings);
                    self.synthetic_now_ms = self.synthetic_now_ms.saturating_add(10);
                }
                w
            }
        };

        self.record_bridge_warnings(warnings);
    }

    fn record_bridge_warnings(&mut self, warnings: Vec<String>) {
        for warning in warnings {
            if (warning.contains("suspend_data") || warning.contains("progress body"))
                && warning.contains("exceeds limit")
            {
                self.suspend_overflow = true;
            }
            self.bridge_warnings.push(warning);
        }
    }

    /// Close the current LMS/LRS session, reopen against the same persistent store,
    /// and verify that resume restores slide, variables, and answers.
    ///
    /// # Errors
    /// Returns an error string if the player cannot be resumed or initialized.
    pub fn close_and_reopen(
        &mut self,
        course: &Course,
        player: &Player<'_>,
        elapsed_ms: u64,
    ) -> Result<(PlayerState, ResumeCheckResult), String> {
        let expected_slide = player
            .current_slide()
            .map(|s| s.id.clone())
            .unwrap_or_default();
        let expected_vars = player.state().variables.clone();
        let expected_answers = player.state().answers.clone();

        // Resolving an already resolved course borrows it, so this costs nothing in the preview.
        let course = &*course.for_play();
        let plan = self.finish_and_relaunch(course, player.state(), elapsed_ms);
        let resumed_player = match plan.resume {
            Some(saved) => Player::resume(course, saved)
                .map_err(|issues| format!("resume failed with {} issue(s)", issues.len()))?,
            None => Player::new(course)
                .map_err(|issues| format!("fresh start failed with {} issue(s)", issues.len()))?,
        };

        let restored_slide = resumed_player
            .current_slide()
            .map(|s| s.id.clone())
            .unwrap_or_default();
        self.last_location = restored_slide.clone();
        let variables_match = resumed_player.state().variables == expected_vars;
        let answers_match = resumed_player.state().answers == expected_answers;
        let ok = restored_slide == expected_slide && variables_match && answers_match;
        let detail = if ok {
            format!("Resumed on slide {restored_slide} with matching variables and answers.")
        } else {
            format!(
                "Expected slide '{expected_slide}', got '{restored_slide}' (variables match: {variables_match}, answers match: {answers_match})."
            )
        };

        Ok((
            resumed_player.state().clone(),
            ResumeCheckResult {
                ok,
                expected_slide,
                restored_slide,
                variables_match,
                answers_match,
                detail,
            },
        ))
    }

    fn finish_and_relaunch(
        &mut self,
        course: &Course,
        state: &PlayerState,
        elapsed_ms: u64,
    ) -> StartPlan {
        let (plan, warnings) = match &mut self.backend {
            Backend::Scorm12 { store, api, bridge } => {
                let mut warnings = bridge.finish_session(api, elapsed_ms);
                store.borrow_mut().relaunch();
                let mut next_bridge = LmsBridge::for_standard(Standard::Scorm12);
                let (plan, start_warnings) = next_bridge.start(api, course);
                warnings.extend(start_warnings);
                *bridge = next_bridge;
                (plan, warnings)
            }
            Backend::Scorm2004 { store, api, bridge } => {
                let mut warnings = bridge.finish_session(api, elapsed_ms);
                store.borrow_mut().relaunch();
                let mut next_bridge = LmsBridge::for_standard(Standard::Scorm2004);
                let (plan, start_warnings) = next_bridge.start(api, course);
                warnings.extend(start_warnings);
                *bridge = next_bridge;
                (plan, warnings)
            }
            Backend::Lrs {
                store,
                api,
                bridge,
                flavor,
                activity_id,
                actor,
                calls,
            } => {
                let mut warnings = bridge.finish_session(api, course, Some(state), elapsed_ms);
                self.launch_seq = self.launch_seq.saturating_add(1);
                let mut next_api = StrictLrsApi::new(
                    Rc::clone(store),
                    Rc::clone(&self.uuid_seq),
                    Rc::clone(calls),
                );
                let (mut next_bridge, start_warnings) = start_lrs_bridge(
                    store,
                    &mut next_api,
                    course,
                    *flavor,
                    activity_id,
                    actor,
                    self.launch_seq,
                );
                warnings.extend(start_warnings);
                let plan = drain_handshake(&mut next_bridge, &mut next_api, course, &mut warnings);
                *api = next_api;
                **bridge = next_bridge;
                (
                    plan.unwrap_or(StartPlan {
                        resume: None,
                        learner_name: None,
                    }),
                    warnings,
                )
            }
        };
        self.record_bridge_warnings(warnings);
        plan
    }

    /// Read a non-mutating status snapshot directly from the strict LMS/LRS store.
    #[must_use]
    pub fn snapshot(&self, course: &Course) -> LmsStatusSnapshot {
        match &self.backend {
            Backend::Scorm12 { store, .. } => self.snapshot_scorm12(&store.borrow()),
            Backend::Scorm2004 { store, .. } => self.snapshot_scorm2004(&store.borrow()),
            Backend::Lrs {
                store,
                activity_id,
                actor,
                calls,
                ..
            } => self.snapshot_lrs(course, &store.borrow(), activity_id, actor, &calls.borrow()),
        }
    }

    /// Peak encoded suspend-data character length observed in this session.
    #[must_use]
    pub const fn peak_suspend_len(&self) -> usize {
        self.peak_suspend_len
    }

    fn snapshot_scorm12(&self, store: &StrictScorm12) -> LmsStatusSnapshot {
        let snap = store.snapshot();
        let lesson_status = snap
            .get("lesson_status")
            .and_then(Value::as_str)
            .unwrap_or("not attempted")
            .to_owned();
        let outcome = match lesson_status.as_str() {
            "passed" => "passed",
            "failed" => "failed",
            _ => "not decided",
        }
        .to_owned();
        let score_percent = snap
            .pointer("/score/raw")
            .and_then(Value::as_str)
            .and_then(parse_percent_str);
        let location = snap
            .get("lesson_location")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let suspend_len = snap
            .get("suspend_data")
            .and_then(Value::as_str)
            .map_or(0, str::len);
        let interactions = extract_scorm12_interactions(snap.get("interactions"));
        let violations =
            collect_violations(self.standard, store.violations(), &self.bridge_warnings);
        let raw_calls = tail_calls(store.calls());
        let suspend_limit = self.standard.suspend_limit();

        LmsStatusSnapshot {
            standard: self.standard,
            completion: lesson_status,
            outcome,
            score_percent,
            location,
            suspend_len,
            suspend_limit,
            suspend_overflow: self.suspend_overflow || suspend_len > suspend_limit,
            interactions,
            violations,
            raw_calls,
        }
    }

    fn snapshot_scorm2004(&self, store: &StrictScorm2004) -> LmsStatusSnapshot {
        let snap = store.snapshot();
        let completion = snap
            .get("completion_status")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();
        let outcome = snap
            .get("success_status")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();
        let score_percent = snap
            .pointer("/score/raw")
            .and_then(Value::as_str)
            .and_then(parse_percent_str)
            .or_else(|| {
                snap.pointer("/score/scaled")
                    .and_then(Value::as_str)
                    .and_then(parse_scaled_percent_str)
            });
        let location = snap
            .get("location")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let suspend_len = snap
            .get("suspend_data")
            .and_then(Value::as_str)
            .map_or(0, str::len);
        let interactions = extract_scorm2004_interactions(snap.get("interactions"));
        let violations =
            collect_violations(self.standard, store.violations(), &self.bridge_warnings);
        let raw_calls = tail_calls(store.calls());
        let suspend_limit = self.standard.suspend_limit();

        LmsStatusSnapshot {
            standard: self.standard,
            completion,
            outcome,
            score_percent,
            location,
            suspend_len,
            suspend_limit,
            suspend_overflow: self.suspend_overflow || suspend_len > suspend_limit,
            interactions,
            violations,
            raw_calls,
        }
    }

    fn snapshot_lrs(
        &self,
        course: &Course,
        store: &StrictLrs,
        activity_id: &str,
        actor: &Value,
        calls: &[RawLmsCall],
    ) -> LmsStatusSnapshot {
        let mut completed = false;
        let mut outcome = "not reported".to_owned();
        let mut score_percent = None;
        let mut interactions = Vec::new();

        for stmt in store.statements() {
            let verb = stmt
                .pointer("/verb/id")
                .and_then(Value::as_str)
                .unwrap_or("");
            if verb == "http://adlnet.gov/expapi/verbs/completed" {
                completed = true;
                if let Some(pct) = extract_xapi_score(stmt) {
                    score_percent = Some(pct);
                }
            } else if verb == "http://adlnet.gov/expapi/verbs/passed" {
                outcome = "passed".to_owned();
                if let Some(pct) = extract_xapi_score(stmt) {
                    score_percent = Some(pct);
                }
            } else if verb == "http://adlnet.gov/expapi/verbs/failed" {
                outcome = "failed".to_owned();
                if let Some(pct) = extract_xapi_score(stmt) {
                    score_percent = Some(pct);
                }
            } else if verb == "http://adlnet.gov/expapi/verbs/answered" {
                interactions.push(extract_xapi_interaction(stmt));
            }
        }

        let progress_bytes = store
            .get_state(
                "coursecraft.progress",
                activity_id,
                actor,
                Some(REGISTRATION_ID),
            )
            .unwrap_or_default();
        let progress_json: Option<Value> = serde_json::from_slice(progress_bytes).ok();
        let suspend_str = progress_json
            .as_ref()
            .and_then(|v| v.get("suspend"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let suspend_len = suspend_str.len();
        let location = if !self.last_location.is_empty() {
            self.last_location.clone()
        } else if !suspend_str.is_empty()
            && let play = course.for_play()
            && let Ok(decoded) = decode_suspend(&play, suspend_str)
            && let Ok(resumed) = Player::resume(&play, decoded)
            && let Some(slide) = resumed.current_slide()
        {
            slide.id.clone()
        } else {
            String::new()
        };

        let violations =
            collect_violations(self.standard, store.violations(), &self.bridge_warnings);
        let raw_calls = tail_raw_calls(calls);
        let suspend_limit = self.standard.suspend_limit();

        LmsStatusSnapshot {
            standard: self.standard,
            completion: if completed {
                "completed".to_owned()
            } else {
                "in progress".to_owned()
            },
            outcome,
            score_percent,
            location,
            suspend_len,
            suspend_limit,
            suspend_overflow: self.suspend_overflow || suspend_len > suspend_limit,
            interactions,
            violations,
            raw_calls,
        }
    }
}

fn default_actor() -> Value {
    json!({
        "objectType": "Agent",
        "account": { "homePage": "https://lms.example", "name": "learner" },
        "name": "Test Learner",
    })
}

fn cmi5_move_on_and_mastery(course: &Course) -> (&'static str, Option<f64>) {
    let quiz_mastery = || {
        course
            .quiz
            .map(|q| f64::from(q.passing_percent.min(100)) / 100.0)
    };
    if course.tracking.is_default() {
        let mastery = quiz_mastery();
        let move_on = if mastery.is_some() {
            "Passed"
        } else {
            "Completed"
        };
        return (move_on, mastery);
    }
    match (&course.tracking.slides_viewed, &course.tracking.quiz) {
        (Some(_), None) => ("Completed", None),
        (None, Some(_)) => match quiz_mastery() {
            Some(score) => ("Passed", Some(score)),
            None => ("Completed", None),
        },
        (Some(_), Some(_)) => ("CompletedOrPassed", quiz_mastery()),
        (None, None) => {
            let mastery = quiz_mastery();
            let move_on = if mastery.is_some() {
                "Passed"
            } else {
                "Completed"
            };
            (move_on, mastery)
        }
    }
}

fn start_lrs_bridge(
    store: &Rc<RefCell<StrictLrs>>,
    api: &mut StrictLrsApi,
    course: &Course,
    flavor: Flavor,
    activity_id: &str,
    actor: &Value,
    launch_seq: u32,
) -> (XapiBridge, Vec<String>) {
    let session_id = format!("sess-{launch_seq}");
    let (move_on, mastery_score) = cmi5_move_on_and_mastery(course);
    let (strict_flavor, fetch_id, auth_token, launch_doc) = match flavor {
        Flavor::Cmi5 => {
            let fid = format!("f-{launch_seq}");
            let mut doc =
                build_cmi5_launch_data(activity_id, &session_id, "Normal", mastery_score, None);
            if let Some(obj) = doc.as_object_mut() {
                obj.insert("moveOn".to_owned(), json!(move_on));
            }
            (StrictFlavor::Cmi5, Some(fid), None, Some(doc))
        }
        Flavor::Xapi => (
            StrictFlavor::Xapi,
            None,
            Some("Basic mock-xapi-token".to_owned()),
            None,
        ),
    };

    store.borrow_mut().register_launch(
        LaunchSpec {
            flavor: strict_flavor,
            activity_id: activity_id.to_owned(),
            actor: actor.clone(),
            registration: Some(REGISTRATION_ID.to_owned()),
            launch_mode: "Normal".to_owned(),
            mastery_score,
            session_id,
            grouping_ids: vec![activity_id.to_owned()],
            fetch_id: fetch_id.clone(),
            auth_token: auth_token.clone(),
        },
        launch_doc,
    );

    let params = LaunchParams {
        endpoint: "https://lrs.example/xapi/".to_owned(),
        actor: actor.clone(),
        registration: Some(REGISTRATION_ID.to_owned()),
        activity_id: Some(activity_id.to_owned()),
        fetch: fetch_id.map(|fid| format!("https://lrs.example/fetch/{fid}")),
        auth: auth_token,
    };

    let mut bridge = XapiBridge::new(params, flavor, course);
    bridge.start(api);
    (bridge, Vec::new())
}

fn drain_handshake(
    bridge: &mut XapiBridge,
    api: &mut StrictLrsApi,
    course: &Course,
    warnings: &mut Vec<String>,
) -> Option<StartPlan> {
    let mut plan = None;
    for step in 0..8u64 {
        let tick = bridge.tick(api, course, step.saturating_mul(10));
        warnings.extend(tick.warnings);
        if tick.plan.is_some() {
            plan = tick.plan;
        }
        if plan.is_some() && !bridge.is_busy() {
            break;
        }
    }
    plan
}

fn parse_percent_str(s: &str) -> Option<u8> {
    let val = s.trim().parse::<f64>().ok()?;
    if !val.is_finite() {
        return None;
    }
    Some(val.round().clamp(0.0, 100.0) as u8)
}

fn parse_scaled_percent_str(s: &str) -> Option<u8> {
    let val = s.trim().parse::<f64>().ok()?;
    if !val.is_finite() {
        return None;
    }
    Some((val * 100.0).round().clamp(0.0, 100.0) as u8)
}

fn extract_scorm12_interactions(val: Option<&Value>) -> Vec<ReportedInteraction> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .map(|item| ReportedInteraction {
            id: item
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            kind: item
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            response: item
                .get("student_response")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            result: item
                .get("result")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
        })
        .collect()
}

fn extract_scorm2004_interactions(val: Option<&Value>) -> Vec<ReportedInteraction> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .map(|item| ReportedInteraction {
            id: item
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            kind: item
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            response: item
                .get("learner_response")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            result: item
                .get("result")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
        })
        .collect()
}

fn extract_xapi_interaction(stmt: &Value) -> ReportedInteraction {
    let id = stmt
        .pointer("/object/id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let kind = stmt
        .pointer("/object/definition/interactionType")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let response = stmt
        .pointer("/result/response")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let result = match stmt.pointer("/result/success").and_then(Value::as_bool) {
        Some(true) => "correct",
        Some(false) => "incorrect",
        None => "",
    }
    .to_owned();
    ReportedInteraction {
        id,
        kind,
        response,
        result,
    }
}

fn extract_xapi_score(stmt: &Value) -> Option<u8> {
    if let Some(scaled) = stmt.pointer("/result/score/scaled").and_then(Value::as_f64)
        && scaled.is_finite()
    {
        return Some((scaled * 100.0).round().clamp(0.0, 100.0) as u8);
    }
    if let Some(raw) = stmt.pointer("/result/score/raw").and_then(Value::as_f64)
        && raw.is_finite()
    {
        return Some(raw.round().clamp(0.0, 100.0) as u8);
    }
    None
}

fn collect_violations(
    standard: LmsTestStandard,
    strict_violations: &[Violation],
    bridge_warnings: &[String],
) -> Vec<LmsViolationView> {
    let mut out: Vec<LmsViolationView> = strict_violations
        .iter()
        .map(|v| LmsViolationView {
            standard: v.standard.to_owned(),
            rule: v.rule.to_owned(),
            element: v.element.clone(),
            message: v.message.clone(),
            error_code: v.error_code.clone(),
        })
        .collect();
    for msg in bridge_warnings {
        out.push(LmsViolationView {
            standard: standard.label().to_owned(),
            rule: "BRIDGE-WARNING".to_owned(),
            element: String::new(),
            message: msg.clone(),
            error_code: None,
        });
    }
    out
}

fn tail_calls(calls: &[coursecraft_strict_lms::CallRecord]) -> Vec<RawLmsCall> {
    let start = calls.len().saturating_sub(MAX_RAW_CALLS);
    calls[start..]
        .iter()
        .map(|c| RawLmsCall {
            index: c.index,
            method: c.method.clone(),
            args: c.args.clone(),
            result: c.result.clone(),
            error_code: c.error_code.clone(),
        })
        .collect()
}

fn tail_raw_calls(calls: &[RawLmsCall]) -> Vec<RawLmsCall> {
    let start = calls.len().saturating_sub(MAX_RAW_CALLS);
    calls[start..].to_vec()
}
