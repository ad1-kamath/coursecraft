//! The video track of an MP4/MOV or WebM/MKV file and its decoder: H.264, HEVC, VP9 and AV1
//! through craft-video, demuxed with craft-media.
//!
//! The codec wrappers and the track opening are adapted from DeckCraft's `deckcraft-media`
//! (<https://github.com/storytold/deckcraft>, MIT OR Apache-2.0).

use std::fs::File;

use craft_media::isobmff::{CodecConfig, TrackKind as Mp4Kind};
use craft_media::matroska::{Codec as MkvCodec, TrackKind as MkvKind};

use crate::VideoError;
use crate::yuv::{self, Matrix, Planes};

/// A picture from a codec, kept in its native planes until converted to RGBA8; `pts` in track ticks.
pub(crate) enum Pic {
    H264(craft_video::h264::decode::Picture),
    Hevc(craft_video::hevc::decode::Picture),
    Vp9(craft_video::vp9::decode::Picture),
    Av1(craft_video::av1::decode::Picture),
}

impl Pic {
    pub(crate) fn pts(&self) -> i64 {
        match self {
            Pic::H264(p) => p.pts,
            Pic::Hevc(p) => p.pts,
            Pic::Vp9(p) => p.pts,
            Pic::Av1(p) => p.pts,
        }
    }

    pub(crate) fn width(&self) -> u32 {
        match self {
            Pic::H264(p) => p.width,
            Pic::Hevc(p) => p.width,
            Pic::Vp9(p) => p.width,
            Pic::Av1(p) => p.width,
        }
    }

    pub(crate) fn height(&self) -> u32 {
        match self {
            Pic::H264(p) => p.height,
            Pic::Hevc(p) => p.height,
            Pic::Vp9(p) => p.height,
            Pic::Av1(p) => p.height,
        }
    }

    /// Convert the decoded picture to RGBA8, optionally downscaling to fit `max_width`.
    pub(crate) fn into_rgba(self, max_width: Option<u32>) -> (u32, u32, Vec<u8>) {
        let (sw, sh) = (self.width(), self.height());
        let (dw, dh) = match max_width {
            Some(mw) => crate::scaled_size(sw, sh, mw).unwrap_or((sw, sh)),
            None => (sw, sh),
        };
        let rgba = match self {
            Pic::H264(p) => H264::to_rgba(&p, dw as usize, dh as usize),
            Pic::Hevc(p) => Hevc::to_rgba(&p, dw as usize, dh as usize),
            Pic::Vp9(p) => Vp9::to_rgba(&p, dw as usize, dh as usize),
            Pic::Av1(p) => Av1::to_rgba(&p, dw as usize, dh as usize),
        };
        (dw, dh, rgba)
    }
}

/// One video decoder behind a common interface.
pub(crate) trait Codec: Send {
    fn decode(&mut self, sample: &[u8], pts: i64) -> Result<Vec<Pic>, VideoError>;
    fn flush(&mut self) -> Vec<Pic>;
    fn reset(&mut self);
}

fn err(e: impl std::fmt::Display) -> VideoError {
    VideoError(e.to_string())
}

struct H264 {
    avcc: Vec<u8>,
    dec: craft_video::h264::decode::Decoder,
}

impl H264 {
    fn new(avcc: Vec<u8>) -> Result<H264, VideoError> {
        let dec = craft_video::h264::decode::Decoder::from_avcc(&avcc).map_err(err)?;
        Ok(H264 { avcc, dec })
    }

    fn to_rgba(p: &craft_video::h264::decode::Picture, dw: usize, dh: usize) -> Vec<u8> {
        let planes = Planes {
            y: &p.y,
            u: &p.u,
            v: &p.v,
            y_stride: p.y_stride,
            c_stride: p.uv_stride,
            width: p.width as usize,
            height: p.height as usize,
            sx: u32::from(p.chroma_width < p.width),
            sy: u32::from(p.chroma_height < p.height),
            bits: 8,
            mono: p.chroma_width == 0,
        };
        let matrix = Matrix::from_code(p.color.matrix, p.height);
        if dw < planes.width || dh < planes.height {
            yuv::to_rgba_u8_scaled(&planes, matrix, p.color.full_range, dw, dh)
        } else {
            yuv::to_rgba_u8(&planes, matrix, p.color.full_range)
        }
    }
}

impl Codec for H264 {
    fn decode(&mut self, sample: &[u8], pts: i64) -> Result<Vec<Pic>, VideoError> {
        let pics = self.dec.decode(sample, pts).map_err(err)?;
        Ok(pics.into_iter().map(Pic::H264).collect())
    }

    fn flush(&mut self) -> Vec<Pic> {
        self.dec.flush().into_iter().map(Pic::H264).collect()
    }

    fn reset(&mut self) {
        if let Ok(dec) = craft_video::h264::decode::Decoder::from_avcc(&self.avcc) {
            self.dec = dec;
        }
    }
}

/// Convert an HEVC or VP9 picture, whose planes are `u8` or `u16` with strides.
macro_rules! plane_rgba {
    ($p:expr, $Plane:path, $sx:expr, $sy:expr, $matrix:expr, $full:expr, $mono:expr, $dw:expr, $dh:expr) => {{
        let p = $p;
        use $Plane as P;
        let (w, h) = (p.width as usize, p.height as usize);
        let (dw, dh) = ($dw, $dh);
        match (&p.y, &p.u, &p.v) {
            (P::U8(y), P::U8(u), P::U8(v)) => {
                let planes = Planes {
                    y,
                    u,
                    v,
                    y_stride: p.y_stride,
                    c_stride: p.uv_stride,
                    width: w,
                    height: h,
                    sx: $sx,
                    sy: $sy,
                    bits: 8,
                    mono: $mono,
                };
                if dw < w || dh < h {
                    yuv::to_rgba_u8_scaled(&planes, $matrix, $full, dw, dh)
                } else {
                    yuv::to_rgba_u8(&planes, $matrix, $full)
                }
            }
            (P::U16(y), P::U16(u), P::U16(v)) => {
                let planes = Planes {
                    y,
                    u,
                    v,
                    y_stride: p.y_stride,
                    c_stride: p.uv_stride,
                    width: w,
                    height: h,
                    sx: $sx,
                    sy: $sy,
                    bits: p.bit_depth as u32,
                    mono: $mono,
                };
                if dw < w || dh < h {
                    yuv::to_rgba_scaled(&planes, $matrix, $full, dw, dh)
                } else {
                    yuv::to_rgba(&planes, $matrix, $full)
                }
            }
            _ => vec![0; dw * dh * 4],
        }
    }};
}

struct Hevc {
    hvcc: Vec<u8>,
    dec: craft_video::hevc::decode::Decoder,
}

impl Hevc {
    fn new(hvcc: Vec<u8>) -> Result<Hevc, VideoError> {
        let dec = craft_video::hevc::decode::Decoder::from_hvcc(&hvcc).map_err(err)?;
        Ok(Hevc { hvcc, dec })
    }

    fn to_rgba(p: &craft_video::hevc::decode::Picture, dw: usize, dh: usize) -> Vec<u8> {
        let sx = u32::from(p.chroma_width < p.width);
        let sy = u32::from(p.chroma_height < p.height);
        let m = Matrix::from_code(p.color.matrix, p.height);
        plane_rgba!(
            p,
            craft_video::hevc::decode::Plane,
            sx,
            sy,
            m,
            p.color.full_range,
            p.chroma_width == 0,
            dw,
            dh
        )
    }
}

impl Codec for Hevc {
    fn decode(&mut self, sample: &[u8], pts: i64) -> Result<Vec<Pic>, VideoError> {
        let pics = self.dec.decode(sample, pts).map_err(err)?;
        Ok(pics.into_iter().map(Pic::Hevc).collect())
    }

    fn flush(&mut self) -> Vec<Pic> {
        self.dec.flush().into_iter().map(Pic::Hevc).collect()
    }

    fn reset(&mut self) {
        if let Ok(dec) = craft_video::hevc::decode::Decoder::from_hvcc(&self.hvcc) {
            self.dec = dec;
        }
    }
}

struct Vp9 {
    dec: craft_video::vp9::decode::Decoder,
}

impl Vp9 {
    fn to_rgba(p: &craft_video::vp9::decode::Picture, dw: usize, dh: usize) -> Vec<u8> {
        let (w, h) = (p.width as usize, p.height as usize);
        if p.color.color_space == 7 {
            // RGB (4:4:4): the planes carry G, B, R.
            let shift = p.bit_depth.saturating_sub(8);
            let at = |pl: &craft_video::vp9::decode::Plane, i: usize| {
                if i < pl.len() {
                    (pl.get(i) >> shift) as u8
                } else {
                    0
                }
            };
            let mut rgba = Vec::with_capacity(w * h * 4);
            for row in 0..h {
                for col in 0..w {
                    let i = row * p.y_stride + col;
                    let c = row * p.uv_stride + col;
                    rgba.extend_from_slice(&[at(&p.v, c), at(&p.y, i), at(&p.u, c), 255]);
                }
            }
            return yuv::downscale(rgba, w, h, dw, dh);
        }
        // color_space (VP9 7.2.2): 1 BT.601, 2 BT.709, 3 SMPTE-170, 4 SMPTE-240, 5 BT.2020.
        let m = match p.color.color_space {
            1 | 3 => Matrix::Bt601,
            2 | 4 => Matrix::Bt709,
            5 => Matrix::Bt2020,
            _ => Matrix::from_code(2, p.height),
        };
        plane_rgba!(
            p,
            craft_video::vp9::decode::Plane,
            u32::from(p.subsampling_x),
            u32::from(p.subsampling_y),
            m,
            p.color.full_range,
            false,
            dw,
            dh
        )
    }
}

impl Codec for Vp9 {
    fn decode(&mut self, sample: &[u8], pts: i64) -> Result<Vec<Pic>, VideoError> {
        let pics = self.dec.decode(sample, pts).map_err(err)?;
        Ok(pics.into_iter().map(Pic::Vp9).collect())
    }

    fn flush(&mut self) -> Vec<Pic> {
        self.dec.flush().into_iter().map(Pic::Vp9).collect()
    }

    fn reset(&mut self) {
        self.dec.reset();
    }
}

struct Av1 {
    dec: craft_video::av1::decode::Decoder,
    config_obus: Vec<u8>,
    primed: bool,
}

impl Av1 {
    fn new(config_obus: Vec<u8>) -> Av1 {
        Av1 {
            dec: craft_video::av1::decode::Decoder::new(),
            config_obus,
            primed: false,
        }
    }

    fn to_rgba(p: &craft_video::av1::decode::Picture, dw: usize, dh: usize) -> Vec<u8> {
        let (w, h) = (p.width as usize, p.height as usize);
        let cw = p.plane_width(1) as usize;
        let planes = Planes {
            y: &p.planes[0],
            u: &p.planes[1],
            v: &p.planes[2],
            y_stride: w,
            c_stride: cw,
            width: w,
            height: h,
            sx: u32::from(p.subsampling_x),
            sy: u32::from(p.subsampling_y),
            bits: u32::from(p.bit_depth),
            mono: p.mono_chrome,
        };
        let matrix = Matrix::from_code(p.matrix_coefficients, p.height);
        if dw < w || dh < h {
            yuv::to_rgba_scaled(&planes, matrix, p.full_range, dw, dh)
        } else {
            yuv::to_rgba(&planes, matrix, p.full_range)
        }
    }
}

impl Codec for Av1 {
    fn decode(&mut self, sample: &[u8], pts: i64) -> Result<Vec<Pic>, VideoError> {
        if !self.primed {
            self.primed = true;
            if !self.config_obus.is_empty() {
                self.dec.decode(&self.config_obus).map_err(err)?;
            }
        }
        let pics = self.dec.decode_pts(sample, pts).map_err(err)?;
        Ok(pics.into_iter().map(Pic::Av1).collect())
    }

    fn flush(&mut self) -> Vec<Pic> {
        self.dec.flush().into_iter().map(Pic::Av1).collect()
    }

    fn reset(&mut self) {
        self.dec = craft_video::av1::decode::Decoder::new();
        self.primed = false;
    }
}

/// The video track's samples in decode order and what the player needs to know about the file.
pub(crate) struct Track {
    /// (presentation pts in ticks, sync sample), in decode order.
    pub samples: Vec<(i64, bool)>,
    /// Seconds per tick as (num, den).
    pub timebase: (i64, i64),
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub has_audio: bool,
}

impl Track {
    /// Milliseconds of `pts` ticks (negative times are 0).
    pub(crate) fn ms(&self, pts: i64) -> u64 {
        let ms = i128::from(pts.max(0)) * 1000 * i128::from(self.timebase.0)
            / i128::from(self.timebase.1.max(1));
        u64::try_from(ms).unwrap_or(u64::MAX)
    }

    /// Ticks of `ms` milliseconds.
    pub(crate) fn ticks(&self, ms: u64) -> i64 {
        let t = i128::from(ms) * i128::from(self.timebase.1)
            / (1000 * i128::from(self.timebase.0.max(1)));
        i64::try_from(t).unwrap_or(i64::MAX)
    }
}

/// The demuxer holding the file's tables; sample bytes are read from the file on demand.
pub(crate) enum Demux {
    Mp4(Box<craft_media::isobmff::Mp4File>, usize),
    Mkv(Box<craft_media::matroska::MkvFile>, usize),
}

impl Demux {
    pub(crate) fn read(&self, file: &File, i: usize) -> Result<Vec<u8>, VideoError> {
        match self {
            Demux::Mp4(f, t) => f.read_sample(file, *t, i).map_err(err),
            Demux::Mkv(f, t) => f.read_sample(file, *t, i).map_err(err),
        }
    }
}

/// The container `head` (the first bytes of a file) starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Container {
    Mp4,
    Matroska,
    Other,
}

pub(crate) fn sniff(head: &[u8]) -> Container {
    if head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return Container::Matroska;
    }
    match head.get(4..8) {
        Some(b"ftyp" | b"moov" | b"mdat" | b"free" | b"wide" | b"skip") => Container::Mp4,
        _ => Container::Other,
    }
}

fn read_head(file: &File) -> Result<Vec<u8>, VideoError> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = file;
    f.seek(SeekFrom::Start(0)).map_err(err)?;
    let mut head = Vec::with_capacity(16);
    f.take(16).read_to_end(&mut head).map_err(err)?;
    Ok(head)
}

/// Whether `file` holds an audio track. `None` when it is not a container we demux.
pub(crate) fn has_audio_track(file: &File) -> Option<bool> {
    match sniff(&read_head(file).ok()?) {
        Container::Mp4 => {
            let f = craft_media::isobmff::open(file).ok()?;
            Some(
                f.tracks
                    .iter()
                    .any(|t| t.kind == Mp4Kind::Audio && !t.samples.is_empty()),
            )
        }
        Container::Matroska => {
            let f = craft_media::matroska::open(file).ok()?;
            Some(
                f.tracks
                    .iter()
                    .any(|t| t.kind == MkvKind::Audio && !t.samples.is_empty()),
            )
        }
        Container::Other => None,
    }
}

fn unsupported(what: &str) -> VideoError {
    VideoError(format!("unsupported video codec: {what}"))
}

/// Open the first video track of `file` with a decoder for it.
pub(crate) fn open_track(file: &File) -> Result<(Demux, Track, Box<dyn Codec>), VideoError> {
    match sniff(&read_head(file)?) {
        Container::Mp4 => open_mp4(file),
        Container::Matroska => open_mkv(file),
        Container::Other => Err(VideoError("not an MP4, MOV, WebM or MKV file".to_string())),
    }
}

fn open_mp4(file: &File) -> Result<(Demux, Track, Box<dyn Codec>), VideoError> {
    let f = craft_media::isobmff::open(file).map_err(err)?;
    let ti = f
        .track_of_kind(Mp4Kind::Video)
        .ok_or_else(|| VideoError("no video track".to_string()))?;
    let t = f
        .tracks
        .get(ti)
        .ok_or_else(|| VideoError("no video track".to_string()))?;
    if t.samples.is_empty() {
        return Err(VideoError("the video track is empty".to_string()));
    }
    let entry = t
        .entries
        .first()
        .ok_or_else(|| VideoError("no video track".to_string()))?;
    let codec: Box<dyn Codec> = match &entry.codec {
        CodecConfig::Avc(a) => Box::new(H264::new(a.to_bytes())?),
        CodecConfig::Hevc(c) => Box::new(Hevc::new(c.to_bytes())?),
        CodecConfig::Vp9(_) => Box::new(Vp9 {
            dec: craft_video::vp9::decode::Decoder::new(),
        }),
        CodecConfig::Av1(c) => Box::new(Av1::new(c.config_obus.clone())),
        other => return Err(unsupported(other.name())),
    };
    let (width, height) = entry
        .video
        .as_ref()
        .map(|v| (u32::from(v.width), u32::from(v.height)))
        .filter(|(w, h)| *w > 0 && *h > 0)
        .unwrap_or((t.width, t.height));
    let samples: Vec<(i64, bool)> = (0..t.samples.len())
        .map(|i| {
            let sync = t.samples.get(i).is_some_and(|s| s.is_sync);
            (t.presentation_pts(i).unwrap_or(0), sync)
        })
        .collect();
    let has_audio = f
        .tracks
        .iter()
        .any(|t| t.kind == Mp4Kind::Audio && !t.samples.is_empty());
    let mut track = Track {
        samples,
        timebase: (1, i64::from(t.timescale.max(1))),
        width,
        height,
        duration_ms: 0,
        has_audio,
    };
    let end = t
        .samples
        .iter()
        .enumerate()
        .map(|(i, s)| {
            t.presentation_pts(i)
                .unwrap_or(0)
                .saturating_add(i64::from(s.duration))
        })
        .max()
        .unwrap_or(0);
    track.duration_ms = track.ms(end);
    Ok((Demux::Mp4(Box::new(f), ti), track, codec))
}

fn open_mkv(file: &File) -> Result<(Demux, Track, Box<dyn Codec>), VideoError> {
    let f = craft_media::matroska::open(file).map_err(err)?;
    let ti = f
        .tracks
        .iter()
        .position(|t| t.kind == MkvKind::Video && !t.samples.is_empty())
        .ok_or_else(|| VideoError("no video track".to_string()))?;
    let t = f
        .tracks
        .get(ti)
        .ok_or_else(|| VideoError("no video track".to_string()))?;
    let codec: Box<dyn Codec> = match &t.codec {
        MkvCodec::Avc { avcc } => Box::new(H264::new(avcc.clone())?),
        MkvCodec::Hevc { hvcc } => Box::new(Hevc::new(hvcc.clone())?),
        MkvCodec::Vp9 { .. } => Box::new(Vp9 {
            dec: craft_video::vp9::decode::Decoder::new(),
        }),
        MkvCodec::Av1 { av1c } => Box::new(Av1::new(
            craft_media::isobmff::Av1Config::parse(av1c)
                .map(|c| c.config_obus)
                .unwrap_or_default(),
        )),
        _ => return Err(unsupported(&t.codec_id)),
    };
    let (width, height) = t
        .video
        .as_ref()
        .map(|v| (v.pixel_width, v.pixel_height))
        .unwrap_or((0, 0));
    let has_audio = f
        .tracks
        .iter()
        .any(|t| t.kind == MkvKind::Audio && !t.samples.is_empty());
    let timebase = (
        i64::try_from(t.timebase.0.max(1)).unwrap_or(1),
        i64::try_from(t.timebase.1.max(1)).unwrap_or(1),
    );
    let mut track = Track {
        samples: t.samples.iter().map(|s| (s.pts, s.keyframe)).collect(),
        timebase,
        width,
        height,
        duration_ms: 0,
        has_audio,
    };
    let end = t
        .samples
        .iter()
        .map(|s| s.pts.saturating_add(i64::try_from(s.duration).unwrap_or(0)))
        .max()
        .unwrap_or(0);
    track.duration_ms = track.ms(end);
    Ok((Demux::Mkv(Box::new(f), ti), track, codec))
}
