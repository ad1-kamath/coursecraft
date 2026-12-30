//! In-place text, shape-text, button-label, and table-cell editing on the canvas.

use super::hit_test::{state_extra_world_geometry, table_cell_slide_rect, table_next_cell};
use super::overlays::draw_dashed_rect;
use crate::Editor;
use coursecraft_course::ObjectKind;
use coursecraft_render::{DrawItem, Hit, SlideTransform, Visual};
use egui::{Color32, CornerRadius, FontId, Id, Rect, Stroke, Ui, pos2, vec2};

/// In-place text editing of a text object, button label or shape text on the canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineEdit {
    pub slide: String,
    pub object: String,
    pub buffer: String,
    pub original: String,
    pub is_button: bool,
    pub is_shape: bool,
    /// A table cell being edited, as `(row, column)`.
    pub cell: Option<(usize, usize)>,
    /// Select all and focus on the first frame after entering.
    pub just_entered: bool,
    /// Live text runs tracked across edits while the inline editor is open.
    pub live_runs: Vec<coursecraft_course::TextRun>,
    /// Live paragraph styles tracked across edits while the inline editor is open.
    pub live_paragraphs: Vec<coursecraft_course::Paragraph>,
    /// Course revision at which `live_runs` and `live_paragraphs` were synced.
    pub last_revision: u64,
    /// When editing inside Canvas Edit-State Mode, the state name to patch on commit.
    pub state_name: Option<String>,
    /// When editing a `StateExtra` inside Canvas Edit-State Mode, its extra ID.
    pub extra_id: Option<String>,
}

/// Whether `object_id` on `slide_id` is locked (the Lock box in Size & Position).
/// Locked objects take no inline edit — by Enter, double-click, or any
/// other entry point (BH-B7), exactly as they take no drag on the canvas.
fn inline_edit_target_locked(editor: &Editor, slide_id: &str, object_id: &str) -> bool {
    editor
        .session
        .course
        .slide(slide_id)
        .and_then(|slide| slide.object(object_id))
        .is_some_and(|(object, _)| object.locked)
}

/// Enter in-place editing for a text object, button or shape on the current slide.
pub(crate) fn start_inline_edit(editor: &mut Editor, object_id: &str) {
    let slide_id = editor.selection.slide.clone();
    if inline_edit_target_locked(editor, &slide_id, object_id)
        || crate::languages::translate_in_place(editor, object_id, None)
    {
        return;
    }
    if let Some(session) = editor.editing_custom_state().cloned()
        && session.slide_id == slide_id
        && session.object_id == object_id
        && let Some(extra_id) = session.selected_extra
    {
        start_extra_inline_edit(editor, &slide_id, object_id, &session.state_name, &extra_id);
        return;
    }
    // Double-clicking an object while one of its custom states is showing edits that
    // state's text (GitHub #33): enter Edit-State Mode for it first, so the text lands
    // in the state and the Normal text stays as it was.
    if editor.ui.editing_state.is_none()
        && !editor.ui.master_view
        && editor.selection.object.as_deref() == Some(object_id)
        && let Some(state_name) = editor.ui.preview_state.clone().filter(|s| s != "normal")
        && editor
            .session
            .course
            .slide(&slide_id)
            .and_then(|s| s.object(object_id))
            .is_some_and(|(o, _)| o.has_state(&state_name))
    {
        editor.enter_edit_state(&slide_id, object_id, &state_name);
    }
    let Some(slide) = editor.session.course.slide(&slide_id) else {
        return;
    };
    let Some((object, _)) = slide.object(object_id) else {
        return;
    };
    let state_name = editor
        .editing_custom_state()
        .filter(|s| s.slide_id == slide_id && s.object_id == object_id)
        .map(|s| s.state_name.clone());
    let state_def = state_name
        .as_deref()
        .and_then(|name| object.states.iter().find(|s| s.name == name));
    let (base_buffer, is_button, is_shape, base_runs, base_paragraphs) = match &object.kind {
        coursecraft_course::ObjectKind::Text {
            text,
            runs,
            paragraphs,
            ..
        } => {
            let plain = if runs.is_empty() {
                text.clone()
            } else {
                runs.iter().map(|r| r.text.as_str()).collect()
            };
            (plain, false, false, runs.clone(), paragraphs.clone())
        }
        coursecraft_course::ObjectKind::Button { label, .. } => {
            (label.clone(), true, false, Vec::new(), Vec::new())
        }
        coursecraft_course::ObjectKind::Shape { shape, text, .. }
            if coursecraft_course::shape_allows_text(*shape) =>
        {
            let plain = text
                .as_ref()
                .map(|t| {
                    if t.runs.is_empty() {
                        t.text.clone()
                    } else {
                        t.runs.iter().map(|r| r.text.as_str()).collect()
                    }
                })
                .unwrap_or_default();
            (
                plain,
                false,
                true,
                text.as_ref().map(|t| t.runs.clone()).unwrap_or_default(),
                text.as_ref()
                    .map(|t| t.paragraphs.clone())
                    .unwrap_or_default(),
            )
        }
        _ => return,
    };
    let (buffer, live_runs, live_paragraphs) = if let Some(st) = state_def {
        let runs = crate::states::effective_state_runs(st, &base_runs).into_owned();
        let paragraphs = st.paragraphs.clone().unwrap_or(base_paragraphs);
        let plain = if !runs.is_empty() {
            runs.iter().map(|r| r.text.as_str()).collect()
        } else if let Some(t) = &st.text {
            t.clone()
        } else {
            base_buffer
        };
        (plain, runs, paragraphs)
    } else {
        (base_buffer, base_runs, base_paragraphs)
    };
    editor.selection.set_many([object_id.to_owned()]);
    editor.ui.inline_edit = Some(InlineEdit {
        slide: slide_id,
        object: object_id.to_owned(),
        original: buffer.clone(),
        buffer,
        is_button,
        is_shape,
        cell: None,
        just_entered: true,
        live_runs,
        live_paragraphs,
        last_revision: editor.session.revision,
        state_name,
        extra_id: None,
    });
    editor.ui.inline_edit_yielded_to_panel = false;
    editor.ui.inline_edit_measured_size = None;
    editor.ui.inline_edit_live_rect = None;
}

/// Enter in-place text editing for a `StateExtra` (Text or text-bearing Shape).
pub(super) fn start_extra_inline_edit(
    editor: &mut Editor,
    slide_id: &str,
    object_id: &str,
    state_name: &str,
    extra_id: &str,
) {
    if !inline_edit_target_locked(editor, slide_id, object_id)
        && crate::languages::translate_in_place(editor, object_id, None)
    {
        return;
    }
    let Some(slide) = editor.session.course.slide(slide_id) else {
        return;
    };
    let Some((object, _)) = slide.object(object_id) else {
        return;
    };
    if object.locked {
        return;
    }
    let Some(extra) = object
        .states
        .iter()
        .find(|s| s.name == state_name)
        .and_then(|s| s.extras.iter().find(|e| e.id == extra_id))
    else {
        return;
    };
    let (buffer, is_shape, live_runs, live_paragraphs) = match &extra.kind {
        coursecraft_course::StateExtraKind::Text {
            text,
            runs,
            paragraphs,
            ..
        } => {
            let plain = if runs.is_empty() {
                text.clone()
            } else {
                runs.iter().map(|r| r.text.as_str()).collect()
            };
            (plain, false, runs.clone(), paragraphs.clone())
        }
        coursecraft_course::StateExtraKind::Shape { shape, text, .. }
            if coursecraft_course::shape_allows_text(*shape) =>
        {
            let plain = text
                .as_ref()
                .map(|t| {
                    if t.runs.is_empty() {
                        t.text.clone()
                    } else {
                        t.runs.iter().map(|r| r.text.as_str()).collect()
                    }
                })
                .unwrap_or_default();
            (
                plain,
                true,
                text.as_ref().map(|t| t.runs.clone()).unwrap_or_default(),
                text.as_ref()
                    .map(|t| t.paragraphs.clone())
                    .unwrap_or_default(),
            )
        }
        _ => return,
    };
    editor.ui.inline_edit = Some(InlineEdit {
        slide: slide_id.to_owned(),
        object: object_id.to_owned(),
        original: buffer.clone(),
        buffer,
        is_button: false,
        is_shape,
        cell: None,
        just_entered: true,
        live_runs,
        live_paragraphs,
        last_revision: editor.session.revision,
        state_name: Some(state_name.to_owned()),
        extra_id: Some(extra_id.to_owned()),
    });
    editor.ui.inline_edit_yielded_to_panel = false;
    editor.ui.inline_edit_measured_size = None;
    editor.ui.inline_edit_live_rect = None;
}

/// Whether `editor` is in Edit-State Mode on this object's own custom state.
fn editing_own_custom_state(editor: &Editor, slide_id: &str, object_id: &str) -> bool {
    editor
        .editing_custom_state()
        .is_some_and(|s| s.slide_id == slide_id && s.object_id == object_id)
}

/// Enter in-place editing of a table cell.
pub(super) fn start_table_cell_edit(
    editor: &mut Editor,
    object_id: &str,
    row: usize,
    column: usize,
) {
    let slide_id = editor.selection.slide.clone();
    if !inline_edit_target_locked(editor, &slide_id, object_id)
        && crate::languages::translate_in_place(editor, object_id, Some((row, column)))
    {
        return;
    }
    let Some(slide) = editor.session.course.slide(&slide_id) else {
        return;
    };
    let Some((object, _)) = slide.object(object_id) else {
        return;
    };
    if object.locked {
        return;
    }
    // A table's cells are shared by every state: Edit-State Mode locks them,
    // on the canvas just as in Properties.
    if editing_own_custom_state(editor, &slide_id, object_id) {
        return;
    }
    let ObjectKind::Table { rows, .. } = &object.kind else {
        return;
    };
    let Some(cell) = rows.get(row).and_then(|line| line.cells.get(column)) else {
        return;
    };
    editor.selection.set_many([object_id.to_owned()]);
    editor.ui.set_table_cell(Some((row, column)));
    let plain = if cell.runs.is_empty() {
        cell.text.clone()
    } else {
        cell.runs.iter().map(|r| r.text.as_str()).collect()
    };
    editor.ui.inline_edit = Some(InlineEdit {
        slide: slide_id,
        object: object_id.to_owned(),
        original: plain.clone(),
        buffer: plain,
        is_button: false,
        is_shape: false,
        cell: Some((row, column)),
        just_entered: true,
        live_runs: cell.runs.clone(),
        live_paragraphs: cell.paragraphs.clone(),
        last_revision: editor.session.revision,
        state_name: None,
        extra_id: None,
    });
    editor.ui.inline_edit_yielded_to_panel = false;
    editor.ui.inline_edit_measured_size = None;
    editor.ui.inline_edit_live_rect = None;
}

/// Commit the active in-place edit through the same command the inspector uses.
/// Enter edits the selected text-bearing object in place, like a double click.
/// Text fields and other modals keep their own Enter.
pub(super) fn enter_edits_selection(editor: &mut Editor, ui: &Ui) {
    if editor.ui.inline_edit.is_some()
        || editor.ui.crop_edit.is_some()
        || editor.edit_keys_blocked()
        || editor.field_had_keyboard
        || ui.ctx().egui_wants_keyboard_input()
    {
        return;
    }
    let enter =
        ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.command && !i.modifiers.ctrl);
    if enter && let Some(id) = editor.selection.object.clone() {
        start_inline_edit(editor, &id);
    }
}

/// Whether the commit closed the edit: the command ran, or its target is
/// gone/unsupported so there is nothing left to keep open. `false` means the
/// command was refused and `commit_inline_edit` restores the editor (BH-B3).
fn commit_state_extra_inline_edit(
    editor: &mut Editor,
    edit: InlineEdit,
    object: &coursecraft_course::Object,
    state_name: String,
    extra_id: String,
    measured_size: Option<(f32, f32)>,
) -> bool {
    let Some(extra) = object
        .states
        .iter()
        .find(|s| s.name == state_name)
        .and_then(|s| s.extras.iter().find(|e| e.id == extra_id))
    else {
        return true;
    };
    let live_plain: String = edit.live_runs.iter().map(|r| r.text.as_str()).collect();
    let mut updated_kind = extra.kind.clone();
    let mut pass_measured_size = false;
    match &mut updated_kind {
        coursecraft_course::StateExtraKind::Text {
            text,
            runs,
            paragraphs,
            autofit,
            point_text,
            ..
        } => {
            pass_measured_size = *point_text || *autofit == coursecraft_course::Autofit::Grow;
            if !edit.live_runs.is_empty() && live_plain == edit.buffer {
                *runs = coursecraft_course::normalize_runs(&edit.live_runs);
                *paragraphs = edit.live_paragraphs;
            } else {
                let prev_plain: String = if runs.is_empty() {
                    text.clone()
                } else {
                    runs.iter().map(|r| r.text.as_str()).collect()
                };
                if !runs.is_empty() {
                    *runs = coursecraft_course::apply_text_edit(runs, &prev_plain, &edit.buffer);
                }
                if !paragraphs.is_empty() {
                    *paragraphs =
                        coursecraft_course::align_paragraphs(&prev_plain, paragraphs, &edit.buffer);
                }
            }
            *text = edit.buffer;
        }
        coursecraft_course::StateExtraKind::Shape {
            shape, fill, text, ..
        } if coursecraft_course::shape_allows_text(*shape) => {
            let (default_style, default_autofit) =
                crate::properties::default_shape_text_style_for_default(
                    editor.session.course.editor.default_shape.as_ref(),
                    fill,
                );
            let st = text.get_or_insert_with(|| coursecraft_course::ShapeText {
                text: String::new(),
                style: default_style,
                runs: Vec::new(),
                paragraphs: Vec::new(),
                autofit: default_autofit,
            });
            if !edit.live_runs.is_empty() && live_plain == edit.buffer {
                st.runs = coursecraft_course::normalize_runs(&edit.live_runs);
                st.paragraphs = edit.live_paragraphs;
            } else {
                let prev_plain: String = if st.runs.is_empty() {
                    st.text.clone()
                } else {
                    st.runs.iter().map(|r| r.text.as_str()).collect()
                };
                if !st.runs.is_empty() {
                    st.runs =
                        coursecraft_course::apply_text_edit(&st.runs, &prev_plain, &edit.buffer);
                }
                if !st.paragraphs.is_empty() {
                    st.paragraphs = coursecraft_course::align_paragraphs(
                        &prev_plain,
                        &st.paragraphs,
                        &edit.buffer,
                    );
                }
            }
            st.text = edit.buffer;
        }
        _ => return true,
    }
    let mut params = serde_json::json!({
        "slide": edit.slide,
        "object": edit.object,
        "state": state_name,
        "extra": extra_id,
        "patch": { "kind": updated_kind },
    });
    if pass_measured_size && let Some((w, h)) = measured_size {
        params["measured_size"] = serde_json::json!({ "w": w, "h": h });
    }
    editor.run("object.state_update_extra", params).is_some()
}

/// Writes the text of an inline edit into the state `state_name` of `object`.
/// Returns whether the command ran (see `commit_state_extra_inline_edit`).
fn commit_state_inline_edit(
    editor: &mut Editor,
    edit: &InlineEdit,
    object: &coursecraft_course::Object,
    state_name: &str,
) -> bool {
    let mut patch = serde_json::json!({ "text": edit.buffer });
    let live_plain: String = edit.live_runs.iter().map(|r| r.text.as_str()).collect();
    if !edit.live_runs.is_empty() && live_plain == edit.buffer {
        patch["runs"] = serde_json::to_value(coursecraft_course::normalize_runs(&edit.live_runs))
            .unwrap_or_default();
        patch["paragraphs"] = serde_json::to_value(&edit.live_paragraphs).unwrap_or_default();
    } else {
        // Buttons included (BH-A4): a state with styled runs renders those
        // runs over `state.text`, so leaving them stale resurrects the old
        // label. `apply_text_edit` below rewrites them with the new text;
        // a button state without runs simply sends no `runs` patch.
        let state_def = object.states.iter().find(|s| s.name == state_name);
        let empty_runs: &[coursecraft_course::TextRun] = &[];
        let empty_paras: &[coursecraft_course::Paragraph] = &[];
        let (base_runs, base_paras, base_text) = match &object.kind {
            coursecraft_course::ObjectKind::Text {
                text,
                runs,
                paragraphs,
                ..
            } => (runs.as_slice(), paragraphs.as_slice(), text.as_str()),
            coursecraft_course::ObjectKind::Shape { text: Some(t), .. } => {
                (t.runs.as_slice(), t.paragraphs.as_slice(), t.text.as_str())
            }
            coursecraft_course::ObjectKind::Button { label, .. } => {
                (empty_runs, empty_paras, label.as_str())
            }
            _ => (empty_runs, empty_paras, ""),
        };
        let prev_runs = if edit.is_button {
            std::borrow::Cow::Borrowed(state_def.and_then(|s| s.runs.as_deref()).unwrap_or(&[]))
        } else {
            state_def
                .map(|s| crate::states::effective_state_runs(s, base_runs))
                .unwrap_or(std::borrow::Cow::Borrowed(base_runs))
        };
        let prev_paras = state_def
            .and_then(|s| s.paragraphs.as_deref())
            .unwrap_or(base_paras);
        let prev_plain: String = if prev_runs.is_empty() {
            state_def
                .and_then(|s| s.text.as_deref())
                .unwrap_or(base_text)
                .to_owned()
        } else {
            prev_runs.iter().map(|r| r.text.as_str()).collect()
        };
        if !prev_runs.is_empty() {
            if edit.buffer.is_empty() {
                patch["runs"] = serde_json::Value::Null;
            } else {
                patch["runs"] = serde_json::to_value(coursecraft_course::apply_text_edit(
                    &prev_runs,
                    &prev_plain,
                    &edit.buffer,
                ))
                .unwrap_or_default();
            }
        }
        if !prev_paras.is_empty() {
            patch["paragraphs"] = serde_json::to_value(coursecraft_course::align_paragraphs(
                &prev_plain,
                prev_paras,
                &edit.buffer,
            ))
            .unwrap_or_default();
        }
    }
    editor
        .run(
            "object.patch_state",
            serde_json::json!({
                "slide": edit.slide,
                "object": edit.object,
                "name": state_name,
                "patch": patch,
            }),
        )
        .is_some()
}

/// The runs and paragraphs actually stored for an inline edit's target:
/// the state's own (or the extra's) inside Edit-State Mode, else the base
/// object's or table cell's.
fn stored_inline_runs_paragraphs(
    object: &coursecraft_course::Object,
    edit: &InlineEdit,
) -> (
    Vec<coursecraft_course::TextRun>,
    Vec<coursecraft_course::Paragraph>,
) {
    if let (Some(state_name), Some(extra_id)) = (&edit.state_name, &edit.extra_id) {
        let extra = object
            .states
            .iter()
            .find(|s| s.name == *state_name)
            .and_then(|s| s.extras.iter().find(|e| e.id == *extra_id));
        return match extra.map(|e| &e.kind) {
            Some(coursecraft_course::StateExtraKind::Text {
                runs, paragraphs, ..
            }) => (runs.clone(), paragraphs.clone()),
            Some(coursecraft_course::StateExtraKind::Shape { text: Some(t), .. }) => {
                (t.runs.clone(), t.paragraphs.clone())
            }
            _ => (Vec::new(), Vec::new()),
        };
    }
    if edit.state_name.is_some() {
        if let Some((_, runs, paragraphs, _)) = state_inline_parts(object, edit) {
            return (runs, paragraphs);
        }
        // Buttons (and shapes without text) have no base runs to fall back
        // to: the state's own runs/paragraphs are the stored ones.
        let state = edit
            .state_name
            .as_deref()
            .and_then(|name| object.states.iter().find(|s| s.name == name));
        return (
            state.and_then(|s| s.runs.clone()).unwrap_or_default(),
            state.and_then(|s| s.paragraphs.clone()).unwrap_or_default(),
        );
    }
    match (&object.kind, edit.cell) {
        (
            coursecraft_course::ObjectKind::Text {
                runs, paragraphs, ..
            },
            None,
        ) => (runs.clone(), paragraphs.clone()),
        (coursecraft_course::ObjectKind::Shape { text: Some(t), .. }, None) => {
            (t.runs.clone(), t.paragraphs.clone())
        }
        (coursecraft_course::ObjectKind::Table { rows, .. }, Some((row, column))) => rows
            .get(row)
            .and_then(|line| line.cells.get(column))
            .map_or((Vec::new(), Vec::new()), |cell| {
                (cell.runs.clone(), cell.paragraphs.clone())
            }),
        _ => (Vec::new(), Vec::new()),
    }
}

/// Whether only formatting changed compares equal: live runs/paragraphs
/// mean the same as the stored ones, ignoring run splitting and trailing
/// default paragraphs.
fn inline_edit_rich_unchanged(edit: &InlineEdit, object: &coursecraft_course::Object) -> bool {
    let (stored_runs, stored_paragraphs) = stored_inline_runs_paragraphs(object, edit);
    if coursecraft_course::normalize_runs(&edit.live_runs)
        != coursecraft_course::normalize_runs(&stored_runs)
    {
        return false;
    }
    fn trimmed_len(list: &[coursecraft_course::Paragraph]) -> usize {
        let mut end = list.len();
        while end > 0 && list[end - 1] == coursecraft_course::Paragraph::default() {
            end -= 1;
        }
        end
    }
    let (live_end, stored_end) = (
        trimmed_len(&edit.live_paragraphs),
        trimmed_len(&stored_paragraphs),
    );
    live_end == stored_end && edit.live_paragraphs[..live_end] == stored_paragraphs[..stored_end]
}

/// The engine's text limit (`text.set`'s `MAX_TEXT`): an inline edit longer
/// than this cannot be saved, whatever kind it feeds (shape text committed
/// through `object.update` included, BH-B3/BH-B13's UI half).
const MAX_INLINE_TEXT_BYTES: usize = 4096;

/// Put back an inline edit whose commit was refused, so the typed text is
/// not lost: the author shortens or fixes it and clicks away again. The
/// refusal itself is already in `ui.last_error` (the status-bar toast), or
/// set by the caller for the length pre-check below.
fn restore_failed_inline_edit(
    editor: &mut Editor,
    mut edit: InlineEdit,
    measured_raw: Option<(String, (f32, f32))>,
) {
    edit.just_entered = false;
    editor.ui.inline_edit_measured_size = measured_raw;
    editor.ui.inline_edit = Some(edit);
}

pub(crate) fn commit_inline_edit(editor: &mut Editor) {
    commit_inline_edit_inner(editor);
    editor.ui.inline_edit_ime_active = false;
    editor.ui.inline_edit_ime_before.clear();
    editor.ui.inline_edit_ime_cursor_before = None;
    editor.ui.inline_edit_ime_target = None;
    super::hit_test::settle_fresh_placeholder(editor);
}

fn commit_inline_edit_inner(editor: &mut Editor) {
    let Some(edit) = editor.ui.inline_edit.take() else {
        return;
    };
    let measured_raw = editor.ui.inline_edit_measured_size.take();
    let measured_size = measured_raw.clone().and_then(|(buf, (w, h))| {
        (buf == edit.buffer && w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0)
            .then_some((w, h))
    });
    editor.ui.inline_edit_live_rect = None;
    let Some(slide) = editor.session.course.slide(&edit.slide) else {
        return;
    };
    let Some((object, _)) = slide.object(&edit.object) else {
        return;
    };
    // Same plain text is not the same edit when pending-caret formatting
    // changed the runs (type, delete, bold, retype): only skip the commit
    // when the live runs/paragraphs also match what is stored (BH-B2).
    if edit.buffer == edit.original && inline_edit_rich_unchanged(&edit, object) {
        return;
    }
    // Over the engine's text limit the save would be refused (for shape
    // text, `object.update` would even accept it and save a course other
    // commands reject). Refuse here instead, keep the editor open with the
    // typed text intact, and say so in the status bar (BH-B3).
    if edit.buffer.len() > MAX_INLINE_TEXT_BYTES {
        // Count characters, not bytes, in what the author reads: a text of
        // 4-byte characters hits the byte limit at a quarter of the count.
        let char_count = edit.buffer.chars().count().to_string();
        let message = crate::i18n::translate_with(
            "Text is too long ({count} characters, 4096 bytes maximum). Shorten the text, then click away to save it.",
            &[("count", &char_count)],
        );
        editor.ui.last_error = Some((message.clone(), editor.ui.current_time));
        editor.ui.error_history.push(message);
        restore_failed_inline_edit(editor, edit, measured_raw);
        return;
    }
    let object = object.clone();
    let restore_edit = edit.clone();
    if let Some(state_name) = edit.state_name.clone() {
        if let Some(extra_id) = edit.extra_id.clone() {
            if !commit_state_extra_inline_edit(
                editor,
                edit,
                &object,
                state_name,
                extra_id,
                measured_size,
            ) {
                restore_failed_inline_edit(editor, restore_edit, measured_raw);
            }
            return;
        }
        if !commit_state_inline_edit(editor, &edit, &object, &state_name) {
            restore_failed_inline_edit(editor, restore_edit, measured_raw);
        }
        return;
    }
    match &object.kind {
        coursecraft_course::ObjectKind::Text {
            point_text,
            autofit,
            ..
        } => {
            // A just-placed text box left blank (or only whitespace) is
            // discarded by `settle_fresh_placeholder` with no undo step, so
            // saving the whitespace would only leave a stray undo step.
            if edit.buffer.trim().is_empty()
                && editor
                    .ui
                    .fresh_placeholder
                    .as_ref()
                    .is_some_and(|(s, o, _)| s == &edit.slide && o == &edit.object)
            {
                return;
            }
            let mut params = serde_json::json!({
                "slide": edit.slide,
                "object": edit.object,
                "text": edit.buffer,
            });
            let live_plain: String = edit.live_runs.iter().map(|r| r.text.as_str()).collect();
            if !edit.live_runs.is_empty() && live_plain == edit.buffer {
                params["runs"] = serde_json::to_value(&edit.live_runs).unwrap_or_default();
                params["paragraphs"] =
                    serde_json::to_value(&edit.live_paragraphs).unwrap_or_default();
            }
            if (*point_text || *autofit == coursecraft_course::Autofit::Grow)
                && let Some((w, h)) = measured_size
            {
                params["measured_size"] = serde_json::json!({ "w": w, "h": h });
            }
            if editor.run("text.set", params).is_none() {
                restore_failed_inline_edit(editor, restore_edit, measured_raw);
            }
        }
        coursecraft_course::ObjectKind::Button { .. } => {
            if editor
                .run(
                    "text.set",
                    serde_json::json!({
                        "slide": edit.slide,
                        "object": edit.object,
                        "text": edit.buffer,
                    }),
                )
                .is_none()
            {
                restore_failed_inline_edit(editor, restore_edit, measured_raw);
            }
        }
        coursecraft_course::ObjectKind::Shape {
            shape,
            fill,
            fill_style,
            outline,
            text,
            adjust,
            reflection,
            soft_edge,
            effect_3d,
        } if coursecraft_course::shape_allows_text(*shape) => {
            let shape_text = match text {
                Some(text) => {
                    let live_plain: String =
                        edit.live_runs.iter().map(|r| r.text.as_str()).collect();
                    let (runs, paragraphs) =
                        if !edit.live_runs.is_empty() && live_plain == edit.buffer {
                            (
                                coursecraft_course::normalize_runs(&edit.live_runs),
                                edit.live_paragraphs.clone(),
                            )
                        } else {
                            let old_plain: String = if text.runs.is_empty() {
                                text.text.clone()
                            } else {
                                text.runs.iter().map(|run| run.text.as_str()).collect()
                            };
                            (
                                coursecraft_course::apply_text_edit(
                                    &text.runs,
                                    &old_plain,
                                    &edit.buffer,
                                ),
                                coursecraft_course::align_paragraphs(
                                    &old_plain,
                                    &text.paragraphs,
                                    &edit.buffer,
                                ),
                            )
                        };
                    coursecraft_course::ShapeText {
                        text: edit.buffer.clone(),
                        style: text.style.clone(),
                        runs,
                        paragraphs,
                        autofit: text.autofit,
                    }
                }
                None => {
                    let (style, autofit) = crate::properties::default_shape_text_style_for_default(
                        editor.session.course.editor.default_shape.as_ref(),
                        fill,
                    );
                    coursecraft_course::ShapeText {
                        text: edit.buffer.clone(),
                        style,
                        runs: Vec::new(),
                        paragraphs: Vec::new(),
                        autofit,
                    }
                }
            };
            let kind = coursecraft_course::ObjectKind::Shape {
                shape: *shape,
                fill: fill.clone(),
                fill_style: fill_style.clone(),
                outline: outline.clone(),
                text: Some(shape_text),
                adjust: adjust.clone(),
                reflection: reflection.clone(),
                soft_edge: *soft_edge,
                effect_3d: effect_3d.clone(),
            };
            let committed = match serde_json::to_value(kind) {
                Ok(kind) => editor
                    .run(
                        "object.update",
                        serde_json::json!({
                            "slide": edit.slide,
                            "object": edit.object,
                            "kind": kind,
                        }),
                    )
                    .is_some(),
                Err(_) => false,
            };
            if !committed {
                restore_failed_inline_edit(editor, restore_edit, measured_raw);
            }
        }
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            // An edit begun before Edit-State Mode must not land on the base
            // table's cells either.
            if editing_own_custom_state(editor, &edit.slide, &edit.object) {
                return;
            }
            let Some((row, column)) = edit.cell else {
                return;
            };
            let Some(cell) = rows.get(row).and_then(|line| line.cells.get(column)) else {
                return;
            };
            let live_plain: String = edit.live_runs.iter().map(|r| r.text.as_str()).collect();
            let (runs, paragraphs) = if !edit.live_runs.is_empty() && live_plain == edit.buffer {
                (
                    coursecraft_course::normalize_runs(&edit.live_runs),
                    edit.live_paragraphs.clone(),
                )
            } else {
                let old_plain = if cell.runs.is_empty() {
                    cell.text.clone()
                } else {
                    cell.runs.iter().map(|run| run.text.as_str()).collect()
                };
                (
                    coursecraft_course::apply_text_edit(&cell.runs, &old_plain, &edit.buffer),
                    coursecraft_course::align_paragraphs(
                        &old_plain,
                        &cell.paragraphs,
                        &edit.buffer,
                    ),
                )
            };
            if editor
                .run(
                    "table.set_cell",
                    serde_json::json!({
                        "slide": edit.slide,
                        "object": edit.object,
                        "row": row,
                        "column": column,
                        "text": edit.buffer,
                        "runs": runs,
                        "paragraphs": paragraphs,
                    }),
                )
                .is_none()
            {
                restore_failed_inline_edit(editor, restore_edit, measured_raw);
            }
        }
        _ => {}
    }
}

fn cancel_inline_edit(editor: &mut Editor) {
    editor.ui.inline_edit = None;
    editor.ui.inline_edit_measured_size = None;
    editor.ui.inline_edit_live_rect = None;
    editor.ui.inline_edit_ime_active = false;
    editor.ui.inline_edit_ime_before.clear();
    editor.ui.inline_edit_ime_cursor_before = None;
    editor.ui.inline_edit_ime_target = None;
}

/// Track IME composition from this frame's events so Escape can cancel the
/// composition instead of committing its unfinished pre-edit text. The
/// buffer and caret before the composition started are remembered for
/// that cancel: restoring only the buffer would leave egui's selection
/// covering the removed pre-edit text, and the next typed character
/// would replace real text.
fn update_inline_edit_ime(editor: &mut Editor, ui: &Ui, edit: &InlineEdit) -> Option<usize> {
    let target = (edit.slide.clone(), edit.object.clone());
    if editor.ui.inline_edit_ime_target.as_ref() != Some(&target) {
        editor.ui.inline_edit_ime_active = false;
        editor.ui.inline_edit_ime_before.clear();
        editor.ui.inline_edit_ime_cursor_before = None;
        editor.ui.inline_edit_ime_target = Some(target);
    }
    ui.input(|i| {
        let mut start = None;
        for (index, event) in i.events.iter().enumerate() {
            match event {
                egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) if !text.is_empty() => {
                    if !editor.ui.inline_edit_ime_active {
                        editor.ui.inline_edit_ime_active = true;
                        start = Some(index);
                    }
                }
                egui::Event::Ime(egui::ImeEvent::Preedit { .. } | egui::ImeEvent::Commit(_)) => {
                    editor.ui.inline_edit_ime_active = false;
                    editor.ui.inline_edit_ime_before.clear();
                    editor.ui.inline_edit_ime_cursor_before = None;
                    start = None;
                }
                _ => {}
            }
        }
        start
    })
}

#[cfg(test)]
pub(crate) fn inline_button_label_color_for_test(
    object: &coursecraft_course::Object,
) -> Option<String> {
    inline_edit_text_props(object, None, None, None, None, None).map(|props| props.style.color.0)
}

#[cfg(test)]
pub(crate) fn inline_button_style_for_test(
    object: &coursecraft_course::Object,
    state_name: Option<&str>,
) -> Option<(
    coursecraft_course::TextStyle,
    Option<coursecraft_course::TextInsets>,
)> {
    inline_edit_text_props(object, None, state_name, None, None, None)
        .map(|props| (props.style, props.insets))
}

/// Measure the fitted slide-space `(w, h)` of unwrapped point text using egui's
/// active font layout plus point-text padding and insets.
pub(super) fn measure_point_text_box_size(
    ctx: &egui::Context,
    text: &str,
    style: &coursecraft_course::TextStyle,
    runs: &[coursecraft_course::TextRun],
    paragraphs: &[coursecraft_course::Paragraph],
    theme_font: &coursecraft_course::Theme,
) -> (f32, f32) {
    let text_color = coursecraft_render::parse_color(&style.color)
        .unwrap_or_else(|| coursecraft_render::palette(ctx).text);
    let probe_text = if text.is_empty() { " " } else { text };
    let probe_runs: &[coursecraft_course::TextRun] = if text.is_empty() { &[] } else { runs };
    let resolved = coursecraft_render::resolve_text_runs(
        probe_text,
        style,
        probe_runs,
        None,
        text_color,
        text_color,
        Some(theme_font),
    );
    let probe = Rect::from_min_size(
        pos2(0.0, 0.0),
        vec2(
            coursecraft_media::text_metrics::POINT_TEXT_MAX_DIM,
            coursecraft_media::text_metrics::POINT_TEXT_MAX_DIM,
        ),
    );
    let layout = if style.direction == coursecraft_course::TextDirection::Stacked {
        coursecraft_render::layout_stacked_text
    } else {
        coursecraft_render::layout_text_with_wrap
    };
    let laid = layout(
        ctx,
        probe,
        1.0,
        &resolved,
        paragraphs,
        coursecraft_course::Align::Left,
        coursecraft_course::VAlign::Top,
        coursecraft_course::Autofit::None,
        false,
    );
    let content_w = if text.is_empty() { 0.0 } else { laid.width };
    let content_h = laid.height;
    let insets = style.insets.map_or(
        coursecraft_media::text_metrics::TextBoxInsets::ZERO,
        |ins| coursecraft_media::text_metrics::TextBoxInsets {
            left: ins.left,
            top: ins.top,
            right: ins.right,
            bottom: ins.bottom,
        },
    );
    let vertical = matches!(
        style.direction,
        coursecraft_course::TextDirection::Vertical
            | coursecraft_course::TextDirection::Vertical270
    );
    coursecraft_media::text_metrics::point_text_box_size(content_w, content_h, insets, vertical)
}

/// Anchor a refitted point-text box relative to `base` according to `align` and
/// `valign`, matching `coursecraft_engine`'s `fit_point_text_frame`.
fn anchor_point_text_rect(
    base: Rect,
    new_w: f32,
    new_h: f32,
    align: coursecraft_course::Align,
    valign: coursecraft_course::VAlign,
) -> Rect {
    let old_x = if base.min.x.is_finite() {
        base.min.x
    } else {
        0.0
    };
    let old_y = if base.min.y.is_finite() {
        base.min.y
    } else {
        0.0
    };
    let old_w = if base.width().is_finite() && base.width() > 0.0 {
        base.width()
    } else {
        new_w
    };
    let old_h = if base.height().is_finite() && base.height() > 0.0 {
        base.height()
    } else {
        new_h
    };
    let x = match align {
        coursecraft_course::Align::Left | coursecraft_course::Align::Justify => old_x,
        coursecraft_course::Align::Center => old_x + (old_w - new_w) * 0.5,
        coursecraft_course::Align::Right => old_x + (old_w - new_w),
    };
    let y = match valign {
        coursecraft_course::VAlign::Top => old_y,
        coursecraft_course::VAlign::Middle => old_y + (old_h - new_h) * 0.5,
        coursecraft_course::VAlign::Bottom => old_y + (old_h - new_h),
    };
    let fx = if x.is_finite() { x.round() } else { 0.0 };
    let fy = if y.is_finite() { y.round() } else { 0.0 };
    let fw = new_w
        .round()
        .clamp(1.0, coursecraft_media::text_metrics::POINT_TEXT_MAX_DIM);
    let fh = new_h
        .round()
        .clamp(1.0, coursecraft_media::text_metrics::POINT_TEXT_MAX_DIM);
    Rect::from_min_size(pos2(fx, fy), vec2(fw, fh))
}

/// Measure the fitted slide-space height of wrapped `Autofit::Grow` text using
/// egui's active font layout at the fixed box width (minus horizontal insets),
/// plus vertical padding and insets. Never smaller than one line.
fn measure_grow_text_box_height(
    ctx: &egui::Context,
    text: &str,
    style: &coursecraft_course::TextStyle,
    runs: &[coursecraft_course::TextRun],
    paragraphs: &[coursecraft_course::Paragraph],
    theme_font: &coursecraft_course::Theme,
    box_width: f32,
) -> f32 {
    let text_color = coursecraft_render::parse_color(&style.color)
        .unwrap_or_else(|| coursecraft_render::palette(ctx).text);
    let probe_text = if text.is_empty() { " " } else { text };
    let probe_runs: &[coursecraft_course::TextRun] = if text.is_empty() { &[] } else { runs };
    let resolved = coursecraft_render::resolve_text_runs(
        probe_text,
        style,
        probe_runs,
        None,
        text_color,
        text_color,
        Some(theme_font),
    );
    let box_w = if box_width.is_finite() && box_width > 0.0 {
        box_width.clamp(1.0, coursecraft_media::text_metrics::POINT_TEXT_MAX_DIM)
    } else {
        coursecraft_media::text_metrics::POINT_TEXT_MIN_W
    };
    let insets = style.insets.map_or(
        coursecraft_media::text_metrics::TextBoxInsets::ZERO,
        |ins| coursecraft_media::text_metrics::TextBoxInsets {
            left: ins.left,
            top: ins.top,
            right: ins.right,
            bottom: ins.bottom,
        },
    );
    let left_ins = if insets.left.is_finite() {
        insets.left.max(0.0).min(box_w * 0.45)
    } else {
        0.0
    };
    let right_ins = if insets.right.is_finite() {
        insets.right.max(0.0).min(box_w * 0.45)
    } else {
        0.0
    };
    let inner_w = (box_w - left_ins - right_ins).max(1.0);
    let probe = Rect::from_min_size(
        pos2(0.0, 0.0),
        vec2(inner_w, coursecraft_media::text_metrics::POINT_TEXT_MAX_DIM),
    );
    let laid = coursecraft_render::layout_text_with_wrap(
        ctx,
        probe,
        1.0,
        &resolved,
        paragraphs,
        style.align,
        coursecraft_course::VAlign::Top,
        coursecraft_course::Autofit::None,
        style.wrap,
    );
    coursecraft_media::text_metrics::grow_text_box_height(laid.height, insets)
}

/// Anchor a refitted `Autofit::Grow` box vertically relative to `base`
/// according to `valign`, keeping `x` and `width` fixed. Matches
/// `coursecraft_engine`'s `fit_grow_text_frame`.
fn anchor_grow_text_rect(base: Rect, new_h: f32, valign: coursecraft_course::VAlign) -> Rect {
    let old_x = if base.min.x.is_finite() {
        base.min.x
    } else {
        0.0
    };
    let old_y = if base.min.y.is_finite() {
        base.min.y
    } else {
        0.0
    };
    let old_w = if base.width().is_finite() && base.width() > 0.0 {
        base.width()
    } else {
        coursecraft_media::text_metrics::POINT_TEXT_MIN_W
    };
    let old_h = if base.height().is_finite() && base.height() > 0.0 {
        base.height()
    } else {
        new_h
    };
    let y = match valign {
        coursecraft_course::VAlign::Top => old_y,
        coursecraft_course::VAlign::Middle => old_y + (old_h - new_h) * 0.5,
        coursecraft_course::VAlign::Bottom => old_y + (old_h - new_h),
    };
    let fy = if y.is_finite() { y.round() } else { 0.0 };
    let fh = new_h
        .round()
        .clamp(1.0, coursecraft_media::text_metrics::POINT_TEXT_MAX_DIM);
    Rect::from_min_size(pos2(old_x, fy), vec2(old_w, fh))
}

/// Compute live `(slide_rect, measured_size)` for an actively edited point-text
/// or `Autofit::Grow` text box. Returns `None` for fixed-size (`None`/`Shrink`)
/// boxes, shapes, buttons, and table cells.
#[allow(clippy::too_many_arguments)]
fn inline_edit_live_bounds_for(
    ctx: &egui::Context,
    base_slide_rect: Rect,
    text: &str,
    original: &str,
    style: &coursecraft_course::TextStyle,
    runs: &[coursecraft_course::TextRun],
    paragraphs: &[coursecraft_course::Paragraph],
    theme_font: &coursecraft_course::Theme,
    point_text: bool,
    grow_text: bool,
) -> Option<(Rect, (f32, f32))> {
    // Stacked text goes on in more columns, so its box does not grow with it.
    let grow_text = grow_text && style.direction != coursecraft_course::TextDirection::Stacked;
    if !point_text && !grow_text {
        return None;
    }
    // Measuring lays the text out; the same inputs come in on every frame, so
    // measure only when the text, its style or the box changes.
    let key = inline_bounds_key(
        ctx.pixels_per_point(),
        base_slide_rect,
        text,
        text == original,
        style,
        runs,
        paragraphs,
        theme_font,
        point_text,
        grow_text,
    );
    let cache_id = egui::Id::unique("coursecraft_inline_bounds_cache");
    let hit = ctx.data(|d| {
        d.get_temp::<InlineBoundsCache>(cache_id)
            .and_then(|cache| cache.0.iter().find(|(k, _)| *k == key).map(|(_, v)| *v))
    });
    if let Some(hit) = hit {
        return Some(hit);
    }
    INLINE_MEASURES.with(|count| count.set(count.get() + 1));
    let value = measure_inline_edit_live_bounds(
        ctx,
        base_slide_rect,
        text,
        original,
        style,
        runs,
        paragraphs,
        theme_font,
        point_text,
        grow_text,
    )?;
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<InlineBoundsCache>(cache_id);
        cache.0.retain(|(k, _)| *k != key);
        cache.0.push((key, value));
        // The frame measures the box at most a few ways (stored text, typed
        // text), so a short list is enough.
        if cache.0.len() > 6 {
            cache.0.remove(0);
        }
    });
    Some(value)
}

/// Recent in-place text box measurements, keyed by [`inline_bounds_key`].
#[derive(Clone, Default)]
struct InlineBoundsCache(Vec<(u64, InlineBounds)>);

/// The live frame of an in-place text box and its measured size.
type InlineBounds = (Rect, (f32, f32));

thread_local! {
    /// How many times the in-place text box was really measured (not served
    /// from the cache) on this thread. Tests read it.
    static INLINE_MEASURES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Number of real in-place text box measurements on this thread so far.
#[cfg(test)]
pub(crate) fn inline_measure_count() -> usize {
    INLINE_MEASURES.with(std::cell::Cell::get)
}

/// A `fmt::Write` that feeds a hasher, to hash a value through `Debug`
/// without building the string.
struct HashWriter(std::collections::hash_map::DefaultHasher);

impl std::fmt::Write for HashWriter {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        std::hash::Hasher::write(&mut self.0, text.as_bytes());
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn inline_bounds_key(
    pixels_per_point: f32,
    base_slide_rect: Rect,
    text: &str,
    unchanged: bool,
    style: &coursecraft_course::TextStyle,
    runs: &[coursecraft_course::TextRun],
    paragraphs: &[coursecraft_course::Paragraph],
    theme_font: &coursecraft_course::Theme,
    point_text: bool,
    grow_text: bool,
) -> u64 {
    use std::fmt::Write as _;
    use std::hash::{Hash, Hasher};
    let mut writer = HashWriter(std::collections::hash_map::DefaultHasher::new());
    pixels_per_point.to_bits().hash(&mut writer.0);
    text.hash(&mut writer.0);
    unchanged.hash(&mut writer.0);
    theme_font.font.hash(&mut writer.0);
    theme_font.font_weight.hash(&mut writer.0);
    theme_font.heading_font.hash(&mut writer.0);
    theme_font.heading_font_weight.hash(&mut writer.0);
    point_text.hash(&mut writer.0);
    grow_text.hash(&mut writer.0);
    for value in [
        base_slide_rect.min.x,
        base_slide_rect.min.y,
        base_slide_rect.max.x,
        base_slide_rect.max.y,
    ] {
        value.to_bits().hash(&mut writer.0);
    }
    // Writing into a hasher cannot fail.
    let _ = write!(writer, "{style:?}|{runs:?}|{paragraphs:?}");
    writer.0.finish()
}

#[allow(clippy::too_many_arguments)]
fn measure_inline_edit_live_bounds(
    ctx: &egui::Context,
    base_slide_rect: Rect,
    text: &str,
    original: &str,
    style: &coursecraft_course::TextStyle,
    runs: &[coursecraft_course::TextRun],
    paragraphs: &[coursecraft_course::Paragraph],
    theme_font: &coursecraft_course::Theme,
    point_text: bool,
    grow_text: bool,
) -> Option<(Rect, (f32, f32))> {
    if point_text {
        let (fitted_w, fitted_h) =
            measure_point_text_box_size(ctx, text, style, runs, paragraphs, theme_font);
        let live_rect = anchor_point_text_rect(
            base_slide_rect,
            fitted_w,
            fitted_h,
            style.align,
            style.valign,
        );
        Some((live_rect, (fitted_w, fitted_h)))
    } else if grow_text {
        let fitted_h = measure_grow_text_box_height(
            ctx,
            text,
            style,
            runs,
            paragraphs,
            theme_font,
            base_slide_rect.width(),
        );
        // Before the author types or deletes anything (e.g. immediately after
        // dragging out a taller area text box), preserve the dragged height
        // while still expanding if the existing text overflows.
        let display_h = if text == original {
            fitted_h.max(base_slide_rect.height())
        } else {
            fitted_h
        };
        let live_rect = anchor_grow_text_rect(base_slide_rect, display_h, style.valign);
        Some((live_rect, (live_rect.width(), display_h)))
    } else {
        None
    }
}

/// Keep `inline_edit_live_rect` current BEFORE painting the slide and selection
/// handles, so entry frames and external style/text changes never lag by a frame.
pub(super) fn sync_inline_edit_live_rect_before_paint(editor: &mut Editor, ctx: &egui::Context) {
    let Some(edit) = editor.ui.inline_edit.as_ref() else {
        editor.ui.inline_edit_live_rect = None;
        return;
    };
    if edit.slide != editor.selection.slide {
        return;
    }
    let Some(slide) = editor.session.course.slide(&edit.slide) else {
        return;
    };
    let Some((object, _)) = slide.object(&edit.object) else {
        return;
    };
    let Some(base_slide_rect) = inline_edit_slide_rect(object, edit) else {
        return;
    };
    let slide_bg = coursecraft_course::effective_slide_background(
        slide.background.as_ref(),
        Some(&editor.session.course.theme.background),
    );
    let Some(props) = inline_edit_text_props(
        object,
        edit.cell,
        edit.state_name.as_deref(),
        edit.extra_id.as_deref(),
        slide_bg,
        editor.session.course.editor.default_shape.as_ref(),
    ) else {
        return;
    };
    if !props.point_text && !props.grow_text {
        editor.ui.inline_edit_live_rect = None;
        return;
    }
    let (synced_runs, synced_paragraphs, _) =
        sync_inline_edit_runs(object, edit, editor.session.revision);
    let theme_font = &editor.session.course.theme;
    if let Some((live_rect, measured)) = inline_edit_live_bounds_for(
        ctx,
        base_slide_rect,
        &edit.buffer,
        &edit.original,
        &props.style,
        &synced_runs,
        &synced_paragraphs,
        theme_font,
        props.point_text,
        props.grow_text,
    ) {
        editor.ui.inline_edit_live_rect = Some(live_rect);
        editor.ui.inline_edit_measured_size = Some((edit.buffer.clone(), measured));
    }
}

/// Substitute `inline_edit_live_rect` into the edited object's `DrawItem` so
/// painted text-box borders/outlines, selection outlines, and all 8 resize
/// handles stay locked to the live bounds every frame.
pub(super) fn apply_inline_edit_live_rect(
    editor: &Editor,
    items: &[DrawItem],
) -> Option<Vec<DrawItem>> {
    let live_rect = editor.ui.inline_edit_live_rect?;
    let edit = editor.ui.inline_edit.as_ref()?;
    if edit.cell.is_some() {
        return None;
    }
    let editing_extra = edit.extra_id.is_some();
    let expected_base = if editing_extra {
        editor
            .session
            .course
            .slide(&edit.slide)
            .and_then(|s| s.object(&edit.object))
            .and_then(|(obj, _)| inline_edit_slide_rect(obj, edit))
    } else {
        None
    };
    let mut updated = items.to_vec();
    let mut changed = false;
    for item in &mut updated {
        if item.is_state_extra != editing_extra {
            continue;
        }
        if !matches!(&item.hit, Hit::Object(id) if id == &edit.object) {
            continue;
        }
        if let Some(base) = expected_base {
            let same_extra = (item.rect.min - base.min).length() <= 1.0
                && (item.rect.max - base.max).length() <= 1.0;
            if !same_extra {
                continue;
            }
        }
        item.rect = live_rect;
        changed = true;
    }
    changed.then_some(updated)
}

fn align_for(align: coursecraft_course::Align) -> egui::Align {
    match align {
        coursecraft_course::Align::Left | coursecraft_course::Align::Justify => egui::Align::LEFT,
        coursecraft_course::Align::Center => egui::Align::Center,
        coursecraft_course::Align::Right => egui::Align::RIGHT,
    }
}

fn valign_for(valign: coursecraft_course::VAlign) -> egui::Align {
    match valign {
        coursecraft_course::VAlign::Top => egui::Align::TOP,
        coursecraft_course::VAlign::Middle => egui::Align::Center,
        coursecraft_course::VAlign::Bottom => egui::Align::BOTTOM,
    }
}

/// Frame for the in-place editor: no fill, so the object shows through, with a
/// thin accent outline around the editable area.
pub(crate) fn inline_edit_frame(accent: Color32) -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, accent))
        .corner_radius(CornerRadius::same(coursecraft_render::RADIUS_SM as u8))
}

/// Text-editing visuals for the in-place editor. The caret and selected text use
/// the object's own colour so they stay visible on light and dark slides.
pub(crate) fn inline_edit_visuals(
    mut visuals: egui::Visuals,
    text_color: Color32,
    accent: Color32,
) -> egui::Visuals {
    visuals.text_cursor.stroke = Stroke::new(2.0, text_color);
    visuals.selection = egui::style::Selection {
        bg_fill: Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 140),
        stroke: Stroke::new(1.0, text_color),
    };
    visuals
}

pub(super) fn hide_edited_text(items: &mut [DrawItem], edit: &InlineEdit) {
    let editing_extra = edit.extra_id.is_some();
    for item in items {
        if item.is_state_extra != editing_extra
            || !matches!(&item.hit, Hit::Object(id) if id == &edit.object)
        {
            continue;
        }
        match (&mut item.visual, edit.cell) {
            (Visual::Text { runs, .. }, None) => runs.clear(),
            // Clear the runs too (BH-A4): a styled button state renders them
            // over the label, so clearing only the label leaves the old
            // styled text drawn behind the inline editor.
            (Visual::Button { label, runs, .. }, None) => {
                label.clear();
                runs.clear();
            }
            (
                Visual::Shape {
                    text: Some(text), ..
                },
                None,
            ) => text.runs.clear(),
            (Visual::Table(table), Some((row, column))) => {
                if let Some(cell) = table
                    .rows
                    .get_mut(row)
                    .and_then(|line| line.cells.get_mut(column))
                {
                    cell.text.runs.clear();
                }
            }
            _ => {}
        }
    }
}

/// Styles the selected characters of an inline edit inside a state and writes the state.
fn apply_state_inline_style(
    editor: &mut Editor,
    edit: &InlineEdit,
    buffer: &str,
    char_range: (usize, usize),
    patch: &coursecraft_course::TextRunPatch,
    style: &coursecraft_course::TextStyle,
) {
    let typed = if buffer == edit.buffer {
        edit.live_runs.clone()
    } else {
        coursecraft_course::apply_text_edit(&edit.live_runs, &edit.buffer, buffer)
    };
    let mut next = edit.clone();
    next.live_runs = coursecraft_course::apply_style_to_range_with_base(
        &typed,
        buffer,
        char_range,
        patch,
        Some(style),
    );
    next.live_paragraphs =
        coursecraft_course::align_paragraphs(&edit.buffer, &edit.live_paragraphs, buffer);
    next.buffer = buffer.to_owned();
    let Some(object) = editor
        .session
        .course
        .slide(&edit.slide)
        .and_then(|slide| slide.object(&edit.object))
        .map(|(obj, _)| obj.clone())
    else {
        return;
    };
    let Some(state_name) = edit.state_name.clone() else {
        return;
    };
    let committed = match edit.extra_id.clone() {
        Some(extra_id) => commit_state_extra_inline_edit(
            editor,
            next.clone(),
            &object,
            state_name,
            extra_id,
            None,
        ),
        None => commit_state_inline_edit(editor, &next, &object, &state_name),
    };
    if let Some(live) = editor.ui.inline_edit.as_mut() {
        // Only a commit that ran may mark the text as saved; a refused one
        // keeps the old `original` so closing the editor retries it (BH-B3).
        if committed {
            live.original = next.buffer.clone();
        }
        live.buffer = next.buffer;
        live.live_runs = next.live_runs;
        live.live_paragraphs = next.live_paragraphs;
    }
}

/// Draw the in-place editor over the object's frame and commit or cancel it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_inline_edit_style_shortcut(
    editor: &mut Editor,
    edit: &InlineEdit,
    buffer: &str,
    cursor_range: Option<egui::text::CCursorRange>,
    toggle_bold: bool,
    toggle_italic: bool,
    toggle_underline: bool,
) {
    let Some(cr) = cursor_range else {
        return;
    };
    let sorted = cr.as_sorted_char_range();
    let is_selection = !cr.is_empty() && sorted.start.0 != sorted.end.0;
    let char_range = (sorted.start.0, sorted.end.0);
    // Inside a state the text, runs and style are the state's own, and nothing may reach the
    // base object (`N85`).
    let state_parts = editor
        .session
        .course
        .slide(&edit.slide)
        .and_then(|slide| slide.object(&edit.object))
        .and_then(|(obj, _)| state_inline_parts(obj, edit));
    if edit.state_name.is_some() && state_parts.is_none() {
        return;
    }
    let eff = editor
        .session
        .course
        .slide(&edit.slide)
        .and_then(|slide| slide.object(&edit.object))
        .and_then(|(obj, _)| match (&obj.kind, edit.cell) {
            _ if state_parts.is_some() => state_parts.as_ref().map(|(_, _, _, style)| {
                if is_selection {
                    crate::properties::style_for_range(&edit.live_runs, style, char_range)
                } else {
                    crate::properties::style_at_cursor(&edit.live_runs, style, char_range.0)
                }
            }),
            (coursecraft_course::ObjectKind::Text { style, .. }, None) => Some(if is_selection {
                crate::properties::style_for_range(&edit.live_runs, style, char_range)
            } else {
                crate::properties::style_at_cursor(&edit.live_runs, style, char_range.0)
            }),
            (coursecraft_course::ObjectKind::Shape { fill, text, .. }, None) => {
                let fallback = crate::properties::default_shape_text_style_for_default(
                    editor.session.course.editor.default_shape.as_ref(),
                    fill,
                )
                .0;
                let style = text.as_ref().map_or(&fallback, |t| &t.style);
                Some(if is_selection {
                    crate::properties::style_for_range(&edit.live_runs, style, char_range)
                } else {
                    crate::properties::style_at_cursor(&edit.live_runs, style, char_range.0)
                })
            }
            (coursecraft_course::ObjectKind::Table { rows, .. }, Some((row, col))) => {
                rows.get(row).and_then(|r| r.cells.get(col)).map(|cell| {
                    if is_selection {
                        crate::properties::style_for_range(&edit.live_runs, &cell.style, char_range)
                    } else {
                        crate::properties::style_at_cursor(
                            &edit.live_runs,
                            &cell.style,
                            char_range.0,
                        )
                    }
                })
            }
            _ => None,
        });
    let Some((mut eff_bold, mut eff_italic, mut eff_underline, _, _)) = eff else {
        return;
    };
    if !is_selection {
        let caret = char_range.0;
        let matches_pending = editor
            .ui
            .properties
            .pending_caret_style
            .as_ref()
            .is_some_and(|p| {
                p.slide == edit.slide
                    && p.object == edit.object
                    && p.cell == edit.cell
                    && p.cursor == caret
            });
        if matches_pending && let Some(pending) = &editor.ui.properties.pending_caret_style {
            if let Some(b) = pending.patch.bold {
                eff_bold = b;
            }
            if let Some(it) = pending.patch.italic {
                eff_italic = it;
            }
            if let Some(u) = pending.patch.underline {
                eff_underline = u;
            }
        }
        if !matches_pending {
            // A pending style of another caret or object must not carry over.
            editor.ui.properties.pending_caret_style = None;
        }
        let entry = editor
            .ui
            .properties
            .pending_caret_style
            .get_or_insert_with(|| crate::properties::PendingCaretStyle {
                slide: edit.slide.clone(),
                object: edit.object.clone(),
                cell: edit.cell,
                cursor: caret,
                patch: coursecraft_course::TextRunPatch::default(),
            });
        entry.slide = edit.slide.clone();
        entry.object = edit.object.clone();
        entry.cell = edit.cell;
        entry.cursor = caret;
        if toggle_bold {
            entry.patch.bold = Some(!eff_bold);
        }
        if toggle_italic {
            entry.patch.italic = Some(!eff_italic);
        }
        if toggle_underline {
            entry.patch.underline = Some(!eff_underline);
        }
        return;
    }
    if let Some((_, _, _, style)) = &state_parts {
        let patch = coursecraft_course::TextRunPatch {
            bold: toggle_bold.then_some(!eff_bold),
            italic: toggle_italic.then_some(!eff_italic),
            underline: toggle_underline.then_some(!eff_underline),
            ..coursecraft_course::TextRunPatch::default()
        };
        apply_state_inline_style(editor, edit, buffer, char_range, &patch, style);
        return;
    }
    let mut params = serde_json::json!({
        "slide": edit.slide,
        "object": edit.object,
        "start": char_range.0,
        "end": char_range.1,
    });
    if let Some((row, col)) = edit.cell {
        params["row"] = serde_json::json!(row);
        params["column"] = serde_json::json!(col);
    }
    if toggle_bold {
        params["bold"] = serde_json::json!(!eff_bold);
    }
    if toggle_italic {
        params["italic"] = serde_json::json!(!eff_italic);
    }
    if toggle_underline {
        params["underline"] = serde_json::json!(!eff_underline);
    }
    if buffer != edit.original {
        let mut text_params = serde_json::json!({
            "slide": edit.slide,
            "object": edit.object,
            "text": buffer,
        });
        if let Some((row, col)) = edit.cell {
            text_params["row"] = serde_json::json!(row);
            text_params["column"] = serde_json::json!(col);
        }
        // Carry the live runs/paragraphs like `commit_inline_edit` does, or
        // this flush rebuilds runs from the stored text and drops
        // pending-caret formatting (BH-B1). The live edit in the editor is
        // current; the `edit` snapshot predates this frame's typing.
        if !edit.is_button
            && let Some(live) = editor.ui.inline_edit.as_ref().filter(|live| {
                live.slide == edit.slide
                    && live.object == edit.object
                    && live.cell == edit.cell
                    && live.buffer == buffer
            })
        {
            let live_plain: String = live.live_runs.iter().map(|r| r.text.as_str()).collect();
            if !live.live_runs.is_empty() && live_plain == buffer {
                text_params["runs"] = serde_json::to_value(&live.live_runs).unwrap_or_default();
                text_params["paragraphs"] =
                    serde_json::to_value(&live.live_paragraphs).unwrap_or_default();
            }
        }
        if editor
            .run_batch(&[
                ("text.set".to_owned(), text_params),
                ("text.style_range".to_owned(), params),
            ])
            .is_some()
            && let Some(state) = editor.ui.inline_edit.as_mut()
        {
            state.original = buffer.to_owned();
        }
    } else {
        editor.run("text.style_range", params);
    }
}

fn update_inline_edit_panel_yield(
    editor: &mut Editor,
    ui: &Ui,
    rect: Rect,
    panel_right: f32,
) -> bool {
    let press_pos = ui.input(|i| {
        i.pointer
            .primary_pressed()
            .then(|| i.pointer.interact_pos())
            .flatten()
    });
    let in_popup = press_pos.is_some_and(|p| {
        ui.ctx().layer_id_at(p).is_some_and(|layer| {
            matches!(layer.order, egui::Order::Foreground | egui::Order::Tooltip)
        })
    });
    if !in_popup {
        if press_pos.is_some_and(|p| p.x >= panel_right || editor.ui.insert_text.window_contains(p))
        {
            editor.ui.inline_edit_yielded_to_panel = true;
        } else if press_pos.is_some_and(|p| rect.contains(p)) {
            editor.ui.inline_edit_yielded_to_panel = false;
        }
    }
    editor.ui.inline_edit_yielded_to_panel
}

/// Looks up the active inline selection range for `(slide, object)` clamped
/// to `char_count`, returning `Some((start, end))` only when non-empty.
fn clamped_inline_selection(
    editor: &Editor,
    slide: &str,
    object: &str,
    char_count: usize,
) -> Option<(usize, usize)> {
    let (_, _, Some((start, end)), _) = editor
        .ui
        .inline_edit_selection
        .as_ref()
        .filter(|(s, o, _, _)| s == slide && o == object)?
    else {
        return None;
    };
    let start = (*start).min(char_count);
    let end = (*end).min(char_count);
    (start < end).then_some((start, end))
}

fn restore_inline_edit_selection(
    editor: &Editor,
    ctx: &egui::Context,
    edit_id: Id,
    edit: &InlineEdit,
    buffer: &str,
    output: &mut egui::text_edit::TextEditOutput,
) {
    if let Some((start, end)) =
        clamped_inline_selection(editor, &edit.slide, &edit.object, buffer.chars().count())
    {
        output
            .state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(start),
                egui::text::CCursor::new(end),
            )));
        output.state.clone().store(ctx, edit_id);
    }
}

fn record_inline_edit_selection(
    editor: &mut Editor,
    edit: &InlineEdit,
    cursor_range: Option<egui::text::CCursorRange>,
    allow_overwrite: bool,
) {
    if allow_overwrite && let Some(cr) = cursor_range {
        let (sel_range, cpos) = if !cr.is_empty() {
            let sorted = cr.as_sorted_char_range();
            (Some((sorted.start.0, sorted.end.0)), sorted.start.0)
        } else {
            (None, cr.primary.index.0)
        };
        editor.ui.inline_edit_selection =
            Some((edit.slide.clone(), edit.object.clone(), sel_range, cpos));
    }
}

fn maybe_paint_inactive_selection(
    editor: &Editor,
    ui: &Ui,
    painter: &egui::Painter,
    edit: &InlineEdit,
    buffer: &str,
    output: &egui::text_edit::TextEditOutput,
    had_focus_before: bool,
) {
    if !had_focus_before
        && !output.response.has_focus()
        && let Some((sel_start, sel_end)) =
            clamped_inline_selection(editor, &edit.slide, &edit.object, buffer.chars().count())
    {
        paint_inactive_selection(
            painter,
            &output.galley,
            output.galley_pos,
            sel_start,
            sel_end,
            ui.visuals().selection.bg_fill.gamma_multiply(0.55),
        );
    }
}

/// Paints a soft selection tint over `[sel_start, sel_end)` when the inline editor
/// does not hold keyboard focus (e.g. while a ribbon popup or inspector control is open).
fn paint_inactive_selection(
    painter: &egui::Painter,
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    sel_start: usize,
    sel_end: usize,
    fill: Color32,
) {
    // One rect per run of selected glyphs, from the galley's visual order:
    // in mixed-direction text a single logical x-range would cover (or miss)
    // the wrong glyphs (M104 s6).
    for rect in coursecraft_render::selection_rects(galley, galley_pos, sel_start, sel_end) {
        painter.rect_filled(rect, 0.0, fill);
    }
}

struct InlineEditTextProps {
    style: coursecraft_course::TextStyle,
    align: egui::Align,
    valign: egui::Align,
    autofit: coursecraft_course::Autofit,
    insets: Option<coursecraft_course::TextInsets>,
    point_text: bool,
    grow_text: bool,
}

fn inline_edit_text_props(
    object: &coursecraft_course::Object,
    cell: Option<(usize, usize)>,
    state_name: Option<&str>,
    extra_id: Option<&str>,
    slide_bg: Option<coursecraft_course::Rgba>,
    default_shape: Option<&coursecraft_course::DefaultShapeStyle>,
) -> Option<InlineEditTextProps> {
    let state_def = state_name.and_then(|name| object.states.iter().find(|s| s.name == name));
    if let (Some(sd), Some(eid)) = (state_def, extra_id) {
        let extra = sd.extras.iter().find(|e| e.id == eid)?;
        return match &extra.kind {
            coursecraft_course::StateExtraKind::Text {
                style,
                autofit,
                point_text,
                ..
            } => {
                let is_pt = *point_text && !style.wrap;
                Some(InlineEditTextProps {
                    style: style.clone(),
                    align: align_for(style.align),
                    valign: valign_for(style.valign),
                    autofit: *autofit,
                    insets: style.insets,
                    point_text: is_pt,
                    grow_text: !is_pt && *autofit == coursecraft_course::Autofit::Grow,
                })
            }
            coursecraft_course::StateExtraKind::Shape {
                shape, fill, text, ..
            } if coursecraft_course::shape_allows_text(*shape) => {
                let (default_style, default_autofit) =
                    crate::properties::default_shape_text_style_for_default(default_shape, fill);
                let st = text
                    .as_ref()
                    .map(|t| t.style.clone())
                    .unwrap_or(default_style);
                let af = text.as_ref().map_or(default_autofit, |t| t.autofit);
                Some(InlineEditTextProps {
                    align: align_for(st.align),
                    valign: valign_for(st.valign),
                    autofit: af,
                    insets: st.insets,
                    style: st,
                    point_text: false,
                    grow_text: false,
                })
            }
            _ => None,
        };
    }
    let mut props = match (&object.kind, cell) {
        (
            coursecraft_course::ObjectKind::Text {
                style,
                autofit,
                point_text,
                ..
            },
            None,
        ) => {
            let mut st = style.clone();
            if let Some(sd) = state_def
                && sd.text_style.is_none()
                && let Some(c) = &sd.fill
            {
                st.color = c.clone();
            }
            let is_pt = *point_text && state_name.is_none() && !st.wrap;
            Some(InlineEditTextProps {
                style: st.clone(),
                align: align_for(st.align),
                valign: valign_for(st.valign),
                autofit: *autofit,
                insets: st.insets,
                point_text: is_pt,
                grow_text: state_name.is_none()
                    && !is_pt
                    && *autofit == coursecraft_course::Autofit::Grow,
            })
        }
        (coursecraft_course::ObjectKind::Button { fill, style, .. }, None) => {
            let st = style
                .clone()
                .unwrap_or_else(|| coursecraft_course::button_default_style(fill, slide_bg));
            Some(InlineEditTextProps {
                align: align_for(st.align),
                valign: valign_for(st.valign),
                autofit: coursecraft_course::Autofit::None,
                insets: st.insets,
                style: st,
                point_text: false,
                grow_text: false,
            })
        }
        (
            coursecraft_course::ObjectKind::Shape {
                shape, fill, text, ..
            },
            None,
        ) if coursecraft_course::shape_allows_text(*shape) => {
            let (default_style, default_autofit) =
                crate::properties::default_shape_text_style_for_default(default_shape, fill);
            let st = text
                .as_ref()
                .map(|t| t.style.clone())
                .unwrap_or(default_style);
            let af = text.as_ref().map_or(default_autofit, |t| t.autofit);
            Some(InlineEditTextProps {
                align: align_for(st.align),
                valign: valign_for(st.valign),
                autofit: af,
                insets: st.insets,
                style: st,
                point_text: false,
                grow_text: false,
            })
        }
        (coursecraft_course::ObjectKind::Table { rows, .. }, Some((row, column))) => {
            let cell = rows.get(row).and_then(|line| line.cells.get(column))?;
            Some(InlineEditTextProps {
                style: cell.style.clone(),
                align: align_for(cell.style.align),
                valign: valign_for(cell.valign),
                autofit: coursecraft_course::Autofit::None,
                insets: None,
                point_text: false,
                grow_text: false,
            })
        }
        _ => None,
    }?;
    if !matches!(object.kind, coursecraft_course::ObjectKind::Button { .. })
        && let Some(sd) = state_def
    {
        if let Some(ts) = &sd.text_style {
            props.align = align_for(ts.align);
            props.valign = valign_for(ts.valign);
            props.insets = ts.insets;
            props.style = ts.clone();
        }
        if let Some(af) = sd.autofit {
            props.autofit = af;
        }
    }
    Some(props)
}

/// The text an inline edit inside a state shows: plain text, runs, paragraphs and the base style.
/// `None` when the edit is not inside a state or its target is gone (`N85`).
fn state_inline_parts(
    object: &coursecraft_course::Object,
    edit: &InlineEdit,
) -> Option<(
    String,
    Vec<coursecraft_course::TextRun>,
    Vec<coursecraft_course::Paragraph>,
    coursecraft_course::TextStyle,
)> {
    let state_name = edit.state_name.as_deref()?;
    let state = object.states.iter().find(|s| s.name == state_name)?;
    let plain_of = |text: &str, runs: &[coursecraft_course::TextRun]| -> String {
        if runs.is_empty() {
            text.to_owned()
        } else {
            runs.iter().map(|r| r.text.as_str()).collect()
        }
    };
    if let Some(extra_id) = edit.extra_id.as_deref() {
        let extra = state.extras.iter().find(|e| e.id == extra_id)?;
        return match &extra.kind {
            coursecraft_course::StateExtraKind::Text {
                text,
                style,
                runs,
                paragraphs,
                ..
            } => Some((
                plain_of(text, runs),
                runs.clone(),
                paragraphs.clone(),
                style.clone(),
            )),
            coursecraft_course::StateExtraKind::Shape { text: Some(t), .. } => Some((
                plain_of(&t.text, &t.runs),
                t.runs.clone(),
                t.paragraphs.clone(),
                t.style.clone(),
            )),
            _ => None,
        };
    }
    let (base_text, base_runs, base_paras, base_style) = match &object.kind {
        coursecraft_course::ObjectKind::Text {
            text,
            runs,
            paragraphs,
            style,
            ..
        } => (text.as_str(), runs.as_slice(), paragraphs.as_slice(), style),
        coursecraft_course::ObjectKind::Shape { text: Some(t), .. } => (
            t.text.as_str(),
            t.runs.as_slice(),
            t.paragraphs.as_slice(),
            &t.style,
        ),
        _ => return None,
    };
    let runs = crate::states::effective_state_runs(state, base_runs);
    let text = state.text.as_deref().unwrap_or(base_text);
    let paragraphs = state.paragraphs.as_deref().unwrap_or(base_paras);
    let style = state.text_style.as_ref().unwrap_or(base_style);
    Some((
        plain_of(text, &runs),
        runs.into_owned(),
        paragraphs.to_vec(),
        style.clone(),
    ))
}

fn sync_inline_edit_runs(
    object: &coursecraft_course::Object,
    edit: &InlineEdit,
    revision: u64,
) -> (
    Vec<coursecraft_course::TextRun>,
    Vec<coursecraft_course::Paragraph>,
    bool,
) {
    if edit.last_revision == revision {
        return (edit.live_runs.clone(), edit.live_paragraphs.clone(), false);
    }
    let from_state = state_inline_parts(object, edit).map(|(p, r, a, _)| (p, r, a));
    let (obj_plain, obj_runs, obj_paras) = if let Some(parts) = from_state {
        parts
    } else {
        sync_object_parts(object, edit)
    };
    let (runs, paras) = if edit.buffer == obj_plain {
        (obj_runs, obj_paras)
    } else {
        (
            coursecraft_course::apply_text_edit(&obj_runs, &obj_plain, &edit.buffer),
            coursecraft_course::align_paragraphs(&obj_plain, &obj_paras, &edit.buffer),
        )
    };
    (runs, paras, true)
}

/// The base object's text parts for an inline edit outside any state.
fn sync_object_parts(
    object: &coursecraft_course::Object,
    edit: &InlineEdit,
) -> (
    String,
    Vec<coursecraft_course::TextRun>,
    Vec<coursecraft_course::Paragraph>,
) {
    match (&object.kind, edit.cell) {
        (
            coursecraft_course::ObjectKind::Text {
                text,
                runs,
                paragraphs,
                ..
            },
            None,
        ) => {
            let p = if runs.is_empty() {
                text.clone()
            } else {
                runs.iter().map(|r| r.text.as_str()).collect()
            };
            (p, runs.clone(), paragraphs.clone())
        }
        (coursecraft_course::ObjectKind::Shape { text: Some(t), .. }, None) => {
            let p = if t.runs.is_empty() {
                t.text.clone()
            } else {
                t.runs.iter().map(|r| r.text.as_str()).collect()
            };
            (p, t.runs.clone(), t.paragraphs.clone())
        }
        (coursecraft_course::ObjectKind::Table { rows, .. }, Some((r, c))) => {
            if let Some(cell) = rows.get(r).and_then(|row| row.cells.get(c)) {
                let p = if cell.runs.is_empty() {
                    cell.text.clone()
                } else {
                    cell.runs.iter().map(|run| run.text.as_str()).collect()
                };
                (p, cell.runs.clone(), cell.paragraphs.clone())
            } else {
                (String::new(), Vec::new(), Vec::new())
            }
        }
        _ => (edit.buffer.clone(), Vec::new(), Vec::new()),
    }
}

fn inset_text_rect(rect: Rect, insets: Option<coursecraft_course::TextInsets>, scale: f32) -> Rect {
    let Some(ins) = insets else {
        return rect;
    };
    let l = (ins.left.max(0.0) * scale).min(rect.width() * 0.45);
    let r = (ins.right.max(0.0) * scale).min(rect.width() * 0.45);
    let top = (ins.top.max(0.0) * scale).min(rect.height() * 0.45);
    let b = (ins.bottom.max(0.0) * scale).min(rect.height() * 0.45);
    let inner = Rect::from_min_max(
        pos2(rect.min.x + l, rect.min.y + top),
        pos2(rect.max.x - r, rect.max.y - b),
    );
    if inner.is_positive() { inner } else { rect }
}

#[allow(clippy::too_many_arguments)]
fn inline_edit_shrink(
    ctx: &egui::Context,
    autofit: coursecraft_course::Autofit,
    text_rect: Rect,
    scale: f32,
    buffer: &str,
    style: &coursecraft_course::TextStyle,
    runs: &[coursecraft_course::TextRun],
    paragraphs: &[coursecraft_course::Paragraph],
    text_color: Color32,
    link_color: Color32,
    theme_font: &coursecraft_course::Theme,
) -> f32 {
    if autofit != coursecraft_course::Autofit::Shrink {
        return 1.0;
    }
    let resolved = coursecraft_render::resolve_text_runs(
        buffer,
        style,
        runs,
        None,
        text_color,
        link_color,
        Some(theme_font),
    );
    coursecraft_render::layout_text(
        ctx,
        text_rect,
        scale,
        &resolved,
        paragraphs,
        style.align,
        style.valign,
        autofit,
    )
    .shrink
}

pub(crate) fn update_inline_edit_buffer(
    editor: &mut Editor,
    edit: &InlineEdit,
    style: &coursecraft_course::TextStyle,
    buffer: &str,
) {
    let Some(state) = editor.ui.inline_edit.as_mut() else {
        return;
    };
    if buffer == state.buffer {
        return;
    }
    let old_chars: Vec<char> = state.buffer.chars().collect();
    let new_chars: Vec<char> = buffer.chars().collect();
    let mut prefix = 0usize;
    while prefix < old_chars.len()
        && prefix < new_chars.len()
        && old_chars.get(prefix) == new_chars.get(prefix)
    {
        prefix = prefix.saturating_add(1);
    }
    let max_suffix = old_chars
        .len()
        .saturating_sub(prefix)
        .min(new_chars.len().saturating_sub(prefix));
    let mut suffix = 0usize;
    while suffix < max_suffix {
        let old_idx = old_chars.len().saturating_sub(1).saturating_sub(suffix);
        let new_idx = new_chars.len().saturating_sub(1).saturating_sub(suffix);
        if old_chars.get(old_idx) == new_chars.get(new_idx) {
            suffix = suffix.saturating_add(1);
        } else {
            break;
        }
    }
    let inserted_end = new_chars.len().saturating_sub(suffix);
    let emptied_patch = if buffer.is_empty() {
        state
            .live_runs
            .first()
            .map(|first| coursecraft_course::TextRunPatch {
                bold: first.bold,
                weight: first.weight.map(Some),
                italic: first.italic,
                underline: first.underline,
                strikethrough: first.strikethrough,
                baseline: first.baseline,
                letter_spacing: first.letter_spacing,
                size: first.size,
                color: first.color.clone(),
                font: first.font.clone(),
                link: None,
                highlight: first.highlight.clone().map(Some),
                shadow: first.shadow,
                caps: first.caps,
                underline_style: first.underline_style.map(Some),
                underline_color: first.underline_color.clone().map(Some),
            })
    } else {
        None
    };
    let mut next_runs =
        coursecraft_course::apply_text_edit(&state.live_runs, &state.buffer, buffer);
    if inserted_end > prefix
        && let Some(pending) = editor.ui.properties.pending_caret_style.take()
    {
        if pending.slide == edit.slide
            && pending.object == edit.object
            && pending.cell == edit.cell
            && pending.cursor == prefix
        {
            next_runs = coursecraft_course::apply_style_to_range_with_base(
                &next_runs,
                buffer,
                (prefix, inserted_end),
                &pending.patch,
                Some(style),
            );
        }
    } else if editor
        .ui
        .properties
        .pending_caret_style
        .as_ref()
        .is_some_and(|p| p.slide == edit.slide && p.object == edit.object && p.cell == edit.cell)
    {
        editor.ui.properties.pending_caret_style = None;
    }
    if let Some(patch) = emptied_patch {
        editor.ui.properties.pending_caret_style = Some(crate::properties::PendingCaretStyle {
            slide: edit.slide.clone(),
            object: edit.object.clone(),
            cell: edit.cell,
            cursor: 0,
            patch,
        });
    }
    state.live_runs = next_runs;
    state.live_paragraphs =
        coursecraft_course::align_paragraphs(&state.buffer, &state.live_paragraphs, buffer);
    state.buffer = buffer.to_owned();
}

pub(crate) fn inline_edit_slide_rect(
    object: &coursecraft_course::Object,
    edit: &InlineEdit,
) -> Option<Rect> {
    if let (Some(state_name), Some(extra_id)) =
        (edit.state_name.as_deref(), edit.extra_id.as_deref())
    {
        let extra = object
            .states
            .iter()
            .find(|s| s.name == state_name)
            .and_then(|s| s.extras.iter().find(|e| e.id == extra_id))?;
        let (world_rect, _world_rot) = state_extra_world_geometry(object, state_name, extra);
        return Some(match &extra.kind {
            coursecraft_course::StateExtraKind::Shape { shape, adjust, .. }
                if coursecraft_course::shape_allows_text(*shape) =>
            {
                let (x, y, w, h) = coursecraft_render::shape_text_rect(
                    *shape,
                    world_rect.width(),
                    world_rect.height(),
                    adjust,
                );
                Rect::from_min_size(pos2(world_rect.min.x + x, world_rect.min.y + y), vec2(w, h))
            }
            _ => world_rect,
        });
    }
    let frame = edit
        .state_name
        .as_deref()
        .map_or(object.frame, |name| object.resolved_frame(name));
    Some(match (&object.kind, edit.cell) {
        (coursecraft_course::ObjectKind::Table { .. }, Some((row, column))) => {
            table_cell_slide_rect(object, row, column)?.shrink(6.0)
        }
        (coursecraft_course::ObjectKind::Shape { shape, adjust, .. }, None)
            if coursecraft_course::shape_allows_text(*shape) =>
        {
            let (x, y, w, h) =
                coursecraft_render::shape_text_rect(*shape, frame.w, frame.h, adjust);
            Rect::from_min_size(pos2(frame.x + x, frame.y + y), vec2(w, h))
        }
        _ => Rect::from_min_size(pos2(frame.x, frame.y), vec2(frame.w, frame.h)),
    })
}

fn inline_edit_id(edit: &InlineEdit) -> Id {
    if edit.cell.is_none() && edit.extra_id.is_none() {
        Id::unique(("canvas_inline_edit", &edit.slide, &edit.object))
    } else {
        Id::unique((
            "canvas_inline_edit",
            &edit.slide,
            &edit.object,
            edit.cell,
            &edit.extra_id,
        ))
    }
}

fn byte_offset_of_char(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(byte, _)| byte)
}

fn char_index_of_byte(text: &str, byte_offset: usize) -> usize {
    let byte_offset = byte_offset.min(text.len());
    let slice = text.get(..byte_offset).unwrap_or_default();
    slice.chars().count()
}

/// Whether the glyph run at char `char_index` is right-to-left. This is
/// the bidi level of the run under the caret, not the row's paragraph
/// direction: inside a Thai (LTR) run in an Arabic paragraph, visual
/// right is logical forward.
fn run_is_rtl_at_char(galley: &egui::Galley, char_index: usize) -> bool {
    let mut row_start = 0usize;
    for placed in &galley.rows {
        let row_end = row_start.saturating_add(placed.row.char_count_excluding_newline().0);
        if char_index <= row_end {
            let local = char_index.saturating_sub(row_start).min(
                placed
                    .row
                    .glyphs
                    .len()
                    .saturating_sub(usize::from(!placed.row.glyphs.is_empty())),
            );
            if let Some(glyph) = placed.row.glyphs.get(local) {
                return glyph.is_rtl();
            }
            if let Some(glyph) = placed.row.glyphs.last() {
                return glyph.is_rtl();
            }
            return placed.row.rtl_paragraph;
        }
        row_start = row_end.saturating_add(usize::from(placed.ends_with_newline));
    }
    galley
        .rows
        .last()
        .is_some_and(|placed| placed.row.rtl_paragraph)
}

/// A key press that word motion or word deletion handles with dictionary
/// (or script-run) boundaries instead of egui's word rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DictionaryWordEdit {
    /// Alt/Ctrl+Arrow: move the caret one word. `rightward` is the visual
    /// direction, `extend` keeps the selection.
    Move { rightward: bool, extend: bool },
    /// Alt/Ctrl+Backspace: delete back to the previous word boundary.
    DeletePreviousWord,
    /// Alt/Ctrl+Delete: delete forward to the next word boundary.
    DeleteNextWord,
}

fn dictionary_word_edit(
    event: &egui::Event,
    os: egui::os::OperatingSystem,
) -> Option<DictionaryWordEdit> {
    match event {
        egui::Event::Key {
            key: key @ (egui::Key::ArrowLeft | egui::Key::ArrowRight),
            pressed: true,
            modifiers,
            ..
        } if modifiers.alt || modifiers.ctrl => Some(DictionaryWordEdit::Move {
            rightward: *key == egui::Key::ArrowRight,
            extend: modifiers.shift,
        }),
        // The same bindings egui uses for word deletion: Alt (macOS) or
        // Ctrl (Windows/Linux), never Cmd. Shift+Delete is cut on Windows.
        egui::Event::Key {
            key: egui::Key::Backspace,
            pressed: true,
            modifiers,
            ..
        } if (modifiers.alt || modifiers.ctrl) && !modifiers.mac_cmd => {
            Some(DictionaryWordEdit::DeletePreviousWord)
        }
        egui::Event::Key {
            key: egui::Key::Delete,
            pressed: true,
            modifiers,
            ..
        } if (modifiers.alt || modifiers.ctrl)
            && !modifiers.mac_cmd
            && (!modifiers.shift || os != egui::os::OperatingSystem::Windows) =>
        {
            Some(DictionaryWordEdit::DeleteNextWord)
        }
        _ => None,
    }
}

/// Give TextEdit each stretch of ordinary events before moving its cursor.
/// Only the final stretch paints, with all prior edits and moves in place.
fn show_dictionary_edit(
    ui: &mut Ui,
    edit_id: Id,
    buffer: &mut String,
    mut show: impl FnMut(&mut Ui, &mut String) -> egui::text_edit::TextEditOutput,
) -> egui::text_edit::TextEditOutput {
    let events = ui.input_mut(|i| std::mem::take(&mut i.events));
    let language = coursecraft_render::text_language(ui.ctx());
    let language = language.as_deref();
    let mut start = 0;
    let os = ui.ctx().os();
    for (index, event) in events.iter().enumerate() {
        let Some(edit) = dictionary_word_edit(event, os) else {
            continue;
        };
        if !ui.memory(|m| m.has_focus(edit_id)) {
            break;
        }
        ui.input_mut(|i| i.events = events[start..index].to_vec());
        let mut pass = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
        pass.set_clip_rect(Rect::NOTHING);
        let mut output = show(&mut pass, buffer);
        start = index;
        let Some(pre) = output.state.cursor.char_range() else {
            break;
        };
        if !ui.memory(|m| m.has_focus(edit_id))
            || !coursecraft_render::text_needs_dictionary_word_breaks(buffer)
        {
            break;
        }
        // Word deletion with a selection deletes the selection as-is (egui
        // does that); leave the event for the final pass untouched.
        if !matches!(edit, DictionaryWordEdit::Move { .. }) && pre.single().is_none() {
            break;
        }
        start += 1;
        let from_char = pre.primary.index.0.min(buffer.chars().count());
        let from_byte = byte_offset_of_char(buffer, from_char);
        match edit {
            DictionaryWordEdit::Move { rightward, extend } => {
                let galley = &output.galley;
                // Visual right is logical forward in an LTR run, backward
                // in an RTL run (the run under the caret, not the row).
                let logical_forward = rightward != run_is_rtl_at_char(galley, from_char);
                let target_byte = if logical_forward {
                    coursecraft_render::next_word_boundary(buffer, language, from_byte)
                } else {
                    coursecraft_render::previous_word_boundary(buffer, language, from_byte)
                };
                let target = egui::text::CCursor::new(char_index_of_byte(buffer, target_byte));
                let range = if extend {
                    egui::text_selection::CCursorRange {
                        primary: target,
                        secondary: pre.secondary,
                        h_pos: None,
                    }
                } else {
                    egui::text_selection::CCursorRange::one(target)
                };
                output.state.cursor.set_char_range(Some(range));
                output.state.clone().store(ui.ctx(), edit_id);
            }
            DictionaryWordEdit::DeletePreviousWord | DictionaryWordEdit::DeleteNextWord => {
                let target_byte = if matches!(edit, DictionaryWordEdit::DeletePreviousWord) {
                    coursecraft_render::previous_word_boundary(buffer, language, from_byte)
                } else {
                    coursecraft_render::next_word_boundary(buffer, language, from_byte)
                };
                let lo = from_byte.min(target_byte);
                let hi = from_byte.max(target_byte);
                let caret = if matches!(edit, DictionaryWordEdit::DeletePreviousWord) {
                    char_index_of_byte(buffer, target_byte)
                } else {
                    from_char
                };
                if buffer.is_char_boundary(lo) && buffer.is_char_boundary(hi) && lo < hi {
                    buffer.replace_range(lo..hi, "");
                }
                let range =
                    egui::text_selection::CCursorRange::one(egui::text::CCursor::new(caret));
                output.state.cursor.set_char_range(Some(range));
                output.state.clone().store(ui.ctx(), edit_id);
            }
        }
    }
    ui.input_mut(|i| i.events = events[start..].to_vec());
    let output = show(ui, buffer);
    ui.input_mut(|i| i.events = events);
    output
}

fn select_dictionary_word(
    ui: &Ui,
    edit_id: Id,
    buffer: &str,
    output: &mut egui::text_edit::TextEditOutput,
) {
    if output.response.double_clicked()
        && !ui.input(|i| i.modifiers.shift)
        && coursecraft_render::text_needs_dictionary_word_breaks(buffer)
    {
        let language = coursecraft_render::text_language(ui.ctx());
        let language = language.as_deref();
        let galley = &output.galley;
        let galley_pos = output.galley_pos;
        let pointer_pos = output.response.interact_pointer_pos();
        let Some(pos) = pointer_pos else {
            return;
        };
        let local = egui::vec2(
            pos.x - galley_pos.x + galley.rect.left(),
            pos.y - galley_pos.y,
        );
        let anchor = galley.cursor_from_pos(local);
        let anchor_byte = byte_offset_of_char(buffer, anchor.index.0);
        let (start, end) = coursecraft_render::word_range_at(buffer, language, anchor_byte);
        if start < end {
            let range = egui::text_selection::CCursorRange::two(
                egui::text::CCursor::new(char_index_of_byte(buffer, start)),
                egui::text::CCursor::new(char_index_of_byte(buffer, end)),
            );
            output.state.cursor.set_char_range(Some(range));
            output.state.clone().store(ui.ctx(), edit_id);
        }
    }
}

/// The text colour a table's style gives a cell, which its text is drawn in.
fn table_style_text(
    object: &coursecraft_course::Object,
    cell: Option<(usize, usize)>,
    theme: &coursecraft_course::Theme,
) -> Option<coursecraft_course::Color> {
    let ObjectKind::Table {
        columns,
        rows,
        header_row,
        total_row,
        first_column,
        last_column,
        banded_rows,
        banded_columns,
        style,
        ..
    } = &object.kind
    else {
        return None;
    };
    let (row, column) = cell?;
    let place = coursecraft_course::CellPlace::at(
        row,
        column,
        rows.len(),
        columns.len().max(rows.get(row)?.cells.len()),
        coursecraft_course::TableStyleOptions {
            header_row: *header_row,
            total_row: *total_row,
            first_column: *first_column,
            last_column: *last_column,
            banded_rows: *banded_rows,
            banded_columns: *banded_columns,
        },
    );
    coursecraft_course::cell_look(style.as_ref()?, place, &theme.text).text
}

/// Give the edit that just opened the keyboard, with all its text selected, so what is typed
/// in this same frame replaces it.
fn take_keyboard(ctx: &egui::Context, edit: &InlineEdit) {
    let id = inline_edit_id(edit);
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text_selection::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(edit.buffer.chars().count()),
        )));
    state.store(ctx, id);
    ctx.memory_mut(|memory| {
        memory.move_focus(egui::FocusDirection::None);
        memory.request_focus(id);
    });
}

/// Tab and Shift+Tab in a table cell: keep the cell and edit the next or the previous one.
/// `false` when neither was pressed.
///
/// Fast typing can put letters and Tab in one frame: the letters before Tab go into this cell
/// and the ones after it into the next.
fn step_table_cell(
    editor: &mut Editor,
    ui: &mut Ui,
    t: &SlideTransform,
    edit: &InlineEdit,
) -> bool {
    let tab = ui.input(|i| {
        i.events
            .iter()
            .enumerate()
            .find_map(|(index, event)| match event {
                egui::Event::Key {
                    key: egui::Key::Tab,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.command && !modifiers.ctrl && !modifiers.alt => {
                    Some((index, !modifiers.shift))
                }
                _ => None,
            })
    });
    let Some((index, forward)) = tab else {
        return false;
    };
    let after = ui.input_mut(|i| {
        let mut after = i.events.split_off(index.min(i.events.len()));
        if !after.is_empty() {
            after.remove(0);
        }
        after
    });
    let typed_before = ui.input(|i| {
        i.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Text(_)
                    | egui::Event::Paste(_)
                    | egui::Event::Cut
                    | egui::Event::Ime(_)
                    | egui::Event::Key { pressed: true, .. }
            )
        })
    });
    if typed_before {
        let mut pass = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
        pass.set_clip_rect(Rect::NOTHING);
        draw_inline_edit(editor, &mut pass, t);
    }
    let before = ui.input_mut(|i| std::mem::replace(&mut i.events, after));
    let same_cell = editor
        .ui
        .inline_edit
        .as_ref()
        .is_some_and(|now| now.object == edit.object && now.cell == edit.cell);
    if same_cell {
        let next = editor
            .session
            .course
            .slide(&edit.slide)
            .and_then(|slide| slide.object(&edit.object))
            .and_then(|(object, _)| {
                edit.cell
                    .and_then(|(row, column)| table_next_cell(object, row, column, forward))
            });
        commit_inline_edit(editor);
        // A refused text stays open in its own cell.
        if editor.ui.inline_edit.is_none()
            && let Some((row, column)) = next
        {
            start_table_cell_edit(editor, &edit.object, row, column);
            if let Some(opened) = editor.ui.inline_edit.clone() {
                take_keyboard(ui.ctx(), &opened);
                draw_inline_edit(editor, ui, t);
            }
        }
    }
    ui.input_mut(|i| {
        let rest = std::mem::replace(&mut i.events, before);
        i.events.extend(rest);
    });
    ui.ctx().request_repaint();
    true
}

/// Typing with a shape just drawn, or with a table cell highlighted, opens its text with what
/// was typed. Runs before the shortcuts, so no letter or Space acts on the course instead.
pub(crate) fn type_into_selection(editor: &mut Editor, ui: &Ui) {
    let selected = editor.selection.object.clone();
    if editor.ui.fresh_shape.as_ref().is_some_and(|(slide, id)| {
        *slide != editor.selection.slide
            || selected.as_deref() != Some(id)
            || editor.selection.is_multi()
    }) {
        editor.ui.fresh_shape = None;
    }
    let Some(id) = selected else {
        return;
    };
    let shape = editor.ui.fresh_shape.is_some();
    let cell = editor
        .ui
        .table_cell
        .filter(|_| editor.ui.table_cell_focus.is_none() && !editor.selection.is_multi());
    if (!shape && cell.is_none())
        || editor.ui.inline_edit.is_some()
        || editor.preview.is_some()
        || editor.is_cropping()
        || editor.ui.placement_tool.is_some()
        || editor.ui.draw.is_some()
        || editor.ui.path_edit.is_some()
        || editor.ui.story_view
        || editor.ui.last_active_area != crate::ActiveArea::Canvas
        || editor.ui.timeline.focused
        || editor.edit_keys_blocked()
        || editor.field_had_keyboard
        || ui.ctx().egui_wants_keyboard_input()
        || ui.memory(|m| m.focused().is_some())
        || egui::Popup::is_any_open(ui.ctx())
    {
        return;
    }
    let typed = ui.input(|i| {
        // Alt+0 and Alt+1 are shortcuts, though they also type a character on some keyboards.
        let scale_key = i.events.iter().any(|event| {
            matches!(event, egui::Event::Key {
                key: egui::Key::Num0 | egui::Key::Num1, pressed: true, modifiers, ..
            } if modifiers.alt && !modifiers.ctrl)
        });
        let command = (i.modifiers.command || i.modifiers.ctrl) && !i.modifiers.alt;
        !scale_key
            && !command
            && i.events
                .iter()
                .any(|event| matches!(event, egui::Event::Text(text) if !text.trim().is_empty()))
    });
    if !typed {
        return;
    }
    if shape {
        editor.ui.fresh_shape = None;
        start_inline_edit(editor, &id);
    } else if let Some((row, column)) = cell {
        start_table_cell_edit(editor, &id, row, column);
    }
    if let Some(opened) = editor.ui.inline_edit.clone() {
        take_keyboard(ui.ctx(), &opened);
    }
}

pub(super) fn draw_inline_edit(editor: &mut Editor, ui: &mut Ui, t: &SlideTransform) {
    let Some(edit) = editor.ui.inline_edit.clone() else {
        return;
    };
    if edit.slide != editor.selection.slide {
        commit_inline_edit(editor);
        // A refused commit (over the text limit, or a rejected command)
        // puts the edit back so the author can fix it. On a slide that is
        // no longer shown there is no editor to fix it in: close it (the
        // refusal is already in `last_error`) instead of retrying the
        // failed commit every frame behind an invisible edit.
        if editor
            .ui
            .inline_edit
            .as_ref()
            .is_some_and(|edit| edit.slide != editor.selection.slide)
        {
            cancel_inline_edit(editor);
        }
        return;
    }
    let Some(slide) = editor.session.course.slide(&edit.slide) else {
        cancel_inline_edit(editor);
        return;
    };
    let Some((object, _)) = slide.object(&edit.object) else {
        cancel_inline_edit(editor);
        return;
    };

    let Some(base_slide_rect) = inline_edit_slide_rect(object, &edit) else {
        cancel_inline_edit(editor);
        return;
    };

    let slide_bg = coursecraft_course::effective_slide_background(
        slide.background.as_ref(),
        Some(&editor.session.course.theme.background),
    );
    let scale = t.scale();
    let Some(InlineEditTextProps {
        style,
        align,
        valign,
        autofit,
        insets,
        point_text,
        grow_text,
    }) = inline_edit_text_props(
        object,
        edit.cell,
        edit.state_name.as_deref(),
        edit.extra_id.as_deref(),
        slide_bg,
        editor.session.course.editor.default_shape.as_ref(),
    )
    else {
        cancel_inline_edit(editor);
        return;
    };
    let live_resize = point_text || grow_text;
    let styled = table_style_text(object, edit.cell, &editor.session.course.theme);
    let text_color = coursecraft_render::parse_color(styled.as_ref().unwrap_or(&style.color))
        .unwrap_or_else(|| coursecraft_render::palette(ui.ctx()).text);
    let link_color = coursecraft_render::parse_color(&editor.session.course.theme.accent)
        .unwrap_or_else(|| coursecraft_render::palette(ui.ctx()).accent);
    let theme_font = editor.session.course.theme.clone();
    let font_size = (style.size * scale).clamp(4.0, 400.0);

    let (synced_runs, synced_paragraphs, synced_changed) =
        sync_inline_edit_runs(object, &edit, editor.session.revision);
    let slide_rect = if let Some((live_rect, measured)) = inline_edit_live_bounds_for(
        ui.ctx(),
        base_slide_rect,
        &edit.buffer,
        &edit.original,
        &style,
        &synced_runs,
        &synced_paragraphs,
        &theme_font,
        point_text,
        grow_text,
    ) {
        editor.ui.inline_edit_measured_size = Some((edit.buffer.clone(), measured));
        editor.ui.inline_edit_live_rect = Some(live_rect);
        live_rect
    } else {
        editor.ui.inline_edit_measured_size = None;
        editor.ui.inline_edit_live_rect = None;
        base_slide_rect
    };
    let rect = t.to_screen_rect(slide_rect);
    if !rect.width().is_finite()
        || !rect.height().is_finite()
        || rect.width() <= 0.0
        || rect.height() <= 0.0
    {
        cancel_inline_edit(editor);
        return;
    }
    if edit.cell.is_some() && step_table_cell(editor, ui, t, &edit) {
        return;
    }
    // A table cell or a state extra is its own text field with its own undo history (`N109`).
    let edit_id = inline_edit_id(&edit);
    let accent = coursecraft_render::palette(ui.ctx()).accent;

    if synced_changed && let Some(state) = editor.ui.inline_edit.as_mut() {
        state.live_runs = synced_runs.clone();
        state.live_paragraphs = synced_paragraphs.clone();
        state.last_revision = editor.session.revision;
    }
    let mut buffer = edit.buffer.clone();
    crate::insert_text::apply_pending_inline(editor, ui.ctx(), edit_id, &mut buffer);
    let text_rect = inset_text_rect(rect, insets, scale);
    let frame = inline_edit_frame(accent);
    if live_resize {
        draw_dashed_rect(ui.painter(), rect, Stroke::new(1.0, accent));
    } else if insets.is_some() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::ZERO,
            frame.stroke,
            egui::StrokeKind::Inside,
        );
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(text_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    if live_resize {
        child.spacing_mut().interact_size = egui::Vec2::ZERO;
    }
    let visuals = inline_edit_visuals(child.visuals().clone(), text_color, accent);
    *child.visuals_mut() = visuals;
    let shrink = inline_edit_shrink(
        ui.ctx(),
        autofit,
        text_rect,
        scale,
        &buffer,
        &style,
        &synced_runs,
        &synced_paragraphs,
        text_color,
        link_color,
        &theme_font,
    );
    let base_buffer = edit.buffer.clone();
    let course_align = style.align;
    let is_multiline = !edit.is_button || style.wrap;
    let wrap = style.wrap;
    let mut layouter = |egui_ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
        let s = buf.as_str();
        let (runs_for_s, paras_for_s) = if s == base_buffer {
            (synced_runs.clone(), synced_paragraphs.clone())
        } else {
            (
                coursecraft_course::apply_text_edit(&synced_runs, &base_buffer, s),
                coursecraft_course::align_paragraphs(&base_buffer, &synced_paragraphs, s),
            )
        };
        let resolved = coursecraft_render::resolve_text_runs(
            s,
            &style,
            &runs_for_s,
            None,
            text_color,
            link_color,
            Some(&theme_font),
        );
        let job = coursecraft_render::inline_edit_layout_job_with_wrap(
            egui_ui.ctx(),
            scale,
            shrink,
            &resolved,
            &paras_for_s,
            course_align,
            wrap_width,
            is_multiline,
            wrap,
        );
        let inner = if live_resize || insets.is_some() {
            text_rect
        } else {
            text_rect - frame.total_margin()
        };
        coursecraft_render::inline_edit_galley_at(
            egui_ui.ctx(),
            job,
            &paras_for_s,
            course_align,
            if wrap { wrap_width } else { inner.width() },
            scale * shrink,
            inner.left(),
        )
    };
    let popup_open = egui::Popup::is_any_open(ui.ctx());
    let popup_was_open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(egui::Id::unique("coursecraft_popup_open_prev_frame")))
        .unwrap_or(false);
    let window_open = editor.ui.insert_text.any_window_open();
    let button_enter = edit.is_button
        && !editor.ui.inline_edit_yielded_to_panel
        && !window_open
        && !popup_open
        && !popup_was_open
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    let mut show = |child: &mut Ui, buffer: &mut String| {
        let edit_builder = if edit.is_button && !style.wrap {
            egui::TextEdit::singleline(buffer)
        } else {
            let builder = egui::TextEdit::multiline(buffer).desired_rows(1);
            // In a table Tab goes to the next cell, not to the next control.
            if edit.is_button {
                builder
            } else {
                builder.lock_focus(true)
            }
        };
        let mut edit_builder = edit_builder
            .id(edit_id)
            .font(FontId::proportional(font_size))
            .text_color(text_color)
            .align(egui::Align2::new(align, valign))
            .desired_width(text_rect.width())
            .frame(if live_resize || insets.is_some() {
                egui::Frame::NONE
            } else {
                frame
            })
            .layouter(&mut layouter);
        // Fill the text area so Middle and Bottom place the text where the slide draws it;
        // a one-row editor sits at the top and only aligns inside its own row (GitHub #32).
        if live_resize || valign != egui::Align::TOP {
            edit_builder = edit_builder.min_size(text_rect.size());
        }
        crate::widgets::text_field_bare_show(child, edit_builder)
    };
    let had_focus_before = ui.memory(|m| m.has_focus(edit_id));
    let os = ui.ctx().os();
    let focused = had_focus_before && !editor.ui.inline_edit_yielded_to_panel;
    let ime_start = update_inline_edit_ime(editor, ui, &edit);
    let mut show_batch = |ui: &mut Ui, buffer: &mut String| {
        if focused
            && ui.input(|i| {
                i.events
                    .iter()
                    .any(|e| dictionary_word_edit(e, os).is_some())
            })
            && coursecraft_render::text_needs_dictionary_word_breaks(buffer)
        {
            show_dictionary_edit(ui, edit_id, buffer, &mut show)
        } else {
            show(ui, buffer)
        }
    };
    // Process any commit (and other input) before remembering the state
    // that Escape should restore for the new composition.
    let prefix = ime_start
        .filter(|&index| focused && index > 0)
        .map(|index| {
            let suffix = ui.input_mut(|i| i.events.split_off(index.min(i.events.len())));
            let mut pass = child.new_child(egui::UiBuilder::new().max_rect(child.max_rect()));
            pass.set_clip_rect(Rect::NOTHING);
            show_batch(&mut pass, &mut buffer);
            ui.input_mut(|i| std::mem::replace(&mut i.events, suffix))
        });
    if ime_start.is_some() {
        editor.ui.inline_edit_ime_before.clone_from(&buffer);
        editor.ui.inline_edit_ime_cursor_before = egui::TextEdit::load_state(ui.ctx(), edit_id)
            .and_then(|state| state.cursor.char_range());
    }
    let mut output = show_batch(&mut child, &mut buffer);
    if let Some(mut prefix) = prefix {
        ui.input_mut(|i| {
            prefix.append(&mut i.events);
            i.events = prefix;
        });
    }
    if output.response.has_focus() && !editor.ui.inline_edit_yielded_to_panel {
        select_dictionary_word(ui, edit_id, &buffer, &mut output);
    }
    maybe_paint_inactive_selection(
        editor,
        ui,
        child.painter(),
        &edit,
        &buffer,
        &output,
        had_focus_before,
    );
    paint_inline_markers(
        &child,
        &output,
        &InlineMarkerInput {
            buffer: &buffer,
            base_buffer: &edit.buffer,
            runs: &synced_runs,
            paragraphs: &synced_paragraphs,
            style: &style,
            text_color,
            link_color,
            theme_font: &theme_font,
            scale,
            shrink,
            align: course_align,
        },
    );

    // As-you-type spelling: underline each misspelling from the galley and
    // offer the word menu on a right click over a squiggle.
    let spell_words = editor.spell_words(&buffer);
    let misspellings: Vec<coursecraft_spell::Misspelling> = spell_words
        .iter()
        .map(|word| word.misspelling.clone())
        .collect();
    editor.ui.spell_inline_debug = misspellings.iter().map(|miss| miss.word.clone()).collect();
    editor.ui.spell_inline_rects.clear();
    let mut menu_open_at_start = false;
    if !misspellings.is_empty() {
        let words = crate::spell_check::underline_rects(
            &output.galley,
            output.galley_pos,
            &buffer,
            &misspellings,
        );
        editor.ui.spell_inline_rects = words.clone();
        crate::spell_check::spell_underlines(
            child.painter(),
            &output.galley,
            output.galley_pos,
            &buffer,
            &misspellings,
            crate::spell_check::squiggle_color(child.ctx()),
        );
        let menu_open = output.response.context_menu_opened();
        let secondary = ui.input(|i| {
            i.pointer.secondary_pressed()
                || i.pointer.secondary_clicked()
                || i.pointer.secondary_released()
        });
        if secondary {
            editor.ui.spell_menu_pos =
                ui.input(|i| i.pointer.press_origin().or_else(|| i.pointer.latest_pos()));
        } else if !menu_open {
            editor.ui.spell_menu_pos = None;
        }
        menu_open_at_start = menu_open;
        if let Some(click_pos) = editor.ui.spell_menu_pos {
            // Suggestions only while the menu is up: they are the slow part.
            let suggestions = editor.spell_suggestion_map(&spell_words);
            let mut choice = crate::spell_check::WordMenuOutcome::default();
            let _ = output.response.context_menu(|menu_ui| {
                choice =
                    crate::spell_check::show_word_menu(menu_ui, click_pos, &words, &suggestions);
            });
            // A chosen suggestion edits the local buffer; the assignment below
            // puts it back into the inline edit, so committing stays one step.
            let (_changed, added, ignored) =
                crate::spell_check::apply_word_menu(choice, &mut buffer);
            for word in added {
                editor.add_spell_word(&word);
            }
            for word in ignored {
                editor.ignore_spell_word(&word);
            }
        }
    }

    let cmd_enter = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
    // Escape closes the Symbol or Reference window first, not the edit.
    let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape))
        && !window_open
        && !popup_open
        && !popup_was_open;
    let toggle_bold = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::B));
    let toggle_italic = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::I));
    let toggle_underline = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::U));
    let panel_right = ui.clip_rect().max.x;
    // Read the press first: `layer_id_at` takes the context lock `input` holds.
    let press = ui.input(|i| {
        (i.pointer.primary_pressed() && !menu_open_at_start)
            .then(|| i.pointer.interact_pos())
            .flatten()
    });
    let clicked_outside = press.is_some_and(|pos| {
        !rect.contains(pos)
            && pos.x < panel_right
            // The ribbon and its menus format the text being edited.
            && !editor.ui.ribbon.rect.contains(pos)
            && !editor.ui.insert_text.window_contains(pos)
            && !ui.ctx().layer_id_at(pos).is_some_and(|layer| {
                matches!(layer.order, egui::Order::Foreground | egui::Order::Tooltip)
            })
    });
    let yielded_to_panel = update_inline_edit_panel_yield(editor, ui, rect, panel_right);

    // Keep keyboard focus on the in-place editor while it is open. The canvas
    // interaction and the click that placed the object can otherwise take it.
    let pointer_active = ui.input(|i| {
        i.pointer.primary_down() || i.pointer.primary_pressed() || i.pointer.primary_released()
    });
    let another_focused = ui
        .ctx()
        .memory(|m| m.focused().is_some_and(|id| id != edit_id));
    let should_reclaim = !output.response.has_focus()
        && !clicked_outside
        && !escaped
        && !yielded_to_panel
        && !popup_open
        && !another_focused
        && !window_open;
    if (edit.just_entered && !output.response.has_focus()) || should_reclaim {
        output.response.request_focus();
    }
    if !had_focus_before && should_reclaim && !edit.just_entered {
        restore_inline_edit_selection(editor, ui.ctx(), edit_id, &edit, &buffer, &mut output);
    }
    let cursor_range = output.state.cursor.char_range();
    let buffer_changed = buffer != edit.buffer;
    if edit.just_entered {
        handle_inline_edit_just_entered(
            editor,
            ui.ctx(),
            &mut output,
            &buffer,
            buffer_changed,
            pointer_active,
        );
    }

    update_inline_edit_buffer(editor, &edit, &style, &buffer);
    if live_resize && buffer_changed {
        update_inline_edit_live_bounds(
            editor,
            ui.ctx(),
            &buffer,
            &edit.original,
            &style,
            &synced_runs,
            &synced_paragraphs,
            &theme_font,
            base_slide_rect,
            slide_rect,
            point_text,
            grow_text,
        );
    }
    record_inline_edit_selection(
        editor,
        &edit,
        cursor_range,
        edit.just_entered || had_focus_before || (output.response.has_focus() && !should_reclaim),
    );
    if (toggle_bold || toggle_italic || toggle_underline) && !escaped {
        dispatch_inline_edit_format_shortcuts(
            editor,
            &edit,
            &buffer,
            cursor_range,
            toggle_bold,
            toggle_italic,
            toggle_underline,
        );
    }
    if escaped && editor.ui.inline_edit_ime_active {
        // Escape cancels the IME composition: restore the buffer from
        // before it started and keep editing, instead of saving the
        // unfinished pre-edit text. The caret and selection go back too:
        // egui's stored range still covered the removed pre-edit text,
        // so the next typed character would have replaced real text.
        let before = std::mem::take(&mut editor.ui.inline_edit_ime_before);
        let saved_cursor = editor.ui.inline_edit_ime_cursor_before.take();
        editor.ui.inline_edit_ime_active = false;
        update_inline_edit_buffer(editor, &edit, &style, &before);
        let max_char = before.chars().count();
        let restored = saved_cursor.map(|range| {
            let clamp = |cursor: egui::text::CCursor| {
                egui::text::CCursor::new(cursor.index.0.min(max_char))
            };
            egui::text_selection::CCursorRange {
                primary: clamp(range.primary),
                secondary: clamp(range.secondary),
                h_pos: range.h_pos,
            }
        });
        let restored = restored.unwrap_or_else(|| {
            let prefix = before
                .chars()
                .zip(buffer.chars())
                .take_while(|(a, b)| a == b)
                .count();
            egui::text_selection::CCursorRange::one(egui::text::CCursor::new(prefix))
        });
        output.state.cursor.set_char_range(Some(restored));
        output.state.clone().store(ui.ctx(), edit_id);
        record_inline_edit_selection(editor, &edit, Some(restored), true);
    } else if escaped || cmd_enter || button_enter || clicked_outside {
        commit_inline_edit(editor);
    }
}

fn handle_inline_edit_just_entered(
    editor: &mut Editor,
    ctx: &egui::Context,
    output: &mut egui::text_edit::TextEditOutput,
    buffer: &str,
    buffer_changed: bool,
    pointer_active: bool,
) {
    if buffer_changed {
        // The author already replaced the placeholder text on this pass;
        // do not re-select what they just typed.
        if let Some(state) = editor.ui.inline_edit.as_mut() {
            state.just_entered = false;
        }
        return;
    }
    // Re-apply select-all through the release click so the placeholder stays
    // selected; clear it once the pointer is idle.
    let chars = buffer.chars().count();
    output
        .state
        .cursor
        .set_char_range(Some(egui::text_selection::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(chars),
        )));
    output.state.clone().store(ctx, output.response.id);
    if !pointer_active
        && output.response.has_focus()
        && let Some(state) = editor.ui.inline_edit.as_mut()
    {
        state.just_entered = false;
    }
}

#[allow(clippy::too_many_arguments)]
fn update_inline_edit_live_bounds(
    editor: &mut Editor,
    ctx: &egui::Context,
    buffer: &str,
    original: &str,
    style: &coursecraft_course::TextStyle,
    synced_runs: &[coursecraft_course::TextRun],
    synced_paragraphs: &[coursecraft_course::Paragraph],
    theme_font: &coursecraft_course::Theme,
    base_slide_rect: Rect,
    prev_slide_rect: Rect,
    point_text: bool,
    grow_text: bool,
) {
    let (next_runs, next_paragraphs) = editor
        .ui
        .inline_edit
        .as_ref()
        .map_or((synced_runs, synced_paragraphs), |state| {
            (state.live_runs.as_slice(), state.live_paragraphs.as_slice())
        });
    if let Some((next_rect, measured)) = inline_edit_live_bounds_for(
        ctx,
        base_slide_rect,
        buffer,
        original,
        style,
        next_runs,
        next_paragraphs,
        theme_font,
        point_text,
        grow_text,
    ) {
        editor.ui.inline_edit_measured_size = Some((buffer.to_owned(), measured));
        editor.ui.inline_edit_live_rect = Some(next_rect);
        let rect_changed = (next_rect.min - prev_slide_rect.min).length() > 0.25
            || (next_rect.max - prev_slide_rect.max).length() > 0.25;
        if rect_changed {
            // Re-run this frame's layout/paint immediately so the painted box
            // border, selection outline, resize handles, and TextEdit rect all
            // match the new size on the same frame without 1-frame lag.
            ctx.request_discard("inline text box live resize");
        }
        ctx.request_repaint();
    }
}

fn dispatch_inline_edit_format_shortcuts(
    editor: &mut Editor,
    edit: &InlineEdit,
    buffer: &str,
    cursor_range: Option<egui::text::CCursorRange>,
    toggle_bold: bool,
    toggle_italic: bool,
    toggle_underline: bool,
) {
    if crate::text_format::targets(editor).is_ok() {
        // The same path as the ribbon's Bold, Italic and Underline.
        for (on, change) in [
            (toggle_bold, crate::text_format::Change::Bold),
            (toggle_italic, crate::text_format::Change::Italic),
            (toggle_underline, crate::text_format::Change::Underline),
        ] {
            if on {
                crate::text_format::apply(editor, &change);
            }
        }
    } else if !edit.is_button {
        // Text inside a state: its own runs, not yet in `text_format`.
        apply_inline_edit_style_shortcut(
            editor,
            edit,
            buffer,
            cursor_range,
            toggle_bold,
            toggle_italic,
            toggle_underline,
        );
    }
}

/// What `paint_inline_markers` needs to rebuild the edited text's runs and paragraphs.
struct InlineMarkerInput<'a> {
    buffer: &'a str,
    base_buffer: &'a str,
    runs: &'a [coursecraft_course::TextRun],
    paragraphs: &'a [coursecraft_course::Paragraph],
    style: &'a coursecraft_course::TextStyle,
    text_color: Color32,
    link_color: Color32,
    theme_font: &'a coursecraft_course::Theme,
    scale: f32,
    shrink: f32,
    align: coursecraft_course::Align,
}

/// Draw the bullets and numbers of list paragraphs over the in-place editor, so the text does
/// not lose them (and jump left) while it is being edited.
fn paint_inline_markers(
    ui: &egui::Ui,
    output: &egui::text_edit::TextEditOutput,
    input: &InlineMarkerInput<'_>,
) {
    let (runs, paragraphs) = if input.buffer == input.base_buffer {
        (input.runs.to_vec(), input.paragraphs.to_vec())
    } else {
        (
            coursecraft_course::apply_text_edit(input.runs, input.base_buffer, input.buffer),
            coursecraft_course::align_paragraphs(input.base_buffer, input.paragraphs, input.buffer),
        )
    };
    if paragraphs
        .iter()
        .all(|p| p.list == coursecraft_course::ListKind::None)
    {
        return;
    }
    let resolved = coursecraft_render::resolve_text_runs(
        input.buffer,
        input.style,
        &runs,
        None,
        input.text_color,
        input.link_color,
        Some(input.theme_font),
    );
    let markers = coursecraft_render::inline_edit_markers(
        ui.ctx(),
        input.scale,
        input.shrink,
        &resolved,
        &paragraphs,
        input.align,
        &output.galley,
        output.galley_pos,
    );
    for marker in &markers {
        coursecraft_render::paint_marker(ui.painter(), marker, input.text_color);
    }
}
