---
title: Translate an eLearning course into several languages
description: Keep one CourseCraft course in many languages. Add a language, translate the texts, find what is out of date and let learners choose their language.
---

# A course in several languages

A single course can hold many languages. The slides, buttons and questions are built once; each language adds its own words, and pictures or sounds where they must differ. Learners choose their language as they take the course.

The language you wrote the course in is its **main language**. Whatever isn’t translated yet shows in that language, so the course works from the first day.

::: tip Translate last
Finish the course and have it checked before you translate. Each text you change later must be translated again.
:::

## Add a language

1. Choose **Slides > Translations**. The window opens at **Languages**.
2. Look at the first language, the one marked **Main language**. If it isn’t the language you wrote the course in, [change it](#change-the-main-language) first.
3. Choose **Add language…**.
4. Choose the language in the list, where each one has its own name, such as *Español*, with the English name beside it. To find it, type part of either name in **Search languages**. For a language that isn’t listed, type its short code in the box beside the list, such as `pt-BR` for the Portuguese of Brazil.
5. Leave everything ticked, and choose **Add**.

![The Translations window with the form of a new language: Italiano, with Slide texts, Pictures and media, Player and Captions ticked](images/translate-add.webp)

The four boxes say what you want to translate:

| Part | What it holds |
|---|---|
| **Slide texts** | All that is read on the slides, with questions and the [descriptions of pictures](/docs/accessibility/alt-text) |
| **Pictures and media** | Pictures, sound and video, such as a photo with words in it or a recorded voice |
| **Player** | The menu, the titles, the glossary and the resources. CourseCraft already knows the words of its own buttons, such as Next, in many languages |
| **Captions** | The captions of sound and video, and the slide notes shown as a transcript |

Turn off what you don’t need. For a video course in English with Spanish captions, tick only **Captions**. Learners then find Spanish in the captions menu.

You can change your mind later with **Edit…**, where you can also change the name learners see. **Remove…** deletes a language with all its translations.

### Change the main language

A course with no language set counts as English. If you wrote it in another one, say so before you translate. Screen readers use it too, to pronounce the words correctly.

1. Choose **Slides > Translations**, and stay on **Languages**.
2. Beside the main language, choose **Change…**.
3. Choose the right one in the list, then **Change**.

![The Languages page of the Translations window. English is the main language, with the button Change, and Español is translated at 73 per cent](images/translate-languages.webp)

This translates nothing: it only says which language your texts are in. You can’t choose a language the course is already translated into. The same setting is in **File > Course Info… > General**, under **Language**.

## Translate the texts

1. In **Translations**, choose **Texts**. The number says how many are still to do.
2. Choose the **Language**, if you have more than one.
3. Type each translation beside its text and press <kbd>Tab</kbd>. The text is stored, and the row leaves the list.

![The Texts page for Español. The first row says The main text changed and has the button Still right. The others say Not translated](images/translate-texts.webp)

Above each text you read where it is, for instance *Slide 1 › Welcome › Alt text*. If a long text is cut, point at it to read it all. **All** lists the finished ones too.

You don’t have to do it alone:

- **Translate with AI…** suggests the translations for you to check. It needs an [AI set up](/docs/ai/setup).
- **Import and export** gives you a file for a translator. See [Work with a translator](/docs/languages/files).

::: warning Leave the codes as they are
In a text such as *Well done, %Name%*, the part between percent signs is a [variable](/docs/interact/variables): the course puts a value there, here the name the learner typed. You can move it in the sentence, but not translate it. Without it, the row says **A placeholder or a blank is missing, or it is too long**.
:::

## Translate on the slide

It’s often better to translate where you see how much room there is.

1. At the bottom right of the window, click the globe and choose the language. The slide changes to it.
2. Double-click a text. A small box shows the main text and the translation.
3. The cursor is already in the translation. Change it, then click outside the box or press <kbd>Esc</kbd>.

![The label Se aprueba con 75% takes two lines. In the box it is changed to Aprobado 75%, which fits on one](images/translate-canvas.mp4)

An outline marks each object with a text still to translate.

The globe is there only once the course has a second language. The [preview](/docs/check/preview) uses the language you choose here too.

![The menu of the globe with English, Español and Translations. Español is chosen and the slide is in Spanish](images/translate-globe.webp)

### Check the length

A translation is often longer than the English. Go through every slide in each language and look for text that runs over others or wraps badly. You can use shorter words, make the box larger, or let the text shrink to fit with [Autofit](/docs/objects/text). The size and place of an object are the same in all languages, so leave some room from the start.

## Change a text that is already translated

When you change a main text, its translations are out of date. Learners see the new text in the main language until you deal with it, never a translation that says something else.

1. Open **Translations > Texts**. The row says **The main text changed**.
2. Correct the translation. If it is still good, for instance because you only fixed a typing mistake, choose **Still right**.

## Use another picture or sound

A screenshot with English words, or a voice, needs its own file for each language.

1. Add the new files to the [media library](/docs/media/library).
2. In **Translations**, choose **Pictures and media** and then the **Language**.
3. Beside each file, choose the one for this language. **Same as the main language** leaves it as it is.

If you replace the main file later, the row says **The main file changed**, and the main file is used until you choose again.

If a voice is longer or shorter in the new language, play the slide: what appears at a certain second may no longer match the words.

## Languages written from right to left

For Arabic, Hebrew, Persian, Urdu and others, CourseCraft writes the text from right to left and turns the player around too: Play is on the right, and Next points left.

![A slide in Arabic in the preview. The text starts at the right, and the player has Play at the right end and an arrow to the left for Next](images/translate-arabic.webp)

The objects on the slide stay where they are. Check these things on each slide:

- arrows you drew or typed, which may point the wrong way;
- texts that start beside an icon or a line, because they now start at the other end of their box;
- titles of two or more lines. Arabic letters need more height, and the lines may touch the text below.

## What learners see

A course with several languages opens in the learner’s own, if it has it: the language set in the LMS, or else in the browser. Otherwise it opens in the main one.

A **globe button** in the player opens the list. Learners can change language at any moment and stay on the same slide, with their answers and score. The course remembers the choice for next time.

::: details If you turned the player bar off
The globe is then only on the start screen, before the course begins.
:::

The globe doesn’t appear in the preview. There you choose the language at the bottom of the main window, before you open it.

Results reach the LMS in the main language, whatever the learner chose, so your reports stay together.

## Publish one language or all

When the course has more than one language, **Publish** has a **Language** row:

- **All, learners choose** puts every language in one file. It’s the best choice for most courses.
- A single language makes a file for that one only. Use it when each country has its own course in the LMS. CourseCraft adds the code of the language to the suggested file name, and the LMS keeps the results of each course apart.

## Related

- [Work with a translator](/docs/languages/files)
- [The player’s own words](/docs/player/labels)
- [Captions](/docs/media/captions)
