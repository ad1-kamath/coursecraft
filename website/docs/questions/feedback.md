---
title: Give feedback after an answer, and send learners on
description: Write what learners read after a right or wrong answer in CourseCraft, give each choice its own message, let them try again or go to another slide.
---

# Feedback

Feedback is what learners read after they answer. It is the moment when they learn most, so it deserves more than *Correct* or *Wrong*: say why.

## Change the messages

Every graded question has two messages, one for a right answer and one for a wrong one.

1. Select the question and open the **Question** tab.
2. Choose **Form View**.
3. Under **Feedback and branching**, write in the box **Feedback text** of **Correct**: *Two people, or a trolley, keep your back safe.*
4. Do the same for **Incorrect**.

Each message is a layer of the slide. You can also open **Incorrect** in the **Slide Layers** panel, double-click the text and write there. On the layer you can add a picture, change a colour or move the button as on any slide. In the form, **Media** adds a picture, a video or a sound to a message.

::: tip What to write
For a wrong answer, don’t repeat *That’s wrong*. Say what happens if you do it that way, and what to do instead. One or two sentences are enough.
:::

## Let learners try again

A new question allows one attempt. With more, a wrong answer can show a third message, which gives a hint and lets the learner answer again.

1. In the **Question** tab, under **Scoring and attempts**, set **Attempts** to **2** or more.
2. Under **Feedback**, choose **Add Try Again layer**.
3. Open the layer **Try Again** and write a hint: *Think of your back.*

![A wrong answer shows the message Try again. The learner chooses another answer and gets the message Correct](images/feedback-again.mp4)

The learner reads **Try Again** as long as there are attempts left, and **Incorrect** after the last one. Without this layer, they read **Incorrect** each time.

## A different message for each answer

With **Multiple choice** and **True / false** you can answer each mistake with its own words.

1. In **Form View**, under **Display and scoring**, set **Feedback** to **By choice**. Each answer now has a **Feedback layer**, and all the wrong ones share **Incorrect**.
2. Look at the messages under **Feedback and branching**. Where some answers share one, a line says so: *Same text as C: a change here changes them all.*
3. Below that line choose **Separate text for** the answer that needs its own words. It gets a copy of the message, on a layer of its own.
4. Write its text.

![Form View set to By choice. Under the message of an answer are the line Same text as, and the button Separate text for](images/feedback-choice.webp)

The new layer is in the **Slide Layers** panel too, where you can change its look or give it a clearer name.

To have no message at all, set **Feedback** to **None**. It suits a final test, where the results come at the end.

## Go to another slide after an answer

You can send learners to a different slide according to their answer: those who were wrong see the explanation again, and the others go on. This is called branching.

1. In the **Slide Layers** panel, open **Incorrect**.
2. Open the **Triggers** tab. A trigger is a rule that says what happens and when. One of them reads *Jump to next slide*.
3. Click **next slide**, underlined, and choose the slide to go to.

![The triggers of the layer Incorrect, with the list of slides that opens from the words next slide](images/feedback-branch.webp)

Now **Continue** on that message leads to the slide you chose. Remember to give that slide a way back, for instance a button that jumps to the question or to the one after it. To know more, read [How triggers work](/docs/interact/triggers).

::: details The Go to column in Form View
Under **Feedback and branching**, **Go to** also sends learners to a slide. It works by itself: the slide opens when the time of the message ends, after 5 seconds, unless learners click **Continue** first, which takes them to the next slide. For a choice that depends on a click, change the trigger as above.
:::

## Change the look of all messages at once

If your messages need another colour, or your logo, change the model they are made from.

1. Choose **Slides > Feedback Layouts**. The list on the left shows **Correct**, **Incorrect** and **Try again**.
2. Click one and change it as you would change a slide.
3. Choose **Apply to Existing Questions** if you want the questions you already have to change too.
4. Choose **Close Feedback Layouts**.

![The Feedback Layouts view, with the model of the message Correct](images/feedback-layouts.webp)

New questions follow your model from now on. **Reset Layout** brings back the original.

::: warning Do this before you write the messages
**Apply to Existing Questions** replaces the messages you have already written with the text of the model. CourseCraft asks first, and <kbd>Ctrl</kbd>+<kbd>Z</kbd> (<kbd>⌘</kbd>+<kbd>Z</kbd> on a Mac) brings them back.
:::

## Next

- [Points, attempts and time](/docs/questions/scoring)
- [Layers](/docs/interact/layers): everything a layer can do.
