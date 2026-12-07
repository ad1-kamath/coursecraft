# M77 `.story` quick gaps and open fonts: design

Status: scope and decisions approved by the owner on 2026-12-05 (from the SCORMCraft comparison).
Plan: `docs/superpowers/plans/2026-12-05-m77-story-gaps-open-fonts.md`.

## Why

The `.story` import report still lists things that are cheap to close now that SCORMCraft (MIT)
showed how its importer reads them: oval hotspots, full gradients, picture crops, the restart
course action, caption files linked to their audio, and curved motion paths. Imported courses
also lose their look because `.story` and `.pptx` files name fonts they do not carry. This
milestone takes those pieces out of M56, M57, M59, M62 and M63. SCORMCraft is read for
semantics only; every line here is our own.

## What the author gets

| Area | Today | After M77 |
|---|---|---|
| Motion paths | Straight polylines; `.story` imports only `linePath` | Cubic Bézier segments, orient to path, reverse, auto-reverse, in the model, the runtime, the canvas and the Animate panel; `.story` `customPath`, `turnPath` and circle `shapePath` import; PowerPoint curves stay curves |
| Restart course | Not in CourseCraft; `.story` `restartProject` reported | Trigger action **Restart course** in the trigger editor; imported |
| Slide backgrounds | One colour; PowerPoint gradients and pictures become a locked rectangle object | A slide (or master) may carry a gradient or picture fill under everything; PowerPoint and `.story` gradients import into it |
| Object gradients (`.story`) | First stop only | Every stop and the angle |
| Oval hotspots (`clkAreaOval`) | Dropped, reported | A clear ellipse that takes clicks |
| Picture crop (`.story`) | Whole picture | `crop` and mirroring |
| Captions | WebVTT only; `.story` captions not linked | The editor also takes SRT (converted to WebVTT); `.story` captions link to their audio, text-to-speech and video |
| Fonts on import | Missing fonts drawn as Inter and listed | Open-licence stand-ins added to the course under the names the file uses, on desktop and in the CLI; the report says which fonts stood in and which have nothing |

## Model

`schema_version` stays `1`, as for every optional field added since 0.1: new fields are omitted
when unset, so existing files load and save byte-identical.

### Motion paths

```json
{
  "id": "path1",
  "points": [{"x": 0, "y": 0}, {"x": 200, "y": 0}, {"x": 200, "y": 150}],
  "controls": [[{"x": 80, "y": -60}, {"x": 160, "y": -40}], null],
  "orient": true,
  "reverse": false,
  "auto_reverse": true,
  "duration_ms": 2000,
  "easing": "ease_in_out",
  "relative": true
}
```

- `points` stay the anchors (2–100). `controls` (omitted when empty) has one entry per segment
  (`points.len() − 1`): `null` is a straight segment, a pair is the cubic Bézier's two control
  points, in the same space as `points` (offsets when `relative`, slide coordinates otherwise).
- `orient` (turn the object to follow the path), `reverse` (travel from the last point to the
  first) and `auto_reverse` (travel there and back) default to `false` and are omitted then.
- Validation: `controls` empty or exactly one entry per segment; every control finite and within
  ±100 000 (as points). `MotionPath::flattened()` (course crate) turns a path into the polyline
  everyone samples and draws: 24 steps per curved segment, so at most 2 377 points.

### Slide background fill

```json
{ "background": "#1B3A5C",
  "background_fill": { "type": "linear", "angle": 90,
    "stops": [{"color": "#1B3A5C", "position": 0}, {"color": "#4F86C6", "position": 1}] } }
```

- `Slide.background_fill: Option<FillStyle>` on slides and masters (masters are slides), checked
  like a shape's `fill_style`. It draws over the background colour and under the master's
  objects. `Course::slide_background_fill(slide)`: the slide's own; else, when the slide sets no
  `background` colour either, its master's. A picture fill is a media reference
  (`MediaRole::PictureFill`, owner `MediaOwner::SlideBackground`), so save and publish keep it.
- `slide.set_background` takes `{slide, background?: color|null, fill_style?: FillStyle|null}`
  (at least one). Setting a colour without `fill_style` clears the fill, so Background Styles in
  the editor replaces an imported gradient. No new editor control this round.

### Restart course

`{ "action": "restart_course" }`, no fields. New effect `Effect::Restarted`.

### Fonts

No model change. A stand-in is ordinary `Course.fonts` faces whose `family` is the name the
imported file uses, stored as `media/fonts/<slug>/<face>.ttf` with the family's licence beside
them as `media/fonts/<slug>/OFL.txt`.

## Runtime rules (`coursecraft-logic`, written into `docs/spec/triggers.md`)

### Motion paths

- Sampling walks the flattened path at constant speed by length, as today for polylines.
  `reverse` walks it from the end. `auto_reverse` runs `duration_ms` there, then `duration_ms`
  back, the easing applied to each leg; `animation_completes` fires after the return, and the
  object rests where it started.
- `orient`: the object turns by the angle between the path's direction where it is now and the
  direction where its travel started (so it keeps its authored look at the start). On the way
  back of an auto-reverse it keeps the forward direction (it backs up, it does not spin round).
  Without `orient` the path adds no rotation.
- After a path ends, its last rotation stays with the object (new runtime map
  `PlayerState.object_rotations`, saved with the base slide while a lightbox is open, cleared on
  slide entry, never in `suspend_data`) until another path starts on that object; the new path
  starts from it (`RunningPath.from_rotation`).
- Overshoot and elastic keep running past the ends along the first or last flattened segment, as
  today.

### Restart course

1. Closes an open lightbox and leaves answer review (`ReviewChanged { reviewing: false }`).
2. Stops every playing media object and background audio (`Media { Stop }`), then emits
   `Restarted`.
3. Rebuilds the state a new launch with the same `draw_seed` would have: no visited slides,
   variables at their initial values, no answers, results, attempts, timers, offsets or history.
   It keeps the learner's playback speed (`speed_quarters`, `speed_carry`), `host`,
   `time_spent` and `slides_tracking_reported`.
4. Enters the start slide (the preview subset's first slide in a preview) through the normal
   slide entry, so `timeline_starts` and autoplay run as at launch. Like `exit_course` and
   `jump_to_slide`, it ends the event: later triggers of the same event do not run.

Hosts: the LMS bridge treats `Restarted` as a durable change and writes the fresh
`suspend_data` at once with a commit; a status or score already reported stays (SCORM cannot
take a completion back). The media driver stops everything. The web player clears its own
end-of-course and review UI. The MP4 export and the autopilot never take the action (it would
loop).

## Importer mapping (`.story`)

| `.story` | CourseCraft |
|---|---|
| `clkAreaOval` | `shape` `ellipse`, fill `#00000000`, takes clicks (as `clkAreaRect`) |
| `bG/gradFill` on objects and in state copies | `fill_style` `linear`: stops `pos`/100 sorted, colours through the palette with alpha, `@angle` as is (degrees clockwise from left to right, PowerPoint's convention); unset angle (`3.40282347E+38`) → 90; more than 10 stops → first, last and evenly spaced ones between. `fill` keeps the first stop as the solid fallback. `@type` other than `lin` → linear plus a note |
| `bg/gradFill` on a slide, layout or master | `background_fill`, `background` = first stop |
| `bg/picFill` | Unchanged (a locked picture rectangle, which keeps `@trans`) |
| `pic/crop`, `char/crop` `rect l t r b` | `crop` = rect ÷ the picture's pixel size, when the rect fits the stored file within 1.5 px and is smaller than it; otherwise no crop (the stored file is the cropped copy) |
| `crop@scaleX` / `@scaleY` < 0 | `flip_h` / `flip_v` |
| `restartProject` | `restart_course` |
| `sndProps@ccG`, `vidProps@ccG`, `tts › ttsPrps@daccG` | `captions`: the media library entry (`type="Vtt"`) copied as a `.vtt` file; an SRT file is converted |
| `customPath` `pathType="curve"` | Smooth curve through `pts` (Catmull-Rom, tension ½, as Bézier controls) |
| `customPath` other `pathType` (`free`) | Polyline through `pts` |
| `turnPath` | One quarter-ellipse segment from (`l`,`t`) to (`r`,`b`): `dir` `d`/`u` leaves horizontally and ends vertical, `l`/`r` the reverse |
| `shapePath shapeType="cir"` | Circle (ellipse) inscribed in `loc`, starting at its top centre, clockwise, four segments |
| `arcPath`, other `shapeType`s, a path with `@rot` set | Reported, as today: the corpus does not pin their geometry |
| `orientShape`, `reverse`, `autoReverse` | `orient`, `reverse`, `auto_reverse` (new kinds; `linePath` keeps today's reversed-points mapping and its folding into an entrance) |
| `relativeStart="true"` / `"false"` | `relative: true` / `false`; absolute points are the object's frame origin plus each offset from the path's first point |

`pts` are fractions of the `loc` box (`x = l + px × (r − l)`), made relative to the first point;
at most 10 000 read, at most 100 kept (evenly, ends kept).

PowerPoint: `animMotion@path` `C`/`c` commands become `controls` instead of 20 straight steps
each; a path over 100 anchors falls back to today's flattened, thinned polyline. Gradient and
picture slide backgrounds go to `background_fill` instead of the `slide-bg` rectangle.

## Captions: SRT

`coursecraft_media::srt` beside `webvtt.rs`: `parse_srt(bytes) -> Result<Vec<Cue>, CaptionError>`
(2 MiB, 20 000 cues, 4 000 characters a cue, as WebVTT; byte-order mark and CR or CRLF line ends
accepted; WebVTT-style cue settings after the end time ignored; `,` or `.` before milliseconds;
cue numbers optional; no cue at all is `CaptionError::NoCues`), `tidy_cues(&mut Vec<Cue>,
media_end_ms: Option<u64>)` (sorted; a cue that overlaps the one before starts when it ends; a
cue left empty or starting at or after the media's end is dropped; ends cut at the media's end),
`to_webvtt(&[Cue]) -> String`. The editor's Import Captions accepts `.srt` and stores the
converted `<stem>.vtt` (the model keeps WebVTT only); it passes no media end, since the editor
does not know the file's length.

## Open fonts

New crate `coursecraft-open-fonts` (L2, wasm-safe, depends on `coursecraft-course`). The table
of families, faces and stand-ins is always compiled; the font bytes come in with the cargo
feature `bundled`, which only the desktop app (native target only) and the CLI enable, so the
web build's size does not change.

Families (static TTF, Regular, Bold, Italic, Bold Italic where the family has them, OFL 1.1, from
the official `google/fonts` repository at a pinned commit, each with its `OFL.txt`): Open Sans,
Lato, Roboto, Montserrat, Poppins, Nunito, Raleway, Merriweather, Source Sans 3, Carlito,
Liberation Sans, Liberation Serif, Liberation Mono, Gelasio. A family the repository holds only
as a variable font is taken from the last commit that still had its static files; a family that
has no OFL static source there is left out until the owner approves another source. The renderer
draws a variable font at its default instance only, so only static faces are shipped.

Matching a name the course uses (trimmed, case, spaces, `-` and `_` ignored):

1. Skipped: `Inter`, `Open Sans` (CourseCraft's legacy default, drawn with the theme font), a
   family already in `Course.fonts`, a family installed on the author's computer (desktop and
   CLI pass their system font index).
2. An open family of that name (`Lato`) → its faces under that name.
3. The name with a weight word split off (`coursecraft_course::split_font_weight`:
   `Lato Light` → `Lato`) → step 2 or 4 for the base name, added under the base name (the
   renderer already falls back from `Lato Light` to `Lato` at 300).
4. Our stand-in table: Calibri → Carlito; Arial, Helvetica, Helvetica Neue → Liberation Sans;
   Times New Roman, Times → Liberation Serif; Courier New, Courier → Liberation Mono; Georgia →
   Gelasio; Century Gothic, Futura, Avenir, Gotham → Montserrat; Segoe UI, Tahoma, Verdana,
   Trebuchet MS, Articulate → Open Sans faces; Myriad Pro, Source Sans Pro → Source Sans 3;
   Cambria, Garamond, Book Antiqua, Palatino Linotype → Merriweather; Franklin Gothic, Arial
   Rounded MT Bold → Nunito; Gill Sans → Lato.
5. Otherwise: nothing; the report lists it ("shown as Inter").

Faces are added until `MAX_FONT_FACES` (40); families past it are reported. Without the
`bundled` feature nothing is added and the report says the stand-ins are not in the browser
build and to import in the desktop app or the CLI.

Reports: `.story` gets a Fonts section in `summary_text` (`ImportReport.fonts`); PowerPoint
families that stood in leave `missing_fonts` and are listed as stand-ins. Publishing copies the
`OFL.txt` that sits in the same media folder as a published course font, so the licence travels
with the faces. `ATTRIBUTION.md` lists every family.

## Hostile input

| Limit | Value |
|---|---|
| Motion path | 2–100 anchors, `controls` one per segment, every coordinate finite within ±100 000, duration 1–60 000 ms (an auto-reverse run is twice that) |
| Flattened path | 24 steps per curve, at most 2 377 points |
| `.story` `pts` | 10 000 read, 100 kept |
| Gradient stops | 10 kept (`MAX_GRADIENT_STOPS`), positions clamped to 0–1, non-finite dropped |
| Crop | non-finite or negative rects ignored; fractions clamped inside the picture; picture size from its header (`coursecraft_media::picture_size`), never a decode |
| SRT | 2 MiB, 20 000 cues, 4 000 characters a cue |
| Fonts | fixed table, 40 faces a course |

## Architecture

- `coursecraft-course`: `MotionPath` fields and `flattened()`, `Slide.background_fill`,
  `Course::slide_background_fill`, `Action::RestartCourse`, validator; the font-usage collector
  moves here from `coursecraft-publish` (`used_font_weights`) so the L2 font crate can use it.
- `coursecraft-logic`: path pose sampling (`sample_motion_pose`), `object_rotations`, restart,
  `Effect::Restarted`.
- `coursecraft-render`: path rotation in samples, a background item under everything.
- `coursecraft-media`: SRT, `picture_size`.
- `coursecraft-open-fonts` (new, L2): table, matching, `attach`.
- `coursecraft-story`, `coursecraft-pptx`: mappings above; report fields.
- `coursecraft-engine`: `object.update_motion_path` / `add_motion_path` take `controls`,
  `orient`, `reverse`, `auto_reverse`; `slide.set_background` takes `fill_style`.
- `coursecraft-ui-egui`: curves on the canvas, path options in the Animate panel, Restart course
  in the trigger editor, SRT in Import Captions.
- Apps (desktop, CLI): enable `bundled`, call `attach` after `.story` and `.pptx` import.

## Out of scope (stay reported)

Lightbox action mapping and YouTube or Vimeo videos (no sample), gradient outlines, arc paths,
Bézier handle editing on the canvas, path presets and freeform drawing (M59 keeps them), a
confirmation option for restart, gradient and picture background controls in Background Styles,
variable-font rendering.
