//! Event processing. See `docs/spec/triggers.md` for the rules implemented here.

mod accents;
mod custom_buttons;
mod duck;
mod follow_ups;
mod intersections_drag;
mod language;
mod layers_states;
mod menu;
mod navigation;
mod player_buttons;
mod question_time;
mod questions;
mod quiz;
mod restart;
mod results_report;
mod slide_actions;
mod slide_rules;
mod tracking;
mod video_watch;
mod visited_objects;

pub(crate) use layers_states::seed_slide_states;
pub use menu::{MenuRow, MenuTarget};

pub use follow_ups::watches_media_time;
pub use questions::parse_numeric_entry;
#[cfg(test)]
pub(crate) use questions::sequence_order;
pub(crate) use questions::{freeform_units, seed_for, shuffled_ids};
use quiz::acts_on_slide;
pub use results_report::{ReportedQuestion, ResultsReport};
pub(crate) use slide_actions::PendingSeek;

use std::collections::{BTreeMap, VecDeque};

use coursecraft_course::{
    Action, BACKGROUND_AUDIO_ID, ClipMap, CmpOp, CompletionStatus, Condition, Cue, Event, Layer,
    Link, MAX_CONDITION_DEPTH, ObjectKind, Slide, SlideTarget, TimelineTarget, TrackingMode,
    Trigger, Value, ValueSource, VarOp, clamp_panel_offset, is_valid_link_url,
};

use crate::{
    Clock, CueProgress, CutSeekState, Effect, Input, MAX_ACTIONS_PER_INPUT, MAX_EVENTS_PER_INPUT,
    MediaOp, MediaPlaybackState, Player, SeekTarget, resting_pose,
};

/// An event waiting to be matched against triggers, tagged with the slide
/// visit (epoch) it belongs to.
pub(crate) struct Fired {
    epoch: u64,
    event: Event,
    /// Hide this layer after the event's triggers finish, for
    /// `hide_when_timeline_ends`.
    hide_after: Option<String>,
    /// When this is a pausing cue's event, the video it paused. The layers open
    /// after its triggers are recorded so they keep control of playback.
    cue_pause: Option<String>,
    /// Run 0 ms autoplay for this timeline after `TimelineStarts` and its
    /// chained events finish.
    autoplay_at_start: bool,
}

struct ClickOutsideSnapshot {
    pre_live: Vec<String>,
    active_dialog: Option<String>,
    base_prevented: bool,
}

pub(crate) type Queue = VecDeque<Fired>;

/// One timeline being advanced by a tick: the base slide or a visible layer.
#[derive(Clone, Copy)]
struct Timeline<'a> {
    duration: u32,
    layer: Option<&'a str>,
    objects: &'a [coursecraft_course::Object],
}

enum AdvanceOutcome {
    Completed(Clock),
    Aborted,
}

/// A whole number in `[lo, hi]`, always the same for one `seed`: the first SplitMix64
/// output of the mixed seed, reduced by modulo.
pub(crate) fn random_whole(seed: u64, lo: i64, hi: i64) -> f64 {
    let mut rng = questions::SplitMix64(seed.wrapping_mul(0x2545_F491_4F6C_DD1D));
    let span = hi.abs_diff(lo).saturating_add(1);
    let offset = if span == u64::MAX {
        rng.next_u64()
    } else {
        rng.next_u64() % span
    };
    #[allow(clippy::cast_precision_loss)]
    let n = (lo as f64) + (offset as f64);
    #[allow(clippy::cast_precision_loss)]
    n.clamp(lo as f64, hi as f64)
}

/// The `open_url` action. The checker refuses other addresses too, but this one can replace
/// the player's own page.
pub(super) fn open_address(
    url: &str,
    window: Option<coursecraft_course::UrlWindow>,
    out: &mut Vec<Effect>,
) {
    if is_valid_link_url(url) {
        out.push(Effect::OpenUrl {
            url: url.to_owned(),
            window,
        });
    } else {
        warn(out, format!("address {url:?} is not a safe external URL"));
    }
}

pub(super) fn warn(out: &mut Vec<Effect>, message: impl Into<String>) {
    out.push(Effect::Warning {
        message: message.into(),
    });
}

pub(crate) struct TraceSink<'a> {
    input: &'a Input,
    trace: &'a mut crate::Trace,
}

impl TraceSink<'_> {
    fn push_blocked(&mut self, slide_id: &str, target: Option<String>, reason: crate::BlockReason) {
        self.trace.push_capped(crate::TraceEntry {
            slide_id: slide_id.to_owned(),
            input: self.input.clone(),
            outcome: crate::TraceOutcome::InputBlocked { target, reason },
        });
    }

    fn push_event(&mut self, slide_id: &str, event: Event, triggers: Vec<crate::TriggerTrace>) {
        self.trace.push_capped(crate::TraceEntry {
            slide_id: slide_id.to_owned(),
            input: self.input.clone(),
            outcome: crate::TraceOutcome::EventProcessed { event, triggers },
        });
    }

    fn push_steps(&mut self, slide_id: &str, label: &str, steps: Vec<crate::TriggerTrace>) {
        self.trace.push_capped(crate::TraceEntry {
            slide_id: slide_id.to_owned(),
            input: self.input.clone(),
            outcome: crate::TraceOutcome::PlayerButtonSteps {
                label: label.to_owned(),
                steps,
            },
        });
    }
}

const VIDEO_FRONTIER_SLOP_MS: f64 = 250.0;
const VIDEO_SESSION_SLACK_MS: f64 = 1500.0;
const VIDEO_END_TOLERANCE_MS: f64 = 500.0;
const VIDEO_QUANTIZE_CAP_MS: f64 = 300.0;
const VIDEO_WALL_MARGIN_FACTOR: f64 = 1.1;
const VIDEO_EARLY_CLICK_MS: u32 = 1000;

#[derive(Debug, Clone, Copy)]
enum VideoPassStart {
    /// Started automatically (autoplay or author trigger) at this timeline position.
    Auto { start_ms: u32 },
    /// Started by a direct learner click on the video or its play button.
    Manual,
}

fn new_video_watch_progress(speed: f64) -> crate::VideoWatchProgress {
    crate::VideoWatchProgress {
        at_frontier: true,
        slack_left_ms: VIDEO_SESSION_SLACK_MS,
        max_speed_since_report: speed,
        ..crate::VideoWatchProgress::default()
    }
}

fn video_end_tolerance_ms(len: f64) -> f64 {
    VIDEO_END_TOLERANCE_MS.min(len * 0.2)
}

fn is_clip_watched_at_furthest(furthest_clip_ms: f64, len: f64) -> bool {
    len == 0.0 || (furthest_clip_ms > 0.0 && furthest_clip_ms + video_end_tolerance_ms(len) >= len)
}

/// A comparison in the words of the trigger list.
fn cmp_op_words(op: CmpOp) -> &'static str {
    match op {
        CmpOp::Eq => "equals",
        CmpOp::Ne => "does not equal",
        CmpOp::Lt => "<",
        CmpOp::Le => "<=",
        CmpOp::Gt => ">",
        CmpOp::Ge => ">=",
        CmpOp::Contains => "contains",
        CmpOp::EqIgnoreCase => "equals (ignore case)",
        CmpOp::ContainsIgnoreCase => "contains (ignore case)",
        CmpOp::StartsWith => "starts with",
        CmpOp::StartsWithIgnoreCase => "starts with (ignore case)",
        CmpOp::EndsWith => "ends with",
        CmpOp::EndsWithIgnoreCase => "ends with (ignore case)",
        CmpOp::IsEmpty => "is empty",
    }
}

/// Result of the shared check a click and the keyboard focus list both use.
enum ClickCheck<'a> {
    Reaches {
        obj: &'a coursecraft_course::Object,
        layer: Option<&'a str>,
    },
    ReachesGroup {
        group: &'a coursecraft_course::Group,
    },
    Missing,
    NotLive,
    Disabled,
    Prevented,
}

enum ClickOutcome {
    Reached,
    BlockedOnScreen,
    Ignored,
}

impl ClickOutcome {
    const fn reached_if(stayed: bool) -> Self {
        if stayed { Self::Reached } else { Self::Ignored }
    }
}

fn object_in_timing_window(obj: &coursecraft_course::Object, t: u32, duration_ms: u32) -> bool {
    let end_ms = obj.timing.end_ms.unwrap_or(duration_ms);
    let exited = obj.exit.is_some() && t >= end_ms;
    obj.timing.start_ms <= t && obj.timing.end_ms.is_none_or(|end| t < end) && !exited
}

pub(crate) fn group_finished_exit(
    slide: &Slide,
    group: &coursecraft_course::Group,
    layer: Option<&str>,
    t: u32,
    duration_ms: u32,
) -> bool {
    if group.exit.is_none() {
        return false;
    }
    let Some(timing) = slide.group_timing(&group.id, layer) else {
        return false;
    };
    let end_ms = timing.end_ms.unwrap_or(duration_ms);
    t >= end_ms || t >= duration_ms
}

/// Clock time when `obj`'s visible window ends on a timeline of length `duration_ms`,
/// or `None` when the object stays visible past the timeline end (`end_ms: None` and no exit).
fn object_visible_end_ms(obj: &coursecraft_course::Object, duration_ms: u32) -> Option<u32> {
    obj.timing
        .end_ms
        .or_else(|| obj.exit.is_some().then_some(duration_ms))
}

fn push_run_links(runs: &[coursecraft_course::TextRun], out: &mut Vec<Link>) {
    // The link that the previous non-empty run carried. Plain text between two
    // runs with the same address makes them two links.
    let mut previous: Option<&Link> = None;
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        let Some(link) = &run.link else {
            previous = None;
            continue;
        };
        if previous != Some(link) {
            out.push(link.clone());
        }
        previous = Some(link);
    }
}

fn effective_state_runs<'a>(
    base_runs: &'a [coursecraft_course::TextRun],
    state: Option<&'a coursecraft_course::StateDef>,
) -> &'a [coursecraft_course::TextRun] {
    let Some(st) = state else {
        return base_runs;
    };
    if let Some(runs) = &st.runs {
        if runs.is_empty() {
            &[]
        } else {
            runs.as_slice()
        }
    } else if st.text.is_some() {
        &[]
    } else {
        base_runs
    }
}

/// Links carried by an object's text, in run order. Adjacent runs with the same
/// link are one target, so a link split by formatting is still one tab stop.
fn object_links(object: &coursecraft_course::Object, active_state: Option<&str>) -> Vec<Link> {
    let state = active_state
        .filter(|&name| name != "normal")
        .and_then(|name| object.states.iter().find(|s| s.name == name));
    let mut out: Vec<Link> = Vec::new();
    match &object.kind {
        ObjectKind::Text { runs, .. } => {
            push_run_links(effective_state_runs(runs, state), &mut out);
        }
        ObjectKind::Shape { shape, text, .. } if coursecraft_course::shape_allows_text(*shape) => {
            let base_runs = text.as_ref().map_or(&[][..], |t| t.runs.as_slice());
            push_run_links(effective_state_runs(base_runs, state), &mut out);
        }
        ObjectKind::Path { path } => {
            if let Some(text) = &path.text {
                push_run_links(effective_state_runs(&text.runs, state), &mut out);
            }
        }
        ObjectKind::Table { columns, rows, .. } => {
            if columns.is_empty() || rows.is_empty() {
                return Vec::new();
            }
            let owners = coursecraft_course::table_cell_owners(rows, columns.len());
            for (row_index, row) in rows.iter().enumerate() {
                for (column, cell) in row.cells.iter().enumerate() {
                    let owner = owners
                        .get(row_index)
                        .and_then(|line| line.get(column))
                        .copied()
                        .flatten();
                    if owner != Some((row_index, column)) {
                        continue;
                    }
                    push_run_links(&cell.runs, &mut out);
                }
            }
        }
        _ => {}
    }
    out
}

impl<'c> Player<'c> {
    /// Recompute per-slide trigger metadata when the active slide changes.
    pub(crate) fn refresh_slide_cache(&mut self) {
        let Some(slide) = self.slide() else {
            self.slide_cache = crate::SlideCache::default();
            return;
        };
        let mut watched_intersections: Vec<(&'c str, &'c str)> = Vec::new();
        let mut pointer_trigger_objects = std::collections::HashSet::new();
        let mut has_double_click_triggers = false;
        let mut has_click_outside_triggers = false;
        for t in slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        {
            if t.disabled {
                continue;
            }
            match &t.when {
                Event::ObjectsIntersect { a, b } | Event::ObjectsStopIntersecting { a, b } => {
                    if a != b {
                        let pair = if a < b {
                            (a.as_str(), b.as_str())
                        } else {
                            (b.as_str(), a.as_str())
                        };
                        watched_intersections.push(pair);
                    }
                }
                Event::Click { object }
                | Event::RightClick { object }
                | Event::HoverStart { object, .. }
                | Event::HoverEnd { object } => {
                    pointer_trigger_objects.insert(object.as_str());
                }
                Event::DoubleClick { object } => {
                    pointer_trigger_objects.insert(object.as_str());
                    has_double_click_triggers = true;
                }
                Event::ClickOutside { .. } => {
                    has_click_outside_triggers = true;
                }
                _ => {}
            }
        }
        watched_intersections.sort_unstable();
        watched_intersections.dedup();
        let mut builtins: Vec<(coursecraft_course::Builtin, Option<Value>)> = Vec::new();
        for t in slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
            .filter(|t| !t.disabled)
        {
            if let Event::VariableChanges { variable } = &t.when
                && let Some(b) = coursecraft_course::Builtin::from_name(variable)
                && !builtins.iter().any(|(seen, _)| *seen == b)
            {
                builtins.push((b, None));
            }
        }
        let scene = self.play_scene_of(self.st.slide);
        self.slide_cache = crate::SlideCache {
            watched_intersections,
            pointer_trigger_objects,
            has_double_click_triggers,
            has_click_outside_triggers,
            builtins,
            scene,
        };
    }
}

/// Does a trigger's `when` match a fired event?
fn matches(pattern: &Event, fired: &Event) -> bool {
    match (pattern, fired) {
        (Event::HoverStart { object: a, .. }, Event::HoverStart { object: b, .. }) => a == b,
        (
            Event::StateChanges {
                object: a,
                to: None,
            },
            Event::StateChanges { object: b, .. },
        ) => a == b,
        (Event::ChoiceSelected { choice: None }, Event::ChoiceSelected { .. }) => true,
        (
            Event::PlayerButtonPressed { button: a, .. },
            Event::PlayerButtonPressed { button: b, .. },
        ) => a == b,
        (
            Event::KeyPressed {
                key: pat_key,
                object: pat_obj,
            },
            Event::KeyPressed {
                key: fired_key,
                object: fired_obj,
            },
        ) => {
            if !pat_key.eq_ignore_ascii_case(fired_key) {
                return false;
            }
            match pat_obj {
                Some(po) => fired_obj.as_ref() == Some(po),
                None => true,
            }
        }
        (
            Event::DroppedOn {
                object: pat_obj,
                target: pat_tgt,
            },
            Event::DroppedOn {
                object: fired_obj,
                target: fired_tgt,
            },
        ) => pat_obj == fired_obj && pat_tgt == fired_tgt,
        (
            Event::ObjectsIntersect { a: p_a, b: p_b },
            Event::ObjectsIntersect { a: f_a, b: f_b },
        ) => (p_a == f_a && p_b == f_b) || (p_a == f_b && p_b == f_a),
        (
            Event::ObjectsStopIntersecting { a: p_a, b: p_b },
            Event::ObjectsStopIntersecting { a: f_a, b: f_b },
        ) => (p_a == f_a && p_b == f_b) || (p_a == f_b && p_b == f_a),
        (
            Event::TimelineReaches {
                ms: pm,
                layer: pl,
                cue: pc,
            },
            Event::TimelineReaches {
                ms: fm,
                layer: fl,
                cue: fc,
            },
        ) => {
            if pl != fl {
                return false;
            }
            match (pc, fc) {
                (Some(pc), Some(fc)) => pc == fc,
                (None, None) => pm == fm,
                _ => false,
            }
        }
        _ => pattern == fired,
    }
}

/// The trim window of an audio or video object, if it has one.
fn media_trim(obj: &coursecraft_course::Object) -> Option<coursecraft_course::Trim> {
    match &obj.kind {
        ObjectKind::Audio { trim, .. } | ObjectKind::Video { trim, .. } => *trim,
        _ => None,
    }
}

/// File time at `clip_ms` of clip time, or the clip's effective end when
/// `clip_ms` is past a finite kept clip. Only for positions the slide
/// clock has reached, so the fallback is the end the learner hears.
fn file_at_clip_ms(map: &ClipMap, clip_ms: u64) -> u64 {
    map.clip_to_file_ms(clip_ms)
        .or_else(|| map.effective_end_ms())
        .unwrap_or_else(|| map.effective_start_ms())
}

/// The time map of an audio or video object over a file of `file_ms`
/// milliseconds (`None` when the length is unknown). Any other object
/// gets a plain whole-file map, which converts clip time to itself.
fn clip_map_of(obj: &coursecraft_course::Object, file_ms: Option<u64>) -> ClipMap {
    obj.clip_map(file_ms)
        .unwrap_or_else(|| ClipMap::new(None, &[], file_ms))
}

/// Where a fresh play of `obj` must seek in file time, if anywhere: the
/// first kept position. A plain trimmed clip always seeks (its trim
/// start), matching the pre-cut behaviour; a plain untrimmed clip and a
/// cut clip whose first kept position is file time 0 need no seek.
fn fresh_start_file_ms(obj: &coursecraft_course::Object) -> Option<u64> {
    let map = clip_map_of(obj, None);
    if map.is_plain() {
        media_trim(obj).map(|trim| trim.start_ms)
    } else {
        // A trimmed cut clip seeks like a plain trimmed one even when its
        // trim start (and so its first kept position) is file time 0; an
        // untrimmed cut clip needs no seek at 0.
        let file_ms = map.effective_start_ms();
        (file_ms > 0 || media_trim(obj).is_some()).then_some(file_ms)
    }
}

/// Whether an object is a looping sound or video.
fn clip_loops(obj: &coursecraft_course::Object) -> bool {
    matches!(
        obj.kind,
        ObjectKind::Audio {
            loop_playback: true,
            ..
        } | ObjectKind::Video {
            loop_playback: true,
            ..
        }
    )
}

/// A clip that starts later than this into itself, in ms, started part-way: a long tick or a
/// resumed clock, not the frame that crossed its start.
const LATE_START_MS: u64 = 250;

impl<'c> Player<'c> {
    fn current_slide_id(&self) -> &str {
        self.slide().map_or("", |s| s.id.as_str())
    }

    fn trace_block(
        &self,
        trace: &mut Option<&mut TraceSink<'_>>,
        target: Option<String>,
        reason: crate::BlockReason,
    ) {
        if let Some(sink) = trace.as_deref_mut() {
            sink.push_blocked(self.current_slide_id(), target, reason);
        }
    }

    pub(crate) fn handle_into(
        &mut self,
        input: &Input,
        out: &mut Vec<Effect>,
        trace: Option<&mut crate::Trace>,
    ) {
        if self.st.exited {
            warn(out, "the course has exited; input ignored");
            if let Some(trace) = trace {
                let mut sink = TraceSink { input, trace };
                sink.push_blocked(
                    self.current_slide_id(),
                    None,
                    crate::BlockReason::CourseExited,
                );
            }
            return;
        }
        if !self.st.started && *input != Input::Start {
            warn(out, "send `start` first");
            if let Some(trace) = trace {
                let mut sink = TraceSink { input, trace };
                sink.push_blocked(
                    self.current_slide_id(),
                    None,
                    crate::BlockReason::NotStarted,
                );
            }
            return;
        }
        if self.st.started && *input == Input::Start {
            warn(out, "already started");
            if let Some(trace) = trace {
                let mut sink = TraceSink { input, trace };
                sink.push_blocked(
                    self.current_slide_id(),
                    None,
                    crate::BlockReason::AlreadyStarted,
                );
            }
            return;
        }
        let out_start = out.len();
        self.refill_action_budget();
        self.rule_closed_question = false;
        self.reporting_quiz_submitted = false;
        let mut sink = trace.map(|trace| TraceSink { input, trace });
        let used = self.object_used_by(input);
        self.follow_running_media();
        self.handle_into_inner(input, out, sink.as_mut());
        self.note_object_used(used, out_start, out);
        self.run_follow_ups(out_start, out, sink.as_mut());
        let moved_from = out.len();
        if self.auto_advance(out, sink.as_mut()) {
            self.run_follow_ups(moved_from, out, sink.as_mut());
        }
        self.submit_ended_quizzes(out);
        self.evaluate_tracking(out_start, out);
        // Both hosts may rebuild focus after several inputs. Associate the
        // opener with the dispatch that actually showed this dialog.
        let mut slide_switched = false;
        for effect in &out[out_start..] {
            match effect {
                Effect::LayerShown { layer } if self.active_dialog_layer_id() == Some(layer) => {
                    self.st.dialog_click = match input {
                        Input::Click { object }
                        | Input::DoubleClick { object }
                        | Input::RightClick { object }
                        | Input::MarkerToggled { object }
                            if !slide_switched
                                && self.current_slide().is_some_and(|s| {
                                    s.object(object).is_some()
                                        || s.interactive_group(object).is_some()
                                }) =>
                        {
                            Some((layer.clone(), object.clone()))
                        }
                        _ => None,
                    };
                }
                Effect::SlideEntered { .. }
                | Effect::LightboxOpened { .. }
                | Effect::LightboxClosed { .. } => {
                    self.st.dialog_click = None;
                    slide_switched = true;
                }
                _ => {}
            }
        }
        if self
            .st
            .dialog_click
            .as_ref()
            .is_some_and(|(layer, _)| self.active_dialog_layer_id() != Some(layer.as_str()))
        {
            self.st.dialog_click = None;
        }
    }

    /// Advance to the next slide for linear export, bypassing `show_nav`,
    /// `show_bar`, and `next_requires` restrictions.
    ///
    /// Returns an empty list if a lightbox is open, the course has not started
    /// or has exited, or the player is already on the last slide.
    pub fn advance_next_unrestricted(&mut self) -> Vec<Effect> {
        if !self.st.started
            || self.st.exited
            || self.st.lightbox.is_some()
            || self.dialog_layer_open()
            || self.st.slide.saturating_add(1) >= self.slides.len()
        {
            return Vec::new();
        }
        let mut q = Queue::new();
        let mut out = Vec::new();
        self.refill_action_budget();
        self.rule_closed_question = false;
        self.reporting_quiz_submitted = false;
        self.follow_running_media();
        self.jump(&SlideTarget::Next, &mut q, &mut out);
        self.process(&mut q, &mut out, None);
        self.run_follow_ups(0, &mut out, None);
        self.evaluate_tracking(0, &mut out);
        out
    }

    /// Start a new input with a full action and event budget.
    fn refill_action_budget(&mut self) {
        self.actions_left = MAX_ACTIONS_PER_INPUT;
        self.actions_warned = false;
        self.events_left = MAX_EVENTS_PER_INPUT;
        self.events_warned = false;
        self.click_reached = false;
        self.pending_seeks.clear();
    }

    fn handle_into_inner(
        &mut self,
        input: &Input,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) {
        self.input_by_learner = !matches!(
            input,
            Input::Start
                | Input::Tick { .. }
                | Input::TimeAway { .. }
                | Input::MediaTime { .. }
                | Input::MediaEnded { .. }
                | Input::MediaFailed { .. }
        );
        let suppressed_dc = self.suppress_next_double_click.take();
        let mut q = Queue::new();
        if self.held_by_restart_question(input) {
            return;
        }
        if self.quiz_question_covered() && acts_on_slide(input) {
            warn(out, "the quiz is paused");
            self.trace_block(&mut trace, None, crate::BlockReason::QuizPaused);
            return;
        }
        match input {
            Input::Start => {
                self.suppress_next_double_click = None;
                self.st.started = true;
                self.enter_slide_inner(self.st.slide, false, &mut q, out);
                self.start_background(out);
            }
            Input::Tick { ms } => {
                self.advance_video_watch_wall(*ms);
                let scaled = self.scale_tick(*ms);
                self.tick(scaled, &mut q, out, trace.as_deref_mut());
                let jump = self.tick_quiz_clocks(*ms, &mut q, out);
                self.tick_question_clocks(*ms, &mut q, out);
                if let Some(slide) = jump
                    && self.current_slide().is_none_or(|s| s.id != slide)
                {
                    self.jump(&SlideTarget::Id(slide), &mut q, out);
                }
                self.move_background_level(*ms);
            }
            Input::TimeAway { ms } => {
                let jump = self.tick_quiz_clocks(*ms, &mut q, out);
                self.tick_question_clocks(*ms, &mut q, out);
                if let Some(slide) = jump
                    && self.current_slide().is_none_or(|s| s.id != slide)
                {
                    self.jump(&SlideTarget::Id(slide), &mut q, out);
                }
            }
            Input::OpenResource { resource } => {
                self.open_resource_input(resource, out);
                return;
            }
            Input::OpenMenuLink { entry } => {
                self.open_menu_link(entry, out);
                return;
            }
            Input::CustomButton { button } => {
                self.press_custom_button(button, &mut q, out, trace.as_deref_mut());
            }
            Input::SetSpeed { rate } => {
                self.set_speed_input(*rate);
                return;
            }
            Input::Click { object } => {
                if self.zoomed_object().is_some() || self.video_window_object().is_some() {
                    return; // modal overlay: the slide takes no clicks
                }
                self.click(object, out, trace);
                return;
            }
            Input::DoubleClick { object } => {
                if self.zoomed_object().is_some()
                    || self.video_window_object().is_some()
                    || suppressed_dc.as_deref() == Some(object.as_str())
                {
                    return;
                }
                self.pointer_event(object, |object| Event::DoubleClick { object }, out, trace);
                return;
            }
            Input::RightClick { object } => {
                if self.zoomed_object().is_some() || self.video_window_object().is_some() {
                    return;
                }
                self.pointer_event(object, |object| Event::RightClick { object }, out, trace);
                return;
            }
            Input::InputReleased { object } => self.input_released(object, &mut q),
            Input::SlideBackgroundClick => {
                self.fire_click_outside(None, None, out, trace);
                return;
            }
            Input::LinkClicked { .. } | Input::HoverStart { .. }
                if self.zoomed_object().is_some() || self.video_window_object().is_some() =>
            {
                return;
            }
            Input::HoverEnd { object }
                if self.zoomed_object().is_some() || self.video_window_object().is_some() =>
            {
                self.resolve_hover_restores(object, out, trace);
                return;
            }
            Input::LinkClicked { object, link } => {
                self.link_clicked(object, link, out, trace);
                return;
            }
            Input::HoverStart { object } | Input::HoverEnd { object } => {
                let is_start = matches!(input, Input::HoverStart { .. });
                if !self.handle_hover_input(object, is_start, &mut q, out, trace.as_deref_mut()) {
                    return;
                }
            }
            Input::MediaEnded { object, .. } if object == BACKGROUND_AUDIO_ID => {
                self.background_media_ended(&mut q, out, trace.as_deref_mut());
            }
            Input::MediaEnded {
                object,
                duration_ms,
                ..
            } => {
                if self.st.media_playback.get(object) != Some(&MediaPlaybackState::Playing) {
                    // An end that raced a hold (the learner's pause, a
                    // timeline hold, the video window, a lightbox, or the
                    // author's own pause) is kept and applies when the hold
                    // releases, instead of the resume replaying an ended
                    // element. Any other non-playing end is stale and dropped.
                    if matches!(
                        self.st.media_playback.get(object),
                        Some(
                            MediaPlaybackState::Paused
                                | MediaPlaybackState::PausedByTimeline
                                | MediaPlaybackState::PausedByPlayer
                                | MediaPlaybackState::PausedByVideoWindow
                        )
                    ) {
                        self.st.held_media_ends.insert(object.clone());
                        return;
                    }
                    // When a lightbox paused the base slide underneath, a
                    // base-slide clip's racing end arrives while `object` is
                    // stashed in `lb.base_media_playback` rather than the
                    // lightbox's own `media_playback`. Only match when the
                    // lightbox slide itself does not own an object with that
                    // id (colliding ids are stopped on open, so a non-playing
                    // end for a lightbox object is stale).
                    let on_current_slide = self.slide().and_then(|s| s.object(object)).is_some();
                    if !on_current_slide
                        && let Some(lb) = self.st.lightbox.as_mut()
                        && matches!(
                            lb.base_media_playback.get(object),
                            Some(
                                MediaPlaybackState::Playing
                                    | MediaPlaybackState::Paused
                                    | MediaPlaybackState::PausedByTimeline
                                    | MediaPlaybackState::PausedByPlayer
                                    | MediaPlaybackState::PausedByVideoWindow
                            )
                        )
                    {
                        lb.base_held_media_ends.insert(object.clone());
                        return;
                    }
                    warn(out, format!("media {object:?} is not playing"));
                    return;
                }
                if let Some((obj, _)) = self.slide().and_then(|s| s.object(object))
                    && clip_loops(obj)
                {
                    // A time after the last report was still played in this round.
                    self.fire_final_cues_on_media_ended(object, &mut q, out);
                    self.record_video_watch_ended(object, *duration_ms);
                    let restart_ms = clip_map_of(obj, None).effective_start_ms();
                    self.st.media_cut_seek.remove(object);
                    self.start_next_video_round(object);
                    // The next round reaches the watched times again.
                    self.seek_cue_position(object, restart_ms as f64);
                    out.push(Effect::Media {
                        object: object.clone(),
                        op: MediaOp::Play,
                    });
                    if restart_ms > 0 {
                        out.push(Effect::MediaSeek {
                            object: object.clone(),
                            ms: restart_ms,
                        });
                    }
                    if q.is_empty() {
                        return;
                    }
                } else {
                    self.fire_final_cues_on_media_ended(object, &mut q, out);
                    self.record_video_watch_ended(object, *duration_ms);
                    self.finish_media(object, &mut q);
                }
            }
            Input::MediaTime {
                object,
                at_ms,
                duration_ms,
                since_ms,
            } => {
                if !self.media_time(object, *at_ms, *duration_ms, *since_ms, &mut q, out) {
                    return;
                }
            }
            Input::MediaFailed { object } => {
                self.note_media_failure(object, out);
                return;
            }
            Input::VideoPlayPause { object } => {
                self.video_play_pause(object, out);
                return;
            }
            Input::VideoSeek {
                object,
                ms,
                duration_ms,
            } => {
                self.video_seek(object, *ms, *duration_ms, &mut q, out);
            }
            Input::VideoToggleMute { object } => {
                self.video_toggle_mute(object, out);
                return;
            }
            Input::Key { key } | Input::KeyPressed { key } => {
                if self.video_window_object().is_some() {
                    // Escape closes the video window first (the lightbox, if any, stays);
                    // every other key is swallowed while the video window is open.
                    if key.eq_ignore_ascii_case("escape") || key.eq_ignore_ascii_case("esc") {
                        self.drop_video_window(true, out);
                    }
                    return;
                }
                if self.zoomed_object().is_some() {
                    // Escape closes the picture first (the lightbox, if any, stays); every
                    // other key is swallowed while the picture is enlarged.
                    if key.eq_ignore_ascii_case("escape") || key.eq_ignore_ascii_case("esc") {
                        self.drop_zoom(out);
                    }
                    return;
                }
                if (key.eq_ignore_ascii_case("escape") || key.eq_ignore_ascii_case("esc"))
                    && let Some(dialog_id) = self.active_dialog_layer_id().map(str::to_owned)
                {
                    self.hide_layer(&dialog_id, out);
                    return;
                }
                if self.st.lightbox.is_some()
                    && (key.eq_ignore_ascii_case("escape") || key.eq_ignore_ascii_case("esc"))
                {
                    self.close_lightbox(true, out);
                    return;
                }
                if self.key_is_for_control(key) {
                    if trace.is_some() {
                        let object = self.st.focused_object.clone().unwrap_or_default();
                        self.trace_block(
                            &mut trace,
                            (!object.is_empty()).then_some(object.clone()),
                            crate::BlockReason::KeyTakenByControl {
                                key: key.clone(),
                                object,
                            },
                        );
                    }
                } else {
                    self.push_key(&mut q, key);
                }
            }
            Input::FocusChanged { object } => {
                let focused = object.clone().filter(|id| {
                    self.current_slide().is_some_and(|slide| {
                        slide.object(id).is_some() || slide.interactive_group(id).is_some()
                    })
                });
                if !self.focus_moved(focused, &mut q) {
                    return;
                }
            }
            Input::SelectChoice { choice } => {
                let start_epoch = self.st.epoch;
                let snap = self.snapshot_click_outside();
                self.select_choice(choice, &mut q, out);
                self.process(&mut q, out, trace.as_deref_mut());
                if self.st.epoch == start_epoch && !self.st.exited {
                    self.fire_click_outside(None, snap.as_ref(), out, trace);
                }
                return;
            }
            Input::Submit => {
                self.submit_button(&mut q, out, trace);
                return;
            }
            Input::Menu => {
                self.menu_button(&mut q, out, trace);
                return;
            }
            Input::Next | Input::Previous | Input::SwipeNext | Input::SwipePrevious => {
                if !self.nav_input(input, &mut q, out, trace.as_deref_mut()) {
                    return;
                }
            }
            Input::GoTo { slide } => {
                self.go_to_from_menu(slide, &mut q, out, &mut trace);
            }
            Input::TextEntered { text } => {
                self.text_entered(text, out);
                return;
            }
            Input::SequenceMoved { choice, to } => {
                let start_epoch = self.st.epoch;
                let snap = self.snapshot_click_outside();
                self.sequence_moved(choice, *to, out);
                if self.st.epoch == start_epoch && !self.st.exited {
                    self.fire_click_outside(None, snap.as_ref(), out, trace);
                }
                return;
            }
            Input::MatchSelected { left, right } => {
                let start_epoch = self.st.epoch;
                let snap = self.snapshot_click_outside();
                self.match_selected(left, right.as_deref(), out);
                if self.st.epoch == start_epoch && !self.st.exited {
                    self.fire_click_outside(None, snap.as_ref(), out, trace);
                }
                return;
            }
            Input::WordBankPlaced { blank, word } => {
                let start_epoch = self.st.epoch;
                let snap = self.snapshot_click_outside();
                self.word_bank_placed(*blank, *word, out);
                if self.st.epoch == start_epoch && !self.st.exited {
                    self.fire_click_outside(None, snap.as_ref(), out, trace);
                }
                return;
            }
            Input::HotspotClicked { x, y } => {
                let start_epoch = self.st.epoch;
                let snap = self.snapshot_click_outside();
                self.hotspot_clicked(*x, *y, out);
                if self.st.epoch == start_epoch && !self.st.exited {
                    self.fire_click_outside(None, snap.as_ref(), out, trace);
                }
                return;
            }
            Input::HotspotMarkerRemoved { index } => {
                self.hotspot_marker_removed(*index, out);
                return;
            }
            Input::SetVariable { variable, value } => {
                self.set_variable(
                    variable,
                    VarOp::Assign,
                    Some(&ValueSource::Constant(value.clone())),
                    &mut q,
                    out,
                );
            }
            Input::SetInputValue { object, value } => {
                let start_epoch = self.st.epoch;
                let snap = self.snapshot_click_outside();
                let on_screen = self.set_input_value(object, value, &mut q, out);
                self.process(&mut q, out, trace.as_deref_mut());
                if on_screen && self.st.epoch == start_epoch && !self.st.exited {
                    self.fire_click_outside(Some(object), snap.as_ref(), out, trace);
                }
                return;
            }
            Input::MarkerToggled { object } => {
                let start_epoch = self.st.epoch;
                let snap = self.snapshot_click_outside();
                if self.marker_toggled(object, out, trace.as_deref_mut())
                    && self.st.epoch == start_epoch
                    && !self.st.exited
                {
                    self.fire_click_outside(Some(object), snap.as_ref(), out, trace);
                }
                return;
            }
            Input::MarkersClosed => {
                self.markers_closed(out, trace);
                return;
            }
            Input::CloseLightbox => {
                self.close_lightbox(true, out);
                return;
            }
            Input::CloseZoom => {
                self.drop_zoom(out);
                return;
            }
            Input::CloseVideoWindow => {
                self.drop_video_window(true, out);
                return;
            }
            Input::AnswerRestart { restart } => self.answer_restart(*restart, &mut q, out),
            Input::PanelScrolled { object, offset } => {
                self.scroll_panel(object, *offset, out);
                return;
            }
            Input::Jump { slide } => {
                self.jump(&SlideTarget::Id(slide.clone()), &mut q, out);
            }
            Input::DragDropped { item, target, x, y } => {
                self.drag_dropped(item, target.as_deref(), *x, *y, &mut q, out);
            }
            Input::DragOver { item, target } => {
                self.drag_over(item, target.as_deref(), &mut q, out);
            }
            Input::ObjectDropped { object, x, y } => {
                self.object_dropped(object, *x, *y, &mut q, out);
            }
            Input::PlayerPause => {
                self.player_pause_input(true, out);
                return;
            }
            Input::PlayerResume => {
                self.player_pause_input(false, out);
                return;
            }
            Input::PlayerSeek { ms } => self.seek(*ms, &mut q, out, trace.as_deref_mut()),
            Input::ExitReview => self.exit_review_input(&mut q, out),
        }
        self.process(&mut q, out, trace);
    }

    /// The slide menu (`go_to`): refused while the menu is off on this slide
    /// or the slide is locked there. A menu row names a specific slide and
    /// lands on that slide; the scene start slide applies only to entering
    /// a scene from outside (a scene jump, Next across the boundary, course
    /// start), never to a menu pick.
    fn go_to_from_menu(
        &mut self,
        slide: &str,
        q: &mut Queue,
        out: &mut Vec<Effect>,
        trace: &mut Option<&mut TraceSink<'_>>,
    ) {
        if self.dialog_layer_open() {
            warn(
                out,
                "the slide menu is disabled while a dialog layer is open",
            );
            return;
        }
        if !self.effective_player().menu_available() {
            if trace.is_some() {
                let target = slide.to_owned();
                self.trace_block(trace, Some(target), crate::BlockReason::MenuDisabled);
            }
            warn(out, "the slide menu is turned off on this slide");
            return;
        }
        if !self.can_go_to(slide) {
            if trace.is_some() {
                let target = slide.to_owned();
                self.trace_block(trace, Some(target), crate::BlockReason::NavDisabled);
            }
            warn(out, "that slide is locked in the slide menu");
            return;
        }
        self.jump(&SlideTarget::Id(slide.to_owned()), q, out);
    }

    fn draw_placeholder_questions_locked(&self, target_id: &str) -> bool {
        let mut has_graded = false;
        let mut all_graded_locked = true;
        let mut has_any = false;
        let mut all_any_locked = true;
        for s in &self.slides {
            if self.drawn.get(&s.id).is_none_or(|draw| draw != target_id) {
                continue;
            }
            let Some(q) = s.question.as_ref() else {
                continue;
            };
            let locked = self.question_locked_on_slide(s);
            has_any = true;
            if !locked {
                all_any_locked = false;
            }
            if !q.practice {
                has_graded = true;
                if !locked {
                    all_graded_locked = false;
                }
            }
        }
        if has_graded {
            all_graded_locked
        } else {
            has_any && all_any_locked
        }
    }

    fn draw_placeholder_all_questions_locked(&self, target_id: &str, slice: &[Effect]) -> bool {
        let drawn_answered = slice.iter().any(|e| {
            matches!(
                e,
                Effect::QuestionAnswered { slide, .. }
                    if self.drawn.get(slide).is_some_and(|draw| draw == target_id)
            )
        });
        drawn_answered && self.draw_placeholder_questions_locked(target_id)
    }

    fn all_graded_questions_locked(&self) -> bool {
        if self.preview_subset_omits_graded_question() {
            return false;
        }
        let mut has_graded = false;
        for s in &self.slides {
            if s.question
                .as_ref()
                .is_some_and(coursecraft_course::Question::counts_toward_score)
            {
                has_graded = true;
                if !self.question_locked_on_slide(s) {
                    return false;
                }
            }
        }
        has_graded
    }

    fn quiz_tracking_all_questions_locked(&self) -> bool {
        let Some(qt) = &self.course.tracking.quiz else {
            return false;
        };
        if let Some(target_id) = qt.slide.as_deref() {
            if let Some(target_slide) = self.slides.iter().find(|s| s.id == target_id) {
                !target_slide.has_submit_results_trigger()
                    && target_slide.question.is_some()
                    && self.question_locked_on_slide(target_slide)
            } else {
                self.course
                    .play_slide(target_id)
                    .is_some_and(|s| s.draw.is_some())
                    && self.draw_placeholder_questions_locked(target_id)
            }
        } else {
            self.all_graded_questions_locked()
        }
    }

    fn evaluate_tracking(&mut self, out_start: usize, out: &mut Vec<Effect>) {
        if !self.st.started || self.st.reviewing_from.is_some() {
            return;
        }

        // Option 2 — Quiz result (on submit, never duplicating SubmitResults).
        // Only the quiz that reports counts: another one may have submitted on this input.
        let already_submitted = self.reporting_quiz_submitted;
        if let Some(qt) = self.course.tracking.quiz.clone()
            && !already_submitted
        {
            let slice = out.get(out_start..).unwrap_or(&[]);
            let quiz = qt
                .slide
                .as_deref()
                .and_then(|id| self.course.quiz_set_of_results_slide(id));
            if let Some(target_id) = qt.slide.as_deref() {
                if let Some(target_slide) = self.slides.iter().find(|s| s.id == target_id) {
                    if target_slide.has_submit_results_trigger() {
                        // Its own SubmitResults trigger owns submission.
                    } else if target_slide.question.is_some() {
                        let answered = slice.iter().any(|e| {
                            matches!(e, Effect::QuestionAnswered { slide, .. } if slide == target_id)
                        });
                        if answered && self.question_locked_on_slide(target_slide) {
                            self.submit_quiz(quiz, out);
                        }
                    } else {
                        let entered = slice.iter().any(|e| {
                            matches!(
                                e,
                                Effect::SlideEntered { slide } | Effect::LightboxOpened { slide }
                                    if slide == target_id
                            )
                        });
                        if entered {
                            self.submit_quiz(quiz, out);
                        }
                    }
                } else if self
                    .course
                    .play_slide(target_id)
                    .is_some_and(|s| s.draw.is_some())
                    && self.draw_placeholder_all_questions_locked(target_id, slice)
                {
                    self.submit_quiz(quiz, out);
                }
            } else {
                let graded_answered = slice.iter().any(|e| {
                    matches!(
                        e,
                        Effect::QuestionAnswered { slide, .. }
                            if self.slides.iter().any(|s| {
                                s.id == *slide
                                    && s.question.as_ref().is_some_and(coursecraft_course::Question::counts_toward_score)
                            })
                    )
                });
                if (graded_answered || self.rule_closed_question)
                    && self.all_graded_questions_locked()
                {
                    self.submit_quiz(None, out);
                }
            }
        }

        let slice = out.get(out_start..).unwrap_or(&[]);
        let mut completed_now = slice.iter().any(|e| {
            matches!(
                e,
                Effect::Completion {
                    status: CompletionStatus::Passed | CompletionStatus::Completed
                }
            )
        });

        match self.course.tracking.mode {
            TrackingMode::Any => {
                // Held quiz carried over from a republish that left `mode: all`.
                completed_now |= self.release_held_quiz(out);
                // Option 1 — Slides viewed.
                if !self.st.slides_tracking_reported
                    && let Some(threshold) = self.slides_viewed_threshold()
                    && self.visited_play_slides() >= threshold
                {
                    self.st.slides_tracking_reported = true;
                    if !completed_now {
                        completed_now = true;
                        out.push(Effect::Completion {
                            status: CompletionStatus::Completed,
                        });
                    }
                }
                // Option 3 — Variable condition.
                if self.course.tracking.variable.is_some()
                    && !self.st.variable_tracking_reported
                    && self.tracking_variable_met()
                {
                    self.st.variable_tracking_reported = true;
                    if !completed_now {
                        out.push(Effect::Completion {
                            status: CompletionStatus::Completed,
                        });
                    }
                }
            }
            TrackingMode::All => {
                if self.non_quiz_all_rules_met() {
                    completed_now |= self.release_held_quiz(out);
                    if self.course.tracking.quiz.is_some()
                        && !completed_now
                        && !self.reporting_quiz_submitted
                        && self.st.held_quiz.is_none()
                        && !self.st.all_tracking_reported
                    {
                        self.report_finished_quiz(out);
                    }
                    if self.course.tracking.quiz.is_none()
                        && self.course.tracking.has_non_quiz_rule()
                        && !self.st.all_tracking_reported
                    {
                        self.st.all_tracking_reported = true;
                        if !completed_now {
                            out.push(Effect::Completion {
                                status: CompletionStatus::Completed,
                            });
                        }
                    }
                }
            }
        }
    }

    fn preview_subset_omits_graded_question(&self) -> bool {
        if self.preview_subset.is_none() {
            return false;
        }
        let mut bank_needed: BTreeMap<&str, usize> = BTreeMap::new();
        for scene in &self.course.scenes {
            for slide in &scene.slides {
                if let Some(draw) = &slide.draw {
                    let Some(bank) = self.course.bank(&draw.bank) else {
                        continue;
                    };
                    if bank
                        .slides
                        .iter()
                        .any(|s| s.question.as_ref().is_some_and(|q| q.max_points() > 0))
                    {
                        let entry = bank_needed.entry(draw.bank.as_str()).or_insert(0);
                        *entry = entry
                            .saturating_add(draw.count as usize)
                            .min(bank.slides.len());
                    }
                } else if slide.question.as_ref().is_some_and(|q| q.max_points() > 0)
                    && !self.slides.iter().any(|s| s.id == slide.id)
                {
                    return true;
                }
            }
        }
        for (bank_id, needed) in bank_needed {
            let Some(bank) = self.course.bank(bank_id) else {
                continue;
            };
            let present = self
                .slides
                .iter()
                .filter(|s| bank.slides.iter().any(|bs| bs.id == s.id))
                .count();
            if present < needed {
                return true;
            }
        }
        false
    }

    /// Open a resource from player chrome; refused while a dialog layer is open.
    fn open_resource_input(&mut self, id: &str, out: &mut Vec<Effect>) {
        if self.dialog_layer_open() {
            warn(out, "resources are disabled while a dialog layer is open");
            return;
        }
        self.open_resource(id, out);
    }

    /// Set playback speed from player chrome; ignored while a dialog layer is open.
    fn set_speed_input(&mut self, rate: f32) {
        if self.dialog_layer_open() {
            return;
        }
        self.set_speed(rate);
    }

    /// Submit from player chrome; refused while a dialog layer is open, unless the press
    /// itself graded the question and its feedback opened that layer. Where the
    /// player bar's Submit button is available it grades the question itself,
    /// before any `submit` trigger, unless such a trigger grades it. Pressed with
    /// no answer it only asks for one: that is not a submit, so no trigger runs.
    /// Returns whether grading was left to a `submit` trigger, so the caller
    /// can grade after the triggers when every one of them was skipped by its
    /// condition.
    fn submit_input(&mut self, q: &mut Queue, out: &mut Vec<Effect>) -> bool {
        let graded = self.press_has_graded();
        if self.dialog_layer_open() && !graded {
            warn(out, "submit is disabled while a dialog layer is open");
            return false;
        }
        let grades = self.can_submit() && !graded;
        let delegated = grades && self.submit_trigger_grades();
        if grades && !delegated {
            let before = out.len();
            self.grade(q, out);
            if out
                .iter()
                .skip(before)
                .any(|effect| matches!(effect, Effect::AnswerRequired))
            {
                return false;
            }
        }
        self.push(q, Event::Submit);
        delegated
    }

    /// Whether an enabled trigger on the slide or a visible layer already grades
    /// the question on `submit`.
    fn submit_trigger_grades(&self) -> bool {
        let Some(slide) = self.slide() else {
            return false;
        };
        slide
            .triggers
            .iter()
            .chain(
                slide
                    .layers
                    .iter()
                    .filter(|layer| self.st.visible_layers.contains(&layer.id))
                    .flat_map(|layer| layer.triggers.iter()),
            )
            .any(|t| !t.disabled && t.when == Event::Submit && t.action == Action::SubmitQuestion)
    }

    /// Pause or resume from player chrome; ignored while a dialog layer is open.
    fn player_pause_input(&mut self, paused: bool, out: &mut Vec<Effect>) {
        if self.dialog_layer_open() {
            return;
        }
        self.set_player_paused(paused, out);
    }

    /// Leave answer review from player chrome; refused while a dialog layer is open.
    fn exit_review_input(&mut self, q: &mut Queue, out: &mut Vec<Effect>) {
        if self.dialog_layer_open() {
            warn(
                out,
                "leaving answer review is disabled while a dialog layer is open",
            );
            return;
        }
        self.exit_review(q, out);
    }

    /// Open a resource: an external link, or a packaged file under `media/`.
    fn open_resource(&mut self, id: &str, out: &mut Vec<Effect>) {
        let Some(resource) = self.course.resources.iter().find(|r| r.id == id) else {
            warn(out, format!("resource {id:?} does not exist"));
            return;
        };
        match &resource.target {
            coursecraft_course::ResourceTarget::Url { url } => {
                if is_valid_link_url(url) {
                    out.push(Effect::OpenUrl {
                        url: url.clone(),
                        window: None,
                    });
                } else {
                    warn(
                        out,
                        format!("resource link {url:?} is not a safe external URL"),
                    );
                }
            }
            coursecraft_course::ResourceTarget::File { src } => {
                if coursecraft_course::is_safe_media_path(src) {
                    out.push(Effect::OpenUrl {
                        url: coursecraft_course::media_url(src),
                        window: None,
                    });
                } else {
                    warn(out, format!("resource file {src:?} is not a safe path"));
                }
            }
        }
    }

    /// The `open_file` action.
    fn open_file(&mut self, id: &str, download: bool, out: &mut Vec<Effect>) {
        let Some((_, src)) = self.course.file_resource(id) else {
            warn(out, format!("file resource {id:?} does not exist"));
            return;
        };
        if !download {
            self.open_resource(id, out);
        } else if coursecraft_course::is_safe_media_path(src) {
            out.push(Effect::DownloadFile {
                url: coursecraft_course::media_url(src),
                name: src.rsplit('/').next().unwrap_or(src).to_owned(),
            });
        } else {
            warn(out, format!("resource file {src:?} is not a safe path"));
        }
    }

    pub(crate) fn push(&self, q: &mut Queue, event: Event) {
        q.push_back(Fired {
            epoch: self.st.epoch,
            event,
            hide_after: None,
            cue_pause: None,
            autoplay_at_start: false,
        });
    }

    /// Queue a pausing cue's event, remembering the video it paused.
    fn push_cue_pause(&self, q: &mut Queue, event: Event, object: &str) {
        q.push_back(Fired {
            epoch: self.st.epoch,
            event,
            hide_after: None,
            cue_pause: Some(object.to_owned()),
            autoplay_at_start: false,
        });
    }

    /// Queue a key press. An object that currently has focus is attached so
    /// object-scoped triggers can match it; global triggers still fire.
    fn push_key(&self, q: &mut Queue, key: &str) {
        let object = self.st.focused_object.as_ref().and_then(|id| {
            self.current_slide()
                .filter(|slide| slide.object(id).is_some() || slide.interactive_group(id).is_some())
                .map(|_| id.clone())
        });
        self.push(
            q,
            Event::KeyPressed {
                key: key.to_owned(),
                object,
            },
        );
    }

    /// Whether the focused control already owns `key`, in which case the
    /// key press must not also fire a trigger.
    fn key_is_for_control(&self, key: &str) -> bool {
        let Some(id) = self.st.focused_object.as_deref() else {
            return false;
        };
        let Some(slide) = self.current_slide() else {
            return false;
        };
        let lower = key.to_ascii_lowercase();
        let arrow = matches!(
            lower.as_str(),
            "arrow_up" | "arrow_down" | "arrow_left" | "arrow_right"
        );
        let activate = matches!(lower.as_str(), "enter" | "space");
        if slide.interactive_group(id).is_some() {
            return activate;
        }
        let Some((object, _)) = slide.object(id) else {
            return false;
        };
        match &object.kind {
            ObjectKind::TextEntry { .. } => true,
            ObjectKind::Slider { .. } | ObjectKind::Dial { .. } => arrow,
            ObjectKind::Checkbox { .. } => activate,
            ObjectKind::RadioGroup { .. } => arrow,
            ObjectKind::Marker { .. } => activate,
            ObjectKind::ScrollPanel { .. } => arrow || lower == "space",
            ObjectKind::Text { .. } if object.scrolls_text() => {
                matches!(lower.as_str(), "arrow_up" | "arrow_down")
            }
            ObjectKind::Button { .. } | ObjectKind::Hotspot { .. } => activate,
            _ => object.drag.is_some() && activate,
        }
    }

    fn push_with_hide(&self, q: &mut Queue, event: Event, hide_after: Option<String>) {
        q.push_back(Fired {
            epoch: self.st.epoch,
            event,
            hide_after,
            cue_pause: None,
            autoplay_at_start: false,
        });
    }

    pub(super) fn push_timeline_starts(&self, q: &mut Queue, layer: Option<String>) {
        q.push_back(Fired {
            epoch: self.st.epoch,
            event: Event::TimelineStarts { layer },
            hide_after: None,
            cue_pause: None,
            autoplay_at_start: true,
        });
    }

    pub(super) fn slide(&self) -> Option<&'c Slide> {
        self.slides.get(self.st.slide).copied()
    }

    pub(super) fn layer(&self, id: &str) -> Option<&'c Layer> {
        self.slide().and_then(|s| s.layer(id))
    }

    // ------------------------------------------------------------ processing

    pub(super) fn warn_event_cap(&mut self, out: &mut Vec<Effect>) {
        if !self.events_warned {
            self.events_warned = true;
            warn(
                out,
                format!(
                    "more than {MAX_EVENTS_PER_INPUT} events from one input; stopping (trigger loop?)"
                ),
            );
        }
    }

    pub(super) fn process(
        &mut self,
        q: &mut Queue,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) {
        let mut pending_autoplay: Vec<(u64, Option<String>)> = Vec::new();
        while let Some(fired) = q.pop_front() {
            if fired.epoch != self.st.epoch {
                continue; // belongs to a slide we already left
            }
            if self.events_left == 0 {
                self.warn_event_cap(out);
                q.clear();
                return;
            }
            self.events_left -= 1;
            if fired.autoplay_at_start
                && let Event::TimelineStarts { layer } = &fired.event
            {
                pending_autoplay.push((fired.epoch, layer.clone()));
            }
            let layers_before = fired
                .cue_pause
                .as_ref()
                .map(|_| self.st.visible_layers.clone());
            self.fire(&fired, q, out, trace.as_deref_mut());
            if self.st.epoch == fired.epoch && !self.st.exited {
                self.queue_builtin_changes(q);
            }
            // Actions move frames or change what is visible (state, layers, drops):
            // pairs are recomputed after every event, not only after ticks and clicks.
            if self.st.epoch == fired.epoch && !self.st.exited {
                self.check_intersections(q);
            }
            if let Some(object) = &fired.cue_pause
                && self.st.epoch == fired.epoch
                && !self.st.exited
            {
                let before = layers_before.unwrap_or_default();
                let layers: Vec<String> = self
                    .st
                    .visible_layers
                    .iter()
                    .filter(|layer| !before.contains(layer))
                    .cloned()
                    .collect();
                self.st.cue_layers.insert(object.clone(), layers);
            }
            if let Some(layer) = fired.hide_after
                && self.st.epoch == fired.epoch
                && !self.st.exited
            {
                self.hide_layer(&layer, out);
                self.check_intersections(q);
            }
        }
        if !self.st.exited {
            for (ep, layer) in pending_autoplay {
                if ep != self.st.epoch {
                    continue;
                }
                self.run_start_autoplay(layer.as_deref(), out);
            }
        }
    }

    fn run_start_autoplay(&mut self, layer: Option<&str>, out: &mut Vec<Effect>) {
        let Some(slide) = self.slides.get(self.st.slide).copied() else {
            return;
        };
        match layer {
            None => {
                if self.st.base.ms == 0 {
                    self.autoplay(&slide.objects, 0, slide.duration_ms, out);
                }
            }
            Some(lid) => {
                if self.st.visible_layers.iter().any(|l| l == lid)
                    && self.st.layer_clocks.get(lid).is_some_and(|c| c.ms == 0)
                    && let Some(layer_def) = slide.layer(lid)
                {
                    self.autoplay(&layer_def.objects, 0, layer_def.duration_ms, out);
                }
            }
        }
    }

    /// Run every matching trigger for one event. The trigger list is the base
    /// layer then visible layers bottom to top, snapshotted before any action runs.
    fn fire(
        &mut self,
        fired: &Fired,
        q: &mut Queue,
        out: &mut Vec<Effect>,
        trace: Option<&mut TraceSink<'_>>,
    ) {
        let Some(slide) = self.slide() else { return };
        let slide_id: &'c str = slide.id.as_str();
        let mut owners: Vec<(Option<&'c str>, &'c [Trigger])> =
            vec![(None, slide.triggers.as_slice())];
        for id in &self.st.visible_layers {
            if let Some(l) = slide.layer(id) {
                owners.push((Some(l.id.as_str()), l.triggers.as_slice()));
            }
        }
        // The layer that was just hidden hears its own `layer_hidden`.
        if let Event::LayerHidden { layer } = &fired.event
            && !self.st.visible_layers.contains(layer)
            && let Some(l) = slide.layer(layer)
        {
            owners.push((Some(l.id.as_str()), l.triggers.as_slice()));
        }
        let mut trigger_traces = trace.is_some().then(Vec::new);
        let mut stopped_by: Option<(Option<String>, usize)> = None;
        for (owner, triggers) in owners {
            for (idx, t) in triggers.iter().enumerate() {
                if self.st.epoch != fired.epoch || self.st.exited {
                    let Some(traces) = trigger_traces.as_mut() else {
                        return; // a jump or exit left the slide: the rest of the list is dropped
                    };
                    if matches(&t.when, &fired.event) {
                        let skip = if t.disabled {
                            crate::SkipReason::Disabled
                        } else {
                            let (stopped_by_layer, stopped_by_trigger_index) =
                                stopped_by.clone().unwrap_or((None, 0));
                            crate::SkipReason::NeverReached {
                                stopped_by_trigger_index,
                                stopped_by_layer,
                            }
                        };
                        traces.push(crate::TriggerTrace {
                            slide_id: slide_id.to_owned(),
                            layer_id: owner.map(str::to_owned),
                            trigger_index: idx,
                            status: crate::TriggerStatus::Skipped(skip),
                        });
                    }
                    continue;
                }
                if !matches(&t.when, &fired.event) {
                    continue;
                }
                if t.disabled {
                    if let Some(traces) = trigger_traces.as_mut() {
                        traces.push(crate::TriggerTrace {
                            slide_id: slide_id.to_owned(),
                            layer_id: owner.map(str::to_owned),
                            trigger_index: idx,
                            status: crate::TriggerStatus::Skipped(crate::SkipReason::Disabled),
                        });
                    }
                    continue;
                }
                if let Some(c) = &t.condition
                    && !self.eval(c, 0)
                {
                    if let Some(traces) = trigger_traces.as_mut() {
                        let detail = self.explain_false_condition(c, 0);
                        traces.push(crate::TriggerTrace {
                            slide_id: slide_id.to_owned(),
                            layer_id: owner.map(str::to_owned),
                            trigger_index: idx,
                            status: crate::TriggerStatus::Skipped(
                                crate::SkipReason::ConditionFalse { detail },
                            ),
                        });
                    }
                    continue;
                }
                if self.actions_left == 0 {
                    if !self.actions_warned {
                        self.actions_warned = true;
                        warn(
                            out,
                            format!(
                                "more than {MAX_ACTIONS_PER_INPUT} actions from one input; stopping (trigger loop?)"
                            ),
                        );
                    }
                    q.clear();
                    return;
                }
                self.actions_left -= 1;
                self.note_player_button(&t.when);
                let before_effects = out.len();
                let hover_restore_ctx = match (&fired.event, &t.when, &t.action) {
                    (
                        Event::HoverStart {
                            object: hover_obj, ..
                        },
                        Event::HoverStart {
                            restore_on_end: true,
                            ..
                        },
                        Action::ChangeState {
                            object: target_raw, ..
                        },
                    ) => {
                        let target_id = self
                            .slide()
                            .and_then(|slide| {
                                slide
                                    .interactive_group(target_raw)
                                    .or_else(|| slide.interactive_group_of_object(target_raw))
                                    .map(|(g, _)| g.id.clone())
                            })
                            .unwrap_or_else(|| target_raw.clone());
                        let state_before_act =
                            self.object_state(&target_id).unwrap_or("normal").to_owned();
                        let earliest_before = self
                            .hover_restores
                            .values()
                            .flatten()
                            .find(|e| e.target == target_id && e.after == state_before_act)
                            .map_or_else(|| state_before_act.clone(), |e| e.before.clone());
                        Some((
                            hover_obj.clone(),
                            target_id,
                            state_before_act,
                            earliest_before,
                        ))
                    }
                    _ => None,
                };
                self.act(&t.action, &fired.event, owner, q, out);
                if let Some((hover_obj, target_id, state_before_act, earliest_before)) =
                    hover_restore_ctx
                    && self.st.epoch == fired.epoch
                    && !self.st.exited
                {
                    let after = self.object_state(&target_id).unwrap_or("normal").to_owned();
                    if state_before_act != after && earliest_before != after {
                        self.hover_restores.entry(hover_obj).or_default().push(
                            crate::HoverRestore {
                                target: target_id,
                                before: earliest_before,
                                after,
                            },
                        );
                    }
                }
                if let Some(traces) = trigger_traces.as_mut() {
                    traces.push(crate::TriggerTrace {
                        slide_id: slide_id.to_owned(),
                        layer_id: owner.map(str::to_owned),
                        trigger_index: idx,
                        status: crate::TriggerStatus::Ran {
                            action: t.action.clone(),
                            effects_emitted: out.len().saturating_sub(before_effects),
                        },
                    });
                    if (self.st.epoch != fired.epoch || self.st.exited) && stopped_by.is_none() {
                        stopped_by = Some((owner.map(str::to_owned), idx));
                    }
                }
            }
        }
        if self.st.epoch == fired.epoch
            && !self.st.exited
            && let Event::HoverEnd { object } = &fired.event
            && let Some(entries) = self.hover_restores.remove(object)
        {
            for entry in entries {
                if self.object_state(&entry.target) == Some(entry.after.as_str()) {
                    self.set_state(&entry.target, &entry.before, q, out);
                }
            }
        }
        if let (Some(sink), Some(traces)) = (trace, trigger_traces)
            && !traces.is_empty()
        {
            sink.push_event(slide_id, fired.event.clone(), traces);
        }
    }

    fn explain_false_condition(&self, c: &Condition, depth: usize) -> String {
        if depth > MAX_CONDITION_DEPTH {
            return "condition nesting limit reached".to_string();
        }
        match c {
            Condition::All(list) => list
                .iter()
                .find(|child| !self.eval(child, depth + 1))
                .map_or_else(
                    || "all conditions must be met".to_string(),
                    |child| self.explain_false_condition(child, depth + 1),
                ),
            Condition::Any(list) => {
                if list.is_empty() {
                    return "no alternative condition matched".to_string();
                }
                let parts: Vec<String> = list
                    .iter()
                    .map(|child| self.explain_false_condition(child, depth + 1))
                    .collect();
                parts.join("; ")
            }
            Condition::Not(inner) => match inner.as_ref() {
                Condition::Compare {
                    variable,
                    op,
                    value,
                } => {
                    let test = self.compare_words(*op, value);
                    let actual = self
                        .condition_value(variable)
                        .map_or_else(|| "unset".to_string(), |v| crate::format_display_value(&v));
                    format!("not ({variable} {test}) ({variable} is {actual})")
                }
                Condition::ObjectState { object, state, is } => {
                    let actual = self.object_state(object).unwrap_or("unknown");
                    if *is {
                        format!("not ({object} state is {state}) ({object} state is {actual})")
                    } else {
                        format!("not ({object} state is not {state}) ({object} state is {actual})")
                    }
                }
                Condition::ObjectVisited { object, .. } => {
                    format!("not ({})", self.visited_words(object))
                }
                _ => "negated condition was true".to_string(),
            },
            Condition::Compare {
                variable,
                op,
                value,
            } => {
                let test = self.compare_words(*op, value);
                let actual = self
                    .condition_value(variable)
                    .map_or_else(|| "unset".to_string(), |v| crate::format_display_value(&v));
                format!("{variable} {test} ({variable} is {actual})")
            }
            Condition::ObjectState { object, state, is } => {
                let actual = self.object_state(object).unwrap_or("unknown");
                if *is {
                    format!("{object} state is {actual} (expected {state})")
                } else {
                    format!("{object} state is {actual} (expected not {state})")
                }
            }
            Condition::ObjectVisited { object, .. } => self.visited_words(object),
        }
    }

    /// The operator and the compared value in words; `is_empty` has no value.
    fn compare_words(&self, op: CmpOp, value: &ValueSource) -> String {
        let words = cmp_op_words(op);
        if op == CmpOp::IsEmpty {
            words.to_owned()
        } else {
            format!("{words} {}", self.format_value_source(value))
        }
    }

    fn format_value_source(&self, value: &ValueSource) -> String {
        match value {
            ValueSource::Constant(v) => crate::format_display_value(v),
            ValueSource::Variable { variable } => self.condition_value(variable).map_or_else(
                || format!("{variable} (unset)"),
                |v| format!("{variable} ({})", crate::format_display_value(&v)),
            ),
            ValueSource::Random { random } => random.describe(),
        }
    }

    pub(super) fn eval(&self, c: &Condition, depth: usize) -> bool {
        if depth > MAX_CONDITION_DEPTH {
            return false;
        }
        match c {
            Condition::All(list) => list.iter().all(|c| self.eval(c, depth + 1)),
            Condition::Any(list) => list.iter().any(|c| self.eval(c, depth + 1)),
            Condition::Not(inner) => !self.eval(inner, depth + 1),
            Condition::Compare {
                variable,
                op,
                value,
            } => {
                let Some(cur) = self.condition_value(variable) else {
                    return false;
                };
                if *op == CmpOp::IsEmpty {
                    return matches!(cur, Value::Text(text) if text.is_empty());
                }
                let rhs = match value {
                    ValueSource::Constant(v) => Some(v.clone()),
                    ValueSource::Variable { variable: rhs_var } => self.condition_value(rhs_var),
                    ValueSource::Random { .. } => None,
                };
                rhs.is_some_and(|r| compare(&cur, *op, &r))
            }
            Condition::ObjectState { object, state, is } => {
                (self.object_state(object) == Some(state.as_str())) == *is
            }
            Condition::ObjectVisited { object, is } => self.object_visited(object) == *is,
        }
    }

    /// Evaluate `c` hypothetically as if `picked` were the sole `selected`
    /// freeform object, for safe-resume fallback when `object_feedback` has no
    /// recorded or live `selected` object left.
    pub(super) fn eval_freeform_pick(&self, c: &Condition, picked: &str, depth: usize) -> bool {
        if depth > MAX_CONDITION_DEPTH {
            return false;
        }
        match c {
            Condition::All(list) => list
                .iter()
                .all(|child| self.eval_freeform_pick(child, picked, depth + 1)),
            Condition::Any(list) => list
                .iter()
                .any(|child| self.eval_freeform_pick(child, picked, depth + 1)),
            Condition::Not(inner) => !self.eval_freeform_pick(inner, picked, depth + 1),
            Condition::ObjectState { object, state, is } if state == "selected" => {
                (object == picked) == *is
            }
            _ => self.eval(c, depth),
        }
    }

    // ------------------------------------------------------------ actions

    fn act(
        &mut self,
        a: &Action,
        event: &Event,
        owner: Option<&'c str>,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        if self.leaving && follow_ups::leaves_slide(a) {
            warn(
                out,
                "a slide_left trigger cannot leave the slide again; action ignored",
            );
            return;
        }
        match a {
            Action::JumpToSlide { target } => self.jump(target, q, out),
            Action::ShowLayer { layer, others } => self.show_layer(layer, *others, q, out),
            Action::HideLayer { layer } => match layer.as_deref().or(owner) {
                Some(l) => self.hide_layer(l, out),
                None => warn(out, "hide_layer on the base layer has nothing to hide"),
            },
            Action::ChangeState { object, state } => self.set_state(object, state, q, out),
            Action::SetVariable {
                variable,
                op,
                value,
            } => self.set_variable(variable, *op, value.as_ref(), q, out),
            Action::PlayMedia { object } => {
                self.play_media_with_origin(object, !self.input_by_learner, out);
            }
            Action::PauseMedia { object } => self.pause_media(object, out),
            Action::ToggleMedia { object } => {
                self.toggle_media_with_origin(object, !self.input_by_learner, out);
            }
            Action::StopMedia { object } => self.stop_media(object, out),
            Action::MoveOnPath { object, path } => self.move_on_path(object, path, out),
            Action::MoveToStart {
                object,
                duration_ms,
                easing,
            } => self.move_to_start(object, *duration_ms, *easing, q, out),
            Action::Emphasize { object, emphasis } => self.emphasize(object, emphasis, out),
            Action::PauseTimeline { timeline } | Action::ResumeTimeline { timeline } => {
                let paused = matches!(a, Action::PauseTimeline { .. });
                match timeline {
                    None => self.pause(owner, paused, out),
                    Some(TimelineTarget::Slide) => self.pause(None, paused, out),
                    Some(TimelineTarget::Layer(layer)) => {
                        if self
                            .slide()
                            .is_some_and(|s| s.layers.iter().any(|l| l.id == *layer))
                        {
                            self.pause(Some(layer), paused, out);
                        } else {
                            warn(out, format!("layer {layer:?} is not on this slide"));
                        }
                    }
                }
            }
            Action::SeekTimeline {
                ms,
                cue,
                end,
                timeline,
            } => {
                let to = slide_actions::SeekPoint::of(*ms, cue.as_deref(), *end);
                self.ask_seek(to, timeline.as_ref(), owner, out);
            }
            Action::StopAllMedia => self.stop_all_media(out),
            Action::SetFocus { object } => self.set_focus(object, out),
            Action::ResetObjectStates => self.reset_object_states(q, out),
            // One press of Submit grades once.
            Action::SubmitQuestion if self.press_has_graded() => {}
            Action::SubmitQuestion => self.grade(q, out),
            Action::SubmitResults => self.results(out),
            Action::RetryQuiz => self.retry_quiz(q, out),
            Action::ReviewQuiz => self.review_quiz(q, out),
            Action::ExitReview => self.exit_review(q, out),
            // What the pause hides must not come out on paper.
            Action::PrintSlide if self.quiz_question_covered() => {
                warn(out, "the quiz is paused; the slide is not printed");
            }
            Action::PrintSlide => {
                let Some(slide) = self.slide() else {
                    return;
                };
                let exclude = match event {
                    Event::Click { object } => vec![object.clone()],
                    _ => Vec::new(),
                };
                out.push(Effect::Print {
                    slide: slide.id.clone(),
                    exclude,
                });
            }
            Action::PrintResults => out.push(Effect::PrintResults {
                quiz: self.results_quiz().map(|quiz| quiz.id.clone()),
            }),
            Action::CompleteCourse { status } => {
                out.push(Effect::Completion { status: *status });
                if self.preview_subset.is_some() {
                    self.preview_boundary_hit = true;
                }
            }
            Action::ExitCourse => {
                if self.preview_subset.is_some() {
                    self.preview_boundary_hit = true;
                    q.clear();
                    return;
                }
                if self.st.background.playing
                    || self.st.background.paused_by_author
                    || self.st.video_window_paused_bg
                    || self.st.background.ended_while_held
                {
                    self.st.background.playing = false;
                    self.st.background.paused_by_author = false;
                    self.st.background.started_pending = false;
                    self.st.background.ended_while_held = false;
                    self.st.video_window_paused_bg = false;
                    out.push(Effect::Media {
                        object: BACKGROUND_AUDIO_ID.to_owned(),
                        op: MediaOp::Stop,
                    });
                }
                self.st.exited = true;
                q.clear();
                out.push(Effect::Exit);
            }
            Action::RestartCourse { confirm } => {
                if self.st.exited {
                    return;
                }
                if *confirm {
                    self.ask_restart(out);
                } else {
                    self.restart_course(q, out);
                }
            }
            Action::OpenUrl { url, window } => open_address(url, *window, out),
            Action::OpenFile { resource, download } => self.open_file(resource, *download, out),
            Action::RunJavaScript { code } => {
                out.push(Effect::RunJavaScript { code: code.clone() })
            }
            Action::LightboxSlide { slide } => self.open_lightbox(slide, q, out),
            Action::CloseLightbox => self.close_lightbox(true, out),
            Action::StartTimer { timer } => self.start_timer(timer, out),
            Action::PauseTimer { timer } => self.pause_timer(timer, out),
            Action::ResetTimer { timer } => self.reset_timer(timer, q, out),
        }
    }

    /// The object a timer action names, warning when it is not a timer.
    fn timer_target(&self, timer: &str, out: &mut Vec<Effect>) -> Option<u32> {
        let slide = self.slide()?;
        let Some((obj, _)) = slide.object(timer) else {
            warn(out, format!("object {timer:?} is not on this slide"));
            return None;
        };
        let ObjectKind::Timer { duration_ms, .. } = obj.kind else {
            warn(out, format!("object {timer:?} is not a timer"));
            return None;
        };
        Some(duration_ms)
    }

    /// Start (or resume) a timer. An ended timer does nothing until reset.
    fn start_timer(&mut self, timer: &str, out: &mut Vec<Effect>) {
        if self.timer_target(timer, out).is_none() {
            return;
        }
        let state = self.st.timers.entry(timer.to_owned()).or_default();
        if state.ended || state.running {
            return;
        }
        state.running = true;
        state.autostart_armed = false;
        out.push(Effect::TimerStarted {
            timer: timer.to_owned(),
        });
    }

    /// Pause a timer, keeping its remaining time.
    fn pause_timer(&mut self, timer: &str, out: &mut Vec<Effect>) {
        if self.timer_target(timer, out).is_none() {
            return;
        }
        let state = self.st.timers.entry(timer.to_owned()).or_default();
        if !state.running {
            return;
        }
        state.running = false;
        out.push(Effect::TimerPaused {
            timer: timer.to_owned(),
        });
    }

    /// Return a timer to its full duration, stopped. Autostart does not
    /// restart it; only `start_timer` does.
    fn reset_timer(&mut self, timer: &str, q: &mut Queue, out: &mut Vec<Effect>) {
        let Some(duration_ms) = self.timer_target(timer, out) else {
            return;
        };
        let before_seconds = self.timer_remaining_seconds(timer).unwrap_or(0);
        self.st.timers.insert(
            timer.to_owned(),
            crate::TimerState {
                remaining_ms: duration_ms,
                running: false,
                ended: false,
                autostart_armed: false,
            },
        );
        out.push(Effect::TimerReset {
            timer: timer.to_owned(),
        });
        if self.timer_remaining_seconds(timer).unwrap_or(0) != before_seconds {
            self.push(
                q,
                Event::VariableChanges {
                    variable: coursecraft_course::timer_remaining_variable(timer),
                },
            );
        }
    }

    fn check_media_target<'a>(
        &'a self,
        object: &str,
        out: &mut Vec<Effect>,
    ) -> Option<&'a coursecraft_course::Object> {
        let slide = self.slide()?;
        let (obj, _) = match slide.object(object) {
            Some(pair) => pair,
            None => {
                warn(out, format!("media object {object:?} does not exist"));
                return None;
            }
        };
        if !matches!(
            obj.kind,
            ObjectKind::Audio { .. } | ObjectKind::Video { .. } | ObjectKind::Lottie { .. }
        ) {
            warn(out, format!("object {object:?} is not a media object"));
            return None;
        }
        Some(obj)
    }

    /// The points the runtime watches while `object` plays: a video's cues and
    /// the times of the slide's `media_reaches` triggers, in time order. `None`
    /// for an object with no cues of its own and no such trigger.
    pub(super) fn media_cues(&self, object: &str) -> Option<Vec<Cue>> {
        let slide = self.slide()?;
        let (obj, _) = slide.object(object)?;
        let own: &[Cue] = match &obj.kind {
            ObjectKind::Video { cues, .. } => cues.as_slice(),
            ObjectKind::Audio { .. } => &[],
            _ => return None,
        };
        let times = follow_ups::watched_media_times(slide, object);
        if own.is_empty() && times.is_empty() && !matches!(obj.kind, ObjectKind::Video { .. }) {
            return None;
        }
        let mut cues = own.to_vec();
        if !times.is_empty() {
            cues.extend(times.into_iter().map(follow_ups::time_cue));
            cues.sort_by(|a, b| a.at_ms.total_cmp(&b.at_ms));
        }
        Some(cues)
    }

    /// Mark `object` stopped and queue `MediaEnds`, the way a natural end does.
    fn finish_media(&mut self, object: &str, q: &mut Queue) {
        self.st.held_media_ends.remove(object);
        self.st.media_cut_seek.remove(object);
        self.st.media_playback.remove(object);
        self.media_running.remove(object);
        self.st.media_pending_seek.remove(object);
        self.st.video_ended_once.insert(object.to_owned());
        self.st.cue_progress.remove(object);
        self.st.cue_held.remove(object);
        self.st.cue_layers.remove(object);
        self.push(
            q,
            Event::MediaEnds {
                object: object.to_owned(),
            },
        );
    }

    /// Fire the cues a natural end would otherwise lose, before the end
    /// event: cues after the last position the runtime knows (the last
    /// host report, or the file position it started the clip at when it
    /// started part-way through) and at most 1000 ms past it, capped at
    /// the clip's effective end when that is known. A host that ends a
    /// clip often reports no position at its very end (a web element
    /// reports none once ended, and a seek past a rendered file's length
    /// ends it at once), so a cue in that last stretch would never cross
    /// a report. When the runtime itself started the clip at or past its
    /// effective end, every cue a late ordinary report would have fired
    /// fires, exactly as that report scans from the seeded progress.
    /// With no known position nothing fires, so an end reported for a
    /// clip that never played (a missing file) stays cue-less. A pausing
    /// cue in this stretch fires by the ordinary scan rules but does not
    /// stop the end the caller is about to apply.
    fn fire_final_cues_on_media_ended(
        &mut self,
        object: &str,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        const FINAL_CUE_WINDOW_MS: f64 = 1000.0;
        let cues = self.media_cues(object).unwrap_or_default();
        let map: ClipMap = {
            let Some(slide) = self.slide() else {
                return;
            };
            let Some((obj, _)) = slide.object(object) else {
                return;
            };
            match &obj.kind {
                ObjectKind::Video { .. } | ObjectKind::Audio { .. } => clip_map_of(obj, None),
                _ => return,
            }
        };
        if cues.is_empty() {
            return;
        }
        let progress = self
            .st
            .cue_progress
            .get(object)
            .cloned()
            .unwrap_or_default();
        let effective_end_ms = map.effective_end_ms().map(|end| end as f64);
        let reported_base = progress
            .reported
            .then_some(progress.last_ms)
            .filter(|ms| ms.is_finite() && *ms >= 0.0);
        let started_base = progress
            .started_at_ms
            .filter(|ms| ms.is_finite() && *ms >= 0.0);
        let scan_at = match reported_base {
            Some(base) => {
                let mut scan_at = base + FINAL_CUE_WINDOW_MS;
                if let Some(end_ms) = effective_end_ms {
                    scan_at = scan_at.min(end_ms);
                }
                if scan_at < base {
                    return;
                }
                scan_at
            }
            None => match started_base {
                Some(start_ms) => match effective_end_ms {
                    Some(end_ms) if start_ms >= end_ms => end_ms,
                    _ => {
                        let mut scan_at = start_ms + FINAL_CUE_WINDOW_MS;
                        if let Some(end_ms) = effective_end_ms {
                            scan_at = scan_at.min(end_ms);
                        }
                        if scan_at < start_ms {
                            return;
                        }
                        // Scan from the start position itself: cues at or
                        // before it are not fired by this end (the clip
                        // never played them). Cues in removed parts stay
                        // unmarked, as everywhere else.
                        let Some(stored) = self.st.cue_progress.get_mut(object) else {
                            return;
                        };
                        stored.last_ms = start_ms;
                        stored.reported = true;
                        for cue in &cues {
                            if cue.at_ms <= start_ms && map.removed_at_f64(cue.at_ms).is_none() {
                                stored.fired.insert(cue.id.clone());
                            }
                        }
                        scan_at
                    }
                },
                None => return,
            },
        };
        // The clip is ending now: a pausing cue in this stretch fires and
        // stops later cues from firing, without seeking/pausing or opening
        // cue_layers on an already-ending video.
        let _ = self
            .scan_cues(object, &cues, scan_at, &map, false, q, out)
            .1;
    }

    /// Process a host-reported media position. Returns whether events were
    /// queued (and so the caller should run the event queue).
    ///
    /// Audio and video positions are in file time, so cue times compare
    /// directly. The clip's [`ClipMap`] decides what is removed, where a
    /// removed part ends, and where the kept clip ends: a removed part at
    /// the end finishes the clip at its effective end, and a report inside
    /// any other removed part seeks to that part's end.
    fn media_time(
        &mut self,
        object: &str,
        at_ms: f64,
        duration_ms: Option<u64>,
        since_ms: Option<u64>,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) -> bool {
        let cues = self.media_cues(object).unwrap_or_default();
        let (is_video, loops, map, watch_map): (bool, bool, ClipMap, ClipMap) = {
            let Some(slide) = self.slide() else {
                return false;
            };
            let Some((obj, _)) = slide.object(object) else {
                warn(out, format!("video object {object:?} is not on this slide"));
                return false;
            };
            match &obj.kind {
                ObjectKind::Video { loop_playback, .. } => (
                    true,
                    *loop_playback,
                    clip_map_of(obj, None),
                    clip_map_of(obj, duration_ms),
                ),
                ObjectKind::Audio { loop_playback, .. } => {
                    let map = clip_map_of(obj, None);
                    (false, *loop_playback, map.clone(), map)
                }
                _ => {
                    warn(out, format!("object {object:?} is not audio or video"));
                    return false;
                }
            }
        };
        if !at_ms.is_finite() || at_ms < 0.0 {
            warn(
                out,
                format!("media time for {object:?} must be finite and at least 0"),
            );
            return false;
        }
        if self.st.media_playback.get(object) != Some(&MediaPlaybackState::Playing) {
            return false;
        }
        // It plays after all, so it lowers the background audio again.
        self.media_plays_after_all(object);
        if is_video {
            self.record_video_watch_time(object, at_ms, &watch_map, since_ms);
        }
        // The effective end ends the clip exactly like a natural end, but
        // cues up to it fire first, even when this one report steps over
        // both. A removed part touching that end moves it back, so a
        // report inside the trailing part has already reached the end.
        let effective_end_ms = map.effective_end_ms();
        let ended = effective_end_ms.is_some_and(|end_ms| at_ms >= end_ms as f64);
        let scan_at = match effective_end_ms {
            Some(end_ms) if ended => end_ms as f64,
            _ => at_ms,
        };
        let (queued, held) = if cues.is_empty() {
            (false, false)
        } else {
            self.scan_cues(object, &cues, scan_at, &map, true, q, out)
        };
        if ended && !held {
            if loops {
                let restart_ms = map.effective_start_ms();
                self.st.media_cut_seek.remove(object);
                self.start_next_video_round(object);
                self.seek_cue_position(object, restart_ms as f64);
                out.push(Effect::MediaSeek {
                    object: object.to_owned(),
                    ms: restart_ms,
                });
                return true;
            }
            out.push(Effect::Media {
                object: object.to_owned(),
                op: MediaOp::Stop,
            });
            self.finish_media(object, q);
            return true;
        }
        // A report inside a removed part seeks to the end of that part,
        // once. Late reports from before the seek landed keep arriving
        // while the host is still inside the part; they send it again
        // only once the reported position has advanced at least 250 ms
        // past the position the last seek was sent for, so a lost seek
        // cannot play removed content for long. A held pausing cue before
        // the part has already stopped playback there, so nothing seeks.
        let mut sent_cut_seek = false;
        if held {
            // Playback is paused at a cue before the removed part.
        } else if let Some(cut) = map.removed_at_f64(at_ms) {
            let resend = match self.st.media_cut_seek.get(object) {
                Some(state)
                    if state.cut_start_ms == cut.start_ms && state.cut_end_ms == cut.end_ms =>
                {
                    at_ms - state.sent_at_ms >= 250.0
                }
                _ => true,
            };
            if resend {
                out.push(Effect::MediaSeek {
                    object: object.to_owned(),
                    ms: cut.end_ms,
                });
                self.st.media_cut_seek.insert(
                    object.to_owned(),
                    CutSeekState {
                        cut_start_ms: cut.start_ms,
                        cut_end_ms: cut.end_ms,
                        sent_at_ms: at_ms,
                    },
                );
                sent_cut_seek = true;
            }
        } else {
            self.st.media_cut_seek.remove(object);
        }
        queued || held || sent_cut_seek
    }

    /// Fire the cues of `object` crossed on the way to `at_ms`. Returns whether
    /// events were queued, and whether a pausing cue stopped the scan.
    /// When `allow_pause` is `false` (during `MediaEnded`), a pausing cue still
    /// fires and halts later cues in the stretch, but does not pause/seek the
    /// ending media or record `cue_layers`.
    #[allow(clippy::too_many_arguments)]
    fn scan_cues(
        &mut self,
        object: &str,
        cues: &[Cue],
        at_ms: f64,
        map: &ClipMap,
        allow_pause: bool,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) -> (bool, bool) {
        let mut progress = self.st.cue_progress.remove(object).unwrap_or_default();
        // This scan came from a host report, so the position it leaves
        // behind is one the runtime knows.
        progress.reported = true;
        let old = if progress.last_ms.is_finite() {
            progress.last_ms
        } else {
            0.0
        };
        if at_ms < old {
            if at_ms + 1.0 >= old {
                // Host position rounding around a just-seeked cue must not
                // re-arm the cue that is being resumed.
                self.st.cue_progress.insert(object.to_owned(), progress);
                return (false, false);
            }
            // A backward seek re-arms the cues at or after the new position.
            // A cue inside a removed part is never in `fired`, so replay
            // after restoring the part still fires it.
            progress.fired.retain(|id| {
                cues.iter().any(|cue| {
                    cue.id == *id && cue.at_ms < at_ms && map.removed_at_f64(cue.at_ms).is_none()
                })
            });
            progress.last_ms = at_ms;
            self.st.cue_progress.insert(object.to_owned(), progress);
            self.st.cue_held.remove(object);
            self.st.cue_layers.remove(object);
            return (false, false);
        }
        if at_ms == old {
            self.st.cue_progress.insert(object.to_owned(), progress);
            return (false, false);
        }

        let mut queued = false;
        for cue in cues {
            if progress.fired.contains(&cue.id) || cue.at_ms < old || cue.at_ms > at_ms {
                continue;
            }
            // A cue inside a removed part never fires and is not marked
            // fired, so it comes back untouched when the part is restored.
            // One report jumping over the part fires the kept cues on
            // both sides, in order, because the scan simply passes it.
            // A cue before the clip's effective start (trimmed away, with
            // or without cuts) never fires either; one exactly at the
            // effective start does.
            if cue.at_ms < map.effective_start_ms() as f64
                || map.removed_at_f64(cue.at_ms).is_some()
            {
                continue;
            }
            progress.fired.insert(cue.id.clone());
            progress.last_ms = cue.at_ms;
            if let Some(ms) = follow_ups::time_of_cue(cue) {
                self.push(
                    q,
                    Event::MediaReaches {
                        object: object.to_owned(),
                        ms,
                    },
                );
                queued = true;
                continue;
            }
            out.push(Effect::CueReached {
                object: object.to_owned(),
                cue: cue.id.clone(),
            });
            let event = Event::CueReached {
                object: object.to_owned(),
                cue: cue.id.clone(),
            };
            if cue.pause {
                if allow_pause {
                    // Stop on the cue and let its triggers run from the held state.
                    self.st
                        .media_playback
                        .insert(object.to_owned(), MediaPlaybackState::PausedAtCue);
                    self.st.cue_held.insert(object.to_owned(), cue.id.clone());
                    out.push(Effect::MediaSeek {
                        object: object.to_owned(),
                        ms: cue.at_ms_u64(),
                    });
                    out.push(Effect::Media {
                        object: object.to_owned(),
                        op: MediaOp::Pause,
                    });
                    self.push_cue_pause(q, event, object);
                } else {
                    self.push(q, event);
                }
                self.st.cue_progress.insert(object.to_owned(), progress);
                return (true, true);
            }
            self.push(q, event);
            queued = true;
        }
        progress.last_ms = at_ms;
        self.st.cue_progress.insert(object.to_owned(), progress);
        (queued, false)
    }

    /// Give every video on `objects` fresh cue progress, re-arming all cues.
    pub(super) fn seed_cues<'a>(
        &mut self,
        objects: impl Iterator<Item = &'a coursecraft_course::Object>,
    ) {
        for object in objects {
            if let ObjectKind::Video { cues, .. } = &object.kind
                && !cues.is_empty()
            {
                self.st
                    .cue_progress
                    .insert(object.id.clone(), CueProgress::default());
            }
        }
    }

    fn clear_cue_state(&mut self, object: &str) {
        self.st.cue_progress.remove(object);
        self.st.cue_held.remove(object);
        self.st.cue_layers.remove(object);
    }

    /// Move a video's cue progress after the timeline clock moved. A forward
    /// seek marks the cues behind it as fired without firing them; a backward
    /// seek re-arms the cues at or after the new position.
    fn seek_cue_position(&mut self, object: &str, at_ms: f64) {
        let Some(cues) = self.media_cues(object) else {
            return;
        };
        // A seek clears the removed-part seek record: the next report
        // inside a removed part is a fresh position, not a late report.
        self.st.media_cut_seek.remove(object);
        let map = self
            .slide()
            .and_then(|slide| slide.object(object))
            .map(|(obj, _)| clip_map_of(obj, None));
        let in_removed = |cue: &Cue| {
            map.as_ref()
                .is_some_and(|map| map.removed_at_f64(cue.at_ms).is_some())
        };
        let mut progress = self.st.cue_progress.remove(object).unwrap_or_default();
        let old = if progress.last_ms.is_finite() {
            progress.last_ms
        } else {
            0.0
        };
        if at_ms < old {
            progress.fired.retain(|id| {
                cues.iter()
                    .any(|cue| cue.id == *id && cue.at_ms < at_ms && !in_removed(cue))
            });
        } else {
            for cue in &cues {
                // A cue inside a removed part is left unmarked, so seeking
                // back and replaying cannot lose it when the part returns.
                if cue.at_ms <= at_ms && !in_removed(cue) {
                    progress.fired.insert(cue.id.clone());
                }
            }
        }
        progress.last_ms = at_ms;
        // The seek target is a position the runtime itself chose, so it
        // counts as known when a natural end follows it.
        progress.reported = true;
        self.st.cue_progress.insert(object.to_owned(), progress);
        self.st.cue_held.remove(object);
        self.st.cue_layers.remove(object);
    }

    /// Start the course's background audio, if it has one.
    fn start_background(&mut self, out: &mut Vec<Effect>) {
        if self.course.background_audio.is_none() {
            return;
        }
        self.st.background.playing = true;
        self.st.background.paused_by_author = false;
        self.st.background.started_pending = true;
        out.push(Effect::Media {
            object: BACKGROUND_AUDIO_ID.to_owned(),
            op: MediaOp::Play,
        });
    }

    /// A natural end reported for the course's background audio.
    fn background_media_ended(
        &mut self,
        q: &mut Queue,
        out: &mut Vec<Effect>,
        trace: Option<&mut TraceSink<'_>>,
    ) {
        if !self.st.background.playing {
            // An end that raced a hold (the author's pause, or the video
            // window) is kept and applies on the next play, like a slide
            // media end held under a pause. Any other end is stale.
            if self.st.background.paused_by_author || self.st.video_window_paused_bg {
                self.st.background.ended_while_held = true;
                return;
            }
            warn(out, format!("media {BACKGROUND_AUDIO_ID:?} is not playing"));
            return;
        }
        // Run the author's `media_ends` triggers before deciding whether to loop.
        self.push(
            q,
            Event::MediaEnds {
                object: BACKGROUND_AUDIO_ID.to_owned(),
            },
        );
        self.process(q, out, trace);
        if !self.st.background.playing {
            return;
        }
        let looping = self
            .course
            .background_audio
            .as_ref()
            .is_some_and(|audio| audio.looping);
        if !looping {
            self.st.background.playing = false;
            self.media_running.remove(BACKGROUND_AUDIO_ID);
        } else if self.st.background.started_pending {
            // The host reported the end before its first tick: the browser
            // refused the initial play, so do not loop a track that never began.
            self.st.background.playing = false;
            warn(out, "background audio could not start");
        } else {
            out.push(Effect::Media {
                object: BACKGROUND_AUDIO_ID.to_owned(),
                op: MediaOp::Play,
            });
        }
    }

    /// Apply an end kept while `object` was held, instead of playing it:
    /// a looping clip starts its next round, anything else finishes and
    /// fires `media_ends` once. Returns whether a kept end was applied.
    fn materialize_held_end(&mut self, object: &str, out: &mut Vec<Effect>) -> bool {
        if !self.st.held_media_ends.remove(object) {
            return false;
        }
        if let Some((obj, _)) = self.slide().and_then(|s| s.object(object))
            && clip_loops(obj)
        {
            let restart_ms = clip_map_of(obj, None).effective_start_ms();
            self.st.media_cut_seek.remove(object);
            self.record_video_watch_ended(object, None);
            self.start_next_video_round(object);
            self.seek_cue_position(object, restart_ms as f64);
            self.st.media_pending_seek.remove(object);
            self.st
                .media_playback
                .insert(object.to_owned(), MediaPlaybackState::Playing);
            out.push(Effect::Media {
                object: object.to_owned(),
                op: MediaOp::Play,
            });
            if restart_ms > 0 {
                out.push(Effect::MediaSeek {
                    object: object.to_owned(),
                    ms: restart_ms,
                });
            }
            return true;
        }
        let mut q = Queue::new();
        self.record_video_watch_ended(object, None);
        self.finish_media(object, &mut q);
        self.process(&mut q, out, None);
        true
    }

    /// Apply a background-audio end kept while a hold kept the track from
    /// playing. Returns whether a kept end was applied.
    fn materialize_held_background_end(&mut self, out: &mut Vec<Effect>) -> bool {
        if !std::mem::take(&mut self.st.background.ended_while_held) {
            return false;
        }
        // The track reached its end, so it did start: run the usual ending
        // (triggers first, then the loop-or-stop decision) as if the end
        // had arrived just now.
        self.st.background.playing = true;
        self.st.background.started_pending = false;
        let mut q = Queue::new();
        self.background_media_ended(&mut q, out, None);
        if self.st.background.playing {
            self.st.background.paused_by_author = false;
        }
        true
    }

    fn play_media(&mut self, object: &str, out: &mut Vec<Effect>) {
        self.play_media_with_origin(object, false, out);
    }

    fn play_media_with_origin(&mut self, object: &str, from_trigger: bool, out: &mut Vec<Effect>) {
        if object == BACKGROUND_AUDIO_ID {
            if self.course.background_audio.is_none() {
                warn(out, "the course has no background audio");
                return;
            }
            self.st.video_window_paused_bg = false;
            // A kept end applies instead of a fresh play (a looping track
            // still starts its next round, as the ending decides).
            if self.materialize_held_background_end(out) {
                return;
            }
            self.st.background.playing = true;
            self.st.background.paused_by_author = false;
            out.push(Effect::Media {
                object: BACKGROUND_AUDIO_ID.to_owned(),
                op: MediaOp::Play,
            });
            return;
        }
        if self.check_media_target(object, out).is_none() {
            return;
        }
        // A kept end applies instead of playing an element that already
        // ended; while the learner's pause still holds, it waits for the
        // resume like any other held end.
        if !self.st.player_paused && self.materialize_held_end(object, out) {
            return;
        }
        // A play is a (re)start: a removed-part seek record from the last
        // play no longer describes this one's position.
        self.st.media_cut_seek.remove(object);
        let fresh = !self.st.media_playback.contains_key(object);
        self.st.video_ended_once.remove(object);
        // A video held at a pausing cue resumes from that cue, and the cue does
        // not fire again.
        let held_cue = self.st.cue_held.remove(object);
        if let Some(cue_id) = &held_cue
            && let Some(cue) = self
                .media_cues(object)
                .and_then(|cues| cues.into_iter().find(|cue| cue.id == *cue_id))
        {
            let mut progress = self.st.cue_progress.remove(object).unwrap_or_default();
            progress.last_ms = cue.at_ms;
            progress.reported = true;
            progress.fired.insert(cue.id.clone());
            self.st.cue_progress.insert(object.to_owned(), progress);
            out.push(Effect::MediaSeek {
                object: object.to_owned(),
                ms: cue.at_ms_u64(),
            });
        }
        self.st.cue_layers.remove(object);
        // A fresh play after a stop or end re-arms the cues from the start.
        if held_cue.is_none()
            && !self.st.media_playback.contains_key(object)
            && self.media_cues(object).is_some()
        {
            self.st.cue_progress.entry(object.to_owned()).or_default();
        }
        // A play always starts from the beginning. Only Lottie keeps a clock
        // here; audio and video positions live in their backend.
        if held_cue.is_none() && self.object_is_lottie(object) {
            self.st.media_clocks.insert(object.to_owned(), 0);
        }
        // Media started while the learner has paused waits for the resume, and
        // keeps its trim start for then.
        if self.st.player_paused {
            self.st
                .media_playback
                .insert(object.to_owned(), MediaPlaybackState::PausedByPlayer);
            if held_cue.is_some() {
                self.st.media_pending_seek.remove(object);
            } else if fresh {
                self.hold_start_position(object, 0);
            }
            return;
        }
        let pending_seek = self.st.media_pending_seek.remove(object);
        self.st
            .media_playback
            .insert(object.to_owned(), MediaPlaybackState::Playing);
        if held_cue.is_none() && fresh {
            let start = if from_trigger {
                VideoPassStart::Auto {
                    start_ms: self.object_clock_ms(object),
                }
            } else {
                VideoPassStart::Manual
            };
            self.init_video_watch_fresh(object, start);
        } else {
            self.reset_video_watch_wall(object);
        }
        out.push(Effect::Media {
            object: object.to_owned(),
            op: MediaOp::Play,
        });
        // Release any held start/seek position, or start a fresh trimmed or
        // cut clip at its first kept position rather than file time 0.
        if held_cue.is_none() {
            if let Some(ms) = pending_seek {
                out.push(Effect::MediaSeek {
                    object: object.to_owned(),
                    ms,
                });
            } else if fresh
                && let Some(ms) = self
                    .slide()
                    .and_then(|slide| slide.object(object))
                    .and_then(|(obj, _)| fresh_start_file_ms(obj))
            {
                out.push(Effect::MediaSeek {
                    object: object.to_owned(),
                    ms,
                });
            }
        }
    }

    fn check_video_control_target(
        &self,
        object: &str,
        out: &mut Vec<Effect>,
    ) -> Option<Option<coursecraft_course::Trim>> {
        if self.zoomed_object().is_some() {
            return None;
        }
        let in_video_window = self.video_window_object();
        if let Some(vw) = in_video_window
            && vw != object
        {
            return None;
        }
        let slide = self.slide()?;
        let Some((obj, layer)) = slide.object(object) else {
            warn(out, format!("media object {object:?} does not exist"));
            return None;
        };
        if !matches!(obj.kind, ObjectKind::Video { .. }) {
            warn(out, format!("object {object:?} is not a video object"));
            return None;
        }
        if in_video_window != Some(object)
            && (!self.object_is_live(object)
                || self.object_state(object) == Some("disabled")
                || self.layer_input_blocked_on(slide, layer.and_then(|id| slide.layer(id))))
        {
            return None;
        }
        Some(media_trim(obj))
    }

    fn video_play_pause(&mut self, object: &str, out: &mut Vec<Effect>) {
        if self.check_video_control_target(object, out).is_none() {
            return;
        }
        if self.st.media_playback.get(object) == Some(&MediaPlaybackState::Playing) {
            self.pause_media(object, out);
        } else {
            self.play_media(object, out);
        }
    }

    fn video_seek(
        &mut self,
        object: &str,
        ms: u64,
        duration_ms: Option<u64>,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        let Some(_trim) = self.check_video_control_target(object, out) else {
            return;
        };
        // `ms` stays in file time. The known file length (when the host
        // sends one) completes the map; without it the trim window is
        // the map's window.
        let Some((obj, _)) = self.slide().and_then(|slide| slide.object(object)) else {
            return;
        };
        let map = clip_map_of(obj, duration_ms);
        let window_start_ms = map.window_start_ms();
        let clamped = match map.window_end_ms() {
            Some(end) => ms.clamp(window_start_ms, end.max(window_start_ms)),
            None => ms.max(window_start_ms),
        };
        // A target inside a removed part snaps forward to the next kept
        // position; with none after it, it snaps to the effective end
        // and ends the clip below.
        let snapped = match map.file_to_clip_snapped_ms(clamped) {
            Some(clip_ms) => map
                .clip_to_file_ms(clip_ms)
                .unwrap_or_else(|| map.effective_end_ms().unwrap_or(clamped)),
            None => clamped,
        };
        // A looping video has no end to stop at: its last moment is its first.
        let snapped = if clip_loops(obj) && map.effective_end_ms().is_some_and(|end| snapped >= end)
        {
            map.effective_start_ms()
        } else {
            snapped
        };
        self.st.media_cut_seek.remove(object);
        let clip_len = map.clip_length_ms().map(|len| len as f64);
        let slide_id = self.slide().map(|s| s.id.clone());
        let already_at_end = clip_len.is_some_and(|len| {
            slide_id
                .as_deref()
                .and_then(|sid| self.st.video_watch_progress.get(sid))
                .and_then(|m| m.get(object))
                .is_some_and(|entry| is_clip_watched_at_furthest(entry.furthest_clip_ms, len))
        });
        let target_clip_ms = map
            .file_to_clip_snapped_ms(snapped)
            .map(|ms| ms as f64)
            .or(clip_len);
        if let Some(target_clip) = target_clip_ms {
            self.record_video_watch_seek(object, target_clip, clip_len);
        }
        self.seek_cue_position(object, snapped as f64);
        if self.st.media_playback.get(object) == Some(&MediaPlaybackState::PausedAtCue) {
            self.st
                .media_playback
                .insert(object.to_owned(), MediaPlaybackState::Paused);
        }
        if self.st.media_pending_seek.contains_key(object) {
            self.st
                .media_pending_seek
                .insert(object.to_owned(), snapped);
        }
        out.push(Effect::MediaSeek {
            object: object.to_owned(),
            ms: snapped,
        });
        let at_effective_end = map.effective_end_ms().is_some_and(|end| snapped >= end);
        if at_effective_end {
            if already_at_end && let Some(slide_id) = self.slide().map(|s| s.id.clone()) {
                self.st
                    .videos_watched
                    .entry(slide_id)
                    .or_default()
                    .insert(object.to_owned());
            }
            if self.st.video_ended_once.insert(object.to_owned()) {
                if self.st.media_playback.get(object) == Some(&MediaPlaybackState::Playing) {
                    out.push(Effect::Media {
                        object: object.to_owned(),
                        op: MediaOp::Stop,
                    });
                }
                self.finish_media(object, q);
            }
        } else {
            // Seeking back inside the clip moves the element off its end,
            // so a kept end no longer applies.
            self.st.held_media_ends.remove(object);
            self.st.video_ended_once.remove(object);
            self.st
                .media_playback
                .entry(object.to_owned())
                .or_insert(MediaPlaybackState::Paused);
        }
    }

    fn video_toggle_mute(&mut self, object: &str, out: &mut Vec<Effect>) {
        if self.check_video_control_target(object, out).is_none() {
            return;
        }
        let muted = if self.st.muted_videos.remove(object) {
            false
        } else {
            self.st.muted_videos.insert(object.to_owned());
            true
        };
        out.push(Effect::MediaMute {
            object: object.to_owned(),
            muted,
        });
    }

    fn object_is_lottie(&self, object: &str) -> bool {
        self.slide()
            .and_then(|slide| slide.object(object))
            .is_some_and(|(obj, _)| matches!(obj.kind, ObjectKind::Lottie { .. }))
    }

    fn set_player_paused(&mut self, paused: bool, out: &mut Vec<Effect>) {
        let changed = self.st.player_paused != paused;
        if paused && !changed {
            return;
        }
        self.st.player_paused = paused;
        let epoch = self.st.epoch;
        let ids: Vec<String> = self.st.media_playback.keys().cloned().collect();
        for id in ids {
            if self.st.exited || self.st.epoch != epoch || (!paused && self.st.player_paused) {
                break;
            }
            let state = self.st.media_playback.get(&id).copied();
            if paused {
                if state == Some(MediaPlaybackState::Playing) {
                    self.st
                        .media_playback
                        .insert(id.clone(), MediaPlaybackState::PausedByPlayer);
                    out.push(Effect::Media {
                        object: id,
                        op: MediaOp::Pause,
                    });
                }
            } else if state == Some(MediaPlaybackState::PausedByPlayer) {
                let on_base = self
                    .slide()
                    .and_then(|slide| slide.object(&id))
                    .is_some_and(|(_, layer)| layer.is_none());
                if on_base && self.base_timeline_is_paused() {
                    // The author's hold wins over the learner's resume.
                    self.st
                        .media_playback
                        .insert(id, MediaPlaybackState::PausedByTimeline);
                } else if self
                    .st
                    .video_window
                    .as_deref()
                    .is_some_and(|open| open != id)
                {
                    self.st
                        .media_playback
                        .insert(id, MediaPlaybackState::PausedByVideoWindow);
                } else if self.materialize_held_end(&id, out) {
                    // The clip ended under the pause: the end applies now
                    // instead of a Play that would restart it from zero.
                } else {
                    self.st
                        .media_playback
                        .insert(id.clone(), MediaPlaybackState::Playing);
                    self.reset_video_watch_wall(&id);
                    out.push(Effect::Media {
                        object: id.clone(),
                        op: MediaOp::Play,
                    });
                    self.release_pending_seek(&id, out);
                }
            } else if state == Some(MediaPlaybackState::PausedAtCue) {
                // A layer the cue opened keeps control until it closes.
                let held_by_layer = self.st.cue_layers.get(&id).is_some_and(|layers| {
                    layers
                        .iter()
                        .any(|layer| self.st.visible_layers.iter().any(|v| v == layer))
                });
                let on_base = self
                    .slide()
                    .and_then(|slide| slide.object(&id))
                    .is_some_and(|(_, layer)| layer.is_none());
                if held_by_layer {
                    continue;
                }
                self.st.cue_held.remove(&id);
                self.st.cue_layers.remove(&id);
                if on_base && self.base_timeline_is_paused() {
                    self.st
                        .media_playback
                        .insert(id, MediaPlaybackState::PausedByTimeline);
                } else if self
                    .st
                    .video_window
                    .as_deref()
                    .is_some_and(|open| open != id)
                {
                    self.st
                        .media_playback
                        .insert(id, MediaPlaybackState::PausedByVideoWindow);
                } else {
                    self.st
                        .media_playback
                        .insert(id.clone(), MediaPlaybackState::Playing);
                    self.reset_video_watch_wall(&id);
                    out.push(Effect::Media {
                        object: id.clone(),
                        op: MediaOp::Play,
                    });
                    self.release_pending_seek(&id, out);
                }
            }
        }
    }

    fn pause_media(&mut self, object: &str, out: &mut Vec<Effect>) {
        if object == BACKGROUND_AUDIO_ID {
            if self.course.background_audio.is_none() {
                warn(out, "the course has no background audio");
                return;
            }
            self.st.video_window_paused_bg = false;
            self.st.background.playing = false;
            self.st.background.paused_by_author = true;
            out.push(Effect::Media {
                object: BACKGROUND_AUDIO_ID.to_owned(),
                op: MediaOp::Pause,
            });
            return;
        }
        if self.check_media_target(object, out).is_none() {
            return;
        }
        self.st.cue_held.remove(object);
        self.st.cue_layers.remove(object);
        self.st
            .media_playback
            .insert(object.to_owned(), MediaPlaybackState::Paused);
        out.push(Effect::Media {
            object: object.to_owned(),
            op: MediaOp::Pause,
        });
    }

    fn toggle_media(&mut self, object: &str, out: &mut Vec<Effect>) {
        self.toggle_media_with_origin(object, false, out);
    }

    fn toggle_media_with_origin(
        &mut self,
        object: &str,
        from_trigger: bool,
        out: &mut Vec<Effect>,
    ) {
        if object == BACKGROUND_AUDIO_ID {
            if self.course.background_audio.is_none() {
                warn(out, "the course has no background audio");
                return;
            }
            if self.st.background.playing {
                self.pause_media(object, out);
            } else {
                self.play_media_with_origin(object, from_trigger, out);
            }
            return;
        }
        if self.check_media_target(object, out).is_none() {
            return;
        }
        if self.st.media_playback.get(object) == Some(&MediaPlaybackState::Playing) {
            self.pause_media(object, out);
        } else {
            self.play_media_with_origin(object, from_trigger, out);
        }
    }

    fn stop_media(&mut self, object: &str, out: &mut Vec<Effect>) {
        if object == BACKGROUND_AUDIO_ID {
            if self.course.background_audio.is_none() {
                warn(out, "the course has no background audio");
                return;
            }
            self.st.video_window_paused_bg = false;
            self.st.background.playing = false;
            self.st.background.paused_by_author = false;
            self.st.background.ended_while_held = false;
            out.push(Effect::Media {
                object: BACKGROUND_AUDIO_ID.to_owned(),
                op: MediaOp::Stop,
            });
            return;
        }
        if self.check_media_target(object, out).is_none() {
            return;
        }
        self.st.held_media_ends.remove(object);
        self.st.media_cut_seek.remove(object);
        self.st.media_playback.remove(object);
        self.st.media_clocks.remove(object);
        self.st.media_pending_seek.remove(object);
        self.st.video_ended_once.remove(object);
        self.clear_cue_state(object);
        if let Some(slide_id) = self.slide().map(|s| s.id.clone())
            && let Some(entry) = self
                .st
                .video_watch_progress
                .get_mut(&slide_id)
                .and_then(|m| m.get_mut(object))
        {
            entry.pass_start_timeline_ms = None;
        }
        out.push(Effect::Media {
            object: object.to_owned(),
            op: MediaOp::Stop,
        });
    }

    pub(super) fn stop_layer_media(&mut self, layer_id: &str, out: &mut Vec<Effect>) {
        let Some(slide) = self.slide() else { return };
        let Some(layer) = slide.layer(layer_id) else {
            return;
        };
        for obj in &layer.objects {
            if self.st.video_window.as_deref() == Some(obj.id.as_str()) {
                continue;
            }
            self.st.held_media_ends.remove(&obj.id);
            self.st.media_cut_seek.remove(&obj.id);
            if self.st.media_playback.remove(&obj.id).is_some() {
                out.push(Effect::Media {
                    object: obj.id.clone(),
                    op: MediaOp::Stop,
                });
            }
            self.st.media_clocks.remove(&obj.id);
            self.st.media_pending_seek.remove(&obj.id);
            self.st.video_ended_once.remove(&obj.id);
            self.clear_cue_state(&obj.id);
        }
    }

    fn move_on_path(&mut self, object_id: &str, path_id: &str, out: &mut Vec<Effect>) {
        let Some(slide) = self.slide() else { return };
        let Some((obj, _)) = slide.object(object_id) else {
            warn(out, format!("object {object_id:?} is not on this slide"));
            return;
        };
        let Some(path) = obj.motion_paths.iter().find(|mp| mp.id == path_id).cloned() else {
            warn(
                out,
                format!("motion path {path_id:?} not found on object {object_id:?}"),
            );
            return;
        };
        self.start_path(obj, path, 0);
    }

    fn move_to_start(
        &mut self,
        object_id: &str,
        duration_ms: u32,
        easing: coursecraft_course::Easing,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        let Some(slide) = self.slide() else { return };
        let Some((obj, _)) = slide.object(object_id) else {
            warn(out, format!("object {object_id:?} is not on this slide"));
            return;
        };
        let obj_id = obj.id.clone();
        // Graded drop items store their drop offset in `object_offsets`; leave them alone
        // unless a motion path on this slide visit moved the object.
        if self.st.drops.contains_key(&obj_id)
            && !self.st.running_paths.contains_key(&obj_id)
            && !self.st.running_returns.contains_key(&obj_id)
            && !self.st.path_homes.contains_key(&obj_id)
            && !self.st.object_rotations.contains_key(&obj_id)
        {
            return;
        }
        let current = self.motion_pose(obj);
        self.st.finished_paths.remove(&obj_id);
        self.st.running_paths.remove(&obj_id);
        self.st.running_returns.remove(&obj_id);
        let dur = duration_ms.min(60_000);
        if dur == 0 || (current.offset == (0.0, 0.0) && current.rotation_deg == 0.0) {
            self.st.object_offsets.remove(&obj_id);
            self.st.object_rotations.remove(&obj_id);
            self.st.path_homes.remove(&obj_id);
            self.check_intersections(q);
        } else {
            self.st.object_rotations.remove(&obj_id);
            self.st.running_returns.insert(
                obj_id,
                crate::RunningReturn {
                    elapsed_ms: 0,
                    duration_ms: dur,
                    easing,
                    from: current.offset,
                    from_rotation: crate::animation::wrap_deg_shortest(current.rotation_deg),
                },
            );
        }
    }

    /// Start `path` on `obj` according to `path.restart`, `elapsed_ms` in. Returns `false`
    /// when `stay` ignores a start because the path already finished.
    fn start_path(
        &mut self,
        obj: &coursecraft_course::Object,
        path: coursecraft_course::MotionPath,
        elapsed_ms: u32,
    ) -> bool {
        if path.restart == coursecraft_course::MotionPathRestart::Stay
            && !path.auto_reverse
            && self
                .st
                .finished_paths
                .get(&obj.id)
                .is_some_and(|s| s.contains(&path.id))
        {
            return false;
        }
        let current = self.motion_pose(obj);
        self.st.running_returns.remove(&obj.id);
        let start_pose = match path.restart {
            coursecraft_course::MotionPathRestart::Continue => current,
            coursecraft_course::MotionPathRestart::Stay
            | coursecraft_course::MotionPathRestart::StartOver => *self
                .st
                .path_homes
                .entry(obj.id.clone())
                .or_default()
                .entry(path.id.clone())
                .or_insert(current),
        };
        // The rested rotation now travels with the path.
        self.st.object_rotations.remove(&obj.id);
        self.st.running_paths.insert(
            obj.id.clone(),
            crate::RunningPath {
                path,
                elapsed_ms,
                from: start_pose.offset,
                from_rotation: start_pose.rotation_deg,
            },
        );
        true
    }

    /// Start the motion paths whose `start_ms` (< timeline duration) the
    /// object's clock reached this tick (`start_ms == 0` when `before == 0 && after > 0`,
    /// or `start_ms > 0` when `before < start_ms && start_ms <= after` on the base
    /// clock or the layer's), in start order, each `after - start_ms` along.
    /// Returns whether any started.
    fn start_timeline_paths(
        &mut self,
        slide: &'c Slide,
        (base_before, base_after): (u32, u32),
        layer_deltas: &BTreeMap<String, (u32, u32)>,
    ) -> bool {
        let mut due: Vec<(
            u32,
            &'c coursecraft_course::Object,
            &'c coursecraft_course::MotionPath,
            u32,
        )> = Vec::new();
        let mut collect =
            |objects: &'c [coursecraft_course::Object], before: u32, after: u32, duration: u32| {
                if before >= after {
                    return;
                }
                for o in objects {
                    for p in &o.motion_paths {
                        if let Some(start) = p.start_ms
                            && start < duration
                            && ((start == 0 && before == 0)
                                || (start > 0 && before < start && start <= after))
                        {
                            due.push((start, o, p, after));
                        }
                    }
                }
            };
        collect(&slide.objects, base_before, base_after, slide.duration_ms);
        for layer in &slide.layers {
            if let Some(&(before, after)) = layer_deltas.get(&layer.id) {
                collect(&layer.objects, before, after, layer.duration_ms);
            }
        }
        due.sort_by_key(|(start, ..)| *start);
        let mut any = false;
        for (start, obj, path, after) in due {
            if self.start_path(obj, path.clone(), after.saturating_sub(start)) {
                any = true;
            }
        }
        any
    }

    /// Start `emphasis` on `object` from rest, replacing one it is already playing.
    fn emphasize(
        &mut self,
        object: &str,
        emphasis: &coursecraft_course::Emphasis,
        out: &mut Vec<Effect>,
    ) {
        let Some(slide) = self.slide() else { return };
        if slide.object(object).is_none() {
            warn(out, format!("object {object:?} is not on this slide"));
            return;
        }
        let mut emphasis = emphasis.clone();
        emphasis.start_ms = 0;
        emphasis.duration_ms = emphasis.duration_ms.clamp(1, 60_000);
        emphasis.repeat = emphasis
            .repeat
            .clamp(1, coursecraft_course::MAX_EMPHASIS_REPEAT);
        self.st.running_emphasis.insert(
            object.to_owned(),
            crate::RunningEmphasis {
                emphasis,
                elapsed_ms: 0,
            },
        );
    }

    pub(super) fn base_timeline_is_paused(&self) -> bool {
        self.st.base.paused || self.base_held_by_layer()
    }

    /// Does a visible layer hold the base clock with `pause_base_timeline`
    /// (or by being a dialog layer)?
    pub(crate) fn base_held_by_layer(&self) -> bool {
        let Some(slide) = self.slide() else {
            return false;
        };
        let visible: Vec<&str> = self.st.visible_layers.iter().map(String::as_str).collect();
        Self::base_held_in(slide, &visible)
    }

    pub(super) fn update_base_media_pause_state(
        &mut self,
        was_paused: bool,
        out: &mut Vec<Effect>,
    ) {
        let is_paused = self.base_timeline_is_paused();
        if !was_paused && is_paused {
            let Some(slide) = self.slide() else { return };
            for obj in &slide.objects {
                if self.st.video_window.as_deref() == Some(obj.id.as_str()) {
                    continue;
                }
                if self.st.media_playback.get(&obj.id) == Some(&MediaPlaybackState::Playing) {
                    self.st
                        .media_playback
                        .insert(obj.id.clone(), MediaPlaybackState::PausedByTimeline);
                    out.push(Effect::Media {
                        object: obj.id.clone(),
                        op: MediaOp::Pause,
                    });
                }
            }
        } else if was_paused && !is_paused {
            let Some(slide) = self.slide() else { return };
            let epoch = self.st.epoch;
            for obj in &slide.objects {
                if self.st.exited || self.st.epoch != epoch || self.base_timeline_is_paused() {
                    break;
                }
                if self.st.media_playback.get(&obj.id)
                    == Some(&MediaPlaybackState::PausedByTimeline)
                {
                    if self.st.player_paused {
                        // The learner still has the pause: hand these over to it.
                        self.st
                            .media_playback
                            .insert(obj.id.clone(), MediaPlaybackState::PausedByPlayer);
                    } else if self
                        .st
                        .video_window
                        .as_deref()
                        .is_some_and(|open| open != obj.id)
                    {
                        self.st
                            .media_playback
                            .insert(obj.id.clone(), MediaPlaybackState::PausedByVideoWindow);
                    } else if self.materialize_held_end(&obj.id, out) {
                        // The clip ended under the hold: apply the end now.
                    } else {
                        self.st
                            .media_playback
                            .insert(obj.id.clone(), MediaPlaybackState::Playing);
                        self.reset_video_watch_wall(&obj.id);
                        out.push(Effect::Media {
                            object: obj.id.clone(),
                            op: MediaOp::Play,
                        });
                        if let Some(ms) = self.st.media_pending_seek.remove(&obj.id) {
                            out.push(Effect::MediaSeek {
                                object: obj.id.clone(),
                                ms,
                            });
                        }
                    }
                }
            }
        }
    }

    /// Reset every timer on `slide` to its full duration, stopped, with
    /// autostart armed so it begins when the owning clock reaches the
    /// object's start time.
    pub(super) fn seed_timers(&mut self, slide: &Slide) {
        for object in slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
        {
            if let ObjectKind::Timer { duration_ms, .. } = object.kind {
                self.st.timers.insert(
                    object.id.clone(),
                    crate::TimerState {
                        remaining_ms: duration_ms,
                        running: false,
                        ended: false,
                        autostart_armed: true,
                    },
                );
            }
        }
    }

    /// A whole number in `[lo, hi]` from the player's random stream: SplitMix64
    /// seeded with `draw_seed` and the pick count, reduced by modulo.
    fn pick_random(&mut self, lo: i64, hi: i64) -> f64 {
        let seed = (u64::from(self.st.draw_seed) << 32) ^ self.st.random_picks;
        self.st.random_picks = self.st.random_picks.wrapping_add(1);
        random_whole(seed, lo, hi)
    }

    fn set_variable(
        &mut self,
        name: &str,
        op: VarOp,
        value: Option<&ValueSource>,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        if coursecraft_course::timer_id_for_remaining_variable(name).is_some() {
            warn(out, format!("variable {name:?} is read-only"));
            return;
        }
        let resolved = match value {
            None => None,
            Some(ValueSource::Constant(v)) => Some(v.clone()),
            Some(ValueSource::Variable { variable: src }) => {
                let Some(v) = self.value(src) else {
                    warn(out, format!("variable {src:?} does not exist"));
                    return;
                };
                Some(v)
            }
            Some(ValueSource::Random { random }) => {
                let number = |name: &str| match self.value(name) {
                    Some(Value::Number(n)) => Some(n),
                    _ => None,
                };
                let Some((lo, hi)) = random.whole_bounds_with(number) else {
                    warn(out, format!("random range for {name:?} is not valid"));
                    return;
                };
                Some(Value::Number(self.pick_random(lo, hi)))
            }
        };
        let Some(cur) = self.st.variables.get(name) else {
            warn(out, format!("variable {name:?} does not exist"));
            return;
        };
        let new = match (op, cur, resolved.as_ref()) {
            (VarOp::Assign, cur, Some(v)) if v.kind() == cur.kind() => v.clone(),
            (VarOp::Toggle, Value::Bool(b), _) => Value::Bool(!b),
            (VarOp::Append, Value::Text(text), Some(v)) => {
                let added = crate::format_display_value(v);
                if text.len().saturating_add(added.len())
                    > coursecraft_course::MAX_APPENDED_TEXT_BYTES
                {
                    warn(
                        out,
                        format!("variable {name:?} would become too long; unchanged"),
                    );
                    return;
                }
                Value::Text(format!("{text}{added}"))
            }
            (VarOp::Modulo, Value::Number(a), Some(Value::Number(b))) if *b != 0.0 => {
                Value::Number(a.rem_euclid(*b))
            }
            (VarOp::Min, Value::Number(a), Some(Value::Number(b))) => Value::Number(a.min(*b)),
            (VarOp::Max, Value::Number(a), Some(Value::Number(b))) => Value::Number(a.max(*b)),
            (VarOp::Round, Value::Number(a), None) => {
                Value::Number(coursecraft_course::round_decimals(*a, 0))
            }
            (VarOp::Round, Value::Number(a), Some(Value::Number(b))) if b.is_finite() => {
                let most = f64::from(coursecraft_course::MAX_ROUND_DECIMALS);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let decimals = b.round().clamp(0.0, most) as u8;
                Value::Number(coursecraft_course::round_decimals(*a, decimals))
            }
            (VarOp::Absolute, Value::Number(a), _) => Value::Number(a.abs()),
            (VarOp::Add, Value::Number(a), Some(Value::Number(b))) => Value::Number(a + b),
            (VarOp::Subtract, Value::Number(a), Some(Value::Number(b))) => Value::Number(a - b),
            (VarOp::Multiply, Value::Number(a), Some(Value::Number(b))) => Value::Number(a * b),
            (VarOp::Divide, Value::Number(a), Some(Value::Number(b))) if *b != 0.0 => {
                Value::Number(a / b)
            }
            _ => {
                warn(out, format!("cannot apply {op:?} to variable {name:?}"));
                return;
            }
        };
        if let Value::Number(n) = new
            && !n.is_finite()
        {
            warn(
                out,
                format!("variable {name:?} would become non-finite; unchanged"),
            );
            return;
        }
        if *cur == new {
            return;
        }
        self.st.variables.insert(name.to_owned(), new.clone());
        out.push(Effect::VariableChanged {
            variable: name.to_owned(),
            value: new,
        });
        self.push(
            q,
            Event::VariableChanges {
                variable: name.to_owned(),
            },
        );
    }

    /// Commit a value from an input object. The host has already produced a
    /// value of the right kind; the runtime re-checks everything because a
    /// command or a script can send anything.
    fn set_input_value(
        &mut self,
        object: &str,
        value: &Value,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) -> bool {
        let Some(slide) = self.slide() else {
            return false;
        };
        let Some((obj, layer)) = slide.object(object) else {
            warn(out, format!("object {object:?} is not on this slide"));
            return false;
        };
        if obj.kind.input_kind().is_none() {
            warn(out, format!("object {object:?} is not an input"));
            return false;
        }
        if !self.object_is_live(object) {
            warn(out, format!("object {object:?} is not on screen"));
            return false;
        }
        // A disabled input ignores every commitment silently, like a disabled click.
        if self.object_state(object) == Some("disabled") {
            return true;
        }
        // An input blocked by a modal or dialog layer ignores it too.
        if self.layer_input_blocked_on(slide, layer.and_then(|id| slide.layer(id))) {
            return true;
        }
        // The text entry a fill-in question is bound to stops taking typed
        // text once that question is locked or under review, like the
        // fill-in row itself.
        let bound_fill_in = slide.question.as_ref().is_some_and(|question| {
            question.kind == coursecraft_course::QuestionKind::FillIn
                && question.input_object.as_deref() == Some(object)
        });
        if bound_fill_in && self.question_locked_on_slide(slide) {
            return true;
        }
        if bound_fill_in {
            self.st.answer_required = false;
        }
        let (variable, commit) = match &obj.kind {
            ObjectKind::TextEntry {
                variable,
                max_chars,
                ..
            } => {
                let Value::Text(text) = value else {
                    warn(out, format!("text entry {object:?} needs a text value"));
                    return true;
                };
                let limit = usize::try_from(*max_chars).unwrap_or(usize::MAX);
                let text = if *max_chars > 0 {
                    text.chars().take(limit).collect()
                } else {
                    text.clone()
                };
                (variable, Value::Text(text))
            }
            ObjectKind::Checkbox { variable, .. } => {
                let Value::Bool(checked) = value else {
                    warn(out, format!("checkbox {object:?} needs a true/false value"));
                    return true;
                };
                (variable, Value::Bool(*checked))
            }
            ObjectKind::RadioGroup { variable, options } => {
                let Value::Text(text) = value else {
                    warn(out, format!("radio group {object:?} needs a text value"));
                    return true;
                };
                if !options.iter().any(|option| &option.value == text) {
                    warn(
                        out,
                        format!("radio group {object:?} has no option {text:?}"),
                    );
                    return true;
                }
                (variable, Value::Text(text.clone()))
            }
            ObjectKind::Slider {
                variable,
                min,
                max,
                step,
                ..
            }
            | ObjectKind::Dial {
                variable,
                min,
                max,
                step,
                ..
            } => {
                let Value::Number(number) = value else {
                    warn(out, format!("slider/dial {object:?} needs a number value"));
                    return true;
                };
                if !min.is_finite() || !max.is_finite() || min >= max {
                    warn(
                        out,
                        format!("slider/dial {object:?} has an invalid range; unchanged"),
                    );
                    return true;
                }
                (
                    variable,
                    Value::Number(coursecraft_course::snap_to_step(*min, *max, *step, *number)),
                )
            }
            _ => return true,
        };
        // A bound fill-in grades the text typed into its object: keep the
        // question's own entry in step with the object's variable.
        if bound_fill_in && let Value::Text(text) = &commit {
            self.st.text_entry.clone_from(text);
        }
        self.set_variable(
            variable,
            VarOp::Assign,
            Some(&ValueSource::Constant(commit)),
            q,
            out,
        );
        true
    }

    /// Toggle one marker's label. Opening any marker closes the other.
    /// Returns `true` when the click landed on a live marker (including one
    /// disabled or blocked by a modal layer, so live `ClickOutside` targets
    /// still fire).
    fn marker_toggled(
        &mut self,
        object: &str,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) -> bool {
        let Some(slide) = self.slide() else {
            warn(out, "no slide is showing");
            return false;
        };
        let Some((obj, owner)) = slide.object(object) else {
            warn(out, format!("object {object:?} is not on this slide"));
            return false;
        };
        if !matches!(obj.kind, ObjectKind::Marker { .. }) {
            warn(out, format!("object {object:?} is not a marker"));
            return false;
        }
        // A marker blocked by a modal or dialog layer ignores the toggle silently,
        // but a click on a live marker still counts for `ClickOutside`.
        if self.layer_input_blocked_on(slide, owner.and_then(|id| slide.layer(id))) {
            return self.object_is_live(object);
        }
        if !self.object_is_live(object) {
            warn(out, format!("marker {object:?} is not on screen"));
            return false;
        }
        if self.object_state(object) == Some("disabled") {
            return true;
        }
        if self.st.marker_open.as_deref() == Some(object) {
            self.close_marker(object, out, trace);
            return true;
        }
        if let Some(open) = self.st.marker_open.clone() {
            let epoch = self.st.epoch;
            self.close_marker(&open, out, trace.as_deref_mut());
            // A `marker_closed` trigger that jumped slides ends the input.
            if self.st.epoch != epoch || self.st.exited {
                return true;
            }
        }
        self.st.marker_open = Some(object.to_owned());
        out.push(Effect::MarkerOpened {
            object: object.to_owned(),
        });
        let mut q = Queue::new();
        self.push(
            &mut q,
            Event::MarkerOpened {
                object: object.to_owned(),
            },
        );
        self.process(&mut q, out, trace);
        true
    }

    /// Close whichever marker label is open, if any.
    fn markers_closed(&mut self, out: &mut Vec<Effect>, trace: Option<&mut TraceSink<'_>>) {
        if let Some(open) = self.st.marker_open.clone() {
            self.close_marker(&open, out, trace);
        }
    }

    fn close_marker(
        &mut self,
        object: &str,
        out: &mut Vec<Effect>,
        trace: Option<&mut TraceSink<'_>>,
    ) {
        if self.st.marker_open.as_deref() != Some(object) {
            return;
        }
        self.st.marker_open = None;
        out.push(Effect::MarkerClosed {
            object: object.to_owned(),
        });
        let mut q = Queue::new();
        self.push(
            &mut q,
            Event::MarkerClosed {
                object: object.to_owned(),
            },
        );
        self.process(&mut q, out, trace);
    }

    /// Apply a scrolling panel's new offset, clamped to its content.
    fn scroll_panel(&mut self, object: &str, offset: f32, out: &mut Vec<Effect>) {
        let Some(slide) = self.slide() else {
            warn(out, "no slide is showing");
            return;
        };
        let Some((obj, layer)) = slide.object(object) else {
            warn(out, format!("object {object:?} is not on this slide"));
            return;
        };
        let content_height = match &obj.kind {
            ObjectKind::ScrollPanel { content_height, .. } => *content_height,
            // How tall the text is depends on the fonts: the renderer keeps to it, and the
            // runtime only to what any text may reach.
            ObjectKind::Text { .. } if obj.scrolls_text() => {
                coursecraft_course::MAX_TEXT_SCROLL_HEIGHT
            }
            _ => {
                warn(out, format!("object {object:?} is not a scrolling panel"));
                return;
            }
        };
        if self.layer_input_blocked_on(slide, layer.and_then(|id| slide.layer(id))) {
            return;
        }
        if !self.object_is_live(object) {
            warn(out, format!("scrolling panel {object:?} is not on screen"));
            return;
        }
        let viewport_h = self.effective_object_frame(obj).h;
        let next = clamp_panel_offset(content_height, viewport_h, offset);
        if next.abs() <= f32::EPSILON {
            self.st.panel_offsets.remove(object);
        } else {
            self.st.panel_offsets.insert(object.to_owned(), next);
        }
    }

    fn pause(&mut self, owner: Option<&str>, paused: bool, out: &mut Vec<Effect>) {
        let was_base_paused = if owner.is_none() {
            Some(self.base_timeline_is_paused())
        } else {
            None
        };
        let clock = match owner {
            None => Some(&mut self.st.base),
            Some(l) => self.st.layer_clocks.get_mut(l),
        };
        let Some(clock) = clock else { return };
        if clock.paused == paused {
            return;
        }
        clock.paused = paused;
        let layer = owner.map(str::to_owned);
        out.push(if paused {
            Effect::TimelinePaused { layer }
        } else {
            Effect::TimelineResumed { layer }
        });
        if let Some(was_paused) = was_base_paused {
            self.update_base_media_pause_state(was_paused, out);
        }
    }

    // ------------------------------------------------------------ input helpers

    /// Is the object (or interactive group) on a visible layer, inside its
    /// timing window, not hidden, and has not completed an exit animation?
    #[must_use]
    pub fn object_is_live(&self, id: &str) -> bool {
        let Some(slide) = self.slide() else {
            return false;
        };
        if let Some((group, layer)) = slide
            .interactive_group(id)
            .or_else(|| slide.interactive_group_of_object(id))
        {
            if layer.is_none()
                && (self.base_objects_hidden()
                    || (slide.object(id).is_some() && self.base_object_hidden(id)))
            {
                return false;
            }
            let (t, duration_ms) = match layer {
                None => (self.st.base.ms, slide.duration_ms),
                Some(l) => match self.st.layer_clocks.get(l) {
                    Some(c) => (c.ms, slide.layer(l).map_or(5000, |l| l.duration_ms)),
                    None => return false, // layer not visible
                },
            };
            if self.object_state(&group.id) == Some("hidden") {
                return false;
            }
            if group_finished_exit(slide, group, layer, t, duration_ms) {
                return false;
            }
            return slide.group_members(&group.id).into_iter().any(|m| {
                (layer.is_some() || !self.base_object_hidden(&m.id))
                    && object_in_timing_window(m, t, duration_ms)
            });
        }
        let Some((obj, layer)) = slide.object(id) else {
            return false;
        };
        if layer.is_none() && self.base_object_hidden(&obj.id) {
            return false;
        }
        let (t, duration_ms) = match layer {
            None => (self.st.base.ms, slide.duration_ms),
            Some(l) => match self.st.layer_clocks.get(l) {
                Some(c) => (c.ms, slide.layer(l).map_or(5000, |l| l.duration_ms)),
                None => return false, // layer not visible
            },
        };
        if let Some((group, group_layer)) = slide.group_of_object(&obj.id)
            && group_finished_exit(slide, group, group_layer, t, duration_ms)
        {
            return false;
        }
        object_in_timing_window(obj, t, duration_ms) && self.object_state(id) != Some("hidden")
    }

    /// Whether any trigger on the current slide listens for `key` (globally or
    /// on an object). Read-only; used by the renderer to avoid sending key
    /// inputs that no trigger can use.
    #[must_use]
    pub fn has_key_trigger(&self, key: &str) -> bool {
        let Some(slide) = self.slide() else {
            return false;
        };
        let listens = |triggers: &[Trigger]| {
            triggers.iter().filter(|t| !t.disabled).any(|trigger| {
                matches!(
                    &trigger.when,
                    Event::KeyPressed { key: fired, .. }
                        if fired.eq_ignore_ascii_case(key)
                )
            })
        };
        listens(&slide.triggers)
            || self.st.visible_layers.iter().any(|id| {
                slide
                    .layer(id)
                    .is_some_and(|layer| listens(&layer.triggers))
            })
    }

    /// Whether a visible layer with `prevent_base_clicks` (or a dialog layer)
    /// blocks the base layer.
    pub(super) fn base_clicks_prevented_on(&self, slide: &Slide) -> bool {
        self.st
            .visible_layers
            .iter()
            .any(|l| slide.layer(l).is_some_and(|l| l.prevents_base_clicks()))
    }

    /// Whether interaction targeting `layer_id` on `slide` is blocked.
    pub(super) fn layer_input_blocked_id_on(&self, slide: &Slide, layer_id: Option<&str>) -> bool {
        if let Some(dialog) = self
            .st
            .visible_layers
            .iter()
            .rev()
            .filter_map(|id| slide.layer(id))
            .find(|layer| layer.is_dialog())
        {
            return layer_id != Some(dialog.id.as_str());
        }
        layer_id.is_none() && self.base_clicks_prevented_on(slide)
    }

    /// Whether interaction targeting `layer` on `slide` is blocked.
    pub(super) fn layer_input_blocked_on(&self, slide: &Slide, layer: Option<&Layer>) -> bool {
        self.layer_input_blocked_id_on(slide, layer.map(|layer| layer.id.as_str()))
    }

    /// Why a click on `id` would or would not reach the object or interactive group.
    fn click_check(&self, id: &str) -> ClickCheck<'c> {
        let Some(slide) = self.slide() else {
            return ClickCheck::Missing;
        };
        if let Some((group, layer)) = slide
            .interactive_group(id)
            .or_else(|| slide.interactive_group_of_object(id))
        {
            if !self.object_is_live(id) {
                return ClickCheck::NotLive;
            }
            if self.object_state(&group.id) == Some("disabled") {
                return ClickCheck::Disabled;
            }
            if self.layer_input_blocked_id_on(slide, layer) {
                return ClickCheck::Prevented;
            }
            return ClickCheck::ReachesGroup { group };
        }
        let Some((obj, layer)) = slide.object(id) else {
            return ClickCheck::Missing;
        };
        if !self.object_is_live(id) {
            return ClickCheck::NotLive;
        }
        if self.object_state(id) == Some("disabled") {
            return ClickCheck::Disabled;
        }
        if self.layer_input_blocked_id_on(slide, layer) {
            return ClickCheck::Prevented;
        }
        ClickCheck::Reaches { obj, layer }
    }

    /// Text links on the current slide, in reading order, with the object that
    /// carries each one. Links on hidden, disabled or off-screen objects are
    /// left out, exactly as their object's click would be.
    #[must_use]
    pub fn link_objects(&self) -> Vec<(String, Vec<Link>)> {
        let Some(slide) = self.slide() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut collect = |obj: &coursecraft_course::Object| {
            if !matches!(
                self.click_check(&obj.id),
                ClickCheck::Reaches { .. } | ClickCheck::ReachesGroup { .. }
            ) {
                return;
            }
            let links = object_links(obj, self.object_state(&obj.id));
            if !links.is_empty() {
                out.push((obj.id.clone(), links));
            }
        };
        for obj in &slide.objects {
            collect(obj);
        }
        for layer_id in &self.st.visible_layers {
            if let Some(layer) = slide.layer(layer_id) {
                for obj in &layer.objects {
                    collect(obj);
                }
            }
        }
        out
    }

    /// The valid links carried by one object, in run order.
    #[must_use]
    pub fn object_links(&self, object: &str) -> Vec<Link> {
        let Some(slide) = self.slide() else {
            return Vec::new();
        };
        let Some((obj, _)) = slide.object(object) else {
            return Vec::new();
        };
        object_links(obj, self.object_state(&obj.id))
    }

    /// Objects on the current slide that a click reaches right now and that
    /// should appear in the keyboard focus order.
    ///
    /// Buttons, interactive groups, inputs, markers, scroll panels and draggable
    /// objects are always candidates; other objects only when a trigger on the
    /// slide listens for their click or hover. Interactive groups appear once at
    /// their first member's position and their individual members are omitted.
    /// The shared [`Player::click_check`] keeps this list in step with [`Player::click`].
    #[must_use]
    pub fn keyboard_objects(&self) -> Vec<String> {
        let Some(slide) = self.slide() else {
            return Vec::new();
        };
        if self.zoomed_object().is_some() || self.video_window_object().is_some() {
            return Vec::new();
        }
        let is_candidate = |obj: &coursecraft_course::Object| {
            obj.kind.input_kind().is_some()
                || (!obj.decorative && matches!(obj.kind, ObjectKind::Image { zoomable: true, .. }))
                || (!obj.decorative && matches!(obj.kind, ObjectKind::Video { .. }))
                || (!obj.decorative && matches!(obj.kind, ObjectKind::Hotspot { .. }))
                || obj.drag.is_some()
                || (!obj.decorative && obj.scrolls_text())
                || matches!(
                    obj.kind,
                    ObjectKind::Button { .. }
                        | ObjectKind::Marker { .. }
                        | ObjectKind::ScrollPanel { .. }
                )
                || self
                    .slide_cache
                    .pointer_trigger_objects
                    .contains(obj.id.as_str())
                // A click selects it or marks it visited, so the keyboard must too.
                || self.click_changes_state(obj)
        };
        // The box a locked fill-in is typed into takes no more text.
        let locked_input = slide
            .question
            .as_ref()
            .filter(|q| {
                q.kind == coursecraft_course::QuestionKind::FillIn
                    && self.question_locked_on_slide(slide)
            })
            .and_then(|q| q.input_object.as_deref());
        let mut out = Vec::new();
        let mut seen_groups: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let mut consider = |obj: &coursecraft_course::Object| {
            if let Some((group, _)) = slide.interactive_group_of_object(&obj.id) {
                if seen_groups.insert(group.id.as_str())
                    && !self.option_is_final(&group.id)
                    && matches!(self.click_check(&group.id), ClickCheck::ReachesGroup { .. })
                    && slide
                        .group_members(&group.id)
                        .into_iter()
                        .any(|m| self.object_in_panel_viewport(&m.id))
                {
                    out.push(group.id.clone());
                }
                return;
            }
            if is_candidate(obj)
                && !self.option_is_final(&obj.id)
                && !self.is_choice_object(&obj.id)
                && locked_input != Some(obj.id.as_str())
                && matches!(self.click_check(&obj.id), ClickCheck::Reaches { .. })
                && self.object_in_panel_viewport(&obj.id)
            {
                out.push(obj.id.clone());
            }
        };
        for obj in &slide.objects {
            consider(obj);
        }
        for layer_id in &self.st.visible_layers {
            let Some(layer) = slide.layer(layer_id) else {
                continue;
            };
            for obj in &layer.objects {
                consider(obj);
            }
        }
        out
    }

    fn diagnose_not_live(&self, id: &str) -> crate::BlockReason {
        let Some(slide) = self.slide() else {
            return crate::BlockReason::ObjectMissing {
                object: id.to_owned(),
            };
        };
        if let Some((group, layer)) = slide
            .interactive_group(id)
            .or_else(|| slide.interactive_group_of_object(id))
        {
            if layer.is_none() {
                let members = slide.group_members(&group.id);
                if self.base_objects_hidden()
                    || (slide.object(id).is_some() && self.base_object_hidden(id))
                    || (!members.is_empty()
                        && members.iter().all(|m| self.base_object_hidden(&m.id)))
                {
                    return crate::BlockReason::BaseHiddenByLayer {
                        object: id.to_owned(),
                    };
                }
            }
            let (t, duration_ms) = match layer {
                None => (self.st.base.ms, slide.duration_ms),
                Some(l) => match self.st.layer_clocks.get(l) {
                    Some(c) => (c.ms, slide.layer(l).map_or(5000, |l| l.duration_ms)),
                    None => {
                        return crate::BlockReason::LayerNotVisible {
                            object: id.to_owned(),
                            layer: l.to_owned(),
                        };
                    }
                },
            };
            if self.object_state(&group.id) == Some("hidden") {
                return crate::BlockReason::ObjectHidden {
                    object: id.to_owned(),
                };
            }
            if group_finished_exit(slide, group, layer, t, duration_ms) {
                let end_ms = slide
                    .group_timing(&group.id, layer)
                    .and_then(|timing| timing.end_ms)
                    .unwrap_or(duration_ms);
                return crate::BlockReason::TimingWindowPassed {
                    object: id.to_owned(),
                    clock_ms: t,
                    end_ms,
                };
            }
            let members: Vec<_> = slide
                .group_members(&group.id)
                .into_iter()
                .filter(|m| layer.is_some() || !self.base_object_hidden(&m.id))
                .collect();
            if let Some(min_start) = members.iter().map(|m| m.timing.start_ms).min()
                && t < min_start
            {
                return crate::BlockReason::TimingWindowNotStarted {
                    object: id.to_owned(),
                    clock_ms: t,
                    start_ms: min_start,
                };
            }
            let end_ms = members
                .iter()
                .filter_map(|m| object_visible_end_ms(m, duration_ms))
                .max()
                .unwrap_or(duration_ms);
            return crate::BlockReason::TimingWindowPassed {
                object: id.to_owned(),
                clock_ms: t,
                end_ms,
            };
        }
        let Some((obj, layer)) = slide.object(id) else {
            return crate::BlockReason::ObjectMissing {
                object: id.to_owned(),
            };
        };
        if layer.is_none() && self.base_object_hidden(&obj.id) {
            return crate::BlockReason::BaseHiddenByLayer {
                object: id.to_owned(),
            };
        }
        let (t, duration_ms) = match layer {
            None => (self.st.base.ms, slide.duration_ms),
            Some(l) => match self.st.layer_clocks.get(l) {
                Some(c) => (c.ms, slide.layer(l).map_or(5000, |l| l.duration_ms)),
                None => {
                    return crate::BlockReason::LayerNotVisible {
                        object: id.to_owned(),
                        layer: l.to_owned(),
                    };
                }
            },
        };
        if self.object_state(id) == Some("hidden") {
            return crate::BlockReason::ObjectHidden {
                object: id.to_owned(),
            };
        }
        if let Some((group, group_layer)) = slide.group_of_object(&obj.id)
            && group_finished_exit(slide, group, group_layer, t, duration_ms)
        {
            let end_ms = slide
                .group_timing(&group.id, group_layer)
                .and_then(|timing| timing.end_ms)
                .unwrap_or(duration_ms);
            return crate::BlockReason::TimingWindowPassed {
                object: id.to_owned(),
                clock_ms: t,
                end_ms,
            };
        }
        if t < obj.timing.start_ms {
            return crate::BlockReason::TimingWindowNotStarted {
                object: id.to_owned(),
                clock_ms: t,
                start_ms: obj.timing.start_ms,
            };
        }
        let end_ms = obj.timing.end_ms.unwrap_or(duration_ms);
        crate::BlockReason::TimingWindowPassed {
            object: id.to_owned(),
            clock_ms: t,
            end_ms,
        }
    }

    fn trace_click_block(
        &self,
        id: &str,
        check: &ClickCheck<'_>,
        trace: &mut Option<&mut TraceSink<'_>>,
    ) {
        if trace.is_none() {
            return;
        }
        let reason = match check {
            ClickCheck::Missing => crate::BlockReason::ObjectMissing {
                object: id.to_owned(),
            },
            ClickCheck::NotLive => self.diagnose_not_live(id),
            ClickCheck::Disabled => crate::BlockReason::ObjectDisabled {
                object: id.to_owned(),
            },
            ClickCheck::Prevented => {
                let blocking_layer = self
                    .active_dialog_layer_id()
                    .map(str::to_owned)
                    .or_else(|| {
                        self.slide().and_then(|slide| {
                            self.st
                                .visible_layers
                                .iter()
                                .rev()
                                .find(|l| slide.layer(l).is_some_and(|l| l.prevents_base_clicks()))
                                .cloned()
                        })
                    })
                    .unwrap_or_default();
                crate::BlockReason::ModalLayerBlocked {
                    object: id.to_owned(),
                    blocking_layer,
                }
            }
            ClickCheck::Reaches { .. } | ClickCheck::ReachesGroup { .. } => return,
        };
        self.trace_block(trace, Some(id.to_owned()), reason);
    }

    fn has_any_click_trigger(&self, target_id: &str) -> bool {
        self.slide().is_some_and(|slide| {
            slide
                .triggers
                .iter()
                .chain(
                    self.st
                        .visible_layers
                        .iter()
                        .filter_map(|lid| slide.layer(lid))
                        .flat_map(|l| l.triggers.iter()),
                )
                .any(|t| matches!(&t.when, Event::Click { object } if object == target_id))
        })
    }

    fn has_enabled_visible_click_trigger(&self, target_id: &str) -> bool {
        self.slide().is_some_and(|slide| {
            slide
                .triggers
                .iter()
                .chain(
                    self.st
                        .visible_layers
                        .iter()
                        .filter_map(|lid| slide.layer(lid))
                        .flat_map(|l| l.triggers.iter()),
                )
                .any(|t| {
                    !t.disabled && matches!(&t.when, Event::Click { object } if object == target_id)
                })
        })
    }

    /// Whether `unit` draws an answer of the current question (`choice.object`), so its
    /// focus stop and selection belong to the question rather than its own click toggle.
    fn is_choice_object(&self, unit: &str) -> bool {
        self.slide()
            .and_then(|slide| slide.question.as_ref())
            .is_some_and(|q| q.choice_of_object(unit).is_some())
    }

    /// The built-in state a click puts `unit` in, from `before`, given which it defines.
    fn clicked_state(
        &self,
        unit: &str,
        before: Option<&str>,
        selectable: bool,
        visitable: bool,
    ) -> Option<&'static str> {
        if self.is_choice_object(unit) {
            return None;
        }
        if selectable {
            if self.freeform_locked(unit) {
                None
            } else if before != Some("selected") {
                Some("selected")
            } else {
                // A button set never toggles its selected member off.
                (!self.in_button_set(unit)).then_some("normal")
            }
        } else {
            (visitable && before != Some("visited")).then_some("visited")
        }
    }

    /// Whether `unit` belongs to a freeform answer that is final, so a click no longer picks
    /// it. What a feedback layer brings along stays as it is.
    fn freeform_locked(&self, unit: &str) -> bool {
        self.slide().is_some_and(|slide| {
            let on_layer = slide
                .interactive_group(unit)
                .map(|(_, layer)| layer)
                .or_else(|| slide.object(unit).map(|(_, layer)| layer))
                .flatten()
                .is_some();
            slide.question.as_ref().is_some_and(|q| {
                q.kind == coursecraft_course::QuestionKind::Freeform
                    && (!on_layer
                        || questions::freeform_answer_objects(slide, q)
                            .iter()
                            .any(|id| id == unit))
            }) && self.question_locked_on_slide(slide)
        })
    }

    /// The options of a freeform question that is final or under review, for reading: the ones
    /// a click does nothing to any more. The keyboard no longer stops on them by itself.
    #[must_use]
    pub fn final_options(&self) -> Vec<String> {
        let Some(slide) = self.slide() else {
            return Vec::new();
        };
        let Some(question) = &slide.question else {
            return Vec::new();
        };
        questions::freeform_options(slide, question)
            .into_iter()
            .filter(|unit| self.option_is_final(unit))
            .filter(|unit| {
                matches!(
                    self.click_check(unit),
                    ClickCheck::Reaches { .. } | ClickCheck::ReachesGroup { .. }
                )
            })
            .collect()
    }

    fn option_is_final(&self, unit: &str) -> bool {
        self.freeform_locked(unit)
            && !self.slide_cache.pointer_trigger_objects.contains(unit)
            && self.slide().is_some_and(|slide| {
                slide.interactive_group(unit).is_some()
                    || slide.object(unit).is_some_and(|(object, _)| {
                        object.drag.is_none()
                            && matches!(
                                object.kind,
                                ObjectKind::Shape { .. }
                                    | ObjectKind::Text { .. }
                                    | ObjectKind::Button { .. }
                                    | ObjectKind::Path { .. }
                                    | ObjectKind::Icon { .. }
                                    | ObjectKind::Image {
                                        zoomable: false,
                                        ..
                                    }
                            )
                    })
            })
    }

    /// Whether a click changes `object`'s own state: it selects it or marks it visited.
    #[must_use]
    pub fn click_changes_state(&self, object: &coursecraft_course::Object) -> bool {
        let has = |name: &str| object.states.iter().any(|state| state.name == name);
        !object.decorative
            && (has("selected") || has("visited"))
            && !(has("selected") && self.freeform_locked(&object.id))
            // An item of a drag and drop question or an answer drawn by an object has its own stop.
            && !self.slide().and_then(|slide| slide.question.as_ref()).is_some_and(|q| {
                (q.kind == coursecraft_course::QuestionKind::DragDrop
                    && q.drag_items.iter().any(|drag| drag.item == object.id))
                    || q.choice_of_object(&object.id).is_some()
            })
    }

    fn click(&mut self, id: &str, out: &mut Vec<Effect>, mut trace: Option<&mut TraceSink<'_>>) {
        let epoch = self.st.epoch;
        let box_before = self.st.lightbox.as_ref().map(|lb| lb.slide);
        let snap = self.snapshot_click_outside();
        let outcome = self.click_inner(id, out, trace.as_deref_mut());
        if matches!(
            outcome,
            ClickOutcome::Reached | ClickOutcome::BlockedOnScreen
        ) && self.st.epoch == epoch
            && !self.st.exited
        {
            self.fire_click_outside(Some(id), snap.as_ref(), out, trace);
        }
        if self.st.epoch != epoch
            || self.st.lightbox.as_ref().map(|lb| lb.slide) != box_before
            || self.st.exited
        {
            self.suppress_next_double_click = Some(id.to_owned());
        }
        // A zoomable picture opens enlarged, and a new-window video opens in its
        // modal player, after its click's triggers and built-in states, if the
        // click reached the object and stayed on the same slide and lightbox.
        if matches!(outcome, ClickOutcome::Reached)
            && self.st.epoch == epoch
            && !self.st.exited
            && self.st.lightbox.as_ref().map(|lb| lb.slide) == box_before
        {
            if self.zoom_target_ok(id) {
                self.st.zoom = Some(id.to_owned());
                out.push(Effect::ZoomOpened {
                    object: id.to_owned(),
                });
            } else if self.video_window_target_ok(id) {
                self.open_video_window(id, out);
            }
        }
    }

    /// Whether `id` is a picture that can be shown enlarged right now: a zoomable,
    /// non-decorative picture on the current slide that takes clicks (so not hidden,
    /// disabled, off screen or blocked, and not a member of an interactive group).
    #[must_use]
    pub fn zoom_target_ok(&self, id: &str) -> bool {
        match self.click_check(id) {
            ClickCheck::Reaches { obj, .. } => {
                !obj.decorative && matches!(obj.kind, ObjectKind::Image { zoomable: true, .. })
            }
            _ => false,
        }
    }

    /// Close the enlarged picture, if one is open.
    pub(crate) fn drop_zoom(&mut self, out: &mut Vec<Effect>) {
        if let Some(object) = self.st.zoom.take() {
            out.push(Effect::ZoomClosed { object });
        }
    }

    /// Whether `id` is a video that can open in its modal overlay window right now:
    /// `new_window: true`, non-decorative, and taking clicks (not hidden, disabled,
    /// off screen, blocked, or inside an interactive group).
    #[must_use]
    pub fn video_window_target_ok(&self, id: &str) -> bool {
        match self.click_check(id) {
            ClickCheck::Reaches { obj, .. } => {
                !obj.decorative
                    && matches!(
                        obj.kind,
                        ObjectKind::Video {
                            new_window: true,
                            ..
                        }
                    )
            }
            _ => false,
        }
    }

    fn open_video_window(&mut self, id: &str, out: &mut Vec<Effect>) {
        self.drop_zoom(out);
        let playing_ids: Vec<String> = self
            .st
            .media_playback
            .iter()
            .filter(|(obj_id, state)| {
                obj_id.as_str() != id && **state == MediaPlaybackState::Playing
            })
            .map(|(obj_id, _)| obj_id.clone())
            .collect();
        for obj_id in playing_ids {
            self.st
                .media_playback
                .insert(obj_id.clone(), MediaPlaybackState::PausedByVideoWindow);
            out.push(Effect::Media {
                object: obj_id,
                op: MediaOp::Pause,
            });
        }
        if self.st.background.playing {
            self.st.background.playing = false;
            self.st.video_window_paused_bg = true;
            out.push(Effect::Media {
                object: BACKGROUND_AUDIO_ID.to_owned(),
                op: MediaOp::Pause,
            });
        }
        self.st.video_window = Some(id.to_owned());
        out.push(Effect::VideoWindowOpened {
            object: id.to_owned(),
        });
        self.clear_cue_state(id);
        if self.media_cues(id).is_some() {
            self.st
                .cue_progress
                .insert(id.to_owned(), CueProgress::default());
        }
        self.st.media_pending_seek.remove(id);
        self.st.held_media_ends.remove(id);
        self.st.media_cut_seek.remove(id);
        self.st.video_ended_once.remove(id);
        self.st
            .media_playback
            .insert(id.to_owned(), MediaPlaybackState::Playing);
        self.init_video_watch_fresh(id, VideoPassStart::Manual);
        out.push(Effect::Media {
            object: id.to_owned(),
            op: MediaOp::Play,
        });
        // The window video starts at its first kept position.
        if let Some(ms) = self
            .slide()
            .and_then(|slide| slide.object(id))
            .and_then(|(obj, _)| fresh_start_file_ms(obj))
            && ms > 0
        {
            out.push(Effect::MediaSeek {
                object: id.to_owned(),
                ms,
            });
        }
    }

    /// Close the modal video window, if one is open. When `resume_media` is
    /// true (learner close, Escape, or video leaving reachability), media paused
    /// by the window resumes (respecting `player_paused` and timeline holds).
    pub(crate) fn drop_video_window(&mut self, resume_media: bool, out: &mut Vec<Effect>) {
        let Some(object) = self.st.video_window.take() else {
            return;
        };
        self.st.held_media_ends.remove(&object);
        self.st.media_cut_seek.remove(&object);
        self.st.media_playback.remove(&object);
        self.st.media_pending_seek.remove(&object);
        self.st.video_ended_once.remove(&object);
        self.clear_cue_state(&object);
        out.push(Effect::Media {
            object: object.clone(),
            op: MediaOp::Stop,
        });
        out.push(Effect::VideoWindowClosed { object });
        if resume_media {
            let epoch = self.st.epoch;
            self.resume_media_paused_by_video_window(true, out);
            if !self.st.exited && self.st.epoch == epoch && self.st.video_window.is_none() {
                self.resume_background_paused_by_video_window(out);
            }
        }
    }

    pub(super) fn resume_media_paused_by_video_window(
        &mut self,
        emit_play: bool,
        out: &mut Vec<Effect>,
    ) {
        let epoch = self.st.epoch;
        let paused_ids: Vec<String> = self
            .st
            .media_playback
            .iter()
            .filter(|(_, state)| **state == MediaPlaybackState::PausedByVideoWindow)
            .map(|(obj_id, _)| obj_id.clone())
            .collect();
        for obj_id in paused_ids {
            if self.st.exited || self.st.epoch != epoch || self.st.video_window.is_some() {
                break;
            }
            if self.st.media_playback.get(&obj_id) != Some(&MediaPlaybackState::PausedByVideoWindow)
            {
                continue;
            }
            let on_base = self
                .slide()
                .and_then(|slide| slide.object(&obj_id))
                .is_some_and(|(_, layer)| layer.is_none());
            if self.st.player_paused {
                self.st
                    .media_playback
                    .insert(obj_id, MediaPlaybackState::PausedByPlayer);
            } else if on_base && self.base_timeline_is_paused() {
                self.st
                    .media_playback
                    .insert(obj_id, MediaPlaybackState::PausedByTimeline);
            } else if emit_play && self.materialize_held_end(&obj_id, out) {
                // The clip ended under the window: apply the end now.
            } else if self.st.held_media_ends.contains(&obj_id) {
                // No Play is being emitted (a lightbox is opening over the
                // base slide): keep the end pending as player-held, so the
                // lightbox close releases it through the usual resume.
                self.st
                    .media_playback
                    .insert(obj_id, MediaPlaybackState::PausedByPlayer);
            } else {
                self.st
                    .media_playback
                    .insert(obj_id.clone(), MediaPlaybackState::Playing);
                if emit_play {
                    self.reset_video_watch_wall(&obj_id);
                    out.push(Effect::Media {
                        object: obj_id.clone(),
                        op: MediaOp::Play,
                    });
                    self.release_pending_seek(&obj_id, out);
                }
            }
        }
    }

    pub(super) fn resume_background_paused_by_video_window(&mut self, out: &mut Vec<Effect>) {
        if std::mem::take(&mut self.st.video_window_paused_bg)
            && self.course.background_audio.is_some()
            && !self.st.background.paused_by_author
            && !self.st.background.playing
        {
            if self.materialize_held_background_end(out) {
                return;
            }
            self.st.background.playing = true;
            out.push(Effect::Media {
                object: BACKGROUND_AUDIO_ID.to_owned(),
                op: MediaOp::Play,
            });
        }
    }

    fn click_inner(
        &mut self,
        id: &str,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) -> ClickOutcome {
        if let Some(open) = self.st.marker_open.clone()
            && open != id
        {
            let epoch = self.st.epoch;
            self.close_marker(&open, out, trace.as_deref_mut());
            // A `marker_closed` trigger that jumped slides ends the click.
            if self.st.epoch != epoch || self.st.exited {
                return ClickOutcome::Ignored;
            }
        }
        let check = self.click_check(id);
        let (obj, _layer) = match check {
            ClickCheck::Reaches { obj, layer } => {
                self.click_reached = true;
                (obj, layer)
            }
            ClickCheck::ReachesGroup { group } => {
                self.click_reached = true;
                let group_id = group.id.clone();
                let before = self.object_state(&group_id).map(str::to_owned);
                let epoch = self.st.epoch;
                let mut q = Queue::new();
                self.push(
                    &mut q,
                    Event::Click {
                        object: group_id.clone(),
                    },
                );
                let mut has_matching = trace.is_some() && self.has_any_click_trigger(&group_id);
                if let Some(slide) = self.slide() {
                    let has_click_trigger = |target_id: &str| {
                        slide
                            .triggers
                            .iter()
                            .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
                            .any(|t| {
                                !t.disabled
                                    && matches!(&t.when, Event::Click { object } if object == target_id)
                            })
                    };
                    if id == group_id {
                        for member in slide.group_members(&group_id) {
                            if has_click_trigger(&member.id) {
                                if trace.is_some()
                                    && self.has_enabled_visible_click_trigger(&member.id)
                                {
                                    has_matching = true;
                                }
                                self.push(
                                    &mut q,
                                    Event::Click {
                                        object: member.id.clone(),
                                    },
                                );
                            }
                        }
                    } else if has_click_trigger(id) {
                        if trace.is_some() && self.has_enabled_visible_click_trigger(id) {
                            has_matching = true;
                        }
                        self.push(
                            &mut q,
                            Event::Click {
                                object: id.to_owned(),
                            },
                        );
                    }
                }
                if trace.is_some() && !has_matching {
                    self.trace_block(
                        &mut trace,
                        Some(id.to_owned()),
                        crate::BlockReason::NoTriggers {
                            object: id.to_owned(),
                        },
                    );
                }
                self.process(&mut q, out, trace.as_deref_mut());

                if self.st.epoch != epoch
                    || self.st.exited
                    || self.object_state(&group_id).map(str::to_owned) != before
                {
                    return ClickOutcome::reached_if(self.st.epoch == epoch && !self.st.exited);
                }
                let members = self.group_members(&group_id);
                let has = |n: &str| members.iter().any(|m| m.states.iter().any(|s| s.name == n));
                let next = self.clicked_state(
                    &group_id,
                    before.as_deref(),
                    has("selected"),
                    has("visited"),
                );
                if let Some(state) = next {
                    self.set_state(&group_id, state, &mut q, out);
                    if state == "selected" {
                        self.deselect_button_peers(&group_id, &mut q, out);
                    }
                    self.process(&mut q, out, trace.as_deref_mut());
                }
                self.check_intersections(&mut q);
                self.process(&mut q, out, trace);
                return ClickOutcome::reached_if(self.st.epoch == epoch && !self.st.exited);
            }
            ClickCheck::Missing => {
                self.trace_click_block(id, &check, &mut trace);
                warn(out, format!("object {id:?} is not on this slide"));
                return ClickOutcome::Ignored;
            }
            ClickCheck::NotLive => {
                self.trace_click_block(id, &check, &mut trace);
                warn(out, format!("object {id:?} is not on screen"));
                return ClickOutcome::Ignored;
            }
            ClickCheck::Disabled | ClickCheck::Prevented => {
                self.trace_click_block(id, &check, &mut trace);
                return ClickOutcome::BlockedOnScreen; // disabled/blocked objects swallow their own click, while the on-screen click still counts for ClickOutside
            }
        };
        let is_video = matches!(
            obj.kind,
            ObjectKind::Video {
                new_window: false,
                ..
            }
        );
        let has_author_click_trigger = is_video
            && self.slide().is_some_and(|slide| {
                slide
                    .triggers
                    .iter()
                    .chain(
                        self.st
                            .visible_layers
                            .iter()
                            .filter_map(|lid| slide.layer(lid))
                            .flat_map(|l| l.triggers.iter()),
                    )
                    .any(|t| {
                        !t.disabled && matches!(&t.when, Event::Click { object } if object == id)
                    })
            });
        let before = self.object_state(id).map(str::to_owned);
        let epoch = self.st.epoch;
        let mut q = Queue::new();
        self.push(
            &mut q,
            Event::Click {
                object: id.to_owned(),
            },
        );
        if trace.is_some() && !self.has_any_click_trigger(id) {
            self.trace_block(
                &mut trace,
                Some(id.to_owned()),
                crate::BlockReason::NoTriggers {
                    object: id.to_owned(),
                },
            );
        }
        self.process(&mut q, out, trace.as_deref_mut());

        if is_video && !has_author_click_trigger && self.st.epoch == epoch && !self.st.exited {
            self.toggle_media(id, out);
        }

        // Built-in states apply after the click's triggers, and only if those
        // triggers left the object's state alone and stayed on this slide.
        if self.st.epoch != epoch
            || self.st.exited
            || self.object_state(id).map(str::to_owned) != before
        {
            return ClickOutcome::reached_if(self.st.epoch == epoch && !self.st.exited);
        }
        let has = |n: &str| obj.states.iter().any(|s| s.name == n);
        let next = self.clicked_state(id, before.as_deref(), has("selected"), has("visited"));
        if let Some(state) = next {
            self.set_state(id, state, &mut q, out);
            if state == "selected" {
                self.deselect_button_peers(id, &mut q, out);
            }
            self.process(&mut q, out, trace.as_deref_mut());
        }
        self.check_intersections(&mut q);
        self.process(&mut q, out, trace);
        ClickOutcome::reached_if(self.st.epoch == epoch && !self.st.exited)
    }

    fn link_clicked(
        &mut self,
        object: &str,
        link: &Link,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) {
        let start_epoch = self.st.epoch;
        let snap = self.snapshot_click_outside();
        let check = self.click_check(object);
        match check {
            ClickCheck::Reaches { .. } | ClickCheck::ReachesGroup { .. } => {}
            ClickCheck::Missing => {
                self.trace_click_block(object, &check, &mut trace);
                warn(out, format!("object {object:?} is not on this slide"));
                return;
            }
            ClickCheck::NotLive => {
                self.trace_click_block(object, &check, &mut trace);
                warn(out, format!("object {object:?} is not on screen"));
                return;
            }
            ClickCheck::Disabled | ClickCheck::Prevented => {
                self.trace_click_block(object, &check, &mut trace);
                if self.st.epoch == start_epoch && !self.st.exited {
                    self.fire_click_outside(Some(object), snap.as_ref(), out, trace);
                }
                return;
            }
        }
        let mut q = Queue::new();
        match link {
            Link::Url { url } => {
                if is_valid_link_url(url) {
                    self.st.visited_links.insert(link.clone());
                    out.push(Effect::OpenUrl {
                        url: url.clone(),
                        window: None,
                    });
                } else {
                    warn(out, format!("link {url:?} is not a safe external URL"));
                }
            }
            Link::Slide { slide } => {
                if self.course.play_slide(slide).is_none() {
                    warn(out, format!("link target slide {slide:?} does not exist"));
                    return;
                }
                self.st.visited_links.insert(link.clone());
                self.jump(&SlideTarget::Id(slide.clone()), &mut q, out);
                self.process(&mut q, out, trace.as_deref_mut());
            }
        }
        if self.st.epoch == start_epoch && !self.st.exited {
            self.fire_click_outside(Some(object), snap.as_ref(), out, trace);
        }
    }

    /// A double-click or a right click on `id`: `event` builds the event for
    /// the object (and for its interactive group) the click reaches.
    fn pointer_event(
        &mut self,
        id: &str,
        event: impl Fn(String) -> Event,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) {
        let check = self.click_check(id);
        match check {
            ClickCheck::Disabled | ClickCheck::Prevented => {
                self.trace_click_block(id, &check, &mut trace);
            }
            ClickCheck::Missing => {
                self.trace_click_block(id, &check, &mut trace);
                warn(out, format!("object {id:?} is not on this slide"));
            }
            ClickCheck::NotLive => {
                self.trace_click_block(id, &check, &mut trace);
                warn(out, format!("object {id:?} is not on screen"));
            }
            ClickCheck::ReachesGroup { group } => {
                let group_id = group.id.clone();
                let mut q = Queue::new();
                self.push(&mut q, event(group_id.clone()));
                if let Some(slide) = self.slide() {
                    if id == group_id {
                        for member in slide.group_members(&group_id) {
                            let fired = event(member.id.clone());
                            if self.slide_watches(&fired) {
                                self.push(&mut q, fired);
                            }
                        }
                    } else {
                        let fired = event(id.to_owned());
                        if self.slide_watches(&fired) {
                            self.push(&mut q, fired);
                        }
                    }
                }
                self.process(&mut q, out, trace);
            }
            ClickCheck::Reaches { .. } => {
                let mut q = Queue::new();
                self.push(&mut q, event(id.to_owned()));
                self.process(&mut q, out, trace);
            }
        }
    }

    fn handle_hover_input(
        &mut self,
        object: &str,
        is_start: bool,
        q: &mut Queue,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) -> bool {
        // Disabled objects (and disabled interactive groups) and base objects under
        // a `prevent_base_clicks` layer swallow hover silently, like clicks (BH-A8, BH-A9).
        let check = self.click_check(object);
        if matches!(check, ClickCheck::Disabled | ClickCheck::Prevented) {
            self.trace_click_block(object, &check, &mut trace);
            if !is_start {
                self.resolve_hover_restores(object, out, trace);
            }
            return false;
        }
        if let Some(slide) = self.slide()
            && let Some((group, _)) = slide
                .interactive_group(object)
                .or_else(|| slide.interactive_group_of_object(object))
        {
            let group_id = group.id.clone();
            if !self.object_is_live(object) {
                if trace.is_some() {
                    let reason = self.diagnose_not_live(object);
                    self.trace_block(&mut trace, Some(object.to_owned()), reason);
                }
                warn(out, format!("object {object:?} is not on screen"));
                if !is_start {
                    self.resolve_hover_restores(object, out, trace);
                }
                return false;
            }
            let make_event = |target: String| {
                if is_start {
                    Event::HoverStart {
                        object: target,
                        restore_on_end: false,
                    }
                } else {
                    Event::HoverEnd { object: target }
                }
            };
            let has_hover_trigger = |target_id: &str| {
                if !is_start && self.hover_restores.contains_key(target_id) {
                    return true;
                }
                slide
                    .triggers
                    .iter()
                    .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
                    .any(|t| {
                        !t.disabled
                            && if is_start {
                                matches!(&t.when, Event::HoverStart { object, .. } if object == target_id)
                            } else {
                                matches!(
                                    &t.when,
                                    Event::HoverEnd { object }
                                        | Event::HoverStart {
                                            object,
                                            restore_on_end: true,
                                        }
                                    if object == target_id
                                )
                            }
                    })
            };
            self.push(q, make_event(group_id.clone()));
            if object == group_id {
                for member in slide.group_members(&group_id) {
                    if has_hover_trigger(&member.id) {
                        self.push(q, make_event(member.id.clone()));
                    }
                }
            } else if has_hover_trigger(object) {
                self.push(q, make_event(object.to_owned()));
            }
        } else {
            if !self.object_is_live(object) {
                if trace.is_some() {
                    let reason = self.diagnose_not_live(object);
                    self.trace_block(&mut trace, Some(object.to_owned()), reason);
                }
                warn(out, format!("object {object:?} is not on screen"));
                if !is_start {
                    self.resolve_hover_restores(object, out, trace);
                }
                return false;
            }
            let event = if is_start {
                Event::HoverStart {
                    object: object.to_owned(),
                    restore_on_end: false,
                }
            } else {
                Event::HoverEnd {
                    object: object.to_owned(),
                }
            };
            self.push(q, event);
        }
        true
    }

    fn hover_restore_keys(&self, object: &str) -> Vec<String> {
        let mut keys = vec![object.to_owned()];
        if let Some(slide) = self.slide() {
            if let Some((group, _)) = slide.interactive_group(object) {
                for member in slide.group_members(&group.id) {
                    keys.push(member.id.clone());
                }
            } else if let Some((group, _)) = slide.interactive_group_of_object(object) {
                keys.push(group.id.clone());
            }
        }
        keys
    }

    /// Whether `object` (or its interactive group / members) has a pending
    /// `hover_start { restore_on_end: true }` state restore.
    #[must_use]
    pub fn has_pending_hover_restore(&self, object: &str) -> bool {
        self.hover_restore_keys(object)
            .iter()
            .any(|key| self.hover_restores.contains_key(key))
    }

    fn resolve_hover_restores(
        &mut self,
        object: &str,
        out: &mut Vec<Effect>,
        trace: Option<&mut TraceSink<'_>>,
    ) {
        let keys = self.hover_restore_keys(object);
        let mut q = Queue::new();
        for key in keys {
            if let Some(entries) = self.hover_restores.remove(&key) {
                for entry in entries {
                    if self.object_state(&entry.target) == Some(entry.after.as_str()) {
                        self.set_state(&entry.target, &entry.before, &mut q, out);
                    }
                }
            }
        }
        if !q.is_empty() {
            self.process(&mut q, out, trace);
        }
    }

    fn snapshot_click_outside(&self) -> Option<ClickOutsideSnapshot> {
        if !self.slide_cache.has_click_outside_triggers {
            return None;
        }
        let slide = self.slide()?;
        let mut seen = std::collections::HashSet::new();
        let mut pre_live = Vec::new();
        for trigger in slide.triggers.iter().chain(
            self.st
                .visible_layers
                .iter()
                .filter_map(|lid| slide.layer(lid))
                .flat_map(|l| l.triggers.iter()),
        ) {
            if !trigger.disabled
                && let Event::ClickOutside { object } = &trigger.when
                && seen.insert(object.as_str())
                && self.object_is_live(object)
            {
                pre_live.push(object.clone());
            }
        }
        Some(ClickOutsideSnapshot {
            pre_live,
            active_dialog: self.active_dialog_layer_id().map(str::to_owned),
            base_prevented: self.base_clicks_prevented(),
        })
    }

    fn is_target_blocked_by_modality(
        owning_layer: Option<&str>,
        active_dialog: Option<&str>,
        base_prevented: bool,
    ) -> bool {
        if let Some(dlg_id) = active_dialog {
            owning_layer != Some(dlg_id)
        } else {
            base_prevented && owning_layer.is_none()
        }
    }

    fn fire_click_outside(
        &mut self,
        clicked: Option<&str>,
        snapshot: Option<&ClickOutsideSnapshot>,
        out: &mut Vec<Effect>,
        trace: Option<&mut TraceSink<'_>>,
    ) {
        if self.zoomed_object().is_some()
            || self.video_window_object().is_some()
            || self.st.exited
            || !self.slide_cache.has_click_outside_triggers
        {
            return;
        }
        let Some(slide) = self.slide() else {
            return;
        };
        let active_dialog = self.active_dialog_layer_id().map(str::to_owned);
        let base_prevented = self.base_clicks_prevented();

        let mut seen = std::collections::HashSet::new();
        let mut targets: Vec<String> = Vec::new();
        for trigger in slide.triggers.iter().chain(
            self.st
                .visible_layers
                .iter()
                .filter_map(|lid| slide.layer(lid))
                .flat_map(|l| l.triggers.iter()),
        ) {
            if trigger.disabled {
                continue;
            }
            if let Event::ClickOutside { object } = &trigger.when
                && seen.insert(object.as_str())
            {
                targets.push(object.clone());
            }
        }

        let clicked_group =
            clicked.and_then(|cid| slide.object(cid).and_then(|(o, _)| o.group.as_deref()));
        let clicked_interactive_group = clicked.and_then(|cid| {
            slide
                .interactive_group_of_object(cid)
                .map(|(g, _)| g.id.as_str())
        });

        let mut q = Queue::new();
        for target_id in targets {
            if !self.object_is_live(&target_id) {
                continue;
            }
            if let Some(snap) = snapshot
                && !snap.pre_live.iter().any(|id| id == &target_id)
            {
                continue;
            }
            if let Some(cid) = clicked
                && (cid == target_id
                    || clicked_group == Some(target_id.as_str())
                    || slide
                        .object(&target_id)
                        .and_then(|(o, _)| o.group.as_deref())
                        == Some(cid))
            {
                continue;
            }
            if let Some(cig) = clicked_interactive_group
                && slide
                    .interactive_group_of_object(&target_id)
                    .map(|(g, _)| g.id.as_str())
                    == Some(cig)
            {
                continue;
            }
            let owning_layer = slide
                .object(&target_id)
                .and_then(|(_, layer)| layer)
                .or_else(|| {
                    slide
                        .interactive_group(&target_id)
                        .and_then(|(_, layer)| layer)
                });
            if let Some(snap) = snapshot
                && Self::is_target_blocked_by_modality(
                    owning_layer,
                    snap.active_dialog.as_deref(),
                    snap.base_prevented,
                )
            {
                continue;
            }
            if Self::is_target_blocked_by_modality(
                owning_layer,
                active_dialog.as_deref(),
                base_prevented,
            ) {
                continue;
            }
            self.push(&mut q, Event::ClickOutside { object: target_id });
        }
        if !q.is_empty() {
            self.process(&mut q, out, trace);
        }
    }

    // ------------------------------------------------------------ timelines

    fn tick(
        &mut self,
        dt: u32,
        q: &mut Queue,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) {
        self.st.background.started_pending = false;
        if self.st.player_paused && !self.dialog_layer_open() {
            return;
        }
        if self.st.reviewing_from.is_some() {
            return;
        }
        let Some(slide) = self.slides.get(self.st.slide).copied() else {
            return;
        };
        self.advance_media_clocks(dt);
        let epoch = self.st.epoch;
        let visible_layers_before = self.st.visible_layers.clone();
        let base_before = self.st.base.ms;
        let base_held = visible_layers_before
            .iter()
            .any(|l| slide.layer(l).is_some_and(|l| l.pauses_base_timeline()));
        if !base_held {
            let clock = self.st.base;
            let tl = Timeline {
                duration: slide.duration_ms,
                layer: None,
                objects: &slide.objects,
            };
            match self.advance(clock, dt, &tl, false, q, out, trace.as_deref_mut()) {
                AdvanceOutcome::Completed(next) => self.st.base = next,
                AdvanceOutcome::Aborted => return,
            }
        }
        let base_after = self.st.base.ms;
        // How far each visible layer's clock moved this tick, for its timers.
        let mut layer_deltas: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        for id in visible_layers_before {
            if !self.st.visible_layers.iter().any(|v| v == &id) {
                continue;
            }
            let (Some(layer), Some(clock)) =
                (slide.layer(&id), self.st.layer_clocks.get(&id).copied())
            else {
                continue;
            };
            if self.st.player_paused && !layer.is_dialog() {
                continue;
            }
            let before = clock.ms;
            let tl = Timeline {
                duration: layer.duration_ms,
                layer: Some(&id),
                objects: &layer.objects,
            };
            match self.advance(clock, dt, &tl, false, q, out, trace.as_deref_mut()) {
                AdvanceOutcome::Completed(next) => {
                    layer_deltas.insert(id.clone(), (before, next.ms));
                    self.st.layer_clocks.insert(id, next);
                }
                AdvanceOutcome::Aborted => {
                    if self.st.epoch != epoch || self.st.exited {
                        return;
                    }
                }
            }
        }

        self.clear_stale_marker(out);
        self.note_timeline_completed();
        let base_delta =
            (!base_held && !self.st.player_paused).then_some((base_before, base_after));
        self.advance_timers(slide, base_delta, &layer_deltas, q, out);
        self.advance_running_paths(dt, q);
        self.advance_running_returns(dt, q);
        if self.start_timeline_paths(slide, (base_before, base_after), &layer_deltas) {
            // A path that started this tick and already ran its course completes now.
            self.advance_running_paths(0, q);
        }
        self.advance_running_emphasis(dt);
        self.check_intersections(q);
        if !self.st.player_paused {
            self.count_time_spent(dt);
        }
        self.queue_builtin_changes(q);
    }

    /// Advance every timer on the slide by the distance its owning clock
    /// moved this tick. A held, paused or hidden timeline moves no clock, so
    /// its timers hold too; the player's pause and an open lightbox stop the
    /// tick before this point (or freeze the base slide), so those stop too.
    fn advance_timers(
        &mut self,
        slide: &Slide,
        base_delta: Option<(u32, u32)>,
        layer_deltas: &BTreeMap<String, (u32, u32)>,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        // (object id, autostart, start_ms, owner clock before, owner clock after)
        let mut timers: Vec<(String, bool, u32, u32, u32)> = Vec::new();
        if let Some((base_before, base_after)) = base_delta {
            for object in &slide.objects {
                if let ObjectKind::Timer { autostart, .. } = object.kind {
                    timers.push((
                        object.id.clone(),
                        autostart,
                        object.timing.start_ms,
                        base_before,
                        base_after,
                    ));
                }
            }
        }
        for layer in &slide.layers {
            let Some((before, after)) = layer_deltas.get(&layer.id) else {
                continue;
            };
            for object in &layer.objects {
                if let ObjectKind::Timer { autostart, .. } = object.kind {
                    timers.push((
                        object.id.clone(),
                        autostart,
                        object.timing.start_ms,
                        *before,
                        *after,
                    ));
                }
            }
        }
        for (id, autostart, start_ms, before, after) in timers {
            let delta = after.saturating_sub(before);
            let state = self.st.timers.entry(id.clone()).or_default();
            let mut effective = delta;
            if state.autostart_armed && autostart {
                if delta == 0 || after < start_ms {
                    continue;
                }
                state.autostart_armed = false;
                state.running = true;
                // Only the part of this tick after the start time counts.
                effective = delta.min(after.saturating_sub(start_ms));
                out.push(Effect::TimerStarted { timer: id.clone() });
            }
            if !state.running || state.ended || effective == 0 {
                continue;
            }
            let before_seconds = coursecraft_course::timer_remaining_seconds(state.remaining_ms);
            state.remaining_ms = state.remaining_ms.saturating_sub(effective);
            let after_seconds = coursecraft_course::timer_remaining_seconds(state.remaining_ms);
            let seconds_changed = after_seconds != before_seconds;
            let reached_zero = state.remaining_ms == 0;
            if reached_zero {
                state.running = false;
                state.ended = true;
            }
            // Drop the state borrow before queueing events.
            let _ = state;
            if seconds_changed {
                self.push(
                    q,
                    Event::VariableChanges {
                        variable: coursecraft_course::timer_remaining_variable(&id),
                    },
                );
            }
            if reached_zero {
                out.push(Effect::TimerEnded { timer: id.clone() });
                self.push(q, Event::TimerEnds { timer: id });
            }
        }
    }

    /// Move every Lottie object that is playing forward by `dt`.
    ///
    /// Audio and video positions belong to their playback backend, so only
    /// animations keep a clock here. Paused, timeline-held and player-held
    /// animations do not move.
    fn advance_media_clocks(&mut self, dt: u32) {
        let playing: Vec<String> = self
            .st
            .media_playback
            .iter()
            .filter(|(_, state)| **state == MediaPlaybackState::Playing)
            .map(|(id, _)| id.clone())
            .collect();
        for id in playing {
            if self.object_is_lottie(&id) {
                let clock = self.st.media_clocks.entry(id).or_insert(0);
                *clock = clock.saturating_add(u64::from(dt));
            }
        }
    }

    /// Advance triggered emphasis on unpaused, visible timelines; drop finished ones
    /// (and ones whose object left the slide). They fire no event.
    fn advance_running_emphasis(&mut self, dt: u32) {
        if self.st.running_emphasis.is_empty() {
            return;
        }
        let Some(slide) = self.slide() else { return };
        let base_paused = self.st.player_paused || self.base_timeline_is_paused();
        self.st.running_emphasis.retain(|obj_id, running| {
            let Some((_, layer_id)) = slide.object(obj_id) else {
                return false;
            };
            let paused = match layer_id {
                None => base_paused,
                Some(lid) => Self::running_layer_clock(
                    slide,
                    lid,
                    self.st.player_paused,
                    &self.st.visible_layers,
                    &self.st.layer_clocks,
                )
                .is_none(),
            };
            if !paused {
                running.elapsed_ms = running.elapsed_ms.saturating_add(dt);
            }
            running.elapsed_ms < running.emphasis.end_ms()
        });
    }

    fn advance_running_paths(&mut self, dt: u32, q: &mut Queue) {
        if self.st.running_paths.is_empty() {
            return;
        }
        let Some(slide) = self.slide() else { return };
        let base_paused = self.st.player_paused || self.base_timeline_is_paused();

        let mut completed = Vec::new();
        for (obj_id, running) in &mut self.st.running_paths {
            let Some((_obj, layer_id)) = slide.object(obj_id) else {
                continue;
            };
            let is_paused = match layer_id {
                None => base_paused,
                Some(lid) => Self::running_layer_clock(
                    slide,
                    lid,
                    self.st.player_paused,
                    &self.st.visible_layers,
                    &self.st.layer_clocks,
                )
                .is_none(),
            };
            if is_paused {
                continue;
            }
            running.elapsed_ms = running.elapsed_ms.saturating_add(dt);
            if running.elapsed_ms >= running.path.run_ms() {
                completed.push((
                    obj_id.clone(),
                    running.path.id.clone(),
                    running.path.auto_reverse,
                ));
            }
        }

        for (obj_id, path_id, auto_reverse) in completed {
            let Some(running) = self.st.running_paths.remove(&obj_id) else {
                continue;
            };
            let Some((obj, _)) = slide.object(&obj_id) else {
                continue;
            };
            let frame = self.effective_object_frame(obj);
            let resting = resting_pose(&running.path, running.from, running.from_rotation, frame);
            if !auto_reverse {
                self.st
                    .finished_paths
                    .entry(obj_id.clone())
                    .or_default()
                    .insert(path_id.clone());
            }
            self.st
                .object_offsets
                .insert(obj_id.clone(), resting.offset);
            if resting.rotation_deg == 0.0 || !resting.rotation_deg.is_finite() {
                self.st.object_rotations.remove(&obj_id);
            } else {
                self.st
                    .object_rotations
                    .insert(obj_id.clone(), resting.rotation_deg);
            }
            self.push(
                q,
                Event::AnimationCompletes {
                    object: obj_id,
                    path: Some(path_id),
                },
            );
        }
        self.check_intersections(q);
    }

    fn advance_running_returns(&mut self, dt: u32, q: &mut Queue) {
        if self.st.running_returns.is_empty() {
            return;
        }
        let Some(slide) = self.slide() else { return };
        let base_paused = self.st.player_paused || self.base_timeline_is_paused();

        let mut any_moved = false;
        let mut completed = Vec::new();
        for (obj_id, ret) in &mut self.st.running_returns {
            let Some((_, layer_id)) = slide.object(obj_id) else {
                continue;
            };
            let is_paused = match layer_id {
                None => base_paused,
                Some(lid) => Self::running_layer_clock(
                    slide,
                    lid,
                    self.st.player_paused,
                    &self.st.visible_layers,
                    &self.st.layer_clocks,
                )
                .is_none(),
            };
            if is_paused {
                continue;
            }
            any_moved = true;
            ret.elapsed_ms = ret.elapsed_ms.saturating_add(dt);
            if ret.elapsed_ms >= ret.duration_ms {
                completed.push(obj_id.clone());
            }
        }

        for obj_id in completed {
            self.st.running_returns.remove(&obj_id);
            self.st.object_offsets.remove(&obj_id);
            self.st.object_rotations.remove(&obj_id);
            self.st.path_homes.remove(&obj_id);
        }
        if any_moved {
            self.check_intersections(q);
        }
    }

    fn stop_media_whose_window_ended(
        &mut self,
        objects: &[coursecraft_course::Object],
        old: u32,
        limit_ms: u32,
        duration: u32,
        out: &mut Vec<Effect>,
    ) {
        for o in objects {
            if self.st.video_window.as_deref() == Some(o.id.as_str()) {
                continue;
            }
            if matches!(o.kind, ObjectKind::Audio { .. } | ObjectKind::Video { .. })
                && let Some(end_ms) = object_visible_end_ms(o, duration)
                && old < end_ms
                && end_ms <= limit_ms
                && self.st.media_playback.remove(&o.id).is_some()
            {
                if matches!(o.kind, ObjectKind::Video { .. }) {
                    self.record_video_watch_window_ended(o, end_ms);
                }
                self.st.held_media_ends.remove(&o.id);
                self.st.media_cut_seek.remove(&o.id);
                self.st.media_clocks.remove(&o.id);
                self.st.media_pending_seek.remove(&o.id);
                self.st.video_ended_once.remove(&o.id);
                self.clear_cue_state(&o.id);
                out.push(Effect::Media {
                    object: o.id.clone(),
                    op: MediaOp::Stop,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn advance(
        &mut self,
        clock: Clock,
        dt: u32,
        tl: &Timeline<'_>,
        is_seek: bool,
        q: &mut Queue,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) -> AdvanceOutcome {
        let Timeline {
            duration,
            layer,
            objects,
        } = *tl;
        if clock.paused || clock.ended {
            return AdvanceOutcome::Completed(clock);
        }
        let old = clock.ms;
        let new = old.saturating_add(dt).min(duration);
        let epoch = self.st.epoch;
        let layer_owned = layer.map(str::to_owned);
        let mut buf = std::mem::take(&mut self.reach_buf);
        self.fill_reach_points(layer, &mut buf);
        let crossed_reaches: Vec<(u32, Option<&'c str>)> = buf
            .iter()
            .copied()
            .filter(|&(ms, _)| old < ms && ms <= new)
            .collect();
        self.reach_buf = buf;

        let autoplays: Vec<(u32, usize)> = objects
            .iter()
            .enumerate()
            .filter_map(|(idx, o)| {
                let auto = matches!(
                    o.kind,
                    ObjectKind::Audio { autoplay: true, .. }
                        | ObjectKind::Video {
                            autoplay: true,
                            new_window: false,
                            ..
                        }
                        | ObjectKind::Lottie { autoplay: true, .. }
                );
                if auto
                    && old < o.timing.start_ms
                    && o.timing.start_ms <= new
                    && object_in_timing_window(o, new, duration)
                {
                    Some((o.timing.start_ms, idx))
                } else {
                    None
                }
            })
            .collect();

        let clock_paused_flag = |this: &Self| match layer {
            None => this.st.base.paused,
            Some(lid) => this.st.layer_clocks.get(lid).is_some_and(|c| c.paused),
        };

        if autoplays.is_empty() {
            for &(ms, cue) in &crossed_reaches {
                self.push(
                    q,
                    Event::TimelineReaches {
                        ms,
                        layer: layer_owned.clone(),
                        cue: cue.map(str::to_owned),
                    },
                );
            }
            for o in objects {
                if let Some(ref anim) = o.entrance {
                    let count = anim
                        .custom_paragraph_starts()
                        .map_or(1, |_| self.animated_paragraph_count(o));
                    let finish_ms = crate::entrance_finish_ms(o, anim, duration, count);
                    // An entrance that does not fit completes when the timeline ends.
                    let cut_short = new >= duration && o.timing.start_ms <= new;
                    if old < finish_ms && (finish_ms <= new || cut_short) {
                        self.push(
                            q,
                            Event::AnimationCompletes {
                                object: o.id.clone(),
                                path: None,
                            },
                        );
                    }
                }
            }
            self.stop_media_whose_window_ended(objects, old, new, duration, out);
            let ended = new >= duration;
            if ended {
                let hide_after = layer.and_then(|id| {
                    self.layer(id)
                        .filter(|layer| layer.hide_when_timeline_ends)
                        .map(|_| id.to_owned())
                });
                self.push_with_hide(q, Event::TimelineEnds { layer: layer_owned }, hide_after);
            }
            return AdvanceOutcome::Completed(Clock {
                ms: new,
                ended,
                paused: clock_paused_flag(self),
            });
        }

        let max_autoplay_ms = autoplays.iter().map(|(ms, _)| *ms).max().unwrap_or(old);
        let entrance_completions: Vec<(u32, String)> = objects
            .iter()
            .filter_map(|o| {
                let anim = o.entrance.as_ref()?;
                let count = anim
                    .custom_paragraph_starts()
                    .map_or(1, |_| self.animated_paragraph_count(o));
                let finish_ms = crate::entrance_finish_ms(o, anim, duration, count);
                // An entrance that does not fit completes when the timeline ends.
                let cut_short = new >= duration && o.timing.start_ms <= new;
                if old < finish_ms && (finish_ms <= new || cut_short) {
                    Some((finish_ms.min(duration), o.id.clone()))
                } else {
                    None
                }
            })
            .collect();

        let mut moments: Vec<u32> = crossed_reaches
            .iter()
            .map(|&(ms, _)| ms)
            .filter(|&ms| ms <= max_autoplay_ms)
            .chain(
                entrance_completions
                    .iter()
                    .map(|(at_ms, _)| *at_ms)
                    .filter(|&at_ms| at_ms <= max_autoplay_ms),
            )
            .chain(autoplays.iter().map(|&(start_ms, _)| start_ms))
            .collect();
        moments.sort_unstable();
        moments.dedup();

        let set_clock_ms = |this: &mut Self, t: u32| match layer {
            None => this.st.base.ms = t,
            Some(lid) => {
                if let Some(c) = this.st.layer_clocks.get_mut(lid) {
                    c.ms = t;
                }
            }
        };
        let timeline_paused = |this: &Self| match layer {
            None => this.base_timeline_is_paused(),
            Some(lid) => this.st.layer_clocks.get(lid).is_none_or(|c| c.paused),
        };

        for t in moments {
            set_clock_ms(self, t);
            for &(ms, cue) in &crossed_reaches {
                if ms == t {
                    self.push(
                        q,
                        Event::TimelineReaches {
                            ms,
                            layer: layer_owned.clone(),
                            cue: cue.map(str::to_owned),
                        },
                    );
                }
            }
            for (at_ms, obj_id) in &entrance_completions {
                if *at_ms == t {
                    self.push(
                        q,
                        Event::AnimationCompletes {
                            object: obj_id.clone(),
                            path: None,
                        },
                    );
                }
            }
            if !q.is_empty() {
                self.process(q, out, trace.as_deref_mut());
                if self.st.epoch != epoch || self.st.exited {
                    return AdvanceOutcome::Aborted;
                }
                if layer.is_some_and(|lid| !self.st.visible_layers.iter().any(|v| v == lid)) {
                    return AdvanceOutcome::Aborted;
                }
            }
            let paused_now = !is_seek && timeline_paused(self);
            for &(start_ms, idx) in &autoplays {
                if start_ms == t
                    && let Some(o) = objects.get(idx)
                {
                    let elapsed = if paused_now {
                        0
                    } else {
                        u64::from(new.saturating_sub(start_ms))
                    };
                    self.start_autoplay(&o.id, elapsed, out);
                }
            }
            if paused_now {
                self.stop_media_whose_window_ended(objects, old, t, duration, out);
                let ended = t >= duration;
                if ended {
                    let hide_after = layer.and_then(|id| {
                        self.layer(id)
                            .filter(|layer| layer.hide_when_timeline_ends)
                            .map(|_| id.to_owned())
                    });
                    self.push_with_hide(q, Event::TimelineEnds { layer: layer_owned }, hide_after);
                }
                return AdvanceOutcome::Completed(Clock {
                    ms: t,
                    ended,
                    paused: clock_paused_flag(self),
                });
            }
        }

        set_clock_ms(self, new);
        for &(ms, cue) in &crossed_reaches {
            if ms > max_autoplay_ms {
                self.push(
                    q,
                    Event::TimelineReaches {
                        ms,
                        layer: layer_owned.clone(),
                        cue: cue.map(str::to_owned),
                    },
                );
            }
        }
        for (at_ms, obj_id) in &entrance_completions {
            if *at_ms > max_autoplay_ms {
                self.push(
                    q,
                    Event::AnimationCompletes {
                        object: obj_id.clone(),
                        path: None,
                    },
                );
            }
        }
        self.stop_media_whose_window_ended(objects, old, new, duration, out);
        let ended = new >= duration;
        if ended {
            let hide_after = layer.and_then(|id| {
                self.layer(id)
                    .filter(|layer| layer.hide_when_timeline_ends)
                    .map(|_| id.to_owned())
            });
            self.push_with_hide(q, Event::TimelineEnds { layer: layer_owned }, hide_after);
        }
        AdvanceOutcome::Completed(Clock {
            ms: new,
            ended,
            paused: clock_paused_flag(self),
        })
    }

    /// Autoplay reached `object`. While the learner is paused it waits as
    /// `PausedByPlayer` and emits no `Play`. `elapsed_ms` is how much of the
    /// animation is already behind the crossing, so a single long tick lands on
    /// the right frame.
    fn start_autoplay(&mut self, object: &str, elapsed_ms: u64, out: &mut Vec<Effect>) {
        // A media object whose state is `hidden` (the timeline eye) never autoplays.
        if self.object_state(object) == Some("hidden") {
            return;
        }
        if self.st.media_playback.contains_key(object) {
            return;
        }
        self.st.media_cut_seek.remove(object);
        self.st.video_ended_once.remove(object);
        // A start part-way through the clip (a long tick, a seek, or a
        // resumed clock) is a position the runtime knows even before the
        // host reports one; a natural end right after it uses it. A start
        // at the clip's beginning records nothing, so an end for a clip
        // that never started (a missing file) fires no cues.
        if elapsed_ms > 0
            && self.media_cues(object).is_some_and(|cues| !cues.is_empty())
            && let Some(ms) = self.media_start_position(object, elapsed_ms)
        {
            // The tick that crosses the start lands a frame or so past it: the times in that
            // gap were not skipped, and the first reported position fires them.
            let skipped = if self.seeking_timeline || elapsed_ms > LATE_START_MS {
                self.media_times_before(object, ms as f64)
            } else {
                Vec::new()
            };
            let progress = self.st.cue_progress.entry(object.to_owned()).or_default();
            progress.started_at_ms = Some(ms as f64);
            // Playback never crosses the watched times before its start.
            progress.fired.extend(skipped);
        }
        if self.object_is_lottie(object) {
            self.st.media_clocks.insert(object.to_owned(), elapsed_ms);
        }
        if self.st.player_paused {
            self.st
                .media_playback
                .insert(object.to_owned(), MediaPlaybackState::PausedByPlayer);
            self.hold_start_position(object, elapsed_ms);
            return;
        }
        let is_base = self
            .slide()
            .and_then(|s| s.object(object))
            .is_some_and(|(_, layer)| layer.is_none());
        if is_base && self.base_timeline_is_paused() {
            self.st
                .media_playback
                .insert(object.to_owned(), MediaPlaybackState::PausedByTimeline);
            self.hold_start_position(object, elapsed_ms);
            return;
        }
        if self
            .st
            .video_window
            .as_deref()
            .is_some_and(|open| open != object)
        {
            self.st
                .media_playback
                .insert(object.to_owned(), MediaPlaybackState::PausedByVideoWindow);
            self.hold_start_position(object, elapsed_ms);
            return;
        }
        self.st.media_pending_seek.remove(object);
        self.st.held_media_ends.remove(object);
        self.st
            .media_playback
            .insert(object.to_owned(), MediaPlaybackState::Playing);
        let auto_start_ms = self
            .slide()
            .and_then(|s| s.object(object))
            .map_or(0, |(obj, _)| obj.timing.start_ms);
        self.init_video_watch_fresh(
            object,
            VideoPassStart::Auto {
                start_ms: auto_start_ms,
            },
        );
        out.push(Effect::Media {
            object: object.to_owned(),
            op: MediaOp::Play,
        });
        // A trimmed or cut clip starts at its first kept position mapped
        // from the clip time already elapsed, not at file time 0; a long
        // tick also moves untrimmed audio and video to the elapsed time.
        if let Some(ms) = self.media_start_position(object, elapsed_ms) {
            out.push(Effect::MediaSeek {
                object: object.to_owned(),
                ms,
            });
        }
    }

    /// File time an audio or video object starts at when `elapsed_ms` of
    /// its run (clip time: slide clock minus `timing.start_ms`) is already
    /// behind. The position converts through the clip's map, so a long
    /// tick, a forward seek and a resumed layer clock all land on the
    /// same kept position a run of small ticks would reach. A plain
    /// trimmed clip keeps its old mapping exactly. `None` when it starts
    /// at file time 0 with no trim, or is not audio or video.
    fn media_start_position(&self, object: &str, elapsed_ms: u64) -> Option<u64> {
        let (obj, _) = self.slide()?.object(object)?;
        if !matches!(
            obj.kind,
            ObjectKind::Audio { .. } | ObjectKind::Video { .. }
        ) {
            return None;
        }
        let map = clip_map_of(obj, None);
        if map.is_plain() && map.is_normal_rate() {
            match media_trim(obj) {
                Some(trim) => {
                    let mut ms = trim.start_ms.saturating_add(elapsed_ms);
                    if let Some(end_ms) = trim.end_ms {
                        ms = ms.min(end_ms);
                    }
                    Some(ms)
                }
                None => (elapsed_ms > 0).then_some(elapsed_ms),
            }
        } else {
            let file_ms = file_at_clip_ms(&map, elapsed_ms);
            (file_ms > 0 || media_trim(obj).is_some()).then_some(file_ms)
        }
    }

    /// Remember where held media must begin when it is released.
    fn hold_start_position(&mut self, object: &str, elapsed_ms: u64) {
        match self.media_start_position(object, elapsed_ms) {
            Some(ms) => {
                self.st.media_pending_seek.insert(object.to_owned(), ms);
            }
            None => {
                self.st.media_pending_seek.remove(object);
            }
        }
    }

    /// The seek held media was waiting for, sent right after its `Play`.
    pub(super) fn release_pending_seek(&mut self, object: &str, out: &mut Vec<Effect>) {
        if let Some(ms) = self.st.media_pending_seek.remove(object) {
            out.push(Effect::MediaSeek {
                object: object.to_owned(),
                ms,
            });
        }
    }

    pub(super) fn autoplay(
        &mut self,
        objects: &[coursecraft_course::Object],
        at_ms: u32,
        duration: u32,
        out: &mut Vec<Effect>,
    ) {
        for o in objects {
            let auto = matches!(
                o.kind,
                ObjectKind::Audio { autoplay: true, .. }
                    | ObjectKind::Video {
                        autoplay: true,
                        new_window: false,
                        ..
                    }
                    | ObjectKind::Lottie { autoplay: true, .. }
            );
            if auto && o.timing.start_ms == at_ms && object_in_timing_window(o, at_ms, duration) {
                self.start_autoplay(&o.id, 0, out);
            }
        }
    }

    /// What `player_seek` and `seek_info` act on. See "Learner pause, resume and seek".
    pub(crate) fn seek_target(&self) -> SeekTarget {
        let Some(slide) = self.slide() else {
            return SeekTarget::Refused;
        };
        let visible: Vec<&str> = self.st.visible_layers.iter().map(String::as_str).collect();
        match Self::seek_target_in(slide, &visible) {
            crate::SeekTargetRef::Base => SeekTarget::Base,
            crate::SeekTargetRef::Layer(id) => SeekTarget::Layer(id.to_owned()),
            crate::SeekTargetRef::Refused => SeekTarget::Refused,
        }
    }

    /// Move the clock the seekbar targets, clamped to that timeline's duration.
    fn seek(
        &mut self,
        ms: u64,
        q: &mut Queue,
        out: &mut Vec<Effect>,
        trace: Option<&mut TraceSink<'_>>,
    ) {
        let Some(slide) = self.slides.get(self.st.slide).copied() else {
            return;
        };
        if self.is_reviewing() {
            return; // like `tick`, a frozen review slide ignores the clock silently
        }
        if self.seekbar_locked() {
            warn(out, "the seekbar is locked on this slide; seek refused");
            return;
        }
        match self.seek_target() {
            SeekTarget::Refused => {
                warn(out, "the slide timeline is held by a layer; seek refused");
            }
            SeekTarget::Layer(id) => {
                self.seek_layer(&id, ms, q, out, trace);
            }
            SeekTarget::Base => {
                if self.base_held_by_layer() {
                    warn(out, "the slide timeline is held by a layer; seek refused");
                    return;
                }
                self.seeking_timeline = true;
                self.seek_base(ms, slide, q, out, trace);
                self.seeking_timeline = false;
            }
        }
    }

    fn seek_base(
        &mut self,
        ms: u64,
        slide: &Slide,
        q: &mut Queue,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) {
        let duration = slide.duration_ms;
        let target = u32::try_from(ms).unwrap_or(u32::MAX).min(duration);
        let old = self.st.base.ms;
        let paused = self.st.base.paused;
        let epoch = self.st.epoch;
        if target > old {
            let tl = Timeline {
                duration,
                layer: None,
                objects: &slide.objects,
            };
            // A seek moves the clock even when an author pause holds it, but it
            // must not emit a resume or unfreeze the clock.
            let clock = Clock {
                ms: old,
                ended: false,
                paused: false,
            };
            let next =
                match self.advance(clock, target - old, &tl, true, q, out, trace.as_deref_mut()) {
                    AdvanceOutcome::Completed(next) => next,
                    AdvanceOutcome::Aborted => return,
                };
            self.st.base = next;
            if self.st.epoch == epoch && !self.st.exited {
                self.note_timeline_completed();
            }
        } else if target < old {
            self.st.base = Clock {
                ms: target,
                ended: target >= duration,
                paused,
            };
        }
        if self.st.epoch != epoch || self.st.exited {
            return; // a cue jumped to another slide; this seek belongs to the old one
        }
        self.clear_stale_marker(out);
        self.check_intersections(q);
        // Run the events the seek crossed first: a jump or exit among them ends this seek.
        self.process(q, out, trace);
        if self.st.epoch != epoch || self.st.exited {
            return;
        }
        self.seek_media(target, old, &slide.objects, duration, out);
    }

    fn seek_layer(
        &mut self,
        id: &str,
        ms: u64,
        q: &mut Queue,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) {
        let Some(slide) = self.slides.get(self.st.slide).copied() else {
            return;
        };
        let Some(layer) = slide.layer(id) else {
            return;
        };
        if !self.st.visible_layers.iter().any(|visible| visible == id) {
            return;
        }
        let duration = layer.duration_ms;
        let target = u32::try_from(ms).unwrap_or(u32::MAX).min(duration);
        let Some(clock) = self.st.layer_clocks.get(id).copied() else {
            return;
        };
        let old = clock.ms;
        let paused = clock.paused;
        let epoch = self.st.epoch;
        let next = if target > old {
            let tl = Timeline {
                duration,
                layer: Some(id),
                objects: &layer.objects,
            };
            match self.advance(
                Clock {
                    ms: old,
                    ended: false,
                    paused: false,
                },
                target - old,
                &tl,
                true,
                q,
                out,
                trace.as_deref_mut(),
            ) {
                AdvanceOutcome::Completed(moved) => moved,
                AdvanceOutcome::Aborted => return,
            }
        } else if target < old {
            Clock {
                ms: target,
                ended: target >= duration,
                paused,
            }
        } else {
            clock
        };
        if self.st.epoch != epoch || self.st.exited {
            return; // a cue jumped to another slide; this seek belongs to the old one
        }
        // A cue may have hidden the layer (including `hide_when_timeline_ends`).
        // Leaving it hidden is the same outcome as a hide during a base seek.
        if !self.st.visible_layers.iter().any(|visible| visible == id) {
            return;
        }
        self.st.layer_clocks.insert(id.to_owned(), next);
        self.clear_stale_marker(out);
        self.check_intersections(q);
        // Run the events the seek crossed first: a jump, exit or hide among them ends this seek.
        self.process(q, out, trace);
        if self.st.epoch != epoch
            || self.st.exited
            || !self.st.visible_layers.iter().any(|visible| visible == id)
        {
            return;
        }
        self.seek_media(target, old, &layer.objects, duration, out);
    }

    /// Reposition the timeline-driven media after a clock seek.
    fn seek_media(
        &mut self,
        position: u32,
        old: u32,
        objects: &[coursecraft_course::Object],
        duration: u32,
        out: &mut Vec<Effect>,
    ) {
        let player_paused = self.st.player_paused;
        // Any timeline seek of an object clears its removed-part skip
        // record, whatever started it playing (autoplay, a trigger, a
        // learner tap) and whether or not it has cues.
        for obj in objects {
            self.st.media_cut_seek.remove(&obj.id);
        }
        for obj in objects {
            // Only a clip the timeline plays follows its seek, and any video
            // with cues of its own.
            let follows = match &obj.kind {
                ObjectKind::Video {
                    cues,
                    autoplay,
                    new_window,
                    ..
                } => !cues.is_empty() || (*autoplay && !*new_window),
                ObjectKind::Audio { autoplay, .. } => *autoplay,
                _ => false,
            };
            if follows
                && self
                    .media_cues(&obj.id)
                    .is_some_and(|cues| !cues.is_empty())
            {
                // Slide clock to media position: clip time is the clock
                // minus the object's start, then the map gives file time.
                let map = clip_map_of(obj, None);
                let clip_elapsed = u64::from(position.saturating_sub(obj.timing.start_ms));
                let media_at = file_at_clip_ms(&map, clip_elapsed) as f64;
                self.st.media_cut_seek.remove(&obj.id);
                self.seek_cue_position(&obj.id, media_at);
                if self.st.media_playback.get(&obj.id) == Some(&MediaPlaybackState::PausedAtCue) {
                    self.st
                        .media_playback
                        .insert(obj.id.clone(), MediaPlaybackState::Paused);
                }
            }
        }
        for obj in objects {
            let autoplay = matches!(
                obj.kind,
                ObjectKind::Audio { autoplay: true, .. }
                    | ObjectKind::Video {
                        autoplay: true,
                        new_window: false,
                        ..
                    }
                    | ObjectKind::Lottie { autoplay: true, .. }
            );
            if !autoplay {
                continue;
            }
            let state = self.st.media_playback.get(&obj.id).copied();
            if state.is_none() && self.object_state(&obj.id) == Some("hidden") {
                continue;
            }
            if position >= old && state.is_none() {
                continue;
            }
            let is_lottie = matches!(obj.kind, ObjectKind::Lottie { .. });
            let start = obj.timing.start_ms;
            let end = obj.timing.end_ms.unwrap_or(duration);
            if state == Some(MediaPlaybackState::PausedAtCue) {
                self.st
                    .media_playback
                    .insert(obj.id.clone(), MediaPlaybackState::Paused);
                self.st.cue_held.remove(&obj.id);
            }
            if start > position || position >= end {
                self.st.held_media_ends.remove(&obj.id);
                self.st.video_ended_once.remove(&obj.id);
                if state.is_some() {
                    self.st.media_playback.remove(&obj.id);
                    self.st.media_clocks.remove(&obj.id);
                    self.st.media_pending_seek.remove(&obj.id);
                    out.push(Effect::Media {
                        object: obj.id.clone(),
                        op: MediaOp::Stop,
                    });
                }
                continue;
            }
            self.st.media_cut_seek.remove(&obj.id);
            let offset = u64::from(position - start);
            let trim = media_trim(obj);
            let map = clip_map_of(obj, None);
            let media_ms = file_at_clip_ms(&map, offset);
            // `start_autoplay` already emits (or holds) the mapped seek whenever
            // `media_start_position` returns `Some` (any trimmed clip, or any
            // audio/video starting past file time 0); untrimmed clips starting
            // at 0 and Lottie animations keep their seek here.
            let autoplay_seeks = !is_lottie && (trim.is_some() || media_ms > 0);
            match state {
                Some(_) => {
                    // The seek repositions the element, so a kept end (from
                    // an element already at its finish) no longer applies.
                    self.st.held_media_ends.remove(&obj.id);
                    out.push(Effect::MediaSeek {
                        object: obj.id.clone(),
                        ms: media_ms,
                    });
                }
                None if player_paused => {
                    self.st.video_ended_once.remove(&obj.id);
                    self.st
                        .media_playback
                        .insert(obj.id.clone(), MediaPlaybackState::PausedByPlayer);
                    out.push(Effect::MediaSeek {
                        object: obj.id.clone(),
                        ms: media_ms,
                    });
                }
                None => {
                    let before = out.len();
                    self.start_autoplay(&obj.id, offset, out);
                    // `start_autoplay` may already have sent the seek.
                    let seeked = out.get(before..).is_some_and(|new| {
                        new.iter().any(
                            |e| matches!(e, Effect::MediaSeek { object, .. } if *object == obj.id),
                        )
                    });
                    if !autoplay_seeks && !seeked {
                        out.push(Effect::MediaSeek {
                            object: obj.id.clone(),
                            ms: media_ms,
                        });
                    }
                }
            }
            if is_lottie {
                self.st.media_clocks.insert(obj.id.clone(), offset);
            }
        }
        // Any slide-timeline seek on a video updates its contiguous watch
        // frontier so scrubbing the slide seekbar forward never bypasses
        // `NextRequirement::VideosWatched`.
        let slide_id = self.slide().map(|s| s.id.clone());
        for obj in objects {
            if !matches!(obj.kind, ObjectKind::Video { .. }) {
                continue;
            }
            let tracked = self.st.media_playback.contains_key(&obj.id)
                || slide_id
                    .as_deref()
                    .and_then(|sid| self.st.video_watch_progress.get(sid))
                    .is_some_and(|m| m.contains_key(&obj.id));
            let past_start = position > obj.timing.start_ms;
            if tracked || past_start {
                let map = clip_map_of(obj, None);
                let clip_len = map.clip_length_ms().map(|len| len as f64);
                let clip_elapsed = u64::from(position.saturating_sub(obj.timing.start_ms)) as f64;
                self.record_video_watch_seek(&obj.id, clip_elapsed, clip_len);
            }
        }
    }

    fn advance_video_watch_wall(&mut self, wall_ms: u32) {
        if wall_ms == 0 || self.st.reviewing_from.is_some() {
            return;
        }
        let speed = f64::from(self.speed());
        let Some(slide_id) = self.slide().map(|s| s.id.as_str()) else {
            return;
        };
        let Some(progress) = self.st.video_watch_progress.get_mut(slide_id) else {
            return;
        };
        let dt = f64::from(wall_ms);
        for (id, state) in &self.st.media_playback {
            if *state == MediaPlaybackState::Playing
                && let Some(entry) = progress.get_mut(id)
            {
                entry.wall_since_report_ms += dt;
                entry.max_speed_since_report = entry.max_speed_since_report.max(speed);
            }
        }
    }

    pub(crate) fn reset_slide_video_watch_wall(&mut self) {
        let speed = f64::from(self.speed());
        let Some(slide_id) = self.slide().map(|s| s.id.as_str()) else {
            return;
        };
        if let Some(progress) = self.st.video_watch_progress.get_mut(slide_id) {
            for entry in progress.values_mut() {
                entry.wall_since_report_ms = 0.0;
                entry.max_speed_since_report = speed;
            }
        }
    }

    pub(crate) fn clear_slide_video_first_clickable(&mut self, slide_id: &str) {
        if let Some(progress) = self.st.video_watch_progress.get_mut(slide_id) {
            for entry in progress.values_mut() {
                entry.first_clickable_ms = None;
            }
        }
    }

    fn reset_video_watch_wall(&mut self, object: &str) {
        let speed = f64::from(self.speed());
        let Some(slide_id) = self.slide().map(|s| s.id.as_str()) else {
            return;
        };
        if let Some(entry) = self
            .st
            .video_watch_progress
            .get_mut(slide_id)
            .and_then(|m| m.get_mut(object))
        {
            entry.wall_since_report_ms = 0.0;
            entry.max_speed_since_report = speed;
        }
    }

    fn object_clock_ms(&self, object: &str) -> u32 {
        let layer = self
            .slide()
            .and_then(|s| s.object(object))
            .and_then(|(_, l)| l);
        match layer {
            None => self.st.base.ms,
            Some(lid) => self.st.layer_clocks.get(lid).map_or(0, |c| c.ms),
        }
    }

    fn init_video_watch_fresh(&mut self, object: &str, start: VideoPassStart) {
        let Some((slide_id, obj_start_ms)) = self.slide().and_then(|s| {
            let (obj, _) = s.object(object)?;
            matches!(obj.kind, ObjectKind::Video { .. })
                .then(|| (s.id.clone(), obj.timing.start_ms))
        }) else {
            return;
        };
        let clock_ms = self.object_clock_ms(object);
        let speed = f64::from(self.speed());
        let entry = self
            .st
            .video_watch_progress
            .entry(slide_id)
            .or_default()
            .entry(object.to_owned())
            .or_insert_with(|| new_video_watch_progress(speed));
        entry.at_frontier = true;
        entry.last_clip_ms = None;
        entry.wall_since_report_ms = 0.0;
        entry.budget_ms = 0.0;
        entry.max_speed_since_report = speed;
        entry.pass_start_timeline_ms = match start {
            VideoPassStart::Auto { start_ms } => Some(start_ms),
            VideoPassStart::Manual => {
                let first = entry
                    .first_clickable_ms
                    .map_or(obj_start_ms, |ms| ms.max(obj_start_ms));
                (clock_ms <= first.saturating_add(VIDEO_EARLY_CLICK_MS)).then_some(clock_ms)
            }
        };
    }

    fn record_video_watch_seek(
        &mut self,
        object: &str,
        target_clip_ms: f64,
        clip_len_ms: Option<f64>,
    ) {
        let Some(slide_id) = self.slide().map(|s| s.id.clone()) else {
            return;
        };
        let speed = f64::from(self.speed());
        let entry = self
            .st
            .video_watch_progress
            .entry(slide_id)
            .or_default()
            .entry(object.to_owned())
            .or_insert_with(|| new_video_watch_progress(speed));
        if let Some(len) = clip_len_ms {
            entry.known_clip_len_ms = Some(len);
        }
        if target_clip_ms.is_finite() && target_clip_ms >= 0.0 {
            entry.at_frontier = target_clip_ms <= entry.furthest_clip_ms + VIDEO_FRONTIER_SLOP_MS;
            entry.last_clip_ms = Some(target_clip_ms);
        }
        // A seek never moves `furthest_clip_ms` and never adds budget.
        entry.wall_since_report_ms = 0.0;
        entry.budget_ms = 0.0;
        entry.max_speed_since_report = speed;
    }

    fn record_video_watch_time(
        &mut self,
        object: &str,
        at_ms: f64,
        map: &ClipMap,
        since_ms: Option<u64>,
    ) {
        let Some(slide_id) = self.slide().map(|s| s.id.clone()) else {
            return;
        };
        let clip_len = map.clip_length_ms().map(|len| len as f64);
        let clip_ms = match map.file_to_clip_f64(at_ms) {
            Some(c) => c,
            None => {
                if map
                    .effective_end_ms()
                    .is_some_and(|end| at_ms >= end as f64)
                {
                    let Some(len) = clip_len else {
                        return;
                    };
                    len
                } else {
                    // Inside a removed cut or before trim start; do not break frontier.
                    return;
                }
            }
        };
        let raw_speed = f64::from(self.speed());
        let entry = self
            .st
            .video_watch_progress
            .entry(slide_id.clone())
            .or_default()
            .entry(object.to_owned())
            .or_insert_with(|| new_video_watch_progress(raw_speed));
        if let Some(len) = clip_len {
            entry.known_clip_len_ms = Some(len);
        }
        let speed = entry.max_speed_since_report.max(raw_speed);
        let elapsed_ms = since_ms
            .map_or(entry.wall_since_report_ms, |s| {
                entry.wall_since_report_ms.max(s as f64)
            })
            .max(0.0);
        let earned = if elapsed_ms.is_finite() && speed.is_finite() {
            elapsed_ms * speed * VIDEO_WALL_MARGIN_FACTOR
        } else {
            0.0
        };
        let unused_cap = earned.max(VIDEO_QUANTIZE_CAP_MS * speed.max(1.0));
        if clip_ms <= entry.furthest_clip_ms {
            entry.at_frontier = true;
            entry.budget_ms = (entry.budget_ms + earned).min(unused_cap);
        } else if entry.at_frontier {
            let delta = clip_ms - entry.furthest_clip_ms;
            let mut total_earned = entry.budget_ms + earned;
            if delta <= total_earned + entry.slack_left_ms {
                if delta <= total_earned {
                    total_earned -= delta;
                } else {
                    let from_slack = delta - total_earned;
                    total_earned = 0.0;
                    entry.slack_left_ms = (entry.slack_left_ms - from_slack).max(0.0);
                }
                entry.furthest_clip_ms = clip_ms;
                entry.budget_ms = total_earned.min(unused_cap);
            } else {
                entry.at_frontier = false;
                entry.budget_ms = 0.0;
            }
        } else {
            entry.budget_ms = 0.0;
        }
        entry.last_clip_ms = Some(clip_ms);
        entry.wall_since_report_ms = 0.0;
        entry.max_speed_since_report = raw_speed;
        let watched = entry
            .known_clip_len_ms
            .is_some_and(|len| is_clip_watched_at_furthest(entry.furthest_clip_ms, len));
        if watched {
            self.st
                .videos_watched
                .entry(slide_id)
                .or_default()
                .insert(object.to_owned());
        }
    }

    fn record_video_watch_ended(&mut self, object: &str, duration_ms: Option<u64>) {
        let Some((slide_id, clip_len)) = self.slide().and_then(|s| {
            let (obj, _) = s.object(object)?;
            matches!(obj.kind, ObjectKind::Video { .. }).then(|| {
                let len = duration_ms.and_then(|_| clip_map_of(obj, duration_ms).clip_length_ms());
                (s.id.clone(), len.map(|l| l as f64))
            })
        }) else {
            return;
        };
        let raw_speed = f64::from(self.speed());
        let watched = self
            .st
            .video_watch_progress
            .get_mut(&slide_id)
            .and_then(|m| m.get_mut(object))
            .is_some_and(|entry| {
                if let Some(len) = clip_len {
                    entry.known_clip_len_ms = Some(len);
                }
                entry.wall_since_report_ms = 0.0;
                entry.max_speed_since_report = raw_speed;
                // Natural EOF while at the frontier marks the video watched,
                // regardless of stated duration or trim end. A jump straight to
                // the end cleared `at_frontier` and is rejected here.
                entry.at_frontier
            });
        if watched {
            self.st
                .videos_watched
                .entry(slide_id)
                .or_default()
                .insert(object.to_owned());
        }
    }

    fn record_video_watch_window_ended(&mut self, obj: &coursecraft_course::Object, end_ms: u32) {
        if self.next_rule() != coursecraft_course::NextRequirement::VideosWatched {
            return;
        }
        let Some(slide_id) = self.slide().map(|s| s.id.clone()) else {
            return;
        };
        let window_ms = f64::from(end_ms.saturating_sub(obj.timing.start_ms));
        if window_ms <= 0.0 {
            return;
        }
        let watched = self
            .st
            .video_watch_progress
            .get_mut(&slide_id)
            .and_then(|m| m.get_mut(&obj.id))
            .is_some_and(|entry| {
                let pass_start = entry.pass_start_timeline_ms.take();
                let required_window_ms = match pass_start {
                    Some(start_ms) if start_ms < end_ms => {
                        f64::from(end_ms.saturating_sub(start_ms))
                    }
                    Some(_) => return false,
                    None => window_ms,
                };
                let playable_len = entry
                    .known_clip_len_ms
                    .or_else(|| clip_map_of(obj, None).clip_length_ms().map(|l| l as f64))
                    .map_or(required_window_ms, |clip_len| {
                        clip_len.min(required_window_ms)
                    });
                is_clip_watched_at_furthest(entry.furthest_clip_ms, playable_len)
            });
        if watched {
            self.st
                .videos_watched
                .entry(slide_id)
                .or_default()
                .insert(obj.id.clone());
        }
    }

    /// Distinct `timeline_reaches` points for one timeline, ascending.
    fn fill_reach_points(&self, layer: Option<&str>, out: &mut Vec<(u32, Option<&'c str>)>) {
        out.clear();
        let Some(slide) = self.slide() else {
            return;
        };
        let cues: &[coursecraft_course::SlideCue] = match layer {
            Some(lid) => slide.layer(lid).map_or(&[], |l| l.cue_points.as_slice()),
            None => slide.cue_points.as_slice(),
        };
        for t in slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        {
            if t.disabled {
                continue;
            }
            if let Event::TimelineReaches { ms, layer: l, cue } = &t.when
                && l.as_deref() == layer
            {
                match cue {
                    Some(cue_id) => {
                        if let Some(c) = cues.iter().find(|c| c.id == *cue_id) {
                            out.push((c.at_ms, Some(cue_id.as_str())));
                        }
                    }
                    None => out.push((*ms, None)),
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

fn compare(cur: &Value, op: CmpOp, rhs: &Value) -> bool {
    match (cur, rhs) {
        (Value::Number(a), Value::Number(b)) => match op {
            CmpOp::Eq => a == b,
            CmpOp::Ne => a != b,
            CmpOp::Lt => a < b,
            CmpOp::Le => a <= b,
            CmpOp::Gt => a > b,
            CmpOp::Ge => a >= b,
            CmpOp::Contains
            | CmpOp::EqIgnoreCase
            | CmpOp::ContainsIgnoreCase
            | CmpOp::StartsWith
            | CmpOp::StartsWithIgnoreCase
            | CmpOp::EndsWith
            | CmpOp::EndsWithIgnoreCase
            | CmpOp::IsEmpty => false,
        },
        (Value::Text(a), Value::Text(b)) => match op {
            CmpOp::Eq => a == b,
            CmpOp::Ne => a != b,
            CmpOp::Contains => a.contains(b.as_str()),
            CmpOp::EqIgnoreCase => a.to_lowercase() == b.to_lowercase(),
            CmpOp::ContainsIgnoreCase => a.to_lowercase().contains(&b.to_lowercase()),
            CmpOp::StartsWith => a.starts_with(b.as_str()),
            CmpOp::StartsWithIgnoreCase => a.to_lowercase().starts_with(&b.to_lowercase()),
            CmpOp::EndsWith => a.ends_with(b.as_str()),
            CmpOp::EndsWithIgnoreCase => a.to_lowercase().ends_with(&b.to_lowercase()),
            CmpOp::IsEmpty => a.is_empty(),
            _ => false,
        },
        (Value::Bool(a), Value::Bool(b)) => match op {
            CmpOp::Eq => a == b,
            CmpOp::Ne => a != b,
            _ => false,
        },
        _ => false,
    }
}
