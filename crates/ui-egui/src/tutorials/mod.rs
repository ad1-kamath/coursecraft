//! Guided in-editor tutorials.
//!
//! Each lesson is static data: a title, a short description, estimated minutes,
//! and ordered steps. Every step describes one thing to do, points at the real
//! control on screen, and has a pure `done` predicate that reads the course, the
//! selection, or which window is open (never click counts).
//!
//! Progress runs directly from the editor state: the step shown is always the
//! first unfulfilled (and unskipped) step, so already-done steps are passed over
//! and undo, deleting an object, or switching slides never strands the lesson.
//!
//! Target rects are recorded in one general table only while a lesson is active
//! (following `coach::set_chrome_rects`).

pub mod card;
pub mod lessons;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use coursecraft_course::{Course, ObjectKind, Question, QuestionKind, Slide};
use coursecraft_render::SlideTransform;
use egui::{Context, Id, Rect};

use crate::{Editor, EditorRequest, dock, ribbon};

pub use card::{show_lesson_list, show_picker_dialog};
pub use lessons::{LESSONS, find_lesson};

/// Minimum distance (slide px) a shape or picture must move to count as moved.
const MOVE_THRESHOLD_PX: f32 = 4.0;

/// Which canvas object a target points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectMatcher {
    /// The first text box on the current slide.
    FirstText,
    /// The first shape or picture on the current slide.
    FirstShapeOrImage,
    /// The first button on the current slide.
    FirstButton,
}

/// Where a tutorial step points inside the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A tab in the ribbon strip, by `Tab::id` (e.g. `"insert"`).
    RibbonTab(&'static str),
    /// A ribbon control by `Item::id` (e.g. `"insert.text_box"`).
    RibbonButton(&'static str),
    /// First visible ribbon control from the given ids.
    RibbonButtonAny(&'static [&'static str]),
    /// A dock or fixed panel.
    Panel(dock::Panel),
    /// An open dialog identified by its key.
    Dialog(&'static str),
    /// An object on the current slide canvas.
    CanvasObject(ObjectMatcher),
    /// The slide area of the canvas.
    Canvas,
    /// A slide row in the slides list (by slide index on the course).
    SlideInList(usize),
    /// A top bar or tab-strip button (e.g. `"strip.preview"`, `"ribbon.more_tabs"`).
    TopBarButton(&'static str),
    /// A status bar button (e.g. `"status.check_course"`).
    StatusButton(&'static str),
}

/// One step of a guided lesson.
pub struct Step {
    /// Stable identifier within its lesson.
    pub id: &'static str,
    /// One or two short sentences telling the user what to do, built through `tl!`.
    pub text: fn() -> String,
    /// Which control to point at.
    pub target: fn(&Editor) -> Target,
    /// Every target `target` can return, checked by tests against the ribbon spec and UI.
    pub spec_targets: &'static [Target],
    /// If the step asks the user to open a dialog/window (such as `"preview"`),
    /// name it here so the card never covers it and does not wait for it.
    pub expected_dialog: Option<&'static str>,
    /// True when the step is fulfilled, reading only course/selection/open-window state.
    pub done: fn(&Editor, &ActiveLesson) -> bool,
}

/// Definition of a guided tutorial lesson.
pub struct Lesson {
    /// Stable id persisted in user preferences (`tutorials_done`).
    pub id: &'static str,
    /// English source key for `tl!`.
    pub title: &'static str,
    /// One-line English source key for `tl!`.
    pub summary: &'static str,
    /// Approximate duration in minutes.
    pub minutes: u32,
    /// Ordered steps.
    pub steps: &'static [Step],
}

/// Runtime state for a lesson currently in progress.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveLesson {
    pub lesson_id: &'static str,
    /// Steps the user explicitly skipped during this run.
    pub skipped: BTreeSet<usize>,
    /// Optional index when the user clicked Back to re-read an earlier step.
    pub viewing_override: Option<usize>,
    /// Last observed `first_unfulfilled` step index, to detect undo/edits.
    pub last_first_unfulfilled: Option<usize>,
    /// Last step announced to screen readers via the status line.
    pub last_announced: Option<String>,
    /// Initial `(x, y)` positions recorded when objects are first seen on a slide.
    pub initial_frames: HashMap<String, (f32, f32)>,
    /// Initial set of `correct` choice ids recorded when a question slide is first seen.
    pub initial_correct_choices: HashMap<String, BTreeSet<String>>,
    /// `(slide_id, layer_id)` pairs selected by the user during this run.
    pub viewed_layers: BTreeSet<(String, String)>,
    /// True once the Check course window has been observed open during this run.
    pub visited_validation: bool,
    /// Slide ids previewed while carrying an animated shape or image (or group).
    pub previewed_animated_slides: BTreeSet<String>,
    /// True once a whole-course (non-partial) preview was observed on the quiz preview step.
    pub previewed_whole_course: bool,
    /// Slide ids where a slide layer was observed visible in Preview.
    pub previewed_layer_slides: BTreeSet<String>,
    /// True once Publish was observed open with Web or LMS chosen.
    pub chose_publish_destination: bool,
    /// True once all steps are done or skipped and the completion card is shown.
    pub finished: bool,
    /// Last rendered card rect (for tests and overlap checks).
    pub last_card_rect: Option<Rect>,
    /// Last resolved target rect (for tests and highlight painting).
    pub last_target_rect: Option<Rect>,
}

impl ActiveLesson {
    #[must_use]
    pub fn new(lesson_id: &'static str) -> Self {
        Self {
            lesson_id,
            skipped: BTreeSet::new(),
            viewing_override: None,
            last_first_unfulfilled: None,
            last_announced: None,
            initial_frames: HashMap::new(),
            initial_correct_choices: HashMap::new(),
            viewed_layers: BTreeSet::new(),
            visited_validation: false,
            previewed_animated_slides: BTreeSet::new(),
            previewed_whole_course: false,
            previewed_layer_slides: BTreeSet::new(),
            chose_publish_destination: false,
            finished: false,
            last_card_rect: None,
            last_target_rect: None,
        }
    }

    /// True if `object_id` has moved at least [`MOVE_THRESHOLD_PX`] from where it was first seen.
    #[must_use]
    pub fn has_object_moved(&self, object_id: &str, current_x: f32, current_y: f32) -> bool {
        let Some(&(init_x, init_y)) = self.initial_frames.get(object_id) else {
            return false;
        };
        let dx = current_x - init_x;
        let dy = current_y - init_y;
        dx.is_finite() && dy.is_finite() && dx.hypot(dy) >= MOVE_THRESHOLD_PX
    }

    /// True if `question` on `slide_id` has at least one right answer and the chosen right
    /// answer(s) differ from when the question was first seen.
    #[must_use]
    pub fn has_changed_correct_choice(&self, slide_id: &str, question: &Question) -> bool {
        let current: BTreeSet<&str> = question
            .choices
            .iter()
            .filter(|c| c.correct)
            .map(|c| c.id.as_str())
            .collect();
        if current.is_empty() {
            return false;
        }
        let Some(initial) = self.initial_correct_choices.get(slide_id) else {
            return false;
        };
        initial.len() != current.len() || initial.iter().any(|id| !current.contains(id.as_str()))
    }

    /// True if `layer_id` on `slide_id` has been selected during this lesson run.
    #[must_use]
    pub fn has_viewed_layer(&self, slide_id: &str, layer_id: &str) -> bool {
        self.viewed_layers
            .iter()
            .any(|(s, l)| s == slide_id && l == layer_id)
    }
}

/// Editor-side tutorial state (never written into `course.json`).
#[derive(Debug, Clone, Default)]
pub struct TutorialState {
    /// Lesson ids the user has finished (mirrored into app preferences).
    pub completed: Vec<String>,
    /// The lesson currently running, if any.
    pub active: Option<ActiveLesson>,
    /// Whether the Tutorials picker dialog is open.
    pub show_picker: bool,
    /// True when the previous frame recorded tutorial target rects in `egui::Context`.
    pub(crate) was_recording: bool,
}

impl TutorialState {
    /// Whether `lesson_id` is marked finished.
    #[must_use]
    pub fn is_completed(&self, lesson_id: &str) -> bool {
        self.completed.iter().any(|id| id == lesson_id)
    }

    /// Mark `lesson_id` as finished, keeping the list sorted and deduplicated.
    pub fn mark_completed(&mut self, lesson_id: &str) {
        if !self.is_completed(lesson_id) {
            self.completed.push(lesson_id.to_owned());
            self.completed.sort();
            self.completed.dedup();
        }
    }

    /// Replace the completed list (e.g. when loading preferences).
    pub fn set_completed(&mut self, mut ids: Vec<String>) {
        ids.retain(|s| !s.is_empty());
        ids.sort();
        ids.dedup();
        self.completed = ids;
    }
}

// ---------------------------------------------------------------------------
// Target rect recording (mirrors `coach::set_chrome_rects`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub(crate) struct TargetRects {
    pub tabs: BTreeMap<String, Rect>,
    pub groups: BTreeMap<String, Rect>,
    pub items: BTreeMap<String, Rect>,
    pub panels: BTreeMap<String, Rect>,
    pub slides: BTreeMap<String, Rect>,
    pub top_bar: BTreeMap<String, Rect>,
    pub status: BTreeMap<String, Rect>,
    pub dialogs: Vec<(Id, Rect)>,
    pub preview_rect: Option<Rect>,
}

fn recording_flag_id() -> Id {
    Id::unique("coursecraft_tutorials_recording")
}

fn target_rects_id() -> Id {
    Id::unique("coursecraft_tutorials_target_rects")
}

fn preview_reserve_id() -> Id {
    Id::unique("coursecraft_tutorials_preview_reserve")
}

fn valid_rect(rect: Rect) -> Option<Rect> {
    if rect.is_positive()
        && rect.min.x.is_finite()
        && rect.min.y.is_finite()
        && rect.max.x.is_finite()
        && rect.max.y.is_finite()
    {
        Some(rect)
    } else {
        None
    }
}

/// Start a frame of target rect recording. Only records when a lesson is active, and
/// clears temporary `egui::Context` data once when a lesson closes so closed lessons cost
/// nothing per frame.
pub(crate) fn begin_frame(ctx: &Context, state: &mut TutorialState) {
    if state.active.is_none() {
        if state.was_recording {
            state.was_recording = false;
            ctx.data_mut(|d| {
                d.insert_temp(recording_flag_id(), false);
                d.remove::<TargetRects>(target_rects_id());
                d.remove::<f32>(preview_reserve_id());
            });
            card::clear_temp_state(ctx);
        }
        return;
    }
    state.was_recording = true;
    ctx.data_mut(|d| {
        d.insert_temp(recording_flag_id(), true);
        d.insert_temp(target_rects_id(), TargetRects::default());
    });
}

/// Top room (points) Preview should reserve so a tutorial card never covers it.
#[must_use]
pub(crate) fn preview_top_reserve(ctx: &Context) -> f32 {
    if !is_recording(ctx) {
        return 0.0;
    }
    ctx.data(|d| d.get_temp::<f32>(preview_reserve_id()))
        .unwrap_or(0.0)
}

/// Store the Preview top reserve before `Preview::show` runs. Only call when a lesson is active.
pub(crate) fn set_preview_reserve(editor: &Editor, ctx: &Context) {
    let reserve = editor
        .ui
        .tutorials
        .active
        .as_ref()
        .and_then(|active| {
            let lesson = find_lesson(active.lesson_id)?;
            let first = first_unfulfilled_step(editor, lesson, active);
            let shown = active.viewing_override.or(first)?;
            let step = lesson.steps.get(shown)?;
            (step.expected_dialog == Some("preview")).then_some(card::PREVIEW_TUTORIAL_RESERVE)
        })
        .unwrap_or(0.0);
    ctx.data_mut(|d| {
        d.insert_temp(preview_reserve_id(), reserve);
    });
}

/// True when a guided tutorial is active on this frame and widgets should record rects.
#[must_use]
pub(crate) fn is_recording(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(recording_flag_id()))
        .unwrap_or(false)
}

fn with_rects(ctx: &Context, f: impl FnOnce(&mut TargetRects)) {
    if !is_recording(ctx) {
        return;
    }
    ctx.data_mut(|d| {
        let rects = d.get_temp_mut_or_default::<TargetRects>(target_rects_id());
        f(rects);
    });
}

/// Record the screen rect of a ribbon tab.
pub(crate) fn record_tab(ctx: &Context, tab_id: &str, rect: Rect) {
    if let Some(r) = valid_rect(rect) {
        with_rects(ctx, |rects| {
            rects.tabs.insert(tab_id.to_owned(), r);
        });
    }
}

/// Record the screen rect of a shrunk ribbon group button.
pub(crate) fn record_group(ctx: &Context, group_id: &str, rect: Rect) {
    if let Some(r) = valid_rect(rect) {
        with_rects(ctx, |rects| {
            rects.groups.insert(group_id.to_owned(), r);
        });
    }
}

/// Record the screen rect of a ribbon control by its spec id.
pub(crate) fn record_item(ctx: &Context, item_id: &str, rect: Rect) {
    if let Some(r) = valid_rect(rect) {
        with_rects(ctx, |rects| {
            rects.items.insert(item_id.to_owned(), r);
        });
    }
}

/// Record the screen rect of a dock/fixed panel.
pub(crate) fn record_panel(ctx: &Context, panel: dock::Panel, rect: Rect) {
    if let Some(r) = valid_rect(rect) {
        with_rects(ctx, |rects| {
            rects.panels.insert(panel_key(panel).to_owned(), r);
        });
    }
}

/// Record the screen rect of a slide row in the slides list.
pub(crate) fn record_slide(ctx: &Context, slide_id: &str, rect: Rect) {
    if let Some(r) = valid_rect(rect) {
        with_rects(ctx, |rects| {
            rects.slides.insert(slide_id.to_owned(), r);
        });
    }
}

/// Record the screen rect of a top bar / tab-strip button.
pub(crate) fn record_top_bar(ctx: &Context, id: &str, rect: Rect) {
    if let Some(r) = valid_rect(rect) {
        with_rects(ctx, |rects| {
            rects.top_bar.insert(id.to_owned(), r);
        });
    }
}

/// Record the screen rect of a status bar button.
pub(crate) fn record_status(ctx: &Context, id: &str, rect: Rect) {
    if let Some(r) = valid_rect(rect) {
        with_rects(ctx, |rects| {
            rects.status.insert(id.to_owned(), r);
        });
    }
}

/// Record the screen rect of an open dialog window.
pub(crate) fn record_dialog(ctx: &Context, id: Id, rect: Rect) {
    if let Some(r) = valid_rect(rect) {
        with_rects(ctx, |rects| {
            rects.dialogs.push((id, r));
        });
    }
}

/// Record the screen rect of the open Preview window.
pub(crate) fn record_preview(ctx: &Context, rect: Rect) {
    if let Some(r) = valid_rect(rect) {
        with_rects(ctx, |rects| {
            rects.preview_rect = Some(r);
        });
    }
}

fn read_rects(ctx: &Context) -> TargetRects {
    ctx.data(|d| d.get_temp::<TargetRects>(target_rects_id()))
        .unwrap_or_default()
}

fn panel_key(panel: dock::Panel) -> &'static str {
    match panel {
        dock::Panel::Slides => "slides",
        dock::Panel::Canvas => "canvas",
        dock::Panel::Timeline => "timeline",
        dock::Panel::Properties => "properties",
        dock::Panel::States => "states",
        dock::Panel::Triggers => "triggers",
        dock::Panel::Variables => "variables",
        dock::Panel::Question => "question",
        dock::Panel::Layers => "layers",
        dock::Panel::Notes => "notes",
        dock::Panel::GridGuides => "grid_guides",
        dock::Panel::Ai => "ai",
        dock::Panel::Comments => "comments",
        dock::Panel::Phone => "phone",
    }
}

/// Find the owning tab id (main, master, feedback, or contextual) for a ribbon item id.
#[must_use]
pub fn tab_of_item(item_id: &str) -> Option<&'static str> {
    ribbon::spec::TABS
        .iter()
        .chain(std::iter::once(&ribbon::spec::MASTER_TAB))
        .chain(std::iter::once(&ribbon::spec::FEEDBACK_TAB))
        .chain(ribbon::spec::CONTEXT_TABS.iter().map(|c| &c.tab))
        .find(|tab| ribbon::spec::tab_has_item(tab, item_id))
        .map(|tab| tab.id)
}

/// Find the owning group id (in main, master, feedback, or contextual tabs) for a ribbon item id.
#[must_use]
pub fn group_of_item(item_id: &str) -> Option<&'static str> {
    for tab in ribbon::spec::TABS
        .iter()
        .chain(std::iter::once(&ribbon::spec::MASTER_TAB))
        .chain(std::iter::once(&ribbon::spec::FEEDBACK_TAB))
        .chain(ribbon::spec::CONTEXT_TABS.iter().map(|c| &c.tab))
    {
        for group in tab.groups {
            if group.items.iter().any(|item| item.id == item_id) {
                return Some(group.id);
            }
        }
        if let Some(map_groups) = tab.map_groups {
            for group in map_groups {
                if group.items.iter().any(|item| item.id == item_id) {
                    return Some(group.id);
                }
            }
        }
    }
    None
}

fn dialog_matches_key(id: Id, key: &str) -> bool {
    id == Id::unique(key) || id == Id::unique(("coursecraft_dialog", key))
}

/// Current play-order slide being edited, if any (excludes masters, feedback layouts and banks).
#[must_use]
pub fn current_slide(editor: &Editor) -> Option<&Slide> {
    if editor.ui.master_view || editor.ui.feedback_layouts_view {
        return None;
    }
    editor
        .session
        .course
        .slides()
        .find(|s| s.id == editor.selection.slide)
}

/// Compute a fresh practice course for a tutorial lesson.
#[must_use]
pub fn practice_course(lesson: &Lesson) -> Course {
    lessons::build_practice_course(lesson)
}

/// Start `lesson_id` in a fresh practice course. Returns `false` if unknown.
pub fn start_lesson(editor: &mut Editor, lesson_id: &str) -> bool {
    let Some(lesson) = find_lesson(lesson_id) else {
        return false;
    };
    let course = practice_course(lesson);
    editor.replace_course(course);
    editor.set_media(Vec::new());
    editor.refresh_validation();
    editor.ui.show_welcome = false;
    editor.ui.file_page.open = false;
    editor.ui.has_loaded_course = true;
    editor.ui.story_view = false;
    editor.ui.master_view = false;
    editor.ui.feedback_layouts_view = false;
    editor.ui.tutorials.show_picker = false;
    editor.ui.tutorials.active = Some(ActiveLesson::new(lesson.id));
    true
}

/// Leave the active lesson without asking and leaving the practice course open.
pub fn leave_lesson(editor: &mut Editor) {
    editor.ui.tutorials.active = None;
}

/// Snapshot baseline state for predicates that compare live state against where the
/// object or question started, or remember that a layer/dialog/preview milestone was
/// observed during this run (no click counts).
fn observe_state(editor: &Editor, lesson: &Lesson, active: &mut ActiveLesson) {
    if let Some(slide) = current_slide(editor) {
        for obj in &slide.objects {
            if matches!(
                obj.kind,
                ObjectKind::Shape { .. } | ObjectKind::Image { .. }
            ) && !active.initial_frames.contains_key(&obj.id)
            {
                active
                    .initial_frames
                    .insert(obj.id.clone(), (obj.frame.x, obj.frame.y));
            }
        }
        if let Some(layer_id) = editor.selection.layer.as_deref()
            && slide.layer(layer_id).is_some()
            && !active.has_viewed_layer(&slide.id, layer_id)
        {
            active
                .viewed_layers
                .insert((slide.id.clone(), layer_id.to_owned()));
        }
    }

    // Track initial correct choice ids only when a slide becomes a MultipleChoice question.
    // Converting an existing slide away from MultipleChoice clears its baseline so converting
    // it back later records a fresh baseline. Entries for deleted slides are kept so Undo
    // restores the user's progress.
    for slide in editor.session.course.slides() {
        match slide.question.as_ref() {
            Some(q) if q.kind == QuestionKind::MultipleChoice => {
                if !active.initial_correct_choices.contains_key(&slide.id) {
                    let initial = q
                        .choices
                        .iter()
                        .filter(|c| c.correct)
                        .map(|c| c.id.clone())
                        .collect();
                    active
                        .initial_correct_choices
                        .insert(slide.id.clone(), initial);
                }
            }
            _ => {
                active.initial_correct_choices.remove(&slide.id);
            }
        }
    }

    if editor.ui.show_validation_window {
        active.visited_validation = true;
    }

    if editor.ui.publish.open
        && matches!(
            editor.ui.publish.destination,
            crate::publish::PublishDestination::Web | crate::publish::PublishDestination::Lms
        )
    {
        active.chose_publish_destination = true;
    }

    // Prune slide-specific preview observations when undo/delete removes the required content.
    if !active.previewed_animated_slides.is_empty() {
        active.previewed_animated_slides.retain(|sid| {
            editor
                .session
                .course
                .slide(sid)
                .is_some_and(lessons::slide_has_animated_visual)
        });
    }
    if !active.previewed_layer_slides.is_empty() {
        active.previewed_layer_slides.retain(|sid| {
            editor
                .session
                .course
                .slide(sid)
                .is_some_and(|s| !s.layers.is_empty())
        });
    }

    if let Some(preview) = editor.preview.as_ref()
        && preview.is_valid()
    {
        if let Some(sid) = preview.current_slide_id()
            && let Some(slide) = editor.session.course.slide(sid)
        {
            if lessons::slide_has_animated_visual(slide)
                && !active.previewed_animated_slides.contains(sid)
            {
                active.previewed_animated_slides.insert(sid.to_owned());
            }
            if preview.state.as_ref().is_some_and(|st| {
                st.visible_layers
                    .iter()
                    .any(|lid| slide.layer(lid).is_some())
            }) && !active.previewed_layer_slides.contains(sid)
            {
                active.previewed_layer_slides.insert(sid.to_owned());
            }
        }
        if active.lesson_id == "first-quiz" && !preview.is_partial_preview() {
            let prior_ready = (0..lesson.steps.len().saturating_sub(1))
                .all(|i| active.skipped.contains(&i) || (lesson.steps[i].done)(editor, active));
            if prior_ready {
                active.previewed_whole_course = true;
            }
        }
    } else if active.previewed_whole_course && active.lesson_id == "first-quiz" {
        let prior_ready = (0..lesson.steps.len().saturating_sub(1))
            .all(|i| active.skipped.contains(&i) || (lesson.steps[i].done)(editor, active));
        if !prior_ready {
            active.previewed_whole_course = false;
        }
    }
}

/// Compute the first step that is neither fulfilled nor skipped.
#[must_use]
pub fn first_unfulfilled_step(
    editor: &Editor,
    lesson: &Lesson,
    active: &ActiveLesson,
) -> Option<usize> {
    (0..lesson.steps.len())
        .find(|&i| !active.skipped.contains(&i) && !(lesson.steps[i].done)(editor, active))
}

/// Resolve a target to a screen rect, following out-of-sight controls to the way there.
fn resolve_target(
    editor: &Editor,
    ctx: &Context,
    target: Target,
    rects: &TargetRects,
) -> Option<Rect> {
    let raw = match target {
        Target::RibbonTab(tab_id) => rects
            .tabs
            .get(tab_id)
            .copied()
            .or_else(|| rects.top_bar.get("ribbon.more_tabs").copied()),
        Target::RibbonButton(item_id) => rects
            .items
            .get(item_id)
            .copied()
            .or_else(|| group_of_item(item_id).and_then(|gid| rects.groups.get(gid).copied()))
            .or_else(|| {
                tab_of_item(item_id).and_then(|tab_id| {
                    rects
                        .tabs
                        .get(tab_id)
                        .copied()
                        .or_else(|| rects.top_bar.get("ribbon.more_tabs").copied())
                })
            }),
        Target::RibbonButtonAny(item_ids) => item_ids
            .iter()
            .find_map(|id| rects.items.get(*id).copied())
            .or_else(|| {
                item_ids
                    .iter()
                    .find_map(|id| group_of_item(id).and_then(|gid| rects.groups.get(gid).copied()))
            })
            .or_else(|| {
                item_ids.first().and_then(|first| {
                    tab_of_item(first).and_then(|tab_id| {
                        rects
                            .tabs
                            .get(tab_id)
                            .copied()
                            .or_else(|| rects.top_bar.get("ribbon.more_tabs").copied())
                    })
                })
            }),
        Target::Panel(panel) => {
            let panel_rect = if editor.ui.dock.enabled {
                editor.ui.dock.rect(panel).and_then(valid_rect)
            } else {
                rects.panels.get(panel_key(panel)).copied()
            };
            panel_rect.or_else(|| {
                // Closed panel: point at View › More panels (or its shrunk group / View tab).
                rects
                    .items
                    .get("view.more_panels")
                    .copied()
                    .or_else(|| {
                        group_of_item("view.more_panels")
                            .and_then(|gid| rects.groups.get(gid).copied())
                    })
                    .or_else(|| rects.tabs.get("view").copied())
                    .or_else(|| rects.top_bar.get("ribbon.more_tabs").copied())
            })
        }
        Target::Dialog(key) => {
            if key == "preview" {
                rects.preview_rect
            } else {
                rects
                    .dialogs
                    .iter()
                    .find_map(|(id, r)| dialog_matches_key(*id, key).then_some(*r))
            }
        }
        Target::CanvasObject(matcher) => {
            if !slide_canvas_visible(editor) {
                None
            } else {
                canvas_object_rect(editor, matcher)
                    .or_else(|| editor.ui.last_slide_rect.and_then(valid_rect))
            }
        }
        Target::Canvas => {
            if !slide_canvas_visible(editor) {
                None
            } else {
                editor.ui.last_slide_rect.and_then(valid_rect)
            }
        }
        Target::SlideInList(idx) => {
            let slide_rect = editor
                .session
                .course
                .slides()
                .nth(idx)
                .and_then(|s| rects.slides.get(&s.id).copied());
            slide_rect
                .or_else(|| resolve_target(editor, ctx, Target::Panel(dock::Panel::Slides), rects))
        }
        Target::TopBarButton(id) => rects
            .top_bar
            .get(id)
            .copied()
            .or_else(|| rects.tabs.get(id).copied()),
        Target::StatusButton(id) => rects.status.get(id).copied(),
    };
    raw.and_then(|r| {
        let screen = ctx.content_rect();
        if r.intersects(screen) { Some(r) } else { None }
    })
}

fn slide_canvas_visible(editor: &Editor) -> bool {
    !editor.ui.story_view
        && !editor.ui.master_view
        && !editor.ui.feedback_layouts_view
        && !crate::question_form::wanted(editor)
}

fn canvas_object_rect(editor: &Editor, matcher: ObjectMatcher) -> Option<Rect> {
    let slide = current_slide(editor)?;
    let slide_rect = editor.ui.last_slide_rect.and_then(valid_rect)?;
    let t = SlideTransform::fit(slide_rect, editor.session.course.slide_size)?;
    let obj = slide.objects.iter().find(|o| match matcher {
        ObjectMatcher::FirstText => matches!(o.kind, ObjectKind::Text { .. }),
        ObjectMatcher::FirstShapeOrImage => {
            matches!(o.kind, ObjectKind::Shape { .. } | ObjectKind::Image { .. })
        }
        ObjectMatcher::FirstButton => matches!(o.kind, ObjectKind::Button { .. }),
    })?;
    let r = t.to_screen_rect(Rect::from_min_size(
        egui::pos2(obj.frame.x, obj.frame.y),
        egui::vec2(obj.frame.w, obj.frame.h),
    ));
    valid_rect(r)
}

/// Update tutorial progression and render the active lesson card, if any.
pub fn update_and_show(editor: &mut Editor, ctx: &Context, _requests: &mut Vec<EditorRequest>) {
    let Some(lesson_id) = editor.ui.tutorials.active.as_ref().map(|a| a.lesson_id) else {
        return;
    };
    let Some(lesson) = find_lesson(lesson_id) else {
        editor.ui.tutorials.active = None;
        return;
    };

    // Update initial frames and compute the current step from live state.
    let (step_idx, finished, all_steps_done, step_text, announcement) = {
        let Some(mut active) = editor.ui.tutorials.active.take() else {
            return;
        };
        observe_state(editor, lesson, &mut active);
        let first = first_unfulfilled_step(editor, lesson, &active);

        // If undo/delete/edits changed which step is unfulfilled, drop any Back override
        // so the lesson immediately tracks the real state and never strands the user.
        if first != active.last_first_unfulfilled {
            active.viewing_override = None;
            active.last_first_unfulfilled = first;
        }

        // Show the completion card only when every step is currently done or skipped and
        // the user is not reviewing an earlier step via Back. If undo/delete makes any
        // step unfulfilled again, `first` is `Some(...)` and we immediately reopen that step.
        let result = match (first, active.viewing_override) {
            (None, None) => {
                active.finished = true;
                let all_done = lesson.steps.iter().all(|step| (step.done)(editor, &active));
                let msg = crate::i18n::translate_with(
                    "Tutorial complete: {title}",
                    &[("title", tl!(lesson.title))],
                );
                let announce =
                    (active.last_announced.as_deref() != Some(msg.as_str())).then(|| {
                        active.last_announced = Some(msg.clone());
                        msg
                    });
                (None, true, all_done, None, announce)
            }
            (req, ov) => {
                active.finished = false;
                let shown = ov
                    .or(req)
                    .unwrap_or(0)
                    .min(lesson.steps.len().saturating_sub(1));
                let step = &lesson.steps[shown];
                let text = (step.text)();
                let msg = crate::i18n::translate_with(
                    "Step {step} of {total}: {text}",
                    &[
                        ("step", &(shown + 1).to_string()),
                        ("total", &lesson.steps.len().to_string()),
                        ("text", &text),
                    ],
                );
                let announce =
                    (active.last_announced.as_deref() != Some(msg.as_str())).then(|| {
                        active.last_announced = Some(msg.clone());
                        msg
                    });
                (Some(shown), false, false, Some(text), announce)
            }
        };
        editor.ui.tutorials.active = Some(active);
        result
    };

    if finished && all_steps_done {
        editor.ui.tutorials.mark_completed(lesson.id);
    }
    if let Some(msg) = announcement {
        editor.set_status(msg);
    }

    // Wait while the welcome/file page, Tutorials picker, overlay, or an unexpected dialog is open.
    if editor.ui.show_welcome
        || editor.ui.file_page.open
        || editor.ui.tutorials.show_picker
        || editor.ui.command_search.open
        || editor.ui.design_gallery.open
        || crate::dialog::blocking_modal_open(ctx)
    {
        return;
    }

    let rects = read_rects(ctx);
    let expected_dialog = step_idx.and_then(|i| lesson.steps[i].expected_dialog);
    let preview_open = editor.preview.is_some();
    if preview_open && expected_dialog != Some("preview") {
        return;
    }
    if preview_open && finished {
        // Lesson completed by opening Preview: don't cover Preview with the completion card.
        return;
    }
    // Wait when any dialog is open that is not the dialog this step specifically asks for.
    if crate::dialog::any_open_this_frame(ctx) {
        let only_expected = expected_dialog.is_some_and(|exp| {
            !rects.dialogs.is_empty()
                && rects
                    .dialogs
                    .iter()
                    .all(|(id, _)| dialog_matches_key(*id, exp))
        });
        if !only_expected {
            return;
        }
    }

    let mut avoid: Vec<Rect> = rects.dialogs.iter().map(|(_, r)| *r).collect();
    if let Some(pr) = rects.preview_rect {
        avoid.push(pr);
    }

    if finished {
        let action = card::show_complete_card(ctx, lesson, &avoid, all_steps_done);
        if let Some(active) = editor.ui.tutorials.active.as_mut() {
            active.last_card_rect = action.card_rect;
            active.last_target_rect = None;
        }
        if action.close {
            leave_lesson(editor);
        } else if action.back
            && !lesson.steps.is_empty()
            && let Some(active) = editor.ui.tutorials.active.as_mut()
        {
            let prev = lesson.steps.len() - 1;
            active.finished = false;
            active.skipped.remove(&prev);
            active.viewing_override = Some(prev);
        }
        return;
    }

    let Some(shown_idx) = step_idx else {
        return;
    };
    let step = &lesson.steps[shown_idx];
    let target = (step.target)(editor);
    let target_rect = resolve_target(editor, ctx, target, &rects);
    let text = step_text.unwrap_or_else(|| (step.text)());
    let is_reviewing_done = editor
        .ui
        .tutorials
        .active
        .as_ref()
        .is_some_and(|a| a.viewing_override.is_some() && (step.done)(editor, a));

    let action = card::show_step_card(
        ctx,
        card::StepCardParams {
            lesson_title: tl!(lesson.title),
            step_number: shown_idx + 1,
            total_steps: lesson.steps.len(),
            text: &text,
            target_rect,
            avoid_rects: &avoid,
            can_go_back: shown_idx > 0,
            is_reviewing_done,
            above_foreground: preview_open,
        },
    );

    if let Some(active) = editor.ui.tutorials.active.as_mut() {
        active.last_card_rect = action.card_rect;
        active.last_target_rect = target_rect;
    }

    if action.close {
        leave_lesson(editor);
    } else if action.back
        && shown_idx > 0
        && let Some(active) = editor.ui.tutorials.active.as_mut()
    {
        let prev = shown_idx - 1;
        active.skipped.remove(&prev);
        active.viewing_override = Some(prev);
    } else if action.skip
        && let Some(mut active) = editor.ui.tutorials.active.take()
    {
        active.viewing_override = None;
        if is_reviewing_done {
            // Returning from Back to the active unfulfilled step.
            active.last_first_unfulfilled = first_unfulfilled_step(editor, lesson, &active);
        } else {
            active.skipped.insert(shown_idx);
        }
        editor.ui.tutorials.active = Some(active);
    }
}
