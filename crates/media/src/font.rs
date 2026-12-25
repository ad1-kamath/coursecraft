//! Font file inspection: read a family name and style from a TrueType or
//! OpenType file, rejecting hostile input instead of panicking.

use skrifa::MetadataProvider as _;
use skrifa::attribute::Style;
use skrifa::raw::TableProvider as _;
use skrifa::string::StringId;

use crate::MediaError;

/// Maximum permitted size of a course font file (15 MiB).
pub const MAX_FONT_BYTES: usize = 15 * 1024 * 1024;

/// Maximum permitted size of an installed system font file (128 MiB).
///
/// Only the desktop system font index and helpers that explicitly serve
/// installed system faces accept files above [`MAX_FONT_BYTES`]. Course
/// fonts, SVGs, and theme packs stay capped at [`MAX_FONT_BYTES`].
pub const MAX_SYSTEM_FONT_BYTES: usize = 128 * 1024 * 1024;

/// The four faces a course can register per family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontFileStyle {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

/// Select the same collection member for rendering and coverage scans.
/// Prefer an exact `(family, style, weight)` match, then `(family, style)`,
/// then `family`, then the file's default face.
#[must_use]
pub fn collection_face_index(
    faces: &[(u32, FontInfo, Vec<String>)],
    family: &str,
    weight: Option<u16>,
    matches_style: impl Fn(FontFileStyle) -> bool,
) -> u32 {
    let matches_family = |info: &FontInfo, aliases: &[String]| {
        info.family.eq_ignore_ascii_case(family)
            || aliases.iter().any(|a| a.eq_ignore_ascii_case(family))
    };
    faces
        .iter()
        .find(|(_, info, aliases)| {
            matches_family(info, aliases)
                && matches_style(info.style)
                && weight.is_none_or(|w| w == info.weight)
        })
        .or_else(|| {
            faces.iter().find(|(_, info, aliases)| {
                matches_family(info, aliases) && matches_style(info.style)
            })
        })
        .or_else(|| {
            faces
                .iter()
                .find(|(_, info, aliases)| matches_family(info, aliases))
        })
        .map_or(0, |(index, _, _)| *index)
}

impl FontFileStyle {
    /// A stable lower-case name, used by the editor and tests.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Regular => "regular",
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::BoldItalic => "bold_italic",
        }
    }
}

/// Family and style read from a font file's `name` table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontInfo {
    /// Family name, from nameID 21 (WWS family), a distinct non-weight
    /// sub-family in nameID 1, nameID 16 (typographic family), or nameID 1.
    pub family: String,
    /// Subfamily name, from nameID 22 (WWS subfamily), 17 (typographic
    /// subfamily), or 2.
    pub subfamily: String,
    /// The face style inferred from the subfamily and the OS/2 attributes.
    pub style: FontFileStyle,
    /// The face weight `100..=900`, resolved from OS/2 and the face's names.
    pub weight: u16,
    /// True for italic and oblique faces.
    pub italic: bool,
    /// The legacy family name (nameID 1) when it differs from `family`, such as
    /// `Montserrat ExtraBold` for one face of `Montserrat`. It names this face only.
    pub face_family: Option<String>,
    /// True when the OS/2 table's `fsType` has bit 0x0002 set (restricted
    /// licence embedding). False when there is no OS/2 table.
    pub embedding_restricted: bool,
    /// The licence text from name ID 13, cleaned and capped at 200 characters.
    /// `None` when missing or empty.
    pub licence: Option<String>,
}

/// Maximum number of faces inspected in a single `.ttc`/`.otc` collection.
const MAX_COLLECTION_FACES: u32 = 64;

/// Extract one standalone SFNT face (`.ttf` or `.otf`) from a single font or
/// `.ttc`/`.otc` collection up to [`MAX_SYSTEM_FONT_BYTES`].
///
/// Table bytes are copied verbatim into a 4-byte-aligned single-face font
/// with recomputed directory offsets and table checksums. All offsets and
/// lengths are checked against `bytes.len()` before copying.
///
/// # Errors
/// Returns [`MediaError::FontTooLarge`] when the input exceeds
/// [`MAX_SYSTEM_FONT_BYTES`], and [`MediaError::InvalidFont`] when the input
/// is empty, truncated, corrupt, or `face_index` is out of range.
pub fn extract_single_face(bytes: &[u8], face_index: u32) -> Result<Vec<u8>, MediaError> {
    if bytes.is_empty() {
        return Err(MediaError::InvalidFont("font file is empty".to_string()));
    }
    if bytes.len() > MAX_SYSTEM_FONT_BYTES {
        return Err(MediaError::FontTooLarge {
            bytes: bytes.len(),
            max: MAX_SYSTEM_FONT_BYTES,
        });
    }
    let read_u16 = |at: usize| -> Option<u16> {
        let s = bytes.get(at..at.checked_add(2)?)?;
        Some(u16::from_be_bytes(s.try_into().ok()?))
    };
    let read_u32 = |at: usize| -> Option<u32> {
        let s = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_be_bytes(s.try_into().ok()?))
    };
    let valid_sfnt =
        |tag: &[u8]| matches!(tag, [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"typ1");
    let tag = bytes
        .get(0..4)
        .ok_or_else(|| MediaError::InvalidFont("font file is too short".to_string()))?;
    let base: usize = if tag == b"ttcf" {
        let version = read_u32(4).unwrap_or(0);
        if version != 0x0001_0000 && version != 0x0002_0000 {
            return Err(MediaError::InvalidFont(
                "unsupported font collection version".to_string(),
            ));
        }
        let num_fonts = read_u32(8).unwrap_or(0);
        if face_index >= num_fonts || num_fonts > 1_024 {
            return Err(MediaError::InvalidFont(
                "font face index out of range".to_string(),
            ));
        }
        let off_at = 12usize
            .checked_add((face_index as usize).checked_mul(4).ok_or_else(|| {
                MediaError::InvalidFont("font collection offset overflow".to_string())
            })?)
            .ok_or_else(|| {
                MediaError::InvalidFont("font collection offset overflow".to_string())
            })?;
        let raw_off = read_u32(off_at).ok_or_else(|| {
            MediaError::InvalidFont("truncated font collection offset table".to_string())
        })?;
        usize::try_from(raw_off)
            .map_err(|_| MediaError::InvalidFont("font offset out of range".to_string()))?
    } else if valid_sfnt(tag) {
        if face_index != 0 {
            return Err(MediaError::InvalidFont(
                "single font file only has face index 0".to_string(),
            ));
        }
        return Ok(bytes.to_vec());
    } else {
        return Err(MediaError::InvalidFont(
            "unrecognized font file header".to_string(),
        ));
    };

    let sfnt_version: [u8; 4] = bytes
        .get(base..base.checked_add(4).unwrap_or(0))
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| MediaError::InvalidFont("truncated SFNT header".to_string()))?;
    if !valid_sfnt(&sfnt_version) {
        return Err(MediaError::InvalidFont(
            "invalid SFNT version inside collection".to_string(),
        ));
    }
    let num_tables = read_u16(base.saturating_add(4)).unwrap_or(0);
    if num_tables == 0 || num_tables > 256 {
        return Err(MediaError::InvalidFont(
            "invalid SFNT table count".to_string(),
        ));
    }
    let mut tables: Vec<([u8; 4], &[u8])> = Vec::with_capacity(usize::from(num_tables));
    let mut total_payload = 0usize;
    for i in 0..usize::from(num_tables) {
        let entry = base
            .checked_add(12)
            .and_then(|p| i.checked_mul(16).and_then(|d| p.checked_add(d)))
            .ok_or_else(|| MediaError::InvalidFont("table directory overflow".to_string()))?;
        let t_tag: [u8; 4] = bytes
            .get(entry..entry.checked_add(4).unwrap_or(0))
            .and_then(|s| s.try_into().ok())
            .ok_or_else(|| MediaError::InvalidFont("truncated table directory".to_string()))?;
        let offset = usize::try_from(read_u32(entry.saturating_add(8)).unwrap_or(0))
            .map_err(|_| MediaError::InvalidFont("table offset out of range".to_string()))?;
        let length = usize::try_from(read_u32(entry.saturating_add(12)).unwrap_or(0))
            .map_err(|_| MediaError::InvalidFont("table length out of range".to_string()))?;
        let end = offset
            .checked_add(length)
            .ok_or_else(|| MediaError::InvalidFont("table bounds overflow".to_string()))?;
        let data = bytes
            .get(offset..end)
            .ok_or_else(|| MediaError::InvalidFont("table extends past end of file".to_string()))?;
        let padded = length
            .checked_add(3)
            .map(|v| v & !3)
            .ok_or_else(|| MediaError::InvalidFont("table length overflow".to_string()))?;
        total_payload = total_payload
            .checked_add(padded)
            .ok_or_else(|| MediaError::InvalidFont("extracted font size overflow".to_string()))?;
        tables.push((t_tag, data));
    }
    tables.sort_by_key(|(t_tag, _)| *t_tag);

    let n = tables.len();
    let dir_bytes = n
        .checked_mul(16)
        .ok_or_else(|| MediaError::InvalidFont("SFNT directory overflow".to_string()))?;
    let header_len = 12usize
        .checked_add(dir_bytes)
        .ok_or_else(|| MediaError::InvalidFont("SFNT header overflow".to_string()))?;
    let total_len = header_len
        .checked_add(total_payload)
        .ok_or_else(|| MediaError::InvalidFont("extracted font size overflow".to_string()))?;
    if total_len > MAX_SYSTEM_FONT_BYTES {
        return Err(MediaError::FontTooLarge {
            bytes: total_len,
            max: MAX_SYSTEM_FONT_BYTES,
        });
    }
    let shift = usize::BITS
        .checked_sub(n.leading_zeros())
        .and_then(|v| v.checked_sub(1))
        .ok_or_else(|| MediaError::InvalidFont("invalid table count".to_string()))?;
    let entry_selector = u16::try_from(shift)
        .map_err(|_| MediaError::InvalidFont("invalid entrySelector".to_string()))?;
    let search_range = 16u16
        .checked_mul(1u16.checked_shl(shift).unwrap_or(0))
        .ok_or_else(|| MediaError::InvalidFont("invalid searchRange".to_string()))?;
    let range_shift = num_tables
        .checked_mul(16)
        .and_then(|v| v.checked_sub(search_range))
        .ok_or_else(|| MediaError::InvalidFont("invalid rangeShift".to_string()))?;

    let mut out = vec![0u8; total_len];
    if let Some(h) = out.get_mut(0..12) {
        h[0..4].copy_from_slice(&sfnt_version);
        h[4..6].copy_from_slice(&num_tables.to_be_bytes());
        h[6..8].copy_from_slice(&search_range.to_be_bytes());
        h[8..10].copy_from_slice(&entry_selector.to_be_bytes());
        h[10..12].copy_from_slice(&range_shift.to_be_bytes());
    }

    let mut cursor = header_len;
    let mut head_offset: Option<usize> = None;
    for (i, (t_tag, data)) in tables.iter().enumerate() {
        let entry = 12usize.saturating_add(i.saturating_mul(16));
        let start = cursor;
        let end = start.saturating_add(data.len());
        if let Some(dst) = out.get_mut(start..end) {
            dst.copy_from_slice(data);
        }
        if t_tag == b"head" && data.len() >= 12 {
            head_offset = Some(start);
            if let Some(adj) = out.get_mut(start.saturating_add(8)..start.saturating_add(12)) {
                adj.fill(0);
            }
        }
        let checksum = out.get(start..end).map_or(0u32, sfnt_checksum);
        let offset_u32 = u32::try_from(start)
            .map_err(|_| MediaError::InvalidFont("table offset exceeds 4 GiB".to_string()))?;
        let length_u32 = u32::try_from(data.len())
            .map_err(|_| MediaError::InvalidFont("table length exceeds 4 GiB".to_string()))?;
        if let Some(rec) = out.get_mut(entry..entry.saturating_add(16)) {
            rec[0..4].copy_from_slice(t_tag);
            rec[4..8].copy_from_slice(&checksum.to_be_bytes());
            rec[8..12].copy_from_slice(&offset_u32.to_be_bytes());
            rec[12..16].copy_from_slice(&length_u32.to_be_bytes());
        }
        cursor = end.checked_add(3).unwrap_or(total_len) & !3;
    }
    if let Some(head_start) = head_offset {
        let whole_sum = sfnt_checksum(&out);
        let adj = 0xB1B0_AFBAu32.wrapping_sub(whole_sum);
        if let Some(slot) = out.get_mut(head_start.saturating_add(8)..head_start.saturating_add(12))
        {
            slot.copy_from_slice(&adj.to_be_bytes());
        }
    }
    Ok(out)
}

fn sfnt_checksum(bytes: &[u8]) -> u32 {
    let mut sum = 0u32;
    for chunk in bytes.chunks(4) {
        let mut word = [0u8; 4];
        if let Some(dst) = word.get_mut(..chunk.len()) {
            dst.copy_from_slice(chunk);
        }
        sum = sum.wrapping_add(u32::from_be_bytes(word));
    }
    sum
}

/// Inspect a TrueType or OpenType font at `face_index`.
///
/// Reads nameID 21/22 (WWS family/subfamily) when present, keeps non-weight
/// sub-families (such as `Aptos Display`) separate from nameID 16, and
/// otherwise falls back from nameID 16/17 to 1/2. The input must be at most
/// [`MAX_FONT_BYTES`].
///
/// # Errors
/// Returns [`MediaError::FontTooLarge`] when the input exceeds the cap and
/// [`MediaError::InvalidFont`] when it does not parse or has no family name.
pub fn font_info_at(bytes: &[u8], face_index: u32) -> Result<FontInfo, MediaError> {
    font_info_at_with_limit(bytes, face_index, MAX_FONT_BYTES)
}

/// Inspect an installed system font face at `face_index`, allowing files up
/// to [`MAX_SYSTEM_FONT_BYTES`].
///
/// # Errors
/// Returns [`MediaError::FontTooLarge`] when the input exceeds
/// [`MAX_SYSTEM_FONT_BYTES`] and [`MediaError::InvalidFont`] when it does not
/// parse or has no family name.
pub fn system_font_info_at(bytes: &[u8], face_index: u32) -> Result<FontInfo, MediaError> {
    font_info_at_with_limit(bytes, face_index, MAX_SYSTEM_FONT_BYTES)
}

fn font_info_at_with_limit(
    bytes: &[u8],
    face_index: u32,
    max_bytes: usize,
) -> Result<FontInfo, MediaError> {
    if bytes.len() > max_bytes {
        return Err(MediaError::FontTooLarge {
            bytes: bytes.len(),
            max: max_bytes,
        });
    }
    if bytes.is_empty() {
        return Err(MediaError::InvalidFont("font file is empty".to_string()));
    }

    let font = skrifa::FontRef::from_index(bytes, face_index)
        .map_err(|error| MediaError::InvalidFont(error.to_string()))?;
    extract_font_info(&font)
}

/// How far below egui's baseline Windows apps such as PowerPoint put a face's first
/// baseline, as a fraction of the font size. egui lays a line out from the face's
/// ascent (`typoAscender` when the font sets USE_TYPO_METRICS) and puts its line gap
/// below the glyphs; PowerPoint on Windows uses `usWinAscent` and no gap. Web builds
/// such as "Lato Web" have a small typo ascender and a large gap, so in egui they
/// sat high in their line (GitHub #38). The shift is never more than the line gap,
/// so text stays inside its line; `0.0` for most fonts and for any that do not parse.
#[must_use]
pub fn baseline_shift_fraction(bytes: &[u8], face_index: u32) -> f32 {
    baseline_shift_fraction_with_limit(bytes, face_index, MAX_FONT_BYTES)
}

/// Like [`baseline_shift_fraction`], accepting installed system font files up
/// to [`MAX_SYSTEM_FONT_BYTES`].
#[must_use]
pub fn system_font_baseline_shift_fraction(bytes: &[u8], face_index: u32) -> f32 {
    baseline_shift_fraction_with_limit(bytes, face_index, MAX_SYSTEM_FONT_BYTES)
}

fn baseline_shift_fraction_with_limit(bytes: &[u8], face_index: u32, max_bytes: usize) -> f32 {
    if bytes.is_empty() || bytes.len() > max_bytes {
        return 0.0;
    }
    let Ok(font) = skrifa::FontRef::from_index(bytes, face_index) else {
        return 0.0;
    };
    let metrics = font.metrics(
        skrifa::instance::Size::unscaled(),
        skrifa::instance::LocationRef::default(),
    );
    let upem = f32::from(metrics.units_per_em);
    let Ok(os2) = font.os2() else {
        return 0.0;
    };
    let win_ascent = f32::from(os2.us_win_ascent());
    if upem <= 0.0 || !metrics.ascent.is_finite() || !metrics.leading.is_finite() {
        return 0.0;
    }
    let gap = metrics.leading.max(0.0);
    ((win_ascent - metrics.ascent).clamp(0.0, gap) / upem).clamp(0.0, 0.5)
}

/// Unscaled vertical layout metrics and sampled glyph ink centre (in em
/// fractions, y-up from the baseline) for aligning fallback interface fonts
/// vertically against the primary Latin face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceVerticalAlignMetrics {
    /// Ascent above the baseline in ems.
    pub ascent_em: f32,
    /// Full line height (`ascent - descent + leading`) in ems.
    pub row_height_em: f32,
    /// Average vertical ink centre of the sampled glyphs in ems above the baseline.
    pub ink_center_em: f32,
}

/// Compute [`FaceVerticalAlignMetrics`] for a face in `bytes` using `sample_chars`.
/// Returns `None` on empty, oversized, unparseable, or non-scalable input.
#[must_use]
pub fn font_vertical_align_metrics(
    bytes: &[u8],
    face_index: u32,
    sample_chars: &[char],
) -> Option<FaceVerticalAlignMetrics> {
    face_vertical_align_metrics_with_limit(bytes, face_index, sample_chars, MAX_FONT_BYTES)
}

/// Like [`font_vertical_align_metrics`], accepting installed system font files
/// up to [`MAX_SYSTEM_FONT_BYTES`].
#[must_use]
pub fn system_font_vertical_align_metrics(
    bytes: &[u8],
    face_index: u32,
    sample_chars: &[char],
) -> Option<FaceVerticalAlignMetrics> {
    face_vertical_align_metrics_with_limit(bytes, face_index, sample_chars, MAX_SYSTEM_FONT_BYTES)
}

fn face_vertical_align_metrics_with_limit(
    bytes: &[u8],
    face_index: u32,
    sample_chars: &[char],
    max_bytes: usize,
) -> Option<FaceVerticalAlignMetrics> {
    if bytes.is_empty() || bytes.len() > max_bytes {
        return None;
    }
    let font = skrifa::FontRef::from_index(bytes, face_index).ok()?;
    let metrics = font.metrics(
        skrifa::instance::Size::unscaled(),
        skrifa::instance::LocationRef::default(),
    );
    let upem = f32::from(metrics.units_per_em);
    if upem <= 0.0
        || !upem.is_finite()
        || !metrics.ascent.is_finite()
        || !metrics.descent.is_finite()
        || !metrics.leading.is_finite()
    {
        return None;
    }
    let row_height_em = (metrics.ascent - metrics.descent + metrics.leading) / upem;
    if row_height_em <= 0.0 || !row_height_em.is_finite() {
        return None;
    }
    let ascent_em = metrics.ascent / upem;
    let charmap = font.charmap();
    let glyph_metrics = font.glyph_metrics(
        skrifa::instance::Size::unscaled(),
        skrifa::instance::LocationRef::default(),
    );
    let mut sum = 0.0_f32;
    let mut count = 0u32;
    for &ch in sample_chars {
        let Some(gid) = charmap.map(ch) else {
            continue;
        };
        if let Some(bbox) = glyph_metrics.bounds(gid)
            && bbox.y_min.is_finite()
            && bbox.y_max.is_finite()
            && bbox.y_max > bbox.y_min
        {
            sum += 0.5 * (bbox.y_min + bbox.y_max) / upem;
            count = count.saturating_add(1);
        }
    }
    let ink_center_em = if count > 0 {
        sum / (count as f32)
    } else if let Some(cap) = metrics.cap_height
        && cap.is_finite()
        && cap > 0.0
    {
        0.5 * cap / upem
    } else {
        return None;
    };
    if !ink_center_em.is_finite() {
        return None;
    }
    Some(FaceVerticalAlignMetrics {
        ascent_em,
        row_height_em,
        ink_center_em,
    })
}

/// True when the face at `face_index` in `bytes` parses with usable scale
/// metrics, so a text layouter can scale its glyphs. A bitmap-only face
/// reports no units per em; handing it to a layouter divides by that zero
/// and aborts, so such faces are treated as not drawable. Unreadable,
/// oversized or empty input is not drawable either.
#[must_use]
pub fn font_face_drawable(bytes: &[u8], face_index: u32) -> bool {
    font_face_drawable_with_limit(bytes, face_index, MAX_FONT_BYTES)
}

/// Like [`font_face_drawable`], accepting installed system font files up to
/// [`MAX_SYSTEM_FONT_BYTES`].
#[must_use]
pub fn system_font_face_drawable(bytes: &[u8], face_index: u32) -> bool {
    font_face_drawable_with_limit(bytes, face_index, MAX_SYSTEM_FONT_BYTES)
}

fn font_face_drawable_with_limit(bytes: &[u8], face_index: u32, max_bytes: usize) -> bool {
    if bytes.is_empty() || bytes.len() > max_bytes {
        return false;
    }
    let Ok(font) = skrifa::FontRef::from_index(bytes, face_index) else {
        return false;
    };
    font_ref_drawable(&font)
}

/// True when an already-parsed SFNT face has outline glyphs (not a bitmap-only
/// colour emoji face) and usable scale metrics.
pub(crate) fn font_ref_drawable(font: &skrifa::FontRef<'_>) -> bool {
    let has_outline = font.table_data(skrifa::Tag::new(b"glyf")).is_some()
        || font.table_data(skrifa::Tag::new(b"CFF ")).is_some()
        || font.table_data(skrifa::Tag::new(b"CFF2")).is_some();
    let has_color_bitmap = font.table_data(skrifa::Tag::new(b"sbix")).is_some()
        || font.table_data(skrifa::Tag::new(b"CBDT")).is_some()
        || font.table_data(skrifa::Tag::new(b"CBLC")).is_some();
    if has_color_bitmap && !has_outline {
        return false;
    }
    let metrics = font.metrics(
        skrifa::instance::Size::unscaled(),
        skrifa::instance::LocationRef::default(),
    );
    metrics.units_per_em > 0 && metrics.ascent.is_finite() && metrics.descent.is_finite()
}

/// True when the face at `face_index` in `bytes` has a glyph for `ch`
/// (a mapping to a glyph other than `.notdef`). Unreadable, oversized or
/// empty input covers nothing.
#[must_use]
pub fn font_covers_char(bytes: &[u8], face_index: u32, ch: char) -> bool {
    font_covers_chars(bytes, face_index, &[ch])
        .first()
        .copied()
        .unwrap_or(false)
}

/// Which of `chars` the face at `face_index` in `bytes` has a glyph for,
/// in input order. The cmap is read once for the whole slice. Unreadable,
/// oversized or empty input covers nothing.
#[must_use]
pub fn font_covers_chars(bytes: &[u8], face_index: u32, chars: &[char]) -> Vec<bool> {
    font_covers_chars_with_limit(bytes, face_index, chars, MAX_FONT_BYTES)
}

/// Like [`font_covers_chars`], accepting installed system font files up to
/// [`MAX_SYSTEM_FONT_BYTES`].
#[must_use]
pub fn system_font_covers_chars(bytes: &[u8], face_index: u32, chars: &[char]) -> Vec<bool> {
    font_covers_chars_with_limit(bytes, face_index, chars, MAX_SYSTEM_FONT_BYTES)
}

fn font_covers_chars_with_limit(
    bytes: &[u8],
    face_index: u32,
    chars: &[char],
    max_bytes: usize,
) -> Vec<bool> {
    if bytes.is_empty() || bytes.len() > max_bytes {
        return vec![false; chars.len()];
    }
    let Ok(font) = skrifa::FontRef::from_index(bytes, face_index) else {
        return vec![false; chars.len()];
    };
    let charmap = font.charmap();
    chars
        .iter()
        .map(|&ch| {
            charmap
                .map(ch)
                .is_some_and(|gid| gid != skrifa::prelude::GlyphId::NOTDEF)
        })
        .collect()
}

/// Inspect a TrueType or OpenType font (face index 0).
///
/// Reads nameID 21/22 (WWS family/subfamily) when present, keeps non-weight
/// sub-families (such as `Aptos Display`) separate from nameID 16, and
/// otherwise falls back from nameID 16/17 to 1/2. The input must be at most
/// [`MAX_FONT_BYTES`].
///
/// # Errors
/// Returns [`MediaError::FontTooLarge`] when the input exceeds the cap and
/// [`MediaError::InvalidFont`] when it does not parse or has no family name.
pub fn font_info(bytes: &[u8]) -> Result<FontInfo, MediaError> {
    font_info_at(bytes, 0)
}

/// Inspect every face in a single font or `.ttc`/`.otc` collection.
///
/// Returns `(face_index, info, all_family_names)` for each valid face (up to
/// 64 faces). `all_family_names` includes localized family names (e.g.
/// East-Asian names) in addition to `info.family`.
///
/// # Errors
/// Returns [`MediaError::FontTooLarge`] when the input exceeds the cap and
/// [`MediaError::InvalidFont`] when the file does not parse or yields no
/// valid faces.
pub fn font_collection_info(bytes: &[u8]) -> Result<Vec<(u32, FontInfo, Vec<String>)>, MediaError> {
    inspect_collection(bytes, |_, _| {})
}

/// Maximum number of faces inspected in a single `.ttc`/`.otc` collection
/// (re-exported for the seek-based system font reader).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const SYSTEM_MAX_COLLECTION_FACES: u32 = MAX_COLLECTION_FACES;

/// Parse metadata and aliases from one already-parsed SFNT face.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn extract_face_info_with_aliases(
    font: &skrifa::FontRef<'_>,
) -> Result<(FontInfo, Vec<String>), MediaError> {
    extract_font_info_with_aliases(font)
}

/// Let the system index read coverage while each parsed face is available.
pub(crate) fn inspect_collection(
    bytes: &[u8],
    mut visit: impl FnMut(u32, &skrifa::FontRef<'_>),
) -> Result<Vec<(u32, FontInfo, Vec<String>)>, MediaError> {
    if bytes.len() > MAX_FONT_BYTES {
        return Err(MediaError::FontTooLarge {
            bytes: bytes.len(),
            max: MAX_FONT_BYTES,
        });
    }
    if bytes.is_empty() {
        return Err(MediaError::InvalidFont("font file is empty".to_string()));
    }

    let file_ref = skrifa::raw::FileRef::new(bytes)
        .map_err(|error| MediaError::InvalidFont(error.to_string()))?;
    let mut out = Vec::new();
    match file_ref {
        skrifa::raw::FileRef::Font(font) => {
            let (info, aliases) = extract_font_info_with_aliases(&font)?;
            visit(0, &font);
            out.push((0, info, aliases));
        }
        skrifa::raw::FileRef::Collection(coll) => {
            let count = coll.len().min(MAX_COLLECTION_FACES);
            for idx in 0..count {
                let Ok(font) = coll.get(idx) else {
                    continue;
                };
                if let Ok((info, aliases)) = extract_font_info_with_aliases(&font) {
                    visit(idx, &font);
                    out.push((idx, info, aliases));
                }
            }
        }
    }
    if out.is_empty() {
        return Err(MediaError::InvalidFont(
            "font collection has no readable faces".to_string(),
        ));
    }
    Ok(out)
}

enum FamilySource {
    /// Name ID 21 (`WWS_FAMILY_NAME`) was chosen.
    Wws { include_id16: bool },
    /// Legacy Name ID 1 was chosen over a different Name ID 16.
    LegacyOnly,
    /// Normal Name ID 16 / 1 resolution.
    TypographicOrLegacy,
}

fn is_weight_or_slope_token(token: &str) -> bool {
    matches!(
        token,
        "thin"
            | "hairline"
            | "extralight"
            | "ultralight"
            | "extra"
            | "ultra"
            | "light"
            | "regular"
            | "normal"
            | "book"
            | "roman"
            | "medium"
            | "semibold"
            | "demibold"
            | "semi"
            | "demi"
            | "bold"
            | "extrabold"
            | "ultrabold"
            | "black"
            | "heavy"
            | "italic"
            | "oblique"
            | "slanted"
    )
}

fn is_weight_or_slope_only(name: &str) -> bool {
    let mut saw_token = false;
    for token in name
        .split(|ch: char| ch.is_whitespace() || ch == '-' || ch == '_')
        .filter(|t| !t.is_empty())
    {
        saw_token = true;
        if !is_weight_or_slope_token(&token.to_ascii_lowercase()) {
            return false;
        }
    }
    saw_token
}

fn strip_trailing_weight_and_slope(name: &str) -> String {
    let mut current = name.trim_matches(|ch: char| ch.is_whitespace() || ch == '-' || ch == '_');
    while let Some((prefix, last)) =
        current.rsplit_once(|ch: char| ch.is_whitespace() || ch == '-' || ch == '_')
    {
        let next = prefix.trim_end_matches(|ch: char| ch.is_whitespace() || ch == '-' || ch == '_');
        if next.is_empty() || !is_weight_or_slope_token(&last.to_ascii_lowercase()) {
            break;
        }
        current = next;
    }
    current.to_string()
}

fn push_unique_alias(aliases: &mut Vec<String>, primary: &str, candidate: String) {
    if !candidate.is_empty()
        && !candidate.eq_ignore_ascii_case(primary)
        && !aliases
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&candidate))
    {
        aliases.push(candidate);
    }
}

fn collect_family_aliases(
    font: &skrifa::FontRef<'_>,
    primary: &str,
    source: FamilySource,
) -> Vec<String> {
    let mut aliases = Vec::new();
    match source {
        FamilySource::Wws { include_id16 } => {
            for loc in font.localized_strings(StringId::new(21)) {
                push_unique_alias(&mut aliases, primary, clean_name(&loc.to_string()));
            }
            for loc in font.localized_strings(StringId::new(1)) {
                let cleaned = clean_name(&loc.to_string());
                if strip_trailing_weight_and_slope(&cleaned).eq_ignore_ascii_case(primary) {
                    push_unique_alias(&mut aliases, primary, cleaned);
                }
            }
            if include_id16 {
                for loc in font.localized_strings(StringId::new(16)) {
                    push_unique_alias(&mut aliases, primary, clean_name(&loc.to_string()));
                }
            }
        }
        FamilySource::LegacyOnly => {
            for loc in font.localized_strings(StringId::new(1)) {
                push_unique_alias(&mut aliases, primary, clean_name(&loc.to_string()));
            }
        }
        FamilySource::TypographicOrLegacy => {
            for id in [16u16, 1u16] {
                for loc in font.localized_strings(StringId::new(id)) {
                    push_unique_alias(&mut aliases, primary, clean_name(&loc.to_string()));
                }
            }
        }
    }
    aliases
}

fn extract_font_info(font: &skrifa::FontRef<'_>) -> Result<FontInfo, MediaError> {
    extract_font_info_with_aliases(font).map(|(info, _)| info)
}

fn extract_font_info_with_aliases(
    font: &skrifa::FontRef<'_>,
) -> Result<(FontInfo, Vec<String>), MediaError> {
    // MetadataProvider's string helper prefers English strings and falls back
    // to the first record, which is what a file browser shows.
    let read = |id: u16| -> Option<String> {
        font.localized_strings(StringId::new(id))
            .english_or_first()
            .map(|value| value.to_string())
    };

    let id1 = read(1).map(|v| clean_name(&v)).filter(|v| !v.is_empty());
    let id2 = read(2).map(|v| clean_name(&v)).filter(|v| !v.is_empty());
    let id16 = read(16).map(|v| clean_name(&v)).filter(|v| !v.is_empty());
    let id17 = read(17).map(|v| clean_name(&v)).filter(|v| !v.is_empty());
    let id21 = read(21).map(|v| clean_name(&v)).filter(|v| !v.is_empty());
    let id22 = read(22).map(|v| clean_name(&v)).filter(|v| !v.is_empty());

    let (family, subfamily, alias_source) = if let Some(wws_family) = id21 {
        let include_id16 = id16
            .as_deref()
            .is_some_and(|name| name.eq_ignore_ascii_case(&wws_family));
        let sub = id22
            .clone()
            .or(id2.clone())
            .or(id17.clone())
            .unwrap_or_default();
        (wws_family, sub, FamilySource::Wws { include_id16 })
    } else if let (Some(typo_family), Some(legacy)) = (&id16, &id1) {
        let id1_base = strip_trailing_weight_and_slope(legacy);
        let distinct_subfamily = match &id17 {
            Some(typo_sub) => !is_weight_or_slope_only(typo_sub),
            None => {
                id1_base.len() > typo_family.len()
                    && id1_base
                        .get(..typo_family.len())
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(typo_family))
                    && matches!(
                        id1_base.as_bytes().get(typo_family.len()),
                        Some(b' ' | b'-')
                    )
            }
        };
        if !legacy.eq_ignore_ascii_case(typo_family)
            && !id1_base.is_empty()
            && !id1_base.eq_ignore_ascii_case(typo_family)
            && distinct_subfamily
        {
            let sub = id2.clone().or(id17.clone()).unwrap_or_default();
            (id1_base, sub, FamilySource::LegacyOnly)
        } else {
            let sub = id17.clone().or(id2.clone()).unwrap_or_default();
            (typo_family.clone(), sub, FamilySource::TypographicOrLegacy)
        }
    } else {
        let fam = id16.clone().or(id1.clone()).unwrap_or_default();
        let sub = id17.clone().or(id2.clone()).unwrap_or_default();
        (fam, sub, FamilySource::TypographicOrLegacy)
    };
    if family.is_empty() {
        return Err(MediaError::InvalidFont(
            "font has no family name".to_string(),
        ));
    }

    // fsType bit 0x0002 is "restricted licence embedding". When another
    // permission bit (0x0004 preview & print, 0x0008 editable) is also set, the
    // most permissive level applies. A font without an OS/2 table is unrestricted.
    let embedding_restricted = font
        .os2()
        .map(|os2| {
            let fs = os2.fs_type();
            (fs & 0x0002 != 0) && (fs & 0x000C == 0)
        })
        .unwrap_or(false);

    let licence = read(13).and_then(|value| {
        let cleaned = clean_text(&value, 200);
        if cleaned.is_empty() {
            None
        } else {
            Some(cleaned)
        }
    });

    let attributes = font.attributes();
    let lower = subfamily.to_ascii_lowercase();
    let italic = lower.contains("italic")
        || lower.contains("oblique")
        || !matches!(attributes.style, Style::Normal);

    let legacy_family = read(1);
    let raw_weight = font.os2().map_or(0.0, |_| attributes.weight.value());
    let weight = resolve_weight(raw_weight, &lower, || {
        [id22, id17, id2, legacy_family.clone()]
            .iter()
            .flatten()
            .find_map(|name| weight_from_name(name))
    });
    let bold = weight >= 600;
    let face_family = legacy_family
        .map(|value| clean_name(&value))
        .filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case(&family));
    let style = match (bold, italic) {
        (false, false) => FontFileStyle::Regular,
        (true, false) => FontFileStyle::Bold,
        (false, true) => FontFileStyle::Italic,
        (true, true) => FontFileStyle::BoldItalic,
    };

    let aliases = collect_family_aliases(font, &family, alias_source);

    Ok((
        FontInfo {
            family,
            subfamily,
            style,
            weight,
            italic,
            face_family,
            embedding_restricted,
            licence,
        },
        aliases,
    ))
}

pub(super) fn resolve_weight(
    raw: f32,
    subfamily: &str,
    named: impl FnOnce() -> Option<u16>,
) -> u16 {
    let stepped = step_weight(raw);
    if (100.0..=900.0).contains(&raw)
        && let Some(weight) = stepped
        && (raw - f32::from(weight)).abs() < 0.5
    {
        return weight;
    }
    let named_weight = named();
    // A generic "Regular" subfamily name carries no weight information, so
    // it must not override a concrete off-step OS/2 weight (Hiragino Sans
    // W2 declares 250 but subfamily "Regular"; M104 s10).
    if named_weight == Some(400)
        && (100.0..=900.0).contains(&raw)
        && stepped.is_some_and(|weight| weight != 400)
    {
        return stepped.unwrap_or(400);
    }
    named_weight.or(stepped).unwrap_or_else(|| {
        if ["bold", "black", "heavy"]
            .iter()
            .any(|word| subfamily.contains(word))
        {
            700
        } else {
            400
        }
    })
}

fn weight_from_name(name: &str) -> Option<u16> {
    let lower = name.to_ascii_lowercase();
    let mut words = lower
        .rsplit(|ch: char| ch.is_whitespace() || ch == '-' || ch == '_')
        .filter(|word| !word.is_empty())
        .skip_while(|word| matches!(*word, "italic" | "oblique"));
    let last = words.next()?;
    let prefix = words.next();
    match last {
        "thin" => Some(100),
        "extralight" | "ultralight" => Some(200),
        "light" if matches!(prefix, Some("extra" | "ultra")) => Some(200),
        "light" => Some(300),
        "regular" | "normal" => Some(400),
        "medium" => Some(500),
        "semibold" | "demibold" => Some(600),
        "bold" if matches!(prefix, Some("semi" | "demi")) => Some(600),
        "extrabold" | "ultrabold" => Some(800),
        "bold" if matches!(prefix, Some("extra" | "ultra")) => Some(800),
        "bold" => Some(700),
        "black" | "heavy" => Some(900),
        _ => None,
    }
}

/// Round an OS/2 weight to the nearest of `100..=900` in steps of 100.
fn step_weight(weight: f32) -> Option<u16> {
    if !weight.is_finite() || weight <= 0.0 {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let step = (weight / 100.0).round().clamp(1.0, 9.0) as u16;
    Some(step * 100)
}

/// Trim, drop control characters, and cap the name to 64 characters.
fn clean_name(value: &str) -> String {
    clean_text(value, 64)
}

/// Drop control characters, trim, and cap to `max_chars` characters.
fn clean_text(value: &str, max_chars: usize) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_string()
}
