//! Request types returned by [`crate::Editor`] to the application shell.

use crate::dock;
use crate::question_media::PickKind;
use crate::{
    ExampleId, PublishStandard, ReviewFormat, ReviewOptionsView, TemplateId, VideoCaptions,
};

/// Which kind of file a [`PendingImagePick::FormMedia`] pick waits for.
pub type FormPickKind = PickKind;

/// What an AI request is for. Later AI features add variants here.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AiPurpose {
    /// The AI Settings dialog's `Test connection` button.
    TestConnection,
    /// The Course from Document window.
    Outline,
    /// Alt text for the image with this media `src`.
    AltText {
        /// The image's key in the media store.
        src: String,
    },
    /// Translation batch number in the current run.
    Translate {
        /// Zero-based batch position, so a late answer cannot land in a later run's batch.
        batch: usize,
    },
    /// Captions generated from the audio or video object on a slide.
    Captions {
        /// The object whose captions will be set.
        object: String,
        /// The slide that owns it.
        slide: String,
    },
    /// Speech generated from text for a slide.
    Speech {
        /// The slide the narration will be added to.
        slide: String,
    },
    /// One page of the author's ElevenLabs voices.
    ElevenLabsVoices {
        /// Zero-based page being fetched.
        page: u32,
    },
    /// The ElevenLabs text-to-speech model list.
    ElevenLabsModels,
    /// A lookup of one ElevenLabs voice by id.
    ElevenLabsVoiceLookup,
    /// AI › Write › Insert Text.
    WriteInsertText,
    /// AI › Write › Edit Text.
    WriteEditText,
    /// AI › Write › Summary.
    WriteSummary,
    /// AI › Assess › Quiz.
    AssessQuiz,
    /// AI › Assess › Question.
    AssessQuestion,
    /// AI › Agents › AI Panel (read-only chat).
    AiPanel,
}

impl AiPurpose {
    /// True when the request is bound to the currently open course and must be
    /// discarded if another course is opened before it finishes.
    #[must_use]
    pub fn is_course_bound(&self) -> bool {
        matches!(
            self,
            Self::AltText { .. }
                | Self::Translate { .. }
                | Self::Captions { .. }
                | Self::Speech { .. }
                | Self::WriteInsertText
                | Self::WriteEditText
                | Self::WriteSummary
                | Self::AssessQuiz
                | Self::AssessQuestion
                | Self::AiPanel
        )
    }
}

/// Which player picture a [`EditorRequest::PickPlayerImage`] sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerImage {
    /// The logo in the control strip (`player.logo`).
    Logo,
    /// The picture behind the Play button before the course starts (`player.cover`).
    Cover,
    /// The picture around the slide (`player.backdrop`).
    Backdrop,
}

impl PlayerImage {
    /// The `course.set_player` key this picture is stored under.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Logo => "logo",
            Self::Cover => "cover",
            Self::Backdrop => "backdrop",
        }
    }
}

/// Requests returned to the application shell.
///
/// The editor never touches the filesystem directly; it delegates file operations,
/// previewing, AI calls, and quitting to the host shell.
#[derive(Debug, Clone, PartialEq)]
pub enum EditorRequest {
    New,
    /// Close the course (after the unsaved-changes prompt) and return to the start page.
    Close,
    Open,
    Save,
    SaveAs,
    OpenRecent(usize),
    Preview {
        slide: String,
    },
    Quit,
    PickImage,
    /// Ask the system's own picker for one still picture of a screen, window or area;
    /// answer with [`crate::Editor::insert_screenshot`] (desktop only).
    TakeScreenshot,
    /// Choose one or more picture files to add as states on an image object.
    PickStatePictures {
        slide: String,
        object: String,
    },
    PickAudio,
    /// Choose the course-wide background audio track.
    PickBackgroundAudio,
    /// Choose a picture file for the player logo or the course image.
    PickPlayerImage {
        target: PlayerImage,
    },
    /// Choose a file (any type) for the resource with this id.
    PickResourceFile {
        resource: String,
    },
    PickVideo,
    PickLottie,
    /// Choose a folder of HTML, CSS, JavaScript and media for a web object.
    PickWebFolder,
    /// Choose a single HTML file for a web object.
    PickWebFile,
    /// Choose a local PDF file to embed as a web object.
    PickWebPdf,
    PickCaptions,
    /// Choose one or more `.ttf`/`.otf` font files to add to the course.
    PickFonts,
    /// Choose files to add to the media library without placing them.
    PickMediaFiles,
    /// Save the media entry `src` to a file the author picks (a download on the web).
    ExportMedia {
        /// The media key to save; its bytes are read from the editor's media store.
        src: String,
    },
    /// Choose a file whose bytes replace the media entry `src`.
    ReplaceMediaFile {
        /// The media key to replace, keeping its name.
        src: String,
    },
    PickPptx,
    /// Choose a SCORM package (`.zip`) to import as a new course.
    PickScorm,
    /// Choose a `.docx`, `.txt` or `.md` file for Course from Document.
    PickDocument,
    ExportTranslation {
        target_language: String,
        format: coursecraft_format::translation::TranslationFormat,
    },
    ImportTranslation {
        /// The further language it goes into; `None` lets the file say.
        language: Option<String>,
    },
    /// Find and read the spelling dictionary for a course language, away from
    /// the interface thread, and answer with `Editor::set_dictionary` (desktop
    /// only; sent only after `Editor::enable_dictionary_files`).
    LoadDictionary {
        language: String,
    },
    /// Choose a folder of spelling dictionaries (desktop only).
    PickDictionaryFolder,
    /// Stop using the picked folder.
    ClearDictionaryFolder,
    /// Choose a CSV file of quiz questions to import into a question bank.
    ImportQuestionsCsv,
    /// Choose one or more review CSV files to import as course comments
    /// (`comments.import_csv`, one undo step for the whole batch).
    ImportFeedbackCsv,
    /// Write an already-filled XLIFF file through the normal save dialog.
    SaveTranslation {
        xliff: String,
    },
    /// Save text the editor made, such as the course report, to a file the
    /// author picks (a download on the web). `file_name` carries the extension.
    SaveText {
        text: String,
        file_name: String,
    },
    /// Choose a `.ccplayer.json` preset file to import into the current course.
    ImportPlayerSettings,
    /// Save a rendered PNG, such as a printed certificate slide.
    SaveImage {
        png: Vec<u8>,
        suggested_name: String,
    },
    Publish {
        standard: PublishStandard,
        scope: coursecraft_course::PublishScope,
    },
    /// Save a course as an MP4 video (desktop only).
    ExportMp4 {
        /// Video width in pixels.
        width: u32,
        /// Frames per second.
        fps: u32,
        /// Captions beside or in the picture.
        captions: VideoCaptions,
        /// Which part of the course to export.
        scope: coursecraft_course::PublishScope,
    },
    /// Save a PDF or Word document for review (desktop only).
    ExportReview {
        /// PDF or Word.
        format: ReviewFormat,
        /// The review dialog's checkboxes.
        options: ReviewOptionsView,
        /// Which part of the course to export.
        scope: coursecraft_course::PublishScope,
    },
    ShowPublished,
    /// Reveal the last exported video or review document in the system file browser (desktop only).
    ShowExported,
    /// Serve the last published zip on a local server and open it in the browser (desktop only).
    OpenPublishedInBrowser,
    SetAutomation(bool),
    /// Delete the saved crash note: it was reported or dismissed.
    DiscardCrashNote,
    SetTheme(coursecraft_render::ThemePref),
    /// Preferences › Language: `"auto"` or a language code, to save.
    SetLanguage(String),
    /// The ribbon or docking setting or the panel arrangement changed: save it.
    /// Sent once a gesture ends, never while a panel is being dragged.
    SaveLayout(dock::LayoutPrefs),
    /// Save the autosave interval, the number of file versions to keep and the
    /// default slide size for new courses.
    SetPreferences {
        autosave_minutes: u32,
        versions_to_keep: u32,
        default_slide: (u32, u32),
        /// Whether misspellings are underlined while typing.
        spell_check_as_you_type: bool,
        /// The personal dictionary, saved with the other preferences.
        spell_words: Vec<String>,
        /// Editor performance mode (`Auto` / `Standard` / `Lite`).
        performance_mode: coursecraft_render::PerformanceMode,
    },
    /// Preferences › Saving and versions: delete the courses autosaved in this browser
    /// (web only). The host asks first.
    DeleteBrowserAutosaves,
    /// Preferences › Writing › Your name: the display name used on comment
    /// replies, to save.
    SetAuthorName(String),
    /// File > Open Folder…: open a project folder (kept in git).
    OpenFolder,
    /// File > Save As Project Folder (for git)…
    SaveAsFolder,
    /// File > Version History: list the earlier saves of the open project.
    ShowVersionHistory,
    /// Open the earlier save named `id` as a new, untitled copy.
    OpenVersionCopy {
        id: String,
    },
    /// Delete the earlier save named `id`.
    DeleteVersion {
        id: String,
    },
    /// Save an in-course template into the shared desktop library.
    SaveTemplateToLibrary {
        template_id: String,
    },
    /// Insert a template from the shared desktop library as a new slide.
    InsertLibraryTemplate {
        id: String,
        scene: Option<String>,
        after: Option<String>,
    },
    /// Delete a template from the shared desktop library.
    DeleteLibraryTemplate {
        id: String,
    },
    /// Choose a theme pack file; answer with [`crate::Editor::open_theme_pack`].
    PickThemePack,
    /// Read the library pack `key`; answer with [`crate::Editor::open_theme_pack`].
    LoadThemePack {
        key: String,
    },
    /// Write a theme pack into the library folder or to a file.
    SaveThemePack {
        file_name: String,
        bytes: Vec<u8>,
        target: crate::theme_packs::PackTarget,
    },
    /// Copy the library pack `key` to a file the author chooses.
    ExportThemePack {
        key: String,
    },
    /// Change the name inside the library pack `key`.
    RenameThemePack {
        key: String,
        name: String,
    },
    /// Remove the library pack `key`.
    DeleteThemePack {
        key: String,
    },
    /// Show the library pack `key` in the system's file browser.
    ShowThemePack {
        key: String,
    },
    /// Look at the library folder again.
    RefreshThemePacks,
    /// Start a new course and apply the open theme pack to it
    /// ([`crate::Editor::apply_open_theme_pack`]).
    NewCourseWithThemePack,
    OpenExample(ExampleId),
    OpenTemplate(TemplateId),
    /// Start a guided tutorial in a new practice course (asks about unsaved changes first).
    StartTutorial(String),
    /// Send a chat request with the values in the AI Settings dialog.
    AiChat {
        /// Which feature is asking.
        purpose: AiPurpose,
        /// The request to send.
        request: coursecraft_ai::ChatRequest,
    },
    /// Drop an in-flight AI call; its late answer is ignored.
    CancelAi(AiPurpose),
    /// Send raw audio or video bytes to be transcribed.
    AiTranscribe {
        /// Which object the captions are for.
        purpose: AiPurpose,
        /// Speech-to-text model.
        model: String,
        /// Media key; also the safe name sent to the server.
        file_name: String,
        /// The file as it is.
        bytes: Vec<u8>,
    },
    /// Send text to be spoken.
    AiSpeech {
        /// Which slide the narration is for.
        purpose: AiPurpose,
        /// Text-to-speech model.
        model: String,
        /// Voice name, or empty for the default.
        voice: String,
        /// What to say.
        text: String,
    },
    /// Persist the settings, or `None` to remove them.
    SaveAiConfig(Option<coursecraft_ai::AiConfig>),
    /// Persist what powers the AI features: an endpoint or an installed agent.
    SaveAiSource(coursecraft_ai::AiSource),
    /// Send text to ElevenLabs to be spoken.
    ElevenLabsSpeech {
        /// Which slide the narration is for.
        purpose: AiPurpose,
        /// What to say.
        text: String,
    },
    /// List the voices installed on this computer (desktop only).
    ListSystemVoices,
    /// Make audio from text with a voice installed on this computer. The app
    /// answers like any speech request (`AiReply::Speech` holding a WAV file).
    SpeakWithSystemVoice {
        /// Always `AiPurpose::Speech`, so Cancel and the course guard work as for the others.
        purpose: AiPurpose,
        /// The words to speak.
        text: String,
        /// The voice id from the list.
        voice: String,
    },
    /// Remember the chosen "This computer" voice.
    SaveSystemVoice(String),
    /// Ask whether the Kokoro voice files are on this computer (desktop only).
    KokoroCheck,
    /// Download the Kokoro voice files. Sent only by the author's click.
    KokoroDownload,
    /// Stop the Kokoro download. Partial files stay so the next click resumes.
    KokoroCancelDownload,
    /// Delete the Kokoro voice files.
    KokoroRemove,
    /// Make audio from text with the Kokoro voice. The app answers like any
    /// speech request (`AiReply::Speech` holding a WAV file).
    SpeakWithKokoro {
        /// Always `AiPurpose::Speech`, so Cancel and the course guard work as for the others.
        purpose: AiPurpose,
        /// The words to speak.
        text: String,
        /// The voice id.
        voice: String,
        /// Speed, 1.0 is normal.
        speed: f32,
    },
    /// Remember the chosen Kokoro voice and speed.
    SaveKokoroSettings {
        /// The voice id.
        voice: String,
        /// Speed, 1.0 is normal.
        speed: f32,
    },
    /// Fetch one page of ElevenLabs voices.
    ElevenLabsVoices {
        /// Which page is being fetched.
        purpose: AiPurpose,
        /// Token from the previous page, or `None` for the first.
        page_token: Option<String>,
    },
    /// Fetch the ElevenLabs text-to-speech models.
    ElevenLabsModels {
        /// Which feature is asking.
        purpose: AiPurpose,
    },
    /// Look one ElevenLabs voice up by id.
    ElevenLabsVoiceLookup {
        /// Which feature is asking.
        purpose: AiPurpose,
        /// The id as pasted.
        voice_id: String,
    },
    /// Persist ElevenLabs settings and the narration source, or `None` to remove
    /// only the ElevenLabs settings.
    SaveElevenLabs(Option<coursecraft_ai::ElevenLabsConfig>),
    /// Ask the app to check every agent, on a background thread.
    AgentDetect,
    /// Ask the app to run one Connect, Test or Disconnect action.
    AgentAction {
        /// Which agent the action is for.
        agent: coursecraft_ai::agents::AgentId,
        /// What to do.
        action: coursecraft_ai::agents::AgentAction,
    },
    /// Ask the app to list the fonts installed on this computer.
    ListSystemFonts,
    /// Add an installed font family to the course and optionally apply it.
    AddSystemFont {
        /// Family name to look up in the scanned list.
        family: String,
        /// Command id and parameters to run after the font is added.
        apply: Option<(String, serde_json::Value)>,
    },
    /// Embed the selected installed weight and apply the formatting in one undo step.
    AddWeightedSystemFont {
        family: String,
        weight: u16,
        steps: Vec<(String, serde_json::Value)>,
    },
    /// Ask the desktop host shell to check for a newer release and report the outcome.
    CheckForUpdates,
    /// Persist whether CourseCraft checks for updates automatically on desktop startup.
    SetAutoCheckUpdates(bool),
    /// Persist whether offline speech models are forced onto the CPU.
    SetForceCpuSpeech(bool),
    /// Persist whether hovering gallery/picker choices previews them live on the slide.
    SetPreviewOnHover(bool),
    /// Show or hide the slide-flow arrows in the Scenes panel (saved in the preferences).
    SetFlowArrows(bool),
    SetShowOffSlideObjects(bool),
    /// Persist the timeline's scale: the fixed scale on or off, and its points per second.
    SetTimelineScale(crate::TimelineScale),
    /// Persist the unit font sizes are shown in.
    SetTextUnit(crate::text_units::TextUnit),
    /// Persist the graphics renderer used the next time the desktop app starts.
    SetRenderer(crate::renderer::RendererPref),
    /// Ask the desktop host to copy the system information (Help › Copy system info).
    CopySystemInfo,
    /// Persist recently used Command Search action IDs (MRU order).
    SetRecentCommands(Vec<String>),
    /// Persist the selected preview device viewport.
    SetPreviewDevice(crate::PreviewDevice),
    /// Save how the preview opens (its ⚙ menu).
    SetPreviewSettings(crate::PreviewSettings),
    /// Ask the desktop host to check which offline transcription models are installed.
    TranscribeCheckModels,
    /// Download an offline transcription model (desktop only). `include_aligner`
    /// also downloads the wav2vec2 word-timing helper.
    TranscribeDownloadModel {
        /// The registry model id.
        model_id: String,
        /// Whether to also download `wav2vec2-base-960h`.
        include_aligner: bool,
    },
    /// Stop downloading the model; partial files stay so the next click resumes.
    TranscribeCancelDownload {
        /// The registry model id being downloaded.
        model_id: String,
    },
    /// Delete an installed offline transcription model from this computer.
    TranscribeRemoveModel {
        /// The registry model id to remove.
        model_id: String,
    },
    /// Remember the default offline transcription model.
    SetDefaultTranscribeModel(String),
    /// Transcribe one clip with an installed offline model (desktop only).
    TranscribeClip {
        /// The slide that owns the clip object.
        slide: String,
        /// The audio or video object to transcribe.
        object: String,
        /// The media key of the clip in the media store.
        media_src: String,
        /// The registry model id to run.
        model_id: String,
        /// The script to align word times to, when the author chose one.
        script_hint: Option<String>,
        /// The clip's bytes as they are.
        bytes: std::sync::Arc<[u8]>,
    },
    /// Stop the running clip transcription; its late answer is ignored.
    CancelTranscribeClip,
}

/// What the next picked file is for, if not inserting a new object on the canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum PendingImagePick {
    /// Replace the source file of an existing object (image, audio, video, or captions).
    ReplaceObject(String),
    /// Captions of an audio or video object in one more language.
    CaptionTrack { object: String, language: String },
    /// Replace a shape, icon, or text box with a picture (`object.replace_with_picture`).
    ReplaceWithPicture(String),
    /// Insert a picked picture centred at a slide-space point.
    InsertAt(egui::Pos2),
    /// Set the picture fill of a shape or button on a slide.
    PictureFill { slide: String, object: String },
    /// Set the image override (`src`) of an image object's state.
    StateImage {
        slide: String,
        object: String,
        state: String,
    },
    /// Insert a new `StateExtraKind::Image` into an object's state.
    StateExtraImage {
        slide: String,
        object: String,
        state: String,
    },
    /// Replace the image `src` of an existing `StateExtraKind::Image`.
    StateExtraReplace {
        slide: String,
        object: String,
        state: String,
        extra: String,
    },
    /// Import a picture as an answer's picture (`question.set_choice_picture`).
    ChoicePicture {
        /// The question slide.
        slide: String,
        /// The answer's id.
        choice: String,
    },
    /// Add the picked picture, video or audio clip to a question slide as a normal
    /// object: on its base layer (`layer: None`) or on a feedback layer. Only a
    /// pick of `kind` may consume it, so a dropped or mistyped-resolution file
    /// of another kind never lands in the wrong place.
    FormMedia {
        /// The question slide.
        slide: String,
        /// The feedback layer that gets the object, or `None` for the base layer.
        layer: Option<String>,
        /// Which file the menu asked for.
        kind: FormPickKind,
    },
    /// Import a picture as a slide's custom cursor (`slide.update {cursor}`).
    SlideCursor {
        /// The slide whose cursor the picture becomes.
        slide: String,
    },
    /// Fill a master placeholder on a slide with the picked file
    /// (`slide.fill_placeholder`): a picture into a picture or content
    /// placeholder, or a video (`video: true`) into a media placeholder.
    PlaceholderFill {
        /// The slide being filled.
        slide: String,
        /// The master placeholder object id.
        placeholder: String,
        /// Video pick (`true`) or picture pick (`false`).
        video: bool,
    },
}
