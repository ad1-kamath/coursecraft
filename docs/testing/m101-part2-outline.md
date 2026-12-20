# M101 part 2: Word-timed narration (owner, 2026-12-19)

English first. Desktop only (Windows, macOS, Linux); the web editor and both players are unchanged, because word times only set normal start times, cues and captions.

## Models the author can download (never bundled)
Every model is an optional download from its official Hugging Face page, with files pinned by SHA-256 (as `kokoro_download.rs` does). The download dialog shows the size, the licence, a link to the model page, and a one-line note on speed and accuracy. Sizes are estimates; step t0 measures the real ones.

| Family | Models | Licence | Word times | Download (est.) |
|---|---|---|---|---|
| Whisper (OpenAI) | tiny.en, base.en, small.en, medium.en, large-v3-turbo | MIT | approximate; sharpened by the aligner | ~75 MB to ~1.6 GB |
| Parakeet TDT 0.6B v2 (NVIDIA) | English | CC-BY-4.0 (credit shown in the app and ATTRIBUTION.md) | from the model | ~1.2 GB |
| Cohere Transcribe 2 | Nano (450M) and full (2B) | Apache 2.0 | from the model | ~0.9 GB and ~4 GB |
| Word-timing helper: wav2vec2-base-960h (Meta) | aligner only | Apache 2.0 | letter-level against known text | ~190–360 MB |

**Aligner rule:**
- **Whisper:** the helper is downloaded with the first Whisper model, and the dialog shows the combined size. Whisper's own word times are rough.
- **Parakeet and Cohere:** they time words themselves, so the helper is optional. The dialog offers it for "Sync to narration" with a script.
- **Script given:** whenever the author gives the script (the text on the slide, or the notes), the helper aligns that exact text, which is the most accurate path.

Runs on candle (pure Rust, like Kokoro) on all three systems. Metal is used on Mac where it helps; Windows and Linux use the CPU. Long audio is processed in chunks, on a background thread with progress and Cancel. Hostile audio (silence, noise, hours long, damaged files) must never crash or hang.

## Steps (Helium high builds; Neon plans and reviews; full gate every 5 steps)
- **t0. Test before building:** verify each model's exact files, sizes, licences and architecture, and what candle already has. Measure Whisper word-time accuracy with and without the aligner on 3 sample narrations, and Parakeet and Cohere if they can be run. This decides the order of t2–t5.
- **t1. Transcriber backend:** a new desktop-only crate `coursecraft-transcribe`, registered in xtask layers, not built for wasm.
  - One interface: samples in, words out (`text`, `start_ms`, `end_ms`, `confidence`).
  - Decode and resample to 16 kHz mono, and process in chunks.
  - A model registry and a download manager generalised from Kokoro's.
  - The transcript is stored as a sidecar file next to the media file (like `.vtt`), not inside `course.json`. Commands, plus a CLI `transcribe` command.
- **t2. Whisper on candle:** all five models, with word times.
- **t3. Word-timing helper:** wav2vec2 CTC forced alignment. It sharpens Whisper's word times and aligns a given script.
- **t4. Parakeet TDT 0.6B v2:** port to candle. Can split into t4a/t4b.
- **t5. Cohere Transcribe 2 and Nano:** port to candle. Can split.
- **t6. Model manager and Transcribe button:**
  - **Settings › Transcription:** list the models, download or remove each, and pick a default.
  - **Transcribe:** on a clip's right-click menu and in the media inspector, with progress and Cancel.
- **t7. Word strip on the Timeline:** shown on transcribed clips' rows.
  - **Zoom:** single words at their times when zoomed in, whole sentences in the middle, and the first 2–3 words of each sentence when zoomed out.
  - **Click and snap:** clicking a word seeks there, and object starts, bullet starts and cues snap to word starts.
- **t8. Right-click a word:** **Start "<object>" here**, **End here**, **Start this bullet here** and **Add cue here**. The selection is kept, and each action is one undo step.
- **t9. Sync to narration:** match the selected text boxes and bullets to the transcript, even when the wording differs a little. Show the proposed times and accept them in one undo step; anything not matched is flagged. **Captions from transcript** fill the captions editor.
- **t10. Kokoro narration** keeps its own word times when generating, with no transcription needed.

Rules: no existing shortcut changes. Every edit is a command and one undo step. Every string goes through `tl!`. `docs/ui/` and feature-parity are updated, and `docs/spec` too for the sidecar format and commands. Clean-room: our own names and look.
