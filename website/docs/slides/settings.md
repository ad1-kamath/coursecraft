---
title: Slide size, background and slide settings
description: Choose the size of your slides, give them a colour, gradient or picture as background, and set how long a slide lasts and what happens on a second visit.
---

# Slide settings

This page is about the slide itself: its size, what is behind everything, and how it behaves when a learner arrives, waits or comes back.

## Choose the size of the slides

All the slides of a course have the same size. Choose it before you start: changing it later moves things around.

1. Choose **Design > Slide Size**.
2. Choose a **Preset**, or type the width and the height.
3. If the slides already have something on them, choose what happens to it under **Existing content**.
4. Look at the **Preview**, then choose **Apply**.

![The Slide size window with 4:3 Standard chosen, three choices for the existing content, and a preview with margins above and below](images/settings-size.webp)

| Preset | Good for |
|---|---|
| **16:9 HD** and **16:9 Full HD** | Almost every course. It fills computer screens, and phones held sideways |
| **16:10 Widescreen** | Laptops with a slightly taller screen |
| **4:3 Standard** and **4:3 Classic** | Old projectors and tablets, or slides that come from an old presentation |
| **1:1 Square** | Short lessons inside a page or a feed |
| **9:16 Portrait** | Courses made for phones held upright |

Learners don’t need a screen of exactly this size: the slide grows or shrinks to fit theirs. What matters is the shape.

| Existing content | What it does |
|---|---|
| **Scale to fit** | Makes everything smaller or larger so that nothing is cut. Leaves margins if the shape is different. The safe choice |
| **Fill slide** | Leaves no margins, but things near the edges can end up outside |
| **Keep as is** | Moves nothing. You arrange the slides yourself |

**Lock aspect ratio** keeps the shape when you type a width or a height. **Use as default for new courses** remembers the size for the next time.

## Change the background

For a colour, choose **Design > Background Styles** and click one of the squares. They come from your [theme](/docs/slides/themes). **Other colour** has all the rest, and **Use theme background** goes back. To change several slides together, select them in the Slides panel first.

It changes the open slide only. To change every slide, edit the background of the [slide master](/docs/slides/masters).

### Use a gradient or a picture

A **gradient** is a colour that turns slowly into another. Gradients and pictures are *layers*: sheets that lie on the background colour, under everything else on the slide.

1. Click an empty part of the slide, then open **Properties > Slide > Background**, on the right.
2. Choose **Add Layer**.
3. Under **Fill type**, choose what the sheet is made of.
4. Set its colours, and its **Opacity**: 100 % hides what is below, 20 % is a light veil.

![A slide with a gradient from white to purple, and beside it the settings of Layer 1 with its angle, two colours and opacity](images/settings-background.webp)

| Fill type | What you can set |
|---|---|
| **Solid** | One colour. Half transparent over a photo, it makes text easy to read |
| **Linear gradient** | Colours that change along a line, with its **Angle**. **Add colour** adds another |
| **Radial gradient** | Colours that change from a point towards the edges. **Centre X** and **Centre Y** move the point |
| **Picture** | A picture that is already in the course. **Fill** covers the slide, **Stretch** forces the picture into its shape, **Tile** repeats it. Grey until the course has a picture: [add one first](/docs/objects/pictures) |

You can have up to six layers. The arrows change their order, and the bin removes one. **Use theme** removes them all.

::: tip Text on a photo
Add the photo as a layer, then a second layer above it: **Solid**, in a dark colour, with an opacity of about 60 %. White text on it is easy to read.
:::

**Hide background graphics**, under **More…**, hides what the slide master draws on this slide, such as a logo.

## Set how the slide behaves

Click an empty part of the slide and look at **Properties > Slide > General**.

![The General section of the slide properties, with master, title, duration, when revisiting, hide from navigation and mouse cursor](images/settings-general.webp)

| Setting | What it does |
|---|---|
| **Master** | The [layout](/docs/slides/masters) the slide is built on |
| **Slide title** | The name in the menu and in the Course Map |
| **Duration** | How long the [timeline](/docs/motion/timeline) of the slide lasts. The slide doesn’t disappear at the end: it waits for the learner |
| **When revisiting** | What a learner finds when coming back to the slide. See below |
| **Hide from navigation** | Leaves the slide out of the menu. See [Add and arrange slides](/docs/slides/add) |
| **Mouse cursor** | What the pointer looks like on this slide. See below |

### When a learner comes back

| Choice | What happens |
|---|---|
| **Automatic** | The slide plays again from the beginning. Buttons already visited still look visited, and open panels are closed. Right for most slides |
| **Start over** | Everything goes back to how it was the first time. Good for an exercise to repeat |
| **Resume where it left off** | The slide goes on from the same moment, with the same panels open. Good for a slide with a long recording, or one from which learners go away to look at something |

Answers to questions are never erased by this setting.

### Go to the next slide by itself

Tick **Go on when the timeline ends**, further down in the section **Player overrides**. When the slide’s duration is over, the next one opens. An open question is waited for.

Use it for a series of slides that plays like a film. Where there is something to read, leave the choice to the learner: people read at very different speeds.

### Change the mouse pointer

Beside **Mouse cursor**, choose **Change…**. You can choose a ready-made pointer, such as **Crosshair** for a slide where people look for hazards, or **Import picture…** to use a small picture of your own, for instance a magnifying glass. Then click the picture under **Hotspot** to set the point that clicks.

**Hidden** shows no pointer at all. Use it only on slides where there is nothing to click.

## Change the player on one slide

The frame around the slides, with its buttons, menu and bar, is the **player**. You set it once for the whole course in [Layout and colours](/docs/player/look). In **Properties > Slide > Player overrides** you can make an exception for one slide. **Course default** means no exception.

| Setting | What it does on this slide |
|---|---|
| **Next unlocks** | When the learner can go on: **Always**, **When the timeline ends**, **When videos are watched** or when a variable is true. See [Moving between slides](/docs/player/navigation) |
| **Player bar** | Shows or hides the whole bar. Handy for a cover with its own Start button |
| **Navigation buttons** | Shows or hides **Previous** and **Next** |
| **Submit button** | Shows or hides **Submit**. Only on slides with a question |
| **Seekbar** | Shows or hides the bar with which learners move through the time of the slide |
| **Slide menu** | Shows or hides the menu |
| **Phone layout** | On a phone held upright, **Whole slide** shows it small but complete, **One column** puts the objects one under another |
| **Swipe Previous**, **Swipe Next** | Whether sliding a finger on a touch screen changes slide. Turn it off where people drag things |
| **Go on when the timeline ends** | Opens the next slide by itself |
| **Count in slide numbers** | Untick it, and the slide has no number and is left out of the total |
| **Show in answer review** | Only for questions. Untick it, and learners don’t see this question when they look back at the test |
| **Lock Next until a condition is true**, **Lock Previous until a condition is true** | Keeps the learner here until something happens, such as three buttons opened. You describe it as in [a trigger](/docs/interact/triggers) |

::: warning Always leave a way on
If you hide the buttons, put one of your own on the slide. If you lock **Next**, tell people what they have to do.
:::

## Next

- [Slide transitions](/docs/motion/transitions): how one slide gives way to the next.
- [Slide masters](/docs/slides/masters): the same background and logo everywhere.
