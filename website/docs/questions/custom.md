---
title: Turn your own slide into a graded question
description: Make a question out of pictures, shapes, sliders or anything on a CourseCraft slide. Choose what learners click, move or type and what is right.
---

# Questions of your own design

Sometimes the ready-made questions don’t look the way you want. You may already have a slide with three extinguishers and want learners to click the right one. You can turn that slide into a question: your objects stay where they are, and CourseCraft adds **Submit**, the points and the messages.

![A learner clicks the CO2 extinguisher, then Submit, and gets the message Correct](images/custom-pick.mp4)

## Turn a slide into a question

1. Make the slide: a text that asks the question, and the objects that are the answers.
2. Choose **Insert > Question & Mouse > Convert to Custom Question**.
3. Choose what learners do. For the extinguishers, **Pick one**.
4. Under **Object that asks the question**, choose the text with the question.
5. Tick the objects that are answers, and tick **Correct** beside the right one.
6. Read **What will be graded** at the bottom to check, then choose **Convert**.

![The window Convert to custom question, with three objects ticked as answers and CO2 marked as correct](images/custom-convert.webp)

Now move the **Submit** button where you like it, and write the messages as in [Feedback](/docs/questions/feedback).

::: tip Give your objects a name first
The window lists objects by name. *CO2* is easier to find than *Rectangle 7*. Double-click a name in the **Timeline** to change it.
:::

## What learners can do

| Choice | What learners do | What you need on the slide |
|---|---|---|
| **Pick one** | Click one object | Two or more objects |
| **Pick many** | Click all the right ones | Two or more objects |
| **Drag and drop** | Move objects onto others | Objects to move, and objects that receive them |
| **Hotspot** | Click a place in a picture | A picture. You draw the right places afterwards, in the **Question** tab |
| **Text entry** | Type the answer | A [text entry](/docs/interact/inputs). You write the accepted answers, one for each line |
| **Custom** | Anything else | See below |

Texts, buttons, pictures, icons and shapes can be answers, up to 20. An object that already does something when clicked can’t be one: remove its trigger first.

**Show a radio button or check mark on each answer** puts the usual little circle beside texts and buttons. Pictures and shapes don’t have one: they show in another way that they are chosen.

**Add Correct and Incorrect feedback layers** adds the two messages. Untick it if you show the result in your own way.

## Say when the answer is right

With **Custom**, the slide can hold anything: a slider, a dial, several boxes to tick. You describe the right answer as a condition, which is a sentence that is either true or false.

*Set the slider to how often you should change position. Right when the value is from 15 to 30 minutes.*

1. Put the slider on the slide. It keeps its value in a variable, which is a box with a name where the course remembers something. See [Variables](/docs/interact/variables).
2. Convert the slide and choose **Custom**, or start with **Slides > Question > Custom question (graded by a condition)**.
3. In the **Question** tab, under **Correct when**, choose the variable, a comparison such as **>=**, and the value.
4. Add a second condition for the upper limit.
5. Choose **All of** the following if both must be true, or **Any of** if one is enough.

![A slide with a slider, and beside it the panel Correct when with two conditions](images/custom-condition.webp)

When learners click **Submit**, CourseCraft checks the condition. If it is true, the answer is right.

## Try it

Press <kbd>F12</kbd> and answer three times: right, wrong, and with nothing chosen. If you forget to choose, the course asks for an answer.

## Related

- [Every kind of question](/docs/questions/kinds): the ready-made ones.
- [Typing, ticking and sliding](/docs/interact/inputs): sliders, dials and boxes.
- [Drag and drop](/docs/interact/drag-and-drop): moving things without points.
