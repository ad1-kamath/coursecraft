//! Course Autopilot: chunkable, wasm-safe automated learner simulation.
//!
//! Drives [`coursecraft_logic::Player`] with ordinary [`Input`]s and verifies
//! LMS/LRS reporting and resume fidelity via [`PretendLmsSession`]. Never
//! duplicates grading or navigation rules outside `coursecraft-logic`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use coursecraft_course::{
    Action, Course, Event, Object, ObjectKind, Question, QuestionKind, Slide, SlideTarget, Trigger,
};
use coursecraft_logic::{Effect, Input, PlayPlan, Player, PlayerState};
use serde::Serialize;

use crate::pretend_lms::{LmsTestStandard, LmsViolationView, PretendLmsSession};

/// Default number of question-bank draw seeds tested when a course has draws.
pub const DEFAULT_BANK_SEEDS: u32 = 10;
/// Maximum number of question-bank draw seeds allowed per run.
pub const MAX_BANK_SEEDS: u32 = 20;
/// Maximum player inputs executed for any single simulated learner.
pub const MAX_STEPS_PER_LEARNER: usize = 2_000;
/// Maximum total player inputs executed across all simulated learners.
pub const MAX_TOTAL_STEPS: usize = 20_000;

const MAX_STAGNANT_STEPS: usize = 40;
const MAX_CLICKS_PER_OBJECT: usize = 4;

/// Configuration for a Course Autopilot run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AutopilotOptions {
    pub standard: LmsTestStandard,
    pub seeds: u32,
    pub max_steps_per_learner: usize,
    pub max_total_steps: usize,
}

impl Default for AutopilotOptions {
    fn default() -> Self {
        Self {
            standard: LmsTestStandard::Scorm12,
            seeds: DEFAULT_BANK_SEEDS,
            max_steps_per_learner: MAX_STEPS_PER_LEARNER,
            max_total_steps: MAX_TOTAL_STEPS,
        }
    }
}

impl AutopilotOptions {
    fn clamped(self) -> Self {
        Self {
            standard: self.standard,
            seeds: self.seeds.clamp(1, MAX_BANK_SEEDS),
            max_steps_per_learner: self.max_steps_per_learner.clamp(1, MAX_STEPS_PER_LEARNER),
            max_total_steps: self.max_total_steps.clamp(1, MAX_TOTAL_STEPS),
        }
    }
}

/// Which simulated learner a run or finding belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LearnerKind {
    Pass,
    Fail,
    Resume,
    BankSeed(u32),
}

impl LearnerKind {
    fn label(self) -> String {
        match self {
            Self::Pass => "Pass".to_owned(),
            Self::Fail => "Fail".to_owned(),
            Self::Resume => "Resume".to_owned(),
            Self::BankSeed(seed) => format!("Bank seed {seed}"),
        }
    }

    const fn want_correct(self) -> bool {
        !matches!(self, Self::Fail)
    }

    const fn draw_seed(self) -> u32 {
        match self {
            Self::BankSeed(seed) => seed,
            Self::Pass | Self::Fail | Self::Resume => 1,
        }
    }
}

/// Outcome of a single simulated learner run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum LearnerOutcome {
    Passed,
    Failed(String),
    Stuck {
        slide_id: String,
        slide_title: String,
        reason: String,
    },
    NeedsManualTest(String),
}

impl LearnerOutcome {
    const fn is_ok(&self) -> bool {
        matches!(self, Self::Passed | Self::NeedsManualTest(_))
    }
}

/// A slide where a simulated learner could not make further progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StuckSlide {
    pub learner: String,
    pub slide_id: String,
    pub slide_title: String,
    pub reason: String,
}

/// A course feature that requires human testing in a browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ManualTestNote {
    pub slide_id: Option<String>,
    pub slide_title: Option<String>,
    pub reason: String,
}

/// Aggregated result of running Course Autopilot on a course.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutopilotReport {
    pub passed: bool,
    pub standard: LmsTestStandard,
    pub pass_outcome: LearnerOutcome,
    pub fail_outcome: LearnerOutcome,
    pub resume_outcome: LearnerOutcome,
    pub resume_slide_title: Option<String>,
    pub resume_slide_number: Option<usize>,
    pub fail_retried: bool,
    pub bank_seeds_run: u32,
    pub bank_seeds_passed: u32,
    pub peak_suspend_bytes: usize,
    pub suspend_limit: usize,
    pub suspend_overflow: bool,
    pub lms_violations: Vec<LmsViolationView>,
    pub stuck_slides: Vec<StuckSlide>,
    pub manual_tests: Vec<ManualTestNote>,
    pub total_steps: usize,
}

impl AutopilotReport {
    /// Plain-language summary suitable for CLI, MCP, and Publish UI.
    #[must_use]
    pub fn plain_summary(&self) -> String {
        self.summary_parts().join(", ")
    }

    /// The parts of [`Self::plain_summary`], each a sentence of its own to translate.
    #[must_use]
    pub fn summary_parts(&self) -> Vec<String> {
        let mut parts = Vec::new();
        parts.push(format_learner_summary("Pass", &self.pass_outcome, false));
        parts.push(format_learner_summary(
            "Fail",
            &self.fail_outcome,
            self.fail_retried,
        ));
        parts.push(format_resume_summary(
            &self.resume_outcome,
            self.resume_slide_number,
            self.resume_slide_title.as_deref(),
        ));
        if self.bank_seeds_run > 0 {
            parts.push(format!(
                "Question bank: {}/{} seeds passed",
                self.bank_seeds_passed, self.bank_seeds_run
            ));
        }
        let overflow_tag = if self.suspend_overflow {
            " (OVERFLOW)"
        } else {
            ""
        };
        parts.push(format!(
            "Peak resume data: {}/{} characters{}",
            self.peak_suspend_bytes, self.suspend_limit, overflow_tag
        ));
        if !self.lms_violations.is_empty() {
            parts.push(format!("{} LMS issue(s)", self.lms_violations.len()));
        }
        if !self.manual_tests.is_empty() {
            parts.push(format!(
                "{} item(s) need manual test",
                self.manual_tests.len()
            ));
        }
        parts
    }
}

fn format_learner_summary(name: &str, outcome: &LearnerOutcome, retried: bool) -> String {
    let retry_note = if retried { " (with retry)" } else { "" };
    match outcome {
        LearnerOutcome::Passed => format!("{name}{retry_note} works \u{2713}"),
        LearnerOutcome::NeedsManualTest(note) => {
            format!("{name}{retry_note} needs manual test ({note})")
        }
        LearnerOutcome::Failed(reason) => format!("{name}{retry_note} failed: {reason}"),
        LearnerOutcome::Stuck { slide_title, .. } => {
            format!("{name}{retry_note} stuck on '{slide_title}'")
        }
    }
}

fn format_resume_summary(
    outcome: &LearnerOutcome,
    slide_number: Option<usize>,
    slide_title: Option<&str>,
) -> String {
    match outcome {
        LearnerOutcome::Passed => match (slide_number, slide_title) {
            (Some(n), Some(title)) if !title.is_empty() => {
                format!("Resume returns to slide {n} ({title}) \u{2713}")
            }
            (Some(n), _) => format!("Resume returns to slide {n} \u{2713}"),
            _ => "Resume works \u{2713}".to_owned(),
        },
        LearnerOutcome::NeedsManualTest(note) => format!("Resume needs manual test ({note})"),
        LearnerOutcome::Failed(reason) => format!("Resume failed: {reason}"),
        LearnerOutcome::Stuck { slide_title, .. } => {
            format!("Resume stuck on '{slide_title}'")
        }
    }
}

struct ActiveLearner {
    kind: LearnerKind,
    lms: PretendLmsSession,
    state: PlayerState,
    plan: PlayPlan,
    steps: usize,
    elapsed_ms: u64,
    pending_inputs: VecDeque<Input>,
    current_slide_id: String,
    stagnant_steps: usize,
    clicked_objects: BTreeMap<String, usize>,
    submitted_this_attempt: bool,
    attempts_on_slide: u32,
    exited: bool,
    retried_quiz: bool,
    resume_checked: bool,
    resume_slide_title: Option<String>,
    resume_slide_number: Option<usize>,
    manual_note_slides: BTreeSet<String>,
}

/// Chunkable Course Autopilot runner that executes bounded slices of work per tick.
pub struct AutopilotRunner {
    course: Course,
    opts: AutopilotOptions,
    schedule: Vec<LearnerKind>,
    next_index: usize,
    active: Option<ActiveLearner>,
    pass_outcome: Option<LearnerOutcome>,
    fail_outcome: Option<LearnerOutcome>,
    resume_outcome: Option<LearnerOutcome>,
    resume_slide_title: Option<String>,
    resume_slide_number: Option<usize>,
    fail_retried: bool,
    bank_seeds_run: u32,
    bank_seeds_passed: u32,
    peak_suspend_bytes: usize,
    suspend_overflow: bool,
    lms_violations: Vec<LmsViolationView>,
    stuck_slides: Vec<StuckSlide>,
    manual_tests: Vec<ManualTestNote>,
    total_steps: usize,
}

impl AutopilotRunner {
    /// Create a new Course Autopilot runner for `course`.
    ///
    /// # Errors
    /// Returns an error message if `course` has validation errors and cannot be played.
    pub fn new(course: Course, opts: AutopilotOptions) -> Result<Self, String> {
        let opts = opts.clamped();
        if let Some(err) = course.first_error() {
            return Err(format!("Course cannot be played: {}", err.message));
        }
        // Learners play the resolved course: master triggers and playing master objects in
        // each slide (M76). No copy when no master needs it.
        let course = if course.masters_need_play() {
            course.for_play().into_owned()
        } else {
            course
        };
        // Verify Player can initialize with seed 1.
        let _ = Player::with_draw_seed(&course, 1)
            .map_err(|issues| format!("Course cannot start ({} issue(s))", issues.len()))?;

        let mut schedule = vec![LearnerKind::Pass, LearnerKind::Fail, LearnerKind::Resume];
        if course_has_draws(&course) {
            for seed in 1..=opts.seeds {
                schedule.push(LearnerKind::BankSeed(seed));
            }
        }

        let manual_tests = scan_course_manual_tests(&course);

        Ok(Self {
            course,
            opts,
            schedule,
            next_index: 0,
            active: None,
            pass_outcome: None,
            fail_outcome: None,
            resume_outcome: None,
            resume_slide_title: None,
            resume_slide_number: None,
            fail_retried: false,
            bank_seeds_run: 0,
            bank_seeds_passed: 0,
            peak_suspend_bytes: 0,
            suspend_overflow: false,
            lms_violations: Vec::new(),
            stuck_slides: Vec::new(),
            manual_tests,
            total_steps: 0,
        })
    }

    /// Execute at most `max_inputs` player inputs and return `true` when all learners finish.
    pub fn step_chunk(&mut self, max_inputs: usize) -> bool {
        let budget = max_inputs.max(1);
        let mut used = 0;

        while used < budget {
            if self.total_steps >= self.opts.max_total_steps {
                self.abort_remaining_for_total_cap();
                return true;
            }

            if self.active.is_none() {
                if !self.start_next_learner() {
                    return true;
                }
                used += 1;
                continue;
            }

            let step_outcome = self.step_active_learner();
            used += 1;
            if let Some(outcome) = step_outcome {
                self.finish_active_learner(outcome);
            }
        }

        self.active.is_none() && self.next_index >= self.schedule.len()
    }

    /// Approximate progress in `0.0..=1.0`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        if self.schedule.is_empty() {
            return 1.0;
        }
        let completed = self
            .next_index
            .saturating_sub(usize::from(self.active.is_some()));
        let base = completed as f32 / self.schedule.len() as f32;
        if let Some(active) = &self.active {
            let frac = (active.steps as f32 / self.opts.max_steps_per_learner as f32).min(0.95);
            (base + frac / self.schedule.len() as f32).min(1.0)
        } else {
            base.min(1.0)
        }
    }

    /// Consume the runner and return the final [`AutopilotReport`].
    #[must_use]
    pub fn into_report(self) -> AutopilotReport {
        let pass_outcome = self
            .pass_outcome
            .unwrap_or_else(|| LearnerOutcome::Failed("Pass learner did not run.".to_owned()));
        let fail_outcome = self
            .fail_outcome
            .unwrap_or_else(|| LearnerOutcome::Failed("Fail learner did not run.".to_owned()));
        let resume_outcome = self
            .resume_outcome
            .unwrap_or_else(|| LearnerOutcome::Failed("Resume learner did not run.".to_owned()));

        let all_ok = pass_outcome.is_ok()
            && fail_outcome.is_ok()
            && resume_outcome.is_ok()
            && self.bank_seeds_passed == self.bank_seeds_run
            && self.lms_violations.is_empty()
            && !self.suspend_overflow;

        AutopilotReport {
            passed: all_ok,
            standard: self.opts.standard,
            pass_outcome,
            fail_outcome,
            resume_outcome,
            resume_slide_title: self.resume_slide_title,
            resume_slide_number: self.resume_slide_number,
            fail_retried: self.fail_retried,
            bank_seeds_run: self.bank_seeds_run,
            bank_seeds_passed: self.bank_seeds_passed,
            peak_suspend_bytes: self.peak_suspend_bytes,
            suspend_limit: self.opts.standard.suspend_limit(),
            suspend_overflow: self.suspend_overflow,
            lms_violations: self.lms_violations,
            stuck_slides: self.stuck_slides,
            manual_tests: self.manual_tests,
            total_steps: self.total_steps,
        }
    }

    fn start_next_learner(&mut self) -> bool {
        let Some(&kind) = self.schedule.get(self.next_index) else {
            return false;
        };
        self.next_index += 1;

        let mut lms = PretendLmsSession::new(self.opts.standard, &self.course);
        let Ok(mut player) = Player::with_draw_seed(&self.course, kind.draw_seed()) else {
            self.record_outcome(
                kind,
                LearnerOutcome::Failed("Could not initialize player.".to_owned()),
            );
            return true;
        };
        let plan = player.play_plan();
        let effects = player.handle(&Input::Start);
        self.total_steps += 1;
        lms.on_effects(&self.course, &player, &effects, 0);
        record_effects_manual_notes(&mut self.manual_tests, player.current_slide(), &effects);

        let slide_id = player
            .current_slide()
            .map(|s| s.id.clone())
            .unwrap_or_default();

        let mut active = ActiveLearner {
            kind,
            lms,
            state: player.into_state(),
            plan,
            steps: 1,
            elapsed_ms: 0,
            pending_inputs: VecDeque::new(),
            current_slide_id: slide_id,
            stagnant_steps: 0,
            clicked_objects: BTreeMap::new(),
            submitted_this_attempt: false,
            attempts_on_slide: 0,
            exited: false,
            retried_quiz: false,
            resume_checked: false,
            resume_slide_title: None,
            resume_slide_number: None,
            manual_note_slides: BTreeSet::new(),
        };
        Self::note_effects_on_active(&mut active, &effects);
        self.active = Some(active);
        true
    }

    fn step_active_learner(&mut self) -> Option<LearnerOutcome> {
        let max_steps = self.opts.max_steps_per_learner;
        let course = &self.course;

        let mut active = self.active.take()?;

        if active.steps >= max_steps {
            let (slide_id, slide_title) = current_slide_id_title(course, &active);
            let outcome = LearnerOutcome::Stuck {
                slide_id,
                slide_title,
                reason: format!("Reached step cap ({max_steps} steps)."),
            };
            self.active = Some(active);
            return Some(outcome);
        }

        let mut player = match Player::resume_trusted(course, active.state.clone(), &active.plan) {
            Ok(p) => p,
            Err(issues) => {
                self.active = Some(active);
                return Some(LearnerOutcome::Failed(format!(
                    "Player state invalid ({} issue(s)).",
                    issues.len()
                )));
            }
        };

        // If the learner already exited on Start, finish immediately without extra LMS calls.
        if active.exited {
            let outcome = evaluate_finished_learner(course, &active);
            self.active = Some(active);
            return Some(outcome);
        }

        // For Resume learner, test close_and_reopen at the midpoint slide.
        if active.kind == LearnerKind::Resume && !active.resume_checked {
            let play_len = player.play_order().len();
            let midpoint_idx = (play_len / 2).min(play_len.saturating_sub(1));
            let current_pos = player
                .current_slide()
                .and_then(|s| player.slide_position(&s.id))
                .unwrap_or(0);
            if current_pos >= midpoint_idx {
                match run_resume_check(
                    course,
                    &mut active,
                    &player,
                    &mut self.total_steps,
                    &mut self.manual_tests,
                ) {
                    Ok(resumed_player) => player = resumed_player,
                    Err(outcome) => {
                        self.active = Some(active);
                        return Some(outcome);
                    }
                }
            }
        }

        // Asked whether to restart, the learner goes on: a restart would loop the walk.
        if player.restart_asked() {
            active.pending_inputs.clear();
            active
                .pending_inputs
                .push_back(Input::AnswerRestart { restart: false });
        }

        // If no queued inputs, decide the next action from current Player state.
        if active.pending_inputs.is_empty() {
            match decide_next_inputs(course, &player, &mut active) {
                Decision::Inputs(inputs) => {
                    active.pending_inputs.extend(inputs);
                }
                Decision::Done => {
                    if active.kind == LearnerKind::Resume
                        && !active.resume_checked
                        && let Err(outcome) = run_resume_check(
                            course,
                            &mut active,
                            &player,
                            &mut self.total_steps,
                            &mut self.manual_tests,
                        )
                    {
                        self.active = Some(active);
                        return Some(outcome);
                    }
                    let outcome = evaluate_finished_learner(course, &active);
                    self.active = Some(active);
                    return Some(outcome);
                }
                Decision::Stuck {
                    slide_id,
                    slide_title,
                    reason,
                } => {
                    self.active = Some(active);
                    return Some(LearnerOutcome::Stuck {
                        slide_id,
                        slide_title,
                        reason,
                    });
                }
            }
        }

        let Some(input) = active.pending_inputs.pop_front() else {
            self.active = Some(active);
            return None;
        };

        if let Input::Tick { ms } = input {
            active.elapsed_ms = active.elapsed_ms.saturating_add(u64::from(ms));
        }

        let effects = player.handle(&input);
        active.steps += 1;
        self.total_steps += 1;
        active
            .lms
            .on_effects(course, &player, &effects, active.elapsed_ms);
        record_effects_manual_notes(&mut self.manual_tests, player.current_slide(), &effects);
        Self::note_effects_on_active(&mut active, &effects);

        if active.exited {
            active.state = player.into_state();
            let outcome = evaluate_finished_learner(course, &active);
            self.active = Some(active);
            return Some(outcome);
        }

        let new_slide_id = player
            .current_slide()
            .map(|s| s.id.clone())
            .unwrap_or_default();
        if new_slide_id != active.current_slide_id {
            active.current_slide_id = new_slide_id;
            active.stagnant_steps = 0;
            active.clicked_objects.clear();
            active.submitted_this_attempt = false;
            active.attempts_on_slide = 0;
        } else {
            active.stagnant_steps += 1;
        }

        if active.stagnant_steps > MAX_STAGNANT_STEPS {
            let (slide_id, slide_title) = current_slide_id_title(course, &active);
            active.state = player.into_state();
            self.active = Some(active);
            return Some(LearnerOutcome::Stuck {
                slide_id,
                slide_title,
                reason: "Made no progress on this slide.".to_owned(),
            });
        }

        active.state = player.into_state();
        self.active = Some(active);
        None
    }

    fn note_effects_on_active(active: &mut ActiveLearner, effects: &[Effect]) {
        for effect in effects {
            match effect {
                // A restart would loop the walk: the learner stops there, as at exit.
                Effect::Exit | Effect::Restarted => {
                    active.exited = true;
                }
                Effect::QuestionAnswered { attempts_left, .. } => {
                    active.submitted_this_attempt = true;
                    active.attempts_on_slide = active.attempts_on_slide.saturating_add(1);
                    if attempts_left.is_some_and(|n| n > 0) {
                        // Another attempt is allowed once any feedback layer closes.
                        active.submitted_this_attempt = false;
                    }
                }
                Effect::LayerHidden { .. } => {
                    active.submitted_this_attempt = false;
                }
                _ => {}
            }
        }
    }

    fn finish_active_learner(&mut self, outcome: LearnerOutcome) {
        let Some(active) = self.active.take() else {
            return;
        };
        let snap = active.lms.snapshot(&self.course);
        self.peak_suspend_bytes = self
            .peak_suspend_bytes
            .max(active.lms.peak_suspend_len())
            .max(snap.suspend_len);
        if snap.suspend_overflow {
            self.suspend_overflow = true;
        }
        for v in snap.violations {
            if !self.lms_violations.contains(&v) {
                self.lms_violations.push(v);
            }
        }
        if active.retried_quiz {
            self.fail_retried = true;
        }
        if active.kind == LearnerKind::Resume {
            self.resume_slide_title = active.resume_slide_title;
            self.resume_slide_number = active.resume_slide_number;
        }
        if let LearnerOutcome::Stuck {
            slide_id,
            slide_title,
            reason,
        } = &outcome
        {
            self.stuck_slides.push(StuckSlide {
                learner: active.kind.label(),
                slide_id: slide_id.clone(),
                slide_title: slide_title.clone(),
                reason: reason.clone(),
            });
        }
        self.record_outcome(active.kind, outcome);
    }

    fn record_outcome(&mut self, kind: LearnerKind, outcome: LearnerOutcome) {
        match kind {
            LearnerKind::Pass => self.pass_outcome = Some(outcome),
            LearnerKind::Fail => self.fail_outcome = Some(outcome),
            LearnerKind::Resume => self.resume_outcome = Some(outcome),
            LearnerKind::BankSeed(_) => {
                self.bank_seeds_run = self.bank_seeds_run.saturating_add(1);
                if outcome.is_ok() {
                    self.bank_seeds_passed = self.bank_seeds_passed.saturating_add(1);
                }
            }
        }
    }

    fn abort_remaining_for_total_cap(&mut self) {
        if let Some(active) = self.active.take() {
            let (slide_id, slide_title) = current_slide_id_title(&self.course, &active);
            let outcome = LearnerOutcome::Stuck {
                slide_id,
                slide_title,
                reason: format!("Reached total step cap ({}).", self.opts.max_total_steps),
            };
            self.active = Some(active);
            self.finish_active_learner(outcome);
        }
        while let Some(&kind) = self.schedule.get(self.next_index) {
            self.next_index += 1;
            self.record_outcome(
                kind,
                LearnerOutcome::Failed("Skipped after reaching total step cap.".to_owned()),
            );
        }
    }
}

/// Run Course Autopilot synchronously to completion.
///
/// # Errors
/// Returns an error string if `course` cannot be validated or started.
pub fn prove_course(course: &Course, opts: AutopilotOptions) -> Result<AutopilotReport, String> {
    let mut runner = AutopilotRunner::new(course.clone(), opts)?;
    while !runner.step_chunk(256) {}
    Ok(runner.into_report())
}

fn run_resume_check<'a>(
    course: &'a Course,
    active: &mut ActiveLearner,
    player: &Player<'a>,
    total_steps: &mut usize,
    manual_tests: &mut Vec<ManualTestNote>,
) -> Result<Player<'a>, LearnerOutcome> {
    active.resume_checked = true;
    let (resumed_state, check) = active
        .lms
        .close_and_reopen(course, player, active.elapsed_ms)
        .map_err(LearnerOutcome::Failed)?;
    if !check.ok {
        return Err(LearnerOutcome::Failed(check.detail));
    }
    if let Some(slide) = player.current_slide() {
        active.resume_slide_title = Some(slide.title.clone());
        active.resume_slide_number = player
            .slide_position(&slide.id)
            .map(|p| p.saturating_add(1));
    }
    active.state = resumed_state.clone();
    let mut resumed =
        Player::resume_trusted(course, resumed_state, &active.plan).map_err(|issues| {
            LearnerOutcome::Failed(format!(
                "Resumed state invalid ({} issue(s)).",
                issues.len()
            ))
        })?;
    if !resumed.state().started {
        let effects = resumed.handle(&Input::Start);
        active.steps += 1;
        *total_steps += 1;
        active
            .lms
            .on_effects(course, &resumed, &effects, active.elapsed_ms);
        record_effects_manual_notes(manual_tests, resumed.current_slide(), &effects);
        AutopilotRunner::note_effects_on_active(active, &effects);
    }
    Ok(resumed)
}

enum Decision {
    Inputs(Vec<Input>),
    Done,
    Stuck {
        slide_id: String,
        slide_title: String,
        reason: String,
    },
}

fn decide_next_inputs(
    course: &Course,
    player: &Player<'_>,
    active: &mut ActiveLearner,
) -> Decision {
    if player.state().lightbox.is_some() {
        return Decision::Inputs(vec![Input::CloseLightbox]);
    }
    let Some(slide) = player.current_slide() else {
        return Decision::Done;
    };

    // If a Fail learner's RetryQuiz button is scheduled later on the timeline, wait for it before exiting.
    if let Some(wait_ms) = pending_retry_wait_ms(player, slide, active) {
        return Decision::Inputs(vec![Input::Tick { ms: wait_ms }]);
    }

    // 1. Visible layer click triggers (retry, forward jump, hide_layer, complete, submit_results, exit).
    if let Some(obj_id) = find_layer_action_click(course, player, slide, active) {
        return click_object_decision(active, obj_id);
    }

    // 2. Question on current slide (if not locked and not yet submitted for this attempt).
    if let Some(decision) = decide_question_inputs(player, slide, active) {
        return decision;
    }

    // 3. Base slide advancing click trigger (retry, forward jump, complete, submit_results, exit).
    if !player.base_objects_hidden()
        && let Some(obj_id) = find_base_advancing_click(course, player, slide, active)
    {
        return click_object_decision(active, obj_id);
    }

    // 4. Interactive base/layer objects with Click triggers (e.g. tabs that unlock Next).
    if let Some(obj_id) = find_unclicked_trigger_object(course, player, slide, active) {
        return click_object_decision(active, obj_id);
    }

    // 4b. A freeform question the learner has answered by clicking (step 4)
    // still needs its Submit when Submit replaces navigation or the slide
    // is the last one: without it the bar hides Next forever and the
    // learner reads as stuck on a slide a learner could submit and leave.
    // The Fail learner submits an empty answer at step 2 instead.
    let nav_blocked = is_on_last_slide(player, slide)
        || !(player.can_next() && player.effective_player().nav_available());
    if nav_blocked && let Some(decision) = freeform_submit_decision(player, slide, active) {
        return decision;
    }

    // 5. If we are on the last slide in play order (and no timed trigger is still pending), finish cleanly.
    let elapsed = player.slide_elapsed_ms();
    let duration = player.slide_duration_ms();
    let is_last_slide = is_on_last_slide(player, slide);
    if is_last_slide && !(has_timed_trigger(player, slide) && elapsed < duration) {
        return Decision::Done;
    }

    // 6. Built-in Next button when available (and not on the last slide).
    if !is_last_slide && player.can_next() && player.effective_player().nav_available() {
        return Decision::Inputs(vec![Input::Next]);
    }

    // 6b. Next waits for the slide's videos: watch the next one.
    if !is_last_slide && let Some(decision) = watch_video_decision(player, slide, active) {
        return decision;
    }

    // 7. Wait for timeline / object start_ms / Next restriction if time remains on this slide.
    if elapsed < duration {
        if let Some(next_start) = next_object_start_ms(slide, elapsed) {
            return Decision::Inputs(vec![Input::Tick {
                ms: next_start.saturating_sub(elapsed),
            }]);
        }
        if has_timed_trigger(player, slide)
            || (!is_last_slide && player.goes_on_by_itself())
            || (!player.can_next() && player.effective_player().nav_available())
        {
            return Decision::Inputs(vec![Input::Tick {
                ms: duration.saturating_sub(elapsed),
            }]);
        }
    }

    Decision::Stuck {
        slide_id: slide.id.clone(),
        slide_title: slide.title.clone(),
        reason: "No enabled navigation, trigger, or Next button can advance from this slide."
            .to_owned(),
    }
}

/// Play the next video Next waits for, or end it when it plays: the learner sits
/// through it. `None` when there is none, it is not on the slide yet, or a learner
/// has no way to start it.
fn watch_video_decision(
    player: &Player<'_>,
    slide: &Slide,
    active: &mut ActiveLearner,
) -> Option<Decision> {
    let video = player.video_to_watch()?;
    let object = video.id.clone();
    if player.is_media_playing(&object) {
        // Played from its start to its end. A course does not hold how long its files
        // are, so no length goes with the end; the runtime needs none here.
        return Some(Decision::Inputs(vec![Input::MediaEnded {
            object,
            since_ms: None,
            duration_ms: None,
        }]));
    }
    // A layer that keeps clicks from the slide does not keep them from its own video.
    let on_base = slide.objects.iter().any(|o| o.id == object);
    if (on_base && player.base_clicks_prevented())
        || !is_object_clickable(player, &slide.objects, player.slide_elapsed_ms(), &object)
    {
        return None;
    }
    // Counted apart from clicks. An object id cannot hold a colon.
    let tries = active
        .clicked_objects
        .entry(format!("play:{object}"))
        .or_insert(0);
    if *tries >= MAX_CLICKS_PER_OBJECT {
        return None;
    }
    *tries += 1;
    let has_controls =
        matches!(&video.kind, ObjectKind::Video { controls, .. } if !controls.is_none());
    Some(Decision::Inputs(vec![if has_controls {
        Input::VideoPlayPause { object }
    } else {
        Input::Click { object }
    }]))
}

fn decide_question_inputs(
    player: &Player<'_>,
    slide: &Slide,
    active: &mut ActiveLearner,
) -> Option<Decision> {
    let question = slide.question.as_ref()?;
    if player.question_locked()
        || player.base_clicks_prevented()
        || active.submitted_this_attempt
        || active.attempts_on_slide >= 3
    {
        return None;
    }
    if question.kind == QuestionKind::Freeform || question.correct_when.is_some() {
        let _ = active.manual_note_slides.insert(slide.id.clone());
        if active.kind.want_correct() {
            // The learner answers by clicking the slide's own objects
            // (step 4). Submit happens later, only if navigation is
            // blocked until then (see `freeform_submit_decision`).
            return None;
        }
        // The Fail learner submits without clicking a choice: an
        // untouched freeform answer grades incorrect.
    }

    let elapsed = player.slide_elapsed_ms();
    let needed_ms = question_ready_ms(slide, question);
    if elapsed < needed_ms {
        return Some(Decision::Inputs(vec![Input::Tick {
            ms: needed_ms.saturating_sub(elapsed),
        }]));
    }

    let mut inputs = build_question_inputs(player, slide, question, active.kind.want_correct());
    if let Some(submit_btn) = find_submit_button(player, slide) {
        *active
            .clicked_objects
            .entry(submit_btn.clone())
            .or_insert(0) += 1;
        inputs.push(Input::Click { object: submit_btn });
    } else if has_click_submit_trigger(slide) {
        // Submit button exists but is currently disabled/hidden; let other triggers run first.
        return None;
    } else {
        inputs.push(Input::Submit);
    }
    active.submitted_this_attempt = true;
    Some(Decision::Inputs(inputs))
}

/// Submit a freeform question after the learner's clicks (step 4), for
/// slides where navigation stays unavailable until the question is
/// locked (typically the player bar's Submit) or the slide ends the play
/// order. Mirrors the submit tail of `decide_question_inputs`.
fn freeform_submit_decision(
    player: &Player<'_>,
    slide: &Slide,
    active: &mut ActiveLearner,
) -> Option<Decision> {
    let question = slide.question.as_ref()?;
    if question.kind != QuestionKind::Freeform && question.correct_when.is_none() {
        return None;
    }
    if player.question_locked()
        || player.base_clicks_prevented()
        || active.submitted_this_attempt
        || active.attempts_on_slide >= 3
    {
        return None;
    }
    let elapsed = player.slide_elapsed_ms();
    let needed_ms = question_ready_ms(slide, question);
    if elapsed < needed_ms {
        return Some(Decision::Inputs(vec![Input::Tick {
            ms: needed_ms.saturating_sub(elapsed),
        }]));
    }
    let inputs = if let Some(submit_btn) = find_submit_button(player, slide) {
        *active
            .clicked_objects
            .entry(submit_btn.clone())
            .or_insert(0) += 1;
        vec![Input::Click { object: submit_btn }]
    } else if has_click_submit_trigger(slide) {
        // Custom Submit exists but is not clickable yet; let other steps run.
        return None;
    } else {
        vec![Input::Submit]
    };
    active.submitted_this_attempt = true;
    Some(Decision::Inputs(inputs))
}

fn question_ready_ms(slide: &Slide, question: &Question) -> u32 {
    let mut ready = 0u32;
    let limit = slide.duration_ms;
    let mut consider = |obj_id: &str| {
        if let Some(obj) = slide.objects.iter().find(|o| o.id == obj_id)
            && obj.timing.start_ms <= limit
        {
            ready = ready.max(obj.timing.start_ms);
        }
    };
    for trigger in &slide.triggers {
        if !trigger.disabled
            && matches!(trigger.action, Action::SubmitQuestion)
            && let Event::Click { object } = &trigger.when
        {
            consider(object);
        }
    }
    if let Some(img_id) = &question.hotspot_image {
        consider(img_id);
    }
    for drag in &question.drag_items {
        consider(&drag.item);
        if let Some(target) = &drag.target {
            consider(target);
        }
    }
    ready
}

fn has_click_submit_trigger(slide: &Slide) -> bool {
    slide.triggers.iter().any(|t| {
        !t.disabled
            && matches!(t.action, Action::SubmitQuestion)
            && matches!(t.when, Event::Click { .. })
    })
}

fn is_on_last_slide(player: &Player<'_>, slide: &Slide) -> bool {
    player
        .play_order()
        .last()
        .is_some_and(|last| last.id == slide.id)
}

fn is_forward_jump(
    course: &Course,
    player: &Player<'_>,
    slide: &Slide,
    target: &SlideTarget,
) -> bool {
    let Some(cur_pos) = player.slide_position(&slide.id) else {
        return false;
    };
    match target {
        SlideTarget::Next => !is_on_last_slide(player, slide),
        SlideTarget::Previous | SlideTarget::LastVisited => false,
        SlideTarget::Id(id) => player.slide_position(id).is_some_and(|pos| pos > cur_pos),
        SlideTarget::Scene(scene_id) => course
            .scenes
            .iter()
            .find(|sc| sc.id == *scene_id)
            .and_then(|sc| sc.start_slide_id())
            .and_then(|start| player.slide_position(start))
            .is_some_and(|pos| pos > cur_pos),
    }
}

fn click_object_decision(active: &mut ActiveLearner, obj_id: String) -> Decision {
    let count = active.clicked_objects.entry(obj_id.clone()).or_insert(0);
    *count += 1;
    Decision::Inputs(vec![Input::Click { object: obj_id }])
}

fn layer_elapsed_ms(player: &Player<'_>, layer_id: &str) -> u32 {
    player
        .state()
        .layer_clocks
        .get(layer_id)
        .map_or(0, |clock| clock.ms)
}

fn find_layer_action_click(
    course: &Course,
    player: &Player<'_>,
    slide: &Slide,
    active: &mut ActiveLearner,
) -> Option<String> {
    for layer_id in player.state().visible_layers.iter().rev() {
        let Some(layer) = slide.layer(layer_id) else {
            continue;
        };
        let elapsed = layer_elapsed_ms(player, layer_id);
        if let Some(obj) = pick_advancing_click(
            course,
            player,
            slide,
            &layer.triggers,
            &layer.objects,
            Some(elapsed),
            active,
        ) {
            return Some(obj);
        }
    }
    None
}

fn find_base_advancing_click(
    course: &Course,
    player: &Player<'_>,
    slide: &Slide,
    active: &mut ActiveLearner,
) -> Option<String> {
    pick_advancing_click(
        course,
        player,
        slide,
        &slide.triggers,
        &slide.objects,
        None,
        active,
    )
}

fn pick_advancing_click(
    course: &Course,
    player: &Player<'_>,
    slide: &Slide,
    triggers: &[Trigger],
    objects: &[Object],
    layer_elapsed: Option<u32>,
    active: &mut ActiveLearner,
) -> Option<String> {
    let allow_hide_layer = layer_elapsed.is_some();
    let elapsed = layer_elapsed.unwrap_or_else(|| player.slide_elapsed_ms());
    // 1. Fail learner exercises RetryQuiz once before finishing/exiting.
    if active.kind == LearnerKind::Fail && !active.retried_quiz {
        for trigger in triggers {
            if trigger.disabled {
                continue;
            }
            if matches!(trigger.action, Action::RetryQuiz)
                && let Event::Click { object } = &trigger.when
                && can_click_object(player, objects, elapsed, object, active)
            {
                active.retried_quiz = true;
                return Some(object.clone());
            }
        }
    }

    // 2. Prefer forward navigation, layer dismissal, or one-shot completion/results actions.
    let mut exit_candidate: Option<String> = None;
    for trigger in triggers {
        if trigger.disabled {
            continue;
        }
        let Event::Click { object } = &trigger.when else {
            continue;
        };
        if !can_click_object(player, objects, elapsed, object, active) {
            continue;
        }
        let clicks = active.clicked_objects.get(object).copied().unwrap_or(0);
        match &trigger.action {
            Action::JumpToSlide { target } if is_forward_jump(course, player, slide, target) => {
                return Some(object.clone());
            }
            Action::HideLayer { .. } if allow_hide_layer => return Some(object.clone()),
            Action::CompleteCourse { .. } | Action::SubmitResults if clicks == 0 => {
                return Some(object.clone());
            }
            Action::ExitCourse if clicks == 0 && exit_candidate.is_none() => {
                exit_candidate = Some(object.clone());
            }
            _ => {}
        }
    }
    exit_candidate
}

fn is_safe_exploratory_object(
    course: &Course,
    player: &Player<'_>,
    slide: &Slide,
    triggers: &[Trigger],
    object_id: &str,
) -> bool {
    for trigger in triggers {
        if trigger.disabled {
            continue;
        }
        let Event::Click { object } = &trigger.when else {
            continue;
        };
        if object != object_id {
            continue;
        }
        match &trigger.action {
            Action::JumpToSlide { target } if !is_forward_jump(course, player, slide, target) => {
                return false;
            }
            Action::RetryQuiz
            | Action::ReviewQuiz
            | Action::ExitCourse
            | Action::RestartCourse { .. }
            | Action::SubmitQuestion
            | Action::LightboxSlide { .. } => return false,
            _ => {}
        }
    }
    true
}

fn find_unclicked_trigger_object(
    course: &Course,
    player: &Player<'_>,
    slide: &Slide,
    active: &ActiveLearner,
) -> Option<String> {
    let consider = |triggers: &[Trigger], objects: &[Object], elapsed: u32| -> Option<String> {
        for trigger in triggers {
            if trigger.disabled {
                continue;
            }
            let Event::Click { object } = &trigger.when else {
                continue;
            };
            if active.clicked_objects.get(object).copied().unwrap_or(0) > 0 {
                continue;
            }
            if !is_safe_exploratory_object(course, player, slide, triggers, object) {
                continue;
            }
            if can_click_object(player, objects, elapsed, object, active) {
                return Some(object.clone());
            }
        }
        None
    };

    for layer_id in player.state().visible_layers.iter().rev() {
        if let Some(layer) = slide.layer(layer_id)
            && let Some(id) = consider(
                &layer.triggers,
                &layer.objects,
                layer_elapsed_ms(player, layer_id),
            )
        {
            return Some(id);
        }
    }
    if !player.base_objects_hidden() {
        return consider(&slide.triggers, &slide.objects, player.slide_elapsed_ms());
    }
    None
}

fn find_submit_button(player: &Player<'_>, slide: &Slide) -> Option<String> {
    let elapsed = player.slide_elapsed_ms();
    for trigger in &slide.triggers {
        if trigger.disabled {
            continue;
        }
        if matches!(trigger.action, Action::SubmitQuestion)
            && let Event::Click { object } = &trigger.when
            && is_object_clickable(player, &slide.objects, elapsed, object)
        {
            return Some(object.clone());
        }
    }
    None
}

fn can_click_object(
    player: &Player<'_>,
    objects: &[Object],
    elapsed: u32,
    id: &str,
    active: &ActiveLearner,
) -> bool {
    if active.clicked_objects.get(id).copied().unwrap_or(0) >= MAX_CLICKS_PER_OBJECT {
        return false;
    }
    is_object_clickable(player, objects, elapsed, id)
}

fn is_object_clickable(player: &Player<'_>, objects: &[Object], _elapsed: u32, id: &str) -> bool {
    let state = player.object_state(id);
    if matches!(state, Some("disabled" | "hidden")) {
        return false;
    }
    if let Some(obj) = objects.iter().find(|o| o.id == id) {
        return player.sample_object(&obj.id).is_some();
    }
    player.object_is_live(id)
}

fn next_object_start_ms(slide: &Slide, elapsed: u32) -> Option<u32> {
    slide
        .objects
        .iter()
        .map(|o| o.timing.start_ms)
        .filter(|&start| start > elapsed && start <= slide.duration_ms)
        .min()
}

fn pending_retry_wait_ms(
    player: &Player<'_>,
    slide: &Slide,
    active: &ActiveLearner,
) -> Option<u32> {
    if active.kind != LearnerKind::Fail || active.retried_quiz {
        return None;
    }
    let check = |triggers: &[Trigger],
                 objects: &[Object],
                 elapsed: u32,
                 duration: u32,
                 is_base: bool|
     -> Option<u32> {
        for trigger in triggers {
            if trigger.disabled || !matches!(trigger.action, Action::RetryQuiz) {
                continue;
            }
            if let Event::Click { object } = &trigger.when
                && !matches!(player.object_state(object), Some("disabled" | "hidden"))
                && let Some(obj) = objects.iter().find(|o| o.id == *object)
                && (!is_base || !player.base_object_hidden(&obj.id))
                && obj.timing.start_ms > elapsed
                && obj.timing.start_ms <= duration
            {
                return Some(obj.timing.start_ms.saturating_sub(elapsed));
            }
        }
        None
    };
    for layer_id in player.state().visible_layers.iter().rev() {
        if let Some(layer) = slide.layer(layer_id)
            && let Some(wait) = check(
                &layer.triggers,
                &layer.objects,
                layer_elapsed_ms(player, layer_id),
                layer.duration_ms,
                false,
            )
        {
            return Some(wait);
        }
    }
    if !player.base_objects_hidden() {
        return check(
            &slide.triggers,
            &slide.objects,
            player.slide_elapsed_ms(),
            player.slide_duration_ms(),
            true,
        );
    }
    None
}

fn triggers_have_timed(triggers: &[Trigger]) -> bool {
    triggers.iter().any(|t| {
        !t.disabled
            && matches!(
                t.when,
                Event::TimelineEnds { .. }
                    | Event::TimelineReaches { .. }
                    | Event::TimerEnds { .. }
                    | Event::CueReached { .. }
                    | Event::MediaReaches { .. }
            )
    })
}

fn has_timed_trigger(player: &Player<'_>, slide: &Slide) -> bool {
    for layer_id in &player.state().visible_layers {
        if let Some(layer) = slide.layer(layer_id)
            && ((layer.hide_when_timeline_ends && layer.duration_ms > 0)
                || triggers_have_timed(&layer.triggers))
        {
            return true;
        }
    }
    let base_paused = player
        .state()
        .visible_layers
        .iter()
        .any(|id| slide.layer(id).is_some_and(|l| l.pause_base_timeline));
    !base_paused && triggers_have_timed(&slide.triggers)
}

/// Text the autopilot learner types into a numeric question: for a correct
/// run a number satisfying the first accepted answer that has one, for a
/// wrong run a number satisfying none (or plain text when every candidate
/// is accepted).
fn numeric_sample(question: &Question, want_correct: bool) -> String {
    use coursecraft_course::format_numeric_value;
    let candidates = |answer: &coursecraft_course::NumericAnswer| {
        let mut values = vec![
            answer.value,
            answer.value + 1.0,
            answer.value - 1.0,
            answer.value + 0.5,
            answer.value - 0.5,
        ];
        if let Some(upper) = answer.upper {
            values.push(upper);
            values.push(answer.value + (upper - answer.value) * 0.5);
        }
        values
    };
    // A count is a whole number from 0.
    let possible = |value: f64| !question.how_many || (value >= 0.0 && value.fract() == 0.0);
    if want_correct {
        for answer in &question.numeric_answers {
            if let Some(value) = candidates(answer)
                .into_iter()
                .find(|value| possible(*value) && answer.matches(*value))
            {
                return format_numeric_value(value);
            }
        }
        return "0".to_owned();
    }
    for value in [0.0, 1.0, -1.0, 42.0, -42.0, 2.5, 100.0, -100.0] {
        if possible(value)
            && question
                .numeric_answers
                .iter()
                .all(|answer| !answer.matches(value))
        {
            return format_numeric_value(value);
        }
    }
    "__wrong_answer__".to_owned()
}

/// A place for every item of a sequence with drop-downs: its own, or the next one's for a
/// wrong answer.
fn ranked_places(question: &Question, want_correct: bool) -> Vec<Input> {
    let step = usize::from(!want_correct);
    let places = question.choices.iter().cycle().skip(step);
    question
        .choices
        .iter()
        .zip(places)
        .map(|(item, place)| Input::MatchSelected {
            left: item.id.clone(),
            right: Some(place.id.clone()),
        })
        .collect()
}

/// The learner's moves for a sequence, or the places picked when it has drop-downs.
fn sequence_inputs(question: &Question, want_correct: bool) -> Vec<Input> {
    if question.drop_downs {
        return ranked_places(question, want_correct);
    }
    if want_correct {
        question
            .choices
            .iter()
            .enumerate()
            .map(|(to, c)| Input::SequenceMoved {
                choice: c.id.clone(),
                to,
            })
            .collect()
    } else if let Some(first) = question.choices.first()
        && question.choices.len() >= 2
    {
        vec![Input::SequenceMoved {
            choice: first.id.clone(),
            to: 1,
        }]
    } else {
        Vec::new()
    }
}

fn build_question_inputs(
    player: &Player<'_>,
    slide: &Slide,
    question: &Question,
    want_correct: bool,
) -> Vec<Input> {
    match question.kind {
        QuestionKind::MultipleChoice | QuestionKind::TrueFalse | QuestionKind::Likert => {
            let picked = if want_correct {
                question
                    .choices
                    .iter()
                    .find(|c| c.correct)
                    .or_else(|| question.choices.first())
            } else {
                question
                    .choices
                    .iter()
                    .find(|c| !c.correct)
                    .or_else(|| question.choices.first())
            };
            picked
                .map(|c| {
                    vec![Input::SelectChoice {
                        choice: c.id.clone(),
                    }]
                })
                .unwrap_or_default()
        }
        QuestionKind::MultipleResponse => {
            let desired: BTreeSet<&str> = if want_correct {
                question
                    .choices
                    .iter()
                    .filter(|c| c.correct)
                    .map(|c| c.id.as_str())
                    .collect()
            } else {
                // No incorrect choice to pick: pick one correct choice
                // instead. An empty selection grades nothing (the player
                // asks for an answer), which reads as stuck behind a
                // Submit bar; one correct choice alone grades incorrect.
                question
                    .choices
                    .iter()
                    .find(|c| !c.correct)
                    .or_else(|| question.choices.first())
                    .map(|c| c.id.as_str())
                    .into_iter()
                    .collect()
            };
            let current = &player.state().selected;
            question
                .choices
                .iter()
                .filter(|c| desired.contains(c.id.as_str()) != current.contains(&c.id))
                .map(|c| Input::SelectChoice {
                    choice: c.id.clone(),
                })
                .collect()
        }
        QuestionKind::FillIn => {
            let text = if want_correct {
                question
                    .accepted
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "answer".to_owned())
            } else {
                "__wrong_answer__".to_owned()
            };
            vec![Input::TextEntered { text }]
        }
        QuestionKind::Numeric => {
            vec![Input::TextEntered {
                text: numeric_sample(question, want_correct),
            }]
        }
        QuestionKind::ShortAnswer | QuestionKind::Essay => vec![Input::TextEntered {
            text: "Sample response".to_owned(),
        }],
        QuestionKind::Sequence => sequence_inputs(question, want_correct),
        QuestionKind::Matching => {
            if want_correct {
                question
                    .pairs
                    .iter()
                    .map(|p| Input::MatchSelected {
                        left: p.id.clone(),
                        right: Some(p.id.clone()),
                    })
                    .collect()
            } else if let (Some(first), Some(second)) =
                (question.pairs.first(), question.pairs.get(1))
            {
                vec![Input::MatchSelected {
                    left: first.id.clone(),
                    right: Some(second.id.clone()),
                }]
            } else {
                Vec::new()
            }
        }
        QuestionKind::Hotspot => {
            if want_correct {
                let limit = usize::try_from(question.markers.max(1)).unwrap_or(1);
                question
                    .regions
                    .iter()
                    .filter(|r| r.correct)
                    .take(limit)
                    .map(|r| Input::HotspotClicked {
                        x: r.x + r.w * 0.5,
                        y: r.y + r.h * 0.5,
                    })
                    .collect()
            } else if let Some(wrong) = question.regions.iter().find(|r| !r.correct) {
                vec![Input::HotspotClicked {
                    x: wrong.x + wrong.w * 0.5,
                    y: wrong.y + wrong.h * 0.5,
                }]
            } else if let Some(img_id) = &question.hotspot_image
                && let Some(obj) = slide.objects.iter().find(|o| o.id == *img_id)
            {
                vec![Input::HotspotClicked {
                    x: obj.frame.x + 1.0,
                    y: obj.frame.y + 1.0,
                }]
            } else {
                vec![Input::HotspotClicked { x: 0.0, y: 0.0 }]
            }
        }
        QuestionKind::DragDrop => {
            let centre = |target: &str| {
                slide
                    .objects
                    .iter()
                    .find(|o| o.id == target)
                    .map_or((0.0, 0.0), |o| {
                        (o.frame.x + o.frame.w * 0.5, o.frame.y + o.frame.h * 0.5)
                    })
            };
            // Only drops a learner could make: item and target on screen
            // (visible, in their timing window) and the item not disabled.
            // A hidden or disabled item refuses the drop, and submitting
            // after only refused drops asks for an answer forever.
            let drop_targets: Vec<String> = question
                .drop_targets
                .iter()
                .filter(|t| is_object_clickable(player, &slide.objects, 0, t))
                .cloned()
                .collect();
            if want_correct {
                question
                    .drag_items
                    .iter()
                    // A distractor belongs on no target, so a right answer leaves it be.
                    .filter(|d| {
                        d.target
                            .as_ref()
                            .is_some_and(|target| drop_targets.contains(target))
                            && is_object_clickable(player, &slide.objects, 0, &d.item)
                    })
                    .map(|d| {
                        let target = d.target.clone().unwrap_or_default();
                        let (x, y) = centre(&target);
                        Input::DragDropped {
                            item: d.item.clone(),
                            target: d.target.clone(),
                            x,
                            y,
                        }
                    })
                    .collect()
            } else {
                // Pick a placement a learner could make that still grades
                // incorrect at Submit. One wrong drop is not always
                // enough: with `return_if_wrong` it goes straight home
                // and nothing is left to grade, and two items that share
                // one target have no wrong target to swap onto. So try
                // the simple drops first (a distractor on a target, an
                // item on a wrong target, a single item correctly placed
                // while the rest stay off), simulating the placement
                // rules, and take the first that leaves a wrong answer
                // on the slide. Dropping every item on no target grades
                // nothing, which reads as stuck behind a Submit bar.
                let correct_target = |item: &str| {
                    question
                        .drag_items
                        .iter()
                        .find(|d| d.item == item)
                        .and_then(|d| d.target.clone())
                };
                let simulate = |seq: &[(String, String)]| {
                    let mut drops = player.state().drops.clone();
                    for (item, target) in seq {
                        if question.return_if_wrong
                            && correct_target(item).as_deref() != Some(target.as_str())
                        {
                            drops.remove(item);
                        } else {
                            if question.one_per_target {
                                drops.retain(|other, sitting| other == item || sitting != target);
                            }
                            drops.insert(item.clone(), target.clone());
                        }
                    }
                    drops
                };
                let grades = |drops: &BTreeMap<String, String>| {
                    !drops.is_empty()
                        && !question
                            .drag_items
                            .iter()
                            .all(|d| d.is_right_on(drops.get(&d.item).map(String::as_str)))
                };
                let mut candidates: Vec<Vec<(String, String)>> = Vec::new();
                for d in question
                    .drag_items
                    .iter()
                    .filter(|d| is_object_clickable(player, &slide.objects, 0, &d.item))
                {
                    match &d.target {
                        // A distractor on some target.
                        None => {
                            for target in &drop_targets {
                                candidates.push(vec![(d.item.clone(), target.clone())]);
                            }
                        }
                        Some(own) => {
                            // The item on a wrong target, then correctly
                            // placed while the rest stay off.
                            for target in &drop_targets {
                                if target != own {
                                    candidates.push(vec![(d.item.clone(), target.clone())]);
                                }
                            }
                            if drop_targets.contains(own) {
                                candidates.push(vec![(d.item.clone(), own.clone())]);
                            }
                        }
                    }
                }
                // No placement grades incorrect (every wrong drop goes
                // home): fall back to any placement that still grades,
                // rather than an empty submit that asks for an answer.
                let picked = candidates
                    .iter()
                    .find(|seq| grades(&simulate(seq)))
                    .or_else(|| candidates.iter().find(|seq| !simulate(seq).is_empty()));
                picked.map_or_else(Vec::new, |seq| {
                    seq.iter()
                        .map(|(item, target)| {
                            let (x, y) = centre(target);
                            Input::DragDropped {
                                item: item.clone(),
                                target: Some(target.clone()),
                                x,
                                y,
                            }
                        })
                        .collect()
                })
            }
        }
        QuestionKind::WordBank => {
            let blanks = question.word_bank_blanks().len();
            let bank = question.word_bank_words();
            if want_correct {
                // The bank starts with each blank's correct word, in order.
                (0..blanks)
                    .map(|blank| Input::WordBankPlaced {
                        blank,
                        word: Some(blank),
                    })
                    .collect()
            } else if blanks == 0 {
                Vec::new()
            } else {
                // Fill every blank, with at least one blank holding a word
                // whose text differs from its correct word. The assignment
                // stays a set of distinct bank indices, so applying the
                // inputs in order never moves a word out of a blank when
                // reuse is off. Prefer a distractor that differs from the
                // first blank's word; otherwise swap the first pair of
                // blanks whose correct words differ. When every bank word
                // reads the same, no wrong fill exists, so fill correctly
                // rather than leave blanks empty.
                let mut assignment: Vec<usize> = (0..blanks).collect();
                let differs = |idx: usize, blank: usize| {
                    bank.get(idx).map(String::as_str) != bank.get(blank).map(String::as_str)
                };
                if let Some(idx) = (blanks..bank.len()).find(|&idx| differs(idx, 0)) {
                    assignment[0] = idx;
                } else {
                    'swap: for i in 0..blanks {
                        for j in (i + 1)..blanks {
                            if differs(j, i) {
                                assignment[i] = j;
                                assignment[j] = i;
                                break 'swap;
                            }
                        }
                    }
                }
                assignment
                    .into_iter()
                    .enumerate()
                    .map(|(blank, word)| Input::WordBankPlaced {
                        blank,
                        word: Some(word),
                    })
                    .collect()
            }
        }
        QuestionKind::Freeform => Vec::new(),
    }
}

fn evaluate_finished_learner(course: &Course, active: &ActiveLearner) -> LearnerOutcome {
    let snap = active.lms.snapshot(course);
    if active.kind != LearnerKind::Fail
        && course.reporting_quiz().is_some()
        && snap.outcome == "failed"
    {
        if !active.manual_note_slides.is_empty() {
            return LearnerOutcome::NeedsManualTest(
                "Quiz includes a freeform or variable/state-graded question.".to_owned(),
            );
        }
        return LearnerOutcome::Failed("Pass learner did not pass the quiz.".to_owned());
    }
    LearnerOutcome::Passed
}

fn course_has_draws(course: &Course) -> bool {
    course.slides().any(|s| s.draw.is_some())
}

fn scan_course_manual_tests(course: &Course) -> Vec<ManualTestNote> {
    let mut notes = Vec::new();
    for slide in course
        .slides()
        .chain(course.banks.iter().flat_map(|b| b.slides.iter()))
    {
        if let Some(q) = &slide.question
            && (q.kind == QuestionKind::Freeform || q.correct_when.is_some())
        {
            push_unique_manual_note(
                &mut notes,
                ManualTestNote {
                    slide_id: Some(slide.id.clone()),
                    slide_title: Some(slide.title.clone()),
                    reason: "Freeform or variable/state-graded question needs a manual test."
                        .to_owned(),
                },
            );
        }
        let has_js = slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
            .any(|t| !t.disabled && matches!(t.action, Action::RunJavaScript { .. }));
        if has_js {
            push_unique_manual_note(
                &mut notes,
                ManualTestNote {
                    slide_id: Some(slide.id.clone()),
                    slide_title: Some(slide.title.clone()),
                    reason: "Run JavaScript needs a manual test in a browser.".to_owned(),
                },
            );
        }
    }
    notes
}

fn record_effects_manual_notes(
    notes: &mut Vec<ManualTestNote>,
    slide: Option<&Slide>,
    effects: &[Effect],
) {
    for effect in effects {
        if matches!(effect, Effect::RunJavaScript { .. }) {
            push_unique_manual_note(
                notes,
                ManualTestNote {
                    slide_id: slide.map(|s| s.id.clone()),
                    slide_title: slide.map(|s| s.title.clone()),
                    reason: "Run JavaScript needs a manual test in a browser.".to_owned(),
                },
            );
        }
    }
}

fn push_unique_manual_note(notes: &mut Vec<ManualTestNote>, note: ManualTestNote) {
    if !notes.contains(&note) {
        notes.push(note);
    }
}

fn current_slide_id_title(course: &Course, active: &ActiveLearner) -> (String, String) {
    let title = course
        .slide(&active.current_slide_id)
        .map(|s| s.title.clone())
        .unwrap_or_default();
    (active.current_slide_id.clone(), title)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn fail_autopilot_fills_every_blank_of_a_three_blank_word_bank() {
        let word_bank_course = |text: &str, distractors: serde_json::Value| {
            serde_json::from_value(json!({
                "schema_version": 1,
                "id": "wb-fail",
                "title": "WB Fail",
                "slide_size": { "w": 1280, "h": 720 },
                "scenes": [{
                    "id": "sc1",
                    "title": "Main",
                    "slides": [{
                        "id": "s1",
                        "title": "Words",
                        "duration_ms": 5000,
                        "objects": [{
                            "id": "btn-submit",
                            "kind": { "type": "button", "label": "Submit" },
                            "frame": { "x": 80, "y": 600, "w": 160, "h": 48 }
                        }],
                        "triggers": [{
                            "action": { "action": "submit_question" },
                            "when": { "event": "click", "object": "btn-submit" }
                        }],
                        "question": {
                            "kind": "word_bank",
                            "prompt": "Fill",
                            "choices": [],
                            "points": 10,
                            "word_bank_text": text,
                            "word_bank_distractors": distractors
                        }
                    }]
                }]
            }))
            .expect("parse word bank course")
        };

        // No distractors: the fail learner swaps two blanks' words and
        // fills the third, so the submit grades incorrect instead of
        // wedging on the still-empty third blank.
        let course: Course = word_bank_course("{one} {two} {three}", json!([]));
        let mut p = Player::new(&course).expect("player");
        p.handle(&Input::Start);
        let slide = &course.scenes[0].slides[0];
        let question = slide.question.as_ref().expect("question");
        let inputs = build_question_inputs(&p, slide, question, false);
        assert_eq!(inputs.len(), 3, "every blank gets an input: {inputs:?}");
        for input in &inputs {
            p.handle(input);
        }
        assert!(
            (0..3).all(|blank| p.word_bank_fill(blank).is_some()),
            "all three blanks are filled"
        );
        p.handle(&Input::Click {
            object: "btn-submit".to_owned(),
        });
        assert_eq!(
            p.state().answers.get("s1").map(|a| a.correct),
            Some(false),
            "the fail learner's word bank answer grades incorrect"
        );

        // A distractor whose text equals the first blank's correct word
        // must not be picked for that blank (it would grade correct).
        let course: Course = word_bank_course("{one} {two} {three}", json!(["one"]));
        let mut p = Player::new(&course).expect("player");
        p.handle(&Input::Start);
        let slide = &course.scenes[0].slides[0];
        let question = slide.question.as_ref().expect("question");
        let inputs = build_question_inputs(&p, slide, question, false);
        assert_eq!(inputs.len(), 3, "every blank gets an input: {inputs:?}");
        assert!(
            !inputs.iter().any(|input| matches!(
                input,
                Input::WordBankPlaced {
                    blank: 0,
                    word: Some(3)
                }
            )),
            "the duplicate distractor is not placed in blank 0: {inputs:?}"
        );
        for input in &inputs {
            p.handle(input);
        }
        p.handle(&Input::Click {
            object: "btn-submit".to_owned(),
        });
        assert_eq!(
            p.state().answers.get("s1").map(|a| a.correct),
            Some(false),
            "the fail learner still grades incorrect"
        );
    }

    #[test]
    fn rel0190_f3_test_course_fail_learner_drops_a_drag_item_on_a_wrong_target() {
        let dd_course = |drag_items: serde_json::Value, drop_targets: serde_json::Value| {
            serde_json::from_value(json!({
                "schema_version": 1,
                "id": "dd-fail",
                "title": "DD Fail",
                "slide_size": { "w": 1280, "h": 720 },
                "player": { "show_submit": true },
                "scenes": [{
                    "id": "sc1",
                    "title": "Main",
                    "slides": [
                        {
                            "id": "s1",
                            "title": "Sort",
                            "duration_ms": 5000,
                            "objects": [
                                { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }, "frame": { "x": 0, "y": 0, "w": 80, "h": 80 } },
                                { "id": "chip", "kind": { "type": "shape", "shape": "rectangle", "fill": "#223344" }, "frame": { "x": 0, "y": 120, "w": 80, "h": 80 } },
                                { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" }, "frame": { "x": 300, "y": 0, "w": 120, "h": 120 } },
                                { "id": "decoy", "kind": { "type": "shape", "shape": "rectangle", "fill": "#445566" }, "frame": { "x": 500, "y": 0, "w": 120, "h": 120 } }
                            ],
                            "question": {
                                "kind": "drag_drop",
                                "prompt": "Sort the cards.",
                                "choices": [],
                                "drag_items": drag_items,
                                "drop_targets": drop_targets,
                                "points": 10,
                                "attempts": 1
                            }
                        },
                        { "id": "s2", "title": "Done", "duration_ms": 1000 }
                    ]
                }]
            }))
            .expect("parse drag-drop course")
        };

        // Two items, two targets: the fail learner swaps one onto a wrong target.
        // One item plus a distractor: the fail learner drops the distractor on a target.
        for (drag_items, drop_targets) in [
            (
                json!([{ "item": "card", "target": "box" }, { "item": "chip", "target": "decoy" }]),
                json!(["box", "decoy"]),
            ),
            (
                json!([{ "item": "card", "target": "box" }, { "item": "chip" }]),
                json!(["box"]),
            ),
        ] {
            let course: Course = dd_course(drag_items, drop_targets);
            assert!(course.is_playable(), "{:?}", course.first_error());
            let report = prove_course(&course, AutopilotOptions::default()).expect("prove dd");
            assert!(
                report.passed,
                "both learners complete: {} | stuck: {:?}",
                report.plain_summary(),
                report.stuck_slides
            );
            assert_eq!(report.fail_outcome, LearnerOutcome::Passed);
            assert!(report.stuck_slides.is_empty(), "{:?}", report.stuck_slides);
        }
    }

    #[test]
    fn m108_b3_fail_learner_grades_instead_of_stalling_when_no_wrong_answer_exists() {
        // With the bar Submit on, an empty Fail answer is not graded (the
        // player asks for an answer) and navigation stays hidden, so the
        // learner reads as stuck. A multiple-response question where
        // every choice is correct offers the Fail learner nothing wrong
        // to pick; it must still submit something that grades.
        let course: Course = serde_json::from_value(json!({
            "schema_version": 1,
            "id": "b3-fail-grade",
            "title": "B3 Fail Grade",
            "slide_size": { "w": 800, "h": 600 },
            "player": { "show_submit": true },
            "scenes": [{
                "id": "sc1",
                "title": "Main",
                "slides": [
                    {
                        "id": "s1", "title": "Q", "duration_ms": 5000,
                        "question": {
                            "kind": "multiple_response",
                            "prompt": "Pick",
                            "choices": [
                                { "id": "a", "text": "A", "correct": true },
                                { "id": "b", "text": "B", "correct": true }
                            ],
                            "points": 10,
                            "attempts": 1
                        }
                    },
                    { "id": "s2", "title": "Done", "duration_ms": 1000 }
                ]
            }]
        }))
        .expect("parse course");
        let report = prove_course(&course, AutopilotOptions::default()).expect("prove course");
        assert!(
            report.passed && report.stuck_slides.is_empty(),
            "{} | stuck: {:?}",
            report.plain_summary(),
            report.stuck_slides
        );
    }

    #[test]
    fn hunt0191_f_fail_learner_skips_hidden_drag_item_when_choosing_a_wrong_answer() {
        // A legal drag-drop question may contain a hidden (or disabled) object
        // while a visible wrong drop is available: the fail learner should
        // drop a visible item on a wrong target instead of trying a hidden
        // distractor and reporting the course stuck.
        let course: Course = serde_json::from_value(json!({
            "schema_version": 1,
            "id": "dd-hidden-distractor",
            "title": "DD Hidden Distractor",
            "slide_size": { "w": 1280, "h": 720 },
            "player": { "show_submit": true },
            "scenes": [{
                "id": "sc1",
                "title": "Main",
                "slides": [
                    {
                        "id": "s1",
                        "title": "Sort",
                        "duration_ms": 5000,
                        "objects": [
                            { "id": "ghost", "initial_state": "hidden",
                              "kind": { "type": "shape", "shape": "rectangle", "fill": "#101010" },
                              "frame": { "x": 0, "y": 0, "w": 80, "h": 80 } },
                            { "id": "card",
                              "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                              "frame": { "x": 0, "y": 120, "w": 80, "h": 80 } },
                            { "id": "chip",
                              "kind": { "type": "shape", "shape": "rectangle", "fill": "#223344" },
                              "frame": { "x": 0, "y": 240, "w": 80, "h": 80 } },
                            { "id": "box",
                              "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                              "frame": { "x": 300, "y": 0, "w": 120, "h": 120 } },
                            { "id": "decoy",
                              "kind": { "type": "shape", "shape": "rectangle", "fill": "#445566" },
                              "frame": { "x": 500, "y": 0, "w": 120, "h": 120 } }
                        ],
                        "question": {
                            "kind": "drag_drop",
                            "prompt": "Sort the cards.",
                            "choices": [],
                            "drag_items": [
                                { "item": "ghost" },
                                { "item": "card", "target": "box" },
                                { "item": "chip", "target": "decoy" }
                            ],
                            "drop_targets": ["box", "decoy"],
                            "points": 10,
                            "attempts": 1
                        }
                    },
                    { "id": "s2", "title": "Done", "duration_ms": 1000 }
                ]
            }]
        }))
        .expect("parse drag-drop course");
        assert!(course.is_playable(), "{:?}", course.first_error());
        let report = prove_course(&course, AutopilotOptions::default()).expect("prove dd");
        assert!(
            report.passed,
            "both learners must complete: {} | stuck: {:?}",
            report.plain_summary(),
            report.stuck_slides
        );
        assert!(report.stuck_slides.is_empty(), "{:?}", report.stuck_slides);
    }

    #[test]
    fn m54_i09_autopilot_ignores_expired_objects_and_checks_visible_layer_timed_triggers() {
        let course: Course = serde_json::from_value(json!({
            "schema_version": 1,
            "id": "i09-timing-layers",
            "title": "I09 Timing & Layers",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Main",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "btn-early",
                            "kind": { "type": "button", "label": "Early" },
                            "frame": { "x": 40, "y": 40, "w": 120, "h": 40 },
                            "timing": { "start_ms": 0, "end_ms": 1000 }
                        },
                        {
                            "id": "btn-show-pause",
                            "kind": { "type": "button", "label": "Pause" },
                            "frame": { "x": 40, "y": 100, "w": 120, "h": 40 }
                        },
                        {
                            "id": "btn-show-hide-end",
                            "kind": { "type": "button", "label": "HideEnd" },
                            "frame": { "x": 40, "y": 160, "w": 120, "h": 40 }
                        },
                        {
                            "id": "btn-show-hide-zero",
                            "kind": { "type": "button", "label": "HideZero" },
                            "frame": { "x": 40, "y": 220, "w": 120, "h": 40 }
                        },
                        {
                            "id": "btn-show-timed",
                            "kind": { "type": "button", "label": "Timed" },
                            "frame": { "x": 40, "y": 280, "w": 120, "h": 40 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "timeline_ends" },
                            "action": { "action": "jump_to_slide", "target": "next" }
                        },
                        {
                            "when": { "event": "click", "object": "btn-show-pause" },
                            "action": { "action": "show_layer", "layer": "layer-pause-only" }
                        },
                        {
                            "when": { "event": "click", "object": "btn-show-hide-end" },
                            "action": { "action": "hide_layer", "layer": "layer-pause-only" }
                        },
                        {
                            "when": { "event": "click", "object": "btn-show-hide-end" },
                            "action": { "action": "show_layer", "layer": "layer-hide-end" }
                        },
                        {
                            "when": { "event": "click", "object": "btn-show-hide-zero" },
                            "action": { "action": "hide_layer", "layer": "layer-hide-end" }
                        },
                        {
                            "when": { "event": "click", "object": "btn-show-hide-zero" },
                            "action": { "action": "show_layer", "layer": "layer-hide-zero" }
                        },
                        {
                            "when": { "event": "click", "object": "btn-show-timed" },
                            "action": { "action": "hide_layer", "layer": "layer-hide-zero" }
                        },
                        {
                            "when": { "event": "click", "object": "btn-show-timed" },
                            "action": { "action": "show_layer", "layer": "layer-timed-trigger" }
                        }
                    ],
                    "layers": [
                        {
                            "id": "layer-timed-trigger",
                            "name": "Timed Trigger Layer",
                            "duration_ms": 2000,
                            "pause_base_timeline": true,
                            "triggers": [
                                {
                                    "when": { "event": "timeline_ends" },
                                    "action": { "action": "hide_layer", "layer": "layer-timed-trigger" }
                                }
                            ]
                        },
                        {
                            "id": "layer-hide-end",
                            "name": "Hide End Layer",
                            "duration_ms": 2000,
                            "pause_base_timeline": true,
                            "hide_when_timeline_ends": true
                        },
                        {
                            "id": "layer-hide-zero",
                            "name": "Hide Zero Layer",
                            "duration_ms": 0,
                            "pause_base_timeline": true,
                            "hide_when_timeline_ends": true
                        },
                        {
                            "id": "layer-pause-only",
                            "name": "Pause Only Layer",
                            "duration_ms": 2000,
                            "pause_base_timeline": true
                        }
                    ]
                }]
            }]
        }))
        .expect("parse i09-timing-layers course");

        let mut player = Player::new(&course).expect("player");
        let _ = player.handle(&Input::Start);
        let slide = course.slide("s1").expect("slide s1");

        // Object is clickable before end_ms, and no longer clickable after end_ms.
        assert!(is_object_clickable(&player, &slide.objects, 0, "btn-early"));
        let _ = player.handle(&Input::Tick { ms: 1500 });
        assert!(!is_object_clickable(
            &player,
            &slide.objects,
            1500,
            "btn-early"
        ));

        // Base slide has TimelineEnds -> true when no pausing layer is visible.
        assert!(has_timed_trigger(&player, slide));

        // Visible layer with pause_base_timeline and NO timed trigger / hide_when_timeline_ends -> false.
        let _ = player.handle(&Input::Click {
            object: "btn-show-pause".to_owned(),
        });
        assert!(!has_timed_trigger(&player, slide));

        // Visible layer with pause_base_timeline + hide_when_timeline_ends and duration_ms > 0 -> true.
        let _ = player.handle(&Input::Click {
            object: "btn-show-hide-end".to_owned(),
        });
        assert!(has_timed_trigger(&player, slide));

        // Visible layer with pause_base_timeline + hide_when_timeline_ends and duration_ms == 0 -> false.
        let _ = player.handle(&Input::Click {
            object: "btn-show-hide-zero".to_owned(),
        });
        assert!(!has_timed_trigger(&player, slide));

        // Visible layer with pause_base_timeline + TimelineEnds trigger -> true.
        let _ = player.handle(&Input::Click {
            object: "btn-show-timed".to_owned(),
        });
        assert!(has_timed_trigger(&player, slide));
    }

    #[test]
    fn m69_s6_question_inputs_wait_while_a_modal_layer_blocks_the_base() {
        let course: Course = serde_json::from_value(json!({
            "schema_version": 1, "id": "s6-modal", "title": "T",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{ "id": "sc", "title": "M", "slides": [{
                "id": "s1", "title": "S1", "duration_ms": 0,
                "objects": [{ "id": "open", "kind": { "type": "button", "label": "O" },
                    "frame": { "x": 0, "y": 0, "w": 40, "h": 40 } }],
                "triggers": [{ "when": { "event": "click", "object": "open" },
                    "action": { "action": "show_layer", "layer": "modal" } }],
                "layers": [{ "id": "modal", "name": "Modal", "prevent_base_clicks": true }],
                "question": { "kind": "multiple_choice", "prompt": "P", "points": 10,
                    "attempts": 2, "choices": [
                        { "id": "a", "text": "A", "correct": true },
                        { "id": "b", "text": "B" }] }
            }] }]
        }))
        .expect("course");
        let mut player = Player::new(&course).expect("player");
        let _ = player.handle(&Input::Start);
        let slide = player.current_slide().cloned().expect("slide");
        let mut active = ActiveLearner {
            kind: LearnerKind::Pass,
            lms: PretendLmsSession::new(LmsTestStandard::Scorm12, &course),
            state: player.state().clone(),
            plan: player.play_plan(),
            steps: 0,
            elapsed_ms: 0,
            pending_inputs: VecDeque::new(),
            current_slide_id: slide.id.clone(),
            stagnant_steps: 0,
            clicked_objects: BTreeMap::new(),
            submitted_this_attempt: false,
            attempts_on_slide: 0,
            exited: false,
            retried_quiz: false,
            resume_checked: false,
            resume_slide_title: None,
            resume_slide_number: None,
            manual_note_slides: BTreeSet::new(),
        };
        // Without the modal the autopilot answers.
        assert!(decide_question_inputs(&player, &slide, &mut active).is_some());
        let _ = player.handle(&Input::Click {
            object: "open".to_owned(),
        });
        assert!(player.base_clicks_prevented());
        // With the modal it sends nothing (no ignored answers, no empty submit).
        assert!(decide_question_inputs(&player, &slide, &mut active).is_none());
    }

    #[test]
    fn the_learners_watch_the_videos_next_waits_for() {
        let video = |id: &str, extra: serde_json::Value| {
            let mut object = json!({
                "id": id,
                "kind": { "type": "video", "src": "media/clip.mp4" },
                "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
            });
            if let (Some(kind), Some(extra)) = (object["kind"].as_object_mut(), extra.as_object()) {
                kind.extend(extra.clone());
            }
            object
        };
        let mut late = video("late", json!({ "autoplay": true }));
        late["timing"] = json!({ "start_ms": 2000 });
        let course = |objects: serde_json::Value, triggers: serde_json::Value| -> Course {
            serde_json::from_value(json!({
                "schema_version": 1, "id": "watch", "title": "Watch",
                "player": { "next_requires": { "kind": "videos_watched" } },
                "scenes": [{ "id": "sc", "title": "Main", "slides": [
                    { "id": "s1", "title": "One", "duration_ms": 5000,
                      "objects": objects, "triggers": triggers },
                    { "id": "s2", "title": "Two", "duration_ms": 0 }
                ] }]
            }))
            .expect("course")
        };
        let watched = course(
            json!([
                video("auto", json!({ "autoplay": true })),
                video("bar", json!({ "controls": "always" })),
                video("click", json!({})),
                late
            ]),
            json!([]),
        );
        let report = prove_course(&watched, AutopilotOptions::default()).expect("prove");
        assert!(report.stuck_slides.is_empty(), "{:?}", report.stuck_slides);

        // One on a layer that keeps clicks from the slide under it.
        let mut on_layer = course(
            json!([]),
            json!([{ "when": { "event": "timeline_starts" },
                     "action": { "action": "show_layer", "layer": "l" } }]),
        );
        on_layer.scenes[0].slides[0].layers = serde_json::from_value(json!([{
            "id": "l", "name": "Clip", "prevent_base_clicks": true,
            "objects": [video("inside", json!({}))]
        }]))
        .expect("layer");
        let report = prove_course(&on_layer, AutopilotOptions::default()).expect("prove");
        assert!(report.stuck_slides.is_empty(), "{:?}", report.stuck_slides);

        // A video nothing can start is a real dead end.
        let dead = course(
            json!([video("v", json!({}))]),
            json!([{ "when": { "event": "click", "object": "v" },
                     "action": { "action": "pause_media", "object": "v" } }]),
        );
        let report = prove_course(&dead, AutopilotOptions::default()).expect("prove");
        assert!(
            report.stuck_slides.iter().any(|s| s.slide_id == "s1"),
            "{:?}",
            report.stuck_slides
        );
    }

    #[test]
    fn forward_jump_to_a_scene_resolves_its_start_slide() {
        // A scene jump lands on the scene's start slide, so a jump to sc1
        // from its first slide (before the start slide s2) is forward.
        let course: Course = serde_json::from_value(json!({
            "schema_version": 1,
            "id": "fwd-scene",
            "title": "Forward Scene",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1", "title": "Main", "start_slide": "s2",
                "slides": [
                    { "id": "s1", "title": "One", "duration_ms": 5000 },
                    { "id": "s2", "title": "Two", "duration_ms": 5000 }
                ]
            }]
        }))
        .expect("course");
        let player = Player::new(&course).expect("player");
        let slide = course.slide("s1").expect("s1");
        assert!(is_forward_jump(
            &course,
            &player,
            slide,
            &SlideTarget::Scene("sc1".into())
        ));
    }
}
