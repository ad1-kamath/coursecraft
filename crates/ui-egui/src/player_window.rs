//! Home › Player: the window that sets how the learner's player looks and works.
//!
//! Categories at the left, their options in the middle, and at the right the real
//! player drawn from the settings as they stand ([`crate::player_preview`]).
//!
//! The window edits a **draft**: its own engine session on a copy of the course. Each
//! change is an engine command run on the draft and remembered. OK runs the remembered
//! commands on the course as one batch, so one undo step; Cancel drops the draft. When
//! the course changes behind the window (an undo, an agent's edit, a picture added to
//! the project), the draft is made again from the new course and the commands are run on
//! it again; a command that no longer applies is left out and said so. Opening another
//! course closes the window.

use coursecraft_course::{
    CaptionPosition, ChromeMode, Course, LIGHT_BAR_COLOR, LIGHT_BAR_TEXT_COLOR, NavMode,
    PlayerLayout, PlayerOverrideField, SeekbarBehaviour, ThemeColorSlot,
};
use coursecraft_engine::Session;
use coursecraft_render::{DrawerTab, SIZE_SMALL, SPACE_MD, SPACE_SM, SPACE_XS, palette};
use egui::{DragValue, RichText, TextEdit, Ui, vec2};
use serde_json::{Value as Json, json};

use crate::course_settings::{
    CourseSettingsState, ImageChoice, bool_variable_names, caption_hex, image_picker,
    layout_picker, nav_mode_label, next_rule_editor, pending_player_edits, seekbar_hint,
    seekbar_label, show_labels_grid, slide_override_note,
};
use crate::dialog::{Dialog, Form};
use crate::font_picker::{FontPickerAction, show_font_picker};
use crate::player_preview::{PlayerPreview, PreviewPane};
use crate::{Editor, EditorRequest, PlayerImage};

/// The window's categories, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayerCategory {
    /// Layout, the player bar and its buttons, logo and title.
    #[default]
    Features,
    /// The slide menu, which slides it lists, and the transcript.
    Menu,
    Resources,
    Glossary,
    /// Dark or light, and the bar's colours.
    Colours,
    /// How captions look by default.
    Captions,
    /// The player's own words, for the course's language.
    Labels,
}

impl PlayerCategory {
    pub const ALL: [Self; 7] = [
        Self::Features,
        Self::Menu,
        Self::Resources,
        Self::Glossary,
        Self::Colours,
        Self::Captions,
        Self::Labels,
    ];

    /// English name, looked up through `tl!` when drawn.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Features => "Features",
            Self::Menu => "Menu",
            Self::Resources => "Resources",
            Self::Glossary => "Glossary",
            Self::Colours => "Colours",
            Self::Captions => "Captions",
            Self::Labels => "Text labels",
        }
    }

    fn icon(self) -> coursecraft_render::Icon {
        use coursecraft_render::Icon;
        match self {
            Self::Features => Icon::SlidersHorizontal,
            Self::Menu => Icon::List,
            Self::Resources => Icon::FolderOpen,
            Self::Glossary => Icon::Article,
            Self::Colours => Icon::Palette,
            Self::Captions => Icon::Subtitles,
            Self::Labels => Icon::TextT,
        }
    }

    /// The part of the player that shows this category's settings.
    fn pane(self) -> PreviewPane {
        match self {
            Self::Features | Self::Colours | Self::Labels => PreviewPane::Slide,
            Self::Menu => PreviewPane::Drawer(DrawerTab::Menu),
            Self::Resources => PreviewPane::Drawer(DrawerTab::Resources),
            Self::Glossary => PreviewPane::Drawer(DrawerTab::Glossary),
            Self::Captions => PreviewPane::Captions,
        }
    }
}

/// A command the author's change made, run on the draft and kept for OK.
struct Step {
    id: String,
    params: Json,
    /// The id of the resource or term the command made, which later steps may name.
    created: Option<String>,
}

/// The open Player window (`Editor::player_window`).
pub struct PlayerWindow {
    draft: Session,
    steps: Vec<Step>,
    /// The course the draft was made from: its revision and [`Editor::course_epoch`].
    base_revision: u64,
    epoch: u64,
    /// Counts the draft's changes, for the preview.
    version: u64,
    pub category: PlayerCategory,
    pub pane: PreviewPane,
    pub(crate) settings: CourseSettingsState,
    pub(crate) bar: String,
    pub(crate) bar_text: String,
    pub(crate) preview: PlayerPreview,
    /// Opened from the Publish window, which comes back when this one closes.
    from_publish: bool,
    /// Installed fonts chosen for the captions, added to the project on OK.
    fonts: Vec<String>,
    /// Files added to the project from this window, taken out again on Cancel.
    added_media: Vec<String>,
    /// What went wrong, or what an import skipped.
    message: Option<(String, bool)>,
}

impl PlayerWindow {
    fn new(editor: &Editor, from_publish: bool) -> Self {
        let mut window = Self {
            draft: Session::new(editor.session.course.clone()),
            steps: Vec::new(),
            base_revision: editor.session.revision,
            epoch: editor.course_epoch(),
            version: 0,
            category: PlayerCategory::default(),
            pane: PreviewPane::default(),
            settings: CourseSettingsState::default(),
            bar: String::new(),
            bar_text: String::new(),
            preview: PlayerPreview::default(),
            from_publish,
            fonts: Vec::new(),
            added_media: Vec::new(),
            message: None,
        };
        window.sync();
        window
    }

    /// The course as the window's settings make it.
    #[must_use]
    pub fn course(&self) -> &Course {
        &self.draft.course
    }

    /// Copy the draft into the field buffers.
    fn sync(&mut self) {
        self.settings.last_synced_revision = crate::SyncRevision::default();
        self.settings.sync(&self.draft.course, self.draft.revision);
        self.bar.clone_from(&self.draft.course.theme.player.bar.0);
        self.bar_text
            .clone_from(&self.draft.course.theme.player.bar_text.0);
        self.version = self.version.wrapping_add(1);
    }

    /// Run a command on the draft and keep it for OK.
    pub(crate) fn run(&mut self, id: &str, params: Json) -> Option<Json> {
        let before = self.draft.revision;
        match self.draft.execute(id, &params) {
            Ok(result) => {
                self.message = None;
                if self.draft.revision != before {
                    self.steps.push(Step {
                        id: id.to_owned(),
                        params,
                        created: result.get("id").and_then(Json::as_str).map(str::to_owned),
                    });
                    self.sync();
                }
                Some(result)
            }
            Err(e) => {
                self.message = Some((e.to_string(), true));
                self.sync();
                None
            }
        }
    }

    /// Commit texts that were typed but not yet committed.
    fn flush(&mut self) {
        let course = &self.draft.course;
        let mut runs = pending_player_edits(&self.settings, course);
        runs.extend(self.settings.resources.pending(course));
        let mut bar = serde_json::Map::new();
        for (key, draft, saved) in [
            ("bar", &self.bar, &course.theme.player.bar.0),
            ("bar_text", &self.bar_text, &course.theme.player.bar_text.0),
        ] {
            let draft = draft.trim();
            if draft != saved && coursecraft_course::normalize_hex(draft).is_some() {
                bar.insert(key.to_owned(), json!(draft));
            }
        }
        if !bar.is_empty() {
            runs.push(("course.set_theme", Json::Object(bar)));
        }
        for (id, params) in runs {
            self.run(id, params);
        }
    }

    /// Make the draft again from the course as it is now, with the window's own changes.
    fn rebase(&mut self, editor: &Editor) {
        self.flush();
        self.base_revision = editor.session.revision;
        self.draft = Session::new(editor.session.course.clone());
        let steps = std::mem::take(&mut self.steps);
        // A resource or term made again may get another id: later steps follow it.
        let mut renamed = std::collections::BTreeMap::new();
        let mut dropped = 0_usize;
        for mut step in steps {
            if let Some(id) = step.params.get_mut("id")
                && let Some(new) = id.as_str().and_then(|old| renamed.get(old))
            {
                *id = json!(new);
            }
            match self.draft.execute(&step.id, &step.params) {
                Ok(result) => {
                    let created = result.get("id").and_then(Json::as_str).map(str::to_owned);
                    if let (Some(old), Some(new)) = (&step.created, &created) {
                        renamed.insert(old.clone(), new.clone());
                    }
                    step.created = created;
                    self.steps.push(step);
                }
                Err(_) => dropped += 1,
            }
        }
        if dropped > 0 {
            self.message = Some((
                crate::tl!("The course changed: a setting that no longer applies was left out.")
                    .to_owned(),
                true,
            ));
        }
        self.sync();
    }
}

/// Import Player… with the window open: the preset goes into the draft. The error names
/// what is wrong with the file.
pub(crate) fn import_preset(editor: &mut Editor, params: Json) -> Result<Json, String> {
    let failed = || crate::tl!("Couldn't import player settings").to_owned();
    let Some(window) = editor.player_window.as_mut() else {
        return Err(failed());
    };
    window.run("course.import_player", params).ok_or_else(|| {
        window
            .message
            .as_ref()
            .map_or_else(failed, |(text, _)| text.clone())
    })
}

impl Editor {
    /// Home › Player: open the Player window, or bring back the open one.
    pub fn open_player_window(&mut self) {
        self.open_player_window_at(PlayerCategory::default(), false);
    }

    /// Open the Player window at `category`. `from_publish` brings the Publish window back
    /// when it closes.
    pub(crate) fn open_player_window_at(&mut self, category: PlayerCategory, from_publish: bool) {
        self.flush_pending_edits();
        if self.player_window.is_none() {
            self.player_window = Some(Box::new(PlayerWindow::new(self, from_publish)));
        }
        if let Some(window) = &mut self.player_window {
            window.category = category;
            window.pane = category.pane();
        }
    }

    /// Set or clear the player's logo or the cover image. The app calls this with a
    /// picture just added to the project.
    pub fn set_player_image(&mut self, target: PlayerImage, src: Option<&str>) {
        let params = json!({ target.key(): src });
        if target == PlayerImage::Logo
            && let Some(window) = &mut self.player_window
        {
            window.run("course.set_player", params);
            return;
        }
        self.run("course.set_player", params);
    }

    /// Point a player resource at a file just added to the project.
    pub fn set_resource_file(&mut self, resource: &str, src: &str) {
        let params = json!({ "id": resource, "target": { "kind": "file", "src": src } });
        if let Some(window) = &mut self.player_window {
            window.run("resource.update", params);
            return;
        }
        self.run("resource.update", params);
    }

    /// [`Editor::add_media_bytes`] for a file picked from the Player window, which takes it
    /// out of the project again on Cancel.
    pub fn add_player_media(&mut self, file_name: &str, bytes: &[u8]) -> Option<String> {
        let known: std::collections::BTreeSet<String> =
            self.media().iter().map(|(src, _)| src.clone()).collect();
        let src = self.add_media_bytes(file_name, bytes)?;
        if !known.contains(&src)
            && let Some(window) = &mut self.player_window
        {
            window.added_media.push(src.clone());
        }
        Some(src)
    }
}

/// What the author pressed in the footer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Close {
    Ok,
    Cancel,
}

/// Width of the category list, and of the options beside it.
const CATEGORY_WIDTH: f32 = 140.0;
const OPTIONS_WIDTH: f32 = 390.0;

/// Draw the Player window while it is open.
pub fn show_player_window(editor: &mut Editor, ctx: &egui::Context) {
    let Some(mut window) = editor.player_window.take() else {
        return;
    };
    if window.epoch != editor.course_epoch() {
        // Another course was opened: there is nothing left to apply the draft to.
        return;
    }
    if window.base_revision != editor.session.revision {
        window.rebase(editor);
    }

    let mut open = true;
    let mut close = None;
    let area = crate::dialog::dialog_area(ctx);
    // A press on Escape must not throw changes away: then only Cancel and × close.
    let untouched = window.steps.is_empty();
    Dialog::new(crate::tl!("Player"))
        .id(egui::Id::unique("player_window"))
        .open(&mut open)
        .resizable(true)
        .close_on_escape(untouched)
        .default_size(vec2(
            1140.0_f32.min(area.width() - 24.0),
            700.0_f32.min(area.height() - 24.0),
        ))
        .show_with_footer(ctx, |dialog| {
            const FOOTER: f32 = 64.0;
            let inner = dialog.ui().available_height();
            let height = (inner - FOOTER)
                .min(area.height() - 84.0 - FOOTER)
                .max(160.0);
            dialog.body_unscrolled(|ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_MD;
                    ui.allocate_ui_with_layout(
                        vec2(CATEGORY_WIDTH, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| show_categories(ui, &mut window),
                    );
                    divider(ui, height);
                    // A narrow window keeps the options readable and shrinks the preview.
                    let options_w = OPTIONS_WIDTH.min(ui.available_width() - 40.0).max(240.0);
                    ui.allocate_ui_with_layout(
                        vec2(options_w, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| show_options(editor, ui, &mut window, options_w, height),
                    );
                    divider(ui, height);
                    let preview_w = ui.available_width();
                    if preview_w > 60.0 {
                        ui.allocate_ui_with_layout(
                            vec2(preview_w, height),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| show_preview(editor, ui, &mut window),
                        );
                    }
                });
            });
            dialog.footer(|ui| close = show_footer(editor, ui, &mut window));
        });
    if !open {
        close = Some(Close::Cancel);
    }
    let done = match close {
        None => false,
        Some(Close::Cancel) => {
            cancel(editor, &window);
            true
        }
        Some(Close::Ok) => apply(editor, &mut window),
    };
    if !done {
        editor.player_window = Some(window);
        return;
    }
    if window.from_publish {
        editor.ui.publish.open = true;
        editor.refresh_validation();
    }
}

fn divider(ui: &mut Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, height), egui::Sense::hover());
    let color = palette(ui.ctx()).border;
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        egui::Stroke::new(1.0, color),
    );
}

/// Take out the files this window added, unless something uses them by now.
fn cancel(editor: &mut Editor, window: &PlayerWindow) {
    if window.added_media.is_empty() {
        return;
    }
    let unused = crate::media_library::unused_srcs(editor);
    let before = editor.media.as_slice().len();
    editor
        .media
        .retain(|(src, _)| !(window.added_media.contains(src) && unused.contains(src)));
    if editor.media.as_slice().len() != before {
        editor.mark_media_changed();
    }
}

/// Run the window's changes on the course as one undo step. False when the course refused
/// them: the window stays, with the reason.
fn apply(editor: &mut Editor, window: &mut PlayerWindow) -> bool {
    window.flush();
    if window.message.as_ref().is_some_and(|(_, error)| *error) {
        return false;
    }
    if window.base_revision != editor.session.revision {
        window.rebase(editor);
    }
    if window.draft.course != editor.session.course {
        let steps: Vec<(String, Json)> = window
            .steps
            .iter()
            .map(|step| (step.id.clone(), step.params.clone()))
            .collect();
        if editor
            .run_batch_named(Some("Player settings"), &steps)
            .is_none()
        {
            let reason = editor.ui.last_error.as_ref().map(|(text, _)| text.clone());
            window.message = Some((reason.unwrap_or_default(), true));
            return false;
        }
    }
    let font = &editor.session.course.player.caption_style.font;
    if let Some(family) = window
        .fonts
        .iter()
        .find(|f| font.as_deref() == Some(f.as_str()))
    {
        let request = EditorRequest::AddSystemFont {
            family: family.clone(),
            apply: None,
        };
        editor.pending_requests.push(request);
    }
    true
}

fn show_categories(ui: &mut Ui, window: &mut PlayerWindow) {
    ui.set_width(CATEGORY_WIDTH);
    ui.spacing_mut().item_spacing.y = 4.0;
    let p = palette(ui.ctx());
    for category in PlayerCategory::ALL {
        let selected = window.category == category;
        let name = crate::tl!(category.label());
        let (rect, response) =
            ui.allocate_exact_size(vec2(CATEGORY_WIDTH, 32.0), egui::Sense::click());
        let fill = if selected {
            p.accent.gamma_multiply(0.16)
        } else if response.hovered() {
            p.hover_raised
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 4.0, fill);
        if selected || response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                4.0,
                egui::Stroke::new(1.0, p.accent),
                egui::StrokeKind::Inside,
            );
        }
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 4.0))),
            |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add(
                        egui::Label::new(
                            coursecraft_render::icon(category.icon(), 16.0).color(p.text),
                        )
                        .selectable(false),
                    );
                    ui.add(
                        egui::Label::new(RichText::new(name).color(p.text))
                            .selectable(false)
                            .truncate(),
                    );
                });
            },
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, selected, name.to_owned())
        });
        if response.clicked() && !selected {
            window.flush();
            window.category = category;
            window.pane = category.pane();
        }
    }
}

fn show_options(
    editor: &mut Editor,
    ui: &mut Ui,
    window: &mut PlayerWindow,
    width: f32,
    height: f32,
) {
    ui.set_width(width);
    ui.spacing_mut().scroll.floating = false;
    egui::ScrollArea::vertical()
        .id_salt(("player_window_options", window.category.label()))
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            #[cfg(test)]
            crate::scroll_audit::record_scroll(ui.ctx(), ui.layer_id(), ui.clip_rect(), true, true);
            // Room for the scroll bar's edge.
            ui.set_max_width((ui.available_width() - 6.0).max(200.0));
            ui.heading(crate::tl!(window.category.label()));
            ui.add_space(SPACE_XS);
            match window.category {
                PlayerCategory::Features => show_features(editor, ui, window),
                PlayerCategory::Menu => show_menu(ui, window),
                PlayerCategory::Resources => show_resources(editor, ui, window),
                PlayerCategory::Glossary => show_glossary(ui, window),
                PlayerCategory::Colours => show_colours(ui, window),
                PlayerCategory::Captions => show_captions(editor, ui, window),
                PlayerCategory::Labels => show_labels(ui, window),
            }
            ui.add_space(SPACE_MD);
        });
}

fn help(ui: &mut Ui, text: &str) {
    let color = palette(ui.ctx()).text_secondary;
    ui.label(RichText::new(text).size(SIZE_SMALL).color(color));
}

/// A group title with space above it.
fn group(ui: &mut Ui, title: &str) {
    ui.add_space(SPACE_MD);
    ui.strong(title);
    ui.add_space(2.0);
}

/// The indent that puts a help line under its check box's text.
fn under_check(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(ui.spacing().icon_width + ui.spacing().icon_spacing);
        ui.vertical(add);
    });
}

/// A switch with one line of help under it. True when the author changed it.
fn switch(ui: &mut Ui, on: &mut bool, label: &str, text: &str) -> bool {
    let changed = ui
        .checkbox(on, label)
        .on_disabled_hover_text(crate::tl!("Turn the player bar on to use this"))
        .changed();
    under_check(ui, |ui| help(ui, text));
    changed
}

fn show_features(editor: &mut Editor, ui: &mut Ui, window: &mut PlayerWindow) {
    let mut run: Option<Json> = None;
    let mut clear: Option<PlayerOverrideField> = None;
    let course = &window.draft.course;
    let state = &mut window.settings;

    ui.strong(crate::tl!("Layout"));
    ui.add_space(SPACE_XS);
    if let Some(layout) = layout_picker(ui, state.layout) {
        run = Some(json!({ "layout": layout }));
    }
    if state.layout == PlayerLayout::Sidebar && !(state.show_bar && state.show_menu) {
        ui.add_space(SPACE_XS);
        ui.colored_label(
            palette(ui.ctx()).warning,
            crate::tl!("The side menu needs the player bar and the slide menu: turn them on."),
        );
    }

    group(ui, crate::tl!("Player bar"));
    if switch(
        ui,
        &mut state.show_bar,
        crate::tl!("Show the player bar"),
        crate::tl!("The strip under the slide. Off, the slide has the whole window."),
    ) {
        run = Some(json!({ "show_bar": state.show_bar }));
    }
    clear = clear.or(slide_override_note(
        ui,
        course,
        PlayerOverrideField::ShowBar,
        None,
    ));
    ui.add_enabled_ui(state.show_bar, |ui| {
        group(ui, crate::tl!("Moving through the course"));
        if switch(
            ui,
            &mut state.show_nav,
            crate::tl!("Previous and Next buttons"),
            crate::tl!("Off, learners move only with your own buttons and triggers."),
        ) {
            run = Some(json!({ "show_nav": state.show_nav }));
        }
        clear = clear.or(slide_override_note(
            ui,
            course,
            PlayerOverrideField::ShowNav,
            None,
        ));
        if switch(
            ui,
            &mut state.show_submit,
            crate::tl!("Submit button on question slides"),
            crate::tl!("Takes the place of Previous and Next until the question is answered."),
        ) {
            run = Some(json!({ "show_submit": state.show_submit }));
        }
        clear = clear.or(slide_override_note(
            ui,
            course,
            PlayerOverrideField::ShowSubmit,
            None,
        ));
        if switch(
            ui,
            &mut state.swipe_to_navigate,
            crate::tl!("Swipe to navigate"),
            crate::tl!("On touch screens, swipe left for Next and right for Previous."),
        ) {
            run = Some(json!({ "swipe_to_navigate": state.swipe_to_navigate }));
        }
        for (field, label) in [
            (PlayerOverrideField::SwipePrev, "Swipe Previous"),
            (PlayerOverrideField::SwipeNext, "Swipe Next"),
        ] {
            clear = clear.or(slide_override_note(ui, course, field, Some(label)));
        }
        let form = Form::new(ui, &[crate::tl!("Next unlocks"), crate::tl!("Seekbar")]);
        ui.add_space(SPACE_XS);
        form.row(ui, crate::tl!("Next unlocks"), |ui, _| {
            ui.vertical(|ui| {
                let names = bool_variable_names(course);
                if let Some(Some(rule)) = next_rule_editor(
                    ui,
                    "course_next_requires",
                    Some(&state.next_requires),
                    false,
                    true,
                    &names,
                ) {
                    run = Some(json!({ "next_requires": rule }));
                }
            });
        });
        clear = clear.or(slide_override_note(
            ui,
            course,
            PlayerOverrideField::NextRequires,
            None,
        ));

        group(ui, crate::tl!("Slide controls"));
        if switch(
            ui,
            &mut state.show_seekbar,
            crate::tl!("Seekbar"),
            crate::tl!("Shows where the slide's timeline is."),
        ) {
            run = Some(json!({ "show_seekbar": state.show_seekbar }));
        }
        clear = clear.or(slide_override_note(
            ui,
            course,
            PlayerOverrideField::ShowSeekbar,
            None,
        ));
        if state.show_seekbar {
            under_check(ui, |ui| {
                let mut mode = state.seekbar;
                let width = (ui.available_width() - 8.0).max(120.0);
                crate::widgets::styled_combo(ui, "course_seekbar_behaviour", width)
                    .selected_text(seekbar_label(mode))
                    .show_ui(ui, |ui| {
                        for choice in [
                            SeekbarBehaviour::Free,
                            SeekbarBehaviour::Locked,
                            SeekbarBehaviour::UntilTimelineEnds,
                        ] {
                            ui.selectable_value(&mut mode, choice, seekbar_label(choice))
                                .on_hover_text(seekbar_hint(choice));
                        }
                    });
                help(ui, seekbar_hint(mode));
                if mode != state.seekbar {
                    run = Some(json!({ "seekbar": mode }));
                }
            });
        }
        for (key, on, label, text) in [
            (
                "show_volume",
                &mut state.show_volume,
                crate::tl!("Volume"),
                crate::tl!("Mute, and how loud sound and video play."),
            ),
            (
                "show_captions",
                &mut state.show_captions,
                crate::tl!("Captions"),
                crate::tl!("The CC button and the caption text size."),
            ),
            (
                "show_speed",
                &mut state.show_speed,
                crate::tl!("Playback speed"),
                crate::tl!("Learners can play the slide slower or faster."),
            ),
            (
                "show_fullscreen",
                &mut state.show_fullscreen,
                crate::tl!("Full screen"),
                crate::tl!("Fill the learner's screen with the course."),
            ),
        ] {
            if switch(ui, on, label, text) {
                run = Some(json!({ key: *on }));
            }
        }

        group(ui, crate::tl!("Title and logo"));
        if switch(
            ui,
            &mut state.show_title,
            crate::tl!("Course title"),
            crate::tl!("In the player bar when there is room."),
        ) {
            run = Some(json!({ "show_title": state.show_title }));
        }
        ui.add_space(SPACE_XS);
        let form = Form::new(ui, &[crate::tl!("Logo")]);
        match image_picker(
            ui,
            &form,
            crate::tl!("Logo"),
            "course_player_logo",
            state.logo.as_deref(),
            &editor.media,
        ) {
            Some(ImageChoice::Set(src)) => run = Some(json!({ "logo": src })),
            Some(ImageChoice::Clear) => run = Some(json!({ "logo": null })),
            Some(ImageChoice::Add) => {
                editor
                    .pending_requests
                    .push(EditorRequest::PickPlayerImage {
                        target: PlayerImage::Logo,
                    });
            }
            None => {}
        }
    });

    if let Some(params) = run {
        window.run("course.set_player", params);
    }
    if let Some(field) = clear {
        window.run(
            "course.clear_slide_player_overrides",
            json!({ "field": field.key() }),
        );
    }
}

fn show_menu(ui: &mut Ui, window: &mut PlayerWindow) {
    let mut run: Option<Json> = None;
    let mut clear = None;
    let mut hide: Option<(String, bool)> = None;
    let course = &window.draft.course;
    let state = &mut window.settings;
    ui.add_enabled_ui(state.show_bar, |ui| {
        if switch(
            ui,
            &mut state.show_menu,
            crate::tl!("Slide menu"),
            crate::tl!("The list of slides, with Resources and Glossary beside it."),
        ) {
            run = Some(json!({ "show_menu": state.show_menu }));
        }
        clear = slide_override_note(ui, course, PlayerOverrideField::ShowMenu, None);
        ui.add_enabled_ui(state.show_menu, |ui| {
            if switch(
                ui,
                &mut state.show_transcript,
                crate::tl!("Transcript"),
                crate::tl!("Slide notes as a tab beside the menu."),
            ) {
                run = Some(json!({ "show_transcript": state.show_transcript }));
            }
        });
    });

    group(ui, crate::tl!("Menu access"));
    let hint = |mode: NavMode| match mode {
        NavMode::Free => crate::tl!("Learners can open any slide from the menu."),
        NavMode::Restricted => crate::tl!("Learners can open the slides they have already seen."),
        NavMode::Locked => crate::tl!("The menu shows the slides, but none can be opened from it."),
    };
    let mut mode = state.navigation;
    crate::widgets::styled_combo(ui, "course_navigation_mode", 180.0)
        .selected_text(nav_mode_label(mode))
        .show_ui(ui, |ui| {
            for choice in [NavMode::Free, NavMode::Restricted, NavMode::Locked] {
                ui.selectable_value(&mut mode, choice, nav_mode_label(choice))
                    .on_hover_text(hint(choice));
            }
        });
    help(ui, hint(mode));
    if mode != state.navigation {
        run = Some(json!({ "navigation": mode }));
    }

    group(ui, crate::tl!("Slides in the menu"));
    help(ui, crate::tl!("Checked slides appear in the player menu."));
    ui.add_space(SPACE_XS);
    for (index, scene) in course.scenes.iter().enumerate() {
        let title = if scene.title.trim().is_empty() {
            let n = index.saturating_add(1).to_string();
            craft_i18n::fmt(crate::tl!("Scene {n}"), &[("n", n.as_str())])
        } else {
            scene.title.clone()
        };
        ui.label(RichText::new(title).color(palette(ui.ctx()).text_secondary));
        ui.indent(("player_menu_scene", scene.id.as_str()), |ui| {
            for slide in &scene.slides {
                let mut shown = !slide.hide_from_menu;
                let name = if slide.title.trim().is_empty() {
                    slide.id.as_str()
                } else {
                    slide.title.as_str()
                };
                if ui.checkbox(&mut shown, name).changed() {
                    hide = Some((slide.id.clone(), !shown));
                }
            }
        });
    }

    if let Some(params) = run {
        window.run("course.set_player", params);
    }
    if let Some(field) = clear {
        window.run(
            "course.clear_slide_player_overrides",
            json!({ "field": field.key() }),
        );
    }
    if let Some((slide, hide)) = hide {
        window.run(
            "slide.update",
            json!({ "slide": slide, "hide_from_menu": hide }),
        );
    }
}

fn show_resources(editor: &mut Editor, ui: &mut Ui, window: &mut PlayerWindow) {
    help(
        ui,
        crate::tl!("Links and files the learner can open from the player's Resources tab."),
    );
    ui.add_space(SPACE_SM);
    let actions = window.settings.resources.show_resources(ui);
    for (id, params) in actions.runs {
        window.run(id, params);
    }
    if let Some(resource) = actions.pick_file {
        editor
            .pending_requests
            .push(EditorRequest::PickResourceFile { resource });
    }
    // The first resource makes the tab, which the preview can then open.
    window.pane = window.category.pane();
}

fn show_glossary(ui: &mut Ui, window: &mut PlayerWindow) {
    help(
        ui,
        crate::tl!("Words and what they mean, in the player's Glossary tab."),
    );
    ui.add_space(SPACE_SM);
    let actions = window.settings.resources.show_glossary(ui);
    for (id, params) in actions.runs {
        window.run(id, params);
    }
    window.pane = window.category.pane();
}

fn show_colours(ui: &mut Ui, window: &mut PlayerWindow) {
    use crate::properties::{is_committed, show_color_field};
    let mut patch: Option<Json> = None;
    let theme = &window.draft.course.theme;

    ui.strong(crate::tl!("Background and menu"));
    ui.add_space(SPACE_XS);
    ui.horizontal(|ui| {
        for (mode, label, bar, bar_text) in [
            (
                ChromeMode::Dark,
                crate::tl!("Dark"),
                coursecraft_course::default_bar_color().0,
                coursecraft_course::default_bar_text_color().0,
            ),
            (
                ChromeMode::Light,
                crate::tl!("Light"),
                LIGHT_BAR_COLOR.to_owned(),
                LIGHT_BAR_TEXT_COLOR.to_owned(),
            ),
        ] {
            if ui
                .selectable_label(theme.player.mode == mode, label)
                .clicked()
            {
                patch = Some(json!({ "player_mode": mode, "bar": bar, "bar_text": bar_text }));
            }
        }
    });
    help(
        ui,
        crate::tl!("Sets the ground around the slide, the menu and matching bar colours."),
    );

    group(ui, crate::tl!("Player bar"));
    for (label, key, id, buffer, saved) in [
        (
            "Bar fill",
            "bar",
            "player_props_bar",
            &mut window.bar,
            &theme.player.bar.0,
        ),
        (
            "Bar text",
            "bar_text",
            "player_props_bar_text",
            &mut window.bar_text,
            &theme.player.bar_text.0,
        ),
    ] {
        let (response, valid) = show_color_field(ui, label, buffer, id);
        if patch.is_none() && is_committed(&response, ui) && valid && buffer.trim() != saved {
            patch = Some(json!({ key: buffer.trim() }));
        }
    }

    group(ui, crate::tl!("Accent"));
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
        if let Some(color) =
            coursecraft_render::parse_color(&theme.effective_slot(ThemeColorSlot::Accent))
        {
            ui.painter().rect_filled(rect, 4.0, color);
        }
        ui.label(crate::tl!("Accent 1"));
    });
    help(
        ui,
        crate::tl!("The player uses the theme's Accent 1. Change it under Design › Colours."),
    );

    if let Some(params) = patch {
        window.run("course.set_theme", params);
    }
}

fn show_captions(editor: &mut Editor, ui: &mut Ui, window: &mut PlayerWindow) {
    help(
        ui,
        crate::tl!(
            "How captions look by default. Learners can still make them larger from the Aa button in the player."
        ),
    );
    ui.add_space(SPACE_SM);
    let mut patch: Option<Json> = None;
    let form = Form::new(
        ui,
        &[
            crate::tl!("Font"),
            crate::tl!("Size"),
            crate::tl!("Text colour"),
            crate::tl!("Box colour"),
            crate::tl!("Box opacity"),
            crate::tl!("Position"),
        ],
    );
    editor.ui.properties_lists.ensure(
        editor.session.revision,
        &editor.session.course,
        &editor.media,
    );
    form.row(ui, crate::tl!("Font"), |ui, _| {
        ui.horizontal_wrapped(|ui| {
            let shown = window
                .settings
                .caption_font
                .clone()
                .unwrap_or_else(|| crate::tl!("Player font").to_owned());
            let state = &mut editor.ui;
            let picked = show_font_picker(
                ui,
                "course_caption_font",
                &shown,
                None,
                false,
                &state.properties_lists.font_families,
                &mut state.properties.recent_fonts,
                state.system_fonts.as_deref(),
                &mut state.properties.system_fonts_list_requested,
                &mut state.properties.system_font_search,
                &mut editor.pending_requests,
            );
            match picked {
                Some(FontPickerAction::PickCourseOrRecent { family, .. }) => {
                    patch = Some(json!({ "font": family }));
                }
                Some(FontPickerAction::PickSystem { family, .. }) => {
                    patch = Some(json!({ "font": family.as_str() }));
                    window.fonts.push(family);
                }
                Some(FontPickerAction::AddFont) => {
                    editor.pending_requests.push(EditorRequest::PickFonts);
                }
                None => {}
            }
            if window.settings.caption_font.is_some()
                && ui.button(crate::tl!("Use player font")).clicked()
            {
                patch = Some(json!({ "font": null }));
            }
        });
    });
    let state = &mut window.settings;
    form.row(ui, crate::tl!("Size"), |ui, _| {
        let response = ui.add(
            DragValue::new(&mut state.caption_size_pct)
                .range(1.5..=15.0)
                .speed(0.1)
                .max_decimals(1)
                .suffix(" %"),
        );
        if number_committed(&response) && state.caption_size_pct.is_finite() {
            let permille = (state.caption_size_pct * 10.0).round() as i64;
            patch = Some(json!({ "size_permille": permille }));
        }
    });
    form.row(ui, "", |ui, _| {
        help(ui, crate::tl!("A share of the slide's height."));
    });
    let saved = &window.draft.course.player.caption_style;
    for (label, key, id, buffer, saved) in [
        (
            crate::tl!("Text colour"),
            "text_color",
            "course_caption_text",
            &mut state.caption_text,
            &saved.text_color,
        ),
        (
            crate::tl!("Box colour"),
            "background_color",
            "course_caption_background",
            &mut state.caption_background,
            &saved.background_color,
        ),
    ] {
        form.row(ui, label, |ui, _| {
            let (response, _) = crate::properties::show_color_field(ui, "", buffer, id);
            if crate::properties::is_committed(&response, ui) {
                if let Some(hex) = caption_hex(buffer) {
                    if hex != *saved {
                        patch = Some(json!({ key: hex }));
                    }
                } else {
                    // Not a colour: show the saved one again instead of keeping the typo.
                    buffer.clone_from(saved);
                }
            }
        });
    }
    form.row(ui, crate::tl!("Box opacity"), |ui, _| {
        let response = ui.add(
            DragValue::new(&mut state.caption_opacity)
                .range(0.0..=100.0)
                .speed(1.0)
                .max_decimals(0)
                .suffix(" %"),
        );
        if number_committed(&response) && state.caption_opacity.is_finite() {
            let opacity = state.caption_opacity.round() as i64;
            patch = Some(json!({ "background_opacity": opacity }));
        }
    });
    form.row(ui, crate::tl!("Position"), |ui, _| {
        ui.horizontal(|ui| {
            for (choice, key, label) in [
                (CaptionPosition::Bottom, "bottom", crate::tl!("Bottom")),
                (CaptionPosition::Top, "top", crate::tl!("Top")),
            ] {
                let on = state.caption_position == choice;
                if ui.selectable_label(on, label).clicked() && !on {
                    patch = Some(json!({ "position": key }));
                }
            }
        });
    });
    if let Some(patch) = patch {
        window.run("course.set_player", json!({ "caption_style": patch }));
    }
}

/// A number is committed when the drag stops or a typed value changes it.
fn number_committed(response: &egui::Response) -> bool {
    response.drag_stopped() || (response.changed() && !response.dragged())
}

fn show_labels(ui: &mut Ui, window: &mut PlayerWindow) {
    help(
        ui,
        crate::tl!("The player's own words. Change one to match your course or its language."),
    );
    ui.add_space(SPACE_SM);
    let course = &window.draft.course;
    let state = &mut window.settings;
    let own: Vec<String> = course
        .strings
        .keys()
        .filter(|key| coursecraft_course::chrome_string_default(key).is_some())
        .cloned()
        .collect();
    let mut reset = false;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 100.0).clamp(80.0, 260.0);
        ui.add(
            TextEdit::singleline(&mut state.label_search)
                .hint_text(crate::tl!("Search labels…"))
                .desired_width(width),
        );
        reset = ui
            .add_enabled(!own.is_empty(), egui::Button::new(crate::tl!("Reset All")))
            .on_disabled_hover_text(crate::tl!("No custom text labels to reset"))
            .clicked();
    });
    ui.add_space(SPACE_SM);
    let mut updates = Vec::new();
    let query = state.label_search.trim().to_ascii_lowercase();
    show_labels_grid(ui, course, state, &query, &mut updates);
    let strings: serde_json::Map<String, Json> = if reset {
        own.into_iter().map(|key| (key, Json::Null)).collect()
    } else {
        updates.into_iter().collect()
    };
    if !strings.is_empty() {
        window.run("course.set_strings", json!({ "strings": strings }));
    }
}

/// The slide the preview shows: the one being edited, else the course's first.
fn preview_slide(editor: &Editor, course: &Course) -> String {
    let selected = editor.selection.slide.as_str();
    course
        .slides()
        .find(|s| s.id == selected && s.draw.is_none())
        .or_else(|| course.slides().next())
        .map(|s| s.id.clone())
        .unwrap_or_default()
}

fn show_preview(editor: &mut Editor, ui: &mut Ui, window: &mut PlayerWindow) {
    let panes = PreviewPane::available(&window.draft.course);
    // A tab with nothing in it yet is not in the player: show the slide.
    let shown = if panes.contains(&window.pane) {
        window.pane
    } else {
        PreviewPane::Slide
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(RichText::new(crate::tl!("Preview")).strong());
        ui.add_space(SPACE_XS);
        for pane in panes {
            if ui.selectable_label(shown == pane, pane.label()).clicked() {
                window.pane = pane;
            }
        }
    });
    ui.add_space(SPACE_XS);
    let slide = preview_slide(editor, &window.draft.course);
    let size = vec2(ui.available_width() - 2.0, ui.available_height() - 4.0);
    let source = crate::MemoryMediaSource::from_store(&editor.media);
    window.preview.show(
        ui,
        size,
        &window.draft.course,
        window.version,
        &slide,
        shown,
        (&mut editor.media_cache, &source),
    );
}

fn show_footer(editor: &mut Editor, ui: &mut Ui, window: &mut PlayerWindow) -> Option<Close> {
    let mut close = None;
    ui.add_space(SPACE_SM);
    ui.horizontal(|ui| {
        if ui
            .button(crate::tl!("Save Player…"))
            .on_hover_text(crate::tl!(
                "Save these settings to a file, to use in other courses"
            ))
            .clicked()
        {
            window.flush();
            save_preset(editor, window);
        }
        if ui
            .button(crate::tl!("Import Player…"))
            .on_hover_text(crate::tl!("Load settings saved from another course"))
            .clicked()
        {
            window.flush();
            editor
                .pending_requests
                .push(EditorRequest::ImportPlayerSettings);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::primary_button(ui, crate::tl!("OK")).clicked() {
                close = Some(Close::Ok);
            }
            if ui.button(crate::tl!("Cancel")).clicked() {
                close = Some(Close::Cancel);
            }
            if let Some((text, error)) = &window.message {
                let p = palette(ui.ctx());
                let color = if *error { p.danger } else { p.text_secondary };
                ui.add(
                    egui::Label::new(RichText::new(text).size(SIZE_SMALL).color(color)).truncate(),
                )
                .on_hover_text(text);
            }
        });
    });
    close
}

/// Ask the app to save the draft's player settings as a `.ccplayer.json` file.
fn save_preset(editor: &mut Editor, window: &mut PlayerWindow) {
    let saved = window
        .draft
        .execute("course.export_player", &json!({}))
        .map_err(|e| e.to_string())
        .and_then(|preset| serde_json::to_string_pretty(&preset).map_err(|e| e.to_string()));
    match saved {
        Ok(text) => editor.request(EditorRequest::SaveText {
            text,
            file_name: format!("{}.ccplayer.json", preset_slug(&window.draft.course.title)),
        }),
        Err(error) => {
            window.message = Some((
                crate::i18n::translate_with(
                    "Couldn't write player settings: {error}",
                    &[("error", &error)],
                ),
                true,
            ));
        }
    }
}

fn preset_slug(title: &str) -> String {
    let slug: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        "player".to_owned()
    } else {
        slug.to_owned()
    }
}
