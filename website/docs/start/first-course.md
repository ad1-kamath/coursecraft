---
title: Make your first eLearning course
description: Build a small interactive course from nothing in about 15 minutes, with a title, a button that opens an answer, a question with a score, and the finished file.
---

# Make your first course

You’ll make a short course about washing your hands: a title, a slide with a button that opens an answer, a question and a result. It takes about 15 minutes, and you’ll have used the tools that most courses are made with.

::: tip Try a guided lesson inside CourseCraft first
If you want shorter hands-on warm-ups inside the app itself, open **Help > Tutorials** (or look under **Tutorials** on the Start page). Four short lessons open fresh practice courses and walk you through your first slide, your first quiz, a button that opens a layer, and checking and publishing. See [Guided lessons inside CourseCraft](/docs/start/tutorials).
:::

This is the finished course:

![A learner takes the finished course: opens the second slide, clicks How long? to see the answer, chooses 20 seconds, submits and reads a score of 100 percent](images/preview.mp4)

## 1. Start a new course

Open CourseCraft and choose **New blank course**. If a course is already open, choose **File > New**.

You get one slide with two dashed boxes. They are **placeholders**: places ready for your text. Learners never see the ones you leave empty.

![A new course: one empty slide with the placeholders Click to add title and Click to add text](images/new-course.webp)

## 2. Write the title

1. Click **Click to add title** and type `Wash your hands`.
2. Click an empty part of the slide to finish.
3. Click **Click to add text** and type `Two minutes that keep everyone healthy`.

## 3. Give it a look

You don’t need to be a designer. A **theme** sets the colours and fonts of the whole course, and a **slide design** arranges one slide.

1. Open the **Design** tab and choose the theme **Plum**.
2. Choose **Slide designs**, then **Type cover**.

Your title moves into the new design by itself.

![The Slide designs gallery, with Type cover chosen and the title slide behind it](images/slide-designs.webp)

## 4. Add a second slide

1. Click **New slide**, at the bottom of the Slides panel. The new slide has the same design as the first.
2. Choose **Slide designs** again, then **Side title**.
3. Click the title and type `How to do it`.
4. Click the large box, choose **Add text** and type three lines:
   - `Wet your hands and add soap.`
   - `Rub every part, thumbs and nails too.`
   - `Rinse and dry well.`

## 5. Make a button that opens an answer

So far this is a presentation. Now it becomes interactive.

First, the button:

1. Open the **Insert** tab and choose **Button**.
2. Drag on the slide, at the bottom left, to draw it.
3. Double-click the button and type `How long?` over its text.

Then, the answer. It goes on a **layer**, a sheet on top of the slide that stays hidden until something shows it:

1. In **Slide Layers**, at the bottom right, choose **New layer**.
2. In **Properties**, change its name to `Answer`.
3. In the box in the middle of the slide, choose **Shape**. Then drag on the slide to draw a rectangle.
4. Double-click the rectangle and type `Twenty seconds: sing Happy Birthday twice.`

The rest of the slide looks faded because you are working on the layer above it.

![The Answer layer, with a rectangle that says Twenty seconds: sing Happy Birthday twice, over the faded slide](images/layer.webp)

Last, connect the two with a **trigger**:

1. In **Slide Layers**, click **Base layer** to go back to the slide.
2. Click the button to select it. The **Button Tools** tab appears in the ribbon: open its **Format** tab.
3. Choose **On Click**.
4. On the left choose **Show layer**. **Layer** already says *Answer*.
5. Read the summary at the top, *Show layer Answer when the user clicks How long?*, and choose **Add**.

![The New trigger window: Show layer Answer when the user clicks How long?](images/show-layer.webp)

::: tip Read triggers as sentences
Every trigger says what happens and when. If the sentence is right, the trigger is right.
:::

## 6. Ask a question

1. Open the **Slides** tab and choose **Question > Multiple choice**. You get a new slide with a question on it.
2. Open the **Question** tab on the right.
3. In **Prompt**, type `How long should you wash?`
4. Choose **Add choice**, so that there are three.
5. Type the answers: `5 seconds`, `20 seconds` and `2 minutes`.
6. Click the circle beside **20 seconds** to mark it as the right answer.

![The question slide, with the prompt, three choices and 20 seconds marked as right in the Question tab](images/question.webp)

The **Submit** button and the messages for a right and a wrong answer are already there. They are layers too: look for **Correct** and **Incorrect** in Slide Layers.

## 7. Show the result

In the **Slides** tab choose **Results Slide**.

The new slide shows the learner’s score and whether they passed. The codes between percent signs, such as `%Course.ScorePercent%`, become real numbers when someone takes the course.

## 8. Try it

Press <kbd>Shift</kbd>+<kbd>F12</kbd>. The course starts from the beginning, as learners will see it. Click **How long?**, answer the question, and look at your score. Then try a wrong answer.

If something doesn’t work, close the preview, fix it and press <kbd>Shift</kbd>+<kbd>F12</kbd> again.

## 9. Save it

Press <kbd>Ctrl</kbd>+<kbd>S</kbd> (<kbd>⌘</kbd>+<kbd>S</kbd> on a Mac), choose a folder and give the course a name. You get one file that ends in `.ccraft`. It holds everything, pictures and sounds included, and it’s the file to keep: you need it to change the course later.

## 10. Publish it

Choose **Publish**, at the top right.

- To put the course in an LMS, choose **LMS**, leave **SCORM 1.2** and choose **Publish**. You get a zip file to upload to your LMS as it is.
- To put it on a website, choose **Web**.

![The Publish course window, open at LMS with SCORM 1.2](images/publish.webp)

You have made a course.

## What to learn next

- Put pictures, sound and video in it: [Pictures](/docs/objects/pictures), [Add sound](/docs/media/audio), [Add video](/docs/media/video).
- Make things move: [The timeline](/docs/motion/timeline).
- Do more with buttons: [How triggers work](/docs/interact/triggers).
- Look at courses made by others: **Explore an example**, on the start page, opens three of them. Take them apart.
