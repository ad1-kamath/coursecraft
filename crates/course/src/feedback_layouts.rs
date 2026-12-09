//! Course-wide feedback layouts: the design every newly generated feedback layer starts
//! from. The layouts live on one hidden slide, [`Course::feedback_layouts`], with one
//! layer per [`FeedbackKind`]. The slide is never played, published or listed; it exists
//! so the ordinary object and layer commands can edit it.

use crate::{Course, Layer, Slide};

/// The id of the hidden slide that holds the feedback layouts.
pub const FEEDBACK_LAYOUTS_ID: &str = "feedback_layouts";

/// The three kinds of feedback layer a question points at.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    /// Shown after a correct answer (`Question.correct_layer`).
    Correct,
    /// Shown after a wrong answer (`Question.incorrect_layer`).
    Incorrect,
    /// Shown after a wrong answer with attempts left (`Question.try_again_layer`).
    TryAgain,
}

impl FeedbackKind {
    /// Every kind, in the order the layouts slide keeps its layers.
    pub const ALL: [FeedbackKind; 3] = [
        FeedbackKind::Correct,
        FeedbackKind::Incorrect,
        FeedbackKind::TryAgain,
    ];

    /// The id of this kind's layer on the layouts slide (also the serde name).
    #[must_use]
    pub fn layer_id(self) -> &'static str {
        match self {
            FeedbackKind::Correct => "correct",
            FeedbackKind::Incorrect => "incorrect",
            FeedbackKind::TryAgain => "try_again",
        }
    }

    /// The kind whose layer id on the layouts slide is `id`.
    #[must_use]
    pub fn from_layer_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.layer_id() == id)
    }

    /// The name a generated layer of this kind gets on a question slide.
    #[must_use]
    pub fn generated_name(self) -> &'static str {
        match self {
            FeedbackKind::Correct => "Correct",
            FeedbackKind::Incorrect => "Incorrect",
            FeedbackKind::TryAgain => "Try Again",
        }
    }
}

impl Course {
    /// The layout layer for `kind`, when the course has feedback layouts and the layer
    /// is still there.
    #[must_use]
    pub fn feedback_layout(&self, kind: FeedbackKind) -> Option<&Layer> {
        self.feedback_layouts
            .as_ref()?
            .layers
            .iter()
            .find(|layer| layer.id == kind.layer_id())
    }

    /// Whether `slide` is the hidden feedback layouts slide.
    #[must_use]
    pub fn is_feedback_layouts(&self, id: &str) -> bool {
        self.feedback_layouts
            .as_ref()
            .is_some_and(|slide| slide.id == id)
    }

    /// The id of the layer a question slide points at for `kind`.
    #[must_use]
    pub fn feedback_layer_id(slide: &Slide, kind: FeedbackKind) -> Option<&str> {
        let question = slide.question.as_ref()?;
        match kind {
            FeedbackKind::Correct => question.correct_layer.as_deref(),
            FeedbackKind::Incorrect => question.incorrect_layer.as_deref(),
            FeedbackKind::TryAgain => question.try_again_layer.as_deref(),
        }
    }
}
