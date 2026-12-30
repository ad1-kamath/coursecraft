//! File › Course Info: a window with the course's own data (title, ID, language,
//! slide size, cover, background audio, output quality) and its quiz grading and
//! tracking. The quiz and tracking rows are the Publish window's own
//! ([`show_tracking`]). How the player looks is set in the Player window
//! (`player_window.rs`), which shares the field buffers and a few rows from here.

#[path = "course_settings_output.rs"]
pub mod output;

use crate::dialog::{Actions, Category, Dialog, Form, section};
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
    let names = crate::i18n::join_list_str(&names);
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
        None => crate::tl!("Course default"),
        Some(NextRequirement::Nothing) => crate::tl!("Always"),
        Some(NextRequirement::TimelineEnds) => crate::tl!("When the timeline ends"),
        Some(NextRequirement::Variable { .. }) => crate::tl!("When a variable is true"),
        Some(NextRequirement::VideosWatched) => crate::tl!("When videos are watched"),
    };
    let first_variable = variables.first().cloned().unwrap_or_default();
    let mut chosen: Option<Option<NextRequirement>> = None;
    crate::widgets::styled_combo(ui, id_salt, width)
        .selected_text(label)
        .show_ui(ui, |ui| {
            if allow_default
                && ui
                    .selectable_label(current.is_none(), crate::tl!("Course default"))
                    .clicked()
            {
                chosen = Some(None);
            }
            if ui
                .selectable_label(
                    current == Some(&NextRequirement::Nothing),
                    crate::tl!("Always"),
                )
                .clicked()
            {
                chosen = Some(Some(NextRequirement::Nothing));
            }
            if ui
                .selectable_label(
                    current == Some(&NextRequirement::TimelineEnds),
                    crate::tl!("When the timeline ends"),
                )
                .clicked()
            {
                chosen = Some(Some(NextRequirement::TimelineEnds));
            }
            if ui
                .selectable_label(
                    current == Some(&NextRequirement::VideosWatched),
                    crate::tl!("When videos are watched"),
                )
                .on_hover_text(crate::tl!(
                    "Each video on the slide must play its whole length. Skipping ahead does not count."
                ))
                .clicked()
            {
                chosen = Some(Some(NextRequirement::VideosWatched));
            }
            let is_variable = matches!(current, Some(NextRequirement::Variable { .. }));
            if !first_variable.is_empty()
                && ui
                    .selectable_label(is_variable, crate::tl!("When a variable is true"))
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
    form.row(ui, label, |ui, rem_w| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let combo_w = rem_w.clamp(crate::widgets::COMBO_MIN_WIDTH, 160.0);
            crate::widgets::styled_combo(ui, id, combo_w)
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
    });
    chosen
}

/// The player layouts the Player layout tab offers, in order.
/// `None` is a player without its bar.
const LAYOUTS: [Option<PlayerLayout>; 5] = [
    Some(PlayerLayout::Classic),
    Some(PlayerLayout::Sidebar),
    Some(PlayerLayout::SidebarRight),
    Some(PlayerLayout::TopBar),
    None,
];
/// Layout cards in one row.
const LAYOUT_COLUMNS: usize = 2;

fn layout_title(layout: Option<PlayerLayout>) -> &'static str {
    match layout {
        Some(PlayerLayout::Classic) => "Classic",
        Some(PlayerLayout::Sidebar) => "Fixed side menu",
        Some(PlayerLayout::SidebarRight) => "Side menu at the right",
        Some(PlayerLayout::TopBar) => "Top bar with tabs",
        None => "No player bar",
    }
}

fn layout_description(layout: Option<PlayerLayout>) -> &'static str {
    match layout {
        Some(PlayerLayout::Classic) => {
            "The slide fills the player. The menu opens over it from the bar's menu button."
        }
        Some(PlayerLayout::Sidebar) => {
            "The menu stays open at the left and the slide sits beside it. The bar has no menu button. Phones and small windows use the classic layout."
        }
        Some(PlayerLayout::SidebarRight) => {
            "The menu stays open at the right of the slide, or at the left in a right-to-left course."
        }
        Some(PlayerLayout::TopBar) => {
            "The bar runs over the slide, with a tab for the menu and for each list. Phones show a menu button."
        }
        None => {
            "The slide has the whole window. Each slide needs its own way on: a button, a trigger or going on by itself."
        }
    }
}

/// Size of one layout card's drawing.
const LAYOUT_PREVIEW: egui::Vec2 = egui::vec2(240.0, 150.0);

/// Layout cards, each a stylised drawing of the player with a title and a line of
/// description. Returns the layout the author clicked; the inner `None` is a player
/// without its bar.
pub(crate) fn layout_picker(
    ui: &mut egui::Ui,
    current: Option<PlayerLayout>,
) -> Option<Option<PlayerLayout>> {
    let mut chosen = None;
    for row in LAYOUTS.chunks(LAYOUT_COLUMNS) {
        chosen = chosen.or(layout_row(ui, row, current));
        ui.add_space(coursecraft_render::SPACE_SM);
    }
    chosen
}

fn layout_row(
    ui: &mut egui::Ui,
    row: &[Option<PlayerLayout>],
    current: Option<PlayerLayout>,
) -> Option<Option<PlayerLayout>> {
    let mut chosen = None;
    let p = coursecraft_render::palette(ui.ctx());
    ui.columns(LAYOUT_COLUMNS, |columns| {
        for (column, layout) in columns.iter_mut().zip(row.iter().copied()) {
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

/// A flat drawing of the player in `layout`: frame, slide, control strip where there is
/// one and, for a side menu, the menu column with its rows.
fn paint_layout_preview(
    ui: &egui::Ui,
    rect: egui::Rect,
    layout: Option<PlayerLayout>,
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
    let menu_w = inner.width() * 0.28;
    let (menu_rect, stage) = match layout {
        None | Some(PlayerLayout::Classic | PlayerLayout::TopBar) => (None, inner),
        Some(PlayerLayout::SidebarRight) => (
            Some(egui::Rect::from_min_max(
                pos2(inner.right() - menu_w, inner.top()),
                inner.max,
            )),
            egui::Rect::from_min_max(
                inner.min,
                pos2(inner.right() - menu_w - 4.0, inner.bottom()),
            ),
        ),
        Some(PlayerLayout::Sidebar) => {
            let w = menu_w;
            (
                Some(egui::Rect::from_min_size(
                    inner.min,
                    vec2(w, inner.height()),
                )),
                egui::Rect::from_min_max(pos2(inner.left() + w + 4.0, inner.top()), inner.max),
            )
        }
    };
    let (strip, slide_area) = match layout {
        None => (egui::Rect::NOTHING, stage),
        Some(PlayerLayout::TopBar) => {
            let strip = egui::Rect::from_min_size(stage.min, vec2(stage.width(), strip_h));
            let under = pos2(stage.left(), strip.bottom() + 4.0);
            (strip, egui::Rect::from_min_max(under, stage.max))
        }
        Some(_) => {
            let top = stage.bottom() - strip_h;
            (
                egui::Rect::from_min_max(pos2(stage.left(), top), stage.max),
                egui::Rect::from_min_max(stage.min, pos2(stage.right(), top - 4.0)),
            )
        }
    };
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
    if layout.is_some() {
        paint_strip_preview(&painter, strip, menu_rect.is_none(), menu, ink);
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

/// The strip with a play button, a seek line and, where the menu has no column of its
/// own, a menu button.
fn paint_strip_preview(
    painter: &egui::Painter,
    strip: egui::Rect,
    menu_button: bool,
    menu: egui::Color32,
    ink: egui::Color32,
) {
    use egui::{CornerRadius, Stroke, pos2};
    painter.rect_filled(strip, CornerRadius::same(3), menu);
    let dot = strip.height() * 0.28;
    painter.circle_filled(
        pos2(strip.left() + strip.height() * 0.5, strip.center().y),
        dot,
        ink,
    );
    let seek_left = strip.left() + strip.height();
    let seek_right = strip.right() - strip.height() * if menu_button { 1.6 } else { 0.6 };
    if seek_right > seek_left {
        painter.line_segment(
            [
                pos2(seek_left, strip.center().y),
                pos2(seek_right, strip.center().y),
            ],
            Stroke::new(2.0, ink),
        );
    }
    if menu_button {
        let x = strip.right() - strip.height() * 0.8;
        for k in -1..=1 {
            let y = strip.center().y + k as f32 * dot * 0.8;
            painter.line_segment([pos2(x - dot, y), pos2(x + dot, y)], Stroke::new(1.5, ink));
        }
    }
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

pub(crate) fn resume_label(mode: coursecraft_course::ResumeMode) -> &'static str {
    use coursecraft_course::ResumeMode;
    match mode {
        ResumeMode::Always => crate::tl!("Resume where they left off"),
        ResumeMode::Never => crate::tl!("Always start from the beginning"),
        ResumeMode::Ask => crate::tl!("Ask the learner"),
    }
}

pub(crate) fn resume_hint(mode: coursecraft_course::ResumeMode) -> &'static str {
    use coursecraft_course::ResumeMode;
    match mode {
        ResumeMode::Always => crate::tl!("The course opens on the slide they were on."),
        ResumeMode::Never => {
            crate::tl!("Earlier progress is not used. A result the LMS already has is not lowered.")
        }
        ResumeMode::Ask => crate::tl!("The start screen offers Resume and Start over."),
    }
}

/// The question the start screen asks with [`coursecraft_course::ResumeMode::Ask`]: the
/// player label `resumePrompt`, also listed under Text labels. Returns the new text when
/// the author leaves the field; an empty one goes back to the default.
pub(crate) fn resume_prompt_field(
    ui: &mut egui::Ui,
    course: &Course,
    state: &mut CourseSettingsState,
) -> Option<String> {
    const KEY: &str = "resumePrompt";
    let english = coursecraft_course::chrome_string_default(KEY).unwrap_or_default();
    let draft = state.label_drafts.entry(KEY.to_owned()).or_default();
    let width = ui.available_width().max(120.0);
    let response = crate::widgets::text_field(
        ui,
        TextEdit::singleline(draft)
            .align(crate::i18n::text_edit_align())
            .hint_text(english)
            .desired_width(width),
    );
    let enter = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let current = course.strings.get(KEY).map(String::as_str).unwrap_or("");
    ((response.lost_focus() || enter) && draft.as_str() != current).then(|| draft.clone())
}

/// The tabs of the Course Info window, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CourseSettingsTab {
    /// Title, id, language and slide size.
    #[default]
    General,
    /// The cover image and the background audio.
    Media,
    /// How pictures, video and audio are written when the course is published.
    Output,
    /// Quiz grading and the passing score.
    Quiz,
}

impl CourseSettingsTab {
    /// Every tab, in the order the window shows them.
    pub const ALL: [Self; 4] = [Self::General, Self::Media, Self::Output, Self::Quiz];

    /// The tab's title.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::General => crate::tl!("General"),
            Self::Media => crate::tl!("Cover and sound"),
            Self::Output => crate::tl!("Output quality"),
            Self::Quiz => crate::tl!("Quiz"),
        }
    }

    fn icon(self) -> coursecraft_render::Icon {
        use coursecraft_render::Icon;
        match self {
            Self::General => Icon::Info,
            Self::Media => Icon::Image,
            Self::Output => Icon::SlidersHorizontal,
            Self::Quiz => Icon::ListChecks,
        }
    }
}

/// Local buffers for editing Course Info. The Player window keeps its own copy, synced
/// from its draft course.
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
    /// What is typed in the list of languages to find one.
    pub language_search: String,
    pub show_bar: bool,
    pub show_nav: bool,
    pub show_submit: bool,
    pub show_menu: bool,
    pub show_seekbar: bool,
    pub show_speed: bool,
    pub show_fullscreen: bool,
    pub learner_settings: bool,
    /// Slides become a scrolling column on a phone held upright.
    pub phone_column: bool,
    pub show_transcript: bool,
    pub show_title: bool,
    pub show_volume: bool,
    pub show_captions: bool,
    /// The course-wide "Swipe to navigate" switch: on only when both swipe
    /// directions are on (a slide may still part them).
    pub swipe_to_navigate: bool,
    /// Whether the player's own keys work.
    pub keyboard_shortcuts: bool,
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
    pub menu: crate::menu_tree_ui::MenuBuffers,
    pub buttons: crate::player_buttons_ui::ButtonBuffers,
    pub navigation: NavMode,
    pub next_requires: NextRequirement,
    pub seekbar: SeekbarBehaviour,
    pub resume: coursecraft_course::ResumeMode,
    pub quiz_enabled: bool,
    pub passing_percent: u8,
    pub background_audio_src: Option<String>,
    pub background_volume: f32,
    pub background_loop: bool,
    /// The background audio goes down under a voice, to this percent of its volume.
    pub background_ducks: bool,
    pub background_duck_to: f32,
    pub background_volume_rect: Option<egui::Rect>,
    pub label_search: String,
    pub label_drafts: std::collections::BTreeMap<String, String>,
}

impl crate::Editor {
    /// Open File › Course Info at `tab`.
    pub fn open_course_info(&mut self, tab: CourseSettingsTab) {
        self.ui.course_settings.tab = tab;
        self.ui.show_course_settings_window = true;
    }

    /// Open Course Info › Output quality.
    pub fn open_output_quality(&mut self) {
        self.open_course_info(CourseSettingsTab::Output);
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
        self.show_submit = course.player.show_submit;
        self.show_menu = course.player.show_menu;
        self.show_seekbar = course.player.show_seekbar;
        self.show_speed = course.player.show_speed;
        self.show_fullscreen = course.player.show_fullscreen;
        self.learner_settings = course.player.learner_settings;
        self.phone_column = course.player.phone_layout == coursecraft_course::PhoneLayout::Column;
        self.show_transcript = course.player.show_transcript;
        self.show_title = course.player.show_title;
        self.show_volume = course.player.show_volume;
        self.show_captions = course.player.show_captions;
        self.swipe_to_navigate = course.player.swipe_prev && course.player.swipe_next;
        self.keyboard_shortcuts = course.player.keyboard_shortcuts;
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
        self.menu.sync(course);
        self.buttons.sync(course);
        self.navigation = course.player.navigation;
        self.next_requires = course.player.next_requires.clone();
        self.seekbar = course.player.seekbar;
        self.resume = course.player.resume;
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
            self.background_ducks = audio.duck_to.is_some();
            self.background_duck_to = audio.duck_to.unwrap_or(DEFAULT_DUCK_TO) * 100.0;
        } else {
            self.background_audio_src = None;
            self.background_volume = 50.0;
            self.background_loop = true;
            self.background_ducks = false;
            self.background_duck_to = DEFAULT_DUCK_TO * 100.0;
        }
        self.label_drafts = course.strings.clone();
    }
}

/// The colour the caption setting stores: `#RRGGBB`. A picked colour that
/// carries an alpha part keeps only its colour (opacity has its own setting);
/// anything else is not saved.
pub(crate) fn caption_hex(text: &str) -> Option<String> {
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

/// What the author asked for this frame in the Course Info window;
/// [`apply_course_settings_outcome`] runs it.
#[derive(Default)]
struct CourseSettingsOutcome {
    update_course: bool,
    pick_background_audio: bool,
    remove_background_audio: bool,
    update_background_volume: bool,
    update_background_loop: bool,
    update_background_duck: bool,
    cover_choice: Option<ImageChoice>,
    new_output: Option<coursecraft_codecs::OutputQuality>,
}

/// One label column for the Course settings rows, so every field starts at the same x.
fn course_settings_form(ui: &egui::Ui) -> Form {
    Form::new(
        ui,
        &[
            crate::tl!("Course title"),
            crate::tl!("Course ID"),
            crate::tl!("Language"),
            crate::tl!("Slides"),
            crate::tl!("Slide size"),
            crate::tl!("Cover image"),
            crate::tl!("Passing score"),
            crate::tl!("Volume"),
            crate::tl!("Preset"),
            crate::tl!("Pictures"),
            crate::tl!("Video"),
            crate::tl!("Audio"),
        ],
    )
}

fn show_general_tab(
    editor: &mut crate::Editor,
    ui: &mut egui::Ui,
    form: &Form,
    outcome: &mut CourseSettingsOutcome,
) {
    form.row(ui, crate::tl!("Course title"), |ui, width| {
        let tr = crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut editor.ui.course_settings.title)
                .align(crate::i18n::text_edit_align())
                .desired_width(width),
        );
        let enter = tr.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (tr.lost_focus() || enter)
            && editor.ui.course_settings.title != editor.session.course.title
        {
            outcome.update_course = true;
        }
    });
    show_course_id_language_rows(editor, ui, form, outcome);

    form.row(ui, crate::tl!("Slides"), |ui, _| {
        let count = editor.session.course.slides().count();
        ui.label(crate::i18n::trn_count(count, "{n} slide", "{n} slides"));
    });
    form.row(ui, crate::tl!("Slide size"), |ui, _width| {
        let size = editor.session.course.slide_size;
        let ratio = crate::slide_size_dialog::format_aspect_ratio(size.w, size.h);
        ui.horizontal_wrapped(|ui| {
            let size_text = format!("{} × {} px ({ratio})", size.w, size.h);
            let shown = if crate::i18n::is_rtl() {
                crate::i18n::ltr(&size_text)
            } else {
                size_text
            };
            ui.label(shown);
            if ui.button(crate::tl!("Change…")).clicked() {
                editor.open_slide_size_dialog();
            }
        });
    });
}

/// Course ID and Language, with the language note (or its error) under them.
fn show_course_id_language_rows(
    editor: &mut crate::Editor,
    ui: &mut egui::Ui,
    form: &Form,
    outcome: &mut CourseSettingsOutcome,
) {
    form.row(ui, crate::tl!("Course ID"), |ui, width| {
        let ir = crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut editor.ui.course_settings.id)
                .align(egui::Align2::LEFT_CENTER)
                .desired_width(width),
        );
        let enter = ir.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ir.lost_focus() || enter) && editor.ui.course_settings.id != editor.session.course.id {
            outcome.update_course = true;
        }
    });

    let mut problem = None;
    form.row(ui, crate::tl!("Language"), |ui, _| {
        let settings = &mut editor.ui.course_settings;
        let course = &editor.session.course;
        let (field, chosen) = crate::languages::language_field(
            course,
            ui,
            &mut settings.language_search,
            &mut settings.language,
        );
        let enter = field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let tag = settings.language.trim();
        if !tag.is_empty() {
            problem = crate::languages::main_language_problem(course, tag);
        }
        if (field.lost_focus() || enter || chosen)
            && problem.is_none()
            && (!tag.is_empty()).then_some(tag) != course.language.as_deref()
        {
            outcome.update_course = true;
        }
    });
    // The note, or the error that replaces it, lines up with the fields.
    if let Some(problem) = problem {
        form.row(ui, "", |ui, _| {
            let p = coursecraft_render::palette(ui.ctx());
            ui.colored_label(p.danger, problem);
        });
    } else {
        form.help(ui, crate::languages::main_language_help());
    }
}

/// The cover image and background audio rows.
fn show_cover_and_media_rows(
    editor: &mut crate::Editor,
    ui: &mut egui::Ui,
    form: &Form,
    outcome: &mut CourseSettingsOutcome,
) {
    if let Some(choice) = image_picker(
        ui,
        form,
        crate::tl!("Cover image"),
        "course_player_cover",
        editor.ui.course_settings.cover.as_deref(),
        &editor.media,
    ) {
        outcome.cover_choice = Some(choice);
    }
    form.help(
        ui,
        crate::tl!("Shown behind the Play button before the published course starts."),
    );

    section(ui, crate::tl!("Background audio"));
    if let Some(src) = editor.ui.course_settings.background_audio_src.clone() {
        ui.horizontal_wrapped(|ui| {
            let shown = if crate::i18n::is_rtl() {
                crate::i18n::ltr(&src)
            } else {
                src
            };
            ui.label(shown);
            if crate::quiet_button(
                ui,
                crate::tl!("Replace…"),
                crate::QuietTone::Secondary,
                true,
            )
            .clicked()
            {
                outcome.pick_background_audio = true;
            }
            if crate::quiet_button(ui, crate::tl!("Remove"), crate::QuietTone::Danger, true)
                .clicked()
            {
                outcome.remove_background_audio = true;
            }
        });
        form.row(ui, crate::tl!("Volume"), |ui, rem_w| {
            let response = crate::widgets::with_slider_rail(ui, |ui| {
                ui.add_sized(
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    egui::Slider::new(
                        &mut editor.ui.course_settings.background_volume,
                        0.0..=100.0,
                    )
                    .suffix("%")
                    .max_decimals(0),
                )
            });
            editor.ui.course_settings.background_volume_rect = Some(response.rect);
            let enter = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if response.drag_stopped() || response.lost_focus() || enter {
                let new_volume =
                    (editor.ui.course_settings.background_volume / 100.0).clamp(0.0, 1.0);
                if editor
                    .session
                    .course
                    .background_audio
                    .as_ref()
                    .is_some_and(|audio| (audio.volume - new_volume).abs() > 0.001)
                {
                    outcome.update_background_volume = true;
                }
            }
        });
        if crate::widgets::checkbox(
            ui,
            &mut editor.ui.course_settings.background_loop,
            crate::tl!("Loop"),
        )
        .changed()
        {
            outcome.update_background_loop = true;
        }
        outcome.update_background_duck |= show_duck_rows(editor, ui, form);
    } else {
        if crate::quiet_primary_button(ui, crate::tl!("Choose…")).clicked() {
            outcome.pick_background_audio = true;
        }
        crate::dialog::help(ui, crate::tl!("Plays under every slide."));
    }
}

/// When the course reports completion (Publish › LMS). Each change is one undo step.
pub(crate) fn show_tracking(
    editor: &mut crate::Editor,
    ui: &mut egui::Ui,
    enabled: bool,
    id_salt: &str,
) {
    if !editor.session.course.reports_result() {
        show_never_completes(editor, ui, enabled);
    }
    crate::tracking_ui::show_tracking_controls(editor, ui, enabled, id_salt);
}

/// Course Info › Quiz: grading, the passing score, and the way to completion tracking.
fn show_quiz_tab(editor: &mut crate::Editor, ui: &mut egui::Ui) {
    let mut update_quiz = false;
    show_quiz_rows(editor, ui, &mut update_quiz);
    if update_quiz {
        let state = &editor.ui.course_settings;
        let percent = state.quiz_enabled.then_some(state.passing_percent);
        editor.run(
            "course.set_quiz",
            serde_json::json!({ "passing_percent": percent }),
        );
    }
    crate::quiz_ui::show_course_quiz_options(editor, ui);
    section(ui, crate::tl!("Reporting to an LMS"));
    ui.label(crate::tl!(
        "When the course counts as complete is set where you publish it."
    ));
    if ui
        .add_enabled(
            editor.file_ops_available,
            egui::Button::new(crate::tl!("Open Publish…")),
        )
        .on_disabled_hover_text(crate::tl!("Not available here"))
        .clicked()
    {
        editor.ui.show_course_settings_window = false;
        editor.open_publish_dialog();
    }
    crate::quiz_ui::show_quiz_list(editor, ui);
    crate::quiz_ui::show_question_defaults(editor, ui);
}

/// The warning for a course nothing can mark complete, with a fix in one click.
fn show_never_completes(editor: &mut crate::Editor, ui: &mut egui::Ui, enabled: bool) {
    let p = coursecraft_render::palette(ui.ctx());
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, p.warning))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.colored_label(
                p.warning,
                crate::tl!(
                    "Nothing marks this course complete, so an LMS will never show it as finished."
                ),
            );
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    if crate::quiet_primary_button(
                        ui,
                        crate::tl!("Complete it when all slides are viewed"),
                    )
                    .on_disabled_hover_text(crate::tl!("Wait for publishing to finish"))
                    .clicked()
                    {
                        editor.run(
                            "course.set_tracking",
                            serde_json::json!({
                                "slides_viewed": coursecraft_course::SlidesViewedTracking::All,
                                "quiz": editor.session.course.tracking.quiz,
                            }),
                        );
                    }
                    if ui
                        .button(crate::tl!("Add Finish button"))
                        .on_hover_text(crate::tl!(
                            "Add a button to the last slide that completes the course"
                        ))
                        .on_disabled_hover_text(crate::tl!("Wait for publishing to finish"))
                        .clicked()
                    {
                        editor.run("course.add_finish_button", serde_json::json!({}));
                    }
                });
            });
        });
}

/// The level a background audio goes down to when the author first asks for it.
const DEFAULT_DUCK_TO: f32 = 0.3;

/// Whether the background audio goes down under a voice, and how far. Returns whether the
/// author changed either.
fn show_duck_rows(editor: &mut crate::Editor, ui: &mut egui::Ui, form: &Form) -> bool {
    let settings = &mut editor.ui.course_settings;
    let mut changed = crate::widgets::checkbox(
        ui,
        &mut settings.background_ducks,
        crate::tl!("Lower it while a sound or video plays"),
    )
    .changed();
    if !settings.background_ducks {
        return changed;
    }
    form.row(ui, crate::tl!("Lowered volume"), |ui, rem_w| {
        let response = crate::widgets::with_slider_rail(ui, |ui| {
            ui.add_sized(
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                egui::Slider::new(&mut settings.background_duck_to, 0.0..=100.0)
                    .suffix("%")
                    .max_decimals(0),
            )
        });
        let enter = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if response.drag_stopped() || response.lost_focus() || enter {
            let level = (settings.background_duck_to / 100.0).clamp(0.0, 1.0);
            changed |= editor
                .session
                .course
                .background_audio
                .as_ref()
                .and_then(|audio| audio.duck_to)
                .is_some_and(|now| (now - level).abs() > 0.001);
        }
    });
    changed
}

/// The quiz grading switch and, while it is on, the passing score.
fn show_quiz_rows(editor: &mut crate::Editor, ui: &mut egui::Ui, update_quiz: &mut bool) {
    if crate::widgets::checkbox(
        ui,
        &mut editor.ui.course_settings.quiz_enabled,
        crate::tl!("Enable quiz grading and passing percentage"),
    )
    .changed()
    {
        *update_quiz = true;
    }
    if !editor.ui.course_settings.quiz_enabled {
        return;
    }
    let form = Form::new(ui, &[crate::tl!("Passing score")]);
    form.row(ui, crate::tl!("Passing score"), |ui, _| {
        let pr = ui.add(
            DragValue::new(&mut editor.ui.course_settings.passing_percent)
                .speed(1.0)
                .range(0..=100)
                .suffix("%"),
        );
        let enter = pr.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (pr.drag_stopped() || pr.lost_focus() || enter)
            && Some(editor.ui.course_settings.passing_percent)
                != editor.session.course.quiz.map(|q| q.passing_percent)
        {
            *update_quiz = true;
        }
    });
}

fn apply_course_settings_outcome(editor: &mut crate::Editor, outcome: CourseSettingsOutcome) {
    if outcome.update_course {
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
    if outcome.pick_background_audio {
        editor.request(crate::EditorRequest::PickBackgroundAudio);
    }
    if outcome.remove_background_audio {
        editor.run(
            "course.set_background_audio",
            serde_json::json!({ "src": null }),
        );
    }
    if outcome.update_background_volume {
        let volume = (editor.ui.course_settings.background_volume / 100.0).clamp(0.0, 1.0);
        editor.run(
            "course.set_background_audio",
            serde_json::json!({ "volume": volume }),
        );
    }
    if outcome.update_background_loop {
        editor.run(
            "course.set_background_audio",
            serde_json::json!({ "loop": editor.ui.course_settings.background_loop }),
        );
    }
    if outcome.update_background_duck {
        let settings = &editor.ui.course_settings;
        let level = settings
            .background_ducks
            .then(|| (settings.background_duck_to / 100.0).clamp(0.0, 1.0));
        editor.run(
            "course.set_background_audio",
            serde_json::json!({ "duck_to": level }),
        );
    }
    let cover = crate::PlayerImage::Cover;
    match outcome.cover_choice {
        Some(ImageChoice::Set(src)) => editor.set_player_image(cover, Some(&src)),
        Some(ImageChoice::Clear) => editor.set_player_image(cover, None),
        Some(ImageChoice::Add) => {
            editor.request(crate::EditorRequest::PickPlayerImage { target: cover });
        }
        None => {}
    }
    if let Some(q) = outcome.new_output {
        let current = editor.session.course.editor.last_publish.as_ref();
        let same = current.is_some_and(|p| p.output == Some(q));
        if !same && let Ok(value) = serde_json::to_value(q) {
            editor.run(
                "course.set_publish_settings",
                serde_json::json!({ "output": value }),
            );
        }
    }
}

/// Draw the Course Info window while it is open.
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
    let mut outcome = CourseSettingsOutcome::default();

    // The id stays as it was, so the window keeps the place the author gave it.
    Dialog::new(
        crate::tl!("Course Info"),
        egui::Id::unique(("coursecraft_dialog", "Course settings")),
    )
    .open(&mut open)
    .width(crate::dialog::DIALOG_LARGE)
    .height(crate::dialog::DIALOG_LARGE_HEIGHT)
    .show_with_footer(ctx, |dialog| {
        let categories =
            CourseSettingsTab::ALL.map(|tab| Category::new(tab, tab.icon(), tab.label()));
        let mut tab = editor.ui.course_settings.tab;
        dialog.categories(&mut tab, &categories, |dialog, tab| {
            if editor.ui.course_settings.tab != tab {
                // The fields left behind are not drawn again to commit themselves.
                editor.flush_panel_edits();
                editor.ui.course_settings.tab = tab;
            }
            dialog.body(|ui| {
                // One label column for every category, so the fields never move.
                crate::languages::show_main_language_note(editor, ui);
                let form = course_settings_form(ui);
                match tab {
                    CourseSettingsTab::General => {
                        show_general_tab(editor, ui, &form, &mut outcome);
                    }
                    CourseSettingsTab::Media => {
                        show_cover_and_media_rows(editor, ui, &form, &mut outcome);
                    }
                    CourseSettingsTab::Output => {
                        outcome.new_output = output::output_quality_section(ui, &form, editor);
                    }
                    CourseSettingsTab::Quiz => show_quiz_tab(editor, ui),
                }
            });
        });
        close = dialog.actions(Actions::close()).is_some();
    });

    apply_course_settings_outcome(editor, outcome);

    if close || !open {
        editor.ui.show_course_settings_window = false;
    }
}

/// Buffered Course Info texts (title/ID/language, passing percent) that were typed but not
/// yet committed, collected against the pre-flush course snapshot so opening another
/// window or changing the selection does not discard them. Unchanged buffers make no
/// command.
pub(crate) fn collect_pending_edits(
    editor: &crate::Editor,
    expected_rev: u64,
) -> Vec<(&'static str, serde_json::Value)> {
    let state = &editor.ui.course_settings;
    if !state.last_synced_revision.is(expected_rev) {
        return Vec::new();
    }
    let course = &editor.session.course;
    let mut actions: Vec<(&'static str, serde_json::Value)> = Vec::new();

    let tag = state.language.trim();
    let language_valid = tag.is_empty() || coursecraft_course::is_language_tag_valid(tag);
    let language_changed =
        language_valid && (!tag.is_empty()).then_some(tag) != course.language.as_deref();
    let title_changed = !state.title.trim().is_empty() && state.title.trim() != course.title;
    let id_changed = state.id.trim() != course.id;
    if title_changed || id_changed || language_changed {
        let language = if !language_valid {
            course
                .language
                .clone()
                .map_or(serde_json::Value::Null, serde_json::Value::String)
        } else if tag.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::json!(tag)
        };
        actions.push((
            "course.update",
            serde_json::json!({
                "title": if title_changed { state.title.trim() } else { &course.title },
                "id": state.id.trim(),
                "language": language,
            }),
        ));
    }

    if state.quiz_enabled && Some(state.passing_percent) != course.quiz.map(|q| q.passing_percent) {
        actions.push((
            "course.set_quiz",
            serde_json::json!({ "passing_percent": state.passing_percent }),
        ));
    }

    actions
}

/// The Player window's typed but not yet committed texts (caption colours, text labels),
/// as [`collect_pending_edits`], against its draft course.
pub(crate) fn pending_player_edits(
    state: &CourseSettingsState,
    course: &Course,
) -> Vec<(&'static str, serde_json::Value)> {
    let mut actions: Vec<(&'static str, serde_json::Value)> = Vec::new();
    let mut caption_patch = serde_json::Map::new();
    for (key, draft, saved) in [
        (
            "text_color",
            &state.caption_text,
            &course.player.caption_style.text_color,
        ),
        (
            "background_color",
            &state.caption_background,
            &course.player.caption_style.background_color,
        ),
    ] {
        if let Some(hex) = caption_hex(draft)
            && hex != *saved
        {
            caption_patch.insert(key.to_owned(), serde_json::json!(hex));
        }
    }
    if !caption_patch.is_empty() {
        actions.push((
            "course.set_player",
            serde_json::json!({ "caption_style": caption_patch }),
        ));
    }

    let mut strings = serde_json::Map::new();
    for &(key, english) in coursecraft_course::CHROME_STRINGS {
        let default = course.chrome_default(key).unwrap_or(english);
        let Some(draft) = state.label_drafts.get(key) else {
            continue;
        };
        let current = course.strings.get(key).map(String::as_str).unwrap_or("");
        if draft.as_str() == current {
            continue;
        }
        if draft.trim().is_empty() || draft.as_str() == default {
            if course.strings.contains_key(key) {
                strings.insert(key.to_owned(), serde_json::Value::Null);
            }
        } else {
            strings.insert(key.to_owned(), serde_json::json!(draft));
        }
    }
    if !strings.is_empty() {
        actions.push((
            "course.set_strings",
            serde_json::json!({ "strings": strings }),
        ));
    }
    actions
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
        // With the Player window open its Import Player… goes into the draft.
        let result = if self.player_window.is_some() {
            crate::player_window::import_preset(self, params)?
        } else if let Some(result) = self.run("course.import_player", params) {
            result
        } else {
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
                &[("items", &crate::i18n::join_list_str(&skipped))],
            )
        };
        let replaced = result["replaced_buttons"].as_u64().unwrap_or(0);
        let summary = if replaced > 0 {
            let line = craft_i18n::fmt(
                crate::tl!("Your {count} player buttons were replaced"),
                &[("count", &replaced.to_string())],
            );
            format!("{summary}. {line}")
        } else {
            summary
        };
        let addresses: Vec<&str> = result["addresses"]
            .as_array()
            .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        let summary = if addresses.is_empty() {
            summary
        } else {
            let line = craft_i18n::fmt(
                crate::tl!("Its buttons open: {items}"),
                &[("items", &crate::i18n::join_list_str(&addresses))],
            );
            format!("{summary}. {line}")
        };
        self.set_status(summary.clone());
        Ok(summary)
    }
}

pub(crate) fn show_labels_grid(
    ui: &mut egui::Ui,
    course: &Course,
    state: &mut CourseSettingsState,
    query: &str,
    updates: &mut Vec<(String, serde_json::Value)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let cols_w = (ui.available_width() - 92.0).max(120.0);
    let label_col_w = (cols_w * 0.45).clamp(70.0, 210.0);
    let input_col_w = (cols_w - label_col_w).clamp(70.0, 240.0);
    egui::Grid::new("course_settings_labels_grid")
        .num_columns(3)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            ui.strong(crate::tl!("Label"));
            ui.strong(crate::tl!("Course text"));
            ui.strong("");
            ui.end_row();

            for &(key, english) in coursecraft_course::CHROME_STRINGS {
                let default = course.chrome_default(key).unwrap_or(english);
                let current_override = course.strings.get(key).map(String::as_str).unwrap_or("");
                let draft_text = state
                    .label_drafts
                    .get(key)
                    .map(String::as_str)
                    .unwrap_or(current_override);
                if !query.is_empty()
                    && !key.to_ascii_lowercase().contains(query)
                    && !english.to_ascii_lowercase().contains(query)
                    && !default.to_ascii_lowercase().contains(query)
                    && !draft_text.to_ascii_lowercase().contains(query)
                {
                    continue;
                }

                ui.vertical(|ui| {
                    ui.set_min_width(label_col_w);
                    ui.set_max_width(label_col_w);
                    // Level with the text of the field beside it.
                    ui.add_space(4.0);
                    ui.label(english);
                });

                ui.vertical(|ui| {
                    ui.set_min_width(input_col_w);
                    ui.set_max_width(input_col_w);
                    let draft = state.label_drafts.entry(key.to_owned()).or_default();
                    let response = crate::widgets::text_field(
                        ui,
                        TextEdit::singleline(draft)
                            .align(crate::i18n::text_edit_align())
                            .hint_text(default)
                            .desired_width(input_col_w),
                    );
                    let enter =
                        response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (response.lost_focus() || enter) && draft.as_str() != current_override {
                        if draft.trim().is_empty() || draft == default {
                            draft.clear();
                            if course.strings.contains_key(key) {
                                updates.push((key.to_owned(), serde_json::Value::Null));
                            }
                        } else {
                            updates
                                .push((key.to_owned(), serde_json::Value::String(draft.clone())));
                        }
                    }
                    let missing = missing_placeholders(english, draft);
                    if !missing.is_empty() {
                        let tokens: Vec<String> =
                            missing.iter().map(|t| format!("{{{t}}}")).collect();
                        let tokens = crate::i18n::join_list(&tokens);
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
}

#[cfg(test)]
mod tests {
    use crate::test_harness::TestHarness;
    use coursecraft_course::Course;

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
