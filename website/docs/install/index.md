---
title: Before you install CourseCraft
description: The systems CourseCraft runs on, which file to download for macOS, Windows or Linux, and how to check that the download is genuine.
---

# Before you install

CourseCraft is one free download. It needs no account, no licence key and no other software.

## What your computer needs

| System | Version | Processor |
|---|---|---|
| macOS | 11 Big Sur or later | Apple silicon or Intel |
| Windows | 10 or later | x64 or Arm |
| Linux | A distribution with glibc 2.39 or later, such as Ubuntu 24.04, Fedora 40 or Debian 13 | x86-64 |

The app takes about 220 MB on disk.

## Choose your file

Every file is on the [download page](/download), which also points out the ones for your system.

| You have | Download | Then follow |
|---|---|---|
| A Mac with an Apple chip (M1 or later) | `macos-arm64.dmg` | [macOS](/docs/install/macos) |
| A Mac with an Intel processor | `macos-x86_64.dmg` | [macOS](/docs/install/macos) |
| A Windows PC | `windows-x64-setup.exe` | [Windows](/docs/install/windows) |
| A Windows PC with an Arm processor | `windows-arm64-setup.exe` | [Windows](/docs/install/windows) |
| A Windows PC where you can’t install apps | `portable.zip` for your processor | [Windows, portable copy](/docs/install/windows#use-the-portable-copy) |
| A Linux PC | `.AppImage` or `.tar.gz` | [Linux](/docs/install/linux) |

::: details How do I know which processor I have?
- **Mac:** open the Apple menu and choose **About This Mac**. It shows either a chip, such as Apple M2, or an Intel processor.
- **Windows:** open **Settings > System > About** and read **System type**.
- **Linux:** run `uname -m`. CourseCraft needs `x86_64`.
:::

## Why your computer warns you

The first time you open CourseCraft, macOS or Windows says it doesn’t know who made it. Avoiding that warning takes paid certificates from Apple and Microsoft, which the project doesn’t have. The guide for each system shows how to go on.

Because of this, download CourseCraft only from this site or from its [releases on GitHub](https://github.com/ad1-kamath/coursecraft/releases).

## Check the download

This step is optional. Each release has a `SHA256SUMS.txt` file that lists a fingerprint for every download. If yours matches, the file arrived complete and is the one that was published. You find it on the [download page](/download), under **SHA-256 checksums**.

On macOS, run this in Terminal and compare the result with the line for your file:

```sh
shasum -a 256 ~/Downloads/coursecraft-*.dmg
```

On Windows, run this in PowerShell:

```powershell
Get-FileHash $HOME\Downloads\coursecraft-*
```

On Linux, put `SHA256SUMS.txt` in the same folder as the download. This compares them for you:

```sh
cd ~/Downloads
sha256sum --check --ignore-missing SHA256SUMS.txt
```
