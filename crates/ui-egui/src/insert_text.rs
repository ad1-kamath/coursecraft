//! Insert ▸ Text group: the shared "insert this text" helper, the Slide Number field, the
//! Symbol picker window and the Reference (variable) picker window (M39 package I).
//!
//! [`insert_text`] is the one way these controls put text on a slide. While a text object is
//! edited in place, the text goes in at the caret (replacing the selection) as part of that
//! edit. Otherwise a new text box holding the text is created at the slide centre and
//! selected, in one undo step.

use crate::dialog::{Action, Actions, Category, Dialog, Form, section};
use coursecraft_render::Icon;

use coursecraft_course::{Course, ValueKind};
use egui::{Id, Rect, RichText, Vec2};

/// The reference a Slide Number field inserts.
pub const SLIDE_NUMBER_REF: &str = "%Course.SlideNumber%";
/// The reference "Slide number of total" inserts.
pub const SLIDE_NUMBER_OF_TOTAL_REF: &str = "%Course.SlideNumber% / %Course.TotalSlides%";
/// How many symbols the "Recently used" row keeps.
pub const RECENT_MAX: usize = 16;

/// One group of the Symbol picker.
pub struct SymbolGroup {
    pub label: &'static str,
    /// Each symbol with its English name (searched, and shown as the tooltip).
    pub symbols: &'static [(char, &'static str)],
}

/// The symbols the Symbol picker offers. Every one is drawn by the bundled fonts: a test checks
/// each against the installed font definitions. The bundled Inter is a Latin subset, so Greek
/// letters, most arrows, most maths signs and most geometric shapes are not offered.
pub const SYMBOL_GROUPS: &[SymbolGroup] = &[
    SymbolGroup {
        label: "Common",
        symbols: &[
            ('©', "Copyright"),
            ('®', "Registered trademark"),
            ('™', "Trademark"),
            ('°', "Degree"),
            ('±', "Plus or minus"),
            ('×', "Multiplication"),
            ('÷', "Division"),
            ('€', "Euro"),
            ('£', "Pound"),
            ('¥', "Yen"),
            ('¢', "Cent"),
            ('§', "Section"),
            ('¶', "Paragraph"),
            ('•', "Bullet"),
            ('…', "Ellipsis"),
            ('—', "Em dash"),
            ('–', "En dash"),
            ('«', "Left double angle quote"),
            ('»', "Right double angle quote"),
            ('‹', "Left single angle quote"),
            ('›', "Right single angle quote"),
            ('¿', "Inverted question mark"),
            ('¡', "Inverted exclamation mark"),
            ('‘', "Left single quote"),
            ('’', "Right single quote"),
            ('“', "Left double quote"),
            ('”', "Right double quote"),
            ('†', "Dagger"),
            ('‡', "Double dagger"),
            ('·', "Middle dot"),
            ('µ', "Micro"),
            ('¼', "One quarter"),
            ('½', "One half"),
            ('¾', "Three quarters"),
            ('¹', "Superscript one"),
            ('²', "Superscript two"),
            ('³', "Superscript three"),
            ('‰', "Per mille"),
            ('¤', "Currency sign"),
            ('¦', "Broken bar"),
            ('ª', "Feminine ordinal"),
            ('º', "Masculine ordinal"),
            ('‚', "Single low-9 quote"),
            ('„', "Double low-9 quote"),
            ('ƒ', "Florin"),
        ],
    },
    SymbolGroup {
        label: "Arrows",
        symbols: &[
            ('←', "Left arrow"),
            ('→', "Right arrow"),
            ('↑', "Up arrow"),
            ('↓', "Down arrow"),
        ],
    },
    SymbolGroup {
        label: "Shapes and ticks",
        symbols: &[
            ('✓', "Check mark"),
            ('✕', "Cross mark"),
            ('●', "Black circle"),
            ('★', "Black star"),
        ],
    },
    SymbolGroup {
        label: "Maths",
        symbols: &[
            ('−', "Minus"),
            ('¬', "Not"),
            ('+', "Plus"),
            ('=', "Equals"),
            ('<', "Less than"),
            ('>', "Greater than"),
            ('%', "Percent"),
        ],
    },
];

/// The state of the Insert ▸ Symbol and Insert ▸ Reference windows, and of an insert waiting
/// for the in-place editor.
#[derive(Debug, Default)]
pub struct InsertTextState {
    pub symbol_open: bool,
    /// The group tab of the Symbol window (an index into [`SYMBOL_GROUPS`]).
    pub symbol_group: usize,
    pub symbol_query: String,
    pub symbol_selected: Option<char>,
    /// The Symbol window picks a bullet for the Bullets and Numbering window, not text.
    pub symbol_for_bullet: bool,
    /// The character code typed in bullet mode, in hex.
    pub symbol_code: String,
    /// The Bullets and Numbering window (`crate::bullets_dialog`).
    pub bullets: crate::bullets_dialog::BulletsState,
    /// Symbols inserted this session, newest first.
    pub recent: Vec<char>,
    pub reference_open: bool,
    pub reference_filter: String,
    pub reference_selected: Option<String>,
    /// The number format a number variable is inserted with; empty for the plain value.
    pub reference_format: &'static str,
    /// Text for the in-place editor to put in at the caret on its next pass.
    pending_inline: String,
    pub(crate) symbol_rect: Option<Rect>,
    pub(crate) reference_rect: Option<Rect>,
    /// The Insert ▸ Icons window (`crate::icon_ui`).
    pub icon: crate::icon_ui::IconPickerState,
}

impl InsertTextState {
    /// Whether one of the two windows is open.
    #[must_use]
    pub fn any_window_open(&self) -> bool {
        self.symbol_open || self.reference_open || self.icon.open || self.bullets.open
    }

    /// Whether `pos` is over one of the open windows (as of the last frame they were drawn).
    #[must_use]
    pub fn window_contains(&self, pos: egui::Pos2) -> bool {
        (self.symbol_open && self.symbol_rect.is_some_and(|r| r.contains(pos)))
            || (self.reference_open && self.reference_rect.is_some_and(|r| r.contains(pos)))
            || self.icon.contains(pos)
            || self.bullets.contains(pos)
    }

    /// Take the text waiting for the in-place editor.
    pub(crate) fn take_pending_inline(&mut self) -> Option<String> {
        (!self.pending_inline.is_empty()).then(|| std::mem::take(&mut self.pending_inline))
    }

    /// Close both windows and drop anything waiting.
    pub fn reset(&mut self) {
        self.symbol_open = false;
        self.reference_open = false;
        self.pending_inline.clear();
        self.symbol_rect = None;
        self.reference_rect = None;
        self.icon.open = false;
        self.icon.rect = None;
        self.symbol_for_bullet = false;
        self.bullets.open = false;
        self.bullets.rect = None;
    }

    fn note_recent(&mut self, c: char) {
        self.recent.retain(|&r| r != c);
        self.recent.insert(0, c);
        self.recent.truncate(RECENT_MAX);
    }
}

/// Put `text` on the slide: at the caret of the text being edited in place (replacing the
/// selection), else in a new text box at the slide centre, selected. One undo step either way.
/// Returns whether anything was inserted.
pub fn insert_text(editor: &mut crate::Editor, text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    if editor.ui.inline_edit.is_some() {
        // The in-place editor owns the buffer and the caret. It splices the text in on its
        // next pass, and the edit commits as one step like any typing.
        editor.ui.insert_text.pending_inline.push_str(text);
        return true;
    }
    if editor.is_editing_custom_state() {
        editor.set_status(tl!(crate::STATE_LOCK_TOOLTIP));
        return false;
    }
    if editor.selection.slide.is_empty() {
        editor.set_status(tl!("Select a slide first"));
        return false;
    }
    let size = editor.session.course.slide_size;
    let (slide_w, slide_h) = (size.w as f32, size.h as f32);
    let (w, h) = ((slide_w * 0.6).clamp(120.0, 300.0), 60.0_f32);
    let mut params = serde_json::json!({
        "slide": editor.selection.slide,
        "kind": {
            "type": "text",
            "text": text,
            "autofit": "grow",
            "style": { "color": editor.session.course.theme.text.0 },
        },
        "frame": {
            "x": ((slide_w - w) * 0.5).round().max(0.0),
            "y": ((slide_h - h) * 0.5).round().max(0.0),
            "w": w.round(),
            "h": h,
        },
    });
    if let Some(layer) = &editor.selection.layer {
        params["layer"] = serde_json::json!(layer);
    }
    let Some(result) = editor.run("object.add", params) else {
        return false;
    };
    if let Some(id) = result.get("id").and_then(serde_json::Value::as_str) {
        editor.selection.set_many([id.to_owned()]);
    }
    true
}

/// Insert ▸ Slide Number: the slide number reference, or "number / total".
pub fn insert_slide_number(editor: &mut crate::Editor, of_total: bool) -> bool {
    insert_text(
        editor,
        if of_total {
            SLIDE_NUMBER_OF_TOTAL_REF
        } else {
            SLIDE_NUMBER_REF
        },
    )
}

/// Open the Symbol window.
pub fn open_symbol_picker(editor: &mut crate::Editor) {
    editor.ui.insert_text.symbol_open = true;
    editor.ui.insert_text.symbol_for_bullet = false;
    editor.ui.insert_text.symbol_group = 0;
}

/// Open the Symbol window to pick a bullet: it adds the symbol-font tabs and its button
/// hands the symbol to the Bullets and Numbering window.
pub fn open_symbol_for_bullet(editor: &mut crate::Editor) {
    let state = &mut editor.ui.insert_text;
    state.symbol_open = true;
    state.symbol_for_bullet = true;
    state.symbol_group = 0;
    state.symbol_selected = None;
}

/// Close the Symbol and icon windows when they were opened to pick a bullet.
pub(crate) fn close_bullet_pickers(editor: &mut crate::Editor) {
    let state = &mut editor.ui.insert_text;
    if state.symbol_for_bullet {
        state.symbol_open = false;
        state.symbol_for_bullet = false;
        state.symbol_group = 0;
        state.symbol_rect = None;
    }
    crate::icon_ui::close_bullet_picker(editor);
}

/// The characters of the extra bullet-mode tab `tab` (0.. = the five symbol fonts, then every
/// Unicode symbol), with the font they come from when it is one.
fn bullet_tab_chars(tab: usize) -> (Vec<char>, Option<coursecraft_course::symbols::SymbolFont>) {
    match coursecraft_course::symbols::SymbolFont::ALL.get(tab) {
        Some(font) => (
            font.entries().iter().map(|&(_, c)| c).collect(),
            Some(*font),
        ),
        None => (coursecraft_course::symbols::unicode_symbol_chars(), None),
    }
}

/// Open the Reference window.
pub fn open_reference_picker(editor: &mut crate::Editor) {
    editor.ui.insert_text.reference_open = true;
}

/// Whether Insert ▸ Text controls can put text on the slide now.
pub(crate) fn available(editor: &crate::Editor) -> Result<(), &'static str> {
    if editor.ui.inline_edit.is_some() {
        Ok(())
    } else if editor.is_editing_custom_state() {
        Err(crate::STATE_LOCK_TOOLTIP)
    } else if editor.selection.slide.is_empty() {
        Err("Select a slide first")
    } else {
        Ok(())
    }
}

/// Splice `text` into the in-place editor's `buffer` at the caret of the text edit `id`
/// (replacing the selection; at the end when it has no caret yet), and move the caret after it.
pub(crate) fn splice_into_buffer(ctx: &egui::Context, id: Id, buffer: &mut String, text: &str) {
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let len = buffer.chars().count();
    let (start, end) = state.cursor.char_range().map_or((len, len), |range| {
        let sorted = range.as_sorted_char_range();
        (sorted.start.0.min(len), sorted.end.0.min(len))
    });
    let byte = |chars: usize| {
        buffer
            .char_indices()
            .nth(chars)
            .map_or(buffer.len(), |(index, _)| index)
    };
    let (from, to) = (byte(start), byte(end));
    buffer.replace_range(from..to, text);
    let caret = start.saturating_add(text.chars().count());
    state
        .cursor
        .set_char_range(Some(egui::text_selection::CCursorRange::one(
            egui::text::CCursor::new(caret),
        )));
    state.store(ctx, id);
}

/// The text field drops its selection while a menu or a window has the keyboard: select again
/// the words the canvas still shows as selected, so the inserted text takes their place.
fn restore_selection(editor: &crate::Editor, ctx: &egui::Context, id: Id, buffer: &str) {
    let Some(edit) = &editor.ui.inline_edit else {
        return;
    };
    let Some((slide, object, Some((start, end)), _)) = &editor.ui.inline_edit_selection else {
        return;
    };
    if *slide != edit.slide || *object != edit.object {
        return;
    }
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    if state.cursor.char_range().is_some_and(|r| !r.is_empty()) {
        return;
    }
    let len = buffer.chars().count();
    let (start, end) = ((*start).min(len), (*end).min(len));
    if start == end {
        return;
    }
    state
        .cursor
        .set_char_range(Some(egui::text_selection::CCursorRange::two(
            egui::text::CCursor::new(start),
            egui::text::CCursor::new(end),
        )));
    state.store(ctx, id);
}

/// Put the text Insert ▸ Symbol, Reference and Slide Number left for the in-place editor into
/// `buffer` at the caret, and take the keyboard back from the window it came from.
pub(crate) fn apply_pending_inline(
    editor: &mut crate::Editor,
    ctx: &egui::Context,
    id: Id,
    buffer: &mut String,
) {
    if let Some(text) = editor.ui.insert_text.take_pending_inline() {
        restore_selection(editor, ctx, id, buffer);
        splice_into_buffer(ctx, id, buffer, &text);
        // The words that were selected are gone: the next text goes in at the caret.
        if let (Some((_, _, range, caret)), Some(at)) = (
            editor.ui.inline_edit_selection.as_mut(),
            egui::TextEdit::load_state(ctx, id).and_then(|s| s.cursor.char_range()),
        ) {
            *range = None;
            *caret = at.primary.index.0;
        }
        editor.ui.inline_edit_yielded_to_panel = false;
    }
}

/// A name a `%Name%` reference can hold: non-empty, at most 128 bytes, letters, digits, `_`,
/// `-` and `.` (the rules of `variable_reference_spans`).
#[must_use]
pub fn valid_reference_name(name: &str) -> bool {
    let reference = format!("%{name}%");
    coursecraft_course::variable_reference_spans(&reference)
        .first()
        .is_some_and(|span| span.start == 0 && span.end == reference.len())
}

/// One row of the Reference window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceEntry {
    pub name: String,
    pub kind: ValueKind,
    pub builtin: bool,
}

/// The variables a reference can name: the course's, then the built-in ones, with names that
/// cannot be written as a reference left out.
#[must_use]
pub fn reference_entries(course: &Course) -> Vec<ReferenceEntry> {
    let builtin = coursecraft_course::BUILTINS.iter().map(|b| ReferenceEntry {
        name: b.name().to_owned(),
        kind: b.kind(),
        builtin: true,
    });
    let own = course.variables.iter().map(|v| ReferenceEntry {
        name: v.name.clone(),
        kind: v.value.kind(),
        builtin: false,
    });
    own.chain(builtin)
        .filter(|entry| valid_reference_name(&entry.name))
        .collect()
}

/// The number formats the Reference window offers, with what each one does.
const REFERENCE_FORMATS: [(&str, &str); 6] = [
    ("", "Plain"),
    ("0", "Whole number (3)"),
    ("0.00", "Two decimals (3.50)"),
    (",", "Thousands separator (1,234.5)"),
    ("000", "Leading zeros (007)"),
    ("mm:ss", "Minutes and seconds, from milliseconds (01:15)"),
];

fn reference_format_label(format: &str) -> &'static str {
    REFERENCE_FORMATS
        .iter()
        .find(|(id, _)| *id == format)
        .map_or("Plain", |(_, label)| *label)
}

/// `%name%`, or `%name:format%` for a number with a format.
fn formatted_reference(name: &str, kind: Option<ValueKind>, format: &str) -> String {
    if format.is_empty() || kind != Some(ValueKind::Number) {
        format!("%{name}%")
    } else {
        format!("%{name}:{format}%")
    }
}

fn kind_label(kind: ValueKind) -> &'static str {
    match kind {
        ValueKind::Bool => tl!("True/false"),
        ValueKind::Number => tl!("Number"),
        ValueKind::Text => tl!("Text"),
    }
}

/// The symbols of group `group` that match `query` (by name or by the character itself), or
/// every symbol of every group when `query` is not empty and `all_groups` is set.
#[must_use]
pub fn matching_symbols(query: &str, group: usize) -> Vec<(char, &'static str)> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return SYMBOL_GROUPS
            .get(group)
            .map(|g| g.symbols.to_vec())
            .unwrap_or_default();
    }
    SYMBOL_GROUPS
        .iter()
        .flat_map(|g| g.symbols.iter().copied())
        .filter(|&(c, name)| {
            query.chars().eq(std::iter::once(c))
                || name.to_lowercase().contains(&query)
                || tl!(name).to_lowercase().contains(&query)
        })
        .collect()
}

fn insert_symbol(editor: &mut crate::Editor, c: char) {
    let mut buf = [0u8; 4];
    if insert_text(editor, c.encode_utf8(&mut buf)) {
        editor.ui.insert_text.note_recent(c);
    }
}

/// Draw the Insert ▸ Symbol window.
pub fn show_symbol_window(editor: &mut crate::Editor, ctx: &egui::Context) {
    if !editor.ui.insert_text.symbol_open {
        editor.ui.insert_text.symbol_rect = None;
        return;
    }
    let mut open = true;
    let mut close = false;
    let mut insert: Option<char> = None;
    let for_bullet = editor.ui.insert_text.symbol_for_bullet;
    let can_insert = for_bullet || available(editor).is_ok();
    let insert_reason = match available(editor) {
        Err(reason) if !for_bullet => tl!(reason),
        _ => tl!("Select a symbol first"),
    };
    let response = Dialog::new(tl!("Symbol"), Id::unique("insert_symbol_window"))
        .pinned_top()
        .open(&mut open)
        .width(crate::dialog::DIALOG_LARGE)
        .height(crate::dialog::DIALOG_LARGE_HEIGHT)
        .show_with_footer(ctx, |dialog| {
            let state = &mut editor.ui.insert_text;
            let mut categories: Vec<Category<'_, usize>> = SYMBOL_GROUPS
                .iter()
                .enumerate()
                .map(|(index, group)| {
                    Category::new(index, group_icon(group.label), tl!(group.label))
                })
                .collect();
            if for_bullet {
                let fonts = coursecraft_course::symbols::SymbolFont::ALL;
                categories.extend(fonts.iter().enumerate().map(|(offset, font)| {
                    Category::new(SYMBOL_GROUPS.len() + offset, Icon::TextAa, font.name())
                }));
                categories.push(Category::new(
                    SYMBOL_GROUPS.len() + fonts.len(),
                    Icon::TextAa,
                    tl!("Unicode symbols"),
                ));
            }
            let mut group = state.symbol_group;
            dialog.categories(&mut group, &categories, |dialog, group| {
                dialog.body(|ui| {
                    state.symbol_group = group;
                    crate::widgets::text_field(
                        ui,
                        egui::TextEdit::singleline(&mut state.symbol_query)
                            .align(crate::i18n::text_edit_align())
                            .id_salt("insert_symbol_search")
                            .hint_text(tl!("Search by name"))
                            .desired_width(ui.available_width()),
                    );
                    if !state.recent.is_empty() {
                        section(ui, tl!("Recently used"));
                        let recent = state.recent.clone();
                        symbol_grid(ui, &recent, &mut state.symbol_selected, &mut insert);
                        section(ui, tl!("Symbols"));
                    }
                    if for_bullet && state.symbol_group >= SYMBOL_GROUPS.len() {
                        let (chars, font) = bullet_tab_chars(
                            state.symbol_group.saturating_sub(SYMBOL_GROUPS.len()),
                        );
                        if let Some(font) = font {
                            let form = Form::new(ui, &[tl!("Character code (hex)")]);
                            form.row(ui, tl!("Character code (hex)"), |ui, _| {
                                let resp = crate::widgets::text_field(
                                    ui,
                                    egui::TextEdit::singleline(&mut state.symbol_code)
                                        .align(egui::Align2::LEFT_CENTER)
                                        .desired_width(60.0),
                                );
                                if resp.changed()
                                    && let Ok(code) =
                                        u8::from_str_radix(state.symbol_code.trim(), 16)
                                    && let Some(c) =
                                        coursecraft_course::symbols::symbol_font_to_unicode(
                                            font, code,
                                        )
                                {
                                    state.symbol_selected = Some(c);
                                }
                            });
                        }
                        symbol_grid(ui, &chars, &mut state.symbol_selected, &mut insert);
                        return;
                    }
                    let shown = matching_symbols(&state.symbol_query, state.symbol_group);
                    if shown.is_empty() {
                        ui.label(tl!("No symbol matches the search."));
                    } else {
                        let chars: Vec<char> = shown.iter().map(|&(c, _)| c).collect();
                        symbol_grid(ui, &chars, &mut state.symbol_selected, &mut insert);
                    }
                    if let Some(selected) = state.symbol_selected
                        && let Some(&(_, name)) = SYMBOL_GROUPS
                            .iter()
                            .flat_map(|g| g.symbols.iter())
                            .find(|&&(c, _)| c == selected)
                    {
                        ui.add_space(coursecraft_render::SPACE_SM);
                        ui.label(format!("{selected}  {}", tl!(name)));
                    }
                })
            });
            let selected = editor.ui.insert_text.symbol_selected;
            let label = if for_bullet {
                tl!("Use as bullet")
            } else {
                tl!("Insert")
            };
            let actions = Actions::new().cancel(tl!("Close")).primary_enabled(
                label,
                selected.is_some() && can_insert,
                insert_reason,
            );
            match dialog.actions(actions) {
                Some(Action::Primary) => insert = insert.or(selected),
                Some(_) => close = true,
                None => {}
            }
        });
    editor.ui.insert_text.symbol_rect = response.map(|r| r.response.rect);
    if let Some(c) = insert
        && can_insert
    {
        if for_bullet {
            editor
                .ui
                .insert_text
                .bullets
                .use_bullet(crate::bullets_dialog::BulletChoice::Glyph(c.to_string()));
        } else {
            insert_symbol(editor, c);
        }
    }
    if close || !open {
        editor.ui.insert_text.symbol_for_bullet = false;
        editor.ui.insert_text.symbol_group = 0;
        editor.ui.insert_text.symbol_open = false;
        editor.ui.insert_text.symbol_rect = None;
    }
}

fn group_icon(label: &str) -> Icon {
    match label {
        "Arrows" => Icon::ArrowRight,
        "Shapes and ticks" => Icon::Shapes,
        "Maths" => Icon::Plus,
        _ => Icon::TextT,
    }
}

/// A wrapped grid of symbol buttons. A click selects; a double click inserts.
fn symbol_grid(
    ui: &mut egui::Ui,
    chars: &[char],
    selected: &mut Option<char>,
    insert: &mut Option<char>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(2.0);
        for &c in chars {
            let is_selected = *selected == Some(c);
            let button = egui::Button::new(RichText::new(c.to_string()).size(18.0))
                .min_size(Vec2::splat(32.0))
                .selected(is_selected);
            let response = ui
                .add(button)
                .on_hover_text(format!("U+{:04X}", u32::from(c)));
            if response.clicked() {
                *selected = Some(c);
            }
            if response.double_clicked() {
                *selected = Some(c);
                *insert = Some(c);
            }
        }
    });
}

/// Draw the Insert ▸ Reference window.
pub fn show_reference_window(editor: &mut crate::Editor, ctx: &egui::Context) {
    if !editor.ui.insert_text.reference_open {
        editor.ui.insert_text.reference_rect = None;
        return;
    }
    let mut open = true;
    let mut close = false;
    let mut insert: Option<String> = None;
    let can_insert = available(editor).is_ok();
    let insert_reason = match available(editor) {
        Err(reason) => tl!(reason),
        Ok(()) => tl!("Select or type a valid variable name"),
    };
    let entries: Vec<ReferenceEntry> = reference_entries(&editor.session.course);
    let response = Dialog::new(tl!("Reference"), Id::unique("insert_reference_window"))
        .open(&mut open)
        .width(crate::dialog::DIALOG_MEDIUM)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                let state = &mut editor.ui.insert_text;
                crate::widgets::text_field(
                    ui,
                    egui::TextEdit::singleline(&mut state.reference_filter)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt("insert_reference_filter")
                        .hint_text(tl!("Filter variables"))
                        .desired_width(ui.available_width()),
                );
                ui.add_space(coursecraft_render::SPACE_SM);
                let filter = state.reference_filter.trim().to_lowercase();
                let mut any = false;
                let mut group = None;
                egui::ScrollArea::vertical()
                    .id_salt("insert_reference_list")
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for entry in entries.iter().filter(|e| {
                            filter.is_empty() || e.name.to_lowercase().contains(&filter)
                        }) {
                            let builtin = coursecraft_course::Builtin::from_name(&entry.name)
                                .filter(|_| entry.builtin);
                            if let Some(b) = builtin
                                && group != Some(b.group())
                            {
                                group = Some(b.group());
                                ui.label(
                                    coursecraft_render::caption(tl!(b.group().label())).color(
                                        coursecraft_render::palette(ui.ctx()).text_secondary,
                                    ),
                                );
                            }
                            any = true;
                            let is_selected =
                                state.reference_selected.as_deref() == Some(&entry.name);
                            let label = if entry.builtin {
                                crate::i18n::translate_with(
                                    "{name}   ({kind}, {builtin})",
                                    &[
                                        ("name", &entry.name),
                                        ("kind", kind_label(entry.kind)),
                                        ("builtin", tl!("built in")),
                                    ],
                                )
                            } else {
                                crate::i18n::translate_with(
                                    "{name}   ({kind})",
                                    &[("name", &entry.name), ("kind", kind_label(entry.kind))],
                                )
                            };
                            let mut response = ui.selectable_label(is_selected, label);
                            if let Some(b) = builtin {
                                response = response.on_hover_text(tl!(b.description()));
                            }
                            if response.clicked() {
                                state.reference_selected = Some(entry.name.clone());
                            }
                            if response.double_clicked() {
                                state.reference_selected = Some(entry.name.clone());
                                insert = Some(entry.name.clone());
                            }
                        }
                    });
                if !any {
                    ui.label(tl!("No variable matches the filter."));
                }
                let number = state.reference_selected.as_deref().is_some_and(|name| {
                    entries
                        .iter()
                        .any(|e| e.name == name && e.kind == ValueKind::Number)
                });
                if number {
                    ui.add_space(coursecraft_render::SPACE_SM);
                    Form::new(ui, &[tl!("Number format")]).row(
                        ui,
                        tl!("Number format"),
                        |ui, _| {
                            egui::ComboBox::from_id_salt("insert_reference_format")
                                .selected_text(tl!(reference_format_label(state.reference_format)))
                                .show_ui(ui, |ui| {
                                    for (id, label) in REFERENCE_FORMATS {
                                        ui.selectable_value(
                                            &mut state.reference_format,
                                            id,
                                            tl!(label),
                                        );
                                    }
                                });
                        },
                    );
                }
            });
            let selected = editor.ui.insert_text.reference_selected.clone();
            let valid = selected
                .as_deref()
                .is_some_and(|name| entries.iter().any(|e| e.name == name));
            let actions = Actions::new().cancel(tl!("Close")).primary_enabled(
                tl!("Insert"),
                valid && can_insert,
                insert_reason,
            );
            match dialog.actions(actions) {
                Some(Action::Primary) => insert = insert.take().or(selected),
                Some(_) => close = true,
                None => {}
            }
        });
    editor.ui.insert_text.reference_rect = response.map(|r| r.response.rect);
    if let Some(name) = insert
        && can_insert
        && valid_reference_name(&name)
    {
        let kind = entries.iter().find(|e| e.name == name).map(|e| e.kind);
        let reference = formatted_reference(&name, kind, editor.ui.insert_text.reference_format);
        insert_text(editor, &reference);
    }
    if close || !open {
        editor.ui.insert_text.reference_open = false;
        editor.ui.insert_text.reference_rect = None;
    }
}
