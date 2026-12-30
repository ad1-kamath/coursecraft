---
title: Import quiz questions from a spreadsheet
description: Write quiz questions in a spreadsheet, one for each row, and bring them all into a CourseCraft question bank. The columns, an example and common errors.
---

# Questions from a spreadsheet

Often the person who knows the subject isn’t the one who builds the course. Give them a spreadsheet: they write one question for each row, and you bring them all in at once.

## Prepare the sheet

The first row holds the names of the columns, written exactly as here. Their order doesn’t matter. Each row after it is a question.

| type | question | choice1 | choice2 | choice3 | correct | points |
|---|---|---|---|---|---|---|
| multiple_choice | Where is the assembly point? | The car park | The canteen | The lift | 1 | 10 |
| multiple_response | What do you do when the alarm sounds? | Leave at once | Fetch your bag | Close the doors | 1;3 | 10 |
| true_false | You may use the lift during a fire. | | | | false | 10 |
| fill_in | Which number do you call for the fire service? | | | | 112;999 | 10 |
| numeric | How many fire exits does the warehouse have? | | | | 4 | 10 |

| Column | What goes in it |
|---|---|
| **type** | The kind of question. See the next table |
| **question** | The question |
| **choice1** to **choice10** | The answers to choose from |
| **correct** | What is right |
| **points** | What it is worth. If empty, 10 |
| **feedback_correct** | What learners read after a right answer. Optional |
| **feedback_incorrect** | What learners read after a wrong answer. Optional |
| **reuse** | For **word_bank**: write `true` if a word can go in several gaps. Optional |

## Say what is right

| type | What to write in **correct** |
|---|---|
| `multiple_choice` | The number of the right answer: `2` |
| `multiple_response` | The numbers of all the right answers: `1;3` |
| `true_false` | `true` or `false` |
| `fill_in` | Every answer you accept: `112;999` |
| `numeric` | A number, `4`. Or a range, `10:20`. Or a number give or take a little, `5+-0.1`. Or a limit: `>5`, `>=5`, `<5`, `<=5`, `!=5` for any number but 5 |
| `how_many` | As `numeric`. Learners get a plus and a minus button |
| `word_bank` | Extra words that fit nowhere, or nothing. In **question**, put braces around the words to hide: *Bend your {knees}.* |
| `sequence` | Nothing. Write the steps in **choice1**, **choice2** and so on, in the right order |
| `ranking` | Nothing. As `sequence`, with a list beside each step |

Write decimal numbers with a point: `2.5`. The other kinds of question, such as **Matching** or **Hotspot**, can’t come from a sheet: [add them](/docs/questions/add) in CourseCraft.

## Bring the questions in

1. In your spreadsheet program, save the sheet as **CSV UTF-8**. CSV is a plain text file that every spreadsheet can write.
2. In CourseCraft, choose the arrow under **Slides > Import**, then **Questions from CSV…**.
3. Choose the file.

![The menu of the Import button, with Questions from CSV](images/import-menu.webp)

The questions arrive in a new [question bank](/docs/questions/banks), at the bottom of the **Slides** panel. Click one to look at it.

![The bank Fire safety with its five questions, and the first one open on the slide](images/import-bank.webp)

They aren’t in the course yet. To use them, [draw some from the bank](/docs/questions/banks).

You can undo the whole import with <kbd>Ctrl</kbd>+<kbd>Z</kbd> (<kbd>⌘</kbd>+<kbd>Z</kbd> on a Mac).

## If the file isn’t accepted

If any row is wrong, nothing is imported, and a message lists every problem with its row. The row of names is row 1, so the numbers are the same as in your spreadsheet. Correct it, save the CSV again and repeat.

| Message | What to do |
|---|---|
| *the header row has no `type` column* | Check the names in the first row. They must be in the first row, spelt as in the table above |
| *type "multi_choice" is not known* | Copy the name of the kind from the table above |
| *correct answer 7 but only 3 choices* | The number in **correct** points to an answer that isn’t there |
| *a true_false question needs correct to be true or false* | Write `true` or `false` in English, whatever the language of the course |

The columns can be separated by commas, semicolons or tabs, whichever your spreadsheet writes. CourseCraft finds out from the first row.

A file can have up to 2,000 rows and 5 MB.

## Related

- [Question banks](/docs/questions/banks)
- [Command line](/docs/reference/command-line): import questions without opening the window.
