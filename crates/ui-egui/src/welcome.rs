//! Welcome screen for CourseCraft.
//!
//! Displayed on launch when no course is open and via `File ▸ Welcome screen`.
//! Features quick actions (New, Open, Import PPTX, Explore examples), recent files list,
//! and embedded example courses (Healthy Habits at Work, Workplace Safety Basics and the Feature Tour).

use std::sync::Arc;

use coursecraft_course::Course;
use coursecraft_render::{
    Icon, RADIUS_LG, RADIUS_XL, SIZE_BODY, SIZE_BODY_STRONG, SIZE_DISPLAY, SIZE_SMALL, SIZE_TITLE,
    dialog_shadow, palette, theme_mode,
};
use egui::{CornerRadius, CursorIcon, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

use crate::{Editor, EditorRequest};

const HEALTHY_HABITS_JSON: &str = include_str!("../../../examples/healthy-habits/course.json");
/// Media files of the Healthy Habits course, by their path under `media/`.
const HEALTHY_HABITS_MEDIA: &[(&str, &[u8])] = &[
    (
        "badge-round.jpg",
        include_bytes!("../../../examples/healthy-habits/media/badge-round.jpg"),
    ),
    (
        "bonus.mp3",
        include_bytes!("../../../examples/healthy-habits/media/bonus.mp3"),
    ),
    (
        "bonus.vtt",
        include_bytes!("../../../examples/healthy-habits/media/bonus.vtt"),
    ),
    (
        "breathe-circle.json",
        include_bytes!("../../../examples/healthy-habits/media/breathe-circle.json"),
    ),
    (
        "breathe-round.jpg",
        include_bytes!("../../../examples/healthy-habits/media/breathe-round.jpg"),
    ),
    (
        "breathe.jpg",
        include_bytes!("../../../examples/healthy-habits/media/breathe.jpg"),
    ),
    (
        "breathe.mp3",
        include_bytes!("../../../examples/healthy-habits/media/breathe.mp3"),
    ),
    (
        "breathe.vtt",
        include_bytes!("../../../examples/healthy-habits/media/breathe.vtt"),
    ),
    (
        "breathe_intro.mp3",
        include_bytes!("../../../examples/healthy-habits/media/breathe_intro.mp3"),
    ),
    (
        "breathe_intro.vtt",
        include_bytes!("../../../examples/healthy-habits/media/breathe_intro.vtt"),
    ),
    (
        "certificate.mp3",
        include_bytes!("../../../examples/healthy-habits/media/certificate.mp3"),
    ),
    (
        "certificate.vtt",
        include_bytes!("../../../examples/healthy-habits/media/certificate.vtt"),
    ),
    (
        "check.mp3",
        include_bytes!("../../../examples/healthy-habits/media/check.mp3"),
    ),
    (
        "check.vtt",
        include_bytes!("../../../examples/healthy-habits/media/check.vtt"),
    ),
    (
        "checkin.mp3",
        include_bytes!("../../../examples/healthy-habits/media/checkin.mp3"),
    ),
    (
        "checkin.vtt",
        include_bytes!("../../../examples/healthy-habits/media/checkin.vtt"),
    ),
    (
        "connect-round.jpg",
        include_bytes!("../../../examples/healthy-habits/media/connect-round.jpg"),
    ),
    (
        "connect.jpg",
        include_bytes!("../../../examples/healthy-habits/media/connect.jpg"),
    ),
    (
        "connect_intro.mp3",
        include_bytes!("../../../examples/healthy-habits/media/connect_intro.mp3"),
    ),
    (
        "connect_intro.vtt",
        include_bytes!("../../../examples/healthy-habits/media/connect_intro.vtt"),
    ),
    (
        "day.jpg",
        include_bytes!("../../../examples/healthy-habits/media/day.jpg"),
    ),
    (
        "day.mp3",
        include_bytes!("../../../examples/healthy-habits/media/day.mp3"),
    ),
    (
        "day.vtt",
        include_bytes!("../../../examples/healthy-habits/media/day.vtt"),
    ),
    (
        "desk.jpg",
        include_bytes!("../../../examples/healthy-habits/media/desk.jpg"),
    ),
    (
        "desk.mp3",
        include_bytes!("../../../examples/healthy-habits/media/desk.mp3"),
    ),
    (
        "desk.vtt",
        include_bytes!("../../../examples/healthy-habits/media/desk.vtt"),
    ),
    (
        "evening-round.jpg",
        include_bytes!("../../../examples/healthy-habits/media/evening-round.jpg"),
    ),
    (
        "evening.jpg",
        include_bytes!("../../../examples/healthy-habits/media/evening.jpg"),
    ),
    (
        "eyes.jpg",
        include_bytes!("../../../examples/healthy-habits/media/eyes.jpg"),
    ),
    (
        "eyes.mp3",
        include_bytes!("../../../examples/healthy-habits/media/eyes.mp3"),
    ),
    (
        "eyes.vtt",
        include_bytes!("../../../examples/healthy-habits/media/eyes.vtt"),
    ),
    (
        "eyes_done.mp3",
        include_bytes!("../../../examples/healthy-habits/media/eyes_done.mp3"),
    ),
    (
        "eyes_done.vtt",
        include_bytes!("../../../examples/healthy-habits/media/eyes_done.vtt"),
    ),
    (
        "failed.mp3",
        include_bytes!("../../../examples/healthy-habits/media/failed.mp3"),
    ),
    (
        "failed.vtt",
        include_bytes!("../../../examples/healthy-habits/media/failed.vtt"),
    ),
    (
        "finish.mp3",
        include_bytes!("../../../examples/healthy-habits/media/finish.mp3"),
    ),
    (
        "finish.vtt",
        include_bytes!("../../../examples/healthy-habits/media/finish.vtt"),
    ),
    (
        "fonts/dm-serif-display-regular.ttf",
        include_bytes!("../../../examples/healthy-habits/media/fonts/dm-serif-display-regular.ttf"),
    ),
    (
        "h_breathe.mp3",
        include_bytes!("../../../examples/healthy-habits/media/h_breathe.mp3"),
    ),
    (
        "h_breathe.vtt",
        include_bytes!("../../../examples/healthy-habits/media/h_breathe.vtt"),
    ),
    (
        "h_connect.mp3",
        include_bytes!("../../../examples/healthy-habits/media/h_connect.mp3"),
    ),
    (
        "h_connect.vtt",
        include_bytes!("../../../examples/healthy-habits/media/h_connect.vtt"),
    ),
    (
        "h_move.mp3",
        include_bytes!("../../../examples/healthy-habits/media/h_move.mp3"),
    ),
    (
        "h_move.vtt",
        include_bytes!("../../../examples/healthy-habits/media/h_move.vtt"),
    ),
    (
        "habits.mp3",
        include_bytes!("../../../examples/healthy-habits/media/habits.mp3"),
    ),
    (
        "habits.vtt",
        include_bytes!("../../../examples/healthy-habits/media/habits.vtt"),
    ),
    (
        "hero.jpg",
        include_bytes!("../../../examples/healthy-habits/media/hero.jpg"),
    ),
    (
        "move-round.jpg",
        include_bytes!("../../../examples/healthy-habits/media/move-round.jpg"),
    ),
    (
        "move.jpg",
        include_bytes!("../../../examples/healthy-habits/media/move.jpg"),
    ),
    (
        "move_intro.mp3",
        include_bytes!("../../../examples/healthy-habits/media/move_intro.mp3"),
    ),
    (
        "move_intro.vtt",
        include_bytes!("../../../examples/healthy-habits/media/move_intro.vtt"),
    ),
    (
        "music.mp3",
        include_bytes!("../../../examples/healthy-habits/media/music.mp3"),
    ),
    (
        "myth.mp3",
        include_bytes!("../../../examples/healthy-habits/media/myth.mp3"),
    ),
    (
        "myth.vtt",
        include_bytes!("../../../examples/healthy-habits/media/myth.vtt"),
    ),
    (
        "name.mp3",
        include_bytes!("../../../examples/healthy-habits/media/name.mp3"),
    ),
    (
        "name.vtt",
        include_bytes!("../../../examples/healthy-habits/media/name.vtt"),
    ),
    (
        "passed.mp3",
        include_bytes!("../../../examples/healthy-habits/media/passed.mp3"),
    ),
    (
        "passed.vtt",
        include_bytes!("../../../examples/healthy-habits/media/passed.vtt"),
    ),
    (
        "plan.jpg",
        include_bytes!("../../../examples/healthy-habits/media/plan.jpg"),
    ),
    (
        "plan.mp3",
        include_bytes!("../../../examples/healthy-habits/media/plan.mp3"),
    ),
    (
        "plan.vtt",
        include_bytes!("../../../examples/healthy-habits/media/plan.vtt"),
    ),
    (
        "quiz.mp3",
        include_bytes!("../../../examples/healthy-habits/media/quiz.mp3"),
    ),
    (
        "quiz.vtt",
        include_bytes!("../../../examples/healthy-habits/media/quiz.vtt"),
    ),
    (
        "reflect.mp3",
        include_bytes!("../../../examples/healthy-habits/media/reflect.mp3"),
    ),
    (
        "reflect.vtt",
        include_bytes!("../../../examples/healthy-habits/media/reflect.vtt"),
    ),
    (
        "scenario.mp3",
        include_bytes!("../../../examples/healthy-habits/media/scenario.mp3"),
    ),
    (
        "scenario.vtt",
        include_bytes!("../../../examples/healthy-habits/media/scenario.vtt"),
    ),
    (
        "sort.mp3",
        include_bytes!("../../../examples/healthy-habits/media/sort.mp3"),
    ),
    (
        "sort.vtt",
        include_bytes!("../../../examples/healthy-habits/media/sort.vtt"),
    ),
    (
        "steps.mp3",
        include_bytes!("../../../examples/healthy-habits/media/steps.mp3"),
    ),
    (
        "steps.vtt",
        include_bytes!("../../../examples/healthy-habits/media/steps.vtt"),
    ),
    (
        "stretch-poster.jpg",
        include_bytes!("../../../examples/healthy-habits/media/stretch-poster.jpg"),
    ),
    (
        "stretch.mp4",
        include_bytes!("../../../examples/healthy-habits/media/stretch.mp4"),
    ),
    (
        "stretch.vtt",
        include_bytes!("../../../examples/healthy-habits/media/stretch.vtt"),
    ),
    (
        "tips.mp3",
        include_bytes!("../../../examples/healthy-habits/media/tips.mp3"),
    ),
    (
        "tips.vtt",
        include_bytes!("../../../examples/healthy-habits/media/tips.vtt"),
    ),
    (
        "wave-round.jpg",
        include_bytes!("../../../examples/healthy-habits/media/wave-round.jpg"),
    ),
    (
        "welcome.mp3",
        include_bytes!("../../../examples/healthy-habits/media/welcome.mp3"),
    ),
    (
        "welcome.vtt",
        include_bytes!("../../../examples/healthy-habits/media/welcome.vtt"),
    ),
];
const SAFETY_BASICS_JSON: &str = include_str!("../../../examples/safety-basics/course.json");
/// Media files of the Workplace Safety Basics course, by their path under `media/`.
const SAFETY_BASICS_MEDIA: &[(&str, &[u8])] = &[
    (
        "hero.jpg",
        include_bytes!("../../../examples/safety-basics/media/hero.jpg"),
    ),
    (
        "lifting.jpg",
        include_bytes!("../../../examples/safety-basics/media/lifting.jpg"),
    ),
    (
        "spills.jpg",
        include_bytes!("../../../examples/safety-basics/media/spills.jpg"),
    ),
    (
        "trips.jpg",
        include_bytes!("../../../examples/safety-basics/media/trips.jpg"),
    ),
    (
        "workshop.jpg",
        include_bytes!("../../../examples/safety-basics/media/workshop.jpg"),
    ),
];
const FEATURE_TOUR_JSON: &str = include_str!("../../../examples/feature-tour/course.json");
/// Media files of the Feature Tour course, by their path under `media/`.
const FEATURE_TOUR_MEDIA: &[(&str, &[u8])] = &[
    (
        "campus-map.jpg",
        include_bytes!("../../../examples/feature-tour/media/campus-map.jpg"),
    ),
    (
        "chime.vtt",
        include_bytes!("../../../examples/feature-tour/media/chime.vtt"),
    ),
    (
        "chime.wav",
        include_bytes!("../../../examples/feature-tour/media/chime.wav"),
    ),
    (
        "done.jpg",
        include_bytes!("../../../examples/feature-tour/media/done.jpg"),
    ),
    (
        "hero.jpg",
        include_bytes!("../../../examples/feature-tour/media/hero.jpg"),
    ),
    (
        "intro.mp4",
        include_bytes!("../../../examples/feature-tour/media/intro.mp4"),
    ),
    (
        "intro.vtt",
        include_bytes!("../../../examples/feature-tour/media/intro.vtt"),
    ),
    (
        "layers.jpg",
        include_bytes!("../../../examples/feature-tour/media/layers.jpg"),
    ),
    (
        "media.jpg",
        include_bytes!("../../../examples/feature-tour/media/media.jpg"),
    ),
    (
        "quiz.jpg",
        include_bytes!("../../../examples/feature-tour/media/quiz.jpg"),
    ),
];

const TEMPLATE_BLANK_JSON: &str = include_str!("../../../examples/templates/blank.json");
const TEMPLATE_QUICK_CHECK_JSON: &str =
    include_str!("../../../examples/templates/quick-knowledge-check.json");
const TEMPLATE_LINEAR_LESSON_JSON: &str =
    include_str!("../../../examples/templates/linear-lesson.json");
const TEMPLATE_BRANCHING_SCENARIO_JSON: &str =
    include_str!("../../../examples/templates/branching-scenario.json");

/// Identifier of an embedded starter template course.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateId {
    Blank,
    QuickKnowledgeCheck,
    LinearLesson,
    BranchingScenario,
}

impl TemplateId {
    /// Every starter template, in display order.
    pub const ALL: &'static [Self] = &[
        Self::Blank,
        Self::QuickKnowledgeCheck,
        Self::LinearLesson,
        Self::BranchingScenario,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Blank => "Blank",
            Self::QuickKnowledgeCheck => "Quick Knowledge Check",
            Self::LinearLesson => "Linear Lesson",
            Self::BranchingScenario => "Branching Scenario",
        }
    }

    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Blank => "One clean slide ready to author",
            Self::QuickKnowledgeCheck => "Intro, two quiz questions and results",
            Self::LinearLesson => "Objectives, tabbed steps and summary",
            Self::BranchingScenario => "Decision point, two outcomes and debrief",
        }
    }

    #[must_use]
    pub const fn icon(self) -> Icon {
        match self {
            Self::Blank => Icon::FilePlus,
            Self::QuickKnowledgeCheck => Icon::ListChecks,
            Self::LinearLesson => Icon::Presentation,
            Self::BranchingScenario => Icon::Path,
        }
    }
}

/// Load an embedded starter template course into memory.
///
/// # Errors
/// Returns an error string if JSON deserialization fails.
pub fn template_course(id: TemplateId) -> Result<Course, String> {
    let json = match id {
        TemplateId::Blank => TEMPLATE_BLANK_JSON,
        TemplateId::QuickKnowledgeCheck => TEMPLATE_QUICK_CHECK_JSON,
        TemplateId::LinearLesson => TEMPLATE_LINEAR_LESSON_JSON,
        TemplateId::BranchingScenario => TEMPLATE_BRANCHING_SCENARIO_JSON,
    };
    Course::from_json(json).map_err(|e| format!("Failed to parse {} template: {e}", id.name()))
}

/// Identifier of an embedded example course.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExampleId {
    /// The sample course a fresh launch opens: every feature in a wellbeing module.
    HealthyHabits,
    /// Workplace Safety Basics: a short six-slide course with tabs, a hotspot and a quiz.
    HelloCourse,
    /// The CourseCraft Feature Tour: one stop per area of the app, with media and six question types.
    FeatureShowcase,
}

impl ExampleId {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::HealthyHabits => "Healthy Habits at Work",
            Self::HelloCourse => "Workplace Safety Basics",
            Self::FeatureShowcase => "Feature tour",
        }
    }

    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::HealthyHabits => "The sample course: every feature in one short module",
            Self::HelloCourse => "A short course with tabs, a hotspot and a quiz",
            Self::FeatureShowcase => "A tour of media, layers, motion and six question types",
        }
    }
}

/// Result of loading an embedded example course with its media assets.
pub type LoadedExample = (Course, Vec<(String, Arc<[u8]>)>);

fn embedded_media(files: &[(&str, &'static [u8])]) -> Vec<(String, Arc<[u8]>)> {
    files
        .iter()
        .map(|(name, bytes)| ((*name).to_string(), Arc::from(*bytes)))
        .collect()
}

/// Load an embedded example course and its media assets into memory.
///
/// # Errors
/// Returns an error string if JSON deserialization fails.
pub fn example_course_and_media(id: ExampleId) -> Result<LoadedExample, String> {
    match id {
        ExampleId::HealthyHabits => {
            let course = Course::from_json(HEALTHY_HABITS_JSON)
                .map_err(|e| format!("Failed to parse Healthy Habits at Work: {e}"))?;
            Ok((course, embedded_media(HEALTHY_HABITS_MEDIA)))
        }
        ExampleId::HelloCourse => {
            let course = Course::from_json(SAFETY_BASICS_JSON)
                .map_err(|e| format!("Failed to parse Workplace Safety Basics: {e}"))?;
            Ok((course, embedded_media(SAFETY_BASICS_MEDIA)))
        }
        ExampleId::FeatureShowcase => {
            let course = Course::from_json(FEATURE_TOUR_JSON)
                .map_err(|e| format!("Failed to parse the Feature Tour: {e}"))?;
            Ok((course, embedded_media(FEATURE_TOUR_MEDIA)))
        }
    }
}

/// Render the welcome screen on `ui`.
pub fn show_welcome_screen(editor: &mut Editor, ui: &mut Ui, requests: &mut Vec<EditorRequest>) {
    // Esc is Back when a course is open behind the start page.
    if crate::file_page::esc_back(editor, ui.ctx()) {
        return;
    }
    let p = palette(ui.ctx());
    let mode = theme_mode(ui.ctx());

    // Ground fill across the whole available area
    let ground_rect = ui.available_rect_before_wrap();
    ui.painter()
        .rect_filled(ground_rect, CornerRadius::ZERO, p.app);

    let max_card_w = 720.0f32;
    let card_w = (ground_rect.width() - 32.0).clamp(320.0, max_card_w);
    let card_x = ground_rect.min.x + (ground_rect.width() - card_w) * 0.5;
    let card_y = ground_rect.min.y + ((ground_rect.height() - 680.0) * 0.5).max(16.0);

    let card_rect = Rect::from_min_size(pos2(card_x, card_y), vec2(card_w, 0.0));

    let mut card_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_size(
                card_rect.min,
                vec2(card_w, (ground_rect.max.y - card_y - 16.0).max(120.0)),
            ))
            .layout(crate::i18n::column_layout()),
    );

    let card_frame = egui::Frame::NONE
        .fill(p.raised)
        .corner_radius(RADIUS_XL as u8)
        .stroke(Stroke::new(1.0, p.border))
        .shadow(dialog_shadow(mode))
        .inner_margin(24.0);

    card_frame.show(&mut card_ui, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                start_content(editor, ui, requests, true);
            });
    });
}

/// The globe as a control's icon, inside its `rect`.
pub(crate) fn paint_globe(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    paint_globe_icon(painter, rect.center(), rect.width() * 0.41, color);
}

/// Draw a small monochrome globe icon using vector primitives (no extra font glyph needed).
fn paint_globe_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    color: egui::Color32,
) {
    let stroke = Stroke::new(1.25, color);
    painter.circle_stroke(center, radius, stroke);
    // Equator
    painter.line_segment(
        [
            pos2(center.x - radius, center.y),
            pos2(center.x + radius, center.y),
        ],
        stroke,
    );
    // Two gentle vertical arcs representing meridians.
    let mut left_pts = Vec::with_capacity(9);
    let mut right_pts = Vec::with_capacity(9);
    let rx = radius * 0.48;
    for i in 0..=8 {
        let angle = -std::f32::consts::FRAC_PI_2 + (i as f32 / 8.0) * std::f32::consts::PI;
        let dx = rx * angle.cos();
        let dy = radius * angle.sin();
        left_pts.push(pos2(center.x - dx, center.y + dy));
        right_pts.push(pos2(center.x + dx, center.y + dy));
    }
    painter.add(egui::Shape::line(left_pts, stroke));
    painter.add(egui::Shape::line(right_pts, stroke));
}

/// Start-screen language button: globe icon + active language's own name.
fn start_language_button(editor: &mut Editor, ui: &mut Ui, requests: &mut Vec<EditorRequest>) {
    let p = palette(ui.ctx());
    let active_lang = crate::i18n::resolve(&editor.language);
    let own_name = crate::i18n::I18N.name(active_lang);
    let font_id =
        match coursecraft_render::picker_font_family(ui.ctx(), crate::i18n::I18N.code(active_lang))
        {
            Some(family) => egui::FontId::new(SIZE_SMALL, family),
            None => egui::FontId::proportional(SIZE_SMALL),
        };
    let galley = ui
        .painter()
        .layout_no_wrap(own_name.to_owned(), font_id, p.text_secondary);
    let pad_x = 8.0;
    let icon_d = 14.0;
    let gap = 5.0;
    let size = vec2(pad_x * 2.0 + icon_d + gap + galley.size().x, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(rect, 4.0, p.hover);
        }
        let stroke_col = if resp.hovered() {
            p.text
        } else {
            p.text_secondary
        };
        let rtl = crate::i18n::is_rtl();
        let (icon_cx, text_x) = if rtl {
            (rect.max.x - pad_x - icon_d * 0.5, rect.min.x + pad_x)
        } else {
            (
                rect.min.x + pad_x + icon_d * 0.5,
                rect.min.x + pad_x + icon_d + gap,
            )
        };
        paint_globe_icon(
            ui.painter(),
            pos2(icon_cx, rect.center().y),
            icon_d * 0.45,
            stroke_col,
        );
        ui.painter().galley(
            pos2(text_x, rect.center().y - galley.size().y * 0.5),
            galley,
            stroke_col,
        );
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, own_name));
    let mut setting = editor.language.clone();
    let mut changed = false;
    egui::Popup::menu(&resp).show(|ui| {
        // The list is longer than a small window: it scrolls in the room under the button, so
        // the last languages can be reached.
        let room = ui.ctx().content_rect().max.y - resp.rect.max.y - 24.0;
        egui::ScrollArea::vertical()
            .max_height(room.max(120.0))
            .show(ui, |ui| {
                changed = crate::preferences::language_menu_items(ui, &mut setting);
            });
    });
    if changed {
        editor.ui.start_notice = None;
    }
    if changed && setting != editor.language {
        let next = crate::i18n::normalize(&setting);
        let next_code = crate::i18n::I18N.code(crate::i18n::resolve(&next));
        if crate::i18n::is_catalog_loaded(next_code) {
            editor.set_language(&next);
        }
        requests.push(EditorRequest::SetLanguage(next));
    }
}

/// The start page: recent courses, what to make, templates and examples.
/// Drawn on the File page's Start section, whose left column has Open and Back, and in
/// the welcome card, which has neither: `card` draws "Back to course" in the title row
/// when a course is open, and an Open tile.
pub fn start_content(
    editor: &mut Editor,
    ui: &mut Ui,
    requests: &mut Vec<EditorRequest>,
    card: bool,
) {
    let p = palette(ui.ctx());
    // Title row: "CourseCraft" on the left; language button (globe + own name)
    // and optional "Back to course" on the right, centred on the same line.
    let title_row_h = SIZE_DISPLAY * 1.4;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), title_row_h),
        crate::i18n::row_layout(),
        |ui| {
            ui.label(
                RichText::new("CourseCraft")
                    .size(SIZE_DISPLAY)
                    .strong()
                    .color(p.text),
            );
            ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                if card
                    && editor.ui.has_loaded_course
                    && crate::quiet_button(
                        ui,
                        tl!("Back to course"),
                        crate::QuietTone::Secondary,
                        true,
                    )
                    .clicked()
                {
                    editor.ui.show_welcome = false;
                }
                start_language_button(editor, ui, requests);
            });
        },
    );
    ui.add_space(4.0);
    ui.label(
        RichText::new(tl!(
            "Build interactive eLearning courses and publish them to any LMS."
        ))
        .size(SIZE_BODY)
        .color(p.text_secondary),
    );
    if let Some(notice) = editor.ui.start_notice.clone() {
        ui.add_space(8.0);
        ui.label(RichText::new(notice).size(SIZE_BODY).color(p.danger));
    }

    ui.add_space(16.0);

    // What the author was working on comes first, when there is any.
    let has_recent = !editor.recent_files.is_empty();
    if has_recent {
        section_heading(ui, tl!("Recent courses"));
        recent_cards(editor, ui, requests);
        ui.add_space(14.0);
        section_heading(ui, tl!("Create a course"));
    }

    let mut tiles = vec![StartTile::New];
    if card {
        tiles.push(StartTile::Open);
    }
    tiles.push(StartTile::PowerPoint);
    tiles.push(StartTile::Example);
    tile_grid(ui, &tiles, 60.0, |ui, size, tile| {
        start_tile(editor, ui, size, tile, requests);
    });

    ui.add_space(14.0);
    section_heading(ui, tl!("Start from a template"));
    // A blank course is the first tile above.
    let templates: Vec<TemplateId> = TemplateId::ALL
        .iter()
        .copied()
        .filter(|id| *id != TemplateId::Blank)
        .collect();
    let mut clicked_template = None;
    tile_grid(ui, &templates, 54.0, |ui, size, tpl| {
        let hint = tl!(tpl.description());
        if render_tile(ui, size, tpl.icon(), tl!(tpl.name()), hint, true, hint).clicked() {
            clicked_template = Some(tpl);
        }
    });
    if let Some(id) = clicked_template {
        editor.open_template(id);
        requests.push(EditorRequest::OpenTemplate(id));
    }

    if !has_recent {
        ui.add_space(14.0);
        section_heading(ui, tl!("Recent courses"));
        ui.label(
            RichText::new(tl!("No recent courses yet"))
                .size(SIZE_BODY)
                .color(p.text_tertiary),
        );
    }

    ui.add_space(14.0);
    section_heading(ui, tl!("Tutorials"));
    crate::tutorials::show_lesson_list(editor, ui, requests);

    ui.add_space(16.0);
    ui.separator();
    ui.add_space(8.0);

    // Footer: Version info
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("CourseCraft v{}", env!("CARGO_PKG_VERSION")))
                .size(SIZE_SMALL)
                .color(p.text_tertiary),
        );
    });
}

fn section_heading(ui: &mut Ui, text: &str) {
    let color = palette(ui.ctx()).text;
    ui.label(RichText::new(text).size(SIZE_TITLE).strong().color(color));
    ui.add_space(6.0);
}

/// What the tiles at the top of the start page do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StartTile {
    New,
    Open,
    PowerPoint,
    Example,
}

const TILE_GAP: f32 = 8.0;

/// Lay `tiles` out in one to three equal columns, as many as their text has room for.
fn tile_grid<T: Copy>(
    ui: &mut Ui,
    tiles: &[T],
    height: f32,
    mut draw: impl FnMut(&mut Ui, egui::Vec2, T),
) {
    let width = ui.available_width();
    let columns = if width >= 880.0 {
        3
    } else if width >= 440.0 {
        2
    } else {
        1
    };
    let gaps = TILE_GAP * (columns as f32 - 1.0);
    let size = vec2(((width - gaps) / columns as f32).floor().max(140.0), height);
    for row in tiles.chunks(columns) {
        ui.allocate_ui_with_layout(vec2(width, height), crate::i18n::row_layout(), |ui| {
            ui.spacing_mut().item_spacing.x = TILE_GAP;
            for tile in row {
                draw(ui, size, *tile);
            }
        });
        ui.add_space(TILE_GAP);
    }
}

fn start_tile(
    editor: &mut Editor,
    ui: &mut Ui,
    size: egui::Vec2,
    tile: StartTile,
    requests: &mut Vec<EditorRequest>,
) {
    match tile {
        StartTile::New => {
            if render_tile(
                ui,
                size,
                Icon::FilePlus,
                tl!("New blank course"),
                tl!("Start from a clean slate"),
                true,
                tl!("Create a new blank course"),
            )
            .clicked()
            {
                requests.push(EditorRequest::New);
            }
        }
        StartTile::Open => {
            let tooltip = if editor.file_ops_available {
                tl!("Open an existing course file")
            } else {
                tl!("File open is unavailable in this host")
            };
            if render_tile(
                ui,
                size,
                Icon::FolderOpen,
                crate::tc!("verb", "Open…"),
                tl!("Open an existing course file"),
                editor.file_ops_available,
                tooltip,
            )
            .clicked()
            {
                requests.push(EditorRequest::Open);
            }
        }
        StartTile::PowerPoint => {
            if render_tile(
                ui,
                size,
                Icon::MicrosoftPowerpointLogo,
                tl!("Import PowerPoint…"),
                tl!("Convert slides to course pages"),
                true,
                tl!("Import PowerPoint (.pptx) file"),
            )
            .clicked()
            {
                requests.push(EditorRequest::PickPptx);
            }
        }
        StartTile::Example => {
            let resp = render_tile(
                ui,
                size,
                Icon::BookOpen,
                tl!("Explore an example"),
                tl!("Three sample courses to explore"),
                true,
                tl!("Explore built-in sample courses"),
            );
            let mut clicked = None;
            egui::Popup::menu(&resp).show(|ui| {
                for id in [
                    ExampleId::HealthyHabits,
                    ExampleId::HelloCourse,
                    ExampleId::FeatureShowcase,
                ] {
                    if ui.button(tl!(id.name())).clicked() {
                        clicked = Some(id);
                        ui.close();
                    }
                }
            });
            if let Some(id) = clicked {
                editor.open_example(id);
                requests.push(EditorRequest::OpenExample(id));
            }
        }
    }
}

/// Recent courses as cards with their first slide, as many as fit in two rows.
fn recent_cards(editor: &Editor, ui: &mut Ui, requests: &mut Vec<EditorRequest>) {
    const GAP: f32 = 12.0;
    const TEXT_H: f32 = 44.0;
    let p = palette(ui.ctx());
    let width = ui.available_width();
    let columns = (((width + GAP) / (190.0 + GAP)).floor() as usize).clamp(1, 6);
    // One course alone does not fill the page.
    let card_w = ((width - GAP * (columns as f32 - 1.0)) / columns as f32)
        .floor()
        .min(240.0);
    let thumb_h = (card_w * 9.0 / 16.0).round();
    let courses: Vec<(usize, &String)> = editor.recent_files.iter().enumerate().collect();
    for row in courses.chunks(columns).take(2) {
        ui.allocate_ui_with_layout(
            vec2(width, thumb_h + TEXT_H),
            crate::i18n::row_layout(),
            |ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for &(idx, path) in row {
                    let file = std::path::Path::new(path);
                    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or(path);
                    let folder = file.parent().and_then(|p| p.to_str()).unwrap_or("");
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(card_w, thumb_h + TEXT_H), Sense::click());
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            true,
                            craft_i18n::fmt(tl!("Open recent course {name}"), &[("name", name)]),
                        )
                    });
                    if ui.is_rect_visible(rect) {
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                rect.expand(4.0),
                                CornerRadius::same(RADIUS_LG as u8),
                                p.hover,
                            );
                        }
                        let preview = editor
                            .recent_previews
                            .iter()
                            .find(|(known, _)| known == path)
                            .map(|(_, preview)| preview);
                        let thumb = Rect::from_min_size(rect.min, vec2(card_w, thumb_h));
                        paint_recent_thumbnail(ui, preview, thumb);
                        let rtl = crate::i18n::is_rtl();
                        let line = |text: &str, size: f32, color, y: f32| {
                            let galley = one_line(ui, text, size, color, card_w - 4.0);
                            let x = if rtl {
                                rect.max.x - 2.0 - galley.size().x
                            } else {
                                rect.min.x + 2.0
                            };
                            ui.painter().galley(pos2(x, y), galley, color);
                        };
                        line(name, SIZE_BODY, p.text, thumb.max.y + 5.0);
                        line(
                            &craft_i18n::ltr(&short_folder(folder, (card_w / 7.0) as usize)),
                            SIZE_SMALL,
                            p.text_tertiary,
                            thumb.max.y + 24.0,
                        );
                        crate::widgets::paint_focus_ring(ui, rect.expand(2.0), 6, &resp);
                    }
                    if resp
                        .on_hover_text(craft_i18n::ltr(path))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        requests.push(EditorRequest::OpenRecent(idx));
                    }
                }
            },
        );
        ui.add_space(GAP);
    }
}

/// `text` on one line, cut with an ellipsis at `width`.
fn one_line(ui: &Ui, text: &str, size: f32, color: egui::Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        egui::FontId::proportional(size),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    ui.painter().layout_job(job)
}

/// The end of a folder path, which tells courses apart better than its start.
fn short_folder(folder: &str, max_chars: usize) -> String {
    let count = folder.chars().count();
    if count <= max_chars {
        return folder.to_owned();
    }
    let keep = max_chars.saturating_sub(1);
    let tail: String = folder.chars().skip(count.saturating_sub(keep)).collect();
    format!("…{tail}")
}

/// A recent course's first slide, ready to paint (no media: pictures show as
/// their placeholder).
#[derive(Clone)]
pub struct RecentPreview {
    items: Arc<[coursecraft_render::DrawItem]>,
    slide: coursecraft_course::Slide,
    background: coursecraft_course::Color,
    theme: coursecraft_course::Theme,
    size: coursecraft_course::Size,
}

impl RecentPreview {
    /// The first slide of `course`, composed once.
    #[must_use]
    pub fn of(course: &Course) -> Option<Self> {
        let slide = course.slides().next()?;
        Some(Self {
            items: coursecraft_render::compose_authoring(course, slide, None).into(),
            slide: slide.clone(),
            background: course.slide_background(slide).clone(),
            theme: course.theme.clone(),
            size: course.slide_size,
        })
    }
}

/// Draw a recent course's thumbnail in `rect`, or a blank card while it loads.
pub fn paint_recent_thumbnail(ui: &Ui, preview: Option<&RecentPreview>, rect: Rect) {
    let p = palette(ui.ctx());
    let painter = ui.painter_at(rect.expand(1.0));
    painter.rect_filled(rect, CornerRadius::same(3), p.raised);
    if let Some(preview) = preview
        && let Some(t) = coursecraft_render::SlideTransform::fit(rect, preview.size)
    {
        let adjusted;
        let items: &[coursecraft_render::DrawItem] = if preview.slide.question.is_some() {
            let mut vec = preview.items.to_vec();
            coursecraft_render::adjust_question_prompt_layout(
                ui.ctx(),
                &mut vec,
                &preview.slide,
                Some(&preview.theme),
                preview.size,
            );
            adjusted = vec;
            &adjusted
        } else {
            &preview.items
        };
        coursecraft_render::paint(
            &painter,
            &t,
            items,
            coursecraft_render::Highlight::default(),
            None,
            Some(&preview.theme),
            Some(&preview.background),
        );
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
}

fn render_tile(
    ui: &mut Ui,
    size: egui::Vec2,
    tile_icon: Icon,
    title: &str,
    hint: &str,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let p = palette(ui.ctx());
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, title.to_owned()));

    if ui.is_rect_visible(rect) {
        let hovered = enabled && resp.hovered();
        let pressed = enabled && resp.is_pointer_button_down_on();
        let bg = if !enabled {
            p.input
        } else if pressed {
            p.pressed
        } else if hovered {
            p.hover
        } else {
            p.input
        };

        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_LG as u8), bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(RADIUS_LG as u8),
            Stroke::new(1.0, p.border),
            egui::StrokeKind::Inside,
        );

        let icon_color = if !enabled {
            p.text_disabled
        } else if hovered {
            p.accent_text
        } else {
            p.text
        };
        let title_color = if !enabled { p.text_disabled } else { p.text };
        let hint_color = if !enabled {
            p.text_disabled
        } else {
            p.text_tertiary
        };

        let rtl = crate::i18n::is_rtl();
        // Icon on the leading edge (left in LTR, right in RTL).
        let icon_galley = ui.painter().layout_no_wrap(
            tile_icon.codepoint().to_string(),
            egui::FontId::new(24.0, egui::FontFamily::Name("phosphor".into())),
            icon_color,
        );
        let icon_x = if rtl {
            rect.max.x - 16.0 - icon_galley.size().x
        } else {
            rect.min.x + 16.0
        };
        let icon_pos = pos2(icon_x, rect.center().y - icon_galley.size().y * 0.5);
        ui.painter().galley(icon_pos, icon_galley, icon_color);

        // Title and hint text beside the icon, aligned to the reading start.
        let room = (rect.width() - 52.0 - 8.0).max(1.0);
        let title_galley = one_line(ui, title, SIZE_BODY_STRONG, title_color, room);
        let hint_galley = one_line(ui, hint, SIZE_SMALL, hint_color, room);

        let (title_x, hint_x) = if rtl {
            (
                rect.max.x - 52.0 - title_galley.size().x,
                rect.max.x - 52.0 - hint_galley.size().x,
            )
        } else {
            (rect.min.x + 52.0, rect.min.x + 52.0)
        };
        let title_pos = pos2(title_x, rect.center().y - 15.0);
        let hint_pos = pos2(hint_x, rect.center().y + 4.0);

        ui.painter().galley(title_pos, title_galley, title_color);
        ui.painter().galley(hint_pos, hint_galley, hint_color);
    }

    let resp = resp.on_hover_text(tooltip);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}
