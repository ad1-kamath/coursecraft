---
title: Control how learners move through a course
description: Set Previous and Next, make learners see a slide to the end, lock the seekbar, use the keyboard and decide where a CourseCraft course opens next time.
---

# How learners move

Learners go from slide to slide with the buttons **Previous** and **Next**, with the menu, with the keyboard or with a finger. If you change nothing, all of this works and nothing is locked. Change it only when you have a reason.

## Make learners see a slide to the end

For a slide with a voice or an important film, **Next** can wait.

1. Choose **Home > Player**. In **Features**, scroll down to **Moving through the course**.
2. Beside **Next unlocks**, choose **When the timeline ends**. The timeline is how long the slide lasts: see [The timeline](/docs/motion/timeline).
3. Choose **Apply**.

![The part Moving through the course, with the list of Next unlocks open](images/navigation-moving.webp)

| Next unlocks | What it means |
|---|---|
| **Always** | At once |
| **When the timeline ends** | When the slide has played to its end |
| **When videos are watched** | When every video on the slide has been watched to the end. Jumping ahead doesn’t count |
| **When a variable is true** | When something you decide has happened, such as three buttons opened. See [Variables](/docs/interact/variables) |

![Next is grey while the slide plays. When the time ends it lights up, and a click opens the next slide](images/navigation-locked.mp4)

On a slide they have already finished, learners don’t wait again.

::: warning Waiting isn’t learning
People who must wait for ten seconds look at their phone. Use a lock on the few slides where it matters, and keep those slides short.
:::

## Choose one rule for one slide

You can lock only some slides, and leave the others free.

1. Select the slide.
2. In **Properties > Slide**, scroll down to **Player overrides**.
3. Beside **Next unlocks**, choose the rule for this slide.

![The section Player overrides, where every setting says Course default](images/navigation-slide.webp)

**Course default** means that the slide does as the course does. Every setting of this section is explained in [Slide size, background and settings](/docs/slides/settings).

If the Player window says that some slides have their own setting, **Use on all slides** makes them all follow the course again.

## Choose which ways learners have

These are in **Player > Features**, under **Moving through the course**.

| Setting | What it does |
|---|---|
| **Previous and Next buttons** | Untick it if learners move only with your own buttons |
| **Submit button on question slides** | Puts **Submit** on the bar, in the place of **Previous** and **Next**, until the question is answered. If the slide has a **Submit** button of its own, the bar leaves it out, so there is never a second one. If that button gets hidden, or its time on the timeline ends, the one on the bar comes back |
| **Swipe to navigate** | On a touch screen, sliding a finger to the left goes on, to the right goes back |
| **Keyboard shortcuts** | The keys below |

To decide which slides can be opened from the menu, see [The menu](/docs/player/menu).

## Let learners go back and forward in a slide

The **seekbar** is the line with a dot on the bar. It shows how far the slide has played. Under **Slide controls**, choose what learners can do with it:

| Seekbar | What learners can do |
|---|---|
| **Free** | Drag the dot to any moment |
| **Locked** | Only look at it |
| **Locked until timeline ends** | Drag it once the slide has played to its end |

Untick **Seekbar** to hide it. On slides that don’t move and have no sound, it says little.

::: tip Two locks that go together
If **Next** waits for the end of the timeline and the seekbar is free, learners can drag the dot to the end and go on. Choose **Locked until timeline ends** as well.
:::

## The keys learners can use

| Key | What it does |
|---|---|
| <kbd>→</kbd> | Next |
| <kbd>←</kbd> | Previous |
| <kbd>Space</kbd> | Play and pause |
| <kbd>M</kbd> | Open the menu |
| <kbd>C</kbd> | Captions on or off |
| <kbd>Tab</kbd> | Go to the next button or object |
| <kbd>Enter</kbd> | Use the button or object |
| <kbd>Esc</kbd> | Close what is open |

Untick **Keyboard shortcuts** if your slides use the arrows or the space bar for something else. <kbd>Tab</kbd>, <kbd>Enter</kbd> and <kbd>Esc</kbd> always work, because some people can’t use a mouse. See [Keyboard and reading order](/docs/accessibility/focus-order).

## Choose where the course opens next time

Someone may stop halfway and come back tomorrow. At the end of **Features**, under **When a learner comes back**:

| Choice | What happens |
|---|---|
| **Resume where they left off** | The course opens at the slide they were on, with their answers |
| **Always start from the beginning** | The course starts again. Good for a course of a few minutes |
| **Ask the learner** | Two buttons, **Resume** and **Start over**. You can change the **Question** |

![The setting Ask the learner, and in the preview the question with the buttons Resume and Start over](images/navigation-resume.webp)

To try it, open the [preview](/docs/check/preview) and click the mortarboard at the top. In the panel that opens, **Close and reopen** does what a learner does who leaves and comes back. It always resumes, without asking the question.

What a single slide looks like when learners return to it is another setting, **When revisiting**, in [Slide size, background and settings](/docs/slides/settings).

## Next

- [Settings for the learner](/docs/player/learners)
- [When a course is complete](/docs/publish/completion)
