# M109 plan: cut video and audio on the timeline

An author removes any part of a video or sound on the slide's timeline and trims its start and end there.
The course keeps the whole original file, so a cut can be changed at any time; the published file is
rendered without the removed parts. Asked for by a tester; chosen by the owner on 2026-12-23 as the first
part of 0.20.0.

## Decisions

- **The original stays in the course.** Cuts are settings on the object: `cuts: [{start_ms, end_ms}]` in file
  time, next to `trim`, left out of the JSON when empty. Existing courses stay byte-identical.
- **Publishing renders (owner, 2026-12-23).** Every publish target, the review copy included, encodes a clip
  that has cuts into a new file without them, like an export from a video editor. Playback is seamless and
  the removed parts are not in the package. A clip with trim only is published as today.
- **A cut is never dropped quietly.** The publish cache uses the original file today when an encode fails or
  comes out larger. For a clip with cuts it must not: a larger result is used, and a failure stops the
  publish with a message naming the clip. "Original" quality still encodes these clips, at high quality.
- **Measured:** one minute of 1080p30 takes 17 to 19 seconds on the development Mac (release build, high and
  standard quality). Results are cached, so an unchanged clip costs nothing on the next publish.
- **Preview skips.** The editor preview and Preview Slide jump over a cut without rendering. A tiny pause at a
  cut is acceptable there and nowhere else. The web player only ever gets rendered files.
- **One time map.** A single pure function in `coursecraft-course` turns trim, cuts and file length into the
  kept parts, with conversions between file time and clip time. Runtime, preview, timeline, captions,
  transcript, exports and publish all use it.
- **Cue points in a removed part** do not fire; validation warns and names them. They come back with the part.
- **Nothing else moves.** Shortening a clip never moves other objects on the timeline.
- **The clip's own bar** follows the clip's new length only if its end matched the clip's end before the edit;
  otherwise it stays as the author set it.
- **Split points are saved** with the object (`splits`, file time), so Split can be undone and survives a save. They
  never affect playback and are not published.
- **One rendered file per set of cuts.** Objects that use one file with different cuts each get their own; the original
  is packaged only when something else needs it, such as an object without cuts or a Resource download.
- **The left end of a bar** keeps meaning "start later" for every object. Clips get their own trim handles.
- **Out of scope:** cutting by deleting words in a transcript, joining different clips, changing speed.

### Patent and clean-room guardrails (Neon, 2026-12-23; research, not legal advice)

- While an edge is dragged, show only a marker and its time. The bar and the preview change on release.
- No row where moving one clip moves the others, no grouping of pieces into an openable clip.
- Skipping is done by the runtime seeking a local file, never by filtering a stream or rewriting a playlist.
- Words: "Split at playhead", "Remove", "Restore", "Trim start", "Trim end", "Removed part". No razor or
  blade, no yellow trim frame, no coloured wings on the playhead.

## Part A

| Step | What |
|---|---|
| s1 ✓ | Model, validation and the time map: limits (64 cuts, 100 ms minimum for a cut and for a kept part, no overlaps, at least one kept part), and warnings |
| s2 ✓ | Engine commands, one undo step each: cut, restore, change an edge, clear; replacing or editing the file clears cuts that no longer fit, and says so |
| s3 ✓ | Runtime and spec: play, resume, seek, loop, fades, end, cue points, layers, lightbox, video window, saved progress |
| s4 ✓ | Preview, the desktop player and MP4 export skip cuts; every host reports media time for a clip with cuts |
| s5 ✓ | Rendering at publish: cuts applied during the encode, sound included, cache key, progress and Cancel, clear failure |
| s6 ✓ | Published times recalculated: trim, cue points, captions, and the slide clock's view of the clip; the same for the review copy, all LMS formats and Word and PDF |
| s7 ✓ | Timeline: Split at playhead, select a range on the bar, Remove, marks on the bar, Restore, drag an edge, waveform and thumbnails that match |
| s8 ✓ | Timeline trim handles for start and end; keyboard use and screen-reader text for all of s7 and s8 |
| s9 ✓ | Properties shows the cuts with exact times; captions editor, transcript row and Sync to narration follow the kept parts |
| s10 ✓ | CLI, MCP and docs; a clip with cuts in the browser check, on a server with and without byte ranges |
| s11 | Break-it hunt |

## Part B

The hunt confirmed 33 reports (one bug was reported twice). Their tests are named `huntm109_*` and stay
ignored until the step named in the ignore reason fixes them.

| Step | What it fixes |
|---|---|
| b1 | Timeline editing: locks, edges, undo, cues, marks |
| b2 | Cut commands: trim edges, touching cuts, replaced files |
| b3 | Audio and video editors: cues, captions, undo; replacing a file |
| b4 | Playback of cut clips |
| b5 | Published files: damaged cache, cues at the end |
| b5v | Decoding: late-starting sound, rotated video |
| b6 | Command line, agents and reports |

Every hunt bug is fixed, then a review with fixes, the full gate, and the Linux, Windows and browser checks
on a `release-check/` branch before anything is tagged.
