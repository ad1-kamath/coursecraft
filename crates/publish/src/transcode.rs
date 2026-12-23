//! Output quality at publish: re-encoding the media the player draws or plays, renaming files
//! whose format changes, rewriting `course.json` to the new names, and a size estimate.
//!
//! Only player media is re-encoded: pictures (image, picture fill, state and state-extra images,
//! video poster, player logo and cover), sounds (audio objects and background audio) and videos.
//! Resource files (learner downloads), fonts, captions, Lottie and web objects always ship as
//! they are.

use std::collections::HashMap;
use std::sync::Arc;

use coursecraft_codecs::{
    AudioCodec, Channels, Encoded, EstimateItem, MaxSide, MediaKind, OutputQuality, PictureCodec,
    PictureSettings, Preset, VideoCodec, VideoQuality,
};
use coursecraft_course::{
    Course, MediaCompression, MediaCut, MediaOwner, MediaRole, MediaScope, Object, ObjectKind,
    Slide, SlideContainer, Trim, visit_course_media,
};
use coursecraft_media::PictureTarget;

use crate::PublishError;

/// One media file to re-encode.
pub struct TranscodeJob<'a> {
    /// The file's media path (`src`), for extension hints and logs.
    pub src: &'a str,
    /// The role the player uses it in.
    pub role: MediaRole,
    /// The file's bytes.
    pub bytes: &'a Arc<[u8]>,
    /// The course's output quality.
    pub quality: &'a OutputQuality,
    /// The course slide's longest side, in pixels ([`MaxSide::SlideTimes`] multiplies it).
    pub slide_long_side: u32,
    /// Progress of this file, `0.0..=1.0` (a video reports frame by frame).
    pub progress: &'a dyn Fn(f32),
    /// Polled during long work; `true` stops it with [`PublishError::Cancelled`].
    pub cancel: &'a dyn Fn() -> bool,
    /// The parts of the file to keep, as half-open file-time ranges
    /// `[start_ms, end_ms)` from the course's time map; `end_ms` is
    /// `None` for "to the end of the file". Empty when the clip has no
    /// removed parts and is published as usual.
    pub kept_parts: &'a [(u64, Option<u64>)],
    /// Where the clip is used, in plain words for error messages (for
    /// example "slide 3, 'Introductions'"); empty when unknown.
    pub slide_label: &'a str,
}

impl TranscodeJob<'_> {
    /// Whether this job must encode without the removed parts.
    #[must_use]
    pub fn has_cuts(&self) -> bool {
        !self.kept_parts.is_empty()
    }
}

/// The [`PublishError::CutEncode`] for a job that could not be encoded
/// without its removed parts.
pub(crate) fn cut_error(job: &TranscodeJob<'_>, reason: impl Into<String>) -> PublishError {
    let slide = if job.slide_label.trim().is_empty() {
        "the slide it is used on".to_owned()
    } else {
        job.slide_label.to_owned()
    };
    PublishError::CutEncode {
        src: job.src.to_owned(),
        slide,
        reason: reason.into(),
    }
}

/// The quality a clip with removed parts is encoded at: the course's
/// settings when they ask for work on this kind of media, and the High
/// preset when they do not ("Original" still encodes these clips).
pub(crate) fn quality_for_cuts(kind: Kind, q: &OutputQuality) -> OutputQuality {
    if wants_work(kind, q) {
        return *q;
    }
    let high = OutputQuality::preset(Preset::High);
    let mut out = *q;
    match kind {
        Kind::Audio => out.audio = high.audio,
        Kind::Video => {
            out.video = high.video;
            out.audio = high.audio;
        }
        Kind::Picture => {}
    }
    out
}

/// Re-encodes one media file for publishing.
///
/// `Ok(None)` ships the original: the settings keep it as it is, it cannot be decoded, or the
/// result would not be smaller. Only a cancel is an error.
pub trait MediaTranscoder: Send + Sync {
    /// Re-encode `job.bytes` at `job.quality`.
    ///
    /// # Errors
    /// [`PublishError::Cancelled`] when `job.cancel` asked to stop.
    fn transcode(&self, job: &TranscodeJob<'_>) -> Result<Option<Encoded>, PublishError>;
}

/// The transcoder every target has: pictures and audio, in memory. Video ships as it is.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultTranscoder;

impl MediaTranscoder for DefaultTranscoder {
    fn transcode(&self, job: &TranscodeJob<'_>) -> Result<Option<Encoded>, PublishError> {
        if (job.cancel)() {
            return Err(PublishError::Cancelled);
        }
        // A clip with removed parts must be encoded without them: never
        // ship the original, never quietly keep it, and use the result
        // even when it is larger than the input.
        if job.has_cuts() {
            return match kind_of(job.role) {
                Some(Kind::Audio) => {
                    let q = quality_for_cuts(Kind::Audio, job.quality);
                    match coursecraft_codecs::reencode_audio_with_cuts(
                        job.bytes,
                        extension(job.src).as_deref(),
                        &q.audio,
                        job.kept_parts,
                        job.cancel,
                    ) {
                        Ok(encoded) => {
                            (job.progress)(1.0);
                            Ok(Some(encoded))
                        }
                        Err(coursecraft_codecs::CodecError::Cancelled) => {
                            Err(PublishError::Cancelled)
                        }
                        Err(e) => Err(cut_error(job, e.to_string())),
                    }
                }
                Some(Kind::Video) => Err(cut_error(job, "this publisher cannot encode video")),
                _ => Err(cut_error(
                    job,
                    "this publisher cannot encode this kind of media",
                )),
            };
        }
        let out = match kind_of(job.role) {
            Some(Kind::Picture) => transcode_picture(job),
            Some(Kind::Audio) => coursecraft_codecs::reencode_audio(
                job.bytes,
                extension(job.src).as_deref(),
                &job.quality.audio,
            ),
            Some(Kind::Video) | None => None,
        };
        (job.progress)(1.0);
        Ok(out.filter(|e| e.bytes.len() < job.bytes.len()))
    }
}

fn transcode_picture(job: &TranscodeJob<'_>) -> Option<Encoded> {
    let p = &job.quality.pictures;
    let max_side = max_side_px(p.max_side, job.slide_long_side);
    let target = match p.codec {
        PictureCodec::Original if max_side.is_none() => return None,
        PictureCodec::Original => PictureTarget::Keep,
        PictureCodec::Jpeg => PictureTarget::Jpeg,
        PictureCodec::Webp => PictureTarget::Webp,
        PictureCodec::Png => PictureTarget::Png,
    };
    coursecraft_media::reencode_picture(job.bytes, target, p.quality, max_side).map(|r| Encoded {
        bytes: r.bytes,
        ext: r.ext,
    })
}

/// The longest side a picture keeps, in pixels; `None` keeps its size.
pub(crate) fn max_side_px(max_side: MaxSide, slide_long_side: u32) -> Option<u32> {
    match max_side {
        MaxSide::Original => None,
        MaxSide::SlideTimes(n) => Some(u32::from(n.max(1)).saturating_mul(slide_long_side.max(1))),
    }
}

/// What kind of media a role re-encodes as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Picture,
    Audio,
    Video,
}

/// The kind a role is re-encoded as; `None` for roles that always ship as they are.
pub(crate) fn kind_of(role: MediaRole) -> Option<Kind> {
    // A cursor picture always ships as it is: re-encoding it (to JPEG, or
    // at another size) would lose its transparency and move its hotspot.
    if role == MediaRole::CursorPicture {
        return None;
    }
    if role.is_player_image() || matches!(role, MediaRole::PlayerLogo | MediaRole::PlayerCover) {
        Some(Kind::Picture)
    } else {
        match role {
            MediaRole::Audio | MediaRole::BackgroundAudio => Some(Kind::Audio),
            MediaRole::Video => Some(Kind::Video),
            _ => None,
        }
    }
}

/// Whether `q` asks for any work on `kind` (so the Original preset never decodes anything).
pub(crate) fn wants_work(kind: Kind, q: &OutputQuality) -> bool {
    match kind {
        Kind::Picture => {
            q.pictures.codec != PictureCodec::Original || q.pictures.max_side != MaxSide::Original
        }
        Kind::Audio => {
            q.audio.codec != AudioCodec::Original
                || q.audio.channels != Channels::Keep
                || q.audio.sample_rate.is_some()
        }
        Kind::Video => q.video.codec != VideoCodec::Original,
    }
}

/// The removed parts of one clip, with where it is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CutInfo {
    pub(crate) trim: Option<Trim>,
    pub(crate) cuts: Vec<MediaCut>,
    /// The slide the clip is on, in plain words.
    pub(crate) label: String,
}

/// How a media path is used across the course.
#[derive(Debug, Clone, Default)]
pub(crate) struct Usage {
    /// The first role that re-encodes it, with its kind.
    pub(crate) role: Option<(MediaRole, Kind)>,
    /// Used by player roles of different kinds; never re-encoded.
    pub(crate) mixed: bool,
    /// Also a Resource file: the original stays at its path for the download.
    pub(crate) resource: bool,
    /// Also a font, caption, Lottie or web folder: never re-encoded.
    pub(crate) pinned: bool,
    /// Highest-quality per-object compression override seen across picture/audio/video owners.
    pub(crate) compression: Option<MediaCompression>,
    /// Also referenced by a picture, clip, or background audio following the course setting.
    pub(crate) has_course_default: bool,
    /// The removed parts of the first clip using this file, if any.
    pub(crate) cuts: Option<CutInfo>,
}

/// Where a clip sits, in plain words for an error message.
pub(crate) fn slide_label_for(
    container: SlideContainer<'_>,
    slide: Option<&Slide>,
    object: &Object,
) -> String {
    slide_label(container, slide, object)
}

fn slide_label(container: SlideContainer<'_>, slide: Option<&Slide>, object: &Object) -> String {
    let title = slide.map_or("", |s| s.title.trim());
    let mut label = match container {
        SlideContainer::SceneSlide { number } => {
            if title.is_empty() {
                format!("slide {number}")
            } else {
                format!("slide {number}, '{title}'")
            }
        }
        SlideContainer::Master => {
            if title.is_empty() {
                "a slide master".to_owned()
            } else {
                format!("a slide master, '{title}'")
            }
        }
        SlideContainer::Bank { .. } => {
            if title.is_empty() {
                "a question bank slide".to_owned()
            } else {
                format!("a question bank slide, '{title}'")
            }
        }
        SlideContainer::Template => "a slide template".to_owned(),
        SlideContainer::FeedbackLayouts => "a feedback layout slide".to_owned(),
        SlideContainer::Detached => "the slide it is used on".to_owned(),
    };
    if !object.name.trim().is_empty() {
        label = format!("{label}, object '{}'", object.name.trim());
    }
    label
}

fn compression_rank(c: MediaCompression) -> u8 {
    match c {
        MediaCompression::Light => 0,
        MediaCompression::Standard => 1,
        MediaCompression::High => 2,
        MediaCompression::Original => 3,
    }
}

fn higher_compression(a: Option<MediaCompression>, b: MediaCompression) -> MediaCompression {
    match a {
        Some(prev) if compression_rank(prev) >= compression_rank(b) => prev,
        _ => b,
    }
}

fn video_quality_rank(q: VideoQuality) -> u8 {
    match q {
        VideoQuality::Low => 0,
        VideoQuality::Medium => 1,
        VideoQuality::High => 2,
    }
}

fn picture_codec_rank(c: PictureCodec) -> u8 {
    match c {
        PictureCodec::Webp | PictureCodec::Jpeg => 0,
        PictureCodec::Png => 1,
        PictureCodec::Original => 2,
    }
}

fn max_side_rank(m: MaxSide) -> u16 {
    match m {
        MaxSide::SlideTimes(n) => u16::from(n.max(1)),
        MaxSide::Original => u16::MAX,
    }
}

fn picture_quality_key(p: &PictureSettings) -> (u8, u16, u8) {
    let codec = picture_codec_rank(p.codec);
    let side = max_side_rank(p.max_side);
    // `quality` is ignored by PNG and Original, so stale values never affect ranking.
    let quality = if codec == 0 { p.quality } else { u8::MAX };
    (codec, side, quality)
}

fn override_beats_course(kind: Kind, c: MediaCompression, course: &OutputQuality) -> bool {
    let course_preset_c = match course.matched_preset() {
        Preset::Original => Some(MediaCompression::Original),
        Preset::High => Some(MediaCompression::High),
        Preset::Standard => Some(MediaCompression::Standard),
        Preset::Light => Some(MediaCompression::Light),
        Preset::Custom => None,
    };
    if let Some(course_c) = course_preset_c {
        return compression_rank(c) > compression_rank(course_c);
    }
    let preset_q = OutputQuality::preset(c.to_preset());
    match kind {
        Kind::Audio => {
            if !wants_work(Kind::Audio, course) {
                false
            } else if c == MediaCompression::Original {
                true
            } else {
                preset_q.audio.bitrate_kbps > course.audio.bitrate_kbps
            }
        }
        Kind::Video => {
            if !wants_work(Kind::Video, course) {
                false
            } else if c == MediaCompression::Original {
                true
            } else {
                video_quality_rank(preset_q.video.quality)
                    > video_quality_rank(course.video.quality)
            }
        }
        Kind::Picture => {
            if !wants_work(Kind::Picture, course) {
                false
            } else if c == MediaCompression::Original {
                true
            } else {
                picture_quality_key(&preset_q.pictures) > picture_quality_key(&course.pictures)
            }
        }
    }
}

impl Usage {
    pub(crate) fn add(&mut self, role: MediaRole, owner: &MediaOwner<'_>) {
        if matches!(owner, MediaOwner::Resource { .. }) {
            self.resource = true;
            return;
        }
        match kind_of(role) {
            Some(kind) => {
                match self.role {
                    None => self.role = Some((role, kind)),
                    Some((_, k)) if k != kind => self.mixed = true,
                    Some(_) => {}
                }
                match kind {
                    Kind::Audio | Kind::Video => {
                        if matches!(role, MediaRole::Audio | MediaRole::Video) {
                            if let MediaOwner::Object {
                                container,
                                slide,
                                object,
                                ..
                            } = owner
                            {
                                let clip_cuts = match &object.kind {
                                    ObjectKind::Audio {
                                        compression,
                                        trim,
                                        cuts,
                                        ..
                                    }
                                    | ObjectKind::Video {
                                        compression,
                                        trim,
                                        cuts,
                                        ..
                                    } => {
                                        match compression {
                                            Some(c) => {
                                                self.compression =
                                                    Some(higher_compression(self.compression, *c));
                                            }
                                            None => self.has_course_default = true,
                                        }
                                        (!cuts.is_empty()).then(|| CutInfo {
                                            trim: *trim,
                                            cuts: cuts.clone(),
                                            label: slide_label(*container, *slide, object),
                                        })
                                    }
                                    _ => None,
                                };
                                if let Some(info) = clip_cuts
                                    && self.cuts.is_none()
                                {
                                    self.cuts = Some(info);
                                }
                            }
                        } else if role == MediaRole::BackgroundAudio {
                            self.has_course_default = true;
                        }
                    }
                    Kind::Picture => {
                        if role == MediaRole::Image
                            && let MediaOwner::Object { object, .. } = owner
                            && let ObjectKind::Image { compression, .. } = &object.kind
                        {
                            match compression {
                                Some(c) => {
                                    self.compression =
                                        Some(higher_compression(self.compression, *c));
                                }
                                None => self.has_course_default = true,
                            }
                        } else {
                            self.has_course_default = true;
                        }
                    }
                }
            }
            None => self.pinned = true,
        }
    }

    /// The effective output quality for this asset given the course's `course` setting.
    pub(crate) fn effective_quality(&self, course: &OutputQuality) -> OutputQuality {
        let Some(override_c) = self.compression else {
            return *course;
        };
        let Some((_, kind)) = self.role else {
            return *course;
        };
        if self.has_course_default && !override_beats_course(kind, override_c, course) {
            return *course;
        }
        let preset_q = OutputQuality::preset(override_c.to_preset());
        let mut out = *course;
        match kind {
            Kind::Audio => out.audio = preset_q.audio,
            Kind::Video => {
                out.video = preset_q.video;
                out.audio = preset_q.audio;
            }
            Kind::Picture => out.pictures = preset_q.pictures,
        }
        out
    }

    /// The role to re-encode as, when `course` (or a per-object override) asks for work on it.
    pub(crate) fn transcode_role(&self, course: &OutputQuality) -> Option<MediaRole> {
        let (role, kind) = self.role?;
        let effective = self.effective_quality(course);
        // A clip with removed parts is encoded even at "Original"
        // quality (see `quality_for_cuts`).
        (!self.mixed && !self.pinned && (self.cuts.is_some() || wants_work(kind, &effective)))
            .then_some(role)
    }
}

/// The lower-case extension of a media path, without the dot.
pub(crate) fn extension(src: &str) -> Option<String> {
    let name = src.rsplit('/').next().unwrap_or(src);
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty()).then(|| ext.to_ascii_lowercase())
}

/// Whether `ext` is the extension `src` already has (`jpg` and `jpeg` count as one).
pub(crate) fn same_extension(src: &str, ext: &str) -> bool {
    let norm = |e: &str| match e {
        "jpeg" => "jpg".to_owned(),
        other => other.to_ascii_lowercase(),
    };
    extension(src).is_some_and(|have| norm(&have) == norm(ext))
}

/// A new media path for `src` written as `ext`: same folder and stem with the new extension, or
/// with `-cc`, `-cc2`, … before it until `free` accepts the name. `None` after
/// [`MAX_RENAME_ATTEMPTS`] refused names, so the original ships.
pub(crate) fn unique_name(
    src: &str,
    ext: &str,
    mut free: impl FnMut(&str) -> bool,
) -> Option<String> {
    let (dir, name) = match src.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name),
        None => (String::new(), src),
    };
    let stem = match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    };
    (1..=MAX_RENAME_ATTEMPTS)
        .map(|n| match n {
            1 => format!("{dir}{stem}.{ext}"),
            2 => format!("{dir}{stem}-cc.{ext}"),
            _ => format!("{dir}{stem}-cc{}.{ext}", n - 1),
        })
        .find(|candidate| free(candidate))
}

/// Names [`unique_name`] tries before giving up.
pub(crate) const MAX_RENAME_ATTEMPTS: u32 = 64;

/// The `course.json` keys that hold a media path the player draws or plays, from
/// [`coursecraft_course::visit_course_media`]: `src` (objects, states, state extras, picture
/// fills, background audio), `poster` (video), `logo` and `cover` (player). Caption tracks
/// (`captions`) and web folders (`path`) are never re-encoded, so they are not rewritten; the
/// top-level `resources` and `fonts` lists are skipped.
pub const MEDIA_KEYS: [&str; 4] = ["src", "poster", "logo", "cover"];

/// Top-level lists whose paths always keep their original file.
const KEEP_LISTS: [&str; 2] = ["resources", "fonts"];

/// Rewrite every media path in `course_json` found in `map` (old `src` → new `src`), only in
/// [`MEDIA_KEYS`] fields and never inside the `resources` or `fonts` lists. Compact output.
///
/// # Errors
/// [`PublishError::CourseJson`] when `course_json` is not JSON.
pub fn rewrite_media_srcs(
    course_json: &str,
    map: &HashMap<String, String>,
) -> Result<String, PublishError> {
    let mut value: serde_json::Value =
        serde_json::from_str(course_json).map_err(|e| PublishError::CourseJson(e.to_string()))?;
    if let serde_json::Value::Object(root) = &mut value {
        for (key, child) in root.iter_mut() {
            if KEEP_LISTS.contains(&key.as_str()) {
                continue;
            }
            rewrite_field(key, child, map);
        }
    } else {
        rewrite_value(&mut value, map);
    }
    serde_json::to_string(&value).map_err(|e| PublishError::CourseJson(e.to_string()))
}

fn rewrite_field(key: &str, value: &mut serde_json::Value, map: &HashMap<String, String>) {
    if let serde_json::Value::String(s) = value {
        if MEDIA_KEYS.contains(&key)
            && let Some(new) = map.get(s.as_str())
        {
            new.clone_into(s);
        }
        return;
    }
    rewrite_value(value, map);
}

fn rewrite_value(value: &mut serde_json::Value, map: &HashMap<String, String>) {
    match value {
        serde_json::Value::Object(obj) => {
            for (key, child) in obj.iter_mut() {
                rewrite_field(key, child, map);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                rewrite_value(item, map);
            }
        }
        _ => {}
    }
}

/// One clip object using a file, for the size estimate: its trim, its
/// removed parts and where it sits.
type CutUse<'a> = (Option<Trim>, Vec<MediaCut>, MediaOwner<'a>);

/// One distinct rendered clip of the size estimate: its kept parts, the
/// quality its encode runs at, its kind and its kept duration.
struct EstimateVariant {
    kept: crate::KeptParts,
    quality: OutputQuality,
    kind: Kind,
    secs: Option<f64>,
}

/// `(original, estimated)` bytes of the media a publish of `course` writes at `q`, without
/// encoding anything. Pictures are measured from their headers; sound and video durations come
/// from container headers. Files `media` cannot find count as nothing.
pub fn estimate_package(
    course: &Course,
    media: &dyn Fn(&str) -> Option<Arc<[u8]>>,
    q: &OutputQuality,
) -> (u64, u64) {
    let mut usage: HashMap<&str, Usage> = HashMap::new();
    let mut order: Vec<&str> = Vec::new();
    // Every clip object using a file (trim, removed parts, owner) and
    // every reference that is not a clip object, so a file with removed
    // parts is estimated once per distinct rendered clip, at the quality
    // its encode runs at even under "Original".
    let mut cut_uses: HashMap<&str, Vec<CutUse<'_>>> = HashMap::new();
    let mut plain_refs: HashMap<&str, usize> = HashMap::new();
    visit_course_media(course, MediaScope::Publishable, &mut |r| {
        if r.src.is_empty()
            || r.role == MediaRole::WebFolder
            || r.src.starts_with("http://")
            || r.src.starts_with("https://")
        {
            return;
        }
        let entry = usage.entry(r.src).or_insert_with(|| {
            order.push(r.src);
            Usage::default()
        });
        entry.add(r.role, &r.owner);
        let clip = match (&r.owner, r.role) {
            (MediaOwner::Object { object, .. }, MediaRole::Audio | MediaRole::Video) => {
                match &object.kind {
                    ObjectKind::Audio { trim, cuts, .. } | ObjectKind::Video { trim, cuts, .. } => {
                        Some((*trim, cuts.clone()))
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        match clip {
            Some((trim, cuts)) => {
                cut_uses
                    .entry(r.src)
                    .or_default()
                    .push((trim, cuts, r.owner));
            }
            None => {
                *plain_refs.entry(r.src).or_default() += 1;
            }
        }
    });
    let long = course.slide_size.w.max(course.slide_size.h);
    let mut orig_total = 0u64;
    let mut est_total = 0u64;
    for src in order {
        let Some(bytes) = media(src) else {
            continue;
        };
        let Some(u) = usage.get(src) else {
            continue;
        };
        let len = bytes.len() as u64;
        let role = u.role.filter(|_| !u.mixed && !u.pinned).map(|(_, k)| k);
        let item = match role {
            Some(Kind::Picture) => EstimateItem {
                kind: MediaKind::Picture,
                bytes: len,
                duration_secs: None,
                pixels: craft_image_codecs::probe_size(&bytes).ok(),
            },
            Some(Kind::Audio) => EstimateItem {
                kind: MediaKind::Audio,
                bytes: len,
                duration_secs: audio_secs(&bytes, extension(src).as_deref()),
                pixels: None,
            },
            Some(Kind::Video) => {
                let (secs, pixels) = video_probe(&bytes);
                EstimateItem {
                    kind: MediaKind::Video,
                    bytes: len,
                    duration_secs: secs,
                    pixels,
                }
            }
            None => EstimateItem {
                kind: MediaKind::Other,
                bytes: len,
                duration_secs: None,
                pixels: None,
            },
        };
        // A file with removed parts ships once per distinct set of kept
        // parts (at its effective quality, even at "Original"), plus its
        // plain copy when something else still needs the file itself.
        let mut variants: Vec<EstimateVariant> = Vec::new();
        let mut plain_needed = plain_refs.get(src).copied().unwrap_or(0) > 0;
        if let (Some(kind), Some(uses)) = (role, cut_uses.get(src)) {
            let file_ms = item
                .duration_secs
                .filter(|s| s.is_finite() && *s > 0.0)
                .map(|s| (s * 1000.0).round() as u64);
            for (trim, cuts, owner) in uses {
                let map = coursecraft_course::ClipMap::new(*trim, cuts, file_ms);
                if map.is_plain() {
                    plain_needed = true;
                    continue;
                }
                let kept: crate::KeptParts = map
                    .kept_parts()
                    .iter()
                    .map(|p| (p.start_ms, p.end_ms))
                    .collect();
                let mut one = Usage::default();
                one.add(
                    match kind {
                        Kind::Audio => MediaRole::Audio,
                        Kind::Video => MediaRole::Video,
                        Kind::Picture => MediaRole::Image,
                    },
                    owner,
                );
                let variant_q = quality_for_cuts(kind, &one.effective_quality(q));
                let kept_secs = map
                    .clip_length_ms()
                    .map_or(item.duration_secs, |ms| Some(ms as f64 / 1000.0));
                if !variants
                    .iter()
                    .any(|v| v.kept == kept && v.quality == variant_q)
                {
                    variants.push(EstimateVariant {
                        kept,
                        quality: variant_q,
                        kind,
                        secs: kept_secs,
                    });
                }
            }
        }
        if !variants.is_empty() {
            for variant in &variants {
                let variant_item = EstimateItem {
                    kind: match variant.kind {
                        Kind::Audio => MediaKind::Audio,
                        Kind::Video => MediaKind::Video,
                        Kind::Picture => MediaKind::Picture,
                    },
                    bytes: len,
                    duration_secs: variant.secs,
                    pixels: item.pixels,
                };
                let (o, e) =
                    coursecraft_codecs::estimate_one(&variant_item, &variant.quality, long);
                orig_total = orig_total.saturating_add(o);
                est_total = est_total.saturating_add(e);
            }
            if !plain_needed {
                continue;
            }
        }
        // A file shared with a Resource ships twice: the download keeps its bytes.
        if u.resource && role.is_some() {
            let resource_item = EstimateItem {
                kind: MediaKind::Other,
                ..item
            };
            let (o, e) = coursecraft_codecs::estimate_one(&resource_item, q, long);
            orig_total = orig_total.saturating_add(o);
            est_total = est_total.saturating_add(e);
        }
        let item_q = u.effective_quality(q);
        let (o, e) = coursecraft_codecs::estimate_one(&item, &item_q, long);
        orig_total = orig_total.saturating_add(o);
        est_total = est_total.saturating_add(e);
    }
    (orig_total, est_total)
}

fn audio_secs(bytes: &[u8], ext: Option<&str>) -> Option<f64> {
    let info = craft_audio::probe(bytes, ext).ok()?;
    (info.sample_rate > 0).then(|| info.frames as f64 / f64::from(info.sample_rate))
}

/// Duration and frame size of a video from its container headers.
pub(crate) fn video_probe(bytes: &[u8]) -> (Option<f64>, Option<(u32, u32)>) {
    use craft_audio::craft_media::isobmff;
    if let Ok(file) = isobmff::open(bytes) {
        let secs = (file.timescale > 0).then(|| file.duration as f64 / f64::from(file.timescale));
        let pixels = file
            .track_of_kind(isobmff::TrackKind::Video)
            .and_then(|i| file.tracks.get(i))
            .map(|t| (t.width, t.height))
            .filter(|(w, h)| *w > 0 && *h > 0);
        return (secs.filter(|s| s.is_finite() && *s > 0.0), pixels);
    }
    // WebM and MKV: the audio track's length is the video's.
    (audio_secs(bytes, None), None)
}
