//! Preferences storage and recent files tracking.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Maximum number of recent files retained.
pub const MAX_RECENT: usize = 8;

fn default_true() -> bool {
    true
}

/// User theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemePref {
    /// Always use the dark theme (default).
    #[default]
    Dark,
    /// Always use the light theme.
    Light,
    /// Follow the operating system theme (defaults to dark if undetermined).
    System,
}

impl From<coursecraft_ui_egui::coursecraft_render::ThemePref> for ThemePref {
    fn from(p: coursecraft_ui_egui::coursecraft_render::ThemePref) -> Self {
        match p {
            coursecraft_ui_egui::coursecraft_render::ThemePref::Dark => Self::Dark,
            coursecraft_ui_egui::coursecraft_render::ThemePref::Light => Self::Light,
            coursecraft_ui_egui::coursecraft_render::ThemePref::System => Self::System,
        }
    }
}

impl From<ThemePref> for coursecraft_ui_egui::coursecraft_render::ThemePref {
    fn from(p: ThemePref) -> Self {
        match p {
            ThemePref::Dark => coursecraft_ui_egui::coursecraft_render::ThemePref::Dark,
            ThemePref::Light => coursecraft_ui_egui::coursecraft_render::ThemePref::Light,
            ThemePref::System => coursecraft_ui_egui::coursecraft_render::ThemePref::System,
        }
    }
}

impl ThemePref {
    /// Resolve preference to a concrete theme mode given the egui context.
    #[must_use]
    pub fn resolve(
        self,
        ctx: &egui::Context,
    ) -> coursecraft_ui_egui::coursecraft_render::ThemeMode {
        coursecraft_ui_egui::coursecraft_render::ThemePref::from(self).resolve(ctx)
    }
}

/// Optional AI endpoint settings, stored only on the desktop.
///
/// The key is never printed: [`Debug`] shows `***` instead.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AiPrefs {
    /// What powers the built-in AI features: an endpoint or an installed agent.
    #[serde(default)]
    pub source: coursecraft_ai::AiSource,
    /// Base URL of the OpenAI-compatible endpoint.
    pub base_url: String,
    /// Model name.
    pub model: String,
    /// API key; empty when the server needs none.
    pub api_key: String,
    /// Speech-to-text model, omitted when unset.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub speech_to_text_model: String,
    /// Text-to-speech model, omitted when unset.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text_to_speech_model: String,
    /// Text-to-speech voice, omitted when unset.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub voice: String,
}

impl std::fmt::Debug for AiPrefs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiPrefs")
            .field("source", &self.source)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &"***")
            .finish()
    }
}

impl AiPrefs {
    /// Read the config used by the AI client.
    #[must_use]
    pub fn to_config(&self) -> coursecraft_ai::AiConfig {
        coursecraft_ai::AiConfig {
            base_url: self.base_url.clone(),
            model: self.model.clone(),
            api_key: self.api_key.clone(),
            speech_to_text_model: self.speech_to_text_model.clone(),
            text_to_speech_model: self.text_to_speech_model.clone(),
            voice: self.voice.clone(),
        }
    }

    /// Store a config in prefs.
    #[must_use]
    pub fn from_config(config: &coursecraft_ai::AiConfig) -> Self {
        Self {
            source: coursecraft_ai::AiSource::Endpoint,
            base_url: config.base_url.clone(),
            model: config.model.clone(),
            api_key: config.api_key.clone(),
            speech_to_text_model: config.speech_to_text_model.clone(),
            text_to_speech_model: config.text_to_speech_model.clone(),
            voice: config.voice.clone(),
        }
    }
}

/// Optional ElevenLabs narration settings, stored only on the desktop.
///
/// The key is never printed: [`Debug`] shows `***` instead.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ElevenLabsPrefs {
    /// API key.
    pub api_key: String,
    /// Voice id used in the speech URL path.
    pub voice_id: String,
    /// Human name of the voice.
    pub voice_name: String,
    /// Model id; empty means the default.
    pub model_id: String,
}

impl std::fmt::Debug for ElevenLabsPrefs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ElevenLabsPrefs")
            .field("api_key", &"***")
            .field("voice_id", &self.voice_id)
            .field("voice_name", &self.voice_name)
            .field("model_id", &self.model_id)
            .finish()
    }
}

impl ElevenLabsPrefs {
    /// Read the config used by the ElevenLabs client.
    #[must_use]
    pub fn to_config(&self) -> coursecraft_ai::ElevenLabsConfig {
        coursecraft_ai::ElevenLabsConfig {
            api_key: self.api_key.clone(),
            voice_id: self.voice_id.clone(),
            voice_name: self.voice_name.clone(),
            model_id: self.model_id.clone(),
        }
    }

    /// Store a config in prefs.
    #[must_use]
    pub fn from_config(config: &coursecraft_ai::ElevenLabsConfig) -> Self {
        Self {
            api_key: config.api_key.clone(),
            voice_id: config.voice_id.clone(),
            voice_name: config.voice_name.clone(),
            model_id: config.model_id.clone(),
        }
    }
}

fn is_zero_speed(speed: &u32) -> bool {
    *speed == 0
}

/// Which service the Narration from Text window used last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpeechSourcePref {
    /// The OpenAI-compatible endpoint in AI Settings.
    #[default]
    AiProvider,
    /// The author's own ElevenLabs account.
    ElevenLabs,
    /// A voice already installed in the operating system.
    ThisComputer,
    /// The downloaded Kokoro voice.
    Kokoro,
}

impl From<SpeechSourcePref> for coursecraft_ui_egui::SpeechSource {
    fn from(source: SpeechSourcePref) -> Self {
        match source {
            SpeechSourcePref::AiProvider => Self::AiProvider,
            SpeechSourcePref::ElevenLabs => Self::ElevenLabs,
            SpeechSourcePref::ThisComputer => Self::ThisComputer,
            SpeechSourcePref::Kokoro => Self::Kokoro,
        }
    }
}

impl From<coursecraft_ui_egui::SpeechSource> for SpeechSourcePref {
    fn from(source: coursecraft_ui_egui::SpeechSource) -> Self {
        match source {
            coursecraft_ui_egui::SpeechSource::AiProvider => Self::AiProvider,
            coursecraft_ui_egui::SpeechSource::ElevenLabs => Self::ElevenLabs,
            coursecraft_ui_egui::SpeechSource::ThisComputer => Self::ThisComputer,
            coursecraft_ui_egui::SpeechSource::Kokoro => Self::Kokoro,
        }
    }
}

/// User editor performance mode stored in `prefs.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PerformanceModePref {
    /// Automatically pick Lite on constrained devices or large courses.
    #[default]
    Auto,
    /// Standard cache ceilings and full editor preview detail.
    Standard,
    /// Reduced editor cache ceilings and preview detail.
    Lite,
}

impl From<coursecraft_ui_egui::coursecraft_render::PerformanceMode> for PerformanceModePref {
    fn from(mode: coursecraft_ui_egui::coursecraft_render::PerformanceMode) -> Self {
        match mode {
            coursecraft_ui_egui::coursecraft_render::PerformanceMode::Auto => Self::Auto,
            coursecraft_ui_egui::coursecraft_render::PerformanceMode::Standard => Self::Standard,
            coursecraft_ui_egui::coursecraft_render::PerformanceMode::Lite => Self::Lite,
        }
    }
}

impl From<PerformanceModePref> for coursecraft_ui_egui::coursecraft_render::PerformanceMode {
    fn from(mode: PerformanceModePref) -> Self {
        match mode {
            PerformanceModePref::Auto => Self::Auto,
            PerformanceModePref::Standard => Self::Standard,
            PerformanceModePref::Lite => Self::Lite,
        }
    }
}

/// Last normal desktop geometry, even when maximized.
/// `size` is in logical points; `position` is in physical pixels when
/// `position_physical` is `true`, or whole egui points for legacy 0.15.0 prefs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPrefs {
    pub position: Option<[i32; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub position_physical: bool,
    pub size: [i32; 2],
    pub maximized: bool,
}

// A malformed window entry alone should never trigger damaged-preferences
// recovery (which also disables automation).
fn read_window<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<WindowPrefs>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

/// Persisted user preferences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_window"
    )]
    pub window: Option<WindowPrefs>,
    #[serde(default)]
    pub recent: Vec<String>,
    /// Recently used Command Search action IDs (MRU order).
    #[serde(default)]
    pub recent_commands: Vec<String>,
    #[serde(default = "default_true")]
    pub automation_enabled: bool,
    #[serde(default)]
    pub theme: ThemePref,
    #[serde(default)]
    pub coach_marks_done: bool,
    /// Ids of guided tutorials the user has finished.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tutorials_done: Vec<String>,
    /// Optional AI endpoint, omitted entirely when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<AiPrefs>,
    /// Optional ElevenLabs narration settings, omitted when there are none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elevenlabs: Option<ElevenLabsPrefs>,
    /// Which service the Narration from Text window used last.
    #[serde(default)]
    pub speech_source: SpeechSourcePref,
    /// The voice chosen for the "This computer" narration source.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub system_voice: String,
    /// The voice chosen for the Kokoro narration source.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kokoro_voice: String,
    /// The Kokoro speech speed in percent. 0 means "not set", which reads as 100.
    #[serde(default, skip_serializing_if = "is_zero_speed")]
    pub kokoro_speed_percent: u32,
    /// The default offline transcription model id, omitted when unset.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub default_transcribe_model: String,
    /// Force offline speech models onto the CPU (off by default: automatic,
    /// which uses Metal on macOS when it works).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub speech_force_cpu: bool,
    /// Minutes between autosaves. 0 turns autosave off.
    #[serde(default = "default_autosave_minutes")]
    pub autosave_minutes: u32,
    /// How many earlier saves of each project to keep. 0 keeps none.
    #[serde(default = "default_versions_to_keep")]
    pub versions_to_keep: u32,
    /// Slide size of a new course.
    #[serde(default)]
    pub default_slide: DefaultSlideSize,
    /// Underline misspellings while editing text.
    #[serde(default = "default_true")]
    pub spell_check_as_you_type: bool,
    /// Words added to the personal dictionary.
    #[serde(default)]
    pub spell_words: Vec<String>,
    /// Folder of spelling dictionaries the author picked, omitted when unset.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dictionary_folder: String,
    /// Editor performance mode (`auto` / `standard` / `lite`).
    #[serde(default)]
    pub performance_mode: PerformanceModePref,
    /// The author's display name for comment replies, omitted when unset.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author_name: String,
    /// Check GitHub on startup for a newer desktop version (craft-update's check at start).
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    /// Preview gallery and picker choices live on the slide when hovering.
    #[serde(default = "default_true")]
    pub preview_choices_on_hover: bool,
    /// Draw slide-flow arrows in the Scenes panel.
    #[serde(default = "default_true")]
    pub flow_arrows: bool,
    #[serde(default = "default_true")]
    pub show_off_slide_objects: bool,
    /// The timeline's scale: fixed or not, and how long a second is.
    #[serde(default)]
    pub timeline_scale: coursecraft_ui_egui::TimelineScale,
    /// Selected device viewport for in-editor preview.
    #[serde(default)]
    pub preview_device: coursecraft_ui_egui::PreviewDevice,
    /// How the in-editor preview opens.
    #[serde(default)]
    pub preview_settings: coursecraft_ui_egui::PreviewSettings,
    /// The unit font sizes are shown in: points (default) or pixels.
    #[serde(default)]
    pub text_unit: coursecraft_ui_egui::text_units::TextUnit,
    /// Graphics backend for the next start (`auto`, `dx12`, `vulkan`, `metal`, `gl`).
    #[serde(default)]
    pub renderer: coursecraft_ui_egui::renderer::RendererPref,
    /// Interface language: `"auto"` follows the system, else a language code.
    #[serde(default = "default_language")]
    pub language: String,
    /// The ribbon replaces the flat toolbar.
    #[serde(default = "default_true")]
    pub ribbon: bool,
    /// The panels are docked, so they can be moved, tabbed, floated and closed.
    #[serde(default = "default_true")]
    pub docked_panels: bool,
    /// The docked panel arrangement (`craft_ui::docking::Workspace`); the editor
    /// checks it on load and falls back to the default arrangement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_layout: Option<serde_json::Value>,
    /// Which outer edges of the editor shell are collapsed to slim bars/rails.
    #[serde(default)]
    pub collapsed_panels: coursecraft_ui_egui::dock::CollapsedEdges,
    /// Pinned ribbon item ids on the Quick Access Toolbar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quick_access: Vec<String>,
    /// The layout generation `panel_layout` was saved by; 0 (absent) counts as 1. A layout
    /// older than the editor's generation is replaced by the default once.
    #[serde(default)]
    pub layout_generation: u32,
    /// Collapsed Properties sections and open More… links.
    #[serde(default)]
    pub properties_sections: coursecraft_ui_egui::properties::SectionPrefs,
}

fn default_language() -> String {
    coursecraft_ui_egui::i18n::AUTO.to_owned()
}

/// Largest autosave interval, in minutes.
pub const MAX_AUTOSAVE_MINUTES: u32 = 60;

fn default_autosave_minutes() -> u32 {
    1
}

/// Most file versions a project can keep.
pub const MAX_VERSIONS_TO_KEEP: u32 = 100;

fn default_versions_to_keep() -> u32 {
    10
}

/// The slide sizes a new course can start with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SlidePreset {
    #[default]
    Wide16x9,
    Wide16x10,
    Standard4x3,
    Square,
}

impl SlidePreset {
    /// Width and height in pixels.
    #[must_use]
    pub fn size(self) -> (u32, u32) {
        match self {
            Self::Wide16x9 => (1280, 720),
            Self::Wide16x10 => (1280, 800),
            Self::Standard4x3 => (960, 720),
            Self::Square => (1080, 1080),
        }
    }

    /// The preset with this size, if it is one.
    #[must_use]
    pub fn from_size(size: (u32, u32)) -> Option<Self> {
        [
            Self::Wide16x9,
            Self::Wide16x10,
            Self::Standard4x3,
            Self::Square,
        ]
        .into_iter()
        .find(|p| p.size() == size)
    }
}

/// Default slide size for new courses (16:9 HD).
pub const DEFAULT_SLIDE_SIZE: (u32, u32) = (1280, 720);

/// Allowed slide width range in pixels.
pub const SLIDE_W_RANGE: std::ops::RangeInclusive<u32> = 100..=7680;

/// Allowed slide height range in pixels.
pub const SLIDE_H_RANGE: std::ops::RangeInclusive<u32> = 100..=4320;

/// Backward-compatible default slide size stored in `prefs.json`.
///
/// Accepts both legacy [`SlidePreset`] strings (`"wide16x9"`, `"wide16x10"`,
/// `"standard4x3"`, `"square"`) and `{ "w": u32, "h": u32 }` custom sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultSlideSize {
    pub w: u32,
    pub h: u32,
}

impl Default for DefaultSlideSize {
    fn default() -> Self {
        Self {
            w: DEFAULT_SLIDE_SIZE.0,
            h: DEFAULT_SLIDE_SIZE.1,
        }
    }
}

impl From<SlidePreset> for DefaultSlideSize {
    fn from(preset: SlidePreset) -> Self {
        let (w, h) = preset.size();
        Self { w, h }
    }
}

impl DefaultSlideSize {
    /// Construct a [`DefaultSlideSize`] if `(w, h)` is within `100..=7680` × `100..=4320`.
    #[must_use]
    pub fn from_valid_size((w, h): (u32, u32)) -> Option<Self> {
        if SLIDE_W_RANGE.contains(&w) && SLIDE_H_RANGE.contains(&h) {
            Some(Self { w, h })
        } else {
            None
        }
    }

    /// Width and height in pixels.
    #[must_use]
    pub fn size(self) -> (u32, u32) {
        (self.w, self.h)
    }
}

impl Serialize for DefaultSlideSize {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Some(preset) = SlidePreset::from_size(self.size()) {
            preset.serialize(serializer)
        } else {
            #[derive(Serialize)]
            struct RawSize {
                w: u32,
                h: u32,
            }
            RawSize {
                w: self.w,
                h: self.h,
            }
            .serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for DefaultSlideSize {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Ok(val) = serde_json::Value::deserialize(deserializer) else {
            return Ok(Self::default());
        };
        if let Some(s) = val.as_str() {
            if let Ok(preset) =
                serde_json::from_value::<SlidePreset>(serde_json::Value::String(s.to_owned()))
            {
                return Ok(Self::from(preset));
            }
            return Ok(Self::default());
        }
        if let Some(obj) = val.as_object() {
            let w = obj
                .get("w")
                .and_then(serde_json::Value::as_u64)
                .and_then(|v| u32::try_from(v).ok());
            let h = obj
                .get("h")
                .and_then(serde_json::Value::as_u64)
                .and_then(|v| u32::try_from(v).ok());
            if let (Some(w), Some(h)) = (w, h)
                && let Some(valid) = Self::from_valid_size((w, h))
            {
                return Ok(valid);
            }
        }
        Ok(Self::default())
    }
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            window: None,
            recent: Vec::new(),
            recent_commands: Vec::new(),
            automation_enabled: true,
            theme: ThemePref::default(),
            coach_marks_done: false,
            tutorials_done: Vec::new(),
            ai: None,
            elevenlabs: None,
            speech_source: SpeechSourcePref::default(),
            system_voice: String::new(),
            kokoro_voice: String::new(),
            kokoro_speed_percent: 0,
            default_transcribe_model: String::new(),
            speech_force_cpu: false,
            autosave_minutes: default_autosave_minutes(),
            versions_to_keep: default_versions_to_keep(),
            default_slide: DefaultSlideSize::default(),
            spell_check_as_you_type: true,
            spell_words: Vec::new(),
            dictionary_folder: String::new(),
            language: default_language(),
            ribbon: true,
            docked_panels: true,
            panel_layout: None,
            collapsed_panels: coursecraft_ui_egui::dock::CollapsedEdges::default(),
            quick_access: Vec::new(),
            layout_generation: 0,
            properties_sections: coursecraft_ui_egui::properties::SectionPrefs::default(),
            performance_mode: PerformanceModePref::default(),
            author_name: String::new(),
            auto_check_updates: true,
            preview_choices_on_hover: true,
            flow_arrows: true,
            show_off_slide_objects: true,
            timeline_scale: coursecraft_ui_egui::TimelineScale::default(),
            preview_device: coursecraft_ui_egui::PreviewDevice::default(),
            preview_settings: coursecraft_ui_egui::PreviewSettings::default(),
            text_unit: coursecraft_ui_egui::text_units::TextUnit::default(),
            renderer: coursecraft_ui_egui::renderer::RendererPref::default(),
        }
    }
}

impl Prefs {
    /// The ribbon, docking and panel settings for the editor.
    #[must_use]
    pub fn layout(&self) -> coursecraft_ui_egui::dock::LayoutPrefs {
        coursecraft_ui_egui::dock::LayoutPrefs {
            ribbon: self.ribbon,
            docked: self.docked_panels,
            workspace: self.panel_layout.clone(),
            collapsed: self.collapsed_panels.clone(),
            quick_access: self.quick_access.clone(),
            layout_generation: self.layout_generation,
            sections: self.properties_sections.clone(),
        }
    }

    /// Store the editor's ribbon, docking and panel settings.
    pub fn set_layout(&mut self, layout: coursecraft_ui_egui::dock::LayoutPrefs) {
        self.ribbon = layout.ribbon;
        self.docked_panels = layout.docked;
        self.panel_layout = layout.workspace;
        self.collapsed_panels = layout.collapsed;
        self.quick_access = layout.quick_access;
        self.layout_generation = layout.layout_generation;
        self.properties_sections = layout.sections;
    }
}

impl Prefs {
    /// The autosave interval, repaired into range.
    #[must_use]
    pub fn autosave_minutes_clamped(&self) -> u32 {
        self.autosave_minutes.min(MAX_AUTOSAVE_MINUTES)
    }

    /// The number of versions to keep, repaired into range.
    #[must_use]
    pub fn versions_to_keep_clamped(&self) -> u32 {
        self.versions_to_keep.min(MAX_VERSIONS_TO_KEEP)
    }

    /// A new blank course at the default slide size.
    #[must_use]
    pub fn blank_course(&self) -> coursecraft_course::Course {
        let (w, h) = self.default_slide.size();
        coursecraft_engine::Session::new_course_with_size(
            "Untitled course",
            coursecraft_course::Size { w, h },
        )
        .course
    }

    /// Add a path to the recent files list, deduplicating and keeping at most [`MAX_RECENT`].
    pub fn add_recent(&mut self, path: &Path) {
        let path_str = path.to_string_lossy().to_string();
        self.recent.retain(|p| p != &path_str);
        self.recent.insert(0, path_str);
        self.recent.truncate(MAX_RECENT);
    }

    /// Remove a path from the recent files list.
    pub fn remove_recent(&mut self, path: &Path) {
        let path_str = path.to_string_lossy().to_string();
        self.recent.retain(|p| p != &path_str);
    }
}

pub use coursecraft_control::{
    ConfigLocation, PORTABLE_DATA_DIR, PORTABLE_MARKER, config_dir_from_env, config_location,
    is_portable_exe, resolve_config_location,
};

/// What reading `prefs.json` found.
struct PrefsRead {
    prefs: Prefs,
    /// The file existed but could not be read whole: invalid JSON, or a field of the
    /// wrong type (that field, and only that field, falls back to its default).
    damaged: bool,
}

/// Read `prefs.json` without touching the file. A missing file is normal (defaults, not
/// damaged). A damaged one keeps every field that still reads, field by field.
fn read_prefs(config_dir: &Path) -> PrefsRead {
    let Ok(data) = std::fs::read(config_dir.join("prefs.json")) else {
        return PrefsRead {
            prefs: Prefs::default(),
            damaged: false,
        };
    };
    if let Ok(prefs) = serde_json::from_slice::<Prefs>(&data) {
        return PrefsRead {
            prefs,
            damaged: false,
        };
    }
    let Ok(serde_json::Value::Object(file)) = serde_json::from_slice::<serde_json::Value>(&data)
    else {
        return PrefsRead {
            prefs: Prefs::default(),
            damaged: true,
        };
    };
    // Every field of `Prefs` has a default, so a map of just the fields that read
    // cleanly always loads. Add the file's fields one at a time and keep each that
    // still loads.
    let mut accepted = serde_json::Map::new();
    for (key, value) in file {
        let mut trial = accepted.clone();
        trial.insert(key, value);
        if serde_json::from_value::<Prefs>(serde_json::Value::Object(trial.clone())).is_ok() {
            accepted = trial;
        }
    }
    PrefsRead {
        prefs: serde_json::from_value(serde_json::Value::Object(accepted)).unwrap_or_default(),
        damaged: true,
    }
}

/// Load preferences from `prefs.json` inside the specified directory.
///
/// Never touches the file and never crashes: a missing file gives the defaults, and a
/// damaged one gives every field that still reads. Use [`load_prefs_recovering`] where
/// the author should be told and the damaged file kept.
#[must_use]
pub fn load_prefs(config_dir: &Path) -> Prefs {
    read_prefs(config_dir).prefs
}

/// Load preferences at startup. A damaged `prefs.json` is renamed to
/// `prefs.json.corrupt-<unix seconds>` (so it is never silently overwritten), the fields
/// that still read are kept, automation stays off, and the second value is a message to
/// show the author once.
#[must_use]
pub fn load_prefs_recovering(config_dir: &Path) -> (Prefs, Option<String>) {
    let PrefsRead { mut prefs, damaged } = read_prefs(config_dir);
    if !damaged {
        return (prefs, None);
    }
    // A control server started from a damaged file would be a guess.
    prefs.automation_enabled = false;
    let file = config_dir.join("prefs.json");
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let kept = (0..100u32).find_map(|n| {
        let name = if n == 0 {
            format!("prefs.json.corrupt-{secs}")
        } else {
            format!("prefs.json.corrupt-{secs}-{n}")
        };
        let target = config_dir.join(name);
        (!target.exists() && std::fs::rename(&file, &target).is_ok()).then_some(target)
    });
    if kept.is_some() {
        // The damaged file is safe aside: write what was kept (automation off) so a quit
        // without changing a setting does not drop it, or turn automation back on.
        let _ = save_prefs(config_dir, &prefs);
    }
    let notice = match kept {
        Some(path) => coursecraft_ui_egui::i18n::translate_with(
            "CourseCraft could not read your saved settings, so it kept what it could and set the rest to their defaults. Automation is turned off. The damaged file was kept as {path}.",
            &[(
                "path",
                &coursecraft_ui_egui::i18n::ltr(&path.display().to_string()),
            )],
        ),
        None => coursecraft_ui_egui::i18n::translate_with(
            "CourseCraft could not read your saved settings, so it kept what it could and set the rest to their defaults. Automation is turned off.",
            &[],
        ),
    };
    (prefs, Some(notice))
}

/// Save preferences to `prefs.json` inside the specified directory.
///
/// # Errors
/// Returns an error if the directory cannot be created or the file cannot be written.
pub fn save_prefs(config_dir: &Path, prefs: &Prefs) -> Result<(), String> {
    if let Err(e) = std::fs::create_dir_all(config_dir) {
        return Err(format!("Failed to create config directory: {e}"));
    }
    let prefs_file = config_dir.join("prefs.json");
    let json = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    // Created private from the start: the file may hold API keys.
    crate::files::write_atomic_private(&prefs_file, json.as_bytes())
        .map_err(|e| format!("Failed to write preferences: {e}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{PerformanceModePref, Prefs, load_prefs, save_prefs};

    #[test]
    fn prefs_saved_before_the_properties_panel_load_at_generation_zero() {
        // A file from before the layout generation and the Properties sections.
        let json = r#"{"recent":["a.ccproj"],"ribbon":true,"docked_panels":true}"#;
        let prefs: Prefs = serde_json::from_str(json).expect("old prefs read");
        assert_eq!(prefs.layout_generation, 0);
        assert_eq!(
            prefs.properties_sections,
            coursecraft_ui_egui::properties::SectionPrefs::default()
        );
        let layout = prefs.layout();
        assert_eq!(layout.layout_generation, 0, "carried into the layout");
        assert!(layout.sections.collapsed.is_empty());
        assert!(layout.sections.more_open.is_empty());
        // And back: the editor's values are stored and saved.
        let mut stored = prefs.clone();
        let mut changed = layout;
        changed.layout_generation = 2;
        changed
            .sections
            .set_collapsed(coursecraft_ui_egui::panels::Section::ObjectStyle, true);
        stored.set_layout(changed.clone());
        let text = serde_json::to_string(&stored).expect("prefs write");
        let again: Prefs = serde_json::from_str(&text).expect("prefs read back");
        assert_eq!(again.layout().layout_generation, 2);
        assert_eq!(again.layout().sections, changed.sections);
    }

    fn portable_test_dir(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("coursecraft-portable-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn portable_marker_puts_settings_beside_the_program() {
        let dir = portable_test_dir("on");
        let exe = dir.join("coursecraft.exe");
        std::fs::write(dir.join(super::PORTABLE_MARKER), "portable").expect("marker");
        let normal = Some(dir.join("appdata"));
        let loc = super::resolve_config_location(Some(&exe), normal);
        let data = dir.join(super::PORTABLE_DATA_DIR);
        assert_eq!(loc.dir.as_deref(), Some(data.as_path()));
        assert_eq!(loc.notice, None);
        assert!(data.is_dir(), "portable data folder is created");
        // Settings saved there load back from the same folder.
        let mut prefs = Prefs::default();
        prefs.recent.push("course.ccproj".to_owned());
        save_prefs(&data, &prefs).expect("save");
        assert_eq!(load_prefs(&data).recent, prefs.recent);
        assert!(
            !dir.join("appdata").exists(),
            "nothing written to the user folder"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_marker_the_user_folder_is_used() {
        let dir = portable_test_dir("off");
        let exe = dir.join("coursecraft.exe");
        let normal = Some(dir.join("appdata"));
        let loc = super::resolve_config_location(Some(&exe), normal.clone());
        assert_eq!(loc.dir, normal);
        assert_eq!(loc.notice, None);
        assert!(!dir.join(super::PORTABLE_DATA_DIR).exists());
        assert_eq!(
            super::resolve_config_location(None, normal.clone()).dir,
            normal
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unwritable_portable_folder_falls_back_with_a_notice() {
        let dir = portable_test_dir("blocked");
        let exe = dir.join("coursecraft.exe");
        std::fs::write(dir.join(super::PORTABLE_MARKER), "portable").expect("marker");
        // A file where the data folder should be makes the folder impossible to create.
        std::fs::write(dir.join(super::PORTABLE_DATA_DIR), "not a folder").expect("blocker");
        let normal = Some(dir.join("appdata"));
        let loc = super::resolve_config_location(Some(&exe), normal.clone());
        assert_eq!(loc.dir, normal);
        let notice = loc.notice.expect("notice");
        assert!(notice.contains("Portable mode"), "{notice}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn performance_mode_defaults_to_auto_on_older_json_and_round_trips() {
        let dir = std::env::temp_dir().join(format!(
            "coursecraft-prefs-perf-mode-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        // Older prefs.json without `performance_mode` must default to Auto.
        std::fs::write(dir.join("prefs.json"), r#"{"recent": []}"#).expect("write old prefs");
        let old = load_prefs(&dir);
        assert_eq!(old.performance_mode, PerformanceModePref::Auto);

        for mode in [
            PerformanceModePref::Standard,
            PerformanceModePref::Lite,
            PerformanceModePref::Auto,
        ] {
            let prefs = Prefs {
                performance_mode: mode,
                ..Prefs::default()
            };
            save_prefs(&dir, &prefs).expect("save prefs");
            let loaded = load_prefs(&dir);
            assert_eq!(loaded.performance_mode, mode);
            let render_mode: coursecraft_ui_egui::coursecraft_render::PerformanceMode = mode.into();
            assert_eq!(PerformanceModePref::from(render_mode), mode);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn up09_update_prefs_backward_compat_and_round_trip() {
        let dir =
            std::env::temp_dir().join(format!("coursecraft-prefs-up09-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        // A prefs.json without the update field loads with the check on.
        std::fs::write(dir.join("prefs.json"), r#"{"recent": []}"#).expect("write legacy prefs");
        let legacy = load_prefs(&dir);
        assert!(legacy.auto_check_updates);

        // Turning the check off survives a save and reload.
        let populated = Prefs {
            auto_check_updates: false,
            ..Prefs::default()
        };
        save_prefs(&dir, &populated).expect("save prefs");
        let reloaded = load_prefs(&dir);
        assert!(!reloaded.auto_check_updates);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m50_s7_prefs_roundtrip_recent_commands_and_defaults_empty() {
        let dir =
            std::env::temp_dir().join(format!("coursecraft-prefs-m50s7-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        std::fs::write(dir.join("prefs.json"), r#"{"recent": []}"#).expect("write legacy prefs");
        let legacy = load_prefs(&dir);
        assert!(legacy.recent_commands.is_empty());

        let populated = Prefs {
            recent_commands: vec![
                "ribbon.slide.duplicate".to_owned(),
                "panel.Triggers".to_owned(),
            ],
            ..Prefs::default()
        };
        save_prefs(&dir, &populated).expect("save prefs");
        let reloaded = load_prefs(&dir);
        assert_eq!(
            reloaded.recent_commands,
            vec!["ribbon.slide.duplicate", "panel.Triggers"]
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m50_s9_prefs_preview_choices_on_hover_defaults_true_and_roundtrips() {
        let dir =
            std::env::temp_dir().join(format!("coursecraft-prefs-m50s9-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        std::fs::write(dir.join("prefs.json"), r#"{"recent": []}"#).expect("write legacy prefs");
        let legacy = load_prefs(&dir);
        assert!(legacy.preview_choices_on_hover);

        let populated = Prefs {
            preview_choices_on_hover: false,
            ..Prefs::default()
        };
        save_prefs(&dir, &populated).expect("save prefs");
        let reloaded = load_prefs(&dir);
        assert!(!reloaded.preview_choices_on_hover);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prefs_text_unit_defaults_to_points() {
        use coursecraft_ui_egui::text_units::TextUnit;
        let dir =
            std::env::temp_dir().join(format!("coursecraft-prefs-m69t7-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        std::fs::write(dir.join("prefs.json"), r#"{"recent": []}"#).expect("write legacy prefs");
        assert_eq!(load_prefs(&dir).text_unit, TextUnit::Points);

        let populated = Prefs {
            text_unit: TextUnit::Pixels,
            ..Prefs::default()
        };
        save_prefs(&dir, &populated).expect("save prefs");
        assert_eq!(load_prefs(&dir).text_unit, TextUnit::Pixels);
        assert!(
            std::fs::read_to_string(dir.join("prefs.json"))
                .expect("read prefs")
                .contains("\"pixels\"")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m101_t6b_prefs_round_trips_default_transcribe_model() {
        let dir =
            std::env::temp_dir().join(format!("coursecraft-prefs-m101t6b-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        // An older prefs file without the field loads with no default model.
        std::fs::write(dir.join("prefs.json"), r#"{"recent": []}"#).expect("write legacy prefs");
        let legacy = load_prefs(&dir);
        assert_eq!(legacy.default_transcribe_model, "");

        let populated = Prefs {
            default_transcribe_model: "whisper-small-en".to_owned(),
            ..Prefs::default()
        };
        save_prefs(&dir, &populated).expect("save prefs");
        let reloaded = load_prefs(&dir);
        assert_eq!(reloaded.default_transcribe_model, "whisper-small-en");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m107_s4_prefs_round_trips_speech_force_cpu_default_off() {
        let dir = std::env::temp_dir().join(format!(
            "coursecraft-prefs-force-cpu-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        // An older prefs file without the field loads with automatic devices.
        std::fs::write(dir.join("prefs.json"), r#"{"recent": []}"#).expect("write legacy prefs");
        let legacy = load_prefs(&dir);
        assert!(!legacy.speech_force_cpu);

        let populated = Prefs {
            speech_force_cpu: true,
            ..Prefs::default()
        };
        save_prefs(&dir, &populated).expect("save prefs");
        let reloaded = load_prefs(&dir);
        assert!(reloaded.speech_force_cpu);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m43_s1_prefs_round_trips_preview_device() {
        use coursecraft_ui_egui::PreviewDevice;

        let dir =
            std::env::temp_dir().join(format!("coursecraft-prefs-m43s1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        std::fs::write(dir.join("prefs.json"), r#"{"recent": []}"#).expect("write legacy prefs");
        assert_eq!(load_prefs(&dir).preview_device, PreviewDevice::Desktop);

        let populated = Prefs {
            preview_device: PreviewDevice::PhonePortrait,
            preview_settings: coursecraft_ui_egui::PreviewSettings {
                muted: true,
                ..Default::default()
            },
            ..Prefs::default()
        };
        save_prefs(&dir, &populated).expect("save prefs");
        assert_eq!(
            load_prefs(&dir).preview_device,
            PreviewDevice::PhonePortrait
        );
        assert!(load_prefs(&dir).preview_settings.muted);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rel0190_f4_author_name_defaults_empty_and_round_trips() {
        let dir = std::env::temp_dir().join(format!(
            "coursecraft-prefs-rel0190f4-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        // A 0.18.0 prefs.json has no author_name: it loads empty, and an
        // empty name is omitted from the file again.
        std::fs::write(dir.join("prefs.json"), r#"{"recent": []}"#).expect("write legacy prefs");
        let legacy = load_prefs(&dir);
        assert_eq!(legacy.author_name, "");
        assert!(
            !serde_json::to_string(&legacy)
                .expect("write prefs")
                .contains("author_name"),
            "an unset name is not written"
        );

        // A set name survives a save and reload.
        let populated = Prefs {
            author_name: "Alex Author".to_owned(),
            ..Prefs::default()
        };
        save_prefs(&dir, &populated).expect("save prefs");
        assert_eq!(load_prefs(&dir).author_name, "Alex Author");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
