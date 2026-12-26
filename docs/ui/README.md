# The ribbon editor

> **Status:** in progress (M38). **Written:** 2026-11-23. Layout and look follow `DESIGN.md`
> (see [Clean-room](#clean-room)).

CourseCraft's editor organizes authoring commands in a **tabbed ribbon** grouped by task (File,
Home, Insert, Slides, Design, Transitions, Animations, View, AI, Help, plus contextual tabs for
the active selection) paired with a dockable panel workspace.

**The rule: draw what works, hide what doesn't exist yet.** Every control in the ribbon does
something. A control whose feature isn't built stays in the spec (`NotYet(..)`) and in the tables
here, and isn't drawn until the feature lands. A control that can't act on the current selection is
drawn disabled, with a tooltip that says what is needed ("Select a shape or a text box"). A control
never fakes a result. Controls marked **Not planned** (`🚫`) are kept in the spec for possible
future use and hidden too. What authors use most is in view; the rest of a group is in its **More**
menu, and Ctrl+K finds both.

## Files

| File | What it holds |
|---|---|
| [feature-parity.md](feature-parity.md) | One row per feature: CourseCraft status and the milestone (M38–M43) that closes it. The summary the roadmap follows. |
| [ribbon.md](ribbon.md) | CourseCraft's main tabs: every group and control, its CourseCraft label, kind, command id and status. |
| [contextual-tabs.md](contextual-tabs.md) | Tabs that appear for a selection or a mode: Drawing Tools, Picture Tools, Audio/Video Tools, Question Tools, Table Tools, Slide Master, Feedback Layouts, Preview, question form view. |
| [shell-panels-dialogs.md](shell-panels-dialogs.md) | Window layout around the ribbon: title bar, quick access toolbar, view tabs, panels (Scenes, Properties, Triggers, Timeline/States/Notes, Slide Layers), status bar, context menus and dialogs. |
| [panels.md](panels.md) | The Properties panel (tabs Object, Animations, Slide, Course; sections with More…), what each ↘ launcher reveals, the panels that stay, the default dock layout, the rules and the order of work. It replaces the four inspectors and the settings panels. |
| [implementation.md](implementation.md) | How to build it in `coursecraft-ui-egui` on `craft-ui` (craft-libs): a declarative ribbon spec, the ribbon widgets to port from DeckCraft, the egui fork, enable rules, tests and the order of work. |
| [localization.md](localization.md) | Localizing the interface with `craft-i18n`: wiring, rules for strings, offered languages, language setting, tests, getting translations. |

## Status legend

Used in every table in this folder.

| Mark | Meaning | Drawn as |
|---|---|---|
| ✅ | Built: dispatches an existing engine command or UI action | enabled (subject to the selection) |
| 🟡 | Partly built: the button works, some options of its menu are missing | enabled; missing menu items not drawn |
| ⛔ | Not built yet, but planned or plausible | hidden (kept in the spec, not drawn) |
| 🚫 | Not planned (see `docs/roadmap.md` › Not planned for now) | hidden (kept in spec for possible future use, not drawn) |
| — | Out of scope (hosted/cloud services) | not drawn |

A status is a claim about the code on the date above. Whoever wires a control checks it against the
code first and updates the table in the same commit.

## Clean-room

Read `docs/contributing.md` › Clean-room rules first. For the editor UI it means:

- **CourseCraft's own layout and look.** The ribbon groups commands by task; icons, colours,
  spacing and fonts come from `DESIGN.md`. No icon, screenshot or asset from any closed-source or
  commercial tool goes into the repository.
- **Generic and CourseCraft labels.** Standard authoring terms (Home, Insert, Design, Animations,
  Trigger, Layer, State, Question Bank, Slide Master, Text Styles, Format Painter, Focus Order,
  Scrolling Panel, Preserve) are used alongside CourseCraft's own labels: **Course Map**, **Custom
  Question**, **On Click**, **Feedback Layouts**, **Camera Zoom**, **Selection Group**, **Start
  Section**, **Library**, **For review**, **Trigger**, **AI**, and **CourseCraft**.

## Style

Every busy screen follows [The Three Rules of a Busy Screen](../../DESIGN.md#the-three-rules-of-a-busy-screen):
the right things in view, well organised, well spaced. Go through its five checks before a UI change
is done.

## How to add or wire a button

1. Find the control in [ribbon.md](ribbon.md) or [contextual-tabs.md](contextual-tabs.md).
2. If the behaviour is new, add the engine command first (`docs/contributing.md` › add-a-command
   checklist). UIs only dispatch (AGENTS.md rule 2).
3. In the ribbon spec (see [implementation.md](implementation.md)), change the control's action from
   `NotYet(..)` to `Command("<id>")` or `Ui(<action>)`.
4. Write its label and tooltip in English through `tl!` / `tid` (localization.md).
5. Change its status in the table to ✅ or 🟡, and the feature's row and summary counts in
   [feature-parity.md](feature-parity.md).
6. If the control changes play-time behaviour, update `docs/spec/triggers.md` in the same commit.
7. Run `cargo xtask ci`.

## Split buttons

- **Large split buttons** use a two-part top/bottom layout: the top half (icon) runs the main action, and the bottom half (label and ▾) opens the menu. Hovering either half highlights only that half and draws a thin divider line between them.
- **Small and toggle split buttons** use a ▾ menu strip of at least 18 px on the right with separate hover highlight and a thin vertical divider line between the main part and the ▾ strip.
- Pressing `Alt+Down` while a split button is focused opens its menu.
