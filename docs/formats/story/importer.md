# The `.story` importer (`coursecraft-story`)

`coursecraft-story` (layer 3, wasm-safe) reads a `.story` project and returns a validated
`Course`, its media and an import report. It is the read half of a converter; the write half
(`.ccraft` → `.story`) is planned (phases K5–K6 in the [knowledge roadmap](knowledge-roadmap.md)).

Where it is used:

- **Editor:** File › Open accepts `.story` next to `.ccraft` and `.json`, and a dropped `.story`
  opens the same way. The project opens as a new, unsaved course: Save asks where to write the
  `.ccraft`, and the import report shows what was left out.
- **CLI:** `coursecraft-cli import-story <project.story> -o out.ccraft` (or `-o folder/`) writes the
  project and prints one line per note plus a summary.
- **Library:** `coursecraft_story::import_story(bytes, fallback_title)`.

It is built on the Craft suite's file-format crates: `craft-opc` (bounded ZIP/OPC reading),
`craft-xml` (bounded XML, local names) and `craft-drawingml` (colours and colour transforms).

## Safety

The file is hostile input. The package is opened with entry, part-size and total-size limits
(oversized parts are skipped, not inflated), every XML part and every escaped inner document is
parsed with craft-xml's depth, node and attribute limits, slides and objects per surface are
capped, and no input-derived index is used without a bounds check. Paths from the author's
machine, user names and publish credentials stored in the project are never read into the course.

As a last safety net the course is validated, and any trigger, condition, state, path, object,
layer or question the validator refuses is removed and reported ("items removed after
validation"), so an unusual project still opens.

## Mapping

The [catalog](catalog/README.md) gives the status of every element, attribute and enum value; this
table is the overview.

| `.story` | `course.json` | Notes |
|---|---|---|
| core properties title | `title` | falls back to the file name |
| project setting 15 (`sz`) | `slide_size` | slide units are pixels; kept 1:1 |
| `varLst/var[type=user]` | `variables` | names made safe (`[A-Za-z0-9_-]`, unique); built-ins map to CourseCraft built-ins where one exists (full list in `story-part.md`; `Project.Progress` → `Course.Progress`, `Menu.Progress` → `Menu.Progress`, `Slide.ElapsedTime` → `Slide.TimeSpentMs`, `Scene.SlideNumber` → `Scene.SlideNumber`, `Project.SceneNumber` → `Scene.Number`, a quiz's `ScorePoints` / `ScorePercent` → `Course.ScorePoints` / `Course.ScorePercent`, its `PassPercent` / `PassPoints` → `Quiz.PassingPercent` / `Quiz.PassingPoints`, …), and `%Name%` references in text follow the new names; the master's and layout's triggers go on the CourseCraft master made from the layout, which runs them on every slide that uses it, before the slide's own; a slide object linked to a layout placeholder (`ph@g`) takes the alignment it leaves `not` from it; a `ph@g` that names no placeholder of its layout falls back to the layout's only placeholder of the same `ph@type` (a title linked to a GUID no layout has keeps its box) |
| `toc/deleted/tocSlideEntry@refG` | `hide_from_menu` | slides taken out of the player menu still play in order |
| `sceneLst/scene` › `sldIdLst` | `scenes[].slides` in order | slide ids `slide1…` in play order |
| slide `name`, `tmProps@min`, `note`, `trans`, `bg/solidFill`, `bg/gradFill` | `title`, `duration_ms`, `notes`, `transition`, `background`, `background_fill` | a gradient → `background_fill` with its first stop as `background`; no slide fill: the layout's `bg/solidFill` or `bg/gradFill`, else the master's (a CourseCraft master made from them carries the same); layout found by `internalG` (or `g`). A slide's `bg/picFill` becomes a locked slide-sized picture rectangle under every object, with `opacity` 1 − `@trans`/100 (`@tile` repeats it) |
| `textBox`, `ph`, `feedbackTextBox`, `intrTitleTextBox` | `text` | a text box with a visible fill or an outline in `bG` draws a box behind its text, so it becomes a `rectangle` `shape` carrying the text (a `solidFill` whose `clr` is empty, `<clr />`, is the theme's `accent1`, as published; a text box whose `bG` sets no fill takes its layout placeholder's), top-aligned unless `vertAlign` says otherwise; text linked to a layout placeholder takes the placeholder's look (its sample text style, then its `defaults` font, size and `foreClr`) wherever its own text sets none, whether it is kept only as `plain` or as a document without formatting; a feedback text box the author never moved or resized (`@state` bits `0x100` and `0x200` clear) sits where the master placeholder of the same kind of its layer's layout sits, else at its own `loc`, and takes that look too, and a title still holding the player's English default shows the player's string for it in the course language; rich text → style, runs and paragraphs (bullets, numbering, spacing, letter spacing, alignment); points become slide px (× 4/3). Line spacing comes from the paragraph's `LineSpacingRule` / `LineSpacing`, else its master text style's `lsRule` / `lineSp`: `Multiple` counts twentieths of a line (`Single` rows carry 20), `Exactly` and `AtLeast` are points (scaled like font sizes), kept as the paragraph's `line_height` (`exactly` / `at_least`) in slide px. Space before and after come from the paragraph, else its master text style; the space before a text's first paragraph and after its last are left out, as the published player draws them. In a text box or placeholder, a break that ends a paragraph's last span is the paragraph's end, not an empty line. A last span holding only the break draws an empty line when it is the paragraph's only text, or when it has a `Style` of its own and the text before it does not already end in a break; a bare one (no `Style`) after text, or one after a break (which draws the empty line itself), is only the paragraph's end. In a drawn shape such a break draws an empty line when its paragraph names neither a text style (`StyleKey`) nor a line rule (`LineSpacingRule`); a paragraph that names either ends like a text box's. Each line a break starts inside a paragraph is a model paragraph with the same look; the paragraph's space before stays on its first line and its space after on its last, and lines after the first carry no list marker. A drawn shape's text takes Normal Text's space before and after but not its line spacing, which stays single; text boxes and placeholders take both. The per-paragraph `parLst` documents win over `text`, read in text order (`p@start`, the list is not always in that order) without each paragraph's own trailing break; padding comes from `bounds` (from the swapped side in a mirrored object; a side up to 4 px past the box counts as 0), except a right or bottom side left from before the object was resized: when the left (top) side still equals `textMargin` plus `margins` and the far side does not, the far side takes `textMargin` plus `margins` too; objects with only `text` get the project's measured size ratio between the two, or, when no object has both, slide width ÷ 960 (never below 1) in a project with `UseNewFontScaling="true"`. A paragraph starts from its master text style (`StyleKey` `H1`…`H4`, else Normal Text `P`): font, size (as written, unscaled), colour, weight and alignment; a text box is linked to the CourseCraft built-in style of its first paragraph (`normal`, `h1`…`h4`). `wrap="false"`, and `wrap="none"` without `autoFit="resize"`, keep lines unwrapped, except in a question's title box, which always wraps; a paragraph with neither a `Justification` nor a `StyleKey` of its own takes its layout placeholder's sample-text alignment (a section title in a centred body placeholder centres); text is read from `text`, and from `fmtText` only when there is no `text`: a blank `text` beside a stale `fmtText` (an old label) draws no text, as published; `autoFit="def"` takes its layout placeholder's, so a box linked to a placeholder set to resize wraps |
| `rect`, `roundRect`, `oval`, `triangle`, `star`, `minus`, `snipSingleCorner`, `snipSameSideCorner`, `snipDiagCorner`, … | `shape` | element name → DrawingML preset → `shape_kind_for_ooxml`; a `loc` with swapped sides sets `flip_h` / `flip_v` (shapes, pictures and paths; the text stays upright); 🟡 Storyline mirrors in the object's own axes before `rot`, the model after, so with one mirror the rotation becomes `360 − rot`; 🟡 a `bG` with a line (`solidLine`, `gradLine`) or `noLine` and no fill element draws unfilled, as published (no `bG` at all keeps the accent fill); `prstGeom` › same-name child: `@corner` (one corner), `@l` / `@r` (the two diagonals, or the larger for a same-side pair) → `adjust`; `prstGeom › blockArc`: `@radius` (the band's thickness as a fraction of the shorter side), `@angle1` / `@angle2` (start and end in degrees clockwise from the right, swept clockwise; an end at or before the start goes on past a full turn) → `adjust` (thickness, start, end in radians), the arc's ellipse filling the box; `prstGeom › …Callout › v` (`x`, `y` fractions of the frame, the tip may lie outside it) → `adjust` (a rectangular, rounded or oval callout's tail tip); `bG/shdw` with `preset@mode` `off…` → `shadow` (`@dist` along `@angle`, `@blur`, the `clr` with its `alpha`; the published player casts it in slide space, so the offset is turned back through the object's rotation and flips); solid fill, gradient (`gradFill` → `fill_style` `linear`: stops `pos`/100 sorted, thinned to 10 keeping the first and last, `@angle` as is with unset → 90, `fill` the first stop; a `@type` other than `lin` is drawn linear and reported; a state copy's gradient → the state's `fill_style`, a solid state over a gradient base sets `clear_fill_style`), picture fill, outline (a gradient line uses its first stop; `lineStyle@dash` `sqDot` and `rndDot` → `dot`, `dash` → `dash`, other values solid), text; colour transforms beside the colour inside `clr` (such as `alpha`) apply too; `grad@val` beside or inside a scheme colour picks a gallery variant (6–10 → the picker's five shades from top to bottom by the Office rules: black lighter 50/35/25/15/5 %, white darker 5/15/25/35/50 %, very dark lighter 90/75/50/25/10 %, very light darker 10/25/50/75/90 %, others lighter 80/60/40 %, darker 25/50 %; other values keep the colour), as does a rich-text scheme name's suffix (`dk1,07`); `rndC` corners → `adjust`; `vertAlign` `t` / `m` / `b` → text `valign` top / middle / bottom, middle when it is missing; text that sets no alignment of its own takes `horzAlign` (`l`, `c`, `r`), centred when that is unset (`not`), and text that sets no colour takes the shape's `bG › foreClr` (not on buttons, nor on a text box drawn as a box) |
| `btn`, `btnPh`, `feedBackBtn`, `rsltBtn` | `shape` (`rounded_rectangle`) with centred text | 🟡 text whose size is set nowhere (run, style, placeholder) is 11 pt (14.7 px), as published |
| `line`, `arrow` | `path` (two points) | from the `loc`'s first corner to its second (a `loc` with swapped sides flips it); `bG › solidLine` and `lineStyle@w` / `@dash` → `outline`; `lineStyle › arrow › begin@type` / `end@type` → `start_end` / `end_end` (`triangle`, `stealth` → `arrow`; `arrow`, `open` → `open_arrow`; `diamond`; `oval` → `dot`); the head size (`@sz`, `arrow@scale`) is not kept |
| `origOvalCallout` without text | closed `path` (speech bubble) | 🟡 the ellipse fills the `loc`; the pointer runs to `prstGeom › legacyOvalCallout › v` (`x`, `y` fractions of the `loc`, outside it for a pointer) and leaves the ellipse about 11° either side of its direction; the frame grows to hold the pointer and moves so `rot` still turns it about the `loc`'s centre. With text it is a `callout_oval` shape |
| `clkAreaRect` | transparent `rectangle` | still takes clicks |
| `clkAreaOval` | transparent `ellipse` | still takes clicks |
| `importedVector` | `bezier` `path` with `subpaths`, even-odd fill | GDI+ figures kept as cubic Bézier chains (a line repeats its ends as controls), so the renderer samples the curves at the size it draws them; the curves' bounds fill the frame; a figure past 2000 points is sampled down to lines (keeping its last end); a `freeForm` drawn as straight `pts` past 2000 points is thinned evenly to 2000, keeping both ends |
| `freeForm` with `pts › pt@x,y` (no `points`) | `path` of straight segments | 🟡 `x`, `y` are fractions of the `loc`, clamped to 0–1, at least two points; a fill closes it; `lineStyle@join="rnd"` → round joins (as on every outline) |
| `pic`, `char`, `svgimage` | `image` | file through the media library hash; alt text kept, except alt text that is only a file path (it names a machine and its user). EMF and WMF clip art becomes an SVG that keeps its vectors (`coursecraft_media::metafile_to_svg`); records it cannot play and characters no font draws are reported. A state whose copy shows another picture (a Hover in another colour, a grey Visited) keeps that picture as the state's `src`. `crop › rect@l,t,r,b` (pixels of the original picture) → `crop` as fractions of the stored file's size (read from its header, `coursecraft_media::picture_size`), only when the rectangle fits the file within 1.5 px and is smaller than it; otherwise the stored file is already the cropped copy and there is no crop. A negative `crop@scaleX` / `@scaleY` sets `flip_h` / `flip_v`. `stretch` is set: Storyline stretches a picture to its `loc` whatever the file's proportions |
| `sound`, `tts`, `aisound` | `audio` (autoplay, volume) | the caption file named by `sndProps@ccG` (`ttsPrps@daccG` for `tts`; `vidProps@ccG` on a `video`) is copied into the media and set as `captions`; a body in SRT form is converted to WebVTT, a file that is neither is reported and not copied; `sndProps@advMode="user"` starts the audio only from a trigger (`autoplay` false) and drops its bar end (`timing.end_ms`), so the clip plays to its own end however late the trigger runs, as in Storyline (the bar is only as long as the clip, and a window end would stop it when the slide clock got there); any other value plays it when its timeline start is reached and keeps the bar |
| `video` | `video` (autoplay) | `stretch` is set: Storyline stretches a video to its `loc` |
| `textEntry`, `slider`, `dial` | `text_entry`, `slider`, `dial` | bound to the converted variable |
| `checkBox` | clear `rectangle` `shape` (the label) + `rectangle` `shape` (the box), in an interactive group | the label takes the text (padded by its Normal copy's `bounds`, in every state) and the states; the box sits 3 px (at 960 wide) from the left, 15 px square, vertically centred, filled and outlined from the Normal copy's `btnBg` (`solidFill`, `solidLine`, `lineStyle@w`), and its `selected` state draws a `check_mark` extra in the `foreClr` colour. A click on either toggles `normal` ⇄ `selected` for both. A check box already in a group keeps no box and is reported |
| `radio` without `parentG` (placed on the slide, as in a freeform question) | the same pair as `checkBox`, with an `ellipse` box | the `selected` state draws an `ellipse` dot (half the circle) in the `foreClr` colour; a ring left at `lineStyle w="0"` (or unset) is the player's default ring, 2.25 px at a slide 960 px wide (3 px at 1280); a click on one radio button returns the others of its button set (same `grpId`, same layer) to `normal`, by one `change_state` click trigger per pair (the first 64 buttons of a set only, at most 4,096 such triggers a slide, so long or many sets cannot multiply triggers) |
| `table` › `table` › `columns`, `rows` › `tableRow` › `cells` › `tableCell` | `table` | column widths and row heights become fractions; every cell already stores the look `headerRow` and `bandedRows` gave it, so `headerRow="true"` → `header_row` with `plain_header` (the header row keeps its meaning for screen readers, without the default bold text and accent wash the player does not draw) and `bandedRows` is left out (it means nothing without a style); each cell keeps its rich text, spans, and its `style`: `background/fillColor` → `fill` (an empty `fillColor` is no fill, `#00000000`), the four `*Border` edges (`weight`, `dashType`, `themeColor`) → `borders` (`dashType="Custom"` draws nothing in the player and is left out, as is an edge whose colour holds only an `alpha`), `margins` → `margins`, `verticalAlign` → `valign`. Cells covered by a merge are kept empty. A grid past 50 rows or columns or 2500 cells is reported and left out |
| `group` | `groups` record and `group` on members | objects in drawing order: the group tree, each level by `zOrder`. An outermost group becomes one group record that plays its own entrance and exit as one, as the published player does; groups inside it stand for that record (CourseCraft groups do not nest) and their animations play on members without their own. Members keep their own start: the published player shows a group with its first member, and the group's own timing context is not kept up to date. A group record goes with the slide or layer whose objects use it. A group with a click or hover trigger becomes an interactive group, on a master as on a slide: its triggers fire on the group, its members show their Hover state together, and a click turns them Visited. A button group holding anything but drawn objects stays plain and its triggers are reported |
| master objects, then layout objects (not `ph`, `btnPh`); (M88: CourseCraft masters can now hold layouts, and `.story` import still makes one flat master per layout used, with the story master's and the layout's objects and triggers together in the order above. This draws and plays the same as a parent with a layout, and the per-slide scene-jump copies and the layers that draw another layout's objects depend on the merged form, so the story layout link is not mapped to a parent-and-layout pair yet.) master and layout `trigLst` | `masters` (one per layout used, made when something of the layout or its master is the same on every slide) and `slide.master`; per-slide copies for scene jumps | every object and group stays on the master with its entrance, exit, timing, states, motion paths and media, and interactive groups (a layout's Back and Next buttons) too. The master's triggers are the master's own, then the layout's, then those its objects own (all `timeline_starts` and the like run on every slide that uses the master, before the slide's own, as in Storyline). A trigger that jumps to the next or previous scene (`jumpToScene` with no `scene@jumpG`) means a different slide on each slide, so it is converted for each slide made from the layout and goes on that slide before its own triggers, as do the object that owns it (a Next Scene button, with its interactive group) and every master trigger that names that object; on a scene's last slide a Next-button trigger to the next scene is the player's own Next, elsewhere it is reported, slide by slide. These copies are bounded: a layout whose copies would pass `MAX_PER_SLIDE_MASTER_COPIES` (100 000 objects, groups and triggers counted once per slide) keeps its objects on the master and reports its scene jumps, and a slide already at the object limit gets no copies (reported). A master has no layers or question, so a master trigger that names a layer (`showSubSlide`, `hideSubSlide`, a layer timeline), a slide's object or a choice is reported (as left out on every slide made from the layout) and left out. Master ids start with `m` (`mobj…`, `mgroup…`), so they never meet a slide's ids |
| `stateLst` | `states` | a Normal copy gives the base fill, outline and text (its `noLine` removes the base outline); other states keep the fill, outline, text, text style and runs that differ (a state's `noFill` makes the fill transparent and clears any fill style, its `noLine` clears the outline); a copy the object's size takes its text padding from its own `bounds` (the object's can be stale), a copy of another size keeps the object's padding, even when the object's own `bounds` are stale (a hover or selected text box never shrinks to an old size); a copy whose formatted text is empty (`plain` empty too; a blank `text` element counts as that empty text even beside a stale `fmtText`, which counts only where there is no `text`) clears the text in that state; vector shapes (`importedVector`, `freeForm`) another state draws after its copy (a tick on a visited button) become that state's `extras` (their ids come from the state name, with each character other than a letter, digit, `_` or `-` as `-`), placed from the copy's corner and not scaled, since they follow the object's size where the copy's is stale, unless the Normal copy draws shapes of its own (below); a copy that keeps its text only as `plain` keeps the base text look (the player draws it with the Normal formatting); at most 32. Shapes a Normal state draws after its copy (an icon in a button) become objects on top of the object, joined to it by an interactive group; the same shape in another state gives the icon's fill there. A `group` among a state's shapes only binds its members, which are listed beside it, so it is left out and the shapes of each state line up whatever place each state stores it in. Master objects with icons keep their group on the master |
| `initState`, `state` bit `0x20` | `initial_state`, `editor_hidden` | a known state name; an object hidden on the timeline (`0x20`) gets the timeline eye off (`editor_hidden`) and starts `hidden` |
| `animEffect › entr / exit` | `entrance` / `exit` | `fade` (🟡 a `fade` with a side in `dir`, `l`/`r`/`t`/`b` or a corner, → `fly_in` from that side with `ease_out`: the published player moves it in from off the slide while it fades), `fly`→`fly_in`, `float`→`rise`, `growShrink`→`grow`, `wipe` (side from `wd`), `shpMask`→`shape`, `split`, `wheel` (`amt` → `spokes`: one 1, two 2, three 3, four 4, eight 8), `growShrink` and `wheel` with a side in `dir` (`l`/`r`/`t`/`b`) keep it as `from` with `ease_out` (the published player also moves them in from off the slide on that side), `zoom`, `spin`, `spinGrow`→`spin_grow` (`amt` → `turn`: quarter 90°, half 180°, full 360°, two 720°), `swivel`, `bounce`; others play as fade. An entrance by paragraph (`lvl="txt1"`) imports as `sequence: by_paragraph`, with each paragraph's own start (`parLst › p › tmCtxLst › paraTmCtx@start`, reading order) as `paragraph_starts_ms` when the paragraphs were moved apart. An object whose own `animEffect` is empty plays its layout placeholder's entrance and exit. A reversed path started with its object (the object's own trigger, its group's, or the slide's for an object starting at 0) becomes Float & peek in (`float_peek`, wipe) or Float in (`float`, fade), `distance` the path's length; on a group it becomes the group's entrance, other paths on a group are reported. A folded entrance keeps playing by paragraph with each paragraph's own start (the published player fades and moves every paragraph in from its start); a wipe whose paragraphs have starts of their own keeps the path instead (it moves the whole object in while each paragraph wipes in at its own time) |
| `linePath` | `motion_paths` on the moved object | two-point path; `loc` holds its ends measured from the object's place, from `l`,`t` to `r`,`b` (a path whose `r`,`b` is zero brings the object back to its place), and a reversed path runs the other way; with `relativeStart` only the length counts; `relativeStart`, `orientShape`, `autoReverse` map as for the other paths below (an absolute path is placed at the object's frame origin), and a path that comes back never folds into the entrance |
| `customPath`, `turnPath`, `shapePath` | `motion_paths` on the moved object | anchors relative to the first, from `loc`: `customPath` `pts` (fractions of `loc`, at most 10 000 read, 100 kept evenly with the ends) as a smooth curve (`pathType` `curve`: Catmull-Rom, tension ½, as Bézier `controls`) or a polyline; `turnPath` one quarter-ellipse curve from (`l`, `t`) to (`r`, `b`), leaving horizontally for `dir` `d`/`u` and vertically for `l`/`r`; `shapePath` `cir` a circle of four curves clockwise from the top centre. `orientShape`, `reverse`, `autoReverse` → `orient`, `reverse`, `auto_reverse`; `relativeStart="false"` → `relative: false`, the points placed at the object's frame origin plus each offset. `arcPath`, other `shapeType`s and paths with `@rot` set are reported |
| `sldLayerLst/sldLayer`, `feedBackLayer` | `layers` | `modal` → prevent base clicks, `pause` → pause base, `hideEnd`, `stop="false"` → the other layers stay shown (`hide_other_layers` false); a layer on a layout other than the slide's draws that layout's own objects (not its placeholders) under its own, and its text takes that layout's placeholders. A feedback layer without a name takes its `defaultName` (Correct, Incorrect, …). 🟡 A layer on its own layout also draws that layout's master objects (a feedback master's box and badge) first, and a see-through master `bg › solidFill` (the feedback master's white at 71 %) becomes a locked full-slide rectangle under them, unless the layer or the layout has a `bg` of its own (`noFill` too). A layout with `showMasterSp="true"` (the feedback master's Blank layout) draws none of the master's objects on its layers, as published |
| `trigLst/trig` | `triggers` on the base layer or the layer that owns them | see below; a `trig` with `type="internal"` (`fakeTrigger`, a jump to the next slide on start on every quiz slide) is the editor's own and is left out, as the player never runs it; `OnAnimationComplete` whose `animationG` names an emphasis animation (`emphAnims`) is reported and left out, as the runtime has no emphasis-complete event; a results slide's quiz triggers (`submitQuizTrig`, `reviewQuizTrig`, `resetQuizTrig`, `gotoFirstInQuizTrig`) import the same way |
| `quizMgr/bankLst/scene` | `banks` | one bank per bank with questions, titled by its name, else its description; bank slides convert like scene slides, and a bank slide without a question is left out and reported |
| `bankSld` | scene slide with `draw` | `bankG` → `draw.bank`; `incCnt` → `draw.count` (-1 draws the whole bank; never more than the bank has left) |
| `quizMgr/quizLst/quiz` | `quiz`, `tracking` | the quiz whose results slide (`resultSldG`) was imported: `passScore` → `quiz.passing_percent`; `quizMgr@trackMode` `Results` → `tracking.quiz` on that slide, `Slides` → `tracking.slides_viewed` (100 percent → all slides, a count → at least that many) |
| `multiChoiceIntr`, `multiRespIntr`, `trueFalseIntr` + `radio` (or `checkBox`) | `question` (`multiple_choice` / `multiple_response` / `true_false`) | the player draws the choices inside the question's `loc` (`frame`), top to bottom as the radios sit (`loc@t`; `childLst` order only breaks ties, since a true/false question lists False first); the prompt box (`titleBoxG`, an `intrTitleTextBox` or other text) stays on the slide in its own style as `prompt_object`; choice text comes from the radio (its `text` where present, even a blank document, never a stale `fmtText` beside it), else from the radio its Normal state draws; correct by flag or by points; the rows show from the first radio's start (`timing`) with the list's entrance, else its layout placeholder's (`ph@subType="Interaction"`); with `feedbk="choice"` each radio's `scoreData@feedBkG` layer becomes its choice's `feedback_layer`; an `OnStateChange` trigger watching the radios become Selected, or a radio's own `OnClick` trigger (one that enables Submit, say), becomes `choice_selected`. A `titleBoxG` that names no object leaves the prompt blank, so the rows start at the top of the frame. When the project's quiz lists no questions and has one results slide, questions in other scenes import as `practice` (self-checks that add nothing to the score) |
| `dragDropIntr` | `question` (`drag_drop`) | each `choices/intrFreeChoice` names a drag item (`shpG`) and its correct target (`matchShpG`), base-layer objects that draw themselves, so the prompt is empty; at most 20 items; the targets in order are `drop_targets`; `dragDrop@snapTarget="false"` clears `snap_to_center`, `@onlyOne="false"` clears `one_per_target`, `@delay="true"` sets `drop_states_on_submit`. The items' Drop Correct and Drop Incorrect states become `drop_correct` and `drop_incorrect`, which the player sets. Each item's `OnDrop` trigger becomes one `dropped_on` trigger per target in its `shape › dropLst` (the first 64). An item whose `matchShpG` is empty or names no object on the slide is a distractor (no `target`). An item or target that is on the slide but was not imported, or an object that is both, leaves the question out, reported. Not read yet: `@returnStart`, `@returnMode`, `@revealDrag`, `@snapLoc` (items snap to the target's centre) |
| `freePickOneIntr`, `freePickManyIntr` | `question` (`freeform`) | the choices are slide objects (radio buttons, check boxes) listed in `choices/intrFreeChoice` by `shpG`; `correct_when` requires each choice marked `scoringData@correct` to be `selected` and, for pick many, each other choice not to be. The objects draw themselves, so the prompt is empty. A correct choice that was not imported leaves the question out, reported. 🟡 `intrProps@feedbk="choice"` (feedback by choice): each choice's `scoringData@feedBkG` layer → `object_feedback` `{object, layer}`, shown on submit for the selected choice |
| `whichWordIntr` + `wordBankItem` | `question` (`word_bank`) | 🟡 from public notes, to verify (as every row down to `rankingDrapDropIntr`): a one-blank word bank whose sentence is the prompt with the first word in the slide's order (`{word}`) as the blank, and the other words as distractors |
| `matchDragDropIntr` + `matchDragDropItem` › `matchDropArea`, `matchDragItem` | `question` (`matching`) | one pair per row, top to bottom: the drop area's words left, the drag item's right |
| `matchDropDownIntr` + `intrLabelDropDown`, `comboMatch` | `question` (`matching`) | labels top to bottom, paired with the lists in the slide's order |
| `seqDragDropIntr` + `seqDragDropItem`, `seqDropDownIntr` + `comboSeq` | `question` (`sequence`) | the items top to bottom are the right order |
| `textEntryIntr`, `numericIntr` | `question` (`fill_in` / `numeric`) | fill-in: `choices/intrFreeChoice` words → `accepted`; `@case` → `case_sensitive`. Numeric: "equal to" (`@compType="eq"`) `@numA` and "between" (`@compType="btwn"`) `@numA`–`@numB` become `numeric_answers`; any other comparison is reported and left out; without answers it is a `short_answer`, reported |
| `shortAnswerIntr`, `howManyIntr` | `question` (`short_answer`, or `essay` when the entry box has `@multi`) | ungraded |
| `hotSpotIntr` + `clkArea…`, `freeHotSpotIntr` | `question` (`hotspot`) | form: the click areas are the regions (`clkAreaOval` an ellipse), `scoreData@correct`; freeform: each `intrFreeChoice@shpG` object's frame is a region and the objects stay; `hotspot_image` is the largest base-layer picture under the first correct region; one marker, any correct region |
| `freeTextEntryIntr` | `question` (`freeform`) | correct when the variable of the `textEntry` named by `@textEntryG` equals one of the `intrFreeChoice` answers (`eq_ignore_case` unless `@case`) |
| `pickOneIntr` | `question` (`likert`) | the choices, ungraded |
| `pickManyIntr` | `question` (`multiple_response`, `practice`) | no ungraded pick-many kind: every choice correct, adds nothing to the score |
| `likertIntr` + `likertStatement`, `likert…` | `question` (`likert`) | the prompt (else the first statement) on the scale read left to right; several statements keep the first, reported |
| `rankingDrapDropIntr` | `question` (`sequence`, `practice`) | the items top to bottom, adds nothing to the score |
| `intrProps@thankFbG` (survey kinds) | `correct_layer` (and `incorrect_layer` when practice) | when the question names no other |
| `intrProps` (all question kinds) | `points`, `attempts`, feedback layers | `corPts` → `points`; `attempts` `two`/`three`/a number (1–10), `unlimited` → 0; `corFbG`, `incFbG`, `tryFbG` → `correct_layer`, `incorrect_layer`, `try_again_layer`. A GUID that names no layer (left from an older copy of the slide) stands for the one layer whose `defaultName` or name is Correct, Incorrect or Try Again, for the question and for triggers |

### Triggers

Events: click, hover, timeline starts / ends / reaches a time, variable changes (also slider
moves and dial turns, through the input's variable), media ends, state changes, animation
completes. Actions: jump to slide (by target, or next / previous), show / hide layer, change
state, set variable (assign, add, subtract, multiply, divide, toggle; from a value or a variable),
move on path, play / pause / stop media, pause / resume timeline, submit question, exit course, restart course,
complete course, submit results, retry quiz, review quiz, jump to scene (its first slide; to the next scene when none is named), open URL, run JavaScript. Conditions: AND / OR groups, value and
variable comparisons (including between and ignore-case), and object-state tests.

A state change that watches several objects becomes one trigger per object. With
`stateInclude="all"` each also requires the other objects to be in the state already, so the action
runs when the last one gets there; with `any`, any of them runs it. An object the importer joined to
an interactive group (state icons, check boxes, radio buttons) is watched through its group, which holds the state.
A watched GUID found nowhere in the slide's document names an object deleted from the slide and is
left out, so the objects still there decide; one that exists but was not imported drops the trigger
with a note.

Pause and resume timeline keep the timeline they name (`other@pauseG` / `other@resumeG`): the slide's
own GUID becomes `timeline: "slide"`, so a popup layer's Continue button resumes the slide and its
video; a layer's GUID becomes `timeline: {"layer": id}`; anything else keeps the owner's timeline.

The player's own Prev / Next / Submit buttons need no trigger: a `jumpToSlide` on the Next or
Prev button event, a `jumpToScene` to the next scene on the Next button of a scene's last slide, or a
slide click with a player-frame button reference that submits the question, is dropped silently. Any
other action on the player's Submit button becomes a `submit` trigger. The project's own Submit label
becomes the course's `submit` text label.

### Fonts

The importer keeps each text's font name as written. The desktop app and the CLI then run
`coursecraft_open_fonts::attach`: every family the course uses that is neither Inter, Open Sans,
already a course font nor installed gets open-licence faces under that name, either the open
family of that name or its stand-in (`Calibri` → Carlito, `Century Gothic` → Montserrat, …), in
`media/fonts/<slug>/` with the family's `OFL.txt`. The report (`ImportReport.fonts`) adds the
Fonts lines to `summary_text`:

- `Fonts: Calibri stands in as Carlito, Century Gothic as Montserrat (open-licence fonts, added under the names the file uses).`
- `Open-licence fonts added: Lato.` (an open family under its own name)
- `No open font stands in for: Brush Script MT (shown as Inter).`
- `The browser build has no open fonts: … are shown as Inter. Import in the desktop app or the command line to add them.`
- `No room for more fonts (100 faces): ….`

## What is left out (and reported)

- Freeform shapes with curves (only straight `pts` are read), and object kinds not yet sampled.
- A slide, master, layout or theme part that is missing from the package or cannot be read:
  that part is left out (with its objects, for a master or layout), and the report says so.
- Arc motion paths, shape paths other than a circle, rotated paths; gradient outlines (the first stop is used); cue points; player settings; opacity. The `restartProject` action's confirmation has no option in CourseCraft yet.
- Drag-and-drop questions whose items or targets were not imported (their visible objects stay
  on the slide).
- Form questions whose parts were not found (their parts are left out with them), numeric
  answers that are ranges or comparisons, Likert statements after the first.
- Events: drop, intersect, leaves slide, slide-level clicks. Actions: seek timeline, opening
  local files, lightbox slides. YouTube and Vimeo videos (no sample).

Each gap has a row in the [knowledge roadmap](knowledge-roadmap.md).

## Code layout

Every part is read into the typed [model](model.md), then one transformer per structure turns it
into course JSON. The modules under `crates/story/src/import/` follow the
[catalog](catalog/README.md) pages, so a row's import status points at the module that reads it:

| Module | Catalog page | Reads |
|---|---|---|
| `package.rs` | package | The container, the main part, the authoring version, the title |
| `project.rs` | project | Slide size, variables, media library, scenes, question banks |
| `masters.rs` | masters | Master palettes, fonts, backgrounds and objects |
| `slides.rs` | slides | Slides, layers, transitions, notes |
| `objects.rs` | objects | Slide objects of every kind, frames, fills, outlines, media, inputs, vectors |
| `states.rs` | states | Object states |
| `checkbox.rs` | objects | Check boxes: the label, the box beside it and their group |
| `timeline.rs` | timeline | Object timing, entrance and exit effects, motion paths |
| `text.rs` | text | Rich text documents and notes |
| `triggers.rs` | triggers | Triggers, events, actions, conditions |
| `questions.rs` | questions | Multiple choice and multiple response questions |
| `forms.rs` | questions | The other question kinds, from public notes, to verify ([README](README.md), rule 7) |

`mod.rs` is the pipeline, `context.rs` the import-wide state (variables, slide ids, media files),
`colors.rs` the colour model. A transformer reads typed fields where it knows the element
(`Trig`, `Data`, `TrigCond`, `Var`, `IntrProps`, `Loc`…). Where one piece of code handles a family
of elements alike (every kind of slide object, every effect, `sld` and `bankSld`, `sldLayer` and
`feedBackLayer`, span styles), it reads attributes by name through `import/values.rs`, which reads
values the same way as the model's value types.

The core properties part is the one exception: no sample carries it, so the census and the model
do not know it, and the title is read from its raw XML.

## Testing

- Unit tests build small packages in code from these notes (`crates/story/src/tests.rs`); no
  sample project is ever committed.
- `crates/story/tests/corpus.rs` imports every `.story` in a local folder and checks each course
  validates. It is ignored by default:

```sh
STORY_CORPUS=/path/to/samples cargo test -p coursecraft-story --test corpus -- --ignored --nocapture
```

- `cargo xtask story-import` proves a refactor does not change the output. Write a snapshot of
  every sample's import (course, report, media fingerprints) to a folder outside the repository
  before the change, and compare after it; the comparison prints project numbers and JSON paths
  only, never values or file names:

```sh
cargo xtask story-import /path/to/samples --write /tmp/story-before
cargo xtask story-import /path/to/samples --compare /tmp/story-before
```
