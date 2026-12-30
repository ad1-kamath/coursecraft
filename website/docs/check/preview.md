---
title: Preview a course before you publish it
description: Try a slide, a scene or the whole course as learners will see it. See it on a phone, watch the variables and find out why a trigger did not run.
---

# Preview

The preview plays your course the way learners will see it, with sound, movement, buttons and questions. You can’t break anything there, and nobody sees your answers.

## Open the preview

| To try | Choose | Keys |
|---|---|---|
| The slide you are on | **Preview** at the top right | <kbd>F12</kbd> |
| All the slides of this scene | **Preview ▾ > Preview this scene** | |
| The course, starting from this slide | **Preview ▾ > Preview from here** | <kbd>Ctrl</kbd>+<kbd>F12</kbd> |
| Some slides | Select them in the list, then **Preview ▾ > Preview selected slides** | |
| Everything, from the first slide | **Preview ▾ > Preview whole course** | <kbd>Shift</kbd>+<kbd>F12</kbd> |

On a Mac use <kbd>⌘</kbd> in place of <kbd>Ctrl</kbd>. <kbd>Esc</kbd> closes the preview.

If you preview only a part, the bar at the top says so, as in **Previewing this slide only**. A button that goes to a slide outside that part does nothing. At the end you read **This is the end of the preview**.

![The preview with a slide of a safety course. The bar at the top holds the tools, the one at the bottom is the player](images/preview-window.webp)

If the course has a mistake that would stop it, the preview lists it instead of opening. See [Find and fix problems](/docs/check/problems).

## The tools

From left to right in the bar at the top. Point at one to read its name.

| Tool | What it does |
|---|---|
| **Restart preview** | Begins again, with all answers and [variables](/docs/interact/variables) as at the start |
| **Replay** | Plays again only the slide, the scene or the course |
| **Desktop** | Shows the course on another screen: **Tablet** or **Phone** |
| **Rotate device** | Turns the tablet or phone |
| **Edit Slide** | Closes the preview and opens the slide you are looking at |
| **Effect log** | A technical record of everything that happens. It’s useful when you ask for help |
| **Variables** | The value of each variable, now |
| **Why?** | Which triggers ran, which didn’t, and the reason |
| **LMS** | What the course would report |
| **Preview settings** | How the preview opens |
| **Full screen** | The preview fills the screen |
| **Close preview** | Back to your slide |

## See it on a phone

1. Click **Desktop** and choose **Phone**. It lies on its side at first.
2. Choose **Rotate device** to hold it upright.

![A slide on a phone held upright. It takes the width of the screen, and its text is very small](images/preview-phone.webp)

Can you read every text? Can you touch each button without hitting the next one? If not, make them larger, or look at the phone layout in [Layout and colours](/docs/player/look).

The preview shows the size, not the phone itself. Try the published course once on a real one. To see a phone view beside the slide while you edit, choose **View > Panels > Phone view**.

## Find out why something doesn’t happen

You click a button and nothing changes. Ask the preview:

1. Open **Why?** with <kbd>F4</kbd>.
2. Click the button again.
3. Read the top box. It names what you did, and under it each [trigger](/docs/interact/triggers) that **ran** or **was skipped**, with the reason.

![The Why panel says that a click on Variables card set two states, added one to explored and showed a layer. Below, the Variables panel shows explored at 3](images/preview-why.webp)

Suppose it says *Trigger 19 was skipped: explored equals 3 (explored is 1)*. The trigger waits until **explored** is 3, but it is still 1: the learner must open two more cards.

**Open trigger** closes the preview and shows that trigger, selected, in the **Triggers** panel. **Clear** empties the Why? panel.

Keep **Variables** open beside it, with <kbd>F3</kbd>, to see each value change as you click.

## See what the LMS will receive

An **LMS** is the website where learners take the course and their results are kept. Open the **LMS** panel with <kbd>F6</kbd> while you take the course.

| Line | What it tells you |
|---|---|
| **Completion** and **Result** | Whether the course counts as completed, and as passed or failed |
| **Score** | The points of the quiz |
| **Location** | The slide where the learner would start again |
| **Completion rules** | What is still missing. You choose the rules in [When a course is complete](/docs/publish/completion) |
| **Resume data** | How much the course needs to remember, and the most the LMS accepts |
| **Latest answers** | The answers reported |
| **LMS rule problems** | Anything an LMS would refuse |
| **Raw calls** | The exact messages, for technicians |

At the top you choose the format, such as **SCORM 1.2**. **Close and reopen** acts like a learner who leaves and comes back: the course should open on the same slide, with the same answers.

## Choose how the preview opens

Click the gear for **Preview settings**:

- **Open in full screen**
- **Start with the sound off**, useful in an open office
- **Open the side panels used last time**

## Try it in a browser

The preview is part of CourseCraft. To see the course in a real browser, publish it. When it’s done, the Publish window has **Open in browser**. For an LMS format the button says **Open in browser (preview, no LMS)**, because nothing is reported.

## Good to know

- A course in several languages plays in the one you chose at the bottom right of the main window. See [A course in several languages](/docs/languages/translate).
- To have the whole course taken for you, right and wrong answers included, use [Test course](/docs/check/test-course).
