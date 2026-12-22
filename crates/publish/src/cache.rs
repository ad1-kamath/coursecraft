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
    DefaultTranscoder, Kind, MediaTranscoder, TranscodeJob, kind_of, max_side_px,
};

/// Bumped when encoder output for the same settings changes, so old results are not reused.
const CACHE_VERSION: u32 = 1;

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
        let q = job.quality;
        let settings = match kind {
            Kind::Picture => serde_json::json!({
                "pictures": q.pictures,
                "max_side": max_side_px(q.pictures.max_side, job.slide_long_side),
            }),
            Kind::Audio => serde_json::json!({ "audio": q.audio }),
            Kind::Video => serde_json::json!({ "video": q.video, "audio": q.audio }),
        };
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
        let Some(kind) = kind_of(job.role) else {
            return Ok(None);
        };
        if kind == Kind::Video && job.quality.video.codec == VideoCodec::Original {
            return Ok(None);
        }
        let key = self.key(job, kind);
        if let Some(hit) = self.lookup(&key) {
            self.hits.fetch_add(1, Ordering::Relaxed);
            (job.progress)(1.0);
            return Ok(hit.filter(|e| e.bytes.len() < job.bytes.len()));
        }
        self.misses.fetch_add(1, Ordering::Relaxed);
        let result = match kind {
            Kind::Video => self.transcode_video(job, &key)?,
            Kind::Picture | Kind::Audio => DefaultTranscoder.transcode(job)?,
        };
        let result = result.filter(|e| e.bytes.len() < job.bytes.len());
        self.store(&key, result.as_ref());
        Ok(result)
    }
}

impl CachedTranscoder {
    fn transcode_video(
        &self,
        job: &TranscodeJob<'_>,
        key: &str,
    ) -> Result<Option<Encoded>, PublishError> {
        let Some(opts) = video_options(job.quality) else {
            return Ok(None);
        };
        // The decoder reads a file: write the source next to the cache.
        let ext = crate::transcode::extension(job.src).unwrap_or_else(|| "mp4".to_owned());
        let input = self.cache_dir.join(format!(
            "{key}.src-{}-{}.{ext}",
            std::process::id(),
            next_tmp()
        ));
        if let Err(e) = std::fs::create_dir_all(&self.cache_dir)
            .and_then(|()| std::fs::write(&input, job.bytes.as_ref()))
        {
            log::warn!("transcode cache: {}: {e}", input.display());
            let _ = std::fs::remove_file(&input);
            return Ok(None);
        }
        let result =
            coursecraft_video::transcode::transcode(&input, &opts, job.progress, job.cancel);
        let _ = std::fs::remove_file(&input);
        match result {
            Ok(Some(t)) => Ok(Some(Encoded {
                bytes: t.bytes,
                ext: t.ext,
            })),
            Ok(None) => Ok(None),
            Err(e) if e.is_cancelled() => Err(PublishError::Cancelled),
            Err(e) => {
                log::warn!("video {} ships as it is: {e}", job.src);
                Ok(None)
            }
        }
    }
}

/// The video transcode options for `q`; `None` keeps videos as they are.
fn video_options(q: &OutputQuality) -> Option<TranscodeOptions> {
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
    Some(TranscodeOptions {
        target,
        quality,
        max_height: q.video.max_height,
        audio_bitrate_bps: q.audio.bitrate_kbps.clamp(6, 512).saturating_mul(1000),
        audio_mono: q.audio.channels == Channels::Mono,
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
