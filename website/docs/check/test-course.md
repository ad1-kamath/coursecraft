---
title: Test a whole eLearning course automatically
description: Let CourseCraft take your course by itself, once passing, once failing and once coming back later, and tell you where a learner would get stuck.
---

# Test the whole course

**Test course** takes your course for you, from the first slide to the last, in a few seconds. It clicks the buttons, answers the questions and tells you if a learner would get stuck. Use it before you publish, and again after each large change.

## Run the test

1. Choose **Publish** at the top right.
2. Choose **LMS** or **Web** on the left. For an LMS choose the format too: the test checks its rules.
3. Choose **Test course** at the bottom left. Nothing is published.
4. Read the result, above the settings. If you don’t see it, scroll to the top.

![The Publish window after a test. A line with three ticks says that Pass, Fail and Resume work](images/test-course-result.webp)

If **Test course** is grey, the course has errors. Fix those first: see [Find and fix problems](/docs/check/problems).

## What it does

It plays the part of three learners:

| Learner | What they do | What you want to read |
|---|---|---|
| **Pass** | Answers everything correctly | **Pass works ✓**: they reach the end and pass |
| **Fail** | Answers wrongly | **Fail works ✓**: they reach the end and don’t pass. **(with retry)** means they also tried the quiz again |
| **Resume** | Closes the course halfway and opens it later | **Resume returns to slide 7 ✓**: they come back to where they were |

If you use [question banks](/docs/questions/banks), which draw other questions for each learner, it takes the course ten more times with different draws. **Question bank: 10/10 seeds passed** means that all went well.

**Peak resume data** is the most the course had to remember, with the limit of the LMS, for instance *118/4096 characters*. As long as the first number is well below the second, all is fine. If it goes over, in long courses with many questions and variables, choose **SCORM 2004** in the Publish window if your LMS accepts it: it has room for 64,000.

## When something is wrong

The result is in red, and a button says on which slide and why.

![A test in red. Pass, Fail and Resume are stuck on Three everyday hazards, and a button leads to that slide](images/test-course-stuck.webp)

Click the button. The Publish window closes and you are on that slide.

| The result says | What it means | What to do |
|---|---|---|
| **stuck on** a slide | There is no Next, no button and no trigger that goes on | Add a way forward. Play the slide in the [preview](/docs/check/preview) with **Why?** open |
| *Made no progress on this slide* | The test tried everything and the slide didn’t change | Look at what the learner must do first, and try it yourself |
| *Pass learner did not pass the quiz* | Even with every answer right, the score is too low | Look at the [points and the passing score](/docs/questions/scoring) |
| **OVERFLOW** | The course must remember more than the LMS accepts | Choose another format, or use fewer variables |
| **LMS issue** | The course would send something the LMS refuses | Read the lines below the result |

Then run the test again. When you change the course, the old result no longer counts.

## What it can’t test

Some things need you. The result then says **needs a manual test** beside the name of the slide:

- questions with a free answer, which a person must read, and those scored by your own variables;
- [JavaScript](/docs/interact/javascript), which only runs in a browser.

It doesn’t say either whether a text is clear, a voice is too fast or a slide looks good. Take the course yourself once, and [ask others](/docs/check/review) to do the same.

## Keep the result

After a test, the report in **File > Check Course** includes it: the line at the bottom says **With Test course results**. See [Find and fix problems](/docs/check/problems).
