---
title: Publish a course for an LMS (SCORM, xAPI and cmi5)
description: Publish your CourseCraft course for an LMS step by step. Choose between SCORM 1.2, SCORM 2004, xAPI and cmi5, upload it, and update it later.
---

# Publish for an LMS

An **LMS**, or learning management system, is the website where an organisation keeps its courses. It knows who the learners are, gives them their courses and records who finished and with what score. Publish this way when you need those records, for instance to show that everyone took the fire safety course.

For the course and the LMS to understand each other they need a common language. The most widespread is **SCORM**. A course published as SCORM is one zip file, and almost any LMS can read it.

## Publish and upload

1. Choose **Publish** at the top right. The page **LMS** is open unless you used another one last.
2. Leave **LMS standard** on **SCORM 1.2**, unless your LMS asks for another.
3. Look at **Tracking and reporting**. It says when a learner has finished. If an orange box says that nothing marks the course complete, choose one of its two buttons. See [When a course is complete](/docs/publish/completion).
4. Choose **Test course**. In a few seconds CourseCraft takes the course by itself and says whether a learner can pass, fail and come back later.
5. Choose **Publish**, and say where to save the zip file.
6. In your LMS, add a new course, activity or package and choose the zip file. Don’t unzip it.
7. Open the course in the LMS as a learner, finish it, and check that the LMS says so.

![The Publish window after Test course. A line at the top with three ticks says that Pass, Fail and Resume work](images/lms-test.webp)

The names in step 6 differ from one LMS to another. Look for words such as *SCORM*, *package* or *upload*.

::: tip Try it with a test learner
Use a learner made for tests, not your own account as administrator. Some LMSs don’t record what an administrator does, and it looks as if the course didn’t work.
:::

## Choose a standard

![The list LMS standard, open, with its six choices](images/lms-standards.webp)

| Standard | Choose it when |
|---|---|
| **SCORM 1.2** | You’re not sure. It works in almost every LMS |
| **SCORM 2004 (4th edition)** | Your LMS asks for SCORM 2004, or the course is very long. It has more room to remember where a learner was |
| **cmi5** | Your LMS says that it supports cmi5. It is newer, and sends more detail about what learners do |
| **xAPI (Tin Can)** | Your organisation collects results in a **Learning Record Store**, or LRS, a database made for that |
| **LTI 1.3 (for the CourseCraft LTI server)** | A technical colleague runs your own CourseCraft server. See [LTI and Common Cartridge](/docs/publish/lti) |
| **Common Cartridge (pages and quizzes)** | You want the LMS to turn the course into its own pages and quizzes. See [LTI and Common Cartridge](/docs/publish/lti) |

For learners there is no difference between the first four: the slides look and work the same. The difference is in what the LMS receives. SCORM records the status, the score, the time and the place where a learner stopped. xAPI and cmi5 send statements, short sentences such as *Anna answered Question 2*.

If the instructions of your LMS name several, take SCORM 1.2 first. Change only if you miss something.

## Choose the status the LMS shows

With SCORM 1.2 an LMS shows a single word for each learner, although two things may be true: they have seen everything, and they failed the quiz. **Report status as** decides which word wins. It’s explained in [When a course is complete](/docs/publish/completion).

## Keep playing when the connection drops

Tick **Works offline** for people on trains, ships or sites with a weak signal. The learner’s browser downloads the whole course, media included, and keeps it. Once open, the course goes on without a connection. It can’t be opened from the LMS without one, because the LMS itself is online.

The LMS must have an address that starts with `https`. Leave the box empty for short courses on office computers: a download of the whole course at the start is then of no use.

## Send results to a second place

With SCORM you can also send detailed statements to a Learning Record Store. It’s an option for organisations that have one.

1. Under **Learning record store**, tick **Also send xAPI statements to an LRS**.
2. Fill in **Endpoint URL**, **Key** and **Secret**. The person who runs the LRS gives them to you.
3. Fill in **Activity ID base**, the web address used to name the course in the statements. Ask the same person which one to use.

::: warning Anyone with the file can read the key
The key and the secret are stored inside the published file. Ask for a key that can only write, not read, and never use your own password.
:::

## Update a course people have already started

You found a mistake, or a rule has changed. Publish again, and in the LMS **replace the file of the same course** instead of adding a new one. Whether learners keep their progress depends on the LMS: many ask, or have a setting for it. If the LMS keeps it, the course does the rest:

| You changed | What happens to people who had started |
|---|---|
| A text, a picture, the wording of a question | They go on from where they were, with their answers |
| The right answer or the points of a question | The old answer to that question is dropped, and they answer it again |
| You added slides | The new slides count as not seen |
| You deleted slides | They are forgotten. If someone had stopped on one, they land on the nearest slide before it |
| The names or kinds of variables | A variable keeps its value only if the name and the kind are still the same |

People who had finished remain finished.

::: tip For a large change
If half of the course is new and everybody should take it again, add it to the LMS as a new course. The old records stay as proof.
:::

## Common problems

| What you see | What to try |
|---|---|
| The LMS refuses the file | Check that you uploaded the zip as it was, not a folder or a zip made again by hand. Then try the other SCORM |
| It says the file is too large | [Reduce the quality](/docs/publish/quality), or ask the administrator to raise the limit |
| The course never shows as finished | Look at **Tracking and reporting**. Often there is no rule, or a rule nobody can meet, such as all slides when one is hidden |
| It shows as finished, but there is no score | The score comes from a [results slide](/docs/questions/results). Check that learners reach it |
| Learners always start from the first slide | Look at how the course [opens next time](/docs/player/navigation), and check that the LMS lets learners go on with the same attempt |
| A score is missing for one person | Ask them to close the course with its window or with your exit button, and not to turn off the computer while it’s open |

To see what the course sends while you take it, open the preview and press <kbd>F6</kbd>. See [Preview](/docs/check/preview).
