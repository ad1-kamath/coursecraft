---
title: Add and format text in a course
description: Write text on a CourseCraft slide, choose its font, size and colour, reuse a look with styles, and decide what happens when text doesn’t fit its box.
---

# Text boxes and formatting

Text on a slide lives in a **text box**: a frame you can place anywhere. This page is about writing it and giving it a look. For bullets and spacing between lines, see [Lists and paragraphs](/docs/objects/paragraphs).

## Write in a placeholder

A new slide often has dashed boxes that say **Click to add title** or **Click to add text**. They are **placeholders**: places already in the right position, with the font and size of your theme.

1. Click the placeholder.
2. Type your text.
3. Click an empty part of the slide to finish.

Leave a placeholder empty if you don’t need it. Learners never see it.

Use placeholders for titles whenever there is one. If you change the design of the slide later, the text moves to its new place by itself.

## Add a text box

1. Open the **Insert** tab and choose **Text Box**.
2. Drag on the slide to draw a box as wide as you want the lines to be.
3. Type.
4. Click an empty part of the slide to finish.

![Text Box is chosen in the Insert tab, a box is drawn under a paragraph, and Questions? Ask at the front desk is typed in it](images/text-add.mp4)

You can also click once in place of dragging. The box is then as wide as what you type, which suits a label of two words. Drag the handle on its side to give it a fixed width.

::: tip Quicker
<kbd>Ctrl</kbd>+<kbd>T</kbd> (<kbd>⌘</kbd>+<kbd>T</kbd> on a Mac) adds a text box where the pointer is.
:::

Shapes and buttons hold text too. Double-click one and type.

## Change a text

Double-click the text to put the cursor in it. Type, delete and select words as in any program for writing. Press <kbd>Esc</kbd> to finish.

What you select decides what changes:

- **Text box selected with one click:** formatting changes all its text.
- **Some words selected inside it:** formatting changes only those words.

## Change the font, size and colour

The commands are in the **Font** group of the **Home** tab. Rest the pointer on a sign to read its name.

![The colours open under the Font group: the colours of the theme in a row, recent colours, a code, an eyedropper and more colours. In the text, the word badge is bold and purple](images/text-colour.webp)

| Command | What it does |
|---|---|
| **Font** | The list starts with **Theme Fonts**, the two your theme uses for headings and body text. Choose from these to keep the course consistent |
| **Font size** | Choose from the list, or type a number and press <kbd>Enter</kbd> |
| **Grow Font**, **Shrink Font** | One step larger or smaller |
| **Bold**, **Italic**, **Underline** | Also <kbd>Ctrl</kbd>+<kbd>B</kbd>, <kbd>Ctrl</kbd>+<kbd>I</kbd> and <kbd>Ctrl</kbd>+<kbd>U</kbd>, while you edit a text or with the whole box selected |
| **Strikethrough** | A line through the words, for example an old price |
| **Text Shadow** | A soft shadow behind the letters. It helps when text lies on a picture |
| **Character Spacing** | The space between letters, from **Very Tight** to **Very Loose** |
| **Change Case** | Turns the words into **UPPERCASE**, **lowercase**, **Sentence case** and so on, so you don’t have to type them again |
| **Font Colour** | The colour of the letters |
| **Highlight** | A colour behind the words, like a marker pen |
| **Text Fill** | A colour behind the whole box |
| **Clear Formatting** | Goes back to plain text. Links stay |

For Font Colour, Highlight and Text Fill, the sign itself uses the last colour again, and the small arrow beside it opens the colours.

::: tip Prefer the colours of the theme
The first row holds the colours of your theme. If you change the theme later, text in these colours follows. **Eyedropper** takes a colour from anything on the slide, such as the green of your logo.
:::

### More than bold

Many fonts have other weights between thin and very heavy. Select the text and open **Weight** in **Properties**, on the **Object** tab. The same section has **Superscript** (x²) and **Subscript** (x₂).

Choose **More…** there, for:

- **Spacing** as an exact number.
- **Caps**, to show text as **All caps** or **Small caps** without changing what you typed.
- **Underline**, to choose a line that is double, dotted, dashed, thick or wavy, and its colour.

## Use the same look everywhere with a style

A **text style** is a font, a size and a colour saved under a name. If all your subtitles use one style, they all look the same.

1. Select a text box.
2. In **Properties**, open **Text style** and choose **Heading 1** to **Heading 4** or **Normal Text**.

**Home > Text Styles** has the same styles. To make your own, give a text the look you want, select its box and choose **Home > Text Styles > New Style from Selection**. The style takes the look that all the words of the box share.

Styles work on text boxes, not on shapes or buttons.

## Copy a look from one text to another

**Format Painter** copies the formatting and leaves the words alone.

1. Select the text that looks right.
2. Choose **Home > Format Painter**.
3. Click the text that should look the same.

To paint several, double-click **Format Painter**, click each text, and press <kbd>Esc</kbd> when you are done. It works on shapes and pictures too.

## Paste text and objects

<kbd>Ctrl</kbd>+<kbd>V</kbd> is right most of the time. When what you paste has the wrong look, open the arrow under **Home > Paste**:

| Choice | What you get | When to use it |
|---|---|---|
| **Use Destination Theme** | The colours and fonts of this course | Always, unless you have a reason not to. It’s what <kbd>Ctrl</kbd>+<kbd>V</kbd> does |
| **Keep Source Formatting** | The look it had in the course you copied it from | A partner’s slide that must keep its own colours |
| **Keep Text Only** | Only the words | You copied a card and want what it says |
| **Paste Special…** | A window where you choose between the objects, the slides or the text you copied | You copied several kinds of things |

Text copied from another program, such as an email or a document, becomes a new text box. To add it to a text you already have, put the cursor there first.

## When text doesn’t fit

Text that is too long runs out of its box, over what is below. The best cure is fewer words. For the other cases:

1. Select the text box and find **Text** in **Properties**.
2. Choose **More…** and go down to **Text Box**.
3. Open **Autofit**.

![The Text Box settings: Autofit, Vertical align, Wrap, the four choices of Direction, and Insets](images/text-box.webp)

| Autofit | What happens | When to use it |
|---|---|---|
| **Off** | The text runs over the edge of the box | When you check every slide yourself |
| **Shrink text on overflow** | The letters get smaller until all of it fits, down to 40% of their size | Buttons, cards and courses that will be translated |
| **Resize box to fit text** | The box grows or shrinks with the text | When there is free space below |
| **Scroll text on overflow** | The learner scrolls the text inside the box | Long text that must be on one slide, such as a policy |

The other settings here:

- **Vertical align** puts the text at the **Top**, in the **Middle** or at the **Bottom** of the box. It’s also in **Home > Paragraph > Align Text**.
- **Wrap text** starts a new line at the edge of the box. Without it, the box becomes as wide as the text.
- **Insets** are the margins between the edge of the box and the text: left, top, right and bottom. Useful when the box has a colour.

[Lists and paragraphs](/docs/objects/paragraphs) explains **Direction** and **Columns**.

## Give the box a colour or a border

In **Properties**, under **Style**, choose **Fill** for a colour behind the text and tick **Outline** for a border. With a fill, set **Insets** to about 12, so that the words don’t touch the edge.

## Choose points or pixels

Font sizes are in points, as in Word. If your designer gives you sizes in pixels, open **File > Preferences…**, choose **Editing** and change **Text size unit**.

## Related

- [Links, symbols and values in text](/docs/objects/special-text)
- [Spelling, find and replace](/docs/objects/spelling)
- [Themes, colours and fonts](/docs/slides/themes)
