---
title: Install CourseCraft on macOS
description: Install CourseCraft on a Mac with Apple silicon or Intel, allow it in Privacy & Security the first time, find its settings and remove it.
---

# Install CourseCraft on macOS

You need macOS 11 Big Sur or later. The first time, macOS asks you to allow the app: it takes a minute, and only once.

<DownloadFiles system="macos" />

## Install the app

1. Open the `.dmg` file you downloaded.
2. Drag **CourseCraft** onto **Applications**.
3. Eject the CourseCraft disk in the Finder. You can delete the `.dmg` file.

Keep the app in Applications. From other places, such as the disk image itself, it may not be able to update itself.

## Open it the first time

CourseCraft isn’t notarized by Apple, so macOS stops it once.

1. Open CourseCraft from Applications. macOS says it can’t check the app: click **Done**.
2. Open **System Settings > Privacy & Security**.
3. Scroll down to the message about CourseCraft and click **Open Anyway**, then confirm.

From now on it opens like any other app.

::: details macOS says the app “is damaged and can’t be opened”
macOS marks files that come from the internet, and that mark can lead to this message. If you downloaded CourseCraft from this site or from GitHub, remove the mark in Terminal and open the app again:

```sh
xattr -cr /Applications/CourseCraft.app
```
:::

## Open your projects

Open a `.ccraft` project from inside the app, with **File > Open**. Double-clicking a project in the Finder doesn’t start CourseCraft yet.

macOS asks for permission the first time you record narration or webcam video.

## Where CourseCraft keeps its files

Your projects stay where you save them. Preferences, earlier versions of your projects and recovery copies of courses you haven’t saved yet are in:

```text
~/Library/Application Support/CourseCraft
```

To open that folder, choose **Go > Go to Folder** in the Finder and paste the path.

## Remove CourseCraft

1. Quit CourseCraft and drag it from Applications to the Trash.
2. To remove its settings too, delete the folder above. This also deletes the earlier versions it kept of your projects, and can’t be undone once the Trash is empty.

Your `.ccraft` projects are not touched.
