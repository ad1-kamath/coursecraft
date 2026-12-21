//! Text body, paragraph, list, hyperlink, and speaker notes extraction for PPTX.

use std::collections::{HashMap, HashSet};

use coursecraft_course::{
    Align, Autofit, Baseline, Color, FillStyle, Glow, Link, ListKind, NumberScheme, Object,
    ObjectKind, Outline, Paragraph, Shadow, ShapeKind, Slide, TabStop, TabStopKind, TextCaps,
    TextRun, TextStyle, UnderlineStyle, VAlign, is_valid_link_url,
};

use crate::archive::Relationship;
use crate::master_layout::SlideLayout;
use crate::theme::{ThemePalette, resolve_first_color_child, resolve_solid_fill};
use crate::xml_tree::XmlNode;
use crate::{ReportItem, SkipKind};

/// Extracted text information from `<p:txBody>`.
pub(crate) struct ExtractedText {
    pub(crate) text: String,
    pub(crate) style: TextStyle,
    pub(crate) runs: Vec<TextRun>,
    pub(crate) paragraphs: Vec<Paragraph>,
    pub(crate) autofit: Autofit,
    pub(crate) has_text: bool,
    /// Bullets whose symbol-font character had no mapping and became `•`.
    pub(crate) replaced_bullets: usize,
}

/// What link resolution needs while reading one slide's text.
#[derive(Clone, Copy)]
pub(crate) struct TextLinkContext<'a> {
    pub(crate) slide_rels: &'a HashMap<String, Relationship>,
    pub(crate) slide_parts: &'a HashMap<String, String>,
}

/// Inherited `bodyPr` and `lstStyle`/`txStyles` nodes for text extraction.
#[derive(Default)]
pub(crate) struct TextInheritance {
    pub(crate) body_pr: Vec<XmlNode>,
    pub(crate) lst_styles: Vec<XmlNode>,
}

/// Extracted shape geometry, fill and outline information.
pub(crate) struct ExtractedShape {
    pub(crate) kind: Option<ShapeKind>,
    pub(crate) fill: Option<Color>,
    pub(crate) fill_style: Option<FillStyle>,
    pub(crate) outline: Option<Outline>,
    pub(crate) adjust: Vec<f32>,
    pub(crate) is_custom: bool,
    pub(crate) shadow: Option<Shadow>,
    pub(crate) glow: Option<Glow>,
    /// `a:effectLst/a:softEdge` in slide pixels.
    pub(crate) soft_edge: Option<f32>,
    /// `a:effectLst/a:reflection`.
    pub(crate) reflection: Option<coursecraft_course::Reflection>,
    /// `a:scene3d` / `a:sp3d`, best effort.
    pub(crate) effect_3d: Option<coursecraft_course::Effect3d>,
}

/// Extract notes body text from a notes slide XML document.
pub(crate) fn extract_notes_body(tree: &XmlNode, layout: SlideLayout) -> Option<String> {
    for sp in tree.children_named("sp").chain(
        tree.find_descendant("spTree")
            .into_iter()
            .flat_map(|t| t.children_named("sp")),
    ) {
        if let Some(nv) = sp.child("nvSpPr")
            && let Some(nv_pr) = nv.child("nvPr")
            && let Some(ph) = nv_pr.child("ph")
            && ph.attr("type").is_some_and(|t| t == "body")
            && let Some(tx_body) = sp.child("txBody")
        {
            let default_theme = ThemePalette::default();
            let text_info = extract_text_runs(tx_body, layout, None, &default_theme, None);
            let trimmed = text_info.text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

#[derive(Default)]
struct RunDefaults {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strikethrough: Option<bool>,
    baseline: Option<Baseline>,
    size: Option<f32>,
    color: Option<Color>,
    font: Option<String>,
    highlight: Option<Color>,
    shadow: Option<bool>,
    caps: Option<TextCaps>,
    underline_style: Option<UnderlineStyle>,
    underline_color: Option<Color>,
}

fn parse_run_props(
    r_pr: &XmlNode,
    layout: SlideLayout,
    theme: &ThemePalette,
    out: &mut RunDefaults,
) {
    if out.font.is_none()
        && let Some(typeface) = r_pr
            .child("latin")
            .and_then(|latin| latin.attr("typeface"))
            .map(str::trim)
            .filter(|name| !name.is_empty())
    {
        out.font = Some(typeface.to_string());
    }
    if out.bold.is_none()
        && let Some(b) = r_pr.attr("b")
    {
        out.bold = Some(b == "1" || b == "true");
    }
    if out.italic.is_none()
        && let Some(i) = r_pr.attr("i")
    {
        out.italic = Some(i == "1" || i == "true");
    }
    if out.underline.is_none()
        && let Some(u) = r_pr.attr("u")
    {
        if u == "none" {
            out.underline = Some(false);
        } else {
            out.underline = Some(true);
            if out.underline_style.is_none() {
                out.underline_style = match u {
                    "sng" | "words" => Some(UnderlineStyle::Single),
                    "dbl" => Some(UnderlineStyle::Double),
                    "dotted" | "dottedHeavy" => Some(UnderlineStyle::Dotted),
                    "dash" | "dashHeavy" | "dashLong" | "dashLongHeavy" | "dotDash"
                    | "dotDotDash" => Some(UnderlineStyle::Dashed),
                    "heavy" => Some(UnderlineStyle::Thick),
                    "wavy" | "wavyHeavy" | "wavyDbl" => Some(UnderlineStyle::Wavy),
                    _ => None,
                };
            }
        }
    }
    if out.underline_color.is_none()
        && let Some(u_fill) = r_pr.child("uFill")
        && let Some(col) = resolve_solid_fill(u_fill, theme)
    {
        out.underline_color = Some(col);
    }
    if out.caps.is_none()
        && let Some(cap) = r_pr.attr("cap")
    {
        out.caps = match cap {
            "all" => Some(TextCaps::AllCaps),
            "small" => Some(TextCaps::SmallCaps),
            "none" => Some(TextCaps::None),
            _ => None,
        };
    }
    if out.strikethrough.is_none()
        && let Some(strike) = r_pr.attr("strike")
    {
        out.strikethrough = Some(strike != "noStrike");
    }
    if out.baseline.is_none()
        && let Some(base_str) = r_pr.attr("baseline")
        && let Ok(val) = base_str.trim().parse::<f64>()
        && val.is_finite()
    {
        out.baseline = Some(if val > 0.0 {
            Baseline::Superscript
        } else if val < 0.0 {
            Baseline::Subscript
        } else {
            Baseline::Normal
        });
    }
    if out.size.is_none()
        && let Some(sz_str) = r_pr.attr("sz")
        && let Ok(sz_val) = sz_str.trim().parse::<f64>()
    {
        let pt = sz_val / 100.0;
        let px = (pt * (4.0 / 3.0) * layout.font_scale()).clamp(1.0, 400.0);
        if pt > 0.0 && px.is_finite() {
            out.size = Some(px as f32);
        }
    }
    if out.color.is_none()
        && let Some(col) = resolve_solid_fill(r_pr, theme)
    {
        out.color = Some(col);
    }
    if out.highlight.is_none()
        && let Some(highlight) = r_pr.child("highlight")
        && let Some(col) = resolve_first_color_child(highlight, theme)
    {
        out.highlight = Some(col);
    }
    if out.shadow.is_none()
        && r_pr
            .child("effectLst")
            .is_some_and(|effects| effects.child("outerShdw").is_some())
    {
        out.shadow = Some(true);
    }
}

fn lvl_p_pr_name(level: u8) -> &'static str {
    match level {
        0 => "lvl1pPr",
        1 => "lvl2pPr",
        2 => "lvl3pPr",
        3 => "lvl4pPr",
        4 => "lvl5pPr",
        5 => "lvl6pPr",
        6 => "lvl7pPr",
        7 => "lvl8pPr",
        _ => "lvl9pPr",
    }
}

struct BodyProps {
    valign: VAlign,
    autofit: Autofit,
    wrap: bool,
    insets: Option<coursecraft_course::TextInsets>,
    direction: coursecraft_course::TextDirection,
    columns: u8,
    column_gap: Option<f32>,
}

/// Extract text runs and styling from `<p:txBody>`.
fn extract_body_props(
    tx_body: &XmlNode,
    layout: SlideLayout,
    inheritance: Option<&TextInheritance>,
) -> BodyProps {
    let mut valign = VAlign::Top;
    let mut autofit = Autofit::None;
    let mut wrap = true;
    let mut insets: Option<coursecraft_course::TextInsets> = None;
    let mut direction = coursecraft_course::TextDirection::Horizontal;
    let mut columns: u8 = 1;
    let mut column_gap: Option<f32> = None;
    let mut found_anchor = false;
    let mut found_autofit = false;
    let mut found_wrap = false;
    let mut found_insets = false;
    let mut found_dir = false;
    let mut found_cols = false;
    let mut found_col_gap = false;
    for body_pr in tx_body
        .child("bodyPr")
        .into_iter()
        .chain(inheritance.into_iter().flat_map(|inh| inh.body_pr.iter()))
    {
        if !found_anchor && let Some(anchor) = body_pr.attr("anchor") {
            valign = match anchor {
                "ctr" => VAlign::Middle,
                "b" => VAlign::Bottom,
                _ => VAlign::Top,
            };
            found_anchor = true;
        }
        if !found_autofit && body_pr.child("normAutofit").is_some() {
            autofit = Autofit::Shrink;
            found_autofit = true;
        }
        if !found_wrap && let Some(w) = body_pr.attr("wrap") {
            wrap = w != "none";
            found_wrap = true;
        }
        if !found_insets
            && (body_pr.attr("lIns").is_some()
                || body_pr.attr("tIns").is_some()
                || body_pr.attr("rIns").is_some()
                || body_pr.attr("bIns").is_some())
        {
            let emu_to_px = |attr_name: &str, default_emu: f64| -> f32 {
                let emu = body_pr
                    .attr(attr_name)
                    .and_then(|v| v.trim().parse::<f64>().ok())
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .unwrap_or(default_emu);
                (emu * layout.scale) as f32
            };
            insets = Some(coursecraft_course::TextInsets {
                left: emu_to_px("lIns", 91440.0),
                top: emu_to_px("tIns", 45720.0),
                right: emu_to_px("rIns", 91440.0),
                bottom: emu_to_px("bIns", 45720.0),
            });
            found_insets = true;
        }
        if !found_dir && let Some(vert) = body_pr.attr("vert") {
            direction = match vert {
                "vert" | "eaVert" => coursecraft_course::TextDirection::Vertical,
                "vert270" => coursecraft_course::TextDirection::Vertical270,
                _ => coursecraft_course::TextDirection::Horizontal,
            };
            found_dir = true;
        }
        if !found_cols
            && let Some(num_col) = body_pr
                .attr("numCol")
                .and_then(|v| v.trim().parse::<u32>().ok())
        {
            columns =
                u8::try_from(num_col.clamp(1, u32::from(coursecraft_course::MAX_TEXT_COLUMNS)))
                    .unwrap_or(coursecraft_course::MAX_TEXT_COLUMNS);
            found_cols = true;
        }
        if !found_col_gap
            && let Some(spc_col) = body_pr
                .attr("spcCol")
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v >= 0.0)
        {
            let px = (spc_col * layout.scale) as f32;
            if px.is_finite() {
                column_gap = Some(px.clamp(0.0, coursecraft_course::MAX_COLUMN_GAP));
                found_col_gap = true;
            }
        }
    }
    if !found_insets && tx_body.child("bodyPr").is_some() {
        insets = Some(coursecraft_course::TextInsets {
            left: (91_440.0 * layout.scale) as f32,
            top: (45_720.0 * layout.scale) as f32,
            right: (91_440.0 * layout.scale) as f32,
            bottom: (45_720.0 * layout.scale) as f32,
        });
    }
    BodyProps {
        valign,
        autofit,
        wrap,
        insets,
        direction,
        columns,
        column_gap,
    }
}

pub(crate) fn extract_text_runs(
    tx_body: &XmlNode,
    layout: SlideLayout,
    links: Option<TextLinkContext<'_>>,
    theme: &ThemePalette,
    inheritance: Option<&TextInheritance>,
) -> ExtractedText {
    let BodyProps {
        valign,
        autofit,
        wrap,
        insets,
        direction,
        columns,
        column_gap,
    } = extract_body_props(tx_body, layout, inheritance);

    let mut align = Align::Left;
    let mut first_paragraph = true;
    let mut runs: Vec<TextRun> = Vec::new();
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut replaced_bullets = 0usize;
    let default_18pt_px = (18.0 * (4.0 / 3.0) * layout.font_scale()).clamp(1.0, 400.0) as f32;

    for p in tx_body.children_named("p") {
        let p_pr = p.child("pPr");
        let raw_level = p_pr
            .and_then(|pr| pr.attr("lvl"))
            .and_then(|v| v.trim().parse::<u8>().ok())
            .unwrap_or(0)
            .min(8);
        let lvl_tag = lvl_p_pr_name(raw_level);

        // Build priority chain of pPr nodes for this paragraph.
        let mut p_pr_chain: Vec<&XmlNode> = Vec::new();
        if let Some(pr) = p_pr {
            p_pr_chain.push(pr);
        }
        if let Some(ls) = tx_body.child("lstStyle") {
            if let Some(lvl_pr) = ls.child(lvl_tag) {
                p_pr_chain.push(lvl_pr);
            } else if raw_level == 0
                && let Some(def_pr) = ls.child("defPPr")
            {
                p_pr_chain.push(def_pr);
            }
        }
        if let Some(inh) = inheritance {
            for ls in &inh.lst_styles {
                if let Some(lvl_pr) = ls.child(lvl_tag) {
                    p_pr_chain.push(lvl_pr);
                } else if raw_level == 0
                    && let Some(def_pr) = ls.child("defPPr")
                {
                    p_pr_chain.push(def_pr);
                }
            }
        }

        if first_paragraph {
            if let Some(algn) = p_pr_chain.iter().find_map(|pr| pr.attr("algn")) {
                // CourseCraft alignment is start/end based: `Left` is the
                // start edge. On a right-to-left paragraph PowerPoint's
                // `algn="r"` is the start, so it maps to `Left` (and
                // `algn="l"` to `Right`), matching the s2 layout rule.
                let rtl = paragraph_is_rtl(&p_pr_chain);
                align = match algn {
                    "ctr" => Align::Center,
                    "r" => {
                        if rtl {
                            Align::Left
                        } else {
                            Align::Right
                        }
                    }
                    "l" => {
                        if rtl {
                            Align::Right
                        } else {
                            Align::Left
                        }
                    }
                    "just" | "justLow" | "dist" => Align::Justify,
                    _ => Align::Left,
                };
            }
            first_paragraph = false;
        } else {
            // Join paragraphs with \n
            if let Some(last) = runs.last_mut() {
                last.text.push('\n');
            } else {
                runs.push(TextRun {
                    weight: None,
                    text: "\n".to_string(),
                    bold: None,
                    italic: None,
                    underline: None,
                    size: None,
                    color: None,
                    link: None,
                    font: None,
                    strikethrough: None,
                    baseline: None,
                    letter_spacing: None,
                    highlight: None,
                    shadow: None,
                    caps: None,
                    underline_style: None,
                    underline_color: None,
                });
            }
        }

        let mut para_defaults = RunDefaults::default();
        for pr in &p_pr_chain {
            if let Some(def_r_pr) = pr.child("defRPr") {
                parse_run_props(def_r_pr, layout, theme, &mut para_defaults);
            }
        }

        paragraphs.push(paragraph_from(
            &p_pr_chain,
            raw_level.min(4),
            layout,
            theme,
            &mut replaced_bullets,
        ));

        for child in &p.children {
            match child.name.as_str() {
                "r" => {
                    let mut run_props = RunDefaults::default();
                    let mut link = None;

                    if let Some(r_pr) = child.child("rPr") {
                        parse_run_props(r_pr, layout, theme, &mut run_props);
                        link = links.and_then(|links| resolve_run_link(r_pr, links));
                    }

                    let t_text = child.child("t").map(|t| t.text.as_str()).unwrap_or("");
                    if !t_text.is_empty() {
                        runs.push(TextRun {
                            weight: None,
                            text: t_text.to_string(),
                            bold: run_props.bold.or(para_defaults.bold),
                            italic: run_props.italic.or(para_defaults.italic),
                            underline: run_props.underline.or(para_defaults.underline),
                            size: run_props.size.or(para_defaults.size),
                            color: run_props.color.or_else(|| para_defaults.color.clone()),
                            link,
                            font: run_props.font.or_else(|| para_defaults.font.clone()),
                            strikethrough: run_props.strikethrough.or(para_defaults.strikethrough),
                            baseline: run_props.baseline.or(para_defaults.baseline),
                            letter_spacing: None,
                            highlight: run_props
                                .highlight
                                .or_else(|| para_defaults.highlight.clone()),
                            shadow: run_props.shadow.or(para_defaults.shadow),
                            caps: run_props.caps.or(para_defaults.caps),
                            underline_style: if run_props.underline == Some(false) {
                                None
                            } else {
                                run_props.underline_style.or(para_defaults.underline_style)
                            },
                            underline_color: if run_props.underline == Some(false) {
                                None
                            } else {
                                run_props
                                    .underline_color
                                    .or_else(|| para_defaults.underline_color.clone())
                            },
                        });
                    }
                }
                "br" => {
                    if let Some(last) = runs.last_mut() {
                        last.text.push('\n');
                    } else {
                        runs.push(TextRun {
                            weight: None,
                            text: "\n".to_string(),
                            bold: None,
                            italic: None,
                            underline: None,
                            size: None,
                            color: None,
                            link: None,
                            font: None,
                            strikethrough: None,
                            baseline: None,
                            letter_spacing: None,
                            highlight: None,
                            shadow: None,
                            caps: None,
                            underline_style: None,
                            underline_color: None,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    let concat_text: String = runs.iter().map(|r| r.text.as_str()).collect();
    let has_text = !concat_text.trim().is_empty();

    // Paragraph default: the first explicit/inherited run size, else 18pt default.
    let default_size = runs.iter().find_map(|r| r.size).unwrap_or(default_18pt_px);
    let style = TextStyle {
        weight: None,
        font: "Inter".to_string(),
        size: default_size,
        color: Color("#1F1F1F".to_string()),
        bold: false,
        italic: false,
        underline: false,
        align,
        valign,
        wrap,
        insets,
        direction,
        strikethrough: false,
        baseline: Baseline::Normal,
        letter_spacing: 0.0,
        columns,
        column_gap,
        ..TextStyle::default()
    };

    ExtractedText {
        text: concat_text,
        style,
        runs,
        paragraphs,
        autofit,
        has_text,
        replaced_bullets,
    }
}

fn map_number_scheme(val: Option<&str>) -> Option<NumberScheme> {
    match val? {
        "arabicPeriod" => Some(NumberScheme::ArabicPeriod),
        "arabicParenR" => Some(NumberScheme::ArabicParenR),
        "alphaLcPeriod" => Some(NumberScheme::AlphaLcPeriod),
        "alphaLcParenR" => Some(NumberScheme::AlphaLcParenR),
        "alphaUcPeriod" => Some(NumberScheme::AlphaUcPeriod),
        "romanLcPeriod" => Some(NumberScheme::RomanLcPeriod),
        "romanUcPeriod" => Some(NumberScheme::RomanUcPeriod),
        "arabicPlain" => Some(NumberScheme::ArabicPlain),
        "arabicParenBoth" => Some(NumberScheme::ArabicParenBoth),
        "alphaLcParenBoth" => Some(NumberScheme::AlphaLcParenBoth),
        "alphaUcParenR" => Some(NumberScheme::AlphaUcParenR),
        "alphaUcParenBoth" => Some(NumberScheme::AlphaUcParenBoth),
        "romanLcParenR" => Some(NumberScheme::RomanLcParenR),
        "romanLcParenBoth" => Some(NumberScheme::RomanLcParenBoth),
        "romanUcParenR" => Some(NumberScheme::RomanUcParenR),
        "romanUcParenBoth" => Some(NumberScheme::RomanUcParenBoth),
        _ => None,
    }
}

/// Whether any `pPr` in the chain sets `rtl="1"` (or `rtl="true"`).
fn paragraph_is_rtl(p_pr_chain: &[&XmlNode]) -> bool {
    p_pr_chain
        .iter()
        .find_map(|pr| pr.attr("rtl"))
        .is_some_and(|value| value == "1" || value == "true")
}

/// The paragraph direction an explicit `rtl` attribute in the chain sets:
/// `rtl="1"`/`"true"` is right to left, `rtl="0"`/`"false"` is an explicit
/// left-to-right paragraph, and no (or an unrecognised) attribute leaves
/// the direction automatic.
fn paragraph_direction(p_pr_chain: &[&XmlNode]) -> coursecraft_course::ParagraphDirection {
    use coursecraft_course::ParagraphDirection;
    match p_pr_chain.iter().find_map(|pr| pr.attr("rtl")) {
        Some("1") | Some("true") => ParagraphDirection::Rtl,
        Some("0") | Some("false") => ParagraphDirection::Ltr,
        _ => ParagraphDirection::Auto,
    }
}

/// Collect `lang` values from `a:rPr` and `a:endParaRPr` runs in a slide
/// tree, counting each valid BCP 47 tag once per run property element.
pub(crate) fn collect_run_languages(node: &XmlNode, counts: &mut HashMap<String, usize>) {
    if (node.name == "rPr" || node.name == "endParaRPr")
        && let Some(lang) = node
            .attr("lang")
            .map(str::trim)
            .filter(|lang| !lang.is_empty() && coursecraft_course::is_language_tag_valid(lang))
    {
        *counts.entry(lang.to_owned()).or_insert(0) += 1;
    }
    for child in &node.children {
        collect_run_languages(child, counts);
    }
}

/// The most common language in `counts` (ties break to the smallest tag),
/// for suggesting a course language on import.
pub(crate) fn most_common_language(counts: &HashMap<String, usize>) -> Option<String> {
    counts
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(lang, _)| lang.clone())
}

/// Read one paragraph's list, level, bullet/numbering and spacing from its `pPr` chain.
fn paragraph_from(
    p_pr_chain: &[&XmlNode],
    level: u8,
    layout: SlideLayout,
    theme: &ThemePalette,
    replaced_bullets: &mut usize,
) -> Paragraph {
    if p_pr_chain.is_empty() {
        return Paragraph::default();
    }
    let mut list = ListKind::None;
    let mut bullet = None;
    let mut number_scheme = None;
    let mut start_at = None;
    for pr in p_pr_chain {
        if pr.child("buNone").is_some() {
            list = ListKind::None;
            break;
        } else if let Some(bu_char) = pr.child("buChar") {
            list = ListKind::Bullet;
            let typeface = p_pr_chain
                .iter()
                .find_map(|p| p.child("buFont"))
                .and_then(|f| f.attr("typeface"));
            bullet = bu_char
                .attr("char")
                .map(|ch| bullet_glyph(ch, typeface, replaced_bullets));
            break;
        } else if let Some(bu_num) = pr.child("buAutoNum") {
            list = ListKind::Number;
            number_scheme = map_number_scheme(bu_num.attr("type"));
            start_at = bu_num
                .attr("startAt")
                .and_then(|v| v.trim().parse::<u32>().ok())
                .filter(|&v| v >= 1);
            break;
        }
    }

    let bullet_color = p_pr_chain
        .iter()
        .find_map(|pr| pr.child("buClr"))
        .and_then(|clr| resolve_first_color_child(clr, theme));

    // `buSzPct` is a percentage of the text (thousandths of a percent): a relative size.
    let bullet_scale = p_pr_chain.iter().find_map(|pr| {
        pr.child("buSzPct")
            .and_then(|n| n.attr("val"))
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|pct| {
                (pct / 100_000.0).clamp(
                    f64::from(coursecraft_course::BULLET_SCALE_MIN),
                    f64::from(coursecraft_course::BULLET_SCALE_MAX),
                ) as f32
            })
    });
    let bullet_size = if bullet_scale.is_some() {
        None
    } else {
        p_pr_chain.iter().find_map(|pr| {
            let pts = pr
                .child("buSzPts")
                .and_then(|n| n.attr("val"))
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v > 0.0)?;
            let px = (pts / 100.0 * (4.0 / 3.0) * layout.font_scale()).clamp(1.0, 400.0);
            Some(px as f32)
        })
    };
    // `marL` (text start) and `indent` (first line relative to it, negative hangs) are EMU.
    let emu_px = |name: &str, min: f64| -> Option<f32> {
        let emu = p_pr_chain
            .iter()
            .find_map(|pr| pr.attr(name))
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())?;
        let px = emu * layout.scale;
        let max = f64::from(coursecraft_course::PARAGRAPH_MARGIN_MAX);
        px.is_finite().then(|| px.clamp(min, max) as f32)
    };
    let margin_left = emu_px("marL", 0.0);
    let indent = emu_px(
        "indent",
        -f64::from(coursecraft_course::PARAGRAPH_MARGIN_MAX),
    );

    // `spcPct` is a multiple; `spcPts` is PowerPoint's exact line height.
    enum Spacing {
        Multiple(f32),
        Exactly(f32),
    }
    let spacing = p_pr_chain.iter().find_map(|pr| {
        let spc = pr.child("lnSpc")?;
        if let Some(val) = spc
            .child("spcPct")
            .and_then(|pct| pct.attr("val"))
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
        {
            return Some(Spacing::Multiple(
                ((val / 100_000.0) as f32).clamp(0.8, 3.0),
            ));
        }
        spc.child("spcPts")
            .and_then(|p| p.attr("val"))
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|pts| {
                let px = (pts / 100.0) * (4.0 / 3.0) * layout.font_scale();
                Spacing::Exactly((px as f32).clamp(1.0, coursecraft_course::LineHeight::MAX))
            })
    });
    let (line_spacing, line_height) = match spacing {
        Some(Spacing::Multiple(m)) if m.is_finite() => (m, None),
        Some(Spacing::Exactly(px)) => (1.0, Some(coursecraft_course::LineHeight::Exactly(px))),
        _ => (1.0, None),
    };
    let space = |name: &str| -> f32 {
        p_pr_chain
            .iter()
            .find_map(|pr| {
                pr.child(name)
                    .and_then(|spc| spc.child("spcPts"))
                    .and_then(|pts| pts.attr("val"))
                    .and_then(|value| value.trim().parse::<f64>().ok())
            })
            .filter(|value| value.is_finite() && *value >= 0.0)
            .map(|value| (value / 100.0 * (4.0 / 3.0) * layout.font_scale()) as f32)
            .map(|value| value.clamp(0.0, 200.0))
            .unwrap_or(0.0)
    };
    let tab_stops: Vec<TabStop> = p_pr_chain
        .iter()
        .find_map(|pr| pr.child("tabLst"))
        .map(|tab_lst| {
            let mut stops: Vec<TabStop> = tab_lst
                .children_named("tab")
                .filter_map(|tab| {
                    let emu = tab
                        .attr("pos")
                        .and_then(|v| v.trim().parse::<f64>().ok())
                        .filter(|v| v.is_finite() && *v >= 0.0)?;
                    let px = (emu * layout.scale) as f32;
                    if !px.is_finite() {
                        return None;
                    }
                    let kind = match tab.attr("algn") {
                        Some("ctr") => TabStopKind::Center,
                        Some("r") => TabStopKind::Right,
                        Some("dec") => TabStopKind::Decimal,
                        _ => TabStopKind::Left,
                    };
                    Some(TabStop {
                        pos: px.clamp(0.0, coursecraft_course::MAX_TAB_POS),
                        kind,
                    })
                })
                .collect();
            stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
            stops.truncate(coursecraft_course::MAX_TAB_STOPS);
            stops
        })
        .unwrap_or_default();

    let default_tab_stop: Option<f32> = p_pr_chain.iter().find_map(|pr| {
        let emu = pr
            .attr("defTabSz")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)?;
        let px = (emu * layout.scale) as f32;
        px.is_finite().then(|| {
            px.clamp(
                coursecraft_course::MIN_TAB_INTERVAL,
                coursecraft_course::MAX_TAB_INTERVAL,
            )
        })
    });

    Paragraph {
        list,
        level,
        line_spacing,
        line_height,
        space_before: space("spcBef"),
        space_after: space("spcAft"),
        bullet,
        bullet_color,
        bullet_size,
        number_scheme,
        start_at,
        bullet_icon: None,
        bullet_scale,
        margin_left,
        indent,
        tab_stops,
        default_tab_stop,
        direction: paragraph_direction(p_pr_chain),
    }
}

/// The bullet glyph a `buChar` means. A symbol font's code becomes its Unicode character;
/// a code with no mapping becomes `•` and is counted in `replaced`.
fn bullet_glyph(raw: &str, typeface: Option<&str>, replaced: &mut usize) -> String {
    let Some(ch) = raw.chars().next() else {
        return "\u{2022}".to_owned();
    };
    if let Some(font) = typeface.and_then(coursecraft_course::symbols::SymbolFont::from_name) {
        let value = u32::from(ch);
        let is_code = value <= 0xFF || (0xF000..=0xF0FF).contains(&value);
        if is_code {
            return match coursecraft_course::symbols::symbol_char_to_unicode(font, ch) {
                Some(mapped) => mapped.to_string(),
                None => {
                    *replaced += 1;
                    "\u{2022}".to_owned()
                }
            };
        }
    }
    if ch.is_control() {
        "\u{2022}".to_owned()
    } else {
        ch.to_string()
    }
}

/// Resolve a run's `a:hlinkClick` to a URL or a slide in this import.
fn resolve_run_link(r_pr: &XmlNode, links: TextLinkContext<'_>) -> Option<Link> {
    let hlink = r_pr.child("hlinkClick")?;
    let action = hlink.attr("action").unwrap_or_default();
    let rid = hlink.attr("r:id").or_else(|| hlink.attr("id"));
    let rel = rid.and_then(|id| links.slide_rels.get(id));
    if action == "ppaction://hlinksldjump"
        && let Some(rel) = rel
        && let Some(target) = rel.target.as_deref()
        && let Some(slide) = links.slide_parts.get(target)
    {
        return Some(Link::Slide {
            slide: slide.clone(),
        });
    }
    if let Some(url) = rel.and_then(|rel| rel.external_target.clone())
        && is_valid_link_url(&url)
    {
        return Some(Link::Url { url });
    }
    None
}

/// Drop `Link::Slide` values whose target slide was not imported (for example,
/// a hidden slide with `<p:sld show="0">`) and record one report line per link.
pub(crate) fn drop_links_to_unimported_slides(
    slides: &mut [Slide],
    masters: &mut [Slide],
    report_items: &mut Vec<ReportItem>,
) {
    let imported_ids: HashSet<String> = slides.iter().map(|s| s.id.clone()).collect();
    let mut check_runs = |slide_num: usize, runs: &mut [TextRun]| {
        for run in runs {
            if let Some(Link::Slide { slide: target }) = &run.link
                && !imported_ids.contains(target)
            {
                report_items.push(ReportItem {
                    slide: slide_num,
                    kind: SkipKind::HiddenSlide,
                    note: format!("Dropped link to skipped hidden slide {target}"),
                });
                run.link = None;
            }
        }
    };
    let mut check_objects = |slide_num: usize, objects: &mut [Object]| {
        for object in objects {
            match &mut object.kind {
                ObjectKind::Text { runs, .. } => check_runs(slide_num, runs),
                ObjectKind::Shape {
                    text: Some(text), ..
                } => check_runs(slide_num, &mut text.runs),
                ObjectKind::Table { rows, .. } => {
                    for row in rows {
                        for cell in &mut row.cells {
                            check_runs(slide_num, &mut cell.runs);
                        }
                    }
                }
                _ => {}
            }
        }
    };
    for slide in slides.iter_mut().chain(masters.iter_mut()) {
        let slide_num = slide
            .id
            .strip_prefix("slide")
            .and_then(|n| n.parse::<usize>().ok())
            .unwrap_or(1);
        check_objects(slide_num, &mut slide.objects);
        for layer in &mut slide.layers {
            check_objects(slide_num, &mut layer.objects);
        }
    }
}
