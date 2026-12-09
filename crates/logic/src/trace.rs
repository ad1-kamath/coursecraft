//! Observe-only execution tracing for [`crate::Player`].
//!
//! Tracing is opt-in via [`crate::Player::handle_traced`]. Normal
//! [`crate::Player::handle`] never allocates or populates any trace data.

use serde::Serialize;

use crate::Input;

/// Maximum number of [`TraceEntry`] records captured from a single input.
pub const MAX_TRACE_ENTRIES_PER_INPUT: usize = 256;

/// Collected trace entries for one or more inputs.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Trace {
    pub entries: Vec<TraceEntry>,
    pub truncated: bool,
}

impl Trace {
    /// Create an empty trace.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear all recorded entries and reset the truncation flag.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.truncated = false;
    }

    /// Whether no entries have been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Append an entry unless [`MAX_TRACE_ENTRIES_PER_INPUT`] has been reached.
    pub fn push_capped(&mut self, entry: TraceEntry) {
        if self.entries.len() >= MAX_TRACE_ENTRIES_PER_INPUT {
            self.truncated = true;
            return;
        }
        self.entries.push(entry);
    }
}

/// One traced step produced while handling an [`Input`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraceEntry {
    pub slide_id: String,
    pub input: Input,
    pub outcome: TraceOutcome,
}

/// What happened for one traced step.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum TraceOutcome {
    InputBlocked {
        target: Option<String>,
        reason: BlockReason,
    },
    EventProcessed {
        event: coursecraft_course::Event,
        triggers: Vec<TriggerTrace>,
    },
}

/// Why an input was blocked before triggers ran, or why a click had no triggers.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum BlockReason {
    CourseExited,
    NotStarted,
    AlreadyStarted,
    ObjectMissing {
        object: String,
    },
    ObjectHidden {
        object: String,
    },
    TimingWindowNotStarted {
        object: String,
        clock_ms: u32,
        start_ms: u32,
    },
    TimingWindowPassed {
        object: String,
        clock_ms: u32,
        end_ms: u32,
    },
    LayerNotVisible {
        object: String,
        layer: String,
    },
    BaseHiddenByLayer {
        object: String,
    },
    ObjectDisabled {
        object: String,
    },
    ModalLayerBlocked {
        object: String,
        blocking_layer: String,
    },
    KeyTakenByControl {
        key: String,
        object: String,
    },
    NoTriggers {
        object: String,
    },
    NextLocked,
    NavDisabled,
    MenuDisabled,
    LightboxBlocksNav,
    SwipeDisabled,
}

/// Execution record for a single trigger that matched an event.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TriggerTrace {
    pub slide_id: String,
    pub layer_id: Option<String>,
    pub trigger_index: usize,
    pub status: TriggerStatus,
}

/// Whether a matching trigger ran or was skipped.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TriggerStatus {
    Ran {
        action: coursecraft_course::Action,
        effects_emitted: usize,
    },
    Skipped(SkipReason),
}

/// Why a matching trigger did not run.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "skip_reason", rename_all = "snake_case")]
pub enum SkipReason {
    Disabled,
    ConditionFalse {
        detail: String,
    },
    NeverReached {
        stopped_by_trigger_index: usize,
        stopped_by_layer: Option<String>,
    },
    ObjectStateSuppresses {
        object: String,
        state: String,
    },
}
