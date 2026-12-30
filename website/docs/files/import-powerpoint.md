---
title: Turn a PowerPoint presentation into an eLearning course
description: Import a PowerPoint file into CourseCraft. What comes across, what changes, how to read the import report, and what to do about missing fonts.
---

# Bring in a PowerPoint

Do you already have a presentation about the subject? Bring it in and start from there. CourseCraft turns each slide into a slide you can edit, not into a picture: every text, shape and photo is an object of its own.

## Import the presentation

1. Save the presentation in PowerPoint as a normal `.pptx` file. The older `.ppt` files can’t be read: open them in PowerPoint and save them as `.pptx` first.
2. In CourseCraft, choose **Import PowerPoint…** on the start page. If a course is already open, choose **File > Import > PowerPoint…**.
3. Choose the file.
4. Read the import report that opens, then choose **Close**.
5. Save the new course with <kbd>Ctrl</kbd>+<kbd>S</kbd> (<kbd>⌘</kbd>+<kbd>S</kbd> on a Mac).

You can also drag the file onto the CourseCraft window.

![An imported slide with three coloured boxes, Stop, Mark and Report, the three imported slides on the left, and the timeline below](images/import-powerpoint-result.webp)

The slides are in one scene called **Imported**. The PowerPoint file is only read, never changed. The course is new: the import doesn’t add the slides to the course you had open. To put them together, copy the slides in one course, open the other and paste.

## What comes across

| In PowerPoint | In CourseCraft |
|---|---|
| **Titles and text** | Text you can edit, with its size, colour, bold, lists, spacing and links |
| **Shapes** | Shapes, with their fill, outline, shadow and rotation. Text inside a shape becomes a text box on top of it |
| **Pictures** | Pictures, with their description for people who can’t see them |
| **Tables** | Tables, with merged cells and borders |
| **Charts** | Column, bar, line, pie and doughnut charts, with their numbers |
| **Backgrounds** | The background of the slide |
| **Design of the slide master** | [Slide masters and layouts](/docs/slides/masters), so that a logo on every slide stays in one place |
| **Animations** | Entrances, exits and motion paths, on the [timeline](/docs/motion/timeline) |
| **Speaker notes** | The notes of the slide |

## What changes or stays behind

A presentation has a person who clicks. A course doesn’t, so some things work differently:

- **Things that appeared one click at a time** now appear one after the other by themselves, half a second apart. Change the moments on the [timeline](/docs/motion/timeline), or let a button show them with [triggers](/docs/interact/triggers).
- **Transitions between slides** don’t come across. Choose new ones in [Slide transitions](/docs/motion/transitions).
- **Sound and video** don’t come across. Add the files again: [Add sound](/docs/media/audio), [Add video](/docs/media/video).
- **SmartArt** diagrams are left out. In PowerPoint, save the diagram as a picture, then insert the picture.
- **Emphasis animations,** such as a spin or a pulse, are left out.
- **Hidden slides** are skipped.
- **Unusual charts,** such as scatter, radar and waterfall, are left out. Combined and 3-D charts are drawn in a simpler form.
- **Embedded files,** such as a spreadsheet inside a slide, are left out.
- **4:3 presentations** are made smaller to fit the wide slide, with empty room at the sides.

Presentations of up to 500 slides can be imported.

## Read the import report

The report lists what was left out or changed, so you don’t have to compare every slide.

![The import report: 3 slides imported, two notes about fonts, a SmartArt skipped on slide 3 and animations changed on slide 2, each with what to do](images/import-powerpoint-report.webp)

- Each row says what happened, and under it what you can do.
- Click a green row to go to that slide or object. The report stays open.
- **Filter the report…** shows only the rows with a word, such as *slide 3*.
- **Copy as text** copies it, to paste in a message or a list of things to do.
- **Keep as notes** turns the rows into comments on their slides. Find them in **View > Comments** and tick them off as you go.
- **Fix colours…** appears when some text is hard to read on its background, and helps you correct it.

To see it again, choose **File > Import > Import report…**. It’s there as long as the course stays open, so read it, or keep it as notes, before you close the course.

## Missing fonts

A presentation names its fonts but usually doesn’t contain them. For each font, CourseCraft does the first of these that it can:

1. Uses the font inside the presentation, if it was saved with it.
2. Uses the font on your computer.
3. Adds a free font with a similar look, and says so: *Verdana stands in as Source Sans 3*.
4. Shows the text in Inter, the font every course has, and asks you to add the right one: *Add these fonts to keep the look*.

If your organisation has its own font, get its file (it ends in `.ttf` or `.otf`), then choose **File > Fonts > Add Font…**. The text changes to it at once. More in [Themes, colours and fonts](/docs/slides/themes).

::: warning Look at every slide once
Another font has other widths, so a line can break in a different place or touch what’s below. Go through the slides quickly before you add anything new.
:::

## Turn it into a course

Slides to read are only the beginning. Next, you could:

- hide details behind [a button](/docs/interact/buttons) that opens [a layer](/docs/interact/layers),
- [ask a question](/docs/questions/add) after each part,
- divide a long presentation into [scenes](/docs/slides/course-map).
