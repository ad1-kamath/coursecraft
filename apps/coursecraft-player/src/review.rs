//! Comments on a review page (Publish › For review): the reviewer's own
//! state, kept in browser storage and exported as a review CSV.
//!
//! This is player chrome only. It reads the course (including the comments
//! an earlier round left in it) but never writes to the course, never sends
//! runtime inputs for commenting itself, and never touches an LMS: a
//! review page plays standalone, with no reporting at all. Comments made
//! here live in `localStorage` under a key made from the course id and its
//! build version, merged over the embedded earlier-round comments on every
//! load. Earlier-round comments are read-only (they can be replied to);
//! comments made on this page can be edited and deleted.

use std::collections::HashSet;

use coursecraft_course::{
    Comment, CommentStatus, Course, MAX_COMMENT_DATE_CHARS, MAX_COMMENT_ID_CHARS,
    MAX_COMMENT_REVIEWER_BYTES, MAX_COMMENT_TEXT_BYTES, MAX_COMMENTS,
};
use coursecraft_format::review_csv::{
    ReviewCommentRow, ReviewCsvError, ReviewStatus, write_review_csv,
};
use coursecraft_logic::Input;
use serde::{Deserialize, Serialize};

/// Largest saved review payload read back, in bytes. Browser storage holds
/// far less than this in practice; the cap only stops a hostile stored
/// value from costing unbounded memory.
pub(crate) const MAX_SAVED_BYTES: usize = 16 * 1024 * 1024;

/// Slide pixels one arrow-key press moves the placement pin.
pub(crate) const PIN_STEP_PX: f64 = 10.0;
/// Slide pixels one Shift+arrow press moves the placement pin.
pub(crate) const PIN_STEP_LARGE_PX: f64 = 50.0;
/// Screen points a pin stays tappable at, whatever the slide zoom is.
pub(crate) const PIN_TAP_SIZE: f32 = 44.0;
/// Smallest size of the placing Cancel button, so it stays easy to tap
/// on a touch screen where there is no Escape key.
pub(crate) const PLACING_CANCEL_MIN_SIZE: egui::Vec2 = egui::vec2(PIN_TAP_SIZE, PIN_TAP_SIZE);
/// Layer the canvas pins paint on: above the slide (which paints in the
/// background layer) but below the review windows, so a pin never draws
/// over the name prompt, the comment box or the discard question.
pub(crate) const PIN_LAYER_ORDER: egui::Order = egui::Order::Middle;
/// Layer every review window paints on, above the pins.
pub(crate) const REVIEW_WINDOW_ORDER: egui::Order = egui::Order::Foreground;

/// Layout of the review toolbar row: it wraps onto the next line instead
/// of running off the edge of a narrow screen, mirrored for
/// right-to-left courses like the rest of the player chrome.
#[must_use]
pub(crate) fn toolbar_layout(rtl: bool) -> egui::Layout {
    if rtl {
        egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true)
    } else {
        egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true)
    }
}
/// At or below this screen width the comments drawer is a bottom sheet
/// instead of a side panel, so it stays reachable at large zoom too (egui
/// coordinates shrink as the page zoom grows).
pub(crate) const DRAWER_BOTTOM_MAX_WIDTH: f32 = 640.0;
/// Most characters of comment text kept in a pin's screen-reader label.
pub(crate) const PIN_LABEL_MAX_CHARS: usize = 200;
/// Most queued review events waiting for the host to announce them.
const MAX_PENDING_EVENTS: usize = 16;

/// Accessible control keys for the name prompt, comment composer, placing
/// toolbar and discard confirmation. Distinct across windows so screen
/// readers and the DOM layer never collide when two are open at once.
pub(crate) const KEY_NAME_INPUT: &str = "name";
pub(crate) const KEY_NAME_SAVE: &str = "name-save";
pub(crate) const KEY_NAME_CANCEL: &str = "name-cancel";
pub(crate) const KEY_COMPOSER_DRAFT: &str = "draft";
pub(crate) const KEY_COMPOSER_SAVE: &str = "save";
pub(crate) const KEY_COMPOSER_CANCEL: &str = "cancel";
pub(crate) const KEY_COMPOSER_WHOLE_SLIDE: &str = "whole-slide";
pub(crate) const KEY_PLACING_CANCEL: &str = "placing-cancel";
pub(crate) const KEY_DRAFT_KEEP: &str = "draft-keep";
pub(crate) const KEY_DRAFT_DISCARD: &str = "draft-discard";

/// Action for a DOM `keydown` event on a review control (outside keyboard
/// pin placement).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewControlKeyAction {
    /// Enter in the name input asks to save the name.
    SubmitName,
    /// Escape anywhere in the review layer asks to close the active box.
    Escape,
    /// Let the browser handle the key natively (typing, Tab, etc.).
    None,
}

/// Classify a `keydown` event inside the review accessibility layer outside
/// keyboard pin placement. Escape always closes the active review box, even
/// when focus is inside the name input.
#[must_use]
pub(crate) fn review_control_keydown(
    data_review: Option<&str>,
    key: &str,
) -> ReviewControlKeyAction {
    match key {
        "Enter" if data_review == Some(KEY_NAME_INPUT) => ReviewControlKeyAction::SubmitName,
        "Escape" => ReviewControlKeyAction::Escape,
        _ => ReviewControlKeyAction::None,
    }
}

/// Structural description of a review accessibility DOM node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReviewControlSpec {
    pub tag: &'static str,
    /// Explicit ARIA role on the control itself, if any. `None` keeps the
    /// element's native implicit role (e.g. `textbox` for `<input>`).
    pub role: Option<&'static str>,
    /// Whether the control lives inside the `<div role="dialog" aria-modal="true">`
    /// container rather than directly under `review_host`.
    pub in_dialog: bool,
}

/// Determine the HTML element tag, optional ARIA role override, and container
/// for a review control. Dialog controls (the name prompt's input and buttons)
/// are placed inside a `<div role="dialog" aria-modal="true">` wrapper so the
/// `<input>` retains its implicit `textbox` role.
#[must_use]
pub(crate) fn review_control_spec(
    key: &str,
    has_text_value: bool,
    checked_role: Option<&'static str>,
    in_dialog: bool,
) -> ReviewControlSpec {
    let tag = match (key, has_text_value) {
        (KEY_COMPOSER_DRAFT, _) => "textarea",
        ("export-failure", _) => "span",
        _ if key.starts_with("row-") => "article",
        (_, true) => "input",
        _ => "button",
    };
    ReviewControlSpec {
        tag,
        role: checked_role,
        in_dialog,
    }
}

/// Resolve a pending focus request for a review text field. On egui's first
/// sizing-pass frame the field is disabled and cannot take focus, so the
/// request stays pending until the first enabled frame.
#[must_use]
pub(crate) fn take_focus_when_enabled(pending: &mut bool, enabled: bool) -> bool {
    if *pending && enabled {
        *pending = false;
        true
    } else {
        false
    }
}

/// Convert a comment's slide-space `(x, y)` coordinates to a finite screen
/// position clamped to `transform.slide_rect()`. Clamps in `f64` before
/// casting to `f32` so extreme finite coordinates (such as `1e300`) land on
/// the slide edge instead of overflowing to infinity and dropping the pin.
#[must_use]
pub(crate) fn pin_screen_pos(
    x: Option<f64>,
    y: Option<f64>,
    slide_w: f64,
    slide_h: f64,
    transform: &coursecraft_render::SlideTransform,
) -> Option<(f32, f32)> {
    let (x, y) = (x?, y?);
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let limit_x = if slide_w.is_finite() && slide_w > 0.0 {
        slide_w * 2.0
    } else {
        1.0
    };
    let limit_y = if slide_h.is_finite() && slide_h > 0.0 {
        slide_h * 2.0
    } else {
        1.0
    };
    let cx = x.clamp(-limit_x, limit_x) as f32;
    let cy = y.clamp(-limit_y, limit_y) as f32;
    if !cx.is_finite() || !cy.is_finite() {
        return None;
    }
    let raw = transform.to_screen_pos(egui::pos2(cx, cy));
    if !raw.x.is_finite() || !raw.y.is_finite() {
        return None;
    }
    let clamped = transform.slide_rect().clamp(raw);
    if clamped.x.is_finite() && clamped.y.is_finite() {
        Some((clamped.x, clamped.y))
    } else {
        None
    }
}

/// What a key press means while a pin is being placed by keyboard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PlacingKey {
    /// Move the pin by this many slide pixels.
    Move { dx_px: f64, dy_px: f64 },
    /// Place the pin where the cursor is.
    Place,
    /// Give up placing; nothing is saved.
    Cancel,
    /// The key does something else (or nothing) here.
    None,
}

/// Cutout rectangles (screen `[x, y, w, h]`) around pin centres, one tap
/// target each. DOM overlays (video, web objects) clip these holes so a pin
/// painted on the canvas shows, and can be clicked, over them.
#[must_use]
pub(crate) fn pin_cutout_rects(points: &[(f32, f32)]) -> Vec<[f32; 4]> {
    let half = PIN_TAP_SIZE / 2.0;
    points
        .iter()
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .map(|&(x, y)| [x - half, y - half, PIN_TAP_SIZE, PIN_TAP_SIZE])
        .collect()
}

/// One review window's DOM cutout: `rect` expanded by the shadow margin
/// on each side, as screen `[x, y, w, h]`. Non-finite or negative margin
/// parts count as no margin on that side. `None` when the expanded rect
/// is not finite and positive.
#[must_use]
pub(crate) fn window_cutout_rect(
    rect: egui::Rect,
    shadow: egui::epaint::MarginF32,
) -> Option<[f32; 4]> {
    if !rect.is_finite() {
        return None;
    }
    let side = |value: f32| {
        if value.is_finite() {
            value.max(0.0)
        } else {
            0.0
        }
    };
    let (left, right, top, bottom) = (
        side(shadow.left),
        side(shadow.right),
        side(shadow.top),
        side(shadow.bottom),
    );
    let x = rect.min.x - left;
    let y = rect.min.y - top;
    let w = rect.width() + left + right;
    let h = rect.height() + top + bottom;
    if x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
        Some([x, y, w, h])
    } else {
        None
    }
}

/// Map a key pressed while placing a pin. Arrow keys move in screen space
/// either way round: right always goes right, in right-to-left courses too.
/// Shift takes the larger step.
#[must_use]
pub(crate) fn placing_key(key: egui::Key, shift: bool) -> PlacingKey {
    let step = if shift {
        PIN_STEP_LARGE_PX
    } else {
        PIN_STEP_PX
    };
    match key {
        egui::Key::ArrowLeft => PlacingKey::Move {
            dx_px: -step,
            dy_px: 0.0,
        },
        egui::Key::ArrowRight => PlacingKey::Move {
            dx_px: step,
            dy_px: 0.0,
        },
        egui::Key::ArrowUp => PlacingKey::Move {
            dx_px: 0.0,
            dy_px: -step,
        },
        egui::Key::ArrowDown => PlacingKey::Move {
            dx_px: 0.0,
            dy_px: step,
        },
        egui::Key::Enter => PlacingKey::Place,
        egui::Key::Escape => PlacingKey::Cancel,
        _ => PlacingKey::None,
    }
}

/// Where the comments drawer docks at a given screen width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawerPlacement {
    /// A sheet over the bottom of the screen.
    Bottom,
    /// A panel along one side.
    Side,
}

/// The drawer is a bottom sheet at narrow widths, a side panel above them.
/// A non-finite or empty width reads as narrow: the sheet is the layout
/// that cannot hide behind a side panel the screen cannot show.
#[must_use]
pub(crate) fn drawer_placement(width: f32) -> DrawerPlacement {
    if width.is_finite() && width > DRAWER_BOTTOM_MAX_WIDTH {
        DrawerPlacement::Side
    } else {
        DrawerPlacement::Bottom
    }
}

/// Which side a comments panel docks on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawerSide {
    Left,
    Right,
}

/// Right-to-left courses mirror the drawer to the other side, like the
/// rest of the player chrome.
#[must_use]
pub(crate) fn drawer_side(rtl: bool) -> DrawerSide {
    if rtl {
        DrawerSide::Right
    } else {
        DrawerSide::Left
    }
}

/// Something worth telling a screen reader about, offered to the host as
/// it happens so the host can speak it with the course's own strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewEvent {
    CommentSaved,
    CommentDeleted,
    CommentsExported,
    ExportFailed,
}

/// Whether the launch page's standard meta names a review copy (`review`).
#[must_use]
pub(crate) fn meta_is_review(meta: Option<&str>) -> bool {
    meta.is_some_and(|text| text.trim().eq_ignore_ascii_case("review"))
}

/// Whether this page is a review copy: the meta says so, or the page
/// carries the data a review publish embeds. An LMS or web package has
/// neither, so its player never shows commenting.
#[must_use]
pub(crate) fn is_review_page_with(meta: Option<&str>, embedded: bool) -> bool {
    meta_is_review(meta) || embedded
}

pub(crate) use coursecraft_format::review_csv::course_version_of;

fn clamp_key_part(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars().take(256) {
        out.push(ch);
    }
    out
}

/// Browser-storage key for one course id at one version.
#[must_use]
pub(crate) fn storage_key(course_id: &str, version: &str) -> String {
    format!(
        "coursecraft:review:{}:{}",
        clamp_key_part(course_id),
        clamp_key_part(version)
    )
}

/// Map a course comment status to the CSV status.
#[must_use]
pub(crate) fn status_to_review(status: CommentStatus) -> ReviewStatus {
    match status {
        CommentStatus::Open => ReviewStatus::Open,
        CommentStatus::Fixed => ReviewStatus::Fixed,
        CommentStatus::WontFix => ReviewStatus::WontFix,
    }
}

/// The stored form of this page's own work: the reviewer's name and every
/// comment made here (never the earlier-round comments embedded in the
/// course, which reload with it).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedReview {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<Comment>,
}

/// Where a new comment is pinned before the reviewer saves it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PinDraft {
    pub slide_id: String,
    pub layer_id: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub time_ms: Option<u64>,
}

/// What the open composer is for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ComposerKind {
    /// A new top-level comment at [`Composer::pin`].
    New,
    /// A reply to the named comment; the pin copies the parent's.
    Reply(String),
    /// An edit of the named own comment.
    Edit(String),
}

/// The comment editor being filled in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Composer {
    pub kind: ComposerKind,
    pub text: String,
    /// Pin on the whole slide instead of the drafted spot.
    pub whole_slide: bool,
    pub pin: PinDraft,
}

/// A composer change the reviewer asked for while an unsaved draft is
/// open. Nothing is replaced or closed until they choose: discard the
/// draft and carry on, or keep editing it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PendingComposer {
    /// Open this composer instead of the one holding the draft.
    Replace(Composer),
    /// Close the composer holding the draft.
    Close,
}

/// Whether an input from the painted frame belongs to the course gesture
/// the review layer just took (placing or picking a pin with a click, or
/// with Enter or Space on a pin). Such inputs are dropped: pinning never
/// selects a quiz choice, presses a hotspot, sets a slider or input
/// value, follows a link, places a word bank word, or drops a dragged
/// item. Timing, media and chrome-navigation inputs are not the pinned
/// gesture and pass through untouched.
#[must_use]
pub(crate) fn review_takes_course_input(input: &Input) -> bool {
    matches!(
        input,
        Input::Click { .. }
            | Input::DoubleClick { .. }
            | Input::SlideBackgroundClick
            | Input::LinkClicked { .. }
            | Input::HoverStart { .. }
            | Input::HoverEnd { .. }
            | Input::VideoPlayPause { .. }
            | Input::VideoSeek { .. }
            | Input::VideoToggleMute { .. }
            | Input::Key { .. }
            | Input::KeyPressed { .. }
            | Input::SelectChoice { .. }
            | Input::Submit
            | Input::SequenceMoved { .. }
            | Input::MatchSelected { .. }
            | Input::WordBankPlaced { .. }
            | Input::HotspotClicked { .. }
            | Input::HotspotMarkerRemoved { .. }
            | Input::TextEntered { .. }
            | Input::SetInputValue { .. }
            | Input::MarkerToggled { .. }
            | Input::MarkersClosed
            | Input::CloseLightbox
            | Input::CloseZoom
            | Input::CloseVideoWindow
            | Input::PanelScrolled { .. }
            | Input::DragDropped { .. }
            | Input::DragOver { .. }
            | Input::ObjectDropped { .. }
    )
}

/// Drop the frame inputs the review layer took, when it took one. A frame
/// with no review click keeps every input exactly as published.
pub(crate) fn filter_review_consumed(inputs: &mut Vec<Input>, review_took: bool) {
    if review_took {
        inputs.retain(|input| !review_takes_course_input(input));
    }
}

/// The `aria-checked` value for a review checkbox or radio control.
#[must_use]
pub(crate) fn checked_attr(checked: bool) -> &'static str {
    if checked { "true" } else { "false" }
}

/// Why a composer save was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommitError {
    NameRequired,
    TextEmpty,
    TextTooLong,
    NotOwn,
    ParentGone,
    DuplicateId,
}

/// Reviewer state for one review page session.
#[derive(Debug, Clone)]
pub(crate) struct ReviewState {
    /// Storage key for autosaves.
    pub storage_key: String,
    /// Whether browser storage answered a write probe.
    pub storage_ok: bool,
    /// The reviewer's name; empty until they give one.
    pub name: String,
    /// The reviewer closed the name prompt without giving a name this session.
    pub name_dismissed: bool,
    /// The name prompt's text field, kept across frames.
    pub name_draft: String,
    /// Every comment shown: earlier-round comments from the course first,
    /// then this page's own.
    pub comments: Vec<Comment>,
    /// Ids of the earlier-round comments: read-only here.
    baseline_ids: HashSet<String>,
    /// Media left beside the page; empty when everything is inside it.
    pub external_media: Vec<String>,
    pub save_error: Option<CommitError>,
    /// Whether an export just failed and the page should say so.
    pub export_failed: bool,
    /// Whether the comments drawer is open.
    pub show_drawer: bool,
    /// Drawer scope: every slide, or only the current one.
    pub all_slides: bool,
    /// The comment whose pin was last clicked, if any.
    pub selected_id: Option<String>,
    pub selected_group: HashSet<String>,
    reveal_pending: bool,
    /// Waiting for the reviewer to click a spot on the slide.
    pub placing: bool,
    /// The keyboard placement pin, in slide pixels. Set when placing
    /// starts (at the slide centre) and moved with the arrow keys; the
    /// mouse hover preview is drawn from the pointer instead.
    pub pin_cursor: Option<(f64, f64)>,
    /// The open composer, if any.
    pub composer: Option<Composer>,
    /// A composer replacement or close waiting on the reviewer's answer
    /// while a draft is unsaved; the draft itself stays untouched.
    pub pending_composer: Option<PendingComposer>,
    /// Ask the host to move focus into the composer or name field once.
    pub focus_field_pending: bool,
    /// Screen-space cutouts `[x, y, w, h]` under the open review windows
    /// (composer and discard question), each expanded by the window
    /// shadow margin. Rebuilt every frame the windows are shown; DOM
    /// overlays clip these holes so the windows stay visible and clickable
    /// over a video or web object without hiding the overlay.
    window_cutouts: Vec<[f32; 4]>,
    /// Events waiting to be announced (saved, deleted, exported).
    events: Vec<ReviewEvent>,
    /// The last announcement's text, kept as a visible status line.
    pub status_text: String,
}

impl ReviewState {
    /// Build the state from the course's embedded comments and whatever
    /// this page saved last time. Stored comments whose id an embedded
    /// comment now carries belong to the published round and are dropped,
    /// so they stay read-only.
    #[must_use]
    pub(crate) fn new(
        baseline: Vec<Comment>,
        saved: SavedReview,
        storage_ok: bool,
        external_media: Vec<String>,
        storage_key: String,
    ) -> Self {
        let baseline_ids: HashSet<String> = baseline.iter().map(|c| c.id.clone()).collect();
        let mut comments = baseline;
        for own in saved.own {
            if !baseline_ids.contains(&own.id) && !comments.iter().any(|c| c.id == own.id) {
                comments.push(own);
            }
        }
        let clamped_name = clamp_name(&saved.name);
        // A reviewer who still owes a name gets the prompt focused on the
        // first frame it can take focus (the host retries while the field
        // is disabled by egui's sizing pass).
        let name_pending = clamped_name.is_empty();
        Self {
            storage_key,
            storage_ok,
            name: clamped_name.clone(),
            name_dismissed: false,
            name_draft: clamped_name,
            comments,
            baseline_ids,
            external_media,
            save_error: None,
            export_failed: false,
            show_drawer: false,
            all_slides: false,
            selected_id: None,
            selected_group: HashSet::new(),
            reveal_pending: false,
            placing: false,
            pin_cursor: None,
            composer: None,
            pending_composer: None,
            focus_field_pending: name_pending,
            window_cutouts: Vec::new(),
            events: Vec::new(),
            status_text: String::new(),
        }
    }

    fn push_event(&mut self, event: ReviewEvent) {
        if self.events.len() >= MAX_PENDING_EVENTS {
            self.events.remove(0);
        }
        self.events.push(event);
    }

    /// Events since the host last drained them, oldest first.
    pub(crate) fn take_events(&mut self) -> Vec<ReviewEvent> {
        std::mem::take(&mut self.events)
    }

    pub(crate) fn select_group(&mut self, ids: Vec<String>) {
        self.selected_id = ids.first().cloned();
        self.selected_group = ids.into_iter().collect();
        self.reveal_pending = true;
        self.show_drawer = true;
    }

    pub(crate) fn take_reveal(&mut self, id: &str) -> bool {
        self.selected_id.as_deref() == Some(id) && std::mem::take(&mut self.reveal_pending)
    }

    /// Record an export outcome so it can be announced.
    pub(crate) fn note_export_result(&mut self, ok: bool) {
        self.export_failed = !ok;
        self.push_event(if ok {
            ReviewEvent::CommentsExported
        } else {
            ReviewEvent::ExportFailed
        });
    }

    /// Start placing a pin by mouse or keyboard. The keyboard pin starts
    /// at the centre of a slide of `slide_w` by `slide_h` pixels.
    pub(crate) fn enter_placing(&mut self, slide_w: f64, slide_h: f64) {
        self.placing = true;
        self.pin_cursor = Some(pin_centre(slide_w, slide_h));
    }

    /// Stop placing without saving anything.
    pub(crate) fn cancel_placing(&mut self) {
        self.placing = false;
        self.pin_cursor = None;
    }

    /// Move the keyboard pin by `dx_px`/`dy_px` slide pixels, kept inside
    /// a slide of `slide_w` by `slide_h`. A pin that was never placed (or
    /// was left outside the slide) restarts at the centre. Returns the new
    /// position, or `None` when not placing.
    pub(crate) fn move_pin_cursor(
        &mut self,
        dx_px: f64,
        dy_px: f64,
        slide_w: f64,
        slide_h: f64,
    ) -> Option<(f64, f64)> {
        if !self.placing {
            return None;
        }
        let (cx, cy) = self
            .pin_cursor
            .filter(|&(x, y)| x.is_finite() && y.is_finite())
            .unwrap_or_else(|| pin_centre(slide_w, slide_h));
        let next = (
            clamp_pin_axis(cx + finite_or(dx_px, 0.0), slide_w),
            clamp_pin_axis(cy + finite_or(dy_px, 0.0), slide_h),
        );
        self.pin_cursor = Some(next);
        Some(next)
    }

    /// Place the keyboard pin on `slide_id` and open the composer there.
    /// False when not placing or no pin is positioned yet.
    pub(crate) fn place_pin_at_keyboard(
        &mut self,
        slide_id: &str,
        layer_id: Option<String>,
        time_ms: Option<u64>,
    ) -> bool {
        if !self.placing || slide_id.trim().is_empty() {
            return false;
        }
        let Some((x, y)) = self.pin_cursor else {
            return false;
        };
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        self.begin_new(PinDraft {
            slide_id: slide_id.to_owned(),
            layer_id,
            x: Some(x),
            y: Some(y),
            time_ms,
        })
    }

    /// The comments the drawer lists: every comment, or only those on the
    /// slide being shown. Order is the stored order.
    #[must_use]
    pub(crate) fn drawer_comments<'a>(
        &'a self,
        current_slide_id: Option<&str>,
    ) -> Vec<&'a Comment> {
        self.comments
            .iter()
            .filter(|comment| {
                self.all_slides || current_slide_id == Some(comment.slide_id.as_str())
            })
            .collect()
    }

    /// Whether `id` names a comment made on this page (editable here).
    #[must_use]
    pub(crate) fn is_own(&self, id: &str) -> bool {
        !self.baseline_ids.contains(id) && self.comments.iter().any(|c| c.id == id)
    }

    #[must_use]
    pub(crate) fn comment(&self, id: &str) -> Option<&Comment> {
        self.comments.iter().find(|c| c.id == id)
    }

    /// This page's own comments, as stored for the next visit.
    #[must_use]
    pub(crate) fn own_comments(&self) -> Vec<Comment> {
        self.comments
            .iter()
            .filter(|c| !self.baseline_ids.contains(&c.id))
            .cloned()
            .collect()
    }

    /// Remember the reviewer's name. Empty (after trimming) is refused.
    pub(crate) fn save_name(&mut self, name: &str) -> bool {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return false;
        }
        self.name = clamp_name(trimmed);
        self.name_draft.clone_from(&self.name);
        self.name_dismissed = false;
        true
    }

    /// Whether the open composer holds text the reviewer has not saved:
    /// anything typed into a new comment or reply, or a change to the
    /// comment being edited. Such a draft is never dropped silently.
    #[must_use]
    pub(crate) fn has_unsaved_draft(&self) -> bool {
        let Some(composer) = self.composer.as_ref() else {
            return false;
        };
        match &composer.kind {
            ComposerKind::Edit(id) => self.comment(id).map_or_else(
                || !composer.text.trim().is_empty(),
                |original| composer.text != original.text,
            ),
            ComposerKind::New | ComposerKind::Reply(_) => !composer.text.trim().is_empty(),
        }
    }

    /// Start a new comment at a clicked spot (or on the whole slide when
    /// the pin carries no position). False (with the request parked in
    /// [`ReviewState::pending_composer`]) while an unsaved draft is open:
    /// the reviewer is asked first and keeps their text until they answer.
    pub(crate) fn begin_new(&mut self, pin: PinDraft) -> bool {
        let whole_slide = pin.x.is_none() && pin.y.is_none();
        self.request_composer(Composer {
            kind: ComposerKind::New,
            text: String::new(),
            whole_slide,
            pin,
        })
    }

    /// Open `composer` now, or park it as pending while a draft is unsaved.
    fn request_composer(&mut self, composer: Composer) -> bool {
        if self.has_unsaved_draft() {
            self.pending_composer = Some(PendingComposer::Replace(composer));
            return false;
        }
        self.open_composer(composer);
        true
    }

    fn open_composer(&mut self, composer: Composer) {
        self.composer = Some(composer);
        self.composer_focus();
    }

    fn composer_focus(&mut self) {
        self.placing = false;
        self.pin_cursor = None;
        self.focus_field_pending = true;
    }

    /// Answer the pending question with "discard": carry out the parked
    /// replacement or close. False when nothing was parked.
    pub(crate) fn confirm_pending(&mut self) -> bool {
        match self.pending_composer.take() {
            None => false,
            Some(PendingComposer::Close) => {
                self.cancel_composer();
                true
            }
            Some(PendingComposer::Replace(composer)) => {
                // A parked reply or edit whose comment vanished meanwhile
                // opens nothing; the draft is still replaced only on a
                // successful open.
                match &composer.kind {
                    ComposerKind::Reply(parent) if self.comment(parent).is_none() => false,
                    ComposerKind::Edit(id) if !self.is_own(id) => false,
                    _ => {
                        self.open_composer(composer);
                        true
                    }
                }
            }
        }
    }

    /// Answer the pending question with "keep editing": the draft stays
    /// exactly as it was and nothing else changes.
    pub(crate) fn cancel_pending(&mut self) {
        self.pending_composer = None;
    }

    /// Ask to close the composer (Cancel button or Escape). With no
    /// unsaved draft it closes at once; with one, closing waits for the
    /// reviewer's answer.
    pub(crate) fn request_close_composer(&mut self) {
        if self.composer.is_none() {
            return;
        }
        if self.has_unsaved_draft() {
            self.pending_composer = Some(PendingComposer::Close);
        } else {
            self.cancel_composer();
        }
    }

    /// Start a reply to any comment; the reply pins where its parent does.
    pub(crate) fn begin_reply(&mut self, parent_id: &str) -> bool {
        let Some(parent) = self.comment(parent_id) else {
            return false;
        };
        let pin = PinDraft {
            slide_id: parent.slide_id.clone(),
            layer_id: parent.layer_id.clone(),
            x: parent.x,
            y: parent.y,
            time_ms: parent.time_ms,
        };
        self.request_composer(Composer {
            kind: ComposerKind::Reply(parent_id.to_owned()),
            text: String::new(),
            whole_slide: pin.x.is_none() && pin.y.is_none(),
            pin,
        })
    }

    /// Start editing one of this page's own comments.
    pub(crate) fn begin_edit(&mut self, id: &str) -> bool {
        if !self.is_own(id) {
            return false;
        }
        let Some(comment) = self.comment(id) else {
            return false;
        };
        let pin = PinDraft {
            slide_id: comment.slide_id.clone(),
            layer_id: comment.layer_id.clone(),
            x: comment.x,
            y: comment.y,
            time_ms: comment.time_ms,
        };
        let text = comment.text.clone();
        self.request_composer(Composer {
            kind: ComposerKind::Edit(id.to_owned()),
            text,
            whole_slide: pin.x.is_none() && pin.y.is_none(),
            pin,
        })
    }

    /// Whether the first-run name prompt should be showing (and owning
    /// focus and the start gate) right now.
    #[must_use]
    pub(crate) fn needs_name_prompt(&self) -> bool {
        self.name.trim().is_empty() && !self.name_dismissed
    }

    /// Whether the comment box (a new comment, reply or edit composer, or
    /// the discard-draft question over one) is open. The course pauses
    /// while a box is open; the box's window cutouts (see
    /// [`ReviewState::window_cutouts`]) keep it visible over DOM overlays.
    #[must_use]
    pub(crate) fn composer_box_open(&self) -> bool {
        self.composer.is_some() || self.pending_composer.is_some()
    }

    /// Forget this frame's window cutouts. Called before the review
    /// windows are shown each frame; each shown window records its own.
    pub(crate) fn clear_window_cutouts(&mut self) {
        self.window_cutouts.clear();
    }

    /// Record one shown review window's cutout: its rect expanded by the
    /// window shadow margin `shadow`, so no part of the window or its
    /// shadow is painted over by a DOM overlay. A rect that is not finite
    /// and positive makes no cutout.
    pub(crate) fn push_window_cutout(&mut self, rect: egui::Rect, shadow: egui::epaint::MarginF32) {
        if let Some(cutout) = window_cutout_rect(rect, shadow) {
            self.window_cutouts.push(cutout);
        }
    }

    /// This frame's review-window cutouts, for the DOM overlay layouts.
    #[must_use]
    pub(crate) fn window_cutouts(&self) -> &[[f32; 4]] {
        &self.window_cutouts
    }

    /// Whether DOM overlays must hide entirely for a review window. Only
    /// the first-run name prompt hides them (the course has not started
    /// then). The comment box and discard question instead cut their
    /// window out of the overlays (see [`ReviewState::window_cutouts`]);
    /// a browser without `clip-path` support falls back to hiding an
    /// overlay that the cutout overlaps, in the overlay clip code.
    #[must_use]
    pub(crate) fn blocks_dom_overlays(&self) -> bool {
        self.needs_name_prompt()
    }

    pub(crate) fn restore(
        course: &Course,
        key: String,
        external: Vec<String>,
        storage_ok: bool,
        read: impl FnOnce(&str) -> Option<String>,
    ) -> Self {
        let saved = read(&key)
            .and_then(|text| parse_saved(&text))
            .unwrap_or_default();
        Self::new(course.comments.clone(), saved, storage_ok, external, key)
    }

    pub(crate) fn persist_with(&mut self, write: impl FnOnce(&str, &str) -> bool) {
        self.storage_ok = self
            .payload_json()
            .is_some_and(|text| write(&self.storage_key, &text));
    }

    pub(crate) fn picked(&mut self, files: &[String]) {
        let files: HashSet<_> = files.iter().collect();
        self.external_media.retain(|src| !files.contains(src));
    }

    pub(crate) fn save_draft(&mut self, id: Option<String>, millis: i64) -> bool {
        // Floor division, so a clock before the epoch still lands on the
        // right second (and millisecond) instead of truncating toward 0.
        let date = iso8601_from_unix_secs(millis.div_euclid(1000));
        let date = format!(
            "{}.{:03}Z",
            date.trim_end_matches('Z'),
            millis.rem_euclid(1000)
        );
        self.save_error = self
            .commit_composer(id.as_deref().unwrap_or_default(), &date)
            .err();
        self.save_error.is_none()
    }

    pub(crate) fn cancel_composer(&mut self) {
        self.save_error = None;
        self.composer = None;
        self.pending_composer = None;
        self.focus_field_pending = false;
    }

    /// Save the composer as a new comment, a reply, or an edit of an own
    /// comment. `new_id` and `date` are made by the host (a locally random
    /// id and the current time as ISO 8601 text).
    ///
    /// # Errors
    /// Returns [`CommitError`] when the save must not happen.
    pub(crate) fn commit_composer(&mut self, new_id: &str, date: &str) -> Result<(), CommitError> {
        if self.name.trim().is_empty() {
            return Err(CommitError::NameRequired);
        }
        let composer = self.composer.clone().ok_or(CommitError::TextEmpty)?;
        let text = composer.text.trim().to_owned();
        if text.is_empty() {
            return Err(CommitError::TextEmpty);
        }
        if text.len() > MAX_COMMENT_TEXT_BYTES {
            return Err(CommitError::TextTooLong);
        }
        let reviewer = clamp_name(&self.name);
        let date = clamp_date(date);
        match &composer.kind {
            ComposerKind::New | ComposerKind::Reply(_) => {
                if self.comments.len() >= MAX_COMMENTS {
                    return Err(CommitError::DuplicateId);
                }
                if new_id.trim().is_empty()
                    || new_id.chars().count() > MAX_COMMENT_ID_CHARS
                    || self
                        .comments
                        .iter()
                        .any(|c| c.id == new_id || c.reply_to.as_deref() == Some(new_id))
                {
                    return Err(CommitError::DuplicateId);
                }
                let (reply_to, mut pin) = match &composer.kind {
                    ComposerKind::Reply(parent_id) => {
                        let parent = self.comment(parent_id).ok_or(CommitError::ParentGone)?;
                        (
                            Some(parent_id.clone()),
                            PinDraft {
                                slide_id: parent.slide_id.clone(),
                                layer_id: parent.layer_id.clone(),
                                x: parent.x,
                                y: parent.y,
                                time_ms: parent.time_ms,
                            },
                        )
                    }
                    _ => (None, composer.pin.clone()),
                };
                if composer.whole_slide {
                    pin.x = None;
                    pin.y = None;
                }
                let round = reply_to
                    .as_deref()
                    .and_then(|parent| self.comment(parent))
                    .map_or(1, |parent| parent.round.max(1));
                self.comments.push(Comment {
                    id: new_id.to_owned(),
                    reply_to,
                    slide_id: pin.slide_id,
                    layer_id: pin.layer_id,
                    x: pin.x,
                    y: pin.y,
                    time_ms: pin.time_ms,
                    reviewer,
                    date,
                    text,
                    status: CommentStatus::Open,
                    round,
                    source_course_id: String::new(),
                    source_course_version: String::new(),
                });
            }
            ComposerKind::Edit(id) => {
                if !self.is_own(id) {
                    return Err(CommitError::NotOwn);
                }
                let Some(comment) = self.comments.iter_mut().find(|c| c.id == *id) else {
                    return Err(CommitError::NotOwn);
                };
                comment.text.clone_from(&text);
                comment.reviewer.clone_from(&reviewer);
                comment.date.clone_from(&date);
            }
        }
        self.save_error = None;
        self.composer = None;
        self.pending_composer = None;
        self.focus_field_pending = false;
        self.push_event(ReviewEvent::CommentSaved);
        Ok(())
    }

    /// Delete one of this page's own comments. Earlier-round comments
    /// cannot be deleted here.
    pub(crate) fn delete(&mut self, id: &str) -> bool {
        if !self.is_own(id) {
            return false;
        }
        self.comments.retain(|c| c.id != id);
        if self.selected_id.as_deref() == Some(id) {
            self.selected_id = None;
        }
        self.push_event(ReviewEvent::CommentDeleted);
        true
    }

    /// The comments pinned on the slide being shown: its slide, a layer
    /// that is showing (or the base slide), and a time the slide has
    /// reached. `now_ms` resolves the clock each comment is read against.
    #[must_use]
    pub(crate) fn visible_pins<'a>(
        &'a self,
        slide_id: &str,
        visible_layers: &[String],
        now_ms: impl Fn(&Comment) -> u64,
    ) -> Vec<&'a Comment> {
        self.comments
            .iter()
            .filter(|comment| {
                comment.slide_id == slide_id
                    && comment
                        .layer_id
                        .as_ref()
                        .is_none_or(|layer| visible_layers.iter().any(|v| v == layer))
                    && comment.time_ms.is_none_or(|time| time <= now_ms(comment))
            })
            .collect()
    }

    /// Every comment as review CSV rows for `course`.
    #[must_use]
    pub(crate) fn export_rows(&self, course: &Course) -> Vec<ReviewCommentRow> {
        let version = course_version_of(course);
        self.comments
            .iter()
            .map(|comment| ReviewCommentRow {
                id: comment.id.clone(),
                reply_to: comment.reply_to.clone().unwrap_or_default(),
                slide_id: comment.slide_id.clone(),
                slide: slide_label(course, &comment.slide_id),
                layer: comment.layer_id.clone().unwrap_or_default(),
                x: comment.x,
                y: comment.y,
                time_ms: comment.time_ms,
                reviewer: comment.reviewer.clone(),
                date: comment.date.clone(),
                comment: comment.text.clone(),
                status: status_to_review(comment.status),
                course_id: if comment.source_course_id.is_empty() {
                    course.id.clone()
                } else {
                    comment.source_course_id.clone()
                },
                course_version: if comment.source_course_version.is_empty() {
                    version.clone()
                } else {
                    comment.source_course_version.clone()
                },
            })
            .collect()
    }

    /// Every comment as a review CSV, with the s2 writer.
    ///
    /// # Errors
    /// Returns [`ReviewCsvError`] when a comment cannot be written in a
    /// form the reader would accept back.
    pub(crate) fn export_csv(&self, course: &Course) -> Result<Vec<u8>, ReviewCsvError> {
        write_review_csv(&self.export_rows(course))
    }

    /// The autosave payload: name and own comments as JSON.
    #[must_use]
    pub(crate) fn payload_json(&self) -> Option<String> {
        let saved = SavedReview {
            name: self.name.clone(),
            own: self.own_comments(),
        };
        serde_json::to_string(&saved).ok()
    }

    /// Autosave to browser storage (web only; elsewhere a no-op that keeps
    /// `storage_ok` as it was). A failed write marks storage unavailable.
    pub(crate) fn persist(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            self.persist_with(save_saved_text);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = self.payload_json();
        }
    }
}

/// The display label for a slide id, as the engine writes it: `Slide 3:
/// Title` in play order, the title or id for another slide, and empty when
/// the slide is gone.
#[must_use]
pub(crate) fn slide_label(course: &Course, slide_id: &str) -> String {
    label_with_prefix(course, slide_id, "Slide")
}

pub(crate) fn ui_slide_label(course: &Course, slide_id: &str) -> String {
    label_with_prefix(course, slide_id, course.chrome_string("slide"))
}

fn label_with_prefix(course: &Course, slide_id: &str, prefix: &str) -> String {
    if let Some(index) = course.slide_index(slide_id) {
        let title = course
            .slides()
            .nth(index)
            .map_or("", |slide| slide.title.as_str());
        let name = if title.trim().is_empty() {
            slide_id
        } else {
            title.trim()
        };
        return format!("{prefix} {}: {}", index.saturating_add(1), name);
    }
    course.slide(slide_id).map_or_else(String::new, |slide| {
        if slide.title.trim().is_empty() {
            slide.id.clone()
        } else {
            slide.title.trim().to_owned()
        }
    })
}

/// Read a saved payload. Oversized, malformed or hostile content reads as
/// nothing saved; individual bad comments are dropped, never fatal.
#[must_use]
pub(crate) fn parse_saved(text: &str) -> Option<SavedReview> {
    if text.len() > MAX_SAVED_BYTES {
        return None;
    }
    let saved: SavedReview = serde_json::from_str(text).ok()?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut own = Vec::new();
    for comment in saved.own {
        if own.len() >= MAX_COMMENTS {
            break;
        }
        if !valid_saved_comment(&comment) || !seen.insert(comment.id.clone()) {
            continue;
        }
        own.push(comment);
    }
    Some(SavedReview {
        name: clamp_name(&saved.name),
        own,
    })
}

fn valid_saved_comment(comment: &Comment) -> bool {
    !comment.id.trim().is_empty()
        && comment.id.chars().count() <= MAX_COMMENT_ID_CHARS
        && !comment.slide_id.trim().is_empty()
        && !comment.text.trim().is_empty()
        && comment.text.len() <= MAX_COMMENT_TEXT_BYTES
        && comment.reviewer.len() <= MAX_COMMENT_REVIEWER_BYTES
        && comment.date.chars().count() <= MAX_COMMENT_DATE_CHARS
        && comment.x.is_none_or(f64::is_finite)
        && comment.y.is_none_or(f64::is_finite)
        && !has_bad_control(&comment.id)
        && !has_bad_control(&comment.text)
        && !has_bad_control(&comment.reviewer)
}

fn has_bad_control(text: &str) -> bool {
    text.chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
}

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() { value } else { fallback }
}

fn clamp_pin_axis(value: f64, max: f64) -> f64 {
    if !max.is_finite() || max <= 0.0 {
        return 0.0;
    }
    finite_or(value, 0.0).clamp(0.0, max)
}

/// Centre of a slide of `slide_w` by `slide_h` pixels, for a keyboard pin
/// that has not moved yet. A slide with no usable size pins at the origin.
#[must_use]
pub(crate) fn pin_centre(slide_w: f64, slide_h: f64) -> (f64, f64) {
    (
        clamp_pin_axis(finite_or(slide_w, 0.0) / 2.0, slide_w),
        clamp_pin_axis(finite_or(slide_h, 0.0) / 2.0, slide_h),
    )
}

/// Shorten `text` to at most `max_chars` characters for a spoken label,
/// ending with an ellipsis when anything was cut. Cut on a character
/// boundary, so wide characters survive whole.
#[must_use]
pub(crate) fn truncate_label_text(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    if max_chars == 0 {
        return "…".to_owned();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// The screen-reader label for one pin: "Comment 3 by Dana: …" with the
/// course's own wording. The comment text is shortened for speaking; the
/// full text stays in the drawer list.
#[must_use]
pub(crate) fn pin_label(course: &Course, number: usize, comment: &Comment) -> String {
    let text = truncate_label_text(&comment.text, PIN_LABEL_MAX_CHARS);
    let reviewer = comment.reviewer.trim();
    if reviewer.is_empty() {
        return text;
    }
    coursecraft_course::fill(
        course.chrome_string("commentPinLabel"),
        &[
            ("n", &number.to_string()),
            ("reviewer", reviewer),
            ("text", &text),
        ],
    )
}

/// The screen-reader label for a cluster of overlapping pins: the count,
/// so no pin in the cluster is hidden from a screen reader either.
#[must_use]
pub(crate) fn group_pin_label(course: &Course, count: usize) -> String {
    coursecraft_course::fill(
        course.chrome_string("commentGroupLabel"),
        &[("n", &count.to_string())],
    )
}

fn clamp_name(name: &str) -> String {
    let trimmed = name.trim();
    let mut out = String::new();
    let mut bytes = 0usize;
    for ch in trimmed.chars() {
        if bytes.saturating_add(ch.len_utf8()) > MAX_COMMENT_REVIEWER_BYTES {
            break;
        }
        bytes = bytes.saturating_add(ch.len_utf8());
        out.push(ch);
    }
    out
}

fn clamp_date(date: &str) -> String {
    date.chars().take(MAX_COMMENT_DATE_CHARS).collect()
}

/// Group pin screen positions that overlap (within `radius` of a group's
/// first pin), in first-seen order, so overlapping pins can show one
/// numbered pin with a count instead of hiding any of them.
#[must_use]
pub(crate) fn group_pins(points: &[(f32, f32)], radius: f32) -> Vec<Vec<usize>> {
    if !radius.is_finite() || radius <= 0.0 {
        return points
            .iter()
            .enumerate()
            .map(|(index, _)| vec![index])
            .collect();
    }
    let limit = radius * radius;
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (index, &(x, y)) in points.iter().enumerate() {
        let mut placed = false;
        for group in &mut groups {
            let Some(&first) = group.first() else {
                continue;
            };
            let Some(&(fx, fy)) = points.get(first) else {
                continue;
            };
            let dx = x - fx;
            let dy = y - fy;
            if dx * dx + dy * dy <= limit {
                group.push(index);
                placed = true;
                break;
            }
        }
        if !placed {
            groups.push(vec![index]);
        }
    }
    groups
}

/// Which left-out media file a picked file is, if any. The picker hands
/// back paths relative to the folder the reviewer chose, which may be the
/// course folder (`media/…`), the media folder itself, or just the file
/// names when files were picked one by one.
#[must_use]
pub(crate) fn match_picked_file(picked: &str, external: &[String]) -> Option<String> {
    let normalized = picked.replace('\\', "/");
    let normalized = normalized.trim_start_matches("./");
    let key = if let Some(key) = normalized.strip_prefix("media/") {
        key
    } else if let Some((_, rest)) = normalized.split_once('/') {
        rest.strip_prefix("media/")?
    } else {
        normalized
    };
    external.iter().find(|src| src.as_str() == key).cloned()
}

/// ISO 8601 text (`YYYY-MM-DDTHH:MM:SSZ`, UTC) for a Unix time in seconds.
/// Times before 1970 format as themselves (a browser clock set badly must
/// not move a comment's date by a second); values outside years 1–9999
/// read as the epoch rather than failing.
#[must_use]
pub(crate) fn iso8601_from_unix_secs(secs: i64) -> String {
    // The shared civil_date helper covers 1970–9999 (the range the course
    // date variable promises); a review timestamp can fall before 1970,
    // so the earlier years are worked out here with the same arithmetic.
    let date = if secs >= 0 {
        coursecraft_logic::civil_date(secs)
    } else {
        civil_date_before_epoch(secs).unwrap_or_default()
    };
    if date.is_empty() {
        return "1970-01-01T00:00:00Z".to_owned();
    }
    let day_secs = u64::try_from(secs.rem_euclid(86_400)).unwrap_or(0);
    format!(
        "{date}T{:02}:{:02}:{:02}Z",
        day_secs / 3600,
        (day_secs % 3600) / 60,
        day_secs % 60
    )
}

/// `YYYY-MM-DD` for a Unix time in seconds before the epoch, or `None`
/// when the year falls outside 1–9999. Pure arithmetic, no panic.
fn civil_date_before_epoch(unix_secs: i64) -> Option<String> {
    let days = unix_secs.div_euclid(86_400);
    let z = days.checked_add(719_468)?;
    let era = if z >= 0 {
        z / 146_097
    } else {
        (z - 146_096) / 146_097
    };
    let doe = z.checked_sub(era.checked_mul(146_097)?)?;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe.checked_add(era.checked_mul(400)?)?;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y.checked_add(i64::from(month <= 2))?;
    if !(1..=9999).contains(&year) {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

// ------------------------------------------------------------ browser glue

/// Whether `window.__coursecraftReview` is present (web only).
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn has_embedded_review() -> bool {
    review_window().is_some()
}

/// Whether this page is a review copy (web only).
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn is_review_page(meta: Option<&str>) -> bool {
    is_review_page_with(meta, has_embedded_review())
}

#[cfg(target_arch = "wasm32")]
fn review_window() -> Option<eframe::wasm_bindgen::JsValue> {
    let window = web_sys::window()?;
    let review = js_sys::Reflect::get(
        window.as_ref(),
        &eframe::wasm_bindgen::JsValue::from_str("__coursecraftReview"),
    )
    .ok()?;
    (!review.is_null() && !review.is_undefined()).then_some(review)
}

/// Return missing immediately until the reviewer supplies this file.
#[cfg(target_arch = "wasm32")]
pub(crate) fn missing_media(src: &str) -> bool {
    use eframe::wasm_bindgen::JsValue;
    let Some(review) = review_window() else {
        return false;
    };
    let key = JsValue::from_str(src);
    !["media", "folderMedia"].iter().any(|map| {
        js_sys::Reflect::get(&review, &JsValue::from_str(map))
            .ok()
            .is_some_and(|values| js_sys::Reflect::has(&values, &key).unwrap_or(false))
    })
}

/// The media srcs a review page left out of the file (web only).
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn external_media_from_window() -> Vec<String> {
    let Some(review) = review_window() else {
        return Vec::new();
    };
    let Ok(list) = js_sys::Reflect::get(
        &review,
        &eframe::wasm_bindgen::JsValue::from_str("externalMedia"),
    ) else {
        return Vec::new();
    };
    let array = js_sys::Array::from(&list);
    let mut out = Vec::new();
    for index in 0..array.length().min(10_000) {
        let Some(src) = array.get(index).as_string() else {
            continue;
        };
        if coursecraft_course::is_safe_media_path(&src) {
            out.push(src);
        }
    }
    out
}

#[cfg(target_arch = "wasm32")]
fn browser_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Whether a write to browser storage works right now. Private windows and
/// disabled storage fail the probe; the caller then warns the reviewer
/// that comments last only until the page closes.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn probe_storage() -> bool {
    let Some(storage) = browser_storage() else {
        return false;
    };
    const PROBE_KEY: &str = "coursecraft:review:probe";
    if storage.set_item(PROBE_KEY, "1").is_err() {
        return false;
    }
    let _ = storage.remove_item(PROBE_KEY);
    true
}

#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn load_saved_text(key: &str) -> Option<String> {
    browser_storage()?
        .get_item(key)
        .ok()
        .flatten()
        .filter(|text| !text.is_empty())
}

/// Write `text` under `key`; false when storage refused it.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn save_saved_text(key: &str, text: &str) -> bool {
    let Some(storage) = browser_storage() else {
        return false;
    };
    storage.set_item(key, text).is_ok()
}

/// Resolve packaged paths without navigating to neighbouring files.
#[cfg(target_arch = "wasm32")]
pub(crate) fn local_url(path: &str) -> Option<String> {
    use eframe::wasm_bindgen::{JsCast as _, JsValue};
    let review = review_window()?;
    let resolve = js_sys::Reflect::get(&review, &JsValue::from_str("resolve"))
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()?;
    resolve
        .call1(&review, &JsValue::from_str(path))
        .ok()?
        .as_string()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn mount_frame(frame: &web_sys::HtmlElement, path: &str, fallback: &str) -> Option<()> {
    use eframe::wasm_bindgen::{JsCast as _, JsValue};
    let review = review_window()?;
    let mount = js_sys::Reflect::get(&review, &JsValue::from_str("mount"))
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()?;
    mount
        .call3(
            &review,
            frame.as_ref(),
            &JsValue::from_str(path),
            &JsValue::from_str(fallback),
        )
        .ok()?;
    Some(())
}

/// Save `bytes` as a CSV download through a Blob.
#[cfg(target_arch = "wasm32")]
pub(crate) fn download_csv(bytes: &[u8]) -> Result<(), eframe::wasm_bindgen::JsValue> {
    use eframe::wasm_bindgen::{JsCast as _, JsValue};

    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or(JsValue::NULL)?;
    let body = document.body().ok_or(JsValue::NULL)?;
    let anchor = document
        .create_element("a")?
        .dyn_into::<web_sys::HtmlAnchorElement>()?;
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(bytes));
    let blob = web_sys::Blob::new_with_u8_array_sequence(&parts)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;
    anchor.set_href(&url);
    anchor.set_download("review-comments.csv");
    body.append_child(&anchor)?;
    anchor.click();
    anchor.remove();
    // The object URL is deliberately not revoked here: revoking right
    // after the click can cancel the download in some browsers. It lasts
    // until the page closes, like the picker's media URLs.
    Ok(())
}

thread_local! {
    /// Media srcs matched by the latest course-folder pick, waiting for
    /// the player to retry their fetches.
    static FOLDER_PICKED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Take the media srcs matched by the latest pick, if any (web only).
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn take_folder_picked() -> Vec<String> {
    FOLDER_PICKED.with(|slot| {
        slot.try_borrow_mut()
            .map_or_else(|_| Vec::new(), |mut slot| std::mem::take(&mut *slot))
    })
}

/// Open the browser file picker on a folder and hand the picked files'
/// object URLs to the review page's `folderMedia` map, so fetches and
/// streamed media serve from disk. Matched srcs queue in
/// [`take_folder_picked`] for a fetch retry.
#[cfg(target_arch = "wasm32")]
pub(crate) fn open_folder_picker(external: &[String], ctx: &egui::Context) {
    use eframe::wasm_bindgen::{JsCast as _, closure::Closure};

    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(element) = document.create_element("input") else {
        return;
    };
    let Ok(input) = element.dyn_into::<web_sys::HtmlInputElement>() else {
        return;
    };
    let _ = input.set_attribute("type", "file");
    let _ = input.set_attribute("multiple", "");
    let _ = input.set_attribute("webkitdirectory", "");
    let _ = input.style().set_property("display", "none");
    if let Some(body) = document.body() {
        let _ = body.append_child(&input);
    }
    let wanted: Vec<String> = external.to_vec();
    let repaint = ctx.clone();
    let input_for_picked = input.clone();
    let closure = Closure::<dyn FnMut()>::wrap(Box::new(move || {
        let Some(files) = input_for_picked.files() else {
            return;
        };
        let Some(review) = review_window() else {
            return;
        };
        let folder_media = js_sys::Reflect::get(
            &review,
            &eframe::wasm_bindgen::JsValue::from_str("folderMedia"),
        )
        .ok()
        .filter(|value| !value.is_null() && !value.is_undefined())
        .unwrap_or_else(|| {
            let map = js_sys::Object::new();
            let _ = js_sys::Reflect::set(
                &review,
                &eframe::wasm_bindgen::JsValue::from_str("folderMedia"),
                &map,
            );
            map.into()
        });
        let mut matched = Vec::new();
        for index in 0..files.length() {
            let Some(file) = files.item(index) else {
                continue;
            };
            let picked = js_sys::Reflect::get(
                file.as_ref(),
                &eframe::wasm_bindgen::JsValue::from_str("webkitRelativePath"),
            )
            .ok()
            .and_then(|value| value.as_string())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| file.name());
            let Some(src) = match_picked_file(&picked, &wanted) else {
                continue;
            };
            let Ok(url) = web_sys::Url::create_object_url_with_blob(&file) else {
                continue;
            };
            if js_sys::Reflect::set(
                &folder_media,
                &eframe::wasm_bindgen::JsValue::from_str(&src),
                &eframe::wasm_bindgen::JsValue::from_str(&url),
            )
            .unwrap_or(false)
            {
                matched.push(src);
            } else {
                let _ = web_sys::Url::revoke_object_url(&url);
            }
        }
        if !matched.is_empty() {
            FOLDER_PICKED.with(|slot| {
                if let Ok(mut slot) = slot.try_borrow_mut() {
                    slot.extend(matched);
                }
            });
            repaint.request_repaint();
        }
        input_for_picked.remove();
    }));
    let _ = input.add_event_listener_with_callback(
        "change",
        closure.as_ref().unchecked_ref::<js_sys::Function>(),
    );
    // The listener must outlive the click; the page owns it from here.
    closure.forget();
    input.click();
}

#[cfg(test)]
mod tests;
