# Slides, layers and objects

Slide parts (`story/slides/*.xml`), masters (`story/slideMasters/*.xml`) and layouts
(`story/slideLayouts/*.xml`) share one vocabulary: a *surface* with a timeline, a background, a
shape list and triggers. Objects inside reuse most of the same children.

## Root elements ✅

| Root | Part | Notes |
|---|---|---|
| `sld` | slide | the usual case, including question slides |
| `bankSld` | slide that draws questions from a bank | see `story-part.md` |
| `master` | slide master | adds `fonts`, `clrLst`, `layoutIdLst`, optional `textStyles` |
| `layout` | slide layout | feedback layouts also carry layer-style flags (`modal`, `pause`, `presentAs`) |

## Surface attributes (slide, layer, state, master, layout) 🟡

`g`, `verG`, `id` (small integer index within its parent), `name`, `role` (empty for content; for
masters and layouts: `Content`, `Feedback`, `Correct`, `Incorrect`, `TryAgain`, `Review`, `Blank`,
`ThankYou`…), `layoutG` (→ layout), `layoutType` (`Content`, `Quiz Questions`, `Quiz Review`),
`showMasterSp` (named for drawing master objects, but the published player draws the master's and the layout's objects on every slide made from the layout while it is `false` on the slide, the layout and the master ✅; a slide that hides them is not yet seen 🟡; a layer on a feedback master's Blank layout, the one layout set to `true`, publishes none of the master's objects 🟡), `resetMode` (`auto` = resume state on revisit 🟡), `state`
(a bit field ❓), `clrScheme`, `backVis`, `hideToc`, `advMode` (`user` = advance by user, ❓ `auto`),
`linkType`, `showInReview`, `includeInSlideCounts`, `useNextTrans`, `zoomTransDur`.

Masters and layouts add `internalG` (a stable id used by `story.xml/defmgs` 🟡), `copyG`,
`copyVersionG` and `useCnt` (how many slides use it). A slide's `layoutG` names its layout by the
layout's `internalG`, not its `g` ✅.

## Slide children, in saved order 🟡

`tmProps`, `tmCtxLst`, `sz`, `bg`, `shapeLst`, `sldLayerLst`, `trigLst`, `trans`, `note`,
`localizedNote`, `navData`, `panRect`, `panTime`, `propBag`, `thumb`, `szCalc`, `localizedName`.
Some are omitted when empty.

| Child | Reading | Status |
|---|---|---|
| `sz` | `0×0` on slides (inherit the project size from `story.xml` prop 15) | 🟡 |
| `bg` | background: line style + gradient/overlay fill (see "Fills"). With no `solidFill` the slide shows its layout's background, else its master's | 🟡 |
| `shapeLst` | the base layer's objects. Group members are stored as siblings naming their group in `parentG` (the group's `childLst` lists their GUIDs), and `zOrder` counts within the parent, so stored order is not drawing order: draw a walk of the group tree with each level sorted by `zOrder` (first = bottom) | ✅ |
| `sldLayerLst` | layers on this slide (`sldLayer`, or `feedBackLayer` on question slides) | ✅ |
| `trigLst` | slide-level triggers | ✅ |
| `trans` | slide transition: `trans@dur` (ISO 8601) and one child naming the kind (`none`, `fade` with `type` `smooth`/`thruBlack`, `push`, `cover`, `zoom`, … with `dir`) | ✅ |
| `note`, `localizedNote` | slide notes, translation slot | 🟡 |
| `navData` | player buttons on this slide: `prev`, `next`, `submit`, `menu`, `res`(ources), `glos`(sary), `notes`, `seek`(bar), `replay`, `play`, `search`, swipe gestures | 🟡 |
| `panRect`, `panTime` | zoom region and its timing | ❓ |
| `propBag` | key/value bag (`prop` › `key`, `val` › typed child) | 🟡 |
| `thumb` | thumbnail size (`sz`) | 🟡 |
| `szCalc` | how the slide scales on size change | ❓ |

## Geometry ✅

Units are **slide pixels**, origin top-left, as decimal numbers (fractions such as `140.026` are
common). Objects store `loc@l,t,r,b` (absolute rectangle on the
slide), `sldSz@w,h` (the slide size they were placed on) and `bounds@l,t,r,b` (the drawn box relative
to `loc`, inset for text and outlines 🟡). For text, `bounds` is the text area: `margins` plus
`textMargin`, where a `-1` `textMargin` is the default 10 px across and 5 px down ✅, so the
padding on each side is `bounds@l`, `bounds@t`, `w − bounds@r` and `h − bounds@b`. `bounds` is not always updated when the object is resized: a far side may still sit where the old size put it, while `textMargin` and `margins` give the right padding 🟡. `rot` is the rotation in degrees 🟡. Mapping to
`course.json`: `x = l`, `y = t`, `w = r − l`, `h = b − t`, scaled if the project size differs from
the CourseCraft course size.

## Sentinels ✅

Many numeric fields are always written, with an out-of-band value for "not set / inherit":
`-1`, `-2147483648` (`i32::MIN`), `±3.4028235E+38` (`f32::MAX`), `NaN`, and the nil GUID. A reader
must treat these as "absent", not as huge numbers, and must parse floats in the invariant culture
(dot decimal, `E` exponent).

## Objects (`shapeLst/*`)

The element name is the object kind; `typeName` refines it (empty for most).

| Element | Reading | Status |
|---|---|---|
| `textBox` | text box | ✅ |
| `ph` | placeholder (on masters, layouts and slides); `ph@type` = `title`, `body`, `text`, `cstm`, with `subType`. A layout's placeholders are not drawn on its slides ✅ | 🟡 |
| `btn`, `btnPh` | button; button placeholder | ✅ |
| `rect`, `roundRect`, `oval`, `line`, `freeForm`, `checkMark`, `multiply`, … | preset shapes; geometry in `prstGeom` › `<preset name>`; a `freeForm` may instead carry `pts › pt@x,y` (fractions of `loc`, straight segments) | 🟡 |
| more presets | `triangle`, `star`, `pie`, `arc`, `chevron`, `pentagonArrow`, `parallelogram`, `trapezoid`, `rectCallout`, `roundRectCallout`, `origRoundRectCallout`, … (the element name is the preset) | 🟡 |
| `importedVector` | vector graphic (an icon when `typeName="Icon"`): `points/point@x,y` and a base64 `types` byte per point, GDI+ path style (0 starts a figure, 1 line, 3 cubic Bézier in threes, flag 0x80 closes the figure); points are in their own space and fill the object's frame | ✅ |
| `group` | group record: members are **siblings** in the same `shapeLst`, carry `parentG` → the group and keep absolute `loc`; the group lists them in `childLst › g` | ✅ |
| `pic` | picture: `assetG` → media library, `alt`, `picFormat` (crop `sourceRect`, tile, brightness, contrast, recolour), `blend` | ✅ |
| `char` | illustrated or photo character: a picture whose `assetG` points at the pose image; poses and expressions are states | 🟡 |
| `sound`, `tts`, `aisound` | audio object (`tts` = generated from text, `aisound` = voiceover generated with the AI voices, same shape plus `ttsPrps@st`); `assetG` → `audio` entry; `sndProps@volume,mute,loop,playAll,advMode` (`advMode="user"`: starts only from a trigger, `auto`: plays on the timeline 🟡); usually placed off the slide (negative `loc`) | ✅ |
| `video` | video object; `assetG` → `video` entry (MP4, with `userState@w,h`) | 🟡 |
| `table` | table: `prstGeom/tableShapeRenderer`, inner `table@bandedRows,headerRow` › `columns/tableColumn@width` and `rows/tableRow@height` › `cells/tableCell` (`text` document, `rowSpan`, `columnSpan`, `horizontalMerge`, `verticalMerge`) with a `style` holding `background/fillColor`, four `*Border@dashType,weight` edges with a `themeColor`, `margins` and `@verticalAlign`; every cell stores its look explicitly | ✅ |
| `textEntry` | text field: `createVarG` → the text variable it writes, `multi`, `numeric`, `maxLength`, placeholder in `plain` | ✅ |
| `slider` | slider: `varG` (bound number variable), `defVarG`, `action="drag"`, `track@start,end` and thumb/track fills | 🟡 range and step ❓ |
| `dial` | dial: `dialData@dialType,varG,increment,rotation` and `values@start,end`; any picture can become a dial (`dialType="Dial"` on a `pic`) | 🟡 |
| `clkAreaRect` | invisible hotspot (click area) | 🟡 |
| `checkBox` | stand-alone checkbox object | 🟡 |
| `linePath`, `arcPath`, `turnPath`, `customPath`, `shapePath` | **motion paths** (see "Motion paths") | ✅ |
| `radio` | choice in a question (radio or checkbox), `grpId`, `parentG` → interaction | ✅ |
| `*Intr` | question interactions (see "Questions") | ✅ |
| `rsltsIntr`, `rsltBtn` | results slide interaction and its buttons | 🟡 |
| `feedBackBtn`, `feedbackTextBox` | objects on feedback layers | ✅ |
| web object, scrolling panel, marker, timer, 360° image, button set, zoom region | ❓ not yet sampled | ❓ |

### Common object attributes 🟡

`g`, `verG`, `id`, `name`, `zOrder`, `acc` (accessibility: visible to screen readers ❓), `handCur`
(hand cursor), `initState` (initial state name, empty = Normal), `state` (bit flags; `0x20` is set
when the object is hidden with the timeline's eye toggle, and the published player leaves it out
until a trigger shows it ✅), `rot`, `opac`, `shdw`,
`horzAlign`, `vertAlign`, `defHorzAlign`, `wrap`, `autoFit`, `textDir`, `rtl`, `scrollOverflow`,
`style` (→ default style), `editCtx`, `timeManagerVisibilityLocked`.

### Common object children 🟡

`tmProps`, `tmCtxLst` (timeline), `childLst`, `trigLst`, `stateLst`, `bG` (fill, line, shadow, 3D),
`sldSz`, `loc`, `animEffect` (see "Animations"), `alt` (alt text), `hLink` (link →
`trigG`), `text`, `propBag`, `prstGeom`, `dialData` (dial/slider binding, `dialType="None"` for plain
objects), `langText`, `langAltText` (alt text), `textMargin`, `bounds`, `resize` (autofit font
`fontNm`, `fontSz`), `margins`, `parLst`, `plain`, `localizedPlainText`, `issues` (accessibility
checker results ❓), `hLinkLst`.

## Text ✅

Rich text is **an escaped XML document stored as the text content of `text`** (newer builds also
use `fmtText`, and slide notes use the same document inside `note`). Unescape, then parse it as a
second document. Thousands of these parsed cleanly across all samples. The shape:

```
Document › Content › Block (paragraph) › Style@Justification…
                                       › Span@Text › Style@FontSize, FontFamily, Bold, …
```

A `Block` is a paragraph with its own `Style`; a `Span` is a run whose characters are in the `Text`
attribute and whose formatting is a child `Style`. Unset properties inherit from the paragraph's
text style: the master's `textStyles › textStyle` whose `lev` is the block's `StyleKey` (`H1` …
`H4`), or `P` (Normal Text) for a block without one ✅ (the published player names it as the
block's `tagType`). Each master has its own set. Only the built-in style of a level
(`typ` `BuiltIn` or `ModifiedBuiltIn`) is the one a key names; custom styles (`ModifiedCustom`)
share level `P`. A style gives `bStyle@just`, `@spacBef`, `@spacAft` and `baseSpStl@fFam`,
`@fSize` (points), `@bold`, `@italic`, `@uLine` and `foreCol`; the block's own `Justification`
wins over `just`, which wins over the object's `horzAlign` ✅ (one sample).

Newer builds also keep one document per paragraph in `parLst › p › fmtText` (`<Content>` with one
`Block`). These are what the published player draws. The whole-text document in `text` can lag
behind them: in a project whose slides were enlarged, every `text` font size was half its
paragraph copy while the paragraphs matched the published sizes ✅. Read the paragraph documents
when every paragraph has one. For objects that have only `text`, scale its sizes by the ratio the
other objects of the project show between the two. A project where no object has paragraph
documents but the story root sets `UseNewFontScaling="true"` draws every `FontSize` written in a
`text` document at slide width ÷ 960 times its value (a 1920-wide project: 27.5 pt is drawn at
55 pt, all 87 sizes of one published sample) 🟡; never below 1, as no narrower sample was published.
Master text style sizes are drawn as written, not scaled ✅ (same sample).

`FontFamily` can name one weight of a family as a family of its own (`Montserrat ExtraBold`) with
`FontIsBold="False"`; the weight is in the name.

| Level | `Style` attributes seen | Status |
|---|---|---|
| Span | `FontFamily` (a name or `+minor`/`+major`), `FontSize` (points, fractional), `FontIsBold`, `FontIsItalic`, `FontIsUnderline`, `FontIsStrikeout` (`True`/`False`), `ForegroundColor`, `BackgroundColor`, `LinkColor`, `LinkId` (→ the object's hyperlink list), `UnderlineStyle`, `UnderlineColor`, `Spacing` (letter spacing), `DisplayCase` (`AsIs`, `Upper`), `Elevation` (super/subscript), `LanguageId`, `IgnoreKerningTable`; child `Shadow@Color,Offset` | ✅ names, 🟡 units |
| Block | `Justification` (`Left`, `Center`, `Right`, `Justify`), `LineSpacingRule` (`Single`, `SinglePt5`, `Multiple`, `AtLeast`, `Exactly`) with `LineSpacing`, `SpacingBefore`, `SpacingAfter`, `LeadingMargin`, `TrailingMargin`, `FirstLineMargin`, `IndentSize`, `ListLevel`, `DefaultTabStop`, `CustomTabStops`, `FlowDirection`, `StyleKey` (named text style such as `H1`) | ✅ names, 🟡 units |
| Block › `ListStyle` | `ListType` (`None`, `Bullet`, `ListNumberedAsArabic`, …), `ListTypeFormat` (`Plain`, `Period`, `Parentheses`), `BulletChar`, `BulletFont`, `Color`, `Size` (%), `Start`; child `BulletPicture` | 🟡 |
| Block › `BaseSpanStyle` | the paragraph's default run style (same attributes as a span) | 🟡 |

Colours in text are `#RRGGBB`, `#RRGGBB,AA` or a scheme name with a suffix (`dk1,00`, `lt1,00`).
On a hex colour the suffix is an alpha byte: `#000000,00` is the "no colour" default of
backgrounds, list markers and shadows. On a scheme name it selects a gallery variant, as `grad@val` does on a scheme colour in a fill:
06 to 10 are the colour picker's five shades from top to bottom (🟡: white 08 = darker 25 % and
black 07 = lighter 35 % match the published player; the rest follows the Office picker rules). Slide coordinates are pixels, but font sizes, `Spacing` (letter spacing) and paragraph
spacing are points drawn at 96 per inch: one point is 4/3 px ✅ (the published player's measured
ascent of a 20 pt line is 25.8 px, an em of 26.7 px). How fractional sizes relate to autofit is ❓.
When a Block has no `Justification` and its text style has no `just`, the object's `horzAlign`
(`l`, `c`, `r`) aligns the text ✅. With `horzAlign="not"` a drawn shape (`rect`, `oval`,
`snipSingleCorner`, …) centres its text and a text box keeps it left, whatever `defHorzAlign` says
🟡 (three published samples: every drawn shape's default paragraph is centred, every text box's
left). A drawn shape's text that sets no colour takes the shape's `bG › foreClr` 🟡 (the same
samples: every drawn shape's default text colour is its `foreClr`); a text box's does not follow
its `foreClr`.

A block arc's geometry child (`prstGeom › blockArc`) gives `angle1` and `angle2`, the start and end
of the band in degrees clockwise from the right (screen y runs down), swept clockwise from start to
end, and `radius`, the band's thickness as a fraction of the shorter side; the outer edge is the
ellipse inscribed in `loc` 🟡 (one published sample: `angle1="181…"`, `angle2="300…"`,
`radius="0.21…"` on a 238 × 239 box is published as a band from 181° to 300° whose outer radius is
119 and inner radius 69 around the box centre).

A text box's `wrap` decides whether lines wrap 🟡 (one published sample): `true` wraps, `false`
keeps each paragraph on one line, and `none` keeps it on one line unless the box grows to fit its
text (`autoFit="resize"`). Shapes wrap whatever `wrap` says. A question's title box (the one `intrProps@titleBoxG` names) wraps whatever `wrap` says 🟡 (one published sample: a two-line title with `wrap="none"`, `autoFit="def"` is published with word wrap on).

An object drawn mirrored keeps `loc` with its sides swapped (`l > r` mirrors it left to right,
`t > b` top to bottom) ✅. Its text is not mirrored, and its `bounds` are measured from the swapped
side, so they run negative; adding the width (or height) gives the text margins as drawn.

`plain` holds the same text without formatting (useful for search, titles and a fallback) ✅. Font
names `+minor` / `+major` refer to the master's `fonts@minor` / `fonts@major` ✅.

Mapping: `Block` → CourseCraft paragraph, `Span` → `TextRun`, `Justification` → `align`.

## Animations ✅

`animEffect` holds at most one `entr` and one `exit`, each with one effect element whose name is the
effect: `fade`, `fly`, `float`, `growShrink`, `wipe`, `split`, `wheel`, `zoom`, `spin`, `swivel`,
`spinGrow`, `bounce`, … Attributes: `dur` (ISO 8601, e.g. `PT0.75S`), `dir` (`t`, `b`, `l`, `r`,
`tr`, `br`, `asc`, `none`), `wd` (wipe direction), `easingType` (`lin`, `cubic`), `easingDir` (`in`,
`out`, `none`), `lvl` (`none` = whole object, `txt1` = by paragraph 🟡), and effect-specific `amt`,
`sd`, `vp`. The entrance starts at the object's timeline `start`; the exit ends at `start + dur` 🟡.
An entrance played by paragraph (`lvl="txt1"`) starts instead when each paragraph does:
`parLst › p › tmCtxLst › paraTmCtx@start`, in ms on the slide's timeline, can be earlier or later
than the object's own start, and the published player shows the object with its first paragraph ✅
(the importer starts the object at the earliest paragraph and plays the entrance `by_paragraph`; when
the paragraphs have different starts it keeps each one, in reading order by `p@start`, as
`paragraph_starts_ms` from the object's start, so the Timeline lists them as paragraph rows; when they
all share one start, they play one after another over the entrance, as even spacing does 🟡).
A wipe usually carries `dir="none"` with its side in `wd` ✅. `shpMask` is the shape reveal: `mask`
(`box`, `circle`, …) and `maskDir` (`out`, `in`) ✅; its `dir` adds a short travel from that side
(the published player moves the button in from the slide edge) 🟡, not imported.

A reversed straight path whose only trigger is the object's own `OnStart` with no delay plays **as
part of the entrance**: the published player writes it into the "Entrance" animation as a position
tween beside the wipe or fade, both starting when the object appears ✅. The authoring tool calls
the wipe that travels Float in, and it plays as a short wipe from `wd` while the object travels the
path's length (a preset: 88 to 128 px, a wipe of 0.25 to 0.5 s against a travel of 1 to 2 s) ✅.
The importer turns it into Float & peek in (`float_peek`: travel `distance` = the path's length,
revealed from the leading edge over the first half), and a fade, or no effect, that travels into
Float in, both from where the object comes and lasting the longer of the two. The trigger may also
be the group's own (a path whose `shapeG` is a group: the group enters as one, as the published
player shows a group, `objgroup`, with one Entrance animation) or the slide's, for an object that
starts with the slide.

## Motion paths ✅

A motion path is **its own object in the same `shapeLst`**, not a child of the object it moves:

| Field | Reading |
|---|---|
| element | `linePath`, `arcPath`, `turnPath`, `customPath` (freeform), `shapePath` (along a shape outline) |
| `shapeG` | the object that moves |
| `loc` | the path's offset relative to the object (`r` = −660 moves 660 px left); a `turnPath` turns from (`l`, `t`) to (`r`, `b`), a `shapePath` circle is inscribed in it 🟡 |
| `pts › pt@x`, `@y` | a `customPath`'s points, as fractions of `loc` (`x = l + px × (r − l)`); `pathType="curve"` draws a smooth curve through them, `free` straight lines 🟡 |
| `aniDur`, `easingType`, `easingDir`, `dir` | timing and easing |
| `reverse`, `autoReverse`, `relativeStart`, `orientShape`, `originLocked` | path options (`autoReverse`: there and back; `orientShape`: the object turns with the path; `relativeStart="false"`: the path starts at the object's authored place 🟡). `reverse="true"` runs the path from its far end back to the object's place, so the object flies in and ends where it was drawn ✅ (common on decks converted from slides, where it stands in for a fly-in) |

Paths run when a trigger `Move` names them (`other@motionPathG` → the path, `other@moveG` → the
object), or on the timeline when no trigger does 🟡.

## Fills, lines, colours 🟡

`bG` (objects) and `bg` (surfaces) hold `lineStyle` (`w`, `dash`, `cap`, `join`, `cmpnd`, `arrow`
begin/end; `w` is the stroke width in slide pixels, the published `stroke-width` 🟡; an `arrow`
element is a line or connector whose `lineStyle › arrow` gives its heads, `end@type="triangle"` a
filled head 🟡), `gradOvrlyFill` (`type`, `angle`, `stops/stop@pos` 0–100 each with `clr`), `shdw`, and
optionally `frmt3d` / `rot3d`. Colours (`clr`) use the **DrawingML colour model** from ECMA-376
Part 1: `srgbClr@val` or `schemeClr@val` with transforms (`tint`, `shade`, `satMod`, `lumMod`,
`alpha`, values in 1/1000 %). Scheme names come from the master's `clrLst`: the Office twelve
(`dk1` `lt1` `dk2` `lt2` `accent1–6` `hlink` `folHlink`) plus application slots (`control1`,
`custom1`, `custom2`, `correct`, `incorrect`). Because the colour model is a public standard,
`coursecraft-pptx`'s colour code is the natural place to share.

## Timeline ✅

Times are **milliseconds** (ISO 8601 durations such as `PT0S` / `PT1H` appear in trigger and quiz
fields).

- `tmProps@min` = slide (or layer) duration, `cur` = playhead, `visible`, `hideAll`; `markers`
  holds cue points.
- Each object has `tmCtxLst` › `tmCtx` / `txtTmCtx` with `start`, `dur`, `untilEnd` (show until the
  end), `alwysShw` (always show), `assetStart`, `min`, `max`, `hasMax`.

Mapping: `start` / `dur` → the object's timeline entrance and exit in `course.json`.

## States ✅

`stateLst` holds one surface per state (`state`, or `radioShapeState` for choices), each with its own
`name` (`Normal`, `Hover`, `Down`, `Disabled`, `Selected`, `Visited`, custom names) and its own
`shapeLst` containing a **full copy of the object** as it looks in that state. This is why files grow
quickly: every state repeats every style field. Mapping: `course.json` states with per-state
overrides (diff the state copy against the base object).

A `Normal` state with its own copy **replaces the base look** ✅: the base element can keep an older
fill and text that the player never draws, while the published output takes the Normal copy's fill
and text. Other states are diffed against that Normal look.

The same holds for **size after a group resize** ✅: resizing a group updates the group's `loc`
and every member's state copies, but can leave a member's own `loc` and `textMargin` at the old
size. Seen in a published 33-slide course: three cards scaled to 75% with their group, one card's
own `loc` updated and two not, all three drawn at the copies' size. The importer uses the Normal
copy's size and text margins when the member spills past its group by more than a pixel and the
copy fits inside it; a member that agrees with its group, or is in no group, keeps its own `loc`.

Rounded rectangles carry `rndC@rTL,rTR,rBL,rBR` with `usePc`: `true` gives each corner as a fraction
of the shorter side (`0.5` is fully round, a pill), `false` in pixels; `DefAll` is the default
(`0.16666667`) ✅. The importer keeps the largest corner.

`roundSameSideCorner` (rounded top corners, `round2SameRect`) carries `prstGeom › roundSameSideCorner
@r` for the top pair and `@l` for the bottom pair, fractions of the shorter side; `r="0.5" l="0"` is
an arch ✅. The importer maps it to Round same side and, as for the snipped pair, keeps the larger
value.

## Layers ✅

`sldLayerLst` › `sldLayer` (or `feedBackLayer`) is a surface with its own `shapeLst`, `trigLst` and
timeline, plus layer properties:

| Attribute | Reading | Status |
|---|---|---|
| `modal` | prevent clicking the base layer | 🟡 |
| `pause` | pause the base layer's timeline | 🟡 |
| `stop` | ❓ (seen `true`) | ❓ |
| `hideEnd` | hide the layer when its timeline ends | 🟡 |
| `top` | ❓ (layer drawn on top?) | ❓ |
| `seek` | seekbar behaviour (`auto`, `n`) | 🟡 |
| `presentAs` | `Layer` or `Dialog` | 🟡 |
| `labeledBy`, `describedBy` | accessibility: objects that label/describe the dialog | 🟡 |
| `choiceG` | on feedback layers: the choice this feedback belongs to | 🟡 |

Mapping: `course.json` layers; `presentAs=Dialog` → a modal layer with an accessible name.

## Triggers ✅

Triggers live in the `trigLst` of the object, slide or layer that **owns the event** (an object's
`OnClick` sits on the object; `OnTimelineEvent` and `OnVariableValueChange` usually on the slide or
layer). Order inside `trigLst` is evaluation order 🟡.

`trigLst/trig` with `g`, `name`, `type` (`user` = author-made; `internalEdit` = generated by a
question and kept in sync by the tool 🟡), `edit`, `group`, `copiedG`. Each holds one `data` and one
`condLst`.

`data` carries **all** possible parameters on every trigger, most of them empty:

| Field | Reading |
|---|---|
| `@event` | `OnClick`, `OnStart` (timeline starts; in an object's own `trigLst`, when that object starts on the timeline ✅), `OnEnd` (timeline ends), `OnTimelineEvent` (at `other@time`), `OnNextButtonClick`, `OnVariableValueChange` (`other@varChangeG`), `OnAnimationComplete` (`other@animationG`), `OnMediaComplete`, `OnSliderMoves`, `OnDialTurns`, `OnStateChange`, `OnDrop`, `OnIntersect`, `OnMouseHover`, `OnHover`, `OnLeavesSlide` |
| `@action` | `jumpToSlide`, `showSubSlide` (show layer), `hideSubSlide` (hide layer), `changeShapeState`, `adjustVar`, `Move` (motion path), `playMedia`, `pauseMedia`, `PauseTimeline`, `ResumeTimeline`, `SeekTimeline`, `submitInteraction`, `ResetQuizSL`, `restartProject`, `exitProject`, `CompleteCourse`, `jumpToFileUrl`, `executeJavaScript` |
| `@actSubType` | `next`, `prev`, `me`, `spec`, `audio`, … — **not reliable as a target**: it is left over from the editor's last choice (an `adjustVar` with `actSubType="audio"` is common). Read the target from the `…G` fields instead; it only decides `jumpToSlide` next/previous when `slide@jumpG` is nil |
| `@enabled` | trigger on/off |
| `keyPress` | key and case for key events |
| `slide`, `scene`, `sldLayer` | targets: `slide@jumpG` → slide, `sldLayer@showG` / `@hideG` → layer |
| `shape` | state change and state conditions (`setStateName`, `stateName`, `stateLst`, drag-drop, hover, intersect lists) |
| `other` | variable ops (`varG` target, `op` such as `ass` = assign or `add`, `useVar`, `varVal1`, `dblVal`, `boolVal`), `moveG` + `motionPathG`, `animationG`, `varChangeG`, URL `open`, `email`, `js` (JavaScript source), `time` + `cuePoint` (event time), random range |
| `interaction@submitG`, `audio@playG` / `@pauseG` / `@stopG`, `frame@actionG` | submit target, media to play / pause / stop (an `audio` element may keep stale references for the other actions: the one matching `@action` names the target ✅), player-frame button |
| `SeekTimeline`, `video`, `audio`, `interaction`, `clickLst`, `frame` | media, timeline and interaction targets |

`condLst/trigCond` holds conditions: `op` (`eq`, `noteq`, `lt`, `lte`, `gt`, `gte`, `btw` (between
two values), `eqIgnore` / `noteqIgnore` (text, ignoring case), `ass` ❓), `andOr` (joins with the
previous condition), `dataType` (`value` = compare `varG` with a literal, `var` = compare two
variables `varG` / `varG2`, `state` = object state test in the nested `shapeState@shapeG,op,name`),
and literal values (`strVal1`/`strVal2`, `floatVal1`/`floatVal2`, `boolVal`). ✅

The ordering and evaluation rules of triggers are **runtime semantics**; they are what
`docs/spec/triggers.md` describes for CourseCraft, and any mismatch found while importing is a
mapping note, not a runtime change.

## Questions 🟡

A question slide holds one interaction object plus its choices, a title `textBox`, and one
`feedBackLayer` per feedback (correct, incorrect, try again, per choice).

| Interaction | Kind | Choices |
|---|---|---|
| `multiChoiceIntr` | multiple choice (form-based) | `radio` objects listed in `childLst` |
| `multiRespIntr` | multiple response (form-based) | checkbox-style `radio` objects |
| `trueFalseIntr` | true/false (form-based) | two `radio` objects like `multiChoiceIntr`; `childLst` lists False first, the radios' `loc` gives the shown order |
| `freePickOneIntr` | freeform "pick one" on any slide objects | `choices/intrFreeChoice@shpG` (→ object) with `scoringData@correct,pts` |
| `freePickManyIntr` | freeform "pick many" | same as pick one |
| `dragDropIntr` | freeform drag and drop | `intrFreeChoice@shpG` (drag item) + `matchShpG` (drop target); `dragDrop@snapTarget,returnStart,revealDrag,snapLoc,onlyOne,delay,returnMode` with the drag `order`; items carry Drop Correct / Drop Incorrect states (set on submit with `delay`) and `OnDrop` triggers naming their targets in `shape › dropLst` |
| `rsltsIntr` | results slide | `success` / `failure` trigger refs |
| fill-in, matching, sequence, hotspot, numeric, survey kinds | ❓ not yet sampled | ❓ |

- `intrProps` (every kind): `feedbk` (`intr` = by question, `choice` = per choice, `none`), `score`
  (`intr` = by question, `choice` = by choice), `corPts`, `incPts`, `attempts` (`one`, `two`, … ❓
  `unlimited`),
  `shuffle`, `skip`, `branch`, `subm` (submit by `plyr` = player button), feedback layer refs
  (`corFbG`, `incFbG`, `tryFbG`, `resultFbG`, `reviewFbG`), `titleBoxG`, `showTip`, `revNav`.
- `childLst` lists the choices' GUIDs (order = authored order).
- `radio/scoreData`: `correct`, `pts`, `feedBkG` (→ its feedback layer), `showFeedBk`, `shuffle`.
- The tool generates `internalEdit` triggers for submit and feedback; an importer can rebuild them
  from `intrProps` instead of copying them.

Mapping: `course.json` questions (`choice`, `multi`, freeform pick and drag-and-drop map to the
existing kinds).

## Masters, layouts and the theme 🟡

- `story/theme/theme.xml` has `mstrIdLst` (ordered master relationship ids) and `assetLst`.
- `master` adds `fonts@name,major,minor`, `clrLst` (named colour scheme, see "Fills"),
  `layoutIdLst` (ordered layout relationship ids) and, on the content master, `textStyles`.
- Feedback masters (`role="Feedback"`) hold the layouts used by question feedback layers
  (`Correct`, `Incorrect`, `TryAgain`…), which is how a feedback layer gets its look.

Mapping: `course.json` slide masters and templates, palette and named text styles. A master's
and a layout's objects and triggers (`trigLst`) become one CourseCraft master per layout used,
which plays them on every slide made from the layout (see `importer.md`).

## Other project parts 🟡

- `story/playerProps.xml` (`player` root): the player frame: fonts and scale, which controls show
  (seekbar, volume, captions, settings, fullscreen, playback speed, search in menu), menu flow,
  button types, chromeless mode, colour schemes (named colour groups), custom colours, logo alt
  text, timer format. Mapping: `course.json` theme `player` settings, by feature.
- `story/viewProps.xml`: editor grid, snapping and guides (editor-only; import to editor
  preferences or ignore).
- `story/defaultStyles.xml`: `defStyle` entries (by `name`, with `qsG` quick-style refs) giving
  default fill, line, text colour and font for new objects. Needed to resolve inherited formatting.
