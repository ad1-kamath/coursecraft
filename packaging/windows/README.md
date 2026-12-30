# Windows packaging

Installer script for the Windows release (Inno Setup), used by `.github/workflows/release.yml`. The same script builds the x64 installer and, with `/DInstallArch=arm64 /DSourceExe=<path to the Arm exe>`, the native Arm installer.
Portable zip: built by the "Package for Windows (portable)" step in `.github/workflows/release.yml` (`coursecraft.exe`, licences and [`portable.txt`](portable.txt)). `portable.txt` beside the exe turns on portable mode: settings and autosaves go to `CourseCraftData` beside it (`apps/coursecraft/src/prefs.rs`), and the update check offers the portable zip.

## Closing CourseCraft before installing

Windows cannot replace a program that runs, so the installer and the uninstaller first close every copy started from the folder they work on (`[Code]` in `coursecraft.iss`):

1. `coursecraft.exe mcp` and `coursecraft.exe cli`, which AI assistants start, have no window and nothing to save. They are ended without a question. The assistant starts the server again when it needs it.
2. A copy with a window is asked to close, after a message to the person, so that it can still ask about unsaved work. If it is still open after a second message, it is ended.
3. A copy started as administrator can be ended only by an administrator: Windows asks for permission.
4. If nothing ends it, the file in use is renamed to `coursecraft.exe.old…` and the new one takes its place. The next setup deletes it.

Copies in other folders, such as the portable one, are left alone. The editor itself ends at most a few seconds after its window closes (`end_process_after` in `apps/coursecraft/src/desktop_app.rs`).
