//! Course validation. Never panics: every problem becomes an [`Issue`] with a
//! JSON-pointer-like path so the editor, CLI and agents can point at it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::Serialize;

use crate::{
    Action, Course, Object, ObjectKind, QuizTracking, SCHEMA_VERSION, Slide, SlidesViewedTracking,
    StateExtraKind, TrackingMode, ValueKind,
};

mod custom_buttons;
mod languages;
mod menu;
mod objects;
pub(crate) mod player_buttons;
mod questions;
mod quiz;
mod slides;
mod triggers;

pub(crate) use objects::frame_dimensions_allowed;
use objects::{check_paragraphs, is_safe_relative_path};
use slides::{check_component, check_feedback_layouts, check_master, check_slide};

/// Conditions nested deeper than this are rejected (and the player refuses them).
pub const MAX_CONDITION_DEPTH: usize = 32;

/// Returns `true` only for genuine missing slide-local reference errors produced
/// by trigger or drag-target validation (used by `layer.paste` to keep and
/// count broken slide-local references without masking other payload errors).
#[must_use]
pub fn is_missing_slide_reference_issue(issue: &Issue) -> bool {
    if issue.severity != Severity::Error {
        return false;
    }
    let msg = issue.message.as_str();
    let is_missing_on_slide = (msg.starts_with("object \"")
        || msg.starts_with("layer \"")
        || msg.starts_with("target \""))
        && msg.contains("\" is not on slide \"")
        && msg.ends_with('"');
    let is_missing_timer_var = msg
        .strip_prefix("variable \"")
        .and_then(|rest| rest.strip_suffix("\" does not exist"))
        .is_some_and(|name| crate::timer_id_for_remaining_variable(name).is_some());
    is_missing_on_slide
        || is_missing_timer_var
        || (msg.starts_with("cue \"") && msg.ends_with("\" is not defined on this timeline"))
}

/// Generous validation limit on text fields (shape/text boxes and text variable
/// initial values): large enough that long imported passages validate cleanly,
/// while hostile 100 KB+ payloads are rejected as errors.
pub(super) const MAX_VALIDATION_TEXT_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub severity: Severity,
    pub path: String,
    pub message: String,
    /// The family an unknown-font warning is about, so a host that knows the
    /// installed fonts (and embeds them at publish) can drop the warning.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Object ids an off-slide note lists (empty for every other issue).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<String>,
}

#[derive(Clone, Copy)]
enum PathSeg<'a> {
    Field(&'static str),
    Index(usize),
    Key(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ContainerPhase {
    Header,
    Slide(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    CoursePrefix,
    NextRulesCourse,
    NextRulesSceneSlide(usize, usize),
    NextRulesBankSlide(usize, usize),
    BarOffDeadEnd(usize, usize),
    CourseMid,
    Scene(usize, ContainerPhase),
    Bank(usize, ContainerPhase),
    SlideUids,
    DrawSceneSlide(usize, usize),
    DrawBankTotals,
    MastersAndTemplates,
    MasterMediaCueSceneSlide(usize, usize),
    MasterMediaCueBankSlide(usize, usize),
    MissingMasterSceneSlide(usize, usize),
    MissingMasterBankSlide(usize, usize),
    MastersAfterCues,
    Tracking,
    CourseResults,
    UnknownVarSceneSlide(usize, usize),
    UnknownVarBankSlide(usize, usize),
    UnknownVarOther,
    ExternalLrs,
    LogicGuardUnreachable,
    LogicGuardUnchangedVars,
    LogicGuardSceneSlide(usize, usize),
    LogicGuardBankSlide(usize, usize),
    StartSlide,
    Comments,
}

/// Cached validation issues with per-phase tags for incremental single-slide revalidation.
#[derive(Debug, Clone)]
pub struct ValidationCache {
    issues: Vec<Issue>,
    tags: Vec<(Phase, u32)>,
}

impl ValidationCache {
    /// All cached validation issues in canonical [`Course::validate`] order.
    #[must_use]
    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }
}

pub(super) struct Ctx<'a> {
    prefix: &'a str,
    path: Vec<PathSeg<'a>>,
    pub(super) issues: Vec<Issue>,
    pub(super) skip_warnings: bool,
    stop_on_first_error: bool,
    has_error: bool,
    track_tags: bool,
    current_phase: Phase,
    seq: u32,
    tags: Vec<(Phase, u32)>,
}

impl<'a> Ctx<'a> {
    fn new(prefix: &'a str, skip_warnings: bool, stop_on_first_error: bool) -> Self {
        Self {
            prefix,
            path: Vec::with_capacity(12),
            issues: Vec::new(),
            skip_warnings,
            stop_on_first_error,
            has_error: false,
            track_tags: false,
            current_phase: Phase::CoursePrefix,
            seq: 0,
            tags: Vec::new(),
        }
    }

    fn new_tagged() -> Self {
        Self {
            prefix: "",
            path: Vec::with_capacity(12),
            issues: Vec::new(),
            skip_warnings: false,
            stop_on_first_error: false,
            has_error: false,
            track_tags: true,
            current_phase: Phase::CoursePrefix,
            seq: 0,
            tags: Vec::new(),
        }
    }

    #[inline]
    fn set_phase(&mut self, phase: Phase) {
        self.current_phase = phase;
        self.seq = 0;
    }

    #[inline]
    fn push_issue(&mut self, issue: Issue) {
        self.issues.push(issue);
        if self.track_tags {
            self.tags.push((self.current_phase, self.seq));
            self.seq = self.seq.saturating_add(1);
        }
    }

    fn extend_issues(&mut self, extra: Vec<Issue>) {
        if self.track_tags {
            for issue in extra {
                self.push_issue(issue);
            }
        } else {
            self.issues.extend(extra);
        }
    }

    #[inline]
    pub(super) fn should_stop(&self) -> bool {
        self.stop_on_first_error && self.has_error
    }

    #[inline]
    pub(super) fn with_field<R>(
        &mut self,
        field: &'static str,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.path.push(PathSeg::Field(field));
        let r = f(self);
        self.path.pop();
        r
    }

    #[inline]
    pub(super) fn with_index<R>(&mut self, index: usize, f: impl FnOnce(&mut Self) -> R) -> R {
        self.path.push(PathSeg::Index(index));
        let r = f(self);
        self.path.pop();
        r
    }

    #[inline]
    pub(super) fn with_field_index<R>(
        &mut self,
        field: &'static str,
        index: usize,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.path.push(PathSeg::Field(field));
        self.path.push(PathSeg::Index(index));
        let r = f(self);
        self.path.pop();
        self.path.pop();
        r
    }

    #[inline]
    pub(super) fn with_key<R>(&mut self, key: &'a str, f: impl FnOnce(&mut Self) -> R) -> R {
        self.path.push(PathSeg::Key(key));
        let r = f(self);
        self.path.pop();
        r
    }

    fn materialize_path(&self, suffix: Option<&str>) -> String {
        let cap = self
            .prefix
            .len()
            .saturating_add(self.path.len().saturating_mul(8))
            .saturating_add(suffix.map_or(0, |s| s.len().saturating_add(1)));
        let mut out = String::with_capacity(cap);
        out.push_str(self.prefix);
        for seg in &self.path {
            out.push('/');
            match *seg {
                PathSeg::Field(f) => out.push_str(f),
                PathSeg::Index(i) => {
                    let _ = write!(out, "{i}");
                }
                PathSeg::Key(k) => out.push_str(k),
            }
        }
        if let Some(s) = suffix
            && !s.is_empty()
        {
            if !s.starts_with('/') {
                out.push('/');
            }
            out.push_str(s);
        }
        out
    }

    pub(super) fn err(&mut self, message: impl Into<String>) {
        if self.should_stop() {
            return;
        }
        self.has_error = true;
        let path = self.materialize_path(None);
        self.push_issue(Issue {
            severity: Severity::Error,
            path,
            message: message.into(),
            font: None,
            objects: Vec::new(),
        });
    }

    pub(super) fn err_at(&mut self, suffix: &str, message: impl Into<String>) {
        if self.should_stop() {
            return;
        }
        self.has_error = true;
        let path = self.materialize_path(Some(suffix));
        self.push_issue(Issue {
            severity: Severity::Error,
            path,
            message: message.into(),
            font: None,
            objects: Vec::new(),
        });
    }

    pub(super) fn warn(&mut self, message: impl Into<String>) {
        if self.skip_warnings || self.should_stop() {
            return;
        }
        let path = self.materialize_path(None);
        self.push_issue(Issue {
            severity: Severity::Warning,
            path,
            message: message.into(),
            font: None,
            objects: Vec::new(),
        });
    }

    pub(super) fn warn_font_at(&mut self, suffix: &str, family: &str, message: String) {
        if self.skip_warnings || self.should_stop() {
            return;
        }
        let path = self.materialize_path(Some(suffix));
        self.push_issue(Issue {
            severity: Severity::Warning,
            path,
            message,
            font: Some(family.to_owned()),
            objects: Vec::new(),
        });
    }

    pub(super) fn warn_at(&mut self, suffix: &str, message: impl Into<String>) {
        if self.skip_warnings || self.should_stop() {
            return;
        }
        let path = self.materialize_path(Some(suffix));
        self.push_issue(Issue {
            severity: Severity::Warning,
            path,
            message: message.into(),
            font: None,
            objects: Vec::new(),
        });
    }

    pub(super) fn note_at(&mut self, suffix: &str, message: impl Into<String>) {
        self.note_at_with_objects(suffix, message, Vec::new());
    }

    pub(super) fn note_at_with_objects(
        &mut self,
        suffix: &str,
        message: impl Into<String>,
        objects: Vec<String>,
    ) {
        if self.skip_warnings || self.should_stop() {
            return;
        }
        let path = self.materialize_path(Some(suffix));
        self.push_issue(Issue {
            severity: Severity::Note,
            path,
            message: message.into(),
            font: None,
            objects,
        });
    }
}

pub(super) fn ends_with_ignore_ascii_case(s: &str, suffix: &str) -> bool {
    let sb = s.as_bytes();
    let tb = suffix.as_bytes();
    sb.len()
        .checked_sub(tb.len())
        .and_then(|start| sb.get(start..))
        .is_some_and(|tail| tail.eq_ignore_ascii_case(tb))
}

pub(crate) fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= crate::MAX_COURSE_ID_CHARS
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

impl Course {
    /// Check the whole course. An empty list (or warnings only) means the
    /// player can run it.
    #[must_use]
    pub fn validate(&self) -> Vec<Issue> {
        let mut cx = Ctx::new("", false, false);
        self.run_validate(&mut cx);
        cx.issues
    }

    /// Check the whole course and return a [`ValidationCache`] that supports
    /// incremental single-slide revalidation via [`Course::revalidate_slide`].
    #[must_use]
    pub fn validate_cached(&self) -> ValidationCache {
        let mut cx = Ctx::new_tagged();
        self.run_validate(&mut cx);
        ValidationCache {
            issues: cx.issues,
            tags: cx.tags,
        }
    }

    /// Incrementally update `cache` after a single-slide edit to `slide_id`.
    ///
    /// Returns `true` if `slide_id` is a scene or bank slide and `cache` was
    /// updated in place with output identical to [`Course::validate`]. Returns
    /// `false` when `slide_id` is a master/template/layout or not found, so the
    /// caller should fall back to [`Course::validate_cached`].
    pub fn revalidate_slide(&self, slide_id: &str, cache: &mut ValidationCache) -> bool {
        let loc = find_scene_or_bank_slide(self, slide_id);
        let Some(loc) = loc else {
            return false;
        };

        retain_unaffected_issues(cache, loc);

        let mut cx = Ctx::new_tagged();
        match loc {
            SceneOrBankLoc::Scene { si, li } => {
                collect_scene_slide_issues(self, &mut cx, si, li);
            }
            SceneOrBankLoc::Bank { bi, li } => {
                collect_bank_slide_issues(self, &mut cx, bi, li);
            }
        }
        merge_into_cache(cache, cx.issues, cx.tags);
        true
    }

    /// Return the first validation error, skipping warning-only checks and
    /// stopping as soon as an error is found.
    #[must_use]
    pub fn first_error(&self) -> Option<Issue> {
        let mut cx = Ctx::new("", true, true);
        self.run_validate(&mut cx);
        cx.issues.into_iter().next()
    }

    /// First error from the cross-slide master video cue check, limited to slides involved
    /// with `slide_or_master_id`: that slide, or every slide using that master. The single-slide
    /// validation cannot see these, since they span a master and its using slides.
    #[must_use]
    pub fn first_master_cue_issue(&self, slide_or_master_id: &str) -> Option<Issue> {
        let mut cx = Ctx::new("", true, true);
        check_master_media_cues(self, &mut cx, Some(slide_or_master_id));
        cx.issues.into_iter().next()
    }

    /// Validate a single trigger on `slide` (or `layer` when `Some`) without
    /// revalidating the rest of the slide. Checks errors only (`skip_warnings = true`,
    /// `stop_on_first_error = true`), including master-only trigger restrictions
    /// when `is_master` is `true`.
    #[must_use]
    pub fn validate_trigger_errors(
        &self,
        slide: &Slide,
        layer: Option<&str>,
        trigger: &crate::Trigger,
        is_master: bool,
    ) -> Option<Issue> {
        let owner = match layer {
            Some(lid) => match slide.layer(lid) {
                Some(l) => Some(l),
                None => {
                    return Some(Issue {
                        severity: Severity::Error,
                        path: "/triggers".to_owned(),
                        message: format!("layer {lid:?} is not on slide {:?}", slide.id),
                        font: None,
                        objects: Vec::new(),
                    });
                }
            },
            None => None,
        };
        let mut cx = Ctx::new("", true, true);
        if is_master {
            match &trigger.when {
                crate::Event::TimelineReaches { cue: Some(_), .. } => {
                    cx.err_at(
                        "when",
                        "timeline_reaches on a cue point is not allowed on a master: a master's cue points never play; use a time in ms",
                    );
                }
                crate::Event::ChoiceSelected { .. } | crate::Event::Submit => {
                    cx.err_at(
                        "when",
                        "question events (choice_selected, submit) are not allowed on a master: a master has no question",
                    );
                }
                _ => {}
            }
            if !cx.should_stop() && trigger.action.seek_cue(None).is_some() {
                cx.err_at("action", slides::MASTER_SEEK_CUE);
            }
            if !cx.should_stop() && slide.master_trigger_names_placeholder(trigger) {
                let label = slides::master_label(slide);
                cx.err_at(
                    "when",
                    format!(
                        "{label}: a trigger naming a placeholder is not allowed; placeholders never play"
                    ),
                );
            }
        } else {
            if layer.is_none()
                && self
                    .feedback_layouts
                    .as_ref()
                    .is_some_and(|l| l.id == slide.id)
            {
                cx.err_at("triggers", "feedback layouts must not have slide triggers");
            }
            if !cx.should_stop()
                && let crate::Event::Click { object } = &trigger.when
                && let Some(q) = &slide.question
                && crate::question_layout::kind_has_placeable_choices(q.kind)
                && let Some(choice) = q
                    .choices
                    .iter()
                    .find(|c| c.object.as_deref() == Some(object.as_str()))
            {
                cx.err_at(
                    "when",
                    format!(
                        "choice {:?} object {object:?} has its own click trigger; a click on it already picks the answer",
                        choice.id
                    ),
                );
            }
        }
        if !cx.should_stop() {
            triggers::check_trigger(self, &mut cx, slide, owner, trigger);
        }
        cx.issues.into_iter().next()
    }

    /// Validate a single slide (scene slide, master, bank slide, or template)
    /// against `self` for variable names, slide targets, and bank lookups,
    /// returning the first error if any.
    #[must_use]
    pub fn validate_slide_errors(&self, slide: &Slide, path_prefix: &str) -> Option<Issue> {
        let prefix = path_prefix.trim_end_matches('/');
        let mut cx = Ctx::new(prefix, true, true);
        if prefix.starts_with("/masters/") || prefix == "/masters" {
            if !valid_name(&slide.id) {
                cx.err(format!(
                    "master id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                    slide.id
                ));
            }
            if !cx.should_stop() {
                check_master(self, &mut cx, slide);
            }
            return cx.issues.into_iter().next();
        }
        if prefix == "/feedback_layouts" {
            check_feedback_layouts(self, &mut cx, slide);
            return cx.issues.into_iter().next();
        }
        if prefix.starts_with("/components/") || prefix == "/components" {
            if !valid_name(&slide.id) {
                cx.err(format!(
                    "component id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                    slide.id
                ));
            }
            if !cx.should_stop() {
                check_component(self, &mut cx, slide);
            }
            return cx.issues.into_iter().next();
        }
        if prefix.starts_with("/templates/") || prefix == "/templates" {
            if !valid_name(&slide.id) {
                cx.err(format!(
                    "template id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                    slide.id
                ));
            }
            if !cx.should_stop() && slide.draw.is_some() {
                cx.err_at(
                    "draw",
                    format!("template {:?} must not have draw", slide.id),
                );
            }
            return cx.issues.into_iter().next();
        }
        if prefix.starts_with("/banks/") || prefix == "/banks" {
            if !valid_name(&slide.id) {
                cx.err(format!(
                    "slide id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                    slide.id
                ));
            }
            if !cx.should_stop() {
                check_slide(self, &mut cx, slide);
            }
            if !cx.should_stop() {
                check_bank_slide(&mut cx, slide);
            }
            if !cx.should_stop()
                && let Some(rule) = slide
                    .player
                    .as_ref()
                    .and_then(|overrides| overrides.next_requires.as_ref())
            {
                cx.with_field("player", |cx| {
                    cx.with_field("next_requires", |cx| check_next_rule(self, cx, rule));
                });
            }
            if !cx.should_stop() {
                check_slide_video_guard(self, &mut cx, slide);
            }
            return cx.issues.into_iter().next();
        }
        if let Some(rule) = slide
            .player
            .as_ref()
            .and_then(|overrides| overrides.next_requires.as_ref())
        {
            cx.with_field("player", |cx| {
                cx.with_field("next_requires", |cx| check_next_rule(self, cx, rule));
            });
        }
        if !cx.should_stop() {
            check_slide_video_guard(self, &mut cx, slide);
        }
        if !cx.should_stop() && !valid_name(&slide.id) {
            cx.err(format!(
                "slide id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                slide.id
            ));
        }
        if !cx.should_stop() {
            check_slide(self, &mut cx, slide);
        }
        if !cx.should_stop()
            && let Some(draw) = &slide.draw
        {
            cx.with_field("draw", |cx| check_single_draw(self, cx, slide, draw));
            if !cx.should_stop()
                && let Some(issue) = check_single_slide_draw_total(self, slide, draw)
            {
                return Some(issue);
            }
        }
        cx.issues.into_iter().next()
    }

    fn run_validate<'a>(&'a self, cx: &mut Ctx<'a>) {
        cx.set_phase(Phase::CoursePrefix);
        self.check_header(cx);
        if cx.should_stop() {
            return;
        }
        self.check_theme(cx);
        if cx.should_stop() {
            return;
        }
        check_course_fonts(self, cx);
        if cx.should_stop() {
            return;
        }
        check_background_audio(self, cx);
        if cx.should_stop() {
            return;
        }
        check_next_rules(self, cx);
        if cx.should_stop() {
            return;
        }
        if !cx.skip_warnings {
            check_bar_off_dead_ends(self, cx);
        }
        cx.set_phase(Phase::CourseMid);
        check_resources_and_glossary(self, cx);
        if cx.should_stop() {
            return;
        }
        menu::check_menu(self, cx);
        if cx.should_stop() {
            return;
        }
        custom_buttons::check_custom_buttons(self, cx);
        if cx.should_stop() {
            return;
        }
        check_logo(self, cx);
        if cx.should_stop() {
            return;
        }
        check_editor_settings(self, cx);
        if cx.should_stop() {
            return;
        }
        check_font_name(self, cx, &self.theme.font, "theme/font");
        if let Some(heading) = &self.theme.heading_font {
            check_font_name(self, cx, heading, "theme/heading_font");
        }
        for (path, weight) in [
            ("theme/font_weight", self.theme.font_weight),
            ("theme/heading_font_weight", self.theme.heading_font_weight),
        ] {
            if weight.is_some_and(|w| !(100..=900).contains(&w) || w % 100 != 0) {
                cx.err_at(path, "font weight must be 100 to 900 in steps of 100");
            }
        }
        check_caption_style(self, cx);
        check_palette(self, cx);
        if cx.should_stop() {
            return;
        }
        check_text_styles(self, cx);
        if cx.should_stop() {
            return;
        }
        self.check_variables(cx);
        if cx.should_stop() {
            return;
        }
        let (mut all_slide_ids, slide_count) = self.check_scenes(cx);
        if cx.should_stop() {
            return;
        }
        check_banks(self, cx, &mut all_slide_ids);
        if cx.should_stop() {
            return;
        }
        cx.set_phase(Phase::SlideUids);
        check_slide_uids(self, cx);
        if cx.should_stop() {
            return;
        }
        check_draws(self, cx);
        if cx.should_stop() {
            return;
        }
        cx.set_phase(Phase::MastersAndTemplates);
        check_masters_and_templates(self, cx, &all_slide_ids);
        if cx.should_stop() {
            return;
        }
        cx.set_phase(Phase::MastersAfterCues);
        if let Some(layouts) = &self.feedback_layouts {
            cx.with_field("feedback_layouts", |cx| {
                let clash = all_slide_ids.contains(layouts.id.as_str())
                    || self.masters.iter().any(|m| m.id == layouts.id)
                    || self.templates.iter().any(|t| t.id == layouts.id);
                if clash {
                    cx.err(format!(
                        "feedback layouts id {:?} is also a slide, master or template id",
                        layouts.id
                    ));
                }
                if !cx.should_stop() {
                    check_feedback_layouts(self, cx, layouts);
                }
            });
            if cx.should_stop() {
                return;
            }
        }
        check_components(self, cx, &all_slide_ids);
        if cx.should_stop() {
            return;
        }
        if slide_count == 0 {
            cx.err_at("scenes", "course has no slides");
            if cx.should_stop() {
                return;
            }
        }
        cx.set_phase(Phase::Tracking);
        check_tracking(self, cx);
        if cx.should_stop() {
            return;
        }
        if !cx.skip_warnings {
            cx.set_phase(Phase::CourseResults);
            check_course_results(self, cx);
            check_unknown_variable_refs(self, cx);
            cx.set_phase(Phase::ExternalLrs);
            if let Some(lrs) = self
                .editor
                .last_publish
                .as_ref()
                .and_then(|p| p.external_lrs.as_ref())
                && lrs.enabled
                && let Some(reason) = lrs.validation_problem()
            {
                cx.warn_at(
                    "editor/last_publish/external_lrs",
                    format!("External LRS reporting will be skipped at publish: {reason}."),
                );
            }
            if !cx.should_stop() {
                run_logic_guard_tagged(self, cx);
            }
        }
        cx.set_phase(Phase::StartSlide);
        if let Some(start) = &self.start_slide
            && self.slide_index(start).is_none()
        {
            cx.err_at(
                "start_slide",
                format!("start_slide {start:?} does not exist"),
            );
        }
        if cx.should_stop() {
            return;
        }
        cx.set_phase(Phase::Comments);
        check_comments(self, cx);
        languages::check_languages(self, cx);
    }

    fn check_header<'a>(&'a self, cx: &mut Ctx<'a>) {
        if self.schema_version == 0 || self.schema_version > SCHEMA_VERSION {
            cx.err_at(
                "schema_version",
                format!(
                    "unsupported schema_version {} (this build reads 1..={SCHEMA_VERSION})",
                    self.schema_version
                ),
            );
        }
        if !valid_name(&self.id) {
            cx.err_at("id", "course id must be 1-128 chars of [A-Za-z0-9_-]");
        }
        if self.title.trim().is_empty() {
            cx.err_at("title", "course title is empty");
        }
        if let Some(lang) = &self.language
            && !crate::is_language_tag_valid(lang)
        {
            cx.err_at(
                "language",
                format!(
                    "language {lang:?} is not a simple BCP 47 tag (letters and digits in hyphen-separated subtags, first subtag 2-8 letters)"
                ),
            );
        }
        if !cx.skip_warnings && !self.strings.is_empty() {
            cx.with_field("strings", |cx| {
                for (key, value) in &self.strings {
                    match crate::chrome_string_default(key) {
                        None => {
                            cx.with_key(key.as_str(), |cx| {
                                cx.warn(format!("unknown player string key {key:?}"));
                            });
                        }
                        Some(default_english) => {
                            let present = crate::placeholders(value);
                            for token in crate::placeholders(default_english) {
                                if !present.contains(&token) {
                                    cx.with_key(key.as_str(), |cx| {
                                        cx.warn(format!(
                                            "player string override drops placeholder {{{token}}}"
                                        ));
                                    });
                                }
                            }
                        }
                    }
                }
            });
        }
        if self.slide_size.w == 0
            || self.slide_size.h == 0
            || self.slide_size.w > 8192
            || self.slide_size.h > 8192
        {
            cx.err_at("slide_size", "slide size must be 1..=8192 px on each side");
        }
        if let Some(q) = &self.quiz
            && q.passing_percent > 100
        {
            cx.err_at("quiz/passing_percent", "passing_percent must be 0..=100");
        }
    }

    fn check_theme(&self, cx: &mut Ctx<'_>) {
        for (suffix, color) in [
            ("theme/accent", &self.theme.accent),
            ("theme/background", &self.theme.background),
            ("theme/text", &self.theme.text),
            ("theme/player/bar", &self.theme.player.bar),
            ("theme/player/bar_text", &self.theme.player.bar_text),
        ] {
            if !color.is_valid() {
                cx.err_at(
                    suffix,
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", color.0),
                );
            }
        }
        check_player_theme(self, cx);
        for slot in crate::OPTIONAL_THEME_COLOR_SLOTS {
            if let Some(color) = self.theme.slot(slot)
                && !color.is_valid()
            {
                let path = format!("theme/{}", slot.key());
                cx.err_at(
                    &path,
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", color.0),
                );
            }
        }
    }

    fn check_variables(&self, cx: &mut Ctx<'_>) {
        if self.variables.is_empty() {
            return;
        }
        let mut names = BTreeSet::new();
        cx.with_field("variables", |cx| {
            for (i, v) in self.variables.iter().enumerate() {
                cx.with_index(i, |cx| {
                    if !valid_name(&v.name) {
                        cx.err(format!(
                            "variable name {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                            v.name
                        ));
                    }
                    if !names.insert(v.name.as_str()) {
                        cx.err(format!("duplicate variable {:?}", v.name));
                    }
                    match &v.value {
                        crate::Value::Number(n) if !n.is_finite() => {
                            cx.err("variable value must be finite");
                        }
                        crate::Value::Text(s) if s.len() > MAX_VALIDATION_TEXT_BYTES => {
                            cx.err(format!(
                                "text variable value must be at most {MAX_VALIDATION_TEXT_BYTES} bytes"
                            ));
                        }
                        _ => {}
                    }
                    let is_number = matches!(v.value, crate::Value::Number(_));
                    if let Some(random) = &v.random_start {
                        if !is_number {
                            cx.err_at("random_start", "random_start needs a number variable");
                        } else if random.whole_bounds().is_none() {
                            cx.err_at(
                                "random_start",
                                "random_start must have two finite numbers within ±2^53",
                            );
                        }
                    }
                    if v.empty_when_zero && !is_number {
                        cx.err_at("empty_when_zero", "empty_when_zero needs a number variable");
                    }
                });
                if cx.should_stop() {
                    return;
                }
            }
        });
    }

    fn check_scenes<'a>(&'a self, cx: &mut Ctx<'a>) -> (BTreeSet<&'a str>, usize) {
        let mut scene_ids = BTreeSet::new();
        let mut slide_ids = BTreeSet::new();
        let mut slide_count = 0usize;
        cx.with_field("scenes", |cx| {
            for (si, scene) in self.scenes.iter().enumerate() {
                cx.set_phase(Phase::Scene(si, ContainerPhase::Header));
                cx.with_index(si, |cx| {
                    if !scene_ids.insert(scene.id.as_str()) {
                        cx.err(format!("duplicate scene id {:?}", scene.id));
                        if cx.should_stop() {
                            return;
                        }
                    }
                    // Old files may hold other ids or titles, so these are warnings.
                    if !cx.skip_warnings {
                        if !valid_name(&scene.id) {
                            cx.warn_at(
                                "id",
                                format!(
                                    "scene id {:?} should be 1-128 chars of [A-Za-z0-9_-]",
                                    scene.id
                                ),
                            );
                        }
                        if scene.title.trim().is_empty() {
                            cx.warn_at("title", "scene title is empty");
                        }
                        if scene.slides.is_empty() {
                            cx.warn_at("slides", format!("scene {:?} is empty", scene.id));
                        }
                    }
                    if let Some(start) = &scene.start_slide
                        && !scene.slides.iter().any(|slide| slide.id == *start)
                    {
                        cx.err_at(
                            "start_slide",
                            format!("scene start_slide {start:?} does not exist in this scene"),
                        );
                        if cx.should_stop() {
                            return;
                        }
                    }
                    cx.with_field("slides", |cx| {
                        for (li, slide) in scene.slides.iter().enumerate() {
                            slide_count += 1;
                            cx.set_phase(Phase::Scene(si, ContainerPhase::Slide(li)));
                            cx.with_index(li, |cx| {
                                if !valid_name(&slide.id) {
                                    cx.err(format!(
                                        "slide id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                                        slide.id
                                    ));
                                }
                                if !slide_ids.insert(slide.id.as_str()) {
                                    cx.err(format!("duplicate slide id {:?}", slide.id));
                                }
                                if !cx.should_stop() {
                                    check_slide(self, cx, slide);
                                }
                            });
                            if cx.should_stop() {
                                return;
                            }
                        }
                    });
                });
                if cx.should_stop() {
                    return;
                }
            }
        });
        (slide_ids, slide_count)
    }

    /// True when validation found no errors (warnings are allowed).
    #[must_use]
    pub fn is_playable(&self) -> bool {
        self.first_error().is_none()
    }
}

/// Bounded, unique, clean font faces stored under `fonts/`.
fn check_course_fonts(course: &Course, cx: &mut Ctx<'_>) {
    if course.fonts.len() > crate::MAX_FONT_FACES {
        cx.err_at(
            "fonts",
            format!(
                "a course may register at most {} font faces, found {}",
                crate::MAX_FONT_FACES,
                course.fonts.len()
            ),
        );
    }
    if course.fonts.is_empty() || cx.should_stop() {
        return;
    }
    let mut seen = BTreeSet::new();
    cx.with_field("fonts", |cx| {
        for (i, face) in course.fonts.iter().enumerate() {
            cx.with_index(i, |cx| {
                let family = face.family.trim();
                if family.is_empty() {
                    cx.err_at("family", "font family is empty");
                } else if family.chars().count() > crate::MAX_FONT_FAMILY_CHARS {
                    cx.err_at(
                        "family",
                        format!(
                            "font family may be at most {} characters",
                            crate::MAX_FONT_FAMILY_CHARS
                        ),
                    );
                } else if family.chars().any(char::is_control) {
                    cx.err_at("family", "font family must not contain control characters");
                }
                let key = (
                    family.to_ascii_lowercase(),
                    face.style,
                    face.weight_value(),
                    face.fallback.then(|| face.src.trim()),
                );
                if !seen.insert(key) {
                    cx.err(format!(
                        "duplicate font face for family {family:?}, style {:?} and weight {}",
                        face.style,
                        face.weight_value()
                    ));
                }
                let src = face.src.trim();
                if src.is_empty() {
                    cx.err_at("src", "font src is empty");
                } else if !is_safe_relative_path(src) {
                    cx.err_at(
                        "src",
                        format!("font src {src:?} must be a safe relative path under media/"),
                    );
                } else if !src.starts_with("fonts/") {
                    cx.err_at("src", format!("font src {src:?} must be under fonts/"));
                } else if !(ends_with_ignore_ascii_case(src, ".ttf")
                    || ends_with_ignore_ascii_case(src, ".otf")
                    || ends_with_ignore_ascii_case(src, ".ttc")
                    || ends_with_ignore_ascii_case(src, ".otc"))
                {
                    cx.err_at(
                        "src",
                        format!("font src {src:?} must be a .ttf or .otf file (or .ttc/.otc)"),
                    );
                }
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}

/// The course-wide background track, when one is set.
fn check_background_audio(course: &Course, cx: &mut Ctx<'_>) {
    let Some(audio) = &course.background_audio else {
        return;
    };
    let src = audio.src.trim();
    if src.is_empty() {
        cx.err_at("background_audio/src", "background audio src is empty");
    } else if !is_safe_relative_path(src) {
        cx.err_at(
            "background_audio/src",
            format!("background audio src {src:?} must be a safe relative path under media/"),
        );
    }
    if !audio.volume.is_finite() || !(0.0..=1.0).contains(&audio.volume) {
        cx.err_at(
            "background_audio/volume",
            "background audio volume must be finite and within 0.0..=1.0",
        );
    }
    if audio
        .duck_to
        .is_some_and(|level| !(0.0..=1.0).contains(&level))
    {
        cx.err_at(
            "background_audio/duck_to",
            "background audio duck_to must be within 0.0..=1.0",
        );
    }
}

/// Warn when a font name is neither Inter nor a registered course family.
pub(super) fn check_font_name(course: &Course, cx: &mut Ctx<'_>, name: &str, suffix: &str) {
    if cx.skip_warnings {
        return;
    }
    let name = name.trim();
    if name.is_empty() {
        cx.warn_at(suffix, "font name is empty; Inter is used instead");
    } else if !course.has_font_family(name) {
        cx.warn_font_at(
            suffix,
            name,
            format!("font {name:?} is not Inter or a course font; Inter is used instead"),
        );
    }
}

/// The player's own colours, corners and font.
fn check_player_theme(course: &Course, cx: &mut Ctx<'_>) {
    let player = &course.theme.player;
    for (name, color) in player.optional_colors() {
        if let Some(color) = color.filter(|color| !color.is_valid()) {
            cx.err_at(
                &format!("theme/player/{name}"),
                format!("color {:?} is not #RRGGBB or #RRGGBBAA", color.0),
            );
        }
    }
    if player
        .radius
        .is_some_and(|radius| radius > crate::MAX_PLAYER_RADIUS)
    {
        cx.err_at(
            "theme/player/radius",
            format!(
                "the player's corners must be from 0 to {} points",
                crate::MAX_PLAYER_RADIUS
            ),
        );
    }
    if !player.theme_font
        && let Some(font) = &player.font
    {
        check_font_name(course, cx, font, "theme/player/font");
    }
}

/// The course's caption style: a font that exists, and numbers and colours in range
/// (a loaded course is clamped already; one built in code may not be).
fn check_caption_style(course: &Course, cx: &mut Ctx<'_>) {
    let style = &course.player.caption_style;
    if let Some(font) = &style.font {
        check_font_name(course, cx, font, "player/caption_style/font");
    }
    let colour_ok = |c: &str| crate::caption_style::parse_rgb(c).is_some();
    if !(crate::caption_style::MIN_CAPTION_SIZE_PERMILLE
        ..=crate::caption_style::MAX_CAPTION_SIZE_PERMILLE)
        .contains(&style.size_permille)
        || style.background_opacity > 100
        || !colour_ok(&style.text_color)
        || !colour_ok(&style.background_color)
    {
        cx.err_at(
            "player/caption_style",
            "caption style has an out-of-range size or opacity, or a colour that is not #RRGGBB",
        );
    }
}

fn check_palette(course: &Course, cx: &mut Ctx<'_>) {
    let palette = &course.theme.palette;
    if palette.len() > crate::MAX_PALETTE_COLORS {
        cx.err_at(
            "theme/palette",
            format!(
                "a palette holds at most {} colours",
                crate::MAX_PALETTE_COLORS
            ),
        );
    }
    if palette.is_empty() || cx.should_stop() {
        return;
    }
    let mut ids = BTreeSet::new();
    cx.with_field("theme", |cx| {
        cx.with_field("palette", |cx| {
            for (i, entry) in palette.iter().enumerate() {
                cx.with_index(i, |cx| {
                    if !valid_name(&entry.id) {
                        cx.err(format!(
                            "palette id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                            entry.id
                        ));
                    }
                    if !ids.insert(entry.id.as_str()) {
                        cx.err(format!("duplicate palette id {:?}", entry.id));
                    }
                    if entry.name.trim().is_empty() {
                        cx.err("palette colour name is empty");
                    }
                    if !entry.color.is_valid() {
                        cx.err_at(
                            "color",
                            format!("color {:?} is not #RRGGBB or #RRGGBBAA", entry.color.0),
                        );
                    }
                });
                if cx.should_stop() {
                    return;
                }
            }
        });
    });
}

fn check_editor_settings<'a>(course: &'a Course, cx: &mut Ctx<'a>) {
    let has_guides = !course.editor.guides.is_empty() || !course.editor.slide_guides.is_empty();
    let Some(ds) = &course.editor.default_shape else {
        if has_guides {
            cx.with_field("editor", |cx| check_editor_guides(&course.editor, cx));
        }
        return;
    };
    cx.with_field("editor", |cx| {
        if has_guides {
            check_editor_guides(&course.editor, cx);
            if cx.should_stop() {
                return;
            }
        }
        cx.with_field("default_shape", |cx| {
            if !ds.fill.is_valid() {
                cx.err_at(
                    "fill",
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", ds.fill.0),
                );
            }
            if let Some(fill_style) = &ds.fill_style {
                objects::check_fill_style_at(cx, "fill_style", fill_style);
            }
            if let Some(outline) = &ds.outline {
                cx.with_field("outline", |cx| objects::check_outline(cx, outline));
            }
            if let Some(shadow) = &ds.shadow {
                cx.with_field("shadow", |cx| objects::check_shadow(cx, shadow));
            }
            if let Some(glow) = &ds.glow {
                cx.with_field("glow", |cx| objects::check_glow(cx, glow));
            }
            if let Some(reflection) = &ds.reflection {
                cx.with_field("reflection", |cx| objects::check_reflection(cx, reflection));
            }
            if let Some(soft_edge) = ds.soft_edge
                && (!soft_edge.is_finite() || !(0.0..=crate::MAX_SOFT_EDGE).contains(&soft_edge))
            {
                cx.err_at(
                    "soft_edge",
                    format!(
                        "soft edge must be a finite number in 0..={}",
                        crate::MAX_SOFT_EDGE
                    ),
                );
            }
            if let Some(effect_3d) = &ds.effect_3d {
                objects::check_effect_3d_at(cx, "effect_3d", Some(effect_3d));
            }
            if !ds.opacity.is_finite() || !(0.0..=1.0).contains(&ds.opacity) {
                cx.err_at("opacity", "opacity must be finite and within 0..=1");
            }
            if let Some(style) = &ds.text_style {
                if !style.color.is_valid() {
                    cx.err_at(
                        "text_style/color",
                        format!("color {:?} is not #RRGGBB or #RRGGBBAA", style.color.0),
                    );
                }
                objects::check_font_size(cx, "text_style/size", style.size);
                check_font_name(course, cx, &style.font, "text_style/font");
                objects::check_insets_at(cx, "text_style/insets", style.insets.as_ref());
                objects::check_text_style_extras(cx, "text_style", style);
            }
        });
    });
}

fn check_editor_guides<'a>(editor: &'a crate::EditorSettings, cx: &mut Ctx<'a>) {
    let valid_pos = |at: f32| {
        at.is_finite()
            && (-crate::MAX_OBJECT_FRAME_SIZE..=crate::MAX_OBJECT_FRAME_SIZE).contains(&at)
    };
    if !editor.guides.is_empty() {
        cx.with_field("guides", |cx| {
            for (i, guide) in editor.guides.iter().enumerate() {
                if !valid_pos(guide.at) {
                    cx.with_index(i, |cx| {
                        cx.err_at(
                            "at",
                            format!(
                                "guide position must be finite and within ±{}",
                                crate::MAX_OBJECT_FRAME_SIZE
                            ),
                        );
                    });
                }
                if cx.should_stop() {
                    return;
                }
            }
        });
    }
    if cx.should_stop() || editor.slide_guides.is_empty() {
        return;
    }
    cx.with_field("slide_guides", |cx| {
        for (slide_id, guides) in &editor.slide_guides {
            cx.with_key(slide_id.as_str(), |cx| {
                for (i, guide) in guides.iter().enumerate() {
                    if !valid_pos(guide.at) {
                        cx.with_index(i, |cx| {
                            cx.err_at(
                                "at",
                                format!(
                                    "guide position must be finite and within ±{}",
                                    crate::MAX_OBJECT_FRAME_SIZE
                                ),
                            );
                        });
                    }
                    if cx.should_stop() {
                        return;
                    }
                }
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}

fn check_text_styles(course: &Course, cx: &mut Ctx<'_>) {
    let styles = &course.text_styles;
    if styles.len() > crate::MAX_TEXT_STYLES {
        cx.err_at(
            "text_styles",
            format!(
                "a course holds at most {} text styles",
                crate::MAX_TEXT_STYLES
            ),
        );
    }
    if styles.is_empty() || cx.should_stop() {
        return;
    }
    let mut ids = BTreeSet::new();
    cx.with_field("text_styles", |cx| {
        for (i, named) in styles.iter().enumerate() {
            cx.with_index(i, |cx| {
                if !valid_name(&named.id) {
                    cx.err(format!(
                        "text style id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                        named.id
                    ));
                }
                if !ids.insert(named.id.as_str()) {
                    cx.err(format!("duplicate text style id {:?}", named.id));
                }
                if named.name.trim().is_empty() {
                    cx.err("text style name is empty");
                }
                if !named.style.color.is_valid() {
                    cx.err_at(
                        "style/color",
                        format!(
                            "color {:?} is not #RRGGBB or #RRGGBBAA",
                            named.style.color.0
                        ),
                    );
                }
                objects::check_font_size(cx, "style/size", named.style.size);
                check_font_name(course, cx, &named.style.font, "style/font");
                objects::check_insets(cx, named.style.insets.as_ref());
                objects::check_text_style_extras(cx, "style", &named.style);
                if let Some(paragraph) = &named.paragraphs {
                    check_paragraphs(cx, std::slice::from_ref(paragraph));
                }
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}

fn comment_text_has_bad_control(text: &str) -> bool {
    text.chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\r' | '\n'))
}

/// The text fields of one comment: its text, reviewer, date, round and source.
fn check_comment_text_fields(cx: &mut Ctx<'_>, comment: &crate::Comment) {
    if comment.text.trim().is_empty() {
        cx.err_at("text", "comment text is empty");
    } else if comment.text.len() > crate::MAX_COMMENT_TEXT_BYTES {
        cx.err_at(
            "text",
            format!(
                "comment text is longer than {} bytes",
                crate::MAX_COMMENT_TEXT_BYTES
            ),
        );
    } else if comment_text_has_bad_control(&comment.text) {
        cx.err_at("text", "comment text must not contain control characters");
    }
    if comment.reviewer.len() > crate::MAX_COMMENT_REVIEWER_BYTES {
        cx.err_at(
            "reviewer",
            format!(
                "reviewer name is longer than {} bytes",
                crate::MAX_COMMENT_REVIEWER_BYTES
            ),
        );
    } else if comment_text_has_bad_control(&comment.reviewer) {
        cx.err_at(
            "reviewer",
            "reviewer name must not contain control characters",
        );
    }
    if comment.date.chars().count() > crate::MAX_COMMENT_DATE_CHARS {
        cx.err_at(
            "date",
            format!(
                "comment date is longer than {} characters",
                crate::MAX_COMMENT_DATE_CHARS
            ),
        );
    } else if comment_text_has_bad_control(&comment.date) {
        cx.err_at("date", "comment date must not contain control characters");
    }
    if comment.round == 0 {
        cx.err_at("round", "comment round must be at least 1");
    }
    if comment.source_course_id.chars().count() > crate::MAX_COMMENT_ID_CHARS {
        cx.err_at(
            "course_id",
            format!(
                "source course id is longer than {} characters",
                crate::MAX_COMMENT_ID_CHARS
            ),
        );
    } else if comment_text_has_bad_control(&comment.source_course_id) {
        cx.err_at(
            "course_id",
            "source course id must not contain control characters",
        );
    }
    if comment.source_course_version.len() > crate::MAX_COMMENT_REVIEWER_BYTES {
        cx.err_at(
            "course_version",
            format!(
                "source course version is longer than {} bytes",
                crate::MAX_COMMENT_REVIEWER_BYTES
            ),
        );
    } else if comment_text_has_bad_control(&comment.source_course_version) {
        cx.err_at(
            "course_version",
            "source course version must not contain control characters",
        );
    }
}

/// Review comments: kept even when their slide was deleted (a warning flags
/// them "slide deleted"), but ids, texts and reply chains must stay sane so a
/// hostile file cannot hide behind a comment list.
fn check_comments(course: &Course, cx: &mut Ctx<'_>) {
    if course.comments.len() > crate::MAX_COMMENTS {
        cx.err_at(
            "comments",
            format!(
                "a course holds at most {} comments, found {}",
                crate::MAX_COMMENTS,
                course.comments.len()
            ),
        );
        if cx.should_stop() {
            return;
        }
    }
    if course.comments.is_empty() {
        return;
    }
    let bad_control = comment_text_has_bad_control;
    let mut slides: BTreeMap<&str, &Slide> = BTreeMap::new();
    for slide in course
        .scenes
        .iter()
        .flat_map(|s| s.slides.iter())
        .chain(course.banks.iter().flat_map(|b| b.slides.iter()))
        .chain(course.masters.iter())
        .chain(course.templates.iter())
        .chain(course.feedback_layouts.iter())
        .chain(course.components.iter())
    {
        slides.entry(slide.id.as_str()).or_insert(slide);
    }
    let ids: BTreeSet<&str> = course.comments.iter().map(|c| c.id.as_str()).collect();
    // Reply chains must not loop: walk each chain once, remembering the
    // comments already shown to end. Parents are resolved to indexes once
    // and each walk stamps its path in a side array, so checking a chain
    // of any length stays linear instead of rescanning the path per link.
    let mut index_by_id: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (i, comment) in course.comments.iter().enumerate() {
        index_by_id.insert(comment.id.as_str(), i);
    }
    let parent_indexes: Vec<Option<usize>> = course
        .comments
        .iter()
        .map(|c| {
            c.reply_to
                .as_deref()
                .and_then(|parent| index_by_id.get(parent).copied())
        })
        .collect();
    // 0 = not checked yet, 1 = chain ends, 2 = in (or leading into) a cycle.
    let mut chain_state: Vec<u8> = vec![0; course.comments.len()];
    let mut walk_marks: Vec<u32> = vec![0; course.comments.len()];
    let mut walk_token: u32 = 0;
    let mut cyclic: BTreeSet<&str> = BTreeSet::new();
    let mut path: Vec<usize> = Vec::new();
    for start in 0..course.comments.len() {
        if chain_state[start] != 0 {
            continue;
        }
        walk_token = walk_token.wrapping_add(1);
        if walk_token == 0 {
            walk_marks.iter_mut().for_each(|mark| *mark = 0);
            walk_token = 1;
        }
        path.clear();
        let mut current: Option<usize> = Some(start);
        let mut ok = true;
        while let Some(index) = current {
            match chain_state[index] {
                1 => break,
                2 => {
                    ok = false;
                    break;
                }
                _ if walk_marks[index] == walk_token => {
                    ok = false;
                    break;
                }
                _ => {}
            }
            walk_marks[index] = walk_token;
            path.push(index);
            current = parent_indexes[index];
        }
        for &index in &path {
            chain_state[index] = if ok { 1 } else { 2 };
            if !ok {
                cyclic.insert(course.comments[index].id.as_str());
            }
        }
    }
    cx.with_field("comments", |cx| {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for (i, comment) in course.comments.iter().enumerate() {
            cx.with_index(i, |cx| {
                let id = comment.id.trim();
                if id.is_empty() {
                    cx.err("comment id is empty");
                } else if id.chars().count() > crate::MAX_COMMENT_ID_CHARS {
                    cx.err(format!(
                        "comment id is longer than {} characters",
                        crate::MAX_COMMENT_ID_CHARS
                    ));
                } else if bad_control(id) {
                    cx.err("comment id must not contain control characters");
                }
                if !seen.insert(comment.id.as_str()) {
                    cx.err(format!("duplicate comment id {:?}", comment.id));
                }
                if comment.reply_to.as_deref() == Some(comment.id.as_str()) {
                    cx.err("a comment must not reply to itself");
                } else if cyclic.contains(comment.id.as_str()) {
                    cx.err(format!(
                        "comment {:?} is in a reply cycle",
                        comment.id
                    ));
                }
                if let Some(parent) = &comment.reply_to {
                    if parent.trim().is_empty() {
                        cx.err_at("reply_to", "reply_to is empty");
                    } else if !ids.contains(parent.as_str()) {
                        cx.warn_at(
                            "reply_to",
                            format!(
                                "comment {:?} replies to {parent:?}, which is not in the course",
                                comment.id
                            ),
                        );
                    }
                }
                if comment.slide_id.trim().is_empty() {
                    cx.err_at("slide_id", "comment slide id is empty");
                } else if let Some(slide) = slides.get(comment.slide_id.as_str()) {
                    if let Some(layer) = &comment.layer_id
                        && !layer.trim().is_empty()
                        && !slide.layers.iter().any(|l| &l.id == layer)
                    {
                        cx.warn_at(
                            "layer_id",
                            format!(
                                "comment {:?} is on layer {layer:?}, which is not on slide {:?}",
                                comment.id, comment.slide_id
                            ),
                        );
                    }
                } else {
                    cx.warn_at(
                        "slide_id",
                        format!(
                            "slide deleted: comment {:?} is on slide {:?}, which is not in the course",
                            comment.id, comment.slide_id
                        ),
                    );
                }
                if comment.x.is_some_and(|v| !v.is_finite()) {
                    cx.err_at("x", "comment x must be a finite number");
                }
                if comment.y.is_some_and(|v| !v.is_finite()) {
                    cx.err_at("y", "comment y must be a finite number");
                }
                check_comment_text_fields(cx, comment);
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}

/// A playing master video is copied onto each slide using the master (see
/// `Slide::master_playing_objects`), so its cues must fit that slide's timeline too.
/// Reported at the using slide's `master`.
///
/// `only` limits the check to slides involved with that id: the slide itself, or every slide
/// using the master of that id.
/// The clip time of a video cue past `timeline_ms`, when it is past it.
/// A clip with no trim and no cuts keeps the old file-time comparison;
/// otherwise the cue's clip time (through [`crate::ClipMap`]) is what is
/// compared, and a cue in a removed part or outside the trim never
/// counts as past the timeline.
fn master_cue_past_timeline(o: &crate::Object, cue: &crate::Cue, timeline_ms: u32) -> Option<f64> {
    let crate::ObjectKind::Video { trim, cuts, .. } = &o.kind else {
        return None;
    };
    let map = o.clip_map(None)?;
    if trim.is_none() && cuts.is_empty() && map.is_normal_rate() {
        return (cue.at_ms.is_finite() && cue.at_ms > f64::from(timeline_ms)).then_some(cue.at_ms);
    }
    map.file_to_clip_f64(cue.at_ms)
        .filter(|clip_ms| *clip_ms > f64::from(timeline_ms))
}

fn master_cue_message(
    o: &crate::Object,
    master_id: &str,
    cue: &crate::Cue,
    clip_ms: f64,
    timeline_ms: u32,
    slide_id: &str,
) -> String {
    let legacy = match &o.kind {
        crate::ObjectKind::Video {
            trim, cuts, rate, ..
        } => trim.is_none() && cuts.is_empty() && crate::is_normal_media_rate(rate),
        _ => true,
    };
    if legacy {
        format!(
            "master {master_id:?} video {:?} has cue {:?} at {} ms, past the {} ms timeline of slide {slide_id:?} that uses the master; lengthen the slide or move the cue",
            o.id, cue.id, cue.at_ms, timeline_ms
        )
    } else {
        format!(
            "master {master_id:?} video {:?} has cue {:?} at {clip_ms} ms in the trimmed clip ({} ms in the file), past the {} ms timeline of slide {slide_id:?} that uses the master; lengthen the slide or move the cue",
            o.id, cue.id, cue.at_ms, timeline_ms
        )
    }
}

fn check_master_media_cues(course: &Course, cx: &mut Ctx<'_>, only: Option<&str>) {
    if course.masters.is_empty() {
        return;
    }
    let check = |cx: &mut Ctx<'_>, slide: &Slide| {
        // A slide that hides its master's graphics never takes the master's
        // video, so its cues cannot run past that slide's timeline; a layout that
        // hides graphics drops its parent's the same way.
        let masters = course.slide_masters(slide);
        if only.is_some_and(|id| slide.id != id && !masters.iter().any(|m| m.id == id)) {
            return;
        }
        for master in masters {
            let moving = master.master_playing_objects();
            for o in master
                .objects
                .iter()
                .filter(|o| moving.contains(o.id.as_str()))
            {
                let crate::ObjectKind::Video { cues, .. } = &o.kind else {
                    continue;
                };
                if let Some((cue, clip_ms)) = cues.iter().find_map(|c| {
                    master_cue_past_timeline(o, c, slide.duration_ms).map(|clip_ms| (c, clip_ms))
                }) {
                    cx.err_at(
                        "master",
                        master_cue_message(
                            o,
                            &master.id,
                            cue,
                            clip_ms,
                            slide.duration_ms,
                            &slide.id,
                        ),
                    );
                    if cx.should_stop() {
                        return;
                    }
                }
            }
        }
    };
    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            cx.set_phase(Phase::MasterMediaCueSceneSlide(si, li));
            cx.with_field_index("scenes", si, |cx| {
                cx.with_field_index("slides", li, |cx| check(cx, slide));
            });
            if cx.should_stop() {
                return;
            }
        }
    }
    for (bi, bank) in course.banks.iter().enumerate() {
        for (li, slide) in bank.slides.iter().enumerate() {
            cx.set_phase(Phase::MasterMediaCueBankSlide(bi, li));
            cx.with_field_index("banks", bi, |cx| {
                cx.with_field_index("slides", li, |cx| check(cx, slide));
            });
            if cx.should_stop() {
                return;
            }
        }
    }
}

/// Check the originals of components: their ids, their content, and the size limits.
fn check_components(course: &Course, cx: &mut Ctx<'_>, slide_ids: &BTreeSet<&str>) {
    if !course.components.is_empty() {
        let mut ids = BTreeSet::new();
        cx.with_field("components", |cx| {
            if course.components.len() > crate::MAX_COMPONENTS {
                cx.err(format!(
                    "a course holds at most {} components",
                    crate::MAX_COMPONENTS
                ));
                return;
            }
            for (i, component) in course.components.iter().enumerate() {
                cx.with_index(i, |cx| {
                    let id = component.id.as_str();
                    if !valid_name(id) {
                        cx.err(format!(
                            "component id {id:?} must be 1-128 chars of [A-Za-z0-9_-]"
                        ));
                    }
                    let clash = slide_ids.contains(id)
                        || course.masters.iter().any(|m| m.id == id)
                        || course.templates.iter().any(|t| t.id == id)
                        || course.feedback_layouts.as_ref().is_some_and(|l| l.id == id);
                    if clash {
                        cx.err(format!(
                            "component id {id:?} is also a slide, master or template id"
                        ));
                    }
                    if !ids.insert(id) {
                        cx.err(format!("duplicate component id {id:?}"));
                    }
                    if !cx.should_stop() {
                        check_component(course, cx, component);
                    }
                });
                if cx.should_stop() {
                    return;
                }
            }
        });
        if cx.should_stop() {
            return;
        }
    }
    let totals = course.component_copy_totals();
    if totals.objects > crate::MAX_COMPONENT_COPY_OBJECTS
        || totals.triggers > crate::MAX_COMPONENT_COPY_TRIGGERS
    {
        cx.err_at("components", crate::ComponentError::TooLarge.to_string());
    }
}

fn check_masters_and_templates(course: &Course, cx: &mut Ctx<'_>, slide_ids: &BTreeSet<&str>) {
    let mut master_ids = BTreeSet::new();
    if !course.masters.is_empty() {
        cx.with_field("masters", |cx| {
            for (mi, master) in course.masters.iter().enumerate() {
                cx.with_index(mi, |cx| {
                    if !valid_name(&master.id) {
                        cx.err(format!(
                            "master id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                            master.id
                        ));
                    }
                    if !master_ids.insert(master.id.as_str()) {
                        cx.err(format!("duplicate master id {:?}", master.id));
                    }
                    if slide_ids.contains(master.id.as_str()) {
                        cx.err(format!(
                            "master id {:?} is also a slide id; slide ids are unique across scenes and masters",
                            master.id
                        ));
                    }
                    if !cx.should_stop() {
                        check_master(course, cx, master);
                    }
                });
                if cx.should_stop() {
                    return;
                }
            }
        });
    }
    if !cx.skip_warnings && !cx.should_stop() {
        check_layout_links(course, cx);
    }
    if cx.should_stop() {
        return;
    }
    if !course.templates.is_empty() {
        let mut template_ids = BTreeSet::new();
        cx.with_field("templates", |cx| {
            for (ti, template) in course.templates.iter().enumerate() {
                cx.with_index(ti, |cx| {
                    if !valid_name(&template.id) {
                        cx.err(format!(
                            "template id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                            template.id
                        ));
                    }
                    if !template_ids.insert(template.id.as_str()) {
                        cx.err(format!("duplicate template id {:?}", template.id));
                    }
                    if slide_ids.contains(template.id.as_str())
                        || master_ids.contains(template.id.as_str())
                    {
                        cx.err(format!(
                            "template id {:?} is also a slide or master id; slide ids are unique across scenes, masters and templates",
                            template.id
                        ));
                    }
                    if template.draw.is_some() {
                        cx.err_at(
                            "draw",
                            format!("template {:?} must not have draw", template.id),
                        );
                    }
                    if template.preserve {
                        cx.err_at(
                            "preserve",
                            "preserve is only for a master; a slide or template cannot be preserved",
                        );
                    }
                    if !cx.should_stop() {
                        for (oi, object) in template.objects.iter().enumerate() {
                            if object.placeholder.is_some() {
                                cx.with_field_index("objects", oi, |cx| {
                                    cx.err_at(
                                        "placeholder",
                                        format!(
                                            "object {:?} is a placeholder; placeholders are only allowed on a master",
                                            object.id
                                        ),
                                    );
                                });
                            }
                            if cx.should_stop() {
                                break;
                            }
                        }
                    }
                    if !cx.should_stop() {
                        for (li, layer) in template.layers.iter().enumerate() {
                            if cx.should_stop() {
                                break;
                            }
                            for (oi, object) in layer.objects.iter().enumerate() {
                                if object.placeholder.is_some() {
                                    cx.with_field_index("layers", li, |cx| {
                                        cx.with_field_index("objects", oi, |cx| {
                                            cx.err_at(
                                                "placeholder",
                                                format!(
                                                    "object {:?} is a placeholder; placeholders are only allowed on a master",
                                                    object.id
                                                ),
                                            );
                                        });
                                    });
                                }
                                if cx.should_stop() {
                                    break;
                                }
                            }
                        }
                    }
                });
                if cx.should_stop() {
                    return;
                }
            }
        });
    }
    check_master_media_cues(course, cx, None);
    if cx.skip_warnings || cx.should_stop() {
        return;
    }
    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            if let Some(ref master) = slide.master
                && !master_ids.contains(master.as_str())
            {
                cx.set_phase(Phase::MissingMasterSceneSlide(si, li));
                cx.with_field_index("scenes", si, |cx| {
                    cx.with_field_index("slides", li, |cx| {
                        cx.warn_at(
                            "master",
                            format!(
                                "slide {:?} names master {master:?}, which does not exist; it draws with no master",
                                slide.id
                            ),
                        );
                    });
                });
            }
        }
    }
    for (bi, bank) in course.banks.iter().enumerate() {
        for (li, slide) in bank.slides.iter().enumerate() {
            if let Some(ref master) = slide.master
                && !master_ids.contains(master.as_str())
            {
                cx.set_phase(Phase::MissingMasterBankSlide(bi, li));
                cx.with_field_index("banks", bi, |cx| {
                    cx.with_field_index("slides", li, |cx| {
                        cx.warn_at(
                            "master",
                            format!(
                                "question-bank slide {:?} names master {master:?}, which does not exist; it draws with no master",
                                slide.id
                            ),
                        );
                    });
                });
            }
        }
    }
}

fn check_banks<'a>(course: &'a Course, cx: &mut Ctx<'a>, slide_ids: &mut BTreeSet<&'a str>) {
    if course.banks.is_empty() {
        return;
    }
    let mut bank_ids = BTreeSet::new();
    cx.with_field("banks", |cx| {
        for (bi, bank) in course.banks.iter().enumerate() {
            cx.set_phase(Phase::Bank(bi, ContainerPhase::Header));
            cx.with_index(bi, |cx| {
                if !valid_name(&bank.id) {
                    cx.err(format!(
                        "bank id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                        bank.id
                    ));
                }
                if !bank_ids.insert(bank.id.as_str()) {
                    cx.err(format!("duplicate bank id {:?}", bank.id));
                }
                if bank.title.trim().is_empty() {
                    cx.err_at("title", "bank title is empty");
                }
                if cx.should_stop() {
                    return;
                }
                cx.with_field("slides", |cx| {
                    for (si, slide) in bank.slides.iter().enumerate() {
                        cx.set_phase(Phase::Bank(bi, ContainerPhase::Slide(si)));
                        cx.with_index(si, |cx| {
                            if !valid_name(&slide.id) {
                                cx.err(format!(
                                    "slide id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                                    slide.id
                                ));
                            }
                            if !slide_ids.insert(slide.id.as_str()) {
                                cx.err(format!("duplicate slide id {:?}", slide.id));
                            }
                            if !cx.should_stop() {
                                check_slide(course, cx, slide);
                            }
                            if !cx.should_stop() {
                                check_bank_slide(cx, slide);
                            }
                        });
                        if cx.should_stop() {
                            return;
                        }
                    }
                });
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}

fn check_bank_slide(cx: &mut Ctx<'_>, slide: &Slide) {
    if slide.question.is_none() {
        cx.err_at(
            "question",
            format!("bank slide {:?} must have a question", slide.id),
        );
    }
    if slide.draw.is_some() {
        cx.err_at(
            "draw",
            format!("bank slide {:?} must not have draw", slide.id),
        );
    }
}

fn check_single_draw(course: &Course, cx: &mut Ctx<'_>, slide: &Slide, draw: &crate::BankDraw) {
    let bank = course.bank(&draw.bank);
    if bank.is_none() {
        cx.err(format!("draw bank {:?} does not exist", draw.bank));
    }
    if slide.question.is_some() {
        cx.err(format!(
            "slide {:?} with draw must not have a question",
            slide.id
        ));
    }
    if draw.count == 0 {
        cx.err_at("count", "draw count must be at least 1");
    } else if let Some(bank) = bank {
        let size = bank.slides.len() as u64;
        if u64::from(draw.count) > size {
            cx.err_at(
                "count",
                format!(
                    "draw count {} is more than bank {:?} size {size}",
                    draw.count, draw.bank
                ),
            );
        }
    }
}

fn check_single_slide_draw_total(
    course: &Course,
    slide: &Slide,
    draw: &crate::BankDraw,
) -> Option<Issue> {
    let (bi, bank) = course
        .banks
        .iter()
        .enumerate()
        .find(|(_, b)| b.id == draw.bank)?;
    let mut total = 0u64;
    let mut saw_slide = false;
    for scene in &course.scenes {
        for s in &scene.slides {
            let d = if s.id == slide.id {
                saw_slide = true;
                slide.draw.as_ref()
            } else {
                s.draw.as_ref()
            };
            if let Some(d) = d
                && d.bank == draw.bank
            {
                total = total.saturating_add(u64::from(d.count));
            }
        }
    }
    if !saw_slide {
        total = total.saturating_add(u64::from(draw.count));
    }
    let size = bank.slides.len() as u64;
    if total > size {
        Some(Issue {
            severity: Severity::Error,
            path: format!("/banks/{bi}"),
            message: format!(
                "draw counts from bank {:?} add up to {total}, more than the bank size {size}",
                bank.id
            ),
            font: None,
            objects: Vec::new(),
        })
    } else {
        None
    }
}

fn check_draws(course: &Course, cx: &mut Ctx<'_>) {
    let mut totals: BTreeMap<&str, u64> = BTreeMap::new();
    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            let Some(draw) = &slide.draw else { continue };
            cx.set_phase(Phase::DrawSceneSlide(si, li));
            cx.with_field_index("scenes", si, |cx| {
                cx.with_field_index("slides", li, |cx| {
                    cx.with_field("draw", |cx| check_single_draw(course, cx, slide, draw));
                });
            });
            if cx.should_stop() {
                return;
            }
            if draw.count != 0 && course.bank(&draw.bank).is_some() {
                let total = totals.entry(draw.bank.as_str()).or_insert(0);
                *total = total.saturating_add(u64::from(draw.count));
            }
        }
    }
    if !totals.is_empty() {
        cx.set_phase(Phase::DrawBankTotals);
        check_draw_totals(course, cx, &totals);
    }
}

fn check_draw_totals(course: &Course, cx: &mut Ctx<'_>, totals: &BTreeMap<&str, u64>) {
    for (bi, bank) in course.banks.iter().enumerate() {
        let Some(total) = totals.get(bank.id.as_str()) else {
            continue;
        };
        let size = bank.slides.len() as u64;
        if *total > size {
            cx.with_field_index("banks", bi, |cx| {
                cx.err(format!(
                    "draw counts from bank {:?} add up to {total}, more than the bank size {size}",
                    bank.id
                ));
            });
            if cx.should_stop() {
                return;
            }
        }
    }
    quiz::check_draw_rules(course, cx);
}

fn check_tracking(course: &Course, cx: &mut Ctx<'_>) {
    quiz::check_quizzes(course, cx);
    if let Some(sv) = course.tracking.slides_viewed {
        match sv {
            SlidesViewedTracking::AtLeast { count: 0 } => {
                cx.err_at(
                    "tracking/slides_viewed/count",
                    "slides_viewed count must be at least 1",
                );
            }
            SlidesViewedTracking::AtLeast { count } => {
                let total = course.play_slide_count();
                if total > 0 && (count as usize) > total {
                    cx.warn_at(
                        "tracking/slides_viewed/count",
                        format!(
                            "slides_viewed count ({count}) exceeds the course slide count ({total}); completion will trigger after viewing all {total} slides"
                        ),
                    );
                }
            }
            SlidesViewedTracking::Percent { percent } if percent == 0 || percent > 100 => {
                cx.err_at(
                    "tracking/slides_viewed/percent",
                    "slides_viewed percent must be 1..=100",
                );
            }
            SlidesViewedTracking::Percent { .. } | SlidesViewedTracking::All => {}
        }
    }

    if let Some(qt) = &course.tracking.quiz {
        match qt {
            QuizTracking { slide: Some(id) } => {
                if course.slide_index(id).is_none() {
                    cx.warn_at(
                        "tracking/quiz/slide",
                        format!("quiz tracking slide {id:?} does not exist in play order"),
                    );
                } else if let Some(slide) = course.play_slide(id)
                    && slide.draw.is_none()
                    && !course.slide_submits_results(slide)
                    && slide.question.is_none()
                {
                    cx.warn_at(
                        "tracking/quiz/slide",
                        format!(
                            "quiz tracking slide {id:?} has no Submit results trigger or question; quiz score will be reported on slide entry"
                        ),
                    );
                }
            }
            QuizTracking { slide: None } => {
                if !course.has_graded_questions() && course.results_slides().next().is_none() {
                    cx.warn_at(
                        "tracking/quiz",
                        "quiz result tracking is enabled, but the course has no graded questions or results slide",
                    );
                }
            }
        }
        if course.reporting_quiz().is_none() {
            cx.warn_at(
                "tracking/quiz",
                "quiz result tracking is enabled, but no passing score is set in Course Info, Quiz",
            );
        }
    }

    if let Some(var_cond) = &course.tracking.variable {
        cx.with_field("tracking", |cx| {
            cx.with_field("variable", |cx| {
                triggers::check_course_condition(course, cx, var_cond, 1);
            });
        });
    }

    if course.tracking.mode == TrackingMode::All {
        if course.tracking.enabled_rule_count() == 0 {
            cx.warn_at(
                "tracking",
                "tracking mode is \"all\", but no completion rules are enabled",
            );
        }
        let has_complete_course = course.slides().any(|slide| {
            slide
                .triggers
                .iter()
                .chain(slide.layers.iter().flat_map(|layer| layer.triggers.iter()))
                .chain(course.kept_master_triggers(slide))
                .any(|t| !t.disabled && matches!(t.action, Action::CompleteCourse { .. }))
        });
        if has_complete_course {
            cx.warn_at(
                "tracking",
                "tracking mode is \"all\", but an enabled complete_course trigger will override it and report completion immediately",
            );
        }
    }
}

/// The warning for a course that never reports a result. It says nothing to an output
/// that no LMS receives.
pub const NO_RESULT_WARNING: &str =
    "this course never reports a result to the LMS: add a Finish button on the last slide";

fn check_course_results(course: &Course, cx: &mut Ctx<'_>) {
    if !course.reports_result() {
        cx.warn_at("scenes", crate::NO_RESULT_WARNING);
    }
}

/// Resources and glossary entries: unique valid ids, non-empty text, safe targets.
fn check_resources_and_glossary(course: &Course, cx: &mut Ctx<'_>) {
    if !course.resources.is_empty() {
        let mut ids = BTreeSet::new();
        cx.with_field("resources", |cx| {
            for (i, resource) in course.resources.iter().enumerate() {
                cx.with_index(i, |cx| {
                    if !valid_name(&resource.id) || !ids.insert(resource.id.as_str()) {
                        cx.err(format!(
                            "resource id {:?} is invalid or duplicated",
                            resource.id
                        ));
                    }
                    if resource.title.trim().is_empty() {
                        cx.err("resource title is empty");
                    }
                    match &resource.target {
                        crate::ResourceTarget::Url { url } => {
                            if !crate::is_valid_link_url(url) {
                                cx.err_at("target", "resource URL must be http, https or mailto");
                            }
                        }
                        crate::ResourceTarget::File { src } => {
                            if !is_safe_relative_path(src.trim()) {
                                cx.err_at(
                                    "target",
                                    format!("resource file {src:?} must be a safe relative path"),
                                );
                            }
                        }
                    }
                });
                if cx.should_stop() {
                    return;
                }
            }
        });
    }
    if cx.should_stop() || course.glossary.is_empty() {
        return;
    }
    let mut ids = BTreeSet::new();
    cx.with_field("glossary", |cx| {
        for (i, entry) in course.glossary.iter().enumerate() {
            cx.with_index(i, |cx| {
                if !valid_name(&entry.id) || !ids.insert(entry.id.as_str()) {
                    cx.err(format!(
                        "glossary id {:?} is invalid or duplicated",
                        entry.id
                    ));
                }
                if entry.term.trim().is_empty() {
                    cx.err("glossary term is empty");
                }
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}

/// The player logo must be a safe path to a picture.
fn check_logo(course: &Course, cx: &mut Ctx<'_>) {
    if let Some(logo) = &course.player.logo
        && !crate::is_image_src(logo)
    {
        cx.err_at(
            "player/logo",
            format!("player logo {logo:?} must be a safe relative path to an image"),
        );
    }
    if let Some(cover) = &course.player.cover
        && !crate::is_image_src(cover)
    {
        cx.err_at(
            "player/cover",
            format!("course image {cover:?} must be a safe relative path to an image"),
        );
    }
    let Some(backdrop) = &course.player.backdrop else {
        return;
    };
    if !crate::is_image_src(backdrop) {
        cx.err_at(
            "player/backdrop",
            format!(
                "the picture around the slide {backdrop:?} must be a safe relative path to an image"
            ),
        );
    } else if course.player.size == crate::PlayerSize::Fill {
        cx.warn_at(
            "player/backdrop",
            "the player fills the window with the slide's own background, so the picture around the slide never shows",
        );
    }
}

fn warn_dead_end(course: &Course, cx: &mut Ctx<'_>, slide: &Slide, si: usize, li: usize) {
    let Some((field, message)) = player_buttons::dead_end(course, slide) else {
        return;
    };
    cx.set_phase(Phase::BarOffDeadEnd(si, li));
    cx.with_field_index("scenes", si, |cx| {
        cx.with_field_index("slides", li, |cx| cx.warn_at(field, message));
    });
}

/// Warn on any non-last slide the learner cannot go on from: its player bar or its
/// Previous and Next are off, or its Next is replaced, and the slide, its layers and its master have no Next,
/// Jump, or Exit trigger.
fn check_bar_off_dead_ends(course: &Course, cx: &mut Ctx<'_>) {
    if cx.skip_warnings {
        return;
    }
    let total_slides: usize = course.scenes.iter().map(|s| s.slides.len()).sum();
    let mut seen = 0usize;
    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            seen += 1;
            if seen == total_slides {
                continue;
            }
            warn_dead_end(course, cx, slide, si, li);
        }
    }
}

/// Its own, its layers' and its master's triggers (master triggers play on the slide).
pub(crate) fn slide_has_forward_trigger(course: &Course, slide: &Slide) -> bool {
    slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .chain(course.kept_master_triggers(slide))
        .any(leads_forward)
}

/// Whether `trigger` takes the learner to another slide, out of the course or to its start.
pub(crate) fn leads_forward(trigger: &crate::Trigger) -> bool {
    !trigger.disabled
        && matches!(
            &trigger.action,
            crate::Action::JumpToSlide {
                target: crate::SlideTarget::Next
                    | crate::SlideTarget::Id(_)
                    | crate::SlideTarget::Scene(_),
            } | crate::Action::ExitCourse
                | crate::Action::RestartCourse { .. }
        )
}

/// Every "Next unlocks" rule, course-wide and per slide.
fn check_next_rules(course: &Course, cx: &mut Ctx<'_>) {
    cx.set_phase(Phase::NextRulesCourse);
    cx.with_field("player", |cx| {
        cx.with_field("next_requires", |cx| {
            check_next_rule(course, cx, &course.player.next_requires);
        });
    });
    if cx.should_stop() {
        return;
    }
    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            let has_override = slide
                .player
                .as_ref()
                .and_then(|overrides| overrides.next_requires.as_ref());
            let checks_video =
                course.player_for(slide).next_requires == crate::NextRequirement::VideosWatched;
            if has_override.is_some() || checks_video {
                cx.set_phase(Phase::NextRulesSceneSlide(si, li));
                cx.with_field_index("scenes", si, |cx| {
                    cx.with_field_index("slides", li, |cx| {
                        if let Some(rule) = has_override {
                            cx.with_field("player", |cx| {
                                cx.with_field("next_requires", |cx| {
                                    check_next_rule(course, cx, rule)
                                });
                            });
                        }
                        if checks_video && !cx.should_stop() {
                            check_slide_video_guard(course, cx, slide);
                        }
                    });
                });
                if cx.should_stop() {
                    return;
                }
            }
        }
    }
    for (bi, bank) in course.banks.iter().enumerate() {
        for (li, slide) in bank.slides.iter().enumerate() {
            let has_override = slide
                .player
                .as_ref()
                .and_then(|overrides| overrides.next_requires.as_ref());
            let checks_video =
                course.player_for(slide).next_requires == crate::NextRequirement::VideosWatched;
            if has_override.is_some() || checks_video {
                cx.set_phase(Phase::NextRulesBankSlide(bi, li));
                cx.with_field_index("banks", bi, |cx| {
                    cx.with_field_index("slides", li, |cx| {
                        if let Some(rule) = has_override {
                            cx.with_field("player", |cx| {
                                cx.with_field("next_requires", |cx| {
                                    check_next_rule(course, cx, rule)
                                });
                            });
                        }
                        if checks_video && !cx.should_stop() {
                            check_slide_video_guard(course, cx, slide);
                        }
                    });
                });
                if cx.should_stop() {
                    return;
                }
            }
        }
    }
}

/// Slides name saved learner progress by `uid`, so a stored uid should be unique
/// across scene and bank slides. A warning, not an error: a slide inserted from the
/// template library keeps the uid it was saved with, and that must stay possible.
fn check_slide_uids(course: &Course, cx: &mut Ctx<'_>) {
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            if is_uid_duplicate(&mut seen, slide) {
                cx.with_field_index("scenes", si, |cx| {
                    cx.with_field_index("slides", li, |cx| {
                        cx.warn(format!("duplicate slide uid {:?}; saved learner progress cannot tell these slides apart", slide.uid));
                    });
                });
                if cx.should_stop() {
                    return;
                }
            }
        }
    }
    for (bi, bank) in course.banks.iter().enumerate() {
        for (li, slide) in bank.slides.iter().enumerate() {
            if is_uid_duplicate(&mut seen, slide) {
                cx.with_field_index("banks", bi, |cx| {
                    cx.with_field_index("slides", li, |cx| {
                        cx.warn(format!("duplicate slide uid {:?}; saved learner progress cannot tell these slides apart", slide.uid));
                    });
                });
                if cx.should_stop() {
                    return;
                }
            }
        }
    }
}

/// True when `slide`'s stored uid was already used by a slide with a different
/// id. Two slides sharing an id are reported by the duplicate-id check instead.
fn is_uid_duplicate<'a>(seen: &mut BTreeMap<&'a str, &'a str>, slide: &'a Slide) -> bool {
    if slide.uid.is_empty() {
        return false;
    }
    match seen.insert(slide.uid.as_str(), slide.id.as_str()) {
        Some(first_id) => first_id != slide.id,
        None => false,
    }
}

/// A "Next unlocks when a variable is true" rule needs a true/false variable.
fn check_next_rule(course: &Course, cx: &mut Ctx<'_>, rule: &crate::NextRequirement) {
    let crate::NextRequirement::Variable { name } = rule else {
        return;
    };
    let kind = crate::builtin_variable_kind(name)
        .or_else(|| course.variable(name).map(|def| def.value.kind()));
    match kind {
        None => cx.err(format!("variable {name:?} does not exist")),
        Some(ValueKind::Bool) => {}
        Some(other) => cx.err(format!("variable {name:?} is {other:?}, not true/false")),
    }
}

/// Whether any enabled trigger on the slide, its layers, or its kept master
/// triggers can start `video_id`.
fn slide_has_play_media_trigger(course: &Course, slide: &Slide, video_id: &str) -> bool {
    slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .chain(course.kept_master_triggers(slide))
        .any(|t| {
            !t.disabled
                && matches!(
                    &t.action,
                    crate::Action::PlayMedia { object } | crate::Action::ToggleMedia { object }
                        if object == video_id
                )
        })
}

/// Whether any enabled trigger on the slide, its layers, or its kept master
/// triggers changes `video_id`'s state away from `"disabled"`.
fn slide_has_enable_trigger(course: &Course, slide: &Slide, video_id: &str) -> bool {
    slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .chain(course.kept_master_triggers(slide))
        .any(|t| {
            !t.disabled
                && matches!(
                    &t.action,
                    crate::Action::ChangeState { object, state }
                        if object == video_id && state != "disabled"
                )
        })
}

/// Whether any enabled trigger on the slide, its layers, or its kept master
/// triggers intercepts clicks on `video_id`.
fn slide_has_click_trigger(course: &Course, slide: &Slide, video_id: &str) -> bool {
    slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .chain(course.kept_master_triggers(slide))
        .any(|t| {
            !t.disabled && matches!(&t.when, crate::Event::Click { object } if object == video_id)
        })
}

/// Warnings for slides guarded by `NextRequirement::VideosWatched`.
fn check_slide_video_guard(course: &Course, cx: &mut Ctx<'_>, slide: &Slide) {
    let effective = course.player_for(slide);
    if effective.next_requires != crate::NextRequirement::VideosWatched {
        return;
    }
    let explicit_override = slide.player.as_ref().and_then(|p| p.next_requires.as_ref())
        == Some(&crate::NextRequirement::VideosWatched);

    let mut video_count = 0usize;
    let check_obj = |cx: &mut Ctx<'_>,
                     trigger_slide: &Slide,
                     obj: &crate::Object,
                     video_count: &mut usize| {
        let name = if obj.name.is_empty() {
            obj.id.as_str()
        } else {
            obj.name.as_str()
        };
        match &obj.kind {
            crate::ObjectKind::Web {
                source: crate::WebSource::Url { url },
                ..
            } if crate::video_host(url).is_some() => {
                cx.warn(format!(
                    "Object \u{201C}{name}\u{201D}: Web videos (YouTube or Vimeo) cannot be tracked by 'When videos are watched' and will not hold Next."
                ));
            }
            crate::ObjectKind::Video {
                autoplay,
                controls,
                new_window,
                ..
            } => {
                *video_count += 1;
                let starts_disabled = obj.start_state() == "disabled";
                if !obj.editor_hidden
                    && !autoplay
                    && !slide_has_play_media_trigger(course, trigger_slide, &obj.id)
                {
                    if starts_disabled && !slide_has_enable_trigger(course, trigger_slide, &obj.id)
                    {
                        cx.warn(format!(
                            "Video \u{201C}{name}\u{201D} starts disabled on this guarded slide and has no autoplay, Play Media trigger, or trigger that enables it."
                        ));
                    } else if !starts_disabled
                        && !new_window
                        && controls.is_none()
                        && slide_has_click_trigger(course, trigger_slide, &obj.id)
                    {
                        cx.warn(format!(
                            "Video \u{201C}{name}\u{201D} cannot be started on this guarded slide: it has no autoplay, no learner controls, and no Play Media trigger."
                        ));
                    }
                }
            }
            _ => {}
        }
    };

    for gv in course.guard_videos_for_slide(slide) {
        let trigger_slide = gv.trigger_owner;
        match gv.source {
            crate::GuardVideoSource::Slide => {
                cx.with_field_index("objects", gv.object_index, |cx| {
                    check_obj(cx, trigger_slide, gv.object, &mut video_count);
                });
            }
            crate::GuardVideoSource::Layer(li) => {
                cx.with_field_index("layers", li, |cx| {
                    cx.with_field_index("objects", gv.object_index, |cx| {
                        check_obj(cx, trigger_slide, gv.object, &mut video_count);
                    });
                });
            }
            crate::GuardVideoSource::Master | crate::GuardVideoSource::DrawnQuestion => {
                cx.with_field("player", |cx| {
                    cx.with_field("next_requires", |cx| {
                        check_obj(cx, trigger_slide, gv.object, &mut video_count);
                    });
                });
            }
        }
        if cx.should_stop() {
            return;
        }
    }

    if explicit_override && video_count == 0 {
        cx.warn_at(
            "player/next_requires",
            "This slide requires videos to be watched before Next, but has no video objects; Next will be unlocked immediately.",
        );
    }

    if effective.menu_available() && course.player.navigation == crate::NavMode::Free {
        cx.note_at(
            "player/next_requires",
            "Learners can still pick another slide in the menu. Set navigation to Restricted to prevent this.",
        );
    }
}

fn check_unknown_variable_refs(course: &Course, cx: &mut Ctx<'_>) {
    if cx.skip_warnings || cx.should_stop() {
        return;
    }
    if !course.scenes.is_empty() {
        cx.with_field("scenes", |cx| {
            for (si, scene) in course.scenes.iter().enumerate() {
                cx.with_index(si, |cx| {
                    cx.with_field("slides", |cx| {
                        for (li, slide) in scene.slides.iter().enumerate() {
                            cx.set_phase(Phase::UnknownVarSceneSlide(si, li));
                            cx.with_index(li, |cx| {
                                check_slide_unknown_variable_refs(course, cx, slide);
                            });
                        }
                    });
                });
            }
        });
    }
    if !course.banks.is_empty() {
        cx.with_field("banks", |cx| {
            for (bi, bank) in course.banks.iter().enumerate() {
                cx.with_index(bi, |cx| {
                    cx.with_field("slides", |cx| {
                        for (si, slide) in bank.slides.iter().enumerate() {
                            cx.set_phase(Phase::UnknownVarBankSlide(bi, si));
                            cx.with_index(si, |cx| {
                                check_slide_unknown_variable_refs(course, cx, slide);
                            });
                        }
                    });
                });
            }
        });
    }
    cx.set_phase(Phase::UnknownVarOther);
    if !course.masters.is_empty() {
        cx.with_field("masters", |cx| {
            for (mi, master) in course.masters.iter().enumerate() {
                cx.with_index(mi, |cx| {
                    check_slide_unknown_variable_refs(course, cx, master);
                });
            }
        });
    }
    if let Some(layouts) = &course.feedback_layouts {
        cx.with_field("feedback_layouts", |cx| {
            check_slide_unknown_variable_refs(course, cx, layouts);
        });
    }
    if !course.components.is_empty() {
        cx.with_field("components", |cx| {
            for (ci, component) in course.components.iter().enumerate() {
                cx.with_index(ci, |cx| {
                    check_slide_unknown_variable_refs(course, cx, component);
                });
            }
        });
    }
    if !course.templates.is_empty() {
        cx.with_field("templates", |cx| {
            for (ti, template) in course.templates.iter().enumerate() {
                cx.with_index(ti, |cx| {
                    check_slide_unknown_variable_refs(course, cx, template);
                });
            }
        });
    }
}

fn check_slide_unknown_variable_refs(course: &Course, cx: &mut Ctx<'_>, slide: &Slide) {
    if !slide.objects.is_empty() {
        cx.with_field("objects", |cx| {
            for (oi, obj) in slide.objects.iter().enumerate() {
                cx.with_index(oi, |cx| {
                    check_object_unknown_variable_refs(course, cx, slide, obj);
                });
            }
        });
    }
    if !slide.layers.is_empty() {
        cx.with_field("layers", |cx| {
            for (ki, layer) in slide.layers.iter().enumerate() {
                if !layer.objects.is_empty() {
                    cx.with_index(ki, |cx| {
                        cx.with_field("objects", |cx| {
                            for (oi, obj) in layer.objects.iter().enumerate() {
                                cx.with_index(oi, |cx| {
                                    check_object_unknown_variable_refs(course, cx, slide, obj);
                                });
                            }
                        });
                    });
                }
            }
        });
    }
    if let Some(q) = &slide.question {
        cx.with_field("question", |cx| {
            check_text_unknown_variable_refs(course, cx, slide, &q.prompt, Some("prompt"));
            if !q.choices.is_empty() {
                cx.with_field("choices", |cx| {
                    for (ci, choice) in q.choices.iter().enumerate() {
                        cx.with_index(ci, |cx| {
                            check_text_unknown_variable_refs(course, cx, slide, &choice.text, None);
                        });
                    }
                });
            }
            if !q.pairs.is_empty() {
                cx.with_field("pairs", |cx| {
                    for (pi, pair) in q.pairs.iter().enumerate() {
                        cx.with_index(pi, |cx| {
                            check_text_unknown_variable_refs(course, cx, slide, &pair.left, None);
                            check_text_unknown_variable_refs(course, cx, slide, &pair.right, None);
                        });
                    }
                });
            }
        });
    }
}

fn check_object_unknown_variable_refs(
    course: &Course,
    cx: &mut Ctx<'_>,
    slide: &Slide,
    obj: &Object,
) {
    match &obj.kind {
        ObjectKind::Text { text, runs, .. } => {
            check_rich_text_unknown_variable_refs(course, cx, slide, text, runs);
        }
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => {
            check_rich_text_unknown_variable_refs(
                course,
                cx,
                slide,
                &shape_text.text,
                &shape_text.runs,
            );
        }
        ObjectKind::Button { label, .. } => {
            check_text_unknown_variable_refs(course, cx, slide, label, None);
        }
        ObjectKind::Marker {
            title, body, runs, ..
        } => {
            check_text_unknown_variable_refs(course, cx, slide, title, None);
            check_rich_text_unknown_variable_refs(course, cx, slide, body, runs);
        }
        ObjectKind::Table { rows, .. } => {
            for row in rows {
                for cell in &row.cells {
                    check_rich_text_unknown_variable_refs(
                        course, cx, slide, &cell.text, &cell.runs,
                    );
                }
            }
        }
        ObjectKind::Chart {
            title,
            category_axis_title,
            value_axis_title,
            categories,
            series,
            ..
        } => {
            for opt_text in [title, category_axis_title, value_axis_title]
                .into_iter()
                .flatten()
            {
                check_text_unknown_variable_refs(course, cx, slide, opt_text, None);
            }
            for label in categories {
                check_text_unknown_variable_refs(course, cx, slide, label, None);
            }
            for item in series {
                check_text_unknown_variable_refs(course, cx, slide, &item.name, None);
            }
        }
        ObjectKind::Path { path } => {
            if let Some(shape_text) = &path.text {
                check_rich_text_unknown_variable_refs(
                    course,
                    cx,
                    slide,
                    &shape_text.text,
                    &shape_text.runs,
                );
            }
        }
        _ => {}
    }

    for state in &obj.states {
        if let Some(runs) = &state.runs
            && !runs.is_empty()
        {
            for run in runs {
                check_text_unknown_variable_refs(course, cx, slide, &run.text, None);
            }
        } else if let Some(text) = &state.text {
            check_text_unknown_variable_refs(course, cx, slide, text, None);
        }
        for extra in &state.extras {
            match &extra.kind {
                StateExtraKind::Text { text, runs, .. } => {
                    check_rich_text_unknown_variable_refs(course, cx, slide, text, runs);
                }
                StateExtraKind::Shape {
                    text: Some(shape_text),
                    ..
                } => {
                    check_rich_text_unknown_variable_refs(
                        course,
                        cx,
                        slide,
                        &shape_text.text,
                        &shape_text.runs,
                    );
                }
                StateExtraKind::Path { path } => {
                    if let Some(shape_text) = &path.text {
                        check_rich_text_unknown_variable_refs(
                            course,
                            cx,
                            slide,
                            &shape_text.text,
                            &shape_text.runs,
                        );
                    }
                }
                _ => {}
            }
        }
    }
}

fn check_rich_text_unknown_variable_refs(
    course: &Course,
    cx: &mut Ctx<'_>,
    slide: &Slide,
    text: &str,
    runs: &[crate::TextRun],
) {
    if !runs.is_empty() {
        for run in runs {
            check_text_unknown_variable_refs(course, cx, slide, &run.text, None);
        }
    } else {
        check_text_unknown_variable_refs(course, cx, slide, text, None);
    }
}

fn check_text_unknown_variable_refs(
    course: &Course,
    cx: &mut Ctx<'_>,
    slide: &Slide,
    text: &str,
    suffix: Option<&str>,
) {
    for span in crate::variable_reference_spans(text) {
        let Some(name) = text.get(span).map(crate::variable_reference_name) else {
            continue;
        };
        let known = course.variable(name).is_some()
            || crate::builtin_variable_kind(name).is_some()
            || crate::is_timer_remaining_variable_on(slide, name);
        if !known {
            let message =
                format!("Text uses %{name}%, but the course has no variable called {name}.");
            if let Some(s) = suffix {
                cx.warn_at(s, message);
            } else {
                cx.warn(message);
            }
        }
    }
}

/// Warn about master-to-master links that are not a valid slide layout (one level: the parent
/// must be a top-level master), and about object or group ids a layout shares with its
/// parent. Files that load keep loading: resolution ignores a bad link.
fn check_layout_links(course: &Course, cx: &mut Ctx<'_>) {
    cx.with_field("masters", |cx| {
        for (mi, master) in course.masters.iter().enumerate() {
            let Some(parent_id) = master.master.as_deref() else {
                continue;
            };
            cx.with_index(mi, |cx| {
                let problem = if parent_id == master.id {
                    Some("names itself as its master".to_owned())
                } else {
                    match course.master(parent_id) {
                        None => Some(format!("names master {parent_id:?}, which does not exist")),
                        Some(parent) if parent.master.is_some() => Some(format!(
                            "names master {parent_id:?}, which is itself a layout or part of a chain; a layout's parent must be a top-level master"
                        )),
                        Some(_) => None,
                    }
                };
                if let Some(problem) = problem {
                    cx.warn_at(
                        "master",
                        format!(
                            "master {:?} {problem}; it draws and plays as a plain master, without a parent",
                            master.id
                        ),
                    );
                    return;
                }
                let Some(parent) = course.layout_parent(master) else {
                    return;
                };
                let parent_ids: BTreeSet<&str> = parent
                    .objects
                    .iter()
                    .filter(|o| !o.is_placeholder())
                    .map(|o| o.id.as_str())
                    .chain(parent.groups.iter().map(|g| g.id.as_str()))
                    .collect();
                if let Some(id) = master
                    .objects
                    .iter()
                    .filter(|o| !o.is_placeholder())
                    .map(|o| o.id.as_str())
                    .chain(master.groups.iter().map(|g| g.id.as_str()))
                    .find(|id| parent_ids.contains(id))
                {
                    cx.warn(format!(
                        "layout {:?} and its parent master {:?} both have an object or group {id:?}; give them different ids so animations and clicks do not mix them up",
                        master.id, parent.id
                    ));
                }
            });
        }
    });
}

#[derive(Clone, Copy)]
enum SceneOrBankLoc {
    Scene { si: usize, li: usize },
    Bank { bi: usize, li: usize },
}

fn find_scene_or_bank_slide(course: &Course, slide_id: &str) -> Option<SceneOrBankLoc> {
    for (si, scene) in course.scenes.iter().enumerate() {
        if let Some(li) = scene.slides.iter().position(|s| s.id == slide_id) {
            return Some(SceneOrBankLoc::Scene { si, li });
        }
    }
    for (bi, bank) in course.banks.iter().enumerate() {
        if let Some(li) = bank.slides.iter().position(|s| s.id == slide_id) {
            return Some(SceneOrBankLoc::Bank { bi, li });
        }
    }
    None
}

fn run_logic_guard_tagged(course: &Course, cx: &mut Ctx<'_>) {
    if !cx.track_tags {
        cx.issues
            .extend(crate::logic_guard::check_logic_guard(course));
        return;
    }
    let mut buf = Vec::new();
    cx.set_phase(Phase::LogicGuardUnreachable);
    crate::logic_guard::check_unreachable_slides(course, &mut buf);
    cx.extend_issues(std::mem::take(&mut buf));

    cx.set_phase(Phase::LogicGuardUnchangedVars);
    crate::logic_guard::check_unchanged_variables(course, &mut buf);
    cx.extend_issues(std::mem::take(&mut buf));

    let total_play = course.slides().count();
    let mut play_index = 0usize;
    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            cx.set_phase(Phase::LogicGuardSceneSlide(si, li));
            let prefix = format!("/scenes/{si}/slides/{li}");
            crate::logic_guard::check_slide_logic(
                slide,
                &prefix,
                Some((play_index, total_play)),
                &mut buf,
            );
            cx.extend_issues(std::mem::take(&mut buf));
            play_index = play_index.saturating_add(1);
        }
    }
    for (bi, bank) in course.banks.iter().enumerate() {
        for (li, slide) in bank.slides.iter().enumerate() {
            cx.set_phase(Phase::LogicGuardBankSlide(bi, li));
            let prefix = format!("/banks/{bi}/slides/{li}");
            crate::logic_guard::check_slide_logic(slide, &prefix, None, &mut buf);
            cx.extend_issues(std::mem::take(&mut buf));
        }
    }
}

fn phase_is_affected(phase: Phase, loc: SceneOrBankLoc) -> bool {
    if matches!(
        phase,
        Phase::DrawBankTotals
            | Phase::Tracking
            | Phase::CourseResults
            | Phase::LogicGuardUnreachable
            | Phase::LogicGuardUnchangedVars
    ) {
        return true;
    }
    match loc {
        SceneOrBankLoc::Scene { si, li } => matches!(
            phase,
            Phase::NextRulesSceneSlide(s, l)
                | Phase::BarOffDeadEnd(s, l)
                | Phase::Scene(s, ContainerPhase::Slide(l))
                | Phase::DrawSceneSlide(s, l)
                | Phase::MasterMediaCueSceneSlide(s, l)
                | Phase::MissingMasterSceneSlide(s, l)
                | Phase::UnknownVarSceneSlide(s, l)
                | Phase::LogicGuardSceneSlide(s, l)
                if s == si && l == li
        ),
        SceneOrBankLoc::Bank { bi, li } => matches!(
            phase,
            Phase::NextRulesBankSlide(b, l)
                | Phase::Bank(b, ContainerPhase::Slide(l))
                | Phase::MasterMediaCueBankSlide(b, l)
                | Phase::MissingMasterBankSlide(b, l)
                | Phase::UnknownVarBankSlide(b, l)
                | Phase::LogicGuardBankSlide(b, l)
                if b == bi && l == li
        ),
    }
}

fn retain_unaffected_issues(cache: &mut ValidationCache, loc: SceneOrBankLoc) {
    let mut write = 0usize;
    for read in 0..cache.issues.len() {
        let Some(&tag) = cache.tags.get(read) else {
            break;
        };
        if !phase_is_affected(tag.0, loc) {
            if write != read {
                cache.issues.swap(write, read);
                cache.tags.swap(write, read);
            }
            write += 1;
        }
    }
    cache.issues.truncate(write);
    cache.tags.truncate(write);
}

fn check_single_slide_master_cues(course: &Course, cx: &mut Ctx<'_>, slide: &Slide) {
    if course.masters.is_empty() {
        return;
    }
    for master in course.slide_masters(slide) {
        let moving = master.master_playing_objects();
        for o in master
            .objects
            .iter()
            .filter(|o| moving.contains(o.id.as_str()))
        {
            let crate::ObjectKind::Video { cues, .. } = &o.kind else {
                continue;
            };
            if let Some((cue, clip_ms)) = cues.iter().find_map(|c| {
                master_cue_past_timeline(o, c, slide.duration_ms).map(|clip_ms| (c, clip_ms))
            }) {
                cx.err_at(
                    "master",
                    master_cue_message(o, &master.id, cue, clip_ms, slide.duration_ms, &slide.id),
                );
            }
        }
    }
}

fn collect_scene_slide_issues(course: &Course, cx: &mut Ctx<'_>, si: usize, li: usize) {
    let Some(scene) = course.scenes.get(si) else {
        return;
    };
    let Some(slide) = scene.slides.get(li) else {
        return;
    };

    let has_override = slide
        .player
        .as_ref()
        .and_then(|overrides| overrides.next_requires.as_ref());
    let checks_video =
        course.player_for(slide).next_requires == crate::NextRequirement::VideosWatched;
    if has_override.is_some() || checks_video {
        cx.set_phase(Phase::NextRulesSceneSlide(si, li));
        cx.with_field_index("scenes", si, |cx| {
            cx.with_field_index("slides", li, |cx| {
                if let Some(rule) = has_override {
                    cx.with_field("player", |cx| {
                        cx.with_field("next_requires", |cx| check_next_rule(course, cx, rule));
                    });
                }
                if checks_video && !cx.should_stop() {
                    check_slide_video_guard(course, cx, slide);
                }
            });
        });
    }

    let total_slides: usize = course.scenes.iter().map(|s| s.slides.len()).sum();
    let seen_before: usize = course.scenes.iter().take(si).map(|s| s.slides.len()).sum();
    let seen = seen_before.saturating_add(li).saturating_add(1);
    if seen != total_slides {
        warn_dead_end(course, cx, slide, si, li);
    }

    cx.set_phase(Phase::Scene(si, ContainerPhase::Slide(li)));
    cx.with_field_index("scenes", si, |cx| {
        cx.with_field_index("slides", li, |cx| {
            if !valid_name(&slide.id) {
                cx.err(format!(
                    "slide id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                    slide.id
                ));
            }
            let dup = course
                .scenes
                .iter()
                .take(si)
                .flat_map(|s| s.slides.iter())
                .chain(scene.slides.iter().take(li))
                .any(|prev| prev.id == slide.id);
            if dup {
                cx.err(format!("duplicate slide id {:?}", slide.id));
            }
            check_slide(course, cx, slide);
        });
    });

    if let Some(draw) = &slide.draw {
        cx.set_phase(Phase::DrawSceneSlide(si, li));
        cx.with_field_index("scenes", si, |cx| {
            cx.with_field_index("slides", li, |cx| {
                cx.with_field("draw", |cx| check_single_draw(course, cx, slide, draw));
            });
        });
    }

    collect_draw_totals_only(course, cx);

    cx.set_phase(Phase::MasterMediaCueSceneSlide(si, li));
    cx.with_field_index("scenes", si, |cx| {
        cx.with_field_index("slides", li, |cx| {
            check_single_slide_master_cues(course, cx, slide);
        });
    });

    if let Some(ref master) = slide.master
        && course.master(master).is_none()
    {
        cx.set_phase(Phase::MissingMasterSceneSlide(si, li));
        cx.with_field_index("scenes", si, |cx| {
            cx.with_field_index("slides", li, |cx| {
                cx.warn_at(
                    "master",
                    format!(
                        "slide {:?} names master {master:?}, which does not exist; it draws with no master",
                        slide.id
                    ),
                );
            });
        });
    }

    cx.set_phase(Phase::Tracking);
    check_tracking(course, cx);
    cx.set_phase(Phase::CourseResults);
    check_course_results(course, cx);

    cx.set_phase(Phase::UnknownVarSceneSlide(si, li));
    cx.with_field_index("scenes", si, |cx| {
        cx.with_field_index("slides", li, |cx| {
            check_slide_unknown_variable_refs(course, cx, slide);
        });
    });

    collect_global_logic_guard(course, cx);

    cx.set_phase(Phase::LogicGuardSceneSlide(si, li));
    let prefix = format!("/scenes/{si}/slides/{li}");
    let mut buf = Vec::new();
    crate::logic_guard::check_slide_logic(
        slide,
        &prefix,
        Some((seen_before.saturating_add(li), total_slides)),
        &mut buf,
    );
    cx.extend_issues(buf);
}

fn collect_bank_slide_issues(course: &Course, cx: &mut Ctx<'_>, bi: usize, li: usize) {
    let Some(bank) = course.banks.get(bi) else {
        return;
    };
    let Some(slide) = bank.slides.get(li) else {
        return;
    };

    let has_override = slide
        .player
        .as_ref()
        .and_then(|overrides| overrides.next_requires.as_ref());
    let checks_video =
        course.player_for(slide).next_requires == crate::NextRequirement::VideosWatched;
    if has_override.is_some() || checks_video {
        cx.set_phase(Phase::NextRulesBankSlide(bi, li));
        cx.with_field_index("banks", bi, |cx| {
            cx.with_field_index("slides", li, |cx| {
                if let Some(rule) = has_override {
                    cx.with_field("player", |cx| {
                        cx.with_field("next_requires", |cx| check_next_rule(course, cx, rule));
                    });
                }
                if checks_video && !cx.should_stop() {
                    check_slide_video_guard(course, cx, slide);
                }
            });
        });
    }

    cx.set_phase(Phase::Bank(bi, ContainerPhase::Slide(li)));
    cx.with_field_index("banks", bi, |cx| {
        cx.with_field_index("slides", li, |cx| {
            if !valid_name(&slide.id) {
                cx.err(format!(
                    "slide id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                    slide.id
                ));
            }
            let dup = course
                .scenes
                .iter()
                .flat_map(|s| s.slides.iter())
                .chain(course.banks.iter().take(bi).flat_map(|b| b.slides.iter()))
                .chain(bank.slides.iter().take(li))
                .any(|prev| prev.id == slide.id);
            if dup {
                cx.err(format!("duplicate slide id {:?}", slide.id));
            }
            check_slide(course, cx, slide);
            check_bank_slide(cx, slide);
        });
    });

    collect_draw_totals_only(course, cx);

    cx.set_phase(Phase::MasterMediaCueBankSlide(bi, li));
    cx.with_field_index("banks", bi, |cx| {
        cx.with_field_index("slides", li, |cx| {
            check_single_slide_master_cues(course, cx, slide);
        });
    });

    if let Some(ref master) = slide.master
        && course.master(master).is_none()
    {
        cx.set_phase(Phase::MissingMasterBankSlide(bi, li));
        cx.with_field_index("banks", bi, |cx| {
            cx.with_field_index("slides", li, |cx| {
                cx.warn_at(
                    "master",
                    format!(
                        "question-bank slide {:?} names master {master:?}, which does not exist; it draws with no master",
                        slide.id
                    ),
                );
            });
        });
    }

    cx.set_phase(Phase::Tracking);
    check_tracking(course, cx);
    cx.set_phase(Phase::CourseResults);
    check_course_results(course, cx);

    cx.set_phase(Phase::UnknownVarBankSlide(bi, li));
    cx.with_field_index("banks", bi, |cx| {
        cx.with_field_index("slides", li, |cx| {
            check_slide_unknown_variable_refs(course, cx, slide);
        });
    });

    collect_global_logic_guard(course, cx);

    cx.set_phase(Phase::LogicGuardBankSlide(bi, li));
    let prefix = format!("/banks/{bi}/slides/{li}");
    let mut buf = Vec::new();
    crate::logic_guard::check_slide_logic(slide, &prefix, None, &mut buf);
    cx.extend_issues(buf);
}

fn collect_draw_totals_only(course: &Course, cx: &mut Ctx<'_>) {
    let mut totals: BTreeMap<&str, u64> = BTreeMap::new();
    for scene in &course.scenes {
        for slide in &scene.slides {
            if let Some(draw) = &slide.draw
                && draw.count != 0
                && course.bank(&draw.bank).is_some()
            {
                let total = totals.entry(draw.bank.as_str()).or_insert(0);
                *total = total.saturating_add(u64::from(draw.count));
            }
        }
    }
    if !totals.is_empty() {
        cx.set_phase(Phase::DrawBankTotals);
        check_draw_totals(course, cx, &totals);
    }
}

fn collect_global_logic_guard(course: &Course, cx: &mut Ctx<'_>) {
    let mut buf = Vec::new();
    cx.set_phase(Phase::LogicGuardUnreachable);
    crate::logic_guard::check_unreachable_slides(course, &mut buf);
    cx.extend_issues(std::mem::take(&mut buf));

    cx.set_phase(Phase::LogicGuardUnchangedVars);
    crate::logic_guard::check_unchanged_variables(course, &mut buf);
    cx.extend_issues(buf);
}

fn merge_into_cache(
    cache: &mut ValidationCache,
    new_issues: Vec<Issue>,
    new_tags: Vec<(Phase, u32)>,
) {
    if new_issues.is_empty() {
        return;
    }
    let old_issues = std::mem::take(&mut cache.issues);
    let old_tags = std::mem::take(&mut cache.tags);
    let total = old_issues.len().saturating_add(new_issues.len());
    let mut merged_issues = Vec::with_capacity(total);
    let mut merged_tags = Vec::with_capacity(total);

    let mut old_iter = old_tags.into_iter().zip(old_issues).peekable();
    let mut new_iter = new_tags.into_iter().zip(new_issues).peekable();

    loop {
        match (old_iter.peek(), new_iter.peek()) {
            (Some((ot, _)), Some((nt, _))) => {
                if *ot <= *nt {
                    if let Some((t, i)) = old_iter.next() {
                        merged_tags.push(t);
                        merged_issues.push(i);
                    }
                } else if let Some((t, i)) = new_iter.next() {
                    merged_tags.push(t);
                    merged_issues.push(i);
                }
            }
            (Some(_), None) => {
                for (t, i) in old_iter {
                    merged_tags.push(t);
                    merged_issues.push(i);
                }
                break;
            }
            (None, Some(_)) => {
                for (t, i) in new_iter {
                    merged_tags.push(t);
                    merged_issues.push(i);
                }
                break;
            }
            (None, None) => break,
        }
    }
    cache.issues = merged_issues;
    cache.tags = merged_tags;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_tags_monotonic(cache: &ValidationCache) {
        assert_eq!(cache.issues.len(), cache.tags.len());
        for pair in cache.tags.windows(2) {
            assert!(
                pair[0] <= pair[1],
                "validation cache tags out of order: {:?} > {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn m90_t3_revalidate_slide_preserves_order_with_master_issues() {
        let mut course = Course::from_json(
            r#"{
              "schema_version": 1,
              "id": "master-order",
              "title": "Master Order",
              "masters": [
                {
                  "id": "m1",
                  "title": "Master 1",
                  "objects": [
                    {
                      "id": "m-txt",
                      "kind": { "type": "text", "text": "Header", "style": { "font": "UnknownMasterFont" } },
                      "frame": { "x": 20, "y": 20, "w": 300, "h": 40 }
                    }
                  ]
                },
                {
                  "id": "m-broken-layout",
                  "title": "Broken Layout",
                  "master": "missing-parent"
                }
              ],
              "scenes": [
                {
                  "id": "sc1",
                  "title": "Scene 1",
                  "slides": [
                    {
                      "id": "s1",
                      "title": "Slide 1",
                      "objects": [
                        {
                          "id": "txt1",
                          "kind": { "type": "text", "text": "Hello" },
                          "frame": { "x": 40, "y": 40, "w": 300, "h": 60 }
                        }
                      ]
                    }
                  ]
                }
              ]
            }"#,
        )
        .expect("valid course json");

        let mut cache = course.validate_cached();
        assert_tags_monotonic(&cache);
        assert_eq!(cache.issues(), course.validate().as_slice());

        // Mutate the scene slide to introduce an UnknownVarSceneSlide warning
        // (and CourseResults is already present) — both sort after MastersAndTemplates.
        if let ObjectKind::Text { text, .. } = &mut course.scenes[0].slides[0].objects[0].kind {
            *text = "Hello %missing_var%".to_owned();
        }
        assert!(course.revalidate_slide("s1", &mut cache));
        assert_tags_monotonic(&cache);
        assert_eq!(cache.issues(), course.validate().as_slice());
        assert!(
            cache
                .issues()
                .iter()
                .any(|i| i.path.starts_with("/masters/")),
            "expected master issues to be present"
        );
        assert!(
            cache
                .issues()
                .iter()
                .any(|i| i.message.contains("%missing_var%")),
            "expected unknown-var warning to be present"
        );
    }

    #[test]
    fn m90_t3_revalidate_slide_preserves_order_across_multiple_scenes_and_banks() {
        let mut course = Course::from_json(
            r#"{
              "schema_version": 1,
              "id": "multi-container",
              "title": "Multi Container",
              "scenes": [
                {
                  "id": "sc1",
                  "title": "Scene 1",
                  "slides": [
                    {
                      "id": "s1",
                      "title": "Slide 1",
                      "objects": [
                        {
                          "id": "txt1",
                          "kind": { "type": "text", "text": "Hi", "style": { "font": "MissingSceneFont" } },
                          "frame": { "x": 20, "y": 20, "w": 200, "h": 40 }
                        }
                      ]
                    }
                  ]
                },
                {
                  "id": "sc2",
                  "title": "",
                  "slides": [
                    { "id": "s2", "title": "Slide 2" }
                  ]
                }
              ],
              "banks": [
                {
                  "id": "b1",
                  "title": "Bank 1",
                  "slides": [
                    {
                      "id": "bs1",
                      "title": "Bank Slide 1",
                      "objects": [
                        {
                          "id": "btxt1",
                          "kind": { "type": "text", "text": "Q1", "style": { "font": "MissingBankFont" } },
                          "frame": { "x": 20, "y": 20, "w": 200, "h": 40 }
                        }
                      ],
                      "question": {
                        "kind": "multiple_choice",
                        "prompt": "Pick one",
                        "points": 10,
                        "choices": [
                          { "id": "a", "text": "A", "correct": true },
                          { "id": "b", "text": "B", "correct": false }
                        ]
                      }
                    }
                  ]
                },
                {
                  "id": "b2",
                  "title": "",
                  "slides": [
                    {
                      "id": "bs2",
                      "title": "Bank Slide 2",
                      "question": {
                        "kind": "multiple_choice",
                        "prompt": "Pick two",
                        "points": 10,
                        "choices": [
                          { "id": "a", "text": "A", "correct": true },
                          { "id": "b", "text": "B", "correct": false }
                        ]
                      }
                    }
                  ]
                }
              ]
            }"#,
        )
        .expect("valid course json");

        let mut cache = course.validate_cached();
        assert_tags_monotonic(&cache);
        assert_eq!(cache.issues(), course.validate().as_slice());

        // Mutate scene 0 slide 0 and revalidate incrementally.
        if let ObjectKind::Text { text, .. } = &mut course.scenes[0].slides[0].objects[0].kind {
            *text = "Updated %missing_scene_var%".to_owned();
        }
        assert!(course.revalidate_slide("s1", &mut cache));
        assert_tags_monotonic(&cache);
        assert_eq!(cache.issues(), course.validate().as_slice());

        // Mutate bank 0 slide 0 and revalidate incrementally.
        if let ObjectKind::Text { text, .. } = &mut course.banks[0].slides[0].objects[0].kind {
            *text = "Updated %missing_bank_var%".to_owned();
        }
        assert!(course.revalidate_slide("bs1", &mut cache));
        assert_tags_monotonic(&cache);
        assert_eq!(cache.issues(), course.validate().as_slice());
    }
}
