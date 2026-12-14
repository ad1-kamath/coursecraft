//! Headless, WASM-safe unwrapped text measurement using `skrifa`.
//!
//! Provides the single workspace copy of the four bundled Inter faces and
//! pure-Rust text measurement for point-text auto-fitting in `coursecraft-engine`.
//! All numeric inputs are treated as hostile: non-finite values are sanitized
//! and outputs are clamped to finite bounds.

use skrifa::MetadataProvider as _;
use skrifa::prelude::{GlyphId, LocationRef, Size};
use skrifa::raw::TableProvider as _;
use skrifa::raw::tables::gsub::{SingleSubst, SubstitutionSubtables};
use skrifa::raw::types::{GlyphId16, Tag};

/// Bundled Inter Regular font bytes (single copy shared across the workspace).
pub const INTER_REGULAR: &[u8] = include_bytes!("../fonts/Inter-Regular.ttf");
/// Bundled Inter Bold font bytes (single copy shared across the workspace).
pub const INTER_BOLD: &[u8] = include_bytes!("../fonts/Inter-Bold.ttf");
/// Bundled Inter Italic font bytes (single copy shared across the workspace).
pub const INTER_ITALIC: &[u8] = include_bytes!("../fonts/Inter-Italic.ttf");
/// Bundled Inter Bold Italic font bytes (single copy shared across the workspace).
pub const INTER_BOLD_ITALIC: &[u8] = include_bytes!("../fonts/Inter-BoldItalic.ttf");

/// Bundled symbol fallback (a subset of DejaVu Sans, renamed as its licence requires).
///
/// It draws the common UI symbols Inter lacks, such as the check, cross and star marks.
pub const SYMBOLS_FALLBACK: &[u8] = include_bytes!("../fonts/SymbolsFallback.ttf");

/// Bundled Unicode symbol font: a subset of Noto Sans Symbols 2 (SIL OFL 1.1) holding exactly
/// the characters the bullet symbol tables map. It draws bullet symbols the same way in the
/// editor, the desktop player and the web player.
pub const SYMBOLS_UNICODE: &[u8] = include_bytes!("../fonts/SymbolsUnicode.ttf");

/// True when the bundled Unicode symbol font has a glyph for `ch`.
#[must_use]
pub fn symbols_unicode_can_draw(ch: char) -> bool {
    skrifa::FontRef::new(SYMBOLS_UNICODE)
        .ok()
        .and_then(|font| font.charmap().map(ch))
        .is_some_and(|gid| gid != GlyphId::NOTDEF)
}

/// Return `true` when a bundled font (Inter Regular or a symbol font) has a glyph for `ch`.
///
/// Whitespace and control characters count as drawable because they need no glyph.
#[must_use]
pub fn bundled_fonts_can_draw(ch: char) -> bool {
    if ch.is_whitespace() || ch.is_control() {
        return true;
    }
    [INTER_REGULAR, SYMBOLS_FALLBACK, SYMBOLS_UNICODE]
        .iter()
        .any(|bytes| {
            skrifa::FontRef::new(bytes)
                .ok()
                .and_then(|font| font.charmap().map(ch))
                .is_some_and(|gid| gid != GlyphId::NOTDEF)
        })
}

/// Horizontal padding added on each side of a point-text box (8.0 px total).
pub const POINT_TEXT_PAD_X: f32 = 4.0;
/// Vertical padding added on each side of a point-text box (4.0 px total).
pub const POINT_TEXT_PAD_Y: f32 = 2.0;
/// Minimum width of a fitted point-text box in slide pixels.
pub const POINT_TEXT_MIN_W: f32 = 20.0;
/// Maximum permitted width or height returned by measurement and box fitting.
pub const POINT_TEXT_MAX_DIM: f32 = 10_000.0;

const DEFAULT_FONT_SIZE: f32 = 20.0;
const MIN_FONT_SIZE: f32 = 1.0;
const MAX_FONT_SIZE: f32 = 400.0;
const MIN_LINE_SPACING: f32 = 0.8;
const MAX_LINE_SPACING: f32 = 3.0;
const MIN_LETTER_SPACING: f32 = -20.0;
const MAX_LETTER_SPACING: f32 = 50.0;
const MAX_PARAGRAPH_SPACE: f32 = 400.0;
const MAX_LIST_INDENT: f32 = 2000.0;
const MIN_SCRIPT_SCALE: f32 = 0.1;
const MAX_SCRIPT_SCALE: f32 = 2.0;
const MAX_RUNS: usize = 2_000;
const MAX_CHARS: usize = 100_000;
/// Fallback line-height multiplier if font metrics cannot be read.
const FALLBACK_LINE_HEIGHT_RATIO: f32 = 1.25;

/// Small-caps capability and height ratio of a font face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmallCapsInfo {
    /// True when the font's GSUB table advertises an `smcp` feature.
    pub has_smcp: bool,
    /// Height ratio `sx_height / s_cap_height` clamped to `0.60..=0.85` (fallback `0.75`).
    pub scale: f32,
}

const DEFAULT_SMALL_CAPS_SCALE: f32 = 0.75;
const MIN_SMALL_CAPS_SCALE: f32 = 0.60;
const MAX_SMALL_CAPS_SCALE: f32 = 0.85;
const DEFAULT_TAB_INTERVAL: f32 = 48.0;
const MIN_TAB_INTERVAL: f32 = 1.0;
const MAX_TAB_INTERVAL: f32 = 2000.0;
const MAX_TAB_POS: f32 = 10_000.0;
const MAX_COLUMNS: u8 = 3;
const MAX_COLUMN_GAP: f32 = 500.0;

/// Inspect a font's GSUB `smcp` feature and OS/2 x-height/cap-height ratio.
#[must_use]
pub fn font_small_caps_info(bytes: &[u8]) -> SmallCapsInfo {
    let Ok(font) = skrifa::FontRef::new(bytes) else {
        return SmallCapsInfo {
            has_smcp: false,
            scale: DEFAULT_SMALL_CAPS_SCALE,
        };
    };
    let has_smcp = font
        .gsub()
        .ok()
        .and_then(|gsub| gsub.feature_list().ok())
        .is_some_and(|fl| {
            fl.feature_records()
                .iter()
                .any(|rec| rec.feature_tag() == Tag::new(b"smcp"))
        });
    let scale = font
        .os2()
        .ok()
        .and_then(|os2| {
            let x_h = os2.sx_height()?;
            let cap_h = os2.s_cap_height()?;
            if x_h > 0 && cap_h > 0 {
                let ratio = f32::from(x_h) / f32::from(cap_h);
                ratio
                    .is_finite()
                    .then(|| ratio.clamp(MIN_SMALL_CAPS_SCALE, MAX_SMALL_CAPS_SCALE))
            } else {
                None
            }
        })
        .unwrap_or(DEFAULT_SMALL_CAPS_SCALE);
    SmallCapsInfo { has_smcp, scale }
}

/// If `bytes` has a GSUB `smcp` single-substitution lookup mapping `ch` to a
/// small-caps glyph that also has a Unicode codepoint in `cmap`, return that
/// codepoint; otherwise return `None`.
#[must_use]
pub fn smcp_encoded_char(bytes: &[u8], ch: char) -> Option<char> {
    let font = skrifa::FontRef::new(bytes).ok()?;
    let charmap = font.charmap();
    let gid = charmap.map(ch)?;
    if gid == GlyphId::NOTDEF {
        return None;
    }
    let gid16 = u16::try_from(gid.to_u32()).ok().map(GlyphId16::new)?;

    let gsub = font.gsub().ok()?;
    let feature_list = gsub.feature_list().ok()?;
    let lookup_list = gsub.lookup_list().ok()?;
    let lookups = lookup_list.lookups();

    let mut target_gid: Option<GlyphId16> = None;
    for rec in feature_list.feature_records() {
        if rec.feature_tag() != Tag::new(b"smcp") {
            continue;
        }
        let Ok(feature) = rec.feature(feature_list.offset_data()) else {
            continue;
        };
        for lookup_idx in feature.lookup_list_indices() {
            let Ok(lookup) = lookups.get(usize::from(lookup_idx.get())) else {
                continue;
            };
            let Ok(SubstitutionSubtables::Single(subtables)) = lookup.subtables() else {
                continue;
            };
            for sub in subtables.iter().flatten() {
                match sub {
                    SingleSubst::Format1(f1) => {
                        if f1.coverage().ok().and_then(|c| c.get(gid16)).is_some() {
                            let shifted =
                                i32::from(gid16.to_u16()) + i32::from(f1.delta_glyph_id());
                            if let Ok(u) = u16::try_from(shifted.rem_euclid(65536)) {
                                target_gid = Some(GlyphId16::new(u));
                                break;
                            }
                        }
                    }
                    SingleSubst::Format2(f2) => {
                        if let Some(cov_idx) = f2.coverage().ok().and_then(|c| c.get(gid16))
                            && let Some(sub_gid) =
                                f2.substitute_glyph_ids().get(usize::from(cov_idx))
                        {
                            target_gid = Some(sub_gid.get());
                            break;
                        }
                    }
                }
            }
            if target_gid.is_some() {
                break;
            }
        }
        if target_gid.is_some() {
            break;
        }
    }

    let target = GlyphId::from(target_gid?);
    if target == GlyphId::NOTDEF || target == gid {
        return None;
    }
    charmap
        .mappings()
        .find(|&(_, mapped_gid)| mapped_gid == target)
        .and_then(|(cp, _)| char::from_u32(cp))
}

/// Display-only capitalization mode for headless measurement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeasuredCaps {
    #[default]
    None,
    AllCaps,
    SmallCaps,
}

/// One styled text run to measure without wrapping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasuredRun<'a> {
    /// Text content of this run (may contain `\n` paragraph breaks).
    pub text: &'a str,
    /// Font size in slide pixels before `script_scale`.
    pub size: f32,
    /// Whether the bold face is active.
    pub bold: bool,
    /// Whether the italic face is active.
    pub italic: bool,
    /// Extra horizontal spacing added per glyph in slide pixels.
    pub letter_spacing: f32,
    /// Baseline scale factor (`1.0` for normal, `0.65` for superscript/subscript).
    pub script_scale: f32,
    /// Display-only capitalization mode.
    pub caps: MeasuredCaps,
}

impl Default for MeasuredRun<'_> {
    fn default() -> Self {
        Self {
            text: "",
            size: DEFAULT_FONT_SIZE,
            bold: false,
            italic: false,
            letter_spacing: 0.0,
            script_scale: 1.0,
            caps: MeasuredCaps::None,
        }
    }
}

/// Per-paragraph layout metrics used during unwrapped measurement.
#[derive(Clone, Debug, PartialEq)]
pub struct ParagraphMetrics {
    /// Line-height multiplier (`1.0` by default).
    pub line_spacing: f32,
    /// Exact line height in slide pixels, in place of the multiplier.
    pub exact_line: Option<f32>,
    /// Minimum line height in slide pixels, in place of the multiplier.
    pub min_line: Option<f32>,
    /// Vertical space added before this paragraph in slide pixels.
    pub space_before: f32,
    /// Vertical space added after this paragraph in slide pixels.
    pub space_after: f32,
    /// Leading horizontal indent (list marker + nesting) in slide pixels.
    pub list_indent: f32,
    /// Sorted explicit tab stop positions in slide pixels from the left inset.
    pub tab_stops: Vec<f32>,
    /// Default tab stop interval in slide pixels (`48.0` by default).
    pub default_tab_stop: f32,
}

impl Default for ParagraphMetrics {
    fn default() -> Self {
        Self {
            line_spacing: 1.0,
            exact_line: None,
            min_line: None,
            space_before: 0.0,
            space_after: 0.0,
            list_indent: 0.0,
            tab_stops: Vec::new(),
            default_tab_stop: DEFAULT_TAB_INTERVAL,
        }
    }
}

impl ParagraphMetrics {
    /// The height of a line whose single height is `row_h`.
    fn line(&self, row_h: f32) -> f32 {
        let fixed = |v: Option<f32>| {
            v.filter(|v| v.is_finite())
                .map(|v| v.clamp(1.0, MAX_LINE_HEIGHT))
        };
        if let Some(exact) = fixed(self.exact_line) {
            return exact;
        }
        let multiple = row_h * sanitize(self.line_spacing, 1.0, MIN_LINE_SPACING, MAX_LINE_SPACING);
        fixed(self.min_line).map_or(multiple, |min| min.max(row_h))
    }
}

/// Largest exact or minimum line height, in slide pixels.
const MAX_LINE_HEIGHT: f32 = 400.0;

/// Optional inner text box insets in slide pixels (`left`, `top`, `right`, `bottom`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextBoxInsets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl TextBoxInsets {
    /// Zero insets on all sides.
    pub const ZERO: Self = Self {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };
}

fn sanitize(value: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback.clamp(min, max)
    }
}

fn font_bytes_for_style(bold: bool, italic: bool) -> &'static [u8] {
    match (bold, italic) {
        (false, false) => INTER_REGULAR,
        (true, false) => INTER_BOLD,
        (false, true) => INTER_ITALIC,
        (true, true) => INTER_BOLD_ITALIC,
    }
}

fn is_wide_fallback_char(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x1100..=0x115F
            | 0x2190..=0x21FF
            | 0x2300..=0x23FF
            | 0x25A0..=0x27BF
            | 0x2900..=0x2BFF
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F000..=0x1FAFF
    )
}

fn fallback_advance(ch: char, scaled_size: f32) -> f32 {
    if is_wide_fallback_char(ch) {
        scaled_size * 1.05
    } else {
        scaled_size * 0.65
    }
}

fn font_row_height(font: Option<&skrifa::FontRef<'_>>, scaled_size: f32) -> f32 {
    let Some(font) = font else {
        return scaled_size * FALLBACK_LINE_HEIGHT_RATIO;
    };
    let metrics = font.metrics(Size::new(scaled_size), LocationRef::default());
    let raw = metrics.ascent - metrics.descent + metrics.leading;
    if raw.is_finite() && raw > 0.0 {
        raw.max(scaled_size)
    } else {
        scaled_size * FALLBACK_LINE_HEIGHT_RATIO
    }
}

fn glyph_advance(font: Option<&skrifa::FontRef<'_>>, ch: char, scaled_size: f32) -> f32 {
    let Some(font) = font else {
        return fallback_advance(ch, scaled_size);
    };
    let size = Size::new(scaled_size);
    let gm = font.glyph_metrics(size, LocationRef::default());
    match font.charmap().map(ch) {
        Some(gid) if gid != GlyphId::NOTDEF => gm
            .advance_width(gid)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or_else(|| fallback_advance(ch, scaled_size)),
        _ => fallback_advance(ch, scaled_size),
    }
}

fn next_tab_x(abs_x: f32, pm: &ParagraphMetrics) -> f32 {
    let x = if abs_x.is_finite() {
        abs_x.max(0.0)
    } else {
        0.0
    };
    let mut best: Option<f32> = None;
    for &stop in &pm.tab_stops {
        if stop.is_finite() {
            let clamped = stop.clamp(0.0, MAX_TAB_POS);
            if clamped > x + 0.01 && best.is_none_or(|b| clamped < b) {
                best = Some(clamped);
            }
        }
    }
    if let Some(stop) = best {
        return stop;
    }
    let interval = sanitize(
        pm.default_tab_stop,
        DEFAULT_TAB_INTERVAL,
        MIN_TAB_INTERVAL,
        MAX_TAB_INTERVAL,
    );
    let next_idx = (x / interval).floor() + 1.0;
    (next_idx * interval).min(POINT_TEXT_MAX_DIM)
}

fn measure_char_caps(
    font: Option<&skrifa::FontRef<'_>>,
    ch: char,
    scaled_size: f32,
    caps: MeasuredCaps,
    smcp_scale: f32,
) -> (f32, usize) {
    match caps {
        MeasuredCaps::None => (glyph_advance(font, ch, scaled_size), 1),
        MeasuredCaps::AllCaps => {
            let mut w = 0.0_f32;
            let mut n = 0_usize;
            for uc in ch.to_uppercase() {
                w += glyph_advance(font, uc, scaled_size);
                n = n.saturating_add(1);
            }
            (w, n.max(1))
        }
        MeasuredCaps::SmallCaps => {
            if ch.is_lowercase() {
                let sc_size = (scaled_size * smcp_scale).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
                let mut w = 0.0_f32;
                let mut n = 0_usize;
                for uc in ch.to_uppercase() {
                    w += glyph_advance(font, uc, sc_size);
                    n = n.saturating_add(1);
                }
                (w, n.max(1))
            } else {
                (glyph_advance(font, ch, scaled_size), 1)
            }
        }
    }
}

struct SegmentStyle<'a> {
    font: Option<&'a skrifa::FontRef<'a>>,
    scaled_size: f32,
    letter_spacing: f32,
    caps: MeasuredCaps,
    smcp_scale: f32,
}

fn measure_segment(
    segment: &str,
    style: &SegmentStyle<'_>,
    pm: &ParagraphMetrics,
    start_x: f32,
    remaining_chars: &mut usize,
) -> (f32, bool) {
    let mut cur_x = start_x;
    let mut has_content = false;

    for ch in segment.chars() {
        if *remaining_chars == 0 {
            break;
        }
        *remaining_chars -= 1;
        if ch == '\r' {
            continue;
        }
        has_content = true;
        if ch == '\t' {
            cur_x = next_tab_x(cur_x, pm).min(POINT_TEXT_MAX_DIM);
            continue;
        }

        let (adv, glyph_count) = measure_char_caps(
            style.font,
            ch,
            style.scaled_size,
            style.caps,
            style.smcp_scale,
        );
        let extra = if style.letter_spacing != 0.0 {
            style.letter_spacing * (glyph_count as f32)
        } else {
            0.0
        };
        let step = (adv + extra).max(0.0);
        cur_x = (cur_x + step).min(POINT_TEXT_MAX_DIM);
    }

    ((cur_x - start_x).max(0.0), has_content)
}

struct ParagraphAccum {
    width: f32,
    row_height: f32,
    has_content: bool,
}

impl ParagraphAccum {
    fn new() -> Self {
        Self {
            width: 0.0,
            row_height: 0.0,
            has_content: false,
        }
    }

    fn finish(
        &mut self,
        pm: &ParagraphMetrics,
        default_row_h: f32,
        max_w: &mut f32,
        total_h: &mut f32,
    ) {
        let space_before = sanitize(pm.space_before, 0.0, 0.0, MAX_PARAGRAPH_SPACE);
        let space_after = sanitize(pm.space_after, 0.0, 0.0, MAX_PARAGRAPH_SPACE);
        let list_indent = sanitize(pm.list_indent, 0.0, 0.0, MAX_LIST_INDENT);

        let base_row_h = if self.has_content && self.row_height > 0.0 {
            self.row_height
        } else {
            default_row_h
        };
        let para_w = (list_indent + self.width).min(POINT_TEXT_MAX_DIM);
        let para_h = space_before + pm.line(base_row_h) + space_after;

        *max_w = max_w.max(para_w);
        *total_h = (*total_h + para_h).min(POINT_TEXT_MAX_DIM);

        self.width = 0.0;
        self.row_height = 0.0;
        self.has_content = false;
    }
}

/// Measure unwrapped text content dimensions `(width, height)` in slide pixels.
///
/// Splits runs on `\n` into paragraphs, measures glyphs with `skrifa` against
/// the bundled Inter faces, and returns the content bounding size before outer
/// point-text padding or text box insets.
#[must_use]
pub fn measure_unwrapped_text(
    runs: &[MeasuredRun<'_>],
    paragraphs: &[ParagraphMetrics],
    default_size: f32,
) -> (f32, f32) {
    let default_size = sanitize(
        default_size,
        DEFAULT_FONT_SIZE,
        MIN_FONT_SIZE,
        MAX_FONT_SIZE,
    );
    let default_font = skrifa::FontRef::new(INTER_REGULAR).ok();
    let default_row_h = font_row_height(default_font.as_ref(), default_size);

    let mut max_para_w = 0.0_f32;
    let mut total_h = 0.0_f32;
    let mut para_idx = 0_usize;
    let mut accum = ParagraphAccum::new();
    let mut remaining_chars = MAX_CHARS;

    for run in runs.iter().take(MAX_RUNS) {
        if remaining_chars == 0 {
            break;
        }
        let base_size = sanitize(run.size, default_size, MIN_FONT_SIZE, MAX_FONT_SIZE);
        let script_scale = if run.script_scale.is_finite() && run.script_scale > 0.0 {
            run.script_scale.clamp(MIN_SCRIPT_SCALE, MAX_SCRIPT_SCALE)
        } else {
            1.0
        };
        let scaled_size = (base_size * script_scale).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        let letter_spacing = sanitize(
            run.letter_spacing,
            0.0,
            MIN_LETTER_SPACING,
            MAX_LETTER_SPACING,
        );
        let font_bytes = font_bytes_for_style(run.bold, run.italic);
        let font = skrifa::FontRef::new(font_bytes).ok();
        let smcp_scale = if run.caps == MeasuredCaps::SmallCaps {
            font_small_caps_info(font_bytes).scale
        } else {
            DEFAULT_SMALL_CAPS_SCALE
        };
        let run_row_h = font_row_height(font.as_ref(), scaled_size);
        let seg_style = SegmentStyle {
            font: font.as_ref(),
            scaled_size,
            letter_spacing,
            caps: run.caps,
            smcp_scale,
        };
        let default_pm = ParagraphMetrics::default();

        let mut first = true;
        for segment in run.text.split('\n') {
            if !first {
                if remaining_chars == 0 {
                    break;
                }
                remaining_chars -= 1;
                let pm = paragraphs.get(para_idx).unwrap_or(&default_pm);
                accum.finish(pm, default_row_h, &mut max_para_w, &mut total_h);
                para_idx = para_idx.saturating_add(1);
            }
            first = false;

            if !segment.is_empty() {
                let pm = paragraphs.get(para_idx).unwrap_or(&default_pm);
                let list_indent = sanitize(pm.list_indent, 0.0, 0.0, MAX_LIST_INDENT);
                let (seg_w, has_content) = measure_segment(
                    segment,
                    &seg_style,
                    pm,
                    list_indent + accum.width,
                    &mut remaining_chars,
                );
                if has_content {
                    accum.width = (accum.width + seg_w).min(POINT_TEXT_MAX_DIM);
                    accum.row_height = accum.row_height.max(run_row_h);
                    accum.has_content = true;
                }
            }
            if remaining_chars == 0 {
                break;
            }
        }
    }

    let default_pm = ParagraphMetrics::default();
    let pm = paragraphs.get(para_idx).unwrap_or(&default_pm);
    accum.finish(pm, default_row_h, &mut max_para_w, &mut total_h);

    let min_h = default_row_h.clamp(1.0, POINT_TEXT_MAX_DIM);
    (
        sanitize(max_para_w, 0.0, 0.0, POINT_TEXT_MAX_DIM),
        sanitize(total_h, min_h, 1.0, POINT_TEXT_MAX_DIM),
    )
}

/// Convert measured unwrapped content dimensions into a fitted point-text box size.
///
/// Adds `2.0 * POINT_TEXT_PAD_X` / `2.0 * POINT_TEXT_PAD_Y` and `insets`, rounds
/// up with `ceil()`, enforces `POINT_TEXT_MIN_W`, swaps `(w, h)` for vertical
/// text, and clamps both dimensions to `1.0..=POINT_TEXT_MAX_DIM`.
#[must_use]
pub fn point_text_box_size(
    content_w: f32,
    content_h: f32,
    insets: TextBoxInsets,
    vertical: bool,
) -> (f32, f32) {
    let cw = sanitize(content_w, 0.0, 0.0, POINT_TEXT_MAX_DIM);
    let ch = sanitize(content_h, 1.0, 0.0, POINT_TEXT_MAX_DIM);
    let left = sanitize(insets.left, 0.0, 0.0, POINT_TEXT_MAX_DIM);
    let right = sanitize(insets.right, 0.0, 0.0, POINT_TEXT_MAX_DIM);
    let top = sanitize(insets.top, 0.0, 0.0, POINT_TEXT_MAX_DIM);
    let bottom = sanitize(insets.bottom, 0.0, 0.0, POINT_TEXT_MAX_DIM);

    let w = (cw + left + right + 2.0 * POINT_TEXT_PAD_X)
        .ceil()
        .clamp(POINT_TEXT_MIN_W, POINT_TEXT_MAX_DIM);
    let h = (ch + top + bottom + 2.0 * POINT_TEXT_PAD_Y)
        .ceil()
        .clamp(1.0, POINT_TEXT_MAX_DIM);

    if vertical { (h, w) } else { (w, h) }
}

/// One measured character with its advance width and line height for wrapping.
struct WrappedChar {
    ch: char,
    advance: f32,
    row_height: f32,
}

/// Wrap one paragraph's measured characters to `wrap_width` and append each
/// line's height (with `space_before` on the first line and `space_after` on
/// the last line) to `line_heights`.
fn wrap_paragraph_lines(
    chars: &[WrappedChar],
    pm: &ParagraphMetrics,
    default_row_h: f32,
    wrap_width: f32,
    line_heights: &mut Vec<f32>,
) {
    let space_before = sanitize(pm.space_before, 0.0, 0.0, MAX_PARAGRAPH_SPACE);
    let space_after = sanitize(pm.space_after, 0.0, 0.0, MAX_PARAGRAPH_SPACE);
    let list_indent = sanitize(pm.list_indent, 0.0, 0.0, MAX_LIST_INDENT);
    let avail_w = (wrap_width - list_indent).max(1.0);

    if chars.is_empty() {
        line_heights.push(
            (space_before + pm.line(default_row_h) + space_after).clamp(1.0, POINT_TEXT_MAX_DIM),
        );
        return;
    }

    let first_line_idx = line_heights.len();
    let mut line_w = 0.0_f32;
    let mut line_h = 0.0_f32;
    let mut line_has_content = false;
    let mut idx = 0_usize;

    while idx < chars.len() {
        if chars[idx].ch == '\t' {
            let next_abs = next_tab_x(list_indent + line_w, pm);
            line_w = (next_abs - list_indent).max(line_w).min(POINT_TEXT_MAX_DIM);
            line_h = line_h.max(chars[idx].row_height);
            line_has_content = true;
            idx += 1;
            continue;
        }

        // Group consecutive whitespace (excluding tabs) or consecutive non-whitespace (a word).
        let is_ws = chars[idx].ch.is_whitespace();
        let start = idx;
        let mut token_w = 0.0_f32;
        let mut token_h = 0.0_f32;
        while idx < chars.len() && chars[idx].ch != '\t' && chars[idx].ch.is_whitespace() == is_ws {
            token_w = (token_w + chars[idx].advance).min(POINT_TEXT_MAX_DIM);
            token_h = token_h.max(chars[idx].row_height);
            idx += 1;
        }

        if is_ws {
            // Trailing whitespace stays on the current line without forcing a
            // spurious blank wrap, matching egui/epaint's galley wrapping.
            line_w = (line_w + token_w).min(POINT_TEXT_MAX_DIM);
            line_h = line_h.max(token_h);
            line_has_content = true;
            continue;
        }

        if line_has_content && line_w + token_w > avail_w {
            let h = if line_h > 0.0 { line_h } else { default_row_h };
            line_heights.push(pm.line(h));
            line_w = 0.0;
            line_h = 0.0;
            line_has_content = false;
        }

        if token_w <= avail_w {
            line_w = (line_w + token_w).min(POINT_TEXT_MAX_DIM);
            line_h = line_h.max(token_h);
            line_has_content = true;
        } else {
            // Single word wider than `avail_w`: break by character.
            for wc in &chars[start..idx] {
                if line_has_content && line_w + wc.advance > avail_w {
                    let h = if line_h > 0.0 { line_h } else { default_row_h };
                    line_heights.push(pm.line(h));
                    line_w = 0.0;
                    line_h = 0.0;
                }
                line_w = (line_w + wc.advance).min(POINT_TEXT_MAX_DIM);
                line_h = line_h.max(wc.row_height);
                line_has_content = true;
            }
        }
    }

    let final_h = if line_has_content && line_h > 0.0 {
        line_h
    } else {
        default_row_h
    };
    line_heights.push(pm.line(final_h));

    if let Some(first) = line_heights.get_mut(first_line_idx) {
        *first = (*first + space_before).min(POINT_TEXT_MAX_DIM);
    }
    if let Some(last) = line_heights.last_mut() {
        *last = (*last + space_after).min(POINT_TEXT_MAX_DIM);
    }
}

fn distribute_lines_into_columns(line_heights: &[f32], columns: u8) -> f32 {
    if line_heights.is_empty() {
        return 1.0;
    }
    let cols = usize::from(columns.clamp(1, MAX_COLUMNS));
    if cols == 1 || line_heights.len() <= 1 {
        return line_heights
            .iter()
            .copied()
            .sum::<f32>()
            .clamp(1.0, POINT_TEXT_MAX_DIM);
    }
    let total: f32 = line_heights.iter().copied().sum();
    let target = total / (cols as f32);
    let mut max_col_h = 0.0_f32;
    let mut cur_col_h = 0.0_f32;
    let mut col_idx = 0_usize;

    for (i, &lh) in line_heights.iter().enumerate() {
        let remaining_lines = line_heights.len() - i;
        let remaining_cols = cols - col_idx;
        if col_idx + 1 < cols
            && cur_col_h > 0.0
            && (cur_col_h + lh * 0.5 > target || remaining_lines == remaining_cols - 1)
        {
            max_col_h = max_col_h.max(cur_col_h);
            cur_col_h = 0.0;
            col_idx += 1;
        }
        cur_col_h = (cur_col_h + lh).min(POINT_TEXT_MAX_DIM);
    }
    max_col_h.max(cur_col_h).clamp(1.0, POINT_TEXT_MAX_DIM)
}

/// Measure wrapped text content height in slide pixels for a fixed `wrap_width`.
///
/// Splits runs on `\n` into paragraphs, wraps words at `wrap_width` (breaking
/// overlong words by character) using `skrifa` against the bundled Inter faces,
/// and returns total content height before box padding or insets (never smaller
/// than one line, clamped to `1.0..=POINT_TEXT_MAX_DIM`).
#[must_use]
pub fn measure_wrapped_text_height(
    runs: &[MeasuredRun<'_>],
    paragraphs: &[ParagraphMetrics],
    default_size: f32,
    wrap_width: f32,
) -> f32 {
    measure_wrapped_text_height_columns(runs, paragraphs, default_size, wrap_width, 1, 0.0)
}

/// Like [`measure_wrapped_text_height`], flowing lines across `columns` (`1..=3`)
/// separated by `column_gap` slide pixels.
#[must_use]
pub fn measure_wrapped_text_height_columns(
    runs: &[MeasuredRun<'_>],
    paragraphs: &[ParagraphMetrics],
    default_size: f32,
    wrap_width: f32,
    columns: u8,
    column_gap: f32,
) -> f32 {
    let default_size = sanitize(
        default_size,
        DEFAULT_FONT_SIZE,
        MIN_FONT_SIZE,
        MAX_FONT_SIZE,
    );
    let wrap_width = sanitize(wrap_width, POINT_TEXT_MIN_W, 1.0, POINT_TEXT_MAX_DIM);
    let cols = columns.clamp(1, MAX_COLUMNS);
    let gap = sanitize(column_gap, 0.0, 0.0, MAX_COLUMN_GAP);
    let col_w = if cols > 1 {
        ((wrap_width - gap * f32::from(cols - 1)) / f32::from(cols)).max(1.0)
    } else {
        wrap_width
    };

    let default_font = skrifa::FontRef::new(INTER_REGULAR).ok();
    let default_row_h = font_row_height(default_font.as_ref(), default_size);
    let default_pm = ParagraphMetrics::default();

    let mut line_heights: Vec<f32> = Vec::new();
    let mut para_idx = 0_usize;
    let mut para_chars: Vec<WrappedChar> = Vec::new();
    let mut remaining_chars = MAX_CHARS;

    for run in runs.iter().take(MAX_RUNS) {
        if remaining_chars == 0 {
            break;
        }
        let base_size = sanitize(run.size, default_size, MIN_FONT_SIZE, MAX_FONT_SIZE);
        let script_scale = if run.script_scale.is_finite() && run.script_scale > 0.0 {
            run.script_scale.clamp(MIN_SCRIPT_SCALE, MAX_SCRIPT_SCALE)
        } else {
            1.0
        };
        let scaled_size = (base_size * script_scale).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        let letter_spacing = sanitize(
            run.letter_spacing,
            0.0,
            MIN_LETTER_SPACING,
            MAX_LETTER_SPACING,
        );
        let font_bytes = font_bytes_for_style(run.bold, run.italic);
        let font = skrifa::FontRef::new(font_bytes).ok();
        let smcp_scale = if run.caps == MeasuredCaps::SmallCaps {
            font_small_caps_info(font_bytes).scale
        } else {
            DEFAULT_SMALL_CAPS_SCALE
        };
        let run_row_h = font_row_height(font.as_ref(), scaled_size);

        let mut first = true;
        for segment in run.text.split('\n') {
            if !first {
                if remaining_chars == 0 {
                    break;
                }
                remaining_chars -= 1;
                let pm = paragraphs.get(para_idx).unwrap_or(&default_pm);
                wrap_paragraph_lines(&para_chars, pm, default_row_h, col_w, &mut line_heights);
                para_chars.clear();
                para_idx = para_idx.saturating_add(1);
            }
            first = false;

            for ch in segment.chars() {
                if remaining_chars == 0 {
                    break;
                }
                remaining_chars -= 1;
                if ch == '\r' {
                    continue;
                }
                if ch == '\t' {
                    para_chars.push(WrappedChar {
                        ch: '\t',
                        advance: 0.0,
                        row_height: run_row_h,
                    });
                    continue;
                }
                let (raw_adv, glyph_count) =
                    measure_char_caps(font.as_ref(), ch, scaled_size, run.caps, smcp_scale);
                let extra = if letter_spacing != 0.0 {
                    letter_spacing * (glyph_count as f32)
                } else {
                    0.0
                };
                let advance = (raw_adv + extra).clamp(0.0, POINT_TEXT_MAX_DIM);
                para_chars.push(WrappedChar {
                    ch,
                    advance,
                    row_height: run_row_h,
                });
            }
            if remaining_chars == 0 {
                break;
            }
        }
    }

    let pm = paragraphs.get(para_idx).unwrap_or(&default_pm);
    wrap_paragraph_lines(&para_chars, pm, default_row_h, col_w, &mut line_heights);

    let total_h = distribute_lines_into_columns(&line_heights, cols);
    let min_h = default_row_h.clamp(1.0, POINT_TEXT_MAX_DIM);
    sanitize(total_h, min_h, min_h, POINT_TEXT_MAX_DIM)
}

/// Convert a measured wrapped content height into a fitted Grow text-box height.
///
/// Adds vertical insets (`top + bottom`) and `2.0 * POINT_TEXT_PAD_Y`, rounds up
/// with `ceil()`, and clamps to `1.0..=POINT_TEXT_MAX_DIM`.
#[must_use]
pub fn grow_text_box_height(content_h: f32, insets: TextBoxInsets) -> f32 {
    let ch = sanitize(content_h, 1.0, 1.0, POINT_TEXT_MAX_DIM);
    let top = sanitize(insets.top, 0.0, 0.0, POINT_TEXT_MAX_DIM);
    let bottom = sanitize(insets.bottom, 0.0, 0.0, POINT_TEXT_MAX_DIM);
    (ch + top + bottom + 2.0 * POINT_TEXT_PAD_Y)
        .ceil()
        .clamp(1.0, POINT_TEXT_MAX_DIM)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_fonts_draw_ui_symbols_and_reject_unbundled_scripts() {
        for ch in [
            '\u{2715}', '\u{2713}', '\u{2714}', '\u{2717}', '\u{2605}', '\u{2606}', '\u{2192}',
            '\u{2022}', 'a', ' ',
        ] {
            assert!(bundled_fonts_can_draw(ch), "{ch:?}");
        }
        assert!(!bundled_fonts_can_draw('\u{0928}'));
    }

    fn plain_run(text: &str, size: f32) -> MeasuredRun<'_> {
        MeasuredRun {
            text,
            size,
            ..MeasuredRun::default()
        }
    }

    #[test]
    fn empty_string_has_zero_width_and_positive_line_height() {
        let (w, h) = measure_unwrapped_text(&[plain_run("", 20.0)], &[], 20.0);
        assert_eq!(w, 0.0);
        assert!(
            (20.0..=40.0).contains(&h),
            "unexpected empty line height: {h}"
        );

        let (box_w, box_h) = point_text_box_size(w, h, TextBoxInsets::ZERO, false);
        assert_eq!(box_w, POINT_TEXT_MIN_W);
        assert!(box_h >= h.ceil());
    }

    #[test]
    fn single_line_scales_with_length_and_size() {
        let (w_short, h_20) = measure_unwrapped_text(&[plain_run("Next", 20.0)], &[], 20.0);
        let (w_long, _) = measure_unwrapped_text(&[plain_run("Submit Answer", 20.0)], &[], 20.0);
        let (w_big, h_40) = measure_unwrapped_text(&[plain_run("Next", 40.0)], &[], 40.0);

        assert!(w_short > 20.0 && w_short < 100.0, "w_short={w_short}");
        assert!(w_long > w_short * 2.0, "w_long={w_long}, w_short={w_short}");
        assert!(w_big > w_short * 1.8, "w_big={w_big}, w_short={w_short}");
        assert!(h_40 > h_20 * 1.8, "h_40={h_40}, h_20={h_20}");
    }

    #[test]
    fn multiline_takes_max_width_and_summed_height() {
        let (w1, h1) = measure_unwrapped_text(&[plain_run("Line 1", 20.0)], &[], 20.0);
        let (w2, _) = measure_unwrapped_text(&[plain_run("Longer second line", 20.0)], &[], 20.0);
        let (w_multi, h_multi) =
            measure_unwrapped_text(&[plain_run("Line 1\nLonger second line", 20.0)], &[], 20.0);

        assert!((w_multi - w2).abs() < 0.01, "w_multi={w_multi}, w2={w2}");
        assert!(w_multi > w1);
        assert!(
            (h_multi - 2.0 * h1).abs() < 0.01,
            "h_multi={h_multi}, 2*h1={}",
            2.0 * h1
        );
    }

    #[test]
    fn bold_is_wider_than_regular() {
        let regular = MeasuredRun {
            text: "Submit Answer",
            size: 24.0,
            ..MeasuredRun::default()
        };
        let bold = MeasuredRun {
            bold: true,
            ..regular
        };
        let (w_reg, _) = measure_unwrapped_text(&[regular], &[], 24.0);
        let (w_bold, _) = measure_unwrapped_text(&[bold], &[], 24.0);
        assert!(
            w_bold > w_reg,
            "expected bold ({w_bold}) wider than regular ({w_reg})"
        );
    }

    #[test]
    fn hostile_nan_inf_and_huge_inputs_never_panic_and_stay_clamped() {
        let hostile_runs = [
            MeasuredRun {
                text: "Hostile \r\n text 🎉",
                size: f32::NAN,
                bold: true,
                italic: true,
                letter_spacing: f32::INFINITY,
                script_scale: f32::NEG_INFINITY,
                caps: MeasuredCaps::None,
            },
            MeasuredRun {
                text: "More",
                size: f32::INFINITY,
                bold: false,
                italic: false,
                letter_spacing: f32::NEG_INFINITY,
                script_scale: 0.0,
                caps: MeasuredCaps::None,
            },
            MeasuredRun {
                text: "Negative",
                size: -9999.0,
                bold: false,
                italic: true,
                letter_spacing: f32::NAN,
                script_scale: 99999.0,
                caps: MeasuredCaps::None,
            },
        ];
        let hostile_paras = [
            ParagraphMetrics {
                line_spacing: f32::NAN,
                space_before: f32::INFINITY,
                space_after: -50.0,
                list_indent: f32::INFINITY,
                exact_line: Some(f32::NAN),
                min_line: None,
                tab_stops: vec![f32::NAN, -10.0],
                default_tab_stop: f32::NAN,
            },
            ParagraphMetrics {
                line_spacing: 999.0,
                space_before: f32::NEG_INFINITY,
                space_after: f32::NAN,
                list_indent: -10.0,
                exact_line: None,
                min_line: Some(f32::INFINITY),
                tab_stops: vec![f32::INFINITY],
                default_tab_stop: -5.0,
            },
        ];
        let (w, h) = measure_unwrapped_text(&hostile_runs, &hostile_paras, f32::NAN);
        assert!(w.is_finite() && (0.0..=POINT_TEXT_MAX_DIM).contains(&w));
        assert!(h.is_finite() && (1.0..=POINT_TEXT_MAX_DIM).contains(&h));

        let (bw, bh) = point_text_box_size(
            f32::INFINITY,
            f32::NAN,
            TextBoxInsets {
                left: f32::NAN,
                top: f32::INFINITY,
                right: -100.0,
                bottom: f32::NEG_INFINITY,
            },
            false,
        );
        assert!(bw.is_finite() && (POINT_TEXT_MIN_W..=POINT_TEXT_MAX_DIM).contains(&bw));
        assert!(bh.is_finite() && (1.0..=POINT_TEXT_MAX_DIM).contains(&bh));

        let (vw, vh) = point_text_box_size(120.0, 24.0, TextBoxInsets::ZERO, true);
        assert_eq!((vw, vh), (28.0, 128.0));
    }

    #[test]
    fn paragraph_metrics_apply_spacing_and_list_indent() {
        let run = plain_run("Item", 20.0);
        let (base_w, base_h) = measure_unwrapped_text(&[run], &[], 20.0);
        let pm = ParagraphMetrics {
            line_spacing: 1.5,
            space_before: 6.0,
            space_after: 4.0,
            list_indent: 24.0,
            ..ParagraphMetrics::default()
        };
        let (w, h) = measure_unwrapped_text(&[run], &[pm], 20.0);
        assert!((w - (base_w + 24.0)).abs() < 0.01);
        assert!((h - (base_h * 1.5 + 10.0)).abs() < 0.01);
    }

    #[test]
    fn exact_and_minimum_line_heights_replace_the_multiple() {
        let run = plain_run("Item", 20.0);
        let (_, base_h) = measure_unwrapped_text(&[run], &[], 20.0);
        let exact = ParagraphMetrics {
            line_spacing: 2.0,
            exact_line: Some(50.0),
            ..ParagraphMetrics::default()
        };
        let (_, h) = measure_unwrapped_text(&[run], &[exact], 20.0);
        assert!((h - 50.0).abs() < 0.01, "{h}");
        let floor = |min: f32| ParagraphMetrics {
            min_line: Some(min),
            ..ParagraphMetrics::default()
        };
        let (_, h) = measure_unwrapped_text(&[run], &[floor(80.0)], 20.0);
        assert!((h - 80.0).abs() < 0.01, "{h}");
        let (_, h) = measure_unwrapped_text(&[run], &[floor(1.0)], 20.0);
        assert!((h - base_h).abs() < 0.01, "a taller font wins: {h}");
    }

    #[test]
    fn hostile_newline_and_cr_flood_respects_char_cap() {
        let many_newlines = "\n".repeat(MAX_CHARS + 50_000);
        let (w_nl, h_nl) = measure_unwrapped_text(&[plain_run(&many_newlines, 20.0)], &[], 20.0);
        assert_eq!(w_nl, 0.0);
        assert_eq!(h_nl, POINT_TEXT_MAX_DIM);

        // Trailing text after a flood of \r beyond MAX_CHARS must be capped and not measured.
        let mut cr_flood = "\r".repeat(MAX_CHARS + 10);
        cr_flood.push_str("Should not be reached");
        let (w_cr, h_cr) = measure_unwrapped_text(&[plain_run(&cr_flood, 20.0)], &[], 20.0);
        assert_eq!(w_cr, 0.0);
        assert!(h_cr.is_finite() && (1.0..=POINT_TEXT_MAX_DIM).contains(&h_cr));

        // Trailing text after a flood of \n beyond MAX_CHARS must also be capped.
        let mut nl_flood = "\n".repeat(MAX_CHARS + 10);
        nl_flood.push_str("Should not be reached");
        let (w_nl_tail, _) = measure_unwrapped_text(&[plain_run(&nl_flood, 20.0)], &[], 20.0);
        assert_eq!(w_nl_tail, 0.0);
    }

    #[test]
    fn wrapped_height_grows_as_width_narrows_and_never_below_one_line() {
        let (_, one_line_h) = measure_unwrapped_text(&[plain_run("A", 20.0)], &[], 20.0);
        let empty_h = measure_wrapped_text_height(&[plain_run("", 20.0)], &[], 20.0, 200.0);
        assert!(
            (empty_h - one_line_h).abs() < 0.01,
            "empty wrapped text must be at least one line: {empty_h} vs {one_line_h}"
        );

        let sentence = "The quick brown fox jumps over the lazy dog again and again";
        let h_wide = measure_wrapped_text_height(&[plain_run(sentence, 20.0)], &[], 20.0, 1000.0);
        let h_mid = measure_wrapped_text_height(&[plain_run(sentence, 20.0)], &[], 20.0, 200.0);
        let h_narrow = measure_wrapped_text_height(&[plain_run(sentence, 20.0)], &[], 20.0, 80.0);

        assert!(
            (h_wide - one_line_h).abs() < 0.01,
            "wide box should fit on 1 line: {h_wide} vs {one_line_h}"
        );
        assert!(
            h_mid >= one_line_h * 2.5,
            "medium box should wrap onto >=3 lines: {h_mid} vs {one_line_h}"
        );
        assert!(
            h_narrow > h_mid * 1.5,
            "narrow box should wrap onto more lines: {h_narrow} vs {h_mid}"
        );

        let box_h = grow_text_box_height(
            h_mid,
            TextBoxInsets {
                left: 8.0,
                top: 6.0,
                right: 8.0,
                bottom: 4.0,
            },
        );
        assert_eq!(box_h, (h_mid + 10.0 + 2.0 * POINT_TEXT_PAD_Y).ceil());
    }

    #[test]
    fn wrapped_height_hostile_inputs_clamped_without_panic() {
        let hostile = [MeasuredRun {
            text: &"Supercalifragilisticexpialidocious ".repeat(4000),
            size: f32::NAN,
            bold: true,
            italic: false,
            letter_spacing: f32::INFINITY,
            script_scale: -10.0,
            caps: MeasuredCaps::None,
        }];
        let h = measure_wrapped_text_height(&hostile, &[], f32::NEG_INFINITY, f32::NAN);
        assert!(h.is_finite() && (1.0..=POINT_TEXT_MAX_DIM).contains(&h));

        let bh = grow_text_box_height(
            f32::INFINITY,
            TextBoxInsets {
                left: f32::NAN,
                top: f32::INFINITY,
                right: -5.0,
                bottom: f32::NEG_INFINITY,
            },
        );
        assert!(bh.is_finite() && (1.0..=POINT_TEXT_MAX_DIM).contains(&bh));
    }

    #[test]
    fn m91_t4_smcp_info_and_measured_caps_tabs_columns() {
        let info = font_small_caps_info(INTER_REGULAR);
        assert!(info.scale.is_finite());
        assert!(
            (0.60..=0.85).contains(&info.scale),
            "unexpected scale: {}",
            info.scale
        );
        // Invalid font bytes must not panic and must fall back cleanly.
        let bad_info = font_small_caps_info(b"not-a-font");
        assert!(!bad_info.has_smcp);
        assert!((bad_info.scale - 0.75).abs() < 0.001);
        assert_eq!(smcp_encoded_char(b"not-a-font", 'a'), None);

        // Caps measurement: AllCaps is wider than lowercase, SmallCaps sits between.
        let lower_run = plain_run("hello world", 20.0);
        let all_caps_run = MeasuredRun {
            caps: MeasuredCaps::AllCaps,
            ..lower_run
        };
        let small_caps_run = MeasuredRun {
            caps: MeasuredCaps::SmallCaps,
            ..lower_run
        };
        let (w_lower, _) = measure_unwrapped_text(&[lower_run], &[], 20.0);
        let (w_all, _) = measure_unwrapped_text(&[all_caps_run], &[], 20.0);
        let (w_small, _) = measure_unwrapped_text(&[small_caps_run], &[], 20.0);
        assert!(w_all > w_lower, "all_caps ({w_all}) > lower ({w_lower})");
        assert!(
            w_small < w_all,
            "small_caps ({w_small}) < all_caps ({w_all})"
        );

        // Tab stops advance width to explicit stop or default interval.
        let tab_run = plain_run("A\tB", 20.0);
        let pm_stop = ParagraphMetrics {
            tab_stops: vec![120.0],
            ..ParagraphMetrics::default()
        };
        let (w_tab_stop, _) = measure_unwrapped_text(&[tab_run], &[pm_stop], 20.0);
        let (w_b, _) = measure_unwrapped_text(&[plain_run("B", 20.0)], &[], 20.0);
        assert!(
            (w_tab_stop - (120.0 + w_b)).abs() < 0.5,
            "w_tab_stop={w_tab_stop}, expected={}",
            120.0 + w_b
        );

        let pm_default = ParagraphMetrics::default();
        let (w_tab_def, _) = measure_unwrapped_text(&[tab_run], &[pm_default], 20.0);
        assert!(
            (w_tab_def - (48.0 + w_b)).abs() < 0.5,
            "w_tab_def={w_tab_def}, expected={}",
            48.0 + w_b
        );

        // Unsorted programmatic tab_stops still select the nearest stop past x.
        let pm_unsorted = ParagraphMetrics {
            tab_stops: vec![200.0, 100.0],
            ..ParagraphMetrics::default()
        };
        let (w_unsorted, _) = measure_unwrapped_text(&[tab_run], &[pm_unsorted], 20.0);
        assert!(
            (w_unsorted - (100.0 + w_b)).abs() < 0.5,
            "w_unsorted={w_unsorted}, expected={}",
            100.0 + w_b
        );

        // Negative letter_spacing must not retreat cur_x backwards before a tab stop.
        let pm_neg_tab = ParagraphMetrics {
            tab_stops: vec![10.0, 80.0],
            ..ParagraphMetrics::default()
        };
        let neg_ls_runs = [
            plain_run("WW", 20.0),
            MeasuredRun {
                text: "iii\t",
                size: 20.0,
                letter_spacing: -20.0,
                ..MeasuredRun::default()
            },
            plain_run("B", 20.0),
        ];
        let (w_neg_ls, _) = measure_unwrapped_text(&neg_ls_runs, &[pm_neg_tab], 20.0);
        assert!(
            (w_neg_ls - (80.0 + w_b)).abs() < 0.5,
            "w_neg_ls={w_neg_ls}, expected={}",
            80.0 + w_b
        );

        // Columns: 2 columns flows lines side-by-side, reducing height vs 1 column.
        let para_run = plain_run("One\nTwo\nThree\nFour", 20.0);
        let h_1col = measure_wrapped_text_height_columns(&[para_run], &[], 20.0, 260.0, 1, 0.0);
        let h_2col = measure_wrapped_text_height_columns(&[para_run], &[], 20.0, 260.0, 2, 20.0);
        assert!(
            h_2col < h_1col,
            "2 columns ({h_2col}) should be shorter than 1 column ({h_1col})"
        );
    }
}
