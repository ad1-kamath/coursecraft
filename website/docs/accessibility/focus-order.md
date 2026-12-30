---
title: Set the keyboard and reading order of a slide
description: Let learners take your course without a mouse. Set the order in which Tab reaches the buttons, and the order in which a screen reader reads a slide.
---

# Keyboard and reading order

Some people move through a course with the keyboard only. Others listen to it. For both, a slide is not a picture but a list, one thing after another, and the order of that list matters.

## What the keyboard does

Learners press <kbd>Tab</kbd> to go from one button to the next. A frame shows where they are. This place is called the **focus**. <kbd>Enter</kbd> or <kbd>Space</kbd> does the same as a click, and <kbd>Shift</kbd>+<kbd>Tab</kbd> goes back.

![Tab moves a dark frame over the buttons Trips, Lifting and Spills, and then to Spot the hazards](images/focus-order-keyboard.mp4)

You don’t have to build any of this. Buttons, questions, boxes to type in and every object with a click [trigger](/docs/interact/triggers) can be reached. In a question the arrows move between the answers, or move the piece to drag.

## Set the order

At first, <kbd>Tab</kbd> follows the order in which you put the objects on the slide. If you added the first button last, it comes last.

1. Open the slide and choose **Home > Focus Order**.
2. Drag a row to its place. Or click it and use **Move Up** and **Move Down**.
3. Choose **Apply order**.

![The Focus Order window. The rows of the Base layer come first, and those of the layer About this course after them](images/focus-order-window.webp)

The order should be the one in which people read: from the top down, and the button to go on at the end. **Reset to default order** goes back to the start.

The window lists only what the keyboard can reach, so texts and pictures aren’t there. Each [layer](/docs/interact/layers) has its own part, and rows can’t move from one to another. If it says **Nothing on this slide can take keyboard focus**, there is nothing to put in order.

You find the same list in **Properties > Slide > Accessibility**, where each move counts at once. Objects on a [slide master](/docs/slides/masters) have no order of their own.

## The order for a screen reader

A screen reader reads the slide in this order:

1. The title of the slide, from **Slide title** in **Properties > Slide**, even when it isn’t written on the slide.
2. The buttons you put in order in **Focus Order**, if you did.
3. Texts and pictures, from the one at the back to the one at the front.
4. The question, with its answers.
5. The other buttons.
6. The open layers.

To change when a text or picture is read, change its place from back to front:

1. Look at the **Timeline**. The bottom row is at the back and is read first.
2. Right-click the object and choose **Arrange**, then **Send backward** to have it read sooner, or **Bring forward** to have it read later.

This also decides what covers what, so look at the slide afterwards.

::: tip Use Focus Order only where you need it
Buttons you put in order there are read before the texts of the slide. If the order is already right, leave it.
:::

## Leave decorative things out

Lines, backgrounds and ornaments only slow people down. Right-click them, choose **Accessibility…** and tick **Decorative**. [Describe pictures](/docs/accessibility/alt-text) says when.

Never do it with a button: a decorative object can’t be reached with <kbd>Tab</kbd>.

## Things to avoid

- **Double-click.** No key does the same. Add a trigger for a click or a key.
- **Tips that only appear under the mouse.** They also appear when the focus arrives, but not on a phone. Put what matters on the slide.
- **Your own keys that take over the usual ones.** <kbd>Tab</kbd>, <kbd>Enter</kbd>, <kbd>Space</kbd> and the arrows already have a job.

## Try it

1. Press <kbd>Shift</kbd>+<kbd>F12</kbd> to preview the course.
2. Take it with <kbd>Tab</kbd>, <kbd>Enter</kbd> and the arrows only. Can you always see where you are? Can you open and close every layer?

To hear it, publish the course and open it in a browser with a screen reader. The preview shows the focus, but doesn’t speak to screen readers. See [Make a course everyone can use](/docs/accessibility/check).
