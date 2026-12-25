//! Video Editor modal window (M85 step s4).
//!
//! Native-only destructive video editing (trim, cut, crop, audio volume & fades)
//! with preview scrubbing, thumbnail strip, interactive crop overlay, internal
//! undo/redo, and a cancellable background render thread producing a new MP4
//! asset via one `media.apply_edits` engine command (leaving the original asset
//! in the media store so course undo restores it). Disabled on web.

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use coursecraft_course::{CropRect, MediaCut, MediaEdit, ObjectKind, Trim};
use egui::{
    Color32, CornerRadius, DragValue, Id, Key, Modifiers, Pos2, Rect, RichText, Sense, Stroke, Ui,
    pos2, vec2,
};

use crate::Editor;
use crate::audio_editor::{format_mmss_t, ms_to_x, normalised_selection, x_to_ms};
use crate::crop::CropHandle;
use crate::dialog::Dialog;

/// Minimum normalized crop width or height (`0.05` = 5% of frame).
pub const MIN_CROP_SIZE: f32 = 0.05;

/// Minimum and maximum volume percentage slider/spinner bounds.
const MIN_VOLUME_PERCENT: f32 = 0.0;
const MAX_VOLUME_PERCENT: f32 = 400.0;

/// Default fade duration in milliseconds when no range is selected.
const DEFAULT_FADE_MS: u64 = 1_000;

/// Number of evenly spaced thumbnails loaded into the strip.
#[cfg(not(target_arch = "wasm32"))]
const THUMB_COUNT: usize = 10;

/// Maximum decoded width for thumbnail strip frames.
#[cfg(not(target_arch = "wasm32"))]
const THUMB_MAX_WIDTH: u32 = 160;

/// Maximum decoded width for the interactive preview frame.
#[cfg(not(target_arch = "wasm32"))]
const PREVIEW_MAX_WIDTH: u32 = 720;

/// Crop aspect ratio presets in the Video Editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AspectPreset {
    #[default]
    Free,
    Widescreen16x9,
    Standard4x3,
    Square1x1,
}

impl AspectPreset {
    /// All presets in UI button order.
    pub const ALL: [Self; 4] = [
        Self::Free,
        Self::Widescreen16x9,
        Self::Standard4x3,
        Self::Square1x1,
    ];

    /// Display label for the aspect selector.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Free => "Free",
            Self::Widescreen16x9 => "16:9",
            Self::Standard4x3 => "4:3",
            Self::Square1x1 => "1:1",
        }
    }

    /// Target width / height ratio in pixel space, or `None` for free crop.
    #[must_use]
    pub const fn target_ratio(self) -> Option<f32> {
        match self {
            Self::Free => None,
            Self::Widescreen16x9 => Some(16.0 / 9.0),
            Self::Standard4x3 => Some(4.0 / 3.0),
            Self::Square1x1 => Some(1.0),
        }
    }
}

/// Sanitize and constrain `rect` to `0.0..=1.0`, minimum size [`MIN_CROP_SIZE`],
/// and `aspect` in pixel space when `aspect != AspectPreset::Free`.
#[must_use]
pub fn constrain_crop(
    rect: CropRect,
    video_w: u32,
    video_h: u32,
    aspect: AspectPreset,
) -> CropRect {
    let mut x = if rect.x.is_finite() {
        rect.x.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut y = if rect.y.is_finite() {
        rect.y.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut w = if rect.w.is_finite() {
        rect.w.clamp(MIN_CROP_SIZE, 1.0)
    } else {
        1.0
    };
    let mut h = if rect.h.is_finite() {
        rect.h.clamp(MIN_CROP_SIZE, 1.0)
    } else {
        1.0
    };

    if let Some(target_ratio) = aspect.target_ratio()
        && video_w > 0
        && video_h > 0
    {
        let norm_ratio = target_ratio * (video_h as f32) / (video_w as f32);
        if norm_ratio.is_finite() && norm_ratio > 0.0 {
            if w / norm_ratio <= h {
                h = w / norm_ratio;
            } else {
                w = h * norm_ratio;
            }
            if w < MIN_CROP_SIZE {
                w = MIN_CROP_SIZE;
                h = w / norm_ratio;
            }
            if h < MIN_CROP_SIZE {
                h = MIN_CROP_SIZE;
                w = h * norm_ratio;
            }
            if w > 1.0 {
                w = 1.0;
                h = w / norm_ratio;
            }
            if h > 1.0 {
                h = 1.0;
                w = h * norm_ratio;
            }
        }
    }

    w = w.clamp(MIN_CROP_SIZE, 1.0);
    h = h.clamp(MIN_CROP_SIZE, 1.0);
    x = x.clamp(0.0, (1.0 - w).max(0.0));
    y = y.clamp(0.0, (1.0 - h).max(0.0));

    CropRect { x, y, w, h }
}

/// Build a constrained [`CropRect`] from two normalized drag endpoints in `0.0..=1.0`.
#[must_use]
pub fn crop_from_drag(
    start_uv: (f32, f32),
    end_uv: (f32, f32),
    video_w: u32,
    video_h: u32,
    aspect: AspectPreset,
) -> CropRect {
    let sx = sanitize_uv(start_uv.0);
    let sy = sanitize_uv(start_uv.1);
    let ex = sanitize_uv(end_uv.0);
    let ey = sanitize_uv(end_uv.1);

    let dx = ex - sx;
    let dy = ey - sy;
    let raw = CropRect {
        x: sx.min(ex),
        y: sy.min(ey),
        w: dx.abs(),
        h: dy.abs(),
    };
    let mut out = constrain_crop(raw, video_w, video_h, aspect);

    let max_x = (1.0 - out.w).max(0.0);
    let max_y = (1.0 - out.h).max(0.0);
    out.x = if dx < 0.0 {
        (sx - out.w).clamp(0.0, max_x)
    } else {
        sx.clamp(0.0, max_x)
    };
    out.y = if dy < 0.0 {
        (sy - out.h).clamp(0.0, max_y)
    } else {
        sy.clamp(0.0, max_y)
    };
    out
}

/// Compute resulting duration in milliseconds after `KeepRange` and `CutRange` edits.
#[must_use]
pub fn effective_duration_ms(original_ms: u64, edits: &[MediaEdit]) -> u64 {
    let mut cur = original_ms;
    for edit in edits {
        match *edit {
            MediaEdit::KeepRange { start_ms, end_ms } => {
                let s = start_ms.min(cur);
                let e = end_ms.min(cur);
                cur = e.saturating_sub(s);
            }
            MediaEdit::CutRange { start_ms, end_ms } => {
                let s = start_ms.min(cur);
                let e = end_ms.min(cur);
                cur = cur.saturating_sub(e.saturating_sub(s));
            }
            MediaEdit::InsertSilence { duration_ms, .. } => {
                cur = cur.saturating_add(duration_ms);
            }
            MediaEdit::FadeIn { .. }
            | MediaEdit::FadeOut { .. }
            | MediaEdit::Volume { .. }
            | MediaEdit::Crop { .. } => {}
        }
    }
    cur
}

/// Map an edited timeline timestamp in `[0, effective_duration_ms]` back to a
/// timestamp in the original source video.
#[must_use]
pub fn map_edited_ms_to_source_ms(edited_ms: u64, original_ms: u64, edits: &[MediaEdit]) -> u64 {
    if original_ms == 0 {
        return 0;
    }
    let mut segments = vec![(0_u64, original_ms)];
    for edit in edits {
        match *edit {
            MediaEdit::KeepRange { start_ms, end_ms } => {
                segments = slice_segments(&segments, start_ms, end_ms);
            }
            MediaEdit::CutRange { start_ms, end_ms } => {
                segments = cut_segments(&segments, start_ms, end_ms);
            }
            MediaEdit::InsertSilence { .. }
            | MediaEdit::FadeIn { .. }
            | MediaEdit::FadeOut { .. }
            | MediaEdit::Volume { .. }
            | MediaEdit::Crop { .. } => {}
        }
    }

    let mut rem = edited_ms;
    for &(seg_start, seg_end) in &segments {
        let len = seg_end.saturating_sub(seg_start);
        if rem < len {
            return seg_start.saturating_add(rem);
        }
        rem = rem.saturating_sub(len);
    }
    segments.last().map_or(0, |(_, end)| *end)
}

fn slice_segments(segments: &[(u64, u64)], start_ms: u64, end_ms: u64) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    let mut pos = 0_u64;
    for &(seg_start, seg_end) in segments {
        let len = seg_end.saturating_sub(seg_start);
        let ov_start = pos.max(start_ms);
        let ov_end = pos.saturating_add(len).min(end_ms);
        if ov_start < ov_end {
            out.push((
                seg_start.saturating_add(ov_start.saturating_sub(pos)),
                seg_start.saturating_add(ov_end.saturating_sub(pos)),
            ));
        }
        pos = pos.saturating_add(len);
    }
    out
}

fn cut_segments(segments: &[(u64, u64)], start_ms: u64, end_ms: u64) -> Vec<(u64, u64)> {
    let mut out: Vec<(u64, u64)> = Vec::new();
    let mut pos = 0_u64;
    for &(seg_start, seg_end) in segments {
        let len = seg_end.saturating_sub(seg_start);
        let before_end = pos.saturating_add(len).min(start_ms);
        if pos < before_end {
            out.push((
                seg_start,
                seg_start.saturating_add(before_end.saturating_sub(pos)),
            ));
        }
        let after_start = pos.max(end_ms);
        if after_start < pos.saturating_add(len) {
            out.push((
                seg_start.saturating_add(after_start.saturating_sub(pos)),
                seg_start.saturating_add(len),
            ));
        }
        pos = pos.saturating_add(len);
    }
    out
}

fn sanitize_uv(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Active interactive drag inside the preview crop overlay.
#[derive(Debug, Clone, Copy, PartialEq)]
enum CropDrag {
    New {
        start_uv: (f32, f32),
    },
    Move {
        start_uv: (f32, f32),
        initial: CropRect,
    },
    Handle {
        handle: CropHandle,
        initial: CropRect,
    },
}

/// Temporary file removed automatically once all owners drop their `Arc`.
#[cfg(not(target_arch = "wasm32"))]
struct TempVideoPath(PathBuf);

#[cfg(not(target_arch = "wasm32"))]
impl Drop for TempVideoPath {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Background video render job state on desktop builds.
#[cfg(not(target_arch = "wasm32"))]
pub struct VideoSaveJob {
    pub progress: Arc<AtomicU32>,
    pub cancel: Arc<AtomicBool>,
    pub rx: std::sync::mpsc::Receiver<Result<Vec<u8>, String>>,
    pub target_slide: String,
    pub target_object: String,
    pub original_src: String,
    pub edits: Vec<MediaEdit>,
    pub duration_ms: u64,
    pub include_cuts: bool,
    /// Trim and removed parts the editor opened with, checked again
    /// when the render finishes.
    pub opened_trim: Option<Trim>,
    pub opened_cuts: Vec<MediaCut>,
    pub captions_src: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for VideoSaveJob {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct CancelOnDrop(Arc<AtomicBool>);

#[cfg(not(target_arch = "wasm32"))]
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Modal state for the Video Editor window.
pub struct VideoEditorState {
    pub open: bool,
    pub slide_id: String,
    pub object_id: String,
    pub original_src: String,
    pub video_size: (u32, u32),
    pub original_duration_ms: u64,
    pub has_audio: bool,
    pub trim: Option<Trim>,
    pub cuts: Vec<MediaCut>,
    pub edits: Vec<MediaEdit>,
    pub redo_edits: Vec<MediaEdit>,
    pub selection: Option<(u64, u64)>,
    pub playhead_ms: u64,
    pub crop: Option<CropRect>,
    pub aspect: AspectPreset,
    pub volume_percent: f32,
    pub fade_in_ms: u64,
    pub fade_out_ms: u64,
    pub error: Option<String>,
    strip_drag_anchor_ms: Option<u64>,
    crop_drag: Option<CropDrag>,
    /// Preview decoder; declared before `temp_video` so its open file handle
    /// closes before `TempVideoPath::drop` removes the file (required on Windows).
    #[cfg(not(target_arch = "wasm32"))]
    preview_decoder: Option<coursecraft_video::VideoFile>,
    #[cfg(not(target_arch = "wasm32"))]
    temp_video: Option<Arc<TempVideoPath>>,
    #[cfg(not(target_arch = "wasm32"))]
    preview_source_ms: Option<u64>,
    #[cfg(not(target_arch = "wasm32"))]
    preview_texture: Option<egui::TextureHandle>,
    #[cfg(not(target_arch = "wasm32"))]
    pub thumbs: Vec<(u64, egui::ColorImage)>,
    #[cfg(not(target_arch = "wasm32"))]
    thumb_textures: Vec<(u64, egui::TextureHandle)>,
    #[cfg(not(target_arch = "wasm32"))]
    thumb_rx: Option<std::sync::mpsc::Receiver<(u64, egui::ColorImage)>>,
    #[cfg(not(target_arch = "wasm32"))]
    thumb_cancel: Option<CancelOnDrop>,
    #[cfg(not(target_arch = "wasm32"))]
    pub save_job: Option<VideoSaveJob>,
}

impl Default for VideoEditorState {
    fn default() -> Self {
        Self {
            open: false,
            slide_id: String::new(),
            object_id: String::new(),
            original_src: String::new(),
            video_size: (0, 0),
            original_duration_ms: 0,
            has_audio: false,
            trim: None,
            cuts: Vec::new(),
            edits: Vec::new(),
            redo_edits: Vec::new(),
            selection: None,
            playhead_ms: 0,
            crop: None,
            aspect: AspectPreset::Free,
            volume_percent: 100.0,
            fade_in_ms: DEFAULT_FADE_MS,
            fade_out_ms: DEFAULT_FADE_MS,
            error: None,
            strip_drag_anchor_ms: None,
            crop_drag: None,
            #[cfg(not(target_arch = "wasm32"))]
            preview_decoder: None,
            #[cfg(not(target_arch = "wasm32"))]
            temp_video: None,
            #[cfg(not(target_arch = "wasm32"))]
            preview_source_ms: None,
            #[cfg(not(target_arch = "wasm32"))]
            preview_texture: None,
            #[cfg(not(target_arch = "wasm32"))]
            thumbs: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            thumb_textures: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            thumb_rx: None,
            #[cfg(not(target_arch = "wasm32"))]
            thumb_cancel: None,
            #[cfg(not(target_arch = "wasm32"))]
            save_job: None,
        }
    }
}

impl VideoEditorState {
    /// Resulting duration in milliseconds after applying all pending edits.
    #[must_use]
    pub fn duration_ms(&self) -> u64 {
        effective_duration_ms(self.original_duration_ms, &self.edits)
    }

    /// True while a background save render is running.
    #[must_use]
    pub fn is_saving(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.save_job.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    /// Validate and push one edit operation onto the working stack.
    pub fn apply_op(&mut self, op: MediaEdit) -> Result<(), String> {
        if self.original_duration_ms == 0 {
            let msg = tl!("No video loaded.").to_owned();
            self.error = Some(msg.clone());
            return Err(msg);
        }
        self.edits.push(op);
        if let Err(reason) = coursecraft_course::validate_media_edits(
            &self.edits,
            Some(self.original_duration_ms),
            true,
        ) {
            self.edits.pop();
            let msg = craft_i18n::fmt(
                tl!("Could not apply edit: {reason}"),
                &[("reason", &reason)],
            );
            self.error = Some(msg.clone());
            return Err(msg);
        }
        self.redo_edits.clear();
        self.sync_crop_from_edits();
        self.clamp_selection_and_playhead();
        self.invalidate_preview();
        self.error = None;
        Ok(())
    }

    /// Keep only the selected time range (`MediaEdit::KeepRange`).
    pub fn trim_to_selection(&mut self) -> Result<(), String> {
        let Some((start_ms, end_ms)) = self.selection else {
            let msg = tl!("Select a range first.").to_owned();
            self.error = Some(msg.clone());
            return Err(msg);
        };
        self.apply_op(MediaEdit::KeepRange { start_ms, end_ms })
    }

    /// Delete the selected time range (`MediaEdit::CutRange`).
    pub fn delete_selection(&mut self) -> Result<(), String> {
        let Some((start_ms, end_ms)) = self.selection else {
            let msg = tl!("Select a range first.").to_owned();
            self.error = Some(msg.clone());
            return Err(msg);
        };
        self.apply_op(MediaEdit::CutRange { start_ms, end_ms })
    }

    /// Set the active crop overlay and record a single `MediaEdit::Crop` in `edits`.
    ///
    /// Replaces any prior `MediaEdit::Crop` in `edits` so `apply_video_edits`
    /// receives the exact selected crop rather than compounding crops.
    pub fn set_crop(&mut self, rect: CropRect) {
        let constrained = constrain_crop(rect, self.video_size.0, self.video_size.1, self.aspect);
        if self.crop == Some(constrained)
            && self
                .edits
                .iter()
                .any(|e| matches!(e, MediaEdit::Crop { rect: r } if *r == constrained))
        {
            return;
        }
        self.crop = Some(constrained);
        if self.original_duration_ms == 0 {
            return;
        }
        let prev = self.edits.clone();
        self.edits.retain(|e| !matches!(e, MediaEdit::Crop { .. }));
        self.edits.push(MediaEdit::Crop { rect: constrained });
        if let Err(reason) = coursecraft_course::validate_media_edits(
            &self.edits,
            Some(self.original_duration_ms),
            true,
        ) {
            self.edits = prev;
            self.sync_crop_from_edits();
            self.error = Some(craft_i18n::fmt(
                tl!("Could not apply edit: {reason}"),
                &[("reason", &reason)],
            ));
            return;
        }
        self.redo_edits.clear();
        self.error = None;
    }

    /// Update the aspect preset and constrain any active crop rectangle.
    pub fn set_aspect(&mut self, aspect: AspectPreset) {
        self.aspect = aspect;
        if let Some(rect) = self.crop {
            self.set_crop(rect);
        }
    }

    /// Clear the active crop overlay and remove any pending `MediaEdit::Crop`.
    pub fn reset_crop(&mut self) {
        self.crop = None;
        self.crop_drag = None;
        self.edits.retain(|e| !matches!(e, MediaEdit::Crop { .. }));
        self.redo_edits
            .retain(|e| !matches!(e, MediaEdit::Crop { .. }));
        self.error = None;
    }

    /// Scale audio amplitude by `self.volume_percent` over the selection or whole clip.
    pub fn apply_volume(&mut self) -> Result<(), String> {
        if !self.has_audio {
            let msg = tl!("This video has no audio track.").to_owned();
            self.error = Some(msg.clone());
            return Err(msg);
        }
        let pct = if self.volume_percent.is_finite() {
            self.volume_percent
                .clamp(MIN_VOLUME_PERCENT, MAX_VOLUME_PERCENT)
        } else {
            100.0
        };
        self.volume_percent = pct;
        let gain = pct / 100.0;
        let (start_ms, end_ms) = match self.selection {
            Some((s, e)) => (Some(s), Some(e)),
            None => (None, None),
        };
        self.apply_op(MediaEdit::Volume {
            start_ms,
            end_ms,
            gain,
        })
    }

    /// Apply a linear fade-in over the selection, or `fade_in_ms` from the start.
    pub fn fade_in(&mut self) -> Result<(), String> {
        if !self.has_audio {
            let msg = tl!("This video has no audio track.").to_owned();
            self.error = Some(msg.clone());
            return Err(msg);
        }
        let dur = self.duration_ms();
        let (start_ms, end_ms) = self
            .selection
            .unwrap_or_else(|| (0, self.fade_in_ms.max(1).min(dur)));
        self.apply_op(MediaEdit::FadeIn { start_ms, end_ms })
    }

    /// Apply a linear fade-out over the selection, or `fade_out_ms` before the end.
    pub fn fade_out(&mut self) -> Result<(), String> {
        if !self.has_audio {
            let msg = tl!("This video has no audio track.").to_owned();
            self.error = Some(msg.clone());
            return Err(msg);
        }
        let dur = self.duration_ms();
        let (start_ms, end_ms) = self
            .selection
            .unwrap_or_else(|| (dur.saturating_sub(self.fade_out_ms.max(1)), dur));
        self.apply_op(MediaEdit::FadeOut { start_ms, end_ms })
    }

    /// Undo the latest edit inside the Video Editor window.
    pub fn undo_edit(&mut self) -> bool {
        let Some(op) = self.edits.pop() else {
            return false;
        };
        self.redo_edits.push(op);
        self.sync_crop_from_edits();
        self.clamp_selection_and_playhead();
        self.invalidate_preview();
        self.error = None;
        true
    }

    /// Redo the last undone edit inside the Video Editor window.
    pub fn redo_edit(&mut self) -> bool {
        let Some(op) = self.redo_edits.pop() else {
            return false;
        };
        self.edits.push(op);
        if let Err(reason) = coursecraft_course::validate_media_edits(
            &self.edits,
            Some(self.original_duration_ms),
            true,
        ) {
            if let Some(failed) = self.edits.pop() {
                self.redo_edits.push(failed);
            }
            self.error = Some(craft_i18n::fmt(
                tl!("Could not apply edit: {reason}"),
                &[("reason", &reason)],
            ));
            return false;
        }
        self.sync_crop_from_edits();
        self.clamp_selection_and_playhead();
        self.invalidate_preview();
        self.error = None;
        true
    }

    fn sync_crop_from_edits(&mut self) {
        self.crop = self.edits.iter().rev().find_map(|e| match *e {
            MediaEdit::Crop { rect } => Some(rect),
            _ => None,
        });
    }

    fn clamp_selection_and_playhead(&mut self) {
        let dur = self.duration_ms();
        self.playhead_ms = self.playhead_ms.min(dur);
        self.selection = self.selection.and_then(|(s, e)| {
            let s = s.min(dur);
            let e = e.min(dur);
            (s < e).then_some((s, e))
        });
    }

    fn invalidate_preview(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.preview_source_ms = None;
        }
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn temp_video_path(&self) -> Option<PathBuf> {
        self.temp_video.as_ref().map(|temp| temp.0.clone())
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn has_preview_decoder(&self) -> bool {
        self.preview_decoder.is_some()
    }
}

impl Editor {
    /// Open the Video Editor modal for `object_id` on `slide_id`.
    ///
    /// On native builds, decodes video metadata, opens a preview decoder, and
    /// spawns a background thread to generate evenly spaced thumbnails. If the
    /// asset is missing or fails to decode, opens with an error message and
    /// leaves the course and media library unchanged.
    pub fn open_video_editor(&mut self, slide_id: &str, object_id: &str) {
        let Some((src, trim, cuts)) = self
            .session
            .course
            .slide(slide_id)
            .and_then(|s| s.object(object_id))
            .and_then(|(o, _)| match &o.kind {
                ObjectKind::Video {
                    src, trim, cuts, ..
                } => Some((src.clone(), *trim, cuts.clone())),
                _ => None,
            })
        else {
            return;
        };

        close_video_editor(self);
        let mut state = VideoEditorState {
            open: true,
            slide_id: slide_id.to_owned(),
            object_id: object_id.to_owned(),
            original_src: src.clone(),
            // Trim and removed parts start the edit stack, so saving
            // renders them out instead of bringing them back.
            edits: cut_edits(trim, &cuts, None),
            trim,
            cuts,
            ..VideoEditorState::default()
        };

        if cfg!(target_arch = "wasm32") || !self.file_ops_available {
            state.error = Some(tl!("Video editing needs the desktop app").to_owned());
            self.ui.video_editor = state;
            return;
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            match self.media.get(&src) {
                None => {
                    state.error =
                        Some(tl!("Video file not found in the media library.").to_owned());
                }
                Some(bytes) => {
                    init_native_video_state(&mut state, &src, bytes);
                }
            }
        }

        self.ui.video_editor = state;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn init_native_video_state(state: &mut VideoEditorState, src: &str, bytes: &[u8]) {
    let ext = sanitize_ext_hint(src.rsplit_once('.').map(|(_, ext)| ext));
    let temp = match write_temp_video(&ext, bytes) {
        Ok(temp) => temp,
        Err(msg) => {
            state.error = Some(msg);
            return;
        }
    };

    let mut file = match coursecraft_video::VideoFile::open(&temp.0) {
        Ok(file) => file,
        Err(err) => {
            state.error = Some(craft_i18n::fmt(
                tl!("Could not open video: {reason}"),
                &[("reason", &err.to_string())],
            ));
            return;
        }
    };

    let dur = file.duration_ms();
    if dur == 0 {
        state.error = Some(tl!("Video has zero duration.").to_owned());
        return;
    }
    if dur > coursecraft_course::MAX_MEDIA_EDIT_DURATION_MS {
        state.error = Some(tl!("Video exceeds the maximum editable duration.").to_owned());
        return;
    }

    state.video_size = (file.width(), file.height());
    state.original_duration_ms = dur;
    state.has_audio = file.has_audio();
    state.edits = cut_edits(state.trim, &state.cuts, Some(dur));
    if !state.edits.is_empty()
        && let Err(reason) = coursecraft_course::validate_media_edits(&state.edits, Some(dur), true)
    {
        state.error = Some(craft_i18n::fmt(
            tl!("Could not apply edit: {reason}"),
            &[("reason", &reason)],
        ));
        state.edits.clear();
        state.trim = None;
        state.cuts.clear();
    }
    file.set_max_width(PREVIEW_MAX_WIDTH);
    state.preview_decoder = Some(file);
    state.temp_video = Some(Arc::clone(&temp));

    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);
    let (tx, rx) = std::sync::mpsc::channel();
    state.thumb_cancel = Some(CancelOnDrop(cancel));
    state.thumb_rx = Some(rx);

    std::thread::spawn(move || {
        let Ok(mut thumb_file) = coursecraft_video::VideoFile::open(&temp.0) else {
            return;
        };
        thumb_file.set_max_width(THUMB_MAX_WIDTH);
        let count = THUMB_COUNT.max(2);
        let max_ms = dur.saturating_sub(1);
        for i in 0..count {
            if cancel_worker.load(Ordering::Relaxed) {
                break;
            }
            let ms = ((u128::from(max_ms) * i as u128) / (count as u128 - 1)) as u64;
            if let Ok(Some(frame)) = thumb_file.frame_at(ms)
                && let Some(img) = frame_to_color_image(&frame)
                && tx.send((ms, img)).is_err()
            {
                break;
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn sanitize_ext_hint(ext_hint: Option<&str>) -> String {
    let cleaned = ext_hint
        .map(|s| s.trim().trim_start_matches('.'))
        .filter(|s| !s.is_empty() && s.len() <= 16 && s.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or("mp4");
    cleaned.to_ascii_lowercase()
}

#[cfg(not(target_arch = "wasm32"))]
fn write_temp_video(ext: &str, bytes: &[u8]) -> Result<Arc<TempVideoPath>, String> {
    use std::fs::OpenOptions;
    use std::io::Write as _;
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());

    for _ in 0..16 {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("coursecraft-video-ui-{pid}-{nanos}-{seq}.{ext}"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let guard = Arc::new(TempVideoPath(path));
                if let Err(err) = file.write_all(bytes).and_then(|()| file.flush()) {
                    drop(file);
                    return Err(craft_i18n::fmt(
                        tl!("Could not prepare video: {reason}"),
                        &[("reason", &err.to_string())],
                    ));
                }
                return Ok(guard);
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(craft_i18n::fmt(
                    tl!("Could not create temporary video file: {reason}"),
                    &[("reason", &err.to_string())],
                ));
            }
        }
    }

    Err(tl!("Could not allocate temporary video file.").to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
fn frame_to_color_image(frame: &coursecraft_video::VideoFrame) -> Option<egui::ColorImage> {
    let w = usize::try_from(frame.width).ok()?;
    let h = usize::try_from(frame.height).ok()?;
    if w == 0 || h == 0 {
        return None;
    }
    let expected = w.checked_mul(h)?.checked_mul(4)?;
    if frame.rgba.len() != expected {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [w, h],
        &frame.rgba,
    ))
}

/// Close the Video Editor window, cancelling any active background job and
/// releasing decoded frame/thumbnail buffers.
pub fn close_video_editor(editor: &mut Editor) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(cancel) = editor.ui.video_editor.thumb_cancel.as_ref() {
            cancel.0.store(true, Ordering::Relaxed);
        }
        if let Some(job) = editor.ui.video_editor.save_job.as_ref() {
            job.cancel.store(true, Ordering::Relaxed);
        }
        // Close the open file handle before dropping `temp_video` so Windows
        // can remove the temporary file without a sharing violation.
        editor.ui.video_editor.preview_decoder = None;
    }
    editor.ui.video_editor = VideoEditorState::default();
}

/// Escape closes the Video Editor window before canvas shortcuts run.
pub fn consume_escape(editor: &mut Editor, ctx: &egui::Context) {
    if editor.ui.video_editor.open
        && !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
    {
        close_video_editor(editor);
    }
}

/// Destructive edits that render `trim` and `cuts` out of a clip of
/// `file_duration_ms` (or open-ended when `None`), in reverse file-time
/// order so each range still addresses the running clip (see `MediaEdit` order).
#[must_use]
pub fn cut_edits(
    trim: Option<Trim>,
    cuts: &[MediaCut],
    file_duration_ms: Option<u64>,
) -> Vec<MediaEdit> {
    crate::audio_editor::cut_edits(trim, cuts, file_duration_ms)
}

/// Whether `edits` still starts with the clip's trim and removed parts, so
/// a save renders them out (and may pass `include_cuts` to the engine).
#[must_use]
pub fn edits_include_cuts(
    edits: &[MediaEdit],
    trim: Option<Trim>,
    cuts: &[MediaCut],
    file_duration_ms: Option<u64>,
) -> bool {
    crate::audio_editor::edits_include_cuts(edits, trim, cuts, file_duration_ms)
}

/// Spawn the background video edit render thread for the current state.
#[cfg(not(target_arch = "wasm32"))]
pub fn start_video_save(editor: &mut Editor) -> bool {
    let state = &mut editor.ui.video_editor;
    if state.save_job.is_some() {
        return false;
    }
    if state.edits.is_empty() {
        if state.trim.is_none() && state.cuts.is_empty() {
            close_video_editor(editor);
            return true;
        }
        let slide_id = state.slide_id.clone();
        let object_id = state.object_id.clone();
        let opened_trim = state.trim;
        let opened_cuts = state.cuts.clone();
        let duration_ms = (state.original_duration_ms > 0).then_some(state.original_duration_ms);
        if let Err(msg) = crate::audio_editor::clear_opened_trim_and_cuts(
            editor,
            &slide_id,
            &object_id,
            opened_trim,
            &opened_cuts,
            duration_ms,
        ) {
            editor.ui.video_editor.error = Some(msg);
            return false;
        }
        close_video_editor(editor);
        editor.set_status(tl!("Video edits saved"));
        return true;
    }

    let slide_id = state.slide_id.clone();
    let object_id = state.object_id.clone();
    let original_src = state.original_src.clone();
    let edits = state.edits.clone();
    let duration_ms = state.original_duration_ms;
    // The clip must still carry the trim and removed parts this editor
    // opened with; otherwise the render would save against a different
    // clip than the preview showed. Stop before rendering and keep
    // the edits.
    let opened_trim = state.trim;
    let opened_cuts = state.cuts.clone();
    let Some((_, _, captions_src)) =
        crate::audio_editor::current_editor_clip(editor, &slide_id, &object_id)
            .filter(|(trim, cuts, _)| *trim == opened_trim && *cuts == opened_cuts)
    else {
        editor.ui.video_editor.error = Some(
            tl!(
                "This clip changed since the editor opened. Your edits are kept here; close the editor and reopen it to save them."
            )
            .to_owned(),
        );
        return false;
    };
    if let Some(cap_src) = &captions_src
        && !editor.media_contains(cap_src)
    {
        editor.ui.video_editor.error =
            Some(tl!("The caption file for this clip is missing.").to_owned());
        return false;
    }
    let include_cuts = true;

    let Some(orig_bytes) = editor.media.get(&original_src).cloned() else {
        editor.ui.video_editor.error = Some(tl!("Original video file is missing.").to_owned());
        return false;
    };

    let progress = Arc::new(AtomicU32::new(0));
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = std::sync::mpsc::channel();

    let progress_w = Arc::clone(&progress);
    let cancel_w = Arc::clone(&cancel);
    let edits_w = edits.clone();
    let ext_hint = original_src.rsplit_once('.').map(|(_, ext)| ext.to_owned());

    std::thread::spawn(move || {
        let res = coursecraft_engine::media_edit::render_video_edits(
            &orig_bytes,
            ext_hint.as_deref(),
            &edits_w,
            &|p| {
                let scaled = (p.clamp(0.0, 1.0) * 1000.0).round() as u32;
                progress_w.store(scaled.min(1000), Ordering::Relaxed);
            },
            &|| cancel_w.load(Ordering::Relaxed),
        )
        .map_err(|err| err.to_string());
        let _ = tx.send(res);
    });

    editor.ui.video_editor.error = None;
    editor.ui.video_editor.save_job = Some(VideoSaveJob {
        progress,
        cancel,
        rx,
        target_slide: slide_id,
        target_object: object_id,
        original_src,
        edits,
        duration_ms,
        include_cuts,
        opened_trim,
        opened_cuts,
        captions_src,
    });
    true
}

/// Poll a running background save job and apply `media.apply_edits` on success.
///
/// Returns `Some(true)` if the save succeeded and closed the dialog,
/// `Some(false)` if it finished with cancellation or an error, or `None` if no
/// job is finished yet.
#[cfg(not(target_arch = "wasm32"))]
pub fn poll_video_save(editor: &mut Editor) -> Option<bool> {
    let recv = editor
        .ui
        .video_editor
        .save_job
        .as_ref()
        .map(|job| job.rx.try_recv());

    match recv? {
        Err(std::sync::mpsc::TryRecvError::Empty) => None,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            editor.ui.video_editor.save_job = None;
            editor.ui.video_editor.error =
                Some(tl!("Video export stopped unexpectedly.").to_owned());
            Some(false)
        }
        Ok(result) => {
            let job = editor.ui.video_editor.save_job.take()?;
            let was_cancelled = job.cancel.load(Ordering::Relaxed);
            match result {
                Err(msg) => {
                    if was_cancelled || msg == "cancelled" || msg.contains("cancelled") {
                        editor.ui.video_editor.error = None;
                        editor.set_status(tl!("Cancelled"));
                    } else {
                        editor.ui.video_editor.error = Some(msg);
                    }
                    Some(false)
                }
                Ok(mp4_bytes) => {
                    if was_cancelled {
                        editor.ui.video_editor.error = None;
                        editor.set_status(tl!("Cancelled"));
                        return Some(false);
                    }
                    finish_video_save(editor, job, mp4_bytes)
                }
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn finish_video_save(editor: &mut Editor, job: VideoSaveJob, mp4_bytes: Vec<u8>) -> Option<bool> {
    // The clip may have changed while rendering; save only against the
    // trim and removed parts the editor opened with.
    if !crate::audio_editor::editor_clip_unchanged(
        editor,
        &job.target_slide,
        &job.target_object,
        job.opened_trim,
        &job.opened_cuts,
    ) {
        editor.ui.video_editor.error = Some(
            tl!(
                "This clip changed since the editor opened. Your edits are kept here; close the editor and reopen it to save them."
            )
            .to_owned(),
        );
        return Some(false);
    }
    let new_src =
        coursecraft_engine::media_edit::edited_asset_name(&job.original_src, "mp4", |candidate| {
            editor.media_contains(candidate)
        });
    editor.media.push(new_src.clone(), Arc::from(mp4_bytes));
    if let Ok(mut map) = editor.video_durations.lock() {
        map.remove(&new_src);
    }

    // Captions (and the transcript sidecar) move into the new file's
    // times as new assets, attached in the same undo step.
    let duration_ms = (job.duration_ms > 0).then_some(job.duration_ms);
    let (caption_asset, sidecar_asset) = crate::audio_editor::prepare_retimed_assets(
        editor,
        &job.original_src,
        &new_src,
        job.captions_src.as_deref(),
        &job.edits,
        duration_ms,
    );
    let pushed: Vec<String> = [&caption_asset, &sidecar_asset]
        .into_iter()
        .flatten()
        .map(|(name, bytes)| {
            editor.media.push(name.clone(), Arc::clone(bytes));
            name.clone()
        })
        .collect();

    let mut params = serde_json::json!({
        "slide": job.target_slide,
        "object": job.target_object,
        "src": new_src,
        "edits": job.edits,
    });
    if job.duration_ms > 0
        && let Some(obj) = params.as_object_mut()
    {
        obj.insert("duration_ms".to_owned(), serde_json::json!(job.duration_ms));
    }
    if job.include_cuts
        && let Some(obj) = params.as_object_mut()
    {
        obj.insert("include_cuts".to_owned(), serde_json::json!(true));
    }
    if let Some((cap_name, _)) = &caption_asset
        && let Some(obj) = params.as_object_mut()
    {
        obj.insert("captions".to_owned(), serde_json::json!(cap_name));
    }

    let result = editor.run("media.apply_edits", params);
    let removed_cues = result
        .as_ref()
        .and_then(|value| value.get("removed_cues"))
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    if result.is_none() {
        editor
            .media
            .retain(|(name, _)| name != &new_src && !pushed.iter().any(|pushed| pushed == name));
        let msg = editor
            .ui
            .last_error
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_else(|| tl!("Could not save video edits.").to_owned());
        editor.ui.video_editor.error = Some(msg);
        return Some(false);
    }

    close_video_editor(editor);
    if removed_cues == 1 {
        editor.set_status(tl!(
            "Video edits saved. 1 cue point was in a removed part and was deleted."
        ));
    } else if removed_cues > 1 {
        editor.set_status(craft_i18n::fmt(
            tl!("Video edits saved. {n} cue points were in removed parts and were deleted."),
            &[("n", &removed_cues.to_string())],
        ));
    } else {
        editor.set_status(tl!("Video edits saved"));
    }
    Some(true)
}

#[cfg(not(target_arch = "wasm32"))]
fn poll_thumbnails(state: &mut VideoEditorState) {
    let mut disconnected = false;
    if let Some(rx) = state.thumb_rx.as_ref() {
        loop {
            match rx.try_recv() {
                Ok((ms, img)) => state.thumbs.push((ms, img)),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
    }
    if disconnected {
        state.thumb_rx = None;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn sync_preview_frame(state: &mut VideoEditorState, ctx: &egui::Context) {
    if state.original_duration_ms == 0 {
        return;
    }
    let target_ms =
        map_edited_ms_to_source_ms(state.playhead_ms, state.original_duration_ms, &state.edits);
    if state.preview_source_ms == Some(target_ms) && state.preview_texture.is_some() {
        return;
    }
    state.preview_source_ms = Some(target_ms);
    let Some(decoder) = state.preview_decoder.as_mut() else {
        return;
    };
    let Ok(Some(frame)) = decoder.frame_at(target_ms) else {
        return;
    };
    let Some(img) = frame_to_color_image(&frame) else {
        return;
    };
    match state.preview_texture.as_mut() {
        Some(tex) => tex.set(img, egui::TextureOptions::LINEAR),
        None => {
            state.preview_texture =
                Some(ctx.load_texture("video_editor_preview", img, egui::TextureOptions::LINEAR));
        }
    }
}

#[derive(Default)]
struct WindowActions {
    close_dialog: bool,
    #[cfg(not(target_arch = "wasm32"))]
    save: bool,
    #[cfg(not(target_arch = "wasm32"))]
    cancel_save: bool,
    undo: bool,
    redo: bool,
    trim: bool,
    delete: bool,
    aspect: Option<AspectPreset>,
    reset_crop: bool,
    fade_in: bool,
    fade_out: bool,
    volume: bool,
}

/// Draw the Video Editor modal window when open.
pub fn show_video_editor_window(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.video_editor.open {
        return;
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        poll_thumbnails(&mut editor.ui.video_editor);
        let _ = poll_video_save(editor);
        if !editor.ui.video_editor.open {
            return;
        }
        sync_preview_frame(&mut editor.ui.video_editor, ctx);
    }

    let mut open = true;
    let mut actions = WindowActions::default();

    Dialog::new(tl!("Video editor"))
        .id(Id::unique(("video_editor_dialog", 0_u64)))
        .width(crate::dialog::DIALOG_LARGE)
        .open(&mut open)
        .show_with_footer(ctx, |dialog| {
            let p = coursecraft_render::palette(ctx);
            dialog.body(|ui| {
                draw_body(ui, &mut editor.ui.video_editor, &p, &mut actions);
            });
            draw_footer(dialog, &editor.ui.video_editor, &mut actions);
        });

    apply_window_actions(editor, open, actions);

    #[cfg(not(target_arch = "wasm32"))]
    if editor.ui.video_editor.open
        && (editor.ui.video_editor.save_job.is_some() || editor.ui.video_editor.thumb_rx.is_some())
    {
        ctx.request_repaint();
    }
}

fn draw_body(
    ui: &mut Ui,
    state: &mut VideoEditorState,
    p: &coursecraft_render::Palette,
    actions: &mut WindowActions,
) {
    let saving = state.is_saving();
    let has_video = state.original_duration_ms > 0;
    let dur = state.duration_ms();

    draw_top_bar(ui, state, dur, saving, actions);
    if !state.cuts.is_empty() {
        ui.add_space(coursecraft_render::SPACE_SM);
        ui.label(RichText::new(tl!(
            "This clip has removed parts. Applying edits makes those cuts permanent in the new file; the result matches what the timeline showed."
        )));
    }
    ui.add_space(coursecraft_render::SPACE_SM);

    draw_preview_area(ui, state, p, has_video && !saving);
    ui.add_space(coursecraft_render::SPACE_SM);

    draw_thumbnail_strip(ui, state, dur, p, has_video && !saving);
    ui.add_space(coursecraft_render::SPACE_SM);

    draw_action_bar(ui, state, dur, saving, actions);

    if let Some(error) = state.error.as_deref() {
        ui.add_space(coursecraft_render::SPACE_SM);
        ui.colored_label(p.danger, error);
    }
}

fn draw_top_bar(
    ui: &mut Ui,
    state: &VideoEditorState,
    dur: u64,
    saving: bool,
    actions: &mut WindowActions,
) {
    ui.horizontal_wrapped(|ui| {
        let readout = format!(
            "{} / {}",
            format_mmss_t(state.playhead_ms),
            format_mmss_t(dur)
        );
        ui.label(RichText::new(readout).monospace());

        if state.video_size.0 > 0 && state.video_size.1 > 0 {
            ui.separator();
            ui.label(
                RichText::new(format!("{}×{}", state.video_size.0, state.video_size.1)).monospace(),
            );
        }

        if let Some((s, e)) = state.selection {
            ui.separator();
            ui.label(
                RichText::new(format!("{} – {}", format_mmss_t(s), format_mmss_t(e))).monospace(),
            );
        }

        ui.separator();
        if ui
            .add_enabled(
                !saving && !state.edits.is_empty(),
                egui::Button::new(tl!("Undo")),
            )
            .on_disabled_hover_text(tl!("No edits to undo"))
            .clicked()
        {
            actions.undo = true;
        }
        if ui
            .add_enabled(
                !saving && !state.redo_edits.is_empty(),
                egui::Button::new(tl!("Redo")),
            )
            .on_disabled_hover_text(tl!("No edits to redo"))
            .clicked()
        {
            actions.redo = true;
        }
    });
}

fn draw_preview_area(
    ui: &mut Ui,
    state: &mut VideoEditorState,
    p: &coursecraft_render::Palette,
    interactive: bool,
) {
    let avail_w = ui.available_width().max(240.0);
    let max_h = 240.0_f32;
    let aspect = if state.video_size.0 > 0 && state.video_size.1 > 0 {
        state.video_size.0 as f32 / state.video_size.1 as f32
    } else {
        16.0 / 9.0
    };
    let (box_w, box_h) = if avail_w / max_h > aspect {
        (max_h * aspect, max_h)
    } else {
        (avail_w, (avail_w / aspect).max(120.0))
    };

    let (outer_rect, _) = ui.allocate_exact_size(vec2(avail_w, box_h), Sense::hover());
    let frame_rect = Rect::from_center_size(outer_rect.center(), vec2(box_w, box_h));
    let sense = if interactive {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(frame_rect, Id::unique("video_preview_crop"), sense);

    let painter = ui.painter().with_clip_rect(frame_rect);
    painter.rect_filled(frame_rect, CornerRadius::same(2), Color32::BLACK);

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(tex) = state.preview_texture.as_ref() {
        painter.image(
            tex.id(),
            frame_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        let label = if state.original_duration_ms > 0 {
            tl!("Loading preview…")
        } else {
            tl!("No video preview")
        };
        painter.text(
            frame_rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(coursecraft_render::SIZE_BODY),
            p.text_tertiary,
        );
    }

    #[cfg(target_arch = "wasm32")]
    painter.text(
        frame_rect.center(),
        egui::Align2::CENTER_CENTER,
        tl!("Video editing needs the desktop app"),
        egui::FontId::proportional(coursecraft_render::SIZE_BODY),
        p.text_tertiary,
    );

    if interactive {
        handle_crop_interaction(state, frame_rect, &resp);
    }

    if let Some(crop) = state.crop {
        paint_crop_overlay(&painter, frame_rect, crop, p);
    }

    ui.painter().rect_stroke(
        frame_rect,
        CornerRadius::same(2),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
}

fn crop_to_screen_rect(frame_rect: Rect, crop: CropRect) -> Rect {
    Rect::from_min_max(
        pos2(
            frame_rect.min.x + crop.x * frame_rect.width(),
            frame_rect.min.y + crop.y * frame_rect.height(),
        ),
        pos2(
            frame_rect.min.x + (crop.x + crop.w) * frame_rect.width(),
            frame_rect.min.y + (crop.y + crop.h) * frame_rect.height(),
        ),
    )
}

fn pos_to_uv(pos: Pos2, frame_rect: Rect) -> (f32, f32) {
    let w = frame_rect.width().max(1.0);
    let h = frame_rect.height().max(1.0);
    (
        ((pos.x - frame_rect.min.x) / w).clamp(0.0, 1.0),
        ((pos.y - frame_rect.min.y) / h).clamp(0.0, 1.0),
    )
}

fn handle_crop_interaction(state: &mut VideoEditorState, frame_rect: Rect, resp: &egui::Response) {
    let (vw, vh) = state.video_size;
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let uv = pos_to_uv(pos, frame_rect);
        state.crop_drag = Some(match state.crop {
            Some(existing) => {
                let screen_crop = crop_to_screen_rect(frame_rect, existing);
                if let Some(handle) = CropHandle::at(screen_crop, pos, 8.0) {
                    CropDrag::Handle {
                        handle,
                        initial: existing,
                    }
                } else if screen_crop.contains(pos) {
                    CropDrag::Move {
                        start_uv: uv,
                        initial: existing,
                    }
                } else {
                    CropDrag::New { start_uv: uv }
                }
            }
            None => CropDrag::New { start_uv: uv },
        });
    } else if resp.dragged_by(egui::PointerButton::Primary)
        && let Some(pos) = resp.interact_pointer_pos()
        && let Some(drag) = state.crop_drag
    {
        let uv = pos_to_uv(pos, frame_rect);
        state.crop = Some(apply_crop_drag(drag, uv, vw, vh, state.aspect));
    } else if resp.drag_stopped_by(egui::PointerButton::Primary)
        && let Some(drag) = state.crop_drag.take()
    {
        let final_rect = resp
            .interact_pointer_pos()
            .map(|pos| apply_crop_drag(drag, pos_to_uv(pos, frame_rect), vw, vh, state.aspect))
            .or(state.crop);
        if let Some(rect) = final_rect {
            state.set_crop(rect);
        }
    }
}

fn apply_crop_drag(
    drag: CropDrag,
    uv: (f32, f32),
    vw: u32,
    vh: u32,
    aspect: AspectPreset,
) -> CropRect {
    match drag {
        CropDrag::New { start_uv } => crop_from_drag(start_uv, uv, vw, vh, aspect),
        CropDrag::Move { start_uv, initial } => {
            let dx = uv.0 - start_uv.0;
            let dy = uv.1 - start_uv.1;
            CropRect {
                x: (initial.x + dx).clamp(0.0, (1.0 - initial.w).max(0.0)),
                y: (initial.y + dy).clamp(0.0, (1.0 - initial.h).max(0.0)),
                w: initial.w,
                h: initial.h,
            }
        }
        CropDrag::Handle { handle, initial } => {
            resize_crop_by_handle(initial, uv, handle, vw, vh, aspect)
        }
    }
}

fn resize_crop_by_handle(
    initial: CropRect,
    uv: (f32, f32),
    handle: CropHandle,
    vw: u32,
    vh: u32,
    aspect: AspectPreset,
) -> CropRect {
    let left = if handle.moves_left() {
        uv.0.min(initial.x + initial.w - MIN_CROP_SIZE)
    } else {
        initial.x
    };
    let right = if handle.moves_right() {
        uv.0.max(initial.x + MIN_CROP_SIZE)
    } else {
        initial.x + initial.w
    };
    let top = if handle.moves_top() {
        uv.1.min(initial.y + initial.h - MIN_CROP_SIZE)
    } else {
        initial.y
    };
    let bottom = if handle.moves_bottom() {
        uv.1.max(initial.y + MIN_CROP_SIZE)
    } else {
        initial.y + initial.h
    };

    let mut w = (right - left).max(MIN_CROP_SIZE);
    let mut h = (bottom - top).max(MIN_CROP_SIZE);

    if let Some(target_ratio) = aspect.target_ratio()
        && vw > 0
        && vh > 0
    {
        let norm_ratio = target_ratio * (vh as f32) / (vw as f32);
        if norm_ratio.is_finite() && norm_ratio > 0.0 {
            if !handle.moves_top() && !handle.moves_bottom() {
                h = w / norm_ratio;
            } else if !handle.moves_left() && !handle.moves_right() {
                w = h * norm_ratio;
            }
        }
    }

    let mut out = constrain_crop(
        CropRect {
            x: left,
            y: top,
            w,
            h,
        },
        vw,
        vh,
        aspect,
    );

    let max_x = (1.0 - out.w).max(0.0);
    let max_y = (1.0 - out.h).max(0.0);
    if handle.moves_left() {
        out.x = (initial.x + initial.w - out.w).clamp(0.0, max_x);
    } else {
        out.x = initial.x.clamp(0.0, max_x);
    }
    if handle.moves_top() {
        out.y = (initial.y + initial.h - out.h).clamp(0.0, max_y);
    } else {
        out.y = initial.y.clamp(0.0, max_y);
    }
    out
}

fn paint_crop_overlay(
    painter: &egui::Painter,
    frame_rect: Rect,
    crop: CropRect,
    p: &coursecraft_render::Palette,
) {
    let crop_rect = crop_to_screen_rect(frame_rect, crop);
    let scrim = Color32::from_black_alpha(150);

    // Dim outside the crop rectangle with four non-overlapping bands.
    if crop_rect.min.y > frame_rect.min.y {
        painter.rect_filled(
            Rect::from_min_max(frame_rect.min, pos2(frame_rect.max.x, crop_rect.min.y)),
            CornerRadius::ZERO,
            scrim,
        );
    }
    if crop_rect.max.y < frame_rect.max.y {
        painter.rect_filled(
            Rect::from_min_max(pos2(frame_rect.min.x, crop_rect.max.y), frame_rect.max),
            CornerRadius::ZERO,
            scrim,
        );
    }
    if crop_rect.min.x > frame_rect.min.x {
        painter.rect_filled(
            Rect::from_min_max(
                pos2(frame_rect.min.x, crop_rect.min.y),
                pos2(crop_rect.min.x, crop_rect.max.y),
            ),
            CornerRadius::ZERO,
            scrim,
        );
    }
    if crop_rect.max.x < frame_rect.max.x {
        painter.rect_filled(
            Rect::from_min_max(
                pos2(crop_rect.max.x, crop_rect.min.y),
                pos2(frame_rect.max.x, crop_rect.max.y),
            ),
            CornerRadius::ZERO,
            scrim,
        );
    }

    painter.rect_stroke(
        crop_rect,
        CornerRadius::ZERO,
        Stroke::new(2.0, Color32::WHITE),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        crop_rect,
        CornerRadius::ZERO,
        Stroke::new(1.0, p.accent),
        egui::StrokeKind::Outside,
    );

    for (_, center) in CropHandle::positions(crop_rect) {
        let handle_rect = Rect::from_center_size(center, vec2(8.0, 8.0));
        painter.rect_filled(handle_rect, CornerRadius::same(1), Color32::WHITE);
        painter.rect_stroke(
            handle_rect,
            CornerRadius::same(1),
            Stroke::new(1.0, p.accent),
            egui::StrokeKind::Outside,
        );
    }
}

fn draw_thumbnail_strip(
    ui: &mut Ui,
    state: &mut VideoEditorState,
    dur: u64,
    p: &coursecraft_render::Palette,
    interactive: bool,
) {
    let width = ui.available_width().max(120.0);
    let ruler_height = 18.0;
    let strip_height = 56.0;

    let (ruler_rect, _) = ui.allocate_exact_size(vec2(width, ruler_height), Sense::hover());
    let sense = if interactive {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (strip_rect, strip_resp) = ui.allocate_exact_size(vec2(width, strip_height), sense);

    if interactive {
        handle_strip_interaction(state, strip_rect, &strip_resp, dur);
    }

    paint_strip_ruler(ui, ruler_rect, dur, p);
    paint_strip_thumbs(ui, strip_rect, state, dur, p);
    paint_strip_playhead(ui, ruler_rect, strip_rect, state.playhead_ms, dur, p);
}

fn handle_strip_interaction(
    state: &mut VideoEditorState,
    strip_rect: Rect,
    resp: &egui::Response,
    dur: u64,
) {
    if dur == 0 {
        return;
    }
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let ms = x_to_ms(pos.x, strip_rect, dur, 1.0, 0.0);
        state.strip_drag_anchor_ms = Some(ms);
        state.playhead_ms = ms;
        state.selection = None;
    } else if resp.dragged_by(egui::PointerButton::Primary)
        && let Some(pos) = resp.interact_pointer_pos()
        && let Some(anchor) = state.strip_drag_anchor_ms
    {
        let ms = x_to_ms(pos.x, strip_rect, dur, 1.0, 0.0);
        state.selection = normalised_selection(anchor, ms);
        state.playhead_ms = ms;
    } else if resp.drag_stopped_by(egui::PointerButton::Primary) {
        state.strip_drag_anchor_ms = None;
    } else if resp.clicked_by(egui::PointerButton::Primary)
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let ms = x_to_ms(pos.x, strip_rect, dur, 1.0, 0.0);
        state.playhead_ms = ms;
        state.selection = None;
        state.strip_drag_anchor_ms = None;
    }
}

fn paint_strip_ruler(ui: &Ui, rect: Rect, dur: u64, p: &coursecraft_render::Palette) {
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::ZERO, p.panel);
    painter.line_segment(
        [pos2(rect.min.x, rect.max.y), pos2(rect.max.x, rect.max.y)],
        Stroke::new(1.0, p.border),
    );
    if dur == 0 {
        return;
    }

    let step = pick_strip_tick_ms(dur);
    let font = egui::FontId::monospace(coursecraft_render::SIZE_SMALL);
    let mut tick = 0_u64;
    while tick <= dur {
        let x = ms_to_x(tick, rect, dur, 1.0, 0.0);
        painter.line_segment(
            [pos2(x, rect.max.y - 5.0), pos2(x, rect.max.y)],
            Stroke::new(1.0, p.border_strong),
        );
        painter.text(
            pos2(x + 3.0, rect.min.y + 1.0),
            egui::Align2::LEFT_TOP,
            format_mmss_t(tick),
            font.clone(),
            p.text_tertiary,
        );
        tick = match tick.checked_add(step) {
            Some(next) if next > tick => next,
            _ => break,
        };
    }
}

pub(crate) fn pick_strip_tick_ms(dur_ms: u64) -> u64 {
    const STEPS: &[u64] = &[
        100, 200, 500, 1_000, 2_000, 5_000, 10_000, 30_000, 60_000, 120_000,
    ];
    for &step in STEPS {
        if dur_ms / step <= 8 {
            return step;
        }
    }
    dur_ms.div_ceil(8).max(120_000)
}

fn paint_strip_thumbs(
    ui: &Ui,
    rect: Rect,
    state: &mut VideoEditorState,
    dur: u64,
    p: &coursecraft_render::Palette,
) {
    #[cfg(not(target_arch = "wasm32"))]
    while state.thumb_textures.len() < state.thumbs.len() {
        let idx = state.thumb_textures.len();
        let (ms, img) = &state.thumbs[idx];
        let tex = ui.ctx().load_texture(
            format!("video_editor_thumb_{idx}_{ms}"),
            img.clone(),
            egui::TextureOptions::LINEAR,
        );
        state.thumb_textures.push((*ms, tex));
    }

    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::same(2), p.input);

    #[cfg(not(target_arch = "wasm32"))]
    if !state.thumb_textures.is_empty() && dur > 0 {
        let slots = THUMB_COUNT;
        let slot_w = rect.width() / slots as f32;
        for i in 0..slots {
            let edited_ms = if slots <= 1 {
                0
            } else {
                (u128::from(dur.saturating_sub(1)) * i as u128 / (slots as u128 - 1)) as u64
            };
            let source_ms =
                map_edited_ms_to_source_ms(edited_ms, state.original_duration_ms, &state.edits);
            if let Some((_, tex)) = state
                .thumb_textures
                .iter()
                .min_by_key(|(ms, _)| ms.abs_diff(source_ms))
            {
                let cell = Rect::from_min_max(
                    pos2(rect.min.x + i as f32 * slot_w, rect.min.y),
                    pos2(rect.min.x + (i + 1) as f32 * slot_w, rect.max.y),
                );
                painter.image(
                    tex.id(),
                    cell,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
    }

    if let Some((s, e)) = state.selection
        && dur > 0
    {
        let x0 = ms_to_x(s, rect, dur, 1.0, 0.0).clamp(rect.min.x, rect.max.x);
        let x1 = ms_to_x(e, rect, dur, 1.0, 0.0).clamp(rect.min.x, rect.max.x);
        if x1 > x0 {
            let band = Rect::from_min_max(pos2(x0, rect.min.y), pos2(x1, rect.max.y));
            painter.rect_filled(band, CornerRadius::ZERO, p.accent.gamma_multiply(0.28));
            painter.rect_stroke(
                band,
                CornerRadius::ZERO,
                Stroke::new(1.5, p.accent),
                egui::StrokeKind::Inside,
            );
        }
    }

    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
}

fn paint_strip_playhead(
    ui: &Ui,
    ruler_rect: Rect,
    strip_rect: Rect,
    playhead_ms: u64,
    dur: u64,
    p: &coursecraft_render::Palette,
) {
    if dur == 0 {
        return;
    }
    let x = ms_to_x(playhead_ms, strip_rect, dur, 1.0, 0.0);
    if x < strip_rect.min.x - 1.0 || x > strip_rect.max.x + 1.0 {
        return;
    }
    let painter = ui
        .painter()
        .with_clip_rect(ruler_rect.union(strip_rect).expand(2.0));
    painter.line_segment(
        [pos2(x, ruler_rect.min.y), pos2(x, strip_rect.max.y)],
        Stroke::new(2.0, p.accent),
    );
    let cap: [Pos2; 3] = [
        pos2(x - 5.0, ruler_rect.min.y),
        pos2(x + 5.0, ruler_rect.min.y),
        pos2(x, ruler_rect.min.y + 7.0),
    ];
    painter.add(egui::Shape::convex_polygon(
        cap.to_vec(),
        p.accent,
        Stroke::NONE,
    ));
}

fn draw_action_bar(
    ui: &mut Ui,
    state: &mut VideoEditorState,
    dur: u64,
    saving: bool,
    actions: &mut WindowActions,
) {
    let has_video = state.original_duration_ms > 0;
    let has_sel = state.selection.is_some();

    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                !saving && has_video && has_sel,
                egui::Button::new(tl!("Trim to selection")),
            )
            .on_disabled_hover_text(tl!("Select a range on the thumbnail strip first"))
            .clicked()
        {
            actions.trim = true;
        }
        if ui
            .add_enabled(
                !saving && has_video && has_sel,
                egui::Button::new(tl!("Delete selection")),
            )
            .on_disabled_hover_text(tl!("Select a range on the thumbnail strip first"))
            .clicked()
        {
            actions.delete = true;
        }

        ui.separator();
        ui.label(tl!("Crop"));
        let crop_reason = if saving {
            tl!("Saving video…")
        } else {
            tl!("No video loaded")
        };
        ui.add_enabled_ui(!saving && has_video, |ui| {
            for preset in AspectPreset::ALL {
                if ui
                    .selectable_label(state.aspect == preset, tl!(preset.label()))
                    .clicked()
                {
                    actions.aspect = Some(preset);
                }
            }
            if ui
                .add_enabled(state.crop.is_some(), egui::Button::new(tl!("Reset crop")))
                .on_disabled_hover_text(tl!("No crop set"))
                .clicked()
            {
                actions.reset_crop = true;
            }
        })
        .response
        .on_disabled_hover_text(crop_reason);
    });

    if state.has_audio {
        ui.add_space(coursecraft_render::SPACE_XS);
        ui.horizontal_wrapped(|ui| {
            let volume_reason = if saving {
                tl!("Saving video…")
            } else {
                tl!("No video loaded")
            };
            ui.add_enabled_ui(!saving && has_video, |ui| {
                ui.label(tl!("Volume"));
                ui.add(
                    DragValue::new(&mut state.volume_percent)
                        .range(MIN_VOLUME_PERCENT..=MAX_VOLUME_PERCENT)
                        .speed(1.0)
                        .fixed_decimals(0)
                        .suffix(" %"),
                );
                if ui.button(tl!("Apply")).clicked() {
                    actions.volume = true;
                }
            })
            .response
            .on_disabled_hover_text(volume_reason);
            ui.separator();
            if ui
                .add_enabled(
                    !saving && has_video && dur > 0,
                    egui::Button::new(tl!("Fade in")),
                )
                .on_disabled_hover_text(tl!("No video loaded"))
                .clicked()
            {
                actions.fade_in = true;
            }
            if ui
                .add_enabled(
                    !saving && has_video && dur > 0,
                    egui::Button::new(tl!("Fade out")),
                )
                .on_disabled_hover_text(tl!("No video loaded"))
                .clicked()
            {
                actions.fade_out = true;
            }
        });
    }
}

fn draw_footer(
    dialog: &mut crate::dialog::DialogUi<'_>,
    state: &VideoEditorState,
    actions: &mut WindowActions,
) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(job) = state.save_job.as_ref() {
        let frac = (job.progress.load(Ordering::Relaxed) as f32 / 1000.0).clamp(0.0, 1.0);
        let buttons = crate::dialog::Actions::new().cancel(tl!("Cancel"));
        let ((), stopped) = dialog.actions_with(buttons, |ui| {
            ui.add(
                egui::ProgressBar::new(frac)
                    .show_percentage()
                    .desired_width(240.0),
            );
        });
        actions.cancel_save |= stopped.is_some();
        return;
    }

    #[cfg(not(target_arch = "wasm32"))]
    let can_save = (!state.edits.is_empty() || state.trim.is_some() || !state.cuts.is_empty())
        && state.original_duration_ms > 0;
    #[cfg(target_arch = "wasm32")]
    let can_save = false;
    let disabled_reason = if cfg!(target_arch = "wasm32") {
        tl!("Video editing needs the desktop app")
    } else if state.original_duration_ms == 0 {
        tl!("No video loaded")
    } else {
        tl!("Make an edit first")
    };
    let buttons = crate::dialog::Actions::new()
        .cancel(tl!("Cancel"))
        .primary_enabled(tl!("Save"), can_save, disabled_reason);
    match dialog.actions(buttons) {
        Some(crate::dialog::Action::Primary) => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                actions.save = true;
            }
        }
        Some(_) => actions.close_dialog = true,
        None => {}
    }
}

fn apply_window_actions(editor: &mut Editor, open: bool, actions: WindowActions) {
    if actions.undo {
        editor.ui.video_editor.undo_edit();
    }
    if actions.redo {
        editor.ui.video_editor.redo_edit();
    }
    if actions.trim {
        let _ = editor.ui.video_editor.trim_to_selection();
    }
    if actions.delete {
        let _ = editor.ui.video_editor.delete_selection();
    }
    if let Some(preset) = actions.aspect {
        editor.ui.video_editor.set_aspect(preset);
        if preset != AspectPreset::Free && editor.ui.video_editor.crop.is_none() {
            editor.ui.video_editor.set_crop(CropRect::FULL);
        }
    }
    if actions.reset_crop {
        editor.ui.video_editor.reset_crop();
    }
    if actions.fade_in {
        let _ = editor.ui.video_editor.fade_in();
    }
    if actions.fade_out {
        let _ = editor.ui.video_editor.fade_out();
    }
    if actions.volume {
        let _ = editor.ui.video_editor.apply_volume();
    }

    #[cfg(not(target_arch = "wasm32"))]
    if actions.cancel_save
        && let Some(job) = editor.ui.video_editor.save_job.as_ref()
    {
        job.cancel.store(true, Ordering::Relaxed);
    }

    #[cfg(not(target_arch = "wasm32"))]
    if actions.save {
        let _ = start_video_save(editor);
    }

    if !open || actions.close_dialog {
        close_video_editor(editor);
    }
}
