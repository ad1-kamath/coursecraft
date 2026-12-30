---
title: Text boxes, tick boxes, sliders and dials for learners
description: Let learners type, tick, choose and slide in a course. Add a text entry, checkbox, radio buttons, a slider or a dial, and use what they answer.
---

# Typing, ticking and sliding

Some objects let the learner put something in: a word, a tick, a number. CourseCraft calls them inputs. Each one keeps its answer in a [variable](/docs/interact/variables), a box with a name, so that the course can use it later.

![The learner chooses Late shift, ticks a box, moves a slider to 12 and turns a dial to 18. The numbers in the text follow](images/inputs-all.mp4)

| Object | The learner… | The variable holds | Good for |
|---|---|---|---|
| **Text Entry** | types | the text | A name, a short answer, a note |
| **Checkbox** | ticks or unticks | **True** or **False** | *I have read the rules* |
| **Radio Buttons** | chooses one of several | the value of that choice | A shift, a department, a language |
| **Slider** | drags along a line | a number | *How sure are you, from 0 to 10?* |
| **Dial** | turns a pointer | a number | A temperature, a pressure, a volume |

These objects collect answers but don’t mark them. For right and wrong, points and attempts, use a [question](/docs/questions/add).

## Add one

1. Choose it from the ribbon. The first three are in **Insert > Input**, the slider and the dial in **Insert > Sliders & Markers**.
2. The object appears in the middle of the slide. Drag it to its place and resize it with its handles.
3. In **Properties**, scroll to **Behaviour** and set it up. The settings of each one are below.
4. Open the **Variables** panel. There is a new variable, such as `slider`. Click the pencil beside it and give it a name you’ll understand later, such as `Boxes`.

To use a variable you already have, choose it from the **Variable** list in **Behaviour**. Two objects with the same variable show the same answer, even on different slides.

::: tip Tell learners what the object is for
A slider without words means nothing. Put a text beside it, and write a **Description** under **Accessibility** in **Properties**: a screen reader says it to people who can’t see the slide.
:::

## Text entry

| Setting | What it does |
|---|---|
| **Placeholder** | The pale words in the empty box, such as *Type here*. They go away when the learner types |
| **Multiline** | Room for several lines. Make the box taller too |
| **Max chars** | The most letters it takes. 0 means no limit |

The text is kept when the learner presses <kbd>Enter</kbd> or clicks anywhere else. If they type a name and click *Continue* at once, the name is kept first, then the button does its work.

To make sure they write something, start the *Continue* button in the state **Disabled**. Then add a trigger: **Change state**, *Continue* to **Normal**, when **Variable changes**, `FirstName`. The button wakes up when there is a text. Tell learners to press <kbd>Enter</kbd> after typing, or they may wait for a button that is still grey.

There is no special box for numbers: the answer is always a text. To get a number you can calculate with, use a slider or a dial.

## Checkbox

It has one setting, **Label**, the words beside the box. A click on the words counts too.

For a list where several answers are possible, add one checkbox for each.

## Radio buttons

Of radio buttons only one can be chosen. A click on another moves the dot.

![The Behaviour settings of radio buttons. Each option has its words, a short value, arrows to move it and a cross to remove it](images/inputs-radio.webp)

- Each option has two boxes. The first holds the words learners read. The second holds the **value**, a short word that goes into the variable. Triggers look at the value: *if Shift equals late*.
- **+ Add option** adds one, up to 20. There are always at least two.
- The arrows change the order, the cross removes an option.

When the slide opens, the chosen option is the one whose value is in the variable. To start with *Late shift* chosen, open the **Variables** panel and write `late` as the starting value. To start with none, leave it empty. If you change the value of the option chosen at the start, the starting value changes with it.

## Slider

| Setting | What it does |
|---|---|
| **Min**, **Max** | The numbers at the two ends |
| **Step** | The size of each jump. With 5 the learner gets 0, 5, 10… |
| **Direction** | **Horizontal** or **Vertical** |
| **Handle size** | The size of the round part. Larger is easier on a phone |

The starting place comes from the variable. To begin in the middle, give the variable a starting value of 5.

## Dial

A dial has **Min**, **Max** and **Step** too, and two more settings: **Start angle** and **End angle** say where the pointer stands at the lowest and the highest number. 0 is straight up, and the first values, -135° and 135°, leave a gap at the bottom like on a cooker.

## Use the answer

- **Show it.** Type the name of the variable between percent signs in any text: *Boxes to carry each day: %Boxes%*. It changes while the learner moves the slider.
- **React at once.** Use the event **Variable changes** in a [trigger](/docs/interact/triggers). For a slider or a dial, **Slider is released** is often better: it waits until the learner lets go.
- **Decide later.** Add a condition to the next button, such as *if Lunch is True*.

Here is a message for people who carry too much. The action is **Show layer** *Ask for help*, the event **Slider is released**, the condition `Boxes` `>` 10. A second trigger, **Hide layer** if `Boxes` `<=` 10, takes it away again.

Everything works with the keyboard: <kbd>Tab</kbd> goes from one object to the next, <kbd>Space</kbd> ticks a box, and the arrow keys move sliders, dials and radio buttons.

## Next

- [Variables](/docs/interact/variables)
- [Every action, event and condition](/docs/interact/reference)
- [Questions of your own design](/docs/questions/custom), to mark what learners put in
