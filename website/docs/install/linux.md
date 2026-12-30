---
title: Install CourseCraft on Linux
description: Run CourseCraft on Linux as an AppImage, or install the .tar.gz with a menu entry and .ccraft file association. For x86-64.
---

# Install CourseCraft on Linux

You need a 64-bit Intel or AMD processor and a distribution with glibc 2.39 or later, such as Ubuntu 24.04, Fedora 40 or Debian 13. The AppImage is the quick way. The archive also gives you a menu entry.

<DownloadFiles system="linux" />

::: tip
Linux builds are tested less than the others. If something doesn’t work on yours, [tell us](https://github.com/ad1-kamath/coursecraft/issues) and name your distribution.
:::

## Use the AppImage

An AppImage is the whole app in one file. Make it executable, then run it:

```sh
cd ~/Downloads
chmod +x coursecraft-*-linux-x86_64.AppImage
./coursecraft-*-linux-x86_64.AppImage
```

Move the file wherever you like. Choose a folder you can write to, so CourseCraft can update itself.

## Install the archive

These commands install CourseCraft for your account, without `sudo`. They unpack the app into `~/.local/opt/coursecraft`:

```sh
cd ~/Downloads
mkdir -p ~/.local/opt/coursecraft ~/.local/bin ~/.local/share
tar -xzf coursecraft-*-linux-x86_64.tar.gz -C ~/.local/opt/coursecraft --strip-components=1
ln -sf ~/.local/opt/coursecraft/bin/coursecraft ~/.local/bin/coursecraft
```

Then add the menu entry, the icon and the link between `.ccraft` projects and CourseCraft:

```sh
cp -r ~/.local/opt/coursecraft/share/{applications,icons,mime} ~/.local/share/
update-mime-database ~/.local/share/mime
update-desktop-database ~/.local/share/applications
```

CourseCraft is now in your applications menu. If it doesn’t start from there, `~/.local/bin` is probably not in your `PATH`: log out and in again, because many distributions add it only when the folder exists.

To try the app without installing it, unpack the archive and run `bin/coursecraft`.

## What it uses

Most desktops already have all of this:

- ALSA for sound, `libasound.so.2`. Without it CourseCraft doesn’t start. The package is `libasound2t64` on Ubuntu 24.04 and Debian 13, and `alsa-lib` on Fedora.
- A graphics driver with Vulkan or OpenGL.
- A desktop portal, `xdg-desktop-portal`, for the windows that open and save files. If there is none, CourseCraft uses `zenity`.

## Where CourseCraft keeps its files

Your projects stay where you save them. Preferences, earlier versions of your projects and recovery copies are in `~/.config/coursecraft`, or in `$XDG_CONFIG_HOME/coursecraft` if you set that variable.

## Remove CourseCraft

If you use the AppImage, delete the file. If you installed the archive with the commands above:

```sh
rm -r ~/.local/opt/coursecraft
rm ~/.local/bin/coursecraft
rm ~/.local/share/applications/coursecraft.desktop
rm ~/.local/share/mime/packages/coursecraft.xml
rm ~/.local/share/icons/hicolor/1024x1024/apps/coursecraft.png
update-mime-database ~/.local/share/mime
update-desktop-database ~/.local/share/applications
```

To remove the settings too, delete `~/.config/coursecraft`. This also deletes the earlier versions CourseCraft kept of your projects. Your `.ccraft` projects are not touched.
