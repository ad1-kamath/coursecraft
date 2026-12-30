//! Variables panel: the course's own variables (add, rename, change type,
//! default value, duplicate, delete, use counts) and the built-in ones
//! (grouped, described, with use counts and a copy-reference button).
//!
//! Every edit is an engine `variable.*` command. Use counts come from
//! `coursecraft_course::variable_use_counts`, cached per revision.

use coursecraft_course::{BUILTINS, Builtin, BuiltinGroup, Course, RandomStart, Value, ValueKind};
use egui::{DragValue, RichText, ScrollArea, TextEdit, Ui};
use serde_json::Value as Json;
use std::collections::{BTreeMap, HashMap};

/// Human-readable name for a ValueKind.
#[must_use]
pub fn value_kind_name(kind: ValueKind) -> &'static str {
    match kind {
        ValueKind::Bool => "True/false",
        ValueKind::Number => "Number",
        ValueKind::Text => "Text",
    }
}

pub const ALL_VALUE_KINDS: [ValueKind; 3] = [ValueKind::Bool, ValueKind::Number, ValueKind::Text];

/// The built-in a new comparison names when the course has no variables.
pub const DEFAULT_BUILTIN: Builtin = Builtin::CourseProgress;

/// The variable a new picker starts on: the course's first, else [`DEFAULT_BUILTIN`].
#[must_use]
pub fn default_variable(course: &Course) -> String {
    course
        .variables
        .first()
        .map_or_else(|| DEFAULT_BUILTIN.name().to_owned(), |v| v.name.clone())
}

/// Combo-box items for picking a variable: the course's own, then every
/// built-in under its group's heading (descriptions as tooltips), then
/// `timers` (the slide's `<timer>.Remaining` names). The one variable list
/// every picker shares.
pub fn variable_choices(ui: &mut Ui, selected: &mut String, course: &Course, timers: &[String]) {
    for v in &course.variables {
        ui.selectable_value(selected, v.name.clone(), &v.name);
    }
    let p = coursecraft_render::palette(ui.ctx());
    for group in BuiltinGroup::ALL {
        let mut members = BUILTINS.iter().filter(|b| b.group() == group).peekable();
        if members.peek().is_none() {
            continue;
        }
        ui.separator();
        ui.label(coursecraft_render::caption(tl!(group.label())).color(p.text_secondary));
        for b in members {
            ui.selectable_value(selected, b.name().to_owned(), b.name())
                .on_hover_text(tl!(b.description()));
        }
    }
    if !timers.is_empty() {
        ui.separator();
        ui.label(coursecraft_render::caption(tl!("Timers")).color(p.text_secondary));
        for name in timers {
            ui.selectable_value(selected, name.clone(), name)
                .on_hover_text(tl!("Whole seconds left on this slide's timer"));
        }
    }
}

/// Which list the Variables panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VariablesView {
    /// The course's own variables.
    #[default]
    Course,
    /// The built-in, read-only variables.
    Builtin,
}

/// Interaction and edit state for the Variables panel.
#[derive(Debug, Clone, PartialEq)]
pub struct VariablesState {
    pub last_synced_revision: u64,
    pub view: VariablesView,
    /// Filters both lists by name (case-insensitive).
    pub search: String,

    /// The table is shown in its own window instead of the panel.
    pub window_open: bool,

    /// The Add variable form is open.
    pub adding: bool,
    /// Give the form's Name field keyboard focus on its next frame.
    pub add_focus: bool,
    pub new_name: String,
    pub new_kind: ValueKind,
    pub new_val_bool: bool,
    pub new_val_num: f64,
    pub new_val_text: String,

    // In-place edit buffers
    pub edit_num: HashMap<String, f64>,
    pub edit_text: HashMap<String, String>,
    /// The ends of a random start value while they are edited.
    pub edit_random: HashMap<String, RandomStart>,
    /// The variable being renamed and the name typed so far.
    pub renaming: Option<(String, String)>,
    /// Give the rename field keyboard focus on its next frame.
    pub rename_focus: bool,

    /// All uses (fields and `%Name%` text) per name, for the Uses column.
    pub uses: BTreeMap<String, usize>,
    /// Uses in fields only (triggers, conditions, inputs, Next rules): these
    /// block delete and type changes.
    pub field_uses: BTreeMap<String, usize>,
}

impl Default for VariablesState {
    fn default() -> Self {
        Self {
            last_synced_revision: u64::MAX,
            view: VariablesView::Course,
            search: String::new(),
            window_open: false,
            adding: false,
            add_focus: false,
            new_name: String::new(),
            new_kind: ValueKind::Number,
            new_val_bool: false,
            new_val_num: 0.0,
            new_val_text: String::new(),
            edit_num: HashMap::new(),
            edit_text: HashMap::new(),
            edit_random: HashMap::new(),
            renaming: None,
            rename_focus: false,
            uses: BTreeMap::new(),
            field_uses: BTreeMap::new(),
        }
    }
}

impl VariablesState {
    /// Resync edit buffers and use counts with the course on revision change.
    pub fn sync(&mut self, course: &Course, revision: u64) {
        if self.last_synced_revision == revision {
            return;
        }
        self.last_synced_revision = revision;

        self.edit_random.clear();
        for v in &course.variables {
            if let Some(random) = v.random_start {
                self.edit_random.insert(v.name.clone(), random);
            }
            match &v.value {
                Value::Number(n) => {
                    self.edit_num.insert(v.name.clone(), *n);
                }
                Value::Text(t) => {
                    self.edit_text.insert(v.name.clone(), t.clone());
                }
                Value::Bool(_) => {}
            }
        }
        self.uses = coursecraft_course::variable_use_counts(course);
        self.field_uses.clear();
        coursecraft_course::visit_variable_fields(course, &mut |name| {
            let n = self.field_uses.entry(name.clone()).or_default();
            *n = n.saturating_add(1);
        });
    }

    /// Open the Add variable form with the keyboard in its Name field.
    fn open_add_form(&mut self) {
        self.adding = true;
        self.add_focus = true;
    }

    fn close_add_form(&mut self) {
        self.adding = false;
        self.new_name.clear();
        self.new_val_text.clear();
        self.new_val_num = 0.0;
        self.new_val_bool = false;
    }

    fn matches_search(&self, name: &str) -> bool {
        let q = self.search.trim();
        q.is_empty() || name.to_lowercase().contains(&q.to_lowercase())
    }

    fn uses_of(&self, name: &str) -> usize {
        self.uses.get(name).copied().unwrap_or(0)
    }

    fn field_uses_of(&self, name: &str) -> usize {
        self.field_uses.get(name).copied().unwrap_or(0)
    }
}

/// The default value a variable of `kind` starts with.
#[must_use]
pub fn default_value(kind: ValueKind) -> Value {
    match kind {
        ValueKind::Bool => Value::Bool(false),
        ValueKind::Number => Value::Number(0.0),
        ValueKind::Text => Value::Text(String::new()),
    }
}

/// Whether `name` can be a course variable's name: 1-128 chars of `[A-Za-z0-9_-]`.
#[must_use]
pub fn is_valid_variable_name(name: &str) -> bool {
    variable_name_error(name, &[]).is_none()
}

/// Render the Variables panel.
pub fn show_variables_tab(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
) {
    crate::triggers::column_panel_frame(editor).show(ui, |ui| {
        if editor.ui.variables.window_open {
            ui.add_space(coursecraft_render::SPACE_SM);
            let p = coursecraft_render::palette(ui.ctx());
            ui.label(
                RichText::new(tl!("The variables are open in their own window."))
                    .color(p.text_secondary),
            );
            // At the trailing edge: the window opens over the canvas and may cover the start edge.
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), coursecraft_render::CONTROL_COMPACT),
                crate::i18n::trailing_layout(),
                |ui| {
                    if crate::quiet_button(ui, tl!("Show here"), crate::QuietTone::Accent, true)
                        .clicked()
                    {
                        editor.ui.variables.window_open = false;
                    }
                },
            );
        } else {
            show_variables(editor, ui, actions, false);
        }
    });
}

/// The variables in a wide window of their own, while the author has it open.
pub(crate) fn show_variables_window(editor: &mut crate::Editor, ctx: &egui::Context) {
    if !editor.ui.variables.window_open {
        return;
    }
    let mut open = true;
    let mut actions = Vec::new();
    // Escape leaves a name or a new variable first, then closes the window.
    let editing = editor.ui.variables.adding || editor.ui.variables.renaming.is_some();
    crate::dialog::Dialog::new(
        tl!("Variables"),
        egui::Id::unique(("coursecraft_dialog", "variables")),
    )
    .open(&mut open)
    .default_size([
        crate::dialog::DIALOG_LARGE,
        crate::dialog::DIALOG_LARGE_HEIGHT,
    ])
    .fills()
    .resizable(true)
    .close_on_escape(!editing)
    .show_with_footer(ctx, |dialog| {
        dialog.body_unscrolled(|ui| show_variables(editor, ui, &mut actions, true));
    });
    if !open {
        editor.ui.variables.window_open = false;
    }
    for (cmd, params) in actions {
        editor.run(cmd, params);
    }
}

fn show_variables(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    in_window: bool,
) {
    editor
        .ui
        .variables
        .sync(&editor.session.course, editor.session.revision);

    let p = coursecraft_render::palette(ui.ctx());
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(
            coursecraft_render::SPACE_MD as i8,
            0,
        ))
        .show(ui, |ui| {
            show_variables_tab_inner(editor, ui, actions, &p, in_window);
        });
}

fn show_variables_tab_inner(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    p: &coursecraft_render::Palette,
    in_window: bool,
) {
    let own = editor.session.course.variables.len();
    // Course variables are course-wide, so a slide master lists and edits them too: its
    // triggers set them and its text shows them (`%Title%` set by a master trigger).
    let course_tab_lbl = craft_i18n::fmt(tl!("Course ({n})"), &[("n", &own.to_string())]);
    let builtin_tab_lbl =
        craft_i18n::fmt(tl!("Built-in ({n})"), &[("n", &BUILTINS.len().to_string())]);
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), coursecraft_render::CONTROL_COMPACT),
        crate::i18n::row_layout(),
        |ui| {
            let state = &mut editor.ui.variables;
            ui.selectable_value(&mut state.view, VariablesView::Course, course_tab_lbl)
                .on_hover_text(tl!("Variables you create for this course"));
            ui.selectable_value(&mut state.view, VariablesView::Builtin, builtin_tab_lbl)
                .on_hover_text(tl!("Read-only variables the player keeps up to date"));
            if !in_window {
                ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                    if crate::widgets::icon_button(
                        ui,
                        coursecraft_render::Icon::ArrowSquareOut,
                        tl!("Open in window"),
                    )
                    .clicked()
                    {
                        state.window_open = true;
                    }
                });
            }
        },
    );

    let course_view = editor.ui.variables.view == VariablesView::Course;
    if !(course_view && own == 0) {
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), coursecraft_render::CONTROL_COMPACT),
            crate::i18n::trailing_layout(),
            |ui| {
                let state = &mut editor.ui.variables;
                if course_view
                    && !state.adding
                    && crate::quiet_button(
                        ui,
                        tl!("+ Add variable"),
                        crate::QuietTone::Accent,
                        true,
                    )
                    .clicked()
                {
                    state.open_add_form();
                }
                let width = (ui.available_width() - 2.0).max(40.0).min(if in_window {
                    280.0
                } else {
                    f32::INFINITY
                });
                ui.with_layout(crate::i18n::row_layout(), |ui| {
                    crate::widgets::text_field(
                        ui,
                        TextEdit::singleline(&mut state.search)
                            .hint_text(tl!("Search variables"))
                            .align(crate::i18n::text_edit_align())
                            .desired_width(width),
                    );
                });
            },
        );
    }
    ui.separator();

    if course_view {
        show_course_variables(editor, ui, actions, p);
    } else {
        show_builtin_variables(editor, ui, p);
    }
    let copied = ui
        .ctx()
        .data_mut(|d| d.remove_temp::<bool>(copied_reference_id()))
        .unwrap_or(false);
    if copied {
        editor.set_status(tl!("Copied"));
    }
}

/// Temp-data flag set when a `%reference%` was copied this frame.
fn copied_reference_id() -> egui::Id {
    egui::Id::unique("variables_copied_reference")
}

fn add_variable_action(state: &mut VariablesState, name: String) -> (&'static str, Json) {
    let val = match state.new_kind {
        ValueKind::Bool => Value::Bool(state.new_val_bool),
        ValueKind::Number => Value::Number(state.new_val_num),
        ValueKind::Text => Value::Text(state.new_val_text.clone()),
    };
    state.close_add_form();
    (
        "variable.add",
        serde_json::json!({ "name": name, "value": val }),
    )
}

const COL_SPACING: f32 = 6.0;
const ACTIONS_BTN_GAP: f32 = 4.0;
const MIN_COURSE_NAME: f32 = 88.0;
const MIN_COURSE_KIND: f32 = 76.0;
const COURSE_KIND_WIDTH: f32 = crate::widgets::COMBO_MIN_WIDTH;
const MIN_COURSE_INITIAL: f32 = 76.0;
const COURSE_USES_WIDTH: f32 = 30.0;
pub(crate) const COURSE_ACTIONS_FULL_WIDTH: f32 =
    3.0 * coursecraft_render::CONTROL_COMPACT + 2.0 * ACTIONS_BTN_GAP;
const COURSE_ACTIONS_COMPACT_WIDTH: f32 = 28.0;
const FULL_ACTIONS_MIN_AVAIL: f32 =
    96.0 + COURSE_KIND_WIDTH + 96.0 + 42.0 + COURSE_ACTIONS_FULL_WIDTH + 4.0 * 8.0;

/// Below this width the table cannot show every column: each variable takes two lines instead,
/// its name and menu above its type, initial value and uses.
const NARROW_TABLE_MIN_AVAIL: f32 = MIN_COURSE_NAME
    + MIN_COURSE_KIND
    + MIN_COURSE_INITIAL
    + COURSE_USES_WIDTH
    + COURSE_ACTIONS_COMPACT_WIDTH
    + 4.0 * COL_SPACING;

#[derive(Debug, Clone, Copy, PartialEq)]
struct CourseCols {
    name: f32,
    kind: f32,
    initial: f32,
    uses: f32,
    actions: f32,
    compact_actions: bool,
}

fn compute_course_cols(avail_w: f32) -> CourseCols {
    let avail_w = if avail_w.is_finite() {
        avail_w.max(0.0)
    } else {
        0.0
    };
    let compact_actions = avail_w < FULL_ACTIONS_MIN_AVAIL;
    let actions = if compact_actions {
        COURSE_ACTIONS_COMPACT_WIDTH
    } else {
        COURSE_ACTIONS_FULL_WIDTH
    };
    let uses = if compact_actions {
        COURSE_USES_WIDTH
    } else {
        42.0
    };
    let base_fixed = MIN_COURSE_KIND + uses + actions + 4.0 * COL_SPACING;
    let extra_for_kind = (avail_w - base_fixed - MIN_COURSE_NAME - MIN_COURSE_INITIAL).max(0.0);
    let kind_grow = (COURSE_KIND_WIDTH - MIN_COURSE_KIND).min(extra_for_kind);
    let kind = MIN_COURSE_KIND + kind_grow;
    let fixed = kind + uses + actions + 4.0 * COL_SPACING;
    let extra = (avail_w - fixed - MIN_COURSE_NAME - MIN_COURSE_INITIAL).max(0.0);
    let initial = (MIN_COURSE_INITIAL + extra * 0.45).min(220.0);
    let name = (avail_w - fixed - initial).max(MIN_COURSE_NAME);
    CourseCols {
        name,
        kind,
        initial,
        uses,
        actions,
        compact_actions,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct BuiltinCols {
    /// Too narrow for the table: name and copy button above type, uses and description.
    stacked: bool,
    name: f32,
    kind: f32,
    uses: f32,
    description: f32,
    copy: f32,
}

fn compute_builtin_cols(avail_w: f32) -> BuiltinCols {
    const MIN_NAME: f32 = 120.0;
    const KIND: f32 = 70.0;
    const USES: f32 = 42.0;
    const MIN_DESC: f32 = 120.0;
    const COPY: f32 = 30.0;
    let avail_w = if avail_w.is_finite() {
        avail_w.max(0.0)
    } else {
        0.0
    };
    let fixed = KIND + USES + COPY + 4.0 * COL_SPACING;
    let extra = (avail_w - fixed - MIN_NAME - MIN_DESC).max(0.0);
    let name = (MIN_NAME + extra * 0.25).min(200.0);
    let description = (avail_w - fixed - name).max(MIN_DESC);
    BuiltinCols {
        stacked: avail_w < MIN_NAME + KIND + USES + MIN_DESC + COPY + 4.0 * COL_SPACING,
        name,
        kind: KIND,
        uses: USES,
        description,
        copy: COPY,
    }
}

/// The Add variable form: name, type and initial value. Enter adds, Escape cancels.
fn show_add_form(
    state: &mut VariablesState,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    vars: &[coursecraft_course::VariableDef],
    p: &coursecraft_render::Palette,
) {
    let width = ui.available_width();
    let mut enter = false;
    ui.horizontal_wrapped(|ui| {
        let name = crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut state.new_name)
                .align(egui::Align2::LEFT_CENTER)
                .hint_text(tl!("Name"))
                .desired_width(if width < 420.0 { width } else { 160.0 }),
        );
        if std::mem::take(&mut state.add_focus) {
            name.request_focus();
        }
        enter = ui.input(|i| i.key_pressed(egui::Key::Enter))
            && (name.has_focus() || name.lost_focus());

        crate::widgets::styled_combo(ui, "var_new_type_combo", crate::widgets::COMBO_MIN_WIDTH)
            .selected_text(tl!(value_kind_name(state.new_kind)))
            .show_ui(ui, |ui| {
                for kind in ALL_VALUE_KINDS {
                    ui.selectable_value(&mut state.new_kind, kind, tl!(value_kind_name(kind)));
                }
            });

        match state.new_kind {
            ValueKind::Bool => {
                let label = if state.new_val_bool {
                    tl!("True")
                } else {
                    tl!("False")
                };
                crate::widgets::checkbox(ui, &mut state.new_val_bool, label)
                    .on_hover_text(tl!("Initial value"));
            }
            ValueKind::Number => {
                ui.add(DragValue::new(&mut state.new_val_num).speed(1.0))
                    .on_hover_text(tl!("Initial value"));
            }
            ValueKind::Text => {
                crate::widgets::text_field(
                    ui,
                    TextEdit::singleline(&mut state.new_val_text)
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text(tl!("Initial text"))
                        .desired_width(120.0),
                );
            }
        }
    });

    let name = state.new_name.trim().to_owned();
    let error = variable_name_error(&name, vars);
    if let Some(error) = error.filter(|_| !name.is_empty()) {
        ui.colored_label(p.danger, error);
    }
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), coursecraft_render::CONTROL_COMPACT),
        crate::i18n::row_layout(),
        |ui| {
            let add = crate::quiet_button_enabled(
                ui,
                tl!("Add"),
                crate::QuietTone::Accent,
                error.is_none(),
                error.unwrap_or_default(),
            )
            .clicked();
            let cancel = crate::quiet_button(ui, tl!("Cancel"), crate::QuietTone::Secondary, true)
                .clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Escape));
            if error.is_none() && (add || enter) {
                actions.push(add_variable_action(state, name));
            } else if cancel {
                state.close_add_form();
            }
        },
    );
    ui.separator();
}

fn show_course_variables(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    p: &coursecraft_render::Palette,
) {
    let vars = editor.session.course.variables.clone();
    if editor.ui.variables.adding {
        show_add_form(&mut editor.ui.variables, ui, actions, &vars, p);
    }

    let table_avail_w = (ui.available_width() - 12.0).max(0.0);
    let cols = compute_course_cols(table_avail_w);
    ScrollArea::vertical()
        .id_salt("variables_table_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if vars.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(20.0);
                    ui.label(
                        RichText::new(tl!(
                            "No variables yet. Variables remember choices and scores across slides."
                        ))
                        .color(p.text_secondary)
                        .size(coursecraft_render::SIZE_BODY),
                    );
                    if !editor.ui.variables.adding {
                        ui.add_space(12.0);
                        if crate::primary_button(ui, tl!("+ Add variable")).clicked() {
                            editor.ui.variables.open_add_form();
                        }
                    }
                });
                return;
            }

            let shown: Vec<_> = vars
                .iter()
                .filter(|v| editor.ui.variables.matches_search(&v.name))
                .collect();
            if shown.is_empty() {
                ui.label(
                    RichText::new(tl!("No variable matches the search.")).color(p.text_secondary),
                );
                return;
            }

            let rtl = crate::i18n::is_rtl();
            if table_avail_w < NARROW_TABLE_MIN_AVAIL {
                for var in shown {
                    ui.push_id(&var.name, |ui| {
                        stacked_variable_row(editor, ui, actions, var, &vars, table_avail_w, p);
                    });
                    ui.separator();
                }
                return;
            }

            egui::Grid::new("variables_grid")
                .striped(true)
                .min_col_width(24.0)
                .spacing([COL_SPACING, 6.0])
                .show(ui, |ui| {
                    let hdr_h = coursecraft_render::CONTROL_COMPACT;
                    let show_hdr = |ui: &mut Ui, w: f32, text: &str, hover: Option<&str>| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(w, hdr_h),
                            crate::i18n::row_layout(),
                            |ui| {
                                ui.set_min_width(w);
                                ui.set_max_width(w);
                                let resp = ui
                                    .add(egui::Label::new(RichText::new(text).strong()).truncate());
                                if let Some(tip) = hover {
                                    resp.on_hover_text(tip);
                                } else if !text.is_empty() {
                                    resp.on_hover_text(text);
                                }
                            },
                        );
                    };
                    let actions_hdr = if cols.compact_actions {
                        ""
                    } else {
                        tl!("Actions")
                    };
                    let uses_tip = Some(tl!(USES_HINT));
                    if rtl {
                        show_hdr(ui, cols.actions, actions_hdr, None);
                        show_hdr(ui, cols.uses, tl!("Uses"), uses_tip);
                        show_hdr(ui, cols.initial, tl!("Initial value"), None);
                        show_hdr(ui, cols.kind, tl!("Type"), None);
                        show_hdr(ui, cols.name, tl!("Name"), None);
                    } else {
                        show_hdr(ui, cols.name, tl!("Name"), None);
                        show_hdr(ui, cols.kind, tl!("Type"), None);
                        show_hdr(ui, cols.initial, tl!("Initial value"), None);
                        show_hdr(ui, cols.uses, tl!("Uses"), uses_tip);
                        show_hdr(ui, cols.actions, actions_hdr, None);
                    }
                    ui.end_row();

                    for var in shown {
                        course_variable_row(editor, ui, actions, var, &vars, cols);
                        ui.end_row();
                    }
                });
        });
}

const USES_HINT: &str = "How many triggers, conditions, objects and %references% in text use it";

/// One variable in a narrow panel: its name and menu, then its type, initial value and uses.
fn stacked_variable_row(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    var: &coursecraft_course::VariableDef,
    vars: &[coursecraft_course::VariableDef],
    width: f32,
    p: &coursecraft_render::Palette,
) {
    let field_uses = editor.ui.variables.field_uses_of(&var.name);
    let uses = craft_i18n::fmt(
        tl!("Uses: {n}"),
        &[("n", &editor.ui.variables.uses_of(&var.name).to_string())],
    );
    let gap = ui.spacing().item_spacing.x;
    ui.allocate_ui_with_layout(
        egui::vec2(width, coursecraft_render::CONTROL_COMPACT),
        crate::i18n::row_layout(),
        |ui| {
            let name_w = (width - COURSE_ACTIONS_COMPACT_WIDTH - gap).max(40.0);
            variable_name_cell(editor, ui, actions, var, vars, name_w);
            course_variable_actions(
                ui,
                actions,
                &var.name,
                field_uses,
                COURSE_ACTIONS_COMPACT_WIDTH,
                true,
            );
        },
    );
    let uses_w = ui
        .painter()
        .layout_no_wrap(
            uses.clone(),
            egui::TextStyle::Small.resolve(ui.style()),
            p.text_secondary,
        )
        .size()
        .x
        .ceil()
        .max(40.0);
    ui.allocate_ui_with_layout(
        egui::vec2(width, coursecraft_render::CONTROL_COMPACT),
        crate::i18n::row_layout(),
        |ui| {
            variable_kind_cell(ui, actions, var, field_uses, COURSE_KIND_WIDTH);
            let initial = (width - COURSE_KIND_WIDTH - uses_w - 2.0 * gap).max(60.0);
            variable_initial_cell(&mut editor.ui.variables, ui, actions, var, initial);
            ui.add(egui::Label::new(
                coursecraft_render::small(uses).color(p.text_secondary),
            ))
            .on_hover_text(tl!(USES_HINT));
        },
    );
}

fn course_variable_row(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    var: &coursecraft_course::VariableDef,
    vars: &[coursecraft_course::VariableDef],
    cols: CourseCols,
) {
    let field_uses = editor.ui.variables.field_uses_of(&var.name);
    let uses = editor.ui.variables.uses_of(&var.name);
    let rtl = crate::i18n::is_rtl();

    if rtl {
        course_variable_actions(
            ui,
            actions,
            &var.name,
            field_uses,
            cols.actions,
            cols.compact_actions,
        );
        course_variable_uses_cell(ui, uses, cols.uses);
        variable_initial_cell(&mut editor.ui.variables, ui, actions, var, cols.initial);
        variable_kind_cell(ui, actions, var, field_uses, cols.kind);
        variable_name_cell(editor, ui, actions, var, vars, cols.name);
    } else {
        variable_name_cell(editor, ui, actions, var, vars, cols.name);
        variable_kind_cell(ui, actions, var, field_uses, cols.kind);
        variable_initial_cell(&mut editor.ui.variables, ui, actions, var, cols.initial);
        course_variable_uses_cell(ui, uses, cols.uses);
        course_variable_actions(
            ui,
            actions,
            &var.name,
            field_uses,
            cols.actions,
            cols.compact_actions,
        );
    }
}

/// The variable's name, renamed in place.
fn variable_name_cell(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    var: &coursecraft_course::VariableDef,
    vars: &[coursecraft_course::VariableDef],
    width: f32,
) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, coursecraft_render::CONTROL_COMPACT),
        crate::i18n::row_layout(),
        |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            let renaming_this = editor
                .ui
                .variables
                .renaming
                .as_ref()
                .is_some_and(|(old, _)| *old == var.name);
            if renaming_this {
                let mut commit = None;
                let state = &mut editor.ui.variables;
                if let Some((old, buffer)) = state.renaming.as_mut() {
                    let r = crate::widgets::text_field(
                        ui,
                        TextEdit::singleline(buffer)
                            .align(egui::Align2::LEFT_CENTER)
                            .desired_width((width - 8.0).max(60.0)),
                    );
                    if state.rename_focus {
                        r.request_focus();
                        state.rename_focus = false;
                    }
                    let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    if cancel {
                        commit = Some(None);
                    } else if r.lost_focus() {
                        commit = Some(Some((old.clone(), buffer.trim().to_owned())));
                    }
                }
                match commit {
                    Some(Some((old, new))) => {
                        if new != old {
                            if let Some(err) = variable_name_error(&new, vars) {
                                editor.ui.last_error =
                                    Some((err.to_owned(), editor.ui.current_time));
                                editor.ui.error_history.push(err.to_owned());
                                editor.ui.report.record(err);
                            } else {
                                actions.push((
                                    "variable.rename",
                                    serde_json::json!({ "name": old, "new_name": new }),
                                ));
                            }
                        }
                        editor.ui.variables.renaming = None;
                    }
                    Some(None) => editor.ui.variables.renaming = None,
                    None => {}
                }
            } else {
                let gap = 2.0;
                ui.spacing_mut().item_spacing.x = gap;
                let label_w = (width - coursecraft_render::CONTROL_COMPACT - gap).max(32.0);
                let lbl = ui
                    .allocate_ui_with_layout(
                        egui::vec2(label_w, coursecraft_render::CONTROL_COMPACT),
                        crate::i18n::row_layout(),
                        |ui| {
                            ui.set_max_width(label_w);
                            ui.add(
                                egui::Label::new(&var.name)
                                    .truncate()
                                    .sense(egui::Sense::click()),
                            )
                            .on_hover_text(&var.name)
                        },
                    )
                    .inner;
                let var_label = craft_i18n::fmt(tl!("Variable {name}"), &[("name", &var.name)]);
                lbl.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Label, true, var_label.clone())
                });
                let pencil = crate::widgets::icon_button(
                    ui,
                    coursecraft_render::Icon::PencilSimple,
                    tl!("Rename everywhere it is used"),
                );
                if lbl.double_clicked() || pencil.clicked() {
                    editor.ui.variables.renaming = Some((var.name.clone(), var.name.clone()));
                    editor.ui.variables.rename_focus = true;
                }
            }
        },
    );
}

/// The variable's type. Changing it is refused while fields depend on it.
fn variable_kind_cell(
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    var: &coursecraft_course::VariableDef,
    field_uses: usize,
    width: f32,
) {
    let kind = var.value.kind();
    let mut new_kind = kind;
    let popup_height =
        (ui.ctx().content_rect().height() * 0.8).max(crate::widgets::COMBO_MIN_POPUP_HEIGHT);
    let combo_w = width.max(40.0);
    ui.allocate_ui_with_layout(
        egui::vec2(width, coursecraft_render::CONTROL_COMPACT),
        crate::i18n::row_layout(),
        |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            ui.add_enabled_ui(field_uses == 0, |ui| {
                egui::ComboBox::from_id_salt(("var_kind_combo", &var.name))
                    .width(combo_w)
                    .height(popup_height)
                    .truncate()
                    .selected_text(tl!(value_kind_name(kind)))
                    .show_ui(ui, |ui| {
                        for k in ALL_VALUE_KINDS {
                            ui.selectable_value(&mut new_kind, k, tl!(value_kind_name(k)));
                        }
                    });
            })
            .response
            .on_disabled_hover_text(tl!(
                "Used by triggers, conditions or objects; remove those uses to change its type"
            ));
        },
    );
    if new_kind != kind {
        actions.push((
            "variable.change_type",
            serde_json::json!({ "name": var.name, "value": default_value(new_kind) }),
        ));
    }
}

fn variable_initial_cell(
    state: &mut VariablesState,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    var: &coursecraft_course::VariableDef,
    width: f32,
) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, coursecraft_render::CONTROL_COMPACT),
        crate::i18n::row_layout(),
        |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            match &var.value {
                Value::Bool(b) => {
                    let mut val = *b;
                    if crate::widgets::checkbox(ui, &mut val, "").changed() && val != *b {
                        actions.push((
                            "variable.set_value",
                            serde_json::json!({ "name": var.name, "value": val }),
                        ));
                    }
                }
                Value::Number(orig_n) => {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    number_options_button(state, ui, actions, var);
                    if let Some((lo, hi)) = var.random_start.and_then(|r| r.whole_bounds()) {
                        let range = craft_i18n::fmt(
                            tl!("Random {min} to {max}"),
                            &[("min", &lo.to_string()), ("max", &hi.to_string())],
                        );
                        ui.add(egui::Label::new(range.as_str()).truncate())
                            .on_hover_text(tl!("A new number is picked for each attempt"));
                        return;
                    }
                    let entry = state.edit_num.entry(var.name.clone()).or_insert(*orig_n);
                    let r = ui.add(DragValue::new(entry).speed(1.0));
                    let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (r.drag_stopped() || r.lost_focus() || enter)
                        && entry.is_finite()
                        && *entry != *orig_n
                    {
                        actions.push((
                            "variable.set_value",
                            serde_json::json!({ "name": var.name, "value": *entry }),
                        ));
                    }
                }
                Value::Text(orig_t) => {
                    let entry = state
                        .edit_text
                        .entry(var.name.clone())
                        .or_insert_with(|| orig_t.clone());
                    let r = crate::widgets::text_field(
                        ui,
                        TextEdit::singleline(entry)
                            .align(egui::Align2::LEFT_CENTER)
                            .desired_width((width - 4.0).max(36.0)),
                    );
                    let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (r.lost_focus() || enter) && entry != orig_t {
                        actions.push((
                            "variable.set_value",
                            serde_json::json!({ "name": var.name, "value": entry.as_str() }),
                        ));
                    }
                }
            }
        },
    );
}

/// The menu of a number variable: a random start value, and empty text when zero.
fn number_options_button(
    state: &mut VariablesState,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    var: &coursecraft_course::VariableDef,
) {
    let mut set = |field: &str, value: Json| {
        let mut params = serde_json::Map::new();
        params.insert("name".to_owned(), Json::from(var.name.as_str()));
        params.insert(field.to_owned(), value);
        actions.push(("variable.set_options", Json::Object(params)));
    };
    let button = crate::widgets::icon_button(
        ui,
        coursecraft_render::Icon::SlidersHorizontal,
        tl!("Number options"),
    );
    egui::Popup::menu(&button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let mut random = var.random_start.is_some();
            if crate::widgets::checkbox(ui, &mut random, tl!("Random start value")).changed() {
                set(
                    "random_start",
                    if random {
                        serde_json::json!({ "min": 1, "max": 10 })
                    } else {
                        Json::Null
                    },
                );
            }
            if let Some(saved) = var.random_start {
                let ends = state.edit_random.entry(var.name.clone()).or_insert(saved);
                let mut done = false;
                ui.horizontal(|ui| {
                    ui.label(tl!("From"));
                    let min = ui.add(DragValue::new(&mut ends.min).speed(1.0).max_decimals(0));
                    ui.label(tl!("to"));
                    let max = ui.add(DragValue::new(&mut ends.max).speed(1.0).max_decimals(0));
                    done = min.drag_stopped()
                        || min.lost_focus()
                        || max.drag_stopped()
                        || max.lost_focus();
                });
                if done && *ends != saved && ends.whole_bounds().is_some() {
                    set(
                        "random_start",
                        serde_json::json!({ "min": ends.min, "max": ends.max }),
                    );
                }
            }
            let mut empty = var.empty_when_zero;
            if crate::widgets::checkbox(ui, &mut empty, tl!("Empty text when zero"))
                .on_hover_text(tl!(
                    "A %reference% in text shows nothing while the value is 0"
                ))
                .changed()
            {
                set("empty_when_zero", Json::Bool(empty));
            }
        });
}

fn course_variable_uses_cell(ui: &mut Ui, uses: usize, width: f32) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, coursecraft_render::CONTROL_COMPACT),
        crate::i18n::row_layout(),
        |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            ui.label(uses.to_string());
        },
    );
}

fn course_variable_actions(
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    name: &str,
    field_uses: usize,
    width: f32,
    compact: bool,
) {
    let blocked = craft_i18n::fmt(
        tl!("Used {n} times by triggers, conditions or objects; remove those uses first"),
        &[("n", &field_uses.to_string())],
    );
    ui.allocate_ui_with_layout(
        egui::vec2(width, coursecraft_render::CONTROL_COMPACT),
        if compact {
            crate::i18n::row_layout()
        } else {
            egui::Layout::right_to_left(egui::Align::Center)
        },
        |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            if compact {
                let more = crate::widgets::icon_button(
                    ui,
                    coursecraft_render::Icon::DotsThree,
                    tl!("More actions"),
                );
                egui::Popup::menu(&more).show(|ui| {
                    if ui.button(tl!("Duplicate variable")).clicked() {
                        actions.push(("variable.duplicate", serde_json::json!({ "name": name })));
                        ui.close();
                    }
                    if ui.button(tl!("Copy reference")).clicked() {
                        ui.ctx().copy_text(format!("%{name}%"));
                        ui.ctx()
                            .data_mut(|d| d.insert_temp(copied_reference_id(), true));
                        ui.close();
                    }
                    if ui
                        .add_enabled(field_uses == 0, egui::Button::new(tl!("Delete variable")))
                        .on_disabled_hover_text(blocked)
                        .clicked()
                    {
                        actions.push(("variable.delete", serde_json::json!({ "name": name })));
                        ui.close();
                    }
                });
                return;
            }
            ui.spacing_mut().item_spacing.x = ACTIONS_BTN_GAP;
            if crate::widgets::icon_button_danger_reason(
                ui,
                coursecraft_render::Icon::Trash,
                field_uses == 0,
                tl!("Delete variable"),
                &blocked,
            )
            .clicked()
            {
                actions.push(("variable.delete", serde_json::json!({ "name": name })));
            }
            copy_reference_button(ui, name);
            if crate::widgets::icon_button(
                ui,
                coursecraft_render::Icon::Copy,
                tl!("Duplicate variable"),
            )
            .clicked()
            {
                actions.push(("variable.duplicate", serde_json::json!({ "name": name })));
            }
        },
    );
}

/// A button that copies `%name%` to the clipboard, ready to paste into text.
fn copy_reference_button(ui: &mut Ui, name: &str) {
    if crate::widgets::icon_button(
        ui,
        coursecraft_render::Icon::BracketsCurly,
        tl!("Copy %reference% for text"),
    )
    .clicked()
    {
        ui.ctx().copy_text(format!("%{name}%"));
        ui.ctx()
            .data_mut(|d| d.insert_temp(copied_reference_id(), true));
    }
}

fn builtin_copy_cell(ui: &mut Ui, cols: BuiltinCols, name: &str) {
    ui.allocate_ui_with_layout(
        egui::vec2(cols.copy, coursecraft_render::CONTROL_COMPACT),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| copy_reference_button(ui, name),
    );
}

fn show_builtin_variables(editor: &crate::Editor, ui: &mut Ui, p: &coursecraft_render::Palette) {
    let state = &editor.ui.variables;
    let intro = if editor.ui.master_view {
        tl!(
            "Type %Name% in master text, such as %Slide.Reference% in a footer; each slide shows its own value."
        )
    } else {
        tl!(
            "Kept up to date by the player. Use them in conditions, “variable changes” triggers and %Name% text; triggers cannot set them."
        )
    };
    ui.label(coursecraft_render::caption(intro).color(p.text_secondary));
    let table_avail_w = (ui.available_width() - 12.0).max(0.0);
    let cols = compute_builtin_cols(table_avail_w);
    ScrollArea::vertical()
        .id_salt("builtin_variables_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if cols.stacked {
                stacked_builtin_rows(state, ui, table_avail_w, p);
                return;
            }
            let mut rendered = 0usize;
            let rtl = crate::i18n::is_rtl();
            egui::Grid::new("builtin_variables_grid")
                .striped(true)
                .min_col_width(28.0)
                .spacing([COL_SPACING, 6.0])
                .show(ui, |ui| {
                    if rtl {
                        ui.label("");
                        ui.label(RichText::new(tl!("Description")).strong());
                        ui.label(RichText::new(tl!("Uses")).strong());
                        ui.label(RichText::new(tl!("Type")).strong());
                        ui.label(RichText::new(tl!("Name")).strong());
                    } else {
                        ui.label(RichText::new(tl!("Name")).strong());
                        ui.label(RichText::new(tl!("Type")).strong());
                        ui.label(RichText::new(tl!("Uses")).strong());
                        ui.label(RichText::new(tl!("Description")).strong());
                        ui.label("");
                    }
                    ui.end_row();
                    for group in BuiltinGroup::ALL {
                        let members: Vec<Builtin> = BUILTINS
                            .iter()
                            .copied()
                            .filter(|b| b.group() == group && state.matches_search(b.name()))
                            .collect();
                        if members.is_empty() {
                            continue;
                        }
                        let show_group_lbl = |ui: &mut Ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(cols.name, coursecraft_render::CONTROL_COMPACT),
                                crate::i18n::row_layout(),
                                |ui| {
                                    ui.set_max_width(cols.name);
                                    ui.add(
                                        egui::Label::new(
                                            coursecraft_render::caption(tl!(group.label()))
                                                .color(p.text_secondary),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                        };
                        if rtl {
                            ui.label("");
                            ui.label("");
                            ui.label("");
                            ui.label("");
                            show_group_lbl(ui);
                        } else {
                            show_group_lbl(ui);
                        }
                        ui.end_row();
                        for b in members {
                            rendered += 1;
                            let show_name = |ui: &mut Ui| {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(cols.name, coursecraft_render::CONTROL_COMPACT),
                                    crate::i18n::row_layout(),
                                    |ui| {
                                        ui.set_max_width(cols.name);
                                        ui.add(egui::Label::new(b.name()).truncate())
                                            .on_hover_text(b.name());
                                    },
                                );
                            };
                            let show_kind = |ui: &mut Ui| {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(cols.kind, coursecraft_render::CONTROL_COMPACT),
                                    crate::i18n::row_layout(),
                                    |ui| {
                                        ui.label(tl!(value_kind_name(b.kind())));
                                    },
                                );
                            };
                            let show_uses = |ui: &mut Ui| {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(cols.uses, coursecraft_render::CONTROL_COMPACT),
                                    crate::i18n::row_layout(),
                                    |ui| {
                                        ui.label(state.uses_of(b.name()).to_string());
                                    },
                                );
                            };
                            let description = tl!(b.description());
                            let show_desc = |ui: &mut Ui| {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(
                                        cols.description,
                                        coursecraft_render::CONTROL_COMPACT,
                                    ),
                                    crate::i18n::row_layout(),
                                    |ui| {
                                        ui.set_max_width(cols.description);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(description).color(p.text_secondary),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(description);
                                    },
                                );
                            };
                            if rtl {
                                builtin_copy_cell(ui, cols, b.name());
                                show_desc(ui);
                                show_uses(ui);
                                show_kind(ui);
                                show_name(ui);
                            } else {
                                show_name(ui);
                                show_kind(ui);
                                show_uses(ui);
                                show_desc(ui);
                                builtin_copy_cell(ui, cols, b.name());
                            }
                            ui.end_row();
                        }
                    }
                });
            if rendered == 0 {
                no_builtin_matches(ui, p);
            }
        });
}

fn no_builtin_matches(ui: &mut Ui, p: &coursecraft_render::Palette) {
    ui.add_space(6.0);
    ui.label(
        coursecraft_render::body(tl!("No built-in variable matches the search."))
            .color(p.text_secondary),
    );
}

/// The built-in variables in a narrow panel: name and copy button, then type and uses, then
/// the description on as many lines as it needs.
fn stacked_builtin_rows(
    state: &VariablesState,
    ui: &mut Ui,
    width: f32,
    p: &coursecraft_render::Palette,
) {
    let mut rendered = 0usize;
    for group in BuiltinGroup::ALL {
        let members: Vec<Builtin> = BUILTINS
            .iter()
            .copied()
            .filter(|b| b.group() == group && state.matches_search(b.name()))
            .collect();
        if members.is_empty() {
            continue;
        }
        ui.add_space(coursecraft_render::SPACE_SM);
        ui.label(coursecraft_render::caption(tl!(group.label())).color(p.text_secondary));
        for b in members {
            rendered += 1;
            ui.allocate_ui_with_layout(
                egui::vec2(width, coursecraft_render::CONTROL_COMPACT),
                crate::i18n::row_layout(),
                |ui| {
                    let copy_w = coursecraft_render::CONTROL_COMPACT + ui.spacing().item_spacing.x;
                    ui.allocate_ui_with_layout(
                        egui::vec2(
                            (width - copy_w).max(60.0),
                            coursecraft_render::CONTROL_COMPACT,
                        ),
                        crate::i18n::row_layout(),
                        |ui| {
                            ui.set_min_width((width - copy_w).max(60.0));
                            ui.add(egui::Label::new(b.name()).truncate())
                                .on_hover_text(b.name());
                        },
                    );
                    copy_reference_button(ui, b.name());
                },
            );
            let facts = craft_i18n::fmt(
                tl!("{type}. Uses: {n}"),
                &[
                    ("type", tl!(value_kind_name(b.kind()))),
                    ("n", &state.uses_of(b.name()).to_string()),
                ],
            );
            ui.label(coursecraft_render::small(facts).color(p.text_secondary));
            ui.add(
                egui::Label::new(
                    coursecraft_render::small(tl!(b.description())).color(p.text_secondary),
                )
                .wrap(),
            );
            ui.separator();
        }
    }
    if rendered == 0 {
        no_builtin_matches(ui, p);
    }
}

/// Why `trimmed` cannot name a new course variable beside `vars`, if it cannot.
fn variable_name_error(
    trimmed: &str,
    vars: &[coursecraft_course::VariableDef],
) -> Option<&'static str> {
    if trimmed.is_empty() {
        return Some(tl!("Enter a unique variable name"));
    }
    if trimmed.len() > 128 {
        return Some(tl!("Variable name must be 128 characters or fewer"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Some(tl!("Use only letters, numbers, '_' or '-'"));
    }
    if Builtin::from_name(trimmed).is_some() {
        return Some(tl!("That name is reserved for a built-in variable"));
    }
    if vars.iter().any(|v| v.name == trimmed) {
        return Some(tl!("Enter a unique variable name"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m91_t5_course_cols_fit_and_switch_to_compact_when_narrow() {
        let min_compact = MIN_COURSE_NAME
            + COURSE_KIND_WIDTH
            + MIN_COURSE_INITIAL
            + COURSE_USES_WIDTH
            + COURSE_ACTIONS_COMPACT_WIDTH
            + 4.0 * COL_SPACING;
        assert!(min_compact <= 424.0, "compact min {min_compact} too wide");

        for w in [FULL_ACTIONS_MIN_AVAIL, 700.0] {
            let wide = compute_course_cols(w);
            assert!(!wide.compact_actions);
            assert!(
                wide.name + wide.kind + wide.initial + wide.uses + wide.actions + 4.0 * COL_SPACING
                    <= w + 0.01
            );
        }

        for w in [min_compact, 424.0, 460.0] {
            let compact = compute_course_cols(w);
            assert!(compact.compact_actions);
            assert!(
                compact.name
                    + compact.kind
                    + compact.initial
                    + compact.uses
                    + compact.actions
                    + 4.0 * COL_SPACING
                    <= w + 0.01
            );
        }

        let hostile = compute_course_cols(f32::NAN);
        assert!(hostile.compact_actions);
        assert!(hostile.name.is_finite() && hostile.initial.is_finite());
    }

    #[test]
    fn m91_t5_builtin_cols_fit_within_available_width() {
        for w in [414.0, 430.0, 600.0, 900.0] {
            let cols = compute_builtin_cols(w);
            assert!(
                cols.name
                    + cols.kind
                    + cols.uses
                    + cols.description
                    + cols.copy
                    + 4.0 * COL_SPACING
                    <= w + 0.01
            );
        }
    }
}
