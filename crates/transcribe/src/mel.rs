//! Pure-Rust mel spectrograms: a radix-2 FFT, Hann windows and mel
//! filterbanks (Slaney for Whisper, HTK for NeMo-style preprocessors).

use super::SAMPLE_RATE;

/// Radix-2 Cooley-Tukey FFT. The input is zero-padded (or truncated) to the
/// next power of two; an empty input gives an empty output.
#[must_use]
pub fn fft_radix2(input: &[(f64, f64)]) -> Vec<(f64, f64)> {
    if input.is_empty() {
        return Vec::new();
    }
    let n = input.len().next_power_of_two();
    if n == 1 {
        let (r, j) = input.first().copied().unwrap_or((0.0, 0.0));
        return vec![(
            if r.is_finite() { r } else { 0.0 },
            if j.is_finite() { j } else { 0.0 },
        )];
    }
    let mut re: Vec<f64> = vec![0.0; n];
    let mut im: Vec<f64> = vec![0.0; n];
    for (i, &(r, j)) in input.iter().take(n).enumerate() {
        re[i] = if r.is_finite() { r } else { 0.0 };
        im[i] = if j.is_finite() { j } else { 0.0 };
    }
    // Bit-reversal permutation.
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = (i as u32).reverse_bits() >> (32 - bits);
        let j = j as usize;
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let half = len / 2;
        for base in (0..n).step_by(len) {
            for k in 0..half {
                let angle = -2.0 * std::f64::consts::PI * k as f64 / len as f64;
                let (wr, wi) = (angle.cos(), angle.sin());
                let a = base + k;
                let b = base + k + half;
                let (br, bi) = (re[b], im[b]);
                let (tr, ti) = (br * wr - bi * wi, br * wi + bi * wr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len *= 2;
    }
    re.into_iter().zip(im).collect()
}

fn hann(length: usize) -> Vec<f32> {
    if length == 0 {
        return Vec::new();
    }
    if length == 1 {
        return vec![1.0];
    }
    (0..length)
        .map(|i| {
            let t = 2.0 * std::f64::consts::PI * i as f64 / length as f64;
            (0.5 - 0.5 * t.cos()) as f32
        })
        .collect()
}

fn sanitize(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// Power spectrum frames: `n_fft`-point FFTs of Hann-windowed frames centred
/// every `hop` samples (zero padding outside the signal, as Whisper does).
/// Returns frames × (n_fft/2 + 1) bin powers.
fn power_frames(samples: &[f32], n_fft: usize, win_length: usize, hop: usize) -> Vec<Vec<f64>> {
    if n_fft == 0 || hop == 0 || !n_fft.is_power_of_two() {
        return Vec::new();
    }
    let window = hann(win_length.min(n_fft));
    let frames = if samples.is_empty() {
        1
    } else {
        samples.len().div_ceil(hop).max(1)
    };
    let bins = n_fft / 2 + 1;
    let mut out = Vec::with_capacity(frames);
    for f in 0..frames {
        let centre = f * hop;
        let start = centre as i64 - (win_length.min(n_fft) as i64) / 2;
        let mut frame = vec![(0.0f64, 0.0f64); n_fft];
        for (i, w) in window.iter().enumerate() {
            let idx = start + i as i64;
            if idx >= 0 && (idx as usize) < samples.len() {
                frame[i].0 = f64::from(sanitize(samples[idx as usize]) * *w);
            }
        }
        let spectrum = fft_radix2(&frame);
        let mut power = vec![0.0f64; bins];
        for (b, p) in power.iter_mut().enumerate() {
            let (r, j) = spectrum.get(b).copied().unwrap_or((0.0, 0.0));
            *p = r * r + j * j;
        }
        out.push(power);
    }
    out
}

fn hz_to_mel_slaney(hz: f64) -> f64 {
    const F_SP: f64 = 200.0 / 3.0;
    const MIN_LOG_HZ: f64 = 1000.0;
    const MIN_LOG_MEL: f64 = MIN_LOG_HZ / F_SP;
    let logstep = 1.071_170_263_516_084_3_f64.ln() / F_SP;
    if hz < MIN_LOG_HZ {
        hz / F_SP
    } else {
        MIN_LOG_MEL + (hz / MIN_LOG_HZ).ln() / logstep
    }
}

fn mel_to_hz_slaney(mel: f64) -> f64 {
    const F_SP: f64 = 200.0 / 3.0;
    const MIN_LOG_HZ: f64 = 1000.0;
    const MIN_LOG_MEL: f64 = MIN_LOG_HZ / F_SP;
    let logstep = 1.071_170_263_516_084_3_f64.ln() / F_SP;
    if mel < MIN_LOG_MEL {
        mel * F_SP
    } else {
        MIN_LOG_HZ * (logstep * (mel - MIN_LOG_MEL)).exp()
    }
}

fn hz_to_mel_htk(hz: f64) -> f64 {
    2595.0 * (1.0 + hz / 700.0).log10()
}

fn mel_to_hz_htk(mel: f64) -> f64 {
    700.0 * (10.0f64.powf(mel / 2595.0) - 1.0)
}

/// Triangular mel filterbank (`n_mels` × `bins`) over FFT bin frequencies.
fn filterbank(
    n_mels: usize,
    bins: usize,
    sample_rate: u32,
    fft_size: usize,
    fmax: f64,
    slaney: bool,
) -> Vec<Vec<f64>> {
    if n_mels == 0 || bins == 0 || fft_size == 0 {
        return Vec::new();
    }
    let to_mel = if slaney {
        hz_to_mel_slaney
    } else {
        hz_to_mel_htk
    };
    let to_hz = if slaney {
        mel_to_hz_slaney
    } else {
        mel_to_hz_htk
    };
    let mel_max = to_mel(fmax);
    let mut hz_points = Vec::with_capacity(n_mels + 2);
    for i in 0..(n_mels + 2) {
        let mel = mel_max * i as f64 / (n_mels + 1) as f64;
        hz_points.push(to_hz(mel));
    }
    let mut filters = Vec::with_capacity(n_mels);
    for m in 0..n_mels {
        let (left, centre, right) = (hz_points[m], hz_points[m + 1], hz_points[m + 2]);
        let enorm = if slaney && right > left {
            2.0 / (right - left)
        } else {
            1.0
        };
        let mut row = vec![0.0f64; bins];
        for (b, cell) in row.iter_mut().enumerate() {
            let f = b as f64 * f64::from(sample_rate) / fft_size as f64;
            let v = if f < left || f > right {
                0.0
            } else if f < centre {
                if centre > left {
                    (f - left) / (centre - left)
                } else {
                    0.0
                }
            } else if right > centre {
                (right - f) / (right - centre)
            } else {
                0.0
            };
            *cell = v * enorm;
        }
        filters.push(row);
    }
    filters
}

fn apply_filterbank(powers: &[Vec<f64>], filters: &[Vec<f64>], n_mels: usize) -> Vec<Vec<f64>> {
    let frames = powers.len();
    let mut out = vec![vec![0.0f64; frames]; n_mels];
    for (m, filter) in filters.iter().enumerate() {
        if m >= n_mels {
            break;
        }
        for (t, power) in powers.iter().enumerate() {
            let mut acc = 0.0f64;
            for (b, &w) in filter.iter().enumerate() {
                if w != 0.0 {
                    acc += w * power.get(b).copied().unwrap_or(0.0);
                }
            }
            out[m][t] = acc;
        }
    }
    out
}

/// Whisper log-mel spectrogram: 400-sample Hann windows every 160 samples,
/// 512-point FFTs, Slaney mel filterbank, `log10` clamped to the global
/// maximum minus 8, then scaled by (/4 + 1). `n_mels` is 80 or 128.
/// Returns `n_mels` rows of per-frame values (about 100 frames per second).
#[must_use]
pub fn log_mel_whisper(samples: &[f32], n_mels: usize) -> Vec<Vec<f32>> {
    if !(n_mels == 80 || n_mels == 128) {
        return Vec::new();
    }
    let powers = power_frames(samples, 512, 400, 160);
    let filters = filterbank(n_mels, 257, SAMPLE_RATE, 512, 8000.0, true);
    let mel = apply_filterbank(&powers, &filters, n_mels);
    let mut logged: Vec<Vec<f32>> = mel
        .iter()
        .map(|row| row.iter().map(|&v| (v.max(1e-10)).log10() as f32).collect())
        .collect();
    let global_max = logged
        .iter()
        .flatten()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max);
    let floor = if global_max.is_finite() {
        global_max - 8.0
    } else {
        -10.0
    };
    for row in &mut logged {
        for cell in row.iter_mut() {
            *cell = (cell.max(floor) / 4.0 + 1.0).clamp(-2.0, 2.0);
            if !cell.is_finite() {
                *cell = -1.5;
            }
        }
    }
    logged
}

/// NeMo-style log-mel spectrogram: pre-emphasis 0.97, 512-point FFTs of
/// 400-sample Hann windows every 160 samples, HTK mel filterbank and
/// per-feature (per mel bin) normalization over time. 128 bins in use.
#[must_use]
pub fn log_mel_nemo(samples: &[f32], n_mels: usize) -> Vec<Vec<f32>> {
    if n_mels == 0 || n_mels > 256 {
        return Vec::new();
    }
    let mut emphasized: Vec<f32> = Vec::with_capacity(samples.len());
    let mut prev = 0.0f32;
    for &s in samples {
        let v = sanitize(s);
        emphasized.push(v - 0.97 * prev);
        prev = v;
    }
    let powers = power_frames(&emphasized, 512, 400, 160);
    let filters = filterbank(n_mels, 257, SAMPLE_RATE, 512, 8000.0, false);
    let mel = apply_filterbank(&powers, &filters, n_mels);
    let mut logged: Vec<Vec<f32>> = mel
        .iter()
        .map(|row| row.iter().map(|&v| (v.max(1e-6)).ln() as f32).collect())
        .collect();
    // Per-feature normalization: zero mean, unit variance per mel bin.
    for row in &mut logged {
        if row.is_empty() {
            continue;
        }
        let n = row.len() as f64;
        let mean: f64 = row.iter().map(|&v| f64::from(v)).sum::<f64>() / n;
        let var: f64 = row
            .iter()
            .map(|&v| {
                let d = f64::from(v) - mean;
                d * d
            })
            .sum::<f64>()
            / n;
        let std = var.sqrt();
        for cell in row.iter_mut() {
            let v = if std > 1e-5 {
                ((f64::from(*cell) - mean) / std) as f32
            } else {
                0.0
            };
            *cell = if v.is_finite() { v } else { 0.0 };
        }
    }
    logged
}
