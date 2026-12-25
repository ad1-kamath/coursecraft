//! Course-level types, settings, variables, and slide/layer structure.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::objects::{
    Animation, Autofit, Direction, Effect3d, Emphasis, FillStyle, Glow, InOut, Object, ObjectKind,
    Orientation, Outline, Reflection, RevealShape, Shadow, d500, default_opacity, half_volume,
    is_default_opacity, is_half_volume, is_normal_state, normal_state,
};
use super::questions::Question;
use super::theme::{
    Color, NamedTextStyle, TextStyle, Theme, deserialize_weight, effective_weight, is_default_theme,
};
use super::triggers::Trigger;

/// Version of the `course.json` schema this build reads and writes.
pub const SCHEMA_VERSION: u32 = 1;

/// Every learner-facing string the player paints itself, with its English
/// default. A course can override any of them in [`Course::strings`].
///
/// Placeholders use `{name}` and are filled with [`fill`]. The keys are stable
/// because XLIFF unit ids are `chrome/{key}`.
pub const CHROME_STRINGS: &[(&str, &str)] = &[
    ("play", "Play"),
    ("pause", "Pause"),
    ("replaySlide", "Replay slide"),
    ("mute", "Mute"),
    ("unmute", "Unmute"),
    ("slidePosition", "Slide position"),
    ("volume", "Volume"),
    ("playTooltip", "Play (Space)"),
    ("pauseTooltip", "Pause (Space)"),
    ("captionsTooltip", "Captions on/off (C)"),
    ("outlineTooltip", "Outline (M)"),
    ("previousTooltip", "Previous (←)"),
    ("nextTooltip", "Next (→)"),
    ("nextLockedTooltip", "Complete this slide to continue"),
    ("submit", "Submit"),
    ("submitTooltip", "Submit your answer"),
    ("locked", "locked"),
    ("playbackSpeed", "Playback speed"),
    ("speedValue", "{n} times"),
    ("fullScreen", "Full screen"),
    ("exitFullScreen", "Exit full screen"),
    ("tabMenu", "Menu"),
    ("tabResources", "Resources"),
    ("tabGlossary", "Glossary"),
    ("tabTranscript", "Transcript"),
    ("glossarySearch", "Search the glossary"),
    ("transcriptEmpty", "This slide has no transcript."),
    ("closeOutlineTooltip", "Close outline (Esc)"),
    ("courseComplete", "Course complete"),
    ("closeWindow", "You can close this window."),
    ("loading", "Loading"),
    ("startCourse", "Play"),
    ("fillInPlaceholder", "Type your answer"),
    ("choosePlaceholder", "Choose…"),
    ("captions", "Captions on/off"),
    ("captionStyle", "Caption text size"),
    ("captionSize", "Caption size"),
    ("captionSizeSmall", "Small"),
    ("captionSizeMedium", "Medium"),
    ("captionSizeLarge", "Large"),
    ("captionSizeExtraLarge", "Extra large"),
    ("captionBackground", "Caption background"),
    ("captionBackgroundAuthor", "Course default"),
    ("captionBackgroundSolid", "Solid"),
    ("captionBackgroundNone", "None"),
    ("courseOutline", "Course outline"),
    ("previousSlide", "Previous slide"),
    ("nextSlide", "Next slide"),
    ("closeOutline", "Close outline"),
    ("closeLightbox", "Close lightbox"),
    ("lightbox", "Lightbox"),
    ("closeZoom", "Close picture"),
    ("zoomedPicture", "Enlarged picture"),
    ("closeVideoWindow", "Close video"),
    ("videoWindow", "Video window"),
    ("videoControls", "Video controls"),
    ("videoPlay", "Play video"),
    ("videoPause", "Pause video"),
    ("videoPosition", "Video position"),
    ("videoMute", "Mute video"),
    ("videoUnmute", "Unmute video"),
    ("placeMarker", "Place a marker on the image"),
    ("placeMarkerHint", "Use the arrow keys, then press Enter."),
    ("markersPlaced", "{n} placed"),
    ("markerLimit", "You can mark {n} areas. Uncheck one first."),
    (
        "dragHint",
        "Press Space to pick up, arrows to choose a target, Space to drop.",
    ),
    (
        "sequenceMove",
        "Move \"{text}\" {direction}, position {n} of {m}",
    ),
    ("directionUp", "up"),
    ("directionDown", "down"),
    ("dragOnTarget", "{label}, on {target}"),
    ("pickedUp", "Picked up {item}"),
    ("wordBankBlankEmpty", "Blank {n}, empty"),
    ("wordBankBlankContains", "Blank {n}, contains {word}"),
    ("itemOver", "{item} over {target}"),
    ("itemDropped", "{item} dropped on {target}"),
    ("itemReturned", "{item} went back"),
    ("slideAnnouncement", "Slide {n} of {m}: {title}"),
    ("answerRequired", "Please answer the question"),
    ("answerCorrect", "Correct"),
    ("answerIncorrect", "Incorrect"),
    ("answerTryAgain", "Incorrect. Try again."),
    (
        "reportingLost",
        "Your progress isn't being saved. To keep your results, close this and reopen the course from your LMS.",
    ),
    (
        "trackingOff",
        "Progress is not being recorded. You can keep going, but your results will not be saved.",
    ),
    (
        "reloadToRecord",
        "This page was restored after its session ended, so progress is not being recorded. Reload the page to keep going.",
    ),
    (
        "playerError",
        "Something went wrong with this course. Reload the page to try again.",
    ),
    ("reloadPage", "Reload"),
    ("mediaBlocked", "Your browser blocked automatic playback."),
    ("mediaTapToPlay", "Tap to play"),
    (
        "mediaLoadFailed",
        "This audio or video could not be loaded.",
    ),
    ("mediaRetry", "Retry"),
    ("dismissNotice", "Dismiss"),
    ("reviewing", "Reviewing answers"),
    ("reviewQuestion", "Question {n} of {total}"),
    ("reviewCorrect", "Correct"),
    ("reviewIncorrect", "Incorrect"),
    ("reviewPoints", "{points} of {max} points"),
    ("correctAnswer", "Correct answer: {answer}"),
    ("exitReview", "Exit review"),
    ("markCorrect", "Correct"),
    ("markIncorrect", "Incorrect"),
    ("markMissed", "Correct answer"),
    ("printBlocked", "Allow pop-ups to print this page."),
    ("printTitle", "Certificate"),
    ("startOver", "Start over"),
    ("video", "Video"),
    ("audio", "Audio"),
    ("image", "Image"),
    ("shape", "Shape"),
    ("button", "Button"),
    ("table", "Table"),
    ("textField", "Text field"),
    ("slider", "Slider"),
    ("checkbox", "Checkbox"),
    ("radioGroup", "Radio group"),
    ("timer", "Timer"),
    ("progressMeter", "Progress meter"),
    ("input", "Input"),
    ("marker", "Marker"),
    ("link", "Link"),
    ("slide", "Slide"),
    (
        "commentSaveFailed",
        "Could not save this comment. Your draft is still here.",
    ),
    ("commentTooLong", "Shorten the comment to 32 KiB or less."),
    ("reviewOffline", "This content is unavailable offline."),
    ("item", "Item"),
    ("webObject", "Web object"),
    ("animation", "Animation"),
    ("scrollPanel", "Scroll panel"),
    (
        "videoFileNotice",
        "This video plays when the course runs from an LMS, a web server or Preview in browser.",
    ),
    ("watchOnYouTube", "Watch on YouTube"),
    ("watchOnVimeo", "Watch on Vimeo"),
    ("dialogUnnamed", "Dialog"),
    ("reviewNameLabel", "Your name"),
    (
        "reviewNamePrompt",
        "Add your name so the author knows who wrote each comment.",
    ),
    ("commentsTitle", "Comments"),
    ("addComment", "Add comment"),
    ("addCommentOnSlide", "Add comment on whole slide"),
    ("exportComments", "Export comments (CSV)"),
    ("chooseCourseFolder", "Choose the course folder"),
    ("commentTextLabel", "Comment"),
    ("wholeSlide", "Whole slide"),
    ("thisSlide", "This slide"),
    ("allSlides", "All slides"),
    ("replyComment", "Reply"),
    ("editComment", "Edit"),
    ("deleteComment", "Delete"),
    ("saveComment", "Save"),
    ("cancelText", "Cancel"),
    ("commentStatusOpen", "Open"),
    ("commentStatusFixed", "Fixed"),
    ("commentStatusWontFix", "Won't fix"),
    ("slideDeleted", "Slide deleted"),
    (
        "reviewStorageUnavailable",
        "Browser storage is unavailable. Comments will only last until this page closes. Export them before you close it.",
    ),
    (
        "reviewPickHint",
        "Click a spot on the slide to pin your comment there.",
    ),
    (
        "commentExportFailed",
        "Comments could not be written as a CSV file.",
    ),
    ("commentPinLabel", "Comment {n} by {reviewer}: {text}"),
    ("commentGroupLabel", "{n} comments"),
    ("commentSaved", "Comment saved"),
    ("commentDeleted", "Comment deleted"),
    ("commentExported", "Comments exported"),
    (
        "reviewPinKeysHint",
        "Use the arrow keys to move the pin. Press Enter to place it, Escape to cancel.",
    ),
    (
        "reviewDraftPrompt",
        "You have an unsaved comment. Discard it and start again?",
    ),
    ("keepDraft", "Keep editing"),
    ("discardDraft", "Discard"),
];

/// Look up the English default for a player chrome string key in [`CHROME_STRINGS`].
#[must_use]
pub fn chrome_string_default(key: &str) -> Option<&'static str> {
    CHROME_STRINGS
        .iter()
        .find_map(|&(k, v)| if k == key { Some(v) } else { None })
}

/// Extract unique `{name}` placeholder tokens from a chrome string template,
/// where `name` is non-empty ASCII alphanumeric or `_`, matching [`fill`].
#[must_use]
pub fn placeholders(template: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let Some(after_open) = rest.get(open.saturating_add(1)..) else {
            break;
        };
        let Some(close) = after_open.find('}') else {
            break;
        };
        let name = after_open.get(..close).unwrap_or_default();
        if !name.is_empty()
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !out.contains(&name)
        {
            out.push(name);
        }
        rest = after_open
            .get(close.saturating_add(1)..)
            .unwrap_or_default();
    }
    out
}

/// Fill `{name}` placeholders in a chrome string.
///
/// Unknown placeholders are left untouched. The output is capped so hostile
/// values cannot grow it without bound.
#[must_use]
pub fn fill(template: &str, args: &[(&str, &str)]) -> String {
    const MAX_LEN: usize = 65_536;
    let mut out = String::with_capacity(template.len().min(MAX_LEN));
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        if out.len() >= MAX_LEN {
            return out;
        }
        let Some(after_open) = rest.get(open.saturating_add(1)..) else {
            break;
        };
        let Some(close) = after_open.find('}') else {
            break;
        };
        let prefix = rest.get(..open).unwrap_or_default();
        if !push_capped(&mut out, prefix, MAX_LEN) {
            return out;
        }
        let name = after_open.get(..close).unwrap_or_default();
        match args.iter().find(|(key, _)| *key == name) {
            Some((_, value)) => {
                if !push_capped(&mut out, value, MAX_LEN) {
                    return out;
                }
            }
            None => {
                let end = open.saturating_add(close).saturating_add(2);
                let original = rest.get(open..end).unwrap_or_default();
                if !push_capped(&mut out, original, MAX_LEN) {
                    return out;
                }
            }
        }
        rest = after_open
            .get(close.saturating_add(1)..)
            .unwrap_or_default();
    }
    let _ = push_capped(&mut out, rest, MAX_LEN);
    out
}

fn push_capped(out: &mut String, text: &str, max: usize) -> bool {
    let room = max.saturating_sub(out.len());
    if room == 0 {
        return false;
    }
    if text.len() <= room {
        out.push_str(text);
        true
    } else {
        let mut end = room;
        while end > 0 && !text.is_char_boundary(end) {
            end = end.saturating_sub(1);
        }
        out.push_str(text.get(..end).unwrap_or_default());
        out.len() < max
    }
}

/// Whether a BCP 47 language tag has the simple shape CourseCraft accepts:
/// hyphen-separated alphanumeric subtags whose first subtag is 2–8 letters.
#[must_use]
pub fn is_language_tag_valid(tag: &str) -> bool {
    if tag.is_empty() || tag.len() > 64 {
        return false;
    }
    let mut parts = tag.split('-');
    let Some(first) = parts.next() else {
        return false;
    };
    if !(2..=8).contains(&first.chars().count()) || !first.chars().all(|c| c.is_ascii_alphabetic())
    {
        return false;
    }
    parts.all(|part| {
        (1..=8).contains(&part.chars().count()) && part.chars().all(|c| c.is_ascii_alphanumeric())
    })
}

/// Built-in state names with player-defined meaning (see `docs/spec/course-model.md`).
pub const BUILTIN_STATES: &[&str] = &[
    "normal", "hover", "down", "visited", "selected", "disabled", "hidden",
];

/// Editable state names that the player applies automatically without a trigger:
/// pointer states (`hover`, `down`), click states (`visited`, `selected`),
/// interaction gate (`disabled`), and drag-and-drop states (`drop_correct`,
/// `drop_incorrect`, `drag_over`). Kept separate from [`BUILTIN_STATES`] so
/// `suspend_data` indices stay unchanged.
pub const AUTO_BUILTIN_STATES: &[&str] = &[
    "hover",
    "down",
    "visited",
    "selected",
    "disabled",
    "drop_correct",
    "drop_incorrect",
    "drag_over",
];

/// Whether `name` is an editable built-in state that reacts automatically in the player.
#[must_use]
pub fn is_auto_builtin_state(name: &str) -> bool {
    AUTO_BUILTIN_STATES.contains(&name)
}

/// Valid key names for [`Event::KeyPressed`](super::triggers::Event::KeyPressed).
pub const VALID_TRIGGER_KEYS: &[&str] = &[
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "g",
    "h",
    "i",
    "j",
    "k",
    "l",
    "m",
    "n",
    "o",
    "p",
    "q",
    "r",
    "s",
    "t",
    "u",
    "v",
    "w",
    "x",
    "y",
    "z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "arrow_up",
    "arrow_down",
    "arrow_left",
    "arrow_right",
    "enter",
    "space",
    "escape",
];

/// Whether `key` is a valid trigger key name.
#[must_use]
pub fn is_valid_trigger_key(key: &str) -> bool {
    VALID_TRIGGER_KEYS.contains(&key)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Course {
    pub schema_version: u32,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub slide_size: Size,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<VariableDef>,
    pub scenes: Vec<Scene>,
    /// Slide masters, drawn under the slides that name them. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub masters: Vec<Slide>,
    /// Reusable slides the editor can add to the course. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<Slide>,
    /// Course-wide feedback layouts: one hidden slide whose layers (`correct`,
    /// `incorrect`, `try_again`) are the designs new feedback layers start from.
    /// Never played, published or listed. Omitted when unset, so existing courses
    /// stay byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback_layouts: Option<Slide>,
    /// Named banks of question slides, kept outside play order. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub banks: Vec<QuestionBank>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_slide: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiz: Option<QuizSettings>,
    /// Course-level LMS completion tracking options.
    /// Omitted when default (triggers only) so existing courses stay byte-identical.
    #[serde(default, skip_serializing_if = "TrackingSettings::is_default")]
    pub tracking: TrackingSettings,
    #[serde(default)]
    pub player: PlayerSettings,
    #[serde(default, skip_serializing_if = "is_default_theme")]
    pub theme: Theme,
    /// BCP 47 language tag for the learner-facing text, e.g. `fr-CA`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Overrides for the player's own chrome text, keyed by [`CHROME_STRINGS`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub strings: BTreeMap<String, String>,
    /// Custom font faces imported into the course. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<FontFace>,
    /// One track that plays across the whole course. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_audio: Option<BackgroundAudio>,
    /// Named text styles, up to [`MAX_TEXT_STYLES`](super::theme::MAX_TEXT_STYLES). Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub text_styles: Vec<NamedTextStyle>,
    /// Links and files the learner can open from the player. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resources: Vec<Resource>,
    /// Terms the learner can look up in the player. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub glossary: Vec<GlossaryEntry>,
    /// Authoring view settings (rulers, grid, guides). Ignored by the player and publish.
    /// Omitted when default.
    #[serde(default, skip_serializing_if = "EditorSettings::is_default")]
    pub editor: EditorSettings,
    /// Identity of the build being played. The player sets it when it loads a
    /// package, from the exact `course.json` text ([`Course::derive_build_id`]), so
    /// every republish that changed the course is a new build. Saved learner
    /// progress records it: a relaunch on another build imports that progress by
    /// slide uid instead of reading it by position. A value written in the file
    /// pins it. Omitted when unset (authoring files do not carry it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_id: Option<String>,
    /// Review comments pinned on slides, exchanged with reviewers as a review
    /// CSV (see `docs/spec/review-csv.md`). Authoring-only: publishing strips
    /// them from every package (a review copy keeps them, so earlier rounds
    /// show), and play-time logic never reads them. Omitted
    /// when empty, so existing courses stay byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
}

/// Most review comments a course may hold.
pub const MAX_COMMENTS: usize = 200_000;
/// Largest review comment text, in bytes.
pub const MAX_COMMENT_TEXT_BYTES: usize = 32 * 1024;
/// Largest review comment id length, in characters.
pub const MAX_COMMENT_ID_CHARS: usize = 128;
/// Largest reviewer display name, in bytes.
pub const MAX_COMMENT_REVIEWER_BYTES: usize = 512;
/// Largest comment date text, in characters.
pub const MAX_COMMENT_DATE_CHARS: usize = 128;

/// Whether a review comment still needs attention, has been dealt with, or
/// was decided against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CommentStatus {
    /// Still to deal with.
    #[default]
    #[serde(rename = "open")]
    Open,
    /// The author fixed whatever the comment raised.
    #[serde(rename = "fixed")]
    Fixed,
    /// The author decided not to fix it.
    #[serde(rename = "won't fix")]
    WontFix,
}

impl CommentStatus {
    /// The canonical text: `open`, `fixed`, or `won't fix`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            CommentStatus::Open => "open",
            CommentStatus::Fixed => "fixed",
            CommentStatus::WontFix => "won't fix",
        }
    }

    /// Read a status text. Case and the usual spellings of "won't fix" all
    /// normalize to the canonical value; empty reads as [`CommentStatus::Open`].
    /// Anything else is `None`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let lowered = text.trim().to_ascii_lowercase().replace('\u{2019}', "'");
        match lowered.as_str() {
            "" | "open" => Some(CommentStatus::Open),
            "fixed" => Some(CommentStatus::Fixed),
            "won't fix" | "wont fix" | "wontfix" | "won't_fix" | "wont_fix" | "won't-fix"
            | "wont-fix" => Some(CommentStatus::WontFix),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        *self == CommentStatus::Open
    }
}

fn default_comment_round() -> u32 {
    1
}

fn comment_round_is_one(round: &u32) -> bool {
    *round == 1
}

/// One review comment pinned on a slide (see `docs/spec/review-csv.md` for the
/// CSV exchange form). Pins follow slide ids, so a comment whose slide was
/// deleted is kept and flagged instead of dropped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Comment {
    /// Stable comment id; the same comment keeps it in every round.
    pub id: String,
    /// Id of the comment this replies to; omitted for a top-level comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    /// Id of the slide the pin is on.
    pub slide_id: String,
    /// Id of the layer the pin is on; omitted for the base slide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Pin x in slide pixels; omitted when the comment has no position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    /// Pin y in slide pixels; omitted when the comment has no position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    /// Timeline position in milliseconds; omitted when the comment has no time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_ms: Option<u64>,
    /// Display name of the reviewer who wrote the comment.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reviewer: String,
    /// When the comment was written, ISO 8601 as written; never parsed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    /// The comment text.
    pub text: String,
    /// Comment status.
    #[serde(default, skip_serializing_if = "CommentStatus::is_open")]
    pub status: CommentStatus,
    /// Review round the comment belongs to, starting at 1. The review CSV has
    /// no round column, so an imported comment takes its parent's round when
    /// it replies to a known comment, and round 1 otherwise.
    #[serde(
        default = "default_comment_round",
        skip_serializing_if = "comment_round_is_one"
    )]
    pub round: u32,
    /// Id of the course the comment was exported from.
    #[serde(
        rename = "course_id",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub source_course_id: String,
    /// That course's version when the comment was exported, opaque text.
    #[serde(
        rename = "course_version",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub source_course_version: String,
}

/// One guide line across the authoring canvas.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guide {
    /// True for a vertical line (`at` is an x coordinate in slide pixels).
    pub vertical: bool,
    pub at: f32,
}

/// How slide-viewing completion is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum SlidesViewedTracking {
    /// Complete once the learner has entered every slide in play order.
    All,
    /// Complete once the learner has entered at least `count` distinct slides in play order (`1..=slide_count`).
    AtLeast { count: u32 },
}

/// How quiz-result completion is measured.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuizTracking {
    /// Optional slide id of the results (or question) slide that reports the quiz.
    /// `None` evaluates the course's graded quiz on submit (or when all graded questions lock).
    /// Omitted when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide: Option<String>,
}

/// Course-level LMS completion tracking options.
///
/// The course reports completion to the LMS when ANY enabled option is met.
/// Author triggers (`complete_course`, `submit_results`) always keep working.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackingSettings {
    /// Complete after viewing all slides or at least N slides. Omitted when disabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slides_viewed: Option<SlidesViewedTracking>,
    /// Complete (passed or failed) from a quiz / results slide on submit. Omitted when disabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiz: Option<QuizTracking>,
}

impl TrackingSettings {
    /// Returns `true` when neither slides-viewed nor quiz-result tracking is enabled.
    #[must_use]
    pub fn is_default(&self) -> bool {
        self.slides_viewed.is_none() && self.quiz.is_none()
    }
}

/// How SCORM 1.2 reports `cmi.core.lesson_status` to the LMS.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LmsStatus {
    /// Report the status the runtime computed (default). A quiz result outranks a plain
    /// completion: `incomplete < completed < failed < passed`.
    #[default]
    Auto,
    /// Report the status the runtime computed, but a reported completion stays:
    /// `incomplete < failed < completed < passed`.
    AutoKeepCompleted,
    /// Passed or Completed -> `passed`; Failed or Incomplete -> `incomplete`.
    PassedIncomplete,
    /// Passed or Completed -> `passed`; Failed -> `failed`; Incomplete -> `incomplete`.
    PassedFailed,
    /// Passed or Completed -> `completed`; Failed or Incomplete -> `incomplete`.
    CompletedIncomplete,
    /// Passed or Completed -> `completed`; Failed -> `failed`; Incomplete -> `incomplete`.
    CompletedFailed,
}

impl LmsStatus {
    /// Returns `true` when this is the default (`Auto`).
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::Auto
    }
}

/// Optional external Learning Record Store (LRS) settings for SCORM 1.2,
/// SCORM 2004, and Web packages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalLrsSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub endpoint: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub secret: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub activity_id_base: String,
}

impl ExternalLrsSettings {
    /// Returns `true` when external LRS reporting is disabled and all fields are empty.
    #[must_use]
    pub fn is_default(&self) -> bool {
        !self.enabled
            && self.endpoint.is_empty()
            && self.key.is_empty()
            && self.secret.is_empty()
            && self.activity_id_base.is_empty()
    }

    /// Returns `Some(reason)` when `enabled` is `true` and the configuration is
    /// invalid; returns `None` when disabled or valid.
    #[must_use]
    pub fn validation_problem(&self) -> Option<&'static str> {
        if !self.enabled {
            return None;
        }
        if self.endpoint.chars().any(char::is_control) {
            return Some("endpoint URL must not contain whitespace or control characters");
        }
        let ep = self.endpoint.trim();
        if ep.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Some("endpoint URL must not contain whitespace or control characters");
        }
        let rest = ep
            .strip_prefix("https://")
            .or_else(|| ep.strip_prefix("http://"));
        let Some(rest) = rest else {
            return Some("endpoint URL must start with http:// or https://");
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host_port = authority.rsplit_once('@').map_or(authority, |(_, hp)| hp);
        let host = if host_port.starts_with('[') {
            let Some((h, suffix)) = host_port.strip_prefix('[').and_then(|s| s.split_once(']'))
            else {
                return Some("endpoint URL must include a host");
            };
            if !suffix.is_empty() && !suffix.starts_with(':') {
                return Some("endpoint URL must include a host");
            }
            h
        } else {
            host_port.split(':').next().unwrap_or("")
        };
        if host.is_empty() {
            return Some("endpoint URL must include a host");
        }
        if self.key.trim().is_empty() {
            return Some("LRS key must not be empty");
        }
        if !self.activity_id_base.is_empty()
            && self
                .activity_id_base
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            return Some("activity ID base must not contain whitespace or control characters");
        }
        None
    }

    /// Returns `true` when external LRS reporting is enabled and valid.
    #[must_use]
    pub fn is_active_and_valid(&self) -> bool {
        self.enabled && self.validation_problem().is_none()
    }
}

/// Last publish settings remembered for this course in the editor.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishSettings {
    #[serde(default)]
    pub standard: String,
    #[serde(default, skip_serializing_if = "LmsStatus::is_default")]
    pub lms_status: LmsStatus,
    /// Legacy (read, never written): JPEG quality (`MIN_IMAGE_QUALITY..=100`) older
    /// files re-encoded JPEG pictures at. [`PublishSettings::effective_output`] maps it
    /// to a Custom output with JPEG pictures; setting `output` clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_quality: Option<u8>,
    /// What publish writes for pictures, video and audio. `None` falls back to the
    /// legacy `image_quality`, else Original. Omitted when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<coursecraft_codecs::OutputQuality>,
    /// Optional external xAPI LRS reporting settings (for SCORM 1.2, SCORM 2004, and Web).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_lrs: Option<ExternalLrsSettings>,
}

impl PublishSettings {
    /// The settings a new course starts with: SCORM 1.2 and the High output preset.
    /// Not the [`Default`], so a course saved without settings stays Original.
    #[must_use]
    pub fn new_course() -> Self {
        Self {
            standard: "scorm12".to_string(),
            lms_status: LmsStatus::Auto,
            image_quality: None,
            output: Some(coursecraft_codecs::OutputQuality::preset(
                coursecraft_codecs::Preset::High,
            )),
            external_lrs: None,
        }
    }

    /// The output quality publish applies: `output` when set; else the legacy
    /// `image_quality` as Custom with JPEG pictures at that quality (no resize, video
    /// and audio Original); else Original.
    #[must_use]
    pub fn effective_output(&self) -> coursecraft_codecs::OutputQuality {
        use coursecraft_codecs::{MaxSide, OutputQuality, PictureCodec, PictureSettings, Preset};
        if let Some(output) = self.output {
            return output;
        }
        match self.image_quality {
            Some(quality) => OutputQuality {
                preset: Preset::Custom,
                pictures: PictureSettings {
                    codec: PictureCodec::Jpeg,
                    quality,
                    max_side: MaxSide::Original,
                },
                ..OutputQuality::default()
            },
            None => OutputQuality::default(),
        }
    }

    /// Sets the output quality and drops the legacy `image_quality`, so the file is
    /// saved in the new form only.
    pub fn set_output(&mut self, output: Option<coursecraft_codecs::OutputQuality>) {
        self.output = output;
        self.image_quality = None;
    }
}

/// The lowest JPEG quality publish accepts.
pub const MIN_IMAGE_QUALITY: u8 = 10;

/// How the base slide appears in the editor while a layer tab is active.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BaseSlideView {
    /// Show base slide objects at full opacity.
    Show,
    /// Dim base slide objects (~35% opacity) so the active layer stands out.
    #[default]
    Dim,
    /// Hide base slide objects completely while editing a layer.
    Hide,
}

fn is_default_base_slide_view(v: &BaseSlideView) -> bool {
    *v == BaseSlideView::Dim
}

/// Course-wide default styling for newly inserted shapes (`editor.default_shape`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefaultShapeStyle {
    pub fill: Color,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_style: Option<FillStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Outline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<Glow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflection: Option<Reflection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soft_edge: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_3d: Option<Effect3d>,
    #[serde(
        default = "default_opacity",
        skip_serializing_if = "is_default_opacity"
    )]
    pub opacity: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_style: Option<TextStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autofit: Option<Autofit>,
}

impl DefaultShapeStyle {
    /// Capture shape styling from an [`Object`] when it is an [`ObjectKind::Shape`].
    #[must_use]
    pub fn from_object(object: &Object) -> Option<Self> {
        let ObjectKind::Shape {
            fill,
            fill_style,
            outline,
            text,
            reflection,
            soft_edge,
            effect_3d,
            ..
        } = &object.kind
        else {
            return None;
        };
        Some(Self {
            fill: fill.clone(),
            fill_style: fill_style.clone(),
            outline: outline.clone(),
            shadow: object.shadow.clone(),
            glow: object.glow.clone(),
            reflection: reflection.clone(),
            soft_edge: *soft_edge,
            effect_3d: effect_3d.clone(),
            opacity: object.opacity,
            text_style: text.as_ref().map(|t| t.style.clone()),
            autofit: text.as_ref().map(|t| t.autofit),
        })
    }
}

/// Authoring view settings saved with the course. Ignored by the player and publish.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorSettings {
    #[serde(default, skip_serializing_if = "is_false")]
    pub show_rulers: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub show_grid: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub snap_to_grid: bool,
    /// Grid spacing in slide pixels; `None` is [`EditorSettings::DEFAULT_GRID_SPACING`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_spacing: Option<f32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub show_guides: bool,
    #[serde(default, skip_serializing_if = "is_default_base_slide_view")]
    pub base_slide_view: BaseSlideView,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<Guide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_publish: Option<PublishSettings>,
    /// Ids of slides and scenes that were deleted, kept so a new slide or scene is
    /// never given the same id again (learner bookmarks and outside references may
    /// still name the old one). Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub retired_ids: BTreeSet<String>,
    /// Course-wide default styling for newly inserted shapes. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_shape: Option<DefaultShapeStyle>,
    /// Font file `src` paths brought by a theme pack. Omitted when empty; authoring-only.
    /// Only faces listed here may be removed automatically when switching packs leaves them
    /// unused; author-embedded fonts are never listed.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub pack_fonts: BTreeSet<String>,
    /// Load diagnostics by slide and object id. Never written to course.json.
    #[serde(skip)]
    pub(crate) load_clamps: LoadClampMap,
}

/// Load diagnostics keyed by slide id then object id. Ignored by equality
/// because load-clamp warnings are transient and never written to JSON.
#[derive(Debug, Clone, Default)]
pub(crate) struct LoadClampMap(pub(crate) BTreeMap<String, BTreeMap<String, LoadClamps>>);

impl PartialEq for LoadClampMap {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct LoadClamps {
    pub handle_size: Option<f32>,
    pub frames: BTreeMap<String, Rect>,
}

impl EditorSettings {
    /// Record only values we actually changed, so valid boundary values
    /// (including those saved after a repair) produce no warning.
    pub(crate) fn clamp_loaded_object(&mut self, slide: &str, object: &mut Object) {
        let mut repairs = LoadClamps::default();
        if let crate::ObjectKind::Slider {
            handle_size: Some(size),
            ..
        } = &mut object.kind
        {
            let clamped = crate::clamp_slider_handle_size(*size);
            if *size != clamped {
                *size = clamped;
                repairs.handle_size = Some(clamped);
            }
        }
        for state in &mut object.states {
            if let Some(frame) = state.frame {
                let clamped = crate::clamp_state_frame(frame);
                if frame != clamped {
                    state.frame = Some(clamped);
                    repairs.frames.insert(state.name.clone(), clamped);
                }
            }
        }
        if repairs.handle_size.is_some() || !repairs.frames.is_empty() {
            let entry = self
                .load_clamps
                .0
                .entry(slide.to_owned())
                .or_default()
                .entry(object.id.clone())
                .or_default();
            if let Some(size) = repairs.handle_size {
                entry.handle_size = Some(size);
            }
            entry.frames.extend(repairs.frames);
        }
    }

    /// The grid spacing when none is set, in slide pixels.
    pub const DEFAULT_GRID_SPACING: f32 = 20.0;
    /// The grid spacings an author can set, in slide pixels.
    pub const GRID_SPACING_RANGE: std::ops::RangeInclusive<f32> = 2.0..=400.0;

    /// The grid spacing to draw and snap to: the saved one when it is a usable
    /// number, else the default.
    #[must_use]
    pub fn grid_step(&self) -> f32 {
        self.grid_spacing
            .filter(|v| v.is_finite() && Self::GRID_SPACING_RANGE.contains(v))
            .unwrap_or(Self::DEFAULT_GRID_SPACING)
    }

    #[must_use]
    pub fn is_default(&self) -> bool {
        !self.show_rulers
            && !self.show_grid
            && !self.snap_to_grid
            && self.grid_spacing.is_none()
            && !self.show_guides
            && self.base_slide_view == BaseSlideView::Dim
            && self.guides.is_empty()
            && self.last_publish.is_none()
            && self.retired_ids.is_empty()
            && self.default_shape.is_none()
            && self.pack_fonts.is_empty()
    }
}

/// One entry in the player's Resources tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resource {
    pub id: String,
    pub title: String,
    pub target: ResourceTarget,
}

/// What a resource opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ResourceTarget {
    /// An `http`, `https` or `mailto` link.
    Url { url: String },
    /// A project-relative file under `media/`, packaged with the course.
    File { src: String },
}

/// One entry in the player's Glossary tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlossaryEntry {
    pub id: String,
    pub term: String,
    pub definition: String,
}

/// A course-wide music or narration track that keeps playing across slides.
///
/// The runtime treats it as the reserved media object
/// [`BACKGROUND_AUDIO_ID`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackgroundAudio {
    pub src: String,
    #[serde(default = "half_volume", skip_serializing_if = "is_half_volume")]
    pub volume: f32,
    #[serde(rename = "loop", default = "yes", skip_serializing_if = "is_true")]
    pub looping: bool,
}

/// Reserved media object id for a course's background audio. The dot keeps it
/// apart from every valid object id.
pub const BACKGROUND_AUDIO_ID: &str = "Course.BackgroundAudio";

/// Style of a registered font face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontStyle {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

impl FontStyle {
    /// Every style, in registration order.
    pub const ALL: &'static [Self] = &[Self::Regular, Self::Bold, Self::Italic, Self::BoldItalic];

    /// A stable lower-case name used in font family keys.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Regular => "regular",
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::BoldItalic => "bold_italic",
        }
    }

    /// True for `bold` and `bold_italic`.
    #[must_use]
    pub fn is_bold(self) -> bool {
        matches!(self, Self::Bold | Self::BoldItalic)
    }

    /// True for `italic` and `bold_italic`.
    #[must_use]
    pub fn is_italic(self) -> bool {
        matches!(self, Self::Italic | Self::BoldItalic)
    }
}

impl FontFace {
    /// The weight this face draws at.
    #[must_use]
    pub fn weight_value(&self) -> u16 {
        effective_weight(self.style.is_bold(), self.weight)
    }
}

/// One custom font file, copied into the project's `media/fonts/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FontFace {
    /// Family name read from the file, e.g. `Lato`.
    pub family: String,
    pub style: FontStyle,
    /// The face's weight `100..=900`, read from the file. `None` means `700`
    /// for the bold styles, else `400`. Omitted when `None`.
    #[serde(
        default,
        deserialize_with = "deserialize_weight",
        skip_serializing_if = "Option::is_none"
    )]
    pub weight: Option<u16>,
    /// Media path under `fonts/`, e.g. `fonts/lato-regular.ttf`.
    pub src: String,
    /// True when publish added this face only to draw characters the course's
    /// own fonts lack (a subset of an installed font, or the whole face when
    /// subsetting would break joining). Not a family the author picked: it is
    /// installed after Inter in the fallback chain, never as a named family.
    /// Omitted when false, so existing courses stay byte-identical.
    #[serde(default, skip_serializing_if = "is_false")]
    pub fallback: bool,
}

/// Maximum number of font faces a course may register.
pub const MAX_FONT_FACES: usize = 100;
/// Maximum length of a font family name, in characters.
pub const MAX_FONT_FAMILY_CHARS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    pub w: u32,
    pub h: u32,
}

impl Default for Size {
    fn default() -> Self {
        Self { w: 1280, h: 720 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// The kept window of an image's source picture, as fractions of the source
/// (`0..=1`): `x` and `y` are where the window starts, `w` and `h` its size.
///
/// Stored on [`ObjectKind::Image`](super::objects::ObjectKind::Image) and omitted from JSON when unset, so existing
/// courses stay byte-identical. Validation and the drawing code both refuse a
/// window that is non-finite, empty, outside `0..=1`, or running past the source.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CropRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl CropRect {
    /// The whole source, which draws exactly like no crop.
    pub const FULL: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };

    /// Whether this is a positive, finite window inside the source picture.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let (x, y, w, h) = (self.x, self.y, self.w, self.h);
        if ![x, y, w, h].iter().all(|v| v.is_finite()) || w <= 0.0 || h <= 0.0 {
            return false;
        }
        x >= 0.0 && y >= 0.0 && x + w <= 1.0 + 1e-6 && y + h <= 1.0 + 1e-6
    }

    /// Whether this keeps the whole source (within a hair), i.e. draws like no
    /// crop at all.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.is_valid()
            && self.x <= 1e-6
            && self.y <= 1e-6
            && self.w >= 1.0 - 1e-6
            && self.h >= 1.0 - 1e-6
    }

    /// This crop as a plain rect, so geometry code can share one type.
    #[must_use]
    pub fn as_rect(self) -> Rect {
        Rect {
            x: self.x,
            y: self.y,
            w: self.w,
            h: self.h,
        }
    }
}

impl From<Rect> for CropRect {
    fn from(rect: Rect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: rect.h,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerSettings {
    /// Show the bottom player bar (chrome strip). When false, no strip is
    /// drawn or reserved, the slide fills the frame, and bar-launched panels
    /// and keyboard Previous/Next are disabled.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_bar: bool,
    /// Show the player's Previous/Next buttons.
    #[serde(default = "yes")]
    pub show_nav: bool,
    /// Show a Submit button in the player bar on slides with a question. It
    /// grades the question and takes the place of Previous/Next until the
    /// question is answered. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false_bool")]
    pub show_submit: bool,
    /// Show the slide menu (scene/slide outline).
    #[serde(default = "yes")]
    pub show_menu: bool,
    /// Show the seekbar.
    #[serde(default = "yes")]
    pub show_seekbar: bool,
    /// Offer the playback speed control (when the host can change media rate).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_speed: bool,
    /// Offer the full screen toggle (when the host can go full screen).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_fullscreen: bool,
    /// A project-relative image shown at the left of the strip, at most 28 px high.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// A project-relative image the web player shows behind the Play button
    /// before the course starts, filling the frame. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// How the player arranges the slide, the control strip and the menu.
    #[serde(default, skip_serializing_if = "PlayerLayout::is_default")]
    pub layout: PlayerLayout,
    /// Show the slide title in the strip.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_title: bool,
    /// Show the volume button and slider.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_volume: bool,
    /// Show the captions button.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_captions: bool,
    /// Show the current slide's notes as a transcript tab in the player.
    #[serde(default, skip_serializing_if = "is_false_bool")]
    pub show_transcript: bool,
    /// How freely the learner may jump around with the slide menu.
    #[serde(default, skip_serializing_if = "is_default_nav_mode")]
    pub navigation: NavMode,
    /// The course-wide rule for when Next becomes available.
    #[serde(default, skip_serializing_if = "is_default_next_requirement")]
    pub next_requires: NextRequirement,
    /// Whether the learner may move the seekbar.
    #[serde(default, skip_serializing_if = "is_default_seekbar")]
    pub seekbar: SeekbarBehaviour,
    /// Swipe right (touch) to go to the previous slide. The course-wide
    /// "Swipe to navigate" switch sets this and `swipe_next` together; a
    /// slide's `swipe_prev` override replaces it on that slide. A swipe still
    /// needs the navigation buttons' availability (the bar and `show_nav`)
    /// and, for Next, the `next_requires` rule. Omitted when true, so
    /// existing courses stay byte-identical.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub swipe_prev: bool,
    /// Swipe left (touch) to go to the next slide. See `swipe_prev`.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub swipe_next: bool,
    /// The author's caption look (font, size, colours, position). Omitted when
    /// every field is at its default.
    #[serde(default, skip_serializing_if = "crate::CaptionStyle::is_default")]
    pub caption_style: crate::CaptionStyle,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            show_bar: true,
            show_nav: true,
            show_submit: false,
            show_menu: true,
            show_seekbar: true,
            show_speed: true,
            show_fullscreen: true,
            show_transcript: false,
            logo: None,
            cover: None,
            layout: PlayerLayout::Classic,
            show_title: true,
            show_volume: true,
            show_captions: true,
            navigation: NavMode::Free,
            next_requires: NextRequirement::Nothing,
            seekbar: SeekbarBehaviour::Free,
            swipe_prev: true,
            swipe_next: true,
            caption_style: crate::CaptionStyle::default(),
        }
    }
}

/// How the player arranges the slide, the control strip and the slide menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerLayout {
    /// The slide fills the frame; the menu opens as a drawer over it from the
    /// strip's menu button.
    #[default]
    Classic,
    /// The menu stays open in a column at the left and the slide fits beside
    /// it; the strip has no menu button. Narrow frames fall back to `Classic`.
    Sidebar,
}

impl PlayerLayout {
    /// Returns `true` for the default layout (`Classic`).
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::Classic
    }
}

/// Whether the learner may drag the seekbar to change the slide position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeekbarBehaviour {
    /// The learner may seek at any time.
    #[default]
    Free,
    /// The learner can never seek; the seekbar only shows progress.
    Locked,
    /// Seeking unlocks once the slide's base timeline has reached its end.
    UntilTimelineEnds,
}

/// How the slide menu lets the learner move around the course.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavMode {
    /// Any slide can be opened from the menu.
    #[default]
    Free,
    /// The menu opens only visited slides and the current one.
    Restricted,
    /// The menu lists slides but cannot jump.
    Locked,
}

/// What must happen before the Next button works.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NextRequirement {
    /// Next is always available.
    #[default]
    Nothing,
    /// Next unlocks once the base timeline has reached its end.
    TimelineEnds,
    /// Next unlocks while the named true/false variable is true.
    Variable { name: String },
}

/// Per-slide player settings. Omitted from JSON when unset.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlidePlayerOverrides {
    /// Replaces `player.show_bar` on this slide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_bar: Option<bool>,
    /// Replaces the course's Next rule on this slide; `None` uses the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_requires: Option<NextRequirement>,
    /// Replaces `player.show_nav` on this slide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_nav: Option<bool>,
    /// Replaces `player.show_submit` on this slide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_submit: Option<bool>,
    /// Replaces `player.show_seekbar` on this slide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_seekbar: Option<bool>,
    /// Replaces `player.show_menu` on this slide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_menu: Option<bool>,
    /// Replaces `player.swipe_prev` on this slide: swipe right to go back.
    /// Unset follows the course setting (on unless the course turns swipe
    /// navigation off); it never bypasses the navigation availability or
    /// Next rules the buttons respect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swipe_prev: Option<bool>,
    /// Replaces `player.swipe_next` on this slide: swipe left to go on.
    /// See `swipe_prev`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swipe_next: Option<bool>,
}

fn is_false_bool(value: &bool) -> bool {
    !*value
}

fn is_default_nav_mode(mode: &NavMode) -> bool {
    *mode == NavMode::Free
}

fn is_default_next_requirement(rule: &NextRequirement) -> bool {
    *rule == NextRequirement::Nothing
}

fn is_default_seekbar(mode: &SeekbarBehaviour) -> bool {
    *mode == SeekbarBehaviour::Free
}

pub(super) fn yes() -> bool {
    true
}

pub(super) fn is_false(b: &bool) -> bool {
    !*b
}

pub(super) fn is_true(b: &bool) -> bool {
    *b
}

pub(super) fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

pub(crate) fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

pub(crate) fn deserialize_fade_ms<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = u64::deserialize(deserializer)?;
    Ok(value.min(super::objects::MAX_TRIM_MS))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuizSettings {
    /// Pass mark as a percentage of available points.
    pub passing_percent: u8,
}

// ---------------------------------------------------------------- variables

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariableDef {
    pub name: String,
    /// Initial value; its JSON type fixes the variable's type for the whole course.
    pub value: Value,
}

/// A variable value. JSON `true`/`false`, numbers and strings map directly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Number(f64),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueKind {
    Bool,
    Number,
    Text,
}

impl Value {
    #[must_use]
    pub fn kind(&self) -> ValueKind {
        match self {
            Self::Bool(_) => ValueKind::Bool,
            Self::Number(_) => ValueKind::Number,
            Self::Text(_) => ValueKind::Text,
        }
    }
}

// ---------------------------------------------------------------- structure

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub id: String,
    pub title: String,
    /// The slide entering this scene from outside lands on: a slide id in
    /// this scene, or `None` for the scene's first slide. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_slide: Option<String>,
    #[serde(default)]
    pub slides: Vec<Slide>,
}

impl Scene {
    /// The effective start slide: [`Scene::start_slide`] when it names a
    /// slide in this scene, else the scene's first slide.
    #[must_use]
    pub fn start_slide_id(&self) -> Option<&str> {
        if let Some(id) = &self.start_slide
            && self.slides.iter().any(|slide| slide.id == *id)
        {
            return Some(id.as_str());
        }
        self.slides.first().map(|slide| slide.id.as_str())
    }

    /// Whether `slide_id` is this scene's effective start slide.
    #[must_use]
    pub fn is_start_slide(&self, slide_id: &str) -> bool {
        self.start_slide_id() == Some(slide_id)
    }
}

/// A named bank of question slides, kept outside play order like masters.
/// Every slide in a bank must carry a question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionBank {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub slides: Vec<Slide>,
}

/// A draw from a question bank: at play time the carrying slide is replaced
/// by `count` questions picked at random from the bank named `bank`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BankDraw {
    pub bank: String,
    pub count: u32,
}

/// A named cue point on a slide or layer timeline, at `at_ms` milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlideCue {
    pub id: String,
    pub name: String,
    pub at_ms: u32,
}

/// Optional metadata record for a group of objects on a slide or layer.
/// Plain authoring groups omit this record; interactive button groups and
/// animated groups store their shared settings and animations here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    /// Matches `Object.group` on the group's members on this slide/layer.
    /// Must be unique across objects, layers, and groups on the slide.
    pub id: String,
    /// Display and accessible name (e.g. "Back button"). Omitted when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// When true, the group behaves as one interactive button at play time.
    /// Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub interactive: bool,
    /// Initial runtime state for an interactive group (`"normal"` default, omitted).
    #[serde(default = "normal_state", skip_serializing_if = "is_normal_state")]
    pub initial_state: String,
    /// Optional author-set keyboard focus position. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_order: Option<u32>,
    /// Accessible description override. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional entrance animation for the whole group. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entrance: Option<Animation>,
    /// Optional exit animation for the whole group. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<Animation>,
    /// Emphasis animations played by the group on the timeline. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emphasis: Vec<Emphasis>,
}

impl Group {
    /// Whether this group carries any entrance, exit, or emphasis animation.
    #[must_use]
    pub fn has_animation(&self) -> bool {
        self.entrance.is_some() || self.exit.is_some() || !self.emphasis.is_empty()
    }

    /// Whether this group record carries only default, empty metadata and can
    /// be omitted from `Slide.groups` / `Layer.groups`.
    #[must_use]
    pub fn is_plain_empty(&self) -> bool {
        !self.interactive
            && !self.has_animation()
            && self.name.is_empty()
            && self.focus_order.is_none()
            && self.description.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slide {
    pub id: String,
    /// Stable identity of the slide across edits and publishes, used to carry a
    /// learner's saved progress over to a newer build of the course. Ids can be
    /// reused after a delete and are renumbered by a fresh import; the uid is not.
    /// Omitted when empty: the slide then uses [`Slide::effective_uid`]'s derived
    /// value, so existing courses stay byte-identical.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub uid: String,
    pub title: String,
    /// Length of the base timeline in milliseconds.
    #[serde(default = "default_duration")]
    pub duration_ms: u32,
    /// Background colour override for this slide (overrides `theme.background`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Color>,
    /// Gradient, picture or pattern drawn over the background colour and under every
    /// object, the master's included. Omitted when unset. See
    /// [`crate::Course::slide_background_fill`] for how a master's fill is inherited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_fill: Option<crate::FillStyle>,
    /// Objects on the base layer, bottom to top.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<Object>,
    /// Slide layers, bottom to top.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    /// Group records carrying group-level behaviour (such as interactive button groups).
    /// Omitted when empty so existing courses stay byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    /// Triggers owned by the base layer, in firing order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<Trigger>,
    /// Named cue points on the base timeline.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cue_points: Vec<SlideCue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<Question>,
    /// Draw `count` questions at random from a bank. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw: Option<BankDraw>,
    /// Optional slide transition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
    /// Optional speaker / slide notes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Master this slide draws under. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master: Option<String>,
    /// How entering an already-visited slide treats clock and object states.
    #[serde(default, skip_serializing_if = "is_default_revisit")]
    pub revisit: RevisitMode,
    /// Per-slide player overrides. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player: Option<SlidePlayerOverrides>,
    /// Left out of the player's slide menu; the slide still plays in order and can be
    /// reached by navigation and triggers. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_from_menu: bool,
    /// Hide the master's objects on this slide; the master's background (fill and
    /// picture) still applies. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_master_graphics: bool,
    /// Master placeholder ids suppressed on this play slide only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_placeholders: Vec<String>,
    /// On a master: keep it when unused masters are deleted (`master.delete_unused`).
    /// Meaningless on other slides. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub preserve: bool,
    /// The mouse cursor over this slide, when the author set one. `None` is
    /// the normal arrow (and the hand over clickable objects). Omitted when
    /// unset, so existing courses stay byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<SlideCursor>,
    /// Whether this slide's title automatically follows the plain text of the
    /// base-layer object filling its layout's title placeholder. `None` (default,
    /// omitted in JSON) infers from current values; `Some(true)` follows and
    /// `Some(false)` keeps the author's chosen title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_from_slide: Option<bool>,
    /// On a master or layout a theme pack brought: `<pack id>|<its id in the pack>|<print
    /// of what was brought>`, so applying the pack again updates it instead of adding a
    /// copy, and leaves it alone once the author has edited it. Empty (and omitted)
    /// otherwise.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pack: String,
}

/// A picture cursor is drawn at most this many pixels across (scaled down
/// when larger) in the native player and Preview.
pub const CURSOR_MAX_DRAW_PX: u32 = 64;

/// The mouse cursor shown over a slide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SlideCursor {
    /// A built-in cursor kind.
    Builtin {
        /// Which built-in cursor.
        kind: BuiltinCursor,
    },
    /// A picture from the course media (PNG or SVG), with its hotspot in
    /// picture pixels. The hotspot is clamped inside the picture by every
    /// host that draws it.
    Picture {
        /// Safe relative path under `media/`, ending in `.png` or `.svg`.
        src: String,
        /// Hotspot x in picture pixels (default 0).
        #[serde(default)]
        hotspot_x: u32,
        /// Hotspot y in picture pixels (default 0).
        #[serde(default)]
        hotspot_y: u32,
    },
}

impl SlideCursor {
    /// The media path of a picture cursor, if this is one.
    #[must_use]
    pub fn picture_src(&self) -> Option<&str> {
        match self {
            Self::Builtin { .. } => None,
            Self::Picture { src, .. } => Some(src),
        }
    }

    /// The hotspot clamped inside a picture of `w` by `h` pixels. A zero
    /// dimension clamps that axis to 0.
    #[must_use]
    pub fn clamped_hotspot(&self, w: u32, h: u32) -> (u32, u32) {
        match self {
            Self::Builtin { .. } => (0, 0),
            Self::Picture {
                hotspot_x,
                hotspot_y,
                ..
            } => (
                (*hotspot_x).min(w.saturating_sub(1)),
                (*hotspot_y).min(h.saturating_sub(1)),
            ),
        }
    }
}

/// A built-in mouse cursor kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum BuiltinCursor {
    /// The normal arrow.
    #[default]
    Pointer,
    /// The pointing hand.
    Hand,
    /// A crosshair.
    Crosshair,
    /// The text (I-beam) cursor.
    Text,
    /// A help cursor (`?`).
    Help,
    /// A waiting cursor.
    Wait,
    /// A not-allowed cursor.
    NotAllowed,
    /// No cursor at all: the pointer is hidden over the slide.
    None,
}

impl BuiltinCursor {
    /// The CSS `cursor` keyword for this kind.
    #[must_use]
    pub const fn css_keyword(self) -> &'static str {
        match self {
            Self::Pointer => "default",
            Self::Hand => "pointer",
            Self::Crosshair => "crosshair",
            Self::Text => "text",
            Self::Help => "help",
            Self::Wait => "wait",
            Self::NotAllowed => "not-allowed",
            Self::None => "none",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    #[serde(flatten)]
    pub effect: TransitionEffect,
    #[serde(default = "d500")]
    pub duration_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransitionEffect {
    Fade,
    Push {
        #[serde(default)]
        from: Direction,
    },
    Cover {
        #[serde(default)]
        from: Direction,
    },
    /// Fades to black, then up into the new slide (M46 phase 8).
    FadeBlack,
    /// The old slide slides away toward the far side, uncovering the new one.
    Uncover {
        #[serde(default)]
        from: Direction,
    },
    /// The old slide drifts away and fades while the new one fades in.
    Reveal {
        #[serde(default)]
        from: Direction,
    },
    /// A straight edge sweeps the new slide in from `from`.
    Wipe {
        #[serde(default)]
        from: Direction,
    },
    /// Opens from the centre line (`out`) or closes from both edges (`in`).
    Split {
        #[serde(default)]
        orientation: Orientation,
        #[serde(default)]
        inout: InOut,
    },
    /// The new slide grows from the centre while fading in.
    Zoom,
    /// The new slide shows through a growing circle, box, diamond or plus.
    Shape {
        #[serde(default)]
        shape: RevealShape,
        #[serde(default)]
        inout: InOut,
    },
    /// Wedges sweep clockwise from 12 o'clock.
    Clock {
        #[serde(default = "one_spoke")]
        spokes: u8,
    },
    /// Cells of the new slide appear in a fixed shuffled order.
    Dissolve,
    RandomBars {
        #[serde(default)]
        orientation: Orientation,
    },
    Blinds {
        #[serde(default)]
        orientation: Orientation,
    },
    Checker {
        #[serde(default)]
        orientation: Orientation,
    },
}

fn one_spoke() -> u8 {
    1
}

fn default_duration() -> u32 {
    5000
}

/// How a slide layer is presented to the learner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerPresentation {
    /// Regular slide layer.
    #[default]
    Standard,
    /// Modal dialog layer with scrim, focus trap, and disabled player chrome.
    Dialog,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub id: String,
    pub name: String,
    #[serde(default = "default_duration")]
    pub duration_ms: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<Object>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<Trigger>,
    /// Showing this layer hides every other visible layer.
    #[serde(default = "yes")]
    pub hide_other_layers: bool,
    /// The base timeline pauses while this layer is visible.
    #[serde(default, deserialize_with = "default_on_null")]
    pub pause_base_timeline: bool,
    /// Clicks on base-layer objects are ignored while this layer is visible.
    #[serde(default)]
    pub prevent_base_clicks: bool,
    /// Base-layer objects are not drawn, clicked, focused or read while this
    /// layer is visible. Master items stay.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_base_objects: bool,
    /// Ids of base-slide objects hidden while this layer is visible.
    /// Omitted when empty. Unknown ids warn and are ignored; `hide_base_objects` still wins when true.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_base_objects: Vec<String>,
    /// Hide this layer when its clock reaches its duration.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_when_timeline_ends: bool,
    /// How the learner's seekbar treats this layer while it is visible.
    #[serde(
        default,
        deserialize_with = "default_on_null",
        skip_serializing_if = "is_default_seek"
    )]
    pub allow_seek: SeekMode,
    /// How showing this layer again treats its clock and object states.
    #[serde(
        default,
        deserialize_with = "default_on_null",
        skip_serializing_if = "is_default_revisit"
    )]
    pub revisit: RevisitMode,
    /// Named cue points on this layer's timeline.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cue_points: Vec<SlideCue>,
    /// Group records carrying group-level behaviour (such as interactive button groups).
    /// Omitted when empty so existing courses stay byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    /// How this layer is presented to the learner.
    #[serde(
        default,
        deserialize_with = "default_on_null",
        skip_serializing_if = "is_default_presentation"
    )]
    pub presentation: LayerPresentation,
    /// Object on this layer used as the dialog's accessible name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialog_label: Option<String>,
    /// Object on this layer used as the dialog's accessible description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialog_description: Option<String>,
}

fn default_on_null<'de, D: serde::Deserializer<'de>, T: Deserialize<'de> + Default>(
    d: D,
) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

impl Layer {
    /// Whether this layer is presented as a modal dialog.
    #[must_use]
    pub fn is_dialog(&self) -> bool {
        self.presentation == LayerPresentation::Dialog
    }

    /// Whether the base timeline pauses while this layer is visible.
    #[must_use]
    pub fn pauses_base_timeline(&self) -> bool {
        self.pause_base_timeline || self.is_dialog()
    }

    /// Whether clicks on the base layer and other layers are intercepted while
    /// this layer is visible.
    #[must_use]
    pub fn prevents_base_clicks(&self) -> bool {
        self.prevent_base_clicks || self.is_dialog()
    }

    /// Whether this layer hides base-slide object `object_id` while visible.
    #[must_use]
    pub fn hides_base_object(&self, object_id: &str) -> bool {
        self.hide_base_objects || self.hidden_base_objects.iter().any(|id| id == object_id)
    }
}

fn is_default_presentation(mode: &LayerPresentation) -> bool {
    *mode == LayerPresentation::Standard
}

/// How the learner's seekbar treats a visible layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeekMode {
    /// Seek this layer only when it pauses the base timeline.
    #[default]
    Auto,
    /// Always seek this layer.
    Yes,
    /// Refuse seeking while this layer is visible.
    No,
}

/// How showing a layer or entering a slide again treats saved state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevisitMode {
    /// Keep object states and restart the clock at 0.
    #[default]
    Auto,
    /// Reset object states and restart the clock at 0.
    Reset,
    /// Keep object states and continue from the saved clock.
    Resume,
}

fn is_default_seek(mode: &SeekMode) -> bool {
    *mode == SeekMode::Auto
}

fn is_default_revisit(mode: &RevisitMode) -> bool {
    *mode == RevisitMode::Auto
}
