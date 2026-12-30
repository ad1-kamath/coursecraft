//! Bundled font loading, custom course fonts, installed system fonts, and fallback resolution.

use std::collections::HashSet;
use std::sync::Arc;

use coursecraft_course::{Course, FontStyle};
use egui::{FontData, FontDefinitions, FontFamily, FontId};

use crate::media::{MediaFetch, MediaSource};

/// Loaded bytes and collection face index for an installed system font face.
#[derive(Clone, Debug)]
pub struct SystemFontData {
    pub bytes: Arc<[u8]>,
    pub face_index: u32,
}

/// An installed face found because it covers a character no font in use has.
#[derive(Clone, Debug)]
pub struct CoveringFace {
    /// The installed family the face belongs to.
    pub family: String,
    /// The weight (`100..=900`) the face really draws at: the ranked face's
    /// own weight, which a variable face reports as its default instance.
    pub weight: u16,
    /// Whether the face is italic or oblique.
    pub italic: bool,
    /// The face's bytes and collection index.
    pub data: SystemFontData,
}

/// Optional provider of installed system fonts (desktop only; absent on wasm).
pub trait SystemFontProvider: Send + Sync {
    /// Load the font face bytes for `(family, style)` if installed, falling
    /// back to `FontStyle::Regular` when the exact style is unavailable.
    fn load_face(&self, family: &str, style: FontStyle) -> Option<(FontStyle, SystemFontData)>;

    /// Load the installed face of `family` closest to `weight` (`100..=900`),
    /// upright or italic as asked when the family has it, with the weight it
    /// draws at and whether the face is italic. Defaults to the regular or bold face.
    fn load_face_weighted(
        &self,
        family: &str,
        weight: u16,
        italic: bool,
    ) -> Option<(u16, bool, SystemFontData)> {
        let (style, data) = self.load_face(family, style_for(weight >= 600, italic))?;
        Some((
            if style.is_bold() { 700 } else { 400 },
            style.is_italic(),
            data,
        ))
    }

    /// The weights installed for `family` (upright, or italic), lightest first.
    fn weights(&self, _family: &str, _italic: bool) -> Vec<u16> {
        Vec::new()
    }

    /// An installed face covering `ch`, preferring a face of `prefer` when
    /// it has one. `None` when no installed face covers it.
    fn face_covering(&self, _ch: char, _prefer: Option<&str>) -> Option<CoveringFace> {
        None
    }

    /// Like [`Self::face_covering`], for text drawn at `weight`
    /// (`100..=900`), upright or italic as asked, so bold text is covered
    /// by a bold face when one covers. The default asks at regular weight.
    fn face_covering_weighted(
        &self,
        ch: char,
        prefer: Option<&str>,
        _weight: u16,
        _italic: bool,
    ) -> Option<CoveringFace> {
        self.face_covering(ch, prefer)
    }

    /// One installed face covering every character in `chars`, so a run of
    /// mixed script text draws in a single face instead of a patchwork
    /// (M104 s10). The default asks [`Self::face_covering`] per character
    /// and accepts the answer only when every character gets the same face;
    /// providers with a real batch lookup override it.
    fn face_covering_all(&self, chars: &[char], prefer: Option<&str>) -> Option<CoveringFace> {
        let mut face: Option<CoveringFace> = None;
        for &ch in chars {
            if ch.is_whitespace() || ch.is_control() {
                continue;
            }
            let found = self.face_covering(ch, prefer)?;
            match &face {
                None => face = Some(found),
                Some(current) => {
                    if current.family != found.family
                        || current.data.face_index != found.data.face_index
                        || !(std::sync::Arc::ptr_eq(&current.data.bytes, &found.data.bytes)
                            || current.data.bytes == found.data.bytes)
                    {
                        return None;
                    }
                }
            }
        }
        face
    }

    /// Like [`Self::face_covering_all`], at the asked weight and slant.
    /// The default asks [`Self::face_covering_weighted`] per character.
    fn face_covering_all_weighted(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> Option<CoveringFace> {
        if weight == 400 && !italic {
            return self.face_covering_all(chars, prefer);
        }
        let mut face: Option<CoveringFace> = None;
        for &ch in chars {
            if ch.is_whitespace() || ch.is_control() {
                continue;
            }
            let found = self.face_covering_weighted(ch, prefer, weight, italic)?;
            match &face {
                None => face = Some(found),
                Some(current) => {
                    if current.family != found.family
                        || current.data.face_index != found.data.face_index
                        || !(std::sync::Arc::ptr_eq(&current.data.bytes, &found.data.bytes)
                            || current.data.bytes == found.data.bytes)
                    {
                        return None;
                    }
                }
            }
        }
        face
    }

    /// Like [`Self::face_covering_all_weighted`], also preferring the regional
    /// CJK face implied by `lang` (for example `zh-Hans`, `zh-Hant`, `zh-HK`,
    /// `ja`, or `ko`) when known.
    fn face_covering_all_weighted_for_lang(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        _lang: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> Option<CoveringFace> {
        self.face_covering_all_weighted(chars, prefer, weight, italic)
    }

    /// Whether any installed face covers `ch`. The default loads the face
    /// [`Self::face_covering`] would return; providers with a cheaper
    /// coverage check override it.
    fn covers_char(&self, ch: char, prefer: Option<&str>) -> bool {
        self.face_covering(ch, prefer).is_some()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn to_media_style(style: FontStyle) -> coursecraft_media::FontFileStyle {
    match style {
        FontStyle::Regular => coursecraft_media::FontFileStyle::Regular,
        FontStyle::Bold => coursecraft_media::FontFileStyle::Bold,
        FontStyle::Italic => coursecraft_media::FontFileStyle::Italic,
        FontStyle::BoldItalic => coursecraft_media::FontFileStyle::BoldItalic,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn from_media_style(style: coursecraft_media::FontFileStyle) -> FontStyle {
    match style {
        coursecraft_media::FontFileStyle::Regular => FontStyle::Regular,
        coursecraft_media::FontFileStyle::Bold => FontStyle::Bold,
        coursecraft_media::FontFileStyle::Italic => FontStyle::Italic,
        coursecraft_media::FontFileStyle::BoldItalic => FontStyle::BoldItalic,
    }
}

/// [`SystemFontProvider`] backed by [`coursecraft_media::system_fonts::SystemFontIndex`].
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub struct IndexFontProvider(pub Arc<coursecraft_media::system_fonts::SystemFontIndex>);

#[cfg(not(target_arch = "wasm32"))]
impl IndexFontProvider {
    pub fn desktop() -> &'static Self {
        static INDEX: std::sync::OnceLock<IndexFontProvider> = std::sync::OnceLock::new();
        INDEX.get_or_init(|| {
            Self(Arc::new(
                coursecraft_media::system_fonts::SystemFontIndex::scan_default(),
            ))
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl SystemFontProvider for IndexFontProvider {
    fn load_face(&self, family: &str, style: FontStyle) -> Option<(FontStyle, SystemFontData)> {
        let (_, face) = self.0.resolve_face(family, to_media_style(style))?;
        let bytes = self.0.load_face_bytes(face)?;
        Some((
            from_media_style(face.style),
            SystemFontData {
                bytes,
                face_index: face.face_index,
            },
        ))
    }

    fn load_face_weighted(
        &self,
        family: &str,
        weight: u16,
        italic: bool,
    ) -> Option<(u16, bool, SystemFontData)> {
        let (_, face) = self.0.resolve_weighted(family, weight, italic)?;
        let bytes = self.0.load_face_bytes(face)?;
        Some((
            face.weight,
            face.italic,
            SystemFontData {
                bytes,
                face_index: face.face_index,
            },
        ))
    }

    fn weights(&self, family: &str, italic: bool) -> Vec<u16> {
        self.0.weights(family, italic)
    }

    fn face_covering(&self, ch: char, prefer: Option<&str>) -> Option<CoveringFace> {
        self.face_covering_weighted(ch, prefer, 400, false)
    }

    fn face_covering_weighted(
        &self,
        ch: char,
        prefer: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> Option<CoveringFace> {
        let (family, face) = self.0.covering_face_styled(ch, prefer, weight, italic)?;
        Some(found_covering_face(
            family,
            face,
            self.0.load_face_bytes(face)?,
        ))
    }

    fn face_covering_all(&self, chars: &[char], prefer: Option<&str>) -> Option<CoveringFace> {
        self.face_covering_all_weighted(chars, prefer, 400, false)
    }

    fn face_covering_all_weighted(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> Option<CoveringFace> {
        self.face_covering_all_weighted_for_lang(chars, prefer, None, weight, italic)
    }

    fn face_covering_all_weighted_for_lang(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        lang: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> Option<CoveringFace> {
        let (family, face) = self
            .0
            .face_covering_chars_styled_with_lang(chars, prefer, lang, weight, italic)?;
        Some(found_covering_face(
            family,
            face,
            self.0.load_face_bytes(face)?,
        ))
    }

    fn covers_char(&self, ch: char, prefer: Option<&str>) -> bool {
        self.0.face_covering(ch, prefer).is_some()
    }
}

/// The covering face for one ranked installed face: the bytes, weight,
/// slant and collection index really drawn are the ranked face's own.
#[cfg(not(target_arch = "wasm32"))]
fn found_covering_face(
    family: &coursecraft_media::system_fonts::SystemFontFamily,
    face: &coursecraft_media::system_fonts::SystemFontFace,
    bytes: Arc<[u8]>,
) -> CoveringFace {
    CoveringFace {
        family: family.name.clone(),
        weight: face.weight,
        italic: face.italic,
        data: SystemFontData {
            bytes,
            face_index: face.face_index,
        },
    }
}

use coursecraft_media::text_metrics::{INTER_BOLD, INTER_BOLD_ITALIC, INTER_ITALIC, INTER_REGULAR};
const INTER_MEDIUM: &[u8] = include_bytes!("../fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../fonts/Inter-SemiBold.ttf");
use coursecraft_media::text_metrics::{SYMBOLS_FALLBACK, SYMBOLS_UNICODE};
const PHOSPHOR_REGULAR: &[u8] = include_bytes!("../fonts/Phosphor.ttf");
const PHOSPHOR_FILL: &[u8] = include_bytes!("../fonts/Phosphor-Fill.ttf");

fn be_i16(bytes: &[u8], at: usize) -> Option<i16> {
    be_u16(bytes, at).map(|v| v as i16)
}

fn write_be_u16(bytes: &mut [u8], at: usize, value: u16) -> bool {
    if let Some(slot) = bytes.get_mut(at..at.saturating_add(2)) {
        slot.copy_from_slice(&value.to_be_bytes());
        true
    } else {
        false
    }
}

fn write_be_i16(bytes: &mut [u8], at: usize, value: i16) -> bool {
    write_be_u16(bytes, at, value as u16)
}

fn write_be_u32(bytes: &mut [u8], at: usize, value: u32) -> bool {
    if let Some(slot) = bytes.get_mut(at..at.saturating_add(4)) {
        slot.copy_from_slice(&value.to_be_bytes());
        true
    } else {
        false
    }
}

/// Return a copy of SFNT font `bytes` with `hhea` and `OS/2` vertical line metrics
/// grown (never shrunk) so the font reports at least `min_ascent_em` above the
/// baseline and `min_descent_em` below it.
///
/// Returns `None` when the font already meets both bounds, when inputs are not
/// finite/positive, or when the font tables are missing or malformed.
fn current_vertical_metrics(
    bytes: &[u8],
    hhea: Option<(usize, usize, usize)>,
    os2: Option<(usize, usize, usize)>,
) -> Option<(i16, i16)> {
    if let Some((_, os2_off, _)) = os2
        && let Some(fs_sel) = be_u16(bytes, os2_off.checked_add(62)?)
        && (fs_sel & 0x0080) != 0
    {
        return Some((
            be_i16(bytes, os2_off.checked_add(68)?)?,
            be_i16(bytes, os2_off.checked_add(70)?)?,
        ));
    }
    if let Some((_, hhea_off, _)) = hhea {
        return Some((
            be_i16(bytes, hhea_off.checked_add(4)?)?,
            be_i16(bytes, hhea_off.checked_add(6)?)?,
        ));
    }
    let (_, os2_off, _) = os2?;
    Some((
        be_i16(bytes, os2_off.checked_add(68)?)?,
        be_i16(bytes, os2_off.checked_add(70)?)?,
    ))
}

fn patch_vertical_metric_tables(
    out: &mut [u8],
    head: (usize, usize, usize),
    hhea: Option<(usize, usize, usize)>,
    os2: Option<(usize, usize, usize)>,
    new_asc: i16,
    new_desc: i16,
) -> Option<()> {
    if let Some((hhea_entry, hhea_off, hhea_len)) = hhea {
        if !write_be_i16(out, hhea_off.checked_add(4)?, new_asc)
            || !write_be_i16(out, hhea_off.checked_add(6)?, new_desc)
        {
            return None;
        }
        let csum = sfnt_checksum(out.get(hhea_off..hhea_off.checked_add(hhea_len)?)?);
        if !write_be_u32(out, hhea_entry.checked_add(4)?, csum) {
            return None;
        }
    }
    if let Some((os2_entry, os2_off, os2_len)) = os2 {
        let win_asc =
            be_u16(out, os2_off.checked_add(74)?)?.max(u16::try_from(new_asc.max(0)).unwrap_or(0));
        let win_desc = be_u16(out, os2_off.checked_add(76)?)?.max(new_desc.unsigned_abs());
        if !write_be_i16(out, os2_off.checked_add(68)?, new_asc)
            || !write_be_i16(out, os2_off.checked_add(70)?, new_desc)
            || !write_be_u16(out, os2_off.checked_add(74)?, win_asc)
            || !write_be_u16(out, os2_off.checked_add(76)?, win_desc)
        {
            return None;
        }
        let csum = sfnt_checksum(out.get(os2_off..os2_off.checked_add(os2_len)?)?);
        if !write_be_u32(out, os2_entry.checked_add(4)?, csum) {
            return None;
        }
    }
    let (head_entry, head_off, head_len) = head;
    if !write_be_u32(out, head_off.checked_add(8)?, 0) {
        return None;
    }
    let head_csum = sfnt_checksum(out.get(head_off..head_off.checked_add(head_len)?)?);
    if !write_be_u32(out, head_entry.checked_add(4)?, head_csum) {
        return None;
    }
    let adj = 0xB1B0_AFBA_u32.wrapping_sub(sfnt_checksum(out));
    if !write_be_u32(out, head_off.checked_add(8)?, adj) {
        return None;
    }
    Some(())
}

/// Return a copy of SFNT font `bytes` with `hhea` and `OS/2` vertical line metrics
/// grown (never shrunk) so the font reports at least `min_ascent_em` above the
/// baseline and `min_descent_em` below it.
///
/// Returns `None` when the font already meets both bounds, when inputs are not
/// finite/positive, or when the font tables are missing or malformed.
#[must_use]
pub fn with_vertical_metrics(
    bytes: &[u8],
    min_ascent_em: f32,
    min_descent_em: f32,
) -> Option<Vec<u8>> {
    if !min_ascent_em.is_finite()
        || !min_descent_em.is_finite()
        || (min_ascent_em <= 0.0 && min_descent_em <= 0.0)
    {
        return None;
    }
    let clamped_asc_em = min_ascent_em.clamp(0.0, 2.5);
    let clamped_desc_em = min_descent_em.clamp(0.0, 2.0);
    let head = sfnt_table_entry(bytes, b"head").filter(|(_, _, len)| *len >= 20)?;
    let upem = be_u16(bytes, head.1.checked_add(18)?).filter(|&u| u > 0)?;
    let hhea = sfnt_table_entry(bytes, b"hhea").filter(|(_, _, len)| *len >= 10);
    let os2 = sfnt_table_entry(bytes, b"OS/2").filter(|(_, _, len)| *len >= 78);
    let (cur_asc, cur_desc) = current_vertical_metrics(bytes, hhea, os2)?;

    let target_asc = (clamped_asc_em * f32::from(upem))
        .ceil()
        .clamp(0.0, f32::from(i16::MAX)) as i16;
    let target_desc = -((clamped_desc_em * f32::from(upem))
        .ceil()
        .clamp(0.0, f32::from(i16::MAX)) as i16);
    let new_asc = cur_asc.max(target_asc);
    let new_desc = cur_desc.min(target_desc);
    if new_asc == cur_asc && new_desc == cur_desc {
        return None;
    }

    let mut out = bytes.to_vec();
    patch_vertical_metric_tables(&mut out, head, hhea, os2, new_asc, new_desc)?;
    Some(out)
}

fn be_u16(bytes: &[u8], at: usize) -> Option<u16> {
    bytes
        .get(at..at.saturating_add(2))
        .and_then(|b| b.try_into().ok())
        .map(u16::from_be_bytes)
}

fn be_u32(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at.saturating_add(4))
        .and_then(|b| b.try_into().ok())
        .map(u32::from_be_bytes)
}

/// The `(entry_offset, offset, length)` of table `tag` in an SFNT face, if present and in range.
pub(crate) fn sfnt_table_entry(bytes: &[u8], tag: &[u8; 4]) -> Option<(usize, usize, usize)> {
    let count = usize::from(be_u16(bytes, 4)?);
    for i in 0..count {
        let entry = 12usize.checked_add(i.checked_mul(16)?)?;
        if bytes.get(entry..entry.saturating_add(4))? == tag {
            let offset = usize::try_from(be_u32(bytes, entry.checked_add(8)?)?).ok()?;
            let length = usize::try_from(be_u32(bytes, entry.checked_add(12)?)?).ok()?;
            // The table must lie inside the file.
            let end = offset.checked_add(length)?;
            if end <= bytes.len() {
                return Some((entry, offset, length));
            }
            return None;
        }
    }
    None
}

/// The `(offset, length)` of table `tag` in an SFNT face, if present and in range.
fn sfnt_table(bytes: &[u8], tag: &[u8; 4]) -> Option<(usize, usize)> {
    sfnt_table_entry(bytes, tag).map(|(_, off, len)| (off, len))
}

/// Glyph offsets from a face's `loca` table (`head` says short or long).
fn glyph_offsets(bytes: &[u8]) -> Option<Vec<u64>> {
    let (head_off, head_len) = sfnt_table(bytes, b"head")?;
    if head_len < 52 {
        return None;
    }
    let format = i16::from_be_bytes(be_u16(bytes, head_off.checked_add(50)?)?.to_be_bytes());
    let (maxp_off, maxp_len) = sfnt_table(bytes, b"maxp")?;
    if maxp_len < 6 {
        return None;
    }
    let count = usize::from(be_u16(bytes, maxp_off.checked_add(4)?)?);
    let (loca_off, _) = sfnt_table(bytes, b"loca")?;
    let mut offsets = Vec::with_capacity(count.saturating_add(1));
    for i in 0..=count {
        let value = match format {
            0 => u64::from(be_u16(bytes, loca_off.checked_add(i.checked_mul(2)?)?)?) * 2,
            1 => u64::from(be_u32(bytes, loca_off.checked_add(i.checked_mul(4)?)?)?),
            _ => return None,
        };
        offsets.push(value);
    }
    Some(offsets)
}

/// A copy of `target` whose `.notdef` glyph (glyph 0) carries the outline of
/// `donor`'s `.notdef`, when the target's own `.notdef` is empty and the
/// donor's is not. The bundled Inter Regular, Bold, Italic and Bold Italic
/// faces ship an empty `.notdef`, so a character no font covers drew
/// nothing (its advance still took space); Medium and SemiBold ship the
/// usual visible box. All bundled Inter faces share units-per-em and the
/// `.notdef` advance, so transplanting the outline changes no advance,
/// metric or cmap: text that draws today draws byte-identically, and only
/// otherwise-invisible missing glyphs gain the box. Anything unexpected
/// (unreadable tables, mismatched units, a target that already draws)
/// returns `target` unchanged.
fn with_visible_notdef(target: &[u8], donor: &[u8]) -> Vec<u8> {
    let unchanged = || target.to_vec();
    let Some((t_glyf, t_glyf_len)) = sfnt_table(target, b"glyf") else {
        return unchanged();
    };
    let Some((d_glyf, d_glyf_len)) = sfnt_table(donor, b"glyf") else {
        return unchanged();
    };
    let (Some(t_offsets), Some(d_offsets)) = (glyph_offsets(target), glyph_offsets(donor)) else {
        return unchanged();
    };
    // Same units per em, or the transplanted outline would scale wrongly.
    let units_per_em = |bytes: &[u8]| -> Option<u16> {
        let (off, len) = sfnt_table(bytes, b"head")?;
        (len >= 20)
            .then(|| be_u16(bytes, off.checked_add(18)?))
            .flatten()
    };
    if units_per_em(target).is_none_or(|u| Some(u) != units_per_em(donor)) {
        return unchanged();
    }
    let (Some(&t0), Some(&t1), Some(&d0), Some(&d1)) = (
        t_offsets.first(),
        t_offsets.get(1),
        d_offsets.first(),
        d_offsets.get(1),
    ) else {
        return unchanged();
    };
    let (Ok(t0), Ok(t1), Ok(d0), Ok(d1)) = (
        usize::try_from(t0),
        usize::try_from(t1),
        usize::try_from(d0),
        usize::try_from(d1),
    ) else {
        return unchanged();
    };
    // Glyph 0 must sit at the start of `glyf` with a non-negative span;
    // any inverted or shifted `loca` entry is treated as hostile.
    if t0 != 0 || d1 <= d0 {
        return unchanged();
    }
    let Some(old_len) = t1.checked_sub(t0) else {
        return unchanged();
    };
    let Some(t_glyf_end) = t_glyf.checked_add(t_glyf_len) else {
        return unchanged();
    };
    let Some(t_glyph0_end) = t_glyf.checked_add(t1) else {
        return unchanged();
    };
    if t_glyph0_end > t_glyf_end {
        return unchanged();
    }
    // The target's `.notdef` is empty when it has no glyph data or its
    // outline declares zero contours.
    let target_empty = target
        .get(t_glyf..t_glyph0_end)
        .is_some_and(|g| g.is_empty() || be_u16(g, 0) == Some(0));
    if !target_empty {
        return unchanged(); // target already draws, or offsets are invalid
    }
    let Some(d_glyf_end) = d_glyf.checked_add(d_glyf_len) else {
        return unchanged();
    };
    let (Some(d_start), Some(d_end)) = (d_glyf.checked_add(d0), d_glyf.checked_add(d1)) else {
        return unchanged();
    };
    if d_end > d_glyf_end {
        return unchanged();
    }
    let Some(donor_glyph) = donor.get(d_start..d_end).filter(|g| !g.is_empty()) else {
        return unchanged();
    };
    let Some(tail) = target.get(t_glyph0_end..t_glyf_end) else {
        return unchanged();
    };
    // Short loca offsets are even; keep the replacement segment even too.
    let mut segment = donor_glyph.to_vec();
    if segment.len() % 2 == 1 {
        segment.push(0);
    }
    let mut new_glyf = Vec::with_capacity(segment.len().saturating_add(tail.len()));
    new_glyf.extend_from_slice(&segment);
    new_glyf.extend_from_slice(tail);
    // Rebuild loca for the shifted tail glyphs.
    let Some((t_head_off, _)) = sfnt_table(target, b"head") else {
        return unchanged();
    };
    let format = i16::from_be_bytes(
        be_u16(target, t_head_off.saturating_add(50))
            .unwrap_or_default()
            .to_be_bytes(),
    );
    let (Ok(seg_len_i64), Ok(old_len_i64)) = (i64::try_from(segment.len()), i64::try_from(old_len))
    else {
        return unchanged();
    };
    let Some(shift) = seg_len_i64.checked_sub(old_len_i64) else {
        return unchanged();
    };
    let mut new_loca = Vec::with_capacity(t_offsets.len().saturating_mul(4));
    for (index, &off) in t_offsets.iter().enumerate() {
        // Only glyphs after the replaced glyph 0 move with the segment.
        let shifted = if index == 0 {
            off as i64
        } else {
            (off as i64).saturating_add(shift)
        };
        if shifted < 0 {
            return unchanged();
        }
        match format {
            0 => {
                let Ok(half) = u16::try_from(shifted / 2) else {
                    return unchanged();
                };
                if shifted % 2 != 0 {
                    return unchanged();
                }
                new_loca.extend_from_slice(&half.to_be_bytes());
            }
            1 => {
                let Ok(v) = u32::try_from(shifted) else {
                    return unchanged();
                };
                new_loca.extend_from_slice(&v.to_be_bytes());
            }
            _ => return unchanged(),
        }
    }
    // Reassemble: header and directory first, then each table 4-aligned,
    // with glyf and loca replaced. The original directory order is kept.
    let Some(count) = be_u16(target, 4).map(usize::from) else {
        return unchanged();
    };
    let header_len = 12usize.saturating_add(count.saturating_mul(16));
    let mut out: Vec<u8> = Vec::with_capacity(header_len.saturating_add(new_glyf.len()));
    out.extend_from_slice(target.get(..header_len).unwrap_or_default());
    if out.len() != header_len {
        return unchanged();
    }
    let mut placements: Vec<(usize, usize, usize)> = Vec::with_capacity(count);
    for i in 0..count {
        let entry = 12usize.saturating_add(i.saturating_mul(16));
        let Some(tag) = target.get(entry..entry.saturating_add(4)) else {
            return unchanged();
        };
        let (data_off, data_len) = if tag == b"glyf" {
            (out.len(), new_glyf.len())
        } else if tag == b"loca" {
            (out.len(), new_loca.len())
        } else {
            let Ok(tag4) = <&[u8; 4]>::try_from(tag) else {
                return unchanged();
            };
            let Some((off, len)) = sfnt_table(target, tag4) else {
                return unchanged();
            };
            let Some(data) = target.get(off..off.saturating_add(len)) else {
                return unchanged();
            };
            let data_off = out.len();
            out.extend_from_slice(data);
            // Pad to the next 4-byte boundary.
            while !out.len().is_multiple_of(4) {
                out.push(0);
            }
            placements.push((entry, data_off, len));
            continue;
        };
        if tag == b"glyf" {
            out.extend_from_slice(&new_glyf);
        } else {
            out.extend_from_slice(&new_loca);
        }
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        placements.push((entry, data_off, data_len));
    }
    // The glyf segment was appended out of directory order above when an
    // earlier table came first in the directory; placements recorded the
    // real offsets, so just patch the directory entries now.
    for (entry, off, len) in placements {
        let Some(off_bytes) = u32::try_from(off).ok() else {
            return unchanged();
        };
        let Some(len_bytes) = u32::try_from(len).ok() else {
            return unchanged();
        };
        out[entry.saturating_add(8)..entry.saturating_add(12)]
            .copy_from_slice(&off_bytes.to_be_bytes());
        out[entry.saturating_add(12)..entry.saturating_add(16)]
            .copy_from_slice(&len_bytes.to_be_bytes());
        // Checksums of the two replaced tables no longer match their data;
        // zero them rather than keep a wrong value.
        let tag = out[entry..entry.saturating_add(4)].to_vec();
        if tag == b"glyf" || tag == b"loca" {
            out[entry.saturating_add(4)..entry.saturating_add(8)].fill(0);
        }
        let _ = &tag;
    }
    out
}

/// [`with_visible_notdef`] applied to one bundled Inter face, computed once.
fn visible_notdef_face(
    bytes: &'static [u8],
    slot: &'static std::sync::OnceLock<Vec<u8>>,
) -> Vec<u8> {
    slot.get_or_init(|| with_visible_notdef(bytes, INTER_MEDIUM))
        .clone()
}

static INTER_REGULAR_VISIBLE_NOTDEF: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
static INTER_BOLD_VISIBLE_NOTDEF: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
static INTER_ITALIC_VISIBLE_NOTDEF: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
static INTER_BOLD_ITALIC_VISIBLE_NOTDEF: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();

pub(crate) struct Bng2VatuPatch {
    pub(crate) gsub_dir_entry: usize,
    pub(crate) gsub_off: usize,
    pub(crate) gsub_len: usize,
    pub(crate) lookup_count_off: usize,
}

pub(crate) fn sfnt_checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    let (chunks, rem) = data.as_chunks::<4>();
    for &chunk in chunks {
        sum = sum.wrapping_add(u32::from_be_bytes(chunk));
    }
    if !rem.is_empty() {
        let mut padded = [0u8; 4];
        for (dst, &src) in padded.iter_mut().zip(rem.iter()) {
            *dst = src;
        }
        sum = sum.wrapping_add(u32::from_be_bytes(padded));
    }
    sum
}

fn tick_budget(steps_left: &mut usize) -> bool {
    if *steps_left == 0 {
        return false;
    }
    *steps_left -= 1;
    true
}

struct ScriptFeatureRefs {
    bng2_features: Vec<usize>,
    bng2_seen: Vec<bool>,
    other_script_features: Vec<bool>,
    required_features: Vec<bool>,
}

fn record_lang_sys_features(
    ls: &[u8],
    is_bng2: bool,
    feature_count: usize,
    refs: &mut ScriptFeatureRefs,
    steps_left: &mut usize,
) -> Option<()> {
    if !tick_budget(steps_left) {
        return None;
    }
    let req_idx = be_u16(ls, 2)?;
    let f_count = usize::from(be_u16(ls, 4)?);
    if 6usize.checked_add(f_count.checked_mul(2)?)? > ls.len() {
        return None;
    }
    if req_idx != 0xFFFF {
        let r = usize::from(req_idx);
        *refs.required_features.get_mut(r)? = true;
        if is_bng2 {
            let seen = refs.bng2_seen.get_mut(r)?;
            if !*seen {
                *seen = true;
                refs.bng2_features.push(r);
            }
        } else {
            *refs.other_script_features.get_mut(r)? = true;
        }
    }
    for j in 0..f_count {
        if !tick_budget(steps_left) {
            return None;
        }
        let fidx = usize::from(be_u16(ls, 6usize.checked_add(j.checked_mul(2)?)?)?);
        if fidx >= feature_count {
            return None;
        }
        if is_bng2 {
            let seen = refs.bng2_seen.get_mut(fidx)?;
            if !*seen {
                *seen = true;
                refs.bng2_features.push(fidx);
            }
        } else {
            *refs.other_script_features.get_mut(fidx)? = true;
        }
    }
    Some(())
}

fn collect_script_feature_refs(
    sl: &[u8],
    feature_count: usize,
    steps_left: &mut usize,
) -> Option<ScriptFeatureRefs> {
    let script_count = usize::from(be_u16(sl, 0)?);
    if 2usize.checked_add(script_count.checked_mul(6)?)? > sl.len() {
        return None;
    }
    let mut found_bng2 = false;
    let mut refs = ScriptFeatureRefs {
        bng2_features: Vec::new(),
        bng2_seen: vec![false; feature_count],
        other_script_features: vec![false; feature_count],
        required_features: vec![false; feature_count],
    };
    let mut seen_scripts = std::collections::HashSet::new();
    let mut seen_lang_sys = std::collections::HashSet::new();
    for i in 0..script_count {
        if !tick_budget(steps_left) {
            return None;
        }
        let rec = 2usize.checked_add(i.checked_mul(6)?)?;
        let is_bng2 = sl.get(rec..rec.checked_add(4)?)? == b"bng2";
        found_bng2 |= is_bng2;
        let s_off = usize::from(be_u16(sl, rec.checked_add(4)?)?);
        if !seen_scripts.insert((is_bng2, s_off)) {
            continue;
        }
        let s_tbl = sl.get(s_off..)?;
        let default_ls_off = usize::from(be_u16(s_tbl, 0)?);
        let ls_count = usize::from(be_u16(s_tbl, 2)?);
        if 4usize.checked_add(ls_count.checked_mul(6)?)? > s_tbl.len() {
            return None;
        }
        if default_ls_off != 0 {
            let abs_ls = s_off.checked_add(default_ls_off)?;
            if seen_lang_sys.insert((is_bng2, abs_ls)) {
                record_lang_sys_features(
                    s_tbl.get(default_ls_off..)?,
                    is_bng2,
                    feature_count,
                    &mut refs,
                    steps_left,
                )?;
            }
        }
        for k in 0..ls_count {
            if !tick_budget(steps_left) {
                return None;
            }
            let ls_rec = 4usize.checked_add(k.checked_mul(6)?)?;
            let ls_off = usize::from(be_u16(s_tbl, ls_rec.checked_add(4)?)?);
            let abs_ls = s_off.checked_add(ls_off)?;
            if seen_lang_sys.insert((is_bng2, abs_ls)) {
                record_lang_sys_features(
                    s_tbl.get(ls_off..)?,
                    is_bng2,
                    feature_count,
                    &mut refs,
                    steps_left,
                )?;
            }
        }
    }
    if !found_bng2 {
        return None;
    }
    refs.bng2_features.sort_unstable();
    Some(refs)
}

fn find_unshared_vatu_count_offset(
    fl: &[u8],
    feature_count: usize,
    feature_records_end: usize,
    refs: &ScriptFeatureRefs,
    steps_left: &mut usize,
) -> Option<usize> {
    let mut target_fidx: Option<usize> = None;
    for &fidx in &refs.bng2_features {
        if !tick_budget(steps_left) {
            return None;
        }
        let rec = 2usize.checked_add(fidx.checked_mul(6)?)?;
        if fl.get(rec..rec.checked_add(4)?)? == b"vatu" {
            if target_fidx.is_some() {
                // More than one bng2 vatu feature record is unexpected.
                return None;
            }
            target_fidx = Some(fidx);
        }
    }
    let target_fidx = target_fidx?;
    if refs.other_script_features.get(target_fidx) != Some(&false)
        || refs.required_features.get(target_fidx) != Some(&false)
    {
        return None;
    }

    let target_rec = 2usize.checked_add(target_fidx.checked_mul(6)?)?;
    let target_feat_off = usize::from(be_u16(fl, target_rec.checked_add(4)?)?);
    if target_feat_off < feature_records_end {
        return None;
    }
    let target_tbl = fl.get(target_feat_off..)?;
    if target_tbl.len() < 4 {
        return None;
    }
    let lookup_count = usize::from(be_u16(target_tbl, 2)?);
    if lookup_count == 0 || 4usize.checked_add(lookup_count.checked_mul(2)?)? > target_tbl.len() {
        return None;
    }
    let target_count_start = target_feat_off.checked_add(2)?;
    let target_count_end = target_count_start.checked_add(2)?;

    // Reject if any other FeatureRecord shares or overlaps the bytes we zero.
    for j in 0..feature_count {
        if !tick_budget(steps_left) {
            return None;
        }
        if j == target_fidx {
            continue;
        }
        let rec = 2usize.checked_add(j.checked_mul(6)?)?;
        let other_off = usize::from(be_u16(fl, rec.checked_add(4)?)?);
        let other_tbl = fl.get(other_off..)?;
        if other_tbl.len() < 4 {
            return None;
        }
        let other_count = usize::from(be_u16(other_tbl, 2)?);
        let other_end = other_off.checked_add(4usize.checked_add(other_count.checked_mul(2)?)?)?;
        if other_end > fl.len() {
            return None;
        }
        if other_off == target_feat_off
            || (other_off < target_count_end && target_count_start < other_end)
        {
            return None;
        }
    }
    Some(target_count_start)
}

/// Locate the `lookupIndexCount` field of a unique, unshared `bng2` `vatu`
/// feature in a single-font SFNT `GSUB` table. Returns `None` if anything is
/// absent, shared, overlapping, already zero, or malformed.
pub(crate) fn find_bng2_vatu_patch(bytes: &[u8]) -> Option<Bng2VatuPatch> {
    let sfnt_tag = bytes.get(..4)?;
    if !matches!(sfnt_tag, b"\x00\x01\x00\x00" | b"OTTO" | b"true" | b"typ1") {
        return None;
    }
    let (gsub_dir_entry, gsub_off, gsub_len) = sfnt_table_entry(bytes, b"GSUB")?;
    if gsub_dir_entry.checked_add(16)? > bytes.len() {
        return None;
    }
    let gsub_end = gsub_off.checked_add(gsub_len)?;
    let gsub = bytes.get(gsub_off..gsub_end)?;
    let major = be_u16(gsub, 0)?;
    let minor = be_u16(gsub, 2)?;
    let valid_version =
        major == 1 && (minor == 0 || (minor == 1 && gsub.len() >= 14 && be_u32(gsub, 10)? == 0));
    if !valid_version {
        return None;
    }

    let script_list_off = usize::from(be_u16(gsub, 4)?);
    let feature_list_off = usize::from(be_u16(gsub, 6)?);
    let sl = gsub.get(script_list_off..)?;
    let fl = gsub.get(feature_list_off..)?;

    let feature_count = usize::from(be_u16(fl, 0)?);
    let feature_records_end = 2usize.checked_add(feature_count.checked_mul(6)?)?;
    if feature_records_end > fl.len() {
        return None;
    }

    let mut steps_left = gsub.len().saturating_mul(8).min(8_000_000);
    let refs = collect_script_feature_refs(sl, feature_count, &mut steps_left)?;
    let target_count_start = find_unshared_vatu_count_offset(
        fl,
        feature_count,
        feature_records_end,
        &refs,
        &mut steps_left,
    )?;

    let lookup_count_off = gsub_off
        .checked_add(feature_list_off)?
        .checked_add(target_count_start)?;
    if lookup_count_off.checked_add(2)? > gsub_end {
        return None;
    }

    Some(Bng2VatuPatch {
        gsub_dir_entry,
        gsub_off,
        gsub_len,
        lookup_count_off,
    })
}

/// Return a copy of `bytes` whose `GSUB` `bng2` `vatu` feature has its
/// `lookupIndexCount` set to `0`, keeping the original file length and
/// updating table checksums.
///
/// Workaround for a shaping fault in `harfrust 0.12.0` (used by `epaint
/// 0.37.0`): for Indic new-spec script `bng2`, `zero_context` evaluates to
/// `false`, so contextual `vatu` `would_substitute` checks ignore backtrack
/// context and falsely treat `র`/`ব` as below-base consonants. In the
/// bundled Google Sans font this prevents `প্র`, `গ্র`, `ম্ব`, `ড্র`, `স্ব`,
/// and similar Bengali clusters from joining.
///
/// Applied only to the interface fallback font (never to course fonts,
/// installed fonts, or published packages). Remove this workaround once a
/// fixed `harfrust` release ships (fixed in harfrust 0.16.0) and test
/// `m111_s1d_harfrust_workaround_still_needed` fails telling you to remove it.
///
/// Every offset and length is bounds-checked; anything unexpected (no `GSUB`,
/// no `bng2`, no `vatu`, a feature record or table shared with another script
/// or feature, or malformed offsets) returns `bytes` unchanged.
fn aligned_be_u32(bytes: &[u8], word_off: usize) -> u32 {
    let mut buf = [0u8; 4];
    for (i, dst) in buf.iter_mut().enumerate() {
        if let Some(&b) = bytes.get(word_off.saturating_add(i)) {
            *dst = b;
        }
    }
    u32::from_be_bytes(buf)
}

fn apply_bng2_vatu_patch(bytes: &[u8], patch: &Bng2VatuPatch) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let lc_start = patch.lookup_count_off;
    let lc_end = lc_start.saturating_add(2);
    // Track 4-byte-aligned words touched so head.checkSumAdjustment updates in O(1).
    let w0 = lc_start & !3;
    let w1 = lc_end.saturating_sub(1) & !3;
    let mut old_sum = aligned_be_u32(&out, w0);
    if w1 != w0 {
        old_sum = old_sum.wrapping_add(aligned_be_u32(&out, w1));
    }
    let dir_csum_off = patch.gsub_dir_entry.saturating_add(4);
    let old_dir_csum = be_u32(&out, dir_csum_off).unwrap_or(0);
    old_sum = old_sum.wrapping_add(old_dir_csum);

    if let Some(slot) = out.get_mut(lc_start..lc_end) {
        slot.fill(0);
    } else {
        return bytes.to_vec();
    }

    let mut new_sum = aligned_be_u32(&out, w0);
    if w1 != w0 {
        new_sum = new_sum.wrapping_add(aligned_be_u32(&out, w1));
    }
    let mut new_dir_csum = old_dir_csum;
    if let Some(gsub_end) = patch.gsub_off.checked_add(patch.gsub_len)
        && let Some(gsub) = out.get(patch.gsub_off..gsub_end)
    {
        new_dir_csum = sfnt_checksum(gsub);
        if let Some(csum_slot) = out.get_mut(dir_csum_off..dir_csum_off.saturating_add(4)) {
            csum_slot.copy_from_slice(&new_dir_csum.to_be_bytes());
        }
    }
    new_sum = new_sum.wrapping_add(new_dir_csum);

    if let Some((_, head_off, head_len)) = sfnt_table_entry(&out, b"head")
        && head_len >= 12
        && let Some(adj_start) = head_off.checked_add(8)
        && let Some(adj_end) = adj_start.checked_add(4)
        && !(adj_start < lc_end && lc_start < adj_end)
        && let Some(old_adj) = be_u32(&out, adj_start)
        && let Some(slot) = out.get_mut(adj_start..adj_end)
    {
        let new_adj = old_adj.wrapping_add(old_sum).wrapping_sub(new_sum);
        slot.copy_from_slice(&new_adj.to_be_bytes());
    }
    out
}

#[must_use]
pub fn without_bng2_vatu(bytes: &[u8]) -> Vec<u8> {
    let Some(patch) = find_bng2_vatu_patch(bytes) else {
        return bytes.to_vec();
    };
    apply_bng2_vatu_patch(bytes, &patch)
}

/// Zero out strong negative RTL `PairPos` format-2 kerns in the `arab` script's
/// `kern` feature (e.g. `rehar.fina + kafar.init`, `xp = xa = -140`) inside the
/// in-memory UI fallback font only.
///
/// Workaround for an `epaint`/`harfrust` RTL kerning placement interaction: on
/// pairs where `XPlacement == XAdvance <= -90`, the preceding initial tooth
/// (`ٹ`, `پ`, `ت`, etc.) shifts rightward into the space before the word, making
/// text like `"3 ٹرگرز"` visually collapse to `"3ٹرگرز"`. Every offset is
/// bounds-checked; malformed or unexpected tables leave `bytes` unchanged.
#[must_use]
fn collect_arab_kern_lookups(
    sl: &[u8],
    fl: &[u8],
    lookup_count: usize,
    steps_left: &mut usize,
) -> Option<Vec<usize>> {
    let script_count = be_u16(sl, 0).map(usize::from)?;
    if script_count
        .checked_mul(6)
        .and_then(|n| 2usize.checked_add(n))?
        > sl.len()
    {
        return None;
    }
    let mut arab_script_off = None;
    for i in 0..script_count {
        if !tick_budget(steps_left) {
            return None;
        }
        let rec_off = 2usize.saturating_add(i.saturating_mul(6));
        if sl.get(rec_off..rec_off.saturating_add(4)) == Some(b"arab") {
            arab_script_off = be_u16(sl, rec_off.saturating_add(4)).map(usize::from);
            break;
        }
    }
    let arab_tbl = sl.get(arab_script_off?..)?;
    let def_lang_off = be_u16(arab_tbl, 0).map(usize::from)?;
    let lang_tbl = arab_tbl.get(def_lang_off..)?;
    let feat_idx_count = be_u16(lang_tbl, 4).map(usize::from)?;
    if feat_idx_count
        .checked_mul(2)
        .and_then(|n| 6usize.checked_add(n))?
        > lang_tbl.len()
    {
        return None;
    }
    let feature_count = be_u16(fl, 0).map(usize::from)?;
    if feature_count
        .checked_mul(6)
        .and_then(|n| 2usize.checked_add(n))?
        > fl.len()
    {
        return None;
    }
    let mut seen_features = vec![false; feature_count];
    let mut seen_lookups = vec![false; lookup_count];
    let mut kern_lookups = Vec::new();
    for i in 0..feat_idx_count {
        if !tick_budget(steps_left) {
            return None;
        }
        let Some(fi) =
            be_u16(lang_tbl, 6usize.saturating_add(i.saturating_mul(2))).map(usize::from)
        else {
            continue;
        };
        if fi >= feature_count {
            continue;
        }
        if let Some(seen) = seen_features.get_mut(fi) {
            if *seen {
                continue;
            }
            *seen = true;
        }
        let rec_off = 2usize.saturating_add(fi.saturating_mul(6));
        if fl.get(rec_off..rec_off.saturating_add(4)) != Some(b"kern") {
            continue;
        }
        let Some(ft_off) = be_u16(fl, rec_off.saturating_add(4)).map(usize::from) else {
            continue;
        };
        let Some(ft) = fl.get(ft_off..) else {
            continue;
        };
        let Some(lcount) = be_u16(ft, 2).map(usize::from) else {
            continue;
        };
        if lcount.checked_mul(2).and_then(|n| 4usize.checked_add(n))? > ft.len() {
            return None;
        }
        for j in 0..lcount {
            if !tick_budget(steps_left) {
                return None;
            }
            if let Some(li) =
                be_u16(ft, 4usize.saturating_add(j.saturating_mul(2))).map(usize::from)
                && li < lookup_count
                && let Some(seen) = seen_lookups.get_mut(li)
                && !*seen
            {
                *seen = true;
                kern_lookups.push(li);
            }
        }
    }
    Some(kern_lookups)
}

#[must_use]
pub fn without_strong_arab_pair_kern(bytes: &[u8]) -> Vec<u8> {
    if bytes.len() < 12 {
        return bytes.to_vec();
    }
    let Some(sfnt_tag) = bytes.get(0..4) else {
        return bytes.to_vec();
    };
    if !matches!(sfnt_tag, b"\x00\x01\x00\x00" | b"OTTO" | b"true" | b"typ1") {
        return bytes.to_vec();
    }
    let Some((gpos_dir_entry, gpos_off, gpos_len)) = sfnt_table_entry(bytes, b"GPOS") else {
        return bytes.to_vec();
    };
    let Some(gpos_end) = gpos_off.checked_add(gpos_len) else {
        return bytes.to_vec();
    };
    let Some(gpos) = bytes.get(gpos_off..gpos_end) else {
        return bytes.to_vec();
    };
    let (Some(major), Some(minor)) = (be_u16(gpos, 0), be_u16(gpos, 2)) else {
        return bytes.to_vec();
    };
    if major != 1 || minor > 1 {
        return bytes.to_vec();
    }
    let (Some(sl_off), Some(fl_off), Some(ll_off)) = (
        be_u16(gpos, 4).map(usize::from),
        be_u16(gpos, 6).map(usize::from),
        be_u16(gpos, 8).map(usize::from),
    ) else {
        return bytes.to_vec();
    };
    let (Some(sl), Some(fl), Some(ll)) =
        (gpos.get(sl_off..), gpos.get(fl_off..), gpos.get(ll_off..))
    else {
        return bytes.to_vec();
    };
    let mut steps_left = gpos.len().saturating_mul(8).min(8_000_000);
    let Some(lookup_count) = be_u16(ll, 0).map(usize::from) else {
        return bytes.to_vec();
    };
    let Some(ll_end) = lookup_count
        .checked_mul(2)
        .and_then(|n| 2usize.checked_add(n))
    else {
        return bytes.to_vec();
    };
    if ll_end > ll.len() {
        return bytes.to_vec();
    }
    let Some(kern_lookups) = collect_arab_kern_lookups(sl, fl, lookup_count, &mut steps_left)
    else {
        return bytes.to_vec();
    };
    let mut seen_subtables = std::collections::HashSet::new();
    let mut patch_offs: Vec<(usize, usize)> = Vec::new();
    for li in kern_lookups {
        if !tick_budget(&mut steps_left) {
            return bytes.to_vec();
        }
        if li >= lookup_count {
            continue;
        }
        let Some(lk_rel) = be_u16(ll, 2usize.saturating_add(li.saturating_mul(2))).map(usize::from)
        else {
            continue;
        };
        let Some(lk) = ll.get(lk_rel..) else {
            continue;
        };
        let Some(lk_type) = be_u16(lk, 0) else {
            continue;
        };
        if lk_type != 2 {
            continue;
        }
        let Some(st_count) = be_u16(lk, 4).map(usize::from) else {
            continue;
        };
        let Some(lk_end) = st_count.checked_mul(2).and_then(|n| 6usize.checked_add(n)) else {
            return bytes.to_vec();
        };
        if lk_end > lk.len() {
            return bytes.to_vec();
        }
        for s in 0..st_count {
            if !tick_budget(&mut steps_left) {
                return bytes.to_vec();
            }
            let Some(st_rel) =
                be_u16(lk, 6usize.saturating_add(s.saturating_mul(2))).map(usize::from)
            else {
                continue;
            };
            let Some(abs_st) = lk_rel.checked_add(st_rel) else {
                continue;
            };
            if !seen_subtables.insert(abs_st) {
                continue;
            }
            let Some(st) = lk.get(st_rel..) else {
                continue;
            };
            let Some(fmt) = be_u16(st, 0) else {
                continue;
            };
            if fmt != 2 {
                continue;
            }
            let (Some(vf1), Some(vf2), Some(c1_cnt), Some(c2_cnt)) = (
                be_u16(st, 4),
                be_u16(st, 6),
                be_u16(st, 12).map(usize::from),
                be_u16(st, 14).map(usize::from),
            ) else {
                continue;
            };
            // Only touch format-2 tables carrying `XPlacement | XAdvance` (+ optional device offsets)
            // in Value1 and nothing in Value2 (matches `0x05` or `0x55`).
            if vf2 != 0 || !matches!(vf1, 0x0005 | 0x0055) {
                continue;
            }
            let rec_size = if vf1 == 0x0055 { 8usize } else { 4usize };
            let Some(total_recs) = c1_cnt.checked_mul(c2_cnt) else {
                continue;
            };
            let Some(bytes_len) = total_recs.checked_mul(rec_size) else {
                continue;
            };
            let Some(table_end) = 16usize.checked_add(bytes_len) else {
                continue;
            };
            if table_end > st.len() {
                continue;
            }
            let Some(base_in_file) = gpos_off
                .checked_add(ll_off)
                .and_then(|v| v.checked_add(lk_rel))
                .and_then(|v| v.checked_add(st_rel))
                .and_then(|v| v.checked_add(16))
            else {
                continue;
            };
            for r in 0..total_recs {
                if !tick_budget(&mut steps_left) {
                    return bytes.to_vec();
                }
                let rel = 16usize.saturating_add(r.saturating_mul(rec_size));
                let (Some(xp), Some(xa)) = (
                    be_u16(st, rel).map(|v| v as i16),
                    be_u16(st, rel.saturating_add(2)).map(|v| v as i16),
                ) else {
                    continue;
                };
                if xp == xa
                    && xa <= -90
                    && let Some(file_off) = base_in_file.checked_add(r.saturating_mul(rec_size))
                    && let Some(end) = file_off.checked_add(rec_size)
                    && end <= gpos_end
                {
                    patch_offs.push((file_off, rec_size));
                }
            }
        }
    }
    if patch_offs.is_empty() {
        return bytes.to_vec();
    }
    let mut out = bytes.to_vec();
    for &(off, len) in &patch_offs {
        if let Some(slot) = out.get_mut(off..off.saturating_add(len)) {
            slot.fill(0);
        }
    }
    let dir_csum_off = gpos_dir_entry.saturating_add(4);
    let old_gpos_csum = be_u32(&out, dir_csum_off).unwrap_or(0);
    let new_gpos_csum = out
        .get(gpos_off..gpos_end)
        .map_or(old_gpos_csum, sfnt_checksum);
    if let Some(slot) = out.get_mut(dir_csum_off..dir_csum_off.saturating_add(4)) {
        slot.copy_from_slice(&new_gpos_csum.to_be_bytes());
    }
    if let Some((_, head_off, head_len)) = sfnt_table_entry(&out, b"head")
        && head_len >= 12
        && let Some(adj_start) = head_off.checked_add(8)
        && let Some(adj_end) = adj_start.checked_add(4)
        && let Some(slot) = out.get_mut(adj_start..adj_end)
    {
        slot.fill(0);
        let full = sfnt_checksum(&out);
        let adj = 0xB1B0_AFBA_u32.wrapping_sub(full);
        if let Some(slot) = out.get_mut(adj_start..adj_end) {
            slot.copy_from_slice(&adj.to_be_bytes());
        }
    }
    out
}

#[cfg(all(feature = "ui-fonts", not(target_arch = "wasm32")))]
const GOOGLE_SANS: &[u8] = include_bytes!("../fonts/GoogleSans.ttf");

const UI_FALLBACK_REGULAR: &str = "ui_fallback_regular";
const UI_LANGUAGE_NAMES_FALLBACK: &str = "ui_language_names_fallback";
#[cfg(not(all(feature = "ui-fonts", not(target_arch = "wasm32"))))]
const GOOGLE_SANS_LANGUAGE_NAMES: &[u8] = include_bytes!("../fonts/GoogleSans-LanguageNames.ttf");
const UI_FALLBACK_MEDIUM: &str = "ui_fallback_medium";
const UI_FALLBACK_SEMIBOLD: &str = "ui_fallback_semibold";
const UI_FALLBACK_BOLD: &str = "ui_fallback_bold";
const UI_LOCALE_CJK_KEY: &str = "ui_locale_cjk";
const UI_LOCALE_CJK_BOLD_KEY: &str = "ui_locale_cjk_bold";

/// Zero-copy wrapper letting an `Arc<[u8]>` serve as an `egui::epaint::text::Blob`
/// so large CJK `.ttc` collections are never duplicated when handed to egui.
struct SharedFontBytes(Arc<[u8]>);

impl AsRef<[u8]> for SharedFontBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

fn shared_font_data(bytes: &Arc<[u8]>, face_index: u32) -> FontData {
    let blob: egui::epaint::text::Blob = Arc::new(SharedFontBytes(Arc::clone(bytes)));
    FontData::from_blob(blob, face_index)
}

const UI_METRIC_REGULAR: &str = "ui_metric_regular";
const UI_METRIC_MEDIUM: &str = "ui_metric_medium";
const UI_METRIC_SEMIBOLD: &str = "ui_metric_semibold";
const UI_METRIC_BOLD: &str = "ui_metric_bold";
const UI_METRIC_ITALIC: &str = "ui_metric_italic";
const UI_METRIC_BOLD_ITALIC: &str = "ui_metric_bold_italic";

const UI_FAMILY_SPECS: &[(&str, &str, &str, &str)] = &[
    (
        "ui",
        "inter_regular",
        UI_METRIC_REGULAR,
        UI_FALLBACK_REGULAR,
    ),
    (
        "ui-medium",
        "inter_medium",
        UI_METRIC_MEDIUM,
        UI_FALLBACK_MEDIUM,
    ),
    (
        "ui-semibold",
        "inter_semibold",
        UI_METRIC_SEMIBOLD,
        UI_FALLBACK_SEMIBOLD,
    ),
    ("ui-bold", "inter_bold", UI_METRIC_BOLD, UI_FALLBACK_BOLD),
    (
        "ui-italic",
        "inter_italic",
        UI_METRIC_ITALIC,
        UI_FALLBACK_REGULAR,
    ),
    (
        "ui-bold-italic",
        "inter_bold_italic",
        UI_METRIC_BOLD_ITALIC,
        UI_FALLBACK_BOLD,
    ),
];

/// Fallback tail shared by Inter, course, and system slide font chains.
/// Never includes interface-only fonts (`ui_fallback_*` or `ui_locale_cjk`).
const SLIDE_FALLBACK_TAIL: &[&str] = &["symbols_fallback", "symbols_unicode", "phosphor_regular"];

fn is_ui_font_family(family: &FontFamily) -> bool {
    family_key(family).is_some_and(|name| {
        UI_FAMILY_SPECS
            .iter()
            .any(|(ui_name, _, _, _)| *ui_name == name)
    })
}

fn slide_fallback_chain() -> Vec<String> {
    let mut chain = Vec::with_capacity(1 + SLIDE_FALLBACK_TAIL.len());
    chain.push("inter_regular".to_owned());
    for key in SLIDE_FALLBACK_TAIL {
        chain.push((*key).to_owned());
    }
    chain
}

fn is_ui_only_data_key(key: &str) -> bool {
    matches!(
        key,
        UI_FALLBACK_REGULAR
            | UI_FALLBACK_MEDIUM
            | UI_FALLBACK_SEMIBOLD
            | UI_FALLBACK_BOLD
            | UI_LANGUAGE_NAMES_FALLBACK
            | UI_METRIC_REGULAR
            | UI_METRIC_MEDIUM
            | UI_METRIC_SEMIBOLD
            | UI_METRIC_BOLD
            | UI_METRIC_ITALIC
            | UI_METRIC_BOLD_ITALIC
            | UI_LOCALE_CJK_KEY
            | UI_LOCALE_CJK_BOLD_KEY
            | "ui_picker_ja"
            | "ui_picker_ko"
            | "ui_picker_zh_hans"
            | "ui_picker_zh_hant"
    )
}

#[derive(Clone)]
struct InstalledUiLocaleFont {
    script: CjkLocale,
    family: String,
    data: Arc<FontData>,
    bold_data: Option<Arc<FontData>>,
}

/// Outcome of loading an installed-font fallback for an interface locale that
/// the bundled interface font does not cover (Japanese, Chinese, Korean).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiLocaleFontStatus {
    /// The bundled interface fonts already cover this locale; no installed font was loaded.
    NotNeeded,
    /// Installed system font family loaded into the interface fallback chains.
    Loaded(String),
    /// This locale needs an installed font, and no suitable font was found
    /// (text in that script will draw as missing-character boxes).
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CjkLocale {
    Japanese,
    SimplifiedChinese,
    TraditionalChinese,
    HongKongChinese,
    Korean,
}

impl CjkLocale {
    fn prefer(self) -> &'static str {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(&first) =
                coursecraft_media::system_fonts::preferred_cjk_families_for_locale(self.bcp47())
                    .first()
            {
                return first;
            }
        }
        match self {
            Self::Japanese => "Hiragino Sans",
            Self::SimplifiedChinese => "PingFang SC",
            Self::TraditionalChinese => "PingFang TC",
            Self::HongKongChinese => "PingFang HK",
            Self::Korean => "Apple SD Gothic Neo",
        }
    }

    fn bcp47(self) -> &'static str {
        match self {
            Self::Japanese => "ja",
            Self::SimplifiedChinese => "zh-Hans",
            Self::TraditionalChinese => "zh-Hant",
            Self::HongKongChinese => "zh-HK",
            Self::Korean => "ko",
        }
    }

    fn sample_chars(self) -> &'static str {
        match self {
            Self::Japanese => "あいうえおアイウエオ保存公開設定",
            Self::SimplifiedChinese => "保存并发布您的课程设置打开",
            Self::TraditionalChinese | Self::HongKongChinese => "儲存並發布您的課程設定開啟",
            Self::Korean => "코스를저장하고게시합니다설정열기",
        }
    }
}

fn cjk_locale_spec(locale: &str) -> Option<CjkLocale> {
    let trimmed = locale.trim();
    if trimmed.is_empty() || trimmed.len() > 35 {
        return None;
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    let normalized = trimmed.to_ascii_lowercase().replace('_', "-");
    if normalized == "ja" || normalized.starts_with("ja-") {
        return Some(CjkLocale::Japanese);
    }
    if normalized == "ko" || normalized.starts_with("ko-") {
        return Some(CjkLocale::Korean);
    }
    if normalized == "zh-hk"
        || normalized.starts_with("zh-hk-")
        || normalized == "zh-mo"
        || normalized.starts_with("zh-mo-")
        || normalized == "zh-hant-hk"
        || normalized.starts_with("zh-hant-hk-")
        || normalized == "zh-hant-mo"
        || normalized.starts_with("zh-hant-mo-")
    {
        return Some(CjkLocale::HongKongChinese);
    }
    if normalized == "zh-hant"
        || normalized.starts_with("zh-hant-")
        || normalized == "zh-tw"
        || normalized.starts_with("zh-tw-")
    {
        return Some(CjkLocale::TraditionalChinese);
    }
    if normalized == "zh"
        || normalized == "zh-hans"
        || normalized.starts_with("zh-hans-")
        || normalized == "zh-cn"
        || normalized.starts_with("zh-cn-")
        || normalized == "zh-sg"
        || normalized.starts_with("zh-sg-")
    {
        return Some(CjkLocale::SimplifiedChinese);
    }
    None
}

fn ui_fallback_font_data(blob: &egui::epaint::text::Blob, weight: f32) -> FontData {
    let mut tweak = egui::epaint::text::FontTweak::default();
    tweak.set_baseline_fallback(true);
    tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", weight)]);
    FontData::from_blob(Arc::clone(blob), 0).tweak(tweak)
}

pub(crate) fn bundled_ui_fallback_blob() -> Option<egui::epaint::text::Blob> {
    #[cfg(all(feature = "ui-fonts", not(target_arch = "wasm32")))]
    {
        static PATCHED: std::sync::OnceLock<egui::epaint::text::Blob> = std::sync::OnceLock::new();
        Some(Arc::clone(PATCHED.get_or_init(|| {
            let b = without_bng2_vatu(GOOGLE_SANS);
            Arc::new(without_strong_arab_pair_kern(&b))
        })))
    }
    #[cfg(not(all(feature = "ui-fonts", not(target_arch = "wasm32"))))]
    {
        None
    }
}

/// Tiny subset of Google Sans containing only the native language names,
/// embedded when full `GoogleSans.ttf` is fetched on demand (web editor) so
/// Indic and Arabic names render shaped and joined before any network fetch.
pub(crate) fn bundled_ui_language_names_blob() -> Option<egui::epaint::text::Blob> {
    #[cfg(not(all(feature = "ui-fonts", not(target_arch = "wasm32"))))]
    {
        static PATCHED: std::sync::OnceLock<egui::epaint::text::Blob> = std::sync::OnceLock::new();
        Some(Arc::clone(PATCHED.get_or_init(|| {
            let b = without_bng2_vatu(GOOGLE_SANS_LANGUAGE_NAMES);
            Arc::new(without_strong_arab_pair_kern(&b))
        })))
    }
    #[cfg(all(feature = "ui-fonts", not(target_arch = "wasm32")))]
    {
        None
    }
}

pub(crate) fn runtime_ui_fallback_blob(bytes: Arc<[u8]>) -> egui::epaint::text::Blob {
    static CACHE: std::sync::Mutex<Option<(std::sync::Weak<[u8]>, egui::epaint::text::Blob)>> =
        std::sync::Mutex::new(None);
    let weak = Arc::downgrade(&bytes);
    if let Ok(guard) = CACHE.lock()
        && let Some((ref cached_weak, ref blob)) = *guard
        && std::sync::Weak::ptr_eq(cached_weak, &weak)
    {
        return Arc::clone(blob);
    }
    let blob: egui::epaint::text::Blob = {
        let patched = without_bng2_vatu(&bytes);
        let patched = without_strong_arab_pair_kern(&patched);
        Arc::new(patched)
    };
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some((weak, Arc::clone(&blob)));
    }
    blob
}

fn insert_ui_fallbacks_into_chain(
    chain: &mut Vec<String>,
    base_primary: &str,
    active_primary: &str,
    fallback_key: Option<&str>,
    locale_key: Option<&str>,
) {
    chain.retain(|key| !is_ui_only_data_key(key));
    let mut insert_at = if let Some(pos) = chain.iter().position(|key| key == base_primary) {
        if let Some(slot) = chain.get_mut(pos) {
            *slot = active_primary.to_owned();
        }
        pos.saturating_add(1)
    } else {
        chain.insert(0, active_primary.to_owned());
        1
    };
    if let Some(key) = fallback_key {
        chain.insert(insert_at, key.to_owned());
        insert_at = insert_at.saturating_add(1);
    }
    if let Some(key) = locale_key {
        chain.insert(insert_at, key.to_owned());
    }
}

fn apply_ui_fallbacks(
    defs: &mut FontDefinitions,
    ui_blob: Option<&egui::epaint::text::Blob>,
    locale_font: Option<&InstalledUiLocaleFont>,
    vertical_metrics: Option<(f32, f32)>,
) {
    for key in [
        UI_FALLBACK_REGULAR,
        UI_FALLBACK_MEDIUM,
        UI_FALLBACK_SEMIBOLD,
        UI_FALLBACK_BOLD,
        UI_LANGUAGE_NAMES_FALLBACK,
        UI_METRIC_REGULAR,
        UI_METRIC_MEDIUM,
        UI_METRIC_SEMIBOLD,
        UI_METRIC_BOLD,
        UI_METRIC_ITALIC,
        UI_METRIC_BOLD_ITALIC,
        UI_LOCALE_CJK_KEY,
        UI_LOCALE_CJK_BOLD_KEY,
    ] {
        defs.font_data.remove(key);
    }
    let names_blob = if ui_blob.is_none() {
        bundled_ui_language_names_blob()
    } else {
        None
    };
    if let Some(blob) = ui_blob {
        defs.font_data.insert(
            UI_FALLBACK_REGULAR.to_owned(),
            Arc::new(ui_fallback_font_data(blob, 400.0)),
        );
        defs.font_data.insert(
            UI_FALLBACK_MEDIUM.to_owned(),
            Arc::new(ui_fallback_font_data(blob, 500.0)),
        );
        defs.font_data.insert(
            UI_FALLBACK_SEMIBOLD.to_owned(),
            Arc::new(ui_fallback_font_data(blob, 600.0)),
        );
        defs.font_data.insert(
            UI_FALLBACK_BOLD.to_owned(),
            Arc::new(ui_fallback_font_data(blob, 700.0)),
        );
    } else if let Some(blob) = names_blob.as_ref() {
        defs.font_data.insert(
            UI_LANGUAGE_NAMES_FALLBACK.to_owned(),
            Arc::new(ui_fallback_font_data(blob, 400.0)),
        );
    }
    let has_bold_locale = if let Some(lf) = locale_font {
        defs.font_data
            .insert(UI_LOCALE_CJK_KEY.to_owned(), Arc::clone(&lf.data));
        if let Some(bold) = &lf.bold_data {
            defs.font_data
                .insert(UI_LOCALE_CJK_BOLD_KEY.to_owned(), Arc::clone(bold));
            true
        } else {
            false
        }
    } else {
        false
    };
    for &(ui_name, base_primary, metric_primary, fallback_key) in UI_FAMILY_SPECS {
        let active_primary = if let Some((min_asc, min_desc)) = vertical_metrics
            && let Some(base) = defs.font_data.get(base_primary)
            && let Some(patched) = with_vertical_metrics(base.bytes(), min_asc, min_desc)
        {
            defs.font_data.insert(
                metric_primary.to_owned(),
                Arc::new(FontData::from_owned(patched)),
            );
            metric_primary
        } else {
            base_primary
        };
        let fb = if ui_blob.is_some() {
            Some(fallback_key)
        } else {
            names_blob.as_ref().map(|_| UI_LANGUAGE_NAMES_FALLBACK)
        };
        let is_bold_family = matches!(ui_name, "ui-semibold" | "ui-bold" | "ui-bold-italic");
        let locale_key = locale_font.map(|_| {
            if is_bold_family && has_bold_locale {
                UI_LOCALE_CJK_BOLD_KEY
            } else {
                UI_LOCALE_CJK_KEY
            }
        });
        if let Some(chain) = defs.families.get_mut(&FontFamily::Name(ui_name.into())) {
            insert_ui_fallbacks_into_chain(chain, base_primary, active_primary, fb, locale_key);
        }
    }
    if let Some(chain) = defs.families.get_mut(&FontFamily::Proportional) {
        let active_primary = if defs.font_data.contains_key(UI_METRIC_REGULAR) {
            UI_METRIC_REGULAR
        } else {
            "inter_regular"
        };
        let fb = if ui_blob.is_some() {
            Some(UI_FALLBACK_REGULAR)
        } else {
            names_blob.as_ref().map(|_| UI_LANGUAGE_NAMES_FALLBACK)
        };
        let locale_key = locale_font.map(|_| UI_LOCALE_CJK_KEY);
        insert_ui_fallbacks_into_chain(chain, "inter_regular", active_primary, fb, locale_key);
    }
}

/// `ctx.data` key holding an optional runtime-loaded interface fallback font blob
/// (used on web when Google Sans is fetched on demand instead of baked into wasm).
const UI_FALLBACK_FONT_ID: &str = "coursecraft-ui-fallback-font";
/// `ctx.data` key holding the currently installed CJK interface locale fallback, if any.
const UI_LOCALE_FONT_ID: &str = "coursecraft-ui-locale-font";
/// `ctx.data` key holding the active interface vertical metric overrides `(ascent_em, descent_em)`.
const UI_VERTICAL_METRICS_ID: &str = "coursecraft-ui-vertical-metrics";
/// `ctx.data` key holding extra points added symmetrically between wrapped interface lines.
const UI_LINE_HEIGHT_EXTRA_ID: &str = "coursecraft-ui-line-height-extra";

/// Extra points added between wrapped interface lines for the active language.
/// Returns `0.0` for English and any script that fits Inter's default row height.
#[must_use]
pub fn ui_line_height_extra(ctx: &egui::Context) -> f32 {
    ctx.data(|data| {
        data.get_temp::<f32>(egui::Id::unique(UI_LINE_HEIGHT_EXTRA_ID))
            .unwrap_or(0.0)
    })
}

/// Target line height in points for wrapped interface text at `font_size`,
/// or `None` when the active language fits Inter's default row height.
#[must_use]
pub fn ui_line_height(ctx: &egui::Context, font_size: f32) -> Option<f32> {
    let extra = ui_line_height_extra(ctx);
    if !extra.is_finite() || extra <= 0.0 || !font_size.is_finite() || font_size <= 0.0 {
        return None;
    }
    let base = ctx.fonts_mut(|f| f.row_height(&FontId::proportional(font_size)));
    Some(base + extra)
}

/// Measure how many extra points are needed between lines so wrapped glyphs for
/// `samples` do not overlap while keeping Inter's single-line font metrics,
/// baseline position, and underline distance unchanged.
///
/// Returns `0.0` when glyphs already fit Inter's row height.
#[must_use]
pub fn measure_ui_line_height_extra(ctx: &egui::Context, samples: &[String]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let family = FontFamily::Name("ui".into());
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_line = 0usize;
    for s in samples {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(trimmed);
        in_line += 1;
        if in_line >= 24 || cur.len() >= 240 {
            lines.push(std::mem::take(&mut cur));
            in_line = 0;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        return 0.0;
    }

    let mut needed_extra = 0.0_f32;
    ctx.fonts_mut(|fonts| {
        for size in [crate::SIZE_SMALL, crate::SIZE_BODY] {
            let font_id = egui::FontId::new(size, family.clone());
            let row_h = fonts.row_height(&font_id);
            let mut max_above = 0.0_f32;
            let mut max_below = 0.0_f32;
            for line in &lines {
                let galley =
                    fonts.layout_no_wrap(line.clone(), font_id.clone(), egui::Color32::PLACEHOLDER);
                for placed in &galley.rows {
                    let mb = placed.row.visuals.mesh_bounds;
                    if !mb.is_positive() || !mb.is_finite() {
                        continue;
                    }
                    let baseline_y = placed
                        .row
                        .glyphs
                        .iter()
                        .find(|g| g.font_face_align == egui::epaint::text::FallbackAlign::Baseline)
                        .or_else(|| placed.row.glyphs.first())
                        .map_or(row_h, |g| g.pos.y);
                    max_above = max_above.max((baseline_y - mb.min.y).max(0.0));
                    max_below = max_below.max((mb.max.y - baseline_y).max(0.0));
                }
            }
            let span = max_above + max_below;
            if span.is_finite() && span > row_h {
                needed_extra = needed_extra.max(span - row_h);
            }
        }
    });
    needed_extra.clamp(0.0, 20.0)
}

/// Set the extra inter-line spacing for interface text on `ctx`.
/// Also clears any font-table vertical metric override so single-line text,
/// baseline centering, and underlines keep Inter's original geometry.
/// Returns `true` when spacing or font definitions changed.
pub fn set_ui_line_height_extra(ctx: &egui::Context, extra: f32) -> bool {
    let clamped = if extra.is_finite() && extra > 0.0 {
        extra.clamp(0.0, 20.0)
    } else {
        0.0
    };
    let cleared_metrics = set_ui_vertical_metrics(ctx, None);
    let prev = ui_line_height_extra(ctx);
    let spacing_changed = (prev - clamped).abs() >= 0.01;
    if spacing_changed {
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::unique(UI_LINE_HEIGHT_EXTRA_ID), clamped);
        });
        ctx.all_styles_mut(|style| {
            style.spacing.extra_text_line_spacing = clamped;
        });
        ctx.request_repaint();
    }
    cleared_metrics || spacing_changed
}

fn active_ui_vertical_metrics(ctx: &egui::Context) -> Option<(f32, f32)> {
    ctx.data(|data| {
        data.get_temp::<Option<(f32, f32)>>(egui::Id::unique(UI_VERTICAL_METRICS_ID))
            .flatten()
    })
}

/// Inter's unpatched row height in points at `size` (using `round_ui` at 1 px/pt),
/// so callers computing extra chrome height above the default English layout
/// always compare against Inter's original metrics even after a taller language
/// has grown the UI font's line height.
#[must_use]
pub fn base_row_height(size: f32) -> f32 {
    if !size.is_finite() || size <= 0.0 {
        return 0.0;
    }
    let (asc_em, desc_em, gap_em) = base_inter_vertical_metrics();
    (asc_em * size).round() - (desc_em * size).round() + (gap_em * size).round()
}

/// Read `(ascent_em, descent_em, line_gap_em)` from an unpatched Inter face.
fn base_inter_vertical_metrics() -> (f32, f32, f32) {
    let bytes = INTER_MEDIUM;
    let Some((_, head_off, head_len)) = sfnt_table_entry(bytes, b"head") else {
        return (0.969, -0.241, 0.0);
    };
    if head_len < 20 {
        return (0.969, -0.241, 0.0);
    }
    let Some(upem) = be_u16(bytes, head_off.saturating_add(18)).filter(|&u| u > 0) else {
        return (0.969, -0.241, 0.0);
    };
    let inv = 1.0 / f32::from(upem);
    if let Some((_, os2_off, os2_len)) = sfnt_table_entry(bytes, b"OS/2")
        && os2_len >= 74
        && let Some(fs_sel) = be_u16(bytes, os2_off.saturating_add(62))
        && (fs_sel & 0x0080) != 0
        && let (Some(a), Some(d), Some(g)) = (
            be_i16(bytes, os2_off.saturating_add(68)),
            be_i16(bytes, os2_off.saturating_add(70)),
            be_i16(bytes, os2_off.saturating_add(72)),
        )
    {
        return (f32::from(a) * inv, f32::from(d) * inv, f32::from(g) * inv);
    }
    if let Some((_, hhea_off, hhea_len)) = sfnt_table_entry(bytes, b"hhea")
        && hhea_len >= 10
        && let (Some(a), Some(d), Some(g)) = (
            be_i16(bytes, hhea_off.saturating_add(4)),
            be_i16(bytes, hhea_off.saturating_add(6)),
            be_i16(bytes, hhea_off.saturating_add(8)),
        )
    {
        return (f32::from(a) * inv, f32::from(d) * inv, f32::from(g) * inv);
    }
    (0.969, -0.241, 0.0)
}

/// Measure how far the active UI font's glyphs for `samples` extend above and
/// below the baseline compared to Inter's unpatched row height.
///
/// Returns `Some((min_ascent_em, min_descent_em))` only when the rendered ink
/// exceeds the unpatched row height at [`crate::SIZE_SMALL`] or [`crate::SIZE_BODY`];
/// returns `None` when glyphs already fit today's line height so those languages
/// remain pixel-equal.
#[must_use]
pub fn measure_ui_vertical_extents(ctx: &egui::Context, samples: &[String]) -> Option<(f32, f32)> {
    if samples.is_empty() {
        return None;
    }
    let (base_asc_em, base_desc_em, base_gap_em) = base_inter_vertical_metrics();
    let family = FontFamily::Name("ui".into());
    let mut needs_patch = false;
    let mut needed_asc_em = 0.0_f32;
    let mut needed_desc_em = 0.0_f32;

    // Pack sample words into moderate single-line chunks so layout stays fast.
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_line = 0usize;
    for s in samples {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(trimmed);
        in_line += 1;
        if in_line >= 24 || cur.len() >= 240 {
            lines.push(std::mem::take(&mut cur));
            in_line = 0;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        return None;
    }

    ctx.fonts_mut(|fonts| {
        for size in [crate::SIZE_SMALL, crate::SIZE_BODY] {
            let font_id = egui::FontId::new(size, family.clone());
            let base_ascent = (base_asc_em * size).round();
            let base_descent = (base_desc_em * size).round();
            let base_gap = (base_gap_em * size).round();
            let base_row_h = base_ascent - base_descent + base_gap;
            let mut max_above = 0.0_f32;
            let mut max_below = 0.0_f32;
            let mut max_over = 0.0_f32;
            let mut max_under = 0.0_f32;

            for line in &lines {
                let galley =
                    fonts.layout_no_wrap(line.clone(), font_id.clone(), egui::Color32::PLACEHOLDER);
                for placed in &galley.rows {
                    let mb = placed.row.visuals.mesh_bounds;
                    if !mb.is_positive() || !mb.is_finite() {
                        continue;
                    }
                    let baseline_y = placed
                        .row
                        .glyphs
                        .iter()
                        .find(|g| g.font_face_align == egui::epaint::text::FallbackAlign::Baseline)
                        .or_else(|| placed.row.glyphs.first())
                        .map_or(base_ascent, |g| g.pos.y);
                    for g in &placed.row.glyphs {
                        if g.font_face_align == egui::epaint::text::FallbackAlign::Baseline {
                            max_over = max_over.max((g.font_face_ascent - base_ascent).max(0.0));
                            max_under = max_under.max(
                                ((g.font_face_height - g.font_face_ascent)
                                    - (base_row_h - base_ascent))
                                    .max(0.0),
                            );
                        }
                    }
                    max_above = max_above.max((baseline_y - mb.min.y).max(0.0));
                    max_below = max_below.max((mb.max.y - baseline_y).max(0.0));
                }
            }
            let unpatched_row_h = base_row_h + max_over + max_under;
            if max_above + max_below > unpatched_row_h {
                needs_patch = true;
            }
            if max_above.is_finite() && max_below.is_finite() && size > 0.0 {
                needed_asc_em = needed_asc_em.max(max_above.ceil() / size);
                needed_desc_em = needed_desc_em.max(max_below.ceil() / size);
            }
        }
    });

    needs_patch.then_some((needed_asc_em, needed_desc_em))
}

/// Apply or clear vertical line-metric overrides on the interface font families only.
/// Slide font chains and course content fonts are never modified.
/// Returns `true` when fonts were updated and a repaint was requested.
pub fn set_ui_vertical_metrics(ctx: &egui::Context, extents: Option<(f32, f32)>) -> bool {
    let sanitized = extents.and_then(|(a, d)| {
        (a.is_finite() && d.is_finite() && (a > 0.0 || d > 0.0))
            .then_some((a.clamp(0.0, 2.5), d.clamp(0.0, 2.0)))
    });
    let prev = active_ui_vertical_metrics(ctx);
    let unchanged = match (prev, sanitized) {
        (None, None) => true,
        (Some((pa, pd)), Some((na, nd))) => (pa - na).abs() < 0.001 && (pd - nd).abs() < 0.001,
        _ => false,
    };
    if unchanged {
        return false;
    }
    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::unique(UI_VERTICAL_METRICS_ID), sanitized);
    });
    let Some(defs) = pending_defs_for_pass(ctx).or_else(|| active_font_defs(ctx)) else {
        return false;
    };
    let ui_blob = active_ui_fallback_blob(ctx);
    let locale_font = active_ui_locale_font(ctx);
    let mut new_defs = (*defs).clone();
    apply_ui_fallbacks(
        &mut new_defs,
        ui_blob.as_ref(),
        locale_font.as_ref(),
        sanitized,
    );
    let marker = if sanitized.is_some() && new_defs.font_data.contains_key(UI_METRIC_REGULAR) {
        UI_METRIC_REGULAR
    } else {
        "inter_regular"
    };
    set_fonts_and_track(ctx, new_defs, marker);
    ctx.request_repaint();
    true
}

/// True when a `ctx.set_fonts` update is queued and has not yet taken effect.
#[must_use]
pub fn ui_fonts_pending_apply(ctx: &egui::Context) -> bool {
    fonts_pending_apply(ctx)
}

fn active_ui_fallback_blob(ctx: &egui::Context) -> Option<egui::epaint::text::Blob> {
    ctx.data(|data| {
        data.get_temp::<egui::epaint::text::Blob>(egui::Id::unique(UI_FALLBACK_FONT_ID))
    })
    .or_else(bundled_ui_fallback_blob)
}

fn active_ui_locale_font(ctx: &egui::Context) -> Option<InstalledUiLocaleFont> {
    ctx.data(|data| data.get_temp::<InstalledUiLocaleFont>(egui::Id::unique(UI_LOCALE_FONT_ID)))
}

/// True when the interface fallback font (Google Sans) is installed on `ctx`.
#[must_use]
pub fn ui_fallback_font_installed(ctx: &egui::Context) -> bool {
    active_font_defs(ctx).is_some_and(|defs| defs.font_data.contains_key(UI_FALLBACK_REGULAR))
}

/// Install a runtime-loaded interface fallback font (such as Google Sans fetched
/// on demand in the web editor) behind Inter in every interface weight.
/// Returns `false` if the bytes do not parse as a drawable font face.
pub fn install_ui_fallback_font(ctx: &egui::Context, bytes: Arc<[u8]>) -> bool {
    if !coursecraft_media::font_face_drawable(&bytes, 0) {
        return false;
    }
    install_fonts(ctx);
    let blob = runtime_ui_fallback_blob(bytes);
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(UI_FALLBACK_FONT_ID), Arc::clone(&blob)));
    let Some(defs) = pending_defs_for_pass(ctx).or_else(|| active_font_defs(ctx)) else {
        return false;
    };
    let locale_font = active_ui_locale_font(ctx);
    let vertical_metrics = active_ui_vertical_metrics(ctx);
    let mut new_defs = (*defs).clone();
    apply_ui_fallbacks(
        &mut new_defs,
        Some(&blob),
        locale_font.as_ref(),
        vertical_metrics,
    );
    set_fonts_and_track(ctx, new_defs, UI_FALLBACK_REGULAR);
    ctx.request_repaint();
    true
}

/// Ensure an installed system font covering Japanese, Simplified or Traditional
/// Chinese, or Korean is loaded into the interface font chains (and never into
/// slide font chains) for `locale`. Other locales never scan or query installed
/// fonts and return [`UiLocaleFontStatus::NotNeeded`].
pub fn install_ui_locale_font(ctx: &egui::Context, locale: &str) -> UiLocaleFontStatus {
    if cjk_locale_spec(locale).is_none() {
        return install_ui_locale_font_with_provider(ctx, locale, None);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        install_ui_locale_font_with_provider(ctx, locale, Some(IndexFontProvider::desktop()))
    }
    #[cfg(target_arch = "wasm32")]
    {
        install_ui_locale_font_with_provider(ctx, locale, None)
    }
}

fn cjk_fallback_tweak(
    bytes: &[u8],
    face_index: u32,
    sample_chars: &[char],
) -> egui::epaint::text::FontTweak {
    let mut tweak = egui::epaint::text::FontTweak::default();
    // Use FallbackAlign::Center so CJK fonts with large lineGap (e.g. 0.5 em)
    // do not inflate row height or create per-section baseline mismatches with
    // Inter spans in mixed lines.
    tweak.set_baseline_fallback(false);
    if let (Some(primary), Some(fallback)) = (
        coursecraft_media::font_vertical_align_metrics(INTER_MEDIUM, 0, &['H', 'E', 'M']),
        coursecraft_media::system_font_vertical_align_metrics(bytes, face_index, sample_chars),
    ) {
        let fallback_baseline_em =
            fallback.ascent_em + 0.5 * (primary.row_height_em - fallback.row_height_em);
        let primary_center_em = primary.ascent_em - primary.ink_center_em;
        let fallback_center_em = fallback_baseline_em - fallback.ink_center_em;
        let offset = primary_center_em - fallback_center_em;
        if offset.is_finite() {
            tweak.y_offset_factor = offset.clamp(-0.5, 0.5);
        }
    }
    tweak
}

/// Like [`install_ui_locale_font`], using an explicit [`SystemFontProvider`]
/// (or `None` when none is available). Exposed for testing missing/present CJK
/// fonts without depending on the host machine's installed font folders.
pub fn install_ui_locale_font_with_provider(
    ctx: &egui::Context,
    locale: &str,
    provider: Option<&dyn SystemFontProvider>,
) -> UiLocaleFontStatus {
    let Some(script) = cjk_locale_spec(locale) else {
        remove_ui_locale_font(ctx);
        return UiLocaleFontStatus::NotNeeded;
    };
    install_fonts(ctx);
    if let Some(existing) = active_ui_locale_font(ctx)
        && existing.script == script
    {
        return UiLocaleFontStatus::Loaded(existing.family);
    }
    let sample_chars: Vec<char> = script.sample_chars().chars().collect();
    let found = provider.and_then(|p| {
        p.face_covering_all_weighted_for_lang(
            &sample_chars,
            Some(script.prefer()),
            Some(script.bcp47()),
            400,
            false,
        )
    });
    let Some(face) = found.filter(|face| {
        coursecraft_media::system_font_face_drawable(&face.data.bytes, face.data.face_index)
    }) else {
        remove_ui_locale_font(ctx);
        return UiLocaleFontStatus::Missing;
    };
    let mut font_data = shared_font_data(&face.data.bytes, face.data.face_index);
    font_data = font_data.tweak(cjk_fallback_tweak(
        &face.data.bytes,
        face.data.face_index,
        &sample_chars,
    ));

    // Load a bold face (weight >= 600) for ui-semibold / ui-bold / ui-bold-italic
    // when one is installed for this locale. Share the underlying blob when both
    // faces come from the same collection file.
    let bold_found = provider.and_then(|p| {
        p.face_covering_all_weighted_for_lang(
            &sample_chars,
            Some(script.prefer()),
            Some(script.bcp47()),
            700,
            false,
        )
    });
    let bold_data = bold_found
        .filter(|bold| {
            bold.weight >= 600
                && !(bold.family == face.family
                    && bold.data.face_index == face.data.face_index
                    && Arc::ptr_eq(&bold.data.bytes, &face.data.bytes))
                && coursecraft_media::system_font_face_drawable(
                    &bold.data.bytes,
                    bold.data.face_index,
                )
        })
        .map(|bold| {
            let mut b = shared_font_data(&bold.data.bytes, bold.data.face_index);
            b = b.tweak(cjk_fallback_tweak(
                &bold.data.bytes,
                bold.data.face_index,
                &sample_chars,
            ));
            Arc::new(b)
        });

    let installed = InstalledUiLocaleFont {
        script,
        family: face.family.clone(),
        data: Arc::new(font_data),
        bold_data,
    };
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(UI_LOCALE_FONT_ID), installed.clone()));
    if let Some(defs) = pending_defs_for_pass(ctx).or_else(|| active_font_defs(ctx)) {
        let ui_blob = active_ui_fallback_blob(ctx);
        let vertical_metrics = active_ui_vertical_metrics(ctx);
        let mut new_defs = (*defs).clone();
        apply_ui_fallbacks(
            &mut new_defs,
            ui_blob.as_ref(),
            Some(&installed),
            vertical_metrics,
        );
        set_fonts_and_track(ctx, new_defs, UI_LOCALE_CJK_KEY);
        ctx.request_repaint();
    }
    UiLocaleFontStatus::Loaded(face.family)
}

fn remove_ui_locale_font(ctx: &egui::Context) {
    if active_ui_locale_font(ctx).is_none() {
        return;
    }
    ctx.data_mut(|data| {
        data.remove::<InstalledUiLocaleFont>(egui::Id::unique(UI_LOCALE_FONT_ID));
    });
    if let Some(defs) = pending_defs_for_pass(ctx).or_else(|| active_font_defs(ctx)) {
        let ui_blob = active_ui_fallback_blob(ctx);
        let vertical_metrics = active_ui_vertical_metrics(ctx);
        let mut new_defs = (*defs).clone();
        apply_ui_fallbacks(&mut new_defs, ui_blob.as_ref(), None, vertical_metrics);
        set_fonts_and_track(ctx, new_defs, "inter_regular");
        ctx.request_repaint();
    }
}

/// Availability of installed system fonts for CJK names in the language picker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiPickerFontReport {
    pub ja: bool,
    pub ko: bool,
    pub zh_hans: bool,
    pub zh_hant: bool,
}

impl UiPickerFontReport {
    /// True when `code` has a font ready to draw its name in the picker.
    #[must_use]
    pub fn has(&self, code: &str) -> bool {
        match cjk_locale_spec(code) {
            None => true,
            Some(CjkLocale::Japanese) => self.ja,
            Some(CjkLocale::Korean) => self.ko,
            Some(CjkLocale::SimplifiedChinese) => self.zh_hans,
            Some(CjkLocale::TraditionalChinese | CjkLocale::HongKongChinese) => self.zh_hant,
        }
    }
}

const UI_PICKER_FONTS_ID: &str = "coursecraft-ui-picker-fonts";

fn picker_family_key(script: CjkLocale) -> &'static str {
    match script {
        CjkLocale::Japanese => "ui_picker_ja",
        CjkLocale::Korean => "ui_picker_ko",
        CjkLocale::SimplifiedChinese => "ui_picker_zh_hans",
        CjkLocale::TraditionalChinese | CjkLocale::HongKongChinese => "ui_picker_zh_hant",
    }
}

/// Dedicated font family for drawing a CJK language's native name in the
/// language picker, once [`install_ui_picker_fonts`] has loaded it.
#[must_use]
pub fn picker_font_family(ctx: &egui::Context, locale: &str) -> Option<FontFamily> {
    let script = cjk_locale_spec(locale)?;
    let key = picker_family_key(script);
    active_font_defs(ctx)?
        .font_data
        .contains_key(key)
        .then(|| FontFamily::Name(key.into()))
}

/// Lazily install dedicated preview fonts for Japanese, Korean, Simplified
/// Chinese and Traditional Chinese so every name in the language picker draws
/// properly even before switching to that language. Cached per context.
pub fn install_ui_picker_fonts(ctx: &egui::Context) -> UiPickerFontReport {
    if let Some(report) =
        ctx.data(|d| d.get_temp::<UiPickerFontReport>(egui::Id::unique(UI_PICKER_FONTS_ID)))
    {
        return report;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let report = install_ui_picker_fonts_with_provider(ctx, Some(IndexFontProvider::desktop()));
    #[cfg(target_arch = "wasm32")]
    let report = install_ui_picker_fonts_with_provider(ctx, None);
    report
}

/// Like [`install_ui_picker_fonts`], using an explicit [`SystemFontProvider`].
pub fn install_ui_picker_fonts_with_provider(
    ctx: &egui::Context,
    provider: Option<&dyn SystemFontProvider>,
) -> UiPickerFontReport {
    install_fonts(ctx);
    let mut report = UiPickerFontReport::default();
    let Some(provider) = provider else {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(UI_PICKER_FONTS_ID), report));
        return report;
    };
    let mut to_install: Vec<(&'static str, Arc<FontData>)> = Vec::new();
    for script in [
        CjkLocale::Japanese,
        CjkLocale::Korean,
        CjkLocale::SimplifiedChinese,
        CjkLocale::TraditionalChinese,
    ] {
        let chars: Vec<char> = match script {
            CjkLocale::Japanese => "日本語",
            CjkLocale::Korean => "한국어",
            CjkLocale::SimplifiedChinese => "简体中文",
            CjkLocale::TraditionalChinese | CjkLocale::HongKongChinese => "繁體中文",
        }
        .chars()
        .collect();
        let found = provider.face_covering_all_weighted_for_lang(
            &chars,
            Some(script.prefer()),
            Some(script.bcp47()),
            400,
            false,
        );
        if let Some(face) = found.filter(|f| {
            coursecraft_media::system_font_face_drawable(&f.data.bytes, f.data.face_index)
        }) {
            let mut font_data = shared_font_data(&face.data.bytes, face.data.face_index);
            let mut tweak = egui::epaint::text::FontTweak::default();
            tweak.set_baseline_fallback(true);
            font_data = font_data.tweak(tweak);
            to_install.push((picker_family_key(script), Arc::new(font_data)));
            match script {
                CjkLocale::Japanese => report.ja = true,
                CjkLocale::Korean => report.ko = true,
                CjkLocale::SimplifiedChinese => report.zh_hans = true,
                CjkLocale::TraditionalChinese | CjkLocale::HongKongChinese => report.zh_hant = true,
            }
        }
    }
    if !to_install.is_empty()
        && let Some(defs) = pending_defs_for_pass(ctx).or_else(|| active_font_defs(ctx))
    {
        let mut new_defs = (*defs).clone();
        for (key, data) in to_install {
            new_defs.font_data.insert(key.to_owned(), data);
            new_defs.families.insert(
                FontFamily::Name(key.into()),
                vec![key.to_owned(), "inter_regular".to_owned()],
            );
        }
        set_fonts_and_track(ctx, new_defs, "ui_picker_fonts");
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(UI_PICKER_FONTS_ID), report));
    report
}

/// Current font status for `locale` without re-scanning installed fonts.
#[must_use]
pub fn ui_locale_font_status(ctx: &egui::Context, locale: &str) -> UiLocaleFontStatus {
    let Some(script) = cjk_locale_spec(locale) else {
        return UiLocaleFontStatus::NotNeeded;
    };
    if let Some(existing) = active_ui_locale_font(ctx)
        && existing.script == script
    {
        return UiLocaleFontStatus::Loaded(existing.family);
    }
    UiLocaleFontStatus::Missing
}

/// `ctx.data` key holding `(face_count, fnv1a_hash)` of the course font set currently installed.
const COURSE_FONT_HASH_ID: &str = "coursecraft-course-font-hash";
/// `ctx.data` key holding `Arc<Vec<(String, Arc<[u8]>)>>` of loaded course font bytes
/// for SVG `<text>` resolution in [`svg_font_set_for_ctx`].
const COURSE_FONT_BYTES_ID: &str = "coursecraft-course-font-bytes";
/// `ctx.data` key holding the `Arc<HashSet<FontFamily>>` of currently installed families
/// for O(1) zero-clone lookup in [`family_exists`].
const INSTALLED_FAMILIES_ID: &str = "coursecraft-installed-font-families";
/// `ctx.data` key holding the monotonic `u64` epoch incremented on every font install.
const FONT_EPOCH_ID: &str = "coursecraft-font-epoch";
/// `ctx.data` key holding the optional `Arc<dyn SystemFontProvider>`.
const SYSTEM_PROVIDER_ID: &str = "coursecraft-system-font-provider";
/// `ctx.data` key holding the `(family, weight, italic)` lookups already made
/// through the system font provider, so missing or loaded faces are never
/// re-queried every frame.
const TRIED_WEIGHTED_FACES_ID: &str = "coursecraft-tried-weighted-faces";
/// `ctx.data` key holding the installed course faces' `(weight, italic)` per
/// lower-cased family.
const COURSE_WEIGHTS_ID: &str = "coursecraft-course-face-weights";
/// `ctx.data` key holding the installed course `fallback: true` faces as
/// `(data_key, weight, italic)` so lazy installed system fonts inherit them
/// ordered nearest their own weight and slant.
const COURSE_FALLBACK_KEYS_ID: &str = "coursecraft-course-fallback-keys";
/// `ctx.data` key holding the course's optional BCP-47 language tag (used to
/// pick regional CJK fallback faces for Simplified, Traditional, or Hong Kong).
const COURSE_LANG_ID: &str = "coursecraft-course-language";
const BASELINE_SHIFTS_ID: &str = "coursecraft-face-baseline-shifts";
/// `ctx.data` key holding the `(family key, char)` pairs already decided for
/// installed-font coverage, so each character is probed once per family.
const COVERAGE_PROBED_ID: &str = "coursecraft-coverage-probed-chars";
/// `ctx.data` key holding the installed faces added for coverage, in the
/// order they were added (publish embeds these in s5).
const COVERAGE_FACES_ID: &str = "coursecraft-coverage-faces";

/// egui family name → [`coursecraft_media::baseline_shift_fraction`] of its face, for
/// faces whose shift is not zero.
type BaselineShifts = std::collections::HashMap<String, f32>;

fn family_key(family: &FontFamily) -> Option<&str> {
    match family {
        FontFamily::Name(name) => Some(name),
        _ => None,
    }
}

/// How far to move text in `font` down so its first baseline sits where Windows apps
/// put it, in points (GitHub #38). Zero for Inter and most fonts.
#[must_use]
pub fn baseline_shift(ctx: &egui::Context, font: &FontId) -> f32 {
    let Some(key) = family_key(&font.family) else {
        return 0.0;
    };
    let fraction = ctx
        .data(|data| data.get_temp::<Arc<BaselineShifts>>(egui::Id::unique(BASELINE_SHIFTS_ID)))
        .and_then(|shifts| shifts.get(key).copied())
        .unwrap_or(0.0);
    let shift = fraction * font.size;
    if shift.is_finite() {
        shift.max(0.0)
    } else {
        0.0
    }
}

fn record_baseline_shift(ctx: &egui::Context, family: &FontFamily, fraction: f32) {
    let Some(key) = family_key(family) else {
        return;
    };
    ctx.data_mut(|data| {
        let id = egui::Id::unique(BASELINE_SHIFTS_ID);
        let mut shifts: BaselineShifts = data
            .get_temp::<Arc<BaselineShifts>>(id)
            .map(|s| (*s).clone())
            .unwrap_or_default();
        if fraction > 0.0 {
            shifts.insert(key.to_owned(), fraction);
        } else if shifts.remove(key).is_none() {
            return;
        }
        data.insert_temp(id, Arc::new(shifts));
    });
}
/// `ctx.data` key holding the egui family names installed for an italic request
/// from an upright face: text drawn with them is slanted by the layout instead.
const SLANTED_FAMILIES_ID: &str = "coursecraft-slanted-font-families";
/// `ctx.data` key holding `(cumulative_pass_nr, Arc<FontDefinitions>)` queued via
/// `ctx.set_fonts` during the current pass, because egui only applies
/// `set_fonts` at the start of the next pass. Without tracking it here, a
/// second incremental font install in the same frame would clone stale
/// `ctx.fonts()` definitions and clobber the first font.
const PENDING_DEFS_ID: &str = "coursecraft-pending-font-defs";
/// `ctx.data` key holding `(cumulative_pass_nr, data_key, Arc::as_ptr)` for the
/// most recently queued `ctx.set_fonts` call, so downstream caches can tell
/// whether egui has applied the queued definitions to `ctx.fonts()` yet.
const PENDING_FONT_MARKER_ID: &str = "coursecraft-pending-font-marker";
/// `ctx.data` key holding the latest installed `Arc<FontDefinitions>` so offscreen
/// sub-contexts (e.g. group fade layers) can reuse the exact same fonts.
const ACTIVE_FONT_DEFS_ID: &str = "coursecraft-active-font-defs";

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv1a_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn fnv1a_str(hash: u64, s: &str) -> u64 {
    let hash = fnv1a_bytes(hash, &(s.len() as u64).to_le_bytes());
    fnv1a_bytes(hash, s.as_bytes())
}

pub(crate) fn base_definitions() -> FontDefinitions {
    base_definitions_from(FontDefinitions::default())
}

pub(crate) fn base_definitions_from(mut fonts: FontDefinitions) -> FontDefinitions {
    // When a workspace build enables epaint's `default_fonts` feature (by
    // feature unification), `FontDefinitions::default()` carries Ubuntu-Light,
    // which covers scripts the bundled Inter subset does not (such as
    // Cyrillic). Every family would then look covered and draw those scripts
    // thin, whatever the weight, instead of asking for an installed face. Hack
    // stays: only the fixed-width family of the interface uses it.
    const EPAINT_TEXT_FACE: &str = "Ubuntu-Light";
    fonts.font_data.remove(EPAINT_TEXT_FACE);
    for chain in fonts.families.values_mut() {
        chain.retain(|key| key != EPAINT_TEXT_FACE);
    }
    // Regular, Bold, Italic and Bold Italic ship an empty `.notdef`, so a
    // character no font covers would draw nothing at all. Give those faces
    // the visible `.notdef` outline Medium ships (same units and advance);
    // Medium and SemiBold already draw theirs.
    fonts.font_data.insert(
        "inter_regular".to_owned(),
        Arc::new(FontData::from_owned(visible_notdef_face(
            INTER_REGULAR,
            &INTER_REGULAR_VISIBLE_NOTDEF,
        ))),
    );
    fonts.font_data.insert(
        "inter_medium".to_owned(),
        Arc::new(FontData::from_static(INTER_MEDIUM)),
    );
    fonts.font_data.insert(
        "inter_semibold".to_owned(),
        Arc::new(FontData::from_static(INTER_SEMIBOLD)),
    );
    fonts.font_data.insert(
        "inter_bold".to_owned(),
        Arc::new(FontData::from_owned(visible_notdef_face(
            INTER_BOLD,
            &INTER_BOLD_VISIBLE_NOTDEF,
        ))),
    );
    fonts.font_data.insert(
        "inter_italic".to_owned(),
        Arc::new(FontData::from_owned(visible_notdef_face(
            INTER_ITALIC,
            &INTER_ITALIC_VISIBLE_NOTDEF,
        ))),
    );
    fonts.font_data.insert(
        "inter_bold_italic".to_owned(),
        Arc::new(FontData::from_owned(visible_notdef_face(
            INTER_BOLD_ITALIC,
            &INTER_BOLD_ITALIC_VISIBLE_NOTDEF,
        ))),
    );
    fonts.font_data.insert(
        "symbols_fallback".to_owned(),
        Arc::new(FontData::from_static(SYMBOLS_FALLBACK)),
    );
    fonts.font_data.insert(
        "symbols_unicode".to_owned(),
        Arc::new(FontData::from_static(SYMBOLS_UNICODE)),
    );
    fonts.font_data.insert(
        "phosphor_regular".to_owned(),
        Arc::new(FontData::from_static(PHOSPHOR_REGULAR)),
    );
    fonts.font_data.insert(
        "phosphor_fill".to_owned(),
        Arc::new(FontData::from_static(PHOSPHOR_FILL)),
    );

    let slide_tail = SLIDE_FALLBACK_TAIL;
    let make_slide_family = |primary: &str| -> Vec<String> {
        let mut list = Vec::with_capacity(1 + slide_tail.len());
        list.push(primary.to_owned());
        for key in slide_tail {
            list.push((*key).to_owned());
        }
        list
    };

    // Slide text families: pure Inter + symbol fallbacks + Phosphor icons.
    // Never carry interface-only fonts (`ui_fallback_*` or `ui_locale_cjk`).
    fonts.families.insert(
        FontFamily::Name("inter".into()),
        make_slide_family("inter_regular"),
    );
    fonts.families.insert(
        FontFamily::Name("inter-medium".into()),
        make_slide_family("inter_medium"),
    );
    fonts.families.insert(
        FontFamily::Name("inter-semibold".into()),
        make_slide_family("inter_semibold"),
    );
    fonts.families.insert(
        FontFamily::Name("inter-bold".into()),
        make_slide_family("inter_bold"),
    );
    fonts.families.insert(
        FontFamily::Name("inter-italic".into()),
        make_slide_family("inter_italic"),
    );
    fonts.families.insert(
        FontFamily::Name("inter-bold-italic".into()),
        make_slide_family("inter_bold_italic"),
    );
    // Interface families: same Inter primary per weight, plus interface-only
    // fallbacks applied below when bundled (`ui-fonts`) or loaded at runtime.
    for &(ui_name, primary, _, _) in UI_FAMILY_SPECS {
        fonts
            .families
            .insert(FontFamily::Name(ui_name.into()), make_slide_family(primary));
    }
    fonts.families.insert(
        FontFamily::Name("phosphor".into()),
        vec!["phosphor_regular".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name("phosphor-fill".into()),
        vec!["phosphor_fill".to_owned()],
    );
    // Inter is also the default proportional face, so text set with plain
    // `FontId::proportional` matches the rest of the UI (and gets UI fallbacks).
    fonts
        .families
        .insert(FontFamily::Proportional, make_slide_family("inter_regular"));
    // A Monospace chain left holding only epaint's icon/emoji faces has no
    // face that draws letters, so it needs the Inter chain like an empty one.
    const EPAINT_ICON_FACES: &[&str] = &["egui-icons", "NotoEmoji-Regular", "emoji-icon-font"];
    if fonts
        .families
        .get(&FontFamily::Monospace)
        .is_none_or(|chain| {
            chain
                .iter()
                .all(|key| EPAINT_ICON_FACES.contains(&key.as_str()))
        })
    {
        fonts
            .families
            .insert(FontFamily::Monospace, make_slide_family("inter_regular"));
    }

    let ui_blob = bundled_ui_fallback_blob();
    apply_ui_fallbacks(&mut fonts, ui_blob.as_ref(), None, None);

    fonts
}

/// A character in course text that no bundled font can draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndrawableChar {
    /// The slide id, when the text belongs to a slide.
    pub slide: Option<String>,
    /// The object id, when the text belongs to an object. For a player
    /// string override (`course.strings`) this is `strings/<key>` and
    /// `slide` is `None`.
    pub object: Option<String>,
    /// The character that would draw as an empty box.
    pub ch: char,
}

/// List each character of the course text that no bundled font can draw, once per object.
///
/// A course font or an installed system font can still draw such a character on a machine
/// that has it, so a hit is a warning and not an error.
#[must_use]
pub fn undrawable_chars(course: &Course) -> Vec<UndrawableChar> {
    undrawable_chars_filtered(course, &mut |_| false)
}

/// Like [`undrawable_chars`], but a character an installed font covers is
/// not reported. `provider` is the desktop system font provider, when one
/// is available; the bundled-only answer is unchanged without one.
#[must_use]
pub fn undrawable_chars_with_provider(
    course: &Course,
    provider: Option<&dyn SystemFontProvider>,
) -> Vec<UndrawableChar> {
    let mut provider_cache: std::collections::HashMap<char, bool> =
        std::collections::HashMap::new();
    undrawable_chars_filtered(course, &mut |ch| {
        provider.is_some_and(|provider| {
            *provider_cache
                .entry(ch)
                .or_insert_with(|| provider.covers_char(ch, None))
        })
    })
}

/// Like [`undrawable_chars_with_provider`] with the provider registered on
/// `ctx` by [`set_system_font_provider`].
#[must_use]
pub fn undrawable_chars_for_ctx(ctx: &egui::Context, course: &Course) -> Vec<UndrawableChar> {
    let provider = system_font_provider(ctx);
    undrawable_chars_with_provider(course, provider.as_deref())
}

fn undrawable_chars_filtered(
    course: &Course,
    installed_covers: &mut dyn FnMut(char) -> bool,
) -> Vec<UndrawableChar> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in coursecraft_course::course_strings(course) {
        for ch in item.text.chars() {
            if coursecraft_media::text_metrics::bundled_fonts_can_draw(ch) || installed_covers(ch) {
                continue;
            }
            let loc = &item.location;
            if seen.insert((loc.slide.clone(), loc.object.clone(), ch)) {
                out.push(UndrawableChar {
                    slide: loc.slide.clone(),
                    object: loc.object.clone(),
                    ch,
                });
            }
        }
    }
    // Player chrome overrides (`course.strings`) are drawn in the player
    // just like slide text, so they are checked the same way. They have no
    // slide; the string key rides in `object` as `strings/<key>` so callers
    // can name the place.
    for (key, text) in &course.strings {
        for ch in text.chars() {
            if coursecraft_media::text_metrics::bundled_fonts_can_draw(ch) || installed_covers(ch) {
                continue;
            }
            let object = format!("strings/{key}");
            if seen.insert((None, Some(object.clone()), ch)) {
                out.push(UndrawableChar {
                    slide: None,
                    object: Some(object),
                    ch,
                });
            }
        }
    }
    out
}

/// Monotonic counter incremented each time font definitions are installed or updated on `ctx`.
///
/// Starts at `0` before any call to [`install_fonts`] or [`install_course_fonts`].
/// Downstream caches include this value in their keys so text layout is
/// invalidated whenever course or system fonts change.
#[must_use]
pub fn font_epoch(ctx: &egui::Context) -> u64 {
    ctx.data(|data| data.get_temp::<u64>(egui::Id::unique(FONT_EPOCH_ID)))
        .unwrap_or(0)
}

fn installed_course_font_key(ctx: &egui::Context) -> Option<(usize, u64)> {
    ctx.data(|data| data.get_temp(egui::Id::unique(COURSE_FONT_HASH_ID)))
}

fn store_course_font_key(ctx: &egui::Context, key: (usize, u64)) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(COURSE_FONT_HASH_ID), key));
}

fn pending_defs_for_pass(ctx: &egui::Context) -> Option<Arc<FontDefinitions>> {
    let pass = ctx.cumulative_pass_nr();
    let entry = ctx.data(|data| {
        data.get_temp::<(u64, Arc<FontDefinitions>)>(egui::Id::unique(PENDING_DEFS_ID))
    });
    match entry {
        Some((saved_pass, defs)) if saved_pass == pass => Some(defs),
        Some(_) => {
            ctx.data_mut(|data| {
                data.remove::<(u64, Arc<FontDefinitions>)>(egui::Id::unique(PENDING_DEFS_ID));
            });
            None
        }
        None => None,
    }
}

/// Return `true` when `ctx.set_fonts` was queued during the current pass and
/// egui has not yet applied those definitions to `ctx.fonts()`.
///
/// Steady frames with no pending font update take an O(1) `ctx.data` lookup
/// without touching `ctx.fonts()`.
pub(crate) fn fonts_pending_apply(ctx: &egui::Context) -> bool {
    let marker_id = egui::Id::unique(PENDING_FONT_MARKER_ID);
    let Some((saved_pass, key, expected)) =
        ctx.data(|data| data.get_temp::<(u64, Arc<str>, Arc<FontData>)>(marker_id))
    else {
        return false;
    };
    if saved_pass != ctx.cumulative_pass_nr() {
        ctx.data_mut(|data| data.remove::<(u64, Arc<str>, Arc<FontData>)>(marker_id));
        return false;
    }
    let applied = ctx.fonts(|fonts| {
        fonts
            .definitions()
            .font_data
            .get(key.as_ref())
            .is_some_and(|data| Arc::ptr_eq(data, &expected))
    });
    if applied {
        ctx.data_mut(|data| data.remove::<(u64, Arc<str>, Arc<FontData>)>(marker_id));
        false
    } else {
        true
    }
}

pub(crate) fn set_fonts_and_track(
    ctx: &egui::Context,
    mut defs: FontDefinitions,
    marker_key: &str,
) {
    let pass = ctx.cumulative_pass_nr();
    let families: Arc<HashSet<FontFamily>> = Arc::new(defs.families.keys().cloned().collect());
    // Re-wrap one `FontData` in a fresh `Arc` (`FontData::clone` only clones the
    // `Arc`-backed blob handle, never the font bytes) so `fonts_pending_apply`
    // sees a distinct identity even when only a family fallback chain changed
    // and no new `font_data` key was added.
    let marker = if let Some(entry) = defs.font_data.get_mut(marker_key) {
        let fresh = Arc::new((**entry).clone());
        *entry = Arc::clone(&fresh);
        Some((pass, Arc::<str>::from(marker_key), fresh))
    } else if let Some((first_key, entry)) = defs.font_data.iter_mut().next() {
        let fresh = Arc::new((**entry).clone());
        *entry = Arc::clone(&fresh);
        Some((pass, Arc::<str>::from(first_key.as_str()), fresh))
    } else {
        None
    };
    #[cfg(debug_assertions)]
    crate::media::test_counts::note_font_def_clone();
    let pending = Arc::new(defs.clone());
    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::unique(ACTIVE_FONT_DEFS_ID), pending.clone());
        data.insert_temp(egui::Id::unique(PENDING_DEFS_ID), (pass, pending));
        data.insert_temp(egui::Id::unique(INSTALLED_FAMILIES_ID), families);
        let marker_id = egui::Id::unique(PENDING_FONT_MARKER_ID);
        if let Some(marker) = marker {
            data.insert_temp(marker_id, marker);
        } else {
            data.remove::<(u64, Arc<str>, Arc<FontData>)>(marker_id);
        }
        let epoch_id = egui::Id::unique(FONT_EPOCH_ID);
        let next_epoch = data.get_temp::<u64>(epoch_id).unwrap_or(0).wrapping_add(1);
        data.insert_temp(epoch_id, next_epoch);
    });
    ctx.set_fonts(defs);
}

/// Make fonts the interface draws with, such as the sample letters of a theme pack,
/// available under `FontFamily::Name` of each given name. Every missing one is added
/// in one tracked update, so text laid out before stays in step with the font atlas.
/// The bytes must already be known to parse as a font. A later font install drops
/// them; calling this again adds them back.
pub fn ensure_interface_faces(ctx: &egui::Context, faces: &[(String, Arc<[u8]>)]) {
    let Some(defs) = pending_defs_for_pass(ctx).or_else(|| active_font_defs(ctx)) else {
        return;
    };
    let missing: Vec<&(String, Arc<[u8]>)> = faces
        .iter()
        .filter(|(name, _)| {
            !defs
                .families
                .contains_key(&FontFamily::Name(name.as_str().into()))
        })
        .collect();
    let Some((marker, _)) = missing.first() else {
        return;
    };
    let mut new_defs = (*defs).clone();
    let fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (name, bytes) in &missing {
        new_defs
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_owned(bytes.to_vec())));
        let mut chain = vec![name.clone()];
        chain.extend(fallbacks.iter().cloned());
        new_defs
            .families
            .insert(FontFamily::Name(name.as_str().into()), chain);
    }
    set_fonts_and_track(ctx, new_defs, marker);
    ctx.request_repaint();
}

/// Return the most recently installed [`FontDefinitions`] on `ctx`, if any.
pub(crate) fn active_font_defs(ctx: &egui::Context) -> Option<Arc<FontDefinitions>> {
    ctx.data(|data| data.get_temp::<Arc<FontDefinitions>>(egui::Id::unique(ACTIVE_FONT_DEFS_ID)))
}

/// Inspect the primary font bytes for `font_id` from the active font definitions.
pub(crate) fn with_font_bytes<R>(
    ctx: &egui::Context,
    font_id: &FontId,
    f: impl FnOnce(&[u8]) -> R,
) -> Option<R> {
    let defs = active_font_defs(ctx)?;
    let first_key = defs.families.get(&font_id.family)?.first()?;
    let data = defs.font_data.get(first_key)?;
    Some(f((*data.font).as_ref()))
}

fn install_base(ctx: &egui::Context) {
    if installed_course_font_key(ctx) == Some((0, 0)) {
        return;
    }
    let mut defs = base_definitions();
    let ui_blob = active_ui_fallback_blob(ctx);
    let locale_font = active_ui_locale_font(ctx);
    apply_ui_fallbacks(
        &mut defs,
        ui_blob.as_ref(),
        locale_font.as_ref(),
        active_ui_vertical_metrics(ctx),
    );
    set_fonts_and_track(ctx, defs, "inter_regular");
    ctx.data_mut(|data| {
        data.remove::<Arc<CourseWeights>>(egui::Id::unique(COURSE_WEIGHTS_ID));
        data.remove::<Arc<Vec<(String, u16, bool)>>>(egui::Id::unique(COURSE_FALLBACK_KEYS_ID));
        data.remove::<Arc<BaselineShifts>>(egui::Id::unique(BASELINE_SHIFTS_ID));
        data.remove::<Arc<Vec<(String, Arc<[u8]>)>>>(egui::Id::unique(COURSE_FONT_BYTES_ID));
    });
    clear_tried_system_faces(ctx);
    clear_coverage_faces(ctx);
    store_course_font_key(ctx, (0, 0));
}

/// Register (or clear) the optional system font provider on `ctx`.
///
/// Only desktop builds supply a provider; the web player leaves it unset.
pub fn set_system_font_provider(
    ctx: &egui::Context,
    provider: Option<Arc<dyn SystemFontProvider>>,
) {
    let id = egui::Id::unique(SYSTEM_PROVIDER_ID);
    let unchanged = ctx.data(|data| {
        let existing = data.get_temp::<Option<Arc<dyn SystemFontProvider>>>(id);
        match (
            existing.as_ref().and_then(|o| o.as_ref()),
            provider.as_ref(),
        ) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => existing.is_some(),
            _ => false,
        }
    });
    if unchanged {
        return;
    }
    ctx.data_mut(|data| {
        data.insert_temp(id, provider);
        let epoch_id = egui::Id::unique(FONT_EPOCH_ID);
        let next_epoch = data.get_temp::<u64>(epoch_id).unwrap_or(0).wrapping_add(1);
        data.insert_temp(epoch_id, next_epoch);
    });
    clear_tried_system_faces(ctx);
}

fn system_font_provider(ctx: &egui::Context) -> Option<Arc<dyn SystemFontProvider>> {
    ctx.data(|data| {
        data.get_temp::<Option<Arc<dyn SystemFontProvider>>>(egui::Id::unique(SYSTEM_PROVIDER_ID))
            .flatten()
    })
}

fn clear_tried_system_faces(ctx: &egui::Context) {
    ctx.data_mut(|data| {
        data.remove::<HashSet<(String, u16, bool)>>(egui::Id::unique(TRIED_WEIGHTED_FACES_ID));
        // Coverage decisions may change with the provider or font set.
        data.remove::<Arc<HashSet<(String, u16, bool, char)>>>(egui::Id::unique(
            COVERAGE_PROBED_ID,
        ));
    });
}

/// Forget the coverage faces recorded on `ctx`. Called when the installed
/// font definitions are rebuilt from scratch, which drops those faces too.
fn clear_coverage_faces(ctx: &egui::Context) {
    ctx.data_mut(|data| {
        data.remove::<Arc<Vec<CoverageFace>>>(egui::Id::unique(COVERAGE_FACES_ID));
    });
}

/// An installed face added to a family's fallback chain because it covered
/// a character no font in the chain had. Recorded in install order so
/// publish can embed the same faces (step s5).
#[derive(Clone, Debug)]
pub struct CoverageFace {
    /// The installed family the face belongs to.
    pub family: String,
    /// The weight (`100..=900`) the face really draws at.
    pub weight: u16,
    /// Whether the face is italic or oblique.
    pub italic: bool,
    /// The collection index of the face in `bytes`.
    pub face_index: u32,
    /// The egui font-data key the face was installed under.
    pub data_key: String,
    /// The face's file bytes.
    pub bytes: Arc<[u8]>,
}

/// The coverage faces added on `ctx`, in the order they were added.
#[must_use]
pub fn coverage_faces(ctx: &egui::Context) -> Vec<CoverageFace> {
    ctx.data(|data| data.get_temp::<Arc<Vec<CoverageFace>>>(egui::Id::unique(COVERAGE_FACES_ID)))
        .map_or_else(Vec::new, |faces| (*faces).clone())
}

/// The own family name, weight and slant of text drawn in `family`, for a
/// coverage lookup: bundled Inter weights ask for "Inter" at their weight,
/// course and installed weighted families ask for their own family at
/// their weight, and anything else asks for its own name at regular.
fn coverage_request(family: &FontFamily) -> (Option<String>, u16, bool) {
    match family {
        FontFamily::Proportional | FontFamily::Monospace => (Some("Inter".to_owned()), 400, false),
        FontFamily::Name(name) => {
            let (prefer, weight, italic) = match &**name {
                "inter" | "ui" => ("Inter".to_owned(), 400, false),
                "inter-medium" | "ui-medium" => ("Inter".to_owned(), 500, false),
                "inter-semibold" | "ui-semibold" => ("Inter".to_owned(), 600, false),
                "inter-bold" | "ui-bold" => ("Inter".to_owned(), 700, false),
                "inter-italic" | "ui-italic" => ("Inter".to_owned(), 400, true),
                "inter-bold-italic" | "ui-bold-italic" => ("Inter".to_owned(), 700, true),
                _ => parse_registered_family(name)
                    .unwrap_or_else(|| (String::from(&**name), 400, false)),
            };
            (Some(prefer), weight.clamp(100, 900), italic)
        }
    }
}

/// The `(family, weight, italic)` a registered egui family name encodes,
/// for `coursecraft-font:` / `coursecraft-sysfont:` families in weighted
/// (`:w700:n`) or style (`:bold`) form.
fn parse_registered_family(name: &str) -> Option<(String, u16, bool)> {
    let rest = name
        .strip_prefix("coursecraft-font:")
        .or_else(|| name.strip_prefix("coursecraft-sysfont:"))?;
    // Weighted form ends in `:w{weight}:n` or `:w{weight}:i`.
    let slant = match rest.as_bytes().last() {
        Some(b'n') => Some(false),
        Some(b'i') => Some(true),
        _ => None,
    };
    if let Some(italic) = slant
        && let Some(at) = rest.rfind(":w")
    {
        let digits = &rest[at + 2..rest.len().saturating_sub(2)];
        if !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
            && let Ok(weight) = digits.parse::<u16>()
        {
            return Some((rest[..at].to_owned(), weight, italic));
        }
    }
    // Style form ends in `:regular`, `:bold`, `:italic` or `:bold_italic`.
    let (own, style) = rest.rsplit_once(':')?;
    let (weight, italic) = match style {
        "regular" => (400, false),
        "bold" => (700, false),
        "italic" => (400, true),
        "bold_italic" => (700, true),
        _ => return None,
    };
    Some((own.to_owned(), weight, italic))
}

/// The weight and slant text drawn in `family` is set at.
fn family_weight_italic(family: &FontFamily) -> (u16, bool) {
    let (_, weight, italic) = coverage_request(family);
    (weight, italic)
}

fn coverage_family_key(family: &FontFamily) -> String {
    match family {
        FontFamily::Name(name) => format!("name:{name}"),
        FontFamily::Proportional => "proportional".to_owned(),
        FontFamily::Monospace => "monospace".to_owned(),
    }
}

fn coverage_data_key(face: &CoveringFace) -> String {
    let slug: String = face
        .family
        .chars()
        .take(40)
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "font" } else { slug };
    // Sample the head and tail so two different files of one family name
    // still get different keys without hashing the whole file every probe.
    let bytes = &face.data.bytes;
    let mut hash = fnv1a_bytes(FNV_OFFSET_BASIS, &(bytes.len() as u64).to_le_bytes());
    let head_end = bytes.len().min(4096);
    hash = fnv1a_bytes(hash, &bytes[..head_end]);
    if bytes.len() > head_end {
        let tail_start = bytes.len().saturating_sub(4096);
        hash = fnv1a_bytes(hash, &bytes[tail_start..]);
    }
    format!(
        "coursecraft-coverage:{slug}:{}:{hash:016x}",
        face.data.face_index
    )
}

/// Arabic faces are drawn for lines far taller than Latin ones. Standing in for a Latin font,
/// such a face keeps that font's baseline and line height instead of stretching every line to
/// its own box; its letters fit in a Latin line. Returns the placing and the ending of the key
/// the face is installed under, as it depends on the font the line is measured by. `None` for
/// every other face, or when the boxes are about the same.
fn latin_line_tweak(
    primary: &FontData,
    bytes: &[u8],
    face_index: u32,
    chars: &[char],
) -> Option<(egui::epaint::text::FontTweak, String)> {
    let arabic = *chars.iter().find(|ch| {
        matches!(
            **ch,
            '\u{0620}'..='\u{064a}' | '\u{066e}'..='\u{06d3}' | '\u{0750}'..='\u{077f}'
        )
    })?;
    if coursecraft_media::system_font_covers_chars(bytes, face_index, &[arabic]) != [true] {
        return None;
    }
    let line = coursecraft_media::system_font_vertical_align_metrics(
        primary.bytes(),
        primary.index,
        &['H', 'E', 'M'],
    )?;
    let face = coursecraft_media::system_font_vertical_align_metrics(bytes, face_index, &[arabic])?;
    let above = (face.ascent_em - line.ascent_em).max(0.0);
    let below =
        ((face.row_height_em - face.ascent_em) - (line.row_height_em - line.ascent_em)).max(0.0);
    let offset = line.ascent_em - face.ascent_em - 0.5 * (line.row_height_em - face.row_height_em);
    if above + below < 0.1 || !offset.is_finite() {
        return None;
    }
    let mut tweak = egui::epaint::text::FontTweak::default();
    // Centred on the line, then moved onto the baseline.
    tweak.set_baseline_fallback(false);
    tweak.y_offset_factor = offset.clamp(-1.0, 1.0);
    Some((tweak, format!(":line{:.0}", offset * 1000.0)))
}

/// Make sure every character of `text` can be drawn by some font in
/// `family`'s fallback chain. On desktop (a system font provider is
/// registered), each character no font in the chain covers is looked up
/// among the installed fonts at the weight and slant `family` is set at,
/// preferring a face of the family's own name, and a covering face is
/// appended to the chain before the Phosphor icons, with its glyphs
/// baseline-aligned to the family's first font. Each character is decided
/// once per family, weight and slant, each face is installed once, and
/// one call that adds faces bumps the font epoch once. Latin text every
/// bundled font draws adds nothing.
pub fn ensure_family_coverage(ctx: &egui::Context, family: &FontFamily, text: &str) {
    if text.is_empty() {
        return;
    }
    let provider = system_font_provider(ctx);
    let course_faces = installed_course_font_key(ctx).map_or(0, |key| key.0);
    if provider.is_none() && course_faces == 0 {
        return;
    }
    let (prefer, weight, italic) = coverage_request(family);
    let fam_key = coverage_family_key(family);
    let probed_id = egui::Id::unique(COVERAGE_PROBED_ID);
    let already: Arc<HashSet<(String, u16, bool, char)>> = ctx
        .data(|data| data.get_temp::<Arc<HashSet<(String, u16, bool, char)>>>(probed_id))
        .unwrap_or_default();
    let mut pending: Vec<char> = Vec::new();
    for ch in text.chars() {
        if ch.is_whitespace()
            || ch.is_control()
            || already.contains(&(fam_key.clone(), weight, italic, ch))
        {
            continue;
        }
        if pending.contains(&ch) {
            continue;
        }
        pending.push(ch);
    }
    if pending.is_empty() {
        return;
    }
    let defs = pending_defs_for_pass(ctx).or_else(|| active_font_defs(ctx));
    let Some(defs) = defs else { return };
    let Some(chain) = defs.families.get(family).cloned() else {
        return;
    };
    if chain.is_empty() {
        return;
    }
    // Characters some font already in the chain draws need no lookup.
    let mut uncovered: Vec<char> = Vec::new();
    let mut covered: HashSet<char> = HashSet::new();
    for data_key in &chain {
        let Some(data) = defs.font_data.get(data_key) else {
            continue;
        };
        let flags = if data_key.starts_with("course-font-") {
            coursecraft_media::font_covers_chars(data.bytes(), data.index, &pending)
        } else {
            coursecraft_media::system_font_covers_chars(data.bytes(), data.index, &pending)
        };
        for (ch, ok) in pending.iter().zip(flags.iter()) {
            if *ok {
                covered.insert(*ch);
            }
        }
        if covered.len() == pending.len() {
            break;
        }
    }
    uncovered.extend(pending.iter().filter(|ch| !covered.contains(ch)));
    // Reuse existing face data before consulting the OS, nearest weight
    // and slant first, so bold text reuses a bold course face when one
    // covers and only falls back to a regular course face otherwise.
    let (reuse, still_uncovered) =
        reuse_course_faces(&defs, &chain, course_faces, uncovered, weight, italic);
    uncovered = still_uncovered;
    let course_lang = ctx
        .data(|data| data.get_temp::<Option<String>>(egui::Id::unique(COURSE_LANG_ID)))
        .flatten();
    let mut to_add: Vec<(CoveringFace, String)> = Vec::new();
    // One face covering the whole uncovered run wins over a face per
    // character, so mixed-script text keeps one look (M104 s10). Only when
    // no single face covers everything are characters asked for one by one.
    let whole_run = provider.as_ref().and_then(|p| {
        if uncovered.is_empty() {
            None
        } else {
            p.face_covering_all_weighted_for_lang(
                &uncovered,
                prefer.as_deref(),
                course_lang.as_deref(),
                weight,
                italic,
            )
        }
    });
    if let Some(face) = whole_run
        && coursecraft_media::system_font_face_drawable(&face.data.bytes, face.data.face_index)
    {
        let data_key = coverage_data_key(&face);
        to_add.push((face, data_key));
    } else {
        for &ch in &uncovered {
            let Some(face) = provider
                .as_ref()
                .and_then(|p| p.face_covering_weighted(ch, prefer.as_deref(), weight, italic))
            else {
                continue;
            };
            // Never hand egui bytes that do not parse as a drawable font.
            if !coursecraft_media::system_font_face_drawable(&face.data.bytes, face.data.face_index)
            {
                continue;
            }
            let data_key = coverage_data_key(&face);
            if !to_add.iter().any(|(_, key)| key == &data_key) {
                to_add.push((face, data_key));
            }
        }
    }
    // Every pending character is now decided for this family, whatever the
    // outcome, so later layouts do not re-probe.
    ctx.data_mut(|data| {
        let mut decided: HashSet<(String, u16, bool, char)> = data
            .get_temp::<Arc<HashSet<(String, u16, bool, char)>>>(probed_id)
            .map_or_else(HashSet::default, |set| (*set).clone());
        for ch in &pending {
            decided.insert((fam_key.clone(), weight, italic, *ch));
        }
        data.insert_temp(probed_id, Arc::new(decided));
    });
    if to_add.is_empty() && reuse.is_empty() {
        return;
    }
    #[cfg(debug_assertions)]
    crate::media::test_counts::note_font_def_clone();
    let mut new_defs = (*defs).clone();
    let mut added_faces: Vec<CoverageFace> = Vec::new();
    let chain = new_defs.families.entry(family.clone()).or_default().clone();
    let mut new_chain = chain.clone();
    let primary = chain.first().and_then(|key| defs.font_data.get(key));
    let reuse: Vec<String> = reuse
        .into_iter()
        .map(|key| {
            let fitted = primary
                .zip(defs.font_data.get(&key))
                .and_then(|(line, data)| {
                    let (tweak, ending) =
                        latin_line_tweak(line, data.bytes(), data.index, &pending)?;
                    Some((format!("{key}{ending}"), (**data).clone().tweak(tweak)))
                });
            let Some((fitted_key, data)) = fitted else {
                return key;
            };
            new_defs
                .font_data
                .entry(fitted_key.clone())
                .or_insert_with(|| Arc::new(data));
            fitted_key
        })
        .collect();
    let to_add: Vec<(CoveringFace, String, egui::epaint::text::FontTweak)> = to_add
        .into_iter()
        .map(|(face, key)| {
            let fitted = primary.and_then(|line| {
                latin_line_tweak(line, &face.data.bytes, face.data.face_index, &pending)
            });
            match fitted {
                Some((tweak, ending)) => (face, format!("{key}{ending}"), tweak),
                None => {
                    let mut tweak = egui::epaint::text::FontTweak::default();
                    tweak.set_baseline_fallback(true);
                    (face, key, tweak)
                }
            }
        })
        .collect();
    let at = chain
        .iter()
        .position(|key| key.starts_with("phosphor"))
        .unwrap_or(chain.len());
    new_chain.splice(at..at, reuse);
    for (face, data_key, tweak) in &to_add {
        if !new_defs.font_data.contains_key(data_key) {
            let font_data =
                shared_font_data(&face.data.bytes, face.data.face_index).tweak(tweak.clone());
            new_defs
                .font_data
                .insert(data_key.clone(), Arc::new(font_data));
        }
        if !new_chain.iter().any(|key| key == data_key) {
            let phosphor_at = new_chain.iter().position(|key| key.starts_with("phosphor"));
            match phosphor_at {
                Some(at) => new_chain.insert(at, data_key.clone()),
                None => new_chain.push(data_key.clone()),
            }
        }
        added_faces.push(CoverageFace {
            family: face.family.clone(),
            weight: face.weight,
            italic: face.italic,
            face_index: face.data.face_index,
            data_key: data_key.clone(),
            bytes: Arc::clone(&face.data.bytes),
        });
    }
    if new_chain.len() == chain.len() {
        return;
    }
    new_defs.families.insert(family.clone(), new_chain);
    ctx.data_mut(|data| {
        let id = egui::Id::unique(COVERAGE_FACES_ID);
        let mut recorded: Vec<CoverageFace> = data
            .get_temp::<Arc<Vec<CoverageFace>>>(id)
            .map_or_else(Vec::new, |faces| (*faces).clone());
        for face in added_faces {
            // The same face may be placed on the lines of several fonts.
            let known = |seen: &CoverageFace| {
                seen.data_key == face.data_key
                    || (seen.face_index == face.face_index && seen.bytes == face.bytes)
            };
            if !recorded.iter().any(known) {
                recorded.push(face);
            }
        }
        data.insert_temp(id, Arc::new(recorded));
    });
    let marker_key = to_add
        .first()
        .map_or_else(|| "inter_regular".to_owned(), |(_, key, _)| key.clone());
    set_fonts_and_track(ctx, new_defs, &marker_key);
    ctx.request_repaint();
}

/// Course faces already installed that cover some of `uncovered`, nearest
/// the wanted weight and slant first, and the characters still uncovered
/// after them. Faces already in `chain` are not candidates.
fn reuse_course_faces(
    defs: &FontDefinitions,
    chain: &[String],
    course_faces: usize,
    mut uncovered: Vec<char>,
    weight: u16,
    italic: bool,
) -> (Vec<String>, Vec<char>) {
    let mut candidates: Vec<(bool, u16, String)> = Vec::new();
    for index in 0..course_faces {
        if uncovered.is_empty() {
            break;
        }
        let key = format!("course-font-{index}");
        if chain.contains(&key) {
            continue;
        }
        if let Some(data) = defs.font_data.get(&key) {
            let flags = coursecraft_media::font_covers_chars(data.bytes(), data.index, &uncovered);
            if flags.iter().any(|covered| *covered) {
                let (face_weight, face_italic) =
                    coursecraft_media::font_info_at(data.bytes(), data.index)
                        .map_or((400, false), |info| (info.weight, info.italic));
                candidates.push((face_italic != italic, face_weight.abs_diff(weight), key));
            }
        }
    }
    candidates.sort_by_key(|candidate| (candidate.0, candidate.1));
    let mut reuse = Vec::new();
    for (_, _, key) in candidates {
        if uncovered.is_empty() {
            break;
        }
        let Some(data) = defs.font_data.get(&key) else {
            continue;
        };
        let flags = coursecraft_media::font_covers_chars(data.bytes(), data.index, &uncovered);
        if flags.iter().any(|covered| *covered) {
            reuse.push(key);
            let mut flags = flags.into_iter();
            uncovered.retain(|_| !flags.next().unwrap_or(false));
        }
    }
    (reuse, uncovered)
}

/// Installed course faces' `(weight, italic)` per lower-cased family.
type CourseWeights = std::collections::HashMap<String, Vec<(u16, bool)>>;

fn course_weights(ctx: &egui::Context, family: &str) -> Option<Vec<(u16, bool)>> {
    let map =
        ctx.data(|data| data.get_temp::<Arc<CourseWeights>>(egui::Id::unique(COURSE_WEIGHTS_ID)))?;
    map.get(&family.trim().to_ascii_lowercase()).cloned()
}

fn mark_slanted(ctx: &egui::Context, family: &FontFamily) {
    ctx.data_mut(|data| {
        let id = egui::Id::unique(SLANTED_FAMILIES_ID);
        let mut set = data.get_temp::<HashSet<String>>(id).unwrap_or_default();
        if set.insert(family.to_string()) {
            data.insert_temp(id, set);
        }
    });
}

fn is_slanted(ctx: &egui::Context, family: &FontFamily) -> bool {
    ctx.data(|data| {
        data.get_temp::<HashSet<String>>(egui::Id::unique(SLANTED_FAMILIES_ID))
            .is_some_and(|set| set.contains(&family.to_string()))
    })
}

/// Try a weighted system lookup once per `(family, weight, italic)`; true the first time.
fn first_weighted_try(ctx: &egui::Context, key: (String, u16, bool)) -> bool {
    ctx.data_mut(|data| {
        let id = egui::Id::unique(TRIED_WEIGHTED_FACES_ID);
        let mut set = data
            .get_temp::<HashSet<(String, u16, bool)>>(id)
            .unwrap_or_default();
        let fresh = set.insert(key);
        if fresh {
            data.insert_temp(id, set);
        }
        fresh
    })
}

/// `ctx.data` key holding whether [`install_line_breaker`] already ran on `ctx`.
const LINE_BREAKER_INSTALLED_ID: &str = "coursecraft-line-breaker-installed";

/// Install the shared line breaker ([`crate::CourseLineBreaker`]) on `ctx`, once.
///
/// The breaker gives Thai, Japanese, Korean and the other scripts covered in
/// M104 their word and kinsoku breaks, and leaves plain Latin text wrapping
/// exactly as the default breaker did. Safe to call every frame: after the
/// first call it is a single `ctx.data` lookup. Contexts created away from
/// [`install_fonts`] (an offscreen sub-context that only receives font
/// definitions, say) call this directly.
pub fn install_line_breaker(ctx: &egui::Context) {
    let id = egui::Id::unique(LINE_BREAKER_INSTALLED_ID);
    let installed = ctx.data(|data| data.get_temp::<bool>(id).unwrap_or(false));
    if installed {
        return;
    }
    ctx.set_line_breaker(crate::line_breaking::course_line_breaker());
    ctx.data_mut(|data| data.insert_temp(id, true));
}

/// Install the bundled Inter and Phosphor font families into an [`egui::Context`],
/// with the shared line breaker from [`install_line_breaker`].
///
/// Calling this again never resets the font atlas, and it leaves any custom
/// course faces installed by [`install_course_fonts`] in place.
pub fn install_fonts(ctx: &egui::Context) {
    install_line_breaker(ctx);
    if installed_course_font_key(ctx).is_some() {
        return;
    }
    install_base(ctx);
}

/// A stable egui family name for one course face.
#[must_use]
pub fn system_face_family(family: &str, style: FontStyle) -> FontFamily {
    FontFamily::Name(
        format!(
            "coursecraft-sysfont:{}:{}",
            family.trim().to_ascii_lowercase(),
            style.as_str()
        )
        .into(),
    )
}
/// A stable egui family name for one course face of a given weight.
#[must_use]
pub fn course_weight_family(family: &str, weight: u16, italic: bool) -> FontFamily {
    FontFamily::Name(
        format!(
            "coursecraft-font:{}:w{weight}:{}",
            family.trim().to_ascii_lowercase(),
            if italic { "i" } else { "n" }
        )
        .into(),
    )
}

/// A stable egui family name for an installed face asked for at a given weight.
#[must_use]
pub fn system_weight_family(family: &str, weight: u16, italic: bool) -> FontFamily {
    FontFamily::Name(
        format!(
            "coursecraft-sysfont:{}:w{weight}:{}",
            family.trim().to_ascii_lowercase(),
            if italic { "i" } else { "n" }
        )
        .into(),
    )
}

#[must_use]
pub fn course_face_family(family: &str, style: FontStyle) -> FontFamily {
    FontFamily::Name(
        format!(
            "coursecraft-font:{}:{}",
            family.trim().to_ascii_lowercase(),
            style.as_str()
        )
        .into(),
    )
}

fn course_font_key(course: &Course, media: &dyn MediaSource) -> (usize, u64) {
    let mut hash = FNV_OFFSET_BASIS;
    for face in &course.fonts {
        let (status, len) = match media.get(&face.src) {
            MediaFetch::Ready(bytes) => (1u8, bytes.len() as u64),
            MediaFetch::Pending => (2u8, 0u64),
            MediaFetch::Missing => (3u8, 0u64),
        };
        let style_tag = match face.style {
            FontStyle::Regular => 0u8,
            FontStyle::Bold => 1u8,
            FontStyle::Italic => 2u8,
            FontStyle::BoldItalic => 3u8,
        };
        hash = fnv1a_str(hash, &face.family);
        hash = fnv1a_bytes(hash, &[style_tag, status, u8::from(face.fallback)]);
        hash = fnv1a_bytes(hash, &face.weight_value().to_le_bytes());
        hash = fnv1a_str(hash, &face.src);
        hash = fnv1a_bytes(hash, &len.to_le_bytes());
    }
    (course.fonts.len(), hash)
}

thread_local! {
    /// Whether the course whose fonts this thread installed last holds faces named
    /// "Open Sans" (set by [`note_course_fonts`]).
    static REAL_OPEN_SANS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether `course` holds font faces of its own named "Open Sans".
#[must_use]
pub fn course_has_open_sans_faces(course: &Course) -> bool {
    course
        .fonts
        .iter()
        .any(|face| face.family.trim().eq_ignore_ascii_case("Open Sans"))
}

/// Record whether `course` holds Open Sans faces for [`is_legacy_default_font`] on this
/// thread. [`install_course_fonts`] and every course-level compose call it, so text
/// composed before the fonts are installed (offscreen renders, publish thumbnails)
/// resolves "Open Sans" for the right course too.
pub fn note_course_fonts(course: &Course) {
    REAL_OPEN_SANS.with(|flag| flag.set(course_has_open_sans_faces(course)));
}

/// Whether `name` is the old default font name "Open Sans", drawn with Inter (or the
/// theme font). It names the real Open Sans instead once the course whose fonts were
/// installed last on this thread holds Open Sans faces of its own, as it does after
/// you pick the installed Open Sans (GitHub #35).
#[must_use]
pub fn is_legacy_default_font(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case("Open Sans") && !REAL_OPEN_SANS.with(std::cell::Cell::get)
}

/// Register every course font face and one egui family per (family, style),
/// with Inter after it as the glyph fallback.
///
/// Safe to call every frame: the font atlas is only reset when the set of
/// faces, their sources or their loaded sizes change.
pub fn install_course_fonts(ctx: &egui::Context, course: &Course, media: &dyn MediaSource) {
    install_line_breaker(ctx);
    note_course_fonts(course);
    // It picks the system faces for characters no font of the course has. One context has
    // one such language, and most of these characters are the slides'. So when the player is
    // in another language and no course font covers its labels, they too get the face of the
    // slides' language: with slides in Japanese and a player in Chinese, the labels show
    // Japanese forms of the characters both share.
    let lang = course
        .slides_language()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::unique(COURSE_LANG_ID), lang);
    });
    if course.fonts.is_empty() {
        if installed_course_font_key(ctx) != Some((0, 0)) {
            install_base(ctx);
        }
        return;
    }

    let key = course_font_key(course, media);
    if installed_course_font_key(ctx) == Some(key) {
        return;
    }

    let mut fonts = base_definitions();
    let ui_blob = active_ui_fallback_blob(ctx);
    let locale_font = active_ui_locale_font(ctx);
    apply_ui_fallbacks(
        &mut fonts,
        ui_blob.as_ref(),
        locale_font.as_ref(),
        active_ui_vertical_metrics(ctx),
    );
    let inter_fallback = slide_fallback_chain();

    let mut weights: CourseWeights = std::collections::HashMap::new();
    let mut shifts: BaselineShifts = std::collections::HashMap::new();
    let mut course_font_bytes: Vec<(String, Arc<[u8]>)> = Vec::new();
    let mut fallback_keys: Vec<(String, u16, bool)> = Vec::new();
    for (index, face) in course.fonts.iter().enumerate() {
        let MediaFetch::Ready(bytes) = media.get(&face.src) else {
            continue;
        };
        // Treat a hostile or corrupt file as missing; never feed egui bytes
        // that do not parse as a font.
        let Ok(faces) = coursecraft_media::font_collection_info(&bytes) else {
            continue;
        };
        let face_index = coursecraft_media::font::collection_face_index(
            &faces,
            &face.family,
            Some(face.weight_value()),
            |style| to_course_style(style) == face.style,
        );
        course_font_bytes.push((face.family.clone(), Arc::clone(&bytes)));
        if let Some((_, info, aliases)) = faces.iter().find(|(idx, _, _)| *idx == face_index) {
            for extra in std::iter::once(&info.family).chain(aliases.iter()) {
                let trimmed = extra.trim();
                if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(face.family.trim()) {
                    course_font_bytes.push((trimmed.to_owned(), Arc::clone(&bytes)));
                }
            }
        }
        let data_key = format!("course-font-{index}");
        let shift = coursecraft_media::baseline_shift_fraction(&bytes, face_index);
        let mut font_data = FontData::from_owned(bytes.to_vec());
        font_data.index = face_index;
        if face.fallback {
            // A publish-added fallback face (M104 s5): not a family the author
            // picked, so no named family or weight is registered for it. It
            // joins every text chain after Inter below, baseline-aligned like
            // the desktop coverage faces in `ensure_family_coverage`.
            let mut tweak = egui::epaint::text::FontTweak::default();
            tweak.set_baseline_fallback(true);
            font_data = font_data.tweak(tweak);
            fonts
                .font_data
                .insert(data_key.clone(), Arc::new(font_data));
            fallback_keys.push((data_key, face.weight_value(), face.style.is_italic()));
            continue;
        }
        fonts
            .font_data
            .insert(data_key.clone(), Arc::new(font_data));
        let mut list = Vec::with_capacity(1 + inter_fallback.len());
        list.push(data_key);
        // Inter follows the course face so a missing glyph never turns into a
        // box while the bundled font can draw it.
        list.extend(inter_fallback.iter().cloned());
        let weight = face.weight_value();
        let italic = face.style.is_italic();
        let slot = weights
            .entry(face.family.trim().to_ascii_lowercase())
            .or_default();
        if !slot.contains(&(weight, italic)) {
            slot.push((weight, italic));
        }
        let weight_family = course_weight_family(&face.family, weight, italic);
        if shift > 0.0
            && let Some(key) = family_key(&weight_family)
        {
            shifts.insert(key.to_owned(), shift);
        }
        fonts.families.insert(weight_family, list.clone());
        // The first face of each (family, style) keeps the style key.
        let style_family = course_face_family(&face.family, face.style);
        if let std::collections::btree_map::Entry::Vacant(slot) =
            fonts.families.entry(style_family.clone())
        {
            if shift > 0.0
                && let Some(key) = family_key(&style_family)
            {
                shifts.insert(key.to_owned(), shift);
            }
            slot.insert(list);
        }
    }

    if !fallback_keys.is_empty() {
        for (family, chain) in &mut fonts.families {
            if family_key(family).is_some_and(|name| name == "phosphor" || name == "phosphor-fill")
                || is_ui_font_family(family)
            {
                continue;
            }
            // A package may carry the same fallback family at several
            // weights: each chain puts the face nearest its own weight
            // and slant first, so bold text draws the bold fallback and
            // regular text the regular one, whatever their package order.
            let (own_weight, own_italic) = family_weight_italic(family);
            let mut ordered = fallback_keys.clone();
            ordered.sort_by_key(|(_, weight, italic)| {
                (*italic != own_italic, weight.abs_diff(own_weight))
            });
            insert_fallback_keys(chain, &ordered);
        }
    }

    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::unique(COURSE_WEIGHTS_ID), Arc::new(weights));
        data.insert_temp(
            egui::Id::unique(COURSE_FALLBACK_KEYS_ID),
            Arc::new(fallback_keys),
        );
        data.insert_temp(egui::Id::unique(BASELINE_SHIFTS_ID), Arc::new(shifts));
        data.insert_temp(
            egui::Id::unique(COURSE_FONT_BYTES_ID),
            Arc::new(course_font_bytes),
        );
    });
    set_fonts_and_track(ctx, fonts, "inter_regular");
    clear_tried_system_faces(ctx);
    clear_coverage_faces(ctx);
    store_course_font_key(ctx, key);
}

/// Deterministic non-zero cache key for SVG `<text>` font state in `ctx`.
///
/// Changes whenever course fonts or the system font provider change, without
/// hashing ephemeral allocation addresses.
pub(crate) fn svg_font_cache_key(ctx: &egui::Context) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    hash = fnv1a_bytes(hash, &font_epoch(ctx).to_le_bytes());
    let (course_count, course_hash) = installed_course_font_key(ctx).unwrap_or((0, 0));
    hash = fnv1a_bytes(hash, &course_count.to_le_bytes());
    hash = fnv1a_bytes(hash, &course_hash.to_le_bytes());
    if hash == 0 { 1 } else { hash }
}

/// Resolve course and installed system fonts for pre-parsed SVG font lists.
///
/// Follows CSS fallback list order (`font-family="Brand, Arial, sans-serif"`):
/// the first available family in `(SVG @font-face -> course -> installed)` wins,
/// and look-alike fonts are never substituted.
pub(crate) fn svg_font_set_for_lists(
    ctx: &egui::Context,
    font_lists: &[coursecraft_media::SvgFontListUse],
) -> coursecraft_media::SvgFontSet {
    let mut set = coursecraft_media::SvgFontSet::default();
    if font_lists.is_empty() {
        return set;
    }

    let course_bytes = ctx.data(|data| {
        data.get_temp::<Arc<Vec<(String, Arc<[u8]>)>>>(egui::Id::unique(COURSE_FONT_BYTES_ID))
    });
    let provider = system_font_provider(ctx);

    let mut seen_course_indices: HashSet<usize> = HashSet::new();
    let mut queried_system: std::collections::HashMap<(String, u16, bool), bool> =
        std::collections::HashMap::new();
    let mut seen_system_faces: HashSet<(String, u16, bool, u32)> = HashSet::new();

    for list in font_lists {
        for family in &list.families {
            let trimmed = family.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(cb) = &course_bytes {
                let mut matched_course = false;
                for (idx, (cfam, bytes)) in cb.iter().enumerate() {
                    if cfam.trim().eq_ignore_ascii_case(trimmed) {
                        matched_course = true;
                        if seen_course_indices.insert(idx) {
                            set.course_font_aliases
                                .push((cfam.clone(), Arc::clone(bytes)));
                        }
                    }
                }
                if matched_course {
                    break;
                }
            }
            if let Some(p) = &provider {
                let lower = trimmed.to_ascii_lowercase();
                let query_key = (lower.clone(), list.weight, list.italic);
                if let Some(&matched) = queried_system.get(&query_key) {
                    if matched {
                        break;
                    }
                    continue;
                }
                if let Some((actual_weight, actual_italic, data)) =
                    p.load_face_weighted(trimmed, list.weight, list.italic)
                {
                    queried_system.insert(query_key, true);
                    if seen_system_faces.insert((
                        lower,
                        actual_weight,
                        actual_italic,
                        data.face_index,
                    )) {
                        set.system_font_aliases
                            .push((trimmed.to_owned(), data.bytes));
                    }
                    break;
                }
                queried_system.insert(query_key, false);
            }
        }
    }

    set
}

/// Resolve the course and installed system fonts referenced by an SVG's `<text>`
/// elements, plus a deterministic cache key (`0` when the SVG has no `<text>`).
///
/// Follows CSS fallback list order (`font-family="Brand, Arial, sans-serif"`):
/// the first available family in `(SVG @font-face -> course -> installed)` wins,
/// and look-alike fonts are never substituted.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn svg_font_set_for_ctx(
    ctx: &egui::Context,
    svg_bytes: &[u8],
) -> (coursecraft_media::SvgFontSet, u64) {
    if !coursecraft_media::svg_has_text(svg_bytes) {
        return (coursecraft_media::SvgFontSet::default(), 0);
    }
    let font_lists = coursecraft_media::svg_used_font_lists(svg_bytes);
    (
        svg_font_set_for_lists(ctx, &font_lists),
        svg_font_cache_key(ctx),
    )
}

fn to_course_style(style: coursecraft_media::FontFileStyle) -> FontStyle {
    match style {
        coursecraft_media::FontFileStyle::Regular => FontStyle::Regular,
        coursecraft_media::FontFileStyle::Bold => FontStyle::Bold,
        coursecraft_media::FontFileStyle::Italic => FontStyle::Italic,
        coursecraft_media::FontFileStyle::BoldItalic => FontStyle::BoldItalic,
    }
}

fn inter_family(bold: bool, italic: bool) -> &'static str {
    match (bold, italic) {
        (false, false) => "inter",
        (true, false) => "inter-bold",
        (false, true) => "inter-italic",
        (true, true) => "inter-bold-italic",
    }
}

fn style_for(bold: bool, italic: bool) -> FontStyle {
    match (bold, italic) {
        (false, false) => FontStyle::Regular,
        (true, false) => FontStyle::Bold,
        (false, true) => FontStyle::Italic,
        (true, true) => FontStyle::BoldItalic,
    }
}

fn family_exists(ctx: &egui::Context, family: &FontFamily) -> bool {
    if let Some(families) = registered_families(ctx) {
        return families.contains(family);
    }
    ctx.fonts(|f| f.definitions().families.contains_key(family))
}

fn registered_families(ctx: &egui::Context) -> Option<Arc<HashSet<FontFamily>>> {
    ctx.data(|data| {
        data.get_temp::<Arc<HashSet<FontFamily>>>(egui::Id::unique(INSTALLED_FAMILIES_ID))
    })
}

fn insert_fallback_keys(chain: &mut Vec<String>, ordered: &[(String, u16, bool)]) {
    for (key, _, _) in ordered {
        if !chain.contains(key) {
            let at = chain
                .iter()
                .position(|existing| existing.starts_with("phosphor"));
            match at {
                Some(at) => chain.insert(at, key.clone()),
                None => chain.push(key.clone()),
            }
        }
    }
}

/// Register `data` as egui family `target` (with Inter after it) unless it exists.
fn install_system_data(
    ctx: &egui::Context,
    target: FontFamily,
    data_key: String,
    data: SystemFontData,
) -> FontFamily {
    if family_exists(ctx, &target) {
        return target;
    }
    let mut defs = match pending_defs_for_pass(ctx) {
        Some(pending) => {
            #[cfg(debug_assertions)]
            crate::media::test_counts::note_font_def_clone();
            (*pending).clone()
        }
        None => {
            #[cfg(debug_assertions)]
            crate::media::test_counts::note_font_def_clone();
            ctx.fonts(|f| f.definitions().clone())
        }
    };
    record_baseline_shift(
        ctx,
        &target,
        coursecraft_media::system_font_baseline_shift_fraction(&data.bytes, data.face_index),
    );
    let font_data = shared_font_data(&data.bytes, data.face_index);
    defs.font_data.insert(data_key.clone(), Arc::new(font_data));
    // Inherit Inter, symbol and Phosphor fallbacks without copying
    // Proportional's regular-weight coverage faces or interface-only fonts,
    // so `ensure_family_coverage` resolves `target`'s own weight and slant.
    // Any package `fallback: true` course faces are re-ordered nearest
    // `target`'s weight and slant to match `install_course_fonts`.
    let (own_weight, own_italic) = family_weight_italic(&target);
    let mut inter_fallback = slide_fallback_chain();
    let course_fallbacks = ctx.data(|data| {
        data.get_temp::<Arc<Vec<(String, u16, bool)>>>(egui::Id::unique(COURSE_FALLBACK_KEYS_ID))
    });
    let mut ordered_fallbacks: Vec<(String, u16, bool)> = match course_fallbacks {
        Some(keys) => (*keys).clone(),
        None => defs
            .families
            .get(&FontFamily::Proportional)
            .into_iter()
            .flatten()
            .filter(|key| key.starts_with("course-font-"))
            .map(|key| {
                let (weight, italic) = defs
                    .font_data
                    .get(key)
                    .and_then(|d| coursecraft_media::font_info_at(d.bytes(), d.index).ok())
                    .map_or((400, false), |info| (info.weight, info.italic));
                (key.clone(), weight, italic)
            })
            .collect(),
    };
    ordered_fallbacks
        .sort_by_key(|(_, weight, italic)| (*italic != own_italic, weight.abs_diff(own_weight)));
    insert_fallback_keys(&mut inter_fallback, &ordered_fallbacks);
    let mut list = Vec::with_capacity(1 + inter_fallback.len());
    list.push(data_key.clone());
    list.extend(inter_fallback);
    defs.families.insert(target.clone(), list);
    set_fonts_and_track(ctx, defs, &data_key);
    ctx.request_repaint();
    target
}

/// Choose a slide text font, resolving `family` to:
/// 1. course-embedded face (exact style, then regular)
/// 2. installed system face (exact style, then regular)
/// 3. the base family of a name ending in a weight word (`Montserrat ExtraBold`)
/// 4. Inter (exact style, then proportional).
#[must_use]
pub fn slide_font_named(
    ctx: &egui::Context,
    family: Option<&str>,
    bold: bool,
    italic: bool,
    size: f32,
) -> FontId {
    slide_font_weighted(ctx, family, if bold { 700 } else { 400 }, italic, size)
}

/// Choose a slide text font for a weight `100..=900`: the same order as
/// [`slide_font_named`], each step taking the face closest to `weight`.
#[must_use]
pub fn slide_font_weighted(
    ctx: &egui::Context,
    family: Option<&str>,
    weight: u16,
    italic: bool,
    size: f32,
) -> FontId {
    slide_font_styled(ctx, family, weight, italic, size).0
}

/// Resolve a preview from registered font families, without loading a face.
#[must_use]
pub fn slide_font_weighted_loaded(
    ctx: &egui::Context,
    family: Option<&str>,
    weight: u16,
    italic: bool,
    size: f32,
) -> Option<FontId> {
    let registered = registered_families(ctx)?;
    let weight = weight.clamp(100, 900);
    let name = family.map_or("", str::trim);
    let name = name
        .char_indices()
        .nth(coursecraft_course::MAX_FONT_FAMILY_CHARS)
        .map_or(name, |(i, _)| &name[..i]);
    if name.is_empty() || name.eq_ignore_ascii_case("Inter") || is_legacy_default_font(name) {
        let family = inter_weight_family(weight, italic);
        return registered
            .contains(&family)
            .then(|| FontId::new(size, family));
    }
    let loaded = |name: &str, weight: u16| {
        let exact_same = [
            course_weight_family(name, weight, italic),
            system_weight_family(name, weight, italic),
        ]
        .into_iter()
        .find(|family| registered.contains(family));
        if let Some(family) = exact_same {
            return Some(FontId::new(size, family));
        }
        if let Some(faces) = course_weights(ctx, name) {
            let same: Vec<u16> = faces
                .iter()
                .filter(|(_, i)| *i == italic)
                .map(|(w, _)| *w)
                .collect();
            let (pool, slant) = if same.is_empty() {
                (faces.iter().map(|(w, _)| *w).collect(), !italic)
            } else {
                (same, italic)
            };
            if let Some(w) = coursecraft_course::nearest_weight(pool, weight) {
                let family = course_weight_family(name, w, slant);
                if registered.contains(&family) {
                    return Some(FontId::new(size, family));
                }
            }
        }
        let requested_style = style_for(weight >= 600, italic);
        for style in [requested_style, FontStyle::Regular] {
            let family = course_face_family(name, style);
            if registered.contains(&family) {
                return Some(FontId::new(size, family));
            }
        }
        [
            course_weight_family(name, weight, !italic),
            system_weight_family(name, weight, !italic),
        ]
        .into_iter()
        .find(|family| registered.contains(family))
        .map(|family| FontId::new(size, family))
    };
    loaded(name, weight)
        .or_else(|| {
            // The same substitution families the canvas draws with, so a
            // preview row matches the slide when only the substitute is installed.
            substitutes(name)
                .iter()
                .find_map(|alias| loaded(alias, weight))
        })
        .or_else(|| {
            let (base, named) = coursecraft_course::split_font_weight(name)?;
            let weight = match weight {
                400 => named,
                700 => named.max(700),
                other => other,
            };
            loaded(base, weight).or_else(|| {
                substitutes(base)
                    .iter()
                    .find_map(|alias| loaded(alias, weight))
            })
        })
}

/// [`slide_font_weighted`], and whether the text must be slanted by the layout
/// (`TextFormat::italics`): true when italic was asked for and the chosen family
/// has no italic face, so it draws an upright one.
#[must_use]
pub fn slide_font_styled(
    ctx: &egui::Context,
    family: Option<&str>,
    weight: u16,
    italic: bool,
    size: f32,
) -> (FontId, bool) {
    let weight = weight.clamp(100, 900);
    let name = family
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| {
            // Names are capped like course font families.
            name.char_indices()
                .nth(coursecraft_course::MAX_FONT_FAMILY_CHARS)
                .map_or(name, |(i, _)| &name[..i])
        });

    if let Some(name) = name
        && !name.eq_ignore_ascii_case("Inter")
        && !is_legacy_default_font(name)
    {
        if let Some(found) = heavy_fallback(ctx, name, weight, italic, size) {
            return found;
        }
        if let Some(found) = named_face(ctx, name, weight, italic, size) {
            return found;
        }
        if let Some(found) = alias_face(ctx, name, weight, italic, size) {
            return found;
        }
        // No font has the full name: a weight word at its end gives the base
        // family at that weight. One split only, never recursive.
        if let Some((base, named)) = coursecraft_course::split_font_weight(name) {
            let weight = match weight {
                400 => named,
                700 => named.max(700),
                other => other,
            };
            if let Some(found) = heavy_fallback(ctx, base, weight, italic, size) {
                return found;
            }
            if let Some(found) = named_face(ctx, base, weight, italic, size) {
                return found;
            }
            if let Some(found) = alias_face(ctx, base, weight, italic, size) {
                return found;
            }
            return (inter_font(ctx, weight, italic, size), false);
        }
    }
    (inter_font(ctx, weight, italic, size), false)
}

/// A course face, else an installed face, of `name` closest to `weight`.
/// Families drawn with the same letter widths, for a face this machine lacks.
fn metric_aliases(name: &str) -> &'static [&'static str] {
    match name.to_ascii_lowercase().as_str() {
        "arial" | "helvetica" | "helvetica neue" => &["Liberation Sans", "Arimo"],
        "times new roman" | "times" => &["Liberation Serif", "Tinos"],
        "courier new" | "courier" => &["Liberation Mono", "Cousine"],
        "calibri" => &["Carlito"],
        "cambria" => &["Caladea"],
        _ => &[],
    }
}

/// Installed families that draw a family this machine lacks with the same letter
/// widths, for text of any weight (unlike [`metric_aliases`], used for bold only).
fn substitutes(name: &str) -> &'static [&'static str] {
    match name.to_ascii_lowercase().as_str() {
        // The Go Noto families take their Latin letters from Noto Sans.
        "go noto current" | "go noto kurrent" | "go noto universal" => &["Noto Sans"],
        _ => &[],
    }
}

/// A face of a [`substitutes`] family for `name`: the text keeps its line breaks
/// instead of wrapping differently in the wider Inter.
fn alias_face(
    ctx: &egui::Context,
    name: &str,
    weight: u16,
    italic: bool,
    size: f32,
) -> Option<(FontId, bool)> {
    substitutes(name)
        .iter()
        .find_map(|alias| named_face(ctx, alias, weight, italic, size))
}

/// Bold or heavier text in one of the core families (Arial, Times New Roman,
/// Courier New, Calibri, Cambria and their peers) installed with light faces only: drawn with an
/// installed metric-compatible family's bold instead of the regular face. `None`
/// otherwise, and then a family's only face draws its bold text too.
fn heavy_fallback(
    ctx: &egui::Context,
    name: &str,
    weight: u16,
    italic: bool,
    size: f32,
) -> Option<(FontId, bool)> {
    // A course's own family draws with its own faces, bold or not.
    if weight < 600 || course_weights(ctx, name).is_some_and(|f| !f.is_empty()) {
        return None;
    }
    let has_bold = |family: &str| {
        let both = [
            font_weights(ctx, family, italic),
            font_weights(ctx, family, !italic),
        ];
        let all: Vec<u16> = both.into_iter().flatten().collect();
        (!all.is_empty()).then(|| all.iter().any(|w| *w >= 600))
    };
    if has_bold(name)? {
        return None;
    }
    metric_aliases(name).iter().find_map(|alias| {
        (has_bold(alias) == Some(true))
            .then(|| named_face(ctx, alias, weight, italic, size))
            .flatten()
    })
}

fn named_face(
    ctx: &egui::Context,
    name: &str,
    weight: u16,
    italic: bool,
    size: f32,
) -> Option<(FontId, bool)> {
    if let Some(faces) = course_weights(ctx, name) {
        let same: Vec<u16> = faces
            .iter()
            .filter(|(_, i)| *i == italic)
            .map(|(w, _)| *w)
            .collect();
        let (pool, slant) = if same.is_empty() {
            (faces.iter().map(|(w, _)| *w).collect(), !italic)
        } else {
            (same, italic)
        };
        if let Some(w) = coursecraft_course::nearest_weight(pool, weight) {
            let family = course_weight_family(name, w, slant);
            if family_exists(ctx, &family) {
                return Some((FontId::new(size, family), italic && !slant));
            }
        }
    }
    // Old style keys (faces installed before weights were tracked).
    let requested_style = style_for(weight >= 600, italic);
    for style in [requested_style, FontStyle::Regular] {
        let family = course_face_family(name, style);
        if family_exists(ctx, &family) {
            return Some((FontId::new(size, family), italic && !style.is_italic()));
        }
    }

    // Installed system font (desktop only, when a provider is registered).
    let target = system_weight_family(name, weight, italic);
    if family_exists(ctx, &target) {
        let slanted = italic && is_slanted(ctx, &target);
        return Some((FontId::new(size, target), slanted));
    }
    if first_weighted_try(ctx, (name.to_ascii_lowercase(), weight, italic))
        && let Some(provider) = system_font_provider(ctx)
        && let Some((actual, face_italic, data)) = provider.load_face_weighted(name, weight, italic)
    {
        let slanted = italic && !face_italic;
        if slanted {
            mark_slanted(ctx, &target);
        }
        let data_key = format!(
            "sys-font:{}:w{actual}:{}",
            name.to_ascii_lowercase(),
            if italic { "i" } else { "n" }
        );
        let installed = install_system_data(ctx, target, data_key, data);
        return Some((FontId::new(size, installed), slanted));
    }
    None
}

/// The weights `family` can draw at without substitution, lightest first: its
/// course faces, its installed faces (desktop), or Inter's four. Empty when the
/// family is unknown here.
#[must_use]
pub fn font_weights(ctx: &egui::Context, family: &str, italic: bool) -> Vec<u16> {
    let name = family.trim();
    if name.is_empty() || name.eq_ignore_ascii_case("Inter") || is_legacy_default_font(name) {
        return if italic {
            vec![400, 700]
        } else {
            vec![400, 500, 600, 700]
        };
    }
    let mut out: Vec<u16> = course_weights(ctx, name)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, i)| *i == italic)
        .map(|(w, _)| w)
        .collect();
    if let Some(provider) = system_font_provider(ctx) {
        out.extend(provider.weights(name, italic));
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Whether this weight is already registered from a course font.
#[must_use]
pub fn course_has_font_weight(ctx: &egui::Context, family: &str, weight: u16) -> bool {
    course_weights(ctx, family).is_some_and(|faces| faces.iter().any(|(w, _)| *w == weight))
}

/// The bundled Inter face closest to `weight`: regular, medium, semibold and bold
/// upright; regular and bold italic.
fn inter_font(ctx: &egui::Context, weight: u16, italic: bool, size: f32) -> FontId {
    let target = inter_weight_family(weight, italic);
    let font_family = if family_exists(ctx, &target) {
        target
    } else {
        FontFamily::Proportional
    };
    FontId::new(size, font_family)
}

fn inter_weight_family(weight: u16, italic: bool) -> FontFamily {
    let name = match (italic, weight) {
        (true, w) => inter_family(w >= 600, true),
        (false, 0..=449) => "inter",
        (false, 450..=549) => "inter-medium",
        (false, 550..=649) => "inter-semibold",
        (false, _) => "inter-bold",
    };
    FontFamily::Name(name.into())
}

/// Choose the appropriate slide text font, falling back to [`FontFamily::Proportional`]
/// if [`install_fonts`] has not been called on `ctx`.
#[must_use]
pub fn slide_font(ctx: &egui::Context, bold: bool, italic: bool, size: f32) -> FontId {
    slide_font_named(ctx, None, bold, italic, size)
}

/// Font for a question slide prompt, using the theme heading font and weight.
#[must_use]
pub fn question_prompt_font(
    ctx: &egui::Context,
    theme: Option<&coursecraft_course::Theme>,
    size: f32,
) -> FontId {
    let family = theme.map(coursecraft_course::Theme::heading_font_or_body);
    let weight = theme.and_then(|t| t.heading_font_weight).unwrap_or(700);
    slide_font_weighted(ctx, family, weight, false, size)
}

pub(crate) fn question_label_font(
    ctx: &egui::Context,
    theme: Option<&coursecraft_course::Theme>,
    style: Option<&coursecraft_course::TextStyle>,
    heading: bool,
    scale: f32,
) -> FontId {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let default_size = if heading { 28.0 } else { 22.0 };
    let Some(s) = style else {
        let size = (default_size * scale).clamp(1.0, coursecraft_course::MAX_TEXT_SIZE);
        return if heading {
            question_prompt_font(ctx, theme, size)
        } else {
            question_body_font(ctx, theme, size)
        };
    };
    let base_size = if s.size.is_finite() {
        s.size.clamp(1.0, coursecraft_course::MAX_TEXT_SIZE)
    } else {
        default_size
    };
    let size = (base_size * scale).clamp(1.0, coursecraft_course::MAX_TEXT_SIZE);
    let (family, weight) = coursecraft_course::question_layout::question_face(s, theme, heading);
    slide_font_weighted(ctx, family, weight, s.italic, size)
}

/// Font for question choices, answers, and unstyled question buttons, using the theme body font and weight.
#[must_use]
pub fn question_body_font(
    ctx: &egui::Context,
    theme: Option<&coursecraft_course::Theme>,
    size: f32,
) -> FontId {
    let family = theme.map(|t| t.font.as_str());
    let weight = theme.and_then(|t| t.font_weight).unwrap_or(400);
    slide_font_weighted(ctx, family, weight, false, size)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use coursecraft_course::FontFace;

    /// The symbol fallback is installed after Inter, so the cross, check and star draw.
    #[test]
    fn symbol_fallback_is_in_the_proportional_family() {
        let defs = base_definitions();
        let list = defs
            .families
            .get(&FontFamily::Proportional)
            .expect("proportional family");
        let inter = list
            .iter()
            .position(|n| n == "inter_regular")
            .expect("inter");
        let symbols = list
            .iter()
            .position(|n| n == "symbols_fallback")
            .expect("symbols");
        assert!(inter < symbols);
        for ch in [
            '\u{2715}', '\u{2713}', '\u{2714}', '\u{2717}', '\u{2605}', '\u{2606}',
        ] {
            assert!(coursecraft_media::text_metrics::bundled_fonts_can_draw(ch));
        }
    }

    /// The four Inter faces whose `.notdef` shipped empty gain Medium's
    /// visible box outline at start-up; their cmap, advances and metrics
    /// tables are untouched, so drawn text and its widths do not change.
    #[test]
    fn m108_b12_bundled_inter_faces_gain_a_visible_notdef() {
        for bytes in [INTER_REGULAR, INTER_BOLD, INTER_ITALIC, INTER_BOLD_ITALIC] {
            let patched = with_visible_notdef(bytes, INTER_MEDIUM);
            assert!(
                coursecraft_media::font_face_drawable(&patched, 0),
                "patched face still parses"
            );
            // Glyph 0 was empty in the bundled face and draws in the copy.
            let glyph0 = |face: &[u8]| -> Vec<u8> {
                let (glyf_off, _) = sfnt_table(face, b"glyf").expect("glyf");
                let offs = glyph_offsets(face).expect("loca");
                let start = glyf_off.saturating_add(offs.first().copied().unwrap_or(0) as usize);
                let end = glyf_off.saturating_add(offs.get(1).copied().unwrap_or(0) as usize);
                face.get(start..end).map(<[u8]>::to_vec).unwrap_or_default()
            };
            let before = glyph0(bytes);
            assert!(
                before.is_empty() || be_u16(&before, 0) == Some(0),
                "bundled face ships an empty .notdef"
            );
            let after = glyph0(&patched);
            assert!(
                be_u16(&after, 0).is_some_and(|n| n > 0),
                "patched face draws its .notdef"
            );
            // Coverage is unchanged: drawn text keeps its glyphs, missing
            // characters stay missing (they draw the box, not a substitute).
            for ch in ['a', '€', '\u{0928}', '\u{0416}', '\u{25FB}'] {
                assert_eq!(
                    coursecraft_media::font_covers_char(&patched, 0, ch),
                    coursecraft_media::font_covers_char(bytes, 0, ch),
                    "{ch:?} coverage changed"
                );
            }
            // Advances and metrics tables are byte-identical.
            for tag in [b"hmtx".as_slice(), b"hhea", b"maxp", b"OS/2", b"cmap"] {
                let table = |face: &[u8]| -> Option<Vec<u8>> {
                    let tag4: &[u8; 4] = tag.try_into().ok()?;
                    let (off, len) = sfnt_table(face, tag4)?;
                    face.get(off..off.saturating_add(len)).map(<[u8]>::to_vec)
                };
                assert_eq!(
                    table(&patched),
                    table(bytes),
                    "{} table changed",
                    String::from_utf8_lossy(tag)
                );
            }
        }
        // Medium already draws its `.notdef`; it is left alone.
        assert_eq!(
            with_visible_notdef(INTER_MEDIUM, INTER_MEDIUM),
            INTER_MEDIUM.to_vec()
        );
        // Hostile bytes never panic and come back unchanged.
        assert_eq!(
            with_visible_notdef(b"not a font", INTER_MEDIUM),
            b"not a font".to_vec()
        );
        assert_eq!(
            with_visible_notdef(INTER_REGULAR, b"not a font"),
            INTER_REGULAR.to_vec()
        );

        // Malformed loca tables (inverted glyph 0 offsets `t0 > t1`, or a
        // non-zero empty glyph 0 `t0 == t1 > 0`) must return unchanged
        // without underflow or corrupting glyph 0's offset.
        let patch_loca = |loca0: u32, loca1: u32| -> Vec<u8> {
            let mut bad = INTER_REGULAR.to_vec();
            let (head_off, _) = sfnt_table(&bad, b"head").expect("head");
            let format = i16::from_be_bytes(
                be_u16(&bad, head_off + 50)
                    .expect("indexToLocFormat")
                    .to_be_bytes(),
            );
            let (loca_off, _) = sfnt_table(&bad, b"loca").expect("loca");
            match format {
                0 => {
                    bad[loca_off..loca_off + 2]
                        .copy_from_slice(&((loca0 / 2) as u16).to_be_bytes());
                    bad[loca_off + 2..loca_off + 4]
                        .copy_from_slice(&((loca1 / 2) as u16).to_be_bytes());
                }
                1 => {
                    bad[loca_off..loca_off + 4].copy_from_slice(&loca0.to_be_bytes());
                    bad[loca_off + 4..loca_off + 8].copy_from_slice(&loca1.to_be_bytes());
                }
                other => panic!("unexpected indexToLocFormat {other}"),
            }
            bad
        };
        let inverted = patch_loca(16, 4);
        assert_eq!(
            with_visible_notdef(&inverted, INTER_MEDIUM),
            inverted,
            "inverted loca[0] > loca[1] must return input unchanged without panicking"
        );
        let shifted = patch_loca(16, 16);
        assert_eq!(
            with_visible_notdef(&shifted, INTER_MEDIUM),
            shifted,
            "non-zero loca[0] == loca[1] must return input unchanged"
        );
    }

    /// Every character a symbol table maps is in the bundled Unicode symbol font, and the font
    /// follows Inter in the proportional family, so a mapped bullet never draws as a box.
    #[test]
    fn every_mapped_symbol_is_in_the_bundled_font() {
        use coursecraft_course::symbols::{SymbolFont, unicode_symbol_chars};
        for font in SymbolFont::ALL {
            for (code, ch) in font.entries() {
                assert!(
                    coursecraft_media::text_metrics::symbols_unicode_can_draw(*ch),
                    "{} code {code:#04X} maps to {ch:?}, which the bundled font lacks",
                    font.name()
                );
            }
        }
        assert!(!unicode_symbol_chars().is_empty());
        let defs = base_definitions();
        let list = defs
            .families
            .get(&FontFamily::Proportional)
            .expect("proportional family");
        assert!(list.iter().any(|n| n == "symbols_unicode"));
    }

    #[test]
    fn undrawable_chars_names_the_object_and_the_character() {
        let course = Course::from_json(
            r#"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},"scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide","objects":[
              {"id":"ok","kind":{"type":"button","label":"✕ Close ✓"},"frame":{"x":0,"y":0,"w":100,"h":40}},
              {"id":"bad","kind":{"type":"button","label":"नमस्ते"},"frame":{"x":0,"y":50,"w":100,"h":40}}
            ]}]}]}"#,
        )
        .expect("course parses");
        let found = undrawable_chars(&course);
        assert!(!found.is_empty());
        assert!(found.iter().all(|u| u.object.as_deref() == Some("bad")));
        assert!(found.iter().any(|u| u.ch == '\u{0928}'));
        assert!(!found.iter().any(|u| u.ch == '\u{2715}'));
    }

    #[test]
    fn m106_s7_undrawable_chars_include_player_string_overrides() {
        let mut course = Course::from_json(
            r#"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},"scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide","objects":[]}]}]}"#,
        )
        .expect("course parses");
        course
            .strings
            .insert("startCourse".to_owned(), "\u{10ffff} Play".to_owned());
        let found = undrawable_chars(&course);
        assert!(
            found.iter().any(|u| u.ch == '\u{10ffff}'
                && u.slide.is_none()
                && u.object.as_deref() == Some("strings/startCourse")),
            "the chrome string override is checked like slide text: {found:?}"
        );
    }

    /// A machine with Arial's regular face only, and Liberation Sans in two weights.
    struct RegularArialOnly;
    impl SystemFontProvider for RegularArialOnly {
        fn load_face(&self, family: &str, _: FontStyle) -> Option<(FontStyle, SystemFontData)> {
            let (_, _, data) = self.load_face_weighted(family, 400, false)?;
            Some((FontStyle::Regular, data))
        }
        fn load_face_weighted(
            &self,
            family: &str,
            weight: u16,
            _: bool,
        ) -> Option<(u16, bool, SystemFontData)> {
            let w = *coursecraft_course::nearest_weight(self.weights(family, false), weight)
                .as_ref()?;
            let bytes: Arc<[u8]> = Arc::from(if w >= 600 { INTER_BOLD } else { INTER_REGULAR });
            Some((
                w,
                false,
                SystemFontData {
                    bytes,
                    face_index: 0,
                },
            ))
        }
        fn weights(&self, family: &str, italic: bool) -> Vec<u16> {
            match (family.to_ascii_lowercase().as_str(), italic) {
                ("arial", false) => vec![400],
                ("liberation sans", false) => vec![400, 700],
                _ => Vec::new(),
            }
        }
    }

    #[test]
    fn heavy_text_in_a_family_without_bold_faces_borrows_a_bold_one() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        set_system_font_provider(&ctx, Some(Arc::new(RegularArialOnly)));
        let name = |f: &FontId| format!("{:?}", f.family);
        let (black, _) = slide_font_styled(&ctx, Some("Arial Black"), 400, false, 20.0);
        assert!(
            name(&black).contains("liberation sans:w900"),
            "{}",
            name(&black)
        );
        let (bold, _) = slide_font_styled(&ctx, Some("Arial"), 700, false, 20.0);
        let (other, _) = slide_font_styled(&ctx, Some("Helvetica Neue"), 700, false, 20.0);
        assert!(!name(&other).contains("liberation"), "{}", name(&other));
        assert!(
            name(&bold).contains("liberation sans:w700"),
            "{}",
            name(&bold)
        );
        let (regular, _) = slide_font_styled(&ctx, Some("Arial"), 400, false, 20.0);
        assert!(name(&regular).contains("arial:w400"), "{}", name(&regular));
    }

    /// A machine with Noto Sans in two weights and no Go Noto family.
    struct NotoSansOnly;
    impl SystemFontProvider for NotoSansOnly {
        fn load_face(&self, family: &str, _: FontStyle) -> Option<(FontStyle, SystemFontData)> {
            let (_, _, data) = self.load_face_weighted(family, 400, false)?;
            Some((FontStyle::Regular, data))
        }
        fn load_face_weighted(
            &self,
            family: &str,
            weight: u16,
            _: bool,
        ) -> Option<(u16, bool, SystemFontData)> {
            let w = *coursecraft_course::nearest_weight(self.weights(family, false), weight)
                .as_ref()?;
            let bytes: Arc<[u8]> = Arc::from(if w >= 600 { INTER_BOLD } else { INTER_REGULAR });
            Some((
                w,
                false,
                SystemFontData {
                    bytes,
                    face_index: 0,
                },
            ))
        }
        fn weights(&self, family: &str, italic: bool) -> Vec<u16> {
            match (family.to_ascii_lowercase().as_str(), italic) {
                ("noto sans", false) => vec![400, 700],
                _ => Vec::new(),
            }
        }
    }

    #[test]
    fn a_missing_go_noto_family_draws_with_noto_sans_not_inter() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        set_system_font_provider(&ctx, Some(Arc::new(NotoSansOnly)));
        let name = |f: &FontId| format!("{:?}", f.family);
        let (regular, _) =
            slide_font_styled(&ctx, Some("Go Noto Current-Regular"), 400, false, 20.0);
        assert!(
            name(&regular).contains("noto sans:w400"),
            "{}",
            name(&regular)
        );
        let (bold, _) = slide_font_styled(&ctx, Some("Go Noto Current-Bold"), 400, false, 20.0);
        assert!(name(&bold).contains("noto sans:w700"), "{}", name(&bold));
        // A family with no substitute still falls back to Inter.
        let (other, _) = slide_font_styled(&ctx, Some("Nowhere Sans"), 400, false, 20.0);
        assert!(!name(&other).contains("noto"), "{}", name(&other));
    }

    struct StaticFontMedia;
    impl MediaSource for StaticFontMedia {
        fn get(&self, src: &str) -> MediaFetch {
            if src == "fonts/custom.ttf" {
                MediaFetch::Ready(Arc::from(INTER_BOLD))
            } else {
                MediaFetch::Missing
            }
        }
    }

    struct WeightedMedia;
    impl MediaSource for WeightedMedia {
        fn get(&self, src: &str) -> MediaFetch {
            match src {
                "fonts/light.ttf" => MediaFetch::Ready(Arc::from(INTER_REGULAR)),
                "fonts/heavy.ttf" => MediaFetch::Ready(Arc::from(INTER_BOLD)),
                _ => MediaFetch::Missing,
            }
        }
    }

    fn open_sans_course(with_faces: bool) -> Course {
        let fonts = if with_faces {
            r#"[{"family":"Open Sans","style":"regular","weight":400,"src":"fonts/light.ttf"}]"#
        } else {
            "[]"
        };
        Course::from_json(&format!(
            r#"{{"schema_version":1,"id":"o","title":"O","slide_size":{{"w":1280,"h":720}},
              "fonts":{fonts},
              "scenes":[{{"id":"sc0","title":"S","slides":[{{"id":"s0","title":"S","objects":[]}}]}}]}}"#
        ))
        .expect("course parses")
    }

    /// GitHub #35: a course holding real Open Sans faces draws "Open Sans" with them.
    #[test]
    fn real_open_sans_faces_draw_open_sans() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        install_course_fonts(&ctx, &open_sans_course(true), &WeightedMedia);
        ctx.run_ui(egui::RawInput::default(), |_ui| {})
            .drop_without_applying_deltas();
        assert!(!is_legacy_default_font("Open Sans"));
        let family = slide_font_named(&ctx, Some("Open Sans"), false, false, 18.0).family;
        assert_eq!(family, course_weight_family("Open Sans", 400, false));
        assert_eq!(font_weights(&ctx, "Open Sans", false), [400]);
    }

    /// Without Open Sans faces, "Open Sans" stays the old default and draws with Inter.
    #[test]
    fn legacy_open_sans_still_draws_inter() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        install_course_fonts(&ctx, &open_sans_course(false), &WeightedMedia);
        assert!(is_legacy_default_font("Open Sans"));
        let family = slide_font_named(&ctx, Some("Open Sans"), false, false, 18.0).family;
        assert_eq!(family, inter_font(&ctx, 400, false, 18.0).family);
    }

    /// Course faces of one style at different weights: text takes the closest one.
    #[test]
    fn course_faces_resolve_by_nearest_weight() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        let course = Course::from_json(
            r#"{"schema_version":1,"id":"w","title":"W","slide_size":{"w":1280,"h":720},
              "fonts":[{"family":"Brand","style":"regular","weight":300,"src":"fonts/light.ttf"},
                       {"family":"Brand","style":"regular","weight":800,"src":"fonts/heavy.ttf"}],
              "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"S","objects":[]}]}]}"#,
        )
        .expect("course parses");
        install_course_fonts(&ctx, &course, &WeightedMedia);
        ctx.run_ui(egui::RawInput::default(), |_ui| {})
            .drop_without_applying_deltas();

        assert_eq!(font_weights(&ctx, "Brand", false), [300, 800]);
        let at = |w: u16| slide_font_weighted(&ctx, Some("Brand"), w, false, 18.0).family;
        assert_eq!(at(400), course_weight_family("Brand", 300, false));
        assert_eq!(at(700), course_weight_family("Brand", 800, false));
        // Bold text on the old API takes the heavy face too.
        let bold = slide_font_named(&ctx, Some("Brand"), true, false, 18.0).family;
        assert_eq!(bold, course_weight_family("Brand", 800, false));
        // Inter's own weights for unknown fonts.
        let medium = slide_font_weighted(&ctx, Some("Nope"), 500, false, 18.0).family;
        assert_eq!(medium, FontFamily::Name("inter-medium".into()));
        // Brand has no italic face: italic draws the upright one, slanted by layout.
        let (italic, slanted) = slide_font_styled(&ctx, Some("Brand"), 300, true, 18.0);
        assert_eq!(italic.family, course_weight_family("Brand", 300, false));
        assert!(slanted);
        assert!(!slide_font_styled(&ctx, Some("Brand"), 300, false, 18.0).1);
        // Inter has real italic faces.
        assert!(!slide_font_styled(&ctx, Some("Nope"), 400, true, 18.0).1);
        // A long hostile name made of weight words resolves without recursion.
        let long = "X Bold".repeat(5_000);
        let _ = slide_font_weighted(&ctx, Some(&long), 400, false, 18.0);
    }

    /// s2 / M34-05: `font_epoch` increments on `install_fonts` and `install_course_fonts`
    /// changes, stays stable on repeated unchanged calls, and `slide_font_named` performs
    /// zero `FontDefinitions` clones across 100 lookups.
    #[test]
    fn s2_font_epoch_bumps_on_install_and_zero_clones_on_lookup() {
        let ctx = egui::Context::default();
        assert_eq!(font_epoch(&ctx), 0, "fresh context starts at epoch 0");

        install_fonts(&ctx);
        let after_base = font_epoch(&ctx);
        assert_eq!(after_base, 1, "install_fonts should bump font_epoch to 1");

        // Repeated install_fonts is a no-op.
        install_fonts(&ctx);
        assert_eq!(font_epoch(&ctx), after_base);

        let empty_course = Course::from_json(
            r#"{"schema_version":1,"id":"empty","title":"Empty","slide_size":{"w":1280,"h":720},"scenes":[{"id":"sc0","title":"Scene 0","slides":[{"id":"s0","title":"Slide 0","objects":[]}]}]}"#,
        )
        .expect("empty course parses");

        // Empty-font course matches already-installed base fonts: no epoch bump.
        install_course_fonts(&ctx, &empty_course, &StaticFontMedia);
        assert_eq!(font_epoch(&ctx), after_base);

        // Adding a course font face bumps font_epoch.
        let mut custom_course = empty_course.clone();
        custom_course.fonts.push(FontFace {
            weight: None,
            family: "CustomBrand".into(),
            style: FontStyle::Regular,
            src: "fonts/custom.ttf".into(),
            fallback: false,
        });
        install_course_fonts(&ctx, &custom_course, &StaticFontMedia);
        let after_custom = font_epoch(&ctx);
        assert_eq!(
            after_custom,
            after_base + 1,
            "adding a course font must bump font_epoch"
        );

        // Advance one pass so egui applies the queued fonts.
        ctx.run_ui(egui::RawInput::default(), |_ui| {})
            .drop_without_applying_deltas();

        #[cfg(debug_assertions)]
        crate::media::test_counts::reset_all();

        // Repeated install_course_fonts with unchanged fonts neither bumps epoch nor clones defs.
        for _ in 0..10 {
            install_course_fonts(&ctx, &custom_course, &StaticFontMedia);
        }
        assert_eq!(font_epoch(&ctx), after_custom);

        // 100 slide_font_named lookups perform 0 FontDefinitions clones.
        for _ in 0..100 {
            let custom = slide_font_named(&ctx, Some("CustomBrand"), false, false, 18.0);
            assert_eq!(
                custom.family,
                course_weight_family("CustomBrand", 400, false)
            );
            let inter = slide_font_named(&ctx, Some("Inter"), true, false, 18.0);
            assert_eq!(inter.family, FontFamily::Name("inter-bold".into()));
            let fallback = slide_font_named(&ctx, Some("UnknownFont"), false, false, 18.0);
            assert_eq!(fallback.family, FontFamily::Name("inter".into()));
            // A weight in an unknown name: the base family, drawn bold.
            let weighted = slide_font_named(&ctx, Some("CustomBrand Light"), false, false, 18.0);
            assert_eq!(
                weighted.family,
                course_weight_family("CustomBrand", 400, false)
            );
            let heavy = slide_font_named(&ctx, Some("UnknownFont ExtraBold"), false, false, 18.0);
            assert_eq!(heavy.family, FontFamily::Name("inter-bold".into()));
        }

        #[cfg(debug_assertions)]
        assert_eq!(
            crate::media::test_counts::font_def_clone_count(),
            0,
            "unchanged install_course_fonts and 100 slide_font_named lookups must perform zero FontDefinitions clones"
        );

        // Removing course fonts resets to base and bumps epoch again.
        install_course_fonts(&ctx, &empty_course, &StaticFontMedia);
        assert_eq!(font_epoch(&ctx), after_custom + 1);
    }

    #[test]
    fn m100_51_loaded_preview_uses_nearest_course_weight_without_io() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct CountingProvider {
            loads: Arc<AtomicUsize>,
        }
        impl SystemFontProvider for CountingProvider {
            fn load_face(&self, _: &str, _: FontStyle) -> Option<(FontStyle, SystemFontData)> {
                self.loads.fetch_add(1, Ordering::SeqCst);
                None
            }
            fn load_face_weighted(
                &self,
                _: &str,
                _: u16,
                _: bool,
            ) -> Option<(u16, bool, SystemFontData)> {
                self.loads.fetch_add(1, Ordering::SeqCst);
                None
            }
            fn weights(&self, family: &str, italic: bool) -> Vec<u16> {
                if !italic && family.eq_ignore_ascii_case("UnloadedSystemFont") {
                    vec![400, 700]
                } else {
                    Vec::new()
                }
            }
        }

        let ctx = egui::Context::default();
        install_fonts(&ctx);
        let loads = Arc::new(AtomicUsize::new(0));
        set_system_font_provider(
            &ctx,
            Some(Arc::new(CountingProvider {
                loads: Arc::clone(&loads),
            })),
        );

        let course = Course::from_json(
            r#"{"schema_version":1,"id":"bd","title":"BD","slide_size":{"w":1280,"h":720},
              "fonts":[{"family":"BrandDisplay","style":"bold","weight":700,"src":"fonts/heavy.ttf"}],
              "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"S","objects":[]}]}]}"#,
        )
        .expect("course parses");
        install_course_fonts(&ctx, &course, &WeightedMedia);
        ctx.run_ui(egui::RawInput::default(), |_ui| {})
            .drop_without_applying_deltas();

        let expected = Some(FontId::new(
            14.0,
            course_weight_family("BrandDisplay", 700, false),
        ));
        assert_eq!(
            slide_font_weighted_loaded(&ctx, Some("BrandDisplay"), 400, false, 14.0),
            expected,
            "single-weight course font without a 400 face must still preview in its nearest course face"
        );
        // Out-of-range weights clamp cleanly to 100..=900 and resolve to the nearest course face.
        assert_eq!(
            slide_font_weighted_loaded(&ctx, Some("BrandDisplay"), 0, false, 14.0),
            expected
        );
        assert_eq!(
            slide_font_weighted_loaded(&ctx, Some("BrandDisplay"), u16::MAX, false, 14.0),
            expected
        );
        // Hostile long family name caps cleanly without panicking.
        let long = "BrandDisplay".repeat(1_000);
        assert_eq!(
            slide_font_weighted_loaded(&ctx, Some(&long), 400, false, 14.0),
            None
        );
        // Unloaded system font returns None and performs zero provider load calls.
        assert_eq!(
            slide_font_weighted_loaded(&ctx, Some("UnloadedSystemFont"), 400, false, 14.0),
            None
        );
        assert_eq!(loads.load(Ordering::SeqCst), 0);
    }
}

#[cfg(test)]
mod open_sans_compose_tests {
    use super::*;

    /// Offscreen renders and publish thumbnails compose before they install fonts: the
    /// compose call itself must record whether the course holds real Open Sans.
    #[test]
    fn composing_a_course_records_its_open_sans_faces() {
        let with = Course::from_json(
            r#"{"schema_version":1,"id":"o","title":"O","slide_size":{"w":1280,"h":720},
              "fonts":[{"family":"Open Sans","style":"regular","src":"fonts/os.ttf"}],
              "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"S","objects":[]}]}]}"#,
        )
        .expect("course parses");
        let without = Course::from_json(
            r#"{"schema_version":1,"id":"p","title":"P","slide_size":{"w":1280,"h":720},
              "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"S","objects":[]}]}]}"#,
        )
        .expect("course parses");
        let slide = |c: &Course| c.slides().next().cloned().expect("a slide");
        let _ = crate::compose::compose_authoring(&without, &slide(&without), None);
        assert!(is_legacy_default_font("Open Sans"));
        let _ = crate::compose::compose_authoring(&with, &slide(&with), None);
        assert!(!is_legacy_default_font("Open Sans"));
        let _ = crate::compose::compose_authoring(&without, &slide(&without), None);
        assert!(is_legacy_default_font("Open Sans"));
    }

    #[test]
    fn m111_s7c_without_strong_arab_pair_kern_hostile_inputs() {
        assert!(without_strong_arab_pair_kern(&[]).is_empty());
        let short = b"OTTO\x00\x01";
        assert_eq!(without_strong_arab_pair_kern(short), short);
        let junk = vec![0xFFu8; 64];
        assert_eq!(without_strong_arab_pair_kern(&junk), junk);
        #[cfg(all(feature = "ui-fonts", not(target_arch = "wasm32")))]
        {
            let patched = without_strong_arab_pair_kern(GOOGLE_SANS);
            assert_eq!(patched.len(), GOOGLE_SANS.len());
            assert_ne!(patched, GOOGLE_SANS);
            assert_eq!(without_strong_arab_pair_kern(&patched), patched);
        }
    }
}

#[cfg(test)]
mod hunt0210_c_tests {
    use super::*;

    fn hostile_arab_kern_font(feature_index_count: u16, lookup_count: u16) -> Vec<u8> {
        let sl_len = 8usize + 4 + 6 + 2 * usize::from(feature_index_count);
        let fl_off = 10 + sl_len;
        let ll_off = fl_off + 12;
        let mut gpos = vec![0u8; ll_off + 2];
        gpos[0..2].copy_from_slice(&1u16.to_be_bytes());
        gpos[2..4].copy_from_slice(&0u16.to_be_bytes());
        gpos[4..6].copy_from_slice(&10u16.to_be_bytes());
        gpos[6..8].copy_from_slice(&(fl_off as u16).to_be_bytes());
        gpos[8..10].copy_from_slice(&(ll_off as u16).to_be_bytes());
        // ScriptList: 1 script, "arab" -> ScriptTable at 8.
        gpos[10..12].copy_from_slice(&1u16.to_be_bytes());
        gpos[12..16].copy_from_slice(b"arab");
        gpos[16..18].copy_from_slice(&8u16.to_be_bytes());
        let st = 10 + 8;
        gpos[st..st + 2].copy_from_slice(&4u16.to_be_bytes());
        gpos[st + 2..st + 4].copy_from_slice(&0u16.to_be_bytes());
        let ls = st + 4;
        gpos[ls..ls + 2].copy_from_slice(&0u16.to_be_bytes());
        gpos[ls + 2..ls + 4].copy_from_slice(&0xFFFFu16.to_be_bytes());
        gpos[ls + 4..ls + 6].copy_from_slice(&feature_index_count.to_be_bytes());
        // FeatureList: 1 feature "kern" -> FeatureTable at 8 with lookupCount, no indices.
        gpos[fl_off..fl_off + 2].copy_from_slice(&1u16.to_be_bytes());
        gpos[fl_off + 2..fl_off + 6].copy_from_slice(b"kern");
        gpos[fl_off + 6..fl_off + 8].copy_from_slice(&8u16.to_be_bytes());
        gpos[fl_off + 8..fl_off + 10].copy_from_slice(&0u16.to_be_bytes());
        gpos[fl_off + 10..fl_off + 12].copy_from_slice(&lookup_count.to_be_bytes());
        let mut font = vec![0u8; 28];
        font[0..4].copy_from_slice(b"\x00\x01\x00\x00");
        font[4..6].copy_from_slice(&1u16.to_be_bytes());
        font[12..16].copy_from_slice(b"GPOS");
        font[20..24].copy_from_slice(&28u32.to_be_bytes());
        font[24..28].copy_from_slice(&(gpos.len() as u32).to_be_bytes());
        font.extend_from_slice(&gpos);
        font
    }

    #[test]
    fn hunt0210_c_hostile_gpos_kern_loop_is_quadratic() {
        let font = hostile_arab_kern_font(4000, 65535);
        let start = std::time::Instant::now();
        let out = without_strong_arab_pair_kern(&font);
        let elapsed = start.elapsed();
        assert_eq!(out, font, "hostile font has no real pair to patch");
        assert!(
            elapsed < std::time::Duration::from_millis(200),
            "hostile GPOS with empty feature table took {elapsed:?}; feature indices x lookup count loop is unbounded"
        );
    }

    #[test]
    fn m111_f2_gpos_kern_duplicates_and_full_array_bounded() {
        // Build a GPOS where 2000 feature indices all reference feature 0 ("kern"),
        // which carries 2000 real lookup index entries all referencing lookup 0.
        // Without deduplication this pushes 4,000,000 entries and loops 4M times.
        let feat_idx_count: u16 = 2000;
        let lookup_idx_count: u16 = 2000;
        let sl_len = 8 + 4 + 6 + 2 * usize::from(feat_idx_count);
        let fl_off = 10 + sl_len;
        let fl_len = 2 + 6 + 4 + 2 * usize::from(lookup_idx_count);
        let ll_off = fl_off + fl_len;
        let lk_off = 4; // relative to ll
        let ll_len = 4 + 6 + 2; // 1 lookup entry, type 2, 1 subtable ref
        let mut gpos = vec![0u8; ll_off + ll_len];
        gpos[0..2].copy_from_slice(&1u16.to_be_bytes());
        gpos[4..6].copy_from_slice(&10u16.to_be_bytes());
        gpos[6..8].copy_from_slice(&(fl_off as u16).to_be_bytes());
        gpos[8..10].copy_from_slice(&(ll_off as u16).to_be_bytes());
        // ScriptList: arab -> ScriptTable at 8 -> DefaultLangSys at 4.
        gpos[10..12].copy_from_slice(&1u16.to_be_bytes());
        gpos[12..16].copy_from_slice(b"arab");
        gpos[16..18].copy_from_slice(&8u16.to_be_bytes());
        let st = 18;
        gpos[st..st + 2].copy_from_slice(&4u16.to_be_bytes());
        let ls = st + 4;
        gpos[ls + 2..ls + 4].copy_from_slice(&0xFFFFu16.to_be_bytes());
        gpos[ls + 4..ls + 6].copy_from_slice(&feat_idx_count.to_be_bytes());
        // FeatureList: 1 feature "kern" with lookup_idx_count real zeros.
        gpos[fl_off..fl_off + 2].copy_from_slice(&1u16.to_be_bytes());
        gpos[fl_off + 2..fl_off + 6].copy_from_slice(b"kern");
        gpos[fl_off + 6..fl_off + 8].copy_from_slice(&8u16.to_be_bytes());
        gpos[fl_off + 10..fl_off + 12].copy_from_slice(&lookup_idx_count.to_be_bytes());
        // LookupList: 1 lookup of type 2 pointing past end.
        gpos[ll_off..ll_off + 2].copy_from_slice(&1u16.to_be_bytes());
        gpos[ll_off + 2..ll_off + 4].copy_from_slice(&(lk_off as u16).to_be_bytes());
        gpos[ll_off + lk_off..ll_off + lk_off + 2].copy_from_slice(&2u16.to_be_bytes());
        gpos[ll_off + lk_off + 4..ll_off + lk_off + 6].copy_from_slice(&1u16.to_be_bytes());
        gpos[ll_off + lk_off + 6..ll_off + lk_off + 8].copy_from_slice(&100u16.to_be_bytes());

        let mut font = vec![0u8; 28];
        font[0..4].copy_from_slice(b"\x00\x01\x00\x00");
        font[4..6].copy_from_slice(&1u16.to_be_bytes());
        font[12..16].copy_from_slice(b"GPOS");
        font[20..24].copy_from_slice(&28u32.to_be_bytes());
        font[24..28].copy_from_slice(&(gpos.len() as u32).to_be_bytes());
        font.extend_from_slice(&gpos);

        let start = std::time::Instant::now();
        let out = without_strong_arab_pair_kern(&font);
        let elapsed = start.elapsed();
        assert_eq!(out, font);
        assert!(
            elapsed < std::time::Duration::from_millis(200),
            "duplicate-heavy GPOS took {elapsed:?}"
        );
    }
}
