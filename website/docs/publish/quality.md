---
title: Make a course smaller, picture and video quality
description: Choose how much CourseCraft compresses pictures, sound and video when you publish, so your course opens fast and fits the limits of your LMS.
---

# Quality and file size

Photos from a phone and films from a camera are much larger than a course needs. A large course takes long to open, and some LMSs refuse it. When you publish, CourseCraft can make smaller copies of your pictures, sounds and videos. The originals in your course don’t change.

## Choose a preset

1. Choose **Publish** at the top right.
2. Choose the link beside **Quality**. It says **Original** until you change it. **Course Info** opens on the page **Output quality**.
3. Choose a **Preset**. **Standard** is right for most courses.
4. Look at **Package size**. The first number is about how large the published course is with the original files, the second with this preset.
5. Choose **Close**. You’re back in the Publish window.

![Output quality with the preset Standard. Package size says about 15.6 MB, then 8.9 MB](images/quality-window.webp)

| Preset | What it does | When to use it |
|---|---|---|
| **Original** | Leaves every file as it is | Your files are already small, or nothing may change |
| **High** | Slight compression, video up to 1080p | Large screens, and pictures full of details, such as technical drawings |
| **Standard** | Good quality, video up to 720p | Almost always |
| **Light** | Strong compression, video up to 540p | Slow connections, phones, a strict limit in the LMS |
| **Custom** | Your own choices, below | One kind of file is the problem |

As an example, this is a course with five photos straight from a camera, about 2 MB each:

| Preset | Package size |
|---|---|
| **Original** | about 15.6 MB |
| **High** | about 10.0 MB |
| **Standard** | about 8.9 MB |
| **Light** | about 5.8 MB |

If your pictures are already prepared for the web, you gain little. CourseCraft never replaces a file with a larger one: when the new copy isn’t smaller, it keeps the original.

Between 5 and 6 MB of each are the player, the program that shows the slides. Every course for an LMS or the web contains it, and no preset makes it smaller.

## See if you like the result

Quality is a matter of eyes and ears. Publish, choose **Open in browser**, and look at the slide with the smallest text in a picture and at the fastest video. If they aren’t clear enough, go one preset up.

## Set each kind of file yourself

Change any of these settings and the preset becomes **Custom**.

### Pictures

| Setting | What it does |
|---|---|
| **Format** | **Original** keeps the kind of file. **JPEG** suits photos. **WebP** makes smaller files that every current browser shows. **PNG** keeps sharp edges and transparent parts, but is large for photos |
| **Quality** | How much detail stays. Below about 60% you begin to see stains around letters and edges |
| **Longest side** | The largest size a picture may have, compared with the slide. **2× slide** stays sharp on fine screens. **1× slide** is smaller, and less sharp there |

If learners can click a picture to enlarge it, use **2× slide** or more.

### Video

| Setting | What it does |
|---|---|
| **Codec** | The way the film is packed. **H.264 (MP4)** plays everywhere. **VP9 (WebM)** and **AV1 (MP4)** can make smaller files, but take longer to make, and old devices may not play them |
| **Quality** | **Low**, **Medium** or **High** |
| **Max resolution** | How many lines the picture has, from **360p** to **1080p**. A video that fills only a part of the slide looks good at 540p |

### Audio

| Setting | What it does |
|---|---|
| **Codec** | **AAC (M4A)** and **MP3** play everywhere. **Opus (Ogg)** is good at small sizes |
| **Bitrate** | How much data each second takes. 64 is enough for a voice, 128 or more is better for music |
| **Channels** | **Keep** leaves the sound as it is. **Mono when voice** uses a single channel for a voice, which halves the data and sounds the same. **Mono** does it for all |
| **Sample rate** | How fine the sound is. Leave it alone unless you know you need another |

**Original** in **Format** or **Codec** leaves that kind of file untouched.

## Keep one picture as it is

A map or a drawing may need more detail than the rest. You can set the compression of a single object in its [properties](/docs/objects/pictures), and the rest follows the preset.

The files you give to learners as [resources](/docs/player/resources) are never changed.

## If the course is still too large

- **Look for long videos.** One film often weighs more than all the rest. Cut what isn’t needed: see [Cut sound and video](/docs/media/edit). Or show a [video from a website](/docs/media/web), which adds nothing to the file.
- **Remove what you don’t use.** The [media library](/docs/media/library) shows the files of the course.
- **Divide it.** Two short courses are also better for learners. You can [publish one scene at a time](/docs/publish/choose).

The first time you publish after a change of quality takes longer, above all with videos.
