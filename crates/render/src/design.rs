//! Design tokens, themes, palettes, and styling for CourseCraft.
//!
//! Provides the design system defined in `docs/plans/m5-look-and-feel.md`:
//! exact colour roles and hex values for Dark and Light modes, type sizes,
//! spacing scale, corner radii, control heights, shadows, and WCAG contrast calculations.

use std::collections::BTreeMap;

use egui::epaint::Shadow;
use egui::{
    Color32, CornerRadius, FontFamily, FontId, Id, Margin, RichText, Stroke, TextStyle, vec2,
};

use crate::font::install_fonts;

/// Theme mode for the editor and application chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    /// Dark theme (default). Refined neutral greys.
    #[default]
    Dark,
    /// Light theme. Clean, bright surfaces with strong contrast.
    Light,
}

/// Theme preference stored in preferences and selectable from menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePref {
    /// Always use dark theme.
    #[default]
    Dark,
    /// Always use light theme.
    Light,
    /// Match operating system theme (defaults to dark if undetermined).
    System,
}

impl ThemePref {
    /// Resolve preference to a concrete [`ThemeMode`] given the egui context.
    #[must_use]
    pub fn resolve(self, ctx: &egui::Context) -> ThemeMode {
        match self {
            Self::Dark => ThemeMode::Dark,
            Self::Light => ThemeMode::Light,
            Self::System => match ctx.system_theme() {
                Some(egui::Theme::Light) => ThemeMode::Light,
                _ => ThemeMode::Dark,
            },
        }
    }
}

/// Editor performance preference controlling cache ceilings and editor-only preview detail.
///
/// Published courses are never visually affected by this setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PerformanceMode {
    /// Automatically pick Lite on constrained devices or large courses.
    #[default]
    Auto,
    /// Standard cache ceilings and full editor preview detail.
    Standard,
    /// Lower editor cache ceilings and simplified editor preview detail.
    Lite,
}

/// Concrete cache ceilings and editor-only paint quality resolved from [`PerformanceMode`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerfProfile {
    /// Unified decoded media cache ceiling in bytes.
    pub media_budget_bytes: u64,
    /// Maximum longest-side pixel dimension for canvas-tier raster decoding.
    pub max_canvas_decode_px: u32,
    /// Maximum longest-side pixel dimension for thumbnail-tier raster decoding.
    pub max_thumb_decode_px: u32,
    /// Maximum composed thumbnails retained in the editor navigator cache.
    pub thumbnail_cache_entries: usize,
    /// Maximum entries retained in the per-context text layout cache.
    pub text_layout_cache_entries: usize,
    /// Maximum entries retained in the per-context shape mesh cache.
    pub shape_mesh_cache_entries: usize,
    /// Blur/glow approximation layers (editor-only; published player always uses Standard).
    pub max_effect_layers: usize,
    /// Whether 3-D tilt, depth and bevel are projected (editor-only; Lite draws them flat, the
    /// published player always uses Standard).
    pub projected_3d: bool,
    /// Maximum triangle edge length in points for gradient subdivision (editor-only; published player always uses Standard).
    pub gradient_max_edge: f32,
    /// Whether pulsing marker rings animate (editor-only; published player respects `reduced_motion` only).
    pub marker_pulse: bool,
    /// Maximum raw bytes kept in the web player's HTTP media cache.
    pub web_media_cache_bytes: usize,
}

impl PerfProfile {
    const MIB: u64 = 1024 * 1024;
    const MIB_USIZE: usize = 1024 * 1024;

    /// Resolve the editor performance profile for the current device and course size.
    ///
    /// In [`PerformanceMode::Auto`], switches to Lite when running on a low-memory
    /// device, when `slide_count > 150`, when `raw_media_bytes > 256 MiB`, or on
    /// wasm when `raw_media_bytes > 64 MiB`.
    #[must_use]
    pub const fn for_editor(
        mode: PerformanceMode,
        is_wasm: bool,
        low_memory_device: bool,
        slide_count: usize,
        raw_media_bytes: u64,
    ) -> Self {
        let use_lite = match mode {
            PerformanceMode::Lite => true,
            PerformanceMode::Standard => false,
            PerformanceMode::Auto => {
                low_memory_device
                    || slide_count > 150
                    || raw_media_bytes > 256 * Self::MIB
                    || (is_wasm && raw_media_bytes > 64 * Self::MIB)
            }
        };
        if use_lite {
            Self {
                media_budget_bytes: 64 * Self::MIB,
                max_canvas_decode_px: 1024,
                max_thumb_decode_px: 256,
                thumbnail_cache_entries: 32,
                text_layout_cache_entries: 96,
                shape_mesh_cache_entries: 96,
                max_effect_layers: 2,
                projected_3d: false,
                gradient_max_edge: 24.0,
                marker_pulse: false,
                web_media_cache_bytes: 32 * Self::MIB_USIZE,
            }
        } else if is_wasm {
            Self {
                media_budget_bytes: 96 * Self::MIB,
                max_canvas_decode_px: 1536,
                max_thumb_decode_px: 384,
                thumbnail_cache_entries: 64,
                text_layout_cache_entries: 128,
                shape_mesh_cache_entries: 128,
                max_effect_layers: 4,
                projected_3d: true,
                gradient_max_edge: 16.0,
                marker_pulse: true,
                web_media_cache_bytes: 64 * Self::MIB_USIZE,
            }
        } else {
            Self {
                media_budget_bytes: 256 * Self::MIB,
                max_canvas_decode_px: 2048,
                max_thumb_decode_px: 384,
                thumbnail_cache_entries: 128,
                text_layout_cache_entries: 256,
                shape_mesh_cache_entries: 256,
                max_effect_layers: 6,
                projected_3d: true,
                gradient_max_edge: 12.0,
                marker_pulse: true,
                web_media_cache_bytes: 64 * Self::MIB_USIZE,
            }
        }
    }

    /// Resolve a runtime-cache-only profile for the published player.
    ///
    /// Always preserves full Standard visual fidelity (`max_effect_layers = 6`,
    /// `gradient_max_edge = 12.0`, `marker_pulse = true`, `max_canvas_decode_px = 2048`),
    /// lowering only memory cache ceilings when `lite_cache` is true.
    #[must_use]
    pub const fn for_player_cache(lite_cache: bool, is_wasm: bool) -> Self {
        if lite_cache {
            Self {
                media_budget_bytes: 64 * Self::MIB,
                max_canvas_decode_px: 2048,
                max_thumb_decode_px: 384,
                thumbnail_cache_entries: 32,
                text_layout_cache_entries: 96,
                shape_mesh_cache_entries: 96,
                max_effect_layers: 6,
                projected_3d: true,
                gradient_max_edge: 12.0,
                marker_pulse: true,
                web_media_cache_bytes: 32 * Self::MIB_USIZE,
            }
        } else if is_wasm {
            Self {
                media_budget_bytes: 96 * Self::MIB,
                max_canvas_decode_px: 2048,
                max_thumb_decode_px: 384,
                thumbnail_cache_entries: 64,
                text_layout_cache_entries: 128,
                shape_mesh_cache_entries: 128,
                max_effect_layers: 6,
                projected_3d: true,
                gradient_max_edge: 12.0,
                marker_pulse: true,
                web_media_cache_bytes: 64 * Self::MIB_USIZE,
            }
        } else {
            Self {
                media_budget_bytes: 256 * Self::MIB,
                max_canvas_decode_px: 2048,
                max_thumb_decode_px: 384,
                thumbnail_cache_entries: 128,
                text_layout_cache_entries: 256,
                shape_mesh_cache_entries: 256,
                max_effect_layers: 6,
                projected_3d: true,
                gradient_max_edge: 12.0,
                marker_pulse: true,
                web_media_cache_bytes: 64 * Self::MIB_USIZE,
            }
        }
    }
}

/// Active per-context paint quality settings.
///
/// Defaults to Standard visual quality so published players and offscreen
/// renders are unaffected unless an editor explicitly applies a [`PerfProfile`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaintQuality {
    pub max_effect_layers: usize,
    /// Whether 3-D effects are projected (false draws pictures and shapes flat).
    pub projected_3d: bool,
    pub gradient_max_edge: f32,
    pub marker_pulse: bool,
}

impl Default for PaintQuality {
    fn default() -> Self {
        Self {
            max_effect_layers: 6,
            projected_3d: true,
            gradient_max_edge: 12.0,
            marker_pulse: true,
        }
    }
}

/// Colour palette roles for application chrome.
///
/// All values are sRGB and meet WCAG AA contrast standards on their respective surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Window ground.
    pub app: Color32,
    /// Backdrop behind the slide canvas.
    pub canvas: Color32,
    /// Surfaces of toolbars, navigator, inspector, timeline, and status bar.
    pub panel: Color32,
    /// Surfaces of popovers, menus, dialogs, and cards.
    pub raised: Color32,
    /// Background of text fields, drag values, and combo buttons.
    pub input: Color32,
    /// Hover fill on panels.
    pub hover: Color32,
    /// Hover fill on `raised` surfaces (menus, popups, dialogs, cards).
    pub hover_raised: Color32,
    /// Pressed or neutral-selected fill.
    pub pressed: Color32,
    /// Hairlines and separators (1 px).
    pub border: Color32,
    /// Input outlines and focused-panel edges.
    pub border_strong: Color32,
    /// Primary text.
    pub text: Color32,
    /// Labels and section headers.
    pub text_secondary: Color32,
    /// Placeholders, hints, and timecodes.
    pub text_tertiary: Color32,
    /// Disabled text.
    pub text_disabled: Color32,
    /// Primary actions, selection handles, active tabs.
    pub accent: Color32,
    /// Hover state on accent fills.
    pub accent_hover: Color32,
    /// Pressed state on accent fills.
    pub accent_pressed: Color32,
    /// Accent colour when used as text or icons on panel.
    pub accent_text: Color32,
    /// Selected row or thumbnail fill, text selection ground.
    pub accent_subtle: Color32,
    /// Success indicator (green).
    pub success: Color32,
    /// Warning indicator (yellow/amber).
    pub warning: Color32,
    /// Shape adjustment handles (yellow diamonds).
    pub adjust_handle: Color32,
    /// Danger or error indicator (red).
    pub danger: Color32,
}

impl Palette {
    /// The default dark palette from the M5 design specification.
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            app: Color32::from_rgb(0x1C, 0x1C, 0x1E),
            canvas: Color32::from_rgb(0x16, 0x16, 0x18),
            panel: Color32::from_rgb(0x25, 0x25, 0x28),
            raised: Color32::from_rgb(0x2F, 0x2F, 0x33),
            input: Color32::from_rgb(0x1E, 0x1E, 0x21),
            hover: Color32::from_rgb(0x3A, 0x3A, 0x40),
            hover_raised: Color32::from_rgb(0x42, 0x42, 0x4A),
            pressed: Color32::from_rgb(0x46, 0x46, 0x4E),
            border: Color32::from_rgb(0x36, 0x36, 0x3A),
            border_strong: Color32::from_rgb(0x48, 0x48, 0x4E),
            text: Color32::from_rgb(0xF2, 0xF2, 0xF5),
            text_secondary: Color32::from_rgb(0xB4, 0xB4, 0xBC),
            text_tertiary: Color32::from_rgb(0x98, 0x98, 0xA0),
            text_disabled: Color32::from_rgb(0x55, 0x55, 0x5B),
            accent: Color32::from_rgb(0x0B, 0x7F, 0x72),
            accent_hover: Color32::from_rgb(0x08, 0x6A, 0x5F),
            accent_pressed: Color32::from_rgb(0x06, 0x55, 0x4C),
            accent_text: Color32::from_rgb(0x3C, 0xCF, 0xBC),
            accent_subtle: Color32::from_rgb(0x16, 0x3C, 0x38),
            success: Color32::from_rgb(0x30, 0xD1, 0x58),
            warning: Color32::from_rgb(0xFF, 0xD6, 0x0A),
            adjust_handle: Color32::from_rgb(0xFF, 0xD6, 0x0A),
            danger: Color32::from_rgb(0xFF, 0x98, 0x92),
        }
    }

    /// The light palette from the M5 design specification.
    #[must_use]
    pub const fn light() -> Self {
        Self {
            app: Color32::from_rgb(0xEC, 0xEC, 0xEE),
            canvas: Color32::from_rgb(0xE3, 0xE3, 0xE6),
            panel: Color32::from_rgb(0xF6, 0xF6, 0xF7),
            raised: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            input: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            hover: Color32::from_rgb(0xDC, 0xDC, 0xE3),
            hover_raised: Color32::from_rgb(0xDC, 0xDC, 0xE3),
            pressed: Color32::from_rgb(0xCA, 0xCA, 0xD4),
            border: Color32::from_rgb(0xE1, 0xE1, 0xE4),
            border_strong: Color32::from_rgb(0xC9, 0xC9, 0xCE),
            text: Color32::from_rgb(0x1D, 0x1D, 0x1F),
            text_secondary: Color32::from_rgb(0x52, 0x52, 0x5A),
            text_tertiary: Color32::from_rgb(0x6E, 0x6E, 0x75),
            text_disabled: Color32::from_rgb(0xB4, 0xB4, 0xBA),
            accent: Color32::from_rgb(0x0B, 0x7F, 0x72),
            accent_hover: Color32::from_rgb(0x08, 0x6A, 0x5F),
            accent_pressed: Color32::from_rgb(0x06, 0x55, 0x4C),
            accent_text: Color32::from_rgb(0x08, 0x69, 0x5F),
            accent_subtle: Color32::from_rgb(0xD4, 0xF0, 0xEC),
            success: Color32::from_rgb(0x1F, 0x9D, 0x44),
            warning: Color32::from_rgb(0x85, 0x4F, 0x00),
            adjust_handle: Color32::from_rgb(0x99, 0x5B, 0x00),
            danger: Color32::from_rgb(0xAD, 0x00, 0x12),
        }
    }

    /// Return the palette corresponding to `mode`.
    #[must_use]
    pub const fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }
}

// ----------------------------------------------------------------------------
// Spacing scale tokens (4 pt base)
// ----------------------------------------------------------------------------

pub const SPACE_XS: f32 = 2.0;
pub const SPACE_SM: f32 = 4.0;
pub const SPACE_6: f32 = 6.0;
pub const SPACE_MD: f32 = 8.0;
pub const SPACE_LG: f32 = 12.0;
pub const SPACE_XL: f32 = 16.0;
pub const SPACE_20: f32 = 20.0;
pub const SPACE_24: f32 = 24.0;
pub const SPACE_32: f32 = 32.0;
pub const SPACE_48: f32 = 48.0;

/// Clear alias module for spacing scale tokens.
pub mod space {
    pub const S2: f32 = 2.0;
    pub const S4: f32 = 4.0;
    pub const S6: f32 = 6.0;
    pub const S8: f32 = 8.0;
    pub const S12: f32 = 12.0;
    pub const S16: f32 = 16.0;
    pub const S20: f32 = 20.0;
    pub const S24: f32 = 24.0;
    pub const S32: f32 = 32.0;
    pub const S48: f32 = 48.0;
}

// ----------------------------------------------------------------------------
// Corner radii tokens
// ----------------------------------------------------------------------------

/// Radius for checkboxes, small status chips, and timeline bars (4 px).
pub const RADIUS_SM: f32 = 4.0;
/// Radius for standard buttons, text inputs, and thumbnails (6 px).
pub const RADIUS_MD: f32 = 6.0;
/// Radius for popovers, menus, and cards (8 px).
pub const RADIUS_LG: f32 = 8.0;
/// Radius for dialogs and welcome cards (12 px).
pub const RADIUS_XL: f32 = 12.0;

// ----------------------------------------------------------------------------
// Control heights & layout tokens
// ----------------------------------------------------------------------------

/// Neutral ground behind the letterboxed course in the learner player (#0E0E10).
pub const PLAYER_GROUND: Color32 = Color32::from_rgb(0x0E, 0x0E, 0x10);

/// Compact icon size (16 px).
pub const ICON_SM: f32 = 16.0;
/// Toolbar icon size (18 px).
pub const ICON_TOOLBAR: f32 = 18.0;
/// Compact control height for inspector fields and timeline items (26 px).
pub const CONTROL_COMPACT: f32 = 26.0;
/// Toolbar button height (30 px).
pub const CONTROL_TOOLBAR: f32 = 30.0;
/// Primary dialog button height (32 px).
pub const CONTROL_PRIMARY: f32 = 32.0;
/// Standard panel inner padding / margin (12 px).
pub const PANEL_MARGIN: f32 = 12.0;

// ----------------------------------------------------------------------------
// Typography size tokens (points)
// ----------------------------------------------------------------------------

pub const SIZE_DISPLAY: f32 = 28.0;
pub const SIZE_HEADING: f32 = 20.0;
pub const SIZE_TITLE: f32 = 15.0;
pub const SIZE_BODY: f32 = 13.0;
pub const SIZE_BODY_STRONG: f32 = 13.0;
pub const SIZE_CAPTION: f32 = 11.0;
pub const SIZE_SMALL: f32 = 11.0;
pub const SIZE_MONO: f32 = 12.0;

// ----------------------------------------------------------------------------
// Shadow constructors
// ----------------------------------------------------------------------------

/// Drop shadow for popovers and popup menus.
#[must_use]
pub fn popover_shadow(mode: ThemeMode) -> Shadow {
    let color = match mode {
        ThemeMode::Dark => Color32::from_rgba_unmultiplied(0, 0, 0, 0x66),
        ThemeMode::Light => Color32::from_rgba_unmultiplied(0, 0, 0, 0x2A),
    };
    Shadow {
        offset: [0, 6],
        blur: 20,
        spread: 0,
        color,
    }
}

/// Drop shadow for modal and floating dialogs.
#[must_use]
pub fn dialog_shadow(mode: ThemeMode) -> Shadow {
    let color = match mode {
        ThemeMode::Dark => Color32::from_rgba_unmultiplied(0, 0, 0, 0x66),
        ThemeMode::Light => Color32::from_rgba_unmultiplied(0, 0, 0, 0x2A),
    };
    Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color,
    }
}

/// Drop shadow for the slide on the canvas ground.
#[must_use]
pub fn slide_shadow(mode: ThemeMode) -> Shadow {
    let color = match mode {
        ThemeMode::Dark => Color32::from_rgba_unmultiplied(0, 0, 0, 0x80),
        ThemeMode::Light => Color32::from_rgba_unmultiplied(0, 0, 0, 0x33),
    };
    Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color,
    }
}

// ----------------------------------------------------------------------------
// Named text style helpers
// ----------------------------------------------------------------------------

/// Caption text (11 pt semibold, section header in `text_secondary`).
#[must_use]
pub fn caption(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .text_style(TextStyle::Name("caption".into()))
        .weak()
}

/// Title text (15 pt semibold, panel headers and inspector content headers).
#[must_use]
pub fn title(text: impl Into<String>) -> RichText {
    RichText::new(text).text_style(TextStyle::Name("title".into()))
}

/// Heading text (20 pt semibold, dialog titles, empty-state titles).
#[must_use]
pub fn heading(text: impl Into<String>) -> RichText {
    RichText::new(text).text_style(TextStyle::Heading)
}

/// Display text (28 pt semibold, welcome screen title).
#[must_use]
pub fn display(text: impl Into<String>) -> RichText {
    RichText::new(text).text_style(TextStyle::Name("display".into()))
}

/// Small text (11 pt regular, hints, metadata, thumbnail numbers).
#[must_use]
pub fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).text_style(TextStyle::Small)
}

/// Body text (13 pt regular, standard controls and labels).
#[must_use]
pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).text_style(TextStyle::Body)
}

/// Body strong text (13 pt semibold, emphasised labels).
#[must_use]
pub fn body_strong(text: impl Into<String>) -> RichText {
    RichText::new(text).text_style(TextStyle::Name("body_strong".into()))
}

// ----------------------------------------------------------------------------
// Apply style & palette access
// ----------------------------------------------------------------------------

const PALETTE_ID: &str = "coursecraft-palette";
const THEME_MODE_ID: &str = "coursecraft-theme-mode";
const PAINT_QUALITY_ID: &str = "coursecraft-paint-quality";
const CONTROL_OUTLINE_PLUGIN_ID: &str = "coursecraft-control-outline-plugin";

/// egui plugin that keeps the 3:1 resting control outline ONLY on check boxes,
/// radio buttons, and single/multi-line text fields (stripping it from buttons,
/// tabs, chips, drop-downs, number fields, and other controls that inherit
/// `widgets.inactive.bg_stroke`), and vertically centres single-line text field
/// contents without changing field height.
struct ControlOutlinePlugin;

#[derive(Default)]
struct ControlBounds {
    checkboxes: Vec<egui::Rect>,
    radios: Vec<egui::Rect>,
    text_inputs: Vec<egui::Rect>,
    singleline_inputs: Vec<egui::Rect>,
}

fn rect_from_accesskit(r: egui::accesskit::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(r.x0 as f32, r.y0 as f32),
        egui::pos2(r.x1 as f32, r.y1 as f32),
    )
}

fn is_resting_control_stroke(stroke: Stroke, border: Color32) -> bool {
    stroke.width > 0.0 && (stroke.width - 1.0).abs() < 0.05 && stroke.color == border
}

fn rects_close(a: egui::Rect, b: egui::Rect, tol: f32) -> bool {
    (a.min.x - b.min.x).abs() <= tol
        && (a.min.y - b.min.y).abs() <= tol
        && (a.max.x - b.max.x).abs() <= tol
        && (a.max.y - b.max.y).abs() <= tol
}

fn rect_is_checkbox_box(
    r: &egui::epaint::RectShape,
    icon_width: f32,
    checkboxes: &[egui::Rect],
) -> bool {
    let w = r.rect.width();
    let h = r.rect.height();
    let size_ok = (w - h).abs() <= 1.5 && w >= (icon_width - 2.0).max(8.0) && w <= icon_width + 4.0;
    let radius_ok = r.corner_radius.nw <= 5
        && r.corner_radius.ne <= 5
        && r.corner_radius.sw <= 5
        && r.corner_radius.se <= 5;
    if !size_ok || !radius_ok {
        return false;
    }
    checkboxes
        .iter()
        .any(|cb| cb.expand(2.0).contains_rect(r.rect))
}

fn rect_is_text_input(rect: egui::Rect, text_inputs: &[egui::Rect]) -> bool {
    text_inputs.iter().any(|ti| rects_close(rect, *ti, 2.0))
}

fn circle_is_radio_button(
    c: &egui::epaint::CircleShape,
    icon_width: f32,
    radios: &[egui::Rect],
) -> bool {
    let expected_r = icon_width * 0.5;
    if (c.radius - expected_r).abs() > 2.5 {
        return false;
    }
    radios.iter().any(|rb| rb.expand(2.0).contains(c.center))
}

fn filter_control_outlines(
    shape: &mut egui::Shape,
    border: Color32,
    input_fill: Color32,
    icon_width: f32,
    bounds: Option<&ControlBounds>,
) {
    match shape {
        egui::Shape::Rect(r) => {
            if is_resting_control_stroke(r.stroke, border) {
                let keep = match bounds {
                    Some(b) => {
                        rect_is_checkbox_box(r, icon_width, &b.checkboxes)
                            || rect_is_text_input(r.rect, &b.text_inputs)
                    }
                    None => r.fill == input_fill,
                };
                if !keep {
                    r.stroke = Stroke::NONE;
                }
            }
        }
        egui::Shape::Circle(c) => {
            if is_resting_control_stroke(c.stroke, border) {
                let keep = match bounds {
                    Some(b) => circle_is_radio_button(c, icon_width, &b.radios),
                    None => c.fill == input_fill,
                };
                if !keep {
                    c.stroke = Stroke::NONE;
                }
            }
        }
        egui::Shape::Vec(shapes) => {
            for s in shapes {
                filter_control_outlines(s, border, input_fill, icon_width, bounds);
            }
        }
        _ => {}
    }
}

/// Pair each visible single-line text field's frame `RectShape` with the text /
/// cursor shapes emitted immediately after it, and vertically centre them
/// inside the field without touching scrolled-off shapes from other panels.
fn center_singleline_text_fields(
    shapes: &mut [egui::epaint::ClippedShape],
    singleline_inputs: &[egui::Rect],
    selection_bg: Color32,
    cursor_color: Color32,
    ppp: f32,
) {
    let mut i = 0;
    while i < shapes.len() {
        let field = match &shapes[i].shape {
            egui::Shape::Rect(r) if r.rect.is_positive() && r.rect.height() <= 48.0 => {
                let clip = shapes[i].clip_rect;
                if !clip.intersects(r.rect) {
                    None
                } else {
                    singleline_inputs
                        .iter()
                        .copied()
                        .find(|ti| rects_close(r.rect, *ti, 2.0))
                }
            }
            _ => None,
        };
        let Some(field) = field else {
            i += 1;
            continue;
        };

        // Scan only the shapes emitted directly for this field (stop at the
        // next unrelated RectShape or CircleShape or anything outside `field`).
        let mut end = i + 1;
        let mut dy: Option<f32> = None;
        while end < shapes.len() {
            let clip = shapes[end].clip_rect;
            match &shapes[end].shape {
                egui::Shape::Text(t) => {
                    if t.galley.rows.len() != 1 {
                        break;
                    }
                    let pos_rect = t.galley.rect.translate(t.pos.to_vec2());
                    if !pos_rect.is_finite()
                        || !field.contains(pos_rect.center())
                        || !clip.intersects(field)
                    {
                        break;
                    }
                    if dy.is_none() {
                        let target_dy = field.center().y - pos_rect.center().y;
                        let rounded = (target_dy * ppp).round() / ppp;
                        let min_dy = field.min.y - pos_rect.min.y;
                        let max_dy = field.max.y - pos_rect.max.y;
                        let clamped = if min_dy <= max_dy {
                            rounded.clamp(min_dy, max_dy)
                        } else {
                            target_dy
                        };
                        if rounded.is_finite() && clamped.is_finite() {
                            dy = Some(clamped);
                        }
                    }
                    end += 1;
                }
                egui::Shape::Rect(r) => {
                    let is_selection = r.fill == selection_bg && r.stroke.width == 0.0;
                    let is_cursor = r.fill == cursor_color && r.rect.width() <= 4.0;
                    if (is_selection || is_cursor)
                        && field.contains(r.rect.center())
                        && r.rect.height() < field.height() - 1.0
                    {
                        end += 1;
                    } else {
                        break;
                    }
                }
                egui::Shape::LineSegment { points, stroke } => {
                    let center = egui::pos2(points[0].x, 0.5 * (points[0].y + points[1].y));
                    if stroke.color == cursor_color
                        && (points[0].x - points[1].x).abs() <= 0.5
                        && field.contains(center)
                    {
                        end += 1;
                    } else {
                        break;
                    }
                }
                _ => break,
            }
        }

        if let Some(shift_y) = dy
            && shift_y.abs() > 0.01
        {
            for cs in &mut shapes[i + 1..end] {
                match &mut cs.shape {
                    egui::Shape::Text(t) => t.pos.y += shift_y,
                    egui::Shape::Rect(r) => {
                        let shifted = r.rect.translate(vec2(0.0, shift_y));
                        if field.contains_rect(shifted) {
                            r.rect = shifted;
                        }
                    }
                    egui::Shape::LineSegment { points, .. } => {
                        points[0].y += shift_y;
                        points[1].y += shift_y;
                    }
                    _ => {}
                }
            }
        }

        i = end;
    }
}

impl egui::Plugin for ControlOutlinePlugin {
    fn debug_name(&self) -> &'static str {
        "coursecraft_control_outline"
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        let mode = theme_mode(ctx);
        let p = Palette::for_mode(mode);
        let border = control_border(mode);
        let style = ctx.global_style();
        let icon_width = style.spacing.icon_width;
        let selection_bg = style.visuals.selection.bg_fill;
        let cursor_color = style.visuals.text_cursor.stroke.color;
        let ppp = if output.pixels_per_point.is_finite() && output.pixels_per_point > 0.0 {
            output.pixels_per_point
        } else {
            1.0
        };

        let bounds = output.platform_output.accesskit_update.as_ref().map(|u| {
            let mut b = ControlBounds::default();
            for (_, node) in &u.nodes {
                let Some(ak_rect) = node.bounds() else {
                    continue;
                };
                let rect = rect_from_accesskit(ak_rect);
                if !rect.is_finite() {
                    continue;
                }
                match node.role() {
                    egui::Role::CheckBox => b.checkboxes.push(rect),
                    egui::Role::RadioButton => b.radios.push(rect),
                    egui::Role::TextInput | egui::Role::PasswordInput => {
                        b.text_inputs.push(rect);
                        b.singleline_inputs.push(rect);
                    }
                    egui::Role::MultilineTextInput => b.text_inputs.push(rect),
                    _ => {}
                }
            }
            b
        });

        for clipped in &mut output.shapes {
            filter_control_outlines(
                &mut clipped.shape,
                border,
                p.input,
                icon_width,
                bounds.as_ref(),
            );
        }

        if let Some(ref b) = bounds {
            center_singleline_text_fields(
                &mut output.shapes,
                &b.singleline_inputs,
                selection_bg,
                cursor_color,
                ppp,
            );
        }
    }
}

/// Retrieve the active [`PaintQuality`] from `ctx` data, defaulting to Standard visual quality.
#[must_use]
pub fn paint_quality(ctx: &egui::Context) -> PaintQuality {
    ctx.data(|d| d.get_temp(Id::unique(PAINT_QUALITY_ID)))
        .unwrap_or_default()
}

/// Apply `profile`'s paint quality and render cache entry limits onto `ctx`.
pub fn set_render_profile(ctx: &egui::Context, profile: &PerfProfile) {
    let prev = paint_quality(ctx);
    let next = PaintQuality {
        max_effect_layers: profile.max_effect_layers.max(1),
        projected_3d: profile.projected_3d,
        gradient_max_edge: if profile.gradient_max_edge.is_finite()
            && profile.gradient_max_edge > 0.0
        {
            profile.gradient_max_edge
        } else {
            PaintQuality::default().gradient_max_edge
        },
        marker_pulse: profile.marker_pulse,
    };
    ctx.data_mut(|d| {
        d.insert_temp(Id::unique(PAINT_QUALITY_ID), next);
    });
    if prev.gradient_max_edge.to_bits() != next.gradient_max_edge.to_bits() {
        crate::paint::clear_shape_mesh_cache(ctx);
    }
    crate::text_layout::set_text_layout_cache_limit(ctx, profile.text_layout_cache_entries);
    crate::paint::set_shape_mesh_cache_limit(ctx, profile.shape_mesh_cache_entries);
}

/// Retrieve the active [`Palette`] from `ctx` data, defaulting to dark mode.
#[must_use]
pub fn palette(ctx: &egui::Context) -> Palette {
    ctx.data(|d| d.get_temp(Id::unique(PALETTE_ID)))
        .unwrap_or_else(Palette::dark)
}

/// Retrieve the active [`ThemeMode`] from `ctx` data, defaulting to dark mode.
#[must_use]
pub fn theme_mode(ctx: &egui::Context) -> ThemeMode {
    ctx.data(|d| d.get_temp(Id::unique(THEME_MODE_ID)))
        .unwrap_or(ThemeMode::Dark)
}

/// Seconds the pointer rests on a control before its tooltip shows.
pub const TOOLTIP_DELAY_SECONDS: f32 = 0.35;
/// Grab radius in points on the sides of resizable windows and panels.
pub const RESIZE_GRAB_RADIUS_SIDE: f32 = 6.0;

/// Rest fill of a framed button on a `panel` surface: between `panel` and `hover`.
#[must_use]
pub const fn button_rest_fill(mode: ThemeMode) -> Color32 {
    match mode {
        // #2E2E33 almost disappears on `raised` and reads weakly on `panel` (1.13:1);
        // #313136 keeps 1.18:1 on panel and still 1.20:1 under hover.
        ThemeMode::Dark => Color32::from_rgb(0x31, 0x31, 0x36),
        ThemeMode::Light => Color32::from_rgb(0xEA, 0xEA, 0xEF),
    }
}

/// Rest fill of a framed button on a `raised` surface (dialogs, cards).
#[must_use]
pub const fn button_rest_fill_raised(mode: ThemeMode) -> Color32 {
    match mode {
        ThemeMode::Dark => Color32::from_rgb(0x38, 0x38, 0x3E),
        ThemeMode::Light => Color32::from_rgb(0xEA, 0xEA, 0xEF),
    }
}

/// Resting outline colour for unchecked check boxes, unselected radio buttons,
/// and unfocused text fields. Guarantees at least 3:1 contrast against `panel`,
/// `raised`, and `app` surfaces in both themes.
#[must_use]
pub const fn control_border(mode: ThemeMode) -> Color32 {
    match mode {
        ThemeMode::Dark => Color32::from_rgb(0x7E, 0x7E, 0x88),
        ThemeMode::Light => Color32::from_rgb(0x82, 0x82, 0x8A),
    }
}

/// Adjust widget visuals for content drawn on a `raised` surface (a dialog or card):
/// the button rest fill and the hover fill use the raised variants, so both stay visible.
pub fn raised_widget_visuals(visuals: &mut egui::Visuals) {
    let mode = if visuals.dark_mode {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    let p = Palette::for_mode(mode);
    visuals.widgets.inactive.weak_bg_fill = button_rest_fill_raised(mode);
    visuals.widgets.hovered.weak_bg_fill = p.hover_raised;
    visuals.widgets.hovered.bg_fill = p.hover_raised;
}

/// Build and apply the CourseCraft theme style onto an [`egui::Context`].
pub fn apply_style(ctx: &egui::Context, mode: ThemeMode) {
    install_fonts(ctx);

    let palette = Palette::for_mode(mode);
    let is_dark = mode == ThemeMode::Dark;

    // 2-3% tint of panel for zebra alternating rows
    let faint_bg_color = match mode {
        ThemeMode::Dark => Color32::from_rgb(0x2B, 0x2B, 0x2F),
        ThemeMode::Light => Color32::from_rgb(0xEE, 0xEE, 0xF0),
    };

    let visuals = egui::Visuals {
        dark_mode: is_dark,
        override_text_color: None,
        widgets: egui::style::Widgets {
            noninteractive: egui::style::WidgetVisuals {
                bg_fill: palette.panel,
                weak_bg_fill: palette.panel,
                bg_stroke: Stroke::new(1.0, palette.border),
                corner_radius: CornerRadius::same(RADIUS_MD as u8),
                fg_stroke: Stroke::new(1.0, palette.text_secondary),
                expansion: 0.0,
            },
            // Shared resting outline for unchecked check boxes, unselected radio
            // buttons, and unfocused text fields (>= 3:1 on panel, raised, and app).
            inactive: egui::style::WidgetVisuals {
                bg_fill: palette.input,
                weak_bg_fill: button_rest_fill(mode),
                bg_stroke: Stroke::new(1.0, control_border(mode)),
                corner_radius: CornerRadius::same(RADIUS_MD as u8),
                fg_stroke: Stroke::new(1.0, palette.text),
                expansion: 0.0,
            },
            hovered: egui::style::WidgetVisuals {
                bg_fill: palette.hover,
                weak_bg_fill: palette.hover,
                bg_stroke: Stroke::new(1.0, palette.border_strong),
                corner_radius: CornerRadius::same(RADIUS_MD as u8),
                fg_stroke: Stroke::new(1.5, palette.text),
                expansion: 0.0,
            },
            active: egui::style::WidgetVisuals {
                bg_fill: palette.pressed,
                weak_bg_fill: palette.pressed,
                bg_stroke: Stroke::new(1.0, palette.accent_text),
                corner_radius: CornerRadius::same(RADIUS_MD as u8),
                fg_stroke: Stroke::new(2.0, palette.text),
                expansion: 0.0,
            },
            open: egui::style::WidgetVisuals {
                bg_fill: palette.pressed,
                weak_bg_fill: palette.pressed,
                bg_stroke: Stroke::new(1.0, palette.border_strong),
                corner_radius: CornerRadius::same(RADIUS_MD as u8),
                fg_stroke: Stroke::new(1.0, palette.text),
                expansion: 0.0,
            },
        },
        selection: egui::style::Selection {
            bg_fill: palette.accent_subtle,
            stroke: Stroke::new(1.0, palette.accent_text),
        },
        hyperlink_color: palette.accent_text,
        faint_bg_color,
        extreme_bg_color: palette.input,
        code_bg_color: palette.input,
        warn_fg_color: palette.warning,
        error_fg_color: palette.danger,
        window_corner_radius: CornerRadius::same(RADIUS_XL as u8),
        window_shadow: dialog_shadow(mode),
        window_fill: palette.raised,
        window_stroke: Stroke::new(1.0, palette.border),
        window_highlight_topmost: false,
        menu_corner_radius: CornerRadius::same(RADIUS_LG as u8),
        panel_fill: palette.panel,
        popup_shadow: popover_shadow(mode),
        text_cursor: egui::style::TextCursorStyle {
            stroke: Stroke::new(2.0, palette.accent_text),
            ..Default::default()
        },
        weak_text_color: Some(palette.text_secondary),
        interact_cursor: Some(egui::CursorIcon::PointingHand),
        ..egui::Visuals::default()
    };

    let spacing = egui::Spacing {
        item_spacing: vec2(8.0, 6.0),
        button_padding: vec2(10.0, 5.0),
        interact_size: vec2(40.0, CONTROL_COMPACT),
        indent: 16.0,
        // Floating bars, but the handle stays faintly visible while idle: content
        // below the fold (a dialog's last rows, an inspector's last section) must
        // show that it scrolls (visual review 2026-12-13).
        scroll: egui::style::ScrollStyle {
            dormant_handle_opacity: 0.45,
            ..egui::style::ScrollStyle::floating()
        },
        window_margin: Margin::same(PANEL_MARGIN as i8),
        menu_margin: Margin::same(6),
        ..egui::Spacing::default()
    };

    let inter_regular = FontFamily::Name("ui".into());
    // Chrome uses medium and semibold; bold stays for slide text, where authors ask for it.
    let inter_medium = FontFamily::Name("ui-medium".into());
    let inter_semibold = FontFamily::Name("ui-semibold".into());

    let mut text_styles = BTreeMap::new();
    text_styles.insert(
        TextStyle::Heading,
        FontId::new(SIZE_HEADING, inter_semibold.clone()),
    );
    text_styles.insert(
        TextStyle::Body,
        FontId::new(SIZE_BODY, inter_regular.clone()),
    );
    text_styles.insert(
        TextStyle::Monospace,
        FontId::new(SIZE_MONO, FontFamily::Monospace),
    );
    text_styles.insert(TextStyle::Button, FontId::new(SIZE_BODY, inter_medium));
    text_styles.insert(
        TextStyle::Small,
        FontId::new(SIZE_SMALL, inter_regular.clone()),
    );
    text_styles.insert(
        TextStyle::Name("display".into()),
        FontId::new(SIZE_DISPLAY, inter_semibold.clone()),
    );
    text_styles.insert(
        TextStyle::Name("heading".into()),
        FontId::new(SIZE_HEADING, inter_semibold.clone()),
    );
    text_styles.insert(
        TextStyle::Name("title".into()),
        FontId::new(SIZE_TITLE, inter_semibold.clone()),
    );
    text_styles.insert(
        TextStyle::Name("caption".into()),
        FontId::new(SIZE_CAPTION, inter_semibold.clone()),
    );
    text_styles.insert(
        TextStyle::Name("small".into()),
        FontId::new(SIZE_SMALL, inter_regular),
    );
    text_styles.insert(
        TextStyle::Name("body_strong".into()),
        FontId::new(SIZE_BODY_STRONG, inter_semibold),
    );

    let ui_line_extra = crate::font::ui_line_height_extra(ctx);
    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.spacing = spacing.clone();
        style.spacing.extra_text_line_spacing = ui_line_extra;
        style.text_styles = text_styles.clone();
        style.animation_time = 0.12;
        style.interaction.tooltip_delay = TOOLTIP_DELAY_SECONDS;
        style.interaction.resize_grab_radius_side = RESIZE_GRAB_RADIUS_SIDE;
    });

    ctx.data_mut(|d| {
        d.insert_temp(Id::unique(PALETTE_ID), palette);
        d.insert_temp(Id::unique(THEME_MODE_ID), mode);
    });

    // Enable AccessKit role bounds so `ControlOutlinePlugin` can scope the 3:1
    // resting outline to check boxes, radio buttons, and text fields only, and
    // vertically centre single-line text field contents.
    ctx.enable_accesskit();
    let plugin_installed = ctx.data(|d| {
        d.get_temp::<bool>(Id::unique(CONTROL_OUTLINE_PLUGIN_ID))
            .unwrap_or(false)
    });
    if !plugin_installed {
        ctx.data_mut(|d| d.insert_temp(Id::unique(CONTROL_OUTLINE_PLUGIN_ID), true));
        ctx.add_plugin(ControlOutlinePlugin);
    }
}

// ----------------------------------------------------------------------------
// WCAG contrast ratio calculations
// ----------------------------------------------------------------------------

/// Calculate relative luminance for sRGB [`Color32`] according to WCAG 2.1 specs.
#[must_use]
pub fn relative_luminance(c: Color32) -> f32 {
    let to_linear = |v: u8| -> f32 {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    let r = to_linear(c.r());
    let g = to_linear(c.g());
    let b = to_linear(c.b());
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Compute WCAG 2.1 contrast ratio between two sRGB colours (range 1.0..=21.0).
#[must_use]
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let l1 = relative_luminance(a);
    let l2 = relative_luminance(b);
    let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (lighter + 0.05) / (darker + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_palette_matches_spec_hex_values() {
        let dark = Palette::dark();
        assert_eq!(dark.app, Color32::from_rgb(0x1C, 0x1C, 0x1E));
        assert_eq!(dark.canvas, Color32::from_rgb(0x16, 0x16, 0x18));
        assert_eq!(dark.panel, Color32::from_rgb(0x25, 0x25, 0x28));
        assert_eq!(dark.raised, Color32::from_rgb(0x2F, 0x2F, 0x33));
        assert_eq!(dark.input, Color32::from_rgb(0x1E, 0x1E, 0x21));
        assert_eq!(dark.hover, Color32::from_rgb(0x3A, 0x3A, 0x40));
        assert_eq!(dark.hover_raised, Color32::from_rgb(0x42, 0x42, 0x4A));
        assert_eq!(dark.pressed, Color32::from_rgb(0x46, 0x46, 0x4E));
        assert_eq!(dark.border, Color32::from_rgb(0x36, 0x36, 0x3A));
        assert_eq!(dark.border_strong, Color32::from_rgb(0x48, 0x48, 0x4E));
        assert_eq!(dark.text, Color32::from_rgb(0xF2, 0xF2, 0xF5));
        assert_eq!(dark.text_secondary, Color32::from_rgb(0xB4, 0xB4, 0xBC));
        assert_eq!(dark.text_tertiary, Color32::from_rgb(0x98, 0x98, 0xA0));
        assert_eq!(dark.text_disabled, Color32::from_rgb(0x55, 0x55, 0x5B));
        assert_eq!(dark.accent, Color32::from_rgb(0x0B, 0x7F, 0x72));
        assert_eq!(dark.accent_hover, Color32::from_rgb(0x08, 0x6A, 0x5F));
        assert_eq!(dark.accent_pressed, Color32::from_rgb(0x06, 0x55, 0x4C));
        assert_eq!(dark.accent_text, Color32::from_rgb(0x3C, 0xCF, 0xBC));
        assert_eq!(dark.accent_subtle, Color32::from_rgb(0x16, 0x3C, 0x38));
        assert_eq!(dark.success, Color32::from_rgb(0x30, 0xD1, 0x58));
        assert_eq!(dark.warning, Color32::from_rgb(0xFF, 0xD6, 0x0A));
        assert_eq!(dark.adjust_handle, Color32::from_rgb(0xFF, 0xD6, 0x0A));
        assert_eq!(dark.danger, Color32::from_rgb(0xFF, 0x98, 0x92));
    }

    #[test]
    fn light_palette_matches_spec_hex_values() {
        let light = Palette::light();
        assert_eq!(light.app, Color32::from_rgb(0xEC, 0xEC, 0xEE));
        assert_eq!(light.canvas, Color32::from_rgb(0xE3, 0xE3, 0xE6));
        assert_eq!(light.panel, Color32::from_rgb(0xF6, 0xF6, 0xF7));
        assert_eq!(light.raised, Color32::from_rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(light.input, Color32::from_rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(light.hover, Color32::from_rgb(0xDC, 0xDC, 0xE3));
        assert_eq!(light.hover_raised, Color32::from_rgb(0xDC, 0xDC, 0xE3));
        assert_eq!(light.pressed, Color32::from_rgb(0xCA, 0xCA, 0xD4));
        assert_eq!(light.border, Color32::from_rgb(0xE1, 0xE1, 0xE4));
        assert_eq!(light.border_strong, Color32::from_rgb(0xC9, 0xC9, 0xCE));
        assert_eq!(light.text, Color32::from_rgb(0x1D, 0x1D, 0x1F));
        assert_eq!(light.text_secondary, Color32::from_rgb(0x52, 0x52, 0x5A));
        assert_eq!(light.text_tertiary, Color32::from_rgb(0x6E, 0x6E, 0x75));
        assert_eq!(light.text_disabled, Color32::from_rgb(0xB4, 0xB4, 0xBA));
        assert_eq!(light.accent, Color32::from_rgb(0x0B, 0x7F, 0x72));
        assert_eq!(light.accent_hover, Color32::from_rgb(0x08, 0x6A, 0x5F));
        assert_eq!(light.accent_pressed, Color32::from_rgb(0x06, 0x55, 0x4C));
        assert_eq!(light.accent_text, Color32::from_rgb(0x08, 0x69, 0x5F));
        assert_eq!(light.accent_subtle, Color32::from_rgb(0xD4, 0xF0, 0xEC));
        assert_eq!(light.success, Color32::from_rgb(0x1F, 0x9D, 0x44));
        assert_eq!(light.warning, Color32::from_rgb(0x85, 0x4F, 0x00));
        assert_eq!(light.adjust_handle, Color32::from_rgb(0x99, 0x5B, 0x00));
        assert_eq!(light.danger, Color32::from_rgb(0xAD, 0x00, 0x12));
    }

    #[test]
    fn wcag_contrast_requirements_dark_and_light() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let p = Palette::for_mode(mode);
            for surface in [p.panel, p.raised, p.app] {
                let text_cr = contrast_ratio(p.text, surface);
                assert!(
                    text_cr >= 4.5,
                    "text on surface failed AA: {text_cr:.2} (mode: {mode:?})"
                );

                let sec_cr = contrast_ratio(p.text_secondary, surface);
                assert!(
                    sec_cr >= 4.5,
                    "text_secondary on surface failed AA: {sec_cr:.2} (mode: {mode:?})"
                );
            }

            let tert_panel_cr = contrast_ratio(p.text_tertiary, p.panel);
            assert!(
                tert_panel_cr >= 4.5,
                "text_tertiary on panel failed AA: {tert_panel_cr:.2} (mode: {mode:?})"
            );

            let white_accent_cr = contrast_ratio(Color32::WHITE, p.accent);
            assert!(
                white_accent_cr >= 4.5,
                "white on accent failed AA: {white_accent_cr:.2} (mode: {mode:?})"
            );

            let accent_text_panel_cr = contrast_ratio(p.accent_text, p.panel);
            assert!(
                accent_text_panel_cr >= 4.5,
                "accent_text on panel failed AA: {accent_text_panel_cr:.2} (mode: {mode:?})"
            );

            let white_accent_hover_cr = contrast_ratio(Color32::WHITE, p.accent_hover);
            assert!(
                white_accent_hover_cr >= 4.5,
                "white on accent_hover failed AA: {white_accent_hover_cr:.2} (mode: {mode:?})"
            );
            let white_accent_pressed_cr = contrast_ratio(Color32::WHITE, p.accent_pressed);
            assert!(
                white_accent_pressed_cr >= 4.5,
                "white on accent_pressed failed AA: {white_accent_pressed_cr:.2} (mode: {mode:?})"
            );

            for (surface_name, surface) in [
                ("hover", p.hover),
                ("hover_raised", p.hover_raised),
                ("pressed", p.pressed),
            ] {
                let sec_cr = contrast_ratio(p.text_secondary, surface);
                assert!(
                    sec_cr >= 4.5,
                    "text_secondary on {surface_name} failed AA: {sec_cr:.2} (mode: {mode:?})"
                );
            }

            for (surface_name, surface) in [
                ("panel", p.panel),
                ("raised", p.raised),
                ("hover", p.hover),
                ("hover_raised", p.hover_raised),
                ("pressed", p.pressed),
            ] {
                let danger_cr = contrast_ratio(p.danger, surface);
                assert!(
                    danger_cr >= 4.5,
                    "danger on {surface_name} failed AA: {danger_cr:.2} (mode: {mode:?})"
                );
            }
        }
    }

    #[test]
    fn interaction_states_are_visible_and_monotonic() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let p = Palette::for_mode(mode);
            let hover_panel = contrast_ratio(p.hover, p.panel);
            assert!(
                hover_panel >= 1.25,
                "hover vs panel {hover_panel:.3} < 1.25 ({mode:?})"
            );
            let hover_raised = contrast_ratio(p.hover_raised, p.raised);
            assert!(
                hover_raised >= 1.30,
                "hover_raised vs raised {hover_raised:.3} < 1.30 ({mode:?})"
            );
            let pressed_hover = contrast_ratio(p.pressed, p.hover);
            assert!(
                pressed_hover >= 1.15,
                "pressed vs hover {pressed_hover:.3} < 1.15 ({mode:?})"
            );

            // Buttons: rest is visible on its surface, and rest < hover < pressed in
            // distance from that surface.
            for (surface, rest, hover) in [
                (p.panel, button_rest_fill(mode), p.hover),
                (p.raised, button_rest_fill_raised(mode), p.hover_raised),
            ] {
                let rest_cr = contrast_ratio(rest, surface);
                let hover_cr = contrast_ratio(hover, surface);
                let pressed_cr = contrast_ratio(p.pressed, surface);
                assert!(
                    rest_cr >= 1.10,
                    "button rest vs surface {rest_cr:.3} < 1.10 ({mode:?})"
                );
                assert!(
                    rest_cr < hover_cr && hover_cr < pressed_cr,
                    "button states not monotonic: {rest_cr:.3} / {hover_cr:.3} / {pressed_cr:.3} ({mode:?})"
                );
            }
        }
    }

    #[test]
    fn apply_style_sets_button_states_cursor_and_timing() {
        let ctx = egui::Context::default();
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            apply_style(&ctx, mode);
            let p = Palette::for_mode(mode);
            let theme = if mode == ThemeMode::Dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            };
            let style = ctx.style_of(theme);
            let w = &style.visuals.widgets;
            assert_eq!(w.inactive.weak_bg_fill, button_rest_fill(mode));
            assert_eq!(w.hovered.weak_bg_fill, p.hover);
            assert_eq!(w.hovered.bg_stroke, Stroke::new(1.0, p.border_strong));
            assert_eq!(w.active.weak_bg_fill, p.pressed);
            assert_eq!(w.active.bg_stroke, Stroke::new(1.0, p.accent_text));
            assert_eq!(
                style.visuals.interact_cursor,
                Some(egui::CursorIcon::PointingHand)
            );
            assert!((style.interaction.tooltip_delay - TOOLTIP_DELAY_SECONDS).abs() < f32::EPSILON);
            assert!(
                (style.interaction.resize_grab_radius_side - RESIZE_GRAB_RADIUS_SIDE).abs()
                    < f32::EPSILON
            );

            let mut raised = style.visuals.clone();
            raised_widget_visuals(&mut raised);
            assert_eq!(
                raised.widgets.inactive.weak_bg_fill,
                button_rest_fill_raised(mode)
            );
            assert_eq!(raised.widgets.hovered.weak_bg_fill, p.hover_raised);
        }
    }

    #[test]
    fn apply_style_and_palette_roundtrip() {
        let ctx = egui::Context::default();
        apply_style(&ctx, ThemeMode::Dark);
        assert_eq!(palette(&ctx), Palette::dark());
        assert_eq!(theme_mode(&ctx), ThemeMode::Dark);

        let style = ctx.style_of(egui::Theme::Dark);
        assert_eq!(style.visuals.panel_fill, Palette::dark().panel);
        assert_eq!(
            style.visuals.selection.bg_fill,
            Palette::dark().accent_subtle
        );

        apply_style(&ctx, ThemeMode::Light);
        assert_eq!(palette(&ctx), Palette::light());
        assert_eq!(theme_mode(&ctx), ThemeMode::Light);

        let style = ctx.style_of(egui::Theme::Light);
        assert_eq!(style.visuals.panel_fill, Palette::light().panel);
        assert_eq!(
            style.visuals.selection.bg_fill,
            Palette::light().accent_subtle
        );
    }

    #[test]
    fn m111_f5_control_borders_contrast_light_and_dark() {
        let ctx = egui::Context::default();
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            apply_style(&ctx, mode);
            let p = Palette::for_mode(mode);
            let theme = if mode == ThemeMode::Dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            };
            let style = ctx.style_of(theme);
            let stroke = style.visuals.widgets.inactive.bg_stroke;
            assert!(
                (stroke.width - 1.0).abs() < 0.01,
                "{mode:?}: inactive control border width should be 1.0, got {}",
                stroke.width
            );
            for (surface_name, surface) in
                [("panel", p.panel), ("raised", p.raised), ("app", p.app)]
            {
                let cr = contrast_ratio(stroke.color, surface);
                assert!(
                    cr >= 3.0,
                    "{mode:?}: inactive control border {:?} vs {surface_name} {:?} contrast {cr:.2} < 3.0",
                    stroke.color,
                    surface
                );
            }
            let mut raised = style.visuals.clone();
            raised_widget_visuals(&mut raised);
            let raised_cr = contrast_ratio(raised.widgets.inactive.bg_stroke.color, p.raised);
            assert!(
                raised_cr >= 3.0,
                "{mode:?}: raised inactive control border contrast {raised_cr:.2} < 3.0"
            );
        }
    }

    fn collect_shapes_recursive<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a egui::Shape>) {
        match shape {
            egui::Shape::Vec(v) => {
                for s in v {
                    collect_shapes_recursive(s, out);
                }
            }
            other => out.push(other),
        }
    }

    #[test]
    fn m111_f6_outline_only_on_checkbox_radio_and_text_fields() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(1.0);
            apply_style(&ctx, mode);
            let p = Palette::for_mode(mode);
            let border = control_border(mode);
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(480.0, 520.0),
                )),
                ..Default::default()
            };
            let mut single = "Welcome".to_owned();
            let mut multi = "Line 1\nLine 2".to_owned();
            let mut cb = false;
            let mut rb = 1;
            let mut tab = 0;
            let mut num = 5.0_f64;
            let mut out = egui::FullOutput::default();
            for _ in 0..3 {
                out.textures_delta.clear();
                out = ctx.run_ui(raw.clone(), |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        let _ = ui.checkbox(&mut cb, "Unchecked");
                        let _ = ui.radio_value(&mut rb, 0, "Unselected");
                        let _ = ui.add_sized(
                            [160.0, CONTROL_COMPACT],
                            egui::TextEdit::singleline(&mut single),
                        );
                        let _ = ui.add(egui::TextEdit::multiline(&mut multi).desired_rows(3));
                        let _ = ui.button("Plain button");
                        let _ = ui.selectable_value(&mut tab, 0, "Selected tab");
                        let _ = ui.add(egui::DragValue::new(&mut num));
                        egui::ComboBox::from_id_salt("combo")
                            .selected_text("Choice")
                            .show_ui(ui, |_| {});
                        // Deliberate border must stay untouched.
                        egui::Frame::new()
                            .fill(p.raised)
                            .stroke(Stroke::new(1.0, p.border_strong))
                            .inner_margin(Margin::same(6))
                            .show(ui, |ui| {
                                ui.label("Card");
                            });
                        // Hostile non-finite button inside a transparent fill.
                        let _ = ui.add(egui::Button::new("Transparent").fill(Color32::TRANSPARENT));
                    });
                });
            }
            out.textures_delta.clear();

            let mut shapes = Vec::new();
            for cs in &out.shapes {
                collect_shapes_recursive(&cs.shape, &mut shapes);
            }
            let update = out
                .platform_output
                .accesskit_update
                .as_ref()
                .expect("accesskit update");
            let mut cb_rects = Vec::new();
            let mut rb_rects = Vec::new();
            let mut ti_rects = Vec::new();
            let mut other_rects = Vec::new();
            for (_, n) in &update.nodes {
                let Some(r) = n.bounds() else { continue };
                let rect = rect_from_accesskit(r);
                match n.role() {
                    egui::Role::CheckBox => cb_rects.push(rect),
                    egui::Role::RadioButton => rb_rects.push(rect),
                    egui::Role::TextInput
                    | egui::Role::MultilineTextInput
                    | egui::Role::PasswordInput => ti_rects.push(rect),
                    egui::Role::Button
                    | egui::Role::ComboBox
                    | egui::Role::SpinButton
                    | egui::Role::Tab => other_rects.push((n.role(), rect)),
                    _ => {}
                }
            }
            assert_eq!(cb_rects.len(), 1);
            assert_eq!(rb_rects.len(), 1);
            assert_eq!(ti_rects.len(), 2);

            // Check box must have >= 3:1 outline.
            let has_cb_outline = shapes.iter().any(|s| match s {
                egui::Shape::Rect(r) => {
                    rect_is_checkbox_box(r, 14.0, &cb_rects)
                        && is_resting_control_stroke(r.stroke, border)
                        && contrast_ratio(r.stroke.color, p.panel) >= 3.0
                }
                _ => false,
            });
            assert!(has_cb_outline, "{mode:?}: checkbox missing 3:1 outline");

            // Radio button must have >= 3:1 outline.
            let has_rb_outline = shapes.iter().any(|s| match s {
                egui::Shape::Circle(c) => {
                    circle_is_radio_button(c, 14.0, &rb_rects)
                        && is_resting_control_stroke(c.stroke, border)
                        && contrast_ratio(c.stroke.color, p.panel) >= 3.0
                }
                _ => false,
            });
            assert!(has_rb_outline, "{mode:?}: radio button missing 3:1 outline");

            // Both single-line and multi-line text fields must have >= 3:1 outline.
            for ti in &ti_rects {
                let has_ti_outline = shapes.iter().any(|s| match s {
                    egui::Shape::Rect(r) => {
                        rects_close(r.rect, *ti, 2.0)
                            && is_resting_control_stroke(r.stroke, border)
                            && contrast_ratio(r.stroke.color, p.panel) >= 3.0
                    }
                    _ => false,
                });
                assert!(
                    has_ti_outline,
                    "{mode:?}: text input {ti:?} missing 3:1 outline"
                );
            }

            // No button, tab, combo, or spin button may have `control_border`.
            for (role, rect) in &other_rects {
                let leaked = shapes.iter().any(|s| match s {
                    egui::Shape::Rect(r) => {
                        is_resting_control_stroke(r.stroke, border)
                            && rects_close(r.rect, *rect, 2.0)
                    }
                    _ => false,
                });
                assert!(
                    !leaked,
                    "{mode:?}: {role:?} at {rect:?} must not have control_border"
                );
            }

            // Deliberate border_strong card stays intact.
            let has_card_border = shapes.iter().any(|s| match s {
                egui::Shape::Rect(r) => {
                    r.fill == p.raised && r.stroke == Stroke::new(1.0, p.border_strong)
                }
                _ => false,
            });
            assert!(
                has_card_border,
                "{mode:?}: deliberate border_strong was stripped"
            );

            // Single-line field "Welcome" stays 26 px high and is centred vertically within 1 px.
            let welcome_ti = ti_rects
                .iter()
                .find(|r| (r.height() - CONTROL_COMPACT).abs() < 0.5)
                .expect("singleline field");
            let welcome_text = shapes
                .iter()
                .find_map(|s| match s {
                    egui::Shape::Text(t) if t.galley.job.text == "Welcome" => Some(t),
                    _ => None,
                })
                .expect("Welcome text shape");
            let gr = welcome_text
                .galley
                .rect
                .translate(welcome_text.pos.to_vec2());
            assert!(
                (gr.center().y - welcome_ti.center().y).abs() <= 1.0,
                "{mode:?}: Welcome galley cy {:.2} != field cy {:.2}",
                gr.center().y,
                welcome_ti.center().y
            );
        }
    }
}
