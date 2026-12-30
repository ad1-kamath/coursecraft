---
title: Check spelling, find and replace text
description: Correct spelling mistakes while you type or in the whole course, check other languages, and change a word everywhere at once with find and replace.
---

# Spelling, find and replace

Learners notice a spelling mistake, and trust the course a little less. CourseCraft marks mistakes as you type and can check the whole course before you publish it. When a name or a rule changes, it can also change the word everywhere.

## Correct a word while you type

A red wavy line marks a word that isn’t in the dictionary.

1. Double-click the text to edit it.
2. Click the marked word with the right mouse button.
3. Choose the right word from the list.

![The word recepton is underlined in red. Its menu offers reception, receptor and precept, then Add to dictionary and Ignore](images/spelling-marks.webp)

If the word is right, such as the name of your company, choose **Add to dictionary**. CourseCraft remembers it for all your courses. **Ignore** only removes the mark.

If the marks disturb you, open **File > Preferences…**, choose **Editing** and clear **Check spelling as you type**.

## Check the whole course

Do this once before you publish. It reads every slide, also the texts that are hidden until the learner clicks.

1. Choose **Home > Spelling**, the sign with the letters abc, or press <kbd>F7</kbd>.
2. Read the sentence at the top. The word in question is in red.
3. Click the right word under **Suggestions**, or type it in **Change to**.
4. Choose **Change**. The next word appears.
5. Go on until you read **Spelling check complete.**

![The Check spelling window. The word recepton is in red in its sentence, and reception is chosen from three suggestions](images/spelling-window.webp)

| Button | What it does |
|---|---|
| **Change** | Corrects this one |
| **Change all** | Corrects the same mistake everywhere |
| **Ignore** | Leaves this one as it is |
| **Ignore all** | Leaves the word as it is everywhere |
| **Add to dictionary** | Takes the word as right from now on, in every course |
| **Go to** | Shows the slide and the text the word is in |

Words in capital letters and words with numbers, such as `EN397`, aren’t checked. Neither are words that are right but wrong for the sentence, such as “there” for “their”. Read the course once yourself, or ask a colleague.

## Check a course that isn’t in English

CourseCraft checks the language of the course. Set it first:

1. Choose **File > Course Info…**.
2. Under **General**, choose it from the **Language** list. The list has a search field, and the box beside it takes a short code, such as `en-GB` for British English.

British and American English are included. For other languages, CourseCraft needs a **dictionary**, a pair of files with the words of that language. The kind it reads is called Hunspell, which many free office programs use too.

- **On Linux,** it uses the dictionaries installed on your computer.
- **On any computer,** put the two files, which end in `.aff` and `.dic`, in a folder. Then open **File > Preferences…**, choose **Editing**, and choose the folder under **Dictionary folder**.

Without a dictionary for the language, nothing is marked, and the spelling window tells you so.

## Find a word and change it everywhere

The canteen has a new name, or “manager” becomes “team leader”.

1. Press <kbd>Ctrl</kbd>+<kbd>F</kbd> (<kbd>⌘</kbd>+<kbd>F</kbd> on a Mac), or choose **Home > Paragraph > Find / Replace**.
2. Type the word in **Find**. The list shows every place, with the slide it is on.
3. Type the new word in **Replace**.
4. Choose **Replace** to change the marked one, or **Replace all** to change them all.

![Find and replace: the word your is found 8 times on 3 slides, and the list shows each sentence](images/spelling-find.webp)

Click a line in the list to go to that slide. This is also a quick way to find where you wrote something.

| Option | When to tick it |
|---|---|
| **Match case** | To tell “Help” from “help” |
| **Whole word** | To find “art” but not “start”. Tick it before replacing a short word |

The search covers all the text of the course: slides, [layers](/docs/interact/layers), questions, [slide masters](/docs/slides/masters), the glossary, the resources, the labels of the player that you changed, and captions.

::: tip Look at the list before you replace
If **Replace all** changed more than you wanted, press <kbd>Ctrl</kbd>+<kbd>Z</kbd> once. It brings everything back.
:::
