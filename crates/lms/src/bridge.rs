//! SCORM 1.2 and SCORM 2004 LMS bridge implementation.

use std::collections::HashSet;

use coursecraft_course::{CompletionStatus, Course, LmsStatus};
use coursecraft_logic::{Effect, PlayerState, decode_suspend_report, encode_suspend};
use coursecraft_scorm::{LessonStatus, Standard};

use crate::api::CmiApi;
use crate::interaction::{
    InteractionKind, InteractionRecord, Response, cap_fill_in_items, deduplicate_id_list,
    deduplicate_pair_list, interaction_record, truncate_utf16, unique_sanitized_id,
};
use crate::time::{WallClock, format_scaled_score, format_session_time, format_session_time_iso};

/// Maximum number of characters allowed for SCORM 1.2 `cmi.suspend_data`.
pub const SUSPEND_LIMIT: usize = 4096;

/// Maximum number of characters allowed for SCORM 2004 `cmi.suspend_data`.
pub const SUSPEND_LIMIT_2004: usize = 64_000;

/// Maximum number of characters allowed for SCORM 1.2 `cmi.core.lesson_location`.
pub const LOCATION_LIMIT_12: usize = 255;

/// Maximum number of characters allowed for SCORM 2004 `cmi.location`.
pub const LOCATION_LIMIT_2004: usize = 1000;

#[derive(Debug, Clone, Copy)]
struct ScoreKeys {
    min: &'static str,
    max: &'static str,
    raw: &'static str,
    scaled: Option<&'static str>,
}

/// Per-standard `cmi.interactions` names, vocabulary, separators and limits.
#[derive(Debug, Clone, Copy)]
struct InteractionMapping {
    count_key: &'static str,
    id_limit: usize,
    other_type: &'static str,
    description: bool,
    description_limit: usize,
    learner_key: &'static str,
    result_correct: &'static str,
    result_wrong: &'static str,
    bool_true: &'static str,
    bool_false: &'static str,
    id_separator: &'static str,
    pair_separator: &'static str,
    pairs_separator: &'static str,
    /// Limit applied to every interaction value, including text (SCORM 1.2).
    value_limit: Option<usize>,
    /// Limit applied to text values only (SCORM 2004).
    text_limit: Option<usize>,
    escape_text: bool,
    case_prefix: bool,
    /// The element that takes the answer's wall-clock time (`time` / `timestamp`).
    time_key: &'static str,
}

/// Every standard-specific data-model name, value and limit in one place.
#[derive(Debug, Clone, Copy)]
struct CmiMapping {
    standard: Standard,
    /// Elements read to decide whether the learner already finished.
    status_keys: &'static [&'static str],
    location_key: &'static str,
    location_limit: Option<usize>,
    suspend_key: &'static str,
    suspend_limit: usize,
    learner_name_key: &'static str,
    exit_key: &'static str,
    exit_suspend: &'static str,
    exit_finished: &'static str,
    session_time_key: &'static str,
    score: ScoreKeys,
    interaction: InteractionMapping,
}

impl CmiMapping {
    fn for_standard(standard: Standard) -> Self {
        match standard {
            Standard::Scorm12 => Self {
                standard,
                status_keys: &["cmi.core.lesson_status"],
                location_key: "cmi.core.lesson_location",
                location_limit: Some(LOCATION_LIMIT_12),
                suspend_key: "cmi.suspend_data",
                suspend_limit: SUSPEND_LIMIT,
                learner_name_key: "cmi.core.student_name",
                exit_key: "cmi.core.exit",
                exit_suspend: "suspend",
                exit_finished: "",
                session_time_key: "cmi.core.session_time",
                score: ScoreKeys {
                    min: "cmi.core.score.min",
                    max: "cmi.core.score.max",
                    raw: "cmi.core.score.raw",
                    scaled: None,
                },
                interaction: InteractionMapping {
                    count_key: "cmi.interactions._count",
                    id_limit: 255,
                    other_type: "performance",
                    description: false,
                    description_limit: 0,
                    learner_key: "student_response",
                    result_correct: "correct",
                    result_wrong: "wrong",
                    bool_true: "t",
                    bool_false: "f",
                    id_separator: ",",
                    pair_separator: ".",
                    pairs_separator: ",",
                    value_limit: Some(255),
                    text_limit: None,
                    escape_text: false,
                    case_prefix: false,
                    time_key: "time",
                },
            },
            Standard::Scorm2004 => Self {
                standard,
                status_keys: &["cmi.completion_status", "cmi.success_status"],
                location_key: "cmi.location",
                location_limit: Some(LOCATION_LIMIT_2004),
                suspend_key: "cmi.suspend_data",
                suspend_limit: SUSPEND_LIMIT_2004,
                learner_name_key: "cmi.learner_name",
                exit_key: "cmi.exit",
                exit_suspend: "suspend",
                exit_finished: "normal",
                session_time_key: "cmi.session_time",
                score: ScoreKeys {
                    min: "cmi.score.min",
                    max: "cmi.score.max",
                    raw: "cmi.score.raw",
                    scaled: Some("cmi.score.scaled"),
                },
                interaction: InteractionMapping {
                    count_key: "cmi.interactions._count",
                    id_limit: 4000,
                    other_type: "other",
                    description: true,
                    description_limit: 250,
                    learner_key: "learner_response",
                    result_correct: "correct",
                    result_wrong: "incorrect",
                    bool_true: "true",
                    bool_false: "false",
                    id_separator: "[,]",
                    pair_separator: "[.]",
                    pairs_separator: "[,]",
                    value_limit: None,
                    text_limit: Some(250),
                    escape_text: true,
                    case_prefix: true,
                    time_key: "timestamp",
                },
            },
        }
    }

    fn read_statuses(&self, api: &mut impl CmiApi) -> Vec<String> {
        self.status_keys
            .iter()
            .map(|key| api.get_value(key))
            .collect()
    }

    fn is_first_launch(&self, statuses: &[String]) -> bool {
        match self.standard {
            Standard::Scorm12 => statuses
                .first()
                .is_some_and(|s| matches!(s.as_str(), "not attempted" | "")),
            Standard::Scorm2004 => statuses
                .first()
                .is_some_and(|s| matches!(s.as_str(), "unknown" | "not attempted" | "")),
        }
    }

    fn is_finished(&self, statuses: &[String]) -> bool {
        match self.standard {
            Standard::Scorm12 => statuses
                .first()
                .is_some_and(|s| matches!(s.as_str(), "passed" | "failed" | "completed")),
            Standard::Scorm2004 => {
                statuses.first().is_some_and(|s| s == "completed")
                    || statuses
                        .get(1)
                        .is_some_and(|s| matches!(s.as_str(), "passed" | "failed"))
            }
        }
    }

    fn is_passed_for(&self, statuses: &[String], lms_status: LmsStatus) -> bool {
        match self.standard {
            Standard::Scorm12 => statuses.first().is_some_and(|s| match lms_status {
                LmsStatus::Auto
                | LmsStatus::AutoKeepCompleted
                | LmsStatus::PassedIncomplete
                | LmsStatus::PassedFailed => s == "passed",
                LmsStatus::CompletedIncomplete | LmsStatus::CompletedFailed => {
                    matches!(s.as_str(), "passed" | "completed")
                }
            }),
            Standard::Scorm2004 => statuses.get(1).is_some_and(|s| s == "passed"),
        }
    }

    fn write_status(
        &self,
        api: &mut impl CmiApi,
        status: CompletionStatus,
        last_status: &mut Option<CompletionStatus>,
        warnings: &mut Vec<String>,
        lms_status: LmsStatus,
    ) {
        if *last_status == Some(status) {
            return;
        }
        *last_status = Some(status);

        match self.standard {
            Standard::Scorm12 => set_cmi(
                api,
                "cmi.core.lesson_status",
                map_status(status, lms_status).as_cmi(),
                warnings,
            ),
            Standard::Scorm2004 => match status {
                CompletionStatus::Passed => {
                    set_cmi(api, "cmi.completion_status", "completed", warnings);
                    set_cmi(api, "cmi.success_status", "passed", warnings);
                }
                CompletionStatus::Failed => {
                    set_cmi(api, "cmi.completion_status", "completed", warnings);
                    set_cmi(api, "cmi.success_status", "failed", warnings);
                }
                CompletionStatus::Completed => {
                    set_cmi(api, "cmi.completion_status", "completed", warnings);
                }
                CompletionStatus::Incomplete => {
                    set_cmi(api, "cmi.completion_status", "incomplete", warnings);
                }
            },
        }
    }

    fn write_score(&self, api: &mut impl CmiApi, percent: u8, warnings: &mut Vec<String>) {
        set_cmi(api, self.score.min, "0", warnings);
        set_cmi(api, self.score.max, "100", warnings);
        set_cmi(api, self.score.raw, &percent.to_string(), warnings);
        if let Some(scaled_key) = self.score.scaled {
            set_cmi(api, scaled_key, &format_scaled_score(percent), warnings);
        }
    }

    fn write_location(&self, api: &mut impl CmiApi, slide: &str, warnings: &mut Vec<String>) {
        if let Some(limit) = self.location_limit {
            let length: usize = slide.chars().map(char::len_utf16).sum();
            if length > limit {
                warnings.push(format!("location length {length} exceeds limit {limit}"));
                return;
            }
        }
        set_cmi(api, self.location_key, slide, warnings);
    }

    fn write_session_time(
        &self,
        api: &mut impl CmiApi,
        session_ms: u64,
        warnings: &mut Vec<String>,
    ) {
        let time = match self.standard {
            Standard::Scorm12 => format_session_time(session_ms),
            Standard::Scorm2004 => format_session_time_iso(session_ms),
        };
        set_cmi(api, self.session_time_key, &time, warnings);
    }

    fn write_interaction(
        &self,
        api: &mut impl CmiApi,
        index: u64,
        id: &str,
        record: &InteractionRecord,
        timing: AnswerTiming,
        warnings: &mut Vec<String>,
    ) -> bool {
        let base = format!("cmi.interactions.{index}");
        if !api.set_value(&format!("{base}.id"), id) {
            warnings.push(format!("set_value {base}.id failed: {}", api.last_error()));
            return false;
        }
        let kind_str = match record.kind {
            InteractionKind::Other => self.interaction.other_type,
            other => other.as_cmi_type(),
        };
        set_cmi(api, &format!("{base}.type"), kind_str, warnings);
        if self.interaction.description {
            let description = sanitize_text(&record.description, self.interaction.escape_text);
            let description = truncate_utf16(&description, self.interaction.description_limit);
            set_cmi(api, &format!("{base}.description"), &description, warnings);
        }
        set_cmi(
            api,
            &format!("{base}.weighting"),
            &record.weighting.to_string(),
            warnings,
        );
        // SCORM 2004 allows only one numeric correct response (its SPM is
        // 1; a second pattern is refused with error 351), so a numeric
        // question writes its first pattern there.
        let cap = match record.kind {
            InteractionKind::FillIn
            | InteractionKind::Matching
            | InteractionKind::Sequencing
            | InteractionKind::Likert => 5,
            InteractionKind::Numeric => {
                if self.standard == Standard::Scorm2004 {
                    1
                } else {
                    5
                }
            }
            InteractionKind::Choice | InteractionKind::TrueFalse => 10,
            InteractionKind::Other => 1,
        };
        // A SCORM 2004 fill-in array holds at most 10 items (a word bank
        // with more blanks reports its first ones); see `cap_fill_in_items`.
        let cap_items =
            self.standard == Standard::Scorm2004 && record.kind == InteractionKind::FillIn;
        // A SCORM 1.2 numeric pattern is a plain decimal (CMIDecimal): it has
        // no range syntax, so an exact answer (`42[:]42`) is written as `42`
        // and a true range, greater/less than or other answers are left out.
        let scorm12_numeric: Vec<Response>;
        let correct_list: &[Response] =
            if self.standard == Standard::Scorm12 && record.kind == InteractionKind::Numeric {
                scorm12_numeric = record
                    .correct
                    .iter()
                    .filter_map(scorm12_numeric_pattern)
                    .collect();
                &scorm12_numeric
            } else {
                &record.correct
            };
        for (m, correct) in correct_list.iter().take(cap).enumerate() {
            let capped = if cap_items {
                cap_fill_in_items(correct)
            } else {
                correct.clone()
            };
            let value = self.interaction_value(&capped, true, record.case_sensitive);
            set_cmi(
                api,
                &format!("{base}.correct_responses.{m}.pattern"),
                &value,
                warnings,
            );
        }
        let learner_capped = if cap_items {
            cap_fill_in_items(&record.learner)
        } else {
            record.learner.clone()
        };
        let learner = self.interaction_value(&learner_capped, false, record.case_sensitive);
        set_cmi(
            api,
            &format!("{base}.{}", self.interaction.learner_key),
            &learner,
            warnings,
        );
        let result = if record.survey {
            "neutral"
        } else if record.is_correct {
            self.interaction.result_correct
        } else {
            self.interaction.result_wrong
        };
        set_cmi(api, &format!("{base}.result"), result, warnings);
        if !record.objective.is_empty() {
            let objective = truncate_utf16(&record.objective, self.interaction.id_limit);
            set_cmi(
                api,
                &format!("{base}.objectives.0.id"),
                &objective,
                warnings,
            );
        }
        if let Some(ms) = timing.latency_ms {
            let latency = match self.standard {
                Standard::Scorm12 => format_session_time(ms),
                Standard::Scorm2004 => format_session_time_iso(ms),
            };
            set_cmi(api, &format!("{base}.latency"), &latency, warnings);
        }
        let when = timing.clock.and_then(|c| match self.standard {
            Standard::Scorm12 => c.scorm12_time(),
            Standard::Scorm2004 => c.iso_timestamp(),
        });
        if let Some(when) = when {
            set_cmi(
                api,
                &format!("{base}.{}", self.interaction.time_key),
                &when,
                warnings,
            );
        }
        true
    }

    fn interaction_value(
        &self,
        response: &Response,
        correct: bool,
        case_sensitive: bool,
    ) -> String {
        let mapping = self.interaction;
        let (raw, is_text) = match response {
            Response::Bool(value) => {
                let text = if *value {
                    mapping.bool_true
                } else {
                    mapping.bool_false
                };
                (text.to_owned(), false)
            }
            Response::Ids(ids) => {
                let joined = deduplicate_id_list(ids).join(mapping.id_separator);
                (joined, false)
            }
            // Word bank blanks: the words themselves, one item per blank
            // with duplicates kept. Each item is sanitized like text and
            // cut to the per-item text limit where the standard has one;
            // SCORM 1.2 joins with a bare comma, so a comma inside a word
            // becomes a space rather than a false blank boundary (the
            // 255-character value limit then truncates the whole).
            Response::Words(words) => {
                let items: Vec<String> = words
                    .iter()
                    .map(|word| {
                        let mut cleaned = sanitize_text(word, mapping.escape_text);
                        if !mapping.escape_text {
                            cleaned = cleaned.replace(',', " ");
                        }
                        match mapping.text_limit {
                            Some(limit) => truncate_utf16(&cleaned, limit),
                            None => cleaned,
                        }
                    })
                    .collect();
                (items.join(mapping.id_separator), false)
            }
            Response::Pairs(pairs) => {
                let joined = deduplicate_pair_list(pairs)
                    .into_iter()
                    .map(|(left, right)| format!("{left}{}{right}", mapping.pair_separator))
                    .collect::<Vec<_>>()
                    .join(mapping.pairs_separator);
                (joined, false)
            }
            Response::Text(text) => {
                let mut value = sanitize_text(text, mapping.escape_text);
                if correct && case_sensitive && mapping.case_prefix {
                    value = format!("{{case_matters=true}}{value}");
                }
                (value, true)
            }
        };
        if let Some(limit) = mapping.value_limit {
            truncate_utf16(&raw, limit)
        } else if is_text {
            let limit = mapping.text_limit.unwrap_or(usize::MAX);
            truncate_utf16(&raw, limit)
        } else {
            raw
        }
    }
}

fn sanitize_text(value: &str, escape_sequences: bool) -> String {
    let text: String = value.chars().filter(|c| !c.is_control()).collect();
    if escape_sequences {
        text.replace("[,]", ",").replace("[.]", ".")
    } else {
        text
    }
}

impl Default for CmiMapping {
    fn default() -> Self {
        Self::for_standard(Standard::Scorm12)
    }
}

/// What the player app should do after starting the LMS bridge.
#[derive(Debug, Clone, PartialEq)]
pub struct StartPlan {
    /// Saved player state to resume from; `None` starts fresh from the start slide.
    pub resume: Option<PlayerState>,
    /// The learner's name supplied by the LMS, when it has one.
    pub learner_name: Option<String>,
}

/// Bridges runtime player events and effects to a SCORM LMS session.
#[derive(Debug, Default)]
pub struct LmsBridge {
    mapping: CmiMapping,
    lms_status: LmsStatus,
    /// Set by `with_lms_status`; `start` keeps it over the course's last publish setting.
    lms_status_override: Option<LmsStatus>,
    active: bool,
    last_suspend: Option<String>,
    finished: bool,
    completed: bool,
    ever_completed: bool,
    /// SCORM 1.2: rank of the highest `cmi.core.lesson_status` reported (see `scorm12_rank`).
    scorm12_rank: u8,
    passed: bool,
    best_passed_score: Option<f64>,
    /// Next `cmi.interactions.n` index, or `None` when reporting is unavailable.
    interaction_index: Option<u64>,
    /// Interaction IDs already emitted in this session, to prevent collisions.
    seen_interaction_ids: HashSet<String>,
    /// Session time when the current slide was entered, for answer latency.
    slide_entered_ms: Option<u64>,
    /// The learner's clock, for the time of each answer; set by the host.
    clock: Option<WallClock>,
}

/// When an answer was given, for its interaction record.
#[derive(Debug, Clone, Copy, Default)]
struct AnswerTiming {
    /// From entering the slide to submitting.
    latency_ms: Option<u64>,
    clock: Option<WallClock>,
}

impl LmsBridge {
    /// Create an uninitialized SCORM 1.2 LMS bridge.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Create an uninitialized LMS bridge for a specific standard.
    #[must_use]
    pub fn for_standard(standard: Standard) -> Self {
        Self {
            mapping: CmiMapping::for_standard(standard),
            ..Self::default()
        }
    }

    /// Set the learner's wall clock before handing over an input's effects, so
    /// each answer reports when it was given. Without it the time is left out.
    pub fn set_clock(&mut self, clock: WallClock) {
        self.clock = Some(clock);
    }

    /// Configure how SCORM 1.2 maps runtime status to `cmi.core.lesson_status`.
    #[must_use]
    pub fn with_lms_status(mut self, lms_status: LmsStatus) -> Self {
        self.lms_status = lms_status;
        self.lms_status_override = Some(lms_status);
        self
    }

    /// The standard this bridge writes.
    #[must_use]
    pub fn standard(&self) -> Standard {
        self.mapping.standard
    }

    /// Whether communication with the LMS has been successfully initialized.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Whether the LMS session has been finished.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Whether a passed, failed, or completed status was written to the LMS.
    #[must_use]
    pub fn is_completed(&self) -> bool {
        self.completed
    }

    /// Initialize the LMS connection, check lesson status, and determine
    /// whether to start fresh or resume.
    pub fn start(&mut self, api: &mut impl CmiApi, course: &Course) -> (StartPlan, Vec<String>) {
        let mut warnings = Vec::new();
        if !api.initialize() {
            self.active = false;
            warnings.push(format!("LMSInitialize failed: {}", api.last_error()));
            return (
                StartPlan {
                    resume: None,
                    learner_name: None,
                },
                warnings,
            );
        }
        self.active = true;
        self.seen_interaction_ids.clear();
        self.lms_status = self.lms_status_override.unwrap_or_else(|| {
            course
                .editor
                .last_publish
                .as_ref()
                .map_or(LmsStatus::Auto, |p| p.lms_status)
        });

        let learner_name = {
            let name = api.get_value(self.mapping.learner_name_key);
            if name.trim().is_empty() {
                None
            } else {
                Some(name)
            }
        };

        let count = api.get_value(self.mapping.interaction.count_key);
        match count.trim().parse::<u64>() {
            Ok(index) => self.interaction_index = Some(index),
            Err(_) => {
                self.interaction_index = None;
                warnings.push(format!(
                    "{} is not a non-negative integer; interaction reporting disabled",
                    self.mapping.interaction.count_key
                ));
            }
        }

        let statuses = self.mapping.read_statuses(api);
        self.scorm12_rank = match self.mapping.standard {
            Standard::Scorm12 => statuses
                .first()
                .and_then(|s| parse_lesson_status(s))
                .map_or(0, |ls| scorm12_rank(ls, self.lms_status)),
            Standard::Scorm2004 => 0,
        };
        self.ever_completed = match self.mapping.standard {
            Standard::Scorm12 => matches!(
                statuses.first().map(String::as_str),
                Some("completed" | "passed")
            ),
            Standard::Scorm2004 => {
                statuses.first().is_some_and(|s| s == "completed")
                    || statuses.get(1).is_some_and(|s| s == "passed")
            }
        };
        if self.mapping.is_finished(&statuses) {
            self.completed = true;
        } else if self.mapping.is_first_launch(&statuses) {
            let mut last_status = None;
            self.mapping.write_status(
                api,
                CompletionStatus::Incomplete,
                &mut last_status,
                &mut warnings,
                self.lms_status,
            );
        }
        if self.mapping.is_passed_for(&statuses, self.lms_status) {
            self.passed = true;
            self.best_passed_score = api
                .get_value(self.mapping.score.raw)
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|&percent| percent.is_finite() && (0.0..=100.0).contains(&percent));
        }

        let suspend_data = api.get_value(self.mapping.suspend_key);
        if suspend_data.is_empty() {
            self.last_suspend = None;
            (
                StartPlan {
                    resume: None,
                    learner_name,
                },
                warnings,
            )
        } else {
            match decode_suspend_report(course, &suspend_data) {
                Ok((state, imported)) => {
                    if let Some(report) = imported {
                        warnings.push(report.to_string());
                    }
                    self.last_suspend = Some(suspend_data);
                    (
                        StartPlan {
                            resume: Some(state),
                            learner_name,
                        },
                        warnings,
                    )
                }
                Err(err) => {
                    self.last_suspend = None;
                    warnings.push(format!("failed to decode suspend_data: {err}"));
                    (
                        StartPlan {
                            resume: None,
                            learner_name,
                        },
                        warnings,
                    )
                }
            }
        }
    }

    /// Update LMS state after an input is handled by the player.
    ///
    /// Effects are handled in order. Suspend data is written once at the end if
    /// durable state changed, followed by at most one commit if any effect
    /// required it. An `Exit` effect finishes the session using `session_ms`.
    pub fn after_input(
        &mut self,
        api: &mut impl CmiApi,
        course: &Course,
        state: &PlayerState,
        effects: &[Effect],
        session_ms: u64,
    ) -> Vec<String> {
        if !self.active || self.finished {
            return Vec::new();
        }

        let mut warnings = Vec::new();
        let mut durable_changed = false;
        let mut needs_commit = false;
        let mut should_finish = false;
        let mut last_status: Option<CompletionStatus> = None;

        for effect in effects {
            match effect {
                Effect::Score {
                    percent, status, ..
                } => {
                    self.handle_score(api, *percent, *status, &mut last_status, &mut warnings);
                    needs_commit = true;
                }
                Effect::Completion { status } => {
                    self.handle_completion(api, *status, &mut last_status, &mut warnings);
                    needs_commit = true;
                }
                Effect::SlideEntered { slide } => {
                    self.slide_entered_ms = Some(session_ms);
                    self.mapping.write_location(api, slide, &mut warnings);
                    durable_changed = true;
                    needs_commit = true;
                }
                Effect::StateChanged { .. } | Effect::VariableChanged { .. } => {
                    durable_changed = true;
                }
                // The lightboxed slide becomes visited, so progress is durable,
                // but `cmi.location` stays on the base slide.
                Effect::LightboxOpened { .. } | Effect::LightboxClosed { .. } => {
                    durable_changed = true;
                }
                Effect::QuestionAnswered { slide, .. } => {
                    let timing = AnswerTiming {
                        latency_ms: self
                            .slide_entered_ms
                            .map(|entered| session_ms.saturating_sub(entered)),
                        clock: self.clock,
                    };
                    self.write_interaction(api, course, state, slide, timing, &mut warnings);
                    durable_changed = true;
                    needs_commit = true;
                }
                Effect::Exit => {
                    should_finish = true;
                }
                // The fresh progress replaces the saved one at once. A status or score
                // already reported stays: SCORM cannot take a completion back.
                Effect::Restarted => {
                    durable_changed = true;
                    needs_commit = true;
                }
                Effect::LayerShown { .. }
                | Effect::LayerHidden { .. }
                | Effect::Media { .. }
                | Effect::MediaSeek { .. }
                | Effect::CueReached { .. }
                | Effect::TimelinePaused { .. }
                | Effect::TimelineResumed { .. }
                | Effect::ChoiceSelected { .. }
                | Effect::TextEntryChanged { .. }
                | Effect::SequenceChanged { .. }
                | Effect::MatchChanged { .. }
                | Effect::WordBankChanged { .. }
                | Effect::HotspotMarked { .. }
                | Effect::ItemDropped { .. }
                | Effect::ObjectMoved { .. }
                | Effect::ObjectDropped { .. }
                | Effect::AnswerRequired
                | Effect::MarkerOpened { .. }
                | Effect::MarkerClosed { .. }
                | Effect::ZoomOpened { .. }
                | Effect::ZoomClosed { .. }
                | Effect::VideoWindowOpened { .. }
                | Effect::VideoWindowClosed { .. }
                | Effect::TimerStarted { .. }
                | Effect::TimerPaused { .. }
                | Effect::TimerEnded { .. }
                | Effect::TimerReset { .. }
                | Effect::OpenUrl { .. }
                | Effect::RunJavaScript { .. }
                | Effect::MediaMute { .. }
                | Effect::ReviewChanged { .. }
                | Effect::Print { .. }
                | Effect::Warning { .. } => {}
            }
        }

        if durable_changed {
            self.write_suspend_data(api, course, state, &mut warnings);
        }

        if should_finish {
            warnings.extend(self.finish_session(api, session_ms));
        } else if needs_commit && !api.commit() {
            warnings.push(format!("commit failed: {}", api.last_error()));
        }

        warnings
    }

    /// Save the session without ending it: the exit value, the session time so
    /// far and a commit, but no `Finish`/`Terminate`. Used when the page may go
    /// away but could come back (`beforeunload`, a hidden tab, a page entering the
    /// back/forward cache). A later [`LmsBridge::finish_session`] still runs once.
    pub fn checkpoint(&mut self, api: &mut impl CmiApi, session_ms: u64) -> Vec<String> {
        if !self.active || self.finished {
            return Vec::new();
        }
        let mut warnings = Vec::new();
        let exit_value = if self.completed {
            self.mapping.exit_finished
        } else {
            self.mapping.exit_suspend
        };
        set_cmi(api, self.mapping.exit_key, exit_value, &mut warnings);
        self.mapping
            .write_session_time(api, session_ms, &mut warnings);
        if !api.commit() {
            warnings.push(format!("commit failed: {}", api.last_error()));
        }
        warnings
    }

    /// Finish the LMS session.
    ///
    /// Sets the standard's exit value to `"suspend"` while not completed, or
    /// `""` (1.2) / `"normal"` (2004) once passed, failed, or completed. Sets
    /// the session time, commits, and finishes. Subsequent calls do nothing.
    pub fn finish_session(&mut self, api: &mut impl CmiApi, session_ms: u64) -> Vec<String> {
        if !self.active || self.finished {
            return Vec::new();
        }
        self.finished = true;

        let mut warnings = Vec::new();

        let exit_value = if self.completed {
            self.mapping.exit_finished
        } else {
            self.mapping.exit_suspend
        };
        set_cmi(api, self.mapping.exit_key, exit_value, &mut warnings);

        self.mapping
            .write_session_time(api, session_ms, &mut warnings);

        if !api.commit() {
            warnings.push(format!("commit failed: {}", api.last_error()));
        }

        if !api.finish() {
            warnings.push(format!("finish failed: {}", api.last_error()));
        }

        warnings
    }

    fn handle_score(
        &mut self,
        api: &mut impl CmiApi,
        percent: u8,
        status: CompletionStatus,
        last_status: &mut Option<CompletionStatus>,
        warnings: &mut Vec<String>,
    ) {
        let percent_f = f64::from(percent);
        let status_allowed = match self.mapping.standard {
            Standard::Scorm12 => {
                is_protected_status(map_status(status, self.lms_status), self.lms_status)
            }
            Standard::Scorm2004 => status == CompletionStatus::Passed,
        };
        if self.passed
            && (!status_allowed || self.best_passed_score.is_some_and(|best| percent_f < best))
        {
            return;
        }
        self.mapping.write_score(api, percent, warnings);
        let allow_status_write = match self.mapping.standard {
            Standard::Scorm12 => {
                scorm12_rank(map_status(status, self.lms_status), self.lms_status)
                    >= self.scorm12_rank
            }
            Standard::Scorm2004 => !(self.ever_completed && status == CompletionStatus::Incomplete),
        };
        if allow_status_write {
            self.mapping
                .write_status(api, status, last_status, warnings, self.lms_status);
            self.raise_scorm12_rank(status);
            let now_ever_completed = match self.mapping.standard {
                Standard::Scorm12 => matches!(
                    map_status(status, self.lms_status),
                    LessonStatus::Completed | LessonStatus::Passed
                ),
                Standard::Scorm2004 => matches!(
                    status,
                    CompletionStatus::Passed
                        | CompletionStatus::Completed
                        | CompletionStatus::Failed
                ),
            };
            if now_ever_completed {
                self.ever_completed = true;
            }
        }
        if status_allowed {
            self.passed = true;
            self.best_passed_score = Some(
                self.best_passed_score
                    .map_or(percent_f, |best| best.max(percent_f)),
            );
        }
        let is_finished_status = match self.mapping.standard {
            Standard::Scorm12 => !matches!(
                map_status(status, self.lms_status),
                LessonStatus::Incomplete
            ),
            Standard::Scorm2004 => matches!(
                status,
                CompletionStatus::Passed | CompletionStatus::Failed | CompletionStatus::Completed
            ),
        };
        if is_finished_status {
            self.completed = true;
        }
    }

    fn raise_scorm12_rank(&mut self, status: CompletionStatus) {
        if self.mapping.standard == Standard::Scorm12 {
            let rank = scorm12_rank(map_status(status, self.lms_status), self.lms_status);
            self.scorm12_rank = self.scorm12_rank.max(rank);
        }
    }

    fn handle_completion(
        &mut self,
        api: &mut impl CmiApi,
        status: CompletionStatus,
        last_status: &mut Option<CompletionStatus>,
        warnings: &mut Vec<String>,
    ) {
        let protected_after_pass = match self.mapping.standard {
            Standard::Scorm12 => {
                !is_protected_status(map_status(status, self.lms_status), self.lms_status)
            }
            Standard::Scorm2004 => {
                matches!(
                    status,
                    CompletionStatus::Failed | CompletionStatus::Incomplete
                )
            }
        };
        if self.passed && protected_after_pass {
            return;
        }
        let downgrade = match self.mapping.standard {
            Standard::Scorm12 => {
                scorm12_rank(map_status(status, self.lms_status), self.lms_status)
                    < self.scorm12_rank
            }
            Standard::Scorm2004 => self.ever_completed && status == CompletionStatus::Incomplete,
        };
        if downgrade {
            return;
        }
        self.mapping
            .write_status(api, status, last_status, warnings, self.lms_status);
        self.raise_scorm12_rank(status);
        let now_ever_completed = match self.mapping.standard {
            Standard::Scorm12 => matches!(
                map_status(status, self.lms_status),
                LessonStatus::Completed | LessonStatus::Passed
            ),
            Standard::Scorm2004 => matches!(
                status,
                CompletionStatus::Passed | CompletionStatus::Completed | CompletionStatus::Failed
            ),
        };
        if now_ever_completed {
            self.ever_completed = true;
        }
        if status == CompletionStatus::Passed
            || (self.mapping.standard == Standard::Scorm12
                && is_protected_status(map_status(status, self.lms_status), self.lms_status))
        {
            self.passed = true;
        }
        let is_finished_status = match self.mapping.standard {
            Standard::Scorm12 => !matches!(
                map_status(status, self.lms_status),
                LessonStatus::Incomplete
            ),
            Standard::Scorm2004 => matches!(
                status,
                CompletionStatus::Passed | CompletionStatus::Failed | CompletionStatus::Completed
            ),
        };
        if is_finished_status {
            self.completed = true;
        }
    }

    fn write_interaction(
        &mut self,
        api: &mut impl CmiApi,
        course: &Course,
        state: &PlayerState,
        slide: &str,
        timing: AnswerTiming,
        warnings: &mut Vec<String>,
    ) {
        let Some(index) = self.interaction_index else {
            return;
        };
        let Some(record) = interaction_record(course, slide, state) else {
            return;
        };
        let raw_id = format!("{slide}_a{}", record.attempt);
        let id = unique_sanitized_id(
            &raw_id,
            &mut self.seen_interaction_ids,
            self.mapping.interaction.id_limit,
        );
        if self
            .mapping
            .write_interaction(api, index, &id, &record, timing, warnings)
        {
            self.interaction_index = Some(index.saturating_add(1));
        }
    }

    fn write_suspend_data(
        &mut self,
        api: &mut impl CmiApi,
        course: &Course,
        state: &PlayerState,
        warnings: &mut Vec<String>,
    ) {
        let encoded = encode_suspend(course, state);
        let limit = self.mapping.suspend_limit;
        if encoded.len() > limit {
            warnings.push(format!(
                "suspend_data length {} exceeds limit {limit}",
                encoded.len()
            ));
        } else if self.last_suspend.as_deref() != Some(&encoded) {
            if api.set_value(self.mapping.suspend_key, &encoded) {
                self.last_suspend = Some(encoded);
            } else {
                warnings.push(format!(
                    "set_value {} failed: {}",
                    self.mapping.suspend_key,
                    api.last_error()
                ));
            }
        }
    }
}

/// SCORM 1.2 status order for `lms_status`: a write never lowers the rank already reported.
/// `Auto` lets a quiz result outrank a plain completion (`incomplete < completed < failed <
/// passed`); every other option keeps a completion (`incomplete < failed < completed < passed`).
fn scorm12_rank(written: LessonStatus, lms_status: LmsStatus) -> u8 {
    match (written, lms_status) {
        (LessonStatus::Passed, _) => 3,
        (LessonStatus::Failed, LmsStatus::Auto) => 2,
        (LessonStatus::Completed, LmsStatus::Auto) | (LessonStatus::Failed, _) => 1,
        (LessonStatus::Completed, _) => 2,
        (LessonStatus::Incomplete | LessonStatus::Browsed | LessonStatus::NotAttempted, _) => 0,
    }
}

fn parse_lesson_status(s: &str) -> Option<LessonStatus> {
    match s {
        "passed" => Some(LessonStatus::Passed),
        "completed" => Some(LessonStatus::Completed),
        "failed" => Some(LessonStatus::Failed),
        "incomplete" => Some(LessonStatus::Incomplete),
        "browsed" => Some(LessonStatus::Browsed),
        "not attempted" => Some(LessonStatus::NotAttempted),
        _ => None,
    }
}

fn is_protected_status(written: LessonStatus, lms_status: LmsStatus) -> bool {
    match lms_status {
        LmsStatus::Auto
        | LmsStatus::AutoKeepCompleted
        | LmsStatus::PassedIncomplete
        | LmsStatus::PassedFailed => written == LessonStatus::Passed,
        LmsStatus::CompletedIncomplete | LmsStatus::CompletedFailed => {
            matches!(written, LessonStatus::Passed | LessonStatus::Completed)
        }
    }
}

fn map_status(status: CompletionStatus, lms_status: LmsStatus) -> LessonStatus {
    match lms_status {
        LmsStatus::Auto | LmsStatus::AutoKeepCompleted => match status {
            CompletionStatus::Passed => LessonStatus::Passed,
            CompletionStatus::Failed => LessonStatus::Failed,
            CompletionStatus::Completed => LessonStatus::Completed,
            CompletionStatus::Incomplete => LessonStatus::Incomplete,
        },
        LmsStatus::PassedIncomplete => match status {
            CompletionStatus::Passed | CompletionStatus::Completed => LessonStatus::Passed,
            CompletionStatus::Failed | CompletionStatus::Incomplete => LessonStatus::Incomplete,
        },
        LmsStatus::PassedFailed => match status {
            CompletionStatus::Passed | CompletionStatus::Completed => LessonStatus::Passed,
            CompletionStatus::Failed => LessonStatus::Failed,
            CompletionStatus::Incomplete => LessonStatus::Incomplete,
        },
        LmsStatus::CompletedIncomplete => match status {
            CompletionStatus::Passed | CompletionStatus::Completed => LessonStatus::Completed,
            CompletionStatus::Failed | CompletionStatus::Incomplete => LessonStatus::Incomplete,
        },
        LmsStatus::CompletedFailed => match status {
            CompletionStatus::Passed | CompletionStatus::Completed => LessonStatus::Completed,
            CompletionStatus::Failed => LessonStatus::Failed,
            CompletionStatus::Incomplete => LessonStatus::Incomplete,
        },
    }
}

fn set_cmi(api: &mut impl CmiApi, key: &str, val: &str, warnings: &mut Vec<String>) {
    if !api.set_value(key, val) {
        warnings.push(format!("set_value {key} failed: {}", api.last_error()));
    }
}

/// The SCORM 1.2 form of a numeric correct pattern: an exact value
/// (`v[:]v`, or a bare number) as a plain decimal, anything else `None`.
fn scorm12_numeric_pattern(response: &Response) -> Option<Response> {
    let Response::Text(text) = response else {
        return None;
    };
    let value = match text.split_once("[:]") {
        Some((low, high)) if low == high => low,
        Some(_) => return None,
        None => text.as_str(),
    };
    value
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|_| Response::Text(value.to_owned()))
}
