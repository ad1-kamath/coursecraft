//! The File page (docs/ui/ribbon.md › File): a full-window page opened from the
//! ribbon's File tab, in place of the menu bar's File menu.
//!
//! A column of entries on the left: some act at once (Save, Publish…), others
//! (Recent, Import, Export, Translation, Fonts) show their choices on the right.
//! Every action closes the page; Esc and Back return to the editor.
//!
//! It is also the page CourseCraft opens on (the welcome screen): its Start
//! section is the start page (`welcome::start_content`), and until a course is
//! open the entries that need one are left out.

use coursecraft_render::Icon;
use egui::{Button, Layout, RichText, Ui, vec2};

use crate::{Editor, EditorRequest, ReviewFormat};

/// The entry whose choices fill the right side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FileSection {
    /// New, open, templates, examples and recent courses (the start page).
    #[default]
    Start,
    Recent,
    Import,
    Export,
    Translation,
    Fonts,
}

impl FileSection {
    fn label(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::Recent => "Recent",
            Self::Import => "Import",
            Self::Export => "Export",
            Self::Translation => "Translation",
            Self::Fonts => "Fonts",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Start => Icon::House,
            Self::Recent => Icon::Clock,
            Self::Import => Icon::ArrowSquareOut,
            Self::Export => Icon::Export,
            Self::Translation => Icon::BookOpen,
            Self::Fonts => Icon::TextAa,
        }
    }
}

/// Whether the page is open, and which section it shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FilePage {
    pub open: bool,
    pub section: FileSection,
}

/// Width of the left column.
const COLUMN_W: f32 = 240.0;

/// What a click on the page asks for, run once the page is drawn.
enum Pick {
    Request(EditorRequest),
    Run(fn(&mut Editor)),
    Back,
}

/// Open the page (the File tab).
pub fn open(editor: &mut Editor) {
    editor.flush_pending_edits();
    crate::design_gallery::close(editor, None);
    editor.ui.insert_slide_dialog.open = false;
    editor.ui.command_search.close();
    editor.ui.file_page.open = true;
}

/// The welcome screen is up and no course has been opened or made yet.
fn no_course(editor: &Editor) -> bool {
    editor.ui.show_welcome && !editor.ui.has_loaded_course
}

/// The requests that load a course: on the welcome screen they close it.
fn loads_course(request: &EditorRequest) -> bool {
    matches!(
        request,
        EditorRequest::New
            | EditorRequest::Close
            | EditorRequest::Open
            | EditorRequest::OpenFolder
            | EditorRequest::OpenRecent(_)
            | EditorRequest::PickPptx
            | EditorRequest::PickScorm
    )
}

/// Esc acts as Back: it closes the File page, and the start page when a course is
/// open behind it. A menu, a popup or a dialog that is open takes the Esc first.
/// Returns whether the page was left.
pub fn esc_back(editor: &mut Editor, ctx: &egui::Context) -> bool {
    let can_go_back = if editor.ui.show_welcome {
        editor.ui.has_loaded_course
    } else {
        editor.ui.file_page.open
    };
    if !can_go_back || egui::Popup::is_any_open(ctx) || editor.modal_dialog_open() {
        return false;
    }
    if !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        return false;
    }
    editor.ui.file_page.open = false;
    editor.ui.show_welcome = false;
    true
}

/// Check Course: run the check and show its problems.
fn check_course(editor: &mut Editor) {
    editor.refresh_validation();
    editor.ui.show_validation_window = true;
}

/// Draw the page over the editor's work area.
pub fn show(editor: &mut Editor, ui: &mut Ui, requests: &mut Vec<EditorRequest>) {
    let welcome = editor.ui.show_welcome;
    // Esc goes back to the editor; on the welcome screen with no course there is none.
    if esc_back(editor, ui.ctx()) {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let rtl = crate::i18n::is_rtl();
    let rect = ui.available_rect_before_wrap();
    let (column, detail_outer) = if rtl {
        let col_min_x = (rect.max.x - COLUMN_W).max(rect.min.x);
        (
            egui::Rect::from_min_max(egui::pos2(col_min_x, rect.min.y), rect.max),
            egui::Rect::from_min_max(rect.min, egui::pos2(col_min_x, rect.max.y)),
        )
    } else {
        let col = egui::Rect::from_min_size(rect.min, vec2(COLUMN_W, rect.height()));
        (
            col,
            egui::Rect::from_min_max(egui::pos2(col.max.x, rect.min.y), rect.max),
        )
    };
    ui.painter().rect_filled(column, 0.0, p.accent);
    ui.painter().rect_filled(detail_outer, 0.0, p.app);

    let mut pick: Option<Pick> = None;
    let mut column_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(column.shrink2(vec2(10.0, 12.0)))
            .layout(Layout::top_down_justified(crate::i18n::start_align())),
    );
    egui::ScrollArea::vertical()
        .id_salt("file_page_column")
        .show(&mut column_ui, |ui| {
            column_entries(editor, ui, ON_ACCENT, &mut pick);
        });

    let detail = detail_outer.shrink2(vec2(32.0, 24.0));
    let mut detail_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(detail)
            .layout(Layout::top_down(crate::i18n::start_align())),
    );
    let asked = requests.len();
    egui::ScrollArea::vertical()
        .id_salt("file_page_detail")
        .show(&mut detail_ui, |ui| {
            section_detail(editor, ui, &mut pick, requests);
        });
    ui.allocate_rect(rect, egui::Sense::hover());
    // The start page acts by itself (a new course, an example, a template). A request
    // that loads a course keeps the page open: the page closes when the course has
    // really loaded, so a cancelled file dialog leaves it where it was.
    if requests.len() > asked && !requests[asked..].iter().any(loads_course) {
        editor.ui.file_page.open = false;
        // Anything but a load leaves the start page for the editor (a dialog it opens
        // is drawn there), as long as there is a course to go back to.
        if welcome && editor.ui.has_loaded_course {
            editor.ui.show_welcome = false;
        }
    }

    if let Some(pick) = pick {
        let loads = matches!(&pick, Pick::Request(r) if loads_course(r));
        if !loads {
            editor.ui.file_page.open = false;
            // Course Info, Version History and the like need the editor: leave the
            // start page first, then open the dialog.
            if welcome && (matches!(pick, Pick::Back) || editor.ui.has_loaded_course) {
                editor.ui.show_welcome = false;
            }
        }
        match pick {
            Pick::Request(r) => requests.push(r),
            Pick::Run(f) => f(editor),
            Pick::Back => {}
        }
    }
}

pub(crate) fn desktop_only_enabled(file_ops_available: bool, is_wasm: bool) -> bool {
    file_ops_available && !is_wasm
}

pub(crate) fn desktop_file_ops(editor: &Editor) -> bool {
    desktop_only_enabled(editor.file_ops_available, cfg!(target_arch = "wasm32"))
}

/// Text on the accent column and the File tab.
pub const ON_ACCENT: egui::Color32 = egui::Color32::WHITE;

/// One entry of the left column: icon and name, left-aligned, white on the accent.
fn entry(
    ui: &mut Ui,
    ink: egui::Color32,
    icon: Icon,
    label: &str,
    selected: bool,
) -> egui::Response {
    let label = tl!(label);
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), 30.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let enabled = ui.is_enabled();
    let ink = if enabled {
        ink
    } else {
        ink.gamma_multiply(0.58)
    };
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    if pressed || selected || hovered {
        let alpha = if pressed {
            0.32
        } else if selected && hovered {
            0.28
        } else if selected {
            0.22
        } else {
            0.12
        };
        ui.painter()
            .rect_filled(rect, 4.0, egui::Color32::WHITE.gamma_multiply(alpha));
    }
    let rtl = crate::i18n::is_rtl();
    if selected {
        let bar_x = if rtl { rect.max.x - 2.0 } else { rect.min.x };
        ui.painter().rect_filled(
            egui::Rect::from_min_size(egui::pos2(bar_x, rect.min.y), vec2(2.0, rect.height())),
            0.0,
            ON_ACCENT,
        );
    }
    let painter = ui.painter_at(rect);
    let text_max_w = (rect.width() - 40.0 - 10.0).max(12.0);
    let font_id = egui::FontId::proportional(14.0);
    let line_height = coursecraft_render::ui_line_height(ui.ctx(), font_id.size);
    let mut job = egui::text::LayoutJob::single_section(
        label.to_owned(),
        egui::TextFormat {
            font_id,
            color: ink,
            line_height,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(text_max_w);
    let galley = painter.layout_job(job);
    let elided = galley.elided;
    if rtl {
        painter.text(
            rect.right_center() - vec2(12.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            icon.codepoint().to_string(),
            egui::FontId::new(16.0, egui::FontFamily::Name("phosphor".into())),
            ink,
        );
        let text_pos = egui::pos2(
            rect.right() - 40.0 - galley.size().x,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, ink);
    } else {
        painter.text(
            rect.left_center() + vec2(12.0, 0.0),
            egui::Align2::LEFT_CENTER,
            icon.codepoint().to_string(),
            egui::FontId::new(16.0, egui::FontFamily::Name("phosphor".into())),
            ink,
        );
        let text_pos = egui::pos2(rect.left() + 40.0, rect.center().y - galley.size().y * 0.5);
        painter.galley(text_pos, galley, ink);
    }
    // On the accent column the ring is white, like the entry text.
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            4.0,
            egui::Stroke::new(2.0, ON_ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    let resp = if elided {
        resp.on_hover_text(label)
    } else {
        resp
    };
    crate::widgets::with_pointer(resp, ui.is_enabled())
}

/// A thin line between two groups of entries.
fn group_gap(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), egui::Sense::hover());
    ui.painter().hline(
        rect.x_range().shrink(12.0),
        rect.center().y,
        egui::Stroke::new(1.0, ON_ACCENT.gamma_multiply(0.22)),
    );
}

fn section_entry(editor: &mut Editor, ui: &mut Ui, ink: egui::Color32, section: FileSection) {
    let selected = editor.ui.file_page.section == section;
    if entry(ui, ink, section.icon(), section.label(), selected).clicked() {
        editor.ui.file_page.section = section;
    }
}

/// The left column. Without a course it holds only what starts or opens one, the
/// preferences and Quit.
fn column_entries(editor: &mut Editor, ui: &mut Ui, ink: egui::Color32, pick: &mut Option<Pick>) {
    let has_course = !no_course(editor);
    let file_ops = editor.file_ops_available;
    let desktop = desktop_file_ops(editor);
    let disabled = tl!(crate::menu::FILE_OPS_DISABLED_MSG);
    ui.spacing_mut().item_spacing.y = 2.0;
    if !has_course
        && matches!(
            editor.ui.file_page.section,
            FileSection::Export | FileSection::Translation | FileSection::Fonts
        )
    {
        editor.ui.file_page.section = FileSection::Start;
    }

    let mut act = |ui: &mut Ui, icon: Icon, label: &str, enabled: bool, why: &str, what: Pick| {
        let resp = ui
            .add_enabled_ui(enabled, |ui| entry(ui, ink, icon, label, false))
            .inner
            .on_disabled_hover_text(why);
        if resp.clicked() {
            *pick = Some(what);
        }
    };
    if has_course {
        let back = if editor.ui.show_welcome {
            "Back to course"
        } else {
            "Back"
        };
        act(
            ui,
            crate::i18n::mirror_icon(Icon::ArrowLeft),
            back,
            true,
            "",
            Pick::Back,
        );
        group_gap(ui);
    }

    section_entry(editor, ui, ink, FileSection::Start);
    act(
        ui,
        Icon::FilePlus,
        "New",
        true,
        "",
        Pick::Request(EditorRequest::New),
    );
    act(
        ui,
        Icon::FolderOpen,
        "Open…",
        file_ops,
        disabled,
        Pick::Request(EditorRequest::Open),
    );
    act(
        ui,
        Icon::FolderOpen,
        "Open Folder…",
        desktop,
        disabled,
        Pick::Request(EditorRequest::OpenFolder),
    );
    section_entry(editor, ui, ink, FileSection::Recent);

    if has_course {
        group_gap(ui);
        act(
            ui,
            Icon::FloppyDisk,
            "Save",
            file_ops,
            disabled,
            Pick::Request(EditorRequest::Save),
        );
        act(
            ui,
            Icon::FloppyDisk,
            "Save As…",
            file_ops,
            disabled,
            Pick::Request(EditorRequest::SaveAs),
        );
        act(
            ui,
            Icon::Stack,
            "Save As Project Folder…",
            desktop,
            disabled,
            Pick::Request(EditorRequest::SaveAsFolder),
        );
        let template_ok = editor
            .session
            .course
            .play_slide(&editor.selection.slide)
            .is_some();
        act(
            ui,
            Icon::Layout,
            "Save Slide as Template",
            template_ok,
            tl!("Select a slide first"),
            Pick::Run(save_template),
        );
        let history_why = if desktop {
            tl!("Save the course first to start its history.")
        } else {
            disabled
        };
        act(
            ui,
            Icon::ArrowCounterClockwise,
            "Version History…",
            desktop && editor.ui.versions.has_file,
            history_why,
            Pick::Request(EditorRequest::ShowVersionHistory),
        );
    }

    group_gap(ui);
    section_entry(editor, ui, ink, FileSection::Import);
    if has_course {
        section_entry(editor, ui, ink, FileSection::Export);
        section_entry(editor, ui, ink, FileSection::Translation);
        section_entry(editor, ui, ink, FileSection::Fonts);
        act(
            ui,
            Icon::UploadSimple,
            "Publish…",
            file_ops,
            disabled,
            Pick::Run(Editor::open_publish_dialog),
        );
        group_gap(ui);
        act(
            ui,
            Icon::Info,
            "Course Info…",
            true,
            "",
            Pick::Run(|e| {
                e.open_course_info(crate::course_settings::CourseSettingsTab::General);
            }),
        );
        act(
            ui,
            Icon::ListChecks,
            "Check Course",
            true,
            "",
            Pick::Run(check_course),
        );
    }
    act(
        ui,
        Icon::Gear,
        "Preferences…",
        true,
        "",
        Pick::Run(Editor::open_preferences),
    );
    group_gap(ui);
    if has_course {
        act(
            ui,
            Icon::X,
            "Close",
            desktop,
            disabled,
            Pick::Request(EditorRequest::Close),
        );
    }
    act(
        ui,
        Icon::XCircle,
        "Quit",
        desktop,
        disabled,
        Pick::Request(EditorRequest::Quit),
    );
}

fn save_template(editor: &mut Editor) {
    let slide = editor.selection.slide.clone();
    editor.run("template.save", serde_json::json!({ "slide": slide }));
}

/// A choice on the right side: a wide button with a line of help.
fn choice(ui: &mut Ui, label: &str, help: &str, enabled: bool, why: &str) -> bool {
    let (label, help) = (tl!(label), tl!(help));
    choice_text(ui, label, help, enabled, why)
}

/// [`choice`] for text that is not interface text: a file name and its path. They never go
/// through the lookup (a file called `Save` stays `Save`), and read left to right (`N106`).
fn choice_text(ui: &mut Ui, label: &str, help: &str, enabled: bool, why: &str) -> bool {
    let resp = ui
        .add_enabled(
            enabled,
            Button::new(RichText::new(label).size(15.0)).min_size(vec2(320.0, 34.0)),
        )
        .on_disabled_hover_text(why);
    if !help.is_empty() {
        ui.label(coursecraft_render::small(help));
    }
    ui.add_space(8.0);
    resp.clicked()
}

fn section_detail(
    editor: &mut Editor,
    ui: &mut Ui,
    pick: &mut Option<Pick>,
    requests: &mut Vec<EditorRequest>,
) {
    let section = editor.ui.file_page.section;
    if section == FileSection::Start {
        // Clear of the scroll bar at the right edge.
        ui.set_max_width((ui.available_width() - 14.0).clamp(200.0, 1400.0));
        crate::welcome::start_content(editor, ui, requests, false);
        return;
    }
    ui.label(coursecraft_render::heading(tl!(section.label())));
    ui.add_space(12.0);
    let desktop = desktop_file_ops(editor);
    let disabled = tl!(crate::menu::FILE_OPS_DISABLED_MSG);
    match section {
        FileSection::Start => {}
        FileSection::Recent => {
            if !desktop {
                ui.label(disabled);
            } else if editor.recent_files.is_empty() {
                ui.label(tl!("No recent courses yet."));
            }
            if desktop {
                for (idx, full_path) in editor.recent_files.iter().enumerate() {
                    let name = std::path::Path::new(full_path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(full_path);
                    let preview = editor
                        .recent_previews
                        .iter()
                        .find(|(path, _)| path == full_path)
                        .map(|(_, preview)| preview);
                    let clicked = ui
                        .horizontal_top(|ui| {
                            let (thumb, _) =
                                ui.allocate_exact_size(vec2(96.0, 54.0), egui::Sense::hover());
                            crate::welcome::paint_recent_thumbnail(ui, preview, thumb);
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                choice_text(
                                    ui,
                                    &craft_i18n::ltr(name),
                                    &craft_i18n::ltr(full_path),
                                    true,
                                    "",
                                )
                            })
                            .inner
                        })
                        .inner;
                    if clicked {
                        *pick = Some(Pick::Request(EditorRequest::OpenRecent(idx)));
                    }
                }
            }
            ui.add_space(8.0);
            if choice(
                ui,
                "Browse for more…",
                "",
                editor.file_ops_available,
                disabled,
            ) {
                *pick = Some(Pick::Request(EditorRequest::Open));
            }
        }
        FileSection::Import => {
            if choice(ui, "PowerPoint…", "Slides from a .pptx file.", true, "") {
                *pick = Some(Pick::Request(EditorRequest::PickPptx));
            }
            if choice(
                ui,
                "SCORM Package…",
                "A course from a SCORM 1.2 or 2004 .zip package.",
                true,
                "",
            ) {
                *pick = Some(Pick::Request(EditorRequest::PickScorm));
            }
            // These two add to a course.
            let has_course = !no_course(editor);
            if has_course
                && choice(
                    ui,
                    "Questions from CSV…",
                    "Question slides from a spreadsheet.",
                    desktop,
                    disabled,
                )
            {
                *pick = Some(Pick::Request(EditorRequest::ImportQuestionsCsv));
            }
            if has_course
                && choice(
                    ui,
                    "Import feedback…",
                    "Review comments from one or more CSV files.",
                    desktop,
                    disabled,
                )
            {
                *pick = Some(Pick::Request(EditorRequest::ImportFeedbackCsv));
            }
            if choice(
                ui,
                "Course from Document…",
                "Slides from a text or Markdown document.",
                true,
                "",
            ) {
                *pick = Some(Pick::Run(Editor::open_document_dialog));
            }
            if choice(
                ui,
                "Outline…",
                "Scenes and slides from an outline.",
                true,
                "",
            ) {
                *pick = Some(Pick::Run(Editor::open_outline_dialog));
            }
        }
        FileSection::Export => {
            if choice(
                ui,
                "Video (MP4)…",
                "The course as a video.",
                desktop,
                disabled,
            ) {
                *pick = Some(Pick::Run(Editor::open_export_dialog));
            }
            if choice(
                ui,
                "PDF for review…",
                "Every slide with its notes.",
                desktop,
                disabled,
            ) {
                *pick = Some(Pick::Run(|e| e.open_export_review(ReviewFormat::Pdf)));
            }
            if choice(
                ui,
                "Word for review…",
                "Every slide with its notes.",
                desktop,
                disabled,
            ) {
                *pick = Some(Pick::Run(|e| e.open_export_review(ReviewFormat::Word)));
            }
        }
        FileSection::Translation => {
            if choice(
                ui,
                "Export Translation…",
                "The course text as XLIFF for a translator.",
                desktop,
                disabled,
            ) {
                *pick = Some(Pick::Run(|e| e.ui.show_export_translation = true));
            }
            if choice(
                ui,
                "Import Translation…",
                "Put a translated XLIFF file back.",
                desktop,
                disabled,
            ) {
                *pick = Some(Pick::Request(EditorRequest::ImportTranslation));
            }
            if choice(
                ui,
                "Translate with AI…",
                "Through your AI settings.",
                true,
                "",
            ) {
                *pick = Some(Pick::Run(Editor::open_translate_dialog));
            }
        }
        FileSection::Fonts => {
            if choice(
                ui,
                "Add Font…",
                "Embed a font file in the course.",
                true,
                "",
            ) {
                *pick = Some(Pick::Request(EditorRequest::PickFonts));
            }
            if choice(
                ui,
                "Manage Fonts…",
                "The course's embedded fonts.",
                true,
                "",
            ) {
                *pick = Some(Pick::Run(|e| e.ui.show_fonts_window = true));
            }
        }
    }
}
