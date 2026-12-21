# Field catalog

What each field of a published package means, how sure we are, and what the importer does with it.
The generated [census](schema/census.md) lists every field with its value kinds and ranges; this page
adds the meaning. Read [files.md](files.md) first for the file layout and the id rules.

| Column | Meaning |
|---|---|
| Field | A JSON key. `a.b` is a key inside `a`. `[]` marks an array |
| Meaning | Our reading, in our own words |
| Mark | ✅ Confirmed (structure checked directly) · 🟡 Observed, meaning inferred · ❓ Unknown (see the [marks](README.md#confidence-markers)) |
| Import | The CourseCraft field it maps to, `left out`, or `not read`. 🟡 before a mapping means it follows our reading, not a confirmed meaning |

Units: positions and sizes are in slide pixels, font sizes in points ([Text document](#text-document)); times are in milliseconds. A slide is
the same pixel size in every sample. Colours are `#rrggbb` in text and shapes, and `0x`-prefixed hex
in background colour stops.

Contents: [Course](#course) · [Scenes and slides](#scenes-and-slides) · [Layers](#layers-and-timeline) ·
[Backgrounds](#backgrounds) · [Objects](#objects) · [Text](#text) · [Shapes](#shapes) ·
[Media assets](#media-assets) · [States](#states-and-object-variables) · [Animations](#animations) ·
[Events](#events) · [Actions](#actions) · [Conditions](#conditions-and-values) ·
[Questions](#questions) · [Quiz and scoring](#quiz-and-scoring) · [Player data](#player-data)

## Course

The top of `data.js`.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `scenes[]` | Scenes in play order. The first one is usually a message scene (see below) | 🟡 | scenes, in order |
| `slideBank.slides[]` | Slide records of question banks. They are not in any scene's `slides` | 🟡 | 🟡 question banks: one per `slidedraw` (the slides it names), one more for slides no draw names; a bank slide with no question is left out (see [Question banks](#question-banks)) |
| `slideCount` | Number of content slides: the slides of non-message scenes plus the bank slides | 🟡 | not read |
| `slideMap.slideRefs[]`, `slideMap.queueSize` | A reference per slide with the media it uses (`assetIds`) and its links; the player's preload map | 🟡 | not read |
| `variables[]` | Course variables: `{name, type, value, resume}`. `type` is `boolean`, `string` or `number`. `resume` says whether the value is saved for resuming | 🟡 | course variables (see [variables](#variables)) |
| `playervars[]` | The built-in player variables: `{name, value}`. They are never in `variables[]` | 🟡 | not read; use the names to skip player variables inside conditions and text |
| `assetLib[]` | The media list ([Media assets](#media-assets)) | 🟡 | media files of the objects that use them |
| `quizzes[]`, `scorings[]` | The quiz and the completion rules ([Quiz and scoring](#quiz-and-scoring)) | 🟡 | 🟡 the pass mark and quiz membership ([Quiz and scoring](#quiz-and-scoring)); `scorings[]` left out |
| `actionGroups` | Named action lists shared by the whole course: the buttons the player passes events to, such as previous, next, finish and submit | 🟡 | left out |
| `events[]` | Course-level events (`onobjectevent`) that run those action groups | 🟡 | left out |
| `fontLib[]`, `defaultFont` | Fonts used, by name. See [fonts](#fonts) | 🟡 | left out |
| `colorGroups` | Theme colour groups `{id, value}` | 🟡 | left out |
| `resume` | How the player offers to resume (`prompt`, `lmsresume`, …) | 🟡 | left out |
| `xapi` | xAPI settings of the package (`activityId`, `lrsEnabled`, `manualConfiguration`) | 🟡 | left out |
| `display`, `string_table`, `errorMsgs`, `meta`, `textDirection`, `fontScale`, `version`, `bwVersion`, `courseId`, `projectId`, `id`, `entryPoint`, `iosFonts`, `lessonDuration`, `debugMode`, `tincan*` | Window sizes and player texts, build and project identifiers | 🟡 | left out |

`scorings`, `resume`, `frame.js` and the player are not rebuilt; the importer adds one note.

## Scenes and slides

### `scene`

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `kind` | `scene` | ✅ | |
| `id` | The scene id, used in `<scene id>.<slide id>` | 🟡 | id map |
| `lmsId` | The scene's reporting id. `Scene<n>` in every content scene of the samples; empty on the message scene. The scene title is not in the data | 🟡 | scene title: "Scene n" (used as is when it does not look like `Scene<n>`) |
| `sceneNumber` | Position, `0` for the message scene | 🟡 | order |
| `isMessageScene` | `true` for the scene that holds the player's own prompts (resume prompt and similar) | 🟡 | the scene is skipped |
| `startingSlide` | The first slide, as `_player.<scene id>.<slide id>` | 🟡 | not read |
| `slides[]` | Slide records in play order ([below](#slide-record)) | 🟡 | slides, in order |
| `slidedraws[]` | Random draws from a question bank ([Question banks](#question-banks)) | 🟡 | 🟡 each `slidedraw` becomes a random-draw slide, placed by `slideNumberInScene` |

### Slide record

One per slide in `scenes[].slides[]` (and in `slideBank.slides[]`). It is the summary the player
needs before it loads the slide file.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `kind` | `slide` | ✅ | |
| `id` | Slide id (bare, no scene prefix) | ✅ | id map; also names the slide file |
| `html5url` | Path of the slide file. Absent on message-scene slides, whose layers are inline | ✅ | where to read the slide |
| `title` | The slide title. Plain text in the samples, with markup in a few | 🟡 | `slide.title`: tags removed, entities decoded, cut to 200 characters |
| `lmsTitle` | The reporting title, a markup string. Present on few records only | 🟡 | left out |
| `lmsId` | The slide's reporting id, `Slide<n>` | 🟡 | not read |
| `slideNumberInScene` | Position inside the scene, counted from 1 (0 on bank slides) | 🟡 | not read |
| `width`, `height` | Slide size in pixels | 🟡 | course slide size, from the first slide; a later mismatch gets one note |
| `transition` | Slide transition name. Every content slide in the samples is `appear` (none); one other token was seen on a player slide | 🟡 | `slide.transition` when the name maps to one of ours, else none with a note (the mapping has never met a real value) |
| `transDuration`, `transDir`, `wipeTrans` | Transition length in ms (always `0` in the samples), a direction number, and a wipe flag | ❓ | read with `transition`; the non-zero range is unknown |
| `interactions[]` | The slide's question, if any ([Questions](#questions)) | 🟡 | 🟡 the slide's question (the first one; more are counted) |
| `slideLayers[]` | On a content slide: only the base layer's flags, no objects. On a message-scene slide: the full layers | 🟡 | the slide file is the source |
| `trackViews`, `viewGroupId`, `historyGroupId`, `slideLock`, `navIndex`, `thumbnailid`, `showMenuResultIcon`, `includeInSlideCounts`, `showAnimationId`, `videoZoom`, `scrolling`, `resume` | Player bookkeeping: view tracking, navigation, menu icons, whether the slide is saved on resume | 🟡 | left out |

### Slide file

The top of `<slide id>.js`. It repeats the record's slide fields and adds what the record leaves
out.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `id`, `width`, `height`, `title`, `lmsId`, … | Same as the record. The `id` equals the record's | ✅ | |
| `slideLayers[]` | The layers. The first one has `isBaseLayer: true` in every sample 🟡 | 🟡 | [Layers](#layers-and-timeline) |
| `background` | [Backgrounds](#backgrounds) | 🟡 | `background`, `background_fill` |
| `events[]` | The slide's own events: `onslidestart`, `onbeforeslidein`, `ontransitionin`, `onnextslide`, `onprevslide`, `onsubmitslide`, `ontimelinecomplete`. The base layer has no `events` of its own 🟡 | 🟡 | base-layer triggers ([Events](#events)) |
| `actionGroups` | A map of named action lists the slide's events and objects call. Each has `actions[]` | 🟡 | inlined where called; generated lists left out ([Actions](#actions)) |
| `presenterRef.id` | The presenter profile (player side) | 🟡 | left out |

### Question banks

A scene may hold `slidedraws[]`. A draw picks some slides at random from the bank.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `slidedraw.kind`, `id`, `lmsId`, `slideNumberInScene`, `navindex`, `elapsedtimemode` | Identity and position of the draw. The quiz's `sliderefs` and jumps name the draw by `id` | 🟡 | 🟡 `id`: the draw slide's id for jumps and quiz membership; `slideNumberInScene`: its place in the scene; the rest not read |
| `shuffle`, `shufflecount` | Pick `shufflecount` slides in random order | 🟡 | 🟡 `draw.count` (`shufflecount` when `shuffle`, else every listed slide), at most the slides the bank kept (`course-model.md` › Question banks and random draw) |
| `sliderefs[]` | The bank slides: `{id, shuffleinclude, linknext, linkprev, skipreview, showinmenu}` with the bare slide id | 🟡 | 🟡 the bank's slides, in this order; the other fields are not read |
| `exitaction` | A `gotoplay` that runs when the draw ends | 🟡 | 🟡 not rebuilt: the course goes on to the slide after the draw; a note counts draws whose exit goes elsewhere |

The slide records of the bank are in `slideBank.slides[]` and have the same shape as scene slides.

## Layers and timeline

### `slidelayer`

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `kind` | `slidelayer` | ✅ | |
| `isBaseLayer` | `true` on the base layer only | 🟡 | base layer |
| `id` | The layer id. Absent on the base layer. The data has no layer name | 🟡 | layer named "Layer n" |
| `objects[]` | The layer's objects | 🟡 | [Objects](#objects) |
| `timeline` | `{duration, events[]}` ([Timeline](#timeline)) | 🟡 | layer duration; ticks give object times ([Timeline](#timeline)) |
| `audiolib[]` | The layer's audio objects (`kind: audio`) | 🟡 | `audio` objects on the layer |
| `modal` | Blocks clicks on the layers below | 🟡 | layer modal flag |
| `pauseParent` | Pauses the base timeline while the layer shows. Equal to `modal` on every layer in the samples | 🟡 | pauses the base timeline |
| `presentAs` | `dialog` or `layer`: how the layer is shown. `dialog` was always modal and pausing | 🟡 | read with `modal` |
| `events[]` | `ontransitionin`, `ontransitionincomplete`, `ontransitionout`, `onslidestart` of the layer. The actions are focus and player-control machinery | 🟡 | left out unless they hold real actions |
| `width`, `height`, `rotateXPos`, `rotateYPos`, `depth`, `tabIndex`, `labeledById`, `describedById`, `lmsId` | Size, pivot and accessibility links of a non-base layer | 🟡 | not read |
| `startTime` | `-1` always | ❓ | not read |
| `enableSeek`, `enableReplay`, `elapsedTimeMode`, `useHandCursor` | Player behaviour of the layer | 🟡 | left out |
| `resume` | What showing the layer again does: `true` resumes its saved state, `false` resets it | 🟡 | layer `revisit`: `resume` or `reset` |
| `animations[]` | Animations of the layer itself (rare) | 🟡 | left out |

### Timeline

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `timeline.duration` | Length of the layer's timeline in ms | 🟡 | slide or layer duration |
| `timeline.events[]` | `ontimelinetick` events, `{kind, time, actions[]}` | 🟡 | `show`/`hide` and media: object `timing`; other actions: `timeline_starts` at 0, else `timeline_reaches {ms}` on the layer |
| `ontimelinetick.time` | When the tick fires, in ms from the start of the timeline | 🟡 | start and end times; `timeline_reaches {ms}` |
| `ontimelinetick.actions[]` | Almost always `show` (the object appears at that time), `hide` (it disappears), or media actions (`media_play`, `media_seek`, `set_volume`) | 🟡 | start time from `show`, end time from `hide` |

How an object's life on the timeline is read 🟡:

- A `show` tick names the object in `objRef.value`. Its time is the object's start time. A `hide`
  tick gives the end time.
- A `show` with `transition: "custom"` and an `animationId` plays that entry of the object's
  `animations[]` as the entrance ([Animations](#animations)).
- An object that no tick shows is not "hidden at the start" as a rule. The importer's rule 🟡:
  it starts `hidden` when some trigger shows it; it is left out, with no note, when its width or
  height is 0 (a helper shape); otherwise it is visible from 0.
- Import rules 🟡: the earliest show and the first hide at or after it count. An object with no
  tick of its own takes the tick of the nearest group above it. A hide with no show means on stage
  from 0. A hide with an Exit animation ends the object after the exit (the exit starts at the
  hide tick), for the members of a group whose exit it is too. "Some trigger shows it" means a
  `show` action anywhere outside ticks (events and action groups, inside `if_action` branches),
  except in state machinery groups (`ActGrp…`, `_setstates`, `_show`).

## Backgrounds

`background` on the slide file.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `background.type` | `fill` for a colour. A picture background uses the token `swf`, which is a misleading name; the picture is in `imagedata` | 🟡 | picks the branch |
| `background.fill.type` | `linear` in every sample | 🟡 | `background_fill` kind |
| `background.fill.rotation` | Gradient angle in degrees (`90` in every sample) | 🟡 | `background_fill` angle |
| `background.fill.colors[]` | Colour stops `{kind: "color", rgb, alpha, stop}`. `rgb` is `0x`-prefixed hex; `alpha` is a percent; `stop` is a position. Every sample slide has **one** stop, which is a solid colour | 🟡 | one stop: `slide.background`; several stops would be a gradient (never seen) |
| `background.imagedata` | `{assetId, url, type, width, height, mobiledx, mobiledy}` of a picture background; `assetId` is an `assetLib` id | 🟡 | picture `background_fill` |

## Objects

A layer's `objects[]` holds objects of these kinds. Groups hold more objects in their own
`objects[]`. List order is ascending `depth` in every layer of the samples ✅; which direction is
"front" is not proven 🟡 (the importer paints in list order).

### Fields every object shares

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `kind` | The object kind (below) | ✅ | |
| `id` | Object id. Empty on `shufflegroup` | 🟡 | CourseCraft id, made safe and unique |
| `xPos`, `yPos` | Top-left corner in slide pixels. Inside a group, relative to the group's top-left | 🟡 | `x`, `y` |
| `width`, `height` | Size in pixels | 🟡 | `width`, `height` |
| `rotation` | Degrees. The samples have `0`, and `180` on some shapes | 🟡 | rotation |
| `rotateXPos`, `rotateYPos` | The rotation pivot: always the centre (`width/2`, `height/2`) except on scroll panels | 🟡 | not needed |
| `scaleX`, `scaleY` | Scale percent, always `100` | 🟡 | not read |
| `alpha` | Opacity percent, always `100` in the samples | 🟡 | opacity |
| `depth` | Stacking number | 🟡 | paint order |
| `xOffset`, `yOffset` | Small negative offsets (`-6..0`) that match a stroke's overhang | 🟡 | not read |
| `tabIndex`, `tabEnabled` | Keyboard focus order and whether the object takes focus. `tabIndex` is `-1` for objects with no focus | 🟡 | left out |
| `useHandCursor`, `shuffleLock`, `scrolling`, `resume`, `cliptobounds`, `shapemaskId` | Player behaviour: pointer cursor, shuffle lock, whether it scrolls inside a scroll area, whether its state is saved, clipping, a mask id (always empty) | 🟡 | left out |
| `referenceName`, `morphReferenceName` | A reference name shared across slides for the same object | 🟡 | not read |
| `altText` | Alternative text (on `objgroup`; on shapes it is inside `data`) | 🟡 | `alt` |
| `animations[]` | The object's animations ([Animations](#animations)) | 🟡 | `entrance` / `exit`; a group's on its group record |
| `events[]` | Click, hover and other events ([Events](#events)) | 🟡 | triggers on the object's layer ([Events](#events)) |
| `actionGroups` | Named action lists private to the object (state changes on hover, press, …) | 🟡 | inlined where called; `ActGrp…` lists left out (states do their work) |
| `states[]` | Extra states ([States](#states-and-object-variables)) | 🟡 | `StateDef`s: text, picture, fill, outline |
| `variables[]` | The object's private variables (`_state`, `_hover`, `_checked`, …) | 🟡 | `_disabled` true: starts `disabled`; conditions on `_checked`, `_visited`, `_disabled`, `_state`, `_review`, `_dropcorrect`, `_dropincorrect` read as states ([Conditions](#conditions-and-values)); changes to them left out (machinery) |

### `vectorshape`

The main kind. It draws a shape, a picture or a text box. The `accType` field tells what it is.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `accType` | `text`, `button`, `image`, `radio` or `checkbox`. The role the screen reader announces | 🟡 | picks the branch |
| `data.vectorData` | `{left, top, right, bottom, altText, pr}`. `pr` points to the drawing in `paths.js` ([Shapes](#shapes)); `altText` is the alternative text | 🟡 | a `path` object, or a picture of the drawing as `.svg`; `altText` gives the description |
| `data.html5data` | `{xPos, yPos, width, height, strokewidth}`: the drawing's bounds, which are a few pixels larger than the object when there is a stroke. A picture-backed shape also has `url` (a pre-rendered bitmap) and `mask` (a short token) | 🟡 | `strokewidth` for the outline; `mask` ❓ |
| `data.accState`, `data.hotlinkId` | Accessibility state flags; a hyperlink id (empty in the samples) | 🟡 | not read |
| `data.row`, `data.col` | The cell position when the shape is a table cell | 🟡 | left out |
| `textLib[]` | The shape's text blocks ([Text](#text)) | 🟡 | the object's text and its states' text |
| `imagelib[]` | `imagedata` entries: the pictures of a picture shape, one per state. `accType: "image"` shapes have it | 🟡 | `image` object |
| `defaultAction` | `onrelease` when the shape is clickable, empty otherwise | 🟡 | left out |
| `radioGroup` | Name of the radio group (on `radio`) | 🟡 | question grouping |
| `multiplegrouptitleid` | Id of the text that titles a group of choices | 🟡 | not read |
| `dragdrop` | Drag-and-drop settings ([below](#drag-and-drop)) | 🟡 | 🟡 drag item or `drag` spec ([below](#drag-and-drop)) |

Reading rule 🟡 (matches the design): a `vectorshape` with `imagelib` is a picture. One with
`textLib` and only a text-role shape (no fill and no stroke, or only a faint outline) is a text
box. A shape with solid `path` children is a vector shape. The rest of the drawing logic lives in
[Shapes](#shapes).

### Other kinds

| Kind | Meaning | Mark | Import |
|---|---|---|---|
| `objgroup` | A group. Has `objects[]`, an `altText`, and sometimes a `data` block with a picture | 🟡 | group |
| `stategroup` | A group whose states apply to its children. `actionstates[]` lists, for each state, the `setobjstate` action for every child and the `clickdef` (the children that react to the pointer). Has its own `variables[]`, `dragdrop` and `objects[]` | 🟡 | interactive group when outermost with only drawable members; members show by state ([States](#states-and-object-variables)) |
| `shufflegroup` | A zero-size container of answer choices. `shuffle` says whether the choices are shown in random order. No geometry | 🟡 | group; `shuffle` left out with a note |
| `scrollarea` | A scroll panel. `objects[]` inside; `contentwidth`/`contentheight` is the scrollable size; `background.vectorData` draws its frame | 🟡 | `panel` |
| `svgimage` | A picture that is an SVG asset (`data.imagedata.assetId` points to an asset with `jsType: "jssvg"`). It has `states[]` | 🟡 | `image` whose source is the decoded `.svg` |
| `video` | A video. `data.videodata.assetId` is the media; `autoplay`, `autorewind`, `loop`, `showcontrols`, `usedefaultcontrols`, `playwithanimation` are flags | 🟡 | `video` |
| `audio` | An audio clip in a layer's `audiolib[]`: `{id, assetId, events[]}`. No geometry. The `media_play` tick names it | 🟡 | `audio` |
| `table` | A table: `objects[]` of cell shapes (with `data.row`, `data.col`) | 🟡 | left out with a note |
| `button` | A player prompt button. Only in message scenes | 🟡 | left out |
| `textdata` | Not an object; it is the text block kind ([Text](#text)) | 🟡 | |

### Drag and drop

On `vectorshape` and `stategroup`.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `dragdrop.dragenabled`, `dropenabled`, `dragoverenabled` | The object can be dragged, can receive a drop, reports a drag-over | 🟡 | 🟡 not read: an object is draggable when a question holds it as a drag item, or an `ondragconnect` names its targets (then `drag.targets`) |
| `dragdrop.droptype` | `snap` or `stackrandom`: what a dropped object does | 🟡 | 🟡 `snap`/`snap_to_center` false when it is not `snap` |
| `dragdrop.dragreturn` | Returns to its start when dropped on nothing | 🟡 | 🟡 `return_on_miss` false when it is false |
| `dragdrop.multidrop` | More than one object may land on the target | 🟡 | 🟡 on a drop target of a question: `one_per_target` false |
| `dragdrop.dragdropids`, `dragoverids` | The group of objects that may be dropped on this one, as ids or group names (`_group1`, `_drop_<id>`) | 🟡 | 🟡 not read (targets come from the question or the drop triggers) |
| `dragdrop.snapx`, `snapy`, `dropoffsetx`, `dropoffsety` | Snap and offset in pixels | 🟡 | 🟡 not read |

## Text

### Text blocks

An object's `textLib[]` has one `textdata` entry per state and form of text.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `kind` | `textdata` | ✅ | |
| `type` | `acctext` (text with a rendered copy), `richvartext` (text the browser draws, may hold variable references), `hiddentext` (the text is not drawn; see below), `vectortext` (only a rendered copy), `vartext` (a markup string, message scenes only) | 🟡 | picks the branch |
| `id`, `linkId`, `uniqueId`, `textLibItemId` | `id` is a short token that a shape's `<use data-reference-id>` points to. `linkId` is `txt_<id>` or `txt__default_<state tokens>_<id>`; the `<state tokens>` (`Hover`, `Disabled`, `Selected`, `Down`) name the state the text belongs to | 🟡 | the entry with no state token is the object's text |
| `vartext` | The text document ([below](#text-document)). A **string of markup** only in message scenes; an **object** in every slide file, including for `richvartext` | 🟡 | text, paragraphs and runs |
| `vectortext` | `{left, top, right, bottom, pr}`: a pointer to the rendered text drawing in `paths.js` | 🟡 | the text source only when `vartext` is missing |
| `xPos`, `yPos`, `width`, `height` | The text box inside the shape: the insets | 🟡 | text box inset and size |
| `xAccOffset`, `yAccOffset` | Accessibility offsets of the same box | 🟡 | not read |
| `valign` | `top` or `center` | 🟡 | vertical alignment |
| `wordwrap` | Whether lines wrap | 🟡 | wrap |
| `scrollOverflow` | Whether overflowing text scrolls | 🟡 | left out |
| `textshadow`, `shadowIndex` | A text shadow flag; the index is `-1` | 🟡 | left out |
| `device` | Device-variant flag | ❓ | left out |
| `textLibBlockIndex` | The paragraph's index when a text animated by paragraph is published as one object per paragraph. The objects share `textLibItemId` and the frame; `yPos` moves each paragraph down to its line (seen in one sample) | 🟡 | not read; each object is rebuilt on its own, placed by its inset |

`hiddentext` 🟡: in every sample its content equals the shape's `altText`, and the shape is a
visible drawing that has no text on it. It is **alternative text, not visible text**, so it feeds
`alt` and must not become a text object. This differs from the first reading in the design; the spec's amendments follow the data.

### Text document

`vartext` of a slide-file `textdata` entry.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `direction` | `horizontal` | 🟡 | |
| `defaultBlockStyle` | The paragraph style used when a block says nothing; carries `baseSpanStyle` and `listStyle` | 🟡 | base style |
| `blocks[]` | Paragraphs | 🟡 | paragraphs |
| `blocks[].spans[]` | Runs: `{text, style}`. A block may have no span (empty line). In every sample, the last span of each block that another block follows ends with a line feed: the paragraph mark | 🟡 | runs; that last line feed is dropped, since the break between blocks gives it |
| `blocks[].runs[]` | Bidirectional runs `{idx, len, flowDirection, cursive}`; `len` is the character count | 🟡 | not read |
| `blocks[].style.justification` | `left`, `center` or `right` | 🟡 | alignment |
| `blocks[].style.lineSpacingRule`, `lineSpacing` | A rule (`single`, `singlePt5`, `multiple`, `exactly`) and a number. For `multiple` the number is 20 for single spacing (`lineSpacing / 20` is the multiple); for `exactly` and `atLeast` it is a line height in points, like the `.story` format 🟡 | 🟡 | `line_spacing`, or `line_height` in slide px (points × 4/3) |
| `blocks[].style.spacingBefore`, `spacingAfter` | Space around the paragraph in points 🟡 | 🟡 | `space_before`, `space_after` in slide px (× 4/3); none before the first paragraph or after the last |
| `blocks[].style.leadingMargin`, `firstLineMargin`, `trailingMargin`, `indentSize`, `defaultTabStop` | Indent in pixels | 🟡 | left margin where we have one |
| `blocks[].style.listLevel`, `listStyle` | `listStyle` has `listType` (`none` or `bullet`), `listTypeFormat` (`plain`, `parentheses`, `period`), `bulletChar` (a code point), `bulletFont`, `color`, `size`, `start`, `bulletPicture` | 🟡 | bullets where the model has them |
| `blocks[].style.tagType` | Paragraph role: `P`, `H1`, `H2`, `H3` | 🟡 | heading level where we have one |
| `blocks[].style.baseSpanStyle`, `flowDirection` | A paragraph-level base style; text direction | 🟡 | base style |
| `spans[].style.fontFamily` | The font name, sometimes a quoted list with a generated suffix ([Fonts](#fonts)) | 🟡 | M82 stand-ins |
| `spans[].style.fontSize` | Font size in **points**: in every text of the samples, the drawn copy's `font-size` (pixels) is this value × 4/3 ✅ | ✅ | `size` in slide px (× 4/3) |
| `spans[].style.fontIsBold`, `fontIsItalic`, `fontIsUnderline`, `fontIsStrikeout` | Booleans | 🟡 | bold, italic, underline, strike |
| `spans[].style.foregroundColor`, `linkColor` | Text colour and link colour, `#rrggbb` | 🟡 | colour |
| `spans[].style.displayCase` | A case mode (all caps and so on) | 🟡 | left out |
| `spans[].style.elevation` | `normal`; superscript or subscript when other | 🟡 | left out |
| `spans[].style.spacing`, `underlineStyle`, `underlineThickness`, `underlinePosition`, `ascent`, `descent`, `leading`, `xHeight`, `ignoreKerningTable`, `languageId` | Letter spacing and font metrics the player needs to draw the text | 🟡 | not read |

Text inside `spans[].text` may hold a variable reference between percent signs ✅:
`%_player.<name>%` for an author variable, `%_playerVars.<name>%` for a player variable
(`sceneSlideNumber`, `projectSlideNumber`, …), and `%_player.<quiz id>.$Score%` (also
`$PercentScore`, `$PassScore`, `$PassPercent`) for a quiz property 🟡. `richvartext` blocks carry
them. The importer writes them as CourseCraft references: the course variable, the built-in of a
player variable (`Scene.SlideNumber`, …) or of a quiz property (`Course.ScorePoints`,
`Course.ScorePercent`, `Quiz.PassingPoints`, `Quiz.PassingPercent`). Any other reference stays as
plain text. A line break inside a run is a line feed character (a carriage return also appears) ✅.

### Fonts

`fontFamily` is either a plain name or a quoted list such as `"<Name> Charset<n>_v<hash>","<Name>"`
(the list form is structure ✅). The first entries name font files the publisher embedded; the
plain entries repeat the families in the same order, so the **first** plain entry is the face drawn
and the last is only the fallback face 🟡 (a list of the form `"A Charset…","B Charset…","A","B"`
draws `A`). An embedded entry has a ` Charset…` part, or ends with a style word and eight hex digits
after a name the publisher cut short (`"<Nam>Bold<8 hex>"`, `"<Name>Bold CharBold<8 hex>"`) 🟡.
The importer takes the first entry that is neither; with none, it takes the first entry without its
hex digits, its ` Cha…` part and its style words. The drawn copy's `text` nodes use the same name
with a ` Charset<n>_ <hash>` tail. `data.js` `fontLib[]` lists the family names (`{name}`).

## Shapes

`paths.js` holds one object, `{Lib, common}`. Each is a map `commandset-<n>` → a node. A shape's
`pr {l, i}` points at one entry ✅. The nodes form a small SVG tree.

| Node field | Meaning | Mark | Import |
|---|---|---|---|
| `nodeType` | `g`, `path`, `text`, `tspan`, `use`, `defs`, `linearGradient`, `stop`, `filter`, `feFlood`, `feGaussianBlur`, `feComposite`, `image`, `line`, `pattern` | ✅ | |
| `children[]` | Child nodes; a `tspan` has strings | ✅ | |
| `className` | `eventable` or `uneventable` on a `g`: whether the group reacts to the pointer | 🟡 | not read |
| `path.d` | SVG path data. Only absolute `M`, `L`, `C` and `z` appear in the samples; numbers may use `E` exponents | ✅ | `path` object points; the rest falls back to SVG |
| `path.fill`, `fill-opacity`, `fill-rule` | `#rrggbb`, `none`, or `url(#…)` for a gradient or pattern; opacity 0 to 1 | 🟡 | fill; an `opacity` below 1 on a `g` or `path` makes the shape complex |
| `path.stroke`, `stroke-width`, `stroke-opacity`, `stroke-linecap`, `stroke-linejoin` | Outline | 🟡 | outline |
| `transform[]` | `{type, args[]}` with `rotate`, `scale` or `translate` | 🟡 | |
| `linearGradient` and `stop` | A gradient: `stop` has `offset`, `stop-color`, `stop-opacity`; the gradient has a `gradientTransform[]` | 🟡 | makes the shape complex |
| `filter` (`feFlood`, `feGaussianBlur`, `feComposite`) | A drop shadow (`data-adornment-type: drop-shadow`), drawn by a `use` of the shape through the filter | 🟡 | does not make the shape complex: becomes the object's `shadow` (flood colour and opacity, offset from `data-angle`/`data-distance`, blur 2 × `stdDeviation`) |
| `use` | A reference. `data-reference-type: text` and `data-reference-id` point to a `textLib` entry of the object; `xlink:href` points to another `g` in the same node | 🟡 | |
| `image` | A raster inside the drawing (`data-original-image`) | 🟡 | makes the shape complex |
| `text`, `tspan` | Rendered text: `font-family`, `font-size` (a string with `px`), `fill`, then `tspan` with `x`, `y` and the text | 🟡 | the text source for `vectortext`-only objects |
| `data-width`, `data-height`, `data-scale`, `data-angle`, `data-distance`, `data-rotation`, `data-shadow`, `data-reference-id`, `data-ref-id`, `data-type`, `data-reference-type` | Helper attributes of the drawing | 🟡 | not read |

A shape is **plain** when its tree has only `path` children with a solid `fill` and/or `stroke`, no
`image`, no gradient `defs` and no clip 🟡. That is the design's test for a `path` object;
anything else becomes an `.svg` image.

SVG written by the importer, and every SVG asset of the package (`jssvg`, `.svg` files), goes
through one allowlist: known drawing elements only (no `script`, `foreignObject`, `a`, `image`,
animation elements), no `on*` or `data-*` attributes, `href` only to `#…`, and no attribute value
or style sheet with a backslash, `@`, `javascript:`, `image(`, `image-set(`, `src(` or a `url(` that
does not point at `#…`. Such a value (or the whole `<style>`) is left out. Assets are parsed as XML
with DOCTYPEs refused.

## Media assets

`assetLib[]` of `data.js`.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `kind` | `asset` | ✅ | |
| `id` | The asset number, counted from 0, unique | ✅ | media key |
| `url` | Path of the file in the ZIP | ✅ | media file |
| `mobileUrl` | Another file for the same asset (a legacy fallback); empty for most | 🟡 | left out |
| `width`, `height`, `fileSize` | Pixels and bytes. `0` for audio | 🟡 | |
| `imageType` | `normal` for pictures | 🟡 | |
| `jsType`, `dataId` | `jssvg` and `svg-<id>` for an SVG asset ([files.md](files.md#svg-assets)) | 🟡 | the asset becomes a sanitized `.svg` file |
| `duration` | Length of audio or video in ms | 🟡 | media duration |
| `captions` | Path of the captions file for this audio | 🟡 | captions, converted to WebVTT |
| `maskref` | A running number on masked pictures; not an asset id | ❓ | left out |
| `mobiledx`, `mobiledy` | Small pixel offsets (`-6..0`) matching a stroke's overhang | 🟡 | not read |
| `contentLanguage`, `framerate`, `videoType` | Extra fields on a video asset | 🟡 | left out |
| `imagedata` (in `imagelib`, `data`, `states[].data`) | `{assetId, width, height, altText, type, url, mobiledx, mobiledy, id}` for an object's picture | 🟡 | picture of the object |

Pictures sit in `mobile/`; their file names do not say what is in them. A file whose name begins
`txt_` is a pre-rendered bitmap of a text box 🟡.

## States and object variables

`states[]` on a shape or picture object holds more than the default look. The default look is the
object's own `data`, so the list has no `_default` entry for most objects 🟡.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `state.kind` | `state` | 🟡 | |
| `state.name` | `_default`, or `_default` followed by state tokens in this order: `_Hover`, `_Down`, `_Selected`, `_Visited`, `_Disabled`, `_Review`; any mix (`_default_Hover_Disabled`). A custom state keeps its name after `_default_`. The normal state usually has no entry: it is the object's own data | 🟡 | Exactly one built-in part after `_default` maps to that state (`hover`, `down`, `selected`, `visited`, `disabled`). Any other compound becomes a custom state with the parts joined (`Hover Disabled`); a custom name keeps its text. The normal state is the object's own data |
| `state.data` | Same shape as the object's `data`: `vectorData` (a different drawing per state), `html5data`, `imagedata`, `accState` | 🟡 | the state's fill and picture |
| `state.data.accState` | A flag for the state: `1` disabled, `8` pressed, `16` selected; hover and visited use `0` | 🟡 | not read |
| `stategroup.actionstates[].name`, `actions[]`, `clickdef[]` | A group state: the name, a `setobjstate` for each child, the children that react to the pointer | 🟡 | the group's state names |

The matching text for a state is the `textLib` entry whose `linkId` carries the state tokens
([Text](#text-blocks)).

State groups 🟡: the group's `ActGrpSetStatesFinal` list holds one `if_action` per child that
shows it while one flag holds (`#_hover`, `#_visited`, `#_state` equal to a name, …). The importer
draws a child shown only in some states at opacity 0 with an opacity override in those states,
and gives a child shown in the normal state opacity 0 in the group's other states. A start flag
`_disabled` true starts the object (or group) `disabled`.

### Object variables

Each state-bearing object has private variables. They are the machinery that runs hover, press and
check states; the importer does not turn them into course variables.

| Variable | Type | Meaning | Mark |
|---|---|---|---|
| `_state`, `_stateName` | string | The current state name | 🟡 |
| `_tempStateName`, `_tempStateNameBuilder` | string | Scratch values the state actions build names in | 🟡 |
| `_hover`, `_down`, `_disabled`, `_review` | boolean | One flag per state token | 🟡 |
| `_checked`, `_savechecked` | boolean | Whether a radio or checkbox is on; the saved copy | 🟡 |
| `_visited`, `_savevisited`, `_dropcorrect` | boolean | Visited flag; whether a dropped object sits on a correct target | 🟡 |

A condition can read them as `<object id>.#_checked`. A `onvarchanged` event with `varname:
"_checked"` runs when the user toggles a choice.

### Variables

`data.js` `variables[]`. Besides the author's own variables, the tool adds families named from
slide, quiz and mode ids 🟡. These are machinery and are not course variables. Filter them by
these exact patterns (`<id>` is an eleven-character generated id):

| Name pattern | Type | Meaning |
|---|---|---|
| `<id>_RetryModeInteractionIncompleteOnLoad` | boolean | A per-slide retry flag, one per slide |
| `TimelineCompleted_<id>` | boolean | The slide's timeline has finished |
| `ReviewMode_<id>`, `RetryMode_<id>` | boolean | Review and retry mode of a quiz |
| `CurrentQuiz_<id>`, `LastSlideViewed_<id>` | string (`CurrentQuiz_` is one per quiz slide) | Quiz and navigation bookkeeping |
| `QuizAdvanceModeWarningShown` | boolean | A quiz-advance warning shown once |

Names that start with `_` or `#` and the names in `playervars[]` are also not course variables
🟡. Everything else is read as an author variable: `boolean`, `string` (text) or `number`, with an
initial `value` 🟡.

## Animations

On an object, `animations[]`.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `animation.kind` | `animation` | 🟡 | |
| `animation.id` | `Entrance` or `Exit` for the object's entrance and exit, or a generated id for an animation a trigger starts. **There is no effect name** in the data | 🟡 | `show`/`hide` `animationId` points here |
| `animation.duration` | Total length in ms | 🟡 | `duration_ms` |
| `animation.tweens[]` | The pieces. Each has `time` (start offset in ms, `0` in the samples), `duration`, and one or more of `alpha`, `mask`, `position`, `scale`, `rotation` | 🟡 | the effect is named from these |
| `hidetextatstart`, `hidetextatend`, `returntextatend`, `animateshapewithtext`, `pushdirection` | Text handling during the effect; the push direction token (`up`) | 🟡 | left out |
| `tween.alpha` | `{path[], duration, easing, easingdir}`: fade | 🟡 | fade |
| `tween.mask` | `{type, settings[], effecttype?, duration, easing, easingdir}`. `type` is `wipe`, `box`, `circle` or `split`; `settings` holds `{kind: "setting", name: "direction", value}` with `fromleft`, `fromtop`, `fromright`, `out`, `verticalout`, `verticalin`; `effecttype: "exit"` marks an exit | 🟡 | `wipe` with its side, `split` with orientation and in/out, `box`/`circle` as `shape`; an exit's side and in/out are turned round (our exits play backwards) |
| `tween.position` | `{path[], …, relativerotation, relativestartpoint}`. Each `path` item is a `segment` `{type: "line", anchora, anchorb}` with coordinates | 🟡 | anchors at `$RawXPos`/`$RawYPos` with offsets: `fly_in` from the side of the offset (an exit toward it); absolute numbers: a motion path, left out with a note |
| `tween.scale` | `{path[], textonly, useglobalaxes}` | 🟡 | `grow`; with rotation `spin_grow` |
| `tween.rotation` | `{path[]}` | 🟡 | `spin`, `turn` from the largest number in the segment (sign not kept) |
| `easing`, `easingdir` | `linear`, `cubic`, `quintic`, `exponetial`; `easein`, `easeout`, `easeinout` | 🟡 | |
| `segment.startx`, `starty`, `endx`, `endy`, `dsx`, `dsy`, `dex`, `dey`, `startrelative`, `endrelative`, `dstart`, `dend`, `start`, `end` | Start and end values for a tween. A value can be a number as text or a variable (`$ScaleX`, `$ScaleY`, `$Rotation`) | 🟡 | |

Because no effect has a name, the importer decides the effect from the tween mix: only `alpha` is a
fade; `position` is a fly in or out, read from the direction of the motion; `scale` is a grow or
shrink; `rotation` is a spin; a `mask` of `wipe` is a wipe with its direction. Anything else becomes
a fade with a note 🟡.

The order the importer reads them in 🟡: a mask, a relative move, rotation (with scale:
`spin_grow`), scale, alpha. A move along absolute coordinates is a motion path and does not decide
the effect. The duration is `animation.duration`; the easing comes from the deciding tween.

## Events

Events sit in `events[]` on an object, a layer or the slide, and in `timeline.events[]`. Each is
`{kind, actions[]}`.

| Event `kind` | When it fires | Extra fields | Mark | Import |
|---|---|---|---|---|
| `onrelease` | The pointer is released over the object (a click) | | 🟡 | `click` (on an interactive group: the group; on a plain group: each member) |
| `onpress` | The pointer goes down on the object | | 🟡 | left out (state machinery) |
| `onreleaseoutside` | The pointer is released away from the object | | 🟡 | left out (state machinery) |
| `onrollover`, `onrollout` | The pointer enters or leaves | | 🟡 | `hover_start`, `hover_end` |
| `onslidestart` | The slide (or layer) starts | | 🟡 | `timeline_starts` (with `layer` on a layer) |
| `ontransitionin`, `ontransitionincomplete`, `ontransitionout` | The slide or object is brought in, finished coming in, or goes out | | 🟡 | `ontransitionin`: `timeline_starts` on the slide or a layer; on an object it is when the object comes on stage: `state_changes {to: normal}` when it starts hidden, else `timeline_starts` or `timeline_reaches` at its start. The other two: left out (only machinery in the samples) |
| `onbeforeslidein` | Just before the slide shows | | 🟡 | left out (counted when it holds real actions) |
| `ontimelinecomplete` | The timeline ended | | 🟡 | `timeline_ends` (with `layer` on a layer) |
| `ontimelinetick` | A time on the timeline is reached | `time` | 🟡 | `show`/`hide` and media set times; others become `timeline_starts` at 0, else `timeline_reaches {ms}` |
| `onvarchanged` | A variable changed | `varname`, `priority` | 🟡 | `variable_changes` for an author variable or a player variable with a built-in; `_checked` on the object itself: `state_changes` of the object |
| `onpropchanged` | An object property changed | `objRef`, `propname` (`ObjectState`) | 🟡 | left out |
| `onmediacomplete` | An audio or video ended | | 🟡 | `media_ends` (on `audiolib` entries and video) |
| `ondragstart`, `ondragover`, `ondragout`, `ondragend`, `ondragconnect` | Drag events | | 🟡 | `ondragconnect`: one `dropped_on {object, target}` per target its `$DropTargetId` tests name, those tests folded to true or false; a drop with no target, or of a group, is left out. The rest left out |
| `onnextslide`, `onprevslide` | The next or previous button was pressed | | 🟡 | left out (player buttons), counted when it holds real actions |
| `onsubmitslide` | The question was submitted | | 🟡 | `submit` (slide events only), and the slide shows the player bar's Submit |
| `onobjectevent` | A course-level button event; `eventName` is `prev_pressed`, `next_pressed`, `finish_pressed`, `submit_pressed`, `submitall_pressed` | `eventName` | 🟡 | left out |

An action in a slide-level event list may be real author work (`adjustvar`, `show_slidelayer`) or
machinery; read the [Actions](#actions) table.

## Actions

An action is `{kind, …}`. The common targets use `objRef: {type: "string", value}`; see
[files.md](files.md#how-ids-join-up) for the id forms.

| Action `kind` | Fields | Meaning | Mark | Import |
|---|---|---|---|---|
| `show`, `hide` | `objRef`, `transition` (`appear` or `custom`), `animationId` (`Entrance` or `Exit`), `reverse` | Show or hide an object. On a timeline tick it sets the object's life; elsewhere it is an action | 🟡 | tick: start and end; elsewhere `change_state` `normal`/`hidden` (also on the object's separate text; a plain group: each member) |
| `show_slidelayer`, `hide_slidelayer` | `objRef`, `transition` (`appear`), `hideOthers` | Show or hide a layer. `hideOthers` is `oncomplete` or `never`: our reading is when the other layers go away. `never` is on correct-answer feedback; no other value was seen, so the full range is ❓ | 🟡 | `show_layer`, `hide_layer`. `_parent` on `hide_slidelayer` is the layer the trigger is on (left out on the base layer). A layer only ever shown with `never` gets `hide_other_layers: false` |
| `gotoplay` | `objRef` (`_player.<scene>.<slide>` or `_parent.<slide>`), `window: "_current"`, `wndtype: "normal"` | Go to a slide | 🟡 | `jump_to_slide {id}`; a slide that was not imported: left out |
| `history_prev` | | Go to the previously viewed slide | 🟡 | `jump_to_slide previous` |
| `nextviewedslide`, `playnextdrawslide` | `quizRef`, `completed_slide_ref`, `status_filter` | Go to the next slide in the viewed order, or the next slide in a draw | 🟡 | `jump_to_slide next` |
| `setobjstate` | `objRef`, `stateRef {type: "string"\|"var", value}` | Put an object in a state | 🟡 | `change_state` with the [state name](#states-and-object-variables) (`_default` is `normal`); a state the object lacks, or a `var` state: left out |
| `adjustvar` | `variable`, `operator` (`set`, `add`, `sub`, `toggle`), `value {type, value}` | Change a variable. `value.type` is `boolean`, `string`, `number`, `var`, `property` or `valueref`; a toggle has no value | 🟡 | `set_variable` (`set` assign, `add`, `sub` subtract, `toggle`; `mul`, `div` read too) on author variables: a literal takes the variable's type, `var` names another author or built-in variable. Private object variables (`_hover`, `<id>._checked`, …) and generated families are machinery; `property`/`valueref` values and type clashes: left out |
| `set_enabled` | `objRef`, `enabled {type: "boolean", value}` | Enable or disable an object | 🟡 | `change_state` `disabled` / `normal`; the object gets an empty `disabled` state when it has none |
| `media_play`, `media_pause`, `media_toggle`, `media_seek` | `objRef`, `position` (`0`) | Control an audio or video | 🟡 | `play_media`, `pause_media`, `toggle_media`, `stop_media` for a seek to 0; other seeks left out |
| `pause_animations`, `resume_timeline` | `objRef` | Pause the animations of an object or layer; resume a timeline | 🟡 | `pause_timeline`, `resume_timeline`: `_this`/`_parent` is the trigger's own timeline, a layer id `{layer}`, the slide id `slide`; an object: left out |
| `exe_animation` | `id`, `objRef`, `reverse` | Run an animation of an object | 🟡 | left out, counted |
| `exe_actiongroup` | `id`, `scopeRef` | Run a named action list. `scopeRef.value` is the object whose private list it is (`_this` for the caller) | 🟡 | the list's actions inlined: the list is looked up on the named object (`_this` is the caller), then on the slide and its layers; inside it `_this` is the list's owner. 16 levels deep; a list already being expanded is cut. Generated lists are machinery (below) |
| `if_action` | `condition {statement}`, `thenActions[]`, `elseActions[]` | Conditional | 🟡 | each action of `thenActions` under the condition, of `elseActions` under its opposite (`not`, or the comparison turned round); a branch whose condition cannot be read is left out |
| `open_url` | `url`, `window`, `windowsize`, and size and toolbar flags | Open an address | 🟡 | `open_url` (http, https, mailto); other links left out |
| `close_player` | | Close the course | 🟡 | `exit_course` |
| `set_course_status` | `status` (bool) | Mark the course complete | 🟡 | `complete_course` `completed` (`incomplete` for false) |
| `show_prompt` | `promptId`, `promptType` | A player message (used by quiz review) | 🟡 | left out |
| `enable_frame_control`, `enable_window_control`, `set_frame_layout`, `set_window_control_layout`, `setfocus` | `name`, `enable`, `affectTabStop`, `showrect`, `value` | Player controls and keyboard focus | 🟡 | left out, counted |
| `set_volume`, `setdrawreview`, `resetquiz`, `setquizcomplete` | `volume`, `drawid`, `review`, `objRef` | Media volume and quiz machinery | 🟡 | left out, counted |
| `eval_interaction`, `eval_all_unanswered` | `id` / `objRef` | Run the question evaluation | 🟡 | 🟡 `submit_question` on a click of the object whose event runs it, or on the slide's `submit` event (with a note) |
| `addchoiceresponse`, `addpairresponse` | `interactionId`, `value` / `valuea`, `valueb` | Record a choice or a matched pair as the user's answer | 🟡 | not read; the answer definition comes from `interactions[]` |
| `foreach` | `iterables[]`, `actions[]` | Run actions for each item | 🟡 | left out, counted |
| `trigger_next_slide`, `trigger_prev_slide`, `trigger_slide_finish`, `trigger_submit_slide`, `trigger_submitall_slide`, `close_window`, `resume_player` | | Course-level player buttons | 🟡 | left out, counted |
| `setting` | `name`, `value` | A parameter of a mask tween | 🟡 | in [Animations](#animations) |

Named action lists the tool generates 🟡: ids that start with `ActGrpSet…State`, `ActGrpClear…State`
(per state), `_player._setstates`, `_show`, and, around questions, `ReviewInt_<id>`, `AnsweredInt_<id>`,
`DisableChoices_<id>`, `…_CheckAnswered` and a per-interaction evaluation. They are machinery.

Import rules 🟡:

- Every action becomes its own trigger, in list order, with the event's `when` and the conditions of
  the `if_action`s around it. Each trigger tests again when it runs, so when an `if_action`'s
  branches hold more than one action and change a variable or object state its test reads, the
  answer is saved first in a generated true/false variable `Import_If_<n>` (set false, then true
  under the test) and the branches test that variable; one course note counts them.
- `ondragconnect` pairs (dragged object, target) make the dragged object draggable onto its
  targets (`drag.targets`) unless the slide's question holds it as a drag item. A slide note counts
  the `dropped_on` triggers whose object still cannot be dragged (in an interactive group).
- Machinery is left out with one count note per slide: the generated lists above, lists named
  `<object id>_<interaction id>` (a submit button's enable rule), `NavigationRestriction…` and
  `SetLayout_…`, anything under `_player.` or `_children.`, player and frame actions, question and
  quiz actions, and changes to private object variables.
- A trigger is dropped and counted, one note per reason and slide, when it names an object, group or
  layer that was left out, or has an event, action or condition with no match. An event with no match
  counts only the real actions it holds.
- At most 2,000 triggers per slide and 50,000 expanded actions per slide.
- An object that starts hidden (a trigger shows it) but that no rebuilt trigger shows is counted in a
  slide note; in the samples these are the question review marks.

## Conditions and values

A condition is `{statement}`; the statement is one of these.

| Statement `kind` | Fields | Meaning | Mark | Import |
|---|---|---|---|---|
| `compare` | `typea`, `valuea`, `operator` (`eq`, `noteq`, `gte`, `lte`, `lt`), `typeb`, `valueb` | Compare two values. A `type` is `var` (a variable), `property` (see below), `boolean`, `string`, `number`, `valueref` | 🟡 | author variable (`_player.#Name`): `compare`, a literal in the variable's type or `{variable}`; a player variable with a built-in (`sceneSlideNumber` → `Scene.SlideNumber`, `projectSceneNumber` → `Scene.Number`, `questionCorrect` → `Question.Correct`, …) and `ReviewMode_<id>` (`Quiz.Reviewing`) the same; object flags `object_state` (below); operands swapped when the literal comes first |
| `and`, `or` | `statements[]` | Combine | 🟡 | `all`, `any`; more than 256 parts: not read (the branch is left out and counted) |
| `varexists` | `value`, `type` | The variable exists | 🟡 | true for an author variable; otherwise not read |
| `stateexists`, `actiongroupexists` | `objRef`, `stateRef` / `value` | A state or action list exists | 🟡 | left out |
| `valueref`, `iterable`, `group` | | Reference helpers | 🟡 | left out |

Properties (`type: "property"`) are `$`-names, on an object (`<id>.$OnStage`), an interaction
(`<id>.$AttemptCount`, `<id>.$Status`, `<id>.$Answered`), the player (`$WindowId`, `$AbsoluteId`, `$Id`)
or a quiz (`_player.<id>.$Passed`, `$QuizComplete`, `$Score`, `$PassScore`) 🟡. Others are
`$DropTargetId`. The attempt count is compared with `10000` to mean "no limit" 🟡.

Condition import 🟡:

| Test | Condition |
|---|---|
| `<id>.#_checked`, `#_selected` | `object_state` `selected` |
| `#_visited`, `#_disabled` | `object_state` `visited`, `disabled` |
| `#_state`, `#_stateName` `eq`/`noteq` a name | `object_state` of that [state](#states-and-object-variables) |
| `#_review`, `#_dropcorrect`, `#_dropincorrect` | `object_state` `Review`, `Drop Correct`, `Drop Incorrect` |
| `<id>.$OnStage` | `object_state` `hidden`, turned round |
| `$DropTargetId` | true or false for the target of the `dropped_on` trigger being made |
| `_player.<quiz>.$Passed`; `$Score` `gte`/`lt` `$PassScore` | `compare` `Quiz.Passed` |
| `#_hover`, `#_down`, object custom variables, interaction and other player properties | not read: the branch is left out |

`#…` alone is the trigger's own object; `<ref>.#…` the named object (an interactive group stands
for its members). A state the object does not have is never true, so the test folds to a constant.

## Questions

`interactions[]` on a slide record (data.js). One interaction per question slide in the samples ✅.
The question's objects stay in the slide file; the interaction links to them.

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `id`, `lmsId` | Question id and reporting id. `lmsId` holds Storyline's kind name by default (`MultiChoice`, `FreeFormPickOne`, …) but the author may change it | 🟡 | 🟡 `id`: matches `eval_interaction` and `$AttemptCount` tests; `lmsId` not read |
| `type` | `multiplechoice`, `multipleresponse`, `truefalse`, `matching` seen | 🟡 | 🟡 choice types: `freeform` graded by the choice objects' `selected` state when the choices are objects on the slide, else `multiple_choice`, `multiple_response`, `true_false`; `matching`: `drag_drop` when its choices and statements are base-layer objects outside interactive groups, else `matching`; others: `freeform` when the correct answer names objects, else not rebuilt (noted) |
| `lmstext` | The prompt text, for reports | 🟡 | 🟡 `prompt` of a question the player draws; empty on `freeform` and `drag_drop` (the slide's objects show it) |
| `maxpoints` | Points for a full score (a small whole number) | 🟡 | 🟡 `points` (rounded, 0 to 1000), else the correct answer's `points` |
| `aoinclude`, `istracked`, `skipenabled`, `issurvey` | Include in the quiz, track, allow skip, survey (not scored) | 🟡 | 🟡 `issurvey`: `practice` (not scored); a survey with no correct answer is answered by picking any choice; the rest not read |
| `choices[]` | `{kind: "choice", id, lmstext}`. `id` is `choice_<object id>` | 🟡 | 🟡 the choice objects (an interactive group stands for its members); `lmstext` is the row text when the player draws the rows. A choice with no `selected` state gets an empty one |
| `statements[]` | On a matching question: the drop targets `{kind: "statement", id, lmstext}`, `id` is `statement_<object id>` | 🟡 | 🟡 drop targets, or the right side of `matching` pairs |
| `answers[]` | One per choice plus a catch-all | 🟡 | 🟡 correctness and feedback |
| `answer.status` | `correct` or `incorrect` | 🟡 | 🟡 answers with `correct` give the right choices; several correct answers are alternatives (`any`) |
| `answer.points` | Points of that answer | 🟡 | 🟡 the points when `maxpoints` is missing |
| `answer.evaluate.statements[]` | `equals {choiceid: "choices.<id>", ignorecase}` for a choice; `pair {choiceid, statementid}` for a match; `other` for the catch-all | 🟡 | 🟡 `equals`: that choice selected, every other choice not (`correct_when`), or `correct` on the row; `pair`: a drag item and its target, or a matching pair |
| `answer.actions[]` | `if_action` that shows a feedback layer, tested on the attempt count | 🟡 | 🟡 the correct answer's layer is `correct_layer`; on the first wrong answer, the layer below the limit (`lt`) is `try_again_layer` and the one from it (`gte`) `incorrect_layer` (only one: `incorrect_layer`); the limit is `attempts` (10000: unlimited, 0); `hideOthers: never` on every show keeps the other layers up (`hide_other_layers: false`). Wrong answers with different layers get a note |
| `responseDefinition.actions[]` | `if_action` per choice that records the answer when the object is checked | 🟡 | 🟡 not read (machinery) |

A choice object carries `radioGroup` (a name shared by the choices of a pick-one question). The
import gives a pick-one question's choices the radio behaviour: a click on one sets the others of
its group that are selected back to normal 🟡. A Submit object that starts disabled (Storyline
enables it once a choice is picked) is set back to normal by a click on any choice object, or
starts enabled when the question has no choice objects 🟡.

A `multiplechoice` has one `correct` answer and an `incorrect` answer for each other choice. A
`multipleresponse` has one `correct` answer whose `evaluate.statements` lists every right choice
(`equals` each) 🟡. A `matching` has one `correct` answer with every `pair` 🟡.

## Quiz and scoring

| Field | Meaning | Mark | Import |
|---|---|---|---|
| `quiz.id`, `lmstext`, `issurvey` | Quiz identity | 🟡 | |
| `quiz.passPercent` | The pass mark, 0 to 100 | 🟡 | 🟡 `quiz.passing_percent`, only when at least one question was rebuilt (else a note) |
| `quiz.sliderefs[]` | The quiz slides, `{kind, id}` with `_player.<scene>.<slide>` | ✅ | 🟡 quiz membership: when a quiz lists slides, questions on other slides are `practice`; a draw listed here puts its bank's slides in the quiz |
| `quiz.scoretype` | `all` or `partial` | 🟡 | 🟡 `scoring: partial` on `multiple_response`, `matching` and `drag_drop` when it is `partial` (`freeform` is all or nothing) |
| `quiz.submitunanswered`, `reviewtype`, `resettype` | `all` or `viewed`; `all`; `all`: submit, review and reset behaviour | 🟡 | left out |
| `quiz.actionGroups` | One action list for the quiz | 🟡 | left out |
| `scoring.type` | `quiz`, `view` or `action`: how completion is decided | 🟡 | the pass mark fallback |
| `scoring.passPercent`, `passStatus`, `failStatus`, `viewThreshold`, `slidesViewedMode`, `description`, `lmstext` | Completion thresholds and reported statuses | 🟡 | left out |
| `scoring.scoreRefs[]` | `{type: "quiz", ref, mustpass, weight, maxvalue}` | 🟡 | left out |

## Player data

Everything below belongs to the player and is not rebuilt.

| Where | What | Mark | Import |
|---|---|---|---|
| `frame.js` | Control layouts, sidebar and menu options, closed-caption options, fonts, string tables, outline links (`slidelink`), resource text, orientation rules | 🟡 | left out |
| `data.js` `display` | Player window size and message windows (`window` entries with `align`, `alignTo`, `width`, `height`) | 🟡 | left out |
| `data.js` `string_table`, `errorMsgs` | Player text | 🟡 | left out |
| message scenes | The player's own prompt slides: `button` objects, `window` objects, prompt text with variable references | 🟡 | skipped |
| `story_content/user.js`, `triggers.js` | Author scripts (never read) | 🟡 | a note names their presence |
