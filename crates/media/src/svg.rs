//! Safe SVG parsing and rasterisation (L2).
//!
//! SVGs come from authors and PowerPoint decks, so every input is hostile:
//! bytes, element count and output pixels are capped, and `<image>` references
//! may only be data URLs whose raster images state a size within the decode
//! limits. SVG `<text>` resolves font families in strict priority order:
//! (1) `@font-face` `data:` base64 URIs embedded in the SVG (never external
//! files or `http(s):` URLs), (2) the course's embedded fonts, (3) installed
//! system fonts supplied by the host, and (4) bundled Inter as the final
//! fallback. No look-alike fonts are substituted, and SVGs without `<text>`
//! use the cached bundled-font database directly.

use base64::Engine as _;
use resvg::tiny_skia::Pixmap;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use resvg::usvg::{self, ImageHrefResolver, ImageKind, Options, Tree, fontdb};

use crate::text_metrics::{INTER_BOLD, INTER_BOLD_ITALIC, INTER_ITALIC, INTER_REGULAR};
use crate::{Limits, MediaError, PictureFormat, Rgba8Image, sniff_picture_format};

/// Largest SVG file accepted, in bytes (5 MiB).
pub const MAX_SVG_BYTES: usize = 5 * 1024 * 1024;

/// Largest number of elements/nodes accepted in one SVG.
pub const MAX_SVG_ELEMENTS: usize = 20_000;

/// Most characters of text drawn in one SVG. Text is shaped into glyph
/// outlines while the file is parsed, so it is counted before parsing; an SVG
/// over the cap, or whose text could be repeated in ways the count does not
/// follow, loads with its text left undrawn.
pub const MAX_SVG_TEXT_CHARS: usize = 10_000;

/// Most `@font-face` `data:` URI fonts loaded from a single SVG.
pub const MAX_SVG_EMBEDDED_FONTS: usize = 32;

/// Most total decoded bytes of `@font-face` `data:` URI fonts loaded from a single SVG (16 MiB).
pub const MAX_SVG_EMBEDDED_FONT_TOTAL_BYTES: usize = 16 * 1024 * 1024;

/// A single font face referenced by an SVG `<text>` or `<tspan>` element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgFontUse {
    pub family: String,
    pub weight: u16,
    pub italic: bool,
}

/// A CSS `font-family` fallback list referenced by an SVG `<text>` or `<tspan>` element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgFontListUse {
    /// Non-generic, non-Inter, non-SVG-embedded family names in CSS priority order.
    pub families: Vec<String>,
    pub weight: u16,
    pub italic: bool,
    /// True when the fallback list terminated at a valid `@font-face` family
    /// embedded inside the SVG itself (so missing earlier families need no warning).
    pub has_svg_fallback: bool,
}

/// Extra font bytes supplied to [`decode_svg_with_fonts`] in priority order
/// (course embedded fonts first, then installed system fonts).
#[derive(Debug, Clone, Default)]
pub struct SvgFontSet {
    pub course_fonts: Vec<Arc<[u8]>>,
    pub system_fonts: Vec<Arc<[u8]>>,
    /// Course fonts registered under a specific `course.fonts` family name
    /// (which may differ from the internal OpenType `name` table).
    pub course_font_aliases: Vec<(String, Arc<[u8]>)>,
    /// System fonts matched under a specific requested family name or alias
    /// (which may differ from the internal OpenType `name` table).
    pub system_font_aliases: Vec<(String, Arc<[u8]>)>,
}

impl SvgFontSet {
    /// Returns `true` when no extra course or system fonts are present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.course_fonts.is_empty()
            && self.system_fonts.is_empty()
            && self.course_font_aliases.is_empty()
            && self.system_font_aliases.is_empty()
    }
}

/// Parse options that forbid external file and network references, cap
/// cumulative embedded raster bytes, and reject nested SVG data URLs. Without
/// `draw_text` no font is offered, so usvg shapes no text.
fn options(
    limits: &Limits,
    draw_text: bool,
    custom_fontdb: Option<Arc<fontdb::Database>>,
) -> Options<'static> {
    let used_bytes = Arc::new(AtomicU64::new(0));
    let limits = Limits {
        max_width: limits.max_width,
        max_height: limits.max_height,
        max_decoded_bytes: limits.max_decoded_bytes,
    };
    Options {
        resources_dir: None,
        image_href_resolver: ImageHrefResolver {
            // Data URLs (inline raster images) are decoded in memory, and
            // only when their stated size fits within the per-image and
            // cumulative decode limits. Nested SVGs are rejected before
            // usvg's default resolver can parse them.
            resolve_data: Box::new(move |mime, data, _options| {
                if mime.eq_ignore_ascii_case("image/svg+xml") {
                    return None;
                }
                let (format, decoded) = raster_format_and_bytes(data.as_slice(), &limits)?;
                let within_budget = used_bytes
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                        let next = current.checked_add(decoded)?;
                        (next <= limits.max_decoded_bytes).then_some(next)
                    })
                    .is_ok();
                if !within_budget {
                    return None;
                }
                match format {
                    PictureFormat::Png => Some(ImageKind::PNG(data)),
                    PictureFormat::Jpeg => Some(ImageKind::JPEG(data)),
                    PictureFormat::Gif => Some(ImageKind::GIF(data)),
                    PictureFormat::WebP => Some(ImageKind::WEBP(data)),
                }
            }),
            // Any path or URL is refused: usvg never reads a file or the network.
            resolve_string: Box::new(|_href, _options| None),
        },
        font_family: BUNDLED_FAMILY.to_string(),
        fontdb: if draw_text {
            custom_fontdb.unwrap_or_else(bundled_fonts)
        } else {
            Arc::new(fontdb::Database::new())
        },
        ..Options::default()
    }
}

/// Inspect an embedded raster image's header and return its format and decoded
/// RGBA byte size when within `limits`. Unreadable or non-raster inputs return
/// `None`.
fn raster_format_and_bytes(bytes: &[u8], limits: &Limits) -> Option<(PictureFormat, u64)> {
    let format = sniff_picture_format(bytes)?;
    let (width, height) = craft_image_codecs::probe_size(bytes).ok()?;
    if width == 0 || height == 0 || width > limits.max_width || height > limits.max_height {
        return None;
    }
    let decoded = u64::from(width)
        .checked_mul(u64::from(height))?
        .checked_mul(4)?;
    (decoded > 0 && decoded <= limits.max_decoded_bytes).then_some((format, decoded))
}

/// The family of the bundled faces SVG text is drawn with.
const BUNDLED_FAMILY: &str = "Inter";

/// The bundled Inter faces, loaded once; every generic family resolves to them,
/// and so does any named family (usvg falls back to the serif family).
fn bundled_fonts() -> Arc<fontdb::Database> {
    static FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut db = fontdb::Database::new();
            for face in [INTER_REGULAR, INTER_BOLD, INTER_ITALIC, INTER_BOLD_ITALIC] {
                db.load_font_data(face.to_vec());
            }
            db.set_serif_family(BUNDLED_FAMILY);
            db.set_sans_serif_family(BUNDLED_FAMILY);
            db.set_monospace_family(BUNDLED_FAMILY);
            db.set_cursive_family(BUNDLED_FAMILY);
            db.set_fantasy_family(BUNDLED_FAMILY);
            Arc::new(db)
        })
        .clone()
}

#[cfg(test)]
fn raster_within_limits(bytes: &[u8]) -> bool {
    raster_format_and_bytes(bytes, &Limits::default()).is_some()
}

fn parse(bytes: &[u8], limits: &Limits) -> Result<Tree, MediaError> {
    parse_with_fonts(bytes, limits, None)
}

fn parse_with_fonts(
    bytes: &[u8],
    limits: &Limits,
    fonts: Option<&SvgFontSet>,
) -> Result<Tree, MediaError> {
    if bytes.len() > MAX_SVG_BYTES {
        return Err(MediaError::SvgTooLarge {
            bytes: bytes.len(),
            max: MAX_SVG_BYTES,
        });
    }
    if bytes.is_empty() {
        return Err(MediaError::Unsupported);
    }
    let draw_text = text_chars(bytes) <= MAX_SVG_TEXT_CHARS;
    let custom_fontdb = if draw_text && svg_has_text(bytes) {
        build_svg_fontdb(bytes, fonts)
    } else {
        None
    };
    let tree = Tree::from_data(bytes, &options(limits, draw_text, custom_fontdb))
        .map_err(map_parse_error)?;
    let count = count_nodes(&tree);
    if count > MAX_SVG_ELEMENTS {
        return Err(MediaError::SvgTooComplex {
            count,
            max: MAX_SVG_ELEMENTS,
        });
    }
    Ok(tree)
}

/// Returns `true` when `bytes` is a bounded UTF-8 SVG containing at least one
/// `<text>` element. SVGs without `<text>` take the fast bundled-font path.
#[must_use]
pub fn svg_has_text(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > MAX_SVG_BYTES {
        return false;
    }
    let Ok(source) = std::str::from_utf8(bytes) else {
        return false;
    };
    if !source.contains("<text") && !source.contains(":text") {
        return false;
    }
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        nodes_limit: u32::try_from(MAX_SVG_ELEMENTS.saturating_mul(4)).unwrap_or(u32::MAX),
        ..roxmltree::ParsingOptions::default()
    };
    let Ok(doc) = roxmltree::Document::parse_with_options(source, options) else {
        return false;
    };
    doc.descendants().any(|n| n.has_tag_name("text"))
}

#[derive(Clone)]
struct EmbeddedSvgFont {
    bytes: Arc<[u8]>,
    css_family: Option<String>,
    css_weight: Option<u16>,
    css_italic: Option<bool>,
    faces: Vec<(u32, crate::FontInfo, Vec<String>)>,
}

fn is_css_generic_or_inter(family: &str) -> bool {
    let f = family.trim();
    f.eq_ignore_ascii_case("Inter")
        || f.eq_ignore_ascii_case("serif")
        || f.eq_ignore_ascii_case("sans-serif")
        || f.eq_ignore_ascii_case("monospace")
        || f.eq_ignore_ascii_case("cursive")
        || f.eq_ignore_ascii_case("fantasy")
        || f.eq_ignore_ascii_case("system-ui")
        || f.eq_ignore_ascii_case("ui-sans-serif")
        || f.eq_ignore_ascii_case("ui-serif")
        || f.eq_ignore_ascii_case("ui-monospace")
        || f.eq_ignore_ascii_case("inherit")
        || f.eq_ignore_ascii_case("initial")
        || f.eq_ignore_ascii_case("unset")
}

fn unquote_css_token(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed[1..trimmed.len() - 1].trim().to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn split_css_respecting_quotes_and_parens(input: &str, delim: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut quote: Option<char> = None;
    let mut paren_depth = 0usize;
    let mut prev_escape = false;
    for (idx, ch) in input.char_indices() {
        if prev_escape {
            prev_escape = false;
            continue;
        }
        if ch == '\\' && quote.is_some() {
            prev_escape = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => paren_depth = paren_depth.saturating_add(1),
            ')' => paren_depth = paren_depth.saturating_sub(1),
            c if c == delim && paren_depth == 0 => {
                out.push(&input[start..idx]);
                start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }
    if start <= input.len() {
        out.push(&input[start..]);
    }
    out
}

fn strip_css_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while !rest.is_empty() {
        let bytes = rest.as_bytes();
        let mut i = 0usize;
        let mut quote: Option<u8> = None;
        let mut found_comment = None;
        while i + 1 < bytes.len() {
            if let Some(q) = quote {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == q {
                    quote = None;
                }
                i += 1;
                continue;
            }
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                quote = Some(bytes[i]);
                i += 1;
                continue;
            }
            if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                found_comment = Some(i);
                break;
            }
            i += 1;
        }
        let Some(start) = found_comment else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find("*/") else {
            break;
        };
        rest = &after_open[end + 2..];
    }
    out
}

fn parse_css_weight(val: &str) -> Option<u16> {
    let t = val.trim();
    if t.eq_ignore_ascii_case("normal") {
        return Some(400);
    }
    if t.eq_ignore_ascii_case("bold") {
        return Some(700);
    }
    if let Ok(n) = t.parse::<f32>()
        && n.is_finite()
        && (1.0..=1000.0).contains(&n)
    {
        let rounded = ((n / 100.0).round() as u16).saturating_mul(100);
        return Some(rounded.clamp(100, 900));
    }
    None
}

fn parse_css_style(val: &str) -> Option<bool> {
    let t = val.trim();
    if t.eq_ignore_ascii_case("italic") || t.eq_ignore_ascii_case("oblique") {
        Some(true)
    } else if t.eq_ignore_ascii_case("normal") {
        Some(false)
    } else {
        None
    }
}

fn parse_css_family_list(val: &str) -> Vec<String> {
    split_css_respecting_quotes_and_parens(val, ',')
        .into_iter()
        .map(unquote_css_token)
        .filter(|s| !s.is_empty())
        .collect()
}

fn find_matching_brace(s: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut prev_escape = false;
    for (rel, ch) in s[open_idx..].char_indices() {
        if prev_escape {
            prev_escape = false;
            continue;
        }
        if ch == '\\' && quote.is_some() {
            prev_escape = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '{' => depth = depth.saturating_add(1),
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(open_idx + rel);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.len() > h.len() {
        return None;
    }
    h.windows(n.len()).position(|w| w.eq_ignore_ascii_case(n))
}

fn find_closing_paren(s: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut prev_escape = false;
    for (idx, ch) in s.char_indices() {
        if prev_escape {
            prev_escape = false;
            continue;
        }
        if ch == '\\' && quote.is_some() {
            prev_escape = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            ')' => return Some(idx),
            _ => {}
        }
    }
    None
}

fn extract_url_data_base64(src_val: &str, remaining_budget: usize) -> Vec<Vec<u8>> {
    let mut decoded_list = Vec::new();
    for item in split_css_respecting_quotes_and_parens(src_val, ',') {
        let trimmed = item.trim();
        let Some(url_pos) = find_ascii_ci(trimmed, "url(") else {
            continue;
        };
        let after_open = &trimmed[url_pos + 4..];
        let Some(close_rel) = find_closing_paren(after_open) else {
            continue;
        };
        let inner = unquote_css_token(&after_open[..close_rel]);
        if inner
            .as_bytes()
            .get(..5)
            .is_none_or(|p| !p.eq_ignore_ascii_case(b"data:"))
        {
            // Strictly ignore external files, http(s), relative paths, etc.
            continue;
        }
        let Some(b64_pos) = find_ascii_ci(&inner, ";base64,") else {
            continue;
        };
        let payload = inner[b64_pos + 8..].trim();
        let max_b64_for_face = (crate::font::MAX_FONT_BYTES / 3 + 2) * 4;
        let max_b64_for_budget = (remaining_budget / 3 + 2) * 4;
        if payload.len() > max_b64_for_face.min(max_b64_for_budget) {
            continue;
        }
        let clean: String = payload
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect();
        let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(clean.as_bytes()) else {
            continue;
        };
        if decoded.is_empty()
            || decoded.len() > crate::font::MAX_FONT_BYTES
            || decoded.len() > remaining_budget
        {
            continue;
        }
        decoded_list.push(decoded);
    }
    decoded_list
}

fn collect_style_text(doc: &roxmltree::Document<'_>) -> String {
    let mut css = String::new();
    for node in doc.descendants() {
        if node.has_tag_name("style") {
            for child in node.children() {
                if child.is_text()
                    && let Some(t) = child.text()
                {
                    css.push_str(t);
                    css.push('\n');
                }
            }
        }
    }
    strip_css_comments(&css)
}

fn extract_embedded_svg_fonts(css: &str) -> Vec<EmbeddedSvgFont> {
    let mut out = Vec::new();
    let mut total_bytes = 0usize;
    let mut rest = css;
    while !rest.is_empty() && out.len() < MAX_SVG_EMBEDDED_FONTS {
        let Some(at_pos) = find_ascii_ci(rest, "@font-face") else {
            break;
        };
        let after_at = &rest[at_pos + 10..];
        let trimmed_start = after_at.trim_start();
        if !trimmed_start.starts_with('{') {
            rest = after_at;
            continue;
        }
        let open_idx = after_at.len() - trimmed_start.len();
        let Some(close_idx) = find_matching_brace(after_at, open_idx) else {
            break;
        };
        let block = &after_at[open_idx + 1..close_idx];
        rest = &after_at[close_idx + 1..];

        let mut css_family: Option<String> = None;
        let mut css_weight: Option<u16> = None;
        let mut css_italic: Option<bool> = None;
        let mut src_vals: Vec<&str> = Vec::new();

        for decl in split_css_respecting_quotes_and_parens(block, ';') {
            let Some((prop, val)) = decl.split_once(':') else {
                continue;
            };
            let prop = prop.trim();
            if prop.eq_ignore_ascii_case("font-family") {
                let fam = unquote_css_token(val);
                if !fam.is_empty() {
                    css_family = Some(fam);
                }
            } else if prop.eq_ignore_ascii_case("font-weight") {
                css_weight = parse_css_weight(val);
            } else if prop.eq_ignore_ascii_case("font-style") {
                css_italic = parse_css_style(val);
            } else if prop.eq_ignore_ascii_case("src") {
                src_vals.push(val);
            }
        }

        for src_val in src_vals {
            if out.len() >= MAX_SVG_EMBEDDED_FONTS {
                break;
            }
            let remaining = MAX_SVG_EMBEDDED_FONT_TOTAL_BYTES.saturating_sub(total_bytes);
            if remaining == 0 {
                break;
            }
            for decoded in extract_url_data_base64(src_val, remaining) {
                if out.len() >= MAX_SVG_EMBEDDED_FONTS {
                    break;
                }
                let Ok(faces) = crate::font::font_collection_info(&decoded) else {
                    continue;
                };
                total_bytes = total_bytes.saturating_add(decoded.len());
                out.push(EmbeddedSvgFont {
                    bytes: Arc::from(decoded),
                    css_family: css_family.clone(),
                    css_weight,
                    css_italic,
                    faces,
                });
                break;
            }
        }
    }
    out
}

#[derive(Default, Clone)]
struct CssFontProps {
    families: Option<Vec<String>>,
    weight: Option<u16>,
    italic: Option<bool>,
}

impl CssFontProps {
    fn apply_decl(&mut self, prop: &str, val: &str) {
        let prop = prop.trim();
        if prop.eq_ignore_ascii_case("font-family") {
            let list = parse_css_family_list(val);
            if !list.is_empty() {
                self.families = Some(list);
            }
        } else if prop.eq_ignore_ascii_case("font-weight") {
            if let Some(w) = parse_css_weight(val) {
                self.weight = Some(w);
            }
        } else if prop.eq_ignore_ascii_case("font-style") {
            if let Some(it) = parse_css_style(val) {
                self.italic = Some(it);
            }
        } else if prop.eq_ignore_ascii_case("font") {
            self.apply_font_shorthand(val);
        }
    }

    fn apply_font_shorthand(&mut self, val: &str) {
        fn token_looks_like_size(token: &str) -> bool {
            token.as_bytes().first().is_some_and(|b| b.is_ascii_digit())
                || (token.starts_with('.')
                    && token.as_bytes().get(1).is_some_and(|b| b.is_ascii_digit()))
                || matches!(
                    token.to_ascii_lowercase().as_str(),
                    "xx-small"
                        | "x-small"
                        | "small"
                        | "medium"
                        | "large"
                        | "x-large"
                        | "xx-large"
                        | "smaller"
                        | "larger"
                )
        }

        fn is_shorthand_preamble_keyword(token: &str) -> bool {
            matches!(
                token.to_ascii_lowercase().as_str(),
                "normal"
                    | "italic"
                    | "oblique"
                    | "small-caps"
                    | "bold"
                    | "bolder"
                    | "lighter"
                    | "ultra-condensed"
                    | "extra-condensed"
                    | "condensed"
                    | "semi-condensed"
                    | "semi-expanded"
                    | "expanded"
                    | "extra-expanded"
                    | "ultra-expanded"
            )
        }

        fn has_following_size(mut rest: &str) -> bool {
            while !rest.is_empty() {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                let tok = &rest[..end];
                if token_looks_like_size(tok) {
                    return true;
                }
                if !is_shorthand_preamble_keyword(tok) {
                    return false;
                }
                rest = rest[end..].trim_start();
            }
            false
        }

        // Split tokens up to the font-size (digit or leading dot + digit), then
        // everything after font-size[/line-height] is font-family.
        let mut rest = val.trim();
        let mut weight: Option<u16> = None;
        let mut italic: Option<bool> = None;
        while !rest.is_empty() {
            let token_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let token = &rest[..token_end];
            let after = rest[token_end..].trim_start();
            // A bare numeric font-weight (e.g. `700` in `font: 700 16px "Brand"`)
            // precedes the font-size token and must not be mistaken for font-size.
            if weight.is_none()
                && let Some(w) = parse_css_weight(token)
                && has_following_size(after)
            {
                weight = Some(w);
                rest = after;
                continue;
            }
            if token_looks_like_size(token) {
                if let Some(w) = weight {
                    self.weight = Some(w);
                }
                if let Some(it) = italic {
                    self.italic = Some(it);
                }
                let mut family_rest = after;
                if let Some(after_slash) = family_rest.strip_prefix('/') {
                    let after_slash = after_slash.trim_start();
                    let lh_end = after_slash
                        .find(char::is_whitespace)
                        .unwrap_or(after_slash.len());
                    family_rest = after_slash[lh_end..].trim_start();
                }
                let fams = parse_css_family_list(family_rest);
                if !fams.is_empty() {
                    self.families = Some(fams);
                }
                return;
            }
            if let Some(it) = parse_css_style(token) {
                italic = Some(it);
            } else if let Some(w) = parse_css_weight(token) {
                weight = Some(w);
            }
            rest = after;
        }
    }

    fn merge_from(&mut self, other: &Self) {
        if let Some(f) = &other.families {
            self.families = Some(f.clone());
        }
        if let Some(w) = other.weight {
            self.weight = Some(w);
        }
        if let Some(it) = other.italic {
            self.italic = Some(it);
        }
    }
}

struct CssRule {
    tag: Option<String>,
    class: Option<String>,
    id: Option<String>,
    specificity: u32,
    order: usize,
    props: CssFontProps,
}

struct SimpleSelector {
    tag: Option<String>,
    class: Option<String>,
    id: Option<String>,
    specificity: u32,
}

fn parse_simple_selector(sel: &str) -> Option<SimpleSelector> {
    let s = sel.trim();
    if s.is_empty() || s.contains(char::is_whitespace) || s.contains(['>', '+', '~', '[']) {
        return None;
    }
    if s == "*" {
        return Some(SimpleSelector {
            tag: None,
            class: None,
            id: None,
            specificity: 0,
        });
    }
    if let Some((tag, id)) = s.split_once('#') {
        if id.is_empty() || id.contains('.') {
            return None;
        }
        let tag_opt = (!tag.is_empty()).then(|| tag.to_owned());
        let specificity = 100 + u32::from(tag_opt.is_some());
        return Some(SimpleSelector {
            tag: tag_opt,
            class: None,
            id: Some(id.to_owned()),
            specificity,
        });
    }
    if let Some((tag, class)) = s.split_once('.') {
        if class.is_empty() || class.contains('.') {
            return None;
        }
        let tag_opt = (!tag.is_empty()).then(|| tag.to_owned());
        let specificity = 10 + u32::from(tag_opt.is_some());
        return Some(SimpleSelector {
            tag: tag_opt,
            class: Some(class.to_owned()),
            id: None,
            specificity,
        });
    }
    Some(SimpleSelector {
        tag: Some(s.to_owned()),
        class: None,
        id: None,
        specificity: 1,
    })
}

fn parse_css_rules(css: &str) -> Vec<CssRule> {
    let mut rules = Vec::new();
    let mut pos = 0usize;
    let mut order = 0usize;
    while pos < css.len() {
        let rest = &css[pos..];
        let Some(open_rel) = rest.find('{') else {
            break;
        };
        let raw_header = &rest[..open_rel];
        let header = split_css_respecting_quotes_and_parens(raw_header, ';')
            .last()
            .copied()
            .unwrap_or(raw_header)
            .trim();
        let open_abs = pos + open_rel;
        let Some(close_abs) = find_matching_brace(css, open_abs) else {
            break;
        };
        let body = &css[open_abs + 1..close_abs];
        pos = close_abs + 1;
        if header.starts_with('@') {
            continue;
        }
        let mut props = CssFontProps::default();
        for decl in split_css_respecting_quotes_and_parens(body, ';') {
            if let Some((p, v)) = decl.split_once(':') {
                props.apply_decl(p, v);
            }
        }
        if props.families.is_none() && props.weight.is_none() && props.italic.is_none() {
            continue;
        }
        for sel in header.split(',') {
            if let Some(s) = parse_simple_selector(sel) {
                order += 1;
                rules.push(CssRule {
                    tag: s.tag,
                    class: s.class,
                    id: s.id,
                    specificity: s.specificity,
                    order,
                    props: props.clone(),
                });
            }
        }
    }
    rules
}

fn rule_matches(rule: &CssRule, node: roxmltree::Node<'_, '_>) -> bool {
    if let Some(tag) = &rule.tag
        && !node.tag_name().name().eq_ignore_ascii_case(tag)
    {
        return false;
    }
    if let Some(id) = &rule.id
        && node.attribute("id") != Some(id.as_str())
    {
        return false;
    }
    if let Some(cls) = &rule.class {
        let has_cls = node
            .attribute("class")
            .is_some_and(|attr| attr.split_whitespace().any(|c| c == cls));
        if !has_cls {
            return false;
        }
    }
    true
}

fn node_font_props(
    node: roxmltree::Node<'_, '_>,
    inherited: &CssFontProps,
    rules: &[CssRule],
) -> CssFontProps {
    let mut out = inherited.clone();
    let mut matching: Vec<&CssRule> = rules.iter().filter(|r| rule_matches(r, node)).collect();
    matching.sort_by_key(|r| (r.specificity, r.order));
    for r in matching {
        out.merge_from(&r.props);
    }
    for attr in ["font-family", "font-weight", "font-style", "font"] {
        if let Some(val) = node.attribute(attr) {
            out.apply_decl(attr, val);
        }
    }
    if let Some(style_attr) = node.attribute("style") {
        let cleaned = strip_css_comments(style_attr);
        for decl in split_css_respecting_quotes_and_parens(&cleaned, ';') {
            if let Some((p, v)) = decl.split_once(':') {
                out.apply_decl(p, v);
            }
        }
    }
    out
}

fn embedded_family_set(embedded: &[EmbeddedSvgFont]) -> HashSet<String> {
    let mut set = HashSet::new();
    for ef in embedded {
        if let Some(css_fam) = &ef.css_family {
            set.insert(css_fam.trim().to_ascii_lowercase());
        }
        for (_, info, aliases) in &ef.faces {
            set.insert(info.family.trim().to_ascii_lowercase());
            for alias in aliases {
                set.insert(alias.trim().to_ascii_lowercase());
            }
        }
    }
    set
}

fn collect_raw_text_font_lists(
    doc: &roxmltree::Document<'_>,
    rules: &[CssRule],
) -> Vec<(Vec<String>, u16, bool)> {
    let mut out = Vec::new();
    fn walk(
        node: roxmltree::Node<'_, '_>,
        inherited: &CssFontProps,
        rules: &[CssRule],
        in_text: bool,
        out: &mut Vec<(Vec<String>, u16, bool)>,
    ) {
        if !node.is_element() && !node.is_root() {
            return;
        }
        let props = if node.is_element() {
            node_font_props(node, inherited, rules)
        } else {
            inherited.clone()
        };
        let is_text = node.has_tag_name("text");
        let is_tspan = node.has_tag_name("tspan");
        if (is_text || (in_text && is_tspan))
            && let Some(families) = &props.families
        {
            let has_direct_text = node
                .children()
                .any(|c| c.is_text() && c.text().is_some_and(|t| !t.trim().is_empty()));
            let has_tspan_child = node.children().any(|c| c.has_tag_name("tspan"));
            if has_direct_text || !has_tspan_child {
                out.push((
                    families.clone(),
                    props.weight.unwrap_or(400),
                    props.italic.unwrap_or(false),
                ));
            }
        }
        let next_in_text = in_text || is_text;
        for child in node.children() {
            walk(child, &props, rules, next_in_text, out);
        }
    }
    walk(doc.root(), &CssFontProps::default(), rules, false, &mut out);
    out
}

/// Extract every CSS `font-family` fallback list used by `<text>` / `<tspan>`
/// elements in `bytes`, preserving CSS order and excluding CSS generics,
/// `"Inter"`, and families already satisfied by valid `@font-face` `data:`
/// URIs embedded in the SVG.
#[must_use]
pub fn svg_used_font_lists(bytes: &[u8]) -> Vec<SvgFontListUse> {
    if !svg_has_text(bytes) {
        return Vec::new();
    }
    let Ok(source) = std::str::from_utf8(bytes) else {
        return Vec::new();
    };
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        nodes_limit: u32::try_from(MAX_SVG_ELEMENTS.saturating_mul(4)).unwrap_or(u32::MAX),
        ..roxmltree::ParsingOptions::default()
    };
    let Ok(doc) = roxmltree::Document::parse_with_options(source, options) else {
        return Vec::new();
    };
    let css = collect_style_text(&doc);
    let embedded = extract_embedded_svg_fonts(&css);
    let embedded_families = embedded_family_set(&embedded);
    let rules = parse_css_rules(&css);
    let raw_lists = collect_raw_text_font_lists(&doc, &rules);

    let mut out: Vec<SvgFontListUse> = Vec::new();
    for (raw_families, weight, italic) in raw_lists {
        let mut filtered = Vec::new();
        let mut has_svg_fallback = false;
        for fam in raw_families {
            let lower = fam.trim().to_ascii_lowercase();
            if is_css_generic_or_inter(&fam) {
                break;
            }
            if embedded_families.contains(&lower) {
                has_svg_fallback = true;
                break;
            }
            if !filtered
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(&fam))
            {
                filtered.push(fam);
            }
        }
        if filtered.is_empty() {
            continue;
        }
        let item = SvgFontListUse {
            families: filtered,
            weight,
            italic,
            has_svg_fallback,
        };
        if !out.iter().any(|existing| {
            existing.weight == item.weight
                && existing.italic == item.italic
                && existing.has_svg_fallback == item.has_svg_fallback
                && existing.families.len() == item.families.len()
                && existing
                    .families
                    .iter()
                    .zip(&item.families)
                    .all(|(a, b)| a.eq_ignore_ascii_case(b))
        }) {
            out.push(item);
        }
    }
    out
}

/// Extract every external non-Inter, non-generic font face referenced by
/// `<text>` / `<tspan>` elements in `bytes`, excluding families already
/// satisfied by valid `@font-face` `data:` URIs embedded in the SVG.
#[must_use]
pub fn svg_used_fonts(bytes: &[u8]) -> Vec<SvgFontUse> {
    let mut out: Vec<SvgFontUse> = Vec::new();
    for list in svg_used_font_lists(bytes) {
        for family in list.families {
            if !out.iter().any(|existing| {
                existing.family.eq_ignore_ascii_case(&family)
                    && existing.weight == list.weight
                    && existing.italic == list.italic
            }) {
                out.push(SvgFontUse {
                    family,
                    weight: list.weight,
                    italic: list.italic,
                });
            }
        }
    }
    out
}

fn push_case_aliases_for_face(
    db: &mut fontdb::Database,
    info: &fontdb::FaceInfo,
    svg_ref_families: &[String],
) {
    let mut extra_families: Vec<(String, fontdb::Language)> = Vec::new();
    for req in svg_ref_families {
        let matches_ci = info
            .families
            .iter()
            .any(|(f, _)| f.eq_ignore_ascii_case(req));
        let matches_exact = info.families.iter().any(|(f, _)| f == req);
        if matches_ci && !matches_exact && !extra_families.iter().any(|(f, _)| f == req) {
            extra_families.push((req.clone(), fontdb::Language::English_UnitedStates));
        }
    }
    if !extra_families.is_empty() {
        let mut alias_info = info.clone();
        alias_info.families = extra_families;
        db.push_face_info(alias_info);
    }
}

fn load_embedded_svg_fonts(
    db: &mut fontdb::Database,
    embedded: &[EmbeddedSvgFont],
    svg_ref_families: &[String],
    loaded_svg_faces: &mut HashSet<(String, u16, bool)>,
    loaded_families: &mut HashSet<String>,
) {
    for ef in embedded {
        let src: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(Arc::clone(&ef.bytes));
        let ids = db.load_font_source(fontdb::Source::Binary(src));
        for id in ids {
            let Some(info) = db.face(id).cloned() else {
                continue;
            };
            let italic = info.style != fontdb::Style::Normal;
            for (fam, _) in &info.families {
                let lower = fam.trim().to_ascii_lowercase();
                loaded_svg_faces.insert((lower.clone(), info.weight.0, italic));
                loaded_families.insert(lower);
            }
            push_case_aliases_for_face(db, &info, svg_ref_families);

            if let Some(css_fam) = &ef.css_family {
                let css_weight = ef.css_weight.unwrap_or(info.weight.0);
                let css_italic = ef.css_italic.unwrap_or(italic);
                let lower = css_fam.trim().to_ascii_lowercase();
                loaded_svg_faces.insert((lower.clone(), css_weight, css_italic));
                loaded_families.insert(lower);

                let mut alias_info = info.clone();
                let mut families = vec![(css_fam.clone(), fontdb::Language::English_UnitedStates)];
                for req in svg_ref_families {
                    if req.eq_ignore_ascii_case(css_fam) && req != css_fam {
                        families.push((req.clone(), fontdb::Language::English_UnitedStates));
                    }
                }
                alias_info.families = families;
                if let Some(w) = ef.css_weight {
                    alias_info.weight = fontdb::Weight(w);
                }
                if let Some(it) = ef.css_italic {
                    alias_info.style = if it {
                        fontdb::Style::Italic
                    } else {
                        fontdb::Style::Normal
                    };
                }
                db.push_face_info(alias_info);
            }
        }
    }
}

fn push_alias_for_face(
    db: &mut fontdb::Database,
    info: &fontdb::FaceInfo,
    alias: &str,
    svg_ref_families: &[String],
    skip_existing: bool,
) {
    let mut extra_families: Vec<(String, fontdb::Language)> = Vec::new();
    let already_has = |name: &str| skip_existing && info.families.iter().any(|(f, _)| f == name);
    if !already_has(alias) {
        extra_families.push((alias.to_owned(), fontdb::Language::English_UnitedStates));
    }
    for req in svg_ref_families {
        if req.eq_ignore_ascii_case(alias)
            && !already_has(req)
            && !extra_families.iter().any(|(f, _)| f == req)
        {
            extra_families.push((req.clone(), fontdb::Language::English_UnitedStates));
        }
    }
    if !extra_families.is_empty() {
        let mut alias_info = info.clone();
        alias_info.families = extra_families;
        db.push_face_info(alias_info);
    }
}

fn load_extra_svg_fonts(
    db: &mut fontdb::Database,
    fonts: &SvgFontSet,
    svg_ref_families: &[String],
    loaded_svg_faces: &HashSet<(String, u16, bool)>,
    loaded_families: &mut HashSet<String>,
) {
    let mut course_families: HashSet<String> = HashSet::new();
    let course_iter = fonts.course_fonts.iter().map(|b| (None, b)).chain(
        fonts
            .course_font_aliases
            .iter()
            .map(|(a, b)| (Some(a.as_str()), b)),
    );
    for (alias, course_bytes) in course_iter {
        if crate::font::font_collection_info(course_bytes).is_err() {
            continue;
        }
        let alias_trimmed = alias.map(str::trim).filter(|s| !s.is_empty());
        let src: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(Arc::clone(course_bytes));
        let ids = db.load_font_source(fontdb::Source::Binary(src));
        for id in ids {
            let Some(info) = db.face(id).cloned() else {
                continue;
            };
            let italic = info.style != fontdb::Style::Normal;
            let internal_shadowed = info.families.iter().any(|(fam, _)| {
                loaded_svg_faces.contains(&(fam.trim().to_ascii_lowercase(), info.weight.0, italic))
            });
            let alias_shadowed = alias_trimmed.is_some_and(|a| {
                loaded_svg_faces.contains(&(a.to_ascii_lowercase(), info.weight.0, italic))
            });
            if internal_shadowed {
                db.remove_face(id);
            } else {
                for (fam, _) in &info.families {
                    course_families.insert(fam.trim().to_ascii_lowercase());
                }
                push_case_aliases_for_face(db, &info, svg_ref_families);
            }
            if let Some(alias_name) = alias_trimmed
                && !alias_shadowed
            {
                course_families.insert(alias_name.to_ascii_lowercase());
                push_alias_for_face(db, &info, alias_name, svg_ref_families, !internal_shadowed);
            }
        }
    }
    loaded_families.extend(course_families);

    let system_iter = fonts.system_fonts.iter().map(|b| (None, b)).chain(
        fonts
            .system_font_aliases
            .iter()
            .map(|(a, b)| (Some(a.as_str()), b)),
    );
    for (alias, sys_bytes) in system_iter {
        if crate::font::font_collection_info(sys_bytes).is_err() {
            continue;
        }
        let alias_trimmed = alias.map(str::trim).filter(|s| !s.is_empty());
        let src: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(Arc::clone(sys_bytes));
        let ids = db.load_font_source(fontdb::Source::Binary(src));
        for id in ids {
            let Some(info) = db.face(id).cloned() else {
                continue;
            };
            let internal_shadowed = info
                .families
                .iter()
                .any(|(fam, _)| loaded_families.contains(&fam.trim().to_ascii_lowercase()));
            let alias_shadowed =
                alias_trimmed.is_some_and(|a| loaded_families.contains(&a.to_ascii_lowercase()));
            if internal_shadowed {
                db.remove_face(id);
            } else {
                push_case_aliases_for_face(db, &info, svg_ref_families);
            }
            if let Some(alias_name) = alias_trimmed
                && !alias_shadowed
            {
                push_alias_for_face(db, &info, alias_name, svg_ref_families, !internal_shadowed);
            }
        }
    }
}

fn build_svg_fontdb(bytes: &[u8], fonts: Option<&SvgFontSet>) -> Option<Arc<fontdb::Database>> {
    let source = std::str::from_utf8(bytes).ok()?;
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        nodes_limit: u32::try_from(MAX_SVG_ELEMENTS.saturating_mul(4)).unwrap_or(u32::MAX),
        ..roxmltree::ParsingOptions::default()
    };
    let doc = roxmltree::Document::parse_with_options(source, options).ok()?;
    let css = collect_style_text(&doc);
    let embedded = extract_embedded_svg_fonts(&css);
    let has_extra = fonts.is_some_and(|f| !f.is_empty());
    if embedded.is_empty() && !has_extra {
        return None;
    }

    let rules = parse_css_rules(&css);
    let mut svg_ref_families: Vec<String> = Vec::new();
    for (fams, _, _) in collect_raw_text_font_lists(&doc, &rules) {
        for fam in fams {
            if !is_css_generic_or_inter(&fam) && !svg_ref_families.contains(&fam) {
                svg_ref_families.push(fam);
            }
        }
    }

    let mut db = fontdb::Database::new();
    let mut loaded_svg_faces: HashSet<(String, u16, bool)> = HashSet::new();
    let mut loaded_families: HashSet<String> = HashSet::new();

    load_embedded_svg_fonts(
        &mut db,
        &embedded,
        &svg_ref_families,
        &mut loaded_svg_faces,
        &mut loaded_families,
    );

    if let Some(fonts) = fonts {
        load_extra_svg_fonts(
            &mut db,
            fonts,
            &svg_ref_families,
            &loaded_svg_faces,
            &mut loaded_families,
        );
    }

    for face in [INTER_REGULAR, INTER_BOLD, INTER_ITALIC, INTER_BOLD_ITALIC] {
        db.load_font_data(face.to_vec());
    }
    db.set_serif_family(BUNDLED_FAMILY);
    db.set_sans_serif_family(BUNDLED_FAMILY);
    db.set_monospace_family(BUNDLED_FAMILY);
    db.set_cursive_family(BUNDLED_FAMILY);
    db.set_fantasy_family(BUNDLED_FAMILY);

    Some(Arc::new(db))
}

fn map_parse_error(error: usvg::Error) -> MediaError {
    match error {
        usvg::Error::ElementsLimitReached => MediaError::SvgTooComplex {
            count: MAX_SVG_ELEMENTS.saturating_add(1),
            max: MAX_SVG_ELEMENTS,
        },
        other => MediaError::Corrupt(format!("invalid SVG: {other}")),
    }
}

/// The characters of text under `<text>` elements, read without shaping them,
/// counted as drawn: a `<use>` adds its target's text once per reference, so
/// nested references cannot multiply text past the cap unseen. Anything the
/// count cannot bound (an unreadable file, `tref`, text inside an element
/// usvg may draw many times, a reference it cannot resolve, deep nesting)
/// counts as over the cap.
fn text_chars(bytes: &[u8]) -> usize {
    const UNBOUNDED: usize = MAX_SVG_TEXT_CHARS.saturating_add(1);
    let Ok(source) = std::str::from_utf8(bytes) else {
        return UNBOUNDED;
    };
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        nodes_limit: u32::try_from(MAX_SVG_ELEMENTS.saturating_mul(4)).unwrap_or(u32::MAX),
        ..roxmltree::ParsingOptions::default()
    };
    let Ok(doc) = roxmltree::Document::parse_with_options(source, options) else {
        return UNBOUNDED;
    };
    // No text, nothing to shape.
    if !doc.descendants().any(|n| n.has_tag_name("text")) {
        return 0;
    }
    // `tref` copies another element's text, and patterns, markers, clip paths
    // and masks may be drawn once per element that uses them.
    let repeated = |n: &roxmltree::Node<'_, '_>| {
        ["pattern", "marker", "clipPath", "mask"]
            .iter()
            .any(|t| n.has_tag_name(*t))
    };
    if doc.descendants().any(|n| {
        n.has_tag_name("tref")
            || (n.has_tag_name("text") && n.ancestors().skip(1).any(|a| repeated(&a)))
    }) {
        return UNBOUNDED;
    }
    // The first element with an id wins, as usvg looks it up.
    let mut ids: HashMap<&str, roxmltree::Node<'_, '_>> = HashMap::new();
    for n in doc.descendants() {
        if let Some(id) = n.attribute("id") {
            ids.entry(id).or_insert(n);
        }
    }
    let mut counter = TextCounter {
        ids,
        done: HashMap::new(),
        busy: HashSet::new(),
        has_text: doc.descendants().any(|n| n.has_tag_name("text")),
        exceeded: false,
    };
    let total = counter.count(doc.root(), false, 0);
    if counter.exceeded { UNBOUNDED } else { total }
}

/// Deepest nesting the count follows, child elements and `<use>` hops alike.
const MAX_TEXT_COUNT_DEPTH: usize = 256;

/// The id a `href` names, read as usvg reads it: surrounding whitespace
/// trimmed, then `#`, then the id up to the first whitespace.
fn href_id(href: &str) -> Option<&str> {
    let id = href.trim().strip_prefix('#')?;
    id.split(char::is_whitespace)
        .next()
        .filter(|id| !id.is_empty())
}

/// [`text_chars`]'s walk: per element (and whether it sits in a `<text>`), the
/// text it draws, cached; an element already being counted (a reference
/// cycle, which usvg drops) counts nothing.
struct TextCounter<'a, 'input> {
    ids: HashMap<&'a str, roxmltree::Node<'a, 'input>>,
    done: HashMap<(roxmltree::NodeId, bool), usize>,
    busy: HashSet<(roxmltree::NodeId, bool)>,
    /// Whether the document has any `<text>`.
    has_text: bool,
    /// Set when the walk cannot count safely (too deep, or a reference to text
    /// it cannot resolve); the SVG is then refused.
    exceeded: bool,
}

impl<'a, 'input> TextCounter<'a, 'input> {
    fn count(&mut self, node: roxmltree::Node<'a, 'input>, in_text: bool, depth: usize) -> usize {
        if self.exceeded {
            return 0;
        }
        if depth > MAX_TEXT_COUNT_DEPTH {
            self.exceeded = true;
            return 0;
        }
        if node.is_text() {
            return if in_text {
                node.text().map_or(0, |t| t.chars().count())
            } else {
                0
            };
        }
        let key = (node.id(), in_text);
        if let Some(n) = self.done.get(&key) {
            return *n;
        }
        if !self.busy.insert(key) {
            return 0;
        }
        let in_text = in_text || node.has_tag_name("text");
        let mut total = 0usize;
        if node.has_tag_name("use") {
            let href = node
                .attribute("href")
                .or_else(|| node.attribute(("http://www.w3.org/1999/xlink", "href")));
            match href
                .and_then(href_id)
                .and_then(|id| self.ids.get(id).copied())
            {
                Some(target) => {
                    total =
                        total.saturating_add(self.count(target, false, depth.saturating_add(1)));
                }
                // A reference this count cannot follow may still draw text.
                None if href.is_some() && self.has_text => self.exceeded = true,
                None => {}
            }
        }
        for child in node.children() {
            if total > MAX_SVG_TEXT_CHARS {
                break;
            }
            total = total.saturating_add(self.count(child, in_text, depth.saturating_add(1)));
        }
        self.busy.remove(&key);
        if self.exceeded {
            return 0;
        }
        self.done.insert(key, total);
        total
    }
}

/// Count every group, shape, image and text node, stopping at the cap.
fn count_nodes(tree: &Tree) -> usize {
    let mut count = 0usize;
    let mut stack = vec![tree.root()];
    while let Some(group) = stack.pop() {
        for node in group.children() {
            count = count.saturating_add(1);
            if count > MAX_SVG_ELEMENTS {
                return count;
            }
            match node {
                usvg::Node::Group(child) => stack.push(child),
                // Shaped text counts its glyph outlines too.
                usvg::Node::Text(text) => stack.push(text.flattened()),
                _ => {}
            }
        }
    }
    count
}

/// The SVG's natural size from its `width`, `height` and `viewBox`.
///
/// Returns `None` for oversized, malformed or dimensionless SVGs.
#[must_use]
pub fn svg_natural_size(bytes: &[u8]) -> Option<(f32, f32)> {
    let tree = parse(bytes, &Limits::default()).ok()?;
    let size = tree.size();
    let (width, height) = (size.width(), size.height());
    if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
        Some((width, height))
    } else {
        None
    }
}

/// Rasterise an SVG to exactly `target_px`, limited by `limits`.
///
/// The target is clamped to the pixel cap rather than rejected: a huge drawn
/// size still produces the largest safe image. Bytes, element count and output
/// size are capped; external `<image>` references are dropped.
///
/// # Errors
/// Returns [`MediaError`] when the file is too large, malformed, has too many
/// elements, or the requested output cannot be allocated.
pub fn decode_svg(
    bytes: &[u8],
    target_px: (u32, u32),
    limits: &Limits,
) -> Result<Rgba8Image, MediaError> {
    decode_svg_with_fonts(bytes, target_px, limits, &SvgFontSet::default())
}

/// Rasterise an SVG to exactly `target_px`, limited by `limits`, resolving
/// `<text>` fonts in strict priority order: SVG `@font-face` `data:` URIs,
/// `fonts.course_fonts`, `fonts.system_fonts`, and bundled Inter.
///
/// # Errors
/// Returns [`MediaError`] when the file is too large, malformed, has too many
/// elements, or the requested output cannot be allocated.
pub fn decode_svg_with_fonts(
    bytes: &[u8],
    target_px: (u32, u32),
    limits: &Limits,
    fonts: &SvgFontSet,
) -> Result<Rgba8Image, MediaError> {
    let tree = parse_with_fonts(bytes, limits, Some(fonts))?;
    let size = tree.size();
    let natural_w = size.width();
    let natural_h = size.height();
    if !natural_w.is_finite() || !natural_h.is_finite() || natural_w <= 0.0 || natural_h <= 0.0 {
        return Err(MediaError::Corrupt("SVG has an invalid size".to_string()));
    }

    let (width, height) = clamp_target(target_px, limits)?;

    let mut pixmap = Pixmap::new(width, height).ok_or(MediaError::TooLarge { width, height })?;
    let transform = resvg::tiny_skia::Transform::from_scale(
        width as f32 / natural_w,
        height as f32 / natural_h,
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let pixels = pixmap.take_demultiplied();
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if pixels.len() != expected {
        return Err(MediaError::Corrupt(
            "SVG rasteriser returned an unexpected buffer size".to_string(),
        ));
    }

    Ok(Rgba8Image {
        width,
        height,
        pixels,
    })
}

/// Clamp a requested raster size to the configured pixel limits.
fn clamp_target(target: (u32, u32), limits: &Limits) -> Result<(u32, u32), MediaError> {
    let max_width = limits.max_width.max(1);
    let max_height = limits.max_height.max(1);
    let mut width = target.0.max(1).min(max_width);
    let mut height = target.1.max(1).min(max_height);

    let max_bytes = limits.max_decoded_bytes.max(4);
    let mut bytes = (width as u64)
        .saturating_mul(height as u64)
        .saturating_mul(4);
    if bytes > max_bytes {
        // Walk down proportionally until the buffer fits. Integer division is
        // enough: at most a few dozen steps for realistic limits.
        let ratio = (max_bytes as f64 / bytes as f64).sqrt();
        width = ((width as f64 * ratio).floor() as u32).max(1);
        height = ((height as f64 * ratio).floor() as u32).max(1);
        bytes = (width as u64)
            .saturating_mul(height as u64)
            .saturating_mul(4);
        while bytes > max_bytes {
            if width >= height && width > 1 {
                width -= 1;
            } else if height > 1 {
                height -= 1;
            } else {
                return Err(MediaError::TooLarge { width, height });
            }
            bytes = (width as u64)
                .saturating_mul(height as u64)
                .saturating_mul(4);
        }
    }

    Ok((width, height))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let pixels: Vec<u8> = std::iter::repeat_n([0, 200, 0, 255], (width * height) as usize)
            .flatten()
            .collect();
        crate::encode_png_rgba(width, height, &pixels).unwrap()
    }

    /// A PNG whose header claims `width` × `height` (the CRC is fixed up).
    fn png_claiming(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = png(1, 1);
        bytes[16..20].copy_from_slice(&width.to_be_bytes());
        bytes[20..24].copy_from_slice(&height.to_be_bytes());
        let crc = crc32(&bytes[12..29]);
        bytes[29..33].copy_from_slice(&crc.to_be_bytes());
        bytes
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffff_u32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    #[test]
    fn embedded_raster_images_draw_within_limits_only() {
        assert!(raster_within_limits(&png(4, 4)));
        assert!(!raster_within_limits(&png_claiming(100_000, 100_000)));
        assert!(!raster_within_limits(b"not an image"));

        use base64::Engine as _;
        let svg = |png: &[u8]| {
            format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"><image width=\"4\" height=\"4\" href=\"data:image/png;base64,{}\"/></svg>",
                base64::engine::general_purpose::STANDARD.encode(png)
            )
        };
        let shown = decode_svg(svg(&png(4, 4)).as_bytes(), (4, 4), &Limits::default()).unwrap();
        assert_eq!(&shown.pixels[0..4], &[0, 200, 0, 255]);
        let refused = decode_svg(
            svg(&png_claiming(100_000, 100_000)).as_bytes(),
            (4, 4),
            &Limits::default(),
        )
        .unwrap();
        assert_eq!(refused.pixels[3], 0, "the oversized image is not drawn");
    }

    #[test]
    fn m53_b22_svg_cumulative_raster_budget_caps_repeated_data_urls() {
        use base64::Engine as _;
        let encoded = base64::engine::general_purpose::STANDARD.encode(png(4, 4));
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"4\">\
             <image x=\"0\" y=\"0\" width=\"4\" height=\"4\" href=\"data:image/png;base64,{encoded}\"/>\
             <image x=\"4\" y=\"0\" width=\"4\" height=\"4\" href=\"data:image/png;base64,{encoded}\"/>\
             </svg>"
        );
        // Each 4x4 RGBA image is 64 bytes: one fits in 100 bytes, two (128 bytes) exceed it.
        let limits = Limits {
            max_width: 100,
            max_height: 100,
            max_decoded_bytes: 100,
        };
        let decoded = decode_svg(svg.as_bytes(), (8, 4), &limits).unwrap();
        assert_eq!(&decoded.pixels[0..4], &[0, 200, 0, 255]);
        assert_eq!(
            decoded.pixels[4 * 4 + 3],
            0,
            "second image exceeding cumulative budget must not draw"
        );
    }

    #[test]
    fn m53_b22_svg_rejects_nested_svg_data_url() {
        use base64::Engine as _;
        let inner = b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"><rect width=\"4\" height=\"4\" fill=\"#ff0000\"/></svg>";
        let encoded = base64::engine::general_purpose::STANDARD.encode(inner);
        let outer = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\">\
             <image width=\"4\" height=\"4\" href=\"data:image/svg+xml;base64,{encoded}\"/>\
             </svg>"
        );
        let decoded = decode_svg(outer.as_bytes(), (4, 4), &Limits::default()).unwrap();
        assert_eq!(decoded.pixels[3], 0, "nested SVG data URL must not render");
    }

    #[test]
    fn m53_b22_raster_format_and_bytes_rejects_u64_overflow() {
        let huge = Limits {
            max_width: u32::MAX,
            max_height: u32::MAX,
            max_decoded_bytes: u64::MAX,
        };
        assert_eq!(
            raster_format_and_bytes(&png_claiming(u32::MAX, u32::MAX), &huge),
            None
        );
    }

    #[test]
    fn text_draws_with_the_bundled_faces_whatever_family_it_names() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="30"><text x="2" y="24" font-family="ArialMT, Arial" font-size="24" fill="#000">45</text></svg>"##;
        let img = decode_svg(svg, (60, 30), &Limits::default()).unwrap();
        let inked = img.pixels.chunks(4).filter(|p| p[3] > 128).count();
        assert!(inked > 30, "the digits are drawn: {inked} pixels");

        let long = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"><text>{}</text></svg>",
            "x".repeat(MAX_SVG_TEXT_CHARS + 1)
        );
        assert!(text_chars(long.as_bytes()) > MAX_SVG_TEXT_CHARS);
        // Over the cap the SVG still loads, its text undrawn.
        let undrawn = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"60\" height=\"30\"><rect width=\"1\" height=\"1\"/><text x=\"2\" y=\"24\" font-size=\"24\">{}</text></svg>",
            "4".repeat(MAX_SVG_TEXT_CHARS + 1)
        );
        let img = decode_svg(undrawn.as_bytes(), (60, 30), &Limits::default()).unwrap();
        let inked = img.pixels.chunks(4).filter(|p| p[3] > 128).count();
        assert!(inked <= 1, "only the 1 px rect is drawn: {inked}");
        // References multiply the text they draw: 4^8 uses of 1 character.
        let mut nested = String::from("<defs><text id=\"l0\">x</text>");
        for level in 1..=8 {
            let prev = level - 1;
            nested.push_str(&format!("<g id=\"l{level}\">"));
            for _ in 0..4 {
                nested.push_str(&format!("<use href=\"#l{prev}\"/>"));
            }
            nested.push_str("</g>");
        }
        nested.push_str("</defs><use href=\"#l8\"/>");
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\">{nested}</svg>"
        );
        assert!(text_chars(svg.as_bytes()) > MAX_SVG_TEXT_CHARS);
        // A reference cycle counts once and ends.
        let cycle = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><g id="a"><text>hi</text><use href="#a"/></g></svg>"##;
        assert_eq!(text_chars(cycle.as_bytes()), 2);
        // Hrefs read as usvg reads them; tref, text that patterns, markers,
        // clip paths or masks may repeat, unresolvable references and deep
        // nesting leave the text undrawn.
        assert_eq!(href_id("  #a b "), Some("a"));
        let tref = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><text id="t">x<tref href="#t"/></text></svg>"##;
        assert!(text_chars(tref.as_bytes()) > MAX_SVG_TEXT_CHARS);
        let odd = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><text>x</text><use href="url(#t)"/></svg>"##;
        assert!(text_chars(odd.as_bytes()) > MAX_SVG_TEXT_CHARS);
        let deep = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\">{}<text>x</text>{}</svg>",
            "<g>".repeat(300),
            "</g>".repeat(300)
        );
        assert!(text_chars(deep.as_bytes()) > MAX_SVG_TEXT_CHARS);
        // Text in a nested SVG image is never drawn.
        {
            use base64::Engine as _;
            let inner = br##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="30"><text x="2" y="24" font-size="24">45</text></svg>"##;
            let outer = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"60\" height=\"30\"><image width=\"60\" height=\"30\" href=\"data:image/svg+xml;base64,{}\"/></svg>",
                base64::engine::general_purpose::STANDARD.encode(inner)
            );
            let img = decode_svg(outer.as_bytes(), (60, 30), &Limits::default()).unwrap();
            assert_eq!(img.pixels.chunks(4).filter(|p| p[3] > 128).count(), 0);
        }
        for wrap in ["pattern", "marker", "clipPath", "mask"] {
            let svg = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"><{wrap} id=\"p\"><text>x</text></{wrap}></svg>"
            );
            assert!(text_chars(svg.as_bytes()) > MAX_SVG_TEXT_CHARS, "{wrap}");
        }
    }

    /// Clone a valid TTF (`base`) and replace its `name` table so `fontdb` and
    /// `skrifa` see it as `family`.
    fn rename_ttf_family(base: &[u8], family: &str) -> Vec<u8> {
        fn push_u16(out: &mut Vec<u8>, v: u16) {
            out.extend_from_slice(&v.to_be_bytes());
        }
        let mut out = base.to_vec();
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        let new_offset = out.len() as u32;

        let fam_u16: Vec<u16> = family.encode_utf16().collect();
        let sub_u16: Vec<u16> = "Regular".encode_utf16().collect();
        let ps_u16: Vec<u16> = family
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .encode_utf16()
            .collect();

        let entries: [(u16, &[u16]); 4] =
            [(1, &fam_u16), (2, &sub_u16), (6, &ps_u16), (16, &fam_u16)];
        let mut name_table = Vec::new();
        push_u16(&mut name_table, 0); // format
        push_u16(&mut name_table, entries.len() as u16);
        push_u16(&mut name_table, 6 + entries.len() as u16 * 12);
        let mut str_off = 0u16;
        for (id, units) in entries {
            let len = (units.len() * 2) as u16;
            push_u16(&mut name_table, 3); // Windows
            push_u16(&mut name_table, 1); // Unicode BMP
            push_u16(&mut name_table, 0x0409); // en-US
            push_u16(&mut name_table, id);
            push_u16(&mut name_table, len);
            push_u16(&mut name_table, str_off);
            str_off += len;
        }
        for (_, units) in entries {
            for &u in units {
                push_u16(&mut name_table, u);
            }
        }
        let new_len = name_table.len() as u32;
        out.extend_from_slice(&name_table);

        let num_tables = u16::from_be_bytes([out[4], out[5]]) as usize;
        for i in 0..num_tables {
            let rec = 12 + i * 16;
            if &out[rec..rec + 4] == b"name" {
                out[rec + 8..rec + 12].copy_from_slice(&new_offset.to_be_bytes());
                out[rec + 12..rec + 16].copy_from_slice(&new_len.to_be_bytes());
                break;
            }
        }
        out
    }

    #[test]
    fn m100_s17c_svg_font_priority_order_data_uri_course_system_inter() {
        const DM_SERIF: &[u8] = include_bytes!(
            "../../../examples/healthy-habits/media/fonts/dm-serif-display-regular.ttf"
        );
        let data_font = rename_ttf_family(DM_SERIF, "TestBrand");
        let course_font = rename_ttf_family(INTER_BOLD, "TestBrand");
        let system_font = rename_ttf_family(INTER_ITALIC, "TestBrand");
        assert!(crate::font::font_collection_info(&system_font).is_ok());
        let mut test_db = fontdb::Database::new();
        test_db.load_font_data(system_font.clone());
        assert_eq!(
            test_db.faces().count(),
            1,
            "fontdb must load synthetic font"
        );
        assert!(
            test_db
                .query(&fontdb::Query {
                    families: &[fontdb::Family::Name("TestBrand")],
                    ..Default::default()
                })
                .is_some(),
            "fontdb must query TestBrand"
        );

        let data_b64 = base64::engine::general_purpose::STANDARD.encode(&data_font);
        let svg_plain = br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><text x="10" y="60" font-family="TestBrand" font-size="60" fill="#000">A</text></svg>"##;
        let svg_data = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><style>@font-face {{ font-family: "TestBrand"; src: url("data:font/ttf;base64,{data_b64}"); }}</style><text x="10" y="60" font-family="TestBrand" font-size="60" fill="#000">A</text></svg>"##
        );

        let inter_img = decode_svg_with_fonts(
            svg_plain,
            (80, 80),
            &Limits::default(),
            &SvgFontSet::default(),
        )
        .unwrap();
        let sys_img = decode_svg_with_fonts(
            svg_plain,
            (80, 80),
            &Limits::default(),
            &SvgFontSet {
                course_fonts: vec![],
                system_fonts: vec![Arc::from(system_font.clone())],
                ..Default::default()
            },
        )
        .unwrap();
        let course_img = decode_svg_with_fonts(
            svg_plain,
            (80, 80),
            &Limits::default(),
            &SvgFontSet {
                course_fonts: vec![Arc::from(course_font.clone())],
                system_fonts: vec![Arc::from(system_font.clone())],
                ..Default::default()
            },
        )
        .unwrap();
        let data_img = decode_svg_with_fonts(
            svg_data.as_bytes(),
            (80, 80),
            &Limits::default(),
            &SvgFontSet {
                course_fonts: vec![Arc::from(course_font.clone())],
                system_fonts: vec![Arc::from(system_font)],
                ..Default::default()
            },
        )
        .unwrap();

        assert_ne!(sys_img.pixels, inter_img.pixels, "system > Inter");
        assert_ne!(course_img.pixels, sys_img.pixels, "course > system");
        assert_ne!(course_img.pixels, inter_img.pixels, "course > Inter");
        assert_ne!(data_img.pixels, course_img.pixels, "data URI > course");
        assert_ne!(data_img.pixels, sys_img.pixels, "data URI > system");
        assert_ne!(data_img.pixels, inter_img.pixels, "data URI > Inter");

        // Case-insensitive match against course font.
        let svg_lower = br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><text x="10" y="60" font-family="testbrand" font-size="60" fill="#000">A</text></svg>"##;
        let lower_img = decode_svg_with_fonts(
            svg_lower,
            (80, 80),
            &Limits::default(),
            &SvgFontSet {
                course_fonts: vec![Arc::from(course_font)],
                system_fonts: vec![],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            lower_img.pixels, course_img.pixels,
            "case-insensitive course match"
        );

        // @font-face with CSS font-family differing from internal OpenType name.
        let internal_font = rename_ttf_family(INTER_BOLD, "InternalOnlyName");
        let internal_b64 = base64::engine::general_purpose::STANDARD.encode(&internal_font);
        let svg_alias = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><style>@font-face {{ font-family: "CssAliasName"; src: url("data:font/ttf;base64,{internal_b64}"); }}</style><text x="10" y="60" font-family="CssAliasName" font-size="60" fill="#000">A</text></svg>"##
        );
        let alias_img = decode_svg_with_fonts(
            svg_alias.as_bytes(),
            (80, 80),
            &Limits::default(),
            &SvgFontSet::default(),
        )
        .unwrap();
        assert_ne!(
            alias_img.pixels, inter_img.pixels,
            "@font-face CSS font-family alias must resolve even when it differs from OpenType name"
        );

        // @font-face with format(...) hints and a leading unreadable woff2 entry.
        let svg_fmt = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><style>@font-face {{ font-family: "FmtAlias"; src: url("data:font/woff2;base64,d09GMgAAAAA=") format("woff2"), url("data:font/ttf;base64,{internal_b64}") format("truetype"); }}</style><text x="10" y="60" font-family="FmtAlias" font-size="60" fill="#000">A</text></svg>"##
        );
        let fmt_img = decode_svg_with_fonts(
            svg_fmt.as_bytes(),
            (80, 80),
            &Limits::default(),
            &SvgFontSet::default(),
        )
        .unwrap();
        assert_ne!(
            fmt_img.pixels, inter_img.pixels,
            "@font-face src with format(...) must decode the embedded font instead of falling back to Inter"
        );
        assert_eq!(
            fmt_img.pixels, alias_img.pixels,
            "@font-face with format(...) must match the same embedded font without format(...)"
        );
        assert!(
            svg_used_fonts(svg_fmt.as_bytes()).is_empty(),
            "FmtAlias satisfied by embedded @font-face with format(...) must not be reported as missing"
        );
    }

    #[test]
    fn m100_s17c_svg_refuses_external_font_file_and_url_and_hostile_font_data() {
        let mut style_blocks = String::from(
            r#"
            @font-face { font-family: "ExtFile"; src: url("file:///etc/passwd"); }
            @font-face { font-family: "ExtHttps"; src: url("https://example.com/a.ttf"); }
            @font-face { font-family: "ExtRel"; src: url("../secret.ttf"); }
            @font-face { font-family: "Utf8Url"; src: url("ééé"); }
            @font-face { font-family: "BadB64"; src: url("data:font/ttf;base64,!!!not-base64!!!"); }
            @font-face { font-family: "BadTtf"; src: url("data:font/ttf;base64,bm90IGEgdHRm"); }
            @font-face { font-family: "Woff2Face"; src: url("data:font/woff2;base64,d09GMgAAAAA="); }
            "#,
        );
        let valid_font = rename_ttf_family(INTER_BOLD, "CapTest");
        let valid_b64 = base64::engine::general_purpose::STANDARD.encode(&valid_font);
        for i in 0..=MAX_SVG_EMBEDDED_FONTS + 4 {
            style_blocks.push_str(&format!(
                "@font-face {{ font-family: \"Extra{i}\"; src: url(\"data:font/ttf;base64,{valid_b64}\"); }}\n"
            ));
        }
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="30"><style>{style_blocks}</style><text x="2" y="24" font-family="ExtFile, ExtHttps, Utf8Url, BadTtf, Woff2Face" font-size="24" fill="#000">45</text></svg>"##
        );
        let used = svg_used_fonts(svg.as_bytes());
        assert!(
            used.iter().any(|u| u.family == "Utf8Url"),
            "non-ASCII url(...) in @font-face must not panic and must remain unresolved"
        );
        let img = decode_svg_with_fonts(
            svg.as_bytes(),
            (60, 30),
            &Limits::default(),
            &SvgFontSet::default(),
        )
        .unwrap();
        let fallback_svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="30"><text x="2" y="24" font-family="Inter" font-size="24" fill="#000">45</text></svg>"##;
        let inter = decode_svg(fallback_svg, (60, 30), &Limits::default()).unwrap();
        assert_eq!(img.pixels, inter.pixels);
    }

    #[test]
    fn m100_s17c_svg_used_fonts_extracts_families_skips_generics_inter_and_embedded() {
        let embedded_ttf = rename_ttf_family(INTER_BOLD, "EmbeddedBrand");
        let embedded_b64 = base64::engine::general_purpose::STANDARD.encode(&embedded_ttf);
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" font-family="InheritedBrand">
                <style>
                    @charset "UTF-8";
                    .cls {{ font: italic 700 18px/1.2 "ShorthandBrand", sans-serif; }}
                    @font-face {{ font-family: "EmbeddedAlias"; src: url("data:font/ttf;base64,{embedded_b64}") format("truetype"); }}
                    @font-face {{ font-family: "BrokenWoff2"; src: url("data:font/woff2;base64,d09GMgAAAAA=") format("woff2"); }}
                    .heading {{ font-family: "CssClassFont", Arial, sans-serif; font-weight: 700; font-style: italic; }}
                </style>
                <text class="cls" x="10" y="10">Shorthand</text>
                <text class="heading" x="10" y="20">Title</text>
                <text style="font-family: 'InlineFont', serif; font-weight: bold;" x="10" y="40">
                    <tspan>One</tspan>
                    <tspan font-family="EmbeddedAlias">Two</tspan>
                    <tspan font-family="Inter">Three</tspan>
                    <tspan font-family="BrokenWoff2">Four</tspan>
                </text>
                <text x="10" y="60">Inherits</text>
            </svg>"##
        );
        let used = svg_used_fonts(svg.as_bytes());
        assert!(used.contains(&SvgFontUse {
            family: "ShorthandBrand".to_owned(),
            weight: 700,
            italic: true,
        }));
        assert!(used.contains(&SvgFontUse {
            family: "CssClassFont".to_owned(),
            weight: 700,
            italic: true,
        }));
        assert!(used.contains(&SvgFontUse {
            family: "Arial".to_owned(),
            weight: 700,
            italic: true,
        }));
        assert!(used.contains(&SvgFontUse {
            family: "InlineFont".to_owned(),
            weight: 700,
            italic: false,
        }));
        assert!(used.contains(&SvgFontUse {
            family: "BrokenWoff2".to_owned(),
            weight: 700,
            italic: false,
        }));
        assert!(used.contains(&SvgFontUse {
            family: "InheritedBrand".to_owned(),
            weight: 400,
            italic: false,
        }));
        assert!(
            !used
                .iter()
                .any(|u| u.family == "sans-serif" || u.family == "serif")
        );
        assert!(!used.iter().any(|u| u.family.eq_ignore_ascii_case("Inter")));
        assert!(!used.iter().any(|u| u.family == "EmbeddedAlias"));
    }

    #[test]
    fn m100_s17c_svg_without_text_stays_byte_identical() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect x="4" y="4" width="24" height="24" fill="#336699"/></svg>"##;
        assert!(!svg_has_text(svg));
        let plain = decode_svg(svg, (32, 32), &Limits::default()).unwrap();
        let extra = rename_ttf_family(INTER_BOLD, "UnusedBrand");
        let with_fonts = decode_svg_with_fonts(
            svg,
            (32, 32),
            &Limits::default(),
            &SvgFontSet {
                course_fonts: vec![Arc::from(extra.clone())],
                system_fonts: vec![Arc::from(extra)],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(plain.pixels, with_fonts.pixels);
    }
}
