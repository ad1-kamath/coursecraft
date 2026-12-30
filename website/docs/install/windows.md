---
title: Install CourseCraft on Windows
description: Install CourseCraft on Windows 10 or 11 without administrator rights, or use the portable copy from a USB stick. For x64 and Arm.
---

# Install CourseCraft on Windows

You need Windows 10 or later. The installer works without administrator rights. If you can’t install apps, use the portable copy.

<DownloadFiles system="windows" />

## Install the app

1. Open the `-setup.exe` file you downloaded.
2. If SmartScreen warns about an unknown publisher, choose **More info**, then **Run anyway**. CourseCraft isn’t signed with a paid certificate, so Windows doesn’t know it.
3. Follow the installer. It can add a desktop shortcut if you ask for one.

If CourseCraft is running, the installer closes it. An open editor is asked first, so you can save your work.

CourseCraft is now in the Start menu, for your account only. Double-clicking a `.ccraft` project or a `.cctheme` theme pack opens it.

::: details Which file for a PC with an Arm processor?
Take the Arm files: they are made for it. The x64 ones also run on Windows 11 for Arm, through emulation, but more slowly.
:::

## Use the portable copy

The portable copy is a folder that runs from anywhere, even a USB stick, and installs nothing.

1. Right-click the `-portable.zip` file and choose **Extract All**. Don’t run the app from inside the zip.
2. Open the folder and run `coursecraft.exe`.

It keeps its settings in a `CourseCraftData` folder beside the program, so you can move everything together. The `portable.txt` file is what makes it portable: if you delete that file, CourseCraft uses the normal settings folder instead.

If the folder can’t be written to, for example on a read-only drive, CourseCraft tells you and uses the normal settings folder.

## Where CourseCraft keeps its files

Your projects stay where you save them. The rest is here:

| What | Installed | Portable |
|---|---|---|
| The app | `%LOCALAPPDATA%\Programs\CourseCraft` | The folder you extracted |
| Preferences, earlier versions of your projects, recovery copies | `%APPDATA%\CourseCraft` | `CourseCraftData`, beside the app |

To open one of these folders, paste its path into the address bar of File Explorer.

## Remove CourseCraft

- **Installed:** open **Settings > Apps**, find CourseCraft and choose **Uninstall**. Your settings stay, in case you install it again. To remove them too, delete `%APPDATA%\CourseCraft`.
- **Portable:** delete the folder.

::: warning
The settings folder also holds the earlier versions CourseCraft kept of your projects. Deleting it deletes them. Your `.ccraft` projects are not touched, unless you saved them in the portable folder.
:::
