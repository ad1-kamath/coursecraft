//! Static SCO pages become native slides: text, pictures, audio and video. A page is read
//! once into [`Piece`]s, laid out over as many slides as its text needs, and turned into
//! slide JSON. A page that runs its own code is only classified here; `web.rs` plays it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use coursecraft_course::{ListKind, Size, is_valid_link_url};
use craft_html::{Lexer, Options, Tag, Token, declared_charset, unescape};
use craft_sniff::Family;
use serde_json::Value;

use crate::build::Ctx;
use crate::package::{Package, resolve};
use crate::slides::{self, audio_object, picture_object, video_object};

/// Tags nested deeper than this contribute their text only.
const MAX_DEPTH: usize = 256;
/// Pages kept parsed at once.
const CACHE_PAGES: usize = 4;
/// Parsing work allowed across the import, as a multiple of `Limits::max_html_bytes`: a page
/// read again after it left the cache is charged again.
const PARSE_WORK_FACTOR: u64 = 4;
/// Estimated characters per line at 960 px wide.
const CHARS_PER_LINE: f64 = 95.0;
/// Estimated height of one line, in pixels.
const LINE_HEIGHT: f64 = 33.0;
/// Estimated text height at which a slide is full, at 540 px high.
const FULL_HEIGHT: f64 = 440.0;
/// Most notes about dropped media for one page; the rest are counted.
const MAX_MEDIA_NOTES: usize = 5;
/// Longest heading shown as a slide title, in characters.
const MAX_HEADING_CHARS: usize = 160;

/// A reading of one HTML page.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Page {
    /// Plain content: text, pictures and media in page order.
    Static(Vec<Piece>),
    /// The page runs code or embeds something; the reason names what was found.
    Interactive(String),
}

/// Whether a media piece is a sound or a video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MediaKind {
    Audio,
    Video,
}

/// A stretch of text with one look.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct Run {
    pub(crate) text: String,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) underline: bool,
    /// An `https://` target; other links keep their text only.
    pub(crate) link: Option<String>,
}

/// One block of a page.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Piece {
    Heading {
        level: u8,
        runs: Vec<Run>,
    },
    Paragraph {
        runs: Vec<Run>,
        list: Option<ListKind>,
    },
    /// `src` is the reference as written in the page.
    Picture {
        src: String,
        alt: String,
    },
    Media {
        kind: MediaKind,
        src: String,
    },
}

/// What one slide of a page shows under its title.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Body {
    Text(Vec<Piece>),
    Picture { src: String, alt: String },
    Media { kind: MediaKind, src: String },
}

/// One slide of a page, before it becomes JSON.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SlidePlan {
    /// The slide's name: the item title, then "<title> (2)" and so on.
    pub(crate) title: String,
    /// The title text shown at the top: the page's first heading, numbered the same way.
    pub(crate) heading: String,
    /// The built-in text style of the heading: `h1`, `h2` or `h3`.
    pub(crate) heading_style: &'static str,
    pub(crate) body: Body,
}

// ---- decoding

/// Windows-1252 for 0x80..=0x9F; the five holes map to the control character itself.
const CP1252_C1: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{8D}', '\u{017D}', '\u{8F}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{9D}', '\u{017E}', '\u{0178}',
];

/// Page bytes as text: UTF-8 (a byte-order mark is dropped), UTF-16 by its byte-order mark,
/// else Windows-1252. Control characters other than tab, newline and carriage return are
/// removed.
///
/// No other charset decoder is in the workspace, so a page that declares another set is read
/// as Windows-1252 too; [`unsupported_charset`] names it for a note.
pub(crate) fn decode(bytes: &[u8]) -> String {
    let text = decode_raw(bytes);
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
    {
        text.chars()
            .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
            .collect()
    } else {
        text
    }
}

fn decode_raw(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], le: bool| {
        let (pairs, _) = rest.as_chunks::<2>();
        let units: Vec<u16> = pairs
            .iter()
            .map(|c| {
                if le {
                    u16::from_le_bytes(*c)
                } else {
                    u16::from_be_bytes(*c)
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, false);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_owned();
    }
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => CP1252_C1[usize::from(b - 0x80)],
            _ => char::from(b),
        })
        .collect()
}

/// The charset a page declares when it is not one this import reads (UTF-8, Windows-1252,
/// ISO 8859-1, US-ASCII); a page with a byte-order mark declares nothing here.
pub(crate) fn unsupported_charset(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return None;
    }
    let declared = declared_charset(bytes)?;
    let label = declared.trim().to_ascii_lowercase();
    const SUPPORTED: [&str; 9] = [
        "utf-8",
        "utf8",
        "windows-1252",
        "cp1252",
        "iso-8859-1",
        "latin1",
        "us-ascii",
        "ascii",
        "iso8859-1",
    ];
    (!SUPPORTED.contains(&label.as_str())).then_some(declared)
}

// ---- reading

/// Words in a script's name or text that mark SCORM plumbing, not page behaviour.
const PLUMBING: [&str; 10] = [
    "lmsinitialize",
    "lmsfinish",
    "lmscommit",
    "lmsgetvalue",
    "lmssetvalue",
    "api_1484_11",
    "apiwrapper",
    "scormfunctions",
    "pipwerks",
    "scorm",
];

fn is_plumbing(src: Option<&str>, text: &str) -> bool {
    let name = src
        .map(|s| {
            let s = s.split(['?', '#']).next().unwrap_or("");
            s.rsplit('/').next().unwrap_or("").to_ascii_lowercase()
        })
        .unwrap_or_default();
    let text = text.to_ascii_lowercase();
    PLUMBING
        .iter()
        .any(|w| name.contains(w) || text.contains(w))
}

/// Elements that make a page interactive, by name.
const INTERACTIVE: [&str; 11] = [
    "iframe", "frame", "frameset", "object", "embed", "canvas", "form", "input", "select",
    "textarea", "button",
];

const VOID: [&str; 16] = [
    "br", "hr", "img", "input", "meta", "link", "source", "area", "base", "col", "embed", "param",
    "track", "wbr", "frame", "keygen",
];

const BLOCKS: [&str; 33] = [
    "p",
    "div",
    "section",
    "article",
    "header",
    "footer",
    "nav",
    "aside",
    "main",
    "blockquote",
    "pre",
    "address",
    "dl",
    "dt",
    "dd",
    "figure",
    "figcaption",
    "tr",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "ul",
    "ol",
    "li",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "caption",
    "center",
];

/// Read one page. Never fails: hostile markup gives text or nothing.
pub(crate) fn read_page(bytes: &[u8]) -> Page {
    let text = decode(bytes);
    let opts = Options {
        drop: &["style", "noscript", "template", "title"],
        ..Options::default()
    };
    let mut lexer = Lexer::with(&text, opts);
    let mut reader = Reader::default();
    while let Some(token) = lexer.next() {
        match token {
            Token::Text(t) => reader.text(&unescape(t)),
            Token::End(name) => reader.end(&name),
            Token::Start(tag) => {
                if let Some(attr) = tag
                    .attrs
                    .iter()
                    .map(|(n, _)| *n)
                    .find(|n| n.len() > 2 && n.as_bytes()[..2].eq_ignore_ascii_case(b"on"))
                {
                    return Page::Interactive(format!(
                        "it has the event attribute {}",
                        shorten(&attr.to_ascii_lowercase(), 40)
                    ));
                }
                if INTERACTIVE.contains(&tag.name.as_str()) {
                    return Page::Interactive(format!("it has a <{}> element", tag.name));
                }
                if tag.name == "script" {
                    let body = if tag.self_close {
                        ""
                    } else {
                        lexer.raw_content("script")
                    };
                    if !is_plumbing(tag.raw_attr("src"), body) {
                        return Page::Interactive("it runs its own script".to_owned());
                    }
                    continue;
                }
                reader.start(&tag);
            }
        }
    }
    Page::Static(reader.finish())
}

/// What an open element does while it is open.
#[derive(Default)]
struct Frame {
    name: String,
    /// Opened past [`MAX_DEPTH`]: no effect at all.
    ignored: bool,
    bold: bool,
    italic: bool,
    underline: bool,
    link: bool,
    list: bool,
    media: bool,
    heading: bool,
}

#[derive(Default)]
struct Reader {
    pieces: Vec<Piece>,
    runs: Vec<Run>,
    frames: Vec<Frame>,
    /// Open frames by name, so a stray end tag costs nothing.
    open: HashMap<String, usize>,
    bold: u32,
    italic: u32,
    underline: u32,
    links: Vec<Option<String>>,
    /// `true` for an ordered list.
    lists: Vec<bool>,
    headings: Vec<u8>,
    item: Option<ListKind>,
    /// Inside audio or video: fallback content is skipped.
    skip: u32,
    media: Option<(MediaKind, Option<String>)>,
}

fn heading_level(name: &str) -> Option<u8> {
    let rest = name.strip_prefix('h')?;
    match rest.as_bytes() {
        [d @ b'1'..=b'6'] => Some(d - b'0'),
        _ => None,
    }
}

impl Reader {
    fn start(&mut self, tag: &Tag<'_>) {
        let name = tag.name.as_str();
        if self.skip > 0 && name != "source" {
            if !VOID.contains(&name) && !tag.self_close {
                self.push_frame(Frame {
                    name: name.to_owned(),
                    ignored: true,
                    ..Frame::default()
                });
            }
            return;
        }
        match name {
            "br" | "hr" => self.flush(),
            "img" => {
                self.flush();
                if let Some(src) = tag
                    .attr("src")
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                {
                    let alt = tag.attr("alt").unwrap_or_default().trim().to_owned();
                    self.pieces.push(Piece::Picture { src, alt });
                }
            }
            "source" => {
                if let Some((_, src @ None)) = self.media.as_mut() {
                    *src = tag
                        .attr("src")
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty());
                }
            }
            "td" | "th" => {
                if !self.runs.is_empty() {
                    self.push_text("\t");
                }
                self.open_frame(tag, Frame::default());
            }
            _ => self.open_frame(tag, Frame::default()),
        }
    }

    fn open_frame(&mut self, tag: &Tag<'_>, mut frame: Frame) {
        let name = tag.name.as_str();
        let void = VOID.contains(&name);
        if void {
            return;
        }
        let media = match name {
            "video" => Some(MediaKind::Video),
            "audio" => Some(MediaKind::Audio),
            _ => None,
        };
        let src = tag
            .attr("src")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        if tag.self_close {
            // `<video src=x/>` has no end tag to wait for.
            if let (Some(kind), Some(src)) = (media, src) {
                self.flush();
                self.pieces.push(Piece::Media { kind, src });
            }
            return;
        }
        frame.name = name.to_owned();
        if self.frames.len() >= MAX_DEPTH {
            frame.ignored = true;
            self.push_frame(frame);
            return;
        }
        if BLOCKS.contains(&name) {
            self.flush();
        }
        match name {
            "b" | "strong" => {
                self.bold += 1;
                frame.bold = true;
            }
            "i" | "em" => {
                self.italic += 1;
                frame.italic = true;
            }
            "u" => {
                self.underline += 1;
                frame.underline = true;
            }
            "a" => {
                let target = tag.attr("href").map(|h| h.trim().to_owned()).filter(|h| {
                    h.as_bytes()
                        .get(..8)
                        .is_some_and(|p| p.eq_ignore_ascii_case(b"https://"))
                        && is_valid_link_url(h)
                });
                self.links.push(target);
                frame.link = true;
            }
            "ul" | "ol" => {
                self.lists.push(name == "ol");
                frame.list = true;
            }
            "li" => {
                self.item = Some(if self.lists.last() == Some(&true) {
                    ListKind::Number
                } else {
                    ListKind::Bullet
                });
            }
            "video" | "audio" => {
                self.flush();
                self.media = media.map(|k| (k, src));
                self.skip += 1;
                frame.media = true;
            }
            _ => {
                if let Some(level) = heading_level(name) {
                    self.headings.push(level);
                    frame.heading = true;
                }
            }
        }
        self.push_frame(frame);
    }

    fn push_frame(&mut self, frame: Frame) {
        *self.open.entry(frame.name.clone()).or_insert(0) += 1;
        self.frames.push(frame);
    }

    fn end(&mut self, name: &str) {
        if self.open.get(name).copied().unwrap_or(0) == 0 {
            return;
        }
        // Close inner elements the page left open, then the named one.
        while let Some(frame) = self.frames.pop() {
            let done = frame.name == name;
            if let Some(n) = self.open.get_mut(&frame.name) {
                *n = n.saturating_sub(1);
            }
            self.close(frame);
            if done {
                break;
            }
        }
    }

    fn close(&mut self, frame: Frame) {
        if frame.ignored {
            return;
        }
        if frame.bold {
            self.bold = self.bold.saturating_sub(1);
        }
        if frame.italic {
            self.italic = self.italic.saturating_sub(1);
        }
        if frame.underline {
            self.underline = self.underline.saturating_sub(1);
        }
        if frame.link {
            self.links.pop();
        }
        if frame.list {
            self.lists.pop();
        }
        if BLOCKS.contains(&frame.name.as_str()) {
            self.flush();
        }
        if frame.heading {
            self.headings.pop();
        }
        if frame.name == "li" {
            self.item = None;
        }
        if frame.media {
            self.skip = self.skip.saturating_sub(1);
            if let Some((kind, Some(src))) = self.media.take() {
                self.pieces.push(Piece::Media { kind, src });
            }
            self.media = None;
        }
    }

    fn text(&mut self, raw: &str) {
        if self.skip > 0 {
            return;
        }
        let mut out = String::with_capacity(raw.len());
        let mut prev_space = self
            .runs
            .last()
            .and_then(|r| r.text.chars().last())
            .is_none_or(char::is_whitespace);
        for c in raw.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
                if !prev_space {
                    out.push(' ');
                }
                prev_space = true;
            } else {
                out.push(c);
                prev_space = c.is_whitespace();
            }
        }
        if !out.is_empty() {
            self.push_text(&out);
        }
    }

    fn push_text(&mut self, text: &str) {
        let run = Run {
            text: text.to_owned(),
            bold: self.bold > 0,
            italic: self.italic > 0,
            underline: self.underline > 0,
            link: self.links.last().cloned().flatten(),
        };
        match self.runs.last_mut() {
            Some(last)
                if last.bold == run.bold
                    && last.italic == run.italic
                    && last.underline == run.underline
                    && last.link == run.link =>
            {
                last.text.push_str(&run.text);
            }
            _ => self.runs.push(run),
        }
    }

    /// End the paragraph being collected.
    fn flush(&mut self) {
        let mut runs = std::mem::take(&mut self.runs);
        if let Some(first) = runs.first_mut() {
            first.text = first.text.trim_start().to_owned();
        }
        if let Some(last) = runs.last_mut() {
            last.text = last.text.trim_end().to_owned();
        }
        runs.retain(|r| !r.text.is_empty());
        if runs.is_empty() {
            return;
        }
        let piece = match self.headings.last() {
            Some(&level) => Piece::Heading { level, runs },
            None => Piece::Paragraph {
                runs,
                list: self.item.take(),
            },
        };
        self.pieces.push(piece);
    }

    fn finish(mut self) -> Vec<Piece> {
        self.flush();
        if let Some((kind, Some(src))) = self.media.take() {
            self.pieces.push(Piece::Media { kind, src });
        }
        self.pieces
    }
}

// ---- layout

fn chars_per_line(size: Size) -> usize {
    ((CHARS_PER_LINE * f64::from(size.w) / 960.0).floor() as usize).max(1)
}

fn max_lines(size: Size) -> usize {
    ((FULL_HEIGHT * f64::from(size.h) / 540.0 / LINE_HEIGHT).floor() as usize).max(1)
}

fn runs_of(piece: &Piece) -> &[Run] {
    match piece {
        Piece::Heading { runs, .. } | Piece::Paragraph { runs, .. } => runs,
        _ => &[],
    }
}

fn run_chars(runs: &[Run]) -> usize {
    runs.iter().map(|r| r.text.chars().count()).sum()
}

fn lines_of(runs: &[Run], per_line: usize) -> usize {
    run_chars(runs).div_ceil(per_line).max(1)
}

#[cfg(test)]
/// The estimated height of `pieces` as text, in pixels at `size`.
pub(crate) fn text_height(pieces: &[Piece], size: Size) -> f64 {
    let per_line = chars_per_line(size);
    let lines: usize = pieces
        .iter()
        .filter(|p| matches!(p, Piece::Heading { .. } | Piece::Paragraph { .. }))
        .map(|p| lines_of(runs_of(p), per_line))
        .sum();
    lines as f64 * LINE_HEIGHT
}

/// Cut `runs` into chunks of at most `limit` characters, at spaces where there are any.
fn split_runs(runs: &[Run], limit: usize) -> Vec<Vec<Run>> {
    let mut chunks: Vec<Vec<Run>> = Vec::new();
    let mut current: Vec<Run> = Vec::new();
    let mut count = 0usize;
    for run in runs {
        let mut rest: &str = &run.text;
        while !rest.is_empty() {
            if count >= limit {
                chunks.push(std::mem::take(&mut current));
                count = 0;
            }
            let room = limit - count;
            let (head, tail) = match rest.char_indices().nth(room).map(|(i, _)| i) {
                None => (rest, ""),
                Some(cut) => {
                    let at = rest
                        .get(..cut)
                        .and_then(|s| s.rfind(' '))
                        .filter(|&i| i > 0)
                        .unwrap_or(cut);
                    (rest.get(..at).unwrap_or(rest), rest.get(at..).unwrap_or(""))
                }
            };
            let used = head.chars().count();
            if !head.is_empty() {
                current.push(Run {
                    text: head.to_owned(),
                    ..run.clone()
                });
            }
            // A cut at a space starts the next chunk after it.
            rest = tail.trim_start_matches(' ');
            count += used;
            if !rest.is_empty() {
                // This chunk is full: no more room for the rest.
                count = limit;
            }
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

fn heading_style(level: u8) -> &'static str {
    match level {
        1 => "h1",
        2 => "h2",
        _ => "h3",
    }
}

fn plain(runs: &[Run]) -> String {
    let text: String = runs.iter().map(|r| r.text.as_str()).collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > MAX_HEADING_CHARS {
        let cut: String = text.chars().take(MAX_HEADING_CHARS).collect();
        format!("{}…", cut.trim_end())
    } else {
        text
    }
}

fn numbered(base: &str, n: usize) -> String {
    if n <= 1 {
        base.to_owned()
    } else {
        format!("{base} ({n})")
    }
}

/// Slides for the pieces of a page: the first heading is the title shown on every slide,
/// text fills a slide up to the estimated height, and each picture or media piece gets a
/// slide of its own after the text before it. Never empty.
#[cfg(test)]
pub(crate) fn layout(pieces: &[Piece], title: &str, size: Size) -> Vec<SlidePlan> {
    layout_with(pieces, title, size, usize::MAX, &mut |p| Some(p.clone())).0
}

/// [`layout`] that stops after `max` slides (the flag says it did, with page left over) and
/// passes each picture and media piece through `resolve` first; a piece it gives `None` for
/// is left out.
pub(crate) fn layout_with(
    pieces: &[Piece],
    title: &str,
    size: Size,
    max: usize,
    resolve: &mut dyn FnMut(&Piece) -> Option<Piece>,
) -> (Vec<SlidePlan>, bool) {
    let max = max.max(1);
    let mut cut = false;
    let first = pieces
        .iter()
        .position(|p| matches!(p, Piece::Heading { .. }));
    let (heading, style) = match first.and_then(|i| pieces.get(i)) {
        Some(Piece::Heading { level, runs }) => (plain(runs), heading_style(*level)),
        _ => (String::new(), "h1"),
    };
    let heading = if heading.is_empty() {
        title.to_owned()
    } else {
        heading
    };
    let per_line = chars_per_line(size);
    let budget = max_lines(size);

    let mut plans: Vec<SlidePlan> = Vec::new();
    let mut text: Vec<Piece> = Vec::new();
    let mut lines = 0usize;
    let push = |body: Body, plans: &mut Vec<SlidePlan>| {
        let n = plans.len() + 1;
        plans.push(SlidePlan {
            title: numbered(title, n),
            heading: numbered(&heading, n),
            heading_style: style,
            body,
        });
    };
    for (i, piece) in pieces.iter().enumerate() {
        if plans.len() >= max {
            cut = true;
            break;
        }
        let resolved;
        let piece = if matches!(piece, Piece::Picture { .. } | Piece::Media { .. }) {
            match resolve(piece) {
                Some(p) => {
                    resolved = p;
                    &resolved
                }
                None => continue,
            }
        } else {
            piece
        };
        match piece {
            Piece::Picture { src, alt } => {
                if !text.is_empty() {
                    push(Body::Text(std::mem::take(&mut text)), &mut plans);
                    lines = 0;
                }
                push(
                    Body::Picture {
                        src: src.clone(),
                        alt: alt.clone(),
                    },
                    &mut plans,
                );
            }
            Piece::Media { kind, src } => {
                if !text.is_empty() {
                    push(Body::Text(std::mem::take(&mut text)), &mut plans);
                    lines = 0;
                }
                push(
                    Body::Media {
                        kind: *kind,
                        src: src.clone(),
                    },
                    &mut plans,
                );
            }
            Piece::Heading { .. } | Piece::Paragraph { .. } => {
                if Some(i) == first {
                    continue;
                }
                let runs = runs_of(piece);
                let need = lines_of(runs, per_line);
                let pieces_here: Vec<Piece> = if need > budget {
                    // One paragraph longer than a slide: cut it, one slide per cut.
                    if !text.is_empty() {
                        push(Body::Text(std::mem::take(&mut text)), &mut plans);
                        lines = 0;
                    }
                    split_runs(runs, budget * per_line)
                        .into_iter()
                        .map(|runs| as_like(piece, runs))
                        .collect()
                } else {
                    vec![piece.clone()]
                };
                for part in pieces_here {
                    let need = lines_of(runs_of(&part), per_line);
                    if lines + need > budget && !text.is_empty() {
                        push(Body::Text(std::mem::take(&mut text)), &mut plans);
                        lines = 0;
                    }
                    lines += need;
                    text.push(part);
                }
            }
        }
    }
    if !text.is_empty() || plans.is_empty() {
        if plans.len() >= max {
            cut = true;
        } else {
            push(Body::Text(text), &mut plans);
        }
    }
    if plans.len() > max {
        plans.truncate(max);
        cut = true;
    }
    (plans, cut)
}

/// A piece of the same kind as `like`, holding `runs`.
fn as_like(like: &Piece, runs: Vec<Run>) -> Piece {
    match like {
        Piece::Heading { level, .. } => Piece::Heading {
            level: *level,
            runs,
        },
        Piece::Paragraph { list, .. } => Piece::Paragraph { runs, list: *list },
        other => other.clone(),
    }
}

// ---- parse cache

/// Pages parsed so far: the last few kept, each counted once against the HTML budget, and
/// every parse (a page read again after it left the cache too) charged to the work ceiling.
/// An interactive page's reading is only its reason, so it is kept for the whole import.
#[derive(Default)]
pub(crate) struct PageCache {
    entries: VecDeque<(String, Rc<Page>)>,
    interactive: HashMap<String, Rc<Page>>,
    counted: HashSet<String>,
    /// Distinct page bytes read, against `Limits::max_html_bytes`.
    distinct: u64,
    /// Bytes of every parse, against [`PARSE_WORK_FACTOR`] × `Limits::max_html_bytes`.
    pub(crate) work: u64,
    over_noted: bool,
}

enum Loaded {
    /// The page, and the charset it declares when that is not one that is read.
    Page(Rc<Page>, Option<String>),
    Missing,
    /// The distinct HTML budget is spent.
    OverBudget,
    /// The parsing work ceiling is reached.
    OverWork,
}

impl PageCache {
    fn load(&mut self, pkg: &Package, name: &str, max_bytes: u64) -> Loaded {
        if let Some(page) = self.interactive.get(name) {
            return Loaded::Page(Rc::clone(page), None);
        }
        if let Some(at) = self.entries.iter().position(|(n, _)| n == name)
            && let Some(hit) = self.entries.remove(at)
        {
            let page = Rc::clone(&hit.1);
            self.entries.push_front(hit);
            return Loaded::Page(page, None);
        }
        let Some(bytes) = pkg.get(name) else {
            return Loaded::Missing;
        };
        let size = bytes.len() as u64;
        let mut charset = None;
        let first = !self.counted.contains(name);
        if first {
            if self.distinct.saturating_add(size) > max_bytes {
                return Loaded::OverBudget;
            }
            charset = unsupported_charset(bytes);
        }
        if self.work.saturating_add(size) > max_bytes.saturating_mul(PARSE_WORK_FACTOR) {
            return Loaded::OverWork;
        }
        self.work += size;
        if first {
            self.distinct += size;
            self.counted.insert(name.to_owned());
        }
        let page = Rc::new(read_page(bytes));
        if matches!(*page, Page::Interactive(_)) {
            self.interactive.insert(name.to_owned(), Rc::clone(&page));
        } else {
            self.entries.push_front((name.to_owned(), Rc::clone(&page)));
            self.entries.truncate(CACHE_PAGES);
        }
        Loaded::Page(page, charset)
    }
}

// ---- slides

impl Ctx<'_> {
    /// The parsed launch page `name` (a stored name), `None` when it is missing or the HTML
    /// budget is spent (noted once).
    pub(crate) fn page(&mut self, name: &str) -> Option<Rc<Page>> {
        match self.pages.load(self.pkg, name, self.limits.max_html_bytes) {
            Loaded::Page(p, charset) => {
                if let Some(cs) = charset {
                    self.notes.push(crate::report::Note {
                        slide: None,
                        detail: format!(
                            "{} declares the character set {}, which isn't supported, so it was read as Windows-1252.",
                            shorten(name, 80),
                            shorten(&cs, 40)
                        ),
                    });
                }
                Some(p)
            }
            Loaded::Missing => None,
            over @ (Loaded::OverBudget | Loaded::OverWork) => {
                if !self.pages.over_noted {
                    self.pages.over_noted = true;
                    let mib = self.limits.max_html_bytes / (1024 * 1024);
                    let detail = if matches!(over, Loaded::OverWork) {
                        format!(
                            "The HTML pages were read again so often that they reached the import's reading limit ({} × {mib} MiB), so the remaining pages keep only their titles.",
                            PARSE_WORK_FACTOR
                        )
                    } else {
                        format!(
                            "The HTML pages reached the import limit of {mib} MiB, so the remaining pages keep only their titles."
                        )
                    };
                    self.notes.push(crate::report::Note {
                        slide: None,
                        detail,
                    });
                }
                None
            }
        }
    }

    /// Slides for a static page: its text, pictures and media.
    pub(crate) fn static_slides(
        &mut self,
        title: &str,
        launch: &str,
        pieces: &[Piece],
    ) -> Vec<Value> {
        let at = self.slides_made + 1;
        let size = self.size;
        let allowance = self.limits.max_slides.saturating_sub(self.slides_made);
        let mut dropped: Vec<String> = Vec::new();
        let mut dropped_count = 0usize;
        let (plans, cut) = layout_with(pieces, title, size, allowance, &mut |piece| {
            let (src, what) = match piece {
                Piece::Picture { src, .. } => (src, "picture"),
                Piece::Media {
                    kind: MediaKind::Audio,
                    src,
                } => (src, "audio file"),
                Piece::Media { src, .. } => (src, "video"),
                _ => return Some(piece.clone()),
            };
            match self.package_media(launch, src, what) {
                Ok(key) => Some(match piece {
                    Piece::Picture { alt, .. } => Piece::Picture {
                        src: key,
                        alt: alt.clone(),
                    },
                    Piece::Media { kind, .. } => Piece::Media {
                        kind: *kind,
                        src: key,
                    },
                    other => other.clone(),
                }),
                Err(why) => {
                    dropped_count += 1;
                    if dropped.len() < MAX_MEDIA_NOTES {
                        dropped.push(format!(
                            "The {what} {} was left out: {why}.",
                            shorten(src, 80)
                        ));
                    }
                    None
                }
            }
        });
        for detail in dropped {
            self.notes.push(crate::report::Note {
                slide: Some(at),
                detail,
            });
        }
        if dropped_count > MAX_MEDIA_NOTES {
            self.notes.push(crate::report::Note {
                slide: Some(at),
                detail: format!(
                    "…and {} more pictures or media of this page were left out.",
                    dropped_count - MAX_MEDIA_NOTES
                ),
            });
        }
        if cut {
            self.notes.push(crate::report::Note {
                slide: Some(at),
                detail: format!(
                    "{}: only the first {} slides of this page were kept, because of the slide limit.",
                    shorten(title, 80),
                    plans.len()
                ),
            });
        }
        plans
            .into_iter()
            .map(|plan| plan_slide(size, plan))
            .collect()
    }

    /// Keep the file a page's picture or media piece names; `what` is the piece's kind. The
    /// bytes decide: a file whose bytes are another kind of file is left out.
    fn package_media(
        &mut self,
        launch: &str,
        src: &str,
        what: &str,
    ) -> Result<String, &'static str> {
        let lower = src.trim().to_ascii_lowercase();
        if lower.starts_with("https://") || lower.starts_with("http://") {
            return Err("the course takes only files from the package, not from the web");
        }
        let Some(path) = resolve(launch, src.trim()) else {
            return Err("it is not a file inside the package");
        };
        let Some(name) = self.pkg.find(&path).map(str::to_owned) else {
            return Err("it is not in the package");
        };
        let pkg = self.pkg;
        let Some(bytes) = pkg.get(&name) else {
            return Err("it is not in the package");
        };
        if let Some(kind) = craft_sniff::identify(bytes) {
            let fits = match kind.family() {
                Family::Image => what == "picture",
                Family::Audio | Family::Video => what != "picture",
                _ => false,
            };
            if !fits {
                return Err("its bytes are another kind of file");
            }
        }
        self.keep_media(&name, bytes)
            .ok_or("the media kept reached the import size limit")
    }

    /// Slides for an interactive page: one slide playing it in a web object, or a title slide
    /// when it is over the web caps.
    pub(crate) fn interactive_slides(
        &mut self,
        title: &str,
        res: &crate::manifest::Resource,
    ) -> Vec<Value> {
        match crate::web::web_slide(self, title, res) {
            Some(slide) => vec![slide],
            None => vec![slides::title_slide(self.size, title)],
        }
    }
}

fn shorten(src: &str, max: usize) -> String {
    let src: String = src.chars().filter(|c| !c.is_control()).collect();
    if src.chars().count() > max {
        format!("{}…", src.chars().take(max).collect::<String>())
    } else {
        src
    }
}

/// One planned slide as JSON.
fn plan_slide(size: Size, plan: SlidePlan) -> Value {
    let SlidePlan {
        title,
        heading,
        heading_style,
        body,
    } = plan;
    let mut slide = match body {
        Body::Text(pieces) if pieces.is_empty() => slides::title_slide(size, &heading),
        Body::Text(pieces) => {
            let objects = vec![
                slides::heading_object(size, &heading, heading_style),
                slides::rich_text_object(size, &pieces),
            ];
            slides::slide(&title, objects)
        }
        Body::Picture { src, alt } => slides::slide(
            &title,
            vec![
                slides::heading_object(size, &heading, heading_style),
                picture_object(size, &src, &alt),
            ],
        ),
        Body::Media { kind, src } => {
            let media = match kind {
                MediaKind::Audio => audio_object(size, &src),
                MediaKind::Video => video_object(size, &src),
            };
            slides::slide(
                &title,
                vec![slides::heading_object(size, &heading, heading_style), media],
            )
        }
    };
    slide["title"] = Value::from(title);
    slide
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn run(text: &str) -> Run {
        Run {
            text: text.into(),
            ..Run::default()
        }
    }

    fn bold(text: &str) -> Run {
        Run {
            bold: true,
            ..run(text)
        }
    }

    fn static_pieces(html: &str) -> Vec<Piece> {
        match read_page(html.as_bytes()) {
            Page::Static(p) => p,
            Page::Interactive(r) => panic!("interactive: {r}"),
        }
    }

    fn is_interactive(html: &str) -> bool {
        matches!(read_page(html.as_bytes()), Page::Interactive(_))
    }

    #[test]
    fn headings_paragraphs_and_lists_are_kept() {
        let pieces = static_pieces("<h1>Hi</h1><p>A <b>b</b></p><ul><li>x</li></ul>");
        assert_eq!(
            pieces,
            vec![
                Piece::Heading {
                    level: 1,
                    runs: vec![run("Hi")]
                },
                Piece::Paragraph {
                    runs: vec![run("A "), bold("b")],
                    list: None
                },
                Piece::Paragraph {
                    runs: vec![run("x")],
                    list: Some(ListKind::Bullet)
                },
            ]
        );
        let plans = layout(&pieces, "Item", Size::default());
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].heading, "Hi");
        assert_eq!(plans[0].heading_style, "h1");
        assert_eq!(plans[0].title, "Item");
        let Body::Text(body) = &plans[0].body else {
            panic!("text body expected")
        };
        assert_eq!(body.len(), 2);
    }

    #[test]
    fn numbered_lists_italic_underline_and_links() {
        let pieces = static_pieces(
            "<ol><li>one</li><li><i>two</i> <u>three</u></li></ol>\
             <p><a href=\"https://x.org/a\">web</a> <a href=\"javascript:x()\">js</a> <a href=\"p2.html\">rel</a></p>",
        );
        assert!(matches!(
            &pieces[0],
            Piece::Paragraph {
                list: Some(ListKind::Number),
                ..
            }
        ));
        let Piece::Paragraph { runs, .. } = &pieces[1] else {
            panic!()
        };
        assert!(runs.iter().any(|r| r.italic && r.text == "two"));
        assert!(runs.iter().any(|r| r.underline && r.text == "three"));
        let Piece::Paragraph { runs, .. } = &pieces[2] else {
            panic!()
        };
        let links: Vec<_> = runs.iter().filter_map(|r| r.link.as_deref()).collect();
        assert_eq!(links, vec!["https://x.org/a"]);
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(text, "web js rel");
    }

    #[test]
    fn tables_become_tab_separated_rows() {
        let pieces = static_pieces(
            "<table><tr><td>a</td><td>b</td></tr><tr><th>c</th><td>d</td></tr></table>",
        );
        let texts: Vec<String> = pieces
            .iter()
            .map(|p| match p {
                Piece::Paragraph { runs, .. } => runs.iter().map(|r| r.text.as_str()).collect(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(texts, vec!["a\tb", "c\td"]);
    }

    #[test]
    fn pictures_and_media_keep_their_references() {
        let pieces = static_pieces(
            "<p>t</p><img src=\"a.png\" alt=\"A\"><video><source src=\"v.mp4\"></video><audio src=\"s.mp3\">fallback</audio>",
        );
        assert_eq!(pieces.len(), 4);
        assert_eq!(
            pieces[1],
            Piece::Picture {
                src: "a.png".into(),
                alt: "A".into()
            }
        );
        assert_eq!(
            pieces[2],
            Piece::Media {
                kind: MediaKind::Video,
                src: "v.mp4".into()
            }
        );
        assert_eq!(
            pieces[3],
            Piece::Media {
                kind: MediaKind::Audio,
                src: "s.mp3".into()
            }
        );
    }

    #[test]
    fn scorm_plumbing_scripts_keep_a_page_static() {
        assert!(!is_interactive(
            "<html><head><script src=\"scripts/APIWrapper.js\"></script>\
             <script>var x = doLMSInitialize();</script></head><body><p>x</p></body></html>"
        ));
    }

    #[test]
    fn own_script_makes_a_page_interactive() {
        assert!(is_interactive("<p>x</p><script>run()</script>"));
        assert!(is_interactive("<script src=\"quiz.js\"></script>"));
    }

    #[test]
    fn event_attribute_makes_a_page_interactive() {
        assert!(is_interactive("<div onclick=\"x()\">a</div>"));
        assert!(is_interactive("<body ONLOAD=\"x()\"><p>a</p></body>"));
    }

    #[test]
    fn interactive_elements_make_a_page_interactive() {
        for tag in [
            "<iframe src=a.html></iframe>",
            "<object data=a.swf></object>",
            "<embed src=a.swf>",
            "<canvas></canvas>",
            "<form></form>",
            "<input type=text>",
            "<select></select>",
            "<textarea></textarea>",
            "<button>go</button>",
            "<frameset></frameset>",
        ] {
            assert!(is_interactive(&format!("<p>x</p>{tag}")), "{tag}");
        }
    }

    #[test]
    fn style_noscript_and_template_contribute_nothing() {
        let pieces = static_pieces(
            "<style>p{}</style><noscript><button>x</button></noscript><template><p>t</p></template><p>kept</p>",
        );
        assert_eq!(pieces.len(), 1);
    }

    #[test]
    fn long_page_splits_with_numbered_titles() {
        let line = "word ".repeat(20);
        let pieces: Vec<Piece> = (0..8000)
            .map(|_| Piece::Paragraph {
                runs: vec![run(line.trim())],
                list: None,
            })
            .collect();
        let size = Size { w: 960, h: 540 };
        let plans = layout(&pieces, "T", size);
        assert!(plans.len() > 2);
        assert_eq!(plans[0].title, "T");
        assert_eq!(plans[1].title, "T (2)");
        assert_eq!(plans[2].title, "T (3)");
        assert_eq!(plans[1].heading, "T (2)");
        for plan in &plans {
            let Body::Text(body) = &plan.body else {
                panic!("text expected")
            };
            assert!(!body.is_empty());
            assert!(text_height(body, size) <= 440.0, "{}", plan.title);
        }
    }

    #[test]
    fn one_huge_paragraph_is_cut_over_slides() {
        let big = "lorem ipsum ".repeat(3000);
        let pieces = vec![Piece::Paragraph {
            runs: vec![run(&big)],
            list: None,
        }];
        let size = Size { w: 960, h: 540 };
        let plans = layout(&pieces, "T", size);
        assert!(plans.len() > 1);
        let mut chars = 0;
        for plan in &plans {
            let Body::Text(body) = &plan.body else {
                panic!()
            };
            assert!(text_height(body, size) <= 440.0);
            for p in body {
                if let Piece::Paragraph { runs, .. } = p {
                    chars += runs.iter().map(|r| r.text.trim().len()).sum::<usize>();
                }
            }
        }
        assert!(chars >= big.trim().len() - plans.len() * 2);
    }

    #[test]
    fn media_gets_a_slide_after_the_text_before_it() {
        let pieces = vec![
            Piece::Paragraph {
                runs: vec![run("a")],
                list: None,
            },
            Piece::Picture {
                src: "p.png".into(),
                alt: String::new(),
            },
            Piece::Paragraph {
                runs: vec![run("b")],
                list: None,
            },
        ];
        let plans = layout(&pieces, "T", Size::default());
        assert_eq!(plans.len(), 3);
        assert!(matches!(plans[0].body, Body::Text(_)));
        assert!(matches!(plans[1].body, Body::Picture { .. }));
        assert_eq!(plans[2].title, "T (3)");
    }

    #[test]
    fn page_with_no_content_still_has_one_slide() {
        let plans = layout(&[], "T", Size::default());
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].body, Body::Text(Vec::new()));
    }

    #[test]
    fn windows_1252_page_reads_right() {
        assert_eq!(decode(b"perch\xE9"), "perché");
        assert_eq!(decode(b"\x80 \x93x\x94"), "\u{20AC} \u{201C}x\u{201D}");
        assert_eq!(decode("perché".as_bytes()), "perché");
        assert_eq!(decode(b"\xEF\xBB\xBFok"), "ok");
        let page = read_page(b"<meta charset=\"windows-1252\"><p>perch\xE9</p>");
        let Page::Static(p) = page else { panic!() };
        assert!(matches!(&p[0], Piece::Paragraph { runs, .. } if runs[0].text == "perché"));
    }

    #[test]
    fn deep_tags_stay_linear() {
        let mut html = "<div>".repeat(50_000);
        html.push_str("deep");
        html.push_str(&"</div>".repeat(50_000));
        let start = Instant::now();
        let pieces = static_pieces(&html);
        assert!(start.elapsed().as_secs() < 120);
        assert_eq!(pieces.len(), 1);
    }

    #[test]
    fn stray_end_tags_stay_linear() {
        let mut html = "<div>".repeat(20_000);
        html.push_str(&"</span>".repeat(100_000));
        html.push('x');
        let start = Instant::now();
        let _ = read_page(html.as_bytes());
        assert!(start.elapsed().as_secs() < 120);
    }

    #[test]
    fn multibyte_attributes_do_not_panic() {
        for html in [
            "<a href=\"日日日\">x</a>",
            "<a href=\"https://日日日\">x</a>",
            "<a href=\"ab日\">x</a>",
            "<p 日x=\"1\">x</p>",
            "<p a日=\"1\">x</p>",
            "<p o日=\"1\">x</p>",
            "<div 日日=1>y</div>",
        ] {
            let _ = read_page(html.as_bytes());
        }
        assert!(is_interactive("<p onclick=\"x\">x</p>"));
        assert!(!is_interactive("<p 日x=\"1\">x</p>"));
    }

    #[test]
    fn long_event_attribute_name_is_shortened_in_the_reason() {
        let html = format!("<p on{}=1>x</p>", "a".repeat(500));
        let Page::Interactive(reason) = read_page(html.as_bytes()) else {
            panic!()
        };
        assert!(reason.len() < 100, "{reason}");
    }

    #[test]
    fn utf_16_pages_read_right() {
        let mut le = vec![0xFF, 0xFE];
        let mut be = vec![0xFE, 0xFF];
        for u in "<p>perché</p>".encode_utf16() {
            le.extend_from_slice(&u.to_le_bytes());
            be.extend_from_slice(&u.to_be_bytes());
        }
        assert_eq!(decode(&le), "<p>perché</p>");
        assert_eq!(decode(&be), "<p>perché</p>");
        assert!(
            matches!(&static_pieces_of(&le)[0], Piece::Paragraph { runs, .. } if runs[0].text == "perché")
        );
    }

    fn static_pieces_of(bytes: &[u8]) -> Vec<Piece> {
        match read_page(bytes) {
            Page::Static(p) => p,
            Page::Interactive(r) => panic!("interactive: {r}"),
        }
    }

    #[test]
    fn control_characters_are_removed() {
        assert_eq!(decode(b"a\0b\x07c\td\ne"), "abc\td\ne");
    }

    #[test]
    fn unsupported_charsets_are_named() {
        assert_eq!(
            unsupported_charset(b"<meta charset=shift_jis>").as_deref(),
            Some("shift_jis")
        );
        for ok in [
            "UTF-8",
            "windows-1252",
            "ISO-8859-1",
            "us-ascii",
            "latin1",
            "cp1252",
        ] {
            assert_eq!(
                unsupported_charset(format!("<meta charset={ok}>").as_bytes()),
                None
            );
        }
        assert_eq!(unsupported_charset(b"<p>x</p>"), None);
    }

    #[test]
    fn layout_stops_at_the_allowance() {
        let pieces: Vec<Piece> = (0..5000)
            .map(|_| Piece::Paragraph {
                runs: vec![run("word word word")],
                list: None,
            })
            .collect();
        let (plans, cut) = layout_with(&pieces, "T", Size::default(), 3, &mut |p| Some(p.clone()));
        assert_eq!(plans.len(), 3);
        assert!(cut);
    }
}
