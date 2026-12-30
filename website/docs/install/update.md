---
title: Update CourseCraft
description: How CourseCraft checks for new versions, how to update it on macOS, Windows and Linux, and how to go back to an earlier version safely.
---

# Update CourseCraft

CourseCraft looks for a new version each time it starts, and asks before it changes anything. To check yourself, choose **Help > Check for Updates**.

## Install an update

What happens next depends on your copy:

| Your copy | What to do |
|---|---|
| macOS | Choose **Update and Restart**. |
| Linux, AppImage or archive | Choose **Update and Restart**. |
| Windows, installed | Download the new `-setup.exe` that CourseCraft offers and run it. It closes CourseCraft and replaces the old version. |
| Windows, portable | Download the new `-portable.zip` and unpack it over the old folder. `CourseCraftData`, with your settings, stays. |

Save your work first: the update restarts the app. Before **Update and Restart** replaces anything, CourseCraft checks the download against the fingerprints published with the release.

If CourseCraft can’t replace its own files, it gives you the download link instead. On a Mac, check that the app is in Applications. On Linux, check that you can write to its folder.

Your settings and projects stay as they are.

### What the Windows installer closes

Windows can’t replace a program that is running, so the installer closes it first:

- **An open editor** is asked to close after a message, so you can save your work. If it doesn’t respond, a second message says that it will be ended.
- **The part that works for an [AI assistant](/docs/ai/agents)** has no window and nothing to save. It’s ended without a question. If the assistant can’t reach CourseCraft afterwards, restart the assistant.
- **A copy started as administrator** needs your permission, or that of an administrator, in a Windows message.

A [portable copy](/docs/install/windows#use-the-portable-copy) in another folder is left alone. Close it yourself before you unpack a new version over it.

## Turn off the check

Open **File > Preferences > General** and clear **Check for updates automatically**. The check asks GitHub for the newest version and sends no personal data.

## Go back to an earlier version

The [download page](/download#versions) keeps every earlier version.

::: warning Copy your projects first
A project always opens in a newer version than the one that saved it. The other way round may not work, so make a copy before you go back.
:::

- **macOS and Linux:** replace the app with the earlier one, the same way you installed it.
- **Windows:** run the installer of the earlier version, or unpack its portable copy into a new folder.

You may also want to turn off the automatic check, or CourseCraft will offer you the newer version again.
