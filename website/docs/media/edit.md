---
title: Cut a sound or a video and remove mistakes
description: Remove a cough, a pause or a wrong sentence from a sound or a video, trim the ends, change the volume, add silence and crop the picture in CourseCraft.
---

# Cut sound and video

Almost every recording has a silence at the start, a cough, or a sentence said twice. You can remove them in CourseCraft, without another program.

There are two places to do it.

| Where | What it can do | Can you change your mind? |
|---|---|---|
| The **timeline** | Remove a piece, shorten the start and the end | Always, even next month |
| The **Audio editor** and **Video editor** | Those, and also volume, fades, silence and cropping | Only until you save |

Start with the timeline. It is enough most of the time.

## Remove a piece on the timeline

The timeline is the strip under the slide. [This page](/docs/motion/timeline) explains it.

1. Click the bar of the sound or video.
2. Click the ruler where the mistake starts. The green line goes there.
3. Click **Split at playhead**.
4. Click the ruler where the mistake ends, and click **Split at playhead** again.
5. Click the piece between the two marks.
6. Click **Remove**.

![A sound is split at two places, the piece between them is selected, and Remove takes it away. The rest closes up](images/edit-remove.mp4)

The two sides join, and a thin line shows where. Nothing else on the slide moves.

A faster way is to hold <kbd>Alt</kbd> (<kbd>⌥</kbd> on a Mac), drag over the mistake on the bar and click **Remove**.

### Put a piece back

Click the thin line, then right-click the bar and choose **Restore**. **Properties** also lists every removed piece, with **Restore** beside each and **Restore all**.

### Shorten the start or the end

Select the clip. There is a small white handle near each end of its bar. Drag it inwards. To type the times, use **Trim start** and **Trim end** in **Properties**. **Reset trim** brings everything back.

::: tip The original is kept
The whole file stays in the course, so you can undo a cut at any time. When you publish, learners receive only the parts you kept. Publishing takes a little longer the first time, because the video has to be made again.
:::

## Use the Audio editor

1. Select the sound.
2. Choose **Audio Tools > Options > Audio Editor**.
3. Drag over the waves to select a part. Tall waves are the voice, a flat line is silence.
4. Click what you want to do.
5. Click **Save**.

![The Audio editor with a part of the waves selected, and the buttons to delete it, insert silence, fade and change the volume](images/edit-audio.webp)

| Choice | What it does |
|---|---|
| **Play selection** | Lets you hear only the selected part |
| **Delete selection** | Removes it |
| **Keep only selection** | Removes everything else |
| **Insert silence** | Adds a pause at the green line, as long as the seconds beside it |
| **Fade in**, **Fade out** | Makes the sound grow from silence or fall to it |
| **Volume** and **Apply** | Makes a quiet voice louder, or a loud one softer |

With nothing selected, **Volume** changes the whole sound, and the fades change its first or last second. **Zoom in** helps you cut between two words.

There is no tool to remove the noise behind a voice. Record in a quiet room, or clean the file in another program first.

## Use the Video editor

1. Select the video.
2. Choose **Video Tools > Options > Video Editor**.
3. Drag along the strip of small pictures to select a part.
4. Click what you want to do, then **Save**.

![The Video editor with a woman stretching. Part of the strip of small pictures is selected, with Trim to selection, Delete selection and Crop below](images/edit-video.webp)

- **Trim to selection** keeps only that part. **Delete selection** removes it.
- **Crop** cuts away the edges of the picture. Choose **Free** or a shape such as **16:9** or **1:1**, then drag on the picture. **Reset crop** brings the edges back.
- If the video has sound, **Volume**, **Fade in** and **Fade out** are there too.

The Video editor works in the app installed on your computer, not in the browser version.

::: warning Saving makes a new file
In both editors, **Undo** works until you save. **Save** then puts a new file on the slide. The cuts made earlier on the timeline become part of it, so you can’t restore those pieces any more. If you change your mind straight away, press <kbd>Ctrl</kbd>+<kbd>Z</kbd> (<kbd>⌘</kbd>+<kbd>Z</kbd> on a Mac) on the slide.
:::

## After a cut

[Captions](/docs/media/captions) follow the cuts by themselves. Objects that appeared in time with the voice don’t, so play the slide and check them. See [Match movement to a voice](/docs/motion/sync).

**Related:** [Add sound](/docs/media/audio), [Add video](/docs/media/video)
