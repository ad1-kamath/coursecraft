//! File › Import feedback…: merge review CSV files into the course comments
//! (`comments.import_csv`, one undo step for the whole batch) and show what
//! merged. Comments whose `course_id` names another course are held back
//! behind a warning first; the author confirms, then the same batch runs.

use std::collections::BTreeSet;

use coursecraft_engine::Session;
use coursecraft_format::review_csv::{MAX_REVIEW_CSV_BYTES, parse_review_csv};
use serde_json::{Value as Json, json};

use crate::dialog::{self, Action, Actions, Dialog};
use crate::{Editor, tl};

/// Largest number of CSV files accepted in one import (the engine's cap).
const MAX_FEEDBACK_FILES: usize = 100;

/// The merge summary shown after an import. `rejected` holds one line per
/// refused row (up to the engine's 1,000), as `File n, row m: reason`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackImportReport {
    pub new_count: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub replies: usize,
    pub slide_deleted: usize,
    pub other_course: usize,
    pub older_version: usize,
    pub rejected_count: usize,
    pub rejected: Vec<String>,
}

impl FeedbackImportReport {
    /// The whole summary as plain text, for the Copy button.
    #[must_use]
    pub fn text(&self) -> String {
        let mut lines = vec![
            craft_i18n::fmt(
                tl!("New comments: {n}"),
                &[("n", &self.new_count.to_string())],
            ),
            craft_i18n::fmt(
                tl!("Changed comments: {n}"),
                &[("n", &self.changed.to_string())],
            ),
            craft_i18n::fmt(tl!("Replies: {n}"), &[("n", &self.replies.to_string())]),
            craft_i18n::fmt(
                tl!("Duplicates skipped: {n}"),
                &[("n", &self.unchanged.to_string())],
            ),
            craft_i18n::fmt(
                tl!("On deleted slides: {n}"),
                &[("n", &self.slide_deleted.to_string())],
            ),
            craft_i18n::fmt(
                tl!("From another course: {n}"),
                &[("n", &self.other_course.to_string())],
            ),
            craft_i18n::fmt(
                tl!("From an older version: {n}"),
                &[("n", &self.older_version.to_string())],
            ),
            craft_i18n::fmt(
                tl!("Rejected rows: {n}"),
                &[("n", &self.rejected_count.to_string())],
            ),
        ];
        lines.extend(self.rejected.iter().cloned());
        lines.join("\n")
    }
}

/// A batch held back because some rows name another course. `other_course_ids`
/// lists the first few distinct ids seen, for the warning text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingFeedbackImport {
    pub csvs: Vec<String>,
    sources: Vec<(String, Option<String>)>,
    pub other_course_rows: usize,
    pub other_course_ids: Vec<String>,
}

/// The engine summary JSON as a [`FeedbackImportReport`].
fn report_from(result: &Json, sources: &[(String, Option<String>)]) -> FeedbackImportReport {
    let count = |key: &str| {
        result
            .get(key)
            .and_then(Json::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    let rejected = result
        .get("rejected")
        .and_then(Json::as_array)
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    let file = row.get("file").and_then(Json::as_u64).unwrap_or(0);
                    let line = row.get("row").and_then(Json::as_u64).unwrap_or(0);
                    let source = usize::try_from(file).ok().and_then(|i| sources.get(i));
                    let number = file.saturating_add(1).to_string();
                    let name = source.map_or(number.as_str(), |(name, _)| name);
                    let reason = row.get("message").and_then(Json::as_str).unwrap_or("");
                    let translated = if let Some((_, Some(error))) = source {
                        error.clone()
                    } else if let Some(column) = row.get("missing_column").and_then(Json::as_str) {
                        craft_i18n::fmt(tl!("Missing column: {column}"), &[("column", column)])
                    } else if let Some(detail) = row.get("invalid_header").and_then(Json::as_str) {
                        craft_i18n::fmt(
                            tl!("Invalid review CSV header: {reason}"),
                            &[("reason", tl!(detail))],
                        )
                    } else if let Some(max) = row.get("max_comment_bytes").and_then(Json::as_u64) {
                        craft_i18n::fmt(
                            tl!("The comment exceeds {n} bytes"),
                            &[("n", &max.to_string())],
                        )
                    } else if let Some(max) = row.get("max_comments").and_then(Json::as_u64) {
                        craft_i18n::fmt(
                            tl!("The course already has {n} comments"),
                            &[("n", &max.to_string())],
                        )
                    } else {
                        tl!(reason).to_owned()
                    };
                    let message = translated.as_str();
                    if line == 0 {
                        craft_i18n::fmt(
                            tl!("File {file}: {message}"),
                            &[("file", name), ("message", message)],
                        )
                    } else {
                        craft_i18n::fmt(
                            tl!("File {file}, row {row}: {message}"),
                            &[
                                ("file", name),
                                ("row", &line.to_string()),
                                ("message", message),
                            ],
                        )
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    FeedbackImportReport {
        new_count: count("new"),
        changed: count("changed"),
        unchanged: count("unchanged"),
        replies: count("replies"),
        slide_deleted: count("slide_deleted"),
        other_course: count("other_course"),
        older_version: count("older_version"),
        rejected_count: count("rejected_count"),
        rejected,
    }
}

/// How many rows of this batch will actually import from another course,
/// and the first few distinct other-course ids. The count comes from running
/// the real merge on a scratch copy of the course, so identical duplicates
/// and rows the merge will reject (too long, reply cycles, over the comment
/// cap) never inflate it; the warning then matches the summary the import
/// itself reports. When the scratch merge cannot run, fall back to the raw
/// scan count so the author still gets the warning.
fn other_course_will_import(
    course: &coursecraft_course::Course,
    csvs: &[String],
) -> (usize, Vec<String>) {
    let (raw_rows, ids) = other_course_scan(&course.id, csvs);
    if raw_rows == 0 {
        return (0, ids);
    }
    let mut scratch = Session::new(course.clone());
    match scratch.execute("comments.import_csv", &json!({ "csvs": csvs })) {
        Ok(result) => {
            let count = result
                .get("other_course")
                .and_then(Json::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(raw_rows);
            (count, ids)
        }
        Err(_) => (raw_rows, ids),
    }
}

/// Rows in these texts whose `course_id` names a course other than the open
/// one: how many, and the first few distinct ids. Files that do not parse
/// contribute nothing; the engine reports them as rejected rows on import.
fn other_course_scan(course_id: &str, csvs: &[String]) -> (usize, Vec<String>) {
    let mut rows = 0usize;
    let mut ids = BTreeSet::new();
    for text in csvs {
        let Ok(parsed) = parse_review_csv(text.as_bytes()) else {
            continue;
        };
        for row in &parsed.rows {
            if !row.course_id.is_empty() && row.course_id != course_id {
                rows = rows.saturating_add(1);
                ids.insert(row.course_id.clone());
            }
        }
    }
    (rows, ids.into_iter().take(10).collect())
}

/// Whether this text parses as a review CSV.
#[must_use]
pub fn looks_like_review_csv(text: &str) -> bool {
    parse_review_csv(text.as_bytes()).is_ok()
}

/// Decode picked file bytes as review CSV text: UTF-8 (BOM optional, as
/// written by the exporter) or UTF-16 with a BOM (Excel's "Unicode text"),
/// which the review CSV reader accepts. Returns `None` for undecodable
/// bytes, so the caller can report the file instead of guessing.
#[must_use]
pub fn decode_csv_text(bytes: &[u8]) -> Option<String> {
    coursecraft_format::review_csv::read_feedback_text(bytes, MAX_REVIEW_CSV_BYTES).ok()
}

impl Editor {
    /// Import picked review feedback: merge every CSV text as one undo step
    /// and show the summary. Rows from another course are held back until
    /// the warning dialog is answered with Import anyway.
    pub fn import_feedback_csvs(&mut self, csvs: Vec<String>) {
        self.import_named_feedback(csvs, Vec::new());
    }

    /// Read picker and drop batches identically. Keep failed slots so engine
    /// file indices still match the original names after confirmation.
    pub fn import_feedback_files<R: std::io::Read>(
        &mut self,
        files: impl ExactSizeIterator<Item = (String, std::io::Result<R>)>,
    ) -> Result<(), String> {
        use coursecraft_format::review_csv::{ReviewCsvError, read_feedback_text};
        if files.len() > MAX_FEEDBACK_FILES {
            return Err(craft_i18n::fmt(
                tl!("Too many feedback files: at most {n} at once"),
                &[("n", &MAX_FEEDBACK_FILES.to_string())],
            ));
        }
        let mut remaining = MAX_REVIEW_CSV_BYTES;
        let mut sources = Vec::new();
        let mut csvs = Vec::new();
        for (name, file) in files {
            let result = file
                .map_err(|e| ReviewCsvError::Read(e.to_string()))
                .and_then(|reader| read_feedback_text(reader, remaining));
            let (text, problem) = match result {
                Ok(text) => (text, None),
                Err(ReviewCsvError::TooLarge) => {
                    return Err(craft_i18n::fmt(
                        tl!("These feedback files are too large to import at {file}"),
                        &[("file", &name)],
                    ));
                }
                Err(ReviewCsvError::InvalidEncoding(_)) => (
                    String::new(),
                    Some(tl!("The file is not UTF-8 or UTF-16 text").to_owned()),
                ),
                Err(_) => (
                    String::new(),
                    Some(tl!("Could not read the file").to_owned()),
                ),
            };
            remaining = remaining.saturating_sub(text.len());
            csvs.push(text);
            sources.push((name, problem));
        }
        self.import_named_feedback(csvs, sources);
        Ok(())
    }

    fn import_named_feedback(&mut self, csvs: Vec<String>, sources: Vec<(String, Option<String>)>) {
        if csvs.is_empty() {
            self.set_status(tl!("No feedback files were picked"));
            return;
        }
        if csvs.len() > MAX_FEEDBACK_FILES {
            self.set_status(craft_i18n::fmt(
                tl!("Too many feedback files: at most {n} at once"),
                &[("n", &MAX_FEEDBACK_FILES.to_string())],
            ));
            return;
        }
        let total = csvs
            .iter()
            .fold(0usize, |sum, text| sum.saturating_add(text.len()));
        if total > MAX_REVIEW_CSV_BYTES {
            self.set_status(tl!("These feedback files are too large to import"));
            return;
        }
        let (other_rows, other_ids) = other_course_will_import(&self.session.course, &csvs);
        if other_rows > 0 {
            self.ui.feedback_report = None;
            self.ui.pending_feedback_import = Some(PendingFeedbackImport {
                csvs,
                sources,
                other_course_rows: other_rows,
                other_course_ids: other_ids,
            });
            return;
        }
        self.run_feedback_import(csvs, &sources);
    }

    /// Run the staged other-course import after the author confirms it.
    pub fn confirm_pending_feedback_import(&mut self) {
        let Some(pending) = self.ui.pending_feedback_import.take() else {
            return;
        };
        self.run_feedback_import(pending.csvs, &pending.sources);
    }

    /// Drop the staged other-course import without importing anything.
    pub fn cancel_pending_feedback_import(&mut self) {
        self.ui.pending_feedback_import = None;
    }

    fn run_feedback_import(&mut self, csvs: Vec<String>, sources: &[(String, Option<String>)]) {
        if let Some(result) = self.run("comments.import_csv", json!({ "csvs": csvs })) {
            self.ui.feedback_report = Some(report_from(&result, sources));
        }
    }
}

/// Show the other-course warning, or the merge summary, when either is open.
pub fn show_feedback_windows(editor: &mut Editor, ctx: &egui::Context) {
    show_other_course_warning(editor, ctx);
    show_summary(editor, ctx);
}

fn show_other_course_warning(editor: &mut Editor, ctx: &egui::Context) {
    let Some(pending) = editor.ui.pending_feedback_import.clone() else {
        return;
    };
    let mut open = true;
    let ids = crate::i18n::join_list(&pending.other_course_ids);
    Dialog::new(
        tl!("Comments from another course"),
        egui::Id::unique(("coursecraft_dialog", "Comments from another course")),
    )
    .open(&mut open)
    .width(dialog::DIALOG_SMALL)
    .show_with_footer(ctx, |dialog| {
        dialog.body(|ui| {
            ui.label(tl!(
                "Some of these comments were exported from another course. They can still be \
                     added to this course: their pins follow slide ids, so a pin whose slide is \
                     not here shows as on a deleted slide."
            ));
            ui.label(craft_i18n::fmt(
                tl!("Comments from another course: {n}"),
                &[("n", &pending.other_course_rows.to_string())],
            ));
            if !ids.is_empty() {
                ui.label(craft_i18n::fmt(tl!("Course ids: {ids}"), &[("ids", &ids)]));
            }
        });
        match dialog.actions(Actions::cancel_and(tl!("Import anyway"))) {
            Some(Action::Primary) => editor.confirm_pending_feedback_import(),
            Some(_) => editor.cancel_pending_feedback_import(),
            None => {}
        }
    });
    if !open {
        editor.cancel_pending_feedback_import();
    }
}

fn show_summary(editor: &mut Editor, ctx: &egui::Context) {
    let Some(report) = editor.ui.feedback_report.clone() else {
        return;
    };
    let mut open = true;
    Dialog::new(
        tl!("Feedback imported"),
        egui::Id::unique(("coursecraft_dialog", "Feedback imported")),
    )
    .open(&mut open)
    .width(dialog::DIALOG_MEDIUM)
    .show_with_footer(ctx, |dialog| {
        dialog.body(|ui| {
            for line in report.text().lines() {
                ui.label(line.to_owned());
            }
        });
        let (copy, action) = dialog.actions_with(Actions::close(), |ui| {
            ui.button(tl!("Copy summary")).clicked()
        });
        if copy {
            ctx.copy_text(report.text());
            editor.set_status(tl!("Feedback summary copied"));
        }
        if action.is_some() {
            editor.ui.feedback_report = None;
        }
    });
    if !open {
        editor.ui.feedback_report = None;
    }
}
