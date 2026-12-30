---
title: Publish an eLearning course on a website
description: Put a CourseCraft course on any website, inside a page of yours or ready to use without a connection, and know what is not recorded there.
---

# Publish for the web

A course for the web is a small website. Anyone with the address can take it, on a computer, a tablet or a phone, without an account. Use it for customers, visitors or partners, or when you have no LMS, the platform that records who took a course.

## Put the course online

1. Choose **Publish** at the top right, then **Web**.
2. Choose **Publish**, and say where to save the zip file, a folder packed in one file.
3. Choose **Open in browser** to see what visitors will see.
4. Unzip the file. You get a folder with a file **index.html** and several others.
5. Upload the whole folder to your website, for example into a new folder named `fire-safety`.
6. Open its address in a browser, such as `https://www.example.com/fire-safety/`, and take the course once.

![The Publish window on the page Web, with Works offline ticked](images/web-window.webp)

If someone else looks after your website, send them the zip file and ask them to put its content online. It needs nothing special: no database and no program on the server.

::: warning index.html doesn’t open with a double-click
Browsers don’t let a course start from a folder on your computer. It must come from a website. To try it before, use **Open in browser**. To give it to someone without a website, use the [review copy](/docs/check/review), which does open with a double-click.
:::

## Show it inside a page of yours

You can show the course in the middle of a page, between your own texts.

1. Put the course online as above.
2. In the program you use for your website, add a block for HTML, the code web pages are made of.
3. Paste this, with the address of your course and a title:

```html
<iframe src="https://www.example.com/fire-safety/"
  title="Fire safety course"
  style="width: 100%; aspect-ratio: 16 / 10; border: 0"
  allow="fullscreen; autoplay"></iframe>
```

A frame that is too small makes the texts hard to read, above all on a phone. Put a link to the full page below it as well.

## Let people use it without a connection

Tick **Works offline** before you publish. The first time someone opens the course, their browser downloads all of it, media included, and keeps it. After that visit it opens without a connection too. It’s useful for a technician in a cellar or a driver on the road.

- The address must start with `https`. Most websites do.
- People must open the course once with a connection, and wait until it has been downloaded.
- They open it later from the same address, in the same browser. A bookmark helps.

For a course with long videos it’s a large download. Tell people to do it on Wi-Fi.

## What is recorded, and what isn’t

| | On the web |
|---|---|
| Who took the course | No |
| Whether they finished, and the score | No. Learners see their score, you don’t |
| Where they stopped | Yes, in their own browser. On another computer they start again |

If you need names and scores, publish for an [LMS](/docs/publish/lms).

There is one way in between. An organisation with a **Learning Record Store**, or LRS, a database for the results of training, can receive them from a course on the web as well:

1. Tick **Also send xAPI statements to an LRS**.
2. Fill in **Endpoint URL**, **Key**, **Secret** and **Activity ID base**. The person who runs the LRS gives them to you.

The key and the secret can be read by anyone who opens the course, so ask for a key that can only write.

## Change the course later

Publish again, and replace the files in the same folder. The address stays the same. Delete the old files first, so that none is left behind.

People who had started go on from where they were, as long as the slides still exist. If your change is large, publish into a new folder instead.

## Related

- [Quality and file size](/docs/publish/quality), for a course that opens faster.
- [Layout and colours](/docs/player/look), to give the player the colours of your site.
