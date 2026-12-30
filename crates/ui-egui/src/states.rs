//! States side panel section: lists normal and custom states with add, edit, delete, and initial state.

use crate::Editor;
use crate::languages::{PropertyLanguage, PropertyTranslation};
use crate::properties::{color_swatch_picker, is_committed, mark_color_picked};
use coursecraft_course::{
    Action, Color, Condition, Course, Event, Object, ObjectKind, Size, Slide, StateDef, Trigger,
    Value,
};
use coursecraft_render::{
    DrawItem, Highlight, SlideTransform, compose_object_items, icon, paint, parse_color,
};
use egui::{
    Align2, Color32, CornerRadius, FontId, Rect, Response, RichText, Sense, Stroke, StrokeKind,
    TextEdit, Ui, Vec2, pos2, vec2,
};
use serde_json::Value as Json;
use std::collections::HashMap;

pub const SUGGESTED_STATE_NAMES: &[&str] = &["visited", "selected", "disabled", "hover", "down"];

const MAX_STATE_NAME_LEN: usize = 64;
const CARD_WIDTH: f32 = 140.0;
/// Space between two state cards.
const CARD_GAP: f32 = 8.0;
/// Tallest card. In a low panel the picture shrinks and the name row stays whole.
const CARD_HEIGHT: f32 = 128.0;
const CARD_MIN_HEIGHT: f32 = 84.0;
const THUMB_WIDTH: f32 = 120.0;
/// Height of a card that is not its picture: the margins and the name row.
const CARD_CHROME: f32 = 48.0;
/// Room under the cards for the horizontal scroll bar.
const STRIP_BAR: f32 = 10.0;

/// The name the interface shows for a state: a built-in one capitalised and translated,
/// an author's own as typed. The stored name is unchanged.
pub(crate) fn state_label(name: &str) -> std::borrow::Cow<'_, str> {
    if name == "normal" {
        return std::borrow::Cow::Borrowed(crate::tc!("object state", "Normal"));
    }
    builtin_state_label(name).map_or(std::borrow::Cow::Borrowed(name), |label| {
        std::borrow::Cow::Borrowed(crate::tl!(label))
    })
}

/// The English label of a built-in state.
fn builtin_state_label(name: &str) -> Option<&'static str> {
    Some(match name {
        "normal" => "Normal",
        "hidden" => "Hidden",
        "hover" => "Hover",
        "down" => "Down",
        "selected" => "Selected",
        "visited" => "Visited",
        "disabled" => "Disabled",
        "drag_over" => "Drag over",
        "drop_correct" => "Drop correct",
        "drop_incorrect" => "Drop incorrect",
        _ => return None,
    })
}

/// The name to store for a typed one. The label of a built-in state means that state, so
/// an object cannot get two states that read the same and behave differently.
fn typed_state_name(typed: &str) -> String {
    let typed = typed.trim();
    let lower = typed.to_lowercase();
    coursecraft_course::AUTO_BUILTIN_STATES
        .iter()
        .find(|name| {
            builtin_state_label(name).is_some_and(|label| {
                lower == label.to_lowercase() || lower == crate::tl!(label).to_lowercase()
            })
        })
        .map_or_else(|| typed.to_owned(), |name| (*name).to_owned())
}

/// [`typed_state_name`] for a rename. Text left as it was shown keeps the stored name.
fn renamed_state_name(typed: &str, old_name: &str) -> String {
    let typed = typed.trim();
    if typed == old_name || typed == state_label(old_name) {
        old_name.to_owned()
    } else {
        typed_state_name(typed)
    }
}

/// Edit buffers for a single custom state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StateEditBuffer {
    pub name: String,
    pub fill_hex: String,
    pub text_override: String,

    pub fill_rect: Option<Rect>,
    pub text_rect: Option<Rect>,
    pub delete_rect: Option<Rect>,
    pub set_initial_rect: Option<Rect>,
    pub preview_rect: Option<Rect>,
}

/// Pending confirmation to rename an automatic built-in state to a custom name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingBuiltinRename {
    pub slide_id: String,
    pub object_id: String,
    pub from: String,
    pub to: String,
}

/// Interaction and edit state for the States panel.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StatesState {
    pub last_synced_revision: crate::SyncRevision,
    pub last_synced_selection: crate::Selection,

    pub new_state_name: String,
    pub show_new_state_input: bool,
    /// The name field opened this frame and takes the keyboard.
    pub new_state_just_opened: bool,
    /// The panel has no room for the add tile: the cards' menus add states.
    pub add_in_card_menu: bool,
    /// The object and state whose card was last scrolled into view.
    pub shown_card: Option<(String, String)>,
    pub focus_override_bar: bool,
    pub renaming_state: Option<String>,
    pub rename_buffer: String,
    pub rename_just_started: bool,
    pub pending_builtin_rename: Option<PendingBuiltinRename>,
    pub card_strip_focused: bool,
    pub edit_buffers: HashMap<String, StateEditBuffer>,
    /// The canvas language the buffers were filled in.
    language: Option<String>,
    /// By state name, the translation its Text buffer holds.
    texts: HashMap<String, PropertyTranslation>,
    pub delete_error: Option<(String, String)>,

    // Tracked rects for test interaction
    pub edit_toggle_rect: Option<Rect>,
    pub new_state_name_rect: Option<Rect>,
    pub add_button_rect: Option<Rect>,
    pub add_from_pictures_rect: Option<Rect>,
    pub state_row_rects: HashMap<String, Rect>,
    pub builtin_badge_rects: HashMap<String, Rect>,

    /// Composed state cards by (object id, state name): see [`ThumbCard`].
    pub thumb_cards: HashMap<(String, String), ThumbCard>,

    /// State card currently hovered outside Edit-State Mode (ephemeral, never saved).
    pub hovered_state_preview: Option<String>,
    /// `egui::Context::cumulative_pass_nr()` when `hovered_state_preview` was last refreshed.
    pub hovered_state_pass: Option<u64>,
}

impl StatesState {
    /// Clear any ephemeral state-card hover preview.
    pub fn clear_hovered_state_preview(&mut self) {
        self.hovered_state_preview = None;
        self.hovered_state_pass = None;
    }

    /// Clear any pending built-in rename confirmation or active inline state rename.
    pub fn clear_rename_state(&mut self) {
        self.pending_builtin_rename = None;
        self.renaming_state = None;
        self.rename_buffer.clear();
        self.rename_just_started = false;
    }

    /// Clear a stale hover preview after all panels have rendered on this pass
    /// (for example when the States panel was hidden, collapsed, or switched away),
    /// requesting a repaint so the canvas restores immediately.
    pub fn clear_stale_hovered_state_preview(&mut self, ctx: &egui::Context) {
        if self.hovered_state_preview.is_some()
            && self.hovered_state_pass != Some(ctx.cumulative_pass_nr())
        {
            self.clear_hovered_state_preview();
            ctx.request_repaint();
        }
    }

    /// Re-sync edit buffers with current course data if selection or revision changed.
    pub fn sync(&mut self, course: &Course, selection: &crate::Selection, revision: u64) {
        if self.last_synced_revision.is(revision) && &self.last_synced_selection == selection {
            return;
        }
        self.last_synced_revision.set(revision);
        self.last_synced_selection = selection.clone();
        self.delete_error = None;
        self.texts.clear();

        let Some(slide) = course.slide(&selection.slide) else {
            self.edit_buffers.clear();
            return;
        };
        let Some(ref obj_id) = selection.object else {
            self.edit_buffers.clear();
            return;
        };
        let Some((obj, _)) = slide.object(obj_id) else {
            self.edit_buffers.clear();
            return;
        };

        // Retain only buffers for existing states
        let current_names: Vec<String> = obj.states.iter().map(|s| s.name.clone()).collect();
        self.edit_buffers.retain(|k, _| current_names.contains(k));

        for state in &obj.states {
            let buf = self.edit_buffers.entry(state.name.clone()).or_default();
            buf.name = state.name.clone();
            buf.fill_hex = state.fill.as_ref().map(|c| c.0.clone()).unwrap_or_default();
            buf.text_override = state_plain_text(state).unwrap_or_default();
        }
    }
}

/// Fill the Text buffers with the shown language's words, when the canvas shows
/// another language. A language change stores what was typed first.
fn sync_states(editor: &mut Editor) {
    let tag = editor
        .ui
        .languages
        .canvas_language(&editor.session.course)
        .map(ToOwned::to_owned);
    if editor.ui.states.language != tag {
        flush_pending_edits(editor);
        editor.ui.states.language.clone_from(&tag);
        editor.ui.states.last_synced_revision = Default::default();
    }
    let revision = editor.session.revision;
    let fresh = !editor.ui.states.last_synced_revision.is(revision)
        || editor.ui.states.last_synced_selection != editor.selection;
    editor
        .ui
        .states
        .sync(&editor.session.course, &editor.selection, revision);
    let (true, Some(tag), Some(object)) = (fresh, tag, editor.selection.object.clone()) else {
        return;
    };
    let texts = editor
        .ui
        .course
        .languages
        .texts(&editor.session.course, revision, &tag);
    let language = PropertyLanguage {
        course: &editor.session.course,
        tag: &tag,
        texts: texts.as_slice(),
    };
    let states = &mut editor.ui.course.states;
    for (name, buf) in &mut states.edit_buffers {
        let field = format!("state/{name}/text");
        if let Some(translation) = language.object(&editor.selection.slide, &object, &field) {
            PropertyLanguage::sync_field(Some(translation.clone()), &mut buf.text_override);
            states.texts.insert(name.clone(), translation);
        }
    }
}

/// Runs for a state whose text is replaced from the States panel's Text field: the new
/// text keeps the formatting of the state's first run, or of the object's first run when
/// the state has none (GitHub #33). `None` when neither has runs, so the text takes the
/// box style as before.
pub(crate) fn restyled_state_runs(
    state: &StateDef,
    kind: &ObjectKind,
    new_text: &str,
) -> Option<Vec<coursecraft_course::TextRun>> {
    let base_runs: &[coursecraft_course::TextRun] = match kind {
        ObjectKind::Text { runs, .. } => runs,
        ObjectKind::Shape { text: Some(t), .. } => &t.runs,
        _ => &[],
    };
    let template = state
        .runs
        .as_deref()
        .and_then(<[coursecraft_course::TextRun]>::first)
        .or_else(|| base_runs.first())?;
    let mut run = template.clone();
    run.text = new_text.to_owned();
    Some(vec![run])
}

pub(crate) fn state_plain_text(state: &StateDef) -> Option<String> {
    if let Some(runs) = &state.runs
        && !runs.is_empty()
    {
        return Some(runs.iter().map(|r| r.text.as_str()).collect());
    }
    state.text.clone()
}

/// Effective runs for a state, matching `coursecraft_render::compose::resolve_state_text_runs`:
/// the state's own `runs` (including an explicit empty `Some(&[])`, which clears base
/// runs so the text takes the box style), else `state.text` styled with the first base
/// run (clearing any link), else `base_runs`.
pub(crate) fn effective_state_runs<'a>(
    state: &'a StateDef,
    base_runs: &'a [coursecraft_course::TextRun],
) -> std::borrow::Cow<'a, [coursecraft_course::TextRun]> {
    if let Some(runs) = state.runs.as_deref() {
        return std::borrow::Cow::Borrowed(runs);
    }
    if let Some(text) = state.text.as_deref() {
        if let Some(first) = base_runs.first() {
            let mut run = first.clone();
            run.text = text.to_owned();
            run.link = None;
            return std::borrow::Cow::Owned(vec![run]);
        }
        return std::borrow::Cow::Borrowed(&[]);
    }
    std::borrow::Cow::Borrowed(base_runs)
}

fn show_state_color_field(
    ui: &mut Ui,
    label: &str,
    color_hex: &mut String,
    id_salt: &str,
) -> (Response, bool) {
    ui.horizontal(|ui| {
        let p = coursecraft_render::palette(ui.ctx());
        ui.label(label);
        let picked = color_swatch_picker(ui, color_hex, id_salt, 16.0, 2);
        let r = crate::widgets::text_field(
            ui,
            TextEdit::singleline(color_hex)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt(id_salt)
                // Wide enough for "#RRGGBB" after the field's own padding.
                .desired_width(86.0),
        );
        if picked {
            mark_color_picked(&r);
        }
        let is_valid = color_hex.trim().is_empty()
            || parse_color(&Color(color_hex.trim().to_owned())).is_some();
        if !is_valid {
            ui.colored_label(p.danger, crate::tl!("Invalid"));
        }
        (r, is_valid)
    })
    .inner
}

fn state_limit_tooltip() -> String {
    craft_i18n::fmt(
        crate::tl!("This object already has the maximum of {n} states."),
        &[("n", &coursecraft_course::MAX_STATES_PER_OBJECT.to_string())],
    )
}

fn validate_new_state_name(trimmed: &str, existing: &[StateDef]) -> Result<(), String> {
    if existing.len() >= coursecraft_course::MAX_STATES_PER_OBJECT {
        return Err(state_limit_tooltip());
    }
    if trimmed.is_empty() {
        return Err(crate::tl!("State name cannot be empty").to_owned());
    }
    if trimmed.eq_ignore_ascii_case("normal") {
        return Err(crate::tl!("'normal' is a built-in state name").to_owned());
    }
    if trimmed.eq_ignore_ascii_case("hidden") {
        return Err(
            crate::tl!("Hidden is built in — choose it in Initial or a trigger").to_owned(),
        );
    }
    if trimmed.chars().count() > MAX_STATE_NAME_LEN {
        return Err(craft_i18n::fmt(
            crate::tl!("State name cannot exceed {n} characters"),
            &[("n", &MAX_STATE_NAME_LEN.to_string())],
        ));
    }
    if existing.iter().any(|s| s.name == trimmed) {
        return Err(craft_i18n::fmt(
            crate::tl!("State '{name}' already exists"),
            &[("name", &state_label(trimmed))],
        ));
    }
    Ok(())
}

fn condition_references_state(cond: &Condition, obj_id: &str, state_name: &str) -> bool {
    match cond {
        Condition::ObjectState { object, state, .. } => object == obj_id && state == state_name,
        Condition::All(list) | Condition::Any(list) => list
            .iter()
            .any(|c| condition_references_state(c, obj_id, state_name)),
        Condition::Not(inner) => condition_references_state(inner, obj_id, state_name),
        Condition::Compare { .. } | Condition::ObjectVisited { .. } => false,
    }
}

fn trigger_references_state(trig: &Trigger, obj_id: &str, state_name: &str) -> bool {
    let in_event = matches!(
        &trig.when,
        Event::StateChanges { object, to: Some(to) } if object == obj_id && to == state_name
    );
    let in_action = matches!(
        &trig.action,
        Action::ChangeState { object, state } if object == obj_id && state == state_name
    );
    let in_cond = trig
        .condition
        .as_ref()
        .is_some_and(|c| condition_references_state(c, obj_id, state_name));
    in_event || in_action || in_cond
}

pub(crate) fn state_delete_blocker(
    slide: &Slide,
    obj_id: &str,
    state_name: &str,
    initial_state: &str,
) -> Option<String> {
    if initial_state == state_name {
        return Some(craft_i18n::fmt(
            crate::tl!("Cannot delete '{name}': it is the object's initial state"),
            &[("name", &state_label(state_name))],
        ));
    }
    let used_by_trigger = slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .any(|t| trigger_references_state(t, obj_id, state_name));
    if used_by_trigger {
        return Some(craft_i18n::fmt(
            crate::tl!("Cannot delete '{name}': referenced by a trigger"),
            &[("name", &state_label(state_name))],
        ));
    }
    let used_by_question = slide
        .question
        .as_ref()
        .and_then(|q| q.correct_when.as_ref())
        .is_some_and(|c| condition_references_state(c, obj_id, state_name));
    if used_by_question {
        return Some(craft_i18n::fmt(
            crate::tl!("Cannot delete '{name}': referenced by the slide question"),
            &[("name", &state_label(state_name))],
        ));
    }
    if state_locks_navigation(slide, obj_id, state_name) {
        return Some(state_used_by_lock(state_name));
    }
    if let Some((group, _)) = slide.interactive_group_of_object(obj_id)
        && !matches!(state_name, "normal" | "hidden" | "disabled")
    {
        let other_member_has_state = slide
            .group_members(&group.id)
            .into_iter()
            .filter(|m| m.id != obj_id)
            .any(|m| m.states.iter().any(|s| s.name == state_name));
        if !other_member_has_state {
            if group.initial_state == state_name {
                return Some(craft_i18n::fmt(
                    crate::tl!("Cannot delete '{name}': it is the button group's initial state"),
                    &[("name", &state_label(state_name))],
                ));
            }
            let used_by_group_trigger = slide
                .triggers
                .iter()
                .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
                .any(|t| trigger_references_state(t, &group.id, state_name));
            if used_by_group_trigger {
                return Some(craft_i18n::fmt(
                    crate::tl!("Cannot delete '{name}': referenced by a trigger"),
                    &[("name", &state_label(state_name))],
                ));
            }
            let used_by_group_question = slide
                .question
                .as_ref()
                .and_then(|q| q.correct_when.as_ref())
                .is_some_and(|c| condition_references_state(c, &group.id, state_name));
            if used_by_group_question {
                return Some(craft_i18n::fmt(
                    crate::tl!("Cannot delete '{name}': referenced by the slide question"),
                    &[("name", &state_label(state_name))],
                ));
            }
            if state_locks_navigation(slide, &group.id, state_name) {
                return Some(state_used_by_lock(state_name));
            }
        }
    }
    None
}

/// Whether a condition that locks the slide's Next or Previous names the state.
fn state_locks_navigation(slide: &Slide, target: &str, state_name: &str) -> bool {
    slide
        .lock_conditions()
        .any(|condition| condition_references_state(condition, target, state_name))
}

fn state_used_by_lock(state_name: &str) -> String {
    craft_i18n::fmt(
        crate::tl!("Cannot delete '{name}': it decides whether Next or Previous is locked"),
        &[("name", &state_label(state_name))],
    )
}

/// Buffered States panel edits collected against a pre-flush course snapshot.
pub(crate) struct PendingEdits {
    actions: Vec<(&'static str, Json)>,
    renamed: Option<(String, String)>,
    pending_builtin_rename: Option<PendingBuiltinRename>,
    clear_renaming: bool,
}

impl PendingEdits {
    /// The commands a flush would run. A rename that waits for the author's
    /// confirmation is not one of them.
    pub(crate) fn into_commands(self) -> Vec<(&'static str, Json)> {
        self.actions
    }
}

/// Flush any buffered States panel edits (fill color, text override, or active rename)
/// before a selection change, dock switch, or save/close, provided no external
/// command has already advanced `session.revision`.
pub(crate) fn flush_pending_edits(editor: &mut Editor) {
    let pending = collect_pending_edits(editor, editor.session.revision);
    apply_pending_edits(editor, pending);
}

pub(crate) fn collect_pending_edits(editor: &Editor, expected_rev: u64) -> PendingEdits {
    let empty = PendingEdits {
        actions: Vec::new(),
        renamed: None,
        pending_builtin_rename: None,
        clear_renaming: false,
    };
    if !editor.ui.states.last_synced_revision.is(expected_rev)
        || editor.ui.states.last_synced_selection.slide.is_empty()
    {
        return empty;
    }
    let prev_slide_id = editor.ui.states.last_synced_selection.slide.clone();
    let Some(prev_obj_id) = editor.ui.states.last_synced_selection.object.clone() else {
        return empty;
    };
    let Some(slide) = editor.session.course.slide(&prev_slide_id) else {
        return empty;
    };
    let Some((obj, _)) = slide.object(&prev_obj_id) else {
        return empty;
    };

    let state_fill_allowed = match &obj.kind {
        ObjectKind::Button { .. } | ObjectKind::Shape { .. } => true,
        ObjectKind::Path { path } => path.closed,
        _ => false,
    };
    let allows_state_text = match &obj.kind {
        ObjectKind::Text { .. } | ObjectKind::Button { .. } => true,
        ObjectKind::Shape { shape, .. } => coursecraft_course::shape_allows_text(*shape),
        _ => false,
    };

    let mut actions: Vec<(&'static str, Json)> = Vec::new();
    for state in &obj.states {
        let Some(buf) = editor.ui.states.edit_buffers.get(&state.name) else {
            continue;
        };
        let mut updated = state.clone();
        let mut changed = false;

        if state_fill_allowed {
            let fill_trimmed = buf.fill_hex.trim();
            let fill_valid =
                fill_trimmed.is_empty() || parse_color(&Color(fill_trimmed.to_owned())).is_some();
            if fill_valid {
                let new_fill = if fill_trimmed.is_empty() {
                    None
                } else {
                    Some(Color(fill_trimmed.to_owned()))
                };
                // A solid fill shadows a gradient `fill_style` (ST-05), so setting one
                // must clear the state's own gradient or the edit is invisible (BH-A12).
                let clears_fill_style = new_fill.is_some() && updated.fill_style.is_some();
                if new_fill != updated.fill || clears_fill_style {
                    if new_fill.is_some() {
                        updated.fill_style = None;
                    }
                    updated.fill = new_fill;
                    changed = true;
                }
            }
        }

        let translation = editor.ui.states.texts.get(&state.name).cloned();
        if allows_state_text
            && !PropertyLanguage::flush_field(translation, &buf.text_override, &mut actions)
        {
            let new_text = if buf.text_override.trim().is_empty() {
                None
            } else {
                Some(buf.text_override.clone())
            };
            if new_text != state_plain_text(&updated) {
                let restyled = new_text
                    .as_deref()
                    .and_then(|t| restyled_state_runs(&updated, &obj.kind, t));
                updated.text = new_text;
                updated.runs = restyled;
                changed = true;
            }
        }

        if changed && let Ok(state_val) = serde_json::to_value(&updated) {
            actions.push((
                "object.update_state",
                serde_json::json!({
                    "slide": prev_slide_id,
                    "object": prev_obj_id,
                    "state": state_val,
                }),
            ));
        }
    }

    let clear_renaming = editor.ui.states.renaming_state.is_some();
    let mut renamed = None;
    let mut pending_builtin_rename = None;
    if let Some(old_name) = editor.ui.states.renaming_state.as_ref() {
        let trimmed = renamed_state_name(&editor.ui.states.rename_buffer, old_name);
        if !trimmed.is_empty()
            && trimmed != *old_name
            && obj.states.iter().any(|s| s.name == *old_name)
        {
            let other_states: Vec<StateDef> = obj
                .states
                .iter()
                .filter(|s| s.name != *old_name)
                .cloned()
                .collect();
            if validate_new_state_name(&trimmed, &other_states).is_ok() {
                if coursecraft_course::is_auto_builtin_state(old_name)
                    && !coursecraft_course::is_auto_builtin_state(&trimmed)
                {
                    pending_builtin_rename = Some(PendingBuiltinRename {
                        slide_id: prev_slide_id,
                        object_id: prev_obj_id,
                        from: old_name.clone(),
                        to: trimmed,
                    });
                } else {
                    actions.push((
                        "object.rename_state",
                        serde_json::json!({
                            "slide": prev_slide_id,
                            "object": prev_obj_id,
                            "from": old_name,
                            "to": trimmed,
                        }),
                    ));
                    renamed = Some((old_name.clone(), trimmed));
                }
            }
        }
    }

    PendingEdits {
        actions,
        renamed,
        pending_builtin_rename,
        clear_renaming,
    }
}

pub(crate) fn apply_pending_edits(editor: &mut Editor, mut pending: PendingEdits) {
    if pending.clear_renaming {
        editor.ui.states.renaming_state = None;
    }
    if let Some(req) = pending.pending_builtin_rename {
        editor.ui.states.pending_builtin_rename = Some(req);
    }
    if !pending.actions.is_empty() {
        let rev_before = editor.session.revision;
        if pending.actions.len() > 1 {
            let steps: Vec<(String, Json)> = pending
                .actions
                .into_iter()
                .map(|(cmd, params)| (cmd.to_owned(), params))
                .collect();
            editor.run_batch(&steps);
        } else if let Some((cmd, params)) = pending.actions.pop() {
            editor.run(cmd, params);
        }
        if editor.session.revision != rev_before {
            if editor.ui.states.language.is_none() {
                editor
                    .ui
                    .states
                    .last_synced_revision
                    .set(editor.session.revision);
            }
            if let Some((old_name, new_name)) = pending.renamed {
                if editor.ui.preview_state.as_deref() == Some(old_name.as_str()) {
                    editor.ui.preview_state = Some(new_name.clone());
                }
                if let Some(session) = editor.ui.editing_state.as_mut()
                    && session.state_name == old_name
                {
                    session.state_name = new_name.clone();
                }
                if let Some(mut buf) = editor.ui.states.edit_buffers.remove(&old_name) {
                    buf.name = new_name.clone();
                    editor.ui.states.edit_buffers.insert(new_name.clone(), buf);
                }
                if !coursecraft_course::is_auto_builtin_state(&old_name)
                    && coursecraft_course::is_auto_builtin_state(&new_name)
                {
                    set_builtin_rename_notice(editor, &new_name);
                }
            }
        }
    }
}

fn set_builtin_rename_notice(editor: &mut Editor, new_name: &str) {
    editor.set_status(craft_i18n::fmt(
        crate::tl!("State \u{201c}{name}\u{201d} will now react automatically"),
        &[("name", &state_label(new_name))],
    ));
}

fn try_commit_state_rename(
    editor: &mut Editor,
    actions: &mut Vec<(&'static str, Json)>,
    slide_id: &str,
    obj_id: &str,
    from: &str,
    to: &str,
) {
    if coursecraft_course::is_auto_builtin_state(from)
        && !coursecraft_course::is_auto_builtin_state(to)
    {
        editor.ui.states.pending_builtin_rename = Some(PendingBuiltinRename {
            slide_id: slide_id.to_owned(),
            object_id: obj_id.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
        });
        editor.ui.states.renaming_state = None;
        editor.ui.states.rename_just_started = false;
        return;
    }

    actions.push((
        "object.rename_state",
        serde_json::json!({
            "slide": slide_id,
            "object": obj_id,
            "from": from,
            "to": to,
        }),
    ));
    if editor.ui.preview_state.as_deref() == Some(from) {
        editor.ui.preview_state = Some(to.to_owned());
    }
    if let Some(session) = editor.ui.editing_state.as_mut()
        && session.state_name == from
    {
        session.state_name = to.to_owned();
    }
    editor.ui.states.renaming_state = None;
    editor.ui.states.rename_just_started = false;
    if !coursecraft_course::is_auto_builtin_state(from)
        && coursecraft_course::is_auto_builtin_state(to)
    {
        set_builtin_rename_notice(editor, to);
    }
}

/// Modal confirmation shown when renaming an automatic built-in state to a custom name.
pub(crate) fn show_pending_rename_modal(editor: &mut Editor, ctx: &egui::Context) {
    let Some(req) = editor.ui.states.pending_builtin_rename.clone() else {
        return;
    };
    let still_exists = editor
        .session
        .course
        .slide(&req.slide_id)
        .and_then(|s| s.object(&req.object_id))
        .is_some_and(|(o, _)| o.has_state(&req.from));
    if !still_exists {
        editor.ui.states.pending_builtin_rename = None;
        return;
    }

    let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    let choice = crate::dialog::confirm(
        ctx,
        egui::Id::unique("confirm_builtin_state_rename"),
        crate::tl!("Rename built-in state?"),
        crate::tl!("This state will no longer change automatically."),
        crate::dialog::Actions::cancel_and(crate::tl!("Rename state")),
    );
    let confirm = enter || choice == Some(crate::dialog::Action::Primary);
    let cancel = !confirm && choice.is_some();

    if confirm {
        let rev_before = editor.session.revision;
        editor.run(
            "object.rename_state",
            serde_json::json!({
                "slide": req.slide_id,
                "object": req.object_id,
                "from": req.from,
                "to": req.to,
            }),
        );
        if editor.session.revision != rev_before {
            let same_selected = editor.selection.slide == req.slide_id
                && editor.selection.object.as_deref() == Some(req.object_id.as_str());
            if same_selected && editor.ui.preview_state.as_deref() == Some(req.from.as_str()) {
                editor.ui.preview_state = Some(req.to.clone());
            }
            if let Some(session) = editor.ui.editing_state.as_mut()
                && session.slide_id == req.slide_id
                && session.object_id == req.object_id
                && session.state_name == req.from
            {
                session.state_name = req.to.clone();
            }
            if same_selected && let Some(mut buf) = editor.ui.states.edit_buffers.remove(&req.from)
            {
                buf.name = req.to.clone();
                editor.ui.states.edit_buffers.insert(req.to, buf);
            }
        }
        editor.ui.states.pending_builtin_rename = None;
    } else if cancel {
        editor.ui.states.pending_builtin_rename = None;
    }
}

/// The value an input object reads on the authoring canvas: the variable's
/// default, or `None` when the course has no such variable yet.
pub(crate) fn course_input_value<'a>(course: &'a Course, obj: &Object) -> Option<&'a Value> {
    obj.kind
        .input_variable()
        .and_then(|(name, _)| course.variable(name).map(|def| &def.value))
}

/// Compact "States" section in the Format inspector: `Initial` combo + `Open States tab (N)` link.
pub fn show_compact_states_section(
    editor: &mut Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return;
    };
    let Some(ref obj_id) = editor.selection.object else {
        return;
    };
    let Some((obj, _)) = slide.object(obj_id) else {
        return;
    };

    let slide_id = slide.id.clone();
    let obj_id_str = obj.id.clone();
    let mut initial_state = obj.initial_state.clone();
    let mut available_states: Vec<String> = vec!["normal".to_owned(), "hidden".to_owned()];
    for s in &obj.states {
        if !available_states.iter().any(|existing| existing == &s.name) {
            available_states.push(s.name.clone());
        }
    }

    crate::properties::inspector_row(ui, "Initial", |ui| {
        let rem_w = ui.available_width().max(30.0);
        crate::widgets::styled_combo(ui, "prop_initial_state", rem_w)
            .selected_text(state_label(&initial_state))
            .show_ui(ui, |ui| {
                for state in &available_states {
                    if ui
                        .selectable_value(&mut initial_state, state.clone(), state_label(state))
                        .clicked()
                        && initial_state != obj.initial_state
                    {
                        actions.push((
                            "object.update",
                            serde_json::json!({
                                "slide": slide_id,
                                "object": obj_id_str,
                                "initial_state": state,
                            }),
                        ));
                    }
                }
            });
    });

    // Button sets: radio behaviour for the built-in "selected" state.
    let is_button = matches!(obj.kind, coursecraft_course::ObjectKind::Button { .. });
    let has_selected = obj.states.iter().any(|s| s.name == "selected");
    if is_button || has_selected || obj.button_set.is_some() {
        show_button_set_row(ui, slide, obj, actions);
    }

    let custom_count = obj.states.len();
    let open_label = if custom_count == 0 {
        crate::tl!("Open States tab").to_owned()
    } else {
        craft_i18n::fmt(
            crate::tl!("Open States tab ({n})"),
            &[("n", &custom_count.to_string())],
        )
    };
    crate::properties::inspector_row(ui, "States", |ui| {
        if ui
            .add(egui::Button::new(open_label).min_size(vec2(0.0, 24.0)))
            .clicked()
        {
            crate::dock::request_bottom_tab(editor, crate::BottomTab::States);
        }
    });
}

/// The "Selection group" inspector row: type a name, or pick one already used on the slide.
/// An empty name leaves the set. Edits go through `object.set_button_set` so joining a set
/// automatically adds a theme-derived `selected` state when missing.
fn show_button_set_row(
    ui: &mut Ui,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let current = obj.button_set.clone().unwrap_or_default();
    let mut names: Vec<String> = slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
        .filter_map(|o| o.button_set.clone())
        .filter(|n| !n.trim().is_empty())
        .collect();
    names.sort();
    names.dedup();
    let buffer_id = ui.make_persistent_id(("button_set_edit", obj.id.as_str()));
    let mut commit: Option<String> = None;
    crate::properties::inspector_row(ui, "Selection group", |ui| {
        let mut text: String = ui
            .data_mut(|d| d.get_temp::<String>(buffer_id))
            .unwrap_or_else(|| current.clone());
        let width = (ui.available_width() - 30.0).max(30.0);
        let response = crate::widgets::text_field(
            ui,
            egui::TextEdit::singleline(&mut text)
                .align(egui::Align2::LEFT_CENTER)
                .desired_width(width)
                .char_limit(coursecraft_course::BUTTON_SET_MAX_NAME)
                .hint_text(crate::tl!("None")),
        )
        .on_hover_text(crate::tl!(
            "Buttons with the same set name act as radio buttons: choosing one deselects the others."
        ));
        if response.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(buffer_id));
            if text.trim() != current {
                commit = Some(text.trim().to_owned());
            }
        } else if response.has_focus() || response.changed() {
            ui.data_mut(|d| d.insert_temp(buffer_id, text.clone()));
        }
        if !names.is_empty() {
            ui.menu_button(crate::glyphs::caret(), |ui| {
                for name in &names {
                    if ui.selectable_label(*name == current, name).clicked() {
                        commit = Some(name.clone());
                        ui.data_mut(|d| d.remove::<String>(buffer_id));
                        ui.close();
                    }
                }
                if !current.is_empty() && ui.button(crate::tl!("Remove from set")).clicked() {
                    commit = Some(String::new());
                    ui.data_mut(|d| d.remove::<String>(buffer_id));
                    ui.close();
                }
            });
        }
    });
    if let Some(name) = commit {
        actions.push((
            "object.set_button_set",
            serde_json::json!({
                "slide": slide.id,
                "object": obj.id,
                "button_set": if name.is_empty() { Json::Null } else { Json::String(name) },
            }),
        ));
    }
}

fn paint_checkerboard(painter: &egui::Painter, rect: Rect, is_dark: bool) {
    let cell = 6.0;
    let a = if is_dark {
        Color32::from_gray(46)
    } else {
        Color32::from_gray(236)
    };
    let b = if is_dark {
        Color32::from_gray(58)
    } else {
        Color32::from_gray(220)
    };
    let cols = (rect.width() / cell).ceil() as i32;
    let rows = (rect.height() / cell).ceil() as i32;
    for r in 0..rows {
        for c in 0..cols {
            let x0 = rect.min.x + c as f32 * cell;
            let y0 = rect.min.y + r as f32 * cell;
            let cell_rect = Rect::from_min_max(
                pos2(x0, y0),
                pos2((x0 + cell).min(rect.max.x), (y0 + cell).min(rect.max.y)),
            );
            let fill = if (r + c) % 2 == 0 { a } else { b };
            painter.rect_filled(cell_rect, CornerRadius::ZERO, fill);
        }
    }
}

fn object_needs_checkerboard(obj: &Object, state_name: &str) -> bool {
    if matches!(obj.kind, ObjectKind::Image { .. }) {
        return true;
    }
    if state_name != "normal"
        && let Some(st) = obj.states.iter().find(|s| s.name == state_name)
        && let Some(ref fill) = st.fill
        && let Some(c) = parse_color(fill)
    {
        return c.a() < 255;
    }
    match &obj.kind {
        ObjectKind::Button { fill, .. } | ObjectKind::Shape { fill, .. } => {
            parse_color(fill).is_some_and(|c| c.a() < 255)
        }
        ObjectKind::Path { path } => path
            .fill
            .as_ref()
            .and_then(parse_color)
            .is_some_and(|c| c.a() < 255),
        _ => false,
    }
}

/// Compose the parent object + any `StateExtra` items for a state thumbnail card.
pub(crate) fn compose_thumbnail_items(
    course: &Course,
    obj: &Object,
    state_name: &str,
) -> Vec<DrawItem> {
    let mut items = compose_object_items(
        obj,
        state_name,
        Some(&course.theme),
        course_input_value(course, obj),
    );
    coursecraft_render::mirror_video_bars(course, &mut items);
    for item in &mut items {
        coursecraft_render::stamp_authoring_chart_context(course, item);
    }
    items
}

/// Cards kept composed; a stale or oversized cache is dropped whole.
const MAX_CACHED_CARDS: usize = 64;

/// One state card's composed items, with what they were composed from.
#[derive(Debug, Clone, PartialEq)]
pub struct ThumbCard {
    revision: u64,
    media_generation: u64,
    obj: Object,
    /// The items moved to the origin, and the size they fit in; `None` when
    /// the card draws nothing.
    items: Option<(Vec<DrawItem>, f32, f32)>,
}

fn compose_thumb_card(editor: &Editor, obj: &Object, state_name: &str) -> ThumbCard {
    let mut card = ThumbCard {
        revision: editor.session.revision,
        media_generation: editor.media.generation(),
        obj: obj.clone(),
        items: None,
    };
    let mut items = compose_thumbnail_items(&editor.session.course, obj, state_name);
    if items.is_empty() {
        return card;
    }
    crate::canvas::missing_images_as_placeholders(
        &mut items,
        &editor.media,
        Some(editor.media.index()),
    );
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for it in &items {
        min_x = min_x.min(it.rect.min.x);
        min_y = min_y.min(it.rect.min.y);
        max_x = max_x.max(it.rect.max.x);
        max_y = max_y.max(it.rect.max.y);
    }
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return card;
    }
    let raw_w = (max_x - min_x).max(1.0);
    let raw_h = (max_y - min_y).max(1.0);
    let pad = (raw_w.max(raw_h) * 0.10).max(2.0);
    let origin_x = min_x - pad;
    let origin_y = min_y - pad;
    let bounds_w = (raw_w + pad * 2.0).max(1.0);
    let bounds_h = (raw_h + pad * 2.0).max(1.0);
    for it in &mut items {
        it.rect = it.rect.translate(vec2(-origin_x, -origin_y));
    }
    card.items = Some((items, bounds_w, bounds_h));
    card
}

fn paint_state_thumbnail(
    editor: &mut Editor,
    ui: &mut Ui,
    slide: &Slide,
    obj: &Object,
    state_name: &str,
    thumb_rect: Rect,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let is_dark = ui.style().visuals.dark_mode;
    let clipped_rect = thumb_rect.intersect(ui.clip_rect());
    if !clipped_rect.is_positive() {
        return;
    }
    let painter = ui.painter_at(clipped_rect);
    crate::content_region::mark_content_region(ui.ctx(), ui.layer_id(), clipped_rect);
    let bg_color =
        parse_color(editor.session.course.slide_background(slide)).unwrap_or(Color32::WHITE);
    painter.rect_filled(
        thumb_rect,
        CornerRadius::same(coursecraft_render::RADIUS_SM as u8),
        bg_color,
    );

    if object_needs_checkerboard(obj, state_name) {
        paint_checkerboard(&painter, thumb_rect, is_dark);
    }

    #[cfg(test)]
    crate::guard_counters::note_state_thumbnail_paint(&obj.id, state_name, obj);

    if let ObjectKind::Audio { src, .. } = &obj.kind {
        painter.text(
            pos2(thumb_rect.center().x, thumb_rect.center().y - 8.0),
            Align2::CENTER_CENTER,
            icon(coursecraft_render::Icon::SpeakerHigh, 20.0).text(),
            FontId::new(20.0, egui::FontFamily::Name("phosphor".into())),
            p.text_secondary,
        );
        let file_name = src.rsplit('/').next().unwrap_or(src);
        painter.text(
            pos2(thumb_rect.center().x, thumb_rect.center().y + 14.0),
            Align2::CENTER_CENTER,
            file_name,
            FontId::proportional(10.0),
            p.text_secondary,
        );
        return;
    }

    // Composing a card is not free, and a card changes rarely: keep the
    // composed items until the course, the media or the object change.
    let key = (obj.id.clone(), state_name.to_owned());
    let revision = editor.session.revision;
    let media_generation = editor.media.generation();
    let fresh = editor.ui.states.thumb_cards.get(&key).is_some_and(|c| {
        c.revision == revision && c.media_generation == media_generation && c.obj == *obj
    });
    if !fresh {
        if editor.ui.states.thumb_cards.len() > MAX_CACHED_CARDS {
            editor.ui.states.thumb_cards.clear();
        }
        let card = compose_thumb_card(editor, obj, state_name);
        editor.ui.states.thumb_cards.insert(key.clone(), card);
    }
    let Some(card) = editor.ui.states.thumb_cards.get(&key) else {
        return;
    };
    let Some((items, bounds_w, bounds_h)) = &card.items else {
        return;
    };

    let Some(t) = SlideTransform::fit(
        thumb_rect,
        Size {
            w: bounds_w.round().max(1.0) as u32,
            h: bounds_h.round().max(1.0) as u32,
        },
    ) else {
        return;
    };
    let source = crate::MemoryMediaSource::from_store(&editor.media);
    paint(
        &painter,
        &t,
        items,
        Highlight::default(),
        Some((&mut editor.media_cache, &source)),
        Some(&editor.session.course.theme),
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn start_inline_rename(editor: &mut Editor, state_name: &str) {
    editor.ui.states.renaming_state = Some(state_name.to_owned());
    editor.ui.states.rename_buffer = state_label(state_name).into_owned();
    editor.ui.states.rename_just_started = true;
}

/// Return `true` if `state` has any visual override or explicit `clear_*` flag set.
pub(crate) fn state_has_overrides(state: &StateDef) -> bool {
    state.fill.is_some()
        || state.text.is_some()
        || state.description.is_some()
        || state.src.is_some()
        || state.fill_style.is_some()
        || state.clear_fill_style
        || state.outline.is_some()
        || state.clear_outline
        || state.text_style.is_some()
        || state.runs.is_some()
        || state.paragraphs.is_some()
        || state.autofit.is_some()
        || state.opacity.is_some()
        || state.shadow.is_some()
        || state.clear_shadow
        || state.glow.is_some()
        || state.clear_glow
        || state.crop.is_some()
        || state.clear_crop
        || state.image_shape.is_some()
        || state.clear_image_shape
        || state.rotation.is_some()
        || state.flip_h.is_some()
        || state.flip_v.is_some()
        || state.scale.is_some()
        || state.frame.is_some()
}

fn is_editable_custom_state(obj: &Object, name: &str) -> bool {
    name != "normal" && name != "hidden" && obj.states.iter().any(|s| s.name == name)
}

fn active_card_state(editor: &Editor, slide_id: &str, obj: &Object) -> String {
    if let Some(session) = editor
        .ui
        .editing_state
        .as_ref()
        .filter(|s| s.slide_id == slide_id && s.object_id == obj.id)
    {
        return session.state_name.clone();
    }
    if let Some(name) = editor.ui.preview_state.as_deref() {
        if name == "normal" {
            return "normal".to_owned();
        }
        if is_editable_custom_state(obj, name) {
            return name.to_owned();
        }
    }
    if is_editable_custom_state(obj, &obj.initial_state) {
        obj.initial_state.clone()
    } else {
        "normal".to_owned()
    }
}

fn enter_card_edit_state(editor: &mut Editor, slide_id: &str, obj_id: &str, state_name: &str) {
    editor.flush_pending_edits();
    editor.ui.crop_edit = None;
    editor.ui.crop_drag = None;
    editor.enter_edit_state(slide_id, obj_id, state_name);
}

pub(super) fn add_state_and_follow(
    editor: &mut Editor,
    slide_id: &str,
    obj: &Object,
    name: &str,
) -> bool {
    // A new state starts untouched (`fill: None`) so it inherits Normal's solid,
    // gradient, picture, or pattern fill — copying Normal's solid fill would shadow
    // a gradient `fill_style` and freeze the fill against later Normal edits (BH-A5).
    let state_def = StateDef {
        name: name.to_owned(),
        fill: None,
        text: None,
        src: None,
        ..Default::default()
    };
    let Ok(state_val) = serde_json::to_value(&state_def) else {
        return false;
    };
    if editor.ui.editing_state.is_some() {
        editor.flush_pending_edits();
    }
    let result = editor.run(
        "object.add_state",
        serde_json::json!({
            "slide": slide_id,
            "object": obj.id,
            "state": state_val,
        }),
    );
    if result.is_none() {
        return false;
    }
    if editor.ui.editing_state.is_some() {
        editor.ui.states.card_strip_focused = false;
        if let Some(session) = editor.ui.editing_state.as_mut() {
            session.state_name = name.to_owned();
            session.selected_extra = None;
        }
        editor.ui.canvas_drag = None;
        editor.ui.crop_edit = None;
        editor.ui.crop_drag = None;
    }
    editor.ui.preview_state = Some(name.to_owned());
    true
}

/// The tile after the state cards. Its menu holds every way to add a state: the built-in
/// states the object does not have yet, a named one, and one per picture.
fn show_add_state_tile(editor: &mut Editor, ui: &mut Ui, slide: &Slide, obj: &Object, size: Vec2) {
    let at_limit = obj.states.len() >= coursecraft_course::MAX_STATES_PER_OBJECT;
    if at_limit {
        editor.ui.states.show_new_state_input = false;
    }
    if editor.ui.states.show_new_state_input {
        show_new_state_form(editor, ui, slide, obj, size.y);
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let sense = if at_limit {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, !at_limit, crate::tl!("Add state"))
    });
    let radius = CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
    let hot = !at_limit && resp.hovered();
    if hot {
        ui.painter()
            .rect_filled(rect, radius, crate::widgets::hover_fill(ui, &p));
    }
    let edge = if hot { p.border_strong } else { p.border };
    ui.painter()
        .rect_stroke(rect, radius, Stroke::new(1.0, edge), StrokeKind::Inside);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        crate::tl!("+ Add state"),
        FontId::proportional(coursecraft_render::SIZE_BODY),
        if at_limit {
            p.text_disabled
        } else if hot {
            p.text
        } else {
            p.text_secondary
        },
    );
    crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
    if at_limit {
        resp.on_hover_text(state_limit_tooltip());
        return;
    }
    let resp = crate::widgets::with_pointer(resp, true);
    egui::Popup::menu(&resp).show(|ui| {
        show_add_state_menu(editor, ui, slide, obj);
    });
}

fn show_add_state_menu(editor: &mut Editor, ui: &mut Ui, slide: &Slide, obj: &Object) {
    let drop_target = is_drop_target(slide, &obj.id);
    let mut any_builtin = false;
    for name in [
        "hover",
        "down",
        "selected",
        "visited",
        "disabled",
        "drag_over",
    ] {
        if obj.has_state(name) || (name == "drag_over" && !drop_target) {
            continue;
        }
        any_builtin = true;
        if ui.button(state_label(name)).clicked() {
            add_state_and_follow(editor, &slide.id, obj, name);
            ui.close();
        }
    }
    if any_builtin {
        ui.separator();
    }
    if ui.button(crate::tl!("New state…")).clicked() {
        editor.ui.states.show_new_state_input = true;
        editor.ui.states.new_state_just_opened = true;
        ui.close();
    }
    if matches!(obj.kind, ObjectKind::Image { .. }) {
        let resp = ui.button(crate::tl!("Add states from pictures…"));
        editor.ui.states.add_from_pictures_rect = Some(resp.rect);
        if resp.clicked() {
            editor.request(crate::EditorRequest::PickStatePictures {
                slide: slide.id.clone(),
                object: obj.id.clone(),
            });
            ui.close();
        }
    }
}

/// The add tile while the author types the name of a new state.
fn show_new_state_form(editor: &mut Editor, ui: &mut Ui, slide: &Slide, obj: &Object, height: f32) {
    let p = coursecraft_render::palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(CARD_WIDTH, height), Sense::hover());
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
        Stroke::new(1.0, p.accent),
        StrokeKind::Inside,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(8.0))
            .layout(crate::i18n::column_layout()),
    );
    let ui = &mut child;
    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
    let r_name = crate::widgets::text_field(
        ui,
        TextEdit::singleline(&mut editor.ui.states.new_state_name)
            .id_salt("states_tab_new_name_edit")
            .desired_width(f32::INFINITY)
            .hint_text(crate::widgets::hint_text(ui, crate::tl!("State name")))
            .align(crate::i18n::text_edit_align()),
    );
    if std::mem::take(&mut editor.ui.states.new_state_just_opened) {
        r_name.request_focus();
    }
    editor.ui.states.new_state_name_rect = Some(r_name.rect);
    let name = typed_state_name(&editor.ui.states.new_state_name);
    let validation = validate_new_state_name(&name, &obj.states);
    let mut cancel = ui.input(|i| i.key_pressed(egui::Key::Escape))
        && (r_name.has_focus() || r_name.lost_focus());
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter))
        && (r_name.has_focus() || r_name.lost_focus());
    let mut add = false;
    ui.horizontal(|ui| {
        let add_btn = ui
            .add_enabled(
                validation.is_ok(),
                egui::Button::new(crate::tl!("Add")).min_size(vec2(0.0, 24.0)),
            )
            .on_disabled_hover_text(
                validation
                    .as_ref()
                    .err()
                    .map_or_else(|| crate::tl!("Enter a state name"), String::as_str),
            );
        editor.ui.states.add_button_rect = Some(add_btn.rect);
        add = add_btn.clicked();
        cancel |= ui
            .add(egui::Button::new(crate::tl!("Cancel")).min_size(vec2(0.0, 24.0)))
            .clicked();
    });
    if let Err(err) = &validation
        && !name.is_empty()
    {
        let message = egui::Label::new(
            RichText::new(err)
                .size(coursecraft_render::SIZE_SMALL)
                .color(p.text_secondary),
        );
        // Three lines fit the default panel; a lower one gets a single line.
        ui.add(if ui.available_height() >= 44.0 {
            message.wrap()
        } else {
            message.truncate()
        })
        .on_hover_text(err);
    }
    if cancel {
        editor.ui.states.show_new_state_input = false;
    } else if (add || enter) && validation.is_ok() {
        if add_state_and_follow(editor, &slide.id, obj, &name) {
            editor.ui.states.new_state_name.clear();
            editor.ui.states.show_new_state_input = false;
        }
    } else if enter && let Err(err) = validation {
        editor.ui.last_error = Some((err, editor.ui.current_time));
    }
}

fn select_card_state(editor: &mut Editor, obj: &Object, state_name: &str) {
    let preview = if state_name == "normal" {
        if obj.initial_state != "normal" {
            Some("normal".to_owned())
        } else {
            None
        }
    } else {
        Some(state_name.to_owned())
    };
    if editor.ui.editing_state.is_some() {
        editor.ui.states.card_strip_focused = false;
        editor.flush_pending_edits();
        if let Some(session) = editor.ui.editing_state.as_mut() {
            session.state_name = state_name.to_owned();
            session.selected_extra = None;
        }
        editor.ui.canvas_drag = None;
        editor.ui.crop_edit = None;
        editor.ui.crop_drag = None;
    } else {
        editor.ui.states.card_strip_focused = true;
    }
    editor.ui.preview_state = preview;
}

/// The width of the strip that shows as many whole cards as `available` holds, at least
/// one: a card cut at the strip's edge would cut its menu button too.
fn whole_cards_width(available: f32) -> f32 {
    let step = CARD_WIDTH + CARD_GAP;
    let lead = coursecraft_render::PANEL_MARGIN - CARD_GAP;
    lead + step * ((available - lead) / step).floor().max(1.0)
}

#[allow(clippy::too_many_arguments)]
fn show_state_card(
    editor: &mut Editor,
    ui: &mut Ui,
    slide: &Slide,
    obj: &Object,
    state_name: &str,
    display_name: &str,
    is_initial: bool,
    is_active: bool,
    custom_index: Option<usize>,
    total_custom: usize,
    card_height: f32,
    actions: &mut Vec<(&'static str, Json)>,
) -> Rect {
    let is_custom = custom_index.is_some();
    let p = coursecraft_render::palette(ui.ctx());
    let (card_rect, card_resp) =
        ui.allocate_exact_size(vec2(CARD_WIDTH, card_height), Sense::click());
    card_resp.widget_info(|| {
        let label = craft_i18n::fmt(crate::tl!("{name} state"), &[("name", display_name)]);
        egui::WidgetInfo::labeled(egui::Role::Button, true, label)
    });
    let card_hot = card_resp.hovered();

    let fill = if is_active {
        p.hover
    } else if card_hot {
        p.hover_raised
    } else {
        p.raised
    };
    let stroke = if is_active {
        Stroke::new(2.0, p.accent)
    } else if card_hot {
        Stroke::new(1.0, p.border_strong)
    } else {
        Stroke::new(1.0, p.border)
    };
    let card_radius = CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
    ui.painter()
        .rect(card_rect, card_radius, fill, stroke, StrokeKind::Inside);
    crate::widgets::paint_focus_ring(ui, card_rect, card_radius, &card_resp);
    let card_resp = crate::widgets::with_pointer(card_resp, true);

    let thumb_rect = Rect::from_min_size(
        pos2(card_rect.min.x + 10.0, card_rect.min.y + 8.0),
        vec2(THUMB_WIDTH, card_height - CARD_CHROME),
    );
    if thumb_rect.intersects(ui.clip_rect()) {
        paint_state_thumbnail(editor, ui, slide, obj, state_name, thumb_rect);
    }
    if coursecraft_course::is_auto_builtin_state(state_name) {
        let badge_text = crate::tl!("Auto");
        let font = FontId::proportional(9.5);
        let galley = ui
            .painter()
            .layout_no_wrap(badge_text.to_owned(), font, p.accent_text);
        let badge_size = vec2(galley.size().x + 8.0, galley.size().y + 2.0);
        let badge_rect = Rect::from_min_size(
            pos2(
                thumb_rect.max.x - 4.0 - badge_size.x,
                thumb_rect.min.y + 4.0,
            ),
            badge_size,
        );
        ui.painter().rect(
            badge_rect,
            CornerRadius::same(4),
            p.accent_subtle,
            Stroke::new(1.0, p.accent),
            StrokeKind::Inside,
        );
        ui.painter().galley(
            pos2(badge_rect.min.x + 4.0, badge_rect.min.y + 1.0),
            galley,
            p.accent_text,
        );
        ui.interact(
            badge_rect,
            ui.scope_id().with(("auto_state_badge", state_name)),
            Sense::hover(),
        )
        .on_hover_text(crate::tl!("Built-in state — reacts automatically"));
        editor
            .ui
            .states
            .builtin_badge_rects
            .insert(state_name.to_owned(), badge_rect);
    }

    let footer_rect = Rect::from_min_max(
        pos2(card_rect.min.x + 8.0, thumb_rect.max.y + 6.0),
        pos2(card_rect.max.x - 8.0, card_rect.max.y - 6.0),
    );
    let mut menu_clicked = false;
    let mut label_clicked = false;
    let is_renaming = is_custom && editor.ui.states.renaming_state.as_deref() == Some(state_name);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(footer_rect));
    child.horizontal(|ui| {
        let label_w = if is_initial { 48.0 } else { 88.0 };
        if is_renaming {
            let r_rename = crate::widgets::text_field(
                ui,
                TextEdit::singleline(&mut editor.ui.states.rename_buffer)
                    .align(egui::Align2::LEFT_CENTER)
                    .id_salt(format!("state_card_rename_{state_name}"))
                    .desired_width(label_w),
            );
            if editor.ui.states.rename_just_started {
                r_rename.request_focus();
                editor.ui.states.rename_just_started = false;
            }
            let esc = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            let enter = (r_rename.has_focus() || r_rename.lost_focus())
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            if esc {
                editor.ui.states.renaming_state = None;
                editor.ui.states.rename_just_started = false;
            } else if enter || r_rename.lost_focus() {
                let trimmed = renamed_state_name(&editor.ui.states.rename_buffer, state_name);
                if trimmed == state_name {
                    editor.ui.states.renaming_state = None;
                } else {
                    let other_states: Vec<StateDef> = obj
                        .states
                        .iter()
                        .filter(|s| s.name != state_name)
                        .cloned()
                        .collect();
                    match validate_new_state_name(&trimmed, &other_states) {
                        Ok(()) => {
                            try_commit_state_rename(
                                editor, actions, &slide.id, &obj.id, state_name, &trimmed,
                            );
                        }
                        Err(err) => {
                            if enter {
                                editor.ui.last_error = Some((err, editor.ui.current_time));
                            } else {
                                editor.ui.states.renaming_state = None;
                            }
                        }
                    }
                }
            }
        } else {
            let label_resp = ui
                .allocate_ui_with_layout(vec2(label_w, 24.0), crate::i18n::row_layout(), |ui| {
                    ui.set_min_width(label_w);
                    ui.add(
                        egui::Label::new(RichText::new(display_name).strong())
                            .truncate()
                            .sense(Sense::click()),
                    )
                })
                .inner
                .on_hover_text(display_name);
            let state_label =
                craft_i18n::fmt(crate::tl!("State {name}"), &[("name", display_name)]);
            label_resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Label, true, state_label.clone())
            });
            let label_resp = crate::widgets::with_pointer(label_resp, true);
            if is_custom && label_resp.double_clicked() {
                start_inline_rename(editor, state_name);
                label_clicked = true;
            } else if label_resp.clicked() {
                label_clicked = true;
                select_card_state(editor, obj, state_name);
            }
        }

        if is_initial && !is_renaming {
            egui::Frame::new()
                .fill(p.accent_subtle)
                .stroke(Stroke::new(1.0, p.accent))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin::symmetric(4, 1))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(crate::tl!("Initial"))
                            .size(10.0)
                            .color(p.accent_text),
                    );
                });
        }

        ui.with_layout(crate::i18n::trailing_layout(), |ui| {
            let menu_btn = ui
                .scope(|ui| {
                    ui.spacing_mut().interact_size = vec2(24.0, 24.0);
                    ui.spacing_mut().button_padding.x = 4.0;
                    ui.menu_button(icon(coursecraft_render::Icon::DotsThree, 16.0), |ui| {
                        menu_clicked = true;
                        if ui.button(crate::tl!("Edit state")).clicked() {
                            enter_card_edit_state(editor, &slide.id, &obj.id, state_name);
                            ui.close();
                        }
                        if editor.ui.states.add_in_card_menu {
                            let at_limit =
                                obj.states.len() >= coursecraft_course::MAX_STATES_PER_OBJECT;
                            ui.add_enabled_ui(!at_limit, |ui| {
                                ui.menu_button(crate::tl!("Add state"), |ui| {
                                    show_add_state_menu(editor, ui, slide, obj);
                                })
                                .response
                                .on_disabled_hover_text(state_limit_tooltip());
                            });
                        }
                        if is_custom && ui.button(crate::tl!("Duplicate")).clicked() {
                            actions.push((
                                "object.duplicate_state",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "name": state_name,
                                }),
                            ));
                            ui.close();
                        }
                        if is_custom && ui.button(crate::tl!("Rename…")).clicked() {
                            start_inline_rename(editor, state_name);
                            ui.close();
                        }
                        if is_custom {
                            let has_frame_override = obj
                                .states
                                .iter()
                                .any(|s| s.name == state_name && s.frame.is_some());
                            if ui
                                .add_enabled(
                                    has_frame_override,
                                    egui::Button::new(crate::tl!("Reset size and position")),
                                )
                                .on_disabled_hover_text(crate::tl!(
                                    "Size and position match Normal"
                                ))
                                .clicked()
                            {
                                actions.push((
                                    "object.patch_state",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "name": state_name,
                                        "patch": { "frame": null },
                                    }),
                                ));
                                ui.close();
                            }
                        }
                        if ui
                            .add_enabled(
                                !is_initial,
                                egui::Button::new(crate::tl!("Set as initial")),
                            )
                            .on_disabled_hover_text(crate::tl!("Already the initial state"))
                            .clicked()
                        {
                            actions.push((
                                "object.update",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "initial_state": state_name,
                                }),
                            ));
                            ui.close();
                        }
                        if let Some(idx) = custom_index {
                            if ui
                                .add_enabled(idx > 0, egui::Button::new(crate::tl!("Move left")))
                                .on_disabled_hover_text(crate::tl!("Already first custom state"))
                                .clicked()
                            {
                                actions.push((
                                    "object.reorder_state",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "name": state_name,
                                        "index": idx - 1,
                                    }),
                                ));
                                ui.close();
                            }
                            if ui
                                .add_enabled(
                                    idx + 1 < total_custom,
                                    egui::Button::new(crate::tl!("Move right")),
                                )
                                .on_disabled_hover_text(crate::tl!("Already last custom state"))
                                .clicked()
                            {
                                actions.push((
                                    "object.reorder_state",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "name": state_name,
                                        "index": idx + 1,
                                    }),
                                ));
                                ui.close();
                            }
                            ui.separator();
                            let blocker = state_delete_blocker(
                                slide,
                                &obj.id,
                                state_name,
                                &obj.initial_state,
                            );
                            let del_btn = crate::quiet_button_enabled(
                                ui,
                                crate::tl!("Delete"),
                                crate::QuietTone::Danger,
                                blocker.is_none(),
                                blocker
                                    .as_deref()
                                    .unwrap_or(crate::tl!("Cannot delete state")),
                            );
                            if del_btn.clicked() {
                                actions.push((
                                    "object.delete_state",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "name": state_name,
                                    }),
                                ));
                                ui.close();
                            }
                        }
                    })
                })
                .inner;
            menu_btn.response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, crate::tl!("State actions"))
            });
            menu_btn.response.on_hover_text(crate::tl!("State actions"));
        });
    });

    if editor.ui.editing_state.is_none()
        && !editor.modal_dialog_open()
        && !egui::Popup::is_any_open(ui.ctx())
        && editor.ui.states.renaming_state.is_none()
        && (card_resp.hovered() || ui.rect_contains_pointer(card_rect))
    {
        editor.ui.states.hovered_state_preview = Some(state_name.to_owned());
        editor.ui.states.hovered_state_pass = Some(ui.ctx().cumulative_pass_nr());
    }

    if card_resp.double_clicked() && !menu_clicked && !label_clicked {
        enter_card_edit_state(editor, &slide.id, &obj.id, state_name);
    } else if card_resp.clicked() && !menu_clicked && !label_clicked {
        select_card_state(editor, obj, state_name);
    }

    card_rect
}

fn is_drop_target(slide: &coursecraft_course::Slide, obj_id: &str) -> bool {
    let graded_target = slide.question.as_ref().is_some_and(|q| {
        q.kind == coursecraft_course::QuestionKind::DragDrop
            && q.drop_targets.iter().any(|t| t == obj_id)
    });
    graded_target
        || slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
            .any(|o| {
                o.drag
                    .as_ref()
                    .is_some_and(|d| d.targets.iter().any(|t| t == obj_id))
            })
}

/// Derive a clean, unique state name from a picture's file name.
///
/// Matches built-in automatic state names case-insensitively (including spaces
/// or hyphens like `"Drop Correct.png"` → `"drop_correct"`), avoids reserved
/// implicit names (`"normal"`, `"hidden"`), and caps length at
/// [`coursecraft_course::MAX_STATE_NAME_CHARS`].
pub(crate) fn state_name_from_file_name(
    file_name: &str,
    taken: &mut std::collections::BTreeSet<String>,
) -> String {
    let basename = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = match basename.rsplit_once('.') {
        Some((s, _)) => s,
        None => basename,
    };
    let cleaned_raw: String = stem
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let cleaned: String = cleaned_raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let lookup_key: String = cleaned
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c == ' ' || c == '-' { '_' } else { c })
        .collect();
    let matched_builtin = match lookup_key.as_str() {
        "hover" => Some("hover"),
        "down" => Some("down"),
        "visited" => Some("visited"),
        "selected" => Some("selected"),
        "disabled" => Some("disabled"),
        "drop_correct" => Some("drop_correct"),
        "drop_incorrect" => Some("drop_incorrect"),
        "drag_over" => Some("drag_over"),
        _ => None,
    };
    let base = if let Some(builtin) = matched_builtin {
        builtin.to_owned()
    } else if cleaned.is_empty() {
        "state".to_owned()
    } else {
        cleaned
    };

    let is_reserved = base.eq_ignore_ascii_case("normal") || base.eq_ignore_ascii_case("hidden");
    let max_chars = coursecraft_course::MAX_STATE_NAME_CHARS;
    let base_capped: String = base
        .chars()
        .take(max_chars)
        .collect::<String>()
        .trim_end()
        .to_owned();

    if !is_reserved && !taken.contains(&base_capped) {
        taken.insert(base_capped.clone());
        return base_capped;
    }

    let mut n = 2usize;
    loop {
        let suffix = format!(" {n}");
        let max_prefix = max_chars.saturating_sub(suffix.chars().count());
        let prefix: String = base.chars().take(max_prefix).collect();
        let candidate = format!("{}{}", prefix.trim_end(), suffix);
        if !taken.contains(&candidate) {
            taken.insert(candidate.clone());
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

/// Render the `BottomTab::States` panel.
pub fn show_states_tab(editor: &mut Editor, ui: &mut Ui, actions: &mut Vec<(&'static str, Json)>) {
    let prev_hover = editor.ui.states.hovered_state_preview.clone();
    editor.ui.states.clear_hovered_state_preview();
    show_states_tab_inner(editor, ui, actions);
    if editor.ui.states.hovered_state_preview != prev_hover {
        ui.ctx().request_repaint();
    }
}

fn show_states_tab_inner(
    editor: &mut Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
) {
    editor.ui.states.edit_toggle_rect = None;
    editor.ui.states.add_from_pictures_rect = None;
    editor.ui.states.builtin_badge_rects.clear();
    if editor.ui.states.last_synced_selection.object.is_some()
        && editor.ui.states.last_synced_selection != editor.selection
    {
        if editor
            .ui
            .states
            .last_synced_revision
            .is(editor.session.revision)
        {
            flush_pending_edits(editor);
        }
        editor.ui.preview_state = None;
        editor.ui.states.show_new_state_input = false;
        editor.ui.states.renaming_state = None;
        editor.ui.states.card_strip_focused = false;
    }
    sync_states(editor);

    let p = coursecraft_render::palette(ui.ctx());

    if editor.selection.is_multi() {
        if editor.ui.dock.enabled {
            crate::dock::show_bottom_collapse_header(editor, ui);
        }
        let count = 1 + editor.selection.also.len();
        let msg = craft_i18n::fmt(
            crate::tl!("Select a single object to edit its states ({n} selected)."),
            &[("n", &count.to_string())],
        );
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new(msg).color(p.text_secondary));
        });
        return;
    }

    let empty_states_msg = crate::tl!("Select an object on the slide to view and edit its states.");
    let Some(slide) = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .cloned()
    else {
        if editor.ui.dock.enabled {
            crate::dock::show_bottom_collapse_header(editor, ui);
        }
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new(empty_states_msg).color(p.text_secondary));
        });
        return;
    };
    let Some(ref obj_id) = editor.selection.object else {
        if editor.ui.dock.enabled {
            crate::dock::show_bottom_collapse_header(editor, ui);
        }
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new(empty_states_msg).color(p.text_secondary));
        });
        return;
    };
    let Some((obj_ref, _)) = slide.object(obj_id) else {
        if editor.ui.dock.enabled {
            crate::dock::show_bottom_collapse_header(editor, ui);
        }
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new(empty_states_msg).color(p.text_secondary));
        });
        return;
    };
    let obj = obj_ref.clone();

    if let Some(ref preview) = editor.ui.preview_state
        && !obj.has_state(preview)
    {
        editor.ui.preview_state = None;
    }

    let obj_display_name =
        crate::object_names::display_name(&slide, &obj.id).unwrap_or_else(|| obj.id.clone());
    let total_states = 1 + obj.states.len();
    let total_u64 = u64::try_from(total_states).unwrap_or(u64::MAX);
    let count_label =
        crate::i18n::I18N.trn(crate::i18n::current(), total_u64, "{n} state", "{n} states");

    // Header strip (32 pt height, PANEL_MARGIN horizontal padding)
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(
            coursecraft_render::PANEL_MARGIN as i8,
            4,
        ))
        .show(ui, |ui| {
            ui.set_min_height(32.0);
            let avail_w = ui.available_width();
            let show_edit_btn = |ui: &mut Ui, editor: &mut Editor| {
                let in_edit_mode = editor.ui.editing_state.is_some();
                let resp = if in_edit_mode {
                    crate::primary_button_sized(ui, crate::tl!("Done"), true, "", 28.0)
                } else {
                    ui.add(egui::Button::new(crate::tl!("Edit state")).min_size(vec2(0.0, 28.0)))
                };
                editor.ui.states.edit_toggle_rect = Some(resp.rect);
                if resp.clicked() {
                    if in_edit_mode {
                        editor.exit_edit_state();
                    } else {
                        let state_name = active_card_state(editor, &slide.id, &obj);
                        enter_card_edit_state(editor, &slide.id, &obj.id, &state_name);
                    }
                }
            };
            let show_hidden_badge = |ui: &mut Ui| {
                if obj.initial_state == "hidden" {
                    egui::Frame::new()
                        .fill(p.hover)
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(crate::tl!("Starts hidden"))
                                    .size(coursecraft_render::SIZE_BODY)
                                    .color(p.text_secondary),
                            );
                        });
                }
            };
            let show_identity = |ui: &mut Ui,
                                 actions: &mut Vec<(&'static str, Json)>,
                                 max_name_w: f32,
                                 include_hidden_badge: bool| {
                // A very narrow panel has room for the controls alone; Properties shows the
                // object's name.
                if avail_w >= 440.0 {
                    ui.scope(|ui| {
                        ui.set_max_width(max_name_w);
                        ui.add(
                            egui::Label::new(RichText::new(obj_display_name.as_str()).strong())
                                .truncate(),
                        )
                        .on_hover_text(obj_display_name.as_str());
                    });
                    ui.label(RichText::new(&count_label).color(p.text_secondary));
                    ui.separator();
                }
                ui.label(crate::tl!("Initial"));
                let mut initial = obj.initial_state.clone();
                let mut initial_choices = vec!["normal".to_owned(), "hidden".to_owned()];
                for s in &obj.states {
                    if !initial_choices.iter().any(|c| c == &s.name) {
                        initial_choices.push(s.name.clone());
                    }
                }
                crate::widgets::styled_combo(ui, "states_tab_initial_combo", 92.0)
                    .selected_text(state_label(&initial))
                    .show_ui(ui, |ui| {
                        for choice in &initial_choices {
                            if ui
                                .selectable_value(&mut initial, choice.clone(), state_label(choice))
                                .clicked()
                                && initial != obj.initial_state
                            {
                                actions.push((
                                    "object.update",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "initial_state": choice,
                                    }),
                                ));
                            }
                        }
                    });
                if include_hidden_badge {
                    show_hidden_badge(ui);
                }
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = if avail_w < 480.0 { 4.0 } else { 8.0 };
                show_edit_btn(ui, editor);
                ui.separator();
                let max_name_w = if avail_w < 540.0 { 72.0 } else { 116.0 };
                // A narrow panel leaves the badge out: Initial says the same.
                show_identity(ui, actions, max_name_w, avail_w >= 600.0);
                if editor.ui.dock.enabled {
                    ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                        crate::dock::show_bottom_collapse_button(editor, ui);
                    });
                }
            });
        });

    ui.separator();

    let avail_w = ui.available_width();
    let mut active_custom_state = editor
        .ui
        .preview_state
        .as_deref()
        .and_then(|name| obj.states.iter().find(|s| s.name == name))
        .cloned();
    // A card, the add tile and the state's fields do not fit side by side in a very narrow
    // panel. The cards' menus then add states, and typing a name takes the fields' place.
    let crowded = active_custom_state.is_some() && avail_w < 440.0;
    editor.ui.states.add_in_card_menu = crowded;
    if crowded && editor.ui.states.show_new_state_input {
        active_custom_state = None;
    }
    let show_tile = !crowded || editor.ui.states.show_new_state_input;

    let override_w = if active_custom_state.is_some() && crowded {
        // What one card and the line between leave.
        (avail_w - whole_cards_width(0.0) - 24.0).max(140.0)
    } else if active_custom_state.is_some() {
        (avail_w * 0.34)
            .clamp(180.0, 320.0)
            .min((avail_w - 184.0).max(140.0))
    } else {
        0.0
    };
    let strip_w = (avail_w
        - override_w
        - if active_custom_state.is_some() {
            24.0
        } else {
            0.0
        })
    .max(160.0);

    let card_height = (ui.available_height() - STRIP_BAR).clamp(CARD_MIN_HEIGHT, CARD_HEIGHT);
    let strip_h = card_height + STRIP_BAR;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            vec2(strip_w, strip_h),
            egui::Layout::left_to_right(egui::Align::TOP),
            |ui| {
                // The add tile stays in view beside the cards, however many there are, and
                // gives them room in a narrow panel. Typing a name needs its full width.
                let tile_w = if !show_tile {
                    0.0
                } else if editor.ui.states.show_new_state_input {
                    CARD_WIDTH
                } else {
                    (strip_w * 0.28).clamp(88.0, CARD_WIDTH)
                };
                let cards_w = whole_cards_width(strip_w - tile_w - 24.0);
                egui::ScrollArea::horizontal()
                    .id_salt("states_card_strip")
                    .auto_shrink([true, true])
                    .max_width(cards_w)
                    .max_height(strip_h)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = CARD_GAP;
                            ui.add_space(coursecraft_render::PANEL_MARGIN);
                            let editing_name = editor
                                .ui
                                .editing_state
                                .as_ref()
                                .filter(|s| s.slide_id == slide.id && s.object_id == obj.id)
                                .map(|s| s.state_name.clone());
                            let normal_active = if let Some(ed) = editing_name.as_deref() {
                                ed == "normal"
                            } else {
                                match editor.ui.preview_state.as_deref() {
                                    Some("normal") => true,
                                    Some(_) => false,
                                    None => obj.initial_state == "normal",
                                }
                            };
                            let normal_rect = show_state_card(
                                editor,
                                ui,
                                &slide,
                                &obj,
                                "normal",
                                crate::tc!("object state", "Normal"),
                                obj.initial_state == "normal",
                                normal_active,
                                None,
                                obj.states.len(),
                                card_height,
                                actions,
                            );
                            editor
                                .ui
                                .states
                                .state_row_rects
                                .insert("normal".to_owned(), normal_rect);

                            let total_custom = obj.states.len();
                            for (idx, state) in obj.states.iter().enumerate() {
                                let is_active = if let Some(ed) = editing_name.as_deref() {
                                    ed == state.name
                                } else {
                                    editor.ui.preview_state.as_deref() == Some(&state.name)
                                };
                                let rect = show_state_card(
                                    editor,
                                    ui,
                                    &slide,
                                    &obj,
                                    &state.name,
                                    &state_label(&state.name),
                                    obj.initial_state == state.name,
                                    is_active,
                                    Some(idx),
                                    total_custom,
                                    card_height,
                                    actions,
                                );
                                editor
                                    .ui
                                    .states
                                    .state_row_rects
                                    .insert(state.name.clone(), rect);
                                let key = (obj.id.clone(), state.name.clone());
                                // A state just added or chosen elsewhere may be out of view.
                                if is_active && editor.ui.states.shown_card.as_ref() != Some(&key) {
                                    ui.scroll_to_rect(rect, None);
                                    editor.ui.states.shown_card = Some(key);
                                }
                            }
                        });
                    });
                if show_tile {
                    show_add_state_tile(editor, ui, &slide, &obj, vec2(tile_w, card_height));
                }
            },
        );

        // Slice 1 inline override bar beside the card strip when a custom state is selected
        if let Some(state) = active_custom_state {
            let active_name = state.name.clone();
            ui.separator();
            ui.vertical(|ui| {
                ui.set_max_width(override_w);
                let states_ui = &mut editor.ui.course.states;
                let buf = states_ui
                    .edit_buffers
                    .entry(state.name.clone())
                    .or_default();
                let mut pick_state_image = false;

                let state_fill_allowed = match &obj.kind {
                    ObjectKind::Button { .. } | ObjectKind::Shape { .. } => true,
                    ObjectKind::Path { path } => path.closed,
                    _ => false,
                };
                if state_fill_allowed {
                    let id_salt = format!("state_tab_fill_{active_name}");
                    let (r_color, is_valid_hex) =
                        show_state_color_field(ui, crate::tl!("Fill"), &mut buf.fill_hex, &id_salt);
                    buf.fill_rect = Some(r_color.rect);
                    if states_ui.focus_override_bar {
                        r_color.request_focus();
                        states_ui.focus_override_bar = false;
                    }
                    if is_committed(&r_color, ui) && is_valid_hex {
                        let new_fill = if buf.fill_hex.trim().is_empty() {
                            None
                        } else {
                            Some(Color(buf.fill_hex.trim().to_owned()))
                        };
                        // As in `collect_pending_edits`: a solid fill must clear the
                        // state's gradient `fill_style` or it stays shadowed (BH-A12).
                        let clears_fill_style = new_fill.is_some() && state.fill_style.is_some();
                        if new_fill != state.fill || clears_fill_style {
                            let mut updated = state.clone();
                            if new_fill.is_some() {
                                updated.fill_style = None;
                            }
                            updated.fill = new_fill;
                            if let Ok(state_val) = serde_json::to_value(&updated) {
                                actions.push((
                                    "object.update_state",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "state": state_val,
                                    }),
                                ));
                            }
                        }
                    }
                }

                let allows_state_text = match &obj.kind {
                    ObjectKind::Text { .. } | ObjectKind::Button { .. } => true,
                    ObjectKind::Shape { shape, .. } => {
                        coursecraft_course::shape_allows_text(*shape)
                    }
                    _ => false,
                };
                if allows_state_text {
                    let translation = states_ui.texts.get(&active_name).cloned();
                    let locked =
                        matches!(translation, Some(PropertyTranslation::NeedsMainLanguage));
                    ui.horizontal(|ui| {
                        ui.label(crate::tl!("Text"));
                        let text_w = (ui.available_width() - 56.0).clamp(80.0, 140.0);
                        let r_text = crate::question::translatable(ui, locked, |ui| {
                            crate::widgets::text_field(
                                ui,
                                TextEdit::singleline(&mut buf.text_override)
                                    .align(egui::Align2::LEFT_CENTER)
                                    .id_salt(format!("state_tab_text_{active_name}"))
                                    .desired_width(text_w),
                            )
                        });
                        buf.text_rect = Some(r_text.rect);
                        if states_ui.focus_override_bar {
                            r_text.request_focus();
                            states_ui.focus_override_bar = false;
                        }
                        let enter =
                            r_text.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if translation.is_some() {
                            if r_text.lost_focus() || enter {
                                PropertyLanguage::flush_field(
                                    translation,
                                    &buf.text_override,
                                    actions,
                                );
                            }
                        } else if r_text.lost_focus() || enter {
                            let new_text = if buf.text_override.trim().is_empty() {
                                None
                            } else {
                                Some(buf.text_override.clone())
                            };
                            if new_text != state_plain_text(&state) {
                                let mut updated = state.clone();
                                updated.runs = new_text
                                    .as_deref()
                                    .and_then(|t| restyled_state_runs(&state, &obj.kind, t));
                                updated.text = new_text;
                                if let Ok(state_val) = serde_json::to_value(&updated) {
                                    actions.push((
                                        "object.update_state",
                                        serde_json::json!({
                                            "slide": slide.id,
                                            "object": obj.id,
                                            "state": state_val,
                                        }),
                                    ));
                                }
                            }
                        }
                    });
                }

                if matches!(obj.kind, ObjectKind::Image { .. }) {
                    let current_src = state.src.as_deref().filter(|s| !s.trim().is_empty());
                    let is_unsafe =
                        current_src.is_some_and(|s| !coursecraft_format::is_safe_relative_path(s));
                    if let Some(src) = current_src {
                        if is_unsafe {
                            ui.add(egui::Label::new(RichText::new(src).color(p.danger)).truncate())
                                .on_hover_text(src);
                            ui.label(
                                RichText::new(crate::tl!("File not in the course. Choose image…"))
                                    .color(p.danger)
                                    .size(coursecraft_render::SIZE_BODY),
                            );
                        } else {
                            let file_name = src.rsplit('/').next().unwrap_or(src);
                            ui.add(egui::Label::new(file_name).truncate())
                                .on_hover_text(src);
                        }
                    } else {
                        ui.label(
                            RichText::new(crate::tl!("Same as normal"))
                                .color(p.text_secondary)
                                .size(coursecraft_render::SIZE_BODY),
                        );
                    }
                    ui.horizontal_wrapped(|ui| {
                        let choose_label = if current_src.is_some() && !is_unsafe {
                            crate::tl!("Replace…")
                        } else {
                            crate::tl!("Choose image…")
                        };
                        if ui
                            .add(egui::Button::new(choose_label).min_size(vec2(0.0, 24.0)))
                            .clicked()
                        {
                            pick_state_image = true;
                        }
                        ui.menu_button(crate::tl!("From project…"), |ui| {
                            let images: Vec<String> = editor
                                .media
                                .iter()
                                .map(|(name, _)| name)
                                .filter(|name| coursecraft_course::is_image_src(name))
                                .cloned()
                                .collect();
                            if images.is_empty() {
                                ui.label(
                                    RichText::new(crate::tl!("No images in project"))
                                        .color(p.text_secondary)
                                        .size(coursecraft_render::SIZE_BODY),
                                );
                            } else {
                                for name in images {
                                    let selected = current_src == Some(name.as_str());
                                    if ui.selectable_label(selected, &name).clicked() {
                                        let mut updated = state.clone();
                                        updated.src = Some(name);
                                        if let Ok(state_val) = serde_json::to_value(&updated) {
                                            actions.push((
                                                "object.update_state",
                                                serde_json::json!({
                                                    "slide": slide.id,
                                                    "object": obj.id,
                                                    "state": state_val,
                                                }),
                                            ));
                                        }
                                        ui.close();
                                    }
                                }
                            }
                        });
                        if state.src.is_some()
                            && crate::quiet_button(
                                ui,
                                crate::tl!("Clear"),
                                crate::QuietTone::Secondary,
                                true,
                            )
                            .clicked()
                        {
                            let mut updated = state.clone();
                            updated.src = None;
                            if let Ok(state_val) = serde_json::to_value(&updated) {
                                actions.push((
                                    "object.update_state",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "state": state_val,
                                    }),
                                ));
                            }
                        }
                    });
                }

                // The state's size factor about the object's centre, in percent (M87).
                ui.horizontal(|ui| {
                    ui.label(crate::tl!("Scale"));
                    let percent = state.scale.unwrap_or(1.0) * 100.0;
                    let (resp, committed) = crate::drag_preview::live_committed_drag(
                        ui,
                        ui.scope_id().with(("state_tab_scale", &active_name)),
                        percent,
                        |drag| {
                            drag.range(
                                coursecraft_course::MIN_STATE_SCALE * 100.0
                                    ..=coursecraft_course::MAX_STATE_SCALE * 100.0,
                            )
                            .speed(5.0)
                            .max_decimals(0)
                            .suffix(" %")
                        },
                        &slide.id,
                        |percent| {
                            (
                                "object.patch_state",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "name": state.name,
                                    "patch": { "scale": (percent / 100.0).clamp(
                                        coursecraft_course::MIN_STATE_SCALE,
                                        coursecraft_course::MAX_STATE_SCALE,
                                    ) },
                                }),
                            )
                        },
                    );
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::SpinButton, true, crate::tl!("Scale"))
                    });
                    if let Some((_, cmd)) = committed {
                        actions.push(cmd);
                    }
                    let reset = if crowded {
                        state.scale.is_some()
                            && crate::widgets::icon_button(
                                ui,
                                coursecraft_render::Icon::ArrowCounterClockwise,
                                crate::tl!("Reset"),
                            )
                            .clicked()
                    } else {
                        crate::quiet_button(
                            ui,
                            crate::tl!("Reset"),
                            crate::QuietTone::Secondary,
                            state.scale.is_some(),
                        )
                        .clicked()
                    };
                    if reset {
                        actions.push((
                            "object.patch_state",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "name": state.name,
                                "patch": { "scale": serde_json::Value::Null },
                            }),
                        ));
                    }
                });
                ui.horizontal(|ui| {
                    if crowded {
                        ui.spacing_mut().item_spacing.x = 4.0;
                    }
                    // How long the object eases between looks when its state, hover or press
                    // changes (M87 S3).
                    ui.label(crate::tl!("Transition"));
                    let transition_label = |ms: u32| -> String {
                        match ms {
                            0 => crate::tl!("Instant").to_owned(),
                            _ => craft_i18n::fmt(
                                crate::tl!("{seconds} s"),
                                &[("seconds", &format!("{}", f64::from(ms) / 1000.0))],
                            ),
                        }
                    };
                    let current_ms = obj.state_transition_ms;
                    let mut combo =
                        crate::widgets::styled_combo(ui, "states_tab_transition_combo", 84.0);
                    if crowded {
                        combo = combo.width(ui.available_width() - 8.0);
                    }
                    combo
                        .selected_text(transition_label(current_ms))
                        .show_ui(ui, |ui| {
                            for ms in [0u32, 100, 200, 300, 500] {
                                if ui
                                    .selectable_label(ms == current_ms, transition_label(ms))
                                    .clicked()
                                    && ms != current_ms
                                {
                                    actions.push((
                                        "object.set_state_transition",
                                        serde_json::json!({
                                            "slide": slide.id,
                                            "object": obj.id,
                                            "ms": ms,
                                        }),
                                    ));
                                }
                            }
                        });
                });

                editor.ui.states.focus_override_bar = false;
                if pick_state_image {
                    editor.pending_image_pick = Some(crate::PendingImagePick::StateImage {
                        slide: slide.id.clone(),
                        object: obj.id.clone(),
                        state: active_name,
                    });
                    editor.request(crate::EditorRequest::PickImage);
                }
            });
        }
    });

    // Keyboard navigation when focus is inside the card strip
    if editor.ui.states.card_strip_focused
        && !editor.modal_dialog_open()
        && editor.ui.states.renaming_state.is_none()
        && !editor.ui.states.show_new_state_input
        && editor.ui.inline_edit.is_none()
        && editor.ui.crop_edit.is_none()
        && editor.ui.editing_state.is_none()
        && !ui.ctx().egui_wants_keyboard_input()
    {
        let mut names = Vec::with_capacity(1 + obj.states.len());
        names.push("normal");
        for s in &obj.states {
            names.push(s.name.as_str());
        }
        let cur_idx = editor
            .ui
            .preview_state
            .as_deref()
            .and_then(|p| names.iter().position(|&n| n == p))
            .unwrap_or(0);
        let cur_name = names[cur_idx];

        let left = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft));
        let right = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight));
        let f2 = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F2));
        let enter = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let del = ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
        });
        let esc = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));

        if right && cur_idx + 1 < names.len() {
            select_card_state(editor, &obj, names[cur_idx + 1]);
        } else if left && cur_idx > 0 {
            select_card_state(editor, &obj, names[cur_idx - 1]);
        } else if f2 && cur_name != "normal" {
            start_inline_rename(editor, cur_name);
        } else if enter && cur_name != "normal" {
            editor.ui.states.focus_override_bar = true;
        } else if del && cur_name != "normal" {
            if state_delete_blocker(&slide, &obj.id, cur_name, &obj.initial_state).is_none() {
                actions.push((
                    "object.delete_state",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "name": cur_name,
                    }),
                ));
            }
        } else if esc {
            editor.ui.preview_state = None;
        }
    }
}
