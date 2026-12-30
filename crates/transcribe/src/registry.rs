//! The pinned model registry: repos, revisions, files, hashes and licences
//! measured in the t0 spike (`docs/testing/m101-t0-transcription-findings.md`).
//! Revisions are full 40-character commit SHAs, never `main`.

use serde::Serialize;

/// One downloadable file of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManifestFile {
    /// Path relative to the repository root and to the install folder.
    pub path: &'static str,
    /// Exact size in bytes.
    pub size: u64,
    /// SHA-256 as 64 lower-case hex digits.
    pub sha256: &'static str,
}

/// Which model architecture a model belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelFamily {
    Whisper,
    Parakeet,
    Cohere,
    Aligner,
}

impl ModelFamily {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Whisper => "whisper",
            Self::Parakeet => "parakeet",
            Self::Cohere => "cohere",
            Self::Aligner => "aligner",
        }
    }
}

/// Whether a model transcribes speech or only sharpens word times.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelRole {
    Transcriber,
    Aligner,
}

impl ModelRole {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Transcriber => "transcriber",
            Self::Aligner => "aligner",
        }
    }
}

/// Every model the app can offer for download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum ModelId {
    WhisperTinyEn,
    WhisperBaseEn,
    WhisperSmallEn,
    WhisperMediumEn,
    WhisperLargeV3Turbo,
    ParakeetTdt06bV2,
    CohereTranscribe2Nano,
    CohereTranscribe2,
    Wav2vec2Base960h,
}

impl ModelId {
    /// The registry slug, also the install folder name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WhisperTinyEn => "whisper-tiny-en",
            Self::WhisperBaseEn => "whisper-base-en",
            Self::WhisperSmallEn => "whisper-small-en",
            Self::WhisperMediumEn => "whisper-medium-en",
            Self::WhisperLargeV3Turbo => "whisper-large-v3-turbo",
            Self::ParakeetTdt06bV2 => "parakeet-tdt-0.6b-v2",
            Self::CohereTranscribe2Nano => "cohere-transcribe-2-nano",
            Self::CohereTranscribe2 => "cohere-transcribe-2",
            Self::Wav2vec2Base960h => "wav2vec2-base-960h",
        }
    }

    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        MODELS.iter().find(|s| s.id.as_str() == slug).map(|s| s.id)
    }

    #[must_use]
    pub fn family(self) -> ModelFamily {
        model_spec(self).map_or(ModelFamily::Whisper, |s| s.family)
    }

    #[must_use]
    pub fn is_whisper(self) -> bool {
        self.family() == ModelFamily::Whisper
    }

    /// Whether the model transcribes the course's language, not English alone.
    #[must_use]
    pub fn several_languages(self) -> bool {
        matches!(
            self,
            Self::WhisperLargeV3Turbo | Self::CohereTranscribe2Nano | Self::CohereTranscribe2
        )
    }

    /// The measured chunk overlap for this model (step b2); 2 s when the
    /// model has no registry entry.
    #[must_use]
    pub fn chunk_overlap_secs(self) -> u32 {
        model_spec(self).map_or(2, |spec| spec.chunk_overlap_secs)
    }
}

/// How a model's two-dimensional linear weights are stored when it runs
/// on the CPU. Metal never uses Q8_0: F16/BF16 dense weights are faster
/// there, so the CPU choice below only applies off Metal.
///
/// The decision is per model, measured on samples A–C against the
/// s1 baseline in `docs/testing/m107-bench-baseline.md` (step s6):
/// a model keeps Q8 only when its transcripts, word error and word
/// onsets stay within those tolerances.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CpuWeights {
    /// Dense F32 weights on the CPU.
    Dense,
    /// Q8_0 weights on the CPU, quantized while loading.
    Q8,
}

impl CpuWeights {
    /// Whether this choice means Q8_0 storage on a CPU device.
    #[must_use]
    pub const fn is_q8(self) -> bool {
        matches!(self, Self::Q8)
    }
}

/// One model's download manifest and credit text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelSpec {
    pub id: ModelId,
    pub display_name: &'static str,
    pub repo: &'static str,
    pub revision: &'static str,
    pub family: ModelFamily,
    pub role: ModelRole,
    /// CPU weight storage decision (step s6; see [`CpuWeights`]).
    pub cpu_weights: CpuWeights,
    /// Chunk overlap in seconds for long recordings, measured per model
    /// in step b2 (`docs/testing/m107-bench-baseline.md`): the smallest
    /// overlap that keeps word onsets within the 5 ms tolerance.
    pub chunk_overlap_secs: u32,
    pub licence: &'static str,
    pub credit: &'static str,
    pub speed_note: &'static str,
    pub accuracy_note: &'static str,
    pub files: &'static [ManifestFile],
}

impl ModelSpec {
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Whether linear weights should load as Q8_0 while streaming on
    /// this run: the registry picked Q8 for this model and the device
    /// is not Metal.
    #[must_use]
    pub fn quantizes_on_cpu(self, is_metal: bool) -> bool {
        !is_metal && self.cpu_weights.is_q8()
    }

    /// The Hugging Face model page.
    #[must_use]
    pub fn page_url(&self) -> String {
        format!("https://huggingface.co/{}", self.repo)
    }
}

const WHISPER_CREDIT: &str = "Whisper by OpenAI — MIT License (Copyright (c) 2022 OpenAI).";
const ALIGNER_CREDIT: &str = "wav2vec2-base-960h by Meta — Apache License 2.0.";
const PARAKEET_CREDIT: &str = "Parakeet TDT 0.6B v2 by NVIDIA — Creative Commons Attribution 4.0 International (CC-BY-4.0, https://creativecommons.org/licenses/by/4.0/). Safetensors conversion by mlx-community (mlx-community/parakeet-tdt-0.6b-v2, base model nvidia/parakeet-tdt-0.6b-v2, CC-BY-4.0).";
const COHERE_CREDIT: &str = "Cohere Transcribe 2 by Cohere Labs — Apache License 2.0.";

const WHISPER_TINY_FILES: &[ManifestFile] = &[
    ManifestFile {
        path: "model.safetensors",
        size: 151_060_136,
        sha256: "db59695928ded6043adaef491a53ef4e12da9611184d77c53baa691a60b958ad",
    },
    ManifestFile {
        path: "config.json",
        size: 1_937,
        sha256: "b5366317df280f79e6cc366f259f379674f81a8721d458acf2e00680ccb10b1d",
    },
    ManifestFile {
        path: "tokenizer.json",
        size: 2_405_679,
        sha256: "5eb60cec1e77aeeb6869a2bb5a8e01a84c3fe5d072d75369343021fe6f5310d0",
    },
];
const WHISPER_BASE_FILES: &[ManifestFile] = &[
    ManifestFile {
        path: "model.safetensors",
        size: 290_401_888,
        sha256: "d4dd5542fd6a1d35639e21384238f3bfe6c557c849d392b5905d33ee29e71db5",
    },
    ManifestFile {
        path: "config.json",
        size: 1_937,
        sha256: "160c1df40a60d4ef5a6014d536fd845c33aabfd1f318458ac7f87cfe91ebbe76",
    },
    ManifestFile {
        path: "tokenizer.json",
        size: 2_405_679,
        sha256: "5eb60cec1e77aeeb6869a2bb5a8e01a84c3fe5d072d75369343021fe6f5310d0",
    },
];
const WHISPER_SMALL_FILES: &[ManifestFile] = &[
    ManifestFile {
        path: "model.safetensors",
        size: 966_992_008,
        sha256: "6014ac49b506df900f66f4aca6b0801eed7245594ace97bcaf73e0ae5b863066",
    },
    ManifestFile {
        path: "config.json",
        size: 1_943,
        sha256: "3441094addfb2a31ef62ea117e95bd6e437bbad8e93d3697fe420a4a6d3603a5",
    },
    ManifestFile {
        path: "tokenizer.json",
        size: 2_405_679,
        sha256: "5eb60cec1e77aeeb6869a2bb5a8e01a84c3fe5d072d75369343021fe6f5310d0",
    },
];
const WHISPER_MEDIUM_FILES: &[ManifestFile] = &[
    ManifestFile {
        path: "model.safetensors",
        size: 3_055_540_208,
        sha256: "8f731340f569588236c21f794c33e83b7cc5a297511d2bdc30117ea969004311",
    },
    ManifestFile {
        path: "config.json",
        size: 1_945,
        sha256: "4601bc6340054a7573f10765e785177bab1545d9c83c4f238f7d72fc08b07add",
    },
    ManifestFile {
        path: "tokenizer.json",
        size: 2_405_679,
        sha256: "5eb60cec1e77aeeb6869a2bb5a8e01a84c3fe5d072d75369343021fe6f5310d0",
    },
];
const WHISPER_TURBO_FILES: &[ManifestFile] = &[
    ManifestFile {
        path: "model.safetensors",
        size: 1_617_824_864,
        sha256: "542566a422ae4f3fd23f1ba11add198fca01bbf82e66e6a2857b3f608b1eb9d1",
    },
    ManifestFile {
        path: "config.json",
        size: 1_256,
        sha256: "c5b526b3e3cd64cd8940dabb45e8ba726629e22d8ed389c29b552f9140daf04a",
    },
    ManifestFile {
        path: "tokenizer.json",
        size: 2_710_337,
        sha256: "297b13372ac43916285644fb9687add3cc62ee2a1adb60da3dc25cc94c1871fd",
    },
];
const WAV2VEC2_FILES: &[ManifestFile] = &[
    ManifestFile {
        path: "model.safetensors",
        size: 377_607_901,
        sha256: "8aa76ab2243c81747a1f832954586bc566090c83a0ac167df6f31f0fa917d74a",
    },
    ManifestFile {
        path: "config.json",
        size: 1_596,
        sha256: "d3ec255c063d9f95057b553b19c20135b259875834a4fe9deb218a6be25b4cf3",
    },
    ManifestFile {
        path: "vocab.json",
        size: 291,
        sha256: "19727f8944fe6459fc3f240ae2c198395b740f6a029bd23e06656266b83bcf64",
    },
];
const PARAKEET_FILES: &[ManifestFile] = &[
    ManifestFile {
        path: "model.safetensors",
        size: 2_471_559_904,
        sha256: "b958c37a6baa6874a279108755c8f2818e27bf647d72d54800a234a421341dfe",
    },
    ManifestFile {
        path: "config.json",
        size: 36_176,
        sha256: "9bd323e60afe2615c983a5d9fc3a2c0470df2a03edf90c0f861bd59509d07264",
    },
    ManifestFile {
        path: "tokenizer.model",
        size: 251_396,
        sha256: "5a3a82c48998709f9bc9f5db2924d99a899d20bf82550ca52272da7c7557b0a0",
    },
    ManifestFile {
        path: "tokenizer.vocab",
        size: 10_393,
        sha256: "dbe7ec6bd066c4526080940e1614e6582b9161515e856c2c39a1d49267c88cbc",
    },
    ManifestFile {
        path: "vocab.txt",
        size: 5_066,
        sha256: "70b25deed256d79365a3c290d6191c31cc2315d952faf18d5c3a334f46e4866e",
    },
];
const COHERE_NANO_FILES: &[ManifestFile] = &[
    ManifestFile {
        path: "model.safetensors",
        size: 912_147_414,
        sha256: "4b59b6cec716eb988ac7e2e519293d42c5ddd6c615f58914849508f6d2bedc14",
    },
    ManifestFile {
        path: "config.json",
        size: 1_936,
        sha256: "257e3681520efc671c34dc065cb04efdb93cb0688ace7654ea2662e5ee506d95",
    },
    ManifestFile {
        path: "processor_config.json",
        size: 1_187,
        sha256: "c6b8badb39b4621af0348edf9c2fca088ff178d8b6e664933c5023ced493b773",
    },
    ManifestFile {
        path: "tokenizer.json",
        size: 1_816_684,
        sha256: "e1d0e811976d86979b8d4320d26b52c626b45588b1d9bb39846613bdb054fee5",
    },
    ManifestFile {
        path: "tokenizer_config.json",
        size: 4_238,
        sha256: "9acb489676f6933e83f121cb0974d1f055b283dca5b7bf7c99cc647c7942abc3",
    },
    ManifestFile {
        path: "special_tokens_map.json",
        size: 4_086,
        sha256: "d385b32b139031cd70ae6d5010b6ad47803e4e5e672418a8e2a10353eddb09bf",
    },
    ManifestFile {
        path: "generation_config.json",
        size: 250,
        sha256: "66f1c7bee7c16a0ec29b660a9c178693aa3aebc527b5b49491eae5485f947bf4",
    },
    ManifestFile {
        path: "chat_template.jinja",
        size: 1_921,
        sha256: "54a355aeca36937a3152140f93316847497717c68bdcbd534ec0db154812746c",
    },
    ManifestFile {
        path: "alignment_tokenizer/tokenizer.json",
        size: 1_639_617,
        sha256: "f8cc0473d6eddf38289a2084c3a12bbf211911ff95819fe5f3ee43c113bb1587",
    },
    ManifestFile {
        path: "alignment_tokenizer/tokenizer_config.json",
        size: 269,
        sha256: "0c661b8af99274bf302673793b8e85ae90050d330a8be42cf121f61c64c75f68",
    },
];
const COHERE_FILES: &[ManifestFile] = &[
    ManifestFile {
        path: "model.safetensors",
        size: 4_294_823_566,
        sha256: "fa297096a0ca09110b7d21c89a8987ed5e8bfbd377809221dd45f0da11319e30",
    },
    ManifestFile {
        path: "config.json",
        size: 1_938,
        sha256: "ef82fbeab78cb16d616784ca68a0b718c1fefde75bb22de1703fb7a9fa006a68",
    },
    ManifestFile {
        path: "processor_config.json",
        size: 1_187,
        sha256: "c6b8badb39b4621af0348edf9c2fca088ff178d8b6e664933c5023ced493b773",
    },
    ManifestFile {
        path: "tokenizer.json",
        size: 1_816_684,
        sha256: "e1d0e811976d86979b8d4320d26b52c626b45588b1d9bb39846613bdb054fee5",
    },
    ManifestFile {
        path: "tokenizer_config.json",
        size: 4_238,
        sha256: "9acb489676f6933e83f121cb0974d1f055b283dca5b7bf7c99cc647c7942abc3",
    },
    ManifestFile {
        path: "special_tokens_map.json",
        size: 4_086,
        sha256: "d385b32b139031cd70ae6d5010b6ad47803e4e5e672418a8e2a10353eddb09bf",
    },
    ManifestFile {
        path: "generation_config.json",
        size: 250,
        sha256: "66f1c7bee7c16a0ec29b660a9c178693aa3aebc527b5b49491eae5485f947bf4",
    },
    ManifestFile {
        path: "chat_template.jinja",
        size: 1_921,
        sha256: "54a355aeca36937a3152140f93316847497717c68bdcbd534ec0db154812746c",
    },
    ManifestFile {
        path: "alignment_tokenizer/tokenizer.json",
        size: 1_639_617,
        sha256: "f8cc0473d6eddf38289a2084c3a12bbf211911ff95819fe5f3ee43c113bb1587",
    },
    ManifestFile {
        path: "alignment_tokenizer/tokenizer_config.json",
        size: 269,
        sha256: "0c661b8af99274bf302673793b8e85ae90050d330a8be42cf121f61c64c75f68",
    },
];

/// Every offered model, with its pinned manifest.
pub static MODELS: &[ModelSpec] = &[
    ModelSpec {
        id: ModelId::WhisperTinyEn,
        display_name: "Whisper Tiny (English)",
        repo: "openai/whisper-tiny.en",
        revision: "87c7102498dcde7456f24cfd30239ca606ed9063",
        family: ModelFamily::Whisper,
        role: ModelRole::Transcriber,
        // Q8_0 measurably drifts on tiny.en sample B; dense stays.
        cpu_weights: CpuWeights::Dense,
        chunk_overlap_secs: 2,
        licence: "MIT",
        credit: WHISPER_CREDIT,
        speed_note: "Fastest Whisper; rough word times that the helper then sharpens.",
        accuracy_note: "Least accurate Whisper on test narrations; about 150 ms median word-onset error before sharpening.",
        files: WHISPER_TINY_FILES,
    },
    ModelSpec {
        id: ModelId::WhisperBaseEn,
        display_name: "Whisper Base (English)",
        repo: "openai/whisper-base.en",
        revision: "911407f4214e0e1d82085af863093ec0b66f9cd6",
        family: ModelFamily::Whisper,
        role: ModelRole::Transcriber,
        // Q8_0 exceeds the unassisted onset limits on samples B and C.
        cpu_weights: CpuWeights::Dense,
        chunk_overlap_secs: 2,
        licence: "MIT",
        credit: WHISPER_CREDIT,
        speed_note: "Small download; rough word times that the helper then sharpens.",
        accuracy_note: "Sharpened word times land near 45 ms median error on test narrations.",
        files: WHISPER_BASE_FILES,
    },
    ModelSpec {
        id: ModelId::WhisperSmallEn,
        display_name: "Whisper Small (English)",
        repo: "openai/whisper-small.en",
        revision: "e8727524f962ee844a7319d92be39ac1bd25655a",
        family: ModelFamily::Whisper,
        role: ModelRole::Transcriber,
        cpu_weights: CpuWeights::Q8,
        chunk_overlap_secs: 2,
        licence: "MIT",
        credit: WHISPER_CREDIT,
        speed_note: "A balanced Whisper size; rough word times that the helper then sharpens.",
        accuracy_note: "Good text accuracy; sharpened word times land near 45 ms median error on test narrations.",
        files: WHISPER_SMALL_FILES,
    },
    ModelSpec {
        id: ModelId::WhisperMediumEn,
        display_name: "Whisper Medium (English)",
        repo: "openai/whisper-medium.en",
        revision: "2e98eb6279edf5095af0c8dedb36bdec0acd172b",
        family: ModelFamily::Whisper,
        role: ModelRole::Transcriber,
        // Not measured in step s6 (no bench weights); dense until proven.
        cpu_weights: CpuWeights::Dense,
        chunk_overlap_secs: 2,
        licence: "MIT",
        credit: WHISPER_CREDIT,
        speed_note: "Large download and slower; rough word times that the helper then sharpens.",
        accuracy_note: "Strong text accuracy; word times still rely on the helper for precision.",
        files: WHISPER_MEDIUM_FILES,
    },
    ModelSpec {
        id: ModelId::WhisperLargeV3Turbo,
        display_name: "Whisper Large v3 Turbo",
        repo: "openai/whisper-large-v3-turbo",
        revision: "41f01f3fe87f28c78e2fbf8b568835947dd65ed9",
        family: ModelFamily::Whisper,
        role: ModelRole::Transcriber,
        // Not measured in step s6 (no bench weights); dense until proven.
        cpu_weights: CpuWeights::Dense,
        chunk_overlap_secs: 2,
        licence: "MIT",
        credit: WHISPER_CREDIT,
        speed_note: "Large download; fast for its size, with rough word times the helper sharpens.",
        accuracy_note: "Strongest Whisper text accuracy; word times still rely on the helper for precision.",
        files: WHISPER_TURBO_FILES,
    },
    ModelSpec {
        id: ModelId::ParakeetTdt06bV2,
        display_name: "Parakeet TDT 0.6B v2",
        repo: "mlx-community/parakeet-tdt-0.6b-v2",
        revision: "8ae155301e23d820d82aa60d24817c900e69e487",
        family: ModelFamily::Parakeet,
        role: ModelRole::Transcriber,
        cpu_weights: CpuWeights::Q8,
        // Step b2 measured: at 2 s overlap sample B's median onset
        // error rises past the 5 ms tolerance (56 ms CPU / 58 ms Metal
        // against the 44 ms baseline); 3 s holds it on both devices.
        chunk_overlap_secs: 3,
        licence: "CC-BY-4.0",
        credit: PARAKEET_CREDIT,
        speed_note: "Very fast native timing; a large download.",
        accuracy_note: "Native word times near 35-75 ms median error on test narrations.",
        files: PARAKEET_FILES,
    },
    ModelSpec {
        id: ModelId::CohereTranscribe2Nano,
        display_name: "Cohere Transcribe 2 Nano",
        repo: "CohereLabs/cohere-transcribe-2.0-nano",
        revision: "d99838e261282b5198596c33d7a106ca66230ff0",
        family: ModelFamily::Cohere,
        role: ModelRole::Transcriber,
        cpu_weights: CpuWeights::Q8,
        chunk_overlap_secs: 2,
        licence: "Apache-2.0",
        credit: COHERE_CREDIT,
        speed_note: "Fast native timing at a moderate download size.",
        accuracy_note: "Most accurate native word times measured: about 12-15 ms median error on test narrations.",
        files: COHERE_NANO_FILES,
    },
    ModelSpec {
        id: ModelId::CohereTranscribe2,
        display_name: "Cohere Transcribe 2",
        repo: "CohereLabs/cohere-transcribe-2.0",
        revision: "e7a14c47621a0b2f905fe22e42f601ac0e218201",
        family: ModelFamily::Cohere,
        role: ModelRole::Transcriber,
        // Step s6 tried the Nano checkpoint only; Full stays dense.
        cpu_weights: CpuWeights::Dense,
        chunk_overlap_secs: 2,
        licence: "Apache-2.0",
        credit: COHERE_CREDIT,
        speed_note: "Largest download and heaviest memory use; 16 GB of RAM or more is recommended.",
        accuracy_note: "Native word times near 16-19 ms median error on test narrations, like Nano.",
        files: COHERE_FILES,
    },
    ModelSpec {
        id: ModelId::Wav2vec2Base960h,
        display_name: "Word-timing helper (wav2vec2)",
        repo: "facebook/wav2vec2-base-960h",
        revision: "22aad52d435eb6dbaf354bdad9b0da84ce7d6156",
        family: ModelFamily::Aligner,
        role: ModelRole::Aligner,
        cpu_weights: CpuWeights::Q8,
        chunk_overlap_secs: 2,
        licence: "Apache-2.0",
        credit: ALIGNER_CREDIT,
        speed_note: "Aligns known words to the audio; downloaded automatically with a Whisper model.",
        accuracy_note: "Aligning an exact script gives about 27-41 ms median word-onset error on test narrations.",
        files: WAV2VEC2_FILES,
    },
];

#[must_use]
pub fn model_spec(id: ModelId) -> Option<&'static ModelSpec> {
    MODELS.iter().find(|s| s.id == id)
}

#[must_use]
pub fn model_by_slug(slug: &str) -> Option<&'static ModelSpec> {
    MODELS.iter().find(|s| s.id.as_str() == slug)
}

/// Total download bytes for `id`, plus the aligner's bytes when a Whisper
/// model needs the helper and `is_installed` says it is missing.
#[must_use]
pub fn combined_download_bytes(id: ModelId, is_installed: &dyn Fn(ModelId) -> bool) -> u64 {
    let Some(spec) = model_spec(id) else {
        return 0;
    };
    let mut total = spec.total_bytes();
    if spec.family == ModelFamily::Whisper
        && !is_installed(ModelId::Wav2vec2Base960h)
        && let Some(aligner) = model_spec(ModelId::Wav2vec2Base960h)
    {
        total = total.saturating_add(aligner.total_bytes());
    }
    total
}

#[cfg(test)]
#[test]
fn m107_s6_cpu_weight_decisions_match_the_measured_policy() {
    let q8 = |id: ModelId| {
        model_spec(id).is_some_and(|s| s.quantizes_on_cpu(false)) && {
            let spec = model_spec(id).unwrap_or_else(|| panic!("{id:?} must be registered"));
            !spec.quantizes_on_cpu(true)
        }
    };
    // Only Small passed both token and onset checks with Q8.
    assert!(!q8(ModelId::WhisperBaseEn));
    assert!(q8(ModelId::WhisperSmallEn));
    assert!(!q8(ModelId::WhisperTinyEn));
    assert!(!q8(ModelId::WhisperMediumEn));
    assert!(!q8(ModelId::WhisperLargeV3Turbo));
    assert!(!CpuWeights::Dense.is_q8());
    assert!(CpuWeights::Q8.is_q8());
    // Every spec carries a decision, whichever way it landed in s6
    // measuring; Q8 is never on for Metal.
    for spec in MODELS {
        assert!(!spec.quantizes_on_cpu(true), "{}", spec.id.as_str());
    }
}

#[test]
fn m107_b2_chunk_overlap_values_match_the_measured_table() {
    // Measured in step b2 on samples A-C (CPU and Metal where it
    // differs): the smallest overlap holding the 5 ms onset tolerance
    // against the s1 baseline. Whisper Tiny's sample B median is
    // 361 ms at 2, 3 and 5 s alike, so no measured overlap holds its
    // tolerance; it keeps the smallest, 2 s, recorded in
    // `docs/testing/m107-bench-baseline.md`.
    for spec in MODELS {
        let want = if spec.id == ModelId::ParakeetTdt06bV2 {
            3
        } else {
            2
        };
        assert_eq!(spec.chunk_overlap_secs, want, "{}", spec.id.as_str());
        assert_eq!(spec.id.chunk_overlap_secs(), want, "{}", spec.id.as_str());
    }
}
