---
title: Layers, extra sheets on top of a slide
description: Show tips, answers and pop-up windows without leaving the slide. Make a layer, open and close it with triggers, and decide what the slide does meanwhile.
---

# Layers

A layer is a transparent sheet that lies on top of a slide. What you put on it stays out of sight until something shows it, usually a click. With layers one slide can hold a question and its answer, three tips, or a window that asks *Are you sure?*

The slide itself is the **base layer**. It’s always there, under all the others.

![Three buttons with questions. Each click opens its own answer below, in place of the one before](images/layers-tabs.mp4)

## Make a layer and open it

1. In the **Slide Layers** panel, at the bottom right, choose **+ New layer**. You are now working on the layer, and the slide under it turns pale.
2. In **Properties**, give it a **Name** that says what it holds, such as *Too heavy*.
3. Add what the learner will see: a shape with text, a picture, anything. It goes on this layer only.
4. Go back to the slide with **Base**, above it.
5. Select the button that opens the layer. In the **Triggers** panel choose **+ Add trigger**, the action **Show layer**, and the layer. Then choose **Add**.
6. Press <kbd>F12</kbd> and click the button.

![A layer while you work on it. The names of the layers stand above the slide, the slide is pale, and the settings of the layer are on the right](images/layers-editing.webp)

::: warning Look where you are before you add something
The coloured name above the slide is the layer you are working on. If a new object seems to have gone, it is probably on another layer. Click the names one by one to find it. To move it, cut it with <kbd>Ctrl</kbd>+<kbd>X</kbd> (<kbd>⌘</kbd>+<kbd>X</kbd> on a Mac), choose the right layer and paste.
:::

**Show**, **Dim** and **Hide**, beside the names, decide how you see the slide while you work on a layer. They change nothing for learners.

### The second layer is quicker

When the first layer looks right, use it for the others:

1. Choose **Duplicate layer**, the two small sheets at the bottom of the panel.
2. Rename the copy and change its text.
3. Add a trigger to the next button.

You don’t have to close one layer before opening the next. A new layer hides the others by itself.

## Close a layer

Learners need a way back to the slide.

1. On the layer, draw a button with the label *Close*.
2. Add a trigger to it, with the action **Hide layer**. It already says **This layer**, the layer the button is on.

Other ways to close it: opening another layer, going to another slide, or the setting **Hide this layer** when its timeline ends, for a message that goes away after a few seconds.

## Open a window that must be answered

A **dialog** is a layer that comes forward and makes everything else wait. The slide goes dark, its clock stops and only the dialog can be clicked. Use it for a warning or a decision.

![A click opens a box in the middle of the darkened slide. The Close button takes it away](images/layers-dialog.mp4)

1. Make a layer with a box and at least one button to close it.
2. In **Properties > Layer**, set **Show as** to **Dialog**.
3. For **Dialog title**, choose the text object with the heading. For **Dialog description**, choose the one with the message. A screen reader, the program that reads the screen to blind people, says them when the dialog opens.

The <kbd>Esc</kbd> key closes a dialog too. Don’t count on it, because learners on a phone have no such key.

## Every setting of a layer

They are in **Properties > Layer** while you work on the layer. The small wheel beside its name opens the same ones in a window.

![The Layer settings window, with the name, the duration, Show as, and what happens while the layer shows](images/layers-settings.webp)

| Setting | What it does | When to use it |
|---|---|---|
| **Duration** | A layer has a timeline of its own, which starts when the layer opens | Animations or a recording on the layer |
| **Show as** | **Standard layer** or **Dialog** | See above |
| **Hide other layers** | Closes the other layers when this one opens. On at first | Turn it off for things that add up, such as three ticks on a map |
| **Hide objects on the base layer** | Only the layer is seen | A layer that fills the whole slide |
| **Pause the base timeline** | The animations, the recording and the clock of the slide wait | Any layer that opens while a voice is speaking |
| **Block clicks on the base layer** | Buttons on the slide don’t answer | When the learner must finish here first |
| **When its timeline ends: Hide this layer** | It closes by itself | Short messages, *Well done!* |
| **Allow seeking** | Whether the bar of the player moves this layer’s timeline. **Automatic** does it only if the layer pauses the slide | Leave it on **Automatic** |
| **When revisiting** | What happens when it opens again | See below |

To change the same setting in several layers, hold <kbd>Ctrl</kbd> and click them in the panel, then open the wheel.

### When a layer opens a second time

| Choice | What happens |
|---|---|
| **Automatic** | The timeline starts again. Cards already clicked stay as they were |
| **Start over** | The timeline starts again, and all objects go back to their first look |
| **Resume where it left off** | The timeline goes on from the point where the layer was closed |

A slide has the same choice, for when the learner comes back to it. It is in the [settings of the slide](/docs/slides/settings).

### Hide only some objects of the slide

While you work on a layer, the **Timeline** panel lists the **Base layer objects** too. The eye beside each one hides it while this layer shows, and only then. This is good for a picture you want to replace with a larger one.

## Keep layers in order

- Drag a layer up in the panel to bring it in front of the others.
- Double-click its name to rename it.
- Right-click it to copy it, then use **Paste** on another slide. It takes its objects and its own triggers along.
- The eye shows a second layer while you work, so that you can line things up. It changes nothing for learners.

If you delete a layer, CourseCraft also deletes the triggers that showed it. A line at the bottom of the window says how many. <kbd>Ctrl</kbd>+<kbd>Z</kbd> brings everything back.

## A layer, or a slide of its own?

Use a layer for something short that belongs to this slide. If it needs a minute of reading, or if you want it in the menu, make a new slide. To show a whole slide in a window over this one, use the action **Lightbox slide**.

## Next

- [Ready-made interactions](/docs/interact/ready-made): tabs and similar slides, with the layers already connected
- [States](/docs/interact/states), when only one object changes
