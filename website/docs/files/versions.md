---
title: Autosave, recovery and earlier versions of a course
description: How CourseCraft protects your work. What autosave does, how to get back changes after a crash, and how to open an earlier version of a course.
---

# Autosave and earlier versions

Computers stop, and people change their minds. CourseCraft has a net for each: **autosave** brings back work you had not saved, and **version history** brings back a course as it was before you saved over it.

Both are on from the start. You don’t have to do anything.

## Get your work back after a crash

While you have changes that are not saved, CourseCraft writes a copy of the course every minute. It’s a separate copy: your own file changes only when you save.

If CourseCraft or the computer stops before you save:

1. Start CourseCraft again. If the course had a name, open its file.
2. CourseCraft says it found something, with the date and time of the copy.
3. Choose **Restore**.
4. Look at the course, then save it with <kbd>Ctrl</kbd>+<kbd>S</kbd> (<kbd>⌘</kbd>+<kbd>S</kbd> on a Mac).

![A window that says Restore unsaved changes, with a date and time and the buttons Discard and Restore](images/versions-restore.webp)

**Discard** throws that copy away for good. If you aren’t sure, choose **Restore** and look: you can still close the course without saving.

The time ends in *UTC*, which is world time. It can be an hour or more away from the clock on your wall.

::: tip Autosave doesn’t replace saving
Save when you finish something, or at least before you leave. If you close a course and choose **Don’t Save**, its changes are gone.
:::

::: details Where is the copy?
For a course with a name, beside its file: *Safety basics.ccraft* has *Safety basics.autosave.ccraft*. A course you never saved has its copy in CourseCraft’s own settings folder. These files go away by themselves when they are no longer needed.
:::

## Go back to an earlier version

Every time you save over a file, CourseCraft first puts the old one aside. Say you deleted three slides on Monday, saved, and miss them on Wednesday:

1. Open the course and choose **File > Version History…**.
2. Find the version by its date, size and number of slides. The time is the one on your clock. The newest is at the top.
3. Choose **Open as copy**.

![The Version history window with three earlier versions, each with its date, size and number of slides, and the buttons Open as copy and Delete](images/versions-history.webp)

The version opens as a new course without a name, and your current file is not touched. What you do next is up to you:

- **To go back entirely,** save the copy with a new name, or over the old file.
- **To take only what you miss,** save the copy under another name, select the slides in it, copy them with <kbd>Ctrl</kbd>+<kbd>C</kbd>, open your current course and paste them.

**Delete** removes one version from the list. You can’t get it back.

**Version History…** is grey until the course has been saved once.

## Choose how much is kept

Choose **File > Preferences…**, then **Saving and versions**.

| Setting | From the start | What it means |
|---|---|---|
| **Autosave every** | 1 min | How often a copy is written while you have unsaved changes, up to 60 minutes. 0 turns autosave off |
| **Versions to keep** | 10 per file | How many earlier versions of each course are kept, up to 100. When there are more, the oldest goes. 0 turns versions off |

Versions take room on your disk: a course with long videos can weigh hundreds of megabytes, and each version is a full copy. CourseCraft keeps at most 5 GB for one course.

## What isn’t covered

- Versions stay on the computer where you saved. They don’t travel with the file when you send it to someone.
- They follow the file by its name and place. A course you rename or move starts a new list.
- A course saved as a [project folder](/docs/files/save) has no version list, because git keeps its history.

A copy of your courses on another disk or in the cloud is still a good idea.

## Take back the last few changes

For a small mistake you don’t need any of this. <kbd>Ctrl</kbd>+<kbd>Z</kbd> takes back one change at a time, as long as the course stays open.
