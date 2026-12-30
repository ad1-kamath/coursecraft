//! How a slide becomes one column on a phone held upright. The rules are in
//! `docs/spec/triggers.md`, "Phone layout"; this is the only place that applies them.
//!
//! [`phone_plan`] sorts what shows on a slide into blocks, in the order they are read, and
//! [`place_blocks`] gives them their frames in a column of some width. Neither draws, measures
//! text or knows the runtime: the caller says which objects show and how tall a text is.

mod check;
mod uses;

use std::collections::{HashMap, HashSet};

pub use check::{phone_bad_orders, phone_hidden_videos, phone_hidden_way_on, phone_tight_labels};
use uses::Uses;

use crate::design::frames_in_reading_order;
use crate::question_layout::{
    has_own_prompt, kind_has_placeable_choices, question_layout, row_metrics,
};
use crate::{
    Course, Event, Layer, LayerPresentation, Object, ObjectKind, Orientation, QuestionKind, Rect,
    ShapeKind, Slide, TextDirection, TextRun, language_is_right_to_left,
};

/// A window narrower than this many points, and taller than wide, shows the column.
pub const PHONE_WINDOW_POINTS: f32 = 600.0;
/// The column is drawn as a slide this many points wide would be.
const SLIDE_POINTS: f32 = 860.0;
/// Text of a text box is never smaller or larger than this, in points.
const TEXT_POINTS: (f32, f32) = (14.0, 32.0);
const MARGIN_POINTS: f32 = 16.0;
const GAP_POINTS: f32 = 12.0;
/// The least height of an answer: a finger must hit it.
const ANSWER_POINTS: f32 = 44.0;

/// Objects that overlap by this share of the smaller one stay together.
const OVERLAP: f32 = 0.2;
/// A picture or shape that covers this share of the slide is its background.
const BACKGROUND: f32 = 0.9;
/// A rectangle this wide, as a share of the slide, is a card also around one block.
const CARD_WIDTH: f32 = 0.4;
/// One block this wide, as a share of the slide, leaves nothing to reflow.
const WHOLE_SLIDE: f32 = 0.8;
/// Cards inside cards, and cards looked at on one slide: more than an author makes.
const MAX_CARD_DEPTH: usize = 6;
const MAX_CARDS: usize = 40;
/// Larger coordinates are no place on a slide.
const MAX_COORDINATE: f32 = 1.0e6;

/// Whether a window of this size, in points, is a phone held upright.
#[must_use]
pub fn is_phone_window(width: f32, height: f32) -> bool {
    width.is_finite()
        && height.is_finite()
        && width > 0.0
        && width < PHONE_WINDOW_POINTS
        && height > width
}

/// The sizes of a column, in slide units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhoneMetrics {
    /// Slide units to one point.
    pub unit: f32,
    /// The window's width.
    pub width: f32,
    pub margin: f32,
    pub gap: f32,
    pub min_text: f32,
    pub max_text: f32,
    pub min_answer: f32,
}

impl PhoneMetrics {
    /// The sizes for a slide `slide_width` wide in a window of `window_points`.
    #[must_use]
    pub fn new(slide_width: f32, window_points: f32) -> Self {
        let slide_width = if slide_width.is_finite() && slide_width > 0.0 {
            slide_width.min(MAX_COORDINATE)
        } else {
            1280.0
        };
        let window = if window_points.is_finite() {
            window_points.clamp(1.0, PHONE_WINDOW_POINTS * 10.0)
        } else {
            PHONE_WINDOW_POINTS
        };
        let unit = slide_width / SLIDE_POINTS;
        Self {
            unit,
            width: window * unit,
            margin: MARGIN_POINTS.min(window * 0.1) * unit,
            gap: GAP_POINTS * unit,
            min_text: TEXT_POINTS.0 * unit,
            max_text: TEXT_POINTS.1 * unit,
            min_answer: ANSWER_POINTS * unit,
        }
    }

    /// The width of a block that fills the column.
    #[must_use]
    pub fn column(&self) -> f32 {
        (self.width - 2.0 * self.margin).max(1.0)
    }

    /// The size a text box on its own shows a text of `size` in.
    #[must_use]
    pub fn text_size(&self, size: f32) -> f32 {
        if size.is_finite() {
            size.clamp(self.min_text, self.max_text)
        } else {
            self.min_text
        }
    }
}

/// Why objects are drawn as they stand on the slide instead of reflowing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PhoneWhy {
    /// They overlap, belong together, or have nothing that reflows.
    Together,
    /// A trigger looks at whether they touch.
    Compared,
    /// An object travels a motion path.
    MotionPath,
    /// The learner drags objects onto targets.
    Dragged,
}

/// What a block is, which says how it takes its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneBlockKind {
    /// A text box on its own: the column's whole width, as tall as its text.
    Text,
    /// A control: narrower when it must be, always as tall as on the slide.
    Control,
    /// Drawn as on the slide, scaled as a whole.
    Whole(PhoneWhy),
    /// A rectangle behind the blocks in [`PhoneBlock::inner`].
    Card,
    /// The question's prompt and answers.
    Question,
}

/// Something that takes its own place in the column.
#[derive(Debug, Clone, PartialEq)]
pub struct PhoneBlock {
    pub kind: PhoneBlockKind,
    /// The objects drawn with this block. Empty for the question.
    pub objects: Vec<String>,
    /// Where they stand on the slide, with every place they can move to.
    pub frame: Rect,
    /// The smallest text in the block, in slide units.
    pub smallest_text: Option<f32>,
    /// What a card holds, in order.
    pub inner: Vec<PhoneBlock>,
    /// The master's object that is drawn behind the block.
    pub ground: Option<String>,
}

/// A layer that stands over the column.
#[derive(Debug, Clone, PartialEq)]
pub struct PhoneSheet {
    pub layer: String,
    /// Whether the column under it keeps still while the sheet is open.
    pub modal: bool,
    /// Objects of the layer that fill the window behind the sheet.
    pub background: Vec<String>,
    pub blocks: Vec<PhoneBlock>,
}

/// What shows of a slide, sorted for the column.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PhonePlan {
    pub blocks: Vec<PhoneBlock>,
    /// Objects of the slide that fill the window behind the column.
    pub background: Vec<String>,
    /// Objects of the masters that do the same.
    pub master_background: Vec<String>,
    /// The objects of the backgrounds, those of the sheets too, that the learner can use.
    pub usable: Vec<String>,
    /// The open layers that stand over the column, back to front.
    pub sheets: Vec<PhoneSheet>,
}

/// Why a slide shows whole on a phone although the column is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneFallback {
    /// A spotlight darkens the slide around some place of it.
    Spotlight,
    /// The learner can put an object anywhere on the slide.
    FreeDrag,
    /// Nothing of the base layer shows.
    Empty,
    /// All that shows belongs together and is about as wide as the slide.
    OneBlock,
    /// What stands on a picture that covers the slide would be too small to touch.
    SmallTargets,
}

impl PhoneFallback {
    /// The reason in words, after "because".
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Spotlight => "it has a spotlight",
            Self::FreeDrag => "an object can be dragged anywhere on it",
            Self::Empty => "nothing but a background shows on its base layer",
            Self::OneBlock => "everything on it overlaps or belongs together",
            Self::SmallTargets => "what stands on its picture would be too small to touch",
        }
    }
}

/// The corners of a frame, turned frames included.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl Area {
    fn of(frame: Rect, rotation: f32) -> Option<Self> {
        let ok = [frame.x, frame.y, frame.w, frame.h]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= MAX_COORDINATE);
        if !ok || frame.w < 0.0 || frame.h < 0.0 || (frame.w == 0.0 && frame.h == 0.0) {
            return None;
        }
        let (mut half_w, mut half_h) = (frame.w * 0.5, frame.h * 0.5);
        let (cx, cy) = (frame.x + half_w, frame.y + half_h);
        if rotation.is_finite() && rotation % 360.0 != 0.0 {
            let (sin, cos) = rotation.to_radians().sin_cos();
            (half_w, half_h) = (
                half_w * cos.abs() + half_h * sin.abs(),
                half_w * sin.abs() + half_h * cos.abs(),
            );
        }
        Some(Self {
            x0: cx - half_w,
            y0: cy - half_h,
            x1: cx + half_w,
            y1: cy + half_h,
        })
    }

    fn w(self) -> f32 {
        (self.x1 - self.x0).max(0.0)
    }

    fn h(self) -> f32 {
        (self.y1 - self.y0).max(0.0)
    }

    /// A line has a size too, or it would belong to nothing.
    fn size(self) -> f32 {
        self.w().max(1.0) * self.h().max(1.0)
    }

    fn union(self, other: Self) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    fn moved(self, x: f32, y: f32) -> Self {
        Self {
            x0: self.x0 + x,
            y0: self.y0 + y,
            x1: self.x1 + x,
            y1: self.y1 + y,
        }
    }

    /// The size of what both cover; 0 when they do not touch.
    fn common(self, other: Self) -> f32 {
        let w = self.x1.min(other.x1) - self.x0.max(other.x0);
        let h = self.y1.min(other.y1) - self.y0.max(other.y0);
        // Two frames that only touch share nothing; a line has no width to share.
        let apart = |both: f32, a: f32, b: f32| both < 0.0 || (both == 0.0 && a > 0.0 && b > 0.0);
        if apart(w, self.w(), other.w()) || apart(h, self.h(), other.h()) {
            return 0.0;
        }
        w.max(1.0) * h.max(1.0)
    }

    fn overlaps(self, other: Self) -> bool {
        self.common(other) >= OVERLAP * self.size().min(other.size())
    }

    fn holds_middle_of(self, other: Self) -> bool {
        let (x, y) = ((other.x0 + other.x1) * 0.5, (other.y0 + other.y1) * 0.5);
        (self.x0..=self.x1).contains(&x) && (self.y0..=self.y1).contains(&y)
    }

    fn rect(self) -> Rect {
        Rect {
            x: self.x0,
            y: self.y0,
            w: self.w(),
            h: self.h(),
        }
    }
}

/// Something that shows: an object, or the question's prompt and answers.
#[derive(Clone, Copy)]
struct Node<'a> {
    object: Option<&'a Object>,
    area: Area,
    focus: Option<u32>,
}

/// What a layout is made from.
struct Maker<'a> {
    slide_size: (f32, f32),
    right_to_left: bool,
    nodes: Vec<Node<'a>>,
    /// Nodes that stay together whatever their frames, and why.
    links: Vec<(usize, usize, PhoneWhy)>,
    /// The nodes with a link, and the strongest reason of their links.
    linked: HashMap<usize, PhoneWhy>,
    /// Whether the author's places on phones move blocks.
    respect_orders: bool,
    /// Whether `keep_with_next` joins adjacent blocks into one.
    join_kept: bool,
}

/// The plain text sizes of an object, the smallest of them.
fn smallest_text(object: &Object) -> Option<f32> {
    fn least(style: f32, runs: &[TextRun]) -> f32 {
        if runs.is_empty() {
            return style;
        }
        runs.iter()
            .filter(|run| !run.text.trim().is_empty())
            .map(|run| run.size.unwrap_or(style))
            .fold(f32::INFINITY, f32::min)
    }
    let size = match &object.kind {
        ObjectKind::Text {
            text, style, runs, ..
        } if !text.trim().is_empty() => least(style.size, runs),
        ObjectKind::Shape { text: Some(t), .. } if !t.text.trim().is_empty() => {
            least(t.style.size, &t.runs)
        }
        ObjectKind::Path { path } => match &path.text {
            Some(t) if !t.text.trim().is_empty() => least(t.style.size, &t.runs),
            _ => return None,
        },
        ObjectKind::Button { label, style, .. } if !label.trim().is_empty() => {
            style.as_ref().map_or(20.0, |style| style.size)
        }
        ObjectKind::Table { rows, .. } => rows
            .iter()
            .flat_map(|row| &row.cells)
            .filter(|cell| !cell.text.trim().is_empty())
            .map(|cell| least(cell.style.size, &cell.runs))
            .fold(f32::INFINITY, f32::min),
        ObjectKind::Chart { text_size, .. } => match text_size {
            Some(size) if size.is_finite() && *size > 0.0 => *size,
            // The size a chart takes by itself, as it is drawn.
            _ => (object.frame.h.min(object.frame.w * 0.65) * 0.047).clamp(8.5, 19.0),
        },
        ObjectKind::Timer { style, .. } => style.size,
        _ => return None,
    };
    (size.is_finite() && size > 0.0).then_some(size)
}

fn has_state_frame(object: &Object) -> bool {
    object.states.iter().any(|state| state.frame.is_some())
}

/// A text box whose text can wrap again.
fn is_flowing_text(object: &Object) -> bool {
    matches!(&object.kind, ObjectKind::Text { style, .. } if style.direction == TextDirection::Horizontal)
        && object.rotation.abs() < 0.01
        && !object.flip_h
        && !object.flip_v
        && !has_state_frame(object)
}

fn is_control(object: &Object) -> bool {
    let wide = match &object.kind {
        ObjectKind::Button { .. }
        | ObjectKind::TextEntry { .. }
        | ObjectKind::Checkbox { .. }
        | ObjectKind::RadioGroup { .. }
        | ObjectKind::Timer { .. }
        | ObjectKind::ProgressMeter { .. } => true,
        ObjectKind::Slider { orientation, .. } => *orientation == Orientation::Horizontal,
        _ => false,
    };
    wide && object.rotation.abs() < 0.01 && !has_state_frame(object)
}

/// A rectangle that may stand behind other blocks at any size.
fn is_plain_rectangle(object: &Object) -> bool {
    let ObjectKind::Shape { shape, text, .. } = &object.kind else {
        return false;
    };
    matches!(shape, ShapeKind::Rectangle | ShapeKind::RoundedRectangle)
        && text.as_ref().is_none_or(|text| text.text.trim().is_empty())
        && object.rotation.abs() < 0.01
        && object.motion_paths.is_empty()
        && !has_state_frame(object)
}

fn is_picture(object: &Object) -> bool {
    matches!(object.kind, ObjectKind::Image { .. }) && object.rotation.abs() < 0.01
}

/// Whether the object can be stretched over the window behind everything.
fn is_background(object: &Object, slide: (f32, f32)) -> bool {
    if !(is_plain_rectangle(object) || (is_picture(object) && object.motion_paths.is_empty())) {
        return false;
    }
    let window = Area {
        x0: 0.0,
        y0: 0.0,
        x1: slide.0,
        y1: slide.1,
    };
    Area::of(object.frame, 0.0)
        .is_some_and(|area| area.common(window) >= BACKGROUND * window.size())
}

/// Every place `object` stands in or travels through.
fn reach(object: &Object) -> Option<Area> {
    let area = Area::of(object.frame, object.rotation)?;
    let mut all = area;
    for state in object.states.iter().filter_map(|state| state.frame) {
        if let Some(there) = Area::of(state, object.rotation) {
            all = all.union(there);
        }
    }
    for path in &object.motion_paths {
        let controls = path.controls.iter().flatten().flatten();
        for point in path.points.iter().chain(controls) {
            let (x, y) = if path.relative {
                (point.x, point.y)
            } else {
                (point.x - object.frame.x, point.y - object.frame.y)
            };
            if x.is_finite() && y.is_finite() && x.abs().max(y.abs()) <= MAX_COORDINATE {
                all = all.union(area.moved(x, y));
            }
        }
    }
    Some(all)
}

/// Whether `object` never comes onto the slide, such as a text parked beside it for a screen
/// reader.
#[must_use]
pub fn phone_beside_slide(course: &Course, object: &Object) -> bool {
    let maker = Maker::new(course, true, true);
    let window = Area {
        x0: 0.0,
        y0: 0.0,
        x1: maker.slide_size.0,
        y1: maker.slide_size.1,
    };
    reach(object).is_some_and(|area| area.common(window) <= 0.0)
}

struct Groups(Vec<usize>);

impl Groups {
    fn find(&mut self, mut i: usize) -> usize {
        while let Some(&up) = self.0.get(i) {
            if up == i {
                break;
            }
            // Point past the parent, so long chains grow short.
            let next = self.0.get(up).copied().unwrap_or(up);
            if let Some(slot) = self.0.get_mut(i) {
                *slot = next;
            }
            i = next;
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        let (low, high) = (a.min(b), a.max(b));
        if let Some(slot) = self.0.get_mut(high) {
            *slot = low;
        }
    }
}

impl<'a> Maker<'a> {
    fn new(course: &Course, respect_orders: bool, join_kept: bool) -> Self {
        let size = course.slide_size;
        Self {
            slide_size: (size.w.max(1) as f32, size.h.max(1) as f32),
            right_to_left: course
                .slides_language()
                .and_then(crate::normalize_language_tag)
                .as_deref()
                .is_some_and(language_is_right_to_left),
            nodes: Vec::new(),
            links: Vec::new(),
            linked: HashMap::new(),
            respect_orders,
            join_kept,
        }
    }

    fn area(&self, node: usize) -> Option<Area> {
        self.nodes.get(node).map(|node| node.area)
    }

    /// Take `objects` in, bottom first, and give back their nodes.
    fn take(&mut self, slide: &Slide, objects: &[&'a Object]) -> Vec<usize> {
        let first = self.nodes.len();
        let window = Area {
            x0: 0.0,
            y0: 0.0,
            x1: self.slide_size.0,
            y1: self.slide_size.1,
        };
        let panels: HashMap<&str, Area> = objects
            .iter()
            .filter(|o| matches!(o.kind, ObjectKind::ScrollPanel { .. }))
            .filter_map(|o| Some((o.id.as_str(), reach(o)?)))
            .collect();
        for &object in objects {
            if matches!(
                object.kind,
                ObjectKind::Audio { .. } | ObjectKind::Spotlight { .. }
            ) {
                continue;
            }
            let panel = object.panel.as_deref().and_then(|id| panels.get(id));
            let Some(area) = panel.copied().or_else(|| reach(object)) else {
                continue;
            };
            // What the whole slide never shows does not show here.
            if area.common(window) <= 0.0 {
                continue;
            }
            let group = object.group.as_deref().and_then(|id| slide.group(id));
            let focus = match (object.focus_order, group.and_then(|(g, _)| g.focus_order)) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            self.nodes.push(Node {
                object: Some(object),
                area,
                focus,
            });
        }
        (first..self.nodes.len()).collect()
    }

    /// Link the nodes that belong together whatever their frames.
    fn link(&mut self, slide: &Slide) {
        let by_id: HashMap<&str, usize> = self
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, node)| Some((node.object?.id.as_str(), i)))
            .collect();
        let mut links: Vec<(usize, usize, PhoneWhy)> = Vec::new();
        let mut groups: HashMap<&str, usize> = HashMap::new();
        for (i, node) in self.nodes.iter().enumerate() {
            let Some(object) = node.object else {
                continue;
            };
            if let Some(group) = object.group.as_deref() {
                let first = *groups.entry(group).or_insert(i);
                if first != i {
                    links.push((first, i, PhoneWhy::Together));
                }
            }
            let panel = object.panel.as_deref();
            let ends = match &object.kind {
                ObjectKind::Path { path } => [&path.start_glue, &path.end_glue]
                    .map(|end| end.as_ref().map(|end| end.object.as_str())),
                _ => [None, None],
            };
            for id in panel.into_iter().chain(ends.into_iter().flatten()) {
                if let Some(&other) = by_id.get(id) {
                    links.push((i, other, PhoneWhy::Together));
                }
            }
            for id in object.drag.iter().flat_map(|drag| &drag.targets) {
                if let Some(&other) = by_id.get(id.as_str()) {
                    links.push((i, other, PhoneWhy::Dragged));
                }
            }
        }
        if let Some(question) = slide
            .question
            .as_ref()
            .filter(|question| question.kind == QuestionKind::DragDrop)
        {
            let items = question.drag_items.iter().map(|drag| drag.item.as_str());
            let targets = question.drop_targets.iter().map(String::as_str);
            let all: Vec<usize> = items
                .chain(targets)
                .filter_map(|id| by_id.get(id).copied())
                .collect();
            for pair in all.windows(2) {
                if let [a, b] = pair {
                    links.push((*a, *b, PhoneWhy::Dragged));
                }
            }
        }
        for trigger in slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| &layer.triggers))
            .filter(|trigger| !trigger.disabled)
        {
            if let Event::ObjectsIntersect { a, b } | Event::ObjectsStopIntersecting { a, b } =
                &trigger.when
                && let (Some(&a), Some(&b)) = (by_id.get(a.as_str()), by_id.get(b.as_str()))
            {
                links.push((a, b, PhoneWhy::Compared));
            }
        }
        for (a, b, why) in &links {
            for node in [a, b] {
                let known = self.linked.entry(*node).or_insert(*why);
                *known = (*known).max(*why);
            }
        }
        self.links = links;
    }

    /// The nodes that stay together, each cluster bottom first.
    fn clusters(&self, nodes: &[usize]) -> Vec<Vec<usize>> {
        let mut groups = Groups((0..self.nodes.len()).collect());
        let here: HashSet<usize> = nodes.iter().copied().collect();
        for (a, b, _) in &self.links {
            if here.contains(a) && here.contains(b) {
                groups.join(*a, *b);
            }
        }
        // From the top down, so that each node meets only those that reach its height.
        let mut by_top: Vec<(usize, Area)> = nodes
            .iter()
            .filter(|&&i| self.nodes.get(i).is_some_and(|node| node.object.is_some()))
            .filter_map(|&i| Some((i, self.area(i)?)))
            .collect();
        by_top.sort_by(|a, b| a.1.y0.total_cmp(&b.1.y0));
        for (at, (i, area)) in by_top.iter().enumerate() {
            for (j, other) in by_top.iter().skip(at + 1) {
                if other.y0 > area.y1 {
                    break;
                }
                if area.overlaps(*other) {
                    groups.join(*i, *j);
                }
            }
        }
        let mut out: Vec<Vec<usize>> = Vec::new();
        let mut at: HashMap<usize, usize> = HashMap::new();
        for &i in nodes {
            let root = groups.find(i);
            let slot = *at.entry(root).or_insert_with(|| {
                out.push(Vec::new());
                out.len() - 1
            });
            if let Some(cluster) = out.get_mut(slot) {
                cluster.push(i);
            }
        }
        out
    }

    /// The blocks of `nodes`, in the order they are read.
    fn blocks(&self, nodes: &[usize], depth: usize) -> Vec<PhoneBlock> {
        let mut rest: Vec<usize> = nodes.to_vec();
        let mut made: Vec<(PhoneBlock, Keys)> = Vec::new();
        if depth < MAX_CARD_DEPTH {
            let mut cards: Vec<(usize, Area)> = nodes
                .iter()
                .filter(|i| !self.linked.contains_key(*i))
                .filter_map(|&i| {
                    let node = self.nodes.get(i)?;
                    let object = node.object.filter(|o| is_plain_rectangle(o))?;
                    object.drag.is_none().then_some((i, node.area))
                })
                .collect();
            cards.sort_by(|a, b| b.1.size().total_cmp(&a.1.size()));
            for (card, area) in cards.into_iter().take(MAX_CARDS) {
                if !rest.contains(&card) {
                    continue;
                }
                let held: Vec<usize> = rest
                    .iter()
                    .copied()
                    .filter(|&i| i > card)
                    .filter(|&i| {
                        self.area(i)
                            .is_some_and(|other| area.common(other) >= 0.5 * other.size())
                    })
                    .collect();
                if held.is_empty() || self.tied_outside(&held, &rest) {
                    continue;
                }
                let wide = area.w() >= CARD_WIDTH * self.slide_size.0;
                if !wide && self.clusters(&held).len() < 2 {
                    continue;
                }
                rest.retain(|i| *i != card && !held.contains(i));
                let keys = self.keys(&held).with(self.keys(&[card]));
                let object = self.nodes.get(card).and_then(|node| node.object);
                made.push((
                    PhoneBlock {
                        kind: PhoneBlockKind::Card,
                        objects: object.iter().map(|o| o.id.clone()).collect(),
                        frame: area.rect(),
                        smallest_text: None,
                        inner: self.blocks(&held, depth + 1),
                        ground: None,
                    },
                    keys,
                ));
            }
        }
        for cluster in self.clusters(&rest) {
            if let Some(block) = self.block(&cluster) {
                made.push((block, self.keys(&cluster)));
            }
        }
        self.in_order(made)
    }

    /// Whether a node of `held` belongs with one of `all` that is not held.
    fn tied_outside(&self, held: &[usize], all: &[usize]) -> bool {
        if held.iter().all(|i| !self.linked.contains_key(i)) {
            return false;
        }
        let held: HashSet<usize> = held.iter().copied().collect();
        let all: HashSet<usize> = all.iter().copied().collect();
        self.links.iter().any(|(a, b, _)| {
            held.contains(a) != held.contains(b) && all.contains(a) && all.contains(b)
        })
    }

    fn keys(&self, nodes: &[usize]) -> Keys {
        let mut keys = Keys::default();
        for node in nodes.iter().filter_map(|&i| self.nodes.get(i)) {
            let phone = node.object.and_then(|o| o.phone).unwrap_or_default();
            keys = keys.with(Keys {
                focus: node.focus,
                order: phone.order,
                keep_with_next: phone.keep_with_next,
            });
        }
        keys
    }

    fn block(&self, cluster: &[usize]) -> Option<PhoneBlock> {
        let members: Vec<Node<'_>> = cluster
            .iter()
            .filter_map(|&i| self.nodes.get(i).copied())
            .collect();
        let area = members.iter().map(|node| node.area).reduce(Area::union)?;
        let objects: Vec<&Object> = members.iter().filter_map(|node| node.object).collect();
        let kind = match objects.as_slice() {
            [] => PhoneBlockKind::Question,
            [one] if one.motion_paths.is_empty() && one.drag.is_none() => {
                if is_flowing_text(one) {
                    PhoneBlockKind::Text
                } else if is_control(one) {
                    PhoneBlockKind::Control
                } else {
                    PhoneBlockKind::Whole(PhoneWhy::Together)
                }
            }
            _ => {
                let mut why = cluster
                    .iter()
                    .filter_map(|node| self.linked.get(node).copied())
                    .max()
                    .unwrap_or(PhoneWhy::Together);
                if objects.iter().any(|o| !o.motion_paths.is_empty()) {
                    why = why.max(PhoneWhy::MotionPath);
                }
                if objects.iter().any(|o| o.drag.is_some()) {
                    why = PhoneWhy::Dragged;
                }
                PhoneBlockKind::Whole(why)
            }
        };
        Some(PhoneBlock {
            kind,
            smallest_text: objects
                .iter()
                .filter_map(|o| smallest_text(o))
                .reduce(f32::min),
            objects: objects.iter().map(|o| o.id.clone()).collect(),
            frame: area.rect(),
            inner: Vec::new(),
            ground: None,
        })
    }

    fn in_order(&self, made: Vec<(PhoneBlock, Keys)>) -> Vec<PhoneBlock> {
        let frames: Vec<Rect> = made.iter().map(|(block, _)| block.frame).collect();
        let mut slots: Vec<Option<(PhoneBlock, Keys)>> = made.into_iter().map(Some).collect();
        let mut blocks: Vec<(PhoneBlock, Keys)> =
            frames_in_reading_order(&frames, self.right_to_left)
                .into_iter()
                .filter_map(|i| slots.get_mut(i)?.take())
                .collect();

        // Blocks with a focus order change places among themselves.
        let places: Vec<usize> = (0..blocks.len())
            .filter(|&i| blocks.get(i).is_some_and(|(_, keys)| keys.focus.is_some()))
            .collect();
        let mut focused: Vec<(PhoneBlock, Keys)> = places
            .iter()
            .filter_map(|&i| blocks.get(i).cloned())
            .collect();
        focused.sort_by_key(|(_, keys)| keys.focus);
        for (place, block) in places.into_iter().zip(focused) {
            if let Some(slot) = blocks.get_mut(place) {
                *slot = block;
            }
        }

        // The author's own places last, so that nothing moves them.
        let blocks = if self.respect_orders {
            let (mut placed, mut blocks): (Vec<_>, Vec<_>) = blocks
                .into_iter()
                .partition(|(_, keys)| keys.order.is_some());
            placed.sort_by_key(|(_, keys)| keys.order);
            for block in placed {
                let place = usize::from(block.1.order.unwrap_or(1)).saturating_sub(1);
                blocks.insert(place.min(blocks.len()), block);
            }
            blocks
        } else {
            blocks
        };

        if !self.join_kept {
            return blocks.into_iter().map(|(block, _)| block).collect();
        }

        let mut out: Vec<PhoneBlock> = Vec::with_capacity(blocks.len());
        let mut keep = false;
        for (block, keys) in blocks {
            match out.last_mut() {
                Some(last) if keep && last.keeps(&block) => last.join(block),
                _ => out.push(block),
            }
            keep = keys.keep_with_next;
        }
        out
    }
}

/// What gives a block another place than its frame.
#[derive(Debug, Clone, Copy, Default)]
struct Keys {
    focus: Option<u32>,
    order: Option<u16>,
    keep_with_next: bool,
}

impl Keys {
    fn with(self, other: Self) -> Self {
        Self {
            focus: match (self.focus, other.focus) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            },
            order: match (self.order, other.order) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            },
            keep_with_next: self.keep_with_next || other.keep_with_next,
        }
    }
}

impl PhoneBlock {
    /// Whether `next` can be drawn as one with this block.
    fn keeps(&self, next: &Self) -> bool {
        let plain =
            |kind: PhoneBlockKind| !matches!(kind, PhoneBlockKind::Card | PhoneBlockKind::Question);
        plain(self.kind) && plain(next.kind)
    }

    fn join(&mut self, next: Self) {
        let why = |kind: PhoneBlockKind| match kind {
            PhoneBlockKind::Whole(why) => why,
            _ => PhoneWhy::Together,
        };
        self.kind = PhoneBlockKind::Whole(why(self.kind).max(why(next.kind)));
        self.objects.extend(next.objects);
        self.smallest_text = match (self.smallest_text, next.smallest_text) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let x = self.frame.x.min(next.frame.x);
        let y = self.frame.y.min(next.frame.y);
        self.frame = Rect {
            x,
            y,
            w: (self.frame.x + self.frame.w).max(next.frame.x + next.frame.w) - x,
            h: (self.frame.y + self.frame.h).max(next.frame.y + next.frame.h) - y,
        };
    }

    /// How much larger the block is drawn in a column of `width`. Only for a block that is
    /// scaled as a whole.
    fn scale(&self, width: f32, metrics: &PhoneMetrics) -> f32 {
        let fits = width / self.frame.w.max(1.0);
        let wanted = self
            .smallest_text
            .map_or(1.0, |size| (metrics.min_text / size).max(1.0));
        fits.min(wanted).clamp(1.0e-3, 1.0e3)
    }
}

impl PhoneBlock {
    /// How much larger the text of a block is drawn that keeps its author's sizes.
    fn text_scale(&self, width: f32, metrics: &PhoneMetrics) -> Option<f32> {
        match self.kind {
            // A control that is made narrower keeps the size of its text.
            PhoneBlockKind::Control if self.frame.w > width => Some(1.0),
            PhoneBlockKind::Control | PhoneBlockKind::Whole(_) => Some(self.scale(width, metrics)),
            PhoneBlockKind::Text | PhoneBlockKind::Card | PhoneBlockKind::Question => None,
        }
    }
}

/// The part of the slide the question's own prompt and answers take, if it draws any.
fn question_area(slide: &Slide, size: (f32, f32)) -> Option<Area> {
    let question = slide.question.as_ref()?;
    let layout = question_layout(slide, size.0, size.1, &[])?;
    let mut areas: Vec<Option<Area>> = Vec::new();
    let prompt = !has_own_prompt(question);
    if prompt {
        areas.push(Area::of(layout.prompt, 0.0));
    }
    if kind_has_placeable_choices(question.kind) {
        areas.extend(
            layout
                .choices
                .iter()
                .filter(|slot| slot.object.is_none())
                .map(|slot| Area::of(slot.rect, 0.0)),
        );
    } else {
        let rows = match question.kind {
            QuestionKind::Sequence => question.choices.len(),
            QuestionKind::Matching => question.pairs.len(),
            QuestionKind::WordBank => 3,
            QuestionKind::Essay => 4,
            QuestionKind::FillIn if question.input_object.is_some() => 0,
            QuestionKind::FillIn | QuestionKind::Numeric | QuestionKind::ShortAnswer => 1,
            _ => 0,
        };
        if rows > 0 {
            let (_, stride) = row_metrics(&layout.grid, rows);
            let rows = Rect {
                x: layout.grid.row_x,
                y: layout.grid.row_top,
                w: layout.grid.row_w.max(0.0),
                h: stride * rows as f32,
            };
            areas.push(Area::of(rows, 0.0));
        }
    }
    areas.into_iter().flatten().reduce(Area::union)
}

/// Whether `layer`, with `objects` showing, stands over what is under it.
fn is_sheet(layer: &Layer, objects: &[&Object], under: &[Area], slide: (f32, f32)) -> bool {
    if layer.presentation == LayerPresentation::Dialog {
        return true;
    }
    if under.is_empty() {
        return false;
    }
    if objects.first().is_some_and(|o| is_background(o, slide)) {
        return true;
    }
    let areas: Vec<(&Object, Area)> = objects
        .iter()
        .filter_map(|o| Some((*o, Area::of(o.frame, o.rotation)?)))
        .collect();
    areas.iter().any(|(object, card)| {
        let others = areas.iter().filter(|(o, _)| o.id != object.id);
        let held = others
            .clone()
            .filter(|(_, a)| card.holds_middle_of(*a))
            .count();
        (is_plain_rectangle(object) || is_picture(object))
            && held > 0
            && 2 * held >= others.count()
            && under.iter().any(|a| card.overlaps(*a))
    })
}

/// The bottom objects that fill the slide, taken off `objects`, which are those of `all` that
/// show. What stands on a picture of the slide itself can also be on one of its `layers`.
fn take_background(
    objects: &mut Vec<&Object>,
    (all, layers): (&[Object], &[Layer]),
    slide: (f32, f32),
    uses: &Uses<'_>,
    usable: &mut Vec<String>,
) -> Vec<String> {
    let count = objects
        .iter()
        .take_while(|o| {
            is_background(o, slide)
                && o.group.is_none()
                && o.panel.is_none()
                && !uses.needs_place(o)
                && !(is_picture(o) && uses.has_things_on(o, all, layers, slide))
        })
        .count();
    let taken: Vec<&Object> = objects.drain(..count).collect();
    usable.extend(
        taken
            .iter()
            .filter(|o| uses.can_use(o))
            .map(|o| o.id.clone()),
    );
    taken.into_iter().map(|o| o.id.clone()).collect()
}

/// Sort what shows of `slide` into blocks.
///
/// `layers` are the open layers from back to front, and `shown` says whether an object of the
/// slide or of an open layer shows. An object that is not on its timeline now must count as
/// shown, or the column would move as time passes.
#[must_use]
pub fn phone_plan(
    course: &Course,
    slide: &Slide,
    layers: &[&str],
    shown: &dyn Fn(&Object) -> bool,
) -> PhonePlan {
    phone_plan_with_orders(course, slide, layers, shown, true, true)
}

/// Whether `object` shows on `slide` at rest when `layers` are open, matching `takes_room`
/// in `Player::at_rest`: objects (or their interactive group) starting hidden, and base
/// objects hidden by an open layer, take no room.
fn shows_at_rest(slide: &Slide, layers: &[&str], object: &Object) -> bool {
    if !shows_at_start(slide, object) {
        return false;
    }
    if slide.objects.iter().any(|base| base.id == object.id)
        && layers.iter().any(|id| {
            slide
                .layer(id)
                .is_some_and(|layer| layer.hides_base_object(&object.id))
        })
    {
        return false;
    }
    true
}

/// [`phone_plan`] for a slide at its first state: the objects that start hidden, and base
/// objects hidden by an open layer, take no room.
#[must_use]
pub fn phone_plan_at_rest(course: &Course, slide: &Slide, layers: &[&str]) -> PhonePlan {
    phone_plan_with_orders(
        course,
        slide,
        layers,
        &|o| shows_at_rest(slide, layers, o),
        true,
        true,
    )
}

/// The blocks of [`phone_plan_at_rest`] before the author's places on phones move them.
#[must_use]
pub fn phone_plan_natural_at_rest(course: &Course, slide: &Slide, layers: &[&str]) -> PhonePlan {
    phone_plan_with_orders(
        course,
        slide,
        layers,
        &|o| shows_at_rest(slide, layers, o),
        false,
        true,
    )
}

/// The blocks of [`phone_plan_at_rest`] before `keep_with_next` joins adjacent blocks.
#[must_use]
pub fn phone_plan_prejoin_at_rest(course: &Course, slide: &Slide, layers: &[&str]) -> PhonePlan {
    phone_plan_with_orders(
        course,
        slide,
        layers,
        &|o| shows_at_rest(slide, layers, o),
        true,
        false,
    )
}

/// The blocks of [`phone_plan_at_rest`] before places on phones move them and before
/// `keep_with_next` joins adjacent blocks.
#[must_use]
pub fn phone_plan_prejoin_natural_at_rest(
    course: &Course,
    slide: &Slide,
    layers: &[&str],
) -> PhonePlan {
    phone_plan_with_orders(
        course,
        slide,
        layers,
        &|o| shows_at_rest(slide, layers, o),
        false,
        false,
    )
}

fn phone_plan_with_orders(
    course: &Course,
    slide: &Slide,
    layers: &[&str],
    shown: &dyn Fn(&Object) -> bool,
    respect_orders: bool,
    join_kept: bool,
) -> PhonePlan {
    let mut maker = Maker::new(course, respect_orders, join_kept);
    let size = maker.slide_size;
    let shows =
        |o: &&Object| !o.is_placeholder() && !o.phone.is_some_and(|phone| phone.hide) && shown(o);
    let mut flow: Vec<&Object> = slide.objects.iter().filter(shows).collect();
    let uses = Uses::of(slide);
    let mut plan = PhonePlan::default();
    let mut usable: Vec<String> = Vec::new();
    plan.background = take_background(
        &mut flow,
        (&slide.objects, &slide.layers),
        size,
        &uses,
        &mut usable,
    );
    let open: Vec<&Layer> = layers.iter().filter_map(|id| slide.layer(id)).collect();
    let question =
        question_area(slide, size).filter(|_| !open.iter().any(|layer| layer.hide_base_objects));
    let mut under: Vec<Area> = flow
        .iter()
        .filter_map(|o| Area::of(o.frame, o.rotation))
        .chain(question)
        .collect();
    let mut sheets: Vec<(&Layer, Vec<String>, Vec<&Object>)> = Vec::new();
    for layer in open {
        let mut objects: Vec<&Object> = layer.objects.iter().filter(shows).collect();
        if is_sheet(layer, &objects, &under, size) {
            let all: (&[Object], &[Layer]) = (&layer.objects, &[]);
            let background = take_background(&mut objects, all, size, &uses, &mut usable);
            sheets.push((layer, background, objects));
            continue;
        }
        if flow.is_empty() && plan.background.is_empty() {
            let all: (&[Object], &[Layer]) = (&layer.objects, &[]);
            plan.background = take_background(&mut objects, all, size, &uses, &mut usable);
        }
        under.extend(objects.iter().filter_map(|o| Area::of(o.frame, o.rotation)));
        flow.extend(objects);
    }

    let mut base = maker.take(slide, &flow);
    if let Some(area) = question {
        base.push(maker.nodes.len());
        maker.nodes.push(Node {
            object: None,
            area,
            focus: None,
        });
    }
    plan.usable = usable;
    let over: Vec<(&Layer, Vec<String>, Vec<usize>)> = sheets
        .into_iter()
        .map(|(layer, background, objects)| (layer, background, maker.take(slide, &objects)))
        .collect();
    maker.link(slide);
    plan.blocks = maker.blocks(&base, 0);
    plan.sheets = over
        .into_iter()
        .map(|(layer, background, nodes)| PhoneSheet {
            layer: layer.id.clone(),
            modal: layer.prevents_base_clicks(),
            background,
            blocks: maker.blocks(&nodes, 0),
        })
        .collect();

    let mut grounds: Vec<(&str, Area)> = Vec::new();
    for object in course
        .slide_masters(slide)
        .into_iter()
        .flat_map(|master| &master.objects)
        .filter(|o| !o.is_placeholder() && o.start_state() != "hidden")
    {
        if is_background(object, size) {
            plan.master_background.push(object.id.clone());
            grounds.clear();
        } else if (is_plain_rectangle(object) || is_picture(object))
            && let Some(area) = Area::of(object.frame, 0.0)
        {
            grounds.push((object.id.as_str(), area));
        }
    }
    for block in &mut plan.blocks {
        if let Some(area) = Area::of(block.frame, 0.0) {
            block.ground = grounds
                .iter()
                .rev()
                .find(|(_, ground)| ground.holds_middle_of(area))
                .map(|(id, _)| (*id).to_owned());
        }
    }
    plan
}

/// Whether an object shows when its slide starts, whatever its timeline says.
fn shows_at_start(slide: &Slide, object: &Object) -> bool {
    let group = object
        .group
        .as_deref()
        .and_then(|id| slide.group(id))
        .filter(|(group, _)| group.interactive);
    match group {
        Some((group, _)) => slide.group_start_state(group) != "hidden",
        None => object.start_state() != "hidden",
    }
}

/// Why `slide` shows whole on a phone, if it does. It does not depend on what the learner
/// has done, so a slide never changes from one layout to the other while it plays.
#[must_use]
pub fn phone_fallback(course: &Course, slide: &Slide) -> Option<PhoneFallback> {
    let mut objects = slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| &layer.objects));
    if objects
        .clone()
        .any(|o| matches!(o.kind, ObjectKind::Spotlight { .. }))
    {
        return Some(PhoneFallback::Spotlight);
    }
    if objects.any(|o| o.drag.as_ref().is_some_and(|drag| drag.targets.is_empty())) {
        return Some(PhoneFallback::FreeDrag);
    }
    let plan = phone_plan(course, slide, &[], &|object| shows_at_start(slide, object));
    let slide_width = course.slide_size.w.max(1) as f32;
    match plan.blocks.as_slice() {
        [] => Some(PhoneFallback::Empty),
        [one]
            if matches!(one.kind, PhoneBlockKind::Whole(_))
                && one.frame.w >= WHOLE_SLIDE * slide_width =>
        {
            Some(PhoneFallback::OneBlock)
        }
        _ if check::touch_gets_too_small(course, slide) => Some(PhoneFallback::SmallTargets),
        _ => None,
    }
}

/// Whether `slide` is asked to show as a column on a phone: by its own setting, else by the
/// course's. [`phone_fallback`] says whether it can.
#[must_use]
pub fn phone_column_wanted(course: &Course, slide: &Slide) -> bool {
    slide
        .player
        .as_ref()
        .and_then(|own| own.phone_layout)
        .unwrap_or(course.player.phone_layout)
        == crate::PhoneLayout::Column
}

/// The objects of the blocks whose text stays smaller than it should be, in a window of
/// `window_points`.
#[must_use]
pub fn phone_small_text(course: &Course, slide: &Slide, window_points: f32) -> Vec<String> {
    fn look(blocks: &[PhoneBlock], width: f32, metrics: &PhoneMetrics, out: &mut Vec<String>) {
        for block in blocks {
            if block.kind == PhoneBlockKind::Card {
                look(
                    &block.inner,
                    (width - 2.0 * metrics.gap).max(1.0),
                    metrics,
                    out,
                );
            } else if let Some(size) = block.smallest_text
                && let Some(scale) = block.text_scale(width, metrics)
                && size * scale < metrics.min_text - 0.01
            {
                out.extend(block.objects.iter().cloned());
            }
        }
    }
    let metrics = PhoneMetrics::new(course.slide_size.w as f32, window_points);
    let plan = phone_plan(course, slide, &[], &|object| shows_at_start(slide, object));
    let mut out = Vec::new();
    look(&plan.blocks, metrics.column(), &metrics, &mut out);
    out
}

/// A block and its frame in the column.
#[derive(Debug, Clone, PartialEq)]
pub struct PhonePlaced<'p> {
    pub block: &'p PhoneBlock,
    pub frame: Rect,
    /// How much larger or smaller its content is drawn; 1 for what reflows.
    pub scale: f32,
}

/// Put `blocks` under each other from `top`, in a column at `x` that is `width` wide.
///
/// `measure` says how tall a text or the question is at a width. Returns the frames, a card
/// before what it holds, and where the last block ends (`top` without blocks).
pub fn place_blocks<'p>(
    blocks: &'p [PhoneBlock],
    (x, top, width): (f32, f32, f32),
    metrics: &PhoneMetrics,
    measure: &mut dyn FnMut(&PhoneBlock, f32) -> f32,
) -> (Vec<PhonePlaced<'p>>, f32) {
    let width = if width.is_finite() {
        width.max(1.0)
    } else {
        1.0
    };
    let mut out: Vec<PhonePlaced<'p>> = Vec::with_capacity(blocks.len());
    let mut y = top;
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            y += metrics.gap;
        }
        let full = |height: f32, scale: f32| PhonePlaced {
            block,
            frame: Rect {
                x,
                y,
                w: width,
                h: if height.is_finite() {
                    height.clamp(1.0, MAX_COORDINATE)
                } else {
                    1.0
                },
            },
            scale,
        };
        match block.kind {
            PhoneBlockKind::Text | PhoneBlockKind::Question => {
                let placed = full(measure(block, width), 1.0);
                y += placed.frame.h;
                out.push(placed);
            }
            PhoneBlockKind::Control if block.frame.w > width => {
                let placed = full(block.frame.h, 1.0);
                y += placed.frame.h;
                out.push(placed);
            }
            PhoneBlockKind::Card => {
                let pad = metrics.gap.min(width * 0.25);
                let (inner, end) = place_blocks(
                    &block.inner,
                    (x + pad, y + pad, width - 2.0 * pad),
                    metrics,
                    measure,
                );
                let placed = full(end + pad - y, 1.0);
                y += placed.frame.h;
                out.push(placed);
                out.extend(inner);
            }
            PhoneBlockKind::Control | PhoneBlockKind::Whole(_) => {
                let scale = block.scale(width, metrics);
                let (w, h) = (block.frame.w * scale, block.frame.h * scale);
                let mut placed = full(h, scale);
                placed.frame.x = x + (width - w) * 0.5;
                placed.frame.w = w;
                y += placed.frame.h;
                out.push(placed);
            }
        }
    }
    (out, y)
}

#[cfg(test)]
#[path = "phone_layout_tests.rs"]
mod tests;
