---
title: Make text and pictures appear in time with a voice
description: Match the lines of a list and the pictures on a slide to what the narrator says, by pressing a key as you listen or by letting CourseCraft find the words.
---

# Match movement to a voice

When a voice says “first, check the brakes”, the words should appear at that moment. Not before, or people read ahead and stop listening. This page shows three ways to do it.

You need a slide with a sound on it. See [Add sound](/docs/media/audio), [Record your voice](/docs/media/record) or [Narration from text](/docs/media/narration).

| Way | Best when |
|---|---|
| Press <kbd>C</kbd> as you listen | You have a few things to place. It needs nothing else |
| Use the words of the voice | You want the exact word |
| Let CourseCraft match the text | The slide shows almost what the voice says |

## Press a key as you listen

This example is a list that should appear line by line.

1. Select the list and give it an entrance, such as **Fade in**. Then choose **Effect Options > By paragraph**. See [Animate objects](/docs/motion/animations).
2. Click **Play** in the timeline.
3. Press <kbd>C</kbd> each time the voice comes to a new line. A numbered flag, called a **cue point**, appears on the ruler.
4. Click **Stop**.
5. Right-click the bar of the list and choose **Align bullets to cues**. The first line starts at the first flag, the second at the second, and so on.
6. Click **Play** to check.

![While the voice plays, three flags appear on the ruler. Align bullets to cues moves the three lines to them, and the slide plays again](images/sync-cues.mp4)

Most people press a little late. Drag the flags slightly to the left, then choose **Align bullets to cues** again.

For a picture or a shape, right-click its bar and choose **Align to Cue Point**, then the number of the flag.

## Move one line by hand

Click the small arrow beside the name of the list. Each line has its own bar. Drag it, or right-click it to start it at the playhead or at a flag.

![The timeline with a list opened. Its three lines have their own bars, which start under flags 1, 2 and 3](images/sync-bullets.webp)

**Reset to even spacing** puts the same time between all the lines.

## Use the words of the voice

CourseCraft can write down what the voice says, with the time of each word. This is a **transcript**. It is made on your computer, after a download. Some models follow the language of the course, the others know English only. [Captions](/docs/media/captions) explains how to make one.

A narration made with the **Kokoro (offline)** voice has its transcript already.

With a transcript, a row with the words appears under the sound. [Zoom in](/docs/motion/timeline) to see them one by one.

- Click a word to put the playhead there.
- Select an object, then right-click a word to make the object start or end there.
- Right-click a word and choose **Add cue here** to put a flag on it.

If the selected object is a list that appears by paragraph, the menu also has **Start this bullet here**.

## Let CourseCraft match the text

This works when the slide and the voice use the same words, or nearly. It needs a transcript.

1. Right-click the bar of the sound, or of the text.
2. Choose **Sync to narration…**.
3. Check the list. Under each text you see the words that were found and the second when they start.
4. Remove the tick from what should not move, or type another time in **Start**.
5. Click **Apply**.

![The Sync to narration window. Each of three lines has a tick, the words found in the voice and the time when they start](images/sync-window.webp)

| Message | What it means |
|---|---|
| **Not matched** | The voice doesn’t say those words. Type a time and add the tick, or place that text by hand |
| **Check word timing** | The words were found, but the time may be a little off. Listen to it |
| **Locked** | The object is locked. Unlock it in the timeline first |

If the slide has more than one sound, choose which one in **Clip**.

Lines must follow each other in time. If you type an earlier time for a later line, CourseCraft tells you and changes nothing.

::: warning If you change the voice later
The times stay where you put them. When you record the voice again or cut a piece of it, play the slide and match it again.
:::

**Related:** [The timeline](/docs/motion/timeline), [Cut sound and video](/docs/media/edit)
