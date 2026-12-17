//! The one place that decides where a question's prompt and answer rows go.
//!
//! The renderer (drawing, hit areas, focus rings, review, offscreen renders), the
//! accessibility tree, the editor canvas and validation all call [`question_layout`], so
//! they cannot disagree. See `docs/spec/course-model.md` › "Question layout".

use crate::{Question, QuestionKind, Rect, Slide};

/// Size of the radio or check mark of an answer row, in slide units.
pub const INDICATOR_SIZE: f32 = 20.0;
/// Distance of the mark from the row's left edge.
pub const INDICATOR_INSET: f32 = 12.0;

/// Where a question's prompt and automatic answer rows go, in slide coordinates.
///
/// Without a frame this is the original full-width layout: the prompt at the top, the rows
/// from y = 160 down to 24 px above the slide's bottom edge. With a frame the prompt sits at
/// the frame's top, the rows follow it, and everything stays inside the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuestionGrid {
    pub prompt: Rect,
    pub row_x: f32,
    pub row_top: f32,
    pub row_w: f32,
    /// The lowest y a row may reach.
    pub bottom: f32,
    /// Height the rows may use (`bottom - row_top`).
    pub available: f32,
}

/// One answer row of a choice question.
#[derive(Debug, Clone, PartialEq)]
pub struct ChoiceSlot {
    pub id: String,
    /// The row's rect: the object's frame, the choice's own frame, or its automatic slot.
    pub rect: Rect,
    /// The radio or check mark, at the left inside `rect`.
    pub indicator: Rect,
    /// The row has its own place (a frame or an object) instead of an automatic slot.
    pub placed: bool,
    /// The base-layer object that draws this row's text, when it resolves.
    pub object: Option<String>,
}

/// The resolved layout of a question.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestionLayout {
    /// Where the drawn prompt goes.
    pub prompt: Rect,
    /// The automatic grid (what unplaced prompt and rows use).
    pub grid: QuestionGrid,
    /// Answer rows in display order. Empty for kinds without answer choices.
    pub choices: Vec<ChoiceSlot>,
}

/// Resolve inherited question typography consistently for drawing, publishing and audit.
#[must_use]
pub fn question_face<'a>(
    style: &'a crate::TextStyle,
    theme: Option<&'a crate::Theme>,
    heading: bool,
) -> (Option<&'a str>, u16) {
    let uses_theme_family =
        style.font.trim().is_empty() || style.font.trim().eq_ignore_ascii_case("Open Sans");
    let family = if uses_theme_family {
        theme.map(|t| {
            if heading {
                t.heading_font_or_body()
            } else {
                t.font.as_str()
            }
        })
    } else {
        Some(style.font.as_str())
    };
    let inherited = theme.and_then(|t| {
        if uses_theme_family {
            if heading {
                t.heading_font_weight
            } else {
                t.font_weight
            }
        } else {
            t.effective_font_weight(style.font.as_str())
        }
    });
    (
        family,
        crate::effective_weight(
            style.bold,
            style.weight.or(inherited.filter(|_| !style.bold)),
        ),
    )
}

/// Whether `kind` has answer choices whose rows the author can place.
#[must_use]
pub fn kind_has_placeable_choices(kind: QuestionKind) -> bool {
    matches!(
        kind,
        QuestionKind::MultipleChoice
            | QuestionKind::MultipleResponse
            | QuestionKind::TrueFalse
            | QuestionKind::Likert
    )
}

/// A slide size the layout can use.
#[must_use]
pub fn finite_slide(slide_w: f32, slide_h: f32) -> (f32, f32) {
    let w = if slide_w.is_finite() && slide_w > 0.0 {
        slide_w
    } else {
        1280.0
    };
    let h = if slide_h.is_finite() && slide_h > 0.0 {
        slide_h
    } else {
        720.0
    };
    (w, h)
}

/// The rect of the prompt in the original, frameless layout.
#[must_use]
pub fn default_prompt_rect(slide_w: f32, slide_h: f32) -> Rect {
    let (slide_w, _slide_h) = finite_slide(slide_w, slide_h);
    let margin = if slide_w < 320.0 {
        (slide_w * 0.1).min(80.0)
    } else {
        80.0
    };
    Rect {
        x: margin,
        y: 60.0,
        w: (slide_w - 2.0 * margin).max(0.0),
        h: 80.0,
    }
}

/// A frame the layout can use: finite, with a positive size.
#[must_use]
pub fn usable_frame(frame: Option<&Rect>) -> Option<Rect> {
    let f = frame?;
    let ok = [f.x, f.y, f.w, f.h].iter().all(|v| v.is_finite()) && f.w > 0.0 && f.h > 0.0;
    ok.then_some(*f)
}

/// The automatic grid for a question frame.
#[must_use]
pub fn question_grid(
    slide_w: f32,
    slide_h: f32,
    frame: Option<&Rect>,
    own_prompt: bool,
) -> QuestionGrid {
    let (slide_w, slide_h) = finite_slide(slide_w, slide_h);
    let Some(frame) = usable_frame(frame) else {
        let prompt = default_prompt_rect(slide_w, slide_h);
        let bottom = slide_h - 24.0;
        return QuestionGrid {
            prompt,
            row_x: 80.0,
            row_top: 160.0,
            row_w: 900.0f32.min(prompt.w),
            bottom,
            available: (bottom - 160.0).max(0.0),
        };
    };
    // A prompt shown by its own object takes no room: the rows start at the top.
    let (prompt_h, gap) = if own_prompt {
        (0.0, 0.0)
    } else {
        ((frame.h * 0.3).clamp(0.0, 80.0), 20.0)
    };
    let prompt = Rect {
        x: frame.x,
        y: frame.y,
        w: frame.w,
        h: prompt_h,
    };
    let max_y = frame.y + frame.h;
    let row_top = (prompt.y + prompt.h + gap).min(max_y);
    QuestionGrid {
        prompt,
        row_x: frame.x,
        row_top,
        row_w: 900.0f32.min(frame.w),
        bottom: max_y,
        available: (max_y - row_top).max(0.0),
    }
}

/// Row height and stride (height plus gap) so `count` rows fit the grid's height when they can.
#[must_use]
pub fn row_metrics(grid: &QuestionGrid, count: usize) -> (f32, f32) {
    const DEFAULT_H: f32 = 56.0;
    const DEFAULT_GAP: f32 = 16.0;
    const MIN_H: f32 = 28.0;
    const MIN_GAP: f32 = 4.0;
    let n = count.max(1) as f32;
    let available = grid.available;
    let default_stride = DEFAULT_H + DEFAULT_GAP;
    if n * default_stride <= available {
        return (DEFAULT_H, default_stride);
    }
    let min_stride = MIN_H + MIN_GAP;
    if !available.is_finite() || n * min_stride > available {
        return (MIN_H, min_stride);
    }
    let stride = available / n;
    let h = (stride - MIN_GAP).clamp(MIN_H, DEFAULT_H);
    (h, h + (stride - h).max(0.0))
}

/// The automatic rect of row `index`.
#[must_use]
pub fn row_rect(grid: &QuestionGrid, index: usize, row_h: f32, stride: f32) -> Rect {
    Rect {
        x: grid.row_x,
        y: grid.row_top + stride * index as f32,
        w: grid.row_w.max(0.0),
        h: row_h.max(0.0),
    }
}

/// The mark of a row at `rect`.
#[must_use]
pub fn indicator_rect(rect: Rect) -> Rect {
    Rect {
        x: rect.x + INDICATOR_INSET,
        y: rect.y + (rect.h - INDICATOR_SIZE) * 0.5,
        w: INDICATOR_SIZE,
        h: INDICATOR_SIZE,
    }
}

fn is_permutation(order: &[String], authored: &[String]) -> bool {
    order.len() == authored.len()
        && authored.iter().all(|id| order.contains(id))
        && order.iter().all(|id| authored.contains(id))
}

/// Whether the prompt is drawn by an object or blank, so it takes no room.
#[must_use]
pub fn has_own_prompt(question: &Question) -> bool {
    question.prompt_object.is_some() || question.prompt.trim().is_empty()
}

/// Resolve where `slide`'s question puts its prompt and answer rows.
///
/// `order` is the display order of the choice ids (the shuffled order while playing); one
/// that is not a permutation of the authored ids is ignored. Placed rows keep their place
/// whatever the order; the others take the automatic slot of their position, so moving one
/// row never moves the rest. Returns `None` for a slide without a question.
#[must_use]
pub fn question_layout(
    slide: &Slide,
    slide_w: f32,
    slide_h: f32,
    order: &[String],
) -> Option<QuestionLayout> {
    let question = slide.question.as_ref()?;
    let own_prompt = has_own_prompt(question);
    let mut grid = question_grid(slide_w, slide_h, question.frame.as_ref(), own_prompt);
    let placeable = kind_has_placeable_choices(question.kind);
    let prompt = if own_prompt {
        grid.prompt
    } else {
        usable_frame(question.prompt_frame.as_ref())
            .filter(|_| placeable)
            .or_else(|| usable_frame(question.layout_prompt_frame.as_ref()))
            .unwrap_or(grid.prompt)
    };
    if question.frame.is_none() {
        if let Some(af) = usable_frame(question.answers_frame.as_ref()) {
            grid = QuestionGrid {
                row_x: af.x,
                row_top: af.y,
                row_w: af.w,
                bottom: af.y + af.h,
                available: af.h,
                ..grid
            };
        } else if !own_prompt && let Some(lp) = usable_frame(question.layout_prompt_frame.as_ref())
        {
            grid.row_top = (lp.y + lp.h + 20.0).max(160.0).min(grid.bottom);
            grid.available = (grid.bottom - grid.row_top).max(0.0);
        }
    }
    let mut choices = Vec::new();
    if placeable {
        let authored: Vec<String> = question.choices.iter().map(|c| c.id.clone()).collect();
        let order: &[String] = if is_permutation(order, &authored) {
            order
        } else {
            &authored
        };
        let (row_h, stride) = row_metrics(&grid, question.choices.len());
        for (i, id) in order.iter().enumerate() {
            let Some(choice) = question.choices.iter().find(|c| &c.id == id) else {
                continue;
            };
            let object_frame = choice
                .object
                .as_deref()
                .and_then(|oid| match slide.object(oid) {
                    Some((object, None)) => usable_frame(Some(&object.frame)).map(|f| (oid, f)),
                    _ => None,
                });
            let own = usable_frame(choice.frame.as_ref());
            let (rect, placed, object) = match (object_frame, own) {
                (Some((oid, f)), _) => (f, true, Some(oid.to_owned())),
                (None, Some(f)) => (f, true, None),
                (None, None) => (row_rect(&grid, i, row_h, stride), false, None),
            };
            choices.push(ChoiceSlot {
                id: choice.id.clone(),
                rect,
                indicator: indicator_rect(rect),
                placed,
                object,
            });
        }
    }
    Some(QuestionLayout {
        prompt,
        grid,
        choices,
    })
}
