//! Safe (zero-`unsafe`) safetensors loading.
//!
//! `VarBuilder::from_mmaped_safetensors` is `unsafe` and forbidden here.
//! Instead each shard is read whole with `std::fs::read`, converted tensor by
//! tensor, and the raw buffer is dropped before the next shard is read, so
//! peak memory stays near one shard plus the loaded tensors.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;

use crate::TranscribeError;

/// Upper bound on a `model.safetensors.index.json` we will read.
pub const MAX_SHARD_INDEX_BYTES: u64 = 4 * 1024 * 1024;
/// Upper bound on the number of shards in one sharded model folder.
pub const MAX_SHARDS: usize = 1024;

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
    let tensors = load_paths_into_map(paths, dtype, device)?;
    Ok(VarBuilder::from_tensors(tensors, dtype, device))
}

/// Loads shard files one at a time into a single tensor map, dropping each
/// shard's raw bytes before the next shard is read.
fn load_paths_into_map(
    paths: &[PathBuf],
    dtype: DType,
    device: &Device,
) -> Result<HashMap<String, Tensor>, TranscribeError> {
    let mut tensors: HashMap<String, Tensor> = HashMap::new();
    for path in paths {
        let bytes = std::fs::read(path).map_err(|e| {
            TranscribeError::Model(format!("Couldn't read {}: {e}", path.display()))
        })?;
        let shard = candle_core::safetensors::load_buffer(&bytes, device).map_err(|e| {
            TranscribeError::Model(format!("Couldn't read {}: {e}", path.display()))
        })?;
        drop(bytes);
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
    Ok(tensors)
}

/// Loads a model folder that may hold either one `model.safetensors` file or
/// a sharded set described by `model.safetensors.index.json` (the Hugging
/// Face `weight_map` format), converting tensors to `dtype` on `device`.
///
/// Every shard name in the index is validated before anything is read: it
/// must be a plain file name with no `..`, `/`, `\` or leading `/`, so a
/// hostile index can never escape `model_dir`. Shards are read and
/// converted one at a time and each shard's raw bytes are dropped before
/// the next shard is read, keeping peak memory near one shard plus the
/// loaded tensors (the ~4 GB Cohere Transcribe 2 weights included).
///
/// # Errors
/// [`TranscribeError::Model`] when the index is oversized, malformed or
/// names a traversal path, or when a shard file is missing or corrupt.
pub fn load_sharded_or_single(
    model_dir: &Path,
    dtype: DType,
    device: &Device,
) -> Result<VarBuilder<'static>, TranscribeError> {
    let index_path = model_dir.join("model.safetensors.index.json");
    let paths = if index_path.is_file() {
        let meta = std::fs::metadata(&index_path).map_err(|e| {
            TranscribeError::Model(format!("Couldn't read {}: {e}", index_path.display()))
        })?;
        if meta.len() > MAX_SHARD_INDEX_BYTES {
            return Err(TranscribeError::Model(format!(
                "The shard index {} is unexpectedly large.",
                index_path.display()
            )));
        }
        let bytes = std::fs::read(&index_path).map_err(|e| {
            TranscribeError::Model(format!("Couldn't read {}: {e}", index_path.display()))
        })?;
        if bytes.len() as u64 > MAX_SHARD_INDEX_BYTES {
            return Err(TranscribeError::Model(format!(
                "The shard index {} is unexpectedly large.",
                index_path.display()
            )));
        }
        let names = shard_names_from_index(&bytes, &index_path)?;
        drop(bytes);
        names
            .into_iter()
            .map(|name| model_dir.join(name))
            .collect::<Vec<PathBuf>>()
    } else {
        vec![model_dir.join("model.safetensors")]
    };
    if paths.is_empty() {
        return Err(TranscribeError::Model(
            "No model weight files were given.".to_owned(),
        ));
    }
    let tensors = load_paths_into_map(&paths, dtype, device)?;
    Ok(VarBuilder::from_tensors(tensors, dtype, device))
}

/// Parses a Hugging Face shard index and returns the distinct shard file
/// names in sorted (deterministic) order after traversal validation.
fn shard_names_from_index(bytes: &[u8], index_path: &Path) -> Result<Vec<String>, TranscribeError> {
    let bad = |msg: String| {
        TranscribeError::Model(format!(
            "The shard index {} is damaged: {msg}",
            index_path.display()
        ))
    };
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| bad(format!("{e}")))?;
    let weight_map = value
        .get("weight_map")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| bad("it has no weight_map object.".to_owned()))?;
    if weight_map.is_empty() {
        return Err(bad("the weight_map is empty.".to_owned()));
    }
    let mut names: BTreeSet<String> = BTreeSet::new();
    for (tensor, shard) in weight_map {
        let Some(name) = shard.as_str() else {
            return Err(bad(format!(
                "the shard for tensor {tensor} is not a file name."
            )));
        };
        validate_shard_name(name).map_err(bad)?;
        names.insert(name.to_owned());
        if names.len() > MAX_SHARDS {
            return Err(bad(format!("it names more than {MAX_SHARDS} shard files.")));
        }
    }
    Ok(names.into_iter().collect())
}

/// A shard name must be one plain file name that stays inside the model
/// folder: no parent references, separators, absolute paths or empties.
fn validate_shard_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains("..")
        || name.contains('/')
        || name.contains('\\')
        || name.starts_with('/')
        || name.contains(':')
    {
        return Err(format!("the shard name {name:?} is not a plain file name."));
    }
    let path = Path::new(name);
    if path.components().count() != 1 || path.file_name().is_none_or(|f| f != name) {
        return Err(format!("the shard name {name:?} is not a plain file name."));
    }
    Ok(())
}
