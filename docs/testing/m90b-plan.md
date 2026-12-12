# M90b: Tester feedback on 0.11.0

Runs on the Neon kit after M90 (worktree `target/wt-m90b`, based on branch `m90`), ships in 0.12.0.
Source: `ScormCraft-feedback/0.11.0/feedback-2026-12-11.md` (Prism, yudark) and its screenshots.
Rules: the M90 plan's "Rules for every task" apply (spec first for runtime, `docs/ui/` status tables,
`tl!` strings, clean-room, never crash, wasm stays working). Confirm each item in the code with a
failing test first; if it is not real, say why in the report. CHANGELOG lines credit by name only:
"Thanks to Prism" / "Thanks to yudark".

## Player captions (yudark)

1. **Published caption box hugs its text, as in Preview.** Cause (Opus checked): on the web the
   caption is a DOM `div` (`crates/playback/src/lib.rs`, `create_caption_element` and the code
   that sets `left`/`width` near line 2810) given the whole caption area's width, so its
   background spans it. Make the background fit the text: an outer positioned box for the area and
   an inner `display: inline-block` (or `width: fit-content; max-width: 100%`) span that carries
   the background, padding and radius, centred. Match Preview's look (the egui path in
   `crates/render/src/player_frame.rs` `show_captions`, `draw_caption_style`): same padding,
   radius, font size rule and maximum width, so Preview and published agree. Check with the
   course caption style and the player size menu.
2. **Opening the font or caption settings never blacks out the screen.** Reproduce in the web
   player (published and local preview) with a video slide: open the caption menu and the text
   size (Aa) menu. Find why the page turns black (likely the DOM video or caption element hidden,
   or an overlay drawn opaque while a menu is open, `crates/render/src/player_frame/caption_menu.rs`
   and the web video layout) and fix it; the video keeps showing under the menu. Test what can be
   tested in Rust (menu open does not hide the video layout / does not draw an opaque full-frame
   fill).
3. **Swap the Captions and Aa buttons** in the player bar (today Captions then Aa; after: Aa then
   Captions), in the published player and Preview alike, and give each a distinct tooltip and
   accessible name ("Captions on/off", "Caption text size"). Keyboard focus order follows the new
   visual order.

## Masters and layouts (Prism)

4. **Predefined layouts in Apply Layout.** A new course's master has no layouts, so Apply Layout
   is empty. Give the default master a standard set, our own names and designs: Title Slide,
   Title and Content, Section Header, Two Content, Comparison, Title Only, Blank, Content with
   Caption, Picture with Caption. Each uses placeholders the model already has. Existing courses
   are not changed on open; a "Add standard layouts" command (engine, one undo step) adds the set
   to a master that lacks them, offered in the Apply Layout menu when a master has no layouts.
   Clean-room: names are generic slide-layout terms; designs are our own.
5. **Placeholder prompt text is readable.** "Click to add text" in a title placeholder is drawn far
   smaller than the heading size (`crates/ui-egui/src/canvas/overlays.rs` ~1477). Draw the prompt
   at the placeholder's own text style size (title placeholders at the title size), in a muted
   colour, clipped to the box.
6. **Master edits reach existing slides.** After editing a master or layout and returning to
   Normal view, slides that use it must show the change; re-applying the layout must also refresh
   it. Find where slides copy master/layout content at apply time instead of following it, or
   where a cache isn't invalidated (render caches keyed on slide revision only). Fix so inherited
   master/layout objects and placeholder positions/styles follow the master, while a slide's own
   placeholder content (the text the author typed) is kept. Test: edit a layout placeholder's
   position and a master background, then check an existing slide in the render and the
   published output.
