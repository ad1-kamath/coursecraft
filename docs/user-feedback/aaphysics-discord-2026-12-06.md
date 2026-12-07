# AAPhysics (Discord) feedback, tested 2026-12-06 on 0.8.8

Source: Discord screenshot plus the file `shm_clockwise_phasor.html` (a three.js SHM / phasor animation).

## 1. "I could not insert the HTML file" (confirmed, real gap)

**Why it fails.** Insert › Web Object only takes an `https://` address or a **folder**. There is no
way to pick a single `.html` file, and the folder must contain a file named exactly `index.html`
at its top level (`apps/coursecraft/src/files.rs`, `import_web_folder`). The file is
`shm_clockwise_phasor.html`, so even inside a folder AAPhysics got
"The folder needs an index.html file at its top level." Picking a big folder such as
Downloads, the 500-file / 100 MB caps would refuse it too.

**Once it is in, it works.** I built a course with the file renamed to `index.html` in a folder,
published it as Web, and checked it:

| Mode | Result |
|---|---|
| Page on its own | Animation runs |
| Web object, Trusted on | Animation runs |
| Web object, default (locked down) | Animation runs (headless Chrome needed process isolation off to draw WebGL in the isolated frame; a known headless quirk, the page itself needs nothing the sandbox blocks) |

Things to tell AAPhysics:
- The editor canvas and Preview show a placeholder card ("Plays in the published course"). The
  real page only appears in the **published** course. That can look broken.
- The page loads three.js, Tailwind and fonts from the internet (unpkg, cdn.tailwindcss.com,
  Google Fonts). With no internet (or an LMS that blocks those sites) it shows an empty dark box.

**Workaround today:** put the file alone in a new folder, rename it `index.html`, then
Insert › Web Object › Choose folder…, and publish to see it.

**Suggested fixes (small):**
1. Let the folder picker accept a folder whose only HTML file has any name (use it as `entry`),
   or ask which HTML file to open when there are several.
2. Add "Choose HTML file…" that copies the file's folder (or just the file) and sets `entry`.
3. Say on the placeholder card / in the dialog that the page plays only in the published course.

## 2. Pausing a video at a set time, click to continue (feature exists; hard to find)

What AAPhysics wants already exists: select the video, move the playhead to the time, and in the
inspector's **Cues** section click **Add cue at playhead**, then tick **Pause**. Tested in the
published web player: the video stopped at exactly 1.50 s, one click resumed it, the next click
paused it. No trigger is needed.

What went wrong: AAPhysics added a **Pause media** trigger on "user clicks the video". An author
click trigger on a video replaces the built-in click-to-toggle (by design, triggers.md "Clicking a
video"), so:
- the first click pauses (works in the web player: paused at 3.00 s),
- every later click pauses again, so the video can never be resumed by clicking.

**Suggested fixes:**
1. New cues default to `pause: false`; for the common case "Add pause point" with Pause ticked
   would be clearer, or a separate button.
2. Add a "Play / pause media" (toggle) trigger action, or warn in the trigger editor that a click
   trigger on a video turns off its built-in click-to-pause.

**Not reproduced:** "my voice was gone and the video kept playing". In the web player the picture
and sound both paused. The desktop code pauses the sound, the clock and the decoder together. Need
to ask: was this in Preview or the desktop player, and is the voice inside the video or a separate
audio object?

## 3. "It just won't go full screen"

- Preview has a full-screen button (and F11 / Ctrl+Cmd+F), but it only fills the **editor window**,
  not the screen. If the CourseCraft window is not maximised it does not look like full screen.
  On a Mac, F11 is taken by the system (Show Desktop) unless the fn key is held.
- The published web player's full-screen button uses the real browser full screen. It is hidden
  when the course runs inside an LMS iframe that does not allow full screen.
- Doc mismatch: `docs/spec/triggers.md` (Full screen) says "The editor preview never offers it",
  but Preview does offer it (`crates/ui-egui/src/preview.rs`).

**Suggested fix:** make Preview's full screen also put the editor window into real OS full screen
(`ViewportCommand::Fullscreen`), and fix the spec line.

## 4. "Will you add three.js support?"

Already possible through a Web object (see 1). A friendlier path would be fix 1 above.
