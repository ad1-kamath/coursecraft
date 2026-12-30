//! Text formatting for the ribbon's Font and Paragraph groups and the
//! editing shortcuts (Ctrl+B, Ctrl+I, Ctrl+U).
//!
//! One place answers the three questions every text control asks:
//!
//! - **What does it act on?** [`targets`]: the text being edited on the canvas
//!   (the selected characters, or the caret), else the selected cells of a
//!   table, else every selected object that holds text, whole.
//! - **What is it now?** [`state`]: font, size, bold… at the target, `None`
//!   where the target is mixed.
//! - **How does it change?** [`apply`]: one [`Change`], turned into engine
//!   commands (`text.style_range`, `text.set_paragraph`, `text.set_paragraphs`)
//!   run as one undo step. Typed text not yet committed is committed in the
//!   same step, and a style picked at a caret waits for the next typed text.
//!
//! DeckCraft does this in its engine (`format.state`, `format.*`) because its
//! engine owns the text selection. Here the in-place editor's buffer and caret
//! live in the editor, so the resolver lives here, and the engine keeps its
//! explicit, id-addressed commands.

use coursecraft_course::{
    Align, CaseChange, Color, Course, ListKind, NumberScheme, ObjectKind, Paragraph,
    ParagraphDirection, TextCaps, TextDirection, TextRun, TextStyle, UnderlineStyle, VAlign,
};
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::properties::{PendingCaretStyle, effects_tri_for_range, style_tri_for_range};
use crate::text_units::TextUnit;

/// Which characters of one object a change applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The object's whole text.
    Whole,
    /// Characters `start..end` of the text being edited.
    Range(usize, usize),
    /// The caret of the text being edited: character changes wait for the
    /// next typed text, paragraph changes apply to its paragraph.
    Caret(usize),
}

/// One object's text a change applies to.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub slide: String,
    pub object: String,
    /// A table cell being edited, as `(row, column)`.
    pub cell: Option<(usize, usize)>,
    pub scope: Scope,
}

/// The formatting at the targets; `None` where they differ.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextState {
    pub font: Option<String>,
    pub size: Option<f32>,
    pub bold: Option<bool>,
    /// The weight text draws at (`100..=900`); `None` where mixed.
    pub weight: Option<u16>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strikethrough: Option<bool>,
    pub color: Option<String>,
    /// Character spacing in points; `None` where mixed.
    pub letter_spacing: Option<f32>,
    pub align: Option<Align>,
    pub valign: Option<VAlign>,
    pub wrap: Option<bool>,
    pub list: Option<ListKind>,
    pub level: Option<u8>,
    pub line_spacing: Option<f32>,
    /// The exact or minimum line height every covered paragraph shares.
    pub line_height: Option<coursecraft_course::LineHeight>,
    /// Text shadow; `None` where mixed.
    pub shadow: Option<bool>,
    /// The highlight colour when every character has the same one.
    pub highlight: Option<String>,
    pub direction: Option<TextDirection>,
    /// The reading direction when every covered paragraph has the same one.
    pub reading_direction: Option<ParagraphDirection>,
    /// The numbering scheme when every covered paragraph has the same explicit one.
    pub number_scheme: Option<NumberScheme>,
    /// The first number when every covered paragraph has the same explicit one.
    pub start_at: Option<u32>,
    /// The first covered paragraph, which the Bullets and Numbering window starts from.
    pub first_paragraph: Option<Paragraph>,
    pub caps: Option<TextCaps>,
    pub underline_style: Option<UnderlineStyle>,
    pub underline_color: Option<Color>,
    pub columns: Option<u8>,
    pub column_gap: Option<f32>,
}

/// One formatting change, as the ribbon and the shortcuts ask for it.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Bold,
    /// A font weight `100..=900`; also sets bold for 600 and up.
    Weight(u16),
    Italic,
    Underline,
    Strikethrough,
    Font(String),
    FontWithWeight(String, u16),
    Size(f32),
    Grow,
    Shrink,
    Color(String),
    /// Extra space after each letter, in points.
    Spacing(f32),
    Align(Align),
    VAlign(VAlign),
    /// Toggle wrapping text inside the box width (converts point text to area text).
    Wrap,
    /// Bullets or Numbering: on, or off when every target paragraph has it.
    List(ListKind),
    /// One indent level in (`1`) or out (`-1`).
    Indent(i8),
    LineSpacing(f32),
    /// An exact or minimum line height in slide pixels.
    LineHeight(coursecraft_course::LineHeight),
    /// Text shadow on, or off when every target character has it.
    Shadow,
    /// A highlight colour, or `None` for No Color.
    Highlight(Option<String>),
    /// The colour filling the whole text box (`text.set_fill`), or `None` for No Fill.
    Fill(Option<String>),
    /// Remove the character formatting (links stay).
    ClearFormatting,
    /// Change the case of the letters.
    Case(CaseChange),
    /// Numbered list with this scheme.
    NumberScheme(NumberScheme),
    /// Numbered list starting at this number.
    StartAt(u32),
    /// Text direction of the whole box.
    Direction(TextDirection),
    /// Reading direction of the covered paragraphs.
    ParagraphDirection(ParagraphDirection),
    /// Bullet and numbering fields for `text.set_paragraphs` (`null` clears a field).
    /// Setting a list kind in it turns the paragraphs into that list.
    Bullets(Json),
    Caps(TextCaps),
    UnderlineStyle(Option<UnderlineStyle>),
    UnderlineColor(Option<Color>),
    Columns(u8),
    ColumnGap(Option<f32>),
}

/// The font sizes offered, and the steps of Grow Font and Shrink Font.
pub const SIZES: [f32; 22] = [
    8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0, 40.0, 44.0, 48.0,
    54.0, 60.0, 66.0, 72.0, 80.0, 96.0,
];

/// Line spacing multiples offered.
pub const LINE_SPACINGS: [f32; 6] = [1.0, 1.15, 1.5, 2.0, 2.5, 3.0];

/// Character spacing presets (label, slide px).
pub const SPACINGS: [(&str, f32); 5] = [
    ("Very Tight", -3.0),
    ("Tight", -1.5),
    ("Normal", 0.0),
    ("Loose", 3.0),
    ("Very Loose", 6.0),
];

const NO_TEXT: &str = "Select a text box, button, or shape that holds text";
const IN_STATE: &str = "Use Properties › Object › Text to format text in a state";
const BUTTON_STATE: &str = "Button text style is shared by all states";

/// Snapshot of a target's plain text, runs, and paragraphs (using the live
/// inline edit buffer if active).
pub(crate) fn read_target_text(
    editor: &Editor,
    target: &Target,
) -> Option<(String, Vec<TextRun>, Vec<Paragraph>)> {
    let p = parts(editor, target)?;
    let inline_active = editor.ui.inline_edit.as_ref().is_some_and(|e| {
        e.slide == target.slide && e.object == target.object && e.cell == target.cell
    });
    let plain = if inline_active || p.runs.is_empty() {
        p.text.into_owned()
    } else {
        p.runs.iter().map(|r| r.text.as_str()).collect()
    };
    Some((plain, p.runs.to_vec(), p.paragraphs.to_vec()))
}

/// Active custom state name being edited for `(slide, object)`, if any (excludes
/// `Normal` and `StateExtra` sub-elements).
fn active_state_name<'a>(editor: &'a Editor, slide: &str, object: &str) -> Option<&'a str> {
    let st = editor.editing_custom_state()?;
    if st.slide_id != slide || st.object_id != object || st.selected_extra.is_some() {
        return None;
    }
    let (obj, _) = editor.session.course.slide(slide)?.object(object)?;
    obj.states
        .iter()
        .find(|s| s.name == st.state_name)
        .map(|s| s.name.as_str())
}

/// What the text controls act on, or why they can't act.
pub fn targets(editor: &Editor) -> Result<Vec<Target>, &'static str> {
    if editor.ui.story_view {
        return Err("Open a slide first");
    }
    if let Some(st) = editor.editing_custom_state() {
        let obj = editor
            .session
            .course
            .slide(&st.slide_id)
            .and_then(|s| s.object(&st.object_id))
            .map(|(o, _)| o);
        if obj.is_some_and(|o| matches!(o.kind, ObjectKind::Button { .. })) {
            return Err(BUTTON_STATE);
        }
        if st.selected_extra.is_some() {
            return Err(IN_STATE);
        }
        if let Some(edit) = &editor.ui.inline_edit
            && edit.slide == st.slide_id
            && edit.object == st.object_id
            && edit.state_name.as_deref() == Some(st.state_name.as_str())
            && edit.extra_id.is_none()
        {
            if edit.is_button {
                return Err(BUTTON_STATE);
            }
            let scope = match &editor.ui.inline_edit_selection {
                Some((slide, object, range, caret))
                    if *slide == edit.slide && *object == edit.object =>
                {
                    match range {
                        Some((a, b)) if a != b => Scope::Range(*a.min(b), *a.max(b)),
                        _ => Scope::Caret(*caret),
                    }
                }
                _ => Scope::Caret(edit.buffer.chars().count()),
            };
            return Ok(vec![Target {
                slide: edit.slide.clone(),
                object: edit.object.clone(),
                cell: edit.cell,
                scope,
            }]);
        }
        let state_name = active_state_name(editor, &st.slide_id, &st.object_id);
        return if stored_text(
            &editor.session.course,
            &st.slide_id,
            &st.object_id,
            None,
            state_name,
        )
        .is_some()
        {
            Ok(vec![Target {
                slide: st.slide_id.clone(),
                object: st.object_id.clone(),
                cell: None,
                scope: Scope::Whole,
            }])
        } else {
            Err(NO_TEXT)
        };
    }
    if let Some(edit) = &editor.ui.inline_edit {
        if edit.state_name.is_some() || edit.extra_id.is_some() {
            return Err(if edit.is_button {
                BUTTON_STATE
            } else {
                IN_STATE
            });
        }
        if edit.is_button {
            return Ok(vec![Target {
                slide: edit.slide.clone(),
                object: edit.object.clone(),
                cell: None,
                scope: Scope::Whole,
            }]);
        }
        let scope = match &editor.ui.inline_edit_selection {
            Some((slide, object, range, caret))
                if *slide == edit.slide && *object == edit.object =>
            {
                match range {
                    Some((a, b)) if a != b => Scope::Range(*a.min(b), *a.max(b)),
                    _ => Scope::Caret(*caret),
                }
            }
            _ => Scope::Caret(edit.buffer.chars().count()),
        };
        return Ok(vec![Target {
            slide: edit.slide.clone(),
            object: edit.object.clone(),
            cell: edit.cell,
            scope,
        }]);
    }
    let course = &editor.session.course;
    let slide = &editor.selection.slide;
    let cells = selected_cells(editor);
    if !cells.is_empty() {
        return Ok(cells);
    }
    let found: Vec<Target> = editor
        .selection
        .ids()
        .into_iter()
        .filter(|id| stored_text(course, slide, id, None, None).is_some())
        .map(|object| Target {
            slide: slide.clone(),
            object,
            cell: None,
            scope: Scope::Whole,
        })
        .collect();
    if found.is_empty() {
        Err(NO_TEXT)
    } else {
        Ok(found)
    }
}

/// The selected cells of the one selected table, each whole. A merged cell counts once.
fn selected_cells(editor: &Editor) -> Vec<Target> {
    let ids = editor.selection.ids();
    let [id] = ids.as_slice() else {
        return Vec::new();
    };
    let slide = &editor.selection.slide;
    let Some((object, _)) = editor
        .session
        .course
        .slide(slide)
        .and_then(|s| s.object(id))
    else {
        return Vec::new();
    };
    let ObjectKind::Table { rows, columns, .. } = &object.kind else {
        return Vec::new();
    };
    let Some(range) = editor.ui.table_range(object) else {
        return Vec::new();
    };
    cells_in_range(rows, columns.len(), range)
        .into_iter()
        .map(|cell| Target {
            slide: slide.clone(),
            object: id.clone(),
            cell: Some(cell),
            scope: Scope::Whole,
        })
        .collect()
}

/// The cells of `range` (row, column, rows, columns) that hold text: those another cell is
/// merged over are left out.
pub(crate) fn cells_in_range(
    rows: &[coursecraft_course::TableRow],
    columns: usize,
    (row, column, height, width): (usize, usize, usize, usize),
) -> Vec<(usize, usize)> {
    coursecraft_course::table_cell_owners(rows, columns)
        .iter()
        .enumerate()
        .skip(row)
        .take(height)
        .flat_map(|(r, line)| {
            line.iter()
                .enumerate()
                .skip(column)
                .take(width)
                .filter(move |(c, owner)| **owner == Some((r, *c)))
                .map(move |(c, _)| (r, c))
        })
        .collect()
}

/// One object's text as stored, or as typed while it is being edited.
///
/// Borrowed from the course or the edit buffer: the ribbon reads this every
/// frame, so it must not deep-copy the text.
struct Parts<'a> {
    style: std::borrow::Cow<'a, TextStyle>,
    runs: std::borrow::Cow<'a, [TextRun]>,
    text: std::borrow::Cow<'a, str>,
    paragraphs: &'a [Paragraph],
}

fn stored_text<'a>(
    course: &'a Course,
    slide: &str,
    object: &str,
    cell: Option<(usize, usize)>,
    state_name: Option<&str>,
) -> Option<Parts<'a>> {
    use std::borrow::Cow;
    let slide_ref = course.slide(slide)?;
    let (obj, _) = slide_ref.object(object)?;
    let state = state_name.and_then(|name| obj.states.iter().find(|s| s.name == name));
    match (&obj.kind, cell) {
        (
            ObjectKind::Text {
                text,
                style,
                runs,
                paragraphs,
                ..
            },
            None,
        ) => {
            if let Some(st) = state {
                let mut eff_style = st.text_style.as_ref().unwrap_or(style).clone();
                if st.text_style.is_none()
                    && let Some(c) = &st.fill
                {
                    eff_style.color = c.clone();
                }
                Some(Parts {
                    style: Cow::Owned(eff_style),
                    runs: crate::states::effective_state_runs(st, runs),
                    text: match crate::states::state_plain_text(st) {
                        Some(t) => Cow::Owned(t),
                        None => Cow::Borrowed(text),
                    },
                    paragraphs: st.paragraphs.as_deref().unwrap_or(paragraphs),
                })
            } else {
                Some(Parts {
                    style: Cow::Borrowed(style),
                    runs: Cow::Borrowed(runs),
                    text: Cow::Borrowed(text),
                    paragraphs,
                })
            }
        }
        (
            ObjectKind::Button {
                label, fill, style, ..
            },
            None,
        ) => {
            let slide_bg = coursecraft_course::effective_slide_background(
                slide_ref.background.as_ref(),
                Some(&course.theme.background),
            );
            Some(Parts {
                style: match style {
                    Some(st) => Cow::Borrowed(st),
                    None => Cow::Owned(coursecraft_course::button_default_style(fill, slide_bg)),
                },
                runs: Cow::Borrowed(&[]),
                text: Cow::Borrowed(label),
                paragraphs: &[],
            })
        }
        (
            ObjectKind::Shape {
                shape, fill, text, ..
            },
            None,
        ) if coursecraft_course::shape_allows_text(*shape) => {
            if let Some(st) = state {
                let eff_fill = st.fill.as_ref().unwrap_or(fill);
                let (base_style, base_runs, base_text, base_paras): (
                    Cow<'_, TextStyle>,
                    &[TextRun],
                    &str,
                    &[Paragraph],
                ) = match text {
                    Some(t) => (Cow::Borrowed(&t.style), &t.runs, &t.text, &t.paragraphs),
                    None => (
                        Cow::Owned(
                            crate::properties::default_shape_text_style_for_default(
                                course.editor.default_shape.as_ref(),
                                eff_fill,
                            )
                            .0,
                        ),
                        &[][..],
                        "",
                        &[][..],
                    ),
                };
                Some(Parts {
                    style: match st.text_style.as_ref() {
                        Some(s) => Cow::Borrowed(s),
                        None => base_style,
                    },
                    runs: crate::states::effective_state_runs(st, base_runs),
                    text: match crate::states::state_plain_text(st) {
                        Some(t) => Cow::Owned(t),
                        None => Cow::Borrowed(base_text),
                    },
                    paragraphs: st.paragraphs.as_deref().unwrap_or(base_paras),
                })
            } else {
                Some(match text {
                    Some(t) => Parts {
                        style: Cow::Borrowed(&t.style),
                        runs: Cow::Borrowed(&t.runs),
                        text: Cow::Borrowed(&t.text),
                        paragraphs: &t.paragraphs,
                    },
                    None => Parts {
                        style: Cow::Owned(
                            crate::properties::default_shape_text_style_for_default(
                                course.editor.default_shape.as_ref(),
                                fill,
                            )
                            .0,
                        ),
                        runs: Cow::Borrowed(&[]),
                        text: Cow::Borrowed(""),
                        paragraphs: &[],
                    },
                })
            }
        }
        (ObjectKind::Table { rows, .. }, Some((row, column))) => {
            let cell = rows.get(row)?.cells.get(column)?;
            Some(Parts {
                style: Cow::Borrowed(&cell.style),
                runs: Cow::Borrowed(&cell.runs),
                text: Cow::Borrowed(&cell.text),
                paragraphs: &cell.paragraphs,
            })
        }
        _ => None,
    }
}

/// The target's text, with what is being typed in place of what is stored.
fn parts<'a>(editor: &'a Editor, target: &Target) -> Option<Parts<'a>> {
    let mut parts = stored_text(
        &editor.session.course,
        &target.slide,
        &target.object,
        target.cell,
        active_state_name(editor, &target.slide, &target.object),
    )?;
    if let Some(edit) =
        editor.ui.inline_edit.as_ref().filter(|e| {
            e.slide == target.slide && e.object == target.object && e.cell == target.cell
        })
    {
        parts.text = std::borrow::Cow::Borrowed(&edit.buffer);
        let live_matches = edit
            .live_runs
            .iter()
            .flat_map(|r| r.text.chars())
            .eq(edit.buffer.chars());
        if live_matches {
            parts.runs = std::borrow::Cow::Borrowed(&edit.live_runs);
        }
        if !edit.live_paragraphs.is_empty() {
            parts.paragraphs = &edit.live_paragraphs;
        }
    }
    Some(parts)
}

/// The character range the target covers, `(start, end)`, empty at a caret.
fn char_range(scope: Scope, text: &str) -> (usize, usize) {
    match scope {
        Scope::Whole => (0, text.chars().count()),
        Scope::Range(a, b) => (a, b),
        Scope::Caret(c) => (c, c),
    }
}

/// The paragraphs the target covers, `(first, end)`.
fn paragraph_range(scope: Scope, text: &str) -> (usize, usize) {
    match scope {
        Scope::Whole => (0, coursecraft_course::text::paragraph_count(text)),
        Scope::Range(a, b) => coursecraft_course::text::paragraph_range_at(text, a, b),
        Scope::Caret(c) => coursecraft_course::text::paragraph_range_at(text, c, c),
    }
}

/// The runs a character range touches (`None` for plain text), or the run typing at a
/// caret would continue.
fn runs_touching(runs: &[TextRun], range: (usize, usize)) -> Vec<Option<&TextRun>> {
    let (start, end) = (range.0.min(range.1), range.0.max(range.1));
    if runs.is_empty() {
        return vec![None];
    }
    if start == end {
        return vec![crate::properties::run_at_caret(runs, start)];
    }
    let mut offset = 0usize;
    let mut out = Vec::new();
    for run in runs {
        let run_start = offset;
        offset = offset.saturating_add(run.text.chars().count());
        if offset > start && run_start < end {
            out.push(Some(run));
        }
    }
    if out.is_empty() {
        out.push(None);
    }
    out
}

/// The one value `f` gives for every run in the range, `None` when they differ.
fn same_in_range<T: PartialEq>(
    runs: &[TextRun],
    range: (usize, usize),
    f: impl Fn(Option<&TextRun>) -> T,
) -> Option<T> {
    let touched = runs_touching(runs, range);
    let first = f(*touched.first()?);
    touched.iter().all(|r| f(*r) == first).then_some(first)
}

/// Shadow at the range: on, off, or `None` when mixed.
pub(crate) fn shadow_for_range(runs: &[TextRun], range: (usize, usize)) -> Option<bool> {
    same_in_range(runs, range, |r| r.and_then(|r| r.shadow).unwrap_or(false))
}

/// The highlight colour shared by the whole range, `None` when none or mixed.
pub(crate) fn highlight_for_range(runs: &[TextRun], range: (usize, usize)) -> Option<String> {
    same_in_range(runs, range, |r| {
        r.and_then(|r| r.highlight.as_ref()).map(|c| c.0.clone())
    })
    .flatten()
}

fn merge<T: PartialEq>(acc: &mut Option<Option<T>>, value: Option<T>) {
    match acc {
        None => *acc = Some(value),
        Some(seen) if *seen != value => *seen = None,
        Some(_) => {}
    }
}

fn one_state(editor: &Editor, target: &Target) -> Option<TextState> {
    let parts = parts(editor, target)?;
    let range = char_range(target.scope, &parts.text);
    let (bold, italic, underline) = style_tri_for_range(&parts.runs, &parts.style, range);
    let (strikethrough, _, _) = effects_tri_for_range(&parts.runs, &parts.style, range);
    // Font, size and colour read `None` where the range mixes values (`N99`).
    let base = &parts.style;
    let uniform = |own: &dyn Fn(&TextRun) -> Option<String>, base_value: String| {
        if parts.runs.is_empty() {
            Some(base_value)
        } else {
            same_in_range(&parts.runs, range, |r| {
                r.and_then(own).unwrap_or_else(|| base_value.clone())
            })
        }
    };
    let font = uniform(&|r| r.font.clone(), base.font.clone());
    let weight = same_in_range(&parts.runs, range, |r| match r {
        Some(r) => coursecraft_course::effective_weight(
            r.bold.unwrap_or(base.bold),
            coursecraft_course::run_weight(base, r),
        ),
        None => coursecraft_course::effective_weight(base.bold, base.weight),
    });
    let size = uniform(&|r| r.size.map(|v| v.to_string()), base.size.to_string())
        .and_then(|v| v.parse::<f32>().ok());
    let color = uniform(
        &|r| r.color.as_ref().map(|c| c.0.clone()),
        base.color.0.clone(),
    );
    let (first, end) = paragraph_range(target.scope, &parts.text);
    let paragraphs = coursecraft_course::text::paragraphs_for(&parts.text, parts.paragraphs);
    let covered: Vec<&Paragraph> = paragraphs
        .iter()
        .skip(first)
        .take(end.saturating_sub(first).max(1))
        .collect();
    let same = |f: &dyn Fn(&Paragraph) -> f32| {
        let first = covered.first().map(|p| f(p));
        first.filter(|v| covered.iter().all(|p| (f(p) - v).abs() < f32::EPSILON))
    };
    let list = covered.first().map(|p| p.list);
    let list = list.filter(|l| covered.iter().all(|p| p.list == *l));
    let level = covered
        .first()
        .map(|p| p.level)
        .filter(|l| covered.iter().all(|p| p.level == *l));
    let mut state = TextState {
        font,
        size,
        bold,
        weight,
        italic,
        underline,
        strikethrough,
        color,
        letter_spacing: same_in_range(&parts.runs, range, |r| {
            r.and_then(|r| r.letter_spacing)
                .unwrap_or(parts.style.letter_spacing)
        }),
        align: Some(parts.style.align),
        valign: Some(parts.style.valign),
        wrap: Some(parts.style.wrap),
        list: list.or(covered.is_empty().then_some(ListKind::None)),
        level: level.or(covered.is_empty().then_some(0)),
        line_spacing: same(&|p| p.line_spacing).or(covered.is_empty().then_some(1.0)),
        line_height: covered
            .first()
            .and_then(|p| p.line_height)
            .filter(|h| covered.iter().all(|p| p.line_height == Some(*h))),
        shadow: shadow_for_range(&parts.runs, range),
        highlight: highlight_for_range(&parts.runs, range),
        direction: Some(parts.style.direction),
        reading_direction: covered
            .first()
            .map(|p| p.direction)
            .filter(|dir| covered.iter().all(|p| p.direction == *dir)),
        number_scheme: covered
            .first()
            .and_then(|p| p.number_scheme)
            .filter(|scheme| covered.iter().all(|p| p.number_scheme == Some(*scheme))),
        start_at: covered
            .first()
            .and_then(|p| p.start_at)
            .filter(|n| covered.iter().all(|p| p.start_at == Some(*n))),
        first_paragraph: covered.first().map(|p| (*p).clone()),
        caps: same_in_range(&parts.runs, range, |r| {
            r.and_then(|r| r.caps).unwrap_or(parts.style.caps)
        }),
        underline_style: same_in_range(&parts.runs, range, |r| {
            let u = r.and_then(|r| r.underline).unwrap_or(parts.style.underline);
            if !u {
                None
            } else {
                Some(
                    r.and_then(|r| r.underline_style)
                        .or(parts.style.underline_style)
                        .unwrap_or(UnderlineStyle::Single),
                )
            }
        })
        .flatten(),
        underline_color: same_in_range(&parts.runs, range, |r| {
            r.and_then(|r| r.underline_color.as_ref())
                .or(parts.style.underline_color.as_ref())
                .cloned()
        })
        .flatten(),
        columns: Some(parts.style.columns),
        column_gap: parts.style.column_gap,
    };
    // A style picked at the caret shows until text is typed with it.
    if let Scope::Caret(caret) = target.scope
        && let Some(pending) = editor
            .ui
            .properties
            .pending_caret_style
            .as_ref()
            .filter(|p| {
                p.slide == target.slide
                    && p.object == target.object
                    && p.cell == target.cell
                    && p.cursor == caret
            })
    {
        let patch = &pending.patch;
        state.bold = patch.bold.or(state.bold);
        if let Some(w) = patch.weight {
            state.weight = Some(w.unwrap_or(if state.bold == Some(true) { 700 } else { 400 }));
        }
        state.italic = patch.italic.or(state.italic);
        state.underline = patch.underline.or(state.underline);
        state.strikethrough = patch.strikethrough.or(state.strikethrough);
        state.size = patch.size.or(state.size);
        state.letter_spacing = patch.letter_spacing.or(state.letter_spacing);
        state.font = patch.font.clone().or(state.font);
        state.color = patch.color.as_ref().map(|c| c.0.clone()).or(state.color);
        state.shadow = patch.shadow.or(state.shadow);
        if let Some(highlight) = &patch.highlight {
            state.highlight = highlight.as_ref().map(|c| c.0.clone());
        }
        state.caps = patch.caps.or(state.caps);
        if patch.underline == Some(false) {
            state.underline_style = None;
        } else if let Some(Some(s)) = patch.underline_style {
            state.underline = Some(true);
            state.underline_style = Some(s);
        } else if patch.underline == Some(true) {
            if patch.underline_style == Some(None) {
                state.underline_style = Some(UnderlineStyle::Single);
            } else {
                state.underline_style = state.underline_style.or(Some(UnderlineStyle::Single));
            }
        } else if patch.underline_style == Some(None) {
            state.underline_style =
                (state.underline == Some(true)).then_some(UnderlineStyle::Single);
        }
        if let Some(uc) = &patch.underline_color {
            state.underline_color = uc.clone();
        }
    }
    Some(state)
}

/// The formatting at what the text controls act on; `None` when they can't act.
#[must_use]
pub fn state(editor: &Editor) -> Option<TextState> {
    let targets = targets(editor).ok()?;
    let states: Vec<TextState> = targets
        .iter()
        .filter_map(|t| one_state(editor, t))
        .collect();
    let first = states.first()?.clone();
    if states.len() == 1 {
        return Some(first);
    }
    let mut font = None;
    let mut size = None;
    let mut bold = None;
    let mut weight = None;
    let mut italic = None;
    let mut underline = None;
    let mut strike = None;
    let mut color = None;
    let mut letter_spacing = None;
    let mut align = None;
    let mut valign = None;
    let mut wrap = None;
    let mut list = None;
    let mut level = None;
    let mut spacing = None;
    let mut height = None;
    let mut shadow = None;
    let mut highlight = None;
    let mut direction = None;
    let mut reading_direction = None;
    let mut scheme = None;
    let mut start_at = None;
    let mut caps = None;
    let mut underline_style = None;
    let mut underline_color = None;
    let mut columns = None;
    let mut column_gap = None;
    for s in states {
        merge(&mut font, s.font);
        merge(&mut size, s.size);
        merge(&mut bold, s.bold);
        merge(&mut weight, s.weight);
        merge(&mut italic, s.italic);
        merge(&mut underline, s.underline);
        merge(&mut strike, s.strikethrough);
        merge(&mut color, s.color);
        merge(&mut letter_spacing, s.letter_spacing);
        merge(&mut align, s.align);
        merge(&mut valign, s.valign);
        merge(&mut wrap, s.wrap);
        merge(&mut list, s.list);
        merge(&mut level, s.level);
        merge(&mut spacing, s.line_spacing);
        merge(&mut height, s.line_height);
        merge(&mut shadow, s.shadow);
        merge(&mut highlight, s.highlight);
        merge(&mut direction, s.direction);
        merge(&mut reading_direction, s.reading_direction);
        merge(&mut scheme, s.number_scheme);
        merge(&mut start_at, s.start_at);
        merge(&mut caps, s.caps);
        merge(&mut underline_style, s.underline_style);
        merge(&mut underline_color, s.underline_color);
        merge(&mut columns, s.columns);
        merge(&mut column_gap, s.column_gap);
    }
    Some(TextState {
        font: font.flatten(),
        size: size.flatten(),
        bold: bold.flatten(),
        weight: weight.flatten(),
        italic: italic.flatten(),
        underline: underline.flatten(),
        strikethrough: strike.flatten(),
        color: color.flatten(),
        letter_spacing: letter_spacing.flatten(),
        align: align.flatten(),
        valign: valign.flatten(),
        wrap: wrap.flatten(),
        list: list.flatten(),
        level: level.flatten(),
        line_spacing: spacing.flatten(),
        line_height: height.flatten(),
        shadow: shadow.flatten(),
        highlight: highlight.flatten(),
        direction: direction.flatten(),
        reading_direction: reading_direction.flatten(),
        number_scheme: scheme.flatten(),
        start_at: start_at.flatten(),
        first_paragraph: first.first_paragraph,
        caps: caps.flatten(),
        underline_style: underline_style.flatten(),
        underline_color: underline_color.flatten(),
        columns: columns.flatten(),
        column_gap: column_gap.flatten(),
    })
}

/// The next size up (`up`) or down from `size` in the presets of `unit`
/// ([`SIZES`], read in that unit); past either end, one unit (down) or ten
/// percent (up).
#[must_use]
pub fn step_size(size: f32, up: bool, unit: TextUnit) -> f32 {
    let presets = unit.presets();
    if up {
        presets
            .iter()
            .copied()
            .find(|s| *s > size + 0.01)
            .unwrap_or_else(|| {
                unit.from_display((unit.to_display(size) * 1.1).round())
                    .min(400.0)
            })
    } else {
        presets
            .iter()
            .rev()
            .copied()
            .find(|s| *s < size - 0.01)
            .unwrap_or_else(|| (size - unit.from_display(1.0)).max(1.0))
    }
}

fn address(target: &Target) -> Json {
    let mut params = json!({ "slide": target.slide, "object": target.object });
    if let Some((row, column)) = target.cell {
        params["row"] = json!(row);
        params["column"] = json!(column);
    }
    params
}

fn align_name(align: Align) -> &'static str {
    match align {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
        Align::Justify => "justify",
    }
}

fn valign_name(valign: VAlign) -> &'static str {
    match valign {
        VAlign::Top => "top",
        VAlign::Middle => "middle",
        VAlign::Bottom => "bottom",
    }
}

fn direction_name(direction: TextDirection) -> &'static str {
    match direction {
        TextDirection::Horizontal => "horizontal",
        TextDirection::Vertical => "vertical",
        TextDirection::Vertical270 => "vertical270",
        TextDirection::Stacked => "stacked",
    }
}

fn case_name(case: CaseChange) -> &'static str {
    match case {
        CaseChange::Sentence => "sentence",
        CaseChange::Lower => "lower",
        CaseChange::Upper => "upper",
        CaseChange::Title => "title",
        CaseChange::Toggle => "toggle",
    }
}

fn scheme_name(scheme: NumberScheme) -> serde_json::Value {
    serde_json::to_value(scheme).unwrap_or(Json::Null)
}

fn list_name(list: ListKind) -> &'static str {
    match list {
        ListKind::None => "none",
        ListKind::Bullet => "bullet",
        ListKind::Number => "number",
    }
}

/// The character fields `change` sets, as `text.style_range` parameters.
fn character_fields(change: &Change, now: &TextState, size: f32, unit: TextUnit) -> Option<Json> {
    Some(match change {
        // Bold drops a chosen weight, so the text draws plain Bold or Regular.
        Change::Bold => json!({ "bold": now.bold != Some(true), "weight": null }),
        Change::Weight(weight) => json!({ "weight": weight, "bold": *weight >= 600 }),
        Change::Italic => json!({ "italic": now.italic != Some(true) }),
        Change::Underline => json!({ "underline": now.underline != Some(true) }),
        Change::Strikethrough => json!({ "strikethrough": now.strikethrough != Some(true) }),
        Change::Font(name) => json!({ "font": name }),
        Change::FontWithWeight(name, weight) => {
            crate::font_picker::font_fields(name, Some(*weight))
        }
        Change::Size(size) => json!({ "size": size }),
        Change::Grow => json!({ "size": step_size(size, true, unit) }),
        Change::Shrink => json!({ "size": step_size(size, false, unit) }),
        Change::Color(color) => json!({ "color": color }),
        Change::Spacing(points) => json!({ "letter_spacing": points }),
        Change::Shadow => json!({ "shadow": now.shadow != Some(true) }),
        Change::Highlight(color) => json!({ "highlight": color }),
        Change::Caps(caps) => json!({ "caps": caps }),
        Change::UnderlineStyle(style) => match style {
            None => json!({ "underline": false, "underline_style": null }),
            Some(s) => json!({ "underline": true, "underline_style": s }),
        },
        Change::UnderlineColor(color) => {
            json!({ "underline_color": color.as_ref().map(|c| &c.0) })
        }
        Change::Fill(_)
        | Change::Align(_)
        | Change::VAlign(_)
        | Change::Wrap
        | Change::List(_)
        | Change::Indent(_)
        | Change::LineSpacing(_)
        | Change::LineHeight(_)
        | Change::ClearFormatting
        | Change::Case(_)
        | Change::NumberScheme(_)
        | Change::StartAt(_)
        | Change::Bullets(_)
        | Change::Direction(_)
        | Change::ParagraphDirection(_)
        | Change::Columns(_)
        | Change::ColumnGap(_) => return None,
    })
}

fn patch_pending(patch: &mut coursecraft_course::TextRunPatch, fields: &Json) {
    let flag = |key: &str| fields.get(key).and_then(Json::as_bool);
    let number = |key: &str| fields.get(key).and_then(Json::as_f64).map(|v| v as f32);
    if let Some(v) = flag("bold") {
        patch.bold = Some(v);
    }
    match fields.get("weight") {
        Some(Json::Null) => patch.weight = Some(None),
        Some(v) => {
            if let Some(w) = v.as_f64().and_then(coursecraft_course::normalize_weight) {
                patch.weight = Some(Some(w));
            }
        }
        None => {}
    }
    if let Some(v) = flag("italic") {
        patch.italic = Some(v);
    }
    if let Some(v) = flag("underline") {
        patch.underline = Some(v);
    }
    if let Some(v) = flag("strikethrough") {
        patch.strikethrough = Some(v);
    }
    if let Some(v) = number("size") {
        patch.size = Some(v);
    }
    if let Some(v) = number("letter_spacing") {
        patch.letter_spacing = Some(v);
    }
    if let Some(v) = fields.get("font").and_then(Json::as_str) {
        patch.font = Some(v.to_owned());
    }
    if let Some(v) = fields.get("color").and_then(Json::as_str) {
        patch.color = Some(coursecraft_course::Color(v.to_owned()));
    }
    if let Some(v) = flag("shadow") {
        patch.shadow = Some(v);
    }
    if let Some(v) = fields.get("highlight") {
        patch.highlight = Some(
            v.as_str()
                .map(|hex| coursecraft_course::Color(hex.to_owned())),
        );
    }
    if let Some(v) = fields.get("caps")
        && let Ok(caps) = serde_json::from_value::<TextCaps>(v.clone())
    {
        patch.caps = Some(caps);
    }
    if let Some(v) = fields.get("underline_style") {
        patch.underline_style = match v {
            Json::Null => Some(None),
            other => serde_json::from_value::<UnderlineStyle>(other.clone())
                .ok()
                .map(Some),
        };
    }
    if let Some(v) = fields.get("underline_color") {
        patch.underline_color = Some(
            v.as_str()
                .map(|hex| coursecraft_course::Color(hex.to_owned())),
        );
    }
}

/// Whether `target` refers to a button object.
pub(crate) fn is_button_target(editor: &Editor, target: &Target) -> bool {
    target.cell.is_none()
        && editor
            .session
            .course
            .slide(&target.slide)
            .and_then(|s| s.object(&target.object))
            .is_some_and(|(o, _)| matches!(o.kind, ObjectKind::Button { .. }))
}

/// Whether `op` is unsupported on buttons.
pub(crate) fn op_unsupported_on_button(op: crate::ribbon::spec::TextOp) -> bool {
    use crate::ribbon::spec::TextOp;
    matches!(
        op,
        TextOp::TextStyles
            | TextOp::Shadow
            | TextOp::Highlight
            | TextOp::Fill
            | TextOp::Bullets
            | TextOp::Numbering
            | TextOp::IndentLess
            | TextOp::IndentMore
            | TextOp::LineSpacing
            | TextOp::ReadingDirection
    )
}

/// Whether `op` is unsupported when editing a custom state.
pub(crate) fn op_unsupported_in_state(op: crate::ribbon::spec::TextOp) -> bool {
    use crate::ribbon::spec::TextOp;
    matches!(
        op,
        TextOp::TextStyles | TextOp::ClearFormatting | TextOp::Case | TextOp::Fill
    )
}

/// Whether the editor is currently editing a custom state's own text.
pub(crate) fn editing_custom_state(editor: &Editor) -> bool {
    editor
        .editing_custom_state()
        .is_some_and(|st| active_state_name(editor, &st.slide_id, &st.object_id).is_some())
}

fn change_unsupported_on_button(change: &Change) -> bool {
    matches!(
        change,
        Change::Shadow
            | Change::Highlight(_)
            | Change::Fill(_)
            | Change::List(_)
            | Change::Indent(_)
            | Change::LineSpacing(_)
            | Change::LineHeight(_)
            | Change::NumberScheme(_)
            | Change::StartAt(_)
            | Change::Bullets(_)
            | Change::ParagraphDirection(_)
    )
}

/// Whether two paragraph lists mean the same thing, ignoring trailing
/// default paragraphs (which `align_paragraphs` drops).
fn paragraphs_match(a: &[Paragraph], b: &[Paragraph]) -> bool {
    fn trimmed_len(list: &[Paragraph]) -> usize {
        let mut end = list.len();
        while end > 0 && list[end - 1] == Paragraph::default() {
            end -= 1;
        }
        end
    }
    let (a_end, b_end) = (trimmed_len(a), trimmed_len(b));
    a_end == b_end && a[..a_end] == b[..b_end]
}

/// Whether the inline edit's live runs/paragraphs differ from what is stored
/// for its object, even though the plain text may be back to the original
/// (pending-caret formatting typed over a deletion, BH-B2's shape).
pub(crate) fn inline_live_differs_from_stored(
    editor: &Editor,
    edit: &crate::canvas::InlineEdit,
) -> bool {
    if edit.is_button || edit.extra_id.is_some() {
        return false;
    }
    let live_plain: String = edit.live_runs.iter().map(|r| r.text.as_str()).collect();
    if !edit.live_runs.is_empty() && live_plain != edit.buffer {
        return false;
    }
    let Some(stored) = stored_text(
        &editor.session.course,
        &edit.slide,
        &edit.object,
        edit.cell,
        edit.state_name.as_deref(),
    ) else {
        return false;
    };
    coursecraft_course::normalize_runs(&edit.live_runs)
        != coursecraft_course::normalize_runs(&stored.runs)
        || !paragraphs_match(&edit.live_paragraphs, stored.paragraphs)
}

fn dirty_flush_step(
    state_name: Option<String>,
    slide: String,
    object: String,
    text: Json,
) -> (String, Json) {
    let Some(state_name) = state_name else {
        return ("text.set".to_owned(), text);
    };
    let mut patch = serde_json::Map::new();
    for key in ["text", "runs", "paragraphs"] {
        if let Some(val) = text.get(key) {
            patch.insert(key.to_owned(), val.clone());
        }
    }
    if text.get("text").and_then(Json::as_str) == Some("") && text.get("runs").is_none() {
        patch.insert("runs".to_owned(), Json::Null);
    }
    (
        "object.patch_state".to_owned(),
        json!({
            "slide": slide,
            "object": object,
            "name": state_name,
            "patch": Json::Object(patch),
        }),
    )
}

/// Apply `change` to what the text controls act on, as one undo step.
/// Returns whether anything changed.
pub fn apply(editor: &mut Editor, change: &Change) -> bool {
    if let Change::Fill(color) = change {
        return apply_fill(editor, color.as_deref());
    }
    apply_with_font_source(editor, change, false)
}

/// Typed text not yet committed, as the slide, object and `text.set` parameters (with the
/// state it is typed in), so a batch can run it first and its ranges match what is shown.
fn inline_dirty(editor: &Editor) -> Option<(Option<String>, String, String, Json)> {
    editor
        .ui
        .inline_edit
        .as_ref()
        .filter(|e| e.buffer != e.original || inline_live_differs_from_stored(editor, e))
        .map(|e| {
            let mut params = json!({ "slide": e.slide, "object": e.object, "text": e.buffer });
            if let Some((row, column)) = e.cell {
                params["row"] = json!(row);
                params["column"] = json!(column);
            }
            if !e.is_button {
                let live_plain: String = e.live_runs.iter().map(|r| r.text.as_str()).collect();
                if !e.live_runs.is_empty() && live_plain == e.buffer {
                    params["runs"] = serde_json::to_value(&e.live_runs).unwrap_or(Json::Null);
                    params["paragraphs"] =
                        serde_json::to_value(&e.live_paragraphs).unwrap_or(Json::Null);
                }
            }
            let state_name = if e.extra_id.is_none() {
                active_state_name(editor, &e.slide, &e.object).map(str::to_owned)
            } else {
                None
            };
            (state_name, e.slide.clone(), e.object.clone(), params)
        })
}

/// Text Fill: one `text.set_fill` per slide for the text boxes and shapes being formatted
/// (not buttons, nor inside a state), and one `table.format_cells` per table cell. The fill
/// belongs to the box or the cell.
fn apply_fill(editor: &mut Editor, color: Option<&str>) -> bool {
    let Ok(targets) = targets(editor) else {
        return false;
    };
    if editing_custom_state(editor) {
        return false;
    }
    let mut by_slide: Vec<(String, Vec<String>)> = Vec::new();
    let mut steps: Vec<(String, Json)> = Vec::new();
    for target in &targets {
        if target.cell.is_some() {
            let mut params = address(target);
            params["fill"] = json!(color);
            steps.push(("table.format_cells".to_owned(), params));
            continue;
        }
        if is_button_target(editor, target) {
            continue;
        }
        match by_slide
            .iter_mut()
            .find(|(slide, _)| *slide == target.slide)
        {
            Some((_, objects)) if !objects.contains(&target.object) => {
                objects.push(target.object.clone());
            }
            Some(_) => {}
            None => by_slide.push((target.slide.clone(), vec![target.object.clone()])),
        }
    }
    steps.extend(by_slide.into_iter().map(|(slide, objects)| {
        (
            "text.set_fill".to_owned(),
            json!({ "slide": slide, "objects": objects, "fill": color }),
        )
    }));
    if steps.is_empty() {
        return false;
    }
    if let Some((state_name, slide, object, text)) = inline_dirty(editor) {
        steps.insert(0, dirty_flush_step(state_name, slide, object, text));
    }
    let done = editor.run_batch(&steps).is_some();
    if done && let Some(edit) = editor.ui.inline_edit.as_mut() {
        edit.original = edit.buffer.clone();
    }
    done
}

pub(crate) fn apply_with_font_source(editor: &mut Editor, change: &Change, system: bool) -> bool {
    let Ok(targets) = targets(editor) else {
        return false;
    };
    let Some(now) = state(editor) else {
        return false;
    };
    let mut steps: Vec<(String, Json)> = Vec::new();
    // Typed text not yet committed goes first, so ranges match what is shown.
    // The flush must carry the live runs/paragraphs like `commit_inline_edit`
    // does: a plain `text.set` rebuilds runs from the stored text and would
    // wipe pending-caret formatting typed moments earlier (BH-B1). That
    // formatting counts as dirty even when the text is back to the original.
    let dirty = inline_dirty(editor);
    for target in &targets {
        if change_unsupported_on_button(change) && is_button_target(editor, target) {
            continue;
        }
        let Some(parts) = parts(editor, target) else {
            continue;
        };
        let state_name = active_state_name(editor, &target.slide, &target.object);
        let push_routed = |steps: &mut Vec<(String, Json)>, cmd: &'static str, params: Json| {
            if let Some(state_name) = state_name {
                let view = crate::state_text_route::StateTextView {
                    style: &parts.style,
                    runs: parts.runs.clone(),
                    paragraphs: parts.paragraphs,
                    text: parts.text.clone(),
                };
                if let Some(patch) = crate::state_text_route::patch_for(&(cmd, params), &view) {
                    steps.push((
                        "object.patch_state".to_owned(),
                        json!({
                            "slide": target.slide,
                            "object": target.object,
                            "name": state_name,
                            "patch": patch,
                        }),
                    ));
                }
            } else {
                steps.push((cmd.to_owned(), params));
            }
        };
        if let Change::ClearFormatting | Change::Case(_) = change {
            if state_name.is_some() {
                continue;
            }
            // A caret has no characters to change.
            let (start, end) = match target.scope {
                Scope::Range(a, b) => (a, b),
                Scope::Whole => (0, 0),
                Scope::Caret(_) => continue,
            };
            let mut params = address(target);
            params["start"] = json!(start);
            params["end"] = json!(end);
            if let Change::Case(case) = change {
                params["case"] = json!(case_name(*case));
                steps.push(("text.change_case".to_owned(), params));
            } else {
                steps.push(("text.clear_formatting".to_owned(), params));
            }
            continue;
        }
        let own = one_state(editor, target).unwrap_or_default();
        let size = own.size.or(now.size).unwrap_or(parts.style.size);
        if let Some(fields) = character_fields(change, &now, size, editor.ui.prefs.text_unit) {
            match target.scope {
                Scope::Caret(caret) => {
                    let pending =
                        editor
                            .ui
                            .properties
                            .pending_caret_style
                            .get_or_insert_with(|| PendingCaretStyle {
                                slide: target.slide.clone(),
                                object: target.object.clone(),
                                cell: target.cell,
                                cursor: caret,
                                patch: coursecraft_course::TextRunPatch::default(),
                            });
                    if pending.slide != target.slide
                        || pending.object != target.object
                        || pending.cell != target.cell
                        || pending.cursor != caret
                    {
                        *pending = PendingCaretStyle {
                            slide: target.slide.clone(),
                            object: target.object.clone(),
                            cell: target.cell,
                            cursor: caret,
                            patch: coursecraft_course::TextRunPatch::default(),
                        };
                    }
                    patch_pending(&mut pending.patch, &fields);
                }
                Scope::Whole | Scope::Range(..) => {
                    let (start, end) = match target.scope {
                        Scope::Range(a, b) => (a, b),
                        _ => (0, 0),
                    };
                    let mut params = address(target);
                    params["start"] = json!(start);
                    params["end"] = json!(end);
                    if let (Json::Object(to), Json::Object(from)) = (&mut params, fields) {
                        to.extend(from);
                    }
                    push_routed(&mut steps, "text.style_range", params);
                }
            }
            continue;
        }
        let mut params = address(target);
        match change {
            Change::Align(align) => params["align"] = json!(align_name(*align)),
            Change::VAlign(valign) => params["valign"] = json!(valign_name(*valign)),
            Change::Wrap => params["wrap"] = json!(now.wrap != Some(true)),
            Change::Direction(direction) => params["direction"] = json!(direction_name(*direction)),
            Change::Columns(cols) => params["columns"] = json!(cols),
            Change::ColumnGap(gap) => params["column_gap"] = json!(gap),
            Change::List(_)
            | Change::Indent(_)
            | Change::LineSpacing(_)
            | Change::LineHeight(_)
            | Change::NumberScheme(_)
            | Change::StartAt(_)
            | Change::ParagraphDirection(_)
            | Change::Bullets(_) => {
                let (first, end) = paragraph_range(target.scope, &parts.text);
                if target.scope != Scope::Whole {
                    params["start"] = json!(first);
                    params["end"] = json!(end.max(first + 1));
                }
                match change {
                    Change::ParagraphDirection(dir) => {
                        params["direction"] = json!(dir.id());
                    }
                    Change::List(kind) => {
                        let next = if now.list == Some(*kind) {
                            ListKind::None
                        } else {
                            *kind
                        };
                        params["list"] = json!(list_name(next));
                    }
                    Change::Indent(delta) => {
                        let level = i16::from(own.level.unwrap_or(0)) + i16::from(*delta);
                        params["level"] = json!(level.clamp(0, 4));
                    }
                    Change::LineSpacing(lines) => params["line_spacing"] = json!(lines),
                    Change::LineHeight(height) => params["line_height"] = json!(height),
                    Change::NumberScheme(scheme) => {
                        params["list"] = json!("number");
                        params["number_scheme"] = scheme_name(*scheme);
                    }
                    Change::StartAt(number) => {
                        params["list"] = json!("number");
                        params["start_at"] = json!(number);
                    }
                    Change::Bullets(fields) => {
                        if let (Some(into), Some(from)) =
                            (params.as_object_mut(), fields.as_object())
                        {
                            into.extend(from.iter().map(|(k, v)| (k.clone(), v.clone())));
                        }
                    }
                    _ => {}
                }
                push_routed(&mut steps, "text.set_paragraphs", params);
                continue;
            }
            _ => continue,
        }
        push_routed(&mut steps, "text.set_paragraph", params);
    }
    if !steps.is_empty()
        && let Some((state_name, slide, object, text)) = dirty
    {
        steps.insert(0, dirty_flush_step(state_name, slide, object, text));
    }
    if let Change::FontWithWeight(family, weight) = change
        && system
    {
        editor
            .pending_requests
            .push(crate::EditorRequest::AddWeightedSystemFont {
                family: family.clone(),
                weight: *weight,
                steps,
            });
        return true;
    }
    if steps.is_empty() {
        // A caret style: nothing to run until text is typed.
        return editor.ui.properties.pending_caret_style.is_some();
    }
    let done = editor.run_batch(&steps).is_some();
    if done && matches!(change, Change::Case(_)) {
        // The letters changed: the edit buffer follows what is stored now.
        let refreshed = editor.ui.inline_edit.as_ref().and_then(|edit| {
            let state_name = active_state_name(editor, &edit.slide, &edit.object);
            let stored = stored_text(
                &editor.session.course,
                &edit.slide,
                &edit.object,
                edit.cell,
                state_name,
            )?;
            Some(if stored.runs.is_empty() {
                stored.text.into_owned()
            } else {
                stored.runs.iter().map(|r| r.text.as_str()).collect()
            })
        });
        if let (Some(text), Some(edit)) = (refreshed, editor.ui.inline_edit.as_mut()) {
            edit.buffer = text;
        }
    }
    if done && let Some(edit) = editor.ui.inline_edit.as_mut() {
        edit.original = edit.buffer.clone();
    }
    done
}
