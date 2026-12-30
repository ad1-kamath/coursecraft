---
title: Write alt text for the pictures of a course
description: Describe pictures for learners who can’t see them. Where to write alt text in CourseCraft, how to write it well and when to mark a picture as decorative.
---

# Describe pictures

A person who can’t see a picture hears a short description in its place, read aloud by their screen reader. It’s called **alt text**, short for *alternative text*. Without it, they only learn that there is a picture.

## Describe a picture

1. Click the picture.
2. In **Properties > Object**, scroll down to **Picture**.
3. Write the description in the box under **Alt** and press <kbd>Enter</kbd>. <kbd>Shift</kbd>+<kbd>Enter</kbd> starts a new line.

![A picture of a worker stepping over a cable is selected. In Properties, the box under Alt holds its whole description](images/alt-text-picture.webp)

## Write a good description

Ask yourself what the learner would miss without the picture, and say that. One sentence is usually enough.

| Picture | Too little | Good |
|---|---|---|
| A worker stepping over a cable | *Worker* | *A worker about to trip over a cable and an open box* |
| A photo of the fire door | *IMG_2041* | *The fire door, with a green sign above it and nothing in front* |
| A screenshot of the booking form | *Screenshot* | *The booking form, with the date field in red because it is empty* |

- Don’t begin with *Picture of*. The screen reader already says it is one.
- If the picture has words in it that matter, write them in the description.
- If the slide already says it all beside the picture, mark the picture as decorative.
- In a question, don’t give the answer away.

The same picture can need different words on another slide. A photo of a kitchen may be about the clean floor, or about the missing gloves.

## Skip what is only decoration

A background, a line or a pattern has nothing to say. Hearing it described is tiring.

1. Right-click the object and choose **Accessibility…**.
2. Tick **Decorative**.

![The Accessibility section of Properties, with the box Description and the tick box Decorative marked](images/alt-text-decorative.webp)

Screen readers now pass over it. Don’t do it with something people must click: a decorative object can’t be reached from the keyboard.

## Describe other objects

The box **Description** in the same section works for every kind of object:

| Object | What to write |
|---|---|
| Icon or shape without text | What it means here, such as *Completed*. Without a description it’s passed over in silence |
| Button with only an icon | What it does: *Close*, not *Cross* |
| Video | What it shows, in a sentence. The words spoken go in the [captions](/docs/media/captions) |
| Chart | What it proves: *Accidents fell by half in three years* |
| Table | What it is about |

Text boxes, and buttons with words on them, need nothing. Their text is read as it is.

A picture has both boxes. Use **Alt**. If you fill in **Description** too, that one is read in its place.

::: details When an object changes its look
An object with [states](/docs/interact/states) can have a description for each. Open the **States** tab, choose the state and then **Edit state**. In **Properties**, under **Accessibility**, write in **Description** what the learner should hear then, for instance *Step 1, done*. Leave it empty to use the usual one. The looks for the mouse over the object and the button held down are never read.
:::

## Find the pictures without a description

**File > Check Course > Accessibility** lists them all, slide by slide. Click one to go to it. See [Make a course everyone can use](/docs/accessibility/check).

## Get suggestions from AI

If you have [set up AI](/docs/ai/setup), it can write a first version for all the pictures that have none.

1. Choose **AI > Suggest Alt Text**. The same window opens from **Suggest alt text…** in Check course.
2. Choose **Suggest**. The pictures, with a little of the text beside them, go to the AI you chose.
3. Read each suggestion beside its picture and correct it. Remove the tick from those you don’t want.
4. Choose **Apply**.

For a single picture, use **Suggest**, above the box on the right.

::: warning Read them all
An AI describes what it sees. It doesn’t know why you put the picture there, and it can be wrong.
:::
