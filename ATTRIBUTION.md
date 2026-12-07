# Attribution

Third-party assets shipped with CourseCraft. Every asset added must get a row here (path, title, author, source, license).

| Path | Title | Author | Source | License |
|---|---|---|---|---|
| `crates/render/fonts/Inter-*.ttf` | Inter, subset | The Inter Project Authors | https://github.com/rsms/inter | SIL Open Font License 1.1, in `crates/render/fonts/OFL.txt` |
| `crates/render/fonts/Phosphor*.ttf` | Phosphor Icons, subset | Phosphor Icons | https://github.com/phosphor-icons/homepage | MIT, in `crates/render/fonts/LICENSE-Phosphor.txt` |
| `crates/media/fonts/SymbolsFallback.ttf` | CourseCraft Symbols, a 39-glyph subset of DejaVu Sans (renamed, as its licence requires) | Bitstream, Inc., Tavmjong Bah and the DejaVu contributors | https://dejavu-fonts.github.io | Bitstream Vera licence, in `crates/media/fonts/LICENSE-DejaVu.txt` |
| `crates/spell/dictionaries/en_US.*` | English (US) Hunspell dictionary, version 2020.12.07 | Kevin Atkinson and the SCOWL contributors | https://github.com/wooorm/dictionaries (from http://wordlist.sourceforge.net) | SCOWL licence (MIT/BSD-style), in `crates/spell/dictionaries/LICENSE-en_US.txt` |
| `crates/icons/data/material.tsv` | Material Design icons (2,171 icons, filled, outlined, round and sharp styles), converted to SVG path data by `cargo xtask icons` | Google LLC | https://github.com/google/material-design-icons | Apache License 2.0, in `crates/icons/LICENSE`; changes listed in `crates/icons/NOTICE` |

The images, sound and video under `examples/showcase/media/` were made for this project and carry the project's license. So do the pictures under `examples/safety-basics/media/` and `examples/feature-tour/media/` (made with Gemini through the Antigravity CLI for this project) and `examples/feature-tour/media/intro.mp4` (cut from those pictures with ffmpeg).

## ArtCraft Crafting Apps libraries and forks

CourseCraft reuses open-source libraries, forks and widget code from the ArtCraft Crafting Apps family (`storytold`):

| Component | Author | Source | License |
|---|---|---|---|
| `craft-ui`, `craft-i18n`, `craft-update`, `craft-metafile`, `craft-opc`, `craft-xml`, `craft-drawingml`, `craft-media`, `craft-video`, `craft-audio` | ArtCraft Team and the `craft-libs` contributors | https://github.com/storytold/craft-libs | MIT OR Apache-2.0 |
| Craft `egui` fork (`egui`, `eframe`, `epaint`, `emath`, `ecolor`, `egui-winit`, `egui-wgpu`, `epaint_default_fonts`) | Emil Ernerfeldt and the ArtCraft / `egui` contributors | https://github.com/storytold/egui | MIT OR Apache-2.0 |
| Craft `winit` fork (`winit`) | The `winit` contributors and the ArtCraft contributors | https://github.com/storytold/winit | Apache-2.0 |
| Ribbon widget patterns (`crates/ui-egui/src/ribbon/widgets.rs`) | ArtCraft Team (DeckCraft, commit `7fbdc085`) | https://github.com/storytold/deckcraft | MIT OR Apache-2.0 |
| Video decoder wrappers and Y'CbCr conversion (`crates/video/src/decode.rs`, `crates/video/src/yuv.rs`), adapted from `deckcraft-media` | ArtCraft Team (DeckCraft) | https://github.com/storytold/deckcraft | MIT OR Apache-2.0 |

## Kokoro offline voice (desktop only)

| Component | Author | Source | License |
|---|---|---|---|
| Kokoro network code, vendored in `crates/kokoro/src/vendor/` from `voice-kokoro` 0.1.0 (Metal removed, one `unwrap` made an error, `crate::` paths changed) | Kyle Kelley | https://github.com/rgbkrk/voice | MIT, in `crates/kokoro/LICENSE-voice-kokoro` |
| `loqui-g2p` 0.4 (English grapheme-to-phoneme; embeds the misaki lexicons and G2P models below). Compiled into the app, about 19 MB | Awakened Labs Inc. | https://github.com/Awakened-Labs/loqui | MIT; notice text in `crates/kokoro/NOTICE-loqui-g2p` |
| misaki lexicons and English G2P logic, embedded in `loqui-g2p` | hexgrad | https://github.com/hexgrad/misaki | Apache License 2.0 |
| English G2P (BART) models, embedded in `loqui-g2p`, trained on the misaki lexicons | PeterReid | https://huggingface.co/PeterReid/graphemes_to_phonemes_en_us and `_en_gb` | Apache License 2.0 |
| spaCy English tokenizer rules, embedded in `loqui-g2p` | ExplosionAI GmbH, Matthew Honnibal | https://github.com/explosion/spaCy | MIT |
| `candle-core`, `candle-nn` 0.11 | Hugging Face | https://github.com/huggingface/candle | MIT OR Apache-2.0 |
| `safetensors` 0.8 | Hugging Face | https://github.com/huggingface/safetensors | Apache-2.0 |
| Kokoro-82M model weights, config and the voice packs af_heart, af_bella, af_nicole, am_michael, bf_emma and bm_george. **Not shipped in the app**: downloaded on request from the pinned revision `e02c9eada7ce7416798af36b190a8a2dd2ecd566` of https://huggingface.co/prince-canuma/Kokoro-82M (a candle conversion of the original), after the author clicks Download | hexgrad (Kokoro-82M); conversion by prince-canuma | https://huggingface.co/hexgrad/Kokoro-82M | Apache License 2.0. The model card says the following CC BY audio was part of the dataset used to train Kokoro v1.0: Koniwa `tnc` (CC BY 3.0, https://creativecommons.org/licenses/by/3.0/deed.ja) and SIWIS (CC BY 4.0, https://datashare.ed.ac.uk/handle/10283/2353). The card is credited in the editor |

The `espeak-ng` program (GPL-3.0) is never linked: `loqui-g2p` is used without it.

Other Rust crates are listed in `Cargo.lock`, under their own licenses.
