//! Text of a published object: a `textLib` entry (`textdata`) as CourseCraft rich text.
//!
//! `vartext` is a block and span document in slide files (`acctext`, `richvartext`), and a markup
//! string only in message scenes. Text with only a rendered copy (`vectortext`) is read from the
//! `paths.js` `text`/`tspan` nodes. `hiddentext` is not visible text: it is the shape's
//! alternative text ([`hidden_text`]).
//!
//! Sizes in the document are points; the model wants slide pixels (`× 4/3`). The output shapes
//! follow `coursecraft-story`'s `import::text` (same workspace and licence).

use std::collections::HashMap;

use craft_html::{Lexer, Token, unescape};
use serde_json::{Map, Value, json};

use super::conditions::{VarRef, variable};
use super::course::Var;
use super::shapes::color_with;

/// Points to slide pixels.
const PT_TO_PX: f64 = 4.0 / 3.0;
/// `lineSpacing` of single spacing under the `multiple` rule.
const SINGLE_LINE: f64 = 20.0;
/// Most runs kept per text (the model's limit).
const MAX_RUNS: usize = 1000;
/// Most characters kept per text.
const MAX_TEXT_CHARS: usize = 100_000;
/// Most blocks read per text.
const MAX_BLOCKS: usize = 2_000;
/// Most spans read per block.
const MAX_SPANS: usize = 2_000;
/// Longest font name kept.
const MAX_FONT_CHARS: usize = 64;

/// Text converted for one object: the model's `text`, base `style`, `runs` and `paragraphs`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RichText {
    pub(crate) text: String,
    pub(crate) style: Map<String, Value>,
    pub(crate) runs: Vec<Value>,
    pub(crate) paragraphs: Vec<Value>,
}

impl RichText {
    pub(crate) fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// The text fields of a `text` kind or a shape's `text` (`text`, `style`, `runs`,
    /// `paragraphs`), with the box placement of `entry` inside a `w × h` frame whose top-left is
    /// `offset` pixels from the published object's.
    pub(crate) fn fields(
        &self,
        entry: &Value,
        w: f64,
        h: f64,
        offset: (f64, f64),
    ) -> Map<String, Value> {
        let mut style = self.style.clone();
        match entry.get("valign").and_then(Value::as_str) {
            Some("center" | "middle") => {
                style.insert("valign".into(), json!("middle"));
            }
            Some("bottom") => {
                style.insert("valign".into(), json!("bottom"));
            }
            _ => {}
        }
        if entry.get("wordwrap").and_then(Value::as_bool) == Some(false) {
            style.insert("wrap".into(), json!(false));
        }
        if let Some(insets) = insets(entry, w, h, offset) {
            style.insert("insets".into(), insets);
        }
        let mut m = Map::new();
        m.insert("text".into(), json!(self.text));
        m.insert("style".into(), Value::Object(style));
        if !self.runs.is_empty() {
            m.insert("runs".into(), Value::Array(self.runs.clone()));
        }
        if !self.paragraphs.is_empty() {
            m.insert("paragraphs".into(), Value::Array(self.paragraphs.clone()));
        }
        m
    }
}

/// The text box of `entry` (`xPos`, `yPos`, `width`, `height`, relative to the object) as
/// insets of a `w × h` frame placed `offset` pixels left of and above the object.
fn insets(entry: &Value, w: f64, h: f64, (ox, oy): (f64, f64)) -> Option<Value> {
    let n = |k: &str| {
        entry
            .get(k)
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
    };
    let (bw, bh) = (n("width")?, n("height")?);
    if bw <= 0.0 || bh <= 0.0 {
        return None;
    }
    let (x, y) = (n("xPos").unwrap_or(0.0) + ox, n("yPos").unwrap_or(0.0) + oy);
    let round = |v: f64| (v.clamp(0.0, 2_000.0) * 10.0).round() / 10.0;
    let (l, t, r, b) = (round(x), round(y), round(w - x - bw), round(h - y - bh));
    if l + r >= w || t + b >= h || [l, t, r, b].iter().all(|v| *v == 0.0) {
        return None;
    }
    Some(json!({ "left": l, "top": t, "right": r, "bottom": b }))
}

/// The state tokens of a `textLib` entry's `linkId` for the object `object_id`: empty for the
/// object's own text (`txt_<id>`, `txt__default_<id>`), else the tokens joined with `_`, such as
/// `Hover` or `Hover_Disabled`.
pub(crate) fn entry_state(entry: &Value, object_id: Option<&str>) -> String {
    let Some(link) = entry.get("linkId").and_then(Value::as_str) else {
        return String::new();
    };
    let Some(rest) = link.strip_prefix("txt__default_") else {
        return String::new();
    };
    match object_id {
        Some(id) => rest
            .strip_suffix(id)
            .and_then(|t| t.strip_suffix('_'))
            .unwrap_or("")
            .to_owned(),
        None => match rest.rsplit_once('_') {
            Some((tokens, _)) => tokens.to_owned(),
            None => String::new(),
        },
    }
}

/// The `textLib` entry that is the object's own visible text: the first one with no state
/// token that is not `hiddentext`.
pub(crate) fn own_entry(object: &Value) -> Option<&Value> {
    let id = object.get("id").and_then(Value::as_str);
    let lib = object.get("textLib")?.as_array()?;
    let visible = |e: &&Value| e.get("type").and_then(Value::as_str) != Some("hiddentext");
    lib.iter()
        .filter(visible)
        .find(|e| entry_state(e, id).is_empty())
        .or_else(|| lib.iter().find(visible))
}

/// The plain text of the object's `hiddentext` entry: its accessible description.
pub(crate) fn hidden_text(object: &Value) -> Option<String> {
    let entry = object
        .get("textLib")?
        .as_array()?
        .iter()
        .find(|e| e.get("type").and_then(Value::as_str) == Some("hiddentext"))?;
    let text = match entry.get("vartext") {
        Some(Value::String(html)) => html_text(html),
        Some(doc @ Value::Object(_)) => document(doc, &HashMap::new())?.text,
        _ => return None,
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.chars().take(MAX_TEXT_CHARS).collect())
}

/// The rich text of one `textdata` entry. `paths` is the decoded `paths.js` (for `vectortext`),
/// `vars` the course variables by published name. `None` when the entry has no readable text.
pub(crate) fn rich(
    entry: &Value,
    paths: Option<&Value>,
    vars: &HashMap<String, Var>,
) -> Option<RichText> {
    if entry.get("type").and_then(Value::as_str) == Some("hiddentext") {
        return None;
    }
    let t = match entry.get("vartext") {
        Some(doc @ Value::Object(_)) => document(doc, vars),
        Some(Value::String(html)) => Some(plain_rich(&html_text(html))),
        _ => None,
    };
    let t = t.or_else(|| {
        let node = super::shapes::node(paths, entry.get("vectortext")?.get("pr"))?;
        vector_text(node)
    })?;
    (!t.text.is_empty()).then_some(t)
}

/// Span formatting before it is split into a base style and run overrides.
#[derive(Clone, Debug, Default, PartialEq)]
struct SpanFmt {
    font: Option<String>,
    size: Option<f64>,
    color: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
}

impl SpanFmt {
    /// `style` (a `baseSpanStyle` or span `style`) over `self`.
    fn over(&self, style: Option<&Value>) -> SpanFmt {
        let Some(s) = style.filter(|s| s.is_object()) else {
            return self.clone();
        };
        let flag = |k: &str| s.get(k).and_then(Value::as_bool);
        SpanFmt {
            font: s
                .get("fontFamily")
                .and_then(Value::as_str)
                .map(clean_font)
                .filter(|f| !f.is_empty())
                .or_else(|| self.font.clone()),
            size: s
                .get("fontSize")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|pt| (pt * PT_TO_PX).clamp(1.0, 400.0))
                .or(self.size),
            color: s
                .get("foregroundColor")
                .and_then(Value::as_str)
                .and_then(|c| color_with(c, None))
                .or_else(|| self.color.clone()),
            bold: flag("fontIsBold").or(self.bold),
            italic: flag("fontIsItalic").or(self.italic),
            underline: flag("fontIsUnderline").or(self.underline),
            strike: flag("fontIsStrikeout").or(self.strike),
        }
    }
}

/// A `vartext` block and span document.
fn document(doc: &Value, vars: &HashMap<String, Var>) -> Option<RichText> {
    let default = doc.get("defaultBlockStyle");
    let base = SpanFmt::default().over(default.and_then(|d| d.get("baseSpanStyle")));
    let blocks: Vec<&Value> = doc
        .get("blocks")?
        .as_array()?
        .iter()
        .filter(|b| b.is_object())
        .take(MAX_BLOCKS)
        .collect();
    let mut pieces: Vec<(String, SpanFmt)> = Vec::new();
    let mut paragraphs: Vec<Value> = Vec::new();
    let mut align: Option<&'static str> = None;
    let mut chars = 0usize;
    let count = blocks.len();
    for (i, block) in blocks.iter().enumerate() {
        let style = block.get("style").filter(|s| s.is_object());
        if i == 0 {
            align = style
                .and_then(|s| s.get("justification"))
                .or_else(|| default.and_then(|d| d.get("justification")))
                .and_then(Value::as_str)
                .and_then(map_align);
        }
        let block_base = base.over(style.and_then(|s| s.get("baseSpanStyle")));
        if i > 0 {
            // The break belongs to the end of the previous paragraph.
            match pieces.last_mut() {
                Some((t, _)) => t.push('\n'),
                None => pieces.push(("\n".to_owned(), block_base.clone())),
            }
        }
        let mut breaks = 0usize;
        let mut any = false;
        let spans: Vec<&Value> = block
            .get("spans")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(MAX_SPANS)
            .collect();
        let last_span = spans.len().saturating_sub(1);
        for (k, span) in spans.into_iter().enumerate() {
            let Some(raw) = span.get("text").and_then(Value::as_str) else {
                continue;
            };
            if chars >= MAX_TEXT_CHARS {
                break;
            }
            let mut raw = normalize_breaks(raw);
            // A block that another block follows ends with its paragraph mark, which the break
            // between blocks already gives.
            if k == last_span && i + 1 < count && raw.ends_with('\n') {
                raw.pop();
            }
            let text: String = with_variables(&raw, vars)
                .chars()
                .take(MAX_TEXT_CHARS - chars)
                .collect();
            chars += text.chars().count();
            breaks += text.matches('\n').count();
            any = true;
            pieces.push((text, block_base.over(span.get("style"))));
        }
        if !any {
            // An empty line still has its size.
            pieces.push((String::new(), block_base));
        }
        let p = paragraph(style, default, (i == 0, i + 1 == count));
        // A line break inside a run starts a paragraph the model sees; it keeps this block's
        // style without the space between them.
        let mut first = p.clone();
        let mut rest = p;
        if breaks > 0 {
            if let Value::Object(m) = &mut first {
                m.remove("space_after");
            }
            if let Value::Object(m) = &mut rest {
                m.remove("space_before");
            }
        }
        paragraphs.push(first);
        for n in 0..breaks {
            let mut cont = rest.clone();
            if n + 1 < breaks
                && let Value::Object(m) = &mut cont
            {
                m.remove("space_after");
            }
            paragraphs.push(cont);
        }
    }
    Some(assemble(pieces, paragraphs, align))
}

/// A block's list, line spacing and spaces. The space before the first block and after the last
/// are left out, as the player draws them.
fn paragraph(style: Option<&Value>, default: Option<&Value>, (first, last): (bool, bool)) -> Value {
    let get = |k: &str| {
        style
            .and_then(|s| s.get(k))
            .or_else(|| default.and_then(|d| d.get(k)))
    };
    let num = |k: &str| get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    let mut p = Map::new();
    let rule = get("lineSpacingRule").and_then(Value::as_str).unwrap_or("");
    let value = num("lineSpacing").filter(|v| *v > 0.0 && *v < 1000.0);
    let px = |pt: f64| (pt * PT_TO_PX * 10.0).round().clamp(10.0, 4000.0) / 10.0;
    let multiple = match rule.to_ascii_lowercase().as_str() {
        "single" => Some(1.0),
        "singlept5" | "onepointfive" => Some(1.5),
        "double" => Some(2.0),
        "multiple" => value.map(|v| v / SINGLE_LINE),
        "exactly" => {
            if let Some(v) = value {
                p.insert("line_height".into(), json!({ "exactly": px(v) }));
            }
            None
        }
        "atleast" => {
            if let Some(v) = value {
                p.insert("line_height".into(), json!({ "at_least": px(v) }));
            }
            None
        }
        _ => None,
    };
    if let Some(m) = multiple {
        let m = (m.clamp(0.8, 3.0) * 100.0).round() / 100.0;
        if (m - 1.0).abs() >= 0.01 {
            p.insert("line_spacing".into(), json!(m));
        }
    }
    for (key, field, skip) in [
        ("spacingBefore", "space_before", first),
        ("spacingAfter", "space_after", last),
    ] {
        if skip {
            continue;
        }
        if let Some(v) = num(key).filter(|v| *v > 0.0) {
            p.insert(
                field.into(),
                json!((v * PT_TO_PX).clamp(0.0, 200.0).round()),
            );
        }
    }
    if let Some(list) = style
        .and_then(|s| s.get("listStyle"))
        .filter(|l| l.is_object())
    {
        let kind = match list.get("listType").and_then(Value::as_str) {
            None | Some("none") => None,
            Some("bullet") => Some("bullet"),
            Some(_) => Some("number"),
        };
        if let Some(kind) = kind {
            p.insert("list".into(), json!(kind));
            let level = style
                .and_then(|s| s.get("listLevel"))
                .and_then(Value::as_u64)
                .unwrap_or(1)
                .saturating_sub(1)
                .min(4);
            if level > 0 {
                p.insert("level".into(), json!(level));
            }
            if kind == "bullet"
                && let Some(c) = list
                    .get("bulletChar")
                    .and_then(Value::as_u64)
                    .and_then(|c| u32::try_from(c).ok())
                    .and_then(char::from_u32)
                    .filter(|c| *c != '\u{2022}' && !c.is_control() && !c.is_whitespace())
            {
                p.insert("bullet".into(), json!(c.to_string()));
            }
            if kind == "number"
                && let Some(start) = list
                    .get("start")
                    .and_then(Value::as_u64)
                    .filter(|s| (2..=99_999).contains(s))
            {
                p.insert("start_at".into(), json!(start));
            }
        }
    }
    Value::Object(p)
}

fn map_align(j: &str) -> Option<&'static str> {
    match j.to_ascii_lowercase().as_str() {
        "center" | "centre" => Some("center"),
        "right" => Some("right"),
        "justify" | "justified" => Some("justify"),
        "left" => Some("left"),
        _ => None,
    }
}

/// Carriage returns and vertical tabs inside spans become line feeds.
fn normalize_breaks(text: &str) -> String {
    text.replace("\r\n", "\n").replace(['\r', '\u{b}'], "\n")
}

/// Variable references between percent signs as course references, when they have one:
/// `%_player.<name>%` (an author variable) as `%<course name>%`, `%_playerVars.<name>%` (a player
/// variable) as its built-in (`sceneSlideNumber` gives `%Scene.SlideNumber%`) or else the author
/// variable of that name, and a quiz's `%_player.<quiz>.$Score%`, `$PercentScore`, `$PassScore`
/// and `$PassPercent` as the score built-ins. Anything else stays as written.
fn with_variables(text: &str, vars: &HashMap<String, Var>) -> String {
    const PREFIX: &str = "%_player";
    if !text.contains(PREFIX) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(PREFIX) {
        out.push_str(&rest[..i]);
        // `after` starts at `_player`.
        let after = &rest[i + 1..];
        match after
            .find('%')
            .and_then(|end| Some((end, reference(&after[..end], vars)?)))
        {
            Some((end, name)) => {
                out.push('%');
                out.push_str(&name);
                out.push('%');
                rest = &after[end + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The course name a `_player…` reference stands for.
fn reference(token: &str, vars: &HashMap<String, Var>) -> Option<String> {
    if let Some(name) = token.strip_prefix("_playerVars.") {
        if let VarRef::Builtin(b) = variable(token) {
            return Some(b.to_owned());
        }
        return vars.get(name).map(|v| v.name.clone());
    }
    if let Some((_, property)) = token.rsplit_once(".$") {
        let quiz = token
            .strip_prefix("_player.")
            .is_some_and(|q| q.contains(".$"));
        return quiz
            .then(|| match property {
                "Score" => Some("Course.ScorePoints"),
                "PercentScore" => Some("Course.ScorePercent"),
                "PassScore" => Some("Quiz.PassingPoints"),
                "PassPercent" => Some("Quiz.PassingPercent"),
                _ => None,
            })
            .flatten()
            .map(str::to_owned);
    }
    match variable(token) {
        VarRef::Author(n) if token.starts_with("_player.") => vars.get(n).map(|v| v.name.clone()),
        _ => None,
    }
}

/// A family name from a `fontFamily` value. A quoted list such as
/// `"<Name> Charset0_v…","<Name>"` or `"<Nam>Bold1A2B3C4D","<Name>"` gives its first plain
/// entry: the first one the publisher did not generate for an embedded face (those repeat a
/// plain entry). A list of generated entries only gives the first one without its generated
/// tail.
pub(crate) fn clean_font(family: &str) -> String {
    let entries: Vec<&str> = family
        .split(',')
        .map(|e| e.trim().trim_matches(|c| c == '"' || c == '\''))
        .filter(|e| !e.is_empty())
        .collect();
    let name = entries
        .iter()
        .find(|e| !generated_face(e))
        .map(|e| (*e).to_owned())
        .or_else(|| entries.first().map(|e| without_face_tail(e)))
        .unwrap_or_default();
    name.chars()
        .filter(|c| !c.is_control())
        .take(MAX_FONT_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The eight upper-case hex digits (at least one a digit) the publisher appends to the name of
/// an embedded face, such as `1A2B3C4D`, when `entry` ends with them after a name.
fn face_hash(entry: &str) -> Option<usize> {
    let at = entry.len().checked_sub(8)?;
    let tail = entry.get(at..)?;
    let hex = tail
        .chars()
        .all(|c| c.is_ascii_digit() || ('A'..='F').contains(&c));
    (at > 0 && hex && tail.chars().any(|c| c.is_ascii_digit())).then_some(at)
}

/// Whether a family list entry names a face the publisher embedded (`Name Charset0_v…`,
/// `NameBold CharBold1A2B3C4D`), not a plain family.
fn generated_face(entry: &str) -> bool {
    entry.contains("Charset") || face_hash(entry).is_some()
}

/// A generated entry without its hash, its ` Charset…` part and its style words: the name of the
/// face (`NameBold CharBold1A2B3C4D` gives `Name`).
fn without_face_tail(entry: &str) -> String {
    let mut name = entry
        .get(..face_hash(entry).unwrap_or(entry.len()))
        .unwrap_or(entry);
    // The publisher cuts `Charset` short (` Char`, ` Cha`) before the style and the hash.
    if let Some(cut) = name.rfind(" Cha").filter(|c| *c > 0) {
        name = name.get(..cut).unwrap_or(name);
    }
    loop {
        let trimmed = ["Bold", "Italic"]
            .iter()
            .find_map(|w| name.strip_suffix(w))
            .filter(|n| !n.trim().is_empty());
        match trimmed {
            Some(n) => name = n,
            None => break,
        }
    }
    name.trim().to_owned()
}

/// Merge neighbouring pieces with equal formatting, take the base style from the first piece
/// with visible text, and write every difference from it as run overrides. Adapted from
/// `coursecraft-story`'s `import::text::assemble`.
fn assemble(
    pieces: Vec<(String, SpanFmt)>,
    paragraphs: Vec<Value>,
    align: Option<&str>,
) -> RichText {
    let mut merged: Vec<(String, SpanFmt)> = Vec::new();
    for (text, fmt) in pieces {
        match merged.last_mut() {
            Some((t, f)) if *f == fmt => t.push_str(&text),
            _ => merged.push((text, fmt)),
        }
    }
    merged.retain(|(t, _)| !t.is_empty());
    if merged.len() > MAX_RUNS {
        let tail: String = merged.drain(MAX_RUNS..).map(|(t, _)| t).collect();
        if let Some((t, _)) = merged.last_mut() {
            t.push_str(&tail);
        }
    }
    let base = merged
        .iter()
        .find(|(t, _)| !t.trim().is_empty())
        .or(merged.first())
        .map(|(_, f)| f.clone())
        .unwrap_or_default();
    let mut style = Map::new();
    if let Some(font) = &base.font {
        style.insert("font".into(), json!(font));
    }
    if let Some(size) = base.size {
        style.insert("size".into(), json!(round1(size)));
    }
    if let Some(color) = &base.color {
        style.insert("color".into(), json!(color));
    }
    for (key, v) in [
        ("bold", base.bold),
        ("italic", base.italic),
        ("underline", base.underline),
        ("strikethrough", base.strike),
    ] {
        if v == Some(true) {
            style.insert(key.into(), json!(true));
        }
    }
    if let Some(a) = align.filter(|a| *a != "left") {
        style.insert("align".into(), json!(a));
    }
    let mut text = String::new();
    let any_override = merged.iter().any(|(_, f)| *f != base);
    let mut runs = Vec::new();
    for (t, f) in &merged {
        text.push_str(t);
        if any_override {
            runs.push(run_json(t, f, &base));
        }
    }
    let paragraphs = if paragraphs
        .iter()
        .any(|p| p.as_object().is_some_and(|m| !m.is_empty()))
    {
        paragraphs
    } else {
        Vec::new()
    };
    RichText {
        text,
        style,
        runs,
        paragraphs,
    }
}

fn run_json(text: &str, f: &SpanFmt, base: &SpanFmt) -> Value {
    let mut r = Map::new();
    r.insert("text".into(), json!(text));
    if f.size != base.size
        && let Some(s) = f.size
    {
        r.insert("size".into(), json!(round1(s)));
    }
    if f.color != base.color
        && let Some(c) = &f.color
    {
        r.insert("color".into(), json!(c));
    }
    if f.font != base.font
        && let Some(font) = &f.font
    {
        r.insert("font".into(), json!(font));
    }
    for (key, a, b) in [
        ("bold", f.bold, base.bold),
        ("italic", f.italic, base.italic),
        ("underline", f.underline, base.underline),
        ("strikethrough", f.strike, base.strike),
    ] {
        if a.unwrap_or(false) != b.unwrap_or(false) {
            r.insert(key.into(), json!(a.unwrap_or(false)));
        }
    }
    Value::Object(r)
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Unstyled text.
fn plain_rich(text: &str) -> RichText {
    RichText {
        text: text.chars().take(MAX_TEXT_CHARS).collect(),
        ..RichText::default()
    }
}

/// The plain paragraphs of a markup string: tags removed, character references decoded, block
/// tags and `<br>` as line breaks, white space inside a paragraph collapsed.
pub(crate) fn html_text(html: &str) -> String {
    let mut raw = String::new();
    for token in Lexer::new(html) {
        match token {
            Token::Text(t) => raw.push_str(&unescape(t)),
            Token::Start(tag) if tag.name == "br" => raw.push('\n'),
            Token::Start(tag) if matches!(tag.name.as_str(), "p" | "div" | "li") => {
                raw.push('\n');
            }
            Token::End(name) if matches!(name.as_str(), "p" | "div" | "li") => raw.push('\n'),
            _ => {}
        }
        if raw.len() > MAX_TEXT_CHARS * 4 {
            break;
        }
    }
    let lines: Vec<String> = raw
        .split('\n')
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n").chars().take(MAX_TEXT_CHARS).collect()
}

/// Text drawn as `text`/`tspan` nodes: one line per distinct `y`, the first `text` node's font,
/// size and colour as the style.
fn vector_text(node: &Value) -> Option<RichText> {
    let mut lines: Vec<(Option<String>, String)> = Vec::new();
    let mut fmt: Option<SpanFmt> = None;
    let mut stack: Vec<(&Value, usize)> = vec![(node, 0)];
    let mut seen = 0usize;
    // Depth-first in document order: push children reversed.
    while let Some((n, depth)) = stack.pop() {
        seen += 1;
        if seen > 10_000 || depth > 32 {
            break;
        }
        match n.get("nodeType").and_then(Value::as_str) {
            Some("text") if fmt.is_none() => {
                fmt = Some(SpanFmt {
                    font: n
                        .get("font-family")
                        .and_then(Value::as_str)
                        .map(clean_font)
                        .filter(|f| !f.is_empty()),
                    size: n
                        .get("font-size")
                        .and_then(|s| match s {
                            Value::String(s) => s.trim().trim_end_matches("px").trim().parse().ok(),
                            v => v.as_f64(),
                        })
                        .filter(|v: &f64| v.is_finite() && *v > 0.0)
                        .map(|v| v.clamp(1.0, 400.0)),
                    color: n
                        .get("fill")
                        .and_then(Value::as_str)
                        .and_then(|c| color_with(c, None)),
                    bold: n
                        .get("style")
                        .and_then(|s| s.get("fontWeight"))
                        .and_then(Value::as_str)
                        .map(|w| w == "bold"),
                    ..SpanFmt::default()
                });
            }
            Some("tspan") => {
                let y = n.get("y").map(|y| y.to_string());
                let text: String = n
                    .get("children")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                match lines.last_mut() {
                    Some((ly, t)) if *ly == y => t.push_str(&text),
                    _ => lines.push((y, text)),
                }
                continue;
            }
            _ => {}
        }
        if let Some(children) = n.get("children").and_then(Value::as_array) {
            for c in children.iter().rev().filter(|c| c.is_object()) {
                stack.push((c, depth + 1));
            }
        }
    }
    let text: String = lines
        .into_iter()
        .map(|(_, t)| t.trim_end().to_owned())
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(MAX_TEXT_CHARS)
        .collect();
    if text.trim().is_empty() {
        return None;
    }
    Some(assemble(
        vec![(text, fmt.unwrap_or_default())],
        Vec::new(),
        None,
    ))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use coursecraft_course::ValueKind;

    use super::*;

    fn span(text: &str, style: Value) -> Value {
        json!({ "text": text, "style": style })
    }

    fn doc(blocks: Value) -> Value {
        json!({ "kind": "textdata", "type": "acctext", "linkId": "txt__default_obj1",
            "xPos": 10, "yPos": 5, "width": 180, "height": 40, "valign": "center", "wordwrap": true,
            "vartext": { "direction": "horizontal", "blocks": blocks, "defaultBlockStyle": {
                "justification": "left", "lineSpacingRule": "multiple", "lineSpacing": 20,
                "baseSpanStyle": { "fontFamily": "Base Font", "fontSize": 12, "foregroundColor": "#000000",
                    "fontIsBold": false },
                "listStyle": { "listType": "none" } } } })
    }

    fn none() -> HashMap<String, Var> {
        HashMap::new()
    }

    #[test]
    fn runs_paragraphs_alignment_and_spacing() {
        let entry = doc(json!([
            { "spans": [span("Hello ", json!({})), span("world", json!({ "fontIsBold": true, "foregroundColor": "#ff0000" }))],
              "style": { "justification": "center", "spacingBefore": 6, "spacingAfter": 9,
                         "lineSpacingRule": "exactly", "lineSpacing": 18 } },
            { "spans": [span("Second", json!({ "fontSize": 24 }))],
              "style": { "justification": "right", "lineSpacingRule": "multiple", "lineSpacing": 30,
                         "spacingBefore": 3 } }
        ]));
        let t = rich(&entry, None, &none()).unwrap();
        assert_eq!(t.text, "Hello world\nSecond");
        assert_eq!(t.style["font"], "Base Font");
        assert_eq!(t.style["size"], 16.0);
        assert_eq!(t.style["color"], "#000000");
        // The first block's alignment is the box's.
        assert_eq!(t.style["align"], "center");
        assert_eq!(t.runs.len(), 3);
        assert_eq!(
            t.runs[1],
            json!({ "text": "world\n", "bold": true, "color": "#FF0000" })
        );
        assert_eq!(t.runs[2]["size"], 32.0);
        // No space before the first paragraph or after the last.
        assert_eq!(
            t.paragraphs[0],
            json!({ "line_height": { "exactly": 24.0 }, "space_after": 12.0 })
        );
        assert_eq!(
            t.paragraphs[1],
            json!({ "line_spacing": 1.5, "space_before": 4.0 })
        );
        let f = t.fields(&entry, 200.0, 50.0, (0.0, 0.0));
        assert_eq!(f["style"]["valign"], "middle");
        assert_eq!(
            f["style"]["insets"],
            json!({ "left": 10.0, "top": 5.0, "right": 10.0, "bottom": 5.0 })
        );
        assert!(f["style"].get("wrap").is_none());
    }

    #[test]
    fn lists_and_line_breaks_inside_runs() {
        let entry = doc(json!([
            { "spans": [span("One\r\nTwo", json!({}))],
              "style": { "listLevel": 1, "spacingBefore": 6, "spacingAfter": 6,
                         "listStyle": { "listType": "bullet", "bulletChar": 8226 } } },
            { "spans": [span("Three", json!({}))],
              "style": { "listLevel": 2, "listStyle": { "listType": "bullet", "bulletChar": 8211 } } },
            { "spans": [], "style": {} },
            { "spans": [span("Four", json!({}))],
              "style": { "listLevel": 1, "listStyle": { "listType": "numbered", "start": 3 } } }
        ]));
        let t = rich(&entry, None, &none()).unwrap();
        assert_eq!(t.text, "One\nTwo\nThree\n\nFour");
        assert_eq!(t.paragraphs.len(), 5);
        assert_eq!(t.paragraphs[0], json!({ "list": "bullet" }));
        assert_eq!(
            t.paragraphs[1],
            json!({ "list": "bullet", "space_after": 8.0 })
        );
        assert_eq!(
            t.paragraphs[2],
            json!({ "list": "bullet", "level": 1, "bullet": "\u{2013}" })
        );
        assert_eq!(t.paragraphs[3], json!({}));
        assert_eq!(t.paragraphs[4], json!({ "list": "number", "start_at": 3 }));
    }

    #[test]
    fn a_paragraph_mark_before_the_next_block_is_not_a_second_break() {
        let entry = doc(json!([
            { "spans": [span("One ", json!({})), span("more\n", json!({ "fontIsBold": true }))],
              "style": { "listStyle": { "listType": "bullet", "bulletChar": 8226 } } },
            { "spans": [span("Two\n\n", json!({}))], "style": {} },
            { "spans": [span("Three", json!({}))], "style": {} },
            { "spans": [], "style": {} }
        ]));
        let t = rich(&entry, None, &none()).unwrap();
        // Only the last mark goes; a blank line typed inside a block stays.
        assert_eq!(t.text, "One more\nTwo\n\nThree\n");
        assert_eq!(t.paragraphs.len(), 5);
        assert_eq!(t.paragraphs[0], json!({ "list": "bullet" }));
    }

    #[test]
    fn font_names_lose_the_publish_suffix() {
        assert_eq!(clean_font("\"Name Charset0_v1A2B3C\",\"Name\""), "Name");
        assert_eq!(
            clean_font("\"Wide Name Charset0_vAB\",\"Other Charset0_vCD\",\"Wide Name\",\"Other\""),
            "Wide Name"
        );
        assert_eq!(clean_font("Name Charset1_ 615BDC7E3"), "Name");
        assert_eq!(clean_font("Plain"), "Plain");
        assert_eq!(clean_font("\"Name Charset0_vX\""), "Name");
    }

    #[test]
    fn hashed_face_entries_give_way_to_the_plain_family() {
        // A face entry cut short and ending with a style and a hash, then the plain names.
        assert_eq!(
            clean_font(
                "\"Wide NameHeavBold1A2B3C4D\",\"Wide Charset0_vAB\",\"Wide NameHeavy\",\"Wide\""
            ),
            "Wide NameHeavy"
        );
        assert_eq!(clean_font("\"NameBold CharBold9A8B7C6D\",\"Name\""), "Name");
        // Only generated entries: the first loses its hash and style words.
        assert_eq!(clean_font("\"NameBold CharBold9A8B7C6D\""), "Name");
        assert_eq!(clean_font("NameItalic ChaItalicE65B7532"), "Name");
        // Plain names that look a little like a hash stay as they are.
        assert_eq!(clean_font("DECADE"), "DECADE");
        assert_eq!(clean_font("ABCDEF12"), "ABCDEF12");
        assert_eq!(clean_font("\"Name Bold\",\"Other\""), "Name Bold");
    }

    #[test]
    fn markup_text_becomes_plain_paragraphs() {
        let entry = json!({ "type": "vartext",
            "vartext": "<p>First &amp; <b>bold</b></p><p>Second<br/>line</p>" });
        let t = rich(&entry, None, &none()).unwrap();
        assert_eq!(t.text, "First & bold\nSecond\nline");
        assert!(t.runs.is_empty());
    }

    #[test]
    fn vector_text_reads_the_drawn_lines() {
        let paths = json!({ "Lib": { "commandset-4": { "nodeType": "g", "children": [
            { "nodeType": "text", "font-family": "Face Charset1_ 12AB", "font-size": "24px", "fill": "#112233",
              "children": [
                { "nodeType": "tspan", "x": "0", "y": 10, "children": ["Two "] },
                { "nodeType": "tspan", "x": "40", "y": 10, "children": ["words"] },
                { "nodeType": "tspan", "x": "0", "y": 40, "children": ["next"] } ] } ] } } });
        let entry = json!({ "type": "vectortext", "linkId": "x_Review",
            "vectortext": { "pr": { "l": "Lib", "i": 4 } } });
        let t = rich(&entry, Some(&paths), &none()).unwrap();
        assert_eq!(t.text, "Two words\nnext");
        assert_eq!(t.style["font"], "Face");
        assert_eq!(t.style["size"], 24.0);
        assert_eq!(t.style["color"], "#112233");
    }

    #[test]
    fn hidden_text_is_a_description_not_text() {
        let obj = json!({ "id": "o", "textLib": [{ "type": "hiddentext", "linkId": "txt__default_o",
            "vartext": { "blocks": [{ "spans": [{ "text": "Described", "style": {} }] }] } }] });
        assert!(
            own_entry(&obj)
                .and_then(|e| rich(e, None, &none()))
                .is_none()
        );
        assert_eq!(hidden_text(&obj).as_deref(), Some("Described"));
    }

    #[test]
    fn state_entries_are_told_apart_by_their_link_id() {
        let obj = json!({ "id": "obj1", "textLib": [
            { "linkId": "txt__default_Hover_obj1", "vartext": { "blocks": [{ "spans": [{ "text": "H" }] }] } },
            { "linkId": "txt__default_obj1", "vartext": { "blocks": [{ "spans": [{ "text": "N" }] }] } } ] });
        let own = own_entry(&obj).unwrap();
        assert_eq!(rich(own, None, &none()).unwrap().text, "N");
        assert_eq!(entry_state(&obj["textLib"][0], Some("obj1")), "Hover");
        assert_eq!(
            entry_state(
                &json!({ "linkId": "txt__default_Hover_Disabled_obj1" }),
                Some("obj1")
            ),
            "Hover_Disabled"
        );
        assert_eq!(
            entry_state(&json!({ "linkId": "txt_obj1" }), Some("obj1")),
            ""
        );
    }

    #[test]
    fn variable_references_point_at_course_variables() {
        let mut vars = HashMap::new();
        vars.insert(
            "Score Total".to_owned(),
            Var {
                name: "Score_Total".to_owned(),
                kind: ValueKind::Number,
            },
        );
        let entry = doc(
            json!([{ "spans": [span("You have %_playerVars.Score Total% of %_playerVars.Missing%", json!({}))] }]),
        );
        let t = rich(&entry, None, &vars).unwrap();
        assert_eq!(t.text, "You have %Score_Total% of %_playerVars.Missing%");
    }

    #[test]
    fn author_player_and_quiz_references_become_course_references() {
        let mut vars = HashMap::new();
        vars.insert(
            "Topic".to_owned(),
            Var {
                name: "Topic".to_owned(),
                kind: ValueKind::Text,
            },
        );
        let entry = doc(json!([{ "spans": [span(
            "Part %_player.Topic% | %_playerVars.sceneSlideNumber% | %_player.#Topic% | \
             %_player.quiz1.$PercentScore% of %_player.quiz1.$PassPercent% | \
             %_player.Gone% %_player.$LastErrorFeature% %_playerVars.fullScreenMode% 100%",
            json!({})
        )] }]));
        let t = rich(&entry, None, &vars).unwrap();
        assert_eq!(
            t.text,
            "Part %Topic% | %Scene.SlideNumber% | %Topic% | \
             %Course.ScorePercent% of %Quiz.PassingPercent% | \
             %_player.Gone% %_player.$LastErrorFeature% %_playerVars.fullScreenMode% 100%"
        );
    }
}
