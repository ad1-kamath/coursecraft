//! Comments on a review page (Publish › For review): the reviewer's own
//! state, kept in browser storage and exported as a review CSV.
//!
//! This is player chrome only. It reads the course (including the comments
//! an earlier round left in it) but never writes to the course, never sends
//! runtime inputs for commenting itself, and never touches an LMS: a
//! review page plays standalone, with no reporting at all. Comments made
//! here live in `localStorage` under a key made from the course id and its
//! build version, merged over the embedded earlier-round comments on every
//! load. Earlier-round comments are read-only (they can be replied to);
//! comments made on this page can be edited and deleted.

use std::collections::HashSet;

use coursecraft_course::{
    Comment, CommentStatus, Course, MAX_COMMENT_DATE_CHARS, MAX_COMMENT_ID_CHARS,
    MAX_COMMENT_REVIEWER_BYTES, MAX_COMMENT_TEXT_BYTES, MAX_COMMENTS,
};
use coursecraft_format::review_csv::{
    ReviewCommentRow, ReviewCsvError, ReviewStatus, write_review_csv,
};
use serde::{Deserialize, Serialize};

/// Largest saved review payload read back, in bytes. Browser storage holds
/// far less than this in practice; the cap only stops a hostile stored
/// value from costing unbounded memory.
pub(crate) const MAX_SAVED_BYTES: usize = 16 * 1024 * 1024;

/// Whether the launch page's standard meta names a review copy (`review`).
#[must_use]
pub(crate) fn meta_is_review(meta: Option<&str>) -> bool {
    meta.is_some_and(|text| text.trim().eq_ignore_ascii_case("review"))
}

/// Whether this page is a review copy: the meta says so, or the page
/// carries the data a review publish embeds. An LMS or web package has
/// neither, so its player never shows commenting.
#[must_use]
pub(crate) fn is_review_page_with(meta: Option<&str>, embedded: bool) -> bool {
    meta_is_review(meta) || embedded
}

pub(crate) use coursecraft_format::review_csv::course_version_of;

fn clamp_key_part(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars().take(256) {
        out.push(ch);
    }
    out
}

/// Browser-storage key for one course id at one version.
#[must_use]
pub(crate) fn storage_key(course_id: &str, version: &str) -> String {
    format!(
        "coursecraft:review:{}:{}",
        clamp_key_part(course_id),
        clamp_key_part(version)
    )
}

/// Map a course comment status to the CSV status.
#[must_use]
pub(crate) fn status_to_review(status: CommentStatus) -> ReviewStatus {
    match status {
        CommentStatus::Open => ReviewStatus::Open,
        CommentStatus::Fixed => ReviewStatus::Fixed,
        CommentStatus::WontFix => ReviewStatus::WontFix,
    }
}

/// The stored form of this page's own work: the reviewer's name and every
/// comment made here (never the earlier-round comments embedded in the
/// course, which reload with it).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedReview {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<Comment>,
}

/// Where a new comment is pinned before the reviewer saves it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PinDraft {
    pub slide_id: String,
    pub layer_id: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub time_ms: Option<u64>,
}

/// What the open composer is for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ComposerKind {
    /// A new top-level comment at [`Composer::pin`].
    New,
    /// A reply to the named comment; the pin copies the parent's.
    Reply(String),
    /// An edit of the named own comment.
    Edit(String),
}

/// The comment editor being filled in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Composer {
    pub kind: ComposerKind,
    pub text: String,
    /// Pin on the whole slide instead of the drafted spot.
    pub whole_slide: bool,
    pub pin: PinDraft,
}

/// Why a composer save was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommitError {
    NameRequired,
    TextEmpty,
    TextTooLong,
    NotOwn,
    ParentGone,
    DuplicateId,
}

/// Reviewer state for one review page session.
#[derive(Debug, Clone)]
pub(crate) struct ReviewState {
    /// Storage key for autosaves.
    pub storage_key: String,
    /// Whether browser storage answered a write probe.
    pub storage_ok: bool,
    /// The reviewer's name; empty until they give one.
    pub name: String,
    /// The reviewer closed the name prompt without giving a name this session.
    pub name_dismissed: bool,
    /// The name prompt's text field, kept across frames.
    pub name_draft: String,
    /// Every comment shown: earlier-round comments from the course first,
    /// then this page's own.
    pub comments: Vec<Comment>,
    /// Ids of the earlier-round comments: read-only here.
    baseline_ids: HashSet<String>,
    /// Media left beside the page; empty when everything is inside it.
    pub external_media: Vec<String>,
    pub save_error: Option<CommitError>,
    /// Whether an export just failed and the page should say so.
    pub export_failed: bool,
    /// Whether the comments drawer is open.
    pub show_drawer: bool,
    /// Drawer scope: every slide, or only the current one.
    pub all_slides: bool,
    /// The comment whose pin was last clicked, if any.
    pub selected_id: Option<String>,
    /// Waiting for the reviewer to click a spot on the slide.
    pub placing: bool,
    /// The open composer, if any.
    pub composer: Option<Composer>,
}

impl ReviewState {
    /// Build the state from the course's embedded comments and whatever
    /// this page saved last time. Stored comments whose id an embedded
    /// comment now carries belong to the published round and are dropped,
    /// so they stay read-only.
    #[must_use]
    pub(crate) fn new(
        baseline: Vec<Comment>,
        saved: SavedReview,
        storage_ok: bool,
        external_media: Vec<String>,
        storage_key: String,
    ) -> Self {
        let baseline_ids: HashSet<String> = baseline.iter().map(|c| c.id.clone()).collect();
        let mut comments = baseline;
        for own in saved.own {
            if !baseline_ids.contains(&own.id) && !comments.iter().any(|c| c.id == own.id) {
                comments.push(own);
            }
        }
        Self {
            storage_key,
            storage_ok,
            name: clamp_name(&saved.name),
            name_dismissed: false,
            name_draft: clamp_name(&saved.name),
            comments,
            baseline_ids,
            external_media,
            save_error: None,
            export_failed: false,
            show_drawer: false,
            all_slides: false,
            selected_id: None,
            placing: false,
            composer: None,
        }
    }

    /// Whether `id` names a comment made on this page (editable here).
    #[must_use]
    pub(crate) fn is_own(&self, id: &str) -> bool {
        !self.baseline_ids.contains(id) && self.comments.iter().any(|c| c.id == id)
    }

    #[must_use]
    pub(crate) fn comment(&self, id: &str) -> Option<&Comment> {
        self.comments.iter().find(|c| c.id == id)
    }

    /// This page's own comments, as stored for the next visit.
    #[must_use]
    pub(crate) fn own_comments(&self) -> Vec<Comment> {
        self.comments
            .iter()
            .filter(|c| !self.baseline_ids.contains(&c.id))
            .cloned()
            .collect()
    }

    /// Remember the reviewer's name. Empty (after trimming) is refused.
    pub(crate) fn save_name(&mut self, name: &str) -> bool {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return false;
        }
        self.name = clamp_name(trimmed);
        self.name_draft.clone_from(&self.name);
        self.name_dismissed = false;
        true
    }

    /// Start a new comment at a clicked spot (or on the whole slide when
    /// the pin carries no position).
    pub(crate) fn begin_new(&mut self, pin: PinDraft) {
        let whole_slide = pin.x.is_none() && pin.y.is_none();
        self.composer = Some(Composer {
            kind: ComposerKind::New,
            text: String::new(),
            whole_slide,
            pin,
        });
        self.placing = false;
    }

    /// Start a reply to any comment; the reply pins where its parent does.
    pub(crate) fn begin_reply(&mut self, parent_id: &str) -> bool {
        let Some(parent) = self.comment(parent_id) else {
            return false;
        };
        let pin = PinDraft {
            slide_id: parent.slide_id.clone(),
            layer_id: parent.layer_id.clone(),
            x: parent.x,
            y: parent.y,
            time_ms: parent.time_ms,
        };
        self.composer = Some(Composer {
            kind: ComposerKind::Reply(parent_id.to_owned()),
            text: String::new(),
            whole_slide: pin.x.is_none() && pin.y.is_none(),
            pin,
        });
        true
    }

    /// Start editing one of this page's own comments.
    pub(crate) fn begin_edit(&mut self, id: &str) -> bool {
        if !self.is_own(id) {
            return false;
        }
        let Some(comment) = self.comment(id) else {
            return false;
        };
        let pin = PinDraft {
            slide_id: comment.slide_id.clone(),
            layer_id: comment.layer_id.clone(),
            x: comment.x,
            y: comment.y,
            time_ms: comment.time_ms,
        };
        self.composer = Some(Composer {
            kind: ComposerKind::Edit(id.to_owned()),
            text: comment.text.clone(),
            whole_slide: pin.x.is_none() && pin.y.is_none(),
            pin,
        });
        true
    }

    pub(crate) fn restore(
        course: &Course,
        key: String,
        external: Vec<String>,
        storage_ok: bool,
        read: impl FnOnce(&str) -> Option<String>,
    ) -> Self {
        let saved = read(&key)
            .and_then(|text| parse_saved(&text))
            .unwrap_or_default();
        Self::new(course.comments.clone(), saved, storage_ok, external, key)
    }

    pub(crate) fn persist_with(&mut self, write: impl FnOnce(&str, &str) -> bool) {
        self.storage_ok = self
            .payload_json()
            .is_some_and(|text| write(&self.storage_key, &text));
    }

    pub(crate) fn picked(&mut self, files: &[String]) {
        let files: HashSet<_> = files.iter().collect();
        self.external_media.retain(|src| !files.contains(src));
    }

    pub(crate) fn save_draft(&mut self, id: Option<String>, millis: i64) -> bool {
        let date = iso8601_from_unix_secs(millis / 1000);
        let date = format!(
            "{}.{:03}Z",
            date.trim_end_matches('Z'),
            millis.rem_euclid(1000)
        );
        self.save_error = self
            .commit_composer(id.as_deref().unwrap_or_default(), &date)
            .err();
        self.save_error.is_none()
    }

    pub(crate) fn cancel_composer(&mut self) {
        self.save_error = None;
        self.composer = None;
    }

    /// Save the composer as a new comment, a reply, or an edit of an own
    /// comment. `new_id` and `date` are made by the host (a locally random
    /// id and the current time as ISO 8601 text).
    ///
    /// # Errors
    /// Returns [`CommitError`] when the save must not happen.
    pub(crate) fn commit_composer(&mut self, new_id: &str, date: &str) -> Result<(), CommitError> {
        if self.name.trim().is_empty() {
            return Err(CommitError::NameRequired);
        }
        let composer = self.composer.clone().ok_or(CommitError::TextEmpty)?;
        let text = composer.text.trim().to_owned();
        if text.is_empty() {
            return Err(CommitError::TextEmpty);
        }
        if text.len() > MAX_COMMENT_TEXT_BYTES {
            return Err(CommitError::TextTooLong);
        }
        let reviewer = clamp_name(&self.name);
        let date = clamp_date(date);
        match &composer.kind {
            ComposerKind::New | ComposerKind::Reply(_) => {
                if self.comments.len() >= MAX_COMMENTS {
                    return Err(CommitError::DuplicateId);
                }
                if new_id.trim().is_empty()
                    || new_id.chars().count() > MAX_COMMENT_ID_CHARS
                    || self
                        .comments
                        .iter()
                        .any(|c| c.id == new_id || c.reply_to.as_deref() == Some(new_id))
                {
                    return Err(CommitError::DuplicateId);
                }
                let (reply_to, mut pin) = match &composer.kind {
                    ComposerKind::Reply(parent_id) => {
                        let parent = self.comment(parent_id).ok_or(CommitError::ParentGone)?;
                        (
                            Some(parent_id.clone()),
                            PinDraft {
                                slide_id: parent.slide_id.clone(),
                                layer_id: parent.layer_id.clone(),
                                x: parent.x,
                                y: parent.y,
                                time_ms: parent.time_ms,
                            },
                        )
                    }
                    _ => (None, composer.pin.clone()),
                };
                if composer.whole_slide {
                    pin.x = None;
                    pin.y = None;
                }
                let round = reply_to
                    .as_deref()
                    .and_then(|parent| self.comment(parent))
                    .map_or(1, |parent| parent.round.max(1));
                self.comments.push(Comment {
                    id: new_id.to_owned(),
                    reply_to,
                    slide_id: pin.slide_id,
                    layer_id: pin.layer_id,
                    x: pin.x,
                    y: pin.y,
                    time_ms: pin.time_ms,
                    reviewer,
                    date,
                    text,
                    status: CommentStatus::Open,
                    round,
                    source_course_id: String::new(),
                    source_course_version: String::new(),
                });
            }
            ComposerKind::Edit(id) => {
                if !self.is_own(id) {
                    return Err(CommitError::NotOwn);
                }
                let Some(comment) = self.comments.iter_mut().find(|c| c.id == *id) else {
                    return Err(CommitError::NotOwn);
                };
                comment.text.clone_from(&text);
                comment.reviewer.clone_from(&reviewer);
                comment.date.clone_from(&date);
            }
        }
        self.save_error = None;
        self.composer = None;
        Ok(())
    }

    /// Delete one of this page's own comments. Earlier-round comments
    /// cannot be deleted here.
    pub(crate) fn delete(&mut self, id: &str) -> bool {
        if !self.is_own(id) {
            return false;
        }
        self.comments.retain(|c| c.id != id);
        if self.selected_id.as_deref() == Some(id) {
            self.selected_id = None;
        }
        true
    }

    /// The comments pinned on the slide being shown: its slide, a layer
    /// that is showing (or the base slide), and a time the slide has
    /// reached. `now_ms` resolves the clock each comment is read against.
    #[must_use]
    pub(crate) fn visible_pins<'a>(
        &'a self,
        slide_id: &str,
        visible_layers: &[String],
        now_ms: impl Fn(&Comment) -> u64,
    ) -> Vec<&'a Comment> {
        self.comments
            .iter()
            .filter(|comment| {
                comment.slide_id == slide_id
                    && comment
                        .layer_id
                        .as_ref()
                        .is_none_or(|layer| visible_layers.iter().any(|v| v == layer))
                    && comment.time_ms.is_none_or(|time| time <= now_ms(comment))
            })
            .collect()
    }

    /// Every comment as review CSV rows for `course`.
    #[must_use]
    pub(crate) fn export_rows(&self, course: &Course) -> Vec<ReviewCommentRow> {
        let version = course_version_of(course);
        self.comments
            .iter()
            .map(|comment| ReviewCommentRow {
                id: comment.id.clone(),
                reply_to: comment.reply_to.clone().unwrap_or_default(),
                slide_id: comment.slide_id.clone(),
                slide: slide_label(course, &comment.slide_id),
                layer: comment.layer_id.clone().unwrap_or_default(),
                x: comment.x,
                y: comment.y,
                time_ms: comment.time_ms,
                reviewer: comment.reviewer.clone(),
                date: comment.date.clone(),
                comment: comment.text.clone(),
                status: status_to_review(comment.status),
                course_id: if comment.source_course_id.is_empty() {
                    course.id.clone()
                } else {
                    comment.source_course_id.clone()
                },
                course_version: if comment.source_course_version.is_empty() {
                    version.clone()
                } else {
                    comment.source_course_version.clone()
                },
            })
            .collect()
    }

    /// Every comment as a review CSV, with the s2 writer.
    ///
    /// # Errors
    /// Returns [`ReviewCsvError`] when a comment cannot be written in a
    /// form the reader would accept back.
    pub(crate) fn export_csv(&self, course: &Course) -> Result<Vec<u8>, ReviewCsvError> {
        write_review_csv(&self.export_rows(course))
    }

    /// The autosave payload: name and own comments as JSON.
    #[must_use]
    pub(crate) fn payload_json(&self) -> Option<String> {
        let saved = SavedReview {
            name: self.name.clone(),
            own: self.own_comments(),
        };
        serde_json::to_string(&saved).ok()
    }

    /// Autosave to browser storage (web only; elsewhere a no-op that keeps
    /// `storage_ok` as it was). A failed write marks storage unavailable.
    pub(crate) fn persist(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            self.persist_with(save_saved_text);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = self.payload_json();
        }
    }
}

/// The display label for a slide id, as the engine writes it: `Slide 3:
/// Title` in play order, the title or id for another slide, and empty when
/// the slide is gone.
#[must_use]
pub(crate) fn slide_label(course: &Course, slide_id: &str) -> String {
    label_with_prefix(course, slide_id, "Slide")
}

pub(crate) fn ui_slide_label(course: &Course, slide_id: &str) -> String {
    label_with_prefix(course, slide_id, course.chrome_string("slide"))
}

fn label_with_prefix(course: &Course, slide_id: &str, prefix: &str) -> String {
    if let Some(index) = course.slide_index(slide_id) {
        let title = course
            .slides()
            .nth(index)
            .map_or("", |slide| slide.title.as_str());
        let name = if title.trim().is_empty() {
            slide_id
        } else {
            title.trim()
        };
        return format!("{prefix} {}: {}", index.saturating_add(1), name);
    }
    course.slide(slide_id).map_or_else(String::new, |slide| {
        if slide.title.trim().is_empty() {
            slide.id.clone()
        } else {
            slide.title.trim().to_owned()
        }
    })
}

/// Read a saved payload. Oversized, malformed or hostile content reads as
/// nothing saved; individual bad comments are dropped, never fatal.
#[must_use]
pub(crate) fn parse_saved(text: &str) -> Option<SavedReview> {
    if text.len() > MAX_SAVED_BYTES {
        return None;
    }
    let saved: SavedReview = serde_json::from_str(text).ok()?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut own = Vec::new();
    for comment in saved.own {
        if own.len() >= MAX_COMMENTS {
            break;
        }
        if !valid_saved_comment(&comment) || !seen.insert(comment.id.clone()) {
            continue;
        }
        own.push(comment);
    }
    Some(SavedReview {
        name: clamp_name(&saved.name),
        own,
    })
}

fn valid_saved_comment(comment: &Comment) -> bool {
    !comment.id.trim().is_empty()
        && comment.id.chars().count() <= MAX_COMMENT_ID_CHARS
        && !comment.slide_id.trim().is_empty()
        && !comment.text.trim().is_empty()
        && comment.text.len() <= MAX_COMMENT_TEXT_BYTES
        && comment.reviewer.len() <= MAX_COMMENT_REVIEWER_BYTES
        && comment.date.chars().count() <= MAX_COMMENT_DATE_CHARS
        && comment.x.is_none_or(f64::is_finite)
        && comment.y.is_none_or(f64::is_finite)
        && !has_bad_control(&comment.id)
        && !has_bad_control(&comment.text)
        && !has_bad_control(&comment.reviewer)
}

fn has_bad_control(text: &str) -> bool {
    text.chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
}

fn clamp_name(name: &str) -> String {
    let trimmed = name.trim();
    let mut out = String::new();
    let mut bytes = 0usize;
    for ch in trimmed.chars() {
        if bytes.saturating_add(ch.len_utf8()) > MAX_COMMENT_REVIEWER_BYTES {
            break;
        }
        bytes = bytes.saturating_add(ch.len_utf8());
        out.push(ch);
    }
    out
}

fn clamp_date(date: &str) -> String {
    date.chars().take(MAX_COMMENT_DATE_CHARS).collect()
}

/// Group pin screen positions that overlap (within `radius` of a group's
/// first pin), in first-seen order, so overlapping pins can show one
/// numbered pin with a count instead of hiding any of them.
#[must_use]
pub(crate) fn group_pins(points: &[(f32, f32)], radius: f32) -> Vec<Vec<usize>> {
    if !radius.is_finite() || radius <= 0.0 {
        return points
            .iter()
            .enumerate()
            .map(|(index, _)| vec![index])
            .collect();
    }
    let limit = radius * radius;
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (index, &(x, y)) in points.iter().enumerate() {
        let mut placed = false;
        for group in &mut groups {
            let Some(&first) = group.first() else {
                continue;
            };
            let Some(&(fx, fy)) = points.get(first) else {
                continue;
            };
            let dx = x - fx;
            let dy = y - fy;
            if dx * dx + dy * dy <= limit {
                group.push(index);
                placed = true;
                break;
            }
        }
        if !placed {
            groups.push(vec![index]);
        }
    }
    groups
}

/// Which left-out media file a picked file is, if any. The picker hands
/// back paths relative to the folder the reviewer chose, which may be the
/// course folder (`media/…`), the media folder itself, or just the file
/// names when files were picked one by one.
#[must_use]
pub(crate) fn match_picked_file(picked: &str, external: &[String]) -> Option<String> {
    let normalized = picked.replace('\\', "/");
    let normalized = normalized.trim_start_matches("./");
    let key = if let Some(key) = normalized.strip_prefix("media/") {
        key
    } else if let Some((_, rest)) = normalized.split_once('/') {
        rest.strip_prefix("media/")?
    } else {
        normalized
    };
    external.iter().find(|src| src.as_str() == key).cloned()
}

/// ISO 8601 text (`YYYY-MM-DDTHH:MM:SSZ`, UTC) for a Unix time in seconds.
/// Out-of-range values read as the epoch rather than failing.
#[must_use]
pub(crate) fn iso8601_from_unix_secs(secs: i64) -> String {
    let secs = secs.max(0);
    let date = coursecraft_logic::civil_date(secs);
    let date = if date.is_empty() {
        "1970-01-01".to_owned()
    } else {
        date
    };
    let day_secs = u64::try_from(secs.rem_euclid(86_400)).unwrap_or(0);
    format!(
        "{date}T{:02}:{:02}:{:02}Z",
        day_secs / 3600,
        (day_secs % 3600) / 60,
        day_secs % 60
    )
}

// ------------------------------------------------------------ browser glue

/// Whether `window.__coursecraftReview` is present (web only).
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn has_embedded_review() -> bool {
    review_window().is_some()
}

/// Whether this page is a review copy (web only).
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn is_review_page(meta: Option<&str>) -> bool {
    is_review_page_with(meta, has_embedded_review())
}

#[cfg(target_arch = "wasm32")]
fn review_window() -> Option<eframe::wasm_bindgen::JsValue> {
    let window = web_sys::window()?;
    let review = js_sys::Reflect::get(
        window.as_ref(),
        &eframe::wasm_bindgen::JsValue::from_str("__coursecraftReview"),
    )
    .ok()?;
    (!review.is_null() && !review.is_undefined()).then_some(review)
}

/// Return missing immediately until the reviewer supplies this file.
#[cfg(target_arch = "wasm32")]
pub(crate) fn missing_media(src: &str) -> bool {
    use eframe::wasm_bindgen::JsValue;
    let Some(review) = review_window() else {
        return false;
    };
    let key = JsValue::from_str(src);
    !["media", "folderMedia"].iter().any(|map| {
        js_sys::Reflect::get(&review, &JsValue::from_str(map))
            .ok()
            .is_some_and(|values| js_sys::Reflect::has(&values, &key).unwrap_or(false))
    })
}

/// The media srcs a review page left out of the file (web only).
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn external_media_from_window() -> Vec<String> {
    let Some(review) = review_window() else {
        return Vec::new();
    };
    let Ok(list) = js_sys::Reflect::get(
        &review,
        &eframe::wasm_bindgen::JsValue::from_str("externalMedia"),
    ) else {
        return Vec::new();
    };
    let array = js_sys::Array::from(&list);
    let mut out = Vec::new();
    for index in 0..array.length().min(10_000) {
        let Some(src) = array.get(index).as_string() else {
            continue;
        };
        if coursecraft_course::is_safe_media_path(&src) {
            out.push(src);
        }
    }
    out
}

#[cfg(target_arch = "wasm32")]
fn browser_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Whether a write to browser storage works right now. Private windows and
/// disabled storage fail the probe; the caller then warns the reviewer
/// that comments last only until the page closes.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn probe_storage() -> bool {
    let Some(storage) = browser_storage() else {
        return false;
    };
    const PROBE_KEY: &str = "coursecraft:review:probe";
    if storage.set_item(PROBE_KEY, "1").is_err() {
        return false;
    }
    let _ = storage.remove_item(PROBE_KEY);
    true
}

#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn load_saved_text(key: &str) -> Option<String> {
    browser_storage()?
        .get_item(key)
        .ok()
        .flatten()
        .filter(|text| !text.is_empty())
}

/// Write `text` under `key`; false when storage refused it.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn save_saved_text(key: &str, text: &str) -> bool {
    let Some(storage) = browser_storage() else {
        return false;
    };
    storage.set_item(key, text).is_ok()
}

/// Resolve packaged paths without navigating to neighbouring files.
#[cfg(target_arch = "wasm32")]
pub(crate) fn local_url(path: &str) -> Option<String> {
    use eframe::wasm_bindgen::{JsCast as _, JsValue};
    let review = review_window()?;
    let resolve = js_sys::Reflect::get(&review, &JsValue::from_str("resolve"))
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()?;
    resolve
        .call1(&review, &JsValue::from_str(path))
        .ok()?
        .as_string()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn mount_frame(frame: &web_sys::HtmlElement, path: &str, fallback: &str) -> Option<()> {
    use eframe::wasm_bindgen::{JsCast as _, JsValue};
    let review = review_window()?;
    let mount = js_sys::Reflect::get(&review, &JsValue::from_str("mount"))
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()?;
    mount
        .call3(
            &review,
            frame.as_ref(),
            &JsValue::from_str(path),
            &JsValue::from_str(fallback),
        )
        .ok()?;
    Some(())
}

/// Save `bytes` as a CSV download through a Blob.
#[cfg(target_arch = "wasm32")]
pub(crate) fn download_csv(bytes: &[u8]) {
    use eframe::wasm_bindgen::JsCast as _;

    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::new();
    parts.push(&array);
    let Ok(blob) = web_sys::Blob::new_with_u8_array_sequence(&parts) else {
        return;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
        return;
    };
    let Ok(element) = document.create_element("a") else {
        return;
    };
    let Ok(anchor) = element.dyn_into::<web_sys::HtmlAnchorElement>() else {
        return;
    };
    let _ = anchor.set_href(&url);
    let _ = anchor.set_download("review-comments.csv");
    if let Some(body) = document.body() {
        let _ = body.append_child(&anchor);
    }
    anchor.click();
    anchor.remove();
    // The object URL is deliberately not revoked here: revoking right
    // after the click can cancel the download in some browsers. It lasts
    // until the page closes, like the picker's media URLs.
}

thread_local! {
    /// Media srcs matched by the latest course-folder pick, waiting for
    /// the player to retry their fetches.
    static FOLDER_PICKED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Take the media srcs matched by the latest pick, if any (web only).
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn take_folder_picked() -> Vec<String> {
    FOLDER_PICKED.with(|slot| {
        slot.try_borrow_mut()
            .map_or_else(|_| Vec::new(), |mut slot| std::mem::take(&mut *slot))
    })
}

/// Open the browser file picker on a folder and hand the picked files'
/// object URLs to the review page's `folderMedia` map, so fetches and
/// streamed media serve from disk. Matched srcs queue in
/// [`take_folder_picked`] for a fetch retry.
#[cfg(target_arch = "wasm32")]
pub(crate) fn open_folder_picker(external: &[String], ctx: &egui::Context) {
    use eframe::wasm_bindgen::{JsCast as _, closure::Closure};

    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(element) = document.create_element("input") else {
        return;
    };
    let Ok(input) = element.dyn_into::<web_sys::HtmlInputElement>() else {
        return;
    };
    let _ = input.set_attribute("type", "file");
    let _ = input.set_attribute("multiple", "");
    let _ = input.set_attribute("webkitdirectory", "");
    let _ = input.style().set_property("display", "none");
    if let Some(body) = document.body() {
        let _ = body.append_child(&input);
    }
    let wanted: Vec<String> = external.to_vec();
    let repaint = ctx.clone();
    let input_for_picked = input.clone();
    let closure = Closure::<dyn FnMut()>::wrap(Box::new(move || {
        let Some(files) = input_for_picked.files() else {
            return;
        };
        let Some(review) = review_window() else {
            return;
        };
        let folder_media = js_sys::Reflect::get(
            &review,
            &eframe::wasm_bindgen::JsValue::from_str("folderMedia"),
        )
        .ok()
        .filter(|value| !value.is_null() && !value.is_undefined())
        .unwrap_or_else(|| {
            let map = js_sys::Object::new();
            let _ = js_sys::Reflect::set(
                &review,
                &eframe::wasm_bindgen::JsValue::from_str("folderMedia"),
                &map,
            );
            map.into()
        });
        let mut matched = Vec::new();
        for index in 0..files.length() {
            let Some(file) = files.item(index) else {
                continue;
            };
            let picked = js_sys::Reflect::get(
                file.as_ref(),
                &eframe::wasm_bindgen::JsValue::from_str("webkitRelativePath"),
            )
            .ok()
            .and_then(|value| value.as_string())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| file.name());
            let Some(src) = match_picked_file(&picked, &wanted) else {
                continue;
            };
            let Ok(url) = web_sys::Url::create_object_url_with_blob(&file) else {
                continue;
            };
            if js_sys::Reflect::set(
                &folder_media,
                &eframe::wasm_bindgen::JsValue::from_str(&src),
                &eframe::wasm_bindgen::JsValue::from_str(&url),
            )
            .unwrap_or(false)
            {
                matched.push(src);
            } else {
                let _ = web_sys::Url::revoke_object_url(&url);
            }
        }
        if !matched.is_empty() {
            FOLDER_PICKED.with(|slot| {
                if let Ok(mut slot) = slot.try_borrow_mut() {
                    slot.extend(matched);
                }
            });
            repaint.request_repaint();
        }
        input_for_picked.remove();
    }));
    let _ = input.add_event_listener_with_callback(
        "change",
        closure.as_ref().unchecked_ref::<js_sys::Function>(),
    );
    // The listener must outlive the click; the page owns it from here.
    closure.forget();
    input.click();
}

#[cfg(test)]
mod tests;
