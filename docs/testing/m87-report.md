# M87 Report: YouTube embeds and scaled, smooth object states

**Plan:** [`m87-plan.md`](m87-plan.md). **Branch:** `m87`. **Source:** Discord feedback from yudark.

## What was built

### S1 YouTube and other video embeds

- `coursecraft-course` (`model/web_url.rs`): pure helpers `video_host`, `embed_referrer_policy`,
  `youtube_embed_id` and `video_watch_url`. Only the exact hosts `youtube.com`, `www.youtube.com`,
  `youtube-nocookie.com`, `www.youtube-nocookie.com`, `vimeo.com`, `www.vimeo.com` and
  `player.vimeo.com` get `strict-origin-when-cross-origin`; look-alikes (`youtube.com.evil.test`,
  `youtube.com@evil.test`) and everything else keep `no-referrer`.
- `apps/coursecraft-player/src/web_object.rs`: `create_frame` uses the policy. When
  `window.location.protocol` is `file:`, a YouTube or Vimeo web object draws a card in the same box
  instead of the iframe: thumbnail (YouTube only), a note and a "Watch on YouTube" or "Watch on
  Vimeo" link (`target=_blank`, `rel="noopener noreferrer"`).
- Three new player chrome strings (`videoFileNotice`, `watchOnYouTube`, `watchOnVimeo`), so authors
  edit and translate them under Course settings › Text labels.
- Preview in browser (`apps/coursecraft/src/preview_server.rs`) serves on `http://127.0.0.1:<port>`
  and sets no `Referrer-Policy` header, so the referrer is sent there (read from the code, not run
  against YouTube).

### S2 Scale in object states

- `StateDef.scale: Option<f32>` (clamped `0.1..=5` on load, validated, omitted when unset);
  `object.patch_state` takes `scale` (clamped, `null` resets).
- Render: the scale is applied as an animation-style scale on the object and its state extras
  about the centre (`apply_state_scale`), before any entrance, exit or emphasis sample. The two
  compose: `apply_sample_to_items` now multiplies the earlier scale in `AnimLook.scale`, so the
  painter still lays text out at the unscaled size and text follows instead of rewrapping.
  `AnimLook.state_scale` records the state's factor.
- Hit-testing uses the scaled frame. Hover hold (`view.rs`, `hover_held_object`): the hover stays
  while the pointer is inside the larger of the base and state boxes, unless an object drawn above
  takes the pointer; an object drawn below (a background shape) does not.
- Editor: States tab override bar has a "Scale" percent field (10 to 500 %, step 5) and Reset,
  through `object.patch_state`. The thumbnails and the Edit State canvas show it because they use
  `compose_object_items`.

### S3 Smooth state changes

- `Object.state_transition_ms` (`0..=2000`, omitted at 0). Command `object.set_state_transition`.
- `coursecraft_logic::state_tween` (`StateTweens`, `StateLook`, `ease_out_cubic`): pure blend maths
  on a caller-supplied clock. First sighting is instant, a new target blends from the look being
  drawn now, rotation takes the shortest way, a fill blends only between two flat colours,
  `sweep` drops objects not composed in a frame, `is_active` tells the host to keep repainting.
- `SlideView` owns the tweens, feeds them its wall clock (not the slide clock), clears them on a
  slide change, requests repaints while a blend runs, and draws instantly under reduced motion.
  The animation sample is applied after the blend and is not part of the blended look.
- States tab, state edit bar (below Scale): "Transition" (Instant, 0.1 s, 0.2 s, 0.3 s, 0.5 s).

### S4 Docs

`triggers.md` (video embeds, state scale and hover hold, smooth state changes), `course-model.md`,
`cli.md`, `ui/feature-parity.md` (two new Interactivity rows, Web object row; summary recounted
from the rows: Interactivity 17, Editor shell 16 [was already 16 in the rows], total 196 / 30 / 18 /
12), `roadmap.md`, `CHANGELOG.md` (Thanks to yudark).

## Tests added

| Where | Count | Covers |
|---|---|---|
| `coursecraft-course` `tests.rs` | 3 | referrer policy hosts and look-alikes, `video_watch_url` and ids with `start`, chrome string defaults |
| `coursecraft-course` `m29_state_validation_tests.rs` | 1 | scale clamp on load, omitted when unset, validation |
| `coursecraft-engine` `m29_state_commands_tests.rs` | 2 | `patch_state` scale set, clamp, undo, reset, bad type; `set_state_transition` clamp, undo, no-op |
| `coursecraft-logic` `state_tween.rs` | 8 | ease curve, first sighting, factor at 0, mid and end, interrupt without a jump, shortest rotation, fill rules, sweep, clear, hostile clocks |
| `coursecraft-render` `m87_state_scale_tests.rs` | 11 | scale about the centre with extras, composition with an animation sample, clamping, hit box, hover hold over a background and the object above taking the hover, transition clamp, eased scale/opacity/rotation/fill, interrupt, instant at 0 ms and under reduced motion, repaint requested |
| `coursecraft-ui-egui` `m29_states_tab_tests.rs` | 2 | Transition control sets the object; Scale row shows the state's percent |

## Not done or not verified

- The optional `.story` importer mapping of a state size to `scale` was skipped (not a quick, safe
  change).
- The web card and the referrer fix were checked only by `cargo check` and clippy for
  `wasm32-unknown-unknown` plus the pure-helper tests. They were not run in a browser, and the
  real YouTube error 153 was not reproduced or confirmed fixed against youtube.com.
- `cargo clippy -p coursecraft-player --target wasm32-unknown-unknown -- -D warnings` fails inside
  the existing `coursecraft-playback` crate (not touched by M87), so the wasm-only card code is not
  linted by clippy; it compiles.
- By-letter and by-word text entrances on a scaled object: parts clone the scaled item and keep the
  state scale (read from the code, no dedicated test).
- Blending is done in the shared view, so the desktop player, web player and editor Preview match;
  the editor's own canvas in Edit State shows the state at once, by design.
