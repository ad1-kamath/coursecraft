---
title: Use the timeline to choose when things appear on a slide
description: Learn what the CourseCraft timeline is, how to choose when each text, picture or sound starts and ends, and how to play a slide to check the result.
---

# The timeline

The **timeline** is the strip under the slide that says when each thing on it appears and how long it stays. You need it when you want a slide to unfold step by step, or to follow a voice. If everything can be there from the first moment, leave it alone.

Think of a cooking programme. First the title, then the ingredients, then the finished dish. The timeline is the running order of your slide.

![The timeline of a slide with a sound, a picture, a list and a title. Seven numbers mark the parts explained below](images/timeline-parts.webp)

1. **Play** and, beside it, **Stop**.
2. The **playhead**, the green line that shows the moment you are looking at.
3. The names of the objects. An **object** is anything on the slide, such as a text, a picture or a sound.
4. The eye hides an object, the lock protects it.
5. The **bar** of an object. It starts when the object appears and ends when it goes away.
6. **Duration**, the length of the slide in seconds.
7. **Fixed scale**, which gives a second [the same length on every slide](#see-more-or-less-time).

If you see only the names of the tabs, click the small arrow at their right to open the panel. To make it taller, drag its top edge up.

## Make things appear one after another

1. Find the bar of the object. Its name is at the left.
2. Rest the pointer on the left end of the bar.
3. Drag it to the second when the object should appear.
4. Do the same for the next object, a little later.
5. Click **Play** to watch the slide.

![The left ends of two bars are dragged to the right. Then the slide plays, and the list and the picture appear one after the other](images/timeline-order.mp4)

Each object now appears at its second, all at once. To make it fade or slide in, [add an animation](/docs/motion/animations).

### Several objects at once

If you have many objects, you do not need to move each bar by hand.

1. Select the objects on the slide or in the timeline. Click them in the order you want them to appear. A group counts as one object.
2. Right-click one of the selected bars and choose **One after another…**. You can also find it on the **Animations** tab.
3. Type the time between them, such as 0.5 seconds.
4. Choose the order: **Order I selected them**, **Top to bottom, as you read**, or **Back to front**.
5. Tick **Give those without one an entrance: Fade** if you also want the objects to fade in when they arrive.
6. Check the list of start times, then click **Apply**.

Each object keeps its own length, and the slide becomes longer if the last object needs more room. Locked objects stay where they are. You need two or more objects selected.

## Move a bar, or make something go away

- Drag the middle of a bar to move it. It keeps its length.
- Drag the right end to choose when the object goes away.
- Select several objects first to move their bars together.

Bars move in steps of a tenth of a second, and stop exactly at the [cue points](#mark-a-moment-with-a-cue-point) you have set. Hold <kbd>Shift</kbd> to move them freely.

Most objects should stay until the end of the slide. New ones already do.

## Type the exact times

1. Double-click the bar. The **Timing** window opens.
2. Choose how long to show the object.
3. Write the seconds, if you need them.
4. Click **Apply**.

![The Timing window with the choices Until end of slide, Always and Custom, and the fields Start and Duration](images/timeline-timing.webp)

| Choice | What it does | When to use it |
|---|---|---|
| **Until end of slide** | The object appears at **Start** and stays | Almost always |
| **Always** | The object is there from the first moment to the last | Titles, logos, backgrounds |
| **Custom** | You choose **Start** and **Duration** | Something that shows for a while, such as a warning |

**Make the slide longer if a bar passes its end** adds the time that is missing.

## Play the slide

- <kbd>Space</kbd> or **Play** starts the slide, and pauses it.
- **Stop** goes back to the moment where you pressed **Play**.
- Click the ruler, the row with the seconds, to jump to a moment. The slide shows what is visible then.

This is a quick look at the times. Buttons and questions don’t answer here. To try them, use [Preview](/docs/check/preview).

## Change the length of the slide

Drag the number beside **Duration**, or click it and type. To make the slide end with its last object, right-click an empty part of the timeline and choose **Fit to Longest**.

A slide becomes longer by itself when you add a longer sound or video.

::: tip What happens at the end
When the time is over, the slide stays as it is and waits for the learner. If you want it to go on by itself, change that in the [settings of the slide](/docs/slides/settings).
:::

## Hide, lock and put in order

| What | How |
|---|---|
| Hide an object | Click its eye. It is hidden in the course too, not only while you work |
| Show everything again | Click **Show all** at the top of the timeline |
| Protect an object | Click its lock. You can’t move it by mistake |
| Unlock everything | Click **Unlock all** |
| Rename an object | Double-click its name. Clear names help on a full slide |
| Put it in front of another | Drag its row up. The top row is in front |

Click the small arrow beside a group to see the objects inside it.

## Mark a moment with a cue point

A **cue point** is a numbered flag on the ruler. It marks a moment you want to find again, such as the second when a voice says “first”.

1. Play the slide.
2. Press <kbd>C</kbd> at each moment that matters. Each press adds a flag.
3. Right-click a bar and choose **Align to Cue Point** to start the object there.

Drag a flag to move it. Right-click it to jump to it, rename it or delete it. To remove them all, right-click an empty part of the timeline and choose **Remove All Cue Points**. Learners never see cue points.

They are most useful when you [match movement to a voice](/docs/motion/sync).

## See more or less time

On a long slide the bars become thin. Hold <kbd>Ctrl</kbd> (<kbd>⌘</kbd> on a Mac) and turn the wheel of the mouse over the timeline to see fewer seconds, larger. Hold <kbd>Shift</kbd> and turn it to move left and right.

Normally the whole slide fits in the timeline, so a second is wide on a short slide and narrow on a long one. With **Fixed scale** it is as wide on every slide, and you can compare them. Click the button with the arrows beside **Duration**, or right-click an empty part of the timeline and tick **Fixed scale**.

| Keys | What you see |
|---|---|
| <kbd>Alt</kbd>+<kbd>0</kbd> | The whole slide |
| <kbd>Alt</kbd>+<kbd>1</kbd> | The fixed scale, at its usual width |

CourseCraft remembers the choice for the next slides and the next time. If the panel is narrow the button is hidden, but the menu still has the choice.

::: details Every choice in the menu of a bar
Right-click a bar to find these.

| Choice | What it does |
|---|---|
| **Timing…** | Opens the window with the exact times |
| **One after another…** | Starts several selected objects in turn, with a gap between them |
| **Align to Playhead** | Starts the object at the green line |
| **Align to Cue Point** | Starts the object at a flag |
| **Reset Timing** | Puts back the times of a new object |
| **Show Until End** | Keeps the start and removes the end |
| **Show Always** | Shows it for the whole slide |
| **Animations…** | Opens the animations of the object |

Sounds, videos and lists that appear line by line have some more. See [Cut sound and video](/docs/media/edit) and [Match movement to a voice](/docs/motion/sync).
:::

## Layers have their own timeline

A **layer** is a second sheet that opens over the slide, for example when a learner clicks a button. Open a layer and the timeline shows its objects. Its time starts from zero when the layer opens. See [Layers](/docs/interact/layers).

**Next:** [Animate objects](/docs/motion/animations)
