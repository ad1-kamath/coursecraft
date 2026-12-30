---
title: Buttons in a course, what they do and how they look
description: Draw a button, write its label, give it a job and choose its style. Turn any object into a button, or let learners pick one of several.
---

# Buttons

A button is a labelled box that learners click to make something happen. It already behaves like one: it changes shade when the pointer is over it and while it is pressed, and learners can reach it with the keyboard. What it *does* is up to you, with a [trigger](/docs/interact/triggers).

## Add a button

1. Choose **Insert > Button**.
2. Drag on the slide to draw it, as large as you want. A single click gives you one of the usual size.
3. Double-click it and type the label. Click somewhere else to finish.

![The Button command, then a drag on the slide that draws a button. A double-click opens the label, which becomes Read more](images/buttons-draw.mp4)

A good label says what happens: *Read more*, *Show the answer*, *Start the test*. *Click here* tells nothing to a person who listens to the page with a screen reader, a program that reads the screen aloud.

## Give it a job

A new button does nothing until you give it a trigger.

1. Select the button.
2. In the **Button Tools > Format** tab, choose **On Click**. The **New trigger** window opens, with this button already chosen.
3. Choose what happens, such as **Jump to slide** or **Show layer**, and complete it.
4. Choose **Add**, then press <kbd>F12</kbd> to try it.

| You want a button that… | Action | Settings |
|---|---|---|
| goes to the next slide | **Jump to slide** | Target **Next** |
| goes back to the menu slide | **Jump to slide** | Target **Specific slide** |
| opens more text | **Show layer** | The layer with the text |
| closes that text | **Hide layer** | **This layer** |
| opens a website | **Open URL** | The address, starting with `https://` |
| plays a recording | **Play media** | The audio or video |
| ends the course | **Exit course** | None |

All the others are in [Every action, event and condition](/docs/interact/reference).

## Change how it looks

Select the button to see the **Button Tools > Format** tab.

![The Format tab of a button, with the groups Action, Button Icons, Button Styles, Arrange and Align, and Size and Position](images/buttons-ribbon.webp)

| Command | What it does |
|---|---|
| **Quick Styles** | Ready looks in the colours of your theme: full, pale or outlined. **More options…** opens every setting |
| **Button Fill** | The colour inside |
| **Button Border** | The line around it: its colour, thickness and dashes |
| **Button Effects** | Shadow, glow and similar effects |
| **Icons** | Puts a small picture beside the label, such as an arrow |
| **Align Icon** | Moves the icon with each click: left, right, above, then the icon without the label |
| **Icon Colour** | Opens the colour of the icon in **Properties** |
| **Remove Icon** | Takes the icon away |
| **Arrange** | Brings the button in front of other objects or behind them |

The label is ordinary text. Change its font, size and colour in **Home > Font**.

A button keeps a colour of its own for the moments when the pointer is over it, when it is pressed and after it has been visited. To change those looks, open the **States** panel. See [States](/docs/interact/states).

To give several buttons the same look, select one, choose **Home > Format Painter** and click another.

## Let learners choose one of several

In a **selection group** only one button at a time stays chosen. When the learner clicks another, the first lets go.

![Three buttons with possible answers. Each click makes one button dark, and the one chosen before goes back to normal](images/buttons-group.mp4)

1. Select all the buttons of the group. Hold <kbd>Shift</kbd> and click each one, or drag a box around them.
2. Choose **Button Tools > Format > Selection Group**.
3. Type a name for the group, such as *Answers*, and choose **Create**.

CourseCraft adds a **Selected** state to each button, which is the dark look in the film. You can change it like any other state.

To put another button in the group later, select it and choose **Selection Group > Add to**. **Remove from group** takes it out. All the buttons of a group must be on the same layer. In **Properties** the name of the group stands beside **Selection group**.

To use the choice, add a trigger with the condition **Object state**: *if I ask for help is Selected*. If you want a score too, use a [question](/docs/questions/add) instead: it does all this for you.

## Turn something else into a button

Any object can be clicked. A picture, a shape or an icon with a **User clicks** trigger works like a button: the pointer becomes a hand over it.

For several objects that must act as one, such as a picture with its caption:

1. Select them and press <kbd>Ctrl</kbd>+<kbd>G</kbd> (<kbd>⌘</kbd>+<kbd>G</kbd> on a Mac) to group them.
2. In the **Format** tab, choose **Make button from group**.

Now a click or a pointer over one part counts for the whole group. **Remove button behaviour** undoes it.

## Next

- [States](/docs/interact/states), to decide how a button looks when it is pressed, chosen or visited
- [How triggers work](/docs/interact/triggers)
- [How learners move](/docs/player/navigation), for the Next and Previous buttons around the slide
