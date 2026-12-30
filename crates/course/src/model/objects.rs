//! Slide objects, fills, animations, media/web helpers, inputs, icons, tables, text runs, paths, shapes, timing, and states.

use serde::{Deserialize, Serialize};

use super::chart::{
    ChartKind, ChartLegendPosition, ChartNumberFormat, ChartSeries, ChartSliceLabels,
    is_none_or_empty,
};
use super::theme::{
    Baseline, Color, TextCaps, TextInsets, TextStyle, UnderlineStyle,
    deserialize_run_letter_spacing, deserialize_weight,
};
use super::types::{
    Course, CropRect, Rect, Slide, deserialize_fade_ms, is_false, is_true, is_zero_u32,
    is_zero_u64, yes,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Object {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub kind: ObjectKind,
    pub frame: Rect,
    #[serde(default)]
    pub timing: Timing,
    /// Extra states beyond `normal`, which is the object's own appearance.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<StateDef>,
    /// State on first visit. `hidden` = starts invisible.
    #[serde(default = "normal_state")]
    pub initial_state: String,
    /// Milliseconds the object takes to ease from one look to another when its state changes
    /// (also for hover and press). 0 = instant. Clamped to `0..=`[`MAX_STATE_TRANSITION_MS`].
    #[serde(
        default,
        deserialize_with = "deserialize_state_transition_ms",
        skip_serializing_if = "is_zero_u32"
    )]
    pub state_transition_ms: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entrance: Option<Animation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<Animation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motion_paths: Vec<MotionPath>,
    /// Emphasis animations on the timeline (M46 phase 6), in the order they were added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emphasis: Vec<Emphasis>,
    /// Author-set keyboard focus position. Lower runs first; ties keep the
    /// default reading order. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_order: Option<u32>,
    /// Ignored by assistive technology and by keyboard focus. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub decorative: bool,
    /// Text alternative for any object. For images, `alt` wins when this is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Authoring-only group id. Logic, render and publish ignore it.
    /// Omitted when the object is not grouped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Former group id remembered by `object.ungroup` so `object.regroup` can put
    /// surviving members on the same slide and layer back together. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub former_group: Option<String>,
    /// Id of the scrolling panel this object scrolls inside. Omitted when the
    /// object is not in a panel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<String>,
    /// Clockwise rotation in degrees, normalised to `0..360`. Omitted when 0.
    #[serde(
        default,
        deserialize_with = "deserialize_rotation",
        skip_serializing_if = "is_zero_rotation"
    )]
    pub rotation: f32,
    /// Mirror horizontally about the frame centre. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_h: bool,
    /// Mirror vertically about the frame centre. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_v: bool,
    /// Overall opacity in `0..=1`. Omitted when 1. Multiplies with animation fades.
    #[serde(
        default = "default_opacity",
        deserialize_with = "deserialize_opacity",
        skip_serializing_if = "is_default_opacity"
    )]
    pub opacity: f32,
    /// Drop shadow drawn behind the object. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    /// Outer glow drawn behind the object. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<Glow>,
    /// Blend mode and backdrop blur: how the object mixes with what is beneath it. Omitted
    /// when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<super::backdrop::Backdrop>,
    /// Drag-and-drop specification for freeform draggable objects. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drag: Option<DragSpec>,
    /// Locked on the authoring canvas so clicks and drags ignore it. Player and publish
    /// ignore this. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// The timeline eye: hidden on the authoring canvas, and the object starts `hidden`
    /// for the learner too ([`Object::start_state`]). `initial_state` is left as the author
    /// set it. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub editor_hidden: bool,
    /// Button set (radio behaviour): when one member becomes `selected` through the
    /// built-in click rule, the other members of the same set on the same layer return to
    /// `normal`. Not the authoring `group`. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button_set: Option<String>,
    /// Master placeholder kind: an authoring hint on a master object that a slide
    /// using the master fills by creating its own object with the same id. Never
    /// drawn or played on a slide. Only allowed on masters. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<PlaceholderKind>,
    /// Fill the frame, ignoring the content's own proportions. Applies to
    /// content with a natural aspect (pictures, video, animations, icons):
    /// with it unset the content is aspect-fit and centred, so a frame of other
    /// proportions letterboxes it. Storyline and PowerPoint stretch pictures and
    /// video to their frame, so their importers set it. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub stretch: bool,
    /// The id of the place (a placeholder on this slide's layout or its parent) that this
    /// object fills, when that differs from its own id; without it an object fills the
    /// place with its own id ([`Object::place_id`]). Authoring only: it never changes what
    /// plays. Only on base-layer objects of scene and bank slides (and saved templates).
    /// Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// How the object behaves in the phone layout. Omitted when nothing is set.
    #[serde(default, skip_serializing_if = "super::PhoneObject::is_unset")]
    pub phone: Option<super::PhoneObject>,
}

/// The kind of a master placeholder object (see [`Object::placeholder`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceholderKind {
    /// Filled with a text box.
    Text,
    /// Filled with a picture.
    Picture,
    /// Filled with a video.
    Media,
    /// Filled with a text box or a picture (the author's choice on the slide).
    Content,
    /// Filled with a text box prefilled with the slide's title; at most one per master.
    Title,
}

impl PlaceholderKind {
    /// Every placeholder kind, in menu order.
    pub const ALL: [Self; 5] = [
        Self::Text,
        Self::Picture,
        Self::Media,
        Self::Content,
        Self::Title,
    ];

    /// The name used in saved files and commands.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Picture => "picture",
            Self::Media => "media",
            Self::Content => "content",
            Self::Title => "title",
        }
    }

    /// The kind named by `id`, if any.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }

    /// English label (the editor passes it through `tl!`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Picture => "Picture",
            Self::Media => "Media",
            Self::Content => "Content",
            Self::Title => "Title",
        }
    }

    /// Whether an object of `kind` can stand in for this placeholder: text and
    /// title placeholders hold text boxes, picture placeholders hold pictures,
    /// media placeholders hold videos, and content placeholders hold text boxes
    /// or pictures.
    #[must_use]
    pub fn matches_kind(self, kind: &ObjectKind) -> bool {
        match self {
            Self::Text | Self::Title => matches!(kind, ObjectKind::Text { .. }),
            Self::Picture => matches!(kind, ObjectKind::Image { .. }),
            Self::Media => matches!(kind, ObjectKind::Video { .. }),
            Self::Content => {
                matches!(kind, ObjectKind::Text { .. } | ObjectKind::Image { .. })
            }
        }
    }
}

impl Object {
    /// The text alternative written for `state` itself, when it has one.
    #[must_use]
    pub fn state_description(&self, state: &str) -> Option<&str> {
        self.states
            .iter()
            .find(|def| def.name == state)
            .and_then(|def| def.description.as_deref())
            .filter(|text| !text.trim().is_empty())
    }

    /// The text alternative while the object is in `state`: the state's own, else the
    /// object's `description`.
    #[must_use]
    pub fn description_in(&self, state: &str) -> Option<&str> {
        self.state_description(state)
            .or(self.description.as_deref())
    }

    /// Whether this object is a master placeholder: drawn only as an authoring
    /// hint (dashed, in Master View and on slides that have not filled it), and
    /// never drawn, hit-tested or played on a slide.
    #[must_use]
    pub fn is_placeholder(&self) -> bool {
        self.placeholder.is_some()
    }

    /// The place this object fills: [`Object::place`], or its own id when unset.
    #[must_use]
    pub fn place_id(&self) -> &str {
        self.place.as_deref().unwrap_or(&self.id)
    }

    /// Move or resize Normal, preserving each explicit state's relative geometry.
    /// State extras already use local coordinates. Compute ratios in f64 so even
    /// extreme finite f32 dimensions can be scaled before applying model limits.
    pub fn set_frame_moving_states(&mut self, frame: Rect) {
        let old = self.frame;
        if old == frame {
            return;
        }
        self.frame = frame;
        let resize = [old.w, old.h, frame.w, frame.h]
            .iter()
            .all(|&size| size.is_finite() && size > 0.0);
        let ratio = |new: f32, old: f32| {
            if resize {
                f64::from(new.max(MIN_STATE_FRAME_SIZE)) / f64::from(old.max(MIN_STATE_FRAME_SIZE))
            } else {
                1.0
            }
        };
        let sx = ratio(frame.w, old.w);
        let sy = ratio(frame.h, old.h);
        let bounded = |v: f64| {
            v.clamp(
                -f64::from(MAX_OBJECT_FRAME_SIZE),
                f64::from(MAX_OBJECT_FRAME_SIZE),
            ) as f32
        };
        for state in self.states.iter_mut().filter_map(|s| s.frame.as_mut()) {
            *state = clamp_state_frame(Rect {
                x: bounded(f64::from(frame.x) + (f64::from(state.x) - f64::from(old.x)) * sx),
                y: bounded(f64::from(frame.y) + (f64::from(state.y) - f64::from(old.y)) * sy),
                w: bounded(f64::from(state.w) * sx),
                h: bounded(f64::from(state.h) * sy),
            });
        }
    }

    /// The object's slide-space frame in `state_name` (`StateDef.frame` if set, else `self.frame`).
    #[must_use]
    pub fn resolved_frame(&self, state_name: &str) -> Rect {
        if state_name != "normal"
            && let Some(frame) = self
                .states
                .iter()
                .find(|s| s.name == state_name)
                .and_then(|s| s.frame)
        {
            return clamp_state_frame(frame);
        }
        self.frame
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DragSpec {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<String>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub snap: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub return_on_miss: bool,
}

impl Default for DragSpec {
    fn default() -> Self {
        Self {
            targets: Vec::new(),
            snap: true,
            return_on_miss: true,
        }
    }
}

/// Clamp an opacity into `0..=1`, repairing non-finite input.
#[must_use]
pub fn clamp_opacity(value: f32) -> f32 {
    if !value.is_finite() {
        1.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

pub(super) fn deserialize_opacity<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(clamp_opacity(f32::deserialize(deserializer)?))
}

fn deserialize_opt_opacity<'de, D>(deserializer: D) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<f32>::deserialize(deserializer)?.map(clamp_opacity))
}

pub(super) fn is_default_opacity(value: &f32) -> bool {
    !value.is_finite() || (*value - 1.0).abs() <= f32::EPSILON
}

pub(super) fn default_opacity() -> f32 {
    1.0
}

/// One colour stop of a gradient fill.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradientStop {
    pub color: Color,
    /// Position along the gradient in `0..=1`.
    #[serde(default, deserialize_with = "deserialize_unit_fraction")]
    pub position: f32,
}

/// Upper bound on gradient stops, including a hostile file.
pub const MAX_GRADIENT_STOPS: usize = 10;

/// The fill of a shape or button beyond its solid fallback colour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FillStyle {
    /// Linear gradient at `angle` degrees clockwise from left-to-right.
    Linear {
        #[serde(default, deserialize_with = "deserialize_angle")]
        angle: f32,
        #[serde(default, deserialize_with = "deserialize_gradient_stops")]
        stops: Vec<GradientStop>,
    },
    /// Radial gradient from `center`, as fractions of the frame.
    Radial {
        #[serde(
            default = "default_gradient_center",
            deserialize_with = "deserialize_gradient_center"
        )]
        center: [f32; 2],
        #[serde(default, deserialize_with = "deserialize_gradient_stops")]
        stops: Vec<GradientStop>,
    },
    /// A picture clipped to the shape, stretched or tiled.
    Picture {
        #[serde(default)]
        src: String,
        #[serde(default)]
        mode: PictureFillMode,
        /// Tile scale multipliers `[sx, sy]` when `mode == Tile`. Omitted when `[1.0, 1.0]`.
        #[serde(
            default = "default_tile_scale",
            deserialize_with = "deserialize_tile_scale",
            skip_serializing_if = "is_default_tile_scale"
        )]
        tile_scale: [f32; 2],
    },
    /// A repeating preset pattern fill with foreground and background colours.
    Pattern {
        #[serde(default)]
        preset: String,
        fg: Color,
        bg: Color,
    },
}

impl FillStyle {
    /// The media a picture fill references, if any.
    #[must_use]
    pub fn picture_src(&self) -> Option<&str> {
        match self {
            Self::Picture { src, .. } => Some(src.as_str()),
            Self::Linear { .. } | Self::Radial { .. } | Self::Pattern { .. } => None,
        }
    }
}

/// How a picture fill covers its shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PictureFillMode {
    /// One copy fills the frame, stretched to its proportions.
    #[default]
    Stretch,
    /// One copy covers the frame, keeping its proportions and centred; the overflow is cut.
    Fill,
    /// Repeat the picture at its natural size.
    Tile,
}

fn default_gradient_center() -> [f32; 2] {
    [0.5, 0.5]
}

fn default_tile_scale() -> [f32; 2] {
    [1.0, 1.0]
}

fn is_default_tile_scale(scale: &[f32; 2]) -> bool {
    (scale[0] - 1.0).abs() <= f32::EPSILON && (scale[1] - 1.0).abs() <= f32::EPSILON
}

fn deserialize_tile_scale<'de, D>(deserializer: D) -> Result<[f32; 2], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let scale = <[f32; 2]>::deserialize(deserializer)?;
    Ok([
        if scale[0].is_finite() && scale[0] > 0.0 {
            scale[0].clamp(0.01, 100.0)
        } else {
            1.0
        },
        if scale[1].is_finite() && scale[1] > 0.0 {
            scale[1].clamp(0.01, 100.0)
        } else {
            1.0
        },
    ])
}

fn deserialize_angle<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(normalize_rotation(f32::deserialize(deserializer)?))
}

fn deserialize_unit_fraction<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    })
}

fn deserialize_gradient_center<'de, D>(deserializer: D) -> Result<[f32; 2], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let center = <[f32; 2]>::deserialize(deserializer)?;
    Ok([
        if center[0].is_nan() {
            0.5
        } else {
            center[0].clamp(0.0, 1.0)
        },
        if center[1].is_nan() {
            0.5
        } else {
            center[1].clamp(0.0, 1.0)
        },
    ])
}

fn deserialize_gradient_stops<'de, D>(deserializer: D) -> Result<Vec<GradientStop>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut stops = Vec::<GradientStop>::deserialize(deserializer)?;
    for stop in &mut stops {
        let value = stop.position;
        stop.position = if value.is_nan() {
            0.0
        } else {
            value.clamp(0.0, 1.0)
        };
    }
    stops.sort_by(|a, b| a.position.total_cmp(&b.position));
    stops.truncate(MAX_GRADIENT_STOPS);
    Ok(stops)
}

/// An object's shadow: a drop shadow behind it, or an inner shadow inside its silhouette,
/// with any further shadows in `more`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shadow {
    /// Shadow colour; its alpha is used.
    pub color: Color,
    /// Horizontal offset in slide pixels, clamped to `-200..=200`.
    #[serde(default, deserialize_with = "deserialize_shadow_offset")]
    pub offset_x: f32,
    /// Vertical offset in slide pixels, clamped to `-200..=200`.
    #[serde(default, deserialize_with = "deserialize_shadow_offset")]
    pub offset_y: f32,
    /// Blur radius in slide pixels, clamped to `0..=100`.
    #[serde(default, deserialize_with = "deserialize_effect_radius")]
    pub blur: f32,
    /// Fall inside the silhouette, from its edges, instead of behind it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub inner: bool,
    /// Further shadows, each drawn under the one before it. At most
    /// [`MAX_SHADOWS_PER_OBJECT`] shadows count, this one included; the rest are dropped on load.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "deserialize_more_shadows"
    )]
    pub more: Vec<ShadowLayer>,
}

/// One further shadow of an object (see [`Shadow::more`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShadowLayer {
    /// Shadow colour; its alpha is used.
    pub color: Color,
    /// Horizontal offset in slide pixels, clamped to `-200..=200`.
    #[serde(default, deserialize_with = "deserialize_shadow_offset")]
    pub offset_x: f32,
    /// Vertical offset in slide pixels, clamped to `-200..=200`.
    #[serde(default, deserialize_with = "deserialize_shadow_offset")]
    pub offset_y: f32,
    /// Blur radius in slide pixels, clamped to `0..=100`.
    #[serde(default, deserialize_with = "deserialize_effect_radius")]
    pub blur: f32,
    /// Fall inside the silhouette, from its edges, instead of behind it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub inner: bool,
}

impl Shadow {
    /// Every shadow of the object, topmost first, never more than [`MAX_SHADOWS_PER_OBJECT`].
    #[must_use]
    pub fn layers(&self) -> Vec<ShadowLayer> {
        let first = ShadowLayer {
            color: self.color.clone(),
            offset_x: self.offset_x,
            offset_y: self.offset_y,
            blur: self.blur,
            inner: self.inner,
        };
        std::iter::once(first)
            .chain(self.more.iter().cloned())
            .take(MAX_SHADOWS_PER_OBJECT)
            .collect()
    }
}

fn deserialize_more_shadows<'de, D>(deserializer: D) -> Result<Vec<ShadowLayer>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut more = Vec::<ShadowLayer>::deserialize(deserializer)?;
    more.truncate(MAX_SHADOWS_PER_OBJECT - 1);
    Ok(more)
}

/// An outer glow behind an object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glow {
    pub color: Color,
    /// Glow radius in slide pixels, clamped to `0..=100`.
    #[serde(default, deserialize_with = "deserialize_effect_radius")]
    pub size: f32,
}

/// How a picture is recoloured after brightness and contrast.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Recolor {
    /// The picture's own colours.
    #[default]
    None,
    /// Shades of grey.
    Greyscale,
    /// Warm brown tones.
    Sepia,
    /// Pale, low-contrast version, useful behind text.
    Washout,
    /// Dark tones take the picture's dark colour and light tones take `color`.
    Duotone { color: Color },
}

impl Recolor {
    /// Whether this leaves colours as they are.
    #[must_use]
    pub fn is_none(&self) -> bool {
        matches!(self, Recolor::None)
    }
}

/// Brightness, contrast and recolour of a picture, applied once when the
/// picture is decoded (so the editor, the web player and a published course
/// all show the same pixels).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PictureAdjust {
    /// Brighter (positive) or darker (negative), clamped to `-1..=1`.
    #[serde(default, deserialize_with = "deserialize_adjust_amount")]
    pub brightness: f32,
    /// More (positive) or less (negative) contrast, clamped to `-1..=1`.
    #[serde(default, deserialize_with = "deserialize_adjust_amount")]
    pub contrast: f32,
    /// Recolour mode. Omitted when `none`.
    #[serde(default, skip_serializing_if = "Recolor::is_none")]
    pub recolor: Recolor,
}

/// Largest brightness or contrast amount, in either direction.
pub const PICTURE_ADJUST_LIMIT: f32 = 1.0;

impl PictureAdjust {
    /// Whether every value is neutral, so the picture is drawn unchanged.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.brightness.abs() < 0.005 && self.contrast.abs() < 0.005 && self.recolor.is_none()
    }

    /// A copy with both amounts clamped to `-1..=1` (non-finite becomes 0).
    #[must_use]
    pub fn sanitised(&self) -> Self {
        Self {
            brightness: finite_clamp(self.brightness, -1.0, 1.0, 0.0),
            contrast: finite_clamp(self.contrast, -1.0, 1.0, 0.0),
            recolor: self.recolor.clone(),
        }
    }
}

fn deserialize_adjust_amount<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(finite_clamp(value, -1.0, 1.0, 0.0))
}

/// A mirrored, fading copy of a picture drawn below it.
///
/// Every number is clamped when loaded, so a hostile file cannot ask for an
/// enormous reflection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reflection {
    /// How much of the picture's height is mirrored, clamped to `0.05..=1`.
    #[serde(
        default = "default_reflection_size",
        deserialize_with = "deserialize_reflection_size"
    )]
    pub size: f32,
    /// Opacity of the reflection where it touches the picture, clamped to `0..=1`.
    #[serde(
        default = "default_reflection_opacity",
        deserialize_with = "deserialize_reflection_opacity"
    )]
    pub opacity: f32,
    /// Gap between the picture and its reflection in slide pixels, clamped to `0..=200`.
    #[serde(default, deserialize_with = "deserialize_reflection_gap")]
    pub gap: f32,
    /// Softening of the reflection's edges in slide pixels, clamped to `0..=50`.
    #[serde(default, deserialize_with = "deserialize_reflection_blur")]
    pub blur: f32,
}

/// Smallest and largest reflection size (a fraction of the picture's height).
pub const REFLECTION_SIZE_RANGE: (f32, f32) = (0.05, 1.0);
/// Largest reflection gap, in slide pixels.
pub const MAX_REFLECTION_GAP: f32 = 200.0;
/// Largest reflection blur, in slide pixels.
pub const MAX_REFLECTION_BLUR: f32 = 50.0;
/// Largest soft-edge width of a picture, in slide pixels.
pub const MAX_SOFT_EDGE: f32 = 200.0;

fn default_reflection_size() -> f32 {
    0.5
}

fn default_reflection_opacity() -> f32 {
    0.5
}

impl Default for Reflection {
    fn default() -> Self {
        Self {
            size: default_reflection_size(),
            opacity: default_reflection_opacity(),
            gap: 0.0,
            blur: 0.0,
        }
    }
}

impl Reflection {
    /// A copy with every number clamped into its range (non-finite becomes the default).
    #[must_use]
    pub fn sanitised(&self) -> Self {
        Self {
            size: finite_clamp(
                self.size,
                REFLECTION_SIZE_RANGE.0,
                REFLECTION_SIZE_RANGE.1,
                default_reflection_size(),
            ),
            opacity: finite_clamp(self.opacity, 0.0, 1.0, default_reflection_opacity()),
            gap: finite_clamp(self.gap, 0.0, MAX_REFLECTION_GAP, 0.0),
            blur: finite_clamp(self.blur, 0.0, MAX_REFLECTION_BLUR, 0.0),
        }
    }
}

/// The kind of designer frame drawn around a picture. Each is drawn by the shared
/// renderer as vectors, so the editor, the web player and a published course agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameKind {
    /// A white instant-print card with a deep bottom margin.
    InstantPhoto,
    /// A museum mat: thin dark moulding, wide off-white mat, fine inner line.
    GalleryMat,
    /// A print held on with two strips of translucent tape.
    TapeCorners,
    /// A small pile of prints.
    PhotoStack,
    /// A solid colour block offset behind the picture.
    OffsetBlock,
    /// A colour ring with a gap, following the picture's outline.
    GradientRing,
    /// A die-cut sticker: a thick white outline that follows the picture's shape.
    Sticker,
    /// A generic browser window with a title bar, for screenshots.
    BrowserWindow,
    /// A generic laptop.
    Laptop,
    /// A generic phone.
    Phone,
    /// A strip of 35 mm film.
    FilmStrip,
    /// A postage stamp with perforated edges.
    Stamp,
    /// Four L-shaped corner marks.
    CornerBrackets,
    /// A glowing double line on a dark plate.
    Neon,
    /// A scrap of torn paper.
    TornPaper,
    /// An organic blob with a colour blob behind it.
    Blob,
    /// A modern card with a hairline and a long soft shadow.
    SoftCard,
    /// An elegant thin double frame on a white mat.
    DoubleLine,
}

impl FrameKind {
    /// Every kind, in the order the gallery shows them.
    pub const ALL: [FrameKind; 18] = [
        FrameKind::InstantPhoto,
        FrameKind::GalleryMat,
        FrameKind::TapeCorners,
        FrameKind::PhotoStack,
        FrameKind::OffsetBlock,
        FrameKind::GradientRing,
        FrameKind::Sticker,
        FrameKind::BrowserWindow,
        FrameKind::Laptop,
        FrameKind::Phone,
        FrameKind::FilmStrip,
        FrameKind::Stamp,
        FrameKind::CornerBrackets,
        FrameKind::Neon,
        FrameKind::TornPaper,
        FrameKind::Blob,
        FrameKind::SoftCard,
        FrameKind::DoubleLine,
    ];

    /// The name used in saved files and commands.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            FrameKind::InstantPhoto => "instant_photo",
            FrameKind::GalleryMat => "gallery_mat",
            FrameKind::TapeCorners => "tape_corners",
            FrameKind::PhotoStack => "photo_stack",
            FrameKind::OffsetBlock => "offset_block",
            FrameKind::GradientRing => "gradient_ring",
            FrameKind::Sticker => "sticker",
            FrameKind::BrowserWindow => "browser_window",
            FrameKind::Laptop => "laptop",
            FrameKind::Phone => "phone",
            FrameKind::FilmStrip => "film_strip",
            FrameKind::Stamp => "stamp",
            FrameKind::CornerBrackets => "corner_brackets",
            FrameKind::Neon => "neon",
            FrameKind::TornPaper => "torn_paper",
            FrameKind::Blob => "blob",
            FrameKind::SoftCard => "soft_card",
            FrameKind::DoubleLine => "double_line",
        }
    }
}

/// Smallest and largest frame thickness (a multiplier of the frame's own proportions).
pub const FRAME_THICKNESS_RANGE: (f32, f32) = (0.25, 3.0);

fn default_frame_thickness() -> f32 {
    1.0
}

fn is_default_frame_thickness(value: &f32) -> bool {
    (*value - 1.0).abs() < 1e-6
}

/// Clamp a frame thickness into `0.25..=3` (non-finite becomes 1).
#[must_use]
pub fn clamp_frame_thickness(value: f32) -> f32 {
    finite_clamp(
        value,
        FRAME_THICKNESS_RANGE.0,
        FRAME_THICKNESS_RANGE.1,
        default_frame_thickness(),
    )
}

fn deserialize_frame_thickness<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(clamp_frame_thickness(value))
}

/// A designer frame around a picture.
///
/// The picture is drawn inside the frame's content area; the decoration stays
/// inside the object's rectangle (apart from soft shadows and a little tape).
/// States do not change it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PictureFrame {
    pub kind: FrameKind,
    /// The frame's main colour. Omitted means the kind's own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// The accent colour. Omitted means the course theme's accent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<Color>,
    /// How heavy the frame is, a multiplier clamped to `0.25..=3`. Omitted when 1.
    #[serde(
        default = "default_frame_thickness",
        skip_serializing_if = "is_default_frame_thickness",
        deserialize_with = "deserialize_frame_thickness"
    )]
    pub thickness: f32,
}

impl PictureFrame {
    /// A frame of `kind` with the defaults.
    #[must_use]
    pub fn new(kind: FrameKind) -> Self {
        Self {
            kind,
            color: None,
            accent: None,
            thickness: default_frame_thickness(),
        }
    }

    /// A copy with the thickness clamped.
    #[must_use]
    pub fn sanitised(&self) -> Self {
        Self {
            thickness: clamp_frame_thickness(self.thickness),
            ..self.clone()
        }
    }
}

/// Clamp a soft-edge width into `0..=200` (non-finite becomes 0).
#[must_use]
pub fn clamp_soft_edge(value: f32) -> f32 {
    finite_clamp(value, 0.0, MAX_SOFT_EDGE, 0.0)
}

/// Largest tilt of a 3-D effect, in degrees, either way.
pub const MAX_3D_TILT: f32 = 80.0;
/// Largest 3-D perspective strength (`0` is orthographic).
pub const MAX_3D_PERSPECTIVE: f32 = 100.0;
/// Largest 3-D extrusion depth, in slide pixels.
pub const MAX_3D_DEPTH: f32 = 200.0;
/// Largest bevel width or height, in slide pixels.
pub const MAX_BEVEL_SIZE: f32 = 60.0;

/// How a bevel shades the band along an object's edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BevelProfile {
    /// A smooth ramp from the edge into the face.
    #[default]
    Round,
    /// One flat tone across the band, a sloped cut.
    Chamfer,
    /// Two flat tones, a stair of two steps.
    Step,
}

impl BevelProfile {
    /// Every profile, in menu order.
    pub const ALL: [Self; 3] = [Self::Round, Self::Chamfer, Self::Step];
}

/// A shaded band along the edge of a picture or shape. Clamped when loaded.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bevel {
    #[serde(default)]
    pub profile: BevelProfile,
    /// Width of the band, `0..=60` slide pixels.
    #[serde(
        default = "default_bevel_size",
        deserialize_with = "deserialize_bevel_size"
    )]
    pub width: f32,
    /// How strongly the band is shaded (its relief), `0..=60` slide pixels.
    #[serde(
        default = "default_bevel_size",
        deserialize_with = "deserialize_bevel_size"
    )]
    pub height: f32,
}

fn default_bevel_size() -> f32 {
    8.0
}

fn deserialize_bevel_size<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    // Only an omitted field takes the default; a number that is not finite is no bevel.
    Ok(finite_clamp(value, 0.0, MAX_BEVEL_SIZE, 0.0))
}

impl Default for Bevel {
    fn default() -> Self {
        Self {
            profile: BevelProfile::Round,
            width: default_bevel_size(),
            height: default_bevel_size(),
        }
    }
}

impl Bevel {
    /// A copy with every number clamped (non-finite becomes 0, no bevel).
    #[must_use]
    pub fn sanitised(&self) -> Self {
        Self {
            profile: self.profile,
            width: finite_clamp(self.width, 0.0, MAX_BEVEL_SIZE, 0.0),
            height: finite_clamp(self.height, 0.0, MAX_BEVEL_SIZE, 0.0),
        }
    }

    /// Whether the bevel draws nothing.
    #[must_use]
    pub fn is_flat(&self) -> bool {
        !(self.width > 0.0 && self.height > 0.0)
    }
}

/// A 3-D look for a picture or a shape: the flat face is tilted and projected, optionally
/// with an extruded side and a bevelled edge. Every number is clamped when loaded; a value
/// that is not finite loads as 0. See `docs/spec/course-model.md`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effect3d {
    /// Tilt about the horizontal axis (top away from the viewer when positive), `-80..=80` degrees.
    #[serde(
        default,
        deserialize_with = "deserialize_tilt",
        skip_serializing_if = "is_zero_f32"
    )]
    pub rot_x: f32,
    /// Turn about the vertical axis (right side away from the viewer when positive), `-80..=80`.
    #[serde(
        default,
        deserialize_with = "deserialize_tilt",
        skip_serializing_if = "is_zero_f32"
    )]
    pub rot_y: f32,
    /// Perspective strength, `0..=100`; `0` is orthographic.
    #[serde(
        default,
        deserialize_with = "deserialize_perspective",
        skip_serializing_if = "is_zero_f32"
    )]
    pub perspective: f32,
    /// Extrusion depth in slide pixels, `0..=200`.
    #[serde(
        default,
        deserialize_with = "deserialize_depth",
        skip_serializing_if = "is_zero_f32"
    )]
    pub depth: f32,
    /// Colour of the extruded sides. Omitted takes a neutral grey.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth_color: Option<Color>,
    /// Shaded edge band. Omitted for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bevel: Option<Bevel>,
}

fn deserialize_tilt<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(finite_clamp(value, -MAX_3D_TILT, MAX_3D_TILT, 0.0))
}

fn deserialize_perspective<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(finite_clamp(value, 0.0, MAX_3D_PERSPECTIVE, 0.0))
}

fn deserialize_depth<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(finite_clamp(value, 0.0, MAX_3D_DEPTH, 0.0))
}

impl Effect3d {
    /// A copy with every number clamped (non-finite becomes 0, a flat bevel is dropped).
    #[must_use]
    pub fn sanitised(&self) -> Self {
        Self {
            rot_x: finite_clamp(self.rot_x, -MAX_3D_TILT, MAX_3D_TILT, 0.0),
            rot_y: finite_clamp(self.rot_y, -MAX_3D_TILT, MAX_3D_TILT, 0.0),
            perspective: finite_clamp(self.perspective, 0.0, MAX_3D_PERSPECTIVE, 0.0),
            depth: finite_clamp(self.depth, 0.0, MAX_3D_DEPTH, 0.0),
            depth_color: self.depth_color.clone(),
            bevel: self.bevel.map(|b| b.sanitised()).filter(|b| !b.is_flat()),
        }
    }

    /// Whether the effect changes nothing about how the object is drawn.
    #[must_use]
    pub fn is_inert(&self) -> bool {
        let s = self.sanitised();
        s.rot_x == 0.0 && s.rot_y == 0.0 && s.depth == 0.0 && s.bevel.is_none()
    }
}

fn deserialize_effect_3d<'de, D>(deserializer: D) -> Result<Option<Effect3d>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<Effect3d>::deserialize(deserializer)?;
    // An all-flat look loads as none, so it does not re-serialise as `{}`.
    Ok(value.map(|e| e.sanitised()).filter(|e| !e.is_inert()))
}

fn deserialize_reflection_size<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(finite_clamp(
        value,
        REFLECTION_SIZE_RANGE.0,
        REFLECTION_SIZE_RANGE.1,
        default_reflection_size(),
    ))
}

fn deserialize_reflection_opacity<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(finite_clamp(value, 0.0, 1.0, default_reflection_opacity()))
}

fn deserialize_reflection_gap<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(finite_clamp(value, 0.0, MAX_REFLECTION_GAP, 0.0))
}

fn deserialize_reflection_blur<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(finite_clamp(value, 0.0, MAX_REFLECTION_BLUR, 0.0))
}

fn deserialize_soft_edge<'de, D>(deserializer: D) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<f32>::deserialize(deserializer)?;
    Ok(value.map(clamp_soft_edge))
}

fn deserialize_shadow_offset<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(finite_clamp(value, -200.0, 200.0, 0.0))
}

fn deserialize_effect_radius<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(finite_clamp(value, 0.0, 100.0, 0.0))
}

fn finite_clamp(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if !value.is_finite() {
        fallback
    } else {
        safe_clamp(value, min, max)
    }
}

/// Normalise an object rotation into `0..360` degrees, repairing non-finite
/// values to 0.
#[must_use]
pub fn normalize_rotation(degrees: f32) -> f32 {
    if !degrees.is_finite() {
        return 0.0;
    }
    let normalised = degrees % 360.0;
    let wrapped = if normalised < 0.0 {
        normalised + 360.0
    } else {
        normalised
    };
    if wrapped >= 360.0 || wrapped == 0.0 {
        0.0
    } else {
        wrapped
    }
}

fn deserialize_rotation<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(normalize_rotation(value))
}

fn deserialize_opt_rotation<'de, D>(deserializer: D) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<f32>::deserialize(deserializer)?.map(normalize_rotation))
}

fn is_zero_rotation(degrees: &f32) -> bool {
    !degrees.is_finite() || *degrees == 0.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Animation {
    pub effect: AnimEffect,
    #[serde(default = "d500")]
    pub duration_ms: u32,
    #[serde(default)]
    pub easing: Easing,
    /// Text plays as one, by paragraph or by letter (M46 phase 7). Omitted when `as_one`.
    #[serde(default, skip_serializing_if = "Sequence::is_as_one")]
    pub sequence: Sequence,
    /// Custom starts for a by-paragraph entrance, relative to the object's start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paragraph_starts_ms: Option<Vec<u32>>,
}

impl Animation {
    /// Nonempty custom starts used in playback.
    #[must_use]
    pub fn custom_paragraph_starts(&self) -> Option<&[u32]> {
        self.paragraph_starts_ms
            .as_deref()
            .filter(|starts| self.sequence == Sequence::ByParagraph && !starts.is_empty())
            .map(|starts| &starts[..starts.len().min(crate::MAX_PARAGRAPH_STARTS)])
    }
}

impl ObjectKind {
    /// Authored plain text for paragraph timing, with rich runs taking precedence.
    #[must_use]
    pub fn paragraph_animation_text(&self) -> Option<std::borrow::Cow<'_, str>> {
        let (text, runs) = match self {
            Self::Text { text, runs, .. } => (text, runs),
            Self::Shape {
                text: Some(text), ..
            } => (&text.text, &text.runs),
            Self::Shape { text: None, .. } => return Some(std::borrow::Cow::Borrowed("")),
            _ => return None,
        };
        Some(if runs.is_empty() {
            std::borrow::Cow::Borrowed(text)
        } else {
            std::borrow::Cow::Owned(runs.iter().map(|run| run.text.as_str()).collect())
        })
    }

    #[must_use]
    pub fn allows_paragraph_starts(&self) -> bool {
        !matches!(self, Self::Spotlight { .. })
    }
}

/// How an entrance or exit plays over an object's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sequence {
    /// The whole object at once.
    #[default]
    AsOne,
    /// One paragraph after another (the shape comes with the first).
    ByParagraph,
    /// Letter by letter, overlapping.
    ByLetter,
}

impl Sequence {
    pub const ALL: [Self; 3] = [Self::AsOne, Self::ByParagraph, Self::ByLetter];

    #[must_use]
    pub fn is_as_one(&self) -> bool {
        *self == Self::AsOne
    }

    /// English label (the editor passes it through `tl!`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::AsOne => "As one object",
            Self::ByParagraph => "By paragraph",
            Self::ByLetter => "By letter",
        }
    }
}

/// An emphasis animation: the object stays on screen and pulses, turns, shakes or changes
/// colour for a while, then returns to its resting look.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Emphasis {
    pub effect: EmphasisEffect,
    /// When it starts on the object's timeline (slide or layer), in ms.
    #[serde(default)]
    pub start_ms: u32,
    /// One pass, in ms.
    #[serde(default = "d1000")]
    pub duration_ms: u32,
    #[serde(default = "linear", skip_serializing_if = "is_linear")]
    pub easing: Easing,
    /// How many passes play back to back (1..=20).
    #[serde(default = "one_u8", skip_serializing_if = "is_one_u8")]
    pub repeat: u8,
}

/// An emphasis effect: a registry id (`coursecraft_course::EMPHASIS`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmphasisEffect {
    #[serde(rename = "type")]
    pub id: String,
}

impl Emphasis {
    /// When the last pass ends, in ms.
    #[must_use]
    pub fn end_ms(&self) -> u32 {
        self.start_ms.saturating_add(
            self.duration_ms
                .saturating_mul(u32::from(self.repeat.max(1))),
        )
    }
}

fn linear() -> Easing {
    Easing::Linear
}

fn is_linear(e: &Easing) -> bool {
    *e == Easing::Linear
}

pub fn d500() -> u32 {
    500
}

/// Slowest Lottie playback rate.
pub const LOTTIE_MIN_SPEED: f32 = 0.1;
/// Fastest Lottie playback rate.
pub const LOTTIE_MAX_SPEED: f32 = 4.0;

/// Clamp a Lottie speed into `0.1..=4`, repairing non-finite input.
#[must_use]
pub fn clamp_lottie_speed(value: f32) -> f32 {
    if !value.is_finite() {
        1.0
    } else {
        value.clamp(LOTTIE_MIN_SPEED, LOTTIE_MAX_SPEED)
    }
}

fn default_speed() -> f32 {
    1.0
}

fn deserialize_speed<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(clamp_lottie_speed(f32::deserialize(deserializer)?))
}

fn is_default_speed(value: &f32) -> bool {
    !value.is_finite() || (*value - 1.0).abs() <= f32::EPSILON
}

/// Default slider thumb diameter in slide pixels.
pub const DEFAULT_SLIDER_HANDLE_SIZE: f32 = 20.0;
/// Smallest slider thumb diameter in slide pixels.
pub const MIN_SLIDER_HANDLE_SIZE: f32 = 8.0;
/// Largest slider thumb diameter in slide pixels.
pub const MAX_SLIDER_HANDLE_SIZE: f32 = 96.0;

/// Clamp a slider handle size into `8..=96`, repairing non-finite input.
#[must_use]
pub fn clamp_slider_handle_size(value: f32) -> f32 {
    if value.is_nan() {
        DEFAULT_SLIDER_HANDLE_SIZE
    } else {
        value.clamp(MIN_SLIDER_HANDLE_SIZE, MAX_SLIDER_HANDLE_SIZE)
    }
}

/// The thumb diameter a slider draws and hit-tests with.
#[must_use]
pub fn effective_slider_handle_size(handle_size: Option<f32>) -> f32 {
    handle_size.map_or(DEFAULT_SLIDER_HANDLE_SIZE, clamp_slider_handle_size)
}

fn deserialize_slider_handle_size<'de, D>(deserializer: D) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<f32>::deserialize(deserializer)?;
    Ok(if crate::LOADING_COURSE.get() {
        value
    } else {
        value.map(clamp_slider_handle_size)
    })
}

fn is_default_slider_handle_size(value: &Option<f32>) -> bool {
    value.is_none()
        || value.is_some_and(|v| {
            !v.is_finite() || (v - DEFAULT_SLIDER_HANDLE_SIZE).abs() <= f32::EPSILON
        })
}

pub fn d1000() -> u32 {
    1000
}

/// An entrance or exit effect: a registry id plus its options.
///
/// Stored as `{ "type": "fly_in", "from": "left" }`. The id is checked against
/// [`crate::effects::EFFECTS`] by the validator, not by the parser, so a file with an effect
/// from a newer version still opens (it plays as [`crate::effects::FALLBACK_EFFECT`]).
/// Options are typed fields; unknown fields are refused, options the effect does not take are
/// reported by the validator and ignored by the runtime.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimEffect {
    /// Registry id (`"fade"`, `"fly_in"`, …).
    #[serde(rename = "type")]
    pub id: String,
    /// Side or corner the object enters from, or leaves toward for exits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Direction>,
    /// Reveal shape (Shape).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<RevealShape>,
    /// Whether the reveal opens out from the centre or closes in from the edges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inout: Option<InOut>,
    /// Number of spokes (Wheel).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spokes: Option<u8>,
    /// Horizontal or vertical (Split, Random bars, Blinds, Checkerboard, Swivel, Flip).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<Orientation>,
    /// How far the object travels, in slide pixels (Float & peek).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<u16>,
    /// How far the object turns, in degrees clockwise (Spin, Spin & grow).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<u16>,
}

/// A side or corner of the slide or object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Left,
    Right,
    Top,
    #[default]
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Direction {
    /// Every direction, sides first, then corners.
    pub const ALL: [Self; 8] = [
        Self::Left,
        Self::Right,
        Self::Top,
        Self::Bottom,
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    /// Unit-ish vector pointing toward this side or corner from the centre (y grows down):
    /// left is `(-1, 0)`, top-right `(1, -1)`.
    #[must_use]
    pub const fn vector(self) -> (f32, f32) {
        match self {
            Self::Left => (-1.0, 0.0),
            Self::Right => (1.0, 0.0),
            Self::Top => (0.0, -1.0),
            Self::Bottom => (0.0, 1.0),
            Self::TopLeft => (-1.0, -1.0),
            Self::TopRight => (1.0, -1.0),
            Self::BottomLeft => (-1.0, 1.0),
            Self::BottomRight => (1.0, 1.0),
        }
    }

    /// English label (the editor passes it through `tl!`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
            Self::TopLeft => "Top left",
            Self::TopRight => "Top right",
            Self::BottomLeft => "Bottom left",
            Self::BottomRight => "Bottom right",
        }
    }
}

/// The outline a Shape effect reveals through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevealShape {
    #[default]
    Circle,
    Box,
    Diamond,
    Plus,
}

impl RevealShape {
    pub const ALL: [Self; 4] = [Self::Circle, Self::Box, Self::Diamond, Self::Plus];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Circle => "Circle",
            Self::Box => "Box",
            Self::Diamond => "Diamond",
            Self::Plus => "Plus",
        }
    }
}

/// `out`: the reveal opens from the centre outward. `in`: it closes from the edges inward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InOut {
    In,
    #[default]
    Out,
}

impl InOut {
    pub const ALL: [Self; 2] = [Self::In, Self::Out];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::In => "In",
            Self::Out => "Out",
        }
    }
}

impl Orientation {
    pub const ALL: [Self; 2] = [Self::Horizontal, Self::Vertical];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal",
            Self::Vertical => "Vertical",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    Linear,
    EaseIn,
    #[default]
    EaseOut,
    EaseInOut,
    /// Goes a little past the end and settles back (M46 phase 7).
    Overshoot,
    /// Lands and bounces three times.
    Bounce,
    /// Springs past the end and wobbles to rest.
    Elastic,
}

impl Easing {
    /// Every easing, in picker order.
    pub const ALL: [Self; 7] = [
        Self::EaseOut,
        Self::Linear,
        Self::EaseIn,
        Self::EaseInOut,
        Self::Overshoot,
        Self::Bounce,
        Self::Elastic,
    ];

    /// English label (the editor passes it through `tl!`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::EaseIn => "Ease in",
            Self::EaseOut => "Ease out",
            Self::EaseInOut => "Ease in and out",
            Self::Overshoot => "Overshoot",
            Self::Bounce => "Bounce",
            Self::Elastic => "Elastic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionPathRestart {
    /// Start from the path's home; once finished, stay at the end and ignore further starts
    /// until the object is moved back or the slide is visited again.
    #[default]
    Stay,
    /// Start from the path's home every time, even mid-trip or after the end.
    StartOver,
    /// Start from the object's current offset and rotation: move on from where it stopped.
    Continue,
}

impl MotionPathRestart {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::Stay
    }
}

/// Which clock a motion path's timeline start belongs to. `start_ms` is counted from the start
/// of the slide (or layer) timeline either way; this says what happens when the object's own
/// start moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionPathClock {
    /// The start keeps its distance from the object's start: moving the object moves it.
    #[default]
    Object,
    /// The start stays at its time on the slide's (or layer's) timeline.
    Slide,
}

impl MotionPathClock {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::Object
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotionPath {
    pub id: String,
    /// The anchors the path passes through (2–100).
    pub points: Vec<Point>,
    /// One entry per segment (`points.len() - 1`), or empty: `None` is a straight segment, a
    /// pair is the cubic Bézier's two control points, in the same space as `points`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<Option<[Point; 2]>>,
    /// When the path starts by itself, in ms from the start of the object's slide or layer
    /// timeline; `None` when only a `move_on_path` trigger starts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<u32>,
    /// Whether `start_ms` follows the object when its start moves.
    #[serde(default, skip_serializing_if = "MotionPathClock::is_default")]
    pub clock: MotionPathClock,
    #[serde(default = "d1000")]
    pub duration_ms: u32,
    #[serde(default)]
    pub easing: Easing,
    #[serde(default = "yes")]
    pub relative: bool,
    /// Turn the object to follow the path's direction.
    #[serde(default, skip_serializing_if = "is_false")]
    pub orient: bool,
    /// Travel from the last point to the first.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reverse: bool,
    /// Travel there and back: `duration_ms` each way.
    #[serde(default, skip_serializing_if = "is_false")]
    pub auto_reverse: bool,
    /// What happens when this path is started again on the same object.
    #[serde(default, skip_serializing_if = "MotionPathRestart::is_default")]
    pub restart: MotionPathRestart,
    /// How many times one start travels the path (1–[`MAX_MOTION_REPEAT`]), each from the start
    /// of travel; with `auto_reverse` each is a round trip.
    #[serde(default = "one_pass", skip_serializing_if = "is_one_pass")]
    pub repeat: u32,
    /// Travel at this many slide pixels per second instead of over `duration_ms`
    /// ([`MOTION_SPEED_RANGE`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_px_s: Option<f32>,
}

/// Most times one start of a motion path may travel it.
pub const MAX_MOTION_REPEAT: u32 = 1_000;
/// Slowest and fastest `speed_px_s` of a motion path, in slide pixels per second.
pub const MOTION_SPEED_RANGE: (f32, f32) = (1.0, 10_000.0);

fn one_pass() -> u32 {
    1
}

fn is_one_pass(repeat: &u32) -> bool {
    *repeat == 1
}

/// Steps each curved segment of a motion path is split into by [`MotionPath::flattened`].
pub const MOTION_CURVE_STEPS: usize = 24;

impl MotionPath {
    /// The control points of segment `i` (from `points[i]` to `points[i + 1]`), or `None` when
    /// that segment is straight or has no entry.
    #[must_use]
    pub fn segment_controls(&self, i: usize) -> Option<[Point; 2]> {
        self.controls.get(i).copied().flatten()
    }

    /// The polyline everyone samples and draws: the anchors, with each curved segment split
    /// into [`MOTION_CURVE_STEPS`] straight steps.
    #[must_use]
    pub fn flattened(&self) -> Vec<Point> {
        let curves = (0..self.points.len().saturating_sub(1))
            .filter(|&i| self.segment_controls(i).is_some())
            .count();
        let mut out = Vec::with_capacity(
            self.points
                .len()
                .saturating_add(curves.saturating_mul(MOTION_CURVE_STEPS - 1)),
        );
        let Some(first) = self.points.first() else {
            return out;
        };
        out.push(*first);
        for (i, w) in self.points.windows(2).enumerate() {
            let (p0, p3) = (w[0], w[1]);
            match self.segment_controls(i) {
                Some([p1, p2]) => {
                    for k in 1..=MOTION_CURVE_STEPS {
                        if k == MOTION_CURVE_STEPS {
                            out.push(p3);
                        } else {
                            #[allow(clippy::cast_precision_loss)]
                            let t = k as f32 / MOTION_CURVE_STEPS as f32;
                            out.push(cubic_point(p0, p1, p2, p3, t));
                        }
                    }
                }
                None => out.push(p3),
            }
        }
        out
    }

    /// The controls the path keeps when its anchors become `new_points`: with the
    /// same count each control moves by its anchor's change (control 0 with the
    /// segment's start anchor, control 1 with its end anchor), clamped to ±100 000;
    /// with another count the path turns straight (no controls).
    #[must_use]
    pub fn controls_for_points(&self, new_points: &[Point]) -> Vec<Option<[Point; 2]>> {
        if new_points.len() != self.points.len() {
            return Vec::new();
        }
        let delta = |i: usize| match (self.points.get(i), new_points.get(i)) {
            (Some(a), Some(b)) => (b.x - a.x, b.y - a.y),
            _ => (0.0, 0.0),
        };
        let shift = |p: Point, d: (f32, f32)| {
            let clamp = |v: f32| {
                if v.is_finite() {
                    v.clamp(-MAX_OBJECT_FRAME_SIZE, MAX_OBJECT_FRAME_SIZE)
                } else {
                    0.0
                }
            };
            Point {
                x: clamp(p.x + d.0),
                y: clamp(p.y + d.1),
            }
        };
        self.controls
            .iter()
            .enumerate()
            .map(|(i, c)| c.map(|[c0, c1]| [shift(c0, delta(i)), shift(c1, delta(i + 1))]))
            .collect()
    }

    /// The path's length in slide pixels, along [`MotionPath::flattened`].
    #[must_use]
    pub fn length(&self) -> f32 {
        self.flattened()
            .windows(2)
            .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
            .sum()
    }

    /// How long travelling the path once in one direction lasts: `duration_ms`, or its length
    /// at `speed_px_s` (at least 1 ms, at most [`MAX_TIMELINE_DURATION_MS`]). A speed that is
    /// not a positive number is ignored.
    #[must_use]
    pub fn leg_ms(&self) -> u32 {
        let Some(speed) = self.speed_px_s.filter(|s| s.is_finite() && *s > 0.0) else {
            return self.duration_ms;
        };
        let ms = (f64::from(self.length()) / f64::from(speed) * 1000.0).round();
        if ms.is_finite() {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let ms = ms.clamp(1.0, f64::from(MAX_TIMELINE_DURATION_MS)) as u32;
            ms
        } else {
            self.duration_ms
        }
    }

    /// How long one pass lasts: a leg, or two (saturating) with `auto_reverse`.
    #[must_use]
    pub fn pass_ms(&self) -> u32 {
        if self.auto_reverse {
            self.leg_ms().saturating_mul(2)
        } else {
            self.leg_ms()
        }
    }

    /// How long a run of the path lasts: `repeat` passes (saturating).
    #[must_use]
    pub fn run_ms(&self) -> u32 {
        self.pass_ms().saturating_mul(self.repeat.max(1))
    }
}

/// The point at `t` in `[0, 1]` on the cubic Bézier `p0 p1 p2 p3`.
fn cubic_point(p0: Point, p1: Point, p2: Point, p3: Point, t: f32) -> Point {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point {
        x: a * p0.x + b * p1.x + c * p2.x + d * p3.x,
        y: a * p0.y + b * p1.y + c * p2.y + d * p3.y,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

pub(super) fn normal_state() -> String {
    "normal".to_owned()
}

pub(super) fn is_normal_state(s: &str) -> bool {
    s == "normal"
}

/// Most files a web object's folder source may hold.
pub const WEB_MAX_FILES: usize = 500;
/// Most bytes a web object's folder source may hold in total (100 MiB).
pub const WEB_MAX_BYTES: u64 = 100 * 1024 * 1024;
/// The entry file a folder source uses unless the author changes it.
pub const WEB_DEFAULT_ENTRY: &str = "index.html";

fn default_web_entry() -> String {
    WEB_DEFAULT_ENTRY.to_owned()
}

fn is_default_web_entry(entry: &str) -> bool {
    entry == WEB_DEFAULT_ENTRY
}

/// Where a [`ObjectKind::Web`] object gets its content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum WebSource {
    /// A page on the web. Only `https://` URLs are accepted.
    Url { url: String },
    /// A folder of HTML, CSS, JavaScript and media under `media/`.
    /// `path` is relative to `media/` and starts with `web/`; `entry` is a
    /// relative file inside it.
    Folder {
        path: String,
        #[serde(
            default = "default_web_entry",
            skip_serializing_if = "is_default_web_entry"
        )]
        entry: String,
    },
}

impl WebSource {
    /// The URL for a URL source.
    #[must_use]
    pub fn url(&self) -> Option<&str> {
        match self {
            Self::Url { url } => Some(url),
            Self::Folder { .. } => None,
        }
    }

    /// The folder path and entry file for a folder source.
    #[must_use]
    pub fn folder(&self) -> Option<(&str, &str)> {
        match self {
            Self::Folder { path, entry } => Some((path, entry)),
            Self::Url { .. } => None,
        }
    }

    /// The media path of the folder's entry file, relative to `media/`.
    #[must_use]
    pub fn entry_media_path(&self) -> Option<String> {
        let (path, entry) = self.folder()?;
        Some(format!("{path}/{entry}"))
    }

    /// The short label shown on the placeholder card: the site name for URLs,
    /// the entry filename for non-index folders, or the folder's last segment.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Url { url } => {
                let rest = url
                    .get(..8)
                    .filter(|p| p.eq_ignore_ascii_case("https://"))
                    .map_or(url.as_str(), |_| &url[8..]);
                let host = rest.split(['/', '?', '#']).next().unwrap_or(rest).trim();
                if host.is_empty() {
                    return url.clone();
                }
                let path = rest.strip_prefix(host).unwrap_or("");
                let host_lower = host.to_ascii_lowercase();
                match host_lower.as_str() {
                    "youtube.com"
                    | "www.youtube.com"
                    | "m.youtube.com"
                    | "youtu.be"
                    | "www.youtu.be"
                    | "youtube-nocookie.com"
                    | "www.youtube-nocookie.com" => "YouTube".to_owned(),
                    "vimeo.com" | "www.vimeo.com" | "player.vimeo.com" => "Vimeo".to_owned(),
                    "drive.google.com" => "Google Drive".to_owned(),
                    "docs.google.com" => {
                        if path.starts_with("/document/") {
                            "Google Docs".to_owned()
                        } else if path.starts_with("/spreadsheets/") {
                            "Google Sheets".to_owned()
                        } else if path.starts_with("/presentation/") {
                            "Google Slides".to_owned()
                        } else {
                            "docs.google.com".to_owned()
                        }
                    }
                    _ => host
                        .get(..4)
                        .filter(|p| p.eq_ignore_ascii_case("www.") && host.len() > 4)
                        .map_or(host, |_| &host[4..])
                        .to_owned(),
                }
            }
            Self::Folder { path, entry } => {
                if !entry.is_empty() && entry != WEB_DEFAULT_ENTRY {
                    let file = entry
                        .rsplit('/')
                        .next()
                        .filter(|name| !name.is_empty())
                        .unwrap_or(entry);
                    return file.to_owned();
                }
                path.rsplit('/')
                    .next()
                    .filter(|name| !name.is_empty())
                    .unwrap_or(path)
                    .to_owned()
            }
        }
    }
}

/// Whether `url` is an acceptable web-object address: `https://` with a host.
#[must_use]
pub fn is_valid_web_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    !host.is_empty()
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
        && !host.contains('@')
}

/// Whether `src` is a safe relative path to a picture the player can draw
/// (png, jpg, webp, gif or svg).
#[must_use]
pub fn is_image_src(src: &str) -> bool {
    if !is_safe_media_path(src) {
        return false;
    }
    let extension = src
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "svgz"
    )
}

/// Whether `path` is a safe relative media path (no root, drive, `..`, `"` or
/// empty segments), as used by object media sources.
#[must_use]
pub fn is_safe_media_path(path: &str) -> bool {
    if path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
        || path.contains('"')
    {
        return false;
    }
    if path.chars().any(char::is_control) {
        return false;
    }
    path.split('/')
        .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// Whether a folder source path is safe and lives under `web/`.
#[must_use]
pub fn is_valid_web_folder_path(path: &str) -> bool {
    is_safe_media_path(path)
        && path
            .strip_prefix("web/")
            .is_some_and(|name| !name.is_empty())
}

/// Whether a folder source entry is a safe relative file name.
#[must_use]
pub fn is_valid_web_entry(entry: &str) -> bool {
    is_safe_media_path(entry) && !entry.ends_with('/')
}

/// Whether a folder of `files` and `bytes` stays inside the web-object caps.
#[must_use]
pub fn web_folder_within_caps(files: usize, bytes: u64) -> bool {
    files <= WEB_MAX_FILES && bytes <= WEB_MAX_BYTES
}

// ---------------------------------------------------------------- input objects

/// Most characters a text-entry input may accept. `0` means no limit.
pub const MAX_INPUT_CHARS: u32 = 10_000;
/// A radio group has at least this many options.
pub const MIN_RADIO_OPTIONS: usize = 2;
/// A radio group has at most this many options.
pub const MAX_RADIO_OPTIONS: usize = 20;

/// Horizontal or vertical: a slider's track, or an animation effect's orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    #[default]
    Horizontal,
    Vertical,
}

fn is_default_orientation(value: &Orientation) -> bool {
    *value == Orientation::Horizontal
}

fn default_start_angle() -> f32 {
    -135.0
}

fn default_end_angle() -> f32 {
    135.0
}

fn is_default_start_angle(value: &f32) -> bool {
    (*value - default_start_angle()).abs() <= f32::EPSILON
}

fn is_default_end_angle(value: &f32) -> bool {
    (*value - default_end_angle()).abs() <= f32::EPSILON
}

fn repair_finite(value: f64, fallback: f64) -> f64 {
    if value.is_finite() { value } else { fallback }
}

fn deserialize_input_min<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(repair_finite(f64::deserialize(deserializer)?, 0.0))
}

fn deserialize_input_max<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(repair_finite(f64::deserialize(deserializer)?, 100.0))
}

fn deserialize_input_step<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(repair_finite(f64::deserialize(deserializer)?, 0.0).max(0.0))
}

fn deserialize_start_angle<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(if value.is_finite() {
        value.clamp(-360.0, 360.0)
    } else {
        default_start_angle()
    })
}

fn deserialize_end_angle<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(if value.is_finite() {
        value.clamp(-360.0, 360.0)
    } else {
        default_end_angle()
    })
}

/// One option of a radio-button group. `value` is what the variable stores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadioOption {
    pub label: String,
    pub value: String,
}

// ---------------------------------------------------------------- library icons

/// The side of the square box an icon's path is drawn in.
pub const ICON_VIEW_BOX: f32 = 24.0;
/// Upper bound on an icon's path data, in bytes.
pub const ICON_MAX_PATH: usize = 64 * 1024;
/// Upper bound on an icon's library name, in bytes.
pub const ICON_MAX_NAME: usize = 64;

/// Longest button set name in bytes.
pub const BUTTON_SET_MAX_NAME: usize = 64;
/// Upper bound on [`IconBackground::padding`].
pub const ICON_MAX_PADDING: f32 = 0.4;

/// The default glyph colour of a new icon.
#[must_use]
pub fn icon_fill() -> Color {
    Color("#1F1F1F".into())
}

/// Where a [`ButtonIcon`] sits against the button's label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonIconPosition {
    /// Before the label.
    #[default]
    Left,
    /// After the label.
    Right,
    /// Above the label.
    Top,
    /// The icon alone; the label stays as the accessible name.
    Only,
}

impl ButtonIconPosition {
    /// Every position, in the order the ribbon lists them.
    pub const ALL: [ButtonIconPosition; 4] = [Self::Left, Self::Right, Self::Top, Self::Only];

    /// Whether this is the default (`Left`).
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::Left)
    }
}

/// A library icon inside a button. The button keeps its own path data (like
/// [`ObjectKind::Icon`]) so the player draws it without the icon library. The icon takes
/// the label's colour unless `color` is set; button states do not restyle it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ButtonIcon {
    /// The library name (`arrow_forward`).
    pub name: String,
    /// The library style the path came from. Omitted when `filled`.
    #[serde(default, skip_serializing_if = "IconStyle::is_default")]
    pub style: IconStyle,
    /// SVG path data in an [`ICON_VIEW_BOX`]-sized square.
    pub path: String,
    /// Fill with the even-odd rule. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub even_odd: bool,
    /// Where the icon sits. Omitted when `left`.
    #[serde(default, skip_serializing_if = "ButtonIconPosition::is_default")]
    pub position: ButtonIconPosition,
    /// The icon's colour. Omitted when it follows the label's colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

/// The drawing style of a library icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconStyle {
    #[default]
    Filled,
    Outlined,
    Round,
    Sharp,
}

impl IconStyle {
    /// Every style, in the library's order.
    pub const ALL: [IconStyle; 4] = [Self::Filled, Self::Outlined, Self::Round, Self::Sharp];

    /// Whether this is the default (`Filled`).
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::Filled)
    }

    /// The `course.json` name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Filled => "filled",
            Self::Outlined => "outlined",
            Self::Round => "round",
            Self::Sharp => "sharp",
        }
    }
}

/// The shape behind an icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconBackgroundShape {
    #[default]
    Circle,
    Square,
    Rounded,
}

impl IconBackgroundShape {
    /// Every shape, in menu order.
    pub const ALL: [IconBackgroundShape; 3] = [Self::Circle, Self::Square, Self::Rounded];
}

/// A filled shape behind an icon's glyph. It fills the frame (a circle uses the
/// frame's shorter side), and the glyph is inset by `padding`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IconBackground {
    #[serde(default)]
    pub shape: IconBackgroundShape,
    pub fill: Color,
    /// A border around the shape. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Outline>,
    /// Space between the shape's edge and the glyph, as a fraction of the frame's
    /// shorter side, `0..=0.4`. Default 0.2.
    #[serde(default = "icon_padding")]
    pub padding: f32,
}

/// The default [`IconBackground::padding`].
#[must_use]
pub fn icon_padding() -> f32 {
    0.2
}

// ---------------------------------------------------------------- markers and panels

/// The icon drawn inside a marker dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerIcon {
    #[default]
    Info,
    Plus,
    Question,
    Star,
    Pin,
}

fn is_default_marker_icon(icon: &MarkerIcon) -> bool {
    *icon == MarkerIcon::Info
}

/// Preferred placement of a marker label relative to its dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerLabelSide {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

pub const MIN_MARKER_LABEL_WIDTH: f32 = 80.0;
pub const MAX_MARKER_LABEL_WIDTH: f32 = 800.0;

/// Whether a scrolling panel draws its scrollbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrollBar {
    #[default]
    Visible,
    Hidden,
}

fn is_default_scroll_bar(bar: &ScrollBar) -> bool {
    *bar == ScrollBar::Visible
}

/// How a [`ObjectKind::Timer`] prints its remaining time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerFormat {
    /// `minutes:seconds`, with minutes rolling up past 60 (`90:00`).
    #[default]
    MmSs,
    /// A plain whole-second count.
    Seconds,
    /// Nothing is drawn in the player; the canvas shows a labelled placeholder.
    Hidden,
}

fn is_default_timer_format(format: &TimerFormat) -> bool {
    *format == TimerFormat::MmSs
}

/// Longest duration a timer may count down from, in milliseconds (24 hours).
pub const MAX_TIMER_DURATION_MS: u32 = 86_400_000;
/// Duration a timer gets when the JSON omits it.
pub const DEFAULT_TIMER_DURATION_MS: u32 = 60_000;

fn default_timer_duration() -> u32 {
    DEFAULT_TIMER_DURATION_MS
}

fn deserialize_timer_duration<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = i64::deserialize(deserializer)?;
    Ok(value.clamp(1, i64::from(MAX_TIMER_DURATION_MS)) as u32)
}

/// The read-only variable name holding a timer's remaining whole seconds.
#[must_use]
pub fn timer_remaining_variable(object_id: &str) -> String {
    format!("Timer.{object_id}.Remaining")
}

/// The timer object id named by a `Timer.<id>.Remaining` variable, if it is one.
#[must_use]
pub fn timer_id_for_remaining_variable(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("Timer.")?;
    let id = rest.strip_suffix(".Remaining")?;
    if id.is_empty() { None } else { Some(id) }
}

/// Whether `name` is the `Timer.<id>.Remaining` variable of a timer on `slide`.
#[must_use]
pub fn is_timer_remaining_variable_on(slide: &Slide, name: &str) -> bool {
    let Some(id) = timer_id_for_remaining_variable(name) else {
        return false;
    };
    slide
        .object(id)
        .is_some_and(|(o, _)| matches!(o.kind, ObjectKind::Timer { .. }))
}

/// Whole seconds remaining, rounded up, so a timer shows its full duration
/// until a whole second has elapsed.
#[must_use]
pub fn timer_remaining_seconds(remaining_ms: u32) -> u64 {
    u64::from(remaining_ms).div_ceil(1000)
}

/// The text a timer shows for `remaining_ms` in `format`. `hidden` shows nothing.
#[must_use]
pub fn format_timer_text(remaining_ms: u32, format: TimerFormat) -> String {
    match format {
        TimerFormat::Hidden => String::new(),
        TimerFormat::Seconds => timer_remaining_seconds(remaining_ms).to_string(),
        TimerFormat::MmSs => {
            let seconds = timer_remaining_seconds(remaining_ms);
            format!("{:02}:{:02}", seconds / 60, seconds % 60)
        }
    }
}

/// How a [`ObjectKind::ProgressMeter`] fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeterStyle {
    #[default]
    Bar,
    Ring,
}

fn is_default_meter_style(style: &MeterStyle) -> bool {
    *style == MeterStyle::Bar
}

/// Largest `content_height` a scrolling panel may store, in slide pixels.
pub const MAX_SCROLL_CONTENT_HEIGHT: f32 = 20_000.0;

/// Maximum number of `hidden_base_objects` entries on a single layer.
pub const MAX_HIDDEN_BASE_OBJECTS: usize = 500;

/// Maximum byte length of a single `hidden_base_objects` entry.
pub const MAX_HIDDEN_BASE_OBJECT_ID_BYTES: usize = 4096;

/// Largest duration a slide, layer, or master may store (24 hours in ms).
pub const MAX_TIMELINE_DURATION_MS: u32 = 86_400_000;

/// Largest width or height an object frame may store, in slide pixels.
pub const MAX_OBJECT_FRAME_SIZE: f32 = 100_000.0;

/// Largest text size (font size, bullet size) a file may hold, in slide pixels.
pub const MAX_TEXT_SIZE: f32 = 400.0;

/// Largest outline or border width a file may hold, in slide pixels.
pub const MAX_OUTLINE_WIDTH: f32 = 50.0;

/// Largest paragraph space before or after a file may hold, in slide pixels.
pub const MAX_PARAGRAPH_SPACING: f32 = 200.0;

/// Largest shadow offset (either direction, either sign) a file may hold, in slide pixels.
pub const MAX_SHADOW_OFFSET: f32 = 200.0;

/// Largest shadow blur a file may hold, in slide pixels.
pub const MAX_SHADOW_BLUR: f32 = 100.0;

/// The most shadows one object can have, inner and outer together.
pub const MAX_SHADOWS_PER_OBJECT: usize = 4;

/// Largest glow size a file may hold, in slide pixels.
pub const MAX_GLOW_SIZE: f32 = 100.0;

/// Largest table cell margin a file may hold, in slide pixels.
pub const MAX_CELL_MARGIN: f32 = 500.0;

/// The default marker dot size, in slide pixels. Marker body text scales with the dot.
pub const DEFAULT_MARKER_DOT_SIZE: f32 = 36.0;

/// Clamp `value` to `lo..=hi` without ever panicking.
///
/// If `lo > hi`, `hi` is used for both bounds. If `value` is non-finite, the
/// ordered lower bound is returned. Non-finite bounds are handled safely.
#[must_use]
pub fn safe_clamp(value: f32, lo: f32, hi: f32) -> f32 {
    let (lo, hi) = match (lo.is_nan(), hi.is_nan()) {
        (true, true) => return 0.0,
        (true, false) => (hi, hi),
        (false, true) => (lo, lo),
        (false, false) => {
            if lo > hi {
                (hi, hi)
            } else {
                (lo, hi)
            }
        }
    };
    if !value.is_finite() {
        return lo;
    }
    value.clamp(lo, hi)
}

/// Clamp an ordered `value` to `lo..=hi` without ever panicking.
///
/// If `lo > hi`, `hi` is used for both bounds.
#[must_use]
pub fn safe_clamp_ord<T: Ord + Copy>(value: T, lo: T, hi: T) -> T {
    let lo = lo.min(hi);
    value.clamp(lo, hi)
}

fn deserialize_scroll_content_height<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    Ok(if value.is_finite() {
        value.clamp(0.0, MAX_SCROLL_CONTENT_HEIGHT)
    } else {
        0.0
    })
}

/// Clamp a panel scroll offset into `0..=` the content that can scroll.
///
/// The result is always finite. A non-finite offset becomes 0, and a panel
/// whose content fits its frame never scrolls.
#[must_use]
pub fn clamp_panel_offset(content_height: f32, viewport_height: f32, offset: f32) -> f32 {
    let content = if content_height.is_finite() {
        content_height.max(0.0)
    } else {
        0.0
    };
    let viewport = if viewport_height.is_finite() {
        viewport_height.max(0.0)
    } else {
        0.0
    };
    let max = (content - viewport).max(0.0);
    if offset.is_finite() {
        offset.clamp(0.0, max)
    } else {
        0.0
    }
}

/// Which input widget an object is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    TextEntry,
    Slider,
    Dial,
    Checkbox,
    RadioGroup,
}

impl ObjectKind {
    /// The input kind this object is, or `None` for non-input objects.
    #[must_use]
    pub fn input_kind(&self) -> Option<InputKind> {
        match self {
            Self::TextEntry { .. } => Some(InputKind::TextEntry),
            Self::Slider { .. } => Some(InputKind::Slider),
            Self::Dial { .. } => Some(InputKind::Dial),
            Self::Checkbox { .. } => Some(InputKind::Checkbox),
            Self::RadioGroup { .. } => Some(InputKind::RadioGroup),
            _ => None,
        }
    }

    /// The input's variable and the kind it must have.
    #[must_use]
    pub fn input_variable(&self) -> Option<(&str, super::types::ValueKind)> {
        match self {
            Self::TextEntry { variable, .. } | Self::RadioGroup { variable, .. } => {
                Some((variable.as_str(), super::types::ValueKind::Text))
            }
            Self::Slider { variable, .. }
            | Self::Dial { variable, .. }
            | Self::ProgressMeter { variable, .. } => {
                Some((variable.as_str(), super::types::ValueKind::Number))
            }
            Self::Checkbox { variable, .. } => {
                Some((variable.as_str(), super::types::ValueKind::Bool))
            }
            _ => None,
        }
    }

    /// The label an input announces to assistive technology when it has no
    /// author description. Empty for non-input objects.
    #[must_use]
    pub fn input_label(&self) -> Option<&str> {
        match self {
            Self::TextEntry { placeholder, .. } => Some(placeholder.as_str()),
            Self::Checkbox { label, .. } => Some(label.as_str()),
            Self::RadioGroup { .. } => None,
            Self::Slider { .. } => None,
            Self::Dial { .. } => None,
            _ => None,
        }
    }
}

/// Clamp `value` into `min..=max`, then snap it to `step` measured from `min`.
///
/// `step` of zero (or below) means continuous: only the clamp applies. The
/// result is always finite and inside the range when the inputs are.
#[must_use]
pub fn snap_to_step(min: f64, max: f64, step: f64, value: f64) -> f64 {
    if !value.is_finite() {
        return if min.is_finite() { min } else { 0.0 };
    }
    let (low, high) = if min.is_finite() && max.is_finite() && min <= max {
        (min, max)
    } else {
        (0.0, 0.0)
    };
    let clamped = value.clamp(low, high);
    if !step.is_finite() || step <= 0.0 {
        return clamped;
    }
    let steps = ((clamped - low) / step).round();
    let snapped = low + steps * step;
    if snapped.is_finite() {
        snapped.clamp(low, high)
    } else {
        clamped
    }
}

/// Most cue points one video object may have.
pub const MAX_CUES: usize = 200;

/// One interactive-video cue point, at `at_ms` milliseconds into the video.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub id: String,
    pub at_ms: f64,
    pub name: String,
    /// Stop the video here and hold it until a trigger resumes it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pause: bool,
}

impl Cue {
    /// The cue time as whole milliseconds, clamped into the `u64` range.
    #[must_use]
    pub fn at_ms_u64(&self) -> u64 {
        if !self.at_ms.is_finite() || self.at_ms <= 0.0 {
            0
        } else if self.at_ms >= u64::MAX as f64 {
            u64::MAX
        } else {
            self.at_ms.round() as u64
        }
    }
}

/// Sort cues by time and repair a non-finite or negative time to 0, like the
/// model's other numeric fields. Authored order breaks ties.
pub fn sort_and_repair_cues(cues: &mut [Cue]) {
    for cue in cues.iter_mut() {
        cue.at_ms = if cue.at_ms.is_finite() {
            cue.at_ms.max(0.0)
        } else {
            0.0
        };
    }
    cues.sort_by(|a, b| a.at_ms.total_cmp(&b.at_ms));
}

fn deserialize_cues<'de, D>(deserializer: D) -> Result<Vec<Cue>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut cues = Vec::<Cue>::deserialize(deserializer)?;
    sort_and_repair_cues(&mut cues);
    Ok(cues)
}

/// Longest trim point an audio or video object may declare, in milliseconds
/// (24 hours).
pub const MAX_TRIM_MS: u64 = 86_400_000;
/// Slowest playback rate an author can give a sound or video.
pub const MIN_MEDIA_RATE: f32 = 0.5;
/// Fastest playback rate an author can give a sound or video.
pub const MAX_MEDIA_RATE: f32 = 2.0;

/// The kept window of an audio or video clip, in file time.
///
/// `start_ms` is where playback begins; `end_ms` is where it ends, or `None`
/// for the rest of the file. Stored on [`ObjectKind::Audio`] and
/// [`ObjectKind::Video`] and omitted from JSON when unset, so existing courses
/// stay byte-identical.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trim {
    pub start_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u64>,
}

/// Most removed parts one audio or video object may declare.
pub const MAX_MEDIA_CUTS: usize = 64;
/// Most author split points one audio or video object may declare.
pub const MAX_MEDIA_SPLITS: usize = 64;
/// Shortest removed part a cut may declare, in milliseconds.
pub const MIN_MEDIA_CUT_MS: u64 = 100;
/// Shortest kept part a cut may leave, in milliseconds.
pub const MIN_MEDIA_KEPT_MS: u64 = 100;

/// One removed part of an audio or video clip, in file time.
///
/// The range is half-open, `[start_ms, end_ms)`: a position at `start_ms`
/// is removed, a position at `end_ms` is kept. Stored on
/// [`ObjectKind::Audio`] and [`ObjectKind::Video`] next to `trim` and
/// omitted from JSON when there are no cuts, so existing courses stay
/// byte-identical. Cuts are sorted by start on load; nothing is merged or
/// dropped there, so validation can report what was wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaCut {
    pub start_ms: u64,
    pub end_ms: u64,
}

fn deserialize_media_cuts<'de, D>(deserializer: D) -> Result<Vec<MediaCut>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut cuts = Vec::<MediaCut>::deserialize(deserializer)?;
    cuts.sort();
    Ok(cuts)
}

fn deserialize_media_splits<'de, D>(deserializer: D) -> Result<Vec<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut splits = Vec::<u64>::deserialize(deserializer)?;
    splits.sort_unstable();
    Ok(splits)
}

/// Per-object publish compression override for [`ObjectKind::Audio`] and [`ObjectKind::Video`].
///
/// `None` follows the course's Output quality setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaCompression {
    Original,
    High,
    Standard,
    Light,
}

impl MediaCompression {
    /// Converts this compression setting into the matching [`coursecraft_codecs::Preset`].
    #[must_use]
    pub fn to_preset(self) -> coursecraft_codecs::Preset {
        match self {
            Self::Original => coursecraft_codecs::Preset::Original,
            Self::High => coursecraft_codecs::Preset::High,
            Self::Standard => coursecraft_codecs::Preset::Standard,
            Self::Light => coursecraft_codecs::Preset::Light,
        }
    }
}

/// Visibility of the learner playback bar on a video object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoControls {
    #[default]
    None,
    OnHover,
    Always,
}

impl VideoControls {
    /// Returns `true` when no learner playback bar is shown.
    #[must_use]
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

fn full_volume() -> f32 {
    1.0
}

/// `rate` as a playback rate the player can use: 1 when it is not a number, else held
/// within [`MIN_MEDIA_RATE`]`..=`[`MAX_MEDIA_RATE`].
#[must_use]
pub fn sane_media_rate(rate: f32) -> f32 {
    if rate.is_finite() {
        rate.clamp(MIN_MEDIA_RATE, MAX_MEDIA_RATE)
    } else {
        1.0
    }
}

/// Whether a clip at this rate plays as recorded, as [`crate::ClipMap`] counts it.
#[must_use]
pub fn is_normal_media_rate(rate: &f32) -> bool {
    (sane_media_rate(*rate) - 1.0).abs() < 0.0005
}

fn deserialize_media_rate<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(sane_media_rate(f32::deserialize(deserializer)?))
}

fn is_full_volume(value: &f32) -> bool {
    !value.is_finite() || (*value - 1.0).abs() <= f32::EPSILON
}

pub(super) fn half_volume() -> f32 {
    0.5
}

pub(super) fn is_half_volume(value: &f32) -> bool {
    !value.is_finite() || (*value - 0.5).abs() <= f32::EPSILON
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ObjectKind {
    Text {
        text: String,
        #[serde(default)]
        style: TextStyle,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        runs: Vec<TextRun>,
        /// Styles for the `\n`-separated paragraphs of `text`. Missing entries
        /// use the defaults; extra entries are ignored. Omitted when empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paragraphs: Vec<Paragraph>,
        #[serde(default, skip_serializing_if = "is_default_autofit")]
        autofit: Autofit,
        /// Id of the named text style this box was last given. The box keeps
        /// its own concrete style; a link to a missing style is a warning.
        /// Omitted when unlinked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_style: Option<String>,
        /// Optional border around the text box. Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline: Option<Outline>,
        /// Optional solid colour filling the text box behind its text. Omitted when
        /// unset (no fill), so existing courses stay byte-identical.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Color>,
        /// When true, the box acts as point text (`style.wrap == false`, `autofit == None`):
        /// its width and height fit its content automatically as text or style changes.
        /// Omitted when false so existing courses stay byte-identical.
        #[serde(default, skip_serializing_if = "is_false")]
        point_text: bool,
    },
    Shape {
        shape: ShapeKind,
        fill: Color,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill_style: Option<FillStyle>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline: Option<Outline>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<ShapeText>,
        /// Per-kind adjustment values. Empty means the kind's defaults.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        adjust: Vec<f32>,
        /// Optional mirrored, fading copy below the shape (the fill; see
        /// `docs/spec/course-model.md`). Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reflection: Option<Reflection>,
        /// Optional feathered edge, in slide pixels (`0..=200`). Omitted when unset.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "deserialize_soft_edge"
        )]
        soft_edge: Option<f32>,
        /// Optional 3-D look (tilt, perspective, depth, bevel). Omitted when unset.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "deserialize_effect_3d"
        )]
        effect_3d: Option<Effect3d>,
    },
    Image {
        src: String,
        #[serde(default)]
        alt: String,
        /// The part of the source picture the frame shows, in fractions of the
        /// source (0..=1). Omitted means the whole picture. See [`CropRect`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crop: Option<CropRect>,
        /// Optional border around the picture. Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline: Option<Outline>,
        /// Optional preset shape mask (e.g. `Ellipse`). Omitted when rectangular.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shape: Option<ShapeKind>,
        /// Optional brightness, contrast and recolour of the picture. Omitted
        /// when unset (or when every value is neutral).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        adjust: Option<PictureAdjust>,
        /// Optional mirrored, fading copy below the picture.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reflection: Option<Reflection>,
        /// Optional feathered edge, in slide pixels (`0..=200`). Omitted when unset.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "deserialize_soft_edge"
        )]
        soft_edge: Option<f32>,
        /// Optional 3-D look (tilt, perspective, depth, bevel). Omitted when unset.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "deserialize_effect_3d"
        )]
        effect_3d: Option<Effect3d>,
        /// A click, Enter or Space opens the picture enlarged over the slide
        /// (see "Zoom picture" in `docs/spec/triggers.md`). Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        zoomable: bool,
        /// Optional designer frame around the picture. Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<PictureFrame>,
        /// Per-object publish compression override. Omitted when unset (uses course setting).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        compression: Option<MediaCompression>,
    },
    Audio {
        src: String,
        #[serde(default)]
        autoplay: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        captions: Option<String>,
        /// Captions in other languages than the first ones; omitted when none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        caption_tracks: Vec<crate::CaptionTrack>,
        /// Playback volume in `0..=1`; omitted when 1.
        #[serde(default = "full_volume", skip_serializing_if = "is_full_volume")]
        volume: f32,
        /// The kept part of the clip, in file time. Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trim: Option<Trim>,
        /// Removed parts of the clip, in file time, sorted on load.
        /// Omitted when empty.
        #[serde(
            default,
            deserialize_with = "deserialize_media_cuts",
            skip_serializing_if = "Vec::is_empty"
        )]
        cuts: Vec<MediaCut>,
        /// Author split points in file time, sorted on load. They never
        /// affect playback; they exist so a split is saved and undoable.
        /// Omitted when empty.
        #[serde(
            default,
            deserialize_with = "deserialize_media_splits",
            skip_serializing_if = "Vec::is_empty"
        )]
        splits: Vec<u64>,
        /// Per-object publish compression override. Omitted when unset (uses course setting).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        compression: Option<MediaCompression>,
        /// Linear fade-in duration in ms (0 = none), clamped to `0..=MAX_TRIM_MS`. Omitted when 0.
        #[serde(
            default,
            deserialize_with = "deserialize_fade_ms",
            skip_serializing_if = "is_zero_u64"
        )]
        fade_in_ms: u64,
        /// Linear fade-out duration in ms (0 = none), clamped to `0..=MAX_TRIM_MS`. Omitted when 0.
        #[serde(
            default,
            deserialize_with = "deserialize_fade_ms",
            skip_serializing_if = "is_zero_u64"
        )]
        fade_out_ms: u64,
        /// Restart at trim start when playback ends. Omitted when false.
        #[serde(rename = "loop", default, skip_serializing_if = "is_false")]
        loop_playback: bool,
        /// The author's playback rate, `0.5..=2`: 1 plays as recorded. The learner's
        /// playback speed multiplies it. Omitted when 1.
        #[serde(
            default = "full_volume",
            deserialize_with = "deserialize_media_rate",
            skip_serializing_if = "is_normal_media_rate"
        )]
        rate: f32,
        /// The words, voice and engine of a narration made from text, so that it can be made
        /// again. Never published. Omitted when none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        narration: Option<Box<crate::Narration>>,
    },
    Video {
        src: String,
        #[serde(default)]
        autoplay: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        captions: Option<String>,
        /// Captions in other languages than the first ones; omitted when none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        caption_tracks: Vec<crate::CaptionTrack>,
        /// Playback volume in `0..=1`; omitted when 1.
        #[serde(default = "full_volume", skip_serializing_if = "is_full_volume")]
        volume: f32,
        /// The kept part of the clip, in file time. Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trim: Option<Trim>,
        /// Removed parts of the clip, in file time, sorted on load.
        /// Omitted when empty.
        #[serde(
            default,
            deserialize_with = "deserialize_media_cuts",
            skip_serializing_if = "Vec::is_empty"
        )]
        cuts: Vec<MediaCut>,
        /// Author split points in file time, sorted on load. They never
        /// affect playback; they exist so a split is saved and undoable.
        /// Omitted when empty.
        #[serde(
            default,
            deserialize_with = "deserialize_media_splits",
            skip_serializing_if = "Vec::is_empty"
        )]
        splits: Vec<u64>,
        /// Cue points, sorted by `at_ms` on load. Omitted when empty.
        #[serde(
            default,
            deserialize_with = "deserialize_cues",
            skip_serializing_if = "Vec::is_empty"
        )]
        cues: Vec<Cue>,
        /// Optional poster image shown before playback starts. Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        poster: Option<String>,
        /// Per-object publish compression override. Omitted when unset (uses course setting).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        compression: Option<MediaCompression>,
        /// Play this video in a modal overlay window instead of inline on the slide. Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        new_window: bool,
        /// Linear fade-in duration in ms (0 = none), clamped to `0..=MAX_TRIM_MS`. Omitted when 0.
        #[serde(
            default,
            deserialize_with = "deserialize_fade_ms",
            skip_serializing_if = "is_zero_u64"
        )]
        fade_in_ms: u64,
        /// Linear fade-out duration in ms (0 = none), clamped to `0..=MAX_TRIM_MS`. Omitted when 0.
        #[serde(
            default,
            deserialize_with = "deserialize_fade_ms",
            skip_serializing_if = "is_zero_u64"
        )]
        fade_out_ms: u64,
        /// Learner playback bar over the bottom of the video. Omitted when `none`.
        #[serde(default, skip_serializing_if = "VideoControls::is_none")]
        controls: VideoControls,
        /// The author's playback rate, `0.5..=2`: 1 plays as recorded. The learner's
        /// playback speed multiplies it. Omitted when 1.
        #[serde(
            default = "full_volume",
            deserialize_with = "deserialize_media_rate",
            skip_serializing_if = "is_normal_media_rate"
        )]
        rate: f32,
        /// Restart at trim start when playback ends. Omitted when false.
        #[serde(rename = "loop", default, skip_serializing_if = "is_false")]
        loop_playback: bool,
    },
    /// A web page shown as an iframe in the published course.
    Web {
        source: WebSource,
        #[serde(default, skip_serializing_if = "is_false")]
        trusted: bool,
        /// Set by publish, never by the editor: the published folder holds only
        /// the `entry` file. The player shows such a lone PDF without an iframe
        /// sandbox (the sandbox blocks the browser's PDF viewer); a PDF with
        /// other files beside it keeps the normal sandbox. Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        single_file: bool,
    },
    /// A field the learner types text into. Writes a text variable on commit.
    TextEntry {
        variable: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        placeholder: String,
        #[serde(default, skip_serializing_if = "is_false")]
        multiline: bool,
        /// Maximum characters accepted; `0` means no limit.
        #[serde(default, skip_serializing_if = "is_zero_u32")]
        max_chars: u32,
    },
    /// A horizontal or vertical slider writing a number variable.
    Slider {
        variable: String,
        #[serde(deserialize_with = "deserialize_input_min")]
        min: f64,
        #[serde(deserialize_with = "deserialize_input_max")]
        max: f64,
        #[serde(default, deserialize_with = "deserialize_input_step")]
        step: f64,
        #[serde(default, skip_serializing_if = "is_default_orientation")]
        orientation: Orientation,
        /// Thumb diameter in slide pixels; omitted when the default 20.
        #[serde(
            default,
            deserialize_with = "deserialize_slider_handle_size",
            skip_serializing_if = "is_default_slider_handle_size"
        )]
        handle_size: Option<f32>,
    },
    /// A knob writing a number variable. Angles are clockwise degrees from 12 o'clock.
    Dial {
        variable: String,
        #[serde(deserialize_with = "deserialize_input_min")]
        min: f64,
        #[serde(deserialize_with = "deserialize_input_max")]
        max: f64,
        #[serde(default, deserialize_with = "deserialize_input_step")]
        step: f64,
        #[serde(
            default = "default_start_angle",
            deserialize_with = "deserialize_start_angle",
            skip_serializing_if = "is_default_start_angle"
        )]
        start_angle: f32,
        #[serde(
            default = "default_end_angle",
            deserialize_with = "deserialize_end_angle",
            skip_serializing_if = "is_default_end_angle"
        )]
        end_angle: f32,
    },
    /// A true/false checkbox writing a bool variable.
    Checkbox {
        variable: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
    },
    /// A single-choice group writing the selected option's value to a text variable.
    RadioGroup {
        variable: String,
        options: Vec<RadioOption>,
    },
    /// A pulsing dot that opens a small rich-text label when toggled.
    Marker {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
        /// The label's body, using the same runs and paragraphs model as a text box.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        body: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        runs: Vec<TextRun>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paragraphs: Vec<Paragraph>,
        #[serde(default, skip_serializing_if = "is_default_marker_icon")]
        icon: MarkerIcon,
        /// Dot colour; the theme accent when omitted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        /// Card width in slide pixels; fitted to the text when omitted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label_width: Option<f32>,
        /// Preferred card placement; automatic when omitted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label_side: Option<MarkerLabelSide>,
    },
    /// A frame whose child objects scroll inside it.
    ScrollPanel {
        /// Total scrollable content height in slide pixels.
        #[serde(deserialize_with = "deserialize_scroll_content_height")]
        content_height: f32,
        #[serde(default, skip_serializing_if = "is_default_scroll_bar")]
        bar: ScrollBar,
    },
    /// A countdown. Counts down from `duration_ms` in `coursecraft-logic`
    /// while its owning timeline runs; autostart begins at `timing.start_ms`.
    Timer {
        #[serde(
            default = "default_timer_duration",
            deserialize_with = "deserialize_timer_duration"
        )]
        duration_ms: u32,
        #[serde(default, skip_serializing_if = "is_default_timer_format")]
        format: TimerFormat,
        /// Start when the slide clock reaches the object's start time.
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        autostart: bool,
        /// The digits' text style, like a text box's.
        #[serde(default)]
        style: TextStyle,
    },
    /// A bar or ring showing a number variable's value between `min` and `max`.
    ProgressMeter {
        variable: String,
        #[serde(deserialize_with = "deserialize_input_min")]
        min: f64,
        #[serde(deserialize_with = "deserialize_input_max")]
        max: f64,
        #[serde(default, skip_serializing_if = "is_default_meter_style")]
        style: MeterStyle,
        /// Draw the percentage in the middle.
        #[serde(default, skip_serializing_if = "is_false")]
        show_value: bool,
    },
    /// A Lottie animation played through the shared media runtime.
    Lottie {
        /// A `.json` or `.lottie` file under `media/`.
        src: String,
        /// Loop playback (`true` by default, omitted when true).
        #[serde(rename = "loop", default = "yes", skip_serializing_if = "is_true")]
        loop_playback: bool,
        /// Start when the timeline reaches the object's `start_ms`
        /// (`true` by default, omitted when true).
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        autoplay: bool,
        /// Playback rate, `0.1..=4`; omitted when 1.
        #[serde(
            default = "default_speed",
            deserialize_with = "deserialize_speed",
            skip_serializing_if = "is_default_speed"
        )]
        speed: f32,
    },
    Button {
        label: String,
        #[serde(default = "button_fill")]
        fill: Color,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill_style: Option<FillStyle>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<TextStyle>,
        /// An icon drawn with the label, or alone. Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<ButtonIcon>,
        /// A border drawn along the button's rounded edge (the shape outline type; states
        /// override it like the fill). Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline: Option<Outline>,
        /// Optional mirrored, fading copy below the shape (the fill; see
        /// `docs/spec/course-model.md`). Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reflection: Option<Reflection>,
        /// Optional feathered edge, in slide pixels (`0..=200`). Omitted when unset.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "deserialize_soft_edge"
        )]
        soft_edge: Option<f32>,
        /// Optional 3-D look (tilt, perspective, depth, bevel). Omitted when unset.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "deserialize_effect_3d"
        )]
        effect_3d: Option<Effect3d>,
    },
    Path {
        #[serde(flatten)]
        path: Path,
    },
    /// A vector icon from the bundled icon library (`coursecraft-icons`). The
    /// object keeps its own path data, so the player draws it without the library.
    Icon {
        /// The library name (`arrow_forward`), used to change style or icon.
        name: String,
        /// The library style the path came from. Omitted when `filled`.
        #[serde(default, skip_serializing_if = "IconStyle::is_default")]
        style: IconStyle,
        /// SVG path data in an [`ICON_VIEW_BOX`]-sized square, fitted into the frame.
        path: String,
        /// Fill the path with the even-odd rule instead of non-zero. Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        even_odd: bool,
        /// The glyph's colour.
        #[serde(default = "icon_fill")]
        fill: Color,
        /// A stroke along the glyph's edges, in slide pixels. Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline: Option<Outline>,
        /// A shape drawn behind the glyph. Omitted when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        background: Option<IconBackground>,
    },
    /// A grid of rich-text cells. Column widths and row heights are fractions
    /// summing to 1, normalised on load.
    Table {
        #[serde(default, deserialize_with = "deserialize_table_columns")]
        columns: Vec<f32>,
        #[serde(default, deserialize_with = "deserialize_table_rows")]
        rows: Vec<TableRow>,
        #[serde(default, skip_serializing_if = "TableBorders::is_empty")]
        borders: TableBorders,
        #[serde(default, skip_serializing_if = "is_false")]
        header_row: bool,
        /// The header row keeps its cells' own look: no default bold text or accent wash.
        /// Meaning for assistive technology is unchanged. Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        plain_header: bool,
        /// The last row is styled as a total row. Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        total_row: bool,
        /// The first column is styled as a header column. Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        first_column: bool,
        /// The last column is styled as an emphasized column. Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        last_column: bool,
        /// Alternate body rows take the style's band look. Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        banded_rows: bool,
        /// Alternate body columns take the style's band look. Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        banded_columns: bool,
        /// A built-in look for cells that set no fill or border of their own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<TableStyle>,
    },
    /// A veil over the slide with holes cut where its targets are (see the Spotlight section
    /// of `docs/spec/course-model.md`). Targets are object or group ids on the same layer.
    /// With no targets the spotlight is standalone and its hole is `shape` inside the
    /// object's frame.
    Spotlight {
        /// Ids of the objects or groups the holes follow. Omitted when empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        targets: Vec<String>,
        /// The hole's outline. `match` follows each target's own outline. Omitted when `match`.
        #[serde(default, skip_serializing_if = "SpotlightHole::is_match")]
        hole: SpotlightHole,
        /// The standalone hole's shape. Needed (and only used) when there are no targets.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shape: Option<ShapeKind>,
        /// The standalone shape's adjust handles. Omitted when empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        adjust: Vec<f32>,
        /// The veil colour. Omitted when black.
        #[serde(
            default = "spotlight_veil",
            skip_serializing_if = "is_default_spotlight_veil"
        )]
        veil: Color,
        /// The veil's opacity, 0..=1. Omitted when [`SPOTLIGHT_DEFAULT_OPACITY`].
        #[serde(
            default = "spotlight_opacity",
            skip_serializing_if = "is_default_spotlight_opacity"
        )]
        opacity: f32,
        /// Extra room around each hole, in slide pixels. Omitted when
        /// [`SPOTLIGHT_DEFAULT_PADDING`].
        #[serde(
            default = "spotlight_padding",
            skip_serializing_if = "is_default_spotlight_padding"
        )]
        padding: f32,
    },
    /// A clickable area invisible to the learner (except its keyboard focus ring).
    Hotspot {
        #[serde(default, skip_serializing_if = "is_default_hotspot_shape")]
        shape: HotspotObjectShape,
        /// Normalized `0..=1` polygon vertices when `shape == HotspotObjectShape::Freeform`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        points: Vec<PathPoint>,
        /// Accessible name for the hotspot. Omitted when empty.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
    },
    /// An editable data chart rendered identically across canvas, player and exports.
    Chart {
        chart_kind: ChartKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        categories: Vec<String>,
        series: Vec<ChartSeries>,
        #[serde(default, skip_serializing_if = "ChartLegendPosition::is_default")]
        legend: ChartLegendPosition,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        category_axis_title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value_axis_title: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        show_values: bool,
        /// What the slices of a pie or doughnut say, where `show_values` cannot tell it.
        /// Other charts keep it unused.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slice_labels: Option<ChartSliceLabels>,
        #[serde(default, skip_serializing_if = "is_false")]
        patterns: bool,
        #[serde(default, skip_serializing_if = "ChartNumberFormat::is_default")]
        number_format: ChartNumberFormat,
        #[serde(default, skip_serializing_if = "is_none_or_empty")]
        prefix: Option<String>,
        #[serde(default, skip_serializing_if = "is_none_or_empty")]
        suffix: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        font: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_size: Option<f32>,
        /// All the text bold. The title, the axis titles and the value labels always are.
        #[serde(default, skip_serializing_if = "is_false")]
        bold: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        italic: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_color: Option<Color>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        background: Option<Color>,
    },
}

/// Shape of a standalone [`ObjectKind::Hotspot`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotspotObjectShape {
    #[default]
    Rect,
    Oval,
    Freeform,
}

fn is_default_hotspot_shape(shape: &HotspotObjectShape) -> bool {
    matches!(shape, HotspotObjectShape::Rect)
}

/// The outline of a spotlight's holes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpotlightHole {
    /// Each hole follows its target's own outline.
    #[default]
    Match,
    Rectangle,
    Rounded,
    Ellipse,
}

impl SpotlightHole {
    /// Serde skip helper.
    #[must_use]
    pub const fn is_match(&self) -> bool {
        matches!(self, Self::Match)
    }
}

/// Largest spotlight `padding`, in slide pixels.
pub const SPOTLIGHT_MAX_PADDING: f32 = 200.0;
/// The default veil opacity of a spotlight.
pub const SPOTLIGHT_DEFAULT_OPACITY: f32 = 0.6;
/// The default hole padding of a spotlight, in slide pixels.
pub const SPOTLIGHT_DEFAULT_PADDING: f32 = 8.0;

fn spotlight_veil() -> Color {
    Color("#000000".into())
}

fn is_default_spotlight_veil(color: &Color) -> bool {
    color.0 == "#000000"
}

fn spotlight_opacity() -> f32 {
    SPOTLIGHT_DEFAULT_OPACITY
}

fn is_default_spotlight_opacity(value: &f32) -> bool {
    (*value - SPOTLIGHT_DEFAULT_OPACITY).abs() <= f32::EPSILON
}

fn spotlight_padding() -> f32 {
    SPOTLIGHT_DEFAULT_PADDING
}

fn is_default_spotlight_padding(value: &f32) -> bool {
    (*value - SPOTLIGHT_DEFAULT_PADDING).abs() <= f32::EPSILON
}

/// One row of a table. `height` is its fraction of the table's height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableRow {
    #[serde(default = "one_f32")]
    pub height: f32,
    #[serde(default)]
    pub cells: Vec<TableCell>,
}

/// One table cell with the same rich text model as a text box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableCell {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub style: TextStyle,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<TextRun>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paragraphs: Vec<Paragraph>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    #[serde(default = "one_u8", skip_serializing_if = "is_one_u8")]
    pub row_span: u8,
    #[serde(default = "one_u8", skip_serializing_if = "is_one_u8")]
    pub col_span: u8,
    #[serde(default, skip_serializing_if = "is_default_valign")]
    pub valign: VAlign,
    /// The cell's own edges; a set side wins over the table and style borders.
    #[serde(default, skip_serializing_if = "CellBorders::is_empty")]
    pub borders: CellBorders,
    /// Space between the cell edge and its text, in slide pixels. Omitted
    /// means 6 on every side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margins: Option<TextInsets>,
}

/// The four edges of one table cell. A missing edge falls back to the table.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CellBorders {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<Outline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<Outline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<Outline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Outline>,
}

impl CellBorders {
    /// True when the cell sets no edge of its own.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.top.is_none() && self.right.is_none() && self.bottom.is_none() && self.left.is_none()
    }

    /// The edges in drawing order: top, right, bottom, left.
    #[must_use]
    pub fn sides(&self) -> [Option<&Outline>; 4] {
        [
            self.top.as_ref(),
            self.right.as_ref(),
            self.bottom.as_ref(),
            self.left.as_ref(),
        ]
    }

    /// The edges as mutable slots, in the order of [`CellBorders::sides`].
    pub fn sides_mut(&mut self) -> [&mut Option<Outline>; 4] {
        [
            &mut self.top,
            &mut self.right,
            &mut self.bottom,
            &mut self.left,
        ]
    }
}

/// Cell margin used when a cell sets none, in slide pixels.
pub const TABLE_CELL_MARGIN: f32 = 6.0;

/// A built-in table look: a preset drawn in one colour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableStyle {
    pub preset: TablePreset,
    /// `#RRGGBB` the preset is drawn in.
    pub color: Color,
}

/// The table style presets, light to dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TablePreset {
    /// Plain grid in the theme text colour, no fills.
    Grid,
    /// No fills; a rule under the header and banded tints.
    Light1,
    /// Solid header, a thin grid in the colour, banded tints.
    Light2,
    /// Coloured header text and rules, no fills.
    Light3,
    /// Solid header, white body with banded tints, a grid in the colour.
    Medium1,
    /// Solid header, tinted body, white grid.
    Medium2,
    /// Dark header, tinted body, no grid.
    Medium3,
    /// Dark header and shaded body with white text.
    Dark1,
    /// Solid body in the colour with white text and a white grid.
    Dark2,
}

impl Default for TableCell {
    fn default() -> Self {
        Self {
            text: String::new(),
            style: TextStyle::default(),
            runs: Vec::new(),
            paragraphs: Vec::new(),
            fill: None,
            row_span: 1,
            col_span: 1,
            valign: VAlign::Top,
            borders: CellBorders::default(),
            margins: None,
        }
    }
}

/// Outer and inner borders of a table. A missing border draws nothing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableBorders {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outer: Option<Outline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner: Option<Outline>,
    /// The built-in style's own edges are hidden (Borders › No Border), so a
    /// styled table draws no grid lines of its own. Omitted when false, so
    /// existing tables keep the style's edges exactly as they did.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_style_edges: bool,
}

impl TableBorders {
    /// True when the table draws no outer or inner border and shows the
    /// style's edges.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.outer.is_none() && self.inner.is_none() && !self.hide_style_edges
    }
}

fn one_u8() -> u8 {
    1
}

fn is_one_u8(value: &u8) -> bool {
    *value == 1
}

/// The largest number of rows or columns a table may have.
pub const TABLE_MAX_AXIS: usize = 50;
/// The largest number of cells (rows × columns) a table may have.
pub const TABLE_MAX_CELLS: usize = 2500;
/// The smallest fraction a column or row may keep while resizing.
pub const TABLE_MIN_FRACTION: f32 = 0.05;

/// Repair table fractions in place: non-finite and negative values become 0,
/// and all values are scaled to sum to 1. An empty or all-zero list becomes
/// equal fractions.
pub fn normalize_table_fractions(values: &mut [f32]) {
    if values.is_empty() {
        return;
    }
    for value in values.iter_mut() {
        if !value.is_finite() || *value < 0.0 {
            *value = 0.0;
        }
    }
    let sum: f64 = values.iter().map(|value| f64::from(*value)).sum();
    if !sum.is_finite() || sum <= f64::EPSILON {
        let equal = 1.0 / values.len() as f32;
        for value in values.iter_mut() {
            *value = equal;
        }
    } else {
        for value in values.iter_mut() {
            *value = (f64::from(*value) / sum) as f32;
        }
    }
    // Make the rounded values sum to exactly 1 by putting the remainder on the
    // last positive entry. This keeps every serializer round-trip stable.
    let total: f32 = values.iter().copied().sum();
    if let Some(last) = values.iter_mut().rev().find(|value| **value > 0.0) {
        *last = (*last + (1.0 - total)).max(0.0);
    }
}

/// Start and end fractions of each value, normalised defensively.
#[must_use]
pub fn table_fraction_offsets(values: &[f32]) -> Vec<(f32, f32)> {
    let mut clean: Vec<f32> = values
        .iter()
        .map(|value| {
            if value.is_finite() && *value > 0.0 {
                *value
            } else {
                0.0
            }
        })
        .collect();
    normalize_table_fractions(&mut clean);
    let mut out = Vec::with_capacity(clean.len());
    let mut at = 0.0;
    for value in clean {
        let end = (at + value).min(1.0);
        out.push((at, end));
        at = end;
    }
    out
}

/// For every grid slot, the anchor `(row, column)` of the cell that owns it.
/// A slot whose owner is not itself is covered by a merged cell and is kept
/// but not drawn.
#[must_use]
pub fn table_cell_owners(rows: &[TableRow], columns: usize) -> Vec<Vec<Option<(usize, usize)>>> {
    let mut owners = vec![vec![None; columns]; rows.len()];
    for row in 0..rows.len() {
        for column in 0..columns {
            if owners
                .get(row)
                .and_then(|line| line.get(column))
                .is_some_and(Option::is_some)
            {
                continue;
            }
            let cell = rows
                .get(row)
                .and_then(|line| line.cells.get(column))
                .cloned()
                .unwrap_or_default();
            let row_span = usize::from(cell.row_span.max(1));
            let col_span = usize::from(cell.col_span.max(1));
            for covered_row in row..rows.len().min(row.saturating_add(row_span)) {
                for covered_column in column..columns.min(column.saturating_add(col_span)) {
                    if let Some(slot) = owners
                        .get_mut(covered_row)
                        .and_then(|line| line.get_mut(covered_column))
                        && slot.is_none()
                    {
                        *slot = Some((row, column));
                    }
                }
            }
        }
    }
    owners
}

/// Whether a cell should be drawn (the anchor of and not covered by a merge).
#[must_use]
pub fn table_cell_is_visible(rows: &[TableRow], columns: usize, row: usize, column: usize) -> bool {
    table_cell_owners(rows, columns)
        .get(row)
        .and_then(|line| line.get(column))
        .is_some_and(|owner| *owner == Some((row, column)))
}

fn deserialize_table_columns<'de, D>(deserializer: D) -> Result<Vec<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut values = Vec::<f32>::deserialize(deserializer)?;
    normalize_table_fractions(&mut values);
    Ok(values)
}

fn deserialize_table_rows<'de, D>(deserializer: D) -> Result<Vec<TableRow>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut rows = Vec::<TableRow>::deserialize(deserializer)?;
    let mut heights: Vec<f32> = rows.iter().map(|row| row.height).collect();
    normalize_table_fractions(&mut heights);
    for (row, height) in rows.iter_mut().zip(heights) {
        row.height = height;
    }
    Ok(rows)
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextRun {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    /// Font weight `100..=900` (see [`TextStyle::weight`]). `None` inherits the
    /// style's, as far as `bold` allows.
    #[serde(
        default,
        deserialize_with = "deserialize_weight",
        skip_serializing_if = "Option::is_none"
    )]
    pub weight: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    /// Line through the text. `None` inherits the style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strikethrough: Option<bool>,
    /// Superscript or subscript. `None` inherits the style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<Baseline>,
    /// Extra space after each letter in slide px. `None` inherits the style.
    #[serde(
        default,
        deserialize_with = "deserialize_run_letter_spacing",
        skip_serializing_if = "Option::is_none"
    )]
    pub letter_spacing: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// A URL or slide this run links to. Omitted when the run is not a link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Link>,
    /// Font family for this run. Omitted when it inherits the paragraph style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Background colour behind this run's glyphs (a text highlight). `None`
    /// draws no highlight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<Color>,
    /// A soft shadow behind this run's glyphs. `None` inherits no shadow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<bool>,
    /// Display-only capitalization override. `None` inherits the style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caps: Option<TextCaps>,
    /// Underline stroke style override. `None` inherits the style (`Single` when underlined).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline_style: Option<UnderlineStyle>,
    /// Custom underline colour override. `None` inherits the style (or uses run text colour).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline_color: Option<Color>,
}

impl TextRun {
    /// True when this run has no formatting or link overrides on top of the
    /// paragraph style.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        let Self {
            text: _,
            bold,
            weight,
            italic,
            underline,
            strikethrough,
            baseline,
            letter_spacing,
            size,
            color,
            link,
            font,
            highlight,
            shadow,
            caps,
            underline_style,
            underline_color,
        } = self;
        bold.is_none()
            && weight.is_none()
            && italic.is_none()
            && underline.is_none()
            && strikethrough.is_none()
            && baseline.is_none()
            && letter_spacing.is_none()
            && size.is_none()
            && color.is_none()
            && link.is_none()
            && font.is_none()
            && highlight.is_none()
            && shadow.is_none()
            && caps.is_none()
            && underline_style.is_none()
            && underline_color.is_none()
    }
}

/// Where a text run links to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Link {
    /// An external address. Must start with `http://`, `https://` or `mailto:`.
    Url { url: String },
    /// A slide id in this course.
    Slide { slide: String },
}

impl Link {
    /// Whether the link is valid for `course`: a safe external URL, or a slide
    /// that exists.
    #[must_use]
    pub fn is_valid(&self, course: &Course) -> bool {
        match self {
            Self::Url { url } => is_valid_link_url(url),
            Self::Slide { slide } => course.play_slide(slide).is_some(),
        }
    }
}

/// Whether `url` is an external link this player may open.
#[must_use]
pub fn is_valid_link_url(url: &str) -> bool {
    if url.len() > 2048 || url.chars().any(char::is_whitespace) || url.chars().any(char::is_control)
    {
        return false;
    }
    let lower = url.to_ascii_lowercase();
    let rest = if let Some(rest) = lower.strip_prefix("https://") {
        rest
    } else if let Some(rest) = lower.strip_prefix("http://") {
        rest
    } else if let Some(rest) = lower.strip_prefix("mailto:") {
        rest
    } else {
        return false;
    };
    !rest.is_empty()
}

/// What a paragraph does before its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListKind {
    #[default]
    None,
    Bullet,
    Number,
}

fn is_default_list_kind(list: &ListKind) -> bool {
    *list == ListKind::None
}

/// Numbering style for a numbered-list paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberScheme {
    /// `1.`, `2.`, `3.`
    #[default]
    ArabicPeriod,
    /// `1)`, `2)`, `3)`
    ArabicParenR,
    /// `a.`, `b.`, `c.`
    AlphaLcPeriod,
    /// `a)`, `b)`, `c)`
    AlphaLcParenR,
    /// `A.`, `B.`, `C.`
    AlphaUcPeriod,
    /// `i.`, `ii.`, `iii.`
    RomanLcPeriod,
    /// `I.`, `II.`, `III.`
    RomanUcPeriod,
    /// `1`, `2`, `3`
    ArabicPlain,
    /// `(1)`, `(2)`, `(3)`
    ArabicParenBoth,
    /// `(a)`, `(b)`, `(c)`
    AlphaLcParenBoth,
    /// `A)`, `B)`, `C)`
    AlphaUcParenR,
    /// `(A)`, `(B)`, `(C)`
    AlphaUcParenBoth,
    /// `i)`, `ii)`, `iii)`
    RomanLcParenR,
    /// `(i)`, `(ii)`, `(iii)`
    RomanLcParenBoth,
    /// `I)`, `II)`, `III)`
    RomanUcParenR,
    /// `(I)`, `(II)`, `(III)`
    RomanUcParenBoth,
}

impl NumberScheme {
    /// Every scheme, in the order the Bullets and Numbering window lists them.
    pub const ALL: [NumberScheme; 16] = [
        Self::ArabicPeriod,
        Self::ArabicParenR,
        Self::ArabicParenBoth,
        Self::ArabicPlain,
        Self::AlphaLcPeriod,
        Self::AlphaLcParenR,
        Self::AlphaLcParenBoth,
        Self::AlphaUcPeriod,
        Self::AlphaUcParenR,
        Self::AlphaUcParenBoth,
        Self::RomanLcPeriod,
        Self::RomanLcParenR,
        Self::RomanLcParenBoth,
        Self::RomanUcPeriod,
        Self::RomanUcParenR,
        Self::RomanUcParenBoth,
    ];
}

/// A bullet drawn from a library icon: the same self-contained data as an icon object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BulletIcon {
    /// The library name (`arrow_forward`).
    pub name: String,
    /// The library style the path came from. Omitted when `filled`.
    #[serde(default, skip_serializing_if = "IconStyle::is_default")]
    pub style: IconStyle,
    /// SVG path data in an [`ICON_VIEW_BOX`]-sized square.
    pub path: String,
    /// Fill the path with the even-odd rule. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub even_odd: bool,
}

/// Longest custom bullet glyph, in bytes (one character, with room for a variation selector).
pub const BULLET_MAX_BYTES: usize = 8;
/// Smallest and largest [`Paragraph::bullet_scale`].
pub const BULLET_SCALE_MIN: f32 = 0.25;
pub const BULLET_SCALE_MAX: f32 = 4.0;
/// Maximum number of explicit tab stops per paragraph.
pub const MAX_TAB_STOPS: usize = 64;
/// Default tab stop interval in slide pixels when no custom interval is set.
pub const DEFAULT_TAB_INTERVAL: f32 = 48.0;
/// Maximum explicit tab stop position in slide pixels.
pub const MAX_TAB_POS: f32 = 10_000.0;
/// Minimum custom default tab interval in slide pixels.
pub const MIN_TAB_INTERVAL: f32 = 1.0;
/// Maximum custom default tab interval in slide pixels.
pub const MAX_TAB_INTERVAL: f32 = 2000.0;

/// Alignment kind for an explicit paragraph tab stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabStopKind {
    #[default]
    Left,
    Center,
    Right,
    Decimal,
}

impl TabStopKind {
    #[must_use]
    pub fn is_left(&self) -> bool {
        *self == Self::Left
    }
}

/// An explicit tab stop on a paragraph, measured in slide pixels from the left inset.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TabStop {
    pub pos: f32,
    #[serde(default, skip_serializing_if = "TabStopKind::is_left")]
    pub kind: TabStopKind,
}

fn deserialize_tab_stops<'de, D>(deserializer: D) -> Result<Vec<TabStop>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut stops = Vec::<TabStop>::deserialize(deserializer)?;
    stops.retain(|s| s.pos.is_finite());
    for stop in &mut stops {
        stop.pos = stop.pos.clamp(0.0, MAX_TAB_POS);
    }
    stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    stops.truncate(MAX_TAB_STOPS);
    Ok(stops)
}

fn deserialize_opt_tab_interval<'de, D>(deserializer: D) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<f32>::deserialize(deserializer)?.and_then(|v| {
        v.is_finite()
            .then(|| v.clamp(MIN_TAB_INTERVAL, MAX_TAB_INTERVAL))
    }))
}

/// Largest absolute [`Paragraph::margin_left`] and [`Paragraph::indent`], in slide pixels.
pub const PARAGRAPH_MARGIN_MAX: f32 = 2000.0;

/// The reading direction of a paragraph: automatic (from its first strong
/// character), always left to right, or always right to left. This is the
/// text's reading direction, not its orientation on the slide (horizontal or
/// vertical, see [`TextStyle::direction`](super::theme::TextStyle)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParagraphDirection {
    /// Each paragraph takes the direction of its first strong character.
    #[default]
    Auto,
    /// Every paragraph reads left to right.
    Ltr,
    /// Every paragraph reads right to left.
    Rtl,
}

impl ParagraphDirection {
    /// Every choice, in menu order.
    pub const ALL: [Self; 3] = [Self::Auto, Self::Ltr, Self::Rtl];

    /// Whether this is the default (`auto`), omitted from saved files.
    #[must_use]
    pub const fn is_auto(&self) -> bool {
        matches!(self, Self::Auto)
    }

    /// The name used in saved files and commands.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
        }
    }

    /// The choice named by `id`, if any.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|dir| dir.id() == id)
    }

    /// English label (the editor passes it through `tl!`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Ltr => "Left to right",
            Self::Rtl => "Right to left",
        }
    }
}

/// Paragraph formatting. Entry `i` of `text.paragraphs` styles the `i`-th
/// `\n`-separated paragraph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paragraph {
    /// Reading direction of this paragraph. Omitted when `auto`.
    #[serde(default, skip_serializing_if = "ParagraphDirection::is_auto")]
    pub direction: ParagraphDirection,
    #[serde(default, skip_serializing_if = "is_default_list_kind")]
    pub list: ListKind,
    /// Indent level, `0..=4`. Omitted when 0.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub level: u8,
    /// Line height multiple, `0.8..=3`. Omitted when 1. Ignored when
    /// [`Paragraph::line_height`] is set.
    #[serde(default = "one_f32", skip_serializing_if = "is_one_f32")]
    pub line_spacing: f32,
    /// A line height in slide pixels, exact or minimum, in place of the
    /// multiple. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<LineHeight>,
    /// Space above the paragraph in slide pixels, `0..=200`. Omitted when 0.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub space_before: f32,
    /// Space below the paragraph in slide pixels, `0..=200`. Omitted when 0.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub space_after: f32,
    /// Custom bullet glyph (e.g. `"★"`, `"–"`). `None` uses the level's default bullet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet: Option<String>,
    /// Custom bullet or number marker colour. `None` uses the paragraph's first run colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet_color: Option<Color>,
    /// Custom bullet or number marker size in slide pixels. `None` uses the paragraph's first run size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet_size: Option<f32>,
    /// Numbering scheme for [`ListKind::Number`]. `None` uses the level's default (`1.`, `a.`, `i.`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_scheme: Option<NumberScheme>,
    /// Starting number (`1..`) for [`ListKind::Number`]. `None` starts at `1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_at: Option<u32>,
    /// A bullet drawn from a library icon, in place of `bullet`. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet_icon: Option<BulletIcon>,
    /// Marker size as a multiple of the first run's size, `0.25..=4`. Wins over `bullet_size`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet_scale: Option<f32>,
    /// Where the text starts, in slide pixels from the box's left inset, `0..=2000`. `None`
    /// uses 24 per level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_left: Option<f32>,
    /// Where the marker sits relative to `margin_left`, `-2000..=2000`; negative hangs the
    /// marker to the left of the text. `None` places the marker as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indent: Option<f32>,
    /// Explicit tab stops for this paragraph, sorted by `pos`. Omitted when empty.
    #[serde(
        default,
        deserialize_with = "deserialize_tab_stops",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub tab_stops: Vec<TabStop>,
    /// Default tab stop interval in slide pixels, `1..=2000`. `None` uses `48.0`.
    #[serde(
        default,
        deserialize_with = "deserialize_opt_tab_interval",
        skip_serializing_if = "Option::is_none"
    )]
    pub default_tab_stop: Option<f32>,
}

impl Default for Paragraph {
    fn default() -> Self {
        Self {
            direction: ParagraphDirection::Auto,
            list: ListKind::None,
            level: 0,
            line_spacing: 1.0,
            line_height: None,
            space_before: 0.0,
            space_after: 0.0,
            bullet: None,
            bullet_color: None,
            bullet_size: None,
            number_scheme: None,
            start_at: None,
            bullet_icon: None,
            bullet_scale: None,
            margin_left: None,
            indent: None,
            tab_stops: Vec::new(),
            default_tab_stop: None,
        }
    }
}

/// A paragraph's line height in slide pixels, `1..=400`:
/// `{"exactly": px}` or `{"at_least": px}`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum LineHeight {
    /// Every line is this tall, whatever its font size.
    Exactly(f32),
    /// Every line is at least this tall; a larger font makes it taller.
    AtLeast(f32),
}

impl LineHeight {
    /// Largest line height a file may hold, in slide pixels.
    pub const MAX: f32 = 400.0;

    /// The height in slide pixels.
    #[must_use]
    pub fn px(self) -> f32 {
        match self {
            Self::Exactly(v) | Self::AtLeast(v) => v,
        }
    }

    /// The height of a line whose natural (single) height is `natural`, both
    /// in the same units; `scale` turns slide pixels into those units.
    #[must_use]
    pub fn line(self, natural: f32, scale: f32) -> f32 {
        let px = if self.px().is_finite() {
            self.px().clamp(1.0, Self::MAX) * scale
        } else {
            natural
        };
        match self {
            Self::Exactly(_) => px,
            Self::AtLeast(_) => px.max(natural),
        }
    }
}

/// How text or its box adjusts when the text does not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Autofit {
    #[default]
    None,
    Shrink,
    /// Fixed width; box height fits the wrapped text (never smaller than one line).
    Grow,
    /// Text boxes only: the learner scrolls text that is taller than the box
    /// ([`Object::scrolls_text`]).
    Scroll,
}

fn is_default_autofit(autofit: &Autofit) -> bool {
    *autofit == Autofit::None
}

fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

fn is_zero_f32(value: &f32) -> bool {
    *value == 0.0
}

fn one_f32() -> f32 {
    1.0
}

fn is_one_f32(value: &f32) -> bool {
    *value == 1.0
}

/// A shape outline. A solid band centred on the shape's edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outline {
    pub color: Color,
    /// Width in slide pixels. Validation allows `0..=50`.
    pub width: f32,
    #[serde(default)]
    pub dash: DashStyle,
    /// Optional alternating `[dash, gap, ...]` lengths as multiples of `width`.
    /// Omitted when using `dash`'s built-in spacing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash_pattern: Option<Vec<f32>>,
    /// How corners of the outline are joined (defaults to miter with limit 4).
    #[serde(default, skip_serializing_if = "LineJoin::is_default")]
    pub join: LineJoin,
    /// Optional miter limit as a multiple of half-stroke-width (defaults to 4.0 when `None`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub miter_limit: Option<f32>,
    /// How open ends are finished: the ends of an open line and of every dash.
    #[serde(default, skip_serializing_if = "LineCap::is_default")]
    pub cap: LineCap,
    /// A linear or radial gradient along the line, laid over the whole frame like a gradient
    /// fill. `color` stays the plain colour where a gradient cannot be drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<FillStyle>,
}

/// How the open ends of an outline are finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineCap {
    /// Cut square at the end point.
    #[default]
    Flat,
    /// A half circle past the end point.
    Round,
    /// Half the width further than the end point.
    Square,
}

impl LineCap {
    /// Whether this cap is the default (`Flat`).
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::Flat)
    }
}

/// How two segments of an outline meet at a corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

impl LineJoin {
    /// Whether this join is the default (`Miter`).
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::Miter)
    }
}

impl Outline {
    /// Effective alternating `[dash, gap, ...]` pattern in multiples of `width`.
    /// Returns an empty slice when `dash` is `Solid`.
    #[must_use]
    pub fn effective_dash_pattern(&self) -> &[f32] {
        if self.dash == DashStyle::Solid {
            return &[];
        }
        if let Some(pattern) = &self.dash_pattern
            && pattern.len() >= 2
            && pattern.len() % 2 == 0
            && pattern.iter().all(|v| v.is_finite() && *v > 0.0)
        {
            return pattern;
        }
        self.dash.default_pattern()
    }
}

/// How an outline is broken along its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DashStyle {
    #[default]
    Solid,
    Dash,
    Dot,
    DashDot,
    Custom,
}

impl DashStyle {
    /// Built-in alternating `[dash, gap, ...]` lengths in multiples of line width.
    #[must_use]
    pub const fn default_pattern(self) -> &'static [f32] {
        match self {
            Self::Solid => &[],
            Self::Dash | Self::Custom => &[3.0, 2.0],
            Self::Dot => &[1.0, 1.0],
            Self::DashDot => &[3.0, 1.5, 1.0, 1.5],
        }
    }
}

/// How many points a path needs and may carry.
pub const PATH_MIN_POINTS: usize = 2;
/// Upper bound on points in one path, including a hostile file.
pub const PATH_MAX_POINTS: usize = 2000;

/// One point of a [`Path`], as a fraction of its frame (`0..=1`).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathPoint {
    pub x: f32,
    pub y: f32,
}

impl PathPoint {
    /// Whether this point is finite and inside its frame.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && (0.0..=1.0).contains(&self.x)
            && (0.0..=1.0).contains(&self.y)
    }
}

/// How a path joins its points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathStyle {
    /// Straight segments between points.
    #[default]
    Straight,
    /// A Catmull-Rom curve through the points.
    Curved,
    /// Cubic Bézier segments: the first point starts the path, then each three points
    /// are two control points and the segment's end. A straight segment repeats its
    /// ends as controls. Points left over after the last full segment join straight.
    /// The renderer flattens the curves at draw time, at the size they are drawn.
    Bezier,
}

/// A decoration at the start or end of an open path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineEnd {
    #[default]
    None,
    /// A filled arrowhead.
    Arrow,
    /// Two strokes in a V, not filled.
    OpenArrow,
    /// A filled dot.
    Dot,
    /// A filled diamond.
    Diamond,
}

/// How a connector routes between its two ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorStyle {
    Straight,
    Elbow,
    Curved,
}

/// One end of a connector attached to an object's frame.
///
/// `site` is one of four points on the target's frame: 0 top centre, 1 right
/// centre, 2 bottom centre, 3 left centre. Other values are read as the nearest
/// valid one (`site % 4`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glue {
    /// Id of the target object in the same owner (base or one layer).
    pub object: String,
    pub site: u8,
}

impl Glue {
    /// The site normalised to `0..=3`.
    #[must_use]
    pub fn site(&self) -> u8 {
        self.site % 4
    }
}

fn is_default_path_style(style: &PathStyle) -> bool {
    *style == PathStyle::Straight
}

fn is_default_line_end(end: &LineEnd) -> bool {
    *end == LineEnd::None
}

/// An extra contour inside a [`Path`] (e.g. a hole filled with the even-odd rule).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathSubpath {
    pub points: Vec<PathPoint>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub closed: bool,
}

/// A drawn line, curve, freeform or connector.
///
/// Points are fractions of the object's frame, so resizing the frame scales the
/// path. The frame itself may be as narrow as one pixel on one axis, which is how
/// a horizontal or vertical line is stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Path {
    pub points: Vec<PathPoint>,
    #[serde(default, skip_serializing_if = "is_default_path_style")]
    pub style: PathStyle,
    #[serde(default, skip_serializing_if = "is_false")]
    pub closed: bool,
    /// Additional subpaths (such as holes) in the same frame. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subpaths: Vec<PathSubpath>,
    /// Fill colour; only present on a closed path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    /// Gradient or picture fill for a closed path. Omitted when solid or unfilled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_style: Option<FillStyle>,
    pub outline: Outline,
    #[serde(default, skip_serializing_if = "is_default_line_end")]
    pub start_end: LineEnd,
    #[serde(default, skip_serializing_if = "is_default_line_end")]
    pub end_end: LineEnd,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connector: Option<ConnectorStyle>,
    /// Target of the start end, only used by a connector.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_glue: Option<Glue>,
    /// Target of the end end, only used by a connector.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_glue: Option<Glue>,
    /// Optional text inside a freeform path. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<ShapeText>,
}

impl Path {
    /// Whether the points and colours can be drawn: 2..=2000 finite points inside
    /// the frame, a usable outline, and a fill only when closed.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        (PATH_MIN_POINTS..=PATH_MAX_POINTS).contains(&self.points.len())
            && self.points.iter().all(PathPoint::is_valid)
            && self.subpaths.iter().all(|sub| {
                (PATH_MIN_POINTS..=PATH_MAX_POINTS).contains(&sub.points.len())
                    && sub.points.iter().all(PathPoint::is_valid)
            })
            && self
                .fill
                .as_ref()
                .is_none_or(|fill| self.closed && fill.is_valid())
            && self.outline.color.is_valid()
            && self.outline.width.is_finite()
            && (0.0..=50.0).contains(&self.outline.width)
    }

    /// The point in slide coordinates for a point in this path's frame.
    #[must_use]
    pub fn slide_point(&self, frame: &Rect, index: usize) -> Option<Point> {
        let point = self.points.get(index)?;
        Some(Point {
            x: frame.x + point.x * frame.w,
            y: frame.y + point.y * frame.h,
        })
    }

    /// Every point in slide coordinates, using `frame`.
    #[must_use]
    pub fn slide_points(&self, frame: &Rect) -> Vec<Point> {
        self.points
            .iter()
            .map(|point| Point {
                x: frame.x + point.x * frame.w,
                y: frame.y + point.y * frame.h,
            })
            .collect()
    }
}

/// Compute a path's frame and fractional points from points in slide coordinates.
///
/// A zero-width or zero-height span still produces a one-pixel frame: the points
/// sit on the frame's centre line, so a horizontal or vertical line is valid.
/// Returns `None` for fewer than two points, too many points, or non-finite
/// coordinates.
#[must_use]
pub fn path_frame_and_points(points: &[Point]) -> Option<(Rect, Vec<PathPoint>)> {
    if points.len() < PATH_MIN_POINTS || points.len() > PATH_MAX_POINTS {
        return None;
    }
    if points
        .iter()
        .any(|point| !point.x.is_finite() || !point.y.is_finite())
    {
        return None;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for point in points {
        min_x = min_x.min(point.x);
        min_y = min_y.min(point.y);
        max_x = max_x.max(point.x);
        max_y = max_y.max(point.y);
    }
    let span_x = max_x - min_x;
    let span_y = max_y - min_y;
    if !span_x.is_finite() || !span_y.is_finite() {
        return None;
    }
    let (x, w) = if span_x > 1e-6 {
        (min_x, span_x)
    } else {
        (min_x - 0.5, 1.0)
    };
    let (y, h) = if span_y > 1e-6 {
        (min_y, span_y)
    } else {
        (min_y - 0.5, 1.0)
    };
    if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0
    {
        return None;
    }
    let fractions: Vec<PathPoint> = points
        .iter()
        .map(|point| PathPoint {
            x: ((point.x - x) / w).clamp(0.0, 1.0),
            y: ((point.y - y) / h).clamp(0.0, 1.0),
        })
        .collect();
    Some((Rect { x, y, w, h }, fractions))
}

/// Text carried inside a shape. It moves, translates and imports with the shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeText {
    pub text: String,
    #[serde(default)]
    pub style: TextStyle,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<TextRun>,
    /// Paragraph styles, indexed by `\n`-separated paragraph. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paragraphs: Vec<Paragraph>,
    #[serde(default, skip_serializing_if = "is_default_autofit")]
    pub autofit: Autofit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

pub(super) fn is_default_align(a: &Align) -> bool {
    *a == Align::Left
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

pub(super) fn is_default_valign(v: &VAlign) -> bool {
    *v == VAlign::Top
}

fn button_fill() -> Color {
    Color("#2F6FEB".to_owned())
}

/// A shape kind. JSON names are snake_case (`rounded_rectangle`, `arrow_right`).
///
/// The labels, categories and DrawingML names live in [`crate::SHAPE_CATALOG`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    // Lines
    LineHorizontal,
    LineVertical,
    LineDiagonalDown,
    LineDiagonalUp,
    LineArrowRight,
    LineArrowLeft,
    LineArrowUp,
    LineArrowDown,
    LineArrowBothHorizontal,
    LineArrowBothVertical,
    // Rectangles
    Rectangle,
    RoundedRectangle,
    SnipSingleCorner,
    SnipSameSide,
    SnipDiagonal,
    SnipRound,
    RoundSingleCorner,
    RoundSameSide,
    RoundDiagonal,
    // Basic shapes
    #[serde(alias = "circle")]
    Ellipse,
    Triangle,
    RightTriangle,
    Parallelogram,
    Trapezoid,
    Diamond,
    Pentagon,
    Hexagon,
    Heptagon,
    Octagon,
    Decagon,
    Dodecagon,
    Pie,
    Chord,
    Teardrop,
    Frame,
    HalfFrame,
    Corner,
    DiagonalStripe,
    Plus,
    Plaque,
    Can,
    Cube,
    Bevel,
    Donut,
    NoSymbol,
    BlockArc,
    FoldedCorner,
    Smiley,
    Heart,
    LightningBolt,
    Sun,
    Moon,
    Cloud,
    Arc,
    BracketPair,
    BracePair,
    LeftBracket,
    RightBracket,
    LeftBrace,
    RightBrace,
    // Block arrows
    ArrowRight,
    ArrowLeft,
    ArrowUp,
    ArrowDown,
    ArrowLeftRight,
    ArrowUpDown,
    ArrowQuad,
    ArrowLeftRightUp,
    ArrowBent,
    ArrowUTurn,
    ArrowLeftUp,
    ArrowBentUp,
    ArrowCurvedRight,
    ArrowCurvedLeft,
    ArrowCurvedUp,
    ArrowCurvedDown,
    ArrowStripedRight,
    ArrowNotchedRight,
    ArrowPentagon,
    ArrowChevron,
    CalloutRightArrow,
    CalloutDownArrow,
    CalloutLeftArrow,
    CalloutUpArrow,
    CalloutLeftRightArrow,
    CalloutQuadArrow,
    ArrowCircular,
    // Equation shapes
    MathPlus,
    MathMinus,
    MathMultiply,
    MathDivide,
    MathEqual,
    MathNotEqual,
    // Flowchart
    FlowProcess,
    FlowAlternateProcess,
    FlowDecision,
    FlowInputOutput,
    FlowPredefinedProcess,
    FlowInternalStorage,
    FlowDocument,
    FlowMultidocument,
    FlowTerminator,
    FlowPreparation,
    FlowManualInput,
    FlowManualOperation,
    FlowConnector,
    FlowOffpageConnector,
    FlowCard,
    FlowPunchedTape,
    FlowSummingJunction,
    FlowOr,
    FlowCollate,
    FlowSort,
    FlowExtract,
    FlowMerge,
    FlowStoredData,
    FlowDelay,
    FlowSequentialAccess,
    FlowMagneticDisk,
    FlowDirectAccess,
    FlowDisplay,
    // Stars and banners
    #[serde(rename = "explosion_1")]
    Explosion1,
    #[serde(rename = "explosion_2")]
    Explosion2,
    #[serde(rename = "star_4")]
    Star4,
    #[serde(rename = "star_5")]
    Star5,
    #[serde(rename = "star_6")]
    Star6,
    #[serde(rename = "star_7")]
    Star7,
    #[serde(rename = "star_8")]
    Star8,
    #[serde(rename = "star_10")]
    Star10,
    #[serde(rename = "star_12")]
    Star12,
    #[serde(rename = "star_16")]
    Star16,
    #[serde(rename = "star_24")]
    Star24,
    #[serde(rename = "star_32")]
    Star32,
    RibbonUp,
    RibbonDown,
    CurvedRibbonUp,
    CurvedRibbonDown,
    ScrollVertical,
    ScrollHorizontal,
    Wave,
    DoubleWave,
    // Callouts
    CalloutRectangle,
    CalloutRounded,
    CalloutOval,
    CalloutCloud,
    CalloutLine,
    CalloutLineBent,
    CalloutLineDoubleBent,
    // Action buttons
    ActionBlank,
    ActionHome,
    ActionHelp,
    ActionInformation,
    ActionBack,
    ActionForward,
    ActionBeginning,
    ActionEnd,
    ActionReturn,
    ActionDocument,
    ActionSound,
    ActionMovie,
    // Learning
    CheckMark,
    CrossMark,
    CheckCircle,
    CrossCircle,
    InfoCircle,
    QuestionCircle,
    WarningTriangle,
    Lightbulb,
    Target,
    Trophy,
    Medal,
    Flag,
    LocationPin,
    Clock,
    Lock,
    Key,
    Shield,
    Book,
    GraduationCap,
    Person,
    People,
    ThumbsUp,
    SpeechBubble,
    ThoughtBubble,
    PlayCircle,
    PauseCircle,
    Gear,
    Magnifier,
    StarBadge,
}

impl ShapeKind {
    /// Every kind, in catalog order.
    pub const ALL: &'static [Self] = &[
        Self::LineHorizontal,
        Self::LineVertical,
        Self::LineDiagonalDown,
        Self::LineDiagonalUp,
        Self::LineArrowRight,
        Self::LineArrowLeft,
        Self::LineArrowUp,
        Self::LineArrowDown,
        Self::LineArrowBothHorizontal,
        Self::LineArrowBothVertical,
        Self::Rectangle,
        Self::RoundedRectangle,
        Self::SnipSingleCorner,
        Self::SnipSameSide,
        Self::SnipDiagonal,
        Self::SnipRound,
        Self::RoundSingleCorner,
        Self::RoundSameSide,
        Self::RoundDiagonal,
        Self::Ellipse,
        Self::Triangle,
        Self::RightTriangle,
        Self::Parallelogram,
        Self::Trapezoid,
        Self::Diamond,
        Self::Pentagon,
        Self::Hexagon,
        Self::Heptagon,
        Self::Octagon,
        Self::Decagon,
        Self::Dodecagon,
        Self::Pie,
        Self::Chord,
        Self::Teardrop,
        Self::Frame,
        Self::HalfFrame,
        Self::Corner,
        Self::DiagonalStripe,
        Self::Plus,
        Self::Plaque,
        Self::Can,
        Self::Cube,
        Self::Bevel,
        Self::Donut,
        Self::NoSymbol,
        Self::BlockArc,
        Self::FoldedCorner,
        Self::Smiley,
        Self::Heart,
        Self::LightningBolt,
        Self::Sun,
        Self::Moon,
        Self::Cloud,
        Self::Arc,
        Self::BracketPair,
        Self::BracePair,
        Self::LeftBracket,
        Self::RightBracket,
        Self::LeftBrace,
        Self::RightBrace,
        Self::ArrowRight,
        Self::ArrowLeft,
        Self::ArrowUp,
        Self::ArrowDown,
        Self::ArrowLeftRight,
        Self::ArrowUpDown,
        Self::ArrowQuad,
        Self::ArrowLeftRightUp,
        Self::ArrowBent,
        Self::ArrowUTurn,
        Self::ArrowLeftUp,
        Self::ArrowBentUp,
        Self::ArrowCurvedRight,
        Self::ArrowCurvedLeft,
        Self::ArrowCurvedUp,
        Self::ArrowCurvedDown,
        Self::ArrowStripedRight,
        Self::ArrowNotchedRight,
        Self::ArrowPentagon,
        Self::ArrowChevron,
        Self::CalloutRightArrow,
        Self::CalloutDownArrow,
        Self::CalloutLeftArrow,
        Self::CalloutUpArrow,
        Self::CalloutLeftRightArrow,
        Self::CalloutQuadArrow,
        Self::ArrowCircular,
        Self::MathPlus,
        Self::MathMinus,
        Self::MathMultiply,
        Self::MathDivide,
        Self::MathEqual,
        Self::MathNotEqual,
        Self::FlowProcess,
        Self::FlowAlternateProcess,
        Self::FlowDecision,
        Self::FlowInputOutput,
        Self::FlowPredefinedProcess,
        Self::FlowInternalStorage,
        Self::FlowDocument,
        Self::FlowMultidocument,
        Self::FlowTerminator,
        Self::FlowPreparation,
        Self::FlowManualInput,
        Self::FlowManualOperation,
        Self::FlowConnector,
        Self::FlowOffpageConnector,
        Self::FlowCard,
        Self::FlowPunchedTape,
        Self::FlowSummingJunction,
        Self::FlowOr,
        Self::FlowCollate,
        Self::FlowSort,
        Self::FlowExtract,
        Self::FlowMerge,
        Self::FlowStoredData,
        Self::FlowDelay,
        Self::FlowSequentialAccess,
        Self::FlowMagneticDisk,
        Self::FlowDirectAccess,
        Self::FlowDisplay,
        Self::Explosion1,
        Self::Explosion2,
        Self::Star4,
        Self::Star5,
        Self::Star6,
        Self::Star7,
        Self::Star8,
        Self::Star10,
        Self::Star12,
        Self::Star16,
        Self::Star24,
        Self::Star32,
        Self::RibbonUp,
        Self::RibbonDown,
        Self::CurvedRibbonUp,
        Self::CurvedRibbonDown,
        Self::ScrollVertical,
        Self::ScrollHorizontal,
        Self::Wave,
        Self::DoubleWave,
        Self::CalloutRectangle,
        Self::CalloutRounded,
        Self::CalloutOval,
        Self::CalloutCloud,
        Self::CalloutLine,
        Self::CalloutLineBent,
        Self::CalloutLineDoubleBent,
        Self::ActionBlank,
        Self::ActionHome,
        Self::ActionHelp,
        Self::ActionInformation,
        Self::ActionBack,
        Self::ActionForward,
        Self::ActionBeginning,
        Self::ActionEnd,
        Self::ActionReturn,
        Self::ActionDocument,
        Self::ActionSound,
        Self::ActionMovie,
        Self::CheckMark,
        Self::CrossMark,
        Self::CheckCircle,
        Self::CrossCircle,
        Self::InfoCircle,
        Self::QuestionCircle,
        Self::WarningTriangle,
        Self::Lightbulb,
        Self::Target,
        Self::Trophy,
        Self::Medal,
        Self::Flag,
        Self::LocationPin,
        Self::Clock,
        Self::Lock,
        Self::Key,
        Self::Shield,
        Self::Book,
        Self::GraduationCap,
        Self::Person,
        Self::People,
        Self::ThumbsUp,
        Self::SpeechBubble,
        Self::ThoughtBubble,
        Self::PlayCircle,
        Self::PauseCircle,
        Self::Gear,
        Self::Magnifier,
        Self::StarBadge,
    ];
}

/// When an object is on its layer's timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timing {
    #[serde(default)]
    pub start_ms: u32,
    /// `None` = until the end of the slide (or layer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u32>,
}

impl Timing {
    /// From the start of the timeline to its end.
    #[must_use]
    pub fn is_whole(&self) -> bool {
        self.start_ms == 0 && self.end_ms.is_none()
    }
}

/// Maximum number of emphasis animations on a single object.
pub const MAX_EMPHASIS_PER_OBJECT: usize = 16;

/// Maximum passes of one emphasis.
pub const MAX_EMPHASIS_REPEAT: u8 = 20;

/// Maximum number of custom states on a single object.
pub const MAX_STATES_PER_OBJECT: usize = 32;

/// Maximum number of Unicode scalar values in a state name.
pub const MAX_STATE_NAME_CHARS: usize = 64;

/// Maximum number of extra visual items inside a single `StateDef`.
pub const MAX_STATE_EXTRAS: usize = 16;

/// Property overrides applied while an object is in a named state.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateDef {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Text alternative while this is the runtime state; the object's own
    /// `description` or `alt` is used when it is unset or blank.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_style: Option<FillStyle>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear_fill_style: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Outline>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear_outline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_style: Option<TextStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs: Option<Vec<TextRun>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paragraphs: Option<Vec<Paragraph>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autofit: Option<Autofit>,
    #[serde(
        default,
        deserialize_with = "deserialize_opt_opacity",
        skip_serializing_if = "Option::is_none"
    )]
    pub opacity: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear_shadow: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<Glow>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear_glow: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<CropRect>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear_crop: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_shape: Option<ShapeKind>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear_image_shape: bool,
    #[serde(
        default,
        deserialize_with = "deserialize_opt_rotation",
        skip_serializing_if = "Option::is_none"
    )]
    pub rotation: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flip_h: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flip_v: Option<bool>,
    /// Size factor about the object's centre while the state is active
    /// (1.0 = unchanged), clamped to [`MIN_STATE_SCALE`]`..=`[`MAX_STATE_SCALE`].
    /// Text, outline, shadow and state extras scale with the frame.
    #[serde(
        default,
        deserialize_with = "deserialize_opt_state_scale",
        skip_serializing_if = "Option::is_none"
    )]
    pub scale: Option<f32>,
    /// Slide-space bounding box override while this state is active (`None` = object's frame).
    #[serde(
        default,
        deserialize_with = "deserialize_opt_state_frame",
        skip_serializing_if = "Option::is_none"
    )]
    pub frame: Option<Rect>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<StateExtra>,
}

/// Longest state transition, in milliseconds.
pub const MAX_STATE_TRANSITION_MS: u32 = 2000;

/// Clamp a state transition length to `0..=`[`MAX_STATE_TRANSITION_MS`].
#[must_use]
pub fn clamp_state_transition_ms(ms: u32) -> u32 {
    ms.min(MAX_STATE_TRANSITION_MS)
}

fn deserialize_state_transition_ms<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(clamp_state_transition_ms(u32::deserialize(deserializer)?))
}

/// Smallest state scale factor.
pub const MIN_STATE_SCALE: f32 = 0.1;
/// Largest state scale factor.
pub const MAX_STATE_SCALE: f32 = 5.0;

/// Clamp a state scale factor into [`MIN_STATE_SCALE`]`..=`[`MAX_STATE_SCALE`].
/// A non-finite value is 1.0 (unchanged).
#[must_use]
pub fn clamp_state_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(MIN_STATE_SCALE, MAX_STATE_SCALE)
    } else {
        1.0
    }
}

fn deserialize_opt_state_scale<'de, D>(deserializer: D) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<f32>::deserialize(deserializer)?
        .filter(|v| v.is_finite())
        .map(clamp_state_scale))
}

/// Smallest width or height for a state frame override.
pub const MIN_STATE_FRAME_SIZE: f32 = 1.0;

/// Clamp a state frame override to finite coordinates within `±MAX_OBJECT_FRAME_SIZE`
/// and dimensions within [`MIN_STATE_FRAME_SIZE`]`..=`[`MAX_OBJECT_FRAME_SIZE`].
#[must_use]
pub fn clamp_state_frame(frame: Rect) -> Rect {
    let coord = |v: f32| {
        if v.is_nan() {
            0.0
        } else {
            v.clamp(-MAX_OBJECT_FRAME_SIZE, MAX_OBJECT_FRAME_SIZE)
        }
    };
    let size = |v: f32| {
        if v.is_nan() {
            MIN_STATE_FRAME_SIZE
        } else {
            v.clamp(MIN_STATE_FRAME_SIZE, MAX_OBJECT_FRAME_SIZE)
        }
    };
    Rect {
        x: coord(frame.x),
        y: coord(frame.y),
        w: size(frame.w),
        h: size(frame.h),
    }
}

fn deserialize_opt_state_frame<'de, D>(deserializer: D) -> Result<Option<Rect>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<Rect>::deserialize(deserializer)?;
    Ok(if crate::LOADING_COURSE.get() {
        value
    } else {
        value.map(clamp_state_frame)
    })
}

/// Visual-only child item rendered relative to the parent object while a state is active.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateExtra {
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub kind: StateExtraKind,
    /// Relative to parent object's unrotated top-left `(0, 0)` in slide pixels.
    /// Negative x/y or extents overhanging parent's w/h are allowed (e.g. corner badges).
    pub frame: Rect,
    #[serde(
        default,
        deserialize_with = "deserialize_rotation",
        skip_serializing_if = "is_zero_rotation"
    )]
    pub rotation: f32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_h: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_v: bool,
    #[serde(
        default = "default_opacity",
        deserialize_with = "deserialize_opacity",
        skip_serializing_if = "is_default_opacity"
    )]
    pub opacity: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<Glow>,
}

/// Visual-only content kind for a [`StateExtra`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum StateExtraKind {
    Shape {
        shape: ShapeKind,
        fill: Color,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill_style: Option<FillStyle>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline: Option<Outline>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<ShapeText>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        adjust: Vec<f32>,
    },
    Image {
        src: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        alt: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crop: Option<CropRect>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline: Option<Outline>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shape: Option<ShapeKind>,
    },
    Text {
        text: String,
        #[serde(default)]
        style: TextStyle,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        runs: Vec<TextRun>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paragraphs: Vec<Paragraph>,
        #[serde(default, skip_serializing_if = "is_default_autofit")]
        autofit: Autofit,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline: Option<Outline>,
        /// When true, the box acts as point text (`style.wrap == false`, `autofit == None`):
        /// its width and height fit its content automatically as text or style changes.
        /// Omitted when false so existing courses stay byte-identical.
        #[serde(default, skip_serializing_if = "is_false")]
        point_text: bool,
    },
    Path {
        #[serde(flatten)]
        path: Path,
    },
}
