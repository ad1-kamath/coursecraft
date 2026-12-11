//! Course settings window: a tabbed dialog for the course (General), the
//! player's layout and controls, quiz grading, LMS tracking and resources.

#[path = "course_settings_output.rs"]
pub mod output;

use crate::dialog::{Dialog, Form};
use coursecraft_course::{
    Course, NavMode, NextRequirement, PlayerLayout, PlayerOverrideField, SeekbarBehaviour,
    ValueKind,
};
use egui::{DragValue, TextEdit};

/// Names of the true/false variables a "Next unlocks" rule can watch.
#[must_use]
pub fn bool_variable_names(course: &Course) -> Vec<String> {
    let mut names: Vec<String> = coursecraft_course::BUILTINS
        .iter()
        .filter(|b| b.kind() == ValueKind::Bool)
        .map(|b| b.name().to_owned())
        .collect();
    names.extend(
        course
            .variables
            .iter()
            .filter(|v| v.value.kind() == ValueKind::Bool)
            .map(|v| v.name.clone()),
    );
    names
}

/// How many slide names an override note lists before it shortens the list.
const OVERRIDE_NOTE_NAMES: usize = 3;

/// The note under a course player setting when slides set their own value for it,
/// so the dialog never shows a setting the player does not apply. Names the
/// slides and offers to make the course setting apply on every slide. Returns
/// `field` when the author asks for that.
pub(crate) fn slide_override_note(
    ui: &mut egui::Ui,
    course: &Course,
    field: PlayerOverrideField,
    label: Option<&str>,
) -> Option<PlayerOverrideField> {
    let slides = course.slides_overriding(field);
    if slides.is_empty() {
        return None;
    }
    let mut names: Vec<&str> = slides
        .iter()
        .take(OVERRIDE_NOTE_NAMES)
        .map(|slide| {
            if slide.title.trim().is_empty() {
                slide.id.as_str()
            } else {
                slide.title.as_str()
            }
        })
        .collect();
    if slides.len() > OVERRIDE_NOTE_NAMES {
        names.push("…");
    }
    let names = names.join(", ");
    // Where two notes sit side by side (the two swipe directions under one
    // checkbox) each names its setting, so the pair is not two identical
    // unlabelled warnings.
    let note = match label {
        Some(label) => crate::i18n::translate_with(
            "{setting}: these slides use their own setting: {slides}",
            &[("setting", crate::tl!(label)), ("slides", names.as_str())],
        ),
        None => crate::i18n::translate_with(
            "These slides use their own setting: {slides}",
            &[("slides", names.as_str())],
        ),
    };
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(note)
                .color(coursecraft_render::palette(ui.ctx()).warning)
                .size(coursecraft_render::SIZE_SMALL),
        );
        if crate::quiet_button(
            ui,
            crate::tl!("Use on all slides"),
            crate::QuietTone::Secondary,
            true,
        )
        .on_hover_text(crate::tl!(
            "Remove the slides' own setting so this course setting applies everywhere"
        ))
        .clicked()
        {
            chosen = Some(field);
        }
    });
    chosen
}

/// The "Next unlocks" combo and variable picker. `current` is the rule shown
/// (`None` means "Course default", offered only when `allow_default`). Returns
/// the new choice when the author changes it.
pub fn next_rule_editor(
    ui: &mut egui::Ui,
    id_salt: &str,
    current: Option<&NextRequirement>,
    allow_default: bool,
    wide: bool,
    variables: &[String],
) -> Option<Option<NextRequirement>> {
    // A full-width combo inside an auto-sized window would feed back into its own width.
    let width = if wide {
        ui.available_width().max(90.0)
    } else {
        120.0
    };
    let label = match current {
        None => "Course default",
        Some(NextRequirement::Nothing) => "Always",
        Some(NextRequirement::TimelineEnds) => "When the timeline ends",
        Some(NextRequirement::Variable { .. }) => "When a variable is true",
    };
    let first_variable = variables.first().cloned().unwrap_or_default();
    let mut chosen: Option<Option<NextRequirement>> = None;
    crate::widgets::styled_combo(ui, id_salt, width)
        .selected_text(label)
        .show_ui(ui, |ui| {
            if allow_default
                && ui
                    .selectable_label(current.is_none(), "Course default")
                    .clicked()
            {
                chosen = Some(None);
            }
            if ui
                .selectable_label(current == Some(&NextRequirement::Nothing), "Always")
                .clicked()
            {
                chosen = Some(Some(NextRequirement::Nothing));
            }
            if ui
                .selectable_label(
                    current == Some(&NextRequirement::TimelineEnds),
                    "When the timeline ends",
                )
                .clicked()
            {
                chosen = Some(Some(NextRequirement::TimelineEnds));
            }
            let is_variable = matches!(current, Some(NextRequirement::Variable { .. }));
            if !first_variable.is_empty()
                && ui
                    .selectable_label(is_variable, "When a variable is true")
                    .clicked()
                && !is_variable
            {
                chosen = Some(Some(NextRequirement::Variable {
                    name: first_variable.clone(),
                }));
            }
        });
    if let Some(NextRequirement::Variable { name }) = current {
        let mut picked = name.clone();
        crate::widgets::styled_combo(ui, format!("{id_salt}_variable"), width)
            .selected_text(name.as_str())
            .show_ui(ui, |ui| {
                for var in variables {
                    ui.selectable_value(&mut picked, var.clone(), var.as_str());
                }
            });
        if picked != *name {
            chosen = Some(Some(NextRequirement::Variable { name: picked }));
        }
    }
    chosen
}

/// What the author did with a course picture row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageChoice {
    /// Use this project picture.
    Set(String),
    /// Use no picture.
    Clear,
    /// Choose a picture file to add to the project.
    Add,
}

/// A picture row: a combo of the project's image files, an Add button that
/// picks a new file, and a Clear button. Returns what the author chose.
pub(crate) fn image_picker(
    ui: &mut egui::Ui,
    form: &Form,
    label: &str,
    id: &str,
    current: Option<&str>,
    media: &[(String, std::sync::Arc<[u8]>)],
) -> Option<ImageChoice> {
    let mut chosen = None;
    form.row(ui, label, |ui, _| {
        crate::widgets::styled_combo(ui, id, 160.0)
            .selected_text(current.unwrap_or(crate::tl!("None")))
            .show_ui(ui, |ui| {
                for (src, _) in media {
                    if coursecraft_course::is_image_src(src)
                        && ui
                            .selectable_label(current == Some(src.as_str()), src.as_str())
                            .clicked()
                    {
                        chosen = Some(ImageChoice::Set(src.clone()));
                    }
                }
            });
        if ui
            .button(crate::tl!("Add…"))
            .on_hover_text(crate::tl!(
                "Choose a picture file and add it to the project"
            ))
            .clicked()
        {
            chosen = Some(ImageChoice::Add);
        }
        if ui
            .add_enabled(current.is_some(), egui::Button::new(crate::tl!("Clear")))
            .on_disabled_hover_text(crate::tl!("No picture is selected"))
            .clicked()
        {
            chosen = Some(ImageChoice::Clear);
        }
    });
    chosen
}

/// A small secondary note lined up with the form's fields.
fn hint(ui: &mut egui::Ui, form: &Form, text: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(form.label_width() + Form::LABEL_GAP);
        ui.label(
            egui::RichText::new(text)
                .color(coursecraft_render::palette(ui.ctx()).text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
    });
}

/// The player layouts the Player layout tab offers, in order.
const LAYOUTS: [PlayerLayout; 2] = [PlayerLayout::Classic, PlayerLayout::Sidebar];

fn layout_title(layout: PlayerLayout) -> &'static str {
    match layout {
        PlayerLayout::Classic => "Classic",
        PlayerLayout::Sidebar => "Fixed side menu",
    }
}

fn layout_description(layout: PlayerLayout) -> &'static str {
    match layout {
        PlayerLayout::Classic => {
            "The slide fills the player. The menu opens over it from the bar's menu button."
        }
        PlayerLayout::Sidebar => {
            "The menu stays open at the left and the slide sits beside it. The bar has no menu button. Phones and small windows use the classic layout."
        }
    }
}

/// Size of one layout card's drawing.
const LAYOUT_PREVIEW: egui::Vec2 = egui::vec2(240.0, 150.0);

/// Two layout cards side by side, each a stylised drawing of the player with a
/// title and a line of description. Returns the layout the author clicked.
pub(crate) fn layout_picker(ui: &mut egui::Ui, current: PlayerLayout) -> Option<PlayerLayout> {
    let mut chosen = None;
    let p = coursecraft_render::palette(ui.ctx());
    ui.columns(LAYOUTS.len(), |columns| {
        for (column, layout) in columns.iter_mut().zip(LAYOUTS) {
            let selected = layout == current;
            let width = column.available_width();
            let card = column.vertical(|ui| {
                let size = egui::vec2(width, LAYOUT_PREVIEW.y * width / LAYOUT_PREVIEW.x);
                let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
                paint_layout_preview(ui, rect, layout, selected, response.hovered());
                ui.add_space(coursecraft_render::SPACE_SM);
                // Plain labels, so a press on the text reaches the card.
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(crate::tl!(layout_title(layout))).strong(),
                    )
                    .selectable(false),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(crate::tl!(layout_description(layout)))
                            .color(p.text_secondary)
                            .size(coursecraft_render::SIZE_SMALL),
                    )
                    .selectable(false),
                );
            });
            let whole = card
                .response
                .interact(egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            whole.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::RadioButton,
                    true,
                    selected,
                    crate::tl!(layout_title(layout)),
                )
            });
            if whole.clicked() && !selected {
                chosen = Some(layout);
            }
        }
    });
    chosen
}

/// A flat drawing of the player in `layout`: frame, slide, control strip and,
/// for the sidebar layout, the menu column with its rows.
fn paint_layout_preview(
    ui: &egui::Ui,
    rect: egui::Rect,
    layout: PlayerLayout,
    selected: bool,
    hovered: bool,
) {
    use egui::{Color32, CornerRadius, Stroke, StrokeKind, pos2, vec2};
    let p = coursecraft_render::palette(ui.ctx());
    let painter = ui.painter_at(rect);
    let frame = Color32::from_rgb(0x2A, 0x2A, 0x2E);
    let slide = Color32::from_rgb(0xE9, 0xEB, 0xEF);
    let ink = Color32::from_rgb(0x8E, 0x8E, 0x96);
    let menu = Color32::from_rgb(0x3A, 0x3A, 0x40);
    painter.rect_filled(rect, CornerRadius::same(8), frame);
    let inner = rect.shrink(rect.width() * 0.04);
    let strip_h = inner.height() * 0.12;
    let (menu_rect, stage) = match layout {
        PlayerLayout::Classic => (None, inner),
        PlayerLayout::Sidebar => {
            let w = inner.width() * 0.28;
            (
                Some(egui::Rect::from_min_size(
                    inner.min,
                    vec2(w, inner.height()),
                )),
                egui::Rect::from_min_max(pos2(inner.left() + w + 4.0, inner.top()), inner.max),
            )
        }
    };
    let strip = egui::Rect::from_min_max(pos2(stage.left(), stage.bottom() - strip_h), stage.max);
    let slide_area = egui::Rect::from_min_max(stage.min, pos2(stage.right(), strip.top() - 4.0));
    painter.rect_filled(slide_area, CornerRadius::same(3), slide);
    // A title bar and two text lines on the slide.
    let line = |y: f32, w: f32, color: Color32, h: f32| {
        let bar = egui::Rect::from_min_size(
            pos2(slide_area.left() + slide_area.width() * 0.08, y),
            vec2(slide_area.width() * w, h),
        )
        .intersect(slide_area);
        painter.rect_filled(bar, CornerRadius::same(2), color);
    };
    let t = slide_area.top();
    let h = slide_area.height();
    line(t + h * 0.18, 0.5, ink, h * 0.1);
    line(
        t + h * 0.42,
        0.7,
        Color32::from_rgb(0xC4, 0xC7, 0xCE),
        h * 0.06,
    );
    line(
        t + h * 0.56,
        0.6,
        Color32::from_rgb(0xC4, 0xC7, 0xCE),
        h * 0.06,
    );
    // The strip with a play button, a seek line and, in the classic layout,
    // a menu button.
    painter.rect_filled(strip, CornerRadius::same(3), menu);
    let dot = strip.height() * 0.28;
    painter.circle_filled(
        pos2(strip.left() + strip.height() * 0.5, strip.center().y),
        dot,
        ink,
    );
    let seek_left = strip.left() + strip.height();
    let seek_right = strip.right() - strip.height() * if menu_rect.is_none() { 1.6 } else { 0.6 };
    if seek_right > seek_left {
        painter.line_segment(
            [
                pos2(seek_left, strip.center().y),
                pos2(seek_right, strip.center().y),
            ],
            Stroke::new(2.0, ink),
        );
    }
    if menu_rect.is_none() {
        let x = strip.right() - strip.height() * 0.8;
        for k in -1..=1 {
            let y = strip.center().y + k as f32 * dot * 0.8;
            painter.line_segment([pos2(x - dot, y), pos2(x + dot, y)], Stroke::new(1.5, ink));
        }
    }
    if let Some(menu_rect) = menu_rect {
        painter.rect_filled(menu_rect, CornerRadius::same(3), menu);
        let row_h = menu_rect.height() * 0.07;
        for i in 0..6 {
            let y = menu_rect.top() + menu_rect.height() * 0.1 + i as f32 * row_h * 1.7;
            if y + row_h > menu_rect.bottom() {
                break;
            }
            let color = if i == 1 { p.accent } else { ink };
            painter.rect_filled(
                egui::Rect::from_min_size(
                    pos2(menu_rect.left() + menu_rect.width() * 0.12, y),
                    vec2(
                        menu_rect.width() * if i == 0 { 0.6 } else { 0.72 },
                        row_h * 0.7,
                    ),
                ),
                CornerRadius::same(2),
                color,
            );
        }
    }
    let border = if selected {
        Stroke::new(2.5, p.accent)
    } else if hovered {
        Stroke::new(1.5, p.text_secondary)
    } else {
        Stroke::new(1.0, p.border)
    };
    painter.rect_stroke(rect, CornerRadius::same(8), border, StrokeKind::Inside);
}

pub(crate) fn nav_mode_label(mode: NavMode) -> &'static str {
    match mode {
        NavMode::Free => crate::tl!("Free"),
        NavMode::Restricted => crate::tl!("Restricted"),
        NavMode::Locked => crate::tl!("Locked"),
    }
}

pub(crate) fn seekbar_label(mode: SeekbarBehaviour) -> &'static str {
    match mode {
        SeekbarBehaviour::Free => crate::tl!("Free"),
        SeekbarBehaviour::Locked => crate::tl!("Locked"),
        SeekbarBehaviour::UntilTimelineEnds => crate::tl!("Locked until timeline ends"),
    }
}

pub(crate) fn seekbar_hint(mode: SeekbarBehaviour) -> &'static str {
    match mode {
        SeekbarBehaviour::Free => crate::tl!("Learners can drag the seekbar at any time."),
        SeekbarBehaviour::Locked => {
            crate::tl!("The seekbar shows progress, but learners can't move it.")
        }
        SeekbarBehaviour::UntilTimelineEnds => {
            crate::tl!(
                "Learners can move the seekbar once the slide's timeline has played to the end."
            )
        }
    }
}

/// The tabs of the Course settings dialog, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CourseSettingsTab {
    /// Title, id, language, slide size, course image, background audio, output quality.
    #[default]
    General,
    /// How the player arranges slide, strip and menu.
    Layout,
    /// The player's controls, logo, menu access, seekbar and Next rule.
    Player,
    /// Overrides for the player's own chrome text labels.
    Labels,
    /// Quiz grading and the passing score.
    Quiz,
    /// When the course reports completion to the LMS.
    Tracking,
    /// Links and files the learner can open from the player.
    Resources,
}

impl CourseSettingsTab {
    /// Every tab, in the order the dialog shows them.
    pub const ALL: [Self; 7] = [
        Self::General,
        Self::Layout,
        Self::Player,
        Self::Labels,
        Self::Quiz,
        Self::Tracking,
        Self::Resources,
    ];

    /// The tab's title.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::General => crate::tl!("General"),
            Self::Layout => crate::tl!("Player layout"),
            Self::Player => crate::tl!("Player settings"),
            Self::Labels => crate::tl!("Text labels"),
            Self::Quiz => crate::tl!("Quiz settings"),
            Self::Tracking => crate::tl!("Tracking"),
            Self::Resources => crate::tl!("Resources"),
        }
    }
}

/// Local buffers for editing Course Settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CourseSettingsState {
    pub last_synced_revision: crate::SyncRevision,
    /// The tab on show.
    pub tab: CourseSettingsTab,
    pub cover: Option<String>,
    pub layout: PlayerLayout,
    /// What publish writes for pictures, video and audio (Output quality).
    pub output: coursecraft_codecs::OutputQuality,
    /// The package size estimate shown under the preset.
    pub estimate: output::EstimateCache,
    pub title: String,
    pub id: String,
    pub language: String,
    pub show_bar: bool,
    pub show_nav: bool,
    pub show_menu: bool,
    pub show_seekbar: bool,
    pub show_speed: bool,
    pub show_fullscreen: bool,
    pub show_transcript: bool,
    pub show_title: bool,
    pub show_volume: bool,
    pub show_captions: bool,
    /// The course-wide "Swipe to navigate" switch: on only when both swipe
    /// directions are on (a slide may still part them).
    pub swipe_to_navigate: bool,
    /// The author's caption defaults (Player tab › Captions).
    pub caption_font: Option<String>,
    /// Caption size in per cent of the displayed slide height.
    pub caption_size_pct: f32,
    pub caption_text: String,
    pub caption_background: String,
    pub caption_opacity: f32,
    pub caption_position: coursecraft_course::CaptionPosition,
    pub logo: Option<String>,
    pub resources: crate::resources_ui::ResourceBuffers,
    pub open_resources: bool,
    pub navigation: NavMode,
    pub next_requires: NextRequirement,
    pub seekbar: SeekbarBehaviour,
    pub quiz_enabled: bool,
    pub passing_percent: u8,
    pub background_audio_src: Option<String>,
    pub background_volume: f32,
    pub background_loop: bool,
    pub background_volume_rect: Option<egui::Rect>,
    pub label_search: String,
    pub label_drafts: std::collections::BTreeMap<String, String>,
    /// Scroll the General tab to Output quality on the next frame.
    pub scroll_to_output: bool,
}

impl crate::Editor {
    /// Open Course Settings › General and scroll to Output quality.
    pub fn open_output_quality(&mut self) {
        self.ui.course_settings.open_resources = false;
        self.ui.course_settings.tab = CourseSettingsTab::General;
        self.ui.course_settings.scroll_to_output = true;
        self.ui.show_course_settings_window = true;
    }
}

impl CourseSettingsState {
    /// Resync state buffers from course data on revision change.
    pub fn sync(&mut self, course: &Course, revision: u64) {
        if self.last_synced_revision.is(revision) {
            return;
        }
        self.last_synced_revision.set(revision);
        self.title = course.title.clone();
        self.id = course.id.clone();
        self.language = course.language.clone().unwrap_or_default();
        self.show_bar = course.player.show_bar;
        self.show_nav = course.player.show_nav;
        self.show_menu = course.player.show_menu;
        self.show_seekbar = course.player.show_seekbar;
        self.show_speed = course.player.show_speed;
        self.show_fullscreen = course.player.show_fullscreen;
        self.show_transcript = course.player.show_transcript;
        self.show_title = course.player.show_title;
        self.show_volume = course.player.show_volume;
        self.show_captions = course.player.show_captions;
        self.swipe_to_navigate = course.player.swipe_prev && course.player.swipe_next;
        let caption = &course.player.caption_style;
        self.caption_font = caption.font.clone();
        self.caption_size_pct = f32::from(caption.size_permille) / 10.0;
        self.caption_text = caption.text_color.clone();
        self.caption_background = caption.background_color.clone();
        self.caption_opacity = f32::from(caption.background_opacity);
        self.caption_position = caption.position;
        self.logo = course.player.logo.clone();
        self.cover = course.player.cover.clone();
        self.layout = course.player.layout;
        self.output = course
            .editor
            .last_publish
            .as_ref()
            .map(coursecraft_course::PublishSettings::effective_output)
            .unwrap_or_default();
        self.resources.sync(course);
        self.navigation = course.player.navigation;
        self.next_requires = course.player.next_requires.clone();
        self.seekbar = course.player.seekbar;
        if let Some(ref q) = course.quiz {
            self.quiz_enabled = true;
            self.passing_percent = q.passing_percent;
        } else {
            self.quiz_enabled = false;
            self.passing_percent = 80;
        }
        if let Some(ref audio) = course.background_audio {
            self.background_audio_src = Some(audio.src.clone());
            self.background_volume = audio.volume * 100.0;
            self.background_loop = audio.looping;
        } else {
            self.background_audio_src = None;
            self.background_volume = 50.0;
            self.background_loop = true;
        }
        self.label_drafts = course.strings.clone();
    }
}

/// The `course.set_player` parameters for the Player tab's current buffers.
///
/// `swipe_to_navigate` is included only when the author changed that
/// checkbox (`update_swipe`): the buffer collapses the two course
/// directions into one switch, so sending it on an unrelated edit would
/// overwrite an asymmetric `swipe_prev`/`swipe_next` pair (one direction
/// off) with a single value for both.
pub(crate) fn course_player_params(
    state: &CourseSettingsState,
    update_swipe: bool,
) -> serde_json::Value {
    let mut params = serde_json::json!({
        "show_bar": state.show_bar,
        "show_nav": state.show_nav,
        "show_menu": state.show_menu,
        "show_seekbar": state.show_seekbar,
        "show_speed": state.show_speed,
        "show_fullscreen": state.show_fullscreen,
        "show_transcript": state.show_transcript,
        "show_title": state.show_title,
        "show_volume": state.show_volume,
        "show_captions": state.show_captions,
        "navigation": state.navigation,
        "next_requires": state.next_requires,
        "seekbar": state.seekbar,
    });
    if update_swipe {
        params["swipe_to_navigate"] = serde_json::json!(state.swipe_to_navigate);
    }
    params
}

/// The caption look the author can set for the whole course. Returns the
/// `caption_style` patch for `course.set_player` when one control changed, so
/// one edit is one undo step.
pub(crate) fn show_caption_style_rows(
    ui: &mut egui::Ui,
    form: &Form,
    editor: &mut crate::Editor,
) -> Option<serde_json::Value> {
    use crate::font_picker::{FontPickerAction, show_font_picker};
    use coursecraft_course::CaptionPosition;
    let mut patch: Option<serde_json::Value> = None;
    editor.ui.properties_lists.ensure(
        editor.session.revision,
        &editor.session.course,
        &editor.media,
    );
    form.row(ui, crate::tl!("Caption font"), |ui, _| {
        ui.horizontal(|ui| {
            let shown = editor
                .ui
                .course_settings
                .caption_font
                .clone()
                .unwrap_or_else(|| crate::tl!("Player font").to_owned());
            let state = &mut editor.ui;
            let picked = show_font_picker(
                ui,
                "course_caption_font",
                &shown,
                &state.properties_lists.font_families,
                &mut state.properties.recent_fonts,
                state.system_fonts.as_deref(),
                &mut state.properties.system_fonts_list_requested,
                &mut state.properties.system_font_search,
                &mut editor.pending_requests,
            );
            let name = match picked {
                Some(FontPickerAction::PickCourseOrRecent(name)) => Some(name),
                Some(FontPickerAction::PickSystem(name)) => {
                    editor
                        .pending_requests
                        .push(crate::EditorRequest::AddSystemFont {
                            family: name.clone(),
                            apply: None,
                        });
                    Some(name)
                }
                Some(FontPickerAction::AddFont) => {
                    editor
                        .pending_requests
                        .push(crate::EditorRequest::PickFonts);
                    None
                }
                None => None,
            };
            if let Some(name) = name {
                patch = Some(serde_json::json!({ "font": name }));
            }
            if editor.ui.course_settings.caption_font.is_some()
                && ui.button(crate::tl!("Use player font")).clicked()
            {
                patch = Some(serde_json::json!({ "font": null }));
            }
        });
    });
    form.row(ui, crate::tl!("Caption size"), |ui, _| {
        let mut pct = editor.ui.course_settings.caption_size_pct;
        let response = ui
            .add(
                DragValue::new(&mut pct)
                    .range(1.5..=15.0)
                    .speed(0.1)
                    .max_decimals(1)
                    .suffix(" %"),
            )
            .on_hover_text(crate::tl!(
                "Text height as a share of the slide height as it is shown, so captions grow on a big display."
            ));
        editor.ui.course_settings.caption_size_pct = pct;
        if (response.drag_stopped() || (response.changed() && !response.dragged()))
            && pct.is_finite()
        {
            patch = Some(serde_json::json!({ "size_permille": (pct * 10.0).round() as i64 }));
        }
    });
    let saved_colours = (
        editor
            .session
            .course
            .player
            .caption_style
            .text_color
            .clone(),
        editor
            .session
            .course
            .player
            .caption_style
            .background_color
            .clone(),
    );
    for (label, key, id_salt) in [
        (
            crate::tl!("Text colour"),
            "text_color",
            "course_caption_text",
        ),
        (
            crate::tl!("Box colour"),
            "background_color",
            "course_caption_background",
        ),
    ] {
        form.row(ui, label, |ui, _| {
            let (buffer, saved) = if key == "text_color" {
                (
                    &mut editor.ui.course_settings.caption_text,
                    &saved_colours.0,
                )
            } else {
                (
                    &mut editor.ui.course_settings.caption_background,
                    &saved_colours.1,
                )
            };
            let (response, _) = crate::properties::show_color_field(ui, "", buffer, id_salt);
            if crate::properties::is_committed(&response, ui) {
                if let Some(hex) = caption_hex(buffer) {
                    patch = Some(serde_json::json!({ key: hex }));
                } else {
                    // Not a colour: show the saved one again instead of keeping the typo.
                    buffer.clone_from(saved);
                }
            }
        });
    }
    form.row(ui, crate::tl!("Box opacity"), |ui, _| {
        let mut opacity = editor.ui.course_settings.caption_opacity;
        let response = ui.add(
            DragValue::new(&mut opacity)
                .range(0.0..=100.0)
                .speed(1.0)
                .max_decimals(0)
                .suffix(" %"),
        );
        editor.ui.course_settings.caption_opacity = opacity;
        if (response.drag_stopped() || (response.changed() && !response.dragged()))
            && opacity.is_finite()
        {
            patch = Some(serde_json::json!({ "background_opacity": opacity.round() as i64 }));
        }
    });
    form.row(ui, crate::tl!("Position"), |ui, _| {
        let mut position = editor.ui.course_settings.caption_position;
        let label = |p: CaptionPosition| match p {
            CaptionPosition::Bottom => crate::tl!("Bottom"),
            CaptionPosition::Top => crate::tl!("Top"),
        };
        crate::widgets::styled_combo(
            ui,
            "course_caption_position",
            crate::widgets::COMBO_MIN_WIDTH,
        )
        .selected_text(label(position))
        .show_ui(ui, |ui| {
            for choice in [CaptionPosition::Bottom, CaptionPosition::Top] {
                ui.selectable_value(&mut position, choice, label(choice));
            }
        });
        if position != editor.ui.course_settings.caption_position {
            editor.ui.course_settings.caption_position = position;
            patch = Some(serde_json::json!({
                "position": if position == CaptionPosition::Top { "top" } else { "bottom" }
            }));
        }
    });
    patch
}

/// Save one caption setting change (one undo step), if there was one.
pub(crate) fn run_caption_patch(editor: &mut crate::Editor, patch: Option<serde_json::Value>) {
    if let Some(patch) = patch {
        editor.run(
            "course.set_player",
            serde_json::json!({ "caption_style": patch }),
        );
    }
}

/// The colour the caption setting stores: `#RRGGBB`. A picked colour that
/// carries an alpha part keeps only its colour (opacity has its own setting);
/// anything else is not saved.
fn caption_hex(text: &str) -> Option<String> {
    let text = text.trim();
    let colour = match text.len() {
        7 => text,
        // `#RRGGBBAA`: the alpha part must be two hex digits too.
        9 if text.get(7..)?.bytes().all(|b| b.is_ascii_hexdigit()) => text.get(..7)?,
        _ => return None,
    };
    coursecraft_course::caption_style::parse_rgb(colour)?;
    Some(colour.to_owned())
}

/// Render the Course Settings modal window dialog.
pub fn show_course_settings_window(editor: &mut crate::Editor, ctx: &egui::Context) {
    if !editor.ui.show_course_settings_window {
        return;
    }

    editor
        .ui
        .course_settings
        .sync(&editor.session.course, editor.session.revision);

    let mut open = true;
    let mut close = false;
    let mut update_course = false;
    let mut update_player = false;
    let mut caption_patch: Option<serde_json::Value> = None;
    let mut update_swipe = false;
    let mut update_quiz = false;
    let mut add_finish = false;
    let mut pick_background_audio = false;
    let mut remove_background_audio = false;
    let mut update_background_volume = false;
    let mut update_background_loop = false;
    let mut resource_actions = crate::resources_ui::ResourceActions::default();
    let mut logo_choice: Option<ImageChoice> = None;
    let mut cover_choice: Option<ImageChoice> = None;
    let mut update_layout = false;
    let mut new_output: Option<coursecraft_codecs::OutputQuality> = None;
    let mut reset_all_strings = false;
    let mut pending_string_updates: Vec<(String, serde_json::Value)> = Vec::new();
    let mut export_player = false;
    let mut import_player = false;
    if editor.ui.course_settings.open_resources {
        editor.ui.course_settings.tab = CourseSettingsTab::Resources;
    }
    let mut clear_override: Option<PlayerOverrideField> = None;

    let needs_result = !editor.session.course.reports_result();
    let bool_names = bool_variable_names(&editor.session.course);

    let tab_width = 600.0;
    Dialog::new(crate::tl!("Course settings"))
        .open(&mut open)
        .resizable(true)
        .default_size(egui::vec2(tab_width, 560.0))
        .show_with_footer(ctx, |dialog| {
            let tabs = dialog.ui();
            tabs.horizontal_wrapped(|ui| {
                for tab in CourseSettingsTab::ALL {
                    ui.selectable_value(&mut editor.ui.course_settings.tab, tab, tab.label());
                }
            });
            tabs.add_space(coursecraft_render::SPACE_SM);
            if editor.ui.course_settings.tab == CourseSettingsTab::Labels {
                dialog.body_unscrolled(|ui| {
                    let (reset_all, updates) = show_labels_tab(
                        ui,
                        &editor.session.course,
                        &mut editor.ui.course_settings,
                        72.0,
                    );
                    if reset_all {
                        reset_all_strings = true;
                    }
                    pending_string_updates.extend(updates);
                });
            } else {
                dialog.body(|ui| {
                // One label column for the whole dialog, so every field starts at the same x.
                let form = Form::new(
                    ui,
                    &[
                        crate::tl!("Course title"),
                        crate::tl!("Course ID"),
                        crate::tl!("Language"),
                        crate::tl!("Slide size"),
                        crate::tl!("Course image"),
                        crate::tl!("Logo"),
                        crate::tl!("Menu access"),
                        crate::tl!("Seekbar"),
                        crate::tl!("Next unlocks"),
                        crate::tl!("Caption font"),
                        crate::tl!("Caption size"),
                        crate::tl!("Text colour"),
                        crate::tl!("Box colour"),
                        crate::tl!("Box opacity"),
                        crate::tl!("Position"),
                        crate::tl!("Passing score"),
                        crate::tl!("Volume"),
                        crate::tl!(crate::tl!("Preset")),
                        crate::tl!(crate::tl!("Pictures")),
                        crate::tl!(crate::tl!("Video")),
                        crate::tl!(crate::tl!("Audio")),
                    ],
                );
                match editor.ui.course_settings.tab {
                    CourseSettingsTab::General => {
                        form.row(ui, crate::tl!("Course title"), |ui, width| {
                            let tr = ui.add(
                                TextEdit::singleline(&mut editor.ui.course_settings.title)
                                    .desired_width(width),
                            );
                            let enter =
                                tr.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (tr.lost_focus() || enter)
                                && editor.ui.course_settings.title != editor.session.course.title
                            {
                                update_course = true;
                            }
                        });

                        form.row(ui, crate::tl!("Course ID"), |ui, width| {
                            let ir = ui.add(
                                TextEdit::singleline(&mut editor.ui.course_settings.id)
                                    .desired_width(width),
                            );
                            let enter =
                                ir.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (ir.lost_focus() || enter)
                                && editor.ui.course_settings.id != editor.session.course.id
                            {
                                update_course = true;
                            }
                        });

                        let mut language_valid = true;
                        form.row(ui, crate::tl!("Language"), |ui, width| {
                            let lr = ui.add(
                                TextEdit::singleline(&mut editor.ui.course_settings.language)
                                    .desired_width(width),
                            );
                            let enter =
                                lr.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let tag = editor.ui.course_settings.language.trim();
                            language_valid =
                                tag.is_empty() || coursecraft_course::is_language_tag_valid(tag);
                            if (lr.lost_focus() || enter)
                                && language_valid
                                && Some(tag) != editor.session.course.language.as_deref()
                            {
                                update_course = true;
                            }
                        });
                        // The note, or the error that replaces it, lines up with the fields.
                        ui.horizontal(|ui| {
                            ui.add_space(form.label_width() + Form::LABEL_GAP);
                            let p = coursecraft_render::palette(ui.ctx());
                            if language_valid {
                                ui.label(
                                    egui::RichText::new(
                                        crate::tl!("Used by screen readers. For example en, fr or pt-BR."),
                                    )
                                    .color(p.text_secondary)
                                    .size(coursecraft_render::SIZE_SMALL),
                                );
                            } else {
                                ui.colored_label(p.danger, "Use a tag such as en, fr or pt-BR.");
                            }
                        });

                        form.row(ui, crate::tl!("Slide size"), |ui, _width| {
                            let size = editor.session.course.slide_size;
                            let ratio =
                                crate::slide_size_dialog::format_aspect_ratio(size.w, size.h);
                            ui.horizontal(|ui| {
                                ui.label(format!("{} × {} px ({ratio})", size.w, size.h));
                                if ui.button(crate::tl!("Change…")).clicked() {
                                    editor.open_slide_size_dialog();
                                }
                            });
                        });

                        if let Some(choice) = image_picker(
                            ui,
                            &form,
                            crate::tl!("Course image"),
                            "course_player_cover",
                            editor.ui.course_settings.cover.as_deref(),
                            &editor.media,
                        ) {
                            cover_choice = Some(choice);
                        }
                        hint(
                            ui,
                            &form,
                            crate::tl!(
                                "Shown behind the Play button before the published course starts."
                            ),
                        );

                        ui.add_space(8.0);
                        ui.separator();
                        ui.heading(crate::tl!("Background audio"));
                        if let Some(src) = editor.ui.course_settings.background_audio_src.clone() {
                            ui.horizontal(|ui| {
                                ui.label(src);
                                if crate::quiet_button(
                                    ui,
                                    "Replace…",
                                    crate::QuietTone::Secondary,
                                    true,
                                )
                                .clicked()
                                {
                                    pick_background_audio = true;
                                }
                                if crate::quiet_button(ui, "Remove", crate::QuietTone::Danger, true)
                                    .clicked()
                                {
                                    remove_background_audio = true;
                                }
                            });
                            form.row(ui, crate::tl!("Volume"), |ui, rem_w| {
                                let response = ui.add_sized(
                                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                                    egui::Slider::new(
                                        &mut editor.ui.course_settings.background_volume,
                                        0.0..=100.0,
                                    )
                                    .suffix("%")
                                    .max_decimals(0),
                                );
                                editor.ui.course_settings.background_volume_rect =
                                    Some(response.rect);
                                let enter = response.has_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if response.drag_stopped() || response.lost_focus() || enter {
                                    let new_volume =
                                        (editor.ui.course_settings.background_volume / 100.0)
                                            .clamp(0.0, 1.0);
                                    if editor.session.course.background_audio.as_ref().is_some_and(
                                        |audio| (audio.volume - new_volume).abs() > 0.001,
                                    ) {
                                        update_background_volume = true;
                                    }
                                }
                            });
                            if ui
                                .checkbox(&mut editor.ui.course_settings.background_loop, crate::tl!("Loop"))
                                .changed()
                            {
                                update_background_loop = true;
                            }
                        } else {
                            if crate::quiet_primary_button(ui, "Choose…").clicked() {
                                pick_background_audio = true;
                            }
                            ui.label(
                                egui::RichText::new(crate::tl!("Plays under every slide."))
                                    .color(coursecraft_render::palette(ui.ctx()).text_secondary)
                                    .size(coursecraft_render::SIZE_SMALL),
                            );
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        new_output = output::output_quality_section(ui, &form, editor);
                    }
                    CourseSettingsTab::Layout => {
                        if let Some(layout) = layout_picker(ui, editor.ui.course_settings.layout) {
                            editor.ui.course_settings.layout = layout;
                            update_layout = true;
                        }
                        if editor.ui.course_settings.layout == PlayerLayout::Sidebar
                            && (!editor.ui.course_settings.show_bar
                                || !editor.ui.course_settings.show_menu)
                        {
                            ui.add_space(coursecraft_render::SPACE_SM);
                            ui.colored_label(
                                coursecraft_render::palette(ui.ctx()).warning,
                                crate::tl!(
                                    "The menu column needs the player bar and the slide menu: turn them on in Player settings."
                                ),
                            );
                        }
                    }
                    CourseSettingsTab::Player => {
                        if ui
                            .checkbox(&mut editor.ui.course_settings.show_bar, crate::tl!("Player bar"))
                            .changed()
                        {
                            update_player = true;
                        }
                        clear_override = clear_override.or(slide_override_note(
                            ui,
                            &editor.session.course,
                            PlayerOverrideField::ShowBar,
                            None,
                        ));
                        const BAR_OFF_TOOLTIP: &str = "Turn the player bar on to use this";
                        ui.add_enabled_ui(editor.ui.course_settings.show_bar, |ui| {
                            if ui
                                .checkbox(
                                    &mut editor.ui.course_settings.show_nav,
                                    "Show navigation (Previous / Next buttons)",
                                )
                                .on_disabled_hover_text(BAR_OFF_TOOLTIP)
                                .changed()
                            {
                                update_player = true;
                            }
                            clear_override = clear_override.or(slide_override_note(
                                ui,
                                &editor.session.course,
                                PlayerOverrideField::ShowNav,
                                None,
                            ));
                            if ui
                                .checkbox(
                                    &mut editor.ui.course_settings.swipe_to_navigate,
                                    crate::tl!("Swipe to navigate"),
                                )
                                .on_disabled_hover_text(BAR_OFF_TOOLTIP)
                                .on_hover_text(crate::tl!(
                                    "Learners can swipe left for Next and right for Previous. A swipe still needs the navigation buttons and the Next rule, and slides can turn one direction off."
                                ))
                                .changed()
                            {
                                update_player = true;
                                update_swipe = true;
                            }
                            clear_override = clear_override.or(slide_override_note(
                                ui,
                                &editor.session.course,
                                PlayerOverrideField::SwipePrev,
                                Some("Swipe Previous"),
                            ));
                            clear_override = clear_override.or(slide_override_note(
                                ui,
                                &editor.session.course,
                                PlayerOverrideField::SwipeNext,
                                Some("Swipe Next"),
                            ));
                            if ui
                                .checkbox(
                                    &mut editor.ui.course_settings.show_menu,
                                    "Show slide menu (outline)",
                                )
                                .on_disabled_hover_text(BAR_OFF_TOOLTIP)
                                .changed()
                            {
                                update_player = true;
                            }
                            clear_override = clear_override.or(slide_override_note(
                                ui,
                                &editor.session.course,
                                PlayerOverrideField::ShowMenu,
                                None,
                            ));
                            if ui
                                .checkbox(
                                    &mut editor.ui.course_settings.show_seekbar,
                                    "Show seekbar",
                                )
                                .on_disabled_hover_text(BAR_OFF_TOOLTIP)
                                .changed()
                            {
                                update_player = true;
                            }
                            clear_override = clear_override.or(slide_override_note(
                                ui,
                                &editor.session.course,
                                PlayerOverrideField::ShowSeekbar,
                                None,
                            ));
                            if ui
                                .checkbox(
                                    &mut editor.ui.course_settings.show_speed,
                                    "Show playback speed",
                                )
                                .on_disabled_hover_text(BAR_OFF_TOOLTIP)
                                .changed()
                            {
                                update_player = true;
                            }
                            if ui
                                .checkbox(
                                    &mut editor.ui.course_settings.show_fullscreen,
                                    "Show full screen",
                                )
                                .on_disabled_hover_text(BAR_OFF_TOOLTIP)
                                .changed()
                            {
                                update_player = true;
                            }
                            if ui
                                .checkbox(
                                    &mut editor.ui.course_settings.show_transcript,
                                    "Show notes as transcript",
                                )
                                .on_disabled_hover_text(BAR_OFF_TOOLTIP)
                                .changed()
                            {
                                update_player = true;
                            }
                            ui.horizontal(|ui| {
                                let cs = &mut editor.ui.course.course_settings;
                                for (flag, label) in [
                                    (&mut cs.show_title, "Title"),
                                    (&mut cs.show_volume, "Volume"),
                                    (&mut cs.show_captions, "Captions"),
                                ] {
                                    if ui
                                        .checkbox(flag, label)
                                        .on_disabled_hover_text(BAR_OFF_TOOLTIP)
                                        .changed()
                                    {
                                        update_player = true;
                                    }
                                }
                            });
                            if let Some(choice) = image_picker(
                                ui,
                                &form,
                                crate::tl!("Logo"),
                                "course_player_logo",
                                editor.ui.course_settings.logo.as_deref(),
                                &editor.media,
                            ) {
                                logo_choice = Some(choice);
                            }
                        });
                        form.row(ui, crate::tl!("Menu access"), |ui, _| {
                            let mut mode = editor.ui.course_settings.navigation;
                            crate::widgets::styled_combo(
                                ui,
                                "course_navigation_mode",
                                crate::widgets::COMBO_MIN_WIDTH,
                            )
                            .selected_text(nav_mode_label(mode))
                            .show_ui(ui, |ui| {
                                for choice in [NavMode::Free, NavMode::Restricted, NavMode::Locked]
                                {
                                    ui.selectable_value(&mut mode, choice, nav_mode_label(choice));
                                }
                            })
                            .response
                            .on_hover_text(crate::tl!(
                                "Which slides the learner can open from the slide menu. Next is set by \"Next unlocks\"."
                            ));
                            if mode != editor.ui.course_settings.navigation {
                                editor.ui.course_settings.navigation = mode;
                                update_player = true;
                            }
                        });
                        form.row(ui, crate::tl!("Seekbar"), |ui, _| {
                            let mut mode = editor.ui.course_settings.seekbar;
                            let seekbar_enabled = editor.ui.course_settings.show_bar
                                && editor.ui.course_settings.show_seekbar;
                            let disabled_tip = if !editor.ui.course_settings.show_bar {
                                BAR_OFF_TOOLTIP
                            } else {
                                "Turn \"Show seekbar\" on to use this"
                            };
                            ui.add_enabled_ui(seekbar_enabled, |ui| {
                                crate::widgets::styled_combo(
                                    ui,
                                    "course_seekbar_behaviour",
                                    crate::widgets::COMBO_MIN_WIDTH,
                                )
                                .selected_text(seekbar_label(mode))
                                .show_ui(ui, |ui| {
                                    for choice in [
                                        SeekbarBehaviour::Free,
                                        SeekbarBehaviour::Locked,
                                        SeekbarBehaviour::UntilTimelineEnds,
                                    ] {
                                        ui.selectable_value(
                                            &mut mode,
                                            choice,
                                            seekbar_label(choice),
                                        )
                                        .on_hover_text(seekbar_hint(choice));
                                    }
                                })
                                .response
                                .on_hover_text(seekbar_hint(mode))
                                .on_disabled_hover_text(disabled_tip);
                            });
                            if mode != editor.ui.course_settings.seekbar {
                                editor.ui.course_settings.seekbar = mode;
                                update_player = true;
                            }
                        });
                        form.row(ui, crate::tl!("Next unlocks"), |ui, _| {
                            let current = editor.ui.course_settings.next_requires.clone();
                            if let Some(Some(rule)) = next_rule_editor(
                                ui,
                                "course_next_requires",
                                Some(&current),
                                false,
                                false,
                                &bool_names,
                            ) {
                                editor.ui.course_settings.next_requires = rule;
                                update_player = true;
                            }
                        });
                        clear_override = clear_override.or(slide_override_note(
                            ui,
                            &editor.session.course,
                            PlayerOverrideField::NextRequires,
                            None,
                        ));
                        ui.add_space(8.0);
                        ui.separator();
                        ui.heading(crate::tl!("Captions"));
                        ui.label(crate::tl!(
                            "How captions look by default. Learners can still make them larger from the Aa button in the player."
                        ));
                        caption_patch = show_caption_style_rows(ui, &form, editor);
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button(crate::tl!("Save Player…")).clicked() {
                                export_player = true;
                            }
                            if ui.button(crate::tl!("Import Player…")).clicked() {
                                import_player = true;
                            }
                        });
                    }
                    CourseSettingsTab::Labels => {}
                    CourseSettingsTab::Quiz => {
                        if ui
                            .checkbox(
                                &mut editor.ui.course_settings.quiz_enabled,
                                "Enable quiz grading and passing percentage",
                            )
                            .changed()
                        {
                            update_quiz = true;
                        }

                        if editor.ui.course_settings.quiz_enabled {
                            form.row(ui, crate::tl!("Passing score"), |ui, _| {
                                let pr = ui.add(
                                    DragValue::new(&mut editor.ui.course_settings.passing_percent)
                                        .speed(1.0)
                                        .range(0..=100)
                                        .suffix("%"),
                                );
                                let enter =
                                    pr.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if (pr.drag_stopped() || pr.lost_focus() || enter)
                                    && Some(editor.ui.course_settings.passing_percent)
                                        != editor.session.course.quiz.map(|q| q.passing_percent)
                                {
                                    update_quiz = true;
                                }
                            });
                        }
                    }
                    CourseSettingsTab::Tracking => {
                        if needs_result {
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(
                                    coursecraft_render::palette(ui.ctx()).warning,
                                    crate::tl!(
                                        "This course never reports a result to the LMS: add a Finish button on the last slide"
                                    ),
                                );
                                if crate::quiet_primary_button(ui, "Add Finish button").clicked() {
                                    add_finish = true;
                                }
                            });
                            ui.add_space(8.0);
                        }
                        crate::tracking_ui::show_tracking_controls(
                            editor,
                            ui,
                            true,
                            "course_settings_tracking",
                        );
                    }
                    CourseSettingsTab::Resources => {
                        let open_resources =
                            std::mem::take(&mut editor.ui.course_settings.open_resources);
                        resource_actions =
                            editor.ui.course_settings.resources.show(ui, open_resources);
                    }
                }
                });
            }
            dialog.footer(|ui| {
                ui.add_space(coursecraft_render::SPACE_SM);
                ui.horizontal(|ui| {
                    if crate::primary_button(ui, "Close").clicked() {
                        close = true;
                    }
                });
            });
        });

    if update_course {
        let tag = editor.ui.course_settings.language.trim().to_owned();
        let language = if tag.is_empty() {
            serde_json::Value::Null
        } else if coursecraft_course::is_language_tag_valid(&tag) {
            serde_json::Value::String(tag)
        } else {
            // Leave an invalid draft alone; the field shows the error.
            editor
                .session
                .course
                .language
                .clone()
                .map_or(serde_json::Value::Null, serde_json::Value::String)
        };
        editor.run(
            "course.update",
            serde_json::json!({
                "title": editor.ui.course_settings.title.trim(),
                "id": editor.ui.course_settings.id.trim(),
                "language": language,
            }),
        );
    }
    if update_player {
        editor.run(
            "course.set_player",
            course_player_params(&editor.ui.course_settings, update_swipe),
        );
    }
    run_caption_patch(editor, caption_patch);
    if update_quiz {
        if editor.ui.course_settings.quiz_enabled {
            editor.run(
                "course.set_quiz",
                serde_json::json!({
                    "passing_percent": editor.ui.course_settings.passing_percent,
                }),
            );
        } else {
            editor.run(
                "course.set_quiz",
                serde_json::json!({
                    "passing_percent": serde_json::Value::Null,
                }),
            );
        }
    }

    if pick_background_audio {
        editor.request(crate::EditorRequest::PickBackgroundAudio);
    }
    if remove_background_audio {
        editor.run(
            "course.set_background_audio",
            serde_json::json!({ "src": null }),
        );
    }
    if update_background_volume {
        let volume = (editor.ui.course_settings.background_volume / 100.0).clamp(0.0, 1.0);
        editor.run(
            "course.set_background_audio",
            serde_json::json!({ "volume": volume }),
        );
    }
    if update_background_loop {
        editor.run(
            "course.set_background_audio",
            serde_json::json!({ "loop": editor.ui.course_settings.background_loop }),
        );
    }

    if let Some(field) = clear_override {
        editor.run(
            "course.clear_slide_player_overrides",
            serde_json::json!({ "field": field.key() }),
        );
    }
    for (target, choice) in [
        (crate::PlayerImage::Logo, logo_choice),
        (crate::PlayerImage::Cover, cover_choice),
    ] {
        let key = target.key();
        match choice {
            Some(ImageChoice::Set(src)) => {
                editor.run("course.set_player", serde_json::json!({ key: src }));
            }
            Some(ImageChoice::Clear) => {
                editor.run("course.set_player", serde_json::json!({ key: null }));
            }
            Some(ImageChoice::Add) => {
                editor.request(crate::EditorRequest::PickPlayerImage { target });
            }
            None => {}
        }
    }
    if update_layout {
        editor.run(
            "course.set_player",
            serde_json::json!({ "layout": editor.ui.course_settings.layout }),
        );
    }
    if let Some(q) = new_output {
        let current = editor.session.course.editor.last_publish.as_ref();
        let same = current.is_some_and(|p| p.output == Some(q));
        if !same && let Ok(value) = serde_json::to_value(q) {
            editor.run(
                "course.set_publish_settings",
                serde_json::json!({ "output": value }),
            );
        }
    }
    for (id, params) in resource_actions.runs {
        editor.run(id, params);
    }
    if let Some(resource) = resource_actions.pick_file {
        editor.request(crate::EditorRequest::PickResourceFile { resource });
    }

    if add_finish {
        editor.run("course.add_finish_button", serde_json::json!({}));
    }
    if export_player {
        export_player_preset(editor);
    }
    if import_player {
        editor.request(crate::EditorRequest::ImportPlayerSettings);
    }
    apply_string_updates(editor, reset_all_strings, pending_string_updates);

    if close || !open {
        editor.ui.show_course_settings_window = false;
    }
}

pub(crate) fn apply_string_updates(
    editor: &mut crate::Editor,
    reset_all: bool,
    updates: Vec<(String, serde_json::Value)>,
) {
    if reset_all {
        let mut map = serde_json::Map::new();
        for key in editor.session.course.strings.keys() {
            if coursecraft_course::chrome_string_default(key).is_some() {
                map.insert(key.clone(), serde_json::Value::Null);
            }
        }
        if !map.is_empty() {
            editor.run("course.set_strings", serde_json::json!({ "strings": map }));
        }
    } else if !updates.is_empty() {
        let mut map = serde_json::Map::new();
        for (key, value) in updates {
            map.insert(key, value);
        }
        editor.run("course.set_strings", serde_json::json!({ "strings": map }));
    }
}

fn missing_placeholders<'a>(default_english: &'a str, override_value: &str) -> Vec<&'a str> {
    if override_value.trim().is_empty() {
        return Vec::new();
    }
    let present = coursecraft_course::placeholders(override_value);
    coursecraft_course::placeholders(default_english)
        .into_iter()
        .filter(|token| !present.contains(token))
        .collect()
}

pub(crate) fn export_player_preset(editor: &mut crate::Editor) {
    let Some(preset) = editor.run("course.export_player", serde_json::json!({})) else {
        return;
    };
    match serde_json::to_string_pretty(&preset) {
        Ok(text) => {
            let slug = player_preset_slug(editor);
            editor.request(crate::EditorRequest::SaveText {
                text,
                file_name: format!("{slug}.ccplayer.json"),
            });
        }
        Err(e) => {
            editor.set_status(crate::i18n::translate_with(
                "Couldn't write player settings: {error}",
                &[("error", &e.to_string())],
            ));
        }
    }
}

fn player_preset_slug(editor: &crate::Editor) -> String {
    let title: String = editor
        .session
        .course
        .title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = title.trim_matches('-');
    if trimmed.is_empty() {
        "player".to_owned()
    } else {
        trimmed.to_owned()
    }
}

impl crate::Editor {
    /// Import a `.ccplayer.json` preset string into the current course in one
    /// undo step, passing the editor's available media keys so missing cover or
    /// logo files are skipped cleanly and reported in the returned summary.
    pub fn import_player_json(&mut self, json: &str) -> Result<String, String> {
        let available_media: Vec<String> = self.media.iter().map(|(k, _)| k.clone()).collect();
        let params = serde_json::json!({
            "json": json,
            "available_media": available_media,
        });
        let Some(result) = self.run("course.import_player", params) else {
            let msg = self
                .ui
                .last_error
                .as_ref()
                .map(|(m, _)| m.clone())
                .unwrap_or_else(|| crate::tl!("Couldn't import player settings").to_owned());
            return Err(msg);
        };
        let skipped: Vec<&str> = result["skipped"]
            .as_array()
            .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        let summary = if skipped.is_empty() {
            crate::tl!("Imported player settings (player, theme, labels)").to_owned()
        } else {
            craft_i18n::fmt(
                crate::tl!("Imported player settings; skipped: {items}"),
                &[("items", &skipped.join(", "))],
            )
        };
        self.set_status(summary.clone());
        Ok(summary)
    }
}

fn show_labels_live_sample(ui: &mut egui::Ui, course: &Course) {
    let p = coursecraft_render::palette(ui.ctx());
    let bar_bg = coursecraft_render::parse_color(&course.theme.player.bar).unwrap_or(p.raised);
    let bar_fg = coursecraft_render::parse_color(&course.theme.player.bar_text).unwrap_or(p.text);
    let accent = coursecraft_render::parse_color(&course.theme.accent).unwrap_or(p.accent);
    let play_fg = if (u32::from(accent.r()) * 299
        + u32::from(accent.g()) * 587
        + u32::from(accent.b()) * 114)
        > 150_000
    {
        egui::Color32::BLACK
    } else {
        egui::Color32::WHITE
    };

    egui::Frame::new()
        .fill(bar_bg)
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(course.chrome_string("tabMenu"))
                        .color(bar_fg)
                        .size(coursecraft_render::SIZE_SMALL),
                );
                ui.separator();
                ui.label(
                    egui::RichText::new(course.chrome_string("previousSlide"))
                        .color(bar_fg)
                        .size(coursecraft_render::SIZE_SMALL),
                );
                egui::Frame::new()
                    .fill(accent)
                    .corner_radius(3.0)
                    .inner_margin(egui::Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(course.chrome_string("play"))
                                .color(play_fg)
                                .size(coursecraft_render::SIZE_SMALL),
                        );
                    });
                ui.label(
                    egui::RichText::new(course.chrome_string("nextSlide"))
                        .color(bar_fg)
                        .size(coursecraft_render::SIZE_SMALL),
                );
            });
        });
}

pub(crate) fn show_labels_tab(
    ui: &mut egui::Ui,
    course: &Course,
    state: &mut CourseSettingsState,
    footer_reserve: f32,
) -> (bool, Vec<(String, serde_json::Value)>) {
    let mut reset_all = false;
    let mut updates: Vec<(String, serde_json::Value)> = Vec::new();
    let p = coursecraft_render::palette(ui.ctx());

    let search_w = (ui.available_width() - 110.0).clamp(120.0, 240.0);
    ui.horizontal(|ui| {
        ui.add(
            TextEdit::singleline(&mut state.label_search)
                .hint_text(crate::tl!("Search labels…"))
                .desired_width(search_w),
        );
        let has_known_override = course
            .strings
            .keys()
            .any(|k| coursecraft_course::chrome_string_default(k).is_some());
        if ui
            .add_enabled(
                has_known_override,
                egui::Button::new(crate::tl!("Reset All")),
            )
            .on_disabled_hover_text(crate::tl!("No custom text labels to reset"))
            .clicked()
        {
            reset_all = true;
        }
    });

    ui.add_space(coursecraft_render::SPACE_SM);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(crate::tl!("Live sample"))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
        show_labels_live_sample(ui, course);
    });
    ui.add_space(coursecraft_render::SPACE_SM);
    ui.separator();

    let query = state.label_search.trim().to_ascii_lowercase();
    let table_height = (ui.available_height() - footer_reserve).max(120.0);
    ui.spacing_mut().scroll.floating = false;
    egui::ScrollArea::vertical()
        .id_salt("course_settings_labels_scroll")
        .auto_shrink([false, false])
        .max_height(table_height)
        .show(ui, |ui| {
            #[cfg(test)]
            crate::scroll_audit::record_scroll(ui.ctx(), ui.layer_id(), ui.clip_rect(), true, true);
            let cols_w = (ui.available_width() - 92.0).max(200.0);
            let label_col_w = (cols_w * 0.45).clamp(110.0, 210.0);
            let input_col_w = (cols_w - label_col_w).clamp(110.0, 240.0);
            egui::Grid::new("course_settings_labels_grid")
                .num_columns(3)
                .spacing([8.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    ui.strong(crate::tl!("Label"));
                    ui.strong(crate::tl!("Course text"));
                    ui.strong("");
                    ui.end_row();

                    for &(key, english) in coursecraft_course::CHROME_STRINGS {
                        let current_override =
                            course.strings.get(key).map(String::as_str).unwrap_or("");
                        let draft_text = state
                            .label_drafts
                            .get(key)
                            .map(String::as_str)
                            .unwrap_or(current_override);
                        if !query.is_empty()
                            && !key.to_ascii_lowercase().contains(&query)
                            && !english.to_ascii_lowercase().contains(&query)
                            && !draft_text.to_ascii_lowercase().contains(&query)
                        {
                            continue;
                        }

                        ui.vertical(|ui| {
                            ui.set_min_width(label_col_w);
                            ui.set_max_width(label_col_w);
                            ui.label(english);
                            ui.label(
                                egui::RichText::new(key)
                                    .color(p.text_secondary)
                                    .size(coursecraft_render::SIZE_SMALL),
                            );
                        });

                        ui.vertical(|ui| {
                            ui.set_min_width(input_col_w);
                            ui.set_max_width(input_col_w);
                            let draft = state.label_drafts.entry(key.to_owned()).or_default();
                            let response = ui.add(
                                TextEdit::singleline(draft)
                                    .hint_text(english)
                                    .desired_width(input_col_w),
                            );
                            let enter = response.has_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (response.lost_focus() || enter)
                                && draft.as_str() != current_override
                            {
                                if draft.trim().is_empty() || draft == english {
                                    draft.clear();
                                    if course.strings.contains_key(key) {
                                        updates.push((key.to_owned(), serde_json::Value::Null));
                                    }
                                } else {
                                    updates.push((
                                        key.to_owned(),
                                        serde_json::Value::String(draft.clone()),
                                    ));
                                }
                            }
                            let missing = missing_placeholders(english, draft);
                            if !missing.is_empty() {
                                let tokens = missing
                                    .iter()
                                    .map(|t| format!("{{{t}}}"))
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                ui.colored_label(
                                    p.warning,
                                    craft_i18n::fmt(
                                        crate::tl!("⚠ Missing placeholder: {tokens}"),
                                        &[("tokens", tokens.as_str())],
                                    ),
                                );
                            }
                        });

                        let is_overridden = course.strings.contains_key(key);
                        if ui
                            .add_enabled(is_overridden, egui::Button::new(crate::tl!("Reset")))
                            .on_disabled_hover_text(crate::tl!("Already using the default text"))
                            .clicked()
                        {
                            state.label_drafts.remove(key);
                            updates.push((key.to_owned(), serde_json::Value::Null));
                        }
                        ui.end_row();
                    }
                });
        });

    (reset_all, updates)
}

#[cfg(test)]
mod tests {
    use super::CourseSettingsTab;
    use crate::test_harness::{TestHarness, capture_layers, check_nested_scrolls};
    use coursecraft_course::{CHROME_STRINGS, Course};

    #[test]
    fn caption_colours_keep_only_a_strict_hex_and_drop_a_picked_alpha() {
        use super::caption_hex;
        assert_eq!(caption_hex(" #FFCC00 ").as_deref(), Some("#FFCC00"));
        assert_eq!(caption_hex("#FFCC0080").as_deref(), Some("#FFCC00"));
        for bad in [
            "",
            "red",
            "#FFF",
            "#GGGGGG",
            "FFCC00",
            "#FFCC00FFFF",
            "#FFCC00ZZ",
        ] {
            assert_eq!(caption_hex(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_caption_controls_read_the_saved_style_and_write_one_undo_step() {
        use super::CourseSettingsState;
        let mut h = TestHarness::new_with_size(
            Course::from_json(
                r##"{
                  "schema_version": 1, "id": "cap-settings", "title": "Caps",
                  "player": { "caption_style": { "size_permille": 80, "position": "top", "text_color": "#FFFF00" } },
                  "scenes": [{ "id": "sc", "title": "Scene", "slides": [
                    { "id": "s1", "title": "Slide 1" }
                  ] }]
                }"##,
            )
            .expect("valid course"),
            (1280.0, 900.0),
        );
        let mut state = CourseSettingsState::default();
        state.sync(&h.editor.session.course, 1);
        assert!((state.caption_size_pct - 8.0).abs() < 0.001);
        assert_eq!(state.caption_text, "#FFFF00");
        assert_eq!(
            state.caption_position,
            coursecraft_course::CaptionPosition::Top
        );
        // The dialog commits through the one command.
        h.editor.run(
            "course.set_player",
            serde_json::json!({ "caption_style": { "size_permille": 60 } }),
        );
        let style = &h.editor.session.course.player.caption_style;
        assert_eq!(style.size_permille, 60);
        assert_eq!(style.text_color, "#FFFF00", "other settings are kept");
        h.editor.session.undo().expect("undo");
        assert_eq!(
            h.editor.session.course.player.caption_style.size_permille,
            80
        );
    }

    #[test]
    fn an_unrelated_player_edit_keeps_asymmetric_swipe_directions() {
        use super::{CourseSettingsState, course_player_params};

        // One direction off at course level: swipe back only.
        let course = Course::from_json(
            r#"{
              "schema_version": 1,
              "id": "swipe-settings",
              "title": "Swipe Settings",
              "player": { "swipe_prev": true, "swipe_next": false },
              "scenes": [{ "id": "sc", "title": "Scene", "slides": [
                { "id": "s1", "title": "Slide 1" }
              ] }]
            }"#,
        )
        .expect("valid course");
        let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
        let mut state = CourseSettingsState::default();
        state.sync(&h.editor.session.course, 1);
        assert!(!state.swipe_to_navigate, "the collapsed switch reads off");
        // The author toggles an unrelated Player setting (captions).
        state.show_captions = !state.show_captions;
        let params = course_player_params(&state, false);
        assert!(
            params.get("swipe_to_navigate").is_none(),
            "an unrelated edit must not send the collapsed swipe switch: {params}"
        );
        h.editor.run("course.set_player", params);
        assert!(
            h.editor.session.course.player.swipe_prev,
            "swipe_prev stays on"
        );
        assert!(
            !h.editor.session.course.player.swipe_next,
            "swipe_next stays off"
        );

        // Checking the swipe switch itself still sets both directions.
        let params = course_player_params(&state, true);
        assert_eq!(
            params.get("swipe_to_navigate"),
            Some(&serde_json::json!(false))
        );
    }

    #[test]
    fn m43_s2_text_labels_tab_lists_all_keys_and_resets() {
        let mut course =
            Course::from_json(include_str!("../../../examples/hello-course/course.json"))
                .expect("hello course");
        course
            .strings
            .insert("nextSlide".to_owned(), "Continue".to_owned());
        let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
        h.editor.ui.show_course_settings_window = true;
        h.editor.ui.course_settings.tab = CourseSettingsTab::Labels;
        h.idle_frame();
        h.idle_frame();

        let layers = capture_layers(&h.ctx);
        let scrolls = crate::scroll_audit::last_recorded_scrolls(&h.ctx);
        assert!(
            !scrolls.is_empty(),
            "Labels tab should record its table ScrollArea"
        );
        let nested = check_nested_scrolls(&layers, &scrolls);
        assert!(
            nested.is_empty(),
            "Labels tab must have zero nested scroll areas: {nested:?}"
        );

        assert!(h.find_text("Text labels").is_some());
        assert!(h.find_text("Live sample").is_some());
        assert!(h.find_text("Reset All").is_some());
        // First key in CHROME_STRINGS is visible at the top of the table.
        assert!(h.find_text(CHROME_STRINGS[0].0).is_some());

        // Filter to a specific key near the bottom of CHROME_STRINGS.
        h.editor.ui.course_settings.label_search = "scrollPanel".to_owned();
        h.idle_frame();
        assert!(h.find_text("scrollPanel").is_some());
        assert!(h.find_text("playTooltip").is_none());

        // Clear filter and click Reset All.
        h.editor.ui.course_settings.label_search.clear();
        h.idle_frame();
        let reset_all = h.find_text("Reset All").expect("Reset All button");
        h.click_at(reset_all);
        h.idle_frame();
        assert!(h.editor.session.course.strings.is_empty());
    }

    #[test]
    fn m43_s2_reset_all_ignores_unknown_keys() {
        let mut course =
            Course::from_json(include_str!("../../../examples/hello-course/course.json"))
                .expect("hello course");
        course
            .strings
            .insert("nextSlide".to_owned(), "Continue".to_owned());
        course
            .strings
            .insert("legacyKey".to_owned(), "Old".to_owned());
        let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
        h.editor.ui.show_course_settings_window = true;
        h.editor.ui.course_settings.tab = CourseSettingsTab::Labels;
        h.idle_frame();
        h.idle_frame();

        let reset_all = h.find_text("Reset All").expect("Reset All button");
        h.click_at(reset_all);
        h.idle_frame();

        assert!(!h.editor.session.course.strings.contains_key("nextSlide"));
        assert_eq!(
            h.editor
                .session
                .course
                .strings
                .get("legacyKey")
                .map(String::as_str),
            Some("Old")
        );
        let non_empty_drafts: std::collections::BTreeMap<String, String> = h
            .editor
            .ui
            .course_settings
            .label_drafts
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        assert_eq!(non_empty_drafts, h.editor.session.course.strings);

        // With only an unknown key left, Reset All is disabled and clicking it is a no-op.
        let rev_after = h.editor.session.revision;
        let reset_all = h.find_text("Reset All").expect("Reset All button");
        h.click_at(reset_all);
        h.idle_frame();
        assert_eq!(h.editor.session.revision, rev_after);
        assert_eq!(
            h.editor
                .session
                .course
                .strings
                .get("legacyKey")
                .map(String::as_str),
            Some("Old")
        );
    }

    #[test]
    fn m43_s2_committing_default_or_whitespace_clears_draft_without_noop_commit() {
        let course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
            .expect("hello course");
        let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
        h.editor.ui.show_course_settings_window = true;
        h.editor.ui.course_settings.tab = CourseSettingsTab::Labels;
        h.editor.ui.course_settings.label_search = "nextSlide".to_owned();
        h.idle_frame();
        h.idle_frame();

        let rev_before = h.editor.session.revision;
        let row_key = h.find_text_last("nextSlide").expect("nextSlide row key");
        let input_pos = h
            .last_widgets
            .iter()
            .find(|w| {
                w.role == egui::accesskit::Role::TextInput
                    && w.bounds.center().x > row_key.x
                    && (w.bounds.center().y - row_key.y).abs() < 24.0
            })
            .expect("nextSlide TextInput")
            .bounds
            .center();
        h.type_field_then_enter(input_pos, "Next slide");
        h.idle_frame();

        assert!(
            h.editor
                .ui
                .course_settings
                .label_drafts
                .get("nextSlide")
                .is_none_or(String::is_empty),
            "entering the English default should clear the draft, got {:?}",
            h.editor.ui.course_settings.label_drafts.get("nextSlide")
        );
        assert!(h.editor.session.course.strings.is_empty());
        assert_eq!(h.editor.session.revision, rev_before);

        // Same for whitespace-only input.
        h.type_field_then_enter(input_pos, "   ");
        h.idle_frame();

        assert!(
            h.editor
                .ui
                .course_settings
                .label_drafts
                .get("nextSlide")
                .is_none_or(String::is_empty),
            "entering whitespace should clear the draft, got {:?}",
            h.editor.ui.course_settings.label_drafts.get("nextSlide")
        );
        assert!(h.editor.session.course.strings.is_empty());
        assert_eq!(h.editor.session.revision, rev_before);

        // Verify input_pos genuinely edits the TextEdit: entering a custom override commits
        // it, and entering the English default afterwards removes it and clears the draft.
        h.type_field_then_enter(input_pos, "Continue");
        h.idle_frame();
        assert_eq!(
            h.editor
                .session
                .course
                .strings
                .get("nextSlide")
                .map(String::as_str),
            Some("Continue")
        );
        assert_eq!(h.editor.session.revision, rev_before + 1);

        h.set_field(input_pos, "Next slide");
        h.idle_frame();
        assert!(h.editor.session.course.strings.is_empty());
        assert!(
            h.editor
                .ui
                .course_settings
                .label_drafts
                .get("nextSlide")
                .is_none_or(String::is_empty)
        );
        assert_eq!(h.editor.session.revision, rev_before + 2);
    }

    #[test]
    fn m43_s3_editor_import_player_json_round_trip_and_skipped_summary() {
        use coursecraft_course::{Color, PlayerLayout, PlayerPreset};

        let mut source_course =
            Course::from_json(include_str!("../../../examples/hello-course/course.json"))
                .expect("hello course");
        source_course.player.layout = PlayerLayout::Classic;
        source_course.player.show_menu = true;
        source_course.player.cover = Some("media/missing-cover.png".to_owned());
        source_course.player.logo = Some("media/missing-logo.png".to_owned());
        source_course.theme.player.bar = Color("#112233".to_owned());
        source_course.theme.player.bar_text = Color("#ffffff".to_owned());
        source_course
            .strings
            .insert("nextSlide".to_owned(), "Continue".to_owned());

        let preset = PlayerPreset::from_course(&source_course);
        let preset_json = serde_json::to_string_pretty(&preset).expect("serialize preset");

        let target_course =
            Course::from_json(include_str!("../../../examples/hello-course/course.json"))
                .expect("hello course");
        let orig_layout = target_course.player.layout;
        let mut editor = crate::Editor::new(target_course);
        let rev_before = editor.session.revision;

        // Valid preset with missing media: applies player/theme/labels, skips cover & logo.
        let summary = editor
            .import_player_json(&preset_json)
            .expect("valid preset should import");
        assert!(
            summary.contains("missing-cover.png") && summary.contains("missing-logo.png"),
            "summary should name skipped cover and logo, got: {summary}"
        );
        assert_eq!(
            editor
                .ui
                .status_message
                .as_ref()
                .map(|(msg, _)| msg.as_str()),
            Some(summary.as_str())
        );
        assert_eq!(editor.session.course.player.layout, PlayerLayout::Classic);
        assert!(editor.session.course.player.show_menu);
        assert_eq!(editor.session.course.player.cover, None);
        assert_eq!(editor.session.course.player.logo, None);
        assert_eq!(editor.session.course.theme.player.bar.0, "#112233");
        assert_eq!(
            editor
                .session
                .course
                .strings
                .get("nextSlide")
                .map(String::as_str),
            Some("Continue")
        );
        assert_eq!(editor.session.revision, rev_before + 1);

        // Invalid preset returns Err and leaves the course untouched.
        let snapshot_before_err = editor.session.course.clone();
        let rev_before_err = editor.session.revision;
        let err = editor
            .import_player_json(r#"{"version": 999, "player": {}, "theme": {}}"#)
            .expect_err("unsupported version must fail");
        assert!(!err.is_empty());
        assert_eq!(editor.session.revision, rev_before_err);
        assert_eq!(editor.session.course.player, snapshot_before_err.player);
        assert_eq!(editor.session.course.theme, snapshot_before_err.theme);
        assert_eq!(editor.session.course.strings, snapshot_before_err.strings);

        // Single undo reverts the import.
        editor.session.undo().expect("undo player preset import");
        assert_eq!(editor.session.course.player.layout, orig_layout);
        assert!(editor.session.course.strings.is_empty());
    }
}
