---
title: Components, objects that change everywhere at once
description: Repeat a group of objects on many slides and update them all together. Make a component, insert copies, change the text in one copy or edit the original.
---

# Components

A component is a group of objects you repeat on several slides, such as a box with a safety tip. All its copies follow one original: change the colour there, and it changes in every copy.

Each copy can still have its own text. That is the difference from a picture you paste thirty times.

## Make a component

1. On a slide, make the objects once: for example, a coloured box with text and a sun beside it.
2. Select them all: drag a frame around them with the mouse, starting from an empty point.
3. Choose **Insert > Components**.
4. Type a name, such as *Safety tip*, and choose **Save component**.

![The Components window, with a field for the name at the top and the component Safety tip in the list, with one copy](images/components-list.webp)

The objects stay where they are. They are now the first copy.

## Put a copy on another slide

1. Open the slide.
2. Choose **Insert > Components**.
3. Beside the component, choose **Insert copy**.

The copy arrives in the same place as in the original. Drag it where you need it. You can also copy and paste one from another slide.

## Change one copy

To write another tip on this slide, double-click the box to select it inside the copy, then double-click again to change its text. Only this copy changes.

Text, pictures, colours, size and position can all be different in a copy. What you didn’t touch goes on following the original.

![The copy on another slide says Look both ways, and the Component section in Properties shows Own text and the button Same as the component](images/components-copy.webp)

The **Component** section, near the bottom of **Properties > Object**, says what is different here:

| You see | What it does |
|---|---|
| **Own text**, **Own picture**, **Own fill**, **Own visibility**, **Own look or place** | Names what this copy changed. **Same as the component** beside it takes the original again |
| **Own triggers** | Appears when you changed what the copy does on a click |
| **Reset the whole copy** | Makes the copy equal to the original in everything. Appears with the whole copy selected |
| **Edit original** | Opens the original |
| **Detach** | Turns the copy into ordinary objects. They no longer follow the original |

To select the whole copy, click it once. To select one object in it, double-click that object.

## Change all copies at once

1. Select a copy and choose **Edit original** in **Properties > Object**, or choose **Insert > Components** and **Edit original**.
2. Change what you want: the colour, the size, an icon.
3. Choose **Close component**, at the top left.

![The box of the original becomes green. After Close component, the box is green on two slides, and each keeps its own text](images/components-edit.mp4)

If you changed something in a copy yourself, it keeps your version. A copy with its own text gets the new colour, not the new words.

You can add objects to the original too, and they appear in every copy. Some things can’t be part of a component: they are grey in the **Insert** tab while the original is open.

## Rename or delete a component

In **Insert > Components**, **Rename** changes its name, and **Delete…** asks what to do with the copies:

- **Delete, keep the copies** leaves the objects on the slides, as ordinary objects.
- **Delete the copies too** removes them from every slide.

## Component, master or template?

| You want | Use |
|---|---|
| The same thing on **every** slide, in the same place | [Slide masters](/docs/slides/masters) |
| The same thing on **some** slides, with its own words | A component |
| A whole slide to start others from, which then go their own way | [A template](/docs/slides/designs) |

A component belongs to the course where you made it. When you copy a slide with a copy of it into another course, the component goes with it.
