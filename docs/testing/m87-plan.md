# M87: YouTube embeds and scaled, smooth object states

Planned on 2026-12-09 from Discord tester feedback (yudark). Ships in 0.10.0 with M42 and M43.
SirWeasel's `.story` slide-size report waits for a sample file and is not part of M87.

Clean-room: match the capability only. Patent watch list: nothing here touches it (state
overrides and a short tween are long-standing, generic UI techniques).

## S1 YouTube and other video embeds play in the published player

Cause: the player creates every web-object iframe with `referrerpolicy="no-referrer"`
(`apps/coursecraft-player/src/web_object.rs`, `create_frame`). YouTube now refuses embeds without
a referrer and shows "Error 153 Video player configuration error".

- Add a pure, tested helper (non-wasm module, e.g. in `coursecraft-course` next to
  `normalize_web_url`, or a player module that compiles on native for tests):
  `embed_referrer_policy(url) -> &'static str`. Video hosts (`youtube.com`, `www.youtube.com`,
  `youtube-nocookie.com`, `www.youtube-nocookie.com`, `player.vimeo.com`, `vimeo.com`) get
  `strict-origin-when-cross-origin`; everything else keeps `no-referrer`.
- `create_frame` uses it.
- Opened from disk (`window.location.protocol == "file:"`) a video-host embed cannot play: no
  referrer exists. Instead of the iframe, draw a card in the same box: the YouTube thumbnail
  (`https://img.youtube.com/vi/<id>/hqdefault.jpg`, only for YouTube ids), a short line and a
  "Watch on YouTube" (or "Watch on Vimeo") link that opens the normal watch page in a new tab
  (`target=_blank`, `rel="noopener noreferrer"`). Helper `video_watch_url(embed_url)` is pure and
  tested (embed id + `start` → `https://www.youtube.com/watch?v=<id>&t=<s>s`).
- Card text is learner-facing player text: add it to the player's chrome strings
  (`CHROME_STRINGS` / `course.set_strings`) so authors can edit and translate it. Suggested:
  "This video plays when the course runs from an LMS, a web server or Preview in browser."
  and "Watch on YouTube" / "Watch on Vimeo".
- The editor's own canvas and desktop player are unchanged unless they hit the same policy.
- Check `apps/coursecraft/src/preview_server.rs` serves with a normal `http://127.0.0.1:<port>`
  origin so the referrer is sent there (it should; note it in the report).
- Tests: helper unit tests (hosts, subdomains, look-alike hosts such as `youtube.com.evil.test`
  stay `no-referrer`, ids with `start`, non-video URLs return `None`).
- `docs/spec/triggers.md`: the web-object section says how video embeds load and the disk card.

## S2 Scale in object states

- `StateDef` (`crates/course/src/model/objects.rs`) gains `scale: Option<f32>`, a factor about the
  object's centre (1.0 = unchanged). Serde: omitted when `None`; deserialize clamps hostile input
  to `0.1..=5.0` and maps non-finite to `None` (mirror `deserialize_opt_rotation`). Update
  `docs/spec/course-model.md` and the JSON schema if one is generated.
- Render (`crates/render/src/compose.rs`, `resolve_state_overrides` and the item build): the
  drawn frame grows or shrinks around its centre; text, outline, shadow and children follow the
  same transform as rotation does today.
- Hit-testing and hover use the scaled box (find where rotation is applied for hits in
  `coursecraft-logic` / render and do the same). Avoid hover flicker at the edge: an object that
  shrinks on hover must not lose hover only because the shrunken box no longer covers the
  pointer: hover stays while the pointer is inside the larger of the base and state boxes.
  Spell this rule out in `triggers.md`.
- Editor (`crates/ui-egui/src/states.rs` override panel, where Fill/Text are edited): a
  "Scale" percent field (10–500 %, step 5) with a reset, through the existing state-edit engine
  command (add the field to it; everything is a command). The state thumbnail and the canvas
  while "Editing state" show the scale.
- `.story` importer: if a state's stored size differs from the base object about the same centre,
  map it to `scale` only when it is a uniform ratio; otherwise leave as now. Skip if it is not a
  quick, safe change and note it in the report.
- `tl!` for every new string.

## S3 Smooth state changes

- Per object setting `state_transition_ms: u32` (default 0 = instant, as today; clamp 0..=2000),
  in `course.json` on the object (or its states block). Editor: in the States panel header a
  "Transition" control: Instant, 0.1 s, 0.2 s, 0.3 s, 0.5 s (stores ms). Command-driven.
- Runtime lives only in `coursecraft-logic` (golden rule 3): when an object's visible state
  changes, logic records the previous state and the change time; it exposes a blend factor
  (ease-out cubic over the duration). Render interpolates scale, rotation (shortest way),
  opacity and solid fill colour between the two states; every other property switches at once.
  Reduced-motion setting (if the player has one; check) makes it instant.
- Rapid changes (hover off before the tween ends) start from the current blended values, not
  from the old state, so there is no jump.
- `docs/spec/triggers.md`: describe timing, easing, which properties blend, and that triggers
  ("when state changes") fire at the start of the change, unchanged from today.
- Tests in `coursecraft-logic` with simulated time: blend factor at 0, mid, end; interrupt.

## S4 Docs, changelog, gate

- `docs/ui/contextual-tabs.md` (or `ribbon.md`, wherever the States panel lives) and
  `docs/ui/feature-parity.md` rows plus summary counts, recounted from the rows.
- `docs/roadmap.md`: an "M87 Tester feedback, 2026-12-09 ✅ (done, pending release)" section with
  Built lines, and the `.story` slide size listed as waiting for a sample.
- `CHANGELOG.md` under the unreleased section: "Thanks to yudark" for both items. No pronouns.
- `docs/testing/m87-report.md`: what was built, tests added, what is not verified.
- `cargo xtask ci` passes.
