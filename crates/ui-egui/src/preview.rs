//! In-editor course preview window.
//!
//! Plays a clone of the current course, resolved with [`Course::for_play`], starting at the
//! selected slide.
//!
//! # Safety and Memory Architecture
//! To avoid leaking memory per preview without relying on `unsafe`, `Box::leak`,
//! or self-referential lifetimes, [`Preview`] holds an owned [`Course`] and
//! [`Option<PlayerState>`]. During each UI frame, a stack-local [`Player`] is
//! re-created using [`Player::resume(&self.course, state)`]. This keeps all
//! references bounded to the local frame stack, avoids lifetime pollution, and
//! costs negligible validation overhead for courses of standard authoring size.

use crate::EditorRequest;
use crate::preview_lms::{LmsPanelOutput, show_lms_panel};
use crate::preview_why::{TriggerLink, WhyEntry, record_trace_with_reason, show_why_panel};
use coursecraft_course::{Course, Issue, Object, ObjectKind, Severity, Value};
use coursecraft_engine::pretend_lms::{LmsTestStandard, PretendLmsSession, ResumeCheckResult};
use coursecraft_logic::{Effect, HostInfo, Input, PlayPlan, Player, PlayerState, Trace};
use coursecraft_playback::MediaBackend;
use coursecraft_render::{
    FrameOutput, MediaDriver, MediaFetch, MediaSource, PlayerFrame, SlideView, Ticker, encode_png,
    render_player_rgba,
};
use egui::{Align, Id, Layout, Rect, ScrollArea, Ui};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A draw seed from the system clock, so Restart can draw different questions.
fn clock_seed() -> u32 {
    let secs = crate::clock::unix_seconds() % (u64::from(u32::MAX).saturating_add(1));
    u32::try_from(secs).unwrap_or(0)
}

/// The host info preview supplies: no learner name, today's date.
fn preview_host_info() -> HostInfo {
    let secs = i64::try_from(crate::clock::unix_seconds()).unwrap_or(i64::MAX);
    HostInfo {
        learner_name: None,
        date: Some(coursecraft_logic::civil_date(secs)),
    }
}

/// The preview has no media bytes at effect-handling time; images render only
/// when a media source is threaded through, so printed slides use what is known.
struct NoMedia;

impl MediaSource for NoMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

/// Resume a [`Player`] using the cached [`PlayPlan`] when available.
fn resume_with_plan<'c>(
    course: &'c Course,
    state: PlayerState,
    plan: Option<&PlayPlan>,
) -> Result<Player<'c>, Vec<Issue>> {
    match plan {
        Some(plan) => Player::resume_trusted(course, state, plan),
        None => Player::resume(course, state),
    }
}

/// The save-dialog name for a printed slide.
fn print_file_name(player: &Player<'_>) -> String {
    let title = player
        .current_slide()
        .map(|slide| slide.title.trim())
        .unwrap_or_default();
    let cleaned: String = title
        .chars()
        .map(|ch| match ch {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => ch,
        })
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "certificate.png".to_owned()
    } else {
        format!("{cleaned}.png")
    }
}

/// Queue a PNG of the current slide for `Effect::Print`.
fn queue_prints(
    effects: &[Effect],
    player: &Player<'_>,
    media: &dyn MediaSource,
    requests: &mut Vec<EditorRequest>,
) {
    for effect in effects {
        let Effect::Print { exclude, .. } = effect else {
            continue;
        };
        match render_player_rgba(player, 1600, exclude, media, None)
            .and_then(|image| encode_png(&image))
        {
            Ok(png) => requests.push(EditorRequest::SaveImage {
                png,
                suggested_name: print_file_name(player),
            }),
            Err(error) => eprintln!("preview print render failed: {error}"),
        }
    }
}

/// Gap between the slide area and the effect log.
const LOG_GAP: f32 = 10.0;

/// Backdrop color behind the desktop preview modal (~80% black in both light and dark themes).
pub const PREVIEW_BACKDROP_COLOR: egui::Color32 = egui::Color32::from_black_alpha(204);

/// Margin kept between the non-fullscreen preview window and the app window edges.
pub const PREVIEW_MARGIN: f32 = 20.0;

/// Minimum width of the non-fullscreen preview window.
pub const PREVIEW_MIN_WIDTH: f32 = 480.0;

/// Minimum height of the non-fullscreen preview window.
pub const PREVIEW_MIN_HEIGHT: f32 = 320.0;

/// Default initial width of the non-fullscreen preview window.
const PREVIEW_DEFAULT_WIDTH: f32 = 960.0;

/// Default initial height of the non-fullscreen preview window.
const PREVIEW_DEFAULT_HEIGHT: f32 = 640.0;

/// Inner padding of the preview window frame.
const PREVIEW_FRAME_PAD: i8 = 10;

/// Outer reach of edge/corner resize grips past the window border.
const RESIZE_GRIP_OUT: f32 = 4.0;

/// Inner reach of edge resize grips inside the window border.
const RESIZE_GRIP_IN: f32 = 4.0;

/// Corner grip size along each axis inside the window border.
const RESIZE_CORNER_IN: f32 = 8.0;

/// Maximum characters shown inline for a text variable in the live variables panel.
const MAX_TEXT_PREVIEW_CHARS: usize = 24;

/// Duration (in seconds) that a changed variable stays highlighted before fading out.
const VAR_HIGHLIGHT_SECS: f64 = 1.0;

/// Maximum number of log lines retained before dropping the oldest entries.
pub const MAX_PREVIEW_LOG_ENTRIES: usize = 1000;

fn start_lms_session(
    standard: LmsTestStandard,
    course: &Course,
    player: &Player<'_>,
    elapsed_ms: u64,
) -> PretendLmsSession {
    start_lms_session_with_effects(standard, course, player, &[], elapsed_ms)
}

fn start_lms_session_with_effects(
    standard: LmsTestStandard,
    course: &Course,
    player: &Player<'_>,
    effects: &[Effect],
    elapsed_ms: u64,
) -> PretendLmsSession {
    let mut session = PretendLmsSession::new(standard, course);
    if !effects.is_empty() {
        session.on_effects(course, player, effects, elapsed_ms);
    } else if let Some(slide) = player.current_slide() {
        let fallback = [Effect::SlideEntered {
            slide: slide.id.clone(),
        }];
        session.on_effects(course, player, &fallback, elapsed_ms);
    }
    session
}

fn default_lms_standard(course: &Course) -> LmsTestStandard {
    course
        .editor
        .last_publish
        .as_ref()
        .map(|lp| LmsTestStandard::from_publish_stem(lp.standard.as_str()))
        .unwrap_or_default()
}

/// The phone preview's sides, shared with the headless phone picture.
const PHONE_W: f32 = coursecraft_render::PHONE_VIEWPORT.0 as f32;
const PHONE_H: f32 = coursecraft_render::PHONE_VIEWPORT.1 as f32;

/// Target device viewport for in-editor preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewDevice {
    #[default]
    Desktop,
    TabletLandscape,
    TabletPortrait,
    PhoneLandscape,
    PhonePortrait,
}

impl PreviewDevice {
    /// Logical viewport size for responsive player layout, or `None` for Desktop
    /// (which fills the available preview area).
    #[must_use]
    pub const fn logical_size(self) -> Option<egui::Vec2> {
        match self {
            Self::Desktop => None,
            Self::TabletLandscape => Some(egui::vec2(1024.0, 768.0)),
            Self::TabletPortrait => Some(egui::vec2(768.0, 1024.0)),
            Self::PhoneLandscape => Some(egui::vec2(PHONE_H, PHONE_W)),
            Self::PhonePortrait => Some(egui::vec2(PHONE_W, PHONE_H)),
        }
    }

    /// Whether this device has a landscape/portrait orientation toggle.
    #[must_use]
    pub const fn is_rotatable(self) -> bool {
        !matches!(self, Self::Desktop)
    }

    /// Swap landscape and portrait orientations for Tablet/Phone; `Desktop` is unchanged.
    #[must_use]
    pub const fn rotated(self) -> Self {
        match self {
            Self::Desktop => Self::Desktop,
            Self::TabletLandscape => Self::TabletPortrait,
            Self::TabletPortrait => Self::TabletLandscape,
            Self::PhoneLandscape => Self::PhonePortrait,
            Self::PhonePortrait => Self::PhoneLandscape,
        }
    }

    /// Human-readable device label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop",
            Self::TabletLandscape => "Tablet (Landscape)",
            Self::TabletPortrait => "Tablet (Portrait)",
            Self::PhoneLandscape => "Phone (Landscape)",
            Self::PhonePortrait => "Phone (Portrait)",
        }
    }
}

/// Fit `device`'s logical frame inside `available`, scaling down proportionally
/// (never above `1.0`) and centering the result.
#[must_use]
pub fn fit_device_frame(device: PreviewDevice, available: egui::Rect) -> (egui::Rect, f32) {
    let Some(logical) = device.logical_size() else {
        return (available, 1.0);
    };
    if !available.width().is_finite()
        || !available.height().is_finite()
        || available.width() <= 0.0
        || available.height() <= 0.0
        || !logical.x.is_finite()
        || !logical.y.is_finite()
        || logical.x <= 0.0
        || logical.y <= 0.0
    {
        return (egui::Rect::ZERO, 1.0);
    }
    let scale = (available.width() / logical.x)
        .min(available.height() / logical.y)
        .clamp(0.0, 1.0);
    let drawn = logical * scale;
    let rect = egui::Rect::from_center_size(available.center(), drawn);
    (rect, scale)
}

/// Which scope to restart when clicking Replay in preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayScope {
    Slide,
    Scene,
    Course,
}

fn first_course_start_slide(course: &Course) -> Option<String> {
    if let Some(start) = course.start_slide.as_deref()
        && !start.is_empty()
        && course.bank_slide(start).is_none()
        && course.play_slide(start).is_some()
    {
        return Some(start.to_owned());
    }
    course
        .scenes
        .iter()
        .find_map(|scene| scene.start_slide_id())
        .map(str::to_owned)
}

fn first_subset_slide(subset: Option<&[String]>) -> Option<String> {
    subset.and_then(|ids| ids.iter().find(|id| !id.is_empty()).cloned())
}

/// Compute the target start slide ID for a replay `scope`.
#[must_use]
pub fn replay_start_slide(
    course: &Course,
    current_slide: Option<&str>,
    subset: Option<&[String]>,
    scope: ReplayScope,
) -> Option<String> {
    let current = current_slide.filter(|s| !s.is_empty());
    match scope {
        ReplayScope::Slide => {
            if let Some(cur) = current {
                if let Some(ids) = subset {
                    if ids.iter().any(|id| id == cur) {
                        return Some(cur.to_owned());
                    }
                    return first_subset_slide(Some(ids))
                        .or_else(|| first_course_start_slide(course));
                }
                return Some(cur.to_owned());
            }
            first_subset_slide(subset).or_else(|| first_course_start_slide(course))
        }
        ReplayScope::Scene => {
            let scene = current.and_then(|cur| {
                course
                    .scenes
                    .iter()
                    .find(|sc| sc.slides.iter().any(|s| s.id == cur))
            });
            if let Some(ids) = subset {
                if let Some(sc) = scene
                    && let Some(found) = sc.slides.iter().find(|s| ids.iter().any(|id| id == &s.id))
                {
                    return Some(found.id.clone());
                }
                first_subset_slide(Some(ids)).or_else(|| first_course_start_slide(course))
            } else {
                if let Some(sc) = scene
                    && let Some(start) = sc.start_slide_id()
                {
                    return Some(start.to_owned());
                }
                first_course_start_slide(course)
            }
        }
        ReplayScope::Course => {
            first_subset_slide(subset).or_else(|| first_course_start_slide(course))
        }
    }
}

/// State for the in-editor course preview window.
pub struct Preview {
    /// Owned copy of the course being previewed, resolved for play with
    /// [`Course::for_play`] (master triggers and playing master objects in each slide).
    pub course: Course,
    /// The course's own start slide, which Replay Course goes back to.
    course_start: Option<String>,
    /// The start slide this preview session was opened with (for Restart / Preview from here).
    initial_start_slide: Option<String>,
    /// Player state machine, re-instantiated into a transient [`Player`] each frame.
    pub state: Option<PlayerState>,
    /// ID of the slide currently shown by `state`, updated whenever `state` changes.
    current_slide_id: Option<String>,
    /// Validation errors encountered when initializing or resuming the course.
    pub errors: Vec<Issue>,
    /// Compositor and pointer input handler.
    pub view: SlideView,
    /// Learner-facing player frame shared with the published player.
    pub frame: PlayerFrame,
    /// Real-time frame clock accumulator.
    pub ticker: Ticker,
    /// Last egui frame timestamp (`InputState::time`), used to measure real
    /// elapsed wall time across delayed wakes.
    last_frame_time: Option<f64>,
    /// Drives the playback backend from runtime media effects.
    pub media: MediaDriver,
    /// Emitted effects formatted as JSON strings.
    pub log: Vec<String>,
    /// Requests queued from the preview, such as saving a printed slide.
    pub requests: Vec<EditorRequest>,
    /// Whether the collapsible effect log panel is visible.
    pub show_log: bool,
    /// Whether the collapsible live variables panel is visible.
    pub show_variables: bool,
    /// Whether the collapsible "Why?" trigger-explanation panel is visible.
    pub show_why: bool,
    /// Plain-language trigger explanations recorded while `show_why` is open.
    pub why_entries: Vec<WhyEntry>,
    /// Trigger link clicked in the "Why?" panel, to be handled by the editor.
    pub pending_trigger_link: Option<TriggerLink>,
    /// Whether the collapsible "LMS" test panel is visible (`F6`).
    pub show_lms: bool,
    /// Selected LMS/LRS standard for the Preview LMS test panel.
    pub lms_standard: LmsTestStandard,
    /// Active simulated LMS/LRS session, created lazily only while `show_lms` is true.
    lms_session: Option<PretendLmsSession>,
    /// Elapsed preview time in milliseconds forwarded to the simulated LMS session.
    lms_elapsed_ms: u64,
    /// Whether the "Raw calls" section in the LMS panel is expanded.
    lms_show_raw: bool,
    /// Latest result from **Close and reopen** resume verification in the LMS panel.
    pub lms_last_resume: Option<ResumeCheckResult>,
    /// Variable names referenced via `%var%` in course text objects.
    referenced_vars: HashSet<String>,
    /// Last observed variable values, used to detect changes for the highlight fade.
    last_var_values: BTreeMap<String, Value>,
    /// Timestamp (`egui::InputState::time`) when each variable last changed.
    var_changed_at: HashMap<String, f64>,
    /// Whether the course has ended.
    pub ended: bool,
    /// Whether the preview window currently owns keyboard interaction: it was the
    /// last thing clicked, or the pointer is over it.
    pub has_focus: bool,
    /// Whether a text input inside the preview had focus at the end of the previous frame.
    had_text_focus: bool,
    /// Outer rect of the preview window in the last frame (tracked for tests).
    pub window_rect: Option<Rect>,
    /// Last non-fullscreen preview window rect (position + size).
    non_fullscreen_rect: Option<Rect>,
    /// Remembered non-fullscreen size for the current editor session.
    remembered_size: Option<egui::Vec2>,
    /// Whether the preview window is currently filling the app window.
    pub fullscreen: bool,
    /// Previous OS window fullscreen state before Preview entered fullscreen (`None` if not entered by Preview).
    #[cfg(not(target_arch = "wasm32"))]
    restore_window_fullscreen: Option<bool>,
    /// Last `egui::Context` seen in `show`, used to restore OS fullscreen if Preview is dropped externally.
    #[cfg(not(target_arch = "wasm32"))]
    last_ctx: Option<egui::Context>,
    /// Cached play order for [`Player::resume_trusted`], updated on open/restart/retry.
    play_plan: Option<PlayPlan>,
    /// Optional subset of slide IDs when running "Preview this slide" or "Preview selected slides".
    preview_subset: Option<Vec<String>>,
    // Replay needs the authored draw IDs even after their questions change.
    authored_subset: Option<Vec<String>>,
    /// Whether the "This is the end of the preview" popup is currently visible.
    pub end_of_preview_popup: bool,
    /// Selected device viewport size/orientation for preview.
    pub device: PreviewDevice,
    /// Set to `true` when the user changes `device` from the preview toolbar.
    pub device_changed: bool,
    /// Slide ID requested to open in the editor when "Edit Slide" is clicked.
    pub pending_edit_slide: Option<String>,
    /// How the preview opens (the ⚙ menu), saved per computer.
    pub settings: crate::PreviewSettings,
    /// Set to `true` when `settings` changed and must be saved.
    pub settings_changed: bool,
    /// Enter full screen on the next frame, as the settings ask.
    start_full_screen: bool,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.media.stop_all();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(false) = self.restore_window_fullscreen.take()
            && let Some(ctx) = self.last_ctx.take()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
    }
}

/// Next focus state of the preview window: a press decides (inside gives focus,
/// outside takes it away); without a press, hovering the window grants focus and
/// otherwise the previous state is kept.
#[must_use]
pub fn next_preview_focus(prev: bool, pressed: bool, pointer_inside: bool) -> bool {
    if pressed {
        pointer_inside
    } else {
        prev || pointer_inside
    }
}

fn project_path_id() -> Id {
    Id::unique("coursecraft_preview_project_path")
}

/// Tell the preview where the open project is on disk, so that it finds the course's files.
pub fn set_project_path(ctx: &egui::Context, path: Option<&std::path::Path>) {
    ctx.data_mut(|data| match path {
        Some(path) => {
            data.insert_temp(project_path_id(), path.to_path_buf());
        }
        None => data.remove::<std::path::PathBuf>(project_path_id()),
    });
}

/// The address of a packaged file in the folder of the open project. A project in one file,
/// or not saved yet, has no such folder.
#[cfg(not(target_arch = "wasm32"))]
fn project_file_url(ctx: &egui::Context, url: &str) -> Option<String> {
    let path: std::path::PathBuf = ctx.data(|data| data.get_temp(project_path_id()))?;
    let media = coursecraft_format::media_dir_of(&path)?;
    coursecraft_format::media_file_url(&media, url)
}

#[cfg(target_arch = "wasm32")]
fn project_file_url(_ctx: &egui::Context, _url: &str) -> Option<String> {
    None
}

/// Open a link, or a file of the course from the project's folder. Nothing outside that
/// folder opens.
fn open_address(ctx: &egui::Context, url: &str, log: &mut Vec<String>) {
    let address = if coursecraft_course::is_valid_link_url(url) {
        Some(url.to_owned())
    } else {
        project_file_url(ctx, url)
    };
    match address {
        Some(address) => ctx.open_url(egui::OpenUrl::new_tab(address)),
        None => log.push("The file opens in the published course".to_owned()),
    }
}

pub(crate) fn record_effects(
    effects: &[Effect],
    log: &mut Vec<String>,
    ended: &mut bool,
    ctx: Option<&egui::Context>,
) {
    for effect in effects {
        if let Ok(line) = serde_json::to_string(effect) {
            if log.len() >= MAX_PREVIEW_LOG_ENTRIES {
                let overflow = log
                    .len()
                    .saturating_sub(MAX_PREVIEW_LOG_ENTRIES)
                    .saturating_add(1);
                log.drain(0..overflow.min(log.len()));
            }
            log.push(line);
        }
        match effect {
            Effect::OpenUrl { url, .. } => {
                if let Some(ctx) = ctx {
                    open_address(ctx, url, log);
                }
            }
            Effect::Exit => {
                *ended = true;
            }
            Effect::Restarted => {
                *ended = false;
            }
            Effect::RunJavaScript { .. } => {
                log.push("JavaScript runs in the published course".to_owned());
            }
            Effect::DownloadFile { .. } => {
                log.push("Downloading a file works in the published course".to_owned());
            }
            Effect::PrintResults { .. } => {
                log.push("Printing the results works in the published course".to_owned());
            }
            Effect::Print { .. } => {
                log.push("Printing works in the published course or the editor preview".to_owned());
            }
            _ => {}
        }
    }
}

/// Upper bound on follow-up inputs chained from one batch of effects.
const MAX_MEDIA_FOLLOWUPS: usize = 1000;

fn handle_player_input(
    player: &mut Player<'_>,
    input: &Input,
    why: Option<(&Course, &mut Vec<WhyEntry>)>,
) -> Vec<Effect> {
    if let Some((course, entries)) = why {
        let locked_reason = player.next_locked_reason();
        let mut trace = Trace::new();
        let effects = player.handle_traced(input, &mut trace);
        record_trace_with_reason(course, &trace, locked_reason, entries);
        effects
    } else {
        player.handle(input)
    }
}

#[derive(Default, Clone, Copy)]
struct FeedOutcome {
    dispatched: bool,
    slide_entered: bool,
}

impl FeedOutcome {
    fn merge(&mut self, other: Self) {
        self.dispatched |= other.dispatched;
        self.slide_entered |= other.slide_entered;
    }
}

/// Apply media effects and feed the follow-up inputs (missing media) back to
/// the player until no more arise.
#[allow(clippy::too_many_arguments)]
fn dispatch_media_effects(
    media: &mut MediaDriver,
    player: &mut Player<'_>,
    effects: &[Effect],
    media_source: Option<&dyn MediaSource>,
    log: &mut Vec<String>,
    ended: &mut bool,
    ctx: Option<&egui::Context>,
    why: Option<(&Course, &mut Vec<WhyEntry>)>,
    out_effects: Option<&mut Vec<Effect>>,
) -> FeedOutcome {
    let mut queue = media.apply_signals(player, effects, media_source).into();
    feed_inputs(
        media,
        player,
        &mut queue,
        media_source,
        log,
        ended,
        ctx,
        why,
        out_effects,
    )
}

#[allow(clippy::too_many_arguments)]
fn feed_inputs(
    media: &mut MediaDriver,
    player: &mut Player<'_>,
    queue: &mut std::collections::VecDeque<coursecraft_render::MediaSignal>,
    media_source: Option<&dyn MediaSource>,
    log: &mut Vec<String>,
    ended: &mut bool,
    ctx: Option<&egui::Context>,
    mut why: Option<(&Course, &mut Vec<WhyEntry>)>,
    mut out_effects: Option<&mut Vec<Effect>>,
) -> FeedOutcome {
    let mut outcome = FeedOutcome::default();
    let mut budget = MAX_MEDIA_FOLLOWUPS;
    while let Some(signal) = queue.pop_front() {
        let Some(input) = media.current_input(signal) else {
            continue;
        };
        if budget == 0 {
            break;
        }
        budget -= 1;
        outcome.dispatched = true;
        let effects = match why {
            Some((course, ref mut entries)) => {
                handle_player_input(player, &input, Some((course, entries)))
            }
            None => player.handle(&input),
        };
        if effects
            .iter()
            .any(|effect| matches!(effect, Effect::SlideEntered { .. }))
        {
            outcome.slide_entered = true;
        }
        record_effects(&effects, log, ended, ctx);
        queue.extend(media.apply_signals(player, &effects, media_source));
        if let Some(sink) = out_effects.as_deref_mut() {
            sink.extend(effects);
        }
    }
    outcome
}

#[allow(clippy::too_many_arguments)]
fn poll_media_events(
    media: &mut MediaDriver,
    player: &mut Player<'_>,
    media_source: Option<&dyn MediaSource>,
    log: &mut Vec<String>,
    ended: &mut bool,
    ctx: Option<&egui::Context>,
    why: Option<(&Course, &mut Vec<WhyEntry>)>,
    out_effects: Option<&mut Vec<Effect>>,
) -> FeedOutcome {
    let mut queue = media.poll(media_source).into();
    feed_inputs(
        media,
        player,
        &mut queue,
        media_source,
        log,
        ended,
        ctx,
        why,
        out_effects,
    )
}

fn collect_percent_vars(text: &str, out: &mut HashSet<String>) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes.get(i) == Some(&b'%') {
            if bytes.get(i + 1) == Some(&b'%') {
                i += 2;
                continue;
            }
            let mut j = i + 1;
            while j < bytes.len() && bytes.get(j) != Some(&b'%') {
                j += 1;
            }
            if j < bytes.len() {
                let name_len = j - (i + 1);
                if (1..=128).contains(&name_len)
                    && let Some(slice) = bytes.get(i + 1..j)
                    && let Ok(name) = std::str::from_utf8(slice)
                {
                    // `%name:format%` watches the variable, whatever the format.
                    let name = name.split_once(':').map_or(name, |(name, _)| name);
                    out.insert(name.to_owned());
                    i = j + 1;
                    continue;
                }
            }
            i += 1;
        } else {
            i += 1;
        }
    }
}

fn collect_object_percent_vars(obj: &Object, out: &mut HashSet<String>) {
    match &obj.kind {
        ObjectKind::Text { text, .. } => collect_percent_vars(text, out),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => collect_percent_vars(&shape_text.text, out),
        ObjectKind::Button { label, .. } => collect_percent_vars(label, out),
        ObjectKind::Checkbox { label, .. } => collect_percent_vars(label, out),
        ObjectKind::RadioGroup { options, .. } => {
            for opt in options {
                collect_percent_vars(&opt.label, out);
            }
        }
        ObjectKind::Marker { title, body, .. } => {
            collect_percent_vars(title, out);
            collect_percent_vars(body, out);
        }
        ObjectKind::Table { rows, .. } => {
            for row in rows {
                for cell in &row.cells {
                    collect_percent_vars(&cell.text, out);
                }
            }
        }
        ObjectKind::Chart {
            title,
            category_axis_title,
            value_axis_title,
            categories,
            series,
            ..
        } => {
            if let Some(t) = title {
                collect_percent_vars(t, out);
            }
            if let Some(t) = category_axis_title {
                collect_percent_vars(t, out);
            }
            if let Some(t) = value_axis_title {
                collect_percent_vars(t, out);
            }
            for cat in categories {
                collect_percent_vars(cat, out);
            }
            for ser in series {
                collect_percent_vars(&ser.name, out);
            }
        }
        _ => {}
    }
}

fn referenced_variables_in_course_subset(
    course: &Course,
    subset: Option<&[String]>,
) -> HashSet<String> {
    let mut out = HashSet::new();
    for slide in course.slides() {
        if let Some(ids) = subset
            && !ids.iter().any(|id| id == &slide.id)
        {
            continue;
        }
        for obj in &slide.objects {
            collect_object_percent_vars(obj, &mut out);
        }
        for layer in &slide.layers {
            for obj in &layer.objects {
                collect_object_percent_vars(obj, &mut out);
            }
        }
    }
    out
}

fn format_live_value(val: &Value) -> (String, Option<String>) {
    match val {
        Value::Bool(b) => (if *b { "true" } else { "false" }.to_owned(), None),
        Value::Number(n) => {
            if !n.is_finite() || *n == 0.0 {
                return ("0".to_owned(), None);
            }
            let formatted = format!("{n:.2}");
            let trimmed = if formatted.contains('.') {
                formatted.trim_end_matches('0').trim_end_matches('.')
            } else {
                formatted.as_str()
            };
            (trimmed.to_owned(), None)
        }
        Value::Text(s) => {
            let mut chars = s.chars();
            let prefix: String = chars.by_ref().take(MAX_TEXT_PREVIEW_CHARS).collect();
            if chars.next().is_some() {
                (format!("{prefix}…"), Some(s.clone()))
            } else {
                (s.clone(), None)
            }
        }
    }
}

fn show_variables_panel(
    ui: &mut Ui,
    course: &Course,
    player: &Player,
    referenced_vars: &HashSet<String>,
    var_changed_at: &HashMap<String, f64>,
    now: f64,
) {
    let p = coursecraft_render::palette(ui.ctx());
    ui.label(egui::RichText::new(tl!("Variables")).strong());
    if course.variables.is_empty() {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(tl!("No variables in this course."))
                .small()
                .color(p.text_secondary),
        );
        return;
    }

    let mut vars: Vec<&coursecraft_course::VariableDef> = course.variables.iter().collect();
    vars.sort_by_key(|v| !referenced_vars.contains(&v.name));

    ScrollArea::vertical()
        .id_salt("preview_variables_scroll")
        .min_scrolled_height(0.0)
        .max_height(ui.available_height().max(0.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (idx, var) in vars.iter().enumerate() {
                let live_val = player.variable(&var.name).unwrap_or(&var.value);
                let (display_val, full_tooltip) = format_live_value(live_val);
                let highlight_alpha = var_changed_at
                    .get(&var.name)
                    .and_then(|&t| {
                        let elapsed = now - t;
                        if (0.0..VAR_HIGHLIGHT_SECS).contains(&elapsed) {
                            Some(((VAR_HIGHLIGHT_SECS - elapsed) / VAR_HIGHLIGHT_SECS) as f32)
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0.0);
                let row_fill = if highlight_alpha > 0.0 {
                    p.accent.gamma_multiply(0.25 * highlight_alpha)
                } else if idx % 2 == 1 {
                    p.hover.gamma_multiply(0.4)
                } else {
                    egui::Color32::TRANSPARENT
                };

                egui::Frame::new()
                    .fill(row_fill)
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .corner_radius(4.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let name_w = (ui.available_width() - 60.0).max(40.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(name_w, 16.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(egui::RichText::new(&var.name).strong())
                                            .truncate(),
                                    );
                                },
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(crate::variables::value_kind_name(
                                        live_val.kind(),
                                    ))
                                    .small()
                                    .color(p.text_secondary),
                                );
                            });
                        });
                        let val_resp = ui.add(
                            egui::Label::new(egui::RichText::new(&display_val).monospace())
                                .truncate(),
                        );
                        if let Some(full) = full_tooltip {
                            val_resp.on_hover_text(full);
                        }
                    });
            }
        });
}

impl Preview {
    /// Create a new preview for the given course, optionally previewing only a single slide.
    #[must_use]
    pub fn new(course: &Course, start_slide: Option<&str>) -> Self {
        match start_slide.filter(|s| !s.is_empty()) {
            Some(id) => Self::new_subset(course, Some(&[id.to_owned()])),
            None => Self::new_subset(course, None),
        }
    }

    /// Create a full-course preview starting at `slide_id` (not a partial subset).
    ///
    /// If `slide_id` is empty or does not refer to a play-order slide (e.g. a bank slide),
    /// starts from the course's normal start slide.
    #[must_use]
    pub fn new_from_slide(course: &Course, slide_id: &str) -> Self {
        let original_start = course.start_slide.clone();
        let mut course_clone = course.clone();
        if !slide_id.is_empty()
            && course.bank_slide(slide_id).is_none()
            && course.play_slide(slide_id).is_some()
        {
            course_clone.start_slide = Some(slide_id.to_owned());
        }
        let mut preview = Self::new_subset(&course_clone, None);
        preview.course_start = original_start;
        preview.enter_from_previous_slide();
        preview
    }

    /// Create a new preview for the given course, optionally restricted to a subset of slide IDs.
    #[must_use]
    pub fn new_subset(course: &Course, subset: Option<&[String]>) -> Self {
        Self::new_subset_from(course, subset, None)
    }

    /// Like [`Preview::new_subset`], but a subset preview starts on
    /// `start_slide` when it is in the subset (a draw slide id lands on its
    /// first drawn question); otherwise it starts at the subset's first slide.
    #[must_use]
    pub fn new_subset_from(
        course: &Course,
        subset: Option<&[String]>,
        start_slide: Option<&str>,
    ) -> Self {
        let course_start = course.start_slide.clone();
        // Errors are the authored course's; the preview plays the resolved one, with master
        // triggers and playing master objects in each slide (M76).
        let errors: Vec<Issue> = course
            .validate()
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .collect();
        let course_clone = course.for_play().into_owned();
        let subset_owned: Option<Vec<String>> = subset.and_then(|ids| {
            let filtered: Vec<String> = ids.iter().filter(|id| !id.is_empty()).cloned().collect();
            if filtered.is_empty() {
                None
            } else {
                Some(filtered)
            }
        });
        let initial_start_slide = if subset_owned.is_some() {
            start_slide.map(str::to_owned)
        } else {
            course_start.clone()
        };
        let referenced_vars =
            referenced_variables_in_course_subset(&course_clone, subset_owned.as_deref());
        let lms_standard = default_lms_standard(&course_clone);

        if !errors.is_empty() {
            return Self {
                course: course_clone,
                course_start,
                initial_start_slide,
                state: None,
                current_slide_id: None,
                errors,
                view: SlideView::new(),
                frame: PlayerFrame::new(),
                ticker: Ticker::new(),
                last_frame_time: None,
                media: MediaDriver::new(),
                log: Vec::new(),
                requests: Vec::new(),
                show_log: false,
                show_variables: false,
                show_why: false,
                why_entries: Vec::new(),
                pending_trigger_link: None,
                show_lms: false,
                lms_standard,
                lms_session: None,
                lms_elapsed_ms: 0,
                lms_show_raw: false,
                lms_last_resume: None,
                referenced_vars,
                last_var_values: BTreeMap::new(),
                var_changed_at: HashMap::new(),
                ended: false,
                has_focus: true,
                had_text_focus: false,
                window_rect: None,
                non_fullscreen_rect: None,
                remembered_size: None,
                fullscreen: false,
                #[cfg(not(target_arch = "wasm32"))]
                restore_window_fullscreen: None,
                #[cfg(not(target_arch = "wasm32"))]
                last_ctx: None,
                play_plan: None,
                authored_subset: subset_owned.clone(),
                preview_subset: subset_owned,
                end_of_preview_popup: false,
                device: PreviewDevice::Desktop,
                device_changed: false,
                settings: crate::PreviewSettings::default(),
                settings_changed: false,
                start_full_screen: false,
                pending_edit_slide: None,
            };
        }

        let player_res = match subset_owned.as_deref() {
            Some(ids) => match start_slide.filter(|id| !id.is_empty()) {
                Some(start) => {
                    Player::with_preview_subset_from(&course_clone, clock_seed(), ids, start)
                }
                None => Player::with_preview_subset(&course_clone, clock_seed(), ids),
            },
            None => Player::with_draw_seed(&course_clone, clock_seed()),
        };

        match player_res {
            Ok(mut player) => {
                player.set_host_info(preview_host_info());
                let effects = player.handle(&Input::Start);
                let mut log = Vec::new();
                let mut ended = false;
                let mut requests = Vec::new();
                record_effects(&effects, &mut log, &mut ended, None);
                queue_prints(&effects, &player, &NoMedia, &mut requests);
                let mut media = MediaDriver::new();
                let mut queue = media.apply_signals(&player, &effects, None).into();
                feed_inputs(
                    &mut media,
                    &mut player,
                    &mut queue,
                    None,
                    &mut log,
                    &mut ended,
                    None,
                    None,
                    None,
                );
                let end_of_preview_popup = player.take_preview_boundary();
                let actual_subset = if player.is_partial_preview() {
                    Some(
                        player
                            .play_order()
                            .iter()
                            .map(|s| s.id.clone())
                            .collect::<Vec<_>>(),
                    )
                } else {
                    None
                };
                let plan = player.play_plan();
                let current_slide_id = player.current_slide().map(|s| s.id.clone());
                let state = player.into_state();
                let last_var_values = state.variables.clone();
                let mut preview = Self {
                    course: course_clone,
                    course_start,
                    initial_start_slide,
                    state: Some(state),
                    current_slide_id,
                    errors: Vec::new(),
                    view: SlideView::new(),
                    frame: PlayerFrame::new(),
                    ticker: Ticker::new(),
                    last_frame_time: None,
                    media,
                    log,
                    requests,
                    show_log: false,
                    show_variables: false,
                    show_why: false,
                    why_entries: Vec::new(),
                    pending_trigger_link: None,
                    show_lms: false,
                    lms_standard,
                    lms_session: None,
                    lms_elapsed_ms: 0,
                    lms_show_raw: false,
                    lms_last_resume: None,
                    referenced_vars,
                    last_var_values,
                    var_changed_at: HashMap::new(),
                    ended,
                    has_focus: true,
                    had_text_focus: false,
                    window_rect: None,
                    non_fullscreen_rect: None,
                    remembered_size: None,
                    fullscreen: false,
                    #[cfg(not(target_arch = "wasm32"))]
                    restore_window_fullscreen: None,
                    #[cfg(not(target_arch = "wasm32"))]
                    last_ctx: None,
                    play_plan: Some(plan),
                    authored_subset: subset_owned,
                    preview_subset: actual_subset,
                    end_of_preview_popup,
                    device: PreviewDevice::Desktop,
                    device_changed: false,
                    pending_edit_slide: None,
                    settings: crate::PreviewSettings::default(),
                    settings_changed: false,
                    start_full_screen: false,
                };
                preview.enter_from_previous_slide();
                preview
            }
            Err(issues) => Self {
                course: course_clone,
                course_start,
                initial_start_slide,
                state: None,
                current_slide_id: None,
                errors: issues,
                view: SlideView::new(),
                frame: PlayerFrame::new(),
                ticker: Ticker::new(),
                last_frame_time: None,
                media: MediaDriver::new(),
                log: Vec::new(),
                requests: Vec::new(),
                show_log: false,
                show_variables: false,
                show_why: false,
                why_entries: Vec::new(),
                pending_trigger_link: None,
                show_lms: false,
                lms_standard,
                lms_session: None,
                lms_elapsed_ms: 0,
                lms_show_raw: false,
                lms_last_resume: None,
                referenced_vars,
                last_var_values: BTreeMap::new(),
                var_changed_at: HashMap::new(),
                ended: false,
                has_focus: true,
                had_text_focus: false,
                window_rect: None,
                non_fullscreen_rect: None,
                remembered_size: None,
                fullscreen: false,
                #[cfg(not(target_arch = "wasm32"))]
                restore_window_fullscreen: None,
                #[cfg(not(target_arch = "wasm32"))]
                last_ctx: None,
                play_plan: None,
                authored_subset: subset_owned.clone(),
                preview_subset: subset_owned,
                end_of_preview_popup: false,
                device: PreviewDevice::Desktop,
                device_changed: false,
                pending_edit_slide: None,
                settings: crate::PreviewSettings::default(),
                settings_changed: false,
                start_full_screen: false,
            },
        }
    }

    /// A preview opened on a slide plays the transition into it, from the slide before it in
    /// the course at rest. Where the published course itself starts there is no slide to come
    /// from, so nothing plays, as in the published course.
    fn enter_from_previous_slide(&mut self) {
        let Some(state) = self.state.clone() else {
            return;
        };
        let Ok(player) = resume_with_plan(&self.course, state, self.play_plan.as_ref()) else {
            return;
        };
        let Some(current) = player.current_slide() else {
            return;
        };
        if current.transition.is_none() {
            return;
        }
        if self.authored_subset.is_none() {
            let start = match self.course_start.as_deref() {
                Some(id) if self.course.play_slide(id).is_some() => Some(id.to_owned()),
                _ => self
                    .course
                    .scenes
                    .iter()
                    .find_map(|scene| scene.start_slide_id())
                    .map(str::to_owned),
            };
            if start.as_deref() == Some(current.id.as_str()) {
                return;
            }
        }
        let mut before = None;
        for slide in self.course.slides() {
            if slide.id == current.id {
                break;
            }
            before = Some(slide);
        }
        let known = self.course.slides().any(|slide| slide.id == current.id);
        let Some(before) = before.filter(|_| known) else {
            return;
        };
        let items: Vec<_> =
            coursecraft_render::compose_authoring_layers(&self.course, before, None, &[], false)
                .into_iter()
                .filter(|item| match &item.hit {
                    coursecraft_render::Hit::Object(id) => before
                        .object(id)
                        .is_none_or(|(object, _)| object.initial_state != "hidden"),
                    _ => true,
                })
                .collect();
        let bg = self.course.slide_background(before).clone();
        self.view.enter_from(before.id.clone(), items, Some(bg));
    }

    /// Whether this preview is running a partial subset of slides.
    #[must_use]
    pub fn is_partial_preview(&self) -> bool {
        self.preview_subset.is_some()
    }

    /// ID of the slide currently shown in Preview, if initialized.
    #[must_use]
    pub fn current_slide_id(&self) -> Option<&str> {
        self.current_slide_id.as_deref()
    }

    /// Actual slide IDs in play order for a partial preview (test hook).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn preview_play_order_for_test(&self) -> Option<&[String]> {
        self.preview_subset.as_deref()
    }

    /// Whether a simulated LMS/LRS bridge is currently active.
    #[must_use]
    pub fn has_lms_bridge(&self) -> bool {
        self.lms_session.is_some()
    }

    /// Replace the media playback backend (useful for injecting [`NullBackend`] in tests).
    #[must_use]
    pub fn with_backend(mut self, backend: Box<dyn MediaBackend>) -> Self {
        self.media.set_backend(backend);
        self
    }

    /// Seed the initial non-fullscreen size from the editor session.
    pub fn set_initial_size(&mut self, size: Option<egui::Vec2>) {
        self.remembered_size = size;
        self.non_fullscreen_rect = None;
    }

    /// Last non-fullscreen size, to remember across preview openings in this session.
    #[must_use]
    pub fn remembered_size(&self) -> Option<egui::Vec2> {
        self.remembered_size
    }

    /// Whether the preview initialized a valid player runtime.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty() && self.state.is_some()
    }

    /// Set the preview device viewport.
    pub fn set_device(&mut self, device: PreviewDevice) {
        self.device = device;
    }

    /// Open the way the ⚙ menu says: full screen, sound, side panels.
    pub fn apply_settings(&mut self, settings: crate::PreviewSettings) {
        self.settings = settings;
        self.start_full_screen = settings.full_screen;
        if settings.muted {
            self.frame.set_volume(0.0);
            // Sound that starts with the first slide is silent too.
            self.media.set_volume(0.0);
        }
        if settings.keep_panels {
            self.show_log = settings.panels.log;
            self.show_variables = settings.panels.variables;
            self.show_why = settings.panels.why;
            self.show_lms = settings.panels.lms;
        }
    }

    /// Current preview device viewport.
    #[must_use]
    pub fn device(&self) -> PreviewDevice {
        self.device
    }

    /// Restart playback from the slide this preview was opened on (or the first slide of the subset).
    pub fn restart(&mut self) {
        self.restart_with_start(self.initial_start_slide.clone(), clock_seed());
    }

    /// Restart playback according to `scope` while preserving any active preview subset.
    pub fn restart_scope(&mut self, scope: ReplayScope) {
        if !self.errors.is_empty() {
            self.media.stop_all();
            self.end_of_preview_popup = false;
            return;
        }
        let current_slide = self.state.as_ref().and_then(|st| {
            resume_with_plan(&self.course, st.clone(), self.play_plan.as_ref())
                .ok()
                .and_then(|p| p.current_slide().map(|s| s.id.clone()))
        });
        let target = replay_start_slide(
            &self.course,
            current_slide.as_deref(),
            self.preview_subset.as_deref(),
            scope,
        );
        let mut seed = clock_seed();
        let start = if self.authored_subset.is_some() {
            match scope {
                ReplayScope::Slide => {
                    // The current bank question must still be in the draw.
                    if let Some(state) = &self.state {
                        seed = state.draw_seed;
                    }
                    target
                }
                ReplayScope::Scene => self.initial_start_slide.clone().or(target),
                ReplayScope::Course => self.initial_start_slide.clone(),
            }
        } else {
            match scope {
                ReplayScope::Course => self.course_start.clone(),
                _ => target.or_else(|| self.course_start.clone()),
            }
        };
        self.restart_with_start(start, seed);
    }

    fn restart_with_start(&mut self, start_slide: Option<String>, seed: u32) {
        self.media.stop_all();
        self.end_of_preview_popup = false;
        if !self.errors.is_empty() {
            return;
        }
        let player_res = match self.authored_subset.as_deref() {
            Some(ids) => match start_slide.as_deref() {
                Some(id) => Player::with_preview_subset_from(&self.course, seed, ids, id),
                None => Player::with_preview_subset(&self.course, seed, ids),
            },
            None => {
                self.course.start_slide = start_slide;
                Player::with_draw_seed(&self.course, seed)
            }
        };
        if let Ok(mut player) = player_res {
            self.log.clear();
            self.why_entries.clear();
            self.requests.clear();
            player.set_host_info(preview_host_info());
            let mut effects = handle_player_input(
                &mut player,
                &Input::Start,
                self.show_why
                    .then_some((&self.course, &mut self.why_entries)),
            );
            self.ended = false;
            record_effects(&effects, &mut self.log, &mut self.ended, None);
            queue_prints(&effects, &player, &NoMedia, &mut self.requests);
            let mut queue = self.media.apply_signals(&player, &effects, None).into();
            feed_inputs(
                &mut self.media,
                &mut player,
                &mut queue,
                None,
                &mut self.log,
                &mut self.ended,
                None,
                self.show_why
                    .then_some((&self.course, &mut self.why_entries)),
                self.show_lms.then_some(&mut effects),
            );
            if player.take_preview_boundary() {
                self.end_of_preview_popup = true;
            }
            self.preview_subset = player
                .is_partial_preview()
                .then(|| player.play_order().iter().map(|s| s.id.clone()).collect());
            self.play_plan = Some(player.play_plan());
            self.lms_elapsed_ms = 0;
            self.lms_last_resume = None;
            if self.show_lms {
                self.lms_session = Some(start_lms_session_with_effects(
                    self.lms_standard,
                    &self.course,
                    &player,
                    &effects,
                    0,
                ));
            } else {
                self.lms_session = None;
            }
            let current_slide_id = player.current_slide().map(|s| s.id.clone());
            let state = player.into_state();
            self.last_var_values = state.variables.clone();
            self.var_changed_at.clear();
            self.state = Some(state);
            self.current_slide_id = current_slide_id;
            self.ticker = Ticker::new();
            self.last_frame_time = None;
            self.frame.restart();
            self.view = SlideView::new();
            self.enter_from_previous_slide();
            self.media.set_rate(1.0);
        }
    }

    /// Feed a runtime input to the player, updating state and returning emitted effects.
    pub fn handle(&mut self, input: &Input, ctx: Option<&egui::Context>) -> Vec<Effect> {
        let Some(state) = self.state.take() else {
            return Vec::new();
        };
        let previous_seed = state.draw_seed;
        let Ok(mut player) = resume_with_plan(&self.course, state, self.play_plan.as_ref()) else {
            return Vec::new();
        };
        let effects = handle_player_input(
            &mut player,
            input,
            self.show_why
                .then_some((&self.course, &mut self.why_entries)),
        );
        if matches!(input, Input::SetSpeed { .. }) {
            self.media.set_rate(player.speed());
        }
        record_effects(&effects, &mut self.log, &mut self.ended, ctx);
        queue_prints(&effects, &player, &NoMedia, &mut self.requests);
        let mut followup_effects = Vec::new();
        let outcome = dispatch_media_effects(
            &mut self.media,
            &mut player,
            &effects,
            None,
            &mut self.log,
            &mut self.ended,
            ctx,
            self.show_why
                .then_some((&self.course, &mut self.why_entries)),
            self.show_lms.then_some(&mut followup_effects),
        );
        if outcome.slide_entered
            || effects
                .iter()
                .any(|effect| matches!(effect, Effect::SlideEntered { .. }))
        {
            self.ticker.reset();
        }
        if player.take_preview_boundary() {
            self.end_of_preview_popup = true;
        }
        if self.show_lms {
            if let Input::Tick { ms } = input {
                self.lms_elapsed_ms = self.lms_elapsed_ms.saturating_add(u64::from(*ms));
            }
            if self.lms_session.is_none() {
                self.lms_session = Some(start_lms_session(
                    self.lms_standard,
                    &self.course,
                    &player,
                    self.lms_elapsed_ms,
                ));
            }
            if let Some(session) = self.lms_session.as_mut() {
                session.on_effects(&self.course, &player, &effects, self.lms_elapsed_ms);
                if !followup_effects.is_empty() {
                    session.on_effects(
                        &self.course,
                        &player,
                        &followup_effects,
                        self.lms_elapsed_ms,
                    );
                }
            }
        } else {
            self.lms_session = None;
            self.lms_last_resume = None;
            self.lms_elapsed_ms = 0;
        }
        if player.is_partial_preview() && player.state().draw_seed != previous_seed {
            self.preview_subset = Some(player.play_order().iter().map(|s| s.id.clone()).collect());
        }
        self.play_plan = Some(player.play_plan());
        self.current_slide_id = player.current_slide().map(|s| s.id.clone());
        self.state = Some(player.into_state());
        effects
    }

    /// Update backend video layout positions for the current slide's videos.
    pub fn layout_videos(&mut self) {
        let Some(state) = self.state.clone() else {
            return;
        };
        if let Ok(player) = resume_with_plan(&self.course, state, self.play_plan.as_ref()) {
            self.media
                .layout_videos_with_visibility(&player, &self.view, false);
        }
    }

    /// Render validation error messages when the course cannot be previewed.
    fn show_errors(&self, ui: &mut Ui) {
        let p = coursecraft_render::palette(ui.ctx());
        ui.heading(tl!("Course validation errors"));
        ui.label(tl!(
            "This course cannot be previewed because it has validation errors:"
        ));
        ui.add_space(8.0);
        ScrollArea::vertical().show(ui, |ui| {
            for err in &self.errors {
                ui.colored_label(p.danger, format!("{}: {}", err.path, err.message));
            }
        });
    }

    /// Display the preview window and advance real-time simulation.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        open: &mut bool,
        mut media: Option<(
            &mut coursecraft_render::MediaCache,
            &dyn coursecraft_render::MediaSource,
        )>,
    ) {
        if !*open {
            self.media.stop_all();
            self.last_frame_time = None;
            self.ticker.reset();
            self.sync_viewport_fullscreen(ctx, self.fullscreen, false);
            return;
        }

        let prev_fullscreen = self.fullscreen;
        if std::mem::take(&mut self.start_full_screen) {
            self.fullscreen = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.last_ctx = Some(ctx.clone());
        }

        let (now, stable_dt) = ctx.input(|i| (i.time, i.stable_dt));
        let dt = match self.last_frame_time {
            Some(prev) if (now - prev).is_finite() && now > prev => (now - prev) as f32,
            _ => stable_dt,
        };
        self.last_frame_time = Some(now);

        let mut should_show_errors = false;
        let mut close_requested = false;
        let mut boundary_hit = false;
        let mut current_state = self.state.take();
        let mut frame_effects = Vec::new();
        let mut post_paint_dispatched = false;
        let drawer_was_open = self.frame.drawer_open();
        let answer_was_held = self.view.holds_answer();
        let mut dialog_was_open = false;
        let text_edit_was_focused = self.had_text_focus || ctx.egui_wants_keyboard_input();
        let screen_rect = ctx.content_rect();
        let top_reserve = crate::tutorials::preview_top_reserve(ctx);
        let bounds = preview_bounds_with_top(screen_rect, top_reserve);
        let (min_size, max_size) = preview_size_limits(bounds);

        if self.non_fullscreen_rect.is_none() {
            let initial = self.remembered_size.map_or_else(
                || {
                    egui::vec2(
                        coursecraft_course::safe_clamp(
                            PREVIEW_DEFAULT_WIDTH,
                            min_size.x,
                            max_size.x,
                        ),
                        coursecraft_course::safe_clamp(
                            PREVIEW_DEFAULT_HEIGHT,
                            min_size.y,
                            max_size.y,
                        ),
                    )
                },
                |sz| clamp_preview_size(sz, min_size, max_size),
            );
            let rect = Rect::from_center_size(bounds.center(), initial);
            self.non_fullscreen_rect = Some(rect);
            if top_reserve <= 0.0 {
                self.remembered_size = Some(rect.size());
            }
        } else if let Some(rect) = self.non_fullscreen_rect {
            let clamped = clamp_preview_rect(rect, bounds, min_size, max_size);
            self.non_fullscreen_rect = Some(clamped);
            if top_reserve <= 0.0 {
                self.remembered_size = Some(clamped.size());
            }
        }

        let toggle_fullscreen_key = self.has_focus
            && !text_edit_was_focused
            && ctx.input(|i| {
                i.key_pressed(egui::Key::F11)
                    || (i.key_pressed(egui::Key::F)
                        && i.modifiers.ctrl
                        && i.modifiers.mac_cmd
                        && !i.modifiers.alt
                        && !i.modifiers.shift)
            });
        if toggle_fullscreen_key {
            self.fullscreen = !self.fullscreen;
        }

        let target_rect = if self.fullscreen {
            screen_rect
        } else {
            self.non_fullscreen_rect.unwrap_or(bounds)
        };

        let popup_was_open = egui::Popup::is_any_open(ctx);
        let modal_area = egui::Area::new(Id::unique("preview_window"))
            .kind(egui::UiKind::Modal)
            .order(egui::Order::Foreground)
            .sense(egui::Sense::hover())
            .fixed_pos(screen_rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                let mut backdrop_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(screen_rect)
                        .sense(egui::Sense::click_and_drag())
                        .id_salt("preview_backdrop"),
                );
                backdrop_ui.set_min_size(screen_rect.size());
                ui.painter().rect_filled(
                    screen_rect,
                    egui::CornerRadius::ZERO,
                    PREVIEW_BACKDROP_COLOR,
                );
                let backdrop_response = backdrop_ui.response();
                if backdrop_response.has_focus() {
                    ui.memory_mut(|m| m.surrender_focus(backdrop_response.id));
                }

                let mut window_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(target_rect)
                        .sense(egui::Sense::click_and_drag())
                        .id_salt("preview_window_frame"),
                );
                let mut frame = if self.fullscreen {
                    egui::Frame::central_panel(window_ui.style())
                        .inner_margin(egui::Margin::same(PREVIEW_FRAME_PAD))
                } else {
                    egui::Frame::window(window_ui.style())
                        .inner_margin(egui::Margin::same(PREVIEW_FRAME_PAD))
                };
                if self.fullscreen {
                    frame = frame.corner_radius(egui::CornerRadius::ZERO);
                }
                let margin_sum = frame.total_margin().sum();
                let inner_size = egui::vec2(
                    (target_rect.width() - margin_sum.x).max(1.0),
                    (target_rect.height() - margin_sum.y).max(1.0),
                );
                let frame_response = frame
                    .show(&mut window_ui, |ui| {
                        ui.set_min_size(inner_size);
                        ui.set_max_size(inner_size);
                        ui.allocate_ui_with_layout(
                            inner_size,
                            Layout::top_down(Align::Min),
                            |ui| {
                                if !self.errors.is_empty() {
                                    ui.horizontal(|ui| {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if crate::widgets::icon_button(
                                                    ui,
                                                    coursecraft_render::Icon::X,
                                                    crate::tl!("Close preview"),
                                                )
                                                .clicked()
                                                {
                                                    close_requested = true;
                                                }
                                            },
                                        );
                                    });
                                    ui.separator();
                                    self.show_errors(ui);
                                    self.state = current_state.take();
                                    return;
                                }

                                let Some(state) = current_state.take() else {
                                    self.show_errors(ui);
                                    return;
                                };

                                let course = &self.course;
                                let view = &mut self.view;
                                let frame = &mut self.frame;
                                let ticker = &mut self.ticker;
                                let media_driver = &mut self.media;
                                let log = &mut self.log;
                                let show_log = &mut self.show_log;
                                let show_variables = &mut self.show_variables;
                                let show_why = &mut self.show_why;
                                let why_entries = &mut self.why_entries;
                                let pending_trigger_link = &mut self.pending_trigger_link;
                                let show_lms = &mut self.show_lms;
                                let lms_standard = &mut self.lms_standard;
                                let lms_session = &mut self.lms_session;
                                let lms_elapsed_ms = &mut self.lms_elapsed_ms;
                                let lms_show_raw = &mut self.lms_show_raw;
                                let lms_last_resume = &mut self.lms_last_resume;
                                let fullscreen = &mut self.fullscreen;
                                let referenced_vars = &self.referenced_vars;
                                let last_var_values = &mut self.last_var_values;
                                let var_changed_at = &mut self.var_changed_at;
                                let ended = &mut self.ended;
                                let partial_count = self.preview_subset.as_ref().map(Vec::len);
                                let device = &mut self.device;
                                let device_changed = &mut self.device_changed;
                                let pending_edit_slide = &mut self.pending_edit_slide;
                                let settings = &mut self.settings;
                                let settings_changed = &mut self.settings_changed;
                                let settings_before = *settings;

                                let mut player = match resume_with_plan(
                                    course,
                                    state,
                                    self.play_plan.as_ref(),
                                ) {
                                    Ok(p) => p,
                                    Err(issues) => {
                                        self.errors = issues;
                                        should_show_errors = true;
                                        return;
                                    }
                                };

                                // Advance clock ticker. The time away first: a quiz this
                                // tick opens must not pay for it.
                                let away = Ticker::time_away(f64::from(dt));
                                for tick in away.into_iter().chain(ticker.advance(dt)) {
                                    if *show_lms && let Input::Tick { ms } = &tick {
                                        *lms_elapsed_ms =
                                            lms_elapsed_ms.saturating_add(u64::from(*ms));
                                    }
                                    let effects = handle_player_input(
                                        &mut player,
                                        &tick,
                                        (*show_why).then_some((course, why_entries)),
                                    );
                                    record_effects(&effects, log, ended, Some(ctx));
                                    frame_effects.extend(effects);
                                    if player.take_preview_boundary() {
                                        boundary_hit = true;
                                    }
                                }

                                // Keyboard shortcut: F2 toggles effect log
                                if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
                                    *show_log = !*show_log;
                                }
                                // Keyboard shortcut: F3 toggles live variables
                                if ctx.input(|i| i.key_pressed(egui::Key::F3)) {
                                    *show_variables = !*show_variables;
                                }
                                // Keyboard shortcut: F4 toggles "Why?" panel
                                if ctx.input(|i| {
                                    i.modifiers.is_none() && i.key_pressed(egui::Key::F4)
                                }) {
                                    *show_why = !*show_why;
                                }
                                // Keyboard shortcut: F6 toggles "LMS" test panel
                                if ctx.input(|i| {
                                    i.modifiers.is_none() && i.key_pressed(egui::Key::F6)
                                }) {
                                    *show_lms = !*show_lms;
                                }

                                // Top controls bar
                                let mut do_restart = false;
                                let mut replay_scope: Option<ReplayScope> = None;
                                let current_slide_id = player.current_slide().map(|s| s.id.clone());
                                let narrow_bar = ui.available_width() < 660.0;
                                let mut show_panel_toggles = |ui: &mut egui::Ui| {
                                    if crate::widgets::icon_toggle(
                                        ui,
                                        coursecraft_render::Icon::Notepad,
                                        *show_log,
                                        crate::tl!("Effect log (F2)"),
                                    )
                                    .clicked()
                                    {
                                        *show_log = !*show_log;
                                    }
                                    if crate::widgets::icon_toggle(
                                        ui,
                                        coursecraft_render::Icon::BracketsCurly,
                                        *show_variables,
                                        crate::tl!("Variables (F3)"),
                                    )
                                    .clicked()
                                    {
                                        *show_variables = !*show_variables;
                                    }
                                    if crate::widgets::icon_toggle(
                                        ui,
                                        coursecraft_render::Icon::Question,
                                        *show_why,
                                        crate::tl!("Why? (F4)"),
                                    )
                                    .clicked()
                                    {
                                        *show_why = !*show_why;
                                    }
                                    if crate::widgets::icon_toggle(
                                        ui,
                                        coursecraft_render::Icon::GraduationCap,
                                        *show_lms,
                                        crate::tl!("LMS (F6)"),
                                    )
                                    .clicked()
                                    {
                                        *show_lms = !*show_lms;
                                    }
                                    if let Some(count) = partial_count {
                                        let label = partial_label(count);
                                        ui.add_space(6.0);
                                        // Shortened before it reaches the buttons at the end of the row.
                                        let room = ui.available_width() - PREVIEW_ROW_END_WIDTH;
                                        if room > 24.0 {
                                            ui.scope(|ui| {
                                                ui.set_max_width(room);
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(label).small().color(
                                                            coursecraft_render::palette(ui.ctx())
                                                                .text_secondary,
                                                        ),
                                                    )
                                                    .truncate(),
                                                );
                                            });
                                        }
                                    }
                                };
                                ui.horizontal(|ui| {
                                    if crate::widgets::icon_button(
                                        ui,
                                        coursecraft_render::Icon::ArrowClockwise,
                                        crate::tl!("Restart preview"),
                                    )
                                    .clicked()
                                    {
                                        do_restart = true;
                                    }
                                    let replay_menu_btn =
                                        ui.button((crate::tl!("Replay"), crate::glyphs::caret()));
                                    egui::Popup::menu(&replay_menu_btn).show(|ui| {
                                        if ui.button(crate::tl!("Replay Slide")).clicked() {
                                            replay_scope = Some(ReplayScope::Slide);
                                            ui.close();
                                        }
                                        if ui.button(crate::tl!("Replay Scene")).clicked() {
                                            replay_scope = Some(ReplayScope::Scene);
                                            ui.close();
                                        }
                                        if ui.button(crate::tl!("Replay Course")).clicked() {
                                            replay_scope = Some(ReplayScope::Course);
                                            ui.close();
                                        }
                                    });
                                    ui.separator();
                                    let prev_device = *device;
                                    egui::ComboBox::from_id_salt("preview_device")
                                        .selected_text(crate::tl!(device.label()))
                                        .show_ui(ui, |ui| {
                                            if ui
                                                .selectable_label(
                                                    *device == PreviewDevice::Desktop,
                                                    crate::tl!("Desktop"),
                                                )
                                                .clicked()
                                            {
                                                *device = PreviewDevice::Desktop;
                                            }
                                            let is_tablet = matches!(
                                                *device,
                                                PreviewDevice::TabletLandscape
                                                    | PreviewDevice::TabletPortrait
                                            );
                                            if ui
                                                .selectable_label(is_tablet, crate::tl!("Tablet"))
                                                .clicked()
                                                && !is_tablet
                                            {
                                                *device = PreviewDevice::TabletLandscape;
                                            }
                                            let is_phone = matches!(
                                                *device,
                                                PreviewDevice::PhoneLandscape
                                                    | PreviewDevice::PhonePortrait
                                            );
                                            if ui
                                                .selectable_label(is_phone, crate::tl!("Phone"))
                                                .clicked()
                                                && !is_phone
                                            {
                                                *device = PreviewDevice::PhoneLandscape;
                                            }
                                        });
                                    let rotatable = device.is_rotatable();
                                    if crate::widgets::icon_button_enabled_reason(
                                        ui,
                                        coursecraft_render::Icon::ArrowsDownUp,
                                        rotatable,
                                        crate::tl!("Rotate device"),
                                        crate::tl!("Only available for Tablet or Phone"),
                                    )
                                    .clicked()
                                    {
                                        *device = device.rotated();
                                    }
                                    if *device != prev_device {
                                        *device_changed = true;
                                    }
                                    if ui
                                        .add_enabled(
                                            current_slide_id.is_some(),
                                            egui::Button::new(crate::tl!("Edit Slide")),
                                        )
                                        .on_hover_text(crate::tl!(
                                            "Edit the current slide in the editor"
                                        ))
                                        .on_disabled_hover_text(crate::tl!(
                                            "No active slide to edit"
                                        ))
                                        .clicked()
                                    {
                                        *pending_edit_slide = current_slide_id.clone();
                                        close_requested = true;
                                    }
                                    if !narrow_bar {
                                        ui.separator();
                                        show_panel_toggles(ui);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if crate::widgets::icon_button(
                                            ui,
                                            coursecraft_render::Icon::X,
                                            crate::tl!("Close preview"),
                                        )
                                        .clicked()
                                        {
                                            close_requested = true;
                                        }
                                        let (fs_icon, fs_tip) = if *fullscreen {
                                            (
                                                coursecraft_render::Icon::CornersIn,
                                                crate::tl!("Exit full screen (F11)"),
                                            )
                                        } else {
                                            (
                                                coursecraft_render::Icon::CornersOut,
                                                crate::tl!("Full screen (F11)"),
                                            )
                                        };
                                        if crate::widgets::icon_toggle(
                                            ui,
                                            fs_icon,
                                            *fullscreen,
                                            fs_tip,
                                        )
                                        .clicked()
                                        {
                                            *fullscreen = !*fullscreen;
                                        }
                                        let gear = crate::widgets::icon_button(
                                            ui,
                                            coursecraft_render::Icon::Gear,
                                            crate::tl!("Preview settings"),
                                        );
                                        egui::Popup::menu(&gear)
                                            .close_behavior(
                                                egui::PopupCloseBehavior::CloseOnClickOutside,
                                            )
                                            .show(|ui| {
                                                crate::preview_settings::show_menu(ui, settings);
                                            });
                                    });
                                });
                                if narrow_bar {
                                    ui.horizontal(|ui| {
                                        show_panel_toggles(ui);
                                    });
                                }
                                ui.separator();

                                settings.remember(crate::PreviewPanels {
                                    log: *show_log,
                                    variables: *show_variables,
                                    why: *show_why,
                                    lms: *show_lms,
                                });
                                if *settings != settings_before {
                                    *settings_changed = true;
                                    // The course may show no volume button to undo it with.
                                    if settings_before.muted
                                        && !settings.muted
                                        && frame.volume() <= 0.0
                                    {
                                        frame.set_volume(1.0);
                                        media_driver.set_volume(1.0);
                                    }
                                }

                                if do_restart {
                                    drop(player);
                                    self.restart();
                                    return;
                                }
                                if let Some(scope) = replay_scope {
                                    drop(player);
                                    self.restart_scope(scope);
                                    return;
                                }

                                if !*show_lms {
                                    *lms_session = None;
                                    *lms_last_resume = None;
                                    *lms_elapsed_ms = 0;
                                } else if lms_session.is_none() {
                                    *lms_session = Some(start_lms_session(
                                        *lms_standard,
                                        course,
                                        &player,
                                        *lms_elapsed_ms,
                                    ));
                                }

                                let is_log_visible = *show_log;
                                let is_vars_visible = *show_variables;
                                let is_why_visible = *show_why;
                                let is_lms_visible = *show_lms;
                                let avail = ui.available_size();
                                let (slide_width, side_width) = if is_log_visible
                                    || is_vars_visible
                                    || is_why_visible
                                    || is_lms_visible
                                {
                                    let max_side = (avail.x - LOG_GAP - 80.0).max(0.0);
                                    let min_side = 240.0_f32.min(max_side);
                                    let sw = coursecraft_course::safe_clamp(
                                        avail.x * 0.35,
                                        min_side,
                                        400.0_f32.min(max_side),
                                    );
                                    ((avail.x - sw - LOG_GAP).max(1.0), Some(sw))
                                } else {
                                    (avail.x.max(1.0), None)
                                };

                                // The content must take exactly `avail`: any extra pixel (item spacing between
                                // the slide and the log, the separator, row padding) makes the window
                                // auto-grow a little on every frame. Zero the spacing and lay the gaps out
                                // explicitly so the sums are exact.
                                let mut resumed_override = None;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                    // Left area: the shared player frame (slide, strip, rule, drawer)
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(slide_width, avail.y),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                            frame.ended = *ended;
                                            frame.can_speed = media_driver.supports_rate();
                                            frame.can_fullscreen = true;
                                            frame.fullscreen = *fullscreen;
                                            // The learner's caption choice reaches the DOM caption box.
                                            media_driver.set_caption_prefs(frame.caption_prefs());
                                            let caption = media_driver.caption_frame(
                                                &player,
                                                media.as_ref().map(|(_, source)| *source),
                                                view,
                                            );
                                            media_driver.present_captions(
                                                caption.as_ref(),
                                                frame.captions_on,
                                            );
                                            frame.set_caption_frame(if frame.captions_on {
                                                caption
                                            } else {
                                                None
                                            });
                                            let combined_holder;
                                            let media_arg = match media.as_mut() {
                                                Some((c, s)) => {
                                                    combined_holder =
                                                        media_driver.as_media_source(*s);
                                                    Some((
                                                        &mut **c,
                                                        &combined_holder as &dyn MediaSource,
                                                    ))
                                                }
                                                None => None,
                                            };
                                            frame.layout_size = device.logical_size();
                                            dialog_was_open = player.dialog_layer_open();
                                            let out: FrameOutput =
                                                if *device == PreviewDevice::Desktop {
                                                    frame.show(ui, &player, view, media_arg)
                                                } else {
                                                    let avail_rect = ui.available_rect_before_wrap();
                                                    let (frame_rect, _scale) =
                                                        fit_device_frame(*device, avail_rect);
                                                    let p = coursecraft_render::palette(ui.ctx());
                                                    ui.painter().rect_filled(
                                                        avail_rect,
                                                        egui::CornerRadius::ZERO,
                                                        p.canvas,
                                                    );
                                                    ui.painter().rect_stroke(
                                                        frame_rect.expand(2.0),
                                                        egui::CornerRadius::same(8),
                                                        egui::Stroke::new(2.0, p.border),
                                                        egui::StrokeKind::Outside,
                                                    );
                                                    let mut child_ui = ui.new_child(
                                                        egui::UiBuilder::new()
                                                            .max_rect(frame_rect)
                                                            .layout(Layout::top_down(Align::Min)),
                                                    );
                                                    child_ui.spacing_mut().item_spacing =
                                                        egui::Vec2::ZERO;
                                                    frame.show(
                                                        &mut child_ui,
                                                        &player,
                                                        view,
                                                        media_arg,
                                                    )
                                                };
                                            if out.fullscreen_toggle {
                                                *fullscreen = !*fullscreen;
                                            }
                                            crate::content_region::mark_content_region(
                                                ctx,
                                                ui.layer_id(),
                                                out.slide_rect,
                                            );
                                            if let Some(volume) = out.volume {
                                                media_driver.set_volume(volume);
                                            }
                                            if !out.inputs.is_empty() {
                                                post_paint_dispatched = true;
                                            }
                                            for input in out.inputs {
                                                let effects = handle_player_input(
                                                    &mut player,
                                                    &input,
                                                    (*show_why).then_some((course, why_entries)),
                                                );
                                                if matches!(input, Input::SetSpeed { .. }) {
                                                    media_driver.set_rate(player.speed());
                                                }
                                                record_effects(&effects, log, ended, Some(ctx));
                                                frame_effects.extend(effects);
                                                if player.take_preview_boundary() {
                                                    boundary_hit = true;
                                                }
                                            }
                                        },
                                    );

                                    let now = ctx.input(|i| i.time);
                                    for var in &course.variables {
                                        let current =
                                            player.variable(&var.name).unwrap_or(&var.value);
                                        match last_var_values.get(&var.name) {
                                            Some(prev) if prev != current => {
                                                last_var_values
                                                    .insert(var.name.clone(), current.clone());
                                                var_changed_at.insert(var.name.clone(), now);
                                            }
                                            None => {
                                                last_var_values
                                                    .insert(var.name.clone(), current.clone());
                                            }
                                            _ => {}
                                        }
                                    }

                                    if *show_lms
                                        && !frame_effects.is_empty()
                                        && let Some(session) = lms_session.as_mut()
                                    {
                                        session.on_effects(
                                            course,
                                            &player,
                                            &frame_effects,
                                            *lms_elapsed_ms,
                                        );
                                    }

                                    // Right area: Why?, LMS, Live variables, and/or Effect log
                                    if let Some(sw) = side_width {
                                        let gap = ui.allocate_space(egui::vec2(LOG_GAP, avail.y)).1;
                                        ui.painter().vline(
                                            gap.center().x,
                                            gap.y_range(),
                                            ui.visuals().widgets.noninteractive.bg_stroke,
                                        );
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(sw, avail.y),
                                            Layout::top_down(Align::Min),
                                            |ui| {
                                                #[derive(Clone, Copy)]
                                                enum SidePanelKind {
                                                    Why,
                                                    Lms,
                                                    Variables,
                                                    Log,
                                                }
                                                let mut open_panels = Vec::new();
                                                if is_why_visible {
                                                    open_panels.push(SidePanelKind::Why);
                                                }
                                                if is_lms_visible {
                                                    open_panels.push(SidePanelKind::Lms);
                                                }
                                                if is_vars_visible {
                                                    open_panels.push(SidePanelKind::Variables);
                                                }
                                                if is_log_visible {
                                                    open_panels.push(SidePanelKind::Log);
                                                }
                                                let count = open_panels.len();
                                                let total_gap =
                                                    LOG_GAP * count.saturating_sub(1) as f32;
                                                let each_h = if count > 0 {
                                                    ((avail.y - total_gap) / count as f32).max(1.0)
                                                } else {
                                                    avail.y.max(1.0)
                                                };
                                                let mut clear_why = false;
                                                let mut clicked_link = None;
                                                let mut lms_output = LmsPanelOutput::default();
                                                for (idx, kind) in open_panels.iter().enumerate() {
                                                    if idx > 0 {
                                                        let hgap = ui
                                                            .allocate_space(egui::vec2(sw, LOG_GAP))
                                                            .1;
                                                        ui.painter().hline(
                                                            hgap.x_range(),
                                                            hgap.center().y,
                                                            ui.visuals()
                                                                .widgets
                                                                .noninteractive
                                                                .bg_stroke,
                                                        );
                                                    }
                                                    let h = if idx + 1 == count {
                                                        (avail.y - total_gap - each_h * idx as f32)
                                                            .max(1.0)
                                                    } else {
                                                        each_h
                                                    };
                                                    ui.allocate_ui_with_layout(
                                                        egui::vec2(sw, h),
                                                        Layout::top_down(Align::Min),
                                                        |ui| {
                                                            ui.set_max_height(h);
                                                            match kind {
                                                                SidePanelKind::Why => {
                                                                    show_why_panel(
                                                                        ui,
                                                                        why_entries,
                                                                        &mut clear_why,
                                                                        &mut clicked_link,
                                                                    );
                                                                }
                                                                SidePanelKind::Lms => {
                                                                    if let Some(session) =
                                                                        lms_session.as_ref()
                                                                    {
                                                                        let snapshot = session
                                                                            .snapshot(course);
                                                                        lms_output = show_lms_panel(
                                                                            ui,
                                                                            course,
                                                                            &snapshot,
                                                                            session
                                                                                .peak_suspend_len(),
                                                                            lms_show_raw,
                                                                            lms_last_resume
                                                                                .as_ref(),
                                                                        );
                                                                    }
                                                                }
                                                                SidePanelKind::Variables => {
                                                                    show_variables_panel(
                                                                        ui,
                                                                        course,
                                                                        &player,
                                                                        referenced_vars,
                                                                        var_changed_at,
                                                                        now,
                                                                    );
                                                                }
                                                                SidePanelKind::Log => {
                                                                    ui.label(
                                                                        egui::RichText::new(
                                                                            tl!("Effect log"),
                                                                        )
                                                                        .strong(),
                                                                    );
                                                                    ScrollArea::vertical()
                                                                        .id_salt(
                                                                            "preview_log_scroll",
                                                                        )
                                                                        .min_scrolled_height(0.0)
                                                                        .max_height(
                                                                            ui.available_height()
                                                                                .max(0.0),
                                                                        )
                                                                        .auto_shrink([false, false])
                                                                        .stick_to_bottom(true)
                                                                        .show(ui, |ui| {
                                                                            if log.is_empty() {
                                                                                let muted = coursecraft_render::palette(ui.ctx()).text_secondary;
                                                                                ui.label(
                                                                                    egui::RichText::new(
                                                                                        crate::tl!("No effects recorded yet."),
                                                                                    )
                                                                                    .color(muted),
                                                                                );
                                                                            } else {
                                                                                for line in &*log {
                                                                                    ui.monospace(line);
                                                                                }
                                                                            }
                                                                        });
                                                                }
                                                            }
                                                        },
                                                    );
                                                }
                                                if clear_why {
                                                    why_entries.clear();
                                                }
                                                if let Some(link) = clicked_link {
                                                    *pending_trigger_link = Some(link);
                                                }
                                                if let Some(next_std) = lms_output.change_standard {
                                                    *lms_standard = next_std;
                                                    *lms_last_resume = None;
                                                    *lms_elapsed_ms = 0;
                                                    *lms_session = Some(start_lms_session(
                                                        next_std, course, &player, 0,
                                                    ));
                                                }
                                                if lms_output.close_and_reopen
                                                    && let Some(session) = lms_session.as_mut()
                                                {
                                                    match session.close_and_reopen(
                                                        course,
                                                        &player,
                                                        *lms_elapsed_ms,
                                                    ) {
                                                        Ok((resumed_state, check)) => {
                                                            *lms_last_resume = Some(check);
                                                            *lms_elapsed_ms = 0;
                                                            *ended = false;
                                                            media_driver.stop_all();
                                                            ticker.reset();
                                                            frame_effects.clear();
                                                            *view = SlideView::new();
                                                            frame.restart();
                                                            resumed_override = Some(resumed_state);
                                                        }
                                                        Err(detail) => {
                                                            *lms_last_resume =
                                                                Some(ResumeCheckResult {
                                                                    ok: false,
                                                                    expected_slide: player
                                                                        .current_slide()
                                                                        .map(|s| s.id.clone())
                                                                        .unwrap_or_default(),
                                                                    restored_slide: String::new(),
                                                                    variables_match: false,
                                                                    answers_match: false,
                                                                    detail,
                                                                });
                                                        }
                                                    }
                                                }
                                            },
                                        );
                                    }
                                });

                                if let Some(resumed_state) = resumed_override {
                                    drop(player);
                                    match Player::resume(course, resumed_state.clone()) {
                                        Ok(mut resumed_player) => {
                                            if !resumed_player.state().started {
                                                let effects = handle_player_input(
                                                    &mut resumed_player,
                                                    &Input::Start,
                                                    (*show_why).then_some((course, why_entries)),
                                                );
                                                record_effects(&effects, log, ended, Some(ctx));
                                                if *show_lms
                                                    && !effects.is_empty()
                                                    && let Some(session) = lms_session.as_mut()
                                                {
                                                    session.on_effects(
                                                        course,
                                                        &resumed_player,
                                                        &effects,
                                                        *lms_elapsed_ms,
                                                    );
                                                }
                                                frame_effects.extend(effects);
                                            }
                                            self.play_plan = Some(resumed_player.play_plan());
                                            self.current_slide_id = resumed_player
                                                .current_slide()
                                                .map(|s| s.id.clone());
                                            self.state = Some(resumed_player.into_state());
                                        }
                                        Err(_) => {
                                            self.play_plan = None;
                                            self.current_slide_id = None;
                                            self.state = Some(resumed_state);
                                        }
                                    }
                                } else {
                                    self.current_slide_id =
                                        player.current_slide().map(|s| s.id.clone());
                                    self.state = Some(player.into_state());
                                }
                            },
                        );
                    })
                    .response;
                if window_ui.response().has_focus() {
                    ui.memory_mut(|m| m.surrender_focus(window_ui.response().id));
                }

                let resized_rect = if !self.fullscreen {
                    self.non_fullscreen_rect.map(|prev_rect| {
                        handle_resize_grips(ui, prev_rect, bounds, min_size, max_size)
                    })
                } else {
                    None
                };

                (backdrop_response, frame_response.rect, resized_rect)
            });

        ctx.memory_mut(|mem| mem.set_modal_layer(modal_area.response.layer_id));
        let (backdrop_response, rect, resized_rect) = modal_area.inner;
        if boundary_hit {
            self.end_of_preview_popup = true;
        }
        let mut popup_replay = false;
        let mut popup_close_preview = false;
        if self.end_of_preview_popup {
            let popup_area = egui::Area::new(Id::unique("preview_end_popup"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .constrain_to(target_rect)
                .interactable(true)
                .show(ctx, |ui| {
                    let p = coursecraft_render::palette(ui.ctx());
                    egui::Frame::window(ui.style())
                        .inner_margin(egui::Margin::same(16))
                        .show(ui, |ui| {
                            ui.set_min_width(300.0);
                            ui.set_max_width(360.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(tl!("This is the end of the preview"))
                                        .strong(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if crate::widgets::icon_button(
                                        ui,
                                        coursecraft_render::Icon::X,
                                        tl!("Close popup"),
                                    )
                                    .clicked()
                                    {
                                        self.end_of_preview_popup = false;
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            let preview_slides = self
                                .preview_subset
                                .as_ref()
                                .map_or_else(|| self.course.slides().count(), Vec::len);
                            ui.label(
                                egui::RichText::new(partial_label(preview_slides))
                                    .small()
                                    .color(p.text_secondary),
                            );
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .button(crate::i18n::trn_count(
                                        preview_slides,
                                        "Replay slide",
                                        "Replay slides",
                                    ))
                                    .clicked()
                                {
                                    popup_replay = true;
                                }
                                if ui.button(tl!("Close preview")).clicked() {
                                    popup_close_preview = true;
                                }
                            });
                        });
                });
            ctx.move_to_top(popup_area.response.layer_id);
        }
        if popup_replay {
            self.restart();
        } else if popup_close_preview {
            close_requested = true;
        }
        if let (Some(prev_rect), Some(resized)) = (self.non_fullscreen_rect, resized_rect)
            && resized != prev_rect
        {
            self.non_fullscreen_rect = Some(resized);
            self.remembered_size = Some(resized.size());
        }
        let (pressed, pos) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.interact_pos()));
        let inside = pos.is_some_and(|p| rect.contains(p));
        self.has_focus = next_preview_focus(self.has_focus, pressed, inside);
        self.had_text_focus = ctx.egui_wants_keyboard_input();
        self.window_rect = Some(rect);

        // Escape dismisses open popups (e.g. matching dropdowns) first, then the end-of-preview
        // popup, then leaves full screen, then closes the preview (unless the player drawer or a
        // focused text input used it first). Clicking the dimmed backdrop outside the window
        // closes it only when not full screen and no popup was open.
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let backdrop_clicked = !self.fullscreen
            && !popup_was_open
            && backdrop_response.clicked_by(egui::PointerButton::Primary)
            && pos.is_some_and(|p| !rect.contains(p));
        if close_requested || backdrop_clicked {
            *open = false;
        } else if escape
            && !drawer_was_open
            && !dialog_was_open
            && !answer_was_held
            && !popup_was_open
            && !egui::Popup::is_any_open(ctx)
        {
            if self.end_of_preview_popup {
                self.end_of_preview_popup = false;
            } else if !text_edit_was_focused {
                if self.fullscreen {
                    self.fullscreen = false;
                } else {
                    *open = false;
                }
            }
        }

        self.sync_viewport_fullscreen(ctx, prev_fullscreen, *open);

        let media_source = media.as_ref().map(|(_, s)| *s);
        let media_cache = media.as_ref().map(|(c, _)| &**c);
        self.finish_frame_media_and_schedule(
            ctx,
            *open,
            dt,
            now,
            &frame_effects,
            post_paint_dispatched,
            media_source,
            media_cache,
            &mut should_show_errors,
        );
    }

    fn sync_viewport_fullscreen(&mut self, ctx: &egui::Context, prev_fullscreen: bool, open: bool) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (ctx, prev_fullscreen);
            if !open {
                self.fullscreen = false;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !open {
                self.fullscreen = false;
                if let Some(was_os_fs) = self.restore_window_fullscreen.take()
                    && !was_os_fs
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                }
                return;
            }
            if !prev_fullscreen && self.fullscreen {
                let was_os_fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                self.restore_window_fullscreen = Some(was_os_fs);
                if !was_os_fs {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                }
            } else if prev_fullscreen
                && !self.fullscreen
                && let Some(was_os_fs) = self.restore_window_fullscreen.take()
                && !was_os_fs
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_frame_media_and_schedule(
        &mut self,
        ctx: &egui::Context,
        open: bool,
        dt: f32,
        now: f64,
        frame_effects: &[Effect],
        post_paint_dispatched: bool,
        media_source: Option<&dyn MediaSource>,
        media_cache: Option<&coursecraft_render::MediaCache>,
        should_show_errors: &mut bool,
    ) {
        let mut media_outcome = FeedOutcome {
            dispatched: post_paint_dispatched,
            slide_entered: frame_effects
                .iter()
                .any(|effect| matches!(effect, Effect::SlideEntered { .. })),
        };
        let mut wake: Option<u32> = None;
        if !open {
            self.media.stop_all();
        } else if let Some(state) = self.state.take() {
            match resume_with_plan(&self.course, state, self.play_plan.as_ref()) {
                Ok(mut player) => {
                    match media_source {
                        Some(source) => {
                            queue_prints(frame_effects, &player, source, &mut self.requests);
                        }
                        None => {
                            queue_prints(frame_effects, &player, &NoMedia, &mut self.requests);
                        }
                    }
                    let mut media_lms_effects = Vec::new();
                    media_outcome.merge(dispatch_media_effects(
                        &mut self.media,
                        &mut player,
                        frame_effects,
                        media_source,
                        &mut self.log,
                        &mut self.ended,
                        Some(ctx),
                        self.show_why
                            .then_some((&self.course, &mut self.why_entries)),
                        self.show_lms.then_some(&mut media_lms_effects),
                    ));
                    media_outcome.merge(poll_media_events(
                        &mut self.media,
                        &mut player,
                        media_source,
                        &mut self.log,
                        &mut self.ended,
                        Some(ctx),
                        self.show_why
                            .then_some((&self.course, &mut self.why_entries)),
                        self.show_lms.then_some(&mut media_lms_effects),
                    ));
                    let dt_ms = if dt.is_finite() && dt > 0.0 {
                        (f64::from(dt.min(1.0)) * 1000.0)
                            .round()
                            .clamp(0.0, u64::MAX as f64) as u64
                    } else {
                        0
                    };
                    let mut reports =
                        media_cache.map_or_else(Vec::new, |cache| cache.lottie_ended(&player));
                    reports.extend(self.media.media_time_inputs(&player, dt_ms));
                    let mut queue = self.media.signals(reports).into();
                    media_outcome.merge(feed_inputs(
                        &mut self.media,
                        &mut player,
                        &mut queue,
                        media_source,
                        &mut self.log,
                        &mut self.ended,
                        Some(ctx),
                        self.show_why
                            .then_some((&self.course, &mut self.why_entries)),
                        self.show_lms.then_some(&mut media_lms_effects),
                    ));
                    if self.show_lms
                        && !media_lms_effects.is_empty()
                        && let Some(session) = self.lms_session.as_mut()
                    {
                        session.on_effects(
                            &self.course,
                            &player,
                            &media_lms_effects,
                            self.lms_elapsed_ms,
                        );
                    }
                    // A caption pick made in this frame reaches the DOM caption box now,
                    // not one repaint later.
                    self.media.set_caption_prefs(self.frame.caption_prefs());
                    self.media
                        .layout_videos_with_visibility(&player, &self.view, false);
                    if player.take_preview_boundary() {
                        self.end_of_preview_popup = true;
                    }
                    if !self.ended {
                        let opts = coursecraft_logic::WakeOptions {
                            video_painted_on_canvas: true,
                            captions_on: true,
                            lottie_handles_own_wake: media_cache.is_some(),
                        };
                        let min_opt = |a: Option<u32>, b: Option<u32>| match (a, b) {
                            (Some(x), Some(y)) => Some(x.min(y)),
                            (x, None) => x,
                            (None, y) => y,
                        };
                        let mut w = player.next_wake_ms_with(opts);
                        w = min_opt(
                            w,
                            self.media
                                .next_caption_wake_ms(&player, self.frame.captions_on),
                        );
                        if let Some(cache) = media_cache {
                            w = min_opt(w, cache.next_lottie_wake_ms(&player));
                        }
                        wake = w;
                    }
                    self.current_slide_id = player.current_slide().map(|s| s.id.clone());
                    self.state = Some(player.into_state());
                }
                Err(issues) => {
                    self.errors = issues;
                    *should_show_errors = true;
                }
            }
        }

        if media_outcome.slide_entered {
            self.ticker.reset();
        }

        if *should_show_errors {
            self.state = None;
            self.current_slide_id = None;
        }

        if open {
            self.var_changed_at
                .retain(|_, changed_at| (0.0..=1.5).contains(&(now - *changed_at)));
            if media_outcome.dispatched
                || self.view.transition_active()
                || self.media.pending_len() > 0
                || (self.show_variables && !self.var_changed_at.is_empty())
            {
                wake = Some(0);
            }
            match wake {
                Some(0) => ctx.request_repaint(),
                Some(ms) => ctx.request_repaint_after(std::time::Duration::from_millis(u64::from(
                    ms.clamp(1, 900),
                ))),
                None => {
                    self.last_frame_time = None;
                    self.ticker.reset();
                }
            }
        } else {
            self.last_frame_time = None;
            self.ticker.reset();
        }
    }
}

fn preview_bounds_with_top(screen_rect: Rect, top_reserve: f32) -> Rect {
    let shrunk = screen_rect.shrink(PREVIEW_MARGIN);
    let mut bounds = if shrunk.is_positive() {
        shrunk
    } else {
        screen_rect
    };
    if top_reserve > 0.0 {
        let min_y = (screen_rect.min.y + top_reserve)
            .min((bounds.max.y - PREVIEW_MIN_HEIGHT).max(bounds.min.y));
        bounds.min.y = bounds.min.y.max(min_y);
    }
    bounds
}

fn preview_size_limits(bounds: Rect) -> (egui::Vec2, egui::Vec2) {
    let max_size = egui::vec2(bounds.width().max(1.0), bounds.height().max(1.0));
    let min_size = egui::vec2(
        PREVIEW_MIN_WIDTH.min(max_size.x),
        PREVIEW_MIN_HEIGHT.min(max_size.y),
    );
    (min_size, max_size)
}

fn clamp_preview_size(size: egui::Vec2, min_size: egui::Vec2, max_size: egui::Vec2) -> egui::Vec2 {
    egui::vec2(
        coursecraft_course::safe_clamp(size.x, min_size.x, max_size.x),
        coursecraft_course::safe_clamp(size.y, min_size.y, max_size.y),
    )
}

fn clamp_preview_rect(
    rect: Rect,
    bounds: Rect,
    min_size: egui::Vec2,
    max_size: egui::Vec2,
) -> Rect {
    let size = clamp_preview_size(rect.size(), min_size, max_size);
    let max_left = (bounds.max.x - size.x).max(bounds.min.x);
    let max_top = (bounds.max.y - size.y).max(bounds.min.y);
    let min_x = coursecraft_course::safe_clamp(rect.min.x, bounds.min.x, max_left);
    let min_y = coursecraft_course::safe_clamp(rect.min.y, bounds.min.y, max_top);
    Rect::from_min_size(egui::pos2(min_x, min_y), size)
}

#[derive(Clone, Copy)]
enum ResizeEdge {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Top,
    Bottom,
    Left,
    Right,
}

impl ResizeEdge {
    const ALL: [Self; 8] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
        Self::Top,
        Self::Bottom,
        Self::Left,
        Self::Right,
    ];

    fn id_suffix(self) -> &'static str {
        match self {
            Self::TopLeft => "tl",
            Self::TopRight => "tr",
            Self::BottomLeft => "bl",
            Self::BottomRight => "br",
            Self::Top => "t",
            Self::Bottom => "b",
            Self::Left => "l",
            Self::Right => "r",
        }
    }

    fn cursor(self) -> egui::CursorIcon {
        match self {
            Self::TopLeft | Self::BottomRight => egui::CursorIcon::ResizeNwSe,
            Self::TopRight | Self::BottomLeft => egui::CursorIcon::ResizeNeSw,
            Self::Top | Self::Bottom => egui::CursorIcon::ResizeVertical,
            Self::Left | Self::Right => egui::CursorIcon::ResizeHorizontal,
        }
    }

    fn grip_rect(self, r: Rect) -> Rect {
        match self {
            Self::TopLeft => Rect::from_min_max(
                egui::pos2(r.min.x - RESIZE_GRIP_OUT, r.min.y - RESIZE_GRIP_OUT),
                egui::pos2(r.min.x + RESIZE_CORNER_IN, r.min.y + RESIZE_CORNER_IN),
            ),
            Self::TopRight => Rect::from_min_max(
                egui::pos2(r.max.x - RESIZE_CORNER_IN, r.min.y - RESIZE_GRIP_OUT),
                egui::pos2(r.max.x + RESIZE_GRIP_OUT, r.min.y + RESIZE_CORNER_IN),
            ),
            Self::BottomLeft => Rect::from_min_max(
                egui::pos2(r.min.x - RESIZE_GRIP_OUT, r.max.y - RESIZE_CORNER_IN),
                egui::pos2(r.min.x + RESIZE_CORNER_IN, r.max.y + RESIZE_GRIP_OUT),
            ),
            Self::BottomRight => Rect::from_min_max(
                egui::pos2(r.max.x - RESIZE_CORNER_IN, r.max.y - RESIZE_CORNER_IN),
                egui::pos2(r.max.x + RESIZE_GRIP_OUT, r.max.y + RESIZE_GRIP_OUT),
            ),
            Self::Top => Rect::from_min_max(
                egui::pos2(r.min.x + RESIZE_CORNER_IN, r.min.y - RESIZE_GRIP_OUT),
                egui::pos2(r.max.x - RESIZE_CORNER_IN, r.min.y + RESIZE_GRIP_IN),
            ),
            Self::Bottom => Rect::from_min_max(
                egui::pos2(r.min.x + RESIZE_CORNER_IN, r.max.y - RESIZE_GRIP_IN),
                egui::pos2(r.max.x - RESIZE_CORNER_IN, r.max.y + RESIZE_GRIP_OUT),
            ),
            Self::Left => Rect::from_min_max(
                egui::pos2(r.min.x - RESIZE_GRIP_OUT, r.min.y + RESIZE_CORNER_IN),
                egui::pos2(r.min.x + RESIZE_GRIP_IN, r.max.y - RESIZE_CORNER_IN),
            ),
            Self::Right => Rect::from_min_max(
                egui::pos2(r.max.x - RESIZE_GRIP_IN, r.min.y + RESIZE_CORNER_IN),
                egui::pos2(r.max.x + RESIZE_GRIP_OUT, r.max.y - RESIZE_CORNER_IN),
            ),
        }
    }

    fn moves_left(self) -> bool {
        matches!(self, Self::Left | Self::TopLeft | Self::BottomLeft)
    }

    fn moves_right(self) -> bool {
        matches!(self, Self::Right | Self::TopRight | Self::BottomRight)
    }

    fn moves_top(self) -> bool {
        matches!(self, Self::Top | Self::TopLeft | Self::TopRight)
    }

    fn moves_bottom(self) -> bool {
        matches!(self, Self::Bottom | Self::BottomLeft | Self::BottomRight)
    }
}

fn handle_resize_grips(
    ui: &mut Ui,
    rect: Rect,
    bounds: Rect,
    min_size: egui::Vec2,
    max_size: egui::Vec2,
) -> Rect {
    let mut updated = rect;
    let ctx = ui.ctx();
    for edge in ResizeEdge::ALL {
        let grip = edge.grip_rect(rect);
        let resp = ui.interact(
            grip,
            Id::unique(("preview_resize", edge.id_suffix())),
            egui::Sense::drag(),
        );
        if resp.hovered() || resp.dragged() {
            ctx.set_cursor_icon(edge.cursor());
        }
        if resp.dragged() {
            let delta = resp.drag_delta();
            if edge.moves_left() {
                let min_bound = bounds.min.x.max(updated.max.x - max_size.x);
                let max_bound = updated.max.x - min_size.x;
                updated.min.x =
                    (updated.min.x + delta.x).clamp(min_bound.min(max_bound), max_bound);
            }
            if edge.moves_right() {
                let min_bound = updated.min.x + min_size.x;
                let max_bound = bounds.max.x.min(updated.min.x + max_size.x);
                updated.max.x =
                    (updated.max.x + delta.x).clamp(min_bound, max_bound.max(min_bound));
            }
            if edge.moves_top() {
                let min_bound = bounds.min.y.max(updated.max.y - max_size.y);
                let max_bound = updated.max.y - min_size.y;
                updated.min.y =
                    (updated.min.y + delta.y).clamp(min_bound.min(max_bound), max_bound);
            }
            if edge.moves_bottom() {
                let min_bound = updated.min.y + min_size.y;
                let max_bound = bounds.max.y.min(updated.min.y + max_size.y);
                updated.max.y =
                    (updated.max.y + delta.y).clamp(min_bound, max_bound.max(min_bound));
            }
        }
    }
    updated
}

/// Room kept for the settings, full screen and close buttons at the end of Preview's row.
const PREVIEW_ROW_END_WIDTH: f32 = 116.0;

/// What a preview of only some slides says about itself.
fn partial_label(slides: usize) -> String {
    crate::i18n::trn_count(
        slides,
        "Previewing this slide only",
        "Previewing {n} slides only",
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn replay_redraws_only_the_previewed_scene() {
        let course = crate::hunt0170_d_tests::draw_scene_course();
        let mut preview = Preview::new_subset_from(&course, Some(&["s2".into()]), Some("s2"));
        let mut seen = HashSet::new();
        for seed in 0..32 {
            preview.restart_with_start(preview.initial_start_slide.clone(), seed);
            let player = resume_with_plan(
                &preview.course,
                preview.state.clone().unwrap(),
                preview.play_plan.as_ref(),
            )
            .unwrap();
            assert!(player.is_partial_preview());
            let order = preview.preview_play_order_for_test().unwrap();
            assert_eq!(order.len(), 2);
            assert!(order.iter().all(|id| id.starts_with("bq")));
            assert!(player.play_order().iter().map(|s| &s.id).eq(order));
            assert_eq!(player.current_slide().unwrap().id, order[0]);
            seen.extend(order.iter().cloned());
        }
        assert_eq!(seen.len(), 3);
        preview.restart();
        let player = resume_with_plan(
            &preview.course,
            preview.state.clone().unwrap(),
            preview.play_plan.as_ref(),
        )
        .unwrap();
        assert!(player.is_partial_preview());
        assert_eq!(player.play_order().len(), 2);
        assert!(player.slide_position("s1").is_none());
    }

    #[test]
    fn m100_s16d_preview_drops_old_end_before_exit() {
        struct Ready;
        impl MediaSource for Ready {
            fn get(&self, _: &str) -> MediaFetch {
                MediaFetch::Ready(vec![1].into())
            }
        }
        let course =
            Course::from_json(include_str!("../../render/tests/data/m100-media.json")).unwrap();
        let mut player = Player::new(&course).unwrap();
        let backend = coursecraft_playback::NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
        let effects = player.handle(&Input::Start);
        driver.apply(&player, &effects, Some(&Ready));
        backend.mark_ended("w");
        backend.mark_ended("v");
        let mut ended = false;
        poll_media_events(
            &mut driver,
            &mut player,
            Some(&Ready),
            &mut Vec::new(),
            &mut ended,
            None,
            None,
            None,
        );
        assert_eq!(player.current_slide().unwrap().id, "b");
        assert!(!ended && !player.state().exited);
        assert!(player.is_media_playing("v") && backend.is_playing("v"));
    }

    use super::*;

    #[test]
    fn m31_11_clamp_preview_size_and_rect_handle_hostile_bounds() {
        let inverted = clamp_preview_size(
            egui::vec2(400.0, 300.0),
            egui::vec2(500.0, 400.0),
            egui::vec2(100.0, 100.0),
        );
        assert_eq!(inverted, egui::vec2(100.0, 100.0));

        let nan_bounds = clamp_preview_size(
            egui::vec2(f32::NAN, f32::INFINITY),
            egui::vec2(f32::NAN, 10.0),
            egui::vec2(100.0, f32::NAN),
        );
        assert!(nan_bounds.x.is_finite() && nan_bounds.y.is_finite());

        let _ = clamp_preview_rect(
            Rect::NOTHING,
            Rect::NOTHING,
            egui::vec2(300.0, 200.0),
            egui::vec2(100.0, 100.0),
        );
        let rect = clamp_preview_rect(
            Rect::NOTHING,
            Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(50.0, 50.0)),
            egui::vec2(300.0, 200.0),
            egui::vec2(100.0, 100.0),
        );
        assert_eq!(rect.size(), egui::vec2(100.0, 100.0));
    }

    #[test]
    fn m90b_2_preview_video_layout_stays_visible_when_caption_menu_open() {
        use coursecraft_playback::NullBackend;
        use coursecraft_render::focus::{ChromeButton, ExternalFocus, FocusTarget};

        let course = Course::from_json(
            r#"{
              "schema_version": 1,
              "id": "m90b-2-preview-cap",
              "title": "Preview Cap",
              "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                  "id": "s1",
                  "title": "Slide",
                  "duration_ms": 5000,
                  "objects": [{
                    "id": "vid1",
                    "kind": { "type": "video", "src": "media/clip.mp4", "captions": "media/clip.vtt" },
                    "frame": { "x": 100.0, "y": 80.0, "w": 640.0, "h": 360.0 }
                  }]
                }]
              }]
            }"#,
        )
        .expect("valid course");

        let backend = NullBackend::new();
        let mut preview = Preview::new(&course, None);
        preview.media =
            coursecraft_render::MediaDriver::new().with_backend(Box::new(backend.clone()));

        let ctx = egui::Context::default();
        coursecraft_render::install_fonts(&ctx);
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1280.0, 720.0),
            )),
            ..Default::default()
        };
        let state = preview.state.clone().expect("state");
        let player =
            resume_with_plan(&preview.course, state, preview.play_plan.as_ref()).expect("player");
        let full = ctx.run_ui(raw, |ui| {
            let _ = preview.frame.show(ui, &player, &mut preview.view, None);
        });
        full.drop_without_applying_deltas();

        preview
            .frame
            .focus_mut()
            .external(ExternalFocus::Activated(FocusTarget::Chrome(
                ChromeButton::CaptionStyle,
            )));
        let raw2 = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1280.0, 720.0),
            )),
            ..Default::default()
        };
        let full2 = ctx.run_ui(raw2, |ui| {
            let _ = preview.frame.show(ui, &player, &mut preview.view, None);
        });
        full2.drop_without_applying_deltas();
        assert!(preview.frame.caption_menu_open(), "Aa menu should be open");

        preview.layout_videos();
        assert!(
            backend
                .recorded_calls()
                .iter()
                .any(|call| call.starts_with("layout_video:vid1:Some(")),
            "video layout must stay visible when Aa menu is open: {:?}",
            backend.recorded_calls()
        );
        assert_ne!(
            backend.recorded_calls().last().map(String::as_str),
            Some("layout_video:vid1:None"),
            "video must not be hidden when Aa menu is open"
        );
    }

    #[test]
    fn m92_t4_preview_video_controls_agree_with_player() {
        use coursecraft_playback::NullBackend;
        use coursecraft_render::{MediaCache, MediaSource};
        use egui::{Event, Modifiers, PointerButton, Pos2};

        #[derive(Default)]
        struct FixedDurSource;
        impl MediaSource for FixedDurSource {
            fn get(&self, src: &str) -> coursecraft_render::MediaFetch {
                if src == "clip.mp4" {
                    coursecraft_render::MediaFetch::Ready(std::sync::Arc::from(vec![0u8; 16]))
                } else {
                    coursecraft_render::MediaFetch::Missing
                }
            }
            fn media_duration_ms(&self, id: &str) -> Option<u64> {
                (id == "vid1").then_some(20_000)
            }
            fn media_position_ms(&self, _id: &str) -> Option<u64> {
                Some(4_000)
            }
        }

        let course: Course = serde_json::from_str(
            r#"{
              "schema_version": 1,
              "id": "c-prev-vid",
              "title": "Preview Video Parity",
              "language": "en",
              "slide_size": [960, 540],
              "scenes": [{
                "id": "sc1",
                "title": "S1",
                "slides": [{
                  "id": "s1",
                  "title": "Slide 1",
                  "objects": [{
                    "id": "vid1",
                    "frame": { "x": 80.0, "y": 60.0, "w": 640.0, "h": 360.0 },
                    "kind": {
                      "type": "video",
                      "src": "clip.mp4",
                      "autoplay": false,
                      "controls": "always",
                      "trim": { "start_ms": 2000, "end_ms": 12000 }
                    }
                  }]
                }]
              }]
            }"#,
        )
        .expect("valid course");

        let backend = NullBackend::new();
        let mut preview = Preview::new(&course, None);
        preview.media =
            coursecraft_render::MediaDriver::new().with_backend(Box::new(backend.clone()));

        let ctx = egui::Context::default();
        coursecraft_render::install_fonts(&ctx);
        let mut cache = MediaCache::default();
        let fixed = FixedDurSource;
        let mut open = true;

        let run_preview_frame = |preview: &mut Preview,
                                 cache: &mut MediaCache,
                                 open: &mut bool,
                                 click: Option<Pos2>| {
            let mut raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(1280.0, 720.0),
                )),
                ..Default::default()
            };
            if let Some(p) = click {
                raw.events.push(Event::PointerMoved(p));
                raw.events.push(Event::PointerButton {
                    pos: p,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                });
                raw.events.push(Event::PointerButton {
                    pos: p,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                });
            }
            let full = ctx.run_ui(raw, |ui| {
                preview.show(ui.ctx(), open, Some((cache, &fixed as &dyn MediaSource)));
            });
            full.drop_without_applying_deltas();
        };

        // Frame 1: render Preview::show to populate the rendered video control bar layout.
        run_preview_frame(&mut preview, &mut cache, &mut open, None);
        assert!(open);
        let bars = preview.view.last_video_bars();
        assert_eq!(bars.len(), 1);
        let bar = bars[0].clone();
        assert_eq!(bar.object, "vid1");
        assert_eq!(bar.duration_ms, Some(10_000));

        let play_pt = bar.layout.play_rect.center();
        let seek_pt = bar.layout.seek_rect.expect("seek rect").center();
        let mute_pt = bar.layout.mute_rect.expect("mute rect").center();

        // Frame 2: click Play/Pause through Preview::show.
        run_preview_frame(&mut preview, &mut cache, &mut open, Some(play_pt));
        // Frame 3: click Seek track center (2000 + 50% of 10000 = 7000 ms) through Preview::show.
        run_preview_frame(&mut preview, &mut cache, &mut open, Some(seek_pt));
        // Frame 4: click Mute through Preview::show.
        run_preview_frame(&mut preview, &mut cache, &mut open, Some(mute_pt));
        // Frame 5: re-render to verify bar reflects live state.
        run_preview_frame(&mut preview, &mut cache, &mut open, None);
        assert!(open);

        let state = preview.state.clone().expect("state");
        let player =
            resume_with_plan(&preview.course, state, preview.play_plan.as_ref()).expect("player");
        assert!(player.is_media_playing("vid1"));
        assert!(player.is_video_muted("vid1"));

        let calls = backend.recorded_calls();
        assert!(
            calls.iter().any(|c| c.starts_with("play:vid1:")),
            "expected play:vid1: call via Preview::show: {calls:?}"
        );
        assert!(
            calls.iter().any(|c| c == "seek:vid1:7000"),
            "expected seek:vid1:7000 call via Preview::show: {calls:?}"
        );
        assert!(
            calls.iter().any(|c| c == "set_object_volume:vid1:0"),
            "expected set_object_volume:vid1:0 call via Preview::show: {calls:?}"
        );
        assert!(
            preview.media.media_time_inputs(&player, 0).iter().any(|i| {
                matches!(
                    i,
                    Input::MediaTime { object, at_ms , ..}
                        if object == "vid1" && (*at_ms - 7_000.0).abs() < 1.0
                )
            }),
            "expected MediaTime(7000) after VideoSeek"
        );
        let after_bars = preview.view.last_video_bars();
        assert_eq!(after_bars.len(), 1);
        assert!(after_bars[0].playing);
        assert!(after_bars[0].muted);
        assert_eq!(after_bars[0].elapsed_ms, 5_000);
    }
}
