//! Pure-Rust mel spectrograms: a radix-2 FFT, Hann windows and mel
//! filterbanks (Slaney for Whisper, HTK for NeMo-style preprocessors).

use super::SAMPLE_RATE;

/// Precomputed radix-2 FFT plan: bit-reversal indices and per-stage twiddle
/// factors, computed once and reused across every frame of a call. The
/// twiddle angle uses the same expression the per-butterfly code used, so
/// the factors (and therefore the results) are bit-identical.
struct FftPlan {
    n: usize,
    bit_rev: Vec<usize>,
    /// Twiddle factors `(cos, sin)` concatenated across stages of length
    /// `2, 4, ..., n` (`half = len / 2` entries per stage, `n - 1` in total).
    twiddles: Vec<(f64, f64)>,
}

impl FftPlan {
    fn new(n: usize) -> Self {
        if n < 2 {
            return Self {
                n,
                bit_rev: (0..n).collect(),
                twiddles: Vec::new(),
            };
        }
        let bits = n.trailing_zeros();
        let bit_rev = (0..n)
            .map(|i| ((i as u32).reverse_bits() >> (32 - bits)) as usize)
            .collect();
        let mut twiddles = Vec::with_capacity(n - 1);
        let mut len = 2usize;
        while len <= n {
            let half = len / 2;
            for k in 0..half {
                let angle = -2.0 * std::f64::consts::PI * k as f64 / len as f64;
                twiddles.push((angle.cos(), angle.sin()));
            }
            len *= 2;
        }
        Self {
            n,
            bit_rev,
            twiddles,
        }
    }

    fn transform_in_place(&self, re: &mut [f64], im: &mut [f64]) {
        for (i, &j) in self.bit_rev.iter().enumerate() {
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2usize;
        let mut tw_offset = 0usize;
        while len <= self.n {
            let half = len / 2;
            let stage_tw = &self.twiddles[tw_offset..tw_offset + half];
            for base in (0..self.n).step_by(len) {
                for (k, &(wr, wi)) in stage_tw.iter().enumerate() {
                    let a = base + k;
                    let b = a + half;
                    let (br, bi) = (re[b], im[b]);
                    let (tr, ti) = (br * wr - bi * wi, br * wi + bi * wr);
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            tw_offset += half;
            len *= 2;
        }
    }
}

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
    FftPlan::new(n).transform_in_place(&mut re, &mut im);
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

/// Sparse triangular mel filterbank row: the non-zero range is
/// `[start..start + weights.len()]`. Interior zero weights are kept, so the
/// accumulation order (and result) matches summing the dense row.
struct SparseFilter {
    start: usize,
    weights: Vec<f64>,
}

fn sparsify_filters(filters: &[Vec<f64>]) -> Vec<SparseFilter> {
    filters
        .iter()
        .map(|row| {
            let first = row.iter().position(|&w| w != 0.0);
            let last = row.iter().rposition(|&w| w != 0.0);
            match (first, last) {
                (Some(lo), Some(hi)) => SparseFilter {
                    start: lo,
                    weights: row.get(lo..=hi).unwrap_or(&[]).to_vec(),
                },
                _ => SparseFilter {
                    start: 0,
                    weights: Vec::new(),
                },
            }
        })
        .collect()
}

/// Mel energies of Hann-windowed frames centred every `hop` samples (zero
/// padding outside the signal, as Whisper does), computed straight into the
/// sparse filterbank. Returns `filters.len()` rows of `frames` energies.
/// The FFT plan and scratch buffers are built once and reused per frame;
/// frames lying wholly inside the signal take a contiguous-slice path.
fn centered_mel_energies(
    samples: &[f32],
    n_fft: usize,
    window: &[f32],
    hop: usize,
    frames: usize,
    filters: &[SparseFilter],
) -> Vec<Vec<f64>> {
    if n_fft == 0 || !n_fft.is_power_of_two() {
        return vec![vec![0.0f64; frames]; filters.len()];
    }
    let bins = n_fft / 2 + 1;
    let plan = FftPlan::new(n_fft);
    let mut re = vec![0.0f64; n_fft];
    let mut im = vec![0.0f64; n_fft];
    let mut power = vec![0.0f64; bins];
    let half_win = window.len() / 2;
    let mut out = vec![vec![0.0f64; frames]; filters.len()];
    for f in 0..frames {
        let centre = f * hop;
        re.fill(0.0);
        im.fill(0.0);
        if centre >= half_win && centre - half_win + window.len() <= samples.len() {
            let start = centre - half_win;
            if let Some(slice) = samples.get(start..start + window.len()) {
                for ((dst, &s), &w) in re.iter_mut().zip(slice.iter()).zip(window.iter()) {
                    *dst = f64::from(sanitize(s) * w);
                }
            }
        } else {
            for (i, &w) in window.iter().enumerate() {
                if let Some(&sample) = centre
                    .checked_add(i)
                    .and_then(|idx| idx.checked_sub(half_win))
                    .and_then(|idx| samples.get(idx))
                    && let Some(slot) = re.get_mut(i)
                {
                    *slot = f64::from(sanitize(sample) * w);
                }
            }
        }
        plan.transform_in_place(&mut re, &mut im);
        for b in 0..bins {
            if let (Some(&r), Some(&j), Some(p)) = (re.get(b), im.get(b), power.get_mut(b)) {
                *p = r * r + j * j;
            }
        }
        for (m, filter) in filters.iter().enumerate() {
            let end = filter.start.saturating_add(filter.weights.len()).min(bins);
            let p_slice = power.get(filter.start..end).unwrap_or(&[]);
            let mut acc = 0.0f64;
            for (&w, &p) in filter.weights.iter().zip(p_slice.iter()) {
                acc += w * p;
            }
            if let Some(row) = out.get_mut(m)
                && let Some(cell) = row.get_mut(f)
            {
                *cell = acc;
            }
        }
    }
    out
}

fn hz_to_mel_slaney(hz: f64) -> f64 {
    const F_SP: f64 = 200.0 / 3.0;
    const MIN_LOG_HZ: f64 = 1000.0;
    const MIN_LOG_MEL: f64 = MIN_LOG_HZ / F_SP;
    let logstep = 6.4_f64.ln() / 27.0;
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
    let logstep = 6.4_f64.ln() / 27.0;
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

/// Whisper log-mel spectrogram: 400-sample Hann windows every 160 samples,
/// 512-point FFTs, Slaney mel filterbank, `log10` clamped to the global
/// maximum minus 8, then scaled by (/4 + 1). `n_mels` is 80 or 128.
/// Returns `n_mels` rows of per-frame values (about 100 frames per second).
#[must_use]
pub fn log_mel_whisper(samples: &[f32], n_mels: usize) -> Vec<Vec<f32>> {
    if !(n_mels == 80 || n_mels == 128) {
        return Vec::new();
    }
    let frames = if samples.is_empty() {
        1
    } else {
        samples.len().div_ceil(160).max(1)
    };
    let window = hann(400);
    let filters = sparsify_filters(&filterbank(n_mels, 257, SAMPLE_RATE, 512, 8000.0, true));
    let mel = centered_mel_energies(samples, 512, &window, 160, frames, &filters);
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
    let frames = if emphasized.is_empty() {
        1
    } else {
        emphasized.len().div_ceil(160).max(1)
    };
    let window = hann(400);
    let filters = sparsify_filters(&filterbank(n_mels, 257, SAMPLE_RATE, 512, 8000.0, false));
    let mel = centered_mel_energies(&emphasized, 512, &window, 160, frames, &filters);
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

/// Centered STFT, including the frame centered on the last sample boundary
/// when the audio length is an exact multiple of the hop.
pub(crate) fn parakeet_mel_frames(samples: usize) -> usize {
    samples / 160 + 1
}

/// Parakeet MLX conversion's deterministic inference frontend: symmetric
/// Hann window, Slaney mel bank and per-feature sample variance. The encoder
/// checks the frame budget before calling this function.
pub(crate) fn log_mel_parakeet(samples: &[f32], n_mels: usize) -> Vec<Vec<f32>> {
    let frames = parakeet_mel_frames(samples.len());
    if frames == 1 {
        // Single-frame normalization produces exactly zero.
        return vec![vec![0.0]; n_mels];
    }
    let mut prev = 0.0;
    let emphasized: Vec<f32> = samples
        .iter()
        .map(|&sample| {
            let sample = sanitize(sample).clamp(-1.0, 1.0);
            let value = sample - 0.97 * prev;
            prev = sample;
            value
        })
        .collect();
    // A symmetric 400-point Hann is the periodic 399-point Hann plus
    // its closing zero.
    let mut window = hann(399);
    window.push(0.0);
    let filters = sparsify_filters(&filterbank(n_mels, 257, SAMPLE_RATE, 512, 8000.0, true));
    let mel = centered_mel_energies(&emphasized, 512, &window, 160, frames, &filters);
    mel.into_iter()
        .map(|mut row| {
            for value in &mut row {
                *value = (*value + 1.0 / 16_777_216.0).ln();
            }
            let mean = row.iter().sum::<f64>() / frames as f64;
            let variance =
                row.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (frames - 1) as f64;
            let denom = variance.sqrt() + 1e-5;
            row.into_iter()
                .map(|v| ((v - mean) / denom) as f32)
                .collect()
        })
        .collect()
}

#[cfg(test)]
#[test]
fn m101_t4a_parakeet_features_match_reference() {
    use std::f64::consts::PI;

    // Include quiet samples near the additive log guard, asymmetric edges,
    // and a changing spectrum across the centered windows.
    let samples: Vec<f32> = (0..1281)
        .map(|i| {
            let t = i as f64 / 16000.0;
            let amplitude = if (300..850).contains(&i) { 0.25 } else { 1e-5 };
            (amplitude * ((2.0 * PI * 420.0 * t).sin() + 0.3 * (2.0 * PI * 1930.0 * t).cos()))
                as f32
        })
        .collect();
    let actual = log_mel_parakeet(&samples, 128);
    assert_eq!(actual.len(), 128);
    assert!(actual.iter().all(|row| row.len() == 9));

    // Independent scalar DFT and Slaney triangles (no production FFT,
    // window, bank, or normalization helper).
    let spectra: Vec<Vec<f64>> = (0..9)
        .map(|frame| {
            let windowed: Vec<f64> = (0..400)
                .map(|i| {
                    let index = frame * 160 + i - 200;
                    let at = |j: i32| {
                        usize::try_from(j)
                            .ok()
                            .and_then(|j| samples.get(j))
                            .map_or(0.0, |&v| f64::from(v))
                    };
                    if index < 0 || index as usize >= samples.len() {
                        0.0
                    } else {
                        (at(index) - 0.97 * at(index - 1)) * (PI * i as f64 / 399.0).sin().powi(2)
                    }
                })
                .collect();
            (0..257)
                .map(|bin| {
                    let (mut real, mut imag) = (0.0, 0.0);
                    for (i, &sample) in windowed.iter().enumerate() {
                        let phase = 2.0 * PI * bin as f64 * i as f64 / 512.0;
                        real += sample * phase.cos();
                        imag -= sample * phase.sin();
                    }
                    real * real + imag * imag
                })
                .collect()
        })
        .collect();
    let hz = |index: usize| {
        let mel = (15.0 + 27.0 * 8f64.ln() / 6.4f64.ln()) * index as f64 / 129.0;
        if mel < 15.0 {
            mel * 200.0 / 3.0
        } else {
            1000.0 * 6.4f64.powf((mel - 15.0) / 27.0)
        }
    };
    for band in [0, 3, 15, 31, 63, 100, 127] {
        let (left, center, right) = (hz(band), hz(band + 1), hz(band + 2));
        let logs: Vec<f64> = spectra
            .iter()
            .map(|spectrum| {
                let sum: f64 = spectrum
                    .iter()
                    .enumerate()
                    .map(|(bin, power)| {
                        let frequency = bin as f64 * 31.25;
                        let triangle = ((frequency - left) / (center - left))
                            .min((right - frequency) / (right - center))
                            .max(0.0);
                        power * triangle * 2.0 / (right - left)
                    })
                    .sum();
                (sum + 2f64.powi(-24)).ln()
            })
            .collect();
        let mean = logs.iter().sum::<f64>() / 9.0;
        let std = (logs.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / 8.0).sqrt();
        for (frame, &value) in actual[band].iter().enumerate() {
            let expected = (logs[frame] - mean) / (std + 1e-5);
            assert!(
                (f64::from(value) - expected).abs() < 2e-4,
                "band {band}, frame {frame}: {value} vs {expected}"
            );
        }
    }
    assert_eq!(log_mel_parakeet(&samples[..1280], 128)[0].len(), 9);
    for (len, frames) in [(0, 1), (1, 1), (159, 1), (160, 2), (1280, 9), (1281, 9)] {
        let quiet = log_mel_parakeet(&vec![0.0; len], 128);
        assert_eq!(quiet.len(), 128);
        assert!(
            quiet
                .iter()
                .all(|row| row.len() == frames && row.iter().all(|v| v.abs() < 1e-7))
        );
    }
    let hostile = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -f32::MAX,
    ]
    .repeat(100);
    let features = log_mel_parakeet(&hostile, 128);
    assert!(features.iter().flatten().all(|v| v.is_finite()));
    assert_eq!(
        features,
        log_mel_parakeet(&crate::audio::sanitize_samples(&hostile), 128)
    );
}

/// Cohere's centered, zero-padded STFT with its checkpoint window and mel
/// filters. The caller validates the 400-sample window and 257-bin filters.
/// Only complete hops are valid frames. A sub-hop clip gets one zero frame
/// so the encoder can also handle empty and very short inputs.
pub(crate) fn log_mel_cohere(
    samples: &[f32],
    window: &[f32],
    filters: &[Vec<f32>],
    pre_emphasis: f64,
    dither: f64,
) -> Vec<Vec<f32>> {
    const HOP: usize = 160;
    const FFT: usize = 512;
    const LOG_GUARD: f64 = 1.0 / 16_777_216.0;
    let frames = samples.len() / HOP;
    if frames <= 1 {
        return vec![vec![0.0]; filters.len()];
    }
    // Fixed-seed Gaussian dither, applied before pre-emphasis. Keep model
    // features reproducible without depending on an OS random generator.
    let mut state = 0x1234_5678u32;
    let mut uniform = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (f64::from(state) + 0.5) / 4_294_967_296.0
    };
    let mut prev = 0.0;
    let emphasized: Vec<f64> = samples
        .iter()
        .map(|&sample| {
            let noise =
                (-2.0 * uniform().ln()).sqrt() * (2.0 * std::f64::consts::PI * uniform()).cos();
            let sample = f64::from(sanitize(sample).clamp(-1.0, 1.0)) + dither * noise;
            let value = sample - pre_emphasis * prev;
            prev = sample;
            value
        })
        .collect();
    let plan = FftPlan::new(FFT);
    let bins = FFT / 2 + 1;
    let mut re = vec![0.0f64; FFT];
    let mut im = vec![0.0f64; FFT];
    let mut powers = vec![0.0f64; bins];
    let sparse: Vec<SparseFilter> = filters
        .iter()
        .map(|row| {
            let first = row.iter().position(|&w| w != 0.0);
            let last = row.iter().rposition(|&w| w != 0.0);
            match (first, last) {
                (Some(lo), Some(hi)) => SparseFilter {
                    start: lo,
                    weights: row
                        .get(lo..=hi)
                        .unwrap_or(&[])
                        .iter()
                        .map(|&w| f64::from(w))
                        .collect(),
                },
                _ => SparseFilter {
                    start: 0,
                    weights: Vec::new(),
                },
            }
        })
        .collect();
    let half_win = window.len() / 2;
    let mut mel = vec![Vec::with_capacity(frames); filters.len()];
    for t in 0..frames {
        let start = t * HOP;
        re.fill(0.0);
        im.fill(0.0);
        if start >= half_win && start - half_win + window.len() <= emphasized.len() {
            let from = start - half_win;
            if let Some(slice) = emphasized.get(from..from + window.len()) {
                for ((dst, &s), &w) in re.iter_mut().zip(slice.iter()).zip(window.iter()) {
                    *dst = s * f64::from(w);
                }
            }
        } else {
            for (i, &w) in window.iter().enumerate() {
                let sample = (start + i)
                    .checked_sub(half_win)
                    .and_then(|idx| emphasized.get(idx))
                    .copied()
                    .unwrap_or(0.0);
                if let Some(slot) = re.get_mut(i) {
                    *slot = sample * f64::from(w);
                }
            }
        }
        plan.transform_in_place(&mut re, &mut im);
        for b in 0..bins {
            if let (Some(&r), Some(&j), Some(p)) = (re.get(b), im.get(b), powers.get_mut(b)) {
                *p = r * r + j * j;
            }
        }
        for (filter, row) in sparse.iter().zip(&mut mel) {
            let end = filter.start.saturating_add(filter.weights.len()).min(bins);
            let p_slice = powers.get(filter.start..end).unwrap_or(&[]);
            let power: f64 = filter
                .weights
                .iter()
                .zip(p_slice.iter())
                .map(|(&w, &p)| w * p)
                .sum();
            row.push((power + LOG_GUARD).ln());
        }
    }
    mel.into_iter()
        .map(|row| {
            let mean = row.iter().sum::<f64>() / frames as f64;
            let var = row.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (frames - 1) as f64;
            let denom = var.sqrt() + 1e-5;
            row.into_iter()
                .map(|v| ((v - mean) / denom) as f32)
                .collect()
        })
        .collect()
}

#[cfg(test)]
#[test]
fn m101_t5a_cohere_features_match_reference_equations() {
    // A window with a single nonzero center coefficient makes every FFT
    // bin's power the square of that one pre-emphasized sample.
    let mut window = vec![0.0f32; 400];
    window[200] = 0.5;
    let mut filter = vec![0.0f32; 257];
    filter[0] = 0.25;
    let filters = vec![filter.clone()];
    let mut samples = vec![0.0f32; 481];
    samples[0] = 0.1;
    samples[159] = 0.1;
    samples[160] = 0.5;
    samples[319] = -0.2;
    samples[320] = 0.8;
    let actual = log_mel_cohere(&samples, &window, &filters, 0.97, 0.0);
    let reference = |scale: f64| {
        let logs = [0.1f64, 0.5 - 0.97 * 0.1, 0.8 + 0.97 * 0.2]
            .map(|v| (scale * v * v + 2f64.powi(-24)).ln());
        let mean = logs.iter().sum::<f64>() / 3.0;
        let std = (logs.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / 2.0).sqrt();
        logs.map(|v| ((v - mean) / (std + 1e-5)) as f32)
    };
    assert_eq!(actual[0].len(), 3);
    for (&got, want) in actual[0].iter().zip(reference(0.0625)) {
        assert!((got - want).abs() < 1e-6, "{got} != {want}");
    }
    // Lower filter power makes the additive guard appreciable.
    filter[0] = 1e-5;
    let changed = log_mel_cohere(&samples, &window, &[filter], 0.97, 0.0);
    for (&got, want) in changed[0].iter().zip(reference(0.25e-5)) {
        assert!((got - want).abs() < 1e-6);
    }
    assert_ne!(actual, changed);
    assert_eq!(
        log_mel_cohere(&samples[..161], &window, &filters, 0.97, 1e-5),
        vec![vec![0.0]]
    );
    assert_eq!(
        log_mel_cohere(&[], &window, &filters, 0.97, 1e-5),
        vec![vec![0.0]]
    );
    let silence = vec![0.0; 1281];
    let quiet = log_mel_cohere(&silence, &window, &filters, 0.97, 1e-5);
    assert_eq!(quiet[0].len(), 8);
    assert!(quiet[0].iter().all(|v| v.is_finite()));
    assert_ne!(quiet, vec![vec![0.0; 8]]);
    assert_eq!(
        quiet,
        log_mel_cohere(&silence, &window, &filters, 0.97, 1e-5)
    );
}

/// The pre-m107 mel implementation, kept verbatim as the bit-exactness
/// reference for the fast path: per-butterfly twiddles, dense power frames,
/// dense filterbank application. Only the unchanged helpers (`hann`,
/// `filterbank`, `sanitize`, `parakeet_mel_frames`) are shared.
#[cfg(test)]
mod m107_s2_reference {
    use super::{SAMPLE_RATE, filterbank, hann, parakeet_mel_frames, sanitize};

    pub fn fft_old(input: &[(f64, f64)]) -> Vec<(f64, f64)> {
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
        let bits = n.trailing_zeros();
        for i in 0..n {
            let j = ((i as u32).reverse_bits() >> (32 - bits)) as usize;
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

    fn power_frames_old(
        samples: &[f32],
        n_fft: usize,
        win_length: usize,
        hop: usize,
    ) -> Vec<Vec<f64>> {
        if n_fft == 0 || hop == 0 || !n_fft.is_power_of_two() {
            return Vec::new();
        }
        let window = hann(win_length.min(n_fft));
        let frames = if samples.is_empty() {
            1
        } else {
            samples.len().div_ceil(hop).max(1)
        };
        centered_power_frames_old(samples, n_fft, &window, hop, frames)
    }

    fn centered_power_frames_old(
        samples: &[f32],
        n_fft: usize,
        window: &[f32],
        hop: usize,
        frames: usize,
    ) -> Vec<Vec<f64>> {
        let bins = n_fft / 2 + 1;
        let mut out = Vec::with_capacity(frames);
        for f in 0..frames {
            let centre = f * hop;
            let mut frame = vec![(0.0f64, 0.0f64); n_fft];
            for (i, w) in window.iter().enumerate() {
                if let Some(&sample) = centre
                    .checked_add(i)
                    .and_then(|idx| idx.checked_sub(window.len() / 2))
                    .and_then(|idx| samples.get(idx))
                {
                    frame[i].0 = f64::from(sanitize(sample) * *w);
                }
            }
            let spectrum = fft_old(&frame);
            let mut power = vec![0.0f64; bins];
            for (b, p) in power.iter_mut().enumerate() {
                let (r, j) = spectrum.get(b).copied().unwrap_or((0.0, 0.0));
                *p = r * r + j * j;
            }
            out.push(power);
        }
        out
    }

    fn apply_filterbank_old(
        powers: &[Vec<f64>],
        filters: &[Vec<f64>],
        n_mels: usize,
    ) -> Vec<Vec<f64>> {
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

    pub fn whisper_old(samples: &[f32], n_mels: usize) -> Vec<Vec<f32>> {
        if !(n_mels == 80 || n_mels == 128) {
            return Vec::new();
        }
        let powers = power_frames_old(samples, 512, 400, 160);
        let filters = filterbank(n_mels, 257, SAMPLE_RATE, 512, 8000.0, true);
        let mel = apply_filterbank_old(&powers, &filters, n_mels);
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

    pub fn nemo_old(samples: &[f32], n_mels: usize) -> Vec<Vec<f32>> {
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
        let powers = power_frames_old(&emphasized, 512, 400, 160);
        let filters = filterbank(n_mels, 257, SAMPLE_RATE, 512, 8000.0, false);
        let mel = apply_filterbank_old(&powers, &filters, n_mels);
        let mut logged: Vec<Vec<f32>> = mel
            .iter()
            .map(|row| row.iter().map(|&v| (v.max(1e-6)).ln() as f32).collect())
            .collect();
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

    pub fn parakeet_old(samples: &[f32], n_mels: usize) -> Vec<Vec<f32>> {
        let frames = parakeet_mel_frames(samples.len());
        if frames == 1 {
            return vec![vec![0.0]; n_mels];
        }
        let mut prev = 0.0;
        let emphasized: Vec<f32> = samples
            .iter()
            .map(|&sample| {
                let sample = sanitize(sample).clamp(-1.0, 1.0);
                let value = sample - 0.97 * prev;
                prev = sample;
                value
            })
            .collect();
        let mut window = hann(399);
        window.push(0.0);
        let powers = centered_power_frames_old(&emphasized, 512, &window, 160, frames);
        let filters = filterbank(n_mels, 257, SAMPLE_RATE, 512, 8000.0, true);
        let mel = apply_filterbank_old(&powers, &filters, n_mels);
        mel.into_iter()
            .map(|mut row| {
                for value in &mut row {
                    *value = (*value + 1.0 / 16_777_216.0).ln();
                }
                let mean = row.iter().sum::<f64>() / frames as f64;
                let variance =
                    row.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (frames - 1) as f64;
                let denom = variance.sqrt() + 1e-5;
                row.into_iter()
                    .map(|v| ((v - mean) / denom) as f32)
                    .collect()
            })
            .collect()
    }

    pub fn cohere_old(
        samples: &[f32],
        window: &[f32],
        filters: &[Vec<f32>],
        pre_emphasis: f64,
        dither: f64,
    ) -> Vec<Vec<f32>> {
        const HOP: usize = 160;
        const FFT: usize = 512;
        const LOG_GUARD: f64 = 1.0 / 16_777_216.0;
        let frames = samples.len() / HOP;
        if frames <= 1 {
            return vec![vec![0.0]; filters.len()];
        }
        let mut state = 0x1234_5678u32;
        let mut uniform = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (f64::from(state) + 0.5) / 4_294_967_296.0
        };
        let mut prev = 0.0;
        let emphasized: Vec<f64> = samples
            .iter()
            .map(|&sample| {
                let noise =
                    (-2.0 * uniform().ln()).sqrt() * (2.0 * std::f64::consts::PI * uniform()).cos();
                let sample = f64::from(sanitize(sample).clamp(-1.0, 1.0)) + dither * noise;
                let value = sample - pre_emphasis * prev;
                prev = sample;
                value
            })
            .collect();
        let mut mel = vec![Vec::with_capacity(frames); filters.len()];
        for t in 0..frames {
            let start = t * HOP;
            let mut frame = vec![(0.0, 0.0); FFT];
            for (i, &w) in window.iter().enumerate() {
                let sample = (start + i)
                    .checked_sub(window.len() / 2)
                    .and_then(|idx| emphasized.get(idx))
                    .copied()
                    .unwrap_or(0.0);
                frame[i].0 = sample * f64::from(w);
            }
            let powers: Vec<f64> = fft_old(&frame)
                .into_iter()
                .take(FFT / 2 + 1)
                .map(|(r, i)| r * r + i * i)
                .collect();
            for (filter, row) in filters.iter().zip(&mut mel) {
                let power: f64 = filter
                    .iter()
                    .zip(&powers)
                    .map(|(&w, p)| f64::from(w) * p)
                    .sum();
                row.push((power + LOG_GUARD).ln());
            }
        }
        mel.into_iter()
            .map(|row| {
                let mean = row.iter().sum::<f64>() / frames as f64;
                let var = row.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (frames - 1) as f64;
                let denom = var.sqrt() + 1e-5;
                row.into_iter()
                    .map(|v| ((v - mean) / denom) as f32)
                    .collect()
            })
            .collect()
    }
}

#[test]
fn m107_s2_mel_matches_reference_bit_exact() {
    use m107_s2_reference::{cohere_old, fft_old, nemo_old, parakeet_old, whisper_old};

    // Deterministic pseudo-random samples in [-1, 1); no external deps.
    let mut state = 0x2545_F491u32;
    let mut next_sample = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as f32 / 16_777_216.0 * 2.0 - 1.0
    };
    let inputs: Vec<Vec<f32>> = [
        0usize, 1, 159, 160, 161, 399, 400, 401, 1280, 1281, 5000, 20_003,
    ]
    .iter()
    .map(|&len| (0..len).map(|_| next_sample()).collect())
    .collect();
    let silences: Vec<Vec<f32>> = [0usize, 1, 160, 401, 1280, 5000]
        .iter()
        .map(|&len| vec![0.0f32; len])
        .collect();
    let mut hostile: Vec<f32> = (0..2000).map(|_| next_sample()).collect();
    hostile[3] = f32::NAN;
    hostile[7] = f32::INFINITY;
    hostile[11] = f32::NEG_INFINITY;
    hostile[100] = f32::MAX;
    let all: Vec<&Vec<f32>> = inputs
        .iter()
        .chain(silences.iter())
        .chain(std::iter::once(&hostile))
        .collect();

    for samples in &all {
        for n_mels in [80usize, 128] {
            assert_eq!(
                log_mel_whisper(samples, n_mels),
                whisper_old(samples, n_mels),
                "whisper {n_mels} len {}",
                samples.len()
            );
        }
        assert_eq!(
            log_mel_nemo(samples, 128),
            nemo_old(samples, 128),
            "nemo len {}",
            samples.len()
        );
        assert_eq!(
            log_mel_parakeet(samples, 128),
            parakeet_old(samples, 128),
            "parakeet len {}",
            samples.len()
        );
    }

    // Cohere: checkpoint-shaped window and filters, plus edge-shaped rows
    // (all zero, single last bin, and rows shorter/longer than 257 bins).
    let window = hann(400);
    let dense: Vec<Vec<f32>> = filterbank(16, 257, SAMPLE_RATE, 512, 8000.0, true)
        .iter()
        .map(|row| row.iter().map(|&v| v as f32).collect())
        .collect();
    let mut edge_row = vec![0.0f32; 257];
    edge_row[256] = 0.75;
    let mut long_row = vec![0.0f32; 300];
    long_row[0] = 0.5;
    long_row[256] = 0.25;
    long_row[299] = 1.0;
    let mut filters = dense.clone();
    filters.push(vec![0.0; 257]);
    filters.push(edge_row);
    filters.push(vec![0.0, 0.5, 0.0]);
    filters.push(long_row);
    for samples in &all {
        for dither in [0.0, 1e-5] {
            assert_eq!(
                log_mel_cohere(samples, &window, &filters, 0.97, dither),
                cohere_old(samples, &window, &filters, 0.97, dither),
                "cohere len {} dither {dither}",
                samples.len()
            );
        }
    }

    // The public FFT itself: planned and reference transforms must agree
    // exactly at every size, including non-powers of two (zero-padded).
    for len in [0usize, 1, 2, 3, 5, 17, 400, 512, 777] {
        let signal: Vec<(f64, f64)> = (0..len)
            .map(|i| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let r = (state >> 8) as f64 / 16_777_216.0 - 0.5;
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let j = (state >> 8) as f64 / 16_777_216.0 - 0.5;
                let _ = i;
                (r, j)
            })
            .collect();
        assert_eq!(fft_radix2(&signal), fft_old(&signal), "fft len {len}");
    }
}
