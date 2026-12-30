---
title: Publish with LTI 1.3 or as a Common Cartridge
description: Two special ways to bring a CourseCraft course into an LMS, as the LMS’s own pages and quizzes or from your own server, and what each one leaves out.
---

# LTI and Common Cartridge

Most people don’t need this page: to put a course in an LMS, the platform that keeps your organisation’s courses, use [SCORM](/docs/publish/lms). These two are for schools and universities, and for organisations with their own technical staff.

| | What it is | Choose it when |
|---|---|---|
| **Common Cartridge** | A file that the LMS takes apart and turns into its own pages and quizzes | Teachers want to go on changing the content in the LMS |
| **LTI 1.3** | A link between the LMS and a server of yours, where the course stays | You serve one course to several LMSs, and want to update it in one place |

## Publish as a Common Cartridge

1. Choose **Publish** at the top right, then **LMS**.
2. In **LMS standard**, choose **Common Cartridge (pages and quizzes)**.
3. Open **What changes in a cartridge** and read what will be different in your course.
4. Choose **Publish**, and say where to save the file. Its name ends in `.imscc`.
5. In the LMS, open a course and look for a command to import content. Choose the file, as a *Common Cartridge*.
6. Read the pages and try the quizzes in the LMS.

![The Publish window with Common Cartridge chosen, and the list of what changes in a cartridge](images/lti-cartridge.webp)

### What becomes what

| In CourseCraft | In the LMS |
|---|---|
| A scene | A module |
| A slide | A page, with its texts, pictures and media one under the other |
| A layer | Written out on the page |
| The questions of a scene | A quiz of the LMS |
| Matching, sequence, drag and word bank questions | Multiple-choice questions |
| Questions with a picture to click, and other kinds a cartridge doesn’t know | Plain pages |

### What is left out

The course isn’t played as slides, so what depends on the player is gone:

- triggers, animations, and links from one slide to another;
- buttons, unless they open a web page;
- shapes without text, and what the slide master draws, such as a logo;
- points for partly right answers and limits on attempts;
- all languages but one.

Variables in a text show the value they have at the start.

CourseCraft doesn’t follow the learners here, so there’s nothing to set about completion. The LMS gives the marks of its own quizzes. If you need the course as you made it, use SCORM.

## Serve a course with LTI 1.3

With **LTI**, short for Learning Tools Interoperability, the course isn’t uploaded into the LMS. It stays on your own server, and the LMS opens it from there. The learner notices nothing, and the score goes back into the gradebook.

This needs a second program, the **CourseCraft LTI server**. It isn’t part of the app you install: a technical colleague builds it from CourseCraft’s source code and keeps it running. Without it, a course published for LTI can’t be used.

What you do in CourseCraft:

1. Choose **Publish**, then **LMS**.
2. In **LMS standard**, choose **LTI 1.3 (for the CourseCraft LTI server)**.
3. Look at **Tracking and reporting**, as for any [other LMS](/docs/publish/completion).
4. Choose **Publish**, and give the file to your colleague.

### What the server can do

- Serve several courses. A teacher who adds the tool in the LMS chooses one from a list.
- Send the score and the status to the gradebook of the LMS. If the LMS doesn’t answer, it tries again later.
- Show teachers a class list with who hasn’t started, who has finished and the score, if the LMS shares the names.

::: details For the person who runs the server
You need a computer with a public `https` address, and the right to register an external tool in the LMS.

The program is `coursecraft-lti`, in the folder `apps/coursecraft-lti` of the source code. It listens on `127.0.0.1` only, so put it behind your own web server with HTTPS. Its settings are in a file, `lti.json`: the addresses and the client ID from the LMS, your public address, a private key, and the folder with the published course.

```sh
coursecraft-lti check lti.json
coursecraft-lti serve lti.json
```

`check` prints the addresses and the key ID to enter in the LMS. `serve` starts the server. It needs the course as a folder, so unzip the published file first, or publish into a folder with the [command line](/docs/reference/command-line). Every field of `lti.json` is explained in the chapter *LTI 1.3* of `docs/cli.md`, in the source code.
:::
