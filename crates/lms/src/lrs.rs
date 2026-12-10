//! Asynchronous xAPI / cmi5 bridge.
//!
//! The host implements [`LrsApi`] over `fetch`, so sending never blocks play.
//! This module is a pure state machine: it queues statements, drives the cmi5
//! handshake, persists progress through the xAPI State API, and retries with
//! backoff. Every rule is testable with a fake, and no method panics on hostile
//! JSON, odd statuses or unknown response ids.

use std::collections::{BTreeMap, VecDeque};

use base64::Engine as _;
use coursecraft_course::{CompletionStatus, Course, ExternalLrsSettings};
use coursecraft_logic::{Effect, PlayerState, decode_suspend_report, encode_suspend};
use coursecraft_xapi::{AnsweredInput, Flavor, LaunchParams, StatementContext, activity_id_for};
use serde_json::{Map, Value, json};

use crate::bridge::StartPlan;
use crate::interaction::{
    InteractionKind, cap_fill_in_items, format_response_2004, interaction_record,
};
use crate::time::format_session_time_iso;

/// How long the handshake may take before play starts fresh.
pub const HANDSHAKE_TIMEOUT_MS: u64 = 8000;

/// Maximum number of statements held in the queue.
pub const MAX_QUEUE: usize = 1000;

/// Maximum number of statements in one POST.
pub const MAX_BATCH: usize = 50;

/// Minimum gap between progress document PUTs.
pub const PROGRESS_INTERVAL_MS: u64 = 5000;

/// Maximum body size for a final keepalive POST.
pub const MAX_KEEPALIVE_BODY: usize = 60_000;

const API_VERSION: &str = "1.0.3";
const PROGRESS_STATE_ID: &str = "coursecraft.progress";
const LAUNCH_DATA_STATE_ID: &str = "LMS.LaunchData";
const BACKOFF_MS: [u64; 6] = [1000, 2000, 4000, 8000, 16_000, 30_000];

/// The HTTP method of an [`LrsRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LrsMethod {
    Get,
    Post,
    Put,
}

/// One request the host must send asynchronously.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LrsRequest {
    pub id: u64,
    pub method: LrsMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    pub keepalive: bool,
}

/// One response from the host. A status of `0` means a network error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LrsResponse {
    pub id: u64,
    pub status: u16,
    pub body: String,
}

/// What the host's async transport has to provide.
pub trait LrsApi {
    /// Queue a request and return at once.
    fn send(&mut self, request: LrsRequest);
    /// Take every response that has arrived since the last call.
    fn poll(&mut self) -> Vec<LrsResponse>;
    /// Current time as an xAPI timestamp string.
    fn now_iso(&mut self) -> String;
    /// A fresh statement id.
    fn new_uuid(&mut self) -> String;
}

impl<T: LrsApi + ?Sized> LrsApi for Box<T> {
    fn send(&mut self, request: LrsRequest) {
        (**self).send(request);
    }

    fn poll(&mut self) -> Vec<LrsResponse> {
        (**self).poll()
    }

    fn now_iso(&mut self) -> String {
        (**self).now_iso()
    }

    fn new_uuid(&mut self) -> String {
        (**self).new_uuid()
    }
}

/// What one [`XapiBridge::tick`] produced.
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    /// The start plan, returned exactly once.
    pub plan: Option<StartPlan>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Fetch,
    LaunchData,
    Progress,
    Ready,
    Off,
}

#[derive(Debug)]
enum Pending {
    Fetch,
    LaunchData,
    ProgressGet,
    Statements,
    ProgressPut(u64),
}

#[derive(Debug, Clone)]
struct QueuedStatement {
    value: Value,
    initialized: bool,
    critical: bool,
}

#[derive(Debug)]
struct InFlight {
    statements: Vec<QueuedStatement>,
}

#[derive(Debug, Default)]
struct ProgressDoc {
    suspend: Option<String>,
    completed: bool,
    passed: bool,
    dirty: bool,
    revision: u64,
    in_flight: Option<(u64, u64)>,
    last_put_ms: Option<u64>,
    /// Whether the LRS holds the document: from the start-up GET (200 or 404),
    /// then from each PUT. Picks the concurrency header of the next PUT.
    exists: Option<bool>,
}

/// Bridges runtime effects to xAPI statements and cmi5 state.
pub struct XapiBridge {
    flavor: Flavor,
    endpoint: String,
    actor: Value,
    activity_id: String,
    activity_name: String,
    registration: Option<String>,
    fetch_url: Option<String>,
    auth: Option<String>,
    token_header: Option<String>,
    context_template: Option<Value>,
    mastery_score: Option<f64>,
    language: Option<String>,
    launch_mode: String,
    return_url: Option<String>,
    phase: Phase,
    handshake_started_ms: Option<u64>,
    handshake_finished: bool,
    plan_returned: bool,
    plan_ready: Option<StartPlan>,
    reporting: bool,
    finished: bool,
    progress: ProgressDoc,
    queue: VecDeque<QueuedStatement>,
    in_flight: Option<InFlight>,
    pending: BTreeMap<u64, Pending>,
    next_request: u64,
    retry_at_ms: Option<u64>,
    backoff_step: usize,
    completed_saved: bool,
    passed_saved: bool,
    failed_this_session: bool,
    terminated_sent: bool,
    overflow_warned: bool,
    warnings: Vec<String>,
}

impl XapiBridge {
    /// Create a bridge for a launch, its flavor and the course being played.
    #[must_use]
    pub fn new(params: LaunchParams, flavor: Flavor, course: &Course) -> Self {
        let activity_id = params
            .activity_id
            .clone()
            .unwrap_or_else(|| activity_id_for(&course.id));
        Self {
            flavor,
            endpoint: params.endpoint,
            actor: params.actor,
            activity_id,
            activity_name: course.title.clone(),
            registration: params.registration,
            fetch_url: params.fetch,
            auth: params.auth,
            token_header: None,
            context_template: None,
            mastery_score: None,
            language: course.language.clone(),
            launch_mode: "Normal".to_string(),
            return_url: None,
            phase: Phase::Idle,
            handshake_started_ms: None,
            handshake_finished: false,
            plan_returned: false,
            plan_ready: None,
            reporting: true,
            finished: false,
            progress: ProgressDoc::default(),
            queue: VecDeque::new(),
            in_flight: None,
            pending: BTreeMap::new(),
            next_request: 0,
            retry_at_ms: None,
            backoff_step: 0,
            completed_saved: false,
            passed_saved: false,
            failed_this_session: false,
            terminated_sent: false,
            overflow_warned: false,
            warnings: Vec::new(),
        }
    }

    /// Begin the handshake. cmi5 first posts to its fetch URL; plain xAPI goes
    /// straight to enqueueing `initialized` and reading saved progress.
    pub fn start(&mut self, api: &mut impl LrsApi) {
        if self.phase != Phase::Idle {
            return;
        }
        match self.flavor {
            Flavor::Cmi5 => {
                let url = self.fetch_url.clone().unwrap_or_default();
                let id = self.new_request();
                self.pending.insert(id, Pending::Fetch);
                self.phase = Phase::Fetch;
                api.send(LrsRequest {
                    id,
                    method: LrsMethod::Post,
                    url,
                    headers: Vec::new(),
                    body: None,
                    keepalive: false,
                });
            }
            Flavor::Xapi => {
                self.enqueue_initialized(api);
                self.send_progress_get(api);
                self.phase = Phase::Progress;
            }
        }
    }

    /// Advance the handshake and the send queue. The plan is returned once.
    pub fn tick(&mut self, api: &mut impl LrsApi, course: &Course, now_ms: u64) -> Tick {
        let mut warnings = Vec::new();
        if !self.plan_returned {
            if self.handshake_started_ms.is_none() {
                self.handshake_started_ms = Some(now_ms);
            }
            let timed_out = self
                .handshake_started_ms
                .is_some_and(|start| now_ms.saturating_sub(start) >= HANDSHAKE_TIMEOUT_MS);
            if timed_out {
                self.timed_out();
            } else {
                self.poll(api, course, now_ms, &mut warnings);
            }
        } else {
            self.poll(api, course, now_ms, &mut warnings);
        }

        let mut plan = None;
        if !self.plan_returned
            && let Some(ready) = self.plan_ready.take()
        {
            self.plan_returned = true;
            plan = Some(ready);
        }

        if self.plan_returned {
            self.maybe_pump(api, now_ms, &mut warnings);
        }

        warnings.extend(self.drain_warnings());
        Tick { plan, warnings }
    }

    /// Translate effects into statements after one player input.
    pub fn after_input(
        &mut self,
        api: &mut impl LrsApi,
        course: &Course,
        state: &PlayerState,
        effects: &[Effect],
        session_ms: u64,
        now_ms: u64,
    ) -> Vec<String> {
        if self.finished {
            return Vec::new();
        }
        let mut warnings = Vec::new();
        if self.handshake_finished {
            self.poll(api, course, now_ms, &mut warnings);
        }
        if !self.handshake_finished || !self.reporting {
            warnings.extend(self.drain_warnings());
            return warnings;
        }
        if self.is_browse() {
            // Browse and Review report nothing but must still end with `terminated`.
            if effects.iter().any(|effect| matches!(effect, Effect::Exit)) {
                warnings.extend(self.finish_session(api, course, None, session_ms));
            }
            warnings.extend(self.drain_warnings());
            return warnings;
        }

        let duration = format_session_time_iso(session_ms);
        let mut durable_changed = false;
        let mut should_finish = false;

        for effect in effects {
            match effect {
                Effect::QuestionAnswered { slide, .. } => {
                    self.enqueue_answered(api, course, state, slide);
                    durable_changed = true;
                }
                Effect::Score {
                    percent, status, ..
                } => {
                    self.handle_score(api, *percent, *status, &duration);
                }
                Effect::Completion { status } => {
                    if !matches!(status, CompletionStatus::Incomplete) {
                        self.ensure_completed(api, &duration);
                    }
                }
                Effect::SlideEntered { .. }
                | Effect::StateChanged { .. }
                | Effect::VariableChanged { .. }
                | Effect::LightboxOpened { .. }
                | Effect::LightboxClosed { .. }
                | Effect::Restarted => {
                    durable_changed = true;
                }
                Effect::Exit => {
                    should_finish = true;
                }
                _ => {}
            }
        }

        if durable_changed {
            self.mark_progress_dirty();
        }
        // A pass or completion alone also dirties progress, and its flags must be
        // saved even when no durable state changed on this input.
        if self.progress.dirty {
            self.progress.suspend = Some(encode_suspend(course, state));
        }

        if should_finish {
            warnings.extend(self.finish_session(api, course, Some(state), session_ms));
        } else {
            self.maybe_pump(api, now_ms, &mut warnings);
        }

        warnings.extend(self.drain_warnings());
        warnings
    }

    /// Flush what is queued and the progress document with `keepalive`, without
    /// ending the session: no `terminated`, the bridge stays live. Used when the
    /// page may go away but might come back (`beforeunload`, hidden tab, a page
    /// going into the back/forward cache).
    ///
    /// The queued statements are sent as copies and stay queued, so a request the
    /// browser drops is retried by the normal path; a statement that arrives twice
    /// is a `409`, which counts as sent.
    pub fn checkpoint(
        &mut self,
        api: &mut impl LrsApi,
        course: &Course,
        state: Option<&PlayerState>,
        _session_ms: u64,
    ) -> Vec<String> {
        let mut warnings = Vec::new();
        if self.finished || !self.handshake_finished || !self.reporting {
            warnings.extend(self.drain_warnings());
            return warnings;
        }
        let write_progress = !self.is_browse() && state.is_some() && self.progress.dirty;
        if write_progress && let Some(state) = state {
            self.progress.suspend = Some(encode_suspend(course, state));
        }
        let mut all: Vec<QueuedStatement> = Vec::new();
        if let Some(inflight) = &self.in_flight {
            all.extend(inflight.statements.iter().cloned());
        }
        all.extend(self.queue.iter().cloned());
        self.send_keepalive_finish(api, all, write_progress, &mut warnings);
        warnings.extend(self.drain_warnings());
        warnings
    }

    /// Finish the session: enqueue `terminated`, flush everything with
    /// keepalive, and write progress once. Calling it again does nothing.
    pub fn finish_session(
        &mut self,
        api: &mut impl LrsApi,
        course: &Course,
        state: Option<&PlayerState>,
        session_ms: u64,
    ) -> Vec<String> {
        if self.finished {
            return Vec::new();
        }
        self.finished = true;

        let mut warnings = Vec::new();
        if !self.handshake_finished || !self.reporting {
            warnings.extend(self.drain_warnings());
            return warnings;
        }

        let duration = format_session_time_iso(session_ms);
        if !self.terminated_sent {
            self.enqueue_terminated(api, &duration);
        }

        let browse = self.is_browse();
        let write_progress = !browse && state.is_some() && self.progress.dirty;
        if write_progress && let Some(state) = state {
            self.progress.suspend = Some(encode_suspend(course, state));
        }

        let mut all: Vec<QueuedStatement> = Vec::new();
        if let Some(inflight) = self.in_flight.take() {
            all.extend(inflight.statements);
        }
        all.extend(self.queue.drain(..));
        self.pending
            .retain(|_, pending| !matches!(pending, Pending::Statements));

        self.send_keepalive_finish(api, all, write_progress, &mut warnings);
        self.progress.in_flight = None;

        warnings.extend(self.drain_warnings());
        warnings
    }

    /// The `returnURL` reported by `LMS.LaunchData`, if it was a safe URL.
    #[must_use]
    pub fn return_url(&self) -> Option<&str> {
        self.return_url.as_deref()
    }

    /// Whether a launch was attempted and reporting is now off for the session.
    ///
    /// True after a failed cmi5 fetch, a handshake timeout, or authentication
    /// failing mid-session. False while the handshake is still in progress, and
    /// for Browse or Review modes while they keep reporting on. A course opened
    /// with no launch parameters has no bridge at all, and SCORM never does this.
    #[must_use]
    pub fn reporting_lost(&self) -> bool {
        // `Phase::Off` is set exactly where `reporting` turns false after a
        // launch: every path that stops reporting lands here and never leaves.
        self.phase == Phase::Off
    }

    /// Whether anything is queued or in flight, so the host keeps repainting.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        !self.plan_returned
            || self.in_flight.is_some()
            || !self.queue.is_empty()
            || self.progress.in_flight.is_some()
    }

    #[cfg(test)]
    pub(crate) fn queued_len(&self) -> usize {
        self.queue.len()
    }

    fn maybe_pump(&mut self, api: &mut impl LrsApi, now_ms: u64, warnings: &mut Vec<String>) {
        if self.finished || !self.handshake_finished || !self.reporting {
            return;
        }
        self.send_statements(api, now_ms, warnings);
        self.maybe_put_progress(api, now_ms);
    }

    fn poll(
        &mut self,
        api: &mut impl LrsApi,
        course: &Course,
        now_ms: u64,
        warnings: &mut Vec<String>,
    ) {
        for response in api.poll() {
            let Some(pending) = self.pending.remove(&response.id) else {
                continue;
            };
            match pending {
                Pending::Fetch => self.handle_fetch(api, &response, warnings),
                Pending::LaunchData => self.handle_launch_data(api, &response, warnings),
                Pending::ProgressGet => {
                    self.handle_progress_get(course, response.status, &response.body, warnings);
                }
                Pending::Statements => {
                    self.handle_statement_response(response.status, now_ms, warnings);
                }
                Pending::ProgressPut(revision) => {
                    self.handle_progress_put(response.status, revision, warnings);
                }
            }
        }
    }

    fn handle_fetch(
        &mut self,
        api: &mut impl LrsApi,
        response: &LrsResponse,
        warnings: &mut Vec<String>,
    ) {
        let mut token = None;
        if response.status == 200
            && let Ok(value) = serde_json::from_str::<Value>(&response.body)
            && let Some(text) = value.get("auth-token").and_then(Value::as_str)
            && !text.trim().is_empty()
        {
            token = Some(text.to_owned());
        }

        match token {
            Some(token) => {
                self.token_header = Some(format!("Basic {token}"));
                self.send_launch_data(api);
                self.phase = Phase::LaunchData;
            }
            None => {
                warnings.push(fetch_failure(&response.body, response.status));
                self.turn_off();
            }
        }
    }

    fn handle_launch_data(
        &mut self,
        api: &mut impl LrsApi,
        response: &LrsResponse,
        warnings: &mut Vec<String>,
    ) {
        if (200..300).contains(&response.status) {
            match serde_json::from_str::<Value>(&response.body) {
                Ok(Value::Object(document)) => self.apply_launch_data(&document, warnings),
                _ => warnings.push("LMS.LaunchData is not a JSON object; using defaults".into()),
            }
        } else {
            warnings.push(format!(
                "LMS.LaunchData unavailable ({}); using defaults",
                status_text(response.status)
            ));
        }

        self.enqueue_initialized(api);
        self.send_progress_get(api);
        self.phase = Phase::Progress;
    }

    fn apply_launch_data(&mut self, document: &Map<String, Value>, warnings: &mut Vec<String>) {
        if let Some(template) = document.get("contextTemplate")
            && template.is_object()
        {
            self.context_template = Some(template.clone());
        }
        if let Some(mode) = document.get("launchMode").and_then(Value::as_str) {
            self.launch_mode = mode.to_owned();
        }
        if let Some(score) = document.get("masteryScore") {
            match score.as_f64() {
                Some(value) if value.is_finite() && (0.0..=1.0).contains(&value) => {
                    self.mastery_score = Some(value);
                }
                _ => warnings
                    .push("LMS.LaunchData masteryScore is not a number in 0..=1; ignored".into()),
            }
        }
        if let Some(url) = document.get("returnURL") {
            match url.as_str() {
                Some(text) if text.starts_with("http://") || text.starts_with("https://") => {
                    self.return_url = Some(text.to_owned());
                }
                _ => {
                    warnings.push("LMS.LaunchData returnURL is not an http(s) URL; ignored".into())
                }
            }
        }
    }

    fn handle_progress_get(
        &mut self,
        course: &Course,
        status: u16,
        body: &str,
        warnings: &mut Vec<String>,
    ) {
        let learner_name = self.learner_name();
        self.progress.exists = match status {
            404 => Some(false),
            200..=299 => Some(true),
            _ => None,
        };
        let plan = if status == 404 {
            StartPlan {
                resume: None,
                learner_name,
            }
        } else if (200..300).contains(&status) {
            match serde_json::from_str::<Value>(body) {
                Ok(Value::Object(document)) => {
                    if let Some(completed) = document.get("completed").and_then(Value::as_bool) {
                        self.completed_saved = completed;
                    }
                    if let Some(passed) = document.get("passed").and_then(Value::as_bool) {
                        self.passed_saved = passed;
                    }
                    match document.get("suspend").and_then(Value::as_str) {
                        Some(suspend) if !suspend.is_empty() => {
                            match decode_suspend_report(course, suspend) {
                                Ok((state, imported)) => {
                                    if let Some(report) = imported {
                                        warnings.push(report.to_string());
                                    }
                                    StartPlan {
                                        resume: Some(state),
                                        learner_name,
                                    }
                                }
                                Err(err) => {
                                    warnings.push(format!(
                                        "failed to decode xAPI progress suspend data: {err}"
                                    ));
                                    StartPlan {
                                        resume: None,
                                        learner_name,
                                    }
                                }
                            }
                        }
                        _ => StartPlan {
                            resume: None,
                            learner_name,
                        },
                    }
                }
                _ => {
                    warnings
                        .push("xAPI progress document is not a JSON object; starting fresh".into());
                    StartPlan {
                        resume: None,
                        learner_name,
                    }
                }
            }
        } else {
            warnings.push(format!(
                "failed to read xAPI progress ({}); starting fresh",
                status_text(status)
            ));
            StartPlan {
                resume: None,
                learner_name,
            }
        };

        self.progress.completed = self.completed_saved;
        self.progress.passed = self.passed_saved;
        self.handshake_finished = true;
        self.phase = Phase::Ready;
        self.plan_ready = Some(plan);
    }

    fn handle_statement_response(&mut self, status: u16, now_ms: u64, warnings: &mut Vec<String>) {
        let Some(inflight) = self.in_flight.take() else {
            return;
        };

        if (200..300).contains(&status) || status == 409 {
            self.backoff_step = 0;
            self.retry_at_ms = None;
            return;
        }

        if status == 401 || status == 403 {
            warnings.push(format!(
                "xAPI authentication failed (HTTP {status}); reporting disabled for this session"
            ));
            self.reporting = false;
            self.phase = Phase::Off;
            self.queue.clear();
            return;
        }

        if (400..500).contains(&status) {
            warnings.push(format!(
                "xAPI statement batch rejected ({}); dropped",
                status_text(status)
            ));
            self.backoff_step = 0;
            self.retry_at_ms = None;
            return;
        }

        let step = self.backoff_step.min(BACKOFF_MS.len() - 1);
        let delay = BACKOFF_MS.get(step).copied().unwrap_or(30_000);
        self.backoff_step = (step + 1).min(BACKOFF_MS.len() - 1);
        self.retry_at_ms = Some(now_ms.saturating_add(delay));
        for statement in inflight.statements.into_iter().rev() {
            self.queue.push_front(statement);
        }
    }

    fn handle_progress_put(&mut self, status: u16, revision: u64, warnings: &mut Vec<String>) {
        let matches = self
            .progress
            .in_flight
            .is_some_and(|(_, inflight_revision)| inflight_revision == revision);
        if matches {
            self.progress.in_flight = None;
        }
        if (status == 401 || status == 403) && self.reporting {
            warnings.push(format!(
                "xAPI authentication failed (HTTP {status}); reporting disabled for this session"
            ));
            self.reporting = false;
            self.phase = Phase::Off;
            self.queue.clear();
            self.progress.dirty = false;
            return;
        }
        match status {
            200..=299 => self.progress.exists = Some(true),
            // 409: the LRS wants a concurrency header for a document it holds.
            // 412: the header we sent guessed wrong. Either way the next PUT
            // (the document is still dirty) uses the other header.
            409 => self.progress.exists = Some(true),
            412 => self.progress.exists = self.progress.exists.map(|exists| !exists),
            _ => {}
        }
        if (200..300).contains(&status)
            && revision == self.progress.revision
            && self.progress.in_flight.is_none()
        {
            self.progress.dirty = false;
        }
    }

    fn enqueue_initialized(&mut self, api: &mut impl LrsApi) {
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self.statement_context().initialized(&id, &timestamp);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: true,
            critical: true,
        });
    }

    fn enqueue_terminated(&mut self, api: &mut impl LrsApi, duration: &str) {
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self
            .statement_context()
            .terminated(&id, &timestamp, duration);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: false,
            critical: true,
        });
        self.terminated_sent = true;
    }

    fn enqueue_answered(
        &mut self,
        api: &mut impl LrsApi,
        course: &Course,
        state: &PlayerState,
        slide: &str,
    ) {
        let Some(input) = build_answered_input(course, state, slide) else {
            return;
        };
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self.statement_context().answered(&id, &timestamp, &input);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: false,
            critical: false,
        });
    }

    fn handle_score(
        &mut self,
        api: &mut impl LrsApi,
        percent: u8,
        status: CompletionStatus,
        duration: &str,
    ) {
        let scaled = f64::from(percent) / 100.0;
        // A course with no quiz reports `Completed`: there is nothing to judge, so a
        // mastery score from the LMS must not turn it into a failure.
        let course_passed = match status {
            CompletionStatus::Passed => true,
            CompletionStatus::Failed => false,
            CompletionStatus::Completed | CompletionStatus::Incomplete => return,
        };
        let passed = self
            .mastery_score
            .map_or(course_passed, |mastery| scaled >= mastery);
        if passed {
            self.enqueue_passed(api, scaled, duration);
        } else {
            self.enqueue_failed(api, scaled, duration);
        }
        self.ensure_completed(api, duration);
    }

    fn enqueue_passed(&mut self, api: &mut impl LrsApi, scaled: f64, duration: &str) {
        if self.passed_saved || self.failed_this_session || self.finished {
            return;
        }
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self
            .statement_context()
            .passed(&id, &timestamp, scaled, duration);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: false,
            critical: true,
        });
        self.passed_saved = true;
        self.progress.passed = true;
        self.mark_progress_dirty();
    }

    fn enqueue_failed(&mut self, api: &mut impl LrsApi, scaled: f64, duration: &str) {
        if self.passed_saved || self.failed_this_session || self.finished {
            return;
        }
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self
            .statement_context()
            .failed(&id, &timestamp, scaled, duration);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: false,
            critical: true,
        });
        self.failed_this_session = true;
    }

    fn ensure_completed(&mut self, api: &mut impl LrsApi, duration: &str) {
        if self.completed_saved || self.finished {
            return;
        }
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self
            .statement_context()
            .completed(&id, &timestamp, duration);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: false,
            critical: true,
        });
        self.completed_saved = true;
        self.progress.completed = true;
        self.mark_progress_dirty();
    }

    fn enqueue_statement(&mut self, statement: QueuedStatement) {
        if self.queue.len() >= MAX_QUEUE {
            let position = self.queue.iter().position(|queued| !queued.initialized);
            if let Some(position) = position {
                self.queue.remove(position);
                if !self.overflow_warned {
                    self.overflow_warned = true;
                    self.warnings.push(format!(
                        "xAPI statement queue is full ({MAX_QUEUE}); dropped the oldest statement"
                    ));
                }
            } else {
                return;
            }
        }
        self.queue.push_back(statement);
    }

    fn send_statements(&mut self, api: &mut impl LrsApi, now_ms: u64, warnings: &mut Vec<String>) {
        if self.in_flight.is_some() || self.queue.is_empty() || self.finished {
            return;
        }
        if let Some(retry_at) = self.retry_at_ms
            && now_ms < retry_at
        {
            return;
        }

        let take = self.queue.len().min(MAX_BATCH);
        let batch: Vec<QueuedStatement> = self.queue.iter().take(take).cloned().collect();
        let body = match statements_body(&batch) {
            Ok(body) => body,
            Err(err) => {
                self.queue.drain(..take);
                warnings.push(format!("failed to encode xAPI statement batch: {err}"));
                return;
            }
        };
        self.queue.drain(..take);

        let id = self.new_request();
        self.pending.insert(id, Pending::Statements);
        self.in_flight = Some(InFlight { statements: batch });
        api.send(LrsRequest {
            id,
            method: LrsMethod::Post,
            url: self.statements_url(),
            headers: self.json_headers(),
            body: Some(body),
            keepalive: false,
        });
    }

    fn maybe_put_progress(&mut self, api: &mut impl LrsApi, now_ms: u64) {
        if self.progress.in_flight.is_some() || !self.progress.dirty || self.finished {
            return;
        }
        if let Some(last) = self.progress.last_put_ms
            && now_ms.saturating_sub(last) < PROGRESS_INTERVAL_MS
        {
            return;
        }
        let Some(suspend) = self.progress.suspend.clone() else {
            return;
        };
        let Some(url) = self.state_url(PROGRESS_STATE_ID) else {
            return;
        };
        let body = json!({
            "suspend": suspend,
            "completed": self.progress.completed,
            "passed": self.progress.passed,
        })
        .to_string();

        let id = self.new_request();
        let revision = self.progress.revision;
        self.pending.insert(id, Pending::ProgressPut(revision));
        self.progress.in_flight = Some((id, revision));
        self.progress.last_put_ms = Some(now_ms);
        api.send(LrsRequest {
            id,
            method: LrsMethod::Put,
            url,
            headers: self.progress_put_headers(),
            body: Some(body),
            keepalive: false,
        });
    }

    fn send_keepalive_finish(
        &mut self,
        api: &mut impl LrsApi,
        statements: Vec<QueuedStatement>,
        write_progress: bool,
        warnings: &mut Vec<String>,
    ) {
        let measured = measure_keepalive_statements(statements, warnings);
        let critical_bytes = critical_keepalive_bytes(&measured);
        let reserved_progress =
            self.reserve_keepalive_progress(write_progress, critical_bytes, warnings);
        let progress_bytes = reserved_progress.as_ref().map_or(0, |(_, body)| body.len());
        let statement_budget = MAX_KEEPALIVE_BODY.saturating_sub(progress_bytes);
        let batch = select_keepalive_statements(measured, statement_budget, warnings);

        if !batch.is_empty() {
            match statements_body(&batch) {
                Ok(body) => {
                    let id = self.new_request();
                    api.send(LrsRequest {
                        id,
                        method: LrsMethod::Post,
                        url: self.statements_url(),
                        headers: self.json_headers(),
                        body: Some(body),
                        keepalive: true,
                    });
                }
                Err(err) => warnings.push(format!("failed to encode keepalive batch: {err}")),
            }
        }

        if let Some((url, body)) = reserved_progress {
            let id = self.new_request();
            // Tracked, so a 2xx learns that the document now exists: the next PUT
            // (after a checkpoint the session goes on) must not say `If-None-Match: *`
            // again, which an LRS answers with 412 and loses the later progress.
            self.pending
                .insert(id, Pending::ProgressPut(self.progress.revision));
            api.send(LrsRequest {
                id,
                method: LrsMethod::Put,
                url,
                headers: self.progress_put_headers(),
                body: Some(body),
                keepalive: true,
            });
        }
    }

    fn reserve_keepalive_progress(
        &self,
        write_progress: bool,
        critical_bytes: usize,
        warnings: &mut Vec<String>,
    ) -> Option<(String, String)> {
        if !write_progress {
            return None;
        }
        let suspend = self.progress.suspend.as_deref()?;
        let url = self.state_url(PROGRESS_STATE_ID)?;
        let body = json!({
            "suspend": suspend,
            "completed": self.progress.completed,
            "passed": self.progress.passed,
        })
        .to_string();
        if body.len() > MAX_KEEPALIVE_BODY {
            warnings.push(format!(
                "keepalive progress body length {} exceeds limit {MAX_KEEPALIVE_BODY}",
                body.len()
            ));
            return None;
        }
        if critical_bytes.saturating_add(body.len()) > MAX_KEEPALIVE_BODY {
            warnings.push(format!(
                "keepalive progress body length {} skipped to preserve critical statements within {MAX_KEEPALIVE_BODY} limit",
                body.len()
            ));
            return None;
        }
        Some((url, body))
    }

    fn send_launch_data(&mut self, api: &mut impl LrsApi) {
        let Some(url) = self.state_url(LAUNCH_DATA_STATE_ID) else {
            return;
        };
        let id = self.new_request();
        self.pending.insert(id, Pending::LaunchData);
        api.send(LrsRequest {
            id,
            method: LrsMethod::Get,
            url,
            headers: self.read_headers(),
            body: None,
            keepalive: false,
        });
    }

    fn send_progress_get(&mut self, api: &mut impl LrsApi) {
        let Some(url) = self.state_url(PROGRESS_STATE_ID) else {
            return;
        };
        let id = self.new_request();
        self.pending.insert(id, Pending::ProgressGet);
        api.send(LrsRequest {
            id,
            method: LrsMethod::Get,
            url,
            headers: self.read_headers(),
            body: None,
            keepalive: false,
        });
    }

    fn statements_url(&self) -> String {
        format!("{}statements", self.endpoint)
    }

    fn state_url(&self, state_id: &str) -> Option<String> {
        let agent = serde_json::to_string(&self.actor).ok()?;
        let mut url = format!(
            "{}activities/state?stateId={}&activityId={}&agent={}",
            self.endpoint,
            coursecraft_xapi::percent_encode(state_id),
            coursecraft_xapi::percent_encode(&self.activity_id),
            coursecraft_xapi::percent_encode(&agent),
        );
        if let Some(registration) = &self.registration {
            url.push_str("&registration=");
            url.push_str(&coursecraft_xapi::percent_encode(registration));
        }
        Some(url)
    }

    fn read_headers(&self) -> Vec<(String, String)> {
        let mut headers = vec![(
            "X-Experience-API-Version".to_string(),
            API_VERSION.to_string(),
        )];
        if let Some(auth) = self.authorization() {
            headers.push(("Authorization".to_string(), auth.to_owned()));
        }
        headers
    }

    fn json_headers(&self) -> Vec<(String, String)> {
        let mut headers = self.read_headers();
        headers.push(("Content-Type".to_string(), "application/json".to_string()));
        headers
    }

    /// Headers for a PUT of `coursecraft.progress`. xAPI 2.0 and LRSs such as
    /// lrsql refuse to overwrite a document without a concurrency header
    /// (409), so the PUT says whether it expects the document to exist.
    fn progress_put_headers(&self) -> Vec<(String, String)> {
        let mut headers = self.json_headers();
        match self.progress.exists {
            Some(true) => headers.push(("If-Match".to_string(), "*".to_string())),
            Some(false) => headers.push(("If-None-Match".to_string(), "*".to_string())),
            None => {}
        }
        headers
    }

    fn authorization(&self) -> Option<&str> {
        match self.flavor {
            Flavor::Cmi5 => self.token_header.as_deref(),
            Flavor::Xapi => self.auth.as_deref(),
        }
    }

    fn statement_context(&self) -> StatementContext {
        StatementContext {
            flavor: self.flavor,
            actor: self.actor.clone(),
            activity_id: self.activity_id.clone(),
            activity_name: self.activity_name.clone(),
            registration: self.registration.clone(),
            context_template: self.context_template.clone(),
            mastery_score: self.mastery_score,
            language: self.language.clone(),
        }
    }

    fn mark_progress_dirty(&mut self) {
        self.progress.revision = self.progress.revision.saturating_add(1);
        self.progress.dirty = true;
    }

    fn is_browse(&self) -> bool {
        self.launch_mode != "Normal"
    }

    /// The launch actor's `name`, when it has one.
    fn learner_name(&self) -> Option<String> {
        self.actor
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.trim().is_empty())
            .map(str::to_owned)
    }

    fn turn_off(&mut self) {
        self.reporting = false;
        self.phase = Phase::Off;
        self.handshake_finished = false;
        self.plan_ready = Some(StartPlan {
            resume: None,
            learner_name: self.learner_name(),
        });
        self.pending.clear();
        self.in_flight = None;
        self.queue.clear();
    }

    fn timed_out(&mut self) {
        if self.plan_ready.is_none() {
            self.warnings.push(format!(
                "xAPI handshake timed out after {HANDSHAKE_TIMEOUT_MS} ms; starting fresh"
            ));
            self.plan_ready = Some(StartPlan {
                resume: None,
                learner_name: self.learner_name(),
            });
        }
        self.reporting = false;
        self.handshake_finished = false;
        self.phase = Phase::Off;
        self.pending.clear();
        self.in_flight = None;
        self.queue.clear();
    }

    fn new_request(&mut self) -> u64 {
        self.next_request = self.next_request.saturating_add(1);
        self.next_request
    }

    fn drain_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.warnings)
    }
}

fn measure_keepalive_statements(
    statements: Vec<QueuedStatement>,
    warnings: &mut Vec<String>,
) -> Vec<(QueuedStatement, usize)> {
    let mut measured = Vec::with_capacity(statements.len());
    for statement in statements {
        match serde_json::to_string(&statement.value) {
            Ok(text) => measured.push((statement, text.len())),
            Err(err) => warnings.push(format!("failed to encode xAPI statement: {err}")),
        }
    }
    measured
}

fn critical_keepalive_bytes(measured: &[(QueuedStatement, usize)]) -> usize {
    let mut count = 0usize;
    let mut bytes = 0usize;
    for (statement, size) in measured {
        if statement.critical {
            count = count.saturating_add(1);
            bytes = bytes.saturating_add(*size);
        }
    }
    if count == 0 {
        0
    } else {
        bytes.saturating_add(2).saturating_add(count - 1)
    }
}

fn select_keepalive_statements(
    measured: Vec<(QueuedStatement, usize)>,
    budget: usize,
    warnings: &mut Vec<String>,
) -> Vec<QueuedStatement> {
    let mut selected: Vec<bool> = measured.iter().map(|(stmt, _)| stmt.critical).collect();
    let mut selected_count = selected.iter().filter(|&&keep| keep).count();
    let mut used_bytes = critical_keepalive_bytes(&measured);
    let mut dropped = 0usize;

    for (idx, (_, size)) in measured.iter().enumerate() {
        if selected.get(idx).copied().unwrap_or(true) {
            continue;
        }
        let overhead = if selected_count == 0 { 2 } else { 1 };
        let cost = size.saturating_add(overhead);
        if used_bytes.saturating_add(cost) <= budget {
            if let Some(slot) = selected.get_mut(idx) {
                *slot = true;
            }
            selected_count = selected_count.saturating_add(1);
            used_bytes = used_bytes.saturating_add(cost);
        } else {
            dropped = dropped.saturating_add(1);
        }
    }

    if dropped > 0 {
        warnings.push(format!(
            "dropped {dropped} non-critical xAPI statement(s) to stay within {MAX_KEEPALIVE_BODY}-byte keepalive limit"
        ));
    }

    measured
        .into_iter()
        .zip(selected)
        .filter_map(|((statement, _), keep)| keep.then_some(statement))
        .collect()
}

fn statements_body(batch: &[QueuedStatement]) -> Result<String, serde_json::Error> {
    let values: Vec<&Value> = batch.iter().map(|statement| &statement.value).collect();
    serde_json::to_string(&values)
}

fn fetch_failure(body: &str, status: u16) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(body)
        && let Some(code) = value.get("error-code")
    {
        let code = match code {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let code: String = code.chars().take(100).collect();
        return format!("cmi5 fetch failed: error-code {code}");
    }
    format!("cmi5 fetch failed ({})", status_text(status))
}

fn status_text(status: u16) -> String {
    if status == 0 {
        "network error".to_string()
    } else {
        format!("HTTP {status}")
    }
}

fn build_answered_input(
    course: &Course,
    state: &PlayerState,
    slide: &str,
) -> Option<AnsweredInput> {
    let record = interaction_record(course, slide, state)?;
    // xAPI patterns follow the SCORM 2004 formats, fill-in SPM included:
    // a word bank's response and pattern carry at most 10 items.
    let cap_items = record.kind == InteractionKind::FillIn;
    let learner = if cap_items {
        cap_fill_in_items(&record.learner)
    } else {
        record.learner.clone()
    };
    Some(AnsweredInput {
        question_id: record.question_id,
        attempt: record.attempt,
        interaction_type: record.kind.as_cmi_type().to_owned(),
        description: record.description,
        response: format_response_2004(&learner, false, record.case_sensitive),
        correct_patterns: record
            .correct
            .iter()
            .map(|correct| {
                let capped = if cap_items {
                    cap_fill_in_items(correct)
                } else {
                    correct.clone()
                };
                format_response_2004(&capped, true, record.case_sensitive)
            })
            .collect(),
        success: record.is_correct,
        points: record.weighting,
        awarded: record.awarded,
        survey: record.survey,
    })
}

/// Statements-only xAPI bridge for an optional external LRS alongside SCORM 1.2,
/// SCORM 2004, or Web packages.
///
/// Never performs xAPI State API calls or a cmi5 handshake, and never blocks
/// play or alters primary LMS reporting on failure.
pub struct ExternalLrsBridge {
    endpoint: String,
    auth: String,
    actor: Value,
    activity_id: String,
    activity_name: String,
    registration: Option<String>,
    language: Option<String>,
    started: bool,
    reporting: bool,
    finished: bool,
    last_slide: Option<String>,
    queue: VecDeque<QueuedStatement>,
    in_flight: Option<(u64, InFlight)>,
    next_request: u64,
    retry_at_ms: Option<u64>,
    backoff_step: usize,
    completed_sent: bool,
    passed_sent: bool,
    failed_this_session: bool,
    terminated_sent: bool,
}

impl ExternalLrsBridge {
    /// Create a statements-only external LRS bridge if `settings` are active and valid.
    #[must_use]
    pub fn new(
        settings: &ExternalLrsSettings,
        course: &Course,
        learner_name: Option<&str>,
        api: &mut impl LrsApi,
    ) -> Option<Self> {
        if !settings.is_active_and_valid() {
            return None;
        }
        let mut endpoint = settings.endpoint.trim().to_owned();
        if !endpoint.ends_with('/') {
            endpoint.push('/');
        }
        let credentials = format!("{}:{}", settings.key.trim(), settings.secret);
        let auth = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(credentials)
        );
        let trimmed_base = settings.activity_id_base.trim();
        let activity_id = if trimmed_base.is_empty() {
            activity_id_for(&course.id)
        } else {
            trimmed_base.to_owned()
        };
        let actor = match learner_name.map(str::trim).filter(|s| !s.is_empty()) {
            Some(name) => json!({
                "objectType": "Agent",
                "name": name,
                "account": {
                    "homePage": "https://coursecraft.local",
                    "name": name,
                }
            }),
            None => json!({
                "objectType": "Agent",
                "account": {
                    "homePage": "https://coursecraft.local",
                    "name": api.new_uuid(),
                }
            }),
        };
        Some(Self {
            endpoint,
            auth,
            actor,
            activity_id,
            activity_name: course.title.clone(),
            registration: Some(api.new_uuid()),
            language: course.language.clone(),
            started: false,
            reporting: true,
            finished: false,
            last_slide: None,
            queue: VecDeque::new(),
            in_flight: None,
            next_request: 0,
            retry_at_ms: None,
            backoff_step: 0,
            completed_sent: false,
            passed_sent: false,
            failed_this_session: false,
            terminated_sent: false,
        })
    }

    /// Queue `launched` once and flush if idle.
    pub fn start(&mut self, api: &mut impl LrsApi, now_ms: u64) {
        if self.started || self.finished || !self.reporting {
            return;
        }
        self.started = true;
        self.enqueue_launched(api);
        self.send_statements(api, now_ms);
    }

    /// Translate runtime effects into xAPI statements and drive the queue.
    pub fn after_input(
        &mut self,
        api: &mut impl LrsApi,
        course: &Course,
        state: &PlayerState,
        effects: &[Effect],
        now_ms: u64,
        session_ms: u64,
    ) {
        if self.finished || !self.reporting {
            return;
        }
        self.poll(api, now_ms);
        if !self.reporting {
            return;
        }
        if !self.started {
            self.started = true;
            self.enqueue_launched(api);
        }

        let duration = format_session_time_iso(session_ms);
        let mut should_finish = false;

        for effect in effects {
            match effect {
                Effect::SlideEntered { slide, .. } => {
                    if self.last_slide.as_deref() != Some(slide.as_str()) {
                        self.last_slide = Some(slide.clone());
                        let slide_title = course
                            .slides()
                            .find(|s| s.id == *slide)
                            .map_or("", |s| s.title.as_str());
                        self.enqueue_progressed(api, slide, slide_title);
                    }
                }
                Effect::QuestionAnswered { slide, .. } => {
                    self.enqueue_answered(api, course, state, slide);
                }
                Effect::Score {
                    percent, status, ..
                } => {
                    self.handle_score(api, *percent, *status, &duration);
                }
                Effect::Completion { status } => {
                    if !matches!(status, CompletionStatus::Incomplete) {
                        self.ensure_completed(api, &duration);
                    }
                }
                Effect::Exit => {
                    should_finish = true;
                }
                _ => {}
            }
        }

        if should_finish {
            self.finish_session(api, session_ms);
        } else {
            self.send_statements(api, now_ms);
        }
    }

    /// Poll responses and send the next queued batch when backoff allows.
    pub fn tick(&mut self, api: &mut impl LrsApi, now_ms: u64) {
        if self.finished || !self.reporting {
            return;
        }
        self.poll(api, now_ms);
        if self.reporting {
            self.send_statements(api, now_ms);
        }
    }

    /// Queue `terminated` once and flush pending statements with `keepalive: true`.
    pub fn finish_session(&mut self, api: &mut impl LrsApi, session_ms: u64) {
        if self.finished {
            return;
        }
        self.finished = true;
        if !self.reporting {
            return;
        }

        let duration = format_session_time_iso(session_ms);
        if !self.terminated_sent {
            self.enqueue_terminated(api, &duration);
        }

        let mut all: Vec<QueuedStatement> = Vec::new();
        if let Some((_, inflight)) = self.in_flight.take() {
            all.extend(inflight.statements);
        }
        all.extend(self.queue.drain(..));

        let mut ignored_warnings = Vec::new();
        let measured = measure_keepalive_statements(all, &mut ignored_warnings);
        let batch =
            select_keepalive_statements(measured, MAX_KEEPALIVE_BODY, &mut ignored_warnings);
        if !batch.is_empty()
            && let Ok(body) = statements_body(&batch)
        {
            let id = self.new_request();
            api.send(LrsRequest {
                id,
                method: LrsMethod::Post,
                url: self.statements_url(),
                headers: self.json_headers(),
                body: Some(body),
                keepalive: true,
            });
        }
    }

    /// Send a copy of the queued statements with `keepalive` without ending the
    /// session (no `terminated`). See [`XapiBridge::checkpoint`].
    pub fn checkpoint(&mut self, api: &mut impl LrsApi) {
        if self.finished || !self.reporting {
            return;
        }
        let mut all: Vec<QueuedStatement> = Vec::new();
        if let Some((_, inflight)) = &self.in_flight {
            all.extend(inflight.statements.iter().cloned());
        }
        all.extend(self.queue.iter().cloned());
        let mut ignored_warnings = Vec::new();
        let measured = measure_keepalive_statements(all, &mut ignored_warnings);
        let batch =
            select_keepalive_statements(measured, MAX_KEEPALIVE_BODY, &mut ignored_warnings);
        if !batch.is_empty()
            && let Ok(body) = statements_body(&batch)
        {
            let id = self.new_request();
            api.send(LrsRequest {
                id,
                method: LrsMethod::Post,
                url: self.statements_url(),
                headers: self.json_headers(),
                body: Some(body),
                keepalive: true,
            });
        }
    }

    /// Whether statements are still queued or in flight.
    #[must_use]
    pub fn has_pending(&self) -> bool {
        !self.finished && self.reporting && (self.in_flight.is_some() || !self.queue.is_empty())
    }

    #[cfg(test)]
    pub(crate) fn queued_len(&self) -> usize {
        self.queue.len()
    }

    fn poll(&mut self, api: &mut impl LrsApi, now_ms: u64) {
        for response in api.poll() {
            let matches = self
                .in_flight
                .as_ref()
                .is_some_and(|(id, _)| *id == response.id);
            if !matches {
                continue;
            }
            let Some((_, inflight)) = self.in_flight.take() else {
                continue;
            };
            self.handle_statement_response(response.status, now_ms, inflight);
        }
    }

    fn handle_statement_response(&mut self, status: u16, now_ms: u64, inflight: InFlight) {
        if (200..300).contains(&status) || status == 409 {
            self.backoff_step = 0;
            self.retry_at_ms = None;
            return;
        }

        if status == 401 || status == 403 {
            self.reporting = false;
            self.queue.clear();
            return;
        }

        if (400..500).contains(&status) {
            self.backoff_step = 0;
            self.retry_at_ms = None;
            return;
        }

        let step = self.backoff_step.min(BACKOFF_MS.len() - 1);
        let delay = BACKOFF_MS.get(step).copied().unwrap_or(30_000);
        self.backoff_step = (step + 1).min(BACKOFF_MS.len() - 1);
        self.retry_at_ms = Some(now_ms.saturating_add(delay));
        for statement in inflight.statements.into_iter().rev() {
            self.queue.push_front(statement);
        }
        while self.queue.len() > MAX_QUEUE {
            let Some(position) = self.queue.iter().position(|queued| !queued.initialized) else {
                break;
            };
            self.queue.remove(position);
        }
    }

    fn send_statements(&mut self, api: &mut impl LrsApi, now_ms: u64) {
        if self.in_flight.is_some() || self.queue.is_empty() || self.finished || !self.reporting {
            return;
        }
        if let Some(retry_at) = self.retry_at_ms
            && now_ms < retry_at
        {
            return;
        }

        let take = self.queue.len().min(MAX_BATCH);
        let batch: Vec<QueuedStatement> = self.queue.iter().take(take).cloned().collect();
        let Ok(body) = statements_body(&batch) else {
            self.queue.drain(..take);
            return;
        };
        self.queue.drain(..take);

        let id = self.new_request();
        self.in_flight = Some((id, InFlight { statements: batch }));
        api.send(LrsRequest {
            id,
            method: LrsMethod::Post,
            url: self.statements_url(),
            headers: self.json_headers(),
            body: Some(body),
            keepalive: false,
        });
    }

    fn enqueue_launched(&mut self, api: &mut impl LrsApi) {
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self.statement_context().launched(&id, &timestamp);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: true,
            critical: true,
        });
    }

    fn enqueue_progressed(&mut self, api: &mut impl LrsApi, slide_id: &str, slide_title: &str) {
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self
            .statement_context()
            .progressed(&id, &timestamp, slide_id, slide_title);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: false,
            critical: false,
        });
    }

    fn enqueue_answered(
        &mut self,
        api: &mut impl LrsApi,
        course: &Course,
        state: &PlayerState,
        slide: &str,
    ) {
        let Some(input) = build_answered_input(course, state, slide) else {
            return;
        };
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self.statement_context().answered(&id, &timestamp, &input);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: false,
            critical: false,
        });
    }

    fn handle_score(
        &mut self,
        api: &mut impl LrsApi,
        percent: u8,
        status: CompletionStatus,
        duration: &str,
    ) {
        let scaled = f64::from(percent) / 100.0;
        let passed = match status {
            CompletionStatus::Passed => true,
            CompletionStatus::Failed => false,
            CompletionStatus::Completed | CompletionStatus::Incomplete => return,
        };
        if passed {
            self.enqueue_passed(api, scaled, duration);
        } else {
            self.enqueue_failed(api, scaled, duration);
        }
        self.ensure_completed(api, duration);
    }

    fn enqueue_passed(&mut self, api: &mut impl LrsApi, scaled: f64, duration: &str) {
        if self.passed_sent || self.failed_this_session || self.finished {
            return;
        }
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self
            .statement_context()
            .passed(&id, &timestamp, scaled, duration);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: false,
            critical: true,
        });
        self.passed_sent = true;
    }

    fn enqueue_failed(&mut self, api: &mut impl LrsApi, scaled: f64, duration: &str) {
        if self.passed_sent || self.failed_this_session || self.finished {
            return;
        }
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self
            .statement_context()
            .failed(&id, &timestamp, scaled, duration);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: false,
            critical: true,
        });
        self.failed_this_session = true;
    }

    fn ensure_completed(&mut self, api: &mut impl LrsApi, duration: &str) {
        if self.completed_sent || self.finished {
            return;
        }
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self
            .statement_context()
            .completed(&id, &timestamp, duration);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: false,
            critical: true,
        });
        self.completed_sent = true;
    }

    fn enqueue_terminated(&mut self, api: &mut impl LrsApi, duration: &str) {
        let id = api.new_uuid();
        let timestamp = api.now_iso();
        let statement = self
            .statement_context()
            .terminated(&id, &timestamp, duration);
        self.enqueue_statement(QueuedStatement {
            value: statement,
            initialized: false,
            critical: true,
        });
        self.terminated_sent = true;
    }

    fn enqueue_statement(&mut self, statement: QueuedStatement) {
        while self.queue.len() >= MAX_QUEUE {
            let position = self.queue.iter().position(|queued| !queued.initialized);
            if let Some(position) = position {
                self.queue.remove(position);
            } else {
                return;
            }
        }
        self.queue.push_back(statement);
    }

    fn statement_context(&self) -> StatementContext {
        StatementContext {
            flavor: Flavor::Xapi,
            actor: self.actor.clone(),
            activity_id: self.activity_id.clone(),
            activity_name: self.activity_name.clone(),
            registration: self.registration.clone(),
            context_template: None,
            mastery_score: None,
            language: self.language.clone(),
        }
    }

    fn statements_url(&self) -> String {
        format!("{}statements", self.endpoint)
    }

    fn json_headers(&self) -> Vec<(String, String)> {
        vec![
            (
                "X-Experience-API-Version".to_string(),
                API_VERSION.to_string(),
            ),
            ("Authorization".to_string(), self.auth.clone()),
            ("Content-Type".to_string(), "application/json".to_string()),
        ]
    }

    fn new_request(&mut self) -> u64 {
        self.next_request = self.next_request.saturating_add(1);
        self.next_request
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use base64::Engine as _;
    use coursecraft_course::{Course, ExternalLrsSettings};
    use coursecraft_logic::{Effect, Input, Player};
    use serde_json::Value;

    use super::{ExternalLrsBridge, LrsApi, LrsMethod, LrsRequest, LrsResponse, MAX_QUEUE};
    use crate::Standard;
    use crate::api::CmiApi;
    use crate::bridge::LmsBridge;

    const HELLO: &str = include_str!("../../../examples/hello-course/course.json");
    const PASS_INPUTS: &str = include_str!("../../../examples/hello-course/pass.inputs.json");

    fn hello_course() -> Course {
        Course::from_json(HELLO).expect("valid hello course")
    }

    fn valid_lrs_settings() -> ExternalLrsSettings {
        ExternalLrsSettings {
            enabled: true,
            endpoint: "https://lrs.example.com/xapi".to_owned(),
            key: "my-key".to_owned(),
            secret: "my-secret".to_owned(),
            activity_id_base: "https://example.org/courses/hello".to_owned(),
        }
    }

    #[derive(Default)]
    struct FakeLrs {
        requests: Vec<LrsRequest>,
        responses: Vec<LrsResponse>,
        next_status: Option<u16>,
        counter: u64,
    }

    impl FakeLrs {
        fn with_status(status: u16) -> Self {
            Self {
                next_status: Some(status),
                ..Self::default()
            }
        }

        fn set_status(&mut self, status: u16) {
            self.next_status = Some(status);
        }

        fn hold_responses(&mut self) {
            self.next_status = None;
        }

        fn deliver_last(&mut self, status: u16) {
            if let Some(last) = self.requests.last() {
                self.responses.push(LrsResponse {
                    id: last.id,
                    status,
                    body: String::new(),
                });
            }
        }

        fn all_statements(&self) -> Vec<Value> {
            let mut out = Vec::new();
            for req in &self.requests {
                if let Some(body) = &req.body
                    && let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(body)
                {
                    out.extend(arr);
                }
            }
            out
        }
    }

    impl LrsApi for FakeLrs {
        fn send(&mut self, request: LrsRequest) {
            let id = request.id;
            self.requests.push(request);
            if let Some(status) = self.next_status {
                self.responses.push(LrsResponse {
                    id,
                    status,
                    body: String::new(),
                });
            }
        }

        fn poll(&mut self) -> Vec<LrsResponse> {
            std::mem::take(&mut self.responses)
        }

        fn now_iso(&mut self) -> String {
            "2026-01-01T00:00:00Z".to_owned()
        }

        fn new_uuid(&mut self) -> String {
            self.counter += 1;
            format!("uuid-{}", self.counter)
        }
    }

    #[derive(Default, PartialEq, Eq, Debug)]
    struct FakeCmi {
        values: BTreeMap<String, String>,
        commits: usize,
        finished: bool,
    }

    impl CmiApi for FakeCmi {
        fn initialize(&mut self) -> bool {
            true
        }
        fn get_value(&mut self, key: &str) -> String {
            self.values.get(key).cloned().unwrap_or_default()
        }
        fn set_value(&mut self, key: &str, val: &str) -> bool {
            self.values.insert(key.to_owned(), val.to_owned());
            true
        }
        fn commit(&mut self) -> bool {
            self.commits += 1;
            true
        }
        fn finish(&mut self) -> bool {
            self.finished = true;
            true
        }
        fn last_error(&mut self) -> String {
            String::new()
        }
    }

    #[test]
    fn m43_s5_external_lrs_sends_launched_progressed_answered_passed_terminated() {
        let course = hello_course();
        let settings = valid_lrs_settings();
        let mut api = FakeLrs::with_status(200);
        let mut bridge = ExternalLrsBridge::new(&settings, &course, Some("Ada"), &mut api)
            .expect("valid external LRS bridge");

        bridge.start(&mut api, 0);

        let inputs: Vec<Input> = serde_json::from_str(PASS_INPUTS).expect("valid inputs");
        let mut player = Player::new(&course).expect("valid player");
        let start_effects = player.handle(&Input::Start);
        bridge.after_input(&mut api, &course, player.state(), &start_effects, 100, 100);

        for (idx, input) in inputs.iter().enumerate() {
            let effects = player.handle(input);
            let now = 200 + (idx as u64) * 50;
            bridge.after_input(&mut api, &course, player.state(), &effects, now, now);
        }
        bridge.finish_session(&mut api, 5000);

        assert!(!api.requests.is_empty());
        assert!(api.requests.iter().all(|r| r.method == LrsMethod::Post));
        assert!(
            api.requests
                .iter()
                .all(|r| r.url == "https://lrs.example.com/xapi/statements")
        );
        let expected_auth = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode("my-key:my-secret")
        );
        for req in &api.requests {
            assert!(
                req.headers
                    .iter()
                    .any(|(k, v)| k == "Authorization" && v == &expected_auth)
            );
        }

        let stmts = api.all_statements();
        let verbs: Vec<&str> = stmts
            .iter()
            .filter_map(|s| s["verb"]["display"]["en-US"].as_str())
            .collect();
        for expected in ["launched", "progressed", "answered", "passed", "terminated"] {
            assert!(
                verbs.contains(&expected),
                "expected verb {expected} in {verbs:?}"
            );
        }
    }

    #[test]
    fn m43_s5_external_lrs_failure_leaves_lms_calls_unchanged() {
        let course = hello_course();
        let inputs: Vec<Input> = serde_json::from_str(PASS_INPUTS).expect("valid inputs");

        // Baseline: SCORM 1.2 without external LRS
        let mut baseline_cmi = FakeCmi::default();
        let mut baseline_lms = LmsBridge::for_standard(Standard::Scorm12);
        let _ = baseline_lms.start(&mut baseline_cmi, &course);
        let mut p1 = Player::new(&course).expect("valid player");
        let start1 = p1.handle(&Input::Start);
        baseline_lms.after_input(&mut baseline_cmi, &course, p1.state(), &start1, 100);
        for (idx, input) in inputs.iter().enumerate() {
            let effects = p1.handle(input);
            let now = 1500 + (idx as u64) * 2500;
            baseline_lms.after_input(&mut baseline_cmi, &course, p1.state(), &effects, now);
        }
        baseline_lms.finish_session(&mut baseline_cmi, 30_000);

        // With external LRS failing with 500, 0 (network error), and 401 across backoff windows
        let settings = valid_lrs_settings();
        let mut lrs_api = FakeLrs::with_status(500);
        let mut ext = ExternalLrsBridge::new(&settings, &course, Some("Ada"), &mut lrs_api)
            .expect("valid external LRS bridge");

        let mut cmi = FakeCmi::default();
        let mut lms = LmsBridge::for_standard(Standard::Scorm12);
        let _ = lms.start(&mut cmi, &course);
        let mut p2 = Player::new(&course).expect("valid player");
        ext.start(&mut lrs_api, 0); // request #1 -> 500
        let start2 = p2.handle(&Input::Start);
        lms.after_input(&mut cmi, &course, p2.state(), &start2, 100);
        // Polls 500, schedules retry at 100 + 1000 = 1100
        ext.after_input(&mut lrs_api, &course, p2.state(), &start2, 100, 100);

        for (idx, input) in inputs.iter().enumerate() {
            let effects = p2.handle(input);
            let now = 1500 + (idx as u64) * 2500;
            lms.after_input(&mut cmi, &course, p2.state(), &effects, now);
            match idx {
                // now = 1500 >= 1100: sends request #2 -> status 0 (network error)
                0 => lrs_api.set_status(0),
                // idx 1 (now = 4000) polls status 0 -> retry at 4000 + 2000 = 6000
                // idx 2 (now = 6500 >= 6000): sends request #3 -> status 401
                // idx 3 (now = 9000) polls 401 -> stops reporting silently
                2 => lrs_api.set_status(401),
                _ => {}
            }
            ext.after_input(&mut lrs_api, &course, p2.state(), &effects, now, now);
        }

        assert!(lrs_api.requests.len() >= 3);
        assert!(!ext.has_pending());
        let requests_before_finish = lrs_api.requests.len();

        lms.finish_session(&mut cmi, 30_000);
        ext.finish_session(&mut lrs_api, 30_000);

        assert_eq!(lrs_api.requests.len(), requests_before_finish);
        assert!(baseline_cmi.commits > 0 && baseline_cmi.finished);
        assert_eq!(cmi, baseline_cmi);
    }

    #[test]
    fn m43_s5_external_lrs_403_stops_silently_and_other_4xx_drops_only_batch() {
        let course = hello_course();
        let settings = valid_lrs_settings();
        let mut p = Player::new(&course).expect("valid player");
        let _ = p.handle(&Input::Start);
        let slide_effect = vec![Effect::SlideEntered {
            slide: "s2".to_owned(),
        }];

        // 403 stops reporting silently and clears the queue
        let mut api_403 = FakeLrs::with_status(403);
        let mut bridge_403 = ExternalLrsBridge::new(&settings, &course, None, &mut api_403)
            .expect("valid external LRS bridge");
        bridge_403.start(&mut api_403, 0);
        bridge_403.tick(&mut api_403, 100);
        assert!(!bridge_403.has_pending());
        assert_eq!(bridge_403.queued_len(), 0);
        bridge_403.after_input(&mut api_403, &course, p.state(), &slide_effect, 200, 200);
        bridge_403.finish_session(&mut api_403, 500);
        assert_eq!(api_403.requests.len(), 1);

        // Non-auth 4xx (e.g. 400) drops only the rejected batch and keeps reporting active
        let mut api_400 = FakeLrs::with_status(400);
        let mut bridge_400 = ExternalLrsBridge::new(&settings, &course, None, &mut api_400)
            .expect("valid external LRS bridge");
        bridge_400.start(&mut api_400, 0);
        bridge_400.tick(&mut api_400, 100);
        assert!(!bridge_400.has_pending());
        assert_eq!(bridge_400.queued_len(), 0);

        api_400.set_status(200);
        bridge_400.after_input(&mut api_400, &course, p.state(), &slide_effect, 150, 150);
        assert_eq!(api_400.requests.len(), 2);
        bridge_400.tick(&mut api_400, 200);
        assert!(!bridge_400.has_pending());
        let stmts = api_400.all_statements();
        assert!(
            stmts
                .iter()
                .any(|s| s["verb"]["display"]["en-US"] == "progressed")
        );
    }

    #[test]
    fn m43_s5_external_lrs_invalid_url_or_empty_key_creates_no_bridge() {
        let course = hello_course();
        let mut api = FakeLrs::with_status(200);

        let disabled = ExternalLrsSettings::default();
        assert!(ExternalLrsBridge::new(&disabled, &course, None, &mut api).is_none());

        let bad_url = ExternalLrsSettings {
            enabled: true,
            endpoint: "ftp://lrs.example.com".to_owned(),
            key: "k".to_owned(),
            secret: String::new(),
            activity_id_base: String::new(),
        };
        assert!(ExternalLrsBridge::new(&bad_url, &course, None, &mut api).is_none());

        let empty_key = ExternalLrsSettings {
            enabled: true,
            endpoint: "https://lrs.example.com/xapi".to_owned(),
            key: "   ".to_owned(),
            secret: "s".to_owned(),
            activity_id_base: String::new(),
        };
        assert!(ExternalLrsBridge::new(&empty_key, &course, None, &mut api).is_none());
    }

    #[test]
    fn m43_s5_external_lrs_respects_queue_cap_and_backoff() {
        let course = hello_course();
        let settings = valid_lrs_settings();
        let mut api = FakeLrs::with_status(500);
        let mut bridge = ExternalLrsBridge::new(&settings, &course, None, &mut api)
            .expect("valid external LRS bridge");

        bridge.start(&mut api, 1000);
        // First 500 -> put back in queue, retry scheduled at 1000 + 1000 = 2000ms
        bridge.tick(&mut api, 1000);
        assert_eq!(api.requests.len(), 1);
        assert!(bridge.has_pending());

        // Before first backoff expires, tick does not send
        bridge.tick(&mut api, 1999);
        assert_eq!(api.requests.len(), 1);

        // After first backoff expires, retry #2 runs and also fails with 500
        bridge.tick(&mut api, 2000);
        assert_eq!(api.requests.len(), 2);
        // Second 500 -> exponential backoff schedules retry at 2000 + 2000 = 4000ms
        bridge.tick(&mut api, 2000);
        assert_eq!(api.requests.len(), 2);

        // Before second backoff expires, tick does not send
        bridge.tick(&mut api, 3999);
        assert_eq!(api.requests.len(), 2);

        // After second backoff expires, retry #3 succeeds with 200
        api.set_status(200);
        bridge.tick(&mut api, 4000);
        assert_eq!(api.requests.len(), 3);
        bridge.tick(&mut api, 4050);
        assert!(!bridge.has_pending());

        // Queue cap: enqueue more than MAX_QUEUE statements while failing
        api.set_status(500);
        let mut p = Player::new(&course).expect("valid player");
        let _ = p.handle(&Input::Start);
        for i in 0..(MAX_QUEUE + 50) {
            let slide = if i % 2 == 0 { "s1" } else { "s2" };
            let effects = vec![Effect::SlideEntered {
                slide: slide.to_owned(),
            }];
            bridge.after_input(&mut api, &course, p.state(), &effects, 5000 + i as u64, 100);
        }
        assert_eq!(bridge.queued_len(), MAX_QUEUE);

        // Slow in-flight batch failing when the queue is already at MAX_QUEUE must still respect MAX_QUEUE
        let mut slow_api = FakeLrs::with_status(500);
        let mut slow_bridge = ExternalLrsBridge::new(&settings, &course, None, &mut slow_api)
            .expect("valid external LRS bridge");
        slow_bridge.start(&mut slow_api, 0);
        slow_bridge.tick(&mut slow_api, 0); // 500 -> retry at 1000, launched back in queue
        for i in 0..49 {
            let slide = if i % 2 == 0 { "s1" } else { "s2" };
            let effects = vec![Effect::SlideEntered {
                slide: slide.to_owned(),
            }];
            slow_bridge.after_input(
                &mut slow_api,
                &course,
                p.state(),
                &effects,
                10 + i as u64,
                10,
            );
        }
        assert_eq!(slow_bridge.queued_len(), 50);

        // Send a full 50-statement batch and hold the response in flight
        slow_api.hold_responses();
        slow_bridge.tick(&mut slow_api, 1000);
        assert_eq!(slow_bridge.queued_len(), 0);

        // Fill the queue to MAX_QUEUE while the 50-statement batch is still in flight
        for i in 0..MAX_QUEUE {
            let slide = if i % 2 == 0 { "s2" } else { "s1" };
            let effects = vec![Effect::SlideEntered {
                slide: slide.to_owned(),
            }];
            slow_bridge.after_input(
                &mut slow_api,
                &course,
                p.state(),
                &effects,
                1100 + i as u64,
                100,
            );
        }
        assert_eq!(slow_bridge.queued_len(), MAX_QUEUE);

        // Now deliver HTTP 500 for the in-flight batch: re-queueing must trim back to MAX_QUEUE
        slow_api.deliver_last(500);
        slow_bridge.tick(&mut slow_api, 3000);
        assert_eq!(slow_bridge.queued_len(), MAX_QUEUE);

        // Subsequent enqueue still holds the exact cap and keeps the launched statement
        let extra = vec![Effect::SlideEntered {
            slide: "s3".to_owned(),
        }];
        slow_bridge.after_input(&mut slow_api, &course, p.state(), &extra, 3100, 100);
        assert_eq!(slow_bridge.queued_len(), MAX_QUEUE);
        assert_eq!(
            slow_bridge
                .queue
                .front()
                .map(|s| s.value["verb"]["display"]["en-US"].as_str()),
            Some(Some("launched"))
        );
    }
}
