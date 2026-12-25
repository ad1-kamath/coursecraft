# M110 plan: slide designs and theme packs

An author picks a finished look for a slide or for the whole course, and changes it later without losing a
word, a picture or a trigger. Second part of 0.20.0, after M109. Approved by the owner on 2026-12-24.

## Where we are

- A theme in Design › Themes changes the course's colour list only. Objects keep the colours they were drawn
  with, so a dark theme can leave dark text on a dark slide.
- The nine standard layouts are plain boxes without decoration.
- Changing a layout moves only content whose id matches a place on the new layout. Content in a place the new
  layout lacks stays where it was, and bold or coloured words lose their formatting.
- A saved slide template loses its layout when it is added to another course.

## Decisions

- **A theme changes the course.** Applying one recolours everything that used the old theme's colours and
  fonts, everywhere in the course, in one undo step. Colours and fonts the author chose stay.
  - All colours are mapped at once, never one after the other.
  - When two theme colours are the same, the object's use decides: text takes text colours first, a fill takes
    background and accent colours first.
  - Text that used a theme colour and would end up hard to read takes the theme's text or background colour,
    whichever reads better.
- **A slide design is a layout with decoration.** It uses the layouts the course already has, so there is
  no change to how courses play. One optional field on an object (`place`) names the place it fills, so its id
  never has to change. Changing design removes the old decoration by itself.
- **Nothing is lost when a design changes.** Content moves by its role (title, text, picture, video) and
  reading order. Object ids, triggers, states and timing stay. Bold, italic, coloured words, links and lists stay.
- **Only designs that fit.** A design with too few places for the slide's content is shown disabled with the
  reason. Shapes, buttons and other free objects stay where the author put them. Question slides keep their
  own question placement.
- **The author picks.** CourseCraft does not suggest or generate designs.
- **Designs are drawn from the theme's colours** and in proportion to the slide, so every design works with
  every theme and slide size. All artwork is our own vector shapes.
- **A theme pack is one file** (`.cctheme`): colours, up to six colour variants, fonts, a slide master with its
  designs, and slide templates. It is a course file with a small description added, so the checks for damaged
  or hostile files that protect courses protect packs too.
- **Applying a pack** moves each slide to the design with the same role and places. A slide with no match keeps
  its layout and is listed. Applying the same pack again adds nothing twice.
- **Fonts:** a pack carries only font files the course already embeds. Built-in packs use Inter and the bundled
  open fonts. A missing font is reported, never replaced by a look-alike.
- **Published size:** designs no slide uses are left out of the published course.
- **No change without a choice.** Existing courses save byte-identical until a theme, design or pack is applied.
  The eight themes and all shortcuts stay.

## Not in this milestone

- Slides that rearrange themselves on a phone. That needs a new layout system and a milestone of its own.
- Reusable components inside packs (components do not exist yet).
- An online pack store.

## Part A

| Step | What |
|---|---|
| s1 ✓ | Apply a theme to the whole course in one command: colours, fonts, weights, layers, states, tables, questions, banks, templates, feedback cards; contrast check; the Themes gallery and font pairs use it |
| s2 ✓ | Change a slide's design in the engine: matching by role, inline formatting kept, "does it fit" answer with a reason, several slides in one undo step |
| s3 ✓ | Four designs drawn as pictures (title, content, two columns, picture) in a light and a dark theme, judged from the pictures |
| s4 ✓ | The full set of 20 designs: titles, sections, content, columns, pictures, quote, big number, steps, closing; checked at 16:9, 4:3 and portrait, with long text and right-to-left text |
| s5 ✓ | Slide designs gallery in Design and in New Slide: preview on the slide, several slides at once, disabled ones with their reason, keyboard and screen reader |
| s6 ✓ | Pack file: description, reading, writing, checker with limits; unused designs left out when publishing |
| s7 ✓ | Apply a pack to a course: matching designs, no duplicates, ids, media and fonts; templates bring their design with them |
| s8 ✓ | Save a course's look as a pack, a pack library on desktop, import, export and delete; on the web, open and save a pack file |
| s9 ✓ | Six built-in packs, each with colour variants, a font pair and its own background and decoration |
| s10 ✓ | Command line and MCP commands, docs, a sample course, browser check of a designed course |
| s11 | Break-it hunt |

## Part B

Every bug the hunt confirms is fixed. Then a review with fixes, the full gate, and the Linux, Windows and
browser checks on `release-check/0.20.0` before anything is tagged.

## Who does what

Sonnet sub-agents build, one at a time, one commit per step. Neon reviews after s2, s5, s8 and s10, and fixes.
Gemini Helium (high, through agy) runs the hunt, for this milestone.

## Patent and clean-room guardrails

From Neon's check of 2026-12-24 (research, not legal advice). All five parts are buildable with these limits:

- **Placing content:** fixed rules only, by kind and reading order. No analysis of the content to score, rank,
  suggest or generate designs; no tags the author gives to content; never add a place to make content fit.
- **Gallery:** every design stays visible in one flat grid under plain headings, unfitting ones disabled with the
  reason. No nested galleries, no filtered subset.
- **Recolouring:** only exact matches with the old theme's own colours change. Pictures and the author's own
  colours are never sampled or remapped.
- **Contrast:** choose between the theme's existing text and background colours against a solid colour behind the
  text. Never compute a new colour, never sample a picture, no "fix this" prompt.
- **Packs:** match by layout name and places, in one local command. No machine learning.
- **Preview:** on pointer enter only, in the desktop editor. On the web, the tile's own picture is the preview.
- **Words:** "Slide designs", "Themes", "Colour variants", "Theme pack", "Preview". Not Designer, Design Ideas,
  Live Preview, Quick Styles, Brand Kit or Magic anything. No theme strip with a small box of variants beside it.

**First claims read in full on 2026-12-25** (Google Patents; research, not legal advice). Each needs steps M110
does not have, so the limits above stay as they are:

| Patent | What its first claim needs that M110 leaves out |
|---|---|
| US12412320B2 | several recolouring solutions, a score for each, the best one chosen |
| US12182912B2 | the author gives an element a content role, and an element is added to the new design to fit |
| US12333635B2 | a new element's colour is picked from the colours of the elements already there |
| US12614325B2 | elements sorted and grouped by overlap, then arranged |
| US10423713B1 | a cloud server that offers to push an edit on a slide back to its master |
| US9032300B2 | templates of shot placeholders filled with video clips |
| US9361280B2 | a web application showing live previews of the open activity in several themes; keep the web rule above |
| US12784303B2 | one picture swapped for another across a found set of designs. Not part of M110, but `batch --replace-media` (since 0.1.0) is near this subject: it writes new bytes to one path in the folder it is given |

Only claims of the US patents were read; other countries and pending applications were not checked.
