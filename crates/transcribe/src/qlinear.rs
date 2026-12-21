//! A linear layer that is either dense or Q8_0-quantized.
//!
//! Dense weights come from a [`VarBuilder`] as before. Quantized
//! weights arrive from the streaming loader in
//! [`crate::safetensors_safe`] (step s3), which hands out
//! [`QuantizedWeights`]: a name-keyed map that loaders walk with
//! `pp` exactly like a `VarBuilder`, so a linear under prefix `a.b`
//! looks up `a.b.weight`. Which models stream Q8_0 on the CPU is
//! decided per model in [`crate::registry`] (step s6); Metal loads
//! never populate the map, so every layer here stays dense there.

use std::collections::HashMap;
use std::sync::Arc;

use candle_core::quantized::{GgmlDType, QMatMul, QTensor};
use candle_core::{DType, Device, Tensor};
use candle_nn::{Linear, Module, VarBuilder};

/// Q8_0 weights streamed while loading, keyed by full tensor name,
/// plus the prefix the current loader has walked to. Cheap to clone
/// and `pp`: the map sits behind an `Arc`.
#[derive(Debug, Clone, Default)]
pub(crate) struct QuantizedWeights {
    map: Arc<HashMap<String, QMatMul>>,
    prefix: String,
}

impl QuantizedWeights {
    pub(crate) fn new(map: HashMap<String, QMatMul>) -> Self {
        Self {
            map: Arc::new(map),
            prefix: String::new(),
        }
    }

    /// The map under `suffix`, mirroring `VarBuilder::pp`.
    pub(crate) fn pp(&self, suffix: impl AsRef<str>) -> Self {
        let suffix = suffix.as_ref();
        let prefix = if self.prefix.is_empty() {
            suffix.to_owned()
        } else if suffix.is_empty() {
            self.prefix.clone()
        } else {
            format!("{}.{}", self.prefix, suffix)
        };
        Self {
            map: Arc::clone(&self.map),
            prefix,
        }
    }

    /// The quantized tensor named `leaf` under the current prefix.
    pub(crate) fn get(&self, leaf: &str) -> Option<&QMatMul> {
        let key = if self.prefix.is_empty() {
            leaf.to_owned()
        } else {
            format!("{}.{}", self.prefix, leaf)
        };
        self.map.get(&key)
    }

    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/// One linear layer: a dense [`Linear`], or a Q8_0 [`QMatMul`] plus
/// its dense bias when it has one.
pub(crate) enum QLinear {
    Dense(Linear),
    Quantized {
        matmul: QMatMul,
        bias: Option<Tensor>,
    },
}

impl std::fmt::Debug for QLinear {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Dense(line) => f.debug_tuple("QLinear::Dense").field(line).finish(),
            Self::Quantized { matmul, bias } => f
                .debug_struct("QLinear::Quantized")
                .field("matmul", matmul)
                .field("bias_is_some", &bias.is_some())
                .finish_non_exhaustive(),
        }
    }
}

impl QLinear {
    /// Wraps an already-loaded dense weight and bias (test
    /// constructions; production loaders go through `load`).
    #[cfg(test)]
    pub(crate) fn dense(weight: Tensor, bias: Option<Tensor>) -> Self {
        Self::Dense(Linear::new(weight, bias))
    }

    /// Loads a biased-or-not linear whose weight lives at
    /// `{vb}.weight`. When `quantized` holds that tensor it was
    /// streamed in as Q8_0 and only its bias is read densely;
    /// otherwise the layer is dense.
    pub(crate) fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        in_dim: usize,
        out_dim: usize,
        bias: bool,
    ) -> candle_core::Result<Self> {
        Self::load_named(vb, quantized, "weight", in_dim, out_dim, bias)
    }

    /// [`Self::load`] for weights stored under another leaf name
    /// (for example an LSTM `Wx`).
    pub(crate) fn load_named(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        weight_name: &str,
        in_dim: usize,
        out_dim: usize,
        bias: bool,
    ) -> candle_core::Result<Self> {
        if let Some(matmul) = quantized.get(weight_name) {
            let dims = match matmul {
                QMatMul::QTensor(t) => t.shape().dims(),
                QMatMul::Tensor(t) | QMatMul::TensorF16(t) => t.dims(),
            };
            if dims != [out_dim, in_dim] {
                candle_core::bail!("{weight_name}: expected [{out_dim}, {in_dim}], got {dims:?}");
            }
            let bias = if bias {
                Some(vb.get(out_dim, "bias")?)
            } else {
                None
            };
            return Ok(Self::Quantized {
                matmul: matmul.clone(),
                bias,
            });
        }
        let weight = vb.get((out_dim, in_dim), weight_name)?;
        let bias = if bias {
            Some(vb.get(out_dim, "bias")?)
        } else {
            None
        };
        Ok(Self::Dense(Linear::new(weight, bias)))
    }

    /// Quantizes one already-loaded dense `[out, in]` weight as Q8_0
    /// on its own device. Used for tied-embedding output heads,
    /// whose table the streaming loader deliberately keeps dense
    /// (models also look rows up by index). Falls back to dense
    /// when the row width is not a whole number of Q8_0 blocks.
    pub(crate) fn quantized_from_weight(
        weight: &Tensor,
        bias: Option<Tensor>,
    ) -> candle_core::Result<Self> {
        let dims = weight.dims();
        let eligible = dims.len() == 2 && dims[1] > 0 && dims[1].is_multiple_of(32);
        if !eligible || weight.device().is_metal() {
            return Ok(Self::Dense(Linear::new(weight.clone(), bias)));
        }
        let cpu = weight.to_device(&Device::Cpu)?.to_dtype(DType::F32)?;
        let qtensor = QTensor::quantize_onto(&cpu, GgmlDType::Q8_0, weight.device())?;
        Ok(Self::Quantized {
            matmul: QMatMul::QTensor(Arc::new(qtensor)),
            bias,
        })
    }

    /// Whether this layer holds Q8_0 weights.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_quantized(&self) -> bool {
        matches!(self, Self::Quantized { .. })
    }

    pub(crate) fn forward(&self, x: &Tensor) -> candle_core::Result<Tensor> {
        match self {
            Self::Dense(line) => line.forward(x),
            Self::Quantized { matmul, bias } => {
                let y = matmul.forward(x)?;
                match bias {
                    Some(bias) => y.broadcast_add(bias),
                    None => Ok(y),
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn m107_s6_quantized_linear_matches_dense_and_keeps_bias() {
    use candle_core::quantized::{GgmlDType, QTensor};
    let device = Device::Cpu;
    // Two rows of 32 with a known scale, matching the s3 loader test.
    let row_a: Vec<f32> = (0..32).map(|i| (i as f32 - 15.5) * 0.08).collect();
    let row_b: Vec<f32> = (0..32).map(|i| (15.5 - i as f32) * 0.08).collect();
    let mut weight = row_a.clone();
    weight.extend_from_slice(&row_b);
    let weight = Tensor::from_vec(weight, (2, 32), &device).unwrap();
    let bias = Tensor::new(vec![0.25f32, -0.5f32], &device).unwrap();
    let qtensor = QTensor::quantize_onto(&weight, GgmlDType::Q8_0, &device).unwrap();
    let matmul = QMatMul::QTensor(Arc::new(qtensor));
    let quantized_map = HashMap::from([("encoder.linear.weight".to_owned(), matmul.clone())]);
    let qw = QuantizedWeights::new(quantized_map)
        .pp("encoder")
        .pp("linear");
    assert!(!qw.is_empty());
    assert!(qw.get("weight").is_some());
    assert!(qw.get("bias").is_none());

    let tensors = HashMap::from([("encoder.linear.bias".to_owned(), bias.clone())]);
    let vb = VarBuilder::from_tensors(tensors, DType::F32, &device);
    let layer_vb = vb.pp("encoder").pp("linear");
    // Without a bias, only the stored matrix can catch a config mismatch.
    assert!(QLinear::load(&layer_vb, &qw, 32, 3, false).is_err());
    assert!(QLinear::load(&layer_vb, &qw, 64, 2, false).is_err());
    assert!(QLinear::load(&layer_vb, &qw, 32, 2, false).is_ok());
    let line = QLinear::load(&layer_vb, &qw, 32, 2, true).unwrap();
    assert!(line.is_quantized());

    // Ones in: each row sums to (nearly) zero by construction, so the
    // output is the bias up to Q8_0 error.
    let ones = Tensor::ones((1, 32), DType::F32, &device).unwrap();
    let out = line
        .forward(&ones)
        .unwrap()
        .squeeze(0)
        .unwrap()
        .to_vec1::<f32>()
        .unwrap();
    assert!((out[0] - 0.25).abs() <= 0.006, "{out:?}");
    assert!((out[1] + 0.5).abs() <= 0.006, "{out:?}");

    // The same names without a quantized map load the dense bias and
    // fail cleanly on the missing dense weight (it only exists in
    // quantized storage), which is exactly the loader contract.
    let dense_qw = QuantizedWeights::default();
    assert!(dense_qw.is_empty());
    assert!(QLinear::load(&layer_vb, &dense_qw, 32, 2, true).is_err());

    // Tied-head quantizing of an odd width stays dense.
    let odd = Tensor::ones((3, 16), DType::F32, &device).unwrap();
    let odd_line = QLinear::quantized_from_weight(&odd, None).unwrap();
    assert!(!odd_line.is_quantized());
    let even_line = QLinear::quantized_from_weight(&weight, Some(bias)).unwrap();
    assert!(even_line.is_quantized());
}
