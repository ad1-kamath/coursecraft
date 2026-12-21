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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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
    for comment in &course.comments {
        if comment.slide_id != slide_id || comment.layer_id.as_deref() != layer_id {
            continue;
        }
        let (Some(x), Some(y)) = (comment.x, comment.y) else {
            continue;
        };
        let x = x as f32;
        let y = y as f32;
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        let base = t.to_screen_pos(egui::pos2(x, y));
        if !base.x.is_finite() || !base.y.is_finite() {
            continue;
        }
        let number = pins.len().saturating_add(1);
        let bounds = t.slide_rect();
        let size = egui::vec2(48.0, 20.0).min(bounds.size());
        let center = bounds.shrink2(size * 0.5).clamp(base);
        let rect = egui::Rect::from_center_size(center, size);
        if let Some(pin) = pins.iter_mut().find(|p| p.rect.intersects(rect)) {
            pin.members.push(comment.id.clone());
            continue;
        }
        pins.push(CommentPin {
            members: vec![comment.id.clone()],
            number,
            comment_id: comment.id.clone(),
            rect,
            status: comment.status,
            text: comment.text.clone(),
            reviewer: comment.reviewer.clone(),
        });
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
                tl!(status_label(pin.status)).to_owned()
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
            egui::FontId::new(10.0, egui::FontFamily::Name("inter-bold".into())),
            ink,
        );
        if interactive && resp.clicked() {
            clicked = next_member(&pin.members, highlighted.as_deref());
        }
    }
    clicked
}

/// One slide's comments in the panel, in display order.
#[derive(Debug, Clone, PartialEq)]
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
    if state.status_filter.is_some_and(|s| s != comment.status) {
        return false;
    }
    if !state.reviewer_filter.is_empty() && comment.reviewer != state.reviewer_filter {
        return false;
    }
    if state.round_filter.is_some_and(|r| r != comment.round) {
        return false;
    }
    let needle = state.search.trim().to_lowercase();
    if !needle.is_empty()
        && !comment.text.to_lowercase().contains(&needle)
        && !comment.reviewer.to_lowercase().contains(&needle)
    {
        return false;
    }
    true
}

/// The heading for one slide's group.
fn slide_group_label(course: &Course, slide_id: &str) -> String {
    if let Some(index) = course.slide_index(slide_id) {
        let title = course
            .slides()
            .nth(index)
            .map_or("", |slide| slide.title.as_str())
            .trim();
        let name = if title.is_empty() { slide_id } else { title };
        return format!("Slide {}: {name}", index.saturating_add(1));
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
    children: &HashMap<String, Vec<usize>>,
    keep: &HashSet<usize>,
    visited: &mut HashSet<usize>,
    out: &mut Vec<usize>,
) {
    let mut stack = vec![root];
    while let Some(index) = stack.pop() {
        if !visited.insert(index) {
            continue;
        }
        out.push(index);
        if let Some(kids) = comments.get(index).and_then(|c| children.get(&c.id)) {
            stack.extend(kids.iter().rev().filter(|kid| keep.contains(*kid)).copied());
        }
    }
}

/// The filtered comments grouped by slide: play order first, then any other
/// slide still in the course, then "Slide deleted" last. Replies follow
/// their parent; a reply whose parent is filtered out stands on its own.
#[must_use]
pub fn grouped_comments(course: &Course, state: &CommentsPanelState) -> Vec<CommentGroup> {
    let comments = &course.comments;
    let keep: HashSet<usize> = comments
        .iter()
        .enumerate()
        .filter(|(_, c)| comment_matches(c, state))
        .map(|(i, _)| i)
        .collect();
    let kept_ids: HashSet<_> = keep
        .iter()
        .filter_map(|&i| comments.get(i).map(|c| &c.id))
        .collect();
    let mut children: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, comment) in comments.iter().enumerate() {
        if let Some(parent) = &comment.reply_to {
            children.entry(parent.clone()).or_default().push(i);
        }
    }
    let mut ordered: Vec<usize> = Vec::new();
    let mut visited: HashSet<usize> = HashSet::new();
    for (i, comment) in comments.iter().enumerate() {
        if !keep.contains(&i) {
            continue;
        }
        let parent_kept = comment
            .reply_to
            .as_ref()
            .is_some_and(|parent| kept_ids.contains(parent));
        if !parent_kept {
            append_thread(i, comments, &children, &keep, &mut visited, &mut ordered);
        }
    }
    // Anything left is part of a reply cycle in a hand-edited file: show it
    // in course order rather than dropping it.
    for i in 0..comments.len() {
        if keep.contains(&i) && visited.insert(i) {
            ordered.push(i);
        }
    }
    let mut slide_order: Vec<String> = course.slides().map(|s| s.id.clone()).collect();
    for id in course.all_slide_ids() {
        if !slide_order.iter().any(|known| known == id) {
            slide_order.push(id.to_owned());
        }
    }
    let mut groups: Vec<CommentGroup> = Vec::new();
    for slide_id in &slide_order {
        let rows: Vec<usize> = ordered
            .iter()
            .copied()
            .filter(|&i| comments.get(i).is_some_and(|c| &c.slide_id == slide_id))
            .collect();
        if !rows.is_empty() {
            groups.push(CommentGroup {
                slide_id: Some(slide_id.clone()),
                label: slide_group_label(course, slide_id),
                rows,
            });
        }
    }
    let deleted: Vec<usize> = ordered
        .iter()
        .copied()
        .filter(|&i| {
            comments
                .get(i)
                .is_some_and(|c| course.comment_slide_deleted(c))
        })
        .collect();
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
    let mut seen: Vec<String> = Vec::new();
    for comment in &course.comments {
        if !comment.reviewer.trim().is_empty() && !seen.contains(&comment.reviewer) {
            seen.push(comment.reviewer.clone());
        }
    }
    seen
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

/// The current time as an ISO 8601 UTC timestamp, for a new reply.
#[must_use]
pub fn now_iso8601() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    iso8601_utc(secs)
}

/// A reviewer name fit for the engine: trimmed and capped at 512 bytes
/// without splitting a character.
fn capped_name(name: &str) -> String {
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
        self.selection.also_slides.clear();
        self.selection.slide = comment.slide_id.clone();
        self.selection.layer = layer.cloned();
        self.selection.clear_objects();
        self.selection.repair(&self.session.course);
        self.ui.story_view = false;
        if self.session.course.play_slide(&comment.slide_id).is_some() {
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
            if !name.is_empty() {
                self.ui.prefs.author_name.clone_from(&name);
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

/// Draw the Comments panel body.
pub fn show(editor: &mut Editor, ui: &mut egui::Ui) {
    let comments = editor.session.course.comments.clone();
    let reviewers = distinct_reviewers(&editor.session.course);
    let rounds = distinct_rounds(&editor.session.course);
    let groups = grouped_comments(&editor.session.course, &editor.ui.comments_panel);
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
                    &[
                        ("shown", &shown.to_string()),
                        ("total", &comments.len().to_string()),
                    ],
                ));
                let export = ui
                    .add_enabled(
                        !comments.is_empty(),
                        egui::Button::new(tl!("Export comments (CSV)")),
                    )
                    .on_disabled_hover_text(tl!("No comments to export"));
                if export.clicked() {
                    actions.push(PanelAction::Export);
                }
            });
            ui.add_space(6.0);
            filters(editor, ui, &reviewers, &rounds);
            ui.separator();
            if comments.is_empty() {
                ui.label(tl!(
                    "No comments yet. Import feedback from reviewers, or publish for review."
                ));
            } else if shown == 0 {
                ui.label(tl!("No comments match these filters."));
            }
            egui::ScrollArea::vertical()
                .id_salt("comments_panel_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for group in &groups {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(craft_i18n::fmt(
                                tl!("{label} ({n})"),
                                &[
                                    ("label", &group.label),
                                    ("n", &group.rows.len().to_string()),
                                ],
                            ))
                            .strong(),
                        );
                        for &row in &group.rows {
                            if let Some(comment) = comments.get(row) {
                                comment_row(editor, ui, &palette, comment, &mut actions);
                            }
                        }
                    }
                });
        });
    for action in actions {
        run_action(editor, action);
    }
}

/// The filter row: search text plus status, reviewer and round choices.
fn filters(editor: &mut Editor, ui: &mut egui::Ui, reviewers: &[String], rounds: &[u32]) {
    let state = &mut editor.ui.comments_panel;
    ui.horizontal(|ui| {
        ui.label(tl!("Search"));
        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .id(egui::Id::unique("comments_panel_search"))
                .hint_text(tl!("Search comments"))
                .desired_width(ui.available_width().max(120.0)),
        );
    });
    ui.horizontal_wrapped(|ui| {
        let status_text = state.status_filter.map_or_else(
            || tl!("All statuses").to_owned(),
            |s| tl!(status_label(s)).to_owned(),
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
                            tl!(status_label(status)),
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

/// One comment row: header (click or Enter jumps to it), text, and the
/// status, reply and delete actions. Every row draws at normal visibility.
fn comment_row(
    editor: &mut Editor,
    ui: &mut egui::Ui,
    palette: &coursecraft_render::Palette,
    comment: &Comment,
    actions: &mut Vec<PanelAction>,
) {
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
                egui::RichText::new(comment.date.clone())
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
        let current = tl!(status_label(comment.status)).to_owned();
        egui::ComboBox::from_id_salt(("comment_status", comment.id.clone()))
            .selected_text(current)
            .show_ui(ui, |ui| {
                for status in [
                    CommentStatus::Open,
                    CommentStatus::Fixed,
                    CommentStatus::WontFix,
                ] {
                    if ui
                        .selectable_label(comment.status == status, tl!(status_label(status)))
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
        ui.add(
            egui::TextEdit::singleline(&mut state.reply_name)
                .id(egui::Id::unique("comments_panel_reply_name"))
                .hint_text(tl!("Your name"))
                .desired_width(180.0),
        );
    });
    ui.add(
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
