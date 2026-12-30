---
title: Turn text into a spoken narration
description: Let a computer voice read your notes aloud. Compare the four kinds of voice, what each one downloads or sends, and update the sound when a text changes.
---

# Narration from text

CourseCraft can read a text aloud and put the voice on the slide. Use it when you have no quiet room, when the text changes often, or to hear a draft before you [record your own voice](/docs/media/record).

## Make the voice for a slide

1. Click **Notes** under the slide and write what the voice should say.
2. Click **Narrate…**. The **Narration from text** window opens with your notes in it.
3. Choose a **Voice source**. The next section compares them.
4. Choose a **Voice**.
5. Click **Generate** and wait.
6. Click **Play** to listen. Correct the text and click **Regenerate** if you need to.
7. Click **Add to slide**.

![The Notes tab under the slide, with a sentence to read aloud and the Narrate button at the right](images/narration-notes.webp)

The slide becomes as long as the voice. If you prefer to type the words in the window, open it with **Insert > Audio > Text-to-Speech…**.

## Choose the kind of voice

| Voice source | What you need | Where your text goes | Good for |
|---|---|---|---|
| **Kokoro (offline)** | One download of about 330 MB. Free, no account | It stays on your computer | Courses in English |
| **This computer** | Nothing, on most computers | It stays on your computer | Drafts |
| **ElevenLabs** | An account with that service, and its key | To the service, which counts it against your credits | Many languages and very natural voices |
| **AI provider** | A service connected to CourseCraft. See [Set up AI](/docs/ai/setup) | To that service | People who already use one |

Under the choices, the line **Commercial use** says whether you may use that voice in a course you sell. Read it before you publish.

A key is a long code that proves an account is yours. The service gives it to you on its website.

### The free offline voice

![The Narration from text window with Kokoro chosen. It explains the free voice and has a button to download it, about 330 MB](images/narration-kokoro.webp)

Click **Download Kokoro voice (about 330 MB)** once. If the download stops, the button carries on from where it was. After that you need no internet.

It has six voices that speak English, four American and two British. **Speed** makes them slower or faster. Making the sound takes longer than listening to it, so give it a moment.

**Remove voice files** frees the space. The narrations you have made stay in your courses.

### The voices of your computer

These come with your system, in the languages installed there. They are quick, and often sound like a machine. On Linux, CourseCraft may ask you to install **espeak-ng**, a free program that speaks.

## Help the voice read well

- Write short sentences. A full stop makes a pause.
- Write numbers and abbreviations as you say them, such as “twenty minutes” and “for example”.
- If a name is wrong, spell it the way it sounds. The slide keeps the right spelling, because the voice reads only the notes.
- Don’t use references such as `%name%`, which a slide replaces with the learner’s name. The voice reads the signs aloud.
- One narration holds up to 4,000 characters, about four minutes. **ElevenLabs** takes more, and the window shows the limit.

## When a text changes

If you change the notes, the voice still says the old words. **Properties** then shows **Out of date: the notes of the slide changed.** when you select the sound.

- For one slide, click **Make again…** beside **Narration** in **Properties**.
- For the whole course, choose **AI > Insert Audio > Make Narration Again…**. CourseCraft lists the slides whose notes have changed and makes them all again with the same voice.

::: warning What a new voice loses
The new sound plays whole. The pieces you had cut, and the changes made in the **Audio Editor**, are gone. Captions stay as they were, so check that they still match.
:::

## Tell people the voice is made by a computer

It is honest, and some services ask for it. A line on the last slide is enough.

**Next:** [Captions](/docs/media/captions). With the **Kokoro (offline)** voice, the time of each word is already known, so captions take a minute.
