//! Caption look: the author's defaults (saved in `player.caption_style`), the
//! learner's own choice (size and background, kept by the player, never in the
//! course) and the one pure function that turns both into pixels.
//!
//! Every player reads [`resolve_caption_style`], so the web caption box, the
//! frame-drawn captions (audio, Preview, desktop player) and Preview in the
//! browser cannot drift apart.

use serde::{Deserialize, Serialize};

/// Default caption size: 3.8 per cent of the displayed slide height (5 per cent before
/// 0.12.2; the old default read large, so the new one matches its Small).
pub const DEFAULT_CAPTION_SIZE_PERMILLE: u16 = 38;
/// Smallest accepted author size (1.5 % of the slide height).
pub const MIN_CAPTION_SIZE_PERMILLE: u16 = 15;
/// Largest accepted author size (15 % of the slide height).
pub const MAX_CAPTION_SIZE_PERMILLE: u16 = 150;
/// Default background opacity, per cent.
pub const DEFAULT_CAPTION_OPACITY: u8 = 78;
/// Smallest resolved font size, in screen pixels.
pub const MIN_CAPTION_FONT_PX: f32 = 10.0;
/// Largest resolved font size, in screen pixels (a sane bound, not a cap that
/// keeps captions small on a big display).
pub const MAX_CAPTION_FONT_PX: f32 = 200.0;
/// The learner's size choice never lets a caption exceed this share of the
/// displayed slide height.
const MAX_CAPTION_SHARE: f32 = 0.25;
const DEFAULT_TEXT: &str = "#FFFFFF";
const DEFAULT_BACKGROUND: &str = "#000000";
/// Longest accepted caption font name, in characters.
const MAX_FONT_CHARS: usize = 100;

/// Where the caption box sits on the slide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionPosition {
    /// Near the bottom edge, above the control strip.
    #[default]
    Bottom,
    /// Near the top edge.
    Top,
}

/// The author's caption defaults for the whole course.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RawCaptionStyle")]
pub struct CaptionStyle {
    /// Installed or embedded course font; `None` uses the player font.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Font size in thousandths of the displayed slide height (50 is 5 %).
    #[serde(skip_serializing_if = "is_default_size")]
    pub size_permille: u16,
    /// Text colour, `#RRGGBB`.
    #[serde(skip_serializing_if = "is_default_text")]
    pub text_color: String,
    /// Background colour, `#RRGGBB`.
    #[serde(skip_serializing_if = "is_default_background")]
    pub background_color: String,
    /// Background opacity in per cent, `0..=100`.
    #[serde(skip_serializing_if = "is_default_opacity")]
    pub background_opacity: u8,
    /// Bottom or top.
    #[serde(skip_serializing_if = "is_default_position")]
    pub position: CaptionPosition,
}

fn is_default_size(v: &u16) -> bool {
    *v == DEFAULT_CAPTION_SIZE_PERMILLE
}
#[allow(clippy::ptr_arg)]
fn is_default_text(v: &String) -> bool {
    v == DEFAULT_TEXT
}
#[allow(clippy::ptr_arg)]
fn is_default_background(v: &String) -> bool {
    v == DEFAULT_BACKGROUND
}
fn is_default_opacity(v: &u8) -> bool {
    *v == DEFAULT_CAPTION_OPACITY
}
fn is_default_position(v: &CaptionPosition) -> bool {
    *v == CaptionPosition::Bottom
}

impl Default for CaptionStyle {
    fn default() -> Self {
        Self {
            font: None,
            size_permille: DEFAULT_CAPTION_SIZE_PERMILLE,
            text_color: DEFAULT_TEXT.to_owned(),
            background_color: DEFAULT_BACKGROUND.to_owned(),
            background_opacity: DEFAULT_CAPTION_OPACITY,
            position: CaptionPosition::Bottom,
        }
    }
}

/// The on-disk shape: every field optional and unchecked, clamped on the way in.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCaptionStyle {
    #[serde(default)]
    font: Option<String>,
    #[serde(default = "default_size")]
    size_permille: i64,
    #[serde(default = "default_text")]
    text_color: String,
    #[serde(default = "default_background")]
    background_color: String,
    #[serde(default = "default_opacity")]
    background_opacity: i64,
    #[serde(default)]
    position: CaptionPosition,
}

fn default_size() -> i64 {
    i64::from(DEFAULT_CAPTION_SIZE_PERMILLE)
}
fn default_text() -> String {
    DEFAULT_TEXT.to_owned()
}
fn default_background() -> String {
    DEFAULT_BACKGROUND.to_owned()
}
fn default_opacity() -> i64 {
    i64::from(DEFAULT_CAPTION_OPACITY)
}

impl From<RawCaptionStyle> for CaptionStyle {
    fn from(raw: RawCaptionStyle) -> Self {
        Self::sanitized(
            raw.font,
            raw.size_permille,
            &raw.text_color,
            &raw.background_color,
            raw.background_opacity,
            raw.position,
        )
    }
}

impl CaptionStyle {
    /// Build a style from untrusted parts: sizes and opacity clamp, colours
    /// that are not `#RRGGBB` fall back to the default, the font name is
    /// trimmed and capped (blank means the player font).
    #[must_use]
    pub fn sanitized(
        font: Option<String>,
        size_permille: i64,
        text_color: &str,
        background_color: &str,
        background_opacity: i64,
        position: CaptionPosition,
    ) -> Self {
        let font = font
            .map(|f| f.trim().chars().take(MAX_FONT_CHARS).collect::<String>())
            .filter(|f| !f.is_empty());
        let size = size_permille.clamp(
            i64::from(MIN_CAPTION_SIZE_PERMILLE),
            i64::from(MAX_CAPTION_SIZE_PERMILLE),
        );
        let opacity = background_opacity.clamp(0, 100);
        Self {
            font,
            size_permille: u16::try_from(size).unwrap_or(DEFAULT_CAPTION_SIZE_PERMILLE),
            text_color: normalize(text_color, DEFAULT_TEXT),
            background_color: normalize(background_color, DEFAULT_BACKGROUND),
            background_opacity: u8::try_from(opacity).unwrap_or(DEFAULT_CAPTION_OPACITY),
            position,
        }
    }

    /// Whether every field is at its default (the style is then omitted from
    /// `course.json`).
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// `#RRGGBB` in upper case, or `fallback`.
fn normalize(value: &str, fallback: &str) -> String {
    let value = value.trim();
    match parse_rgb(value) {
        Some([r, g, b]) => format!("#{r:02X}{g:02X}{b:02X}"),
        None => fallback.to_owned(),
    }
}

/// Parse `#RRGGBB`.
#[must_use]
pub fn parse_rgb(value: &str) -> Option<[u8; 3]> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let channel = |start: usize| u8::from_str_radix(hex.get(start..start + 2)?, 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// The learner's caption size choice: a multiplier on the author's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionSize {
    /// About 0.75 times the author size.
    Small,
    /// The author size.
    #[default]
    Medium,
    /// About 1.5 times.
    Large,
    /// About 2 times.
    ExtraLarge,
}

impl CaptionSize {
    /// Every choice, smallest first.
    pub const ALL: [Self; 4] = [Self::Small, Self::Medium, Self::Large, Self::ExtraLarge];

    /// The multiplier on the author's size.
    #[must_use]
    pub const fn multiplier(self) -> f32 {
        match self {
            Self::Small => 0.75,
            Self::Medium => 1.0,
            Self::Large => 1.5,
            Self::ExtraLarge => 2.0,
        }
    }

    /// The player string key that labels this choice.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Small => "captionSizeSmall",
            Self::Medium => "captionSizeMedium",
            Self::Large => "captionSizeLarge",
            Self::ExtraLarge => "captionSizeExtraLarge",
        }
    }

    /// The next larger choice, wrapping to the smallest.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Small => Self::Medium,
            Self::Medium => Self::Large,
            Self::Large => Self::ExtraLarge,
            Self::ExtraLarge => Self::Small,
        }
    }
}

/// The learner's caption background choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionBackground {
    /// The author's colour and opacity.
    #[default]
    Author,
    /// The author's colour, fully opaque.
    Solid,
    /// No background box.
    None,
}

impl CaptionBackground {
    /// Every choice, in menu order.
    pub const ALL: [Self; 3] = [Self::Author, Self::Solid, Self::None];

    /// The player string key that labels this choice.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Author => "captionBackgroundAuthor",
            Self::Solid => "captionBackgroundSolid",
            Self::None => "captionBackgroundNone",
        }
    }

    /// The next choice, wrapping to the first.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Author => Self::Solid,
            Self::Solid => Self::None,
            Self::None => Self::Author,
        }
    }
}

/// What a learner chose for captions. Kept by the player (browser storage per
/// course, or the desktop player's session), never written to the course and
/// never sent to an LMS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptionPrefs {
    /// Size choice.
    pub size: CaptionSize,
    /// Background choice.
    pub background: CaptionBackground,
}

impl CaptionPrefs {
    /// Read stored text; anything unreadable is the default choice.
    #[must_use]
    pub fn from_storage(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// The text to store, or `None` for the default choice (nothing to keep).
    #[must_use]
    pub fn to_storage(self) -> Option<String> {
        if self == Self::default() {
            None
        } else {
            serde_json::to_string(&self).ok()
        }
    }
}

/// The caption look in screen pixels, ready to paint.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedCaption {
    /// Font family name, or `None` for the player font.
    pub font: Option<String>,
    /// Font size in screen pixels.
    pub font_px: f32,
    /// Text colour.
    pub text: [u8; 3],
    /// Background colour.
    pub background: [u8; 3],
    /// Background opacity, `0.0..=1.0` (0 draws no box).
    pub background_alpha: f32,
    /// True when the box sits at the top.
    pub top: bool,
    /// Padding inside the box, in pixels.
    pub padding_px: f32,
    /// Corner radius, in pixels.
    pub radius_px: f32,
    /// Gap between the box and the slide edge, in pixels.
    pub margin_px: f32,
}

/// Author style, learner choice and the displayed slide height in pixels give
/// the caption look. Pure; a hostile or missing height gives the smallest size.
#[must_use]
pub fn resolve_caption_style(
    author: &CaptionStyle,
    prefs: CaptionPrefs,
    slide_height_px: f32,
) -> ResolvedCaption {
    let height = if slide_height_px.is_finite() && slide_height_px > 0.0 {
        slide_height_px
    } else {
        0.0
    };
    let share =
        (f32::from(author.size_permille) / 1000.0 * prefs.size.multiplier()).min(MAX_CAPTION_SHARE);
    let font_px = (height * share).clamp(MIN_CAPTION_FONT_PX, MAX_CAPTION_FONT_PX);
    let background_alpha = match prefs.background {
        CaptionBackground::Author => f32::from(author.background_opacity) / 100.0,
        CaptionBackground::Solid => 1.0,
        CaptionBackground::None => 0.0,
    };
    ResolvedCaption {
        font: author.font.clone(),
        font_px,
        text: parse_rgb(&author.text_color).unwrap_or([255, 255, 255]),
        background: parse_rgb(&author.background_color).unwrap_or([0, 0, 0]),
        background_alpha,
        top: author.position == CaptionPosition::Top,
        padding_px: font_px * 0.3,
        radius_px: font_px * 0.2,
        margin_px: (font_px * 0.6).max(8.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_omitted_and_round_trips() {
        let style = CaptionStyle::default();
        assert!(style.is_default());
        assert_eq!(serde_json::to_string(&style).unwrap_or_default(), "{}");
        let back: CaptionStyle = serde_json::from_str("{}").unwrap_or_default();
        assert_eq!(back, style);
    }

    #[test]
    fn hostile_values_clamp_on_deserialize() {
        let style: CaptionStyle = serde_json::from_str(
            r##"{"size_permille": 99999, "background_opacity": -5, "text_color": "red", "background_color": "#12", "font": "   "}"##,
        )
        .unwrap_or_default();
        assert_eq!(style.size_permille, MAX_CAPTION_SIZE_PERMILLE);
        assert_eq!(style.background_opacity, 0);
        assert_eq!(style.text_color, "#FFFFFF");
        assert_eq!(style.background_color, "#000000");
        assert_eq!(style.font, None);
        let tiny: CaptionStyle =
            serde_json::from_str(r#"{"size_permille": 0}"#).unwrap_or_default();
        assert_eq!(tiny.size_permille, MIN_CAPTION_SIZE_PERMILLE);
    }

    #[test]
    fn colours_normalise_and_long_font_names_cap() {
        let long = "x".repeat(500);
        let style = CaptionStyle::sanitized(
            Some(long),
            50,
            "#ffcc00",
            "#000000",
            50,
            CaptionPosition::Top,
        );
        assert_eq!(style.text_color, "#FFCC00");
        assert_eq!(style.font.as_deref().map(str::len), Some(MAX_FONT_CHARS));
        assert_eq!(style.position, CaptionPosition::Top);
    }

    #[test]
    fn unknown_fields_are_rejected() {
        assert!(serde_json::from_str::<CaptionStyle>(r#"{"nope": 1}"#).is_err());
    }

    #[test]
    fn size_grows_with_the_displayed_slide_without_a_small_cap() {
        let author = CaptionStyle::default();
        let small = resolve_caption_style(&author, CaptionPrefs::default(), 400.0);
        let big = resolve_caption_style(&author, CaptionPrefs::default(), 2160.0);
        assert!((small.font_px - 15.2).abs() < 0.01, "{}", small.font_px);
        assert!((big.font_px - 82.08).abs() < 0.01, "{}", big.font_px);
    }

    #[test]
    fn learner_size_multiplies_the_author_size() {
        let author = CaptionStyle::default();
        let px = |size| {
            resolve_caption_style(
                &author,
                CaptionPrefs {
                    size,
                    ..CaptionPrefs::default()
                },
                800.0,
            )
            .font_px
        };
        assert!((px(CaptionSize::Small) - 22.8).abs() < 0.01);
        assert!((px(CaptionSize::Medium) - 30.4).abs() < 0.01);
        assert!((px(CaptionSize::Large) - 45.6).abs() < 0.01);
        assert!((px(CaptionSize::ExtraLarge) - 60.8).abs() < 0.01);
    }

    #[test]
    fn size_has_a_sane_upper_and_lower_bound() {
        let author = CaptionStyle {
            size_permille: MAX_CAPTION_SIZE_PERMILLE,
            ..CaptionStyle::default()
        };
        let prefs = CaptionPrefs {
            size: CaptionSize::ExtraLarge,
            ..CaptionPrefs::default()
        };
        let huge = resolve_caption_style(&author, prefs, 800.0);
        assert!(huge.font_px <= 800.0 * 0.25 + 0.01, "{}", huge.font_px);
        let capped = resolve_caption_style(&author, prefs, 1.0e9);
        assert_eq!(capped.font_px, MAX_CAPTION_FONT_PX);
        for bad in [0.0, -3.0, f32::NAN, f32::INFINITY] {
            let r = resolve_caption_style(&CaptionStyle::default(), CaptionPrefs::default(), bad);
            assert!(r.font_px >= MIN_CAPTION_FONT_PX && r.font_px.is_finite());
        }
    }

    #[test]
    fn learner_background_overrides_the_author_opacity() {
        let author = CaptionStyle::default();
        let alpha = |background| {
            resolve_caption_style(
                &author,
                CaptionPrefs {
                    background,
                    ..CaptionPrefs::default()
                },
                600.0,
            )
            .background_alpha
        };
        assert!((alpha(CaptionBackground::Author) - 0.78).abs() < 0.001);
        assert_eq!(alpha(CaptionBackground::Solid), 1.0);
        assert_eq!(alpha(CaptionBackground::None), 0.0);
    }

    #[test]
    fn position_colours_and_font_pass_through() {
        let author = CaptionStyle::sanitized(
            Some("Lato".into()),
            60,
            "#FFFF00",
            "#102030",
            40,
            CaptionPosition::Top,
        );
        let r = resolve_caption_style(&author, CaptionPrefs::default(), 500.0);
        assert!(r.top);
        assert_eq!(r.text, [255, 255, 0]);
        assert_eq!(r.background, [0x10, 0x20, 0x30]);
        assert_eq!(r.font.as_deref(), Some("Lato"));
        assert!((r.font_px - 30.0).abs() < 0.01);
    }

    #[test]
    fn prefs_storage_round_trips_and_tolerates_junk() {
        assert_eq!(CaptionPrefs::default().to_storage(), None);
        let prefs = CaptionPrefs {
            size: CaptionSize::Large,
            background: CaptionBackground::None,
        };
        let text = prefs.to_storage().unwrap_or_default();
        assert_eq!(CaptionPrefs::from_storage(&text), prefs);
        assert_eq!(
            CaptionPrefs::from_storage("{{not json"),
            CaptionPrefs::default()
        );
        assert_eq!(
            CaptionPrefs::from_storage(r#"{"size":"huge"}"#),
            CaptionPrefs::default()
        );
    }

    #[test]
    fn cycling_visits_every_choice() {
        let mut size = CaptionSize::Small;
        for expected in [
            CaptionSize::Medium,
            CaptionSize::Large,
            CaptionSize::ExtraLarge,
            CaptionSize::Small,
        ] {
            size = size.next();
            assert_eq!(size, expected);
        }
        assert_eq!(CaptionBackground::None.next(), CaptionBackground::Author);
    }
}
