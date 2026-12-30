//! Editor UI state split into session-persistent [`UiState`] and per-project
//! [`CourseUiState`].
//!
//! [`UiState`] implements [`std::ops::Deref`] and [`std::ops::DerefMut`] to
//! [`CourseUiState`], so callers using `editor.ui.<field>` continue to work
//! unchanged while [`crate::Editor::replace_course`] can reset per-project
//! state in one assignment (`self.ui.course = CourseUiState::default()`).

use crate::{
    AiAssessState, AiPanelState, AiSettingsState, AiWriteState, AltTextState, CaptionsState,
    CourseMapState, CourseSettingsState, DocumentDialogState, ElevenLabsState, ExportJobView,
    LayerSettingsState, LayersState, PropertiesState, PropertiesTab, PublishState, QuestionState,
    ReviewFormat, ReviewOptionsView, SpeechSource, SpeechState, StatesState, ThemeDialogState,
    TimelineState, TranslateState, TriggerFormState, TriggersState, VariablesState, VideoCaptions,
    anim_preview, audio_editor, canvas, captions_editor, clipboard, command_search, doc_tabs, dock,
    file_page, find, focus_order, format_painter, hover_preview, insert_text, media_library,
    panels, preferences, record_narration, record_webcam, report, ribbon, rulers,
    slide_size_dialog, slides, snap, spell_check, sync_narration, version_history, video_editor,
};
use coursecraft_course::{Course, FontStyle, ShapeKind, shape_label};

/// `(slide, object, selection_range, cursor_pos)` captured from an active inline text edit.
pub type InlineEditSelection = (String, String, Option<(usize, usize)>, usize);

/// An installed font family offered by the picker. No file paths cross into
/// the editor; the app shell keeps those and imports the faces on request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemFontChoice {
    pub name: String,
    pub embedding_restricted: bool,
}

/// Status-bar and Fonts-window note for a font that restricts embedding.
pub const RESTRICTED_FONT_NOTE: &str = "This font's maker restricts embedding. Check your licence allows using it in a published course.";

/// A local folder awaiting an entry HTML file choice in the web insert dialog.
#[derive(Debug, Clone)]
pub struct PendingWebFolder {
    pub path: String,
    pub entries: Vec<String>,
    pub files: Vec<(String, Vec<u8>)>,
}

/// A content placeholder clicked on a slide, waiting for its text-or-picture choice.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceholderChoice {
    /// The slide being edited.
    pub slide: String,
    /// The master placeholder object id.
    pub placeholder: String,
    /// Where the choice menu opens (screen space).
    pub pos: egui::Pos2,
    /// The egui pass that opened the menu (0 until the canvas stamps it), so the
    /// opening click does not itself count as a click-away.
    pub pass: u64,
}

/// Summary of a validation issue parsed from `course.validate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssueSummary {
    pub severity: String,
    pub path: String,
    pub message: String,
    pub objects: Vec<String>,
}

/// Summary of one accessibility finding parsed from `course.audit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditFindingSummary {
    pub severity: String,
    pub check: String,
    pub criterion: String,
    pub slide: Option<String>,
    pub object: Option<String>,
    pub objects: Vec<String>,
    pub message: String,
    pub fix: String,
}

/// Which editor area the last interaction or keyboard focus belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveArea {
    #[default]
    Canvas,
    Navigator,
}

/// The last arrow-key nudge: what it moved and when, to merge a held key's
/// repeats into one undo step.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NudgeBurst {
    /// Session revision right after the nudge.
    pub revision: u64,
    /// Slide and objects that moved.
    pub slide: String,
    pub ids: Vec<String>,
    /// `UiState::current_time` of the nudge.
    pub time: f64,
    /// The keys resized the objects instead of moving them.
    pub resize: bool,
}

/// A drawing tool in the gallery's Draw group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrawTool {
    Line,
    Arrow,
    ElbowConnector,
    CurvedConnector,
    Curve,
    Freeform,
    Scribble,
    /// Animations › Add Motion Path ▾ › Draw Path: not an object, a path of the selected one.
    MotionPath,
}

impl DrawTool {
    /// Every tool that draws an object, in gallery order.
    pub const ALL: &'static [Self] = &[
        Self::Line,
        Self::Arrow,
        Self::ElbowConnector,
        Self::CurvedConnector,
        Self::Curve,
        Self::Freeform,
        Self::Scribble,
    ];

    /// Plain-English tooltip and gallery label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Arrow => "Arrow",
            Self::ElbowConnector => "Elbow connector",
            Self::CurvedConnector => "Curved connector",
            Self::Curve => "Curve",
            Self::Freeform => "Freeform",
            Self::Scribble => "Scribble",
            Self::MotionPath => "Motion path",
        }
    }

    /// Base object name, before the counter.
    #[must_use]
    pub const fn base_name(self) -> &'static str {
        self.label()
    }

    /// Whether the tool draws by pressing and dragging straight to an end.
    #[must_use]
    pub const fn is_drag(self) -> bool {
        matches!(
            self,
            Self::Line | Self::Arrow | Self::ElbowConnector | Self::CurvedConnector
        )
    }
}

/// Tools available for inserting objects on the canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum PlacementTool {
    TextBox,
    Button,
    Shape(ShapeKind),
    /// Insert › Spotlight with nothing selected: a standalone spotlight with this hole shape.
    Spotlight(ShapeKind),
    /// Insert › Interactive › Hotspot: standalone invisible clickable area.
    Hotspot(coursecraft_course::HotspotObjectShape),
    Draw(DrawTool),
    Image {
        src: String,
        natural_size: (f32, f32),
    },
    Audio {
        src: String,
    },
    Video {
        src: String,
    },
    Lottie {
        src: String,
        natural_size: (f32, f32),
    },
}

impl PlacementTool {
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::TextBox => "Text box".to_owned(),
            Self::Button => "Button".to_owned(),
            Self::Shape(kind) => shape_label(*kind).to_owned(),
            Self::Spotlight(_) => "Spotlight".to_owned(),
            Self::Hotspot(_) => "Hotspot".to_owned(),
            Self::Draw(tool) => tool.label().to_owned(),
            Self::Image { .. } => "Image".to_owned(),
            Self::Audio { .. } => "Audio".to_owned(),
            Self::Video { .. } => "Video".to_owned(),
            Self::Lottie { .. } => "Lottie".to_owned(),
        }
    }
}

/// An image being cropped on the canvas.
///
/// The working window lives here until the user applies it; the course only
/// changes when Apply issues one `object.set_crop` command.
#[derive(Debug, Clone, PartialEq)]
pub struct CropSession {
    pub slide: String,
    pub object: String,
    pub edit: crate::crop::CropEdit,
    /// The working state when crop mode opened. Applying is a no-op while the
    /// edit still matches it, so entering and leaving never writes anything.
    pub entry: crate::crop::CropEdit,
    /// Course revision when the session opened; any undo, redo or replace
    /// bumps it and makes the working window stale.
    pub revision: u64,
}

/// Active canvas state-editing session (`M29` Slice 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateEditSession {
    pub slide_id: String,
    pub object_id: String,
    pub state_name: String,
    pub selected_extra: Option<String>,
}

impl StateEditSession {
    #[must_use]
    pub fn is_normal(&self) -> bool {
        self.state_name == "normal"
    }

    #[must_use]
    pub fn is_custom(&self) -> bool {
        self.state_name != "normal"
    }
}

/// Cached composed draw items for the main authoring canvas.
#[derive(Debug)]
pub(crate) struct CanvasComposeCache {
    key: Option<CanvasComposeKey>,
    items: std::sync::Arc<[coursecraft_render::DrawItem]>,
}

impl Default for CanvasComposeCache {
    fn default() -> Self {
        Self {
            key: None,
            items: std::sync::Arc::from([]),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InlineEditTargetKey {
    object: String,
    cell: Option<(usize, usize)>,
    is_extra: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InlineEditTargetRef<'a> {
    pub(crate) object: &'a str,
    pub(crate) cell: Option<(usize, usize)>,
    pub(crate) is_extra: bool,
}

impl InlineEditTargetKey {
    fn from_ref(target: InlineEditTargetRef<'_>) -> Self {
        Self {
            object: target.object.to_owned(),
            cell: target.cell,
            is_extra: target.is_extra,
        }
    }

    fn as_ref(&self) -> InlineEditTargetRef<'_> {
        InlineEditTargetRef {
            object: self.object.as_str(),
            cell: self.cell,
            is_extra: self.is_extra,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CanvasComposeKey {
    revision: u64,
    slide_id: String,
    layer: Option<String>,
    extra_layers: Vec<String>,
    base_slide_view: coursecraft_course::BaseSlideView,
    selected_marker_id: Option<String>,
    preview_state: Option<(String, String)>,
    editing_state: Option<String>,
    inline_edit_target: Option<InlineEditTargetKey>,
    media_fingerprint: (usize, u64),
    hover_preview_key: Option<hover_preview::HoverPreviewKey>,
    drag_preview_seq: Option<u64>,
}

impl CanvasComposeCache {
    #[cfg(test)]
    pub(crate) fn items(&self) -> &[coursecraft_render::DrawItem] {
        &self.items
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_if_matching(
        &self,
        revision: u64,
        slide_id: &str,
        layer: Option<&str>,
        extra_layers: &[String],
        base_slide_view: coursecraft_course::BaseSlideView,
        selected_marker_id: Option<&str>,
        preview_state: Option<(&str, &str)>,
        editing_state: Option<&str>,
        inline_edit_target: Option<InlineEditTargetRef<'_>>,
        media_fingerprint: (usize, u64),
        hover_preview_key: Option<&hover_preview::HoverPreviewKey>,
        drag_preview_seq: Option<u64>,
    ) -> Option<std::sync::Arc<[coursecraft_render::DrawItem]>> {
        let key = self.key.as_ref()?;
        let matches = key.revision == revision
            && key.slide_id == slide_id
            && key.layer.as_deref() == layer
            && key.extra_layers.as_slice() == extra_layers
            && key.base_slide_view == base_slide_view
            && key.selected_marker_id.as_deref() == selected_marker_id
            && key
                .preview_state
                .as_ref()
                .map(|(obj, state)| (obj.as_str(), state.as_str()))
                == preview_state
            && key.editing_state.as_deref() == editing_state
            && key
                .inline_edit_target
                .as_ref()
                .map(InlineEditTargetKey::as_ref)
                == inline_edit_target
            && key.media_fingerprint == media_fingerprint
            && key.hover_preview_key.as_ref() == hover_preview_key
            && key.drag_preview_seq == drag_preview_seq;
        matches.then(|| std::sync::Arc::clone(&self.items))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn store(
        &mut self,
        revision: u64,
        slide_id: &str,
        layer: Option<&str>,
        extra_layers: Vec<String>,
        base_slide_view: coursecraft_course::BaseSlideView,
        selected_marker_id: Option<&str>,
        preview_state: Option<(&str, &str)>,
        editing_state: Option<&str>,
        inline_edit_target: Option<InlineEditTargetRef<'_>>,
        media_fingerprint: (usize, u64),
        hover_preview_key: Option<hover_preview::HoverPreviewKey>,
        drag_preview_seq: Option<u64>,
        items: std::sync::Arc<[coursecraft_render::DrawItem]>,
    ) {
        self.key = Some(CanvasComposeKey {
            revision,
            slide_id: slide_id.to_owned(),
            layer: layer.map(str::to_owned),
            extra_layers,
            base_slide_view,
            selected_marker_id: selected_marker_id.map(str::to_owned),
            preview_state: preview_state.map(|(obj, state)| (obj.to_owned(), state.to_owned())),
            editing_state: editing_state.map(str::to_owned),
            inline_edit_target: inline_edit_target.map(InlineEditTargetKey::from_ref),
            media_fingerprint,
            hover_preview_key,
            drag_preview_seq,
        });
        self.items = items;
    }
}

/// Cached per-revision / per-media-count lists for the Properties panel.
#[derive(Debug, Default)]
pub struct PropertiesListCache {
    revision: SyncRevision,
    media_count: usize,
    pub media_names: Vec<String>,
    pub slides: Vec<(String, String)>,
    pub font_families: Vec<String>,
}

impl PropertiesListCache {
    /// Ensure the cached lists match `revision`, `media`, and `course`.
    pub fn ensure(
        &mut self,
        revision: u64,
        course: &Course,
        media: &[(String, std::sync::Arc<[u8]>)],
    ) {
        if self.revision.is(revision) && self.media_count == media.len() {
            return;
        }
        self.revision.set(revision);
        self.media_count = media.len();
        self.media_names = media.iter().map(|(name, _)| name.clone()).collect();
        self.slides = course
            .slides()
            .map(|s| (s.id.clone(), s.title.clone()))
            .collect();
        self.font_families = course
            .font_families()
            .into_iter()
            .map(str::to_owned)
            .collect();
    }
}

/// Cached `media_references` for the Media Library window, keyed by revision.
#[derive(Debug)]
pub struct MediaRefsCache {
    revision: SyncRevision,
    pub references: std::sync::Arc<[coursecraft_course::MediaReference]>,
}

impl Default for MediaRefsCache {
    fn default() -> Self {
        Self {
            revision: SyncRevision::default(),
            references: std::sync::Arc::from([]),
        }
    }
}

impl MediaRefsCache {
    /// Ensure `references` matches `revision` and `course`.
    pub fn ensure(&mut self, revision: u64, course: &Course) {
        if self.revision.is(revision) {
            return;
        }
        self.revision.set(revision);
        self.references = std::sync::Arc::from(coursecraft_course::media_references(course));
    }
}

/// Revision a UI state was last synced to. Defaults to "never synced" (`u64::MAX`) so the
/// first frame always syncs, even for a freshly opened course at revision 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncRevision(u64);

impl Default for SyncRevision {
    fn default() -> Self {
        Self(u64::MAX)
    }
}

impl SyncRevision {
    /// True when already synced to `revision`.
    #[must_use]
    pub fn is(&self, revision: u64) -> bool {
        self.0 == revision
    }

    /// Record that the state is synced to `revision`.
    pub fn set(&mut self, revision: u64) {
        self.0 = revision;
    }
}

/// Per-project transient UI state. Reset in one assignment in
/// [`crate::Editor::replace_course`].
pub struct CourseUiState {
    /// Vertical scroll offset of the slides panel (tracked for tests).
    pub slides_scroll_y: f32,
    /// Height of the slides panel's scroll content last frame (tracked for tests: it must
    /// not change with the scroll offset).
    pub slides_content_height: f32,
    /// Slide id last scrolled into view in the slides panel.
    pub slides_scrolled_to: Option<String>,
    /// Scene/slide order at the last seen revision, for keeping place on delete/undo.
    pub(crate) last_known_slides: Vec<(String, Vec<String>)>,
    /// True when the last mutating command was `edit.undo` or `edit.redo`.
    pub(crate) pending_undo_redo: bool,
    /// The last arrow-key nudge, so a held key stays one undo step.
    pub(crate) nudge_burst: Option<NudgeBurst>,
    /// The slide and id of the shape just drawn: while it stays the only selected object,
    /// typing goes into it.
    pub(crate) fresh_shape: Option<(String, String)>,
    /// The slide at the moving end of a Shift+arrow range in the slide list.
    pub(crate) slides_cursor: Option<String>,
    /// Mouse-wheel distance gathered over the scene combo, not yet worth a step.
    pub(crate) scene_wheel_accum: f32,
    /// Frames the slide list has not moved while scrolling the selected slide into view.
    pub(crate) slides_scroll_stalled: u8,
    /// Distance from the selected slide to the top of the slide list at the last scroll step.
    pub(crate) slides_scroll_gap: f32,
    /// The zoom level drawn last frame, to keep the view centre when it changes.
    pub(crate) zoom_drawn: Option<canvas::ZoomLevel>,
    /// Ctrl+S pressed in a text field: save once the field has committed.
    pub(crate) save_after_commit: bool,
    /// Active slide-thumbnail drag in the navigator.
    pub slide_drag: Option<slides::SlideDrag>,
    pub last_seen_revision: u64,
    pub last_error: Option<(String, f64)>,
    pub error_history: Vec<String>,
    pub validation_errors: usize,
    pub validation_warnings: usize,
    pub validation_issues: Vec<ValidationIssueSummary>,
    /// Cached trigger validation issues, keyed by canonical trigger path
    /// (e.g. `"/scenes/0/slides/2/triggers/1"` or `"/scenes/0/slides/2/layers/0/triggers/3"`).
    pub trigger_issues_by_path: std::collections::HashMap<String, Vec<ValidationIssueSummary>>,
    pub audit_findings: Vec<AuditFindingSummary>,
    pub audit_accepted: Vec<AuditFindingSummary>,
    pub audit_manual_checks: Vec<String>,
    /// Cached per-finding fix suggestions, parallel to `audit_findings`.
    pub(crate) audit_fixes: Vec<Option<coursecraft_course::AuditFix>>,
    /// Cached count of unique safe repairs for the "Fix all (n)" button.
    pub(crate) audit_safe_fix_count: usize,
    /// Course revision at which `audit_fixes` was computed.
    pub(crate) audit_fixes_revision: Option<u64>,
    pub(crate) audit_dirty: bool,
    pub(crate) audit_dirty_since: Option<f64>,
    /// One-shot focus request for the Object › Accessibility › Description field.
    pub(crate) focus_a11y_description: bool,
    /// One-shot focus request for the Slide › General › Title field.
    pub(crate) focus_slide_title: bool,
    pub show_validation_window: bool,
    /// Check course › Course report groups by slide instead of by issue.
    pub course_report_by_slide: bool,
    pub show_error_history_window: bool,
    /// The Import report window is open while this holds the text it was opened with.
    pub pptx_import_report: Option<String>,
    /// The report of the import this course came from, to open the window again.
    pub import_report: crate::import_report::ImportReportState,
    pub show_export_translation: bool,
    /// The Languages window and the language the canvas shows.
    pub languages: crate::languages::LanguagesUi,
    pub translation_report: Option<String>,
    /// The merge summary from the last feedback import, while its dialog shows.
    pub feedback_report: Option<crate::feedback_import::FeedbackImportReport>,
    /// A feedback import waiting for the other-course warning to be answered.
    pub pending_feedback_import: Option<crate::feedback_import::PendingFeedbackImport>,
    /// The Comments panel's filters, reply draft and highlighted comment.
    pub comments_panel: crate::comments_panel::CommentsPanelState,
    /// The Phone view panel's last layout and scroll.
    pub phone_view: crate::phone_view::PhoneViewState,
    /// Comment pin rects from the last canvas frame: (comment id, rect).
    pub comment_pin_rects: Vec<(String, egui::Rect)>,
    /// Slides-from-outline window and its Markdown field.
    pub show_outline_dialog: bool,
    pub outline_text: String,
    /// Put the caret in the outline field on the next frame.
    pub outline_focus: bool,
    /// The first slide the last successful import created.
    pub outline_last_first_slide: Option<String>,
    /// A warning shown above the outline field (for example, a cut-off answer).
    pub outline_warning: Option<String>,
    /// Course from Document window and its request state.
    pub document: DocumentDialogState,
    /// Find and Replace window.
    pub find: find::FindState,
    pub all_triggers: crate::all_triggers::AllTriggersState,
    pub contrast_fix: crate::contrast_fix::ContrastFixState,
    /// Check Spelling window and its current misspelling.
    pub spell_check: spell_check::SpellingState,
    /// Words ignored for this session only.
    pub spell_ignored: Vec<String>,
    /// Single occurrences ignored in the Check Spelling window this session.
    pub spell_ignored_at: Vec<(coursecraft_course::Location, usize)>,
    /// Misspellings last underlined in the in-place canvas editor (test hook).
    pub spell_inline_debug: Vec<String>,
    /// Underline rects from that frame, used by the right-click hit test.
    pub spell_inline_rects: Vec<spell_check::WordRects>,
    /// Where the word menu was opened, kept while the popup is open.
    pub spell_menu_pos: Option<egui::Pos2>,
    /// File ▸ Export ▸ Video (MP4)… is open.
    pub show_export_video: bool,
    /// The running MP4 export, shown in the status bar.
    pub export_job: Option<ExportJobView>,
    /// Sentence shown after an export finishes.
    pub export_status: Option<String>,
    /// File ▸ Export ▸ PDF/Word for review… is open.
    pub show_export_review: bool,
    pub placement_tool: Option<PlacementTool>,
    /// Imported pictures, audio, video and animations go straight onto the
    /// slide (the default). Off, the import arms the placement tool instead.
    pub place_imported_media: bool,
    /// Where the next imported file lands, in slide coordinates: set while
    /// files are dropped on the window, `None` for the middle of the slide.
    /// Each placement moves it 20 px down and right for the next file.
    pub media_drop_point: Option<egui::Pos2>,
    /// Armed format painter, if any.
    pub format_painter: Option<format_painter::FormatPainter>,
    pub placement_drag: Option<canvas::PlacementDrag>,
    /// Active draw-tool gesture or multi-click session.
    pub draw: Option<canvas::DrawSession>,
    /// Search text in the shape gallery.
    pub shape_gallery_query: String,
    /// Icon rects painted by the last open gallery (test hook).
    pub shape_gallery_rects: Vec<(ShapeKind, egui::Rect)>,
    /// Tile rects painted by the last open Picture Styles gallery (test hook).
    pub picture_gallery_rects: Vec<(String, egui::Rect)>,
    /// Draw-tool icon rects painted by the last open gallery (test hook).
    pub shape_gallery_draw_rects: Vec<(DrawTool, egui::Rect)>,
    /// Search field rect painted by the last open gallery (test hook).
    pub shape_gallery_search_rect: Option<egui::Rect>,
    /// The Insert menu's floating shape gallery.
    pub show_shape_gallery_window: bool,
    /// Optional category filter for the floating shape gallery.
    pub shape_gallery_category: Option<coursecraft_course::ShapeCategory>,
    /// The category the Check course dialog shows.
    pub check_tab: crate::status::CheckTab,
    /// The Check course window was drawn in the last frame.
    pub check_shown: bool,
    /// The shape gallery was opened by Insert › Spotlight: the draw tools are hidden and a
    /// pick arms [`PlacementTool::Spotlight`].
    pub shape_gallery_spotlight: bool,
    /// The Insert ▸ Interaction gallery window.
    pub show_interaction_gallery: bool,
    /// Unified Insert Slide / Insert Question dialog.
    pub insert_slide_dialog: crate::insert_slide_dialog::InsertSlideDialogState,
    /// The Slide designs panel.
    pub design_gallery: crate::design_gallery::DesignGalleryState,
    /// Card rects painted by the last open interaction gallery (test hook).
    pub interaction_gallery_rects: Vec<(&'static str, egui::Rect)>,
    /// The Components window and the original being edited.
    pub components: crate::components_ui::ComponentsUi,
    /// Insert ▸ Web object window and its URL field.
    pub show_web_window: bool,
    /// Insert ▸ Mouse window (per-slide cursor) and its hotspot edit state.
    pub show_cursor_window: bool,
    /// Insert ▸ Convert to Custom Question: the picks so far while the dialog is open.
    pub convert_dialog: Option<crate::convert_question::ConvertDialogState>,
    pub cursor_dialog: crate::cursor_dialog::CursorDialogState,
    /// Pending folder awaiting an entry HTML file choice in the web insert dialog.
    pub web_pending_folder: Option<PendingWebFolder>,
    /// Insert ▸ Symbol and Reference windows (M39 package I).
    pub insert_text: insert_text::InsertTextState,
    pub web_url: String,
    pub web_error: Option<String>,
    pub canvas_drag: Option<canvas::CanvasDrag>,
    /// True after a click in the right panel while inline edit is open, so the canvas editor doesn't steal focus back.
    pub inline_edit_yielded_to_panel: bool,
    /// Active pointer drag inside crop mode.
    pub(crate) crop_drag: Option<canvas::CropDrag>,
    pub scene_rename: Option<slides::SceneRename>,
    pub slide_rename: Option<slides::SceneRename>,
    pub pending_delete_scene: Option<String>,
    pub layers: LayersState,
    pub layer_settings: LayerSettingsState,
    pub states: StatesState,
    pub triggers: TriggersState,
    pub variables: VariablesState,
    pub question: QuestionState,
    /// Question slides show the form view instead of the canvas (this editor session only).
    pub question_form_view: bool,
    /// Buffers and test hooks of the question form view.
    pub question_form: crate::question_form::QuestionFormState,
    pub course_settings: CourseSettingsState,
    pub theme_dialog: ThemeDialogState,
    /// Suggest Alt Text window and the inspector's one-image request.
    pub alt: AltTextState,
    /// AI Write dialogs (Insert Text, Edit Text).
    pub ai_write: AiWriteState,
    /// AI Assess dialogs (Quiz, Question).
    pub ai_assess: AiAssessState,
    /// Captions from audio window.
    pub captions: CaptionsState,
    /// Narration from text window.
    pub speech: SpeechState,
    /// Make narration again window.
    pub narration_again: crate::narration_again::NarrationAgainState,
    /// Record Narration window.
    pub record_narration: record_narration::RecordNarrationState,
    /// Record Webcam window.
    pub record_webcam: record_webcam::RecordWebcamState,
    /// Audio Editor modal window.
    pub audio_editor: audio_editor::AudioEditorState,
    /// Video Editor modal window.
    pub video_editor: video_editor::VideoEditorState,
    /// Closed Captions editor modal window.
    pub captions_editor: captions_editor::CaptionsEditorState,
    /// Sync to narration modal window.
    pub sync_narration: sync_narration::SyncNarrationState,
    /// Translate with AI window and its batch run.
    pub translate: TranslateState,
    /// Open the Text styles window on the next frame (it keeps its open flag in the context).
    pub open_text_styles_window: bool,
    pub last_selected_object: Option<String>,
    pub zoom: canvas::ZoomLevel,
    pub show_shortcuts_dialog: bool,
    /// Help › About CourseCraft is open.
    pub show_about: bool,
    pub last_slide_rect: Option<egui::Rect>,
    pub last_canvas_rect: Option<egui::Rect>,
    /// Slide-space bounds used for the canvas work area scroll range.
    pub(crate) work_area_bounds: Option<egui::Rect>,
    /// Default scroll offset (`layout.origin - layout.base_origin`) last frame.
    pub(crate) work_area_default_scroll: Option<egui::Vec2>,
    /// Actual canvas `ScrollArea` offset last frame (in content-local pixels).
    pub(crate) work_area_scroll_offset: Option<egui::Vec2>,
    /// Slide point under the pointer when the canvas context menu opened.
    pub canvas_context_pos: Option<egui::Pos2>,
    /// Screen-space anchor for a keyboard-opened canvas context menu (`Shift+F10`).
    pub canvas_kb_menu_anchor: Option<egui::Pos2>,
    /// Canvas or navigator: where Copy/Cut/Paste act.
    pub last_active_area: ActiveArea,
    /// Private copy of the clipboard for menus and the web.
    pub clipboard: Option<clipboard::Clipboard>,
    /// The text we wrote to the OS clipboard.
    pub clipboard_text: Option<String>,
    /// Successive pastes of the same clipboard payload.
    pub clipboard_paste_count: u32,
    /// The Paste menu choice that waits for the system clipboard to answer.
    pub pending_paste_mode: Option<clipboard::PasteMode>,
    /// The frame that requested the system paste for `pending_paste_mode`.
    pub pending_paste_frame: u64,
    /// The Paste Special window.
    pub paste_special: clipboard::PasteSpecialState,
    /// The Focus Order window.
    pub focus_order: focus_order::FocusOrderState,
    pub a11y_focus_order: focus_order::FocusOrderState,
    /// Text waiting to be sent to `Context::copy_text`.
    pub pending_copy_text: Option<String>,
    /// Neutral status message (skipped triggers, paste results).
    pub status_message: Option<(String, f64)>,
    /// A problem to show on the start page, which has no status bar. Cleared when the
    /// author picks a language again.
    pub start_notice: Option<String>,
    /// Triggers copied in the Triggers tab, for "Paste Triggers".
    pub copied_triggers: Vec<coursecraft_course::Trigger>,
    /// Last `copied_triggers` snapshot synced to the clipboard payload.
    pub copied_triggers_synced: Vec<coursecraft_course::Trigger>,
    /// Those triggers with where they came from and the files they open.
    pub copied_triggers_clip: Option<clipboard::Clipboard>,
    /// File > Version History window.
    pub versions: version_history::VersionHistoryState,
    pub slide_size_dialog: slide_size_dialog::SlideSizeState,
    /// Guides drawn for the active drag, in slide space.
    pub snap_guides: Vec<snap::SnapGuide>,
    /// Equal-spacing guides drawn for the active move, in slide space.
    pub spacing_guides: Vec<snap::SpacingGuide>,
    /// Object temporarily focused out of a group by double-clicking it.
    pub group_focus: Option<String>,
    /// Slide selected before entering Master View, restored when leaving.
    pub master_view_return_slide: Option<String>,
    /// Feedback layout waiting for an apply-to-existing-questions confirmation.
    pub pending_apply_feedback: Option<coursecraft_course::FeedbackKind>,
    /// The feedback layout chosen in the Feedback Layouts view. Kept even
    /// when that layout layer is deleted, so Reset can restore it.
    pub feedback_layout_kind: coursecraft_course::FeedbackKind,
    /// Master waiting for a delete confirmation.
    pub pending_delete_master: Option<String>,
    /// Awaiting confirmation before deleting every unused, unpreserved master.
    pub pending_delete_unused_masters: bool,
    /// Content placeholder choice (text or picture) open on the canvas.
    pub placeholder_choice: Option<PlaceholderChoice>,
    pub selected_placeholder: Option<String>,
    pub context_placeholder: Option<String>,
    pub placeholder_slide: Option<String>,
    /// A text placeholder a click just filled (slide, object id, undo depth after the
    /// fill): left empty when its text editing ends, the fill is undone without a trace,
    /// so the prompt comes back (GitHub #34).
    pub fresh_placeholder: Option<(String, String, usize)>,
    /// Whether anything beyond text formatting has been done to the fresh
    /// placeholder box (an animation, say); such a box is kept even if blank.
    pub fresh_placeholder_touched: bool,
    /// Shared library template waiting for a delete confirmation.
    pub confirm_delete_library_template: Option<String>,
    /// In-place rename of a master in the navigator.
    pub master_rename: Option<slides::SceneRename>,
    /// In-place rename of a question bank in the navigator.
    pub bank_rename: Option<slides::SceneRename>,
    /// Question banks expanded in the navigator.
    pub bank_expanded: Vec<String>,
    /// Media Library window and its filter/selection state.
    pub show_media_library: bool,
    pub media_library: media_library::MediaLibraryState,
    /// Fonts manager window.
    pub show_fonts_window: bool,
    /// History window.
    pub show_history: bool,
    /// Licence and embedding facts for course font files, keyed by media path.
    pub font_facts: std::collections::HashMap<String, (bool, Option<String>)>,
    /// Font face waiting for a "remove while in use" confirmation.
    pub pending_remove_font: Option<(String, FontStyle)>,
    /// Course map replaces the slide editor in the centre.
    pub story_view: bool,
    /// The Course Map and opened-slide tabs under the ribbon.
    pub doc_tabs: doc_tabs::DocTabs,
    /// Transient Course map state.
    pub course_map: CourseMapState,
    /// Cached `media_references` for the Media Library window.
    pub(crate) media_refs_cache: MediaRefsCache,
    /// Revision- and fingerprint-keyed thumbnail draw-item cache.
    pub(crate) thumbnail_cache: slides::ThumbnailCache,
    /// Revision-cached slide/scene/bank summaries for the left navigator.
    pub(crate) navigator_index: slides::NavigatorIndex,
    /// Cached main-canvas composed draw items for idle/hover/scroll frames.
    pub(crate) canvas_compose_cache: CanvasComposeCache,
    /// Course revision for which theme colors were last published to egui temp data.
    pub(crate) last_published_theme_rev: Option<u64>,
    /// True once the one-time large-media-library notice has been shown for the open course.
    pub memory_pressure_warned: bool,
    /// Last performance profile applied to `media_cache` and `thumbnail_cache`.
    pub(crate) applied_cache_profile: Option<coursecraft_render::PerfProfile>,
    /// One-shot object id to scroll the canvas to center on the next frame.
    pub(crate) scroll_to_object: Option<String>,
    /// Command Search (`Ctrl+K` / `Cmd+K`) state.
    pub(crate) command_search: command_search::CommandSearchState,
}

impl Default for CourseUiState {
    fn default() -> Self {
        Self {
            slides_scroll_y: 0.0,
            slides_content_height: 0.0,
            slides_scrolled_to: None,
            last_known_slides: Vec::new(),
            pending_undo_redo: false,
            nudge_burst: None,
            fresh_shape: None,
            slides_cursor: None,
            scene_wheel_accum: 0.0,
            slides_scroll_stalled: 0,
            slides_scroll_gap: f32::NAN,
            zoom_drawn: None,
            save_after_commit: false,
            slide_drag: None,
            last_seen_revision: u64::MAX,
            last_error: None,
            error_history: Vec::new(),
            validation_errors: 0,
            validation_warnings: 0,
            validation_issues: Vec::new(),
            trigger_issues_by_path: std::collections::HashMap::new(),
            audit_findings: Vec::new(),
            audit_accepted: Vec::new(),
            audit_manual_checks: Vec::new(),
            audit_fixes: Vec::new(),
            audit_safe_fix_count: 0,
            audit_fixes_revision: None,
            audit_dirty: false,
            audit_dirty_since: None,
            focus_a11y_description: false,
            focus_slide_title: false,
            show_validation_window: false,
            course_report_by_slide: false,
            show_error_history_window: false,
            pptx_import_report: None,
            import_report: crate::import_report::ImportReportState::default(),
            show_export_translation: false,
            languages: crate::languages::LanguagesUi::default(),
            translation_report: None,
            feedback_report: None,
            pending_feedback_import: None,
            comments_panel: crate::comments_panel::CommentsPanelState::default(),
            phone_view: crate::phone_view::PhoneViewState::default(),
            comment_pin_rects: Vec::new(),
            show_outline_dialog: false,
            outline_text: String::new(),
            outline_focus: false,
            outline_last_first_slide: None,
            outline_warning: None,
            document: DocumentDialogState::default(),
            ai_write: AiWriteState::default(),
            ai_assess: AiAssessState::default(),
            find: find::FindState::default(),
            all_triggers: crate::all_triggers::AllTriggersState::default(),
            contrast_fix: crate::contrast_fix::ContrastFixState::default(),
            spell_check: spell_check::SpellingState::default(),
            spell_ignored: Vec::new(),
            spell_ignored_at: Vec::new(),
            spell_inline_debug: Vec::new(),
            spell_inline_rects: Vec::new(),
            spell_menu_pos: None,
            show_export_video: false,
            export_job: None,
            export_status: None,
            show_export_review: false,
            placement_tool: None,
            place_imported_media: true,
            media_drop_point: None,
            format_painter: None,
            placement_drag: None,
            draw: None,
            shape_gallery_query: String::new(),
            shape_gallery_rects: Vec::new(),
            picture_gallery_rects: Vec::new(),
            shape_gallery_draw_rects: Vec::new(),
            shape_gallery_search_rect: None,
            show_shape_gallery_window: false,
            shape_gallery_category: None,
            check_tab: crate::status::CheckTab::default(),
            check_shown: false,
            shape_gallery_spotlight: false,
            show_interaction_gallery: false,
            insert_slide_dialog: crate::insert_slide_dialog::InsertSlideDialogState::default(),
            design_gallery: Default::default(),
            interaction_gallery_rects: Vec::new(),
            components: crate::components_ui::ComponentsUi::default(),
            show_web_window: false,
            show_cursor_window: false,
            convert_dialog: None,
            cursor_dialog: crate::cursor_dialog::CursorDialogState::default(),
            web_pending_folder: None,
            insert_text: insert_text::InsertTextState::default(),
            web_url: String::new(),
            web_error: None,
            canvas_drag: None,
            inline_edit_yielded_to_panel: false,
            crop_drag: None,
            scene_rename: None,
            slide_rename: None,
            pending_delete_scene: None,
            layers: LayersState::default(),
            layer_settings: LayerSettingsState::default(),
            states: crate::StatesState::default(),
            triggers: TriggersState::default(),
            variables: VariablesState::default(),
            question: QuestionState::default(),
            course_settings: CourseSettingsState::default(),
            theme_dialog: ThemeDialogState::default(),
            alt: AltTextState::default(),
            captions: CaptionsState::default(),
            speech: SpeechState::default(),
            narration_again: crate::narration_again::NarrationAgainState::default(),
            record_narration: record_narration::RecordNarrationState::default(),
            record_webcam: record_webcam::RecordWebcamState::default(),
            audio_editor: audio_editor::AudioEditorState::default(),
            video_editor: video_editor::VideoEditorState::default(),
            captions_editor: captions_editor::CaptionsEditorState::default(),
            sync_narration: sync_narration::SyncNarrationState::default(),
            translate: TranslateState::default(),
            open_text_styles_window: false,
            last_selected_object: None,
            zoom: canvas::ZoomLevel::Fit,
            show_shortcuts_dialog: false,
            show_about: false,
            last_slide_rect: None,
            last_canvas_rect: None,
            work_area_bounds: None,
            work_area_default_scroll: None,
            work_area_scroll_offset: None,
            canvas_context_pos: None,
            canvas_kb_menu_anchor: None,
            last_active_area: ActiveArea::Canvas,
            clipboard: None,
            clipboard_text: None,
            clipboard_paste_count: 0,
            pending_paste_mode: None,
            pending_paste_frame: 0,
            paste_special: clipboard::PasteSpecialState::default(),
            focus_order: focus_order::FocusOrderState::default(),
            a11y_focus_order: focus_order::FocusOrderState::default(),
            pending_copy_text: None,
            status_message: None,
            start_notice: None,
            copied_triggers: Vec::new(),
            copied_triggers_synced: Vec::new(),
            copied_triggers_clip: None,
            versions: version_history::VersionHistoryState::default(),
            slide_size_dialog: slide_size_dialog::SlideSizeState::default(),
            snap_guides: Vec::new(),
            spacing_guides: Vec::new(),
            group_focus: None,
            master_view_return_slide: None,
            pending_apply_feedback: None,
            feedback_layout_kind: coursecraft_course::FeedbackKind::Correct,
            pending_delete_master: None,
            pending_delete_unused_masters: false,
            placeholder_choice: None,
            selected_placeholder: None,
            context_placeholder: None,
            placeholder_slide: None,
            fresh_placeholder: None,
            fresh_placeholder_touched: false,
            confirm_delete_library_template: None,
            master_rename: None,
            bank_rename: None,
            bank_expanded: Vec::new(),
            show_media_library: false,
            media_library: media_library::MediaLibraryState::default(),
            show_fonts_window: false,
            show_history: false,
            font_facts: std::collections::HashMap::new(),
            pending_remove_font: None,
            story_view: false,
            question_form_view: false,
            question_form: crate::question_form::QuestionFormState::default(),
            doc_tabs: doc_tabs::DocTabs::default(),
            course_map: CourseMapState::default(),
            media_refs_cache: MediaRefsCache::default(),
            thumbnail_cache: slides::ThumbnailCache::default(),
            navigator_index: slides::NavigatorIndex::default(),
            canvas_compose_cache: CanvasComposeCache::default(),
            last_published_theme_rev: None,
            memory_pressure_warned: false,
            applied_cache_profile: None,
            scroll_to_object: None,
            command_search: command_search::CommandSearchState::default(),
        }
    }
}

/// Internal UI and error notification state.
///
/// Session-persistent fields live directly on [`UiState`]; per-project fields
/// live in `course: CourseUiState` (exposed via [`std::ops::Deref`] and
/// [`std::ops::DerefMut`]).
pub struct UiState {
    /// Theme pack windows and the library list; kept when another course opens.
    pub theme_packs: crate::theme_packs::ThemePacksState,
    /// Per-project UI state, reset on [`crate::Editor::replace_course`].
    pub course: CourseUiState,

    // --- Session-persistent fields ---
    pub prefs: preferences::PrefsState,
    /// Optional AI endpoint settings and the test-connection status.
    pub ai: AiSettingsState,
    /// Session-persistent AI chat panel state.
    pub ai_panel: AiPanelState,
    /// ElevenLabs settings, model list, voice list and paste lookup.
    pub elevenlabs: ElevenLabsState,
    /// Which service makes narration. Remembered between windows.
    pub speech_source: SpeechSource,
    /// Voices installed on this computer and the chosen one.
    pub system_voices: crate::system_voice::SystemVoicesState,
    /// The Kokoro voice: install state, voices, speed.
    pub kokoro: crate::kokoro_voice::KokoroState,
    /// Personal dictionary, loaded from preferences at start-up.
    pub spell_words: Vec<String>,
    /// Folder of spelling dictionaries the author picked, empty for none.
    pub dictionary_folder: String,
    /// The ribbon (M37), drawn above the toolbar when visible.
    pub ribbon: ribbon::RibbonState,
    /// The panels in a docking workspace (M37), when enabled.
    pub dock: dock::DockState,
    /// The Properties and Tools panels: the section a launcher asked for, the panel the
    /// work in hand needs, the floating ones when docking is off.
    pub panels: panels::PanelsState,
    /// Rulers, grid and user guides (editor only).
    pub rulers: rulers::RulerState,
    /// Installed font families offered by the picker. `None` means not asked yet.
    pub system_fonts: Option<Vec<SystemFontChoice>>,
    /// Cached lowercased names of embeddable fonts from [`Self::system_fonts`].
    pub(crate) embeddable_fonts_cache: std::collections::HashSet<String>,
    /// Fingerprint of [`Self::system_fonts`] for [`Self::embeddable_fonts_cache`].
    pub(crate) embeddable_fonts_fingerprint: Option<u64>,
    #[cfg(test)]
    pub(crate) embeddable_fonts_rebuilds: usize,
    /// Snap moving and resizing objects to smart guides.
    pub snap_to_guides: bool,
    /// Arrange align actions target the slide rather than the selection.
    pub align_to_slide: bool,
    pub coach_marks_done: bool,
    pub current_coach_mark: Option<u8>,
    /// Guided tutorials state (completed ids, active lesson, picker dialog).
    pub tutorials: crate::tutorials::TutorialState,
    /// Remembered non-fullscreen preview window size for the current session.
    pub preview_size: Option<egui::Vec2>,
    /// Selected device viewport size/orientation for in-editor preview.
    pub preview_device: crate::PreviewDevice,
    /// How the preview opens (the ⚙ menu in its toolbar).
    pub preview_settings: crate::PreviewSettings,
    pub bottom_tab: crate::BottomTab,
    /// Video width picked in the export dialog (1280 or 1920).
    pub export_width: u32,
    /// Frame rate picked in the export dialog (24 or 30).
    pub export_fps: u32,
    /// Captions choice of the video export.
    pub export_captions: VideoCaptions,
    /// Which review document the dialog is exporting.
    pub review_format: ReviewFormat,
    /// The review dialog's checkboxes.
    pub review_options: ReviewOptionsView,
    /// Table Tools: the pen Borders draws with and the last Shading colour.
    pub table_pen: ribbon::contextual::TablePen,
    /// Open Chart Data Grid modal, if any.
    pub chart_data: Option<crate::chart_data::ChartDataEditor>,
    pub current_time: f64,
    /// Report a Problem window, crash prompt and recent status messages.
    pub report: report::ReportState,
    pub show_welcome: bool,
    pub has_loaded_course: bool,
    /// The File page, opened from the ribbon's File tab.
    pub file_page: file_page::FilePage,
    /// Last performance profile applied to `egui::Context` via `set_render_profile`.
    pub(crate) applied_ctx_profile: Option<coursecraft_render::PerfProfile>,
    /// Target language code for XLIFF export/import (session preference).
    pub translation_target_language: String,
    /// File format of the next translation export (session preference).
    pub translation_format: coursecraft_format::translation::TranslationFormat,
    /// Publish dialog state (`standard` persists across courses in the session).
    pub publish: PublishState,

    // --- Per-project fields kept on UiState until M55b finishes so `properties.rs` is untouched ---
    /// Live animation preview on the canvas (M46 phase 5).
    pub anim_preview: anim_preview::PreviewState,
    /// Image crop mode: the canvas edits a window, Apply writes it in one step.
    pub crop_edit: Option<CropSession>,
    /// Active canvas edit-state session (`M29` Slice 2).
    pub editing_state: Option<StateEditSession>,
    /// Whether objects outside the edited state draw dimmed in Edit-State Mode (session-remembered).
    pub dim_other_objects_in_edit_state: bool,
    /// Last rendered rect of the "Dim other objects" checkbox in the Edit-State Mode banner.
    pub edit_state_dim_toggle_rect: Option<egui::Rect>,
    /// Live hover preview state for Themes, Theme fonts, Text styles, and Slide layouts.
    pub(crate) hover_preview: hover_preview::HoverPreviewState,
    /// Live drag preview state for property `DragValue` and `Slider` controls.
    pub(crate) drag_preview: crate::drag_preview::DragPreviewState,
    pub inline_edit: Option<canvas::InlineEdit>,
    /// Latest live fitted slide-space rect for an active point-text inline edit.
    pub(crate) inline_edit_live_rect: Option<egui::Rect>,
    /// Latest egui-measured `(buffer, (w, h))` for an active point-text inline edit.
    pub(crate) inline_edit_measured_size: Option<(String, (f32, f32))>,
    /// Last observed `(slide, object, selection_range, cursor_pos)` from inline edit.
    pub inline_edit_selection: Option<InlineEditSelection>,
    /// Whether an IME composition is active in the current inline edit.
    pub(crate) inline_edit_ime_active: bool,
    /// The inline-edit buffer from before the active IME composition started.
    pub(crate) inline_edit_ime_before: String,
    /// The caret/selection from before the active IME composition started,
    /// restored when Escape cancels the composition.
    pub(crate) inline_edit_ime_cursor_before: Option<egui::text_selection::CCursorRange>,
    /// The `(slide, object)` the IME composition tracking above belongs to.
    pub(crate) inline_edit_ime_target: Option<(String, String)>,
    pub properties_tab: PropertiesTab,
    /// Navigator and canvas show slide masters instead of scenes and slides.
    pub master_view: bool,
    /// Master View is showing the feedback layouts (only with `master_view`).
    pub feedback_layouts_view: bool,
    /// Point-editing mode for a path object.
    pub path_edit: Option<canvas::PathEdit>,
    pub preview_state: Option<String>,
    pub properties: PropertiesState,
    /// Cached per-revision / per-media-count lists for the Properties panel.
    pub(crate) properties_lists: PropertiesListCache,
    pub show_course_settings_window: bool,
    pub show_theme_window: bool,
    /// The table cell selected in the inspector and by a canvas click. With
    /// [`Self::table_cell_focus`] it is the anchor corner of a range of cells.
    pub table_cell: Option<(usize, usize)>,
    /// The other corner of a range of table cells (Shift+click, a drag across
    /// cells or Shift+Arrow); `None` selects [`Self::table_cell`] alone.
    pub table_cell_focus: Option<(usize, usize)>,
    pub timeline: TimelineState,
    /// The timeline's scale, a program setting.
    pub timeline_scale: crate::TimelineScale,
    pub trigger_form: Option<TriggerFormState>,
    /// A Replace Picture waiting for the author to crop or keep the new shape.
    pub replace_crop: Option<crate::replace_crop::ReplaceCrop>,
    /// Notice from the most recent picture shrink on import/replace.
    pub last_shrunk_note: Option<String>,
    /// Notice from the most recent Media Library file replacement
    /// whose new length no longer fit some clips' removed parts.
    pub last_fit_note: Option<String>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            theme_packs: Default::default(),
            course: CourseUiState::default(),
            prefs: preferences::PrefsState::default(),
            ai: AiSettingsState::default(),
            ai_panel: AiPanelState::default(),
            elevenlabs: ElevenLabsState::default(),
            speech_source: SpeechSource::default(),
            system_voices: crate::system_voice::SystemVoicesState::default(),
            kokoro: crate::kokoro_voice::KokoroState::default(),
            spell_words: Vec::new(),
            dictionary_folder: String::new(),
            ribbon: ribbon::RibbonState::default(),
            dock: dock::DockState::default(),
            panels: panels::PanelsState::default(),
            rulers: rulers::RulerState::default(),
            system_fonts: None,
            embeddable_fonts_cache: std::collections::HashSet::new(),
            embeddable_fonts_fingerprint: None,
            #[cfg(test)]
            embeddable_fonts_rebuilds: 0,
            snap_to_guides: true,
            align_to_slide: false,
            coach_marks_done: true,
            current_coach_mark: None,
            tutorials: crate::tutorials::TutorialState::default(),
            preview_size: None,
            preview_device: crate::PreviewDevice::Desktop,
            preview_settings: crate::PreviewSettings::default(),
            bottom_tab: crate::BottomTab::Timeline,
            export_width: 1280,
            export_fps: 30,
            export_captions: VideoCaptions::default(),
            review_format: ReviewFormat::default(),
            review_options: ReviewOptionsView::default(),
            table_pen: ribbon::contextual::TablePen::default(),
            chart_data: None,
            current_time: 0.0,
            report: report::ReportState::default(),
            show_welcome: false,
            has_loaded_course: true,
            file_page: file_page::FilePage::default(),
            applied_ctx_profile: None,
            translation_target_language: "fr".to_owned(),
            translation_format: coursecraft_format::translation::TranslationFormat::default(),
            publish: PublishState::default(),
            anim_preview: anim_preview::PreviewState::default(),
            crop_edit: None,
            editing_state: None,
            dim_other_objects_in_edit_state: true,
            edit_state_dim_toggle_rect: None,
            hover_preview: hover_preview::HoverPreviewState::default(),
            drag_preview: crate::drag_preview::DragPreviewState::default(),
            inline_edit: None,
            inline_edit_live_rect: None,
            inline_edit_measured_size: None,
            inline_edit_selection: None,
            inline_edit_ime_active: false,
            inline_edit_ime_before: String::new(),
            inline_edit_ime_cursor_before: None,
            inline_edit_ime_target: None,
            properties_tab: PropertiesTab::Slide,
            master_view: false,
            feedback_layouts_view: false,
            path_edit: None,
            preview_state: None,
            properties: PropertiesState::default(),
            properties_lists: PropertiesListCache::default(),
            show_course_settings_window: false,
            show_theme_window: false,
            table_cell: None,
            table_cell_focus: None,
            timeline: TimelineState::default(),
            timeline_scale: crate::TimelineScale::default(),
            trigger_form: None,
            replace_crop: None,
            last_shrunk_note: None,
            last_fit_note: None,
        }
    }
}

impl UiState {
    /// Select one table cell (or none), dropping any range of cells.
    pub fn set_table_cell(&mut self, cell: Option<(usize, usize)>) {
        self.table_cell = cell;
        self.table_cell_focus = None;
    }

    /// The selected range of cells of the table `object`, as
    /// `(row, column, rows, columns)`, grown to cover every merged cell it
    /// partly overlaps. `None` when no cell of it is selected.
    #[must_use]
    pub fn table_range(
        &self,
        object: &coursecraft_course::Object,
    ) -> Option<(usize, usize, usize, usize)> {
        let coursecraft_course::ObjectKind::Table { columns, rows, .. } = &object.kind else {
            return None;
        };
        table_cell_range(rows, columns.len(), self.table_cell?, self.table_cell_focus)
    }
}

/// The rectangle of cells from `anchor` to `focus` (or `anchor` alone), as
/// `(row, column, rows, columns)`, grown until it covers every merged cell it
/// partly overlaps. `None` when `anchor` lies outside the table.
#[must_use]
pub fn table_cell_range(
    rows: &[coursecraft_course::TableRow],
    columns: usize,
    anchor: (usize, usize),
    focus: Option<(usize, usize)>,
) -> Option<(usize, usize, usize, usize)> {
    if anchor.0 >= rows.len() || anchor.1 >= columns {
        return None;
    }
    let focus = focus.map_or(anchor, |(r, c)| {
        (
            r.min(rows.len().saturating_sub(1)),
            c.min(columns.saturating_sub(1)),
        )
    });
    let owners = coursecraft_course::table_cell_owners(rows, columns);
    let (mut r0, mut r1) = (anchor.0.min(focus.0), anchor.0.max(focus.0));
    let (mut c0, mut c1) = (anchor.1.min(focus.1), anchor.1.max(focus.1));
    // Each pass only grows the rectangle, which is bounded by the table.
    loop {
        let (mut n_r0, mut n_r1, mut n_c0, mut n_c1) = (r0, r1, c0, c1);
        for r in r0..=r1 {
            for c in c0..=c1 {
                let Some((or, oc)) = owners
                    .get(r)
                    .and_then(|line| line.get(c))
                    .copied()
                    .flatten()
                else {
                    continue;
                };
                let (sr, sc) =
                    rows.get(or)
                        .and_then(|line| line.cells.get(oc))
                        .map_or((1, 1), |cell| {
                            (
                                usize::from(cell.row_span.max(1)),
                                usize::from(cell.col_span.max(1)),
                            )
                        });
                let end_r = or
                    .saturating_add(sr)
                    .saturating_sub(1)
                    .min(rows.len().saturating_sub(1));
                let end_c = oc
                    .saturating_add(sc)
                    .saturating_sub(1)
                    .min(columns.saturating_sub(1));
                n_r0 = n_r0.min(or);
                n_c0 = n_c0.min(oc);
                n_r1 = n_r1.max(end_r);
                n_c1 = n_c1.max(end_c);
            }
        }
        if (n_r0, n_r1, n_c0, n_c1) == (r0, r1, c0, c1) {
            break;
        }
        (r0, r1, c0, c1) = (n_r0, n_r1, n_c0, n_c1);
    }
    Some((
        r0,
        c0,
        r1.saturating_sub(r0).saturating_add(1),
        c1.saturating_sub(c0).saturating_add(1),
    ))
}

impl UiState {
    /// Reset the 18 per-project fields that remain directly on [`UiState`]
    /// until `properties.rs` is updated in M55b.
    pub fn reset_properties_bound_fields(&mut self) {
        self.anim_preview = anim_preview::PreviewState::default();
        self.anim_preview
            .set_hover_enabled(self.prefs.preview_choices_on_hover);
        self.crop_edit = None;
        self.editing_state = None;
        self.edit_state_dim_toggle_rect = None;
        self.hover_preview.clear();
        self.drag_preview.clear();
        self.inline_edit = None;
        self.inline_edit_live_rect = None;
        self.inline_edit_measured_size = None;
        self.inline_edit_selection = None;
        self.inline_edit_ime_active = false;
        self.inline_edit_ime_before.clear();
        self.inline_edit_ime_cursor_before = None;
        self.inline_edit_ime_target = None;
        self.properties_tab = PropertiesTab::Slide;
        self.master_view = false;
        self.feedback_layouts_view = false;
        self.feedback_layout_kind = coursecraft_course::FeedbackKind::Correct;
        self.components = crate::components_ui::ComponentsUi::default();
        self.path_edit = None;
        self.preview_state = None;
        self.states.clear_hovered_state_preview();
        self.states.clear_rename_state();
        self.properties = PropertiesState::default();
        self.properties_lists = PropertiesListCache::default();
        self.ribbon.last_media_volume.clear();
        self.replace_crop = None;
        self.last_shrunk_note = None;
        self.last_fit_note = None;
        self.show_course_settings_window = false;
        self.show_theme_window = false;
        self.table_cell = None;
        self.table_cell_focus = None;
        self.timeline = TimelineState::default();
        self.trigger_form = None;
    }

    /// Return the cached lowercased set of embeddable installed font names,
    /// rebuilding it only when [`Self::system_fonts`] changes.
    pub(crate) fn ensure_embeddable_fonts(&mut self) -> &std::collections::HashSet<String> {
        let fp = system_fonts_fingerprint(self.system_fonts.as_deref());
        if self.embeddable_fonts_fingerprint != Some(fp) {
            self.embeddable_fonts_cache = self
                .system_fonts
                .iter()
                .flatten()
                .filter(|f| !f.embedding_restricted)
                .map(|f| f.name.trim().to_lowercase())
                .collect();
            self.embeddable_fonts_fingerprint = Some(fp);
            #[cfg(test)]
            {
                self.embeddable_fonts_rebuilds += 1;
            }
        }
        &self.embeddable_fonts_cache
    }
}

fn system_fonts_fingerprint(fonts: Option<&[SystemFontChoice]>) -> u64 {
    let Some(list) = fonts else {
        return 0;
    };
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ (list.len() as u64);
    for f in list {
        for &b in f.name.as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h ^= u64::from(f.embedding_restricted) ^ 0xff;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    if h == 0 { 1 } else { h }
}

impl std::ops::Deref for UiState {
    type Target = CourseUiState;

    fn deref(&self) -> &Self::Target {
        &self.course
    }
}

impl std::ops::DerefMut for UiState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.course
    }
}
