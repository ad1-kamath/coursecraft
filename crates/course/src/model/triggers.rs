//! Triggers, events, actions, and conditions.

use serde::{Deserialize, Serialize};

use super::types::{Value, is_false, yes};

// ---------------------------------------------------------------- triggers

/// "Do `action` when `when` happens, if `condition` holds."
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub action: Action,
    pub when: Event,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
    /// Never fires and never evaluates its condition. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
}

impl Trigger {
    /// Return a copy of this trigger with references to `from` rewritten to `to`.
    /// References to any other object id are left untouched.
    #[must_use]
    pub fn rebind_object(&self, from: &str, to: &str) -> Self {
        let mut copy = self.clone();
        if from == to {
            return copy;
        }
        let mut map = std::collections::BTreeMap::new();
        map.insert(from.to_owned(), to.to_owned());
        crate::model::masters_play::rename_trigger_refs(&mut copy, &map);
        copy
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    /// A timeline starts. `layer: None` = the slide's base timeline.
    TimelineStarts {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<String>,
    },
    TimelineEnds {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<String>,
    },
    TimelineReaches {
        #[serde(default)]
        ms: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cue: Option<String>,
    },
    Click {
        object: String,
    },
    /// Two clicks on the same object within 500 ms and 8 px.
    DoubleClick {
        object: String,
    },
    /// A click anywhere on the slide outside this object (or its group children) while visible.
    ClickOutside {
        object: String,
    },
    HoverStart {
        object: String,
        /// Restore any object state changed by this trigger when hover ends,
        /// unless something else changed that object's state in the meantime.
        #[serde(default, skip_serializing_if = "is_false")]
        restore_on_end: bool,
    },
    HoverEnd {
        object: String,
    },
    VariableChanges {
        variable: String,
    },
    /// An object's state changes; `to: None` = any change.
    StateChanges {
        object: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
    },
    MediaEnds {
        object: String,
    },
    /// Playback crossed a video object's cue point going forward.
    CueReached {
        object: String,
        cue: String,
    },
    KeyPressed {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        object: Option<String>,
    },
    /// The learner dropped a draggable object on a target.
    DroppedOn {
        object: String,
        target: String,
    },
    /// Two objects' frames overlap.
    ObjectsIntersect {
        a: String,
        b: String,
    },
    /// Two objects' frames stop overlapping.
    ObjectsStopIntersecting {
        a: String,
        b: String,
    },
    /// The learner presses Submit on a question slide.
    Submit,
    /// The learner selects one of the slide question's choices (multiple choice,
    /// multiple response, true/false, Likert). `choice: None` = any choice.
    /// Clearing a choice does not fire it.
    ChoiceSelected {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        choice: Option<String>,
    },
    /// An object's entrance animation or motion path finishes.
    AnimationCompletes {
        object: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    /// A marker's label opened.
    MarkerOpened {
        object: String,
    },
    /// A marker's label closed.
    MarkerClosed {
        object: String,
    },
    /// A timer's countdown reached zero.
    TimerEnds {
        timer: String,
    },
}

impl Event {
    /// The primary object (or timer) id this event is bound to, if any.
    #[must_use]
    pub fn subject_object(&self) -> Option<&str> {
        match self {
            Self::Click { object }
            | Self::DoubleClick { object }
            | Self::ClickOutside { object }
            | Self::HoverStart { object, .. }
            | Self::HoverEnd { object }
            | Self::StateChanges { object, .. }
            | Self::MediaEnds { object }
            | Self::CueReached { object, .. }
            | Self::DroppedOn { object, .. }
            | Self::ObjectsIntersect { a: object, .. }
            | Self::ObjectsStopIntersecting { a: object, .. }
            | Self::AnimationCompletes { object, .. }
            | Self::MarkerOpened { object }
            | Self::MarkerClosed { object }
            | Self::TimerEnds { timer: object } => Some(object.as_str()),
            Self::KeyPressed { object, .. } => object.as_deref(),
            Self::TimelineStarts { .. }
            | Self::TimelineEnds { .. }
            | Self::TimelineReaches { .. }
            | Self::VariableChanges { .. }
            | Self::Submit
            | Self::ChoiceSelected { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    JumpToSlide {
        target: SlideTarget,
    },
    ShowLayer {
        layer: String,
    },
    /// `layer: None` = the layer that owns this trigger.
    HideLayer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<String>,
    },
    ChangeState {
        object: String,
        state: String,
    },
    SetVariable {
        variable: String,
        #[serde(default)]
        op: VarOp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<ValueSource>,
    },
    PlayMedia {
        object: String,
    },
    PauseMedia {
        object: String,
    },
    ToggleMedia {
        object: String,
    },
    StopMedia {
        object: String,
    },
    MoveOnPath {
        object: String,
        path: String,
    },
    /// Glide `object` back to its resting place before any motion path on this slide
    /// visit moved it (`duration_ms == 0` jumps immediately), stopping any running path
    /// and clearing finished marks so `stay` paths on it can run again.
    MoveToStart {
        object: String,
        #[serde(default = "super::objects::d500")]
        duration_ms: u32,
        #[serde(default)]
        easing: super::objects::Easing,
    },
    /// Play an emphasis effect on an object now, from rest, on the object's
    /// timeline clock. `emphasis.start_ms` is ignored.
    Emphasize {
        object: String,
        emphasis: super::objects::Emphasis,
    },
    /// Pause a timeline: the trigger owner's (its layer, or the base slide) unless
    /// `timeline` names another one on the same slide.
    PauseTimeline {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeline: Option<TimelineTarget>,
    },
    /// Resume a timeline, chosen as for [`Action::PauseTimeline { timeline: None }`].
    ResumeTimeline {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeline: Option<TimelineTarget>,
    },
    /// Grade the current slide's question.
    SubmitQuestion,
    /// Compute the quiz score and report pass/fail.
    SubmitResults,
    /// Clear all graded answers and start the quiz again.
    RetryQuiz,
    /// Walk the answered questions with the learner's answers restored.
    ReviewQuiz,
    /// Leave answer review and return to where review started.
    ExitReview,
    /// Ask the host to print the current slide.
    PrintSlide,
    CompleteCourse {
        status: CompletionStatus,
    },
    ExitCourse,
    /// Start the course again from its start slide with fresh progress, as a new launch
    /// with the same draw would.
    RestartCourse,
    OpenUrl {
        url: String,
    },
    /// Run code in the published web player. Other hosts ignore it.
    #[serde(rename = "run_javascript")]
    RunJavaScript {
        code: String,
    },
    /// Show `slide` over the current slide in a lightbox.
    LightboxSlide {
        slide: String,
    },
    /// Close the open lightbox, if there is one.
    CloseLightbox,
    /// Start a timer's countdown (no effect on an ended timer).
    StartTimer {
        timer: String,
    },
    /// Pause a timer's countdown, keeping its remaining time.
    PauseTimer {
        timer: String,
    },
    /// Return a timer to its full duration, stopped.
    ResetTimer {
        timer: String,
    },
}

/// Most bytes a `run_javascript` action may carry (64 KiB).
pub const MAX_JAVASCRIPT_BYTES: usize = 64 * 1024;

/// The timeline a `pause_timeline` or `resume_timeline` action names: `"slide"` for the
/// base slide's, or `{"layer": id}` for a layer's on the same slide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineTarget {
    /// The base slide's timeline, also from a trigger on a layer.
    Slide,
    /// A layer's timeline, by id.
    Layer(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideTarget {
    Next,
    Previous,
    LastVisited,
    Id(String),
    Scene(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VarOp {
    #[default]
    Assign,
    Add,
    Subtract,
    Multiply,
    Divide,
    /// Flip a boolean; `value` is ignored.
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompletionStatus {
    Passed,
    Failed,
    Completed,
    Incomplete,
}

/// Right-hand side of a `set_variable` action or `compare` condition: either a
/// literal [`Value`] or a reference to another variable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ValueSource {
    Constant(Value),
    Variable {
        variable: String,
    },
    /// A whole number picked at random between `min` and `max` (both included)
    /// each time the action runs. Only for `set_variable` on a number variable.
    Random {
        random: RandomRange,
    },
}

/// Bounds of a [`ValueSource::Random`] value. Both ends are rounded to whole
/// numbers and included; a reversed range is read the other way round.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RandomRange {
    pub min: f64,
    pub max: f64,
}

/// Largest absolute bound a random range may have (2^53, the last whole number an
/// `f64` holds exactly).
pub const RANDOM_BOUND_LIMIT: f64 = 9_007_199_254_740_992.0;

impl RandomRange {
    /// The whole-number bounds `(low, high)` with `low <= high`, or `None` when a
    /// bound is not finite or beyond [`RANDOM_BOUND_LIMIT`].
    #[must_use]
    pub fn whole_bounds(&self) -> Option<(i64, i64)> {
        let ok = |n: f64| n.is_finite() && n.abs() <= RANDOM_BOUND_LIMIT;
        if !ok(self.min) || !ok(self.max) {
            return None;
        }
        #[allow(clippy::cast_possible_truncation)]
        let (a, b) = (self.min.round() as i64, self.max.round() as i64);
        Some((a.min(b), a.max(b)))
    }

    /// `random 1–20`, for maps and reports.
    #[must_use]
    pub fn describe(&self) -> String {
        self.whole_bounds().map_or_else(
            || "random (invalid range)".to_owned(),
            |(lo, hi)| format!("random {lo}–{hi}"),
        )
    }
}

impl ValueSource {
    #[must_use]
    pub fn as_constant(&self) -> Option<&Value> {
        match self {
            Self::Constant(v) => Some(v),
            Self::Variable { .. } | Self::Random { .. } => None,
        }
    }

    #[must_use]
    pub fn as_variable(&self) -> Option<&str> {
        match self {
            Self::Constant(_) | Self::Random { .. } => None,
            Self::Variable { variable } => Some(variable.as_str()),
        }
    }
}

impl From<Value> for ValueSource {
    fn from(v: Value) -> Self {
        Self::Constant(v)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
    Compare {
        variable: String,
        op: CmpOp,
        value: ValueSource,
    },
    ObjectState {
        object: String,
        state: String,
        /// `false` = "is not in state".
        #[serde(default = "yes")]
        is: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// Text contains (case-sensitive).
    Contains,
    /// Text equals (case-insensitive).
    EqIgnoreCase,
    /// Text contains (case-insensitive).
    ContainsIgnoreCase,
}
