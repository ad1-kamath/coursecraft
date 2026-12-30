//! Course report: every publish check and the Course Autopilot (Test course)
//! results in one place, sorted into three buckets.
//!
//! - **Fix before publishing**: validation errors, accessibility errors and
//!   Test course failures (a learner stuck, a run that does not complete or
//!   completes when it should not, resume, LMS calls refused, resume data
//!   over the limit).
//! - **Check in Preview**: warnings, Logic Guard findings, accessibility
//!   warnings and notes, and what Test course cannot play (manual tests).
//! - **Nothing to do**: the checks that found nothing.
//!
//! The report is pure data: [`course_report`] reads the course and an
//! optional [`AutopilotReport`], and [`CourseReport::to_markdown`] or serde
//! JSON writes it out. The CLI (`report`), MCP (`course_report`) and the
//! editor's Check course dialog share it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

use coursecraft_course::issue_path::{format_issue_path, issue_slide};
use coursecraft_course::logic_guard::{LogicFix, check_logic_guard, suggest_logic_fix};
use coursecraft_course::{
    AuditFinding, AuditSeverity, ClipMap, Course, Issue, MAX_TRIM_MS, MIN_MEDIA_KEPT_MS, MediaCut,
    ObjectKind, Severity,
};
use serde::Serialize;

use crate::autopilot::{AutopilotReport, LearnerOutcome};
use crate::pretend_lms::LmsTestStandard;

/// Where a finding sits in the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Bucket {
    FixBeforePublishing,
    CheckInPreview,
    NothingToDo,
}

impl Bucket {
    /// Heading used in the written report.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FixBeforePublishing => "Fix before publishing",
            Self::CheckInPreview => "Check in Preview",
            Self::NothingToDo => "Nothing to do",
        }
    }
}

/// Which check produced a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Validation,
    LogicGuard,
    Accessibility,
    TestCourse,
}

impl Source {
    /// Name used in the written report.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Validation => "Validation",
            Self::LogicGuard => "Logic Guard",
            Self::Accessibility => "Accessibility",
            Self::TestCourse => "Test course",
        }
    }
}

/// The play slide a finding is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReportSlide {
    pub id: String,
    /// 1-based, in course order.
    pub number: usize,
    pub title: String,
}

impl ReportSlide {
    fn label(&self) -> String {
        let title = self.title.trim();
        if title.is_empty() {
            format!("Slide {}", self.number)
        } else {
            format!("Slide {} ({title})", self.number)
        }
    }
}

/// One finding of one check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReportFinding {
    pub bucket: Bucket,
    pub source: Source,
    /// Stable id of the check (`"alt-text"`, `"stuck"`, `"error"`, ...).
    pub check: String,
    /// WCAG success criterion, for accessibility findings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub criterion: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slide: Option<ReportSlide>,
    /// Readable place: `Slide 3 (Quiz) › Submit`, `Course`, `Variables › score`.
    pub location: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
    /// JSON pointer into `course.json`, for validation and Logic Guard findings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// One check that ran, with how many findings it had.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReportCheck {
    pub source: Source,
    pub label: &'static str,
    pub findings: usize,
    /// The most serious bucket of its findings, or `nothing_to_do`.
    pub bucket: Bucket,
}

/// Counts per bucket. `nothing_to_do` counts checks, the others findings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct BucketCounts {
    pub fix_before_publishing: usize,
    pub check_in_preview: usize,
    pub nothing_to_do: usize,
}

/// Whether Test course ran for this report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TestCourseRun {
    NotRun,
    /// Test course could not start, usually because the course has errors
    /// (they are listed under Fix before publishing).
    CouldNotRun {
        reason: String,
    },
    Ran {
        passed: bool,
        summary: String,
    },
}

/// How the written report is ordered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReportView {
    /// Bucket, then check.
    #[default]
    ByIssue,
    /// Slide in course order, then bucket.
    BySlide,
}

/// The course report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CourseReport {
    pub course_title: String,
    /// The target "Check for" was set to: some checks depend on it.
    pub target: LmsTestStandard,
    pub test_course: TestCourseRun,
    pub counts: BucketCounts,
    pub checks: Vec<ReportCheck>,
    /// Sorted by bucket, then slide number, then check.
    pub findings: Vec<ReportFinding>,
    /// Checks only a person can do.
    pub manual_checks: Vec<String>,
    /// Clips with removed parts, when the course has any: omitted from
    /// the JSON of a course without cuts, so its report is unchanged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media_cuts: Vec<MediaCutSummary>,
    /// Accessibility findings the author accepted ("This is fine"), omitted
    /// when none are accepted so reports without them stay unchanged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepted: Vec<ReportFinding>,
}

/// One audio or video clip that carries removed parts. Removed parts are
/// the parts that actually disappear inside the trim window over the
/// real file length when it is known (file time); `clip_length_ms` is in
/// clip time. `path` is the object's real pointer in the course JSON and
/// `container` says where it sits: a slide, a master or a question bank.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MediaCutSummary {
    pub slide: String,
    pub slide_title: String,
    pub container: String,
    pub path: String,
    pub object: String,
    pub kind: String,
    pub src: String,
    pub removed_parts: Vec<MediaCut>,
    pub removed_ms: u64,
    pub clip_length_ms: Option<u64>,
    pub file_length_ms: Option<u64>,
    /// Stored removed parts that remove nothing (past the file end or
    /// outside the trim window) when the file length is known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale_parts: Vec<MediaCut>,
    /// The removed parts cannot be published as they stand (nothing would
    /// be left of the real file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// A stored removed part removes nothing in the real file, or a sliver
    /// shorter than the minimum is left between or after the removed parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

impl MediaCutSummary {
    /// The one-line note `validate`, `report` and `simulate` print.
    #[must_use]
    pub fn line(&self) -> String {
        let container = match self.container.as_str() {
            "master" => "master",
            "bank" => "question bank",
            _ => "slide",
        };
        let title = self.slide_title.trim();
        let place = if title.is_empty() {
            self.slide.as_str()
        } else {
            title
        };
        let stored_ms = self.stale_parts.iter().fold(0u64, |total, cut| {
            total.saturating_add(cut.end_ms.saturating_sub(cut.start_ms))
        });
        if self.removed_parts.is_empty() {
            let parts: Vec<String> = self
                .stale_parts
                .iter()
                .map(|cut| format!("[{}, {})", cut.start_ms, cut.end_ms))
                .collect();
            let in_file = self
                .file_length_ms
                .map_or_else(String::new, |file_ms| format!(" in the {file_ms} ms file"));
            let publish_note = if let Some(err) = &self.error {
                format!("Publishing will fail: {err}")
            } else {
                format!(
                    "Publishing ships the clip as it is and drops the stale removed part{} from the published course",
                    if self.stale_parts.len() == 1 { "" } else { "s" },
                )
            };
            return format!(
                "{} clip {} on {} \"{}\" ({}) has {} stored removed part{} totalling {} ms in file time: {}; they remove nothing{}. {}",
                self.kind,
                self.src,
                container,
                place,
                self.object,
                self.stale_parts.len(),
                if self.stale_parts.len() == 1 { "" } else { "s" },
                stored_ms,
                parts.join(", "),
                in_file,
                publish_note,
            );
        }
        let parts: Vec<String> = self
            .removed_parts
            .iter()
            .map(|cut| format!("[{}, {})", cut.start_ms, cut.end_ms))
            .collect();
        let kept = self.clip_length_ms.map_or_else(
            || "the kept length follows the file length".to_string(),
            |ms| format!("the kept length is {ms} ms in clip time"),
        );
        let ending = if let Some(err) = &self.error {
            format!("Publishing will fail: {err}")
        } else if self.file_length_ms.is_some() {
            "Publishing renders only the kept parts into a new file".to_owned()
        } else {
            "the file length is unknown here, so this note promises nothing about what publishing renders".to_owned()
        };
        format!(
            "{} clip {} on {} \"{}\" ({}) has {} removed part{} totalling {} ms in file time: {}; {}. {}",
            self.kind,
            self.src,
            container,
            place,
            self.object,
            self.removed_parts.len(),
            if self.removed_parts.len() == 1 {
                ""
            } else {
                "s"
            },
            self.removed_ms,
            parts.join(", "),
            kept,
            ending,
        )
    }
}

/// Every clip with removed parts, in course order (slides, masters,
/// question banks). `file_lengths` maps a media `src` to its real length
/// in milliseconds (`None`, or absent, when unknown); each file is
/// probed by the caller once, so every report agrees.
#[must_use]
pub fn media_cut_summaries(
    course: &Course,
    file_lengths: &HashMap<String, Option<u64>>,
) -> Vec<MediaCutSummary> {
    let mut summaries = Vec::new();
    let mut visit = |container: &str,
                     slide_id: &str,
                     slide_title: &str,
                     prefix: &str,
                     slide: &coursecraft_course::Slide| {
        let mut check = |object: &coursecraft_course::Object, path: String| {
            let (kind, src, trim, cuts) = match &object.kind {
                ObjectKind::Audio {
                    src, trim, cuts, ..
                } => ("audio", src, *trim, cuts),
                ObjectKind::Video {
                    src, trim, cuts, ..
                } => ("video", src, *trim, cuts),
                _ => return,
            };
            if cuts.is_empty() {
                return;
            }
            let file_ms = file_lengths.get(src.as_str()).copied().flatten();
            let map = ClipMap::new(trim, cuts, file_ms);
            let removed: Vec<MediaCut> = map.removed_parts().to_vec();
            // Stored parts that remove nothing: with a known file length,
            // every stored cut outside the effective window (past the file
            // end, outside the trim window, or empty) is stale even when
            // other cuts on the same clip are valid.
            let stale_parts: Vec<MediaCut> = if let Some(file_len) = file_ms {
                let window_start = map.window_start_ms();
                let window_end = map.window_end_ms();
                cuts.iter()
                    .filter(|c| {
                        let start = c.start_ms.min(MAX_TRIM_MS).max(window_start);
                        let end = match window_end {
                            Some(we) => c.end_ms.min(MAX_TRIM_MS).min(we),
                            None => c.end_ms.min(MAX_TRIM_MS),
                        };
                        c.end_ms <= c.start_ms || c.start_ms >= file_len || start >= end
                    })
                    .copied()
                    .collect()
            } else {
                Vec::new()
            };
            if removed.is_empty() && stale_parts.is_empty() {
                return;
            }
            let removed_ms = removed.iter().fold(0u64, |total, cut| {
                total.saturating_add(cut.end_ms.saturating_sub(cut.start_ms))
            });
            let mut error = None;
            if file_ms.is_some() {
                let window_non_empty = map
                    .window_end_ms()
                    .is_some_and(|end| end > map.window_start_ms());
                if map.kept_parts().is_empty() && window_non_empty {
                    error = Some("the removed parts leave nothing of the clip to keep".to_owned());
                }
            }
            let mut warnings: Vec<String> = Vec::new();
            if file_ms.is_some() && !stale_parts.is_empty() {
                let parts: Vec<String> = stale_parts
                    .iter()
                    .map(|cut| format!("[{}, {})", cut.start_ms, cut.end_ms))
                    .collect();
                warnings.push(format!(
                    "removed part{} {} remove{} nothing in the {} ms file",
                    if stale_parts.len() == 1 { "" } else { "s" },
                    parts.join(", "),
                    if stale_parts.len() == 1 { "s" } else { "" },
                    file_ms.unwrap_or(0)
                ));
            }
            // A removed part that stops just short of the real end leaves a
            // sliver. It publishes, so it is something to check, not a
            // reason publishing fails.
            if file_ms.is_some()
                && let Some((part, len)) = map.kept_parts().iter().find_map(|part| {
                    part.len_ms()
                        .filter(|len| *len < MIN_MEDIA_KEPT_MS)
                        .map(|len| (part, len))
                })
            {
                warnings.push(format!(
                    "only {len} ms is kept from {} ms; extend the removed part if that was not meant to stay",
                    part.start_ms
                ));
            }
            let warning = (!warnings.is_empty()).then(|| warnings.join("; "));
            summaries.push(MediaCutSummary {
                slide: slide_id.to_owned(),
                slide_title: slide_title.to_owned(),
                container: container.to_owned(),
                path,
                object: object.id.clone(),
                kind: kind.to_owned(),
                src: src.clone(),
                removed_parts: removed,
                removed_ms,
                clip_length_ms: map.clip_length_ms(),
                file_length_ms: file_ms,
                stale_parts,
                error,
                warning,
            });
        };
        for (index, object) in slide.objects.iter().enumerate() {
            check(object, format!("{prefix}/objects/{index}"));
        }
        for (layer_index, layer) in slide.layers.iter().enumerate() {
            for (index, object) in layer.objects.iter().enumerate() {
                check(
                    object,
                    format!("{prefix}/layers/{layer_index}/objects/{index}"),
                );
            }
        }
    };
    for (scene_index, scene) in course.scenes.iter().enumerate() {
        for (slide_index, slide) in scene.slides.iter().enumerate() {
            visit(
                "slide",
                &slide.id,
                &slide.title,
                &format!("/scenes/{scene_index}/slides/{slide_index}"),
                slide,
            );
        }
    }
    for (master_index, master) in course.masters.iter().enumerate() {
        visit(
            "master",
            &master.id,
            &master.title,
            &format!("/masters/{master_index}"),
            master,
        );
    }
    for (bank_index, bank) in course.banks.iter().enumerate() {
        for (slide_index, slide) in bank.slides.iter().enumerate() {
            visit(
                "bank",
                &slide.id,
                &slide.title,
                &format!("/banks/{bank_index}/slides/{slide_index}"),
                slide,
            );
        }
    }
    summaries
}

/// Build the course report. `test` is a Test course run against `target`,
/// when one was made.
#[must_use]
pub fn course_report(
    course: &Course,
    target: LmsTestStandard,
    test: Option<&AutopilotReport>,
) -> CourseReport {
    course_report_with_file_lengths(course, target, test, &HashMap::new())
}

/// [`course_report`] with the clips-with-removed-parts section and real-length
/// cut errors/warnings filled in from the caller's real file lengths (see
/// [`media_cut_summaries`]).
#[must_use]
pub fn course_report_with_file_lengths(
    course: &Course,
    target: LmsTestStandard,
    test: Option<&AutopilotReport>,
    file_lengths: &HashMap<String, Option<u64>>,
) -> CourseReport {
    let slides = SlideIndex::new(course);
    let mut findings = Vec::new();
    let mut checks = Vec::new();

    let (mut validation, logic) = validation_findings(course);
    let media_cuts = media_cut_summaries(course, file_lengths);
    for summary in &media_cuts {
        let slide = issue_slide(course, &summary.path).map(|(number, slide)| ReportSlide {
            id: slide.id.clone(),
            number,
            title: slide.title.clone(),
        });
        let location = format_issue_path(course, &summary.path);
        if let Some(error) = &summary.error {
            validation.push(ReportFinding {
                bucket: Bucket::FixBeforePublishing,
                source: Source::Validation,
                check: "error".to_owned(),
                criterion: None,
                slide: slide.clone(),
                location: location.clone(),
                object: Some(summary.object.clone()),
                path: Some(summary.path.clone()),
                message: error.clone(),
                fix: None,
            });
        }
        if let Some(warning) = &summary.warning {
            validation.push(ReportFinding {
                bucket: Bucket::CheckInPreview,
                source: Source::Validation,
                check: "warning".to_owned(),
                criterion: None,
                slide,
                location,
                object: Some(summary.object.clone()),
                path: Some(summary.path.clone()),
                message: warning.clone(),
                fix: None,
            });
        }
    }
    checks.push(check(Source::Validation, "Course data", &validation));
    checks.push(check(Source::LogicGuard, "Trigger logic", &logic));
    findings.extend(validation);
    findings.extend(logic);

    let audit = course.audit();
    let a11y: Vec<ReportFinding> = audit
        .findings
        .iter()
        .map(|f| audit_finding(course, &slides, f))
        .collect();
    let accepted: Vec<ReportFinding> = audit
        .accepted
        .iter()
        .map(|f| audit_finding(course, &slides, f))
        .collect();
    checks.push(check(Source::Accessibility, "Automated checks", &a11y));
    findings.extend(a11y);

    let test_course = match test {
        Some(report) => {
            for (label, found) in test_findings(report, &slides) {
                checks.push(check(Source::TestCourse, label, &found));
                findings.extend(found);
            }
            TestCourseRun::Ran {
                passed: report.passed,
                summary: report.plain_summary(),
            }
        }
        None => TestCourseRun::NotRun,
    };

    findings.sort_by(|a, b| {
        (a.bucket, slide_order(a), a.source, &a.check).cmp(&(
            b.bucket,
            slide_order(b),
            b.source,
            &b.check,
        ))
    });
    let counts = BucketCounts {
        fix_before_publishing: count(&findings, Bucket::FixBeforePublishing),
        check_in_preview: count(&findings, Bucket::CheckInPreview),
        nothing_to_do: checks.iter().filter(|c| c.findings == 0).count(),
    };
    CourseReport {
        course_title: course.title.clone(),
        target,
        test_course,
        counts,
        checks,
        findings,
        manual_checks: audit
            .manual_checks
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        media_cuts,
        accepted,
    }
}

impl CourseReport {
    /// Record that Test course could not start (see [`TestCourseRun::CouldNotRun`]).
    #[must_use]
    pub fn with_test_error(mut self, reason: impl Into<String>) -> Self {
        self.test_course = TestCourseRun::CouldNotRun {
            reason: reason.into(),
        };
        self
    }

    /// True when nothing is in "Fix before publishing" and Test course, if
    /// asked for, could run.
    #[must_use]
    pub const fn ready_to_publish(&self) -> bool {
        self.counts.fix_before_publishing == 0
            && !matches!(self.test_course, TestCourseRun::CouldNotRun { .. })
    }

    /// The report as Markdown, to keep with the course or send to a reviewer.
    #[must_use]
    pub fn to_markdown(&self, view: ReportView) -> String {
        let mut out = String::new();
        let title = if self.course_title.trim().is_empty() {
            "Untitled course"
        } else {
            self.course_title.trim()
        };
        let _ = writeln!(out, "# Course report: {}\n", md_text(title));
        let _ = writeln!(out, "Checked for: {}", self.target.label());
        match &self.test_course {
            TestCourseRun::NotRun => {
                let _ = writeln!(out, "Test course: not run");
            }
            TestCourseRun::CouldNotRun { reason } => {
                let _ = writeln!(out, "Test course: could not run ({})", md_text(reason));
            }
            TestCourseRun::Ran { summary, .. } => {
                let _ = writeln!(out, "Test course: {}", md_text(summary));
            }
        }
        let _ = writeln!(
            out,
            "\n| {} | {} | {} |\n|---|---|---|\n| {} | {} | {} |",
            Bucket::FixBeforePublishing.label(),
            Bucket::CheckInPreview.label(),
            Bucket::NothingToDo.label(),
            self.counts.fix_before_publishing,
            self.counts.check_in_preview,
            self.counts.nothing_to_do,
        );
        if !self.accepted.is_empty() {
            let n = self.accepted.len();
            let word = if n == 1 { "finding" } else { "findings" };
            let _ = writeln!(
                out,
                "\nAccepted: {n} {word} left out of the counts above (listed at the end)."
            );
        }
        match view {
            ReportView::ByIssue => self.write_by_issue(&mut out),
            ReportView::BySlide => self.write_by_slide(&mut out),
        }
        let passed: Vec<&ReportCheck> = self.checks.iter().filter(|c| c.findings == 0).collect();
        let _ = writeln!(
            out,
            "\n## {} ({})\n",
            Bucket::NothingToDo.label(),
            passed.len()
        );
        if passed.is_empty() {
            let _ = writeln!(out, "Every check has something to look at.");
        }
        for c in passed {
            let _ = writeln!(out, "- {}: {}", c.source.label(), c.label);
        }
        if !self.manual_checks.is_empty() {
            let _ = writeln!(out, "\n## Checks only a person can do\n");
            for m in &self.manual_checks {
                let _ = writeln!(out, "- {}", md_text(m));
            }
        }
        if !self.media_cuts.is_empty() {
            let _ = writeln!(out, "\n## Clips with removed parts\n");
            for summary in &self.media_cuts {
                let _ = writeln!(out, "- {}", summary.line());
                if let Some(error) = &summary.error {
                    let _ = writeln!(out, "  - Error: {}", md_text(error));
                }
                if let Some(warning) = &summary.warning {
                    let _ = writeln!(out, "  - Warning: {}", md_text(warning));
                }
            }
        }
        if !self.accepted.is_empty() {
            let _ = writeln!(out, "\n## Accepted ({})\n", self.accepted.len());
            for f in &self.accepted {
                let _ = writeln!(out, "- **{}**: {}", md_text(&f.location), finding_line(f));
            }
        }
        out
    }

    fn write_by_issue(&self, out: &mut String) {
        for bucket in [Bucket::FixBeforePublishing, Bucket::CheckInPreview] {
            let found: Vec<&ReportFinding> = self
                .findings
                .iter()
                .filter(|f| f.bucket == bucket)
                .collect();
            let _ = writeln!(out, "\n## {} ({})\n", bucket.label(), found.len());
            if found.is_empty() {
                let _ = writeln!(out, "None.");
            }
            for f in found {
                let _ = writeln!(out, "- **{}**: {}", md_text(&f.location), finding_line(f));
            }
        }
    }

    fn write_by_slide(&self, out: &mut String) {
        let mut groups: BTreeMap<usize, (String, Vec<&ReportFinding>)> = BTreeMap::new();
        for f in &self.findings {
            let (key, label) = f
                .slide
                .as_ref()
                .map_or_else(|| (0, "Course".to_owned()), |s| (s.number, s.label()));
            groups
                .entry(key)
                .or_insert_with(|| (label, Vec::new()))
                .1
                .push(f);
        }
        if groups.is_empty() {
            let _ = writeln!(out, "\nNo findings.");
        }
        for (label, found) in groups.values() {
            let _ = writeln!(out, "\n## {} ({})\n", md_text(label), found.len());
            for f in found {
                let _ = writeln!(
                    out,
                    "- {}: **{}**: {}",
                    f.bucket.label(),
                    md_text(&f.location),
                    finding_line(f)
                );
            }
        }
    }
}

fn finding_line(f: &ReportFinding) -> String {
    let mut line = md_text(&f.message);
    if let Some(fix) = &f.fix
        && !fix.trim().is_empty()
    {
        let _ = write!(line, " Fix: {}", md_text(fix));
    }
    let tag = match &f.criterion {
        Some(criterion) => format!("{}, {criterion}", f.source.label()),
        None => f.source.label().to_owned(),
    };
    let _ = write!(line, " _({tag})_");
    line
}

/// Course text in a Markdown line: no line breaks, no stray emphasis or HTML.
fn md_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\r' | '\n' | '\t' => out.push(' '),
            '*' | '_' | '`' | '<' | '>' | '[' | ']' | '|' | '\\' | '#' => {
                out.push('\\');
                out.push(ch);
            }
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn count(findings: &[ReportFinding], bucket: Bucket) -> usize {
    findings.iter().filter(|f| f.bucket == bucket).count()
}

fn slide_order(f: &ReportFinding) -> usize {
    f.slide.as_ref().map_or(0, |s| s.number)
}

fn check(source: Source, label: &'static str, findings: &[ReportFinding]) -> ReportCheck {
    ReportCheck {
        source,
        label,
        findings: findings.len(),
        bucket: findings
            .iter()
            .map(|f| f.bucket)
            .min()
            .unwrap_or(Bucket::NothingToDo),
    }
}

/// Play slides by id, in course order.
struct SlideIndex(HashMap<String, ReportSlide>);

impl SlideIndex {
    fn new(course: &Course) -> Self {
        let mut map = HashMap::new();
        let slides = course.scenes.iter().flat_map(|scene| scene.slides.iter());
        for (i, slide) in slides.enumerate() {
            map.entry(slide.id.clone()).or_insert_with(|| ReportSlide {
                id: slide.id.clone(),
                number: i.saturating_add(1),
                title: slide.title.clone(),
            });
        }
        Self(map)
    }

    fn get(&self, id: Option<&str>) -> Option<ReportSlide> {
        id.and_then(|id| self.0.get(id)).cloned()
    }
}

fn validation_findings(course: &Course) -> (Vec<ReportFinding>, Vec<ReportFinding>) {
    let logic: HashSet<(String, String)> = check_logic_guard(course)
        .into_iter()
        .map(|i| (i.path, i.message))
        .collect();
    let mut validation = Vec::new();
    let mut guard = Vec::new();
    for issue in course.validate() {
        let is_logic = issue.severity == Severity::Warning
            && logic.contains(&(issue.path.clone(), issue.message.clone()));
        let finding = issue_finding(course, &issue, is_logic);
        if is_logic {
            guard.push(finding);
        } else {
            validation.push(finding);
        }
    }
    (validation, guard)
}

fn issue_finding(course: &Course, issue: &Issue, logic: bool) -> ReportFinding {
    let (bucket, check) = match issue.severity {
        Severity::Error => (Bucket::FixBeforePublishing, "error"),
        Severity::Warning => (Bucket::CheckInPreview, "warning"),
        Severity::Note => (Bucket::CheckInPreview, "note"),
    };
    let fix = suggest_logic_fix(course, &issue.path, &issue.message).map(|fix| {
        match fix {
            LogicFix::MoveTriggerBefore { .. } => "Move the trigger before the jump",
            LogicFix::KeepOtherLayersVisible { .. } => "Keep the other layers visible",
            LogicFix::AllowBaseClicks { .. } => "Allow clicks on the base slide",
        }
        .to_owned()
    });
    ReportFinding {
        bucket,
        source: if logic {
            Source::LogicGuard
        } else {
            Source::Validation
        },
        check: check.to_owned(),
        criterion: None,
        slide: issue_slide(course, &issue.path).map(|(number, slide)| ReportSlide {
            id: slide.id.clone(),
            number,
            title: slide.title.clone(),
        }),
        location: format_issue_path(course, &issue.path),
        object: None,
        path: Some(issue.path.clone()),
        message: issue.message.clone(),
        fix,
    }
}

fn audit_finding(course: &Course, slides: &SlideIndex, f: &AuditFinding) -> ReportFinding {
    let slide = slides.get(f.slide.as_deref());
    let object_name = f.object.as_deref().map(|id| {
        course
            .play_slide(f.slide.as_deref().unwrap_or_default())
            .and_then(|s| s.object(id))
            .map(|(o, _)| o.name.trim())
            .filter(|name| !name.is_empty())
            .unwrap_or(id)
            .to_owned()
    });
    let mut location = slide
        .as_ref()
        .map_or_else(|| "Course".to_owned(), ReportSlide::label);
    if let Some(name) = &object_name {
        let _ = write!(location, " › {name}");
    }
    ReportFinding {
        bucket: match f.severity {
            AuditSeverity::Error => Bucket::FixBeforePublishing,
            AuditSeverity::Warning | AuditSeverity::Note => Bucket::CheckInPreview,
        },
        source: Source::Accessibility,
        check: f.check.to_owned(),
        criterion: Some(f.criterion.to_owned()),
        slide,
        location,
        object: f.object.clone(),
        path: None,
        message: f.message.clone(),
        fix: Some(f.fix.clone()).filter(|s| !s.trim().is_empty()),
    }
}

fn test_finding(
    bucket: Bucket,
    check: &str,
    slide: Option<ReportSlide>,
    message: String,
) -> ReportFinding {
    ReportFinding {
        bucket,
        source: Source::TestCourse,
        check: check.to_owned(),
        criterion: None,
        location: slide
            .as_ref()
            .map_or_else(|| "Course".to_owned(), ReportSlide::label),
        slide,
        object: None,
        path: None,
        message,
        fix: None,
    }
}

/// Test course findings, one group per check.
fn test_findings(
    report: &AutopilotReport,
    slides: &SlideIndex,
) -> Vec<(&'static str, Vec<ReportFinding>)> {
    let fix = Bucket::FixBeforePublishing;
    let learner = |check: &str, who: &str, outcome: &LearnerOutcome| match outcome {
        LearnerOutcome::Failed(reason) => {
            vec![test_finding(fix, check, None, format!("{who}: {reason}"))]
        }
        LearnerOutcome::NeedsManualTest(note) => vec![test_finding(
            Bucket::CheckInPreview,
            check,
            None,
            format!("{who} needs a manual test: {note}"),
        )],
        // Stuck runs are listed once, under "Stuck slides".
        LearnerOutcome::Passed | LearnerOutcome::Stuck { .. } => Vec::new(),
    };
    let stuck = report
        .stuck_slides
        .iter()
        .map(|s| {
            test_finding(
                fix,
                "stuck",
                slides.get(Some(&s.slide_id)),
                format!("{} learner stuck: {}", s.learner, s.reason),
            )
        })
        .collect();
    let mut bank = Vec::new();
    if report.bank_seeds_passed < report.bank_seeds_run {
        bank.push(test_finding(
            fix,
            "bank-draws",
            None,
            format!(
                "{} of {} question bank draws did not pass",
                report
                    .bank_seeds_run
                    .saturating_sub(report.bank_seeds_passed),
                report.bank_seeds_run
            ),
        ));
    }
    let mut suspend = Vec::new();
    if report.suspend_overflow {
        suspend.push(test_finding(
            fix,
            "resume-data",
            None,
            format!(
                "Resume data reaches {} characters; {} allows {}",
                report.peak_suspend_bytes,
                report.standard.label(),
                report.suspend_limit
            ),
        ));
    }
    let lms = report
        .lms_violations
        .iter()
        .map(|v| {
            test_finding(
                fix,
                "lms-call",
                None,
                format!("{} {} ({}): {}", v.standard, v.rule, v.element, v.message),
            )
        })
        .collect();
    let manual = report
        .manual_tests
        .iter()
        .map(|m| {
            test_finding(
                Bucket::CheckInPreview,
                "manual-test",
                slides.get(m.slide_id.as_deref()),
                m.reason.clone(),
            )
        })
        .collect();
    vec![
        (
            "Right answers complete the course",
            learner("pass", "Right-answer learner", &report.pass_outcome),
        ),
        (
            "Wrong answers do not pass",
            learner("fail", "Wrong-answer learner", &report.fail_outcome),
        ),
        (
            "Resume returns to the same place",
            learner("resume", "Resume", &report.resume_outcome),
        ),
        ("No learner gets stuck", stuck),
        ("Question bank draws", bank),
        ("Resume data fits the LMS", suspend),
        ("The LMS accepts every call", lms),
        ("Everything can be played automatically", manual),
    ]
}
