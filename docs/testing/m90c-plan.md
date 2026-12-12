# M90c: Aurelie's feedback (quick wins)

Runs on the Neon kit after M90b (worktree `target/wt-m90c`, based on branch `m90b`), ships in 0.12.0.
Source: `ScormCraft-feedback/0.11.0/feedback-2026-12-11.md` items 7–9 and
`aurelie-slide-size-dialog.png`. The M90 plan's "Rules for every task" apply. Confirm each item in
the code first. CHANGELOG lines credit by name only: "Thanks to Aurelie".

1. **Drag fields update the slide live, with one undo step.** Today most property drag fields
   (about 50 `DragValue`s in `crates/ui-egui/src/properties/`, the text panel in `panels.rs`, font
   size and Spacing among them) apply on release. While dragging, show the new value on the canvas
   (and in the published look) live; on release commit one engine command, so undo is one step per
   drag, as today. Use one shared helper (preview value held in editor UI state, drawn by the
   render path, cleared on release or Escape, which restores the old value) rather than 50 copies.
   Typing a number and arrow keys keep working. Tests: dragging changes the drawn value before
   release; release makes exactly one undo entry; Escape restores.
2. **Preview buttons in the status bar.** `crates/ui-egui/src/status.rs`: two compact buttons next
   to the slide size, "Preview slide" (F12) and "Preview course" (Shift+F12), with tooltips showing
   the shortcuts; same actions as the Slide tab. Update `docs/ui/shell-panels-dialogs.md` (status
   bar row) and `feature-parity.md`.
3. **Slide size dialog never collapses.** `crates/ui-egui/src/slide_size_dialog.rs`
   (`show_slide_size_dialog`): opened from the status bar, the window shrinks from the bottom up
   and its content is cut off (screenshot). Give it a stable size that fits a 1024×600 screen, a
   scroll area for the body if needed, and buttons always visible; it opens the same from every
   entry point (status bar, Design tab, Course settings). Add it to the layout sweep test if
   missing.
