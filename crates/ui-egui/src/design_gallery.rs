//! Slide designs (Design › Slide designs): the panel of built-in designs and the course's own
//! layouts, the tile the panel, New Slide and Insert Slide share, and the thumbnails.
//!
//! Every design stays in one flat grid under plain headings; one that cannot hold the
//! selected slides' content is drawn disabled with the reason. Picking runs
//! `slide.set_design` ([`crate::slides::apply_layout`]); hovering previews the same command
//! on the open slide ([`crate::hover_preview::HoverTarget::SlideDesign`]).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use coursecraft_course::{
    ContentKind, Course, Object, ObjectKind, PlaceholderKind, Shortfall, Slide, builtin_design_key,
};
use coursecraft_engine::{builtin_design_list, builtin_design_probe};
use coursecraft_render::{DrawItem, Highlight, Palette, SlideTransform, paint, palette};
use egui::{
    Align2, Color32, CornerRadius, Event, FontId, Id, Key, Modifiers, Order, Pos2, Rect, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::hover_preview::HoverTarget;
use crate::layout_schematic::{self, Block};
use crate::{Editor, tl};

/// The prefix a design's id carries in commands.
pub(crate) const BUILTIN: &str = "builtin:";
/// The prefix of a basic layout (`slide.add_from_layout`) in the New Slide gallery.
pub(crate) const BASIC: &str = "basic:";

/// A tile's default width in the panel: generous enough for crisp thumbnails and full names
/// while keeping the slide beside the panel visible for hover preview.
pub(crate) const TILE_W: f32 = 156.0;
const MIN_TILE_W: f32 = 136.0;
const LABEL_H: f32 = 22.0;
const GAP: f32 = 10.0;
const HEADING_H: f32 = 24.0;
/// Space around the grid inside the scroll area so hover fills and focus rings on edge tiles
/// never clip against the scroll viewport.
const GRID_INSET: f32 = 4.0;
/// Thumbnails composed in one frame at most; the rest follow on the next frames.
const COMPOSE_PER_FRAME: usize = 6;
/// Kept thumbnails at most (a course can have many layouts of its own).
const MAX_THUMBS: usize = 96;

/// One design in a chooser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DesignEntry {
    /// What a command is given: `builtin:<key>` or a layout id of the course.
    pub id: String,
    /// The layout that stands for it in the probe course.
    pub layout: String,
    pub name: String,
    pub english_name: String,
    pub group: String,
    pub english_group: &'static str,
    pub builtin: bool,
}

/// What one master family's designs look like: the course without slides, with every
/// built-in design added.
#[derive(Debug)]
struct Family {
    key: String,
    probe: Arc<Course>,
    layouts: Vec<(&'static str, String)>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
struct DataKey {
    revision: u64,
    slide: String,
    also_slides: Vec<String>,
    lang: crate::i18n::Lang,
}

#[derive(Debug)]
struct GalleryData {
    key: DataKey,
    /// The open slide's family first.
    families: Vec<Family>,
    entries: Vec<DesignEntry>,
    /// Why each entry cannot be picked for the selected slides, in entry order.
    blocked: Vec<Option<String>>,
    /// The entry the open slide is on.
    current: Option<usize>,
}

#[derive(Debug, Clone)]
struct Thumb {
    bg: Color32,
    items: Arc<[DrawItem]>,
    /// Picture and video places, drawn with a small mark so they read as such.
    pictures: Arc<[coursecraft_course::Rect]>,
    /// The places as signs, in a schematic thumbnail.
    blocks: Arc<[Block]>,
}

#[derive(Debug, Default)]
pub(crate) struct Thumbnails {
    revision: Option<(u64, crate::i18n::Lang)>,
    stamp: u64,
    use_tick: u64,
    /// By family, layout and whether it is the schematic.
    map: HashMap<(String, String, bool), (Thumb, u64)>,
    /// Composed in the pass `.0`.
    budget: (u64, usize),
}

#[derive(Debug)]
struct HoverParamsCache {
    revision: u64,
    media_fp: (usize, u64),
    slide: String,
    design: String,
    params: serde_json::Value,
}

/// The state of the Slide designs panel.
#[derive(Debug, Default)]
pub struct DesignGalleryState {
    pub(crate) open: bool,
    /// The tile the keyboard is on.
    pub(crate) cursor: usize,
    /// Move the keyboard focus to the cursor tile on the next frame.
    focus_cursor: bool,
    /// The ribbon button that opened the panel, for its place and for giving focus back.
    pub(crate) button: Option<(Id, Rect)>,
    hover_params: Option<HoverParamsCache>,
    data: Option<GalleryData>,
    pub(crate) thumbs: Thumbnails,
}

impl DesignGalleryState {
    /// How many thumbnails are held.
    #[cfg(test)]
    pub(crate) fn thumbnail_count(&self) -> usize {
        self.thumbs.map.len()
    }

    /// The stamp of the thumbnails held.
    #[cfg(test)]
    pub(crate) fn thumbnail_stamp(&self) -> u64 {
        self.thumbs.stamp
    }

    /// The colours each held thumbnail is drawn on.
    #[cfg(test)]
    pub(crate) fn thumbnail_backgrounds(&self) -> Vec<Color32> {
        self.thumbs.map.values().map(|(t, _)| t.bg).collect()
    }
}

/// Why the panel cannot be opened now.
pub(crate) fn available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.feedback_layouts_view {
        Err("Not available in Feedback Layouts")
    } else if editor.ui.master_view {
        Err(crate::ribbon::MASTER)
    } else if editor.ui.editing_state.is_some() {
        Err(crate::ribbon::STATE)
    } else if editor
        .session
        .course
        .play_slide(&editor.selection.slide)
        .is_none()
    {
        Err("Select a slide first")
    } else {
        Ok(())
    }
}

/// Open the panel on the Design tab, or close it when it is open.
pub(crate) fn toggle(editor: &mut Editor, button: Option<(Id, Rect)>) {
    if editor.ui.design_gallery.open {
        close(editor, None);
        return;
    }
    open(editor, button);
}

/// Open the panel on the Design tab.
pub(crate) fn open(editor: &mut Editor, button: Option<(Id, Rect)>) {
    // What fits is judged from the text as typed.
    editor.flush_pending_edits();
    if let Err(reason) = available(editor) {
        editor.set_status(tl!(reason));
        return;
    }
    editor.ui.ribbon.tab = "design";
    let state = &mut editor.ui.design_gallery;
    state.open = true;
    state.button = button;
    state.focus_cursor = true;
    state.cursor = 0;
    // The keyboard starts on a built-in design in use. One of the course's own, at the end,
    // is only marked: opening there would hide the designs above it.
    let current = data(editor).and_then(|d| {
        d.current
            .filter(|&at| d.entries.get(at).is_some_and(|e| e.builtin))
    });
    editor.ui.design_gallery.cursor = current.unwrap_or(0);
}

/// Close the panel, restore the slide and, given `ctx`, give focus back to the button.
pub(crate) fn close(editor: &mut Editor, ctx: Option<&egui::Context>) {
    editor.ui.design_gallery.open = false;
    editor.ui.hover_preview.clear();
    if let Some(ctx) = ctx {
        if let Some((id, _)) = editor.ui.design_gallery.button {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        ctx.request_repaint();
    }
}

/// The key of the master family `master` belongs to: its top-level master's id.
fn family_key(course: &Course, master: Option<&str>) -> String {
    master
        .and_then(|id| course.master(id))
        .and_then(|m| match course.layout_parent(m) {
            Some(parent) => Some(parent.id.clone()),
            None => m.master.is_none().then(|| m.id.clone()),
        })
        .or_else(|| {
            course
                .masters
                .iter()
                .find(|m| m.master.is_none())
                .map(|m| m.id.clone())
        })
        .unwrap_or_default()
}

fn family(course: &Course, master: Option<&str>) -> Family {
    let (probe, layouts) = builtin_design_probe(course, master);
    Family {
        key: family_key(course, master),
        probe: Arc::new(probe),
        layouts,
    }
}

/// The built-in designs, then the course's own layouts that are not those.
fn entries(course: &Course, family: &Family) -> Vec<DesignEntry> {
    let mut out: Vec<DesignEntry> = builtin_design_list()
        .iter()
        .filter_map(|d| {
            let (_, layout) = family.layouts.iter().find(|(k, _)| *k == d.key)?;
            // A layout the author has named keeps that name.
            let own = course
                .master(layout)
                .map(|m| m.title.as_str())
                .filter(|title| *title != d.title);
            Some(DesignEntry {
                id: format!("{BUILTIN}{}", d.key),
                layout: layout.clone(),
                name: own.map_or_else(|| tl!(d.title).to_owned(), str::to_owned),
                english_name: own.unwrap_or(d.title).to_owned(),
                group: tl!(d.group).to_owned(),
                english_group: d.group,
                builtin: true,
            })
        })
        .collect();
    let taken: std::collections::HashSet<&str> =
        family.layouts.iter().map(|(_, id)| id.as_str()).collect();
    for m in &course.masters {
        let standard = builtin_design_key(&m.id).is_some_and(|key| {
            builtin_design_list()
                .iter()
                .any(|d| d.key == key && d.title == m.title)
        });
        if course.is_layout(&m.id) && !taken.contains(m.id.as_str()) && !standard {
            out.push(DesignEntry {
                id: m.id.clone(),
                layout: m.id.clone(),
                name: m.title.clone(),
                english_name: m.title.clone(),
                group: tl!("Designs in this course").to_owned(),
                english_group: "Designs in this course",
                builtin: false,
            });
        }
    }
    out
}

fn format_count(n: usize) -> String {
    crate::i18n::format_integer(n)
}

/// Why content does not fit, one line for each kind of content.
pub(crate) fn shortfall_text(shortfalls: &[Shortfall]) -> String {
    if shortfalls.is_empty() {
        return tl!("This design has no place for some of the content").to_owned();
    }
    shortfalls
        .iter()
        .map(|s| {
            let (one, many) = match s.kind {
                ContentKind::Text => (
                    "{n} text box, this design has room for {room}",
                    "{n} text boxes, this design has room for {room}",
                ),
                ContentKind::Picture => (
                    "{n} picture, this design has room for {room}",
                    "{n} pictures, this design has room for {room}",
                ),
                ContentKind::Video => (
                    "{n} video, this design has room for {room}",
                    "{n} videos, this design has room for {room}",
                ),
            };
            let line = crate::i18n::trn_count(s.have, one, many);
            let room = format_count(s.room);
            craft_i18n::fmt(&line, &[("room", &room)])
        })
        .collect::<Vec<_>>()
        .join("\n")
}

struct SlideSummary<'a> {
    slide: &'a Slide,
    family_idx: usize,
    texts: usize,
    pics: usize,
    vids: usize,
    simple: bool,
}

#[derive(Clone, Copy, Default)]
struct PlaceCaps {
    text: usize,
    pic: usize,
    media: usize,
}

fn place_caps(probe: &Course, layout: &str) -> PlaceCaps {
    let mut caps = PlaceCaps::default();
    for p in probe.design_places(layout) {
        match p.placeholder {
            Some(PlaceholderKind::Text) => caps.text = caps.text.saturating_add(1),
            Some(PlaceholderKind::Picture) => caps.pic = caps.pic.saturating_add(1),
            Some(PlaceholderKind::Media) => caps.media = caps.media.saturating_add(1),
            _ => {}
        }
    }
    caps
}

/// Why `entry` cannot be given to every one of `slides`: fits only if all fit.
fn blocked_reason(
    families: &[Family],
    entry: &DesignEntry,
    slides: &[SlideSummary<'_>],
) -> Option<String> {
    let layouts: Vec<Option<(&str, PlaceCaps)>> = if entry.builtin {
        let builtin = entry.id.strip_prefix(BUILTIN);
        families
            .iter()
            .map(|f| {
                f.layouts
                    .iter()
                    .find(|(k, _)| Some(*k) == builtin)
                    .map(|(_, layout)| (layout.as_str(), place_caps(&f.probe, layout)))
            })
            .collect()
    } else {
        families
            .iter()
            .map(|f| Some((entry.layout.as_str(), place_caps(&f.probe, &entry.layout))))
            .collect()
    };
    let mut failing = 0usize;
    let mut first: Option<String> = None;
    for s in slides {
        if s.texts == 0 && s.pics == 0 && s.vids == 0 {
            continue;
        }
        let Some(family) = families.get(s.family_idx) else {
            continue;
        };
        let Some((layout, caps)) = layouts.get(s.family_idx).copied().flatten() else {
            continue;
        };
        if s.simple && s.texts <= caps.text && s.pics <= caps.pic && s.vids <= caps.media {
            continue;
        }
        let Some(fit) = coursecraft_course::design_fit(&family.probe, s.slide, layout) else {
            continue;
        };
        if !fit.fits() {
            failing = failing.saturating_add(1);
            first.get_or_insert_with(|| shortfall_text(&fit.shortfalls));
        }
    }
    let first = first?;
    if slides.len() < 2 {
        return Some(first);
    }
    let line = crate::i18n::trn_count(
        failing,
        "{n} of {total} selected slides does not fit: {reason}",
        "{n} of {total} selected slides do not fit: {reason}",
    );
    let total = format_count(slides.len());
    Some(craft_i18n::fmt(
        &line,
        &[("total", &total), ("reason", &first)],
    ))
}

/// Resolve all selected play slides in a single pass over `course`, the open slide first.
fn resolve_selected_slides<'a>(
    course: &'a Course,
    open_slide: &str,
    also_slides: &[String],
) -> Vec<&'a Slide> {
    let mut wanted: std::collections::HashSet<&str> =
        std::collections::HashSet::with_capacity(also_slides.len().saturating_add(1));
    if !open_slide.is_empty() {
        wanted.insert(open_slide);
    }
    for id in also_slides {
        if !id.is_empty() {
            wanted.insert(id.as_str());
        }
    }
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut slides: Vec<&'a Slide> = course
        .slides()
        .chain(course.banks.iter().flat_map(|b| b.slides.iter()))
        .filter(|s| wanted.contains(s.id.as_str()))
        .collect();
    if let Some(at) = slides.iter().position(|s| s.id == open_slide) {
        slides.swap(0, at);
    }
    slides
}

/// The gallery's contents, worked out again only when the course, the selected slides or the
/// language change.
fn data(editor: &mut Editor) -> Option<&GalleryData> {
    let revision = editor.session.revision;
    let lang = crate::i18n::current();
    let hit = editor.ui.design_gallery.data.as_ref().is_some_and(|d| {
        d.key.revision == revision
            && d.key.lang == lang
            && d.key.slide == editor.selection.slide
            && d.key.also_slides == editor.selection.also_slides
    });
    if !hit {
        let key = DataKey {
            revision,
            slide: editor.selection.slide.clone(),
            also_slides: editor.selection.also_slides.clone(),
            lang,
        };
        let course = &editor.session.course;
        let selected = resolve_selected_slides(course, &key.slide, &key.also_slides);
        let open = selected
            .first()
            .filter(|s| s.id == key.slide)
            .and_then(|s| s.master.clone());
        let mut families = vec![family(course, open.as_deref())];
        let mut key_to_idx: HashMap<String, usize> = HashMap::new();
        if let Some(first) = families.first() {
            key_to_idx.insert(first.key.clone(), 0);
        }
        let mut master_to_family: HashMap<Option<&str>, usize> = HashMap::new();
        let mut resolved: Vec<SlideSummary<'_>> = Vec::with_capacity(selected.len());
        for slide in selected {
            let master = slide.master.as_deref();
            let idx = if let Some(&idx) = master_to_family.get(&master) {
                idx
            } else {
                let want = family_key(course, master);
                let idx = if let Some(&existing) = key_to_idx.get(&want) {
                    existing
                } else {
                    let next = families.len();
                    families.push(family(course, master));
                    key_to_idx.insert(want, next);
                    next
                };
                master_to_family.insert(master, idx);
                idx
            };
            let (mut texts, mut pics, mut vids) = (0usize, 0usize, 0usize);
            let mut has_locked_or_grouped = false;
            for o in &slide.objects {
                if o.is_placeholder() {
                    continue;
                }
                if o.locked || o.group.is_some() {
                    has_locked_or_grouped = true;
                }
                match o.kind {
                    ObjectKind::Text { .. } => texts = texts.saturating_add(1),
                    ObjectKind::Image { .. } => pics = pics.saturating_add(1),
                    ObjectKind::Video { .. } => vids = vids.saturating_add(1),
                    _ => {}
                }
            }
            resolved.push(SlideSummary {
                slide,
                family_idx: idx,
                texts,
                pics,
                vids,
                simple: slide.question.is_none()
                    && slide.layers.is_empty()
                    && !has_locked_or_grouped,
            });
        }
        let entries = families
            .first()
            .map(|f| entries(course, f))
            .unwrap_or_default();
        let blocked = entries
            .iter()
            .map(|e| blocked_reason(&families, e, &resolved))
            .collect();
        let current = open
            .as_deref()
            .and_then(|m| entries.iter().position(|e| e.layout == m));
        editor.ui.design_gallery.data = Some(GalleryData {
            key,
            families,
            entries,
            blocked,
            current,
        });
    }
    editor.ui.design_gallery.data.as_ref()
}

/// The designs, each with why it cannot be picked now (command search).
pub(crate) fn choices(editor: &mut Editor) -> Vec<(DesignEntry, Option<String>)> {
    let Some(data) = data(editor) else {
        return Vec::new();
    };
    data.entries
        .iter()
        .cloned()
        .zip(data.blocked.iter().cloned())
        .collect()
}

/// The sample slide of `layout`: its text places filled with short words.
pub(crate) fn sample(
    probe: &Course,
    layout: &str,
) -> Option<(Slide, Vec<coursecraft_course::Rect>)> {
    let mut slide = probe.master(layout)?.clone();
    let mut pictures = Vec::new();
    let mut objects: Vec<Object> = Vec::new();
    for place in probe.design_places(layout) {
        let Some(kind) = place.placeholder else {
            continue;
        };
        if matches!(kind, PlaceholderKind::Picture | PlaceholderKind::Media) {
            pictures.push(place.frame);
            continue;
        }
        let mut object = place.clone();
        object.placeholder = None;
        let words = if kind == PlaceholderKind::Title {
            tl!("Slide title")
        } else if object.id.contains("number") {
            "85%"
        } else {
            tl!("Body text")
        };
        if let ObjectKind::Text { text, runs, .. } = &mut object.kind {
            words.clone_into(text);
            runs.clear();
        } else {
            continue;
        }
        objects.push(object);
    }
    "design-sample".clone_into(&mut slide.id);
    slide.master = Some(layout.to_owned());
    slide.background = None;
    slide.background_fill = None;
    slide.background_layers.clear();
    slide.hide_master_graphics = false;
    slide.objects = objects;
    Some((slide, pictures))
}

/// What the thumbnails depend on: the theme, the slide size, the direction, the masters and
/// the interface language the sample words are in.
fn stamp(course: &Course) -> u64 {
    let mut h = DefaultHasher::new();
    let parts = (
        serde_json::to_vec(&course.theme).unwrap_or_default(),
        serde_json::to_vec(&course.masters).unwrap_or_default(),
        serde_json::to_vec(&course.text_styles).unwrap_or_default(),
        serde_json::to_vec(&course.fonts).unwrap_or_default(),
    );
    parts.hash(&mut h);
    (course.slide_size.w, course.slide_size.h).hash(&mut h);
    course.language.hash(&mut h);
    crate::i18n::current().hash(&mut h);
    h.finish()
}

/// The thumbnail of `layout` in `family`, composed now if this frame still has room, else
/// `None` with a repaint asked for.
fn thumbnail(
    thumbs: &mut Thumbnails,
    ctx: &egui::Context,
    revision: u64,
    course: &Course,
    family: &Family,
    layout: &str,
    schematic: bool,
) -> Option<Thumb> {
    let lang = crate::i18n::current();
    if thumbs.revision != Some((revision, lang)) {
        let new = stamp(course);
        if new != thumbs.stamp {
            thumbs.map.clear();
            thumbs.stamp = new;
        }
        thumbs.revision = Some((revision, lang));
    }
    let key = (family.key.clone(), layout.to_owned(), schematic);
    if let Some((found, used)) = thumbs.map.get_mut(&key) {
        thumbs.use_tick = thumbs.use_tick.saturating_add(1);
        *used = thumbs.use_tick;
        return Some(found.clone());
    }
    let pass = ctx.cumulative_pass_nr();
    if thumbs.budget.0 != pass {
        thumbs.budget = (pass, 0);
    }
    if thumbs.budget.1 >= COMPOSE_PER_FRAME {
        ctx.request_repaint();
        return None;
    }
    thumbs.budget.1 = thumbs.budget.1.saturating_add(1);
    let (mut slide, mut pictures) = sample(&family.probe, layout)?;
    let mut blocks = Vec::new();
    if schematic {
        slide.objects.clear();
        pictures.clear();
        blocks = layout_schematic::blocks(&family.probe, layout);
    }
    let items: Arc<[DrawItem]> =
        coursecraft_render::compose_authoring(&family.probe, &slide, None).into();
    let bg = coursecraft_render::parse_color(family.probe.slide_background(&slide))
        .unwrap_or(Color32::WHITE);
    let thumb = Thumb {
        bg,
        items,
        pictures: pictures.into(),
        blocks: blocks.into(),
    };
    if thumbs.map.len() >= MAX_THUMBS
        && let Some(oldest) = thumbs
            .map
            .iter()
            .min_by_key(|(_, (_, used))| *used)
            .map(|(k, _)| k.clone())
    {
        thumbs.map.remove(&oldest);
    }
    thumbs.use_tick = thumbs.use_tick.saturating_add(1);
    thumbs.map.insert(key, (thumb.clone(), thumbs.use_tick));
    Some(thumb)
}

/// The slide-shaped box inside `area`.
pub(crate) fn slide_box(area: Rect, size: coursecraft_course::Size) -> Rect {
    let ratio = size.w.max(1) as f32 / size.h.max(1) as f32;
    let mut w = area.width();
    let mut h = w / ratio;
    if h > area.height() {
        h = area.height();
        w = h * ratio;
    }
    Rect::from_center_size(area.center(), vec2(w.max(1.0), h.max(1.0)))
}

pub(crate) fn picture_mark(painter: &egui::Painter, rect: Rect, color: Color32) {
    let s = (rect.width().min(rect.height()) * 0.5).clamp(6.0, 22.0);
    let r = Rect::from_center_size(rect.center(), vec2(s, s * 0.8));
    let line = Stroke::new(1.2, color);
    painter.rect_stroke(r, CornerRadius::same(2), line, StrokeKind::Inside);
    painter.circle_filled(
        pos2(r.left() + s * 0.3, r.top() + s * 0.24),
        s * 0.08,
        color,
    );
    painter.line_segment(
        [
            pos2(r.left() + 2.0, r.bottom() - 2.0),
            pos2(r.left() + s * 0.45, r.center().y),
        ],
        line,
    );
    painter.line_segment(
        [
            pos2(r.left() + s * 0.45, r.center().y),
            pos2(r.right() - 2.0, r.bottom() - 2.0),
        ],
        line,
    );
}

/// Draw the slide thumbnail of `layout` in `area`, on the family of the open slide.
fn paint_layout(editor: &mut Editor, ui: &Ui, area: Rect, layout: &str, schematic: bool) {
    let ctx = ui.ctx().clone();
    let revision = editor.session.revision;
    let size = editor.session.course.slide_size;
    let frame = slide_box(area, size);
    if let Some(slug) = layout.strip_prefix(BASIC) {
        let p = palette(&ctx);
        if schematic {
            let course = &editor.session.course;
            let paper =
                coursecraft_render::parse_color(&course.theme.background).unwrap_or(Color32::WHITE);
            let painter = ui.painter_at(frame.expand(2.0));
            painter.rect_filled(frame, CornerRadius::ZERO, paper);
            if let Some(t) = SlideTransform::fit(frame, size) {
                layout_schematic::draw(&painter, &t, &layout_schematic::basic_blocks(course, slug));
            }
            painter.rect_stroke(
                frame,
                CornerRadius::ZERO,
                Stroke::new(1.0, p.border),
                StrokeKind::Outside,
            );
            return;
        }
        crate::insert_slide_dialog::draw_builtin_layout_preview(
            &ui.painter_at(frame.expand(2.0)),
            frame.expand(3.0),
            slug,
            &p,
        );
        return;
    }
    // The New Slide menu can be the first to ask for a thumbnail.
    let _ = data(editor);
    let DesignGalleryState { data, thumbs, .. } = &mut editor.ui.design_gallery;
    let Some(family) = data.as_ref().and_then(|d| d.families.first()) else {
        return;
    };
    let probe = Arc::clone(&family.probe);
    let thumb = thumbnail(
        thumbs,
        &ctx,
        revision,
        &editor.session.course,
        family,
        layout,
        schematic,
    );
    let painter = ui.painter_at(frame.expand(2.0));
    let p = palette(ui.ctx());
    let Some(thumb) = thumb else {
        painter.rect_filled(frame, CornerRadius::same(2), p.hover);
        return;
    };
    painter.rect_filled(frame, CornerRadius::ZERO, thumb.bg);
    if let Some(t) = SlideTransform::fit(frame, size) {
        let source = crate::MemoryMediaSource::from_store(&editor.media);
        paint(
            &painter,
            &t,
            &thumb.items,
            Highlight::default(),
            Some((&mut editor.media_cache, &source)),
            Some(&probe.theme),
            None,
        );
        for place in thumb.pictures.iter() {
            let r = t.to_screen_rect(Rect::from_min_size(
                pos2(place.x, place.y),
                vec2(place.w, place.h),
            ));
            picture_mark(&painter, r, p.text_secondary);
        }
        layout_schematic::draw(&painter, &t, &thumb.blocks);
    }
    painter.rect_stroke(
        frame,
        CornerRadius::ZERO,
        Stroke::new(1.0, p.border),
        StrokeKind::Outside,
    );
}

/// How one tile looks.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TileLook<'a> {
    /// The design the open slide is on.
    pub current: bool,
    pub selected: bool,
    pub blocked: Option<&'a str>,
    /// Bars, lines and boxes in place of sample words.
    pub schematic: bool,
}

/// What a screen reader is told about a tile.
pub(crate) fn tile_label(entry: &DesignEntry, look: TileLook<'_>) -> String {
    let mut label = format!("{}, {}", entry.name, entry.group);
    if look.current {
        label.push_str(", ");
        label.push_str(tl!("in use"));
    }
    if let Some(reason) = look.blocked {
        label.push_str(", ");
        label.push_str(&reason.replace('\n', ", "));
    }
    label
}

/// Draw one tile into `rect` and return its response.
pub(crate) fn draw_tile(
    editor: &mut Editor,
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    entry: &DesignEntry,
    look: TileLook<'_>,
) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    let enabled = look.blocked.is_none();
    let label = tile_label(entry, look);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, enabled, look.current, &label)
    });
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let p: Palette = palette(ui.ctx());
    let thumb_h = (rect.height() - LABEL_H).max(1.0);
    let thumb = Rect::from_min_size(rect.min, vec2(rect.width(), thumb_h));
    if look.selected || (enabled && response.hovered()) {
        ui.painter()
            .rect_filled(rect.expand(4.0), CornerRadius::same(6), p.hover_raised);
    }
    paint_layout(editor, ui, thumb.shrink(2.0), &entry.layout, look.schematic);
    if !enabled {
        ui.painter()
            .rect_filled(thumb, CornerRadius::same(2), p.panel.gamma_multiply(0.5));
    }
    if look.current {
        ui.painter().rect_stroke(
            thumb,
            CornerRadius::same(3),
            Stroke::new(2.0, p.accent),
            StrokeKind::Outside,
        );
    }
    let color = if enabled { p.text } else { p.text_disabled };
    let mut job = egui::text::LayoutJob::simple_singleline(
        entry.name.clone(),
        FontId::proportional(12.5),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width());
    let galley = ui.painter().layout_job(job);
    let at = pos2(
        rect.center().x - galley.size().x * 0.5,
        thumb.bottom() + 4.0,
    );
    ui.painter().galley(at, galley, color);
    crate::widgets::paint_focus_ring(ui, rect.expand(3.0), CornerRadius::same(6), &response);
    let tip = match look.blocked {
        Some(reason) => format!("{}\n{reason}", entry.name),
        None => entry.name.clone(),
    };
    crate::widgets::with_pointer(response, enabled).on_hover_text(tip)
}

/// Where each tile and heading goes.
pub(crate) struct Grid {
    pub(crate) headings: Vec<(Pos2, String)>,
    /// Tile rects, in entry order.
    pub(crate) tiles: Vec<Rect>,
    pub(crate) size: egui::Vec2,
}

/// Lay the entries out in `columns` with tiles `tile_w` wide: each group under its heading,
/// short groups sharing a row. The course's own layouts always start a row of their own.
pub(crate) fn grid(entries: &[DesignEntry], columns: usize, tile_w: f32) -> Grid {
    let columns = columns.max(1);
    let thumb_h = (tile_w * 9.0 / 16.0).round();
    let tile_h = thumb_h + LABEL_H;
    let step = vec2(tile_w + GAP, tile_h + GAP);
    let mut headings = Vec::new();
    let mut tiles = vec![Rect::NOTHING; entries.len()];
    let mut y = 0.0;
    // The column the next group would start at, and the height of the open row.
    let (mut col, mut row_h) = (0usize, 0.0_f32);
    let mut at = 0usize;
    while at < entries.len() {
        let group = entries.get(at).map(|e| e.group.clone()).unwrap_or_default();
        let builtin = entries.get(at).is_some_and(|e| e.builtin);
        let count = entries
            .iter()
            .skip(at)
            .take_while(|e| e.group == group && e.builtin == builtin)
            .count()
            .max(1);
        if col > 0 && (col + count > columns || !builtin) {
            y += row_h;
            col = 0;
            row_h = 0.0;
        }
        headings.push((
            pos2(GRID_INSET + col as f32 * step.x, GRID_INSET + y),
            group,
        ));
        for i in 0..count {
            let c = col + i % columns;
            let r = i / columns;
            let pos = pos2(
                GRID_INSET + c as f32 * step.x,
                GRID_INSET + y + HEADING_H + r as f32 * step.y,
            );
            if let Some(slot) = tiles.get_mut(at + i) {
                *slot = Rect::from_min_size(pos, vec2(tile_w, tile_h));
            }
        }
        let rows = count.div_ceil(columns);
        row_h = row_h.max(HEADING_H + rows as f32 * step.y);
        col += count;
        if count > columns || col >= columns {
            y += row_h;
            col = 0;
            row_h = 0.0;
        }
        at += count;
    }
    let width = columns as f32 * step.x - GAP + GRID_INSET * 2.0;
    Grid {
        headings,
        tiles,
        size: vec2(width, y + row_h + GRID_INSET * 2.0),
    }
}

/// The tile an arrow key moves to from `from`.
fn neighbour(tiles: &[Rect], from: usize, key: Key) -> usize {
    let last = tiles.len().saturating_sub(1);
    let Some(here) = tiles.get(from).map(Rect::center) else {
        return 0;
    };
    match key {
        Key::ArrowLeft => from.saturating_sub(1),
        Key::ArrowRight => (from + 1).min(last),
        Key::Home => 0,
        Key::End => last,
        Key::ArrowUp | Key::ArrowDown => {
            let down = key == Key::ArrowDown;
            tiles
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    let dy = r.center().y - here.y;
                    if down { dy > 1.0 } else { dy < -1.0 }
                })
                .min_by(|(_, a), (_, b)| {
                    let score = |r: &Rect| {
                        (
                            (r.center().y - here.y).abs().round(),
                            (r.center().x - here.x).abs(),
                        )
                    };
                    let (a, b) = (score(a), score(b));
                    a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
                })
                .map_or(from, |(i, _)| i)
        }
        _ => from,
    }
}

fn take_key(ctx: &egui::Context, key: Key) -> bool {
    ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key))
}

/// The panel's columns in a window this wide (at most 3 below 1700px so the slide stays
/// visible for hover preview).
fn columns_for(width: f32) -> usize {
    if width >= 1700.0 {
        4
    } else if width >= 1050.0 {
        3
    } else if width >= 680.0 {
        2
    } else {
        1
    }
}

/// Choose `(columns, tile_w, panel_x)` so the panel fits inside `screen` and covers as little
/// of `slide` as possible: it sits over the right edge (Properties panel) first, switching to
/// the left edge only when that covers less of the slide, and narrows tiles gently (keeping
/// their names) if the slide would otherwise be more than 40% covered.
fn panel_placement(screen: Rect, slide: Option<Rect>, chrome: f32) -> (usize, f32, f32) {
    let margin = 8.0;
    let max_panel_w = (screen.width() - margin * 2.0).max(MIN_TILE_W + chrome);
    let panel_w =
        |cols: usize, tw: f32| cols as f32 * tw + (cols.saturating_sub(1) as f32) * GAP + chrome;

    let mut cols = columns_for(screen.width());
    while cols > 1 && panel_w(cols, MIN_TILE_W) > max_panel_w {
        cols -= 1;
    }
    let fit_tile_w = ((max_panel_w - chrome - (cols.saturating_sub(1) as f32) * GAP) / cols as f32)
        .floor()
        .clamp(MIN_TILE_W, TILE_W);
    let mut tile_w = fit_tile_w;

    let edge_x = |w: f32| -> (f32, f32) {
        let right = (screen.right() - w - margin).max(screen.left());
        let left = screen.left() + margin;
        (right, left)
    };
    let overlap_x = |x: f32, w: f32, s: Rect| -> f32 {
        let l = x.max(s.left());
        let r = (x + w).min(s.right());
        (r - l).max(0.0)
    };

    if let Some(s) = slide.filter(|s| s.is_finite() && s.width() > 1.0) {
        let w = panel_w(cols, tile_w);
        let (rx, lx) = edge_x(w);
        let best_overlap = overlap_x(rx, w, s).min(overlap_x(lx, w, s));
        let limit = s.width() * 0.40;
        if best_overlap > limit {
            let excess = best_overlap - limit;
            let shrunk = ((w - excess - chrome - (cols.saturating_sub(1) as f32) * GAP)
                / cols as f32)
                .floor()
                .clamp(MIN_TILE_W, tile_w);
            tile_w = shrunk;
        }
    }

    let w = panel_w(cols, tile_w);
    let (rx, lx) = edge_x(w);
    let x = match slide.filter(|s| s.is_finite() && s.width() > 1.0) {
        Some(s) if overlap_x(lx, w, s) + 1.0 < overlap_x(rx, w, s) => lx,
        _ => rx,
    };
    (cols, tile_w, x)
}

/// Draw the panel when it is open. Call before the hover preview's end of pass.
pub(crate) fn show(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.design_gallery.open {
        return;
    }
    if available(editor).is_err() || (editor.ribbon_shown() && editor.ui.ribbon.tab != "design") {
        close(editor, None);
        return;
    }
    // Behind a window opened over it, the panel leaves that window the keyboard.
    let keys = editor.escape_window() == Some(crate::shortcuts::EscapeWindow::SlideDesigns);
    if keys && take_key(ctx, Key::Escape) {
        close(editor, Some(ctx));
        return;
    }
    if data(editor).is_none() {
        close(editor, None);
        return;
    }
    let screen = ctx.content_rect();
    let pad = 12.0;
    let title_room = 28.0;
    let scroll_room = 14.0;
    let (columns, tile_w, pos_x) = panel_placement(
        screen,
        editor.ui.last_slide_rect,
        pad * 2.0 + scroll_room + GRID_INSET * 2.0,
    );
    let Some(d) = editor.ui.design_gallery.data.as_ref() else {
        close(editor, None);
        return;
    };
    let entries = d.entries.clone();
    let blocked = d.blocked.clone();
    let current = d.current;
    let layout = grid(&entries, columns, tile_w);
    if editor.ui.design_gallery.cursor >= entries.len() {
        editor.ui.design_gallery.cursor = 0;
    }
    if keys && !entries.is_empty() {
        let last = entries.len().saturating_sub(1);
        if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab)) {
            let cur = editor.ui.design_gallery.cursor;
            editor.ui.design_gallery.cursor = if cur == 0 { last } else { cur - 1 };
            editor.ui.design_gallery.focus_cursor = true;
        } else if take_key(ctx, Key::Tab) {
            let cur = editor.ui.design_gallery.cursor;
            editor.ui.design_gallery.cursor = if cur >= last { 0 } else { cur + 1 };
            editor.ui.design_gallery.focus_cursor = true;
        }
    }
    for key in [
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::ArrowUp,
        Key::ArrowDown,
        Key::Home,
        Key::End,
    ] {
        if keys && take_key(ctx, key) {
            editor.ui.design_gallery.cursor =
                neighbour(&layout.tiles, editor.ui.design_gallery.cursor, key);
            editor.ui.design_gallery.focus_cursor = true;
        }
    }
    let ribbon = editor.ui.ribbon.rect;
    let top = if editor.ribbon_shown() && ribbon.is_finite() && ribbon.bottom() > 0.0 {
        ribbon.bottom() + 2.0
    } else {
        screen.top() + 40.0
    };
    let width = layout.size.x + pad * 2.0 + scroll_room;
    let height = (screen.bottom() - top - 8.0).max(160.0);
    let pos = pos2(pos_x, top);
    let mut picked = None;
    let mut hovered = None;
    let area = egui::Area::new(Id::unique("slide_designs_panel"))
        .order(Order::Foreground)
        // Without this an area starts with egui's small default height.
        .default_size(vec2(width, height))
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .inner_margin(egui::Margin::same(pad as i8))
                .show(ui, |ui| {
                    ui.set_width(layout.size.x + scroll_room);
                    ui.label(
                        egui::RichText::new(tl!("Slide designs"))
                            .strong()
                            .size(14.0),
                    );
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .id_salt("slide_designs_scroll")
                        .max_height((height - pad * 2.0 - title_room).min(layout.size.y))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let (all, _) = ui.allocate_exact_size(layout.size, Sense::hover());
                            let p = palette(ui.ctx());
                            for (at, text) in &layout.headings {
                                let at = all.min + at.to_vec2();
                                ui.painter().text(
                                    at + vec2(0.0, 2.0),
                                    Align2::LEFT_TOP,
                                    text,
                                    FontId::proportional(12.0),
                                    p.text_secondary,
                                );
                            }
                            for (i, entry) in entries.iter().enumerate() {
                                let Some(rect) = layout.tiles.get(i) else {
                                    continue;
                                };
                                let rect = rect.translate(all.min.to_vec2());
                                let id = Id::unique(("slide_design_tile", &entry.id));
                                let look = TileLook {
                                    current: current == Some(i),
                                    selected: false,
                                    blocked: blocked.get(i).and_then(Option::as_deref),
                                    schematic: false,
                                };
                                let response = draw_tile(editor, ui, rect, id, entry, look);
                                if editor.ui.design_gallery.cursor == i
                                    && editor.ui.design_gallery.focus_cursor
                                {
                                    response.request_focus();
                                    response.scroll_to_me(None);
                                    editor.ui.design_gallery.focus_cursor = false;
                                }
                                if response.has_focus() {
                                    // Not while the keyboard is moving focus to a later tile.
                                    if !editor.ui.design_gallery.focus_cursor {
                                        editor.ui.design_gallery.cursor = i;
                                    }
                                    ui.memory_mut(|m| {
                                        m.set_focus_lock_filter(
                                            id,
                                            egui::EventFilter {
                                                tab: true,
                                                horizontal_arrows: true,
                                                vertical_arrows: true,
                                                escape: true,
                                            },
                                        );
                                    });
                                }
                                if look.blocked.is_none() {
                                    if response.clicked() {
                                        picked = Some(entry.id.clone());
                                    } else if response.hovered() {
                                        hovered = Some(entry.id.clone());
                                    }
                                }
                            }
                        });
                });
        });
    // A click outside the panel and its button closes it.
    let outside = ctx.input(|i| {
        i.events.iter().any(|e| {
            matches!(e, Event::PointerButton { pressed: true, pos, .. }
                if !area.response.rect.contains(*pos)
                    && !editor
                        .ui
                        .design_gallery
                        .button
                        .is_some_and(|(_, r)| r.contains(*pos)))
        })
    });
    if let Some(design) = picked {
        editor.ui.hover_preview.clear();
        crate::slides::apply_layout(editor, &design);
        close(editor, Some(ctx));
    } else if outside {
        close(editor, None);
    } else if let Some(design) = hovered
        && !cfg!(target_arch = "wasm32")
    {
        let slide = editor.selection.slide.clone();
        let params = hover_params(editor, &slide, &design);
        let revision = editor.session.revision;
        editor.ui.hover_preview.hover(
            ctx,
            HoverTarget::SlideDesign { design, params },
            revision,
            &slide,
        );
    }
}

/// What a pick of `design` on `slide` sends, for its preview. Kept while the pointer stays,
/// so a picture that is not loaded yet is not decoded again every frame.
pub(crate) fn hover_params(editor: &mut Editor, slide: &str, design: &str) -> serde_json::Value {
    let revision = editor.session.revision;
    let media_fp = crate::canvas::canvas_media_fingerprint(&editor.media);
    if let Some(cache) = editor.ui.design_gallery.hover_params.as_ref()
        && cache.revision == revision
        && cache.media_fp == media_fp
        && cache.slide == slide
        && cache.design == design
    {
        return cache.params.clone();
    }
    let params = crate::slides::design_params(editor, &[slide.to_owned()], design);
    editor.ui.design_gallery.hover_params = Some(HoverParamsCache {
        revision,
        media_fp,
        slide: slide.to_owned(),
        design: design.to_owned(),
        params: params.clone(),
    });
    params
}

/// Load the number formats that count messages need, off the interface thread: the first load
/// takes long enough to be felt when the panel first gives a reason with a number in it.
pub(crate) fn warm_counts() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            // Without the thread the first count loads them, as before.
            let _ = std::thread::Builder::new()
                .name("count-formats".to_owned())
                .spawn(|| {
                    let _ = crate::i18n::I18N.format();
                });
        });
    }
}

/// The designs for choosing a new slide: every built-in one, all enabled.
fn new_slide_entries(editor: &mut Editor) -> Vec<DesignEntry> {
    data(editor).map_or_else(Vec::new, |d| {
        d.entries.iter().filter(|e| e.builtin).cloned().collect()
    })
}

/// A grid of the built-in designs for a new slide, `columns` wide; returns the one clicked.
pub(crate) fn new_slide_grid(editor: &mut Editor, ui: &mut Ui, columns: usize) -> Option<String> {
    let entries = new_slide_entries(editor);
    let layout = grid(&entries, columns, TILE_W);
    let (all, _) = ui.allocate_exact_size(layout.size, Sense::hover());
    let p = palette(ui.ctx());
    for (at, text) in &layout.headings {
        ui.painter().text(
            all.min + at.to_vec2() + vec2(0.0, 2.0),
            Align2::LEFT_TOP,
            text,
            FontId::proportional(12.0),
            p.text_secondary,
        );
    }
    let mut picked = None;
    for (i, entry) in entries.iter().enumerate() {
        let Some(rect) = layout.tiles.get(i) else {
            continue;
        };
        let id = ui.scope_id().with(("new_slide_design", &entry.id));
        let rect = rect.translate(all.min.to_vec2());
        if draw_tile(editor, ui, rect, id, entry, TileLook::default()).clicked() {
            picked = Some(entry.id.clone());
        }
    }
    picked
}

/// Draw a design's thumbnail by itself (the Insert Slide dialog).
pub(crate) fn paint_design(editor: &mut Editor, ui: &Ui, area: Rect, id: &str) {
    if data(editor).is_none() {
        close(editor, None);
        return;
    }
    let layout = editor
        .ui
        .design_gallery
        .data
        .as_ref()
        .and_then(|d| d.entries.iter().find(|e| e.id == id))
        .map(|e| e.layout.clone());
    if let Some(layout) = layout {
        paint_layout(editor, ui, area, &layout, false);
    }
}

/// How many slides use a layout of the built-in design `key`.
pub(crate) fn uses(course: &Course, key: &str) -> usize {
    course
        .slides()
        .filter(|s| s.master.as_deref().and_then(builtin_design_key) == Some(key))
        .count()
}
