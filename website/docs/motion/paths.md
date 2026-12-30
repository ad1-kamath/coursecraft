---
title: Move an object along a path on the slide
description: Make a picture or a shape travel across a slide in a line, a curve or a shape you draw. Choose its speed, and start it by itself or with a click.
---

# Motion paths

A **motion path** is a line that an object follows across the slide. Use it when the journey is the message, such as the way to the fire exit, a parcel moving through the warehouse, or a form going from one office to the next.

## Move something from one place to another

1. Select the object.
2. In the timeline, put the playhead where the movement should start.
3. Choose **Animations > Motion Paths > Add Motion Path > Line**.
4. Drag the round dot at the end of the dashed line to the place where the object should arrive.
5. Click **Play** in the timeline.

![The end of a line is dragged from the desk to the kitchen, the line is bent into a curve, and the picture of a woman follows it](images/paths-move.mp4)

A violet strip on the bar in the [timeline](/docs/motion/timeline) shows when the object moves.

The line shows where the top left corner of the object goes, not its middle. If it arrives a little off, move the end dot.

## Bend the line

Drag the small dot in the middle of the line. It becomes a curve. The square handles that appear change its shape, one near the start and one near the end.

## Choose another shape

**Add Motion Path** has these shapes: **Line**, **Arc**, **Turn**, **Circle**, **Square**, **Triangle**, **Star**, **Figure eight**, **Wave** and **Spiral**.

With **Draw Path** you draw the way yourself, for example around the furniture on a floor plan.

To change the shape later, use **Change shape…** in the panel described below.

## Change the speed and the other choices

Select the object, then open **Properties > Animations** and look for **Motion paths**.

![The card of a motion path with its shape, Starts at Object timeline, its start, Path position, three choices with ticks, and how long it lasts](images/paths-panel.webp)

| Choice | What it does | When to use it |
|---|---|---|
| **Starts** | What the start is counted from. **Object timeline** counts from the moment the object appears, **Slide timeline** from the start of the slide. **Only from a trigger** waits for the learner | Leave **Object timeline**, unless the movement must follow a voice or something else on the slide |
| **Start** | The second when the movement begins, on that timeline | To choose the moment |
| **Path position** | **Relative to the object** starts the path from where the object is. **Fixed on the slide** leaves the path where you drew it | Keep it relative, so you can move the object and its path together |
| **Orient to path** | Turns the object to face the way it goes | Vehicles and arrows |
| **Reverse** | Goes from the end to the start | Something that arrives where you placed it |
| **Play back to start** | Goes there and comes back | A guard’s round |
| **Repeat** | How many times it goes | A conveyor belt |
| **Timed by** | Fixes the **Duration** in seconds or the **Speed** | **Speed** keeps two objects at the same pace on paths of different length |

The list beside **Duration** says how the speed varies. **Ease out** slows down at the end. **Linear** keeps the same pace.

**Point 1**, **Point 2** and the others hold the exact position of each point. The bin removes the path. **+ Add motion path** adds another one to the same object.

Some of these are also in **Animations > Motion Paths > Path Options**.

### When you move the bar of the object

With **Object timeline**, the path belongs to the object: if you drag the object’s bar in the timeline, the movement goes with it. With **Slide timeline**, the movement stays at its second, whatever you do with the bar.

If the message *The timeline ends before this start, so the path never plays* appears, start the path earlier or make the slide longer.

::: warning Slide timeline needs a recent version
A course with a path on the **Slide timeline** doesn’t open in CourseCraft 0.23.0 or earlier.
:::

## Start the movement with a click

A path normally starts by itself, at its second. It can wait for the learner instead.

1. In the card of the path, set **Starts** to **Only from a trigger**.
2. Select the button that should start it.
3. Add a trigger with the action **Move on path**. A **trigger** is a rule that says what happens when. See [Triggers](/docs/interact/triggers).

The action **Move back to start** brings the object home.

**When started again** decides what a second click does. **Stay at the end** leaves the object where it is. **Start over** goes from the beginning. **Move on from there** continues from the place it reached, as a counter does in a board game. It needs a path relative to the object.

::: tip Don’t let the movement carry the meaning alone
For people who ask their computer to reduce motion, the object is at the end of the path at once. Say in the text or in the voice where it went.
:::

**Related:** [Animate objects](/docs/motion/animations)
