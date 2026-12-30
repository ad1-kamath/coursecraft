---
title: Add, copy, move, rename and delete slides
description: Add slides to a CourseCraft course from a layout, a design or a list of titles. Copy, move, rename or delete them, and leave a slide out of the menu.
---

# Add and arrange slides

A slide is one screen of your course. This page covers everything you do with a slide as a whole. What you put *on* it starts with [Text](/docs/objects/text).

## Add a slide

1. In the Slides panel, on the left, click the slide that should come before the new one.
2. Choose **Home**, then the arrow under **New Slide**.
3. Choose a **layout**: a slide with places ready for a title, text or a picture.
4. Click a dashed box and type.

![The menu of New Slide opens, Title and Content is chosen, and a title is typed in the new slide](images/add-new.mp4)

A box for *content* takes text or a picture. Click it to choose which. Boxes you leave empty never appear to learners.

![The empty box of a slide after a click, with the choices Add text and Add picture](images/add-placeholder.webp)

### Which layout?

| Layout | Good for |
|---|---|
| **Title Slide** | The first slide of the course |
| **Title and Content** | Most slides: one idea and what explains it |
| **Section Header** | The start of a new part |
| **Two Content** | Two things side by side, such as a photo and its explanation |
| **Comparison** | Right and wrong, before and after, each with its own heading |
| **Title Only** | A title, and the rest of the slide free for shapes or a large picture |
| **Blank** | Nothing prepared |
| **Content with Caption** | A picture or text with a note beside it |
| **Picture with Caption** | One large picture with a line under it |

An imported course can have other layouts, or fewer.

### The quick way

Click the upper part of **New Slide**, or press <kbd>Ctrl</kbd>+<kbd>M</kbd> (<kbd>⌘</kbd>+<kbd>M</kbd> on a Mac). The new slide has the same layout as the one you are on.

### More in the same menu

- **Slide designs:** layouts with colours and shapes. See [Slide designs](/docs/slides/designs).
- **Question:** a slide with [a question](/docs/questions/add).
- **Import:** slides from [a PowerPoint](/docs/files/import-powerpoint), [another course](/docs/files/import-courses), [a spreadsheet of questions](/docs/questions/import), a document or a list of titles.
- **My templates:** slides you saved to use again.
- **Browse all slides & questions…** opens a window with everything above, a search box and a larger picture of each. Hold <kbd>Ctrl</kbd> and click to choose several, then **Insert**.

## Add many slides from a list of titles

If you have already written the structure of the course, you can get all its slides at once.

1. Choose **File > Import > Outline…**.
2. Type or paste the list, with a sign at the start of each line.
3. Choose **Add slides**.

| Start the line with | It becomes |
|---|---|
| `#` | A new scene |
| `##` | A new slide, with this title |
| `-` | A line of text on the slide. On a slide with a question these lines go between the question and the answers, or in the slide’s notes if they don’t fit |
| `>` | A note for yourself or the narrator |
| `?` | A question |
| `[x]` and `[ ]` | The right answer and a wrong one. A question needs one right answer and at least one wrong |

For example:

```
# Lifting
## Before you lift
- Look at the way you have to go
- Test the weight
## Check
? What do you do first?
[ ] Lift quickly
[x] Test the weight
```

## Copy a slide

Select it and choose **Home > Duplicate**. The copy comes right after it, with everything on it: often the quickest way to make slides that look alike.

To put a slide somewhere else, or in another course, copy it with <kbd>Ctrl</kbd>+<kbd>C</kbd>, click the slide it should follow, and paste it with <kbd>Ctrl</kbd>+<kbd>V</kbd>.

## Everything else, with the right button

Right-click a slide in the Slides panel or in the [Course Map](/docs/slides/course-map).

![The menu of a slide, from New slide after to Delete](images/add-menu.webp)

| Command | What it does |
|---|---|
| **Rename** | Changes the title of the slide. <kbd>F2</kbd> does the same |
| **Reset slide** | Puts the boxes of the layout back in their place, with their original look. Your text stays |
| **Apply layout** | Gives the slide another layout and moves the text into it |
| **Set as start slide** | Makes the scene start here |
| **Move up**, **Move down** | Changes the order. You can also drag the slide |
| **Move to Scene** | Moves the slide to another scene. Grey when there is only one |
| **Save as template** | Keeps the slide to use again. See [Slide designs](/docs/slides/designs) |
| **Save Slide as Picture** | Makes a picture file of the slide, in normal size, twice or four times as large |
| **Preview** | Plays this slide, its scene or the whole course |
| **Delete** | Removes the slide |

To work on several slides at once, hold <kbd>Ctrl</kbd> and click each of them. For a series, click the first, hold <kbd>Shift</kbd> and click the last.

## Give slides good titles

Learners read the titles in the menu, and you find your way by them. When you type the title on the slide, the slide takes the same name by itself. For a slide without a title box, use **Rename**.

*How to lift a box* helps more than *Slide 7*.

If the name and the text should differ, open **Properties > Slide > General > More…** and untick **Use the title on the slide**.

## Leave a slide out of the menu

Some slides shouldn’t be in the menu: the answer to a riddle, or the page people see only when they choose wrongly.

1. Select the slide.
2. In **Properties > Slide**, tick **Hide from navigation**.

The slide is still in the course. **Next** and your buttons still open it: only its line in the menu is gone.

## Delete a slide

Select the slide and press <kbd>Delete</kbd>. CourseCraft doesn’t ask first, but <kbd>Ctrl</kbd>+<kbd>Z</kbd> brings the slide back. Buttons on other slides that jumped to it lose that jump, so try them in [Preview](/docs/check/preview) afterwards.

## Next

- Give the slides a look: [Slide designs](/docs/slides/designs) and [Themes](/docs/slides/themes).
- Size, background and time: [Slide settings](/docs/slides/settings).
