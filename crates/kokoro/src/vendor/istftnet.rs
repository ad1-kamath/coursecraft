//! iSTFTNet decoder: Generator with harmonic source, AdaINResBlock1 with snake activation.
//!
//! Ported from kokoro/istftnet.py

use candle_core::{DType, Device, Module, Result, Shape, Tensor};
use candle_nn::{self as nn, VarBuilder};

use super::modules::{
    load_weight_norm_conv1d, load_weight_norm_conv_transpose1d, AdaIN1d, AdainResBlk1d,
};

/// Controls the small stochastic sources used by the iSTFT decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SynthesisMode {
    /// Match the original Kokoro decoder with random harmonic phase and noise.
    #[default]
    Stochastic,
    /// Replace decoder random phase and noise with zeros for reproducible output.
    Deterministic,
}

fn rand_or_zero<S: Into<Shape>>(
    mode: SynthesisMode,
    lo: f32,
    up: f32,
    shape: S,
    device: &Device,
    dtype: DType,
) -> Result<Tensor> {
    match mode {
        SynthesisMode::Stochastic => Tensor::rand(lo, up, shape, device)?.to_dtype(dtype),
        SynthesisMode::Deterministic => Tensor::zeros(shape, dtype, device),
    }
}

fn randn_or_zero<S: Into<Shape>>(
    mode: SynthesisMode,
    mean: f32,
    std: f32,
    shape: S,
    device: &Device,
    dtype: DType,
) -> Result<Tensor> {
    match mode {
        SynthesisMode::Stochastic => Tensor::randn(mean, std, shape, device)?.to_dtype(dtype),
        SynthesisMode::Deterministic => Tensor::zeros(shape, dtype, device),
    }
}

// ---------------------------------------------------------------------------
// Snake activation: x + (1/alpha) * sin(alpha * x)^2
// ---------------------------------------------------------------------------

fn snake_activation(x: &Tensor, alpha: &Tensor, recip_alpha: &Tensor) -> Result<Tensor> {
    let sin_val = (x.broadcast_mul(alpha))?.sin()?;
    let sin_sq = sin_val.sqr()?;
    x + sin_sq.broadcast_mul(recip_alpha)?
}

// ---------------------------------------------------------------------------
// AdaINResBlock1 — Generator residual block with snake activation
// ---------------------------------------------------------------------------

/// Dilated stride-1 Conv1d (weight-norm) done as one matmul per kernel tap
/// on shifted views of the padded input. candle's conv1d lowers this to an
/// im2col buffer (217 MB at Kokoro's largest stage, 24 times per chunk);
/// the shifted-matmul form never materialises that buffer, which is the
/// memory win on every device. Each tap matrix is pre-transposed at load.
struct FastDilatedConv1d {
    /// Per-tap weights, each `[in_ch, out_ch]`.
    taps: Vec<Tensor>,
    bias: Option<Tensor>,
    padding: usize,
    dilation: usize,
}

impl FastDilatedConv1d {
    fn from_weight_norm(
        in_ch: usize,
        out_ch: usize,
        kernel_size: usize,
        padding: usize,
        dilation: usize,
        vb: VarBuilder,
    ) -> Result<Self> {
        let weight_v = vb.get((out_ch, in_ch, kernel_size), "weight_v")?;
        let weight_g = vb.get((out_ch, 1, 1), "weight_g")?;
        let v_norm = weight_v.sqr()?.sum_keepdim(&[1usize, 2][..])?.sqrt()?;
        let weight = weight_v.broadcast_mul(&weight_g)?.broadcast_div(&v_norm)?;
        let mut taps = Vec::with_capacity(kernel_size);
        for k in 0..kernel_size {
            // weight[:, :, k] is [out_ch, in_ch]; store it transposed.
            let w_k = weight
                .narrow(2, k, 1)?
                .squeeze(2)?
                .transpose(0, 1)?
                .contiguous()?;
            taps.push(w_k);
        }
        let bias = vb
            .get(out_ch, "bias")
            .ok()
            .map(|b| b.reshape((1, 1, out_ch)))
            .transpose()?;
        Ok(Self {
            taps,
            bias,
            padding,
            dilation,
        })
    }

    /// x: [B, in_ch, T] -> [B, out_ch, T]
    fn forward(&self, x: &Tensor) -> Result<Tensor> {
        let (b, c, t) = x.dims3()?;
        // [B, T, C] with zero padding on both ends.
        let x_bt = x.transpose(1, 2)?.contiguous()?;
        let x_pad = if self.padding > 0 {
            let z = Tensor::zeros((b, self.padding, c), x.dtype(), x.device())?;
            Tensor::cat(&[&z, &x_bt, &z], 1)?
        } else {
            x_bt
        };
        let mut acc: Option<Tensor> = None;
        for (k, w_k) in self.taps.iter().enumerate() {
            let offset = k.saturating_mul(self.dilation);
            let slice = x_pad.narrow(1, offset, t)?;
            // [B*T, C] @ [C, out_ch] -> [B*T, out_ch]
            let prod = slice.reshape((b * t, c))?.matmul(w_k)?;
            acc = Some(match acc {
                Some(prev) => (prev + prod)?,
                None => prod,
            });
        }
        let out_ch = self
            .taps
            .first()
            .and_then(|w| w.dims().get(1).copied())
            .ok_or_else(|| candle_core::Error::Msg("empty conv".to_owned()))?;
        let out = acc
            .ok_or_else(|| candle_core::Error::Msg("empty conv".to_owned()))?
            .reshape((b, t, out_ch))?;
        let out = match &self.bias {
            Some(bias) => out.broadcast_add(bias)?,
            None => out,
        };
        out.transpose(1, 2)?.contiguous()
    }
}

pub struct AdaINResBlock1 {
    convs1: Vec<FastDilatedConv1d>,
    convs2: Vec<FastDilatedConv1d>,
    adain1: Vec<AdaIN1d>,
    adain2: Vec<AdaIN1d>,
    alpha1: Vec<Tensor>,
    recip_alpha1: Vec<Tensor>,
    alpha2: Vec<Tensor>,
    recip_alpha2: Vec<Tensor>,
}

impl AdaINResBlock1 {
    pub fn load(
        channels: usize,
        kernel_size: usize,
        dilations: &[usize],
        style_dim: usize,
        vb: VarBuilder,
    ) -> Result<Self> {
        let num = dilations.len();
        let mut convs1 = Vec::with_capacity(num);
        let mut convs2 = Vec::with_capacity(num);
        let mut adain1 = Vec::with_capacity(num);
        let mut adain2 = Vec::with_capacity(num);
        let mut alpha1 = Vec::with_capacity(num);
        let mut recip_alpha1 = Vec::with_capacity(num);
        let mut alpha2 = Vec::with_capacity(num);
        let mut recip_alpha2 = Vec::with_capacity(num);

        for (i, &d) in dilations.iter().enumerate() {
            let padding = (kernel_size * d - d) / 2;
            convs1.push(FastDilatedConv1d::from_weight_norm(
                channels,
                channels,
                kernel_size,
                padding,
                d,
                vb.pp(format!("convs1.{i}")),
            )?);

            convs2.push(FastDilatedConv1d::from_weight_norm(
                channels,
                channels,
                kernel_size,
                (kernel_size - 1) / 2,
                1,
                vb.pp(format!("convs2.{i}")),
            )?);

            adain1.push(AdaIN1d::load(
                style_dim,
                channels,
                vb.pp(format!("adain1.{i}")),
            )?);
            adain2.push(AdaIN1d::load(
                style_dim,
                channels,
                vb.pp(format!("adain2.{i}")),
            )?);

            let a1 = vb.get((1, channels, 1), &format!("alpha1.{i}"))?;
            let a2 = vb.get((1, channels, 1), &format!("alpha2.{i}"))?;
            recip_alpha1.push(a1.recip()?);
            recip_alpha2.push(a2.recip()?);
            alpha1.push(a1);
            alpha2.push(a2);
        }

        Ok(Self {
            convs1,
            convs2,
            adain1,
            adain2,
            alpha1,
            recip_alpha1,
            alpha2,
            recip_alpha2,
        })
    }

    /// x: [B, C, T], s: [B, style_dim]
    pub fn forward(&self, x: &Tensor, s: &Tensor) -> Result<Tensor> {
        let mut x = x.clone();
        for i in 0..self.convs1.len() {
            let mut xt = self.adain1[i].forward(&x, s)?;
            xt = snake_activation(&xt, &self.alpha1[i], &self.recip_alpha1[i])?;
            xt = self.convs1[i].forward(&xt)?;
            xt = self.adain2[i].forward(&xt, s)?;
            xt = snake_activation(&xt, &self.alpha2[i], &self.recip_alpha2[i])?;
            xt = self.convs2[i].forward(&xt)?;
            x = (&xt + &x)?;
        }
        Ok(x)
    }
}

// ---------------------------------------------------------------------------
// SineGen — sine waveform generator for F0
// ---------------------------------------------------------------------------

struct SineGen {
    sine_amp: f64,
    noise_std: f64,
    harmonic_num: usize,
    sampling_rate: f64,
    voiced_threshold: f64,
    upsample_scale: usize,
}

impl SineGen {
    fn new(
        sampling_rate: usize,
        upsample_scale: usize,
        harmonic_num: usize,
        sine_amp: f64,
        noise_std: f64,
        voiced_threshold: f64,
    ) -> Self {
        Self {
            sine_amp,
            noise_std,
            harmonic_num,
            sampling_rate: sampling_rate as f64,
            voiced_threshold,
            upsample_scale,
        }
    }

    /// f0: [B, T, 1]
    /// Returns: (sine_waves: [B, T, dim], uv: [B, T, 1])
    fn forward_with_mode(
        &self,
        f0: &Tensor,
        device: &Device,
        mode: SynthesisMode,
    ) -> Result<(Tensor, Tensor)> {
        let (b, t, _) = f0.dims3()?;
        let dim = self.harmonic_num + 1;

        // Create harmonic multipliers [1, 2, ..., harmonic_num+1]
        let harmonics: Vec<f32> = (1..=(self.harmonic_num + 1)).map(|i| i as f32).collect();
        let harmonics = Tensor::new(&harmonics[..], device)?
            .reshape((1, 1, dim))?
            .to_dtype(f0.dtype())?;

        // fn = f0 * [1, 2, ..., harmonic_num+1]  -> [B, T, dim]
        let fn_vals = f0.broadcast_mul(&harmonics)?;

        // rad_values = (fn / sampling_rate) % 1
        let sr = Tensor::new(self.sampling_rate as f32, device)?.to_dtype(f0.dtype())?;
        let mut rad_values = fn_vals.broadcast_div(&sr)?;
        // Modulo 1: fract
        rad_values = (&rad_values - &rad_values.floor()?)?;

        // Fix 2: Add initial random phase for non-fundamental harmonics
        // Python: rand_ini = torch.rand(B, dim); rand_ini[:, 0] = 0
        //         rad_values[:, 0, :] += rand_ini
        let rand_ini = rand_or_zero(mode, 0f32, 1f32, &[b, dim], device, f0.dtype())?;
        // Zero out fundamental (column 0)
        let mask_data: Vec<f32> = (0..dim).map(|i| if i == 0 { 0.0 } else { 1.0 }).collect();
        let mask = Tensor::new(&mask_data[..], device)?
            .reshape((1, dim))?
            .to_dtype(f0.dtype())?;
        let rand_ini = rand_ini.broadcast_mul(&mask)?; // [B, dim]
        let rand_ini = rand_ini.unsqueeze(1)?; // [B, 1, dim]

        // Add random phase to first timestep only
        // rad_values[:, 0:1, :] += rand_ini
        let first_step = rad_values.narrow(1, 0, 1)?; // [B, 1, dim]
        let first_step_updated = (first_step + rand_ini)?;
        let rest = rad_values.narrow(1, 1, t - 1)?; // [B, T-1, dim]
        rad_values = Tensor::cat(&[&first_step_updated, &rest], 1)?; // [B, T, dim]

        // Fix 1: Downsample → cumsum → upsample (Python's interpolation trick)
        // This prevents phase drift on long sequences.
        // Python: rad_values = F.interpolate(rad_values.T, scale_factor=1/upsample_scale, mode="linear").T
        //         phase = cumsum(rad_values, dim=1) * 2*pi
        //         phase = F.interpolate(phase.T * upsample_scale, scale_factor=upsample_scale, mode="linear").T

        // Transpose to [B, dim, T] for interpolation along T axis
        let rv_bdt = rad_values.transpose(1, 2)?.contiguous()?; // [B, dim, T]

        // GPU-native linear downsample by 1/upsample_scale
        let us = self.upsample_scale;
        let rv_down = gpu_linear_downsample(&rv_bdt, us, device, f0.dtype())?;

        // Cumsum at reduced resolution — GPU matmul-based
        let rv_down_btd = rv_down.transpose(1, 2)?; // [B, T_down, dim]
        let phase_down = rv_down_btd.cumsum(1)?;

        // GPU-native linear upsample by upsample_scale + scale
        let phase_bdt = phase_down.transpose(1, 2)?.contiguous()?; // [B, dim, T_down]
        let scale_t = Tensor::new(us as f32, device)?.to_dtype(f0.dtype())?;
        let phase_scaled = phase_bdt.broadcast_mul(&scale_t)?;
        let phase_up = gpu_linear_upsample(&phase_scaled.contiguous()?, us, t, device, f0.dtype())?;

        // Transpose back to [B, T, dim]
        let phase = phase_up.transpose(1, 2)?; // [B, T, dim]
        let two_pi = Tensor::new(2.0f32 * std::f32::consts::PI, device)?.to_dtype(f0.dtype())?;
        let phase = phase.broadcast_mul(&two_pi)?;

        let sine_amp_t = Tensor::new(self.sine_amp as f32, device)?.to_dtype(f0.dtype())?;
        let sines = phase.sin()?.broadcast_mul(&sine_amp_t)?;

        // UV (unvoiced) detection
        let uv_f64 = f0.to_dtype(DType::F32)?;
        let threshold =
            Tensor::new(self.voiced_threshold as f32, device)?.broadcast_as(uv_f64.shape())?;
        let uv = uv_f64.gt(&threshold)?.to_dtype(f0.dtype())?;

        // Noise for unvoiced regions
        let noise_amp = ((&uv * self.noise_std)? + ((1.0 - &uv)? * (self.sine_amp / 3.0))?)?;
        let noise = randn_or_zero(mode, 0f32, 1f32, sines.shape(), device, sines.dtype())?;
        let noise = noise.broadcast_mul(&noise_amp)?;

        // Final: sine * uv + noise
        let sine_waves = (sines.broadcast_mul(&uv)? + noise)?;

        Ok((sine_waves, uv))
    }
}

// ---------------------------------------------------------------------------
// SourceModuleHnNSF
// ---------------------------------------------------------------------------

pub struct SourceModuleHnNSF {
    sine_gen: SineGen,
    l_linear: nn::Linear,
    sine_amp: f64,
}

impl SourceModuleHnNSF {
    pub fn load(
        sampling_rate: usize,
        upsample_scale: usize,
        harmonic_num: usize,
        vb: VarBuilder,
    ) -> Result<Self> {
        let sine_gen = SineGen::new(
            sampling_rate,
            upsample_scale,
            harmonic_num,
            0.1,
            0.003,
            10.0,
        );
        let l_linear = nn::linear(harmonic_num + 1, 1, vb.pp("l_linear"))?;

        Ok(Self {
            sine_gen,
            l_linear,
            sine_amp: 0.1,
        })
    }

    /// x: [B, T, 1] (F0 values)
    /// Returns: (sine_merge: [B, T, 1], noise: [B, T, 1], uv: [B, T, 1])
    pub fn forward(&self, x: &Tensor) -> Result<(Tensor, Tensor, Tensor)> {
        self.forward_with_mode(x, SynthesisMode::Stochastic)
    }

    /// x: [B, T, 1] (F0 values)
    /// Returns: (sine_merge: [B, T, 1], noise: [B, T, 1], uv: [B, T, 1])
    pub fn forward_with_mode(
        &self,
        x: &Tensor,
        mode: SynthesisMode,
    ) -> Result<(Tensor, Tensor, Tensor)> {
        let device = x.device();
        // On Metal, run the whole source module on the CPU and copy the
        // result back. The sine generator accumulates phase with a cumsum
        // whose scan order differs on Metal, and the merge linear's tiny
        // rounding differences then jitter the STFT phase in near-silent
        // bins; the vocoder amplifies both (measured: Metal audio differs
        // from the CPU reference by up to 0.17 otherwise). The F0 track is
        // one channel and the merge weight is 9x1, so the transfers are
        // small. The merge below is the same linear, done manually so it
        // can run next to the CPU sine generator.
        if device.is_metal() {
            let cpu = Device::Cpu;
            let x_cpu = x.to_device(&cpu)?;
            let (sine_wavs, uv) = self.sine_gen.forward_with_mode(&x_cpu, &cpu, mode)?;
            let w = self.l_linear.weight().to_device(&cpu)?.transpose(0, 1)?;
            let mut sine_merge = sine_wavs.broadcast_matmul(&w)?;
            if let Some(bias) = self.l_linear.bias() {
                let bias = bias.to_device(&cpu)?.reshape((1, 1, 1))?;
                sine_merge = sine_merge.broadcast_add(&bias)?;
            }
            let sine_merge = sine_merge.tanh()?;
            let noise = randn_or_zero(mode, 0f32, 1f32, uv.shape(), &cpu, x.dtype())?;
            let noise = (noise * (self.sine_amp / 3.0))?;
            return Ok((
                sine_merge.to_device(device)?,
                noise.to_device(device)?,
                uv.to_device(device)?,
            ));
        }

        let (sine_wavs, uv) = self.sine_gen.forward_with_mode(x, device, mode)?;

        // Linear merge of harmonics -> single channel
        let sine_merge = self.l_linear.forward(&sine_wavs)?;
        let sine_merge = sine_merge.tanh()?;

        // Noise source
        let noise = randn_or_zero(mode, 0f32, 1f32, uv.shape(), device, x.dtype())?;
        let noise = (noise * (self.sine_amp / 3.0))?;

        Ok((sine_merge, noise, uv))
    }
}

// ---------------------------------------------------------------------------
// TorchSTFT — STFT/iSTFT using candle operations
// ---------------------------------------------------------------------------

pub struct TorchSTFT {
    filter_length: usize,
    hop_length: usize,
    win_length: usize,
    /// Hann window coefficients
    window: Vec<f32>,
    /// Pre-computed forward DFT kernels (for transform)
    fwd_cos_kernel: Tensor,
    fwd_sin_kernel: Tensor,
    /// Pre-computed inverse DFT kernels (for inverse)
    inv_cos_kernel: Tensor,
    inv_sin_kernel: Tensor,
}

impl TorchSTFT {
    pub fn new(
        filter_length: usize,
        hop_length: usize,
        win_length: usize,
        device: &Device,
        dtype: DType,
    ) -> Result<Self> {
        let n_fft = filter_length;
        let n_bins = n_fft / 2 + 1;

        // Generate Hann window
        let window: Vec<f32> = (0..win_length)
            .map(|i| {
                0.5 * (1.0 - (2.0 * std::f64::consts::PI * i as f64 / win_length as f64).cos())
                    as f32
            })
            .collect();

        // Forward DFT kernels (windowed)
        let mut fwd_cos = Vec::with_capacity(n_bins * n_fft);
        let mut fwd_sin = Vec::with_capacity(n_bins * n_fft);
        for k in 0..n_bins {
            for n in 0..n_fft {
                let angle = 2.0 * std::f64::consts::PI * k as f64 * n as f64 / n_fft as f64;
                let w = window.get(n).copied().unwrap_or(0.0) as f64;
                fwd_cos.push((angle.cos() * w) as f32);
                fwd_sin.push((-angle.sin() * w) as f32);
            }
        }

        let fwd_cos_kernel = Tensor::new(&fwd_cos[..], device)?
            .reshape((n_bins, 1, n_fft))?
            .to_dtype(dtype)?;
        let fwd_sin_kernel = Tensor::new(&fwd_sin[..], device)?
            .reshape((n_bins, 1, n_fft))?
            .to_dtype(dtype)?;

        // Inverse DFT kernels (windowed, scaled)
        let mut inv_cos = Vec::with_capacity(n_bins * n_fft);
        let mut inv_sin = Vec::with_capacity(n_bins * n_fft);
        for k in 0..n_bins {
            let scale = if k == 0 || k == n_fft / 2 {
                1.0 / n_fft as f64
            } else {
                2.0 / n_fft as f64
            };
            for n in 0..n_fft {
                let w = window.get(n).copied().unwrap_or(0.0) as f64;
                let angle = 2.0 * std::f64::consts::PI * k as f64 * n as f64 / n_fft as f64;
                inv_cos.push((scale * w * angle.cos()) as f32);
                inv_sin.push((scale * w * angle.sin()) as f32);
            }
        }

        let inv_cos_kernel = Tensor::new(&inv_cos[..], device)?
            .reshape((n_bins, 1, n_fft))?
            .to_dtype(dtype)?;
        let inv_sin_kernel = Tensor::new(&inv_sin[..], device)?
            .reshape((n_bins, 1, n_fft))?
            .to_dtype(dtype)?;

        Ok(Self {
            filter_length,
            hop_length,
            win_length,
            window,
            fwd_cos_kernel,
            fwd_sin_kernel,
            inv_cos_kernel,
            inv_sin_kernel,
        })
    }

    /// Compute STFT magnitude and phase via DFT convolution.
    ///
    /// input_data: [B, L] (time-domain signal)
    /// Returns: (magnitude: [B, n_fft/2+1, T], phase: [B, n_fft/2+1, T])
    pub fn transform(&self, input_data: &Tensor) -> Result<(Tensor, Tensor)> {
        let device = input_data.device();
        let dtype = input_data.dtype();
        // On Metal, run the transform on the CPU and copy the result back.
        // The phase of near-silent bins swings wildly with rounding-level
        // differences in the DFT convolution, and that phase (unweighted
        // by magnitude) feeds the vocoder's noise path, which amplifies
        // it. On the CPU this transform is bit-identical to the CPU
        // model's. The signal is one channel and the kernels are tiny.
        if device.is_metal() {
            let cpu = Device::Cpu;
            let cpu_stft = Self::new(
                self.filter_length,
                self.hop_length,
                self.win_length,
                &cpu,
                dtype,
            )?;
            let input_cpu = input_data.to_device(&cpu)?;
            let (magnitude, phase) = cpu_stft.transform(&input_cpu)?;
            return Ok((magnitude.to_device(device)?, phase.to_device(device)?));
        }
        let n_fft = self.filter_length;

        // Pad input for STFT framing
        let pad_amount = n_fft / 2;
        let input_padded = reflection_pad_1d(input_data, pad_amount)?;

        // [B, L] -> [B, 1, L] for conv1d
        let x = input_padded.unsqueeze(1)?;

        // Apply DFT via conv1d with pre-computed kernels
        let real = x.conv1d(&self.fwd_cos_kernel, 0, self.hop_length, 1, 1)?;
        let imag = x.conv1d(&self.fwd_sin_kernel, 0, self.hop_length, 1, 1)?;

        // Magnitude and phase
        let magnitude = (real.sqr()? + imag.sqr()?)?.sqrt()?;
        // atan2(imag, real) = atan(imag/real) with quadrant correction
        // We'll compute this element-wise via atan(imag/real) and handle signs
        // For simplicity, use the identity: phase = atan2(y, x) via:
        // Compute atan2(imag, real) on CPU since candle doesn't have atan
        let real_data = real.to_dtype(DType::F32)?.flatten_all()?.to_vec1::<f32>()?;
        let imag_data = imag.to_dtype(DType::F32)?.flatten_all()?.to_vec1::<f32>()?;
        let phase_data: Vec<f32> = imag_data
            .iter()
            .zip(real_data.iter())
            .map(|(y, x)| y.atan2(*x))
            .collect();
        let phase = Tensor::from_vec(phase_data, real.shape(), device)?.to_dtype(dtype)?;

        Ok((magnitude, phase))
    }

    /// Inverse STFT via GPU conv_transpose1d (iDFT + overlap-add in one operation).
    ///
    /// magnitude: [B, n_fft/2+1, T], phase: [B, n_fft/2+1, T]
    /// Returns: [B, 1, L] (time-domain signal with channel dim)
    pub fn inverse(&self, magnitude: &Tensor, phase: &Tensor) -> Result<Tensor> {
        let device = magnitude.device();
        let dtype = magnitude.dtype();
        let n_fft = self.filter_length;
        let win_len = self.win_length;
        let (_b, _freq, num_frames) = magnitude.dims3()?;

        // Reconstruct complex spectrum: real = mag*cos(phase), imag = mag*sin(phase)
        // No phase unwrapping needed — cos/sin are 2π-periodic.
        let real: Tensor = (magnitude * phase.cos()?)?;
        let imag: Tensor = (magnitude * phase.sin()?)?;

        // iDFT + window + overlap-add via conv_transpose1d on GPU with pre-computed kernels.
        let output = (real.conv_transpose1d(&self.inv_cos_kernel, 0, 0, self.hop_length, 1, 1)?
            - imag.conv_transpose1d(&self.inv_sin_kernel, 0, 0, self.hop_length, 1, 1)?)?;
        // output: [B, 1, output_len] where output_len = (T-1)*hop_length + n_fft

        // COLA normalization: compute window squared sum on CPU (small, depends only on
        // window params and frame count, not on the audio data).
        let output_len = output.dim(2)?;
        let mut window_sum = vec![0f32; output_len];
        for frame_idx in 0..num_frames {
            let start = frame_idx * self.hop_length;
            for n in 0..win_len.min(n_fft) {
                if start + n < output_len {
                    let w = self.window[n];
                    window_sum[start + n] += w * w;
                }
            }
        }

        // Clamp to avoid division by zero (leaves near-zero samples unchanged)
        for v in window_sum.iter_mut() {
            if *v < 1e-8 {
                *v = 1.0;
            }
        }
        let window_sum_tensor = Tensor::new(&window_sum[..], device)?
            .to_dtype(dtype)?
            .reshape((1, 1, output_len))?;
        let output = output.broadcast_div(&window_sum_tensor)?;

        // Strip padding: the forward STFT added n_fft/2 reflection padding on each side.
        let pad = n_fft / 2;
        let trimmed_len = output_len.saturating_sub(2 * pad);
        let output = output.narrow(2, pad, trimmed_len)?;

        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Generator — the main vocoder generator
// ---------------------------------------------------------------------------

/// Transposed convolution for the upsamplers (kernel `2 * stride`,
/// padding `stride / 2`) as one matmul plus a two-way overlap-add.
/// candle's Metal conv_transpose1d is a naive triple loop (about 370 ms
/// per layer on an M5); the pinned Kokoro config always uses
/// kernel = 2 * stride here. Any other shape keeps the stock layer.
struct FastUpsampleConvT1d {
    /// Weights as `[in_ch, 2 * stride * out_ch]`.
    w_mat: Tensor,
    bias: Option<Tensor>,
    out_ch: usize,
    stride: usize,
    padding: usize,
}

enum UpsampleConvT1d {
    Fast(FastUpsampleConvT1d),
    Stock(nn::ConvTranspose1d),
}

impl UpsampleConvT1d {
    fn load(
        in_ch: usize,
        out_ch: usize,
        kernel_size: usize,
        stride: usize,
        padding: usize,
        vb: VarBuilder,
    ) -> Result<Self> {
        if kernel_size != 2 * stride || stride == 0 {
            let cfg = nn::ConvTranspose1dConfig {
                stride,
                padding,
                ..Default::default()
            };
            return Ok(Self::Stock(load_weight_norm_conv_transpose1d(
                in_ch,
                out_ch,
                kernel_size,
                cfg,
                vb,
            )?));
        }
        let weight_v = vb.get((in_ch, out_ch, kernel_size), "weight_v")?;
        let weight_g = vb.get((in_ch, 1, 1), "weight_g")?;
        let v_norm = weight_v.sqr()?.sum_keepdim(&[1usize, 2][..])?.sqrt()?;
        let weight = weight_v.broadcast_mul(&weight_g)?.broadcast_div(&v_norm)?;
        // [in_ch, out_ch, 2*s] -> [in_ch, 2*s, out_ch] -> [in_ch, 2*s*out_ch]
        let w_mat = weight
            .transpose(1, 2)?
            .contiguous()?
            .reshape((in_ch, kernel_size * out_ch))?;
        let bias = vb
            .get(out_ch, "bias")
            .ok()
            .map(|b| b.reshape((1, out_ch, 1)))
            .transpose()?;
        Ok(Self::Fast(FastUpsampleConvT1d {
            w_mat,
            bias,
            out_ch,
            stride,
            padding,
        }))
    }

    fn forward(&self, x: &Tensor) -> Result<Tensor> {
        match self {
            Self::Stock(conv) => conv.forward(x),
            Self::Fast(fast) => fast.forward(x),
        }
    }
}

impl FastUpsampleConvT1d {
    /// x: [B, in_ch, T] -> [B, out_ch, T * stride]
    fn forward(&self, x: &Tensor) -> Result<Tensor> {
        let (b, in_ch, t) = x.dims3()?;
        let s = self.stride;
        if t == 0 || s == 0 {
            return Err(candle_core::Error::Msg("empty upsample input".to_owned()));
        }
        // [B*T, in_ch] @ [in_ch, 2*s*out_ch] -> [B, T, 2, s, out_ch]
        let x_bt = x.transpose(1, 2)?.contiguous()?.reshape((b * t, in_ch))?;
        let col = x_bt
            .matmul(&self.w_mat)?
            .reshape((b, t, 2, s, self.out_ch))?;
        let left = col.narrow(2, 0, 1)?.squeeze(2)?;
        let right = col.narrow(2, 1, 1)?.squeeze(2)?;
        let zero_blk = Tensor::zeros((b, 1, s, self.out_ch), x.dtype(), x.device())?;
        let left_pad = Tensor::cat(&[&left, &zero_blk], 1)?;
        let right_pad = Tensor::cat(&[&zero_blk, &right], 1)?;
        let sum = (left_pad + right_pad)?.reshape((b, (t + 1) * s, self.out_ch))?;
        let l_out = (t - 1) * s + 2 * s - 2 * self.padding;
        let trimmed = sum
            .narrow(1, self.padding, l_out)?
            .transpose(1, 2)?
            .contiguous()?;
        match &self.bias {
            Some(bias) => trimmed.broadcast_add(bias),
            None => Ok(trimmed),
        }
    }
}

pub struct Generator {
    m_source: SourceModuleHnNSF,
    ups: Vec<UpsampleConvT1d>,
    noise_convs: Vec<nn::Conv1d>,
    noise_res: Vec<AdaINResBlock1>,
    resblocks: Vec<AdaINResBlock1>,
    conv_post: nn::Conv1d,
    num_kernels: usize,
    num_upsamples: usize,
    post_n_fft: usize,
    stft: TorchSTFT,
    upsample_scale: usize,
}

impl Generator {
    pub fn load(
        style_dim: usize,
        resblock_kernel_sizes: &[usize],
        upsample_rates: &[usize],
        upsample_initial_channel: usize,
        resblock_dilation_sizes: &[Vec<usize>],
        upsample_kernel_sizes: &[usize],
        gen_istft_n_fft: usize,
        gen_istft_hop_size: usize,
        vb: VarBuilder,
    ) -> Result<Self> {
        let num_kernels = resblock_kernel_sizes.len();
        let num_upsamples = upsample_rates.len();
        let total_upsample: usize = upsample_rates.iter().product();
        let upsample_scale = total_upsample * gen_istft_hop_size;

        let m_source = SourceModuleHnNSF::load(24000, upsample_scale, 8, vb.pp("m_source"))?;

        // Upsample layers (GEMM transposed conv with weight_norm)
        let mut ups = Vec::with_capacity(num_upsamples);
        for (i, (&u, &k)) in upsample_rates
            .iter()
            .zip(upsample_kernel_sizes.iter())
            .enumerate()
        {
            let in_ch = upsample_initial_channel / (1 << i);
            let out_ch = upsample_initial_channel / (1 << (i + 1));
            ups.push(UpsampleConvT1d::load(
                in_ch,
                out_ch,
                k,
                u,
                (k - u) / 2,
                vb.pp(format!("ups.{i}")),
            )?);
        }

        // Residual blocks
        let mut resblocks = Vec::new();
        for i in 0..num_upsamples {
            let ch = upsample_initial_channel / (1 << (i + 1));
            for (j, (k, d)) in resblock_kernel_sizes
                .iter()
                .zip(resblock_dilation_sizes.iter())
                .enumerate()
            {
                resblocks.push(AdaINResBlock1::load(
                    ch,
                    *k,
                    d,
                    style_dim,
                    vb.pp(format!("resblocks.{}", i * num_kernels + j)),
                )?);
            }
        }

        // Noise convolutions and residual blocks
        let mut noise_convs = Vec::new();
        let mut noise_res = Vec::new();
        for i in 0..num_upsamples {
            let c_cur = upsample_initial_channel / (1 << (i + 1));
            if i + 1 < num_upsamples {
                let stride_f0: usize = upsample_rates[i + 1..].iter().product();
                let kernel_size = stride_f0 * 2;
                let padding = stride_f0.div_ceil(2);
                let cfg = nn::Conv1dConfig {
                    stride: stride_f0,
                    padding,
                    ..Default::default()
                };
                noise_convs.push(nn::conv1d(
                    gen_istft_n_fft + 2,
                    c_cur,
                    kernel_size,
                    cfg,
                    vb.pp(format!("noise_convs.{i}")),
                )?);
                noise_res.push(AdaINResBlock1::load(
                    c_cur,
                    7,
                    &[1, 3, 5],
                    style_dim,
                    vb.pp(format!("noise_res.{i}")),
                )?);
            } else {
                let cfg = nn::Conv1dConfig::default();
                noise_convs.push(nn::conv1d(
                    gen_istft_n_fft + 2,
                    c_cur,
                    1,
                    cfg,
                    vb.pp(format!("noise_convs.{i}")),
                )?);
                noise_res.push(AdaINResBlock1::load(
                    c_cur,
                    11,
                    &[1, 3, 5],
                    style_dim,
                    vb.pp(format!("noise_res.{i}")),
                )?);
            }
        }

        // Post convolution
        let ch = upsample_initial_channel / (1 << num_upsamples);
        let conv_post = load_weight_norm_conv1d(
            ch,
            gen_istft_n_fft + 2,
            7,
            nn::Conv1dConfig {
                padding: 3,
                ..Default::default()
            },
            vb.pp("conv_post"),
        )?;

        let stft = TorchSTFT::new(
            gen_istft_n_fft,
            gen_istft_hop_size,
            gen_istft_n_fft,
            vb.device(),
            vb.dtype(),
        )?;

        Ok(Self {
            m_source,
            ups,
            noise_convs,
            noise_res,
            resblocks,
            conv_post,
            num_kernels,
            num_upsamples,
            post_n_fft: gen_istft_n_fft,
            stft,
            upsample_scale,
        })
    }

    /// x: [B, C, T], s: [B, style_dim], f0: [B, T_f0]
    pub fn forward(&self, x: &Tensor, s: &Tensor, f0: &Tensor) -> Result<Tensor> {
        self.forward_with_mode(x, s, f0, SynthesisMode::Stochastic)
    }

    /// x: [B, C, T], s: [B, style_dim], f0: [B, T_f0]
    pub fn forward_with_mode(
        &self,
        x: &Tensor,
        s: &Tensor,
        f0: &Tensor,
        mode: SynthesisMode,
    ) -> Result<Tensor> {
        self.forward_with_mode_cancelled(x, s, f0, mode, None)
    }

    /// Like [`Self::forward_with_mode`], failing with `cancelled`
    /// between upsample stages when `cancel` is set.
    pub fn forward_with_mode_cancelled(
        &self,
        x: &Tensor,
        s: &Tensor,
        f0: &Tensor,
        mode: SynthesisMode,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<Tensor> {
        // Upsample F0 to full resolution
        let f0_up = upsample_nearest_1d_single(f0, self.upsample_scale)?; // [B, T_full]
        let f0_3d = f0_up.unsqueeze(2)?; // [B, T_full, 1]

        // Generate harmonic source
        let (har_source, _noise_source, _uv) = self.m_source.forward_with_mode(&f0_3d, mode)?;

        // har_source: [B, T_full, 1] -> [B, 1, T_full] -> [B, T_full]
        let har_source = har_source.transpose(1, 2)?.contiguous()?;
        let har_source = har_source.squeeze(1)?;

        // STFT of harmonic source
        let (har_spec, har_phase) = self.stft.transform(&har_source)?;
        // har: [B, n_fft/2+1 + n_fft/2+1, T_stft] = [B, n_fft+2, T_stft]
        let har = Tensor::cat(&[&har_spec, &har_phase], 1)?;

        let mut x = x.clone();
        for i in 0..self.num_upsamples {
            super::model::check_not_cancelled(cancel)?;
            x = nn::Activation::LeakyRelu(0.1).forward(&x)?;

            // Noise conditioning
            let mut x_source = self.noise_convs[i].forward(&har)?;
            x_source = self.noise_res[i].forward(&x_source, s)?;

            x = self.ups[i].forward(&x)?;

            // Reflection pad on last upsample
            if i == self.num_upsamples - 1 {
                x = reflection_pad_1d_channels(&x, 1, 0)?;
            }

            // Check length match — Python adds directly without trimming
            let x_len = x.dim(2)?;
            let xs_len = x_source.dim(2)?;
            if x_len != xs_len {
                // Pad the shorter one with zeros instead of truncating the longer one
                if x_len < xs_len {
                    let pad = Tensor::zeros(
                        &[x.dim(0)?, x.dim(1)?, xs_len - x_len],
                        x.dtype(),
                        x.device(),
                    )?;
                    x = Tensor::cat(&[&x, &pad], 2)?;
                } else {
                    let pad = Tensor::zeros(
                        &[x_source.dim(0)?, x_source.dim(1)?, x_len - xs_len],
                        x_source.dtype(),
                        x_source.device(),
                    )?;
                    x_source = Tensor::cat(&[&x_source, &pad], 2)?;
                }
            }
            x = (x + x_source)?;

            // Sum residual blocks
            let mut xs: Option<Tensor> = None;
            for j in 0..self.num_kernels {
                super::model::check_not_cancelled(cancel)?;
                let rb_out = self.resblocks[i * self.num_kernels + j].forward(&x, s)?;
                xs = Some(match xs {
                    Some(prev) => (prev + rb_out)?,
                    None => rb_out,
                });
            }
            let nk = Tensor::new(self.num_kernels as f32, x.device())?.to_dtype(x.dtype())?;
            let xs = xs.ok_or_else(|| {
                candle_core::Error::Msg("the decoder has no residual blocks".to_string())
            })?;
            x = xs.broadcast_div(&nk)?;
        }

        x = nn::Activation::LeakyRelu(0.01).forward(&x)?;
        x = self.conv_post.forward(&x)?;

        // Split into spec and phase
        let spec = x.narrow(1, 0, self.post_n_fft / 2 + 1)?.exp()?;
        let phase = x
            .narrow(1, self.post_n_fft / 2 + 1, self.post_n_fft / 2 + 1)?
            .sin()?;

        self.stft.inverse(&spec, &phase)
    }
}

// ---------------------------------------------------------------------------
// Decoder — top-level decoder wrapping Generator
// ---------------------------------------------------------------------------

pub struct Decoder {
    encode: AdainResBlk1d,
    decode: Vec<AdainResBlk1d>,
    f0_conv: nn::Conv1d,
    n_conv: nn::Conv1d,
    asr_res: nn::Conv1d,
    pub generator: Generator,
}

impl Decoder {
    pub fn load(
        dim_in: usize,
        style_dim: usize,
        _dim_out: usize,
        resblock_kernel_sizes: &[usize],
        upsample_rates: &[usize],
        upsample_initial_channel: usize,
        resblock_dilation_sizes: &[Vec<usize>],
        upsample_kernel_sizes: &[usize],
        gen_istft_n_fft: usize,
        gen_istft_hop_size: usize,
        vb: VarBuilder,
    ) -> Result<Self> {
        // encode: AdainResBlk1d(dim_in + 2, 1024, style_dim)
        let encode = AdainResBlk1d::load(dim_in + 2, 1024, style_dim, false, vb.pp("encode"))?;

        // decode blocks
        let mut decode = Vec::new();
        decode.push(AdainResBlk1d::load(
            1024 + 2 + 64,
            1024,
            style_dim,
            false,
            vb.pp("decode.0"),
        )?);
        decode.push(AdainResBlk1d::load(
            1024 + 2 + 64,
            1024,
            style_dim,
            false,
            vb.pp("decode.1"),
        )?);
        decode.push(AdainResBlk1d::load(
            1024 + 2 + 64,
            1024,
            style_dim,
            false,
            vb.pp("decode.2"),
        )?);
        decode.push(AdainResBlk1d::load(
            1024 + 2 + 64,
            512,
            style_dim,
            true,
            vb.pp("decode.3"),
        )?);

        // F0_conv and N_conv: weight_norm Conv1d(1, 1, 3, stride=2, padding=1)
        let conv_cfg = nn::Conv1dConfig {
            stride: 2,
            padding: 1,
            ..Default::default()
        };
        let f0_conv = load_weight_norm_conv1d(1, 1, 3, conv_cfg, vb.pp("F0_conv"))?;
        let n_conv = load_weight_norm_conv1d(1, 1, 3, conv_cfg, vb.pp("N_conv"))?;

        // asr_res: Sequential(weight_norm(Conv1d(512, 64, 1)))
        let asr_res = load_weight_norm_conv1d(512, 64, 1, Default::default(), vb.pp("asr_res.0"))?;

        let generator = Generator::load(
            style_dim,
            resblock_kernel_sizes,
            upsample_rates,
            upsample_initial_channel,
            resblock_dilation_sizes,
            upsample_kernel_sizes,
            gen_istft_n_fft,
            gen_istft_hop_size,
            vb.pp("generator"),
        )?;

        Ok(Self {
            encode,
            decode,
            f0_conv,
            n_conv,
            asr_res,
            generator,
        })
    }

    /// asr: [B, C, T], f0_curve: [B, T], n: [B, T], s: [B, style_dim]
    pub fn forward(
        &self,
        asr: &Tensor,
        f0_curve: &Tensor,
        n: &Tensor,
        s: &Tensor,
    ) -> Result<Tensor> {
        self.forward_with_mode(asr, f0_curve, n, s, SynthesisMode::Stochastic)
    }

    /// asr: [B, C, T], f0_curve: [B, T], n: [B, T], s: [B, style_dim]
    pub fn forward_with_mode(
        &self,
        asr: &Tensor,
        f0_curve: &Tensor,
        n: &Tensor,
        s: &Tensor,
        mode: SynthesisMode,
    ) -> Result<Tensor> {
        self.forward_with_mode_cancelled(asr, f0_curve, n, s, mode, None)
    }

    /// Like [`Self::forward_with_mode`], failing with `cancelled`
    /// between decoder blocks when `cancel` is set.
    pub fn forward_with_mode_cancelled(
        &self,
        asr: &Tensor,
        f0_curve: &Tensor,
        n: &Tensor,
        s: &Tensor,
        mode: SynthesisMode,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<Tensor> {
        super::model::check_not_cancelled(cancel)?;
        // F0 and N convolutions: [B, T] -> [B, 1, T] -> conv -> [B, 1, T/2]
        let f0 = self.f0_conv.forward(&f0_curve.unsqueeze(1)?)?;
        let n_out = self.n_conv.forward(&n.unsqueeze(1)?)?;

        // Concatenate [asr, F0, N] along channel dim
        let x = Tensor::cat(&[asr, &f0, &n_out], 1)?;

        let mut x = self.encode.forward(&x, s)?;
        super::model::check_not_cancelled(cancel)?;

        let asr_res = self.asr_res.forward(asr)?;

        let mut res = true;
        for block in &self.decode {
            super::model::check_not_cancelled(cancel)?;
            if res {
                x = Tensor::cat(&[&x, &asr_res, &f0, &n_out], 1)?;
            }
            x = block.forward(&x, s)?;
            if block.upsample {
                res = false;
            }
        }

        self.generator
            .forward_with_mode_cancelled(&x, s, f0_curve, mode, cancel)
    }

    /// Test-only diagnostic (step s10): run this decoder (CPU) and another
    /// (Metal) in parallel from the same inputs, each feeding its own
    /// previous output, and report the largest output difference after
    /// every sub-stage. The first sub-stage where the difference jumps
    /// is where the Metal result leaves the CPU result.
    #[cfg(test)]
    pub(crate) fn parallel_stage_diffs(
        &self,
        metal: &Self,
        metal_device: &Device,
        asr: &Tensor,
        f0_curve: &Tensor,
        n: &Tensor,
        s: &Tensor,
    ) -> Result<Vec<(String, f32, f64)>> {
        fn diff(a: &Tensor, b: &Tensor) -> Result<(f32, f64)> {
            let a = a.to_dtype(DType::F32)?.flatten_all()?.to_vec1::<f32>()?;
            let b = b.to_dtype(DType::F32)?.flatten_all()?.to_vec1::<f32>()?;
            let mut max = 0.0f32;
            let mut sum = 0.0f64;
            for (x, y) in a.iter().zip(b.iter()) {
                let d = (x - y).abs();
                if d > max {
                    max = d;
                }
                sum += f64::from(d);
            }
            let mean = if a.is_empty() {
                0.0
            } else {
                sum / a.len() as f64
            };
            Ok((max, mean))
        }
        let mut diffs: Vec<(String, f32, f64)> = Vec::new();
        let mut push = |label: &str, a: &Tensor, b: &Tensor| -> Result<()> {
            let (max, mean) = diff(a, b)?;
            diffs.push((label.to_string(), max, mean));
            Ok(())
        };
        let mdev = metal_device;
        let asr_m = asr.to_device(mdev)?;
        let f0_m = f0_curve.to_device(mdev)?;
        let n_m = n.to_device(mdev)?;
        let s_m = s.to_device(mdev)?;

        let f0c = self.f0_conv.forward(&f0_curve.unsqueeze(1)?)?;
        let f0cm = metal.f0_conv.forward(&f0_m.unsqueeze(1)?)?;
        push("f0_conv", &f0c, &f0cm)?;
        let nc = self.n_conv.forward(&n.unsqueeze(1)?)?;
        let ncm = metal.n_conv.forward(&n_m.unsqueeze(1)?)?;
        push("n_conv", &nc, &ncm)?;

        let x_cat = Tensor::cat(&[asr, &f0c, &nc], 1)?;
        let x_cat_m = Tensor::cat(&[&asr_m, &f0cm, &ncm], 1)?;
        let mut x = self.encode.forward(&x_cat, s)?;
        let mut xm = metal.encode.forward(&x_cat_m, &s_m)?;
        push("encode", &x, &xm)?;

        let asr_res = self.asr_res.forward(asr)?;
        let asr_res_m = metal.asr_res.forward(&asr_m)?;
        push("asr_res", &asr_res, &asr_res_m)?;

        let mut res = true;
        for (bi, block) in self.decode.iter().enumerate() {
            if res {
                x = Tensor::cat(&[&x, &asr_res, &f0c, &nc], 1)?;
                xm = Tensor::cat(&[&xm, &asr_res_m, &f0cm, &ncm], 1)?;
            }
            x = block.forward(&x, s)?;
            xm = metal.decode[bi].forward(&xm, &s_m)?;
            push(&format!("decode.{bi}"), &x, &xm)?;
            if block.upsample {
                res = false;
            }
        }

        // Generator, in parallel, sub-stage by sub-stage.
        let gen = &self.generator;
        let genm = &metal.generator;
        let source = |g: &Generator, f0c: &Tensor| -> Result<Tensor> {
            let f0_up = upsample_nearest_1d_single(f0c, g.upsample_scale)?;
            let (har, _, _) = g
                .m_source
                .forward_with_mode(&f0_up.unsqueeze(2)?, SynthesisMode::Deterministic)?;
            let har2d = har.transpose(1, 2)?.contiguous()?.squeeze(1)?;
            let (spec, phase) = g.stft.transform(&har2d)?;
            Tensor::cat(&[&spec, &phase], 1)
        };
        let har = source(gen, f0_curve)?;
        let harm = source(genm, &f0_m)?;
        push("gen_har_stft", &har, &harm)?;
        let mut xg = x;
        let mut xgm = xm;
        for i in 0..gen.num_upsamples {
            let (next, subs) = probe_gen_stage(gen, xg.clone(), &har, s, i)?;
            let (nextm, subsm) = probe_gen_stage(genm, xgm.clone(), &harm, &s_m, i)?;
            for ((label, a), (_, b)) in subs.iter().zip(subsm.iter()) {
                push(&format!("gen_{label}"), a, b)?;
            }
            xg = next;
            xgm = nextm;
        }
        let post = gen
            .conv_post
            .forward(&nn::Activation::LeakyRelu(0.01).forward(&xg)?)?;
        let postm = genm
            .conv_post
            .forward(&nn::Activation::LeakyRelu(0.01).forward(&xgm)?)?;
        push("gen_conv_post", &post, &postm)?;
        let spec = post.narrow(1, 0, gen.post_n_fft / 2 + 1)?.exp()?;
        let phase = post
            .narrow(1, gen.post_n_fft / 2 + 1, gen.post_n_fft / 2 + 1)?
            .sin()?;
        let specm = postm.narrow(1, 0, genm.post_n_fft / 2 + 1)?.exp()?;
        let phasem = postm
            .narrow(1, genm.post_n_fft / 2 + 1, genm.post_n_fft / 2 + 1)?
            .sin()?;
        let inv = gen.stft.inverse(&spec, &phase)?;
        let invm = genm.stft.inverse(&specm, &phasem)?;
        push("gen_inverse", &inv, &invm)?;
        Ok(diffs)
    }
}

/// One generator upsample stage, returning the stage output and each
/// sub-stage tensor. Test-only helper for `parallel_stage_diffs`.
#[cfg(test)]
fn probe_gen_stage(
    gen: &Generator,
    x: Tensor,
    har: &Tensor,
    s: &Tensor,
    i: usize,
) -> Result<(Tensor, Vec<(String, Tensor)>)> {
    let mut subs: Vec<(String, Tensor)> = Vec::new();
    let x = nn::Activation::LeakyRelu(0.1).forward(&x)?;
    let mut x_source = gen.noise_convs[i].forward(har)?;
    subs.push((format!("{i}_noise_conv"), x_source.clone()));
    x_source = gen.noise_res[i].forward(&x_source, s)?;
    subs.push((format!("{i}_noise_res"), x_source.clone()));
    let mut xu = gen.ups[i].forward(&x)?;
    subs.push((format!("{i}_ups"), xu.clone()));
    if i == gen.num_upsamples - 1 {
        xu = reflection_pad_1d_channels(&xu, 1, 0)?;
    }
    let x_len = xu.dim(2)?;
    let xs_len = x_source.dim(2)?;
    if x_len != xs_len {
        if x_len < xs_len {
            let pad = Tensor::zeros(
                &[xu.dim(0)?, xu.dim(1)?, xs_len - x_len],
                xu.dtype(),
                xu.device(),
            )?;
            xu = Tensor::cat(&[&xu, &pad], 2)?;
        } else {
            let pad = Tensor::zeros(
                &[x_source.dim(0)?, x_source.dim(1)?, x_len - xs_len],
                x_source.dtype(),
                x_source.device(),
            )?;
            x_source = Tensor::cat(&[&x_source, &pad], 2)?;
        }
    }
    let x = (xu + x_source)?;
    subs.push((format!("{i}_add"), x.clone()));
    let mut sum: Option<Tensor> = None;
    for j in 0..gen.num_kernels {
        let rb = gen.resblocks[i * gen.num_kernels + j].forward(&x, s)?;
        subs.push((format!("{i}_res{j}"), rb.clone()));
        sum = Some(match sum {
            Some(prev) => (prev + rb)?,
            None => rb,
        });
    }
    let nk = Tensor::new(gen.num_kernels as f32, x.device())?.to_dtype(x.dtype())?;
    let x = sum
        .ok_or_else(|| candle_core::Error::Msg("no resblocks".to_owned()))?
        .broadcast_div(&nk)?;
    subs.push((format!("{i}_stageout"), x.clone()));
    Ok((x, subs))
}

// ---------------------------------------------------------------------------
// Helper functions
// ---------------------------------------------------------------------------

/// Nearest-neighbor 1D upsampling for a 2D tensor [B, T] -> [B, T*factor]
fn upsample_nearest_1d_single(x: &Tensor, factor: usize) -> Result<Tensor> {
    let (b, t) = x.dims2()?;
    let x = x.unsqueeze(2)?; // [B, T, 1]
    let x = x.expand(&[b, t, factor])?; // [B, T, factor]
    x.reshape(&[b, t * factor])
}

/// Reflection padding for 1D signal [B, L]
fn reflection_pad_1d(x: &Tensor, pad: usize) -> Result<Tensor> {
    let (_b, l) = x.dims2()?;
    if pad == 0 {
        return Ok(x.clone());
    }
    // Left pad: reflect indices [pad, pad-1, ..., 1]
    let mut parts = Vec::new();
    if pad > 0 {
        let left = x.narrow(1, 1, pad)?.contiguous()?.flip(&[1])?;
        parts.push(left);
    }
    parts.push(x.clone());
    if pad > 0 {
        let right = x.narrow(1, l - pad - 1, pad)?.contiguous()?.flip(&[1])?;
        parts.push(right);
    }
    Tensor::cat(&parts, 1)
}

/// Reflection padding for 3D channels-first [B, C, T] with asymmetric padding
fn reflection_pad_1d_channels(x: &Tensor, pad_left: usize, pad_right: usize) -> Result<Tensor> {
    let (_b, _c, t) = x.dims3()?;
    let mut parts = Vec::new();

    if pad_left > 0 {
        let left = x.narrow(2, 1, pad_left)?.contiguous()?.flip(&[2])?;
        parts.push(left);
    }
    parts.push(x.clone());
    if pad_right > 0 {
        let right = x
            .narrow(2, t - pad_right - 1, pad_right)?
            .contiguous()?
            .flip(&[2])?;
        parts.push(right);
    }
    Tensor::cat(&parts, 2)
}

/// GPU-native linear downsample of [B, C, T] by factor N.
/// Equivalent to F.interpolate(x, scale_factor=1/N, mode='linear').
/// Uses gather + lerp pattern: for each output position, blend two input positions.
fn gpu_linear_downsample(
    x: &Tensor,
    factor: usize,
    device: &Device,
    dtype: DType,
) -> Result<Tensor> {
    let (b, c, t_in) = x.dims3()?;
    let t_out = (t_in as f64 / factor as f64).floor() as usize;
    if t_out == 0 {
        return Tensor::zeros(&[b, c, 1], dtype, device);
    }

    // Compute source positions: src = (i + 0.5) * factor - 0.5
    // and split into integer index + fractional blend weight
    let mut lo_indices = Vec::with_capacity(t_out);
    let mut fracs = Vec::with_capacity(t_out);
    for i in 0..t_out {
        let src = (i as f64 + 0.5) * factor as f64 - 0.5;
        let src = src.max(0.0).min((t_in - 1) as f64);
        let lo = src.floor() as u32;
        let _hi_idx = ((lo + 1) as usize).min(t_in - 1) as u32;
        let frac = (src - lo as f64) as f32;
        lo_indices.push(lo);
        fracs.push(frac);
    }

    // Build index tensors and blend weights on GPU
    let lo_t = Tensor::new(&lo_indices[..], device)?; // [t_out]
    let frac_t = Tensor::new(&fracs[..], device)?
        .to_dtype(dtype)?
        .reshape(&[1, 1, t_out])?; // [1, 1, t_out] for broadcast

    // Gather: x[:, :, lo] and x[:, :, lo+1]
    let hi_indices: Vec<u32> = lo_indices
        .iter()
        .map(|&lo| (lo + 1).min(t_in as u32 - 1))
        .collect();
    let hi_t = Tensor::new(&hi_indices[..], device)?;

    let x_lo = x.index_select(&lo_t, 2)?; // [B, C, t_out]
    let x_hi = x.index_select(&hi_t, 2)?; // [B, C, t_out]

    // Linear blend: (1 - frac) * lo + frac * hi
    let one_minus_frac = (1.0f64 - &frac_t)?;
    let result = (x_lo.broadcast_mul(&one_minus_frac)? + x_hi.broadcast_mul(&frac_t)?)?;
    Ok(result)
}

/// GPU-native linear upsample of [B, C, T_in] to T_out.
/// Equivalent to F.interpolate(x, size=t_out, mode='linear') with scale_factor semantics.
fn gpu_linear_upsample(
    x: &Tensor,
    factor: usize,
    t_out: usize,
    device: &Device,
    dtype: DType,
) -> Result<Tensor> {
    let (b, c, t_in) = x.dims3()?;
    if t_in == 0 || t_out == 0 {
        return Tensor::zeros(&[b, c, t_out], dtype, device);
    }

    // Source positions: src = (i + 0.5) / factor - 0.5
    let scale = factor as f64;
    let mut lo_indices = Vec::with_capacity(t_out);
    let mut fracs = Vec::with_capacity(t_out);
    for i in 0..t_out {
        let src = (i as f64 + 0.5) / scale - 0.5;
        let src = src.max(0.0).min((t_in - 1) as f64);
        let lo = src.floor() as u32;
        let frac = (src - lo as f64) as f32;
        lo_indices.push(lo);
        fracs.push(frac);
    }

    let lo_t = Tensor::new(&lo_indices[..], device)?;
    let frac_t = Tensor::new(&fracs[..], device)?
        .to_dtype(dtype)?
        .reshape(&[1, 1, t_out])?;

    let hi_indices: Vec<u32> = lo_indices
        .iter()
        .map(|&lo| (lo + 1).min(t_in as u32 - 1))
        .collect();
    let hi_t = Tensor::new(&hi_indices[..], device)?;

    let x_lo = x.index_select(&lo_t, 2)?;
    let x_hi = x.index_select(&hi_t, 2)?;

    let one_minus_frac = (1.0f64 - &frac_t)?;
    let result = (x_lo.broadcast_mul(&one_minus_frac)? + x_hi.broadcast_mul(&frac_t)?)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::{
        rand_or_zero, randn_or_zero, FastDilatedConv1d, FastUpsampleConvT1d, SynthesisMode,
    };
    use candle_core::{DType, Device, Module, Result, Tensor};
    use candle_nn::{self as nn, VarBuilder};

    fn pseudo_random(n: usize, seed: u32) -> Vec<f32> {
        let mut state = seed.max(1);
        (0..n)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((state >> 8) as f32 / 16_777_216.0) - 0.5
            })
            .collect()
    }

    fn max_abs_diff(a: &Tensor, b: &Tensor) -> Result<f32> {
        let d = (a - b)?;
        let m = d.abs()?.max_all()?;
        Ok(m.to_scalar::<f32>()?)
    }

    #[test]
    fn deterministic_uniform_source_returns_zeros() -> Result<()> {
        let tensor = rand_or_zero(
            SynthesisMode::Deterministic,
            0.0,
            1.0,
            (2, 3),
            &Device::Cpu,
            DType::F32,
        )?;

        assert_eq!(tensor.dims(), &[2, 3]);
        assert_eq!(tensor.to_vec2::<f32>()?, vec![vec![0.0; 3], vec![0.0; 3]]);
        Ok(())
    }

    #[test]
    fn deterministic_normal_source_returns_zeros() -> Result<()> {
        let tensor = randn_or_zero(
            SynthesisMode::Deterministic,
            0.0,
            1.0,
            (2, 3),
            &Device::Cpu,
            DType::F32,
        )?;

        assert_eq!(tensor.dims(), &[2, 3]);
        assert_eq!(tensor.to_vec2::<f32>()?, vec![vec![0.0; 3], vec![0.0; 3]]);
        Ok(())
    }

    #[test]
    fn stochastic_sources_keep_requested_shape() -> Result<()> {
        let uniform = rand_or_zero(
            SynthesisMode::Stochastic,
            0.0,
            1.0,
            (2, 3),
            &Device::Cpu,
            DType::F32,
        )?;
        let normal = randn_or_zero(
            SynthesisMode::Stochastic,
            0.0,
            1.0,
            (2, 3),
            &Device::Cpu,
            DType::F32,
        )?;

        assert_eq!(uniform.dims(), &[2, 3]);
        assert_eq!(normal.dims(), &[2, 3]);
        Ok(())
    }

    /// Diagnostic for step s10: like the model-level probe, but inside the
    /// decoder/generator, feeding each sub-stage the CPU sub-stage's
    /// output copied to Metal so the first divergent sub-stage shows.
    #[test]
    #[ignore = "needs the downloaded Kokoro files and a Metal device"]
    #[cfg(target_os = "macos")]
    fn m107_s10_probe_decoder_cpu_vs_metal() {
        use super::{Decoder, Generator};
        use candle_core::{Module, Tensor};
        use candle_nn::VarBuilder;

        fn cmp(label: &str, cpu: &Tensor, metal: &Tensor) {
            let a = cpu
                .to_dtype(DType::F32)
                .and_then(|t| t.flatten_all())
                .and_then(|t| t.to_vec1::<f32>());
            let b = metal
                .to_dtype(DType::F32)
                .and_then(|t| t.flatten_all())
                .and_then(|t| t.to_vec1::<f32>());
            match (a, b) {
                (Ok(a), Ok(b)) if a.len() == b.len() => {
                    let mut max = 0.0f32;
                    let mut sum = 0.0f64;
                    for (x, y) in a.iter().zip(b.iter()) {
                        let d = (x - y).abs();
                        if d > max {
                            max = d;
                        }
                        sum += f64::from(d);
                    }
                    let mean = if a.is_empty() {
                        0.0
                    } else {
                        sum / a.len() as f64
                    };
                    println!("{label}: max {max:.6} mean {mean:.8} n {}", a.len());
                }
                (a, b) => println!("{label}: shapes/readback differ cpu={a:?} metal={b:?}"),
            }
        }
        fn vals(n: usize, seed: u32, scale: f32) -> Vec<f32> {
            let mut state = seed.max(1);
            (0..n)
                .map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (((state >> 8) as f32 / 16_777_216.0) - 0.5) * scale
                })
                .collect()
        }

        let dir = std::env::var("COURSECRAFT_KOKORO_DIR")
            .expect("Set COURSECRAFT_KOKORO_DIR to downloaded Kokoro weights");
        let config_text = std::fs::read_to_string(format!("{dir}/config.json")).expect("config");
        let config: super::super::config::ModelConfig =
            serde_json::from_str(&config_text).expect("parse config");
        let weights = std::fs::read(format!("{dir}/kokoro-v1_0.safetensors")).expect("weights");
        let cpu_dev = Device::Cpu;
        let metal_dev = Device::new_metal(0).expect("metal device");
        let load_decoder = |device: &Device, weights: &[u8]| -> Decoder {
            let vb = VarBuilder::from_buffered_safetensors(weights.to_vec(), DType::F32, device)
                .expect("vb");
            let istft = &config.istftnet;
            Decoder::load(
                config.hidden_dim,
                config.style_dim,
                config.n_mels,
                &istft.resblock_kernel_sizes,
                &istft.upsample_rates,
                istft.upsample_initial_channel,
                &istft.resblock_dilation_sizes,
                &istft.upsample_kernel_sizes,
                istft.gen_istft_n_fft,
                istft.gen_istft_hop_size,
                vb.pp("decoder"),
            )
            .expect("load decoder")
        };
        let cpu = load_decoder(&cpu_dev, &weights);
        let metal = load_decoder(&metal_dev, &weights);
        let frames = 147usize;
        let asr_cpu =
            Tensor::from_vec(vals(512 * frames, 3, 0.4), (1, 512, frames), &cpu_dev).expect("asr");
        let f0_curve_cpu = Tensor::from_vec(
            (0..2 * frames)
                .map(|i| 90.0 + 40.0 * (i as f32 * 0.11).sin())
                .collect::<Vec<_>>(),
            (1, 2 * frames),
            &cpu_dev,
        )
        .expect("f0 curve");
        let n_cpu =
            Tensor::from_vec(vals(2 * frames, 5, 0.6), (1, 2 * frames), &cpu_dev).expect("n");
        let s_cpu = Tensor::from_vec(vals(128, 7, 0.4), (1, 128), &cpu_dev).expect("s");
        let to_metal = |t: &Tensor| t.to_device(&metal_dev).expect("copy to metal");

        let f0c_cpu = cpu
            .f0_conv
            .forward(&f0_curve_cpu.unsqueeze(1).expect("u"))
            .expect("f0_conv cpu");
        let f0c_metal = metal
            .f0_conv
            .forward(&to_metal(&f0_curve_cpu.unsqueeze(1).expect("u")))
            .expect("f0_conv metal");
        cmp("f0_conv", &f0c_cpu, &f0c_metal);
        let nc_cpu = cpu
            .n_conv
            .forward(&n_cpu.unsqueeze(1).expect("u"))
            .expect("n_conv cpu");
        let nc_metal = metal
            .n_conv
            .forward(&to_metal(&n_cpu.unsqueeze(1).expect("u")))
            .expect("n_conv metal");
        cmp("n_conv", &nc_cpu, &nc_metal);

        let x_cat = Tensor::cat(&[&asr_cpu, &f0c_cpu, &nc_cpu], 1).expect("cat");
        let enc_cpu = cpu.encode.forward(&x_cat, &s_cpu).expect("encode cpu");
        let enc_metal = metal
            .encode
            .forward(&to_metal(&x_cat), &to_metal(&s_cpu))
            .expect("encode metal");
        cmp("encode", &enc_cpu, &enc_metal);

        let asr_res_cpu = cpu.asr_res.forward(&asr_cpu).expect("asr_res cpu");
        let asr_res_metal = metal
            .asr_res
            .forward(&to_metal(&asr_cpu))
            .expect("asr_res metal");
        cmp("asr_res", &asr_res_cpu, &asr_res_metal);

        // Decode blocks, each isolated on the CPU trajectory.
        let mut x_cpu = enc_cpu.clone();
        let mut res = true;
        for (bi, block) in cpu.decode.iter().enumerate() {
            let block_in = if res {
                Tensor::cat(&[&x_cpu, &asr_res_cpu, &f0c_cpu, &nc_cpu], 1).expect("cat block")
            } else {
                x_cpu.clone()
            };
            let out_cpu = block.forward(&block_in, &s_cpu).expect("decode block cpu");
            let out_metal = metal.decode[bi]
                .forward(&to_metal(&block_in), &to_metal(&s_cpu))
                .expect("decode block metal");
            cmp(
                &format!("decode.{bi} upsample={}", block.upsample),
                &out_cpu,
                &out_metal,
            );
            x_cpu = out_cpu;
            if block.upsample {
                res = false;
            }
        }

        // Generator on the same (CPU) input.
        let gen_cpu = cpu
            .generator
            .forward_with_mode(&x_cpu, &s_cpu, &f0_curve_cpu, SynthesisMode::Deterministic)
            .expect("generator cpu");
        let gen_metal = metal
            .generator
            .forward_with_mode(
                &to_metal(&x_cpu),
                &to_metal(&s_cpu),
                &to_metal(&f0_curve_cpu),
                SynthesisMode::Deterministic,
            )
            .expect("generator metal");
        cmp("generator(whole)", &gen_cpu, &gen_metal);

        // Sub-stages of the generator, isolated on the CPU trajectory.
        let g: &Generator = &cpu.generator;
        let gm: &Generator = &metal.generator;
        let f0_up =
            super::upsample_nearest_1d_single(&f0_curve_cpu, g.upsample_scale).expect("f0 up");
        let f0_3d = f0_up.unsqueeze(2).expect("f0 3d");
        let (har_cpu, _, _) = g
            .m_source
            .forward_with_mode(&f0_3d, SynthesisMode::Deterministic)
            .expect("m_source cpu");
        let (har_metal, _, _) = gm
            .m_source
            .forward_with_mode(&to_metal(&f0_3d), SynthesisMode::Deterministic)
            .expect("m_source metal");
        cmp("m_source(sinegen)", &har_cpu, &har_metal);
        let har2d = har_cpu
            .transpose(1, 2)
            .expect("t")
            .contiguous()
            .expect("c")
            .squeeze(1)
            .expect("sq");
        let (spec_cpu, phase_cpu) = g.stft.transform(&har2d).expect("stft cpu");
        let (spec_metal, phase_metal) = gm.stft.transform(&to_metal(&har2d)).expect("stft metal");
        cmp("stft_magnitude", &spec_cpu, &spec_metal);
        cmp("stft_phase", &phase_cpu, &phase_metal);
        let har_spec = Tensor::cat(&[&spec_cpu, &phase_cpu], 1).expect("har cat");
        let mut xg_cpu = x_cpu.clone();
        for i in 0..g.num_upsamples {
            let act_cpu = nn::Activation::LeakyRelu(0.1)
                .forward(&xg_cpu)
                .expect("act");
            let xs_cpu = g.noise_convs[i].forward(&har_spec).expect("noise_conv cpu");
            let xs_metal = gm.noise_convs[i]
                .forward(&to_metal(&har_spec))
                .expect("noise_conv metal");
            cmp(&format!("noise_convs.{i}"), &xs_cpu, &xs_metal);
            let xsr_cpu = g.noise_res[i]
                .forward(&xs_cpu, &s_cpu)
                .expect("noise_res cpu");
            let xsr_metal = gm.noise_res[i]
                .forward(&to_metal(&xs_cpu), &to_metal(&s_cpu))
                .expect("noise_res metal");
            cmp(&format!("noise_res.{i}"), &xsr_cpu, &xsr_metal);
            let up_cpu = g.ups[i].forward(&act_cpu).expect("ups cpu");
            let up_metal = gm.ups[i].forward(&to_metal(&act_cpu)).expect("ups metal");
            cmp(&format!("ups.{i}"), &up_cpu, &up_metal);
            // Full stage on the CPU trajectory (pads lengths like forward).
            let mut x_stage = up_cpu.clone();
            let mut xsrc_stage = xsr_cpu.clone();
            if i == g.num_upsamples - 1 {
                x_stage = super::reflection_pad_1d_channels(&x_stage, 1, 0).expect("reflect");
            }
            let x_len = x_stage.dim(2).expect("xl");
            let xs_len = xsrc_stage.dim(2).expect("xsl");
            if x_len != xs_len {
                if x_len < xs_len {
                    let pad = Tensor::zeros(
                        &[
                            x_stage.dim(0).expect("b"),
                            x_stage.dim(1).expect("c"),
                            xs_len - x_len,
                        ],
                        x_stage.dtype(),
                        x_stage.device(),
                    )
                    .expect("pad");
                    x_stage = Tensor::cat(&[&x_stage, &pad], 2).expect("cat pad");
                } else {
                    let pad = Tensor::zeros(
                        &[
                            xsrc_stage.dim(0).expect("b"),
                            xsrc_stage.dim(1).expect("c"),
                            x_len - xs_len,
                        ],
                        xsrc_stage.dtype(),
                        xsrc_stage.device(),
                    )
                    .expect("pad");
                    xsrc_stage = Tensor::cat(&[&xsrc_stage, &pad], 2).expect("cat pad");
                }
            }
            xg_cpu = (x_stage + xsrc_stage).expect("stage add");
            let mut sum: Option<Tensor> = None;
            for j in 0..g.num_kernels {
                let rb = &g.resblocks[i * g.num_kernels + j];
                let rb_cpu = rb.forward(&xg_cpu, &s_cpu).expect("resblock cpu");
                let rb_metal = gm.resblocks[i * g.num_kernels + j]
                    .forward(&to_metal(&xg_cpu), &to_metal(&s_cpu))
                    .expect("resblock metal");
                cmp(
                    &format!("resblocks.{}.{}", i * g.num_kernels + j, j),
                    &rb_cpu,
                    &rb_metal,
                );
                sum = Some(match sum {
                    Some(prev) => (prev + rb_cpu).expect("sum"),
                    None => rb_cpu,
                });
            }
            let nk = Tensor::new(g.num_kernels as f32, xg_cpu.device())
                .expect("nk")
                .to_dtype(xg_cpu.dtype())
                .expect("nk dt");
            xg_cpu = sum.expect("sum ok").broadcast_div(&nk).expect("div");
        }
        let post_cpu = g
            .conv_post
            .forward(
                &nn::Activation::LeakyRelu(0.01)
                    .forward(&xg_cpu)
                    .expect("act2"),
            )
            .expect("conv_post cpu");
        let post_metal = gm
            .conv_post
            .forward(&to_metal(
                &nn::Activation::LeakyRelu(0.01)
                    .forward(&xg_cpu)
                    .expect("act2"),
            ))
            .expect("conv_post metal");
        cmp("conv_post", &post_cpu, &post_metal);

        // iSTFT inverse on the CPU conv_post output copied across.
        let spec_cpu = post_cpu
            .narrow(1, 0, g.post_n_fft / 2 + 1)
            .expect("spec narrow")
            .exp()
            .expect("spec exp");
        let phase_cpu = post_cpu
            .narrow(1, g.post_n_fft / 2 + 1, g.post_n_fft / 2 + 1)
            .expect("phase narrow")
            .sin()
            .expect("phase sin");
        let inv_cpu = g.stft.inverse(&spec_cpu, &phase_cpu).expect("inverse cpu");
        let inv_metal = gm
            .stft
            .inverse(&to_metal(&spec_cpu), &to_metal(&phase_cpu))
            .expect("inverse metal");
        cmp("stft_inverse", &inv_cpu, &inv_metal);

        // Parallel trajectory: each device feeds its own previous output,
        // comparing after every sub-stage to spot compounding blow-ups.
        let har_metal2d = har_metal
            .transpose(1, 2)
            .expect("t")
            .contiguous()
            .expect("c")
            .squeeze(1)
            .expect("sq");
        let (mspec_cpu, mphase_cpu) = g.stft.transform(&har2d).expect("stft cpu2");
        let (mspec_metal, mphase_metal) = gm.stft.transform(&har_metal2d).expect("stft metal2");
        let har_cpu_cat = Tensor::cat(&[&mspec_cpu, &mphase_cpu], 1).expect("cat cpu");
        let har_metal_cat = Tensor::cat(&[&mspec_metal, &mphase_metal], 1).expect("cat metal");
        let mut xp_cpu = x_cpu.clone();
        let mut xp_metal = to_metal(&x_cpu);
        let s_metal = to_metal(&s_cpu);
        for i in 0..g.num_upsamples {
            let act_cpu = nn::Activation::LeakyRelu(0.1)
                .forward(&xp_cpu)
                .expect("p act cpu");
            let act_metal = nn::Activation::LeakyRelu(0.1)
                .forward(&xp_metal)
                .expect("p act metal");
            cmp(&format!("par{i}_act"), &act_cpu, &act_metal);
            let nsrc_cpu = g.noise_res[i]
                .forward(
                    &g.noise_convs[i].forward(&har_cpu_cat).expect("p nc"),
                    &s_cpu,
                )
                .expect("p nr cpu");
            let nsrc_metal = gm.noise_res[i]
                .forward(
                    &gm.noise_convs[i].forward(&har_metal_cat).expect("p nc m"),
                    &s_metal,
                )
                .expect("p nr metal");
            cmp(&format!("par{i}_noise"), &nsrc_cpu, &nsrc_metal);
            let up_cpu = g.ups[i].forward(&act_cpu).expect("p ups cpu");
            let up_metal = gm.ups[i].forward(&act_metal).expect("p ups metal");
            cmp(&format!("par{i}_ups"), &up_cpu, &up_metal);
            let mut xs_cpu = up_cpu.clone();
            let mut xs_metal = up_metal.clone();
            let mut xsrc_cpu = nsrc_cpu.clone();
            let mut xsrc_metal = nsrc_metal.clone();
            if i == g.num_upsamples - 1 {
                xs_cpu = super::reflection_pad_1d_channels(&xs_cpu, 1, 0).expect("p reflect");
                xs_metal = super::reflection_pad_1d_channels(&xs_metal, 1, 0).expect("p reflect m");
            }
            let line = |a: &Tensor, b: &Tensor| -> (usize, usize) {
                (a.dim(2).expect("l"), b.dim(2).expect("l"))
            };
            let (x_len, xs_len) = line(&xs_cpu, &xsrc_cpu);
            if x_len != xs_len {
                if x_len < xs_len {
                    let pad = Tensor::zeros(
                        &[
                            xs_cpu.dim(0).expect("b"),
                            xs_cpu.dim(1).expect("c"),
                            xs_len - x_len,
                        ],
                        xs_cpu.dtype(),
                        xs_cpu.device(),
                    )
                    .expect("pad");
                    xs_cpu = Tensor::cat(&[&xs_cpu, &pad], 2).expect("cat");
                    let pad = Tensor::zeros(
                        &[
                            xs_metal.dim(0).expect("b"),
                            xs_metal.dim(1).expect("c"),
                            xs_len - x_len,
                        ],
                        xs_metal.dtype(),
                        xs_metal.device(),
                    )
                    .expect("pad");
                    xs_metal = Tensor::cat(&[&xs_metal, &pad], 2).expect("cat");
                } else {
                    let pad = Tensor::zeros(
                        &[
                            xsrc_cpu.dim(0).expect("b"),
                            xsrc_cpu.dim(1).expect("c"),
                            x_len - xs_len,
                        ],
                        xsrc_cpu.dtype(),
                        xsrc_cpu.device(),
                    )
                    .expect("pad");
                    xsrc_cpu = Tensor::cat(&[&xsrc_cpu, &pad], 2).expect("cat");
                    let pad = Tensor::zeros(
                        &[
                            xsrc_metal.dim(0).expect("b"),
                            xsrc_metal.dim(1).expect("c"),
                            x_len - xs_len,
                        ],
                        xsrc_metal.dtype(),
                        xsrc_metal.device(),
                    )
                    .expect("pad");
                    xsrc_metal = Tensor::cat(&[&xsrc_metal, &pad], 2).expect("cat");
                }
            }
            xp_cpu = (xs_cpu + xsrc_cpu).expect("p add cpu");
            xp_metal = (xs_metal + xsrc_metal).expect("p add metal");
            cmp(&format!("par{i}_add"), &xp_cpu, &xp_metal);
            let mut sum_cpu: Option<Tensor> = None;
            let mut sum_metal: Option<Tensor> = None;
            for j in 0..g.num_kernels {
                let rb_cpu = g.resblocks[i * g.num_kernels + j]
                    .forward(&xp_cpu, &s_cpu)
                    .expect("p rb cpu");
                let rb_metal = gm.resblocks[i * g.num_kernels + j]
                    .forward(&xp_metal, &s_metal)
                    .expect("p rb metal");
                cmp(&format!("par{i}_resblock{j}"), &rb_cpu, &rb_metal);
                sum_cpu = Some(match sum_cpu {
                    Some(prev) => (prev + rb_cpu).expect("s"),
                    None => rb_cpu,
                });
                sum_metal = Some(match sum_metal {
                    Some(prev) => (prev + rb_metal).expect("s"),
                    None => rb_metal,
                });
            }
            let nkc = Tensor::new(g.num_kernels as f32, xp_cpu.device())
                .expect("nk")
                .to_dtype(xp_cpu.dtype())
                .expect("nkdt");
            let nkm = Tensor::new(g.num_kernels as f32, xp_metal.device())
                .expect("nk")
                .to_dtype(xp_metal.dtype())
                .expect("nkdt");
            xp_cpu = sum_cpu.expect("s").broadcast_div(&nkc).expect("div");
            xp_metal = sum_metal.expect("s").broadcast_div(&nkm).expect("div");
            cmp(&format!("par{i}_stage_out"), &xp_cpu, &xp_metal);
        }
        println!("done");
    }

    #[test]
    fn m107_s10_fast_dilated_conv_matches_stock_conv1d() -> Result<()> {
        let device = Device::Cpu;
        let (in_ch, out_ch, kernel, dilation) = (3usize, 4usize, 5usize, 3usize);
        let padding = (kernel * dilation - dilation) / 2;
        let weight_v = Tensor::from_vec(
            pseudo_random(out_ch * in_ch * kernel, 7),
            (out_ch, in_ch, kernel),
            &device,
        )?;
        let weight_g = Tensor::from_vec(
            pseudo_random(out_ch, 11)
                .iter()
                .map(|v| v.abs() + 0.5)
                .collect::<Vec<_>>(),
            (out_ch, 1, 1),
            &device,
        )?;
        let bias_data = pseudo_random(out_ch, 13);
        let bias = Tensor::from_vec(bias_data.clone(), (out_ch,), &device)?;
        let v_norm = weight_v.sqr()?.sum_keepdim(&[1usize, 2][..])?.sqrt()?;
        let weight = weight_v.broadcast_mul(&weight_g)?.broadcast_div(&v_norm)?;
        let stock = nn::Conv1d::new(
            weight.clone(),
            Some(bias.clone()),
            nn::Conv1dConfig {
                padding,
                dilation,
                ..Default::default()
            },
        );
        let mut tensors = std::collections::HashMap::new();
        tensors.insert("weight_v".to_string(), weight_v);
        tensors.insert("weight_g".to_string(), weight_g);
        tensors.insert("bias".to_string(), bias);
        let vb = VarBuilder::from_tensors(tensors, DType::F32, &device);
        let fast =
            FastDilatedConv1d::from_weight_norm(in_ch, out_ch, kernel, padding, dilation, vb)?;
        let x = Tensor::from_vec(pseudo_random(2 * in_ch * 17, 17), (2, in_ch, 17), &device)?;
        let expected = stock.forward(&x)?;
        let got = fast.forward(&x)?;
        assert_eq!(got.dims(), expected.dims());
        assert!(max_abs_diff(&got, &expected)? < 1e-5);
        Ok(())
    }

    #[test]
    fn m107_s10_fast_upsample_matches_stock_conv_transpose1d() -> Result<()> {
        let device = Device::Cpu;
        for &(stride, kernel) in &[(10usize, 20usize), (6usize, 12usize), (3usize, 6usize)] {
            let (in_ch, out_ch) = (4usize, 3usize);
            let padding = (kernel - stride) / 2;
            let weight_v = Tensor::from_vec(
                pseudo_random(in_ch * out_ch * kernel, 19),
                (in_ch, out_ch, kernel),
                &device,
            )?;
            let weight_g = Tensor::from_vec(
                pseudo_random(in_ch, 23)
                    .iter()
                    .map(|v| v.abs() + 0.5)
                    .collect::<Vec<_>>(),
                (in_ch, 1, 1),
                &device,
            )?;
            let bias = Tensor::from_vec(pseudo_random(out_ch, 29), (out_ch,), &device)?;
            let v_norm = weight_v.sqr()?.sum_keepdim(&[1usize, 2][..])?.sqrt()?;
            let weight = weight_v.broadcast_mul(&weight_g)?.broadcast_div(&v_norm)?;
            let stock = nn::ConvTranspose1d::new(
                weight.clone(),
                Some(bias.clone()),
                nn::ConvTranspose1dConfig {
                    stride,
                    padding,
                    ..Default::default()
                },
            );
            let w_mat = weight
                .transpose(1, 2)?
                .contiguous()?
                .reshape((in_ch, kernel * out_ch))?;
            let fast = FastUpsampleConvT1d {
                w_mat,
                bias: Some(bias.reshape((1, out_ch, 1))?),
                out_ch,
                stride,
                padding,
            };
            let x = Tensor::from_vec(pseudo_random(2 * in_ch * 9, 31), (2, in_ch, 9), &device)?;
            let expected = stock.forward(&x)?;
            let got = fast.forward(&x)?;
            assert_eq!(got.dims(), expected.dims(), "stride {stride}");
            assert!(max_abs_diff(&got, &expected)? < 1e-5, "stride {stride}");
        }
        Ok(())
    }
}
