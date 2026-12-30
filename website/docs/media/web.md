---
title: Show a web page, a PDF or an animation on a slide
description: Put a website, an online video, a PDF, your own web files or a Lottie animation on a slide, and learn why some websites stay empty inside a course.
---

# Web pages and Lottie animations

A slide can hold a small window onto something that lives elsewhere, such as a map, an online video or a form. In CourseCraft it is called a **web object**. A slide can also hold a **Lottie animation**, a small drawing that moves.

## Show a web page or an online video

1. Copy the address of the page. It must begin with `https://`.
2. Choose **Insert > Web & Animation > Web Object**.
3. Paste the address in **Address**.
4. Click **Insert address**.

![The Insert web object window, with a field for the address and buttons for an HTML file, a folder and a PDF file](images/web-window.webp)

For YouTube, Vimeo and Google Drive, the address of the page is enough. Some websites give you a piece of code to copy, often under a button called Share or Embed. You can paste that too.

The page doesn’t show while you work. You see a card with the name of the website. Move it and make it as large as the page needs.

![A slide with a web object in the middle. It is an empty card with a globe, the address example.com and a note that it plays only in the published course](images/web-slide.webp)

::: warning Try it in the published course
Web objects are empty in the editor and in **Preview**. [Publish](/docs/publish/web) the course and open it to see them work.
:::

## Check that the website allows it

Many websites refuse to be shown inside another page. Banks, social networks, search engines and most pages with a login do so to protect people. The window then stays empty, or shows a message from the browser. Nothing in CourseCraft can change that.

Before you build a slide around a website:

1. Put the web object on a test slide.
2. Publish the course and put it where your learners will find it.
3. Open it on a computer like theirs, at work and not only at home.

If it stays empty, use a button that opens the website in a new window. See [Triggers](/docs/interact/triggers).

Remember also that:

- Learners need the internet, even if the rest of the course works without it.
- The page can change or disappear, and nobody will tell you.
- The website may collect data about your learners. Ask whoever looks after privacy in your organisation.
- If the course is opened from a folder on the computer, YouTube and Vimeo videos don’t play inside it. Learners see a card with a link to watch them on the website.

For a video you own, [Add video](/docs/media/video) is safer than a website.

## Show a PDF or your own web files

These are copied into the course, so they always work.

| Button | What to choose |
|---|---|
| **Choose PDF file…** | A document, such as the evacuation plan |
| **Choose HTML file…** | One web page saved on your computer |
| **Choose folder…** | A small website or game with several files. If there is no page called `index.html`, CourseCraft asks which one to open first |

Learners also have a link to open the PDF by itself, which is easier on a phone. If you only want to give a document to download, [Resources](/docs/player/resources) is a better place.

::: details The Trust this content choice
For your own web files, **Properties** has **Trust this content**. Without the tick, the files run closed in a box, which is safer. Some can’t save progress or don’t start that way. With the tick they can, but they can also read and change the learner’s result. Add it only for files made by you or by someone you trust.
:::

## Add a Lottie animation

A **Lottie animation** is a drawing in motion saved in a small file, such as a tick that draws itself or a circle that shows how to breathe. It stays sharp at any size. The file ends in `.json` or `.lottie`, and many websites offer them.

1. Choose **Insert > Web & Animation > Animation**.
2. Choose the file.
3. Drag a corner to change its size.

![A slide with an animated circle selected. In Properties there are the name of the file, Loop, Autoplay and Speed](images/web-lottie.webp)

| Choice | What it does |
|---|---|
| **Loop** | Plays it again and again. Remove the tick to play it once |
| **Autoplay** | Starts it when the slide opens. Without the tick, a [trigger](/docs/interact/triggers) starts it |
| **Speed** | Makes it slower or faster |

Unlike a web object, it also moves in the editor and in **Preview**. One that never stops can distract people who are reading, so use **Loop** with care.
