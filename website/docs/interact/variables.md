---
title: Variables, what a course remembers
description: Keep a learner’s name, a count of clicks or a yes or no. Create a variable, change it with a trigger, show it in a text and use it to decide what happens.
---

# Variables

A variable is a box with a name on it, where the course keeps one thing: a name, a number, or a yes or no. The course can look in the box at any moment, on any slide. That is how it can greet Anna by name, count to three, or open a door only when a key has been found.

![Anna types her name. The next slide greets her and counts the places she clicks, up to three of three](images/variables-result.mp4)

This page builds that example.

## Create a variable

1. Open the **Triggers** panel and choose **Variables**, or the **{ }** button when the panel already has triggers. The **Variables** panel opens beside it.
2. Choose **+ Add variable**.
3. Type a **Name**. Use letters, numbers, `_` and `-`, and no spaces: `Visits`.
4. Choose the type, here **Number**.
5. Give the value it has at the start, here 0.
6. Choose **Add**.

![The Variables panel with the form for a new variable. Its name is Visits, its type Number and its value 0](images/variables-add.webp)

There are three types:

| Type | Holds | Good for |
|---|---|---|
| **Number** | 0, 3, 12.5, -4 | Points, clicks, prices, ages |
| **Text** | Any words | A name, a department, an answer |
| **True/false** | One of two values, **True** or **False** | *Has read the rules*, *is a manager* |

Choose the type before you use the variable. Once a trigger or an object uses it, the type can’t change. The name can, with the pencil, and CourseCraft corrects it everywhere.

## Ask the learner for a value

Objects where learners type, tick or slide keep the answer in a variable, and create it for you.

1. Choose **Insert > Input > Text Entry**. A box to type in appears on the slide.
2. In the **Variables** panel there is now a `text_entry`. Click its pencil and call it `FirstName`.

[Typing, ticking and sliding](/docs/interact/inputs) shows all these objects.

The course keeps the text when the learner presses <kbd>Enter</kbd> or clicks anywhere else, so a click on *Continue* right after typing keeps it too.

## Show it in a text

Type the name between two percent signs, in any text on any slide:

> Good morning, %FirstName%! You have seen %Visits% of 3 places.

On the slide you see the signs. In the preview and in the course, learners see the values.

Capital letters count: `%firstname%` isn’t `%FirstName%`. To avoid mistakes, place the cursor in the text and choose **Insert > Special Text > Reference**, or choose **Copy reference** in the **⋯** menu of the variable and paste it.

A number can also show with two decimals, as a price, or with a mark between the thousands. [Links, symbols and values in text](/docs/objects/special-text) shows how.

## Change it with a trigger

To add 1 to `Visits` when the learner clicks *Reception*:

1. Select the card and choose **+ Add trigger**.
2. Choose the action **Set variable**.
3. **Variable** is `Visits`, **Operator** is **Add (+)** and **Value** is 1.
4. Leave **User clicks** *Reception*.
5. A second click on the same card must not count. Tick **Enable condition** and choose **Object visited**, *Reception*, **has not been visited**.
6. Choose **Add**. Then copy the trigger to the other two cards, as shown in [How triggers work](/docs/interact/triggers).

![The trigger that adds 1 to Visits when the user clicks Reception, if Reception has not been visited](images/variables-set.webp)

### All the ways to change a variable

| Operator | What it does | 10, with the value 4 |
|---|---|---|
| **Assign (=)** | Puts the new value in place of the old | 4 |
| **Add (+)** | Adds | 14 |
| **Subtract (-)** | Takes away | 6 |
| **Multiply (*)** | Multiplies | 40 |
| **Divide (/)** | Divides. Dividing by 0 does nothing | 2.5 |
| **Remainder (modulo)** | What is left after dividing | 2 |
| **Smaller of the two (min)** | Keeps the smaller one. Good for *no more than* | 4 |
| **Larger of the two (max)** | Keeps the larger one. Good for *no less than* | 10 |
| **Round to decimals** | Rounds, with as many decimals as you say | 10 |
| **Remove the sign (absolute)** | Turns -10 into 10 | 10 |

The others need another type. **Toggle** is for **True/false** and turns true into false and false into true. **Append text** is for **Text** and adds words at the end.

**Source** says where the value comes from:

- **A value**: what you type.
- **Another variable**: what is in that variable now. `Total` can be multiplied by `People`.
- **A random number**: a whole number between two others, both included. Between 1 and 6 it is a dice.

A longer sum is a row of triggers with the same event, from top to bottom. For the price of a trip: **Assign** `Total` the value of `Nights`, then **Multiply** it by 90, then **Add** 40 for the train.

## Use it to decide

The button *Finish* must work after three visits. Add a trigger to it, tick **Enable condition**, choose **Compare variable** and complete the line.

![The condition compares the variable Visits with the value 3. The summary says Jump to next slide when the user clicks Finish if Visits is at least 3](images/variables-condition.webp)

The signs mean:

| Sign | Meaning |
|---|---|
| `==` | is the same as |
| `!=` | is different from |
| `<` | is less than |
| `<=` | is at most |
| `>` | is more than |
| `>=` | is at least |

For texts there are words instead, such as **contains**, **starts with** and **is empty**. The ones with **(ignore case)** don’t mind capital letters. Use **equals (ignore case)** for anything a learner types, because many will write *anna*.

Instead of **A value** you can choose **Another variable**, to compare two of them.

A variable can also start something. With the event **Variable changes**, a trigger runs as soon as the value is different: *Show layer Well done when Visits changes, if Visits >= 3*.

## Values CourseCraft keeps for you

The **Built-in** tab of the panel lists 44 variables the course fills in by itself. Use them in texts and conditions like your own. Triggers can’t change them.

| Group | For example | It holds |
|---|---|---|
| **Course** | `Course.Progress` | How much of the course has been seen, from 0 to 100 |
| **Scene** | `Scene.Title` | The name of this part of the course |
| **Slide** | `Slide.Title` | The title of this slide |
| **Menu** | `Menu.TotalSlides` | How many slides the menu lists |
| **Question** | `Question.Correct` | Whether the last answer on this slide was right |
| **Quiz** | `Quiz.ScorePercent` | The score, from 0 to 100 |
| **Learner** | `Learner.Name` | The name the LMS knows. Empty on a website |
| **Player** | `Player.Language` | The language of the course, such as `en` |

Each one has a line of explanation in the panel. The **{ }** button beside it copies the reference, ready for a text.

## Two extras for numbers

The small button beside the starting value of a number has two settings:

- **Random start value**: a different number each time the course starts, between two you choose.
- **Empty text when zero**: a text shows nothing instead of 0. Good for *Points: 0* before the game has begun.

## What stays after the learner leaves

Variables keep their value from slide to slide, and also when a learner closes the course and comes back later, as long as the course continues from where it was. [Settings for the learner](/docs/player/learners) says how to choose that. In a preview every start is new.

## Keep an eye on them

- While you preview, press <kbd>F3</kbd>. A list beside the slide shows every variable and its value as it changes.
- **Uses** says in how many places the variable is used. **Delete variable** works only when it is 0, so you can’t break anything by mistake.
- The arrow at the top right of the panel opens the variables in a larger window.
- Good names save time. `Visits` is clear in a month, `var2` isn’t.

## Next

- [Typing, ticking and sliding](/docs/interact/inputs)
- [Scrolling panels, timers and meters](/docs/interact/panels), to show a number as a bar
- [Every action, event and condition](/docs/interact/reference)
