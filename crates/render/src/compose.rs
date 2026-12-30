//! Slide item composition into drawing items.

use std::collections::{BTreeMap, BTreeSet};

use coursecraft_course::{
    Autofit, ConnectorStyle, Course, DashStyle, FillStyle, HotspotObjectShape, LineEnd, Link,
    MarkerIcon, MarkerLabelSide, MeterStyle, Object, ObjectKind, Orientation, Paragraph, PathPoint,
    PathStyle, PictureFillMode, Question, QuestionKind, ScrollBar, ShapeKind, Slide, TextStyle,
    TimerFormat, Timing, Value, clamp_panel_offset, format_timer_text, is_valid_link_url,
    shape_allows_text,
};
use coursecraft_logic::{MediaPlaybackState, Player};

use crate::color::parse_color;

const FALLBACK_GREY: egui::Color32 = egui::Color32::from_rgb(128, 128, 128);
pub const DEFAULT_BUTTON_COLOR: egui::Color32 = egui::Color32::from_rgb(0x2F, 0x6F, 0xEB);
pub const DEFAULT_TEXT_COLOR: egui::Color32 = egui::Color32::from_rgb(0x1F, 0x1F, 0x1F);

/// Padding around a target label's text on its soft backing pill.
const LABEL_PAD: egui::Vec2 = egui::Vec2::new(4.0, 2.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RowState {
    pub hovered: bool,
    pub focused: bool,
    pub pressed: bool,
    pub selected: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Default)]
pub struct QuestionInteraction<'a> {
    pub hovered: Option<&'a Hit>,
    pub pressed: Option<&'a Hit>,
    pub focused: Option<&'a crate::focus::FocusTarget>,
}

impl QuestionInteraction<'_> {
    // Apply after picking so feedback appears on the same frame, without recomposing objects.
    pub fn apply(&self, items: &mut [DrawItem]) {
        use crate::focus::FocusTarget as F;
        for item in items {
            let hit = &item.hit;
            let (state, focused) = match &mut item.visual {
                Visual::ChoiceRow {
                    state,
                    object_backed: false,
                    ..
                } => (
                    state,
                    matches!(
                        (hit, self.focused),
                        (Hit::Choice(id) | Hit::QuestionChrome(id), Some(F::Choice(f))) if id == f
                    ),
                ),
                Visual::FillIn { state, .. } => (state, matches!(self.focused, Some(F::FillIn))),
                Visual::MatchRow { state, id, .. } => (
                    state,
                    matches!(self.focused, Some(F::MatchRow(f)) if f == id),
                ),
                Visual::WordBankBlank { state, blank, .. } => (
                    state,
                    matches!(self.focused, Some(F::WordBankBlank(f)) if f == blank),
                ),
                Visual::WordBankWord { state, bank, .. } => (
                    state,
                    matches!(self.focused, Some(F::WordBankWord(f)) if f == bank),
                ),
                Visual::SequenceButton {
                    state,
                    up,
                    enabled: true,
                } => (
                    state,
                    matches!(
                        (hit, self.focused),
                        (Hit::SequenceMove { choice, .. } | Hit::QuestionChrome(choice),
                         Some(F::SequenceMove { choice: f, up: u })) if choice == f && u == up
                    ),
                ),
                Visual::SequenceRow { state, id, .. } => {
                    let over = |h: Option<&Hit>| matches!(h, Some(Hit::SequenceMove { choice, .. }) if choice == id);
                    state.hovered = !state.locked && over(self.hovered);
                    state.pressed = !state.locked && over(self.pressed);
                    state.focused = matches!(self.focused, Some(F::SequenceMove { choice, .. }) if choice == id);
                    continue;
                }
                _ => continue,
            };
            state.focused = focused;
            state.hovered = !state.locked && self.hovered == Some(hit);
            state.pressed = !state.locked && self.pressed == Some(hit);
        }
    }
}

/// Hit target of a composed item.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Hit {
    None,
    Object(String),
    Choice(String),
    /// Up or down control on a sequence row. `to` is the destination index.
    SequenceMove {
        choice: String,
        to: usize,
    },
    /// Question chrome that swallows clicks (fill-in, matching, disabled buttons).
    QuestionChrome(String),
    /// The hotspot image, while the question is unlocked. A click places a marker.
    HotspotImage,
    /// A drag item, while the question is unlocked. A press starts a drag.
    DragItem(String),
    /// A word bank blank, by its index in the sentence.
    WordBankBlank(usize),
    /// A word bank word chip, by its index in the authored bank (the correct
    /// words in blank order, then the distractors).
    WordBankWord(usize),
    /// A text link inside an object. A click runs the link instead of the
    /// object's own click triggers.
    TextLink {
        object: String,
        link: Link,
    },
}

/// Placeholder shown in an empty fill-in field.
pub const FILL_IN_PLACEHOLDER: &str = "Type your answer";
/// Placeholder shown until a matching row has a selection.
pub const MATCH_PLACEHOLDER: &str = "Choose…";

/// Resolved presentation of a rich text run.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedTextRun {
    pub text: String,
    pub size: f32,
    pub color: egui::Color32,
    pub bold: bool,
    /// Font weight `100..=900`; `None` draws Bold when `bold`, else Regular.
    pub weight: Option<u16>,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub baseline: coursecraft_course::Baseline,
    /// Extra space after each letter, in points.
    pub letter_spacing: f32,
    /// Font family name. `None` uses the built-in Inter family.
    pub font: Option<String>,
    pub link: Option<Link>,
    /// Background colour behind the glyphs. `None` draws no highlight.
    pub highlight: Option<egui::Color32>,
    /// Draws a soft shadow behind the glyphs.
    pub shadow: bool,
    /// Display-only capitalization (`None`, `AllCaps`, `SmallCaps`).
    pub caps: coursecraft_course::TextCaps,
    /// Underline stroke style (`None` means `Single` when `underline` is true).
    pub underline_style: Option<coursecraft_course::UnderlineStyle>,
    /// Custom underline colour (`None` uses the run colour).
    pub underline_color: Option<egui::Color32>,
}

/// A laid-out link region as fractions of the item's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedLinkRect {
    pub link: Link,
    /// `0..=1` inside the item frame.
    pub rect: egui::Rect,
    /// The link's text, for the keyboard ring and screen readers.
    pub text: String,
    /// Rects with the same group are the lines of one link. Two links with the
    /// same address stay in different groups when anything else separates them.
    pub group: usize,
}

/// The screen rect of the `index`th link in `item`, in the order the runtime
/// lists links (`Player::object_links`).
///
/// A link that wraps lays out one rect per line, so consecutive rects that
/// share a target belong to one link and the result is their union. `None` when
/// the item has no such link.
#[must_use]
pub fn link_group_rect(item: &DrawItem, index: usize) -> Option<egui::Rect> {
    let mut group = 0usize;
    let mut previous: Option<usize> = None;
    let mut union: Option<egui::Rect> = None;
    for link in &item.links {
        if previous.is_some_and(|previous| previous != link.group) {
            group += 1;
        }
        previous = Some(link.group);
        if group > index {
            break;
        }
        if group != index {
            continue;
        }
        let (width, height) = (item.rect.width(), item.rect.height());
        let rect = egui::Rect::from_min_max(
            egui::pos2(
                item.rect.min.x + link.rect.min.x * width,
                item.rect.min.y + link.rect.min.y * height,
            ),
            egui::pos2(
                item.rect.min.x + link.rect.max.x * width,
                item.rect.min.y + link.rect.max.y * height,
            ),
        );
        union = Some(union.map_or(rect, |union| union.union(rect)));
    }
    union
}

/// The four screen corners of the `index`th link in `item`, in the order top
/// left, top right, bottom right, bottom left, after the item's rotation and
/// flips.
///
/// Text, shape and path text is never mirrored: it turns with the object, by
/// the opposite angle under one flip, so the link follows that turn. A table is
/// drawn through the full transform, so its link rotates and then mirrors like
/// [`item_corners`]. `None` when the item has no such link.
#[must_use]
pub fn link_group_corners(item: &DrawItem, index: usize) -> Option<[egui::Pos2; 4]> {
    let rect = link_group_rect(item, index)?;
    let centre = item.rect.center();
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    if matches!(item.visual, Visual::Table(_) | Visual::Chart(_)) {
        return Some(corners.map(|corner| {
            let corner = rotate_point(corner, centre, item.rotation);
            flip_point(corner, centre, item.flip_h, item.flip_v)
        }));
    }
    let turn = if item.flip_h == item.flip_v {
        item.rotation
    } else {
        -item.rotation
    };
    Some(corners.map(|corner| rotate_point(corner, centre, turn)))
}

/// The axis-aligned screen bounds of the `index`th link in `item`, after the
/// item's rotation and flips (see [`link_group_corners`]).
#[must_use]
pub fn link_group_bounds(item: &DrawItem, index: usize) -> Option<egui::Rect> {
    let corners = link_group_corners(item, index)?;
    Some(egui::Rect::from_points(&corners))
}

/// A library icon ready to draw (course-model.md › Icons).
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedIcon {
    /// SVG path data in a 24×24 box.
    pub path: String,
    pub even_odd: bool,
    pub fill: egui::Color32,
    pub outline: Option<ResolvedOutline>,
    pub background: Option<ResolvedIconBackground>,
}

/// The shape behind an icon.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedIconBackground {
    pub shape: coursecraft_course::IconBackgroundShape,
    pub fill: egui::Color32,
    pub outline: Option<ResolvedOutline>,
    /// Fraction of the frame's shorter side, already clamped to `0..=0.4`.
    pub padding: f32,
}

/// Resolved outline of a shape.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedOutline {
    pub color: egui::Color32,
    pub width: f32,
    pub dash: DashStyle,
    pub dash_pattern: Option<Vec<f32>>,
    pub join: coursecraft_course::LineJoin,
    pub miter_limit: Option<f32>,
    pub cap: coursecraft_course::LineCap,
    /// A linear or radial gradient drawn instead of `color`.
    pub gradient: Option<ResolvedFill>,
}

/// Resolved drawn path. Points stay as fractions of the item's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedSubpath {
    pub points: Vec<PathPoint>,
    pub closed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedPath {
    pub points: Vec<PathPoint>,
    pub style: PathStyle,
    pub closed: bool,
    pub subpaths: Vec<ResolvedSubpath>,
    pub fill: Option<egui::Color32>,
    pub fill_style: Option<ResolvedFill>,
    pub outline: Option<ResolvedOutline>,
    pub start_end: LineEnd,
    pub end_end: LineEnd,
    pub connector: Option<ConnectorStyle>,
    pub text: Option<ResolvedShapeText>,
}

/// Resolved text carried inside a shape.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedShapeText {
    pub runs: Vec<ResolvedTextRun>,
    pub align: coursecraft_course::Align,
    pub valign: coursecraft_course::VAlign,
    pub paragraphs: Vec<Paragraph>,
    pub autofit: Autofit,
    pub wrap: bool,
    pub insets: Option<coursecraft_course::TextInsets>,
    pub direction: coursecraft_course::TextDirection,
    pub columns: u8,
    pub column_gap: f32,
}

/// Resolved whole-label text style carried by a button.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedButtonTextStyle {
    pub font: String,
    pub size: f32,
    pub color: egui::Color32,
    pub bold: bool,
    pub weight: Option<u16>,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub baseline: coursecraft_course::Baseline,
    pub letter_spacing: f32,
    pub align: coursecraft_course::Align,
    pub valign: coursecraft_course::VAlign,
    pub wrap: bool,
    pub insets: Option<coursecraft_course::TextInsets>,
    pub direction: coursecraft_course::TextDirection,
    pub caps: coursecraft_course::TextCaps,
    pub underline_style: Option<coursecraft_course::UnderlineStyle>,
    pub underline_color: Option<egui::Color32>,
}

/// Resolved text carried inside one table cell.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedCellText {
    pub runs: Vec<ResolvedTextRun>,
    pub align: coursecraft_course::Align,
    pub valign: coursecraft_course::VAlign,
    pub paragraphs: Vec<Paragraph>,
}

/// One resolved table cell. Spans are kept; covered cells are not drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedTableCell {
    pub text: ResolvedCellText,
    pub fill: Option<egui::Color32>,
    pub row_span: u8,
    pub col_span: u8,
    /// Edges drawn over the table lines: top, right, bottom, left. The cell's
    /// own edge wins over the style's.
    pub edges: [Option<ResolvedOutline>; 4],
    /// Space around the text in slide pixels: left, top, right, bottom.
    pub margins: [f32; 4],
}

/// One resolved table row.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedTableRow {
    pub height: f32,
    pub cells: Vec<ResolvedTableCell>,
}

/// One resolved data series ready for chart painting.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedChartSeries {
    pub name: String,
    pub values: Vec<Option<f64>>,
    pub color: egui::Color32,
    pub point_colors: Vec<egui::Color32>,
}

/// A resolved chart ready for drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedChart {
    pub chart_kind: coursecraft_course::ChartKind,
    pub title: Option<String>,
    pub categories: Vec<String>,
    pub series: Vec<ResolvedChartSeries>,
    pub legend: coursecraft_course::ChartLegendPosition,
    pub category_axis_title: Option<String>,
    pub value_axis_title: Option<String>,
    pub show_values: bool,
    /// What the slices of a pie or doughnut say.
    pub slice_labels: coursecraft_course::ChartSliceLabels,
    pub patterns: bool,
    pub number_format: coursecraft_course::ChartNumberFormat,
    /// The decimal and grouping marks of the slides' language.
    pub number_marks: coursecraft_course::ChartNumberMarks,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub font: Option<String>,
    pub text_size: Option<f32>,
    pub bold: bool,
    pub italic: bool,
    pub text_color: egui::Color32,
    pub background: Option<egui::Color32>,
    pub rtl: bool,
    pub no_positive_label: String,
    /// Theme accent fallback colours for pie/doughnut slices lacking `point_colors[i]`.
    pub slice_palette: Vec<egui::Color32>,
    /// The stored colours of the slices or series, when the chart picks at least one from
    /// the theme (`None` here). The colours above are then those of
    /// [`coursecraft_course::chart_colors_on`].
    pub own_colors: Option<Vec<Option<coursecraft_course::Color>>>,
}

/// A resolved table ready for drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedTable {
    pub columns: Vec<f32>,
    pub rows: Vec<ResolvedTableRow>,
    pub outer: Option<ResolvedOutline>,
    pub inner: Option<ResolvedOutline>,
    pub header_row: bool,
}

/// One resolved gradient stop. Colours are already usable for drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedGradientStop {
    pub color: egui::Color32,
    pub position: f32,
}

/// A resolved non-solid fill for a shape or button.
#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedFill {
    /// Linear gradient at `angle` degrees clockwise from left-to-right.
    Linear {
        angle: f32,
        stops: Vec<ResolvedGradientStop>,
    },
    /// Radial gradient from `center`, as fractions of the frame.
    Radial {
        center: [f32; 2],
        stops: Vec<ResolvedGradientStop>,
    },
    /// A picture clipped to the shape, stretched or tiled.
    Picture {
        src: String,
        tile: bool,
        /// Cover the shape keeping the picture's proportions, centred (mode `fill`).
        cover: bool,
        tile_scale: [f32; 2],
    },
    /// A repeating preset pattern fill with foreground and background colours.
    Pattern {
        preset: String,
        fg: egui::Color32,
        bg: egui::Color32,
    },
}

/// A resolved shadow, with the object's further shadows in `more`.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedShadow {
    pub color: egui::Color32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur: f32,
    /// Fall inside the silhouette instead of behind it.
    pub inner: bool,
    /// Further shadows, topmost first. Their own `more` is always empty.
    pub more: Vec<ResolvedShadow>,
}

impl ResolvedShadow {
    /// Every shadow, topmost first.
    pub fn layers(&self) -> impl DoubleEndedIterator<Item = &Self> {
        std::iter::once(self).chain(self.more.iter())
    }
}

/// A resolved outer glow.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedGlow {
    pub color: egui::Color32,
    pub size: f32,
}

/// How one answer or reviewed row was marked while reviewing answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewMark {
    /// The learner chose this and it is correct.
    Correct,
    /// The learner chose this and it is wrong.
    Incorrect,
    /// The learner missed this correct answer.
    MissedCorrect,
}

/// A designer picture frame with its colours parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedFrame {
    pub kind: coursecraft_course::FrameKind,
    /// The frame colour; `None` takes the kind's default.
    pub color: Option<egui::Color32>,
    /// The accent; `None` takes the theme's accent.
    pub accent: Option<egui::Color32>,
    /// Thickness multiplier, `0.25..=3`.
    pub thickness: f32,
    /// A stable number from the object's id, for the seeded shapes.
    pub seed: u64,
}

/// Soft edge and reflection of a shape or button, resolved from the model (slide pixels).
///
/// Pictures keep theirs on [`Visual::Image`]; this is the same pair for the fill of shapes and
/// buttons. It is also where further per-object effects (3-D) go.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObjectFx {
    /// Mirrored, fading copy below the object (capped on load).
    pub reflection: Option<coursecraft_course::Reflection>,
    /// Feather width at the object's edge in slide pixels.
    pub soft_edge: Option<f32>,
    /// Tilt, perspective, extrusion and bevel (clamped on load; inert values are dropped).
    pub effect_3d: Option<coursecraft_course::Effect3d>,
}

/// Resolve a model 3-D effect: clamped, and `None` when it changes nothing.
#[must_use]
pub fn resolve_effect_3d(
    effect: Option<&coursecraft_course::Effect3d>,
) -> Option<coursecraft_course::Effect3d> {
    effect
        .map(coursecraft_course::Effect3d::sanitised)
        .filter(|e| !e.is_inert())
}

impl ObjectFx {
    /// Resolve the model values, dropping non-positive soft edges.
    #[must_use]
    pub fn new(
        reflection: Option<&coursecraft_course::Reflection>,
        soft_edge: Option<f32>,
        effect_3d: Option<&coursecraft_course::Effect3d>,
    ) -> Self {
        Self {
            reflection: reflection.map(coursecraft_course::Reflection::sanitised),
            soft_edge: soft_edge
                .map(coursecraft_course::clamp_soft_edge)
                .filter(|w| *w > 0.0),
            effect_3d: resolve_effect_3d(effect_3d),
        }
    }

    /// Whether no effect is set.
    #[must_use]
    pub fn is_none(&self) -> bool {
        self.reflection.is_none() && self.soft_edge.is_none() && self.effect_3d.is_none()
    }
}

/// Resolved presentation of a slide item.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Visual {
    Text {
        runs: Vec<ResolvedTextRun>,
        align: coursecraft_course::Align,
        valign: coursecraft_course::VAlign,
        paragraphs: Vec<Paragraph>,
        autofit: Autofit,
        outline: Option<ResolvedOutline>,
        /// Solid colour filling the box behind the text (`None`: no fill).
        fill: Option<egui::Color32>,
        wrap: bool,
        insets: Option<coursecraft_course::TextInsets>,
        direction: coursecraft_course::TextDirection,
        columns: u8,
        column_gap: f32,
        /// Set on a text box that scrolls when its text is taller than it is.
        scroll: Option<crate::text_scroll::TextScroll>,
    },
    Button {
        label: String,
        /// Rich text runs from the active state. Empty means draw `label` plain.
        runs: Vec<ResolvedTextRun>,
        /// Parallel to `runs`: true where the ink is automatic (no run color,
        /// no button style) and the painter picks it from the drawn fill.
        auto_ink: Vec<bool>,
        fill: egui::Color32,
        fill_style: Option<ResolvedFill>,
        text_style: Option<ResolvedButtonTextStyle>,
        hover_fill: Option<egui::Color32>,
        down_fill: Option<egui::Color32>,
        down_has_fill_style: bool,
        disabled: bool,
        /// An icon drawn with the label or alone (`ButtonIcon`).
        icon: Option<crate::button_icon::ButtonIconVisual>,
        /// The border along the rounded edge, with the state's override applied.
        outline: Option<ResolvedOutline>,
        /// Soft edge and reflection of the fill.
        fx: ObjectFx,
    },
    Shape {
        shape: ShapeKind,
        adjust: Vec<f32>,
        fill: egui::Color32,
        fill_style: Option<ResolvedFill>,
        outline: Option<ResolvedOutline>,
        text: Option<ResolvedShapeText>,
        hover_fill: Option<egui::Color32>,
        down_fill: Option<egui::Color32>,
        down_has_fill_style: bool,
        disabled: bool,
        /// Soft edge and reflection of the fill.
        fx: ObjectFx,
    },
    Image {
        src: String,
        alt: String,
        /// The kept part of the source, as validated source fractions. `None`
        /// shows the whole picture.
        crop: Option<egui::Rect>,
        outline: Option<ResolvedOutline>,
        shape: Option<ShapeKind>,
        /// Brightness, contrast and recolour, rounded to whole percents.
        adjust: Option<crate::picture_adjust::PixelAdjust>,
        /// Mirrored, fading copy below the picture (slide pixels, capped on load).
        reflection: Option<coursecraft_course::Reflection>,
        /// Feather width at the picture's edge in slide pixels.
        soft_edge: Option<f32>,
        /// Tilt, perspective, extrusion and bevel of the picture.
        effect_3d: Option<coursecraft_course::Effect3d>,
        /// Designer frame drawn around the picture.
        frame: Option<ResolvedFrame>,
    },
    ImagePlaceholder {
        label: String,
    },
    Video {
        src: String,
        poster: Option<String>,
        playing: bool,
        /// Held by the running player (a timeline pause, the learner's pause or
        /// a pausing cue): the picture stays without a play icon.
        held: bool,
        show_placeholder: bool,
        /// The control bar drawn on the placeholder reads from the right, as the player's
        /// does ([`mirror_video_bars`]).
        bar_rtl: bool,
        new_window: bool,
        controls: coursecraft_course::VideoControls,
    },
    /// A web object. Only the published player shows the page; every other host
    /// draws a placeholder card naming the source.
    Web {
        label: String,
    },
    /// A random draw from a question bank. Only the authoring view composes
    /// this; at play time the slide is replaced by the drawn questions.
    DrawCard {
        text: String,
    },
    /// A text field. `text` is the variable's current text.
    TextEntry {
        text: String,
        placeholder: String,
        multiline: bool,
    },
    /// A horizontal or vertical slider. `value` is the variable's current number.
    Slider {
        value: f64,
        min: f64,
        max: f64,
        step: f64,
        orientation: Orientation,
        handle_size: f32,
    },
    /// A knob. Angles are clockwise degrees from 12 o'clock.
    Dial {
        value: f64,
        min: f64,
        max: f64,
        step: f64,
        start_angle: f32,
        end_angle: f32,
    },
    /// A true/false checkbox.
    Checkbox {
        checked: bool,
        label: String,
    },
    /// All options of a radio group, in model order: `(label, value, selected)`.
    RadioGroup {
        options: Vec<(String, String, bool)>,
    },
    /// A marker dot, with its label card when `open`.
    Marker {
        title: String,
        body: Vec<ResolvedTextRun>,
        paragraphs: Vec<Paragraph>,
        icon: MarkerIcon,
        color: egui::Color32,
        open: bool,
        /// Draw the closed dot's pulse ring (player only, not reduced motion).
        pulse: bool,
        /// Card text and width scale, from the static dot frame (not the animated rect).
        dot_scale: f32,
        label_width: Option<f32>,
        label_side: Option<MarkerLabelSide>,
        /// Upright card frame in slide coordinates, populated after text layout.
        card_rect: Option<coursecraft_course::Rect>,
    },
    /// A scrolling panel frame; its children carry their own draw items.
    ScrollPanel {
        content_height: f32,
        bar: ScrollBar,
        offset: f32,
        /// Editor-only frame and content-height outline.
        authoring: bool,
        /// Scrollbar thumb in slide coordinates, when one is drawn.
        thumb: Option<egui::Rect>,
    },
    /// A countdown. `runs` carries the formatted remaining time in the
    /// object's text style; `authoring` is true on the canvas, where a
    /// hidden timer gets a labelled placeholder.
    Timer {
        runs: Vec<ResolvedTextRun>,
        align: coursecraft_course::Align,
        valign: coursecraft_course::VAlign,
        format: TimerFormat,
        authoring: bool,
    },
    /// A bar or ring filled from a number variable. `fraction` is the clamped
    /// `0..=1` fill; `percent` is the whole percentage for `show_value`.
    ProgressMeter {
        fraction: f32,
        style: MeterStyle,
        show_value: bool,
        percent: u8,
    },
    Audio {
        src: String,
    },
    /// A Lottie animation. `time_ms` comes from the runtime's media clock;
    /// `None` shows frame 0.
    Lottie {
        src: String,
        loop_playback: bool,
        speed: f32,
    },
    ChoiceRow {
        state: RowState,
        object_backed: bool,
        answer_style: Option<coursecraft_course::TextStyle>,
        text: String,
        multiple: bool,
        selected: bool,
        /// Width at the right of the row, in slide pixels, kept clear of text for the
        /// answer's picture (`0.0` with no picture beside the text).
        picture_inset: f32,
        /// Answer review mark, or `None` when not reviewing.
        mark: Option<ReviewMark>,
        /// The answer is an object picked on the slide: no radio or check mark is drawn,
        /// and `Some(true)` rings the object while it is picked (it does not show a
        /// `selected` state of its own). `None` for a row.
        ring: Option<bool>,
    },
    Prompt {
        style: Option<coursecraft_course::TextStyle>,
        text: String,
    },
    /// Fill-in answer. `text` is the learner's entry, not substituted.
    /// `multiline` is true for an essay, which draws as a multi-line box.
    FillIn {
        state: RowState,
        answer_style: Option<coursecraft_course::TextStyle>,
        text: String,
        placeholder: String,
        multiline: bool,
        /// Answer review mark, or `None` when not reviewing.
        mark: Option<ReviewMark>,
    },
    /// One row of a sequence question, in the current order.
    SequenceRow {
        id: String,
        state: RowState,
        answer_style: Option<coursecraft_course::TextStyle>,
        text: String,
        /// Answer review mark, or `None` when not reviewing.
        mark: Option<ReviewMark>,
    },
    /// Up (`up`) or down button beside a sequence row.
    SequenceButton {
        state: RowState,
        up: bool,
        enabled: bool,
    },
    /// One word of a word bank sentence, between its blanks.
    WordBankText {
        answer_style: Option<coursecraft_course::TextStyle>,
        text: String,
        /// Drawn in this colour instead, as the style's cannot be read on the slide.
        ink: Option<coursecraft_course::Rgba>,
    },
    /// One blank in a word bank sentence. `word` is the bank word the
    /// learner put in it, or `None` while it is empty; `bank_word` is
    /// that word's bank index, so the filled blank can be dragged.
    WordBankBlank {
        state: RowState,
        answer_style: Option<coursecraft_course::TextStyle>,
        blank: usize,
        word: Option<String>,
        bank_word: Option<usize>,
        /// Answer review mark, or `None` when not reviewing.
        mark: Option<ReviewMark>,
    },
    /// One word in a word bank question's bank. `bank` is its index in the
    /// authored bank; `used` is true when a blank already holds it (only
    /// drawn then when words may be reused); `picked` is true while the
    /// learner has picked it up to place with a click.
    WordBankWord {
        state: RowState,
        answer_style: Option<coursecraft_course::TextStyle>,
        word: String,
        bank: usize,
        used: bool,
        picked: bool,
    },
    /// One matching row. `value` is the chosen right-hand text, or [`MATCH_PLACEHOLDER`].
    MatchRow {
        state: RowState,
        answer_style: Option<coursecraft_course::TextStyle>,
        id: String,
        left: String,
        value: String,
        /// Answer review mark, or `None` when not reviewing.
        mark: Option<ReviewMark>,
    },
    /// The accepted answer written under a wrong fill-in or matching row.
    CorrectAnswer {
        text: String,
    },
    /// A correct hotspot region outlined over its image.
    RegionOutline {
        ellipse: bool,
    },
    /// A learner marker on a hotspot image. Drawn above the image; it does not take hits.
    HotspotMarker,
    /// A drawn line, curve, freeform or connector.
    Path(ResolvedPath),
    /// A vector icon from the icon library.
    Icon(ResolvedIcon),
    /// A grid of rich-text cells with fills and borders.
    Table(ResolvedTable),
    /// A data chart (column, stacked column, bar, stacked bar, line, pie, doughnut).
    Chart(Box<ResolvedChart>),
    /// A spotlight's veil over the whole slide (`slide`, in slide coordinates)
    /// with its holes. Never hit: clicks pass through to what is below.
    Spotlight {
        sample: coursecraft_logic::SpotlightSample,
        slide: egui::Rect,
        /// The spotlight's object id, so the editor can tell whose veil this is. It is
        /// not a hit: the item's `hit` stays [`Hit::None`].
        object: String,
    },
    /// An interactive hotspot area. Invisible in player/preview; hatched in authoring.
    Hotspot {
        shape: HotspotObjectShape,
        points: Vec<PathPoint>,
        label: String,
        authoring: bool,
    },
    /// A translucent scrim over the whole slide under the top dialog layer (play)
    /// or a focused dialog layer (authoring). Takes no hits.
    DialogScrim {
        color: egui::Color32,
    },
}

/// What an item is drawn for. It changes nothing about how the item looks; the phone layout
/// (see `crate::phone`) uses it to find the items of an object.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ItemOwner {
    /// The player's own, such as the veil behind a dialog layer.
    #[default]
    None,
    /// The slide's background.
    Background,
    /// An object of a master slide.
    Master(String),
    /// An object of the slide or of one of its layers.
    Object(String),
    /// The question's prompt and answers.
    Question,
}

/// Say what `items` are drawn for.
fn set_owner(items: &mut [DrawItem], owner: &ItemOwner) {
    for item in items {
        item.owner.clone_from(owner);
    }
}

/// A single item ready for drawing, positioned in slide coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawItem {
    pub hit: Hit,
    pub rect: egui::Rect,
    pub visual: Visual,
    pub dimmed: bool,
    pub opacity: f32,
    pub clip: Option<coursecraft_logic::ClipFrac>,
    /// Clockwise rotation in degrees about the frame centre.
    pub rotation: f32,
    /// Mirror horizontally about the frame centre.
    pub flip_h: bool,
    /// Mirror vertically about the frame centre.
    pub flip_v: bool,
    /// Drop shadow drawn behind the item, before its own content.
    pub shadow: Option<ResolvedShadow>,
    /// Outer glow drawn behind the item, before its own content.
    pub glow: Option<ResolvedGlow>,
    /// Blend mode and backdrop blur against the items drawn before this one.
    pub backdrop: Option<coursecraft_course::Backdrop>,
    /// Lottie playback position from the runtime's media clock. `None` keeps
    /// the animation on frame 0 (canvas, thumbnails and static renders).
    pub media_time_ms: Option<u64>,
    /// Link regions for text items, as fractions of the frame. Filled by the
    /// render layout pass; empty for everything else.
    pub links: Vec<ResolvedLinkRect>,
    /// The editor shows a mark when a table cell's text overflows. The player
    /// leaves this false and only clips.
    pub show_table_overflow: bool,
    /// A slide-coordinate clip rect, used by children of a scrolling panel.
    pub clip_rect: Option<egui::Rect>,
    /// Answer review mark for a drag item, or `None`.
    pub mark: Option<ReviewMark>,
    /// True when this item is a visual-only extra from an active object state.
    pub is_state_extra: bool,
    /// What the item was drawn for, which the phone layout places it by.
    pub owner: ItemOwner,
    /// Animation scale, tint and shaped reveal the painter applies to what it paints.
    pub anim: AnimLook,
    /// Active group-level animation shared by every item in an animating group.
    pub group_anim: Option<std::sync::Arc<GroupAnim>>,
    /// The object's `stretch`: pictures, video, animations and icons fill
    /// `rect` instead of being aspect-fit inside it.
    pub stretch: bool,
}

impl DrawItem {
    /// The measured marker card in slide coordinates, when visible.
    #[must_use]
    pub(crate) fn marker_card_rect(&self) -> Option<egui::Rect> {
        match self.visual {
            Visual::Marker { card_rect, .. } => card_rect.map(to_egui_rect),
            _ => None,
        }
    }
}

/// Group-level animation sample shared by every [`DrawItem`] belonging to an
/// actively animating [`coursecraft_course::Group`].
#[derive(Debug, Clone, PartialEq)]
pub struct GroupAnim {
    pub id: String,
    pub frame: egui::Rect,
    pub sample: coursecraft_logic::ObjectSample,
}

/// The parts of an animation sample the painter applies to the painted meshes. Offset,
/// rotation, opacity and the rectangular clip go into the item's own fields instead.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimLook {
    /// Scale already applied to `rect`. The painter lays the content out at `rect / scale`
    /// and then scales the painted meshes, so text and borders shrink with the object instead
    /// of rewrapping.
    pub scale: (f32, f32),
    pub tint: Option<coursecraft_logic::Tint>,
    /// Shaped reveal, placed on the animated object's frame.
    pub mask: Option<PlacedMask>,
    /// The object state's scale factor already in `rect` and `scale` (1.0 = none). The pointer
    /// uses it to keep a hover on an object that shrinks under the pointer.
    pub state_scale: f32,
}

/// A [`coursecraft_logic::Mask`] placed on the slide: its polygons are fractions of `frame`,
/// turned `rotation` degrees clockwise about the frame centre. State extras share their
/// object's placement, so one reveal covers the object and its extras.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedMask {
    pub mask: coursecraft_logic::Mask,
    /// The object's frame in slide coordinates, after the animation's move and scale.
    pub frame: egui::Rect,
    /// How the frame looks turned on screen. A single flip turns the other way, and the
    /// mask itself is never mirrored.
    pub rotation: f32,
}

impl PlacedMask {
    /// The polygons in slide coordinates, shifted by `offset`.
    #[must_use]
    pub fn slide_polys(&self, offset: egui::Vec2) -> Vec<Vec<egui::Pos2>> {
        let f = self.frame.translate(offset);
        let c = f.center();
        self.mask
            .polys()
            .iter()
            .map(|p| {
                p.0.iter()
                    .map(|&(x, y)| {
                        let pt = egui::pos2(f.min.x + x * f.width(), f.min.y + y * f.height());
                        rotate_point(pt, c, self.rotation)
                    })
                    .collect()
            })
            .collect()
    }
}

impl AnimLook {
    /// No scale, tint or mask.
    pub const IDENTITY: Self = Self {
        scale: (1.0, 1.0),
        tint: None,
        mask: None,
        state_scale: 1.0,
    };

    /// Whether the painter has anything to do.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.scale == (1.0, 1.0) && self.tint.is_none() && self.mask.is_none()
    }
}

/// The whole source picture as a crop window. A stretched picture
/// ([`coursecraft_course::Object::stretch`]) draws with it: a kept window fills
/// its frame, so the whole picture fills the frame whatever its proportions.
pub const WHOLE_SOURCE: egui::Rect = egui::Rect {
    min: egui::pos2(0.0, 0.0),
    max: egui::pos2(1.0, 1.0),
};

/// A stored crop as source fractions, or `None` when it would draw wrongly or
/// shows the whole picture.
///
/// A crop is usable when every part is finite, the window has a positive size
/// and it lies inside the source picture. Anything else is treated as no crop, so
/// a hostile file can never produce a NaN UV, an inverted rect, or a panic, and
/// a crop that keeps everything draws exactly like no crop.
#[must_use]
pub fn valid_crop_rect(crop: &coursecraft_course::CropRect) -> Option<egui::Rect> {
    if !crop.is_valid() || crop.is_full() {
        return None;
    }
    let (x, y, w, h) = (crop.x, crop.y, crop.w, crop.h);
    Some(egui::Rect::from_min_max(
        egui::pos2(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)),
        egui::pos2((x + w).clamp(0.0, 1.0), (y + h).clamp(0.0, 1.0)),
    ))
}

/// Validate an object frame, converting it to an [`egui::Rect`] in slide coords.
///
/// Returns `None` if any component is non-finite or if width or height is negative.
#[must_use]
pub fn validate_frame(frame: &coursecraft_course::Rect) -> Option<egui::Rect> {
    if !frame.x.is_finite()
        || !frame.y.is_finite()
        || !frame.w.is_finite()
        || !frame.h.is_finite()
        || frame.w < 0.0
        || frame.h < 0.0
    {
        return None;
    }
    let max_x = frame.x + frame.w;
    let max_y = frame.y + frame.h;
    if !max_x.is_finite() || !max_y.is_finite() {
        return None;
    }
    Some(egui::Rect::from_min_size(
        egui::pos2(frame.x, frame.y),
        egui::vec2(frame.w, frame.h),
    ))
}

/// The scrollbar thumb of a scrolling panel, in slide coordinates, when one is
/// drawn.
pub fn scroll_panel_thumb(
    frame: egui::Rect,
    content_height: f32,
    offset: f32,
    bar: ScrollBar,
) -> Option<egui::Rect> {
    if bar != ScrollBar::Visible
        || !frame.is_positive()
        || !content_height.is_finite()
        || content_height <= frame.height() + 0.5
    {
        return None;
    }
    let track_width = (6.0f32).min(frame.width() * 0.5).max(2.0);
    let inset = 4.0f32.min(frame.width() * 0.25);
    let track = egui::Rect::from_min_max(
        egui::pos2(frame.right() - inset - track_width, frame.top() + inset),
        egui::pos2(frame.right() - inset, frame.bottom() - inset),
    );
    if !track.is_positive() {
        return None;
    }
    let max_offset = (content_height - frame.height()).max(0.0);
    let offset = clamp_panel_offset(content_height, frame.height(), offset);
    let fraction = if max_offset > 0.0 {
        (offset / max_offset).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let thumb_height = (track.height() * frame.height() / content_height)
        .max(24.0f32.min(track.height()))
        .min(track.height());
    let travel = (track.height() - thumb_height).max(0.0);
    Some(egui::Rect::from_min_size(
        egui::pos2(track.left(), track.top() + travel * fraction),
        egui::vec2(track.width(), thumb_height),
    ))
}

/// Returns whether an object with `timing` is visible at `clock_ms`.
///
/// Visible when `start_ms <= clock_ms < end_ms` (`end_ms` None = open).
#[must_use]
pub fn is_visible_at(timing: &Timing, clock_ms: u32) -> bool {
    if clock_ms < timing.start_ms {
        return false;
    }
    if let Some(end_ms) = timing.end_ms
        && clock_ms >= end_ms
    {
        return false;
    }
    true
}

/// Resolve a text object's runs with state overrides and fallback colours.
pub fn resolve_text_runs(
    text: &str,
    style: &TextStyle,
    runs: &[coursecraft_course::TextRun],
    override_text: Option<&str>,
    style_color: egui::Color32,
    link_color: egui::Color32,
    theme: Option<&coursecraft_course::Theme>,
) -> Vec<ResolvedTextRun> {
    resolve_text_runs_links(
        text,
        style,
        runs,
        override_text,
        style_color,
        link_color,
        theme,
        None,
    )
}

#[derive(Clone, Copy)]
struct VisitedPaint<'a> {
    color: egui::Color32,
    links: &'a std::collections::HashSet<coursecraft_course::Link>,
}

pub(crate) fn has_custom_paragraph_starts(object: &coursecraft_course::Object) -> bool {
    object
        .entrance
        .as_ref()
        .and_then(coursecraft_course::Animation::custom_paragraph_starts)
        .is_some()
}

#[allow(clippy::too_many_arguments)]
fn resolve_text_runs_links(
    text: &str,
    style: &TextStyle,
    runs: &[coursecraft_course::TextRun],
    override_text: Option<&str>,
    style_color: egui::Color32,
    link_color: egui::Color32,
    theme: Option<&coursecraft_course::Theme>,
    visited_links: Option<&std::collections::HashSet<coursecraft_course::Link>>,
) -> Vec<ResolvedTextRun> {
    // The Link slot sets the default link colour when a run has none of its
    // own; unset uses the colour passed by the caller (today's colour).
    let link_color = theme
        .and_then(|t| t.link.as_ref())
        .and_then(parse_color)
        .unwrap_or(link_color);
    // Visited colour applies only when the theme sets Visited link explicitly.
    let visited = theme
        .and_then(|t| t.visited_link.as_ref())
        .and_then(parse_color)
        .zip(visited_links)
        .map(|(color, links)| VisitedPaint { color, links });
    let base_size = if style.size.is_finite() && style.size > 0.0 {
        style.size
    } else {
        20.0
    };
    // Text written before custom fonts defaulted to "Open Sans", which has
    // always been drawn with Inter. Let the course theme name the face for
    // that legacy default while keeping an explicit course family.
    let legacy_body = crate::font::is_legacy_default_font(&style.font);
    let base_font = if legacy_body {
        theme.map_or(style.font.as_str(), |t| t.font.as_str())
    } else {
        style.font.as_str()
    };
    let inherited_weight = |font: Option<&str>, bold: bool| {
        theme
            .filter(|_| !bold && style.weight.is_none())
            .and_then(|theme| {
                if font.is_none() && legacy_body {
                    theme.font_weight
                } else {
                    theme.effective_font_weight(font.unwrap_or(base_font))
                }
            })
    };
    let base_weight = style.weight.or_else(|| inherited_weight(None, style.bold));
    let base_underline_color = style.underline_color.as_ref().and_then(parse_color);
    let map_run = |r: &coursecraft_course::TextRun, run_text: String, allow_link: bool| {
        let size = r.size.unwrap_or(base_size);
        let size = if size.is_finite() && size > 0.0 {
            size
        } else {
            20.0
        };
        let explicit_color = r.color.as_ref().and_then(parse_color);
        let link_is_visited = allow_link
            && r.link
                .as_ref()
                .zip(visited)
                .is_some_and(|(link, paint)| paint.links.contains(link));
        let color = explicit_color.unwrap_or(if allow_link && r.link.is_some() {
            if link_is_visited {
                visited.map_or(link_color, |paint| paint.color)
            } else {
                link_color
            }
        } else {
            style_color
        });
        let bold = r.bold.unwrap_or(style.bold);
        ResolvedTextRun {
            text: run_text,
            size,
            color,
            bold,
            weight: coursecraft_course::run_weight(style, r)
                .or_else(|| inherited_weight(r.font.as_deref(), bold)),
            italic: r.italic.unwrap_or(style.italic),
            underline: r.underline.unwrap_or(style.underline),
            strikethrough: r.strikethrough.unwrap_or(style.strikethrough),
            baseline: r.baseline.unwrap_or(style.baseline),
            letter_spacing: r.letter_spacing.unwrap_or(style.letter_spacing),
            font: Some(r.font.as_deref().unwrap_or(base_font).to_owned()),
            link: if allow_link {
                r.link.clone().filter(|link| match link {
                    Link::Url { url } => is_valid_link_url(url),
                    Link::Slide { .. } => true,
                })
            } else {
                None
            },
            highlight: r
                .highlight
                .as_ref()
                .and_then(parse_color)
                .filter(|color| color.a() > 0),
            shadow: r.shadow.unwrap_or(false),
            caps: r.caps.unwrap_or(style.caps),
            underline_style: r.underline_style.or(style.underline_style),
            underline_color: r
                .underline_color
                .as_ref()
                .and_then(parse_color)
                .or(base_underline_color),
        }
    };
    if let Some(override_text) = override_text {
        if let Some(first) = runs.first() {
            return vec![map_run(first, override_text.to_owned(), false)];
        }
        return vec![ResolvedTextRun {
            text: override_text.to_owned(),
            size: base_size,
            color: style_color,
            bold: style.bold,
            weight: base_weight,
            italic: style.italic,
            underline: style.underline,
            strikethrough: style.strikethrough,
            baseline: style.baseline,
            letter_spacing: style.letter_spacing,
            font: Some(base_font.to_owned()),
            link: None,
            highlight: None,
            shadow: false,
            caps: style.caps,
            underline_style: style.underline_style,
            underline_color: base_underline_color,
        }];
    }
    if runs.is_empty() {
        return vec![ResolvedTextRun {
            text: text.to_owned(),
            size: base_size,
            color: style_color,
            bold: style.bold,
            weight: base_weight,
            italic: style.italic,
            underline: style.underline,
            strikethrough: style.strikethrough,
            baseline: style.baseline,
            letter_spacing: style.letter_spacing,
            font: Some(base_font.to_owned()),
            link: None,
            highlight: None,
            shadow: false,
            caps: style.caps,
            underline_style: style.underline_style,
            underline_color: base_underline_color,
        }];
    }
    runs.iter()
        .take(1000)
        .map(|r| map_run(r, r.text.clone(), true))
        .collect()
}

/// Resolve a shape outline, dropping colours and widths that cannot draw.
fn resolve_outline(outline: &coursecraft_course::Outline) -> Option<ResolvedOutline> {
    if !outline.width.is_finite() || outline.width <= 0.0 || outline.width > 50.0 {
        return None;
    }
    let color = parse_color(&outline.color)?;
    if color.a() == 0 {
        return None;
    }
    Some(ResolvedOutline {
        color,
        width: outline.width,
        dash: outline.dash,
        dash_pattern: outline.dash_pattern.clone(),
        join: outline.join,
        miter_limit: outline.miter_limit,
        cap: outline.cap,
        gradient: outline.gradient.as_ref().and_then(|gradient| {
            resolve_fill_style(gradient).filter(|fill| {
                matches!(
                    fill,
                    ResolvedFill::Linear { .. } | ResolvedFill::Radial { .. }
                )
            })
        }),
    })
}

/// Resolve gradient stops, keeping drawable colours and ordering by position.
fn resolve_gradient_stops(stops: &[coursecraft_course::GradientStop]) -> Vec<ResolvedGradientStop> {
    let mut resolved: Vec<ResolvedGradientStop> = stops
        .iter()
        .take(coursecraft_course::MAX_GRADIENT_STOPS)
        .filter_map(|stop| {
            let color = parse_color(&stop.color)?;
            let position = if stop.position.is_finite() {
                stop.position.clamp(0.0, 1.0)
            } else {
                0.0
            };
            Some(ResolvedGradientStop { color, position })
        })
        .collect();
    resolved.sort_by(|a, b| a.position.total_cmp(&b.position));
    resolved
}

/// Resolve a shape or button fill style. Anything unsafe draws the solid fill.
fn resolve_fill_style(style: &FillStyle) -> Option<ResolvedFill> {
    match style {
        FillStyle::Linear { angle, stops } => {
            let stops = resolve_gradient_stops(stops);
            if stops.len() < 2 {
                return None;
            }
            let angle = if angle.is_finite() {
                coursecraft_course::normalize_rotation(*angle)
            } else {
                0.0
            };
            Some(ResolvedFill::Linear { angle, stops })
        }
        FillStyle::Radial { center, stops } => {
            let stops = resolve_gradient_stops(stops);
            if stops.len() < 2 {
                return None;
            }
            let x = if center[0].is_finite() {
                center[0].clamp(0.0, 1.0)
            } else {
                0.5
            };
            let y = if center[1].is_finite() {
                center[1].clamp(0.0, 1.0)
            } else {
                0.5
            };
            Some(ResolvedFill::Radial {
                center: [x, y],
                stops,
            })
        }
        FillStyle::Picture {
            src,
            mode,
            tile_scale,
        } => {
            if src.trim().is_empty() {
                return None;
            }
            Some(ResolvedFill::Picture {
                src: src.clone(),
                tile: *mode == PictureFillMode::Tile,
                cover: *mode == PictureFillMode::Fill,
                tile_scale: *tile_scale,
            })
        }
        FillStyle::Pattern { preset, fg, bg } => Some(ResolvedFill::Pattern {
            preset: preset.clone(),
            fg: parse_color(fg).unwrap_or(egui::Color32::BLACK),
            bg: parse_color(bg).unwrap_or(egui::Color32::WHITE),
        }),
    }
}

fn resolve_shadow(shadow: &coursecraft_course::Shadow) -> Option<ResolvedShadow> {
    let bounded = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
    // A shadow that shows nothing is left out, and the next one takes its place.
    let mut layers = shadow.layers().into_iter().filter_map(|layer| {
        let color = parse_color(&layer.color).filter(|c| c.a() > 0)?;
        Some(ResolvedShadow {
            color,
            offset_x: bounded(layer.offset_x, -200.0, 200.0),
            offset_y: bounded(layer.offset_y, -200.0, 200.0),
            blur: bounded(layer.blur, 0.0, 100.0),
            inner: layer.inner,
            more: Vec::new(),
        })
    });
    let mut first = layers.next()?;
    first.more = layers.collect();
    Some(first)
}

fn resolve_glow(glow: &coursecraft_course::Glow) -> Option<ResolvedGlow> {
    let color = parse_color(&glow.color)?;
    if color.a() == 0 {
        return None;
    }
    Some(ResolvedGlow {
        color,
        size: if glow.size.is_finite() {
            glow.size.clamp(0.0, 100.0)
        } else {
            0.0
        },
    })
}

/// A table's options as stored on the object.
pub(crate) struct TableLook<'a> {
    pub header_row: bool,
    /// The header row keeps its cells' own look (no default bold or wash).
    pub plain_header: bool,
    pub total_row: bool,
    pub first_column: bool,
    pub last_column: bool,
    pub banded_rows: bool,
    pub banded_columns: bool,
    pub style: Option<&'a coursecraft_course::TableStyle>,
}

/// A cell margin, or the default when missing or out of range.
fn cell_margin(value: f32) -> f32 {
    if value.is_finite() && (0.0..=500.0).contains(&value) {
        value
    } else {
        coursecraft_course::TABLE_CELL_MARGIN
    }
}

/// Resolve a chart: colours as drawn, words and data within the limits of the format.
#[allow(clippy::too_many_arguments)]
fn resolve_chart(
    chart_kind: coursecraft_course::ChartKind,
    title: &Option<String>,
    categories: &[String],
    series: &[coursecraft_course::ChartSeries],
    legend: coursecraft_course::ChartLegendPosition,
    category_axis_title: &Option<String>,
    value_axis_title: &Option<String>,
    show_values: bool,
    slice_labels: Option<coursecraft_course::ChartSliceLabels>,
    patterns: bool,
    number_format: coursecraft_course::ChartNumberFormat,
    prefix: &Option<String>,
    suffix: &Option<String>,
    min: Option<f64>,
    max: Option<f64>,
    font: &Option<String>,
    text_size: Option<f32>,
    (bold, italic): (bool, bool),
    text_color: &Option<coursecraft_course::Color>,
    background: &Option<coursecraft_course::Color>,
    default_txt_color: egui::Color32,
    theme: Option<&coursecraft_course::Theme>,
) -> ResolvedChart {
    let default_theme;
    let effective_theme = match theme {
        Some(t) => t,
        None => {
            default_theme = coursecraft_course::Theme::default();
            &default_theme
        }
    };
    let slice_palette = (0..6)
        .map(|i| {
            let color = coursecraft_course::chart_default_series_color(effective_theme, i);
            parse_color(&color).unwrap_or(FALLBACK_GREY)
        })
        .collect();
    let resolved_series = series
        .iter()
        .take(coursecraft_course::CHART_MAX_SERIES)
        .enumerate()
        .map(|(i, s)| {
            let fallback = parse_color(&coursecraft_course::chart_default_series_color(
                effective_theme,
                i,
            ))
            .unwrap_or(FALLBACK_GREY);
            ResolvedChartSeries {
                name: truncate_utf8_bytes(&s.name, coursecraft_course::CHART_MAX_LABEL_BYTES),
                values: s
                    .values
                    .iter()
                    .take(coursecraft_course::CHART_MAX_CATEGORIES)
                    .copied()
                    .collect(),
                color: s.color.as_ref().and_then(parse_color).unwrap_or(fallback),
                point_colors: s
                    .point_colors
                    .iter()
                    .take(coursecraft_course::CHART_MAX_CATEGORIES)
                    .enumerate()
                    .map(|(pi, c)| {
                        c.as_ref().and_then(parse_color).unwrap_or_else(|| {
                            let d =
                                coursecraft_course::chart_default_series_color(effective_theme, pi);
                            parse_color(&d).unwrap_or(FALLBACK_GREY)
                        })
                    })
                    .collect(),
            }
        })
        .collect();
    let resolved_text_color = text_color
        .as_ref()
        .and_then(parse_color)
        .unwrap_or(default_txt_color);
    let resolved_background = background.as_ref().and_then(parse_color);
    let resolved_font = font
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| theme.map(|t| t.font.clone()));
    let own_colors = Some(coursecraft_course::chart_own_colors(
        chart_kind,
        series,
        categories.len(),
        effective_theme,
    ))
    .filter(|own| own.iter().any(Option::is_none));
    let mut chart = ResolvedChart {
        chart_kind,
        title: title
            .as_deref()
            .map(|t| truncate_utf8_bytes(t, coursecraft_course::CHART_MAX_LABEL_BYTES)),
        categories: categories
            .iter()
            .take(coursecraft_course::CHART_MAX_CATEGORIES)
            .map(|c| truncate_utf8_bytes(c, coursecraft_course::CHART_MAX_LABEL_BYTES))
            .collect(),
        series: resolved_series,
        legend,
        category_axis_title: category_axis_title
            .as_deref()
            .map(|t| truncate_utf8_bytes(t, coursecraft_course::CHART_MAX_LABEL_BYTES)),
        value_axis_title: value_axis_title
            .as_deref()
            .map(|t| truncate_utf8_bytes(t, coursecraft_course::CHART_MAX_LABEL_BYTES)),
        show_values,
        slice_labels: coursecraft_course::ChartSliceLabels::of(slice_labels, show_values),
        patterns,
        number_format,
        number_marks: coursecraft_course::ChartNumberMarks::default(),
        prefix: prefix.clone().filter(|s| !s.is_empty()),
        suffix: suffix.clone().filter(|s| !s.is_empty()),
        min,
        max,
        font: resolved_font,
        text_size,
        bold,
        italic,
        text_color: resolved_text_color,
        background: resolved_background,
        rtl: false,
        no_positive_label: coursecraft_course::chrome_string_default("chartNoPositiveData")
            .unwrap_or("No positive values")
            .to_owned(),
        slice_palette,
        own_colors,
    };
    let ground = background
        .as_ref()
        .filter(|_| chart_covers_slide(&chart))
        .cloned();
    pick_chart_colors(&mut chart, effective_theme, ground.as_ref());
    chart
}

/// Whether the chart's own background hides what is behind it, as `paint_chart` sees it.
fn chart_covers_slide(chart: &ResolvedChart) -> bool {
    chart.background.is_some_and(|color| color.a() >= 180)
}

/// Give the slices or series without a colour of their own one from `theme` that stands
/// out from `ground` and from the others.
fn pick_chart_colors(
    chart: &mut ResolvedChart,
    theme: &coursecraft_course::Theme,
    ground: Option<&coursecraft_course::Color>,
) {
    let Some(own) = &chart.own_colors else {
        return;
    };
    let picked: Vec<egui::Color32> = coursecraft_course::chart_colors_on(theme, own, ground)
        .iter()
        .map(|color| parse_color(color).unwrap_or(FALLBACK_GREY))
        .collect();
    if chart.chart_kind.is_pie_like() {
        if let Some(first) = chart.series.first_mut() {
            first.point_colors = picked;
        }
    } else {
        for (series, color) in chart.series.iter_mut().zip(picked) {
            series.color = color;
        }
    }
}

/// The slide's own plain background colour, when it has one other than the theme's and
/// no gradient, picture or pattern covers it.
fn plain_ground<'a>(
    course: &'a Course,
    slide: &'a Slide,
    ov: &AuthoringPreviewOverride<'a>,
) -> Option<&'a coursecraft_course::Color> {
    let theme = ov.theme.unwrap_or(&course.theme);
    let ground = slide_background_with_override(course, slide, ov);
    let master = ov.master.unwrap_or(slide.master.as_deref());
    (*ground != theme.background
        && ground.is_valid()
        && course
            .slide_background_fill_with_master(slide, master)
            .is_none())
    .then_some(ground)
}

/// The plain colour behind a chart on `slide`, whose own background is `background`:
/// what its automatic colours stand out from. `None` is the theme's background.
#[must_use]
pub fn chart_ground<'a>(
    course: &'a Course,
    slide: &'a Slide,
    background: Option<&'a coursecraft_course::Color>,
) -> Option<&'a coursecraft_course::Color> {
    background
        .filter(|own| parse_color(own).is_some_and(|color| color.a() >= 180))
        .or_else(|| plain_ground(course, slide, &AuthoringPreviewOverride::default()))
}

/// The colours the slices or series of a chart on `slide` are drawn with, for the
/// editor. Empty for other objects.
#[must_use]
pub fn chart_drawn_colors(
    course: &Course,
    slide: &Slide,
    kind: &ObjectKind,
) -> Vec<coursecraft_course::Color> {
    let ObjectKind::Chart {
        chart_kind,
        categories,
        series,
        background,
        ..
    } = kind
    else {
        return Vec::new();
    };
    coursecraft_course::chart_fill_colors(
        *chart_kind,
        series,
        categories.len(),
        &course.theme,
        chart_ground(course, slide, background.as_ref()),
    )
}

/// Measure the automatic colours of the charts among `items` against the slide's own
/// plain background. A gradient, picture or pattern has no one colour to measure
/// against: there the theme's background stays the measure, and a chart with a
/// background of its own is measured against that.
fn ground_charts(
    course: &Course,
    slide: &Slide,
    ov: &AuthoringPreviewOverride<'_>,
    items: &mut [DrawItem],
) {
    let picks = |item: &DrawItem| matches!(&item.visual, Visual::Chart(chart) if chart.own_colors.is_some());
    if !items.iter().any(picks) {
        return;
    }
    let theme = ov.theme.unwrap_or(&course.theme);
    let Some(ground) = plain_ground(course, slide, ov) else {
        return;
    };
    for item in items {
        if let Visual::Chart(chart) = &mut item.visual
            && !chart_covers_slide(chart)
        {
            pick_chart_colors(chart, theme, Some(ground));
        }
    }
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s.get(..end).unwrap_or_default().to_owned()
}

/// Stamp what a chart takes from its course onto a composed chart item: the direction,
/// the number marks and the text of an empty pie.
pub fn stamp_authoring_chart_context(course: &Course, item: &mut DrawItem) {
    if let Visual::Chart(chart) = &mut item.visual {
        chart.rtl = crate::chrome::course_is_rtl(course);
        chart.number_marks = coursecraft_course::ChartNumberMarks::of(course.slides_language());
        chart.no_positive_label = course.chrome_string("chartNoPositiveData").to_owned();
    }
}

fn chart_allows_flip(visible: bool, kind: &ObjectKind) -> bool {
    visible && !matches!(kind, ObjectKind::Chart { .. })
}

/// Resolve a table. With a style, cells without a fill or edge of their own
/// take the style's; without one the header row is bold and unfilled header
/// cells get a faint accent wash, unless the table keeps a plain header.
fn resolve_table(
    columns: &[f32],
    rows: &[coursecraft_course::TableRow],
    borders: &coursecraft_course::TableBorders,
    look: &TableLook<'_>,
    accent: egui::Color32,
    theme: Option<&coursecraft_course::Theme>,
    visited_links: Option<&std::collections::HashSet<coursecraft_course::Link>>,
) -> ResolvedTable {
    let header_row = look.header_row;
    let opts = coursecraft_course::TableStyleOptions {
        header_row,
        total_row: look.total_row,
        first_column: look.first_column,
        last_column: look.last_column,
        banded_rows: look.banded_rows,
        banded_columns: look.banded_columns,
    };
    let row_count = rows.len();
    let theme_text = theme.map_or_else(
        || coursecraft_course::Color("#000000".into()),
        |t| t.text.clone(),
    );
    // Table-wide lines replace the style's grid, as does hiding it (No Border).
    let style_edges = borders.is_empty();
    let resolved_rows = rows
        .iter()
        .enumerate()
        .map(|(row_index, row)| {
            let header = header_row && row_index == 0;
            // The default header look, for tables without a style or a plain header.
            let auto_header = header && !look.plain_header;
            let col_count = columns.len().max(row.cells.len());
            let cells = row
                .cells
                .iter()
                .enumerate()
                .map(|(col_index, cell)| {
                    let place = coursecraft_course::CellPlace::at(
                        row_index, col_index, row_count, col_count, opts,
                    );
                    let styled = look
                        .style
                        .map(|style| coursecraft_course::cell_look(style, place, &theme_text));
                    let own_color = parse_color(&cell.style.color).unwrap_or(DEFAULT_TEXT_COLOR);
                    let style_color = styled
                        .as_ref()
                        .and_then(|l| l.text.as_ref())
                        .and_then(parse_color)
                        .unwrap_or(own_color);
                    let mut runs = resolve_text_runs_links(
                        &cell.text,
                        &cell.style,
                        &cell.runs,
                        None,
                        style_color,
                        accent,
                        theme,
                        visited_links,
                    );
                    let bold = styled.as_ref().map_or(auto_header, |l| l.bold);
                    if bold {
                        for (index, run) in runs.iter_mut().enumerate() {
                            run.bold = true;
                            if cell.style.weight.is_none()
                                && cell
                                    .runs
                                    .get(index)
                                    .and_then(|source| source.weight)
                                    .is_none()
                            {
                                run.weight = None;
                            }
                        }
                    }
                    let style_fill = styled
                        .as_ref()
                        .and_then(|l| l.fill.as_ref())
                        .and_then(parse_color);
                    let fill = cell
                        .fill
                        .as_ref()
                        .and_then(parse_color)
                        .or(style_fill)
                        .or_else(|| {
                            (auto_header && styled.is_none()).then(|| {
                                egui::Color32::from_rgba_unmultiplied(
                                    accent.r(),
                                    accent.g(),
                                    accent.b(),
                                    38,
                                )
                            })
                        });
                    ResolvedTableCell {
                        text: ResolvedCellText {
                            runs,
                            align: cell.style.align,
                            valign: cell.valign,
                            paragraphs: cell.paragraphs.clone(),
                        },
                        fill,
                        row_span: cell.row_span.max(1),
                        col_span: cell.col_span.max(1),
                        edges: {
                            let own = cell.borders.sides();
                            std::array::from_fn(|side| {
                                own[side].and_then(resolve_outline).or_else(|| {
                                    styled
                                        .as_ref()
                                        .filter(|_| style_edges)
                                        .and_then(|l| l.edges[side].as_ref())
                                        .and_then(resolve_outline)
                                })
                            })
                        },
                        margins: cell.margins.map_or(
                            [coursecraft_course::TABLE_CELL_MARGIN; 4],
                            |m| {
                                [
                                    cell_margin(m.left),
                                    cell_margin(m.top),
                                    cell_margin(m.right),
                                    cell_margin(m.bottom),
                                ]
                            },
                        ),
                    }
                })
                .collect();
            ResolvedTableRow {
                height: row.height,
                cells,
            }
        })
        .collect();
    ResolvedTable {
        columns: columns.to_vec(),
        rows: resolved_rows,
        outer: borders.outer.as_ref().and_then(resolve_outline),
        inner: borders.inner.as_ref().and_then(resolve_outline),
        header_row,
    }
}

/// Sanitise a stored path for drawing: finite fractions inside the frame, at
/// most the limit, and a fill only when closed.
fn resolve_path(
    path: &coursecraft_course::Path,
    state_overrides: &ResolvedStateOverrides<'_>,
    default_txt_color: egui::Color32,
    default_btn_color: egui::Color32,
    theme: Option<&coursecraft_course::Theme>,
    visited_links: Option<&std::collections::HashSet<coursecraft_course::Link>>,
) -> Option<ResolvedPath> {
    let clean_points = |pts: &[PathPoint]| -> Vec<PathPoint> {
        pts.iter()
            .take(coursecraft_course::PATH_MAX_POINTS)
            .filter(|point| point.x.is_finite() && point.y.is_finite())
            .map(|point| PathPoint {
                x: point.x.clamp(0.0, 1.0),
                y: point.y.clamp(0.0, 1.0),
            })
            .collect()
    };
    let points = clean_points(&path.points);
    if points.len() < coursecraft_course::PATH_MIN_POINTS {
        return None;
    }
    let subpaths: Vec<ResolvedSubpath> = path
        .subpaths
        .iter()
        .filter_map(|sub| {
            let pts = clean_points(&sub.points);
            (pts.len() >= coursecraft_course::PATH_MIN_POINTS).then_some(ResolvedSubpath {
                points: pts,
                closed: sub.closed,
            })
        })
        .collect();
    let start_end = path.start_end;
    let end_end = path.end_end;
    let connector = path
        .connector
        .filter(|_| points.len() == coursecraft_course::PATH_MIN_POINTS && subpaths.is_empty());
    let fill = if path.closed {
        state_overrides
            .fill
            .and_then(parse_color)
            .or_else(|| path.fill.as_ref().and_then(parse_color))
    } else {
        None
    };
    let fill_style = if path.closed {
        match state_overrides.fill_style {
            NullableOverride::Set(fs) => resolve_fill_style(fs),
            NullableOverride::Clear => None,
            NullableOverride::Inherit => path.fill_style.as_ref().and_then(resolve_fill_style),
        }
    } else {
        None
    };
    let outline = match state_overrides.outline {
        NullableOverride::Set(o) => resolve_outline(o),
        NullableOverride::Clear => None,
        NullableOverride::Inherit => resolve_outline(&path.outline),
    };
    let text = path.text.as_ref().map(|text| {
        let style = state_overrides.text_style.unwrap_or(&text.style);
        ResolvedShapeText {
            runs: resolve_state_text_runs(
                &text.text,
                &text.style,
                &text.runs,
                state_overrides,
                None,
                (default_txt_color, default_btn_color, theme),
                visited_links,
            ),
            align: style.align,
            valign: style.valign,
            paragraphs: state_overrides
                .paragraphs
                .map(<[coursecraft_course::Paragraph]>::to_vec)
                .unwrap_or_else(|| text.paragraphs.clone()),
            autofit: state_overrides.autofit.unwrap_or(text.autofit),
            wrap: style.wrap,
            insets: style.insets,
            direction: style.direction,
            columns: style.columns.clamp(1, coursecraft_course::MAX_TEXT_COLUMNS),
            column_gap: style
                .column_gap
                .unwrap_or(coursecraft_course::DEFAULT_COLUMN_GAP),
        }
    });
    Some(ResolvedPath {
        points,
        style: path.style,
        closed: path.closed,
        subpaths,
        fill,
        fill_style,
        outline,
        start_end,
        end_end,
        connector,
        text,
    })
}

/// Rotate `point` clockwise by `degrees` about `centre`.
#[must_use]
pub fn rotate_point(point: egui::Pos2, centre: egui::Pos2, degrees: f32) -> egui::Pos2 {
    if !degrees.is_finite() || degrees == 0.0 {
        return point;
    }
    let radians = degrees.to_radians();
    let (sin, cos) = radians.sin_cos();
    let dx = point.x - centre.x;
    let dy = point.y - centre.y;
    egui::pos2(
        centre.x + dx * cos - dy * sin,
        centre.y + dx * sin + dy * cos,
    )
}

/// Mirror `point` about `centre` on the requested axes.
#[must_use]
pub fn flip_point(point: egui::Pos2, centre: egui::Pos2, flip_h: bool, flip_v: bool) -> egui::Pos2 {
    egui::pos2(
        if flip_h {
            2.0 * centre.x - point.x
        } else {
            point.x
        },
        if flip_v {
            2.0 * centre.y - point.y
        } else {
            point.y
        },
    )
}

/// Map a slide-space point into an item's unrotated, unflipped frame space.
#[must_use]
pub fn item_local_point(item: &DrawItem, point: egui::Pos2) -> egui::Pos2 {
    let centre = item.rect.center();
    let point = flip_point(point, centre, item.flip_h, item.flip_v);
    rotate_point(point, centre, -item.rotation)
}

/// Whether `slide_pos` lies inside the resting (non-hovered) frame of an object
/// or interactive group that defines a `hover` `frame` override.
#[must_use]
pub(crate) fn resting_hover_hold_contains(
    player: &Player<'_>,
    object_or_group_id: &str,
    clip_rect: Option<egui::Rect>,
    slide_pos: egui::Pos2,
) -> bool {
    if !slide_pos.x.is_finite() || !slide_pos.y.is_finite() {
        return false;
    }
    if let Some(clip) = clip_rect
        && !clip.contains(slide_pos)
    {
        return false;
    }
    let Some(slide) = player.current_slide() else {
        return false;
    };
    let object_holds = |object: &Object| -> bool {
        if !object
            .states
            .iter()
            .any(|s| s.name == "hover" && s.frame.is_some())
        {
            return false;
        }
        let runtime_state = player
            .object_state(&object.id)
            .unwrap_or_else(|| object.start_state());
        if runtime_state == "disabled" || runtime_state == "hidden" {
            return false;
        }
        let Some(raw_bounds) = player.object_current_bounds(&object.id) else {
            return false;
        };
        let Some(mut bounds) = validate_frame(&raw_bounds) else {
            return false;
        };
        let overrides = resolve_state_overrides(object, runtime_state, PointerState::None);
        if let Some(scale) = overrides.scale {
            let scale = coursecraft_course::clamp_state_scale(scale);
            let scaled_size = bounds.size() * scale;
            if scaled_size.x.is_finite()
                && scaled_size.y.is_finite()
                && scaled_size.x > 0.0
                && scaled_size.y > 0.0
            {
                bounds = egui::Rect::from_center_size(bounds.center(), scaled_size);
            }
        }
        if let Some(panel_id) = object.panel.as_deref() {
            let offset = player.panel_offset(panel_id);
            if offset.is_finite() && offset.abs() > f32::EPSILON {
                bounds = bounds.translate(egui::vec2(0.0, -offset));
            }
        }
        let sample_rot = player
            .sample_object(&object.id)
            .map_or(0.0, |s| s.rotation_deg);
        let rotation = coursecraft_course::normalize_rotation(
            overrides.rotation.unwrap_or(object.rotation) + sample_rot,
        );
        let flip_h = overrides.flip_h.unwrap_or(object.flip_h);
        let flip_v = overrides.flip_v.unwrap_or(object.flip_v);
        let centre = bounds.center();
        let local = rotate_point(
            flip_point(slide_pos, centre, flip_h, flip_v),
            centre,
            -rotation,
        );
        bounds.contains(local)
    };
    if let Some((object, _)) = slide.object(object_or_group_id) {
        return object_holds(object);
    }
    if let Some((group, owner)) = slide.interactive_group(object_or_group_id) {
        let objects = match owner {
            None => slide.objects.as_slice(),
            Some(layer_id) => match slide.layer(layer_id) {
                Some(layer) => layer.objects.as_slice(),
                None => return false,
            },
        };
        return objects
            .iter()
            .any(|obj| obj.group.as_deref() == Some(group.id.as_str()) && object_holds(obj));
    }
    false
}

fn rect_corners(
    rect: egui::Rect,
    centre: egui::Pos2,
    rotation: f32,
    flip_h: bool,
    flip_v: bool,
) -> [egui::Pos2; 4] {
    [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ]
    .map(|corner| {
        let corner = rotate_point(corner, centre, rotation);
        flip_point(corner, centre, flip_h, flip_v)
    })
}

fn corners_bounds(corners: [egui::Pos2; 4]) -> egui::Rect {
    let mut min = corners[0];
    let mut max = corners[0];
    for corner in corners.into_iter().skip(1) {
        min.x = min.x.min(corner.x);
        min.y = min.y.min(corner.y);
        max.x = max.x.max(corner.x);
        max.y = max.y.max(corner.y);
    }
    egui::Rect::from_min_max(min, max)
}

/// The content rectangle of an item: for a framed picture this is the area inside
/// the frame's decorative surround; for everything else it is `item.rect`.
#[must_use]
pub fn item_content_rect(item: &DrawItem) -> egui::Rect {
    if let Visual::Image { frame: Some(f), .. } = &item.visual {
        crate::frame_layout::frame_content_rect(f.kind, item.rect, f.thickness)
    } else {
        item.rect
    }
}

/// The four slide-space corners of an item's rotated and flipped frame.
#[must_use]
pub fn item_corners(item: &DrawItem) -> [egui::Pos2; 4] {
    rect_corners(
        item.rect,
        item.rect.center(),
        item.rotation,
        item.flip_h,
        item.flip_v,
    )
}

/// The four slide-space corners of an item's rotated and flipped content rectangle.
#[must_use]
pub fn item_content_corners(item: &DrawItem) -> [egui::Pos2; 4] {
    rect_corners(
        item_content_rect(item),
        item.rect.center(),
        item.rotation,
        item.flip_h,
        item.flip_v,
    )
}

/// The axis-aligned bounding box of an item's rotated frame.
#[must_use]
pub fn item_bounds(item: &DrawItem) -> egui::Rect {
    if item.rotation == 0.0 && !item.flip_h && !item.flip_v {
        return item.rect;
    }
    corners_bounds(item_corners(item))
}

/// The axis-aligned bounding box of an item's rotated content rectangle.
#[must_use]
pub fn item_content_bounds(item: &DrawItem) -> egui::Rect {
    let content = item_content_rect(item);
    if item.rotation == 0.0 && !item.flip_h && !item.flip_v {
        return content;
    }
    corners_bounds(item_content_corners(item))
}

/// Where a DOM overlay (web video or iframe) for `item` goes: its frame in screen
/// pixels as `[x, y, w, h]`, or `None` while the overlay must hide.
/// Transformed screen-space geometry for a DOM overlay (web object or inline video).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayGeometry {
    /// Unrotated border box `[x, y, w, h]` in CSS pixels, centred on the final screen centre.
    pub rect: [f32; 4],
    /// 2D affine transform applied around `rect`'s centre.
    pub transform: coursecraft_playback::OverlayTransform,
    /// Optional local-space wipe reveal `[min_x, min_y, max_x, max_y]` in `[0, 1]`.
    pub local_clip: Option<[f32; 4]>,
    /// Effective opacity in `[0.0, 1.0]`.
    pub opacity: f32,
    /// Screen-space visible viewport clip `[x, y, w, h]` (slide rect intersected with any scroll panel clip).
    pub visible_clip: [f32; 4],
}

impl OverlayGeometry {
    /// Axis-aligned screen bounding box `[x, y, w, h]` after applying [`Self::transform`].
    #[must_use]
    pub fn screen_bounds(self) -> [f32; 4] {
        self.transform.screen_bounds(self.rect)
    }
}

/// Computes the exact screen-space [`OverlayGeometry`] for a DOM overlay item,
/// matching `MeshPost::apply` + `paint_group_run` (including rotation, flips,
/// animation scale, `group_anim`, lightbox, zoom, and letterboxing).
///
/// Returns `None` when the item has zero opacity, degenerate scale/transform,
/// zero wipe area, or lies completely outside the slide / scroll-panel clip.
#[must_use]
pub fn overlay_screen_geometry(
    transform: &crate::layout::SlideTransform,
    item: &DrawItem,
) -> Option<OverlayGeometry> {
    let mut opacity = if item.opacity.is_finite() {
        item.opacity
    } else {
        0.0
    };
    if opacity <= 0.0 {
        return None;
    }
    let (anim_sx, anim_sy) = item.anim.scale;
    if !(anim_sx.is_finite() && anim_sy.is_finite()) || anim_sx < 1e-4 || anim_sy < 1e-4 {
        return None;
    }
    let visual_rect = transform.to_screen_rect(item.rect);
    if !visual_rect.is_finite() || visual_rect.width() <= 0.0 || visual_rect.height() <= 0.0 {
        return None;
    }
    let w0 = visual_rect.width() / anim_sx;
    let h0 = visual_rect.height() / anim_sy;
    if !w0.is_finite() || !h0.is_finite() || w0 < 0.25 || h0 < 0.25 {
        return None;
    }
    let c = visual_rect.center();
    let m_item = coursecraft_playback::OverlayTransform::from_scale_rot_flip(
        anim_sx,
        anim_sy,
        item.rotation,
        item.flip_h,
        item.flip_v,
    );

    let (c_final, combined) = if let Some(ga) = &item.group_anim {
        let gop = if ga.sample.opacity.is_finite() {
            ga.sample.opacity
        } else {
            1.0
        };
        opacity = (opacity * gop).clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return None;
        }
        let gsx = if ga.sample.scale.0.is_finite() {
            ga.sample.scale.0.max(0.0)
        } else {
            1.0
        };
        let gsy = if ga.sample.scale.1.is_finite() {
            ga.sample.scale.1.max(0.0)
        } else {
            1.0
        };
        let grot = if ga.sample.rotation_deg.is_finite() {
            ga.sample.rotation_deg
        } else {
            0.0
        };
        let goff_x = if ga.sample.offset.0.is_finite() {
            ga.sample.offset.0 * transform.scale()
        } else {
            0.0
        };
        let goff_y = if ga.sample.offset.1.is_finite() {
            ga.sample.offset.1 * transform.scale()
        } else {
            0.0
        };
        let gc = transform.to_screen_rect(ga.frame).center();
        let m_group = coursecraft_playback::OverlayTransform::from_scale_rot_flip(
            gsx, gsy, grot, false, false,
        );
        let rel_x = c.x - gc.x;
        let rel_y = c.y - gc.y;
        let c_final = egui::pos2(
            gc.x + goff_x + m_group.a * rel_x + m_group.c * rel_y,
            gc.y + goff_y + m_group.b * rel_x + m_group.d * rel_y,
        );
        (c_final, m_item.then(m_group))
    } else {
        opacity = opacity.clamp(0.0, 1.0);
        (c, m_item)
    };

    if combined.is_degenerate() || !c_final.x.is_finite() || !c_final.y.is_finite() {
        return None;
    }

    let rect = if item.group_anim.is_none()
        && (anim_sx - 1.0).abs() < 1e-6
        && (anim_sy - 1.0).abs() < 1e-6
    {
        [
            visual_rect.min.x,
            visual_rect.min.y,
            visual_rect.width(),
            visual_rect.height(),
        ]
    } else {
        [c_final.x - w0 * 0.5, c_final.y - h0 * 0.5, w0, h0]
    };
    let local_clip = if let Some(frac) = item.clip {
        let min_x = if frac.min_x.is_finite() {
            frac.min_x.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let min_y = if frac.min_y.is_finite() {
            frac.min_y.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let max_x = if frac.max_x.is_finite() {
            frac.max_x.clamp(min_x, 1.0)
        } else {
            min_x
        };
        let max_y = if frac.max_y.is_finite() {
            frac.max_y.clamp(min_y, 1.0)
        } else {
            min_y
        };
        if (max_x - min_x) * w0 < 0.25 || (max_y - min_y) * h0 < 0.25 {
            return None;
        }
        if min_x <= 0.0 && min_y <= 0.0 && max_x >= 1.0 && max_y >= 1.0 {
            None
        } else {
            Some([min_x, min_y, max_x, max_y])
        }
    } else {
        None
    };

    let mut vis = transform.slide_rect();
    if let Some(item_clip) = item.clip_rect {
        vis = vis.intersect(transform.to_screen_rect(item_clip));
    }
    if !vis.is_finite() || vis.width() < 0.25 || vis.height() < 0.25 {
        return None;
    }
    let sb = combined.screen_bounds(rect);
    let sb_rect = egui::Rect::from_min_size(egui::pos2(sb[0], sb[1]), egui::vec2(sb[2], sb[3]));
    let inter = sb_rect.intersect(vis);
    if !inter.is_finite() || inter.width() < 0.25 || inter.height() < 0.25 {
        return None;
    }

    Some(OverlayGeometry {
        rect,
        transform: combined,
        local_clip,
        opacity,
        visible_clip: [vis.min.x, vis.min.y, vis.width(), vis.height()],
    })
}

///
/// An overlay cannot be cut to a scroll panel's viewport, so an item that is not
/// wholly inside its `clip_rect` hides, and the canvas poster, which is clipped,
/// shows instead.
#[must_use]
pub fn overlay_screen_rect(
    transform: &crate::layout::SlideTransform,
    item: &DrawItem,
) -> Option<[f32; 4]> {
    if let Some(clip) = item.clip_rect
        && clip.is_positive()
    {
        let tolerance = 0.5;
        let inside = item.rect.min.x >= clip.min.x - tolerance
            && item.rect.min.y >= clip.min.y - tolerance
            && item.rect.max.x <= clip.max.x + tolerance
            && item.rect.max.y <= clip.max.y + tolerance;
        if !inside {
            return None;
        }
    }
    let r = transform.to_screen_rect(item.rect);
    Some([r.min.x, r.min.y, r.width(), r.height()])
}

/// Visible screen-space clip bounds `[x, y, w, h]` for a DOM overlay (web video
/// or web object), intersecting the slide frame with any scroll-panel `clip_rect`
/// and any fractional animation reveal `clip` (`ClipFrac`).
#[must_use]
pub fn overlay_visible_clip(
    transform: &crate::layout::SlideTransform,
    item: &DrawItem,
) -> [f32; 4] {
    let mut clip = transform.slide_rect();
    if let Some(item_clip) = item.clip_rect {
        clip = clip.intersect(transform.to_screen_rect(item_clip));
    }
    if let Some(frac) = item.clip {
        let min_x = if frac.min_x.is_finite() {
            frac.min_x.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let min_y = if frac.min_y.is_finite() {
            frac.min_y.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let max_x = if frac.max_x.is_finite() {
            frac.max_x.clamp(min_x, 1.0)
        } else {
            min_x
        };
        let max_y = if frac.max_y.is_finite() {
            frac.max_y.clamp(min_y, 1.0)
        } else {
            min_y
        };
        let sub_x = item.rect.min.x + min_x * item.rect.width();
        let sub_y = item.rect.min.y + min_y * item.rect.height();
        let sub_w = (max_x - min_x) * item.rect.width();
        let sub_h = (max_y - min_y) * item.rect.height();
        let sub_screen = transform.to_screen_rect(egui::Rect::from_min_size(
            egui::pos2(sub_x, sub_y),
            egui::vec2(sub_w, sub_h),
        ));
        clip = clip.intersect(sub_screen);
    }
    if !clip.is_finite() || !clip.is_positive() {
        return [0.0, 0.0, 0.0, 0.0];
    }
    [clip.min.x, clip.min.y, clip.width(), clip.height()]
}

/// The link under `point` in slide coordinates, if any.
#[must_use]
pub fn item_link_at(item: &DrawItem, point: egui::Pos2) -> Option<&ResolvedLinkRect> {
    if item.links.is_empty()
        || !point.x.is_finite()
        || !point.y.is_finite()
        || !item.rect.is_positive()
    {
        return None;
    }
    if let Some(clip) = item.clip_rect
        && !clip.contains(point)
    {
        return None;
    }
    // Text is never mirrored (the painter only turns it, by the opposite angle
    // under one flip), so undo exactly that transform, not the object's own.
    // A table is transformed whole (rotate, then mirror), like any other item.
    let point = if (item.flip_h || item.flip_v)
        && !matches!(item.visual, Visual::Table(_) | Visual::Chart(_))
    {
        let centre = item.rect.center();
        let turn = if item.flip_h == item.flip_v {
            -item.rotation
        } else {
            item.rotation
        };
        rotate_point(point, centre, turn)
    } else {
        item_local_point(item, point)
    };
    let width = item.rect.width();
    let height = item.rect.height();
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return None;
    }
    let fraction = egui::pos2(
        (point.x - item.rect.min.x) / width,
        (point.y - item.rect.min.y) / height,
    );
    item.links
        .iter()
        .rev()
        .find(|link| link.rect.contains(fraction))
}

/// Whether `point` in slide coordinates hits `item`.
///
/// A path hits within `max(6 px, stroke/2 + 2 px)` of its flattened line, or
/// anywhere inside a closed, filled one. Every other kind keeps frame hit
/// testing. This is the one rule the player and the editor use. Rotation and
/// flips are undone first, so the hit shape is the exact rotated frame.
#[must_use]
pub fn item_hit_test(item: &DrawItem, point: egui::Pos2) -> bool {
    item_hit_test_scaled(item, point, 1.0)
}

/// Like [`item_hit_test`], with the pixel tolerance given in screen pixels.
///
/// `scale` is screen pixels per slide pixel. A path hits within
/// `max(6 / scale, stroke/2 + 2)` slide pixels of its line, so a thin line stays
/// as easy to click when the slide is zoomed out. A `scale` that is not a
/// positive finite number counts as 1.
#[must_use]
pub fn item_hit_test_scaled(item: &DrawItem, point: egui::Pos2, scale: f32) -> bool {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    if !point.x.is_finite() || !point.y.is_finite() || !item.rect.is_positive() {
        return false;
    }
    if let Some(clip) = item.clip_rect
        && !clip.contains(point)
    {
        return false;
    }
    let point = item_local_point(item, point);
    if let Visual::Hotspot { shape, points, .. } = &item.visual {
        return hotspot_hit_test(item.rect, *shape, points, point);
    }
    let Visual::Path(path) = &item.visual else {
        return item_content_rect(item).contains(point);
    };
    let to_slide = |points: &[PathPoint]| -> Vec<crate::path_geometry::Pt> {
        points
            .iter()
            .map(|p| {
                (
                    item.rect.min.x + p.x * item.rect.width(),
                    item.rect.min.y + p.y * item.rect.height(),
                )
            })
            .collect()
    };
    let half_stroke = path
        .outline
        .as_ref()
        .map_or(0.0, |outline| outline.width * 0.5);
    let threshold = (half_stroke + 2.0).max(6.0 / scale);
    let target = (point.x, point.y);
    // The main contour, then every subpath. Closed contours fill together with
    // even-odd winding, as they draw, so a hole is not a hit.
    let mut crossings = 0usize;
    let contours = std::iter::once((to_slide(&path.points), path.closed, path.connector)).chain(
        path.subpaths
            .iter()
            .map(|sub| (to_slide(&sub.points), sub.closed, None)),
    );
    for (points, closed, connector) in contours {
        let flat = crate::path_geometry::flatten(&points, path.style, connector, closed);
        if crate::path_geometry::path_distance(&flat, target) <= threshold {
            return true;
        }
        if closed && crate::path_geometry::path_contains(&flat, target) {
            crossings += 1;
        }
    }
    // A path with a colour fill or a gradient or picture fill style has a fill.
    let has_fill = path.fill.is_some() || path.fill_style.is_some();
    has_fill && crossings % 2 == 1
}

/// Exact-shape hit test for a [`Visual::Hotspot`] in unrotated local coordinates.
fn hotspot_hit_test(
    rect: egui::Rect,
    shape: HotspotObjectShape,
    points: &[PathPoint],
    point: egui::Pos2,
) -> bool {
    if !point.x.is_finite() || !point.y.is_finite() {
        return false;
    }
    match shape {
        HotspotObjectShape::Rect => rect.contains(point),
        HotspotObjectShape::Oval => {
            let rx = rect.width() * 0.5;
            let ry = rect.height() * 0.5;
            if !rx.is_finite() || !ry.is_finite() || rx <= 0.0 || ry <= 0.0 {
                return false;
            }
            let center = rect.center();
            let dx = (point.x - center.x) / rx;
            let dy = (point.y - center.y) / ry;
            dx * dx + dy * dy <= 1.0
        }
        HotspotObjectShape::Freeform => {
            if points.len() < 3 {
                return false;
            }
            let mut verts = Vec::with_capacity(points.len());
            for p in points {
                if !p.x.is_finite() || !p.y.is_finite() {
                    return false;
                }
                let x = rect.min.x + p.x * rect.width();
                let y = rect.min.y + p.y * rect.height();
                if !x.is_finite() || !y.is_finite() {
                    return false;
                }
                verts.push((x, y));
            }
            crate::path_geometry::path_contains(&verts, (point.x, point.y))
        }
    }
}

///
/// Returns `None` if the object frame is invalid, or for non-visual objects (such as audio).
/// Timing and hidden-state filtering are left to the caller.
#[must_use]
pub fn compose_object(object: &Object, current_state: &str) -> Option<DrawItem> {
    compose_object_with_theme(object, current_state, None)
}

/// Compose a single object with an optional course theme.
#[must_use]
pub fn compose_object_with_theme(
    object: &Object,
    current_state: &str,
    theme: Option<&coursecraft_course::Theme>,
) -> Option<DrawItem> {
    compose_object_with_value(object, current_state, theme, None)
}

/// Compose an object with the value its input variable currently holds.
///
/// `value` is `None` on the authoring canvas with no course variable, or for
/// non-input objects. Inputs read their displayed value from the variable on
/// every frame, so a `set_variable` action moves a slider.
#[must_use]
pub fn compose_object_with_value(
    object: &Object,
    current_state: &str,
    theme: Option<&coursecraft_course::Theme>,
    value: Option<&Value>,
) -> Option<DrawItem> {
    compose_object_opts(
        object,
        current_state,
        theme,
        value,
        ComposeOpts {
            authoring: true,
            ..ComposeOpts::default()
        },
    )
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PointerState {
    #[default]
    None,
    Hovered,
    Pressed,
}

fn pointer_state_for(
    hovered: Option<&str>,
    pressed: Option<&str>,
    object_id: &str,
) -> PointerState {
    if pressed == Some(object_id) {
        PointerState::Pressed
    } else if hovered == Some(object_id) {
        PointerState::Hovered
    } else {
        PointerState::None
    }
}

#[derive(Debug, Clone, Copy, Default)]
enum NullableOverride<T> {
    #[default]
    Inherit,
    Set(T),
    Clear,
}

fn apply_nullable<'a, T>(dst: &mut NullableOverride<&'a T>, val: Option<&'a T>, clear: bool) {
    if let Some(v) = val {
        *dst = NullableOverride::Set(v);
    } else if clear {
        *dst = NullableOverride::Clear;
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct ResolvedStateOverrides<'a> {
    fill: Option<&'a coursecraft_course::Color>,
    text: Option<&'a str>,
    src: Option<&'a str>,
    fill_style: NullableOverride<&'a coursecraft_course::FillStyle>,
    outline: NullableOverride<&'a coursecraft_course::Outline>,
    text_style: Option<&'a TextStyle>,
    runs: Option<&'a [coursecraft_course::TextRun]>,
    paragraphs: Option<&'a [coursecraft_course::Paragraph]>,
    autofit: Option<Autofit>,
    opacity: Option<f32>,
    shadow: NullableOverride<&'a coursecraft_course::Shadow>,
    glow: NullableOverride<&'a coursecraft_course::Glow>,
    crop: NullableOverride<&'a coursecraft_course::CropRect>,
    image_shape: NullableOverride<coursecraft_course::ShapeKind>,
    rotation: Option<f32>,
    flip_h: Option<bool>,
    flip_v: Option<bool>,
    scale: Option<f32>,
    frame: Option<coursecraft_course::Rect>,
}

fn resolve_state_text_runs(
    base_text: &str,
    base_style: &TextStyle,
    base_runs: &[coursecraft_course::TextRun],
    state_overrides: &ResolvedStateOverrides<'_>,
    override_fill_color: Option<egui::Color32>,
    (default_txt_color, link_color, theme): (
        egui::Color32,
        egui::Color32,
        Option<&coursecraft_course::Theme>,
    ),
    visited_links: Option<&std::collections::HashSet<coursecraft_course::Link>>,
) -> Vec<ResolvedTextRun> {
    let style = state_overrides.text_style.unwrap_or(base_style);
    let style_color = override_fill_color
        .unwrap_or_else(|| parse_color(&style.color).unwrap_or(default_txt_color));
    let (runs, override_text) = match state_overrides.runs {
        Some(r) if !r.is_empty() => (r, None),
        Some(_) => (&[][..], state_overrides.text),
        None => (base_runs, state_overrides.text),
    };
    resolve_text_runs_links(
        base_text,
        style,
        runs,
        override_text,
        style_color,
        link_color,
        theme,
        visited_links,
    )
}

fn resolve_button_text_style(
    st: &TextStyle,
    theme: Option<&coursecraft_course::Theme>,
    default_txt_color: egui::Color32,
) -> ResolvedButtonTextStyle {
    let legacy_body = crate::font::is_legacy_default_font(&st.font);
    let font = if legacy_body {
        theme
            .map(|t| t.font.as_str())
            .unwrap_or(&st.font)
            .to_owned()
    } else {
        st.font.clone()
    };
    let size = if st.size.is_finite() && st.size > 0.0 {
        st.size
    } else {
        20.0
    };
    let color = parse_color(&st.color).unwrap_or(default_txt_color);
    let weight = st.weight.or_else(|| {
        theme.filter(|_| !st.bold).and_then(|theme| {
            if legacy_body {
                theme.font_weight
            } else {
                theme.effective_font_weight(&font)
            }
        })
    });
    ResolvedButtonTextStyle {
        font,
        size,
        color,
        bold: st.bold,
        weight,
        italic: st.italic,
        underline: st.underline,
        strikethrough: st.strikethrough,
        baseline: st.baseline,
        letter_spacing: st.letter_spacing,
        align: st.align,
        valign: st.valign,
        wrap: st.wrap,
        insets: st.insets,
        direction: st.direction,
        caps: st.caps,
        underline_style: st.underline_style,
        underline_color: st.underline_color.as_ref().and_then(parse_color),
    }
}

/// The button label text and the rich runs a state gives it. Runs are empty
/// unless the state sets non-empty `runs`; then the label is the runs joined.
fn resolve_button_label_runs(
    base_label: &str,
    plain_label: String,
    effective_style: Option<&TextStyle>,
    state_overrides: &ResolvedStateOverrides<'_>,
    fill: egui::Color32,
    (default_txt_color, link_color, theme): (
        egui::Color32,
        egui::Color32,
        Option<&coursecraft_course::Theme>,
    ),
    visited_links: Option<&std::collections::HashSet<coursecraft_course::Link>>,
) -> (String, Vec<ResolvedTextRun>, Vec<bool>) {
    let Some(state_runs) = state_overrides.runs.filter(|r| !r.is_empty()) else {
        return (plain_label, Vec::new(), Vec::new());
    };
    let style = effective_style
        .cloned()
        .unwrap_or_else(|| default_button_style(fill));
    let color = parse_color(&style.color).unwrap_or(default_txt_color);
    let runs = resolve_text_runs_links(
        base_label,
        &style,
        state_runs,
        None,
        color,
        link_color,
        theme,
        visited_links,
    );
    let auto = effective_style.is_none();
    let auto_ink = state_runs
        .iter()
        .take(runs.len())
        .map(|r| auto && r.color.is_none() && r.link.is_none())
        .collect();
    (
        runs.iter().map(|r| r.text.as_str()).collect(),
        runs,
        auto_ink,
    )
}

/// The label style an unstyled button uses, with auto-contrast ink for `fill`.
fn default_button_style(fill: egui::Color32) -> TextStyle {
    let [r, g, b, a] = fill.to_srgba_unmultiplied();
    coursecraft_course::button_default_style(
        &coursecraft_course::Color(format!("#{r:02X}{g:02X}{b:02X}{a:02X}")),
        None,
    )
}

fn resolve_shape_text(
    shape: coursecraft_course::ShapeKind,
    text: Option<&coursecraft_course::ShapeText>,
    state_overrides: &ResolvedStateOverrides<'_>,
    theme: Option<&coursecraft_course::Theme>,
    (default_txt_color, default_btn_color): (egui::Color32, egui::Color32),
    visited_links: Option<&std::collections::HashSet<coursecraft_course::Link>>,
) -> Option<ResolvedShapeText> {
    if !shape_allows_text(shape) {
        return None;
    }
    if let Some(text) = text {
        let resolved_style = state_overrides.text_style.unwrap_or(&text.style);
        return Some(ResolvedShapeText {
            runs: resolve_state_text_runs(
                &text.text,
                &text.style,
                &text.runs,
                state_overrides,
                None,
                (default_txt_color, default_btn_color, theme),
                visited_links,
            ),
            align: resolved_style.align,
            valign: resolved_style.valign,
            paragraphs: state_overrides
                .paragraphs
                .map(<[coursecraft_course::Paragraph]>::to_vec)
                .unwrap_or_else(|| text.paragraphs.clone()),
            autofit: state_overrides.autofit.unwrap_or(text.autofit),
            wrap: resolved_style.wrap,
            insets: resolved_style.insets,
            direction: resolved_style.direction,
            columns: resolved_style
                .columns
                .clamp(1, coursecraft_course::MAX_TEXT_COLUMNS),
            column_gap: resolved_style
                .column_gap
                .unwrap_or(coursecraft_course::DEFAULT_COLUMN_GAP),
        });
    }
    if state_overrides.text.is_none() && !state_overrides.runs.is_some_and(|r| !r.is_empty()) {
        return None;
    }
    let base_style = TextStyle {
        color: theme.map_or_else(
            || coursecraft_course::Color(String::from("#1E293B")),
            |t| t.text.clone(),
        ),
        ..TextStyle::default()
    };
    let resolved_style = state_overrides.text_style.unwrap_or(&base_style);
    Some(ResolvedShapeText {
        runs: resolve_state_text_runs(
            "",
            &base_style,
            &[],
            state_overrides,
            None,
            (default_txt_color, default_btn_color, theme),
            visited_links,
        ),
        align: state_overrides
            .text_style
            .map_or(coursecraft_course::Align::Center, |s| s.align),
        valign: state_overrides
            .text_style
            .map_or(coursecraft_course::VAlign::Middle, |s| s.valign),
        paragraphs: state_overrides
            .paragraphs
            .map(<[coursecraft_course::Paragraph]>::to_vec)
            .unwrap_or_default(),
        autofit: state_overrides.autofit.unwrap_or(Autofit::None),
        wrap: resolved_style.wrap,
        insets: resolved_style.insets,
        direction: resolved_style.direction,
        columns: resolved_style
            .columns
            .clamp(1, coursecraft_course::MAX_TEXT_COLUMNS),
        column_gap: resolved_style
            .column_gap
            .unwrap_or(coursecraft_course::DEFAULT_COLUMN_GAP),
    })
}

/// Resolve an object's effective state overrides in layers:
/// base (`normal`) -> runtime state (`selected`, `visited`, custom...) -> `hover`/`down`.
/// `down` wins over `hover`, and pointer states are skipped when `disabled` or `hidden`.
fn resolve_state_overrides<'a>(
    object: &'a Object,
    current_state: &str,
    pointer: PointerState,
) -> ResolvedStateOverrides<'a> {
    let mut out = ResolvedStateOverrides::default();
    let apply = |out: &mut ResolvedStateOverrides<'a>, state: &'a coursecraft_course::StateDef| {
        if let Some(fill) = state.fill.as_ref() {
            out.fill = Some(fill);
        }
        if let Some(text) = state.text.as_deref() {
            out.text = Some(text);
        }
        if let Some(src) = state
            .src
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.src = Some(src);
        }
        if let Some(fs) = state.fill_style.as_ref() {
            out.fill_style = NullableOverride::Set(fs);
        } else if state.clear_fill_style || state.fill.is_some() {
            // ST-05: solid `fill` without `fill_style` suppresses lower layers' `fill_style`.
            out.fill_style = NullableOverride::Clear;
        }
        apply_nullable(
            &mut out.outline,
            state.outline.as_ref(),
            state.clear_outline,
        );
        if let Some(ts) = state.text_style.as_ref() {
            out.text_style = Some(ts);
        }
        if let Some(runs) = state.runs.as_deref() {
            out.runs = Some(runs);
        } else if state.text.is_some() {
            out.runs = None;
        }
        if let Some(paragraphs) = state.paragraphs.as_deref() {
            out.paragraphs = Some(paragraphs);
        }
        if let Some(autofit) = state.autofit {
            out.autofit = Some(autofit);
        }
        if let Some(opacity) = state.opacity {
            out.opacity = Some(opacity);
        }
        apply_nullable(&mut out.shadow, state.shadow.as_ref(), state.clear_shadow);
        apply_nullable(&mut out.glow, state.glow.as_ref(), state.clear_glow);
        apply_nullable(&mut out.crop, state.crop.as_ref(), state.clear_crop);
        if let Some(shape) = state.image_shape {
            out.image_shape = NullableOverride::Set(shape);
        } else if state.clear_image_shape {
            out.image_shape = NullableOverride::Clear;
        }
        if let Some(rotation) = state.rotation {
            out.rotation = Some(rotation);
        }
        if let Some(flip_h) = state.flip_h {
            out.flip_h = Some(flip_h);
        }
        if let Some(flip_v) = state.flip_v {
            out.flip_v = Some(flip_v);
        }
        if let Some(scale) = state.scale {
            out.scale = Some(coursecraft_course::clamp_state_scale(scale));
        }
        if let Some(frame) = state.frame {
            out.frame = Some(coursecraft_course::clamp_state_frame(frame));
        }
    };
    if current_state != "normal"
        && let Some(state) = object.states.iter().find(|s| s.name == current_state)
    {
        apply(&mut out, state);
    }
    if current_state != "disabled" && current_state != "hidden" {
        let pointer_name = match pointer {
            PointerState::Pressed => Some("down"),
            PointerState::Hovered => Some("hover"),
            PointerState::None => None,
        };
        if let Some(name) = pointer_name
            && let Some(state) = object.states.iter().find(|s| s.name == name)
        {
            apply(&mut out, state);
        }
    }
    out
}

/// The state blends a view keeps (M87 S3) and the clock they run on, so objects with a
/// `state_transition_ms` ease between looks. `None` draws every state at once.
#[derive(Debug, Clone, Copy)]
pub struct TweenCtx<'a> {
    pub tweens: &'a std::cell::RefCell<coursecraft_logic::state_tween::StateTweens>,
    /// A monotonic clock in milliseconds that keeps running while the slide is paused.
    pub now_ms: f64,
}

#[derive(Debug, Clone, Copy, Default)]
struct ComposeOpts<'a> {
    marker_open: bool,
    marker_pulse: bool,
    authoring: bool,
    timer_remaining_ms: Option<u32>,
    pointer: PointerState,
    tween: Option<TweenCtx<'a>>,
    /// Links the learner has opened this session; `None` in authoring.
    visited_links: Option<&'a std::collections::HashSet<coursecraft_course::Link>>,
}

/// The clock an animation is drawn at. With less motion it stands still: one that plays once
/// shows its end as soon as it starts, one that loops shows its first frame. When it ends for
/// the triggers does not change.
fn lottie_clock(player: &Player<'_>, id: &str, looping: bool) -> Option<u64> {
    let clock = player.media_clock_ms(id);
    if !player.reduced_motion() {
        return clock;
    }
    clock.filter(|_| !looping).map(|_| u64::from(u32::MAX))
}

fn apply_runtime_media_state(item: &mut DrawItem, player: &Player<'_>, id: &str) {
    if let Visual::Lottie { loop_playback, .. } = &item.visual {
        item.media_time_ms = lottie_clock(player, id, *loop_playback);
    }
    if let Visual::Video { playing, held, .. } = &mut item.visual {
        *playing = player.is_media_playing(id);
        *held = matches!(
            player.media_state(id),
            Some(
                MediaPlaybackState::PausedByTimeline
                    | MediaPlaybackState::PausedByPlayer
                    | MediaPlaybackState::PausedByVideoWindow
                    | MediaPlaybackState::PausedAtCue
            )
        );
    }
}

/// Compose a marker or panel as the running player draws it.
pub(crate) fn compose_object_with_runtime(
    object: &Object,
    current_state: &str,
    theme: Option<&coursecraft_course::Theme>,
    value: Option<&Value>,
    marker_open: bool,
) -> Option<DrawItem> {
    compose_object_with_runtime_and_timer(
        object,
        current_state,
        theme,
        value,
        marker_open,
        None,
        PointerState::None,
    )
}

/// Compose as the running player draws it, with a timer's live remaining time.
pub(crate) fn compose_object_with_runtime_and_timer(
    object: &Object,
    current_state: &str,
    theme: Option<&coursecraft_course::Theme>,
    value: Option<&Value>,
    marker_open: bool,
    timer_remaining_ms: Option<u32>,
    pointer: PointerState,
) -> Option<DrawItem> {
    compose_object_opts(
        object,
        current_state,
        theme,
        value,
        ComposeOpts {
            marker_open,
            marker_pulse: true,
            authoring: false,
            timer_remaining_ms,
            pointer,
            tween: None,
            visited_links: None,
        },
    )
}

/// As [`compose_object_with_runtime_and_timer`], with the session's visited links.
pub(crate) fn compose_object_with_runtime_links(
    object: &Object,
    current_state: &str,
    theme: Option<&coursecraft_course::Theme>,
    value: Option<&Value>,
    marker_open: bool,
    visited_links: Option<&std::collections::HashSet<coursecraft_course::Link>>,
) -> Option<DrawItem> {
    compose_object_opts(
        object,
        current_state,
        theme,
        value,
        ComposeOpts {
            marker_open,
            marker_pulse: true,
            authoring: false,
            visited_links,
            ..ComposeOpts::default()
        },
    )
}

fn resolve_timer_visual(
    duration_ms: u32,
    format: coursecraft_course::TimerFormat,
    style: &TextStyle,
    state_overrides: &ResolvedStateOverrides<'_>,
    (default_txt_color, default_btn_color, theme): (
        egui::Color32,
        egui::Color32,
        Option<&coursecraft_course::Theme>,
    ),
    opts: ComposeOpts,
) -> Visual {
    let remaining = opts.timer_remaining_ms.unwrap_or(duration_ms);
    let text = format_timer_text(remaining, format);
    let resolved_style = state_overrides.text_style.unwrap_or(style);
    let style_color = if state_overrides.text_style.is_some() {
        parse_color(&resolved_style.color).unwrap_or(default_txt_color)
    } else {
        state_overrides
            .fill
            .and_then(parse_color)
            .unwrap_or_else(|| parse_color(&resolved_style.color).unwrap_or(default_txt_color))
    };
    let runs = resolve_text_runs_links(
        &text,
        resolved_style,
        &[],
        None,
        style_color,
        default_btn_color,
        theme,
        opts.visited_links,
    );
    Visual::Timer {
        runs,
        align: resolved_style.align,
        valign: resolved_style.valign,
        format,
        authoring: opts.authoring,
    }
}

/// An icon's colours with the current state's fill and outline applied.
fn resolve_icon(kind: &ObjectKind, state_overrides: &ResolvedStateOverrides<'_>) -> Visual {
    let ObjectKind::Icon {
        path,
        even_odd,
        fill,
        outline,
        background,
        ..
    } = kind
    else {
        // Only called for icons; anything else draws nothing.
        return Visual::Icon(ResolvedIcon {
            path: String::new(),
            even_odd: false,
            fill: egui::Color32::TRANSPARENT,
            outline: None,
            background: None,
        });
    };
    Visual::Icon(ResolvedIcon {
        path: path.clone(),
        even_odd: *even_odd,
        fill: state_overrides
            .fill
            .and_then(parse_color)
            .or_else(|| parse_color(fill))
            .unwrap_or(FALLBACK_GREY),
        outline: match state_overrides.outline {
            NullableOverride::Set(o) => resolve_outline(o),
            NullableOverride::Clear => None,
            NullableOverride::Inherit => outline.as_ref().and_then(resolve_outline),
        },
        background: background.as_ref().and_then(|background| {
            let fill = parse_color(&background.fill)?;
            let padding = if background.padding.is_finite() {
                background
                    .padding
                    .clamp(0.0, coursecraft_course::ICON_MAX_PADDING)
            } else {
                coursecraft_course::icon_padding()
            };
            Some(ResolvedIconBackground {
                shape: background.shape,
                fill,
                outline: background.outline.as_ref().and_then(resolve_outline),
                padding,
            })
        }),
    })
}

/// How much bigger or smaller than the default 36 px dot a marker's dot is,
/// limited to `0.5..=8`. Its card text and width follow this factor, so a
/// resized marker keeps its proportions. A default dot gives exactly 1.
#[must_use]
pub(crate) fn marker_dot_scale(dot_px: f32) -> f32 {
    if dot_px.is_finite() {
        (dot_px / coursecraft_course::DEFAULT_MARKER_DOT_SIZE).clamp(0.5, 8.0)
    } else {
        1.0
    }
}

/// The marker card's body text size for a dot scale: 14 px at the default dot.
#[must_use]
pub(crate) fn marker_body_size(dot_scale: f32) -> f32 {
    (14.0 * dot_scale).clamp(1.0, coursecraft_course::MAX_TEXT_SIZE)
}

/// The `hover` and `down` fills a button or shape paints, in one scan of the states.
///
/// A fill counts only from the first state of that name with no `fill_style`.
/// The third value is true when any `down` state sets a `fill_style`. Other
/// object kinds never use them, so they skip the scan.
/// The outline a state shows: its own, none when it clears it, else the object's.
fn resolve_outline_override(
    state: NullableOverride<&coursecraft_course::Outline>,
    base: Option<&coursecraft_course::Outline>,
) -> Option<ResolvedOutline> {
    match state {
        NullableOverride::Set(o) => resolve_outline(o),
        NullableOverride::Clear => None,
        NullableOverride::Inherit => base.and_then(resolve_outline),
    }
}

pub(crate) fn pointer_state_fills(
    object: &Object,
) -> (Option<egui::Color32>, Option<egui::Color32>, bool) {
    if !matches!(
        object.kind,
        ObjectKind::Button { .. } | ObjectKind::Shape { .. }
    ) {
        return (None, None, false);
    }
    let (mut hover, mut down) = (None, None);
    let (mut hover_seen, mut down_seen, mut down_has_fill_style) = (false, false, false);
    for state in &object.states {
        match state.name.as_str() {
            "hover" if !hover_seen && state.fill_style.is_none() => {
                hover_seen = true;
                hover = state.fill.as_ref().and_then(parse_color);
            }
            "down" => {
                if state.fill_style.is_some() {
                    down_has_fill_style = true;
                } else if !down_seen {
                    down_seen = true;
                    down = state.fill.as_ref().and_then(parse_color);
                }
            }
            _ => {}
        }
    }
    (hover, down, down_has_fill_style)
}

/// The state `object` is drawn in: its own, or disabled for a retry button that would be
/// refused now.
fn drawn_state<'a>(player: &'a Player<'_>, object: &'a Object) -> &'a str {
    let state = player
        .object_state(&object.id)
        .unwrap_or(object.start_state());
    if state != "hidden" && player.retry_unavailable(&object.id) {
        "disabled"
    } else {
        state
    }
}

/// A button that is only an outline has a label meant for the slide behind it. When the hover
/// or the pressed state fills the button, the label must read on that.
fn read_on_state_fill(
    style: Option<&mut ResolvedButtonTextStyle>,
    runs: &mut [ResolvedTextRun],
    own_fill: Option<egui::Color32>,
    state_fill: Option<egui::Color32>,
) {
    let outlined = own_fill.is_some_and(|own| own.a() == 0);
    let Some(fill) = state_fill.filter(|fill| outlined && fill.a() >= 128) else {
        return;
    };
    if let Some(style) = style {
        style.color = crate::paint::readable(style.color, fill, 4.5);
    }
    for run in runs {
        run.color = crate::paint::readable(run.color, fill, 4.5);
    }
}

fn compose_object_opts(
    object: &Object,
    current_state: &str,
    theme: Option<&coursecraft_course::Theme>,
    value: Option<&Value>,
    opts: ComposeOpts,
) -> Option<DrawItem> {
    let state_overrides = resolve_state_overrides(object, current_state, opts.pointer);
    let effective_frame = state_overrides.frame.unwrap_or(object.frame);
    let rect = validate_frame(&effective_frame)?;
    let disabled = current_state == "disabled";

    let default_btn_color = theme
        .and_then(|t| parse_color(&t.accent))
        .unwrap_or(DEFAULT_BUTTON_COLOR);
    let default_txt_color = theme
        .and_then(|t| parse_color(&t.text))
        .unwrap_or(DEFAULT_TEXT_COLOR);

    let (hover_fill, down_fill, down_has_fill_style) = pointer_state_fills(object);

    let visual = match &object.kind {
        ObjectKind::Text {
            text,
            style,
            runs,
            paragraphs,
            autofit,
            outline,
            fill,
            ..
        } => {
            let resolved_style = state_overrides.text_style.unwrap_or(style);
            let resolved_runs = resolve_state_text_runs(
                text,
                style,
                runs,
                &state_overrides,
                state_overrides.fill.and_then(parse_color),
                (default_txt_color, default_btn_color, theme),
                opts.visited_links,
            );

            Visual::Text {
                runs: resolved_runs,
                align: resolved_style.align,
                valign: resolved_style.valign,
                paragraphs: state_overrides
                    .paragraphs
                    .map(<[coursecraft_course::Paragraph]>::to_vec)
                    .unwrap_or_else(|| paragraphs.clone()),
                autofit: state_overrides.autofit.unwrap_or(*autofit),
                outline: match state_overrides.outline {
                    NullableOverride::Set(o) => resolve_outline(o),
                    NullableOverride::Clear => None,
                    NullableOverride::Inherit => outline.as_ref().and_then(resolve_outline),
                },
                fill: fill.as_ref().and_then(parse_color),
                wrap: resolved_style.wrap,
                insets: resolved_style.insets,
                direction: resolved_style.direction,
                columns: resolved_style
                    .columns
                    .clamp(1, coursecraft_course::MAX_TEXT_COLUMNS),
                column_gap: resolved_style
                    .column_gap
                    .unwrap_or(coursecraft_course::DEFAULT_COLUMN_GAP),
                scroll: object
                    .scrolls_text()
                    .then(crate::text_scroll::TextScroll::default),
            }
        }
        ObjectKind::Button {
            label,
            fill,
            fill_style,
            style,
            icon,
            outline,
            reflection,
            soft_edge,
            effect_3d,
        } => {
            let state_fill = state_overrides.fill.and_then(parse_color);
            let resolved_label = state_overrides
                .text
                .map(str::to_owned)
                .unwrap_or_else(|| label.clone());
            let resolved_fill =
                state_fill.unwrap_or_else(|| parse_color(fill).unwrap_or(default_btn_color));
            // A button keeps its own label style in every state (M66): a state's
            // `text_style` does not apply, but its `runs` do.
            let effective_style = style.as_ref();
            let text_style =
                effective_style.map(|st| resolve_button_text_style(st, theme, default_txt_color));
            let (resolved_label, mut runs, auto_ink) = resolve_button_label_runs(
                label,
                resolved_label,
                effective_style,
                &state_overrides,
                resolved_fill,
                (default_txt_color, default_btn_color, theme),
                opts.visited_links,
            );
            let mut text_style = text_style;
            let own_fill = fill_style.is_none().then(|| parse_color(fill)).flatten();
            read_on_state_fill(text_style.as_mut(), &mut runs, own_fill, state_fill);
            Visual::Button {
                label: resolved_label,
                runs,
                auto_ink,
                fill: resolved_fill,
                fill_style: match state_overrides.fill_style {
                    NullableOverride::Set(fs) => resolve_fill_style(fs),
                    NullableOverride::Clear => None,
                    NullableOverride::Inherit => fill_style.as_ref().and_then(resolve_fill_style),
                },
                text_style,
                hover_fill,
                down_fill,
                down_has_fill_style,
                disabled,
                outline: resolve_outline_override(state_overrides.outline, outline.as_ref()),
                fx: ObjectFx::new(reflection.as_ref(), *soft_edge, effect_3d.as_ref()),
                // States restyle the label, fill and border only; the icon keeps its colour.
                icon: icon
                    .as_ref()
                    .map(|icon| crate::button_icon::ButtonIconVisual {
                        icon: ResolvedIcon {
                            path: icon.path.clone(),
                            even_odd: icon.even_odd,
                            fill: egui::Color32::TRANSPARENT,
                            outline: None,
                            background: None,
                        },
                        position: icon.position,
                        color: icon.color.as_ref().and_then(parse_color),
                    }),
            }
        }
        ObjectKind::Shape {
            shape,
            fill,
            fill_style,
            outline,
            text,
            adjust,
            reflection,
            soft_edge,
            effect_3d,
        } => {
            let state_fill = state_overrides.fill.and_then(parse_color);
            let resolved_fill =
                state_fill.unwrap_or_else(|| parse_color(fill).unwrap_or(FALLBACK_GREY));
            let text = resolve_shape_text(
                *shape,
                text.as_ref(),
                &state_overrides,
                theme,
                (default_txt_color, default_btn_color),
                opts.visited_links,
            );
            Visual::Shape {
                shape: *shape,
                adjust: adjust.clone(),
                fill: resolved_fill,
                fill_style: match state_overrides.fill_style {
                    NullableOverride::Set(fs) => resolve_fill_style(fs),
                    NullableOverride::Clear => None,
                    NullableOverride::Inherit => fill_style.as_ref().and_then(resolve_fill_style),
                },
                outline: if !shape_allows_text(*shape) {
                    None
                } else {
                    match state_overrides.outline {
                        NullableOverride::Set(o) => resolve_outline(o),
                        NullableOverride::Clear => None,
                        NullableOverride::Inherit => outline.as_ref().and_then(resolve_outline),
                    }
                },
                text,
                hover_fill,
                down_fill,
                down_has_fill_style,
                disabled,
                fx: ObjectFx::new(reflection.as_ref(), *soft_edge, effect_3d.as_ref()),
            }
        }
        ObjectKind::Path { path } => {
            let resolved = resolve_path(
                path,
                &state_overrides,
                default_txt_color,
                default_btn_color,
                theme,
                opts.visited_links,
            )?;
            Visual::Path(resolved)
        }
        ObjectKind::Table {
            columns,
            rows,
            borders,
            header_row,
            plain_header,
            total_row,
            first_column,
            last_column,
            banded_rows,
            banded_columns,
            style,
        } => Visual::Table(resolve_table(
            columns,
            rows,
            borders,
            &TableLook {
                header_row: *header_row,
                plain_header: *plain_header,
                total_row: *total_row,
                first_column: *first_column,
                last_column: *last_column,
                banded_rows: *banded_rows,
                banded_columns: *banded_columns,
                style: style.as_ref(),
            },
            default_btn_color,
            theme,
            opts.visited_links,
        )),
        ObjectKind::Icon { .. } => resolve_icon(&object.kind, &state_overrides),
        ObjectKind::Image {
            src,
            alt,
            crop,
            outline,
            shape,
            adjust,
            reflection,
            soft_edge,
            effect_3d,
            frame,
            ..
        } => Visual::Image {
            effect_3d: resolve_effect_3d(effect_3d.as_ref()),
            frame: frame.as_ref().map(|f| ResolvedFrame {
                kind: f.kind,
                color: f.color.as_ref().and_then(crate::color::parse_color),
                accent: f.accent.as_ref().and_then(crate::color::parse_color),
                thickness: coursecraft_course::clamp_frame_thickness(f.thickness),
                seed: crate::frame_layout::seed_for_id(&object.id),
            }),
            reflection: reflection
                .as_ref()
                .map(coursecraft_course::Reflection::sanitised),
            soft_edge: soft_edge
                .map(coursecraft_course::clamp_soft_edge)
                .filter(|w| *w > 0.0),
            src: state_overrides.src.unwrap_or(src).to_string(),
            adjust: adjust
                .as_ref()
                .and_then(crate::picture_adjust::PixelAdjust::from_model),
            alt: alt.clone(),
            crop: match state_overrides.crop {
                NullableOverride::Set(c) => valid_crop_rect(c),
                NullableOverride::Clear => None,
                NullableOverride::Inherit => crop.as_ref().and_then(valid_crop_rect),
            }
            .or_else(|| object.stretch.then_some(WHOLE_SOURCE)),
            outline: match state_overrides.outline {
                NullableOverride::Set(o) => resolve_outline(o),
                NullableOverride::Clear => None,
                NullableOverride::Inherit => outline.as_ref().and_then(resolve_outline),
            },
            shape: match state_overrides.image_shape {
                NullableOverride::Set(s) => Some(s),
                NullableOverride::Clear => None,
                NullableOverride::Inherit => *shape,
            },
        },
        ObjectKind::Video {
            src,
            poster,
            new_window,
            controls,
            ..
        } => Visual::Video {
            src: state_overrides.src.unwrap_or(src).to_string(),
            poster: poster.clone(),
            playing: false,
            held: false,
            show_placeholder: opts.authoring,
            bar_rtl: false,
            new_window: *new_window,
            controls: *controls,
        },
        ObjectKind::Web { source, .. } => Visual::Web {
            label: source.label(),
        },
        ObjectKind::TextEntry {
            placeholder,
            multiline,
            ..
        } => Visual::TextEntry {
            text: match value {
                Some(Value::Text(text)) => text.clone(),
                _ => String::new(),
            },
            placeholder: placeholder.clone(),
            multiline: *multiline,
        },
        ObjectKind::Slider {
            min,
            max,
            step,
            orientation,
            handle_size,
            ..
        } => Visual::Slider {
            value: match value {
                Some(Value::Number(number)) => *number,
                _ => *min,
            },
            min: *min,
            max: *max,
            step: *step,
            orientation: *orientation,
            handle_size: coursecraft_course::effective_slider_handle_size(*handle_size),
        },
        ObjectKind::Dial {
            min,
            max,
            step,
            start_angle,
            end_angle,
            ..
        } => Visual::Dial {
            value: match value {
                Some(Value::Number(number)) => *number,
                _ => *min,
            },
            min: *min,
            max: *max,
            step: *step,
            start_angle: *start_angle,
            end_angle: *end_angle,
        },
        ObjectKind::Checkbox { label, .. } => Visual::Checkbox {
            checked: matches!(value, Some(Value::Bool(true))),
            label: label.clone(),
        },
        ObjectKind::RadioGroup { options, .. } => Visual::RadioGroup {
            options: options
                .iter()
                .map(|option| {
                    let selected =
                        matches!(value, Some(Value::Text(text)) if *text == option.value);
                    (option.label.clone(), option.value.clone(), selected)
                })
                .collect(),
        },
        ObjectKind::Marker {
            title,
            body,
            runs,
            paragraphs,
            icon,
            color,
            label_width,
            label_side,
        } => {
            let marker_color = color
                .as_ref()
                .and_then(parse_color)
                .or_else(|| theme.and_then(|t| parse_color(&t.accent)))
                .unwrap_or(DEFAULT_BUTTON_COLOR);
            let marker_text = theme
                .map(|t| t.text.clone())
                .unwrap_or_else(|| coursecraft_course::Color("#1F1F1F".to_owned()));
            let dot_scale = marker_dot_scale(rect.width().min(rect.height()));
            let style = TextStyle {
                size: marker_body_size(dot_scale),
                color: marker_text,
                ..TextStyle::default()
            };
            let body_runs = resolve_text_runs_links(
                body,
                &style,
                runs,
                None,
                default_txt_color,
                default_btn_color,
                theme,
                opts.visited_links,
            );
            Visual::Marker {
                title: title.clone(),
                body: body_runs,
                paragraphs: paragraphs.clone(),
                icon: *icon,
                color: marker_color,
                open: opts.marker_open,
                pulse: opts.marker_pulse && !opts.marker_open,
                dot_scale,
                label_width: *label_width,
                label_side: *label_side,
                card_rect: None,
            }
        }
        ObjectKind::ScrollPanel {
            content_height,
            bar,
        } => {
            let content = if content_height.is_finite() {
                content_height.max(0.0)
            } else {
                0.0
            };
            Visual::ScrollPanel {
                content_height: content,
                bar: *bar,
                offset: 0.0,
                authoring: opts.authoring,
                thumb: if opts.authoring {
                    None
                } else {
                    scroll_panel_thumb(rect, content, 0.0, *bar)
                },
            }
        }
        ObjectKind::Timer {
            duration_ms,
            format,
            style,
            ..
        } => resolve_timer_visual(
            *duration_ms,
            *format,
            style,
            &state_overrides,
            (default_txt_color, default_btn_color, theme),
            opts,
        ),
        ObjectKind::ProgressMeter {
            min,
            max,
            style,
            show_value,
            ..
        } => {
            let raw = match value {
                Some(Value::Number(number)) => *number,
                _ => *min,
            };
            let fraction = meter_fraction(raw, *min, *max);
            Visual::ProgressMeter {
                fraction,
                style: *style,
                show_value: *show_value,
                percent: (fraction * 100.0).round().clamp(0.0, 100.0) as u8,
            }
        }
        ObjectKind::Audio { src, .. } => Visual::Audio {
            src: state_overrides.src.unwrap_or(src).to_string(),
        },
        ObjectKind::Lottie {
            src,
            loop_playback,
            autoplay: _,
            speed,
        } => Visual::Lottie {
            src: state_overrides.src.unwrap_or(src).to_string(),
            loop_playback: *loop_playback,
            speed: coursecraft_course::clamp_lottie_speed(*speed),
        },
        // A spotlight's veil follows the player's clock: `spotlight_item`
        // draws it at play time.
        ObjectKind::Spotlight { .. } => return None,
        ObjectKind::Chart {
            chart_kind,
            title,
            categories,
            series,
            legend,
            category_axis_title,
            value_axis_title,
            show_values,
            slice_labels,
            patterns,
            number_format,
            prefix,
            suffix,
            min,
            max,
            font,
            text_size,
            bold,
            italic,
            text_color,
            background,
        } => Visual::Chart(Box::new(resolve_chart(
            *chart_kind,
            title,
            categories,
            series,
            *legend,
            category_axis_title,
            value_axis_title,
            *show_values,
            *slice_labels,
            *patterns,
            *number_format,
            prefix,
            suffix,
            *min,
            *max,
            font,
            *text_size,
            (*bold, *italic),
            text_color,
            background,
            default_txt_color,
            theme,
        ))),
        ObjectKind::Hotspot {
            shape,
            points,
            label,
        } => Visual::Hotspot {
            shape: *shape,
            points: points.clone(),
            label: label.clone(),
            authoring: opts.authoring,
        },
    };

    let visible = !matches!(visual, Visual::Audio { .. });
    let allow_flip = chart_allows_flip(visible, &object.kind);
    Some(DrawItem {
        hit: Hit::Object(object.id.clone()),
        rect,
        visual,
        stretch: object.stretch,
        // A disabled input ignores input and is drawn dimmed everywhere.
        dimmed: disabled && object.kind.input_kind().is_some(),
        opacity: if visible {
            coursecraft_course::clamp_opacity(state_overrides.opacity.unwrap_or(object.opacity))
        } else {
            1.0
        },
        clip: None,
        rotation: if visible {
            coursecraft_course::normalize_rotation(
                state_overrides.rotation.unwrap_or(object.rotation),
            )
        } else {
            0.0
        },
        flip_h: allow_flip && state_overrides.flip_h.unwrap_or(object.flip_h),
        flip_v: allow_flip && state_overrides.flip_v.unwrap_or(object.flip_v),
        shadow: if visible {
            match state_overrides.shadow {
                NullableOverride::Set(s) => resolve_shadow(s),
                NullableOverride::Clear => None,
                NullableOverride::Inherit => object.shadow.as_ref().and_then(resolve_shadow),
            }
        } else {
            None
        },
        backdrop: object.backdrop.filter(|b| visible && !b.is_none()),
        glow: if visible {
            match state_overrides.glow {
                NullableOverride::Set(g) => resolve_glow(g),
                NullableOverride::Clear => None,
                NullableOverride::Inherit => object.glow.as_ref().and_then(resolve_glow),
            }
        } else {
            None
        },
        media_time_ms: None,
        links: Vec::new(),
        show_table_overflow: false,
        clip_rect: None,
        mark: None,
        is_state_extra: false,
        owner: Default::default(),
        anim: AnimLook::IDENTITY,
        group_anim: None,
    })
}

/// Compose an object and any active-state visual extras in draw order
/// (parent first, then state extras).
///
/// Returns an empty `Vec` if the object frame is invalid.
#[must_use]
pub fn compose_object_items(
    object: &Object,
    current_state: &str,
    theme: Option<&coursecraft_course::Theme>,
    value: Option<&Value>,
) -> Vec<DrawItem> {
    compose_object_items_opts(
        object,
        current_state,
        theme,
        value,
        ComposeOpts {
            authoring: true,
            ..ComposeOpts::default()
        },
    )
}

fn compose_object_items_opts(
    object: &Object,
    current_state: &str,
    theme: Option<&coursecraft_course::Theme>,
    value: Option<&Value>,
    opts: ComposeOpts,
) -> Vec<DrawItem> {
    let Some(mut parent) = compose_object_opts(object, current_state, theme, value, opts) else {
        return Vec::new();
    };
    if matches!(parent.visual, Visual::Audio { .. }) {
        return vec![parent];
    }
    let mut state_scale = resolve_state_overrides(object, current_state, opts.pointer)
        .scale
        .map(coursecraft_course::clamp_state_scale);
    if let Some(ctx) = opts.tween
        && object.state_transition_ms > 0
        && !opts.authoring
    {
        // Ease from the look being drawn to the look this state resolves to (M87 S3). The
        // animation sample comes later and is not part of the look, so an entrance does not
        // restart the blend every frame.
        let target = coursecraft_logic::state_tween::StateLook {
            frame: coursecraft_course::Rect {
                x: parent.rect.min.x,
                y: parent.rect.min.y,
                w: parent.rect.width(),
                h: parent.rect.height(),
            },
            scale: state_scale.unwrap_or(1.0),
            rotation: parent.rotation,
            opacity: parent.opacity,
            fill: solid_fill_rgba(&parent.visual),
        };
        let look = ctx.tweens.borrow_mut().blend(
            &object.id,
            target,
            coursecraft_course::clamp_state_transition_ms(object.state_transition_ms),
            ctx.now_ms,
        );
        if let Some(rect) = validate_frame(&look.frame) {
            parent.rect = rect;
        }
        parent.rotation = look.rotation;
        parent.opacity = look.opacity;
        if let Some(fill) = look.fill {
            set_solid_fill_rgba(&mut parent.visual, fill);
        }
        state_scale = Some(look.scale);
    }
    let parent_rect = parent.rect;
    let parent_rot = parent.rotation;
    let parent_flip_h = parent.flip_h;
    let parent_flip_v = parent.flip_v;
    let parent_opacity = parent.opacity;
    let parent_dimmed = parent.dimmed;
    let disabled = current_state == "disabled";

    let mut items = vec![parent];
    if current_state == "hidden" {
        return items;
    }

    let mut push_extras = |extras: &[coursecraft_course::StateExtra]| {
        for extra in extras {
            if let Some(item) = compose_state_extra(
                object,
                extra,
                parent_rect,
                (parent_rot, parent_flip_h, parent_flip_v),
                parent_opacity,
                parent_dimmed,
                disabled,
                theme,
                opts.visited_links,
            ) {
                items.push(item);
            }
        }
    };

    if current_state != "normal"
        && let Some(state) = object.states.iter().find(|s| s.name == current_state)
    {
        push_extras(&state.extras);
    }

    if !disabled {
        let pointer_name = match opts.pointer {
            PointerState::Pressed => Some("down"),
            PointerState::Hovered => Some("hover"),
            PointerState::None => None,
        };
        if let Some(name) = pointer_name
            && name != current_state
            && let Some(state) = object.states.iter().find(|s| s.name == name)
        {
            push_extras(&state.extras);
        }
    }

    if let Some(scale) = state_scale {
        apply_state_scale(&mut items, scale);
    }
    items
}

/// The flat colour an object paints as its fill, if it has one a state change can blend: a
/// shape or button with no gradient, picture or pattern fill.
fn solid_fill_rgba(visual: &Visual) -> Option<[u8; 4]> {
    match visual {
        Visual::Shape {
            fill,
            fill_style: None,
            ..
        }
        | Visual::Button {
            fill,
            fill_style: None,
            ..
        } => Some(fill.to_array()),
        _ => None,
    }
}

fn set_solid_fill_rgba(visual: &mut Visual, rgba: [u8; 4]) {
    if let Visual::Shape {
        fill,
        fill_style: None,
        ..
    }
    | Visual::Button {
        fill,
        fill_style: None,
        ..
    } = visual
    {
        *fill = egui::Color32::from_rgba_premultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
    }
}

/// Grow or shrink an object's items (the object and its state extras) about the object's
/// centre by a state's scale factor. Text, outline and shadow scale with the frame, as an
/// animation's scale does, and the frame is the box that takes pointer hits. Call this before an
/// animation sample is applied: the two compose.
pub fn apply_state_scale(items: &mut [DrawItem], scale: f32) {
    let scale = coursecraft_course::clamp_state_scale(scale);
    if (scale - 1.0).abs() <= f32::EPSILON || items.is_empty() {
        return;
    }
    apply_sample_to_items(
        items,
        &coursecraft_logic::ObjectSample {
            scale: coursecraft_logic::ObjectSample::uniform(scale),
            ..coursecraft_logic::ObjectSample::IDENTITY
        },
    );
    for item in items {
        item.anim.state_scale *= scale;
    }
}

#[allow(clippy::too_many_arguments)]
fn compose_state_extra(
    object: &Object,
    extra: &coursecraft_course::StateExtra,
    parent_rect: egui::Rect,
    (parent_rot, parent_flip_h, parent_flip_v): (f32, bool, bool),
    parent_opacity: f32,
    parent_dimmed: bool,
    disabled: bool,
    theme: Option<&coursecraft_course::Theme>,
    visited_links: Option<&std::collections::HashSet<coursecraft_course::Link>>,
) -> Option<DrawItem> {
    let rel_rect = validate_frame(&extra.frame)?;
    let unrotated =
        egui::Rect::from_min_size(parent_rect.min + rel_rect.min.to_vec2(), rel_rect.size());
    let parent_center = parent_rect.center();
    let extra_center = flip_point(
        rotate_point(unrotated.center(), parent_center, parent_rot),
        parent_center,
        parent_flip_h,
        parent_flip_v,
    );
    let rect = egui::Rect::from_center_size(extra_center, unrotated.size());

    let flip_sign = if parent_flip_h ^ parent_flip_v {
        -1.0
    } else {
        1.0
    };
    let extra_rot = coursecraft_course::normalize_rotation(extra.rotation);
    let rotation = coursecraft_course::normalize_rotation(parent_rot + flip_sign * extra_rot);
    let flip_h = parent_flip_h ^ extra.flip_h;
    let flip_v = parent_flip_v ^ extra.flip_v;
    let opacity =
        (parent_opacity * coursecraft_course::clamp_opacity(extra.opacity)).clamp(0.0, 1.0);

    let default_btn_color = theme
        .and_then(|t| parse_color(&t.accent))
        .unwrap_or(DEFAULT_BUTTON_COLOR);
    let default_txt_color = theme
        .and_then(|t| parse_color(&t.text))
        .unwrap_or(DEFAULT_TEXT_COLOR);
    let no_overrides = ResolvedStateOverrides::default();

    let visual = match &extra.kind {
        coursecraft_course::StateExtraKind::Shape {
            shape,
            fill,
            fill_style,
            outline,
            text,
            adjust,
        } => {
            let resolved_fill = parse_color(fill).unwrap_or(FALLBACK_GREY);
            let resolved_text = resolve_shape_text(
                *shape,
                text.as_ref(),
                &no_overrides,
                theme,
                (default_txt_color, default_btn_color),
                visited_links,
            );
            Visual::Shape {
                fx: Default::default(),
                shape: *shape,
                adjust: adjust.clone(),
                fill: resolved_fill,
                fill_style: fill_style.as_ref().and_then(resolve_fill_style),
                outline: if !shape_allows_text(*shape) {
                    None
                } else {
                    outline.as_ref().and_then(resolve_outline)
                },
                text: resolved_text,
                hover_fill: None,
                down_fill: None,
                down_has_fill_style: false,
                disabled,
            }
        }
        coursecraft_course::StateExtraKind::Image {
            src,
            alt,
            crop,
            outline,
            shape,
        } => Visual::Image {
            src: src.clone(),
            alt: alt.clone(),
            crop: crop.as_ref().and_then(valid_crop_rect),
            outline: outline.as_ref().and_then(resolve_outline),
            shape: *shape,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
        },
        coursecraft_course::StateExtraKind::Text {
            text,
            style,
            runs,
            paragraphs,
            autofit,
            outline,
            point_text: _,
        } => {
            let resolved_runs = resolve_state_text_runs(
                text,
                style,
                runs,
                &no_overrides,
                None,
                (default_txt_color, default_btn_color, theme),
                visited_links,
            );
            Visual::Text {
                runs: resolved_runs,
                align: style.align,
                valign: style.valign,
                paragraphs: paragraphs.clone(),
                autofit: *autofit,
                outline: outline.as_ref().and_then(resolve_outline),
                fill: None,
                wrap: style.wrap,
                insets: style.insets,
                direction: style.direction,
                columns: style.columns.clamp(1, coursecraft_course::MAX_TEXT_COLUMNS),
                column_gap: style
                    .column_gap
                    .unwrap_or(coursecraft_course::DEFAULT_COLUMN_GAP),
                scroll: None,
            }
        }
        coursecraft_course::StateExtraKind::Path { path } => {
            let resolved = resolve_path(
                path,
                &no_overrides,
                default_txt_color,
                default_btn_color,
                theme,
                visited_links,
            )?;
            Visual::Path(resolved)
        }
    };

    Some(DrawItem {
        hit: Hit::Object(object.id.clone()),
        rect,
        visual,
        dimmed: parent_dimmed,
        opacity,
        clip: None,
        rotation,
        flip_h,
        flip_v,
        shadow: extra.shadow.as_ref().and_then(resolve_shadow),
        backdrop: None,
        glow: extra.glow.as_ref().and_then(resolve_glow),
        media_time_ms: None,
        links: Vec::new(),
        show_table_overflow: false,
        clip_rect: None,
        mark: None,
        is_state_extra: true,
        owner: Default::default(),
        anim: AnimLook::IDENTITY,
        group_anim: None,
        stretch: false,
    })
}

use coursecraft_course::question_layout::{
    QuestionGrid, finite_slide, question_layout, row_metrics,
};

fn to_egui_rect(r: coursecraft_course::Rect) -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(r.x, r.y), egui::vec2(r.w, r.h))
}

fn row_rect(grid: &QuestionGrid, index: usize, row_h: f32, stride: f32) -> egui::Rect {
    to_egui_rect(coursecraft_course::question_layout::row_rect(
        grid, index, row_h, stride,
    ))
}

/// The field of a single-line typed answer on `slide`, where [`compose`] puts it.
pub(crate) fn typed_field_rect(player: &Player<'_>, slide: &Slide) -> Option<egui::Rect> {
    let size = player.course().slide_size;
    let (slide_w, slide_h) = finite_slide(size.w as f32, size.h as f32);
    let grid = question_layout(slide, slide_w, slide_h, &[])?.grid;
    let (row_h, stride) = row_metrics(&grid, 1);
    Some(row_rect(&grid, 0, row_h, stride))
}

/// The rect the question prompt occupies, honouring the question's own frame.
///
/// Like [`question_prompt_rect`], this is the one layout function for the prompt. A question
/// without a frame gives the same rect as [`question_prompt_rect`].
#[must_use]
pub fn question_prompt_rect_in(
    slide_w: f32,
    slide_h: f32,
    frame: Option<&coursecraft_course::Rect>,
) -> egui::Rect {
    to_egui_rect(
        coursecraft_course::question_layout::question_grid(slide_w, slide_h, frame, false).prompt,
    )
}

pub(crate) fn sequence_button_rects(row: egui::Rect) -> (egui::Rect, egui::Rect) {
    let side = row.height().clamp(0.0, 28.0);
    let y = row.min.y + (row.height() - side) * 0.5;
    let down_x = (row.max.x - 8.0 - side).max(row.min.x);
    let up_x = (down_x - 4.0 - side).max(row.min.x);
    let up = egui::Rect::from_min_size(egui::pos2(up_x, y), egui::vec2(side, side));
    let down = egui::Rect::from_min_size(egui::pos2(down_x, y), egui::vec2(side, side));
    (up, down)
}

fn is_permutation(order: &[String], authored: &[String]) -> bool {
    order.len() == authored.len()
        && authored.iter().all(|id| order.contains(id))
        && order.iter().all(|id| authored.contains(id))
}

struct QuestionCompose<'a> {
    slide: &'a Slide,
    slide_w: f32,
    slide_h: f32,
    question: &'a Question,
    /// Word bank: the sentence's colour when the answer style's cannot be read.
    sentence_ink: Option<coursecraft_course::Rgba>,
    selected: &'a BTreeSet<String>,
    /// Objects of answers that need no ring while picked: they show their `selected` state,
    /// or are hidden.
    no_ring: &'a BTreeSet<String>,
    /// Display order of the choice rows (see `Player::choice_order`).
    choice_order: &'a [String],
    sequence: &'a [String],
    text_entry: &'a str,
    matches: &'a BTreeMap<String, String>,
    /// Word bank: the bank index in each blank (`None` = empty).
    word_bank_fills: &'a [Option<usize>],
    /// Word bank: the bank indices in display order.
    word_bank_order: &'a [usize],
    fill_placeholder: &'a str,
    /// The shown language writes numbers with a decimal comma.
    decimal_comma: bool,
    match_placeholder: &'a str,
    /// Whether the answer review marks apply to this question.
    reviewing: bool,
    locked: bool,
    /// Whether the graded answer was correct, while reviewing.
    answer_correct: Option<bool>,
    /// Drag item → dropped target, while reviewing.
    drops: Option<&'a BTreeMap<String, String>>,
    /// `correctAnswer` chrome string, filled per row.
    correct_answer: &'a str,
    /// Whether review names the right answers. Off, no room is kept for them.
    names_right: bool,
    dimmed: bool,
}

fn push_item(items: &mut Vec<DrawItem>, hit: Hit, rect: egui::Rect, visual: Visual, dimmed: bool) {
    items.push(DrawItem {
        hit,
        rect,
        visual,
        dimmed,
        opacity: 1.0,
        clip: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        shadow: None,
        backdrop: None,
        glow: None,
        media_time_ms: None,
        links: Vec::new(),
        show_table_overflow: false,
        clip_rect: None,
        mark: None,
        is_state_extra: false,
        owner: Default::default(),
        anim: AnimLook::IDENTITY,
        group_anim: None,
        stretch: false,
    });
}

/// The rect the question prompt occupies in slide coordinates.
///
/// This is the one layout function for the prompt: the renderer and the editor's
/// overlap warning both use it, so they can never disagree.
#[must_use]
pub fn question_prompt_rect(slide_w: f32, slide_h: f32) -> egui::Rect {
    to_egui_rect(coursecraft_course::question_layout::default_prompt_rect(
        slide_w, slide_h,
    ))
}

/// Where an answer's picture goes inside its row, in slide pixels: a square at the
/// right end beside the text (clear of `reserve_right`, where a review mark sits), or
/// right after the radio or check mark for a picture-only answer. `None` when the row is too small to hold it.
fn choice_picture_rect(
    row: egui::Rect,
    beside_text: bool,
    reserve_right: f32,
) -> Option<egui::Rect> {
    const PAD: f32 = 4.0;
    const MARK_WIDTH: f32 = 44.0;
    let left_limit = row.min.x + MARK_WIDTH;
    let right_limit = row.max.x - reserve_right - PAD;
    let avail_w = right_limit - left_limit;
    let side = (row.height() - 2.0 * PAD)
        .min(row.width() * 0.4)
        .min(avail_w);
    if !side.is_finite() || side < 8.0 {
        return None;
    }
    let x = if beside_text {
        right_limit - side
    } else {
        left_limit
    };
    if x < left_limit || x + side > right_limit + 0.01 {
        return None;
    }
    Some(egui::Rect::from_min_size(
        egui::pos2(x, row.min.y + (row.height() - side) * 0.5),
        egui::vec2(side, side),
    ))
}

fn compose_question(view: &QuestionCompose<'_>, items: &mut Vec<DrawItem>) {
    let (slide_w, slide_h) = finite_slide(view.slide_w, view.slide_h);
    let question = view.question;
    // A prompt shown by its own object, or a blank one (the slide's own text asks
    // the question), takes no room: the rows start at the top of the frame.
    let own_prompt = coursecraft_course::question_layout::has_own_prompt(question);
    let Some(layout) = question_layout(view.slide, slide_w, slide_h, view.choice_order) else {
        return;
    };
    let grid = layout.grid;
    let prompt_rect = to_egui_rect(layout.prompt);
    if !own_prompt && (question.kind != QuestionKind::Freeform || !question.prompt.is_empty()) {
        push_item(
            items,
            Hit::None,
            prompt_rect,
            Visual::Prompt {
                style: question.prompt_style.clone(),
                text: question.prompt.clone(),
            },
            view.dimmed,
        );
    }

    match question.kind {
        QuestionKind::MultipleChoice
        | QuestionKind::MultipleResponse
        | QuestionKind::TrueFalse
        | QuestionKind::Likert => {
            let multiple = question.kind == QuestionKind::MultipleResponse;
            let likert = question.kind == QuestionKind::Likert;
            for slot in choice_slots(view, &layout) {
                let Some(choice) = question.choices.iter().find(|c| c.id == slot.id) else {
                    continue;
                };
                let ring = pick_ring(view, slot);
                let selected = view.selected.contains(&choice.id);
                let (row_rect, rotation) = ring
                    .and(slot.object.as_deref())
                    .and_then(|id| drawn_place(items, id))
                    .unwrap_or((to_egui_rect(slot.rect), 0.0));
                let picture = choice
                    .picture
                    .as_ref()
                    .filter(|_| slot.object.is_none())
                    .and_then(|picture| {
                        // While reviewing, the tick or cross sits at the row's right end.
                        let reserve = if view.reviewing && !likert {
                            8.0 + 0.6 * row_rect.height() + 4.0
                        } else {
                            0.0
                        };
                        choice_picture_rect(row_rect, !choice.text.trim().is_empty(), reserve)
                            .map(|r| (picture, r))
                    });
                let picture_inset = match &picture {
                    Some((_, rect)) if !choice.text.trim().is_empty() => {
                        (row_rect.max.x - rect.min.x).max(0.0)
                    }
                    _ => 0.0,
                };
                let mark = (view.reviewing && !likert)
                    .then_some(if selected {
                        if choice.correct {
                            ReviewMark::Correct
                        } else {
                            ReviewMark::Incorrect
                        }
                    } else {
                        ReviewMark::MissedCorrect
                    })
                    .filter(|_| selected || choice.correct);
                push_item(
                    items,
                    if view.reviewing {
                        Hit::QuestionChrome(choice.id.clone())
                    } else {
                        Hit::Choice(choice.id.clone())
                    },
                    row_rect,
                    Visual::ChoiceRow {
                        state: RowState {
                            locked: view.locked,
                            selected,
                            ..RowState::default()
                        },
                        object_backed: slot.object.is_some(),
                        answer_style: question.answer_style.clone(),
                        // A row backed by an object leaves the text to that object.
                        text: if slot.object.is_some() {
                            String::new()
                        } else {
                            choice.text.clone()
                        },
                        multiple,
                        selected,
                        picture_inset,
                        mark,
                        ring,
                    },
                    view.dimmed,
                );
                if let Some(item) = items.last_mut() {
                    item.rotation = rotation;
                }
                if let Some((picture, rect)) = picture {
                    // `Hit::None`: a click on the picture falls through to the row.
                    push_item(
                        items,
                        Hit::None,
                        rect,
                        Visual::Image {
                            src: picture.src.clone(),
                            alt: picture.alt.clone(),
                            crop: None,
                            outline: None,
                            shape: None,
                            adjust: None,
                            reflection: None,
                            soft_edge: None,
                            effect_3d: None,
                            frame: None,
                        },
                        view.dimmed,
                    );
                }
            }
        }
        QuestionKind::FillIn
        | QuestionKind::Numeric
        | QuestionKind::ShortAnswer
        | QuestionKind::Essay => {
            push_typed_answer(view, items, &grid);
        }
        QuestionKind::Sequence if !question.drop_downs => {
            let authored: Vec<String> = question.choices.iter().map(|c| c.id.clone()).collect();
            let order: Vec<String> = if is_permutation(view.sequence, &authored) {
                view.sequence.to_vec()
            } else {
                authored
            };
            let right_order = right_order(view, &order);
            let grid = room_for_line(&grid, right_order.as_deref(), view.slide_h);
            let (row_h, stride) = row_metrics(&grid, order.len());
            let last = order.len().saturating_sub(1);
            for (i, id) in order.iter().enumerate() {
                let text = question
                    .choices
                    .iter()
                    .find(|c| c.id == *id)
                    .map(|c| c.text.clone())
                    .unwrap_or_default();
                let rect = row_rect(&grid, i, row_h, stride);
                let mark = view.reviewing.then(|| {
                    if view
                        .sequence
                        .get(i)
                        .zip(question.choices.get(i))
                        .is_some_and(|(chosen, choice)| *chosen == choice.id)
                    {
                        ReviewMark::Correct
                    } else {
                        ReviewMark::Incorrect
                    }
                });
                push_item(
                    items,
                    Hit::QuestionChrome(format!("seq-row-{id}")),
                    rect,
                    Visual::SequenceRow {
                        id: id.clone(),
                        state: RowState {
                            locked: view.locked,
                            ..RowState::default()
                        },
                        answer_style: question.answer_style.clone(),
                        text,
                        mark,
                    },
                    view.dimmed,
                );
                if view.reviewing {
                    continue;
                }
                let (up, down) = sequence_button_rects(rect);
                let can_up = i > 0;
                let can_down = i < last;
                push_item(
                    items,
                    if can_up {
                        Hit::SequenceMove {
                            choice: id.clone(),
                            to: i - 1,
                        }
                    } else {
                        Hit::QuestionChrome(format!("seq-up-{id}"))
                    },
                    up,
                    Visual::SequenceButton {
                        state: RowState {
                            locked: view.locked,
                            ..RowState::default()
                        },
                        up: true,
                        enabled: can_up,
                    },
                    view.dimmed,
                );
                push_item(
                    items,
                    if can_down {
                        Hit::SequenceMove {
                            choice: id.clone(),
                            to: i + 1,
                        }
                    } else {
                        Hit::QuestionChrome(format!("seq-down-{id}"))
                    },
                    down,
                    Visual::SequenceButton {
                        state: RowState {
                            locked: view.locked,
                            ..RowState::default()
                        },
                        up: false,
                        enabled: can_down,
                    },
                    view.dimmed,
                );
            }
            if let Some(text) = right_order {
                push_right_line(view, items, &grid, text);
            }
        }
        QuestionKind::Matching | QuestionKind::Sequence => push_list_rows(view, items, &grid),
        QuestionKind::WordBank => {
            push_word_bank(view, items, &grid);
            push_right_words(view, items, &grid);
        }
        QuestionKind::Hotspot => push_hotspot_outlines(view, items),
        QuestionKind::DragDrop => {
            mark_drag_items(view, items);
            push_correct_targets(view, items);
        }
        QuestionKind::Freeform => {}
    }
}

/// The rows answered from a list: the pairs of a matching question, or the items of a
/// sequence with drop-downs.
fn push_list_rows(
    view: &QuestionCompose<'_>,
    items: &mut Vec<DrawItem>,
    grid: &coursecraft_course::question_layout::QuestionGrid,
) {
    let question = view.question;
    let rows = question.list_rows();
    let mut shown: Vec<&coursecraft_course::MatchPair> = rows.iter().collect();
    if question.drop_downs && view.sequence.len() == shown.len() {
        // The items stand in the player's order, never the right one.
        shown.sort_by_key(|row| view.sequence.iter().position(|id| *id == row.id));
    }
    let (row_h, stride) = row_metrics(grid, shown.len());
    for (i, pair) in shown.into_iter().enumerate() {
        let value = view
            .matches
            .get(&pair.id)
            .and_then(|right| rows.iter().find(|p| p.id == *right))
            .map(|p| p.right.clone())
            .unwrap_or_else(|| view.match_placeholder.to_owned());
        let mark = view.reviewing.then(|| {
            if view.matches.get(&pair.id) == Some(&pair.id) {
                ReviewMark::Correct
            } else {
                ReviewMark::Incorrect
            }
        });
        let mut rect = row_rect(grid, i, row_h, stride);
        let mut line = rect;
        if view.reviewing && view.names_right {
            (rect, line) = reviewed_match_rects(rect, stride, view.slide_h);
        }
        push_item(
            items,
            Hit::QuestionChrome(pair.id.clone()),
            rect,
            Visual::MatchRow {
                state: RowState {
                    locked: view.locked,
                    selected: view.matches.contains_key(&pair.id) && !value.is_empty(),
                    ..RowState::default()
                },
                answer_style: question.answer_style.clone(),
                id: pair.id.clone(),
                left: pair.left.clone(),
                value,
                mark,
            },
            view.dimmed,
        );
        if mark == Some(ReviewMark::Incorrect) {
            let text =
                coursecraft_course::fill(view.correct_answer, &[("answer", pair.right.as_str())]);
            push_item(
                items,
                Hit::None,
                line,
                Visual::CorrectAnswer { text },
                view.dimmed,
            );
        }
    }
}

/// The answers in the order they are drawn: the display order, except that objects picked
/// on the slide keep their own, so where two overlap a click picks the one on top.
fn choice_slots<'a>(
    view: &QuestionCompose<'_>,
    layout: &'a coursecraft_course::question_layout::QuestionLayout,
) -> Vec<&'a coursecraft_course::question_layout::ChoiceSlot> {
    let mut slots: Vec<_> = layout.choices.iter().collect();
    if view.question.pick_on_slide {
        slots.sort_by_key(|slot| {
            let object = slot.object.as_deref()?;
            view.slide.objects.iter().position(|o| o.id == object)
        });
    }
    slots
}

/// [`Visual::ChoiceRow::ring`] of one answer.
fn pick_ring(
    view: &QuestionCompose<'_>,
    slot: &coursecraft_course::question_layout::ChoiceSlot,
) -> Option<bool> {
    let id = slot.object.as_deref()?;
    view.question
        .pick_on_slide
        .then(|| !view.no_ring.contains(id))
}

/// Where the object `id` is drawn, with its rotation: a motion path or a drag may have moved
/// it away from its frame. `None` when it is not among `items`.
fn drawn_place(items: &[DrawItem], id: &str) -> Option<(egui::Rect, f32)> {
    items
        .iter()
        .find(|item| !item.is_state_extra && matches!(&item.hit, Hit::Object(hit) if hit == id))
        .map(|item| (item.rect, item.rotation))
}

/// One flow token of a word bank sentence: a word of plain text, a break, or
/// a blank by its index.
#[derive(Debug, Clone, PartialEq)]
enum WordBankToken {
    Word(String),
    Space,
    Newline,
    Blank(usize),
}

/// The sentence of a word bank question as flow tokens.
fn word_bank_tokens(question: &Question) -> Vec<WordBankToken> {
    let mut tokens: Vec<WordBankToken> = Vec::new();
    let mut blank_index = 0usize;
    let segments =
        coursecraft_course::word_bank_segments(&question.word_bank_text).unwrap_or_else(|_| {
            vec![coursecraft_course::WordBankSegment::Text(
                question.word_bank_text.clone(),
            )]
        });
    for segment in segments {
        match segment {
            coursecraft_course::WordBankSegment::Blank(_) => {
                tokens.push(WordBankToken::Blank(blank_index));
                blank_index += 1;
            }
            coursecraft_course::WordBankSegment::Text(text) => {
                let mut word = String::new();
                for ch in text.chars() {
                    if ch == '\n' {
                        if !word.is_empty() {
                            tokens.push(WordBankToken::Word(std::mem::take(&mut word)));
                        }
                        tokens.push(WordBankToken::Newline);
                    } else if ch.is_whitespace() {
                        if !word.is_empty() {
                            tokens.push(WordBankToken::Word(std::mem::take(&mut word)));
                        }
                        tokens.push(WordBankToken::Space);
                    } else {
                        word.push(ch);
                    }
                }
                if !word.is_empty() {
                    tokens.push(WordBankToken::Word(word));
                }
            }
        }
    }
    tokens
}

/// Lay out a word bank question: the sentence with its blanks inline, then
/// the bank words in their shuffled order. Widths are estimates here, where no
/// font is at hand; [`flow_word_bank`] lays the tokens out by their real widths
/// before anything is drawn or hit.
fn push_word_bank(
    view: &QuestionCompose<'_>,
    items: &mut Vec<DrawItem>,
    grid: &coursecraft_course::question_layout::QuestionGrid,
) {
    let question = view.question;
    let bank_words = question.word_bank_words();
    let blanks = question.word_bank_blanks();
    if blanks.is_empty() {
        // An invalid sentence (validation refuses it): draw the text plainly.
        return;
    }
    const CHAR_W: f32 = 12.5;
    const SPACE_W: f32 = 8.0;
    const LINE_H: f32 = 48.0;
    let est = |text: &str| (text.chars().count() as f32 * CHAR_W).max(1.0);

    let tokens = word_bank_tokens(question);

    let filled_word = |blank: usize| -> Option<String> {
        view.word_bank_fills
            .get(blank)
            .copied()
            .flatten()
            .and_then(|idx| bank_words.get(idx))
            .cloned()
    };
    let filled_bank =
        |blank: usize| -> Option<usize> { view.word_bank_fills.get(blank).copied().flatten() };

    let x0 = grid.row_x;
    let right = x0 + grid.row_w.max(0.0);
    let mut x = x0;
    let mut y = grid.row_top;
    let mut line_has_content = false;
    for token in tokens {
        match &token {
            WordBankToken::Newline => {
                x = x0;
                y += LINE_H;
                line_has_content = false;
            }
            WordBankToken::Space => {
                if line_has_content {
                    x += SPACE_W;
                }
            }
            WordBankToken::Word(word) => {
                let w = est(word);
                if line_has_content && x + w > right {
                    x = x0;
                    y += LINE_H;
                }
                let rect = egui::Rect::from_min_size(
                    egui::pos2(x, y),
                    egui::vec2(w.min((right - x).max(0.0)), 40.0),
                );
                push_item(
                    items,
                    Hit::None,
                    rect,
                    Visual::WordBankText {
                        answer_style: question.answer_style.clone(),
                        text: word.clone(),
                        ink: view.sentence_ink,
                    },
                    view.dimmed,
                );
                x += w;
                line_has_content = true;
            }
            WordBankToken::Blank(blank) => {
                let word = filled_word(*blank);
                let bank_word = filled_bank(*blank);
                let w = word
                    .as_ref()
                    .map_or(110.0, |text| (est(text) + 24.0).max(90.0));
                if line_has_content && x + w > right {
                    x = x0;
                    y += LINE_H;
                }
                let rect = egui::Rect::from_min_size(
                    egui::pos2(x, y),
                    egui::vec2(w.min((right - x).max(0.0)), 40.0),
                );
                let mark = view.reviewing.then(|| {
                    if word.as_deref() == blanks.get(*blank).map(String::as_str) {
                        ReviewMark::Correct
                    } else {
                        ReviewMark::Incorrect
                    }
                });
                push_item(
                    items,
                    Hit::WordBankBlank(*blank),
                    rect,
                    Visual::WordBankBlank {
                        state: RowState {
                            locked: view.locked,
                            selected: word.is_some(),
                            ..RowState::default()
                        },
                        answer_style: question.answer_style.clone(),
                        blank: *blank,
                        word,
                        bank_word,
                        mark,
                    },
                    view.dimmed,
                );
                x += w;
                line_has_content = true;
            }
        }
    }

    // The bank, in display order (the authored order when the state order is
    // not a permutation of the bank).
    let authored: Vec<usize> = (0..bank_words.len()).collect();
    let is_permutation = view.word_bank_order.len() == authored.len()
        && authored
            .iter()
            .all(|idx| view.word_bank_order.contains(idx));
    let order: &[usize] = if is_permutation {
        view.word_bank_order
    } else {
        &authored
    };
    let used: std::collections::BTreeSet<usize> =
        view.word_bank_fills.iter().copied().flatten().collect();
    let mut bx = x0;
    let mut by = y + LINE_H + 16.0;
    for &bank_idx in order {
        let Some(word) = bank_words.get(bank_idx) else {
            continue;
        };
        let is_used = used.contains(&bank_idx);
        if is_used && !question.word_bank_reuse {
            continue;
        }
        let w = est(word) + 28.0;
        if bx > x0 && bx + w > right {
            bx = x0;
            by += 56.0;
        }
        let rect = egui::Rect::from_min_size(egui::pos2(bx, by), egui::vec2(w, 44.0));
        push_item(
            items,
            Hit::WordBankWord(bank_idx),
            rect,
            Visual::WordBankWord {
                state: RowState {
                    locked: view.locked,
                    ..RowState::default()
                },
                answer_style: question.answer_style.clone(),
                word: word.clone(),
                bank: bank_idx,
                used: is_used,
                picked: false,
            },
            view.dimmed,
        );
        bx += w + 12.0;
    }
}

/// Outline every correct hotspot region while reviewing.
fn push_hotspot_outlines(view: &QuestionCompose<'_>, items: &mut Vec<DrawItem>) {
    if !view.reviewing {
        return;
    }
    for region in &view.question.regions {
        if !region.correct
            || !region.x.is_finite()
            || !region.y.is_finite()
            || !region.w.is_finite()
            || !region.h.is_finite()
            || region.w <= 0.0
            || region.h <= 0.0
        {
            continue;
        }
        push_item(
            items,
            Hit::None,
            egui::Rect::from_min_size(
                egui::pos2(region.x, region.y),
                egui::vec2(region.w, region.h),
            ),
            Visual::RegionOutline {
                ellipse: matches!(region.shape, coursecraft_course::HotspotShape::Ellipse),
            },
            view.dimmed,
        );
    }
}

/// Put a bound fill-in's review mark on its text entry object, with the
/// accepted answer under it when wrong.
fn mark_bound_input(
    view: &QuestionCompose<'_>,
    question: &Question,
    items: &mut Vec<DrawItem>,
    input_id: &str,
    mark: ReviewMark,
) {
    let mut object_rect = None;
    for item in items.iter_mut() {
        if !item.is_state_extra && matches!(&item.hit, Hit::Object(id) if id == input_id) {
            item.mark = Some(mark);
            object_rect = Some(item.rect);
        }
    }
    if mark == ReviewMark::Incorrect
        && let (Some(object_rect), Some(accepted)) = (object_rect, question.accepted.first())
    {
        let text = coursecraft_course::fill(view.correct_answer, &[("answer", accepted)]);
        push_item(
            items,
            Hit::None,
            correct_answer_rect(object_rect, view.slide_h),
            Visual::CorrectAnswer { text },
            view.dimmed,
        );
    }
}

/// Mark each drag item against its correct target while reviewing.
fn mark_drag_items(view: &QuestionCompose<'_>, items: &mut [DrawItem]) {
    let Some(drops) = view.drops else {
        return;
    };
    for drag in &view.question.drag_items {
        let mark = if drag.is_right_on(drops.get(&drag.item).map(String::as_str)) {
            ReviewMark::Correct
        } else {
            ReviewMark::Incorrect
        };
        for item in items.iter_mut() {
            if !item.is_state_extra && matches!(&item.hit, Hit::Object(id) if id == &drag.item) {
                item.mark = Some(mark);
            }
        }
    }
}

/// Under a word bank with a wrong blank in review: the right words.
fn push_right_words(view: &QuestionCompose<'_>, items: &mut Vec<DrawItem>, grid: &QuestionGrid) {
    let question = view.question;
    let wrong = view.reviewing
        && question
            .word_bank_blanks()
            .iter()
            .enumerate()
            .any(|(i, right)| {
                let filled = view.word_bank_fills.get(i).copied().flatten();
                filled
                    .and_then(|w| question.word_bank_words().get(w).cloned())
                    .as_ref()
                    != Some(right)
            });
    if wrong {
        let text = right_line(view, &question.word_bank_blanks());
        push_right_line(view, items, grid, text);
    }
}

/// The line under a sequence that is wrong in review: the right order.
fn right_order(view: &QuestionCompose<'_>, order: &[String]) -> Option<String> {
    let choices = &view.question.choices;
    if !view.reviewing || !view.names_right || order.iter().eq(choices.iter().map(|c| &c.id)) {
        return None;
    }
    let right: Vec<String> = choices.iter().map(|c| c.text.clone()).collect();
    Some(right_line(view, &right))
}

/// A numeric question's first accepted answer, as the course's language writes it.
fn shown_number(view: &QuestionCompose<'_>) -> Option<String> {
    let answer = view.question.numeric_answers.first()?;
    Some(answer.shown_in(view.decimal_comma))
}

/// The one field of a question the learner types an answer to, and in review its mark.
fn push_typed_answer(view: &QuestionCompose<'_>, items: &mut Vec<DrawItem>, grid: &QuestionGrid) {
    let question = view.question;
    let (row_h, stride) = row_metrics(grid, 1);
    let multiline = question.kind == QuestionKind::Essay;
    let mut rect = row_rect(grid, 0, row_h, stride);
    if let Some(placed) = coursecraft_course::question_layout::placed_rows(question) {
        // The author sized the field itself.
        rect = to_egui_rect(placed);
    } else if multiline {
        let height = (row_h * 4.0).min((grid.bottom - rect.min.y).max(0.0));
        rect = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), height));
    }
    let mark = if view.reviewing
        && matches!(question.kind, QuestionKind::FillIn | QuestionKind::Numeric)
    {
        view.answer_correct.map(|correct| {
            if correct {
                ReviewMark::Correct
            } else {
                ReviewMark::Incorrect
            }
        })
    } else {
        None
    };
    // A fill-in bound to a text entry object draws no row of its own:
    // the learner types in the object itself. In review the mark (and
    // a wrong answer's correct text) sits on that object instead.
    let bound_object = (question.kind == QuestionKind::FillIn)
        .then_some(question.input_object.as_deref())
        .flatten();
    if let (Some(input_id), Some(mark)) = (bound_object, mark) {
        mark_bound_input(view, question, items, input_id, mark);
    }
    if bound_object.is_none() {
        push_item(
            items,
            Hit::QuestionChrome("fill-in".to_owned()),
            rect,
            Visual::FillIn {
                state: RowState {
                    locked: view.locked,
                    ..RowState::default()
                },
                answer_style: question.answer_style.clone(),
                text: view.text_entry.to_owned(),
                placeholder: view.fill_placeholder.to_owned(),
                multiline,
                mark,
            },
            view.dimmed,
        );
    }
    let shown_answer = if question.kind == QuestionKind::Numeric {
        shown_number(view)
    } else {
        question.accepted.first().cloned()
    };
    if bound_object.is_none()
        && mark == Some(ReviewMark::Incorrect)
        && let Some(accepted) = shown_answer.as_deref()
    {
        let text = coursecraft_course::fill(view.correct_answer, &[("answer", accepted)]);
        push_item(
            items,
            Hit::None,
            correct_answer_rect(rect, view.slide_h),
            Visual::CorrectAnswer { text },
            view.dimmed,
        );
    }
}

/// Room for the accepted-answer line under a row.
const CORRECT_LINE_H: f32 = 28.0;

/// Room for `text` on lines of `width`. An estimate: the painter shrinks what does not fit.
fn line_height(text: &str, width: f32) -> f32 {
    let lines = (text.chars().count() as f32 * 10.0 / width.max(1.0)).ceil();
    lines.clamp(1.0, 6.0) * CORRECT_LINE_H
}

/// `grid` with its rows kept high enough for the line `text` to fit under them on the slide.
fn room_for_line(grid: &QuestionGrid, text: Option<&str>, slide_h: f32) -> QuestionGrid {
    let Some(text) = text else {
        return *grid;
    };
    keep_free_below(grid, line_height(text, grid.row_w), slide_h)
}

fn keep_free_below(grid: &QuestionGrid, height: f32, slide_h: f32) -> QuestionGrid {
    let bottom = grid
        .bottom
        .min(slide_h - height - 12.0)
        .max(grid.row_top.min(grid.bottom));
    QuestionGrid {
        bottom,
        available: (bottom - grid.row_top).max(0.0),
        ..*grid
    }
}

/// A matching row in review and the place of its right answer: under it, or beside it when
/// the rows are too close together for that.
fn reviewed_match_rects(row: egui::Rect, stride: f32, slide_h: f32) -> (egui::Rect, egui::Rect) {
    if stride >= 2.0 * CORRECT_LINE_H {
        let height = row.height().min(stride - CORRECT_LINE_H);
        let row = egui::Rect::from_min_size(row.min, egui::vec2(row.width(), height));
        return (row, correct_answer_rect(row, slide_h));
    }
    let split = row.min.x + row.width() * 0.6;
    (
        row.with_max_x(split),
        row.with_min_x((split + 8.0).min(row.max.x)),
    )
}

/// The right answers in one line, numbered in order when there are several.
fn right_line(view: &QuestionCompose<'_>, answers: &[String]) -> String {
    let listed = match answers {
        [only] => only.clone(),
        _ => answers
            .iter()
            .enumerate()
            .map(|(i, answer)| format!("{}. {answer}", i.saturating_add(1)))
            .collect::<Vec<_>>()
            .join("   "),
    };
    coursecraft_course::fill(view.correct_answer, &[("answer", listed.as_str())])
}

/// Under the answers drawn last: the line with every right answer.
fn push_right_line(
    view: &QuestionCompose<'_>,
    items: &mut Vec<DrawItem>,
    grid: &QuestionGrid,
    text: String,
) {
    let width = grid.row_w.max(0.0);
    push_item(
        items,
        Hit::None,
        egui::Rect::from_min_size(
            egui::pos2(grid.row_x, grid.row_top),
            egui::vec2(width, line_height(&text, width)),
        ),
        Visual::CorrectAnswer { text },
        view.dimmed,
    );
    place_correct_answers(items, view.slide_h);
}

/// Put the line with a sequence's or word bank's right answers under all of its rows, on the
/// slide.
fn place_correct_answers(items: &mut [DrawItem], slide_h: f32) {
    let bottom = items
        .iter()
        .filter(|it| {
            matches!(
                it.visual,
                Visual::SequenceRow { .. }
                    | Visual::WordBankText { .. }
                    | Visual::WordBankBlank { .. }
                    | Visual::WordBankWord { .. }
            )
        })
        .map(|it| it.rect.max.y)
        .fold(f32::NEG_INFINITY, f32::max);
    if !bottom.is_finite() {
        return;
    }
    for item in items.iter_mut() {
        if matches!(item.visual, Visual::CorrectAnswer { .. }) {
            let top = (bottom + 8.0)
                .min(slide_h - item.rect.height() - 4.0)
                .max(0.0);
            let dy = top - item.rect.min.y;
            item.rect = item.rect.translate(egui::vec2(0.0, dy));
        }
    }
}

/// What a learner would call `id`: its text, else its description, else its name.
fn spoken_name(slide: &Slide, id: &str) -> Option<String> {
    let (object, _) = slide.object(id)?;
    let alt = match &object.kind {
        ObjectKind::Image { alt, .. } => Some(alt.clone()),
        _ => None,
    };
    [
        coursecraft_course::object_words(&object.kind),
        alt,
        object.description.clone(),
        Some(object.name.clone()),
    ]
    .into_iter()
    .flatten()
    .map(|name| name.split_whitespace().collect::<Vec<_>>().join(" "))
    .find(|name| !name.is_empty())
}

/// At the foot of a drag and drop slide in review: where each item belongs, unless all of
/// them are there.
fn push_correct_targets(view: &QuestionCompose<'_>, items: &mut Vec<DrawItem>) {
    let Some(drops) = view.drops else {
        return;
    };
    let drags = &view.question.drag_items;
    if drags
        .iter()
        .all(|drag| drag.is_right_on(drops.get(&drag.item).map(String::as_str)))
    {
        return;
    }
    let listed = drags
        .iter()
        .filter_map(|drag| {
            let item = spoken_name(view.slide, &drag.item)?;
            let target = spoken_name(view.slide, drag.target.as_deref()?)?;
            Some(format!("{item} \u{2192} {target}"))
        })
        .collect::<Vec<_>>()
        .join(";   ");
    if listed.is_empty() {
        return;
    }
    let text = coursecraft_course::fill(view.correct_answer, &[("answer", listed.as_str())]);
    let width = (view.slide_w - 2.0 * 40.0).max(1.0);
    // An estimate: the painter wraps the line and starts it at the top of this rect.
    let lines = (text.chars().count() as f32 * 9.5 / width)
        .ceil()
        .clamp(1.0, 6.0);
    let height = lines * CORRECT_LINE_H;
    push_item(
        items,
        Hit::None,
        egui::Rect::from_min_size(
            egui::pos2(40.0, (view.slide_h - 8.0 - height).max(0.0)),
            egui::vec2(width, height),
        ),
        Visual::CorrectAnswer { text },
        view.dimmed,
    );
}

/// The rect of the accepted-answer line written directly under a wrong row, or above it at
/// the foot of the slide.
fn correct_answer_rect(rect: egui::Rect, slide_h: f32) -> egui::Rect {
    let top = if rect.max.y + CORRECT_LINE_H > slide_h {
        (rect.min.y - CORRECT_LINE_H).max(0.0)
    } else {
        rect.max.y
    };
    egui::Rect::from_min_size(
        egui::pos2(rect.min.x, top),
        egui::vec2(rect.width(), CORRECT_LINE_H),
    )
}

/// Grow an auto-placed question prompt to fit its real wrapped text height and
/// shift unplaced answer rows down so they never overlap the prompt.
///
/// The words of a word bank then flow by their measured widths.
pub fn adjust_question_prompt_layout(
    ctx: &egui::Context,
    items: &mut [DrawItem],
    slide: &Slide,
    theme: Option<&coursecraft_course::Theme>,
    slide_size: coursecraft_course::Size,
) {
    let row_top = grow_question_prompt(ctx, items, slide, theme, slide_size);
    flow_word_bank(ctx, items, slide, theme, slide_size, row_top);
}

/// Lay out the sentence and the words of a word bank question by the width each has in the
/// font it is painted with, so no word breaks in two. `row_top` is where the answers start
/// when a long prompt moved them down.
fn flow_word_bank(
    ctx: &egui::Context,
    items: &mut [DrawItem],
    slide: &Slide,
    theme: Option<&coursecraft_course::Theme>,
    slide_size: coursecraft_course::Size,
    row_top: Option<f32>,
) {
    let Some(question) = slide
        .question
        .as_ref()
        .filter(|q| q.kind == QuestionKind::WordBank)
    else {
        return;
    };
    let Some(layout) = question_layout(slide, slide_size.w as f32, slide_size.h as f32, &[]) else {
        return;
    };
    let font =
        crate::font::question_label_font(ctx, theme, question.answer_style.as_ref(), false, 1.0);
    let left = layout.grid.row_x;
    let width = layout.grid.row_w.max(1.0);
    let measure = |text: &str, inset: f32| -> egui::Vec2 {
        crate::font::ensure_family_coverage(ctx, &font.family, text);
        let mut job = egui::text::LayoutJob::simple(
            text.to_owned(),
            font.clone(),
            egui::Color32::WHITE,
            (width - 2.0 * inset).max(1.0),
        );
        crate::text_layout::apply_text_language(ctx, &mut job);
        let size = ctx.fonts_mut(|f| f.layout_job(job)).size();
        // The painter lays the word out again at the screen's scale, a hair wider at times.
        egui::vec2((size.x * 1.02 + 2.0 + 2.0 * inset).min(width), size.y + 8.0)
    };
    let space = (font.size * 0.36).max(1.0);
    let mut flow = WordFlow {
        width,
        y: row_top.unwrap_or(layout.grid.row_top),
        ..WordFlow::default()
    };
    let mut pieces = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| match &it.visual {
            Visual::WordBankText { text, .. } => Some((i, Some(text.clone()))),
            Visual::WordBankBlank { word, .. } => Some((i, word.clone())),
            _ => None,
        })
        .collect::<Vec<_>>()
        .into_iter();
    for token in word_bank_tokens(question) {
        match token {
            WordBankToken::Newline => flow.new_line(0.0),
            WordBankToken::Space => flow.space(space),
            WordBankToken::Word(_) => {
                let Some((i, text)) = pieces.next() else {
                    break;
                };
                let text = text.unwrap_or_default();
                let size = measure(&text, 0.0);
                flow.put(i, egui::vec2(size.x, size.y.max(40.0)), 0.0);
            }
            WordBankToken::Blank(_) => {
                let Some((i, word)) = pieces.next() else {
                    break;
                };
                let size = word.map_or(egui::vec2(110.0, 40.0), |word| measure(&word, 12.0));
                let size = egui::vec2(size.x.clamp(90.0_f32.min(width), width), size.y.max(40.0));
                flow.put(i, size, 0.0);
            }
        }
    }
    flow.new_line(16.0);
    for (i, item) in items.iter().enumerate() {
        if let Visual::WordBankWord { word, .. } = &item.visual {
            let size = measure(word, 14.0);
            flow.put(i, egui::vec2(size.x, size.y.max(44.0)), 4.0);
            flow.space(12.0);
        }
    }
    flow.new_line(0.0);
    // A right-to-left sentence starts at the right edge.
    let rtl = word_bank_runs_right_to_left(items, question);
    for (i, rect) in flow.placed {
        let Some(item) = items.get_mut(i) else {
            continue;
        };
        let x = if rtl { width - rect.max.x } else { rect.min.x };
        item.rect = egui::Rect::from_min_size(egui::pos2(left + x, rect.min.y), rect.size());
    }
    place_correct_answers(items, slide_size.h as f32);
}

/// Whether the first strong character of a word bank's sentence is right-to-left. The right
/// words stand for the blanks, which tells the direction of a sentence that is all blanks.
pub(crate) fn word_bank_runs_right_to_left(items: &[DrawItem], question: &Question) -> bool {
    let right_words = question.word_bank_blanks();
    let mut sentence = String::new();
    for item in items {
        match &item.visual {
            Visual::WordBankText { text, .. } => sentence.push_str(text),
            Visual::WordBankBlank { blank, .. } => {
                sentence.extend(right_words.get(*blank).map(String::as_str));
            }
            _ => continue,
        }
        sentence.push(' ');
    }
    craft_text::bidi::Paragraph::new(&sentence, craft_text::bidi::Direction::Auto).is_rtl()
}

/// Words and blanks set in lines, from x = 0.
#[derive(Default)]
struct WordFlow {
    width: f32,
    x: f32,
    y: f32,
    line_height: f32,
    line: Vec<(usize, egui::Rect)>,
    placed: Vec<(usize, egui::Rect)>,
}

impl WordFlow {
    fn space(&mut self, width: f32) {
        if !self.line.is_empty() {
            self.x += width;
        }
    }

    /// Put piece `i` on the line, or on the next when it does not fit. `gap` is added to the
    /// room between this line and the next.
    fn put(&mut self, i: usize, size: egui::Vec2, gap: f32) {
        if !self.line.is_empty() && self.x + size.x > self.width {
            self.new_line(gap);
        }
        self.line.push((
            i,
            egui::Rect::from_min_size(egui::pos2(self.x, self.y), size),
        ));
        self.x += size.x;
        self.line_height = self.line_height.max(size.y);
    }

    /// End the line, with its pieces centred on each other. An empty line keeps its height.
    fn new_line(&mut self, gap: f32) {
        let height = if self.line.is_empty() {
            40.0
        } else {
            self.line_height
        };
        for (i, rect) in self.line.drain(..) {
            let dy = (height - rect.height()) * 0.5;
            self.placed.push((i, rect.translate(egui::vec2(0.0, dy))));
        }
        self.x = 0.0;
        self.y += height + 8.0 + gap;
        self.line_height = 0.0;
    }
}

/// Grow the prompt; the new top of the answers when they moved down for it.
fn grow_question_prompt(
    ctx: &egui::Context,
    items: &mut [DrawItem],
    slide: &Slide,
    theme: Option<&coursecraft_course::Theme>,
    slide_size: coursecraft_course::Size,
) -> Option<f32> {
    let question = slide.question.as_ref()?;
    if coursecraft_course::question_layout::has_own_prompt(question)
        || question.prompt_frame.is_some()
    {
        return None;
    }
    let prompt_idx = items
        .iter()
        .position(|it| matches!(it.visual, Visual::Prompt { .. }))?;
    let prompt_rect = items[prompt_idx].rect;
    let prompt_text = match &items[prompt_idx].visual {
        Visual::Prompt { text, .. } => text.clone(),
        _ => return None,
    };
    let style = match &items[prompt_idx].visual {
        Visual::Prompt { style, .. } => style.as_ref(),
        _ => return None,
    };
    let font_id = crate::font::question_label_font(ctx, theme, style, true, 1.0);
    let insets = style.and_then(|s| s.insets).unwrap_or_default();
    let sanitize_inset = |v: f32| {
        if v.is_finite() {
            v.clamp(0.0, 200.0)
        } else {
            0.0
        }
    };
    let inset_left = sanitize_inset(insets.left);
    let inset_top = sanitize_inset(insets.top);
    let inset_right = sanitize_inset(insets.right);
    let inset_bottom = sanitize_inset(insets.bottom);
    let wrap_w = (prompt_rect.width() - inset_left - inset_right).max(1.0);
    let wrap_w = if wrap_w.is_finite() { wrap_w } else { 1.0 };
    let mut job = egui::text::LayoutJob::simple(prompt_text, font_id, egui::Color32::WHITE, wrap_w);
    crate::text_layout::apply_text_language(ctx, &mut job);
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let measured_h = galley.size().y + inset_top + inset_bottom;
    if !measured_h.is_finite() || measured_h <= prompt_rect.height() {
        return None;
    }
    let (slide_w, slide_h) = finite_slide(slide_size.w as f32, slide_size.h as f32);
    let layout = question_layout(slide, slide_w, slide_h, &[])?;
    let old_row_top = layout.grid.row_top;
    let max_prompt_bottom = (layout.grid.bottom - 64.0).max(prompt_rect.max.y);
    let new_prompt_bottom = (prompt_rect.min.y + measured_h).min(max_prompt_bottom);
    if !new_prompt_bottom.is_finite() || new_prompt_bottom <= prompt_rect.max.y {
        return None;
    }
    items[prompt_idx].rect.max.y = new_prompt_bottom;
    if coursecraft_course::question_layout::placed_rows(question).is_some() {
        return None;
    }

    if new_prompt_bottom + 12.0 <= old_row_top {
        return None;
    }
    let new_row_top = (new_prompt_bottom + 20.0).min(layout.grid.bottom);
    if new_row_top <= old_row_top {
        return None;
    }
    let new_grid = QuestionGrid {
        row_top: new_row_top,
        available: (layout.grid.bottom - new_row_top).max(0.0),
        ..layout.grid
    };
    let delta_y = (new_row_top - old_row_top).max(0.0);

    adjust_unplaced_choices(items, &layout.choices, &layout.grid, &new_grid);
    adjust_fill_in_and_sequence(items, &new_grid, slide_h);
    adjust_matching_and_word_bank(items, &new_grid, delta_y, slide_h);
    Some(new_row_top)
}

fn adjust_unplaced_choices(
    items: &mut [DrawItem],
    choices: &[coursecraft_course::question_layout::ChoiceSlot],
    old_grid: &QuestionGrid,
    new_grid: &QuestionGrid,
) {
    let unplaced_ids: std::collections::HashSet<&str> = choices
        .iter()
        .filter(|s| !s.placed)
        .map(|s| s.id.as_str())
        .collect();
    if unplaced_ids.is_empty() {
        return;
    }
    // A choice keeps its row: the rows of the placed ones stay free, as they were.
    let (_, old_stride) = row_metrics(old_grid, choices.len());
    let (row_h, stride) = row_metrics(new_grid, choices.len());
    let mut i = 0usize;
    while i < items.len() {
        let is_unplaced_choice = matches!(&items[i].visual, Visual::ChoiceRow { .. })
            && match &items[i].hit {
                Hit::Choice(id) | Hit::QuestionChrome(id) => unplaced_ids.contains(id.as_str()),
                _ => false,
            };
        if is_unplaced_choice {
            let old_rect = items[i].rect;
            let row = ((old_rect.min.y - old_grid.row_top) / old_stride.max(1.0)).round();
            let new_rect = row_rect(new_grid, row.max(0.0) as usize, row_h, stride);
            items[i].rect = new_rect;
            if i + 1 < items.len()
                && items[i + 1].hit == Hit::None
                && matches!(items[i + 1].visual, Visual::Image { .. })
            {
                let dy = new_rect.center().y - old_rect.center().y;
                let pic = &mut items[i + 1].rect;
                *pic = pic.translate(egui::vec2(0.0, dy));
                let max_side = (new_rect.height() - 8.0).max(8.0);
                if pic.height() > max_side {
                    let c = pic.center();
                    *pic = egui::Rect::from_center_size(c, egui::vec2(max_side, max_side));
                }
                i += 2;
                continue;
            }
        }
        i += 1;
    }
}

fn adjust_fill_in_and_sequence(items: &mut [DrawItem], new_grid: &QuestionGrid, slide_h: f32) {
    if let Some(fill_idx) = items
        .iter()
        .position(|it| matches!(it.visual, Visual::FillIn { .. }))
    {
        let multiline = matches!(
            items[fill_idx].visual,
            Visual::FillIn {
                multiline: true,
                ..
            }
        );
        let (row_h, stride) = row_metrics(new_grid, 1);
        let mut new_rect = row_rect(new_grid, 0, row_h, stride);
        if multiline {
            let height = (row_h * 4.0).min((new_grid.bottom - new_rect.min.y).max(0.0));
            new_rect =
                egui::Rect::from_min_size(new_rect.min, egui::vec2(new_rect.width(), height));
        }
        items[fill_idx].rect = new_rect;
        if fill_idx + 1 < items.len()
            && matches!(items[fill_idx + 1].visual, Visual::CorrectAnswer { .. })
        {
            items[fill_idx + 1].rect = correct_answer_rect(new_rect, slide_h);
        }
    }

    let seq_count = items
        .iter()
        .filter(|it| matches!(it.visual, Visual::SequenceRow { .. }))
        .count();
    if seq_count > 0 {
        let line = items
            .iter()
            .find(|it| matches!(it.visual, Visual::CorrectAnswer { .. }))
            .map(|it| it.rect.height());
        let new_grid = &line.map_or(*new_grid, |line| keep_free_below(new_grid, line, slide_h));
        let (row_h, stride) = row_metrics(new_grid, seq_count);
        let mut seq_idx = 0usize;
        let mut i = 0usize;
        while i < items.len() {
            if matches!(items[i].visual, Visual::SequenceRow { .. }) {
                let new_rect = row_rect(new_grid, seq_idx, row_h, stride);
                items[i].rect = new_rect;
                seq_idx += 1;
                let (up, down) = sequence_button_rects(new_rect);
                if i + 1 < items.len()
                    && matches!(items[i + 1].visual, Visual::SequenceButton { up: true, .. })
                {
                    items[i + 1].rect = up;
                }
                if i + 2 < items.len()
                    && matches!(
                        items[i + 2].visual,
                        Visual::SequenceButton { up: false, .. }
                    )
                {
                    items[i + 2].rect = down;
                }
            }
            i += 1;
        }
        place_correct_answers(items, slide_h);
    }
}

fn adjust_matching_and_word_bank(
    items: &mut [DrawItem],
    new_grid: &QuestionGrid,
    delta_y: f32,
    slide_h: f32,
) {
    let match_count = items
        .iter()
        .filter(|it| matches!(it.visual, Visual::MatchRow { .. }))
        .count();
    if match_count > 0 {
        let (row_h, stride) = row_metrics(new_grid, match_count);
        let has_right_lines = items
            .iter()
            .any(|it| matches!(it.visual, Visual::CorrectAnswer { .. }));
        let mut match_idx = 0usize;
        let mut i = 0usize;
        while i < items.len() {
            if matches!(items[i].visual, Visual::MatchRow { .. }) {
                let mut new_rect = row_rect(new_grid, match_idx, row_h, stride);
                let mut line = new_rect;
                if has_right_lines {
                    (new_rect, line) = reviewed_match_rects(new_rect, stride, slide_h);
                }
                items[i].rect = new_rect;
                match_idx += 1;
                if i + 1 < items.len()
                    && matches!(items[i + 1].visual, Visual::CorrectAnswer { .. })
                {
                    items[i + 1].rect = line;
                }
            }
            i += 1;
        }
    }

    if delta_y > 0.0 {
        for item in items.iter_mut() {
            if matches!(
                item.visual,
                Visual::WordBankText { .. }
                    | Visual::WordBankBlank { .. }
                    | Visual::WordBankWord { .. }
            ) {
                item.rect = item.rect.translate(egui::vec2(0.0, delta_y));
                item.rect.max.y = item.rect.max.y.min(new_grid.bottom);
                item.rect.min.y = item.rect.min.y.min(item.rect.max.y);
            }
        }
    }
}

/// Clamped `0..=1` fill of a progress meter: values outside the range clamp.
fn meter_fraction(value: f64, min: f64, max: f64) -> f32 {
    if !value.is_finite() || !min.is_finite() || !max.is_finite() || max <= min {
        return 0.0;
    }
    let fraction = (value - min) / (max - min);
    if fraction.is_finite() {
        fraction.clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

/// The value an input object reads from the running player, if it has one.
fn player_input_value<'a>(player: &'a Player<'_>, obj: &Object) -> Option<&'a Value> {
    obj.kind
        .input_variable()
        .and_then(|(name, _)| player.variable(name))
}

/// The value an input object reads on the authoring canvas: the variable's
/// default, or `None` when the course has no such variable yet.
fn course_input_value<'a>(course: &'a Course, obj: &Object) -> Option<&'a Value> {
    obj.kind
        .input_variable()
        .and_then(|(name, _)| course.variable(name).map(|def| &def.value))
}

/// Push a slide's master objects, under everything. Master objects never take
/// a press. In authoring they dim with the base objects; in play they animate on
/// the current slide's base timeline and are hidden when they start hidden (`Object::start_state`)
/// or outside their timing window / after exit.
#[allow(clippy::too_many_arguments)]
fn push_master_items(
    course: &Course,
    player: Option<&Player<'_>>,
    slide: &Slide,
    master_override: Option<Option<&str>>,
    theme: Option<&coursecraft_course::Theme>,
    authoring: bool,
    dimmed: bool,
    rest: bool,
    items: &mut Vec<DrawItem>,
    mut filled: Option<&mut Vec<std::ops::Range<usize>>>,
) {
    let master_id = master_override.unwrap_or(slide.master.as_deref());
    // A slide that hides its master's graphics draws none of the master's
    // objects (its background still applies; see `background_item`). A preview
    // override naming a different master still shows that master. A layout and its
    // parent draw bottom first; a layout that hides master graphics drops its parent.
    let hide = slide.hide_master_graphics
        && slide.master.is_some()
        && master_id == slide.master.as_deref();
    for master in course.slide_masters_with(master_id, hide) {
        push_one_master_items(
            course,
            player,
            master,
            theme,
            authoring,
            dimmed,
            rest,
            items,
            filled.as_deref_mut(),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn push_one_master_items(
    course: &Course,
    player: Option<&Player<'_>>,
    master: &Slide,
    theme: Option<&coursecraft_course::Theme>,
    authoring: bool,
    dimmed: bool,
    rest: bool,
    items: &mut Vec<DrawItem>,
    mut filled: Option<&mut Vec<std::ops::Range<usize>>>,
) {
    if authoring {
        for obj in &master.objects {
            // Placeholders are authoring hints drawn by the editor canvas only:
            // the compositor never draws one under a slide.
            if obj.is_placeholder() {
                continue;
            }
            let Some(mut item) = compose_object_with_value(
                obj,
                &obj.initial_state,
                theme,
                course_input_value(course, obj),
            ) else {
                continue;
            };
            if matches!(item.visual, Visual::Audio { .. }) {
                continue;
            }
            stamp_authoring_chart_context(course, &mut item);
            item.hit = Hit::None;
            item.dimmed = dimmed || obj.initial_state == "hidden";
            items.push(item);
        }
        return;
    }
    if rest && let Some(player) = player {
        for obj in &master.objects {
            if obj.is_placeholder() || obj.start_state() == "hidden" {
                continue;
            }
            let Some(mut item) = compose_object_with_runtime(
                obj,
                &obj.initial_state,
                theme,
                player_input_value(player, obj),
                false,
            ) else {
                continue;
            };
            if matches!(item.visual, Visual::Audio { .. }) {
                continue;
            }
            fill_item_variables(player, &mut item);
            stamp_authoring_chart_context(course, &mut item);
            item.hit = Hit::None;
            item.dimmed = dimmed;
            set_owner(
                std::slice::from_mut(&mut item),
                &ItemOwner::Master(obj.id.clone()),
            );
            items.push(item);
            if let Some(filled_vec) = filled.as_deref_mut() {
                filled_vec.push(items.len() - 1..items.len());
            }
        }
        return;
    }

    let mut group_cache: std::collections::HashMap<
        String,
        Option<Option<std::sync::Arc<GroupAnim>>>,
    > = std::collections::HashMap::new();

    for obj in &master.objects {
        if obj.is_placeholder() || obj.start_state() == "hidden" {
            continue;
        }
        let Some(player) = player else {
            let Some(mut item) = compose_object_with_runtime(
                obj,
                &obj.initial_state,
                theme,
                course_input_value(course, obj),
                false,
            ) else {
                continue;
            };
            if matches!(item.visual, Visual::Audio { .. }) {
                continue;
            }
            stamp_authoring_chart_context(course, &mut item);
            item.hit = Hit::None;
            item.dimmed = dimmed;
            items.push(item);
            continue;
        };

        let Some(ga) = active_master_group_anim(player, master, obj, &mut group_cache) else {
            continue;
        };
        let Some(sample) = player.sample_master_object(&obj.id) else {
            continue;
        };
        if sample.opacity <= 0.0 && !has_custom_paragraph_starts(obj) {
            continue;
        }
        // At play time read the live variable, not its authored default.
        let value = player_input_value(player, obj);
        let Some(item) = compose_object_with_runtime_links(
            obj,
            &obj.initial_state,
            theme,
            value,
            false,
            Some(&player.state().visited_links),
        ) else {
            continue;
        };
        if matches!(item.visual, Visual::Audio { .. }) {
            continue;
        }
        let mut obj_items = vec![item];
        // Fill %variables% first before sequence splitting.
        for item in &mut obj_items {
            fill_item_variables(player, item);
        }
        crate::sequence::apply_playback_samples(&mut obj_items, obj, &sample, |n| {
            player.sample_master_object_parts(&obj.id, n)
        });
        for item in &mut obj_items {
            if let Some(ref g) = ga {
                item.group_anim = Some(g.clone());
            }
            item.hit = Hit::None;
            item.dimmed = dimmed;
        }
        set_owner(&mut obj_items, &ItemOwner::Master(obj.id.clone()));
        if let Some(filled_vec) = filled.as_deref_mut() {
            filled_vec.push(items.len()..items.len() + obj_items.len());
        }
        items.extend(obj_items);
    }
}

fn active_master_group_anim(
    player: &Player<'_>,
    master: &Slide,
    obj: &Object,
    cache: &mut std::collections::HashMap<String, Option<Option<std::sync::Arc<GroupAnim>>>>,
) -> Option<Option<std::sync::Arc<GroupAnim>>> {
    let Some((group, _)) = master.group_of_object(&obj.id) else {
        return Some(None);
    };
    if !group.has_animation() {
        return Some(None);
    }
    if let Some(cached) = cache.get(&group.id) {
        return cached.clone();
    }
    let Some(sample) = player.sample_master_group(&group.id) else {
        cache.insert(group.id.clone(), None);
        return None;
    };
    if sample.opacity <= 0.0 {
        cache.insert(group.id.clone(), None);
        return None;
    }
    if sample == coursecraft_logic::ObjectSample::IDENTITY {
        cache.insert(group.id.clone(), Some(None));
        return Some(None);
    }
    let Some(frame) = master.group_frame(&group.id, None) else {
        cache.insert(group.id.clone(), Some(None));
        return Some(None);
    };
    let ga = std::sync::Arc::new(GroupAnim {
        id: format!("master:{}", group.id),
        frame: egui::Rect::from_min_size(
            egui::pos2(frame.x, frame.y),
            egui::vec2(frame.w, frame.h),
        ),
        sample,
    });
    cache.insert(group.id.clone(), Some(Some(ga.clone())));
    Some(Some(ga))
}

/// Push the base layer's objects, unless a visible layer hides them.
fn active_group_anim(
    player: &Player<'_>,
    slide: &Slide,
    obj: &Object,
    ignore_player_base_hidden: bool,
    cache: &mut std::collections::HashMap<String, Option<Option<std::sync::Arc<GroupAnim>>>>,
) -> Option<Option<std::sync::Arc<GroupAnim>>> {
    let Some((group, layer_id)) = slide.group_of_object(&obj.id) else {
        return Some(None);
    };
    if !group.has_animation() {
        return Some(None);
    }
    if let Some(cached) = cache.get(&group.id) {
        return cached.clone();
    }
    let sample = if ignore_player_base_hidden && layer_id.is_none() {
        slide
            .group_timing(&group.id, None)
            .zip(slide.group_frame(&group.id, None))
            .and_then(|(timing, frame)| {
                coursecraft_logic::sample_group_animation_reduced(
                    group,
                    timing,
                    frame,
                    player.state().base.ms,
                    slide.duration_ms,
                    player.course().slide_size,
                    player.reduced_motion(),
                )
            })
    } else {
        player.sample_group(&group.id)
    };
    let Some(sample) = sample else {
        cache.insert(group.id.clone(), None);
        return None;
    };
    if sample.opacity <= 0.0 {
        cache.insert(group.id.clone(), None);
        return None;
    }
    if sample == coursecraft_logic::ObjectSample::IDENTITY {
        cache.insert(group.id.clone(), Some(None));
        return Some(None);
    }
    let Some(frame) = slide.group_frame(&group.id, layer_id) else {
        cache.insert(group.id.clone(), Some(None));
        return Some(None);
    };
    let ga = std::sync::Arc::new(GroupAnim {
        id: group.id.clone(),
        frame: egui::Rect::from_min_size(
            egui::pos2(frame.x, frame.y),
            egui::vec2(frame.w, frame.h),
        ),
        sample,
    });
    cache.insert(group.id.clone(), Some(Some(ga.clone())));
    Some(Some(ga))
}

/// Sample a base-layer object, bypassing `player.base_objects_hidden()` when
/// forced-layer rendering overrides which layers are active.
fn sample_base_object(
    player: &Player<'_>,
    slide: &Slide,
    obj: &Object,
    ignore_player_base_hidden: bool,
) -> Option<coursecraft_logic::ObjectSample> {
    if !ignore_player_base_hidden {
        return player.sample_object(&obj.id);
    }
    let anim_sample = coursecraft_logic::sample_timed_animation_reduced(
        obj,
        player.state().base.ms,
        slide.duration_ms,
        player.course().slide_size,
        player.reduced_motion(),
    )?;
    // The path pose (running or resting): its offset moves the object and its
    // turn (orient) adds to the animation's rotation, as in `Player::sample_object`.
    let motion = if player.reduced_motion() {
        player.still_motion_pose(obj)
    } else {
        player.motion_pose(obj)
    };
    let motion_offset = motion.offset;
    let drag_pos = player
        .state()
        .object_positions
        .get(&obj.id)
        .copied()
        .unwrap_or((0.0, 0.0));
    let moved = coursecraft_logic::ObjectSample {
        offset: (
            anim_sample.offset.0 + motion_offset.0 + drag_pos.0,
            anim_sample.offset.1 + motion_offset.1 + drag_pos.1,
        ),
        rotation_deg: anim_sample.rotation_deg + motion.rotation_deg,
        ..anim_sample
    };
    Some(match player.running_emphasis_sample(obj) {
        Some(over) => moved.then(&over),
        None => moved,
    })
}

fn sample_base_object_parts(
    player: &Player<'_>,
    slide: &Slide,
    obj: &Object,
    whole: &coursecraft_logic::ObjectSample,
    parts: usize,
    ignore_player_base_hidden: bool,
) -> Option<Vec<coursecraft_logic::ObjectSample>> {
    if !ignore_player_base_hidden {
        return player.sample_object_parts(&obj.id, parts);
    }
    let reduced = player.reduced_motion();
    let own = coursecraft_logic::sample_timed_animation_reduced(
        obj,
        player.state().base.ms,
        slide.duration_ms,
        player.course().slide_size,
        reduced,
    )?;
    let emph = player.running_emphasis_sample(obj);
    let emph_offset = emph.as_ref().map_or((0.0, 0.0), |e| e.offset);
    let emph_turn = emph.as_ref().map_or(0.0, |e| e.rotation_deg);
    let extra = (
        whole.offset.0 - own.offset.0 - emph_offset.0,
        whole.offset.1 - own.offset.1 - emph_offset.1,
    );
    // The path turn, given to every part as `Player::sample_object_parts` does.
    let turn = whole.rotation_deg - own.rotation_deg - emph_turn;
    let sampled = coursecraft_logic::sample_timed_parts_reduced(
        obj,
        player.state().base.ms,
        slide.duration_ms,
        player.course().slide_size,
        parts,
        reduced,
    )?;
    Some(
        sampled
            .into_iter()
            .map(|s| {
                let s = coursecraft_logic::ObjectSample {
                    offset: (s.offset.0 + extra.0, s.offset.1 + extra.1),
                    rotation_deg: s.rotation_deg + turn,
                    ..s
                };
                match emph.as_ref() {
                    Some(e) => s.then(e),
                    None => s,
                }
            })
            .collect(),
    )
}

/// Compose an object at rest for authoring views such as Phone view.
fn push_rest_object_items(
    player: &Player<'_>,
    obj: &Object,
    current_state: &str,
    theme: Option<&coursecraft_course::Theme>,
    items: &mut Vec<DrawItem>,
    filled: &mut Vec<std::ops::Range<usize>>,
) {
    let mut obj_items = compose_object_items_opts(
        obj,
        current_state,
        theme,
        player_input_value(player, obj),
        ComposeOpts {
            marker_open: false,
            marker_pulse: false,
            authoring: false,
            timer_remaining_ms: None,
            pointer: PointerState::None,
            tween: None,
            visited_links: None,
        },
    );
    if obj_items
        .first()
        .is_some_and(|item| !matches!(item.visual, Visual::Audio { .. }))
    {
        for item in &mut obj_items {
            fill_item_variables(player, item);
        }
        set_owner(&mut obj_items, &ItemOwner::Object(obj.id.clone()));
        filled.push(items.len()..items.len() + obj_items.len());
        items.extend(obj_items);
    }
}

#[allow(clippy::too_many_arguments)]
fn push_base_items(
    player: &Player<'_>,
    slide: &Slide,
    base_hidden: bool,
    forced_layers: Option<&[String]>,
    hovered: Option<&str>,
    pressed: Option<&str>,
    tween: Option<TweenCtx<'_>>,
    rest: bool,
    items: &mut Vec<DrawItem>,
    filled: &mut Vec<std::ops::Range<usize>>,
    group_cache: &mut std::collections::HashMap<String, Option<Option<std::sync::Arc<GroupAnim>>>>,
) {
    if base_hidden {
        return;
    }
    let theme = Some(&player.course().theme);
    let base_clock_ms = player.state().base.ms;
    for obj in &slide.objects {
        let hidden_by_layer = match forced_layers {
            None => player.base_object_hidden(&obj.id),
            Some(requested) => slide.layers.iter().any(|layer| {
                requested.iter().any(|id| id == &layer.id) && layer.hides_base_object(&obj.id)
            }),
        };
        if hidden_by_layer {
            continue;
        }
        let bypass_player_base_hidden =
            forced_layers.is_some() && player.base_object_hidden(&obj.id);
        if matches!(obj.kind, ObjectKind::Spotlight { .. }) {
            items.extend(spotlight_item(player, obj));
            continue;
        }
        let current_state = drawn_state(player, obj);
        if current_state == "hidden" {
            continue;
        }
        if rest {
            push_rest_object_items(player, obj, current_state, theme, items, filled);
            continue;
        }
        if !is_visible_at(&obj.timing, base_clock_ms) {
            continue;
        }
        let Some(ga) =
            active_group_anim(player, slide, obj, bypass_player_base_hidden, group_cache)
        else {
            continue;
        };
        let Some(sample) = sample_base_object(player, slide, obj, bypass_player_base_hidden) else {
            continue;
        };
        if sample.opacity <= 0.0 && !has_custom_paragraph_starts(obj) {
            continue;
        }
        let pointer_id = player
            .interactive_group_of(&obj.id)
            .unwrap_or(obj.id.as_str());
        let pointer = if current_state == "disabled" {
            PointerState::None
        } else {
            pointer_state_for(hovered, pressed, pointer_id)
        };
        let mut obj_items = compose_object_items_opts(
            obj,
            current_state,
            theme,
            player_input_value(player, obj),
            ComposeOpts {
                marker_open: player.marker_open() == Some(obj.id.as_str()),
                marker_pulse: true,
                authoring: false,
                timer_remaining_ms: player.timer_remaining_ms(&obj.id),
                pointer,
                tween,
                visited_links: Some(&player.state().visited_links),
            },
        );
        if obj_items
            .first()
            .is_some_and(|item| !matches!(item.visual, Visual::Audio { .. }))
        {
            // Fill in %variables% first: a by-letter or by-word entrance splits the text, and
            // a token split across parts could not be found any more.
            for item in &mut obj_items {
                fill_item_variables(player, item);
            }
            crate::sequence::apply_playback_samples(&mut obj_items, obj, &sample, |n| {
                sample_base_object_parts(player, slide, obj, &sample, n, bypass_player_base_hidden)
            });
            if ga.is_some() {
                for item in &mut obj_items {
                    item.group_anim = ga.clone();
                }
            }
            if let Some(parent) = obj_items.first_mut() {
                apply_runtime_media_state(parent, player, &obj.id);
            }
            set_owner(&mut obj_items, &ItemOwner::Object(obj.id.clone()));
            filled.push(items.len()..items.len() + obj_items.len());
            items.extend(obj_items);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_layer_items(
    player: &Player<'_>,
    slide: &Slide,
    forced_layers: Option<&[String]>,
    hovered: Option<&str>,
    pressed: Option<&str>,
    tween: Option<TweenCtx<'_>>,
    rest: bool,
    items: &mut Vec<DrawItem>,
    filled: &mut Vec<std::ops::Range<usize>>,
    group_cache: &mut std::collections::HashMap<String, Option<Option<std::sync::Arc<GroupAnim>>>>,
) {
    let theme = Some(&player.course().theme);
    let active_dialog = if forced_layers.is_none() {
        player.active_dialog_layer_id()
    } else {
        None
    };
    let mut layers_to_render: Vec<&coursecraft_course::Layer> = match forced_layers {
        None => player
            .state()
            .visible_layers
            .iter()
            .filter_map(|id| slide.layer(id))
            .collect(),
        Some(requested) => slide
            .layers
            .iter()
            .filter(|layer| requested.iter().any(|id| id == &layer.id))
            .collect(),
    };
    if let Some(dialog_id) = active_dialog {
        // Keep the active dialog layer (and its scrim) above every other visible
        // layer, even standard layers authored after it in `slide.layers`.
        let mut others = Vec::with_capacity(layers_to_render.len());
        let mut dialog = Vec::new();
        for layer in layers_to_render {
            if layer.id == dialog_id {
                dialog.push(layer);
            } else {
                others.push(layer);
            }
        }
        others.extend(dialog);
        layers_to_render = others;
    }
    let (slide_w, slide_h) = finite_slide(
        player.course().slide_size.w as f32,
        player.course().slide_size.h as f32,
    );
    for layer in layers_to_render {
        if active_dialog == Some(layer.id.as_str()) {
            push_item(
                items,
                Hit::None,
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(slide_w, slide_h)),
                Visual::DialogScrim {
                    color: crate::chrome::dialog_scrim_color(&player.course().theme.player),
                },
                false,
            );
        }
        let is_visible = player.state().visible_layers.contains(&layer.id);
        let layer_clock_ms = player.state().layer_clocks.get(&layer.id).map_or_else(
            || {
                if forced_layers.is_some() {
                    player.slide_elapsed_ms().min(layer.duration_ms)
                } else {
                    0
                }
            },
            |c| c.ms,
        );
        for obj in &layer.objects {
            if matches!(obj.kind, ObjectKind::Spotlight { .. }) {
                items.extend(spotlight_item(player, obj));
                continue;
            }
            let current_state = drawn_state(player, obj);
            if current_state == "hidden" {
                continue;
            }
            if rest {
                push_rest_object_items(player, obj, current_state, theme, items, filled);
                continue;
            }
            if !is_visible_at(&obj.timing, layer_clock_ms) {
                continue;
            }
            let ga = match active_group_anim(player, slide, obj, false, group_cache) {
                Some(ga) => ga,
                None if forced_layers.is_some() && !is_visible => None,
                None => continue,
            };
            let sample = match player.sample_object(&obj.id) {
                Some(sample) => sample,
                None if forced_layers.is_some() && !is_visible => {
                    coursecraft_logic::ObjectSample::IDENTITY
                }
                None => continue,
            };
            if sample.opacity <= 0.0 && !has_custom_paragraph_starts(obj) {
                continue;
            }
            let pointer_id = player
                .interactive_group_of(&obj.id)
                .unwrap_or(obj.id.as_str());
            let pointer = if current_state == "disabled" {
                PointerState::None
            } else {
                pointer_state_for(hovered, pressed, pointer_id)
            };
            let mut obj_items = compose_object_items_opts(
                obj,
                current_state,
                theme,
                player_input_value(player, obj),
                ComposeOpts {
                    marker_open: player.marker_open() == Some(obj.id.as_str()),
                    marker_pulse: true,
                    authoring: false,
                    timer_remaining_ms: player.timer_remaining_ms(&obj.id),
                    pointer,
                    tween,
                    visited_links: Some(&player.state().visited_links),
                },
            );
            if obj_items
                .first()
                .is_some_and(|item| !matches!(item.visual, Visual::Audio { .. }))
            {
                for item in &mut obj_items {
                    fill_item_variables(player, item);
                }
                crate::sequence::apply_playback_samples(&mut obj_items, obj, &sample, |n| {
                    player.sample_object_parts(&obj.id, n)
                });
                if ga.is_some() {
                    for item in &mut obj_items {
                        item.group_anim = ga.clone();
                    }
                }
                if let Some(parent) = obj_items.first_mut() {
                    apply_runtime_media_state(parent, player, &obj.id);
                }
                set_owner(&mut obj_items, &ItemOwner::Object(obj.id.clone()));
                filled.push(items.len()..items.len() + obj_items.len());
                items.extend(obj_items);
            }
        }
    }
}

/// Apply an animation sample to one object's draw items: the first is the object, the rest
/// (state extras) move, scale and turn with it about its centre.
pub fn apply_sample_to_items(items: &mut [DrawItem], sample: &coursecraft_logic::ObjectSample) {
    let Some((first, rest)) = items.split_first_mut() else {
        return;
    };
    let fin = |v: f32, d: f32| if v.is_finite() { v } else { d };
    let offset = egui::vec2(fin(sample.offset.0, 0.0), fin(sample.offset.1, 0.0));
    let scale = egui::vec2(
        fin(sample.scale.0, 1.0).max(0.0),
        fin(sample.scale.1, 1.0).max(0.0),
    );
    let turn = fin(sample.rotation_deg, 0.0);
    let opacity = fin(sample.opacity, 1.0);

    first.rect = first.rect.translate(offset);
    let parent_center = first.rect.center();
    first.rect = egui::Rect::from_center_size(parent_center, first.rect.size() * scale);
    first.opacity = (first.opacity * opacity).clamp(0.0, 1.0);
    first.clip = sample.clip;
    let mirrored = first.flip_h != first.flip_v;
    // The mesh pass rotates first and mirrors after, so a mirrored item needs the
    // opposite sign to turn clockwise on screen, like its orbiting state extras.
    first.rotation += if mirrored { -turn } else { turn };
    // An earlier scale (a state's) is already in `rect`: the painter lays the content out at
    // `rect / scale`, so the scales multiply.
    let prior = first.anim.clone();
    let look = AnimLook {
        scale: (prior.scale.0 * scale.x, prior.scale.1 * scale.y),
        tint: sample.tint.or(prior.tint),
        mask: sample
            .mask
            .clone()
            .map(|mask| PlacedMask {
                mask,
                frame: first.rect,
                rotation: if mirrored {
                    -first.rotation
                } else {
                    first.rotation
                },
            })
            .or(prior.mask),
        state_scale: prior.state_scale,
    };
    first.anim = look.clone();

    for extra in rest {
        extra.rect = extra.rect.translate(offset);
        let rel_center = (extra.rect.center() - parent_center) * scale;
        let new_center = rotate_point(parent_center + rel_center, parent_center, turn);
        extra.rect = egui::Rect::from_center_size(new_center, extra.rect.size() * scale);
        extra.opacity = (extra.opacity * opacity).clamp(0.0, 1.0);
        extra.clip = sample.clip;
        extra.rotation += turn;
        extra.anim = look.clone();
    }
}

/// Take out of a reviewed question what gives the correct answer away: the answer
/// written under a row, outlined regions and the marks on choices the learner missed.
fn hide_correct_answers(items: &mut Vec<DrawItem>) {
    items.retain(|item| {
        !matches!(
            item.visual,
            Visual::CorrectAnswer { .. } | Visual::RegionOutline { .. }
        )
    });
    for item in items {
        let row = match &mut item.visual {
            Visual::ChoiceRow { mark, .. }
            | Visual::FillIn { mark, .. }
            | Visual::SequenceRow { mark, .. }
            | Visual::WordBankBlank { mark, .. }
            | Visual::MatchRow { mark, .. } => Some(mark),
            _ => None,
        };
        for mark in row.into_iter().chain(std::iter::once(&mut item.mark)) {
            if *mark == Some(ReviewMark::MissedCorrect) {
                *mark = None;
            }
        }
    }
}

/// Compose the question prompt and response rows. A question belongs to the
/// base layer, so a visible `hide_base_objects` layer hides it too.
fn push_question_items(
    player: &Player<'_>,
    slide: &Slide,
    base_hidden: bool,
    rest: bool,
    items: &mut Vec<DrawItem>,
) {
    let Some(question) = slide.question.as_ref() else {
        return;
    };
    if base_hidden {
        return;
    }
    let sample = if rest {
        coursecraft_logic::ObjectSample::IDENTITY
    } else {
        let Some(sample) = player.sample_question() else {
            return;
        };
        sample
    };
    let first = items.len();
    push_resting_question_items(player, slide, question, items);
    // The rows appear as one block over the question's frame.
    if sample != coursecraft_logic::ObjectSample::IDENTITY {
        let size = &player.course().slide_size;
        let frame = question.frame.map_or_else(
            || {
                egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(size.w as f32, size.h as f32),
                )
            },
            |f| egui::Rect::from_min_size(egui::pos2(f.x, f.y), egui::vec2(f.w, f.h)),
        );
        // Rows the author placed elsewhere animate with the block, so the block spans them.
        let placed = question.prompt_frame.is_some()
            || question.rows_frame.is_some()
            || question
                .choices
                .iter()
                .any(|c| c.frame.is_some() || c.object.is_some());
        let frame = if placed {
            items[first..]
                .iter()
                .fold(frame, |acc, item| acc.union(item.rect))
        } else {
            frame
        };
        let ga = std::sync::Arc::new(GroupAnim {
            id: QUESTION_ANIM_ID.to_owned(),
            frame,
            sample,
        });
        for item in items.iter_mut().skip(first) {
            item.group_anim = Some(ga.clone());
        }
    }
}

/// The question's items as they rest, whatever its place on the timeline.
fn push_resting_question_items(
    player: &Player<'_>,
    slide: &Slide,
    question: &Question,
    items: &mut Vec<DrawItem>,
) {
    let first = items.len();
    let reviewing = player.is_reviewing() && player.state().answers.contains_key(&slide.id);
    let choice_order = player.choice_order();
    let no_ring: BTreeSet<String> = question
        .choices
        .iter()
        .filter_map(|choice| choice.object.as_ref())
        .filter(|id| matches!(player.object_state(id), Some("selected" | "hidden")))
        .cloned()
        .collect();
    compose_question(
        &QuestionCompose {
            slide,
            slide_w: player.course().slide_size.w as f32,
            slide_h: player.course().slide_size.h as f32,
            question,
            sentence_ink: (question.kind == QuestionKind::WordBank)
                .then(|| coursecraft_course::word_bank_sentence_ink(player.course(), slide))
                .flatten(),
            selected: &player.state().selected,
            no_ring: &no_ring,
            choice_order: &choice_order,
            sequence: player.sequence_order(),
            text_entry: player.text_entry(),
            matches: &player.state().matches,
            word_bank_fills: &player.state().word_bank,
            word_bank_order: player.word_bank_order(),
            fill_placeholder: player.course().chrome_string("fillInPlaceholder"),
            decimal_comma: coursecraft_course::language_uses_decimal_comma(
                player.course().slides_language(),
            ),
            match_placeholder: player.course().chrome_string("choosePlaceholder"),
            reviewing,
            locked: player.question_locked(),
            answer_correct: player.state().answers.get(&slide.id).map(|a| a.correct),
            drops: reviewing.then_some(&player.state().drops),
            correct_answer: player.course().chrome_string("correctAnswer"),
            names_right: player.review_shows_correct(),
            dimmed: false,
        },
        items,
    );
    if reviewing && !player.review_shows_correct() {
        hide_correct_answers(items);
    }
    if let Some(own) = items.get_mut(first..) {
        set_question_owners(question, own);
    }
}

/// Say what each of the question's items stands on: the question itself, or the object the
/// author put it on.
fn set_question_owners(question: &Question, items: &mut [DrawItem]) {
    let on = |object: &Option<String>| {
        object
            .clone()
            .map_or(ItemOwner::Question, ItemOwner::Object)
    };
    let mut row = ItemOwner::Question;
    for item in items {
        match (&item.visual, &item.hit) {
            (
                Visual::ChoiceRow { object_backed, .. },
                Hit::Choice(id) | Hit::QuestionChrome(id),
            ) => {
                row = question
                    .choices
                    .iter()
                    .find(|choice| *object_backed && &choice.id == id)
                    .map_or(ItemOwner::Question, |choice| on(&choice.object));
            }
            (Visual::CorrectAnswer { .. }, _) if question.input_object.is_some() => {
                row = on(&question.input_object);
            }
            (Visual::RegionOutline { .. }, _) => row = on(&question.hotspot_image),
            _ => {}
        }
        item.owner.clone_from(&row);
    }
}

/// Whether `object` of the slide or of an open layer shows, whatever its place on the
/// timeline: what the phone layout keeps room for.
pub(crate) fn takes_room(player: &Player<'_>, object: &Object) -> bool {
    drawn_state(player, object) != "hidden" && !player.base_object_hidden(&object.id)
}

/// The item of `object` as it rests in its state, for the phone layout to measure.
pub(crate) fn resting_item(player: &Player<'_>, object: &Object) -> Option<DrawItem> {
    let mut item = compose_object_with_runtime(
        object,
        drawn_state(player, object),
        Some(&player.course().theme),
        player_input_value(player, object),
        false,
    )?;
    fill_item_variables(player, &mut item);
    Some(item)
}

/// The items of the slide's question as they rest, for the phone layout to measure.
pub(crate) fn resting_question_items(player: &Player<'_>) -> Vec<DrawItem> {
    let mut items = Vec::new();
    if let Some(slide) = player.current_slide()
        && let Some(question) = slide.question.as_ref()
    {
        push_resting_question_items(player, slide, question, &mut items);
        for item in &mut items {
            fill_item_variables(player, item);
        }
    }
    items
}

/// [`GroupAnim::id`] of the question's answer rows while they animate.
pub const QUESTION_ANIM_ID: &str = "question";

/// Compose the draw items for the current slide of `player` in bottom-to-top order.
///
/// Order:
/// 1. Base objects (bottom to top).
/// 2. Question prompt and choices (if a question exists on the slide).
/// 3. Objects on each visible layer, in layer order and bottom to top within each layer.
#[must_use]
pub fn compose(player: &Player<'_>) -> Vec<DrawItem> {
    compose_with_layers(player, None)
}

/// Compose the current slide at rest, with every object in its first state and no
/// timeline or learner state applied. Used by authoring views such as Phone view.
#[must_use]
pub fn compose_at_rest(player: &Player<'_>) -> Vec<DrawItem> {
    compose_inner(player, None, None, None, None, true)
}

/// Compose the draw items for the current slide of `player` in bottom-to-top
/// order, optionally overriding which layers are rendered.
#[must_use]
pub(crate) fn compose_with_layers(
    player: &Player<'_>,
    forced_layers: Option<&[String]>,
) -> Vec<DrawItem> {
    compose_inner(player, None, None, None, forced_layers, false)
}

/// Compose the draw items for the current slide of `player` in bottom-to-top
/// order, applying presentational `hover` and `down` state overrides for the
/// given hovered/pressed object ids.
#[must_use]
pub fn compose_with_pointer(
    player: &Player<'_>,
    hovered: Option<&str>,
    pressed: Option<&str>,
) -> Vec<DrawItem> {
    compose_inner(player, hovered, pressed, None, None, false)
}

/// Like [`compose_with_pointer`], easing the objects that set a `state_transition_ms` between
/// their looks on `tween`'s clock.
#[must_use]
pub fn compose_with_pointer_tween(
    player: &Player<'_>,
    hovered: Option<&str>,
    pressed: Option<&str>,
    tween: TweenCtx<'_>,
) -> Vec<DrawItem> {
    compose_inner(player, hovered, pressed, Some(tween), None, false)
}

/// The veil of spotlight `obj` at the player's clock, over the whole slide,
/// or `None` when it is not on screen. It never takes a press, so clicks
/// reach whatever is below (triggers.md › Spotlight).
fn spotlight_item(player: &Player<'_>, obj: &Object) -> Option<DrawItem> {
    let sample = player.sample_spotlight(&obj.id)?;
    let slide = crate::spotlight::slide_rect(player.course().slide_size);
    Some(DrawItem {
        hit: Hit::None,
        rect: slide,
        visual: Visual::Spotlight {
            sample,
            slide,
            object: obj.id.clone(),
        },
        dimmed: false,
        opacity: 1.0,
        clip: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        shadow: None,
        backdrop: None,
        glow: None,
        media_time_ms: None,
        links: Vec::new(),
        show_table_overflow: false,
        clip_rect: None,
        mark: None,
        is_state_extra: false,
        owner: Default::default(),
        anim: AnimLook::IDENTITY,
        group_anim: None,
        stretch: false,
    })
}

/// The spotlight's veil at rest ([`coursecraft_logic::spotlight_rest_sample`]), for the
/// authoring canvas where no player runs. Never hit, and never drawn (opacity 0): it only
/// keeps the spotlight's place in the drawing order, for the hole-outline hit test and for
/// the editor's timeline preview, which swaps it for the veil at the playhead
/// ([`coursecraft_logic::spotlight_timed_sample`]). A static slide shows no veil.
fn authoring_spotlight_item(course: &Course, slide: &Slide, obj: &Object) -> Option<DrawItem> {
    let (_, layer) = slide.object(&obj.id)?;
    let sample = coursecraft_logic::spotlight_rest_sample(slide, layer, obj, course.slide_size)?;
    let rect = crate::spotlight::slide_rect(course.slide_size);
    Some(DrawItem {
        hit: Hit::None,
        rect,
        visual: Visual::Spotlight {
            sample,
            slide: rect,
            object: obj.id.clone(),
        },
        dimmed: false,
        opacity: 0.0,
        clip: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        shadow: None,
        backdrop: None,
        glow: None,
        media_time_ms: None,
        links: Vec::new(),
        show_table_overflow: false,
        clip_rect: None,
        mark: None,
        is_state_extra: false,
        owner: Default::default(),
        anim: AnimLook::IDENTITY,
        group_anim: None,
        stretch: false,
    })
}

fn compose_inner(
    player: &Player<'_>,
    hovered: Option<&str>,
    pressed: Option<&str>,
    tween: Option<TweenCtx<'_>>,
    forced_layers: Option<&[String]>,
    rest: bool,
) -> Vec<DrawItem> {
    crate::font::note_course_fonts(player.course());
    let Some(slide) = player.current_slide() else {
        return Vec::new();
    };
    let hovered = hovered.map(|id| player.interactive_group_of(id).unwrap_or(id));
    let pressed = pressed.map(|id| player.interactive_group_of(id).unwrap_or(id));

    let mut items = Vec::new();
    let mut filled: Vec<std::ops::Range<usize>> = Vec::new();
    let base_hidden = match forced_layers {
        None => player.base_objects_hidden(),
        Some(requested) => slide
            .layers
            .iter()
            .any(|layer| requested.iter().any(|id| id == &layer.id) && layer.hide_base_objects),
    };

    // 0. The slide's gradient or picture background, then its layers, under everything.
    items.extend(background_item(player.course(), slide));
    items.extend(background_layer_items(
        player.course(),
        slide,
        slide.master.as_deref(),
    ));
    set_owner(&mut items, &ItemOwner::Background);

    // 1. Master objects, under everything. They animate on the slide's base
    // timeline, are hidden when they start hidden (`start_state`) or after exit,
    // and never take a press.
    let theme = Some(&player.course().theme);
    push_master_items(
        player.course(),
        Some(player),
        slide,
        None,
        theme,
        false,
        false,
        rest,
        &mut items,
        Some(&mut filled),
    );

    // 2. Base objects
    let mut group_cache = std::collections::HashMap::new();
    push_base_items(
        player,
        slide,
        base_hidden,
        forced_layers,
        hovered,
        pressed,
        tween,
        rest,
        &mut items,
        &mut filled,
        &mut group_cache,
    );

    // Drag items sit above every other base object (drop targets included), so a
    // dropped item is never hidden behind the target it landed on. When a target's
    // label would be covered by a dropped item, the label and its soft backing pill
    // move just outside the target instead — directly above the target's frame,
    // centred on it and clamped inside the slide, or directly below when there is
    // no room above — so both labels stay fully readable. The label moves only
    // while a drag item overlaps it, so an empty target keeps its label where the
    // author put it, and a text that mostly lies outside the target (a passage with
    // the targets as blanks) is not its label and never moves. Drag items draw above everything, so an item still wins
    // wherever it happens to overlap a moved label.
    if !base_hidden
        && let Some(q) = &slide.question
        && q.kind == coursecraft_course::QuestionKind::DragDrop
    {
        let (slide_w, slide_h) = finite_slide(
            player.course().slide_size.w as f32,
            player.course().slide_size.h as f32,
        );
        let target_rects: Vec<egui::Rect> = q
            .drop_targets
            .iter()
            .filter_map(|id| {
                items
                    .iter()
                    .find(|i| !i.is_state_extra && matches!(&i.hit, Hit::Object(hit) if hit == id))
                    .map(|i| i.rect)
                    .or_else(|| {
                        slide.objects.iter().find(|o| &o.id == id).and_then(|o| {
                            let state = player
                                .object_state(&o.id)
                                .unwrap_or_else(|| o.start_state());
                            validate_frame(&o.resolved_frame(state))
                        })
                    })
            })
            .collect();
        let is_drag_item = |item: &DrawItem| matches!(&item.hit, Hit::Object(id) | Hit::DragItem(id) if q.drag_items.iter().any(|d| &d.item == id));
        let drag_rects: Vec<egui::Rect> = items
            .iter()
            .filter(|item| is_drag_item(item))
            .map(|item| item.rect)
            .collect();
        let is_target_label = |item: &DrawItem| {
            !item.is_state_extra
                && matches!(item.hit, Hit::Object(_))
                && matches!(item.visual, Visual::Text { .. })
                && target_rects
                    .iter()
                    .any(|target| is_label_of(item.rect, *target))
                && drag_rects.iter().any(|drag| drag.intersects(item.rect))
        };
        let (drag, rest): (Vec<_>, Vec<_>) = items.into_iter().partition(|i| is_drag_item(i));
        let (labels, others): (Vec<_>, Vec<_>) = rest.into_iter().partition(|i| is_target_label(i));
        items = others;
        for mut label in labels {
            if let Some(pill_rect) = target_rects
                .iter()
                .find(|target| is_label_of(label.rect, **target))
                .and_then(|target| moved_label_rect(label.rect, *target, slide_w, slide_h))
            {
                // While it is out of the way the label is chrome: the item it was
                // covering keeps the press.
                label.hit = Hit::None;
                label.rect = pill_rect.shrink2(LABEL_PAD);
            }
            if let Visual::Text { runs, .. } = &mut label.visual {
                for run in runs {
                    run.color = egui::Color32::from_rgb(0x1D, 0x1D, 0x1F);
                }
            }
            let clip = label.clip;
            let pill = DrawItem {
                hit: Hit::None,
                rect: label.rect.expand2(LABEL_PAD),
                visual: Visual::Shape {
                    fx: Default::default(),
                    shape: coursecraft_course::ShapeKind::RoundedRectangle,
                    adjust: Vec::new(),
                    fill: egui::Color32::from_rgba_unmultiplied(255, 255, 255, 217),
                    fill_style: None,
                    outline: None,
                    text: None,
                    hover_fill: None,
                    down_fill: None,
                    down_has_fill_style: false,
                    disabled: true,
                },
                dimmed: label.dimmed,
                opacity: label.opacity,
                clip,
                rotation: 0.0,
                flip_h: false,
                flip_v: false,
                shadow: None,
                backdrop: None,
                glow: None,
                media_time_ms: None,
                links: Vec::new(),
                show_table_overflow: false,
                clip_rect: None,
                mark: None,
                is_state_extra: false,
                owner: label.owner.clone(),
                anim: AnimLook::IDENTITY,
                group_anim: None,
                stretch: false,
            };
            items.push(pill);
            items.push(label);
        }
        items.extend(drag);
    }

    // 2. Question prompt + response rows
    push_question_items(player, slide, base_hidden, rest, &mut items);

    // 3. Visible layers in order (or only the requested layers when forced)
    let mut layers_start = items.len();
    push_layer_items(
        player,
        slide,
        forced_layers,
        hovered,
        pressed,
        tween,
        rest,
        &mut items,
        &mut filled,
        &mut group_cache,
    );

    for (at, item) in items.iter_mut().enumerate() {
        // Objects' items were filled in before their animation sequence split them.
        if !filled.iter().any(|range| range.contains(&at)) {
            fill_item_variables(player, item);
        }
    }

    retarget_question_hits(player, &mut items);
    retarget_choice_object_hits(player, &mut items);
    retarget_review_hits(player, &mut items);
    retarget_locked_answer_hits(player, &mut items);
    if !base_hidden {
        layers_start = push_hotspot_markers(player, &mut items, layers_start);
    }
    // Before `apply_panels`, which may insert scrollbar copies and so move the
    // index where the layer items start.
    raise_dropped_drag_items(player, slide, base_hidden, layers_start, &mut items);
    raise_dropped_objects(player, slide, layers_start, &mut items);
    apply_panels(player, slide, &mut items, layers_start);
    remap_interactive_group_hits(player, &mut items);
    ground_charts(
        player.course(),
        slide,
        &AuthoringPreviewOverride::default(),
        &mut items,
    );
    items
}

/// A drag item that has been dropped paints and takes presses above the
/// question prompt and its response rows, so a learner can pick it up again.
/// It stays below every visible layer (a feedback popup still covers it).
/// `layers_start` is the index of the first layer item.
fn raise_dropped_drag_items(
    player: &Player<'_>,
    slide: &Slide,
    base_hidden: bool,
    layers_start: usize,
    items: &mut Vec<DrawItem>,
) {
    if base_hidden {
        return;
    }
    let Some(q) = &slide.question else { return };
    if q.kind != coursecraft_course::QuestionKind::DragDrop {
        return;
    }
    let is_dropped = |item: &DrawItem| {
        matches!(&item.hit, Hit::Object(id) | Hit::DragItem(id)
            if q.drag_items.iter().any(|d| &d.item == id) && player.state().drops.contains_key(id.as_str()))
    };
    let split = layers_start.min(items.len());
    if !items[..split].iter().any(is_dropped) {
        return;
    }
    let layer_items = items.split_off(split);
    let (dropped, rest): (Vec<_>, Vec<_>) = std::mem::take(items).into_iter().partition(is_dropped);
    *items = rest;
    items.extend(dropped);
    items.extend(layer_items);
}

/// A draggable object left on one of its targets paints and takes presses just above that
/// target. It keeps its place among the other objects, and never leaves the base slide or the
/// layers for the other. `layers_start` is the index of the first layer item.
fn raise_dropped_objects(
    player: &Player<'_>,
    slide: &Slide,
    layers_start: usize,
    items: &mut Vec<DrawItem>,
) {
    if player.state().object_positions.is_empty() {
        return;
    }
    let of = |item: &DrawItem, id: &str| matches!(&item.owner, ItemOwner::Object(o) if o == id);
    let split = layers_start.min(items.len());
    let mut dropped: Vec<(usize, &str, &[String])> = player
        .state()
        .object_positions
        .keys()
        .filter_map(|id| {
            let drag = slide.object(id)?.0.drag.as_ref()?;
            let at = items.iter().position(|item| of(item, id))?;
            Some((at, id.as_str(), drag.targets.as_slice()))
        })
        .collect();
    // The topmost goes first, so that two objects on one target keep their order.
    dropped.sort_by_key(|(at, ..)| std::cmp::Reverse(*at));
    for (_, id, targets) in dropped {
        let Some(at) = items.iter().position(|item| of(item, id)) else {
            continue;
        };
        let Some(centre) = items.get(at).map(|item| item.rect.center()) else {
            continue;
        };
        let above = items.iter().enumerate().rposition(|(index, item)| {
            index > at
                && (index < split) == (at < split)
                && targets
                    .iter()
                    .any(|target| target != id && of(item, target))
                && item.rect.contains(centre)
        });
        let Some(above) = above else { continue };
        let tail = items.split_off(above + 1);
        let (own, rest): (Vec<_>, Vec<_>) = std::mem::take(items)
            .into_iter()
            .partition(|item| of(item, id));
        *items = rest;
        items.extend(own);
        items.extend(tail);
    }
}

/// Replace `%Name%` tokens in every text a draw item carries with the variable's value.
fn fill_item_variables(player: &Player<'_>, item: &mut DrawItem) {
    match &mut item.visual {
        // Answer review shows what was submitted, whatever the variable holds now.
        Visual::TextEntry { text, .. } => {
            if let Hit::Object(id) = &item.hit
                && let Some(submitted) = player.reviewed_input_text(id)
            {
                *text = submitted.to_owned();
            }
        }
        Visual::Text { runs, .. } => {
            for run in runs {
                run.text = player.display_text(&run.text);
            }
        }
        Visual::Button { label, runs, .. } => {
            if runs.is_empty() {
                *label = player.display_text(label);
            } else {
                for run in runs.iter_mut() {
                    run.text = player.display_text(&run.text);
                }
                *label = runs.iter().map(|r| r.text.as_str()).collect();
            }
        }
        Visual::Shape {
            text: Some(text), ..
        } => {
            for run in &mut text.runs {
                run.text = player.display_text(&run.text);
            }
        }
        Visual::Path(path) => {
            if let Some(text) = &mut path.text {
                for run in &mut text.runs {
                    run.text = player.display_text(&run.text);
                }
            }
        }
        Visual::Table(table) => {
            for row in &mut table.rows {
                for cell in &mut row.cells {
                    for run in &mut cell.text.runs {
                        run.text = player.display_text(&run.text);
                    }
                }
            }
        }
        Visual::Chart(chart) => {
            if let Some(title) = &mut chart.title {
                *title = player.display_text(title);
            }
            if let Some(axis) = &mut chart.category_axis_title {
                *axis = player.display_text(axis);
            }
            if let Some(axis) = &mut chart.value_axis_title {
                *axis = player.display_text(axis);
            }
            for cat in &mut chart.categories {
                *cat = player.display_text(cat);
            }
            for series in &mut chart.series {
                series.name = player.display_text(&series.name);
            }
            chart.rtl = crate::chrome::player_is_rtl(player);
            chart.number_marks =
                coursecraft_course::ChartNumberMarks::of(player.course().slides_language());
            chart.no_positive_label = player
                .course()
                .chrome_string("chartNoPositiveData")
                .to_owned();
        }
        Visual::Prompt { text, .. } => *text = player.display_text(text),
        Visual::ChoiceRow { text, .. } => *text = player.display_text(text),
        Visual::SequenceRow { text, .. } => *text = player.display_text(text),
        // A fill-in's accepted answers are compared as written, so they are shown so.
        Visual::CorrectAnswer { text }
            if !player.current_slide().is_some_and(|slide| {
                slide
                    .question
                    .as_ref()
                    .is_some_and(|q| q.kind == QuestionKind::FillIn)
            }) =>
        {
            *text = player.display_text(text);
        }
        Visual::Marker { title, body, .. } => {
            *title = player.display_text(title);
            for run in body {
                run.text = player.display_text(&run.text);
            }
        }
        Visual::Hotspot { label, .. } => *label = player.display_text(label),
        Visual::MatchRow { left, value, .. } => {
            *left = player.display_text(left);
            *value = player.display_text(value);
        }
        Visual::WordBankText { text, .. } => *text = player.display_text(text),
        Visual::WordBankWord { word, .. } => *word = player.display_text(word),
        Visual::WordBankBlank {
            word: Some(word), ..
        } => {
            *word = player.display_text(word);
        }
        // Fill-in keeps the learner's raw entry. Sequence buttons have no text.
        _ => {}
    }
}

/// Remap member hits to their owning interactive group id so pointer hover,
/// press, click, and highlight treat all members as one hit target.
fn remap_interactive_group_hits(player: &Player<'_>, items: &mut [DrawItem]) {
    for item in items {
        if let Hit::Object(member_id) = &item.hit
            && let Some(group_id) = player.interactive_group_of(member_id)
        {
            item.hit = Hit::Object(group_id.to_owned());
        }
    }
}

/// Shift and clip scrolling-panel children, update panel scrollbars, and put
/// open markers above everything else.
///
/// `layers_start` is the index of the first layer item: an open base marker draws
/// above the base objects but below the layers.
fn apply_panels(
    player: &Player<'_>,
    slide: &Slide,
    items: &mut Vec<DrawItem>,
    layers_start: usize,
) {
    let panel_rects: Vec<(String, egui::Rect)> = items
        .iter()
        .filter_map(|item| {
            if !item.is_state_extra
                && matches!(item.visual, Visual::ScrollPanel { .. })
                && let Hit::Object(id) = &item.hit
            {
                Some((id.clone(), item.rect))
            } else {
                None
            }
        })
        .collect();

    for item in items.iter_mut() {
        let Hit::Object(id) = &item.hit else {
            continue;
        };
        let Some((object, _)) = slide.object(id) else {
            continue;
        };
        let Some(panel_id) = object.panel.as_deref() else {
            continue;
        };
        let Some((panel, _)) = slide.object(panel_id) else {
            continue;
        };
        let Some(panel_rect) = panel_rects
            .iter()
            .find(|(id, _)| id == panel_id)
            .map(|(_, rect)| *rect)
            .or_else(|| {
                let state = player
                    .object_state(panel_id)
                    .unwrap_or_else(|| panel.start_state());
                validate_frame(&panel.resolved_frame(state))
            })
        else {
            continue;
        };
        let offset = player.panel_offset(panel_id);
        if offset.abs() > f32::EPSILON {
            item.rect = item.rect.translate(egui::vec2(0.0, -offset));
            // A shaped reveal is placed on the frame, so it scrolls with it.
            if let Some(mask) = &mut item.anim.mask {
                mask.frame = mask.frame.translate(egui::vec2(0.0, -offset));
            }
        }
        item.clip_rect = Some(match item.clip_rect {
            Some(existing) => existing.intersect(panel_rect),
            None => panel_rect,
        });
    }

    for item in items.iter_mut() {
        let Hit::Object(id) = &item.hit else {
            continue;
        };
        let Some((object, _)) = slide.object(id) else {
            continue;
        };
        if let Visual::Text { scroll, .. } = &mut item.visual {
            // A click on a member of an interactive group is the group's, so its text keeps still.
            if player.interactive_group_of(id).is_some() {
                *scroll = None;
            } else if let Some(scroll) = scroll {
                scroll.offset = player.panel_offset(id);
            }
            continue;
        }
        let ObjectKind::ScrollPanel { .. } = object.kind else {
            continue;
        };
        let offset = player.panel_offset(id);
        if let Visual::ScrollPanel {
            content_height,
            bar,
            offset: visual_offset,
            thumb,
            authoring,
            ..
        } = &mut item.visual
        {
            *visual_offset = offset;
            *thumb = if *authoring {
                None
            } else {
                scroll_panel_thumb(item.rect, *content_height, offset, *bar)
            };
        }
    }

    // Open marker labels draw above every other object of their own layer: a base
    // marker stays below the layers, a layer's marker above that layer, and open
    // markers from layers behind a dialog scrim stay below the scrim.
    let scrim_at = items
        .iter()
        .position(|item| matches!(item.visual, Visual::DialogScrim { .. }));
    let (
        mut head,
        mut base_open,
        mut below_scrim,
        mut below_scrim_open,
        mut above_scrim,
        mut above_scrim_open,
    ) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    for (at, item) in items.drain(..).enumerate() {
        let open = matches!(&item.visual, Visual::Marker { open: true, .. });
        if at < layers_start {
            if open {
                base_open.push(item);
            } else {
                head.push(item);
            }
        } else if scrim_at.is_some_and(|scrim| at < scrim) {
            if open {
                below_scrim_open.push(item);
            } else {
                below_scrim.push(item);
            }
        } else if open {
            above_scrim_open.push(item);
        } else {
            above_scrim.push(item);
        }
    }
    head.append(&mut base_open);
    head.append(&mut below_scrim);
    head.append(&mut below_scrim_open);
    head.append(&mut above_scrim);
    head.append(&mut above_scrim_open);
    *items = head;

    // A panel's scrollbar is chrome: draw a copy right above the panel's last child
    // so the children cannot cover it, and whatever lies above the panel (a layer,
    // say) still covers it. The copy takes no hits; the panel item behind it keeps
    // the wheel and drag targets.
    let mut scrollbars: Vec<(usize, DrawItem)> = Vec::new();
    for (at, item) in items.iter().enumerate() {
        let (Visual::ScrollPanel { thumb: Some(_), .. }, Hit::Object(panel_id)) =
            (&item.visual, &item.hit)
        else {
            continue;
        };
        let last_child = items
            .iter()
            .enumerate()
            .rev()
            .find(|(_, other)| {
                matches!(&other.hit, Hit::Object(id)
                    if slide.object(id).is_some_and(|(object, _)| object.panel.as_deref() == Some(panel_id.as_str())))
            })
            .map_or(at, |(index, _)| index.max(at));
        let mut chrome = item.clone();
        chrome.hit = Hit::None;
        scrollbars.push((last_child + 1, chrome));
    }
    // Insert from the back so earlier positions stay valid.
    for (position, chrome) in scrollbars.into_iter().rev() {
        items.insert(position.min(items.len()), chrome);
    }
}

/// Whether a text is a drop target's label: at least half of it lies on the target.
/// A passage with the targets as blanks in it is not, so it never moves.
fn is_label_of(text: egui::Rect, target: egui::Rect) -> bool {
    let shared = text.intersect(target);
    shared.is_positive() && shared.area() * 2.0 >= text.area()
}

/// The pill rect for a target label moved out of its target's way: directly above
/// the target's frame, centred on it and clamped inside the slide, or directly
/// below when there is no room above. Returns `None` for hostile geometry, which
/// leaves the label where the author put it.
fn moved_label_rect(
    label: egui::Rect,
    target: egui::Rect,
    slide_w: f32,
    slide_h: f32,
) -> Option<egui::Rect> {
    const GAP: f32 = 4.0;
    if !slide_w.is_finite() || !slide_h.is_finite() {
        return None;
    }
    let size = label.size() + LABEL_PAD * 2.0;
    if !size.x.is_finite() || !size.y.is_finite() || size.x <= 0.0 || size.y <= 0.0 {
        return None;
    }
    let centre_x = target.center().x;
    if !centre_x.is_finite() {
        return None;
    }
    let above = target.top() - GAP - size.y;
    let below = target.bottom() + GAP;
    let top = if above.is_finite() && above >= 0.0 {
        above
    } else {
        below
    };
    let max_x = (slide_w - size.x).max(0.0);
    let max_y = (slide_h - size.y).max(0.0);
    let x = coursecraft_course::safe_clamp(centre_x - size.x * 0.5, 0.0, max_x);
    Some(egui::Rect::from_min_size(
        egui::pos2(x, coursecraft_course::safe_clamp(top, 0.0, max_y)),
        size,
    ))
}

fn question_response_locked(player: &Player<'_>, slide: &Slide, question: &Question) -> bool {
    player.question_closed()
        || player.state().answers.get(&slide.id).is_some_and(|answer| {
            answer.correct || (question.attempts != 0 && answer.attempts >= question.attempts)
        })
}

/// While an unlocked hotspot or drag-and-drop question is showing, retarget the
/// image and the drag items so the pointer starts a marker or a drag instead of a click.
fn retarget_question_hits(player: &Player<'_>, items: &mut [DrawItem]) {
    let Some(slide) = player.current_slide() else {
        return;
    };
    let Some(question) = slide.question.as_ref() else {
        return;
    };
    if question_response_locked(player, slide, question) {
        return;
    }
    match question.kind {
        QuestionKind::Hotspot => {
            let Some(id) = question.hotspot_image.clone() else {
                return;
            };
            for item in items {
                if item.hit == Hit::Object(id.clone()) {
                    item.hit = Hit::HotspotImage;
                }
            }
        }
        QuestionKind::DragDrop => {
            let ids: Vec<&str> = question
                .drag_items
                .iter()
                .map(|d| d.item.as_str())
                .collect();
            for item in items.iter_mut() {
                let next = match &item.hit {
                    Hit::Object(id) if ids.contains(&id.as_str()) => Some(id.clone()),
                    _ => None,
                };
                if let Some(id) = next {
                    item.hit = Hit::DragItem(id);
                }
            }
        }
        _ => {}
    }
}

/// A choice backed by a text or button object: a click on the object picks the answer,
/// so the object's own hit becomes that choice's.
fn retarget_choice_object_hits(player: &Player<'_>, items: &mut [DrawItem]) {
    let Some(slide) = player.current_slide() else {
        return;
    };
    let Some(question) = slide.question.as_ref() else {
        return;
    };
    if !coursecraft_course::question_layout::kind_has_placeable_choices(question.kind) {
        return;
    }
    for choice in &question.choices {
        let Some(object) = choice.object.as_deref() else {
            continue;
        };
        for item in items.iter_mut() {
            if matches!(&item.hit, Hit::Object(id) if id == object) {
                item.hit = Hit::Choice(choice.id.clone());
            }
        }
    }
}

/// While reviewing, nothing in a question takes a real interaction: every
/// response hit becomes chrome so a click sends no input.
fn retarget_review_hits(player: &Player<'_>, items: &mut [DrawItem]) {
    if !player.is_reviewing() {
        return;
    }
    let question = player.current_slide().and_then(|s| s.question.as_ref());
    let hotspot_image = question.and_then(|q| q.hotspot_image.clone());
    let drag_items: Vec<String> = question
        .map(|q| q.drag_items.iter().map(|d| d.item.clone()).collect())
        .unwrap_or_default();
    for item in items {
        item.hit = match &item.hit {
            Hit::Choice(id) | Hit::DragItem(id) => Hit::QuestionChrome(id.clone()),
            Hit::WordBankBlank(blank) => Hit::QuestionChrome(format!("word-bank-blank-{blank}")),
            Hit::WordBankWord(bank) => Hit::QuestionChrome(format!("word-bank-word-{bank}")),
            Hit::SequenceMove { choice, .. } => Hit::QuestionChrome(choice.clone()),
            Hit::HotspotImage => Hit::QuestionChrome("hotspot".to_owned()),
            Hit::Object(id) if Some(id) == hotspot_image.as_ref() => {
                Hit::QuestionChrome("hotspot".to_owned())
            }
            Hit::Object(id) if drag_items.contains(id) => Hit::QuestionChrome(id.clone()),
            other => other.clone(),
        };
    }
}

/// Submitted answers still occlude the slide but no longer take clicks.
fn retarget_locked_answer_hits(player: &Player<'_>, items: &mut [DrawItem]) {
    if !player.question_locked() {
        return;
    }
    for item in items {
        item.hit = match &item.hit {
            Hit::Choice(id) | Hit::SequenceMove { choice: id, .. } => {
                Hit::QuestionChrome(id.clone())
            }
            Hit::WordBankBlank(blank) => Hit::QuestionChrome(format!("word-bank-blank-{blank}")),
            Hit::WordBankWord(bank) => Hit::QuestionChrome(format!("word-bank-word-{bank}")),
            _ => continue,
        };
    }
}

/// Put the learner's hotspot markers on the slide, under its layers, which start at
/// `layers_start`. Returns where the layers start now.
fn push_hotspot_markers(
    player: &Player<'_>,
    items: &mut Vec<DrawItem>,
    layers_start: usize,
) -> usize {
    let Some(slide) = player.current_slide() else {
        return layers_start;
    };
    let Some(question) = slide.question.as_ref() else {
        return layers_start;
    };
    if question.kind != QuestionKind::Hotspot {
        return layers_start;
    }
    let start = layers_start.min(items.len());
    let layers = items.split_off(start);
    for (x, y) in &player.state().hotspot_markers {
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        push_item(
            items,
            Hit::None,
            egui::Rect::from_center_size(egui::pos2(*x, *y), egui::vec2(24.0, 24.0)),
            Visual::HotspotMarker,
            false,
        );
        if let Some(marker) = items.last_mut()
            && let Some(image) = &question.hotspot_image
        {
            marker.owner = ItemOwner::Object(image.clone());
        }
    }
    let layers_start = items.len();
    items.extend(layers);
    layers_start
}

/// Compose the draw items for authoring a slide.
///
/// Unlike [`compose`], this does not require a running [`Player`], ignores object timing,
/// displays objects whose initial state is `"hidden"` (marking them as dimmed), and dims
/// base items when a valid `focus_layer` is provided.
#[must_use]
pub fn compose_authoring(
    course: &Course,
    slide: &Slide,
    focus_layer: Option<&str>,
) -> Vec<DrawItem> {
    compose_authoring_layers(course, slide, focus_layer, &[], true)
}

/// Compose authoring items with extra, unfocused layers visible.
///
/// Every layer draws in authored order (`slide.layers` runs back to front), with
/// the focused layer in its own place. Ids in `extra_layers` draw dimmed and take
/// no hits, so authors can line a layer up against the others without selecting
/// their objects. `dim_others` false leaves the base, master and question
/// undimmed while a standard layer is focused; editing a dialog layer always
/// dims everything outside it under a scrim.
#[must_use]
pub fn compose_authoring_layers(
    course: &Course,
    slide: &Slide,
    focus_layer: Option<&str>,
    extra_layers: &[String],
    dim_others: bool,
) -> Vec<DrawItem> {
    compose_authoring_layers_opts(course, slide, focus_layer, extra_layers, dim_others, true)
}

/// Borrowed authoring-time preview overrides applied without cloning `Course` or `Slide`.
#[derive(Debug, Clone, Copy, Default)]
pub struct AuthoringPreviewOverride<'a> {
    pub theme: Option<&'a coursecraft_course::Theme>,
    pub master: Option<Option<&'a str>>,
    pub text_style: Option<(&'a coursecraft_course::NamedTextStyle, &'a [String])>,
    pub active_state: Option<(&'a str, &'a str)>,
}

/// The slide's gradient, picture or pattern background as a rectangle over the slide,
/// drawn first: over the background colour and under the master's objects. It takes no
/// press, is not focusable and has no accessibility node. `None` when the slide (and,
/// without a colour of its own, its master) has no `background_fill`, or the fill cannot
/// draw (a picture without a source, fewer than two usable gradient stops).
#[must_use]
pub fn background_item(course: &Course, slide: &Slide) -> Option<DrawItem> {
    background_item_with_master(course, slide, slide.master.as_deref())
}

fn background_item_with_master(
    course: &Course,
    slide: &Slide,
    master: Option<&str>,
) -> Option<DrawItem> {
    let fill = course.slide_background_fill_with_master(slide, master)?;
    let fill_style = resolve_fill_style(fill)?;
    full_slide_item(course, egui::Color32::TRANSPARENT, Some(fill_style))
}

/// The slide's background layers, bottom to top, drawn right after [`background_item`] and
/// like it: rectangles over the slide that take no press and have no accessibility node. A
/// layer that cannot draw is left out.
#[must_use]
pub fn background_layer_items(
    course: &Course,
    slide: &Slide,
    master: Option<&str>,
) -> Vec<DrawItem> {
    course
        .slide_background_layers_with_master(slide, master)
        .iter()
        .filter(|layer| layer.is_visible())
        .filter_map(|layer| {
            let (color, fill_style) = match &layer.fill_style {
                Some(fill) => (egui::Color32::TRANSPARENT, Some(resolve_fill_style(fill)?)),
                None => (crate::color::parse_color(&layer.color)?, None),
            };
            let mut item = full_slide_item(course, color, fill_style)?;
            item.opacity = layer.opacity.clamp(0.0, 1.0);
            Some(item)
        })
        .collect()
}

/// A rectangle over the whole slide that takes no press.
fn full_slide_item(
    course: &Course,
    fill: egui::Color32,
    fill_style: Option<ResolvedFill>,
) -> Option<DrawItem> {
    let (slide_w, slide_h) = finite_slide(course.slide_size.w as f32, course.slide_size.h as f32);
    let mut items = Vec::with_capacity(1);
    push_item(
        &mut items,
        Hit::None,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(slide_w, slide_h)),
        Visual::Shape {
            fx: Default::default(),
            shape: coursecraft_course::ShapeKind::Rectangle,
            adjust: Vec::new(),
            fill,
            fill_style,
            outline: None,
            text: None,
            hover_fill: None,
            down_fill: None,
            down_has_fill_style: false,
            disabled: true,
        },
        false,
    );
    items.pop()
}

/// The background color a slide draws with under an authoring preview override.
#[must_use]
pub fn slide_background_with_override<'a>(
    course: &'a Course,
    slide: &'a Slide,
    ov: &AuthoringPreviewOverride<'a>,
) -> &'a coursecraft_course::Color {
    let master_id = ov.master.unwrap_or(slide.master.as_deref());
    slide
        .background
        .as_ref()
        .or_else(|| {
            master_id
                .map_or_else(Vec::new, |id| course.master_chain(id))
                .into_iter()
                .rev()
                .find_map(|master| master.background.as_ref())
        })
        .unwrap_or_else(|| ov.theme.map_or(&course.theme.background, |t| &t.background))
}

fn compose_authoring_object(
    course: &Course,
    slide: &Slide,
    obj: &Object,
    theme: Option<&coursecraft_course::Theme>,
    text_style: Option<(&coursecraft_course::NamedTextStyle, &[String])>,
    active_state: Option<(&str, &str)>,
) -> Vec<DrawItem> {
    // A placeholder object composes to nothing: the editor canvas draws its
    // dashed hint (and, in Master View, its kind label) itself.
    if obj.is_placeholder() {
        return Vec::new();
    }
    // The veil keeps its place but draws only on the timeline, and never takes a hit.
    if matches!(obj.kind, ObjectKind::Spotlight { .. }) {
        if obj.editor_hidden {
            return Vec::new();
        }
        return authoring_spotlight_item(course, slide, obj)
            .into_iter()
            .collect();
    }
    let state = active_state
        .filter(|(id, _)| *id == obj.id)
        .map_or(obj.initial_state.as_str(), |(_, st)| st);
    let mut items = if let Some((style, target_ids)) = text_style
        && matches!(obj.kind, ObjectKind::Text { .. })
        && target_ids.iter().any(|id| id == &obj.id)
    {
        let mut temp = obj.clone();
        coursecraft_course::apply_named_style(&mut temp.kind, style, false);
        compose_object_items(&temp, state, theme, course_input_value(course, &temp))
    } else {
        compose_object_items(obj, state, theme, course_input_value(course, obj))
    };
    for item in &mut items {
        stamp_authoring_chart_context(course, item);
    }
    items
}

/// Turn the control bars drawn on videos of the canvas the way the player's controls read,
/// which its language decides and not that of the slides. For items composed without the
/// course.
pub fn mirror_video_bars(course: &Course, items: &mut [DrawItem]) {
    let rtl = crate::chrome::course_is_rtl(course);
    for item in items {
        if let Visual::Video { bar_rtl, .. } = &mut item.visual {
            *bar_rtl = rtl;
        }
    }
}

/// Like [`compose_authoring_layers`], with `show_base` controlling whether the
/// master slide, base objects, question chrome and draw card are included.
#[must_use]
pub fn compose_authoring_layers_opts(
    course: &Course,
    slide: &Slide,
    focus_layer: Option<&str>,
    extra_layers: &[String],
    dim_others: bool,
    show_base: bool,
) -> Vec<DrawItem> {
    compose_authoring_layers_with_override(
        course,
        slide,
        focus_layer,
        extra_layers,
        dim_others,
        show_base,
        &AuthoringPreviewOverride::default(),
    )
}

/// Like [`compose_authoring_layers_opts`], applying `ov` without cloning `Course` or `Slide`.
#[must_use]
pub fn compose_authoring_layers_with_override(
    course: &Course,
    slide: &Slide,
    focus_layer: Option<&str>,
    extra_layers: &[String],
    dim_others: bool,
    show_base: bool,
    ov: &AuthoringPreviewOverride<'_>,
) -> Vec<DrawItem> {
    crate::font::note_course_fonts(course);
    let mut items = Vec::new();
    let focused_layer = focus_layer.and_then(|id| slide.layer(id));
    let has_focus_layer = focused_layer.is_some();
    let editing_dialog = focused_layer.is_some_and(coursecraft_course::Layer::is_dialog);
    let hide_base = !show_base || focused_layer.is_some_and(|layer| layer.hide_base_objects);
    // With the base hidden there is nothing to dim; masters stay. Editing a
    // dialog layer always dims what is not on it, whether or not `dim_others` is set.
    let dim_base = has_focus_layer && (dim_others || editing_dialog) && !hide_base;
    let resolved_theme = ov.theme.unwrap_or(&course.theme);
    let theme = Some(resolved_theme);

    // 1. The slide's gradient or picture background, then the master objects, under
    // everything. They dim with the base objects when a layer is focused and never
    // take a press.
    if show_base {
        let master = ov.master.unwrap_or(slide.master.as_deref());
        for mut item in background_item_with_master(course, slide, master)
            .into_iter()
            .chain(background_layer_items(course, slide, master))
        {
            item.dimmed = dim_base;
            items.push(item);
        }
        push_master_items(
            course, None, slide, ov.master, theme, true, dim_base, false, &mut items, None,
        );
    }

    // 2. Base objects
    if !hide_base {
        for obj in &slide.objects {
            if focused_layer.is_some_and(|layer| layer.hides_base_object(&obj.id)) {
                continue;
            }
            let mut obj_items =
                compose_authoring_object(course, slide, obj, theme, ov.text_style, ov.active_state);
            let is_hidden_state = ov
                .active_state
                .filter(|(id, _)| *id == obj.id)
                .map_or(obj.initial_state == "hidden", |(_, st)| st == "hidden");
            for item in &mut obj_items {
                item.dimmed = item.dimmed || dim_base || is_hidden_state;
            }
            items.extend(obj_items);
        }
    }

    // 2. Question prompt + response rows (static; no learner interaction)
    let preview = ov
        .master
        .filter(|_| slide.question.is_some())
        .map(|master| {
            let mut preview = slide.clone();
            preview.master = master.map(str::to_owned);
            course.fit_question_to_layout(&mut preview, false);
            preview
        });
    let slide = preview.as_ref().unwrap_or(slide);
    if let Some(ref q) = slide.question
        && !hide_base
    {
        let no_selection = BTreeSet::new();
        let no_matches = BTreeMap::new();
        let no_word_bank: Vec<Option<usize>> = Vec::new();
        let no_word_bank_order: Vec<usize> = Vec::new();
        let authored: Vec<String> = q.choices.iter().map(|c| c.id.clone()).collect();
        compose_question(
            &QuestionCompose {
                slide,
                slide_w: course.slide_size.w as f32,
                slide_h: course.slide_size.h as f32,
                question: q,
                sentence_ink: (q.kind == QuestionKind::WordBank)
                    .then(|| coursecraft_course::word_bank_sentence_ink(course, slide))
                    .flatten(),
                selected: &no_selection,
                no_ring: &no_selection,
                choice_order: &authored,
                sequence: &authored,
                text_entry: "",
                matches: &no_matches,
                word_bank_fills: &no_word_bank,
                word_bank_order: &no_word_bank_order,
                fill_placeholder: course.chrome_string("fillInPlaceholder"),
                decimal_comma: coursecraft_course::language_uses_decimal_comma(
                    course.slides_language(),
                ),
                match_placeholder: course.chrome_string("choosePlaceholder"),
                reviewing: false,
                locked: false,
                answer_correct: None,
                drops: None,
                correct_answer: course.chrome_string("correctAnswer"),
                names_right: true,
                dimmed: dim_base,
            },
            &mut items,
        );
    }

    // 2b. A draw from a question bank shows a centred card in the authoring
    // view (and in thumbnails, which paint the same items).
    if !hide_base && let Some(draw) = slide.draw.as_ref() {
        let (bank_title, bank_size) = course.bank(&draw.bank).map_or_else(
            || (draw.bank.clone(), 0),
            |bank| (bank.title.clone(), bank.slides.len()),
        );
        let text = format!(
            "Draws {} of {} questions from {}",
            draw.count, bank_size, bank_title
        );
        let (slide_w, slide_h) =
            finite_slide(course.slide_size.w as f32, course.slide_size.h as f32);
        let card_w = (slide_w - 160.0).clamp(0.0, 640.0);
        let card_h = 140.0f32.min((slide_h - 80.0).max(0.0));
        let card_rect = egui::Rect::from_min_size(
            egui::pos2(
                ((slide_w - card_w) * 0.5).max(0.0),
                ((slide_h - card_h) * 0.5).max(0.0),
            ),
            egui::vec2(card_w, card_h),
        );
        push_item(
            &mut items,
            Hit::None,
            card_rect,
            Visual::DrawCard { text },
            dim_base,
        );
    }

    // 3. Layers in authored order, with the focused layer taking hits. While
    // editing a dialog layer every extra layer draws under the scrim (dimmed and
    // taking no hits), even one authored above the dialog layer.
    let layer_order: Vec<(&coursecraft_course::Layer, bool, bool)> = if editing_dialog {
        let focused: Vec<_> = focused_layer
            .iter()
            .map(|layer| (*layer, true, false))
            .collect();
        let extras: Vec<_> = slide
            .layers
            .iter()
            .filter_map(|layer| {
                let is_focused = focused_layer.is_some_and(|focused| focused.id == layer.id);
                (has_focus_layer && !is_focused && extra_layers.iter().any(|id| id == &layer.id))
                    .then_some((layer, false, true))
            })
            .collect();
        extras.into_iter().chain(focused).collect()
    } else {
        slide
            .layers
            .iter()
            .filter_map(|layer| {
                let is_focused = focused_layer.is_some_and(|focused| focused.id == layer.id);
                let is_extra =
                    has_focus_layer && !is_focused && extra_layers.iter().any(|id| id == &layer.id);
                (is_focused || is_extra).then_some((layer, is_focused, is_extra))
            })
            .collect()
    };
    for (layer, is_focused, is_extra) in layer_order {
        if is_focused && editing_dialog {
            let (slide_w, slide_h) =
                finite_slide(course.slide_size.w as f32, course.slide_size.h as f32);
            push_item(
                &mut items,
                Hit::None,
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(slide_w, slide_h)),
                Visual::DialogScrim {
                    color: crate::chrome::dialog_scrim_color(&resolved_theme.player),
                },
                false,
            );
        }
        for obj in &layer.objects {
            let mut obj_items =
                compose_authoring_object(course, slide, obj, theme, ov.text_style, ov.active_state);
            let is_hidden_state = ov
                .active_state
                .filter(|(id, _)| *id == obj.id)
                .map_or(obj.initial_state == "hidden", |(_, st)| st == "hidden");
            for item in &mut obj_items {
                if is_extra {
                    item.hit = Hit::None;
                    item.dimmed = true;
                } else {
                    item.dimmed = item.dimmed || is_hidden_state;
                }
            }
            items.extend(obj_items);
        }
    }

    ground_charts(course, slide, ov, &mut items);
    mirror_video_bars(course, &mut items);
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_course::{Color, NamedTextStyle, TextStyle, Theme};

    #[test]
    fn m50_s8_authoring_preview_override_theme_master_and_selected_text_style() {
        let mut course =
            Course::from_json(include_str!("../../../examples/hello-course/course.json"))
                .expect("valid hello-course");
        course.theme.background = Color("#FFFFFF".to_owned());
        course.theme.accent = Color("#2F6FEB".to_owned());

        let base_slide = &course.scenes[0].slides[0];
        let template_text = base_slide
            .objects
            .iter()
            .find(|o| matches!(o.kind, ObjectKind::Text { .. }))
            .expect("hello-course has a text object")
            .clone();

        let mut t1 = template_text.clone();
        t1.id = "t1".to_owned();
        let mut t2 = template_text.clone();
        t2.id = "t2".to_owned();
        let mut master_obj = template_text;
        master_obj.id = "master_t".to_owned();

        let mut master = base_slide.clone();
        master.id = "m1".to_owned();
        master.title = "Layout One".to_owned();
        master.background = Some(Color("#112233".to_owned()));
        master.objects = vec![master_obj];
        master.layers.clear();
        master.triggers.clear();
        course.masters.push(master);

        let mut slide = base_slide.clone();
        slide.master = None;
        slide.background = None;
        slide.objects = vec![t1, t2];

        let base_items = compose_authoring_layers_opts(&course, &slide, None, &[], false, true);
        assert_eq!(base_items.len(), 2);

        // 1. Theme override changes composed draw items and background without mutating course.
        let alt_theme = Theme {
            background: Color("#101820".to_owned()),
            font: "Lora".to_owned(),
            ..Theme::default()
        };
        let theme_ov = AuthoringPreviewOverride {
            theme: Some(&alt_theme),
            ..AuthoringPreviewOverride::default()
        };
        let themed_items = compose_authoring_layers_with_override(
            &course,
            &slide,
            None,
            &[],
            false,
            true,
            &theme_ov,
        );
        assert_eq!(themed_items.len(), 2);
        let has_lora = themed_items.iter().any(|item| match &item.visual {
            Visual::Text { runs, .. } => runs.iter().any(|r| r.font.as_deref() == Some("Lora")),
            _ => false,
        });
        assert!(
            has_lora,
            "theme override should apply theme font to composed items"
        );
        assert_eq!(
            slide_background_with_override(&course, &slide, &theme_ov).0,
            "#101820"
        );
        assert_eq!(course.theme.background.0, "#FFFFFF");

        // 2. Master override adds master objects and uses master background;
        // Some(None) previews removing an assigned master.
        let master_ov = AuthoringPreviewOverride {
            master: Some(Some("m1")),
            ..AuthoringPreviewOverride::default()
        };
        let master_items = compose_authoring_layers_with_override(
            &course,
            &slide,
            None,
            &[],
            false,
            true,
            &master_ov,
        );
        assert_eq!(master_items.len(), 3);
        assert_eq!(
            slide_background_with_override(&course, &slide, &master_ov).0,
            "#112233"
        );
        let mut slide_with_master = slide.clone();
        slide_with_master.master = Some("m1".to_owned());
        let no_master_ov = AuthoringPreviewOverride {
            master: Some(None),
            ..AuthoringPreviewOverride::default()
        };
        let cleared_master_items = compose_authoring_layers_with_override(
            &course,
            &slide_with_master,
            None,
            &[],
            false,
            true,
            &no_master_ov,
        );
        assert_eq!(cleared_master_items.len(), 2);
        assert_eq!(
            slide_background_with_override(&course, &slide_with_master, &no_master_ov).0,
            "#FFFFFF"
        );

        // 3. Text style override updates ONLY the listed object IDs.
        let named = NamedTextStyle {
            id: "st1".to_owned(),
            name: "Alert".to_owned(),
            style: TextStyle {
                color: Color("#FF0000".to_owned()),
                size: 32.0,
                bold: true,
                ..TextStyle::default()
            },
            paragraphs: None,
        };
        let targets = vec!["t1".to_owned()];
        let style_ov = AuthoringPreviewOverride {
            text_style: Some((&named, &targets)),
            ..AuthoringPreviewOverride::default()
        };
        let styled_items = compose_authoring_layers_with_override(
            &course,
            &slide,
            None,
            &[],
            false,
            true,
            &style_ov,
        );
        assert_eq!(styled_items.len(), 2);
        let t1_base = base_items
            .iter()
            .find(|i| i.hit == Hit::Object("t1".to_owned()))
            .expect("t1 in base");
        let t1_styled = styled_items
            .iter()
            .find(|i| i.hit == Hit::Object("t1".to_owned()))
            .expect("t1 in styled");
        let t2_base = base_items
            .iter()
            .find(|i| i.hit == Hit::Object("t2".to_owned()))
            .expect("t2 in base");
        let t2_styled = styled_items
            .iter()
            .find(|i| i.hit == Hit::Object("t2".to_owned()))
            .expect("t2 in styled");
        assert_ne!(t1_base.visual, t1_styled.visual);
        assert_eq!(t2_base.visual, t2_styled.visual);
    }
}
