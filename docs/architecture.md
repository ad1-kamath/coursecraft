# Architecture

CourseCraft follows the conventions of the ArtCraft Crafting Apps (PhotoCraft, VectorCraft, EffectCraft …). The goal is that it can join that family later without a rewrite.

## Principles

1. **Rust only.** The desktop editor will be egui/eframe on wgpu. The player and web editor are the same Rust compiled to WebAssembly. No Tauri, Electron or webview shells. The single exception will be the few lines of JavaScript glue wasm-bindgen generates for the LMS bridge. SCORM's API object lives in JavaScript, so this can't be avoided. This rule covers the product. The public website in `website/` is a separate static site (VitePress); nothing in the product depends on it.
2. **One runtime.** `coursecraft-logic` is the player. The editor preview, the CLI `simulate` command and published LMS packages all run it, so preview equals published.
3. **Everything is a command.** Edits go through `coursecraft-engine` by command id, and the UI, CLI, control channel and MCP all dispatch the same way. Commands are atomic, undoable, and refuse to break a valid course.
4. **Never crash.** Non-test code has no `unwrap`, `expect`, `panic!` or `unsafe`. Hostile files and params produce errors. The runtime turns run-time surprises into `warning` effects and keeps the learner moving.
5. **Clean-room.** We match what established authoring tools can do. The look, code and assets are our own; we never use another product's code, assets or player files.

## Layers

A crate may depend only on lower layers. `cargo xtask layers` enforces this.

| Layer | Crate | Role |
|---|---|---|
| L0 | `coursecraft-scorm` | SCORM manifest + vocabulary. **Standalone**: depends on no workspace crate, so it can be published |
| L1 | `coursecraft-course` | Document model + validation (pure data) |
| L1 | `coursecraft-video` | Video in pure Rust, the same on every platform: MP4/MOV and WebM/MKV demuxing and H.264, HEVC, VP9 and AV1 decoding to RGBA, audio tracks to PCM, and H.264/AAC MP4 writing for the video export. Built on craft-libs (`craft-media`, `craft-video`, `craft-audio`), as DeckCraft is; no OS media framework |
| L2 | `coursecraft-logic`, `coursecraft-media`, `coursecraft-playback`, `coursecraft-open-fonts` | Player runtime; image decoding (capped, safe); audio and video playback backends; open-licence (OFL) stand-in fonts for imports, files behind the `bundled` feature. `coursecraft-media` is **standalone**; `coursecraft-playback` depends only on `coursecraft-video` |
| L3 | `coursecraft-render`, `coursecraft-ai`, `coursecraft-format`, `coursecraft-pptx`, `coursecraft-scorm-import` | Slide compositor & design system (tokens, themes, `render_ui`); OpenAI-compatible AI request/response types (pure, no network); `.ccraft` project zip; PPTX import; SCORM package import |
| L4 | `coursecraft-lms`, `coursecraft-publish` | LMS bridge logic (effects → `cmi`, resume); SCORM packaging |
| L4 | `coursecraft-lti` | LTI 1.3 protocol: OIDC login, `id_token` validation, tool JWKS, client assertion, AGS scores, Deep Linking and class lists (pure, no network) |
| L4 | `coursecraft-export` | MP4, PDF and Word export |
| L5 | `coursecraft-engine` | Session, undo, command registry |
| L6 | `coursecraft-ui-egui`, `coursecraft-control` | Editor UI; control channel (JSON-RPC protocol, TCP server, client) |
| L6 | `coursecraft-kokoro` | **Standalone**, desktop only, never built for wasm: the optional Kokoro-82M offline voice (text cleaning and chunking, `loqui-g2p` phonemes, the vendored `voice-kokoro` network on candle, WAV writer). It loads a model folder it is given; the download and its SHA-256 checks live in the `coursecraft` app, the only place with network access |
| L6 | `coursecraft-transcribe` | Desktop only, never built for wasm: offline speech-to-text on candle (Whisper, the wav2vec2 word-timing helper, Parakeet and Cohere models plug in behind its traits), 16 kHz audio preparation, silence-aware chunking, pure-Rust mel spectrograms, the pinned model registry, and a transport-agnostic resumable SHA-256 downloader. It has no HTTP client; the desktop app supplies one. It depends only on lower layers (`coursecraft-codecs`, `coursecraft-course`) |
| apps | `coursecraft-cli`, `coursecraft-mcp`, `coursecraft-player`, `coursecraft` | Binaries (exempt) |

The editor UI in L6 is specified in `docs/ui/`: a tabbed ribbon drawn from one declarative spec,
every control dispatching an engine command or an editor action, and controls for missing features
kept in the spec but not drawn (`docs/ui/implementation.md`). It is built on `craft-ui` and localized with
`craft-i18n` from the shared Craft libraries (`storytold/craft-libs`, pinned rev); these are
dependencies of L6 and the apps only, never of lower layers (`docs/ui/localization.md`).

Below L6, only `coursecraft-render` may use egui (painting and input only). eframe and winit belong to apps. L0–L5 and the player must build for `wasm32-unknown-unknown` (`cargo xtask wasm`, part of `ci`). The web player logs runtime effects to the browser console only when `?debug=1` is in the page query string.

## Media decoding

`coursecraft-media` decodes every picture behind fixed caps, and the same code runs on desktop and wasm.

- **Raster images** (PNG, JPEG, WebP, GIF) are size- and byte-capped by [`Limits`] before allocation. Only a GIF's first frame is decoded by `decode_image`.
- **SVG** is parsed and rasterised with `resvg` at the size it is drawn, cached per source and size bucket, and re-rasterised once the drawn size changes by more than 25% (debounced while a resize drag runs). The file is capped at 5 MiB, the tree at 20,000 elements, and output pixels at [`Limits`]. `<image>` references may only be `data:` URLs; paths and URLs are never opened, so the parser cannot read a local file or the network. Text inside an SVG is drawn with the bundled Inter faces, whatever family it names: no system font is ever loaded, so an SVG draws the same everywhere. Text is shaped while the file is parsed, so it is counted first: it is drawn only when it is at most 10,000 characters as drawn (each `<use>` counts its target's text again) and nothing can repeat it unseen (no `<tref>`, no text inside a pattern, marker, clip path or mask, no reference the count cannot resolve, at most 256 levels deep); otherwise the SVG loads with its text undrawn. Text inside a nested SVG image (`data:image/svg+xml`) is never drawn. Glyph outlines count toward the element cap.
- **Animated GIF and WebP** are decoded by `decode_animation`: at most 300 frames and 256 MiB of decoded pixels. A zero or sub-10 ms delay becomes 100 ms (as browsers do), and every delay is clamped to 20..=10000 ms. Animations always loop. The player and preview follow their frame timing; the canvas, thumbnails and offscreen renders show frame 0. An animation over the cap shows its first frame and the editor reports a warning.
- **Lottie** files (`.json`, and `.lottie` zips with `animations/*.json`) are parsed by `velato` under fixed caps: 10 MiB file, bounded JSON depth and element count, 4096×4096 composition, 240 fps, 100,000 frames and 5,000 layers. Parsed compositions are cached per `src`; a rejected file draws a placeholder with the reason. Rendering flattens `kurbo` paths into epaint meshes through the same shape triangulator and stroke bands as native shapes, so canvas, preview, player, offscreen and wasm match. Lottie playback position lives in `coursecraft-logic`; `media_ends` reports a non-looping run, and one frame is capped at 120,000 triangles.
- The renderer caches rasterised SVG textures and uploads animation frames lazily; the published web player uses the same renderer, so it behaves identically.

[`Limits`]: ../crates/media/src/lib.rs

## Data flow at play time

```text
renderer ──Input──▶ Player (logic) ──Effect──▶ renderer (draw, media)
                         │                  └─▶ LMS bridge (score, status, suspend_data)
                         └─ PlayerState (serde) ⇄ cmi.suspend_data
```
