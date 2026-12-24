//! Desktop and CLI transcoder: video too, and every result cached on disk.
//!
//! A result is keyed by the SHA-256 of the source bytes, the settings that shape it and the
//! picture size limit, so a second publish of an unchanged course re-encodes nothing. Results
//! that would not be smaller are cached too (as an empty `.none` file), so they are not retried.
//! Cache files are written to a temporary name and renamed into place.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use coursecraft_codecs::{Channels, Encoded, OutputQuality, VideoCodec, VideoQuality};
use coursecraft_video::transcode::{TranscodeOptions, TranscodeQuality, VideoTarget};
use sha2::{Digest, Sha256};

use crate::PublishError;
use crate::transcode::{
    DefaultTranscoder, Kind, MediaTranscoder, TranscodeJob, cut_error, kind_of, max_side_px,
    quality_for_cuts,
};

/// Bumped when encoder output for the same settings changes, so old results are not reused.
const CACHE_VERSION: u32 = 1;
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

    fn store(&self, key: &str, result: Option<&Encoded>) {
        let ext = result.map_or("none", |e| e.ext);
        let bytes: &[u8] = result.map_or(&[], |e| e.bytes.as_slice());
        if let Err(e) = write_atomic(&self.cache_dir.join(format!("{key}.{ext}")), bytes) {
            log::warn!("transcode cache: {e}");
        }
    }
}

impl MediaTranscoder for CachedTranscoder {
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
            // A cached "ship the original" marker never satisfies a job
            // with cuts: encode instead.
            if !(has_cuts && hit.is_none()) {
                self.hits.fetch_add(1, Ordering::Relaxed);
                (job.progress)(1.0);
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
