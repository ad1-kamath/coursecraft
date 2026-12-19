# M101 Part 2 — t0 Transcription Spike Findings

Measurement spike for word-timed narration (see `docs/testing/m101-part2-plan.md`).
All model files, sample audio, and spike code lived outside the repository in
`target/m101-models/` and are **not** part of the repo. No crate code and no
`Cargo.lock` were modified by this step.

- Date: 2026-12-19
- Machine: Apple M5 (arm64), 24 GiB unified memory, macOS
- Method: Hugging Face REST API (`/api/models/<repo>?blobs=true`) for the pinned
  revision, byte sizes and LFS SHA-256 values; safetensors headers read by
  HTTP range request (first bytes only, no bulk download needed for the large
  models); full downloads + local `shasum -a 256` verification for every model
  marked "verified" below. Public-download check: unauthenticated
  `HEAD https://huggingface.co/<repo>/resolve/<revision>/<file>` returned
  HTTP 200 for every model (no token used anywhere).

SHA-256 verification result: for `whisper-tiny.en`, `whisper-base.en`,
`whisper-small.en`, `wav2vec2-base-960h`, `parakeet-tdt-0.6b-v2` (MLX
conversion and NVIDIA `.nemo`), and **both** Cohere models, the locally
computed SHA-256 of the downloaded `model.safetensors` **exactly matches**
the LFS SHA-256 reported by the API. That validates reading the remaining
(not bulk-downloaded: `whisper-medium.en`, `whisper-large-v3-turbo`) LFS
hashes straight from the API.

---

## 1. Model manifest (pinned revisions, licences, credits)

`ModelId` values are the plan's registry ids. Revisions are full 40-character
commit SHAs as returned by the API at spike time; never pin `main`.

| ModelId | Repo | Pinned revision (40-char) | Licence (card / upstream) | Gated? |
|---|---|---|---|---|
| `whisper-tiny-en` | `openai/whisper-tiny.en` | `87c7102498dcde7456f24cfd30239ca606ed9063` | card tag: apache-2.0 (see note) / upstream MIT | No |
| `whisper-base-en` | `openai/whisper-base.en` | `911407f4214e0e1d82085af863093ec0b66f9cd6` | card tag: apache-2.0 / upstream MIT | No |
| `whisper-small-en` | `openai/whisper-small.en` | `e8727524f962ee844a7319d92be39ac1bd25655a` | card tag: apache-2.0 / upstream MIT | No |
| `whisper-medium-en` | `openai/whisper-medium.en` | `2e98eb6279edf5095af0c8dedb36bdec0acd172b` | card tag: apache-2.0 / upstream MIT | No |
| `whisper-large-v3-turbo` | `openai/whisper-large-v3-turbo` | `41f01f3fe87f28c78e2fbf8b568835947dd65ed9` | MIT (card tag and upstream agree) | No |
| `wav2vec2-base-960h` | `facebook/wav2vec2-base-960h` | `22aad52d435eb6dbaf354bdad9b0da84ce7d6156` | Apache-2.0 | No |
| `parakeet-tdt-0.6b-v2` | `mlx-community/parakeet-tdt-0.6b-v2` (conversion) — original: `nvidia/parakeet-tdt-0.6b-v2` | conversion: `8ae155301e23d820d82aa60d24817c900e69e487`; original: `c00e38779b028d48624b08ab3d9909952db43901` | CC-BY-4.0 (both repos) | No |
| `cohere-transcribe-2-nano` | `CohereLabs/cohere-transcribe-2.0-nano` | `d99838e261282b5198596c33d7a106ca66230ff0` | Apache-2.0 | No |
| `cohere-transcribe-2` | `CohereLabs/cohere-transcribe-2.0` | `e7a14c47621a0b2f905fe22e42f601ac0e218201` | Apache-2.0 | No |

Model pages: `https://huggingface.co/<repo>` for each repo above.

**Licence note (Whisper `.en`):** the four `.en` Hugging Face cards carry the
`license:apache-2.0` tag, which appears to be conversion metadata from the
transformers upload. The upstream OpenAI Whisper LICENSE (fetched from
`openai/whisper` during this spike) is MIT, and the `large-v3-turbo` card says
MIT. **Recommendation:** show MIT in the download dialog (per the plan) and
keep the upstream wording: "MIT License, Copyright (c) 2022 OpenAI". Flag for
the owner if they prefer to mirror the card tag instead.

### Exact credit text for the UI / ATTRIBUTION.md

- Whisper (all five): `Whisper by OpenAI — MIT License (Copyright (c) 2022 OpenAI).`
- wav2vec2 helper: `wav2vec2-base-960h by Meta — Apache License 2.0.`
- Parakeet: `Parakeet TDT 0.6B v2 by NVIDIA — Creative Commons Attribution 4.0
  International (CC-BY-4.0, https://creativecommons.org/licenses/by/4.0/).
  Safetensors conversion by mlx-community (mlx-community/parakeet-tdt-0.6b-v2,
  base model nvidia/parakeet-tdt-0.6b-v2, CC-BY-4.0).`
  NVIDIA's card requires attribution under CC-BY-4.0 and contains no separate
  citation block; the credit above carries creator + licence + link, which is
  what CC-BY-4.0 asks for.
- Cohere (both): `Cohere Transcribe 2 by Cohere Labs — Apache License 2.0.`

### Runtime files per model (exact path, byte size, SHA-256)

Only the files the transcribe crate needs — not the repo's duplicate
Flax/TF/PyTorch weight copies (`flax_model.msgpack`, `tf_model.h5`,
`pytorch_model.bin`), test audio, or card images. `sha256` is the file's
SHA-256 (LFS `oid` for weight files; computed locally for the small text
files, all of which were downloaded).

#### whisper-tiny-en — total 153,467,752 bytes

| path | bytes | sha256 |
|---|---|---|
| `model.safetensors` | 151060136 | `db59695928ded6043adaef491a53ef4e12da9611184d77c53baa691a60b958ad` |
| `config.json` | 1937 | `b5366317df280f79e6cc366f259f379674f81a8721d458acf2e00680ccb10b1` |
| `tokenizer.json` | 2405679 | `5eb60cec1e77aeeb6869a2bb5a8e01a84c3fe5d072d75369343021fe6f5310d0` |

#### whisper-base-en — total 292,809,504 bytes

| path | bytes | sha256 |
|---|---|---|
| `model.safetensors` | 290401888 | `d4dd5542fd6a1d35639e21384238f3bfe6c557c849d392b5905d33ee29e71db5` |
| `config.json` | 1937 | `160c1df40a60d4ef5a6014d536fd845c33aabfd1f318458ac7f87cfe91ebbe76` |
| `tokenizer.json` | 2405679 | `5eb60cec1e77aeeb6869a2bb5a8e01a84c3fe5d072d75369343021fe6f5310d0` |

#### whisper-small-en — total 969,399,630 bytes

| path | bytes | sha256 |
|---|---|---|
| `model.safetensors` | 966992008 | `6014ac49b506df900f66f4aca6b0801eed7245594ace97bcaf73e0ae5b863066` |
| `config.json` | 1943 | `3441094addfb2a31ef62ea117e95bd6e437bbad8e93d3697fe420a4a6d3603a5` |
| `tokenizer.json` | 2405679 | `5eb60cec1e77aeeb6869a2bb5a8e01a84c3fe5d072d75369343021fe6f5310d0` |

#### whisper-medium-en — total 3,057,947,832 bytes

| path | bytes | sha256 |
|---|---|---|
| `model.safetensors` | 3055540208 | `8f731340f569588236c21f794c33e83b7cc5a297511d2bdc30117ea969004311` |
| `config.json` | 1945 | `4601bc6340054a7573f10765e785177bab1545d9c83c4f238f7d72fc08b07add` |
| `tokenizer.json` | 2405679 | `5eb60cec1e77aeeb6869a2bb5a8e01a84c3fe5d072d75369343021fe6f5310d0` |

#### whisper-large-v3-turbo — total 1,620,536,457 bytes

| path | bytes | sha256 |
|---|---|---|
| `model.safetensors` | 1617824864 | `542566a422ae4f3fd23f1ba11add198fca01bbf82e66e6a2857b3f608b1eb9d1` |
| `config.json` | 1256 | `c5b526b3e3cd64cd8940dabb45e8ba726629e22d8ed389c29b552f9140daf04a` |
| `tokenizer.json` | 2710337 | `297b13372ac43916285644fb9687add3cc62ee2a1adb60da3dc25cc94c1871fd` |

#### wav2vec2-base-960h — total 377,609,788 bytes

| path | bytes | sha256 |
|---|---|---|
| `model.safetensors` | 377607901 | `8aa76ab2243c81747a1f832954586bc566090c83a0ac167df6f31f0fa917d74a` |
| `config.json` | 1596 | `d3ec255c063d9f95057b553b19c20135b259875834a4fe9deb218a6be25b4cf3` |
| `vocab.json` | 291 | `19727f8944fe6459fc3f240ae2c198395b740f6a029bd23e06656266b83bcf64` |

#### parakeet-tdt-0.6b-v2 (mlx-community safetensors conversion) — total 2,471,862,935 bytes

| path | bytes | sha256 |
|---|---|---|
| `model.safetensors` | 2471559904 | `b958c37a6baa6874a279108755c8f2818e27bf647d72d54800a234a421341dfe` |
| `config.json` | 36176 | `9bd323e60afe2615c983a5d9fc3a2c0470df2a03edf90c0f861bd59509d07264` |
| `tokenizer.model` | 251396 | `5a3a82c48998709f9bc9f5db2924d99a899d20bf82550ca52272da7c7557b0a0` |
| `tokenizer.vocab` | 10393 | `dbe7ec6bd066c4526080940e1614e6582b9161515e856c2c39a1d49267c88cbc` |
| `vocab.txt` | 5066 | `70b25deed256d79365a3c290d6191c31cc2315d952faf18d5c3a334f46e4866e` |

For reference, NVIDIA's original repo contains a single weight file,
`parakeet-tdt-0.6b-v2.nemo` (2,472,222,720 bytes, sha256
`d99e39955c9d3d0350d8fb7c75e40c64a2b2eaeb003883d7c941fd2e8747b28c`, verified
locally). Inside the `.nemo` tar: `model_config.yaml`, `model_weights.ckpt`
(a PyTorch zip checkpoint — pickle, **not** safetensors), and the three
tokenizer files above (byte-identical names/sizes to the conversion's).
See §2 for why the conversion is the recommended download source.

#### cohere-transcribe-2-nano — total 915,617,602 bytes

| path | bytes | sha256 |
|---|---|---|
| `model.safetensors` | 912147414 | `4b59b6cec716eb988ac7e2e519293d42c5ddd6c615f58914849508f6d2bedc14` |
| `config.json` | 1936 | `257e3681520efc671c34dc065cb04efdb93cb0688ace7654ea2662e5ee506d95` |
| `processor_config.json` | 1187 | `c6b8badb39b4621af0348edf9c2fca088ff178d8b6e664933c5023ced493b773` |
| `tokenizer.json` | 1816684 | `e1d0e811976d86979b8d4320d26b52c626b45588b1d9bb39846613bdb054fee5` |
| `tokenizer_config.json` | 4238 | `9acb489676f6933e83f121cb0974d1f055b283dca5b7bf7c99cc647c7942abc3` |
| `special_tokens_map.json` | 4086 | `d385b32b139031cd70ae6d5010b6ad47803e4e5e672418a8e2a10353eddb09bf` |
| `generation_config.json` | 250 | `66f1c7bee7c16a0ec29b660a9c178693aa3aebc527b5b49491eae5485f947bf4` |
| `chat_template.jinja` | 1921 | `54a355aeca36937a3152140f93316847497717c68bdcbd534ec0db154812746c` |
| `alignment_tokenizer/tokenizer.json` | 1639617 | `f8cc0473d6eddf38289a2084c3a12bbf211911ff95819fe5f3ee43c113bb1587` |
| `alignment_tokenizer/tokenizer_config.json` | 269 | `0c661b8af99274bf302673793b8e85ae90050d330a8be42cf121f61c64c75f68` |

#### cohere-transcribe-2 — total 4,298,293,756 bytes

| path | bytes | sha256 |
|---|---|---|
| `model.safetensors` | 4294823566 | `fa297096a0ca09110b7d21c89a8987ed5e8bfbd377809221dd45f0da11319e30` |
| `config.json` | 1938 | `ef82fbeab78cb16d616784ca68a0b718c1fefde75bb22de1703fb7a9fa006a68` |
| `processor_config.json` | 1187 | (same as Nano) |
| `tokenizer.json` | 1816684 | (same as Nano) |
| `tokenizer_config.json` | 4238 | (same as Nano) |
| `special_tokens_map.json` | 4086 | (same as Nano) |
| `generation_config.json` | 250 | (same as Nano) |
| `chat_template.jinja` | 1921 | (same as Nano) |
| `alignment_tokenizer/tokenizer.json` | 1639617 | (same as Nano) |
| `alignment_tokenizer/tokenizer_config.json` | 269 | (same as Nano) |

Both Cohere models are a **single** `model.safetensors` (no
`model.safetensors.index.json` sharding), plus an `fp8_scales.safetensors`
for a separate FP8 GPU inference path — the candle port does not need it
(the weights themselves are BF16).

---

## 2. Architecture notes (for t2–t5)

### Whisper (all five)

- Audio: 16 kHz mono; log-mel with `n_fft = 400`, hop 160 (10 ms),
  Hann window; `n_mels = 80` for tiny/base/small/medium, **128 for
  large-v3-turbo**. Normalization (matches candle-transformers' reader):
  `log10(mel)` clamped below at `global_max - 8`, then `x/4 + 1`.
  30 s chunks (480,000 samples, 3000 frames).
- Configs: tiny d_model 384 / 4+4 layers; base 512 / 6+6; small 768 / 12+12;
  medium 1024 / 24+24; turbo (large-v3 encoder) 1280 / 32 encoder + 4 decoder.
  Vocab 51,864 (turbo 51,866). `.en` models force English
  (`forced_decoder_ids` → token 50362) and suppress timestamp tokens in the
  default generation config — word times must come from DTW over
  cross-attention (or timestamp-token decoding), then the aligner sharpens.
- Safetensors: single file, tensor names `model.encoder.*` /
  `model.decoder.*` (`model.encoder.conv1.weight` shape `[d_model, n_mels, 3]`,
  `model.decoder.embed_tokens.weight` `[vocab, d_model]`, tied output
  projection, no `proj_out` tensor). Dtype **F32** for the four `.en` models,
  **F16 for large-v3-turbo** — t2 must convert F16 weights to the compute
  dtype on load (candle-transformers' `Whisper::load` expects an F32
  VarBuilder; handle this in the loader).
- Tokenizer: `tokenizer.json` (fast tokenizer) is identical across the four
  `.en` models; turbo has its own. `vocab.json`/`merges.txt` are the slow-
  tokenizer equivalents and are not needed if `tokenizer.json` is downloaded.

### wav2vec2-base-960h (word-timing helper)

- Raw waveform in (16 kHz), no mel. Feature extractor: 7 conv layers
  (strides 5,2,2,2,2,2,2 → 320× total, i.e. 20 ms frames), group norm after
  the first layer, GELU. Then feature projection 512→768, 12 transformer
  layers (768 hidden, 12 heads, 3072 FFN, conv positional embeddings),
  CTC head `lm_head` [32, 768].
- Input normalization: zero-mean/unit-variance over the whole utterance
  (`do_normalize: true`).
- Vocab (32): `<pad>`=0 (CTC blank), letters A–Z, `'`, `<unk>`, `|` (word
  delimiter). Forced alignment = log-space CTC Viterbi over the known
  transcript (uppercase, `|` between words); word onset = first sub-frame of
  its first character. This prototype was implemented in the spike and worked
  (§4).
- Safetensors: 212 tensors, F32, prefixes `wav2vec2.*` and `lm_head.*`.

### Parakeet TDT 0.6B v2

- Audio: 16 kHz; preprocessor `AudioToMelSpectrogramPreprocessor`:
  `n_fft = 512`, window 25 ms (400 samples), stride 10 ms (160), Hann,
  **128 mel bins**, log magnitude, per-feature normalization, optional
  dither 1e-5.
- Encoder: FastConformer, 24 layers, d_model 1024, 8 heads, FFN expansion 4×,
  depthwise conv kernel 9 (batch-norm flavour), relative positional
  embeddings. Subsampling `dw_striding`, factor **8** (two stride-2 conv
  stages over 256 channels; 3×3 kernels with padding in the conversion's
  tensor layout) → 80 ms encoder frames.
- Decoder: 2-layer LSTM prediction network (hidden 640, embedding 1025×640
  including blank), joint net hidden 640. **TDT durations {0, 1, 2, 3, 4}**
  (5 extra outputs; `num_extra_outputs = 5`), greedy decoding with
  `max_symbols = 10` per step. Word time = token emission frame × 80 ms;
  SentencePiece `▁` marks word starts for grouping subwords into words.
- Tokenizer: SentencePiece BPE, vocab **1024** (+ blank = 1025 decoder
  outputs). Files: `tokenizer.model` (SentencePiece), `tokenizer.vocab`,
  `vocab.txt` (the 1024-piece list).
- Weight sources (decision for t4): NVIDIA's `.nemo` is a tar containing a
  PyTorch pickle checkpoint (`model_weights.ckpt`, zip+pickle; PyTorch LSTM
  names like `decoder.prediction.dec_rnn.lstm.weight_ih_l0`). Reading it
  would mean using `candle-core::pickle` on a 2.5 GB hostile-input surface.
  The **mlx-community safetensors conversion** (same CC-BY-4.0 licence,
  `base_model` pointing at NVIDIA, tensors renamed to the MLX layout —
  e.g. `decoder.prediction.dec_rnn.lstm.0.Wx` / `.Wh` fused-bias LSTM,
  `encoder.pre_encode.*`, `encoder.layers.*.conv.batch_norm.*`,
  `joint.enc.*` / `joint.pred.*` / `joint.joint_net.2.*`; 697 tensors, F32)
  loads with the safe safetensors reader on every platform. **Recommend
  downloading the conversion safetensors in t4** and mapping the MLX tensor
  names (documented in the conversion's config, which is the NeMo config
  verbatim). The `.nemo` file hashes above prove byte-level provenance; the
  conversion's `tokenizer.*` files are the same files that ship inside the
  `.nemo`.

### Cohere Transcribe 2 (Nano 450M and Full 2B)

- Audio: 16 kHz; feature extractor `n_fft = 512`, `win_length = 400`
  (25 ms), hop 160 (10 ms), **128 mel bins**, pre-emphasis 0.97, dither 1e-5.
  The mel filterbank/window ship **inside** the weights
  (`preprocessor.featurizer.fb` [1, 128, 257] BF16, `...window` [400] BF16) —
  t5 can read them from the safetensors instead of generating its own.
  Audio longer than 35 s is split at quiet points (5 s overlap chunking in
  the reference processor).
- Encoder: FastConformer-style, subsampling factor **8** (conv stride 2×2,
  256 channels, kernel 3) → 80 ms frames. Nano: hidden 768, 24 layers,
  8 heads, intermediate 2304. Full: hidden 1280, 48 layers, intermediate 3840.
  RoPE attention, SiLU, depthwise conv kernel 9, qk-norm.
- Decoder: autoregressive transformer, tied embeddings. Nano: hidden 1024,
  4 layers, 4 KV heads × 128; Full: 8 layers. Vocab 16,384. Prompt template:
  `▁<|startofcontext|><|startoftranscript|><|pnc|><|verbatim|clean|><|lang|>`
  with `decoder_start_token_id = 13764`, BOS 4, EOS 3, PAD 2. Greedy decode
  by default; word timestamps require greedy/sampled single-sequence decode.
- **Native word timestamps:** an alignment head over encoder states
  (`aux_ctc.*` in the weights: a CTC `heads` subtree at
  `word_timestamp_layer = 8` plus a dilated-conv `boundary_head` at layer
  18 (Nano) / 24 (Full), hidden 256). `align_word_timestamps` aligns the
  decoded transcript to these logits at **10 ms resolution** from the same
  encoder pass (the 80 ms CTC-only variant is the vLLM-served fallback).
  The same head forced-aligns a supplied script. Words that cannot be
  aligned land in `unaligned_words` with a reason — good behaviour to mirror.
  The alignment tokenizer (`alignment_tokenizer/`, 14,965-piece vocab) is a
  second tokenizer needed for this path; it is in the runtime file list.
- Safetensors: single file per model, BF16 weights (plus a few I64
  batch-norm counters to skip), tensor prefixes `encoder.*` (Nano 829),
  `transf_decoder._decoder.*` (75; note the odd `_decoder` infix and
  `encoder_bridge.weight` [1024, 768] layout projection),
  `aux_ctc.boundary_head.*` / `aux_ctc.heads.*` (33), `preprocessor.*` (2).
  Header metadata: `residual_stream_scale = 64`. `fp8_scales.safetensors`
  belongs to a third-party FP8 GPU path and is **not** needed.
- Loading under `unsafe_code = "forbid"`: single-file safetensors can be read
  per-tensor with `std::fs::File` seek+read against the header offsets
  (no mmap needed); the 4.3 GB Full file must not be read whole into one
  buffer first.

---

## 3. Candle & Metal verdict

- `candle-core 0.11.1` and `candle-nn 0.11.1` are already in `Cargo.lock`
  (used by `coursecraft-kokoro`). **`candle-transformers 0.11.1` is not in
  `Cargo.lock`** (checked during the spike; the `.crate` was downloaded to
  the spike folder for inspection only). Its module list was verified from
  the crate tarball: it ships a Whisper implementation
  (`src/models/whisper/{mod,model,quantized_model,audio}.rs`, F32, KV cache,
  log-mel identical to §2) plus many vision/LLM models — but **no wav2vec2,
  no Parakeet, no Cohere module** (grep of the full file list). So:
  `candle-core` + `candle-nn` alone suffices for everything (the plan already
  assumes hand-written wav2vec2/Parakeet/Cohere modules in
  `coursecraft-transcribe`), and Whisper can either (a) depend on
  `candle-transformers` 0.11.1 (pure Rust; deps: candle, candle-nn, serde,
  fancy-regex, etc.; it forwards a `metal` feature), or (b) be vendored like
  Kokoro. Option (a) is recommended for t2 to save the porting risk, with the
  F16-turbo dtype conversion handled in our loader. Decision needed in t1b;
  neither option adds a C/C++ dependency.
- **Metal (macOS):** a scratch candle binary (outside the repo) was built
  both ways from the offline crate cache. The `metal` feature
  (`candle-core/metal` → `candle-metal-kernels 0.11.1`, `objc2-metal`,
  `objc2-foundation`) **builds cleanly with zero C/C++ crates** and, on this
  M5 Mac, ran a 2048×2048 matmul+GELU+exp chain in **0.176 s vs 3.58 s on CPU
  (~20×)**, F16 matmul 0.063 s vs 1.39 s, with the checksum agreeing to
  float rounding (3786.941 vs 3786.944). Whisper/wav2vec2/Parakeet/Cohere
  encoders are matmul/conv-dominated, so Metal should help the same way;
  small autoregressive decoder steps benefit less and must still fall back
  to `Device::Cpu` on error. **Recommendation:** pre-add the macOS-only
  `metal` feature to `Cargo.lock` in t1b (it pulls `candle-metal-kernels`
  0.11.1 + `objc2-metal` 0.3.2, both already present in the local cargo
  cache; `objc2-metal` is already in the lock via other crates). It is
  **not** being added by this spike.

---

## 4. Benchmarks

### Samples (clean-room, generated in the spike folder, not committed)

Three scripts were written for this spike and spoken with the stock macOS
voice (Samantha) at different rates:

- **A** (3.7 s spoken naturally; 8.1 s spliced): "Welcome to CourseCraft.
  Let's sync this slide to your narration."
- **B** (16.0 s naturally, numbers/abbreviations/pauses; 36.4 s spliced):
  "In this lesson, we will inspect a course file. The file contains twelve
  slides, three videos, and one quiz with five questions. Mr. Lee from the
  U.K. office sent the summary at noon. Pay attention to slide nine, because
  it repeats the key idea from the introduction."
- **C** (9.5 s naturally, faster/expressive; 21.5 s spliced): "Great question!
  Notice how the picture changes the moment the narrator raises her voice.
  That tiny emphasis tells learners exactly where to look, and it makes the
  whole example feel alive and memorable."

**Ground-truth method:** each word was synthesized separately, silence-trimmed,
and spliced back with known pauses (70 ms between words, 200 ms after commas,
350 ms after sentence ends), so every word's true onset is known by
construction to the sample. This gives an independent reference for all
models including the aligner — at the cost of slightly unnatural joins, which
likely makes absolute Whisper DTW errors *pessimistic* versus natural speech.
Treat cross-model ordering and the aligner's improvement factor as the
transferable results, not the last millisecond. Absolute errors on natural
narration should be re-measured in t2/t3 acceptance tests.

### Harnesses (proxies — read this before quoting RTF)

The spike measured with Python harnesses on this M5 Mac, **not** with candle
(t2+ will re-measure): Whisper via faster-whisper (CTranslate2, CPU float32,
beam 5, DTW word timestamps); Parakeet and Cohere Nano via mlx-audio on the
GPU (MLX); aligner via PyTorch MPS with a hand-written CTC Viterbi prototype.
RTF therefore compares *models*, not the future Rust code. Peak RSS is the
process maximum (includes runtime overhead). Timings exclude model load
(one warmup run first).

### Results (median / P95 absolute word-onset error, ms)

| Model (harness) | A RTF | B RTF | C RTF | Peak RSS | A med/P95 | B med/P95 | C med/P95 |
|---|---|---|---|---|---|---|---|
| whisper tiny.en (faster-whisper CPU) | 0.034 | 0.023 | 0.023 | 467 MB | 133 / 351 | 146 / 362 | 151 / 299 |
| whisper base.en (faster-whisper CPU) | 0.077 | 0.040 | 0.041 | 702 MB | 110 / 132 | 499 / 721 | 438 / 551 |
| whisper small.en (faster-whisper CPU) | 0.188 | 0.113 | 0.132 | 1620 MB | 346 / 393 | 363 / 642 | 311 / 455 |
| whisper + aligner (tiny) | — | — | — | 621 MB* | 34 / 68 | 44 / 151 | 27 / 105 |
| aligner, exact script | 0.034 | 0.031 | 0.025 | 621 MB* | 34 / 85 | 41 / 151 | 27 / 105 |
| Parakeet TDT 0.6B v2 (MLX) | 0.010 | 0.013 | 0.013 | 2590 MB | 34 / 76 | 56 / 191 | 73 / 154 |
| Cohere Transcribe 2 Nano (MLX) | 0.010 | 0.035 | 0.007 | 1145 MB | 12 / 21 | 13 / 26 | 15 / 24 |
| Cohere Transcribe 2 Full (MLX) | 0.032 | 0.029 | 0.027 | 4470 MB | 16 / 23 | 19 / 27 | 18 / 25 |

\* Aligner RSS is the PyTorch process; the sharpened rows use the same run.

Notes:

- **Whisper raw word times are rough**, as the plan assumes: median errors
  110–500 ms. (base/small look worse than tiny on B/C here — an artifact of
  DTW on spliced audio; do not over-index on that ordering.)
- **The aligner fixes Whisper**: sharpening cuts median error ~10×
  (e.g. base.en on B: 499 ms → 44 ms), and aligning an exact script gives
  27–41 ms median. Aligner RTF ≈ 0.03 (MPS). This validates the plan's
  "auto-download the helper with Whisper" rule.
- **Parakeet native TDT times are solid** (median 34–73 ms, P95 ≤ 191 ms)
  and it is very fast on GPU, but the download is 2.47 GB and RSS 2.6 GB.
  It also split "CourseCraft" into "Course Craft" (SentencePiece word
  grouping is literal — t4 inherits this).
- **Cohere Nano is the most accurate native timer** (median 12–15 ms,
  P95 ≤ 26 ms), smallest download of the non-Whisper models (916 MB),
  RSS ~1.1 GB, zero unaligned words on all samples. Its 10 ms alignment
  head earns its keep.
- **Cohere Full** (4.29 GB, downloaded unauthenticated and hash-verified)
  is as accurate as Nano on these samples (median 16–19 ms, P95 ≤ 27 ms)
  at ~4.5 GB peak RSS in the MLX harness — 4× Nano's footprint. The
  download dialog should recommend ≥8 GB RAM for it, and the per-tensor
  file reader (§2) is essential so the 4.3 GB file is never buffered whole.
- Text accuracy on the samples was high for every model (all scripts
  recovered except tiny.en's "sing/sink" substitutions and Parakeet's
  "Course Craft" split), so onset error, not WER, is the differentiator
  for this feature.

---

## 5. Recommended order for t2–t5, and blockers

**Recommended order: t2 Whisper → t3 aligner → t5 Cohere (Nano first, then
Full) → t4 Parakeet.** (Swap of the plan's t4/t5 order; modules are disjoint
so this costs nothing.)

1. **t2 Whisper** — candle-transformers already ships it; lowest risk.
   Handle F16 turbo weights and 128-mel config.
2. **t3 aligner** — smallest module, ~10× word-time improvement, unblocks
   the script-given path. The spike's Viterbi prototype validates the
   algorithm choices (20 ms frames, `|` word delimiter).
3. **t5 Cohere** — best native timing accuracy, one safetensors file,
   Nano (916 MB) is a friendly default download. Complexity is in the
   aux alignment heads; the encoder/decoder pattern now has precedent
   after t2/t3.
4. **t4 Parakeet last** — biggest download (2.47 GB), MLX-name mapping to
   write carefully, TDT greedy loop is new code, and its accuracy sits
   between Whisper+aligner and Cohere Nano. Still worth shipping (fast,
   punctuation-aware), but nothing depends on it.

**Blockers:** none. Every model is public (gated=false, unauthenticated
HTTP 200), licence-clean for redistribution of *results* with the credits
in §1, and available as a single safetensors file. Flags for later steps:

- Whisper `.en` card licence tag (apache-2.0) disagrees with upstream MIT —
  owner decision in t6a (dialog text / ATTRIBUTION.md).
- Parakeet: use the mlx-community safetensors conversion (CC-BY-4.0,
  attributed), not the `.nemo` pickle. Tensor-name mapping is the main t4
  work item.
- Cohere Full (4.3 GB) needs the per-tensor file reader (§2) and a RAM
  warning (benchmarked here: ~4.5 GB RSS in the MLX harness).
- Metal: pre-add to `Cargo.lock` in t1b (macOS-only feature); verified to
  build clean and run ~20× the CPU matmul chain here.
- Whisper large-v3-turbo and medium.en were not benchmarked (plan only
  required tiny/base/small); their runtime files are pinned above.
