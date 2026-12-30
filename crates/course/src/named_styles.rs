//! Named text styles: copy a style's look into a text box, and tell whether a
//! box still looks like the style it is linked to. Pure data, no behaviour the
//! renderer or player reads.

use crate::{Course, ListKind, NamedTextStyle, Object, ObjectKind, Paragraph, TextRun, TextStyle};

/// Strip the look from every run (bold to shadow, including highlight and
/// shadow) and keep the text and links.
pub fn clear_run_look(runs: &mut [TextRun]) {
    for run in runs {
        run.bold = None;
        run.weight = None;
        run.italic = None;
        run.underline = None;
        run.strikethrough = None;
        run.baseline = None;
        run.letter_spacing = None;
        run.size = None;
        run.color = None;
        run.font = None;
        run.highlight = None;
        run.shadow = None;
        run.caps = None;
        run.underline_style = None;
        run.underline_color = None;
    }
}

/// Take the value every run with text sets the same way out of the runs, and give it to `set`.
fn fold_shared<T: Clone + PartialEq>(
    runs: &mut [TextRun],
    field: impl Fn(&mut TextRun) -> &mut Option<T>,
    set: impl FnOnce(T),
) {
    let mut values = runs
        .iter_mut()
        .filter(|run| !run.text.is_empty())
        .map(|run| field(run).clone());
    let Some(Some(first)) = values.next() else {
        return;
    };
    if values.all(|value| value.as_ref() == Some(&first)) {
        for run in runs.iter_mut() {
            *field(run) = None;
        }
        set(first);
    }
}

/// Move the look every run shares into the box's own `style`: text selected whole and
/// made large and bold is a large, bold box. Runs that differ keep their own look.
pub fn fold_shared_run_look(style: &mut TextStyle, runs: &mut [TextRun]) {
    fold_shared(
        runs,
        |run| &mut run.bold,
        |bold| {
            if style.bold != bold {
                style.weight = None;
            }
            style.bold = bold;
        },
    );
    fold_shared(
        runs,
        |run| &mut run.weight,
        |value| style.weight = Some(value),
    );
    fold_shared(runs, |run| &mut run.italic, |value| style.italic = value);
    fold_shared(
        runs,
        |run| &mut run.underline,
        |value| style.underline = value,
    );
    fold_shared(
        runs,
        |run| &mut run.strikethrough,
        |value| style.strikethrough = value,
    );
    fold_shared(
        runs,
        |run| &mut run.baseline,
        |value| style.baseline = value,
    );
    fold_shared(
        runs,
        |run| &mut run.letter_spacing,
        |value| style.letter_spacing = value,
    );
    fold_shared(runs, |run| &mut run.size, |value| style.size = value);
    fold_shared(runs, |run| &mut run.color, |value| style.color = value);
    fold_shared(runs, |run| &mut run.font, |value| style.font = value);
    fold_shared(runs, |run| &mut run.caps, |value| style.caps = value);
    fold_shared(
        runs,
        |run| &mut run.underline_style,
        |value| style.underline_style = Some(value),
    );
    fold_shared(
        runs,
        |run| &mut run.underline_color,
        |value| style.underline_color = Some(value),
    );
}

/// How a text box relates to its named style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleLink {
    /// Not linked to a style, or not a text box.
    None,
    /// Linked to a style the course no longer has; the box keeps its own look.
    Missing,
    /// Linked, and the box looks exactly like the style.
    Matches,
    /// Linked, but the box was changed by hand ("modified").
    Modified,
}

/// Copy a named style into a text box and link it. The box's own paragraph
/// text is untouched. Per-range overrides in `runs` are kept unless
/// `clear_overrides`, which strips their formatting but keeps their links.
/// Returns false, and changes nothing, when `kind` is not a text box.
pub fn apply_named_style(
    kind: &mut ObjectKind,
    named: &NamedTextStyle,
    clear_overrides: bool,
) -> bool {
    let ObjectKind::Text {
        text,
        style,
        runs,
        paragraphs,
        text_style,
        ..
    } = kind
    else {
        return false;
    };
    if is_builtin_text_style(&named.id) {
        // Typography only: the box keeps its alignment, wrap and insets.
        let n = &named.style;
        style.font.clone_from(&n.font);
        style.size = n.size;
        style.color = n.color.clone();
        style.bold = n.bold;
        style.weight = n.weight;
        style.italic = n.italic;
        style.underline = n.underline;
        style.strikethrough = n.strikethrough;
        style.baseline = n.baseline;
        style.letter_spacing = n.letter_spacing;
        style.caps = n.caps;
        style.underline_style = n.underline_style;
        style.underline_color.clone_from(&n.underline_color);
    } else {
        *style = named.style.clone();
    }
    *text_style = Some(named.id.clone());
    if let Some(wanted) = &named.paragraphs {
        let mut list = crate::text::paragraphs_for(text, paragraphs);
        for paragraph in &mut list {
            apply_paragraph_style(paragraph, wanted);
        }
        while list.last().is_some_and(|p| *p == Paragraph::default()) {
            list.pop();
        }
        *paragraphs = list;
    }
    if clear_overrides {
        clear_run_look(runs);
        if runs.iter().all(|run| run.link.is_none()) {
            runs.clear();
        }
    }
    true
}

/// The look and first-paragraph formatting of a text box, as a named style would
/// hold them: its base style with what all of its text shares on top. `None` when `kind` is not a text box. The paragraph
/// part is `None` when the box has no non-default paragraph formatting.
#[must_use]
pub fn style_of_text_box(kind: &ObjectKind) -> Option<(TextStyle, Option<Paragraph>)> {
    let ObjectKind::Text {
        style,
        paragraphs,
        runs,
        ..
    } = kind
    else {
        return None;
    };
    let mut style = style.clone();
    fold_shared_run_look(&mut style, &mut runs.clone());
    let first = paragraphs.first().filter(|p| **p != Paragraph::default());
    Some((style, first.cloned()))
}

/// How `object` relates to the named style it is linked to.
#[must_use]
pub fn style_link(course: &Course, object: &Object) -> StyleLink {
    let ObjectKind::Text {
        text,
        style,
        paragraphs,
        text_style,
        ..
    } = &object.kind
    else {
        return StyleLink::None;
    };
    let Some(id) = text_style else {
        return StyleLink::None;
    };
    let Some(named) = text_style_by_id(course, id) else {
        return StyleLink::Missing;
    };
    let same = if is_builtin_text_style(id) {
        same_typography(style, &named.style)
    } else {
        *style == named.style
    };
    if !same {
        return StyleLink::Modified;
    }
    let Some(wanted) = &named.paragraphs else {
        return StyleLink::Matches;
    };
    let has = crate::text::paragraphs_for(text, paragraphs);
    let same = has.iter().all(|p| paragraph_matches_style(p, wanted));
    if same {
        StyleLink::Matches
    } else {
        StyleLink::Modified
    }
}

fn apply_paragraph_style(paragraph: &mut Paragraph, wanted: &Paragraph) {
    paragraph.line_spacing = wanted.line_spacing;
    paragraph.line_height = wanted.line_height;
    paragraph.space_before = wanted.space_before;
    paragraph.space_after = wanted.space_after;
    if wanted.list != ListKind::None {
        paragraph.list = wanted.list;
        paragraph.bullet.clone_from(&wanted.bullet);
        paragraph.bullet_color.clone_from(&wanted.bullet_color);
        paragraph.bullet_size = wanted.bullet_size;
        paragraph.number_scheme = wanted.number_scheme;
        paragraph.start_at = wanted.start_at;
        paragraph.bullet_icon.clone_from(&wanted.bullet_icon);
        paragraph.bullet_scale = wanted.bullet_scale;
        paragraph.margin_left = wanted.margin_left;
        paragraph.indent = wanted.indent;
    } else {
        if wanted.bullet.is_some() {
            paragraph.bullet.clone_from(&wanted.bullet);
        }
        if wanted.bullet_color.is_some() {
            paragraph.bullet_color.clone_from(&wanted.bullet_color);
        }
        if wanted.bullet_size.is_some() {
            paragraph.bullet_size = wanted.bullet_size;
        }
        if wanted.number_scheme.is_some() {
            paragraph.number_scheme = wanted.number_scheme;
        }
        if wanted.start_at.is_some() {
            paragraph.start_at = wanted.start_at;
        }
        if wanted.bullet_icon.is_some() {
            paragraph.bullet_icon.clone_from(&wanted.bullet_icon);
        }
        if wanted.bullet_scale.is_some() {
            paragraph.bullet_scale = wanted.bullet_scale;
        }
        if wanted.margin_left.is_some() {
            paragraph.margin_left = wanted.margin_left;
        }
        if wanted.indent.is_some() {
            paragraph.indent = wanted.indent;
        }
    }
    if wanted.level != 0 {
        paragraph.level = wanted.level;
    }
    if !wanted.tab_stops.is_empty() {
        paragraph.tab_stops.clone_from(&wanted.tab_stops);
    }
    if wanted.default_tab_stop.is_some() {
        paragraph.default_tab_stop = wanted.default_tab_stop;
    }
}

fn paragraph_matches_style(p: &Paragraph, wanted: &Paragraph) -> bool {
    let list_active = wanted.list != ListKind::None;
    p.line_spacing == wanted.line_spacing
        && p.line_height == wanted.line_height
        && p.space_before == wanted.space_before
        && p.space_after == wanted.space_after
        && (!list_active || p.list == wanted.list)
        && (wanted.level == 0 || p.level == wanted.level)
        && ((!list_active && wanted.bullet.is_none()) || p.bullet == wanted.bullet)
        && ((!list_active && wanted.bullet_color.is_none())
            || p.bullet_color == wanted.bullet_color)
        && ((!list_active && wanted.bullet_size.is_none()) || p.bullet_size == wanted.bullet_size)
        && ((!list_active && wanted.number_scheme.is_none())
            || p.number_scheme == wanted.number_scheme)
        && ((!list_active && wanted.start_at.is_none()) || p.start_at == wanted.start_at)
        && ((!list_active && wanted.bullet_icon.is_none()) || p.bullet_icon == wanted.bullet_icon)
        && ((!list_active && wanted.bullet_scale.is_none())
            || p.bullet_scale == wanted.bullet_scale)
        && ((!list_active && wanted.margin_left.is_none()) || p.margin_left == wanted.margin_left)
        && ((!list_active && wanted.indent.is_none()) || p.indent == wanted.indent)
        && (wanted.tab_stops.is_empty() || p.tab_stops == wanted.tab_stops)
        && (wanted.default_tab_stop.is_none() || p.default_tab_stop == wanted.default_tab_stop)
}

// ------------------------------------------------------------ built-in styles

/// Ids of the built-in text styles every course offers, in menu order:
/// Normal Text and Heading 1 to 4. A course holds one in `text_styles` only
/// once it was changed (or imported); until then [`builtin_text_style`] gives
/// its default look.
pub const BUILTIN_TEXT_STYLES: [&str; 5] = ["normal", "h1", "h2", "h3", "h4"];

/// Whether `id` names a built-in text style.
#[must_use]
pub fn is_builtin_text_style(id: &str) -> bool {
    BUILTIN_TEXT_STYLES.contains(&id)
}

/// The default look of a built-in text style, from the course theme: Normal
/// Text is the body font at 20 px; headings use the heading font at 48, 40,
/// 32 and 28 px with space before and after (32/16, 24/12, 16/8, 8/8 px).
/// `None` when `id` is not a built-in.
#[must_use]
pub fn builtin_text_style(id: &str, theme: &crate::Theme) -> Option<NamedTextStyle> {
    let (name, size, before, after) = match id {
        "normal" => ("Normal Text", 20.0, 0.0, 0.0),
        "h1" => ("Heading 1", 48.0, 32.0, 16.0),
        "h2" => ("Heading 2", 40.0, 24.0, 12.0),
        "h3" => ("Heading 3", 32.0, 16.0, 8.0),
        "h4" => ("Heading 4", 28.0, 8.0, 8.0),
        _ => return None,
    };
    let (font, weight) = if id == "normal" {
        (theme.font.clone(), theme.font_weight)
    } else {
        (
            theme.heading_font_or_body().to_owned(),
            theme.heading_font_weight,
        )
    };
    let paragraphs = (before > 0.0 || after > 0.0).then(|| Paragraph {
        space_before: before,
        space_after: after,
        ..Paragraph::default()
    });
    Some(NamedTextStyle {
        id: id.to_owned(),
        name: name.to_owned(),
        style: TextStyle {
            font,
            weight,
            size,
            color: theme.text.clone(),
            ..TextStyle::default()
        },
        paragraphs,
    })
}

/// The style `id` names: the course's own entry, else a built-in's default.
#[must_use]
pub fn text_style_by_id(course: &Course, id: &str) -> Option<NamedTextStyle> {
    course
        .text_styles
        .iter()
        .find(|s| s.id == id)
        .cloned()
        .or_else(|| builtin_text_style(id, &course.theme))
}

/// Every style the course offers: the built-ins first (the course's own
/// entry where it has one), then its other styles in their order.
#[must_use]
pub fn all_text_styles(course: &Course) -> Vec<NamedTextStyle> {
    let mut out: Vec<NamedTextStyle> = BUILTIN_TEXT_STYLES
        .iter()
        .filter_map(|id| text_style_by_id(course, id))
        .collect();
    out.extend(
        course
            .text_styles
            .iter()
            .filter(|s| !is_builtin_text_style(&s.id))
            .cloned(),
    );
    out
}

/// Whether two base styles look the same in the parts a built-in style sets:
/// font, size, colour, weight, italic, underline, strikethrough, baseline and
/// letter spacing. A built-in leaves the box's alignment, wrap and insets alone.
fn same_typography(a: &TextStyle, b: &TextStyle) -> bool {
    a.font == b.font
        && a.size == b.size
        && a.color == b.color
        && a.bold == b.bold
        && a.weight == b.weight
        && a.italic == b.italic
        && a.underline == b.underline
        && a.strikethrough == b.strikethrough
        && a.baseline == b.baseline
        && a.letter_spacing == b.letter_spacing
        && a.caps == b.caps
        && a.underline_style == b.underline_style
        && a.underline_color == b.underline_color
}
