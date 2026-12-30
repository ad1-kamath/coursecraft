---
title: Import a SCORM package or a course from another tool
description: Open an existing course in CourseCraft. What you get from a SCORM package or a .story project file, what stays behind, and how to check the result.
---

# Bring in an existing course

You have a course, but it was made with something else, or the original file is lost and only the package from the LMS is left. CourseCraft can often open it and give you slides to work on.

How much you get depends on what you have:

| What you have | What you get |
|---|---|
| A SCORM package published by CourseCraft | The course exactly as it was |
| A project file from another authoring tool (`.story`) | Slides, layers, triggers, variables and questions to edit. The best choice when you have it |
| A SCORM package from another authoring tool | From a nearly complete rebuild to a set of pages, depending on the tool |
| A SCORM package made of ordinary web pages | One or more slides for each page, with its text and pictures |

A **SCORM package** is the `.zip` file you upload to an LMS. Versions 1.2 and 2004 both work.

::: warning Import only courses you may change
A package you can download isn’t always yours to edit. Check with its author, or with your organisation.
:::

## Import a SCORM package

1. Choose **File > Import > SCORM Package…**.
2. Choose the `.zip` file. Don’t unpack it first.
3. Read the import report, then choose **Close**.
4. Save the course with <kbd>Ctrl</kbd>+<kbd>S</kbd> (<kbd>⌘</kbd>+<kbd>S</kbd> on a Mac).

![The import report over an imported slide about lifting: 5 slides, 2 scenes and 3 media files converted, with a note about interactive pages](images/import-courses-report.webp)

The first word of the report tells you what kind of import it was:

- **Restored:** the package came from CourseCraft and nothing is missing. This is also a way to get a course back when you lost its file.
- **Converted:** the slides were built from what the package shows to learners. Check them.

## Import a .story project file

1. Choose **File > Open…**.
2. Choose the `.story` file.
3. Read the import report, then save the course.

This import is new and still marked *experimental*. Scenes, slides, layers, texts, pictures, sounds, videos, states, triggers, variables, questions, question banks and most animations come across. Expect to correct details.

You can drag either kind of file onto the CourseCraft window instead.

## What a converted package looks like

A package was made for playing, not for editing, so some things can’t be recovered from it:

- **Ordinary pages** become a title, text, lists and pictures. Long pages are divided into several slides. Colours and the arrangement of the page are not kept.
- **Interactive pages,** with buttons or forms of their own, are kept as they are, each on one slide that shows the original page. You can’t edit what is inside. The editor shows an empty frame for them: use [Preview in a browser](/docs/check/preview) to see them play.
- **Quiz files** in a standard format become questions you can edit. A question whose right answer isn’t in the file is left out, and CourseCraft doesn’t guess.
- **Pages in Flash and PDF files** can’t be shown. The file is kept and the slide says so.
- **Packages of some authoring tools** contain enough to rebuild slides, layers, triggers and questions. Masters come back as separate objects on every slide, and the names of layers are lost.
- **The player** of the old course, with its menu, colours and buttons, doesn’t come across. Set yours in [Layout and colours](/docs/player/look).

If a package gives you one slide that says to import the project file, the package can’t be rebuilt. Look for the original project.

## Check the course after the import

1. Read every row of the report. Click a green row to go to its place. **Keep as notes** puts the rows on the slides as comments, so that you can tick them off.
2. Open the [Course Map](/docs/slides/course-map) and see whether scenes and slides are all there, in the right order.
3. Try the questions in [Preview](/docs/check/preview), with a right and a wrong answer.
4. Choose **File > Check Course** to see broken links and other [problems](/docs/check/problems).
5. Decide when the course counts as finished in [When a course is complete](/docs/publish/completion). Don’t count on the old rule.

To open the report again, choose **File > Import > Import report…** while the course is open.

::: tip Is it worth it?
For a course of ten slides that needs a new look, copying the texts into a new course is often quicker than correcting an import. For fifty slides with questions, import.
:::

## Learners who already started

A course you import and publish again is a new course for the LMS. Before you replace the old one, let the people who are halfway finish it, and ask who manages your LMS how it treats their results.

## Related

- [Bring in a PowerPoint](/docs/files/import-powerpoint)
- [Questions from a spreadsheet](/docs/questions/import)
- [A course from a document](/docs/ai/course)
