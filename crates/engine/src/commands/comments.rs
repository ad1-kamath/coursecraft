//! Review comments (`comment.*`, `comments.import_csv`, `comments.export_csv`).
//!
//! Comments live on the course header (`Course::comments`), so every command
//! here runs in the course-header undo scope: one undo step per action, and
//! one for a whole CSV import batch. CSV reading and writing is
//! `coursecraft-format`'s review CSV (see `docs/spec/review-csv.md`); merging
//! is done here.

use std::collections::{BTreeMap, BTreeSet};

use coursecraft_course::{
    Comment, CommentStatus, MAX_COMMENT_DATE_CHARS, MAX_COMMENT_ID_CHARS,
    MAX_COMMENT_REVIEWER_BYTES, MAX_COMMENT_TEXT_BYTES, MAX_COMMENTS,
};
use coursecraft_format::review_csv::{
    MAX_REVIEW_CSV_BYTES, ReviewCommentRow, ReviewCsvError, ReviewStatus, course_version_of,
    parse_review_csv, random_comment_id, write_review_csv,
};
use serde_json::{Value as Json, json};

use super::{bad, keep_valid, opt, req};
use crate::{EngineError, Result, Session};

/// Largest number of CSV texts accepted in one import.
const MAX_IMPORT_FILES: usize = 100;

fn has_bad_control(text: &str) -> bool {
    text.chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\r' | '\n'))
}

fn check_text(cmd: &str, key: &str, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(bad(cmd, format!("`{key}` must not be empty")));
    }
    if text.len() > MAX_COMMENT_TEXT_BYTES {
        return Err(bad(
            cmd,
            format!("`{key}` is longer than {MAX_COMMENT_TEXT_BYTES} bytes"),
        ));
    }
    if has_bad_control(text) {
        return Err(bad(
            cmd,
            format!("`{key}` must not contain control characters"),
        ));
    }
    Ok(())
}

fn check_capped(
    cmd: &str,
    key: &str,
    text: &str,
    max_bytes: usize,
    max_chars: usize,
) -> Result<()> {
    if text.len() > max_bytes || text.chars().count() > max_chars {
        return Err(bad(cmd, format!("`{key}` is too long")));
    }
    if has_bad_control(text) {
        return Err(bad(
            cmd,
            format!("`{key}` must not contain control characters"),
        ));
    }
    Ok(())
}

fn check_position(cmd: &str, key: &str, value: Option<f64>) -> Result<()> {
    if value.is_some_and(|v| !v.is_finite()) {
        return Err(bad(cmd, format!("`{key}` must be a finite number")));
    }
    Ok(())
}

fn parse_status(cmd: &str, text: &str) -> Result<CommentStatus> {
    // Commands are stricter than the CSV reader, where an empty status
    // cell means open: an explicit empty status here is a mistake.
    if text.trim().is_empty() {
        return Err(bad(
            cmd,
            "status must not be empty; use open, fixed, or won't fix",
        ));
    }
    CommentStatus::parse(text).ok_or_else(|| {
        bad(
            cmd,
            format!("status {text:?} is not open, fixed, or won't fix"),
        )
    })
}

fn comment_json(comment: &Comment) -> Result<Json> {
    serde_json::to_value(comment)
        .map_err(|e| EngineError::Invalid(format!("comment cannot be written: {e}")))
}

fn fresh_comment_id(s: &Session) -> Result<String> {
    random_comment_id()
        .filter(|id| {
            !s.course
                .comments
                .iter()
                .any(|c| c.id == *id || c.reply_to.as_ref() == Some(id))
        })
        .ok_or_else(|| EngineError::Invalid("could not generate a unique comment id".into()))
}

fn require_room(cmd: &str, s: &Session) -> Result<()> {
    if s.course.comments.len() >= MAX_COMMENTS {
        return Err(bad(
            cmd,
            format!("the course already holds the maximum of {MAX_COMMENTS} comments"),
        ));
    }
    Ok(())
}

/// The layer id from params: `None` for an absent or null `layer_id`, and for
/// an empty string (the base slide).
fn layer_param(cmd: &str, p: &Json) -> Result<Option<String>> {
    match opt::<String>(cmd, p, "layer_id")? {
        Some(text) => {
            check_capped(cmd, "layer_id", &text, 512, MAX_COMMENT_ID_CHARS)?;
            let text = text.trim().to_owned();
            Ok((!text.is_empty()).then_some(text))
        }
        None => Ok(None),
    }
}

fn check_layer(cmd: &str, s: &Session, slide_id: &str, layer_id: Option<&str>) -> Result<()> {
    if let Some(layer) = layer_id
        && let Some(slide) = s.course.slide(slide_id)
        && !slide.layers.iter().any(|l| l.id == layer)
    {
        return Err(bad(
            cmd,
            format!("layer {layer:?} is not on slide {slide_id:?}"),
        ));
    }
    Ok(())
}

fn reviewer_param(cmd: &str, p: &Json) -> Result<String> {
    let reviewer: Option<String> = opt(cmd, p, "reviewer")?;
    let reviewer = reviewer.unwrap_or_default();
    check_capped(
        cmd,
        "reviewer",
        &reviewer,
        MAX_COMMENT_REVIEWER_BYTES,
        MAX_COMMENT_REVIEWER_BYTES,
    )?;
    Ok(reviewer)
}

fn date_param(cmd: &str, p: &Json) -> Result<String> {
    let raw: String = opt(cmd, p, "date")?.unwrap_or_default();
    if has_bad_control(&raw) {
        return Err(bad(cmd, "`date` must not contain control characters"));
    }
    // The CSV reader trims the date column, so trim here too: a stored
    // padded date would otherwise change (and outrank itself) on the
    // export then re-import round trip.
    let date = raw.trim().to_owned();
    check_capped(cmd, "date", &date, 512, MAX_COMMENT_DATE_CHARS)?;
    Ok(date)
}

/// A source course field (`course_id` / `course_version`): the CSV reader
/// trims these columns, so stored values are trimmed on the way in too.
fn source_field(value: String) -> String {
    value.trim().to_owned()
}

fn course_id_param(cmd: &str, p: &Json, default: &str) -> Result<String> {
    let value = match opt::<String>(cmd, p, "course_id")? {
        Some(raw) => {
            if has_bad_control(&raw) {
                return Err(bad(cmd, "`course_id` must not contain control characters"));
            }
            let trimmed = source_field(raw);
            check_capped(cmd, "course_id", &trimmed, 512, MAX_COMMENT_ID_CHARS)?;
            trimmed
        }
        None => String::new(),
    };
    if value.is_empty() {
        Ok(default.to_owned())
    } else {
        Ok(value)
    }
}

fn course_version_param(cmd: &str, p: &Json) -> Result<String> {
    let raw = opt::<String>(cmd, p, "course_version")?.unwrap_or_default();
    if has_bad_control(&raw) {
        return Err(bad(
            cmd,
            "`course_version` must not contain control characters",
        ));
    }
    let value = source_field(raw);
    check_capped(
        cmd,
        "course_version",
        &value,
        MAX_COMMENT_REVIEWER_BYTES,
        MAX_COMMENT_REVIEWER_BYTES,
    )?;
    Ok(value)
}

fn position_params(cmd: &str, p: &Json) -> Result<(Option<f64>, Option<f64>, Option<u64>)> {
    let x: Option<f64> = opt(cmd, p, "x")?;
    let y: Option<f64> = opt(cmd, p, "y")?;
    let time_ms: Option<u64> = opt(cmd, p, "time_ms")?;
    check_position(cmd, "x", x)?;
    check_position(cmd, "y", y)?;
    Ok((x, y, time_ms))
}

/// `comment.add`: pin a new top-level comment on a slide.
pub(super) fn comment_add(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "comment.add";
    let was_valid = s.is_playable();
    require_room(C, s)?;
    let slide_id: String = req(C, p, "slide_id")?;
    let slide_id = slide_id.trim().to_owned();
    if slide_id.is_empty() {
        return Err(bad(C, "`slide_id` must not be empty"));
    }
    if s.course.slide(&slide_id).is_none() {
        return Err(EngineError::NotFound(format!(
            "slide {slide_id:?} does not exist"
        )));
    }
    let text: String = req(C, p, "text")?;
    check_text(C, "text", &text)?;
    let layer_id = layer_param(C, p)?;
    check_layer(C, s, &slide_id, layer_id.as_deref())?;
    let (x, y, time_ms) = position_params(C, p)?;
    let status = match opt::<String>(C, p, "status")? {
        Some(text) => parse_status(C, &text)?,
        None => CommentStatus::Open,
    };
    let round: Option<u32> = opt(C, p, "round")?;
    if round == Some(0) {
        return Err(bad(C, "`round` must be at least 1"));
    }
    let id = match opt::<String>(C, p, "id")? {
        Some(id) => {
            let id = id.trim().to_owned();
            if id.is_empty() || id.chars().count() > MAX_COMMENT_ID_CHARS || has_bad_control(&id) {
                return Err(bad(
                    C,
                    "`id` must be 1..=128 characters with no control characters",
                ));
            }
            if s.course.comment(&id).is_some() {
                return Err(bad(C, format!("a comment with id {id:?} already exists")));
            }
            id
        }
        None => fresh_comment_id(s)?,
    };
    let source_course_id = course_id_param(C, p, &s.course.id)?;
    let source_course_version = course_version_param(C, p)?;
    let comment = Comment {
        id,
        reply_to: None,
        slide_id,
        layer_id,
        x,
        y,
        time_ms,
        reviewer: reviewer_param(C, p)?,
        date: date_param(C, p)?,
        text,
        status,
        round: round.unwrap_or(1),
        source_course_id,
        source_course_version,
    };
    let out = comment_json(&comment)?;
    s.course.comments.push(comment);
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": s.course.comments.last().map_or("", |c| c.id.as_str()), "comment": out }))
}

/// `comment.reply`: add a comment that replies to an existing one. The reply
/// inherits the parent's slide, layer and round unless params give its own.
pub(super) fn comment_reply(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "comment.reply";
    let was_valid = s.is_playable();
    require_room(C, s)?;
    let parent_id: String = req(C, p, "reply_to")?;
    let parent_id = parent_id.trim().to_owned();
    let parent =
        s.course.comment(&parent_id).cloned().ok_or_else(|| {
            EngineError::NotFound(format!("comment {parent_id:?} does not exist"))
        })?;
    let text: String = req(C, p, "text")?;
    check_text(C, "text", &text)?;
    let slide_id: String = opt::<String>(C, p, "slide_id")?
        .map(|t| t.trim().to_owned())
        .unwrap_or_else(|| parent.slide_id.clone());
    if slide_id.trim().is_empty() {
        return Err(bad(C, "`slide_id` must not be empty"));
    }
    let layer_id = match p.get("layer_id") {
        Some(_) => layer_param(C, p)?,
        None => parent.layer_id.clone(),
    };
    if p.get("slide_id").is_some_and(|v| !v.is_null()) {
        if s.course.slide(&slide_id).is_none() {
            return Err(EngineError::NotFound(format!(
                "slide {slide_id:?} does not exist"
            )));
        }
        check_layer(C, s, &slide_id, layer_id.as_deref())?;
    }
    let (x, y, time_ms) = position_params(C, p)?;
    let id = match opt::<String>(C, p, "id")? {
        Some(id) => {
            let id = id.trim().to_owned();
            if id.is_empty() || id.chars().count() > MAX_COMMENT_ID_CHARS || has_bad_control(&id) {
                return Err(bad(
                    C,
                    "`id` must be 1..=128 characters with no control characters",
                ));
            }
            if s.course.comment(&id).is_some() {
                return Err(bad(C, format!("a comment with id {id:?} already exists")));
            }
            id
        }
        None => fresh_comment_id(s)?,
    };
    if id == parent_id {
        return Err(bad(C, "a comment must not reply to itself"));
    }
    let status = match opt::<String>(C, p, "status")? {
        Some(text) => parse_status(C, &text)?,
        None => CommentStatus::Open,
    };
    let round: Option<u32> = opt(C, p, "round")?;
    if round == Some(0) {
        return Err(bad(C, "`round` must be at least 1"));
    }
    let source_course_id = course_id_param(C, p, &s.course.id)?;
    let source_course_version = course_version_param(C, p)?;
    let comment = Comment {
        id,
        reply_to: Some(parent_id),
        slide_id,
        layer_id,
        x,
        y,
        time_ms,
        reviewer: reviewer_param(C, p)?,
        date: date_param(C, p)?,
        text,
        status,
        round: round.unwrap_or(parent.round),
        source_course_id,
        source_course_version,
    };
    let out = comment_json(&comment)?;
    s.course.comments.push(comment);
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": s.course.comments.last().map_or("", |c| c.id.as_str()), "comment": out }))
}

/// Whether params carry `key` at all (present and not null).
fn present(p: &Json, key: &str) -> bool {
    p.get(key).is_some_and(|v| !v.is_null())
}

/// `comment.update`: edit a comment's text and pin. Absent fields keep their
/// value; `x`, `y`, `time_ms` and `layer_id` set to null clear that part.
pub(super) fn comment_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "comment.update";
    let was_valid = s.is_playable();
    let id: String = req(C, p, "id")?;
    if s.course.comment(&id).is_none() {
        return Err(EngineError::NotFound(format!(
            "comment {id:?} does not exist"
        )));
    }
    if present(p, "text") {
        let text: String = req(C, p, "text")?;
        check_text(C, "text", &text)?;
    }
    if present(p, "reviewer") {
        reviewer_param(C, p)?;
    }
    if present(p, "date") {
        date_param(C, p)?;
    }
    if present(p, "round") {
        let round: u32 = req(C, p, "round")?;
        if round == 0 {
            return Err(bad(C, "`round` must be at least 1"));
        }
    }
    if present(p, "status") {
        let status: String = req(C, p, "status")?;
        parse_status(C, &status)?;
    }
    let current = s
        .course
        .comment(&id)
        .cloned()
        .ok_or_else(|| EngineError::NotFound(format!("comment {id:?} does not exist")))?;
    let new_slide: Option<String> = if present(p, "slide_id") {
        let slide_id: String = req(C, p, "slide_id")?;
        let slide_id = slide_id.trim().to_owned();
        if slide_id.is_empty() {
            return Err(bad(C, "`slide_id` must not be empty"));
        }
        // Naming the slide the comment already has is not a move, so a
        // deleted slide does not block editing the comment.
        if slide_id != current.slide_id && s.course.slide(&slide_id).is_none() {
            return Err(EngineError::NotFound(format!(
                "slide {slide_id:?} does not exist"
            )));
        }
        Some(slide_id)
    } else {
        None
    };
    let new_layer: Option<Option<String>> = if p.get("layer_id").is_some() {
        Some(layer_param(C, p)?)
    } else {
        None
    };
    let (x, y, time_ms) = position_params(C, p)?;
    // Only changing the anchor validates it: editing text, status or any
    // other field must still work when the layer (or slide) the comment
    // sits on was deleted, which validation keeps as a warning.
    let slide_changed = new_slide
        .as_deref()
        .is_some_and(|slide| slide != current.slide_id);
    let layer_changed = new_layer
        .as_ref()
        .is_some_and(|layer| layer != &current.layer_id);
    if slide_changed || layer_changed {
        let target_slide = new_slide.as_deref().unwrap_or(current.slide_id.as_str());
        let target_layer = new_layer.clone().unwrap_or(current.layer_id.clone());
        check_layer(C, s, target_slide, target_layer.as_deref())?;
    }
    let comment = s
        .course
        .comment_mut(&id)
        .ok_or_else(|| EngineError::NotFound(format!("comment {id:?} does not exist")))?;
    if present(p, "text") {
        comment.text = req(C, p, "text")?;
    }
    if present(p, "reviewer") {
        comment.reviewer = reviewer_param(C, p)?;
    }
    if present(p, "date") {
        comment.date = date_param(C, p)?;
    }
    if present(p, "slide_id")
        && let Some(slide_id) = new_slide
    {
        comment.slide_id = slide_id;
    }
    if let Some(layer) = new_layer {
        comment.layer_id = layer;
    }
    if p.get("x").is_some() {
        comment.x = x;
    }
    if p.get("y").is_some() {
        comment.y = y;
    }
    if p.get("time_ms").is_some() {
        comment.time_ms = time_ms;
    }
    if present(p, "status") {
        let status: String = req(C, p, "status")?;
        comment.status = parse_status(C, &status)?;
    }
    if present(p, "round") {
        comment.round = req(C, p, "round")?;
    }
    let out = comment_json(comment)?;
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id, "comment": out }))
}

/// `comment.set_status`: set a comment's status.
pub(super) fn comment_set_status(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "comment.set_status";
    let was_valid = s.is_playable();
    let id: String = req(C, p, "id")?;
    let status_text: String = req(C, p, "status")?;
    let status = parse_status(C, &status_text)?;
    let comment = s
        .course
        .comment_mut(&id)
        .ok_or_else(|| EngineError::NotFound(format!("comment {id:?} does not exist")))?;
    if comment.status == status {
        s.skip_undo = true;
        return Ok(json!({ "id": id, "status": status.as_str(), "changed": false }));
    }
    comment.status = status;
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id, "status": status.as_str(), "changed": true }))
}

/// `comment.delete`: remove a comment. Replies to it stay, pointing at the
/// deleted id.
pub(super) fn comment_delete(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "comment.delete";
    let was_valid = s.is_playable();
    let id: String = req(C, p, "id")?;
    let index = s
        .course
        .comments
        .iter()
        .position(|c| c.id == id)
        .ok_or_else(|| EngineError::NotFound(format!("comment {id:?} does not exist")))?;
    s.course.comments.remove(index);
    keep_valid(s, was_valid)?;
    Ok(json!({ "deleted": id }))
}

fn status_to_review(status: CommentStatus) -> ReviewStatus {
    match status {
        CommentStatus::Open => ReviewStatus::Open,
        CommentStatus::Fixed => ReviewStatus::Fixed,
        CommentStatus::WontFix => ReviewStatus::WontFix,
    }
}

fn status_from_review(status: ReviewStatus) -> CommentStatus {
    match status {
        ReviewStatus::Open => CommentStatus::Open,
        ReviewStatus::Fixed => CommentStatus::Fixed,
        ReviewStatus::WontFix => CommentStatus::WontFix,
    }
}

/// The `slide` display label for an exported row: `Slide 3: Title` for a
/// slide in play order, the slide title or id for another slide, and empty
/// when the slide was deleted.
fn slide_label(s: &Session, slide_id: &str) -> String {
    if let Some(index) = s.course.slide_index(slide_id) {
        let slide = s.course.slides().nth(index);
        let title = slide.map_or("", |sl| sl.title.as_str());
        let name = if title.trim().is_empty() {
            slide_id
        } else {
            title.trim()
        };
        return format!("Slide {}: {}", index.saturating_add(1), name);
    }
    s.course.slide(slide_id).map_or_else(String::new, |slide| {
        if slide.title.trim().is_empty() {
            slide.id.clone()
        } else {
            slide.title.trim().to_owned()
        }
    })
}

fn comment_to_row(s: &Session, comment: &Comment) -> ReviewCommentRow {
    // The reader trims the id-like fields, date and source fields, so
    // export writes them trimmed too: re-importing an export then finds
    // every field already as the reader returns it and changes nothing,
    // even for a comment loaded from JSON with padded fields. Text
    // fields (reviewer, comment) are kept exact on both sides.
    let course_id = comment.source_course_id.trim();
    let course_version = comment.source_course_version.trim();
    ReviewCommentRow {
        id: comment.id.trim().to_owned(),
        reply_to: comment
            .reply_to
            .as_deref()
            .unwrap_or_default()
            .trim()
            .to_owned(),
        slide_id: comment.slide_id.trim().to_owned(),
        slide: slide_label(s, &comment.slide_id),
        layer: comment
            .layer_id
            .as_deref()
            .unwrap_or_default()
            .trim()
            .to_owned(),
        x: comment.x,
        y: comment.y,
        time_ms: comment.time_ms,
        reviewer: comment.reviewer.clone(),
        date: comment.date.trim().to_owned(),
        comment: comment.text.clone(),
        status: status_to_review(comment.status),
        course_id: if course_id.is_empty() {
            s.course.id.clone()
        } else {
            course_id.to_owned()
        },
        course_version: if course_version.is_empty() {
            course_version_of(&s.course)
        } else {
            course_version.to_owned()
        },
    }
}

/// `comments.export_csv`: every valid comment as a review CSV (see
/// `docs/spec/review-csv.md`). Does not change the course. If a hand-edited
/// `course.json` holds an invalid comment row, that row is isolated and
/// reported in `skipped` so one corrupt comment never blocks exporting the
/// rest.
pub(super) fn comments_export_csv(s: &mut Session, _p: &Json) -> Result<Json> {
    let rows: Vec<ReviewCommentRow> = s
        .course
        .comments
        .iter()
        .map(|comment| comment_to_row(s, comment))
        .collect();
    match write_review_csv(&rows) {
        Ok(bytes) => {
            let csv = String::from_utf8(bytes)
                .map_err(|e| EngineError::Invalid(format!("comments cannot be exported: {e}")))?;
            Ok(json!({
                "csv": csv,
                "count": rows.len(),
                "skipped": [],
                "skipped_count": 0,
            }))
        }
        Err(whole_err) => {
            let mut valid_rows = Vec::with_capacity(rows.len());
            let mut skipped = Vec::new();
            let mut skipped_count = 0usize;
            for row in rows {
                match write_review_csv(std::slice::from_ref(&row)) {
                    Ok(_) => valid_rows.push(row),
                    Err(row_err) => {
                        skipped_count = skipped_count.saturating_add(1);
                        if skipped.len() < 1000 {
                            skipped.push(json!({
                                "id": row.id,
                                "message": row_err.to_string(),
                            }));
                        }
                    }
                }
            }
            if skipped_count == 0 {
                return Err(EngineError::Invalid(format!(
                    "comments cannot be exported: {whole_err}"
                )));
            }
            let bytes = write_review_csv(&valid_rows)
                .map_err(|e| EngineError::Invalid(format!("comments cannot be exported: {e}")))?;
            let csv = String::from_utf8(bytes)
                .map_err(|e| EngineError::Invalid(format!("comments cannot be exported: {e}")))?;
            Ok(json!({
                "csv": csv,
                "count": valid_rows.len(),
                "skipped": skipped,
                "skipped_count": skipped_count,
            }))
        }
    }
}

fn version_is_older(version: &str, current: &str) -> bool {
    fn components(value: &str) -> Option<Vec<u64>> {
        let mut parts = value
            .trim()
            .split('.')
            .map(|p| p.parse().ok())
            .collect::<Option<Vec<_>>>()?;
        while parts.last() == Some(&0) {
            parts.pop();
        }
        Some(parts)
    }
    matches!((components(version), components(current)), (Some(a), Some(b)) if a < b)
}

fn import_texts<'a>(cmd: &str, p: &'a Json) -> Result<Vec<&'a str>> {
    let files = match (p.get("csvs"), p.get("csv")) {
        (Some(Json::Array(files)), _) | (None, Some(Json::Array(files))) => files.as_slice(),
        (None, Some(file @ Json::String(_))) => std::slice::from_ref(file),
        _ => return Err(bad(cmd, "expected CSV text or array of texts")),
    };
    if files.len() > MAX_IMPORT_FILES {
        return Err(bad(cmd, "too many CSV files"));
    }
    let mut remaining = MAX_REVIEW_CSV_BYTES;
    files
        .iter()
        .map(|file| {
            let text = file.as_str().ok_or_else(|| bad(cmd, "expected CSV text"))?;
            remaining = remaining
                .checked_sub(text.len())
                .ok_or_else(|| bad(cmd, "CSV batch too large"))?;
            Ok(text)
        })
        .collect()
}

fn reply_cycle(
    row: &ReviewCommentRow,
    comments: &[Comment],
    index: &BTreeMap<String, usize>,
) -> bool {
    let mut parent = row.reply_to.as_str();
    for _ in 0..=comments.len() {
        if parent == row.id {
            return true;
        }
        let Some(next) = index
            .get(parent)
            .and_then(|i| comments.get(*i))
            .and_then(|c| c.reply_to.as_deref())
            .map(str::trim)
        else {
            return false;
        };
        parent = next;
    }
    true
}

fn row_problem(row: &ReviewCommentRow) -> Option<String> {
    if row.course_id.chars().count() > MAX_COMMENT_ID_CHARS
        || row.course_version.len() > MAX_COMMENT_REVIEWER_BYTES
    {
        return Some("source course id or version is too long".into());
    }
    if row.id.chars().count() > MAX_COMMENT_ID_CHARS || has_bad_control(&row.id) {
        return Some("the comment_id is too long or contains control characters".to_owned());
    }
    if row.comment.trim().is_empty() {
        return Some("the comment cell is empty".to_owned());
    }
    if has_bad_control(&row.comment) {
        return Some("the comment contains control characters".to_owned());
    }
    if row.reviewer.len() > MAX_COMMENT_REVIEWER_BYTES || has_bad_control(&row.reviewer) {
        return Some("the reviewer name is too long or contains control characters".to_owned());
    }
    if row.date.chars().count() > MAX_COMMENT_DATE_CHARS || has_bad_control(&row.date) {
        return Some("the date is too long or contains control characters".to_owned());
    }
    None
}

/// Whether a parsed row and the stored comment agree on every field the CSV
/// carries (the round is not in a CSV and never counts as a change). Empty
/// stored `source_course_id` / `source_course_version` match the course's
/// fallback values that `comment_to_row` emits on export.
fn same_as_row(
    comment: &Comment,
    row: &ReviewCommentRow,
    course_id: &str,
    course_version: &str,
) -> bool {
    // The reader trims the id-like fields, date and source fields, so a
    // stored padded value counts as the same when its trimmed form is
    // what the row carries (see `comment_to_row`).
    let stored_course_id = comment.source_course_id.trim();
    let stored_course_version = comment.source_course_version.trim();
    let course_id_matches = if stored_course_id.is_empty() {
        row.course_id.is_empty() || row.course_id == course_id
    } else {
        stored_course_id == row.course_id
    };
    let course_version_matches = if stored_course_version.is_empty() {
        row.course_version.is_empty() || row.course_version == course_version
    } else {
        stored_course_version == row.course_version
    };
    comment.reply_to.as_deref().unwrap_or("").trim() == row.reply_to
        && comment.slide_id.trim() == row.slide_id
        && comment.layer_id.as_deref().unwrap_or("").trim() == row.layer
        && comment.x == row.x
        && comment.y == row.y
        && comment.time_ms == row.time_ms
        && comment.reviewer == row.reviewer
        && comment.date.trim() == row.date
        && comment.text == row.comment
        && comment.status == status_from_review(row.status)
        && course_id_matches
        && course_version_matches
}

fn apply_row(comment: &mut Comment, row: &ReviewCommentRow) {
    comment.reply_to = (!row.reply_to.is_empty()).then(|| row.reply_to.clone());
    comment.slide_id.clone_from(&row.slide_id);
    comment.layer_id = (!row.layer.is_empty()).then(|| row.layer.clone());
    comment.x = row.x;
    comment.y = row.y;
    comment.time_ms = row.time_ms;
    comment.reviewer.clone_from(&row.reviewer);
    comment.date.clone_from(&row.date);
    comment.text.clone_from(&row.comment);
    comment.status = status_from_review(row.status);
    comment.source_course_id.clone_from(&row.course_id);
    comment
        .source_course_version
        .clone_from(&row.course_version);
}

/// `comments.import_csv`: merge one or many review CSV texts into the course.
/// Merging is by comment id and never duplicates. A row identical to the
/// stored comment is unchanged; a different row replaces it only when its
/// date is strictly newer (valid RFC 3339 instants outrank missing or unparseable dates), so re-importing an
/// older round cannot undo edits made since. The whole batch is one undo
/// step. Returns a summary with counts and the rejected rows.
pub(super) fn comments_import_csv(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "comments.import_csv";
    let was_valid = s.is_playable();
    let texts = import_texts(C, p)?;
    if texts.is_empty() {
        return Err(bad(C, "no CSV text was given"));
    }
    let current = course_version_of(&s.course);
    let mut new_count = 0usize;
    let mut changed = 0usize;
    let mut unchanged = 0usize;
    let mut replies = 0usize;
    let mut slide_deleted = 0usize;
    let mut other_course = 0usize;
    let mut older_version = 0usize;
    let mut rejected = Vec::new();
    let mut omitted = 0usize;
    let mut rejected_count = 0usize;
    let mut reject = |problem: Json| {
        rejected_count += 1;
        if rejected.len() < 1000 {
            rejected.push(problem);
        }
    };
    let mut index_by_id: BTreeMap<String, usize> = BTreeMap::new();
    for (i, c) in s.course.comments.iter().enumerate() {
        index_by_id.entry(c.id.trim().to_owned()).or_insert(i);
    }
    // A new leaf cannot close a cycle. Avoid traversing every ancestor
    // for each successive row of a long thread.
    let mut parents: BTreeSet<_> = s
        .course
        .comments
        .iter()
        .filter_map(|c| c.reply_to.as_deref().map(|r| r.trim().to_owned()))
        .collect();
    for (file, text) in texts.iter().enumerate() {
        let parsed = match parse_review_csv(text.as_bytes()) {
            Ok(parsed) => parsed,
            Err(error) => {
                let mut problem = json!({ "file": file, "row": 0, "message": error.to_string() });
                match &error {
                    ReviewCsvError::MissingColumn(column) => {
                        problem["missing_column"] = json!(column)
                    }
                    ReviewCsvError::InvalidHeader(detail) => {
                        problem["invalid_header"] = json!(detail)
                    }
                    _ => {}
                }
                reject(problem);
                continue;
            }
        };
        omitted += parsed.error_count.saturating_sub(parsed.errors.len());
        for error in &parsed.errors {
            reject(json!({
                "file": file,
                "row": error.row,
                "message": error.message,
            }));
        }
        for (number, row) in parsed.row_numbers.iter().zip(&parsed.rows) {
            if row.comment.len() > MAX_COMMENT_TEXT_BYTES {
                reject(json!({
                    "file": file, "row": number, "max_comment_bytes": MAX_COMMENT_TEXT_BYTES,
                    "message": format!("the comment is longer than {MAX_COMMENT_TEXT_BYTES} bytes")
                }));
                continue;
            }
            if let Some(problem) = row_problem(row) {
                reject(json!({ "file": file, "row": number, "message": problem }));
                continue;
            }
            if row.reply_to == row.id
                || (!row.reply_to.is_empty()
                    && parents.contains(&row.id)
                    && reply_cycle(row, &s.course.comments, &index_by_id))
            {
                reject(json!({"file":file,"row":number,"message":"reply cycle or self-reply"}));
                continue;
            }
            let is_reply = !row.reply_to.is_empty();
            match index_by_id.get(row.id.as_str()).copied() {
                Some(index) => {
                    let stored = s
                        .course
                        .comments
                        .get(index)
                        .ok_or_else(|| EngineError::Invalid("comment index is stale".into()))?;
                    if same_as_row(stored, row, s.course.id.trim(), current.trim()) {
                        unchanged = unchanged.saturating_add(1);
                        continue;
                    }
                    // Keep the newest edit: a strictly newer date wins; an
                    // equal or older date leaves the stored comment alone.
                    if chrono::DateTime::parse_from_rfc3339(row.date.trim()).ok()
                        <= chrono::DateTime::parse_from_rfc3339(stored.date.trim()).ok()
                    {
                        unchanged = unchanged.saturating_add(1);
                        continue;
                    }
                    let stored = s
                        .course
                        .comments
                        .get_mut(index)
                        .ok_or_else(|| EngineError::Invalid("comment index is stale".into()))?;
                    apply_row(stored, row);
                    changed = changed.saturating_add(1);
                }
                None => {
                    if s.course.comments.len() >= MAX_COMMENTS {
                        reject(json!({
                            "file": file, "row": number,
                            "max_comments": MAX_COMMENTS,
                            "message": format!("the course already holds the maximum of {MAX_COMMENTS} comments")
                        }));
                        continue;
                    }
                    let round = if is_reply {
                        index_by_id
                            .get(row.reply_to.as_str())
                            .and_then(|parent_index| {
                                s.course.comments.get(*parent_index).map(|c| c.round)
                            })
                            .unwrap_or(1)
                    } else {
                        1
                    };
                    let comment = Comment {
                        id: row.id.clone(),
                        reply_to: (!row.reply_to.is_empty()).then(|| row.reply_to.clone()),
                        slide_id: row.slide_id.clone(),
                        layer_id: (!row.layer.is_empty()).then(|| row.layer.clone()),
                        x: row.x,
                        y: row.y,
                        time_ms: row.time_ms,
                        reviewer: row.reviewer.clone(),
                        date: row.date.clone(),
                        text: row.comment.clone(),
                        status: status_from_review(row.status),
                        round,
                        source_course_id: row.course_id.clone(),
                        source_course_version: row.course_version.clone(),
                    };
                    index_by_id.insert(comment.id.clone(), s.course.comments.len());
                    s.course.comments.push(comment);
                    new_count = new_count.saturating_add(1);
                    if is_reply {
                        replies = replies.saturating_add(1);
                    }
                }
            }
            if is_reply {
                parents.insert(row.reply_to.clone());
            }
            // Flags describe the rows this import applied (new or changed).
            let applied_slide = row.slide_id.clone();
            if !s.course.all_slide_ids().any(|id| id == applied_slide) {
                slide_deleted = slide_deleted.saturating_add(1);
            }
            if !row.course_id.is_empty() && row.course_id != s.course.id {
                other_course = other_course.saturating_add(1);
            }
            if version_is_older(&row.course_version, &current) {
                older_version = older_version.saturating_add(1);
            }
        }
    }
    if new_count == 0 && changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({
        "new": new_count,
        "changed": changed,
        "unchanged": unchanged,
        "replies": replies,
        "slide_deleted": slide_deleted,
        "other_course": other_course,
        "older_version": older_version,
        "rejected": rejected, "rejected_count": rejected_count + omitted,
    }))
}
