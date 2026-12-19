//! Safe (zero-`unsafe`) safetensors loading.
//!
//! `VarBuilder::from_mmaped_safetensors` is `unsafe` and forbidden here.
//! Instead each shard is read whole with `std::fs::read`, converted tensor by
//! tensor, and the raw buffer is dropped before the next shard is read, so
//! peak memory stays near one shard plus the loaded tensors.

use std::collections::HashMap;
use std::path::PathBuf;

use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;

use crate::TranscribeError;

/// Loads every shard in `paths` (in order) into one `VarBuilder`, converting
/// tensors to `dtype` on the chosen `device`.
///
/// # Errors
/// [`TranscribeError::Model`] when a file cannot be read or parsed, or when
/// two shards contain the same tensor name.
pub fn load_safetensors_files(
    paths: &[PathBuf],
    dtype: DType,
    device: &Device,
) -> Result<VarBuilder<'static>, TranscribeError> {
    if paths.is_empty() {
        return Err(TranscribeError::Model(
            "No model weight files were given.".to_owned(),
        ));
    }
    let mut tensors: HashMap<String, Tensor> = HashMap::new();
    for path in paths {
        let bytes = std::fs::read(path).map_err(|e| {
            TranscribeError::Model(format!("Couldn't read {}: {e}", path.display()))
        })?;
        let shard = candle_core::safetensors::load_buffer(&bytes, device).map_err(|e| {
            TranscribeError::Model(format!("Couldn't read {}: {e}", path.display()))
        })?;
        // `bytes` is dropped at the end of this iteration, before the next
        // shard is read.
        for (name, tensor) in shard {
            let tensor = if tensor.dtype() == dtype {
                tensor
            } else {
                tensor
                    .to_dtype(dtype)
                    .map_err(|e| TranscribeError::Model(format!("Couldn't convert {name}: {e}")))?
            };
            if tensors.insert(name.clone(), tensor).is_some() {
                return Err(TranscribeError::Model(format!(
                    "The model file {} repeats the tensor {name}.",
                    path.display()
                )));
            }
        }
    }
    Ok(VarBuilder::from_tensors(tensors, dtype, device))
}
