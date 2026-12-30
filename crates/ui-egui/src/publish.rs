//! The Publish dialog: standard picker, pre-flight checks and publish results.

use crate::dialog::{Action, Actions, Category, Dialog, DialogUi, Form, section};
use coursecraft_course::{
    ChromeMode, Course, ExternalLrsSettings, LmsStatus, PlayerLayout, PublishScope, PublishSettings,
};
use coursecraft_engine::autopilot::{AutopilotOptions, AutopilotReport, AutopilotRunner};
use coursecraft_engine::pretend_lms::LmsTestStandard;
use coursecraft_render::{Icon, SIZE_BODY, SPACE_MD, SPACE_SM, palette, small};
use egui::RichText;

use crate::{Editor, EditorRequest};

#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{Receiver, TryRecvError};

/// Active Course Autopilot runner handle held on [`Editor`] so [`PublishState`]
/// stays `Clone + PartialEq`.
pub(crate) struct AutopilotJob {
    #[cfg(not(target_arch = "wasm32"))]
    rx: Receiver<Result<AutopilotReport, String>>,
    #[cfg(not(target_arch = "wasm32"))]
    cancel: Arc<AtomicBool>,
    #[cfg(target_arch = "wasm32")]
    runner: Option<AutopilotRunner>,
    #[cfg(target_arch = "wasm32")]
    init_error: Option<String>,
}

impl AutopilotJob {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn start(course: Course, opts: AutopilotOptions, ctx: egui::Context) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_thread = Arc::clone(&cancel);
        std::thread::spawn(move || {
            let mut runner = match AutopilotRunner::new(course, opts) {
                Ok(runner) => runner,
                Err(err) => {
                    let _ = tx.send(Err(err));
                    ctx.request_repaint();
                    return;
                }
            };
            while !cancel_thread.load(Ordering::Relaxed) {
                if runner.step_chunk(50) {
                    let _ = tx.send(Ok(runner.into_report()));
                    ctx.request_repaint();
                    return;
                }
            }
        });
        Self { rx, cancel }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn start(course: Course, opts: AutopilotOptions, _ctx: egui::Context) -> Self {
        match AutopilotRunner::new(course, opts) {
            Ok(runner) => Self {
                runner: Some(runner),
                init_error: None,
            },
            Err(err) => Self {
                runner: None,
                init_error: Some(err),
            },
        }
    }

    pub(crate) fn poll(&mut self) -> Option<Result<AutopilotReport, String>> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            match self.rx.try_recv() {
                Ok(res) => Some(res),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    Some(Err(tl!("Course test stopped unexpectedly.").to_owned()))
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(err) = self.init_error.take() {
                return Some(Err(err));
            }
            let runner = self.runner.as_mut()?;
            if runner.step_chunk(50) {
                let finished = self.runner.take()?;
                return Some(Ok(finished.into_report()));
            }
            None
        }
    }

    pub(crate) fn cancel(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.cancel.store(true, Ordering::Relaxed);
        #[cfg(target_arch = "wasm32")]
        {
            self.runner = None;
            self.init_error = None;
        }
    }
}

impl Drop for AutopilotJob {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// The package standards an author can pick, without pulling the
/// publishing crate into the UI layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PublishStandard {
    /// SCORM 1.2, the safe default.
    #[default]
    Scorm12,
    /// SCORM 2004 4th edition.
    Scorm2004,
    /// cmi5, which uses xAPI.
    Cmi5,
    /// Plain xAPI (Tin Can).
    Xapi,
    /// LTI 1.3, for the CourseCraft LTI server.
    Lti,
    /// Offline reviewer copy with comments.
    Review,
    /// Standalone web hosting with no LMS.
    Web,
    /// Common Cartridge: pages and quizzes the LMS holds itself, without the player.
    Cartridge,
}

impl PublishStandard {
    /// Every standard, in the order shown in the dialog.
    pub const ALL: [Self; 8] = [
        Self::Review,
        Self::Scorm12,
        Self::Scorm2004,
        Self::Cmi5,
        Self::Xapi,
        Self::Lti,
        Self::Web,
        Self::Cartridge,
    ];

    /// LMS standards shown inside the LMS destination tab.
    pub const LMS: [Self; 6] = [
        Self::Scorm12,
        Self::Scorm2004,
        Self::Cmi5,
        Self::Xapi,
        Self::Lti,
        Self::Cartridge,
    ];

    /// Learner-facing name for the standard picker.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Scorm12 => "SCORM 1.2",
            Self::Scorm2004 => tl!("SCORM 2004 (4th edition)"),
            Self::Cmi5 => "cmi5",
            Self::Xapi => tl!("xAPI (Tin Can)"),
            Self::Lti => tl!("LTI 1.3 (for the CourseCraft LTI server)"),
            Self::Review => tl!("For review"),
            Self::Web => tl!("Web (any website, no LMS)"),
            Self::Cartridge => tl!("Common Cartridge (pages and quizzes)"),
        }
    }

    /// One line of plain help beneath the name.
    #[must_use]
    pub fn help(self) -> &'static str {
        match self {
            Self::Scorm12 => tl!("Works in almost every LMS. Choose this if you're not sure."),
            Self::Scorm2004 => tl!("For an LMS that asks for SCORM 2004."),
            Self::Cmi5 => tl!("A modern standard using xAPI. Your LMS must support cmi5."),
            Self::Xapi => tl!("Sends results to a Learning Record Store."),
            Self::Lti => {
                tl!("Launch from an LTI 1.3 platform through your own CourseCraft LTI server.")
            }
            Self::Review => {
                tl!("Share review.html for offline comments. Earlier comments are included.")
            }
            Self::Web => {
                tl!("Upload the folder to any web server. Results are not reported to an LMS.")
            }
            Self::Cartridge => tl!(
                "The LMS turns scenes into modules, slides into pages and questions into its own quizzes. The course isn't played as slides."
            ),
        }
    }

    /// Short, filename-safe standard name used in the default zip name.
    #[must_use]
    pub fn file_stem(self) -> &'static str {
        match self {
            Self::Scorm12 => "scorm12",
            Self::Scorm2004 => "scorm2004",
            Self::Cmi5 => "cmi5",
            Self::Xapi => "xapi",
            Self::Lti => "lti",
            Self::Review => "review",
            Self::Web => "web",
            Self::Cartridge => "cartridge",
        }
    }

    /// Parse a standard from its [`Self::file_stem`].
    #[must_use]
    pub fn from_stem(stem: &str) -> Option<Self> {
        match stem {
            "scorm12" => Some(Self::Scorm12),
            "scorm2004" => Some(Self::Scorm2004),
            "cmi5" => Some(Self::Cmi5),
            "xapi" => Some(Self::Xapi),
            "lti" => Some(Self::Lti),
            "review" => Some(Self::Review),
            "web" => Some(Self::Web),
            "cartridge" => Some(Self::Cartridge),
            _ => None,
        }
    }

    /// Help shown under a successful publish.
    #[must_use]
    pub fn upload_help(self) -> &'static str {
        match self {
            Self::Xapi => {
                "Upload this zip to your LMS, or host it and launch it with your LRS details."
            }
            Self::Lti => {
                "Publish this folder to the CourseCraft LTI server, then launch it from your platform."
            }
            Self::Review => {
                tl!("Unzip the review copy and keep the media folder beside review.html.")
            }
            Self::Web => {
                "Unzip and upload the folder to any web server. Results are not reported to an LMS."
            }
            Self::Cartridge => {
                tl!("Import this file into a course in your LMS, as a Common Cartridge.")
            }
            Self::Scorm12 | Self::Scorm2004 | Self::Cmi5 => {
                "Upload this zip to your LMS as a new course."
            }
        }
    }
}

/// Output destination chosen in the Publish dialog's left list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PublishDestination {
    /// Offline reviewer copy with comments.
    Review,
    /// Standalone web hosting with no LMS.
    Web,
    /// Video (MP4) export.
    Video,
    /// Word (.docx) review document export.
    Word,
    /// PDF review document export.
    Pdf,
    /// LMS package (SCORM 1.2, SCORM 2004, cmi5, xAPI, LTI 1.3).
    #[default]
    Lms,
}

impl PublishDestination {
    /// Output destinations in display order.
    pub const ALL: [Self; 6] = [
        Self::Review,
        Self::Web,
        Self::Video,
        Self::Word,
        Self::Pdf,
        Self::Lms,
    ];

    /// Localized label shown in the left list.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Review => tl!("For review"),
            Self::Web => tl!("Web"),
            Self::Video => tl!("Video (MP4)"),
            Self::Word => tl!("Word (.docx)"),
            Self::Pdf => tl!("PDF"),
            Self::Lms => tl!("LMS"),
        }
    }

    /// Icon shown beside the label in the left list.
    #[must_use]
    pub fn icon(self) -> Icon {
        match self {
            Self::Review => Icon::Notepad,
            Self::Web => Icon::Monitor,
            Self::Video => Icon::FilmStrip,
            Self::Word => Icon::Article,
            Self::Pdf => Icon::Notepad,
            Self::Lms => Icon::GraduationCap,
        }
    }
}

/// What the Publish dialog is showing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PublishPhase {
    /// Ready for the author to choose a standard and publish.
    #[default]
    Idle,
    /// A background publish is running; the dialog cannot be closed.
    Busy,
    /// The package was written.
    Success {
        /// File name shown to the author.
        file_name: String,
        /// Size in bytes.
        bytes: u64,
    },
    /// The publish failed and the author can try again.
    Failed {
        /// Plain sentence explaining the problem.
        message: String,
    },
    /// The author cancelled the publish; nothing was written. Not an error.
    Cancelled,
}

/// What a running publish is doing, shown above its progress bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PublishStep {
    /// Checking media and reading files.
    #[default]
    Preparing,
    /// Re-encoding media at the course's output quality.
    Encoding,
    /// Writing the package.
    Writing,
}

impl PublishStep {
    fn label(self) -> &'static str {
        match self {
            Self::Preparing => tl!("Preparing…"),
            Self::Encoding => tl!("Re-encoding media…"),
            Self::Writing => tl!("Writing package…"),
        }
    }
}

/// Detailed progress of a running publish: one report from the app's publish job.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PublishProgressInfo {
    /// The whole publish, `0.0..=1.0`.
    pub fraction: f32,
    /// What the publish is doing.
    pub step: PublishStep,
    /// Files finished in this step.
    pub done_files: usize,
    /// Files this step handles (0 when unknown).
    pub total_files: usize,
    /// The file being worked on.
    pub current: Option<String>,
}

/// Transient state for the Publish dialog, kept in `editor.ui` like other dialogs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PublishState {
    /// Whether the dialog is open.
    pub open: bool,
    /// Chosen standard; kept for the rest of the session.
    pub standard: PublishStandard,
    /// Chosen output destination in the left list.
    pub destination: PublishDestination,
    /// Last LMS standard picked while on the LMS tab.
    pub lms_standard: PublishStandard,
    /// Which part of the course to publish (whole course, one scene, or one slide).
    pub scope: PublishScope,
    /// The one language to publish; `None` for all of them.
    pub language: Option<String>,
    /// What the dialog is showing.
    pub phase: PublishPhase,
    /// Optional 0.0..=1.0 progress shown on the progress bar when busy.
    pub progress: Option<f32>,
    /// Step, file count and current file of the running publish, when the app reports them.
    pub progress_info: Option<PublishProgressInfo>,
    /// The author pressed Cancel on the running publish; the app polls this and stops the job.
    pub cancel_requested: bool,
    /// A quiet status line, e.g. when "Show in folder" fails.
    pub status: Option<String>,
    /// Font families auto-embedded into the published package.
    pub embedded_fonts: Vec<String>,
    /// Font warnings from publishing (missing, restricted, licence notice).
    pub font_warnings: Vec<coursecraft_publish::FontWarning>,
    /// Auto-embedded font faces offered to be saved into the project (undoable).
    pub pending_save_fonts: Vec<(coursecraft_course::FontFace, std::sync::Arc<[u8]>)>,
    /// Latest Course Autopilot report for the current course revision and standard.
    pub autopilot_report: Option<AutopilotReport>,
    /// Error message if Course Autopilot could not start or finish.
    pub autopilot_error: Option<String>,
    /// Course revision the current Autopilot report/job belongs to.
    pub autopilot_revision: Option<u64>,
    /// Publish standard the current Autopilot report/job ran against.
    pub autopilot_standard: Option<PublishStandard>,
    /// True while a Course Autopilot run is in progress.
    pub autopilot_running: bool,
    /// Buffered external LRS endpoint URL while editing in the Publish dialog.
    pub lrs_endpoint: String,
    /// Buffered external LRS key while editing in the Publish dialog.
    pub lrs_key: String,
    /// Buffered external LRS secret while editing in the Publish dialog.
    pub lrs_secret: String,
    /// Buffered external LRS activity ID base while editing in the Publish dialog.
    pub lrs_activity_id_base: String,
    /// Whether the external LRS secret is shown in plain text.
    pub lrs_show_secret: bool,
    /// Buffered course title while editing in the Publish dialog.
    pub title_buf: String,
    /// Course revision the title buffer was last synced from.
    pub title_synced_rev: Option<u64>,
    /// Inline error shown under the title field, e.g. for an empty title.
    pub title_error: Option<String>,
    /// Course revision the LRS text buffers were last synced from.
    pub lrs_synced_rev: Option<u64>,
    /// External LRS settings value the text buffers were last synced from.
    pub lrs_synced_value: Option<ExternalLrsSettings>,
}

impl Editor {
    /// Open the Publish dialog and refresh its pre-flight checks.
    pub fn open_publish_dialog(&mut self) {
        self.flush_pending_edits();
        if !self.file_ops_available {
            return;
        }
        self.ui.publish.open = true;
        self.ui.publish.status = None;
        if !matches!(self.ui.publish.phase, PublishPhase::Busy) {
            self.ui.publish.phase = PublishPhase::Idle;
            self.ui.publish.progress = None;
            self.ui.publish.progress_info = None;
            self.ui.publish.standard = self
                .session
                .course
                .editor
                .last_publish
                .as_ref()
                .and_then(|last| PublishStandard::from_stem(&last.standard))
                .unwrap_or_default();
            if self.ui.publish.standard == PublishStandard::Review {
                self.ui.publish.destination = PublishDestination::Review;
            } else if self.ui.publish.standard == PublishStandard::Web {
                self.ui.publish.destination = PublishDestination::Web;
            } else {
                self.ui.publish.destination = PublishDestination::Lms;
                self.ui.publish.lms_standard = self.ui.publish.standard;
            }
            self.ui.publish.lrs_synced_rev = None;
            self.ui.publish.lrs_synced_value = None;
            self.ui.publish.lrs_show_secret = false;
            self.ui.publish.title_synced_rev = None;
            self.ui.publish.title_error = None;
        }
        self.refresh_validation();
    }

    /// Show that a publish is running.
    pub fn set_publish_busy(&mut self) {
        self.ui.publish.open = true;
        self.ui.publish.phase = PublishPhase::Busy;
        self.ui.publish.progress = None;
        self.ui.publish.progress_info = None;
        self.ui.publish.cancel_requested = false;
        self.ui.publish.status = None;
    }

    /// Update the optional 0.0..=1.0 progress shown while publishing.
    pub fn set_publish_progress(&mut self, progress: Option<f32>) {
        self.ui.publish.progress = progress.map(|p| coursecraft_course::safe_clamp(p, 0.0, 1.0));
    }

    /// Update the progress bar with a full report: fraction, step, file count and current file.
    pub fn set_publish_progress_info(&mut self, mut info: PublishProgressInfo) {
        info.fraction = coursecraft_course::safe_clamp(info.fraction, 0.0, 1.0);
        info.done_files = info.done_files.min(info.total_files);
        self.ui.publish.progress = Some(info.fraction);
        self.ui.publish.progress_info = Some(info);
    }

    /// Ask the running publish to stop. The app polls [`Editor::publish_cancel_requested`].
    pub fn request_publish_cancel(&mut self) {
        if matches!(self.ui.publish.phase, PublishPhase::Busy) {
            self.ui.publish.cancel_requested = true;
        }
    }

    /// True once the author pressed Cancel on the running publish.
    #[must_use]
    pub fn publish_cancel_requested(&self) -> bool {
        self.ui.publish.cancel_requested
    }

    /// Show that the publish was cancelled: a neutral note, not an error; Publish works again.
    pub fn set_publish_cancelled(&mut self) {
        self.ui.publish.open = true;
        self.ui.publish.phase = PublishPhase::Cancelled;
        self.ui.publish.progress = None;
        self.ui.publish.progress_info = None;
        self.ui.publish.cancel_requested = false;
        self.ui.publish.status = None;
    }

    /// Show a successful publish.
    pub fn set_publish_success(&mut self, file_name: impl Into<String>, bytes: u64) {
        self.set_publish_success_with_fonts(file_name, bytes, Vec::new(), Vec::new(), Vec::new());
    }

    /// Show a successful publish with auto-embedded font summary and warnings.
    pub fn set_publish_success_with_fonts(
        &mut self,
        file_name: impl Into<String>,
        bytes: u64,
        embedded_fonts: Vec<String>,
        font_warnings: Vec<coursecraft_publish::FontWarning>,
        pending_save_fonts: Vec<(coursecraft_course::FontFace, std::sync::Arc<[u8]>)>,
    ) {
        self.ui.publish.open = true;
        self.ui.publish.phase = PublishPhase::Success {
            file_name: file_name.into(),
            bytes,
        };
        self.ui.publish.progress = None;
        self.ui.publish.progress_info = None;
        self.ui.publish.cancel_requested = false;
        self.ui.publish.status = None;
        self.ui.publish.embedded_fonts = embedded_fonts;
        self.ui.publish.font_warnings = font_warnings;
        self.ui.publish.pending_save_fonts = pending_save_fonts;
    }

    /// Show a failed publish and keep the dialog open for a retry.
    pub fn set_publish_failure(&mut self, message: impl Into<String>) {
        self.ui.publish.open = true;
        self.ui.publish.phase = PublishPhase::Failed {
            message: message.into(),
        };
        self.ui.publish.progress = None;
        self.ui.publish.progress_info = None;
        self.ui.publish.cancel_requested = false;
        self.ui.publish.status = None;
    }

    /// Set or clear the quiet status line under the result.
    pub fn set_publish_status(&mut self, message: Option<String>) {
        self.ui.publish.status = message;
    }

    /// Configure whether this build can publish (it has a bundled player).
    pub fn set_publish_available(&mut self, available: bool) {
        self.publish_available = available;
    }
}

/// Draw the Publish dialog when it is open.
/// The LMS choices are long: the window takes what a large screen has.
const PUBLISH_HEIGHT: f32 = 860.0;

pub fn show_publish_dialog(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.publish.open {
        return;
    }

    validate_publish_scope(editor);
    sync_destination_and_standard(editor);
    sync_autopilot(editor, ctx);

    let busy = matches!(editor.ui.publish.phase, PublishPhase::Busy);
    let success = matches!(editor.ui.publish.phase, PublishPhase::Success { .. });
    let mut open = true;
    let mut close_after = false;

    let mut dialog = Dialog::new(
        tl!("Publish course"),
        egui::Id::unique(("coursecraft_dialog", "Publish course")),
    )
    .default_size([crate::dialog::DIALOG_LARGE, PUBLISH_HEIGHT])
    .resizable(true)
    .fills()
    .close_on_escape(!busy);
    if !busy {
        dialog = dialog.open(&mut open);
    }
    dialog.show_with_footer(ctx, |dialog| {
        let p = palette(ctx);
        let validation_errors = editor.ui.validation_errors;
        let available = editor.publish_available;
        let missing_media = editor.missing_media();

        if success {
            dialog.body(|ui| {
                ui.label(
                    small(editor.session.course.title.clone())
                        .size(SIZE_BODY)
                        .color(p.text_secondary),
                );
                ui.add_space(SPACE_MD);
                show_success_details(editor, ui);
            });
        } else {
            let categories = PublishDestination::ALL.map(|dest| {
                Category::new(dest, dest.icon(), dest.label())
                    .enabled(!busy, tl!("Wait for publishing to finish"))
            });
            let mut destination = editor.ui.publish.destination;
            dialog.categories(&mut destination, &categories, |dialog, destination| {
                choose_destination(editor, destination);
                dialog.body(|ui| {
                    let form = publish_form(ui);
                    sync_title_buffer(editor);
                    let mut title_escape = false;
                    let mut title_focus_id = None;
                    let mut title_blurred = false;
                    form.row(ui, tl!("Title"), |ui, _| {
                        let resp = ui
                            .add_enabled_ui(!busy, |ui| {
                                crate::widgets::text_field(
                                    ui,
                                    egui::TextEdit::singleline(&mut editor.ui.publish.title_buf)
                                        .align(egui::Align2::LEFT_CENTER)
                                        .id(egui::Id::unique(("publish_course_title", 0)))
                                        .desired_width(f32::INFINITY),
                                )
                            })
                            .inner
                            .on_disabled_hover_text(tl!("Wait for publishing to finish"));
                        title_focus_id = Some(resp.id);
                        if (resp.has_focus() || resp.lost_focus())
                            && ui.input_mut(|i| {
                                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                            })
                        {
                            title_escape = true;
                        } else if resp.lost_focus() {
                            title_blurred = true;
                        }
                    });
                    // The title is single-line: pasted newlines and tabs
                    // become spaces and other control characters go away.
                    let cleaned = sanitize_publish_title(&editor.ui.publish.title_buf);
                    editor.ui.publish.title_buf = cleaned;
                    // An over-long title is refused inline as soon as it
                    // appears, so the author can shorten it; the error
                    // clears itself once the title fits again.
                    if publish_title_is_too_long(editor) {
                        editor.ui.publish.title_error = Some(publish_title_too_long_message());
                    } else if editor.ui.publish.title_error.as_deref()
                        == Some(publish_title_too_long_message().as_str())
                    {
                        editor.ui.publish.title_error = None;
                    }
                    if title_escape {
                        editor.ui.publish.title_buf = editor.session.course.title.clone();
                        editor.ui.publish.title_error = None;
                        if let Some(id) = title_focus_id {
                            ui.ctx().memory_mut(|m| m.surrender_focus(id));
                        }
                    } else if title_blurred {
                        // Enter also blurs the field. Only Publish saves the draft.
                        let trimmed = editor.ui.publish.title_buf.trim().to_owned();
                        if trimmed.is_empty() {
                            editor.ui.publish.title_error = Some(publish_title_empty_message());
                        } else if trimmed.len() > MAX_PUBLISH_TITLE_BYTES {
                            editor.ui.publish.title_error = Some(publish_title_too_long_message());
                        } else if editor.ui.publish.title_error.as_deref()
                            == Some(publish_title_empty_message().as_str())
                        {
                            editor.ui.publish.title_error = None;
                        }
                    }
                    if let Some(ref err) = editor.ui.publish.title_error {
                        ui.label(small(err.clone()).color(p.danger));
                    }
                    show_course_rows(editor, ui, &form, busy);
                    // What stops publishing comes before the choices, and what is only worth a
                    // look after them.
                    let packaged = matches!(
                        editor.ui.publish.destination,
                        PublishDestination::Lms
                            | PublishDestination::Web
                            | PublishDestination::Review
                    );
                    if packaged {
                        show_preflight_checks(
                            editor,
                            ui,
                            validation_errors,
                            &missing_media,
                            available,
                        );
                    }
                    if tests_course(editor) {
                        show_autopilot_result(editor, ui);
                    }

                    match editor.ui.publish.destination {
                        PublishDestination::Lms => {
                            section(ui, PublishDestination::Lms.label());
                            show_lms_standards(editor, ui, &form, busy);
                            if editor.ui.publish.standard == PublishStandard::Cartridge {
                                show_cartridge_notes(editor, ui);
                            } else {
                                show_offline_choice(editor, ui, busy);
                                section(ui, tl!("Tracking and reporting"));
                                crate::course_settings::show_tracking(
                                    editor,
                                    ui,
                                    !busy,
                                    "publish_tracking",
                                );
                                show_external_lrs_section(editor, ui, busy);
                            }
                        }
                        PublishDestination::Review => {
                            section(ui, PublishDestination::Review.label());
                            ui.label(PublishStandard::Review.help());
                        }
                        PublishDestination::Web => {
                            section(ui, PublishStandard::Web.label());
                            ui.label(small(PublishStandard::Web.help()).color(p.text_secondary));
                            ui.label(
                                small(tl!("Web packages do not report completion to an LMS."))
                                    .color(p.text_secondary),
                            );
                            show_offline_choice(editor, ui, busy);
                            show_external_lrs_section(editor, ui, busy);
                        }
                        PublishDestination::Video => {
                            crate::export_dialog::show_video_export_settings(editor, ui, !busy);
                        }
                        PublishDestination::Word => {
                            crate::export_dialog::show_review_export_settings(
                                editor,
                                ui,
                                crate::ReviewFormat::Word,
                                !busy,
                            );
                        }
                        PublishDestination::Pdf => {
                            crate::export_dialog::show_review_export_settings(
                                editor,
                                ui,
                                crate::ReviewFormat::Pdf,
                                !busy,
                            );
                        }
                    }
                    if packaged {
                        show_preflight_notes(editor, ui);
                    }
                });
            });
        }

        // The action buttons stay put below the scrolling body.
        if success {
            show_success_buttons(editor, dialog, requests, &mut close_after);
        } else if busy {
            show_publish_progress(editor, dialog);
        } else {
            show_idle_footer(
                editor,
                dialog,
                requests,
                &mut close_after,
                validation_errors,
                &missing_media,
                available,
            );
        }
    });

    if close_after || (!busy && !open) {
        if editor.ui.publish.autopilot_running {
            clear_autopilot_results(editor);
        }
        // Closing the dialog (Cancel, the close button or Escape) discards
        // an uncommitted title draft; only Publish saves it.
        editor.ui.publish.title_buf = editor.session.course.title.clone();
        editor.ui.publish.title_synced_rev = Some(editor.session.revision);
        editor.ui.publish.title_error = None;
        editor.ui.publish.open = false;
    }
}

/// Whether a problem matters to what is being published: only an LMS waits for a result.
fn concerns_destination(editor: &Editor, issue: &crate::ui_state::ValidationIssueSummary) -> bool {
    editor.ui.publish.destination == PublishDestination::Lms
        || issue.message != coursecraft_course::NO_RESULT_WARNING
}

fn validate_publish_scope(editor: &mut Editor) {
    match &editor.ui.publish.scope {
        PublishScope::EntireCourse => {}
        PublishScope::Scene(id)
            if editor
                .session
                .course
                .scenes
                .iter()
                .any(|scene| scene.id == *id) => {}
        PublishScope::Slide(id)
            if editor
                .session
                .course
                .scenes
                .iter()
                .any(|scene| scene.slides.iter().any(|slide| slide.id == *id)) => {}
        PublishScope::Scene(_) | PublishScope::Slide(_) => {
            editor.ui.publish.scope = PublishScope::EntireCourse;
        }
    }
}

fn sync_destination_and_standard(editor: &mut Editor) {
    if PublishStandard::LMS.contains(&editor.ui.publish.standard) {
        editor.ui.publish.lms_standard = editor.ui.publish.standard;
    }
    // The destination the author picked wins: a stale standard from another
    // destination (say For review, just looked at) must not snap the
    // destination back to LMS, which would publish the wrong thing.
    match editor.ui.publish.destination {
        PublishDestination::Web if editor.ui.publish.standard != PublishStandard::Web => {
            editor.ui.publish.standard = PublishStandard::Web;
        }
        PublishDestination::Review if editor.ui.publish.standard != PublishStandard::Review => {
            editor.ui.publish.standard = PublishStandard::Review;
        }
        PublishDestination::Lms if editor.ui.publish.standard == PublishStandard::Web => {
            editor.ui.publish.destination = PublishDestination::Web;
        }
        PublishDestination::Lms if editor.ui.publish.standard == PublishStandard::Review => {
            editor.ui.publish.standard = if editor.ui.publish.lms_standard == PublishStandard::Web {
                PublishStandard::Scorm12
            } else {
                editor.ui.publish.lms_standard
            };
        }
        _ => {}
    }
}

/// Choose what to publish, and the standard that goes with it.
fn choose_destination(editor: &mut Editor, dest: PublishDestination) {
    if editor.ui.publish.destination == dest {
        return;
    }
    editor.ui.publish.destination = dest;
    match dest {
        PublishDestination::Review => {
            editor.ui.publish.standard = PublishStandard::Review;
            clear_autopilot_results(editor);
        }
        PublishDestination::Web => {
            if editor.ui.publish.standard != PublishStandard::Web {
                editor.ui.publish.standard = PublishStandard::Web;
                clear_autopilot_results(editor);
            }
        }
        PublishDestination::Lms => {
            let target = if editor.ui.publish.lms_standard == PublishStandard::Web {
                PublishStandard::Scorm12
            } else {
                editor.ui.publish.lms_standard
            };
            if editor.ui.publish.standard != target {
                editor.ui.publish.standard = target;
                clear_autopilot_results(editor);
            }
        }
        PublishDestination::Video | PublishDestination::Word | PublishDestination::Pdf => {}
    }
}

fn player_summary_label(course: &Course) -> String {
    let layout = match course.player.layout {
        _ if !course.player.show_bar => tl!("No player bar"),
        PlayerLayout::Classic => tl!("Classic"),
        PlayerLayout::Sidebar => tl!("Fixed side menu"),
        PlayerLayout::SidebarRight => tl!("Side menu at the right"),
        PlayerLayout::TopBar => tl!("Top bar with tabs"),
    };
    let mode = match course.theme.player.mode {
        ChromeMode::Dark => tl!("Dark"),
        ChromeMode::Light => crate::tc!("theme", "Light"),
    };
    format!("{layout} · {mode}")
}

fn quality_summary_label(course: &Course) -> String {
    let output = course
        .editor
        .last_publish
        .as_ref()
        .map(PublishSettings::effective_output)
        .unwrap_or_default();
    crate::course_settings::output::preset_label(output.preset).to_owned()
}

fn publish_scope_label(course: &Course, scope: &PublishScope) -> String {
    match scope {
        PublishScope::EntireCourse => tl!("Entire course").to_owned(),
        PublishScope::Scene(id) => {
            let title = course
                .scenes
                .iter()
                .find(|s| s.id == *id)
                .map(|s| {
                    if s.title.trim().is_empty() {
                        s.id.as_str()
                    } else {
                        s.title.as_str()
                    }
                })
                .unwrap_or(id.as_str());
            craft_i18n::fmt(tl!("Scene: {title}"), &[("title", title)])
        }
        PublishScope::Slide(id) => {
            let title = course
                .scenes
                .iter()
                .flat_map(|s| s.slides.iter())
                .find(|s| s.id == *id)
                .map(|s| {
                    if s.title.trim().is_empty() {
                        s.id.as_str()
                    } else {
                        s.title.as_str()
                    }
                })
                .unwrap_or(id.as_str());
            craft_i18n::fmt(tl!("Slide: {title}"), &[("title", title)])
        }
    }
}

/// One label column for the whole window, so every field starts at the same x.
fn publish_form(ui: &egui::Ui) -> Form {
    Form::new(
        ui,
        &[
            tl!("Title"),
            tl!("Publish"),
            tl!("Language"),
            tl!("Player"),
            tl!("Quality"),
            tl!("Passing score"),
            tl!("LMS standard"),
            tl!("Report status as"),
        ],
    )
}

/// A value set in another window, which a click opens.
fn link_row(ui: &mut egui::Ui, form: &Form, label: &str, value: String, busy: bool) -> bool {
    form.row(ui, label, |ui, _| {
        ui.add_enabled(!busy, egui::Link::new(value))
            .on_disabled_hover_text(tl!("Wait for publishing to finish"))
            .clicked()
    })
}

/// What is published, and the course settings that shape it, each a link to its window.
fn show_course_rows(editor: &mut Editor, ui: &mut egui::Ui, form: &Form, busy: bool) {
    let player_summary = player_summary_label(&editor.session.course);
    let quality_summary = quality_summary_label(&editor.session.course);
    let scope_summary = publish_scope_label(&editor.session.course, &editor.ui.publish.scope);
    form.row(ui, tl!("Publish"), |ui, _| {
        ui.add_enabled_ui(!busy, |ui| {
            crate::widgets::styled_combo(
                ui,
                "publish_scope_combo",
                crate::widgets::COMBO_MIN_WIDTH,
            )
            .selected_text(scope_summary)
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut editor.ui.publish.scope,
                    PublishScope::EntireCourse,
                    tl!("Entire course"),
                );
                for scene in &editor.session.course.scenes {
                    let scene_title = if scene.title.trim().is_empty() {
                        scene.id.as_str()
                    } else {
                        scene.title.as_str()
                    };
                    let scene_label =
                        craft_i18n::fmt(tl!("Scene: {title}"), &[("title", scene_title)]);
                    ui.selectable_value(
                        &mut editor.ui.publish.scope,
                        PublishScope::Scene(scene.id.clone()),
                        scene_label,
                    );
                    for slide in &scene.slides {
                        let slide_title = if slide.title.trim().is_empty() {
                            slide.id.as_str()
                        } else {
                            slide.title.as_str()
                        };
                        let slide_label =
                            craft_i18n::fmt(tl!("Slide: {title}"), &[("title", slide_title)]);
                        ui.selectable_value(
                            &mut editor.ui.publish.scope,
                            PublishScope::Slide(slide.id.clone()),
                            slide_label,
                        );
                    }
                }
            })
            .response
            .on_disabled_hover_text(tl!("Wait for publishing to finish"));
        });
    });
    crate::languages::publish_row(editor, ui, form, busy);
    if link_row(ui, form, tl!("Player"), player_summary, busy) {
        // The Player window brings this one back when it closes.
        editor.ui.publish.open = false;
        editor.open_player_window_at(crate::player_window::PlayerCategory::Features, true);
    }
    if link_row(ui, form, tl!("Quality"), quality_summary, busy) {
        editor.open_output_quality();
    }
    if editor.ui.publish.destination == PublishDestination::Lms {
        let score = editor.session.course.reporting_quiz().map_or_else(
            || tl!("Not graded").to_owned(),
            |quiz| match quiz.passing_points {
                Some(points) => crate::i18n::translate_with(
                    "{points} points",
                    &[("points", &points.to_string())],
                ),
                None => crate::i18n::translate_with(
                    "{percent}%",
                    &[("percent", &quiz.passing_percent.to_string())],
                ),
            },
        );
        if link_row(ui, form, tl!("Passing score"), score, busy) {
            editor.open_course_info(crate::course_settings::CourseSettingsTab::Quiz);
        }
    }
}

fn show_preflight_checks(
    editor: &mut Editor,
    ui: &mut egui::Ui,
    validation_errors: usize,
    missing_media: &[String],
    available: bool,
) {
    let p = palette(ui.ctx());
    let elsewhere = editor
        .ui
        .validation_issues
        .iter()
        .filter(|issue| issue.severity == "warning" && !concerns_destination(editor, issue))
        .count();
    let warnings = editor.ui.validation_warnings.saturating_sub(elsewhere);
    if validation_errors > 0 {
        ui.add_space(SPACE_SM);
        ui.label(
            RichText::new(crate::i18n::trn_count(
                validation_errors,
                "This course has {n} problem to fix before publishing.",
                "This course has {n} problems to fix before publishing.",
            ))
            .color(p.danger),
        );
        if ui.button(tl!("Show problems")).clicked() {
            editor.ui.show_validation_window = true;
        }
    } else if warnings > 0 {
        ui.add_space(SPACE_SM);
        ui.horizontal(|ui| {
            ui.label(
                small(crate::i18n::trn_count(
                    warnings,
                    "{n} warning. You can still publish.",
                    "{n} warnings. You can still publish.",
                ))
                .color(p.text_secondary),
            );
            if ui.button(tl!("Show warnings")).clicked() {
                editor.ui.show_validation_window = true;
            }
        });
    }

    if !missing_media.is_empty() {
        ui.add_space(SPACE_SM);
        for src in missing_media {
            ui.label(
                RichText::new(crate::i18n::translate_with(
                    "Missing media: {src}",
                    &[("src", &crate::i18n::ltr(src))],
                ))
                .color(p.danger)
                .size(SIZE_BODY),
            );
        }
    }

    if !available {
        ui.add_space(SPACE_SM);
        ui.label(
            small(tl!(
                "This build doesn't include the player. Run cargo xtask build-player and rebuild."
            ))
            .color(p.danger),
        );
    }

    if let PublishPhase::Failed { ref message } = editor.ui.publish.phase {
        ui.add_space(SPACE_SM);
        ui.label(RichText::new(message.clone()).color(p.danger));
    }

    if matches!(editor.ui.publish.phase, PublishPhase::Cancelled) {
        ui.add_space(SPACE_SM);
        ui.label(small(tl!("Publish cancelled. Nothing was written.")).color(p.text_secondary));
    }

    if let Some(ref status) = editor.ui.publish.status {
        ui.add_space(SPACE_SM);
        ui.label(small(status.clone()).color(p.danger));
    }
}

/// What the author may want to look at, below the choices: none of it stops publishing.
fn show_preflight_notes(editor: &mut Editor, ui: &mut egui::Ui) {
    let p = palette(ui.ctx());
    let untrusted_web = untrusted_folder_web_objects(&editor.session.course);
    let shared_pdfs = pdf_folders_with_other_files(
        &editor.session.course,
        editor.media.iter().map(|(src, _)| src.as_str()),
    );
    let audit_errors = editor
        .ui
        .audit_findings
        .iter()
        .filter(|f| f.severity == "error")
        .count();

    let warning_issues: Vec<_> = editor
        .ui
        .validation_issues
        .iter()
        .filter(|issue| issue.severity == "warning" && concerns_destination(editor, issue))
        .collect();
    if untrusted_web.is_empty()
        && shared_pdfs.is_empty()
        && audit_errors == 0
        && warning_issues.is_empty()
    {
        return;
    }
    section(ui, tl!("Worth checking"));
    for issue in warning_issues.iter().take(3) {
        let path_label = crate::status::format_issue_path(&editor.session.course, &issue.path);
        ui.label(
            small(crate::i18n::translate_with(
                "{path} — {message}",
                &[("path", &path_label), ("message", &issue.message)],
            ))
            .color(p.warning),
        );
    }
    if warning_issues.len() > 3 {
        let extra = warning_issues.len() - 3;
        ui.label(
            small(crate::i18n::trn_count(
                extra,
                "+ {n} more warning",
                "+ {n} more warnings",
            ))
            .color(p.text_secondary),
        );
    }
    if !untrusted_web.is_empty() {
        for (where_label, obj_label) in &untrusted_web {
            let note = crate::i18n::translate_with(
                "{name} ({slide}): runs locked down. Tick \"Trust this content\" if it needs saved progress.",
                &[("name", obj_label), ("slide", where_label)],
            );
            ui.label(small(note).color(p.text_secondary));
        }
    }

    if !shared_pdfs.is_empty() {
        for (where_label, obj_label) in &shared_pdfs {
            let note = crate::i18n::translate_with(
                "{name} ({slide}): This PDF's folder has other files; the PDF is shown locked down and may not display in Chrome or Edge.",
                &[("name", obj_label), ("slide", where_label)],
            );
            ui.label(small(note).color(p.text_secondary));
        }
    }

    if audit_errors > 0 {
        ui.horizontal(|ui| {
            ui.label(
                small(crate::i18n::translate_with(
                    "{audit_errors} accessibility findings. You can still publish.",
                    &[("audit_errors", &audit_errors.to_string())],
                ))
                .color(p.text_secondary),
            );
            if ui.button(tl!("Show findings")).clicked() {
                editor.ui.show_validation_window = true;
            }
        });
    }
}

fn show_idle_footer(
    editor: &mut Editor,
    dialog: &mut DialogUi<'_>,
    requests: &mut Vec<EditorRequest>,
    close_after: &mut bool,
    validation_errors: usize,
    missing_media: &[String],
    available: bool,
) {
    let destination = editor.ui.publish.destination;
    let packaged = matches!(
        destination,
        PublishDestination::Lms | PublishDestination::Web | PublishDestination::Review
    );
    let desktop = editor.file_ops_available && !cfg!(target_arch = "wasm32");
    let blocked = if publish_title_is_too_long(editor) {
        Some(publish_title_too_long_message())
    } else if !packaged {
        (!desktop).then(|| tl!("Available in the desktop app").to_owned())
    } else if validation_errors > 0 {
        Some(tl!("Fix validation problems before publishing").to_owned())
    } else if !missing_media.is_empty() {
        Some(tl!("Restore missing media files before publishing").to_owned())
    } else {
        (!available).then(|| tl!("Player bundle is not available in this build").to_owned())
    };
    let actions = Actions::new().cancel(tl!("Cancel")).primary_enabled(
        tl!("Publish"),
        blocked.is_none(),
        blocked.as_deref().unwrap_or_default(),
    );
    let ((), clicked) = dialog.actions_with(actions, |ui| {
        if tests_course(editor) {
            show_test_course_button(editor, ui, validation_errors);
        }
    });
    match clicked {
        Some(Action::Primary) if commit_publish_title_if_changed(editor) => {
            start_publish(editor, requests, close_after);
        }
        Some(Action::Primary) | None => {}
        Some(_) => *close_after = true,
    }
}

/// Send the request for what is being published.
fn start_publish(editor: &mut Editor, requests: &mut Vec<EditorRequest>, close_after: &mut bool) {
    let scope = editor.ui.publish.scope.clone();
    let format = match editor.ui.publish.destination {
        PublishDestination::Lms | PublishDestination::Web | PublishDestination::Review => {
            let last = editor.session.course.editor.last_publish.as_ref();
            let lrs_enabled = last
                .and_then(|lp| lp.external_lrs.as_ref())
                .is_some_and(|lrs| lrs.enabled);
            commit_external_lrs_if_changed(editor, lrs_enabled);
            editor.ui.publish.phase = PublishPhase::Idle;
            editor.ui.publish.status = None;
            let standard = editor.ui.publish.standard;
            let last = editor.session.course.editor.last_publish.as_ref();
            let lms_status = last.map_or(LmsStatus::Auto, |lp| lp.lms_status);
            editor.run(
                "view.set",
                serde_json::json!({
                    "last_publish": {
                        "standard": standard.file_stem(),
                        "lms_status": lms_status,
                    }
                }),
            );
            requests.push(EditorRequest::Publish { standard, scope });
            return;
        }
        PublishDestination::Video => {
            requests.push(EditorRequest::ExportMp4 {
                width: editor.ui.export_width,
                fps: editor.ui.export_fps,
                captions: editor.ui.export_captions,
                scope,
            });
            *close_after = true;
            return;
        }
        PublishDestination::Word => crate::ReviewFormat::Word,
        PublishDestination::Pdf => crate::ReviewFormat::Pdf,
    };
    requests.push(EditorRequest::ExportReview {
        format,
        options: editor.ui.review_options,
        scope,
    });
    *close_after = true;
}

/// Width of the progress bar and of the elided current file name under it.
const PROGRESS_WIDTH: f32 = 390.0;

/// The running publish: step label, progress bar with percentage, file count, current file and
/// Cancel. Cancel only raises a flag; the app stops the job and calls
/// [`Editor::set_publish_cancelled`].
fn show_publish_progress(editor: &mut Editor, dialog: &mut DialogUi<'_>) {
    let p = palette(dialog.ui().ctx());
    let info = editor.ui.publish.progress_info.clone();
    let fraction = info
        .as_ref()
        .map(|i| i.fraction)
        .or(editor.ui.publish.progress);
    let cancelling = editor.ui.publish.cancel_requested;
    let heading = if cancelling {
        tl!("Cancelling…")
    } else {
        info.as_ref().map_or(tl!("Publishing…"), |i| i.step.label())
    };

    let actions = Actions::new().cancel_enabled(
        tl!("Cancel"),
        tl!("Stop publishing. Nothing is written."),
        !cancelling,
        tl!("Stopping the publish…"),
    );
    let ((), clicked) = dialog.actions_with(actions, |ui| {
        ui.vertical(|ui| {
            ui.set_max_width(PROGRESS_WIDTH.min((ui.available_width() - 100.0).max(80.0)));
            ui.spacing_mut().item_spacing.y = SPACE_SM;
            // One line of text and the bar, so the footer grows as little as possible.
            ui.horizontal(|ui| {
                ui.label(RichText::new(heading).size(SIZE_BODY).color(p.text));
                if let Some(info) = info.as_ref().filter(|i| i.total_files > 0) {
                    let n = info
                        .done_files
                        .saturating_add(1)
                        .min(info.total_files)
                        .to_string();
                    let m = info.total_files.to_string();
                    ui.label(
                        small(crate::i18n::translate_with(
                            "File {n} of {m}",
                            &[("n", &n), ("m", &m)],
                        ))
                        .color(p.text_secondary),
                    );
                }
                if let Some(current) = info.as_ref().and_then(|i| i.current.clone()) {
                    let shown = if crate::i18n::is_rtl() {
                        crate::i18n::ltr(&current)
                    } else {
                        current
                    };
                    ui.add(
                        egui::Label::new(small(shown).color(p.text_secondary))
                            .truncate()
                            .selectable(false),
                    );
                }
            });
            let bar = match fraction {
                Some(f) => {
                    let f = coursecraft_course::safe_clamp(f, 0.0, 1.0);
                    let pct = ((f * 100.0).round() as u32).min(100).to_string();
                    egui::ProgressBar::new(f).text(crate::i18n::translate_with(
                        "{percent}%",
                        &[("percent", &pct)],
                    ))
                }
                None => egui::ProgressBar::new(0.0).animate(true),
            };
            ui.add(bar.desired_width(ui.available_width()));
        });
    });
    if clicked.is_some() {
        editor.request_publish_cancel();
    }
}

const LMS_STATUS_TOOLTIP: &str =
    "What CourseCraft sends to the LMS when the learner finishes. Match what your LMS expects.";

const LMS_STATUS_OPTIONS: [LmsStatus; 6] = [
    LmsStatus::Auto,
    LmsStatus::AutoKeepCompleted,
    LmsStatus::PassedIncomplete,
    LmsStatus::PassedFailed,
    LmsStatus::CompletedIncomplete,
    LmsStatus::CompletedFailed,
];

fn lms_status_label(status: LmsStatus) -> String {
    match status {
        LmsStatus::Auto => tl!("Automatic (quiz result wins)"),
        LmsStatus::AutoKeepCompleted => tl!("Automatic (completion stays)"),
        LmsStatus::PassedIncomplete => tl!("Passed / Incomplete"),
        LmsStatus::PassedFailed => tl!("Passed / Failed"),
        LmsStatus::CompletedIncomplete => tl!("Completed / Incomplete"),
        LmsStatus::CompletedFailed => tl!("Completed / Failed"),
    }
    .to_owned()
}

fn lms_status_hint(status: LmsStatus) -> Option<String> {
    match status {
        LmsStatus::Auto => Some(
            tl!("A failed quiz shows as failed, even after the course was completed.").to_owned(),
        ),
        LmsStatus::AutoKeepCompleted => Some(
            tl!(
                "Once completed, the course stays completed; a failed quiz still records its score."
            )
            .to_owned(),
        ),
        _ => None,
    }
}

fn show_lms_standards(editor: &mut Editor, ui: &mut egui::Ui, form: &Form, busy: bool) {
    let mut standard = editor.ui.publish.standard;
    ui.add_enabled_ui(!busy, |ui| {
        form.row(ui, tl!("LMS standard"), |ui, _| {
            crate::widgets::styled_combo(ui, "publish_lms_standard", 260.0)
                .selected_text(standard.label())
                .show_ui(ui, |ui| {
                    for choice in PublishStandard::LMS {
                        ui.selectable_value(&mut standard, choice, choice.label())
                            .on_hover_text(choice.help());
                    }
                })
                .response
                .on_disabled_hover_text(tl!("Wait for publishing to finish"));
        });
    });
    if standard != editor.ui.publish.standard {
        editor.ui.publish.standard = standard;
        editor.ui.publish.lms_standard = standard;
        clear_autopilot_results(editor);
    }
    form.help(ui, standard.help());
    if editor.ui.publish.standard == PublishStandard::Scorm12 {
        let current = editor
            .session
            .course
            .editor
            .last_publish
            .as_ref()
            .map_or(LmsStatus::Auto, |lp| lp.lms_status);
        let mut selected = current;
        ui.add_enabled_ui(!busy, |ui| {
            form.row(ui, tl!("Report status as"), |ui, _| {
                crate::widgets::styled_combo(
                    ui,
                    "publish_scorm12_lms_status",
                    crate::widgets::COMBO_MIN_WIDTH,
                )
                .selected_text(lms_status_label(selected))
                .show_ui(ui, |ui| {
                    for option in LMS_STATUS_OPTIONS {
                        ui.selectable_value(&mut selected, option, lms_status_label(option));
                    }
                })
                .response
                .on_hover_text(tl!(LMS_STATUS_TOOLTIP))
                .on_disabled_hover_text(tl!("Wait for publishing to finish"));
            });
            if let Some(hint) = lms_status_hint(selected) {
                form.help(ui, &hint);
            }
        })
        .response
        .on_disabled_hover_text(tl!("Wait for publishing to finish"));
        if selected != current {
            editor.run(
                "course.set_publish_settings",
                serde_json::json!({ "lms_status": selected }),
            );
        }
    }
}

/// What a Common Cartridge of the course leaves out or changes.
fn show_cartridge_notes(editor: &Editor, ui: &mut egui::Ui) {
    let p = palette(ui.ctx());
    section(ui, tl!("What changes in a cartridge"));
    let notes = coursecraft_publish::cartridge_notes(&editor.session.course);
    if notes.is_empty() {
        ui.label(small(tl!(
            "Everything on the slides can be kept. Colours, fonts, positions and the player are up to the LMS."
        )).color(p.text_secondary));
    }
    for note in notes {
        ui.label(small(crate::i18n::t(note.loss.message())));
        if !note.slides.is_empty() {
            ui.label(small(note.slide_list()).color(p.text_secondary));
        }
    }
}

/// The engine's text limit (`course.update`'s `MAX_TEXT`): a course title
/// longer than this cannot be saved.
const MAX_PUBLISH_TITLE_BYTES: usize = 4096;

fn publish_title_empty_message() -> String {
    tl!("Course title cannot be empty.").to_owned()
}

fn publish_title_too_long_message() -> String {
    tl!("Course title is too long (4096 bytes maximum). Shorten the title before publishing.")
        .to_owned()
}

/// Keep the Publish title on one line: newlines, carriage returns and tabs
/// become spaces, and every other control character is removed.
fn sanitize_publish_title(buf: &str) -> String {
    buf.chars()
        .map(|c| {
            if matches!(c, '\n' | '\r' | '\t') {
                ' '
            } else {
                c
            }
        })
        .filter(|c| !c.is_control())
        .collect()
}

fn publish_title_is_too_long(editor: &Editor) -> bool {
    sanitize_publish_title(&editor.ui.publish.title_buf)
        .trim()
        .len()
        > MAX_PUBLISH_TITLE_BYTES
}

fn sync_title_buffer(editor: &mut Editor) {
    if editor.ui.publish.title_synced_rev.is_none() {
        editor.ui.publish.title_buf = editor.session.course.title.clone();
        editor.ui.publish.title_synced_rev = Some(editor.session.revision);
        editor.ui.publish.title_error = None;
    }
}

fn commit_publish_title_if_changed(editor: &mut Editor) -> bool {
    let cleaned = sanitize_publish_title(&editor.ui.publish.title_buf);
    editor.ui.publish.title_buf = cleaned;
    let trimmed = editor.ui.publish.title_buf.trim().to_owned();
    if trimmed.is_empty() {
        editor.ui.publish.title_error = Some(publish_title_empty_message());
        return false;
    }
    if trimmed.len() > MAX_PUBLISH_TITLE_BYTES {
        editor.ui.publish.title_error = Some(publish_title_too_long_message());
        return false;
    }
    editor.ui.publish.title_error = None;
    if trimmed != editor.session.course.title {
        if editor
            .run("course.update", serde_json::json!({ "title": trimmed }))
            .is_none()
        {
            if let Some((msg, _)) = &editor.ui.last_error {
                editor.ui.publish.title_error = Some(msg.clone());
            }
            return false;
        }
        editor.ui.publish.title_buf = editor.session.course.title.clone();
        editor.ui.publish.title_synced_rev = Some(editor.session.revision);
    }
    true
}

fn sync_lrs_buffers(editor: &mut Editor) {
    if editor.ui.publish.lrs_synced_rev == Some(editor.session.revision) {
        return;
    }
    let current = editor
        .session
        .course
        .editor
        .last_publish
        .as_ref()
        .and_then(|lp| lp.external_lrs.as_ref())
        .cloned();
    if editor.ui.publish.lrs_synced_rev.is_none() || current != editor.ui.publish.lrs_synced_value {
        editor.ui.publish.lrs_endpoint = current
            .as_ref()
            .map(|l| l.endpoint.clone())
            .unwrap_or_default();
        editor.ui.publish.lrs_key = current.as_ref().map(|l| l.key.clone()).unwrap_or_default();
        editor.ui.publish.lrs_secret = current
            .as_ref()
            .map(|l| l.secret.clone())
            .unwrap_or_default();
        editor.ui.publish.lrs_activity_id_base = current
            .as_ref()
            .map(|l| l.activity_id_base.clone())
            .unwrap_or_default();
        editor.ui.publish.lrs_synced_value = current;
    }
    editor.ui.publish.lrs_synced_rev = Some(editor.session.revision);
}

fn buffered_external_lrs(editor: &Editor, enabled: bool) -> ExternalLrsSettings {
    ExternalLrsSettings {
        enabled,
        endpoint: editor.ui.publish.lrs_endpoint.trim().to_owned(),
        key: editor.ui.publish.lrs_key.trim().to_owned(),
        secret: editor.ui.publish.lrs_secret.clone(),
        activity_id_base: editor.ui.publish.lrs_activity_id_base.trim().to_owned(),
    }
}

fn commit_external_lrs_if_changed(editor: &mut Editor, enabled: bool) {
    if !matches!(
        editor.ui.publish.standard,
        PublishStandard::Scorm12 | PublishStandard::Scorm2004 | PublishStandard::Web
    ) {
        return;
    }
    let next = buffered_external_lrs(editor, enabled);
    let current = editor
        .session
        .course
        .editor
        .last_publish
        .as_ref()
        .and_then(|lp| lp.external_lrs.as_ref())
        .cloned()
        .unwrap_or_default();
    if next != current {
        let payload = if next.is_default() {
            serde_json::json!({ "external_lrs": serde_json::Value::Null })
        } else {
            serde_json::json!({ "external_lrs": next })
        };
        if editor.run("course.set_publish_settings", payload).is_some() {
            editor.ui.publish.lrs_synced_value = (!next.is_default()).then_some(next);
            editor.ui.publish.lrs_synced_rev = Some(editor.session.revision);
        }
    }
}

/// The "Works offline" choice of a Web or LMS package.
fn show_offline_choice(editor: &mut Editor, ui: &mut egui::Ui, busy: bool) {
    let mut offline = editor
        .session
        .course
        .editor
        .last_publish
        .as_ref()
        .is_some_and(|lp| lp.offline);
    ui.add_space(SPACE_SM);
    let toggle = crate::widgets::checkbox_enabled(
        ui,
        !busy,
        &mut offline,
        tl!("Works offline"),
        tl!("Wait for publishing to finish"),
    );
    if toggle.changed() {
        editor.run(
            "course.set_publish_settings",
            serde_json::json!({ "offline": offline }),
        );
    }
    if offline {
        let color = palette(ui.ctx()).text_secondary;
        ui.label(
            small(tl!(
                "The learner's browser downloads the whole package, media included, and keeps it. The course must be on an https address."
            ))
            .color(color),
        );
        ui.label(
            small(if editor.ui.publish.standard == PublishStandard::Web {
                tl!("After the first visit, the course can also be opened without a connection.")
            } else {
                tl!("Once open, the course plays on without a connection. It cannot be opened from the LMS without one.")
            })
            .color(color),
        );
    }
}

fn show_external_lrs_section(editor: &mut Editor, ui: &mut egui::Ui, busy: bool) {
    if !matches!(
        editor.ui.publish.standard,
        PublishStandard::Scorm12 | PublishStandard::Scorm2004 | PublishStandard::Web
    ) {
        return;
    }
    sync_lrs_buffers(editor);

    let p = palette(ui.ctx());
    let mut enabled = editor
        .session
        .course
        .editor
        .last_publish
        .as_ref()
        .and_then(|lp| lp.external_lrs.as_ref())
        .is_some_and(|lrs| lrs.enabled);

    section(ui, tl!("Learning record store"));
    let toggle = crate::widgets::checkbox_enabled(
        ui,
        !busy,
        &mut enabled,
        tl!("Also send xAPI statements to an LRS"),
        tl!("Wait for publishing to finish"),
    );
    if toggle.changed() {
        commit_external_lrs_if_changed(editor, enabled);
    }

    if !enabled {
        return;
    }

    ui.add_space(SPACE_SM);
    egui::Frame::new()
        .fill(p.warning.gamma_multiply(0.12))
        .stroke(egui::Stroke::new(1.0, p.warning.gamma_multiply(0.4)))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::same(6))
        .show(ui, |ui| {
            ui.label(
                small(tl!(
                    "The LRS key and secret are stored inside the published package and can be read by anyone with access to it. Use a scoped, write-only key that can only send statements for this course, never your account or admin key."
                ))
                .color(p.warning),
            );
        });

    ui.add_space(SPACE_SM);
    let default_activity_id = coursecraft_publish::activity_id_for(&editor.session.course.id);
    let mut commit_now = false;

    ui.add_enabled_ui(!busy, |ui| {
        let ep_lbl = tl!("Endpoint URL");
        let key_lbl = tl!("Key");
        let sec_lbl = tl!("Secret");
        let act_lbl = tl!("Activity ID base");
        let form = crate::dialog::Form::new(ui, &[ep_lbl, key_lbl, sec_lbl, act_lbl]);
        form.row(ui, ep_lbl, |ui, w| {
            let ep_resp = crate::widgets::text_field(
                ui,
                egui::TextEdit::singleline(&mut editor.ui.publish.lrs_endpoint)
                    .align(egui::Align2::LEFT_CENTER)
                    .hint_text(tl!("https://lrs.example.com/xapi/"))
                    .desired_width(w.min(240.0)),
            );
            if ep_resp.lost_focus() {
                commit_now = true;
            }
        });
        form.row(ui, key_lbl, |ui, w| {
            let key_resp = crate::widgets::text_field(
                ui,
                egui::TextEdit::singleline(&mut editor.ui.publish.lrs_key)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(w.min(240.0)),
            );
            if key_resp.lost_focus() {
                commit_now = true;
            }
        });
        form.row(ui, sec_lbl, |ui, w| {
            let sec_resp = crate::widgets::text_field(
                ui,
                egui::TextEdit::singleline(&mut editor.ui.publish.lrs_secret)
                    .align(egui::Align2::LEFT_CENTER)
                    .password(!editor.ui.publish.lrs_show_secret)
                    .desired_width((w - 60.0).clamp(80.0, 180.0)),
            );
            if sec_resp.lost_focus() {
                commit_now = true;
            }
            let toggle_label = if editor.ui.publish.lrs_show_secret {
                tl!("Hide")
            } else {
                tl!("Show")
            };
            if ui.button(toggle_label).clicked() {
                editor.ui.publish.lrs_show_secret = !editor.ui.publish.lrs_show_secret;
            }
        });
        form.row(ui, act_lbl, |ui, w| {
            let act_resp = crate::widgets::text_field(
                ui,
                egui::TextEdit::singleline(&mut editor.ui.publish.lrs_activity_id_base)
                    .align(egui::Align2::LEFT_CENTER)
                    .hint_text(default_activity_id)
                    .desired_width(w.min(240.0)),
            );
            if act_resp.lost_focus() {
                commit_now = true;
            }
        });
    })
    .response
    .on_disabled_hover_text(tl!("Wait for publishing to finish"));

    if commit_now {
        commit_external_lrs_if_changed(editor, enabled);
    }

    let draft = buffered_external_lrs(editor, enabled);
    if let Some(reason) = draft.validation_problem() {
        ui.add_space(SPACE_SM);
        ui.label(
            small(crate::i18n::translate_with(
                "LRS reporting will not run until fixed: {reason}.",
                &[("reason", reason)],
            ))
            .color(p.warning),
        );
    }
}

fn show_success_details(editor: &mut Editor, ui: &mut egui::Ui) {
    let p = palette(ui.ctx());
    let PublishPhase::Success {
        ref file_name,
        bytes,
    } = editor.ui.publish.phase
    else {
        return;
    };

    ui.label(
        RichText::new(crate::i18n::translate_with(
            "Published to {file_name}",
            &[("file_name", &crate::i18n::ltr(file_name))],
        ))
        .size(SIZE_BODY)
        .strong()
        .color(p.text),
    );
    ui.add_space(SPACE_SM);
    let megabytes = bytes as f64 / (1024.0 * 1024.0);
    ui.label(small(format!("{megabytes:.1} MB")).color(p.text_secondary));

    if let Some(ref status) = editor.ui.publish.status {
        ui.add_space(SPACE_SM);
        ui.label(small(status.clone()).color(p.danger));
    }

    if !editor.ui.publish.embedded_fonts.is_empty() {
        ui.add_space(SPACE_SM);
        ui.label(
            small(crate::i18n::translate_with(
                "Embedded fonts: {fonts}.",
                &[(
                    "fonts",
                    &crate::i18n::join_list(&editor.ui.publish.embedded_fonts),
                )],
            ))
            .color(p.text_secondary),
        );
    }

    if !editor.ui.publish.font_warnings.is_empty() {
        ui.add_space(SPACE_SM);
        for warning in &editor.ui.publish.font_warnings {
            use coursecraft_publish::FontWarning;
            let color = if matches!(warning, FontWarning::Licences) {
                p.text_secondary
            } else {
                p.warning
            };
            let message = match warning {
                FontWarning::Missing(family) => craft_i18n::fmt(
                    tl!("Learners without {family} will see Inter."),
                    &[("family", family)],
                ),
                FontWarning::Shaping(family) => craft_i18n::fmt(
                    tl!("CourseCraft included the full {family} font to preserve text shaping."),
                    &[("family", family)],
                ),
                FontWarning::NoSubsetting(family) => craft_i18n::fmt(
                    tl!("The licence for {family} requires the full font."),
                    &[("family", family)],
                ),
                FontWarning::SubsetFailed(family) => craft_i18n::fmt(
                    tl!(
                        "CourseCraft included the full {family} font because it could not create a subset."
                    ),
                    &[("family", family)],
                ),
                FontWarning::Uncovered { code, ch } => {
                    let code_text = format!("{code:04X}");
                    let ch_text = ch.to_string();
                    craft_i18n::fmt(
                        tl!(
                            "No bundled font can draw U+{code} ({ch}); it shows as an empty box unless the font is embedded"
                        ),
                        &[("code", &code_text), ("ch", &ch_text)],
                    )
                }
                FontWarning::UncoveredLabels(language) => craft_i18n::fmt(
                    tl!(
                        "No available font can draw all of the player's own labels in this course's language ({language}), so the player's labels are published in English. Add a font for that language to the course, or type the labels in Player › Text labels."
                    ),
                    &[("language", language)],
                ),
                FontWarning::Licences => tl!("Font licences are your responsibility.").to_owned(),
            };
            ui.label(small(message).color(color));
        }
    }

    if !editor.ui.publish.pending_save_fonts.is_empty() {
        ui.add_space(SPACE_SM);
        if ui.button(tl!("Save embedded fonts to project")).clicked() {
            let to_save = std::mem::take(&mut editor.ui.publish.pending_save_fonts);
            for (face, bytes) in to_save {
                if !editor
                    .media
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case(&face.src))
                {
                    editor.media.push(face.src.clone(), bytes);
                }
                let _ = editor.run(
                    "course.add_font",
                    serde_json::json!({
                        "family": face.family,
                        "style": face.style,
                        "weight": face.weight_value(),
                        "src": face.src,
                    }),
                );
            }
        }
    }

    ui.add_space(SPACE_SM);
    ui.label(small(editor.ui.publish.standard.upload_help()).color(p.text_secondary));
}

fn show_success_buttons(
    editor: &Editor,
    dialog: &mut DialogUi<'_>,
    requests: &mut Vec<EditorRequest>,
    close_after: &mut bool,
) {
    let standard = editor.ui.publish.standard;
    let mut actions = Actions::new().primary(tl!("Done"));
    let mut others = Vec::new();
    if !cfg!(target_arch = "wasm32") {
        actions = actions.other(tl!("Show in folder"));
        others.push(EditorRequest::ShowPublished);
        if !matches!(
            standard,
            PublishStandard::Review | PublishStandard::Cartridge
        ) {
            actions = actions.other(if standard == PublishStandard::Web {
                tl!("Open in browser")
            } else {
                tl!("Open in browser (preview, no LMS)")
            });
            others.push(EditorRequest::OpenPublishedInBrowser);
        }
    }
    match dialog.actions(actions) {
        Some(Action::Other(index)) => requests.extend(others.into_iter().nth(index)),
        Some(_) => *close_after = true,
        None => {}
    }
}

/// Clear any active Course Autopilot job and cached results.
pub(crate) fn clear_autopilot_results(editor: &mut Editor) {
    if let Some(mut job) = editor.autopilot_job.take() {
        job.cancel();
    }
    editor.ui.publish.autopilot_running = false;
    editor.ui.publish.autopilot_report = None;
    editor.ui.publish.autopilot_error = None;
    editor.ui.publish.autopilot_revision = None;
    editor.ui.publish.autopilot_standard = None;
}

fn sync_autopilot(editor: &mut Editor, ctx: &egui::Context) {
    let revision_stale = editor
        .ui
        .publish
        .autopilot_revision
        .is_some_and(|rev| rev != editor.session.revision);
    let standard_stale = editor
        .ui
        .publish
        .autopilot_standard
        .is_some_and(|std| std != editor.ui.publish.standard);
    if revision_stale || standard_stale {
        clear_autopilot_results(editor);
    }

    if let Some(job) = editor.autopilot_job.as_mut() {
        if let Some(result) = job.poll() {
            editor.autopilot_job = None;
            editor.ui.publish.autopilot_running = false;
            match result {
                Ok(report) => {
                    editor.ui.publish.autopilot_report = Some(report);
                    editor.ui.publish.autopilot_error = None;
                }
                Err(err) => {
                    editor.ui.publish.autopilot_report = None;
                    editor.ui.publish.autopilot_error = Some(err);
                }
            }
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            #[cfg(target_arch = "wasm32")]
            ctx.request_repaint();
        }
    }
}

/// Whether Test course applies to what is being published.
fn tests_course(editor: &Editor) -> bool {
    match editor.ui.publish.destination {
        // A cartridge has no player to test.
        PublishDestination::Lms => editor.ui.publish.standard != PublishStandard::Cartridge,
        PublishDestination::Web => true,
        _ => false,
    }
}

/// The footer's Test course button.
fn show_test_course_button(editor: &mut Editor, ui: &mut egui::Ui, validation_errors: usize) {
    let reason = if validation_errors > 0 {
        tl!("Fix validation problems before testing")
    } else {
        tl!("Testing course…")
    };
    let enabled = validation_errors == 0 && !editor.ui.publish.autopilot_running;
    if ui
        .add_enabled(enabled, egui::Button::new(tl!("Test course")))
        .on_hover_text(tl!(
            "Play the course through by itself and report what happens"
        ))
        .on_disabled_hover_text(reason)
        .clicked()
    {
        let publish_standard = editor.ui.publish.standard;
        let standard = LmsTestStandard::from_publish_stem(publish_standard.file_stem());
        let opts = AutopilotOptions {
            standard,
            ..AutopilotOptions::default()
        };
        editor.ui.publish.autopilot_report = None;
        editor.ui.publish.autopilot_error = None;
        editor.ui.publish.autopilot_revision = Some(editor.session.revision);
        editor.ui.publish.autopilot_standard = Some(publish_standard);
        editor.ui.publish.autopilot_running = true;
        editor.autopilot_job = Some(AutopilotJob::start(
            editor.session.course.clone(),
            opts,
            ui.ctx().clone(),
        ));
        ui.ctx().request_repaint();
    }
}

/// Test course while it runs, then what it found.
fn show_autopilot_result(editor: &mut Editor, ui: &mut egui::Ui) {
    let p = palette(ui.ctx());
    if editor.ui.publish.autopilot_running {
        ui.horizontal(|ui| {
            crate::widgets::spinner(ui);
            ui.label(tl!("Testing course…"));
            if ui.button(tl!("Cancel")).clicked() {
                clear_autopilot_results(editor);
            }
        });
    }
    if let Some(ref err) = editor.ui.publish.autopilot_error {
        ui.add_space(SPACE_SM);
        ui.label(small(crate::i18n::t_msg(err)).color(p.danger));
    }

    if let Some(report) = editor.ui.publish.autopilot_report.clone() {
        show_autopilot_report(editor, ui, &report);
    }
}

fn show_autopilot_report(editor: &mut Editor, ui: &mut egui::Ui, report: &AutopilotReport) {
    let p = palette(ui.ctx());
    ui.add_space(SPACE_SM);
    let summary_color = if report.passed { p.text } else { p.danger };
    let summary: Vec<String> = report
        .summary_parts()
        .iter()
        .map(|part| crate::i18n::t_msg(part))
        .collect();
    ui.label(small(summary.join(", ")).color(summary_color));

    for v in report.lms_violations.iter().take(5) {
        let line = crate::i18n::translate_with(
            "{element} — {message}",
            &[
                ("element", &v.element),
                ("message", &crate::i18n::t_msg(&v.message)),
            ],
        );
        ui.label(small(line).color(p.danger));
    }
    if report.lms_violations.len() > 5 {
        let extra = report.lms_violations.len() - 5;
        ui.label(
            small(crate::i18n::trn_count(
                extra,
                "+ {n} more LMS problem",
                "+ {n} more LMS problems",
            ))
            .color(p.danger),
        );
    }

    let mut seen_stuck: Vec<(&str, &str)> = Vec::new();
    for stuck in &report.stuck_slides {
        let key = (stuck.slide_id.as_str(), stuck.reason.as_str());
        if seen_stuck.contains(&key) {
            continue;
        }
        seen_stuck.push(key);
        let display_title = if !stuck.slide_title.trim().is_empty() {
            stuck.slide_title.as_str()
        } else if !stuck.slide_id.trim().is_empty() {
            stuck.slide_id.as_str()
        } else {
            tl!("Untitled slide")
        };
        let label = crate::i18n::translate_with(
            "Go to slide \"{title}\" — {reason}",
            &[
                ("title", display_title),
                ("reason", &crate::i18n::t_msg(&stuck.reason)),
            ],
        );
        if editor.session.course.play_slide(&stuck.slide_id).is_some() {
            if ui.button(label).clicked() {
                crate::doc_tabs::open_slide(editor, &stuck.slide_id);
                crate::doc_tabs::sync(editor);
                // The window covers the slide to correct.
                editor.ui.publish.open = false;
            }
        } else {
            ui.label(small(label).color(p.danger));
        }
    }

    for note in &report.manual_tests {
        let text = match note.slide_title.as_deref() {
            Some(title) => crate::i18n::translate_with(
                "{title}: {reason} — needs a manual test",
                &[
                    ("title", title),
                    ("reason", &crate::i18n::t_msg(&note.reason)),
                ],
            ),
            None => crate::i18n::translate_with(
                "{reason} — needs a manual test",
                &[("reason", &crate::i18n::t_msg(&note.reason))],
            ),
        };
        ui.label(small(text).color(p.text_secondary));
    }
}

/// Returns `(container_label, object_label)` for each untrusted folder web object
/// in the publishable scope (scenes, masters, and question banks; excludes templates).
pub(crate) fn untrusted_folder_web_objects(course: &Course) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut collect_slide = |slide: &coursecraft_course::Slide| {
        let container_label = if slide.title.trim().is_empty() {
            slide.id.clone()
        } else {
            slide.title.clone()
        };
        let mut check_objects = |objects: &[coursecraft_course::Object]| {
            for obj in objects {
                if let coursecraft_course::ObjectKind::Web {
                    source: coursecraft_course::WebSource::Folder { path, entry },
                    trusted: false,
                    single_file: false,
                } = &obj.kind
                    && !std::path::Path::new(entry)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
                {
                    let obj_label = if obj.name.trim().is_empty() {
                        path.clone()
                    } else {
                        obj.name.clone()
                    };
                    out.push((container_label.clone(), obj_label));
                }
            }
        };
        check_objects(&slide.objects);
        for layer in &slide.layers {
            check_objects(&layer.objects);
        }
    };
    for scene in &course.scenes {
        for slide in &scene.slides {
            collect_slide(slide);
        }
    }
    for master in &course.masters {
        collect_slide(master);
    }
    for bank in &course.banks {
        for slide in &bank.slides {
            collect_slide(slide);
        }
    }
    out
}

/// Returns `(container_label, object_label)` for each folder web object whose
/// entry is a PDF and whose folder holds other files. Publish shows such a PDF
/// inside the normal iframe sandbox, which blocks the PDF viewer in Chrome and
/// Edge; a folder with only the PDF is shown without a sandbox. `media` lists
/// the media names the editor holds.
pub(crate) fn pdf_folders_with_other_files<'a>(
    course: &Course,
    media: impl Iterator<Item = &'a str> + Clone,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut collect_slide = |slide: &coursecraft_course::Slide| {
        let container_label = if slide.title.trim().is_empty() {
            slide.id.clone()
        } else {
            slide.title.clone()
        };
        let mut check_objects = |objects: &[coursecraft_course::Object]| {
            for obj in objects {
                if let coursecraft_course::ObjectKind::Web {
                    source: coursecraft_course::WebSource::Folder { path, entry },
                    ..
                } = &obj.kind
                    && std::path::Path::new(entry)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
                {
                    let prefix = format!("{path}/");
                    if media.clone().filter(|src| src.starts_with(&prefix)).count() > 1 {
                        let obj_label = if obj.name.trim().is_empty() {
                            path.clone()
                        } else {
                            obj.name.clone()
                        };
                        out.push((container_label.clone(), obj_label));
                    }
                }
            }
        };
        check_objects(&slide.objects);
        for layer in &slide.layers {
            check_objects(&layer.objects);
        }
    };
    for scene in &course.scenes {
        for slide in &scene.slides {
            collect_slide(slide);
        }
    }
    for master in &course.masters {
        collect_slide(master);
    }
    for bank in &course.banks {
        for slide in &bank.slides {
            collect_slide(slide);
        }
    }
    out
}
