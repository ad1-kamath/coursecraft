---
title: Make a course from a Word document or a text
description: Give CourseCraft a manual, a procedure or your notes and get a first draft of a course, with scenes, slides and questions, that you check before it goes in.
---

# A course from a document

You often have the content already: a procedure, a manual, the notes of a trainer. CourseCraft can read it with the help of AI and propose a course, divided into scenes and slides, with questions. You correct the proposal as plain text, and only then do the slides appear.

What you get is a first draft with titles and points. Pictures, colours and interaction are up to you.

## Make the slides

You need a connected AI: see [Set up AI](/docs/ai/setup).

1. Open a new course, or the one that should receive the slides.
2. Choose **File > Import > Course from Document…**.
3. Paste the text, or choose **Choose file…** and take a Word document (`.docx`) or a text file (`.txt`, `.md`).
4. Under **Make**, leave **Slides**.
5. If you like, say about how many slides you want, from 1 to 100. Leave it empty and the AI decides.
6. Leave **Include quiz questions** ticked if you want a few questions between the slides.
7. Read the line that says where the text goes, and choose **Generate outline**.

![Course from Document, with a text about the first day in a canteen, and the choices for slides and questions](images/course-window.webp)

8. The window **Slides from outline** opens. Read it and correct it, as below.
9. Choose **Add slides**.

![The outline of the course as text, with scenes, slides, points and a question, and a count at the bottom](images/course-outline.webp)

The new scenes come after the ones you have. If you aren’t happy, one <kbd>Ctrl</kbd>+<kbd>Z</kbd> (<kbd>⌘</kbd>+<kbd>Z</kbd> on a Mac) takes everything back.

![The course map after the import. Three new scenes stand beside the first, empty one](images/course-map.webp)

In a new course the first scene is still empty. Delete it, or make it your opening slide.

## Correct the outline

An outline is the plan of the course, written with a few signs at the start of the lines. It’s much quicker to change here than on the slides.

| The line starts with | It becomes |
|---|---|
| `#` | A scene, a chapter of the course |
| `##` | A slide, with its title |
| `-` | A point on the slide. On a slide with a question the points go in a text box between the question and the answers, or in the slide’s notes if they don’t fit |
| `>` | A note for the speaker, which learners don’t see on the slide |
| `?` | A question |
| `[x]` | A right answer |
| `[ ]` | A wrong answer |

For example:

```md
# Food safety
## Wash your hands
- Before you start and after every break
- After you touch raw meat
> Show the poster beside the sink.
## Quick check
? How warm must hot food stay?
[x] Above 63 °C
[ ] Above 40 °C
[ ] Warm to the touch
```

The count below the text tells you how many scenes, slides and questions you’ll get.

Look for these things:

- **Is it true?** An AI can add something that isn’t in your document. Check numbers and right answers.
- **Is it too much?** One idea for each slide, three or four short points.
- **Is it in the right order?** Move the lines around.

## Make only a quiz

1. In the same window, under **Make**, choose **A quiz**.
2. Choose **Continue**. Nothing is sent yet.
3. Choose how many questions, the kinds and the passing score, and go on as in [Write and rewrite](/docs/ai/write).

It’s a good way to turn a regulation into a test for people who already know it.

## Long documents

A long text is sent in parts. The window says how many before you start, and then which one it’s reading. There’s a limit of 20 parts, more than a million characters. What comes after is left out, and the window warns you.

If it says that the answer was cut off, the last slides may be missing. Send the last chapters again by themselves.

For a better result, give it one chapter at a time, and delete what learners don’t need, such as the index, the list of versions and the legal notes.

Only the text is read. Add the pictures yourself: see [Pictures](/docs/objects/pictures).

## Without AI

If you can write the outline yourself, choose **File > Import > Outline…**. The same window opens, and the same signs work. No AI is needed and nothing is sent.

For a presentation you already have, see [Bring in a PowerPoint](/docs/files/import-powerpoint).

## Next

1. [Choose a theme](/docs/slides/themes), so that the slides get colours and fonts.
2. Give each slide a [design](/docs/slides/designs).
3. Add pictures, and something to click.
