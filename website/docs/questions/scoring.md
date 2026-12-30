---
title: Quiz points, attempts, passing score and time limits
description: Set how many points a question is worth, take points off, reward a partly right answer, limit attempts or time and choose the passing score.
---

# Points, attempts and time

Every graded question gives points. Together they make the score of the course, and the passing score says how much is enough. If you change nothing, each question is worth 10 points, has one attempt, and people pass with 80 %.

## Set the points of a question

Select the question and open the **Question** tab. Under **Scoring and attempts** you find:

| Setting | What it does |
|---|---|
| **Points** | What a right answer is worth. Give more to the questions that matter most |
| **Scoring** | How points are given. See below |
| **Attempts** | How many times learners can answer: **1**, **2**, **3**, **5** or **Unlimited** |
| **Shuffle choices** | Shows the answers in a different order to each learner. Only for **Multiple choice**, **Multiple response** and **True / false** |
| **Practice (not scored)** | Learners answer and read the message, but the score doesn’t change |
| **Points off when wrong** | Takes points away for a wrong answer. See below |
| **Limit the time for this question** | Minutes and seconds to answer. See below |

The same settings are in **Form View**, under **Display and scoring**. There, **0** attempts means no limit.

## Change several questions at once

1. In the **Slides** list, click the first question. Hold <kbd>Ctrl</kbd> (<kbd>⌘</kbd> on a Mac) and click the other questions, or hold <kbd>Shift</kbd> and click the last one. Select at least two questions.
2. Open the **Question** tab. It says **2 questions selected** (or how many you picked) and shows only the shared settings: **Points**, **Points off when wrong**, **Attempts (0 = unlimited)**, **Shuffle** and **Limit the time**.
3. Change the setting you want. Only that setting changes, and one **Undo** puts them all back.

Where the questions have different values, the setting shows **Mixed**. Ticking a **Mixed** **Limit the time** box gives the 1-minute default only to the questions without a limit; questions that already have a limit keep theirs. A setting that only some of the questions have says how many it applies to, for example **Applies to 2 of 3** for **Shuffle** when one of the questions is a fill-in. A slide without a question is left alone.

You can also right-click any selected question in the **Slides** list and choose **Question settings…** to open the **Question** tab.

::: tip The same settings for all new questions
In **File > Course Info… > Quiz**, under **New questions start with**, you choose the points, the attempts and the order that every new question starts with. Questions you already have stay as they are.
:::

## Reward a partly right answer

**Scoring** has up to three choices, according to the kind of question. **Fill in**, **Numeric** and **Custom question** don’t have it: the answer is right or it isn’t.

| Scoring | What it does | When to use it |
|---|---|---|
| **All or nothing** | All the points for a right answer, none for the others | Most questions |
| **Partial credit** | A share of the points for each part that is right | Questions with many parts: **Multiple response**, **Sequence**, **Matching**, **Hotspot**, **Drag and drop**, **Word bank** |
| **Points per answer** | Each answer has its own points, which you write | When one answer is good and another is acceptable: **Multiple choice**, **Multiple response**, **True / false** |

With **Points per answer**, a **Points** box appears beside each answer.

![Three answers in Form View with 0, 10 and 4 points](images/scoring-choice.webp)

An answer can have points below zero, but a question never gives less than 0. In a **Multiple response** with **Partial credit**, each wrong tick cancels a right one, so ticking everything doesn’t pay.

## Take points off for a wrong answer

**Points off when wrong** discourages guessing. If you write 3, a wrong answer takes 3 points from the total.

- It applies only when the answer earned nothing.
- If learners try again, only their last answer counts.
- The total never goes below 0.

Use it with care, and tell learners before they start.

## Set the passing score

1. Choose **File > Course Info…** and then **Quiz**.
2. Tick **Enable quiz grading and passing percentage**.
3. Write the **Passing score**.

![The Quiz part of the Course Info window, with the passing score, the attempts, the time limit and the review](images/scoring-quiz.webp)

| Setting | What it does |
|---|---|
| **Passing score** | How much is enough to pass, in per cent |
| **Pass by points** | Counts points instead of per cent: *40 points* |
| **Attempts** | How many times learners can take the whole quiz. **0** means no limit |
| **Limit the time to answer** | One time limit for the whole quiz |
| **Show the correct answers** | Shows the right answers when learners look back at the quiz |
| **Show only the wrong answers** | Looking back, learners see only what they got wrong |

A percentage is rounded down: someone with 79.9 % has 79 % and doesn’t pass at 80 %. With five questions of 10 points each, 80 % means four right answers.

Learners read their score on a [results slide](/docs/questions/results). What your learning platform records is in [When a course is complete](/docs/publish/completion).

## Limit the time

There are two clocks, and you can use either.

| Clock | Where | How it runs |
|---|---|---|
| **For one question** | **Question** tab, **Limit the time for this question** | Only while the question is on the screen. From 10 seconds to a day |
| **For the whole quiz** | **Course Info… > Quiz**, **Limit the time to answer** | From the first question, on every slide, until the end |

When the time of a question ends, the answer is submitted as it is and the question closes. When the time of the quiz ends, the answer on the screen is submitted and the results slide opens. The clock of the quiz stops while the learner has the course on pause.

::: warning Give more time than you need
Some people read slowly, use the keyboard only or listen to the page being read aloud. Set a limit only when time is part of the skill, and be generous.
:::

## Shuffle answers and questions

- **Shuffle choices** mixes the answers of one question. The order stays the same for that learner during the session. Don’t use it if an answer says *All of the above*.
- **Sequence**, **Matching** and **Word bank** are always mixed.
- To show different questions to each learner, use a [question bank](/docs/questions/banks).

## Next

- [Results and certificates](/docs/questions/results)
- [Feedback](/docs/questions/feedback)
