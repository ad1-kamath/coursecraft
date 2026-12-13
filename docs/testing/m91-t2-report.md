# Milestone 91 — T2 Audio Options & Media Settings Panel Report

## Summary (s4–s6)

- **Model & validation (`coursecraft-course`, `coursecraft-engine`):** Added `fade_in_ms` and `fade_out_ms` (default `0`, omitted at default) to `Audio` and `Video`, plus `loop` (default `false`, omitted at default) to `Audio`, with clamping/validation in `coursecraft-course` and command support in `object.set_media`.
- **Runtime & playback (`coursecraft-logic`, `coursecraft-playback`, `apps/coursecraft-player`, `coursecraft-render`):** Implemented linear fade-in/fade-out gain ramping over the kept clip duration (composing with mute and player volume) and audio loop restarts at trim start without emitting `media_ends` while looping, shared across desktop player, web player, and editor preview (`MediaDriver`).
- **Editor UI (`coursecraft-ui-egui`):**
  - Registered `Panel::Media` (`Family::Settings`) with sections `Picture`, `Video`, and `Audio` in `dock.rs` and `panels.rs`.
  - Added reusable `show_media_fade_rows`, `show_audio_loop_row`, and `show_picture_numeric_crop_rows` in `properties/media.rs`, and reused fade/loop rows in both `Format` inspector (`properties/mod.rs`) and `media_panel.rs`.
  - Wired `Picture Tools › Adjust ↘`, `Video Tools › Options ↘`, and `Audio Tools › Options ↘` in `ribbon/spec.rs` to open `Panel::Media` at the matching section.

## Controls intentionally kept disabled in Media panel

- **Picture › Compression:** disabled with explanation that per-picture compression is not supported yet (`Course settings › Output quality` controls export quality).
- **Video › Player controls:** disabled with explanation that a per-video control bar toggle is not in the course model yet.

## Tests added

- `m91_t2_media_panel_audio_fades_loop_and_preview_agreement`: verifies `Panel::Media` at `Section::MediaAudio` edits fade-in, fade-out, and loop via `object.set_media`, and that editor preview (`MediaDriver` + `Player`) applies the fade gain and loop behaviour.
- `m91_t3_media_panel_picture_numeric_crop_and_video_fades`: verifies Picture numeric crop dispatches `object.set_crop` and Video fades dispatch `object.set_media`.
- `m91_t3_media_panel_reachable_on_laptop_sizes`: verifies `Panel::Media` renders all key section controls inside `dock.rect(Panel::Media)` and their clip rect at `(1280, 720)`, `(1366, 768)`, and `(1536, 864)`.

## Patent watch list check

Checked `docs/contributing.md` patent watch list (SCORM undefined LMS data elements, Assima screen recording/simulation, Via LA / Access Advance video codec pools). T2 audio fades/loop and the Media settings panel do not touch any listed area; no conflict.
