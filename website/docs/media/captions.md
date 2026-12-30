---
title: Add captions to a sound or a video
description: Write captions in CourseCraft, open a caption file, or let your computer make them from the voice. Then check the times, the look and other languages.
---

# Captions

**Captions** are the words of a voice, shown at the bottom of the slide as it speaks. Deaf learners need them. So do people in a noisy workshop, on a train without headphones, or still learning the language. In many places the law asks for them.

Captions belong to a sound or a video. Add them to each one where someone speaks.

## Write them yourself

For a voice of a minute this is quick, and you need nothing else.

1. Select the sound or the video.
2. In the tab that appears at the top, choose **Options > Add Captions**.
3. Click **Play** and listen. The time beside it shows where you are.
4. Click **Add cue**. A **cue** is one caption, with the moment it appears and the moment it goes away.
5. Type the words, and correct **Start** and **End**.
6. Go on to the end, then click **Save**.

![The Closed captions window with four captions. Each has a start, an end and a text, and a line at the bottom shows how it reads](images/captions-window.webp)

Good captions are short. One sentence, or half of a long one, stays on the screen for two to six seconds. Write sounds that matter in brackets, such as `[alarm rings]`.

## Open a caption file

If someone has already made the captions, you have a file that ends in `.vtt` or `.srt`.

1. Select the sound or the video.
2. Choose **Options > Import Captions**.
3. Choose the file.

## Let your computer make them

CourseCraft can listen to the voice and write down every word with its time. That text is a **transcript**, and captions come from it. The work is done on your computer, so the voice is not sent anywhere.

The first time you need to download a model, the part that understands speech.

1. Choose **AI > Speech Models…**. **Preferences** opens at **Transcription**.
2. Click **Download** under one of them, and wait.

![The Transcription page of Preferences, with the first two speech models, their size and a Download button for each](images/captions-models.webp)

**Whisper Base (English)** is a good start: 293 MB, and another 378 MB for the word-timing helper it needs, which comes with it. **Cohere Transcribe 2 Nano** is fast and finds the time of the words very well. The larger ones make fewer mistakes, and need more space and a stronger computer.

Then, for each voice:

1. Select the sound or the video.
2. In **Properties**, beside **Transcript**, click **Transcribe…**.
3. Choose the **Model** and click **Transcribe**.
4. When it has finished, choose **Options > Add Captions** and click **Fill from transcript**.
5. Read every line and correct names and numbers. Then click **Save**.

If the voice reads a text you have, choose **Align to slide notes** or **Align to slide text** under **Script alignment**. CourseCraft then uses your words, and only looks for their times.

This works in the app installed on your computer. **Whisper Large v3 Turbo** and the two **Cohere** models listen in the main language of the course, so [set it](/docs/languages/translate#change-the-main-language) first. The other models understand English only. The line under the model says which kind you have.

::: details Use an online service instead
If you have [connected an AI service](/docs/ai/setup) that understands speech, **Generate…** beside **Captions** in **Properties** makes the captions there, in the languages the service knows. The file is sent to that service, up to 25 MB. Nothing changes until you click **Use these captions**.
:::

## See them as a learner does

Choose [Preview](/docs/check/preview) and click the captions button in the bar at the bottom, or press <kbd>C</kbd>. Learners do the same. The button is there only on slides that have captions.

![A slide in the preview with a caption at the bottom. The Aa menu is open, with four sizes and three backgrounds](images/captions-learner.webp)

With the **Aa** button, each learner can choose the size of the captions, from **Small** to **Extra large**, and what is behind them.

To choose how captions look for everyone, choose **Home > Player** and open **Captions**. There you set the font, the size, the colours, and whether they are at the bottom or at the top. See [Layout and colours](/docs/player/look).

## Add another language

A sound can have captions in more than one language.

1. Select the sound or the video.
2. In **Properties**, click **More…** and look for **Captions in another language**.
3. Pick a language from **Common languages**, or type its code, such as `fr`.
4. Click **Choose…** to open a caption file, or **Edit…** to write them.

Learners choose the language in the **Aa** menu. To translate the whole course, see [A course in several languages](/docs/languages/translate).

## Save or remove captions

In the same **Options** tab:

- **Export Captions** saves them as a file, in **WebVTT** or **SRT**. Both work with most video programs and websites.
- **Delete Captions** removes them from this sound or video.

**Related:** [Make a course everyone can use](/docs/accessibility/check) shows how to find sounds and videos without captions.
