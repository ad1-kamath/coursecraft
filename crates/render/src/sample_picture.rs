//! A procedural sample picture (sky, sun, hills) for the Picture Styles gallery tiles
//! and the frame contact sheet. No image asset is stored: the pixels are computed.

use crate::media::{MediaFetch, MediaSource};
use crate::offscreen::{RgbaImage, encode_png};

/// The media key the sample picture is served under.
pub const SAMPLE_PICTURE_KEY: &str = "coursecraft:sample-picture";

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// The sample picture at `width` x `height` pixels (a size under 4 is raised to 4).
#[must_use]
pub fn sample_picture(width: u32, height: u32) -> RgbaImage {
    let (width, height) = (width.clamp(4, 2048), height.clamp(4, 2048));
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    let sun = (0.68_f32, 0.36_f32);
    for y in 0..height {
        for x in 0..width {
            let (u, v) = (x as f32 / width as f32, y as f32 / height as f32);
            let aspect = width as f32 / height as f32;
            // Sky: blue at the top into warm cream at the horizon.
            let mut c = mix([0.30, 0.58, 0.90], [0.99, 0.84, 0.66], (v / 0.72).powf(1.4));
            // Sun with a soft glow.
            let d = (((u - sun.0) * aspect).powi(2) + (v - sun.1).powi(2)).sqrt();
            let glow = (1.0 - d / 0.38).clamp(0.0, 1.0).powi(2) * 0.5;
            c = mix(c, [1.0, 0.95, 0.78], glow);
            if d < 0.075 {
                c = mix(c, [1.0, 0.98, 0.88], ((0.075 - d) / 0.006).clamp(0.0, 1.0));
            }
            // Far hills, then near hills.
            let far = 0.60 + 0.07 * (u * 5.0 + 0.6).sin() + 0.03 * (u * 13.0).sin();
            if v > far {
                let shade = ((v - far) / 0.3).clamp(0.0, 1.0);
                c = mix([0.45, 0.66, 0.74], [0.34, 0.56, 0.62], shade);
            }
            let near = 0.74 + 0.06 * (u * 3.2 + 2.0).sin() + 0.02 * (u * 9.0 + 1.0).sin();
            if v > near {
                let shade = ((v - near) / 0.26).clamp(0.0, 1.0);
                c = mix([0.36, 0.67, 0.42], [0.18, 0.46, 0.30], shade);
            }
            pixels.extend_from_slice(&[
                (c[0] * 255.0).round() as u8,
                (c[1] * 255.0).round() as u8,
                (c[2] * 255.0).round() as u8,
                255,
            ]);
        }
    }
    RgbaImage {
        width,
        height,
        pixels,
    }
}

/// A media source that serves only the sample picture, as a PNG.
#[derive(Debug, Clone, Copy, Default)]
pub struct SampleMedia;

impl MediaSource for SampleMedia {
    fn get(&self, src: &str) -> MediaFetch {
        if src != SAMPLE_PICTURE_KEY {
            return MediaFetch::Missing;
        }
        match encode_png(&sample_picture(300, 200)) {
            Ok(bytes) => MediaFetch::Ready(std::sync::Arc::from(bytes)),
            Err(_) => MediaFetch::Missing,
        }
    }
}
