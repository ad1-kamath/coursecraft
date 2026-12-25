//! Audio Editor modal window (M85 step s3).
//!
//! Decodes an audio object's bytes into PCM, computes a waveform peak envelope,
//! lets the author select ranges, preview playback, and apply destructive edits
//! with internal undo/redo before saving as one `media.apply_edits` engine
//! command (leaving the original asset in the media store so course undo
//! restores it). Works on both desktop and web.

use std::sync::Arc;

use coursecraft_codecs::Pcm;
use coursecraft_codecs::edit::{AudioEditOp, apply_audio_edits, encode_pcm_wav};
use coursecraft_course::{ClipMap, MediaCut, MediaEdit, Trim};
use coursecraft_playback::{MediaBackend, MediaKind};
use coursecraft_render::palette;
use egui::{
    Color32, CornerRadius, DragValue, Id, Key, Modifiers, Pos2, Rect, RichText, Sense, Stroke, Ui,
    pos2, vec2,
};

use crate::Editor;
use crate::dialog::Dialog;

/// Object id used for preview playback inside the Audio Editor window.
const PREVIEW_OBJECT: &str = "audio-editor-preview";

/// Number of waveform peak buckets computed for the Audio Editor canvas.
const WAVEFORM_BINS: usize = 1024;

/// Minimum and maximum waveform zoom factor.
pub const MIN_ZOOM: f32 = 1.0;
pub const MAX_ZOOM: f32 = 16.0;

/// Minimum and maximum insert-silence duration in seconds.
const MIN_SILENCE_SECS: f32 = 0.1;
const MAX_SILENCE_SECS: f32 = 300.0;

/// Minimum and maximum volume percentage slider/spinner bounds.
const MIN_VOLUME_PERCENT: f32 = 0.0;
const MAX_VOLUME_PERCENT: f32 = 400.0;

/// Default fade duration in milliseconds when no range is selected.
const DEFAULT_FADE_MS: u64 = 1000;

/// Modal state for the Audio Editor window.
pub struct AudioEditorState {
    pub open: bool,
    pub slide_id: String,
    pub object_id: String,
    pub original_src: String,
    pub original_pcm: Option<Pcm>,
    pub preview_pcm: Option<Pcm>,
    pub waveform_peaks: Vec<f32>,
    pub edits: Vec<MediaEdit>,
    pub redo_edits: Vec<MediaEdit>,
    /// Trim and removed parts of the clip when it was opened. They start
    /// the edit stack, so saving renders them out instead of bringing them
    /// back.
    pub trim: Option<Trim>,
    pub cuts: Vec<MediaCut>,
    pub selection: Option<(u64, u64)>,
    pub playhead_ms: u64,
    pub zoom: f32,
    pub scroll_frac: f32,
    pub silence_secs: f32,
    pub volume_percent: f32,
    pub playing: bool,
    pub play_range_end_ms: Option<u64>,
    pub play_started_at: f64,
    pub play_start_ms: u64,
    pub error: Option<String>,
    pub player: Option<Box<dyn MediaBackend>>,
    drag_anchor_ms: Option<u64>,
    preview_seq: u64,
}

impl Default for AudioEditorState {
    fn default() -> Self {
        Self {
            open: false,
            slide_id: String::new(),
            object_id: String::new(),
            original_src: String::new(),
            original_pcm: None,
            preview_pcm: None,
            waveform_peaks: Vec::new(),
            edits: Vec::new(),
            redo_edits: Vec::new(),
            trim: None,
            cuts: Vec::new(),
            selection: None,
            playhead_ms: 0,
            zoom: MIN_ZOOM,
            scroll_frac: 0.0,
            silence_secs: 1.0,
            volume_percent: 100.0,
            playing: false,
            play_range_end_ms: None,
            play_started_at: 0.0,
            play_start_ms: 0,
            error: None,
            player: None,
            drag_anchor_ms: None,
            preview_seq: 0,
        }
    }
}

impl AudioEditorState {
    /// Duration of the current preview PCM in milliseconds (`0` if none loaded),
    /// capped to the running duration validated by `validate_media_edits` so
    /// subsequent ops never target timestamps past the engine validation bound.
    #[must_use]
    pub fn duration_ms(&self) -> u64 {
        let preview_dur = self.preview_pcm.as_ref().map_or(0, pcm_duration_ms);
        match original_duration_ms(self.original_pcm.as_ref()) {
            Some(orig_dur) => preview_dur.min(running_duration_ms(orig_dur, &self.edits)),
            None => preview_dur,
        }
    }

    /// Apply one destructive edit operation onto the working edit stack.
    ///
    /// Recomputes `preview_pcm` from `original_pcm` + `edits`, refreshes
    /// waveform peaks, and clamps `selection` and `playhead_ms`. If the edit
    /// fails, leaves `edits` and `redo_edits` unchanged and records `error`.
    pub fn apply_op(&mut self, op: MediaEdit) -> Result<(), String> {
        if self.original_pcm.is_none() {
            let msg = tl!("No audio loaded.").to_owned();
            self.error = Some(msg.clone());
            return Err(msg);
        }

        self.stop_playback();
        self.edits.push(op);
        let result = match self.original_pcm.as_ref() {
            Some(orig) => apply_all_edits(orig, &self.edits),
            None => Err(tl!("No audio loaded.").to_owned()),
        };
        match result {
            Ok(new_pcm) => {
                self.redo_edits.clear();
                self.waveform_peaks = compute_peaks(&new_pcm, WAVEFORM_BINS);
                self.preview_pcm = Some(new_pcm);
                self.clamp_selection_and_playhead();
                self.error = None;
                Ok(())
            }
            Err(msg) => {
                self.edits.pop();
                self.error = Some(msg.clone());
                Err(msg)
            }
        }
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

    /// Keep only the selected time range (`MediaEdit::KeepRange`).
    pub fn keep_selection(&mut self) -> Result<(), String> {
        let Some((start_ms, end_ms)) = self.selection else {
            let msg = tl!("Select a range first.").to_owned();
            self.error = Some(msg.clone());
            return Err(msg);
        };
        self.apply_op(MediaEdit::KeepRange { start_ms, end_ms })
    }

    /// Insert silence of `self.silence_secs` seconds at `self.playhead_ms`.
    pub fn insert_silence(&mut self) -> Result<(), String> {
        let secs = if self.silence_secs.is_finite() {
            self.silence_secs.clamp(MIN_SILENCE_SECS, MAX_SILENCE_SECS)
        } else {
            1.0
        };
        self.silence_secs = secs;
        let ms = (f64::from(secs) * 1000.0).round();
        let duration_ms = if !ms.is_finite() || ms < 1.0 {
            100
        } else {
            (ms as u64).clamp(1, 300_000)
        };
        self.apply_op(MediaEdit::InsertSilence {
            at_ms: self.playhead_ms,
            duration_ms,
        })
    }

    /// Apply a linear fade-in over the selection, or the first second if none.
    pub fn fade_in(&mut self) -> Result<(), String> {
        let dur = self.duration_ms();
        let (start_ms, end_ms) = self
            .selection
            .unwrap_or_else(|| (0, DEFAULT_FADE_MS.min(dur)));
        self.apply_op(MediaEdit::FadeIn { start_ms, end_ms })
    }

    /// Apply a linear fade-out over the selection, or the last second if none.
    pub fn fade_out(&mut self) -> Result<(), String> {
        let dur = self.duration_ms();
        let (start_ms, end_ms) = self
            .selection
            .unwrap_or_else(|| (dur.saturating_sub(DEFAULT_FADE_MS), dur));
        self.apply_op(MediaEdit::FadeOut { start_ms, end_ms })
    }

    /// Scale amplitude by `self.volume_percent` over the selection or whole clip.
    pub fn apply_volume(&mut self) -> Result<(), String> {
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

    /// Undo the latest edit inside the Audio Editor window.
    pub fn undo_edit(&mut self) -> bool {
        let Some(op) = self.edits.pop() else {
            return false;
        };
        self.stop_playback();
        let Some(orig) = self.original_pcm.as_ref() else {
            self.edits.push(op);
            return false;
        };
        let next_pcm = if self.edits.is_empty() {
            Ok(orig.clone())
        } else {
            apply_all_edits(orig, &self.edits)
        };
        match next_pcm {
            Ok(pcm) => {
                self.redo_edits.push(op);
                self.waveform_peaks = compute_peaks(&pcm, WAVEFORM_BINS);
                self.preview_pcm = Some(pcm);
                self.clamp_selection_and_playhead();
                self.error = None;
                true
            }
            Err(msg) => {
                self.edits.push(op);
                self.error = Some(msg);
                false
            }
        }
    }

    /// Redo the last undone edit inside the Audio Editor window.
    pub fn redo_edit(&mut self) -> bool {
        let Some(op) = self.redo_edits.pop() else {
            return false;
        };
        self.stop_playback();
        let Some(orig) = self.original_pcm.as_ref() else {
            self.redo_edits.push(op);
            return false;
        };
        self.edits.push(op);
        match apply_all_edits(orig, &self.edits) {
            Ok(pcm) => {
                self.waveform_peaks = compute_peaks(&pcm, WAVEFORM_BINS);
                self.preview_pcm = Some(pcm);
                self.clamp_selection_and_playhead();
                self.error = None;
                true
            }
            Err(msg) => {
                if let Some(failed) = self.edits.pop() {
                    self.redo_edits.push(failed);
                }
                self.error = Some(msg);
                false
            }
        }
    }

    /// Zoom in by 2x, clamped to [`MAX_ZOOM`].
    pub fn zoom_in(&mut self) {
        let z = sanitize_zoom(self.zoom);
        self.zoom = (z * 2.0).clamp(MIN_ZOOM, MAX_ZOOM);
        self.scroll_frac = sanitize_scroll(self.scroll_frac, self.zoom);
    }

    /// Zoom out by 2x, clamped to [`MIN_ZOOM`].
    pub fn zoom_out(&mut self) {
        let z = sanitize_zoom(self.zoom);
        self.zoom = (z / 2.0).clamp(MIN_ZOOM, MAX_ZOOM);
        self.scroll_frac = sanitize_scroll(self.scroll_frac, self.zoom);
    }

    /// Stop any active preview playback.
    pub fn stop_playback(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.stop_all();
        }
        self.playing = false;
        self.play_range_end_ms = None;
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
}

impl Editor {
    /// Open the Audio Editor modal for `object_id` on `slide_id`.
    ///
    /// Decodes the audio into PCM and computes waveform peaks. If the asset is
    /// missing or fails to decode, opens with an error message and leaves the
    /// course unchanged.
    pub fn open_audio_editor(&mut self, slide_id: &str, object_id: &str) {
        let Some((src, trim, cuts)) = self
            .session
            .course
            .slide(slide_id)
            .and_then(|s| s.object(object_id))
            .and_then(|(o, _)| match &o.kind {
                coursecraft_course::ObjectKind::Audio {
                    src, trim, cuts, ..
                } => Some((src.clone(), *trim, cuts.clone())),
                _ => None,
            })
        else {
            return;
        };

        close_audio_editor(self);
        let mut state = AudioEditorState {
            open: true,
            slide_id: slide_id.to_owned(),
            object_id: object_id.to_owned(),
            original_src: src.clone(),
            edits: cut_edits(trim, &cuts, None),
            trim,
            cuts: cuts.clone(),
            ..AudioEditorState::default()
        };

        match self.media.get(&src) {
            None => {
                state.error = Some(tl!("Audio file not found in the media library.").to_owned());
            }
            Some(bytes) => {
                let ext_hint = src.rsplit_once('.').map(|(_, ext)| ext);
                match coursecraft_codecs::decode_pcm(bytes, ext_hint) {
                    Ok(pcm) => {
                        let file_dur_ms = original_duration_ms(Some(&pcm));
                        state.edits = cut_edits(state.trim, &state.cuts, file_dur_ms);
                        if state.edits.is_empty() {
                            state.waveform_peaks = compute_peaks(&pcm, WAVEFORM_BINS);
                            state.preview_pcm = Some(pcm.clone());
                        } else {
                            match apply_all_edits(&pcm, &state.edits) {
                                Ok(preview) => {
                                    state.waveform_peaks = compute_peaks(&preview, WAVEFORM_BINS);
                                    state.preview_pcm = Some(preview);
                                }
                                Err(msg) => {
                                    state.error = Some(msg);
                                    state.edits.clear();
                                    state.trim = None;
                                    state.cuts.clear();
                                    state.waveform_peaks = compute_peaks(&pcm, WAVEFORM_BINS);
                                    state.preview_pcm = Some(pcm.clone());
                                }
                            }
                        }
                        state.original_pcm = Some(pcm);
                    }
                    Err(err) => {
                        state.error = Some(craft_i18n::fmt(
                            tl!("Could not decode audio: {reason}"),
                            &[("reason", &err.to_string())],
                        ));
                    }
                }
            }
        }

        self.ui.audio_editor = state;
    }
}

/// Close the Audio Editor window, stop and drop preview playback, and release
/// decoded audio buffers.
pub fn close_audio_editor(editor: &mut Editor) {
    if let Some(mut player) = editor.ui.audio_editor.player.take() {
        player.stop_all();
    }
    editor.ui.audio_editor = AudioEditorState::default();
}

/// Escape closes the Audio Editor window before canvas shortcuts run.
pub fn consume_escape(editor: &mut Editor, ctx: &egui::Context) {
    if editor.ui.audio_editor.open
        && !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
    {
        close_audio_editor(editor);
    }
}

/// Draw the Audio Editor modal window when open.
pub fn show_audio_editor_window(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.audio_editor.open {
        return;
    }

    let now = ctx.input(|i| i.time);
    tick_playback(&mut editor.ui.audio_editor, now);

    let mut open = true;
    let mut cancel = false;
    let mut save = false;
    let mut play_all = false;
    let mut play_sel = false;
    let mut stop_play = false;
    let mut do_zoom_out = false;
    let mut do_zoom_in = false;
    let mut do_undo = false;
    let mut do_redo = false;
    let mut do_delete = false;
    let mut do_keep = false;
    let mut do_silence = false;
    let mut do_fade_in = false;
    let mut do_fade_out = false;
    let mut do_volume = false;

    Dialog::new(tl!("Audio editor"))
        .id(Id::unique(("audio_editor_dialog", 0_u64)))
        .width(720.0)
        .open(&mut open)
        .show_with_footer(ctx, |dialog| {
            let p = palette(ctx);
            dialog.body(|ui| {
                let state = &mut editor.ui.audio_editor;
                let has_audio = state.preview_pcm.is_some();
                let dur = state.duration_ms();
                let has_sel = state.selection.is_some();

                if !state.cuts.is_empty() {
                    ui.label(RichText::new(tl!(
                        "This clip has removed parts. Applying edits makes those cuts permanent in the new file; the result matches what the timeline showed."
                    )));
                    ui.add_space(coursecraft_render::SPACE_SM);
                }

                // Top bar: transport, time readout, zoom, internal undo/redo.
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(has_audio, egui::Button::new(tl!("Play")))
                        .on_disabled_hover_text(tl!("No audio loaded"))
                        .clicked()
                    {
                        play_all = true;
                    }
                    if ui
                        .add_enabled(
                            has_audio && has_sel,
                            egui::Button::new(tl!("Play selection")),
                        )
                        .on_disabled_hover_text(tl!("Select a range on the waveform first"))
                        .clicked()
                    {
                        play_sel = true;
                    }
                    if ui
                        .add_enabled(state.playing, egui::Button::new(tl!("Stop")))
                        .on_disabled_hover_text(tl!("Not playing"))
                        .clicked()
                    {
                        stop_play = true;
                    }
                    ui.separator();
                    let readout = format!(
                        "{} / {}",
                        format_mmss_t(state.playhead_ms),
                        format_mmss_t(dur)
                    );
                    ui.label(RichText::new(readout).monospace());
                    ui.separator();
                    if ui
                        .add_enabled(
                            sanitize_zoom(state.zoom) > MIN_ZOOM,
                            egui::Button::new(tl!("Zoom out")),
                        )
                        .on_disabled_hover_text(tl!("Already at minimum zoom"))
                        .clicked()
                    {
                        do_zoom_out = true;
                    }
                    if ui
                        .add_enabled(
                            sanitize_zoom(state.zoom) < MAX_ZOOM,
                            egui::Button::new(tl!("Zoom in")),
                        )
                        .on_disabled_hover_text(tl!("Already at maximum zoom"))
                        .clicked()
                    {
                        do_zoom_in = true;
                    }
                    ui.separator();
                    if ui
                        .add_enabled(!state.edits.is_empty(), egui::Button::new(tl!("Undo")))
                        .on_disabled_hover_text(tl!("No edits to undo"))
                        .clicked()
                    {
                        do_undo = true;
                    }
                    if ui
                        .add_enabled(!state.redo_edits.is_empty(), egui::Button::new(tl!("Redo")))
                        .on_disabled_hover_text(tl!("No edits to redo"))
                        .clicked()
                    {
                        do_redo = true;
                    }
                });

                ui.add_space(coursecraft_render::SPACE_SM);
                draw_waveform_area(ui, state, &p);

                if sanitize_zoom(state.zoom) > MIN_ZOOM {
                    ui.add_space(coursecraft_render::SPACE_XS);
                    draw_horizontal_scrollbar(ui, state, &p);
                }

                ui.add_space(coursecraft_render::SPACE_SM);
                // Edit controls row.
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            has_audio && has_sel,
                            egui::Button::new(tl!("Delete selection")),
                        )
                        .on_disabled_hover_text(tl!("Select a range on the waveform first"))
                        .clicked()
                    {
                        do_delete = true;
                    }
                    if ui
                        .add_enabled(
                            has_audio && has_sel,
                            egui::Button::new(tl!("Keep only selection")),
                        )
                        .on_disabled_hover_text(tl!("Select a range on the waveform first"))
                        .clicked()
                    {
                        do_keep = true;
                    }
                    ui.separator();
                    ui.add_enabled_ui(has_audio, |ui| {
                        let sec_unit = tl!("{n} s");
                        ui.add(
                            DragValue::new(&mut state.silence_secs)
                                .range(MIN_SILENCE_SECS..=MAX_SILENCE_SECS)
                                .speed(0.1)
                                .fixed_decimals(1)
                                .custom_formatter(move |n, _| {
                                    craft_i18n::fmt(sec_unit, &[("n", &format!("{n:.1}"))])
                                })
                                .custom_parser(|s| {
                                    let num: String = s
                                        .chars()
                                        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                                        .collect();
                                    num.parse::<f64>().ok()
                                }),
                        );
                        if ui.button(tl!("Insert silence")).clicked() {
                            do_silence = true;
                        }
                    })
                    .response
                    .on_disabled_hover_text(tl!("No audio loaded"));
                    ui.separator();
                    if ui
                        .add_enabled(has_audio && dur > 0, egui::Button::new(tl!("Fade in")))
                        .on_disabled_hover_text(tl!("No audio loaded"))
                        .clicked()
                    {
                        do_fade_in = true;
                    }
                    if ui
                        .add_enabled(has_audio && dur > 0, egui::Button::new(tl!("Fade out")))
                        .on_disabled_hover_text(tl!("No audio loaded"))
                        .clicked()
                    {
                        do_fade_out = true;
                    }
                    ui.separator();
                    ui.add_enabled_ui(has_audio, |ui| {
                        ui.label(tl!("Volume"));
                        ui.add(
                            DragValue::new(&mut state.volume_percent)
                                .range(MIN_VOLUME_PERCENT..=MAX_VOLUME_PERCENT)
                                .speed(1.0)
                                .fixed_decimals(0)
                                .suffix(" %"),
                        );
                        if ui.button(tl!("Apply")).clicked() {
                            do_volume = true;
                        }
                    })
                    .response
                    .on_disabled_hover_text(tl!("No audio loaded"));
                });

                if let Some(error) = state.error.as_deref() {
                    ui.add_space(coursecraft_render::SPACE_SM);
                    ui.colored_label(p.danger, error);
                }
            });

            dialog.footer(|ui| {
                let state = &editor.ui.audio_editor;
                let has_changes =
                    !state.edits.is_empty() || state.trim.is_some() || !state.cuts.is_empty();
                let can_save = has_changes && state.original_pcm.is_some();
                let disabled_reason = if state.original_pcm.is_none() {
                    tl!("No audio loaded")
                } else {
                    tl!("Make an edit first")
                };
                ui.horizontal(|ui| {
                    if crate::primary_button_enabled(ui, tl!("Save"), can_save, disabled_reason)
                        .clicked()
                    {
                        save = true;
                    }
                    if ui.button(tl!("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            });
        });

    if play_all {
        play_from_playhead(&mut editor.ui.audio_editor, now);
    }
    if play_sel {
        play_selection(&mut editor.ui.audio_editor, now);
    }
    if stop_play {
        editor.ui.audio_editor.stop_playback();
    }
    if do_zoom_out {
        editor.ui.audio_editor.zoom_out();
    }
    if do_zoom_in {
        editor.ui.audio_editor.zoom_in();
    }
    if do_undo {
        editor.ui.audio_editor.undo_edit();
    }
    if do_redo {
        editor.ui.audio_editor.redo_edit();
    }
    if do_delete {
        let _ = editor.ui.audio_editor.delete_selection();
    }
    if do_keep {
        let _ = editor.ui.audio_editor.keep_selection();
    }
    if do_silence {
        let _ = editor.ui.audio_editor.insert_silence();
    }
    if do_fade_in {
        let _ = editor.ui.audio_editor.fade_in();
    }
    if do_fade_out {
        let _ = editor.ui.audio_editor.fade_out();
    }
    if do_volume {
        let _ = editor.ui.audio_editor.apply_volume();
    }

    if save {
        let _ = save_audio_editor(editor);
    } else if !open || cancel {
        close_audio_editor(editor);
    }

    if editor.ui.audio_editor.open && editor.ui.audio_editor.playing {
        ctx.request_repaint();
    }
}

/// Destructive edits that render `trim` and `cuts` out of a clip of
/// `file_duration_ms` (or open-ended when `None`), in reverse file-time
/// order so each range still addresses the running clip: trailing trim
/// `[window_end, file_dur)`, merged `ClipMap::removed_parts()` last-first,
/// and leading trim `[0, window_start)`.
#[must_use]
pub fn cut_edits(
    trim: Option<Trim>,
    cuts: &[MediaCut],
    file_duration_ms: Option<u64>,
) -> Vec<MediaEdit> {
    let map = ClipMap::new(trim, cuts, file_duration_ms);
    if map.kept_parts().is_empty() {
        return Vec::new();
    }
    let mut edits = Vec::new();
    if let (Some(window_end), Some(file_dur)) = (map.window_end_ms(), file_duration_ms)
        && window_end < file_dur
    {
        edits.push(MediaEdit::CutRange {
            start_ms: window_end,
            end_ms: file_dur,
        });
    }
    for cut in map.removed_parts().iter().rev() {
        if cut.end_ms > cut.start_ms {
            edits.push(MediaEdit::CutRange {
                start_ms: cut.start_ms,
                end_ms: cut.end_ms,
            });
        }
    }
    let window_start = map.window_start_ms();
    if window_start > 0 {
        edits.push(MediaEdit::CutRange {
            start_ms: 0,
            end_ms: window_start,
        });
    }
    edits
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
    if cuts.is_empty() {
        return false;
    }
    let prefix = cut_edits(trim, cuts, file_duration_ms);
    !prefix.is_empty() && edits.starts_with(&prefix)
}

/// The trim, removed parts and captions of the clip the editors opened
/// with, read back from the course at save time.
pub(crate) fn current_editor_clip(
    editor: &Editor,
    slide_id: &str,
    object_id: &str,
) -> Option<(Option<Trim>, Vec<MediaCut>, Option<String>)> {
    editor
        .session
        .course
        .slide(slide_id)
        .and_then(|slide| slide.object(object_id))
        .and_then(|(object, _)| match &object.kind {
            coursecraft_course::ObjectKind::Audio {
                trim,
                cuts,
                captions,
                ..
            }
            | coursecraft_course::ObjectKind::Video {
                trim,
                cuts,
                captions,
                ..
            } => Some((*trim, cuts.clone(), captions.clone())),
            _ => None,
        })
}

/// Whether the clip's trim and removed parts are still the ones the
/// editor opened with. When they changed elsewhere meanwhile, a save
/// would render against the wrong clip, so the editor stops with a
/// plain message and keeps its edits.
pub(crate) fn editor_clip_unchanged(
    editor: &Editor,
    slide_id: &str,
    object_id: &str,
    opened_trim: Option<Trim>,
    opened_cuts: &[MediaCut],
) -> bool {
    current_editor_clip(editor, slide_id, object_id)
        .is_some_and(|(trim, cuts, _)| trim == opened_trim && cuts == opened_cuts)
}

/// One retimed sidecar asset: its new media-library name and bytes.
type RetimedAsset = (String, Arc<[u8]>);

/// New caption and transcript-sidecar assets retimed through `edits`
/// for a rendered file saved as `new_src`: the caption file beside
/// the original clip, and the word-timed transcript beside it when
/// one parses. Retiming goes through the shared maps in
/// `coursecraft-course`; the originals stay untouched for undo and
/// for any other clip still using them.
pub(crate) fn prepare_retimed_assets(
    editor: &Editor,
    original_src: &str,
    new_src: &str,
    captions_src: Option<&str>,
    edits: &[MediaEdit],
    duration_ms: Option<u64>,
) -> (Option<RetimedAsset>, Option<RetimedAsset>) {
    let caption_asset = captions_src.and_then(|cap_src| {
        let bytes = editor.media.get(cap_src)?;
        let retimed = coursecraft_course::retime_webvtt_through_edits(bytes, edits, duration_ms);
        let ext = cap_src.rsplit_once('.').map_or("vtt", |(_, ext)| ext);
        let name = coursecraft_engine::media_edit::edited_asset_name(cap_src, ext, |candidate| {
            editor.media_contains(candidate)
        });
        Some((name, Arc::from(retimed)))
    });
    let sidecar_asset = coursecraft_course::transcript_sidecar_src(original_src)
        .and_then(|sidecar_src| {
            editor
                .media_get(&sidecar_src)
                .map(|bytes| (sidecar_src, bytes))
        })
        .and_then(|(sidecar_src, bytes)| {
            let transcript = coursecraft_course::parse_transcript(bytes).ok()?;
            let map = coursecraft_course::EditTimeMap::new(edits, duration_ms);
            let retimed = coursecraft_course::retime_transcript(&transcript, &map);
            let json = coursecraft_course::to_transcript_json(&retimed).ok()?;
            let _ = sidecar_src;
            let new_key = coursecraft_course::transcript_sidecar_src(new_src)?;
            Some((new_key, Arc::from(json)))
        });
    (caption_asset, sidecar_asset)
}

/// Clear a clip's non-destructive trim and cuts in one undo step when
/// the author undid every seeded edit inside the Audio or Video Editor
/// and clicked Save, keeping the original file, cues and captions intact.
pub(crate) fn clear_opened_trim_and_cuts(
    editor: &mut Editor,
    slide_id: &str,
    object_id: &str,
    opened_trim: Option<Trim>,
    opened_cuts: &[MediaCut],
    file_duration_ms: Option<u64>,
) -> Result<(), String> {
    if !editor_clip_unchanged(editor, slide_id, object_id, opened_trim, opened_cuts) {
        return Err(
            tl!(
                "This clip changed since the editor opened. Your edits are kept here; close the editor and reopen it to save them."
            )
            .to_owned(),
        );
    }
    let mut steps: Vec<(String, serde_json::Value)> = Vec::new();
    if !opened_cuts.is_empty() {
        let mut params = serde_json::json!({
            "slide": slide_id,
            "object": object_id,
        });
        if let Some(dur) = file_duration_ms.filter(|&d| d > 0)
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert("file_duration_ms".to_owned(), serde_json::json!(dur));
        }
        steps.push(("media.clear_cuts".to_owned(), params));
    }
    if opened_trim.is_some() {
        let mut params = serde_json::json!({
            "slide": slide_id,
            "object": object_id,
            "trim": serde_json::Value::Null,
        });
        if let Some(dur) = file_duration_ms.filter(|&d| d > 0)
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert("file_duration_ms".to_owned(), serde_json::json!(dur));
        }
        steps.push(("media.set_trim".to_owned(), params));
    }
    if steps.is_empty() {
        return Ok(());
    }
    if editor.run_batch(&steps).is_none() {
        let msg = editor
            .ui
            .last_error
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_else(|| tl!("Could not save edits.").to_owned());
        return Err(msg);
    }
    Ok(())
}

/// Save the edited audio as a new media asset and apply it with one
/// `media.apply_edits` engine command, preserving `original_src` for undo.
pub fn save_audio_editor(editor: &mut Editor) -> bool {
    if editor.ui.audio_editor.edits.is_empty() {
        if editor.ui.audio_editor.trim.is_none() && editor.ui.audio_editor.cuts.is_empty() {
            close_audio_editor(editor);
            return true;
        }
        editor.ui.audio_editor.stop_playback();
        let slide_id = editor.ui.audio_editor.slide_id.clone();
        let object_id = editor.ui.audio_editor.object_id.clone();
        let opened_trim = editor.ui.audio_editor.trim;
        let opened_cuts = editor.ui.audio_editor.cuts.clone();
        let duration_ms = original_duration_ms(editor.ui.audio_editor.original_pcm.as_ref());
        if let Err(msg) = clear_opened_trim_and_cuts(
            editor,
            &slide_id,
            &object_id,
            opened_trim,
            &opened_cuts,
            duration_ms,
        ) {
            editor.ui.audio_editor.error = Some(msg);
            return false;
        }
        close_audio_editor(editor);
        editor.set_status(tl!("Audio edits saved"));
        return true;
    }

    editor.ui.audio_editor.stop_playback();
    let slide_id = editor.ui.audio_editor.slide_id.clone();
    let object_id = editor.ui.audio_editor.object_id.clone();
    let original_src = editor.ui.audio_editor.original_src.clone();
    let edits = editor.ui.audio_editor.edits.clone();
    let duration_ms = original_duration_ms(editor.ui.audio_editor.original_pcm.as_ref());
    // The clip must still carry the trim and removed parts this editor
    // opened with; otherwise the saved edits would render against a
    // different clip than the preview showed. Stop before rendering
    // and keep the edits.
    let opened_trim = editor.ui.audio_editor.trim;
    let opened_cuts = editor.ui.audio_editor.cuts.clone();
    let Some((_, _, captions_src)) = current_editor_clip(editor, &slide_id, &object_id)
        .filter(|(trim, cuts, _)| *trim == opened_trim && *cuts == opened_cuts)
    else {
        editor.ui.audio_editor.error = Some(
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
        editor.ui.audio_editor.error =
            Some(tl!("The caption file for this clip is missing.").to_owned());
        return false;
    }

    let Some(orig_bytes) = editor.media.get(&original_src).cloned() else {
        editor.ui.audio_editor.error = Some(tl!("Original audio file is missing.").to_owned());
        return false;
    };

    let ext_hint = original_src.rsplit_once('.').map(|(_, ext)| ext);
    let encoded =
        match coursecraft_engine::media_edit::render_audio_edits(&orig_bytes, ext_hint, &edits) {
            Ok(encoded) => encoded,
            Err(err) => {
                editor.ui.audio_editor.error = Some(err.to_string());
                return false;
            }
        };

    let new_src = coursecraft_engine::media_edit::edited_asset_name(
        &original_src,
        encoded.ext,
        |candidate| editor.media_contains(candidate),
    );
    editor.media.push(new_src.clone(), Arc::from(encoded.bytes));
    editor.audio_waveforms.remove(&new_src);
    editor.audio_durations.remove(&new_src);
    editor.audio_analysis_jobs.remove(&new_src);

    // Captions (and the transcript sidecar) move into the new file's
    // times as new assets, attached in the same undo step, so undo
    // brings back the old file, times and captions together.
    let (caption_asset, sidecar_asset) = prepare_retimed_assets(
        editor,
        &original_src,
        &new_src,
        captions_src.as_deref(),
        &edits,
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
        "slide": slide_id,
        "object": object_id,
        "src": new_src,
        "edits": edits,
        "duration_ms": duration_ms,
        "include_cuts": true,
    });
    if let Some((cap_name, _)) = &caption_asset
        && let Some(map) = params.as_object_mut()
    {
        map.insert("captions".to_owned(), serde_json::json!(cap_name));
    }
    if editor.run("media.apply_edits", params).is_none() {
        editor
            .media
            .retain(|(name, _)| name != &new_src && !pushed.iter().any(|pushed| pushed == name));
        let msg = editor
            .ui
            .last_error
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_else(|| tl!("Could not save audio edits.").to_owned());
        editor.ui.audio_editor.error = Some(msg);
        return false;
    }

    editor.ensure_audio_waveform(&new_src);
    close_audio_editor(editor);
    editor.set_status(tl!("Audio edits saved"));
    true
}

/// Compute a normalised peak amplitude envelope (`0.0..=1.0`, at most `bins`)
/// from decoded PCM.
#[must_use]
pub fn compute_peaks(pcm: &Pcm, bins: usize) -> Vec<f32> {
    if bins == 0 || pcm.channels == 0 || pcm.samples.is_empty() {
        return Vec::new();
    }
    let channels = usize::from(pcm.channels);
    let frames = pcm.samples.len() / channels;
    if frames == 0 {
        return Vec::new();
    }
    let num_peaks = frames.min(bins);
    let mut peaks = Vec::with_capacity(num_peaks);
    for i in 0..num_peaks {
        let (start, end) = peak_frame_range(i, frames, num_peaks);
        let bucket = pcm
            .samples
            .get(start.saturating_mul(channels)..end.saturating_mul(channels))
            .unwrap_or(&[]);
        let peak = bucket
            .iter()
            .map(|s| s.abs())
            .filter(|amp| amp.is_finite())
            .fold(0.0_f32, |acc, amp| acc.max(amp.min(1.0)));
        peaks.push(peak);
    }
    peaks
}

/// Compute the `[start, end)` frame indices for peak bucket `bin` out of
/// `num_peaks` over `frames` total frames using `u128` arithmetic so 32-bit
/// (`wasm32`) targets never overflow `bin * frames`.
#[must_use]
pub(crate) fn peak_frame_range(bin: usize, frames: usize, num_peaks: usize) -> (usize, usize) {
    if frames == 0 || num_peaks == 0 || bin >= num_peaks {
        return (0, 0);
    }
    let frames_u = frames as u128;
    let num_peaks_u = num_peaks as u128;
    let bin_u = bin as u128;
    let start = usize::try_from(bin_u.saturating_mul(frames_u) / num_peaks_u)
        .unwrap_or(frames)
        .min(frames);
    let raw_end = usize::try_from(bin_u.saturating_add(1).saturating_mul(frames_u) / num_peaks_u)
        .unwrap_or(frames);
    let end = raw_end.max(start.saturating_add(1)).min(frames);
    (start, end)
}

/// Duration in milliseconds of a decoded [`Pcm`] buffer.
#[must_use]
pub fn pcm_duration_ms(pcm: &Pcm) -> u64 {
    if pcm.sample_rate == 0 || pcm.channels == 0 {
        return 0;
    }
    let frames = pcm.samples.len() / usize::from(pcm.channels);
    let ms = (frames as u128).saturating_mul(1000) / u128::from(pcm.sample_rate);
    u64::try_from(ms).unwrap_or(u64::MAX)
}

/// Normalise two selection endpoints into `Some((start_ms, end_ms))` when
/// non-empty (`start_ms < end_ms`), or `None` when equal.
#[must_use]
pub fn normalised_selection(a: u64, b: u64) -> Option<(u64, u64)> {
    let (start, end) = if a <= b { (a, b) } else { (b, a) };
    (start < end).then_some((start, end))
}

/// Map an x coordinate in `rect` to a timestamp in milliseconds given the clip
/// duration, `zoom` (`1.0..=16.0`), and `scroll_frac` (`0.0..=1.0`).
#[must_use]
pub fn x_to_ms(x: f32, rect: Rect, duration_ms: u64, zoom: f32, scroll_frac: f32) -> u64 {
    if duration_ms == 0 || rect.width() <= 0.0 || !x.is_finite() {
        return 0;
    }
    let (start_frac, vis_frac) = visible_window(zoom, scroll_frac);
    let rel_x = ((x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
    let clip_frac = (start_frac + rel_x * vis_frac).clamp(0.0, 1.0);
    let ms = (f64::from(clip_frac) * duration_ms as f64).round();
    if !ms.is_finite() || ms <= 0.0 {
        0
    } else {
        (ms as u64).min(duration_ms)
    }
}

/// Map a timestamp in milliseconds to an x coordinate relative to `rect`.
#[must_use]
pub fn ms_to_x(ms: u64, rect: Rect, duration_ms: u64, zoom: f32, scroll_frac: f32) -> f32 {
    if duration_ms == 0 || rect.width() <= 0.0 {
        return rect.min.x;
    }
    let (start_frac, vis_frac) = visible_window(zoom, scroll_frac);
    let clip_frac = (ms.min(duration_ms) as f64 / duration_ms as f64) as f32;
    let rel_x = (clip_frac - start_frac) / vis_frac;
    rect.min.x + rel_x * rect.width()
}

/// Format milliseconds as `mm:ss.t`.
#[must_use]
pub fn format_mmss_t(ms: u64) -> String {
    let tenths_total = ms / 100;
    let tenths = tenths_total % 10;
    let total_secs = tenths_total / 10;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}.{tenths}")
}

fn sanitize_zoom(zoom: f32) -> f32 {
    if zoom.is_finite() {
        zoom.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        MIN_ZOOM
    }
}

fn sanitize_scroll(scroll_frac: f32, zoom: f32) -> f32 {
    if sanitize_zoom(zoom) <= MIN_ZOOM || !scroll_frac.is_finite() {
        0.0
    } else {
        scroll_frac.clamp(0.0, 1.0)
    }
}

fn visible_window(zoom: f32, scroll_frac: f32) -> (f32, f32) {
    let z = sanitize_zoom(zoom);
    let vis_frac = 1.0 / z;
    let sf = sanitize_scroll(scroll_frac, z);
    let start_frac = (1.0 - vis_frac) * sf;
    (start_frac, vis_frac)
}

fn original_duration_ms(pcm: Option<&Pcm>) -> Option<u64> {
    pcm.map(pcm_duration_ms).filter(|&d| d > 0)
}

fn running_duration_ms(orig_duration_ms: u64, edits: &[MediaEdit]) -> u64 {
    let mut cur = orig_duration_ms;
    for edit in edits {
        match *edit {
            MediaEdit::KeepRange { start_ms, end_ms } => {
                cur = end_ms.saturating_sub(start_ms);
            }
            MediaEdit::CutRange { start_ms, end_ms } => {
                cur = cur.saturating_sub(end_ms.saturating_sub(start_ms));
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

fn apply_all_edits(orig: &Pcm, edits: &[MediaEdit]) -> Result<Pcm, String> {
    let orig_dur = original_duration_ms(Some(orig));
    coursecraft_course::validate_media_edits(edits, orig_dur, false).map_err(|reason| {
        craft_i18n::fmt(
            tl!("Could not apply edit: {reason}"),
            &[("reason", &reason)],
        )
    })?;
    let ops: Vec<AudioEditOp> = edits
        .iter()
        .map(media_edit_to_audio_op)
        .collect::<Result<Vec<_>, String>>()?;
    apply_audio_edits(orig, &ops).map_err(|err| {
        craft_i18n::fmt(
            tl!("Could not apply edit: {reason}"),
            &[("reason", &err.to_string())],
        )
    })
}

fn media_edit_to_audio_op(edit: &MediaEdit) -> Result<AudioEditOp, String> {
    match *edit {
        MediaEdit::KeepRange { start_ms, end_ms } => {
            Ok(AudioEditOp::KeepRange { start_ms, end_ms })
        }
        MediaEdit::CutRange { start_ms, end_ms } => Ok(AudioEditOp::CutRange { start_ms, end_ms }),
        MediaEdit::InsertSilence { at_ms, duration_ms } => {
            Ok(AudioEditOp::InsertSilence { at_ms, duration_ms })
        }
        MediaEdit::FadeIn { start_ms, end_ms } => Ok(AudioEditOp::FadeIn { start_ms, end_ms }),
        MediaEdit::FadeOut { start_ms, end_ms } => Ok(AudioEditOp::FadeOut { start_ms, end_ms }),
        MediaEdit::Volume {
            start_ms,
            end_ms,
            gain,
        } => Ok(AudioEditOp::Volume {
            start_ms,
            end_ms,
            gain,
        }),
        MediaEdit::Crop { .. } => Err(tl!("Crop is only valid for video.").to_owned()),
    }
}

fn slice_pcm_range(pcm: &Pcm, start_ms: u64, end_ms: u64) -> Option<Pcm> {
    if pcm.sample_rate == 0 || pcm.channels == 0 || start_ms >= end_ms {
        return None;
    }
    let channels = usize::from(pcm.channels);
    let total_frames = pcm.samples.len() / channels;
    let start_frame =
        usize::try_from(u128::from(start_ms).saturating_mul(u128::from(pcm.sample_rate)) / 1000)
            .unwrap_or(total_frames)
            .min(total_frames);
    let end_frame =
        usize::try_from(u128::from(end_ms).saturating_mul(u128::from(pcm.sample_rate)) / 1000)
            .unwrap_or(total_frames)
            .min(total_frames);
    if start_frame >= end_frame {
        return None;
    }
    let slice = pcm
        .samples
        .get(start_frame.saturating_mul(channels)..end_frame.saturating_mul(channels))?;
    Some(Pcm {
        sample_rate: pcm.sample_rate,
        channels: pcm.channels,
        samples: slice.to_vec(),
    })
}

pub(crate) fn play_from_playhead(state: &mut AudioEditorState, now: f64) {
    let dur = state.duration_ms();
    if dur == 0 {
        return;
    }
    let start_ms = if state.playhead_ms >= dur {
        0
    } else {
        state.playhead_ms
    };
    state.playhead_ms = start_ms;
    start_range_playback(state, start_ms, dur, None, now);
}

fn play_selection(state: &mut AudioEditorState, now: f64) {
    let Some((start_ms, end_ms)) = state.selection else {
        return;
    };
    state.playhead_ms = start_ms;
    start_range_playback(state, start_ms, end_ms, Some(end_ms), now);
}

fn start_range_playback(
    state: &mut AudioEditorState,
    start_ms: u64,
    end_ms: u64,
    range_end_ms: Option<u64>,
    now: f64,
) {
    let Some(pcm) = state.preview_pcm.as_ref() else {
        return;
    };
    let Some(sliced) = slice_pcm_range(pcm, start_ms, end_ms) else {
        return;
    };
    let Ok(wav) = encode_pcm_wav(&sliced) else {
        state.error = Some(tl!("Could not prepare preview audio.").to_owned());
        return;
    };
    state.preview_seq = state.preview_seq.wrapping_add(1);
    let preview_src = format!("audio-editor-preview-{}.wav", state.preview_seq);
    let player = state
        .player
        .get_or_insert_with(coursecraft_playback::create_default_backend);
    player.stop_all();
    player.play(
        PREVIEW_OBJECT,
        &preview_src,
        MediaKind::Audio,
        Arc::from(wav),
    );
    state.playing = true;
    state.play_start_ms = start_ms;
    state.play_range_end_ms = range_end_ms;
    state.play_started_at = now;
}

fn tick_playback(state: &mut AudioEditorState, now: f64) {
    if !state.playing {
        return;
    }
    let dur = state.duration_ms();
    let end_limit = state.play_range_end_ms.unwrap_or(dur).min(dur);

    let ended = state
        .player
        .as_mut()
        .is_some_and(|p| p.take_ended().iter().any(|id| id == PREVIEW_OBJECT));
    if ended {
        state.stop_playback();
        state.playhead_ms = end_limit;
        return;
    }

    let elapsed_secs = (now - state.play_started_at).max(0.0);
    let wall_ms = if elapsed_secs.is_finite() {
        (elapsed_secs * 1000.0).round() as u64
    } else {
        0
    };
    let rel_ms = state
        .player
        .as_ref()
        .and_then(|p| p.position_ms(PREVIEW_OBJECT))
        .filter(|&ms| ms > 0)
        .unwrap_or(wall_ms);
    let abs_ms = state.play_start_ms.saturating_add(rel_ms);

    if abs_ms >= end_limit {
        state.stop_playback();
        state.playhead_ms = end_limit;
    } else {
        state.playhead_ms = abs_ms;
    }
}

fn draw_waveform_area(ui: &mut Ui, state: &mut AudioEditorState, p: &coursecraft_render::Palette) {
    let width = ui.available_width().max(120.0);
    let ruler_height = 20.0;
    let wave_height = 132.0;
    let dur = state.duration_ms();

    let (ruler_rect, _) = ui.allocate_exact_size(vec2(width, ruler_height), Sense::hover());
    let (wave_rect, wave_resp) =
        ui.allocate_exact_size(vec2(width, wave_height), Sense::click_and_drag());

    handle_waveform_interaction(state, wave_rect, &wave_resp, dur);

    paint_ruler(ui, ruler_rect, dur, state.zoom, state.scroll_frac, p);
    paint_waveform(ui, wave_rect, state, dur, p);
    paint_playhead(
        ui,
        ruler_rect,
        wave_rect,
        state.playhead_ms,
        dur,
        state.zoom,
        state.scroll_frac,
        p,
    );
}

fn handle_waveform_interaction(
    state: &mut AudioEditorState,
    wave_rect: Rect,
    resp: &egui::Response,
    dur: u64,
) {
    if dur == 0 {
        return;
    }
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(pos) = resp.interact_pointer_pos()
    {
        state.stop_playback();
        let ms = x_to_ms(pos.x, wave_rect, dur, state.zoom, state.scroll_frac);
        state.drag_anchor_ms = Some(ms);
        state.playhead_ms = ms;
        state.selection = None;
    } else if resp.dragged_by(egui::PointerButton::Primary)
        && let Some(pos) = resp.interact_pointer_pos()
        && let Some(anchor) = state.drag_anchor_ms
    {
        let ms = x_to_ms(pos.x, wave_rect, dur, state.zoom, state.scroll_frac);
        state.selection = normalised_selection(anchor, ms);
        state.playhead_ms = ms;
    } else if resp.drag_stopped_by(egui::PointerButton::Primary) {
        state.drag_anchor_ms = None;
    } else if resp.clicked_by(egui::PointerButton::Primary)
        && let Some(pos) = resp.interact_pointer_pos()
    {
        state.stop_playback();
        let ms = x_to_ms(pos.x, wave_rect, dur, state.zoom, state.scroll_frac);
        state.playhead_ms = ms;
        state.selection = None;
        state.drag_anchor_ms = None;
    }
}

fn paint_ruler(
    ui: &Ui,
    rect: Rect,
    dur: u64,
    zoom: f32,
    scroll_frac: f32,
    p: &coursecraft_render::Palette,
) {
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::ZERO, p.panel);
    painter.line_segment(
        [pos2(rect.min.x, rect.max.y), pos2(rect.max.x, rect.max.y)],
        Stroke::new(1.0, p.border),
    );
    if dur == 0 {
        return;
    }

    let (start_frac, vis_frac) = visible_window(zoom, scroll_frac);
    let vis_start_ms = (f64::from(start_frac) * dur as f64).floor() as u64;
    let vis_end_ms = ((f64::from(start_frac + vis_frac) * dur as f64).ceil() as u64).min(dur);
    let vis_span = vis_end_ms.saturating_sub(vis_start_ms).max(1);

    let step = pick_tick_step_ms(vis_span);
    let first_tick = (vis_start_ms / step) * step;
    let font = egui::FontId::monospace(coursecraft_render::SIZE_SMALL);

    let mut tick = first_tick;
    while tick <= vis_end_ms {
        let x = ms_to_x(tick, rect, dur, zoom, scroll_frac);
        if x >= rect.min.x - 1.0 && x <= rect.max.x + 1.0 {
            painter.line_segment(
                [pos2(x, rect.max.y - 6.0), pos2(x, rect.max.y)],
                Stroke::new(1.0, p.border_strong),
            );
            painter.text(
                pos2(x + 3.0, rect.min.y + 2.0),
                egui::Align2::LEFT_TOP,
                format_mmss_t(tick),
                font.clone(),
                p.text_tertiary,
            );
        }
        tick = match tick.checked_add(step) {
            Some(next) if next > tick => next,
            _ => break,
        };
    }
}

fn pick_tick_step_ms(vis_span_ms: u64) -> u64 {
    const STEPS: &[u64] = &[100, 200, 500, 1_000, 2_000, 5_000, 10_000, 30_000, 60_000];
    for &step in STEPS {
        if vis_span_ms / step <= 8 {
            return step;
        }
    }
    120_000
}

fn paint_waveform(
    ui: &Ui,
    rect: Rect,
    state: &AudioEditorState,
    dur: u64,
    p: &coursecraft_render::Palette,
) {
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::same(2), p.input);
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );

    let center_y = rect.center().y;
    painter.line_segment(
        [pos2(rect.min.x, center_y), pos2(rect.max.x, center_y)],
        Stroke::new(1.0, p.border),
    );

    let sel_x = state.selection.map(|(s, e)| {
        let x0 = ms_to_x(s, rect, dur, state.zoom, state.scroll_frac).clamp(rect.min.x, rect.max.x);
        let x1 = ms_to_x(e, rect, dur, state.zoom, state.scroll_frac).clamp(rect.min.x, rect.max.x);
        (x0, x1)
    });

    if let Some((x0, x1)) = sel_x
        && x1 > x0
    {
        let band = Rect::from_min_max(pos2(x0, rect.min.y), pos2(x1, rect.max.y));
        painter.rect_filled(band, CornerRadius::ZERO, p.accent.gamma_multiply(0.2));
    }

    let peaks = &state.waveform_peaks;
    if peaks.is_empty() || dur == 0 {
        return;
    }

    let (start_frac, vis_frac) = visible_window(state.zoom, state.scroll_frac);
    let max_half_h = (rect.height() * 0.44).max(1.0);
    let step = 2.0_f32;
    let width = rect.width().max(1.0);
    let n = peaks.len();
    let mut x = rect.min.x + 1.0;

    while x < rect.max.x - 1.0 {
        let u0 = ((x - rect.min.x) / width).clamp(0.0, 1.0);
        let u1 = ((x + step - rect.min.x) / width).clamp(0.0, 1.0);
        let t0 = (start_frac + u0 * vis_frac).clamp(0.0, 1.0);
        let t1 = (start_frac + u1 * vis_frac).clamp(0.0, 1.0);
        let i0 = ((t0 * n as f32).floor() as usize).min(n - 1);
        let i1 = ((t1 * n as f32).ceil() as usize).max(i0 + 1).min(n);
        let peak = peaks[i0..i1].iter().copied().fold(0.0_f32, f32::max);
        let half_h = (peak * max_half_h).max(1.0);
        let in_sel = sel_x.is_some_and(|(x0, x1)| x >= x0 && x <= x1);
        let color = if in_sel { p.accent } else { p.text_secondary };
        painter.line_segment(
            [pos2(x, center_y - half_h), pos2(x, center_y + half_h)],
            Stroke::new(1.0, color),
        );
        x += step;
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_playhead(
    ui: &Ui,
    ruler_rect: Rect,
    wave_rect: Rect,
    playhead_ms: u64,
    dur: u64,
    zoom: f32,
    scroll_frac: f32,
    p: &coursecraft_render::Palette,
) {
    if dur == 0 {
        return;
    }
    let x = ms_to_x(playhead_ms, wave_rect, dur, zoom, scroll_frac);
    if x < wave_rect.min.x - 1.0 || x > wave_rect.max.x + 1.0 {
        return;
    }
    let painter = ui
        .painter()
        .with_clip_rect(ruler_rect.union(wave_rect).expand(2.0));
    painter.line_segment(
        [pos2(x, ruler_rect.min.y), pos2(x, wave_rect.max.y)],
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

fn draw_horizontal_scrollbar(
    ui: &mut Ui,
    state: &mut AudioEditorState,
    p: &coursecraft_render::Palette,
) {
    let width = ui.available_width().max(120.0);
    let (track, resp) = ui.allocate_exact_size(vec2(width, 12.0), Sense::click_and_drag());
    let z = sanitize_zoom(state.zoom);
    let vis_frac = (1.0 / z).clamp(0.05, 1.0);
    let thumb_w = (track.width() * vis_frac).max(24.0).min(track.width());
    let slack_px = (track.width() - thumb_w).max(0.0);

    if (resp.dragged_by(egui::PointerButton::Primary)
        || resp.clicked_by(egui::PointerButton::Primary))
        && slack_px > 0.0
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let thumb_left = (pos.x - thumb_w * 0.5 - track.min.x).clamp(0.0, slack_px);
        state.scroll_frac = (thumb_left / slack_px).clamp(0.0, 1.0);
    }

    let sf = sanitize_scroll(state.scroll_frac, z);
    let thumb_x = track.min.x + sf * slack_px;
    let thumb = Rect::from_min_size(pos2(thumb_x, track.min.y + 1.0), vec2(thumb_w, 10.0));

    let painter = ui.painter();
    painter.rect_filled(track, CornerRadius::same(4), p.panel);
    let thumb_color = if resp.hovered() || resp.dragged() {
        p.border_strong
    } else {
        Color32::from_rgba_unmultiplied(
            p.text_secondary.r(),
            p.text_secondary.g(),
            p.text_secondary.b(),
            140,
        )
    };
    painter.rect_filled(thumb, CornerRadius::same(4), thumb_color);
}
