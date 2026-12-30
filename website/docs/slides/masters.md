---
title: Slide masters, for a logo or footer on every slide
description: Put a logo, footer or background on every slide at once with a CourseCraft slide master, and make your own layouts with boxes for text and pictures.
---

# Slide masters

A slide master is a slide behind your slides. What you put on it, such as a logo, appears on every slide built on it. If the logo changes one day, you change it in one place.

You never see a master in the course. Learners see only what it adds.

## Put something on every slide

1. Choose **Slides > Slide Master**. The list on the left now shows the masters instead of the slides.
2. Click the first one, **Master 1**. The ones under it, slightly to the right, are its layouts.
3. Add what you want: a logo with **Insert > Picture**, the name of the department with **Insert > Text Box**.
4. Put it where no slide has text, for instance in a corner at the bottom.
5. Choose **Close Master View**.

![The words Warehouse team are typed at the bottom right of the master. After Close Master View they are on the slides too](images/masters-add.mp4)

On the slides, you can’t select these objects or move them by mistake. To change them, go back to **Slides > Slide Master**.

::: tip A way back on every slide
Objects on a master can have [triggers](/docs/interact/triggers) too. A small **Home** button on the master is on every slide, and works on each.
:::

## Masters and layouts

A **master** holds what all slides share. Its **layouts** are the arrangements you choose when you add a slide: **Title Slide**, **Title and Content**, **Two Content** and so on. A layout has everything the master has, plus its own.

- To change **all** slides, change the master.
- To change only the slides of **one kind**, such as covers, change that layout.

A new course has one master with nine layouts. Most courses never need a second. Add one with **Insert Slide Master** when a part of the course must look different, for instance for another brand.

## Make your own layout

Say that twenty slides will have a photo on the left and three lines on the right.

1. In **Slides > Slide Master**, click the master, then choose **Insert Layout**.
2. Choose **Rename** and call it *Photo and steps*.
3. Tick **Title** to have a box for the title.
4. Click the arrow under **Insert Placeholder** and choose a kind of box.
5. Drag the box to its place and give it the right size.
6. Choose **Close Master View**.

![The layout Title Slide in the master view, with a title placeholder, a text placeholder and the words Warehouse team](images/masters-layout.webp)

A **placeholder** is an empty box that waits for something. On a slide it says *Click to add text*, and learners never see it empty.

| Placeholder | What goes in it |
|---|---|
| **Text** | Text |
| **Picture** | A picture |
| **Media** | A sound or a video |
| **Content** | Text or a picture, as you choose on the slide |

Your layout is now in the menu of **New Slide**. To give it to slides you already have, select them and choose **Home > Apply Layout**: the text moves into the new places.

If you give the text of a placeholder a size and a colour in the layout, the text you type on the slides has them too.

## The commands of the Slide Master tab

| Command | What it does |
|---|---|
| **Insert Slide Master** | Adds a new master |
| **Insert Layout** | Adds an empty layout to the selected master |
| **Duplicate Layout** | Copies the selected layout. The quickest start for one that is nearly the same |
| **Rename**, **Delete** | Changes the name or deletes it. CourseCraft asks first if slides use it |
| **Preserve** | Protects a master from **Delete unused masters**, the command that clears away those no slide uses |
| **Insert Placeholder** | Adds a box for text, a picture, media or content |
| **Title** | Adds or removes the box for the title |
| **Themes**, **Colours**, **Fonts** | The same as on the **Design** tab. See [Themes, colours and fonts](/docs/slides/themes) |
| **Background Styles** | The background of the master or layout, and of all slides built on it |
| **Hide Background Graphics** | On a layout, hides what the master draws, such as the logo |

### The look of lists

With a master or layout open, go to **Properties > Slide > General > More…**. **Text by list level** sets the font, size, colour and bullet for each level of a list, from the main points to the points inside them.

## If the logo is missing on a slide

- **The slide has a slide design.** The [designs](/docs/slides/designs) hide what the master draws, so that nothing disturbs their shapes. In the master view, click the layout with the name of the design and turn off **Hide Background Graphics**. If a shape of the design still covers the logo, copy the logo and paste it on that layout.
- **The slide hides it.** Look at **Design > Hide Background Graphics**.
- **The slide has no master.** **Properties > Slide > Master** says **None**. Choose a layout there.

## If a slide lost its shape

To put the boxes of a slide back where the layout has them, right-click the slide and choose **Reset slide**. Your text and pictures stay.

If you deleted an empty box and want it again, **Restore placeholders** in the same menu brings it back.

## Related

- For something that repeats only on some slides, use [Components](/docs/slides/components).
- **Slides > Feedback Layouts** opens the same view for the messages after an answer. See [What learners see after an answer](/docs/questions/feedback).
