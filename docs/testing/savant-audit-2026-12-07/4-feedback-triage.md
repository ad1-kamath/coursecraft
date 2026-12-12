# CourseCraft feedback triage (read-only audit)

## Scope and method

**Sources read**

- `ScormCraft-feedback/aaphysics-discord-2026-12-06.md` (Discord notes, tested on 0.8.8)
- `ScormCraft-feedback/aurelie-v02-issues.md` and `ScormCraft-feedback/V02/aurelie-v02-issues.md` (identical copies; counted once), tested on 0.2.4
- `ScormCraft-feedback/V03/Feedback_Noe.md`
- `docs/roadmap.md` (M0–M75, planned M40–M43, M56–M65, release status)
- `docs/ui/feature-parity.md` (154 ✅ / 35 🟡 / 42 ⛔ / 12 🚫, per the summary table)
- `github-issues.json` (13 issues: 12 closed, 1 open)

**Status vocabulary:** **Fixed** = a release note, roadmap tick or feature-parity ✅ says so. **Open** = no fix found. **Unsure** = closed or marked fixed without a confirmed reproduction. **Not planned** = explicitly excluded.

**Priority:** P1 = real author or learner blocked or crashing; P2 = significant friction or a missing expected feature; P3 = polish, niche, or documentation.

**Limits of the evidence**

- The GitHub export has no issue-author field for most issues, so reporter names appear only where the text itself names someone.
- The two Aurelie files are byte-identical duplicates.
- "Fixed" is not the same as verified. The Aurelie file says: *"Several of these were reported in round 1 and marked fixed, yet still fail for a real user."* Items marked fixed below keep a "(verify)" note where that risk applies.

---

## A. Media and web content

### A1. A single HTML file cannot be inserted as a web object · *high / P1*
- **Reported by:** AAPhysics (Discord)
- **Where:** `ScormCraft-feedback/aaphysics-discord-2026-12-06.md` § 1, "I could not insert the HTML file"
- **Status:** Open; the file itself calls it a *"confirmed, real gap"*. Feature parity marks Web object ✅ for `object.add`, `object.set_web_source`, `object.set_web_trusted`, but the picking flow is the gap.
- **Evidence:** *"Insert › Web Object only takes an `https://` address or a **folder**."* and *"The folder needs an index.html file at its top level."*
- **Why it matters:** A valid author file (`shm_clockwise_phasor.html`) cannot be added at all. The workaround is renaming the file and moving it into its own folder.
- **One-line idea:** Accept a single HTML file, or a folder's only HTML file, and set it as the entry point.

### A2. Web object shows only a placeholder until publish · *medium / P2*
- **Reported by:** AAPhysics (Discord)
- **Where:** Discord notes § 1
- **Status:** Open / by design for now. Roadmap M12 planned *"a first-frame preview in the editor if that's not too much work, otherwise a placeholder"*.
- **Evidence:** *"The editor canvas and Preview show a placeholder card ("Plays in the published course"). The real page only appears in the **published** course. That can look broken."*
- **Why it matters:** Authors cannot tell a working web object from a broken one.
- **One-line idea:** Say on the card that it plays after publishing.

### A3. Web object is a dark box when its CDN assets are blocked · *medium / P3*
- **Reported by:** AAPhysics (Discord)
- **Where:** Discord notes § 1
- **Status:** Open; this is the author's page, not a CourseCraft bug.
- **Evidence:** *"His page loads three.js, Tailwind and fonts from the internet (unpkg, cdn.tailwindcss.com, Google Fonts). With no internet (or an LMS that blocks those sites) it shows an empty dark box."*
- **Why it matters:** Offline learners and locked-down LMSs see nothing. A hint in the dialog would save support time.

### A4. three.js support request · *low / P3*
- **Reported by:** AAPhysics (Discord)
- **Where:** Discord notes § 4
- **Status:** Duplicate; already possible through a web object.
- **Evidence:** *"Will you add three.js support?"* and *"Already possible through a Web object (see 1). A friendlier path would be fix 1 above."*
- **Why it matters:** No separate 3D feature is needed; A1 is the real request.

### A5. Storyline-imported audio pauses mid-play · *high / P1*
- **Reported by:** apomultimedia70 (GitHub #25; the issue-author field is absent in the export)
- **Where:** `github-issues.json` #25, "Imported Storyline audio plays inconsistently"
- **Status:** Open. `.story` import is experimental (feature parity 🟡, M56–M65).
- **Evidence:** *"Audio will pause suddenly when the audio button, then when replayed, will play all the way through."*
- **Why it matters:** Learners lose narration on imported courses. LucaFontanot asked *"Can you provide a .story file sample?"* and a Drive link was supplied.
- **One-line idea:** Reproduce with the supplied sample before changing the import or the audio runtime.

### A6. Media picked from the file directory does not appear in the project · *high / P1 (reproduce first)*
- **Reported by:** BYIIHub (GitHub #10)
- **Where:** `github-issues.json` #10
- **Status:** Unsure / open. The Intel-build half is fixed; the media half has no follow-up issue in the export.
- **Evidence:** *"So far there's one problem with the media not showing up in the project after selecting it from the file directory."*
- **Why it matters:** An author cannot add media. The owner replied: *"If anything misbehaves on your Intel Mac, or the media issue you mentioned still happens, please open a new issue."* No such issue is in the export.

### A7. Windows video crash · *high / P2 (verify)*
- **Reported by:** cocoon (GitHub #16, named in the owner's reply; the author field is absent), Aurelie (A7)
- **Where:** `github-issues.json` #16 and `ScormCraft-feedback/aurelie-v02-issues.md` A7
- **Status:** Fixed in 0.6.4 per the owner; A7 fixed in M26. Reporter confirmation is absent. Same symptom class, not proven the same bug.
- **Evidence #16:** *"Playing the Video from Showcase Example crashes the program after a few seconds."*
- **Evidence A7:** *"Dropped a few-second video from the PC onto a slide; it imported, but clicking it froze and crashed the app (Windows)."*
- **Why it matters:** Crashes are the worst user experience, and Windows is the least-run platform (M12/M14: *"Windows has been compiled but not run"*).

---

## B. Player and preview

### B1. A video pause point is hard to find, and a click trigger can pause forever · *high / P1*
- **Reported by:** AAPhysics (Discord)
- **Where:** Discord notes § 2
- **Status:** Open. The cue feature exists (feature parity: *"Video cue points and in-video questions | `video.*` | ✅"*); the trigger override is documented as intended in `triggers.md` "Clicking a video".
- **Evidence:** *"New cues default to `pause: false`; for the common case "Add pause point" with Pause ticked would be clearer, or a separate button."* and *"every later click pauses again, so the video can never be resumed by clicking."*
- **Why it matters:** A learner can get stuck on a paused video with no way to continue.
- **One-line idea:** Add a Play/Pause toggle action, or warn that a click trigger replaces the built-in toggle.

### B2. "Voice gone, video kept playing" was not reproduced · *medium (unsure) / P3*
- **Reported by:** AAPhysics (Discord)
- **Where:** Discord notes § 2
- **Status:** Unreproduced; needs environment details.
- **Evidence:** *"Not reproduced: "my voice was gone and the video kept playing"."*
- **Why it matters:** Cannot be fixed without knowing whether this was Preview or the desktop player, and whether the voice is inside the video or a separate audio object.

### B3. Preview full screen only fills the editor window · *medium / P2*
- **Reported by:** AAPhysics (Discord)
- **Where:** Discord notes § 3
- **Status:** Open. Roadmap M17 says *"Not tried by hand: full screen in a real window or browser"*.
- **Evidence:** *"Preview has a full-screen button (and F11 / Ctrl+Cmd+F), but it only fills the **editor window**, not the screen."*
- **Why it matters:** On a Mac, F11 is taken by the system unless fn is held, so the control looks broken.
- **One-line idea:** Put the editor window into real OS full screen from Preview.

### B4. Published full screen is hidden inside an LMS iframe · *low / P3*
- **Reported by:** AAPhysics (Discord, observation); documented as an M17 limit
- **Where:** Discord notes § 3; `docs/roadmap.md` M17 "Limits"
- **Status:** Known platform limit.
- **Evidence:** *"It is hidden when the course runs inside an LMS iframe that does not allow full screen."*
- **Why it matters:** Not fixable in the player when the frame lacks permission; document it plainly.

### B5. Preview cannot be closed by clicking outside or with Esc · *low / closed*
- **Reported by:** Aurelie
- **Where:** `ScormCraft-feedback/aurelie-v02-issues.md` A12
- **Status:** Fixed in M26 (claimed; verify).
- **Evidence:** *"Cannot close the preview by clicking outside it; only the X works."*
- **Why it matters:** Small but frequent friction.

### B6. Pause turns into a second replay button at slide end · *low / closed*
- **Reported by:** owner (ad1-kamath; A14–A15 per M26)
- **Where:** Aurelie A15
- **Status:** Fixed in M26 (claimed).
- **Evidence:** *"When a slide finishes playing, the Pause button turns into a replay icon, next to the existing Replay button, so there are two replay buttons."*
- **Why it matters:** Confusing learner controls.

### B7. First slide starts without audio; no Play button · *high if present / P2 (verify)*
- **Reported by:** unnamed in the GitHub export (#1)
- **Where:** `github-issues.json` #1
- **Status:** Closed with no comment. Likely fixed by the 0.4.0 "web start gate" (roadmap M30), but unconfirmed. **Unsure.**
- **Evidence:** *"Player starts immediately. This causes the audio of the first slide to not play."* and *"There should be a "Play" button before starting the player, like Storyline does."*
- **Why it matters:** First impressions plus browser autoplay rules. Retest on Moodle/Linux before trusting the close.

### B8. Preview dropdown no longer works · *medium / closed*
- **Reported by:** unnamed in the GitHub export (#17)
- **Where:** `github-issues.json` #17
- **Status:** Fixed 0.6.6.
- **Evidence:** *"Preview all slides drop down no longer works."*
- **Why it matters:** The split-button affordance hid the menu; fixed by separating the icon and label parts.

---

## C. Editor: canvas, timeline, panels and dialogs

### C1. Text size and spacing fields reset or do not drag · *medium / closed (verify)*
- **Reported by:** Aurelie
- **Where:** `ScormCraft-feedback/aurelie-v02-issues.md` A1
- **Status:** Fixed in M26; feature parity marks font size ✅.
- **Evidence:** *"Font size cannot be changed: typing a value resets it, dragging does nothing. Same for the spacing field just below it."*
- **Why it matters:** Core text editing. Keep a real-UI test because round-1 fixes had already failed once.

### C2. Timeline scrub does not update the canvas · *medium / closed (verify)*
- **Reported by:** Aurelie
- **Where:** Aurelie A4
- **Status:** Fixed in M26 (claimed).
- **Evidence:** *"Moving the blue playhead in the editor changes the time counter but the canvas does not show the slide at that time."*
- **Why it matters:** Scrubbing is how authors inspect animation timing.

### C3. Shape drag preview is always a rectangle · *low / closed*
- **Reported by:** Aurelie
- **Where:** Aurelie A5
- **Status:** Fixed in M26.
- **Evidence:** *"While dragging to draw a shape, the outline is always a rectangle (also for heart, circle, star...)."*

### C4. Insert ▸ Interaction opens tiny the second time · *medium / closed*
- **Reported by:** Aurelie
- **Where:** Aurelie A6
- **Status:** Fixed in M26.
- **Evidence:** *"Works the first time; the second time it opens as a tiny window showing only the title bar."*

### C5. Layer editing mixes the base slide with the layer · *medium / closed (reconcile with C10)*
- **Reported by:** Aurelie
- **Where:** Aurelie A9
- **Status:** Fixed in M26 (claimed). #12 was fixed separately in M39. The two requests overlap but ask for different defaults.
- **Evidence:** *"Editing a layer tab shows the base slide's content mixed with the layer, hard to read."*
- **Why it matters:** See conflict K1.

### C6. Question editor is not in the right panel · *medium / P2*
- **Reported by:** Aurelie
- **Where:** Aurelie A10
- **Status:** Conflicting. M26 says *"A1–A15 fixed"*, but feature parity still marks *"Question form view (grid editor) | inspector | ⛔ | M41"*. Likely partial. **Unsure.**
- **Evidence:** *"The question editor is only in the bottom panel; Aurelie expected it in the right side panel."*
- **Why it matters:** The full question form is still planned, so the user-facing gap may remain despite the M26 claim.

### C7. Format painter does nothing · *medium / closed*
- **Reported by:** Aurelie
- **Where:** Aurelie A11
- **Status:** Fixed in M26; feature parity: *"Format painter | `format_painter.rs` | ✅"*.
- **Evidence:** *"Still does nothing, even with an object selected."*

### C8. Deleting a slide jumps the list back to slide 1 · *medium / closed*
- **Reported by:** owner (ad1-kamath)
- **Where:** Aurelie A14
- **Status:** Fixed in M26.
- **Evidence:** *"In a 40-slide course, deleting slide 35 jumps the selection and the slide list back to slide 1. In a 300-slide course the author must scroll all the way back."*

### C9. Selected object does not highlight its triggers · *low / closed*
- **Reported by:** unnamed in the GitHub export (#11)
- **Where:** `github-issues.json` #11
- **Status:** Closed; M39 says #11 fixed.
- **Evidence:** Title: *"Selecting cbject highlights triggers"* (typo in the source). Body asks for the trigger highlight.
- **Why it matters:** Trigger lists get long on busy slides.

### C10. Selecting a layer should show only that layer · *medium / closed*
- **Reported by:** unnamed in the GitHub export (#12)
- **Where:** `github-issues.json` #12
- **Status:** Closed; M39: *"#12 (a focused layer shows only itself; the eye adds other layers by hand)"*.
- **Evidence:** *"Currently you have to hide all the other layers in the Slide layers panel to see the content you are trying to edit or create."*
- **Why it matters:** See conflict K1.

### C11. Click text box is a fixed 300×60 wrapping box · *medium / closed*
- **Reported by:** unnamed in the GitHub export (#7)
- **Where:** `github-issues.json` #7
- **Status:** Fixed 0.4.6 / M37.
- **Evidence:** Title: *"Text box placed with a click is a fixed 300×60 wrapping box; short labels need a manual resize"*.

### C12. Groups are not timeline folders; grouped buttons do not share states · *medium / closed*
- **Reported by:** unnamed in the GitHub export (#8)
- **Where:** `github-issues.json` #8
- **Status:** Fixed 0.4.5 (Part A) and 0.4.6 (Part B) / M37.
- **Evidence:** Title: *"Groups: show as collapsible folders on the timeline, and share hover/pressed states across a grouped button"*.

### C13. States are hard to find and compare · *medium / closed*
- **Reported by:** Noe
- **Where:** `ScormCraft-feedback/V03/Feedback_Noe.md` No. 1
- **Status:** Fixed M29 (States tab with thumbnails; right-click Edit states).
- **Evidence:** *"Because States are tucked further down in the right-hand Format panel, they are easy to miss at first."*

### C14. State image is a raw Src text box · *medium / closed*
- **Reported by:** Noe
- **Where:** Noe No. 2
- **Status:** Fixed M28 u20: *"a state's image is picked, not typed, and checked"*.
- **Evidence:** *"the state card only shows a blank Src text input box. Non coders like me ;_: wont know what internal path to type there"*

### C15. States only hold limited overrides; no canvas editing or items · *medium / closed*
- **Reported by:** Noe
- **Where:** Noe No. 3
- **Status:** Fixed M29 steps 2–3 (canvas edit mode, items inside states).
- **Evidence:** *"Right now, states only save limited property overrides (Fill, Text, or Src) inside sidebar cards."*

---

## D. Text, shapes, gradients and animations

### D1. Gradient ignores the third stop and stops cannot be reordered · *medium / P3 (verify)*
- **Reported by:** Aurelie
- **Where:** Aurelie A2
- **Status:** Claimed fixed in M26; feature parity marks *"Shape fill (solid, gradient, picture) | `object.set_fill_style` | ✅"*. But #26 shows gradient colour handling still had a bug in the 0.8.x line, so retest.
- **Evidence:** *"Linear and radial gradients only use the first two colours; a third colour is ignored. Colours cannot be reordered."*
- **Why it matters:** A silently dropped colour stop is easy to miss and hard to diagnose.

### D2. Eyedropper changes Colour 1 when Colour 2 is selected · *medium / closed*
- **Reported by:** unnamed in the GitHub export (#26)
- **Where:** `github-issues.json` #26
- **Status:** Fixed 0.8.7.
- **Evidence:** *"When using the eyedropper tool to select a colour for Colour 2 it will change the Colour for Colour 1 instead"*

### D3. Exit animation stops when a slide transition is added · *medium / closed*
- **Reported by:** Aurelie
- **Where:** Aurelie A3
- **Status:** Fixed in M26.
- **Evidence:** *"After adding a slide transition, the Fly out exit no longer plays (the other still does)."*

---

## E. Import, export and formats

### E1. PowerPoint import loses formatting, pictures and shapes · *high / closed*
- **Reported by:** Aurelie
- **Where:** Aurelie A13
- **Status:** Fixed M26 plus the M27 fidelity deck.
- **Evidence:** *"A deck exported from Canva: some slides blank, text kept but all formatting and colours lost, pictures missing, shapes appear as stray lines."*
- **Why it matters:** Import fidelity is the main migration path from other authoring tools.

### E2. `.story` open and save compatibility · *medium / P2 (decision)*
- **Reported by:** unnamed in the GitHub export (#2)
- **Where:** `github-issues.json` #2
- **Status:** Import built and experimental since 0.8.0; export **not planned**. The issue is closed.
- **Evidence:** *"It would be great to have compatibility with Storyline projects."*
- **Owner position:** *"when we eventually work on this we should only enable Opening story files here, and not export options as it is a grey area now."*
- **Why it matters:** Import is the migration path; export is a legal/product decision, not a bug.

### E3. `.story` import gaps (M56–M65) · *medium / P2*
- **Reported by:** none directly; #25 is a concrete symptom
- **Where:** `docs/roadmap.md`, "`.story` import parity (M56–M65, planned)"
- **Status:** Open, planned.
- **Evidence:** *"The importer ships as experimental from 0.8.0 (owner decision); `.story` export still waits for the legal check"*.
- **Why it matters:** Every imported project can silently lose features; the import report is the safety net.

---

## F. Publishing, LMS and updates

### F1. No way to choose the LMS tracking method · *medium / closed*
- **Reported by:** unnamed in the GitHub export (#9)
- **Where:** `github-issues.json` #9
- **Status:** Fixed 0.5.1 / M44.
- **Evidence:** *"Be able to determine how to report course completion to the LMS. So if the user has to view all slides or From the Quiz results slide or from a button (trigger)"*

### F2. No in-app update check · *low / closed*
- **Reported by:** unnamed in the GitHub export (#5)
- **Where:** `github-issues.json` #5
- **Status:** Fixed 0.4.4 / M35.
- **Evidence:** *"I want to be able to see the latest version and upgrade within the app."*

### F3. SCORM Cloud run still pending · *high (release risk) / P1*
- **Reported by:** none (roadmap; owner action)
- **Where:** `docs/roadmap.md` M4 and M18
- **Status:** Open.
- **Evidence:** *"the SCORM Cloud run of `target/showcase.zip` and `target/hello-course.zip` is still open (the user will test it)."*
- **Why it matters:** LMS integration is proven only against mocks.

### F4. No real-LMS/LRS certification · *high (release risk) / P2*
- **Reported by:** none
- **Where:** `docs/roadmap.md` M18
- **Status:** Open.
- **Evidence:** *"SCORM Cloud and a real LMS, LTI from a real LMS"* (listed under *"Still open, for the user"*).
- **Why it matters:** Real LMS quirks are the usual failure point.

---

## G. Platform and distribution

### G1. Windows download is a bare portable exe; no installer · *medium / P2*
- **Reported by:** Aurelie
- **Where:** Aurelie A8
- **Status:** Claimed fixed in M26, but M18 still lists Windows hand tests as open and the release section says to publish `.exe` and packages. **Unsure whether an installer exists now.**
- **Evidence:** *"Could not find where CourseCraft is installed; had to run the downloaded file again. (The Windows download is a bare portable .exe.)"*
- **Why it matters:** Non-technical authors cannot find or uninstall the app.

### G2. Intel Mac build and DMG · *medium / closed (build)*
- **Reported by:** BYIIHub (GitHub #10)
- **Where:** `github-issues.json` #10
- **Status:** Fixed: official Intel dmg on 0.5.1; M45 says *"Intel Mac dmg built by the release workflow"*.
- **Evidence:** *"I built CourseCraft 0.4.5 ... on an Intel MacBook Pro Retina 2018 (x86_64 macOS)"* and *"I am happy to share this DMG with the project"*.
- **Why it matters:** Apple-Silicon-only releases excluded Intel users. The media problem in the same report remains A6.

### G3. Windows builds are compiled but not run · *medium / P2*
- **Reported by:** none
- **Where:** `docs/roadmap.md` M12, M14, M15
- **Status:** Open verification.
- **Evidence:** *"Windows has been compiled but not run."*
- **Why it matters:** The Windows video crash class (#16, A7) shows why this matters.

---

## H. Accessibility and release verification (roadmap)

### H1. No real screen-reader pass · *high / P1*
- **Reported by:** none (roadmap; owner action)
- **Where:** `docs/roadmap.md` M6 and M18
- **Status:** Open.
- **Evidence:** *"Still open: a real screen-reader pass (VoiceOver, the user)"* and *"VoiceOver and NVDA"*.
- **Why it matters:** Keyboard and screen-reader support are claimed, but a real pass is the only proof.

### H2. Real AI provider never tested · *medium / P2*
- **Reported by:** none
- **Where:** `docs/roadmap.md` M9, M10
- **Status:** Open.
- **Evidence:** *"Not tested at all: a real AI provider."*
- **Why it matters:** Every AI run used a mock; real errors, speed and quality are unknown.

### H3. Desktop and Windows/macOS hand checks · *medium / P2*
- **Reported by:** none
- **Where:** `docs/roadmap.md` M18, M43, M45 and others
- **Status:** Open.
- **Evidence:** *"Not tried by hand: the new dialogs in the real app."*
- **Why it matters:** Many features are test-only.

### H4. Saving inside Dropbox/OneDrive/iCloud · *medium / P3*
- **Reported by:** none
- **Where:** `docs/roadmap.md` M18
- **Status:** Open.
- **Evidence:** *"saving inside Dropbox, OneDrive and iCloud."*
- **Why it matters:** A common author setup, and sync clients can corrupt saves despite the safe-save work.

### H5. Known accessibility limits · *medium / P3*
- **Reported by:** none
- **Where:** `docs/roadmap.md` M6 "Known limits"
- **Status:** Known limit.
- **Evidence:** *"rich text reads as one block to a screen reader; fonts cover Latin, Greek and Cyrillic only, with no right-to-left."*
- **Why it matters:** Limits reach for non-Latin and screen-reader users.

---

## I. Documentation and status accuracy

### I1. Two different feature totals · *low / P2*
- **Reported by:** n/a
- **Where:** `docs/roadmap.md` M38 vs `docs/ui/feature-parity.md` Summary
- **Status:** Open inconsistency.
- **Evidence roadmap:** *"(2026-11-24: 110 built, 38 partly, 59 not yet, 12 not planned)"*
- **Evidence parity:** *"| **Total** | **154** | **35** | **42** | **12** |"*
- **Why it matters:** Planning depends on which numbers are current; one set is stale.

### I2. Full-screen spec says Preview never offers it · *low / P2*
- **Reported by:** AAPhysics (Discord)
- **Where:** `docs/spec/triggers.md` (Full screen) vs `crates/ui-egui/src/preview.rs`, quoted in Discord notes § 3
- **Status:** Open documentation fix.
- **Evidence:** *"Doc mismatch: `docs/spec/triggers.md` (Full screen) says "The editor preview never offers it", but Preview does offer it (`crates/ui-egui/src/preview.rs`)."*
- **Why it matters:** The spec is the contract; a wrong line misleads tests and readers.

### I3. "A1–A15 fixed" vs parity says the question form is not built · *medium / P2*
- **Reported by:** n/a
- **Where:** `docs/roadmap.md` M26 vs `docs/ui/feature-parity.md` "Questions and quizzes" (A10)
- **Status:** Open inconsistency.
- **Evidence M26:** *"A1–A15 fixed, each reproduced through the real user path first."*
- **Evidence parity:** *"| Question form view (grid editor) | inspector | ⛔ | M41 |"*
- **Why it matters:** Either A10 was only partly fixed or the parity row is stale.

### I4. Issues closed without a confirmed fix · *medium / P2*
- **Reported by:** n/a
- **Where:** `github-issues.json` #1 (closed, no comment), #2 (closed, import only), #16 (closed after an unconfirmed fix)
- **Status:** Open verification.
- **Evidence #16:** *"Could you try the Feature showcase video again with 0.6.4 and let us know if it plays?"*
- **Why it matters:** Closed issues hide open user problems; #1 and #2 are exactly that.

### I5. Hotspot milestone mismatch · *low / P3 (unsure)*
- **Reported by:** n/a
- **Where:** `docs/ui/feature-parity.md` "Interactivity" row vs `docs/roadmap.md` M38/M41
- **Status:** Unsure.
- **Evidence:** *"no hotspot object yet (hotspot questions and the Hotspot reveal interaction only) | 🟡 | M38"*, while M38 is the ribbon UI and M41 covers structure/questions.
- **Why it matters:** A wrong milestone sends the work to the wrong plan.

---

## J. Conflicts and duplicates

### K1. Layer behaviour: A9 vs #12
A9 wants a toggle: base slide *"normally, dimmed, or hidden while editing a layer"*. #12 wants a click on a layer to show *"only that layer"*. If layer focus always isolates, authors who need the base for alignment lose it; if it never isolates, #12 returns. **One setting can satisfy both.** Both are marked fixed, so verify the final behaviour.

### K2. `.story` export: user request vs roadmap
#2 asks to *"Open and save as .story files"*. The roadmap has *"`.story` export ... Not planned for now"*, and the owner says *"only enable Opening story files here, and not export options as it is a grey area now."* **Keep export not planned unless the owner changes the legal position.**

### K3. Video pause: user request vs documented design
The click-trigger override is intended: *"An author click trigger on a video replaces the built-in click-to-toggle (by design, triggers.md "Clicking a video")"*. Changing it silently would break the spec; a toggle action, a warning, or better cue defaults is the safer fix.

### K4. Full screen: Preview vs LMS iframe
Preview can be fixed (real OS full screen). The published player cannot when the LMS frame lacks permission. **Do not treat them as one bug.**

### K5. three.js = web object
Duplicate of A1/A4. No separate 3D feature is needed.

### K6. A7 vs #16
Same symptom class (Windows video crash), different repro and error text. The owner wrote: *"The message in your report ("Failed to create staging buffer…") is a little different from the crash we found, but the steps and the moment of the crash match, so it is very likely the same bug."* **Do not close A7 on #16's fix without a Windows retest.**

### K7. Intel DMG offer vs official build
Resolved: the official Intel dmg shipped (0.5.1, M45). No action beyond A6.

---

## K. Tester requests recorded only in the roadmap (fixed)

| Request | Reporter | Status |
|---|---|---|
| SCORM 1.2 status choice | PhilOB | Fixed M28 (u21) |
| Player bar off for a course or slide | PhilOB | Fixed M28 (u22) |
| Hand pointer over clickable objects; shadow/glow opacity | PhilOB | Fixed M28 (u23) |
| Slide size redesign | PhilOB | Fixed M30 |
| Seekbar behaviour and web Play button | Luca | Fixed M29 |

The roadmap also records owner feedback h1–h7 and the 2026-12-03 owner feedback as built; those are not named individual users and are already tracked as milestones.

---

## L. Feature-parity gaps with no user report in this bundle

These are real gaps but nobody in the bundled feedback asked for them. They are listed so the parity picture is complete, not as P1 work.

| Area | Gap | Status | Milestone |
|---|---|---|---|
| Questions | *"word bank and numeric not yet"* | 🟡 | M41 / M61 |
| Questions | Feedback layouts, media per choice | ⛔ | M41 |
| Interactivity | *"no hotspot object yet"* | 🟡 | M38 (verify, see I5) |
| Media | Captions *"add, import, export, delete"*; audio/video editor *"trim only"* | 🟡 | M40 |
| Media | Compression, new-window video, webcam recording | ⛔ | M40 |
| Animation | *"| Path options | | 🟡 | M42 |"*, timing dialog, camera zoom | 🟡/⛔ | M42 |
| Text | *"caps, underline styles, tab stops and columns drawn disabled"*; stacked text; symbol set | 🟡 | Later |
| Player | Text labels editable; preview device sizes; swipe | ⛔ | M41/M43 |
| AI | Generate quiz/question/image, AI panel | ⛔ | M43 |
| Project | Close project without quitting | ⛔ | M38 |

---

## M. Top 10 open items to do next

1. **A1 — Accept a single HTML file as a web object.** The only confirmed "real gap"; one workaround exists and it is awkward.
2. **B1 — Make video pause points usable.** Add a play/pause toggle or a warning, and default new cues sensibly; a learner can currently get stuck.
3. **A5 — Fix Storyline-imported audio stopping mid-play (#25).** A sample is available; `.story` import is experimental and this is a learner-facing loss.
4. **A6 — Reproduce media not appearing after the file picker (#10).** Potential blocker; ask for a fresh issue if it still happens.
5. **B3 — Real full screen from Preview.** The control exists but only fills the editor window, and F11 is unreliable on macOS.
6. **G1 — Ship a real Windows installer.** Portable-exe confusion cost a tester a re-download; verify against M26's claim.
7. **C6 — Put the question editor in the right panel (or finish M41's question form).** M26 claims fixed while feature parity says not built.
8. **B7 — Confirm the first-slide audio and Play gate (#1).** Closed without a comment; retest on Moodle/Linux.
9. **F3/F4 — Run SCORM Cloud and one real LMS.** The release is mock-tested only.
10. **H1 — Do the VoiceOver/NVDA pass.** Accessibility is claimed but not proven with a real screen reader.

**Honourable mentions:** I1/I3 (status counts and the A10 contradiction), D1 (gradient stop retest), H4 (cloud-save folders), H2 (real AI provider).
