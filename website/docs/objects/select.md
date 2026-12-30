---
title: Select, move and arrange objects on a slide
description: How to select objects on a CourseCraft slide, move, resize, rotate and line them up, group and lock them, and use guides, the grid and the rulers.
---

# Select, move and arrange

Everything you place on a slide is an **object**: a text, a shape, a picture, a button. You work with all of them in the same way. First you select one, then you change it.

## Select an object

Click it. A frame with small handles appears around it, and **Properties**, on the right, shows its settings.

![A selected card with a numbered mark beside each kind of handle, and a second card that is not selected](images/select-handles.webp)

1. A **corner handle** changes the width and the height.
2. A **side handle** changes only one of the two.
3. The **round handle** turns the object.
4. The **orange diamond**, which some shapes have, changes a detail of the shape, such as how round its corners are. See [Shapes](/docs/objects/shapes).

To select nothing, click an empty part of the slide or press <kbd>Esc</kbd>.

::: tip Can’t click it because something covers it?
Every object also has a row in the **Timeline**, below the slide. Click the row to select the object.
:::

## Select several objects

Do this to move, colour or line up many objects at once.

- **One by one:** click the first, then hold <kbd>Shift</kbd> and click the others. Click a selected one again to leave it out.
- **All in an area:** press on an empty part of the slide and drag a box. Drag it downwards, and everything it touches is selected. Drag it upwards, and only what is entirely inside: the box then has a dashed line. Hold <kbd>Shift</kbd> to add to what is already selected.
- **Everything on the slide:** press <kbd>Ctrl</kbd>+<kbd>A</kbd> (<kbd>⌘</kbd>+<kbd>A</kbd> on a Mac; everywhere on this page, use <kbd>⌘</kbd> in place of <kbd>Ctrl</kbd>).

What you change in Properties now changes all the selected objects. A dash in a box means that their values differ.

## Move an object

Drag it. Thin green lines, the **smart guides**, appear when its edge or its centre lines up with another object or with the slide. The object stops there by itself. With three or more objects, numbers show when the gaps between them are equal.

![Three cards at different heights. The card Help is dragged until a line shows that it is level with Smile, then Listen is dragged between them until the two gaps both read 141](images/select-guides.mp4)

| To | Do this |
|---|---|
| Move in a straight line | Start dragging, then hold <kbd>Shift</kbd> |
| Move freely, without stopping at the guides | Start dragging, then hold <kbd>Ctrl</kbd> |
| Move by one pixel | Press an arrow key |
| Move by ten pixels | Hold <kbd>Shift</kbd> and press an arrow key |

A **pixel** is one of the tiny dots that make a picture on a screen. A new slide is 1280 pixels wide and 720 high.

## Resize and turn

- **Resize:** drag a handle. Hold <kbd>Shift</kbd> on a corner to keep the proportions, so that a face in a picture doesn’t become wide or thin.
- **Turn:** drag the round handle. Hold <kbd>Shift</kbd> to turn in steps of 15 degrees.

From the keyboard, hold <kbd>Ctrl</kbd> and press an arrow key:

| Keys | What happens |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>→</kbd> or <kbd>←</kbd> | The object gets one pixel wider or narrower |
| <kbd>Ctrl</kbd>+<kbd>↓</kbd> or <kbd>↑</kbd> | It gets one pixel taller or shorter |
| The same with <kbd>Shift</kbd> | Ten pixels at a time |

The top left corner stays where it is. With **Lock aspect ratio** ticked, as described below, both sides change together.

With several objects selected, the handles around them resize all of them together. The keys change each one by the same number of pixels.

## Set an exact size and position

Useful when three cards on three slides must sit in exactly the same place.

1. Select the object.
2. In **Properties**, on the **Object** tab, find **Size and Position**.
3. Type the numbers. **X** is the distance from the left of the slide, **Y** the distance from the top.
4. Choose **More…** for the other settings.

![The Size and Position settings: position 110 and 270, size 240 by 180, rotation and timing, then Lock aspect ratio and From](images/select-size.webp)

| Setting | What it does |
|---|---|
| **Position** | Where the object is, in pixels |
| **Size** | **W** is the width, **H** the height |
| **Rotation** | How much it is turned, in degrees |
| **Aspect > Lock aspect ratio** | When you change the width, the height follows, and the other way round |
| **From** | Whether X and Y measure to the **Top left corner** of the object or to its **Centre** |
| **Scale width**, **Scale height** | The size as a percentage. For a picture, 100% is its original size |
| **Flip** | Turns it over, like in a mirror: left to right, or top to bottom |
| **Lock** | Protects it from changes. See below |

**Timing**, in the middle, says when the object appears on the slide. [The timeline](/docs/motion/timeline) explains it.

X, Y, width and height are in the ribbon too, on the **Format** tab that appears when you select an object.

## Line up objects

When you want a neat row and don’t want to do it by eye:

1. Select the objects.
2. In the ribbon, open the **Format** tab and choose **Arrange**. It is also in **Home > Drawing**.
3. Choose how to line them up, for example **Align top**.
4. Choose **Arrange** again, then **Distribute horizontally**, to make the gaps equal.

![Three cards are selected and the Arrange menu is open, with Align top under the pointer](images/select-arrange.webp)

| Command | What it does |
|---|---|
| **Align left**, **Align centre**, **Align right** | Lines up the left edges, the centres or the right edges |
| **Align top**, **Align middle**, **Align bottom** | Lines up the tops, the middles or the bottoms |
| **Distribute horizontally**, **Distribute vertically** | Makes the gaps equal. The first and the last object stay where they are, so you need at least three |
| **Match width**, **Match height** | Gives all the objects the width or the height of the one you selected first |
| **Align to slide** | While this is ticked, the align commands use the edges of the slide. Tick it to put one object in the exact centre |

## Put one object in front of another

Objects lie on each other like sheets of paper, and the newest is on top. If a shape covers your text, send the shape back.

Right-click the object and choose **Arrange**, then:

- **Bring to front** or **Send to back**: above or below everything else.
- **Bring forward** or **Send backward**: one step at a time.

The rows of the Timeline follow the same order: the top row is the object in front.

## Keep objects together in a group

A **group** is a set of objects that move and resize as one, such as a card made of a shape, an icon and a text.

1. Select the objects.
2. Press <kbd>Ctrl</kbd>+<kbd>G</kbd>, or choose **Group** in the **Format** tab.

A click now selects the whole group. To change one object inside it, double-click that object.

To take the group apart, press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd>. If you change your mind, **Regroup** puts the same objects together again.

**Make button from group** turns the whole group into something learners can click. [Buttons](/docs/interact/buttons) explains it.

## Copy and duplicate

| To | Do this |
|---|---|
| Make a copy beside the original | Press <kbd>Ctrl</kbd>+<kbd>D</kbd> |
| Drag a copy away | Hold <kbd>Alt</kbd> and drag the object |
| Copy, cut and paste | <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>Ctrl</kbd>+<kbd>X</kbd>, <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Delete | Press <kbd>Delete</kbd> |

An object pasted on another slide lands in the same place it had on the first, so buttons don’t jump around from slide to slide.

If you paste into a course with another theme, the object takes the colours and fonts of that theme. To keep its own, open the arrow under **Home > Paste** and choose **Keep Source Formatting**. [Text boxes and formatting](/docs/objects/text) describes the other choices.

## Lock or hide an object while you work

Each row of the Timeline has two small signs before its bar.

![The Timeline with an eye and a padlock on each row. Help is hidden, Smile is locked, and Show all and Unlock all have appeared above](images/select-lock.webp)

1. The **eye** hides the object, so that you can reach what is under it.
2. The **padlock** locks it. A locked object can’t be moved, resized, changed or deleted until you unlock it. Good for a background picture you keep dragging by mistake.

Click the sign again to go back, or choose **Show all** or **Unlock all** above the rows.

::: warning Learners don’t see a hidden object either
If the eye is closed when you publish, the object starts hidden in the course too. Before you publish, look for **Show all** above the Timeline.
:::

## Use the grid, the rulers and your own guides

Smart guides are enough for most slides. For a strict layout, open the **View** tab. The group **Show** has these:

| Command | What it does |
|---|---|
| **Rulers** | Shows a ruler, in pixels, along the top and the left of the slide |
| **Grid** | Covers the slide with evenly spaced dots |
| **Guides** | Shows the lines you have placed yourself |
| **Snap to Grid** | Objects you move stop at the dots of the grid |
| **Snap to Guides** | Objects you move stop at your guides and at other objects. It is on from the start |
| **Show objects off the slide** | Shows what lies outside the edges of the slide |

To place a guide, turn on **Rulers**, press on a ruler and drag the line onto the slide. To remove it, drag it back to the ruler.

![A slide with rulers. A vertical and a horizontal guide cross at the top left corner of the first card](images/select-rulers.webp)

A guide shows on every slide, so your titles can start at the same place everywhere. For a guide on one slide only, or at an exact number, click the small arrow at the bottom right of the **Show** group. In the **Grid and Guides** panel you can change the **Spacing** of the grid, type the position of each guide, and tick **New guides on this slide only**.

Learners never see the grid, the rulers or the guides.

## Keep objects outside the slide

You can drag an object into the grey area around the slide. Learners don’t see it there. People use this area for two things: to park pieces they may need later, and as the starting point of an object that flies in along a [motion path](/docs/motion/paths).
