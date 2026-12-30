---
title: Decide when an eLearning course is complete
description: Choose what learners must do to finish a CourseCraft course, by slides seen, quiz result or your own rule, and which status and score the LMS receives.
---

# When a course is complete

An LMS, the website that keeps your organisation’s courses, waits for the course to say *this person has finished*. You decide what finished means: seeing every slide, passing the quiz, or something of your own.

## Choose the rule

1. Choose **Publish** at the top right, then **LMS**.
2. Scroll to **Tracking and reporting**.
3. Tick one or more rules.
4. If you ticked more than one, say above them whether one is enough or all are needed.

![Tracking and reporting with two rules ticked, at least 80 per cent of the slides and the quiz result, and the choice When all rules are met](images/completion-rules.webp)

| Rule | A learner meets it when | Good for |
|---|---|---|
| **Slides viewed** | They have opened the slides you ask for | Information people must have seen, such as a new policy |
| **Quiz result** | They reach the results slide of the quiz and get a result | Anything where you need to know that people have understood |
| **Variable condition** | A value of yours reaches a certain point | Special cases, such as three practical tasks out of five done |

A **variable** is a value the course remembers, such as a number of points. See [Variables](/docs/interact/variables).

### Slides viewed

| Choice | What it asks |
|---|---|
| **All slides** | Every slide. The number is beside it |
| **At least … % of slides** | A share, for example 80%. The window says how many slides that makes |
| **At least … slides** | A number of slides |

A slide counts as viewed as soon as it opens. To make people stay until the end of each one, see [How learners move](/docs/player/navigation).

If learners choose their own way through the course, don’t ask for all slides. A cook who follows the path for the kitchen will never open the slides for the waiters. Ask for a share or a number everyone can reach.

### Quiz result

Choose the **results slide**, the slide that shows the score. A course can have more than one quiz, and only the one you choose here counts. If there is no results slide yet, [add one](/docs/questions/results).

### Variable condition

Choose the variable, how to compare it and the value. For example, *tasks_done*, **≥**, *3*. You can also compare it with another variable. **Course.Progress**, which CourseCraft keeps for you, is the percentage of the course the learner has done.

## One rule or all of them

| Choice | What it means |
|---|---|
| **When any rule is met** | The first rule that is met finishes the course |
| **When all rules are met** | The course is finished only when every ticked rule is met. The score of the quiz goes to the LMS right away, but passed or failed waits for the rest |

For a safety course, **Slides viewed** and **Quiz result** with **When all rules are met** is a good choice. Nobody can jump to the quiz, guess well and be done.

## If nothing is ticked

An orange box says that nothing marks the course complete. The LMS would then show it as unfinished for ever, whatever learners do.

![An orange box in the Publish window warns that nothing marks the course complete, with two buttons below it](images/completion-warning.webp)

- **Complete it when all slides are viewed** ticks the first rule for you.
- **Add Finish button** puts a button **Finish** on the last slide. The course is complete when the learner clicks it.

### Finish it with a trigger

The Finish button works with a **trigger**, an instruction such as *when this happens, do that*. You can make your own, for example on a button *I have read and understood*. See [Every action, event and condition](/docs/interact/reference). These triggers always work, whatever rules you tick.

## Set the passing score

The score is a percentage of the points in the quiz. Below the passing score a learner fails, at or above it they pass.

1. In the Publish window, choose the link beside **Passing score**. It opens the page about the quiz in **Course Info**.
2. Set the score.

The same page has the number of attempts and a time limit. They’re explained in [Points, attempts and time](/docs/questions/scoring). If the link says **Not graded**, the quiz gives no pass or fail.

## Which status the LMS shows

| What happened | What the LMS receives |
|---|---|
| The learner opened the course and stopped halfway | Incomplete |
| They met a rule about slides or a variable, or used a finish button | Completed |
| They passed the quiz | Passed, with the score |
| They failed the quiz | Failed, with the score |

Most LMSs show both the status and the score, from 0 to 100. How they write them, and whether *failed* counts as done, depends on the LMS.

### With SCORM 1.2, choose which word wins

SCORM 1.2 has room for a single word, so *completed* and *failed* can’t stand side by side. **Report status as** decides.

![The list Report status as, open, with its six choices](images/completion-status.webp)

| Choice | What the LMS shows |
|---|---|
| **Automatic (quiz result wins)** | The result of the quiz, if there is one. Someone who has seen everything but failed shows as failed. The usual choice |
| **Automatic (completion stays)** | Once completed, it stays completed, even if the quiz is failed later. The score is recorded all the same |
| **Passed / Incomplete** | Passed, or not finished yet. Nobody ever shows as failed, which suits a quiz people repeat until they pass |
| **Passed / Failed** | Always the result |
| **Completed / Incomplete** | Only whether they finished |
| **Completed / Failed** | Finished, or failed |

If your LMS gives the next course only to people with *completed*, choose one of the last two. A learner who has passed never goes back to a lower status.

The other standards send both facts, so they don’t need this choice.

## Check it

**Test course** takes the course once well and once badly, and tells you whether the right status comes out. See [Test the whole course](/docs/check/test-course).
