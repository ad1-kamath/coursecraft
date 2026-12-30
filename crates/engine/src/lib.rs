//! CourseCraft engine (L5): an editing [`Session`] plus the command registry.
//!
//! Rule: every user-visible editing action is a [`Command`] with a stable id.
//! The egui shell, the CLI, the control channel and the MCP server all call
//! [`Session::execute`]; none of them edit the course directly. Commands are
//! atomic: if one fails, the course is restored exactly as it was.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

pub mod autopilot;
mod commands;
mod connectors;
pub mod course_report;
mod delta;
pub mod media_edit;
pub mod pretend_lms;
pub mod slide_size;
#[cfg(debug_assertions)]
pub mod test_counts;
pub mod timing;

pub use connectors::reroute_connectors;
#[cfg(not(target_arch = "wasm32"))]
pub use media_edit::render_video_edits;
pub use media_edit::{edited_asset_name, render_audio_edits};

use std::collections::VecDeque;

use coursecraft_course::{CopyMarks, Course, PlayerSettings, Scene, Size, Slide, Theme};
use serde_json::Value as Json;

use crate::delta::{
    CourseDelta, CourseHeaderPatch, CourseHeaderSnapshot, SlideDelta, SlideLoc, UndoScope,
    slide_at, slide_at_mut,
};
mod pack_build;
pub use commands::{
    BuiltinDesignInfo, BuiltinPackInfo, apply_count as feedback_apply_count, apply_theme,
    builtin_design_list, builtin_design_probe, builtin_theme_pack, builtin_theme_pack_list,
    fresh_resource_id, prepare_pack_media, registry,
};
pub(crate) use commands::{pack_masters, restamp_clean};
pub use pack_build::{BuiltPack, LeftOut, PackChoice, build_theme_pack, pack_colors};

/// Undo steps kept per session.
pub const MAX_HISTORY: usize = 200;

fn clone_course_counted(course: &Course) -> Course {
    #[cfg(debug_assertions)]
    test_counts::note_full_course_clone();
    course.clone()
}

#[cfg(test)]
thread_local! {
    static VERIFY_SCOPE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static FORCE_FULL_VALIDATION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(crate) fn with_full_validation_forced<T>(f: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            FORCE_FULL_VALIDATION.set(self.0);
        }
    }
    let prev = FORCE_FULL_VALIDATION.replace(true);
    let _guard = Reset(prev);
    f()
}

#[cfg(test)]
pub(crate) fn with_scope_verifier_disabled<T>(f: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            VERIFY_SCOPE.set(self.0);
        }
    }
    let prev = VERIFY_SCOPE.replace(false);
    let _guard = Reset(prev);
    f()
}

#[cfg(test)]
fn verify_single_slide_isolation(before: &Course, after: &Course, loc: SlideLoc, label: &str) {
    if !VERIFY_SCOPE.get() {
        return;
    }
    let after_slide = slide_at(after, loc);
    assert!(
        after_slide.is_some(),
        "scope isolation violation ({label}): slide at {loc:?} disappeared"
    );
    let mut expected = before.clone();
    let slot = slide_at_mut(&mut expected, loc);
    assert!(
        slot.is_some(),
        "scope isolation violation ({label}): slide at {loc:?} missing in before snapshot"
    );
    if let (Some(slot), Some(after_slide)) = (slot, after_slide) {
        *slot = after_slide.clone();
    }
    assert_eq!(
        *after, expected,
        "scope isolation violation ({label}): SingleSlide command mutated state outside {loc:?}"
    );
}

#[cfg(test)]
fn verify_course_header_isolation(before: &Course, after: &Course, label: &str) {
    if !VERIFY_SCOPE.get() {
        return;
    }
    assert_eq!(
        after.scenes, before.scenes,
        "scope isolation violation ({label}): CourseHeader command mutated scenes"
    );
    assert_eq!(
        after.masters, before.masters,
        "scope isolation violation ({label}): CourseHeader command mutated masters"
    );
    assert_eq!(
        after.templates, before.templates,
        "scope isolation violation ({label}): CourseHeader command mutated templates"
    );
    assert_eq!(
        after.banks, before.banks,
        "scope isolation violation ({label}): CourseHeader command mutated banks"
    );
    assert_eq!(
        after.feedback_layouts, before.feedback_layouts,
        "scope isolation violation ({label}): CourseHeader command mutated feedback layouts"
    );
    assert_eq!(
        after.components, before.components,
        "scope isolation violation ({label}): CourseHeader command mutated components"
    );
}

fn same_slide_batch_loc(course: &Course, steps: &[(String, Json)]) -> Option<SlideLoc> {
    let mut target_slide: Option<&str> = None;
    for (id, params) in steps {
        let cmd = registry().iter().find(|c| c.id == id.as_str())?;
        if !cmd.mutates {
            continue;
        }
        if cmd.scope() != UndoScope::SingleSlide
            || commands::moves_translations(course, cmd.id, params)
        {
            return None;
        }
        let sid = params.get("slide").and_then(Json::as_str)?;
        match target_slide {
            None => target_slide = Some(sid),
            Some(prev) if prev == sid => {}
            Some(_) => return None,
        }
    }
    let sid = target_slide?;
    SlideLoc::find_editable(course, sid).filter(|loc| !edits_other_slides(*loc))
}

/// Whether an edit of the slide at `loc` reaches slides that follow it: the slides of a
/// master, or the copies of a component.
fn edits_other_slides(loc: SlideLoc) -> bool {
    matches!(loc, SlideLoc::Master(_) | SlideLoc::Component(_))
}

/// See [`Session::components_before`].
struct ComponentsBefore {
    valid: bool,
    components: Vec<Slide>,
    marks: std::collections::BTreeMap<String, CopyMarks>,
}

/// Forget the component copies an edit deleted or ungrouped.
fn prune_component_copies(course: &mut Course) {
    for slide in course.slides_with_copies_mut() {
        slide.prune_component_copies();
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum EngineError {
    #[error("unknown command {0:?}")]
    UnknownCommand(String),
    #[error("bad params for {command}: {message}")]
    BadParams { command: String, message: String },
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    #[error("nothing to {0}")]
    NothingTo(&'static str),
    #[error("step {step} ({command}): {error}")]
    BatchFailed {
        step: usize,
        command: String,
        error: Box<EngineError>,
    },
}

pub type Result<T> = std::result::Result<T, EngineError>;

/// A registered command.
pub struct Command {
    /// Stable id, e.g. `slide.add`. Never rename a shipped id.
    pub id: &'static str,
    pub label: &'static str,
    /// Menu path in the editor, e.g. `Insert/New Slide`. Empty = not in a menu.
    pub menu: &'static str,
    pub shortcut: Option<&'static str>,
    /// Human/agent-readable params description.
    pub params: &'static str,
    /// Mutating commands snapshot the course for undo and roll back on error.
    pub mutates: bool,
    pub(crate) scope: UndoScope,
    pub(crate) slide_validation: bool,
    pub run: fn(&mut Session, &Json) -> Result<Json>,
}

impl Command {
    #[must_use]
    pub(crate) fn scope(&self) -> UndoScope {
        self.scope
    }

    #[must_use]
    pub(crate) fn can_use_slide_validation(&self) -> bool {
        self.slide_validation
    }
}

/// An open course being edited.
pub struct Session {
    pub course: Course,
    undo: VecDeque<(CourseDelta, String)>,
    redo: VecDeque<(CourseDelta, String)>,
    /// Bumped on every successful mutating command (UI caches key off this).
    pub revision: u64,
    /// Changes when an edit or history operation invalidates editor timeline playback.
    pub playback_revision: u64,
    /// Set by a mutating command that changed nothing (for example a replace
    /// with no matches). The next commit then makes no undo step and no
    /// revision bump. Taken by [`Session::execute`] and
    /// [`Session::execute_batch`] after every command, so it never leaks.
    skip_undo: bool,
    /// Set once older undo steps are dropped to stay within [`MAX_HISTORY`].
    history_truncated: bool,
    evicted_steps: usize,
    /// Last known `course.is_playable()` result for a given `revision`.
    valid_at_revision: Option<(u64, bool)>,
    /// Set by `keep_valid` when the mutated course passed validation.
    validated_in_cmd: bool,
    /// Active single-slide target while running a command eligible for scoped
    /// slide validation; always cleared immediately after `cmd.run`.
    active_single_slide: Option<SlideLoc>,
    /// Cached full `course.validate()` output keyed by [`Session::revision`].
    last_validation: Option<(u64, coursecraft_course::ValidationCache)>,
    /// If the current [`Session::revision`] came from a single-slide edit, its
    /// `(revision, slide_id)` pair.
    last_single_slide_edit: Option<(u64, String)>,
    /// True when the edit that produced [`Session::last_single_slide_edit`]
    /// was eligible for incremental per-slide validation.
    last_edit_slide_validation: bool,
    #[cfg(test)]
    pub(crate) is_playable_checks: usize,
    #[cfg(test)]
    pub(crate) incremental_validation_hits: usize,
}

impl Session {
    #[must_use]
    pub fn new(course: Course) -> Self {
        Self {
            course,
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            revision: 0,
            playback_revision: 0,
            skip_undo: false,
            history_truncated: false,
            evicted_steps: 0,
            valid_at_revision: None,
            validated_in_cmd: false,
            active_single_slide: None,
            last_validation: None,
            last_single_slide_edit: None,
            last_edit_slide_validation: false,
            #[cfg(test)]
            is_playable_checks: 0,
            #[cfg(test)]
            incremental_validation_hits: 0,
        }
    }

    /// A new course as File > New, the CLI `new` command and MCP `--create` make it:
    /// [`Session::blank`] with a default master and 9 standard slide layouts, whose
    /// publish settings start on the High output preset. [`Session::blank`] itself and
    /// a loaded course with no publish settings stay Original.
    #[must_use]
    pub fn new_course(title: &str) -> Self {
        Self::new_course_with_size(title, Size::default())
    }

    /// Like [`Session::new_course`], but sizes the default master's standard layout
    /// placeholders for `slide_size`.
    #[must_use]
    pub fn new_course_with_size(title: &str, slide_size: Size) -> Self {
        let mut session = Self::blank(title);
        session.course.slide_size = slide_size;
        session.course.editor.last_publish =
            Some(coursecraft_course::PublishSettings::new_course());
        let master = commands::blank_master("master1".into(), "Master 1".into(), None);
        let layouts = commands::build_standard_layouts(&session.course, "master1");
        if let Some(first_layout) = layouts.first()
            && let Some(scene) = session.course.scenes.first_mut()
            && let Some(slide1) = scene.slides.first_mut()
        {
            slide1.master = Some(first_layout.id.clone());
        }
        session.course.masters.push(master);
        session.course.masters.extend(layouts);
        session
    }

    /// A one-scene, one-slide course.
    #[must_use]
    pub fn blank(title: &str) -> Self {
        Self::new(Course {
            schema_version: 1,
            build_id: None,
            id: "course".into(),
            title: title.into(),
            slide_size: Size::default(),
            theme: Theme::default(),
            variables: Vec::new(),
            scenes: vec![Scene {
                id: "scene1".into(),
                title: "Scene 1".into(),
                start_slide: None,
                slides: vec![Slide {
                    hide_from_menu: false,
                    hide_master_graphics: false,
                    hidden_placeholders: Vec::new(),
                    component_copies: Vec::new(),
                    preserve: false,
                    text_levels: Vec::new(),
                    cursor: None,
                    title_from_slide: None,
                    id: "slide1".into(),
                    uid: String::new(),
                    title: "Slide 1".into(),
                    duration_ms: 5000,
                    background: None,
                    background_fill: None,
                    background_layers: Vec::new(),
                    objects: Vec::new(),
                    layers: Vec::new(),
                    groups: Vec::new(),
                    triggers: Vec::new(),
                    cue_points: Vec::new(),
                    transition: None,
                    question: None,
                    draw: None,
                    notes: String::new(),
                    master: None,
                    revisit: coursecraft_course::RevisitMode::Auto,
                    player: None,
                    pack: String::new(),
                }],
            }],
            masters: Vec::new(),
            templates: Vec::new(),
            feedback_layouts: None,
            components: Vec::new(),
            banks: Vec::new(),
            start_slide: None,
            quiz: None,
            tracking: Default::default(),
            player: PlayerSettings::default(),
            language: None,
            strings: std::collections::BTreeMap::new(),
            fonts: Vec::new(),
            background_audio: None,
            glossary: Vec::new(),
            quizzes: Vec::new(),
            question_defaults: coursecraft_course::QuestionDefaults::default(),
            editor: Default::default(),
            resources: Vec::new(),
            text_styles: Vec::new(),
            comments: Vec::new(),
            menu: None,
            languages: Vec::new(),
            shown: None,
            accepted_checks: Vec::new(),
        })
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Undo position including steps evicted by the history limit.
    #[must_use]
    pub fn undo_position(&self) -> usize {
        self.evicted_steps.saturating_add(self.undo.len())
    }

    /// Number of undo steps currently recorded (used by editor tests).
    #[must_use]
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Names of recorded undo steps, newest first.
    #[must_use]
    pub fn undo_names(&self) -> Vec<&str> {
        self.undo
            .iter()
            .rev()
            .map(|(_, name)| name.as_str())
            .collect()
    }

    /// Names of recorded redo steps, next redo first.
    #[must_use]
    pub fn redo_names(&self) -> Vec<&str> {
        self.redo
            .iter()
            .rev()
            .map(|(_, name)| name.as_str())
            .collect()
    }

    fn trim_comment_history(&mut self, budget: usize) {
        let mut bytes = self.undo_estimated_bytes();
        while bytes > budget && self.undo.len() > 1 {
            let Some((delta, _)) = self.undo.pop_front() else {
                break;
            };
            bytes = bytes.saturating_sub(delta.estimated_bytes());
            self.evicted_steps = self.evicted_steps.saturating_add(1);
            self.history_truncated = true;
        }
    }

    /// Estimated heap + stack bytes retained across the undo and redo stacks.
    #[must_use]
    pub fn undo_estimated_bytes(&self) -> usize {
        self.undo
            .iter()
            .chain(self.redo.iter())
            .fold(0usize, |acc, (delta, _)| {
                acc.saturating_add(delta.estimated_bytes())
            })
    }

    /// Merge the two most recent undo steps into one reversible step.
    ///
    /// Returns `false` if fewer than two undo steps are recorded. When `label`
    /// is `None`, the older step's label is kept. Does not bump `revision` and
    /// does not clear the redo stack.
    pub fn merge_last_two_undos(&mut self, label: Option<&str>) -> bool {
        if self.undo.len() < 2 {
            return false;
        }
        let (Some((newer, _)), Some((older, older_label))) =
            (self.undo.pop_back(), self.undo.pop_back())
        else {
            return false;
        };
        let merged = CourseDelta::merge(older, newer);
        let merged_label = label.map_or(older_label, str::to_owned);
        self.undo.push_back((merged, merged_label));
        true
    }

    fn commit_delta(&mut self, delta: CourseDelta, label: String) {
        self.commit_delta_with_validation(delta, label, false);
    }

    fn commit_delta_with_validation(
        &mut self,
        delta: CourseDelta,
        label: String,
        preserve_validation: bool,
    ) {
        if !delta.is_cue_only(&self.course) {
            self.playback_revision = self.playback_revision.wrapping_add(1);
        }
        let comment_edit = matches!(&delta, CourseDelta::Header(patch) if patch.comments.is_some());
        self.undo.push_back((delta, label));
        if self.undo.len() > MAX_HISTORY {
            self.undo.pop_front();
            self.evicted_steps = self.evicted_steps.saturating_add(1);
            self.history_truncated = true;
        }
        self.redo.clear();
        if comment_edit {
            self.trim_comment_history(128 * 1024 * 1024);
        }
        if !preserve_validation {
            self.last_validation = None;
        }
        self.last_single_slide_edit = None;
        self.last_edit_slide_validation = false;
        self.revision = self.revision.wrapping_add(1);
    }

    /// If the current [`Session::revision`] came from a single-slide edit,
    /// return that slide's id so UI caches can skip untouched slides.
    #[must_use]
    pub fn last_changed_slide(&self) -> Option<&str> {
        self.last_single_slide_edit
            .as_ref()
            .filter(|(rev, _)| *rev == self.revision)
            .map(|(_, id)| id.as_str())
    }

    /// Full validation issues for the current course, cached by [`Session::revision`].
    ///
    /// Also populates the cached playability state for this revision so subsequent
    /// commands do not need to re-run full-course playability checks.
    pub fn validation_issues(&mut self) -> &[coursecraft_course::Issue] {
        let up_to_date = matches!(self.last_validation, Some((rev, _)) if rev == self.revision);
        if !up_to_date {
            let can_incremental = self.last_edit_slide_validation
                && matches!(
                    (&self.last_validation, &self.last_single_slide_edit),
                    (Some((cache_rev, _)), Some((edit_rev, _)))
                        if *edit_rev == self.revision && cache_rev.wrapping_add(1) == self.revision
                );
            let revalidated = if can_incremental
                && let Some((_, slide_id)) = self.last_single_slide_edit.as_ref()
                && let Some((cache_rev, cache)) = self.last_validation.as_mut()
                && self.course.revalidate_slide(slide_id, cache)
            {
                *cache_rev = self.revision;
                #[cfg(test)]
                {
                    self.incremental_validation_hits += 1;
                }
                true
            } else {
                false
            };
            if !revalidated {
                let cache = self.course.validate_cached();
                self.last_validation = Some((self.revision, cache));
            }
            if let Some((_, cache)) = self.last_validation.as_ref() {
                let no_errors = !cache
                    .issues()
                    .iter()
                    .any(|i| i.severity == coursecraft_course::Severity::Error);
                self.valid_at_revision = Some((self.revision, no_errors));
            }
        }
        match self.last_validation.as_ref() {
            Some((_, cache)) => cache.issues(),
            None => &[],
        }
    }

    fn scoped_slide_for(cmd: &Command, loc: SlideLoc) -> Option<SlideLoc> {
        #[cfg(test)]
        if FORCE_FULL_VALIDATION.get() {
            return None;
        }
        cmd.can_use_slide_validation().then_some(loc)
    }

    /// Whether the course currently passes validation without errors.
    ///
    /// Caches the result per [`Session::revision`] so consecutive commands on an
    /// unchanged course do not re-validate it.
    pub(crate) fn is_playable(&mut self) -> bool {
        if let Some((rev, valid)) = self.valid_at_revision
            && rev == self.revision
        {
            return valid;
        }
        #[cfg(test)]
        {
            self.is_playable_checks += 1;
        }
        #[cfg(debug_assertions)]
        crate::test_counts::note_full_course_validation();
        let valid = self.course.is_playable();
        self.valid_at_revision = Some((self.revision, valid));
        valid
    }

    pub(crate) fn mark_validated_valid(&mut self) {
        self.validated_in_cmd = true;
    }

    /// Run a command by id.
    ///
    /// # Errors
    /// Unknown id, bad params, or a command-specific failure. On error a
    /// mutating command leaves the course untouched.
    pub fn execute(&mut self, id: &str, params: &Json) -> Result<Json> {
        let cmd = registry()
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| EngineError::UnknownCommand(id.to_owned()))?;
        if !cmd.mutates {
            return (cmd.run)(self, params);
        }
        match cmd.scope() {
            // The translations that go with the copies are outside the slide.
            UndoScope::SingleSlide
                if commands::moves_translations(&self.course, cmd.id, params) =>
            {
                self.execute_full_course(cmd, params)
            }
            UndoScope::SingleSlide => {
                if let Some(loc) = params
                    .get("slide")
                    .and_then(Json::as_str)
                    .and_then(|sid| SlideLoc::find_editable(&self.course, sid))
                    .filter(|loc| !edits_other_slides(*loc))
                {
                    return self.execute_single_slide(cmd, params, loc);
                }
                self.execute_full_course(cmd, params)
            }
            UndoScope::CourseHeader => self.execute_course_header(cmd, params),
            UndoScope::FullCourse => self.execute_full_course(cmd, params),
        }
    }

    fn execute_single_slide(
        &mut self,
        cmd: &Command,
        params: &Json,
        loc: SlideLoc,
    ) -> Result<Json> {
        let Some(before_slide) = slide_at(&self.course, loc).cloned() else {
            return self.execute_full_course(cmd, params);
        };
        #[cfg(test)]
        let verify_before = VERIFY_SCOPE.get().then(|| self.course.clone());
        self.skip_undo = false;
        self.validated_in_cmd = false;
        self.active_single_slide = Self::scoped_slide_for(cmd, loc);
        let outcome = self.run_within_limits(cmd, params);
        self.active_single_slide = None;
        let skip_undo = std::mem::take(&mut self.skip_undo);
        match outcome {
            Ok(v) => {
                #[cfg(test)]
                if let Some(ref before) = verify_before {
                    verify_single_slide_isolation(before, &self.course, loc, cmd.id);
                }
                let unchanged = skip_undo || slide_at(&self.course, loc) == Some(&before_slide);
                if unchanged {
                    return Ok(v);
                }
                if let Some(slide) = slide_at_mut(&mut self.course, loc) {
                    connectors::reroute_connectors_in_slide(slide);
                    slide.follow_component_edit(&before_slide.component_marks());
                    slide.prune_component_copies();
                }
                let changed_id = slide_at(&self.course, loc).map(|s| s.id.clone());
                let delta = slide_at(&self.course, loc)
                    .and_then(|after_slide| SlideDelta::diff(before_slide, after_slide))
                    .map(|change| CourseDelta::SlideChange { loc, change });
                if let Some(delta) = delta {
                    let slide_val = cmd.can_use_slide_validation();
                    self.commit_delta_with_validation(delta, cmd.label.to_owned(), slide_val);
                    self.last_single_slide_edit = changed_id.map(|id| (self.revision, id));
                    self.last_edit_slide_validation = slide_val;
                    if self.validated_in_cmd {
                        self.valid_at_revision = Some((self.revision, true));
                    }
                }
                Ok(v)
            }
            Err(e) => {
                if let Some(slot) = slide_at_mut(&mut self.course, loc) {
                    *slot = before_slide;
                }
                #[cfg(test)]
                if let Some(ref before) = verify_before {
                    assert_eq!(
                        self.course, *before,
                        "scope isolation violation ({}): SingleSlide error rollback left course modified",
                        cmd.id
                    );
                }
                Err(e)
            }
        }
    }

    fn execute_course_header(&mut self, cmd: &Command, params: &Json) -> Result<Json> {
        let before_header = CourseHeaderSnapshot::capture(&self.course);
        #[cfg(test)]
        let verify_before = VERIFY_SCOPE.get().then(|| self.course.clone());
        self.skip_undo = false;
        self.validated_in_cmd = false;
        let outcome = (cmd.run)(self, params);
        let skip_undo = std::mem::take(&mut self.skip_undo);
        match outcome {
            Ok(v) => {
                #[cfg(test)]
                if let Some(ref before) = verify_before {
                    verify_course_header_isolation(before, &self.course, cmd.id);
                }
                if skip_undo {
                    return Ok(v);
                }
                let Some(patch) = CourseHeaderPatch::diff(before_header, &self.course) else {
                    return Ok(v);
                };
                self.commit_delta(CourseDelta::Header(Box::new(patch)), cmd.label.to_owned());
                if self.validated_in_cmd {
                    self.valid_at_revision = Some((self.revision, true));
                }
                Ok(v)
            }
            Err(e) => {
                before_header.restore(&mut self.course);
                #[cfg(test)]
                if let Some(ref before) = verify_before {
                    assert_eq!(
                        self.course, *before,
                        "scope isolation violation ({}): CourseHeader error rollback left course modified",
                        cmd.id
                    );
                }
                Err(e)
            }
        }
    }

    /// Run `cmd`, and refuse it when the course's component copies are over their limit and
    /// more than before, whatever else is wrong with the course. The caller rolls back.
    fn run_within_limits(&mut self, cmd: &Command, params: &Json) -> Result<Json> {
        let before = self.course.component_copy_totals();
        let done = (cmd.run)(self, params)?;
        if self.course.component_copy_totals().too_large(before) {
            return Err(EngineError::Invalid(
                coursecraft_course::ComponentError::TooLarge.to_string(),
            ));
        }
        Ok(done)
    }

    /// Bring the copies of the components edited since `before` up to date. `was_valid`: whether
    /// the course was playable before the edit.
    fn sync_components(
        &mut self,
        before: &[Slide],
        was_valid: impl FnOnce() -> bool,
        command: &str,
    ) -> Result<()> {
        // The slide size command scales the originals and every copy alike.
        let resized = command == "course.set_slide_size";
        let changed = self
            .course
            .sync_components(before, resized)
            .map_err(|e| EngineError::Invalid(e.to_string()))?;
        if changed.is_empty() || self.course.is_playable() || !was_valid() {
            return Ok(());
        }
        let message = self
            .course
            .validate()
            .into_iter()
            .find(|i| i.severity == coursecraft_course::Severity::Error)
            .map(|i| i.message)
            .unwrap_or_default();
        Err(EngineError::Invalid(format!(
            "the copies of this component cannot follow the edit: {message}"
        )))
    }

    /// What bringing the copies up to date after one step of a batch needs from before it.
    /// `None` when there is nothing to do.
    fn components_before(&mut self, cmd: &Command) -> Option<ComponentsBefore> {
        if !cmd.mutates || !self.course.has_component_data() {
            return None;
        }
        Some(ComponentsBefore {
            // Known already, or asked again by the command itself and then known.
            valid: self.is_playable(),
            components: self.course.components.clone(),
            marks: self.course.component_marks(),
        })
    }

    /// Keep the records of the copies on the one slide a batch edits right after a step.
    fn follow_step(&mut self, loc: SlideLoc, marks: Option<&CopyMarks>) {
        if let (Some(slide), Some(marks)) = (slide_at_mut(&mut self.course, loc), marks) {
            slide.follow_component_edit(marks);
        }
    }

    fn follow_components(&mut self, before: &ComponentsBefore, command: &str) -> Result<()> {
        self.course.follow_component_edits(&before.marks);
        self.sync_components(&before.components, || before.valid, command)
    }

    fn execute_full_course(&mut self, cmd: &Command, params: &Json) -> Result<Json> {
        let snapshot = clone_course_counted(&self.course);
        let identities = self.course.slide_identities();
        self.skip_undo = false;
        self.validated_in_cmd = false;
        let outcome = self.run_within_limits(cmd, params);
        // A command that leaves the course exactly as it was (an inspector
        // re-sending the value it already has) records no undo step and no
        // new revision, so Undo never "does nothing".
        let unchanged = std::mem::take(&mut self.skip_undo) || self.course == snapshot;
        match outcome {
            Ok(v) if unchanged => Ok(v),
            Ok(v) => {
                // `theme.apply` and `theme.apply_pack` already handle placeholder propagation
                // before their contrast passes; running propagation again here would clobber
                // those fixes and diverge from `theme.pack_preview`.
                if !matches!(cmd.id, "theme.apply" | "theme.apply_pack") {
                    commands::propagate_master_placeholder_edits(&snapshot, &mut self.course);
                }
                self.course
                    .follow_component_edits(&snapshot.component_marks());
                if let Err(e) =
                    self.sync_components(&snapshot.components, || snapshot.is_playable(), cmd.id)
                {
                    self.course = snapshot;
                    return Err(e);
                }
                reroute_connectors(&mut self.course);
                prune_component_copies(&mut self.course);
                let renumbered = cmd.scope() != UndoScope::SingleSlide
                    || commands::renumbers_texts(cmd.id, params);
                coursecraft_format::languages::carry_translations(
                    &snapshot,
                    &mut self.course,
                    renumbered,
                );
                self.course.assign_new_slide_uids(&identities);
                if let Some(delta) = CourseDelta::diff(snapshot, &self.course) {
                    self.commit_delta(delta, cmd.label.to_owned());
                    if self.validated_in_cmd {
                        self.valid_at_revision = Some((self.revision, true));
                    }
                }
                Ok(v)
            }
            Err(e) => {
                self.course = snapshot;
                Err(e)
            }
        }
    }

    /// Run a batch of commands atomically.
    ///
    /// On success, pushes a single undo snapshot and increments revision once (if any command mutates).
    /// On failure of any step, restores the course to its state before the batch,
    /// and returns the failing error wrapped in [`EngineError::BatchFailed`].
    /// Non-mutating steps are allowed inside a batch. An empty batch is a no-op.
    ///
    /// # Errors
    /// Returns [`EngineError::BatchFailed`] on the first command error.
    pub fn execute_batch(&mut self, steps: &[(String, Json)]) -> Result<Vec<Json>> {
        self.execute_batch_with_name(None, steps)
    }

    /// Run a batch of commands atomically with an explicit undo-step name.
    ///
    /// # Errors
    /// Returns [`EngineError::BatchFailed`] on the first command error.
    pub fn execute_batch_named(
        &mut self,
        name: &str,
        steps: &[(String, Json)],
    ) -> Result<Vec<Json>> {
        self.execute_batch_with_name(Some(name), steps)
    }

    fn execute_batch_with_name(
        &mut self,
        name: Option<&str>,
        steps: &[(String, Json)],
    ) -> Result<Vec<Json>> {
        if steps.is_empty() {
            return Ok(Vec::new());
        }
        for (i, (id, _)) in steps.iter().enumerate() {
            if matches!(id.as_str(), "edit.undo" | "edit.redo") {
                return Err(EngineError::BatchFailed {
                    step: i,
                    command: id.clone(),
                    error: Box::new(EngineError::Invalid(format!(
                        "{id} is not allowed inside a batch"
                    ))),
                });
            }
        }

        if let Some(loc) = same_slide_batch_loc(&self.course, steps) {
            return self.execute_batch_single_slide(name, steps, loc);
        }

        let snapshot = clone_course_counted(&self.course);
        let saved_valid = self.valid_at_revision;
        let mut results = Vec::with_capacity(steps.len());
        let mut any_changed = false;
        let mut first_label: Option<&'static str> = None;

        for (i, (id, params)) in steps.iter().enumerate() {
            let cmd = registry()
                .iter()
                .find(|c| c.id == id.as_str())
                .ok_or_else(|| EngineError::BatchFailed {
                    step: i,
                    command: id.clone(),
                    error: Box::new(EngineError::UnknownCommand(id.clone())),
                });
            let cmd = match cmd {
                Ok(c) => c,
                Err(e) => {
                    self.course = snapshot;
                    self.valid_at_revision = saved_valid;
                    self.last_validation = None;
                    return Err(e);
                }
            };

            self.skip_undo = false;
            self.validated_in_cmd = false;
            // Uids are assigned per step, so a batch builds the same course as its
            // commands run one by one.
            let identities = cmd.mutates.then(|| self.course.slide_identities());
            // Copies follow after each step: the next one may place or edit a copy.
            let components = self.components_before(cmd);
            let mut outcome = self.run_within_limits(cmd, params);
            if outcome.is_ok()
                && let Some(before) = &components
                && let Err(e) = self.follow_components(before, cmd.id)
            {
                outcome = Err(e);
            }
            if outcome.is_ok()
                && let Some(identities) = &identities
            {
                self.course.assign_new_slide_uids(identities);
            }
            let skip_undo = std::mem::take(&mut self.skip_undo);
            if cmd.mutates && !skip_undo {
                self.last_validation = None;
                self.valid_at_revision = None;
            }
            match outcome {
                Ok(res) => {
                    // A step that changed nothing must not make an undo step on its own.
                    // Other steps in the batch still do.
                    if !skip_undo && cmd.mutates {
                        any_changed = true;
                        if name.is_none() && first_label.is_none() && self.course != snapshot {
                            first_label = Some(cmd.label);
                        }
                    }
                    results.push(res);
                }
                Err(e) => {
                    self.course = snapshot;
                    self.valid_at_revision = saved_valid;
                    self.last_validation = None;
                    return Err(EngineError::BatchFailed {
                        step: i,
                        command: id.clone(),
                        error: Box::new(e),
                    });
                }
            }
        }

        if any_changed && self.course != snapshot {
            commands::propagate_master_placeholder_edits(&snapshot, &mut self.course);
            reroute_connectors(&mut self.course);
            prune_component_copies(&mut self.course);
            coursecraft_format::languages::carry_translations(&snapshot, &mut self.course, true);
            let label = name
                .map(str::to_owned)
                .or_else(|| first_label.map(str::to_owned))
                .unwrap_or_else(|| "Batch".to_owned());
            if let Some(delta) = CourseDelta::diff(snapshot, &self.course) {
                self.commit_delta(delta, label);
            }
        }

        Ok(results)
    }

    fn execute_batch_single_slide(
        &mut self,
        name: Option<&str>,
        steps: &[(String, Json)],
        loc: SlideLoc,
    ) -> Result<Vec<Json>> {
        let Some(before_slide) = slide_at(&self.course, loc).cloned() else {
            return Err(EngineError::NotFound(format!("slide at {loc:?} not found")));
        };
        #[cfg(test)]
        let verify_before = VERIFY_SCOPE.get().then(|| self.course.clone());
        let saved_valid = self.valid_at_revision;
        let mut saved_validation = None;
        let mut stashed_validation = false;
        let mut results = Vec::with_capacity(steps.len());
        let mut any_changed = false;
        let mut batch_validated_valid = false;
        let mut all_slide_validation = true;
        let mut first_label: Option<&'static str> = None;

        for (i, (id, params)) in steps.iter().enumerate() {
            let cmd = registry()
                .iter()
                .find(|c| c.id == id.as_str())
                .ok_or_else(|| EngineError::BatchFailed {
                    step: i,
                    command: id.clone(),
                    error: Box::new(EngineError::UnknownCommand(id.clone())),
                });
            let cmd = match cmd {
                Ok(c) => c,
                Err(e) => {
                    if let Some(slot) = slide_at_mut(&mut self.course, loc) {
                        *slot = before_slide;
                    }
                    self.valid_at_revision = saved_valid;
                    self.last_validation = None;
                    return Err(e);
                }
            };

            self.skip_undo = false;
            self.validated_in_cmd = false;
            self.active_single_slide = Self::scoped_slide_for(cmd, loc).or_else(|| {
                #[cfg(test)]
                {
                    (cmd.id == "trigger.add" && !FORCE_FULL_VALIDATION.get()).then_some(loc)
                }
                #[cfg(not(test))]
                {
                    (cmd.id == "trigger.add").then_some(loc)
                }
            });
            let marks = slide_at(&self.course, loc).map(Slide::component_marks);
            let outcome = self.run_within_limits(cmd, params);
            self.follow_step(loc, marks.as_ref());
            self.active_single_slide = None;
            let skip_undo = std::mem::take(&mut self.skip_undo);
            if cmd.mutates && !skip_undo {
                if !cmd.can_use_slide_validation() {
                    all_slide_validation = false;
                    saved_validation = None;
                    stashed_validation = true;
                    self.last_validation = None;
                } else if !stashed_validation {
                    saved_validation = self.last_validation.take();
                    stashed_validation = true;
                } else {
                    self.last_validation = None;
                }
                if self.validated_in_cmd {
                    self.valid_at_revision = Some((self.revision, true));
                    batch_validated_valid = true;
                } else {
                    self.valid_at_revision = None;
                    batch_validated_valid = false;
                }
            }
            match outcome {
                Ok(res) => {
                    if !skip_undo && cmd.mutates {
                        any_changed = true;
                        if name.is_none()
                            && first_label.is_none()
                            && slide_at(&self.course, loc) != Some(&before_slide)
                        {
                            first_label = Some(cmd.label);
                        }
                    }
                    results.push(res);
                }
                Err(e) => {
                    if let Some(slot) = slide_at_mut(&mut self.course, loc) {
                        *slot = before_slide;
                    }
                    self.valid_at_revision = saved_valid;
                    self.last_validation = None;
                    #[cfg(test)]
                    if let Some(ref before) = verify_before {
                        assert_eq!(
                            self.course, *before,
                            "scope isolation violation (batch step {i} {id}): SingleSlide rollback left course modified"
                        );
                    }
                    return Err(EngineError::BatchFailed {
                        step: i,
                        command: id.clone(),
                        error: Box::new(e),
                    });
                }
            }
        }

        #[cfg(test)]
        if let Some(ref before) = verify_before {
            verify_single_slide_isolation(before, &self.course, loc, "batch");
        }

        if any_changed && slide_at(&self.course, loc) != Some(&before_slide) {
            if let Some(slide) = slide_at_mut(&mut self.course, loc) {
                connectors::reroute_connectors_in_slide(slide);
                slide.prune_component_copies();
            }
            let label = name
                .map(str::to_owned)
                .or_else(|| first_label.map(str::to_owned))
                .unwrap_or_else(|| "Batch".to_owned());
            let changed_id = slide_at(&self.course, loc).map(|s| s.id.clone());
            let delta = slide_at(&self.course, loc)
                .and_then(|after_slide| SlideDelta::diff(before_slide, after_slide))
                .map(|change| CourseDelta::SlideChange { loc, change });
            if let Some(delta) = delta {
                if all_slide_validation {
                    self.last_validation = saved_validation;
                }
                self.commit_delta_with_validation(delta, label, all_slide_validation);
                self.last_single_slide_edit = changed_id.map(|id| (self.revision, id));
                self.last_edit_slide_validation = all_slide_validation;
                if batch_validated_valid {
                    self.valid_at_revision = Some((self.revision, true));
                }
            } else if self.last_validation.is_none() {
                self.last_validation = saved_validation;
            }
        } else if self.last_validation.is_none() {
            self.last_validation = saved_validation;
        }

        Ok(results)
    }

    pub fn undo(&mut self) -> Result<()> {
        let (mut delta, name) = self.undo.pop_back().ok_or(EngineError::NothingTo("undo"))?;
        if let Err(err) = delta.apply(&mut self.course) {
            self.undo.push_back((delta, name));
            return Err(err);
        }
        self.redo.push_back((delta, name));
        self.valid_at_revision = None;
        self.last_validation = None;
        self.last_single_slide_edit = None;
        self.last_edit_slide_validation = false;
        self.revision = self.revision.wrapping_add(1);
        self.playback_revision = self.playback_revision.wrapping_add(1);
        Ok(())
    }

    /// Undo the last step and forget it: no redo entry is kept. For a step the editor
    /// took on its own and then found unneeded (a placeholder filled by a click and left
    /// empty), so it leaves no trace in undo or redo.
    ///
    /// # Errors
    /// [`EngineError::NothingTo`] when there is nothing to undo, or the delta's own error.
    pub fn undo_discard(&mut self) -> Result<()> {
        self.undo()?;
        let _ = self.redo.pop_back();
        Ok(())
    }

    pub fn redo(&mut self) -> Result<()> {
        let (mut delta, name) = self.redo.pop_back().ok_or(EngineError::NothingTo("redo"))?;
        if let Err(err) = delta.apply(&mut self.course) {
            self.redo.push_back((delta, name));
            return Err(err);
        }
        self.undo.push_back((delta, name));
        self.valid_at_revision = None;
        self.last_validation = None;
        self.last_single_slide_edit = None;
        self.last_edit_slide_validation = false;
        self.revision = self.revision.wrapping_add(1);
        self.playback_revision = self.playback_revision.wrapping_add(1);
        Ok(())
    }

    /// Undo `n` steps atomically: if fewer than `n` steps are available,
    /// returns [`EngineError::NothingTo`] and leaves the course untouched.
    pub fn undo_steps(&mut self, n: usize) -> Result<()> {
        if n > self.undo.len() {
            return Err(EngineError::NothingTo("undo"));
        }
        let saved_revision = self.revision;
        let saved_playback_revision = self.playback_revision;
        let saved_valid = self.valid_at_revision;
        for done in 0..n {
            if let Err(err) = self.undo() {
                for _ in 0..done {
                    let _ = self.redo();
                }
                self.revision = saved_revision;
                self.playback_revision = saved_playback_revision;
                self.valid_at_revision = saved_valid;
                self.last_validation = None;
                return Err(err);
            }
        }
        Ok(())
    }

    /// Redo `n` steps atomically: if fewer than `n` steps are available,
    /// returns [`EngineError::NothingTo`] and leaves the course untouched.
    pub fn redo_steps(&mut self, n: usize) -> Result<()> {
        if n > self.redo.len() {
            return Err(EngineError::NothingTo("redo"));
        }
        let saved_revision = self.revision;
        let saved_playback_revision = self.playback_revision;
        let saved_valid = self.valid_at_revision;
        for done in 0..n {
            if let Err(err) = self.redo() {
                for _ in 0..done {
                    let _ = self.undo();
                }
                self.revision = saved_revision;
                self.playback_revision = saved_playback_revision;
                self.valid_at_revision = saved_valid;
                self.last_validation = None;
                return Err(err);
            }
        }
        Ok(())
    }

    /// Whether older undo steps were dropped because history exceeded [`MAX_HISTORY`].
    #[must_use]
    pub fn history_truncated(&self) -> bool {
        self.history_truncated
    }

    /// Run `SingleSlide` commands against a single slide for live preview, then
    /// immediately restore the original slide so `course`, `revision`, and undo
    /// history remain untouched.
    pub fn preview_slide_commands(
        &mut self,
        slide_id: &str,
        commands: &[(&str, Json)],
    ) -> Option<Slide> {
        if commands.is_empty() {
            return None;
        }
        let loc = SlideLoc::find_editable(&self.course, slide_id)?;
        let mut resolved = Vec::with_capacity(commands.len());
        for (id, params) in commands {
            let cmd = registry().iter().find(|c| c.id == *id)?;
            if !cmd.mutates
                || cmd.scope() != UndoScope::SingleSlide
                || params.get("slide").and_then(Json::as_str) != Some(slide_id)
            {
                return None;
            }
            resolved.push((cmd, params));
        }
        let before_slide = slide_at(&self.course, loc)?.clone();
        let saved_valid = self.valid_at_revision;
        self.skip_undo = false;
        self.validated_in_cmd = false;
        self.active_single_slide = Some(loc);
        let mut ok = true;
        for (cmd, params) in resolved {
            if (cmd.run)(self, params).is_err() {
                ok = false;
                break;
            }
        }
        self.active_single_slide = None;
        self.skip_undo = false;
        self.validated_in_cmd = false;
        if saved_valid.is_some() {
            self.valid_at_revision = saved_valid;
        }
        if ok {
            if let Some(slide) = slide_at_mut(&mut self.course, loc) {
                connectors::reroute_connectors_in_slide(slide);
            }
            return slide_at_mut(&mut self.course, loc)
                .map(|slot| std::mem::replace(slot, before_slide));
        }
        if let Some(slot) = slide_at_mut(&mut self.course, loc) {
            *slot = before_slide;
        }
        None
    }
}

#[cfg(test)]
mod anim_timing_tests;
#[cfg(test)]
mod audit_fix_tests;
#[cfg(test)]
mod bank_master_tests;
#[cfg(test)]
mod bh1212_a_tests;
#[cfg(test)]
mod bh1212_b_tests;
#[cfg(test)]
mod bughunt_m25_engine;
#[cfg(test)]
mod bughunt_undo_tests;
#[cfg(test)]
mod chart_command_tests;
#[cfg(test)]
mod component_tests;
#[cfg(test)]
mod connector_tests;
#[cfg(test)]
mod contrast_fix_tests;
#[cfg(test)]
mod course_report_tests;
#[cfg(test)]
mod csv_tests;
#[cfg(test)]
mod find_tests;
#[cfg(test)]
mod font_weight_tests;
#[cfg(test)]
mod h1_state_frame_tests;
#[cfg(test)]
mod hunt_m116_b_tests;
#[cfg(test)]
mod huntm109_b_tests;
#[cfg(test)]
mod icon_tests;
#[cfg(test)]
mod issue46_placeholder_style_tests;
#[cfg(test)]
mod language_command_tests;
#[cfg(test)]
mod m100_52_theme_slot_tests;
#[cfg(test)]
mod m104_s2_tests;
#[cfg(test)]
mod m105_s3_comments_tests;
#[cfg(test)]
mod m105_s9_comment_pins_tests;
#[cfg(test)]
mod m109_media_timeline_tests;
#[cfg(test)]
mod m109_s9_tests;
#[cfg(test)]
mod m110_s1_tests;
#[cfg(test)]
mod m110_s2_tests;
#[cfg(test)]
mod m110_s3_tests;
#[cfg(test)]
mod m110_s4_tests;
#[cfg(test)]
mod m110_s7_tests;
#[cfg(test)]
mod m110_s8_tests;
#[cfg(test)]
mod m112_f4_chart_tests;
#[cfg(test)]
mod m112_s5_chart_tests;
#[cfg(test)]
mod m115_canvas_tests;
#[cfg(test)]
mod m115_content_tests;
#[cfg(test)]
mod m27_all_commands_undo_tests;
#[cfg(test)]
mod m29_state_commands_tests;
#[cfg(test)]
mod m39_t_tests;
#[cfg(test)]
mod m41_choice_picture_tests;
#[cfg(test)]
mod m41_convert_tests;
#[cfg(test)]
mod m41_cursor_tests;
#[cfg(test)]
mod m41_feedback_layouts_tests;
#[cfg(test)]
mod m41_placeholder_tests;
#[cfg(test)]
mod m51_autopilot_tests;
#[cfg(test)]
mod m51_pretend_lms_tests;
#[cfg(test)]
mod m58_custom_button_tests;
#[cfg(test)]
mod m58_menu_tests;
#[cfg(test)]
mod m58_navigation_tests;
#[cfg(test)]
mod m58_player_look_tests;
#[cfg(test)]
mod m60_effects_tests;
#[cfg(test)]
mod m66_button_text_tests;
#[cfg(test)]
mod m76_master_commands_tests;
#[cfg(test)]
mod m77_question_layout_tests;
#[cfg(test)]
mod m83_frame_tests;
#[cfg(test)]
mod m83_picture_effects_tests;
#[cfg(test)]
mod m83_picture_style_tests;
#[cfg(test)]
mod m83b_bullet_tests;
#[cfg(test)]
mod m83c_tests;
#[cfg(test)]
mod m85_compression_tests;
#[cfg(test)]
mod m85_media_edit_tests;
#[cfg(test)]
mod m85_video_window_tests;
#[cfg(test)]
mod m88_button_border_tests;
#[cfg(test)]
mod m88_effect_3d_tests;
#[cfg(test)]
mod m88_fixb_tests;
#[cfg(test)]
mod m88_layout_tests;
#[cfg(test)]
mod m88_shape_effects_tests;
#[cfg(test)]
mod m89_t2_tests;
#[cfg(test)]
mod m91_hotspot_tests;
#[cfg(test)]
mod m94_t3_commands_tests;
#[cfg(test)]
mod m95_layer_paste_tests;
#[cfg(test)]
mod m95_t6_hidden_base_engine_tests;
#[cfg(test)]
mod m96_regroup_tests;
#[cfg(test)]
mod m96_states_tests;
#[cfg(test)]
mod m97_dialog_commands_tests;
#[cfg(test)]
mod m98_layers_paste_tests;
#[cfg(test)]
mod m98_triggers_batch_tests;
#[cfg(test)]
mod motion_path_tests;
#[cfg(test)]
mod object_layer_tests;
#[cfg(test)]
mod outline_tests;
#[cfg(test)]
mod phone_layout_tests;
#[cfg(test)]
mod phone_move_tests;
#[cfg(test)]
mod question_design_tests;
#[cfg(test)]
mod question_kinds_tests;
#[cfg(test)]
mod quiz_options_tests;
#[cfg(test)]
mod slide_guides_tests;
#[cfg(test)]
mod slide_uid_tests;
#[cfg(test)]
mod spotlight_tests;
#[cfg(test)]
mod stacked_text_tests;
#[cfg(test)]
mod styles_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_levels_tests;
#[cfg(test)]
mod timing_stagger_tests;
#[cfg(test)]
mod translation_format_tests;
#[cfg(test)]
mod trigger_action_options_tests;
#[cfg(test)]
mod trigger_many_tests;
#[cfg(test)]
mod u21_publish_settings_tests;
#[cfg(test)]
mod undo_perf_tests;
#[cfg(test)]
mod variable_tests;
