//! Helpers for rendering destructive audio and video edits and naming the
//! resulting media assets without overwriting the originals.

use coursecraft_codecs::edit::{AudioEditOp, edit_audio_bytes};
use coursecraft_course::{MediaEdit, validate_media_edits};

use crate::{EngineError, Result};

/// Render `edits` against encoded audio `bytes`, returning the re-encoded AAC
/// asset (`m4a`).
///
/// # Errors
/// Returns [`EngineError::Invalid`] if `edits` fail validation, `bytes` fail to
/// decode, or the edited clip is empty or exceeds codec limits.
pub fn render_audio_edits(
    bytes: &[u8],
    ext_hint: Option<&str>,
    edits: &[MediaEdit],
) -> Result<coursecraft_codecs::Encoded> {
    validate_media_edits(edits, None, false).map_err(EngineError::Invalid)?;
    let ops: Vec<AudioEditOp> = edits
        .iter()
        .map(to_audio_edit_op)
        .collect::<Result<Vec<_>>>()?;
    edit_audio_bytes(bytes, ext_hint, &ops)
        .map_err(|e| EngineError::Invalid(format!("Could not edit audio: {e}")))
}

fn to_audio_edit_op(edit: &MediaEdit) -> Result<AudioEditOp> {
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
        MediaEdit::Crop { .. } => Err(EngineError::Invalid(
            "crop is only valid for video".to_owned(),
        )),
    }
}

/// Render `edits` against encoded video `bytes`, returning encoded MP4 bytes.
///
/// Writes `bytes` to a unique temporary file in [`std::env::temp_dir`] that is
/// always removed on return, error, or cancellation.
///
/// # Errors
/// Returns [`EngineError::Invalid`] if `edits` fail validation, temporary file
/// creation fails, the operation is cancelled (preserving `"cancelled"`), or
/// decoding/encoding fails.
#[cfg(not(target_arch = "wasm32"))]
pub fn render_video_edits(
    bytes: &[u8],
    ext_hint: Option<&str>,
    edits: &[MediaEdit],
    progress: &dyn Fn(f32),
    cancel: &dyn Fn() -> bool,
) -> Result<Vec<u8>> {
    use std::io::Write as _;

    validate_media_edits(edits, None, true).map_err(EngineError::Invalid)?;
    let ops: Vec<coursecraft_video::edit::VideoEditOp> = edits
        .iter()
        .map(to_video_edit_op)
        .collect::<Result<Vec<_>>>()?;

    let ext = sanitize_ext_hint(ext_hint);
    let (guard, mut file) = create_temp_input(&ext)?;
    if let Err(e) = file.write_all(bytes).and_then(|()| file.flush()) {
        return Err(EngineError::Invalid(format!(
            "Could not prepare video for editing: {e}"
        )));
    }
    drop(file);

    coursecraft_video::edit::apply_video_edits(&guard.0, &ops, progress, cancel).map_err(|e| {
        if e.is_cancelled() {
            EngineError::Invalid("cancelled".to_owned())
        } else {
            EngineError::Invalid(format!("Could not edit video: {e}"))
        }
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn to_video_edit_op(edit: &MediaEdit) -> Result<coursecraft_video::edit::VideoEditOp> {
    use coursecraft_video::edit::{VideoCrop, VideoEditOp};

    match *edit {
        MediaEdit::KeepRange { start_ms, end_ms } => {
            Ok(VideoEditOp::KeepRange { start_ms, end_ms })
        }
        MediaEdit::CutRange { start_ms, end_ms } => Ok(VideoEditOp::CutRange { start_ms, end_ms }),
        MediaEdit::FadeIn { start_ms, end_ms } => Ok(VideoEditOp::FadeIn { start_ms, end_ms }),
        MediaEdit::FadeOut { start_ms, end_ms } => Ok(VideoEditOp::FadeOut { start_ms, end_ms }),
        MediaEdit::Volume {
            start_ms,
            end_ms,
            gain,
        } => Ok(VideoEditOp::Volume {
            start_ms,
            end_ms,
            gain,
        }),
        MediaEdit::Crop { rect } => Ok(VideoEditOp::Crop(VideoCrop {
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: rect.h,
        })),
        MediaEdit::InsertSilence { .. } => Err(EngineError::Invalid(
            "insert_silence is only valid for audio".to_owned(),
        )),
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct TempInputGuard(std::path::PathBuf);

#[cfg(not(target_arch = "wasm32"))]
impl Drop for TempInputGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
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
fn create_temp_input(ext: &str) -> Result<(TempInputGuard, std::fs::File)> {
    use std::fs::OpenOptions;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());

    for _ in 0..16 {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("coursecraft-media-edit-{pid}-{nanos}-{seq}.{ext}"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((TempInputGuard(path), file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(EngineError::Invalid(format!(
                    "Could not create temporary video file: {e}"
                )));
            }
        }
    }

    Err(EngineError::Invalid(
        "Could not allocate unique temporary video file".to_owned(),
    ))
}

/// Produce a fresh unique media key beside `old_src` (for example
/// `clip-edit-1.m4a` or `audio/clip-edit-2.mp4`) without overwriting `old_src`,
/// so the original asset remains available for undo.
#[must_use]
pub fn edited_asset_name(
    old_src: &str,
    new_ext: &str,
    mut exists: impl FnMut(&str) -> bool,
) -> String {
    let (dir, file) = match old_src.rsplit_once('/') {
        Some((d, f)) if !d.is_empty() => (format!("{d}/"), f),
        Some((_, f)) => (String::new(), f),
        None => (String::new(), old_src),
    };
    let stem = match file.rsplit_once('.') {
        Some((s, _)) if !s.is_empty() => s,
        _ => file,
    };
    let base = strip_edit_suffix(stem);
    let base = if base.is_empty() { "media" } else { base };
    let ext = new_ext.trim().trim_start_matches('.');

    for n in 1_u64.. {
        let candidate = if ext.is_empty() {
            format!("{dir}{base}-edit-{n}")
        } else {
            format!("{dir}{base}-edit-{n}.{ext}")
        };
        if candidate != old_src && !exists(&candidate) {
            return candidate;
        }
    }

    if ext.is_empty() {
        format!("{dir}{base}-edit")
    } else {
        format!("{dir}{base}-edit.{ext}")
    }
}

fn strip_edit_suffix(stem: &str) -> &str {
    if let Some((prefix, tail)) = stem.rsplit_once("-edit-")
        && !prefix.is_empty()
        && !tail.is_empty()
        && tail.bytes().all(|b| b.is_ascii_digit())
    {
        return prefix;
    }
    stem
}
