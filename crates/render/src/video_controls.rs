//! Shared per-video control bar layout, visibility, and painting (L3).
//!
//! Used by [`crate::view::SlideView`] for live playback (both inline and
//! `video_window`), by [`crate::paint`] for the faint authoring preview when
//! `VideoControls::Always` is selected, and by [`crate::focus`] and
//! [`crate::access`] for keyboard navigation and screen-reader metadata.

use coursecraft_course::{ClipMap, VideoControls};
use coursecraft_logic::Player;
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Stroke, pos2, vec2,
};

use crate::icons::Icon;

const TIME_MIN_WIDTH: f32 = 180.0;
const MUTE_MIN_WIDTH: f32 = 96.0;
const SEEK_MIN_WIDTH: f32 = 52.0;

/// Which interactive element inside a per-video control bar is targeted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoControlKind {
    PlayPause,
    Seek,
    Mute,
}

/// Colours for a per-video control bar, derived from the course player theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoBarColors {
    pub bar: Color32,
    pub text: Color32,
    pub accent: Color32,
}

impl VideoBarColors {
    /// Build control bar colours from the active course's player theme.
    #[must_use]
    pub fn from_player(player: &Player<'_>) -> Self {
        let (bar, text, accent) = crate::player_frame::bar_colors(player);
        Self { bar, text, accent }
    }
}

/// Screen-space hit rectangles for a per-video control bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoBarLayout {
    pub bar_rect: Rect,
    pub play_rect: Rect,
    pub seek_rect: Option<Rect>,
    pub time_rect: Option<Rect>,
    pub mute_rect: Option<Rect>,
    /// True when the course language is right to left: the controls are
    /// mirrored (Play at the right, the seek bar filling from the right).
    pub rtl: bool,
}

/// Snapshot of one visible per-video control bar for painting, focus, and access.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoBarView {
    pub object: String,
    pub video_rect: Rect,
    pub layout: VideoBarLayout,
    pub colors: VideoBarColors,
    pub playing: bool,
    pub muted: bool,
    /// Effective start of the kept clip in file time (the trim start,
    /// moved forward when a removed part touches it).
    pub trim_start_ms: u64,
    /// Effective end of the kept clip in file time.
    pub clip_end_ms: Option<u64>,
    /// Position in clip time (trim start is 0, removed parts take no time).
    pub elapsed_ms: u64,
    /// Kept clip length in clip time.
    pub duration_ms: Option<u64>,
    /// The clip's one time map, for converting a bar position (clip time)
    /// to the file-time seek the runtime expects.
    pub clip_map: ClipMap,
    pub time_text: String,
    pub focused_control: Option<VideoControlKind>,
    pub scale: f32,
}

impl VideoBarView {
    /// Return the screen-space rect of `control`, if it is present in the layout.
    #[must_use]
    pub fn control_rect(&self, control: VideoControlKind) -> Option<Rect> {
        match control {
            VideoControlKind::PlayPause => Some(self.layout.play_rect),
            VideoControlKind::Seek => self.layout.seek_rect,
            VideoControlKind::Mute => self.layout.mute_rect,
        }
    }

    /// File-time position at `clip_ms` in clip time (past the end gives
    /// the effective end), for the seek a bar interaction sends.
    #[must_use]
    pub fn file_ms_at_clip_ms(&self, clip_ms: u64) -> u64 {
        self.clip_map
            .clip_to_file_ms(clip_ms)
            .or_else(|| self.clip_map.effective_end_ms())
            .unwrap_or_else(|| self.clip_map.effective_start_ms())
    }

    /// Playback progress fraction in `0.0..=1.0` within the kept clip.
    #[must_use]
    pub fn progress(&self) -> f32 {
        match self.duration_ms {
            Some(dur) if dur > 0 => (self.elapsed_ms as f64 / dur as f64).clamp(0.0, 1.0) as f32,
            _ => 0.0,
        }
    }
}

/// Whether a video's per-video control bar should be visible right now.
#[must_use]
pub fn video_bar_visible(
    controls: VideoControls,
    playing: bool,
    hovered: bool,
    bar_focused: bool,
) -> bool {
    match controls {
        VideoControls::None => false,
        VideoControls::Always => true,
        VideoControls::OnHover => hovered || bar_focused || !playing,
    }
}

/// Compute the layout of the per-video control bar inside `video_rect`.
///
/// Returns `None` for non-finite, non-positive, or tiny (`< 8.0` px) rects or
/// non-finite/non-positive `scale`. Progressively hides time, mute, and seek
/// controls as the bar narrows so small videos never overlap or panic.
#[must_use]
pub fn video_controls_layout(video_rect: Rect, scale: f32) -> Option<VideoBarLayout> {
    video_controls_layout_rtl(video_rect, scale, false)
}

/// Like [`video_controls_layout`], mirrored for a right-to-left course:
/// Play sits at the right edge, mute and time at the left, and the seek
/// track fills from right to left.
#[must_use]
pub fn video_controls_layout_rtl(
    video_rect: Rect,
    scale: f32,
    rtl: bool,
) -> Option<VideoBarLayout> {
    if !video_rect.is_finite()
        || !scale.is_finite()
        || scale <= 0.0
        || video_rect.width() < 8.0
        || video_rect.height() < 8.0
    {
        return None;
    }

    let max_h = (video_rect.height() * 0.45).max(1.0);
    let min_h = 18.0_f32.min(max_h);
    let bar_h = (32.0 * scale).clamp(min_h, max_h).min(video_rect.height());
    let bar_top = (video_rect.bottom() - bar_h).max(video_rect.top());
    let bar_rect = Rect::from_min_max(pos2(video_rect.left(), bar_top), video_rect.right_bottom());

    let width = bar_rect.width();
    let pad = (6.0 * scale).min(width * 0.15);
    let gap = (4.0 * scale).min(width * 0.08);
    let avail_w = (width - 2.0 * pad).max(4.0);
    let btn_size = (bar_h - 4.0 * scale).max(4.0).min(avail_w).min(bar_h);
    let btn_top = bar_rect.center().y - btn_size * 0.5;

    let play_rect = Rect::from_min_size(
        pos2(bar_rect.left() + pad, btn_top),
        vec2(btn_size, btn_size),
    )
    .intersect(bar_rect);

    let show_seek = width >= SEEK_MIN_WIDTH * scale;
    let show_mute = width >= MUTE_MIN_WIDTH * scale;
    let show_time = width >= TIME_MIN_WIDTH * scale;

    let mut right_edge = bar_rect.right() - pad;

    let mute_rect = if show_mute && right_edge - btn_size > play_rect.right() + gap {
        let r = Rect::from_min_size(
            pos2(right_edge - btn_size, btn_top),
            vec2(btn_size, btn_size),
        )
        .intersect(bar_rect);
        right_edge = r.left() - gap;
        Some(r)
    } else {
        None
    };

    let time_w = (76.0 * scale).min((right_edge - play_rect.right() - gap).max(0.0));
    let time_rect = if show_time && time_w >= 36.0 * scale {
        let r = Rect::from_min_max(
            pos2(right_edge - time_w, bar_rect.top()),
            pos2(right_edge, bar_rect.bottom()),
        )
        .intersect(bar_rect);
        right_edge = r.left() - gap;
        Some(r)
    } else {
        None
    };

    let seek_left = play_rect.right() + gap;
    let seek_rect = if show_seek && right_edge - seek_left >= 8.0 * scale.min(1.0) {
        Some(
            Rect::from_min_max(
                pos2(seek_left, bar_rect.top()),
                pos2(right_edge, bar_rect.bottom()),
            )
            .intersect(bar_rect),
        )
    } else {
        None
    };

    let layout = VideoBarLayout {
        bar_rect,
        play_rect,
        seek_rect,
        time_rect,
        mute_rect,
        rtl,
    };
    if !rtl {
        return Some(layout);
    }
    let mirror = |rect: Rect| crate::chrome::mirror_rect_x(rect, bar_rect);
    Some(VideoBarLayout {
        play_rect: mirror(layout.play_rect),
        seek_rect: layout.seek_rect.map(mirror),
        time_rect: layout.time_rect.map(mirror),
        mute_rect: layout.mute_rect.map(mirror),
        ..layout
    })
}

/// Format milliseconds as `m:ss` using pure integer arithmetic.
#[must_use]
pub fn format_mm_ss(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}

/// Format the kept-clip time label (`"m:ss / m:ss"` or `"m:ss"` if duration unknown).
#[must_use]
pub fn format_time_label(elapsed_ms: u64, duration_ms: Option<u64>) -> String {
    match duration_ms {
        Some(dur) => format!("{} / {}", format_mm_ss(elapsed_ms), format_mm_ss(dur)),
        None => format_mm_ss(elapsed_ms),
    }
}

/// Map a pointer X coordinate inside `seek_rect` to a file-time seek position in ms.
#[must_use]
pub fn seek_ms_from_pos(pos: Pos2, seek_rect: Rect, trim_start_ms: u64, duration_ms: u64) -> u64 {
    seek_ms_from_pos_rtl(pos, seek_rect, trim_start_ms, duration_ms, false)
}

/// Map a pointer X coordinate inside `seek_rect` to a clip-time position:
/// the fraction along the track times the kept clip length. A drag along
/// the bar therefore crosses a join between kept parts smoothly, with no
/// dead stretch for a removed part.
#[must_use]
pub fn seek_clip_ms_from_pos_rtl(
    pos: Pos2,
    seek_rect: Rect,
    duration_ms: u64,
    rtl: bool,
) -> Option<u64> {
    if !pos.x.is_finite() || !seek_rect.is_finite() {
        return None;
    }
    let w = seek_rect.width().max(1.0);
    let raw = if rtl {
        (seek_rect.right() - pos.x) / w
    } else {
        (pos.x - seek_rect.left()) / w
    };
    let frac = if raw.is_nan() {
        0.0
    } else {
        raw.clamp(0.0, 1.0) as f64
    };
    let offset = (frac * duration_ms as f64).round().max(0.0) as u64;
    Some(offset.min(duration_ms))
}

/// Like [`seek_clip_ms_from_pos_rtl`], converted to the file-time seek the
/// runtime expects through `map`. A non-finite pointer or rect, or a clip
/// of unknown length, seeks to the first kept position.
#[must_use]
pub fn seek_file_ms_from_pos_rtl(pos: Pos2, seek_rect: Rect, map: &ClipMap, rtl: bool) -> u64 {
    let Some(duration_ms) = map.clip_length_ms() else {
        return map.effective_start_ms();
    };
    let Some(clip_ms) = seek_clip_ms_from_pos_rtl(pos, seek_rect, duration_ms, rtl) else {
        return map.effective_start_ms();
    };
    map.clip_to_file_ms(clip_ms)
        .or_else(|| map.effective_end_ms())
        .unwrap_or_else(|| map.effective_start_ms())
}

/// Like [`seek_ms_from_pos`], mirrored for a right-to-left course: the right
/// edge of the track is the start, so a click there seeks to the beginning.
#[must_use]
pub fn seek_ms_from_pos_rtl(
    pos: Pos2,
    seek_rect: Rect,
    trim_start_ms: u64,
    duration_ms: u64,
    rtl: bool,
) -> u64 {
    if !pos.x.is_finite() || !seek_rect.is_finite() {
        return trim_start_ms;
    }
    let w = seek_rect.width().max(1.0);
    let raw = if rtl {
        (seek_rect.right() - pos.x) / w
    } else {
        (pos.x - seek_rect.left()) / w
    };
    let frac = if raw.is_nan() {
        0.0
    } else {
        raw.clamp(0.0, 1.0) as f64
    };
    let offset = (frac * duration_ms as f64).round().max(0.0) as u64;
    trim_start_ms.saturating_add(offset.min(duration_ms))
}

/// Paint a live per-video control bar.
pub fn paint_video_bar(painter: &Painter, view: &VideoBarView) {
    let layout = &view.layout;
    if !layout.bar_rect.is_finite() || !layout.play_rect.is_finite() {
        return;
    }
    let scale = if view.scale.is_finite() {
        view.scale.clamp(0.25, 8.0)
    } else {
        1.0
    };
    let bar = view.colors.bar;
    let text = view.colors.text;
    let accent = view.colors.accent;

    painter.rect_filled(layout.bar_rect, CornerRadius::ZERO, bar);

    let icon_size = (layout.play_rect.height() * 0.62).clamp(4.0, (18.0 * scale).max(4.0));
    let play_icon = if view.playing {
        Icon::Pause
    } else {
        Icon::Play
    };
    painter.text(
        layout.play_rect.center(),
        Align2::CENTER_CENTER,
        play_icon.codepoint().to_string(),
        FontId::new(icon_size, FontFamily::Name("phosphor-fill".into())),
        text,
    );

    if let Some(seek_rect) = layout.seek_rect
        && seek_rect.is_finite()
    {
        paint_seek_track(
            painter,
            seek_rect,
            view.progress(),
            text,
            accent,
            scale,
            layout.rtl,
        );
    }

    if let Some(time_rect) = layout.time_rect
        && time_rect.is_finite()
    {
        let font_px = (11.0 * scale).clamp(8.0, (14.0 * scale).max(8.0));
        let lay_out = |size: f32| {
            painter.layout_no_wrap(
                view.time_text.clone(),
                FontId::new(size, FontFamily::Monospace),
                text,
            )
        };
        let mut galley = lay_out(font_px);
        // Clear of the buttons beside it, however long the clip or small the bar.
        let room = (time_rect.width() - 6.0 * scale).max(1.0);
        if galley.size().x > room {
            galley = lay_out((font_px * room / galley.size().x).max(1.0));
        }
        let pos = time_rect.center() - galley.size() * 0.5;
        painter.galley(pos, galley, text);
    }

    if let Some(mute_rect) = layout.mute_rect
        && mute_rect.is_finite()
    {
        let mute_icon = if view.muted {
            Icon::SpeakerSlash
        } else {
            Icon::SpeakerHigh
        };
        painter.text(
            mute_rect.center(),
            Align2::CENTER_CENTER,
            mute_icon.codepoint().to_string(),
            FontId::new(icon_size, FontFamily::Name("phosphor-fill".into())),
            text,
        );
    }
}

/// Paint a faint (~55% alpha) authoring-canvas preview of the control bar when
/// `VideoControls::Always` is selected.
pub fn paint_video_bar_preview(
    painter: &Painter,
    video_rect: Rect,
    scale: f32,
    bar_color: Color32,
    text_color: Color32,
    accent: Color32,
) {
    paint_video_bar_preview_rtl(
        painter, video_rect, scale, bar_color, text_color, accent, false, None,
    );
}

/// Like [`paint_video_bar_preview`], mirrored for a right-to-left course. `length_ms` is how
/// long the clip plays, when it is known.
#[allow(clippy::too_many_arguments)]
pub fn paint_video_bar_preview_rtl(
    painter: &Painter,
    video_rect: Rect,
    scale: f32,
    bar_color: Color32,
    text_color: Color32,
    accent: Color32,
    rtl: bool,
    length_ms: Option<u64>,
) {
    let Some(layout) = video_controls_layout_rtl(video_rect, scale, rtl) else {
        return;
    };
    let faint = |c: Color32| c.linear_multiply(0.55);
    let view = VideoBarView {
        object: String::new(),
        video_rect,
        layout,
        colors: VideoBarColors {
            bar: faint(bar_color),
            text: faint(text_color),
            accent: faint(accent),
        },
        playing: false,
        muted: false,
        trim_start_ms: 0,
        clip_end_ms: length_ms,
        elapsed_ms: 0,
        duration_ms: length_ms,
        clip_map: ClipMap::new(None, &[], length_ms),
        time_text: format_time_label(0, length_ms),
        focused_control: None,
        scale,
    };
    paint_video_bar(painter, &view);
}

fn paint_seek_track(
    painter: &Painter,
    seek_rect: Rect,
    progress: f32,
    text: Color32,
    accent: Color32,
    scale: f32,
    rtl: bool,
) {
    let pad = (4.0 * scale).min(seek_rect.width().max(0.0) * 0.1);
    let track_left = seek_rect.left() + pad;
    let track_right = (seek_rect.right() - pad).max(track_left + 1.0);
    let track_h = (4.0 * scale).clamp(2.0, (6.0 * scale).max(2.0));
    let cy = seek_rect.center().y;
    let track_rect = Rect::from_min_max(
        pos2(track_left, cy - track_h * 0.5),
        pos2(track_right, cy + track_h * 0.5),
    );
    let radius = CornerRadius::same((track_h * 0.5).round().clamp(1.0, 255.0) as u8);
    painter.rect_filled(track_rect, radius, text.linear_multiply(0.3));

    let clamped_progress = if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let handle_x = crate::chrome::slider_handle_x(track_rect, clamped_progress, rtl);
    let fill_rect = crate::chrome::slider_fill_rect(track_rect, clamped_progress, rtl);
    if fill_rect.width() > 0.0 {
        painter.rect_filled(fill_rect, radius, accent);
    }

    let thumb_r = (5.0 * scale).clamp(2.5, (7.0 * scale).max(2.5));
    painter.circle_filled(pos2(handle_x, cy), thumb_r, text);
    painter.circle_stroke(pos2(handle_x, cy), thumb_r, Stroke::new(1.0, accent));
}
