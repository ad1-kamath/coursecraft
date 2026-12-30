//! View › Comments: the review comments imported into the course, grouped by
//! slide in course order with deleted slides last. Clicking a comment jumps
//! to its slide, layer and timeline time and highlights its pin. The canvas
//! pins and timeline marks below are editor chrome only: they are never
//! course objects, never selected or moved like objects, and never exported.
//! Every change goes through the engine (`comment.set_status`,
//! `comment.reply`, `comment.delete`), one undo step per action.

use std::collections::{BTreeSet, HashMap, HashSet};

use coursecraft_course::{Comment, CommentStatus, Course};
use serde_json::json;

use crate::{Editor, EditorRequest, tl};

/// What the Comments panel remembers while it is open.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommentsPanelState {
    /// Status filter; `None` shows every status.
    pub status_filter: Option<CommentStatus>,
    /// Reviewer filter (an exact reviewer name); empty shows everyone.
    pub reviewer_filter: String,
    /// Round filter; `None` shows every round.
    pub round_filter: Option<u32>,
    /// Free-text search over comment and reviewer text.
    pub search: String,
    /// The comment a reply is being written to, if any.
    pub reply_to: Option<String>,
    /// The reply draft text.
    pub reply_draft: String,
    /// The reply author's display name (from the settings, editable here).
    pub reply_name: String,
    /// A comment whose delete is waiting for confirmation.
    pub pending_delete: Option<String>,
    /// The comment last jumped to; its pin is highlighted on the canvas.
    pub highlighted_comment_id: Option<String>,
    pub reveal_pending: bool,
    /// View › Show comments, once the author has toggled it; `None` follows
    /// [`comments_shown`]'s default (on while the course has open comments).
    pub show_comments: Option<bool>,
    /// Cached grouped/filtered view, rebuilt only when the course revision,
    /// a filter or the language changes (see [`ensure_comments_cache`]), so
    /// opening the panel on thousands of comments does not redo that work
    /// every frame. The `cached_*` filter fields are the key it was built
    /// under; `cached_revision: None` means never built.
    pub cached_revision: Option<u64>,
    pub cached_status_filter: Option<CommentStatus>,
    pub cached_reviewer_filter: String,
    pub cached_round_filter: Option<u32>,
    pub cached_search: String,
    pub cached_lang: Option<crate::i18n::Lang>,
    pub cached_groups: Vec<CommentGroup>,
    pub cached_reviewers: Vec<String>,
    pub cached_rounds: Vec<u32>,
    /// Measured row heights by comment id, tagged with the panel width in
    /// 10px steps it was measured at, so the panel can draw only the rows
    /// near the viewport on huge lists and still keep the scroll height
    /// right. Keyed by `String` so a lookup can borrow the comment's id
    /// instead of cloning it for every row of every frame.
    pub row_heights: HashMap<String, (u32, f32)>,
}

/// Whether comment pins and timeline marks show. The toggle wins once set;
/// until then they show while the course has any open comment.
#[must_use]
pub fn comments_shown(course: &Course, state: &CommentsPanelState) -> bool {
    state
        .show_comments
        .unwrap_or_else(|| course.comments.iter().any(|c| c.status.is_open()))
}

/// The pin colour for a comment status.
#[must_use]
pub fn comment_status_color(
    status: CommentStatus,
    palette: &coursecraft_render::Palette,
) -> egui::Color32 {
    match status {
        CommentStatus::Open => palette.accent,
        CommentStatus::Fixed => palette.success,
        CommentStatus::WontFix => palette.warning,
    }
}

/// One numbered comment pin on the canvas, in screen space.
#[derive(Debug, Clone, PartialEq)]
pub struct CommentPin {
    /// One-based number among the pins drawn for this slide and layer.
    pub number: usize,
    /// The comment this pin belongs to.
    pub comment_id: String,
    pub members: Vec<String>,
    /// Screen-space rect of the pin badge.
    pub rect: egui::Rect,
    /// The comment's status, for its colour.
    pub status: CommentStatus,
    /// The comment text, shown on hover.
    pub text: String,
    /// The reviewer name, for the pin's spoken label.
    pub reviewer: String,
}

/// Pins for `slide_id` and `layer_id` (the layer being edited; `None` is the
/// base slide): comments in course order with a finite position. Stored
/// positions are slide pixels, so the transform scales them with the slide.
/// Overlapping badges share a count and cycle through their members.
#[must_use]
pub fn canvas_pins(
    course: &Course,
    slide_id: &str,
    layer_id: Option<&str>,
    t: &coursecraft_render::SlideTransform,
) -> Vec<CommentPin> {
    let mut pins: Vec<CommentPin> = Vec::new();
    // Overlap candidates come from a coarse grid with one pin-sized cell
    // per pin, so finding the pin a new badge overlaps stays near-constant
    // however many pins the slide holds (scanning every pin for every
    // comment was quadratic). Bounds and limits are the same for every
    // comment, so they are worked out once, before the loop.
    let bounds = t.slide_rect();
    let scale = t.scale();
    let slide_w = if scale > 0.0 && scale.is_finite() {
        f64::from(bounds.width() / scale)
    } else {
        0.0
    };
    let slide_h = if scale > 0.0 && scale.is_finite() {
        f64::from(bounds.height() / scale)
    } else {
        0.0
    };
    let limit_x = (slide_w * 2.0).max(1.0);
    let limit_y = (slide_h * 2.0).max(1.0);
    let size = egui::vec2(48.0, 20.0).min(bounds.size());
    let cell_w = size.x.max(1.0);
    let cell_h = size.y.max(1.0);
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    // The grid cells a rect touches, as an inclusive (min, max) cell range.
    let cell_range = |rect: &egui::Rect| {
        (
            (
                (rect.min.x / cell_w).floor() as i32,
                (rect.min.y / cell_h).floor() as i32,
            ),
            (
                (rect.max.x / cell_w).floor() as i32,
                (rect.max.y / cell_h).floor() as i32,
            ),
        )
    };
    for comment in &course.comments {
        if comment.slide_id != slide_id || comment.layer_id.as_deref() != layer_id {
            continue;
        }
        let (Some(x), Some(y)) = (comment.x, comment.y) else {
            continue;
        };
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        // Clamp in f64, before the f32 cast: a finite but huge position
        // (1e300) would become infinite as f32 and lose its pin, while the
        // clamp under the badge puts it at the slide edge instead.
        let x = x.clamp(-limit_x, limit_x) as f32;
        let y = y.clamp(-limit_y, limit_y) as f32;
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        let base = t.to_screen_pos(egui::pos2(x, y));
        if !base.x.is_finite() || !base.y.is_finite() {
            continue;
        }
        let number = pins.len().saturating_add(1);
        let center = bounds.shrink2(size * 0.5).clamp(base);
        let rect = egui::Rect::from_center_size(center, size);
        // The earliest-created pin this badge overlaps keeps the old
        // "first match in course order" behaviour.
        let ((min_cx, min_cy), (max_cx, max_cy)) = cell_range(&rect);
        let mut candidates: Vec<usize> = Vec::new();
        for cx in min_cx..=max_cx {
            for cy in min_cy..=max_cy {
                if let Some(list) = grid.get(&(cx, cy)) {
                    for &at in list {
                        if !candidates.contains(&at) {
                            candidates.push(at);
                        }
                    }
                }
            }
        }
        candidates.sort_unstable();
        let host = candidates
            .iter()
            .copied()
            .find(|&at| pins.get(at).is_some_and(|p| p.rect.intersects(rect)));
        if let Some(at) = host {
            if let Some(pin) = pins.get_mut(at) {
                pin.members.push(comment.id.clone());
            }
            continue;
        }
        let at = pins.len();
        pins.push(CommentPin {
            members: vec![comment.id.clone()],
            number,
            comment_id: comment.id.clone(),
            rect,
            status: comment.status,
            text: comment.text.clone(),
            reviewer: comment.reviewer.clone(),
        });
        for cx in min_cx..=max_cx {
            for cy in min_cy..=max_cy {
                grid.entry((cx, cy)).or_default().push(at);
            }
        }
    }
    pins
}

/// One comment with a timeline time, for a mark on the timeline ruler.
#[derive(Debug, Clone, PartialEq)]
pub struct TimedComment {
    /// The comment this mark belongs to.
    pub comment_id: String,
    pub members: Vec<String>,
    /// Timeline position in milliseconds.
    pub time_ms: u64,
    /// The comment's status, for its colour.
    pub status: CommentStatus,
    /// The comment text, shown on hover.
    pub text: String,
}

/// The comments with a time on `slide_id` and `layer_id`, in course order.
#[must_use]
pub fn timed_comments(
    course: &Course,
    slide_id: &str,
    layer_id: Option<&str>,
) -> Vec<TimedComment> {
    let mut by_time = HashMap::<u64, usize>::new();
    let mut out: Vec<TimedComment> = Vec::new();
    for comment in &course.comments {
        if comment.slide_id != slide_id || comment.layer_id.as_deref() != layer_id {
            continue;
        }
        if let Some(time_ms) = comment.time_ms {
            if let Some(mark) = by_time.get(&time_ms).and_then(|&i| out.get_mut(i)) {
                mark.members.push(comment.id.clone());
                continue;
            }
            by_time.insert(time_ms, out.len());
            out.push(TimedComment {
                members: vec![comment.id.clone()],
                comment_id: comment.id.clone(),
                time_ms,
                status: comment.status,
                text: comment.text.clone(),
            });
        }
    }
    out
}

pub(crate) fn next_member(ids: &[String], selected: Option<&str>) -> Option<String> {
    let index = ids.iter().position(|id| Some(id.as_str()) == selected);
    index
        .and_then(|i| ids.get(i + 1))
        .or_else(|| ids.first())
        .cloned()
}

pub(crate) fn group_label(count: usize) -> String {
    craft_i18n::fmt(
        tl!("{n} comments. Activate to cycle through them."),
        &[("n", &count.to_string())],
    )
}

/// Draw the canvas pins over the painted slide. Returns the id of a pin that
/// was clicked this frame; the caller selects it after drawing, so the
/// panel never changes under the painter. Hovering a pin shows its text.
pub fn draw_canvas_pins(
    editor: &Editor,
    ui: &egui::Ui,
    painter: &egui::Painter,
    pins: &[CommentPin],
) -> Option<String> {
    // A pin never steals a click meant for a tool that owns the canvas.
    let interactive = !crate::eyedropper::swallows_canvas_input(ui.ctx())
        && editor.ui.placement_tool.is_none()
        && editor.ui.crop_edit.is_none()
        && editor.ui.inline_edit.is_none();
    let p = coursecraft_render::palette(ui.ctx());
    let highlighted = editor.ui.comments_panel.highlighted_comment_id.clone();
    let mut clicked: Option<String> = None;
    for pin in pins {
        let sense = if interactive {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let resp = ui
            .interact(
                pin.rect,
                ui.scope_id()
                    .with("comment_pin")
                    .with(pin.comment_id.as_str()),
                sense,
            )
            .on_hover_text(if pin.members.len() > 1 {
                group_label(pin.members.len())
            } else if pin.text.trim().is_empty() {
                crate::tc!("comment status", status_label(pin.status)).to_owned()
            } else {
                pin.text.clone()
            });
        let who = if pin.reviewer.trim().is_empty() {
            tl!("Unknown reviewer").to_owned()
        } else {
            pin.reviewer.clone()
        };
        let label = craft_i18n::fmt(
            tl!("Comment {number} by {reviewer}: {text}"),
            &[
                ("number", &pin.number.to_string()),
                ("reviewer", &who),
                ("text", &pin.text),
            ],
        );
        let label = if pin.members.len() > 1 {
            group_label(pin.members.len())
        } else {
            label
        };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let fill = comment_status_color(pin.status, &p);
        let ink = if pin.status == CommentStatus::WontFix {
            p.app
        } else {
            egui::Color32::WHITE
        };
        painter.rect_filled(pin.rect, egui::CornerRadius::same(10), fill);
        painter.rect_stroke(
            pin.rect,
            egui::CornerRadius::same(10),
            egui::Stroke::new(1.0, p.app),
            egui::StrokeKind::Inside,
        );
        if highlighted
            .as_ref()
            .is_some_and(|id| pin.members.contains(id))
        {
            painter.rect_stroke(
                pin.rect.expand(2.0),
                egui::CornerRadius::same(12),
                egui::Stroke::new(2.0, p.text),
                egui::StrokeKind::Outside,
            );
        }
        painter.text(
            pin.rect.center(),
            egui::Align2::CENTER_CENTER,
            if pin.members.len() > 1 {
                format!("×{}", pin.members.len())
            } else {
                pin.number.to_string()
            },
            egui::FontId::new(10.0, egui::FontFamily::Name("ui-bold".into())),
            ink,
        );
        if interactive && resp.clicked() {
            clicked = next_member(&pin.members, highlighted.as_deref());
        }
    }
    clicked
}

/// One slide's comments in the panel, in display order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentGroup {
    /// The slide id the comments are on; `None` for the deleted-slide group.
    pub slide_id: Option<String>,
    /// The group heading ("Slide 3: Title", or "Slide deleted").
    pub label: String,
    /// Indices into `Course::comments`, parents before their replies.
    pub rows: Vec<usize>,
}

/// Whether `comment` passes the panel filters.
#[must_use]
pub fn comment_matches(comment: &Comment, state: &CommentsPanelState) -> bool {
    let needle = state.search.trim().to_lowercase();
    comment_matches_with_needle(comment, state, &needle)
}

/// [`comment_matches`] with the search needle already lowered once, so
/// filtering many comments does not redo that work for every row.
fn comment_matches_with_needle(
    comment: &Comment,
    state: &CommentsPanelState,
    needle: &str,
) -> bool {
    if state.status_filter.is_some_and(|s| s != comment.status) {
        return false;
    }
    if !state.reviewer_filter.is_empty() && comment.reviewer != state.reviewer_filter {
        return false;
    }
    if state.round_filter.is_some_and(|r| r != comment.round) {
        return false;
    }
    if !needle.is_empty()
        && !comment.text.to_lowercase().contains(needle)
        && !comment.reviewer.to_lowercase().contains(needle)
    {
        return false;
    }
    true
}

/// The heading for one slide's group. `play_index` maps a play slide's id
/// to its play-order index, built once by the caller so grouping many
/// slides stays linear instead of rescanning the slide list per group.
fn slide_group_label(course: &Course, slide_id: &str, play_index: &HashMap<&str, usize>) -> String {
    if let Some(&index) = play_index.get(slide_id) {
        let title = course
            .slides()
            .nth(index)
            .map_or("", |slide| slide.title.as_str())
            .trim();
        let name = if title.is_empty() { slide_id } else { title };
        return craft_i18n::fmt(
            tl!("Slide {n}: {name}"),
            &[("n", &index.saturating_add(1).to_string()), ("name", name)],
        );
    }
    match course.slide(slide_id) {
        Some(slide) => {
            let title = slide.title.trim();
            if title.is_empty() {
                slide_id.to_owned()
            } else {
                title.to_owned()
            }
        }
        None => tl!("Slide deleted").to_owned(),
    }
}

/// Append `root` and its replies to `out`.
fn append_thread(
    root: usize,
    comments: &[Comment],
    children: &HashMap<&str, Vec<usize>>,
    keep: &[bool],
    visited: &mut [bool],
    out: &mut Vec<usize>,
) {
    let mut stack = vec![root];
    while let Some(index) = stack.pop() {
        let Some(mark) = visited.get_mut(index) else {
            continue;
        };
        if *mark {
            continue;
        }
        *mark = true;
        out.push(index);
        if let Some(kids) = comments
            .get(index)
            .and_then(|c| children.get(c.id.as_str()))
        {
            stack.extend(
                kids.iter()
                    .rev()
                    .filter(|kid| keep.get(**kid).copied().unwrap_or(false))
                    .copied(),
            );
        }
    }
}

/// The filtered comments grouped by slide: play order first, then any other
/// slide still in the course, then "Slide deleted" last. Replies follow
/// their parent; a reply whose parent is filtered out stands on its own.
#[must_use]
pub fn grouped_comments(course: &Course, state: &CommentsPanelState) -> Vec<CommentGroup> {
    let comments = &course.comments;
    let needle = state.search.trim().to_lowercase();
    // Membership is a plain flag per comment, not a hash set of indices:
    // building the filtered grouping for a huge list then costs one linear
    // pass with no per-row hashing.
    let mut keep = vec![false; comments.len()];
    for (i, comment) in comments.iter().enumerate() {
        keep[i] = comment_matches_with_needle(comment, state, &needle);
    }
    let mut ordered: Vec<usize> = Vec::new();
    if comments.iter().all(|c| c.reply_to.is_none()) {
        // The common case (a review round of top-level comments): parents
        // before replies is already course order, so the kept rows are the
        // display order and no thread bookkeeping is needed at all.
        ordered.extend((0..comments.len()).filter(|&i| keep.get(i).copied().unwrap_or(false)));
    } else {
        let kept_ids: HashSet<&str> = comments
            .iter()
            .enumerate()
            .filter(|(i, _)| keep.get(*i).copied().unwrap_or(false))
            .map(|(_, c)| c.id.as_str())
            .collect();
        let mut children: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, comment) in comments.iter().enumerate() {
            if let Some(parent) = &comment.reply_to {
                children.entry(parent.as_str()).or_default().push(i);
            }
        }
        let mut visited = vec![false; comments.len()];
        for (i, comment) in comments.iter().enumerate() {
            if !keep.get(i).copied().unwrap_or(false) {
                continue;
            }
            let parent_kept = comment
                .reply_to
                .as_ref()
                .is_some_and(|parent| kept_ids.contains(parent.as_str()));
            if !parent_kept {
                append_thread(i, comments, &children, &keep, &mut visited, &mut ordered);
            }
        }
        // Anything left is part of a reply cycle in a hand-edited file: show it
        // in course order rather than dropping it.
        for i in 0..comments.len() {
            if keep.get(i).copied().unwrap_or(false)
                && visited.get_mut(i).is_some_and(|mark| {
                    let was = *mark;
                    *mark = true;
                    !was
                })
            {
                ordered.push(i);
            }
        }
    }
    // One pass into per-slide buckets (hash lookups, not a scan of every
    // comment for every slide), so grouping stays linear in the comment
    // count however many slides and comments the course holds.
    let all_ids: Vec<&str> = course.all_slide_ids().collect();
    let known_slides: HashSet<&str> = all_ids.iter().copied().collect();
    let mut slide_order: Vec<String> = Vec::new();
    let mut group_at: HashMap<String, usize> = HashMap::new();
    let mut play_index: HashMap<&str, usize> = HashMap::new();
    for (index, slide) in course.slides().enumerate() {
        play_index.insert(slide.id.as_str(), index);
        group_at.insert(slide.id.clone(), slide_order.len());
        slide_order.push(slide.id.clone());
    }
    for id in &all_ids {
        if !group_at.contains_key(*id) {
            group_at.insert((*id).to_owned(), slide_order.len());
            slide_order.push((*id).to_owned());
        }
    }
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); slide_order.len()];
    let mut deleted: Vec<usize> = Vec::new();
    for &i in &ordered {
        let Some(comment) = comments.get(i) else {
            continue;
        };
        if !known_slides.contains(comment.slide_id.as_str()) {
            deleted.push(i);
        } else if let Some(&at) = group_at.get(comment.slide_id.as_str())
            && let Some(bucket) = buckets.get_mut(at)
        {
            bucket.push(i);
        }
    }
    let mut groups: Vec<CommentGroup> = Vec::new();
    for (at, slide_id) in slide_order.iter().enumerate() {
        let Some(rows) = buckets.get(at) else {
            continue;
        };
        if !rows.is_empty() {
            groups.push(CommentGroup {
                slide_id: Some(slide_id.clone()),
                label: slide_group_label(course, slide_id, &play_index),
                rows: rows.clone(),
            });
        }
    }
    if !deleted.is_empty() {
        groups.push(CommentGroup {
            slide_id: None,
            label: tl!("Slide deleted").to_owned(),
            rows: deleted,
        });
    }
    groups
}

/// The distinct reviewer names in the course, in first-appearance order.
#[must_use]
pub fn distinct_reviewers(course: &Course) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for comment in &course.comments {
        if !comment.reviewer.trim().is_empty() && seen.insert(comment.reviewer.as_str()) {
            out.push(comment.reviewer.clone());
        }
    }
    out
}

/// The distinct review rounds in the course, ascending.
#[must_use]
pub fn distinct_rounds(course: &Course) -> Vec<u32> {
    course
        .comments
        .iter()
        .map(|c| c.round)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The heading word for a comment status.
#[must_use]
pub fn status_label(status: CommentStatus) -> &'static str {
    match status {
        CommentStatus::Open => "Open",
        CommentStatus::Fixed => "Fixed",
        CommentStatus::WontFix => "Won't fix",
    }
}

/// Whether the first strong character of `text` is right-to-left (a Hebrew
/// or Arabic-script letter), so the text should align to the right.
#[must_use]
pub fn text_is_rtl(text: &str) -> bool {
    for c in text.chars() {
        let cp = c as u32;
        let rtl = matches!(cp, 0x0590..=0x05FF | 0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF);
        if rtl {
            return true;
        }
        if c.is_alphabetic() {
            return false;
        }
    }
    false
}

/// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let month = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Unix seconds as an ISO 8601 UTC timestamp ("2026-12-21T10:00:00Z").
#[must_use]
pub fn iso8601_utc(unix_seconds: u64) -> String {
    let days = i64::try_from(unix_seconds / 86_400).unwrap_or(0);
    let tod = unix_seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60,
    )
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A comment's date in the reader's own time: "21 Dec 2026, 10:00".
fn shown_date(date: &str) -> String {
    let Ok(at) = chrono::DateTime::parse_from_rfc3339(date.trim()) else {
        // Not a timestamp: show it as the file has it.
        return date.to_owned();
    };
    let unix = at.timestamp();
    readable_date(unix.saturating_add(crate::clock::utc_offset_seconds(unix)))
}

/// Seconds since 1970, in the time zone to show, as "21 Dec 2026, 10:00".
#[must_use]
pub(crate) fn readable_date(local_seconds: i64) -> String {
    let (year, month, day) = civil_from_days(local_seconds.div_euclid(86_400));
    let minutes = local_seconds.rem_euclid(86_400) / 60;
    let month = usize::try_from(month)
        .ok()
        .and_then(|m| MONTHS.get(m.checked_sub(1)?))
        .copied()
        .unwrap_or_default();
    crate::i18n::translate_with(
        "{day} {month} {year}, {time}",
        &[
            ("day", &day.to_string()),
            ("month", tl!(month)),
            ("year", &year.to_string()),
            ("time", &format!("{:02}:{:02}", minutes / 60, minutes % 60)),
        ],
    )
}

/// The current time as an ISO 8601 UTC timestamp, for a new reply.
#[must_use]
pub fn now_iso8601() -> String {
    iso8601_utc(crate::clock::unix_seconds())
}

/// A reviewer name fit for the engine: trimmed and capped at 512 bytes
/// without splitting a character.
pub(crate) fn capped_name(name: &str) -> String {
    let trimmed = name.trim();
    let mut out = String::new();
    for c in trimmed.chars() {
        if out.len() + c.len_utf8() > 512 {
            break;
        }
        out.push(c);
    }
    out
}

impl Editor {
    /// Jump to a comment: select its slide and layer, move the timeline
    /// playhead to its time and highlight its pin. A comment on a deleted
    /// slide only gets highlighted, with a note saying so.
    pub fn jump_to_comment(&mut self, comment: &Comment) {
        self.ui.comments_panel.highlighted_comment_id = Some(comment.id.clone());
        let Some(slide) = self.session.course.slide(&comment.slide_id) else {
            self.set_status(tl!("This comment is on a deleted slide"));
            return;
        };
        let layer = comment
            .layer_id
            .as_ref()
            .filter(|layer_id| slide.layers.iter().any(|layer| &layer.id == *layer_id));
        let previous_slide = self.selection.slide.clone();
        let on_master = self.session.course.master(&comment.slide_id).is_some();
        self.selection.also_slides.clear();
        self.selection.slide = comment.slide_id.clone();
        self.selection.layer = layer.cloned();
        self.selection.clear_objects();
        self.selection.repair(&self.session.course);
        self.ui.story_view = false;
        if on_master {
            // A master is edited in Master View, never as a normal slide
            // (the same rule as a preview "Why?" link to a master trigger).
            self.ui.master_view = true;
            self.ui.feedback_layouts_view = false;
            self.ui.master_view_return_slide =
                if self.session.course.play_slide(&previous_slide).is_some() {
                    Some(previous_slide)
                } else {
                    self.ui.master_view_return_slide.take()
                };
            self.ui.properties_tab = crate::PropertiesTab::Slide;
            if !self.ui.dock.reveal_inspector_requested {
                self.ui.dock.shown_inspector = self.ui.properties_tab;
            }
        } else if self.session.course.play_slide(&comment.slide_id).is_some() {
            self.ui.master_view = false;
            self.ui.feedback_layouts_view = false;
            self.ui.master_view_return_slide = None;
        }
        if let Some(time_ms) = comment.time_ms {
            let target = u32::try_from(time_ms).unwrap_or(u32::MAX);
            self.ui.timeline.playhead_ms = target;
            self.ui.timeline.play_origin_ms = target;
            // Re-sync the playback tracker to the new slide now: the next
            // frame's slide-change check would otherwise return the
            // playhead to 0.
            let duration_ms = match self
                .selection
                .layer
                .as_deref()
                .and_then(|lid| slide.layer(lid))
            {
                Some(layer) => layer.duration_ms,
                None => slide.duration_ms,
            };
            self.timeline_playback.sync_slide_indexed(
                &self.session.course,
                &comment.slide_id,
                duration_ms,
                &self.media,
                Some(self.media.index()),
                Some(self.session.playback_revision),
                target,
            );
        }
    }

    /// Select a comment from its canvas pin or timeline mark: jump to it
    /// (slide, layer and time), highlight its pin and open the Comments
    /// panel on it. The pin itself is editor chrome, not a course object.
    pub fn select_comment(&mut self, comment: &Comment) {
        let state = &mut self.ui.comments_panel;
        if !comment_matches(comment, state) {
            state.status_filter = None;
            state.round_filter = None;
            state.search.clear();
            state.reviewer_filter.clear();
        }
        state.reveal_pending = true;
        self.jump_to_comment(comment);
        crate::panels::open_at(self, crate::dock::Panel::Comments, None);
    }

    /// Export every comment as a review CSV through the save picker
    /// (the same file reviewers send back; see `docs/spec/review-csv.md`).
    pub fn export_comments_csv(&mut self) {
        if let Some(result) = self.run("comments.export_csv", json!({}))
            && let Some(csv) = result.get("csv").and_then(serde_json::Value::as_str)
        {
            self.pending_requests.push(EditorRequest::SaveText {
                text: csv.to_owned(),
                file_name: "course-comments.csv".to_owned(),
            });
            self.set_status(tl!("Comments exported"));
        }
    }

    /// Send the open reply draft as a `comment.reply` (one undo step). The
    /// author name comes from the settings, as edited in the reply box.
    pub fn send_comment_reply(&mut self) {
        let state = &self.ui.comments_panel;
        let (Some(parent_id), draft) = (state.reply_to.clone(), state.reply_draft.clone()) else {
            return;
        };
        if draft.trim().is_empty() {
            self.set_status(tl!("Write a reply first"));
            return;
        }
        let mut name = capped_name(&state.reply_name);
        if name.is_empty() {
            name = capped_name(&self.ui.prefs.author_name);
        }
        let result = self.run(
            "comment.reply",
            json!({
                "reply_to": parent_id,
                "text": draft,
                "reviewer": name,
                "date": now_iso8601(),
            }),
        );
        if result.is_some() {
            if !name.is_empty() && self.ui.prefs.author_name != name {
                self.ui.prefs.author_name.clone_from(&name);
                self.pending_requests
                    .push(EditorRequest::SetAuthorName(name));
            }
            self.ui.comments_panel.reply_to = None;
            self.ui.comments_panel.reply_draft.clear();
            self.set_status(tl!("Reply added"));
        }
    }
}

/// What a click in the panel asked for, run after drawing so the course and
/// the panel state are never borrowed while they change.
enum PanelAction {
    Jump(String),
    SetStatus(String, CommentStatus),
    Delete(String),
    SendReply,
    Export,
}

fn run_action(editor: &mut Editor, action: PanelAction) {
    match action {
        PanelAction::Jump(id) => {
            if let Some(comment) = editor.session.course.comment(&id).cloned() {
                editor.jump_to_comment(&comment);
            }
        }
        PanelAction::SetStatus(id, status) => {
            editor.run(
                "comment.set_status",
                json!({ "id": id, "status": status.as_str() }),
            );
        }
        PanelAction::Delete(id) => {
            if editor.run("comment.delete", json!({ "id": id })).is_some() {
                let state = &mut editor.ui.comments_panel;
                if state.highlighted_comment_id.as_deref() == Some(id.as_str()) {
                    state.highlighted_comment_id = None;
                }
                if state.reply_to.as_deref() == Some(id.as_str()) {
                    state.reply_to = None;
                    state.reply_draft.clear();
                }
                state.pending_delete = None;
                editor.set_status(tl!("Comment deleted"));
            }
        }
        PanelAction::SendReply => editor.send_comment_reply(),
        PanelAction::Export => editor.export_comments_csv(),
    }
}

/// Rebuild the cached groups, reviewer list and rounds when the course
/// revision, a filter or the language changed since they were built; the
/// panel then just draws them each frame.
fn ensure_comments_cache(editor: &mut Editor) {
    let state = &editor.ui.comments_panel;
    let lang = crate::i18n::current();
    if state.cached_revision == Some(editor.session.revision)
        && state.cached_status_filter == state.status_filter
        && state.cached_reviewer_filter == state.reviewer_filter
        && state.cached_round_filter == state.round_filter
        && state.cached_search == state.search
        && state.cached_lang == Some(lang)
    {
        return;
    }
    let course = &editor.session.course;
    let groups = grouped_comments(course, state);
    let reviewers = distinct_reviewers(course);
    let rounds = distinct_rounds(course);
    let state = &mut editor.ui.comments_panel;
    state.cached_revision = Some(editor.session.revision);
    state.cached_status_filter = state.status_filter;
    state
        .cached_reviewer_filter
        .clone_from(&state.reviewer_filter);
    state.cached_round_filter = state.round_filter;
    state.cached_search.clone_from(&state.search);
    state.cached_lang = Some(lang);
    state.cached_groups = groups;
    state.cached_reviewers = reviewers;
    state.cached_rounds = rounds;
}

/// Draw the Comments panel body.
pub fn show(editor: &mut Editor, ui: &mut egui::Ui) {
    ensure_comments_cache(editor);
    let total = editor.session.course.comments.len();
    let taken = &mut editor.ui.comments_panel;
    let groups = std::mem::take(&mut taken.cached_groups);
    let reviewers = std::mem::take(&mut taken.cached_reviewers);
    let rounds = std::mem::take(&mut taken.cached_rounds);
    let shown: usize = groups.iter().map(|g| g.rows.len()).sum();
    let palette = coursecraft_render::palette(ui.ctx());
    let mut actions: Vec<PanelAction> = Vec::new();

    egui::Frame::NONE
        .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
        .show(ui, |ui| {
            ui.heading(tl!("Comments"));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(craft_i18n::fmt(
                    tl!("Showing {shown} of {total} comments"),
                    &[("shown", &shown.to_string()), ("total", &total.to_string())],
                ));
                let export = ui
                    .add_enabled(total > 0, egui::Button::new(tl!("Export comments (CSV)")))
                    .on_disabled_hover_text(tl!("No comments to export"));
                if export.clicked() {
                    actions.push(PanelAction::Export);
                }
            });
            ui.add_space(6.0);
            filters(editor, ui, &reviewers, &rounds);
            ui.separator();
            if total == 0 {
                ui.label(tl!(
                    "No comments yet. Import feedback from reviewers, or publish for review."
                ));
            } else if shown == 0 {
                ui.label(tl!("No comments match these filters."));
            }
            // Only rows near the viewport are drawn: with thousands of
            // comments, laying out every row every frame freezes the
            // editor. Skipped rows leave a spacer of their estimated (or
            // last measured) height, so the scrollbar stays honest; the
            // row being replied to, asked to delete, or about to be
            // revealed is always drawn. Consecutive skipped rows share one
            // spacer allocation between drawn rows: allocating a widget
            // per skipped row made a frame over a huge list cost as much
            // as drawing it.
            egui::ScrollArea::vertical()
                .id_salt("comments_panel_scroll")
                .auto_shrink([false, false])
                .show_viewport(ui, |ui, viewport| {
                    let width = ui.available_width();
                    let margin = viewport.height().max(300.0);
                    let top = viewport.top() - margin;
                    let bottom = viewport.bottom() + margin;
                    let mut y = 0.0f32;
                    // Height of the current run of skipped rows/headers,
                    // flushed as a single spacer before the next drawn row.
                    let mut skipped = 0.0f32;
                    for group in &groups {
                        let header_h = 24.0;
                        if y + header_h >= top && y <= bottom {
                            if skipped > 0.0 {
                                ui.allocate_exact_size(
                                    egui::vec2(width, skipped),
                                    egui::Sense::hover(),
                                );
                                skipped = 0.0;
                            }
                            ui.add_space(4.0);
                            let resp = ui.label(
                                egui::RichText::new(craft_i18n::fmt(
                                    tl!("{label} ({n})"),
                                    &[
                                        ("label", &group.label),
                                        ("n", &group.rows.len().to_string()),
                                    ],
                                ))
                                .strong(),
                            );
                            y += resp.rect.height() + 4.0;
                        } else {
                            skipped += header_h;
                            y += header_h;
                        }
                        for &row in &group.rows {
                            let Some(stored) = editor.session.course.comments.get(row) else {
                                continue;
                            };
                            let height = estimated_row_height(editor, stored, width);
                            let state = &editor.ui.comments_panel;
                            let force_draw = state.reply_to.as_deref() == Some(stored.id.as_str())
                                || state.pending_delete.as_deref() == Some(stored.id.as_str())
                                || (state.reveal_pending
                                    && state.highlighted_comment_id.as_deref()
                                        == Some(stored.id.as_str()));
                            if force_draw || (y + height >= top && y <= bottom) {
                                if skipped > 0.0 {
                                    ui.allocate_exact_size(
                                        egui::vec2(width, skipped),
                                        egui::Sense::hover(),
                                    );
                                    skipped = 0.0;
                                }
                                // One row at a time from the course, instead
                                // of cloning every comment before the frame.
                                let comment = stored.clone();
                                let measured =
                                    comment_row(editor, ui, &palette, &comment, &mut actions);
                                let width_key = (width / 10.0).max(0.0) as u32;
                                editor
                                    .ui
                                    .comments_panel
                                    .row_heights
                                    .insert(comment.id.clone(), (width_key, measured));
                                y += measured;
                            } else {
                                skipped += height;
                                y += height;
                            }
                        }
                    }
                    if skipped > 0.0 {
                        ui.allocate_exact_size(egui::vec2(width, skipped), egui::Sense::hover());
                    }
                });
        });
    let back = &mut editor.ui.comments_panel;
    back.cached_groups = groups;
    back.cached_reviewers = reviewers;
    back.cached_rounds = rounds;
    for action in actions {
        run_action(editor, action);
    }
}

/// The filter row: search text plus status, reviewer and round choices.
fn filters(editor: &mut Editor, ui: &mut egui::Ui, reviewers: &[String], rounds: &[u32]) {
    let state = &mut editor.ui.comments_panel;
    ui.horizontal(|ui| {
        ui.label(tl!("Search"));
        crate::widgets::text_field(
            ui,
            egui::TextEdit::singleline(&mut state.search)
                .align(egui::Align2::LEFT_CENTER)
                .id(egui::Id::unique("comments_panel_search"))
                .hint_text(tl!("Search comments"))
                .desired_width(ui.available_width().max(120.0)),
        );
    });
    ui.horizontal_wrapped(|ui| {
        let status_text = state.status_filter.map_or_else(
            || tl!("All statuses").to_owned(),
            |s| crate::tc!("comment status", status_label(s)).to_owned(),
        );
        egui::ComboBox::from_id_salt("comments_status_filter")
            .selected_text(status_text)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(state.status_filter.is_none(), tl!("All statuses"))
                    .clicked()
                {
                    state.status_filter = None;
                }
                for status in [
                    CommentStatus::Open,
                    CommentStatus::Fixed,
                    CommentStatus::WontFix,
                ] {
                    if ui
                        .selectable_label(
                            state.status_filter == Some(status),
                            crate::tc!("comment status", status_label(status)),
                        )
                        .clicked()
                    {
                        state.status_filter = Some(status);
                    }
                }
            });
        let reviewer_text = if state.reviewer_filter.is_empty() {
            tl!("All reviewers").to_owned()
        } else {
            state.reviewer_filter.clone()
        };
        egui::ComboBox::from_id_salt("comments_reviewer_filter")
            .selected_text(reviewer_text)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(state.reviewer_filter.is_empty(), tl!("All reviewers"))
                    .clicked()
                {
                    state.reviewer_filter.clear();
                }
                for reviewer in reviewers {
                    let chosen = ui
                        .selectable_label(&state.reviewer_filter == reviewer, reviewer.clone())
                        .clicked();
                    if chosen {
                        state.reviewer_filter.clone_from(reviewer);
                    }
                }
            });
        let round_text = state.round_filter.map_or_else(
            || tl!("All rounds").to_owned(),
            |round| craft_i18n::fmt(tl!("Round {round}"), &[("round", &round.to_string())]),
        );
        egui::ComboBox::from_id_salt("comments_round_filter")
            .selected_text(round_text)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(state.round_filter.is_none(), tl!("All rounds"))
                    .clicked()
                {
                    state.round_filter = None;
                }
                for round in rounds {
                    let label =
                        craft_i18n::fmt(tl!("Round {round}"), &[("round", &round.to_string())]);
                    if ui
                        .selectable_label(state.round_filter == Some(*round), label)
                        .clicked()
                    {
                        state.round_filter = Some(*round);
                    }
                }
            });
        let filtered = state.status_filter.is_some()
            || !state.reviewer_filter.is_empty()
            || state.round_filter.is_some()
            || !state.search.trim().is_empty();
        if filtered && ui.button(tl!("Clear filters")).clicked() {
            state.status_filter = None;
            state.reviewer_filter.clear();
            state.round_filter = None;
            state.search.clear();
        }
    });
}

/// How tall a comment row is likely to be at this panel width: measured
/// last time it was drawn, else estimated from its text (header line,
/// wrapped text lines, actions line, and the reply form when it is open).
fn estimated_row_height(editor: &Editor, comment: &Comment, width: f32) -> f32 {
    let width_key = (width / 10.0).max(0.0) as u32;
    if let Some(&(measured_key, h)) = editor
        .ui
        .comments_panel
        .row_heights
        .get(comment.id.as_str())
        && measured_key == width_key
    {
        return h;
    }
    let chars_per_line = (width / 6.5).max(10.0);
    let mut lines = 0usize;
    for part in comment.text.split('\n') {
        let chars = part.chars().count().max(1) as f32;
        lines = lines.saturating_add((chars / chars_per_line).ceil() as usize);
    }
    let mut height = 62.0 + (lines.max(1) as f32) * 15.0;
    if editor.ui.comments_panel.reply_to.as_deref() == Some(comment.id.as_str()) {
        height += 110.0;
    }
    height
}

/// One comment row: header (click or Enter jumps to it), text, and the
/// status, reply and delete actions. Every row draws at normal visibility.
/// Returns the height the row took, for the viewport culling cache.
fn comment_row(
    editor: &mut Editor,
    ui: &mut egui::Ui,
    palette: &coursecraft_render::Palette,
    comment: &Comment,
    actions: &mut Vec<PanelAction>,
) -> f32 {
    let state = &mut editor.ui.comments_panel;
    let highlighted = state.highlighted_comment_id.as_deref() == Some(comment.id.as_str());
    let fill = if highlighted {
        palette.raised
    } else {
        egui::Color32::TRANSPARENT
    };
    let is_reply = comment.reply_to.is_some();
    let row = egui::Frame::NONE
        .fill(fill)
        .inner_margin(egui::Margin::symmetric(6, 4))
        .show(ui, |ui| {
            if is_reply {
                ui.indent(
                    egui::Id::unique(("comment_reply_indent", &comment.id)),
                    |ui| {
                        comment_body(editor, ui, palette, comment, actions);
                    },
                );
            } else {
                comment_body(editor, ui, palette, comment, actions);
            }
        });
    if highlighted && std::mem::take(&mut editor.ui.comments_panel.reveal_pending) {
        row.response.scroll_to_me(Some(egui::Align::Center));
    }
    row.response.rect.height()
}

fn comment_body(
    editor: &mut Editor,
    ui: &mut egui::Ui,
    palette: &coursecraft_render::Palette,
    comment: &Comment,
    actions: &mut Vec<PanelAction>,
) {
    let author_name = editor.ui.prefs.author_name.clone();
    let state = &mut editor.ui.comments_panel;
    ui.horizontal_wrapped(|ui| {
        let who = if comment.reviewer.trim().is_empty() {
            tl!("Unknown reviewer").to_owned()
        } else {
            comment.reviewer.clone()
        };
        let jump_label = craft_i18n::fmt(tl!("Go to comment by {reviewer}"), &[("reviewer", &who)]);
        let resp = ui
            .button(egui::RichText::new(who).strong())
            .on_hover_text(tl!("Go to this comment"));
        let jump = jump_label.clone();
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, jump.clone()));
        if resp.clicked() {
            actions.push(PanelAction::Jump(comment.id.clone()));
        }
        if !comment.date.is_empty() {
            ui.label(
                egui::RichText::new(shown_date(&comment.date))
                    .small()
                    .color(palette.text_secondary),
            );
        }
        ui.label(
            egui::RichText::new(craft_i18n::fmt(
                tl!("Round {round}"),
                &[("round", &comment.round.to_string())],
            ))
            .small()
            .color(palette.text_secondary),
        );
        if let Some(ms) = comment.time_ms {
            let at = u32::try_from(ms).unwrap_or(u32::MAX);
            ui.label(
                egui::RichText::new(crate::timeline::format_timeline_ms(at))
                    .small()
                    .color(palette.text_secondary),
            );
        }
    });
    // The comment text itself is a second way to jump (click); the header
    // button above is the keyboard path. Right-to-left text aligns right.
    let text_resp = if text_is_rtl(&comment.text) {
        let mut resp = None;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
            resp = Some(
                ui.add(
                    egui::Label::new(comment.text.clone())
                        .wrap()
                        .sense(egui::Sense::click()),
                ),
            );
        });
        resp
    } else {
        Some(
            ui.add(
                egui::Label::new(comment.text.clone())
                    .wrap()
                    .sense(egui::Sense::click()),
            ),
        )
    };
    if let Some(resp) = text_resp {
        resp.clone().on_hover_text(tl!("Go to this comment"));
        if resp.clicked() {
            actions.push(PanelAction::Jump(comment.id.clone()));
        }
    }
    ui.horizontal_wrapped(|ui| {
        let current = crate::tc!("comment status", status_label(comment.status)).to_owned();
        egui::ComboBox::from_id_salt(("comment_status", comment.id.clone()))
            .selected_text(current)
            .show_ui(ui, |ui| {
                for status in [
                    CommentStatus::Open,
                    CommentStatus::Fixed,
                    CommentStatus::WontFix,
                ] {
                    if ui
                        .selectable_label(
                            comment.status == status,
                            crate::tc!("comment status", status_label(status)),
                        )
                        .clicked()
                        && status != comment.status
                    {
                        actions.push(PanelAction::SetStatus(comment.id.clone(), status));
                    }
                }
            });
        let replying = state.reply_to.as_deref() == Some(comment.id.as_str());
        if ui
            .button(if replying {
                tl!("Close reply")
            } else {
                tl!("Reply")
            })
            .clicked()
        {
            if replying {
                state.reply_to = None;
                state.reply_draft.clear();
            } else {
                state.reply_to = Some(comment.id.clone());
                state.reply_draft.clear();
                if state.reply_name.trim().is_empty() {
                    state.reply_name.clone_from(&author_name);
                }
            }
        }
        if state.pending_delete.as_deref() == Some(comment.id.as_str()) {
            ui.label(tl!("Delete this comment?"));
            if ui.button(tl!("Delete")).clicked() {
                actions.push(PanelAction::Delete(comment.id.clone()));
            }
            if ui.button(tl!("Cancel")).clicked() {
                state.pending_delete = None;
            }
        } else if ui.button(tl!("Delete")).clicked() {
            state.pending_delete = Some(comment.id.clone());
        }
    });
    if state.reply_to.as_deref() == Some(comment.id.as_str()) {
        reply_form(editor, ui, actions);
    }
}

fn reply_form(editor: &mut Editor, ui: &mut egui::Ui, actions: &mut Vec<PanelAction>) {
    let state = &mut editor.ui.comments_panel;
    ui.horizontal(|ui| {
        ui.label(tl!("Your name"));
        crate::widgets::text_field(
            ui,
            egui::TextEdit::singleline(&mut state.reply_name)
                .align(egui::Align2::LEFT_CENTER)
                .id(egui::Id::unique("comments_panel_reply_name"))
                .hint_text(tl!("Your name"))
                .desired_width(180.0),
        );
    });
    crate::widgets::text_field(
        ui,
        egui::TextEdit::multiline(&mut state.reply_draft)
            .id(egui::Id::unique("comments_panel_reply_draft"))
            .hint_text(tl!("Write a reply"))
            .desired_rows(3)
            .desired_width(ui.available_width().max(160.0)),
    );
    ui.horizontal(|ui| {
        let can_send = !state.reply_draft.trim().is_empty();
        let send = ui
            .add_enabled(can_send, egui::Button::new(tl!("Send reply")))
            .on_disabled_hover_text(tl!("Write a reply first"));
        if send.clicked() {
            actions.push(PanelAction::SendReply);
        }
        if ui.button(tl!("Cancel")).clicked() {
            state.reply_to = None;
            state.reply_draft.clear();
        }
    });
}
