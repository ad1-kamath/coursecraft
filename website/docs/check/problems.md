---
title: Find and fix the problems of a course
description: CourseCraft checks your course while you work. Open the list of problems, go to each one, and learn what the most common messages mean and how to fix them.
---

# Find and fix problems

CourseCraft checks the course while you work: buttons that lead nowhere, layers nobody can open, slides nobody reaches. You see at the bottom left of the window how many things there are to check.

## Open the list

1. Click the button at the bottom left. It says **No problems**, or for instance **3 things to check**. You can also choose **File > Check Course**.
2. Choose **Problems**.
3. Click a line. CourseCraft goes to the slide and selects the object, behind the window.
4. Choose **Close** and correct it. The problem leaves the list by itself.

![Check course with three problems. Under the second is the button Move before the jump](images/problems-window.webp)

Each line says where the problem is, then what it is. The colour tells you how serious:

- **Red**, an error. The course can’t be published, or even previewed, until you fix it.
- **Amber**, a warning. You can publish, but something probably doesn’t work as you meant.
- **Grey**, advice. Often the slide isn’t finished yet.

Go from the top down. One mistake can cause several lines: if a slide has no way out, all the slides after it *cannot be reached*.

The number on the button counts errors and warnings, both here and under [Accessibility](/docs/accessibility/check). It leaves out the lines in grey.

## Let CourseCraft fix it

For some problems there is a button under the line. If it does something you didn’t want, close the window and press <kbd>Ctrl</kbd>+<kbd>Z</kbd> (<kbd>⌘</kbd>+<kbd>Z</kbd> on a Mac).

| Button | What it does |
|---|---|
| **Move before the jump** | The trigger came after one that goes to another slide, so its turn never came. Now it runs first |
| **Keep other layers visible** | A trigger showed a layer and in doing so closed another one already open. Now both stay |
| **Allow clicks on base slide** | A layer blocked the slide under it and had no way to close. Now the slide can be clicked again |

If a line is about several objects, use **Jump to this object** to look at each.

## What the messages mean

### Triggers

| The message says | What happened | What to do |
|---|---|---|
| *Trigger can never run because an earlier trigger on the same event leaves the slide* | **Jump to slide** comes before it | Put the jump last |
| *Variable … is checked here but nothing in the course changes it* | A condition waits for a value that never comes | Add the trigger that changes the [variable](/docs/interact/variables), or correct the name |
| Two triggers *keep running each other* | The first sets off the second, which sets off the first | Remove one, or give it a condition |
| *Double-click has no keyboard equivalent* | People without a mouse can’t do it | Use a click, or add a trigger for a key |

### Slides and layers

| The message says | What happened | What to do |
|---|---|---|
| *Slide … cannot be reached from the start of the course* | No button, menu or Next leads there | Add a way in, or delete the slide |
| *Slide … does not show Previous and Next, and no trigger on it moves forward* | Learners get stuck there | Add a button, or show [Next](/docs/player/navigation) |
| *Slide … keeps Next locked* | Next waits for something that can’t happen | Correct the condition of the slide |
| *Layer … is never shown by any trigger or question* | Nobody will see it | Add a **Show layer** trigger, or delete the [layer](/docs/interact/layers) |
| *Layer … blocks clicks on the slide and has no way to close or leave* | Learners get stuck on it | Add a button with **Hide layer** |

### Texts, pictures and fonts

| The message says | What happened | What to do |
|---|---|---|
| *Text uses %Name%, but the course has no variable called Name* | Learners would not see a value there | Create the variable, or correct the name between the percent signs |
| A picture, sound or video is missing | Its file is no longer with the course | Choose the file again in the [media library](/docs/media/library) |
| A font *is not Inter or a course font* | Learners will see another font | Add the font in [Themes, colours and fonts](/docs/slides/themes) |

### Questions and results

| The message says | What happened | What to do |
|---|---|---|
| *This course never reports a result to the LMS* | Learners finish, but it isn’t recorded | Add a **Finish** button on the last slide, or choose another rule in [When a course is complete](/docs/publish/completion) |
| *Quiz result tracking is enabled, but the course has no graded questions or results slide* | The course waits for a quiz that isn’t there | Add the quiz, or choose another rule |
| *No passing score is set* | The course can’t tell who has passed | Set it in **File > Course Info…**, under **Quiz** |
| A question bank is asked for more questions than it has | There aren’t enough to draw | Draw fewer, or add some to the [bank](/docs/questions/banks) |

## When it says No problems

It means the parts fit together. It doesn’t mean that the text is right, or that the course is easy to follow. The advice on unfinished slides and the notes under **Accessibility** aren’t counted. Before you publish:

1. Open **Accessibility** and **Check by hand** in the same window. See [Make a course everyone can use](/docs/accessibility/check).
2. Take the course in the [preview](/docs/check/preview).
3. Let CourseCraft take it, with [Test course](/docs/check/test-course).

## Keep a report

At the bottom of the window you can take all the results with you, for instance to attach to an approval.

| Choice | What you get |
|---|---|
| **Copy report** | The text, ready to paste in an email |
| **Save report…** | A text file |
| **Save JSON…** | A file for other programs |
| **By slide** | Tick it to have the report follow the slides instead of the kind of problem |

The report has three parts: **Fix before publishing**, **Check in Preview** and **Nothing to do**. The line below says whether it includes the results of [Test course](/docs/check/test-course). To add them, run the test first.
