//! Colours, text styles, and course/player themes.

use serde::{Deserialize, Serialize};

use super::objects::{Align, Paragraph, TextRun, VAlign, is_default_align, is_default_valign};
use super::types::{is_false, yes};

/// `#RRGGBB` or `#RRGGBBAA`. Checked by validation, never trusted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Color(pub String);

impl<'de> Deserialize<'de> for Color {
    /// Reads the text as is, except while a course-wide recolour is running
    /// (see `recolor_course`): then every colour passes through its rules, so
    /// each field of type `Color` is covered without naming it.
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let text = String::deserialize(deserializer)?;
        Ok(Self(crate::recolor::map_color(text)))
    }
}

impl Color {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let s = self.0.as_str();
        s.strip_prefix('#')
            .is_some_and(|h| matches!(h.len(), 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit()))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextStyle {
    #[serde(default = "default_font")]
    pub font: String,
    #[serde(default = "default_size")]
    pub size: f32,
    #[serde(default = "default_text_color")]
    pub color: Color,
    #[serde(default)]
    pub bold: bool,
    /// Font weight `100..=900`, in steps of 100 (`300` Light, `400` Regular,
    /// `700` Bold, `900` Black). `None` means `700` when `bold`, else `400`.
    /// Read values are rounded to the nearest step. Omitted when `None`.
    #[serde(
        default,
        deserialize_with = "deserialize_weight",
        skip_serializing_if = "Option::is_none"
    )]
    pub weight: Option<u16>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub strikethrough: bool,
    #[serde(default, skip_serializing_if = "is_normal_baseline")]
    pub baseline: Baseline,
    /// Extra space after each letter in slide px, `-5..=50`. Omitted when 0.
    #[serde(
        default,
        deserialize_with = "deserialize_letter_spacing",
        skip_serializing_if = "is_zero_spacing"
    )]
    pub letter_spacing: f32,
    #[serde(default, skip_serializing_if = "is_default_align")]
    pub align: Align,
    #[serde(default, skip_serializing_if = "is_default_valign")]
    pub valign: VAlign,
    /// Whether lines wrap at the box width (`true` by default, omitted when true).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub wrap: bool,
    /// Padding inside the text box in slide pixels (`left`, `top`, `right`, `bottom`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insets: Option<TextInsets>,
    /// Text flow direction (`horizontal` by default, omitted when horizontal).
    #[serde(default, skip_serializing_if = "is_default_text_direction")]
    pub direction: TextDirection,
    /// Display-only capitalization (`none` by default, omitted when `none`).
    #[serde(default, skip_serializing_if = "TextCaps::is_none")]
    pub caps: TextCaps,
    /// Underline stroke style (`None` means `Single` when `underline` is true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline_style: Option<UnderlineStyle>,
    /// Optional custom underline colour; `None` uses the text colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline_color: Option<Color>,
    /// Number of text columns (`1..=3`, default `1`, omitted when `1`).
    #[serde(
        default = "default_columns",
        deserialize_with = "deserialize_columns",
        skip_serializing_if = "is_one_u8"
    )]
    pub columns: u8,
    /// Gap between columns in slide px (`0..=500`; `None` uses `24.0` when `columns > 1`).
    #[serde(
        default,
        deserialize_with = "deserialize_opt_column_gap",
        skip_serializing_if = "Option::is_none"
    )]
    pub column_gap: Option<f32>,
}

/// Display-only capitalization mode on a text style or run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextCaps {
    #[default]
    None,
    AllCaps,
    SmallCaps,
}

impl TextCaps {
    #[must_use]
    pub fn is_none(&self) -> bool {
        *self == Self::None
    }
}

/// Underline stroke style on a text style or run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnderlineStyle {
    #[default]
    Single,
    Double,
    Dotted,
    Dashed,
    Thick,
    Wavy,
}

/// Maximum number of columns in a text box.
pub const MAX_TEXT_COLUMNS: u8 = 3;
/// Maximum gap between text columns in slide px.
pub const MAX_COLUMN_GAP: f32 = 500.0;
/// Default gap between text columns in slide px when `columns > 1` and `column_gap` is `None`.
pub const DEFAULT_COLUMN_GAP: f32 = 24.0;

fn default_columns() -> u8 {
    1
}

fn is_one_u8(v: &u8) -> bool {
    *v == 1
}

fn deserialize_columns<'de, D>(deserializer: D) -> Result<u8, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(u8::deserialize(deserializer)?.clamp(1, MAX_TEXT_COLUMNS))
}

fn deserialize_opt_column_gap<'de, D>(deserializer: D) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<f32>::deserialize(deserializer)?
        .and_then(|v| v.is_finite().then(|| v.clamp(0.0, MAX_COLUMN_GAP))))
}

/// Padding inside a text box in slide pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextInsets {
    #[serde(default)]
    pub left: f32,
    #[serde(default)]
    pub top: f32,
    #[serde(default)]
    pub right: f32,
    #[serde(default)]
    pub bottom: f32,
}

/// Text orientation inside a text box or shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextDirection {
    #[default]
    Horizontal,
    /// Rotated 90 degrees clockwise.
    Vertical,
    /// Rotated 270 degrees clockwise (90 degrees counter-clockwise).
    Vertical270,
}

fn is_default_text_direction(dir: &TextDirection) -> bool {
    *dir == TextDirection::Horizontal
}

/// Where text sits relative to the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Baseline {
    #[default]
    Normal,
    Superscript,
    Subscript,
}

/// Smallest and largest letter spacing, in slide px.
pub const MIN_LETTER_SPACING: f32 = -5.0;
pub const MAX_LETTER_SPACING: f32 = 50.0;

/// Repair a letter spacing: non-finite becomes 0, the rest is clamped.
#[must_use]
pub fn clamp_letter_spacing(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(MIN_LETTER_SPACING, MAX_LETTER_SPACING)
    } else {
        0.0
    }
}

fn deserialize_letter_spacing<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(clamp_letter_spacing(f32::deserialize(deserializer)?))
}

pub(super) fn deserialize_weight<'de, D>(deserializer: D) -> Result<Option<u16>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<f64>::deserialize(deserializer)?.and_then(normalize_weight))
}

/// Round a font weight to the nearest of `100..=900` in steps of 100. `None`
/// when it is not a finite number.
#[must_use]
pub fn normalize_weight(weight: f64) -> Option<u16> {
    if !weight.is_finite() {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let step = (weight / 100.0).round().clamp(1.0, 9.0) as u16;
    Some(step * 100)
}

/// The weight text draws at: `weight`, else `700` when `bold`, else `400`.
#[must_use]
pub fn effective_weight(bold: bool, weight: Option<u16>) -> u16 {
    weight.unwrap_or(if bold { 700 } else { 400 })
}

/// A run's own weight over its style's. A run that sets `bold` without a weight
/// keeps the style's weight only when that weight agrees with it (a Light style
/// made bold draws Bold, a Black style made not bold draws Regular).
#[must_use]
pub fn run_weight(style: &TextStyle, run: &TextRun) -> Option<u16> {
    if run.weight.is_some() {
        return run.weight;
    }
    match run.bold {
        Some(true) => style.weight.filter(|w| *w >= 600),
        Some(false) => style.weight.filter(|w| *w < 600),
        None => style.weight,
    }
}

/// The available weight closest to `target`, as CSS matches font weights: for
/// targets up to 500, lighter faces first; above, heavier faces first. Ties
/// go the same way.
#[must_use]
pub fn nearest_weight(available: impl IntoIterator<Item = u16>, target: u16) -> Option<u16> {
    available.into_iter().min_by_key(|w| {
        let d = w.abs_diff(target);
        let wrong_side = if target <= 500 {
            *w > target
        } else {
            *w < target
        };
        (d, wrong_side)
    })
}

pub(super) fn deserialize_run_letter_spacing<'de, D>(
    deserializer: D,
) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<f32>::deserialize(deserializer)?.map(clamp_letter_spacing))
}

fn is_normal_baseline(b: &Baseline) -> bool {
    *b == Baseline::Normal
}

fn is_zero_spacing(v: &f32) -> bool {
    *v == 0.0
}

fn is_true(b: &bool) -> bool {
    *b
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font: default_font(),
            size: default_size(),
            color: default_text_color(),
            bold: false,
            weight: None,
            italic: false,
            underline: false,
            strikethrough: false,
            baseline: Baseline::Normal,
            letter_spacing: 0.0,
            align: Align::Left,
            valign: VAlign::Top,
            wrap: true,
            insets: None,
            direction: TextDirection::Horizontal,
            caps: TextCaps::None,
            underline_style: None,
            underline_color: None,
            columns: 1,
            column_gap: None,
        }
    }
}

fn default_font() -> String {
    "Open Sans".to_owned()
}
fn default_size() -> f32 {
    20.0
}
fn default_text_color() -> Color {
    Color("#1F1F1F".to_owned())
}

/// Course visual theme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    #[serde(default = "default_accent_color")]
    pub accent: Color,
    #[serde(default = "default_background_color")]
    pub background: Color,
    #[serde(default = "default_theme_text_color")]
    pub text: Color,
    #[serde(default = "default_theme_font")]
    pub font: String,
    /// Weight for the theme body font, in steps of 100 from 100 to 900.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_theme_weight"
    )]
    pub font_weight: Option<u16>,
    /// Font for headings (layout titles). `None` means headings use `font`.
    /// Omitted when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading_font: Option<String>,
    /// Weight for headings, including headings that share the body family.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_theme_weight"
    )]
    pub heading_font_weight: Option<u16>,
    #[serde(default)]
    pub player: PlayerTheme,
    /// Named colours the editor offers first in every colour picker, up to
    /// [`MAX_PALETTE_COLORS`]. Objects keep their own concrete colours; the
    /// palette is a list to pick from and to recolour the course by. Omitted
    /// when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<PaletteColor>,
}

/// The most colours a theme palette holds.
pub const MAX_PALETTE_COLORS: usize = 12;

/// The most named text styles a course holds.
pub const MAX_TEXT_STYLES: usize = 50;

/// One named colour in the theme palette.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaletteColor {
    /// Stable id, `[A-Za-z0-9_-]`, unique in the palette.
    pub id: String,
    /// What the editor shows, such as "Brand blue".
    pub name: String,
    pub color: Color,
}

/// A named text style a text object can link to. Applying one copies its look
/// into the object, so the renderer and player never read it; the link lets
/// the editor re-apply a changed style to every object that uses it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedTextStyle {
    /// Stable id, `[A-Za-z0-9_-]`, unique among the course's text styles.
    pub id: String,
    /// What the editor shows, such as "Heading".
    pub name: String,
    /// Font, size, colour, bold, italic, underline, strikethrough, baseline,
    /// letter spacing, align and valign.
    pub style: TextStyle,
    /// Paragraph formatting: line spacing and spacing before and after always
    /// apply; the list kind and indent level apply only when they are not the
    /// defaults. Omitted when the style leaves paragraphs alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paragraphs: Option<Paragraph>,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            accent: default_accent_color(),
            background: default_background_color(),
            text: default_theme_text_color(),
            font: default_theme_font(),
            font_weight: None,
            heading_font: None,
            heading_font_weight: None,
            player: PlayerTheme::default(),
            palette: Vec::new(),
        }
    }
}

impl Theme {
    /// The default weight for text that uses a theme family without a role.
    #[must_use]
    pub fn effective_font_weight(&self, family: &str) -> Option<u16> {
        let family = family.trim();
        if family.is_empty() {
            return None;
        }
        let body = self.font.trim();
        if let Some(heading) = self
            .heading_font
            .as_deref()
            .map(str::trim)
            .filter(|heading| !heading.is_empty() && !heading.eq_ignore_ascii_case(body))
            && heading.eq_ignore_ascii_case(family)
        {
            return self.heading_font_weight;
        }
        self.font_weight
            .filter(|_| body.eq_ignore_ascii_case(family))
    }

    /// The font headings use: `heading_font` when set and not blank, else `font`.
    #[must_use]
    pub fn heading_font_or_body(&self) -> &str {
        match self.heading_font.as_deref() {
            Some(f) if !f.trim().is_empty() => f,
            _ => &self.font,
        }
    }
}

pub(super) fn is_default_theme(t: &Theme) -> bool {
    t == &Theme::default()
}

fn deserialize_theme_weight<'de, D>(deserializer: D) -> Result<Option<u16>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    // Keep invalid values visible to validation rather than repairing them
    // as we do for legacy text weights.
    Option::<u16>::deserialize(deserializer)
}

pub fn default_accent_color() -> Color {
    Color("#2F6FEB".to_owned())
}

pub fn default_background_color() -> Color {
    Color("#FFFFFF".to_owned())
}

pub fn default_theme_text_color() -> Color {
    Color("#1F1F1F".to_owned())
}

pub fn default_theme_font() -> String {
    "Inter".to_owned()
}

/// Player chrome theme colours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerTheme {
    #[serde(default = "default_bar_color")]
    pub bar: Color,
    #[serde(default = "default_bar_text_color")]
    pub bar_text: Color,
    /// Light or dark player chrome: the ground around the slide, the menu
    /// drawer and column, and the end card. Omitted when dark.
    #[serde(default, skip_serializing_if = "ChromeMode::is_dark")]
    pub mode: ChromeMode,
}

impl Default for PlayerTheme {
    fn default() -> Self {
        Self {
            bar: default_bar_color(),
            bar_text: default_bar_text_color(),
            mode: ChromeMode::Dark,
        }
    }
}

/// Light or dark player chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChromeMode {
    #[default]
    Dark,
    Light,
}

impl ChromeMode {
    #[must_use]
    pub fn is_dark(&self) -> bool {
        *self == Self::Dark
    }
}

/// Bar fill a light player chrome starts with.
pub const LIGHT_BAR_COLOR: &str = "#FFFFFF";
/// Bar text a light player chrome starts with.
pub const LIGHT_BAR_TEXT_COLOR: &str = "#1D1D1F";

pub fn default_bar_color() -> Color {
    Color("#1B1B1B".to_owned())
}

pub fn default_bar_text_color() -> Color {
    Color("#FFFFFF".to_owned())
}
