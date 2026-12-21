//! Vectorized depthwise convolution primitives.
//!
//! `candle-core` 0.11 grouped convolutions loop over groups (`for g in
//! 0..groups { single_group() }` plus a `cat`), so a depthwise conv with
//! 768–1,280 channels issues that many single-channel convs. On Metal
//! that is thousands of tiny kernel launches per layer. These types
//! replace the grouped conv with a handful of full-channel shifted
//! multiply-adds (9 taps for the kernel sizes Cohere uses).
//!
//! They are only wired in on Metal (step s7): on the CPU the grouped
//! conv stays as fast or faster, so the CPU path keeps the regular
//! `Conv1d`/`Conv2d` with the same folded batch norm (see
//! [`fold_batch_norm`]).

use candle_core::{DType, Result, Tensor};

/// Folds inference-mode batch norm into a depthwise conv's weight and
/// bias once at load time: `y = (conv(x) - mean) / sqrt(var + eps) *
/// gamma + beta` becomes a single conv whose weight is scaled per
/// channel and whose bias absorbs the shift. The scale and shift are
/// computed in F32 (whatever the stored dtype) and cast back, so the
/// result matches applying the norm after the conv.
pub(crate) fn fold_batch_norm(
    weight: &Tensor,
    conv_bias: Option<&Tensor>,
    bn_weight: &Tensor,
    bn_bias: &Tensor,
    bn_mean: &Tensor,
    bn_var: &Tensor,
    eps: f64,
) -> Result<(Tensor, Tensor)> {
    let dtype = weight.dtype();
    let channels = weight.dims()[0];
    let w_f32 = bn_weight.to_dtype(DType::F32)?;
    let b_f32 = bn_bias.to_dtype(DType::F32)?;
    let mean_f32 = bn_mean.to_dtype(DType::F32)?;
    let var_f32 = bn_var.to_dtype(DType::F32)?;
    let scale_f32 = w_f32.broadcast_div(&(var_f32 + eps)?.sqrt()?)?;
    let conv_b_f32 = match conv_bias {
        Some(b) => b.to_dtype(DType::F32)?,
        None => Tensor::zeros(channels, DType::F32, weight.device())?,
    };
    let fused_bias = conv_b_f32
        .broadcast_sub(&mean_f32)?
        .broadcast_mul(&scale_f32)?
        .broadcast_add(&b_f32)?
        .to_dtype(dtype)?;
    let scale_3d = scale_f32.to_dtype(dtype)?.reshape((channels, 1, 1))?;
    let fused_weight = weight.broadcast_mul(&scale_3d)?;
    Ok((fused_weight, fused_bias))
}

/// Vectorized depthwise 1D convolution (`groups == channels`,
/// `stride == 1`, `dilation == 1`) for `[B, C, T]` inputs.
#[derive(Debug)]
pub(crate) struct FastDepthwiseConv1d {
    /// Per-tap weights, each shaped `[1, C, 1]`, in kernel order.
    taps: Vec<Tensor>,
    /// Bias shaped `[1, C, 1]`, when the conv has one.
    bias: Option<Tensor>,
    padding: usize,
}

impl FastDepthwiseConv1d {
    /// Builds from a `[C, 1, K]` weight and optional `[C]` bias.
    pub(crate) fn new(weight: &Tensor, bias: Option<&Tensor>, padding: usize) -> Result<Self> {
        let (channels, in_per_group, kernel) = weight.dims3()?;
        if in_per_group != 1 || kernel == 0 {
            candle_core::bail!(
                "FastDepthwiseConv1d requires [C, 1, K], got ({channels}, {in_per_group}, {kernel})"
            );
        }
        let mut taps = Vec::with_capacity(kernel);
        for j in 0..kernel {
            let tap = weight
                .narrow(2, j, 1)?
                .reshape((1, channels, 1))?
                .contiguous()?;
            taps.push(tap);
        }
        let bias = match bias {
            Some(b) => Some(b.reshape((1, channels, 1))?.contiguous()?),
            None => None,
        };
        Ok(Self {
            taps,
            bias,
            padding,
        })
    }

    /// Forward on `x: [B, C, T]` -> `[B, C, T_out]` where
    /// `T_out = T + 2 * padding + 1 - K`.
    pub(crate) fn forward(&self, x: &Tensor) -> Result<Tensor> {
        let (b, c, t) = x.dims3()?;
        let Some(first_tap) = self.taps.first() else {
            candle_core::bail!("FastDepthwiseConv1d has no taps");
        };
        let t_out = t
            .checked_add(2 * self.padding)
            .and_then(|n| n.checked_add(1))
            .and_then(|n| n.checked_sub(self.taps.len()))
            .ok_or_else(|| candle_core::Error::Msg("invalid conv1d output length".to_owned()))?;
        let x_pad = if self.padding > 0 {
            let pad = Tensor::zeros((b, c, self.padding), x.dtype(), x.device())?;
            Tensor::cat(&[&pad, x, &pad], 2)?
        } else {
            x.clone()
        };
        let mut acc = x_pad.narrow(2, 0, t_out)?.broadcast_mul(first_tap)?;
        for (j, tap) in self.taps.iter().enumerate().skip(1) {
            let term = x_pad.narrow(2, j, t_out)?.broadcast_mul(tap)?;
            acc = (acc + term)?;
        }
        match &self.bias {
            Some(bias) => acc.broadcast_add(bias),
            None => Ok(acc),
        }
    }
}

/// Vectorized 3x3 stride-2 padding-1 depthwise Conv2d (`groups == C`).
#[derive(Debug)]
pub(crate) struct FastDepthwiseConv2dS2K3 {
    /// 9 per-tap weights shaped `[1, C, 1, 1]` in row-major order.
    taps: [Tensor; 9],
    bias: Option<Tensor>,
}

impl FastDepthwiseConv2dS2K3 {
    /// Builds from a `[C, 1, 3, 3]` weight (OIHW) and optional `[C]` bias.
    pub(crate) fn new(weight: &Tensor, bias: Option<&Tensor>) -> Result<Self> {
        let (c, in_per_group, kh, kw) = weight.dims4()?;
        if in_per_group != 1 || kh != 3 || kw != 3 {
            candle_core::bail!(
                "FastDepthwiseConv2dS2K3 requires [C, 1, 3, 3], got ({c}, {in_per_group}, {kh}, {kw})"
            );
        }
        let mut taps = Vec::with_capacity(9);
        for r in 0..3 {
            for col in 0..3 {
                let tap = weight
                    .narrow(2, r, 1)?
                    .narrow(3, col, 1)?
                    .reshape((1, c, 1, 1))?
                    .contiguous()?;
                taps.push(tap);
            }
        }
        let taps: [Tensor; 9] = taps
            .try_into()
            .map_err(|_| candle_core::Error::Msg("expected 9 taps".to_owned()))?;
        let bias = match bias {
            Some(b) => Some(b.reshape((1, c, 1, 1))?.contiguous()?),
            None => None,
        };
        Ok(Self { taps, bias })
    }

    /// Forward on `x: [B, C, H, W]` -> `[B, C, ceil(H/2), ceil(W/2)]`.
    pub(crate) fn forward(&self, x: &Tensor) -> Result<Tensor> {
        let (b, c, h, w) = x.dims4()?;
        let h_out = h.div_ceil(2);
        let w_out = w.div_ceil(2);
        let device = x.device();
        let dtype = x.dtype();
        // Zero-pad by 1 on every side, then gather the strided taps.
        let z_h = Tensor::zeros((b, c, 1, w), dtype, device)?;
        let x_h = Tensor::cat(&[&z_h, x, &z_h], 2)?;
        let z_w = Tensor::zeros((b, c, h + 2, 1), dtype, device)?;
        let x_pad = Tensor::cat(&[&z_w, &x_h, &z_w], 3)?;

        let index = |stride_start: usize, len: usize| -> Result<Tensor> {
            Tensor::from_vec(
                (0..len)
                    .map(|i| (stride_start + 2 * i) as u32)
                    .collect::<Vec<_>>(),
                len,
                device,
            )
        };
        let h_idx = [index(0, h_out)?, index(1, h_out)?, index(2, h_out)?];
        let w_idx = [index(0, w_out)?, index(1, w_out)?, index(2, w_out)?];

        let mut acc: Option<Tensor> = None;
        for (r, h_index) in h_idx.iter().enumerate() {
            let row_slice = x_pad.index_select(h_index, 2)?;
            for (col, w_index) in w_idx.iter().enumerate() {
                let patch = row_slice.index_select(w_index, 3)?;
                let term = patch.broadcast_mul(&self.taps[r * 3 + col])?;
                acc = Some(match acc {
                    Some(prev) => (prev + term)?,
                    None => term,
                });
            }
        }
        let out = acc.ok_or_else(|| candle_core::Error::Msg("empty conv2d output".to_owned()))?;
        match &self.bias {
            Some(bias) => out.broadcast_add(bias),
            None => Ok(out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FastDepthwiseConv1d, FastDepthwiseConv2dS2K3, fold_batch_norm};
    use candle_core::{DType, Device, Tensor};
    use candle_nn::{Conv1d, Conv1dConfig, Conv2d, Conv2dConfig, Module};

    #[test]
    fn m107_s7_fast_depthwise_conv1d_fused_bn_matches_candle() {
        let device = Device::Cpu;
        let x = Tensor::randn(0f32, 1.0, (1, 16, 37), &device).unwrap();
        let w = Tensor::randn(0f32, 0.5, (16, 1, 9), &device).unwrap();
        let b = Tensor::randn(0f32, 0.2, 16, &device).unwrap();
        let bn_w = Tensor::randn(1f32, 0.2, 16, &device).unwrap();
        let bn_b = Tensor::randn(0f32, 0.2, 16, &device).unwrap();
        let bn_m = Tensor::randn(0f32, 0.3, 16, &device).unwrap();
        let bn_v = Tensor::rand(0.1f32, 2.0, 16, &device).unwrap();

        // Reference: plain grouped conv, then batch norm by hand.
        let ref_conv = Conv1d::new(
            w.clone(),
            Some(b.clone()),
            Conv1dConfig {
                padding: 4,
                stride: 1,
                dilation: 1,
                groups: 16,
                cudnn_fwd_algo: None,
            },
        );
        let y_ref = ref_conv.forward(&x).unwrap();
        let shape3 = (1, 16, 1);
        let y_ref = y_ref
            .broadcast_sub(&bn_m.reshape(shape3).unwrap())
            .unwrap()
            .broadcast_div(
                &(bn_v.reshape(shape3).unwrap() + 1e-5)
                    .unwrap()
                    .sqrt()
                    .unwrap(),
            )
            .unwrap()
            .broadcast_mul(&bn_w.reshape(shape3).unwrap())
            .unwrap()
            .broadcast_add(&bn_b.reshape(shape3).unwrap())
            .unwrap();

        // The folded tensors (what both branches load) run through the
        // vectorized taps and through the plain grouped conv.
        let (folded_w, folded_b) =
            fold_batch_norm(&w, Some(&b), &bn_w, &bn_b, &bn_m, &bn_v, 1e-5).unwrap();
        let fast = FastDepthwiseConv1d::new(&folded_w, Some(&folded_b), 4).unwrap();
        let y_fast = fast.forward(&x).unwrap();
        let max_diff: f32 = (&y_ref - &y_fast)
            .unwrap()
            .abs()
            .unwrap()
            .flatten_all()
            .unwrap()
            .max(0)
            .unwrap()
            .to_scalar()
            .unwrap();
        assert!(max_diff < 1e-5, "max_diff={max_diff}");

        // And the plain grouped conv over the same folded tensors.
        let folded_conv = Conv1d::new(
            folded_w,
            Some(folded_b),
            Conv1dConfig {
                padding: 4,
                stride: 1,
                dilation: 1,
                groups: 16,
                cudnn_fwd_algo: None,
            },
        );
        let y_folded = folded_conv.forward(&x).unwrap();
        let max_diff: f32 = (&y_ref - &y_folded)
            .unwrap()
            .abs()
            .unwrap()
            .flatten_all()
            .unwrap()
            .max(0)
            .unwrap()
            .to_scalar()
            .unwrap();
        assert!(max_diff < 1e-5, "folded max_diff={max_diff}");
    }

    #[test]
    fn m107_s7_fast_depthwise_conv2d_s2_k3_matches_candle() {
        let device = Device::Cpu;
        for (h, w) in [(17usize, 16usize), (18, 15), (1, 1)] {
            let x = Tensor::randn(0f32, 1.0, (1, 8, h, w), &device).unwrap();
            let wt = Tensor::randn(0f32, 0.5, (8, 1, 3, 3), &device).unwrap();
            let b = Tensor::randn(0f32, 0.2, 8, &device).unwrap();
            let ref_conv = Conv2d::new(
                wt.clone(),
                Some(b.clone()),
                Conv2dConfig {
                    padding: 1,
                    stride: 2,
                    dilation: 1,
                    groups: 8,
                    cudnn_fwd_algo: None,
                },
            );
            let y_ref = ref_conv.forward(&x).unwrap();
            let fast = FastDepthwiseConv2dS2K3::new(&wt, Some(&b)).unwrap();
            let y_fast = fast.forward(&x).unwrap();
            assert_eq!(y_ref.dims(), y_fast.dims());
            let max_diff: f32 = (&y_ref - &y_fast)
                .unwrap()
                .abs()
                .unwrap()
                .to_dtype(DType::F32)
                .unwrap()
                .flatten_all()
                .unwrap()
                .max(0)
                .unwrap()
                .to_scalar()
                .unwrap();
            assert!(max_diff < 1e-5, "h={h} w={w} max_diff={max_diff}");
        }
    }
}
