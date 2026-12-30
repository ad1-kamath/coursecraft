---
title: Send a course to a translator and bring it back
description: Export the texts of a CourseCraft course as XLIFF or CSV for a translator, bring the finished file back into the course and check the result.
---

# Work with a translator

A translator doesn’t need CourseCraft. You give them one file with all the texts of the course, they fill in the translations, and you bring the file back. Every text returns to its place.

## Send the texts

1. Finish the course. A text you change while the translator works will have to be translated again.
2. [Add the language](/docs/languages/translate) to the course, if you haven’t yet.
3. In **Slides > Translations**, choose **Import and export**.
4. Choose the **Language**, then **Export…**.
5. Choose the format, then **Export…** again, and say where to save the file.

![The Import and export page for Español, with the buttons Export and Import](images/files-window.webp)

![The Export translation window with Target language es and the formats XLIFF 1.2, XLIFF 2.0 and CSV](images/files-export.webp)

The **target language** is already filled in with its short code, such as `es` for Spanish.

### Which format

Ask the translator. If they have no preference:

| Format | When to use it |
|---|---|
| **XLIFF 1.2** | For a professional translator. XLIFF is the common format of translation programs, and this version works in nearly all of them |
| **XLIFF 2.0** | Only if the translator’s program asks for it |
| **CSV** | For a colleague who will work in a spreadsheet, such as Excel |

The file has the original texts and the translations you already have. If a translation is out of date, its place is empty.

## What to tell the translator

Send these notes with the file, and if you can a way to see the course: a [review copy](/docs/check/review), or a [PDF](/docs/publish/documents) with its slides.

- **Fill in only the translation.** In a CSV file it is the column **target**. Don’t change the columns **id**, **format** and **source**.
- **Keep the codes.** The course puts a value in place of `%Name%`, such as the name the learner typed. It can move in the sentence, but not change.
- **Keep the marks** such as `<g id="r0">` and `</g>`. The words between them are bold or have another colour. Translate the words and put the marks around the same ones.
- **Keep it short** where the original is short: it’s often a button.
- **Rows that start with `chrome/` are the player’s own words,** such as Play. They are in the file when you wrote them yourself, or when CourseCraft doesn’t have them in that language. They are worth translating.
- Save a CSV file as CSV again, in **UTF-8**, so that accents survive.

## Bring the translation back

1. Save the course. You can undo an import, but a saved copy is safer.
2. In **Translations > Import and export**, choose the same **Language**.
3. Choose **Import…** and open the file.
4. Read the report.

The main language stays as it was. You can import a file that is only half finished, and the rest later.

::: warning Add the language first
If the course has only one language, an imported file **replaces its texts**. That is useful to make a separate copy of the course in another language, but only on a copy.
:::

If you choose **Another language** in the list, CourseCraft reads in the file which language it is for. The course must already have it.

## Read the report

The first line says how many texts went in. The lines below appear only if something was left out, with the technical name of each text:

| The report says | What it means | What to do |
|---|---|---|
| **Missing target** | The text has no translation in the file | Look for it in **Texts** and translate it there |
| **Source changed** | You changed this text after you sent the file | Translate the new text |
| **Placeholder mismatch** | A code such as `%Name%` or a mark is missing | Correct the row, or type the translation in CourseCraft |
| **Too long** | The text is longer than its place can hold, such as a label of a chart | Ask for a shorter one |
| **Unknown id** | The text is no longer in the course | Nothing, if you deleted it |
| **Unsupported script** | CourseCraft can’t draw these letters | See whether the text really is in that language |

You don’t need to look for the technical names one by one. Close the report and open **Texts**: under **To translate** you find exactly what is still to do, with the place of each text.

## Check the result

A correct translation can still look wrong on a slide.

1. Click the globe at the bottom right of the window and choose the language.
2. Go through the slides. Look for text that is cut, wraps badly or covers something. Open the layers too.
3. Press <kbd>Shift</kbd>+<kbd>F12</kbd> and take the whole course, with a wrong answer as well.
4. If a question asks the learner to type a word, check that the right answers make sense in the new language.
5. Ask someone who speaks the language to take it once.

[A course in several languages](/docs/languages/translate) explains how to correct a text on the slide, and how to give a language its own pictures and voice.
