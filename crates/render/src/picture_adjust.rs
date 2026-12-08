//! Brightness, contrast and recolour for decoded pictures (L3).
//!
//! The pass runs once, on the decoded pixels, before the texture is uploaded.
//! The texture cache keys the result by the quantised adjustment
//! ([`PixelAdjust`]), so the pixels are made once and not on every frame, and the
//! editor, the web player and a published course all show the same picture.
//! Plain integer and float maths only: no threads, no files, safe on wasm.

use coursecraft_course::{PictureAdjust, Recolor};

/// Recolour mode with its colour already resolved to bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PixelRecolor {
    /// Keep the picture's colours.
    None,
    /// Shades of grey.
    Greyscale,
    /// Warm brown tones.
    Sepia,
    /// Pale, low-contrast version of the picture.
    Washout,
    /// Dark tones, the colour itself, then light tones tinted by it.
    Duotone([u8; 3]),
}

/// A picture adjustment rounded to whole percents, small enough to be a cache
/// key. Never the identity: [`PixelAdjust::from_model`] returns `None` for that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PixelAdjust {
    /// Brightness in percent, `-100..=100`.
    pub brightness: i8,
    /// Contrast in percent, `-100..=100`.
    pub contrast: i8,
    /// How colours are changed after brightness and contrast.
    pub recolor: PixelRecolor,
}

impl PixelAdjust {
    /// Round a model adjustment to whole percents. `None` when nothing would
    /// change (so the plain picture is drawn and no extra texture is made).
    #[must_use]
    pub fn from_model(adjust: &PictureAdjust) -> Option<Self> {
        let percent = |value: f32| -> i8 {
            if value.is_finite() {
                (value.clamp(-1.0, 1.0) * 100.0).round() as i8
            } else {
                0
            }
        };
        let recolor = match &adjust.recolor {
            Recolor::None => PixelRecolor::None,
            Recolor::Greyscale => PixelRecolor::Greyscale,
            Recolor::Sepia => PixelRecolor::Sepia,
            Recolor::Washout => PixelRecolor::Washout,
            Recolor::Duotone { color } => match crate::color::parse_color(color) {
                Some(c) => PixelRecolor::Duotone([c.r(), c.g(), c.b()]),
                None => PixelRecolor::None,
            },
        };
        let out = Self {
            brightness: percent(adjust.brightness),
            contrast: percent(adjust.contrast),
            recolor,
        };
        (!out.is_identity()).then_some(out)
    }

    /// Whether applying this changes nothing.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.brightness == 0 && self.contrast == 0 && self.recolor == PixelRecolor::None
    }

    /// A stable 64-bit digest, used in the texture cache's content key.
    #[must_use]
    pub fn digest(&self) -> u64 {
        // FNV-1a over the fields; never 0, which means "no adjustment".
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |byte: u8| {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        };
        mix(self.brightness as u8);
        mix(self.contrast as u8);
        match self.recolor {
            PixelRecolor::None => mix(0),
            PixelRecolor::Greyscale => mix(1),
            PixelRecolor::Sepia => mix(2),
            PixelRecolor::Washout => mix(3),
            PixelRecolor::Duotone(rgb) => {
                mix(4);
                rgb.iter().for_each(|b| mix(*b));
            }
        }
        hash | 1
    }

    /// The suffix that makes a cache key for this adjustment of one source.
    #[must_use]
    pub fn key_suffix(&self) -> String {
        format!("\u{1}adj{:016x}", self.digest())
    }
}

/// Lookup table for brightness and contrast, one byte in, one byte out.
///
/// Contrast turns the value around the middle grey (factor `1 + 3c` for more,
/// `1 + c` for less), then brightness adds its fraction.
fn tone_table(brightness: i8, contrast: i8) -> [u8; 256] {
    let b = f32::from(brightness) / 100.0;
    let c = f32::from(contrast) / 100.0;
    let factor = if c >= 0.0 { 1.0 + 3.0 * c } else { 1.0 + c };
    let mut table = [0u8; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let v = i as f32 / 255.0;
        let out = (v - 0.5) * factor + 0.5 + b;
        *slot = (out.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    table
}

fn luma(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn to_byte(v: f32) -> u8 {
    (v.clamp(0.0, 255.0)).round() as u8
}

/// Three-point ramp for a duotone: dark, the colour, light.
fn duotone_color(l: f32, rgb: [u8; 3]) -> [f32; 3] {
    let colour = rgb.map(f32::from);
    let dark = colour.map(|c| c * 0.15);
    let light = colour.map(|c| c + (255.0 - c) * 0.85);
    let (from, to, t) = if l < 0.5 {
        (dark, colour, l * 2.0)
    } else {
        (colour, light, (l - 0.5) * 2.0)
    };
    [
        from[0] + (to[0] - from[0]) * t,
        from[1] + (to[1] - from[1]) * t,
        from[2] + (to[2] - from[2]) * t,
    ]
}

/// Apply `adjust` to unmultiplied RGBA bytes in place. Alpha is left alone; a
/// buffer that is not a whole number of pixels leaves its last bytes as they are.
pub fn apply(pixels: &mut [u8], adjust: &PixelAdjust) {
    let table = tone_table(adjust.brightness, adjust.contrast);
    let (chunks, _) = pixels.as_chunks_mut::<4>();
    for px in chunks {
        let r = table[usize::from(px[0])];
        let g = table[usize::from(px[1])];
        let b = table[usize::from(px[2])];
        let (r, g, b) = match adjust.recolor {
            PixelRecolor::None => (r, g, b),
            PixelRecolor::Greyscale => {
                let l = to_byte(luma(f32::from(r), f32::from(g), f32::from(b)));
                (l, l, l)
            }
            PixelRecolor::Sepia => {
                let (rf, gf, bf) = (f32::from(r), f32::from(g), f32::from(b));
                (
                    to_byte(0.393 * rf + 0.769 * gf + 0.189 * bf),
                    to_byte(0.349 * rf + 0.686 * gf + 0.168 * bf),
                    to_byte(0.272 * rf + 0.534 * gf + 0.131 * bf),
                )
            }
            PixelRecolor::Washout => (
                to_byte(153.0 + f32::from(r) * 0.4),
                to_byte(153.0 + f32::from(g) * 0.4),
                to_byte(153.0 + f32::from(b) * 0.4),
            ),
            PixelRecolor::Duotone(rgb) => {
                let l = luma(f32::from(r), f32::from(g), f32::from(b)) / 255.0;
                let [dr, dg, db] = duotone_color(l, rgb);
                (to_byte(dr), to_byte(dg), to_byte(db))
            }
        };
        px[0] = r;
        px[1] = g;
        px[2] = b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_course::Color;

    /// Black, white, mid grey, red; the last has half alpha.
    fn sample() -> Vec<u8> {
        vec![
            0, 0, 0, 255, //
            255, 255, 255, 255, //
            128, 128, 128, 255, //
            255, 0, 0, 128,
        ]
    }

    fn model(brightness: f32, contrast: f32, recolor: Recolor) -> PictureAdjust {
        PictureAdjust {
            brightness,
            contrast,
            recolor,
        }
    }

    fn run(adjust: &PictureAdjust) -> Vec<u8> {
        let mut px = sample();
        if let Some(a) = PixelAdjust::from_model(adjust) {
            apply(&mut px, &a);
        }
        px
    }

    #[test]
    fn neutral_adjustment_is_not_applied() {
        assert!(PixelAdjust::from_model(&PictureAdjust::default()).is_none());
        assert!(PixelAdjust::from_model(&model(0.004, -0.004, Recolor::None)).is_none());
        assert_eq!(run(&PictureAdjust::default()), sample());
    }

    #[test]
    fn brightness_adds_and_clamps() {
        let up = run(&model(0.4, 0.0, Recolor::None));
        assert_eq!(&up[0..4], &[102, 102, 102, 255]);
        assert_eq!(&up[4..8], &[255, 255, 255, 255]);
        let down = run(&model(-0.4, 0.0, Recolor::None));
        assert_eq!(&down[0..4], &[0, 0, 0, 255]);
        assert_eq!(&down[4..8], &[153, 153, 153, 255]);
    }

    #[test]
    fn contrast_spreads_around_the_middle() {
        let more = run(&model(0.0, 0.5, Recolor::None));
        // Factor 2.5: black and white stay clamped, mid grey stays near the middle.
        assert_eq!(&more[0..3], &[0, 0, 0]);
        assert_eq!(&more[4..7], &[255, 255, 255]);
        assert!((i32::from(more[8]) - 128).abs() <= 2);
        let less = run(&model(0.0, -0.5, Recolor::None));
        // Factor 0.5: black rises to a quarter, white falls to three quarters.
        assert!((i32::from(less[0]) - 64).abs() <= 1);
        assert!((i32::from(less[4]) - 191).abs() <= 1);
        let flat = run(&model(0.0, -1.0, Recolor::None));
        assert!(flat[0..3].iter().all(|v| (i32::from(*v) - 128).abs() <= 1));
    }

    #[test]
    fn greyscale_makes_equal_channels_and_keeps_alpha() {
        let out = run(&model(0.0, 0.0, Recolor::Greyscale));
        assert_eq!(out[12], out[13]);
        assert_eq!(out[13], out[14]);
        // Red keeps its luma weight (0.2126 * 255, about 54).
        assert_eq!(out[12], 54);
        assert_eq!(out[15], 128);
        assert_eq!(&out[4..8], &[255, 255, 255, 255]);
    }

    #[test]
    fn sepia_is_warm() {
        let out = run(&model(0.0, 0.0, Recolor::Sepia));
        // White becomes the matrix row sums, clamped: a cream colour.
        assert_eq!(&out[4..8], &[255, 255, 239, 255]);
        assert!(out[8] > out[9] && out[9] > out[10], "mid grey turns brown");
    }

    #[test]
    fn washout_is_pale() {
        let out = run(&model(0.0, 0.0, Recolor::Washout));
        assert_eq!(&out[0..4], &[153, 153, 153, 255]);
        assert_eq!(&out[4..8], &[255, 255, 255, 255]);
        assert!(
            out.chunks(4)
                .all(|p| p[0] >= 153 && p[1] >= 153 && p[2] >= 153)
        );
    }

    #[test]
    fn duotone_runs_dark_to_colour_to_light() {
        let color = Color("#3366CC".to_string());
        let out = run(&model(0.0, 0.0, Recolor::Duotone { color }));
        // Black becomes 15 % of the colour; white becomes the colour mostly lightened.
        assert_eq!(&out[0..4], &[8, 15, 31, 255]);
        assert_eq!(&out[4..8], &[224, 232, 247, 255]);
        // Mid grey is close to the colour itself.
        assert!((i32::from(out[8]) - 51).abs() <= 4);
        assert!((i32::from(out[10]) - 204).abs() <= 6);
    }

    #[test]
    fn duotone_with_a_bad_colour_does_nothing() {
        let color = Color("not a colour".to_string());
        assert!(PixelAdjust::from_model(&model(0.0, 0.0, Recolor::Duotone { color })).is_none());
    }

    #[test]
    fn quantises_to_whole_percents_and_survives_hostile_numbers() {
        let a = PixelAdjust::from_model(&model(0.2049, 0.0, Recolor::None)).expect("adjust");
        let b = PixelAdjust::from_model(&model(0.2051, 0.0, Recolor::None)).expect("adjust");
        assert_eq!(a.brightness, 20);
        assert_eq!(b.brightness, 21);
        assert_ne!(a.key_suffix(), b.key_suffix());
        let c = PixelAdjust::from_model(&model(0.204, 0.0, Recolor::None)).expect("adjust");
        assert_eq!(a.key_suffix(), c.key_suffix());
        // Not-a-number and infinity count as zero; huge numbers are capped.
        assert!(PixelAdjust::from_model(&model(f32::NAN, f32::INFINITY, Recolor::None)).is_none());
        let wild = PixelAdjust::from_model(&model(1e30, -1e30, Recolor::None)).expect("wild");
        assert_eq!((wild.brightness, wild.contrast), (100, -100));
    }

    #[test]
    fn partial_pixel_buffers_do_not_panic() {
        let mut px = vec![10, 20, 30, 255, 1, 2];
        let a = PixelAdjust::from_model(&model(0.5, 0.0, Recolor::None)).expect("adjust");
        apply(&mut px, &a);
        assert_eq!(&px[4..], &[1, 2]);
    }
}
