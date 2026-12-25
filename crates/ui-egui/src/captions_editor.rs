//! Closed Captions editor modal window, export, and delete helpers (M85 step s6).
//!
//! Lets the author add, edit, reorder, preview against media playback, and
//! remove closed-caption cues for an audio or video object. Saving writes a
//! fresh WebVTT asset into `editor.media` and runs one `object.set_captions`
//! engine command (preserving any previous caption asset so course undo
//! restores it). Works on both desktop and web.

use std::sync::Arc;

use coursecraft_course::{ClipMap, MediaCut, ObjectKind, Trim};
use coursecraft_media::webvtt::{MAX_CUES, MAX_INPUT_BYTES};
use coursecraft_media::{Cue, parse_webvtt, tidy_cues, to_srt, to_webvtt};
use coursecraft_playback::{MediaBackend, MediaKind};
use coursecraft_render::palette;
use egui::{Color32, CornerRadius, Id, Key, Modifiers, RichText, ScrollArea, Stroke, TextEdit, Ui};

use crate::dialog::Dialog;
use crate::{Editor, EditorRequest};

/// Object id used for preview playback inside the Captions Editor window.
const PREVIEW_OBJECT: &str = "captions-editor-preview";

/// Default length of a newly added cue in milliseconds.
const DEFAULT_CUE_MS: u64 = 2_000;

/// Maximum timestamp accepted by `parse_cue_time` (100 hours in ms).
const MAX_CUE_MS: u64 = 360_000_000;

/// One editable cue row inside the Captions Editor dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptionRow {
    pub start: String,
    pub end: String,
    pub text: String,
}

/// Modal state for the Closed Captions editor window.
pub struct CaptionsEditorState {
    pub open: bool,
    pub slide_id: String,
    pub object_id: String,
    pub media_src: String,
    pub media_kind: MediaKind,
    pub existing_captions_src: Option<String>,
    /// Trim and removed parts of the clip, in file time. Caption times
    /// stay in file time; rows in a removed part are marked, and
    /// preview playback follows the cuts.
    pub trim: Option<Trim>,
    pub cuts: Vec<MediaCut>,
    /// Probed file duration in milliseconds, when known, so `clip_map()`
    /// knows trailing cuts and stops preview playback at `effective_end_ms()`.
    pub file_duration_ms: Option<u64>,
    pub cues: Vec<CaptionRow>,
    pub playing: bool,
    pub play_started_at: f64,
    pub playhead_ms: u64,
    pub error: Option<String>,
    pub note: Option<String>,
    pub player: Option<Box<dyn MediaBackend>>,
    play_start_ms: u64,
    /// Last removed part a skip seek was sent for, as `(cut start_ms, pos_ms)`,
    /// so async backends do not receive a seek every frame while catching up.
    cut_skip_state: Option<(u64, u64)>,
}

impl Default for CaptionsEditorState {
    fn default() -> Self {
        Self {
            open: false,
            slide_id: String::new(),
            object_id: String::new(),
            media_src: String::new(),
            media_kind: MediaKind::Audio,
            existing_captions_src: None,
            trim: None,
            cuts: Vec::new(),
            file_duration_ms: None,
            cues: Vec::new(),
            playing: false,
            play_started_at: 0.0,
            playhead_ms: 0,
            error: None,
            note: None,
            player: None,
            play_start_ms: 0,
            cut_skip_state: None,
        }
    }
}

impl CaptionsEditorState {
    /// Append a new cue starting at the previous cue's end (or `00:00.000`)
    /// with a 2-second default duration.
    pub fn add_cue(&mut self) {
        if self.cues.len() >= MAX_CUES {
            self.error = Some(crate::i18n::translate_with(
                "Maximum of {max} cues reached.",
                &[("max", &MAX_CUES.to_string())],
            ));
            return;
        }
        let start_ms = self
            .cues
            .last()
            .and_then(|row| parse_cue_time(&row.end))
            .unwrap_or(0)
            .min(MAX_CUE_MS.saturating_sub(DEFAULT_CUE_MS));
        let end_ms = start_ms.saturating_add(DEFAULT_CUE_MS);
        self.cues.push(CaptionRow {
            start: format_cue_time(start_ms),
            end: format_cue_time(end_ms),
            text: String::new(),
        });
        self.error = None;
    }

    /// Remove the cue row at `index` if present.
    pub fn remove_cue(&mut self, index: usize) {
        if index < self.cues.len() {
            self.cues.remove(index);
            self.error = None;
        }
    }

    /// Validate all rows, sort by start time, and resolve overlaps via `tidy_cues`.
    ///
    /// # Errors
    /// Returns a localized validation message if any row has an invalid start/end
    /// timestamp, `end <= start`, or empty text, or if `cues.len() > MAX_CUES`.
    pub fn build_cues(&self) -> Result<Vec<Cue>, String> {
        if self.cues.len() > MAX_CUES {
            return Err(crate::i18n::translate_with(
                "Too many cues (maximum {max}).",
                &[("max", &MAX_CUES.to_string())],
            ));
        }

        let mut built = Vec::with_capacity(self.cues.len());
        for (idx, row) in self.cues.iter().enumerate() {
            let num = (idx + 1).to_string();
            let start_ms = parse_cue_time(&row.start).ok_or_else(|| {
                crate::i18n::translate_with("Cue {n}: invalid start time.", &[("n", &num)])
            })?;
            let end_ms = parse_cue_time(&row.end).ok_or_else(|| {
                crate::i18n::translate_with("Cue {n}: invalid end time.", &[("n", &num)])
            })?;
            if end_ms <= start_ms {
                return Err(crate::i18n::translate_with(
                    "Cue {n}: end time must be after start time.",
                    &[("n", &num)],
                ));
            }
            let text = clean_row_text(&row.text).ok_or_else(|| {
                crate::i18n::translate_with(
                    "Cue {n}: caption text cannot be empty.",
                    &[("n", &num)],
                )
            })?;
            built.push(Cue {
                start_ms,
                end_ms,
                text,
            });
        }
        tidy_cues(&mut built, None);
        Ok(built)
    }

    /// The clip's time map (trim, removed parts, and probed file length
    /// when known, in file time).
    #[must_use]
    pub fn clip_map(&self) -> ClipMap {
        ClipMap::new(self.trim, &self.cuts, self.file_duration_ms)
    }

    /// Whether this row's times fall in a removed part, so it is marked
    /// "Removed part" (its stored times stay in file time either way).
    #[must_use]
    pub fn row_removed(&self, row: &CaptionRow) -> bool {
        caption_row_removed(&self.clip_map(), row)
    }

    /// Stop active preview playback and release playing state.
    pub fn stop_playback(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.stop_all();
        }
        self.playing = false;
        self.cut_skip_state = None;
    }

    /// Active caption text at `self.playhead_ms` from valid rows.
    #[must_use]
    pub fn active_caption_text(&self) -> Option<String> {
        let mut lines = Vec::new();
        for row in &self.cues {
            let Some(start_ms) = parse_cue_time(&row.start) else {
                continue;
            };
            let Some(end_ms) = parse_cue_time(&row.end) else {
                continue;
            };
            if start_ms <= self.playhead_ms
                && self.playhead_ms < end_ms
                && let Some(text) = clean_row_text(&row.text)
            {
                lines.push(text);
            }
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

/// Whether a caption row overlaps a removed part of `map`: starts
/// inside one, or runs from before a cut into it. A row starting
/// exactly at a cut's end is kept, like every other position.
#[must_use]
pub fn caption_row_removed(map: &ClipMap, row: &CaptionRow) -> bool {
    let Some(start_ms) = parse_cue_time(&row.start) else {
        return false;
    };
    let end_ms = parse_cue_time(&row.end).unwrap_or(start_ms);
    map.removed_parts()
        .iter()
        .any(|cut| start_ms < cut.end_ms && end_ms > cut.start_ms)
}

fn clean_row_text(raw: &str) -> Option<String> {
    let lines: Vec<&str> = raw
        .split(['\n', '\r'])
        .filter(|l| !l.trim().is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }
    Some(
        lines
            .join("\n")
            .chars()
            .take(coursecraft_media::webvtt::MAX_CUE_CHARS)
            .collect(),
    )
}

/// Format milliseconds as `mm:ss.mmm` (or `hh:mm:ss.mmm` when 1 hour or longer).
#[must_use]
pub fn format_cue_time(ms: u64) -> String {
    let hours = ms / 3_600_000;
    let minutes = (ms / 60_000) % 60;
    let seconds = (ms / 1_000) % 60;
    let millis = ms % 1_000;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
    } else {
        format!("{minutes:02}:{seconds:02}.{millis:03}")
    }
}

/// Parse a cue timestamp in `mm:ss.mmm`, `hh:mm:ss.mmm`, `m:ss.t`, `m:ss`, or `ss`
/// (with `.` or `,` millisecond separator).
#[must_use]
pub fn parse_cue_time(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (clock, millis) = match trimmed.split_once(['.', ',']) {
        Some((clock, frac)) => {
            if frac.is_empty() || frac.len() > 3 || !frac.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let scale = match frac.len() {
                1 => 100,
                2 => 10,
                _ => 1,
            };
            let val = frac.parse::<u64>().ok()?.checked_mul(scale)?;
            (clock, val)
        }
        None => (trimmed, 0),
    };

    let fields: Vec<&str> = clock.split(':').collect();
    let (hours, minutes, seconds) = match fields.as_slice() {
        [secs] => (0, 0, parse_clock_field(secs)?),
        [mins, secs] => {
            let m = parse_clock_field(mins)?;
            let s = parse_clock_field(secs)?;
            if s > 59 {
                return None;
            }
            (0, m, s)
        }
        [hrs, mins, secs] => {
            let h = parse_clock_field(hrs)?;
            let m = parse_clock_field(mins)?;
            let s = parse_clock_field(secs)?;
            if m > 59 || s > 59 {
                return None;
            }
            (h, m, s)
        }
        _ => return None,
    };

    let total = hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)?
        .checked_add(millis)?;
    (total <= MAX_CUE_MS).then_some(total)
}

fn parse_clock_field(raw: &str) -> Option<u64> {
    if raw.is_empty() || raw.len() > 9 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse().ok()
}

struct CaptionsMediaInfo {
    src: String,
    kind: MediaKind,
    captions: Option<String>,
    trim: Option<Trim>,
    cuts: Vec<MediaCut>,
}

fn media_info(editor: &Editor, slide_id: &str, object_id: &str) -> Option<CaptionsMediaInfo> {
    let (obj, _) = editor.session.course.slide(slide_id)?.object(object_id)?;
    match &obj.kind {
        ObjectKind::Audio {
            src,
            captions,
            trim,
            cuts,
            ..
        } => Some(CaptionsMediaInfo {
            src: src.clone(),
            kind: MediaKind::Audio,
            captions: captions.clone(),
            trim: *trim,
            cuts: cuts.clone(),
        }),
        ObjectKind::Video {
            src,
            captions,
            trim,
            cuts,
            ..
        } => Some(CaptionsMediaInfo {
            src: src.clone(),
            kind: MediaKind::Video,
            captions: captions.clone(),
            trim: *trim,
            cuts: cuts.clone(),
        }),
        _ => None,
    }
}

impl Editor {
    /// Open the Closed Captions editor modal for `object_id` on `slide_id`.
    ///
    /// Loads existing WebVTT captions if present. If the existing caption file
    /// is missing or unreadable, opens with an error message and leaves the
    /// course unchanged.
    pub fn open_captions_editor(&mut self, slide_id: &str, object_id: &str) {
        let Some(CaptionsMediaInfo {
            src: media_src,
            kind: media_kind,
            captions: captions_src,
            trim,
            cuts,
        }) = media_info(self, slide_id, object_id)
        else {
            return;
        };

        close_captions_editor(self);
        let file_duration_ms = match media_kind {
            MediaKind::Video => crate::timeline::cuts::probed_file_ms(self, true, &media_src),
            MediaKind::Audio => self
                .audio_durations
                .get(&media_src)
                .copied()
                .flatten()
                .or_else(|| {
                    self.media.get(&media_src).and_then(|bytes| {
                        coursecraft_playback::media_duration_ms(MediaKind::Audio, &media_src, bytes)
                    })
                }),
        };
        let mut state = CaptionsEditorState {
            open: true,
            slide_id: slide_id.to_owned(),
            object_id: object_id.to_owned(),
            media_src,
            media_kind,
            existing_captions_src: captions_src.clone(),
            trim,
            cuts,
            file_duration_ms,
            ..CaptionsEditorState::default()
        };

        if let Some(cap_src) = captions_src.as_deref() {
            match self.media.get(cap_src) {
                None => {
                    state.error =
                        Some(tl!("Caption file not found in the media library.").to_owned());
                }
                Some(bytes) => match parse_webvtt(bytes) {
                    Ok(cues) => {
                        state.cues = cues
                            .into_iter()
                            .take(MAX_CUES)
                            .map(|cue| CaptionRow {
                                start: format_cue_time(cue.start_ms),
                                end: format_cue_time(cue.end_ms),
                                text: cue.text,
                            })
                            .collect();
                    }
                    Err(err) => {
                        state.error = Some(crate::i18n::translate_with(
                            "Could not read captions: {reason}",
                            &[("reason", &err.to_string())],
                        ));
                    }
                },
            }
        }

        self.ui.captions_editor = state;
    }

    /// Open the Captions Editor for `(slide_id, object_id)` pre-filled from
    /// the clip's transcript word timings.
    ///
    /// The course is untouched until the author clicks Save in the editor,
    /// which runs one `object.set_captions` undo step as usual. When the
    /// clip has no transcript the editor opens with its existing captions.
    pub fn open_captions_editor_from_transcript(&mut self, slide_id: &str, object_id: &str) {
        self.open_captions_editor(slide_id, object_id);
        if !self.ui.captions_editor.open {
            return;
        }
        let media_src = self.ui.captions_editor.media_src.clone();
        if let Some(transcript) = self.transcript_for(&media_src) {
            fill_state_from_transcript(&mut self.ui.captions_editor, &transcript);
        }
    }
}

/// Replace `state.cues` with caption rows generated from transcript words
/// (84 characters / 6 s maximum per cue), ready to edit and Save.
pub(crate) fn fill_state_from_transcript(
    state: &mut CaptionsEditorState,
    transcript: &coursecraft_course::Transcript,
) {
    let groups = coursecraft_course::words_to_webvtt_cues(&transcript.words, 84, 6000);
    let cues = match coursecraft_media::transcript_cues(groups, 84, 6000) {
        Ok(cues) => cues,
        Err(error) => {
            state.error = Some(tl!(&error).to_owned());
            return;
        }
    };
    // The editor only accepts times up to MAX_CUE_MS (100 hours); a hostile
    // transcript can carry word times past it. Drop cues that start at or
    // past the limit and clamp ends to it, so the filled rows always save.
    let mut limited = false;
    state.cues = cues
        .into_iter()
        .filter_map(|cue| {
            if cue.start_ms >= MAX_CUE_MS {
                limited = true;
                return None;
            }
            let end_ms = cue.end_ms.min(MAX_CUE_MS);
            limited |= end_ms != cue.end_ms;
            if end_ms <= cue.start_ms {
                limited = true;
                return None;
            }
            Some(CaptionRow {
                start: format_cue_time(cue.start_ms),
                end: format_cue_time(end_ms),
                text: cue.text,
            })
        })
        .collect();
    state.note = limited.then(|| {
        tl!("Some transcript captions were shortened or left out at the 100-hour caption limit.")
            .to_owned()
    });
    state.error = None;
}

/// Close the Captions Editor window, stop preview playback, and release state.
pub fn close_captions_editor(editor: &mut Editor) {
    if let Some(mut player) = editor.ui.captions_editor.player.take() {
        player.stop_all();
    }
    editor.ui.captions_editor = CaptionsEditorState::default();
}

/// Escape closes the Captions Editor window before canvas shortcuts run.
pub fn consume_escape(editor: &mut Editor, ctx: &egui::Context) {
    if editor.ui.captions_editor.open
        && !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
    {
        close_captions_editor(editor);
    }
}

/// Start preview playback of the object's media inside the Captions Editor.
pub(crate) fn start_playback(editor: &mut Editor, now: f64) {
    let media_src = editor.ui.captions_editor.media_src.clone();
    let Some(bytes) = editor.media.get(&media_src).cloned() else {
        editor.ui.captions_editor.error =
            Some(tl!("Media file not found in the media library.").to_owned());
        return;
    };
    let state = &mut editor.ui.captions_editor;
    let kind = state.media_kind;
    // Preview follows the cuts: start at the first kept position (the
    // trim start, moved past a cut touching it), and `tick_playback`
    // seeks over each removed part as it is reached.
    let map = state.clip_map();
    let start_ms = map.effective_start_ms();
    if map.effective_end_ms().is_some_and(|end| start_ms >= end) {
        state.stop_playback();
        state.playhead_ms = start_ms;
        return;
    }
    let player = state
        .player
        .get_or_insert_with(coursecraft_playback::create_default_backend);
    player.stop_all();
    player.play(PREVIEW_OBJECT, &media_src, kind, bytes);
    state.playing = true;
    state.cut_skip_state = None;
    if start_ms > 0 {
        player.seek(PREVIEW_OBJECT, start_ms);
    }
    state.play_start_ms = start_ms;
    state.playhead_ms = start_ms;
    state.play_started_at = now;
    state.error = None;
}

/// Advance playback state and check for media end.
pub(crate) fn tick_playback(state: &mut CaptionsEditorState, now: f64) {
    if !state.playing {
        return;
    }
    let ended = state
        .player
        .as_mut()
        .is_some_and(|p| p.take_ended().iter().any(|id| id == PREVIEW_OBJECT));
    if ended {
        state.stop_playback();
        return;
    }
    let elapsed_secs = (now - state.play_started_at).max(0.0);
    let wall_ms = if elapsed_secs.is_finite() {
        (elapsed_secs * 1000.0).round() as u64
    } else {
        0
    };
    // A reported position is absolute file time; the wall-clock
    // fallback is relative to where playback started.
    let reported_pos = state
        .player
        .as_ref()
        .and_then(|p| p.position_ms(PREVIEW_OBJECT))
        .filter(|&ms| ms > 0);
    let pos_ms = reported_pos.unwrap_or_else(|| state.play_start_ms.saturating_add(wall_ms));
    state.playhead_ms = pos_ms;

    let map = state.clip_map();
    if let Some(end) = map.effective_end_ms()
        && state.playhead_ms >= end
    {
        state.playhead_ms = end;
        state.stop_playback();
        return;
    }

    // Follow the cuts: a playhead inside a removed part seeks to that
    // part's end, with a 250 ms resend guard so an async seek in flight
    // is not re-sent every frame.
    match map.removed_at(state.playhead_ms) {
        Some(cut) => {
            if let Some(end) = map.effective_end_ms()
                && cut.end_ms >= end
            {
                state.playhead_ms = end;
                state.stop_playback();
                return;
            }
            let resend = match state.cut_skip_state {
                Some((start_ms, sent_at)) if start_ms == cut.start_ms => {
                    pos_ms.saturating_sub(sent_at) >= 250
                }
                _ => true,
            };
            if resend {
                state.cut_skip_state = Some((cut.start_ms, pos_ms));
                if let Some(player) = state.player.as_mut() {
                    player.seek(PREVIEW_OBJECT, cut.end_ms);
                }
            }
            state.play_start_ms = cut.end_ms;
            state.play_started_at = now;
            state.playhead_ms = cut.end_ms;
        }
        None => {
            state.cut_skip_state = None;
        }
    }
}

/// Save the edited cues as a fresh `.vtt` asset via one `object.set_captions`
/// engine command (keeping any previous asset in `editor.media` so undo restores it).
pub fn save_captions_editor(editor: &mut Editor) -> bool {
    editor.ui.captions_editor.stop_playback();
    let slide_id = editor.ui.captions_editor.slide_id.clone();
    let object_id = editor.ui.captions_editor.object_id.clone();
    let media_src = editor.ui.captions_editor.media_src.clone();
    let existing_captions_src = editor.ui.captions_editor.existing_captions_src.clone();

    let cues = match editor.ui.captions_editor.build_cues() {
        Ok(cues) => cues,
        Err(msg) => {
            editor.ui.captions_editor.error = Some(msg);
            return false;
        }
    };

    if cues.is_empty() {
        if existing_captions_src.is_some()
            && editor
                .run(
                    "object.set_captions",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "captions": null,
                    }),
                )
                .is_none()
        {
            editor.ui.captions_editor.error = Some(
                editor
                    .ui
                    .last_error
                    .as_ref()
                    .map(|(m, _)| m.clone())
                    .unwrap_or_else(|| tl!("Could not clear captions.").to_owned()),
            );
            return false;
        }
        close_captions_editor(editor);
        if existing_captions_src.is_some() {
            editor.set_status(tl!("Captions removed"));
        }
        return true;
    }

    let vtt = to_webvtt(&cues);
    if vtt.len() > MAX_INPUT_BYTES {
        editor.ui.captions_editor.error =
            Some(tl!("Captions exceed the 2 MiB size limit.").to_owned());
        return false;
    }
    let base_stem = existing_captions_src
        .as_deref()
        .or((!media_src.is_empty()).then_some(media_src.as_str()))
        .and_then(|s| std::path::Path::new(s).file_stem()?.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("captions");
    let hint = format!("{base_stem}.vtt");
    let mut vtt_src = crate::sanitize_media_src(&hint, &editor.media);
    if existing_captions_src.as_deref() == Some(vtt_src.as_str()) {
        vtt_src = crate::sanitize_media_src(&format!("{base_stem}-edited.vtt"), &editor.media);
    }

    editor
        .media
        .push(vtt_src.clone(), Arc::from(vtt.into_bytes()));
    let result = editor.run(
        "object.set_captions",
        serde_json::json!({
            "slide": slide_id,
            "object": object_id,
            "captions": vtt_src,
        }),
    );
    if result.is_none() {
        editor.media.retain(|(name, _)| name != &vtt_src);
        let msg = editor
            .ui
            .last_error
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_else(|| tl!("Could not save captions.").to_owned());
        editor.ui.captions_editor.error = Some(msg);
        return false;
    }

    close_captions_editor(editor);
    editor.set_status(tl!("Captions saved"));
    true
}

fn record_status_error(editor: &mut Editor, msg: String) {
    editor.ui.last_error = Some((msg.clone(), editor.ui.current_time));
    editor.ui.error_history.push(msg);
}

/// Export the object's captions as WebVTT (`.vtt`) or SRT (`.srt`) via
/// `EditorRequest::SaveText`.
pub fn export_captions(editor: &mut Editor, slide_id: &str, object_id: &str, srt: bool) {
    let Some(CaptionsMediaInfo {
        src: media_src,
        captions: Some(cap_src),
        ..
    }) = media_info(editor, slide_id, object_id)
    else {
        record_status_error(editor, tl!("No captions attached to this clip.").to_owned());
        return;
    };
    let Some(bytes) = editor.media.get(&cap_src) else {
        record_status_error(
            editor,
            tl!("Caption file not found in the media library.").to_owned(),
        );
        return;
    };
    let cues = match parse_webvtt(bytes) {
        Ok(cues) => cues,
        Err(err) => {
            record_status_error(
                editor,
                crate::i18n::translate_with(
                    "Could not export captions: {reason}",
                    &[("reason", &err.to_string())],
                ),
            );
            return;
        }
    };

    let text = if srt { to_srt(&cues) } else { to_webvtt(&cues) };
    let stem = std::path::Path::new(&cap_src)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::path::Path::new(&media_src)
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("captions");
    let ext = if srt { "srt" } else { "vtt" };
    let file_name = format!("{stem}.{ext}");
    editor.request(EditorRequest::SaveText { text, file_name });
}

/// Remove closed captions from `object_id` on `slide_id` in one undo step.
pub fn delete_captions(editor: &mut Editor, slide_id: &str, object_id: &str) {
    if editor
        .run(
            "object.set_captions",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "captions": null,
            }),
        )
        .is_some()
    {
        editor.set_status(tl!("Captions removed"));
    }
}

/// Draw the Closed Captions editor modal window when open.
pub fn show_captions_editor_window(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.captions_editor.open {
        return;
    }

    let now = ctx.input(|i| i.time);
    tick_playback(&mut editor.ui.captions_editor, now);
    let has_media = editor.media_contains(&editor.ui.captions_editor.media_src);
    let media_src_for_transcript = editor.ui.captions_editor.media_src.clone();
    let has_transcript = editor.transcript_for(&media_src_for_transcript).is_some();

    let mut open = true;
    let mut cancel = false;
    let mut save = false;
    let mut start_play = false;
    let mut stop_play = false;
    let mut add_cue = false;
    let mut fill_from_transcript = false;
    let mut remove_idx = None;

    Dialog::new(
        tl!("Closed captions"),
        Id::unique(("captions_editor_dialog", 0_u64)),
    )
    .width(700.0)
    .open(&mut open)
    .show_with_footer(ctx, |dialog| {
        let p = palette(ctx);
        dialog.body(|ui| {
            let state = &mut editor.ui.captions_editor;

            ui.horizontal_wrapped(|ui| {
                if state.playing {
                    if ui.button(tl!("Stop")).clicked() {
                        stop_play = true;
                    }
                } else if ui
                    .add_enabled(has_media, egui::Button::new(tl!("Play")))
                    .on_disabled_hover_text(tl!("Media file not found in the media library."))
                    .clicked()
                {
                    start_play = true;
                }
                ui.label(RichText::new(format_cue_time(state.playhead_ms)).monospace());
                ui.separator();
                if ui
                    .add_enabled(
                        state.cues.len() < MAX_CUES,
                        egui::Button::new(tl!("Add cue")),
                    )
                    .on_disabled_hover_text(tl!("Maximum cue limit reached"))
                    .clicked()
                {
                    add_cue = true;
                }
                if has_transcript && ui.button(tl!("Fill from transcript")).clicked() {
                    fill_from_transcript = true;
                }
                ui.weak(crate::i18n::trn_count(
                    state.cues.len(),
                    "{n} cue",
                    "{n} cues",
                ));
            });

            ui.add_space(coursecraft_render::SPACE_SM);
            draw_cues_table(ui, state, &p, &mut remove_idx);
            ui.add_space(coursecraft_render::SPACE_SM);
            draw_live_preview(ui, state, &p);

            if let Some(note) = state.note.as_deref() {
                ui.add_space(coursecraft_render::SPACE_SM);
                ui.weak(note);
            }

            if let Some(error) = state.error.as_deref() {
                ui.add_space(coursecraft_render::SPACE_SM);
                ui.colored_label(p.danger, error);
            }
        });

        dialog.footer(|ui| {
            ui.horizontal(|ui| {
                if crate::primary_button(ui, tl!("Save")).clicked() {
                    save = true;
                }
                if ui.button(tl!("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
    });

    if fill_from_transcript {
        let media_src = editor.ui.captions_editor.media_src.clone();
        if let Some(transcript) = editor.transcript_for(&media_src) {
            fill_state_from_transcript(&mut editor.ui.captions_editor, &transcript);
        }
    }
    if add_cue {
        editor.ui.captions_editor.add_cue();
    }
    if let Some(idx) = remove_idx {
        editor.ui.captions_editor.remove_cue(idx);
    }
    if start_play {
        start_playback(editor, now);
    }
    if stop_play {
        editor.ui.captions_editor.stop_playback();
    }

    if save {
        let _ = save_captions_editor(editor);
    } else if !open || cancel {
        close_captions_editor(editor);
    }

    if editor.ui.captions_editor.open && editor.ui.captions_editor.playing {
        ctx.request_repaint();
    }
}

fn draw_cues_table(
    ui: &mut Ui,
    state: &mut CaptionsEditorState,
    p: &coursecraft_render::Palette,
    remove_idx: &mut Option<usize>,
) {
    if state.cues.is_empty() {
        ui.weak(tl!("No captions yet. Click Add cue to create one."));
        return;
    }

    let playhead_ms = state.playhead_ms;
    let playing = state.playing;

    ui.horizontal(|ui| {
        ui.add_sized(
            [92.0, 18.0],
            egui::Label::new(RichText::new(tl!("Start")).strong()),
        );
        ui.add_sized(
            [92.0, 18.0],
            egui::Label::new(RichText::new(tl!("End")).strong()),
        );
        ui.label(RichText::new(tl!("Caption text")).strong());
    });
    ui.separator();

    let clip_map = state.clip_map();
    ScrollArea::vertical()
        .id_salt("captions_editor_cues_scroll")
        .max_height(280.0)
        .show(ui, |ui| {
            for (idx, row) in state.cues.iter_mut().enumerate() {
                let removed = caption_row_removed(&clip_map, row);
                let parsed_start = parse_cue_time(&row.start);
                let parsed_end = parse_cue_time(&row.end);
                let active = playing
                    && parsed_start
                        .zip(parsed_end)
                        .is_some_and(|(s, e)| s <= playhead_ms && playhead_ms < e);
                let fill = if active {
                    p.accent.gamma_multiply(0.16)
                } else {
                    Color32::TRANSPARENT
                };
                egui::Frame::new()
                    .fill(fill)
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(4.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            crate::widgets::text_field(
                                ui,
                                TextEdit::singleline(&mut row.start)
                                    .align(egui::Align2::LEFT_CENTER)
                                    .desired_width(84.0)
                                    .id_salt(("caption_cue_start", idx)),
                            );
                            crate::widgets::text_field(
                                ui,
                                TextEdit::singleline(&mut row.end)
                                    .align(egui::Align2::LEFT_CENTER)
                                    .desired_width(84.0)
                                    .id_salt(("caption_cue_end", idx)),
                            );
                            let removed_badge_w = if removed {
                                ui.painter()
                                    .layout_no_wrap(
                                        tl!("Removed part").to_owned(),
                                        egui::TextStyle::Body.resolve(ui.style()),
                                        p.text_secondary,
                                    )
                                    .size()
                                    .x
                                    + ui.spacing().item_spacing.x
                                    + 4.0
                            } else {
                                0.0
                            };
                            let remove_btn_w = ui
                                .painter()
                                .layout_no_wrap(
                                    tl!("Remove").to_owned(),
                                    egui::TextStyle::Button.resolve(ui.style()),
                                    p.text,
                                )
                                .size()
                                .x
                                + ui.spacing().button_padding.x * 2.0
                                + ui.spacing().item_spacing.x
                                + 8.0;
                            let reserved_w = remove_btn_w.max(78.0) + removed_badge_w;
                            let text_w = (ui.available_width() - reserved_w).max(120.0);
                            crate::widgets::text_field(
                                ui,
                                TextEdit::multiline(&mut row.text)
                                    .desired_rows(2)
                                    .desired_width(text_w)
                                    .id_salt(("caption_cue_text", idx)),
                            );
                            if removed {
                                ui.label(
                                    RichText::new(tl!("Removed part")).color(p.text_secondary),
                                );
                            }
                            if ui.button(tl!("Remove")).clicked() {
                                *remove_idx = Some(idx);
                            }
                        });
                    });
            }
        });
}

fn draw_live_preview(ui: &mut Ui, state: &CaptionsEditorState, p: &coursecraft_render::Palette) {
    let active_text = state.active_caption_text();
    egui::Frame::new()
        .fill(p.input)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if let Some(text) = active_text {
                ui.label(text);
            } else if state.playing {
                ui.weak(tl!("(No caption at playhead)"));
            } else {
                ui.weak(tl!("Click Play to preview captions alongside the media."));
            }
        });
}
