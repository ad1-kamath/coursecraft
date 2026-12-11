//! Y'CbCr to RGBA8 for decoded pictures, RGBA8 to I420 for the encoder, and RGBA downscaling.
//!
//! The Y'CbCr to RGBA conversion is adapted from DeckCraft's `deckcraft-media`
//! (<https://github.com/storytold/deckcraft>, MIT OR Apache-2.0).

/// Y'CbCr matrix (ISO/IEC 23091-2 MatrixCoefficients).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Matrix {
    Bt601,
    Bt709,
    Bt2020,
}

impl Matrix {
    /// From a `matrix_coefficients` code; unspecified codes pick by picture height (SD is 601).
    pub(crate) fn from_code(code: u8, height: u32) -> Matrix {
        match code {
            1 => Matrix::Bt709,
            5 | 6 => Matrix::Bt601,
            9 | 10 => Matrix::Bt2020,
            _ if height <= 576 => Matrix::Bt601,
            _ => Matrix::Bt709,
        }
    }

    /// (Kr, Kb).
    fn k(self) -> (f32, f32) {
        match self {
            Matrix::Bt601 => (0.299, 0.114),
            Matrix::Bt709 => (0.2126, 0.0722),
            Matrix::Bt2020 => (0.2627, 0.0593),
        }
    }
}

/// Borrowed planes of one picture. Chroma planes are `width >> sx` (rounded up) wide.
pub(crate) struct Planes<'a, T> {
    pub y: &'a [T],
    pub u: &'a [T],
    pub v: &'a [T],
    pub y_stride: usize,
    pub c_stride: usize,
    pub width: usize,
    pub height: usize,
    /// Chroma subsampling shifts (1 = halved).
    pub sx: u32,
    pub sy: u32,
    /// Bits per sample, 8 to 16.
    pub bits: u32,
    /// No chroma: grey.
    pub mono: bool,
}

/// Precomputed 16-bit fixed-point Y'CbCr -> RGBA8 coefficients for 8-bit planes.
#[derive(Clone, Copy)]
struct YuvCoeffs {
    y_off: i32,
    cy: i32,
    c_cr_r: i32,
    c_cb_g: i32,
    c_cr_g: i32,
    c_cb_b: i32,
}

impl YuvCoeffs {
    const SHIFT: i32 = 16;
    const HALF: i32 = 1 << (Self::SHIFT - 1);

    fn new(m: Matrix, full_range: bool) -> Self {
        let (kr, kb) = m.k();
        let kg = 1.0 - kr - kb;
        let (y_off, y_mul, c_mul) = if full_range {
            (0, 1.0 / 255.0, 1.0 / 255.0)
        } else {
            (16, 1.0 / 219.0, 1.0 / 224.0)
        };
        let scale = f64::from(1 << Self::SHIFT);
        let cr_r = 2.0 * (1.0 - f64::from(kr));
        let cb_b = 2.0 * (1.0 - f64::from(kb));
        let cb_g = -2.0 * f64::from(kb) * (1.0 - f64::from(kb)) / f64::from(kg);
        let cr_g = -2.0 * f64::from(kr) * (1.0 - f64::from(kr)) / f64::from(kg);
        Self {
            y_off,
            cy: (255.0 * y_mul * scale).round() as i32,
            c_cr_r: (255.0 * c_mul * cr_r * scale).round() as i32,
            c_cb_g: (255.0 * c_mul * cb_g * scale).round() as i32,
            c_cr_g: (255.0 * c_mul * cr_g * scale).round() as i32,
            c_cb_b: (255.0 * c_mul * cb_b * scale).round() as i32,
        }
    }

    #[inline(always)]
    fn px(self, yv: i32, uv: i32, vv: i32) -> [u8; 4] {
        let yy = self.cy * (yv - self.y_off) + Self::HALF;
        let r = ((yy + self.c_cr_r * vv) >> Self::SHIFT).clamp(0, 255) as u8;
        let g = ((yy + self.c_cb_g * uv + self.c_cr_g * vv) >> Self::SHIFT).clamp(0, 255) as u8;
        let b = ((yy + self.c_cb_b * uv) >> Self::SHIFT).clamp(0, 255) as u8;
        [r, g, b, 255]
    }
}

/// Convert 8-bit planes to tightly packed RGBA8 using fixed-point integer math.
/// Returns `None` if planes are shorter than required for `width`x`height`.
fn try_to_rgba_u8(p: &Planes<u8>, m: Matrix, full_range: bool) -> Option<Vec<u8>> {
    if p.width == 0 || p.height == 0 {
        return Some(Vec::new());
    }
    let y_need = (p.height - 1)
        .checked_mul(p.y_stride)?
        .checked_add(p.width)?;
    if p.y.len() < y_need {
        return None;
    }
    if !p.mono {
        let cw = ((p.width - 1) >> p.sx) + 1;
        let ch = ((p.height - 1) >> p.sy) + 1;
        let c_need = (ch - 1).checked_mul(p.c_stride)?.checked_add(cw)?;
        if p.u.len() < c_need || p.v.len() < c_need {
            return None;
        }
    }

    let w = p.width;
    let row_bytes = w.checked_mul(4)?;
    let out_len = row_bytes.checked_mul(p.height)?;
    let c = YuvCoeffs::new(m, full_range);
    let mut out = vec![0u8; out_len];

    for (row, line) in out.chunks_exact_mut(row_bytes).enumerate() {
        let y_off = row * p.y_stride;
        let y_row = &p.y[y_off..y_off + w];
        let dst = line.as_chunks_mut::<4>().0;
        if p.mono {
            for (o, &yv) in dst.iter_mut().zip(y_row) {
                let g = ((c.cy * (i32::from(yv) - c.y_off) + YuvCoeffs::HALF) >> YuvCoeffs::SHIFT)
                    .clamp(0, 255) as u8;
                *o = [g, g, g, 255];
            }
            continue;
        }
        let cw = ((w - 1) >> p.sx) + 1;
        let c_off = (row >> p.sy) * p.c_stride;
        let u_row = &p.u[c_off..c_off + cw];
        let v_row = &p.v[c_off..c_off + cw];
        if p.sx == 1 {
            let pairs = w / 2;
            for col in 0..pairs {
                let uv = i32::from(u_row[col]) - 128;
                let vv = i32::from(v_row[col]) - 128;
                let dr = c.c_cr_r * vv;
                let dg = c.c_cb_g * uv + c.c_cr_g * vv;
                let db = c.c_cb_b * uv;

                let yy0 = c.cy * (i32::from(y_row[col * 2]) - c.y_off) + YuvCoeffs::HALF;
                dst[col * 2] = [
                    ((yy0 + dr) >> YuvCoeffs::SHIFT).clamp(0, 255) as u8,
                    ((yy0 + dg) >> YuvCoeffs::SHIFT).clamp(0, 255) as u8,
                    ((yy0 + db) >> YuvCoeffs::SHIFT).clamp(0, 255) as u8,
                    255,
                ];

                let yy1 = c.cy * (i32::from(y_row[col * 2 + 1]) - c.y_off) + YuvCoeffs::HALF;
                dst[col * 2 + 1] = [
                    ((yy1 + dr) >> YuvCoeffs::SHIFT).clamp(0, 255) as u8,
                    ((yy1 + dg) >> YuvCoeffs::SHIFT).clamp(0, 255) as u8,
                    ((yy1 + db) >> YuvCoeffs::SHIFT).clamp(0, 255) as u8,
                    255,
                ];
            }
            if w % 2 == 1 {
                let col = w - 1;
                dst[col] = c.px(
                    i32::from(y_row[col]),
                    i32::from(u_row[pairs]) - 128,
                    i32::from(v_row[pairs]) - 128,
                );
            }
        } else if p.sx == 0 {
            for col in 0..w {
                dst[col] = c.px(
                    i32::from(y_row[col]),
                    i32::from(u_row[col]) - 128,
                    i32::from(v_row[col]) - 128,
                );
            }
        } else {
            for col in 0..w {
                let ci = col >> p.sx;
                dst[col] = c.px(
                    i32::from(y_row[col]),
                    i32::from(u_row[ci]) - 128,
                    i32::from(v_row[ci]) - 128,
                );
            }
        }
    }
    Some(out)
}

/// Generic float fallback for 10/12-bit or short/hostile planes.
fn to_rgba_generic<T: Copy + Into<u32>>(p: &Planes<T>, m: Matrix, full_range: bool) -> Vec<u8> {
    let bits = p.bits.clamp(8, 16);
    let (kr, kb) = m.k();
    let kg = 1.0 - kr - kb;
    let max = ((1u32 << bits) - 1) as f32;
    let scale = (1u32 << (bits - 8)) as f32;
    // Normalised luma and chroma: Y in 0..1, Cb and Cr in -0.5..0.5.
    let (y_off, y_mul, c_mul) = if full_range {
        (0.0, 1.0 / max, 1.0 / max)
    } else {
        (16.0 * scale, 1.0 / (219.0 * scale), 1.0 / (224.0 * scale))
    };
    let mid = 1u32 << (bits - 1);
    let cr_r = 2.0 * (1.0 - kr);
    let cb_b = 2.0 * (1.0 - kb);
    let cb_g = -2.0 * kb * (1.0 - kb) / kg;
    let cr_g = -2.0 * kr * (1.0 - kr) / kg;
    let px = |v: f32| (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    let mut out = vec![0u8; p.width.saturating_mul(p.height).saturating_mul(4)];
    for (row, line) in out.chunks_exact_mut(p.width.max(1) * 4).enumerate() {
        let yrow = row.saturating_mul(p.y_stride);
        let crow = (row >> p.sy).saturating_mul(p.c_stride);
        for (col, o) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let yv: u32 = p.y.get(yrow + col).copied().map(Into::into).unwrap_or(0);
            let yn = (yv as f32 - y_off) * y_mul;
            let (cb, cr) = if p.mono {
                (0.0, 0.0)
            } else {
                let ci = crow + (col >> p.sx);
                let u: u32 = p.u.get(ci).copied().map(Into::into).unwrap_or(mid);
                let v: u32 = p.v.get(ci).copied().map(Into::into).unwrap_or(mid);
                (
                    (u as f32 - mid as f32) * c_mul,
                    (v as f32 - mid as f32) * c_mul,
                )
            };
            o[0] = px(yn + cr_r * cr);
            o[1] = px(yn + cb_g * cb + cr_g * cr);
            o[2] = px(yn + cb_b * cb);
            o[3] = 255;
        }
    }
    out
}

/// Convert to tightly packed, opaque RGBA8. Short planes read as black (or neutral chroma).
pub(crate) fn to_rgba<T: Copy + Into<u32>>(p: &Planes<T>, m: Matrix, full_range: bool) -> Vec<u8> {
    to_rgba_generic(p, m, full_range)
}

/// Fast 8-bit entry point for `Planes<u8>`, falling back to generic on short planes.
pub(crate) fn to_rgba_u8(p: &Planes<u8>, m: Matrix, full_range: bool) -> Vec<u8> {
    if p.bits == 8
        && let Some(out) = try_to_rgba_u8(p, m, full_range)
    {
        return out;
    }
    to_rgba_generic(p, m, full_range)
}

/// Convert and directly downscale 8-bit planes to `dw`x`dh` RGBA8 without allocating a
/// full-resolution RGBA buffer. Falls back to `to_rgba_u8` + `downscale` if planes are short or
/// not strictly downscaling.
pub(crate) fn to_rgba_u8_scaled(
    p: &Planes<u8>,
    m: Matrix,
    full_range: bool,
    dw: usize,
    dh: usize,
) -> Vec<u8> {
    if (dw == p.width && dh == p.height) || dw == 0 || dh == 0 || dw > p.width || dh > p.height {
        let rgba = to_rgba_u8(p, m, full_range);
        return downscale(rgba, p.width, p.height, dw, dh);
    }
    if p.bits != 8 {
        let rgba = to_rgba_generic(p, m, full_range);
        return downscale(rgba, p.width, p.height, dw, dh);
    }
    let Some(out) = try_to_rgba_u8_scaled(p, m, full_range, dw, dh) else {
        let rgba = to_rgba_generic(p, m, full_range);
        return downscale(rgba, p.width, p.height, dw, dh);
    };
    out
}

fn try_to_rgba_u8_scaled(
    p: &Planes<u8>,
    m: Matrix,
    full_range: bool,
    dw: usize,
    dh: usize,
) -> Option<Vec<u8>> {
    let sw = p.width;
    let sh = p.height;
    let y_need = (sh - 1).checked_mul(p.y_stride)?.checked_add(sw)?;
    if p.y.len() < y_need {
        return None;
    }
    if !p.mono {
        let cw = ((sw - 1) >> p.sx) + 1;
        let ch = ((sh - 1) >> p.sy) + 1;
        let c_need = (ch - 1).checked_mul(p.c_stride)?.checked_add(cw)?;
        if p.u.len() < c_need || p.v.len() < c_need {
            return None;
        }
    }

    let row_bytes = dw.checked_mul(4)?;
    let out_len = row_bytes.checked_mul(dh)?;
    let c = YuvCoeffs::new(m, full_range);
    let mut out = vec![0u8; out_len];
    let spans: Vec<(usize, usize)> = (0..dw)
        .map(|dx| {
            let x0 = dx * sw / dw;
            let x1 = ((dx + 1) * sw / dw).max(x0 + 1).min(sw);
            (x0, x1)
        })
        .collect();

    for (dy, line) in out.chunks_exact_mut(row_bytes).enumerate() {
        let y0 = dy * sh / dh;
        let y1 = ((dy + 1) * sh / dh).max(y0 + 1).min(sh);
        let dst = line.as_chunks_mut::<4>().0;
        for (dx, &(x0, x1)) in spans.iter().enumerate() {
            let mut sum_y = 0u64;
            let mut sum_u = 0u64;
            let mut sum_v = 0u64;
            for y in y0..y1 {
                let y_row = &p.y[y * p.y_stride..y * p.y_stride + sw];
                if p.mono {
                    for &yv in &y_row[x0..x1] {
                        sum_y += u64::from(yv);
                    }
                } else {
                    let c_off = (y >> p.sy) * p.c_stride;
                    for (x, &yv) in (x0..x1).zip(&y_row[x0..x1]) {
                        sum_y += u64::from(yv);
                        let ci = c_off + (x >> p.sx);
                        sum_u += u64::from(p.u[ci]);
                        sum_v += u64::from(p.v[ci]);
                    }
                }
            }
            let n = ((y1 - y0) as u64).saturating_mul((x1 - x0) as u64).max(1);
            let avg_y = ((sum_y + n / 2) / n) as i32;
            if p.mono {
                let g = ((c.cy * (avg_y - c.y_off) + YuvCoeffs::HALF) >> YuvCoeffs::SHIFT)
                    .clamp(0, 255) as u8;
                dst[dx] = [g, g, g, 255];
            } else {
                let avg_u = ((sum_u + n / 2) / n) as i32 - 128;
                let avg_v = ((sum_v + n / 2) / n) as i32 - 128;
                dst[dx] = c.px(avg_y, avg_u, avg_v);
            }
        }
    }
    Some(out)
}

/// Convert generic (10/12-bit) planes and downscale to `dw`x`dh` RGBA8.
pub(crate) fn to_rgba_scaled<T: Copy + Into<u32>>(
    p: &Planes<T>,
    m: Matrix,
    full_range: bool,
    dw: usize,
    dh: usize,
) -> Vec<u8> {
    let rgba = to_rgba(p, m, full_range);
    downscale(rgba, p.width, p.height, dw, dh)
}

/// Resize tightly packed RGBA8 from `sw`x`sh` to `dw`x`dh` by averaging the source pixels each
/// destination pixel covers (an axis that grows repeats pixels). The same size, an empty target
/// or a short input returns the input unchanged.
pub(crate) fn downscale(rgba: Vec<u8>, sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    if (dw == sw && dh == sh) || dw == 0 || dh == 0 || rgba.len() < sw * sh * 4 {
        return rgba;
    }
    let mut out = vec![0u8; dw * dh * 4];
    // Source column span of each destination column, computed once.
    let spans: Vec<(usize, usize)> = (0..dw)
        .map(|dx| {
            let x0 = dx * sw / dw;
            let x1 = ((dx + 1) * sw / dw).max(x0 + 1).min(sw);
            (x0, x1)
        })
        .collect();
    for dy in 0..dh {
        let y0 = dy * sh / dh;
        let y1 = ((dy + 1) * sh / dh).max(y0 + 1).min(sh);
        for (dx, &(x0, x1)) in spans.iter().enumerate() {
            let mut sum = [0u32; 3];
            let mut n = 0u32;
            for y in y0..y1 {
                let row = y * sw * 4;
                for x in x0..x1 {
                    let i = row + x * 4;
                    if let Some(p) = rgba.get(i..i + 3) {
                        sum[0] += u32::from(p[0]);
                        sum[1] += u32::from(p[1]);
                        sum[2] += u32::from(p[2]);
                        n += 1;
                    }
                }
            }
            let n = n.max(1);
            let o = (dy * dw + dx) * 4;
            if let Some(d) = out.get_mut(o..o + 4) {
                d[0] = ((sum[0] + n / 2) / n) as u8;
                d[1] = ((sum[1] + n / 2) / n) as u8;
                d[2] = ((sum[2] + n / 2) / n) as u8;
                d[3] = 255;
            }
        }
    }
    out
}

/// RGBA8 to planar I420 (BT.709, limited range), chroma averaged over each 2x2 block. `width`
/// and `height` are even. Returns (Y, Cb, Cr).
pub(crate) fn rgba_to_i420(
    rgba: &[u8],
    width: usize,
    height: usize,
) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    // 16-bit fixed-point BT.709 limited-range coefficients.
    const KY_R: i32 = 11_966; // (219/255) * 0.2126 * 65536
    const KY_G: i32 = 40_254; // (219/255) * 0.7152 * 65536
    const KY_B: i32 = 4_064; // (219/255) * 0.0722 * 65536
    const Y_BIAS: i32 = (16 << 16) + 32_768;

    // Chroma over 2x2 sum (0..=1020): 224 * cb_or_cr * 65536 / 1020.
    const KCB_R: i32 = -1_649;
    const KCB_G: i32 = -5_548;
    const KCB_B: i32 = 7_196;
    const KCR_R: i32 = 7_196;
    const KCR_G: i32 = -6_537;
    const KCR_B: i32 = -660;
    const C_BIAS: i32 = (128 << 16) + 32_768;

    #[inline(always)]
    fn luma_u8(r: i32, g: i32, b: i32) -> u8 {
        ((Y_BIAS + KY_R * r + KY_G * g + KY_B * b) >> 16).clamp(0, 255) as u8
    }

    let n_pixels = width.saturating_mul(height);
    let mut y_plane = vec![0u8; n_pixels];
    let (cw, ch) = (width / 2, height / 2);
    let mut u_plane = vec![128u8; cw * ch];
    let mut v_plane = vec![128u8; cw * ch];

    if rgba.len() < n_pixels.saturating_mul(4) {
        // Safe fallback for short buffers.
        let at = |x: usize, y: usize| -> (i32, i32, i32) {
            let i = (y * width + x) * 4;
            match rgba.get(i..i + 3) {
                Some(p) => (i32::from(p[0]), i32::from(p[1]), i32::from(p[2])),
                None => (0, 0, 0),
            }
        };
        for y in 0..height {
            for x in 0..width {
                let (r, g, b) = at(x, y);
                y_plane[y * width + x] = luma_u8(r, g, b);
            }
        }
        for cy in 0..ch {
            for cx in 0..cw {
                let p00 = at(cx * 2, cy * 2);
                let p01 = at(cx * 2 + 1, cy * 2);
                let p10 = at(cx * 2, cy * 2 + 1);
                let p11 = at(cx * 2 + 1, cy * 2 + 1);
                let rs = p00.0 + p01.0 + p10.0 + p11.0;
                let gs = p00.1 + p01.1 + p10.1 + p11.1;
                let bs = p00.2 + p01.2 + p10.2 + p11.2;
                u_plane[cy * cw + cx] =
                    ((C_BIAS + KCB_R * rs + KCB_G * gs + KCB_B * bs) >> 16).clamp(0, 255) as u8;
                v_plane[cy * cw + cx] =
                    ((C_BIAS + KCR_R * rs + KCR_G * gs + KCR_B * bs) >> 16).clamp(0, 255) as u8;
            }
        }
        return (y_plane, u_plane, v_plane);
    }

    let row_bytes = width * 4;
    for cy in 0..ch {
        let y0 = cy * 2;
        let y1 = y0 + 1;
        let src0 = &rgba[y0 * row_bytes..(y0 + 1) * row_bytes];
        let src1 = &rgba[y1 * row_bytes..(y1 + 1) * row_bytes];
        let (dst_y0, dst_y1) = y_plane[y0 * width..(y1 + 1) * width].split_at_mut(width);
        let dst_u = &mut u_plane[cy * cw..(cy + 1) * cw];
        let dst_v = &mut v_plane[cy * cw..(cy + 1) * cw];

        let px0 = src0.as_chunks::<4>().0;
        let px1 = src1.as_chunks::<4>().0;
        for cx in 0..cw {
            let x0 = cx * 2;
            let x1 = x0 + 1;
            let (r00, g00, b00) = (
                i32::from(px0[x0][0]),
                i32::from(px0[x0][1]),
                i32::from(px0[x0][2]),
            );
            let (r01, g01, b01) = (
                i32::from(px0[x1][0]),
                i32::from(px0[x1][1]),
                i32::from(px0[x1][2]),
            );
            let (r10, g10, b10) = (
                i32::from(px1[x0][0]),
                i32::from(px1[x0][1]),
                i32::from(px1[x0][2]),
            );
            let (r11, g11, b11) = (
                i32::from(px1[x1][0]),
                i32::from(px1[x1][1]),
                i32::from(px1[x1][2]),
            );

            dst_y0[x0] = luma_u8(r00, g00, b00);
            dst_y0[x1] = luma_u8(r01, g01, b01);
            dst_y1[x0] = luma_u8(r10, g10, b10);
            dst_y1[x1] = luma_u8(r11, g11, b11);

            let rs = r00 + r01 + r10 + r11;
            let gs = g00 + g01 + g10 + g11;
            let bs = b00 + b01 + b10 + b11;
            dst_u[cx] = ((C_BIAS + KCB_R * rs + KCB_G * gs + KCB_B * bs) >> 16).clamp(0, 255) as u8;
            dst_v[cx] = ((C_BIAS + KCR_R * rs + KCR_G * gs + KCR_B * bs) >> 16).clamp(0, 255) as u8;
        }
        if width % 2 == 1 {
            let x = width - 1;
            dst_y0[x] = luma_u8(
                i32::from(px0[x][0]),
                i32::from(px0[x][1]),
                i32::from(px0[x][2]),
            );
            dst_y1[x] = luma_u8(
                i32::from(px1[x][0]),
                i32::from(px1[x][1]),
                i32::from(px1[x][2]),
            );
        }
    }
    if height % 2 == 1 {
        let y = height - 1;
        let src = &rgba[y * row_bytes..(y + 1) * row_bytes];
        let dst_y = &mut y_plane[y * width..(y + 1) * width];
        for (o, p) in dst_y.iter_mut().zip(src.as_chunks::<4>().0) {
            *o = luma_u8(i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
        }
    }
    (y_plane, u_plane, v_plane)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(y: u8, u: u8, v: u8, full: bool) -> [u8; 4] {
        let p = Planes {
            y: &[y],
            u: &[u],
            v: &[v],
            y_stride: 1,
            c_stride: 1,
            width: 1,
            height: 1,
            sx: 0,
            sy: 0,
            bits: 8,
            mono: false,
        };
        let o = to_rgba(&p, Matrix::Bt709, full);
        [o[0], o[1], o[2], o[3]]
    }

    #[test]
    fn limited_range_black_white_and_red() {
        assert_eq!(one(16, 128, 128, false), [0, 0, 0, 255]);
        assert_eq!(one(235, 128, 128, false), [255, 255, 255, 255]);
        // BT.709 red: Y 63, Cb 102, Cr 240.
        let r = one(63, 102, 240, false);
        assert!(r[0] > 250 && r[1] < 5 && r[2] < 5, "{r:?}");
    }

    #[test]
    fn full_range_grey() {
        assert_eq!(one(128, 128, 128, true), [128, 128, 128, 255]);
    }

    #[test]
    fn ten_bit_white() {
        let y = [940u16];
        let c = [512u16];
        let p = Planes {
            y: &y,
            u: &c,
            v: &c,
            y_stride: 1,
            c_stride: 1,
            width: 1,
            height: 1,
            sx: 0,
            sy: 0,
            bits: 10,
            mono: false,
        };
        assert_eq!(to_rgba(&p, Matrix::Bt709, false), vec![255, 255, 255, 255]);
    }

    #[test]
    fn right_half_of_a_subsampled_row_keeps_its_colour() {
        // 8 pixels wide, chroma halved: the right half is saturated red.
        let y = [81u8; 8];
        let u = [128u8, 128, 90, 90];
        let v = [128u8, 128, 240, 240];
        let p = Planes {
            y: &y,
            u: &u,
            v: &v,
            y_stride: 8,
            c_stride: 4,
            width: 8,
            height: 1,
            sx: 1,
            sy: 1,
            bits: 8,
            mono: false,
        };
        let o = to_rgba(&p, Matrix::Bt709, false);
        assert_eq!(o[0], o[1], "left half is grey");
        assert!(o[7 * 4] > 200 && o[7 * 4 + 1] < 110, "right half is red");
    }

    #[test]
    fn downscale_averages_blocks() {
        let mut src = vec![0u8; 4 * 2 * 4];
        for (i, px) in src.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = if i % 2 == 0 { 0 } else { 200 };
            px.copy_from_slice(&[v, v, v, 255]);
        }
        let out = downscale(src, 4, 2, 2, 1);
        assert_eq!(out, vec![100, 100, 100, 255, 100, 100, 100, 255]);
    }

    #[test]
    fn i420_round_trips_a_solid_colour() {
        let rgba: Vec<u8> = [200u8, 40, 60, 255].repeat(16);
        let (y, u, v) = rgba_to_i420(&rgba, 4, 4);
        let p = Planes {
            y: &y,
            u: &u,
            v: &v,
            y_stride: 4,
            c_stride: 2,
            width: 4,
            height: 4,
            sx: 1,
            sy: 1,
            bits: 8,
            mono: false,
        };
        let back = to_rgba(&p, Matrix::Bt709, false);
        for (a, b) in back[..3].iter().zip([200u8, 40, 60]) {
            assert!(a.abs_diff(b) <= 3, "{back:?}");
        }
    }

    #[test]
    fn m90_t1_yuv_integer_and_direct_downscale_within_one_per_channel() {
        let (w, h) = (17usize, 9usize);
        let cw = w.div_ceil(2);
        let ch = h.div_ceil(2);
        let y: Vec<u8> = (0..w * h).map(|i| ((i * 29 + 16) % 256) as u8).collect();
        let u: Vec<u8> = (0..cw * ch).map(|i| ((i * 37 + 64) % 256) as u8).collect();
        let v: Vec<u8> = (0..cw * ch).map(|i| ((i * 53 + 96) % 256) as u8).collect();

        for matrix in [Matrix::Bt601, Matrix::Bt709, Matrix::Bt2020] {
            for full_range in [false, true] {
                for &(sx, sy, mono) in &[(1u32, 1u32, false), (0, 0, false), (1, 1, true)] {
                    let (cur_cw, cur_c_stride) = if sx == 0 { (w, w) } else { (cw, cw) };
                    let cur_ch = if sy == 0 { h } else { ch };
                    let u_plane: Vec<u8> = (0..cur_cw * cur_ch).map(|i| u[i % u.len()]).collect();
                    let v_plane: Vec<u8> = (0..cur_cw * cur_ch).map(|i| v[i % v.len()]).collect();
                    let p = Planes {
                        y: &y,
                        u: &u_plane,
                        v: &v_plane,
                        y_stride: w,
                        c_stride: cur_c_stride,
                        width: w,
                        height: h,
                        sx,
                        sy,
                        bits: 8,
                        mono,
                    };
                    let fast = to_rgba_u8(&p, matrix, full_range);
                    let ref_rgba = to_rgba_generic(&p, matrix, full_range);
                    assert_eq!(fast.len(), ref_rgba.len());
                    for (i, (&a, &b)) in fast.iter().zip(&ref_rgba).enumerate() {
                        assert!(
                            a.abs_diff(b) <= 1,
                            "matrix={matrix:?} full={full_range} sx={sx} mono={mono} idx={i}: {a} vs {b}"
                        );
                    }
                }
            }
        }

        // Direct downscale on odd dimensions (in-gamut YUV) and safe handling of short/hostile planes.
        let y_ingamut: Vec<u8> = (0..w * h).map(|i| (80 + (i * 7) % 120) as u8).collect();
        let u_ingamut: Vec<u8> = (0..cw * ch).map(|i| (112 + (i * 5) % 32) as u8).collect();
        let v_ingamut: Vec<u8> = (0..cw * ch).map(|i| (112 + (i * 7) % 32) as u8).collect();
        let p = Planes {
            y: &y_ingamut,
            u: &u_ingamut,
            v: &v_ingamut,
            y_stride: w,
            c_stride: cw,
            width: w,
            height: h,
            sx: 1,
            sy: 1,
            bits: 8,
            mono: false,
        };
        let direct = to_rgba_u8_scaled(&p, Matrix::Bt709, false, 8, 4);
        assert_eq!(direct.len(), 8 * 4 * 4);
        let via_full = downscale(to_rgba_u8(&p, Matrix::Bt709, false), w, h, 8, 4);
        for (i, (&a, &b)) in direct.iter().zip(&via_full).enumerate() {
            assert!(
                a.abs_diff(b) <= 2,
                "direct downscale diff at {i}: {a} vs {b}"
            );
        }

        let short = Planes {
            y: &y[..10],
            u: &u[..2],
            v: &v[..2],
            y_stride: w,
            c_stride: cw,
            width: w,
            height: h,
            sx: 1,
            sy: 1,
            bits: 8,
            mono: false,
        };
        assert_eq!(
            to_rgba_u8_scaled(&short, Matrix::Bt709, false, 8, 4).len(),
            8 * 4 * 4
        );

        // Max-dimension 8192x8192 -> 1x1 downscale: block sum exceeds u32::MAX (255 * 67_108_864).
        let white_y = vec![255u8; 8192];
        let neutral_c = vec![128u8; 4096];
        let huge = Planes {
            y: &white_y,
            u: &neutral_c,
            v: &neutral_c,
            y_stride: 0,
            c_stride: 0,
            width: 8192,
            height: 8192,
            sx: 1,
            sy: 1,
            bits: 8,
            mono: false,
        };
        assert_eq!(
            to_rgba_u8_scaled(&huge, Matrix::Bt709, true, 1, 1),
            vec![255, 255, 255, 255]
        );
    }

    #[test]
    fn m90_t1_rgba_to_i420_integer_within_one_per_channel() {
        let ref_rgba_to_i420 = |rgba: &[u8], width: usize, height: usize| {
            let (kr, kb) = Matrix::Bt709.k();
            let kg = 1.0 - kr - kb;
            let at = |x: usize, y: usize| -> (f32, f32, f32) {
                let i = (y * width + x) * 4;
                (
                    f32::from(rgba[i]) / 255.0,
                    f32::from(rgba[i + 1]) / 255.0,
                    f32::from(rgba[i + 2]) / 255.0,
                )
            };
            let luma = |(r, g, b): (f32, f32, f32)| kr * r + kg * g + kb * b;
            let q = |v: f32| v.round().clamp(0.0, 255.0) as u8;
            let mut y_plane = vec![0u8; width * height];
            for y in 0..height {
                for x in 0..width {
                    y_plane[y * width + x] = q(16.0 + 219.0 * luma(at(x, y)));
                }
            }
            let (cw, ch) = (width / 2, height / 2);
            let mut u_plane = vec![128u8; cw * ch];
            let mut v_plane = vec![128u8; cw * ch];
            for cy in 0..ch {
                for cx in 0..cw {
                    let mut acc = (0.0, 0.0, 0.0);
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let p = at(cx * 2 + dx, cy * 2 + dy);
                        acc = (acc.0 + p.0, acc.1 + p.1, acc.2 + p.2);
                    }
                    let (r, g, b) = (acc.0 / 4.0, acc.1 / 4.0, acc.2 / 4.0);
                    let yy = luma((r, g, b));
                    let cb = (b - yy) / (2.0 * (1.0 - kb));
                    let cr = (r - yy) / (2.0 * (1.0 - kr));
                    u_plane[cy * cw + cx] = q(128.0 + 224.0 * cb);
                    v_plane[cy * cw + cx] = q(128.0 + 224.0 * cr);
                }
            }
            (y_plane, u_plane, v_plane)
        };

        for &(w, h) in &[(16usize, 16usize), (15, 9)] {
            let mut rgba = Vec::with_capacity(w * h * 4);
            for i in 0..w * h {
                rgba.extend_from_slice(&[
                    ((i * 17) % 256) as u8,
                    ((i * 31 + 85) % 256) as u8,
                    ((i * 47 + 170) % 256) as u8,
                    255,
                ]);
            }
            let (fy, fu, fv) = rgba_to_i420(&rgba, w, h);
            let (ry, ru, rv) = ref_rgba_to_i420(&rgba, w, h);
            for (i, (&a, &b)) in fy.iter().zip(&ry).enumerate() {
                assert!(a.abs_diff(b) <= 1, "{w}x{h} Y[{i}]: {a} vs {b}");
            }
            for (i, (&a, &b)) in fu.iter().zip(&ru).enumerate() {
                assert!(a.abs_diff(b) <= 1, "{w}x{h} U[{i}]: {a} vs {b}");
            }
            for (i, (&a, &b)) in fv.iter().zip(&rv).enumerate() {
                assert!(a.abs_diff(b) <= 1, "{w}x{h} V[{i}]: {a} vs {b}");
            }
        }
    }
}
