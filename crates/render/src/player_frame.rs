//! Learner-facing player chrome shared by the published player and the editor preview.
//!
//! The frame paints a letterboxed slide on the neutral player ground, a floating
//! control strip and an outline drawer. It only emits the transport and
//! navigation inputs the runtime already understands, and only while the course
//! has started and the course's `player` flags allow it.

use coursecraft_course::{CaptionPrefs, fill};
use coursecraft_logic::{Input, Player};
use egui::{
    Align2, Color32, CornerRadius, Event, FontFamily, FontId, Id, Pos2, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, TextureHandle, Ui, UiBuilder, Vec2, vec2,
};

use crate::chrome::{
    DEFAULT_BAR_COLOR, DEFAULT_BAR_TEXT_COLOR, at_slide_end, drawer_rect_for, format_ms,
    mirror_rect_x, play_pause_inputs, player_is_rtl, player_nav_limits, progress_fraction,
    replay_inputs, slider_fill_rect, slider_handle_x,
};
use crate::color::parse_color;
use crate::design::{
    ICON_TOOLBAR, PLAYER_GROUND, RADIUS_XL, SIZE_BODY, SIZE_HEADING, SIZE_MONO, SIZE_SMALL,
    SIZE_TITLE, ThemeMode, palette, popover_shadow,
};
use crate::drawer::{DrawerTab, DrawerView, available_tabs, visible_glossary};
use crate::focus::ChromeVisibility;
use crate::icons::Icon;
use crate::media::{MediaCache, MediaSource};
use crate::view::SlideView;

#[cfg(test)]
#[path = "m104_s8_tests.rs"]
mod m104_s8_tests;

mod caption_menu;
pub use caption_menu::{
    CaptionMenuView, caption_menu_choice_keys, caption_menu_header_keys, is_choice_index_selected,
};

/// Height of the floating control strip.
pub const STRIP_HEIGHT: f32 = 44.0;
/// Distance between the strip and the bottom edge.
pub const STRIP_MARGIN: f32 = 12.0;
/// Gap kept between the reserved slide area and the top of the control strip.
const STRIP_GAP_ABOVE: f32 = 8.0;
/// Width of the outline drawer.
pub const DRAWER_WIDTH: f32 = 320.0;
/// The narrowest frame that keeps the sidebar layout's menu column open; a
/// narrower frame (a phone held upright) falls back to the classic drawer.
pub const DOCK_MIN_WIDTH: f32 = 720.0;
/// The shortest frame that keeps the menu column open; a shorter frame (a
/// phone held sideways) falls back to the classic drawer.
pub const DOCK_MIN_HEIGHT: f32 = 480.0;

const STRIP_RADIUS: u8 = 12;
const STRIP_PAD: f32 = 8.0;
const STRIP_BUTTON: f32 = 36.0;
const STRIP_GAP: f32 = 4.0;
const SPEED_BUTTON: f32 = 44.0;
const SPEED_ROW: f32 = 30.0;
const CAPTION_MENU_ROW: f32 = 30.0;
const CAPTION_MENU_HEADER: f32 = 26.0;
const CAPTION_MENU_WIDTH: f32 = 176.0;
const TITLE_MAX: f32 = 280.0;
/// The Submit button's label is cut past this width, and padded on each side.
const SUBMIT_TEXT_MAX: f32 = 160.0;
const SUBMIT_PAD: f32 = 14.0;
const SEEK_MIN: f32 = 32.0;
const SEEK_TRACK: f32 = 4.0;
const SEEK_HANDLE: f32 = 6.0;
const SEEK_HANDLE_HOVER: f32 = 8.0;
const VOLUME_SLIDER_WIDTH: f32 = 72.0;
const VOLUME_TRACK: f32 = 3.0;
const VOLUME_HANDLE: f32 = 5.0;
const VOLUME_HANDLE_HOVER: f32 = 6.5;
const AUTO_HIDE_SECONDS: f64 = 2.5;
const FADE_SECONDS: f32 = 0.18;
const DRAWER_SECONDS: f32 = 0.26;

const DRAWER_CLOSE: f32 = 32.0;
const DRAWER_PAD: f32 = 16.0;
const ENDED_GAP: f32 = 8.0;
const ENDED_ICON: f32 = 32.0;
const ENDED_PAD: f32 = 24.0;
const ENDED_CARD_MIN_W: f32 = 280.0;
/// Diameter of the round Play button on the start gate.
const START_BUTTON: f32 = 88.0;
/// Size of the play glyph inside the start button.
const START_ICON: f32 = 40.0;
/// Gap between the start button and its label.
const START_GAP: f32 = 12.0;

/// The player chrome colours that follow `theme.player.mode`: the ground around
/// the slide, the menu drawer and column, and the end card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChromePalette {
    pub ground: Color32,
    pub drawer_bg: Color32,
    pub drawer_text: Color32,
    pub drawer_secondary: Color32,
    pub drawer_tertiary: Color32,
    pub ended_card: Color32,
    light: bool,
}

impl ChromePalette {
    pub const DARK: Self = Self {
        ground: PLAYER_GROUND,
        drawer_bg: Color32::from_rgb(0x2F, 0x2F, 0x33),
        drawer_text: Color32::from_rgb(0xF2, 0xF2, 0xF5),
        drawer_secondary: Color32::from_rgb(0xA8, 0xA8, 0xB0),
        drawer_tertiary: Color32::from_rgb(0x8E, 0x8E, 0x96),
        ended_card: Color32::from_rgb(0x23, 0x23, 0x26),
        light: false,
    };
    pub const LIGHT: Self = Self {
        ground: Color32::from_rgb(0xE6, 0xE7, 0xEB),
        drawer_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        drawer_text: Color32::from_rgb(0x1D, 0x1D, 0x1F),
        drawer_secondary: Color32::from_rgb(0x55, 0x55, 0x5E),
        drawer_tertiary: Color32::from_rgb(0x6A, 0x6A, 0x73),
        ended_card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        light: true,
    };

    /// Palette for the given chrome mode.
    #[must_use]
    pub fn for_mode(mode: coursecraft_course::ChromeMode) -> Self {
        match mode {
            coursecraft_course::ChromeMode::Dark => Self::DARK,
            coursecraft_course::ChromeMode::Light => Self::LIGHT,
        }
    }

    /// Palette for the given theme's player chrome mode.
    #[must_use]
    pub fn from_theme(theme: &coursecraft_course::Theme) -> Self {
        Self::for_mode(theme.player.mode)
    }

    /// Palette for the given course's player chrome mode.
    #[must_use]
    pub fn for_course(course: &coursecraft_course::Course) -> Self {
        Self::from_theme(&course.theme)
    }

    /// Whether this palette is the light chrome variant.
    #[must_use]
    pub const fn is_light(self) -> bool {
        self.light
    }

    /// A translucent wash over the drawer for hover and pressed rows: white on
    /// the dark chrome, black on the light one.
    fn wash(self, alpha: u8) -> Color32 {
        if self.light {
            Color32::from_black_alpha(alpha)
        } else {
            Color32::from_white_alpha(alpha)
        }
    }
}

const NOTICE_PAD: f32 = 8.0;
const NOTICE_GAP: f32 = 8.0;
const NOTICE_BUTTON: f32 = 28.0;
const NOTICE_ACCENT: f32 = 3.0;

/// Inputs and layout produced by one player frame.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameOutput {
    /// Runtime inputs from slide interaction, the strip, and the drawer.
    pub inputs: Vec<Input>,
    /// Rect the slide was actually painted into (letterboxed).
    pub slide_rect: Rect,
    /// A new player volume (`0.0`–`1.0`) for the host to apply through
    /// `MediaDriver::set_volume`. `None` when it did not change this frame.
    pub volume: Option<f32>,
    /// The learner asked to toggle full screen. The host acts on it.
    pub fullscreen_toggle: bool,
    /// The learner asked to start the course over. The host clears saved progress and restarts.
    pub restart: bool,
    /// The learner pressed Play on the start gate. The host sends `Input::Start`
    /// and clears [`PlayerFrame::awaiting_start`].
    pub start: bool,
}

impl Default for FrameOutput {
    fn default() -> Self {
        Self {
            inputs: Vec::new(),
            slide_rect: Rect::NOTHING,
            volume: None,
            fullscreen_toggle: false,
            restart: false,
            start: false,
        }
    }
}

/// Screen-space overlays painted by [`PlayerFrame`] above the slide this frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrameOverlays {
    /// True when a full-frame overlay (start gate, end card, open/closing
    /// outline drawer + scrim, or zoomed picture) covers the slide.
    pub hide_all: bool,
    /// Screen-space rectangles of partial-frame chrome overlays, focus rings,
    /// captions, notices, close buttons, tooltips, and egui popups.
    pub cutouts: Vec<Rect>,
}

/// Presentational state of the learner player chrome.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerFrame {
    /// Optional logical viewport size used for responsive layout decisions
    /// (for example, device preview frames where the rendered rect may be scaled).
    /// When `None`, the actual available frame size is used.
    pub layout_size: Option<Vec2>,
    /// Respect the platform's reduced-motion preference: no fades, always shown.
    pub reduced_motion: bool,
    /// Float the control strip over the slide and auto-hide when idle.
    /// Defaults to `false` (reserved strip below the slide area).
    pub overlay_strip: bool,
    /// The course has ended: dim the slide, show the completion message and
    /// hide the control strip.
    pub ended: bool,
    /// The course has not started yet: dim the first slide, hide the strip and
    /// show a Play button. Pressing it (pointer, Enter or Space) reports
    /// [`FrameOutput::start`]. The web player sets this so the first slide's
    /// audio starts from the learner's gesture, which browsers require.
    pub awaiting_start: bool,
    /// Show captions. A chrome preference, not runtime state; it persists across
    /// slides for the session and defaults to off.
    pub captions_on: bool,
    /// The learner's own caption size and background choice. Kept by the host
    /// (browser storage per course on the web, the session in the desktop
    /// player), never in the course and never sent to an LMS. The host reads it
    /// back after each frame and saves it when [`PlayerFrame::caption_prefs`]
    /// changed.
    caption_prefs: CaptionPrefs,
    caption_menu_open: bool,
    /// The highlighted row of the open caption menu (index into [`caption_choices`]).
    caption_menu_cursor: usize,
    /// Player volume for the session, `0.0`–`1.0`, default 100%.
    volume: f32,
    /// The last audible level, so unmuting restores it.
    last_volume: f32,
    /// The volume changed this frame and must be pushed to the media driver.
    volume_changed: bool,
    /// The seek value held while the learner drags or clicks the bar.
    seek_drag: Option<u32>,
    /// The slide the current seek drag belongs to.
    seek_drag_slide: Option<String>,
    /// A learner-facing notice, drawn as a slim banner above the slide while it
    /// is set. The app sets it from the bridge's `reporting_lost()` with text
    /// from `course.chrome_string`; the learner can dismiss it for the session.
    pub notice: Option<String>,
    /// The host can change media playback rate (`MediaDriver::supports_rate`).
    /// The speed control is hidden unless this is true.
    pub can_speed: bool,
    /// The host can toggle full screen. The control is hidden unless true.
    pub can_fullscreen: bool,
    /// The host is currently full screen, for the button's look and label.
    pub fullscreen: bool,
    /// The host supports starting the course over from the player menu.
    pub can_restart: bool,
    speed_open: bool,
    fullscreen_toggle: bool,
    restart: bool,
    /// Where the player logo was drawn last frame, if it was.
    last_logo: Option<Rect>,
    /// The drawer's tab, glossary search and open term.
    drawer_view: DrawerView,
    /// Move egui focus into the glossary search field on the next draw.
    focus_glossary_search: bool,
    caption: Option<crate::media_driver::CaptionFrame>,
    last_activity: f64,
    last_time: f64,
    initialized: bool,
    strip_opacity: f32,
    drawer_open: bool,
    drawer_progress: f32,
    last_strip_rect: Option<Rect>,
    last_drawer_rect: Option<Rect>,
    last_ended_card: Option<Rect>,
    last_ended_heading: Option<Rect>,
    last_ended_small: Option<Rect>,
    last_start_button: Option<Rect>,
    last_notice_rect: Option<Rect>,
    last_answer_required_rect: Option<Rect>,
    last_review_rect: Option<Rect>,
    last_slide_rect: Option<Rect>,
    /// The learner dismissed the notice, so it stays hidden for the session.
    notice_dismissed: bool,
    /// Keyboard focus order, ring and keyboard-only gestures.
    focus: crate::focus::FocusManager,
    /// Screen rects of the chrome buttons painted this frame, for the DOM layer.
    last_chrome: Vec<(crate::focus::ChromeButton, Rect)>,
    /// The lightbox close button's screen rect, when one was painted.
    last_lightbox_close: Option<Rect>,
    /// The enlarged picture's close button screen rect, when one was painted.
    last_zoom_close: Option<Rect>,
    /// The video window's close button screen rect, when one was painted.
    last_video_window_close: Option<Rect>,
    /// View data for the open caption (`Aa`) menu, when painted.
    last_caption_menu_view: Option<CaptionMenuView>,
    /// Screen-space overlays painted above the slide on the most recent frame.
    last_overlays: FrameOverlays,
}

impl Default for PlayerFrame {
    fn default() -> Self {
        Self {
            layout_size: None,
            reduced_motion: false,
            overlay_strip: false,
            ended: false,
            awaiting_start: false,
            captions_on: false,
            caption_prefs: CaptionPrefs::default(),
            caption_menu_open: false,
            caption_menu_cursor: 0,
            volume: 1.0,
            last_volume: 1.0,
            volume_changed: false,
            seek_drag: None,
            seek_drag_slide: None,
            notice: None,
            can_speed: false,
            can_fullscreen: false,
            fullscreen: false,
            can_restart: false,
            speed_open: false,
            fullscreen_toggle: false,
            restart: false,
            last_logo: None,
            drawer_view: DrawerView::default(),
            focus_glossary_search: false,
            caption: None,
            last_activity: 0.0,
            last_time: 0.0,
            initialized: false,
            strip_opacity: 1.0,
            drawer_open: false,
            drawer_progress: 0.0,
            last_strip_rect: None,
            last_drawer_rect: None,
            last_ended_card: None,
            last_ended_heading: None,
            last_ended_small: None,
            last_start_button: None,
            last_notice_rect: None,
            last_answer_required_rect: None,
            last_review_rect: None,
            last_slide_rect: None,
            notice_dismissed: false,
            focus: crate::focus::FocusManager::new(),
            last_chrome: Vec::new(),
            last_lightbox_close: None,
            last_zoom_close: None,
            last_video_window_close: None,
            last_caption_menu_view: None,
            last_overlays: FrameOverlays::default(),
        }
    }
}

impl PlayerFrame {
    /// Create a frame with the strip visible and the drawer closed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the strip rect from the most recent frame, if it was painted.
    #[must_use]
    pub fn strip_rect(&self) -> Option<Rect> {
        self.last_strip_rect
    }

    /// Return the drawer rect from the most recent frame, if it was painted.
    #[must_use]
    pub fn drawer_rect(&self) -> Option<Rect> {
        self.last_drawer_rect
    }

    /// Return the slide rect from the most recent frame, if it was painted.
    #[must_use]
    pub fn slide_rect(&self) -> Option<Rect> {
        self.last_slide_rect
    }

    /// Return the completion card rect from the most recent ended frame, if painted.
    #[must_use]
    pub fn ended_card_rect(&self) -> Option<Rect> {
        self.last_ended_card
    }

    /// Return the completion heading and hint text rects from the most recent ended frame.
    #[must_use]
    pub fn ended_text_rects(&self) -> Option<(Rect, Rect)> {
        Some((self.last_ended_heading?, self.last_ended_small?))
    }

    /// Return the start gate's Play button rect from the most recent frame,
    /// if the gate was painted.
    #[must_use]
    pub fn start_button_rect(&self) -> Option<Rect> {
        self.last_start_button
    }

    /// The learner's caption size and background choice.
    #[must_use]
    pub fn caption_prefs(&self) -> CaptionPrefs {
        self.caption_prefs
    }

    /// Set the learner's caption choice, for example from saved preferences.
    pub fn set_caption_prefs(&mut self, prefs: CaptionPrefs) {
        self.caption_prefs = prefs;
    }

    /// Where the player logo was drawn on the most recent frame.
    #[must_use]
    pub fn logo_rect(&self) -> Option<Rect> {
        self.last_logo
    }

    /// The drawer's tab, search text and open term.
    #[must_use]
    pub fn drawer_view(&self) -> &DrawerView {
        &self.drawer_view
    }

    /// Whether the outline drawer is open.
    #[must_use]
    pub fn drawer_open(&self) -> bool {
        self.drawer_open
    }

    /// View data for the open caption (`Aa`) menu, or `None` when closed or hidden.
    #[must_use]
    pub fn caption_menu_view(&self) -> Option<&CaptionMenuView> {
        self.last_caption_menu_view.as_ref()
    }

    /// Apply a caption-menu row choice (`0..7`) from a host overlay, keeping
    /// the menu open and moving the cursor to `index`. Returns whether
    /// `caption_prefs` changed.
    pub fn pick_caption_menu_choice(&mut self, index: usize) -> bool {
        let Some(changed) = caption_menu::apply_choice_index(&mut self.caption_prefs, index) else {
            return false;
        };
        self.caption_menu_cursor = index;
        changed
    }

    /// Whether the caption (`Aa`) menu is open.
    #[must_use]
    pub fn caption_menu_open(&self) -> bool {
        self.caption_menu_open
    }

    /// Open the caption menu with the cursor on `cursor` (tests of the access tree).
    #[cfg(test)]
    pub(crate) fn open_caption_menu_at(&mut self, cursor: usize) {
        self.caption_menu_open = true;
        self.caption_menu_cursor = cursor;
    }

    /// The chrome-string key of the caption-menu row the keyboard cursor is on,
    /// while the menu is open.
    #[must_use]
    pub fn caption_menu_highlight_key(&self) -> Option<&'static str> {
        if !self.caption_menu_open {
            return None;
        }
        caption_menu::caption_choices()
            .get(self.caption_menu_cursor)
            .copied()
            .map(caption_menu::choice_label_key)
    }

    /// Whether captions are turned on.
    #[must_use]
    pub fn captions_on(&self) -> bool {
        self.captions_on
    }

    /// Player volume for this session, `0.0`–`1.0`.
    #[must_use]
    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Set the player volume, clamped and guarded against hostile floats.
    pub fn set_volume(&mut self, volume: f32) {
        let volume = coursecraft_playback::sanitize_volume(volume);
        if volume > 0.0 {
            self.last_volume = volume;
        }
        if (volume - self.volume).abs() > f32::EPSILON {
            self.volume = volume;
            self.volume_changed = true;
        }
    }

    /// Mute when audible, otherwise restore the last audible level.
    pub fn toggle_mute(&mut self) {
        if self.volume > 0.0 {
            self.last_volume = self.volume;
            self.set_volume(0.0);
        } else {
            let restore = if self.last_volume > 0.0 {
                self.last_volume
            } else {
                1.0
            };
            self.set_volume(restore);
        }
    }

    /// The transport controls the strip laid out on the most recent frame.
    #[must_use]
    pub fn chrome_visibility(&self) -> ChromeVisibility {
        self.focus.chrome_visibility()
    }

    /// Show `text` as the notice banner, even if the learner dismissed an earlier notice.
    pub fn post_notice(&mut self, text: String) {
        self.notice = Some(text);
        self.notice_dismissed = false;
    }

    /// The notice text currently shown, if a notice is set, non-empty and not
    /// dismissed for the session.
    #[must_use]
    pub fn showing_notice(&self) -> Option<&str> {
        let text = self.notice.as_deref()?;
        if self.notice_dismissed || text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    /// The notice banner rect from the most recent frame, if it was painted.
    #[must_use]
    pub fn notice_rect(&self) -> Option<Rect> {
        self.last_notice_rect
    }

    /// The `answerRequired` notice card rect from the most recent frame, if it was painted.
    #[must_use]
    pub fn answer_required_rect(&self) -> Option<Rect> {
        self.last_answer_required_rect
    }

    /// The review banner rect from the most recent frame, if it was painted.
    #[must_use]
    pub fn review_rect(&self) -> Option<Rect> {
        self.last_review_rect
    }

    /// Set the caption to present on the next frame.
    ///
    /// The app passes the current [`crate::media_driver::CaptionFrame`]; the
    /// frame draws audio captions itself and leaves video to the web layer.
    pub fn set_caption_frame(&mut self, caption: Option<crate::media_driver::CaptionFrame>) {
        self.caption = caption;
    }

    /// The keyboard focus manager, for tests and future screen-reader work.
    #[must_use]
    pub fn focus(&self) -> &crate::focus::FocusManager {
        &self.focus
    }

    /// Mutable access to the focus manager, so the web layer can feed it events.
    pub fn focus_mut(&mut self) -> &mut crate::focus::FocusManager {
        &mut self.focus
    }

    /// Take and clear any pending one-shot screen-reader announcement.
    pub fn take_announcement(&mut self) -> Option<String> {
        self.focus.take_announcement()
    }

    /// Resynchronise the focus manager after post-paint inputs are dispatched,
    /// so the access layer sees the updated focus state on the same frame.
    pub fn sync_focus(&mut self, player: &Player<'_>, show_nav: bool, show_menu: bool) {
        self.focus
            .rebuild(player, show_nav, show_menu, self.drawer_open);
    }

    /// The screen rect of `button` in the most recent frame, when it was laid out.
    #[must_use]
    pub fn chrome_rect(&self, button: &crate::focus::ChromeButton) -> Option<Rect> {
        self.last_chrome
            .iter()
            .find(|(painted, _)| painted == button)
            .map(|(_, rect)| *rect)
    }

    /// The lightbox close button's screen rect, when one was painted.
    #[must_use]
    pub fn lightbox_close_rect(&self) -> Option<Rect> {
        self.last_lightbox_close
    }

    /// The enlarged picture's close button screen rect, when one was painted.
    #[must_use]
    pub fn zoom_close_rect(&self) -> Option<Rect> {
        self.last_zoom_close
    }

    /// The video window's close button screen rect, when one was painted.
    #[must_use]
    pub fn video_window_close_rect(&self) -> Option<Rect> {
        self.last_video_window_close
    }

    /// Screen-space overlays painted above the slide on the most recent frame.
    #[must_use]
    pub fn overlays(&self) -> &FrameOverlays {
        &self.last_overlays
    }

    /// Per-video control bars visible in the most recent frame.
    #[must_use]
    pub fn video_bars(&self) -> &[crate::video_controls::VideoBarView] {
        self.focus.video_bars()
    }

    /// Force the strip hidden until the next pointer or keyboard activity.
    ///
    /// Used by headless snapshots to reproduce the idle state exactly.
    pub fn hide_strip(&mut self) {
        self.initialized = true;
        self.last_activity = f64::NEG_INFINITY;
        self.strip_opacity = 0.0;
    }

    /// Reset the presentation state for a fresh run of the course.
    ///
    /// The chrome keeps session preferences (captions, reduced motion, notice),
    /// but forgets the ended card, drawer, focus ring and measured rects so a
    /// restart starts cleanly on the first slide rather than looking finished.
    pub fn restart(&mut self) {
        self.ended = false;
        self.caption = None;
        self.caption_menu_open = false;
        self.last_activity = 0.0;
        self.last_time = 0.0;
        self.initialized = false;
        self.strip_opacity = 1.0;
        self.drawer_open = false;
        self.drawer_progress = 0.0;
        self.last_strip_rect = None;
        self.last_drawer_rect = None;
        self.last_ended_card = None;
        self.last_ended_heading = None;
        self.last_ended_small = None;
        self.last_start_button = None;
        self.last_notice_rect = None;
        self.last_answer_required_rect = None;
        self.last_review_rect = None;
        self.drawer_view = DrawerView::default();
        // The host's DOM layer still owns typing after a restart.
        let dom_owner = self.focus.dom_focus_owner();
        self.focus = crate::focus::FocusManager::new();
        self.focus.set_dom_focus_owner(dom_owner);
        self.last_chrome.clear();
        self.last_lightbox_close = None;
        self.last_zoom_close = None;
        self.last_video_window_close = None;
        self.last_caption_menu_view = None;
        self.last_overlays = FrameOverlays::default();
        self.seek_drag = None;
        self.seek_drag_slide = None;
        self.restart = false;
    }

    /// Open the outline drawer fully, without animating. Used by snapshots.
    pub fn open_drawer(&mut self) {
        self.drawer_open = true;
        self.drawer_progress = 1.0;
    }

    /// Open the outline drawer fully at `tab`, without animating. In the sidebar layout
    /// the menu column shows that tab. Used by previews that show one part of the player.
    pub fn open_drawer_at(&mut self, tab: crate::drawer::DrawerTab) {
        self.drawer_view = DrawerView {
            tab,
            ..DrawerView::default()
        };
        self.open_drawer();
    }

    /// Present the player chrome inside `ui`.
    #[allow(clippy::cognitive_complexity)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        player: &Player<'_>,
        view: &mut SlideView,
        media: Option<(&mut MediaCache, &dyn MediaSource)>,
    ) -> FrameOutput {
        player.set_reduced_motion(self.reduced_motion);
        let requested = ui.available_size();
        if !requested.x.is_finite()
            || !requested.y.is_finite()
            || requested.x <= 0.0
            || requested.y <= 0.0
        {
            return FrameOutput::default();
        }
        let (full, _) = ui.allocate_exact_size(requested, Sense::hover());
        if !valid_rect(full) {
            return FrameOutput::default();
        }
        ui.painter().rect_filled(
            full,
            CornerRadius::ZERO,
            ChromePalette::for_course(player.course()).ground,
        );

        let started = player.state().started;
        let settings = &player.effective_player();
        let show_bar = settings.show_bar;
        if !show_bar {
            self.drawer_open = false;
            self.speed_open = false;
            self.caption_menu_open = false;
        }
        let show_menu = settings.menu_available() && started;
        let show_nav = settings.nav_available() && started;
        // The sidebar layout keeps the menu open in a column at the left once
        // the course runs; the strip then has no menu button.
        let logical_opt = self
            .layout_size
            .filter(|s| s.x.is_finite() && s.y.is_finite() && s.x > 0.0 && s.y > 0.0);
        let logical = logical_opt.unwrap_or(full.size());
        let docked = layout_docks_sidebar(settings.layout, logical)
            && show_bar
            && show_menu
            && !self.ended
            && !(self.awaiting_start && !self.ended);
        if docked {
            self.drawer_open = false;
        }
        let dock_width = match logical_opt {
            Some(log) if full.width() < log.x => {
                let scale = (full.width() / log.x).clamp(0.25, 1.0);
                (DRAWER_WIDTH * scale).min(full.width() * 0.45)
            }
            _ => DRAWER_WIDTH,
        };
        let rtl = player_is_rtl(player);
        let dock = drawer_rect_with_width(full, 1.0, dock_width, rtl);
        let stage = if docked {
            if rtl {
                Rect::from_min_max(full.min, Pos2::new(dock.left(), full.bottom()))
            } else {
                Rect::from_min_max(Pos2::new(dock.right(), full.top()), full.max)
            }
        } else {
            full
        };
        let strip_menu = show_menu && !docked;
        let now = ui.input(|i| i.time);
        let dt = if self.initialized {
            (now - self.last_time).clamp(0.0, 0.1) as f32
        } else {
            0.0
        };
        if !self.initialized {
            self.last_activity = now;
            self.initialized = true;
        }
        self.last_time = now;

        // The dismiss button leads the focus list while the banner is showing,
        // from the same state the banner below is drawn from.
        let notice_showing = self.showing_notice().is_some();
        self.focus.set_notice_visible(notice_showing);

        let mut media = media;
        let gated = self.awaiting_start && !self.ended;
        // Enter or Space on the gate starts the course; take the keys before
        // anything else can read them.
        let start_key = gated
            && ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Space)
            });
        let logo = if self.ended || gated || !show_bar {
            None
        } else {
            logo_texture(ui, player, media.as_mut())
        };
        let cover = if gated {
            cover_texture(ui, player, media.as_mut(), full)
        } else {
            None
        };
        let layout = if self.ended || gated || !show_bar {
            None
        } else {
            strip_layout(
                ui,
                player,
                stage,
                &StripOptions {
                    show_menu: strip_menu,
                    show_nav,
                    can_speed: self.can_speed,
                    can_fullscreen: self.can_fullscreen,
                    logo_size: logo.as_ref().map(|(_, size)| *size),
                },
            )
        };
        self.last_logo = layout.as_ref().and_then(|l| l.logo);
        let slide_id = player.current_slide().map(|slide| slide.id.clone());
        if self.seek_drag_slide != slide_id {
            self.seek_drag = None;
            self.seek_drag_slide = slide_id;
        }
        let mut visibility = layout
            .as_ref()
            .map_or(ChromeVisibility::none(), |l| l.visible);
        visibility.can_restart = self.can_restart;
        visibility.docked_menu = docked;
        self.focus.set_chrome_visibility(visibility);
        self.last_chrome.clear();
        if let Some(layout) = &layout {
            for (button, rect) in [
                (crate::focus::ChromeButton::PlayPause, layout.play),
                (crate::focus::ChromeButton::Replay, layout.replay),
                (crate::focus::ChromeButton::Seek, layout.seek),
                (crate::focus::ChromeButton::Mute, layout.volume),
                (crate::focus::ChromeButton::Volume, layout.volume_slider),
                (
                    crate::focus::ChromeButton::CaptionStyle,
                    layout.caption_style,
                ),
                (crate::focus::ChromeButton::Captions, layout.captions),
                (crate::focus::ChromeButton::Speed, layout.speed),
                (crate::focus::ChromeButton::Outline, layout.outline),
                (crate::focus::ChromeButton::Previous, layout.previous),
                (crate::focus::ChromeButton::Next, layout.next),
                (crate::focus::ChromeButton::Submit, layout.submit),
                (crate::focus::ChromeButton::Fullscreen, layout.fullscreen),
            ] {
                if let Some(rect) = rect {
                    self.last_chrome.push((button, rect));
                }
            }
        }
        let pointer_hovered = view.hovered_object().map(str::to_owned);
        let previous_hover = self.focus.hovered_object().map(str::to_owned);
        self.focus.set_drawer_view(self.drawer_view.clone());
        if player.dialog_layer_open() {
            self.drawer_open = false;
            self.speed_open = false;
            self.caption_menu_open = false;
        }
        let mut inputs = if gated || self.ended {
            Vec::new()
        } else {
            self.handle_keyboard(ui, player, strip_menu, show_nav)
        };
        // Whether a lightbox was already open before this frame's focus update,
        // which itself notes an opening lightbox.
        let lightbox_was_open = self.focus.lightbox_open();
        // Once the course has ended the card covers the slide and the strip is
        // hidden, so there is nothing left to focus.
        if !self.ended && !gated {
            inputs.extend(self.focus.update_with_captions(
                ui,
                player,
                crate::focus::ChromeOptions {
                    show_nav,
                    show_menu: strip_menu,
                },
                &mut self.drawer_open,
                pointer_hovered.as_deref(),
                &mut self.captions_on,
                &mut self.notice_dismissed,
            ));
            self.drawer_view = self.focus.drawer_view().clone();
            if let Some(request) = self.focus.take_chrome_request() {
                match request {
                    crate::focus::ChromeRequest::ToggleMute => self.toggle_mute(),
                    crate::focus::ChromeRequest::NudgeVolume(delta) => {
                        self.set_volume(self.volume + delta);
                    }
                    crate::focus::ChromeRequest::SetVolume(volume) => self.set_volume(volume),
                    crate::focus::ChromeRequest::ToggleFullscreen => {
                        self.fullscreen_toggle = true;
                    }
                    crate::focus::ChromeRequest::StartOver => {
                        self.restart = true;
                        self.drawer_open = false;
                    }
                    crate::focus::ChromeRequest::FocusGlossarySearch => {
                        self.focus_glossary_search = true;
                    }
                    crate::focus::ChromeRequest::ToggleCaptionMenu => {
                        if self.caption_menu_open {
                            // Activating the button again (a screen reader's click) picks.
                            caption_menu::menu_key(
                                caption_menu::MenuKey::Pick,
                                &mut self.caption_menu_open,
                                &mut self.caption_menu_cursor,
                                &mut self.caption_prefs,
                            );
                        } else {
                            self.caption_menu_open = true;
                            self.caption_menu_cursor =
                                caption_menu::initial_cursor(self.caption_prefs);
                        }
                    }
                }
            }
        }
        if self.caption_menu_open
            && self.focus.keyboard_mode()
            && !matches!(
                self.focus.focused(),
                Some(crate::focus::FocusTarget::Chrome(
                    crate::focus::ChromeButton::CaptionStyle
                ))
            )
        {
            self.caption_menu_open = false;
        }
        // Object focus only matters while the learner is working by keyboard.
        // Report what the runtime does not already know, including clearing it
        // when a pointer press ends keyboard mode or the slide changes.
        let focused_object = match self.focus.focused() {
            Some(crate::focus::FocusTarget::Object(id)) if self.focus.keyboard_mode() => {
                Some(id.clone())
            }
            _ => None,
        };
        if focused_object.as_deref() != player.state().focused_object.as_deref() {
            inputs.insert(
                0,
                Input::FocusChanged {
                    object: focused_object,
                },
            );
        }
        if previous_hover.as_deref() != self.focus.hovered_object()
            && let Some(old) = previous_hover
        {
            view.release_keyboard_hover(&old);
        }
        view.question_focus = self
            .focus
            .keyboard_mode()
            .then(|| self.focus.focused().cloned())
            .flatten();
        view.set_keyboard_hover(self.focus.hovered_object());
        view.set_keyboard_drag(self.focus.drag_visual());
        view.set_keyboard_word_bank_pick(self.focus.word_bank_pick());
        let focused_video_control = match self.focus.focused() {
            Some(crate::focus::FocusTarget::VideoControl { object, control })
                if self.focus.keyboard_mode() =>
            {
                Some((object.clone(), *control))
            }
            _ => None,
        };
        view.set_focused_video_control(focused_video_control);

        let pointer = ui.input(|i| i.pointer.interact_pos());
        let over_strip =
            pointer.is_some_and(|pos| layout.as_ref().is_some_and(|l| l.rect.contains(pos)));
        let focused = strip_has_focus(ui) || self.focus.chrome_focused().is_some();
        if activity(ui) || self.focus.chrome_focused().is_some() {
            self.last_activity = now;
        }
        let strip_target =
            self.update_visibility(dt, now, over_strip, focused, player.player_paused());

        let drawer = drawer_rect(full, self.drawer_progress, rtl);
        let (notice_text, notice_banner) = self.notice_area_layout(ui, player, full);
        let notice_banner_rect = notice_banner.as_ref().map(|l| l.rect);
        let review_text = review_banner_text(player);
        let review_base = match &notice_banner {
            Some(l) => Rect::from_min_max(Pos2::new(full.min.x, l.rect.max.y), full.max),
            None => full,
        };
        let review_banner = review_text
            .as_deref()
            .and_then(|text| notice_layout(ui, review_base, player, text));
        let review_banner_rect = review_banner.as_ref().map(|l| l.rect);
        let slide_area = if !self.overlay_strip
            && let Some(l) = &layout
        {
            let bottom = (l.rect.top() - STRIP_GAP_ABOVE).max(stage.top());
            Rect::from_min_max(stage.min, Pos2::new(stage.max.x, bottom))
        } else {
            stage
        };
        let slide_rect = if valid_rect(slide_area) {
            slide_rect(slide_area, player)
        } else {
            Rect::NOTHING
        };
        self.last_slide_rect = valid_rect(slide_rect).then_some(slide_rect);
        let close_rect = if player.lightbox_open()
            && player.zoomed_object().is_none()
            && player.video_window_object().is_none()
        {
            crate::view::lightbox_box_rect(slide_rect, player.course().slide_size)
                .and_then(crate::view::lightbox_close_rect)
        } else {
            None
        };
        let zoom_close = crate::view::zoom_layout(player, slide_rect).map(|layout| layout.close);
        let video_window_close =
            crate::view::video_window_layout(player, slide_rect).map(|layout| layout.close);

        let (covered, _) = collect_press_covered_rects(
            full,
            dock,
            docked,
            gated,
            self.ended,
            player.zoomed_object().is_some(),
            self.strip_opacity,
            layout.as_ref(),
            self.drawer_progress > 0.01 && show_menu,
            self.speed_open,
            self.caption_menu_open,
            notice_banner_rect,
            review_banner_rect,
            close_rect,
            zoom_close,
            video_window_close,
        );
        view.set_reduced_motion(self.reduced_motion);
        let slide_inputs = show_slide(ui, player, view, media, slide_rect, &covered);
        self.focus.set_video_bars(view.last_video_bars().to_vec());
        // The end card covers the slide, so nothing under it may act.
        if !self.ended {
            inputs.extend(slide_inputs);
        }
        let transform = view.last_transform();
        let focus_transform = if player.lightbox_open() {
            view.lightbox_transform()
        } else {
            transform
        };
        if player.lightbox_open() && !lightbox_was_open {
            let opener = view
                .last_clicked_object()
                .map(|id| crate::focus::FocusTarget::Object(id.to_owned()));
            self.focus.remember_lightbox_opener(opener);
        }
        if let Some(new_id) = player.active_dialog_layer_id()
            && !self.focus.keyboard_mode()
            && self.focus.dialog_opened_this_frame() == Some(new_id)
        {
            let opener = player
                .dialog_click_opener()
                .map(|id| crate::focus::FocusTarget::Object(id.to_owned()));
            self.focus.remember_dialog_opener(new_id, opener);
        }
        // Close button above the box, then the focus ring on top of it.
        self.last_lightbox_close = close_rect;
        if let Some(rect) = close_rect {
            let clicked =
                draw_lightbox_close(ui, player, rect, &self.focus, !player.dialog_layer_open());
            if clicked {
                inputs.push(Input::CloseLightbox);
            }
            self.last_chrome
                .push((crate::focus::ChromeButton::CloseLightbox, rect));
        } else {
            self.last_lightbox_close = None;
        }
        // The enlarged picture's × sits above the picture.
        self.last_zoom_close = zoom_close;
        if let Some(rect) = zoom_close {
            if draw_zoom_close(ui, player, rect, &self.focus) {
                inputs.push(Input::CloseZoom);
            }
            self.last_chrome
                .push((crate::focus::ChromeButton::CloseZoom, rect));
        }
        // The video window's × sits above the video window.
        self.last_video_window_close = video_window_close;
        if let Some(rect) = video_window_close {
            if draw_video_window_close(ui, player, rect, &self.focus) {
                inputs.push(Input::CloseVideoWindow);
            }
            self.last_chrome
                .push((crate::focus::ChromeButton::CloseVideoWindow, rect));
        }
        if !self.ended && !gated {
            self.focus
                .paint(ui, player, view.last_items(), focus_transform.as_ref());
        }
        let caption_rect = self.show_captions(ui, player, layout.as_ref(), slide_rect);
        if !self.ended && !gated && player.answer_required() && !player.dialog_layer_open() {
            self.show_answer_required(
                ui,
                player,
                view,
                slide_rect,
                slide_area,
                notice_banner.as_ref(),
                review_banner.as_ref(),
            );
        } else {
            self.last_answer_required_rect = None;
        }

        if self.ended {
            if self.can_restart {
                self.focus.flush_external_keys(ui);
                if self.focus.take_external_start_over() {
                    self.restart = true;
                }
                if !ui.ctx().text_edit_focused()
                    && !egui::Popup::is_any_open(ui.ctx())
                    && ui.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                            || i.consume_key(egui::Modifiers::NONE, egui::Key::Space)
                    })
                {
                    self.restart = true;
                }
            }
            let accent = parse_color(&player.course().theme.accent)
                .unwrap_or(Color32::from_rgb(0x2F, 0x6F, 0xEB));
            if let Some((layout, clicked)) =
                draw_ended(ui, slide_rect, accent, player.course(), self.can_restart)
            {
                self.last_ended_card = Some(layout.card);
                self.last_ended_heading = Some(layout.heading);
                self.last_ended_small = Some(layout.small);
                if let Some(btn_rect) = layout.start_over {
                    self.last_chrome
                        .push((crate::focus::ChromeButton::StartOver, btn_rect));
                }
                if clicked {
                    self.restart = true;
                }
            } else {
                self.last_ended_card = None;
                self.last_ended_heading = None;
                self.last_ended_small = None;
            }
        }
        let mut start = start_key;
        if gated {
            let accent = parse_color(&player.course().theme.accent)
                .unwrap_or(Color32::from_rgb(0x2F, 0x6F, 0xEB));
            let dim_rect = if valid_rect(slide_rect) {
                slide_rect
            } else {
                full
            };
            let (button, clicked) =
                draw_start_gate(ui, dim_rect, full, cover.as_ref(), accent, player.course());
            self.last_start_button = button;
            start |= clicked;
            // Nothing on the slide or in the chrome runs before the start.
            inputs.clear();
        } else {
            self.last_start_button = None;
        }
        if self.drawer_progress > 0.01 && show_menu {
            draw_scrim(ui, full, drawer, self.drawer_progress, rtl);
        }
        self.last_caption_menu_view = None;
        if let Some(l) = &layout {
            self.last_strip_rect = Some(l.rect);
            if self.strip_opacity > 0.01 {
                draw_strip(
                    ui,
                    player,
                    full,
                    l,
                    self.strip_opacity,
                    &mut self.drawer_open,
                    show_nav,
                    &mut inputs,
                    &self.focus,
                    &mut self.captions_on,
                    &mut self.volume,
                    &mut self.last_volume,
                    &mut self.volume_changed,
                    &mut self.seek_drag,
                    &mut self.speed_open,
                    &mut self.fullscreen_toggle,
                    self.fullscreen,
                    logo.as_ref().map(|(texture, _)| texture),
                    &mut self.caption_menu_open,
                    &mut self.caption_menu_cursor,
                    &mut self.caption_prefs,
                    &mut self.last_caption_menu_view,
                );
            } else {
                self.last_strip_rect = None;
            }
        } else {
            self.last_strip_rect = None;
        }

        if docked {
            // Always open: no close button, no scrim, and pressing outside it
            // leaves it where it is.
            let mut open = true;
            draw_drawer(
                ui,
                player,
                full,
                dock,
                1.0,
                false,
                self.can_restart,
                &mut open,
                &mut self.restart,
                &mut inputs,
                &self.focus,
                &mut self.last_chrome,
                &mut self.drawer_view,
                &mut self.focus_glossary_search,
            );
            let visible = dock.intersect(full);
            self.last_drawer_rect = valid_rect(visible).then_some(visible);
        } else if self.drawer_progress > 0.01 && show_menu {
            let chrome_before = self.last_chrome.len();
            draw_drawer(
                ui,
                player,
                full,
                drawer,
                self.drawer_progress,
                true,
                self.can_restart,
                &mut self.drawer_open,
                &mut self.restart,
                &mut inputs,
                &self.focus,
                &mut self.last_chrome,
                &mut self.drawer_view,
                &mut self.focus_glossary_search,
            );
            // While the drawer slides, report its controls where they will
            // settle, so accessibility rects and automated clicks do not chase
            // a moving target.
            let settled = drawer_rect(full, if self.drawer_open { 1.0 } else { 0.0 }, rtl);
            let dx = settled.left() - drawer.left();
            if dx.abs() > 0.5 && self.drawer_open {
                for (_, rect) in self.last_chrome.iter_mut().skip(chrome_before) {
                    *rect = rect.translate(vec2(dx, 0.0));
                }
                self.last_drawer_rect = Some(settled);
            } else {
                let visible = drawer.intersect(full);
                self.last_drawer_rect = valid_rect(visible).then_some(visible);
            }
        } else {
            self.last_drawer_rect = None;
        }

        if self.drawer_open
            && let Some(pos) = pointer
            && ui.input(|i| i.pointer.any_pressed())
            && !drawer.contains(pos)
            && !layout.as_ref().is_some_and(|l| l.rect.contains(pos))
            && !notice_banner.as_ref().is_some_and(|l| l.rect.contains(pos))
            && !review_banner.as_ref().is_some_and(|l| l.rect.contains(pos))
        {
            self.drawer_open = false;
        }

        self.show_review(ui, player, review_text, review_banner, &mut inputs);
        self.show_notice(ui, player, notice_text, notice_banner);

        let (mut cutouts, hide_all) = collect_press_covered_rects(
            full,
            dock,
            docked,
            gated,
            self.ended,
            player.zoomed_object().is_some(),
            self.strip_opacity,
            layout.as_ref(),
            (self.drawer_progress > 0.01 || self.drawer_open) && show_menu,
            self.speed_open,
            self.caption_menu_open,
            (!self.notice_dismissed)
                .then_some(notice_banner_rect)
                .flatten(),
            review_banner_rect,
            close_rect,
            zoom_close,
            video_window_close,
        );
        if !hide_all {
            if let Some(rect) = caption_rect {
                cutouts.push(rect);
            }
            if let Some(rect) = self.last_answer_required_rect {
                cutouts.push(rect);
            }
            if !self.ended && !gated {
                cutouts.extend_from_slice(self.focus.ring_cutout_rects());
            }
            let mut popup_layers: Vec<(egui::LayerId, Rect)> = Vec::new();
            ui.ctx().memory(|m| {
                for layer_id in m.layer_ids() {
                    if matches!(
                        layer_id.order,
                        egui::Order::Foreground | egui::Order::Tooltip
                    ) && let Some(rect) = m.area_rect(layer_id.id)
                        && valid_rect(rect)
                    {
                        popup_layers.push((layer_id, rect));
                    }
                }
            });
            ui.ctx().graphics(|g| {
                for (layer_id, rect) in &popup_layers {
                    if g.get(*layer_id).is_some_and(|list| !list.is_empty()) {
                        cutouts.push(*rect);
                    }
                }
            });
        }
        self.last_overlays = FrameOverlays { hide_all, cutouts };

        let drawer_target = if self.drawer_open { 1.0 } else { 0.0 };
        let drawer_animating = (self.drawer_progress - drawer_target).abs() > 0.001;
        let strip_animating = self.overlay_strip
            && !self.reduced_motion
            && (self.strip_opacity - strip_target).abs() > 0.001;
        if drawer_animating || strip_animating {
            ui.ctx().request_repaint();
        }

        // Repaint scheduling belongs to the host: the player app and the
        // editor preview already request frames while playback advances,
        // and the loading bar and transition/marker animations request their
        // own. Scheduling a 16 ms repaint here made a paused/loaded player
        // redraw for ever, even when nothing on screen moved.
        let volume = if self.volume_changed {
            self.volume_changed = false;
            Some(self.volume)
        } else {
            None
        };
        let fullscreen_toggle = std::mem::take(&mut self.fullscreen_toggle);
        let restart = std::mem::take(&mut self.restart);
        FrameOutput {
            inputs,
            slide_rect,
            volume,
            fullscreen_toggle,
            restart,
            start,
        }
    }

    /// The notice banner's text and layout for this frame.
    fn notice_area_layout(
        &self,
        ui: &Ui,
        player: &Player<'_>,
        full: Rect,
    ) -> (Option<String>, Option<NoticeLayout>) {
        let notice_text = self.showing_notice().map(str::to_owned);
        let notice_layout = notice_text
            .as_deref()
            .and_then(|text| notice_layout(ui, full, player, text));
        (notice_text, notice_layout)
    }

    /// Paint the notice banner when it is showing, recording its screen rects
    /// for the DOM layer and hiding it for the session when dismissed.
    fn show_notice(
        &mut self,
        ui: &mut Ui,
        player: &Player<'_>,
        notice_text: Option<String>,
        notice_layout: Option<NoticeLayout>,
    ) {
        match (notice_text.as_deref(), notice_layout.as_ref()) {
            (Some(text), Some(l)) => {
                let warning = palette(ui.ctx()).warning;
                if draw_notice(
                    ui,
                    player,
                    l,
                    text,
                    warning,
                    Icon::Warning,
                    "dismiss-notice",
                    &crate::focus::ChromeButton::DismissNotice,
                    player.course().chrome_string("dismissNotice"),
                    &self.focus,
                    true,
                ) {
                    self.notice_dismissed = true;
                }
                self.last_notice_rect = Some(l.rect);
                self.last_chrome
                    .push((crate::focus::ChromeButton::DismissNotice, l.close));
            }
            _ => self.last_notice_rect = None,
        }
    }

    /// Paint the `answerRequired` notice card near the Submit button without
    /// covering any answer rows, recording its rect for tests and accessibility.
    #[allow(clippy::too_many_arguments)]
    fn show_answer_required(
        &mut self,
        ui: &mut Ui,
        player: &Player<'_>,
        view: &SlideView,
        slide_rect: Rect,
        slide_area: Rect,
        notice_banner: Option<&NoticeLayout>,
        review_banner: Option<&NoticeLayout>,
    ) {
        let text = player.course().chrome_string("answerRequired");
        if text.is_empty() || !valid_rect(slide_rect) || !valid_rect(slide_area) {
            self.last_answer_required_rect = None;
            return;
        }
        let safe_top = review_banner
            .or(notice_banner)
            .map_or(slide_area.top(), |b| b.rect.max.y)
            + 8.0;
        let safe_rect = Rect::from_min_max(
            Pos2::new(slide_area.left() + 8.0, safe_top),
            Pos2::new(
                (slide_area.right() - 8.0).max(slide_area.left() + 8.0),
                (slide_area.bottom() - 8.0).max(safe_top),
            ),
        );
        if !valid_rect(safe_rect) {
            self.last_answer_required_rect = None;
            return;
        }
        let Some(t) = view.last_transform() else {
            self.last_answer_required_rect = None;
            return;
        };
        let items = view.last_items();
        let submit_ids: Vec<&str> = player
            .current_slide()
            .map(|slide| {
                slide
                    .triggers
                    .iter()
                    .filter_map(|tr| {
                        if tr.disabled || tr.action != coursecraft_course::Action::SubmitQuestion {
                            return None;
                        }
                        match &tr.when {
                            coursecraft_course::Event::Click { object } => Some(object.as_str()),
                            _ => None,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut submit_rect: Option<Rect> = None;
        let mut answer_rects: Vec<Rect> = Vec::new();
        for item in items {
            if let crate::compose::Hit::Object(id) = &item.hit
                && submit_ids.contains(&id.as_str())
                && submit_rect.is_none()
            {
                submit_rect = Some(t.to_screen_rect(item.rect));
            }
            if matches!(
                item.visual,
                crate::compose::Visual::ChoiceRow { .. }
                    | crate::compose::Visual::FillIn { .. }
                    | crate::compose::Visual::SequenceRow { .. }
                    | crate::compose::Visual::MatchRow { .. }
                    | crate::compose::Visual::WordBankText { .. }
                    | crate::compose::Visual::WordBankBlank { .. }
                    | crate::compose::Visual::WordBankWord { .. }
            ) {
                answer_rects.push(t.to_screen_rect(item.rect));
            }
        }

        let (bar, text_color, _) = bar_colors(player);
        let max_w = (slide_rect.width() - 24.0).clamp(120.0, 360.0);
        let pad_x = 12.0;
        let pad_y = 8.0;
        let icon_w = ICON_TOOLBAR;
        let gap = 8.0;
        let accent_w = 3.0;
        let text_wrap = (max_w - accent_w - pad_x * 2.0 - icon_w - gap).max(40.0);
        let font = FontId::new(SIZE_BODY, FontFamily::Name("inter".into()));
        let galley = crate::text_layout::layout_with_text_language_rtl(
            ui.painter(),
            text.to_owned(),
            font,
            text_color,
            text_wrap,
            player_is_rtl(player),
        );
        let card_w = (accent_w + pad_x * 2.0 + icon_w + gap + galley.size().x)
            .min(max_w)
            .max(100.0)
            .min(safe_rect.width());
        let card_h = (pad_y * 2.0 + galley.size().y.max(icon_w))
            .max(32.0)
            .min(safe_rect.height());
        let card_size = vec2(card_w, card_h);

        let clamp_to_safe = |pos: Pos2| -> Rect {
            let max_x = (safe_rect.right() - card_w).max(safe_rect.left());
            let max_y = (safe_rect.bottom() - card_h).max(safe_rect.top());
            Rect::from_min_size(
                Pos2::new(
                    coursecraft_course::safe_clamp(pos.x, safe_rect.left(), max_x),
                    coursecraft_course::safe_clamp(pos.y, safe_rect.top(), max_y),
                ),
                card_size,
            )
        };

        let mut candidates = Vec::new();
        if let Some(sr) = submit_rect {
            candidates.push(clamp_to_safe(Pos2::new(
                sr.left() - 8.0 - card_w,
                sr.center().y - card_h * 0.5,
            )));
            candidates.push(clamp_to_safe(Pos2::new(
                sr.right() - card_w,
                sr.top() - 8.0 - card_h,
            )));
            candidates.push(clamp_to_safe(Pos2::new(
                sr.right() - card_w,
                sr.bottom() + 8.0,
            )));
            candidates.push(clamp_to_safe(Pos2::new(
                sr.right() + 8.0,
                sr.center().y - card_h * 0.5,
            )));
        }
        candidates.push(clamp_to_safe(Pos2::new(
            safe_rect.left(),
            safe_rect.bottom() - card_h,
        )));
        candidates.push(clamp_to_safe(safe_rect.min));
        candidates.push(clamp_to_safe(Pos2::new(
            safe_rect.right() - card_w,
            safe_rect.top(),
        )));

        let clear_of_answers = |r: Rect| !answer_rects.iter().any(|a| r.intersects(*a));
        let clear_of_submit = |r: Rect| submit_rect.is_none_or(|sr| !r.intersects(sr));
        let card_rect = candidates
            .iter()
            .copied()
            .find(|&r| clear_of_answers(r) && clear_of_submit(r))
            .or_else(|| candidates.iter().copied().find(|&r| clear_of_answers(r)))
            .unwrap_or_else(|| clamp_to_safe(safe_rect.min));

        let warning = palette(ui.ctx()).warning;
        let rtl = player_is_rtl(player);
        let painter = ui.painter().with_clip_rect(card_rect);
        painter.rect_filled(card_rect, CornerRadius::same(6), bar);
        painter.rect_stroke(
            card_rect,
            CornerRadius::same(6),
            Stroke::new(1.0, text_color.linear_multiply(0.22)),
            StrokeKind::Inside,
        );
        // RTL mirrors the card: accent bar and icon at the right, text
        // aligned right.
        let accent_rect = if rtl {
            Rect::from_min_max(
                Pos2::new(card_rect.right() - accent_w, card_rect.top()),
                card_rect.max,
            )
        } else {
            Rect::from_min_max(
                card_rect.min,
                Pos2::new(card_rect.left() + accent_w, card_rect.bottom()),
            )
        };
        painter.rect_filled(
            accent_rect,
            if rtl {
                CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: 6,
                    se: 6,
                }
            } else {
                CornerRadius {
                    nw: 6,
                    sw: 6,
                    ne: 0,
                    se: 0,
                }
            },
            warning,
        );
        let icon_x = if rtl {
            card_rect.right() - accent_w - pad_x - icon_w * 0.5
        } else {
            card_rect.left() + accent_w + pad_x + icon_w * 0.5
        };
        painter.text(
            Pos2::new(icon_x, card_rect.center().y),
            Align2::CENTER_CENTER,
            Icon::Warning.codepoint().to_string(),
            FontId::new(ICON_TOOLBAR, FontFamily::Name("phosphor".into())),
            warning,
        );
        let text_x = if rtl {
            card_rect.right() - accent_w - pad_x - icon_w - gap - galley.size().x
        } else {
            card_rect.left() + accent_w + pad_x + icon_w + gap
        };
        painter.galley(
            Pos2::new(text_x, card_rect.center().y - galley.size().y * 0.5),
            galley,
            text_color,
        );
        self.last_answer_required_rect = Some(card_rect);
    }

    /// Paint the review banner when reviewing, recording its rect for the DOM
    /// layer. It is never dismissible; its button sends `Input::ExitReview`.
    fn show_review(
        &mut self,
        ui: &mut Ui,
        player: &Player<'_>,
        review_text: Option<String>,
        review_layout: Option<NoticeLayout>,
        inputs: &mut Vec<Input>,
    ) {
        match (review_text.as_deref(), review_layout.as_ref()) {
            (Some(text), Some(l)) => {
                let accent = parse_color(&player.course().theme.accent)
                    .unwrap_or(Color32::from_rgb(0x2F, 0x6F, 0xEB));
                if draw_notice(
                    ui,
                    player,
                    l,
                    text,
                    accent,
                    Icon::CheckCircle,
                    "exit-review",
                    &crate::focus::ChromeButton::ExitReview,
                    player.course().chrome_string("exitReview"),
                    &self.focus,
                    !player.dialog_layer_open(),
                ) {
                    inputs.push(Input::ExitReview);
                }
                self.last_review_rect = Some(l.rect);
                self.last_chrome
                    .push((crate::focus::ChromeButton::ExitReview, l.close));
            }
            _ => self.last_review_rect = None,
        }
    }

    fn handle_keyboard(
        &mut self,
        ui: &mut Ui,
        player: &Player<'_>,
        show_menu: bool,
        show_nav: bool,
    ) -> Vec<Input> {
        self.focus.flush_external_keys(ui);
        if ui.ctx().text_edit_focused() || egui::Popup::is_any_open(ui.ctx()) {
            return Vec::new();
        }
        if self.caption_menu_open {
            // The caption menu is modal for the keys it uses.
            let key = ui.input_mut(|i| {
                let none = egui::Modifiers::NONE;
                // Left, Right and M must not turn slides or open the drawer under the menu.
                let swallowed = i.consume_key(none, egui::Key::ArrowLeft)
                    | i.consume_key(none, egui::Key::ArrowRight)
                    | i.consume_key(none, egui::Key::M);
                if swallowed {
                    Some(caption_menu::MenuKey::Swallow)
                } else if i.consume_key(none, egui::Key::ArrowUp) {
                    Some(caption_menu::MenuKey::Up)
                } else if i.consume_key(none, egui::Key::ArrowDown) {
                    Some(caption_menu::MenuKey::Down)
                } else if i.consume_key(none, egui::Key::Enter)
                    || i.consume_key(none, egui::Key::Space)
                {
                    Some(caption_menu::MenuKey::Pick)
                } else if i.consume_key(none, egui::Key::Escape) {
                    Some(caption_menu::MenuKey::Close)
                } else {
                    None
                }
            });
            if let Some(key) = key {
                caption_menu::menu_key(
                    key,
                    &mut self.caption_menu_open,
                    &mut self.caption_menu_cursor,
                    &mut self.caption_prefs,
                );
                return Vec::new();
            }
        }
        // Menu and caption keys are consumed here so a trigger's key forwarding
        // cannot also see them. Escape is left unconsumed when it closes
        // nothing, so the host (for example the editor preview) can use it.
        // `M` and `C` are only taken while they do something; otherwise a slide's
        // `key_pressed` trigger for them still fires.
        let lightbox = player.lightbox_open();
        let dialog_open = player.dialog_layer_open();
        let can_menu = show_menu && !lightbox && !dialog_open;
        let settings = player.effective_player();
        let can_captions = !lightbox
            && !dialog_open
            && settings.show_bar
            && settings.show_captions
            && player
                .current_slide()
                .is_some_and(crate::media_driver::slide_has_captions);
        let (left, right, menu, escape, captions) = ui.input_mut(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                can_menu && i.consume_key(egui::Modifiers::NONE, egui::Key::M),
                i.key_pressed(egui::Key::Escape),
                can_captions && i.consume_key(egui::Modifiers::NONE, egui::Key::C),
            )
        });
        // An enlarged picture or video window is modal over everything, a lightbox included:
        // Escape closes it first, and the arrow keys do nothing behind it.
        if player.zoomed_object().is_some() {
            if escape {
                ui.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
                });
                return vec![Input::CloseZoom];
            }
            return Vec::new();
        }
        if player.video_window_object().is_some() {
            if escape {
                ui.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
                });
                return vec![Input::CloseVideoWindow];
            }
            return Vec::new();
        }
        if dialog_open {
            if escape && player.marker_open().is_none() {
                ui.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
                });
                return vec![Input::KeyPressed {
                    key: "escape".to_owned(),
                }];
            }
            ui.input_mut(|i| {
                if !player.has_key_trigger("m") {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::M);
                }
                if !player.has_key_trigger("c") {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::C);
                }
            });
            return Vec::new();
        }
        if player.lightbox_open() {
            if escape {
                ui.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
                });
                return vec![Input::CloseLightbox];
            }
            return Vec::new();
        }
        if captions && !self.ended {
            self.captions_on = !self.captions_on;
        }
        let left = left && !self.focus.captures_arrow(egui::Key::ArrowLeft);
        let right = right && !self.focus.captures_arrow(egui::Key::ArrowRight);
        if menu && show_menu {
            self.drawer_open = !self.drawer_open;
        }
        if escape && self.drawer_open {
            self.drawer_open = false;
            ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
            });
        }
        if !player.state().started || self.drawer_open {
            return Vec::new();
        }
        let Some(slide) = player.current_slide() else {
            return Vec::new();
        };
        let (is_first, is_last) = player_nav_limits(player, slide.id.as_str());
        let mut inputs = Vec::new();
        let control_focused = self.focus.keyboard_mode() && self.focus.focused().is_some();
        if !self.ended
            && settings.show_bar
            && !control_focused
            && !player.has_key_trigger("space")
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space))
        {
            inputs.extend(crate::chrome::play_pause_inputs(player));
        }
        if show_nav {
            let mut used_left = false;
            let mut used_right = false;
            if left && !is_first {
                inputs.push(Input::Previous);
                used_left = true;
            }
            if right && !is_last && player.can_next() {
                inputs.push(Input::Next);
                used_right = true;
            }
            // Navigation owns the arrow it used; other arrows stay for key triggers
            // and for the focused control.
            if used_left {
                ui.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft);
                });
            }
            if used_right {
                ui.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight);
                });
            }
        }
        // Arrow keys that neither navigation nor a focused control used can
        // drive `key_pressed` triggers.
        for (key, name) in [
            (egui::Key::ArrowUp, "arrow_up"),
            (egui::Key::ArrowDown, "arrow_down"),
            (egui::Key::ArrowLeft, "arrow_left"),
            (egui::Key::ArrowRight, "arrow_right"),
        ] {
            if self.focus.captures_arrow(key) || !player.has_key_trigger(name) {
                continue;
            }
            let count = ui.input_mut(|i| i.count_and_consume_key(egui::Modifiers::NONE, key));
            for _ in 0..count {
                inputs.push(Input::KeyPressed {
                    key: name.to_owned(),
                });
            }
        }
        inputs
    }

    fn show_captions(
        &self,
        ui: &Ui,
        player: &Player<'_>,
        layout: Option<&StripLayout>,
        slide_rect: Rect,
    ) -> Option<Rect> {
        if self.ended || !self.captions_on {
            return None;
        }
        let Some(caption) = &self.caption else {
            return None;
        };
        if caption.dom {
            return None;
        }
        let strip_top = if self.strip_opacity > 0.01 {
            layout.map(|layout| layout.rect.top())
        } else {
            None
        };
        let look = caption_menu::frame_look(player, self.caption_prefs, slide_rect);
        caption_menu::draw_caption(ui, &caption.text, slide_rect, strip_top, &look)
    }

    fn update_visibility(
        &mut self,
        dt: f32,
        now: f64,
        over_strip: bool,
        focused: bool,
        paused: bool,
    ) -> f32 {
        let idle = now - self.last_activity;
        let want_visible = !self.overlay_strip
            || self.reduced_motion
            || self.drawer_open
            || self.speed_open
            || self.caption_menu_open
            || over_strip
            || focused
            || paused
            || idle < AUTO_HIDE_SECONDS;
        let target = if want_visible { 1.0 } else { 0.0 };
        if !self.overlay_strip || self.reduced_motion {
            self.strip_opacity = target;
        } else if dt > 0.0 {
            let step = dt / FADE_SECONDS;
            if self.strip_opacity < target {
                self.strip_opacity = (self.strip_opacity + step).min(1.0);
            } else if self.strip_opacity > target {
                self.strip_opacity = (self.strip_opacity - step).max(0.0);
            }
        }
        let drawer_target = if self.drawer_open { 1.0 } else { 0.0 };
        if self.reduced_motion {
            self.drawer_progress = drawer_target;
        } else if dt > 0.0 {
            let step = dt / DRAWER_SECONDS;
            if self.drawer_progress < drawer_target {
                self.drawer_progress = (self.drawer_progress + step).min(1.0);
            } else if self.drawer_progress > drawer_target {
                self.drawer_progress = (self.drawer_progress - step).max(0.0);
            }
        }
        target
    }
}

fn strip_has_focus(ui: &Ui) -> bool {
    ui.memory(|m| {
        m.focused().is_some_and(|id| {
            [
                "play-pause",
                "replay",
                "seek",
                "mute",
                "volume",
                "captions",
                "caption-style",
                "outline",
                "previous",
                "next",
                "submit",
                "speed",
                "fullscreen",
            ]
            .iter()
            .any(|name| id == strip_id(name))
        })
    })
}

fn strip_id(name: &str) -> Id {
    Id::unique(("coursecraft-player-strip", name))
}

fn activity(ui: &Ui) -> bool {
    ui.input(|i| {
        i.pointer.is_moving()
            || i.pointer.any_pressed()
            || i.events.iter().any(|event| {
                matches!(
                    event,
                    Event::Key { pressed: true, .. }
                        | Event::PointerButton { .. }
                        | Event::PointerMoved(_)
                        | Event::PointerGone
                        | Event::Touch { .. }
                        | Event::MouseMoved(_)
                )
            })
    })
}

fn valid_rect(rect: Rect) -> bool {
    rect.is_positive() && rect.is_finite()
}

/// The review banner's text: the current question's place among the answered
/// questions, its result and its points. `None` when not reviewing.
pub(crate) fn review_banner_text(player: &Player<'_>) -> Option<String> {
    if !player.is_reviewing() {
        return None;
    }
    let slide = player.current_slide()?;
    let question = slide.question.as_ref()?;
    let answer = player.state().answers.get(&slide.id)?;
    let answered: Vec<&coursecraft_course::Slide> = player
        .play_order()
        .iter()
        .copied()
        .filter(|slide| slide.question.is_some() && player.state().answers.contains_key(&slide.id))
        .collect();
    let position = answered
        .iter()
        .position(|candidate| candidate.id == slide.id)?
        .saturating_add(1);
    let total = answered.len();
    let course = player.course();
    let place = fill(
        course.chrome_string("reviewQuestion"),
        &[("n", &position.to_string()), ("total", &total.to_string())],
    );
    let result = if answer.correct {
        course.chrome_string("reviewCorrect")
    } else {
        course.chrome_string("reviewIncorrect")
    };
    let points = fill(
        course.chrome_string("reviewPoints"),
        &[
            ("points", &answer.points.to_string()),
            ("max", &question.max_points().to_string()),
        ],
    );
    Some(format!(
        "{} · {} · {} · {}",
        course.chrome_string("reviewing"),
        place,
        result,
        points
    ))
}

/// Collect every press-blocking chrome rectangle above the slide, and report
/// whether a full-frame overlay covers the entire stage.
#[allow(clippy::too_many_arguments)]
fn collect_press_covered_rects(
    full: Rect,
    dock: Rect,
    docked: bool,
    gated: bool,
    ended: bool,
    zoomed: bool,
    strip_opacity: f32,
    layout: Option<&StripLayout>,
    drawer_active: bool,
    speed_open: bool,
    caption_menu_open: bool,
    notice_rect: Option<Rect>,
    review_rect: Option<Rect>,
    close_rect: Option<Rect>,
    zoom_close: Option<Rect>,
    video_window_close: Option<Rect>,
) -> (Vec<Rect>, bool) {
    let mut covered = Vec::new();
    if strip_opacity > 0.01
        && let Some(l) = layout
    {
        covered.push(l.rect);
    }
    if drawer_active {
        // The scrim covers the whole frame, so nothing reaches the slide.
        covered.push(full);
    }
    if docked {
        covered.push(dock);
    }
    if gated || ended {
        // The gate and the end card cover everything, so nothing reaches the slide.
        covered.push(full);
    }
    if speed_open
        && strip_opacity > 0.01
        && let Some(anchor) = layout.and_then(|l| l.speed)
    {
        // The popup is drawn above the slide; keep its presses off the slide.
        covered.push(speed_popup_rect(full, anchor));
    }
    if caption_menu_open
        && strip_opacity > 0.01
        && let Some(anchor) = layout.and_then(|l| l.caption_style)
    {
        covered.push(caption_menu::menu_rect(full, anchor));
    }
    if let Some(rect) = notice_rect {
        covered.push(rect);
    }
    if let Some(rect) = review_rect {
        covered.push(rect);
    }
    if let Some(rect) = close_rect {
        // The × is drawn above the canvas; keep its press off the box.
        covered.push(rect);
    }
    if let Some(rect) = zoom_close {
        covered.push(rect);
    }
    if let Some(rect) = video_window_close {
        covered.push(rect);
    }
    let hide_all = gated || ended || drawer_active || zoomed;
    (covered, hide_all)
}

/// Screen layout of the notice banner: the whole banner and its close button.
struct NoticeLayout {
    rect: Rect,
    close: Rect,
    rtl: bool,
}

/// Measure the notice banner across the top of the player. The text wraps at
/// the width left over from the icon and the close button, so the banner grows
/// taller on narrow frames.
fn notice_layout(ui: &Ui, full: Rect, player: &Player<'_>, text: &str) -> Option<NoticeLayout> {
    if !valid_rect(full) || text.is_empty() {
        return None;
    }
    let (_, text_color, _) = bar_colors(player);
    let font = FontId::new(SIZE_BODY, FontFamily::Name("inter".into()));
    let rtl = player_is_rtl(player);
    // RTL mirrors the banner: the icon sits at the right, the text aligns
    // right, and the close button moves to the left corner.
    let text_start = if rtl {
        full.right() - NOTICE_PAD - ICON_TOOLBAR - NOTICE_GAP
    } else {
        full.left() + NOTICE_PAD + ICON_TOOLBAR + NOTICE_GAP
    };
    let close_left = if rtl {
        full.left() + NOTICE_PAD
    } else {
        full.right() - NOTICE_PAD - NOTICE_BUTTON
    };
    let wrap_width = if rtl {
        (text_start - NOTICE_GAP - (close_left + NOTICE_BUTTON)).max(1.0)
    } else {
        (close_left - NOTICE_GAP - text_start).max(1.0)
    };
    let galley = crate::text_layout::layout_with_text_language(
        ui.painter(),
        text.to_owned(),
        font,
        text_color,
        wrap_width,
    );
    let text_height = galley.size().y;
    if !text_height.is_finite() {
        return None;
    }
    let content = text_height.max(NOTICE_BUTTON).max(ICON_TOOLBAR).max(1.0);
    let height = (NOTICE_ACCENT + NOTICE_PAD + content + NOTICE_PAD).min(full.height().max(0.0));
    let rect = Rect::from_min_size(full.min, vec2(full.width(), height));
    let close_top = coursecraft_course::safe_clamp(
        full.top() + NOTICE_ACCENT + NOTICE_PAD + (content - NOTICE_BUTTON) * 0.5,
        full.top(),
        (rect.bottom() - NOTICE_BUTTON).max(full.top()),
    );
    let close = Rect::from_min_size(
        Pos2::new(close_left, close_top),
        vec2(NOTICE_BUTTON, NOTICE_BUTTON),
    );
    Some(NoticeLayout { rect, close, rtl })
}

/// Paint a banner: the strip's bar with a coloured rule, an icon, the wrapped
/// text, and a button. Returns whether the button was activated. Only the
/// button takes a pointer.
#[allow(clippy::too_many_arguments)]
fn draw_notice(
    ui: &mut Ui,
    player: &Player<'_>,
    layout: &NoticeLayout,
    text: &str,
    rule_color: Color32,
    icon: Icon,
    button_id: &'static str,
    action: &crate::focus::ChromeButton,
    tooltip: &str,
    focus: &crate::focus::FocusManager,
    enabled: bool,
) -> bool {
    let (bar, text_color, accent) = bar_colors(player);
    let mut child = ui.new_child(UiBuilder::new().max_rect(layout.rect).id_salt(button_id));
    child.set_clip_rect(layout.rect);
    let painter = child.painter();
    painter.rect_filled(layout.rect, CornerRadius::ZERO, bar);
    let rule = Rect::from_min_max(
        layout.rect.min,
        Pos2::new(layout.rect.right(), layout.rect.top() + NOTICE_ACCENT),
    );
    painter.rect_filled(rule, CornerRadius::ZERO, rule_color);

    let content = Rect::from_min_max(
        Pos2::new(layout.rect.left(), layout.rect.top() + NOTICE_ACCENT),
        layout.rect.max,
    );
    let rtl = layout.rtl;
    let text_left = if rtl {
        layout.close.right() + NOTICE_GAP
    } else {
        layout.rect.left() + NOTICE_PAD + ICON_TOOLBAR + NOTICE_GAP
    };
    let text_right = if rtl {
        layout.rect.right() - NOTICE_PAD - ICON_TOOLBAR - NOTICE_GAP
    } else {
        layout.close.left() - NOTICE_GAP
    };
    let wrap_width = (text_right - text_left).max(1.0);
    let font = FontId::new(SIZE_BODY, FontFamily::Name("inter".into()));
    let galley = crate::text_layout::layout_with_text_language_rtl(
        painter,
        text.to_owned(),
        font,
        text_color,
        wrap_width,
        rtl,
    );
    let text_x = if rtl {
        text_right - galley.size().x
    } else {
        text_left
    };
    painter.galley(
        Pos2::new(text_x, content.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
    painter.text(
        Pos2::new(
            if rtl {
                layout.rect.right() - NOTICE_PAD - ICON_TOOLBAR * 0.5
            } else {
                layout.rect.left() + NOTICE_PAD + ICON_TOOLBAR * 0.5
            },
            content.center().y,
        ),
        Align2::CENTER_CENTER,
        icon.codepoint().to_string(),
        FontId::new(ICON_TOOLBAR, FontFamily::Name("phosphor".into())),
        rule_color,
    );
    let activated = button(
        &child,
        layout.close,
        button_id,
        Icon::X,
        text_color,
        enabled,
        None,
        tooltip,
    );
    focus.paint_chrome(&child, layout.close, action, accent, bar);
    activated
}

fn slide_rect(full: Rect, player: &Player<'_>) -> Rect {
    let size = player.course().slide_size;
    let slide_w = size.w as f32;
    let slide_h = size.h as f32;
    if slide_w <= 0.0 || slide_h <= 0.0 || !slide_w.is_finite() || !slide_h.is_finite() {
        return full;
    }
    let slide_aspect = slide_w / slide_h;
    let full_aspect = full.width() / full.height();
    if !slide_aspect.is_finite() || !full_aspect.is_finite() {
        return full;
    }
    if full_aspect > slide_aspect {
        let height = full.height();
        let width = height * slide_aspect;
        Rect::from_center_size(full.center(), vec2(width, height))
    } else {
        let width = full.width();
        let height = width / slide_aspect;
        Rect::from_center_size(full.center(), vec2(width, height))
    }
}

fn show_slide(
    ui: &mut Ui,
    player: &Player<'_>,
    view: &mut SlideView,
    media: Option<(&mut MediaCache, &dyn MediaSource)>,
    rect: Rect,
    covered: &[Rect],
) -> Vec<Input> {
    if !valid_rect(rect) {
        return Vec::new();
    }
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .id_salt("coursecraft-player-slide"),
    );
    child.set_clip_rect(rect);
    view.show_covered(&mut child, player, media, covered)
}

struct StripLayout {
    rect: Rect,
    logo: Option<Rect>,
    play: Option<Rect>,
    replay: Option<Rect>,
    seek: Option<Rect>,
    time: Option<Rect>,
    volume: Option<Rect>,
    volume_slider: Option<Rect>,
    captions: Option<Rect>,
    caption_style: Option<Rect>,
    outline: Option<Rect>,
    title: Option<Rect>,
    counter: Option<Rect>,
    previous: Option<Rect>,
    next: Option<Rect>,
    submit: Option<Rect>,
    speed: Option<Rect>,
    fullscreen: Option<Rect>,
    title_text: String,
    counter_text: String,
    time_text: String,
    can_seek: bool,
    at_end: bool,
    /// The course language is right to left and the strip is mirrored.
    rtl: bool,
    visible: ChromeVisibility,
}

fn measure(ui: &Ui, text: &str, font: &FontId) -> f32 {
    crate::text_layout::layout_with_text_language(
        ui.painter(),
        text.to_owned(),
        font.clone(),
        Color32::WHITE,
        f32::INFINITY,
    )
    .size()
    .x
}

#[allow(clippy::too_many_arguments)]
fn strip_width(
    started: bool,
    show_seekbox: bool,
    show_captions: bool,
    show_caption_style: bool,
    show_menu: bool,
    show_nav: bool,
    show_title: bool,
    show_counter: bool,
    show_volume: bool,
    show_volume_slider: bool,
    show_time: bool,
    show_replay: bool,
    show_speed: bool,
    show_fullscreen: bool,
    submit_width: f32,
    logo_width: f32,
    seek_width: f32,
    title_width: f32,
    counter_width: f32,
    time_width: f32,
) -> f32 {
    let mut widths: Vec<f32> = Vec::new();
    if logo_width > 0.0 {
        widths.push(logo_width);
    }
    if started {
        widths.push(STRIP_BUTTON);
    }
    if started && show_replay {
        widths.push(STRIP_BUTTON);
    }
    if show_seekbox {
        widths.push(seek_width);
    }
    if show_time {
        widths.push(time_width);
    }
    if show_volume {
        widths.push(STRIP_BUTTON);
    }
    if started && show_volume_slider {
        widths.push(VOLUME_SLIDER_WIDTH);
    }
    if show_captions && show_caption_style {
        widths.push(STRIP_BUTTON);
    }
    if show_captions {
        widths.push(STRIP_BUTTON);
    }
    if show_menu {
        widths.push(STRIP_BUTTON);
    }
    if show_title {
        widths.push(title_width);
    }
    if show_counter {
        widths.push(counter_width);
    }
    if show_nav {
        widths.push(STRIP_BUTTON);
        widths.push(STRIP_BUTTON);
    }
    if submit_width > 0.0 {
        widths.push(submit_width);
    }
    if show_speed {
        widths.push(SPEED_BUTTON);
    }
    if show_fullscreen {
        widths.push(STRIP_BUTTON);
    }
    let gaps = widths.len().saturating_sub(1) as f32 * STRIP_GAP;
    2.0 * STRIP_PAD + widths.iter().sum::<f32>() + gaps
}

/// What the host and the frame decided before the strip is laid out.
struct StripOptions {
    show_menu: bool,
    show_nav: bool,
    can_speed: bool,
    can_fullscreen: bool,
    /// The drawn size of the player logo, once its picture has loaded.
    logo_size: Option<Vec2>,
}

fn strip_layout(
    ui: &Ui,
    player: &Player<'_>,
    full: Rect,
    options: &StripOptions,
) -> Option<StripLayout> {
    let StripOptions {
        mut show_menu,
        mut show_nav,
        can_speed,
        can_fullscreen,
        mut logo_size,
    } = *options;
    let settings = player.effective_player();
    let max_width = full.width() - 2.0 * STRIP_MARGIN;
    if max_width < STRIP_HEIGHT || full.height() < STRIP_HEIGHT {
        return None;
    }
    let slide = player.current_slide()?;
    let total = player.play_order().len();
    let index = player.slide_position(&slide.id)?;
    let started = player.state().started;
    let mut show_seekbox = settings.seekbar_available() && started;
    let info = player.seek_info();
    let title_text = player.display_text(&slide.title);
    let counter_text = format!("{} / {}", index.saturating_add(1), total);
    let shown_ms = if info.duration_ms > 0 {
        info.elapsed_ms.min(info.duration_ms)
    } else {
        info.elapsed_ms
    };
    let time_text = format!("{} / {}", format_ms(shown_ms), format_ms(info.duration_ms));

    let title_font = FontId::new(SIZE_BODY, FontFamily::Name("inter".into()));
    let counter_font = FontId::new(SIZE_BODY, FontFamily::Name("inter".into()));
    let time_font = FontId::new(SIZE_MONO, FontFamily::Monospace);
    let title_width = measure(ui, &title_text, &title_font).min(TITLE_MAX);
    let counter_width = measure(ui, &counter_text, &counter_font);
    let widest_time = format!(
        "{} / {}",
        format_ms(info.duration_ms),
        format_ms(info.duration_ms)
    );
    let time_width = measure(ui, &widest_time, &time_font);
    let mut show_captions =
        settings.show_captions && crate::media_driver::slide_has_captions(slide);
    let mut show_volume = settings.show_volume && started;

    // Submit keeps its place while anything else can go: without it the
    // learner could not answer.
    let submit_text = course_submit_label(player);
    let submit_width = if settings.submit_available() && started {
        (measure(ui, submit_text, &title_font).min(SUBMIT_TEXT_MAX) + 2.0 * SUBMIT_PAD)
            .max(STRIP_BUTTON)
    } else {
        0.0
    };

    let mut show_title = settings.show_title;
    let mut show_counter = true;
    let mut show_volume_slider = show_volume;
    let mut show_time = show_seekbox;
    let mut show_replay = started;
    let mut show_caption_style = show_captions;
    let mut show_speed = can_speed && started && settings.show_speed;
    let mut show_fullscreen = can_fullscreen && started && settings.show_fullscreen;

    loop {
        let logo_width = logo_size.map_or(0.0, |size| size.x);
        let seek_width = if show_seekbox { SEEK_MIN } else { 0.0 };
        let needed = strip_width(
            started,
            show_seekbox,
            show_captions,
            show_caption_style,
            show_menu,
            show_nav,
            show_title,
            show_counter,
            show_volume,
            show_volume_slider,
            show_time,
            show_replay,
            show_speed,
            show_fullscreen,
            submit_width,
            logo_width,
            seek_width,
            title_width,
            counter_width,
            time_width,
        );
        if needed <= max_width {
            break;
        }
        let dropped = [
            &mut show_title,
            &mut show_counter,
            &mut show_speed,
            &mut show_fullscreen,
            &mut show_volume_slider,
            &mut show_time,
            &mut show_caption_style,
            &mut show_replay,
            &mut show_captions,
            &mut show_volume,
            &mut show_seekbox,
            &mut show_menu,
            &mut show_nav,
        ]
        .into_iter()
        .find(|flag| **flag);
        if let Some(flag) = dropped {
            *flag = false;
        } else if logo_size.is_some() {
            logo_size = None;
        } else {
            return None;
        }
    }
    let logo_width = logo_size.map_or(0.0, |size| size.x);

    let fixed_without_seek = strip_width(
        started,
        true,
        show_captions,
        show_caption_style,
        show_menu,
        show_nav,
        show_title,
        show_counter,
        show_volume,
        show_volume_slider,
        show_time,
        show_replay,
        show_speed,
        show_fullscreen,
        submit_width,
        logo_width,
        0.0,
        title_width,
        counter_width,
        time_width,
    );
    let seek_width = if show_seekbox {
        (max_width - fixed_without_seek).max(SEEK_MIN)
    } else {
        0.0
    };
    let content_width = strip_width(
        started,
        show_seekbox,
        show_captions,
        show_caption_style,
        show_menu,
        show_nav,
        show_title,
        show_counter,
        show_volume,
        show_volume_slider,
        show_time,
        show_replay,
        show_speed,
        show_fullscreen,
        submit_width,
        logo_width,
        seek_width,
        title_width,
        counter_width,
        time_width,
    );
    let width = if show_seekbox {
        max_width
    } else {
        content_width.min(max_width).max(STRIP_HEIGHT)
    };
    let y = (full.bottom() - STRIP_MARGIN - STRIP_HEIGHT).max(full.top());
    let rect = Rect::from_min_size(
        Pos2::new(full.center().x - width * 0.5, y),
        vec2(width, STRIP_HEIGHT),
    );

    let mut x = rect.left() + STRIP_PAD;
    let mut place = |item_width: f32| {
        let at = Rect::from_min_size(Pos2::new(x, rect.top()), vec2(item_width, STRIP_HEIGHT));
        x += item_width + STRIP_GAP;
        at
    };
    let logo = logo_size.map(|size| {
        let at = place(size.x);
        Rect::from_center_size(at.center(), size)
    });
    let play = started.then(|| place(STRIP_BUTTON));
    let replay = (started && show_replay).then(|| place(STRIP_BUTTON));
    let seek = show_seekbox.then(|| place(seek_width));
    let time = (show_seekbox && show_time).then(|| place(time_width));
    let volume = show_volume.then(|| place(STRIP_BUTTON));
    let volume_slider = (started && show_volume_slider).then(|| place(VOLUME_SLIDER_WIDTH));
    let caption_style = (show_captions && show_caption_style).then(|| place(STRIP_BUTTON));
    let captions = show_captions.then(|| place(STRIP_BUTTON));
    let speed = show_speed.then(|| place(SPEED_BUTTON));
    let outline = show_menu.then(|| place(STRIP_BUTTON));
    let title = show_title.then(|| place(title_width));
    let counter = show_counter.then(|| place(counter_width));
    let previous = show_nav.then(|| place(STRIP_BUTTON));
    let next = show_nav.then(|| place(STRIP_BUTTON));
    let submit = (submit_width > 0.0).then(|| place(submit_width));
    let fullscreen = show_fullscreen.then(|| place(STRIP_BUTTON));
    // A right-to-left course reads the strip from the right: every control
    // mirrors inside the strip, so Play starts at the right edge, Next sits
    // left of Previous, and the seek bar's start edge is its right edge.
    // Keyboard meanings do not change (see draw_secondary_controls).
    let rtl = player_is_rtl(player);
    let (
        logo,
        play,
        replay,
        seek,
        time,
        volume,
        volume_slider,
        caption_style,
        captions,
        speed,
        outline,
        title,
        counter,
        previous,
        next,
        submit,
        fullscreen,
    ) = if rtl {
        let mirror = |r: Option<Rect>| r.map(|item| mirror_rect_x(item, rect));
        (
            mirror(logo),
            mirror(play),
            mirror(replay),
            mirror(seek),
            mirror(time),
            mirror(volume),
            mirror(volume_slider),
            mirror(caption_style),
            mirror(captions),
            mirror(speed),
            mirror(outline),
            mirror(title),
            mirror(counter),
            mirror(previous),
            mirror(next),
            mirror(submit),
            mirror(fullscreen),
        )
    } else {
        (
            logo,
            play,
            replay,
            seek,
            time,
            volume,
            volume_slider,
            caption_style,
            captions,
            speed,
            outline,
            title,
            counter,
            previous,
            next,
            submit,
            fullscreen,
        )
    };

    let visible = ChromeVisibility {
        play: play.is_some(),
        replay: replay.is_some(),
        seek: seek.is_some(),
        volume: volume.is_some(),
        volume_slider: volume_slider.is_some(),
        captions: captions.is_some(),
        caption_style: caption_style.is_some(),
        outline: outline.is_some(),
        previous: previous.is_some(),
        next: next.is_some(),
        submit: submit.is_some(),
        speed: speed.is_some(),
        fullscreen: fullscreen.is_some(),
        can_restart: false,
        docked_menu: false,
    };

    Some(StripLayout {
        rect,
        logo,
        play,
        replay,
        seek,
        time,
        volume,
        volume_slider,
        captions,
        caption_style,
        outline,
        title,
        counter,
        previous,
        next,
        submit,
        speed,
        fullscreen,
        title_text,
        counter_text,
        time_text,
        can_seek: show_seekbox && info.seek_allowed && info.duration_ms > 0,
        rtl,
        at_end: at_slide_end(player),
        visible,
    })
}

fn course_submit_label<'p>(player: &'p Player<'_>) -> &'p str {
    player.course().chrome_string("submit")
}

/// The Submit button: the course accent with the label in it, faded while
/// something sits over the question.
fn draw_submit(
    ui: &Ui,
    player: &Player<'_>,
    rect: Rect,
    rtl: bool,
    accent: Color32,
    inputs: &mut Vec<Input>,
) {
    let enabled = player.can_submit();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui
        .interact(rect, strip_id("submit"), sense)
        .on_hover_text(player.course().chrome_string("submitTooltip"));
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    let fill = if !enabled {
        accent.gamma_multiply(0.4)
    } else if resp.hovered() || resp.is_pointer_button_down_on() {
        accent.lerp_to_gamma(contrasting_fg(accent), 0.12)
    } else {
        accent
    };
    // A little shorter than the strip, so it reads as a button on it.
    let pill = rect.shrink2(vec2(
        0.0,
        (rect.height() - STRIP_BUTTON).max(0.0) * 0.5 + 2.0,
    ));
    ui.painter().rect_filled(pill, CornerRadius::same(8), fill);
    let fg = contrasting_fg(accent);
    let fg = if enabled { fg } else { fg.gamma_multiply(0.6) };
    paint_truncated_text(
        ui.painter(),
        pill.center(),
        Align2::CENTER_CENTER,
        rtl,
        course_submit_label(player),
        FontId::new(SIZE_BODY, FontFamily::Name("inter".into())),
        fg,
        (rect.width() - 2.0 * SUBMIT_PAD).max(0.0) + 1.0,
        None,
    );
    if resp.clicked() && enabled {
        resp.request_focus();
        inputs.push(Input::Submit);
    }
}

/// The tallest the logo is drawn, and the widest, in points.
const LOGO_MAX_HEIGHT: f32 = 28.0;
const LOGO_MAX_WIDTH: f32 = 120.0;

/// The logo's texture and its drawn size (at most 28 pt high, aspect kept),
/// once the picture has loaded. `None` while loading, when it failed, or when
/// the course has no logo.
fn logo_texture(
    ui: &Ui,
    player: &Player<'_>,
    media: Option<&mut (&mut MediaCache, &dyn MediaSource)>,
) -> Option<(TextureHandle, Vec2)> {
    let src = player
        .course()
        .player
        .logo
        .as_deref()
        .filter(|s| !s.is_empty())?;
    let (cache, source) = media?;
    let target = (LOGO_MAX_WIDTH as u32 * 2, LOGO_MAX_HEIGHT as u32 * 2);
    match cache.texture_for(ui.ctx(), src, *source, target) {
        crate::media::MediaView::Ready { texture, size } => {
            let (w, h) = (size[0] as f32, size[1] as f32);
            if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
                return None;
            }
            let height = h.min(LOGO_MAX_HEIGHT);
            let width = (w * height / h).min(LOGO_MAX_WIDTH);
            let height = (h * width / w).min(LOGO_MAX_HEIGHT);
            Some((texture.clone(), vec2(width, height)))
        }
        _ => None,
    }
}

/// The largest side, in pixels, the course image is decoded at.
const COVER_MAX_SIDE: f32 = 2048.0;

/// The course image's texture and its pixel size, once the picture has
/// loaded. `None` while loading, when it failed, or when the course has none.
fn cover_texture(
    ui: &Ui,
    player: &Player<'_>,
    media: Option<&mut (&mut MediaCache, &dyn MediaSource)>,
    full: Rect,
) -> Option<(TextureHandle, Vec2)> {
    let src = player
        .course()
        .player
        .cover
        .as_deref()
        .filter(|s| !s.is_empty())?;
    let (cache, source) = media?;
    let ppp = ui.ctx().pixels_per_point();
    let side = |v: f32| (v * ppp).clamp(1.0, COVER_MAX_SIDE) as u32;
    let target = (side(full.width()), side(full.height()));
    match cache.texture_for(ui.ctx(), src, *source, target) {
        crate::media::MediaView::Ready { texture, size } => {
            let (w, h) = (size[0] as f32, size[1] as f32);
            if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
                return None;
            }
            Some((texture.clone(), vec2(w, h)))
        }
        _ => None,
    }
}

/// The texture coordinates that fill an area of size `area` with a picture
/// of size `picture`, cropping the overflow evenly and keeping the aspect.
fn cover_uv(picture: Vec2, area: Vec2) -> Rect {
    let full_uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    if picture.x <= 0.0 || picture.y <= 0.0 || area.x <= 0.0 || area.y <= 0.0 {
        return full_uv;
    }
    let picture_ratio = picture.x / picture.y;
    let area_ratio = area.x / area.y;
    if !picture_ratio.is_finite() || !area_ratio.is_finite() {
        return full_uv;
    }
    if picture_ratio > area_ratio {
        let w = area_ratio / picture_ratio;
        let x = (1.0 - w) * 0.5;
        Rect::from_min_max(Pos2::new(x, 0.0), Pos2::new(x + w, 1.0))
    } else {
        let h = picture_ratio / area_ratio;
        let y = (1.0 - h) * 0.5;
        Rect::from_min_max(Pos2::new(0.0, y), Pos2::new(1.0, y + h))
    }
}

fn contrasting_fg(bg: Color32) -> Color32 {
    let dark = Color32::from_rgb(0x1D, 0x1D, 0x1F);
    if crate::design::contrast_ratio(Color32::WHITE, bg) >= crate::design::contrast_ratio(dark, bg)
    {
        Color32::WHITE
    } else {
        dark
    }
}

/// Ensure `accent` has at least 3.0:1 contrast against a dark surface `bg`
/// (for icons and checkmarks on `DRAWER_BG` and `ENDED_CARD_FILL`).
fn accent_on(accent: Color32, bg: Color32) -> Color32 {
    if crate::design::contrast_ratio(accent, bg) >= 3.0 {
        return accent;
    }
    // Lighten towards white on a dark ground, darken towards black on a light one.
    let target = if crate::design::contrast_ratio(Color32::WHITE, bg) >= 3.0 {
        255.0
    } else {
        0.0
    };
    let [ar, ag, ab, _] = accent.to_srgba_unmultiplied();
    for step in 1..=8 {
        let t = step as f32 / 8.0;
        let candidate = Color32::from_rgb(
            (f32::from(ar) + (target - f32::from(ar)) * t).round() as u8,
            (f32::from(ag) + (target - f32::from(ag)) * t).round() as u8,
            (f32::from(ab) + (target - f32::from(ab)) * t).round() as u8,
        );
        if crate::design::contrast_ratio(candidate, bg) >= 3.0 {
            return candidate;
        }
    }
    if target > 0.0 {
        Color32::from_rgb(0xE8, 0xEA, 0xED)
    } else {
        Color32::from_rgb(0x1D, 0x1D, 0x1F)
    }
}

fn dim_text_color(text: Color32, bar: Color32) -> Color32 {
    let [tr, tg, tb, _] = text.to_srgba_unmultiplied();
    let [br, bg, bb, _] = bar.to_srgba_unmultiplied();
    let bar_opaque = Color32::from_rgb(br, bg, bb);
    for alpha in [0x88u8, 0xA8, 0xC8, 0xFF] {
        let a = f32::from(alpha) / 255.0;
        let blended = Color32::from_rgb(
            (f32::from(tr) * a + f32::from(br) * (1.0 - a)).round() as u8,
            (f32::from(tg) * a + f32::from(bg) * (1.0 - a)).round() as u8,
            (f32::from(tb) * a + f32::from(bb) * (1.0 - a)).round() as u8,
        );
        if crate::design::contrast_ratio(blended, bar_opaque) >= 3.2 {
            return Color32::from_rgba_unmultiplied(tr, tg, tb, alpha);
        }
    }
    text
}

#[allow(clippy::too_many_arguments)]
fn paint_truncated_text(
    painter: &egui::Painter,
    pos: Pos2,
    align: Align2,
    rtl: bool,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
    resp: Option<&egui::Response>,
) {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat::simple(font, color),
    );
    job.language = crate::text_layout::text_language(painter.ctx());
    if rtl {
        job.direction = egui::epaint::text::TextDirection::RightToLeft;
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(0.0));
    let galley = painter.layout_job(job);
    let truncated = galley.text() != text;
    let size = galley.size();
    let top_left = match align {
        Align2::LEFT_CENTER => Pos2::new(pos.x, pos.y - size.y * 0.5),
        Align2::CENTER_CENTER => Pos2::new(pos.x - size.x * 0.5, pos.y - size.y * 0.5),
        Align2::RIGHT_CENTER => Pos2::new(pos.x - size.x, pos.y - size.y * 0.5),
        _ => pos,
    };
    painter.galley(top_left, galley, color);
    if truncated && let Some(resp) = resp {
        resp.clone().on_hover_text(text);
    }
}

/// A wrapping label for drawer panels (transcript, glossary definition):
/// in a right-to-left course the wrapped text aligns to the right edge with
/// the course language and direction; otherwise the plain egui label is used,
/// exactly as before.
#[allow(clippy::too_many_arguments)]
fn paint_wrapped_panel_text(ui: &mut Ui, text: &str, font: FontId, color: Color32, rtl: bool) {
    if !rtl {
        ui.add(egui::Label::new(RichText::new(text).font(font).color(color)).wrap());
        return;
    }
    let width = ui.available_width().max(1.0);
    let galley = crate::text_layout::layout_with_text_language_rtl(
        ui.painter(),
        text.to_owned(),
        font,
        color,
        width,
        true,
    );
    let height = galley.size().y.max(1.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let x = rect.right() - galley.size().x;
    ui.painter().galley(Pos2::new(x, rect.top()), galley, color);
}

pub(crate) fn bar_colors(player: &Player<'_>) -> (Color32, Color32, Color32) {
    let theme = &player.course().theme;
    let bar = parse_color(&theme.player.bar).unwrap_or(DEFAULT_BAR_COLOR);
    let alpha = if bar.a() < 255 { bar.a() } else { 0xE6 };
    let bar = Color32::from_rgba_unmultiplied(bar.r(), bar.g(), bar.b(), alpha);
    let text = parse_color(&theme.player.bar_text).unwrap_or(DEFAULT_BAR_TEXT_COLOR);
    let accent = parse_color(&theme.accent).unwrap_or(Color32::from_rgb(0x2F, 0x6F, 0xEB));
    (bar, text, accent)
}

#[allow(clippy::too_many_arguments)]
fn draw_strip(
    ui: &mut Ui,
    player: &Player<'_>,
    full: Rect,
    layout: &StripLayout,
    opacity: f32,
    drawer_open: &mut bool,
    show_nav: bool,
    inputs: &mut Vec<Input>,
    focus: &crate::focus::FocusManager,
    captions_on: &mut bool,
    volume: &mut f32,
    last_volume: &mut f32,
    volume_changed: &mut bool,
    seek_drag: &mut Option<u32>,
    speed_open: &mut bool,
    fullscreen_toggle: &mut bool,
    fullscreen_on: bool,
    logo: Option<&TextureHandle>,
    caption_menu_open: &mut bool,
    caption_menu_cursor: &mut usize,
    caption_prefs: &mut CaptionPrefs,
    last_caption_menu_view: &mut Option<CaptionMenuView>,
) {
    let (bar, text, accent) = bar_colors(player);
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(layout.rect)
            .id_salt("coursecraft-player-strip"),
    );
    child.multiply_opacity(opacity);
    // The shadow must not be clipped to the strip rect, or it paints a hard-edged
    // rectangle that spills past the rounded corners.
    let painter = child.painter().clone();
    let shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(0x66),
    };
    painter.add(shadow.as_shape(layout.rect, CornerRadius::same(STRIP_RADIUS)));
    painter.rect_filled(layout.rect, CornerRadius::same(STRIP_RADIUS), bar);

    if opacity > 0.05 {
        if let (Some(rect), Some(texture)) = (layout.logo, logo) {
            // Decorative: no label, no focus, no access node.
            child.painter().image(
                texture.id(),
                rect,
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        let paused = player.player_paused();
        let secondary = Color32::from_rgba_unmultiplied(text.r(), text.g(), text.b(), 0x99);
        let dim = dim_text_color(text, bar);
        let chrome_enabled = !player.dialog_layer_open();

        if let Some(rect) = layout.play {
            let (icon, tooltip) = if layout.at_end || paused {
                (Icon::Play, player.course().chrome_string("playTooltip"))
            } else {
                (Icon::Pause, player.course().chrome_string("pauseTooltip"))
            };
            if button(
                &child,
                rect,
                "play-pause",
                icon,
                text,
                chrome_enabled,
                None,
                tooltip,
            ) {
                inputs.extend(play_pause_inputs(player));
            }
            focus.paint_chrome(
                &child,
                rect,
                &crate::focus::ChromeButton::PlayPause,
                accent,
                bar,
            );
        }

        if let Some(rect) = layout.replay
            && button(
                &child,
                rect,
                "replay",
                Icon::ArrowCounterClockwise,
                text,
                chrome_enabled,
                None,
                player.course().chrome_string("replaySlide"),
            )
        {
            inputs.extend(replay_inputs(player));
        }
        if let Some(rect) = layout.replay {
            focus.paint_chrome(
                &child,
                rect,
                &crate::focus::ChromeButton::Replay,
                accent,
                bar,
            );
        }

        if let Some(rect) = layout.seek {
            draw_seek_bar(
                &child, player, layout, rect, seek_drag, inputs, focus, text, accent, dim, bar,
            );
        }

        if let Some(rect) = layout.time {
            let color = if layout.can_seek { secondary } else { dim };
            let (pos, align) = if layout.rtl {
                (
                    Pos2::new(rect.right(), rect.center().y),
                    Align2::RIGHT_CENTER,
                )
            } else {
                (Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER)
            };
            painter_with(&child, layout.rect).text(
                pos,
                align,
                &layout.time_text,
                FontId::new(SIZE_MONO, FontFamily::Monospace),
                color,
            );
        }

        if let Some(rect) = layout.volume {
            let muted = *volume <= 0.0;
            let icon = if muted {
                Icon::SpeakerSlash
            } else if *volume < 0.5 {
                Icon::SpeakerLow
            } else {
                Icon::SpeakerHigh
            };
            let tooltip = if muted {
                player.course().chrome_string("unmute")
            } else {
                player.course().chrome_string("mute")
            };
            if button(
                &child,
                rect,
                "mute",
                icon,
                text,
                chrome_enabled,
                None,
                tooltip,
            ) {
                toggle_volume(volume, last_volume, volume_changed);
            }
            focus.paint_chrome(&child, rect, &crate::focus::ChromeButton::Mute, accent, bar);
        }

        if let Some(rect) = layout.volume_slider {
            let sense = if chrome_enabled {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            };
            let response = child.interact(rect, strip_id("volume"), sense);
            let response = if chrome_enabled {
                response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(player.course().chrome_string("volume"))
            } else {
                response
            };
            if chrome_enabled
                && let Some(pos) = response.interact_pointer_pos()
                && (response.is_pointer_button_down_on()
                    || response.dragged()
                    || response.clicked())
            {
                let value =
                    slider_value_rtl(rect, pos.x, 0.0, 1.0, VOLUME_HANDLE_HOVER, layout.rtl);
                set_volume_value(volume, last_volume, value, volume_changed);
            }
            let hovered =
                chrome_enabled && (response.hovered() || response.is_pointer_button_down_on());
            draw_slider(
                &child,
                rect,
                *volume,
                hovered,
                text,
                accent,
                VOLUME_TRACK,
                VOLUME_HANDLE,
                VOLUME_HANDLE_HOVER,
                layout.rtl,
            );
            focus.paint_chrome(
                &child,
                rect,
                &crate::focus::ChromeButton::Volume,
                accent,
                bar,
            );
        }

        draw_secondary_controls(
            &child,
            player,
            layout,
            drawer_open,
            show_nav,
            inputs,
            focus,
            captions_on,
            text,
            accent,
            secondary,
            bar,
        );
        draw_speed_and_fullscreen(
            &child,
            player,
            full,
            layout,
            speed_open,
            fullscreen_toggle,
            fullscreen_on,
            inputs,
            focus,
            text,
            accent,
            bar,
        );
        draw_caption_style(
            &child,
            player,
            full,
            layout,
            focus,
            caption_menu_open,
            caption_menu_cursor,
            caption_prefs,
            last_caption_menu_view,
            text,
            accent,
            bar,
        );
    }
}

/// The "Aa" caption style button and its menu.
#[allow(clippy::too_many_arguments)]
fn draw_caption_style(
    ui: &Ui,
    player: &Player<'_>,
    full: Rect,
    layout: &StripLayout,
    focus: &crate::focus::FocusManager,
    open: &mut bool,
    cursor: &mut usize,
    prefs: &mut CaptionPrefs,
    last_menu_view: &mut Option<CaptionMenuView>,
    text: Color32,
    accent: Color32,
    bar: Color32,
) {
    let Some(rect) = layout.caption_style else {
        *open = false;
        *last_menu_view = None;
        return;
    };
    let course = player.course();
    let chrome_enabled = !player.dialog_layer_open();
    let was_open = *open && chrome_enabled;
    if button(
        ui,
        rect,
        "caption-style",
        Icon::TextAa,
        if was_open {
            contrasting_fg(accent)
        } else {
            text
        },
        chrome_enabled,
        was_open.then_some(accent),
        course.chrome_string("captionStyle"),
    ) {
        *open = !*open;
        if *open {
            *cursor = caption_menu::initial_cursor(*prefs);
        }
    }
    focus.paint_chrome(
        ui,
        rect,
        &crate::focus::ChromeButton::CaptionStyle,
        accent,
        bar,
    );
    if *open && chrome_enabled {
        let _ = caption_menu::draw_caption_menu(
            ui,
            player,
            full,
            rect,
            prefs,
            open,
            cursor,
            focus.keyboard_mode(),
            text,
            accent,
            bar,
        );
        if *open {
            let popup = caption_menu::menu_rect(full, rect);
            let fg = contrasting_fg(accent);
            *last_menu_view = Some(CaptionMenuView {
                rect: popup,
                prefs: *prefs,
                cursor: *cursor,
                keyboard: focus.keyboard_mode(),
                bar: [bar.r(), bar.g(), bar.b(), bar.a()],
                text: [text.r(), text.g(), text.b()],
                accent: [accent.r(), accent.g(), accent.b()],
                accent_fg: [fg.r(), fg.g(), fg.b()],
            });
        }
    }
}

/// The speed button with its popup list, and the full screen toggle.
#[allow(clippy::too_many_arguments)]
fn draw_speed_and_fullscreen(
    ui: &Ui,
    player: &Player<'_>,
    full: Rect,
    layout: &StripLayout,
    speed_open: &mut bool,
    fullscreen_toggle: &mut bool,
    fullscreen_on: bool,
    inputs: &mut Vec<Input>,
    focus: &crate::focus::FocusManager,
    text: Color32,
    accent: Color32,
    bar: Color32,
) {
    let course = player.course();
    let chrome_enabled = !player.dialog_layer_open();
    if let Some(rect) = layout.speed {
        let rate = player.speed();
        let label = format_rate(rate);
        let id = strip_id("speed");
        let resp = ui.interact(
            rect,
            id,
            if chrome_enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let resp = if chrome_enabled {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(course.chrome_string("playbackSpeed"))
        } else {
            resp
        };
        let painter = ui.painter();
        let radius = CornerRadius::same(8);
        if *speed_open && chrome_enabled {
            painter.rect_filled(rect, radius, accent);
        } else if resp.hovered() {
            painter.rect_filled(rect, radius, Color32::from_white_alpha(0x1A));
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::new(SIZE_BODY, FontFamily::Name("inter-bold".into())),
            if *speed_open && chrome_enabled {
                contrasting_fg(accent)
            } else {
                text
            },
        );
        if resp.clicked() && chrome_enabled {
            resp.request_focus();
            *speed_open = !*speed_open;
        }
        focus.paint_chrome(ui, rect, &crate::focus::ChromeButton::Speed, accent, bar);
        if *speed_open && chrome_enabled {
            draw_speed_popup(ui, full, rect, rate, speed_open, inputs, text, accent, bar);
        }
    } else {
        *speed_open = false;
    }
    if let Some(rect) = layout.fullscreen {
        let (icon, tooltip) = if fullscreen_on {
            (Icon::CornersIn, course.chrome_string("exitFullScreen"))
        } else {
            (Icon::CornersOut, course.chrome_string("fullScreen"))
        };
        if button(
            ui,
            rect,
            "fullscreen",
            icon,
            text,
            chrome_enabled,
            None,
            tooltip,
        ) {
            *fullscreen_toggle = true;
        }
        focus.paint_chrome(
            ui,
            rect,
            &crate::focus::ChromeButton::Fullscreen,
            accent,
            bar,
        );
    }
}

/// "1×", "1.5×", "0.75×".
fn format_rate(rate: f32) -> String {
    format!("{rate}\u{00D7}")
}

/// Where the speed popup sits above its button. The frame reads it before the slide is
/// shown, so the popup covers the slide and presses on a rate never reach it.
fn speed_popup_rect(full: Rect, anchor: Rect) -> Rect {
    let height = SPEED_ROW * coursecraft_logic::PLAYBACK_RATES.len() as f32 + 8.0;
    let width = 72.0;
    let pad = 4.0_f32.min(((full.width() - width) * 0.5).max(0.0));
    let min_x = full.left() + pad;
    let max_x = (full.right() - width - pad).max(min_x);
    let x = coursecraft_course::safe_clamp(anchor.center().x - width * 0.5, min_x, max_x);
    let y = coursecraft_course::safe_clamp(
        anchor.top() - 6.0 - height,
        full.top(),
        (full.bottom() - height).max(full.top()),
    );
    Rect::from_min_size(Pos2::new(x, y), vec2(width, height))
}

#[allow(clippy::too_many_arguments)]
fn draw_speed_popup(
    ui: &Ui,
    full: Rect,
    anchor: Rect,
    current: f32,
    speed_open: &mut bool,
    inputs: &mut Vec<Input>,
    text: Color32,
    accent: Color32,
    bar: Color32,
) {
    let rates = coursecraft_logic::PLAYBACK_RATES;
    let popup = speed_popup_rect(full, anchor);
    let width = popup.width();
    let painter = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        Id::unique("coursecraft-speed-popup"),
    ));
    painter.rect_filled(popup, CornerRadius::same(10), bar);
    let mut chosen = None;
    // Slowest at the bottom, nearest the strip, so the list reads upward.
    for (index, rate) in rates.iter().enumerate() {
        let row = Rect::from_min_size(
            Pos2::new(
                popup.left() + 4.0,
                popup.bottom() - 4.0 - SPEED_ROW * (index as f32 + 1.0),
            ),
            vec2(width - 8.0, SPEED_ROW),
        );
        let resp = ui
            .interact(
                row,
                Id::unique(("coursecraft-speed-row", index)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let selected = (*rate - current).abs() < 1e-3;
        if selected {
            painter.rect_filled(row, CornerRadius::same(6), accent);
        } else if resp.hovered() {
            painter.rect_filled(row, CornerRadius::same(6), Color32::from_white_alpha(0x1A));
        }
        painter.text(
            row.center(),
            Align2::CENTER_CENTER,
            format_rate(*rate),
            FontId::new(SIZE_BODY, FontFamily::Name("inter".into())),
            if selected {
                contrasting_fg(accent)
            } else {
                text
            },
        );
        if resp.clicked() {
            chosen = Some(*rate);
        }
    }
    if let Some(rate) = chosen {
        inputs.push(Input::SetSpeed { rate });
        *speed_open = false;
    } else if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        *speed_open = false;
    } else if ui.input(|i| i.pointer.any_pressed())
        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
        && !popup.contains(pos)
        && !anchor.contains(pos)
    {
        *speed_open = false;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_secondary_controls(
    ui: &Ui,
    player: &Player<'_>,
    layout: &StripLayout,
    drawer_open: &mut bool,
    show_nav: bool,
    inputs: &mut Vec<Input>,
    focus: &crate::focus::FocusManager,
    captions_on: &mut bool,
    text: Color32,
    accent: Color32,
    secondary: Color32,
    bar: Color32,
) {
    let slide = player.current_slide();
    let (is_first, is_last) = slide.map_or((true, true), |slide| {
        player_nav_limits(player, slide.id.as_str())
    });
    let started = player.state().started;
    let chrome_enabled = !player.dialog_layer_open();
    let can_nav = show_nav && started && !player.lightbox_open() && chrome_enabled;
    let can_menu = player.effective_player().menu_available() && started && chrome_enabled;

    if let Some(rect) = layout.captions {
        let fill = (*captions_on).then_some(accent);
        let icon_color = if *captions_on {
            contrasting_fg(accent)
        } else {
            text
        };
        if button(
            ui,
            rect,
            "captions",
            Icon::Subtitles,
            icon_color,
            chrome_enabled,
            fill,
            player.course().chrome_string("captionsTooltip"),
        ) {
            *captions_on = !*captions_on;
        }
        focus.paint_chrome(ui, rect, &crate::focus::ChromeButton::Captions, accent, bar);
    }
    if let Some(rect) = layout.outline
        && button(
            ui,
            rect,
            "outline",
            Icon::List,
            if *drawer_open {
                contrasting_fg(accent)
            } else {
                text
            },
            can_menu,
            (*drawer_open).then_some(accent),
            player.course().chrome_string("outlineTooltip"),
        )
        && can_menu
    {
        *drawer_open = !*drawer_open;
    }
    if let Some(rect) = layout.outline {
        focus.paint_chrome(ui, rect, &crate::focus::ChromeButton::Outline, accent, bar);
    }
    // In an RTL course the buttons swap sides (see strip_layout), so their
    // carets flip with them: Previous points right, Next points left. The
    // inputs and the arrow keys keep their meaning either way.
    let previous_icon = if layout.rtl {
        Icon::CaretRight
    } else {
        Icon::CaretLeft
    };
    let next_icon = if layout.rtl {
        Icon::CaretLeft
    } else {
        Icon::CaretRight
    };
    if let Some(rect) = layout.previous
        && button(
            ui,
            rect,
            "previous",
            previous_icon,
            text,
            can_nav && !is_first,
            None,
            player.course().chrome_string("previousTooltip"),
        )
        && can_nav
        && !is_first
    {
        inputs.push(Input::Previous);
    }
    if let Some(rect) = layout.previous {
        focus.paint_chrome(ui, rect, &crate::focus::ChromeButton::Previous, accent, bar);
    }
    if let Some(rect) = layout.next {
        let complete = slide.is_some_and(|slide| {
            player.state().base.ended
                || (slide.duration_ms > 0 && player.state().base.ms >= slide.duration_ms)
        });
        let unlocked = player.can_next();
        let accent_fill = (complete && unlocked).then_some(accent);
        let icon_color = if complete && unlocked {
            contrasting_fg(accent)
        } else {
            text
        };
        let tooltip = if unlocked {
            player.course().chrome_string("nextTooltip")
        } else {
            player.course().chrome_string("nextLockedTooltip")
        };
        if button(
            ui,
            rect,
            "next",
            next_icon,
            icon_color,
            can_nav && !is_last && unlocked,
            accent_fill,
            tooltip,
        ) && can_nav
            && !is_last
            && unlocked
        {
            inputs.push(Input::Next);
        }
    }
    if let Some(rect) = layout.next {
        focus.paint_chrome(ui, rect, &crate::focus::ChromeButton::Next, accent, bar);
    }
    if let Some(rect) = layout.submit {
        draw_submit(ui, player, rect, layout.rtl, accent, inputs);
        focus.paint_chrome(ui, rect, &crate::focus::ChromeButton::Submit, accent, bar);
    }

    let painter = painter_with(ui, layout.rect);
    if let Some(rect) = layout.title {
        let resp = ui.interact(
            rect,
            ui.scope_id().with("strip-title"),
            egui::Sense::hover(),
        );
        let (pos, align) = if layout.rtl {
            (
                Pos2::new(rect.right(), rect.center().y),
                Align2::RIGHT_CENTER,
            )
        } else {
            (Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER)
        };
        paint_truncated_text(
            &painter,
            pos,
            align,
            layout.rtl,
            &layout.title_text,
            FontId::new(SIZE_BODY, FontFamily::Name("inter".into())),
            text,
            rect.width(),
            Some(&resp),
        );
    }
    if let Some(rect) = layout.counter {
        let (pos, align) = if layout.rtl {
            (
                Pos2::new(rect.right(), rect.center().y),
                Align2::RIGHT_CENTER,
            )
        } else {
            (Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER)
        };
        painter.text(
            pos,
            align,
            &layout.counter_text,
            FontId::new(SIZE_BODY, FontFamily::Name("inter".into())),
            secondary,
        );
    }
}

fn painter_with(ui: &Ui, clip: Rect) -> egui::Painter {
    ui.painter().with_clip_rect(clip)
}

#[allow(clippy::too_many_arguments)]
fn draw_seek_bar(
    ui: &Ui,
    player: &Player<'_>,
    layout: &StripLayout,
    rect: Rect,
    seek_drag: &mut Option<u32>,
    inputs: &mut Vec<Input>,
    focus: &crate::focus::FocusManager,
    text: Color32,
    accent: Color32,
    dim: Color32,
    background: Color32,
) {
    let slide_id = player.current_slide().map_or("", |slide| slide.id.as_str());
    let enabled = layout.can_seek && !player.dialog_layer_open();
    let response = ui
        .interact(
            rect,
            strip_id("seek").with(slide_id),
            if enabled {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        )
        .on_hover_text(player.course().chrome_string("slidePosition"));
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };
    let info = player.seek_info();
    let was_dragging = seek_drag.is_some();
    if enabled {
        let started_here = was_dragging || response.drag_started();
        let drag_only_stopped = response.drag_stopped() && !response.clicked() && !started_here;
        let interacting = !drag_only_stopped
            && (response.is_pointer_button_down_on()
                || response.dragged()
                || response.drag_stopped()
                || response.clicked());
        if interacting && let Some(pos) = response.interact_pointer_pos() {
            *seek_drag = Some(slider_ms_rtl(
                rect,
                pos.x,
                info.duration_ms,
                SEEK_HANDLE_HOVER,
                layout.rtl,
            ));
        }
        if response.clicked() || (response.drag_stopped() && started_here) {
            let value = seek_drag
                .take()
                .or_else(|| {
                    response.interact_pointer_pos().map(|pos| {
                        slider_ms_rtl(rect, pos.x, info.duration_ms, SEEK_HANDLE_HOVER, layout.rtl)
                    })
                })
                .unwrap_or(info.elapsed_ms.min(info.duration_ms));
            inputs.push(Input::PlayerSeek {
                ms: u64::from(value),
            });
        }
    } else {
        *seek_drag = None;
    }

    let shown = seek_drag.unwrap_or(info.elapsed_ms).min(info.duration_ms);
    let fraction = progress_fraction(shown, info.duration_ms);
    let hovered = enabled && (response.hovered() || seek_drag.is_some());
    draw_slider(
        ui,
        rect,
        fraction,
        hovered,
        if enabled { text } else { dim },
        if enabled {
            accent
        } else {
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 0x55)
        },
        SEEK_TRACK,
        SEEK_HANDLE,
        SEEK_HANDLE_HOVER,
        layout.rtl,
    );
    focus.paint_chrome(
        ui,
        rect,
        &crate::focus::ChromeButton::Seek,
        accent,
        background,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_slider(
    ui: &Ui,
    rect: Rect,
    fraction: f32,
    hovered: bool,
    handle_color: Color32,
    fill_color: Color32,
    track_height: f32,
    handle: f32,
    handle_hover: f32,
    rtl: bool,
) {
    if !valid_rect(rect) {
        return;
    }
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let radius = handle_hover.max(handle);
    let track = Rect::from_center_size(
        rect.center(),
        vec2(
            (rect.width() - radius * 2.0).max(1.0),
            track_height.max(1.0),
        ),
    );
    let painter = painter_with(ui, rect);
    let track_color =
        Color32::from_rgba_unmultiplied(handle_color.r(), handle_color.g(), handle_color.b(), 0x3D);
    painter.rect_filled(track, CornerRadius::same(2), track_color);
    let fill = slider_fill_rect(track, fraction, rtl);
    if fill.width() > 0.0 {
        painter.rect_filled(fill, CornerRadius::same(2), fill_color);
    }
    let center = Pos2::new(
        coursecraft_course::safe_clamp(
            slider_handle_x(track, fraction, rtl),
            rect.left(),
            rect.right(),
        ),
        rect.center().y,
    );
    let radius = if hovered { handle_hover } else { handle };
    painter.circle_filled(center, radius, handle_color);
}

#[cfg(test)]
fn slider_value(rect: Rect, x: f32, min: f32, max: f32, inset: f32) -> f32 {
    slider_value_rtl(rect, x, min, max, inset, false)
}

/// Like [`slider_value`], mirrored for a right-to-left course: the right
/// edge of the track is the minimum and the left edge the maximum.
fn slider_value_rtl(rect: Rect, x: f32, min: f32, max: f32, inset: f32, rtl: bool) -> f32 {
    let left = rect.left() + inset;
    let right = rect.right() - inset;
    let width = right - left;
    if !width.is_finite() || width <= 0.0 || !x.is_finite() {
        return min;
    }
    let raw = (x - left) / width;
    let fraction = if rtl { 1.0 - raw } else { raw }.clamp(0.0, 1.0);
    coursecraft_course::safe_clamp(min + (max - min) * fraction, min, max)
}

fn slider_ms_rtl(rect: Rect, x: f32, duration_ms: u32, inset: f32, rtl: bool) -> u32 {
    let value = slider_value_rtl(rect, x, 0.0, duration_ms as f32, inset, rtl);
    if value.is_finite() && value >= 0.0 {
        value.round().min(duration_ms as f32) as u32
    } else {
        0
    }
}

fn set_volume_value(volume: &mut f32, last_volume: &mut f32, value: f32, changed: &mut bool) {
    let value = coursecraft_playback::sanitize_volume(value);
    if value > 0.0 {
        *last_volume = value;
    }
    if (value - *volume).abs() > f32::EPSILON {
        *volume = value;
        *changed = true;
    }
}

fn toggle_volume(volume: &mut f32, last_volume: &mut f32, changed: &mut bool) {
    if *volume > 0.0 {
        *last_volume = *volume;
        set_volume_value(volume, last_volume, 0.0, changed);
    } else {
        let restore = if *last_volume > 0.0 {
            *last_volume
        } else {
            1.0
        };
        set_volume_value(volume, last_volume, restore, changed);
    }
}

#[allow(clippy::too_many_arguments)]
fn button(
    ui: &Ui,
    rect: Rect,
    name: &'static str,
    icon: Icon,
    color: Color32,
    enabled: bool,
    fill: Option<Color32>,
    tooltip: &str,
) -> bool {
    let id = strip_id(name);
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let resp = resp.on_hover_text(tooltip);
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    let painter = ui.painter();
    let hovered = enabled && resp.hovered();
    let radius = CornerRadius::same(8);
    if let Some(fill) = fill {
        painter.rect_filled(rect, radius, fill);
    } else if hovered || (resp.is_pointer_button_down_on() && enabled) {
        painter.rect_filled(rect, radius, Color32::from_white_alpha(0x1A));
    }
    if resp.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.0),
            radius,
            Stroke::new(2.0, Color32::from_rgb(0x4D, 0x9D, 0xFF)),
            StrokeKind::Inside,
        );
    }
    let icon_color = if enabled {
        color
    } else {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0x55)
    };
    let font = FontId::new(ICON_TOOLBAR, FontFamily::Name("phosphor".into()));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon.codepoint().to_string(),
        font,
        icon_color,
    );
    if resp.clicked() {
        resp.request_focus();
        true
    } else {
        false
    }
}

fn draw_lightbox_close(
    ui: &Ui,
    player: &Player<'_>,
    rect: Rect,
    focus: &crate::focus::FocusManager,
    enabled: bool,
) -> bool {
    if !valid_rect(rect) {
        return false;
    }
    let (bar, text, accent) = bar_colors(player);
    let resp = ui
        .interact(
            rect,
            strip_id("close-lightbox"),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        )
        .on_hover_text(player.course().chrome_string("closeLightbox"));
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    let painter = ui.painter();
    let radius = rect.width().min(rect.height()) * 0.5;
    let hovered = enabled && resp.hovered();
    let fill = if hovered { text } else { bar };
    let stroke_color = if enabled {
        text
    } else {
        Color32::from_rgba_unmultiplied(text.r(), text.g(), text.b(), 0x55)
    };
    let icon_color = if !enabled {
        stroke_color
    } else if hovered {
        bar
    } else {
        text
    };
    painter.circle_filled(rect.center(), radius, fill);
    painter.circle_stroke(rect.center(), radius, Stroke::new(1.0, stroke_color));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        Icon::X.codepoint().to_string(),
        FontId::new(ICON_TOOLBAR, FontFamily::Name("phosphor".into())),
        icon_color,
    );
    focus.paint_chrome(
        ui,
        rect,
        &crate::focus::ChromeButton::CloseLightbox,
        accent,
        bar,
    );
    if enabled && resp.clicked() {
        resp.request_focus();
        true
    } else {
        false
    }
}

fn draw_zoom_close(
    ui: &Ui,
    player: &Player<'_>,
    rect: Rect,
    focus: &crate::focus::FocusManager,
) -> bool {
    draw_overlay_close(
        ui,
        player,
        rect,
        focus,
        "close-zoom",
        "closeZoom",
        crate::focus::ChromeButton::CloseZoom,
    )
}

fn draw_video_window_close(
    ui: &Ui,
    player: &Player<'_>,
    rect: Rect,
    focus: &crate::focus::FocusManager,
) -> bool {
    draw_overlay_close(
        ui,
        player,
        rect,
        focus,
        "close-video-window",
        "closeVideoWindow",
        crate::focus::ChromeButton::CloseVideoWindow,
    )
}

fn draw_overlay_close(
    ui: &Ui,
    player: &Player<'_>,
    rect: Rect,
    focus: &crate::focus::FocusManager,
    id_salt: &str,
    tooltip_key: &str,
    button: crate::focus::ChromeButton,
) -> bool {
    if !valid_rect(rect) {
        return false;
    }
    let (bar, text, accent) = bar_colors(player);
    let resp = ui
        .interact(rect, strip_id(id_salt), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(player.course().chrome_string(tooltip_key));
    let painter = ui.painter();
    let radius = rect.width().min(rect.height()) * 0.5;
    let fill = if resp.hovered() { text } else { bar };
    let icon_color = if resp.hovered() { bar } else { text };
    painter.circle_filled(rect.center(), radius, fill);
    painter.circle_stroke(rect.center(), radius, Stroke::new(1.0, text));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        Icon::X.codepoint().to_string(),
        FontId::new(ICON_TOOLBAR, FontFamily::Name("phosphor".into())),
        icon_color,
    );
    focus.paint_chrome(ui, rect, &button, accent, bar);
    if resp.clicked() {
        resp.request_focus();
        true
    } else {
        false
    }
}

fn draw_scrim(ui: &Ui, full: Rect, drawer: Rect, progress: f32, rtl: bool) {
    // The scrim covers the frame beside the drawer: right of it in LTR,
    // left of it when the drawer docks at the right edge for RTL.
    let scrim = if rtl {
        Rect::from_min_max(
            full.min,
            Pos2::new(drawer.left().max(full.left()), full.bottom()),
        )
    } else {
        Rect::from_min_max(
            Pos2::new(drawer.right().min(full.right()), full.top()),
            full.max,
        )
    };
    if !valid_rect(scrim) {
        return;
    }
    let alpha = (89.0 * progress.clamp(0.0, 1.0)).round() as u8;
    ui.painter().rect_filled(
        scrim,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
    );
}

/// Dim `rect` and paint a round Play button with its label at the centre.
/// With a course image, the image fills `full` (cropped, aspect kept) under a
/// lighter dim instead, and the button sits at the centre of `full`.
/// Returns the button's clickable rect and whether it was clicked this frame.
fn draw_start_gate(
    ui: &mut Ui,
    rect: Rect,
    full: Rect,
    cover: Option<&(TextureHandle, Vec2)>,
    accent: Color32,
    course: &coursecraft_course::Course,
) -> (Option<Rect>, bool) {
    let rect = if cover.is_some() && valid_rect(full) {
        full
    } else {
        rect
    };
    if !valid_rect(rect) {
        return (None, false);
    }
    let painter = ui.painter().with_clip_rect(rect);
    if let Some((texture, size)) = cover {
        painter.image(
            texture.id(),
            rect,
            cover_uv(*size, rect.size()),
            Color32::WHITE,
        );
        painter.rect_filled(
            rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, 90),
        );
    } else {
        painter.rect_filled(
            rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, 150),
        );
    }
    let label_color = Color32::from_rgb(0xF2, 0xF2, 0xF5);
    let label_galley = crate::text_layout::layout_with_text_language_rtl(
        &painter,
        course.chrome_string("startCourse").to_owned(),
        FontId::new(SIZE_TITLE, FontFamily::Name("inter-bold".into())),
        label_color,
        (rect.width() - 32.0).max(60.0),
        crate::chrome::course_is_rtl(course),
    );
    let diameter = START_BUTTON
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.4);
    if !diameter.is_finite() || diameter <= 1.0 {
        return (None, false);
    }
    let total_h = diameter + START_GAP + label_galley.size().y;
    let top = rect.center().y - total_h * 0.5;
    let circle = Rect::from_center_size(
        Pos2::new(rect.center().x, top + diameter * 0.5),
        vec2(diameter, diameter),
    );
    let label_pos = Pos2::new(
        rect.center().x - label_galley.size().x * 0.5,
        circle.bottom() + START_GAP,
    );
    let label_rect = Rect::from_min_size(label_pos, label_galley.size());
    let hit = circle.union(label_rect).intersect(rect);
    let response = ui.interact(hit, Id::unique("coursecraft_start_gate"), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if hovered {
        accent.gamma_multiply(1.15)
    } else {
        accent
    };
    let radius = diameter * 0.5;
    painter.circle_filled(
        circle.center(),
        radius + 6.0,
        Color32::from_white_alpha(0x22),
    );
    painter.circle_filled(circle.center(), radius, fill);
    let icon_size = START_ICON * (diameter / START_BUTTON);
    painter.text(
        // A triangle looks centred a little right of its box centre.
        circle.center() + vec2(icon_size * 0.06, 0.0),
        Align2::CENTER_CENTER,
        Icon::Play.codepoint().to_string(),
        FontId::new(icon_size, FontFamily::Name("phosphor-fill".into())),
        contrasting_fg(fill),
    );
    painter.galley(label_pos, label_galley, label_color);
    (Some(hit), response.clicked())
}

struct EndedLayout {
    card: Rect,
    heading: Rect,
    small: Rect,
    start_over: Option<Rect>,
}

fn draw_ended(
    ui: &Ui,
    rect: Rect,
    accent: Color32,
    course: &coursecraft_course::Course,
    can_restart: bool,
) -> Option<(EndedLayout, bool)> {
    let pal = ChromePalette::for_course(course);
    if !valid_rect(rect) {
        return None;
    }
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(
        rect,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(0, 0, 0, 140),
    );

    let heading_galley = crate::text_layout::layout_with_text_language_rtl(
        &painter,
        course.chrome_string("courseComplete").to_owned(),
        FontId::new(SIZE_HEADING, FontFamily::Name("inter-bold".into())),
        pal.drawer_text,
        f32::INFINITY,
        crate::chrome::course_is_rtl(course),
    );
    let small_color = Color32::from_rgba_unmultiplied(255, 255, 255, 179);
    let small_galley = crate::text_layout::layout_with_text_language_rtl(
        &painter,
        course.chrome_string("closeWindow").to_owned(),
        FontId::new(SIZE_SMALL, FontFamily::Name("inter".into())),
        small_color,
        f32::INFINITY,
        crate::chrome::course_is_rtl(course),
    );
    let btn_fg = contrasting_fg(accent);
    let start_over_galley = can_restart.then(|| {
        crate::text_layout::layout_with_text_language_rtl(
            &painter,
            course.chrome_string("startOver").to_owned(),
            FontId::new(SIZE_BODY, FontFamily::Name("inter-bold".into())),
            btn_fg,
            f32::INFINITY,
            crate::chrome::course_is_rtl(course),
        )
    });

    let layout = ended_layout(
        rect,
        heading_galley.size(),
        small_galley.size(),
        start_over_galley.as_ref().map(|g| g.size()),
        ENDED_ICON,
        ENDED_PAD,
        ENDED_GAP,
        ENDED_CARD_MIN_W,
    )?;
    let radius = CornerRadius::same(RADIUS_XL as u8);
    painter.add(popover_shadow(ThemeMode::Dark).as_shape(layout.card, radius));
    painter.rect_filled(layout.card, radius, pal.ended_card);

    let icon_rect = Rect::from_center_size(
        Pos2::new(
            layout.card.center().x,
            layout.card.top() + ENDED_PAD + ENDED_ICON * 0.5,
        ),
        vec2(ENDED_ICON, ENDED_ICON),
    );
    painter.text(
        icon_rect.center(),
        Align2::CENTER_CENTER,
        Icon::CheckCircle.codepoint().to_string(),
        FontId::new(ENDED_ICON, FontFamily::Name("phosphor".into())),
        accent_on(accent, pal.ended_card),
    );
    painter.galley(layout.heading.min, heading_galley, pal.drawer_text);
    painter.galley(layout.small.min, small_galley, small_color);
    let mut clicked = false;
    if let (Some(btn_rect), Some(galley)) = (layout.start_over, start_over_galley) {
        let resp = ui
            .interact(
                btn_rect,
                ui.scope_id().with("ended_start_over"),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let btn_radius = CornerRadius::same(8);
        painter.rect_filled(btn_rect, btn_radius, accent);
        if resp.hovered() {
            painter.rect_filled(btn_rect, btn_radius, Color32::from_white_alpha(0x18));
        }
        let text_pos = Pos2::new(
            btn_rect.center().x - galley.size().x * 0.5,
            btn_rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, btn_fg);
        clicked = resp.clicked();
    }
    Some((layout, clicked))
}

/// Lay out the completion card and its text inside the dimmed slide rect.
#[allow(clippy::too_many_arguments)]
fn ended_layout(
    rect: Rect,
    heading_size: egui::Vec2,
    small_size: egui::Vec2,
    start_over_size: Option<egui::Vec2>,
    icon: f32,
    pad: f32,
    gap: f32,
    min_width: f32,
) -> Option<EndedLayout> {
    if !valid_rect(rect) {
        return None;
    }
    let btn_dims = start_over_size.map(|sz| vec2((sz.x + 28.0).max(120.0), 34.0));
    let content_w = heading_size
        .x
        .max(small_size.x)
        .max(icon)
        .max(btn_dims.map_or(0.0, |d| d.x));
    let card_w = (content_w + pad * 2.0)
        .max(min_width)
        .min(rect.width().max(0.0));
    let btn_section_h = btn_dims.map_or(0.0, |d| gap * 1.5 + d.y);
    let card_h = pad + icon + gap + heading_size.y + gap + small_size.y + btn_section_h + pad;
    let card = Rect::from_center_size(rect.center(), vec2(card_w, card_h));
    let mut y = card.top() + pad + icon + gap;
    let heading = Rect::from_min_size(
        Pos2::new(card.center().x - heading_size.x * 0.5, y),
        heading_size,
    );
    y += heading_size.y + gap;
    let small = Rect::from_min_size(
        Pos2::new(card.center().x - small_size.x * 0.5, y),
        small_size,
    );
    let start_over = btn_dims.map(|d| {
        let btn_y = y + small_size.y + gap * 1.5;
        Rect::from_min_size(Pos2::new(card.center().x - d.x * 0.5, btn_y), d)
    });
    Some(EndedLayout {
        card,
        heading,
        small,
        start_over,
    })
}

/// Whether `layout` at `viewport` keeps the sidebar menu column docked open.
///
/// Returns `false` if `viewport` has non-finite components or is smaller than
/// [`DOCK_MIN_WIDTH`] × [`DOCK_MIN_HEIGHT`].
#[must_use]
pub fn layout_docks_sidebar(layout: coursecraft_course::PlayerLayout, viewport: Vec2) -> bool {
    layout == coursecraft_course::PlayerLayout::Sidebar
        && viewport.x.is_finite()
        && viewport.y.is_finite()
        && viewport.x >= DOCK_MIN_WIDTH
        && viewport.y >= DOCK_MIN_HEIGHT
}

fn drawer_rect(full: Rect, progress: f32, rtl: bool) -> Rect {
    drawer_rect_for(full, progress, DRAWER_WIDTH, rtl)
}

fn drawer_rect_with_width(full: Rect, progress: f32, drawer_width: f32, rtl: bool) -> Rect {
    drawer_rect_for(full, progress, drawer_width, rtl)
}

#[allow(clippy::too_many_arguments, clippy::cognitive_complexity)]
fn draw_drawer(
    ui: &mut Ui,
    player: &Player<'_>,
    full: Rect,
    rect: Rect,
    progress: f32,
    closable: bool,
    can_restart: bool,
    drawer_open: &mut bool,
    restart: &mut bool,
    inputs: &mut Vec<Input>,
    focus: &crate::focus::FocusManager,
    chrome: &mut Vec<(crate::focus::ChromeButton, Rect)>,
    view: &mut DrawerView,
    focus_search: &mut bool,
) {
    let pal = ChromePalette::for_course(player.course());
    let rtl = player_is_rtl(player);
    let clip = ui.clip_rect().intersect(full).intersect(rect);
    if !valid_rect(clip) {
        return;
    }
    let painter = ui.painter().with_clip_rect(clip);
    painter.rect_filled(clip, CornerRadius::ZERO, pal.drawer_bg);
    // The drawer's inner edge faces the slide: right edge in LTR, left in RTL.
    painter.vline(
        if rtl { rect.left() } else { rect.right() },
        clip.y_range(),
        Stroke::new(1.0, pal.wash(0x18)),
    );
    let area = rect.shrink2(vec2(DRAWER_PAD, DRAWER_PAD));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(area)
            .id_salt("coursecraft-player-drawer"),
    );
    child.multiply_opacity(progress.clamp(0.0, 1.0));
    child.set_clip_rect(clip);
    let title_font = FontId::new(SIZE_TITLE, FontFamily::Name("inter-bold".into()));
    let (header, _) =
        child.allocate_exact_size(vec2(child.available_width(), DRAWER_CLOSE), Sense::hover());
    // The close button sits at the far end from the title: the right corner
    // in LTR, the left corner in RTL.
    let close = Rect::from_min_size(
        Pos2::new(
            if rtl {
                header.left()
            } else {
                header.right() - DRAWER_CLOSE
            },
            header.top(),
        ),
        vec2(DRAWER_CLOSE, DRAWER_CLOSE),
    );
    let (title_left, title_right) = if rtl {
        let right = header.right();
        let left = if closable {
            close.right() + 8.0
        } else {
            header.left()
        };
        (left, right)
    } else {
        let right = if closable {
            close.left() - 8.0
        } else {
            header.right()
        };
        (header.left(), right)
    };
    let title_width = (title_right - title_left).max(0.0);
    if closable {
        chrome.push((crate::focus::ChromeButton::DrawerClose, close));
    }
    let mut job = egui::text::LayoutJob::single_section(
        player.display_text(&player.course().title),
        egui::TextFormat::simple(title_font, pal.drawer_text),
    );
    job.language = crate::text_layout::text_language(child.ctx());
    if rtl {
        job.direction = egui::epaint::text::TextDirection::RightToLeft;
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(title_width);
    let galley = child.painter().layout_job(job);
    let title_x = if rtl {
        title_right - galley.size().x
    } else {
        header.left()
    };
    child.painter().galley(
        Pos2::new(title_x, header.center().y - galley.size().y * 0.5),
        galley,
        pal.drawer_text,
    );
    let interactive = !player.dialog_layer_open();
    if closable {
        if button(
            &child,
            close,
            "drawer-close",
            Icon::X,
            pal.drawer_text,
            interactive,
            None,
            player.course().chrome_string("closeOutlineTooltip"),
        ) {
            *drawer_open = false;
        }
        focus.paint_chrome(
            &child,
            close,
            &crate::focus::ChromeButton::DrawerClose,
            parse_color(&player.course().theme.accent)
                .unwrap_or(Color32::from_rgb(0x2F, 0x6F, 0xEB)),
            pal.drawer_bg,
        );
    }
    child.add_space(6.0);
    let accent =
        parse_color(&player.course().theme.accent).unwrap_or(Color32::from_rgb(0x2F, 0x6F, 0xEB));
    let body_font = FontId::new(SIZE_BODY, FontFamily::Name("inter".into()));
    let small_font = FontId::new(11.0, FontFamily::Name("inter-bold".into()));
    let icon_font = FontId::new(14.0, FontFamily::Name("phosphor".into()));
    let started = player.state().started;
    let can_navigate = started;
    let mut go_to = None;
    let tabs = available_tabs(player.course());
    let tab = view.effective_tab(player.course());
    if tabs.len() > 1 {
        draw_tab_row(
            &mut child,
            player,
            &tabs,
            tab,
            view,
            focus,
            chrome,
            accent,
            interactive,
        );
        child.add_space(6.0);
    }
    if tab != DrawerTab::Menu {
        draw_content_tab(
            &mut child,
            player,
            tab,
            view,
            focus,
            chrome,
            inputs,
            focus_search,
            accent,
            progress >= 1.0 && interactive,
            interactive,
        );
        return;
    }

    // The outline lists drawn questions, not draw slides: expand each scene
    // through the player's play order, consuming bank picks in course order.
    let outline: Vec<(&coursecraft_course::Scene, Vec<&coursecraft_course::Slide>)> = {
        let play_order = player.play_order();
        let mut cursor = 0usize;
        let mut bank_taken: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        let mut outline = Vec::new();
        for scene in &player.course().scenes {
            let mut expanded = Vec::new();
            for slide in &scene.slides {
                if let Some(draw) = &slide.draw {
                    let bank_size = player
                        .course()
                        .bank(&draw.bank)
                        .map_or(0, |bank| bank.slides.len());
                    let already = bank_taken.get(&draw.bank).copied().unwrap_or(0);
                    let taken_now = (draw.count as usize).min(bank_size.saturating_sub(already));
                    bank_taken.insert(draw.bank.clone(), already.saturating_add(taken_now));
                    for _ in 0..taken_now {
                        if let Some(picked) = play_order.get(cursor) {
                            expanded.push(*picked);
                            cursor = cursor.saturating_add(1);
                        }
                    }
                } else if play_order
                    .get(cursor)
                    .is_some_and(|current| current.id == slide.id)
                {
                    expanded.push(slide);
                    cursor = cursor.saturating_add(1);
                }
            }
            // Slides hidden from the menu still play; they just get no row.
            // Drawn questions follow their hidden draw slide.
            expanded.retain(|s| !player.course().hidden_from_menu(s));
            outline.push((scene, expanded));
        }
        outline
    };

    // Rows take clicks only once the drawer has stopped moving.
    let settled = progress >= 1.0 && interactive;
    const FOOTER_HEIGHT: f32 = 44.0;
    let scroll_max_height = if can_restart {
        (child.available_height() - FOOTER_HEIGHT).max(40.0)
    } else {
        child.available_height()
    };
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(scroll_max_height)
        .show(&mut child, |ui| {
            // The scroll area's painter clips rows to the list, so a scrolled
            // row never draws over the drawer header or tabs.
            let painter = ui.painter().clone();
            for (scene, expanded) in &outline {
                let scene_title = player.display_text(&scene.title);
                ui.add_space(8.0);
                if rtl {
                    let (scene_rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
                    paint_truncated_text(
                        &painter,
                        Pos2::new(scene_rect.right(), scene_rect.center().y),
                        Align2::RIGHT_CENTER,
                        rtl,
                        &scene_title,
                        small_font.clone(),
                        pal.drawer_secondary,
                        scene_rect.width(),
                        None,
                    );
                } else {
                    ui.label(
                        RichText::new(scene_title)
                            .font(small_font.clone())
                            .color(pal.drawer_secondary),
                    );
                }
                ui.add_space(2.0);
                for slide in expanded {
                    let current = player.current_slide().is_some_and(|s| s.id == slide.id);
                    let visited = player.state().visited.contains(&slide.id);
                    let reachable = current || player.can_go_to(&slide.id);
                    let sense = if settled {
                        Sense::click()
                    } else {
                        Sense::hover()
                    };
                    let (row, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 30.0), sense);
                    let resp = if settled && reachable {
                        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                    } else {
                        resp
                    };
                    // Report only the vertically visible part; a row scrolled out of
                    // view gets an empty rect instead of one over the header, while
                    // horizontal bounds keep their full width during the slide-in so
                    // `PlayerFrame::show` can translate them to the settled position.
                    let clip = ui.clip_rect();
                    let top = row.top().max(clip.top());
                    let bottom = row.bottom().min(clip.bottom());
                    let shown = if bottom > top {
                        Rect::from_min_max(
                            Pos2::new(row.left(), top),
                            Pos2::new(row.right(), bottom),
                        )
                    } else {
                        let y =
                            coursecraft_course::safe_clamp(row.top(), clip.top(), clip.bottom());
                        Rect::from_min_size(Pos2::new(row.left(), y), egui::Vec2::ZERO)
                    };
                    chrome.push((
                        crate::focus::ChromeButton::DrawerRow(slide.id.clone()),
                        shown,
                    ));
                    if current {
                        painter.rect_filled(
                            row,
                            CornerRadius::same(6),
                            Color32::from_rgba_unmultiplied(
                                accent.r(),
                                accent.g(),
                                accent.b(),
                                0x44,
                            ),
                        );
                    } else if resp.hovered() && reachable {
                        painter.rect_filled(row, CornerRadius::same(6), pal.wash(0x0E));
                    }
                    focus.paint_chrome(
                        ui,
                        row,
                        &crate::focus::ChromeButton::DrawerRow(slide.id.clone()),
                        accent,
                        pal.drawer_bg,
                    );
                    let marker = Pos2::new(
                        if rtl {
                            row.right() - 12.0
                        } else {
                            row.left() + 12.0
                        },
                        row.center().y,
                    );
                    if !reachable {
                        painter.text(
                            marker,
                            Align2::CENTER_CENTER,
                            Icon::Lock.codepoint().to_string(),
                            icon_font.clone(),
                            pal.drawer_tertiary,
                        );
                    } else if visited {
                        painter.text(
                            marker,
                            Align2::CENTER_CENTER,
                            Icon::Check.codepoint().to_string(),
                            icon_font.clone(),
                            accent_on(accent, pal.drawer_bg),
                        );
                    } else if let Some(index) = player.slide_position(&slide.id) {
                        painter.text(
                            marker,
                            Align2::CENTER_CENTER,
                            (index + 1).to_string(),
                            small_font.clone(),
                            pal.drawer_tertiary,
                        );
                    }
                    let title = player.display_text(&slide.title);
                    let max_title_w = (row.width() - 38.0).max(0.0);
                    let (title_pos, title_align) = if rtl {
                        (
                            Pos2::new(row.right() - 30.0, row.center().y),
                            Align2::RIGHT_CENTER,
                        )
                    } else {
                        (
                            Pos2::new(row.left() + 30.0, row.center().y),
                            Align2::LEFT_CENTER,
                        )
                    };
                    paint_truncated_text(
                        &painter,
                        title_pos,
                        title_align,
                        rtl,
                        &title,
                        body_font.clone(),
                        if current {
                            pal.drawer_text
                        } else if reachable {
                            pal.drawer_secondary
                        } else {
                            pal.drawer_tertiary
                        },
                        max_title_w,
                        Some(&resp),
                    );
                    if resp.clicked() && !current && reachable {
                        go_to = Some(slide.id.clone());
                    }
                }
            }
        });

    if let Some(slide) = go_to
        && can_navigate
    {
        inputs.push(Input::GoTo { slide });
    }

    if can_restart {
        child.add_space(10.0);
        let sense = if settled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (btn_rect, resp) =
            child.allocate_exact_size(vec2(child.available_width(), 32.0), sense);
        let resp = if settled {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            resp
        };
        chrome.push((crate::focus::ChromeButton::StartOver, btn_rect));
        let bg = if resp.hovered() {
            pal.wash(0x1E)
        } else {
            pal.wash(0x10)
        };
        child
            .painter()
            .rect_filled(btn_rect, CornerRadius::same(6), bg);
        focus.paint_chrome(
            &child,
            btn_rect,
            &crate::focus::ChromeButton::StartOver,
            accent,
            pal.drawer_bg,
        );
        child.painter().text(
            btn_rect.center(),
            Align2::CENTER_CENTER,
            player.course().chrome_string("startOver"),
            body_font,
            pal.drawer_text,
        );
        if resp.clicked() && settled {
            *restart = true;
            *drawer_open = false;
        }
    }
}

/// The row of drawer tab buttons, one per available tab.
#[allow(clippy::too_many_arguments)]
fn draw_tab_row(
    ui: &mut Ui,
    player: &Player<'_>,
    tabs: &[DrawerTab],
    current: DrawerTab,
    view: &mut DrawerView,
    focus: &crate::focus::FocusManager,
    chrome: &mut Vec<(crate::focus::ChromeButton, Rect)>,
    accent: Color32,
    enabled: bool,
) {
    let pal = ChromePalette::for_course(player.course());
    let font = FontId::new(SIZE_BODY, FontFamily::Name("inter-bold".into()));
    let width = ui.available_width();
    let gap = 4.0;
    let each =
        ((width - gap * tabs.len().saturating_sub(1) as f32) / tabs.len().max(1) as f32).max(24.0);
    // Right-to-left courses read the tab row from the right, so Menu (first
    // in the list) sits rightmost.
    let mut ordered: Vec<DrawerTab> = tabs.to_vec();
    let rtl = player_is_rtl(player);
    if rtl {
        ordered.reverse();
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for tab in &ordered {
            let sense = if enabled {
                Sense::click()
            } else {
                Sense::hover()
            };
            let (rect, resp) = ui.allocate_exact_size(vec2(each, 30.0), sense);
            let resp = if enabled {
                resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            } else {
                resp
            };
            let kind = crate::focus::ChromeButton::DrawerTab(*tab);
            chrome.push((kind.clone(), rect));
            let selected = *tab == current;
            if selected {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(6), accent);
            } else if resp.hovered() {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(6), pal.wash(0x1A));
            }
            focus.paint_chrome(ui, rect, &kind, accent, pal.drawer_bg);
            let (pos, align) = if rtl {
                (rect.right_center() - vec2(4.0, 0.0), Align2::RIGHT_CENTER)
            } else {
                (rect.center(), Align2::CENTER_CENTER)
            };
            paint_truncated_text(
                ui.painter(),
                pos,
                align,
                rtl,
                player.course().chrome_string(tab.label_key()),
                font.clone(),
                if selected {
                    contrasting_fg(accent)
                } else {
                    pal.drawer_secondary
                },
                (each - 8.0).max(0.0),
                Some(&resp),
            );
            if resp.clicked() && enabled {
                view.tab = *tab;
                view.selected = None;
            }
        }
    });
}

fn glossary_search_id() -> Id {
    Id::unique("coursecraft-glossary-search")
}

/// One tappable row in a drawer list: highlight, focus ring and chrome rect.
///
/// While the drawer slides in (`settled` false) the row takes no clicks. The chrome
/// rect keeps only the vertically visible part, so a row scrolled out of the list
/// reports an empty rect instead of one over the header.
#[allow(clippy::too_many_arguments)]
fn drawer_item(
    ui: &mut Ui,
    kind: &crate::focus::ChromeButton,
    height: f32,
    selected: bool,
    focus: &crate::focus::FocusManager,
    chrome: &mut Vec<(crate::focus::ChromeButton, Rect)>,
    accent: Color32,
    settled: bool,
    pal: ChromePalette,
) -> (Rect, egui::Response) {
    let sense = if settled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), sense);
    let resp = if settled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    let clip = ui.clip_rect();
    let top = row.top().max(clip.top());
    let bottom = row.bottom().min(clip.bottom());
    let shown = if bottom > top {
        Rect::from_min_max(Pos2::new(row.left(), top), Pos2::new(row.right(), bottom))
    } else {
        let y = coursecraft_course::safe_clamp(row.top(), clip.top(), clip.bottom());
        Rect::from_min_size(Pos2::new(row.left(), y), egui::Vec2::ZERO)
    };
    chrome.push((kind.clone(), shown));
    if selected {
        ui.painter().rect_filled(
            row,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 0x44),
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(row, CornerRadius::same(6), pal.wash(0x0E));
    }
    focus.paint_chrome(ui, row, kind, accent, pal.drawer_bg);
    (row, resp)
}

/// The Resources, Glossary and Transcript tabs.
#[allow(clippy::too_many_arguments)]
fn draw_content_tab(
    ui: &mut Ui,
    player: &Player<'_>,
    tab: DrawerTab,
    view: &mut DrawerView,
    focus: &crate::focus::FocusManager,
    chrome: &mut Vec<(crate::focus::ChromeButton, Rect)>,
    inputs: &mut Vec<Input>,
    focus_search: &mut bool,
    accent: Color32,
    settled: bool,
    enabled: bool,
) {
    let pal = ChromePalette::for_course(player.course());
    let course = player.course();
    let rtl = player_is_rtl(player);
    let body_font = FontId::new(SIZE_BODY, FontFamily::Name("inter".into()));
    let bold_font = FontId::new(SIZE_BODY, FontFamily::Name("inter-bold".into()));
    let icon_font = FontId::new(14.0, FontFamily::Name("phosphor".into()));
    match tab {
        DrawerTab::Menu => {}
        DrawerTab::Resources => {
            ScrollArea::vertical()
                .id_salt("drawer-resources")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for resource in &course.resources {
                        let kind = crate::focus::ChromeButton::ResourceRow(resource.id.clone());
                        let (row, resp) = drawer_item(
                            ui, &kind, 34.0, false, focus, chrome, accent, settled, pal,
                        );
                        let max_res_w = (row.width() - 36.0).max(0.0);
                        let (res_pos, res_align) = if rtl {
                            (
                                Pos2::new(row.right() - 28.0, row.center().y),
                                Align2::RIGHT_CENTER,
                            )
                        } else {
                            (
                                Pos2::new(row.left() + 8.0, row.center().y),
                                Align2::LEFT_CENTER,
                            )
                        };
                        paint_truncated_text(
                            ui.painter(),
                            res_pos,
                            res_align,
                            rtl,
                            &resource.title,
                            body_font.clone(),
                            pal.drawer_text,
                            max_res_w,
                            Some(&resp),
                        );
                        ui.painter().text(
                            Pos2::new(
                                if rtl {
                                    row.left() + 12.0
                                } else {
                                    row.right() - 12.0
                                },
                                row.center().y,
                            ),
                            Align2::CENTER_CENTER,
                            Icon::ArrowSquareOut.codepoint().to_string(),
                            icon_font.clone(),
                            pal.drawer_secondary,
                        );
                        if resp.clicked() {
                            inputs.push(Input::OpenResource {
                                resource: resource.id.clone(),
                            });
                        }
                    }
                });
        }
        DrawerTab::Glossary => {
            let search_id = glossary_search_id();
            if std::mem::take(focus_search) && enabled {
                ui.memory_mut(|memory| memory.request_focus(search_id));
            }
            let search = ui.add(
                egui::TextEdit::singleline(&mut view.query)
                    .id(search_id)
                    .interactive(enabled)
                    .hint_text(course.chrome_string("glossarySearch"))
                    .desired_width(f32::INFINITY),
            );
            chrome.push((crate::focus::ChromeButton::GlossarySearch, search.rect));
            focus.paint_chrome(
                ui,
                search.rect,
                &crate::focus::ChromeButton::GlossarySearch,
                accent,
                pal.drawer_bg,
            );
            ui.add_space(6.0);
            let entries = visible_glossary(course, &view.query);
            ScrollArea::vertical()
                .id_salt("drawer-glossary")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for entry in &entries {
                        let kind = crate::focus::ChromeButton::GlossaryTerm(entry.id.clone());
                        let open = view.selected.as_deref() == Some(entry.id.as_str());
                        let (row, resp) =
                            drawer_item(ui, &kind, 30.0, open, focus, chrome, accent, settled, pal);
                        let max_term_w = (row.width() - 16.0).max(0.0);
                        let (term_pos, term_align) = if rtl {
                            (
                                Pos2::new(row.right() - 8.0, row.center().y),
                                Align2::RIGHT_CENTER,
                            )
                        } else {
                            (
                                Pos2::new(row.left() + 8.0, row.center().y),
                                Align2::LEFT_CENTER,
                            )
                        };
                        paint_truncated_text(
                            ui.painter(),
                            term_pos,
                            term_align,
                            rtl,
                            &entry.term,
                            body_font.clone(),
                            pal.drawer_text,
                            max_term_w,
                            Some(&resp),
                        );
                        if resp.clicked() {
                            view.selected = Some(entry.id.clone());
                        }
                    }
                    if let Some(entry) = entries
                        .iter()
                        .find(|entry| view.selected.as_deref() == Some(entry.id.as_str()))
                    {
                        ui.add_space(8.0);
                        ui.separator();
                        if rtl {
                            paint_wrapped_panel_text(
                                ui,
                                &entry.term,
                                bold_font.clone(),
                                pal.drawer_text,
                                true,
                            );
                        } else {
                            ui.label(
                                RichText::new(&entry.term)
                                    .font(bold_font.clone())
                                    .color(pal.drawer_text),
                            );
                        }
                        paint_wrapped_panel_text(
                            ui,
                            &entry.definition,
                            body_font.clone(),
                            pal.drawer_secondary,
                            rtl,
                        );
                    }
                });
        }
        DrawerTab::Transcript => {
            let notes = player
                .current_slide()
                .map(|slide| slide.notes.trim().to_owned())
                .unwrap_or_default();
            let text = if notes.is_empty() {
                course.chrome_string("transcriptEmpty").to_owned()
            } else {
                notes
            };
            let area = ui.available_rect_before_wrap();
            chrome.push((crate::focus::ChromeButton::TranscriptText, area));
            focus.paint_chrome(
                ui,
                area,
                &crate::focus::ChromeButton::TranscriptText,
                accent,
                pal.drawer_bg,
            );
            ScrollArea::vertical()
                .id_salt("drawer-transcript")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    paint_wrapped_panel_text(ui, &text, body_font.clone(), pal.drawer_text, rtl);
                });
        }
    }
}

/// Paint the loading screen: course title over a thin indeterminate line.
pub fn show_loading(ui: &mut Ui, title: &str) {
    let default = coursecraft_course::CHROME_STRINGS
        .iter()
        .find_map(|&(key, text)| (key == "loading").then_some(text))
        .unwrap_or("Loading");
    show_loading_text(ui, title, default);
}

/// Paint the loading screen with the course's translated fallback label.
pub fn show_loading_text(ui: &mut Ui, title: &str, loading: &str) {
    let requested = ui.available_size();
    if !requested.x.is_finite()
        || !requested.y.is_finite()
        || requested.x <= 0.0
        || requested.y <= 0.0
    {
        return;
    }
    let (full, _) = ui.allocate_exact_size(requested, Sense::hover());
    if !valid_rect(full) {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(full, CornerRadius::ZERO, PLAYER_GROUND);
    let center = full.center();
    let font = FontId::new(SIZE_TITLE, FontFamily::Name("inter-bold".into()));
    let label = if title.is_empty() { loading } else { title };
    painter.text(
        Pos2::new(center.x, center.y - 18.0),
        Align2::CENTER_CENTER,
        label,
        font,
        Color32::from_rgb(0xF2, 0xF2, 0xF5),
    );
    let line = Rect::from_center_size(Pos2::new(center.x, center.y + 14.0), vec2(180.0, 2.0));
    painter.rect_filled(line, CornerRadius::same(1), Color32::from_white_alpha(0x26));
    let time = ui.input(|i| i.time);
    let phase = ((time * 0.8) % 1.0) as f32;
    let segment = line.width() * 0.34;
    let x = line.left() + (line.width() - segment) * phase;
    let active = Rect::from_min_size(Pos2::new(x, line.top()), vec2(segment, line.height()));
    painter.rect_filled(
        active,
        CornerRadius::same(1),
        Color32::from_rgb(0x4D, 0x9D, 0xFF),
    );
    ui.ctx().request_repaint();
}

#[cfg(test)]
mod tests;
