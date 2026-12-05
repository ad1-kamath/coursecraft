# Writing `.story` files: what the application checks on load

The other pages here describe what a saved file contains. This one is about the other direction:
what a file **written by another program** needs before the authoring tool will open it. It
covers part of phases K5 and K6 in the [knowledge roadmap](knowledge-roadmap.md).

These notes come from building the `.story` writer in Midline, another open-source authoring
tool (github.com/natestoker/midline). Each rule was checked the same way: a file Midline
generated was opened in the application (builds `3.129` and `3.130`), and when it was refused,
smaller files were made until one feature made the difference (see "Ladder files" below). The
files were built on an empty project saved by the application. Following this folder's rules, no
samples are cited, and placeholders stand in for real ids.

The application says very little when it refuses a file. Two messages came up: one saying the
project is **invalid or corrupt**, and one saying **assets could not be read**. Neither names the
part or the attribute at fault.

Marks are the same as elsewhere in this folder. Here ✅ means generated files were opened both
with and without the rule and the difference was seen (a refusal, or a visible change). 🟡 means
files that followed the rule opened, but no file broke it on purpose.

## Start from a file the application saved

Writing masters, layouts, the theme, `playerProps.xml` or `[Content_Types].xml` from nothing was
never needed. The approach that worked was to keep an empty project saved by the application,
with every part in it, and add or replace slides. Masters, layouts, the feedback master and the
player settings come along unchanged. 🟡

Read these ids out of that shell rather than hard-coding them, since they differ between projects:

- a slide's `layoutG`, which matches a layout's `internalG` (see [slides.md](slides.md));
- a **Blank** layout on the **Feedback** master, used by every layer;
- the question layout, for a slide that holds a question.

Clear the personal data the shell carries (the author and OS account names in the core properties,
see "Privacy" in the [README](README.md)) before shipping it inside a program.

## Container and package

| Rule | Mark |
|---|---|
| The ZIP holds **file entries only**. A directory entry (a name ending in `/`) gets the file refused. Some ZIP libraries add them by default (JSZip does unless `createFolders: false` is passed on every `file()` call) | ✅ |
| Every XML part starts with a UTF-8 byte-order mark and the `standalone="yes"` declaration from [package.md](package.md) | 🟡 always written, never left out to test |
| New slides use the hexadecimal part names in [package.md](package.md) (`slide.xml`, `slide2.xml` … `slidea.xml`). Order still comes from `sldIdLst` | 🟡 other names untested |
| Every new slide part has its `[Content_Types].xml` override and its relationship | ✅ |

## Short ids are derived from the GUID

[package.md](package.md) lists 11-character base-62 short ids on relationship ids and media part
names. For the ones a writer has to produce, the short id is computed from the object's GUID,
not chosen at random:

```
g = d1-d2-d3-d4-d5           (hex groups of the GUID, as written in the file)
v = d1 | (d2 << 32) | (d3 << 48)      (64-bit; d4 and d5 are not used)
short id = v written in base 62, most significant digit first, no padding
alphabet  = 0-9, then A-Z, then a-z
```

| Where | Rule | Mark |
|---|---|---|
| A slide's relationship id in `story.xml.rels` (the id `sldIdLst` refers to) | `R` + short id of the slide's `g` | ✅ |
| A media part's file name | `R` + short id of the library entry's `g`, plus the extension | ✅ |

Any other id in these two places got the "assets could not be read" message.

The formula should be easy to check against the corpus: hash each media part, find its library
entry, and compare. A 64-bit value needs at most 11 base-62 digits, which matches the width seen
in saved files. Ids whose value starts with zeros come out shorter.

## Media

| Rule | Mark |
|---|---|
| Every picture, audio file and caption file is listed in **both** libraries, `story.xml` `mediaLst/mediaLst` and `theme.xml` `assetLst/mediaLst`. Which one wins is still ❓, but writing both identically always worked | ✅ for writing both |
| Inside an entry, `langAltText` comes before the checksum element | 🟡 |
| `md5Checksum` with `stream` and `source` (the MD5 of the file's bytes in both) is accepted by `3.129` and `3.130` | ✅ |
| The slide's `.rels` lists each media part it uses with the short `media` type | ✅ |

## Slides and layers

| Rule | Mark |
|---|---|
| Slides written with their children in this order opened: `tmProps`, `tmCtxLst`, `sz`, `bg`, `shapeLst`, `trigLst`, `localizedName`, `trans`, `note`, `navData`, `sldLayerLst`, `thumb`, `localizedNote`, `panTime`, `panRect`. It is not the saved order in [slides.md](slides.md), so the check may be loose; how loose is ❓ | 🟡 |
| For objects, copy the child order from a saved object of the **same element**. `textBox`, `pic`, `rect` and the click areas each have their own order | 🟡 |
| A layer (`sldLayer`, or `feedBackLayer` on a question slide) carries `resetMode="auto"` and `seek="auto"`, and its `layoutG` is the Blank layout of the Feedback master. Its children end with `shapeLst`, `trigLst`, `localizedName`, `trans`, `thumbProv`. The list is written `<sldLayerLst nextIdx="0">` | 🟡 |
| A solid colour written into a new slide's own `bg` did not show in the application. [slides.md](slides.md) reads a saved `solidFill` there as the slide's background, so something else is probably needed with it; that is ❓. What worked: a full-slide picture at the back of the base layer. A flat colour needs only a few pixels, because the picture is stretched | 🟡 |
| Each state in `stateLst` is a surface whose `layoutG` is the fixed id saved files use for states (`7f817a98-1fec-49af-97a0-9a010cd18ba4`), and whose `defG` is the inner shape's `g`. Give Normal, Hover and Selected the same box and margins | 🟡 |

## Text

| Rule | Mark |
|---|---|
| `textMargin` values are **whole numbers**. A decimal (`10.5`) makes the whole project invalid or corrupt. `loc` and `bounds` take decimals without trouble | ✅ |
| Font sizes are points on a 960-wide slide (see [slides.md](slides.md)). A writer working in pixels converts with `pt = px × 0.75 × 960 / slideWidth`. Leaving out the width factor doubles every size on a 1920-wide project | ✅ |
| In the escaped `text` document, every Block but the last ends its last Span with a line feed. Without it the paragraphs run together | ✅ |
| The escaped document has to parse on its own once unescaped | ✅ |
| `autoFit="resize"` (the tool's "expand height") resizes the box to its text the first time the author touches it, so a box drawn taller than its text shrinks. `autoFit="none"` keeps the size and scrolls overflowing text. Text with a `%variable%` reference is safer with `none`, because the placeholder is longer than most values | 🟡 |

## Animation and triggers

| Rule | Mark |
|---|---|
| A wipe entrance needs `dir="none"` **as well as** its `wd` side. [slides.md](slides.md) shows it is always saved that way. Leaving `dir` out gets the file refused | ✅ |
| Triggers are safest copied whole from a saved trigger, with only `event`, `action`, `actSubType` and the target fields changed. Every `data` block carries the full set of placeholder children (`keyPress`, `slide`, `scene`, `shape`, `sldLayer`, `video`, `audio`, `other` …), even when they are empty | 🟡 |
| The player's Previous is a slide-level `OnClick` with `NavigationIntent="Previous"`. Next is `OnNextButtonClick` with `NavigationIntent="Next"` | 🟡 |

## Freeform questions

A Pick One, Pick Many or Drag and Drop question can be written entirely on its slide. This
worked:

- the slide has `layoutType="Quiz Questions"` and the question layout's `layoutG`;
- the choices are ordinary shapes, plus a Submit button whose trigger submits the question;
- one invisible question object (`freePickOneIntr`, `freePickManyIntr` or `dragDropIntr`), copied
  whole from a saved file with its ids swapped. It carries many attributes, and leaving them out
  was not tried;
- `choices/intrFreeChoice` names each choice in `shpG` (and its drop target in `matchShpG`), with
  `scoringData@correct`; `order` lists the drag items;
- two `feedBackLayer`s, named by the question's correct and incorrect feedback ids;
- one question per slide. ✅

## Ladder files

When a file is refused, guessing is slow. A faster way is to build a **ladder**: a set of small
files, each adding one feature to the last one that opened (an empty slide, then two slides, a
text box, a picture, a layer, a trigger, and so on). Open them in order. The first one that fails
names the feature, and every rung below it becomes the new baseline. It is the writing-side twin
of the differential samples in the [README](README.md).

Before opening a rung, compare it with the corpus. The census in [schema/](schema/README.md)
already has what such a check needs: flag any attribute, enum value or child order the census has
never seen, any decimal where saved files only have integers, any `…G` reference that points at
nothing, and any directory entry in the ZIP. That check alone would have caught the decimal
`textMargin`.

## Still unknown

Written by Midline but not yet confirmed in the application: audio objects (a `sound` with its
library entry and captions) and video objects. Not written at all yet: fill-in-the-blank, sliders, results
slides, and the questions made in the application's form view. The open ❓ rows in the
[knowledge roadmap](knowledge-roadmap.md) (whether `summary.xml` and the editor caches are
required, and which media library wins) were not tested on purpose. Writing everything the shell
already had was enough to open.
