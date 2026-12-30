---
title: Use CourseCraft from the command line
description: Check, publish, export and change CourseCraft courses by typing commands, one course or a whole folder at a time, with examples you can copy.
---

# Command line

You don’t need this page to make courses. The command line is another way to use CourseCraft: you type a command in a **terminal**, a window for text commands, and CourseCraft does it without opening its own window.

It’s worth it when the same thing must be done many times: publish thirty courses for a new LMS, change the passing score everywhere, or check every course each night.

## Find it

The commands are inside the app, so there is nothing else to install. The name of the program depends on your system. After it comes `cli`, then the command.

| System | What to type |
|---|---|
| **Linux**, installed from the archive | `coursecraft cli` |
| **Linux**, AppImage | the path of the AppImage file, then `cli` |
| **macOS** | `/Applications/CourseCraft.app/Contents/MacOS/CourseCraft cli` |
| **Windows** | `& "$env:LOCALAPPDATA\Programs\CourseCraft\coursecraft.exe" cli` in PowerShell |

Try it with a list of all the commands:

```sh
coursecraft cli --help
```

The examples below use `coursecraft`. On another system, put your own beginning in its place.

::: tip On Windows, nothing appears?
CourseCraft has no text window of its own there. Add `| more` at the end of the command, and you see the answer.
:::

## Check a course

Go to the folder with your course first, with `cd` and the name of the folder.

```sh
coursecraft cli validate fire-safety.ccraft
```

```
0 error(s), 0 warning(s)
```

| Command | What it does |
|---|---|
| `validate` | Looks for mistakes that stop publishing |
| `prove` | Takes the course by itself, as [Test course](/docs/check/test-course) does |
| `a11y-check` | Looks for accessibility problems |
| `report` | Does all three, and lists what to fix, what to look at and what is fine |

Each is followed by the name of the course. `report` can write a file:

```sh
coursecraft cli report fire-safety.ccraft -o report.md
```

## Publish

```sh
coursecraft cli publish fire-safety.ccraft --standard scorm12 -o fire-safety.zip
```

The last line says `published 12 file(s)` and the size. After `--standard` you can write:

| Word | What you get |
|---|---|
| `scorm12`, `scorm2004`, `cmi5`, `xapi` | A file for an [LMS](/docs/publish/lms) |
| `web` | A copy for a [website](/docs/publish/web) |
| `review` | A [review copy](/docs/check/review) |
| `lti`, `cartridge` | See [LTI and Common Cartridge](/docs/publish/lti). For `cartridge`, end the file name in `.imscc` |

| Add | What it does |
|---|---|
| `--language es` | Publishes only that language |
| `--each-language` | Makes one file for each language: `fire-safety.en.zip`, `fire-safety.es.zip` |
| `--out-dir folder` | Also writes the content as a folder, ready for a website |

To check a zip file before you upload it, also one that another program made:

```sh
coursecraft cli check-package fire-safety.zip
```

## Export a document or a video

```sh
coursecraft cli export-pdf fire-safety.ccraft -o fire-safety.pdf
coursecraft cli export-docx fire-safety.ccraft --answers -o fire-safety.docx
coursecraft cli export-mp4 fire-safety.ccraft -o fire-safety.mp4
coursecraft cli render fire-safety.ccraft --slide welcome -o welcome.png
```

The last one makes a picture of one slide, here the one with the ID `welcome`. For the PDF and the Word document you can add `--layers`, `--triggers`, `--answers`, `--alt-text` and `--narration`. They are explained in [Video, Word and PDF](/docs/publish/documents).

## Change many courses at once

You write the changes in a small file, a **script**, and give it to `batch` with a folder. This one replaces a job title everywhere and sets the passing score to 80%. Save it as `changes.json`:

```json
[
  { "command": "course.replace",
    "params": { "query": "Fire marshal", "replacement": "Safety officer" } },
  { "command": "course.set_quiz",
    "params": { "passing_percent": 80 } }
]
```

1. See what would change. Nothing is written:

   ```sh
   coursecraft cli batch changes.json --dir courses --dry-run
   ```

2. Read the answer:

   ```
   courses/fire-safety.ccraft:
   Course: quiz passing percent changed from 75 to 80
   course                         result
   courses/fire-safety.ccraft     changed
   courses/healthy-habits.ccraft  no change
   2 course(s): 1 changed, 1 no change, 0 failed
   ```

3. Do it. The changed copies go into a new folder, and your courses stay as they were:

   ```sh
   coursecraft cli batch changes.json --dir courses --out-dir updated
   ```

To publish them in the same go, add `--publish scorm12 --publish-dir packages`. With `--in-place` instead of `--out-dir`, the courses themselves are changed: keep a copy first.

For a single course, use `run`:

```sh
coursecraft cli run fire-safety.ccraft changes.json -o fire-safety-new.ccraft
```

`coursecraft cli commands` lists everything a script can do.

## Bring things in and out

| Command | What it does |
|---|---|
| `new onboarding.ccraft --title "Onboarding"` | Makes an empty course |
| `import-pptx slides.pptx -o course.ccraft` | Makes a course from PowerPoint |
| `import-scorm package.zip -o course.ccraft` | Makes one from a SCORM file. See [Bring in an existing course](/docs/files/import-courses) |
| `import-questions course.ccraft questions.csv -o new.ccraft` | Adds [questions from a spreadsheet](/docs/questions/import) to a question bank |
| `export-xliff`, `import-xliff` | Files for [translators](/docs/languages/files) |
| `comments`, `import-feedback` | Lists the comments of a [review](/docs/check/review), or brings new ones in |
| `diff old.ccraft new.ccraft` | Says in words what differs between two courses |
| `unpack course.ccraft -o folder`, `pack folder -o course.ccraft` | Opens a course as a folder of files, and closes it again |
| `packs`, `apply-pack`, `save-pack` | Lists, uses or saves [themes](/docs/slides/themes) |

`--help` after any command shows all its options:

```sh
coursecraft cli publish --help
```

## Use it in a script of your own

A command that goes well ends with the code 0. `validate`, `prove`, `a11y-check`, `report` and `check-package` end with 1 when something must be fixed, so a nightly job can stop there. Most of them take `--json`, for an answer another program can read.

Close the course in the app before you change its file with a command. Otherwise the next save in the app overwrites the change.

## Related

- [Work with an AI agent](/docs/ai/agents), which can use these commands for you.
