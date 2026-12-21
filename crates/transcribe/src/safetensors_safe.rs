//! Safe (zero-`unsafe`) safetensors loading.
//!
//! `VarBuilder::from_mmaped_safetensors` is `unsafe` and forbidden here.
//! Cohere files (including shards) are streamed one tensor at a time.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use candle_core::quantized::{GgmlDType, QMatMul, QTensor};
use candle_core::safetensors::Load;
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use safetensors::tensor::{Dtype, TensorInfo, TensorView};
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};

use crate::TranscribeError;

/// Upper bound on a `model.safetensors.index.json` we will read.
pub const MAX_SHARD_INDEX_BYTES: u64 = 4 * 1024 * 1024;
/// Upper bound on the number of shards in one sharded model folder.
pub const MAX_SHARDS: usize = 1024;
const MAX_HEADER_BYTES: u64 = 4 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 6 * 1024 * 1024 * 1024;
const MAX_TENSOR_BYTES: u64 = 256 * 1024 * 1024;
// Full has about 8.6 GB of F32 resident weights.
const MAX_MODEL_BYTES: u64 = 10 * 1024 * 1024 * 1024;
const MAX_TENSORS: usize = 32_768;

fn model_error(e: impl std::fmt::Display) -> TranscribeError {
    TranscribeError::Model(format!("Couldn't read the model: {e}"))
}

/// How one streamed load stores the weights it reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WeightLoadOptions {
    /// Dense tensors are loaded in this dtype, on the target device. A
    /// tensor already in this dtype is not cast a second time.
    pub(crate) dtype: DType,
    /// Turn each eligible two-dimensional `weight` tensor into a Q8_0
    /// [`QMatMul`] as it is streamed, dropping its owning dense tensor
    /// rather than keeping the full-size copy. Set per model on the
    /// CPU only (step s6, via [`options_for_model`]); loaders for
    /// such models must consume every eligible weight from the
    /// quantized map, because no dense copy of it exists.
    pub(crate) quantize_linear_q8: bool,
}

impl WeightLoadOptions {
    /// Dense-only loading in `dtype`.
    pub(crate) fn dense(dtype: DType) -> Self {
        Self {
            dtype,
            quantize_linear_q8: false,
        }
    }
}

/// One streamed load: dense tensors by name, plus any weights that were
/// quantized while loading, also by name. A name is in at most one map.
#[derive(Default)]
pub(crate) struct LoadedWeights {
    pub(crate) tensors: HashMap<String, Tensor>,
    pub(crate) quantized: HashMap<String, QMatMul>,
}

impl LoadedWeights {
    /// The dense tensors as a [`VarBuilder`]. Fails when quantized weights
    /// are present, because those have no dense tensor to hand out; the
    /// caller must use the `quantized` map for them instead.
    pub(crate) fn into_var_builder(
        self,
        dtype: DType,
        device: &Device,
    ) -> Result<VarBuilder<'static>, TranscribeError> {
        if !self.quantized.is_empty() {
            return Err(model_error(
                "Quantized weights were loaded without a caller for them.",
            ));
        }
        Ok(VarBuilder::from_tensors(self.tensors, dtype, device))
    }

    /// Splits the load into the dense [`VarBuilder`] plus the map of
    /// weights that were streamed as Q8_0, for loaders that consume
    /// quantized linears through [`crate::qlinear::QuantizedWeights`].
    pub(crate) fn into_parts(
        self,
        dtype: DType,
        device: &Device,
    ) -> Result<(VarBuilder<'static>, HashMap<String, QMatMul>), TranscribeError> {
        let vb = VarBuilder::from_tensors(self.tensors, dtype, device);
        Ok((vb, self.quantized))
    }
}

/// The [`WeightLoadOptions`] the registry policy picks for `id` on
/// `device`: Q8_0 linears streamed while loading on the CPU for
/// models whose registry entry says Q8, dense everywhere else
/// (Metal always dense; see [`crate::registry::CpuWeights`]).
pub(crate) fn options_for_model(
    id: crate::ModelId,
    dtype: DType,
    device: &Device,
) -> WeightLoadOptions {
    let quantize = crate::registry::model_spec(id)
        .is_some_and(|spec| spec.quantizes_on_cpu(device.is_metal()));
    WeightLoadOptions {
        dtype,
        quantize_linear_q8: quantize,
    }
}

/// Resolve model files before opening them, including links, and disallow
/// directories and special files (such as FIFOs).
fn regular_model_file(model_dir: &Path, name: &str) -> Result<PathBuf, TranscribeError> {
    let dir = model_dir.canonicalize().map_err(model_error)?;
    let path = dir.join(name).canonicalize().map_err(model_error)?;
    if !path.starts_with(&dir) || !path.metadata().map_err(model_error)?.is_file() {
        return Err(model_error(format!("Invalid model file {name}.")));
    }
    Ok(path)
}

pub(crate) fn read_model_json(
    model_dir: &Path,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, TranscribeError> {
    let path = regular_model_file(model_dir, name)?;
    let file = File::open(path).map_err(model_error)?;
    let meta = file.metadata().map_err(model_error)?;
    if !meta.is_file() || meta.len() > limit {
        return Err(model_error(format!("Invalid size or type of {name}.")));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(model_error)?;
    if bytes.len() as u64 > limit {
        return Err(model_error(format!(
            "The file {name} is unexpectedly large."
        )));
    }
    Ok(bytes)
}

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
    let loaded = load_paths_into_map(paths, WeightLoadOptions::dense(dtype), device)?;
    loaded.into_var_builder(dtype, device)
}

/// Loads shard files one at a time into a single tensor map, dropping each
/// shard's raw bytes before the next shard is read.
fn load_paths_into_map(
    paths: &[PathBuf],
    options: WeightLoadOptions,
    device: &Device,
) -> Result<LoadedWeights, TranscribeError> {
    let mut weights = StreamedWeights::default();
    if paths.len() > MAX_SHARDS {
        return Err(model_error("Too many weight files."));
    }
    for path in paths {
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| model_error("Invalid weight file name."))?;
        weights.load_file(dir, name, None, options, device)?;
    }
    Ok(LoadedWeights {
        tensors: weights.tensors,
        quantized: weights.quantized,
    })
}

/// Loads a model folder that may hold either one `model.safetensors` file or
/// a sharded set described by `model.safetensors.index.json` (the Hugging
/// Face `weight_map` format), converting tensors to `dtype` on `device`.
///
/// Every shard name in the index is validated before anything is read: it
/// must be a plain file name with no `..`, `/`, `\` or leading `/`, so a
/// hostile index can never escape `model_dir`. Each file is checked and
/// streamed tensor by tensor, so even the single-file Full checkpoint
/// needs only one tensor's raw bytes alongside resident weights.
///
/// # Errors
/// [`TranscribeError::Model`] when the index is oversized, malformed or
/// names a traversal path, or when a shard file is missing or corrupt.
pub fn load_sharded_or_single(
    model_dir: &Path,
    dtype: DType,
    device: &Device,
) -> Result<VarBuilder<'static>, TranscribeError> {
    load_sharded_or_single_limited(model_dir, dtype, device, MAX_MODEL_BYTES)
}

/// Bound resident weights to the selected checkpoint's feasible size as well
/// as the global ceiling, including callers with unregistered model folders.
pub(crate) fn load_sharded_or_single_limited(
    model_dir: &Path,
    dtype: DType,
    device: &Device,
    resident_limit: u64,
) -> Result<VarBuilder<'static>, TranscribeError> {
    load_sharded_or_single_with_options(
        model_dir,
        WeightLoadOptions::dense(dtype),
        device,
        resident_limit,
    )?
    .into_var_builder(dtype, device)
}

/// [`load_sharded_or_single_limited`] with [`WeightLoadOptions`], returning
/// dense and quantized weights side by side instead of a `VarBuilder`.
pub(crate) fn load_sharded_or_single_with_options(
    model_dir: &Path,
    options: WeightLoadOptions,
    device: &Device,
    resident_limit: u64,
) -> Result<LoadedWeights, TranscribeError> {
    let index_path = model_dir.join("model.safetensors.index.json");
    let shards = match index_path.symlink_metadata() {
        Ok(_) => {
            let bytes = read_model_json(
                model_dir,
                "model.safetensors.index.json",
                MAX_SHARD_INDEX_BYTES,
            )?;
            Some(shards_from_index(&bytes)?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(model_error(e)),
    };
    let mut weights = StreamedWeights {
        resident_limit: resident_limit.min(MAX_MODEL_BYTES),
        ..Default::default()
    };
    if let Some(shards) = shards {
        for (name, expected) in shards {
            weights.load_file(model_dir, &name, Some(&expected), options, device)?;
        }
    } else {
        weights.load_file(model_dir, "model.safetensors", None, options, device)?;
    }
    Ok(LoadedWeights {
        tensors: weights.tensors,
        quantized: weights.quantized,
    })
}

/// Loads a registered model with [`WeightLoadOptions`], returning dense
/// and quantized weights side by side instead of a `VarBuilder`.
pub(crate) fn load_registered_weights_with_options(
    id: crate::ModelId,
    dir: &Path,
    options: WeightLoadOptions,
    device: &Device,
) -> Result<LoadedWeights, TranscribeError> {
    let spec = crate::registry::model_spec(id).ok_or_else(|| model_error("Unknown model."))?;
    let limit = spec.total_bytes().saturating_mul(2);
    load_sharded_or_single_with_options(dir, options, device, limit)
}

/// JSON maps in the header and index must not silently discard duplicate keys.
struct UniqueMap<T>(HashMap<String, T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for UniqueMap<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MapVisitor<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for MapVisitor<T> {
            type Value = UniqueMap<T>;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a map with unique keys")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = HashMap::new();
                while let Some((key, value)) = map.next_entry()? {
                    if entries.insert(key, value).is_some() || entries.len() > MAX_TENSORS {
                        return Err(serde::de::Error::custom(
                            "Duplicate or excessive model entries",
                        ));
                    }
                }
                Ok(UniqueMap(entries))
            }
        }
        deserializer.deserialize_map(MapVisitor(std::marker::PhantomData))
    }
}

fn shards_from_index(bytes: &[u8]) -> Result<BTreeMap<String, HashSet<String>>, TranscribeError> {
    #[derive(serde::Deserialize)]
    struct Index {
        weight_map: UniqueMap<String>,
    }
    let index: Index = serde_json::from_slice(bytes).map_err(model_error)?;
    let mut shards = BTreeMap::<String, HashSet<String>>::new();
    for (tensor, name) in index.weight_map.0 {
        validate_shard_name(&name).map_err(model_error)?;
        shards.entry(name).or_default().insert(tensor);
        if shards.len() > MAX_SHARDS {
            return Err(model_error("Too many shard files."));
        }
    }
    if shards.is_empty() {
        return Err(model_error("The weight map is empty."));
    }
    Ok(shards)
}

struct StreamedWeights {
    tensors: HashMap<String, Tensor>,
    quantized: HashMap<String, QMatMul>,
    names: HashSet<String>,
    resident_bytes: u64,
    resident_limit: u64,
}
impl Default for StreamedWeights {
    fn default() -> Self {
        Self {
            tensors: HashMap::new(),
            quantized: HashMap::new(),
            names: HashSet::new(),
            resident_bytes: 0,
            resident_limit: MAX_MODEL_BYTES,
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum HeaderEntry {
    Tensor(TensorInfo),
    Metadata(UniqueMap<String>),
}

impl StreamedWeights {
    fn load_file(
        &mut self,
        model_dir: &Path,
        name: &str,
        expected: Option<&HashSet<String>>,
        options: WeightLoadOptions,
        device: &Device,
    ) -> Result<(), TranscribeError> {
        let path = regular_model_file(model_dir, name)?;
        let mut file = File::open(path).map_err(model_error)?;
        let meta = file.metadata().map_err(model_error)?;
        if !meta.is_file() {
            return Err(model_error("The weights must be a regular file."));
        }
        self.load_reader(&mut file, meta.len(), expected, options, device)
    }

    fn load_reader(
        &mut self,
        reader: &mut (impl Read + Seek),
        file_len: u64,
        expected: Option<&HashSet<String>>,
        options: WeightLoadOptions,
        device: &Device,
    ) -> Result<(), TranscribeError> {
        if !(8..=MAX_FILE_BYTES.min(self.resident_limit)).contains(&file_len) {
            return Err(model_error("Invalid weight file size."));
        }
        let mut prefix = [0; 8];
        reader.read_exact(&mut prefix).map_err(model_error)?;
        let header_len = u64::from_le_bytes(prefix);
        if header_len > MAX_HEADER_BYTES || header_len > file_len - 8 {
            return Err(model_error("Invalid safetensors header size."));
        }
        let mut header = vec![0; header_len as usize];
        reader.read_exact(&mut header).map_err(model_error)?;
        let UniqueMap(mut entries) =
            serde_json::from_slice::<UniqueMap<HeaderEntry>>(&header).map_err(model_error)?;
        if let Some(entry) = entries.remove("__metadata__") {
            match entry {
                HeaderEntry::Metadata(metadata) => drop(metadata),
                HeaderEntry::Tensor(_) => return Err(model_error("Invalid safetensors metadata.")),
            }
        }
        let mut infos = entries
            .into_iter()
            .map(|(name, entry)| match entry {
                HeaderEntry::Tensor(info) => Ok((name, info)),
                HeaderEntry::Metadata(_) => Err(model_error("Invalid tensor header.")),
            })
            .collect::<Result<Vec<_>, TranscribeError>>()?;
        if expected.is_some_and(|names| {
            names.len() != infos.len() || infos.iter().any(|(name, _)| !names.contains(name))
        }) {
            return Err(model_error(
                "The shard tensors do not match the weight map.",
            ));
        }
        infos.sort_unstable_by_key(|(_, info)| info.data_offsets);
        let data_start = 8 + header_len;
        let mut end = 0;
        // Validate all shapes, offsets and allocation sizes before reading data.
        for (name, info) in &infos {
            let (start, stop) = info.data_offsets;
            let elements = info
                .shape
                .iter()
                .try_fold(1usize, |n, d| n.checked_mul(*d))
                .filter(|n| *n > 0 && info.shape.len() <= 8)
                .ok_or_else(|| model_error("Invalid tensor shape."))?;
            let bits = elements
                .checked_mul(info.dtype.bitsize())
                .ok_or_else(|| model_error("Tensor size overflow."))?;
            let converted = (elements as u64)
                .checked_mul(options.dtype.size_in_bytes() as u64)
                .ok_or_else(|| model_error("Tensor size overflow."))?;
            // A tensor streamed straight into Q8_0 storage keeps only its
            // quantized bytes resident; its dense copy never counts.
            let stored = if options.quantize_linear_q8 {
                q8_0_stored_bytes(name, info, elements).unwrap_or(converted)
            } else {
                converted
            };
            if start != end
                || stop < start
                || bits % 8 != 0
                || stop - start != bits / 8
                || stop as u64 > file_len - data_start
                || (stop - start) as u64 > MAX_TENSOR_BYTES
                || converted > MAX_TENSOR_BYTES
            {
                return Err(model_error(format!(
                    "Invalid tensor offsets or size for {name}."
                )));
            }
            if !self.names.insert(name.clone()) || self.names.len() > MAX_TENSORS {
                return Err(model_error(format!(
                    "Duplicate or excessive tensor {name}."
                )));
            }
            if !is_batch_counter(name, info) {
                self.resident_bytes = self
                    .resident_bytes
                    .checked_add(stored)
                    .filter(|n| *n <= self.resident_limit)
                    .ok_or_else(|| model_error("The model tensors are too large."))?;
            }
            end = stop;
        }
        if end as u64 != file_len - data_start || infos.is_empty() {
            return Err(model_error("Incomplete safetensors data."));
        }
        // One reused read buffer for the whole file, and the reader is
        // already positioned at `data_start` after the header, so a seek
        // is needed only after a skipped tensor breaks the sequence.
        let mut buf: Vec<u8> = Vec::new();
        let mut cursor: usize = 0;
        for (name, info) in infos {
            if is_batch_counter(&name, &info) {
                continue;
            }
            let (start, stop) = info.data_offsets;
            if cursor != start {
                reader
                    .seek(SeekFrom::Start(data_start + start as u64))
                    .map_err(model_error)?;
            }
            let len = stop - start;
            if buf.len() < len {
                buf.resize(len, 0);
            }
            let slice = &mut buf[..len];
            reader.read_exact(slice).map_err(model_error)?;
            cursor = stop;
            let elements = info
                .shape
                .iter()
                .try_fold(1usize, |n, d| n.checked_mul(*d))
                .filter(|n| *n > 0)
                .ok_or_else(|| model_error("Invalid tensor shape."))?;
            if options.quantize_linear_q8 && q8_0_stored_bytes(&name, &info, elements).is_some() {
                // Quantize from the CPU copy, then let that copy drop:
                // only the Q8_0 blocks stay resident.
                let quantized = {
                    let view =
                        TensorView::new(info.dtype, info.shape, slice).map_err(model_error)?;
                    let cpu = view.load(&Device::Cpu).map_err(model_error)?;
                    let cpu_f32 = if cpu.dtype() == DType::F32 {
                        cpu
                    } else {
                        cpu.to_dtype(DType::F32).map_err(model_error)?
                    };
                    let qtensor = QTensor::quantize_onto(&cpu_f32, GgmlDType::Q8_0, device)
                        .map_err(model_error)?;
                    QMatMul::QTensor(std::sync::Arc::new(qtensor))
                };
                self.quantized.insert(name, quantized);
                continue;
            }
            let view = TensorView::new(info.dtype, info.shape, slice).map_err(model_error)?;
            let loaded = view.load(device).map_err(model_error)?;
            drop(view);
            let tensor = if loaded.dtype() == options.dtype {
                loaded
            } else {
                loaded.to_dtype(options.dtype).map_err(model_error)?
            };
            self.tensors.insert(name, tensor);
        }
        Ok(())
    }
}

/// Resident bytes when `info` is streamed straight into Q8_0 storage, or
/// `None` when it is not an eligible linear weight. Eligible means a
/// two-dimensional `weight` tensor (never an embedding, which models look
/// up by index rather than matmul) whose last dimension is a whole number
/// of Q8_0 blocks, and whose full-size F32 copy fits the one-tensor cap.
/// A Q8_0 block holds 32 values in 34 bytes (32 int8 plus a half scale).
fn q8_0_stored_bytes(name: &str, info: &TensorInfo, elements: usize) -> Option<u64> {
    if !(name == "weight" || name.ends_with(".weight")) || name.contains("embed") {
        return None;
    }
    match info.shape.as_slice() {
        [rows, cols] if *rows > 0 && *cols > 0 && cols.is_multiple_of(32) => {}
        _ => return None,
    }
    let f32_bytes = (elements as u64).checked_mul(4)?;
    if f32_bytes > MAX_TENSOR_BYTES || !elements.is_multiple_of(32) {
        return None;
    }
    (elements as u64 / 32).checked_mul(34)
}

fn is_batch_counter(name: &str, info: &TensorInfo) -> bool {
    name.ends_with(".batch_norm.num_batches_tracked")
        && info.dtype == Dtype::I64
        && info.shape.is_empty()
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

#[cfg(test)]
#[test]
fn m101_t5a_streams_each_tensor_and_validates_before_reading_data() {
    use std::io::Cursor;
    struct BoundedReader {
        cursor: Cursor<Vec<u8>>,
        largest_read: usize,
    }
    impl Read for BoundedReader {
        fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
            self.largest_read = self.largest_read.max(bytes.len());
            if bytes.len() > 2048 {
                return Err(std::io::Error::other("Attempted an oversized read"));
            }
            self.cursor.read(bytes)
        }
    }
    impl Seek for BoundedReader {
        fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
            self.cursor.seek(pos)
        }
    }
    let a = [0x80, 0x3f].repeat(1024); // BF16 1
    let b = [0x20, 0xc0].repeat(1024); // BF16 -2.5
    let bytes = safetensors::serialize(
        [
            ("a", TensorView::new(Dtype::BF16, vec![1024], &a).unwrap()),
            ("b", TensorView::new(Dtype::BF16, vec![1024], &b).unwrap()),
        ],
        Some(HashMap::from([(
            "residual_stream_scale".to_owned(),
            "64".to_owned(),
        )])),
    )
    .unwrap();
    let len = bytes.len() as u64;
    let mut reader = BoundedReader {
        cursor: Cursor::new(bytes),
        largest_read: 0,
    };
    let mut weights = StreamedWeights::default();
    weights
        .load_reader(
            &mut reader,
            len,
            None,
            WeightLoadOptions::dense(DType::F32),
            &Device::Cpu,
        )
        .unwrap();
    assert_eq!(reader.largest_read, 2048);
    assert_eq!(
        weights.tensors["a"].to_vec1::<f32>().unwrap(),
        vec![1.0; 1024]
    );
    assert_eq!(
        weights.tensors["b"].to_vec1::<f32>().unwrap(),
        vec![-2.5; 1024]
    );
    assert_eq!(weights.resident_bytes, 8192);

    let make_file = |header: &str, data_len: usize| {
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend(header.as_bytes());
        bytes.resize(bytes.len() + data_len, 0);
        bytes
    };
    for bytes in [
        vec![0; 7],
        u64::MAX.to_le_bytes().to_vec(),
        256u64.to_le_bytes().to_vec(),
        make_file("{", 0),
        make_file(
            r#"{"a":{"dtype":"BF16","shape":[2],"data_offsets":[0,4]}}"#,
            2,
        ),
        make_file(
            r#"{"a":{"dtype":"BF16","shape":[18446744073709551615,2],"data_offsets":[0,4]}}"#,
            4,
        ),
        make_file(
            r#"{"a":{"dtype":"BF16","shape":[2],"data_offsets":[0,18446744073709551615]}}"#,
            4,
        ),
        make_file(
            r#"{"a":{"dtype":"BF16","shape":[2],"data_offsets":[4,0]}}"#,
            4,
        ),
        make_file(
            r#"{"a":{"dtype":"BF16","shape":[2],"data_offsets":[0,4]},"a":{"dtype":"BF16","shape":[2],"data_offsets":[0,4]}}"#,
            4,
        ),
        make_file(
            r#"{"a":{"dtype":"BF16","shape":[2],"shape":[2],"data_offsets":[0,4]}}"#,
            4,
        ),
        make_file(
            r#"{"__metadata__":42,"a":{"dtype":"BF16","shape":[2],"data_offsets":[0,4]}}"#,
            4,
        ),
    ] {
        let len = bytes.len() as u64;
        let mut reader = BoundedReader {
            cursor: Cursor::new(bytes),
            largest_read: 0,
        };
        let mut weights = StreamedWeights::default();
        assert!(matches!(
            weights.load_reader(
                &mut reader,
                len,
                None,
                WeightLoadOptions::dense(DType::F32),
                &Device::Cpu,
            ),
            Err(TranscribeError::Model(_))
        ));
        assert!(weights.tensors.is_empty());
    }
    // The claimed length is plausible for Full, but a single tensor must
    // never consume that much memory, even before reading the actual bytes.
    let bytes = make_file(
        r#"{"a":{"dtype":"BF16","shape":[268435456],"data_offsets":[0,536870912]}}"#,
        0,
    );
    let len = bytes.len() as u64 + 536_870_912;
    let mut reader = BoundedReader {
        cursor: Cursor::new(bytes),
        largest_read: 0,
    };
    let mut weights = StreamedWeights::default();
    assert!(matches!(
        weights.load_reader(
            &mut reader,
            len,
            None,
            WeightLoadOptions::dense(DType::F32),
            &Device::Cpu,
        ),
        Err(TranscribeError::Model(_))
    ));
    assert!(reader.largest_read < 2048);
}

#[test]
fn m107_s3_quantise_while_loading_drops_the_f32_copy() {
    use candle_core::Module;
    use std::io::Cursor;

    fn f32_bytes(values: &[f32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }
    // The hand-made file, plus the two known linear rows in it. Two rows
    // of 32: one rising through zero, one falling. The largest magnitude
    // is 1.24, so each Q8_0 block scale is 1.24 / 127 and the dequantized
    // error stays within half a step, 0.005, plus float dust.
    fn test_file() -> (Vec<u8>, Vec<f32>, Vec<f32>) {
        // BF16 1.0 is the bit pattern 0x3f80, little endian 0x80, 0x3f.
        let bf16_ones: Vec<u8> = [0x80, 0x3f].repeat(32);
        let row_a: Vec<f32> = (0..32).map(|i| (i as f32 - 15.5) * 0.08).collect();
        let row_b: Vec<f32> = (0..32).map(|i| (15.5 - i as f32) * 0.08).collect();
        let mut linear = row_a.clone();
        linear.extend_from_slice(&row_b);
        let embed = vec![0.5f32; 64];
        let bias = vec![1.0f32, -1.0];
        let narrow = vec![0.25f32; 48];
        let bytes = safetensors::serialize(
            [
                (
                    "encoder.linear.weight",
                    TensorView::new(Dtype::F32, vec![2, 32], &f32_bytes(&linear)).unwrap(),
                ),
                (
                    "bf16.linear.weight",
                    TensorView::new(Dtype::BF16, vec![1, 32], &bf16_ones).unwrap(),
                ),
                (
                    "encoder.linear.bias",
                    TensorView::new(Dtype::F32, vec![2], &f32_bytes(&bias)).unwrap(),
                ),
                (
                    "decoder.embed_tokens.weight",
                    TensorView::new(Dtype::F32, vec![2, 32], &f32_bytes(&embed)).unwrap(),
                ),
                (
                    "small.weight",
                    TensorView::new(Dtype::F32, vec![3, 16], &f32_bytes(&narrow)).unwrap(),
                ),
            ],
            None,
        )
        .unwrap();
        (bytes, row_a, row_b)
    }
    let (bytes, row_a, row_b) = test_file();
    let linear: Vec<f32> = row_a.iter().chain(row_b.iter()).copied().collect();
    let len = bytes.len() as u64;
    let options = WeightLoadOptions {
        dtype: DType::F32,
        quantize_linear_q8: true,
    };

    let mut weights = StreamedWeights::default();
    weights
        .load_reader(
            &mut Cursor::new(bytes.clone()),
            len,
            None,
            options,
            &Device::Cpu,
        )
        .unwrap();

    // Eligible linear weights are quantized; everything else stays dense.
    // No dense copy of a quantized weight is kept anywhere.
    assert!(weights.quantized.contains_key("encoder.linear.weight"));
    assert!(weights.quantized.contains_key("bf16.linear.weight"));
    assert!(!weights.tensors.contains_key("encoder.linear.weight"));
    assert!(!weights.tensors.contains_key("bf16.linear.weight"));
    assert!(weights.tensors.contains_key("encoder.linear.bias"));
    assert!(weights.tensors.contains_key("decoder.embed_tokens.weight"));
    assert!(weights.tensors.contains_key("small.weight"));
    assert_eq!(weights.tensors.len(), 3);
    assert_eq!(weights.quantized.len(), 2);
    assert!(
        weights
            .quantized
            .values()
            .all(|q| matches!(q, QMatMul::QTensor(_)))
    );

    // Resident bytes count Q8_0 blocks (34 bytes per 32 values) for the
    // quantized weights, not their 4-bytes-per-value F32 size:
    // 68 + 34 quantized, 256 + 192 + 8 dense.
    assert_eq!(weights.resident_bytes, 68 + 34 + 256 + 192 + 8);

    let qmm = &weights.quantized["encoder.linear.weight"];
    let QMatMul::QTensor(qtensor) = qmm else {
        panic!("expected a quantized tensor, found {qmm:?}");
    };
    assert_eq!(qtensor.dtype(), GgmlDType::Q8_0);
    assert_eq!(qtensor.shape().dims(), &[2, 32]);
    fn dequantized_close(qtensor: &QTensor, want_flat: &[f32]) -> Vec<Vec<f32>> {
        let back = qtensor
            .dequantize(&Device::Cpu)
            .unwrap()
            .to_vec2::<f32>()
            .unwrap();
        for (want_row, got_row) in want_flat.chunks(32).zip(back.iter()) {
            assert_eq!(got_row.len(), 32);
            for (want, got) in want_row.iter().zip(got_row.iter()) {
                assert!(
                    (want - got).abs() <= 0.006,
                    "dequantized {got} differs from {want} by more than Q8_0 error"
                );
            }
        }
        back
    }
    let back = dequantized_close(qtensor, &linear);
    // And the quantized matmul itself agrees with the dense one on ones.
    fn row_sums_close(qmm: &QMatMul, back: &[Vec<f32>]) {
        let ones_in = Tensor::ones((1, 32), DType::F32, &Device::Cpu).unwrap();
        let out = qmm.forward(&ones_in).unwrap().to_vec2::<f32>().unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].len(), 2);
        for (got, want_row) in out[0].iter().zip(back.iter()) {
            let want: f32 = want_row.iter().sum();
            assert!((got - want).abs() <= 1e-3, "matmul {got} vs row sum {want}");
        }
    }
    row_sums_close(qmm, &back);

    // The same file without the option loads fully dense.
    let mut dense_weights = StreamedWeights::default();
    dense_weights
        .load_reader(
            &mut Cursor::new(bytes),
            len,
            None,
            WeightLoadOptions::dense(DType::F32),
            &Device::Cpu,
        )
        .unwrap();
    assert!(dense_weights.quantized.is_empty());
    assert_eq!(dense_weights.tensors.len(), 5);
    assert_eq!(
        dense_weights.tensors["encoder.linear.weight"]
            .to_vec2::<f32>()
            .unwrap(),
        vec![row_a, row_b]
    );

    // A quantized result cannot be handed out as a dense VarBuilder.
    let loaded = LoadedWeights {
        tensors: HashMap::new(),
        quantized: weights.quantized,
    };
    assert!(matches!(
        loaded.into_var_builder(DType::F32, &Device::Cpu),
        Err(TranscribeError::Model(_))
    ));
}
