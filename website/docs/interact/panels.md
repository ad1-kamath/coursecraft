---
title: Scrolling panels, timers and progress meters
description: Put long content in a panel that scrolls, count down the seconds with a timer, and show learners how far they are with a progress meter.
---

# Scrolling panels, timers and meters

Three helpers for slides that need more room, a time limit or a sign of progress.

## Put long content in a scrolling panel

A scrolling panel is a window on the slide. Learners move what’s inside with the mouse wheel, the bar at the side or a finger.

![Five house rules in a panel that shows three. The pointer scrolls down to the last one and back up](images/panels-scroll.mp4)

1. Choose **Insert > Sliders & Markers > Scrolling Panel**. An empty frame appears.
2. Drag and resize it. This is the part learners see.
3. Put your objects over it, one under the other. The last ones may go past the bottom of the frame, and even past the slide.
4. Select all these objects. In **Properties**, under **Behaviour**, choose the panel in **Inside panel**. An object that only lies on the panel doesn’t scroll.
5. Select the panel and choose **Fit to content**. The panel now knows how long the content is.
6. Press <kbd>F12</kbd> to try. While you edit, everything stays in view so that you can reach it.

![The panel is selected. The cards go on below its frame, and Behaviour shows Content height, Show scrollbar and Fit to content](images/panels-settings.webp)

| Setting | What it does |
|---|---|
| **Content height** | How long the content is, in pixels. **Fit to content** fills it in for you |
| **Show scrollbar** | The bar at the side. Leave it on: without it, few people notice that there is more |

::: tip Only text?
Then you don’t need a panel. A text box can scroll by itself. See [Text](/docs/objects/text).
:::

Scrolling hides things. If everybody must read it all, two slides are often better.

## Count down with a timer

1. Choose **Insert > Interaction**, then **Timer**.
2. In **Properties**, under **Behaviour**, set the **Duration**.
3. Make the **Size** of the figures larger, and resize the frame until they fit.
4. Make the slide last at least as long as the timer: the timer stops when the slide’s timeline ends. Click an empty place and change **Duration** in **Properties**.
5. Say what happens at the end. Add a [trigger](/docs/interact/triggers) with the event **Timer ends**, such as **Show layer** *Time is up*.

![The timer counts down while three clicks fill the meter. At zero, the text Time is up appears](images/panels-timer.mp4)

![The timer is selected, with its settings in Behaviour](images/panels-timer-settings.webp)

| Setting | What it does |
|---|---|
| **Duration** | How long it counts, up to 24 hours |
| **Format** | **mm:ss** shows 01:30, **Seconds** shows 90. **Hidden** shows nothing, but the timer still counts |
| **Autostart** | It starts by itself with the slide. Without the tick it waits for the action **Start timer** |
| **Font**, **Style**, **Size**, **Colour**, **Align**, **Vertical align** | How the figures look |

The actions **Start timer**, **Pause timer** and **Reset timer** put it under the control of your buttons. **Reset timer** goes back to the full time and waits: add **Start timer** after it to count again.

A timer starts afresh each time the learner opens the slide. It also stops while the slide is paused.

::: warning Give people time
Some people read slowly, use a screen reader or are called away. Use a time limit only when speed is part of what they learn, and offer a way to try again. For the time limit of a quiz, see [Points, attempts and time](/docs/questions/scoring).
:::

## Show progress with a meter

A progress meter draws a number as a bar or a ring. The number comes from a [variable](/docs/interact/variables), so the meter moves when the variable changes.

1. Choose **Insert > Interaction**, then **Progress meter**. CourseCraft creates a number variable, `progress`, for it.
2. Under **Behaviour**, set **Max** to the number that means *full*, such as 4 for four exercises.
3. Add a trigger that moves it: **Set variable**, `progress`, **Add (+)**, 1, when the **User clicks** a button.

| Setting | What it does |
|---|---|
| **Variable** | The number it shows. Any number variable will do |
| **Min**, **Max** | The numbers for *empty* and *full* |
| **Style** | **Bar** or **Ring**. For a ring, make the frame about as high as it is wide |
| **Show value** | Writes the percentage on the meter |

Learners can’t move a meter by hand. For that, use a [slider](/docs/interact/inputs).

::: tip Progress through the whole course
You don’t need a meter for this: the player can show it. See [How learners move](/docs/player/navigation).
:::

## Next

- [Ready-made interactions](/docs/interact/ready-made)
- [Variables](/docs/interact/variables)
