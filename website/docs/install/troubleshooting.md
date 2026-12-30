---
title: CourseCraft doesn’t start or its window flickers
description: Fixes for CourseCraft when macOS or Windows blocks it, it doesn’t open on Linux, the window flickers or stays blank, or it closed by itself.
---

# If it doesn’t start

Find what you see below. If nothing helps, [report it](#report-the-problem): it helps the next person too.

## macOS blocks the app

If macOS says it can’t check CourseCraft, allow it once in **System Settings > Privacy & Security**. If it says the app is damaged, there is one more step. Both are in [Open it the first time](/docs/install/macos#open-it-the-first-time).

## Windows shows a blue warning

It is SmartScreen, which doesn’t know the publisher. Choose **More info**, then **Run anyway**.

If your organisation blocks unknown apps, there may be no **Run anyway** button. Ask your IT team to allow CourseCraft.

## The installer says CourseCraft is running

Installers after version 0.23.0 close CourseCraft by themselves. If an older one stops because CourseCraft is running, and you see no window to close:

1. Close the AI assistant that is connected to CourseCraft, if you use one. It keeps a part of CourseCraft running, without a window.
2. Run the installer again.
3. If it still stops, press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> to open Task Manager. Under **Details**, select each `coursecraft.exe` and choose **End task**.

Save your open courses before the last step: ending the program closes them without asking.

## Nothing happens on Linux

Start CourseCraft from a terminal to read the reason.

| Message | What to do |
|---|---|
| `Permission denied` | Make the file executable with `chmod +x`. |
| `GLIBC_2.39' not found`, or a similar number | Your distribution is too old for CourseCraft. You need Ubuntu 24.04, Fedora 40, Debian 13 or later. |
| `libasound.so.2: cannot open shared object file` | Install ALSA: `libasound2t64` on Ubuntu 24.04 and Debian 13, `alsa-lib` on Fedora. |
| Anything about FUSE or `fusermount` | Run the AppImage with `--appimage-extract-and-run`, or use the `.tar.gz`. |

## The window flickers or stays blank

On Windows and Linux, CourseCraft can draw through more than one graphics system and picks one by itself. With some drivers, OpenGL works better.

If you can use the window, open **File > Preferences > Speed and graphics**, set **Graphics** to **OpenGL** and start CourseCraft again.

If you can’t, start it once with OpenGL. On Windows, in PowerShell:

```powershell
& "$env:LOCALAPPDATA\Programs\CourseCraft\coursecraft.exe" --renderer gl
```

On Linux, from the folder with the AppImage:

```sh
./coursecraft-*-linux-x86_64.AppImage --renderer gl
```

If you installed the archive, the command is `coursecraft --renderer gl`.

If that works, choose the same setting in Preferences to keep it. Updating your graphics driver often fixes the cause.

## CourseCraft closed by itself

Open it again. If it was working on a course, it offers the copy it saved automatically. It also offers to report what went wrong. Nothing is sent unless you choose to.

## Report the problem

[Open an issue on GitHub](https://github.com/ad1-kamath/coursecraft/issues), or choose **Help > Report a Problem** in the app. Say:

- what you did, what you expected and what happened
- your CourseCraft version and your system. **Help > Copy System Info** copies both, with your graphics card.
