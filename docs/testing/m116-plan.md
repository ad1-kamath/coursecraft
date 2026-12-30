# M116 plan: Fewer clicks, and the player in 14 more languages

Follows 0.24.0. Things that take many clicks take one or two, and learners read the player's own
words in every language the editor speaks. Clean-room: designed from our own code and users' needs.

## Steps

1. **Player words.** `data/player-labels/` gains `ar`, `bn`, `gu`, `hi`, `kn`, `ml`, `mr`, `or`,
   `pa`, `ru`, `ta`, `te`, `ur` and `zh-Hant`. `zh-Hant`, `zh-TW`, `zh-HK` and `zh-MO` give
   Traditional Chinese. Fonts follow the rule there is (all labels drawn, or all in English with a
   warning). Checked by eye in the player for Hindi, Kannada and Arabic (right to left).
2. **Fix.** `Course::audit_fix(finding)` says how a finding is repaired, `course.fix_accessibility`
   does it. Each fix is *safe* (changes nothing a learner would miss) or needs a look:
   - safe: repeated focus order numbers get places of their own and the learner's order stays; an
     invalid place on phones is cleared; an object with a name that takes clicks is no longer
     decorative; an empty slide title takes the text of the slide's title or first text
   - one at a time: small text to 16 px, small click areas to 24 px around their middle and
     inside the slide, autoplay off, a video Next waits for shown on phones
   - opens the right place: alt text, captions, names, and the colour dialog there is
   **Fix all** does the safe ones in one undo step and says how many and what is left.
3. **This is fine.** Takes one finding off the list; it comes back when what it speaks of changes.
   Listed under "Accepted" with Undo. Kept in a file of its own in the project (`checks.json`),
   so `course.json` and its version stay as they are and older versions still open the course;
   saved by an older version, the course forgets what was accepted.
4. **Many questions at once.** `question.set_many {slides, points?, penalty?, attempts?, shuffle?,
   time_limit_s?}`, one undo step. With several slides selected the Question panel shows the shared
   settings, "Mixed" where they differ, and changes only what is touched. Settings a kind does not
   have are left out and counted. Banks too.
5. **One after another.** `timing.stagger {slide, layer?, objects, gap_ms, order?}`: selected objects start
   in turn, a group as one; ends, cues inside and motion follow by the existing move rules.
6. **Phone view.** A dockable panel that shows the current slide as a phone does and follows each
   edit. Click selects the object; Hide and the place in the column are set there.
7. **Guided tutorials.** Short lessons in the editor: each step points at a real control and goes on
   when the learner has done it (read from the course, not from clicks). First: a first slide, a
   first quiz, a button that opens a layer, publish.
8. **Docs, website, translations** of all new texts (26 languages).
9. **Part A end:** review and break-it hunt. **Part B:** every bug found.

## Rules

- No existing shortcut changes. Every new control is in `docs/ui/ribbon.md` or `panels.md`.
- Every bulk change is one undo step and reports what it left out.
