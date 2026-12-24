//! Desktop and CLI transcoder: video too, and every result cached on disk.
//!
//! A result is keyed by the SHA-256 of the source bytes, the settings that shape it and the
//! picture size limit, so a second publish of an unchanged course re-encodes nothing. Results
//! that would not be smaller are cached too (as an empty `.none` file), so they are not retried.
//! Cache files are written to a temporary name and renamed into place.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use coursecraft_codecs::{AudioCodec, Channels, Encoded, OutputQuality, VideoCodec, VideoQuality};
use coursecraft_video::transcode::{TranscodeOptions, TranscodeQuality, VideoTarget};
use sha2::{Digest, Sha256};

use crate::PublishError;
use crate::transcode::{
    DefaultTranscoder, Kind, MediaTranscoder, TranscodeJob, cut_error, kind_of, max_side_px,
    quality_for_cuts,
};

/// Bumped when encoder output for the same settings changes, so old results are not reused.
const CACHE_VERSION: u32 = 1;
/// Version of the sound and video encodes, raised when they change for the
/// same input: 2 turns rotated video upright and keeps the silence before
/// late-starting sound, so results written before that are encoded again.
const MEDIA_CACHE_VERSION: u32 = 2;
/// Version of the encoding that removes cut parts from a clip; part of
/// the cache key for a job with cuts, so improved cut encodes are not
/// served from results written before them.
const CUTS_CACHE_VERSION: u32 = 1;

/// Extensions a cached result can have; `none` marks "ship the original".
const CACHED_EXTENSIONS: [&str; 9] = [
    "jpg", "png", "webp", "m4a", "mp3", "opus", "mp4", "webm", "none",
];

/// The user cache folder for transcoded media: `<cache>/coursecraft/transcode`, where `<cache>`
/// is `$XDG_CACHE_HOME` or `~/.cache` on Linux, `~/Library/Caches` on macOS and
/// `%LOCALAPPDATA%` on Windows. `None` when none of these is known.
#[must_use]
pub fn default_cache_dir() -> Option<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(target_os = "windows") {
        env("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library").join("Caches"))
    } else {
        env("XDG_CACHE_HOME").or_else(|| env("HOME").map(|h| h.join(".cache")))
    }?;
    Some(base.join("coursecraft").join("transcode"))
}

/// A [`MediaTranscoder`] that also re-encodes video and caches every result in `cache_dir`.
#[derive(Debug)]
pub struct CachedTranscoder {
    cache_dir: PathBuf,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl CachedTranscoder {
    /// A transcoder caching under `cache_dir` (created when first written).
    #[must_use]
    pub fn new(cache_dir: impl Into<PathBuf>) -> Self {
        Self {
            cache_dir: cache_dir.into(),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    /// The cache folder.
    #[must_use]
    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    /// Results served from the cache so far.
    #[must_use]
    pub fn hits(&self) -> u64 {
        self.hits.load(Ordering::Relaxed)
    }

    /// Results encoded so far.
    #[must_use]
    pub fn misses(&self) -> u64 {
        self.misses.load(Ordering::Relaxed)
    }

    fn key(&self, job: &TranscodeJob<'_>, kind: Kind) -> String {
        let adjusted;
        let q = if job.has_cuts() {
            adjusted = quality_for_cuts(kind, job.quality);
            &adjusted
        } else {
            job.quality
        };
        let mut settings = match kind {
            Kind::Picture => serde_json::json!({
                "pictures": q.pictures,
                "max_side": max_side_px(q.pictures.max_side, job.slide_long_side),
            }),
            Kind::Audio => serde_json::json!({ "audio": q.audio }),
            Kind::Video => serde_json::json!({ "video": q.video, "audio": q.audio }),
        };
        if job.has_cuts()
            && let serde_json::Value::Object(map) = &mut settings
        {
            let kept: Vec<serde_json::Value> = job
                .kept_parts
                .iter()
                .map(|&(start_ms, end_ms)| serde_json::json!([start_ms, end_ms]))
                .collect();
            map.insert(
                "cuts_version".to_owned(),
                serde_json::json!(CUTS_CACHE_VERSION),
            );
            map.insert("kept_parts".to_owned(), serde_json::Value::Array(kept));
        }
        if kind != Kind::Picture
            && let serde_json::Value::Object(map) = &mut settings
        {
            map.insert(
                "media_version".to_owned(),
                serde_json::json!(MEDIA_CACHE_VERSION),
            );
        }
        let mut hash = Sha256::new();
        hash.update(job.bytes);
        hash.update([0u8]);
        hash.update(format!("v{CACHE_VERSION}:{kind:?}:{settings}").as_bytes());
        hash.finalize()
            .iter()
            .fold(String::with_capacity(64), |mut s, b| {
                s.push_str(&format!("{b:02x}"));
                s
            })
    }

    fn lookup(&self, key: &str) -> Option<Option<Encoded>> {
        for ext in CACHED_EXTENSIONS {
            let path = self.cache_dir.join(format!("{key}.{ext}"));
            if !path.is_file() {
                continue;
            }
            if ext == "none" {
                return Some(None);
            }
            let bytes = std::fs::read(&path).ok()?;
            return Some(Some(Encoded { bytes, ext }));
        }
        None
    }

    /// Remove every cached file for `key`, damaged ones included, so the
    /// new encode that replaces them is the only entry left.
    fn discard(&self, key: &str) {
        for ext in CACHED_EXTENSIONS {
            let _ = std::fs::remove_file(self.cache_dir.join(format!("{key}.{ext}")));
        }
    }

    fn store(&self, key: &str, result: Option<&Encoded>) {
        let ext = result.map_or("none", |e| e.ext);
        let bytes: &[u8] = result.map_or(&[], |e| e.bytes.as_slice());
        if let Err(e) = write_atomic(&self.cache_dir.join(format!("{key}.{ext}")), bytes) {
            log::warn!("transcode cache: {e}");
        }
    }
}

impl MediaTranscoder for CachedTranscoder {
    fn cache_hits(&self) -> u64 {
        self.hits.load(Ordering::Relaxed)
    }

    fn transcode(&self, job: &TranscodeJob<'_>) -> Result<Option<Encoded>, PublishError> {
        if (job.cancel)() {
            return Err(PublishError::Cancelled);
        }
        let has_cuts = job.has_cuts();
        let Some(kind) = kind_of(job.role) else {
            return if has_cuts {
                Err(cut_error(
                    job,
                    "this publisher cannot encode this kind of media",
                ))
            } else {
                Ok(None)
            };
        };
        if kind == Kind::Video && job.quality.video.codec == VideoCodec::Original && !has_cuts {
            return Ok(None);
        }
        let key = self.key(job, kind);
        if let Some(hit) = self.lookup(&key) {
            // A cached result is used only when it is whole: it opens,
            // has the expected tracks and its length matches the clip.
            // A damaged entry (an empty or truncated write, garbage
            // bytes) is discarded and replaced by a new encode, never
            // served unchecked.
            let whole = hit.as_ref().is_none_or(|e| encoded_whole(job, kind, e));
            if !whole {
                log::warn!(
                    "transcode cache: discarding a damaged entry for {}",
                    job.src
                );
                self.discard(&key);
            } else if !(has_cuts && hit.is_none()) {
                self.hits.fetch_add(1, Ordering::Relaxed);
                // No progress call: nothing was encoded, and publishing
                // says the clip was reused instead.
                return Ok(if has_cuts {
                    hit
                } else {
                    hit.filter(|e| e.bytes.len() < job.bytes.len())
                });
            }
        }
        self.misses.fetch_add(1, Ordering::Relaxed);
        let result = match kind {
            Kind::Video => self.transcode_video(job, &key)?,
            Kind::Picture | Kind::Audio => DefaultTranscoder.transcode(job)?,
        };
        if has_cuts && result.is_none() {
            return Err(cut_error(job, "the encoder produced no file"));
        }
        let result = if has_cuts {
            result
        } else {
            result.filter(|e| e.bytes.len() < job.bytes.len())
        };
        // A clip with cuts is never cached as "ship the original".
        if !has_cuts || result.is_some() {
            self.store(&key, result.as_ref());
        }
        Ok(result)
    }
}

impl CachedTranscoder {
    fn transcode_video(
        &self,
        job: &TranscodeJob<'_>,
        key: &str,
    ) -> Result<Option<Encoded>, PublishError> {
        let has_cuts = job.has_cuts();
        let adjusted;
        let quality = if has_cuts {
            adjusted = quality_for_cuts(Kind::Video, job.quality);
            &adjusted
        } else {
            job.quality
        };
        let Some(opts) = video_options(quality, job) else {
            return if has_cuts {
                Err(cut_error(job, "the encoder produced no file"))
            } else {
                Ok(None)
            };
        };
        // The decoder reads a file: write the source next to the cache.
        let ext = crate::transcode::extension(job.src).unwrap_or_else(|| "mp4".to_owned());
        let write_source = |dir: &Path| -> std::io::Result<PathBuf> {
            let path = dir.join(format!(
                "{key}.src-{}-{}.{ext}",
                std::process::id(),
                next_tmp()
            ));
            std::fs::create_dir_all(dir)?;
            std::fs::write(&path, job.bytes.as_ref())?;
            Ok(path)
        };
        let input = match write_source(&self.cache_dir) {
            Ok(path) => Ok(path),
            Err(e) if has_cuts => {
                // A cache folder that cannot be written must not make a
                // clip with cuts fail when a temporary folder works.
                log::warn!("transcode cache: {e}");
                write_source(&std::env::temp_dir()).map_err(|e| {
                    cut_error(
                        job,
                        format!("the clip could not be prepared for encoding: {e}"),
                    )
                })
            }
            Err(e) => {
                log::warn!("transcode cache: {e}");
                return Ok(None);
            }
        }?;
        let result =
            coursecraft_video::transcode::transcode(&input, &opts, job.progress, job.cancel);
        let _ = std::fs::remove_file(&input);
        match result {
            Ok(Some(t)) => Ok(Some(Encoded {
                bytes: t.bytes,
                ext: t.ext,
            })),
            Ok(None) => {
                if has_cuts {
                    Err(cut_error(job, "the encoder produced no file"))
                } else {
                    Ok(None)
                }
            }
            Err(e) if e.is_cancelled() => Err(PublishError::Cancelled),
            Err(e) => {
                if has_cuts {
                    Err(cut_error(job, e.to_string()))
                } else {
                    log::warn!("video {} ships as it is: {e}", job.src);
                    Ok(None)
                }
            }
        }
    }
}

/// Whether a cached result is whole enough to ship: non-empty, it opens
/// as its kind of media, it carries the expected tracks, and (for sound
/// and video) its length matches the clip it was encoded from within a
/// small tolerance for encoder rounding and priming. Headers and track
/// tables are read only; nothing is decoded.
fn encoded_whole(job: &TranscodeJob<'_>, kind: Kind, hit: &Encoded) -> bool {
    if hit.bytes.is_empty() {
        return false;
    }
    match kind {
        Kind::Picture => {
            matches!(hit.ext, "jpg" | "png" | "webp")
                && craft_image_codecs::probe_size(&hit.bytes).is_ok_and(|(w, h)| w > 0 && h > 0)
        }
        Kind::Audio => matches!(hit.ext, "m4a" | "mp3" | "opus") && audio_whole(job, hit),
        Kind::Video => video_whole(job, hit),
    }
}

/// The resolved quality a job encodes at (the cut quality for a clip with
/// removed parts, the job's own otherwise).
fn resolved_quality<'a>(
    job: &'a TranscodeJob<'a>,
    kind: Kind,
    adjusted: &'a mut OutputQuality,
) -> &'a OutputQuality {
    if job.has_cuts() {
        *adjusted = quality_for_cuts(kind, job.quality);
        adjusted
    } else {
        job.quality
    }
}

fn audio_whole(job: &TranscodeJob<'_>, hit: &Encoded) -> bool {
    let Ok(info) = craft_audio::probe(&hit.bytes, Some(hit.ext)) else {
        return false;
    };
    if info.sample_rate == 0 || info.channels == 0 || info.frames == 0 {
        return false;
    }
    let mut adjusted = *job.quality;
    let q = resolved_quality(job, Kind::Audio, &mut adjusted);
    let expected_ext = match q.audio.codec {
        AudioCodec::Aac => "m4a",
        AudioCodec::Mp3 => "mp3",
        AudioCodec::Opus => "opus",
        AudioCodec::Original => "",
    };
    if !expected_ext.is_empty() && hit.ext != expected_ext {
        return false;
    }
    if hit.ext == "m4a" {
        use craft_audio::craft_media::isobmff;
        let Ok(file) = isobmff::open(&hit.bytes) else {
            return false;
        };
        let has_audio = file
            .tracks
            .iter()
            .any(|t| t.kind == isobmff::TrackKind::Audio && !t.samples.is_empty());
        if !has_audio || !isobmff_samples_fit(&file, hit.bytes.len() as u64) {
            return false;
        }
    }
    if q.audio.channels == Channels::Mono && info.channels != 1 {
        return false;
    }
    if let Some(expected_ms) = expected_clip_ms(job, Kind::Audio) {
        let actual_ms = u128::from(info.frames).saturating_mul(1000) / u128::from(info.sample_rate);
        let actual_ms = u64::try_from(actual_ms).unwrap_or(u64::MAX);
        if !duration_matches(actual_ms, expected_ms) {
            return false;
        }
    }
    true
}

fn video_whole(job: &TranscodeJob<'_>, hit: &Encoded) -> bool {
    let mut adjusted = *job.quality;
    let q = resolved_quality(job, Kind::Video, &mut adjusted);
    let expected_ext = match q.video.codec {
        VideoCodec::Vp9 => "webm",
        VideoCodec::H264 | VideoCodec::Av1 | VideoCodec::Original => "mp4",
    };
    if hit.ext != expected_ext {
        return false;
    }
    let Some((has_video, has_audio, duration_ms)) = container_tracks(&hit.bytes) else {
        return false;
    };
    if !has_video {
        return false;
    }
    // A clip that carries sound must still carry it after encoding.
    let source_has_audio = container_tracks(job.bytes).is_some_and(|(_, audio, _)| audio);
    if source_has_audio && !has_audio {
        return false;
    }
    if let (Some(actual_ms), Some(expected_ms)) = (duration_ms, expected_clip_ms(job, Kind::Video))
        && !duration_matches(actual_ms, expected_ms)
    {
        return false;
    }
    true
}

/// Whether two lengths agree within encoder rounding: half a second plus
/// one percent of the clip.
fn duration_matches(actual_ms: u64, expected_ms: u64) -> bool {
    actual_ms.abs_diff(expected_ms) <= 500 + expected_ms / 100
}

/// The length in milliseconds of the clip this job encodes: the kept
/// parts' total for a clip with removed parts, the source file's length
/// otherwise. `None` when neither can be measured from headers.
fn expected_clip_ms(job: &TranscodeJob<'_>, kind: Kind) -> Option<u64> {
    let source_ms = source_duration_ms(job, kind);
    if !job.has_cuts() {
        return source_ms;
    }
    let mut total: u64 = 0;
    for &(start_ms, end_ms) in job.kept_parts {
        let end_ms = match end_ms {
            Some(end) => end,
            None => source_ms?,
        };
        total = total.saturating_add(end_ms.saturating_sub(start_ms));
    }
    Some(total)
}

fn source_duration_ms(job: &TranscodeJob<'_>, kind: Kind) -> Option<u64> {
    match kind {
        Kind::Audio => coursecraft_codecs::header_duration_ms(
            job.bytes,
            crate::transcode::extension(job.src).as_deref(),
        )
        .ok()
        .flatten()
        .or_else(|| {
            let info =
                craft_audio::probe(job.bytes, crate::transcode::extension(job.src).as_deref())
                    .ok()?;
            (info.sample_rate > 0 && info.frames > 0).then(|| {
                u64::try_from(u128::from(info.frames) * 1000 / u128::from(info.sample_rate))
                    .unwrap_or(u64::MAX)
            })
        }),
        Kind::Video => container_tracks(job.bytes)
            .and_then(|(_, _, ms)| ms)
            .or_else(|| {
                let secs = crate::transcode::video_probe(job.bytes).0?;
                (secs.is_finite() && secs > 0.0 && secs * 1000.0 < u64::MAX as f64)
                    .then_some((secs * 1000.0).round() as u64)
            }),
        Kind::Picture => None,
    }
}

/// Whether every sample in every video and audio track of an ISOBMFF file
/// lies within `len` bytes. Faststart MP4/M4A files place `moov` at the
/// front, so a file truncated inside `mdat` still parses `moov` cleanly
/// unless sample byte ranges are checked against the buffer length.
fn isobmff_samples_fit(file: &craft_audio::craft_media::isobmff::Mp4File, len: u64) -> bool {
    use craft_audio::craft_media::isobmff::TrackKind;
    file.tracks.iter().all(|t| {
        !matches!(t.kind, TrackKind::Video | TrackKind::Audio)
            || t.samples.iter().all(|s| {
                s.offset
                    .checked_add(u64::from(s.size))
                    .is_some_and(|end| end <= len)
            })
    })
}

/// Whether `bytes` open as a video container whose sample tables fit inside
/// `bytes`, which tracks carry samples, and the length its headers declare.
/// MP4/MOV and Matroska headers/indices only (never decodes payloads).
fn container_tracks(bytes: &[u8]) -> Option<(bool, bool, Option<u64>)> {
    use craft_audio::craft_media::{isobmff, matroska};
    let len = bytes.len() as u64;
    if let Ok(file) = isobmff::open(bytes) {
        if !isobmff_samples_fit(&file, len) {
            return None;
        }
        let has_video = file
            .track_of_kind(isobmff::TrackKind::Video)
            .is_some_and(|ti| {
                file.tracks.get(ti).is_some_and(|t| {
                    !t.samples.is_empty()
                        && ((t.width > 0 && t.height > 0)
                            || t.entries.first().is_some_and(|e| {
                                e.video
                                    .as_ref()
                                    .is_some_and(|v| v.width > 0 && v.height > 0)
                            }))
                })
            });
        let has_audio = file
            .tracks
            .iter()
            .any(|t| t.kind == isobmff::TrackKind::Audio && !t.samples.is_empty());
        let duration_ms = (file.timescale > 0).then(|| {
            u64::try_from(u128::from(file.duration) * 1000 / u128::from(file.timescale))
                .unwrap_or(u64::MAX)
        });
        return Some((has_video, has_audio, duration_ms));
    }
    if let Ok(file) = matroska::open(bytes) {
        if !file.indexed {
            return None;
        }
        let mut max_sample_end_ms: Option<u64> = None;
        for t in &file.tracks {
            if !matches!(
                t.kind,
                matroska::TrackKind::Video | matroska::TrackKind::Audio
            ) {
                continue;
            }
            let (tb_num, tb_den) = t.timebase;
            let default_dur_ms = t.default_duration_ns.unwrap_or(0) / 1_000_000;
            for s in &t.samples {
                if !s
                    .offset
                    .checked_add(u64::from(s.size))
                    .is_some_and(|end| end <= len)
                {
                    return None;
                }
                if let Some((add_off, add_size)) = s.addition
                    && !add_off
                        .checked_add(u64::from(add_size))
                        .is_some_and(|end| end <= len)
                {
                    return None;
                }
                if tb_den > 0 {
                    let pts_ticks = u64::try_from(s.pts).unwrap_or(0);
                    let end_ticks = pts_ticks.saturating_add(s.duration);
                    let mut end_ms = u64::try_from(
                        u128::from(end_ticks)
                            .saturating_mul(u128::from(tb_num))
                            .saturating_mul(1000)
                            / u128::from(tb_den),
                    )
                    .unwrap_or(u64::MAX);
                    if s.duration == 0 {
                        end_ms = end_ms.saturating_add(default_dur_ms);
                    }
                    max_sample_end_ms =
                        Some(max_sample_end_ms.map_or(end_ms, |prev| prev.max(end_ms)));
                }
            }
        }
        let duration_ms = file
            .duration_ns()
            .map(|ns| u64::try_from(u128::from(ns) / 1_000_000).unwrap_or(u64::MAX));
        if let Some(declared_ms) = duration_ms {
            let indexed_end_ms = max_sample_end_ms?;
            if !duration_matches(indexed_end_ms, declared_ms) {
                return None;
            }
        }
        let has_video = file.tracks.iter().any(|t| {
            t.kind == matroska::TrackKind::Video
                && !t.samples.is_empty()
                && t.video
                    .as_ref()
                    .is_none_or(|v| v.pixel_width > 0 && v.pixel_height > 0)
        });
        let has_audio = file
            .tracks
            .iter()
            .any(|t| t.kind == matroska::TrackKind::Audio && !t.samples.is_empty());
        return Some((has_video, has_audio, duration_ms));
    }
    None
}

/// The highest AAC bitrate (bits per second) an encoder accepts for a
/// mono or stereo track at `sample_rate`: AAC-LC allows 6144 bits per
/// channel per 1024-sample frame, which is 6 bits per sample per
/// channel. Rates outside the encoder's 8000..=48000 range are encoded
/// at 48000. A preset bitrate above this ceiling (160 kbps for a
/// 22050 Hz mono track, say) is refused by the encoder, so publish
/// clamps down to the ceiling instead.
pub(crate) fn aac_bitrate_ceiling(sample_rate: u32, channels: u32) -> u32 {
    let rate = if (8000..=48_000).contains(&sample_rate) {
        sample_rate
    } else {
        48_000
    };
    let ceiling = u64::from(rate)
        .saturating_mul(6)
        .saturating_mul(u64::from(channels.max(1)));
    u32::try_from(ceiling).unwrap_or(u32::MAX)
}

/// The video transcode options for `q`; `None` keeps videos as they are.
pub(crate) fn video_options(q: &OutputQuality, job: &TranscodeJob<'_>) -> Option<TranscodeOptions> {
    let target = match q.video.codec {
        VideoCodec::Original => return None,
        VideoCodec::H264 => VideoTarget::H264Mp4,
        VideoCodec::Vp9 => VideoTarget::Vp9Webm,
        VideoCodec::Av1 => VideoTarget::Av1Mp4,
    };
    let quality = match q.video.quality {
        VideoQuality::Low => TranscodeQuality::Low,
        VideoQuality::Medium => TranscodeQuality::Medium,
        VideoQuality::High => TranscodeQuality::High,
    };
    let audio_mono = q.audio.channels == Channels::Mono;
    let mut audio_bitrate_bps = q.audio.bitrate_kbps.clamp(6, 512).saturating_mul(1000);
    // AAC (the MP4 targets) refuses a bitrate above what its frame
    // limit allows for the track's rate and channel count, which a
    // low-rate mono clip hits at preset bitrates: clamp to what the
    // encoder accepts, from the file's own audio track.
    if target != VideoTarget::Vp9Webm
        && let Ok(info) =
            craft_audio::probe(job.bytes, crate::transcode::extension(job.src).as_deref())
        && info.sample_rate > 0
        && info.channels > 0
    {
        let channels: u32 = if audio_mono || info.channels == 1 {
            1
        } else {
            2
        };
        audio_bitrate_bps = audio_bitrate_bps.min(aac_bitrate_ceiling(info.sample_rate, channels));
    }
    Some(TranscodeOptions {
        target,
        quality,
        max_height: q.video.max_height,
        audio_bitrate_bps,
        audio_mono,
        kept_parts: job.kept_parts.to_vec(),
    })
}

fn next_tmp() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

/// Write `bytes` to a sibling temporary file and rename it to `path`.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = tmp_sibling(path);
    let result = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// A unique temporary name next to `path`.
pub(crate) fn tmp_sibling(path: &Path) -> PathBuf {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let suffix = format!(".tmp-{}-{}", std::process::id(), next_tmp());
    // Trim the copied name so the temporary name fits the file system's
    // 255-byte limit even for a destination name at that limit.
    let budget = 255usize.saturating_sub(suffix.len() + 1);
    let mut end = budget.min(name.len());
    while end > 0 && !name.is_char_boundary(end) {
        end -= 1;
    }
    path.with_file_name(format!(".{}{suffix}", &name[..end]))
}
