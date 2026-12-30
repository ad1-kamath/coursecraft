//! Headless editor snapshot generation for reviews and visual validation.

use std::sync::Arc;

use coursecraft_course::Course;
use coursecraft_render::{RenderError, RgbaImage, ThemeMode, apply_style, render_ui};

use crate::languages::TranslationsCategory;
use crate::{BottomTab, Editor, PropertiesTab};

/// Selection options for headless editor snapshot generation.
#[derive(Debug, Clone, Default)]
pub struct SnapshotSelect {
    /// Slide to select by ID.
    pub slide: Option<String>,
    /// Object to select by ID (opens inspector for this object).
    pub object: Option<String>,
    /// Inspector tab to activate.
    pub properties_tab: Option<PropertiesTab>,
    /// Bottom panel tab to activate.
    pub bottom_tab: Option<BottomTab>,
    /// Open the Course Settings dialog.
    pub course_settings: bool,
    /// Open the Theme dialog.
    pub theme_dialog: bool,
    /// Open the Welcome screen.
    pub welcome: bool,
    /// Open the Keyboard Shortcuts dialog.
    pub shortcuts: bool,
    /// Display a specific coach mark step (1, 2, or 3).
    pub coach_mark: Option<u8>,
    /// Open the in-editor learner preview window.
    pub preview: bool,
    /// Show AI Settings on the Agents tab.
    pub connect_agent: bool,
    /// Open one editor window or dialog by name (see [`WINDOWS`]).
    pub window: Option<String>,
    /// Show the interface in this language, by its code.
    pub language: Option<String>,
}

impl SnapshotSelect {
    /// Put `editor` into the state this selection describes.
    ///
    /// The CLI snapshot and the layout tests both come through here, so they cannot drift
    /// apart. An unknown `window` name opens nothing; check it with [`window_spec`] first.
    pub fn apply(&self, editor: &mut Editor) {
        if let Some(language) = &self.language {
            editor.set_language(language);
        }
        if let Some(ref slide_id) = self.slide {
            editor.selection.slide = slide_id.clone();
            editor.selection.clear_objects();
        }
        if let Some(ref obj_id) = self.object {
            editor.selection.object = Some(obj_id.clone());
        }
        if let Some(tab) = self.properties_tab {
            editor.ui.properties_tab = tab;
            // Bring the Properties panel forward at the asked-for tab.
            crate::panels::open_at(editor, crate::dock::Panel::Properties, None);
        }
        if let Some(tab) = self.bottom_tab {
            editor.ui.bottom_tab = tab;
        }
        if self.course_settings {
            editor.ui.show_course_settings_window = true;
        }
        if self.theme_dialog {
            editor.ui.show_theme_window = true;
        }
        if self.welcome {
            editor.ui.show_welcome = true;
        }
        if self.shortcuts {
            editor.ui.show_shortcuts_dialog = true;
        }
        if let Some(coach) = self.coach_mark {
            editor.set_coach_marks_done(false);
            editor.ui.current_coach_mark = Some(coach);
        }
        editor.selection.repair(&editor.session.course);
        if self.connect_agent {
            editor.automation_available = true;
            editor.automation_enabled = true;
            editor.agent_exe_path =
                Some("/Applications/CourseCraft.app/Contents/MacOS/CourseCraft".to_owned());
            editor.open_agent_settings();
            editor.ui.ai.agents_detected = true;
            for row in &mut editor.ui.ai.agents {
                row.status = coursecraft_ai::agents::AgentStatus::Found;
            }
        }
        if self.preview {
            editor.open_preview();
        }
        if let Some(name) = self.window.as_deref() {
            open_window(editor, name);
        }
    }
}

/// One editor window or dialog a snapshot or a layout test can open by name.
#[derive(Clone, Copy)]
pub struct WindowSpec {
    /// The `--window` name.
    pub name: &'static str,
    /// Text that must be painted when the window is really on screen.
    pub shows: &'static str,
    /// Opens it the way the app does.
    pub open: fn(&mut Editor),
}

macro_rules! window {
    ($name:literal, $shows:literal, $open:expr) => {
        WindowSpec {
            name: $name,
            shows: $shows,
            open: $open,
        }
    };
}

fn open_trigger_editor(editor: &mut Editor) {
    crate::toolbar::insert_trigger(editor);
}

fn open_layer_settings_first(editor: &mut Editor) {
    let slide_id = editor.selection.slide.clone();
    let layer_id = editor
        .session
        .course
        .slide(&slide_id)
        .and_then(|s| s.layers.first().map(|l| l.id.clone()));
    if let Some(layer_id) = layer_id {
        crate::layers::open_layer_settings(editor, &slide_id, &layer_id);
    }
}

/// Clickable objects on the selected slide: those with a click trigger first, then one
/// without, so the Why? and LMS panels have something to show.
fn demo_clicks(editor: &Editor) -> Vec<String> {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return Vec::new();
    };
    let mut clicked: Vec<String> = Vec::new();
    for trigger in &slide.triggers {
        if let coursecraft_course::Event::Click { object } = &trigger.when
            && !clicked.contains(object)
        {
            clicked.push(object.clone());
        }
    }
    let all_clickable = clicked.clone();
    clicked.truncate(1);
    if let Some(quiet) = slide
        .objects
        .iter()
        .rev()
        .find(|o| !all_clickable.contains(&o.id))
    {
        clicked.insert(0, quiet.id.clone());
    }
    clicked
}

fn open_why_panel(editor: &mut Editor) {
    let clicks = demo_clicks(editor);
    editor.open_preview_at(None);
    if let Some(preview) = editor.preview.as_mut() {
        preview.show_why = true;
        // Let the slide's entrances and timing windows play before clicking.
        let _ = preview.handle(&coursecraft_logic::Input::Tick { ms: 15_000 }, None);
        for object in clicks {
            let _ = preview.handle(&coursecraft_logic::Input::Click { object }, None);
        }
        let _ = preview.handle(&coursecraft_logic::Input::Tick { ms: 5_000 }, None);
    }
}

fn open_lms_panel(editor: &mut Editor) {
    let clicks = demo_clicks(editor);
    editor.open_preview_at(None);
    if let Some(preview) = editor.preview.as_mut() {
        preview.show_lms = true;
        // Let the slide's entrances and timing windows play before clicking.
        let _ = preview.handle(&coursecraft_logic::Input::Tick { ms: 15_000 }, None);
        for object in clicks {
            let _ = preview.handle(&coursecraft_logic::Input::Click { object }, None);
        }
        let _ = preview.handle(&coursecraft_logic::Input::Tick { ms: 5_000 }, None);
    }
}

fn open_test_course(editor: &mut Editor) {
    editor.file_ops_available = true;
    editor.open_publish_dialog();
    let standard = editor.ui.publish.standard;
    let opts = coursecraft_engine::autopilot::AutopilotOptions {
        standard: coursecraft_engine::pretend_lms::LmsTestStandard::from_publish_stem(
            standard.file_stem(),
        ),
        ..Default::default()
    };
    match coursecraft_engine::autopilot::prove_course(&editor.session.course, opts) {
        Ok(report) => editor.ui.publish.autopilot_report = Some(report),
        Err(err) => editor.ui.publish.autopilot_error = Some(err),
    }
    editor.ui.publish.autopilot_revision = Some(editor.session.revision);
    editor.ui.publish.autopilot_standard = Some(standard);
}

/// Open the Translations window. A course in one language gets two more, so
/// the window has something to list.
fn open_translations(editor: &mut Editor, category: TranslationsCategory) {
    editor.file_ops_available = true;
    if editor.session.course.languages.is_empty() {
        for (tag, parts) in [
            ("fr", vec!["slides", "player", "captions"]),
            ("it", vec!["captions"]),
        ] {
            let params = serde_json::json!({ "language": tag, "parts": parts });
            editor.run("language.add", params);
        }
    }
    editor.open_translations_at(category, None);
}

/// Every window and dialog the editor can open, by `--window` name.
pub const WINDOWS: &[WindowSpec] = &[
    window!("course-settings", "Course Info", |e| {
        e.ui.show_course_settings_window = true;
    }),
    window!("course-cover", "Cover image", |e| {
        e.open_course_info(crate::course_settings::CourseSettingsTab::Media);
    }),
    window!("course-quality", "Preset", Editor::open_output_quality),
    window!("course-quiz", "Reporting to an LMS", |e| {
        e.open_course_info(crate::course_settings::CourseSettingsTab::Quiz);
    }),
    window!("player", "Import Player…", Editor::open_player_window),
    window!("player-menu", "Import Player…", |e| {
        e.open_player_window_at(crate::PlayerCategory::Menu, false);
    }),
    window!("player-resources", "Import Player…", |e| {
        e.open_player_window_at(crate::PlayerCategory::Resources, false);
    }),
    window!("player-glossary", "Import Player…", |e| {
        e.open_player_window_at(crate::PlayerCategory::Glossary, false);
    }),
    window!("player-buttons", "Import Player…", |e| {
        e.open_player_window_at(crate::PlayerCategory::Buttons, false);
    }),
    window!("player-colours", "Import Player…", |e| {
        e.open_player_window_at(crate::PlayerCategory::Colours, false);
    }),
    window!("player-captions", "Import Player…", |e| {
        e.open_player_window_at(crate::PlayerCategory::Captions, false);
    }),
    window!("player-labels", "Import Player…", |e| {
        e.open_player_window_at(crate::PlayerCategory::Labels, false);
    }),
    window!("theme", "Theme colours", |e| e.ui.show_theme_window = true),
    window!("palette", "Palette", |e| {
        e.ui.show_theme_window = true;
        e.ui.theme_dialog.category = crate::theme_dialog::ThemeCategory::Palette;
    }),
    window!("icons", "Icons", crate::icon_ui::open_picker),
    window!("symbols", "Symbol", crate::insert_text::open_symbol_picker),
    window!("bullets", "Bullets and Numbering", |e| {
        // The dialog edits the selected text: take the first text object of the slide.
        if e.selection.object.is_none() {
            let text = e
                .session
                .course
                .slide(&e.selection.slide)
                .and_then(|slide| {
                    slide
                        .objects
                        .iter()
                        .find(|o| matches!(o.kind, coursecraft_course::ObjectKind::Text { .. }))
                })
                .map(|o| o.id.clone());
            e.selection.object = text;
        }
        crate::bullets_dialog::open(e);
    }),
    window!("text-styles", "Text styles", |e| {
        e.ui.open_text_styles_window = true;
    }),
    window!("welcome", "Recent courses", |e| e.ui.show_welcome = true),
    window!("shortcuts", "Keyboard shortcuts", |e| {
        e.ui.show_shortcuts_dialog = true;
    }),
    window!("coach-1", "Your slides live here", |e| {
        e.set_coach_marks_done(false);
        e.ui.current_coach_mark = Some(1);
    }),
    window!("coach-2", "add text", |e| {
        e.set_coach_marks_done(false);
        e.ui.current_coach_mark = Some(2);
    }),
    window!("coach-3", "Select anything", |e| {
        e.set_coach_marks_done(false);
        e.ui.current_coach_mark = Some(3);
    }),
    window!("preview", " / 12", |e| e.open_preview_at(None)),
    window!("ai-settings", "AI settings", |e| e.open_ai_settings()),
    window!("agents", "AI settings", |e| {
        e.automation_available = true;
        e.automation_enabled = true;
        e.agent_exe_path =
            Some("/Applications/CourseCraft.app/Contents/MacOS/CourseCraft".to_owned());
        e.open_agent_settings();
        e.ui.ai.agents_detected = true;
        for row in &mut e.ui.ai.agents {
            row.status = coursecraft_ai::agents::AgentStatus::Found;
        }
    }),
    window!("report", "Report a problem", |e| e.open_report()),
    window!("crash", "CourseCraft closed unexpectedly", |e| {
        e.set_crash_note(Some("The editor closed while saving.".to_owned()));
    }),
    window!("version-history", "Version history", |e| {
        e.set_project_has_file(true);
        e.show_version_history(Vec::new());
    }),
    window!("preferences", "Preferences", |e| e.open_preferences()),
    window!("preferences-saving", "Preferences", |e| {
        e.open_preferences();
        e.ui.prefs.tab = crate::preferences::PrefsTab::Saving;
    }),
    window!("preferences-speed", "Preferences", |e| {
        e.open_preferences();
        e.ui.prefs.tab = crate::preferences::PrefsTab::Performance;
    }),
    window!("publish", "Publish course", |e| {
        e.file_ops_available = true;
        e.open_publish_dialog();
    }),
    window!("export-video", "Export video", |e| e.open_export_dialog()),
    window!("export-review", "Export for review", |e| {
        e.open_export_review(crate::ReviewFormat::Pdf);
    }),
    window!("translations", "Add language…", |e| {
        open_translations(e, TranslationsCategory::Languages);
    }),
    window!("translations-add", "What do you want to translate?", |e| {
        open_translations(e, TranslationsCategory::Languages);
        e.ui.languages.show_add_form();
    }),
    window!("translations-edit", "Name learners see", |e| {
        open_translations(e, TranslationsCategory::Languages);
        if let Some(first) = e.session.course.languages.first() {
            let tag = first.tag.clone();
            e.ui.languages.edit_language(&tag);
        }
    }),
    window!("translations-texts", "To translate", |e| {
        open_translations(e, TranslationsCategory::Texts);
    }),
    window!("translations-media", "Translate it", |e| {
        open_translations(e, TranslationsCategory::Media);
    }),
    window!("translations-files", "Import…", |e| {
        open_translations(e, TranslationsCategory::Files);
    }),
    window!("export-translation", "Export translation", |e| {
        e.ui.show_export_translation = true;
    }),
    window!("translation-report", "Translation import report", |e| {
        e.set_translation_report("Applied 3 unit(s).\nMissing target: s-intro.title");
    }),
    window!("media-library", "Media library", |e| {
        e.ui.show_media_library = true;
    }),
    window!("fonts", "Fonts", |e| e.ui.show_fonts_window = true),
    window!("shape-gallery", "Shapes", |e| {
        e.ui.show_shape_gallery_window = true;
    }),
    window!("interaction-gallery", "Insert interaction", |e| {
        e.ui.show_interaction_gallery = true;
    }),
    window!("insert-slide", "Insert slide", |e| {
        crate::insert_slide_dialog::open(e, crate::insert_slide_dialog::InsertSlideFilter::All);
    }),
    window!("insert-slide-designs", "Insert slide", |e| {
        crate::insert_slide_dialog::open(e, crate::insert_slide_dialog::InsertSlideFilter::Designs);
    }),
    window!("slide-designs", "Slide designs", |e| {
        crate::design_gallery::open(e, None);
    }),
    window!("themes-list", "Theme packs", |e| {
        crate::theme_packs::open_sample(e, crate::theme_packs::Sample::List);
    }),
    window!("theme-pack", "Theme pack", |e| {
        crate::theme_packs::open_sample(e, crate::theme_packs::Sample::Pack);
    }),
    window!("theme-pack-long", "What will happen", |e| {
        crate::theme_packs::open_sample(e, crate::theme_packs::Sample::Long);
    }),
    window!("theme-pack-missing-font", "Theme pack", |e| {
        crate::theme_packs::open_sample(e, crate::theme_packs::Sample::MissingFont);
    }),
    window!("theme-pack-error", "Theme pack problem", |e| {
        crate::theme_packs::open_sample(e, crate::theme_packs::Sample::Error);
    }),
    window!("theme-pack-save", "Save theme as pack", |e| {
        crate::theme_packs::open_sample(e, crate::theme_packs::Sample::Save);
    }),
    window!("theme-pack-manager", "Manage theme packs", |e| {
        crate::theme_packs::open_sample(e, crate::theme_packs::Sample::Manager);
    }),
    window!("theme-pack-delete", "Delete theme pack", |e| {
        crate::theme_packs::open_sample(e, crate::theme_packs::Sample::Delete);
    }),
    window!("web", "Insert web object", |e| e.ui.show_web_window = true),
    window!("outline", "Slides from outline", |e| e
        .open_outline_dialog()),
    window!("find", "Find and replace", crate::find::open),
    window!("all-triggers", "All triggers", crate::all_triggers::open),
    window!(
        "contrast-fix",
        "Hard-to-read colours",
        crate::contrast_fix::open
    ),
    window!("slide-size", "Slide size", |e| e.open_slide_size_dialog()),
    window!("alt-text", "Suggest alt text", |e| e.open_alt_text_dialog()),
    window!("translate", "Translate with AI", |e| {
        e.open_translate_dialog();
    }),
    window!("record-narration", "Record narration", |e| {
        e.open_record_narration();
    }),
    window!("speech", "Narration from text", |e| e.open_speech_dialog()),
    window!("narration-again", "Make narration again", |e| {
        e.open_all_narration_again();
    }),
    window!("document", "Course from document", |e| {
        e.open_document_dialog();
    }),
    window!("validation", "Check course", |e| {
        e.ui.show_validation_window = true;
    }),
    window!("error-history", "Error history", |e| {
        e.ui.error_history = vec!["Could not save the file.".to_owned()];
        e.ui.show_error_history_window = true;
    }),
    window!("pptx-report", "Import report", |e| {
        e.ui.pptx_import_report = Some("Imported 4 slides.".to_owned());
    }),
    window!("trigger-editor", "Trigger", open_trigger_editor),
    window!("layer-settings", "Layer", open_layer_settings_first),
    window!("why", "Why?", open_why_panel),
    window!("lms", "LMS", open_lms_panel),
    window!("test-course", "Publish course", open_test_course),
    window!("command-search", "layer", |e| {
        e.ui.command_search.open_fresh();
        e.ui.command_search.query = "layer".to_owned();
    }),
    window!("delete-scene", "Delete scene", |e| {
        let id = e.session.course.scenes.first().map(|s| s.id.clone());
        e.ui.pending_delete_scene = id;
    }),
    window!("focus-order", "Focus Order", |e| e.open_focus_order()),
    window!("check-accessibility", "Check course", |e| {
        e.refresh_audit_now();
        e.ui.check_tab = crate::status::CheckTab::Accessibility;
        e.ui.check_shown = true;
        e.ui.show_validation_window = true;
    }),
    window!("one-after-another", "One after another", |e| {
        select_whole_slide(e);
        crate::timeline_stagger::open_stagger_dialog(e);
    }),
    window!(
        "tutorials",
        "Your first slide",
        Editor::open_tutorials_picker
    ),
    window!("tutorial-first-slide", "Skip step", |e| {
        crate::tutorials::start_lesson(e, "first-slide");
    }),
    window!("tutorial-first-quiz", "Skip step", |e| {
        crate::tutorials::start_lesson(e, "first-quiz");
    }),
    window!("tutorial-publish", "Skip step", |e| {
        crate::tutorials::start_lesson(e, "publish-course");
    }),
    window!("tutorial-preview", "Skip step", |e| {
        crate::tutorials::start_lesson(e, "button-opens-layer");
        if let Some(active) = e.ui.tutorials.active.as_mut() {
            active.skipped.extend(0..4);
        }
        e.open_preview();
    }),
    window!("phone-view", "Phone view", |e| {
        crate::panels::open_at(e, crate::dock::Panel::Phone, None);
    }),
    window!("many-questions", "questions selected", |e| {
        select_question_slides(e);
        crate::panels::open_at(e, crate::dock::Panel::Question, None);
    }),
];

/// Select every object of the open slide.
fn select_whole_slide(editor: &mut Editor) {
    let ids: Vec<String> = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .map(|slide| slide.objects.iter().map(|o| o.id.clone()).collect())
        .unwrap_or_default();
    editor.selection.clear_objects();
    for id in ids {
        editor.selection.toggle(&id);
    }
}

/// Select every slide with a question.
fn select_question_slides(editor: &mut Editor) {
    let ids: Vec<String> = editor
        .session
        .course
        .scenes
        .iter()
        .flat_map(|scene| &scene.slides)
        .filter(|slide| slide.question.is_some())
        .map(|slide| slide.id.clone())
        .collect();
    let mut ids = ids.into_iter();
    if let Some(first) = ids.next() {
        editor.selection = crate::Selection::new(first);
    }
    for id in ids {
        editor.selection.toggle_slide(&id);
    }
}

/// The names `--window` accepts, in table order.
pub fn window_names() -> impl Iterator<Item = &'static str> {
    WINDOWS.iter().map(|w| w.name)
}

/// Look a window up by its `--window` name.
#[must_use]
pub fn window_spec(name: &str) -> Option<&'static WindowSpec> {
    WINDOWS.iter().find(|w| w.name == name)
}

/// Open the window called `name`. Returns false for an unknown name.
pub fn open_window(editor: &mut Editor, name: &str) -> bool {
    match window_spec(name) {
        Some(spec) => {
            (spec.open)(editor);
            true
        }
        None => false,
    }
}

/// Capture a headless editor UI snapshot for a course to an in-memory RGBA image.
///
/// Builds a headless [`Editor`] identical to the desktop UI, applies the requested
/// theme, selects the requested slide/object/tab, and rasterises the full window
/// without opening a display or requiring a GPU.
///
/// # Errors
/// Returns [`RenderError`] if rasterisation fails or dimensions are invalid.
pub fn snapshot_editor(
    course: Course,
    media: Vec<(String, Arc<[u8]>)>,
    mode: ThemeMode,
    size: (u32, u32),
    ppp: f32,
    select: SnapshotSelect,
) -> Result<RgbaImage, RenderError> {
    snapshot_editor_with_provider(course, media, mode, size, ppp, select, None)
}

/// Like [`snapshot_editor`], with an installed-font provider (desktop only)
/// handed to the editor, so text no bundled or course font draws shows as
/// it does in the desktop editor (M104 s10).
///
/// # Errors
/// As [`snapshot_editor`].
#[allow(clippy::too_many_arguments)]
pub fn snapshot_editor_with_provider(
    course: Course,
    media: Vec<(String, Arc<[u8]>)>,
    mode: ThemeMode,
    size: (u32, u32),
    ppp: f32,
    select: SnapshotSelect,
    provider: Option<Arc<dyn coursecraft_render::SystemFontProvider>>,
) -> Result<RgbaImage, RenderError> {
    let mut editor = Editor::new(course);
    // A still picture shows every image: none may be on its way.
    editor.media_library.thumbs.set_blocking(true);
    editor.set_system_font_provider(provider);
    editor.media.set_all(media);
    // `Editor::new` validated before the media arrived; check again so the status bar does
    // not count every media file as missing.
    editor.refresh_validate_only();
    select.apply(&mut editor);

    render_ui(
        size.0,
        size.1,
        ppp,
        |ctx| {
            apply_style(ctx, mode);
            let mut style = (*ctx.global_style()).clone();
            style.animation_time = 0.0;
            ctx.set_global_style(style);
        },
        |ctx| {
            ctx.root_ui(|ui| {
                let _ = editor.show(ui);
            });
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_render::Palette;

    const HELLO_JSON: &str = include_str!("../../../examples/hello-course/course.json");

    #[test]
    fn a_snapshot_can_be_taken_in_another_language() {
        let shot = |language: Option<&str>| {
            snapshot_editor(
                Course::from_json(HELLO_JSON).expect("valid course"),
                Vec::new(),
                ThemeMode::Light,
                (1440, 900),
                1.0,
                SnapshotSelect {
                    language: language.map(str::to_owned),
                    ..SnapshotSelect::default()
                },
            )
            .expect("snapshot")
            .pixels
        };
        assert!(shot(Some("ar")) != shot(None), "the interface changes");
    }

    #[test]
    fn test_snapshot_editor_dark_and_light() {
        let course = Course::from_json(HELLO_JSON).expect("valid course");

        // 1. Snapshot in Dark mode
        let dark_img = snapshot_editor(
            course.clone(),
            Vec::new(),
            ThemeMode::Dark,
            (1440, 900),
            1.0,
            SnapshotSelect::default(),
        )
        .expect("dark snapshot");
        assert_eq!(dark_img.width, 1440);
        assert_eq!(dark_img.height, 900);

        // A pixel at top-left inside the menu row equals Palette.panel (±2)
        let dark_pal = Palette::dark();
        let pixel_idx = (14 * 1440 + 2) * 4;
        let r = dark_img.pixels[pixel_idx];
        let g = dark_img.pixels[pixel_idx + 1];
        let b = dark_img.pixels[pixel_idx + 2];
        assert!(
            (r as i32 - dark_pal.panel.r() as i32).abs() <= 2,
            "dark r: {r} vs {}",
            dark_pal.panel.r()
        );
        assert!(
            (g as i32 - dark_pal.panel.g() as i32).abs() <= 2,
            "dark g: {g} vs {}",
            dark_pal.panel.g()
        );
        assert!(
            (b as i32 - dark_pal.panel.b() as i32).abs() <= 2,
            "dark b: {b} vs {}",
            dark_pal.panel.b()
        );

        // 2. Snapshot in Light mode
        let light_img = snapshot_editor(
            course.clone(),
            Vec::new(),
            ThemeMode::Light,
            (1440, 900),
            1.0,
            SnapshotSelect::default(),
        )
        .expect("light snapshot");
        assert_eq!(light_img.width, 1440);
        assert_eq!(light_img.height, 900);

        let light_pal = Palette::light();
        let pixel_idx = (14 * 1440 + 2) * 4;
        let r = light_img.pixels[pixel_idx];
        let g = light_img.pixels[pixel_idx + 1];
        let b = light_img.pixels[pixel_idx + 2];
        assert!(
            (r as i32 - light_pal.panel.r() as i32).abs() <= 2,
            "light r: {r} vs {}",
            light_pal.panel.r()
        );
        assert!(
            (g as i32 - light_pal.panel.g() as i32).abs() <= 2,
            "light g: {g} vs {}",
            light_pal.panel.g()
        );
        assert!(
            (b as i32 - light_pal.panel.b() as i32).abs() <= 2,
            "light b: {b} vs {}",
            light_pal.panel.b()
        );

        // 3. The slide area contains the slide background colour (white #FFFFFF for default theme)
        let has_slide_bg = (200..600).any(|y| {
            (400..900).any(|x| {
                let idx = (y * 1440 + x) * 4;
                dark_img.pixels[idx] == 255
                    && dark_img.pixels[idx + 1] == 255
                    && dark_img.pixels[idx + 2] == 255
            })
        });
        assert!(
            has_slide_bg,
            "slide area must contain slide background colour"
        );

        // 4. Snapshot with object title
        let select_obj = SnapshotSelect {
            slide: Some("s-intro".to_string()),
            object: Some("title".to_string()),
            ..Default::default()
        };
        let obj_img = snapshot_editor(
            course,
            Vec::new(),
            ThemeMode::Dark,
            (1440, 900),
            1.0,
            select_obj,
        )
        .expect("object snapshot");
        assert_eq!(obj_img.width, 1440);
        assert_eq!(obj_img.height, 900);
    }

    #[test]
    fn test_popover_and_shortcuts_are_fully_opaque() {
        let course = Course::from_json(HELLO_JSON).expect("valid course");
        let dark_pal = Palette::dark();

        // Shortcuts dialog snapshot
        let shortcuts_img = snapshot_editor(
            course.clone(),
            Vec::new(),
            ThemeMode::Dark,
            (1440, 900),
            1.0,
            SnapshotSelect {
                shortcuts: true,
                ..Default::default()
            },
        )
        .expect("shortcuts snapshot");

        // The shortcuts dialog card is centered at 720, 450.
        // A point inside the dialog background (e.g. 720, 240) should have dark_pal.raised color.
        let idx = (240 * 1440 + 720) * 4;
        let r = shortcuts_img.pixels[idx];
        let g = shortcuts_img.pixels[idx + 1];
        let b = shortcuts_img.pixels[idx + 2];
        assert!(
            (r as i32 - dark_pal.raised.r() as i32).abs() <= 2,
            "shortcuts dialog background must be opaque raised fill: got ({r}, {g}, {b}) vs {:?}",
            dark_pal.raised
        );

        // Coach mark 1 snapshot
        let coach_img = snapshot_editor(
            course,
            Vec::new(),
            ThemeMode::Dark,
            (1440, 900),
            1.0,
            SnapshotSelect {
                coach_mark: Some(1),
                ..Default::default()
            },
        )
        .expect("coach snapshot");

        // Coach mark 1 sits right of the slides panel, under the ribbon and the
        // view tabs (about (236, 240)), so inside it at (300, 300) should be
        // dark_pal.raised.
        let idx = (300 * 1440 + 300) * 4;
        let r = coach_img.pixels[idx];
        let g = coach_img.pixels[idx + 1];
        let b = coach_img.pixels[idx + 2];
        assert!(
            (r as i32 - dark_pal.raised.r() as i32).abs() <= 2,
            "coach mark background must be opaque raised fill: got ({r}, {g}, {b}) vs {:?}",
            dark_pal.raised
        );
    }
}
