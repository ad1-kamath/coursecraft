---
title: Create, open and save a CourseCraft course
description: Start a course from nothing, a template or an example, save it as one file, open it again, and set its title, language and other course information.
---

# New, open and save

A course is one file on your computer, like a text document. This page shows how to start a course, where it goes when you save it, and how to come back to it later.

Everything is on the **File** page: click **File**, at the top left. It’s also the page CourseCraft opens on.

![The start page: New blank course, Import PowerPoint and Explore an example, three templates below, and the commands New, Open and Recent on the left](images/save-start.webp)

## Start a new course

Choose one of these on **File > Start**:

| Choice | What you get | Good for |
|---|---|---|
| **New blank course** | One empty slide | Making everything your way. [Make your first course](/docs/start/first-course) begins here |
| **Quick Knowledge Check** | An introduction, two questions and a results slide | A short test after a meeting or a toolbox talk |
| **Linear Lesson** | Objectives, a slide with steps in tabs, and a summary | Explaining a procedure, one step after another |
| **Branching Scenario** | A decision, two outcomes and a debrief | Practising a choice, such as how to answer an upset customer |

The last three are **templates**: small finished courses with sample text. Replace the text and pictures with yours.

<kbd>Ctrl</kbd>+<kbd>N</kbd> also starts a blank course. On a Mac, use <kbd>⌘</kbd> wherever this page says <kbd>Ctrl</kbd>.

### Look at an example first

**Explore an example** opens a complete course: **Healthy Habits at Work**, **Workplace Safety Basics** or **Feature tour**. Preview it, take it apart, change it. You are working on a copy, so nothing can go wrong.

## Save

1. Press <kbd>Ctrl</kbd>+<kbd>S</kbd>, or choose **File > Save**.
2. The first time, choose a folder and a name.

You get one file whose name ends in `.ccraft`. The whole course is in it, with its pictures, sounds, videos and fonts, so you can copy it to another computer or send it to a colleague as it is.

From then on, <kbd>Ctrl</kbd>+<kbd>S</kbd> saves over the same file without asking. An asterisk after the name, as in *Safety basics.ccraft\**, means you have changes that are not saved. The name is at the bottom left.

::: tip This is the file to keep
What you publish for learners is a different file, and it’s made for playing, not for editing. Keep the `.ccraft` file in a safe place: you need it to change the course later.
:::

### Save a copy under another name

Choose **File > Save As…** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd>). You go on working in the new file, and the old one stays as it was. Use it to make a course for a second site or customer from one you have.

### If the file changed in the meantime

When someone else, or you on another computer, saved the same file after you opened it, CourseCraft stops and asks:

- **Save a copy** keeps both. Choose this if you are not sure.
- **Overwrite** replaces the other person’s work with yours.
- **Cancel** does nothing.

## Open a course again

- **A recent one:** the start page shows your last courses, with a small picture of the first slide. Click one. **File > Recent** has the same list, up to eight.
- **Any other:** choose **File > Open…** (<kbd>Ctrl</kbd>+<kbd>O</kbd>), or drag the file onto the CourseCraft window.

One course is open at a time. If the open one has changes, CourseCraft asks about them first:

![A window that says Save changes to Safety basics.ccraft?, with Don’t Save, Cancel and Save](images/save-changes.webp)

**File > Close** (<kbd>Ctrl</kbd>+<kbd>W</kbd>) closes the course and leaves you on the start page. **File > Quit** closes CourseCraft.

## Set the title and language of the course

Choose **File > Course Info…**.

![The Course Info window at General, with the title Workplace Safety Basics, a course ID, the language English, 7 slides and the slide size](images/save-course-info.webp)

| Setting | What it’s for |
|---|---|
| **Course title** | The name learners and the LMS see. It can differ from the file name |
| **Course ID** | A short code that tells an LMS which course this is. Leave it as it is when you publish a new version of the same course |
| **Language** | The language you write the course in. Choose it from the list, where you can search. The box beside it holds its short code, such as `fr` or `pt-BR`, for a language that isn’t listed. Screen readers, the programs that read a page aloud, use it to pronounce words correctly. If none is set, the course counts as English |
| **Slides** | How many slides there are |
| **Slide size** | The shape of the slides. **Change…** opens [Slide size](/docs/slides/settings) |

The other categories of this window:

- **Cover and sound.** The **Cover image** is shown behind the Play button before the course starts. **Background audio** plays under every slide. See [Add sound](/docs/media/audio).
- **Output quality.** How much pictures, sound and video are compressed when you publish. See [Quality and file size](/docs/publish/quality).
- **Quiz.** The passing score and the rules of the test. See [Points, attempts and time](/docs/questions/scoring).

## Save as a folder instead of one file

Most people never need this. **File > Save As Project Folder…** writes the course as a folder with ordinary files in it: one text file, `course.json`, and a `media` folder with the pictures and sounds.

| | One file (`.ccraft`) | Project folder |
|---|---|---|
| **Made for** | Almost everyone | Teams that keep their work in git, a system for following the changes to files |
| **Send it by mail** | Yes | Zip it first |
| **See what changed between two versions** | With [earlier versions](/docs/files/versions) | Line by line, in git |

To open one, choose **File > Open Folder…**. You can turn a folder back into one file at any time with **File > Save As…**.

## Next

- CourseCraft also keeps copies for you: [Autosave and earlier versions](/docs/files/versions).
- Start from slides you already have: [Bring in a PowerPoint](/docs/files/import-powerpoint).
