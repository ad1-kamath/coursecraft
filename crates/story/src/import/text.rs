//! Rich text: the escaped `Document › Content › Block › Span` documents stored
//! in text, `fmtText` and note fields, turned into CourseCraft text, style,
//! runs and paragraphs (see `docs/formats/story/slides.md`, "Text").

use serde_json::{Map, Value, json};

use super::colors::{Palette, resolve, text_color, to_hex};
use super::values::{elements, inner_document, n, num};
use crate::model::{self, Block, Element, FmtText, Item, ListStyle, P, Span, StyleUpper, raw};

/// Font size unit. Slide coordinates are pixels but font sizes, letter spacing and
/// paragraph spacing are points, drawn at 96 per inch: one point is 4/3 slide px
/// (a 20 pt line has an em of 26.7 px in the published player).
const PT_TO_PX: f64 = 4.0 / 3.0;
/// The model's letter-spacing range.
const MAX_LETTER_SPACING: f64 = 50.0;
/// Most runs kept per text object (the model's own limit is 1000).
const MAX_RUNS: usize = 900;
/// Most characters kept per text object.
const MAX_CHARS: usize = 100_000;

/// The built-in text style levels a master defines (`textStyle@lev`) that
/// CourseCraft keeps as built-in styles of its own.
pub(crate) const STYLE_LEVELS: [&str; 5] = ["P", "H1", "H2", "H3", "H4"];

/// The CourseCraft built-in text style a master style level maps to.
pub(crate) fn builtin_id(level: &str) -> Option<&'static str> {
    match level {
        "P" => Some("normal"),
        "H1" => Some("h1"),
        "H2" => Some("h2"),
        "H3" => Some("h3"),
        "H4" => Some("h4"),
        _ => None,
    }
}

/// Count one slide's master text styles (`styles`) in `sets`.
pub(crate) fn tally_styles(
    sets: &mut Vec<(Vec<MasterTextStyle>, usize)>,
    styles: &[MasterTextStyle],
) {
    if styles.is_empty() {
        return;
    }
    match sets.iter_mut().find(|(s, _)| s.as_slice() == styles) {
        Some((_, n)) => *n = n.saturating_add(1),
        None => sets.push((styles.to_vec(), 1)),
    }
}

/// [`course_text_styles`] for the set most slides use; the first wins a tie.
pub(crate) fn most_used_styles(sets: &[(Vec<MasterTextStyle>, usize)]) -> Vec<Value> {
    let mut best: Option<&(Vec<MasterTextStyle>, usize)> = None;
    for set in sets {
        if best.is_none_or(|b| set.1 > b.1) {
            best = Some(set);
        }
    }
    best.map(|(s, _)| course_text_styles(s)).unwrap_or_default()
}

/// The course's built-in text styles (`text_styles` entries) from one master's
/// styles.
pub(crate) fn course_text_styles(styles: &[MasterTextStyle]) -> Vec<Value> {
    styles
        .iter()
        .filter_map(|s| {
            let id = builtin_id(&s.level)?;
            let (style, paragraphs) = s.style_json();
            let mut m = Map::new();
            m.insert("id".into(), json!(id));
            m.insert("name".into(), json!(s.name));
            m.insert("style".into(), Value::Object(style));
            if let Some(p) = paragraphs {
                m.insert("paragraphs".into(), p);
            }
            Some(Value::Object(m))
        })
        .collect()
}

/// One of a master's built-in text styles (`textStyles › textStyle`): the look
/// a paragraph with that `StyleKey` starts from. Sizes are points as written;
/// the published player draws them unscaled, unlike the sizes in a text
/// document (see [`Fonts::scale`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct MasterTextStyle {
    /// `lev`: `P`, `H1` … `H4`.
    pub(crate) level: String,
    /// `name`, such as "Heading 1".
    pub(crate) name: String,
    /// Resolved family (`+minor` / `+major` already replaced).
    pub(crate) font: Option<String>,
    pub(crate) size_pt: Option<f64>,
    pub(crate) bold: Option<bool>,
    pub(crate) italic: Option<bool>,
    pub(crate) underline: Option<bool>,
    pub(crate) color: Option<String>,
    /// `bStyle@just`, as a CourseCraft `align`.
    pub(crate) align: Option<&'static str>,
    /// `bStyle@spacBef` / `@spacAft`, points.
    pub(crate) space_before_pt: Option<f64>,
    pub(crate) space_after_pt: Option<f64>,
    /// `bStyle@lsRule` / `@lineSp`: the line spacing of the style's paragraphs.
    pub(crate) line: Option<LineRule>,
}

/// A paragraph's line spacing as Storyline stores it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LineRule {
    /// A multiple of single spacing.
    Multiple(f64),
    /// A line height in drawn points.
    Exactly(f64),
    /// At least this line height, in drawn points.
    AtLeast(f64),
}

/// Single spacing as `LineSpacing` stores it (`Single` rows carry 20).
const SINGLE_LINE: f64 = 20.0;

impl LineRule {
    /// The rule from its name and value; `scale` multiplies point values.
    fn read(rule: &str, value: Option<f64>, scale: f64) -> Option<Self> {
        let value = value.filter(|v| v.is_finite() && *v > 0.0 && *v < 1000.0);
        match rule {
            "Single" => Some(Self::Multiple(1.0)),
            "SinglePt5" => Some(Self::Multiple(1.5)),
            "Double" => Some(Self::Multiple(2.0)),
            "Multiple" => value.map(|v| Self::Multiple(v / SINGLE_LINE)),
            "Exactly" => value.map(|v| Self::Exactly(v * scale)),
            "AtLeast" => value.map(|v| Self::AtLeast(v * scale)),
            _ => None,
        }
    }

    /// The paragraph's model field: `line_spacing` (a multiple of the font's row
    /// height), or `line_height` in slide px for a height in points; `None` for
    /// single spacing.
    fn field(self) -> Option<(&'static str, Value)> {
        let px = |pt: f64| (pt * PT_TO_PX * 10.0).round().clamp(10.0, 4000.0) / 10.0;
        match self {
            Self::Multiple(m) => {
                let m = (m.clamp(0.8, 3.0) * 100.0).round() / 100.0;
                ((m - 1.0).abs() >= 0.01).then(|| ("line_spacing", json!(m)))
            }
            Self::Exactly(pt) => Some(("line_height", json!({ "exactly": px(pt) }))),
            Self::AtLeast(pt) => Some(("line_height", json!({ "at_least": px(pt) }))),
        }
    }
}

impl MasterTextStyle {
    /// The style's span look in slide px.
    fn fmt_over(&self, base: &SpanFmt) -> SpanFmt {
        SpanFmt {
            font: self.font.clone().or_else(|| base.font.clone()),
            size: self
                .size_pt
                .map(|s| (s * PT_TO_PX).clamp(1.0, 400.0))
                .or(base.size),
            color: self.color.clone().or_else(|| base.color.clone()),
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            underline: self.underline.or(base.underline),
            ..base.clone()
        }
    }

    /// The style as `NamedTextStyle` JSON fields: `style` (font, size, colour,
    /// bold, italic, underline) and `paragraphs` (spacing), in slide px.
    pub(crate) fn style_json(&self) -> (Map<String, Value>, Option<Value>) {
        let mut s = Map::new();
        if let Some(f) = &self.font {
            s.insert("font".into(), json!(f));
        }
        if let Some(sz) = self.size_pt {
            s.insert(
                "size".into(),
                json!(round1((sz * PT_TO_PX).clamp(1.0, 400.0))),
            );
        }
        if let Some(c) = &self.color {
            s.insert("color".into(), json!(c));
        }
        for (key, v) in [
            ("bold", self.bold),
            ("italic", self.italic),
            ("underline", self.underline),
        ] {
            if v == Some(true) {
                s.insert(key.into(), json!(true));
            }
        }
        let mut p = Map::new();
        for (key, v) in [
            ("space_before", self.space_before_pt),
            ("space_after", self.space_after_pt),
        ] {
            if let Some(v) = v.filter(|v| *v > 0.0) {
                p.insert(key.into(), json!((v * PT_TO_PX).clamp(0.0, 200.0).round()));
            }
        }
        (s, (!p.is_empty()).then_some(Value::Object(p)))
    }
}

/// Theme fonts a `+minor` / `+major` family resolves to.
#[derive(Debug, Clone)]
pub(crate) struct Fonts {
    pub(crate) minor: String,
    pub(crate) major: String,
    /// Factor applied to sizes read from an object's whole-text document (see
    /// [`size_scale`]). Per-paragraph documents are read unscaled.
    pub(crate) scale: f64,
    /// The master's built-in text styles, by level.
    pub(crate) styles: Vec<MasterTextStyle>,
}

impl Default for Fonts {
    fn default() -> Self {
        Self {
            minor: "Open Sans".to_string(),
            major: "Open Sans".to_string(),
            scale: 1.0,
            styles: Vec::new(),
        }
    }
}

impl Fonts {
    pub(crate) fn from_master(master: &Item, palette: &Palette) -> Self {
        let mut fonts = Self::default();
        if let Some(f) = master.first::<model::Fonts>() {
            if let Some(minor) = raw(&f.minor).filter(|s| !s.is_empty()) {
                minor.clone_into(&mut fonts.minor);
            }
            if let Some(major) = raw(&f.major).filter(|s| !s.is_empty()) {
                major.clone_into(&mut fonts.major);
            }
        }
        fonts.styles = master_text_styles(master, palette, &fonts);
        fonts
    }

    /// The master's built-in style for a paragraph `StyleKey` (`P`, `H1` …).
    pub(crate) fn style(&self, level: &str) -> Option<&MasterTextStyle> {
        self.styles.iter().find(|s| s.level == level)
    }

    fn resolve(&self, family: &str) -> String {
        match family {
            "+minor" | "+mn-lt" => self.minor.clone(),
            "+major" | "+mj-lt" => self.major.clone(),
            other => other.to_string(),
        }
    }
}

/// A master's built-in text styles (`textStyles › textStyle`) for the levels in
/// [`STYLE_LEVELS`]. Custom styles share level `P` with "Normal Text"; only the
/// built-in one (`typ` `BuiltIn` or `ModifiedBuiltIn`) is kept per level.
fn master_text_styles(master: &Item, palette: &Palette, fonts: &Fonts) -> Vec<MasterTextStyle> {
    let Some(list) = master.child("textStyles") else {
        return Vec::new();
    };
    let mut out: Vec<MasterTextStyle> = Vec::new();
    for ts in list
        .elements()
        .filter(|e| e.local() == "textStyle")
        .take(64)
    {
        let level = ts.attr("lev").unwrap_or_default();
        let builtin = matches!(ts.attr("typ"), Some("BuiltIn" | "ModifiedBuiltIn"));
        if !builtin || !STYLE_LEVELS.contains(&level) || out.iter().any(|s| s.level == level) {
            continue;
        }
        let b = ts.child("bStyle");
        let sp = b.and_then(|b| b.child("baseSpStl"));
        let flag = |name: &str| match sp.and_then(|s| s.attr(name)) {
            Some("true" | "True") => Some(true),
            Some("false" | "False") => Some(false),
            _ => None,
        };
        out.push(MasterTextStyle {
            level: level.to_string(),
            name: ts
                .attr("name")
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or(level)
                .chars()
                .take(64)
                .collect(),
            font: sp
                .and_then(|s| s.attr("fFam"))
                .filter(|f| !f.is_empty())
                .map(|f| fonts.resolve(f)),
            size_pt: sp
                .and_then(|s| num(s, "fSize"))
                .filter(|v| *v > 0.0 && *v < 1000.0),
            bold: flag("bold"),
            italic: flag("italic"),
            underline: flag("uLine"),
            color: sp
                .and_then(|s| s.child("foreCol"))
                .and_then(|c| resolve(c.items(), palette))
                .map(to_hex),
            align: b.and_then(|b| b.attr("just")).and_then(map_align),
            space_before_pt: b.and_then(|b| num(b, "spacBef")).filter(|v| v.is_finite()),
            space_after_pt: b.and_then(|b| num(b, "spacAft")).filter(|v| v.is_finite()),
            line: b.and_then(|b| {
                LineRule::read(b.attr("lsRule").unwrap_or_default(), num(b, "lineSp"), 1.0)
            }),
        });
    }
    out
}

/// Text converted for one object.
#[derive(Debug, Clone, Default)]
pub(crate) struct RichText {
    pub(crate) text: String,
    /// The object's base `TextStyle` as JSON fields (font, size, color, bold, align…).
    pub(crate) style: Map<String, Value>,
    pub(crate) runs: Vec<Value>,
    pub(crate) paragraphs: Vec<Value>,
    /// The first paragraph's `StyleKey` when it names a master style
    /// ([`STYLE_LEVELS`]), such as `H1`.
    pub(crate) style_key: Option<String>,
}

impl RichText {
    pub(crate) fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// Span formatting as read, before it is split into a base style and run overrides.
#[derive(Debug, Clone, Default, PartialEq)]
struct SpanFmt {
    font: Option<String>,
    size: Option<f64>,
    color: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    /// Extra space after each letter, slide px.
    spacing: Option<f64>,
}

fn bool_attr(style: &Item, name: &str) -> Option<bool> {
    match style.attr(name)? {
        "True" | "true" => Some(true),
        "False" | "false" => Some(false),
        _ => None,
    }
}

/// A span's look: `Style` on a span, `BaseSpanStyle` in a block's style. Both carry the
/// same attributes, so they are read by name.
fn read_span_fmt(
    style: Option<&Item>,
    base: &SpanFmt,
    palette: &Palette,
    fonts: &Fonts,
    scale: f64,
) -> SpanFmt {
    let mut f = base.clone();
    let Some(style) = style else { return f };
    if let Some(family) = style.attr("FontFamily").filter(|s| !s.is_empty()) {
        f.font = Some(fonts.resolve(family));
    }
    if let Some(size) = num(style, "FontSize").filter(|s| *s > 0.0) {
        f.size = Some((size * PT_TO_PX * scale).clamp(1.0, 400.0));
    }
    if let Some(c) = style
        .attr("ForegroundColor")
        .and_then(|c| text_color(c, palette))
    {
        f.color = Some(to_hex(c));
    }
    f.bold = bool_attr(style, "FontIsBold").or(f.bold);
    f.italic = bool_attr(style, "FontIsItalic").or(f.italic);
    f.underline = bool_attr(style, "FontIsUnderline").or(f.underline);
    f.strike = bool_attr(style, "FontIsStrikeout").or(f.strike);
    if let Some(sp) = num(style, "Spacing").filter(|v| v.is_finite()) {
        let px = round1((sp * PT_TO_PX * scale).clamp(-5.0, MAX_LETTER_SPACING));
        f.spacing = (px != 0.0).then_some(px);
    }
    f
}

/// Read the escaped document held in a `text`, `fmtText` or `note` field's text.
/// `None` when the field holds no document.
pub(crate) fn read(field: &str, palette: &Palette, fonts: &Fonts) -> Option<RichText> {
    read_on(field, palette, fonts, &Map::new(), true)
}

/// [`read`], with `base` (font, size, colour, bold) in place of the theme's
/// default look for text that sets none: the look a layout placeholder gives.
/// `normal_paragraphs`: paragraphs without a text style take Normal Text's line
/// and paragraph spacing, as in text boxes; a drawn shape's text does not.
pub(crate) fn read_on(
    field: &str,
    palette: &Palette,
    fonts: &Fonts,
    base: &Map<String, Value>,
    normal_paragraphs: bool,
) -> Option<RichText> {
    let doc = inner_document(field)?;
    let content = content_of(&doc)?;
    Some(read_contents(
        &[content],
        palette,
        fonts,
        fonts.scale,
        false,
        base,
        normal_paragraphs,
    ))
}

/// The text look a layout placeholder gives text typed into it (`defaults@font`,
/// `@sz` in points, `foreClr`), as base-style fields. Unset values are left out.
pub(crate) fn defaults_style(
    defaults: &Item,
    palette: &Palette,
    fonts: &Fonts,
) -> Map<String, Value> {
    let mut m = Map::new();
    if let Some(family) = defaults.attr("font").filter(|s| !s.is_empty()) {
        m.insert("font".into(), json!(fonts.resolve(family)));
    }
    if let Some(size) = num(defaults, "sz").filter(|s| *s > 0.0) {
        let px = (size * PT_TO_PX * fonts.scale).clamp(1.0, 400.0);
        m.insert("size".into(), json!(round1(px)));
    }
    if let Some(c) = defaults
        .child("foreClr")
        .and_then(|c| resolve(c.items(), palette))
    {
        m.insert("color".into(), json!(to_hex(c)));
    }
    m
}

/// Read an object's text from its paragraph list (`parLst › p › fmtText`), one
/// document per paragraph, on `base` as [`read_on`]. These carry the sizes the
/// published player uses; the whole-text document can lag behind them after a
/// slide resize. `None` unless every paragraph has a readable document.
pub(crate) fn read_paragraphs_on(
    par_lst: &Item,
    palette: &Palette,
    fonts: &Fonts,
    base: &Map<String, Value>,
    normal_paragraphs: bool,
) -> Option<RichText> {
    // The list is not always in reading order: `start` is the paragraph's first
    // character in the text.
    let mut ps: Vec<&P> = par_lst.all::<P>().take(2_000).collect();
    ps.sort_by_key(|p| {
        raw(&p.start)
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
    });
    let mut docs = Vec::new();
    for p in ps {
        docs.push(inner_document(&p.first::<FmtText>()?.text())?);
    }
    let contents: Vec<&Item> = docs.iter().map(content_of).collect::<Option<_>>()?;
    if contents.is_empty() {
        return None;
    }
    Some(read_contents(
        &contents,
        palette,
        fonts,
        1.0,
        true,
        base,
        normal_paragraphs,
    ))
}

/// How much bigger the paragraph documents' font sizes are than the whole-text
/// document's, read from the objects under `root` that carry both. Applied to
/// objects that have only the whole-text document. `None` when no object carries
/// both or the objects disagree.
pub(crate) fn size_scale<'a>(roots: impl IntoIterator<Item = &'a Item>) -> Option<f64> {
    let mut ratios: Vec<f64> = Vec::new();
    for root in roots {
        collect_ratios(root, 0, &mut ratios);
    }
    let first = *ratios.first()?;
    let agree = ratios.iter().filter(|r| (*r - first).abs() < 0.02).count();
    // Most objects must agree; a few hand-edited ones may differ.
    (agree.saturating_mul(10) >= ratios.len().saturating_mul(8) && (0.25..=8.0).contains(&first))
        .then_some(first)
}

fn collect_ratios(el: &Item, depth: usize, out: &mut Vec<f64>) {
    if depth > 64 || out.len() >= 500 {
        return;
    }
    if let (Some(t), Some(pl)) = (el.child("text"), el.child("parLst"))
        && let Some(a) = first_size(&t.text())
        && let Some(b) = pl
            .first::<P>()
            .and_then(|p| p.first::<FmtText>())
            .and_then(|f| first_size(&f.text()))
    {
        out.push(b / a);
    }
    for c in el.elements() {
        collect_ratios(c, depth.saturating_add(1), out);
    }
}

fn first_size(field: &str) -> Option<f64> {
    let doc = inner_document(field)?;
    let block = content_of(&doc)?.first::<Block>()?;
    block
        .all::<Span>()
        .find_map(|s| span_style(s).and_then(|st| num(st, "FontSize")))
        .filter(|s| *s > 0.0)
}

fn span_style(span: &Span) -> Option<&Item> {
    elements(&span.children).find(|e| e.local() == "Style")
}

fn content_of(doc: &Item) -> Option<&Item> {
    if doc.local() == "Content" {
        Some(doc)
    } else {
        doc.child("Content")
    }
}

/// `one_paragraph_each`: each content is one paragraph of a paragraph list, whose
/// document can end with the paragraph's own break (a trailing line break and an
/// empty block); those are dropped so paragraphs are not followed by blank lines.
fn read_contents(
    contents: &[&Item],
    palette: &Palette,
    fonts: &Fonts,
    scale: f64,
    one_paragraph_each: bool,
    base: &Map<String, Value>,
    normal_paragraphs: bool,
) -> RichText {
    let text = |key: &str| base.get(key).and_then(Value::as_str).map(str::to_string);
    let fallback = SpanFmt {
        font: Some(fonts.minor.clone()),
        size: Some((18.0 * PT_TO_PX).round()),
        color: Some(to_hex(palette.text())),
        ..SpanFmt::default()
    };
    // Paragraphs without a `StyleKey` are "Normal Text" (`P`).
    let normal = fonts
        .style("P")
        .map_or_else(|| fallback.clone(), |p| p.fmt_over(&fallback));
    let default_fmt = SpanFmt {
        font: text("font").or(normal.font.clone()),
        size: base.get("size").and_then(Value::as_f64).or(normal.size),
        color: text("color").or(normal.color.clone()),
        bold: base.get("bold").and_then(Value::as_bool).or(normal.bold),
        italic: normal.italic,
        underline: normal.underline,
        ..SpanFmt::default()
    };
    let mut style_key: Option<String> = None;

    let mut pieces: Vec<(String, SpanFmt)> = Vec::new();
    let mut paragraphs: Vec<Value> = Vec::new();
    let mut align: Option<&'static str> = None;
    let mut chars = 0usize;
    let mut blocks: Vec<&Block> = Vec::new();
    let mut last_blocks: Vec<usize> = Vec::new();
    for c in contents {
        let mut own: Vec<&Block> = c.all::<Block>().collect();
        if one_paragraph_each {
            while own.len() > 1 && own.last().is_some_and(|b| is_empty_block(b)) {
                own.pop();
            }
        }
        blocks.extend(own);
        last_blocks.push(blocks.len().saturating_sub(1));
    }
    let block_count = blocks.len();
    for (bi, block) in blocks.into_iter().enumerate() {
        if bi > 0 {
            pieces.push((
                "\n".to_string(),
                pieces.last().map(|p| p.1.clone()).unwrap_or_default(),
            ));
        }
        let bstyle = block.first::<StyleUpper>();
        let named = bstyle
            .and_then(|s| raw(&s.style_key))
            .filter(|k| STYLE_LEVELS.contains(k))
            .and_then(|k| fonts.style(k));
        let block_base = named.map_or_else(|| default_fmt.clone(), |s| s.fmt_over(&default_fmt));
        let para_base = read_span_fmt(
            bstyle.and_then(|s| elements(&s.children).find(|e| e.local() == "BaseSpanStyle")),
            &block_base,
            palette,
            fonts,
            scale,
        );
        if bi == 0 {
            // The paragraph's own justification, else (without a text style of
            // its own) its layout placeholder's sample text's, else its text
            // style's: a section title typed into a centred placeholder centres.
            let placeholder_align = || {
                bstyle
                    .and_then(|s| raw(&s.style_key))
                    .is_none()
                    .then(|| match base.get("align").and_then(Value::as_str) {
                        Some("left") => Some("left"),
                        Some("center") => Some("center"),
                        Some("right") => Some("right"),
                        Some("justify") => Some("justify"),
                        _ => None,
                    })
                    .flatten()
            };
            align = bstyle
                .and_then(|s| raw(&s.justification))
                .and_then(map_align)
                .or_else(placeholder_align)
                .or_else(|| match bstyle.and_then(|s| raw(&s.style_key)) {
                    Some(k) => named
                        .filter(|_| STYLE_LEVELS.contains(&k))
                        .and_then(|n| n.align),
                    None => fonts.style("P").and_then(|p| p.align),
                });
            // A paragraph without a `StyleKey` is "Normal Text".
            style_key = match bstyle.and_then(|s| raw(&s.style_key)) {
                Some(k) => STYLE_LEVELS.contains(&k).then(|| k.to_string()),
                None => fonts.style("P").map(|_| "P".to_string()),
            };
        }
        let para_style = named.or_else(|| {
            bstyle
                .and_then(|s| raw(&s.style_key))
                .is_none()
                .then(|| fonts.style("P"))
                .flatten()
        });
        // A drawn shape's paragraphs take Normal Text's spaces but keep single
        // spacing; a text style named on the paragraph applies in full.
        let style_line = normal_paragraphs || named.is_some();
        let paragraph = read_paragraph(
            bstyle,
            scale,
            para_style,
            (bi == 0, bi + 1 == block_count),
            style_line,
        );
        let pieces_before = pieces.len();
        let ends_paragraph = one_paragraph_each && last_blocks.contains(&bi);
        // A drawn shape's block that names a text style or a line rule of its own
        // ends like a text box's; a plain one keeps its trailing break.
        let ends_like_text_box = normal_paragraphs
            || bstyle.is_some_and(|s| {
                raw(&s.style_key).is_some() || raw(&s.line_spacing_rule).is_some()
            });
        let has_text = |s: &&Span| raw(&s.text).is_some_and(|t| !t.is_empty());
        let last_span = block.all::<Span>().filter(has_text).count();
        let mut prev_ends_break = false;
        for (si, span) in block.all::<Span>().filter(has_text).enumerate() {
            let mut text = raw(&span.text).unwrap_or_default();
            let after_break =
                std::mem::replace(&mut prev_ends_break, text.ends_with(['\n', '\r', '\u{b}']));
            // A break ending a paragraph's text is the paragraph's own end in a
            // text box, drawn as no extra line; a plain block in a drawn shape
            // draws it as an empty line. A span holding only that break is an
            // empty line in both when it is the paragraph's only text, or when it
            // carries a look of its own and the text before it does not already end
            // in a break (which draws that empty line itself); a bare one after the
            // text is only the paragraph's end.
            if si + 1 == last_span
                && (ends_paragraph || (ends_like_text_box && bi + 1 < block_count))
            {
                let trimmed = text.trim_end_matches(['\n', '\r', '\u{b}']);
                let plain_end = si > 0 && (after_break || span_style(span).is_none());
                if ends_paragraph || !trimmed.is_empty() || plain_end {
                    text = trimmed;
                }
            }
            if text.is_empty() || chars >= MAX_CHARS {
                continue;
            }
            chars = chars.saturating_add(text.chars().count());
            let fmt = read_span_fmt(span_style(span), &para_base, palette, fonts, scale);
            pieces.push((normalize_breaks(text), fmt));
        }
        // Breaks inside the block start lines the model holds as paragraphs of
        // their own. They take the block's look, but the block's space before
        // stays on its first line and its space after on its last, and a line
        // that a break starts in a list item carries no marker of its own.
        let breaks = pieces
            .iter()
            .skip(pieces_before)
            .map(|(t, _)| t.matches('\n').count())
            .sum::<usize>()
            .min(MAX_CHARS);
        if breaks == 0 {
            paragraphs.push(paragraph);
        } else {
            let without = |keys: &[&str]| {
                let mut p = paragraph.clone();
                if let Value::Object(m) = &mut p {
                    for k in keys {
                        m.remove(*k);
                    }
                }
                p
            };
            let first = without(&["space_after"]);
            let middle = without(&["space_before", "space_after", "list", "level"]);
            let last = without(&["space_before", "list", "level"]);
            paragraphs.push(first);
            paragraphs.extend(std::iter::repeat_n(middle, breaks - 1));
            paragraphs.push(last);
        }
    }
    if pieces.is_empty() {
        return RichText::default();
    }
    RichText {
        style_key,
        ..assemble(pieces, paragraphs, align)
    }
}

fn is_empty_block(b: &Block) -> bool {
    b.all::<Span>()
        .all(|s| raw(&s.text).is_none_or(str::is_empty))
}

/// Vertical tabs and carriage returns inside spans become paragraph-internal breaks
/// the model can hold.
fn normalize_breaks(text: &str) -> String {
    text.replace("\r\n", "\n").replace(['\r', '\u{b}'], "\n")
}

fn map_align(j: &str) -> Option<&'static str> {
    match j {
        "Center" => Some("center"),
        "Right" => Some("right"),
        "Justify" => Some("justify"),
        "Left" => Some("left"),
        _ => None,
    }
}

/// A paragraph's list, line spacing and spaces: the block's own, else those of its
/// master text style (`named`, points as written). Text boxes ignore the space
/// before their first paragraph and after their last, as the published player does.
/// `style_line`: whether the master style's line spacing applies (not to a drawn
/// shape's Normal Text, which keeps single spacing).
fn read_paragraph(
    style: Option<&StyleUpper>,
    scale: f64,
    named: Option<&MasterTextStyle>,
    (first, last): (bool, bool),
    style_line: bool,
) -> Value {
    let mut p = Map::new();
    let own_line = style.and_then(|s| {
        LineRule::read(
            raw(&s.line_spacing_rule).unwrap_or_default(),
            n(&s.line_spacing),
            scale,
        )
    });
    if let Some(m) = own_line
        .or_else(|| named.filter(|_| style_line).and_then(|n| n.line))
        .and_then(LineRule::field)
    {
        p.insert(m.0.into(), m.1);
    }
    for (own, master, key) in [
        (
            style.and_then(|s| n(&s.spacing_before)),
            named.and_then(|n| n.space_before_pt),
            "space_before",
        ),
        (
            style.and_then(|s| n(&s.spacing_after)),
            named.and_then(|n| n.space_after_pt),
            "space_after",
        ),
    ] {
        if (first && key == "space_before") || (last && key == "space_after") {
            continue;
        }
        let pt = own.map(|v| v * scale).or(master);
        if let Some(v) = pt.filter(|v| v.is_finite() && *v > 0.0) {
            p.insert(key.into(), json!((v * PT_TO_PX).clamp(0.0, 200.0).round()));
        }
    }
    let Some(style) = style else {
        return Value::Object(p);
    };
    if let Some(list) = style.first::<ListStyle>() {
        match raw(&list.list_type).unwrap_or("None") {
            "None" => {}
            "Bullet" => {
                p.insert("list".into(), json!("bullet"));
            }
            _ => {
                p.insert("list".into(), json!("number"));
            }
        }
    }
    if p.contains_key("list")
        && let Some(level) = n(&style.list_level)
    {
        let level = level.clamp(0.0, 4.0) as u8;
        if level > 0 {
            p.insert("level".into(), json!(level));
        }
    }
    Value::Object(p)
}

/// Merge neighbouring pieces with equal formatting, pick the base style from the
/// first piece, and write every difference from it as run overrides.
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
    if merged.len() > MAX_RUNS {
        // Too many runs to keep: fold the tail into the last kept run.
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
    if base.bold == Some(true) {
        style.insert("bold".into(), json!(true));
    }
    if base.italic == Some(true) {
        style.insert("italic".into(), json!(true));
    }
    if base.underline == Some(true) {
        style.insert("underline".into(), json!(true));
    }
    if let Some(sp) = base.spacing {
        style.insert("letter_spacing".into(), json!(sp));
    }
    if let Some(a) = align {
        style.insert("align".into(), json!(a));
    }

    let mut text = String::new();
    let mut runs = Vec::with_capacity(merged.len());
    let any_override = merged.iter().any(|(_, f)| *f != base);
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
        style_key: None,
    }
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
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
    if f.spacing != base.spacing {
        r.insert("letter_spacing".into(), json!(f.spacing.unwrap_or(0.0)));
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

/// The plain text of a notes document, paragraphs joined by newlines.
pub(crate) fn plain_notes(field: &str) -> String {
    let Some(doc) = inner_document(field) else {
        return field.trim().to_string();
    };
    let Some(content) = content_of(&doc) else {
        return String::new();
    };
    let mut out = String::new();
    for (i, block) in content.all::<Block>().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        for span in block.all::<Span>() {
            out.push_str(raw(&span.text).unwrap_or_default());
        }
    }
    let trimmed = out.trim();
    trimmed.chars().take(MAX_CHARS).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::{Fonts, course_text_styles, read, read_paragraphs_on, size_scale};
    use crate::import::colors::Palette;
    use crate::model::parse_document as parse;
    use serde_json::Map;

    fn esc(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }

    fn span(text: &str, size: u32) -> String {
        format!(
            r#"<Block><Span Text="{text}"><Style FontFamily="Montserrat ExtraBold" FontSize="{size}" FontIsBold="False" /></Span></Block>"#
        )
    }

    /// A text box whose whole-text document is at half the paragraph sizes, as it is
    /// in projects whose slides were enlarged.
    fn text_box(with_paragraphs: bool) -> String {
        let whole = esc(&format!(
            "<Document><Content>{}{}</Content></Document>",
            span("One", 16),
            span("Two", 10)
        ));
        let paragraphs = if with_paragraphs {
            format!(
                "<parLst><p><fmtText>{}</fmtText></p><p><fmtText>{}</fmtText></p></parLst>",
                esc(&format!("<Content>{}</Content>", span("One", 32))),
                esc(&format!("<Content>{}</Content>", span("Two", 20)))
            )
        } else {
            "<parLst />".to_string()
        };
        format!("<textBox><text>{whole}</text>{paragraphs}</textBox>")
    }

    #[test]
    fn paragraph_documents_give_the_sizes_and_scale_the_rest() {
        let el = parse(text_box(true).as_bytes()).unwrap();
        let fonts = Fonts::default();
        let t = read_paragraphs_on(
            el.child("parLst").unwrap(),
            &Palette::default(),
            &fonts,
            &Map::new(),
            true,
        )
        .unwrap();
        assert_eq!(t.text, "One\nTwo");
        // Points drawn at 4/3 px each.
        assert_eq!(t.style["size"], 42.7);
        assert_eq!(t.runs[1]["size"], 26.7);

        let scale = size_scale([&el]).unwrap();
        assert!((scale - 2.0).abs() < 1e-9);
        let lone = parse(text_box(false).as_bytes()).unwrap();
        assert_eq!(
            size_scale([&lone]),
            None,
            "no object carries both documents"
        );
        let scaled = Fonts { scale, ..fonts };
        let t = read(
            &lone.child("text").unwrap().text(),
            &Palette::default(),
            &scaled,
        )
        .unwrap();
        assert_eq!(t.style["size"], 42.7);
    }

    /// A master with Arial / Arial Black theme fonts and three built-in styles.
    fn master_fonts() -> Fonts {
        let master = parse(
            br#"<master><fonts name="T" major="Arial Black" minor="Arial" /><textStyles>
<textStyle name="Normal Text" lev="P" typ="ModifiedBuiltIn"><bStyle just="Left" spacBef="6" spacAft="6"><baseSpStl fFam="+minor" fSize="20" bold="false"><foreCol><srgbClr val="111111" /></foreCol></baseSpStl></bStyle></textStyle>
<textStyle name="Heading 1" lev="H1" typ="BuiltIn"><bStyle spacBef="16" spacAft="8"><baseSpStl fFam="+major" fSize="24" bold="false" /></bStyle></textStyle>
<textStyle name="Button" lev="P" typ="ModifiedCustom"><bStyle><baseSpStl fFam="+major" fSize="22" bold="true" /></bStyle></textStyle>
</textStyles></master>"#,
        )
        .unwrap();
        Fonts::from_master(&master, &Palette::default())
    }

    fn doc(blocks: &str) -> String {
        format!("<Document><Content>{blocks}</Content></Document>")
    }

    #[test]
    fn style_keys_start_from_the_master_styles_and_sizes_set_on_spans_scale() {
        let fonts = Fonts {
            scale: 2.0,
            ..master_fonts()
        };
        assert_eq!(
            fonts.styles.len(),
            2,
            "the custom P style is not the built-in one"
        );
        // A heading paragraph: the style's font, the span's size doubled.
        let t = read(
            &doc(r#"<Block><Style StyleKey="H1" /><Span Text="Title"><Style FontSize="27.5" /></Span></Block>"#),
            &Palette::default(),
            &fonts,
        )
        .unwrap();
        assert_eq!(t.style["font"], "Arial Black");
        assert_eq!(t.style["size"], 73.3, "27.5 pt × 2 at 4/3 px");
        assert_eq!(t.style_key.as_deref(), Some("H1"));
        // A heading span without a size of its own takes the style's, unscaled.
        let t = read(
            &doc(r#"<Block><Style StyleKey="H1" /><Span Text="X"><Style /></Span></Block>"#),
            &Palette::default(),
            &fonts,
        )
        .unwrap();
        assert_eq!(t.style["size"], 32.0, "24 pt, not scaled");
        // A paragraph without a key is Normal Text: its font, size, colour and alignment.
        let t = read(
            &doc(r#"<Block><Span Text="Body"><Style FontIsBold="True" /></Span></Block>"#),
            &Palette::default(),
            &fonts,
        )
        .unwrap();
        assert_eq!(t.style["font"], "Arial");
        assert_eq!(t.style["size"], 26.7);
        assert_eq!(t.style["color"], "#111111");
        assert_eq!(t.style["align"], "left");
        assert_eq!(t.style["bold"], true);
        assert_eq!(t.style_key.as_deref(), Some("P"));
    }

    #[test]
    fn master_styles_become_the_built_in_text_styles() {
        let list = course_text_styles(&master_fonts().styles);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["id"], "normal");
        assert_eq!(list[0]["name"], "Normal Text");
        assert_eq!(list[1]["id"], "h1");
        assert_eq!(list[1]["style"]["font"], "Arial Black");
        assert_eq!(list[1]["style"]["size"], 32.0);
        assert_eq!(list[1]["paragraphs"]["space_before"], 21.0);
        assert_eq!(list[1]["paragraphs"]["space_after"], 11.0);
    }
}
