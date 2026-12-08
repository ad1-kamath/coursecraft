//! Package size estimate: what publish is likely to write for the course's media at an output
//! quality, without encoding anything.
//!
//! Audio and video are bit rate × duration; pictures are their output pixels × bytes per pixel
//! for the codec and quality. No item is ever estimated above its original size, since publish
//! ships the original whenever a re-encode is not smaller.

use crate::settings::{
    AudioCodec, AudioSettings, MaxSide, OutputQuality, PictureCodec, PictureSettings, VideoCodec,
    VideoQuality, VideoSettings,
};

/// What kind of media an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaKind {
    /// A picture.
    Picture,
    /// A sound.
    Audio,
    /// A video.
    Video,
    /// Anything publish does not re-encode (fonts, resources, web objects…).
    Other,
}

/// One media file of the course.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EstimateItem {
    /// Kind.
    pub kind: MediaKind,
    /// Size in the project, bytes.
    pub bytes: u64,
    /// Duration of a sound or video, seconds.
    pub duration_secs: Option<f64>,
    /// Width and height of a picture or video, pixels.
    pub pixels: Option<(u32, u32)>,
}

/// Bit rate of the audio track in a video whose audio is kept as it is, bit/s.
const KEPT_VIDEO_AUDIO_BPS: f64 = 128_000.0;
/// Pixels of a 1080p frame, which the video bit rates below are given for.
const FULL_HD_PIXELS: f64 = 1920.0 * 1080.0;

/// `(original, estimated)` bytes of one `item` at `q`; `slide_long_side` is the slide's
/// longest side in pixels, which [`MaxSide::SlideTimes`] multiplies.
#[must_use]
pub fn estimate_one(item: &EstimateItem, q: &OutputQuality, slide_long_side: u32) -> (u64, u64) {
    let e = match item.kind {
        MediaKind::Picture => picture_bytes(item, &q.pictures, slide_long_side),
        MediaKind::Audio => audio_bytes(item, &q.audio),
        MediaKind::Video => video_bytes(item, &q.video, &q.audio),
        MediaKind::Other => None,
    };
    let e = e
        .filter(|e| e.is_finite() && *e >= 0.0)
        .map_or(item.bytes, |e| (e as u64).min(item.bytes));
    (item.bytes, e)
}

/// `(original, estimated)` total bytes of `items` at `q`; `slide_long_side` is the slide's
/// longest side in pixels, which [`MaxSide::SlideTimes`] multiplies.
pub fn estimate(items: &[EstimateItem], q: &OutputQuality, slide_long_side: u32) -> (u64, u64) {
    items.iter().fold((0u64, 0u64), |(orig, est), item| {
        let (o, e) = estimate_one(item, q, slide_long_side);
        (orig.saturating_add(o), est.saturating_add(e))
    })
}

fn duration(item: &EstimateItem) -> Option<f64> {
    item.duration_secs.filter(|d| d.is_finite() && *d > 0.0)
}

fn audio_bytes(item: &EstimateItem, s: &AudioSettings) -> Option<f64> {
    if s.codec == AudioCodec::Original {
        // Keeping the codec while changing the signal saves an unknown amount: assume none.
        return None;
    }
    Some(f64::from(s.bitrate_kbps) * 1000.0 / 8.0 * duration(item)?)
}

fn video_bytes(item: &EstimateItem, v: &VideoSettings, a: &AudioSettings) -> Option<f64> {
    if v.codec == VideoCodec::Original {
        return None;
    }
    let secs = duration(item)?;
    let pixels = video_pixels(item.pixels, v.max_height);
    let base = match v.quality {
        VideoQuality::High => 5_000_000.0,
        VideoQuality::Medium => 4_500_000.0,
        VideoQuality::Low => 3_600_000.0,
    };
    let codec = match v.codec {
        VideoCodec::Vp9 => 0.7,
        VideoCodec::Av1 => 0.6,
        VideoCodec::H264 | VideoCodec::Original => 1.0,
    };
    let audio = match a.codec {
        AudioCodec::Original => KEPT_VIDEO_AUDIO_BPS,
        _ => f64::from(a.bitrate_kbps) * 1000.0,
    };
    Some((base * pixels / FULL_HD_PIXELS * codec + audio) / 8.0 * secs)
}

/// Output pixels of a video: the source scaled down to `max_height`, or 16:9 at that height
/// (1080 when not limited) when the source size is not known.
fn video_pixels(src: Option<(u32, u32)>, max_height: Option<u32>) -> f64 {
    match src.filter(|(w, h)| *w > 0 && *h > 0) {
        Some((w, h)) => {
            let (w, h) = (f64::from(w), f64::from(h));
            let scale = max_height.map_or(1.0, |m| (f64::from(m) / h).min(1.0));
            w * h * scale * scale
        }
        None => {
            let h = f64::from(max_height.unwrap_or(1080));
            h * h * 16.0 / 9.0
        }
    }
}

fn picture_bytes(item: &EstimateItem, p: &PictureSettings, slide_long_side: u32) -> Option<f64> {
    if p.codec == PictureCodec::Original && p.max_side == MaxSide::Original {
        return None;
    }
    let (w, h) = item.pixels.filter(|(w, h)| *w > 0 && *h > 0)?;
    let src = f64::from(w) * f64::from(h);
    let scale = match p.max_side {
        MaxSide::Original => 1.0,
        MaxSide::SlideTimes(n) => {
            let limit = f64::from(slide_long_side) * f64::from(n.max(1));
            let long = f64::from(w.max(h));
            if limit > 0.0 {
                (limit / long).min(1.0)
            } else {
                1.0
            }
        }
    };
    let out = src * scale * scale;
    let quality = (f64::from(p.quality.clamp(1, 100)) / 100.0).powi(3);
    let jpeg = 0.05 + 0.3 * quality;
    Some(match p.codec {
        // The same format, fewer pixels.
        PictureCodec::Original => item.bytes as f64 * scale * scale,
        PictureCodec::Jpeg => out * jpeg,
        PictureCodec::Webp => out * jpeg * 0.7,
        PictureCodec::Png => out * 1.5,
    })
}
