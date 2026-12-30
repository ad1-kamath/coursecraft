//! Pure, cross-platform unsaved-changes state machine for the web editor.

use coursecraft_ui_egui::{Editor, ExampleId, TemplateId};

/// Result of an asynchronous browser file picker or drop operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebImportMsg {
    /// A file was picked or dropped with `(name, bytes)`.
    File(String, Vec<u8>),
    /// Multiple picture files were picked to add as states on an image object.
    StatePictures {
        slide: String,
        object: String,
        files: Vec<(String, Vec<u8>)>,
    },
    /// The file picker was cancelled by the user.
    Cancelled,
}

/// Whether an opened or dropped file is a theme pack: a `.cctheme` name, or a pack
/// that was given a project's extension.
#[must_use]
pub fn is_theme_pack_upload(name: &str, bytes: &[u8]) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".cctheme")
        || ((lower.ends_with(".ccraft") || lower.ends_with(".zip"))
            && coursecraft_format::holds_theme_pack(std::io::Cursor::new(bytes)))
}

/// Open bytes chosen from "Open theme pack…" (or a dropped theme pack) in the browser.
/// Strictly parses the bytes as a theme pack and never replaces the open course.
pub fn open_web_theme_pack_bytes(editor: &mut Editor, bytes: &[u8]) {
    editor.open_theme_pack(coursecraft_ui_egui::load_pack(bytes), true);
}

/// Whether the browser `beforeunload` guard should warn about unsaved changes.
#[must_use]
pub fn should_warn_before_unload(dirty: bool, showing_welcome_without_course: bool) -> bool {
    dirty && !showing_welcome_without_course
}

/// Resolve one [`WebImportMsg`]: clear any pending image/media replacement pick on
/// cancellation, process a state-pictures batch directly, or return the
/// picked/dropped `(name, bytes)` while leaving `pending_image_pick` intact for
/// the importer to consume.
pub fn resolve_web_import_msg(editor: &mut Editor, msg: WebImportMsg) -> Option<(String, Vec<u8>)> {
    match msg {
        WebImportMsg::Cancelled => {
            editor.pending_image_pick = None;
            None
        }
        WebImportMsg::StatePictures {
            slide,
            object,
            files,
        } => {
            editor.add_states_from_pictures(&slide, &object, &files);
            None
        }
        WebImportMsg::File(name, bytes) => Some((name, bytes)),
    }
}

/// Course-replacing actions in the web editor that require confirmation when dirty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebPendingAction {
    /// Start a new blank course.
    New,
    /// Open a `.ccraft` or `course.json` file from disk.
    Open,
    /// Open one of the built-in example courses.
    OpenExample(ExampleId),
    /// Open one of the built-in starter templates.
    OpenTemplate(TemplateId),
    /// Start a guided tutorial in a new practice course.
    StartTutorial(&'static str),
    /// Import a PowerPoint (`.pptx`) file.
    ImportPptx,
    /// Import a SCORM package (`.zip`).
    ImportScorm,
    /// Open a dropped `.ccraft` project buffered in `WebUnsavedState::pending_drop`.
    OpenDroppedProject,
    /// Import a dropped `.pptx` deck buffered in `WebUnsavedState::pending_drop`.
    ImportDroppedPptx,
    /// Import a dropped SCORM package buffered in `WebUnsavedState::pending_drop`.
    ImportDroppedScorm,
}

/// Tracks unsaved-changes revision and any pending course-replacing action on the web.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebUnsavedState {
    /// Session revision at the last save, load, or reset.
    pub saved_revision: u64,
    /// Display name of the last saved or opened project file, if any.
    pub file_name: Option<String>,
    /// Action waiting for user confirmation in the `"Save changes?"` modal.
    pub pending: Option<WebPendingAction>,
    /// Dropped `(name, bytes)` payload waiting for confirmation in the `"Save changes?"` modal.
    pub pending_drop: Option<(String, Vec<u8>)>,
    /// Whether the one-time browser download save notice has been seen/dismissed.
    pub download_notice_shown: bool,
    /// Whether the one-time browser download save notice modal is currently open.
    pub show_download_notice: bool,
}

impl WebUnsavedState {
    /// Create a clean state at `revision` with no file name or pending action.
    #[must_use]
    pub fn new(revision: u64) -> Self {
        Self {
            saved_revision: revision,
            file_name: None,
            pending: None,
            pending_drop: None,
            download_notice_shown: false,
            show_download_notice: false,
        }
    }

    /// Whether the current session `revision` differs from the last saved/loaded revision.
    #[must_use]
    pub fn is_dirty(&self, revision: u64) -> bool {
        revision != self.saved_revision
    }

    /// Display name shown in the status bar and unsaved-changes prompt.
    #[must_use]
    pub fn file_name_display(&self) -> &str {
        self.file_name.as_deref().unwrap_or("Untitled")
    }

    /// Record `revision` as saved (keeping any existing file name).
    pub fn mark_saved(&mut self, revision: u64) {
        self.saved_revision = revision;
    }

    /// Record `revision` as saved under `file_name`.
    pub fn mark_saved_as(&mut self, revision: u64, file_name: impl Into<String>) {
        self.saved_revision = revision;
        self.file_name = Some(file_name.into());
    }

    /// Reset to a clean, untitled state at `revision` (e.g. after New, Example, or Template).
    pub fn reset_for_new(&mut self, revision: u64) {
        self.saved_revision = revision;
        self.file_name = None;
    }

    /// Mark the course dirty after importing a PowerPoint deck (mirrors desktop).
    pub fn mark_dirty_after_import(&mut self) {
        self.saved_revision = u64::MAX;
        self.file_name = None;
    }

    /// Return `Some(action)` to run immediately when clean, or store `pending` and return
    /// `None` when dirty so the confirmation modal can ask first.
    pub fn request_or_run(
        &mut self,
        action: WebPendingAction,
        revision: u64,
    ) -> Option<WebPendingAction> {
        if self.is_dirty(revision) {
            self.pending_drop = None;
            self.pending = Some(action);
            None
        } else {
            Some(action)
        }
    }

    /// Buffer a dropped `(name, bytes)` payload and either return `Some((name, bytes))`
    /// immediately when clean, or store `action` + `pending_drop` and return `None` when dirty.
    pub fn request_dropped_or_run(
        &mut self,
        action: WebPendingAction,
        name: String,
        bytes: Vec<u8>,
        revision: u64,
    ) -> Option<(String, Vec<u8>)> {
        if self.is_dirty(revision) {
            self.pending_drop = Some((name, bytes));
            self.pending = Some(action);
            None
        } else {
            Some((name, bytes))
        }
    }

    /// Take and clear any pending action (e.g. after Save or Don't Save).
    pub fn take_pending(&mut self) -> Option<WebPendingAction> {
        self.pending.take()
    }

    /// Take and clear any buffered dropped file payload.
    pub fn take_pending_drop(&mut self) -> Option<(String, Vec<u8>)> {
        self.pending_drop.take()
    }

    /// Clear any pending action without running it (Cancel / Escape).
    pub fn cancel(&mut self) {
        self.pending = None;
        self.pending_drop = None;
    }

    /// Record that a browser download save just succeeded, opening the one-time
    /// notice if it has not been shown/dismissed yet.
    pub fn record_download_save(&mut self) {
        if !self.download_notice_shown {
            self.show_download_notice = true;
        }
    }

    /// Dismiss the one-time download save notice and mark it as seen.
    pub fn dismiss_download_notice(&mut self) {
        self.show_download_notice = false;
        self.download_notice_shown = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_course::Course;
    use coursecraft_ui_egui::PendingImagePick;

    const HELLO_JSON: &str = include_str!("../../../examples/hello-course/course.json");

    #[test]
    fn m54_i02_beforeunload_guard_tracks_dirty_state() {
        assert!(!should_warn_before_unload(false, false));
        assert!(!should_warn_before_unload(false, true));
        assert!(!should_warn_before_unload(true, true));
        assert!(should_warn_before_unload(true, false));

        let course = Course::from_json(HELLO_JSON).expect("hello course parses");
        let mut editor = Editor::new(course);
        let mut unsaved = WebUnsavedState::new(editor.session.revision);

        let dirty = unsaved.is_dirty(editor.session.revision);
        let welcome_no_course = editor.ui.show_welcome && !editor.ui.has_loaded_course;
        assert!(!should_warn_before_unload(dirty, welcome_no_course));

        editor.session.revision += 1;
        let dirty = unsaved.is_dirty(editor.session.revision);
        assert!(should_warn_before_unload(dirty, false));

        editor.ui.show_welcome = true;
        editor.ui.has_loaded_course = false;
        let welcome_no_course = editor.ui.show_welcome && !editor.ui.has_loaded_course;
        assert!(!should_warn_before_unload(dirty, welcome_no_course));

        unsaved.mark_saved(editor.session.revision);
        assert!(!should_warn_before_unload(
            unsaved.is_dirty(editor.session.revision),
            false
        ));
    }

    #[test]
    fn m54_i02_cancelled_pick_message_clears_pending_image_pick() {
        let course = Course::from_json(HELLO_JSON).expect("hello course parses");
        let mut editor = Editor::new(course);
        editor.pending_image_pick = Some(PendingImagePick::ReplaceObject("obj-1".to_owned()));

        let picked = resolve_web_import_msg(
            &mut editor,
            WebImportMsg::File("photo.png".to_owned(), vec![1, 2, 3]),
        );
        assert_eq!(picked, Some(("photo.png".to_owned(), vec![1, 2, 3])));
        assert_eq!(
            editor.pending_image_pick,
            Some(PendingImagePick::ReplaceObject("obj-1".to_owned())),
            "a picked file must leave pending_image_pick intact for import_* to consume"
        );

        let cancelled = resolve_web_import_msg(&mut editor, WebImportMsg::Cancelled);
        assert!(cancelled.is_none());
        assert!(editor.pending_image_pick.is_none());
    }

    #[test]
    fn m69_s10_web_download_notice_shows_once_until_dismissed() {
        let mut unsaved = WebUnsavedState::new(1);
        assert!(!unsaved.download_notice_shown);
        assert!(!unsaved.show_download_notice);

        // First save triggers the one-time notice.
        unsaved.record_download_save();
        assert!(unsaved.show_download_notice);
        assert!(!unsaved.download_notice_shown);

        // Dismissing marks it seen and hides the modal.
        unsaved.dismiss_download_notice();
        assert!(!unsaved.show_download_notice);
        assert!(unsaved.download_notice_shown);

        // Subsequent saves do not re-open the notice.
        unsaved.record_download_save();
        assert!(!unsaved.show_download_notice);
    }

    #[test]
    fn m69_s10_web_shortcut_guard_allows_ctrl_alt_n() {
        assert!(crate::wasm_app::should_prevent_browser_file_shortcut(
            true, true, false, "n"
        ));
        assert!(crate::wasm_app::should_prevent_browser_file_shortcut(
            true, true, false, "N"
        ));
        assert!(!crate::wasm_app::should_prevent_browser_file_shortcut(
            true, true, true, "n"
        ));
        assert!(!crate::wasm_app::should_prevent_browser_file_shortcut(
            true, true, false, "s"
        ));
    }

    #[test]
    fn m96_t6_web_import_msg_state_pictures_round_trips() {
        const TINY_PNG: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let course = Course::from_json(
            &serde_json::json!({
                "schema_version": 1,
                "id": "c-web-t6",
                "title": "Web T6",
                "slide_size": { "w": 1280, "h": 720 },
                "scenes": [{
                    "id": "sc1",
                    "title": "Scene",
                    "slides": [{
                        "id": "s1",
                        "title": "Slide",
                        "objects": [{
                            "id": "img1",
                            "name": "Photo",
                            "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 150.0 },
                            "kind": { "type": "image", "src": "media/base.png", "alt": "" }
                        }]
                    }]
                }]
            })
            .to_string(),
        )
        .expect("course parses");
        let mut editor = Editor::new(course);
        editor.pending_image_pick = Some(PendingImagePick::ReplaceObject("other".to_owned()));

        let res = resolve_web_import_msg(
            &mut editor,
            WebImportMsg::StatePictures {
                slide: "s1".to_owned(),
                object: "img1".to_owned(),
                files: vec![
                    ("Hover.png".to_owned(), TINY_PNG.to_vec()),
                    ("custom.png".to_owned(), TINY_PNG.to_vec()),
                ],
            },
        );
        assert!(res.is_none());
        assert_eq!(
            editor.pending_image_pick,
            Some(PendingImagePick::ReplaceObject("other".to_owned())),
            "StatePictures must leave pending_image_pick intact"
        );
        let (obj, _) = editor
            .session
            .course
            .slide("s1")
            .and_then(|s| s.object("img1"))
            .expect("img1");
        let names: Vec<&str> = obj.states.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["hover", "custom"]);
    }
}
