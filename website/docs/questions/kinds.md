---
title: Every kind of quiz question, and when to use it
description: All the questions CourseCraft can ask, from multiple choice to drag and drop, hotspots and surveys, each with an example and when it is the right one.
---

# Every kind of question

CourseCraft has ten kinds of graded question, three for surveys and one that you design yourself. All of them are in **Slides > Question**.

## Which one to choose

| You want learners to… | Use |
|---|---|
| Choose one answer | [Multiple choice](#multiple-choice) |
| Choose all that apply | [Multiple response](#multiple-response) |
| Say whether something is true | [True / false](#true-false) |
| Type a word | [Fill in](#fill-in) |
| Type a number, or count something | [Numeric](#numeric) |
| Complete a sentence | [Word bank](#word-bank) |
| Put steps in order | [Sequence](#sequence) |
| Pair things | [Matching](#matching) |
| Find a place in a picture | [Hotspot](#hotspot) |
| Move things where they belong | [Drag and drop](#drag-and-drop) |
| Say what they think | [Likert scale](#likert-scale), [Short answer](#short-answer) or [Essay](#essay) |

You add every one in the same way, and write it in the **Question** tab: see [Add a question](/docs/questions/add). Below is what is special about each.

## Multiple choice

One right answer among several. Use it when you can write wrong answers that people do believe.

*A box is too heavy for you. What do you do? Lift it quickly, ask a colleague, or push it with your foot.*

Click the circle beside the right answer. Three or four answers are enough: more only make the slide longer to read.

## Multiple response

Several right answers. Learners tick all they think are right.

*What do you wear in the warehouse? Safety shoes, a high-visibility vest, a scarf, gloves.*

Tick each right answer. The question is right only when learners tick all the right ones and none of the wrong ones. To reward a partly right answer, see [Points, attempts and time](/docs/questions/scoring).

::: tip Say that there is more than one
Write *Choose all that apply* in the question. Many people stop at the first right answer.
:::

## True / false

A sentence that is right or wrong. It is quick to write and quick to answer, but half of the people who guess get it right. Use it for a belief you want to correct.

*A wet floor is a job for the cleaner only.*

## Fill in

Learners type a word or a short text. Use it when they must remember something without seeing it first.

*Which number do you call for the fire service?*

Under **Accepted answers**, write every answer you accept, one for each line, with **+ Add answer**: *112*, *999*. Capital letters and extra spaces make no difference, unless you tick **Case sensitive**. Think of the ways people write the same thing, such as *ten* and *10*. You can have up to 50.

## Numeric

Learners give a number.

*How many bottles of water do you drink in a day?*

Under the question you say which numbers are right:

| Condition | Right when the number is… |
|---|---|
| **Equal to** | The one you write. **Give or take** accepts numbers close to it |
| **Between** | Within two numbers |
| **Greater than**, **Greater than or equal to** | Above a limit |
| **Less than**, **Less than or equal to** | Below a limit |
| **Not equal to** | Any other number |

Tick **How many: the answer is a count** when learners count things. They get a minus and a plus button instead of an empty box, which is easier on a phone.

![A numeric question with a minus button, the number and a plus button](images/kinds-numeric.webp)

## Word bank

A sentence with gaps, and the words to put in them. Use it for a rule or a definition that people must know well.

Write the sentence and put braces around the words to hide: *Bend your {knees} and keep your {back} straight.* The **Insert blank** button adds the braces for you.

![A sentence with two gaps and the words to put in them below](images/kinds-wordbank.webp)

- **Extra bank words** adds words that fit nowhere, so that the last gap isn’t given away.
- **Words can be reused** lets one word go in several gaps.

A sentence can have up to 20 gaps. Keep it to three or four.

## Sequence

Steps to put in order. Use it for any procedure.

Under **Items (correct order)**, write the steps in the right order. CourseCraft mixes them for learners, who move them with the arrows.

![A learner moves four steps of a safe lift up and down with the arrows, submits and gets the message Correct](images/kinds-sequence.mp4)

**Choose each place from a list** replaces the arrows with a list beside each step, where learners choose *1*, *2* or *3*. It is handy with many steps, up to 20.

## Matching

Pairs to put together: a sign and its meaning, a word and its definition, a person and a phone number.

Write the pairs side by side, from 2 to 20. Learners see the first of each pair, and choose the second from a list.

![Three safety signs described in words, each with a list where the learner chooses its meaning](images/kinds-matching.webp)

## Hotspot

Learners click the right place in a picture. Use it when they must recognise something with their eyes: a danger in a room, a button on a machine, a field in a program.

1. Add a **Hotspot** question and choose the picture under **Hotspot image**.
2. Under **Regions**, choose **+ Add region**.
3. Choose **Rectangle** or **Ellipse**. Drag the region over the right place on the slide, and pull its corners to give it the right size.
4. Tick **Correct**.
5. Under **Screen-reader label**, say what is there: *Wet floor*. People who can’t see the picture hear these words.

![A region drawn over a picture, and its settings in the Question tab](images/kinds-hotspot.webp)

Learners never see the regions. Draw them a little larger than the object: a finger is less exact than a mouse. The arrow keys move the region you have clicked, and <kbd>Delete</kbd> removes it. One region always has to stay.

With more than one right place, set **Markers** to how many a learner may put, up to 10. **Learner must find every correct area** makes the question right only when all of them are found.

## Drag and drop

Learners move objects to the place where they belong. It takes more time than a multiple choice, and people remember it better.

1. Put the objects on the slide: the cards to move, and the boxes that receive them.
2. In the **Question** tab, under **Drag items & targets**, choose **+ Add item** for each card.
3. For each one choose the box where it belongs. **No target (distractor)** is for a card that belongs nowhere.

![A learner drags cards into the boxes Move, Breathe and Connect, submits and gets the message Nicely sorted](images/kinds-drag.mp4)

| Setting | What it does |
|---|---|
| **Snap to centre** | A dropped card goes to the middle of the box. Turn it off when a box receives more than one, or they cover each other |
| **Return if wrong** | A card in the wrong box goes back. It helps learners, but it gives the answer away |
| **One per target** | Each box takes only one card |
| **Show right/wrong states only after Submit** | Cards that change colour when they are right wait until the learner submits |

If you want to let people move things without points and without **Submit**, see [Drag and drop](/docs/interact/drag-and-drop).

## Survey questions

These have no right answer and give no points. Every answer is accepted, and learners read *Thank you! Your answer has been saved.* You can change these words as in [Feedback](/docs/questions/feedback).

### Likert scale

One or more sentences to agree or disagree with, on a scale of five from **Strongly disagree** to **Strongly agree**. Use it to ask how people feel before or after a course.

![A sentence with a scale of five answers, from Strongly disagree to Strongly agree](images/kinds-likert.webp)

### Short answer

A box for a sentence, up to 250 characters. *What will you do differently tomorrow?*

### Essay

A larger box, up to 2,000 characters. *Describe a situation in which you asked for help.*

::: warning Who reads the answers?
CourseCraft sends the answers to your learning platform, but nobody marks them. Before you ask people to write, check that someone can and will read what they wrote.
:::

## Custom question

You put what you like on the slide, for instance a slider, and say when the answer is right. See [Questions of your own design](/docs/questions/custom).

## Next

- [Feedback](/docs/questions/feedback): what learners read after they answer.
- [Points, attempts and time](/docs/questions/scoring): how much each question is worth.
