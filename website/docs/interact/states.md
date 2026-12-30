---
title: States, the different looks of an object
description: Let cards and buttons change when learners point at them, click them or finish with them. Add a state, change its look, and show it at the right time.
---

# States

A state is one look of an object. A card can be white at first, purple while the pointer is on it and green once it has been read. It stays one object in one place: only its look changes.

![Three cards. Fire turns green and says done after a click, Slips turns blue and back at each click, Lifting shows a warning](images/states-result.mp4)

## Show which cards have been opened

This is the most useful state of all. The learner sees at once what is still to be read.

1. Click the object, here the card *Fire*.
2. Open the **States** panel, under the slide beside **Timeline**.
3. Choose **+ Add state**, then **Visited**.
4. Choose **Edit state**. A bar above the slide says which state you are editing, and the other objects turn pale.
5. Change the look. In **Properties** choose a light green **Fill**, or type another text.
6. Choose **Done editing**.
7. Press <kbd>F12</kbd> and click the card.

![The slide while the Visited state of a card is edited. The card is green and says Fire, done, and the other cards are pale](images/states-edit.webp)

You didn’t need a trigger. **Visited** appears by itself after a click, and so do the other states marked **Auto**.

::: warning Always check which state you are editing
While the bar is there, every change belongs to that state alone. If you change a colour and it seems to vanish later, you probably changed it in another state. **Reset overrides** in the bar takes away all that is special in this state.
:::

## The states CourseCraft knows

These names have a meaning. Add one, choose its look, and it shows at the right moment.

| State | When it shows | Good for |
|---|---|---|
| **Normal** | At the start, and whenever no other state applies | Every object has it |
| **Hover** | While the pointer is over the object | Showing that it can be clicked |
| **Down** | While the mouse button is held down | The feeling of a press |
| **Visited** | After the first click, from then on | Cards, tabs and buttons to be opened one by one |
| **Selected** | After a click. A second click takes it away | Choices, such as *I need gloves* |
| **Disabled** | When a trigger sets it, or from the start. Clicks do nothing | A button that must wait |
| **Hidden** | When a trigger sets it, or from the start. The object isn’t there | Things that appear later |
| **Drag over** | While a dragged object is above this one | Bins and boxes in [drag and drop](/docs/interact/drag-and-drop) |

**Hidden** needs no preparation, so it isn’t in the **+ Add state** menu. **Drag over** is in the menu only when something can be dropped on the object.

New buttons already have **Hover**, **Down**, **Visited** and **Disabled**. If an object has both **Selected** and **Visited**, a click shows **Selected**.

On touch screens nothing can hover. Don’t put anything important in **Hover** alone.

## Make a state of your own

For everything else, invent a state and give it any name.

1. Select the object and choose **+ Add state > New state…**.
2. Type a name, such as *Too heavy*, and choose **Add**.
3. Change its look, with **Edit state** or with the settings beside the cards.

![The States panel with two states of a card, Normal and Too heavy, and the settings Fill, Text, Scale and Transition](images/states-panel.webp)

A state of your own never shows by itself. Add a [trigger](/docs/interact/triggers):

1. In the **Triggers** panel, choose **+ Add trigger**.
2. Choose the action **Change state**.
3. Choose the **Object**, then the **State**, *Too heavy*.
4. Complete **When**, for example **User clicks**, and choose **Add**.

The trigger can change *another* object too. A click on *Turn on* can put a lamp in the state *Lit*.

## What can change in a state

For the quick changes, use the settings in the panel:

| Setting | What it does |
|---|---|
| **Fill** | Another colour |
| **Text** | Other words, only in this state |
| **Scale** | A little larger or smaller, for example 105 % in **Hover** |
| **Transition** | The time the change takes, from **Instant** to 2 seconds |

With **Edit state** you can do more: move the object, turn it, resize it, or change its outline and other colours. In **Properties**, a dot marks what is different from **Normal**, and the arrow beside it takes the difference away.

For a picture, a state can show another picture. **+ Add state > Add states from pictures…** makes one state from each file you choose. A file called *hover* becomes the **Hover** state.

## Choose how an object starts

**Initial**, in the bar of the **States** panel, is the state at the start of the slide. Two common uses:

- **Hidden**: the object waits. Show it with a trigger that changes its state to **Normal**.
- **Disabled**: the button is there, pale, and can’t be clicked. When everything has been read, a trigger changes it to **Normal**.

Here is the second one, for a button *Go on* and three cards. The action is **Change state**, *Go on*, **Normal**. The event is **State changes** on a card. The condition is **All of**, with **Object visited** for each of the three cards. Add the trigger once for each card, because any of them can be the last.

## Manage the states

The **⋯** button on each state has the rest: **Duplicate**, **Rename…**, **Set as initial**, **Move left**, **Move right** and **Delete**. **Reset size and position** puts a state you moved back where **Normal** is. **Normal** can’t be deleted or renamed.

If you rename **Visited** or another state marked **Auto**, it no longer shows by itself. CourseCraft asks before it does that.

To put all objects back to their first look, use the action **Reset object states**.

## State or layer?

Use a state when one object changes. Use a [layer](/docs/interact/layers) when new things appear, such as a box with text, a picture and a button to close it.

## Next

- [Layers](/docs/interact/layers)
- [Every action, event and condition](/docs/interact/reference)
