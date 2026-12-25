//! Slides left panel: scenes, slides list, thumbnails, and reordering.

use crate::Editor;
use crate::dialog::Dialog;
use coursecraft_course::{Course, Slide};
use coursecraft_render::{DrawItem, Highlight, SlideTransform, compose_authoring, paint};
use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Key, Rect, ScrollArea, Sense, Stroke, StrokeKind,
    TextEdit, Ui, pos2, vec2,
};
use serde_json::Value as Json;
use std::collections::HashMap;
use std::sync::Arc;

/// Frames the slide list may stand still while scrolling a slide into view, before giving up.
const MAX_SCROLL_STALLED: u8 = 3;

/// Maximum number of composed thumbnails retained in [`ThumbnailCache`].
pub(crate) const MAX_CACHED_THUMBNAILS: usize = 128;

/// Deterministic 64-bit FNV-1a hasher used for thumbnail fingerprints.
struct Fnv1a64(u64);

impl Fnv1a64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    fn new() -> Self {
        Self(Self::OFFSET)
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    fn write_sep(&mut self, tag: u8) {
        self.write_bytes(&[tag]);
    }

    fn finish(self) -> u64 {
        self.0
    }
}

impl std::io::Write for Fnv1a64 {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.write_bytes(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

macro_rules! fnv_hash_json {
    ($hasher:expr, $tag:expr, $value:expr) => {{
        $hasher.write_sep($tag);
        if serde_json::to_writer(&mut $hasher, $value).is_err() {
            let _ = std::io::Write::write_fmt(&mut $hasher, format_args!("{:?}", $value));
        }
    }};
}

/// Deterministic 64-bit fingerprint of course-level visual state that affects thumbnails.
fn course_visual_fingerprint(course: &Course) -> u64 {
    let mut h = Fnv1a64::new();
    fnv_hash_json!(h, 1, &course.slide_size);
    fnv_hash_json!(h, 2, &course.theme);
    fnv_hash_json!(h, 3, &course.text_styles);
    fnv_hash_json!(h, 4, &course.variables);
    fnv_hash_json!(h, 5, &course.strings);
    h.finish()
}

/// Deterministic 64-bit fingerprint of one slide, its master, and `course_visual_fp`.
fn thumbnail_fingerprint(course: &Course, slide: &Slide, course_visual_fp: u64) -> u64 {
    let mut h = Fnv1a64::new();
    h.write_u64(course_visual_fp);
    fnv_hash_json!(h, 10, &slide.background);
    fnv_hash_json!(h, 11, &slide.master);
    fnv_hash_json!(h, 12, &slide.objects);
    fnv_hash_json!(h, 13, &slide.question);
    fnv_hash_json!(h, 14, &slide.draw);
    fnv_hash_json!(h, 19, &slide.background_fill);
    fnv_hash_json!(h, 20, &slide.hide_master_graphics);
    if let Some(draw) = slide.draw.as_ref() {
        h.write_sep(15);
        if let Some(bank) = course.bank(&draw.bank) {
            h.write_bytes(bank.title.as_bytes());
            h.write_sep(0);
            h.write_u64(bank.slides.len() as u64);
        }
    }
    // The whole chain: a layout and its parent both draw under the slide, and the layout's
    // hide flag decides whether the parent does.
    for master in slide
        .master
        .as_deref()
        .map_or_else(Vec::new, |id| course.master_chain(id))
    {
        fnv_hash_json!(h, 16, &master.background);
        fnv_hash_json!(h, 17, &master.objects);
        fnv_hash_json!(h, 18, &master.background_fill);
        fnv_hash_json!(h, 21, &master.hide_master_graphics);
    }
    h.finish()
}

struct CachedThumbnail {
    verified_revision: u64,
    fingerprint: u64,
    bg: Color32,
    items: Arc<[DrawItem]>,
    last_used: u64,
}

/// Bounded LRU cache of composed authoring thumbnails, keyed by slide id and
/// validated cheaply by session revision and deterministic content fingerprint.
pub(crate) struct ThumbnailCache {
    visual_revision: Option<u64>,
    course_visual_fp: u64,
    /// True when `course_visual_fp` at `visual_revision` matched the previous revision.
    course_visual_unchanged: bool,
    tick: u64,
    max_entries: usize,
    entries: HashMap<String, CachedThumbnail>,
}

impl Default for ThumbnailCache {
    fn default() -> Self {
        Self {
            visual_revision: None,
            course_visual_fp: 0,
            course_visual_unchanged: false,
            tick: 0,
            max_entries: MAX_CACHED_THUMBNAILS,
            entries: HashMap::new(),
        }
    }
}

impl ThumbnailCache {
    /// Configure the maximum number of cached thumbnails, evicting oldest entries if needed.
    pub(crate) fn set_max_entries(&mut self, max_entries: usize) {
        self.max_entries = max_entries.max(1);
        while self.entries.len() > self.max_entries {
            let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.entries.remove(&oldest_key);
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// Return the cached background colour and composed authoring items for `slide`,
    /// composing only when the slide (or its master / course visual settings) changed.
    #[cfg(test)]
    pub(crate) fn get_or_compose(
        &mut self,
        revision: u64,
        last_changed_slide: Option<&str>,
        course: &Course,
        slide: &Slide,
    ) -> (Color32, Arc<[DrawItem]>) {
        self.get_or_compose_inner(None, revision, last_changed_slide, course, slide)
    }

    pub(crate) fn get_or_compose_ctx(
        &mut self,
        ctx: &egui::Context,
        revision: u64,
        last_changed_slide: Option<&str>,
        course: &Course,
        slide: &Slide,
    ) -> (Color32, Arc<[DrawItem]>) {
        self.get_or_compose_inner(Some(ctx), revision, last_changed_slide, course, slide)
    }

    fn get_or_compose_inner(
        &mut self,
        ctx: Option<&egui::Context>,
        revision: u64,
        last_changed_slide: Option<&str>,
        course: &Course,
        slide: &Slide,
    ) -> (Color32, Arc<[DrawItem]>) {
        // Fast path: already verified at this course revision (0 hashing, 0 composes).
        if let Some(entry) = self.entries.get_mut(&slide.id)
            && entry.verified_revision == revision
        {
            self.tick = self.tick.saturating_add(1);
            entry.last_used = self.tick;
            return (entry.bg, Arc::clone(&entry.items));
        }

        if self.visual_revision != Some(revision) {
            let new_fp = course_visual_fingerprint(course);
            self.course_visual_unchanged = self.visual_revision == Some(revision.wrapping_sub(1))
                && self.course_visual_fp == new_fp;
            self.course_visual_fp = new_fp;
            self.visual_revision = Some(revision);
        }

        // Single-slide edit fast path: if course-level visual state did not change
        // and only a different slide (not this slide or its master) was edited,
        // bump `verified_revision` in O(1) without hashing this slide.
        if self.course_visual_unchanged
            && let Some(changed_id) = last_changed_slide
            && slide.id != changed_id
            && slide.master.as_deref() != Some(changed_id)
            && !slide
                .master
                .as_deref()
                .and_then(|id| course.layout_parent(course.master(id)?))
                .is_some_and(|parent| parent.id == changed_id)
            && let Some(entry) = self.entries.get_mut(&slide.id)
            && entry.verified_revision == revision.wrapping_sub(1)
        {
            self.tick = self.tick.saturating_add(1);
            entry.verified_revision = revision;
            entry.last_used = self.tick;
            return (entry.bg, Arc::clone(&entry.items));
        }

        let fp = thumbnail_fingerprint(course, slide, self.course_visual_fp);
        if let Some(entry) = self.entries.get_mut(&slide.id)
            && entry.fingerprint == fp
        {
            self.tick = self.tick.saturating_add(1);
            entry.verified_revision = revision;
            entry.last_used = self.tick;
            return (entry.bg, Arc::clone(&entry.items));
        }

        #[cfg(test)]
        crate::guard_counters::note_thumbnail_compose();
        let mut items_vec = compose_authoring(course, slide, None);
        if let Some(ctx) = ctx {
            coursecraft_render::adjust_question_prompt_layout(
                ctx,
                &mut items_vec,
                slide,
                Some(&course.theme),
                course.slide_size,
            );
        }
        let items: Arc<[DrawItem]> = items_vec.into();
        let bg = coursecraft_render::parse_color(course.slide_background(slide))
            .unwrap_or(Color32::WHITE);
        self.tick = self.tick.saturating_add(1);
        let used = self.tick;
        self.entries.insert(
            slide.id.clone(),
            CachedThumbnail {
                verified_revision: revision,
                fingerprint: fp,
                bg,
                items: Arc::clone(&items),
                last_used: used,
            },
        );
        while self.entries.len() > self.max_entries {
            let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.entries.remove(&oldest_key);
        }
        (bg, items)
    }
}

struct SlideSummary {
    id: String,
    title: String,
    is_question: bool,
    has_master: bool,
    has_hidden_placeholders: bool,
    /// This slide is its scene's effective start slide.
    is_start: bool,
    /// This slide is the course's effective start slide.
    is_course_start: bool,
}

struct SceneSummary {
    id: String,
    title: String,
    slides: Vec<SlideSummary>,
}

struct BankSlideSummary {
    id: String,
    title: String,
}

struct BankSummary {
    id: String,
    title: String,
    slides: Vec<BankSlideSummary>,
}

#[derive(Default)]
struct NavigatorData {
    scenes: Vec<SceneSummary>,
    scene_menu: Vec<(String, String)>,
    bank_menu: Vec<(String, String)>,
    layout_menu: Vec<LayoutGroup>,
    banks: Vec<BankSummary>,
    total_course_slides: usize,
}

/// One top-level master and its layouts, as `(id, title)`: the unit of the New Slide and
/// Apply Layout menus.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LayoutGroup {
    pub(crate) master: (String, String),
    pub(crate) layouts: Vec<(String, String)>,
}

/// The course's masters with their layouts, in `masters` order (nothing when it has none).
pub(crate) fn layout_groups(course: &Course) -> Vec<LayoutGroup> {
    course
        .masters
        .iter()
        .filter(|m| !course.is_layout(&m.id))
        .map(|m| LayoutGroup {
            master: (m.id.clone(), m.title.clone()),
            layouts: course
                .layouts_of(&m.id)
                .map(|l| (l.id.clone(), l.title.clone()))
                .collect(),
        })
        .collect()
}

/// Draw the master and layout choices (a master without layouts is one entry; one with
/// layouts gets a heading, itself first, then each layout) and return the id picked.
/// `current` is the one drawn selected.
pub(crate) fn show_layout_choices(
    ui: &mut Ui,
    groups: &[LayoutGroup],
    current: Option<&str>,
) -> Option<String> {
    let mut picked = None;
    for group in groups {
        let (id, title) = &group.master;
        if group.layouts.is_empty() {
            if ui.selectable_label(current == Some(id), title).clicked() {
                picked = Some(id.clone());
                ui.close();
            }
            continue;
        }
        ui.label(coursecraft_render::small(title).strong());
        if ui
            .selectable_label(current == Some(id), crate::tl!("Master"))
            .clicked()
        {
            picked = Some(id.clone());
            ui.close();
        }
        for (layout_id, layout_title) in &group.layouts {
            if ui
                .selectable_label(current == Some(layout_id.as_str()), layout_title)
                .clicked()
            {
                picked = Some(layout_id.clone());
                ui.close();
            }
        }
    }
    picked
}

/// Parameters for `slide.add_with_layout`: a new slide on `layout` after `after`, in `scene`.
pub(crate) fn new_slide_with_layout_params(layout: &str, after: &str, scene: &str) -> Json {
    serde_json::json!({ "layout": layout, "after": after, "scene": scene })
}

/// Result of picking from an Apply Layout menu.
pub(crate) enum ApplyLayoutPick {
    Layout(String),
    AddStandardLayouts(String),
}

/// Draw the master and layout choices for Apply Layout menus, offering `"Add standard layouts"`
/// under any master that has no layouts yet.
pub(crate) fn show_apply_layout_choices(
    ui: &mut Ui,
    groups: &[LayoutGroup],
    current: Option<&str>,
) -> Option<ApplyLayoutPick> {
    let mut picked = None;
    for group in groups {
        let (id, title) = &group.master;
        if group.layouts.is_empty() {
            ui.push_id(id, |ui| {
                ui.label(coursecraft_render::small(title).strong());
                if ui
                    .selectable_label(current == Some(id), crate::tl!("Master"))
                    .clicked()
                {
                    picked = Some(ApplyLayoutPick::Layout(id.clone()));
                    ui.close();
                }
                if ui.button(crate::tl!("Add standard layouts")).clicked() {
                    picked = Some(ApplyLayoutPick::AddStandardLayouts(id.clone()));
                    ui.close();
                }
            });
            continue;
        }
        ui.label(coursecraft_render::small(title).strong());
        if ui
            .selectable_label(current == Some(id), crate::tl!("Master"))
            .clicked()
        {
            picked = Some(ApplyLayoutPick::Layout(id.clone()));
            ui.close();
        }
        for (layout_id, layout_title) in &group.layouts {
            if ui
                .selectable_label(current == Some(layout_id.as_str()), layout_title)
                .clicked()
            {
                picked = Some(ApplyLayoutPick::Layout(layout_id.clone()));
                ui.close();
            }
        }
    }
    picked
}

/// Apply Layout ▾: choose a master or layout for the selected slides (`slide.set_master`), or add
/// standard layouts to a master that has none.
pub(crate) fn show_apply_layout_menu(ui: &mut Ui, editor: &mut Editor) {
    let groups = layout_groups(&editor.session.course);
    let current = editor
        .session
        .course
        .play_slide(&editor.selection.slide)
        .and_then(|slide| slide.master.clone());
    match show_apply_layout_choices(ui, &groups, current.as_deref()) {
        Some(ApplyLayoutPick::Layout(layout)) => apply_layout(editor, &layout),
        Some(ApplyLayoutPick::AddStandardLayouts(master)) => {
            editor.run(
                "master.add_standard_layouts",
                serde_json::json!({ "master": master }),
            );
        }
        None => {}
    }
}

/// What `slide.set_design` is given to put `slides` on `design` (a layout id or
/// `builtin:<key>`), keeping what has no place. Includes the proportions of pictures, which
/// the engine cannot read, for places that reach the slide edges.
pub(crate) fn design_params(editor: &mut Editor, slides: &[String], design: &str) -> Json {
    let sources: std::collections::BTreeSet<String> = slides
        .iter()
        .filter_map(|id| editor.session.course.play_slide(id))
        .flat_map(|slide| &slide.objects)
        .filter_map(|object| match &object.kind {
            coursecraft_course::ObjectKind::Image { src, .. } => Some(src.clone()),
            _ => None,
        })
        .collect();
    let mut sizes = serde_json::Map::new();
    for src in sources {
        if let Some((w, h)) = editor.natural_image_size(&src)
            && w.is_finite()
            && h.is_finite()
            && w > 0.0
            && h > 0.0
        {
            sizes.insert(src, serde_json::json!([w, h]));
        }
    }
    serde_json::json!({
        "slides": slides,
        "design": design,
        "leftovers": "keep",
        "sizes": sizes,
    })
}

/// Give the selected slides master, layout or built-in design `layout`. A layout or design
/// moves each slide's content into its places (`slide.set_design`, keeping what does not fit
/// where it was); a top-level master, which is not a design, is applied with
/// `slide.set_master`.
pub(crate) fn apply_layout(editor: &mut Editor, layout: &str) {
    let slides: Vec<String> = editor
        .selection
        .slide_ids()
        .into_iter()
        .filter(|id| editor.session.course.play_slide(id).is_some())
        .collect();
    apply_layout_to(editor, &slides, layout);
}

/// Apply `layout` (a layout id, built-in design, or top-level master) to `slides`.
pub(crate) fn apply_layout_to(editor: &mut Editor, slides: &[String], layout: &str) {
    if slides.is_empty() {
        return;
    }
    // Typed text is its own undo step, before the design moves it.
    editor.flush_pending_edits();
    if editor.ui.editing_state.is_some() {
        editor.set_status(crate::tl!(crate::ribbon::STATE));
        return;
    }
    editor.ui.hover_preview.clear();
    if !layout.starts_with(crate::design_gallery::BUILTIN)
        && !editor.session.course.is_layout(layout)
    {
        editor.run(
            "slide.set_master",
            serde_json::json!({ "slides": slides, "master": layout }),
        );
        return;
    }
    let params = design_params(editor, slides, layout);
    let Some(result) = editor.run("slide.set_design", params) else {
        return;
    };
    let stayed: usize = result
        .get("slides")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|slide| slide.get("stayed").and_then(serde_json::Value::as_array))
        .map(Vec::len)
        .sum();
    if stayed > 0 {
        editor.set_status(crate::i18n::trn_count(
            stayed,
            "{n} object has no place in this layout and stayed where it was",
            "{n} objects have no place in this layout and stayed where they were",
        ));
    }
}

/// Revision-cached summary of scenes, slides, and question banks for the navigator,
/// avoiding per-frame 300-slide string clones on idle and scroll frames.
#[derive(Default)]
pub(crate) struct NavigatorIndex {
    revision: crate::SyncRevision,
    data: Arc<NavigatorData>,
    flow_revision: crate::SyncRevision,
    flow: Arc<crate::slide_flow::SlideFlow>,
}

impl NavigatorIndex {
    /// The slide flow of `course`, recomputed only when the revision moves.
    fn flow(&mut self, revision: u64, course: &Course) -> Arc<crate::slide_flow::SlideFlow> {
        if !self.flow_revision.is(revision) {
            self.flow = Arc::new(crate::slide_flow::slide_flow(course));
            self.flow_revision.set(revision);
        }
        Arc::clone(&self.flow)
    }

    fn snapshot(&mut self, revision: u64, course: &Course) -> Arc<NavigatorData> {
        if !self.revision.is(revision) {
            let course_start = course
                .start_index()
                .and_then(|index| course.slides().nth(index))
                .map(|slide| slide.id.clone());
            let scenes: Vec<SceneSummary> = course
                .scenes
                .iter()
                .map(|scene| SceneSummary {
                    id: scene.id.clone(),
                    title: scene.title.clone(),
                    slides: scene
                        .slides
                        .iter()
                        .map(|slide| SlideSummary {
                            id: slide.id.clone(),
                            title: slide.title.clone(),
                            is_question: slide.question.is_some(),
                            has_hidden_placeholders: !slide.hidden_placeholders.is_empty(),
                            has_master: slide
                                .master
                                .as_deref()
                                .is_some_and(|m| course.master(m).is_some()),
                            is_start: scene.is_start_slide(&slide.id),
                            is_course_start: course_start.as_deref() == Some(slide.id.as_str()),
                        })
                        .collect(),
                })
                .collect();
            let scene_menu: Vec<(String, String)> = course
                .scenes
                .iter()
                .map(|scene| (scene.id.clone(), scene.title.clone()))
                .collect();
            let bank_menu: Vec<(String, String)> = course
                .banks
                .iter()
                .map(|bank| (bank.id.clone(), bank.title.clone()))
                .collect();
            let banks: Vec<BankSummary> = course
                .banks
                .iter()
                .map(|bank| BankSummary {
                    id: bank.id.clone(),
                    title: bank.title.clone(),
                    slides: bank
                        .slides
                        .iter()
                        .map(|slide| BankSlideSummary {
                            id: slide.id.clone(),
                            title: slide.title.clone(),
                        })
                        .collect(),
                })
                .collect();
            let total_course_slides = course.slides().count();
            self.data = Arc::new(NavigatorData {
                scenes,
                scene_menu,
                bank_menu,
                layout_menu: layout_groups(course),
                banks,
                total_course_slides,
            });
            self.revision.set(revision);
        }
        Arc::clone(&self.data)
    }
}

/// In-place rename of a scene header in the navigator.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneRename {
    pub scene: String,
    pub buffer: String,
    pub original: String,
    pub just_entered: bool,
}

/// Active drag of a slide thumbnail in the navigator.
#[derive(Debug, Clone, PartialEq)]
pub struct SlideDrag {
    /// Slide being dragged.
    pub slide_id: String,
    /// Scene it came from and its index there.
    pub source_scene: String,
    pub source_index: usize,
    /// Pointer y at the press, used for the plain-click threshold.
    pub start_pointer_y: f32,
    /// True once the pointer moved past the click threshold.
    pub moved: bool,
    /// Insertion scene and index in that scene's current slide list.
    pub target_scene: String,
    pub target_index: usize,
}

pub const SLIDES_PANEL_WIDTH: f32 = 220.0;
pub const SLIDES_PANEL_MIN_WIDTH: f32 = 180.0;
pub const SLIDES_PANEL_MAX_WIDTH: f32 = 320.0;
pub const GUTTER_WIDTH: f32 = 22.0;
pub const ROW_GAP: f32 = 10.0;
pub const TITLE_GAP: f32 = 4.0;
pub const TITLE_HEIGHT: f32 = 16.0;
pub const SCENE_FIRST_TOP_GAP: f32 = 12.0;
pub const SCENE_TOP_GAP: f32 = 16.0;
pub const SCENE_BOTTOM_GAP: f32 = 8.0;
pub const SCENE_HEADER_HEIGHT: f32 = 18.0;
pub const FOOTER_HEIGHT: f32 = 36.0;
/// Height of the scene combo at the top of the panel (shown with two or more scenes).
pub const SCENE_COMBO_HEIGHT: f32 = 34.0;
/// Mouse-wheel distance that counts as one notch over the scene combo.
const SCENE_WHEEL_NOTCH: f32 = 40.0;

/// Whether the scene combo is shown: with a single scene there is nothing to switch to.
#[must_use]
pub(crate) fn scene_combo_shown(course: &Course) -> bool {
    course.scenes.len() >= 2
}

/// The scene index after stepping `delta` scenes from `current`, clamped to `0..count`.
/// With no current scene (a bank slide is selected) a step forward lands on the first scene
/// and a step back on the last.
#[must_use]
pub(crate) fn scene_step(count: usize, current: Option<usize>, delta: i32) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let target = match current {
        Some(i) => {
            let moved = i64::try_from(i).unwrap_or(0) + i64::from(delta);
            usize::try_from(moved.max(0)).unwrap_or(0).min(last)
        }
        None if delta >= 0 => 0,
        None => last,
    };
    Some(target)
}

/// Turn wheel travel into at most one scene step (-1 previous, +1 next, 0 none) for this
/// frame, keeping the remainder. Wheel up (positive) goes to the previous scene.
pub(crate) fn wheel_scene_step(accum: &mut f32, delta_y: f32) -> i32 {
    if !delta_y.is_finite() {
        return 0;
    }
    *accum = (*accum + delta_y).clamp(-4.0 * SCENE_WHEEL_NOTCH, 4.0 * SCENE_WHEEL_NOTCH);
    if *accum >= SCENE_WHEEL_NOTCH {
        *accum -= SCENE_WHEEL_NOTCH;
        -1
    } else if *accum <= -SCENE_WHEEL_NOTCH {
        *accum += SCENE_WHEEL_NOTCH;
        1
    } else {
        0
    }
}

// Backwards-compatible constants for tests and harness
pub const PANEL_PADDING_X: f32 = 22.0;
pub const PANEL_PADDING_Y: f32 = 12.0;
pub const SLIDE_INFO_HEIGHT: f32 = 20.0;
pub const SLIDE_ROW_GAP: f32 = 10.0;
pub const THUMBNAIL_WIDTH: f32 = 186.0;
pub const THUMBNAIL_HEIGHT: f32 = 105.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SlideMenuAction {
    Copy(String),
    Cut(String),
    Paste,
    Rename(String),
    DeleteSelected,
    DuplicateSelected,
    MoveSelected { up: bool },
    MoveToScene { slide: String, scene: String },
    NewScene,
    PreviewSlide(String),
    PreviewScene(String),
    PreviewSelected,
    PreviewCourse,
    SaveAsPicture { slide: String, scale_x10: u8 },
    ApplyLayout { slide: String, layout: String },
}

enum SlideClick {
    Single(String),
    Toggle(String),
    Range(String),
}

/// A move of the slide selection by keyboard in the slide list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlideNav {
    Prev,
    Next,
    First,
    Last,
}

/// The scene holding `slide_id`, when it is a scene slide.
#[must_use]
pub(crate) fn scene_of_slide<'a>(
    course: &'a Course,
    slide_id: &str,
) -> Option<&'a coursecraft_course::Scene> {
    course
        .scenes
        .iter()
        .find(|scene| scene.slides.iter().any(|slide| slide.id == slide_id))
}

/// Whether `slide_id` is its scene's effective start slide (the scene's
/// first slide when no start slide is stored).
#[must_use]
pub(crate) fn slide_is_scene_start(course: &Course, slide_id: &str) -> bool {
    scene_of_slide(course, slide_id).is_some_and(|scene| scene.is_start_slide(slide_id))
}

/// Make `slide_id` its scene's start slide through `scene.update` (one undo
/// step). A slide in no scene (a master, template or bank slide) does nothing.
pub(crate) fn set_scene_start_slide(editor: &mut Editor, slide_id: &str) {
    // Already the effective start (the first slide when none is stored):
    // a pressed-toggle click must not dirty the course or push an undo step.
    if slide_is_scene_start(&editor.session.course, slide_id) {
        return;
    }
    let Some(scene_id) = scene_of_slide(&editor.session.course, slide_id).map(|s| s.id.clone())
    else {
        return;
    };
    editor.run(
        "scene.update",
        serde_json::json!({ "scene": scene_id, "start_slide": slide_id }),
    );
}

/// Draw the small start flag at `center` of a slide thumbnail: an accent
/// disc with a white flag. A course start slide is flagged too.
pub(crate) fn paint_start_flag(ui: &Ui, slide_id: &str, center: egui::Pos2, is_course_start: bool) {
    let p = coursecraft_render::palette(ui.ctx());
    let chip = Rect::from_center_size(center, vec2(20.0, 20.0));
    ui.painter().circle_filled(center, 10.0, p.accent);
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        coursecraft_render::Icon::Flag.codepoint().to_string(),
        FontId::new(12.0, egui::FontFamily::Name("phosphor".into())),
        egui::Color32::WHITE,
    );
    let label = if is_course_start {
        crate::tl!("Course start slide")
    } else {
        crate::tl!("Scene start slide")
    };
    ui.interact(
        chip,
        ui.scope_id().with("start_flag").with(slide_id),
        Sense::hover(),
    )
    .on_hover_text(label);
}

/// A slide menu acts on the whole selection when its slide is part of it, and on
/// that slide alone otherwise.
fn select_slide_for_menu(editor: &mut Editor, id: String) {
    if !editor.selection.is_slide_selected(&id) {
        editor.selection.slide = id;
        editor.selection.also_slides.clear();
    }
    editor.selection.layer = None;
    editor.selection.clear_objects();
}

/// The moves that shift every selected slide one place up or down in its scene,
/// as `(slide, scene, new index)` in the order to run them. A selected slide at the
/// edge of its scene, or behind one that cannot move, stays; the rest move.
#[must_use]
pub(crate) fn plan_slide_moves(
    course: &Course,
    selected: &[String],
    up: bool,
) -> Vec<(String, String, usize)> {
    let selected_set: std::collections::HashSet<&str> =
        selected.iter().map(String::as_str).collect();
    let mut plan = Vec::new();
    for scene in &course.scenes {
        let mut order: Vec<&str> = scene.slides.iter().map(|s| s.id.as_str()).collect();
        let mut walk: Vec<(usize, &str)> = order
            .iter()
            .enumerate()
            .filter(|(_, id)| selected_set.contains(**id))
            .map(|(i, id)| (i, *id))
            .collect();
        if !up {
            walk.reverse();
        }
        let mut stuck: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for (pos, id) in walk {
            let neighbour = if up {
                pos.checked_sub(1)
            } else {
                Some(pos + 1).filter(|next| *next < order.len())
            };
            let Some(neighbour) = neighbour else {
                stuck.insert(id);
                continue;
            };
            if order
                .get(neighbour)
                .is_some_and(|other| stuck.contains(*other))
            {
                stuck.insert(id);
                continue;
            }
            order.swap(pos, neighbour);
            plan.push((id.to_owned(), scene.id.clone(), neighbour));
        }
    }
    plan
}

impl Editor {
    /// Slides in the order the slide list shows them: scenes, then the slides of
    /// the question banks that are expanded.
    #[must_use]
    pub(crate) fn navigator_slide_order(&self) -> Vec<String> {
        let mut order: Vec<String> = self
            .session
            .course
            .slides()
            .map(|slide| slide.id.clone())
            .collect();
        for bank in &self.session.course.banks {
            if self.ui.bank_expanded.contains(&bank.id) {
                order.extend(bank.slides.iter().map(|slide| slide.id.clone()));
            }
        }
        order
    }

    /// Select the first slide of scene `scene_id` and scroll the list to it, header included.
    pub(crate) fn select_scene(&mut self, scene_id: &str) {
        let Some(first) = self
            .session
            .course
            .scenes
            .iter()
            .find(|scene| scene.id == scene_id)
            .and_then(|scene| scene.slides.first())
            .map(|slide| slide.id.clone())
        else {
            return;
        };
        self.selection.slide = first;
        self.selection.also_slides.clear();
        self.selection.layer = None;
        self.selection.clear_objects();
        self.ui.slides_cursor = None;
        self.ui.slides_scrolled_to = None;
        self.ui.slides_scroll_stalled = 0;
        self.ui.slides_scroll_gap = f32::NAN;
    }

    /// Step to the previous (`-1`) or next (`1`) scene, stopping at the ends.
    pub(crate) fn step_scene(&mut self, delta: i32) {
        let course = &self.session.course;
        let current = scene_of_slide(course, &self.selection.slide)
            .and_then(|scene| course.scenes.iter().position(|s| s.id == scene.id));
        let Some(target) = scene_step(course.scenes.len(), current, delta) else {
            return;
        };
        if current == Some(target) {
            return;
        }
        let Some(id) = course.scenes.get(target).map(|s| s.id.clone()) else {
            return;
        };
        self.select_scene(&id);
    }

    /// Every selected slide, in the order of the slide list.
    #[must_use]
    pub(crate) fn selected_slides_in_order(&self) -> Vec<String> {
        let mut wanted =
            std::collections::HashSet::with_capacity(self.selection.also_slides.len() + 1);
        if !self.selection.slide.is_empty() {
            wanted.insert(self.selection.slide.as_str());
        }
        for id in &self.selection.also_slides {
            wanted.insert(id.as_str());
        }
        let ids: Vec<String> = self
            .navigator_slide_order()
            .into_iter()
            .filter(|id| wanted.contains(id.as_str()))
            .collect();
        if ids.is_empty() && !self.selection.slide.is_empty() {
            vec![self.selection.slide.clone()]
        } else {
            ids
        }
    }

    /// Move the slide selection by key: previous, next, first or last slide in list
    /// order, across scenes. `extend` grows or shrinks the range from the slide that
    /// was selected first (Shift+arrow). Like a click, it clears the object and layer.
    pub(crate) fn navigate_slides(&mut self, nav: SlideNav, extend: bool) {
        let order = self.navigator_slide_order();
        let Some(last) = order.len().checked_sub(1) else {
            return;
        };
        let cursor = self
            .ui
            .slides_cursor
            .clone()
            .filter(|id| self.selection.is_slide_selected(id) && order.contains(id))
            .unwrap_or_else(|| self.selection.slide.clone());
        let at = order.iter().position(|id| id == &cursor);
        let index = match (nav, at) {
            (SlideNav::First, _) => 0,
            (SlideNav::Last, _) => last,
            (SlideNav::Next, Some(i)) => (i + 1).min(last),
            (SlideNav::Prev, Some(i)) => i.saturating_sub(1),
            (SlideNav::Next, None) => 0,
            (SlideNav::Prev, None) => last,
        };
        let Some(target) = order.get(index).cloned() else {
            return;
        };
        let in_scenes = |id: &str| self.session.course.slide_index(id).is_some();
        if extend && in_scenes(&self.selection.slide) && in_scenes(&target) {
            self.selection
                .select_slide_range(&self.session.course, &target);
            self.ui.slides_cursor = Some(target);
        } else {
            self.selection.slide = target;
            self.selection.also_slides.clear();
            self.ui.slides_cursor = None;
        }
        self.selection.layer = None;
        self.selection.clear_objects();
        self.ui.slides_scrolled_to = None;
        self.ui.slides_scroll_stalled = 0;
        self.ui.slides_scroll_gap = f32::NAN;
    }

    /// Duplicate every selected slide, each right after its original, as one undo step.
    pub(crate) fn duplicate_selected_slides(&mut self) {
        let ids = self.selected_slides_in_order();
        let steps: Vec<(String, Json)> = ids
            .iter()
            .filter(|id| self.session.course.slide(id).is_some())
            .map(|id| {
                (
                    "slide.duplicate".to_owned(),
                    serde_json::json!({ "slide": id }),
                )
            })
            .collect();
        match steps.as_slice() {
            [] => {}
            [(_, params)] => {
                self.run("slide.duplicate", params.clone());
            }
            _ => {
                self.run_batch(&steps);
            }
        }
    }

    /// Move every selected slide one place up or down in its scene as one undo step.
    pub(crate) fn move_selected_slides(&mut self, up: bool) {
        let selected = self.selected_slides_in_order();
        let steps: Vec<(String, Json)> = plan_slide_moves(&self.session.course, &selected, up)
            .into_iter()
            .map(|(slide, scene, index)| {
                (
                    "slide.move".to_owned(),
                    serde_json::json!({ "slide": slide, "scene": scene, "index": index }),
                )
            })
            .collect();
        match steps.as_slice() {
            [] => {}
            [(_, params)] => {
                self.run("slide.move", params.clone());
            }
            _ => {
                self.run_batch(&steps);
            }
        }
    }
}

/// Returns the thumbnail rect for a given slide id, given the left panel rect.
///
/// Both the slides panel rendering and tests use this helper so layout is deterministic.
#[must_use]
pub fn slide_thumbnail_rect(course: &Course, panel_rect: Rect, slide_id: &str) -> Option<Rect> {
    let mut current_y = panel_rect.min.y + SCENE_COMBO_HEIGHT;
    let rtl = crate::i18n::is_rtl();
    let thumb_w = (panel_rect.width() - GUTTER_WIDTH - coursecraft_render::PANEL_MARGIN).max(64.0);
    let thumb_h = (thumb_w * 9.0 / 16.0).round();
    let row_height = thumb_h + TITLE_GAP + TITLE_HEIGHT + ROW_GAP;
    let thumb_x = if rtl {
        panel_rect.min.x + coursecraft_render::PANEL_MARGIN
    } else {
        panel_rect.min.x + GUTTER_WIDTH
    };

    for (scene_idx, scene) in course.scenes.iter().enumerate() {
        if scene_idx == 0 {
            current_y += SCENE_FIRST_TOP_GAP + SCENE_HEADER_HEIGHT + SCENE_BOTTOM_GAP;
        } else {
            current_y += SCENE_TOP_GAP + SCENE_HEADER_HEIGHT + SCENE_BOTTOM_GAP;
        }
        for slide in &scene.slides {
            let rect = Rect::from_min_size(pos2(thumb_x, current_y), vec2(thumb_w, thumb_h));
            if slide.id == slide_id {
                return Some(rect);
            }
            current_y += row_height;
        }
    }
    None
}

/// Render the slides panel.
///
/// Thumbnails scroll inside a vertical `ScrollArea` while the "+ New slide" footer is pinned
/// to the panel bottom with a hairline above.
pub fn show_slides_panel(editor: &mut Editor, ui: &mut Ui, panel_rect: Rect) {
    if editor.ui.feedback_layouts_view {
        show_left_panel_header(editor, ui, false);
        crate::feedback_layouts::show_panel(editor, ui);
        return;
    }
    if editor.ui.master_view {
        show_left_panel_header(editor, ui, false);
        show_masters_panel(editor, ui, panel_rect);
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());

    // 1. Pinned footer at the bottom (hairline above)
    egui::Panel::bottom(ui.auto_id_with("slides_panel_footer"))
        .exact_size(FOOTER_HEIGHT)
        .resizable(false)
        .frame(egui::Frame::NONE.fill(p.panel).inner_margin(egui::Margin {
            left: 0,
            right: 4,
            top: 0,
            bottom: 0,
        }))
        .show_separator_line(true)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let caret_w = 24.0;
                ui.spacing_mut().item_spacing.x = 0.0;
                let add_btn = egui::Button::new(
                    coursecraft_render::icon_text(
                        coursecraft_render::Icon::Plus,
                        crate::tl!("New slide"),
                    )
                    .color(p.accent_text)
                    .size(coursecraft_render::SIZE_BODY),
                )
                .frame(false)
                .min_size(vec2(
                    (ui.available_width() - caret_w).max(1.0),
                    coursecraft_render::CONTROL_COMPACT,
                ));
                if ui.add(add_btn).clicked() {
                    crate::toolbar::add_new_slide(editor);
                }
                let caret = ui
                    .add(
                        egui::Button::new(
                            coursecraft_render::icon(
                                coursecraft_render::Icon::CaretDown,
                                coursecraft_render::ICON_SM,
                            )
                            .color(p.text_secondary),
                        )
                        .frame(false)
                        .min_size(vec2(caret_w, coursecraft_render::CONTROL_COMPACT)),
                    )
                    .on_hover_text(crate::tl!("More slide options"));
                caret.widget_info(|| {
                    let mut info = egui::WidgetInfo::new(egui::Role::Button);
                    info.label = Some(crate::tl!("More slide options").to_owned());
                    info
                });
                egui::Popup::menu(&caret)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        show_new_slide_popup(ui, editor);
                    });
            });
        });

    // 1b. Pinned top header (scene combo with two or more scenes, plus collapse button)
    show_left_panel_header(editor, ui, scene_combo_shown(&editor.session.course));

    // 2. Scrolling thumbnails area
    let out = ScrollArea::vertical()
        .id_salt("slides_panel_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let origin = ui.available_rect_before_wrap();
            show_slides_content(editor, ui, origin);
        });
    editor.ui.slides_scroll_y = out.state.clamped_offset().y;
    editor.ui.slides_content_height = out.content_size.y;
}

/// Pinned top strip of the left navigator panel: shows the scene combo when two or
/// more scenes exist (in slide view) and a right-aligned button to collapse the panel.
fn show_left_panel_header(editor: &mut Editor, ui: &mut Ui, with_scene_combo: bool) {
    let p = coursecraft_render::palette(ui.ctx());
    egui::Panel::top(ui.auto_id_with("slides_panel_header"))
        .exact_size(SCENE_COMBO_HEIGHT)
        .resizable(false)
        .frame(
            egui::Frame::NONE
                .fill(p.panel)
                .inner_margin(egui::Margin::symmetric(
                    coursecraft_render::PANEL_MARGIN as i8,
                    4,
                )),
        )
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if crate::widgets::icon_button(
                    ui,
                    crate::i18n::mirror_icon(coursecraft_render::Icon::CaretLeft),
                    crate::tl!("Collapse Scenes panel"),
                )
                .clicked()
                {
                    crate::dock::set_edge_collapsed(editor, crate::dock::CollapseEdge::Left, true);
                }
                if with_scene_combo {
                    let combo_w = ui.available_width().max(40.0);
                    ui.with_layout(crate::i18n::row_layout(), |ui| {
                        show_scene_combo(editor, ui, combo_w);
                    });
                }
            });
        });
}

/// The scene combo: the scene of the selected slide; choosing one selects its first slide and
/// scrolls the list there. The mouse wheel over it steps to the previous or next scene.
fn show_scene_combo(editor: &mut Editor, ui: &mut Ui, width: f32) {
    let revision = editor.session.revision;
    let nav = editor
        .ui
        .navigator_index
        .snapshot(revision, &editor.session.course);
    let current = scene_of_slide(&editor.session.course, &editor.selection.slide)
        .map(|scene| scene.id.clone());
    let selected_text = nav
        .scenes
        .iter()
        .find(|scene| Some(&scene.id) == current.as_ref())
        .map_or_else(
            || crate::tl!("Scenes").to_string(),
            |scene| scene.title.clone(),
        );
    let mut chosen: Option<String> = None;
    let combo = egui::ComboBox::from_id_salt("scene_combo")
        .selected_text(selected_text)
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            for scene in &nav.scenes {
                let on = Some(&scene.id) == current.as_ref();
                if ui.selectable_label(on, &scene.title).clicked() {
                    chosen = Some(scene.id.clone());
                }
            }
        });
    let resp = combo
        .response
        .on_hover_text(crate::tl!("Scene (the mouse wheel switches scenes)"));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, crate::tl!("Scene")));
    if let Some(id) = chosen {
        editor.select_scene(&id);
    } else if resp.hovered()
        && combo.inner.is_none()
        && !editor.modal_dialog_open()
        && !egui::Popup::is_any_open(ui.ctx())
    {
        let dy = wheel_travel(ui);
        let step = wheel_scene_step(&mut editor.ui.scene_wheel_accum, dy);
        if step != 0 {
            editor.step_scene(step);
        }
    } else {
        editor.ui.scene_wheel_accum = 0.0;
    }
}

/// Draw the slide-flow arrows in the left gutter and the link icons at the end of the title
/// rows. `rects` holds the thumbnail of every slide in the list.
fn draw_slide_flow(
    ui: &mut Ui,
    flow: &crate::slide_flow::SlideFlow,
    rects: &HashMap<&str, Rect>,
    left: f32,
    thumb_h: f32,
    clip: Rect,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let stroke = Stroke::new(1.0, p.text_tertiary);
    let painter = ui.painter().clone();
    for arrow in &flow.arrows {
        let (Some(from), Some(to)) = (rects.get(arrow.from.as_str()), rects.get(arrow.to.as_str()))
        else {
            continue;
        };
        let (y1, y2) = (from.center().y, to.center().y);
        if y1.max(y2) < clip.min.y || y1.min(y2) > clip.max.y {
            continue;
        }
        let x = left + 2.0 + 3.0 * arrow.lane as f32;
        painter.line_segment([pos2(x + 3.0, y1), pos2(x, y1)], stroke);
        painter.line_segment([pos2(x, y1), pos2(x, y2)], stroke);
        painter.line_segment([pos2(x, y2), pos2(x + 3.0, y2)], stroke);
        painter.add(egui::Shape::convex_polygon(
            vec![
                pos2(x + 4.5, y2),
                pos2(x + 1.0, y2 - 2.5),
                pos2(x + 1.0, y2 + 2.5),
            ],
            p.text_tertiary,
            Stroke::NONE,
        ));
    }
    for (id, targets) in &flow.links {
        let Some(thumb) = rects.get(id.as_str()) else {
            continue;
        };
        let size = 14.0;
        let y = thumb.min.y + thumb_h + TITLE_GAP + TITLE_HEIGHT * 0.5;
        if y < clip.min.y - size || y > clip.max.y + size {
            continue;
        }
        let rect = Rect::from_center_size(pos2(thumb.max.x - size * 0.5, y), vec2(size, size));
        let text = targets
            .iter()
            .map(|target| match target {
                crate::slide_flow::FlowLinkTarget::Slide {
                    scene_title,
                    slide_title,
                } => format!("{scene_title} \u{203A} {slide_title}"),
                crate::slide_flow::FlowLinkTarget::Url(url) => url.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let tip = craft_i18n::fmt(crate::tl!("Leads to {target}"), &[("target", &text)]);
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.add(
                egui::Label::new(
                    coursecraft_render::icon(coursecraft_render::Icon::Link, 12.0)
                        .color(p.text_tertiary),
                )
                .sense(Sense::hover()),
            )
            .on_hover_text(tip);
        });
    }
}

/// Vertical mouse-wheel travel this frame, in points (a notch counts as 40).
fn wheel_travel(ui: &Ui) -> f32 {
    ui.input(|i| {
        i.raw
            .events
            .iter()
            .map(|event| match event {
                egui::Event::MouseWheel { unit, delta, .. } => match unit {
                    egui::MouseWheelUnit::Point => delta.y,
                    egui::MouseWheelUnit::Line => delta.y * SCENE_WHEEL_NOTCH,
                    egui::MouseWheelUnit::Page => delta.y * SCENE_WHEEL_NOTCH * 4.0,
                },
                _ => 0.0,
            })
            .sum()
    })
}

/// A master row's thumbnail and title rectangles: a layout is indented under its master and
/// its thumbnail is narrower (16:9 still).
fn master_row_rects(origin: egui::Pos2, size: egui::Vec2, is_layout: bool) -> (Rect, Rect) {
    let (min, width) = if is_layout {
        (
            pos2(origin.x + LAYOUT_INDENT, origin.y),
            (size.x - LAYOUT_INDENT).max(48.0),
        )
    } else {
        (origin, size.x)
    };
    let height = if is_layout {
        (width * 9.0 / 16.0).round()
    } else {
        size.y
    };
    let thumb = Rect::from_min_size(min, vec2(width, height));
    let title = Rect::from_min_size(
        pos2(min.x, thumb.max.y + TITLE_GAP),
        vec2(width, TITLE_HEIGHT),
    );
    (thumb, title)
}

/// The accessible name of a master or layout thumbnail.
fn master_row_label(title: &str, is_layout: bool) -> String {
    if is_layout {
        craft_i18n::fmt(crate::tl!("Layout {title}"), &[("title", title)])
    } else {
        craft_i18n::fmt(crate::tl!("Master {title}"), &[("title", title)])
    }
}

/// The ⋯ menu of a master or layout row in the masters panel.
fn master_options_menu(
    ui: &mut Ui,
    master_id: &str,
    is_layout: bool,
    rename: &mut Option<String>,
    layout_action: &mut Option<(&'static str, String)>,
    delete: &mut Option<String>,
) {
    if ui.button(crate::tl!("Rename")).clicked() {
        *rename = Some(master_id.to_owned());
        ui.close();
    }
    if is_layout {
        if ui.button(crate::tl!("Duplicate layout")).clicked() {
            *layout_action = Some(("master.duplicate_layout", master_id.to_owned()));
            ui.close();
        }
    } else if ui.button(crate::tl!("Insert layout")).clicked() {
        *layout_action = Some(("master.add_layout", master_id.to_owned()));
        ui.close();
    }
    if crate::destructive_action_button(ui, crate::tl!("Delete")).clicked() {
        *delete = Some(master_id.to_owned());
        ui.close();
    }
}

fn paint_centered_truncated_button_text(ui: &Ui, rect: Rect, label: &str, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_owned(),
        FontId::new(
            coursecraft_render::SIZE_BODY,
            egui::FontFamily::Name("ui-bold".into()),
        ),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 16.0).max(20.0));
    let galley = ui.painter().layout_job(job);
    let pos = pos2(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter_at(rect).galley(pos, galley, color);
}

#[allow(clippy::cognitive_complexity)]
fn show_masters_panel(editor: &mut Editor, ui: &mut Ui, _panel_rect: Rect) {
    let p = coursecraft_render::palette(ui.ctx());

    // Footer: add a master.
    egui::Panel::bottom(ui.auto_id_with("masters_panel_footer"))
        .exact_size(FOOTER_HEIGHT)
        .resizable(false)
        .frame(egui::Frame::NONE.fill(p.panel))
        .show_separator_line(true)
        .show(ui, |ui| {
            ui.centered_and_justified(|ui| {
                let add_btn = egui::Button::new(
                    coursecraft_render::icon_text(
                        coursecraft_render::Icon::Plus,
                        crate::tl!("New master"),
                    )
                    .color(p.accent_text)
                    .size(coursecraft_render::SIZE_BODY),
                )
                .frame(false)
                .min_size(vec2(
                    ui.available_width(),
                    coursecraft_render::CONTROL_COMPACT,
                ));
                if ui.add(add_btn).clicked() {
                    editor.create_master();
                }
            });
        });

    let mut select: Option<String> = None;
    let mut rename: Option<String> = None;
    let mut delete: Option<String> = None;
    let mut delete_unused = false;
    let mut layout_action: Option<(&'static str, String)> = None;

    let out = ScrollArea::vertical()
        .id_salt("masters_panel_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let origin = ui.available_rect_before_wrap();
            let mut y = origin.min.y + SCENE_FIRST_TOP_GAP;
            let thumb_w =
                (origin.width() - GUTTER_WIDTH - coursecraft_render::PANEL_MARGIN).max(64.0);
            let thumb_h = (thumb_w * 9.0 / 16.0).round();
            let row_height = thumb_h + TITLE_GAP + TITLE_HEIGHT + ROW_GAP;
            let thumb_x = if crate::i18n::is_rtl() {
                origin.min.x + coursecraft_render::PANEL_MARGIN
            } else {
                origin.min.x + GUTTER_WIDTH
            };

            // A clearly visible way out, pinned at the top of the navigator.
            let close_rect = Rect::from_min_size(
                pos2(origin.min.x + coursecraft_render::PANEL_MARGIN, y),
                vec2(
                    (origin.width() - coursecraft_render::PANEL_MARGIN * 2.0).max(1.0),
                    30.0,
                ),
            );
            let close = ui.interact(
                close_rect,
                ui.scope_id().with("close_master_view"),
                Sense::click(),
            );
            close.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    crate::tl!("Close slide masters"),
                )
            });
            ui.painter().rect_filled(
                close_rect,
                CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                if close.hovered() { p.hover } else { p.input },
            );
            ui.painter().text(
                close_rect.center(),
                Align2::CENTER_CENTER,
                "Close slide masters",
                FontId::new(
                    coursecraft_render::SIZE_BODY,
                    egui::FontFamily::Name("ui-bold".into()),
                ),
                p.accent_text,
            );
            crate::widgets::paint_focus_ring(
                ui,
                close_rect,
                CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                &close,
            );
            let close = crate::widgets::with_pointer(close, true);
            if close.clicked() {
                editor.leave_master_view();
            }
            y += 30.0 + SCENE_TOP_GAP;

            let rtl = crate::i18n::is_rtl();
            let master_text_x = if rtl { thumb_x + thumb_w } else { thumb_x };
            let master_align = crate::i18n::start_align2(egui::Align::TOP);
            ui.painter().text(
                pos2(master_text_x, y),
                master_align,
                crate::tl!("Masters"),
                FontId::new(
                    coursecraft_render::SIZE_CAPTION,
                    egui::FontFamily::Name("ui-bold".into()),
                ),
                p.text_secondary,
            );
            y += SCENE_HEADER_HEIGHT + SCENE_BOTTOM_GAP;

            // Delete every unused, unpreserved master (asks first, with the count).
            let unused_count = unused_master_count(&editor.session.course);
            let unused_rect = Rect::from_min_size(
                pos2(thumb_x, y),
                vec2(
                    (origin.width() - GUTTER_WIDTH - coursecraft_render::PANEL_MARGIN).max(64.0),
                    30.0,
                ),
            );
            let unused_label = craft_i18n::fmt(
                crate::tl!("Delete unused masters ({count})"),
                &[("count", &unused_count.to_string())],
            );
            let unused_resp = ui.interact(
                unused_rect,
                ui.scope_id().with("delete_unused_masters"),
                if unused_count > 0 {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            unused_resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    unused_count > 0,
                    unused_label.clone(),
                )
            });
            ui.painter().rect_filled(
                unused_rect,
                CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                if unused_count == 0 {
                    p.input
                } else if unused_resp.hovered() {
                    p.hover
                } else {
                    p.input
                },
            );
            paint_centered_truncated_button_text(
                ui,
                unused_rect,
                &unused_label,
                if unused_count == 0 {
                    p.text_secondary
                } else {
                    p.accent_text
                },
            );
            if unused_count == 0 {
                unused_resp.on_hover_text(crate::tl!("No unused masters"));
            } else {
                crate::widgets::paint_focus_ring(
                    ui,
                    unused_rect,
                    CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                    &unused_resp,
                );
                if crate::widgets::with_pointer(unused_resp, true).clicked() {
                    delete_unused = true;
                }
            }
            y += 30.0 + SCENE_BOTTOM_GAP;

            let clip_rect = ui.clip_rect();
            let revision = editor.session.revision;
            let master_count = editor.session.course.masters.len();
            if master_count == 0 {
                ui.painter().text(
                    pos2(master_text_x, y),
                    master_align,
                    crate::tl!("No masters yet."),
                    FontId::new(
                        coursecraft_render::SIZE_SMALL,
                        egui::FontFamily::Name("ui".into()),
                    ),
                    p.text_secondary,
                );
                let new_rect = Rect::from_min_size(
                    pos2(thumb_x, y + TITLE_HEIGHT + TITLE_GAP),
                    vec2(thumb_w, 30.0),
                );
                let resp = ui.interact(
                    new_rect,
                    ui.scope_id().with("empty_new_master"),
                    Sense::click(),
                );
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, crate::tl!("New master"))
                });
                ui.painter().rect_filled(
                    new_rect,
                    CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                    if resp.hovered() { p.hover } else { p.input },
                );
                ui.painter().text(
                    new_rect.center(),
                    Align2::CENTER_CENTER,
                    crate::tl!("+ New master"),
                    FontId::new(
                        coursecraft_render::SIZE_BODY,
                        egui::FontFamily::Name("ui-bold".into()),
                    ),
                    p.accent_text,
                );
                crate::widgets::paint_focus_ring(
                    ui,
                    new_rect,
                    CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                    &resp,
                );
                let resp = crate::widgets::with_pointer(resp, true);
                if resp.clicked() {
                    editor.create_master();
                }
                y += row_height;
            }

            let master_rows = master_panel_rows(&editor.session.course);
            for (master_idx, is_layout) in master_rows {
                let Some((master_id, master_title)) = editor
                    .session
                    .course
                    .masters
                    .get(master_idx)
                    .map(|m| (m.id.clone(), m.title.clone()))
                else {
                    continue;
                };
                let (thumb_rect, title_rect) =
                    master_row_rects(pos2(thumb_x, y), vec2(thumb_w, thumb_h), is_layout);
                let row_rect = Rect::from_min_max(thumb_rect.min, title_rect.max);
                let row_height = thumb_rect.height() + TITLE_GAP + TITLE_HEIGHT + ROW_GAP;
                let renaming = editor
                    .ui
                    .master_rename
                    .as_ref()
                    .is_some_and(|state| state.scene == master_id);
                if !row_rect.expand(4.0).intersects(clip_rect) && !renaming {
                    y += row_height;
                    continue;
                }

                let is_selected = editor.selection.slide == master_id;

                if thumb_rect.intersects(clip_rect)
                    && let Some(master) = editor.session.course.masters.get(master_idx)
                {
                    let (thumb_bg, items) = editor.ui.thumbnail_cache.get_or_compose_ctx(
                        ui.ctx(),
                        revision,
                        editor.session.last_changed_slide(),
                        &editor.session.course,
                        master,
                    );
                    let painter = ui.painter_at(thumb_rect);
                    painter.rect_filled(
                        thumb_rect,
                        CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                        thumb_bg,
                    );
                    if let Some(t) =
                        SlideTransform::fit(thumb_rect, editor.session.course.slide_size)
                    {
                        #[cfg(test)]
                        crate::guard_counters::note_thumbnail_paint(&master_id, master);
                        let source = crate::MemoryMediaSource::from_store(&editor.media);
                        paint(
                            &painter,
                            &t,
                            &items,
                            Highlight::default(),
                            Some((&mut editor.media_cache, &source)),
                            Some(&editor.session.course.theme),
                            Some(editor.session.course.slide_background(master)),
                        );
                    }
                }

                let resp = ui.interact(
                    thumb_rect,
                    ui.scope_id().with("master_thumb").with(&master_id),
                    Sense::click(),
                );
                let master_label = master_row_label(&master_title, is_layout);
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::Button,
                        true,
                        is_selected,
                        master_label.clone(),
                    )
                });
                if resp.clicked() {
                    editor.ui.last_active_area = crate::ActiveArea::Navigator;
                    select = Some(master_id.clone());
                }

                let border = if resp.hovered() && !is_selected {
                    p.border_strong
                } else {
                    p.border
                };
                ui.painter().rect_stroke(
                    thumb_rect,
                    CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                    Stroke::new(1.0, border),
                    StrokeKind::Outside,
                );
                if is_selected {
                    ui.painter().rect_stroke(
                        thumb_rect.expand(1.0),
                        CornerRadius::same((coursecraft_render::RADIUS_MD + 2.0) as u8),
                        Stroke::new(2.0, p.accent),
                        StrokeKind::Outside,
                    );
                }

                // Lock mark: a preserved master survives Delete unused masters.
                if editor
                    .session
                    .course
                    .masters
                    .get(master_idx)
                    .is_some_and(|master| master.preserve)
                {
                    let lock_rect = Rect::from_min_size(
                        pos2(thumb_rect.min.x + 4.0, thumb_rect.min.y + 4.0),
                        vec2(24.0, 24.0),
                    );
                    ui.painter().rect_filled(
                        lock_rect,
                        CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                        p.raised,
                    );
                    let lock_font = FontId::new(
                        coursecraft_render::ICON_SM,
                        egui::FontFamily::Name("phosphor".into()),
                    );
                    let lock_galley = ui.painter().layout_no_wrap(
                        coursecraft_render::Icon::Lock.codepoint().to_string(),
                        lock_font,
                        p.text,
                    );
                    ui.painter().galley(
                        pos2(
                            lock_rect.center().x - lock_galley.size().x * 0.5,
                            lock_rect.center().y - lock_galley.size().y * 0.5,
                        ),
                        lock_galley,
                        p.text,
                    );
                    ui.interact(
                        lock_rect,
                        ui.scope_id().with("master_preserved").with(&master_id),
                        Sense::hover(),
                    )
                    .on_hover_text(crate::tl!("Preserved master"));
                }

                // ⋯ menu: Rename and Delete.
                let more_btn_rect = Rect::from_min_size(
                    pos2(thumb_rect.max.x - 24.0 - 4.0, thumb_rect.min.y + 4.0),
                    vec2(24.0, 24.0),
                );
                let more_id = ui.scope_id().with("master_more").with(&master_id);
                let is_menu_open = egui::Popup::is_id_open(ui.ctx(), more_id);
                if resp.hovered() || is_selected || is_menu_open {
                    ui.painter().rect_filled(
                        more_btn_rect,
                        CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                        p.raised,
                    );
                    let more = ui
                        .interact(more_btn_rect, more_id, Sense::click())
                        .on_hover_text(crate::tl!("Master options"));
                    more.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            true,
                            crate::tl!("Master options"),
                        )
                    });
                    let icon_color = if more.hovered() {
                        p.text
                    } else {
                        p.text_secondary
                    };
                    let font_id = FontId::new(
                        coursecraft_render::ICON_SM,
                        egui::FontFamily::Name("phosphor".into()),
                    );
                    let galley = ui.painter().layout_no_wrap(
                        coursecraft_render::Icon::DotsThree.codepoint().to_string(),
                        font_id,
                        icon_color,
                    );
                    ui.painter().galley(
                        pos2(
                            more_btn_rect.center().x - galley.size().x * 0.5,
                            more_btn_rect.center().y - galley.size().y * 0.5,
                        ),
                        galley,
                        icon_color,
                    );
                    egui::Popup::menu(&more).show(|ui| {
                        master_options_menu(
                            ui,
                            &master_id,
                            is_layout,
                            &mut rename,
                            &mut layout_action,
                            &mut delete,
                        );
                    });
                }

                // Title below the thumbnail, or an in-place rename field.
                if renaming {
                    show_master_rename_editor(editor, ui, title_rect);
                } else {
                    let title_color = if is_selected {
                        p.text
                    } else {
                        p.text_secondary
                    };
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        master_title.clone(),
                        FontId::new(
                            coursecraft_render::SIZE_SMALL,
                            egui::FontFamily::Name("ui".into()),
                        ),
                        title_color,
                    );
                    job.wrap =
                        egui::text::TextWrapping::truncate_at_width(title_rect.width().max(16.0));
                    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                    let elided = galley.elided;
                    ui.painter_at(title_rect)
                        .galley(title_rect.left_top(), galley, title_color);
                    if elided {
                        ui.interact(
                            title_rect,
                            ui.scope_id().with("master_title").with(&master_id),
                            Sense::hover(),
                        )
                        .on_hover_text(&master_title);
                    }
                }

                y += row_height;
            }

            let total_height = y - origin.min.y;
            // From the list's own top edge, as in the slides list: see there.
            ui.expand_to_include_rect(Rect::from_min_size(
                origin.min,
                vec2(origin.width(), total_height),
            ));
        });
    editor.ui.slides_scroll_y = out.state.clamped_offset().y;
    editor.ui.slides_content_height = out.content_size.y;

    if let Some(id) = select {
        editor.selection.slide = id;
        editor.selection.layer = None;
        editor.selection.clear_objects();
    }

    if let Some(id) = rename {
        start_master_rename(editor, &id);
    }
    if let Some((command, id)) = layout_action {
        run_layout_command(editor, command, &id);
    }
    if let Some(id) = delete {
        request_master_delete(editor, &id);
    }
    if delete_unused {
        editor.ui.pending_delete_unused_masters = true;
    }
}

/// How a master or layout is named in a closed picker: the title, or `Master › Layout`.
pub(crate) fn master_display_name(course: &Course, id: &str) -> String {
    let Some(master) = course.master(id) else {
        return id.to_owned();
    };
    match course.layout_parent(master) {
        Some(parent) => format!("{} › {}", parent.title, master.title),
        None => master.title.clone(),
    }
}

/// Indent of a layout's thumbnail under its master in the masters panel.
const LAYOUT_INDENT: f32 = 20.0;

/// The masters panel's rows in display order: each top-level master followed by its layouts,
/// as `(index into course.masters, is a layout)`. A master whose layout link is invalid (a
/// missing parent, a deeper chain, a cycle) is a top-level row, so every entry shows once.
pub(crate) fn master_panel_rows(course: &Course) -> Vec<(usize, bool)> {
    let mut rows = Vec::with_capacity(course.masters.len());
    for (idx, master) in course.masters.iter().enumerate() {
        if course.is_layout(&master.id) {
            continue;
        }
        rows.push((idx, false));
        for layout in course.layouts_of(&master.id) {
            if let Some(layout_idx) = course.masters.iter().position(|m| m.id == layout.id) {
                rows.push((layout_idx, true));
            }
        }
    }
    rows
}

/// Insert a layout under master `id` (`master.add_layout`) or copy layout `id`
/// (`master.duplicate_layout`), and select the new layout.
pub(crate) fn run_layout_command(editor: &mut Editor, command: &str, id: &str) {
    let params = if command == "master.duplicate_layout" {
        serde_json::json!({ "layout": id })
    } else {
        serde_json::json!({ "master": id })
    };
    if let Some(result) = editor.run(command, params)
        && let Some(new_id) = result.get("id").and_then(Json::as_str)
    {
        editor.selection.slide = new_id.to_owned();
        editor.selection.layer = None;
        editor.selection.clear_objects();
    }
}

/// The master a layout or master edit acts on: the selected master, or for Insert Layout the
/// top-level master of the selected layout.
pub(crate) fn selected_top_level_master(course: &Course, selected: &str) -> Option<String> {
    let master = course.master(selected)?;
    Some(
        course
            .layout_parent(master)
            .map_or_else(|| master.id.clone(), |parent| parent.id.clone()),
    )
}

pub(crate) fn start_master_rename(editor: &mut Editor, master_id: &str) {
    let title = editor
        .session
        .course
        .master(master_id)
        .map(|master| master.title.clone())
        .unwrap_or_default();
    editor.ui.master_rename = Some(SceneRename {
        scene: master_id.to_owned(),
        buffer: title.clone(),
        original: title,
        just_entered: true,
    });
}

fn show_master_rename_editor(editor: &mut Editor, ui: &mut Ui, rect: Rect) {
    let Some(rename) = editor.ui.master_rename.clone() else {
        return;
    };
    let mut buffer = rename.buffer.clone();
    let edit_id = Id::unique(("master_rename", &rename.scene));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(crate::i18n::column_layout()),
    );
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let mut output = crate::widgets::text_field_show(
        &mut child,
        TextEdit::singleline(&mut buffer)
            .align(egui::Align2::LEFT_CENTER)
            .id(edit_id)
            .font(FontId::new(
                coursecraft_render::SIZE_SMALL,
                egui::FontFamily::Name("ui".into()),
            ))
            .desired_width(rect.width())
            .margin(egui::Margin::same(1)),
    );

    if rename.just_entered {
        output.response.request_focus();
        let chars = buffer.chars().count();
        output
            .state
            .cursor
            .set_char_range(Some(egui::text_selection::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(chars),
            )));
        output.state.store(ui.ctx(), output.response.id);
        if let Some(state) = editor.ui.master_rename.as_mut() {
            state.just_entered = false;
        }
    }
    if let Some(state) = editor.ui.master_rename.as_mut() {
        state.buffer = buffer.clone();
    }
    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
    let lost = output.response.lost_focus();
    if escaped {
        editor.ui.master_rename = None;
    } else if enter || lost {
        let title = buffer.trim().to_owned();
        if !title.is_empty() && title != rename.original {
            editor.run(
                "slide.update",
                serde_json::json!({ "slide": rename.scene, "title": title }),
            );
        }
        editor.ui.master_rename = None;
    }
}

fn start_slide_rename(editor: &mut Editor, slide_id: &str) {
    let title = editor
        .session
        .course
        .slide(slide_id)
        .map(|slide| slide.title.clone())
        .unwrap_or_default();
    editor.ui.course_map.slide_rename = None;
    editor.ui.course_map.slide_rename_edit_rect = None;
    editor.ui.slide_rename = Some(SceneRename {
        scene: slide_id.to_owned(),
        buffer: title.clone(),
        original: title,
        just_entered: true,
    });
}

fn show_slide_rename_editor(editor: &mut Editor, ui: &mut Ui, rect: Rect) {
    let Some(rename) = editor.ui.slide_rename.clone() else {
        return;
    };
    let mut buffer = rename.buffer.clone();
    let edit_id = Id::unique(("slide_rename", &rename.scene));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(crate::i18n::column_layout()),
    );
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let mut output = crate::widgets::text_field_show(
        &mut child,
        TextEdit::singleline(&mut buffer)
            .align(egui::Align2::LEFT_CENTER)
            .id(edit_id)
            .font(FontId::new(
                coursecraft_render::SIZE_SMALL,
                egui::FontFamily::Name("ui".into()),
            ))
            .desired_width(rect.width())
            .margin(egui::Margin::same(1)),
    );

    if rename.just_entered {
        output.response.request_focus();
        let chars = buffer.chars().count();
        output
            .state
            .cursor
            .set_char_range(Some(egui::text_selection::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(chars),
            )));
        output.state.store(ui.ctx(), output.response.id);
        if let Some(state) = editor.ui.slide_rename.as_mut() {
            state.just_entered = false;
        }
    }
    if let Some(state) = editor.ui.slide_rename.as_mut() {
        state.buffer = buffer.clone();
    }
    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
    let lost = output.response.lost_focus();
    if escaped {
        editor.ui.slide_rename = None;
    } else if enter || lost {
        let title = buffer.trim().to_owned();
        if !title.is_empty() && title != rename.original {
            editor.run(
                "slide.update",
                serde_json::json!({ "slide": rename.scene, "title": title }),
            );
        }
        editor.ui.slide_rename = None;
    }
}

/// How many masters `master.delete_unused` would remove, by the shared
/// fixed-point rule ([`Course::unused_master_ids`]).
pub(crate) fn unused_master_count(course: &Course) -> usize {
    course.unused_master_ids().len()
}

/// Slides and templates that use master `master_id` or, when it is a top-level master, one
/// of its layouts (deleting the master deletes its layouts too).
fn slides_using_master(course: &Course, master_id: &str) -> usize {
    let layouts: Vec<&str> = course
        .layouts_of(master_id)
        .map(|layout| layout.id.as_str())
        .collect();
    course
        .slides()
        .chain(course.templates.iter())
        .chain(course.banks.iter().flat_map(|b| b.slides.iter()))
        .filter(|slide| {
            slide
                .master
                .as_deref()
                .is_some_and(|m| m == master_id || layouts.contains(&m))
        })
        .count()
}

pub(crate) fn request_master_delete(editor: &mut Editor, master_id: &str) {
    if slides_using_master(&editor.session.course, master_id) > 0 {
        editor.ui.pending_delete_master = Some(master_id.to_owned());
    } else {
        editor.run("master.delete", serde_json::json!({ "master": master_id }));
    }
}

/// Confirmation dialog before deleting a master that slides still use.
pub fn show_master_delete_dialog(editor: &mut Editor, ctx: &egui::Context) {
    let Some(master_id) = editor.ui.pending_delete_master.clone() else {
        return;
    };
    let Some(master) = editor.session.course.master(&master_id) else {
        editor.ui.pending_delete_master = None;
        return;
    };
    let title = master.title.clone();
    let count = slides_using_master(&editor.session.course, &master_id);
    let mut close = false;
    let mut delete = false;
    let mut open = true;
    Dialog::new(
        crate::tl!("Delete master"),
        egui::Id::unique(("coursecraft_dialog", "Delete master")),
    )
    .open(&mut open)
    .show(ctx, |ui| {
        let slides = crate::i18n::trn_count(count, "{n} slide", "{n} slides");
        ui.label(crate::i18n::translate_with(
            "Delete the master \"{title}\"? {slides} use it and will draw with no master.",
            &[("title", &title), ("slides", &slides)],
        ));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if crate::destructive_action_button(ui, crate::tl!("Delete master")).clicked() {
                delete = true;
            }
            if ui.button(crate::tl!("Cancel")).clicked() {
                close = true;
            }
        });
    });
    if !open {
        close = true;
    }
    if delete {
        editor.run("master.delete", serde_json::json!({ "master": master_id }));
        editor.ui.pending_delete_master = None;
    } else if close {
        editor.ui.pending_delete_master = None;
    }
}

/// Confirmation dialog before deleting every unused, unpreserved master. It
/// lists how many will go; preserved and in-use masters stay.
pub fn show_delete_unused_masters_dialog(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.pending_delete_unused_masters {
        return;
    }
    let count = unused_master_count(&editor.session.course);
    let mut close = false;
    let mut delete = false;
    let mut open = true;
    Dialog::new(
        crate::tl!("Delete unused masters"),
        egui::Id::unique(("coursecraft_dialog", "Delete unused masters")),
    )
    .open(&mut open)
    .show(ctx, |ui| {
        ui.label(crate::i18n::trn_count(
            count,
            "Delete {n} unused master? Masters in use and preserved masters stay.",
            "Delete {n} unused masters? Masters in use and preserved masters stay.",
        ));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if count > 0
                && crate::destructive_action_button(ui, crate::tl!("Delete unused masters"))
                    .clicked()
            {
                delete = true;
            }
            if ui.button(crate::tl!("Cancel")).clicked() {
                close = true;
            }
        });
    });
    if !open {
        close = true;
    }
    if delete {
        editor.run("master.delete_unused", serde_json::json!({}));
        editor.ui.pending_delete_unused_masters = false;
    } else if close {
        editor.ui.pending_delete_unused_masters = false;
    }
}

/// The one layout popup shared by the toolbar caret and the navigator's
/// `+ New slide` caret: six layouts plus saved templates.
pub fn show_new_slide_popup(ui: &mut Ui, editor: &mut Editor) {
    let after = if editor
        .session
        .course
        .slides()
        .any(|s| s.id == editor.selection.slide)
    {
        Some(editor.selection.slide.clone())
    } else {
        None
    };
    let scene = editor
        .session
        .course
        .scenes
        .iter()
        .find(|scene| scene.slides.iter().any(|s| s.id == editor.selection.slide))
        .map(|scene| scene.id.clone())
        .or_else(|| editor.session.course.scenes.first().map(|s| s.id.clone()));

    let mut add: Option<(&'static str, Json)> = None;
    if ui
        .button(crate::tl!("Browse all slides & questions…"))
        .clicked()
    {
        crate::insert_slide_dialog::open(
            editor,
            crate::insert_slide_dialog::InsertSlideFilter::All,
        );
        ui.close();
    }
    ui.separator();
    ui.label(coursecraft_render::small(crate::tl!("Layouts")).strong());
    for (label, layout) in [
        ("Blank", "blank"),
        ("Title", "title"),
        ("Title and content", "title_content"),
        ("Two columns", "two_columns"),
        ("Picture and text", "picture_text"),
        ("Question", "question"),
    ] {
        if ui.button(crate::tl!(label)).clicked() {
            let mut params = serde_json::json!({ "layout": layout });
            if let Some(ref after) = after {
                params["after"] = serde_json::json!(after);
            }
            if let Some(ref scene) = scene {
                params["scene"] = serde_json::json!(scene);
            }
            add = Some(("slide.add_from_layout", params));
            ui.close();
        }
    }

    ui.separator();
    // A submenu, so the pictures do not push the rest of the menu off a small window.
    let mut picked_design = None;
    ui.menu_button(crate::tl!("Slide designs"), |ui| {
        let content = ui.ctx().content_rect();
        let height = (content.height() - 160.0).clamp(160.0, 460.0);
        let columns = if content.width() >= 1050.0 {
            3
        } else if content.width() >= 700.0 {
            2
        } else {
            1
        };
        picked_design = egui::ScrollArea::vertical()
            .id_salt("layout_popup_designs")
            .max_height(height)
            .show(ui, |ui| {
                crate::design_gallery::new_slide_grid(editor, ui, columns)
            })
            .inner;
    });
    if let Some(design) = picked_design {
        let mut params = serde_json::json!({ "layout": design });
        if let Some(ref after) = after {
            params["after"] = serde_json::json!(after);
        }
        if let Some(ref scene) = scene {
            params["scene"] = serde_json::json!(scene);
        }
        add = Some(("slide.add_with_layout", params));
        ui.close();
    }

    let groups = layout_groups(&editor.session.course);
    if !groups.is_empty() {
        ui.separator();
        ui.label(coursecraft_render::small(crate::tl!("Master layouts")).strong());
        if let Some(layout) = show_layout_choices(ui, &groups, None) {
            let mut params = serde_json::json!({ "layout": layout });
            if let Some(ref after) = after {
                params["after"] = serde_json::json!(after);
            }
            if let Some(ref scene) = scene {
                params["scene"] = serde_json::json!(scene);
            }
            add = Some(("slide.add_with_layout", params));
        }
    }

    let library_available = !cfg!(target_arch = "wasm32")
        && editor.file_ops_available
        && editor.library_templates_available;

    if !editor.session.course.templates.is_empty() {
        ui.separator();
        ui.label(coursecraft_render::small(crate::tl!("Your templates")).strong());
        let templates = editor.session.course.templates.clone();
        egui::ScrollArea::vertical()
            .max_height(160.0)
            .id_salt("layout_popup_templates")
            .show(ui, |ui| {
                for template in &templates {
                    ui.horizontal(|ui| {
                        if ui.button(&template.title).clicked() {
                            let mut params = serde_json::json!({ "template": template.id });
                            if let Some(ref after) = after {
                                params["after"] = serde_json::json!(after);
                            }
                            if let Some(ref scene) = scene {
                                params["scene"] = serde_json::json!(scene);
                            }
                            add = Some(("template.add_slide", params));
                            ui.close();
                        }
                        if library_available
                            && crate::quiet_button(
                                ui,
                                crate::tl!("Save to my library"),
                                crate::QuietTone::Accent,
                                true,
                            )
                            .clicked()
                        {
                            editor.pending_requests.push(
                                crate::EditorRequest::SaveTemplateToLibrary {
                                    template_id: template.id.clone(),
                                },
                            );
                            ui.close();
                        }
                        if crate::quiet_button(
                            ui,
                            crate::tl!("Delete"),
                            crate::QuietTone::Danger,
                            true,
                        )
                        .clicked()
                        {
                            add = Some((
                                "template.delete",
                                serde_json::json!({ "template": template.id }),
                            ));
                            ui.close();
                        }
                    });
                }
            });
    }

    if library_available {
        ui.separator();
        ui.label(coursecraft_render::small(crate::tl!("My library")).strong());
        if editor.library_templates.is_empty() {
            ui.label(coursecraft_render::design::caption(crate::tl!(
                "No saved templates yet."
            )));
        } else {
            let library = editor.library_templates.clone();
            egui::ScrollArea::vertical()
                .max_height(160.0)
                .id_salt("layout_popup_library_templates")
                .show(ui, |ui| {
                    for tpl in &library {
                        ui.horizontal(|ui| {
                            if ui.button(&tpl.title).clicked() {
                                editor.pending_requests.push(
                                    crate::EditorRequest::InsertLibraryTemplate {
                                        id: tpl.id.clone(),
                                        scene: scene.clone(),
                                        after: after.clone(),
                                    },
                                );
                                editor.ui.confirm_delete_library_template = None;
                                ui.close();
                            }
                            if editor.ui.confirm_delete_library_template.as_deref()
                                == Some(tpl.id.as_str())
                            {
                                if crate::quiet_button(
                                    ui,
                                    crate::tl!("Confirm"),
                                    crate::QuietTone::Danger,
                                    true,
                                )
                                .clicked()
                                {
                                    editor.pending_requests.push(
                                        crate::EditorRequest::DeleteLibraryTemplate {
                                            id: tpl.id.clone(),
                                        },
                                    );
                                    editor.ui.confirm_delete_library_template = None;
                                    ui.close();
                                }
                                if crate::quiet_button(
                                    ui,
                                    crate::tl!("Cancel"),
                                    crate::QuietTone::Secondary,
                                    true,
                                )
                                .clicked()
                                {
                                    editor.ui.confirm_delete_library_template = None;
                                }
                            } else if crate::quiet_button(
                                ui,
                                crate::tl!("Delete"),
                                crate::QuietTone::Danger,
                                true,
                            )
                            .clicked()
                            {
                                editor.ui.confirm_delete_library_template = Some(tpl.id.clone());
                            }
                        });
                    }
                });
        }
    }

    if let Some((cmd, params)) = add {
        editor.run(cmd, params);
    }
}

pub(crate) struct SlideMenuInput<'a> {
    pub(crate) slide_id: &'a str,
    pub(crate) scene_id: &'a str,
    pub(crate) slide_idx: usize,
    pub(crate) total_in_scene: usize,
    pub(crate) total_slides: usize,
    pub(crate) multi_selected: bool,
    pub(crate) selected_count: usize,
    pub(crate) multi_move: Option<(bool, bool)>,
    pub(crate) can_paste: bool,
    pub(crate) has_question: bool,
    pub(crate) has_master: bool,
    pub(crate) has_hidden_placeholders: bool,
    pub(crate) is_start: bool,
    pub(crate) scenes: &'a [(String, String)],
    pub(crate) banks: &'a [(String, String)],
    pub(crate) layouts: &'a [LayoutGroup],
}

fn show_slide_menu_items(
    ui: &mut Ui,
    input: &SlideMenuInput<'_>,
    action_to_run: &mut Option<(&'static str, Json)>,
    slide_action: &mut Option<SlideMenuAction>,
) {
    let slide_id = input.slide_id;
    let scene_id = input.scene_id;
    let slide_idx = input.slide_idx;
    let total_in_scene = input.total_in_scene;
    let total_slides = input.total_slides;
    let multi_selected = input.multi_selected;
    let selected_count = input.selected_count;
    let multi_move = input.multi_move;
    let can_paste = input.can_paste;
    let has_question = input.has_question;
    let has_master = input.has_master;
    let is_start = input.is_start;
    let scenes = input.scenes;
    let banks = input.banks;
    let layouts = input.layouts;

    if crate::menu::menu_button(
        ui,
        crate::tl!("New slide after"),
        crate::shortcuts::shortcut_for_command("slide.add"),
        true,
        None,
    )
    .clicked()
    {
        *action_to_run = Some((
            "slide.add",
            serde_json::json!({
                "scene": scene_id,
                "after": slide_id,
                "title": format!("Slide {}", total_slides.saturating_add(1)),
            }),
        ));
        ui.close();
    }
    if !layouts.is_empty() {
        ui.menu_button(crate::tl!("New slide with layout"), |ui| {
            if let Some(params) = show_layout_choices(ui, layouts, None)
                .map(|layout| new_slide_with_layout_params(&layout, slide_id, scene_id))
            {
                *action_to_run = Some(("slide.add_with_layout", params));
            }
        });
    }
    if ui.button(crate::tl!("New scene")).clicked() {
        *slide_action = Some(SlideMenuAction::NewScene);
        ui.close();
    }
    let duplicate_label = if multi_selected {
        "Duplicate slides"
    } else {
        "Duplicate slide"
    };
    if ui.button(duplicate_label).clicked() {
        if multi_selected {
            *slide_action = Some(SlideMenuAction::DuplicateSelected);
        } else {
            *action_to_run = Some(("slide.duplicate", serde_json::json!({ "slide": slide_id })));
        }
        ui.close();
    }
    if crate::menu::menu_button(
        ui,
        crate::tl!("Rename"),
        Some(crate::shortcuts::shortcut_for_action(
            crate::shortcuts::ShortcutAction::RenameSlide,
        )),
        true,
        None,
    )
    .clicked()
    {
        *slide_action = Some(SlideMenuAction::Rename(slide_id.to_owned()));
        ui.close();
    }
    if ui
        .add_enabled(has_master, egui::Button::new(crate::tl!("Reset slide")))
        .on_disabled_hover_text(crate::tl!("This slide has no master"))
        .clicked()
    {
        *action_to_run = Some((
            "slide.reset_to_master",
            serde_json::json!({ "slide": slide_id }),
        ));
        ui.close();
    }
    if input.has_hidden_placeholders && ui.button(crate::tl!("Restore placeholders")).clicked() {
        *action_to_run = Some((
            "slide.restore_placeholders",
            serde_json::json!({"slide":slide_id}),
        ));
        ui.close();
    }
    if layouts.is_empty() {
        ui.add_enabled(false, egui::Button::new(crate::tl!("Apply layout")))
            .on_disabled_hover_text(crate::tl!("This course has no masters"));
    } else {
        ui.menu_button(
            crate::tl!("Apply layout"),
            |ui| match show_apply_layout_choices(ui, layouts, None) {
                Some(ApplyLayoutPick::Layout(layout)) => {
                    *slide_action = Some(SlideMenuAction::ApplyLayout {
                        slide: slide_id.to_owned(),
                        layout,
                    });
                }
                Some(ApplyLayoutPick::AddStandardLayouts(master)) => {
                    *action_to_run = Some((
                        "master.add_standard_layouts",
                        serde_json::json!({ "master": master }),
                    ));
                }
                None => {}
            },
        );
    }
    if ui
        .add_enabled(
            !is_start,
            egui::Button::new(crate::tl!("Set as start slide")),
        )
        .on_disabled_hover_text(crate::tl!(
            "This slide is already the start slide of its scene"
        ))
        .clicked()
    {
        *action_to_run = Some((
            "scene.update",
            serde_json::json!({ "scene": scene_id, "start_slide": slide_id }),
        ));
        ui.close();
    }
    ui.separator();

    let can_cut = if multi_selected {
        total_slides > selected_count
    } else {
        total_slides > 1
    };
    if crate::menu::menu_button(
        ui,
        crate::tl!("Cut"),
        Some(crate::shortcuts::shortcut_for_action(
            crate::shortcuts::ShortcutAction::Cut,
        )),
        can_cut,
        Some(crate::tl!("A course needs at least one slide")),
    )
    .clicked()
    {
        *slide_action = Some(SlideMenuAction::Cut(slide_id.to_owned()));
        ui.close();
    }
    if crate::menu::menu_button(
        ui,
        crate::tl!("Copy"),
        Some(crate::shortcuts::shortcut_for_action(
            crate::shortcuts::ShortcutAction::Copy,
        )),
        true,
        None,
    )
    .clicked()
    {
        *slide_action = Some(SlideMenuAction::Copy(slide_id.to_owned()));
        ui.close();
    }
    if crate::menu::menu_button(
        ui,
        crate::tl!("Paste"),
        Some(crate::shortcuts::shortcut_for_action(
            crate::shortcuts::ShortcutAction::Paste,
        )),
        can_paste,
        Some(crate::tl!("Nothing copied yet")),
    )
    .clicked()
    {
        *slide_action = Some(SlideMenuAction::Paste);
        ui.close();
    }
    ui.separator();

    let can_up = multi_move.map_or(slide_idx > 0, |(up, _)| up);
    if ui
        .add_enabled(can_up, egui::Button::new(crate::tl!("Move up")))
        .on_disabled_hover_text(crate::tl!("Slide is already at the top of this scene"))
        .clicked()
    {
        if multi_move.is_some() {
            *slide_action = Some(SlideMenuAction::MoveSelected { up: true });
        } else {
            *action_to_run = Some((
                "slide.move",
                serde_json::json!({
                    "slide": slide_id,
                    "scene": scene_id,
                    "index": slide_idx.saturating_sub(1),
                }),
            ));
        }
        ui.close();
    }
    let can_down = multi_move.map_or(slide_idx.saturating_add(1) < total_in_scene, |(_, down)| {
        down
    });
    if ui
        .add_enabled(can_down, egui::Button::new(crate::tl!("Move down")))
        .on_disabled_hover_text(crate::tl!("Slide is already at the bottom of this scene"))
        .clicked()
    {
        if multi_move.is_some() {
            *slide_action = Some(SlideMenuAction::MoveSelected { up: false });
        } else {
            *action_to_run = Some((
                "slide.move",
                serde_json::json!({
                    "slide": slide_id,
                    "scene": scene_id,
                    "index": slide_idx.saturating_add(1),
                }),
            ));
        }
        ui.close();
    }
    let other_scenes: Vec<&(String, String)> =
        scenes.iter().filter(|(id, _)| id != scene_id).collect();
    ui.add_enabled_ui(!other_scenes.is_empty(), |ui| {
        ui.menu_button(crate::tl!("Move to Scene"), |ui| {
            for (target_id, title) in &other_scenes {
                if ui.button(title).clicked() {
                    *slide_action = Some(SlideMenuAction::MoveToScene {
                        slide: slide_id.to_owned(),
                        scene: target_id.clone(),
                    });
                    ui.close();
                }
            }
        });
    })
    .response
    .on_disabled_hover_text(crate::tl!("Add another scene first"));
    ui.separator();

    if ui.button(crate::tl!("Save as template")).clicked() {
        *action_to_run = Some(("template.save", serde_json::json!({ "slide": slide_id })));
        ui.close();
    }
    crate::menu::render_save_picture_submenu(
        ui,
        crate::tl!("Save Slide as Picture"),
        true,
        None,
        |scale| {
            let scale_x10 = (scale * 10.0).round() as u8;
            *slide_action = Some(SlideMenuAction::SaveAsPicture {
                slide: slide_id.to_owned(),
                scale_x10,
            });
        },
    );
    // Only a question slide can move into a bank.
    if has_question && !banks.is_empty() {
        ui.menu_button(crate::tl!("Move to bank ▸"), |ui| {
            for (bank_id, title) in banks {
                if ui.button(title).clicked() {
                    *action_to_run = Some((
                        "bank.move_slide",
                        serde_json::json!({ "slide": slide_id, "bank": bank_id }),
                    ));
                    ui.close();
                }
            }
        });
    }
    ui.separator();

    ui.menu_button(crate::tl!("Preview"), |ui| {
        if ui.button(crate::tl!("This slide")).clicked() {
            *slide_action = Some(SlideMenuAction::PreviewSlide(slide_id.to_owned()));
            ui.close();
        }
        if ui.button(crate::tl!("This scene")).clicked() {
            *slide_action = Some(SlideMenuAction::PreviewScene(scene_id.to_owned()));
            ui.close();
        }
        if multi_selected
            && selected_count >= 2
            && ui.button(crate::tl!("Selected slides")).clicked()
        {
            *slide_action = Some(SlideMenuAction::PreviewSelected);
            ui.close();
        }
        if ui.button(crate::tl!("Entire course")).clicked() {
            *slide_action = Some(SlideMenuAction::PreviewCourse);
            ui.close();
        }
    });
    ui.separator();

    let can_delete = if multi_selected {
        total_slides > selected_count
    } else {
        total_slides > 1
    };
    if crate::quiet_button_enabled(
        ui,
        crate::tl!("Delete"),
        crate::QuietTone::Danger,
        can_delete,
        crate::tl!("A course needs at least one slide"),
    )
    .clicked()
    {
        if multi_selected {
            *slide_action = Some(SlideMenuAction::DeleteSelected);
        } else {
            *action_to_run = Some((
                "slide.delete",
                serde_json::json!({
                    "slide": slide_id,
                }),
            ));
        }
        ui.close();
    }
}

fn move_selected_slides_to_scene(editor: &mut Editor, target_scene_id: &str) {
    let Some(target_len) = editor
        .session
        .course
        .scenes
        .iter()
        .find(|sc| sc.id == target_scene_id)
        .map(|sc| sc.slides.len())
    else {
        return;
    };
    let selected = editor.selected_slides_in_order();
    let steps: Vec<(String, Json)> = selected
        .into_iter()
        .filter(|sid| {
            editor
                .session
                .course
                .scenes
                .iter()
                .find(|sc| sc.slides.iter().any(|s| s.id == *sid))
                .is_some_and(|sc| sc.id != target_scene_id)
        })
        .enumerate()
        .map(|(offset, sid)| {
            (
                "slide.move".to_owned(),
                serde_json::json!({
                    "slide": sid,
                    "scene": target_scene_id,
                    "index": target_len.saturating_add(offset),
                }),
            )
        })
        .collect();
    match steps.as_slice() {
        [] => {}
        [(_, params)] => {
            editor.run("slide.move", params.clone());
        }
        _ => {
            editor.run_batch(&steps);
        }
    }
}

pub(crate) fn apply_slide_menu_action(editor: &mut Editor, action: SlideMenuAction) {
    editor.ui.last_active_area = crate::ActiveArea::Navigator;
    match action {
        SlideMenuAction::Copy(id) => {
            select_slide_for_menu(editor, id);
            crate::clipboard::copy(editor);
        }
        SlideMenuAction::Cut(id) => {
            select_slide_for_menu(editor, id);
            crate::clipboard::cut(editor);
        }
        SlideMenuAction::DuplicateSelected => editor.duplicate_selected_slides(),
        SlideMenuAction::ApplyLayout { slide, layout } => {
            // The menu acts on the whole selection when the slide is part of it.
            select_slide_for_menu(editor, slide);
            apply_layout(editor, &layout);
        }
        SlideMenuAction::MoveSelected { up } => editor.move_selected_slides(up),
        SlideMenuAction::MoveToScene { slide, scene } => {
            select_slide_for_menu(editor, slide);
            move_selected_slides_to_scene(editor, &scene);
        }
        SlideMenuAction::NewScene => crate::toolbar::add_new_scene(editor),
        SlideMenuAction::PreviewSlide(id) => {
            editor.flush_pending_edits();
            editor.open_preview_at(Some(&id));
            editor.request(crate::EditorRequest::Preview { slide: id });
        }
        SlideMenuAction::PreviewScene(scene_id) => {
            let scene_first: String = editor
                .session
                .course
                .scenes
                .iter()
                .find(|sc| sc.id == scene_id)
                .and_then(|sc| sc.slides.first())
                .map(|slide| slide.id.clone())
                .unwrap_or_default();
            editor.flush_pending_edits();
            if let Some(start) = editor.open_preview_scene(&scene_first) {
                editor.request(crate::EditorRequest::Preview { slide: start });
            }
        }
        SlideMenuAction::PreviewSelected => {
            editor.flush_pending_edits();
            let slide = editor.selection.slide.clone();
            editor.open_preview_selected();
            editor.request(crate::EditorRequest::Preview { slide });
        }
        SlideMenuAction::PreviewCourse => {
            editor.flush_pending_edits();
            editor.open_preview_at(None);
            editor.request(crate::EditorRequest::Preview {
                slide: String::new(),
            });
        }
        SlideMenuAction::SaveAsPicture { slide, scale_x10 } => {
            crate::menu::save_slide_as_picture(editor, &slide, f32::from(scale_x10) / 10.0);
        }
        SlideMenuAction::Paste => crate::clipboard::paste_private(editor),
        SlideMenuAction::Rename(id) => start_slide_rename(editor, &id),
        SlideMenuAction::DeleteSelected => editor.delete_selected_slides(),
    }
}

/// Draw the full slide context menu for `slide_id` and dispatch any chosen action.
pub(crate) fn show_slide_context_menu_for_id(
    editor: &mut Editor,
    ui: &mut Ui,
    slide_id: &str,
    in_course_map: bool,
) {
    let course = &editor.session.course;
    let Some((slide_idx, scene, slide)) = course.scenes.iter().find_map(|sc| {
        sc.slides
            .iter()
            .enumerate()
            .find(|(_, sl)| sl.id == slide_id)
            .map(|(li, sl)| (li, sc, sl))
    }) else {
        return;
    };
    let scene_id = scene.id.clone();
    let total_in_scene = scene.slides.len();
    let total_slides = course.slides().count();
    let has_question = slide.question.is_some();
    let has_master = slide.master.is_some();
    let is_start = slide_is_scene_start(course, slide_id);
    let scenes: Vec<(String, String)> = course
        .scenes
        .iter()
        .map(|sc| (sc.id.clone(), sc.title.clone()))
        .collect();
    let banks: Vec<(String, String)> = course
        .banks
        .iter()
        .map(|b| (b.id.clone(), b.title.clone()))
        .collect();
    let layouts = layout_groups(course);
    let can_paste = editor.ui.clipboard.is_some();
    let multi_selected =
        !editor.selection.also_slides.is_empty() && editor.selection.is_slide_selected(slide_id);
    let selected_count = editor.selection.slide_ids().len();
    let multi_move = multi_selected.then(|| {
        let selected = editor.selected_slides_in_order();
        (
            !plan_slide_moves(course, &selected, true).is_empty(),
            !plan_slide_moves(course, &selected, false).is_empty(),
        )
    });

    let mut action_to_run: Option<(&'static str, Json)> = None;
    let mut slide_action: Option<SlideMenuAction> = None;
    let input = SlideMenuInput {
        slide_id,
        scene_id: &scene_id,
        slide_idx,
        total_in_scene,
        total_slides,
        multi_selected,
        selected_count,
        multi_move,
        can_paste,
        has_question,
        has_master,
        has_hidden_placeholders: !slide.hidden_placeholders.is_empty(),
        is_start,
        scenes: &scenes,
        banks: &banks,
        layouts: &layouts,
    };
    show_slide_menu_items(ui, &input, &mut action_to_run, &mut slide_action);
    if let Some((cmd, params)) = action_to_run {
        editor.run(cmd, params);
    }
    if let Some(action) = slide_action {
        match action {
            SlideMenuAction::Rename(id) if in_course_map => {
                crate::course_map::start_map_slide_rename(editor, &id);
            }
            other => apply_slide_menu_action(editor, other),
        }
    }
}

/// Insertion point for a pointer y across every laid-out slide row.
fn slide_drop_target(
    rows: &[(String, String, usize, Rect)],
    pointer_y: f32,
) -> Option<(String, usize)> {
    for (scene, _slide, index, rect) in rows {
        if pointer_y < rect.center().y {
            return Some((scene.clone(), *index));
        }
    }
    rows.last()
        .map(|(scene, _slide, index, _rect)| (scene.clone(), index.saturating_add(1)))
}

/// y of the 2 px drop line for an insertion point, or `None` when the scene has no rows.
fn slide_drop_line_y(
    rows: &[(String, String, usize, Rect)],
    scene: &str,
    index: usize,
) -> Option<f32> {
    if let Some((_, _, _, rect)) = rows
        .iter()
        .find(|(row_scene, _slide, row_index, _rect)| row_scene == scene && *row_index == index)
    {
        return Some(rect.min.y - ROW_GAP * 0.5);
    }
    rows.iter()
        .rev()
        .find(|(row_scene, _slide, _index, _rect)| row_scene == scene)
        .map(|(_, _slide, _index, rect)| rect.max.y + TITLE_GAP + TITLE_HEIGHT + ROW_GAP * 0.5)
}

/// Update, draw and finish a slide-thumbnail drag.
fn handle_slide_drag(
    editor: &mut Editor,
    ui: &mut Ui,
    rows: &[(String, String, usize, Rect)],
    panel_rect: Rect,
) {
    let Some(mut drag) = editor.ui.slide_drag.take() else {
        return;
    };
    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
    let pointer_down = ui.input(|i| i.pointer.primary_down());

    if pointer_down {
        if let Some(pos) = pointer_pos {
            if (pos.y - drag.start_pointer_y).abs() >= 4.0 {
                drag.moved = true;
            }
            if drag.moved
                && let Some((scene, index)) = slide_drop_target(rows, pos.y)
            {
                drag.target_scene = scene;
                drag.target_index = index;
            }
        }
        if drag.moved {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if drag.moved
            && let Some(y) = slide_drop_line_y(rows, &drag.target_scene, drag.target_index)
        {
            let p = coursecraft_render::palette(ui.ctx());
            ui.painter().line_segment(
                [
                    pos2(panel_rect.min.x + GUTTER_WIDTH, y),
                    pos2(panel_rect.max.x - coursecraft_render::PANEL_MARGIN, y),
                ],
                Stroke::new(2.0, p.accent),
            );
        }
        editor.ui.slide_drag = Some(drag);
    } else if drag.moved {
        let mut index = drag.target_index;
        if drag.source_scene == drag.target_scene && drag.source_index < index {
            index = index.saturating_sub(1);
        }
        if drag.source_scene != drag.target_scene || index != drag.source_index {
            editor.run(
                "slide.move",
                serde_json::json!({
                    "slide": drag.slide_id,
                    "scene": drag.target_scene,
                    "index": index,
                }),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn show_scene_header_menu(
    ui: &mut Ui,
    scene_id: &str,
    can_delete: bool,
    next_title: &str,
    action_to_run: &mut Option<(&'static str, Json)>,
    scene_to_rename: &mut Option<String>,
    scene_to_delete: &mut Option<String>,
) {
    if ui.button(crate::tl!("Rename")).clicked() {
        *scene_to_rename = Some(scene_id.to_owned());
        ui.close();
    }
    if crate::menu::menu_button(
        ui,
        crate::tl!("New slide"),
        crate::shortcuts::shortcut_for_command("slide.add"),
        true,
        None,
    )
    .clicked()
    {
        *action_to_run = Some((
            "slide.add",
            serde_json::json!({
                "scene": scene_id,
                "title": next_title,
            }),
        ));
        ui.close();
    }
    if crate::quiet_button_enabled(
        ui,
        crate::tl!("Delete scene"),
        crate::QuietTone::Danger,
        can_delete,
        crate::tl!("A course needs at least one scene"),
    )
    .clicked()
    {
        *scene_to_delete = Some(scene_id.to_owned());
        ui.close();
    }
}

fn show_slides_empty_area(editor: &mut Editor, ui: &mut Ui, panel_rect: Rect, content_height: f32) {
    let empty_top = panel_rect.min.y + content_height;
    if empty_top >= panel_rect.max.y {
        return;
    }
    let empty_rect = Rect::from_min_max(pos2(panel_rect.min.x, empty_top), panel_rect.max);
    let empty_response = ui.interact(
        empty_rect,
        ui.scope_id().with("slides_empty_area"),
        Sense::click(),
    );
    empty_response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Label, true, crate::tl!("Slides panel"))
    });
    empty_response.context_menu(|ui| show_slides_empty_menu(editor, ui));
}

fn show_slides_empty_menu(editor: &mut Editor, ui: &mut Ui) {
    if ui.button(crate::tl!("New slide")).clicked() {
        crate::toolbar::add_new_slide(editor);
        ui.close();
    }
    if ui.button(crate::tl!("New scene")).clicked() {
        crate::toolbar::add_new_scene(editor);
        ui.close();
    }
    let can_paste = editor.ui.clipboard.is_some();
    if crate::menu::menu_button(
        ui,
        crate::tl!("Paste"),
        Some(crate::shortcuts::shortcut_for_action(
            crate::shortcuts::ShortcutAction::Paste,
        )),
        can_paste,
        Some(crate::tl!("Nothing copied yet")),
    )
    .clicked()
    {
        crate::clipboard::paste_private(editor);
        ui.close();
    }
}

#[allow(clippy::cognitive_complexity)]
fn show_slides_content(editor: &mut Editor, ui: &mut Ui, panel_rect: Rect) {
    let mut selected_rect: Option<Rect> = None;
    // The slide to keep in view: the moving end of a Shift+arrow range, else the primary.
    let scroll_target = editor
        .ui
        .slides_cursor
        .clone()
        .filter(|id| editor.selection.is_slide_selected(id))
        .unwrap_or_else(|| editor.selection.slide.clone());
    // With several slides selected: can Move up and Move down shift any of them?
    let multi_move_all = (!editor.selection.also_slides.is_empty()).then(|| {
        let selected = editor.selected_slides_in_order();
        (
            !plan_slide_moves(&editor.session.course, &selected, true).is_empty(),
            !plan_slide_moves(&editor.session.course, &selected, false).is_empty(),
        )
    });
    let mut action_to_run: Option<(&'static str, Json)> = None;
    let mut slide_action: Option<SlideMenuAction> = None;
    let mut slide_to_select: Option<SlideClick> = None;
    let mut slide_to_pin: Option<String> = None;
    let mut slide_to_rename: Option<String> = None;
    let mut scene_to_rename: Option<String> = None;
    let mut scene_to_delete: Option<String> = None;
    let mut bank_to_rename: Option<String> = None;
    // Every slide row laid out this frame when a slide drag is active.
    let dragging_slide = editor.ui.slide_drag.is_some();
    let mut slide_rows: Vec<(String, String, usize, Rect)> = Vec::new();
    // Slide-flow arrows: the thumbnail of every slide, when the arrows are on.
    let flow_on = editor.ui.prefs.flow_arrows;
    let mut flow_rects: HashMap<&str, Rect> = HashMap::new();

    let p = coursecraft_render::palette(ui.ctx());
    let mode = coursecraft_render::theme_mode(ui.ctx());
    let clip_rect = ui.clip_rect();
    let rtl = crate::i18n::is_rtl();
    let thumb_w = (panel_rect.width() - GUTTER_WIDTH - coursecraft_render::PANEL_MARGIN).max(64.0);
    let thumb_h = (thumb_w * 9.0 / 16.0).round();
    let row_height = thumb_h + TITLE_GAP + TITLE_HEIGHT + ROW_GAP;
    let thumb_x = if rtl {
        panel_rect.min.x + coursecraft_render::PANEL_MARGIN
    } else {
        panel_rect.min.x + GUTTER_WIDTH
    };

    let revision = editor.session.revision;
    let nav = editor
        .ui
        .navigator_index
        .snapshot(revision, &editor.session.course);
    let total_course_slides = nav.total_course_slides;
    let scene_count = nav.scenes.len();
    let mut current_y = panel_rect.min.y;
    let mut global_slide_idx: usize = 0;

    for (scene_idx, scene) in nav.scenes.iter().enumerate() {
        if scene_idx == 0 {
            current_y += SCENE_FIRST_TOP_GAP;
        } else {
            current_y += SCENE_TOP_GAP;
        }

        // Scene caption header: double-click renames, right-click gives rename/delete.
        let header_rect =
            Rect::from_min_size(pos2(thumb_x, current_y), vec2(thumb_w, SCENE_HEADER_HEIGHT));
        let renaming = editor
            .ui
            .scene_rename
            .as_ref()
            .is_some_and(|rename| rename.scene == scene.id);
        if header_rect.expand(4.0).intersects(clip_rect) || renaming {
            let header_id = ui.scope_id().with("scene_header").with(&scene.id);
            let header_resp = ui.interact(header_rect, header_id, Sense::click());
            let scene_label =
                craft_i18n::fmt(crate::tl!("Scene {title}"), &[("title", &scene.title)]);
            header_resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Label, true, scene_label.clone())
            });
            let header_resp = crate::widgets::with_pointer(header_resp, !renaming);
            if header_resp.double_clicked() {
                scene_to_rename = Some(scene.id.clone());
            }
            header_resp.context_menu(|ui| {
                show_scene_header_menu(
                    ui,
                    &scene.id,
                    scene_count > 1,
                    &crate::toolbar::next_slide_title(&editor.session.course),
                    &mut action_to_run,
                    &mut scene_to_rename,
                    &mut scene_to_delete,
                );
            });

            if renaming {
                show_scene_rename_editor(editor, ui, header_rect);
            } else {
                let painter = ui.painter_at(header_rect);
                let header_hovered = header_resp.hovered();
                let header_pressed = header_resp.is_pointer_button_down_on();
                let header_radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
                if header_pressed {
                    painter.rect_filled(header_rect, header_radius, p.pressed);
                } else if header_hovered {
                    painter.rect_filled(header_rect, header_radius, p.hover);
                }
                let title_color = if header_hovered || header_pressed {
                    p.text
                } else {
                    p.text_secondary
                };
                // One line, ending in "…" before the + so a long title never
                // runs under it.
                let mut job = egui::text::LayoutJob::simple_singleline(
                    scene.title.clone(),
                    FontId::new(
                        coursecraft_render::SIZE_CAPTION,
                        egui::FontFamily::Name("ui-bold".into()),
                    ),
                    title_color,
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(
                    (header_rect.width() - 28.0).max(16.0),
                );
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                let elided = galley.elided;
                let title_x = if rtl {
                    header_rect.max.x - galley.size().x
                } else {
                    header_rect.min.x
                };
                let title_pos = pos2(title_x, header_rect.center().y - galley.size().y * 0.5);
                painter.galley(title_pos, galley, title_color);
                crate::widgets::paint_focus_ring(ui, header_rect, header_radius, &header_resp);
                if elided {
                    header_resp.on_hover_text(&scene.title);
                }
                // "+" at the reading end of the header: a new slide at the end of this
                // scene, so a slide never has to be made elsewhere and dragged in.
                let add_size = vec2(26.0, 26.0);
                let add_cx = if rtl {
                    header_rect.min.x + add_size.x * 0.5
                } else {
                    header_rect.max.x - add_size.x * 0.5
                };
                let add_rect =
                    Rect::from_center_size(pos2(add_cx, header_rect.center().y), add_size);
                let add_tooltip = craft_i18n::fmt(
                    crate::tl!("New slide in {scene}"),
                    &[("scene", scene.title.as_str())],
                );
                // A child ui, not `scope_builder`: the scope would move this list's cursor
                // down to the header, and the list's height (reserved from the cursor
                // below) would then change with which scene header is on screen, so the
                // scroll bar grew and shrank and the list jumped while scrolling.
                let mut add_ui = ui.new_child(egui::UiBuilder::new().max_rect(add_rect));
                let add_resp = crate::widgets::icon_button(
                    &mut add_ui,
                    coursecraft_render::Icon::Plus,
                    &add_tooltip,
                );
                if add_resp.clicked() && !editor.ui.master_view {
                    action_to_run = Some((
                        "slide.add",
                        serde_json::json!({
                            "scene": scene.id,
                            "title": crate::toolbar::next_slide_title(&editor.session.course),
                        }),
                    ));
                }
            }
        }
        current_y += SCENE_HEADER_HEIGHT + SCENE_BOTTOM_GAP;

        let total_in_scene = scene.slides.len();
        for (slide_idx, slide) in scene.slides.iter().enumerate() {
            global_slide_idx += 1;
            let thumb_rect = Rect::from_min_size(pos2(thumb_x, current_y), vec2(thumb_w, thumb_h));
            let title_rect = Rect::from_min_size(
                pos2(thumb_x, thumb_rect.max.y + TITLE_GAP),
                vec2(thumb_w, TITLE_HEIGHT),
            );
            let row_rect = Rect::from_min_max(
                pos2(panel_rect.min.x, thumb_rect.min.y),
                pos2(thumb_rect.max.x, title_rect.max.y),
            );
            if scroll_target == slide.id {
                // The first slide of a scene brings its header into view too.
                let lift = if slide_idx == 0 {
                    SCENE_HEADER_HEIGHT + SCENE_BOTTOM_GAP
                } else {
                    0.0
                };
                selected_rect = Some(Rect::from_min_size(
                    thumb_rect.min - vec2(0.0, lift),
                    vec2(thumb_w, thumb_h + TITLE_GAP + TITLE_HEIGHT + lift),
                ));
            }
            if flow_on {
                flow_rects.insert(slide.id.as_str(), thumb_rect);
            }
            if dragging_slide {
                slide_rows.push((scene.id.clone(), slide.id.clone(), slide_idx, thumb_rect));
            }

            let visible = row_rect.expand(4.0).intersects(clip_rect);
            let renaming = editor
                .ui
                .slide_rename
                .as_ref()
                .is_some_and(|state| state.scene == slide.id);
            if !visible && !renaming {
                current_y += row_height;
                continue;
            }

            let is_selected = editor.selection.is_slide_selected(&slide.id);

            // Gutter with slide number (vertically centred on the thumbnail)
            let (num_pos, num_align) = if rtl {
                (
                    pos2(thumb_rect.max.x + GUTTER_WIDTH * 0.5, thumb_rect.center().y),
                    Align2::CENTER_CENTER,
                )
            } else {
                (
                    pos2(panel_rect.min.x + GUTTER_WIDTH - 4.0, thumb_rect.center().y),
                    Align2::RIGHT_CENTER,
                )
            };
            let num_painter = ui.painter();
            if is_selected {
                num_painter.text(
                    num_pos,
                    num_align,
                    global_slide_idx.to_string(),
                    FontId::new(
                        coursecraft_render::SIZE_SMALL,
                        egui::FontFamily::Name("ui-bold".into()),
                    ),
                    p.accent_text,
                );
            } else {
                num_painter.text(
                    num_pos,
                    num_align,
                    global_slide_idx.to_string(),
                    FontId::new(
                        coursecraft_render::SIZE_SMALL,
                        egui::FontFamily::Name("ui".into()),
                    ),
                    p.text_tertiary,
                );
            }

            // Thumbnail background & items (composed only when visible in viewport)
            if thumb_rect.intersects(clip_rect)
                && let Some(slide_ref) = editor
                    .session
                    .course
                    .scenes
                    .get(scene_idx)
                    .and_then(|sc| sc.slides.get(slide_idx))
            {
                let (thumb_bg, items) = editor.ui.thumbnail_cache.get_or_compose_ctx(
                    ui.ctx(),
                    revision,
                    editor.session.last_changed_slide(),
                    &editor.session.course,
                    slide_ref,
                );
                let painter = ui.painter_at(thumb_rect);
                painter.rect_filled(
                    thumb_rect,
                    CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                    thumb_bg,
                );
                if let Some(t) = SlideTransform::fit(thumb_rect, editor.session.course.slide_size) {
                    #[cfg(test)]
                    crate::guard_counters::note_thumbnail_paint(&slide.id, slide_ref);
                    let source = crate::MemoryMediaSource::from_store(&editor.media);
                    paint(
                        &painter,
                        &t,
                        &items,
                        Highlight::default(),
                        Some((&mut editor.media_cache, &source)),
                        Some(&editor.session.course.theme),
                        Some(editor.session.course.slide_background(slide_ref)),
                    );
                }
            }

            let visible_thumb = thumb_rect.intersect(clip_rect);
            if visible_thumb.is_positive() {
                crate::content_region::mark_content_region(ui.ctx(), ui.layer_id(), visible_thumb);
            }

            // Thumbnail click, drag and context menu interaction
            let thumb_response =
                ui.interact(thumb_rect, ui.scope_id().with(&slide.id), Sense::click());
            let slide_label =
                craft_i18n::fmt(crate::tl!("Slide {title}"), &[("title", &slide.title)]);
            thumb_response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::Button,
                    true,
                    is_selected,
                    slide_label.clone(),
                )
            });
            let raw_pointer = ui.input(|i| i.pointer.interact_pos());
            let covered = raw_pointer.is_some_and(|pos| !crate::widgets::pointer_reaches(ui, pos));
            let more_btn_size = vec2(24.0, 24.0);
            let more_btn_x = if rtl {
                thumb_rect.min.x + 4.0
            } else {
                thumb_rect.max.x - 24.0 - 4.0
            };
            let more_btn_rect =
                Rect::from_min_size(pos2(more_btn_x, thumb_rect.min.y + 4.0), more_btn_size);
            let over_more_btn = raw_pointer.is_some_and(|pos| more_btn_rect.contains(pos));
            let click_mods = ui.input(|i| i.modifiers);
            let multi_mod = click_mods.shift || click_mods.command || click_mods.ctrl;
            if !covered
                && !over_more_btn
                && !multi_mod
                && editor.ui.slide_drag.is_none()
                && ui.input(|i| i.pointer.primary_pressed())
                && thumb_response.contains_pointer()
            {
                editor.ui.last_active_area = crate::ActiveArea::Navigator;
                if !editor.selection.is_slide_selected(&slide.id) {
                    slide_to_select = Some(SlideClick::Single(slide.id.clone()));
                }
                editor.ui.slide_drag = Some(SlideDrag {
                    slide_id: slide.id.clone(),
                    source_scene: scene.id.clone(),
                    source_index: slide_idx,
                    start_pointer_y: ui
                        .input(|i| i.pointer.interact_pos())
                        .map_or(0.0, |pos| pos.y),
                    moved: false,
                    target_scene: scene.id.clone(),
                    target_index: slide_idx,
                });
            }
            if !covered && thumb_response.clicked() {
                editor.ui.last_active_area = crate::ActiveArea::Navigator;
                slide_to_select = Some(if click_mods.shift {
                    SlideClick::Range(slide.id.clone())
                } else if click_mods.command || click_mods.ctrl {
                    SlideClick::Toggle(slide.id.clone())
                } else {
                    SlideClick::Single(slide.id.clone())
                });
            }
            if !covered && thumb_response.double_clicked() {
                editor.ui.last_active_area = crate::ActiveArea::Navigator;
                slide_to_pin = Some(slide.id.clone());
            }
            if (!covered && thumb_response.secondary_clicked()) || thumb_response.has_focus() {
                editor.ui.last_active_area = crate::ActiveArea::Navigator;
            }

            let is_hovered = thumb_response.hovered();

            // Right-clicking thumbnail opens context menu
            let can_paste = editor.ui.clipboard.is_some();
            let multi_selected = !editor.selection.also_slides.is_empty()
                && editor.selection.is_slide_selected(&slide.id);
            let selected_slide_count = editor.selection.slide_ids().len();
            let multi_move = multi_selected.then_some(multi_move_all).flatten();
            let slide_menu_input = SlideMenuInput {
                slide_id: &slide.id,
                scene_id: &scene.id,
                slide_idx,
                total_in_scene,
                total_slides: total_course_slides,
                multi_selected,
                selected_count: selected_slide_count,
                multi_move,
                can_paste,
                has_question: slide.is_question,
                has_master: slide.has_master,
                has_hidden_placeholders: slide.has_hidden_placeholders,
                is_start: slide.is_start,
                scenes: &nav.scene_menu,
                banks: &nav.bank_menu,
                layouts: &nav.layout_menu,
            };
            thumb_response.context_menu(|ui| {
                show_slide_menu_items(ui, &slide_menu_input, &mut action_to_run, &mut slide_action);
            });
            let kb_allowed = !editor.edit_keys_blocked()
                && (!ui.ctx().egui_wants_keyboard_input() || thumb_response.has_focus());
            let kb_menu_id = thumb_response.id.with("keyboard_menu");
            if kb_allowed || egui::Popup::is_id_open(ui.ctx(), kb_menu_id) {
                let kb_active = kb_allowed
                    && is_selected
                    && slide.id == editor.selection.slide
                    && editor.ui.last_active_area == crate::ActiveArea::Navigator;
                crate::timeline_menu::keyboard_menu(ui, &thumb_response, kb_active, |ui| {
                    show_slide_menu_items(
                        ui,
                        &slide_menu_input,
                        &mut action_to_run,
                        &mut slide_action,
                    );
                });
            }

            // Outline strokes based on states:
            // normal: 1 px border; hover: 1 px border_strong
            // selected: the 1 px border plus a 2 px accent ring outside it. The ring is painted
            // with the unclipped panel painter (the thumbnail painter clips to the thumbnail).
            let thumb_radius = CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
            if is_hovered && editor.ui.slide_drag.is_none() {
                if !is_selected {
                    // A light veil of the hover tone, so hover reads on bright slides too.
                    ui.painter().rect_filled(
                        thumb_rect,
                        thumb_radius,
                        p.hover.gamma_multiply(0.18),
                    );
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            let border = if is_hovered && !is_selected {
                p.border_strong
            } else {
                p.border
            };
            ui.painter().rect_stroke(
                thumb_rect,
                thumb_radius,
                Stroke::new(1.0, border),
                StrokeKind::Outside,
            );
            if is_selected {
                ui.painter().rect_stroke(
                    thumb_rect.expand(1.0),
                    CornerRadius::same((coursecraft_render::RADIUS_MD + 2.0) as u8),
                    Stroke::new(2.0, p.accent),
                    StrokeKind::Outside,
                );
            }

            // Start flag at the thumbnail's reading-start corner: its scene's start slide
            // (the course start slide gets it too).
            if slide.is_start || slide.is_course_start {
                let flag_x = if rtl {
                    thumb_rect.max.x - 12.0
                } else {
                    thumb_rect.min.x + 12.0
                };
                paint_start_flag(
                    ui,
                    &slide.id,
                    pos2(flag_x, thumb_rect.min.y + 12.0),
                    slide.is_course_start,
                );
            }

            // DotsThree button at thumbnail top-right on hover or when selected
            let more_id = ui.scope_id().with("more").with(&slide.id);
            let is_menu_open = egui::Popup::is_id_open(ui.ctx(), more_id);

            if is_hovered || is_selected || is_menu_open {
                let shadow = coursecraft_render::popover_shadow(mode);
                ui.painter().add(shadow.as_shape(
                    more_btn_rect,
                    CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                ));
                ui.painter().rect_filled(
                    more_btn_rect,
                    CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                    p.raised,
                );

                let more_resp = ui
                    .interact(more_btn_rect, more_id, Sense::click())
                    .on_hover_text(crate::tl!("Slide options"));
                more_resp.widget_info(|| {
                    let mut info = egui::WidgetInfo::new(egui::Role::Button);
                    info.label = Some(crate::tl!("Slide options").to_owned());
                    info
                });
                if more_resp.is_pointer_button_down_on() {
                    ui.painter().rect_filled(
                        more_btn_rect,
                        CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                        p.pressed,
                    );
                } else if more_resp.hovered() {
                    ui.painter().rect_filled(
                        more_btn_rect,
                        CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                        p.hover_raised,
                    );
                }
                crate::widgets::paint_focus_ring(
                    ui,
                    more_btn_rect,
                    CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                    &more_resp,
                );
                let more_resp = crate::widgets::with_pointer(more_resp, true);
                let icon_color = if more_resp.hovered() {
                    p.text
                } else {
                    p.text_secondary
                };
                let font_id = FontId::new(
                    coursecraft_render::ICON_SM,
                    egui::FontFamily::Name("phosphor".into()),
                );
                let icon_galley = ui.painter().layout_no_wrap(
                    coursecraft_render::Icon::DotsThree.codepoint().to_string(),
                    font_id,
                    icon_color,
                );
                let icon_pos = pos2(
                    more_btn_rect.center().x - icon_galley.size().x * 0.5,
                    more_btn_rect.center().y - icon_galley.size().y * 0.5,
                );
                ui.painter().galley(icon_pos, icon_galley, icon_color);

                egui::Popup::menu(&more_resp).show(|ui| {
                    show_slide_menu_items(
                        ui,
                        &slide_menu_input,
                        &mut action_to_run,
                        &mut slide_action,
                    );
                });
            }

            // Slide title below thumbnail, or an in-place rename field.
            if renaming {
                show_slide_rename_editor(editor, ui, title_rect);
            } else {
                let title_resp = ui.interact(
                    title_rect,
                    ui.scope_id().with("slide_title").with(&slide.id),
                    Sense::click(),
                );
                let title_label =
                    craft_i18n::fmt(crate::tl!("Slide {title}"), &[("title", &slide.title)]);
                title_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Label, true, title_label.clone())
                });
                let title_resp = crate::widgets::with_pointer(title_resp, true);
                if title_resp.clicked() {
                    editor.ui.last_active_area = crate::ActiveArea::Navigator;
                    slide_to_select = Some(if click_mods.shift {
                        SlideClick::Range(slide.id.clone())
                    } else if click_mods.command || click_mods.ctrl {
                        SlideClick::Toggle(slide.id.clone())
                    } else {
                        SlideClick::Single(slide.id.clone())
                    });
                }
                if title_resp.double_clicked() {
                    editor.ui.last_active_area = crate::ActiveArea::Navigator;
                    slide_to_select = Some(SlideClick::Single(slide.id.clone()));
                    slide_to_rename = Some(slide.id.clone());
                }
                if title_resp.secondary_clicked() {
                    editor.ui.last_active_area = crate::ActiveArea::Navigator;
                }
                title_resp.context_menu(|ui| {
                    show_slide_menu_items(
                        ui,
                        &slide_menu_input,
                        &mut action_to_run,
                        &mut slide_action,
                    );
                });
                let title_color = if is_selected {
                    p.text
                } else {
                    p.text_secondary
                };
                let painter = ui.painter_at(title_rect);
                let mut job = egui::text::LayoutJob::simple_singleline(
                    slide.title.clone(),
                    FontId::new(
                        coursecraft_render::SIZE_SMALL,
                        egui::FontFamily::Name("ui".into()),
                    ),
                    title_color,
                );
                job.wrap =
                    egui::text::TextWrapping::truncate_at_width(title_rect.width().max(16.0));
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                let elided = galley.elided;
                let slide_title_x = if rtl {
                    title_rect.right() - galley.size().x
                } else {
                    title_rect.left()
                };
                painter.galley(pos2(slide_title_x, title_rect.top()), galley, title_color);
                if elided {
                    title_resp.on_hover_text(&slide.title);
                }
            }

            current_y += row_height;
        }
    }

    // Question banks, below the scenes.
    current_y += SCENE_TOP_GAP;
    let banks_header_rect =
        Rect::from_min_size(pos2(thumb_x, current_y), vec2(thumb_w, SCENE_HEADER_HEIGHT));
    if banks_header_rect.expand(4.0).intersects(clip_rect) {
        let banks_x = if rtl {
            banks_header_rect.right()
        } else {
            banks_header_rect.left()
        };
        ui.painter_at(banks_header_rect).text(
            pos2(banks_x, banks_header_rect.center().y),
            crate::i18n::start_align2(egui::Align::Center),
            crate::tl!("Question banks"),
            FontId::new(
                coursecraft_render::SIZE_CAPTION,
                egui::FontFamily::Name("ui-bold".into()),
            ),
            p.text_secondary,
        );
        let plus_x = if rtl {
            banks_header_rect.min.x
        } else {
            banks_header_rect.max.x - 24.0
        };
        let plus_rect =
            Rect::from_min_size(pos2(plus_x, current_y), vec2(24.0, SCENE_HEADER_HEIGHT));
        // The hit area is 24x24 (taller than the header row) for the minimum target size.
        let plus_hit = Rect::from_center_size(plus_rect.center(), vec2(24.0, 24.0));
        let plus_resp = ui.interact(plus_hit, ui.scope_id().with("bank_create"), Sense::click());
        plus_resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, crate::tl!("New question bank"))
        });
        let plus_radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
        if plus_resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(plus_rect, plus_radius, p.pressed);
        } else if plus_resp.hovered() {
            ui.painter().rect_filled(plus_rect, plus_radius, p.hover);
        }
        ui.painter_at(plus_rect).text(
            plus_rect.center(),
            Align2::CENTER_CENTER,
            "+",
            FontId::new(
                coursecraft_render::SIZE_BODY,
                egui::FontFamily::Name("ui-bold".into()),
            ),
            p.accent_text,
        );
        crate::widgets::paint_focus_ring(ui, plus_rect, plus_radius, &plus_resp);
        let plus_resp = crate::widgets::with_pointer(plus_resp, true)
            .on_hover_text(crate::tl!("New question bank"));
        if plus_resp.clicked() {
            action_to_run = Some(("bank.create", serde_json::json!({})));
        }
    }
    current_y += SCENE_HEADER_HEIGHT + SCENE_BOTTOM_GAP;

    for (bank_idx, bank) in nav.banks.iter().enumerate() {
        let header_rect =
            Rect::from_min_size(pos2(thumb_x, current_y), vec2(thumb_w, SCENE_HEADER_HEIGHT));
        let expanded = editor.ui.bank_expanded.contains(&bank.id);
        let renaming = editor
            .ui
            .bank_rename
            .as_ref()
            .is_some_and(|rename| rename.scene == bank.id);
        if header_rect.expand(4.0).intersects(clip_rect) || renaming {
            let header_resp = ui.interact(
                header_rect,
                ui.scope_id().with("bank_header").with(&bank.id),
                Sense::click(),
            );
            let bank_label = craft_i18n::fmt(
                crate::tl!("Question bank {title}"),
                &[("title", &bank.title)],
            );
            header_resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Label, true, bank_label.clone())
            });
            let header_resp = crate::widgets::with_pointer(header_resp, !renaming);
            if header_resp.clicked() && !header_resp.double_clicked() {
                if expanded {
                    editor.ui.bank_expanded.retain(|id| id != &bank.id);
                } else {
                    editor.ui.bank_expanded.push(bank.id.clone());
                }
            }
            if header_resp.double_clicked() {
                bank_to_rename = Some(bank.id.clone());
            }
            let draw_params = draw_insert_params(editor, &bank.id);
            header_resp.context_menu(|ui| {
                show_bank_header_menu(ui, &bank.id, draw_params, &mut action_to_run);
            });

            if renaming {
                show_bank_rename_editor(editor, ui, header_rect);
            } else {
                let header_hovered = header_resp.hovered();
                let header_pressed = header_resp.is_pointer_button_down_on();
                let header_radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
                let title_painter = ui.painter_at(header_rect);
                if header_pressed {
                    title_painter.rect_filled(header_rect, header_radius, p.pressed);
                } else if header_hovered {
                    title_painter.rect_filled(header_rect, header_radius, p.hover);
                }
                let header_color = if header_hovered || header_pressed {
                    p.text
                } else {
                    p.text_secondary
                };
                // Disclosure triangle (drawn, so no icon-font glyph is needed).
                let tri_cx = if rtl {
                    header_rect.max.x - 6.0
                } else {
                    thumb_x + 6.0
                };
                let tri_cy = header_rect.center().y;
                let tri = if expanded {
                    [
                        pos2(tri_cx - 5.0, tri_cy - 3.0),
                        pos2(tri_cx + 5.0, tri_cy - 3.0),
                        pos2(tri_cx, tri_cy + 4.0),
                    ]
                } else if rtl {
                    [
                        pos2(tri_cx + 3.0, tri_cy - 5.0),
                        pos2(tri_cx + 3.0, tri_cy + 5.0),
                        pos2(tri_cx - 4.0, tri_cy),
                    ]
                } else {
                    [
                        pos2(tri_cx - 3.0, tri_cy - 5.0),
                        pos2(tri_cx - 3.0, tri_cy + 5.0),
                        pos2(tri_cx + 4.0, tri_cy),
                    ]
                };
                let tri_painter = ui.painter();
                tri_painter.line_segment([tri[0], tri[1]], Stroke::new(1.5, header_color));
                tri_painter.line_segment([tri[1], tri[2]], Stroke::new(1.5, header_color));
                tri_painter.line_segment([tri[2], tri[0]], Stroke::new(1.5, header_color));
                let bank_title_x = if rtl {
                    header_rect.max.x - 16.0
                } else {
                    thumb_x + 16.0
                };
                title_painter.text(
                    pos2(bank_title_x, header_rect.center().y),
                    crate::i18n::start_align2(egui::Align::Center),
                    &bank.title,
                    FontId::new(
                        coursecraft_render::SIZE_CAPTION,
                        egui::FontFamily::Name("ui-bold".into()),
                    ),
                    header_color,
                );
                let count_pos = if rtl {
                    header_rect.left_center()
                } else {
                    header_rect.right_center()
                };
                let count_align = if rtl {
                    Align2::LEFT_CENTER
                } else {
                    Align2::RIGHT_CENTER
                };
                title_painter.text(
                    count_pos,
                    count_align,
                    format!("{} questions", bank.slides.len()),
                    FontId::new(
                        coursecraft_render::SIZE_SMALL,
                        egui::FontFamily::Name("ui".into()),
                    ),
                    p.text_tertiary,
                );
                crate::widgets::paint_focus_ring(ui, header_rect, header_radius, &header_resp);
            }
        }
        current_y += SCENE_HEADER_HEIGHT + SCENE_BOTTOM_GAP;

        if expanded {
            for (bank_slide_idx, slide) in bank.slides.iter().enumerate() {
                let thumb_rect =
                    Rect::from_min_size(pos2(thumb_x, current_y), vec2(thumb_w, thumb_h));
                let title_rect = Rect::from_min_size(
                    pos2(thumb_x, thumb_rect.max.y + TITLE_GAP),
                    vec2(thumb_w, TITLE_HEIGHT),
                );
                let hit_rect = Rect::from_min_max(thumb_rect.min, title_rect.max);
                let is_selected = editor.selection.slide == slide.id;
                if scroll_target == slide.id {
                    selected_rect = Some(hit_rect);
                }

                if !hit_rect.expand(4.0).intersects(clip_rect) {
                    current_y += row_height;
                    continue;
                }

                if thumb_rect.intersects(clip_rect)
                    && let Some(slide_ref) = editor
                        .session
                        .course
                        .banks
                        .get(bank_idx)
                        .and_then(|b| b.slides.get(bank_slide_idx))
                {
                    let (thumb_bg, items) = editor.ui.thumbnail_cache.get_or_compose_ctx(
                        ui.ctx(),
                        revision,
                        editor.session.last_changed_slide(),
                        &editor.session.course,
                        slide_ref,
                    );
                    let painter = ui.painter_at(thumb_rect);
                    painter.rect_filled(
                        thumb_rect,
                        CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
                        thumb_bg,
                    );
                    if let Some(t) =
                        SlideTransform::fit(thumb_rect, editor.session.course.slide_size)
                    {
                        let source = crate::MemoryMediaSource::from_store(&editor.media);
                        paint(
                            &painter,
                            &t,
                            &items,
                            Highlight::default(),
                            Some((&mut editor.media_cache, &source)),
                            Some(&editor.session.course.theme),
                            Some(editor.session.course.slide_background(slide_ref)),
                        );
                    }
                }

                let row_resp = ui.interact(
                    hit_rect,
                    ui.scope_id().with("bank_slide").with(&slide.id),
                    Sense::click(),
                );
                let bank_slide_label =
                    craft_i18n::fmt(crate::tl!("Slide {title}"), &[("title", &slide.title)]);
                row_resp.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::Button,
                        true,
                        is_selected,
                        bank_slide_label.clone(),
                    )
                });
                let row_resp = crate::widgets::with_pointer(row_resp, true);
                if row_resp.clicked() {
                    editor.ui.last_active_area = crate::ActiveArea::Navigator;
                    slide_to_select = Some(SlideClick::Single(slide.id.clone()));
                }
                if row_resp.double_clicked() {
                    editor.ui.last_active_area = crate::ActiveArea::Navigator;
                    slide_to_pin = Some(slide.id.clone());
                }
                row_resp.context_menu(|ui| {
                    if crate::destructive_action_button(ui, crate::tl!("Delete")).clicked() {
                        action_to_run = Some((
                            "bank.remove_slide",
                            serde_json::json!({ "slide": slide.id }),
                        ));
                        ui.close();
                    }
                });

                let thumb_radius = CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
                let border = if row_resp.hovered() && !is_selected {
                    p.border_strong
                } else {
                    p.border
                };
                ui.painter().rect_stroke(
                    thumb_rect,
                    thumb_radius,
                    Stroke::new(1.0, border),
                    StrokeKind::Outside,
                );
                if is_selected {
                    ui.painter().rect_stroke(
                        thumb_rect.expand(1.0),
                        CornerRadius::same((coursecraft_render::RADIUS_MD + 2.0) as u8),
                        Stroke::new(2.0, p.accent),
                        StrokeKind::Outside,
                    );
                }

                let title_color = if is_selected {
                    p.text
                } else {
                    p.text_secondary
                };
                let bank_slide_title_x = if rtl {
                    title_rect.right()
                } else {
                    title_rect.left()
                };
                ui.painter_at(title_rect).text(
                    pos2(bank_slide_title_x, title_rect.top()),
                    crate::i18n::start_align2(egui::Align::TOP),
                    &slide.title,
                    FontId::new(
                        coursecraft_render::SIZE_SMALL,
                        egui::FontFamily::Name("ui".into()),
                    ),
                    title_color,
                );

                current_y += row_height;
            }
        }
    }

    handle_slide_drag(editor, ui, &slide_rows, panel_rect);

    if flow_on {
        let flow = editor
            .ui
            .navigator_index
            .flow(revision, &editor.session.course);
        draw_slide_flow(ui, &flow, &flow_rects, panel_rect.min.x, thumb_h, clip_rect);
    }

    let total_height = current_y - panel_rect.min.y;
    // The list's height comes from its own top edge, never from wherever a widget above
    // left the cursor, so the scroll content stays the same size at every scroll offset.
    ui.expand_to_include_rect(Rect::from_min_size(
        panel_rect.min,
        vec2(panel_rect.width(), total_height),
    ));

    // Blank space below the last slide: the usual way to add or paste.
    show_slides_empty_area(editor, ui, panel_rect, total_height);

    if editor.ui.slides_scrolled_to.as_deref() != Some(scroll_target.as_str())
        && let Some(r) = selected_rect
    {
        let clip = ui.clip_rect();
        // A thumbnail taller than the panel can never show whole: its top edge is enough.
        let fits = r.min.y >= clip.min.y - 1.0
            && (r.max.y <= clip.max.y + 1.0
                || (r.height() > clip.height() && r.min.y <= clip.max.y));
        // The list moves while it scrolls; a list that stands still has nowhere left to go.
        let gap = r.min.y - clip.min.y;
        let moving = !editor.ui.slides_scroll_gap.is_finite()
            || (gap - editor.ui.slides_scroll_gap).abs() > 0.5;
        editor.ui.slides_scroll_gap = gap;
        if moving {
            editor.ui.slides_scroll_stalled = 0;
        } else {
            editor.ui.slides_scroll_stalled += 1;
        }
        if fits || editor.ui.slides_scroll_stalled >= MAX_SCROLL_STALLED {
            editor.ui.slides_scrolled_to = Some(scroll_target.clone());
            editor.ui.slides_scroll_stalled = 0;
            editor.ui.slides_scroll_gap = f32::NAN;
        } else {
            ui.scroll_to_rect(r.expand2(vec2(0.0, 12.0)), None);
            ui.ctx().request_repaint();
        }
    }

    if let Some(click) = slide_to_select {
        editor.ui.slides_cursor = None;
        match click {
            SlideClick::Single(sid) => {
                editor.selection.slide = sid;
                editor.selection.also_slides.clear();
            }
            SlideClick::Toggle(sid) => {
                editor.selection.toggle_slide(&sid);
            }
            SlideClick::Range(sid) => {
                editor
                    .selection
                    .select_slide_range(&editor.session.course, &sid);
            }
        }
        editor.selection.layer = None;
        editor.selection.clear_objects();
    }

    if let Some(id) = slide_to_pin {
        crate::doc_tabs::open_slide(editor, &id);
        crate::doc_tabs::pin(editor, &id);
    }

    if let Some(id) = slide_to_rename {
        start_slide_rename(editor, &id);
    }
    if let Some(id) = scene_to_rename {
        start_scene_rename(editor, &id);
    }
    if let Some(id) = bank_to_rename {
        start_bank_rename(editor, &id);
    }
    if let Some(id) = scene_to_delete {
        editor.ui.pending_delete_scene = Some(id);
    }

    if let Some(action) = slide_action {
        apply_slide_menu_action(editor, action);
    }

    if !ui.ctx().egui_wants_keyboard_input()
        && editor.ui.last_active_area == crate::ActiveArea::Navigator
        && !editor.ui.master_view
        && !editor.ui.story_view
        && editor.ui.slide_rename.is_none()
        && editor.ui.scene_rename.is_none()
        && editor.ui.bank_rename.is_none()
        // Question bank rows have no rename field: F2 there would leave `slide_rename` set
        // with nothing to clear it (`N105`).
        && editor
            .session
            .course
            .slides()
            .any(|slide| slide.id == editor.selection.slide)
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F2))
    {
        let sid = editor.selection.slide.clone();
        start_slide_rename(editor, &sid);
    }

    if let Some((cmd, params)) = action_to_run
        && let Some(result) = editor.run(cmd, params)
        && cmd == "bank.create"
        && let Some(id) = result.get("id").and_then(Json::as_str)
    {
        editor.ui.bank_expanded.push(id.to_owned());
    }
}

/// `draw.insert` parameters for a draw of one question after the selected slide.
fn draw_insert_params(editor: &Editor, bank_id: &str) -> Json {
    let mut params = serde_json::json!({ "bank": bank_id, "count": 1 });
    for scene in &editor.session.course.scenes {
        if let Some(index) = scene
            .slides
            .iter()
            .position(|slide| slide.id == editor.selection.slide)
        {
            params["scene"] = serde_json::json!(scene.id);
            params["index"] = serde_json::json!(index + 1);
            break;
        }
    }
    params
}

/// Context menu for a question bank header.
fn show_bank_header_menu(
    ui: &mut Ui,
    bank_id: &str,
    draw_params: Json,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    if ui.button(crate::tl!("Add question")).clicked() {
        *action_to_run = Some(("bank.add_question", serde_json::json!({ "bank": bank_id })));
        ui.close();
    }
    if ui.button(crate::tl!("Draw from this bank")).clicked() {
        *action_to_run = Some(("draw.insert", draw_params));
        ui.close();
    }
    if crate::destructive_action_button(ui, crate::tl!("Delete")).clicked() {
        *action_to_run = Some(("bank.delete", serde_json::json!({ "bank": bank_id })));
        ui.close();
    }
}

fn start_bank_rename(editor: &mut Editor, bank_id: &str) {
    let title = editor
        .session
        .course
        .bank(bank_id)
        .map(|bank| bank.title.clone())
        .unwrap_or_default();
    editor.ui.bank_rename = Some(SceneRename {
        scene: bank_id.to_owned(),
        buffer: title.clone(),
        original: title,
        just_entered: true,
    });
}

fn show_bank_rename_editor(editor: &mut Editor, ui: &mut Ui, rect: Rect) {
    let Some(rename) = editor.ui.bank_rename.clone() else {
        return;
    };
    let mut buffer = rename.buffer.clone();
    let edit_id = Id::unique(("bank_rename", &rename.scene));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(crate::i18n::column_layout()),
    );
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let mut output = crate::widgets::text_field_show(
        &mut child,
        TextEdit::singleline(&mut buffer)
            .align(egui::Align2::LEFT_CENTER)
            .id(edit_id)
            .font(FontId::new(
                coursecraft_render::SIZE_CAPTION,
                egui::FontFamily::Name("ui-bold".into()),
            ))
            .desired_width(rect.width())
            .margin(egui::Margin::same(1)),
    );

    if rename.just_entered {
        output.response.request_focus();
        let chars = buffer.chars().count();
        output
            .state
            .cursor
            .set_char_range(Some(egui::text_selection::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(chars),
            )));
        output.state.store(ui.ctx(), output.response.id);
        if let Some(state) = editor.ui.bank_rename.as_mut() {
            state.just_entered = false;
        }
    }

    if let Some(state) = editor.ui.bank_rename.as_mut() {
        state.buffer = buffer.clone();
    }

    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
    let lost = output.response.lost_focus();
    let clicked_outside = ui.input(|i| {
        i.pointer.primary_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|pos| !rect.contains(pos))
    });

    if escaped {
        editor.ui.bank_rename = None;
    } else if enter || lost || clicked_outside {
        let title = buffer.trim().to_owned();
        if !title.is_empty() && title != rename.original {
            editor.run(
                "bank.update",
                serde_json::json!({ "bank": rename.scene, "title": title }),
            );
        }
        editor.ui.bank_rename = None;
    }
}

fn start_scene_rename(editor: &mut Editor, scene_id: &str) {
    let title = editor
        .session
        .course
        .scenes
        .iter()
        .find(|scene| scene.id == scene_id)
        .map(|scene| scene.title.clone())
        .unwrap_or_default();
    editor.ui.scene_rename = Some(SceneRename {
        scene: scene_id.to_owned(),
        buffer: title.clone(),
        original: title,
        just_entered: true,
    });
}

fn show_scene_rename_editor(editor: &mut Editor, ui: &mut Ui, rect: Rect) {
    let Some(rename) = editor.ui.scene_rename.clone() else {
        return;
    };
    let mut buffer = rename.buffer.clone();
    let edit_id = Id::unique(("scene_rename", &rename.scene));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(crate::i18n::column_layout()),
    );
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let mut output = crate::widgets::text_field_show(
        &mut child,
        TextEdit::singleline(&mut buffer)
            .align(egui::Align2::LEFT_CENTER)
            .id(edit_id)
            .font(FontId::new(
                coursecraft_render::SIZE_CAPTION,
                egui::FontFamily::Name("ui-bold".into()),
            ))
            .desired_width(rect.width())
            .margin(egui::Margin::same(1)),
    );

    if rename.just_entered {
        output.response.request_focus();
        let chars = buffer.chars().count();
        output
            .state
            .cursor
            .set_char_range(Some(egui::text_selection::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(chars),
            )));
        output.state.store(ui.ctx(), output.response.id);
        if let Some(state) = editor.ui.scene_rename.as_mut() {
            state.just_entered = false;
        }
    }

    if let Some(state) = editor.ui.scene_rename.as_mut() {
        state.buffer = buffer.clone();
    }

    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
    let lost = output.response.lost_focus();
    let clicked_outside = ui.input(|i| {
        i.pointer.primary_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|pos| !rect.contains(pos))
    });

    if escaped {
        editor.ui.scene_rename = None;
    } else if enter || lost || clicked_outside {
        let title = buffer.trim().to_owned();
        if !title.is_empty() && title != rename.original {
            editor.run(
                "scene.update",
                serde_json::json!({ "scene": rename.scene, "title": title }),
            );
        }
        editor.ui.scene_rename = None;
    }
}

/// Small confirmation dialog shown before deleting a scene that holds slides.
pub fn show_scene_delete_dialog(editor: &mut Editor, ctx: &egui::Context) {
    let Some(scene_id) = editor.ui.pending_delete_scene.clone() else {
        return;
    };
    let Some(scene) = editor
        .session
        .course
        .scenes
        .iter()
        .find(|scene| scene.id == scene_id)
    else {
        editor.ui.pending_delete_scene = None;
        return;
    };
    let slide_count = scene.slides.len();
    let title = scene.title.clone();
    let mut close = false;
    let mut delete = false;
    let mut open = true;
    Dialog::new(
        crate::tl!("Delete scene"),
        egui::Id::unique(("coursecraft_dialog", "Delete scene")),
    )
    .open(&mut open)
    .show(ctx, |ui| {
        if slide_count == 0 {
            ui.label(crate::i18n::translate_with(
                "Delete the scene \"{title}\"?",
                &[("title", &title)],
            ));
        } else {
            let slides = crate::i18n::trn_count(slide_count, "{n} slide", "{n} slides");
            ui.label(crate::i18n::translate_with(
                "Delete the scene \"{title}\"? {slides} will be deleted.",
                &[("title", &title), ("slides", &slides)],
            ));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if crate::destructive_action_button(ui, crate::tl!("Delete scene")).clicked() {
                delete = true;
            }
            if ui.button(crate::tl!("Cancel")).clicked() {
                close = true;
            }
        });
    });
    if !open {
        close = true;
    }
    if delete {
        editor.run("scene.delete", serde_json::json!({ "scene": scene_id }));
        editor.ui.pending_delete_scene = None;
    } else if close {
        editor.ui.pending_delete_scene = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_CACHED_THUMBNAILS, slide_thumbnail_rect};
    use crate::guard_counters as gc;
    use crate::test_harness::TestHarness;
    use coursecraft_course::Course;
    use egui::{Event, Modifiers, MouseWheelUnit, TouchPhase, pos2, vec2};

    fn slides_course(n: usize) -> Course {
        let mut slides = Vec::with_capacity(n);
        for i in 0..n {
            slides.push(format!(
                r##"{{"id":"s-{i}","title":"Slide {i}","objects":[{{"id":"t{i}","kind":{{"type":"text","text":"Slide {i}"}},"frame":{{"x":80,"y":80,"w":400,"h":80}}}}]}}"##
            ));
        }
        let json = format!(
            r#"{{"schema_version":1,"id":"slides-{n}","title":"Slides","slide_size":{{"w":1280,"h":720}},"scenes":[{{"id":"sc0","title":"Scene 0","slides":[{}]}}]}}"#,
            slides.join(",")
        );
        Course::from_json(&json).expect("generated slides course parses")
    }

    fn scenes_course(scenes: usize, per_scene: usize) -> Course {
        let mut scene_json = Vec::with_capacity(scenes);
        for s in 0..scenes {
            let slides: Vec<String> = (0..per_scene)
                .map(|i| format!(r#"{{"id":"s-{s}-{i}","title":"Slide {s}.{i}","objects":[]}}"#))
                .collect();
            scene_json.push(format!(
                r#"{{"id":"sc{s}","title":"Scene {s}","slides":[{}]}}"#,
                slides.join(",")
            ));
        }
        let json = format!(
            r#"{{"schema_version":1,"id":"scenes","title":"Scenes","slide_size":{{"w":1280,"h":720}},"scenes":[{}]}}"#,
            scene_json.join(",")
        );
        Course::from_json(&json).expect("generated scenes course parses")
    }

    /// Owner report (2026-12-14): the slide list's scroll bar grew and shrank and the list
    /// jumped while scrolling, and a trackpad scroll to the end bounced back several slides.
    /// The scene headers' "+" button moved the layout cursor, so the list's height depended
    /// on which header was on screen. The height must be the same at every scroll offset, and
    /// a scroll to the end must stay at the end.
    #[test]
    fn slide_list_height_is_steady_while_scrolling_through_scenes() {
        let mut h = TestHarness::new(scenes_course(4, 12));
        for _ in 0..3 {
            let _ = h.idle_frame();
        }
        let slides_panel = h.left_panel_rect();
        let list_pos = h
            .find_text_in("Slide 0.0", slides_panel)
            .unwrap_or_else(|| pos2(90.0, 200.0));
        h.frame(vec![Event::PointerMoved(list_pos)]);
        let first = h.editor.ui.slides_content_height;
        assert!(
            first > slides_panel.height(),
            "the list must be taller than the panel"
        );
        let mut last_y = h.editor.ui.slides_scroll_y;
        let mut moved = false;
        for step in 0..120 {
            h.frame(vec![wheel(-90.0)]);
            let height = h.editor.ui.slides_content_height;
            assert!(
                (height - first).abs() < 0.5,
                "list height changed while scrolling (step {step}): {first} -> {height}"
            );
            let y = h.editor.ui.slides_scroll_y;
            assert!(
                y + 0.5 >= last_y,
                "scrolling down moved the list up (step {step}): {last_y} -> {y}"
            );
            moved |= y > last_y;
            last_y = y;
        }
        assert!(moved, "the wheel must scroll the list");
        // At the end, more frames keep it there: no bounce back.
        let end = h.editor.ui.slides_scroll_y;
        for _ in 0..10 {
            let _ = h.idle_frame();
        }
        assert!(
            (h.editor.ui.slides_scroll_y - end).abs() < 0.5,
            "the list moved after reaching the end: {end} -> {}",
            h.editor.ui.slides_scroll_y
        );
    }

    fn wheel(dy: f32) -> Event {
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, dy),
            phase: TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        }
    }

    /// M76: a slide's or its master's `background_fill` changes the thumbnail fingerprint.
    #[test]
    fn thumbnail_fingerprint_tracks_background_fill() {
        let json = r#"{"schema_version":1,"id":"bf","title":"BF","slide_size":{"w":1280,"h":720},"masters":[{"id":"m1","title":"M","objects":[]}],"scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"S0","master":"m1","objects":[]}]}]}"#;
        let mut course = Course::from_json(json).expect("course parses");
        let fill = coursecraft_course::FillStyle::Picture {
            src: "media/bg.png".into(),
            mode: coursecraft_course::PictureFillMode::Stretch,
            tile_scale: [1.0, 1.0],
        };
        let fp = |c: &Course| super::thumbnail_fingerprint(c, &c.scenes[0].slides[0], 0);
        let base = fp(&course);
        course.scenes[0].slides[0].background_fill = Some(fill.clone());
        let with_slide = fp(&course);
        assert_ne!(
            base, with_slide,
            "slide background_fill must change the fingerprint"
        );
        course.scenes[0].slides[0].background_fill = None;
        course.masters[0].background_fill = Some(fill);
        let with_master = fp(&course);
        assert_ne!(
            base, with_master,
            "master background_fill must change the fingerprint"
        );
    }

    /// SL-05: ThumbnailCache stays capped at 128 in Standard mode (and 32 in Lite mode)
    /// across a 300-slide scroll, empties on `replace_course`, keeps off-screen
    /// `scroll_to_rect` working, and preserves slide drag-reorder.
    #[test]
    fn thumbnail_cache_cap_reset_scroll_to_rect_and_drag_reorder() {
        let mut h = TestHarness::new(slides_course(300));
        // 300 slides triggers Auto -> Lite (32); explicitly test Standard (128) here.
        h.editor
            .set_performance_mode(coursecraft_render::PerformanceMode::Standard);
        for _ in 0..3 {
            let _ = h.idle_frame();
        }
        assert!(
            h.editor.ui.thumbnail_cache.len() > 0
                && h.editor.ui.thumbnail_cache.len() <= MAX_CACHED_THUMBNAILS,
            "initial visible slides should populate bounded cache"
        );

        // Idle frames after settling perform zero thumbnail composes.
        gc::reset();
        for _ in 0..5 {
            let _ = h.idle_frame();
        }
        assert_eq!(
            gc::thumbnail_composes(),
            0,
            "settled idle frames should not compose thumbnails"
        );

        // (a) Scroll across all 300 slides and verify the cache never exceeds 128 entries.
        let slides_panel = h.left_panel_rect();
        let list_pos = h
            .find_text_in("Slide 0", slides_panel)
            .unwrap_or_else(|| pos2(90.0, 200.0));
        h.frame(vec![Event::PointerMoved(list_pos)]);
        for _ in 0..80 {
            h.frame(vec![wheel(-600.0)]);
            assert!(
                h.editor.ui.thumbnail_cache.len() <= MAX_CACHED_THUMBNAILS,
                "cache exceeded cap: {}",
                h.editor.ui.thumbnail_cache.len()
            );
        }
        assert_eq!(
            h.editor.ui.thumbnail_cache.len(),
            MAX_CACHED_THUMBNAILS,
            "scrolling through 300 slides should fill cache up to the 128-entry cap"
        );

        // Switching to Lite (or Auto on 300 slides) shrinks the cache to its 32-entry ceiling.
        h.editor
            .set_performance_mode(coursecraft_render::PerformanceMode::Lite);
        assert_eq!(
            h.editor.ui.thumbnail_cache.len(),
            32,
            "Lite mode must evict thumbnail cache down to 32 entries"
        );
        h.editor
            .set_performance_mode(coursecraft_render::PerformanceMode::Standard);

        // (b) `replace_course` empties the thumbnail cache.
        h.editor.replace_course(slides_course(300));
        assert_eq!(
            h.editor.ui.thumbnail_cache.len(),
            0,
            "replace_course must clear thumbnail_cache"
        );
        // Scrolling back to s-0 is animated; give it time to settle.
        for _ in 0..90 {
            let _ = h.idle_frame();
            if h.editor.ui.slides_scrolled_to.as_deref() == Some("s-0") {
                break;
            }
        }
        assert!(
            h.editor.ui.slides_scroll_y < 100.0 && h.find_text("Slide 0").is_some(),
            "fresh course should scroll back near the top and paint Slide 0, got y={}",
            h.editor.ui.slides_scroll_y
        );

        // (c) Selecting off-screen slide "s-250" computes selected_rect and scrolls it into view.
        h.editor.selection.slide = "s-250".into();
        for _ in 0..90 {
            let _ = h.idle_frame();
            if h.editor.ui.slides_scrolled_to.as_deref() == Some("s-250") {
                break;
            }
        }
        assert!(
            h.editor.ui.slides_scroll_y > 1000.0,
            "selecting off-screen s-250 should scroll the list down, got y={}",
            h.editor.ui.slides_scroll_y
        );
        assert_eq!(
            h.editor.ui.slides_scrolled_to.as_deref(),
            Some("s-250"),
            "s-250 should settle into the scroll viewport"
        );
        assert!(
            h.find_text("Slide 250").is_some(),
            "Slide 250 should be painted once scrolled into view"
        );

        // (d) Dragging slide 0 past slide 2 reorders slide 0 to index 2.
        let mut h_drag = TestHarness::new(slides_course(10));
        for _ in 0..3 {
            let _ = h_drag.idle_frame();
        }
        let left = h_drag.left_panel_rect();
        let r0 =
            slide_thumbnail_rect(&h_drag.editor.session.course, left, "s-0").expect("s-0 rect");
        let r2 =
            slide_thumbnail_rect(&h_drag.editor.session.course, left, "s-2").expect("s-2 rect");
        let delta = vec2(0.0, (r2.center().y + 20.0) - r0.center().y);
        h_drag.drag_by(r0.center(), delta, 6, Modifiers::NONE);
        let _ = h_drag.idle_frame();
        let order: Vec<&str> = h_drag.editor.session.course.scenes[0]
            .slides
            .iter()
            .take(3)
            .map(|s| s.id.as_str())
            .collect();
        assert_eq!(
            order,
            vec!["s-1", "s-2", "s-0"],
            "dragging slide 0 past slide 2 should reorder it cleanly"
        );
    }
}
