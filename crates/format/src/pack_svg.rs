//! Static safety checks for `.svg`, `.svgz`, and XML/SVG-sniffed media inside `.cctheme`
//! theme packs (`docs/spec/theme-pack.md`). Refuses anything that can execute scripts or
//! fetch external resources; never rewrites media.

use std::collections::BTreeSet;
use std::io::{Cursor, Read as _};

use coursecraft_course::{Issue, Severity};
use quick_xml::XmlVersion;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::reader::Reader;

/// Maximum uncompressed size allowed when expanding a `.svgz` media entry (5 MiB).
pub(crate) const MAX_PACK_SVGZ_BYTES: usize = 5 * 1024 * 1024;
/// Maximum XML events scanned in one SVG before refusing it as pathological.
const MAX_SVG_EVENTS: usize = 500_000;

/// Inspect every `.svg`, `.svgz`, or SVG-sniffed entry in `media` and append `Severity::Error`
/// issues for scripts, event handlers, `<foreignObject>`, custom XML entities, external URLs,
/// or unreadable/oversized `.svgz` payloads.
pub(crate) fn check_pack_svg_media(media: &[(String, Vec<u8>)], out: &mut Vec<Issue>) {
    for (name, bytes) in media {
        check_pack_svg_entry(name, bytes, out);
    }
}

/// Inspect one media entry `(name, bytes)` using the same SVG safety rules as
/// [`crate::check_theme_pack`], appending any `Severity::Error` issues to `out`.
pub fn check_pack_svg_entry(name: &str, bytes: &[u8], out: &mut Vec<Issue>) {
    let is_svg_ext = ends_with_ascii_ci(name, ".svg");
    let is_svgz_ext = ends_with_ascii_ci(name, ".svgz");
    let path = format!("/media/{name}");

    if is_svgz_ext || (is_svg_ext && is_gzip(bytes)) {
        match decompress_gzip_bounded(bytes, MAX_PACK_SVGZ_BYTES) {
            Ok(xml) => check_svg_xml(&path, &xml, out),
            Err(msg) => push_error(out, &path, msg),
        }
        return;
    }
    if is_svg_ext {
        check_svg_xml(&path, bytes, out);
        return;
    }
    // Sniff non-SVG-extension entries in case an SVG was renamed.
    if is_gzip(bytes) {
        match decompress_gzip_bounded(bytes, MAX_PACK_SVGZ_BYTES) {
            Ok(xml) if looks_like_svg(&xml) => check_svg_xml(&path, &xml, out),
            Ok(_) => {}
            // What cannot be unpacked cannot be checked.
            Err(_) => push_error(
                out,
                &path,
                "compressed file cannot be checked: it is damaged or too large",
            ),
        }
    } else if looks_like_svg(bytes) {
        check_svg_xml(&path, bytes, out);
    }
}

/// Whether one media entry passes the theme pack SVG safety check.
#[must_use]
pub fn is_safe_pack_svg_entry(name: &str, bytes: &[u8]) -> bool {
    let mut issues = Vec::new();
    check_pack_svg_entry(name, bytes, &mut issues);
    issues.is_empty()
}

fn push_error(out: &mut Vec<Issue>, path: &str, message: impl Into<String>) {
    out.push(Issue {
        severity: Severity::Error,
        path: path.to_owned(),
        message: message.into(),
        font: None,
        objects: Vec::new(),
    });
}

fn ends_with_ascii_ci(name: &str, suffix: &str) -> bool {
    name.len()
        .checked_sub(suffix.len())
        .and_then(|start| name.get(start..))
        .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
}

fn is_gzip(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b
}

/// Whether `bytes` is markup that holds an `<svg` tag anywhere, however far in.
fn looks_like_svg(bytes: &[u8]) -> bool {
    // UTF-16 markup is found too, and then refused for not being UTF-8.
    if matches!(bytes.get(..2), Some([0xff, 0xfe] | [0xfe, 0xff])) {
        let narrow: Vec<u8> = bytes.iter().skip(2).copied().filter(|&b| b != 0).collect();
        return is_svg_markup(&narrow);
    }
    is_svg_markup(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
}

fn is_svg_markup(bytes: &[u8]) -> bool {
    let first = bytes.iter().find(|b| !b.is_ascii_whitespace());
    first == Some(&b'<') && contains_svg_tag(bytes)
}

fn contains_svg_tag(bytes: &[u8]) -> bool {
    bytes.windows(5).any(|w| {
        matches!(w, [b'<' | b':', s, v, g, end]
            if s.eq_ignore_ascii_case(&b's')
                && v.eq_ignore_ascii_case(&b'v')
                && g.eq_ignore_ascii_case(&b'g')
                && (end.is_ascii_whitespace() || matches!(*end, b'>' | b'/' | b':')))
    })
}

struct GzipFrame<'a> {
    deflate: &'a [u8],
    crc32: [u8; 4],
    isize_le: [u8; 4],
}

/// Decompress a single-member gzip stream (`.svgz`) using `zip`'s deflate reader with a
/// hard uncompressed byte limit so gzip bombs cannot exhaust memory.
fn decompress_gzip_bounded(bytes: &[u8], limit: usize) -> Result<Vec<u8>, &'static str> {
    let frame = parse_gzip_frame(bytes)?;
    let comp_len = u32::try_from(frame.deflate.len()).map_err(|_| "compressed SVG is too large")?;
    let zip_bytes = wrap_deflate_as_zip(frame.deflate, frame.crc32, comp_len, frame.isize_le);
    let mut archive =
        zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(|_| "invalid compressed SVG")?;
    let entry = archive.by_index(0).map_err(|_| "invalid compressed SVG")?;
    let mut out = Vec::new();
    let max_read = u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
    entry
        .take(max_read)
        .read_to_end(&mut out)
        .map_err(|_| "invalid or damaged compressed SVG")?;
    if out.len() > limit {
        return Err("compressed SVG exceeds the 5 MiB uncompressed size limit");
    }
    let expected_isize = u32::from_le_bytes(frame.isize_le);
    let actual_isize = u32::try_from(out.len()).unwrap_or(u32::MAX);
    if actual_isize != expected_isize {
        return Err("invalid or truncated compressed SVG");
    }
    Ok(out)
}

fn parse_gzip_frame(bytes: &[u8]) -> Result<GzipFrame<'_>, &'static str> {
    if bytes.len() < 18 || bytes[0] != 0x1f || bytes[1] != 0x8b || bytes[2] != 0x08 {
        return Err("invalid gzip header in compressed SVG");
    }
    let flg = bytes[3];
    if flg & 0xe0 != 0 {
        return Err("unsupported gzip flags in compressed SVG");
    }
    let mut pos: usize = 10;
    let body_end = bytes.len() - 8;
    if flg & 0x04 != 0 {
        let len_bytes = bytes
            .get(pos..pos.saturating_add(2))
            .ok_or("truncated gzip extra field")?;
        let xlen = usize::from(u16::from_le_bytes([len_bytes[0], len_bytes[1]]));
        pos = pos.saturating_add(2).saturating_add(xlen);
    }
    if flg & 0x08 != 0 {
        pos = skip_nul_terminated(bytes, pos, body_end)?;
    }
    if flg & 0x10 != 0 {
        pos = skip_nul_terminated(bytes, pos, body_end)?;
    }
    if flg & 0x02 != 0 {
        pos = pos.saturating_add(2);
    }
    if pos > body_end {
        return Err("truncated gzip header in compressed SVG");
    }
    let crc = bytes
        .get(body_end..body_end + 4)
        .ok_or("truncated gzip trailer")?;
    let isize_bytes = bytes
        .get(body_end + 4..bytes.len())
        .ok_or("truncated gzip trailer")?;
    Ok(GzipFrame {
        deflate: &bytes[pos..body_end],
        crc32: [crc[0], crc[1], crc[2], crc[3]],
        isize_le: [
            isize_bytes[0],
            isize_bytes[1],
            isize_bytes[2],
            isize_bytes[3],
        ],
    })
}

fn skip_nul_terminated(bytes: &[u8], pos: usize, limit: usize) -> Result<usize, &'static str> {
    let slice = bytes.get(pos..limit).ok_or("truncated gzip header")?;
    let rel = slice
        .iter()
        .position(|&b| b == 0)
        .ok_or("unterminated gzip header field")?;
    Ok(pos.saturating_add(rel).saturating_add(1))
}

/// Wrap a raw deflate stream with its CRC32 and ISIZE into a minimal single-entry ZIP in memory.
fn wrap_deflate_as_zip(
    deflate: &[u8],
    crc32: [u8; 4],
    comp_len: u32,
    isize_le: [u8; 4],
) -> Vec<u8> {
    let comp = comp_len.to_le_bytes();
    let cd_offset = 31u32.saturating_add(comp_len).to_le_bytes();
    let mut buf = Vec::with_capacity(deflate.len().saturating_add(100));
    // Local file header (30 bytes) + 1-byte name "s".
    buf.extend_from_slice(&[
        0x50, 0x4b, 0x03, 0x04, // signature
        0x14, 0x00, // version needed 2.0
        0x00, 0x00, // flags
        0x08, 0x00, // method = deflate
        0x00, 0x00, 0x00, 0x00, // mod time/date
    ]);
    buf.extend_from_slice(&crc32);
    buf.extend_from_slice(&comp);
    buf.extend_from_slice(&isize_le);
    buf.extend_from_slice(&[0x01, 0x00, 0x00, 0x00, b's']);
    buf.extend_from_slice(deflate);
    // Central directory header (46 bytes) + 1-byte name "s".
    buf.extend_from_slice(&[
        0x50, 0x4b, 0x01, 0x02, // signature
        0x14, 0x00, 0x14, 0x00, // versions
        0x00, 0x00, // flags
        0x08, 0x00, // method = deflate
        0x00, 0x00, 0x00, 0x00, // mod time/date
    ]);
    buf.extend_from_slice(&crc32);
    buf.extend_from_slice(&comp);
    buf.extend_from_slice(&isize_le);
    buf.extend_from_slice(&[
        0x01, 0x00, 0x00, 0x00, 0x00, 0x00, // name/extra/comment lens
        0x00, 0x00, 0x00, 0x00, // disk, internal attrs
        0x00, 0x00, 0x00, 0x00, // external attrs
        0x00, 0x00, 0x00, 0x00, // local header offset = 0
        b's',
    ]);
    // End of central directory (22 bytes).
    buf.extend_from_slice(&[
        0x50, 0x4b, 0x05, 0x06, // signature
        0x00, 0x00, 0x00, 0x00, // disk numbers
        0x01, 0x00, 0x01, 0x00, // entry counts = 1
        47, 0x00, 0x00, 0x00, // central directory size = 47
    ]);
    buf.extend_from_slice(&cd_offset);
    buf.extend_from_slice(&[0x00, 0x00]); // comment len = 0
    buf
}

/// Parse UTF-8 SVG XML with `quick-xml` and record any active or external-fetching hazards.
fn check_svg_xml(path: &str, bytes: &[u8], out: &mut Vec<Issue>) {
    let Ok(raw) = std::str::from_utf8(bytes) else {
        push_error(out, path, "SVG must be valid UTF-8 XML");
        return;
    };
    let xml = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut reader = Reader::from_str(xml);
    reader.config_mut().check_end_names = true;

    let mut problems: BTreeSet<&'static str> = BTreeSet::new();
    let mut style_depth: usize = 0;
    let mut style_buf = String::new();
    let mut events: usize = 0;

    loop {
        events = events.saturating_add(1);
        if events > MAX_SVG_EVENTS {
            problems.insert("SVG has too many XML nodes");
            break;
        }
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                check_element(&reader, &e, &mut problems);
                if local_name(e.name().as_ref()).eq_ignore_ascii_case("style") {
                    if style_depth == 0 {
                        style_buf.clear();
                    }
                    style_depth = style_depth.saturating_add(1);
                }
            }
            Ok(Event::Empty(e)) => {
                check_element(&reader, &e, &mut problems);
            }
            Ok(Event::End(e)) => {
                if local_name(e.name().as_ref()).eq_ignore_ascii_case("style") && style_depth > 0 {
                    style_depth -= 1;
                    if style_depth == 0 {
                        check_css(&style_buf, &mut problems);
                        style_buf.clear();
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if style_depth > 0 {
                    match t.decode() {
                        Ok(text) => style_buf.push_str(&text),
                        Err(_) => {
                            problems.insert("SVG contains unreadable text");
                        }
                    }
                }
            }
            Ok(Event::CData(c)) => {
                if style_depth > 0 {
                    match std::str::from_utf8(c.as_ref()) {
                        Ok(text) => style_buf.push_str(text),
                        Err(_) => {
                            problems.insert("SVG contains invalid UTF-8 in CDATA");
                        }
                    }
                }
            }
            Ok(Event::GeneralRef(r)) => match resolve_xml_ref(&r) {
                Ok(ch) => {
                    if style_depth > 0 {
                        style_buf.push_str(&ch);
                    }
                }
                Err(msg) => {
                    problems.insert(msg);
                }
            },
            Ok(Event::DocType(d)) => {
                if let Ok(text) = std::str::from_utf8(d.as_ref()) {
                    check_doctype(text, &mut problems);
                } else {
                    problems.insert("SVG DOCTYPE is not valid UTF-8");
                }
            }
            Ok(Event::PI(pi)) => {
                check_pi(pi.as_ref(), &mut problems);
            }
            Ok(Event::Decl(_) | Event::Comment(_)) => {}
            Ok(Event::Eof) => break,
            Err(_) => {
                problems.insert("SVG XML is malformed");
                break;
            }
        }
    }
    for message in problems {
        push_error(out, path, message);
    }
}

fn local_name(raw: &[u8]) -> &str {
    let s = std::str::from_utf8(raw).unwrap_or_default();
    s.rsplit(':').next().unwrap_or(s)
}

fn resolve_xml_ref(reference: &BytesRef<'_>) -> Result<String, &'static str> {
    if let Some(c) = reference
        .resolve_char_ref()
        .map_err(|_| "SVG contains an invalid character reference")?
    {
        return Ok(c.to_string());
    }
    let name = reference
        .decode()
        .map_err(|_| "SVG contains an unreadable entity reference")?;
    match name.as_ref() {
        "lt" => Ok("<".to_owned()),
        "gt" => Ok(">".to_owned()),
        "amp" => Ok("&".to_owned()),
        "apos" => Ok("'".to_owned()),
        "quot" => Ok("\"".to_owned()),
        _ => Err("SVG cannot use custom XML entities"),
    }
}

/// Allow plain DOCTYPE declarations (such as SVG 1.1 PUBLIC/SYSTEM strings emitted by
/// drawing programs), while refusing internal DTD subsets (`<!ENTITY`, `<!ELEMENT`, etc.).
fn check_doctype(text: &str, problems: &mut BTreeSet<&'static str>) {
    let lower = text.to_ascii_lowercase();
    if lower.contains("<!entity")
        || lower.contains("<!element")
        || lower.contains("<!attlist")
        || lower.contains("<!notation")
        || lower.contains('[')
    {
        problems.insert("SVG cannot declare XML entities or internal DTD subsets");
    }
}

fn check_pi(raw: &[u8], problems: &mut BTreeSet<&'static str>) {
    let Ok(text) = std::str::from_utf8(raw) else {
        problems.insert("SVG processing instruction is not valid UTF-8");
        return;
    };
    let lower = text.trim_start().to_ascii_lowercase();
    if lower.starts_with("xml-stylesheet")
        || lower.contains("http://")
        || lower.contains("https://")
        || lower.contains("javascript:")
        || lower.contains("data:")
    {
        problems.insert("SVG cannot use xml-stylesheet or external processing instructions");
    }
}

fn is_forbidden_element(tag: &str) -> bool {
    matches!(
        tag,
        "script"
            | "foreignobject"
            | "iframe"
            | "embed"
            | "object"
            | "applet"
            | "frame"
            | "frameset"
            | "meta"
            | "link"
            | "base"
            | "handler"
            | "listener"
    )
}

fn is_event_attr(local_lower: &str) -> bool {
    local_lower.len() > 2
        && local_lower.starts_with("on")
        && local_lower.as_bytes()[2].is_ascii_alphabetic()
}

fn is_url_attr(local_lower: &str) -> bool {
    matches!(
        local_lower,
        "href"
            | "src"
            | "action"
            | "formaction"
            | "poster"
            | "data"
            | "codebase"
            | "background"
            | "cite"
            | "longdesc"
            | "usemap"
            | "ping"
    )
}

fn is_css_url_attr(local_lower: &str) -> bool {
    matches!(
        local_lower,
        "style"
            | "fill"
            | "stroke"
            | "clip-path"
            | "mask"
            | "filter"
            | "marker"
            | "marker-start"
            | "marker-mid"
            | "marker-end"
            | "cursor"
            | "shape-inside"
            | "background-image"
    )
}

fn check_element(
    reader: &Reader<&[u8]>,
    e: &BytesStart<'_>,
    problems: &mut BTreeSet<&'static str>,
) {
    let tag = local_name(e.name().as_ref()).to_ascii_lowercase();
    if is_forbidden_element(&tag) {
        let msg = if tag == "foreignobject" {
            "SVG cannot hold <foreignObject>"
        } else {
            "SVG cannot hold <script> or embedded active elements"
        };
        problems.insert(msg);
    }
    let is_anim = matches!(
        tag.as_str(),
        "animate" | "set" | "animatetransform" | "animatemotion" | "animatecolor"
    );
    for attr in e.attributes() {
        let Ok(attr) = attr else {
            problems.insert("SVG contains a malformed attribute");
            return;
        };
        let Ok(raw_key) = std::str::from_utf8(attr.key.as_ref()) else {
            problems.insert("SVG attribute name is not valid UTF-8");
            continue;
        };
        // Namespace declarations (`xmlns`, `xmlns:*`) never fetch or run anything.
        if raw_key.eq_ignore_ascii_case("xmlns")
            || (raw_key.len() >= 6
                && raw_key
                    .get(..6)
                    .is_some_and(|p| p.eq_ignore_ascii_case("xmlns:")))
        {
            continue;
        }
        let key_local = local_name(attr.key.as_ref()).to_ascii_lowercase();
        // `xml:base` would turn a plain `#fragment` into a link elsewhere.
        if raw_key.eq_ignore_ascii_case("xml:base") {
            problems.insert("SVG cannot reference external URLs");
            continue;
        }
        if is_event_attr(&key_local) {
            problems.insert("SVG cannot hold event handler attributes");
            continue;
        }
        let Ok(val) = attr.decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder())
        else {
            problems.insert("SVG attribute uses an invalid or custom XML entity");
            continue;
        };
        let animated = is_anim && matches!(key_local.as_str(), "to" | "from" | "by" | "values");
        if is_url_attr(&key_local) {
            check_svg_url(&val, problems);
        } else if animated || is_css_url_attr(&key_local) {
            check_css(&val, problems);
        } else {
            // Any other attribute may still be read as a style by a viewer.
            check_css_fetches(&val, problems);
        }
        if is_anim {
            check_animation_attr(&key_local, &val, problems);
        }
    }
}

fn check_animation_attr(key_local: &str, val: &str, problems: &mut BTreeSet<&'static str>) {
    if key_local == "attributename" {
        let target = local_name(val.trim().as_bytes()).to_ascii_lowercase();
        if is_url_attr(&target) || target == "style" || is_event_attr(&target) {
            problems.insert("SVG animation cannot target URL, style, or event attributes");
        }
    } else if matches!(key_local, "to" | "from" | "by" | "values") {
        for part in val.split(';') {
            let compact = compact_lower(part);
            if compact.starts_with("javascript:")
                || compact.starts_with("vbscript:")
                || compact.starts_with("http:")
                || compact.starts_with("https:")
                || compact.starts_with("//")
                || (compact.starts_with("data:") && !is_safe_data_uri(&compact))
            {
                problems.insert("SVG animation cannot hold script or external URL values");
            }
        }
    }
}

fn compact_lower(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_ascii_control() && !c.is_ascii_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn is_safe_data_uri(compact_lower: &str) -> bool {
    let Some(rest) = compact_lower.strip_prefix("data:") else {
        return false;
    };
    let mime = rest.split([',', ';']).next().unwrap_or_default();
    matches!(
        mime,
        "image/png"
            | "image/jpeg"
            | "image/jpg"
            | "image/gif"
            | "image/webp"
            | "image/bmp"
            | "image/avif"
            | "font/ttf"
            | "font/otf"
            | "font/woff"
            | "font/woff2"
            | "application/font-woff"
            | "application/font-woff2"
            | "application/x-font-ttf"
            | "application/x-font-otf"
            | "application/x-font-woff"
            | "application/vnd.ms-fontobject"
    )
}

fn check_svg_url(raw: &str, problems: &mut BTreeSet<&'static str>) {
    let trimmed = raw.trim_matches(|c: char| c.is_ascii_whitespace() || c.is_ascii_control());
    // Empty links (`<a href="">`) and internal fragment links (`#id`, `#`) never run or fetch.
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return;
    }
    let compact = compact_lower(trimmed);
    if compact.starts_with("javascript:") || compact.starts_with("vbscript:") {
        problems.insert("SVG cannot hold script URLs");
    } else if compact.starts_with("data:") {
        if !is_safe_data_uri(&compact) {
            problems.insert("SVG cannot hold executable or HTML data URLs");
        }
    } else {
        problems.insert("SVG cannot reference external URLs");
    }
}

/// Strip CSS `/* ... */` comments, leaving those inside quoted strings.
fn strip_css_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        if c == '\\' {
            out.push(c);
            out.extend(chars.next());
            continue;
        }
        if let Some(open) = quote {
            // A string cannot run past the end of its line.
            if c == open || c == '\n' {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == '/' && chars.next_if_eq(&'*').is_some() {
            let mut star = false;
            for inside in chars.by_ref() {
                if star && inside == '/' {
                    break;
                }
                star = inside == '*';
            }
            out.push(' ');
            continue;
        }
        out.push(c);
    }
    out
}

/// Decode CSS backslash escapes (`\hex` or `\char`), so an obfuscated `@import` or
/// `url(...)` cannot bypass inspection.
fn decode_css_escapes(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut hex = String::new();
        while hex.len() < 6 && chars.peek().is_some_and(char::is_ascii_hexdigit) {
            if let Some(h) = chars.next() {
                hex.push(h);
            }
        }
        if !hex.is_empty() {
            if chars.peek().is_some_and(char::is_ascii_whitespace) {
                let _ = chars.next();
            }
            if let Ok(code) = u32::from_str_radix(&hex, 16)
                && let Some(decoded) = char::from_u32(code)
            {
                out.push(decoded);
            }
        } else if let Some(next) = chars.next() {
            out.push(next);
        }
    }
    out
}

/// Whether `text` starts a CSS identifier at byte index `pos` (not continuing a longer
/// identifier such as `hero-image(` or `curl(`).
fn is_css_ident_start(text: &str, pos: usize) -> bool {
    text.as_bytes()
        .get(..pos)
        .and_then(|before| before.last())
        .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_' && *b != b'-')
}

fn contains_css_call(text: &str, function: &str) -> bool {
    let mut offset = 0;
    while let Some(rel) = text.get(offset..).and_then(|s| s.find(function)) {
        let pos = offset.saturating_add(rel);
        if is_css_ident_start(text, pos) {
            return true;
        }
        offset = pos.saturating_add(function.len());
    }
    false
}

/// Refuse anything in `raw`, read as CSS, that would load something: only a plain
/// `#fragment` or an allowed embedded picture or font may be named.
fn check_css_fetches(raw: &str, problems: &mut BTreeSet<&'static str>) {
    if !raw.contains(['(', '@', '\\']) {
        return;
    }
    // Read once without comments and once whole: an unquoted `url(a/*)` holds no
    // comment, and hiding behind one must not work either way.
    for text in [strip_css_comments(raw), raw.to_owned()] {
        let lower = decode_css_escapes(&text).to_ascii_lowercase();
        if lower.contains("@import") {
            problems.insert("SVG style cannot use @import");
        }
        if [
            "image-set(",
            "-webkit-image-set(",
            "image(",
            "src(",
            "cross-fade(",
            "-webkit-cross-fade(",
        ]
        .iter()
        .any(|function| contains_css_call(&lower, function))
        {
            problems.insert("SVG cannot reference external URLs");
        }
        let mut offset = 0;
        while let Some(rel) = lower.get(offset..).and_then(|s| s.find("url(")) {
            let pos = offset.saturating_add(rel);
            let after_pos = pos.saturating_add(4);
            if is_css_ident_start(&lower, pos)
                && let Some(after) = lower.get(after_pos..)
            {
                check_svg_url(extract_css_url_arg(after), problems);
            }
            offset = after_pos;
        }
    }
}

fn check_css(raw: &str, problems: &mut BTreeSet<&'static str>) {
    check_css_fetches(raw, problems);
    let lower = decode_css_escapes(&strip_css_comments(raw)).to_ascii_lowercase();
    if lower.contains("javascript:") || lower.contains("vbscript:") {
        problems.insert("SVG style cannot hold script URLs");
    }
    if lower.contains("expression(")
        || lower.contains("-moz-binding")
        || lower.contains("behavior:")
    {
        problems.insert("SVG style cannot use CSS expressions or external bindings");
    }
}

fn extract_css_url_arg(after_open: &str) -> &str {
    let trimmed = after_open.trim_start();
    if let Some(quote) = trimmed.chars().next().filter(|c| *c == '\'' || *c == '"') {
        let inner = &trimmed[1..];
        inner.split(quote).next().unwrap_or(inner)
    } else {
        trimmed.split(')').next().unwrap_or(trimmed).trim_end()
    }
}
