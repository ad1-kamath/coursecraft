---
title: Links, symbols, slide numbers and callouts
description: Turn words into links, insert symbols you can’t find on the keyboard, show the slide number or the learner’s name, and add speech bubbles in CourseCraft.
---

# Links, symbols and values in text

Some text does more than sit on the slide. It opens a page, says which slide you are on, or greets the learner by name. All of this is in **Insert > Special Text**.

## Link words to a page or a slide

A **link** is a word that learners click to go somewhere: a page on the web, an email address or another slide.

1. Double-click the text and select the words.
2. Choose **Insert > Special Text > Hyperlink…**.
3. Choose **Web address** and type or paste it, or choose **Slide** and pick one from the list.
4. Choose **Apply**.

![The Hyperlink window: the words safety guide link to a web address](images/special-link.webp)

A web address must start with `https://` or `http://`. For an email, type `mailto:` before it, as in `mailto:help@example.com`.

The words are now underlined and in the link colour of your theme. The link works in **Preview** and in the published course, not while you are editing.

- **To change a link:** select the words and open the same window.
- **To remove it:** open the window and choose **Remove link**. The words stay.
- **To link the whole text:** select the box without choosing any words.

::: tip Link words that say something
Write “Read the **safety guide**”, not “click **here**”. People who use a screen reader, a program that reads the screen aloud, often jump from link to link and hear only those words.
:::

To make a whole picture or shape clickable, use a [trigger](/docs/interact/triggers) instead.

## Insert a symbol

For signs that aren’t on your keyboard, such as ©, €, → or ✓:

1. Put the cursor where you want the sign. If you select some words, the sign takes their place.
2. Choose **Insert > Special Text > Symbol**.
3. Pick a group on the left, **Common**, **Arrows**, **Shapes and ticks** or **Maths**, or search by name, for example `degree`.
4. Click the sign and choose **Insert**. The window stays open for more signs.
5. Choose **Close**.

## Show the slide number

1. Choose **Insert > Special Text > Slide Number**, or **Slide number of total** for “4 / 10”.
2. Drag the new text where you want it.

You see `%Course.SlideNumber%` while you edit. Learners see the number, and it stays right when you add or move slides.

To have it on every slide, add it once to a [slide master](/docs/slides/masters), the page that holds what slides have in common.

## Show the learner’s name, the score and other values

CourseCraft remembers many things while someone takes the course: their name, how much they have done, their score. Each one has a name and is called a **variable**. A **reference** puts its value in a text.

1. Double-click the text and put the cursor where the value goes, or select the words it should replace.
2. Choose **Insert > Special Text > Reference**.
3. Type a word in the box to find the variable, then click it.
4. Choose **Insert**, then **Close**.

![The Reference window, with the word progress typed and Course.Progress chosen. Below the list is Number format](images/special-reference.webp)

The variable appears between two percent signs. Learners see its value in place of it.

![A slide with a linked safety guide and the text Welcome back, followed by Learner.Name between percent signs](images/special-result.webp)

These are useful to start with:

| Reference | What learners see |
|---|---|
| `%Learner.Name%` | Their name, when the course runs in a training platform that knows it. Otherwise nothing, so write a sentence that also works without it |
| `%Course.Progress%` | How much of the course they have seen, from 0 to 100. Add the percent sign after it yourself |
| `%Course.Title%` | The title of the course |
| `%Course.Date%` | Today’s date |
| `%Quiz.ScorePercent%` | The result of the quiz, from 0 to 100 |

The list also holds the variables you make yourself, such as an answer the learner typed. See [Variables](/docs/interact/variables).

You can also type a reference by hand. Capital letters count: `%learner.name%` is not the same.

### Choose how a number looks

When you pick a number, **Number format** appears under the list:

| Format | Example |
|---|---|
| **Plain** | 3.5 |
| **Whole number** | 4 |
| **Two decimals** | 3.50 |
| **Thousands separator** | 1,234.5 |
| **Leading zeros** | 007 |
| **Minutes and seconds** | 01:15 |

::: details I need a real percent sign in the text
One percent sign is fine, as in “a 20% discount”. If the text around it is taken for a reference, type two, `%%`, and learners see one.
:::

## Add a speech bubble

A **callout** is a shape with a tail that points at something. Use it to let a person in a picture speak, or to name a part of a machine.

1. Choose **Insert > Special Text > Caption** and pick a shape.
2. Drag on the slide to draw it.
3. Double-click it and type.
4. Drag the orange diamond to move the tip of the tail.

![A speech bubble that says Can I help?, with its tail pulled down to a woman in the picture below](images/special-callout.webp)

You change its colour and border as for any other [shape](/docs/objects/shapes). For the words that appear under a video, see [Captions](/docs/media/captions).
