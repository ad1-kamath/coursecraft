---
title: Make an accessible eLearning course
description: What accessibility means in a course, how to check it in CourseCraft, how to fix colours that are hard to read, and what only a person can check.
---

# Make a course everyone can use

An accessible course works for people who can’t see well, can’t hear, can’t use a mouse or need more time. In many places the law asks for it, and it helps everyone else too: think of a phone in the sun, or a noisy workshop.

## Who you do it for

| Someone who | Needs |
|---|---|
| Can’t see the screen, and uses a **screen reader**, a program that reads it aloud | A [description of each picture](/docs/accessibility/alt-text), slide titles, and a sensible [reading order](/docs/accessibility/focus-order) |
| Sees poorly, or doesn’t tell some colours apart | Large text, strong contrast, and no meaning given by colour alone |
| Can’t hear, or has no headphones | [Captions](/docs/media/captions) |
| Doesn’t use a mouse | Everything reachable [from the keyboard](/docs/accessibility/focus-order) |
| Reads slowly or gets distracted | Time enough, short texts, little movement |

## Check your course

1. Choose **File > Check Course**.
2. Choose **Accessibility** on the left.
3. Click a line in the list. CourseCraft goes to the slide and selects the object. The window stays open, so close it or move it if it covers what you need.
4. Fix it. Many lines have a small button right under **Fix** that either repairs the problem or takes you to the right place.

When there are safe repairs, a **Fix all** button appears at the top with the number it will fix. It fixes all of them in one step, and <kbd>Ctrl</kbd>+<kbd>Z</kbd> (<kbd>⌘</kbd>+<kbd>Z</kbd> on a Mac) takes it back:

- **Repeated tab order numbers** get numbers of their own, keeping the exact order learners get today.
- **Invalid phone places** (outside 1 to 999) are cleared.
- **Interactive objects marked Decorative** are no longer decorative, as long as they already have a label or description.
- **Empty slide titles** are filled from the slide's title box, question prompt, or first text.

Some fixes run one at a time, so you can check each slide as you go: **Make the text 16 px**, **Make it larger** (at least 24 by 24 px, when the object isn’t locked), **Turn off autoplay**, and **Show on phones**.

Buttons like **Add alt text…**, **Add captions…**, **Add description**, **Fix colours…**, **Go to slide**, and **Go to question** open the window or field where you fix it yourself. Lines that need your judgement have no button.

If a finding is right for the checker but wrong for your course, choose **This is fine** beside the fix button. That takes it off the list, out of **Fix all**, and out of the count at the bottom of the window. Accepted findings are kept under a folded **Accepted** section at the end of the list, where **Undo** puts one back. If you later change the part the finding is about — for example, replace a picture or edit the words, size, or colour of text — CourseCraft brings the finding back automatically. Accepted findings are kept in **.ccraft** files and folder projects only, and are never included when you publish or export your course.

![The Accessibility page of Check course. A red line says that a picture has no alt text, another that a slide title is empty](images/check-window.webp)

The lines stand under the slide they belong to, and the slides with errors come first. **Whole course** holds what belongs to no single slide. Each line begins with how serious it is:

- **error**, in red: some people can’t use this part. Correct it.
- **warning**, in amber: probably a barrier. Look at it.
- **note**, in grey: CourseCraft can’t tell, and asks you to look.

The number after **WCAG** is the rule it comes from, in the international guidelines for accessible content. You need it only if someone asks for it.

The button at the bottom left of the main window counts the errors and warnings of this page together with the [problems of the course](/docs/check/problems). It leaves out the notes, so it can say **No problems** while there is still something here to look at.

### What it finds

| Subject | What the check looks for |
|---|---|
| Pictures | A missing description, also on pictures used as answers |
| Titles | A course or a slide without a title. The screen reader says it first |
| Colours | Text too similar to its background |
| Text size | Text smaller than 16 px |
| Buttons and controls | One without a name, or smaller than 24 by 24 px |
| Hotspots and groups | Areas to click without a name |
| Charts | A chart without a title or a description |
| Sound and video | No captions, no description of a video, sound that starts by itself and can’t be paused |
| Time | A slide that goes on by itself, or a timer, with no way to pause |
| Keyboard | Objects that need a double-click, objects set as decorative that people must click, two objects with the same place in the order |

## Fix colours that are hard to read

**Contrast** is how much a text stands out from what is behind it. Black on white is 21:1. Normal text needs at least 4.5:1.

If the check finds text with too little contrast, there is a button at the top of the list.

1. Choose **Fix hard-to-read colours…**. Each row is one colour, with the number of places where you use it.
2. Choose what to do with it in the menu. The sample on the right shows the result.
3. Choose **Apply**. All the places change together, and one <kbd>Ctrl</kbd>+<kbd>Z</kbd> (<kbd>⌘</kbd>+<kbd>Z</kbd> on a Mac) takes it back.

![The Hard-to-read colours window. A pale gold text with contrast 1.8 to 1 becomes a dark brown with 4.5 to 1](images/check-colours.webp)

| Choice | What you get |
|---|---|
| **Nearest readable shade** | The same colour, darker or lighter, as little as needed |
| **White** or **Black** | The strongest contrast |
| **Another colour** | A colour you choose |
| **Keep** | No change |

Text over a picture isn’t in this window, because its background changes from point to point. If it’s hard to read, put a plain shape behind the text.

To check one text while you work, select it and open **Properties > Slide > Accessibility > More…**. **Check contrast** says **Pass** or **Fail**.

If many slides have the same weak colour, it probably comes from the theme. Change it there, in [Themes, colours and fonts](/docs/slides/themes).

## Check by hand

No program can prove that a course is accessible. It sees that a picture has a description, not whether the description is right. **Check by hand**, in the same window, lists what a person must look at.

![The Check by hand page, with seven things to check, from the reading order to a test with a real screen reader](images/check-by-hand.webp)

The best test takes ten minutes:

1. Publish the course [for the web](/docs/publish/web) and open it in a browser. The preview doesn’t speak to screen readers.
2. Put the mouse away. Take the whole course with <kbd>Tab</kbd>, <kbd>Enter</kbd> and the arrows.
3. Turn on a screen reader and close your eyes. Windows has **Narrator**, the Mac has **VoiceOver**.

If you can, ask someone who uses a screen reader every day. They find in minutes what you wouldn’t notice.

## A short checklist

- Every slide has a title that says what it is about.
- Every picture that matters has a description. The others are marked **Decorative**.
- Text is 16 px or larger, with good contrast.
- Nothing depends on colour alone. Write *Correct* beside the green tick.
- Instructions name the button. *Choose Start*, not *Choose the button on the right*.
- Every recording has captions, and every video says in words what it shows.
- Nothing goes on by itself without a way to stop it.
- You took the course from the first slide to the last with the keyboard only.
- Learners have the [accessibility settings](/docs/player/learners) in the player: larger text, high contrast and less motion.
