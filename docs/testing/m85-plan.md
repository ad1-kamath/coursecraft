# M85 plan: the media half of M40 (audio and video editor, compression, captions, video in a new window, webcam)

Handed to the Neon chain on 2026-12-08 (owner asleep, approved). Branch `m85` (this worktree)
starts at `main` after release 0.9.1. Nothing is pushed: Opus reviews, merges and releases.

Read first: `AGENTS.md`, `docs/architecture.md`, `docs/roadmap.md` (M40 "Still open"),
`docs/ui/contextual-tabs.md` (Video Tools and Audio Tools rows: Video Editor, Audio Editor,
Compression, Closed Captions), `docs/ui/ribbon.md` (Insert › Video › Record Webcam),
`docs/ui/feature-parity.md` rows "Audio / video editor", "Compression setting", "Record webcam".

What already exists (reuse it, do not rebuild it):
- `crates/video`: MP4/MOV/WebM decoding to RGBA frames and PCM, `mp4::Mp4Writer` (H.264 + AAC),
  `transcode::transcode` (native builds).
- `crates/codecs`: output quality settings and presets (`settings.rs`), audio decode and
  re-encode, package size estimates (`estimate.rs`); wasm-safe.
- `crates/playback`: audio/video playback for player and editor (cpal/rodio native, web audio on
  wasm). `crates/ui-egui/src/record_narration.rs`: microphone recording (cpal) — the pattern for
  webcam audio. `media_store.rs` / `media_library.rs`: course media assets.
- Media objects have `trim: Option<Trim>` and a volume in `crates/course/src/model/objects.rs`.
- Zoom Picture (M83) has a learner overlay with focus handling: the pattern for step 5.

Rules (every step): no unwrap/expect/panic/unreachable/todo in non-test code; input numbers and
media bytes are hostile (cap durations, sizes, sample counts; a file that fails to decode is left
as it is with a clear message, never a crash); everything is a command in `coursecraft-engine`
with an id (UIs only dispatch); play-time behaviour only in `coursecraft-logic` and its spec in
`docs/spec/triggers.md` in the same commit; every UI string via `tl!`; own names and own look
(clean-room, see `docs/contributing.md`; Record Screen stays not planned, patent watch list);
wasm must keep building for L0–L5 (native-only features are drawn disabled on the web editor with
a reason); every wired control updates `docs/ui/contextual-tabs.md` or `ribbon.md` and its
`feature-parity.md` row (not the Summary counts); registry golden lock in
`crates/engine/src/tests.rs` recomputed when commands change (`cargo test -p coursecraft-engine
registry_golden`, copy the "left" values); each `mod …tests;` line keeps its own `#[cfg(test)]`;
CHANGELOG line under `## Unreleased` in the existing style; `docs/cli.md` for new commands;
`cargo xtask ci` passes before each commit.

## Step 1: media edit engine (no UI)
- An edit list type in `coursecraft-course` (e.g. `MediaEdit` ops: keep range / cut range,
  insert silence (audio), fade in, fade out, volume gain, and for video crop rectangle), with
  serde, validation (ranges inside the media duration, capped counts and lengths) and docs in
  `docs/spec/course-model.md`.
- Pure functions that apply an edit list: audio in `crates/codecs` (PCM in, encoded audio out,
  wasm-safe), video in `crates/video` (native: decode → apply → `Mp4Writer`/`transcode`).
- Edits are **applied** to produce a new media asset (like a real editor's Save), not replayed at
  run time, so the runtime does not change. Engine command (e.g. `media.apply_edits {object,
  edits}`) swaps the object's asset to the new one and keeps the original asset so undo restores
  it exactly; the old asset stays in the media library until nothing uses it. Find how the engine
  adds assets today (Record Mic, Text-to-Speech) and follow that path.
- Tests: each op on synthetic PCM / a tiny generated video, hostile ranges, undo/redo round trip,
  a file that cannot decode gives an error and changes nothing.

## Step 2: Audio Editor window
- Audio Tools › Audio Editor opens a window: waveform of the clip with time ruler, click-drag
  selection, play / play selection / stop with a playhead, zoom in/out.
- Actions: Delete selection, Keep only selection (trim), Insert silence (seconds), Fade in, Fade
  out, Volume (selection or whole clip), Undo/Redo inside the window, then Save (one engine command
  = one undo step in the course) or Cancel.
- Works on the web editor too if the audio path is wasm-safe; otherwise drawn disabled there with
  its reason.
- Tests: window state logic (selection math, op list built from clicks) without a GPU; one undo
  step per Save.

## Step 3: Video Editor window (native)
- Video Tools › Video Editor opens a window: preview frame, a strip of thumbnails with a playhead,
  selection like the audio editor.
- Actions: Trim to selection, Delete selection, Crop (drag a rectangle or pick an aspect: free,
  16:9, 4:3, 1:1), Volume, Fade in/out of audio, Save / Cancel. Show progress while the video is
  re-encoded; the editor stays responsive (background thread, cancel button).
- Web editor: drawn disabled with reason "Video editing needs the desktop app".
- Tests: crop and range math, op list, a tiny generated video through the whole path.

## Step 4: Compression and captions
- Compression (Video Tools and Audio Tools): per-object choice Course setting (default) /
  Original / High / Standard / Light, stored on the media object, honoured by publish over the
  course's Output quality (Course settings › General › Output quality); the package size estimate
  includes it. Model field documented in `course-model.md`.
- Closed Captions: Add Captions (opens a simple caption editor: list of cues with start, end and
  text, add/remove/edit, play to check), Export Captions (WebVTT or SRT file), Delete Captions.
  Import already exists. Engine commands through `object.set_captions`.
- Tests: publish picks the object's setting over the course's; captions round trip (edit → export
  → import gives the same cues); delete is one undo step.

## Step 5: Video in a new window
- Video option "Show in new window" (Video Tools › Options, Format inspector): in the player the
  video shows as a poster with a play button; activating it opens the video in a large overlay
  window over the slide (like Zoom Picture's overlay): close button, Escape, click outside; focus
  moves in and back; screen readers hear a dialog named by the video's alt text; slide media
  pauses while it is open and resumes after. The published course behaves the same.
- Runtime behaviour in `coursecraft-logic` with its spec in `docs/spec/triggers.md`; renderer and
  player draw it; editor preview too.
- Tests: open/close state machine, focus return, pause/resume of slide media.

## Step 6: Record Webcam (native)
- Insert › Video › Record Webcam…: pick camera and microphone, live preview, countdown, record /
  stop, review (play back), then Insert (adds a video object with the new asset) or Retake.
  Encode to H.264 + AAC MP4 with `Mp4Writer`; audio through cpal like `record_narration.rs`.
- Camera access: use a maintained permissively licensed Rust crate (check licence: MIT/Apache-2.0
  only, add it to `ATTRIBUTION.md` if it needs credit) behind a native-only cfg; on macOS add the
  camera and microphone usage descriptions to the app bundle's Info.plist settings used by the
  release build (find where the microphone one already is). If no camera is found or access is
  denied, show a clear message and do nothing else. Web editor: drawn disabled with reason.
- Recording length capped (e.g. 30 minutes) and frame size capped (e.g. 1920×1080).
- Tests: everything that does not need a real camera (state machine, encoder fed synthetic
  frames, caps, "no camera" path).

Docs for all steps: `course-model.md`, `triggers.md` (step 5), `contextual-tabs.md`, `ribbon.md`,
`feature-parity.md` rows, `docs/cli.md`, `docs/roadmap.md` M40 "Still open" list updated.
