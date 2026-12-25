//! Theme packs in the editor (docs/spec/theme-pack.md): the pack dialog, "Save theme as
//! pack", "Manage theme packs" and the headed list under Design › Themes.
//!
//! Files belong to the app: it reads and writes `.cctheme` files and the library folder, and
//! talks to the editor through [`EditorRequest`], [`Editor::open_theme_pack`] and
//! [`Editor::set_theme_pack_library`]. Applying a pack is `theme.apply_pack`.
//!
//! The built-in packs are made by the engine and need no file: they are listed before the
//! installed ones and can be applied and exported, not renamed or deleted.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use coursecraft_course::{
    Color, Course, MAX_PACK_VARIANTS, ObjectKind, PackColors, PackDescription, PackVariant,
    Severity, Theme, stable_uid, theme_pack_media_keys,
};
use coursecraft_engine::{
    BuiltPack, LeftOut, PackChoice, build_theme_pack, builtin_theme_pack, builtin_theme_pack_list,
    pack_colors,
};
use coursecraft_format::{
    PackError, ThemePack, check_theme_pack, read_theme_pack, write_theme_pack,
};
use coursecraft_render::{
    DrawItem, Highlight, MediaCache, Palette, SlideTransform, paint, palette,
};
use egui::{Color32, CornerRadius, Id, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde_json::{Value as Json, json};

use crate::dialog::Dialog;
use crate::i18n::{ltr, translate_with, trn_count};
use crate::shortcuts::EscapeWindow;
use crate::{Editor, EditorRequest, MediaStore, MemoryMediaSource};

/// Thumbnails composed in one frame at most.
const COMPOSE_PER_FRAME: usize = 6;
/// Lines of one list in the report before "and N more".
const LIST_LIMIT: usize = 6;
/// Most credit lines a pack description allows (`docs/spec/theme-pack.md`).
const MAX_SAVE_CREDITS: usize = 50;
/// Most characters on one credit line (`docs/spec/theme-pack.md`).
const MAX_SAVE_CREDIT_CHARS: usize = 200;

/// A pack read from a file, checked and ready to show.
#[derive(Debug, Clone)]
pub struct LoadedPack {
    pub pack: Arc<ThemePack>,
    /// What the check warns about.
    pub warnings: Vec<String>,
}

/// One file of the desktop's theme pack folder.
#[derive(Debug, Clone)]
pub struct ThemePackEntry {
    /// How the app knows the file again.
    pub key: String,
    /// The pack's name, or the file name of a damaged one.
    pub name: String,
    pub author: String,
    /// Why the file cannot be used.
    pub damaged: Option<String>,
    /// The pack without its media: enough for a picture and a hover preview.
    pub look: Option<Arc<ThemePack>>,
    /// Tells packs apart that differ only in their media.
    media: String,
    /// The heading font's file, for the name on the pack's tile.
    face: Option<Arc<[u8]>>,
}

/// The file of the font `pack` sets its headings in, when the pack carries one that reads
/// as a font.
fn heading_face(pack: &ThemePack) -> Option<Arc<[u8]>> {
    let theme = &pack.course.theme;
    let family = theme.heading_font.as_ref().unwrap_or(&theme.font);
    let face = pack
        .course
        .fonts
        .iter()
        .filter(|f| &f.family == family && !f.style.is_italic())
        .min_by_key(|f| f.weight_value().abs_diff(700))?;
    let (_, bytes) = pack.media.iter().find(|(name, _)| *name == face.src)?;
    // A damaged file must never reach the text renderer.
    coursecraft_media::font_collection_info(bytes).ok()?;
    Some(Arc::from(bytes.as_slice()))
}

/// Whether `key` names a built-in pack.
fn is_builtin(key: &str) -> bool {
    builtin_theme_pack_list().iter().any(|p| p.key == key)
}

/// Whether `description` is that of a built-in pack, whose words the app translates.
fn is_builtin_description(description: &PackDescription) -> bool {
    builtin_theme_pack_list()
        .iter()
        .any(|p| p.key.strip_prefix("builtin:") == description.id.strip_prefix("builtin-"))
}

/// A word of a pack as shown: translated for a built-in pack, isolated for any other.
fn pack_word(builtin: bool, word: &str) -> String {
    if builtin {
        tl!(word).to_owned()
    } else {
        ltr(word)
    }
}

/// Plain-language warnings for a built-in pack, e.g. in the browser build where
/// bundled font files are not shipped.
pub(crate) fn builtin_pack_warnings(pack: &ThemePack) -> Vec<String> {
    let mut warnings = Vec::new();
    // The browser build does not carry the font files.
    if pack.media.is_empty() {
        warnings.push(
            tl!("This version of the app does not carry the pack's fonts, so its text shows in Inter.")
                .to_owned(),
        );
    }
    warnings
}

/// The built-in pack `key`, made in memory and ready to show.
fn load_builtin(key: &str) -> Result<LoadedPack, String> {
    let pack = builtin_theme_pack(key)
        .ok_or_else(|| tl!("This theme pack is not available.").to_owned())?;
    let warnings = builtin_pack_warnings(&pack);
    Ok(LoadedPack {
        pack: Arc::new(pack),
        warnings,
    })
}

/// The built-in packs as the lists show them.
fn builtin_entries() -> Vec<ThemePackEntry> {
    builtin_theme_pack_list()
        .iter()
        .map(|info| ThemePackEntry::new(info.key.to_owned(), load_builtin(info.key)))
        .collect()
}

fn media_print(media: &[(String, Vec<u8>)]) -> String {
    let mut files: Vec<&(String, Vec<u8>)> = media.iter().collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let parts: Vec<&[u8]> = files
        .iter()
        .flat_map(|(name, bytes)| [name.as_bytes(), bytes.as_slice()])
        .collect();
    stable_uid(&parts)
}

/// Media files needed to draw the pack's first design (its layout, parent master, and
/// embedded fonts).
fn first_design_media(pack: &ThemePack) -> Vec<(String, Vec<u8>)> {
    let Some((first_id, _)) = designs_of(&pack.course).into_iter().next() else {
        return Vec::new();
    };
    let mut needed = BTreeSet::new();
    for slide in pack.course.master_chain(&first_id) {
        coursecraft_course::visit_slide_media(slide, &mut |r| {
            let src = r.src.trim();
            if !src.is_empty() {
                needed.insert(src.to_owned());
            }
        });
    }
    for face in &pack.course.fonts {
        let src = face.src.trim();
        if !src.is_empty() {
            needed.insert(src.to_owned());
        }
    }
    pack.media
        .iter()
        .filter(|(name, _)| needed.contains(name))
        .cloned()
        .collect()
}

impl ThemePackEntry {
    /// The entry of the file `key`, from reading it.
    #[must_use]
    pub fn new(key: String, read: Result<LoadedPack, String>) -> Self {
        match read {
            Ok(loaded) => Self {
                name: loaded.pack.description.name.clone(),
                author: loaded.pack.description.author.clone(),
                damaged: None,
                media: media_print(&loaded.pack.media),
                face: heading_face(&loaded.pack),
                look: Some(Arc::new(ThemePack {
                    description: loaded.pack.description.clone(),
                    course: loaded.pack.course.clone(),
                    media: first_design_media(&loaded.pack),
                })),
                key,
            },
            Err(reason) => Self {
                name: key.clone(),
                author: String::new(),
                damaged: Some(reason),
                look: None,
                media: String::new(),
                face: None,
                key,
            },
        }
    }
}

/// Read and check the bytes of a `.cctheme` file. Pure, so the app can run it off the
/// interface thread.
///
/// # Errors
/// What is wrong with the file, in words to show.
pub fn load_pack(bytes: &[u8]) -> Result<LoadedPack, String> {
    let pack = read_theme_pack(bytes).map_err(|e| pack_error_words(&e))?;
    let issues = check_theme_pack(&pack);
    if let Some(error) = issues.iter().find(|i| i.severity == Severity::Error) {
        return Err(translate_with(
            "The pack has a problem that stops it being used: {detail}",
            &[("detail", &ltr(&error.message))],
        ));
    }
    Ok(LoadedPack {
        warnings: issues.into_iter().map(|i| i.message).collect(),
        pack: Arc::new(pack),
    })
}

/// Why a pack could not be read or written, in plain words.
#[must_use]
pub fn pack_error_words(error: &PackError) -> String {
    let detailed = |template: &str, detail: &str| translate_with(template, &[("detail", detail)]);
    match error {
        PackError::NotAThemePack => tl!("This file is not a theme pack.").to_owned(),
        PackError::NewerVersion(_) => {
            tl!("This theme pack needs a newer version of CourseCraft.").to_owned()
        }
        PackError::Description(detail) => detailed(
            "The pack's description cannot be used: {detail}",
            &ltr(detail),
        ),
        PackError::TooMany(_) => {
            tl!("This theme pack holds too many slide designs or templates.").to_owned()
        }
        PackError::Entry(detail) => detailed(
            "The pack has a problem that stops it being used: {detail}",
            &ltr(detail),
        ),
        PackError::Refused(issues) => detailed(
            "The pack has a problem that stops it being used: {detail}",
            &ltr(issues
                .iter()
                .find(|i| i.severity == Severity::Error)
                .map_or("", |i| i.message.as_str())),
        ),
        PackError::Format(detail) => detailed(
            "The file is damaged or cannot be read: {detail}",
            &ltr(&detail.to_string()),
        ),
    }
}

/// A file name for a pack called `name`: letters, digits, `-` and `_`, safe on every
/// system, ending in `.cctheme`.
#[must_use]
pub fn pack_file_name(name: &str) -> String {
    let mut stem = String::new();
    for ch in name.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            stem.extend(ch.to_lowercase());
        } else if !stem.is_empty() && !stem.ends_with('-') {
            stem.push('-');
        }
    }
    let mut stem: String = stem.chars().take(48).collect();
    while stem.ends_with('-') {
        stem.pop();
    }
    // Names Windows keeps for devices.
    let reserved = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    if stem.is_empty() {
        "theme".clone_into(&mut stem);
    } else if reserved {
        stem.push_str("-theme");
    }
    format!("{stem}.cctheme")
}

/// Where a saved pack goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackTarget {
    /// The library folder, over the file `replace` when set (from "Save theme as pack").
    Library { replace: Option<String> },
    /// A file the author chooses (a download in the browser).
    File,
    /// The library folder, added from an opened pack file in the pack dialog.
    AddToLibrary { replace: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ReportKey {
    revision: u64,
    variant: Option<String>,
    designs: bool,
    templates: bool,
}

#[derive(Debug, Clone)]
struct Thumb {
    bg: Color32,
    items: Arc<[DrawItem]>,
    pictures: Arc<[coursecraft_course::Rect]>,
}

/// Pictures of one pack's designs in one variant's colours.
#[derive(Default)]
struct Pictures {
    variant: Option<String>,
    course: Option<Arc<Course>>,
    media: MediaStore,
    cache: MediaCache,
    thumbs: HashMap<String, Thumb>,
}

impl std::fmt::Debug for Pictures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pictures")
            .field("variant", &self.variant)
            .field("thumbs", &self.thumbs.len())
            .finish_non_exhaustive()
    }
}

/// The open pack dialog.
#[derive(Debug)]
pub struct PackDialog {
    pub(crate) loaded: LoadedPack,
    /// The chosen colour variant; `None` is the pack's own colours.
    pub(crate) variant: Option<String>,
    pub(crate) colors_only: bool,
    pub(crate) templates: bool,
    /// From a file rather than the library.
    from_file: bool,
    report: Option<(ReportKey, Result<Json, String>)>,
    /// The library file with this pack's id, and whether it holds the same pack.
    installed: Option<(String, bool)>,
    pictures: Pictures,
    /// Thumbnails composed in the current pass.
    budget: (u64, usize),
}

/// One colour variant being edited.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VariantDraft {
    pub name: String,
    pub colors: PackColors,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CheckKey {
    revision: u64,
    masters: BTreeSet<String>,
    templates: BTreeSet<String>,
}

#[derive(Debug, Clone)]
struct Checked {
    left_out: Vec<LeftOut>,
    standard_designs: bool,
    errors: Vec<String>,
}

/// The "Save theme as pack" dialog.
#[derive(Debug, Default)]
pub struct SaveDialog {
    pub(crate) name: String,
    pub(crate) author: String,
    pub(crate) description: String,
    pub(crate) licence: String,
    pub(crate) credits: String,
    pub(crate) masters: BTreeSet<String>,
    pub(crate) templates: BTreeSet<String>,
    pub(crate) variants: Vec<VariantDraft>,
    pub(crate) replace: bool,
    pub(crate) error: Option<String>,
    /// True once this dialog has sent a `SaveThemePack` request.
    saving: bool,
    checked: Option<(CheckKey, Checked)>,
}

/// Theme pack state of the editor.
#[derive(Debug, Default)]
pub struct ThemePacksState {
    /// The app keeps a library folder (desktop).
    pub(crate) library_available: bool,
    /// The app can open and save pack files at all.
    pub(crate) files_available: bool,
    pub(crate) library: Vec<ThemePackEntry>,
    pub(crate) dialog: Option<PackDialog>,
    pub(crate) save: Option<SaveDialog>,
    pub(crate) error: Option<String>,
    pub(crate) manager_open: bool,
    /// The pack being renamed and the name typed so far.
    pub(crate) rename: Option<(String, String)>,
    /// One-shot flag to focus the rename input on the first frame it appears.
    rename_focus: bool,
    /// One-shot key to return focus to a row's Rename button when rename ends.
    return_rename_focus: Option<String>,
    pub(crate) confirm_delete: Option<String>,
    /// Open the Themes list on the next frame (snapshots).
    pub(crate) open_list: bool,
    /// The built-in packs, made the first time a list shows them.
    builtin: Option<Arc<[ThemePackEntry]>>,
    manager_pictures: HashMap<String, Pictures>,
    /// Shared per-frame thumbnail compose budget across all manager rows.
    manager_budget: (u64, usize),
}

impl ThemePacksState {
    fn builtin(&mut self) -> Arc<[ThemePackEntry]> {
        Arc::clone(self.builtin.get_or_insert_with(|| builtin_entries().into()))
    }

    /// Another course took this one's place: what was worked out from the old one goes.
    pub(crate) fn course_replaced(&mut self) {
        self.save = None;
        if let Some(dialog) = &mut self.dialog {
            dialog.report = None;
        }
    }

    #[cfg(test)]
    pub(crate) fn has_builtin_cache(&self) -> bool {
        self.builtin.is_some()
    }

    #[cfg(test)]
    pub(crate) fn manager_composed_count(&self) -> usize {
        self.manager_pictures.values().map(|p| p.thumbs.len()).sum()
    }

    #[cfg(test)]
    pub(crate) fn manager_media_has(&self, key: &str, media_key: &str) -> bool {
        self.manager_pictures
            .get(key)
            .is_some_and(|p| p.media.get(media_key).is_some())
    }

    /// The library pack with the id of `pack`, and whether it holds the same look.
    fn installed(&self, pack: &ThemePack) -> Option<(String, bool)> {
        let media = media_print(&pack.media);
        let course = serde_json::to_value(&pack.course).ok();
        let mut other = None;
        for entry in &self.library {
            let Some(look) = &entry.look else { continue };
            if look.description.id != pack.description.id {
                continue;
            }
            if entry.media == media
                && look.description == pack.description
                && serde_json::to_value(&look.course).ok() == course
            {
                return Some((entry.key.clone(), true));
            }
            other.get_or_insert_with(|| (entry.key.clone(), false));
        }
        other
    }
}

/// What a button, the list or command search asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    Open,
    Save,
    Manage,
    Apply(String),
}

pub(crate) fn run_action(editor: &mut Editor, action: &Action, requests: &mut Vec<EditorRequest>) {
    match action {
        Action::Open => requests.push(EditorRequest::PickThemePack),
        Action::Save => open_save(editor),
        Action::Manage => {
            editor.ui.theme_packs.manager_open = true;
            requests.push(EditorRequest::RefreshThemePacks);
        }
        Action::Apply(key) if is_builtin(key) => editor.open_theme_pack(load_builtin(key), false),
        Action::Apply(key) => requests.push(EditorRequest::LoadThemePack { key: key.clone() }),
    }
}

/// Write the built-in pack `key` to a file the author chooses.
fn export_builtin(editor: &mut Editor, key: &str, requests: &mut Vec<EditorRequest>) {
    let written = load_builtin(key).and_then(|loaded| {
        write_theme_pack(&loaded.pack)
            .map(|bytes| (pack_file_name(&loaded.pack.description.name), bytes))
            .map_err(|e| pack_error_words(&e))
    });
    match written {
        Ok((file_name, bytes)) => requests.push(EditorRequest::SaveThemePack {
            file_name,
            bytes,
            target: PackTarget::File,
        }),
        Err(reason) => editor.ui.theme_packs.error = Some(reason),
    }
}

impl Editor {
    /// Tell the editor the app can open and save pack files, and whether it keeps a
    /// library of them.
    pub fn set_theme_pack_support(&mut self, library: bool) {
        self.ui.theme_packs.files_available = true;
        self.ui.theme_packs.library_available = library;
    }

    /// The packs in the library folder, as they are now.
    pub fn set_theme_pack_library(&mut self, mut entries: Vec<ThemePackEntry>) {
        entries.sort_by(|a, b| {
            (a.damaged.is_some(), a.name.to_lowercase(), &a.key).cmp(&(
                b.damaged.is_some(),
                b.name.to_lowercase(),
                &b.key,
            ))
        });
        let state = &mut self.ui.theme_packs;
        state.library = entries;
        state.manager_pictures.clear();
        if let Some((key, _)) = &state.rename
            && !state.library.iter().any(|e| &e.key == key)
        {
            state.rename = None;
            state.rename_focus = false;
        }
        if let Some(mut dialog) = state.dialog.take() {
            dialog.installed = state.installed(&dialog.loaded.pack);
            state.dialog = Some(dialog);
        }
    }

    /// Whether the pack dialog is open.
    #[must_use]
    pub fn has_open_theme_pack(&self) -> bool {
        self.ui.theme_packs.dialog.is_some()
    }

    /// The current theme pack error shown in the problem dialog, if any.
    #[must_use]
    pub fn theme_pack_error(&self) -> Option<&str> {
        self.ui.theme_packs.error.as_deref()
    }

    /// The names of the library's packs, as listed.
    #[must_use]
    pub fn theme_pack_names(&self) -> Vec<&str> {
        self.ui
            .theme_packs
            .library
            .iter()
            .map(|e| e.name.as_str())
            .collect()
    }

    /// Whether the manager is on screen, so the app should watch the folder.
    #[must_use]
    pub fn theme_pack_manager_open(&self) -> bool {
        self.ui.theme_packs.manager_open
    }

    /// Show the pack dialog for a pack that was read, or why it could not be. Nothing is
    /// added to the course or the library.
    pub fn open_theme_pack(&mut self, read: Result<LoadedPack, String>, from_file: bool) {
        // A dropped or picked file can arrive over Insert Slide: the pack takes its place.
        self.ui.insert_slide_dialog.open = false;
        match read {
            Ok(loaded) => {
                let variant = current_variant(&self.session.course.theme, &loaded.pack.description);
                let pictures = Pictures {
                    media: pack_media_store(&loaded.pack),
                    ..Pictures::default()
                };
                let state = &mut self.ui.theme_packs;
                state.error = None;
                state.dialog = Some(PackDialog {
                    installed: state.installed(&loaded.pack),
                    templates: !loaded.pack.course.templates.is_empty(),
                    loaded,
                    variant,
                    colors_only: false,
                    from_file,
                    report: None,
                    pictures,
                    budget: (0, 0),
                });
            }
            Err(reason) => self.ui.theme_packs.error = Some(reason),
        }
    }

    /// How writing a pack from "Save theme as pack" went. A success closes the Save
    /// dialog; a failure is shown in it (or in the problem dialog if none is open). The
    /// app calls nothing when the author cancels the file chooser.
    pub fn theme_pack_saved(&mut self, result: Result<(), String>) {
        let state = &mut self.ui.theme_packs;
        match result {
            Ok(()) => {
                if state.save.as_ref().is_some_and(|s| s.saving) {
                    state.save = None;
                }
                self.set_status(tl!("Theme pack saved"));
            }
            Err(reason) => match &mut state.save {
                Some(save) if save.saving => save.error = Some(reason),
                _ => state.error = Some(reason),
            },
        }
    }

    /// How adding an opened pack to the library from the pack dialog went; never
    /// touches an open "Save theme as pack" dialog.
    pub fn theme_pack_added(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => self.set_status(tl!("Theme pack saved")),
            Err(reason) => self.ui.theme_packs.error = Some(reason),
        }
    }

    /// Report a failure from a background library write (export or rename) so it reaches
    /// the author even when a modal dialog is open.
    pub fn show_theme_pack_error(&mut self, reason: String) {
        self.set_status(reason.clone());
        self.ui.theme_packs.error = Some(reason);
    }

    /// Apply the pack of the open dialog with its choices, in one undo step.
    pub fn apply_open_theme_pack(&mut self) {
        if blocked(self).is_some() {
            return;
        }
        let Some(mut dialog) = self.ui.theme_packs.dialog.take() else {
            return;
        };
        self.flush_pending_edits();
        match request_params(self, &dialog) {
            Ok((params, files)) => {
                if self.run("theme.apply_pack", params).is_some() {
                    add_used_files(self, files);
                    let name = pack_word(
                        is_builtin_description(&dialog.loaded.pack.description),
                        &dialog.loaded.pack.description.name,
                    );
                    self.set_status(translate_with(
                        "Theme pack applied: {name}",
                        &[("name", &name)],
                    ));
                    return;
                }
            }
            Err(reason) => dialog.report = Some((report_key(self, &dialog), Err(reason))),
        }
        self.ui.theme_packs.dialog = Some(dialog);
    }
}

fn pack_media_store(pack: &ThemePack) -> MediaStore {
    let mut store = MediaStore::default();
    for (name, bytes) in &pack.media {
        store.push(name.clone(), Arc::from(bytes.as_slice()));
    }
    store
}

fn same_colors(a: &PackColors, b: &PackColors) -> bool {
    let normal = |c: &PackColors| {
        serde_json::to_string(c)
            .unwrap_or_default()
            .to_ascii_uppercase()
    };
    normal(a) == normal(b)
}

/// The variant whose colours the course already has, so applying again changes nothing.
fn current_variant(theme: &Theme, description: &PackDescription) -> Option<String> {
    let now = pack_colors(theme)?;
    description
        .variants
        .iter()
        .find(|v| same_colors(&v.colors, &now))
        .map(|v| v.name.clone())
}

fn report_key(editor: &Editor, dialog: &PackDialog) -> ReportKey {
    ReportKey {
        revision: editor.session.revision,
        variant: dialog.variant.clone(),
        designs: !dialog.colors_only,
        templates: dialog.templates && !dialog.colors_only,
    }
}

type Files = Vec<(String, Vec<u8>)>;

/// What `theme.apply_pack` is given, and the pack files the course would gain.
fn request_params(editor: &mut Editor, dialog: &PackDialog) -> Result<(Json, Files), String> {
    let pack = &dialog.loaded.pack;
    let mut course = pack.course.clone();
    let added = coursecraft_engine::prepare_pack_media(
        editor.media.iter().map(|(n, b)| (n.as_str(), &b[..])),
        &mut course,
        pack.media.clone(),
    )
    .map_err(|e| e.to_string())?;
    let sources: BTreeSet<String> = editor
        .session
        .course
        .slides()
        .chain(editor.session.course.banks.iter().flat_map(|b| &b.slides))
        .flat_map(|slide| &slide.objects)
        .filter_map(|object| match &object.kind {
            ObjectKind::Image { src, .. } => Some(src.clone()),
            _ => None,
        })
        .collect();
    let mut sizes = serde_json::Map::new();
    for src in sources {
        if let Some((w, h)) = editor.natural_image_size(&src)
            && w.is_finite()
            && h.is_finite()
            && w > 0.0
            && h > 0.0
        {
            sizes.insert(src, json!([w, h]));
        }
    }
    let key = report_key(editor, dialog);
    let mut params = json!({
        "description": pack.description,
        "course": course,
        "designs": key.designs,
        "templates": key.templates,
        "sizes": sizes,
    });
    if let (Some(variant), Some(map)) = (&dialog.variant, params.as_object_mut()) {
        map.insert("variant".to_owned(), json!(variant));
    }
    Ok((params, added))
}

/// Keep the pack's files the course now uses.
fn add_used_files(editor: &mut Editor, files: Files) {
    let used = theme_pack_media_keys(&editor.session.course);
    for (name, bytes) in files {
        if used.contains(&name) && !editor.media.iter().any(|(n, _)| *n == name) {
            editor.add_raw_media(name, Arc::from(bytes));
        }
    }
}

/// The read-only preview report, worked out once per choice and course revision.
fn report(editor: &mut Editor, dialog: &mut PackDialog) -> Result<Json, String> {
    let key = report_key(editor, dialog);
    if let Some((held, report)) = &dialog.report
        && *held == key
    {
        return report.clone();
    }
    let result = request_params(editor, dialog).and_then(|(params, _)| {
        editor
            .session
            .execute("theme.pack_preview", &params)
            .map_err(|e| e.to_string())
    });
    dialog.report = Some((key, result.clone()));
    result
}

/// Why a pack cannot be applied in the view the editor is in.
fn blocked(editor: &Editor) -> Option<&'static str> {
    if editor.ui.feedback_layouts_view {
        Some("Not available in Feedback Layouts")
    } else if editor.ui.master_view {
        Some(crate::ribbon::MASTER)
    } else if editor.ui.editing_state.is_some() {
        Some(crate::ribbon::STATE)
    } else {
        None
    }
}

// ---------------------------------------------------------------- pictures

/// The pack's course in the variant's colours.
fn colored(pack: &ThemePack, variant: Option<&str>) -> Course {
    let Some(colors) = variant.and_then(|name| {
        pack.description
            .variants
            .iter()
            .find(|v| v.name == name)
            .map(|v| &v.colors)
    }) else {
        return pack.course.clone();
    };
    let mut theme = pack.course.theme.clone();
    let value = serde_json::to_value(colors).unwrap_or_default();
    for slot in coursecraft_course::ALL_THEME_COLOR_SLOTS {
        let color = value
            .get(slot.key())
            .and_then(Json::as_str)
            .map(|c| Color(c.to_owned()));
        theme.set_slot(slot, color);
    }
    coursecraft_engine::apply_theme(&pack.course, &theme)
        .map_or_else(|_| pack.course.clone(), |(course, _)| course)
}

fn designs_of(course: &Course) -> Vec<(String, String)> {
    course
        .masters
        .iter()
        .filter(|m| course.layout_parent(m).is_some())
        .map(|m| (m.id.clone(), m.title.clone()))
        .collect()
}

/// Draw the design `layout` of the pack in `area`.
fn paint_picture(
    ui: &Ui,
    area: Rect,
    pack: &ThemePack,
    variant: Option<&str>,
    layout: &str,
    pictures: &mut Pictures,
    budget: &mut (u64, usize),
) {
    let p = palette(ui.ctx());
    if pictures.course.is_none() || pictures.variant.as_deref() != variant {
        pictures.variant = variant.map(str::to_owned);
        pictures.course = Some(Arc::new(colored(pack, variant)));
        pictures.thumbs.clear();
    }
    let Some(course) = pictures.course.clone() else {
        return;
    };
    let frame = crate::design_gallery::slide_box(area, course.slide_size);
    // Slide content: its words are not the window's.
    crate::content_region::mark_content_region(ui.ctx(), ui.layer_id(), frame);
    let painter = ui.painter_at(frame.expand(1.0));
    #[cfg(test)]
    crate::scroll_audit::record_picture(ui.ctx(), ui.layer_id(), painter.clip_rect());
    if !pictures.thumbs.contains_key(layout) {
        let pass = ui.ctx().cumulative_pass_nr();
        if budget.0 != pass {
            *budget = (pass, 0);
        }
        if budget.1 >= COMPOSE_PER_FRAME {
            ui.ctx().request_repaint();
            painter.rect_filled(frame, CornerRadius::same(2), p.hover);
            return;
        }
        budget.1 = budget.1.saturating_add(1);
        if let Some((slide, places)) = crate::design_gallery::sample(&course, layout) {
            let thumb = Thumb {
                bg: coursecraft_render::parse_color(course.slide_background(&slide))
                    .unwrap_or(Color32::WHITE),
                items: coursecraft_render::compose_authoring(&course, &slide, None).into(),
                pictures: places.into(),
            };
            pictures.thumbs.insert(layout.to_owned(), thumb);
        }
    }
    let Some(thumb) = pictures.thumbs.get(layout) else {
        painter.rect_filled(frame, CornerRadius::same(2), p.hover);
        return;
    };
    painter.rect_filled(frame, CornerRadius::ZERO, thumb.bg);
    if let Some(t) = SlideTransform::fit(frame, course.slide_size) {
        let source = MemoryMediaSource::from_store(&pictures.media);
        paint(
            &painter,
            &t,
            &thumb.items,
            Highlight::default(),
            Some((&mut pictures.cache, &source)),
            Some(&course.theme),
            None,
        );
        for place in thumb.pictures.iter() {
            let r = t.to_screen_rect(Rect::from_min_size(
                pos2(place.x, place.y),
                vec2(place.w, place.h),
            ));
            crate::design_gallery::picture_mark(&painter, r, p.text_secondary);
        }
    }
    painter.rect_stroke(
        frame,
        CornerRadius::ZERO,
        Stroke::new(1.0, p.border),
        StrokeKind::Outside,
    );
}

/// Outline fields, ticks and radios, which have the dialog's own fill in the light look.
fn outline_fields(ui: &mut Ui) {
    let p = palette(ui.ctx());
    ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, p.border_strong);
}

/// Background, text and accents of a colour set, as small blocks.
fn swatches(ui: &mut Ui, colors: &PackColors) {
    let p = palette(ui.ctx());
    let shown = [
        Some(&colors.background),
        Some(&colors.text),
        Some(&colors.accent),
        colors.accent_2.as_ref(),
        colors.accent_3.as_ref(),
    ];
    let width = shown.iter().flatten().count() as f32 * 16.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
    let mut x = rect.min.x;
    for color in shown.into_iter().flatten() {
        let block = Rect::from_min_size(pos2(x, rect.min.y), vec2(14.0, 16.0));
        let fill = coursecraft_render::parse_color(color).unwrap_or(Color32::TRANSPARENT);
        ui.painter().rect_filled(block, CornerRadius::same(3), fill);
        ui.painter().rect_stroke(
            block,
            CornerRadius::same(3),
            Stroke::new(1.0, p.border_strong),
            StrokeKind::Inside,
        );
        x += 16.0;
    }
}

// ---------------------------------------------------------------- words

fn secondary(ui: &mut Ui, p: &Palette, text: impl Into<String>) {
    ui.add(egui::Label::new(RichText::new(text).color(p.text_secondary)).wrap());
}

fn line(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(text.into()).wrap());
}

fn heading(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add_space(coursecraft_render::SPACE_SM);
    ui.label(RichText::new(text).small().strong().color(p.text_secondary));
}

fn bullet_list(ui: &mut Ui, p: &Palette, items: &[String]) {
    for item in items.iter().take(LIST_LIMIT) {
        secondary(ui, p, format!("• {item}"));
    }
    let more = items.len().saturating_sub(LIST_LIMIT);
    if more > 0 {
        secondary(ui, p, trn_count(more, "and {n} more", "and {n} more"));
    }
}

fn strings(report: &Json, key: &str) -> Vec<String> {
    report[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Json::as_str)
        .map(str::to_owned)
        .collect()
}

/// The engine's reason for leaving a slide's layout alone.
fn reason_words(reason: &str) -> String {
    match reason {
        "it uses a slide master of its own" => tl!("it uses a slide master of its own").to_owned(),
        "the pack has no design with the same name or places" => {
            tl!("the pack has no design with the same name or places").to_owned()
        }
        other => translate_with(other, &[]),
    }
}

/// The preview report in plain words.
fn show_report(ui: &mut Ui, course: &Course, report: &Json) {
    let p = palette(ui.ctx());
    if report["changed"] == false {
        line(
            ui,
            tl!("Nothing would change: the course already has this look."),
        );
        return;
    }
    let title_of = |id: &str| {
        course
            .play_slide(id)
            .or_else(|| course.template(id))
            .map(|s| s.title.trim().to_owned())
            .filter(|t| !t.is_empty())
            .map_or_else(|| id.to_owned(), |t| ltr(&t))
    };
    let design_of = |id: &str| {
        course
            .master(id)
            .map(|m| m.title.trim().to_owned())
            .filter(|t| !t.is_empty())
            .map_or_else(|| id.to_owned(), |t| ltr(&t))
    };
    let count = |key: &str| report[key].as_array().map_or(0, Vec::len);
    let mut any = false;
    let colors = report["colors_changed"].as_u64().unwrap_or(0);
    if colors > 0 {
        any = true;
        line(ui, tl!("Colours and fonts change across the course."));
    }
    let moved = count("slides_moved");
    if moved > 0 {
        any = true;
        line(
            ui,
            trn_count(
                moved,
                "1 slide moves to a design of the pack.",
                "{n} slides move to a design of the pack.",
            ),
        );
    }
    let kept: Vec<String> = report["slides_kept"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|k| {
            let slide = k["slide"].as_str().unwrap_or_default();
            let reason = k["reason"].as_str().unwrap_or_default();
            format!("{}: {}", title_of(slide), reason_words(reason))
        })
        .collect();
    if !kept.is_empty() {
        any = true;
        line(
            ui,
            trn_count(
                kept.len(),
                "1 slide keeps its layout:",
                "{n} slides keep their layout:",
            ),
        );
        bullet_list(ui, &p, &kept);
    }
    for (key, one, other) in [
        (
            "designs_added",
            "1 design is added.",
            "{n} designs are added.",
        ),
        (
            "designs_updated",
            "1 design is updated.",
            "{n} designs are updated.",
        ),
        (
            "designs_removed",
            "1 design nothing uses is removed.",
            "{n} designs nothing uses are removed.",
        ),
        (
            "templates_added",
            "1 slide template is added.",
            "{n} slide templates are added.",
        ),
        (
            "templates_updated",
            "1 slide template is updated.",
            "{n} slide templates are updated.",
        ),
    ] {
        let n = count(key);
        if n > 0 {
            any = true;
            line(ui, trn_count(n, one, other));
        }
    }
    let edited: Vec<String> = strings(report, "designs_kept_edited")
        .iter()
        .map(|id| design_of(id))
        .chain(
            strings(report, "templates_kept_edited")
                .iter()
                .map(|id| title_of(id)),
        )
        .collect();
    if !edited.is_empty() {
        any = true;
        line(ui, tl!("Kept as they are, because you edited them:"));
        bullet_list(ui, &p, &edited);
    }
    let fonts: Vec<String> = {
        let mut seen = BTreeSet::new();
        strings(report, "fonts_added")
            .into_iter()
            .filter(|f| seen.insert(f.clone()))
            .map(|f| ltr(&f))
            .collect()
    };
    if !fonts.is_empty() {
        any = true;
        line(
            ui,
            translate_with("Fonts added: {fonts}", &[("fonts", &fonts.join(", "))]),
        );
    }
    let missing: Vec<String> = strings(report, "fonts_missing")
        .iter()
        .map(|f| ltr(f))
        .collect();
    if !missing.is_empty() {
        any = true;
        ui.add(
            egui::Label::new(
                RichText::new(translate_with(
                    "Missing fonts, not replaced by others: {fonts}",
                    &[("fonts", &missing.join(", "))],
                ))
                .color(p.warning),
            )
            .wrap(),
        );
    }
    let contrast = report["contrast_fixes"].as_u64().unwrap_or(0);
    if contrast > 0 {
        any = true;
        line(
            ui,
            trn_count(
                usize::try_from(contrast).unwrap_or(usize::MAX),
                "1 text changes colour so it stays readable.",
                "{n} texts change colour so they stay readable.",
            ),
        );
    }
    if !any {
        line(ui, tl!("Small changes to the course's theme."));
    }
}

fn left_out_text(item: &LeftOut) -> String {
    let named =
        |template: &'static str, name: &str| translate_with(template, &[("name", &ltr(name))]);
    match item {
        LeftOut::MasterTriggers(n) => named("Triggers on “{name}”", n),
        LeftOut::TemplateTriggers(n) => named(
            "Triggers of the template “{name}” that reach outside its slide",
            n,
        ),
        LeftOut::WebObjects(n) => named("Web objects on “{name}”", n),
        LeftOut::Links(n) => named("Links on “{name}”", n),
        LeftOut::MasterInputs(n) => named("Input controls bound to variables on “{name}”", n),
        LeftOut::NextRules(n) => named("Navigation rules tied to variables on “{name}”", n),
        LeftOut::MissingMedia(n) => named("Pictures or media on “{name}” whose file is missing", n),
        LeftOut::UnsafeMedia(n) => named("SVG files on “{name}” with scripts or outside links", n),
        LeftOut::MissingFont(n) => named("Font “{name}”, whose file is missing", n),
        LeftOut::Template(n) => named(
            "The template “{name}”, which cannot work outside this course",
            n,
        ),
        LeftOut::Renamed(n) => named("A design name used twice is saved as “{name}”", n),
        LeftOut::UnusedFiles(n) => trn_count(
            *n,
            "1 media file the look does not use",
            "{n} media files the look does not use",
        ),
    }
}

// ---------------------------------------------------------------- the pack dialog

/// Longest description kept above the pictures.
const SHORT_DESCRIPTION: usize = 140;

fn pack_info(ui: &mut Ui, description: &PackDescription) {
    let p = palette(ui.ctx());
    let builtin = is_builtin_description(description);
    ui.label(RichText::new(pack_word(builtin, &description.name)).heading());
    let mut facts = Vec::new();
    if !description.author.is_empty() {
        facts.push(translate_with(
            "By {author}",
            &[("author", &ltr(&description.author))],
        ));
    }
    if !description.licence.is_empty() {
        facts.push(translate_with(
            "Licence: {licence}",
            &[("licence", &ltr(&description.licence))],
        ));
    }
    if !facts.is_empty() {
        secondary(ui, &p, facts.join("  ·  "));
    }
    if description.description.chars().count() <= SHORT_DESCRIPTION
        && !description.description.is_empty()
    {
        line(ui, shown_about(description));
    }
}

fn shown_about(description: &PackDescription) -> String {
    if is_builtin_description(description) {
        tl!(description.description.as_str()).to_owned()
    } else {
        description.description.clone()
    }
}

/// A long description and the credits, under what can be chosen.
fn pack_credits(ui: &mut Ui, description: &PackDescription) {
    let p = palette(ui.ctx());
    if description.description.chars().count() > SHORT_DESCRIPTION {
        heading(ui, &p, tl!("About this pack"));
        secondary(ui, &p, shown_about(description));
    }
    if !description.credits.is_empty() {
        heading(ui, &p, tl!("Credits"));
        for credit in &description.credits {
            secondary(ui, &p, ltr(credit));
        }
    }
}

fn design_grid(ui: &mut Ui, dialog: &mut PackDialog) {
    let p = palette(ui.ctx());
    let pack = Arc::clone(&dialog.loaded.pack);
    let designs = designs_of(&pack.course);
    if designs.is_empty() {
        secondary(ui, &p, tl!("This pack has no slide designs."));
        return;
    }
    let size = pack.course.slide_size;
    let gap = 8.0;
    let available = ui.available_width().max(120.0);
    let columns = ((available + gap) / (130.0 + gap)).floor().clamp(1.0, 4.0);
    let width = ((available - gap * (columns - 1.0)) / columns).floor();
    let ratio = size.h.max(1) as f32 / size.w.max(1) as f32;
    let height = (width * ratio).min(width * 1.4).floor();
    let builtin = is_builtin_description(&pack.description);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for (id, title) in &designs {
            let shown = pack_word(builtin, title);
            let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &shown));
            if ui.is_rect_visible(rect) {
                paint_picture(
                    ui,
                    rect,
                    &pack,
                    dialog.variant.as_deref(),
                    id,
                    &mut dialog.pictures,
                    &mut dialog.budget,
                );
            }
            resp.on_hover_text(shown);
        }
    });
}

fn choices(ui: &mut Ui, dialog: &mut PackDialog) {
    outline_fields(ui);
    let p = palette(ui.ctx());
    let pack = Arc::clone(&dialog.loaded.pack);
    let variants = &pack.description.variants;
    let builtin = is_builtin_description(&pack.description);
    if !variants.is_empty() {
        heading(ui, &p, tl!("Colour variants"));
        let own = pack_colors(&pack.course.theme);
        let rows = std::iter::once((None, tl!("The pack's own colours").to_owned(), own)).chain(
            variants.iter().map(|v| {
                let shown = pack_word(builtin, &v.name);
                (Some(v.name.clone()), shown, Some(v.colors.clone()))
            }),
        );
        for (value, name, colors) in rows {
            ui.horizontal(|ui| {
                if let Some(colors) = colors {
                    swatches(ui, &colors);
                }
                // A long name wraps instead of widening the dialog.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                coursecraft_render::outline_toggles(ui.visuals_mut());
                if ui.radio(dialog.variant == value, name).clicked() {
                    dialog.variant = value;
                }
            });
        }
    }
    ui.add_space(coursecraft_render::SPACE_SM);
    ui.checkbox(&mut dialog.colors_only, tl!("Colours and fonts only"));
    if !pack.course.templates.is_empty() {
        let label = trn_count(
            pack.course.templates.len(),
            "Add its slide template",
            "Add its {n} slide templates",
        );
        let mut on = dialog.templates && !dialog.colors_only;
        if ui
            .add_enabled(!dialog.colors_only, egui::Checkbox::new(&mut on, label))
            .on_disabled_hover_text(tl!("Colours and fonts only brings no templates"))
            .changed()
        {
            dialog.templates = on;
        }
    }
}

fn show_pack_dialog(editor: &mut Editor, ctx: &egui::Context, requests: &mut Vec<EditorRequest>) {
    let top = editor.escape_window();
    let Some(mut dialog) = editor.ui.theme_packs.dialog.take() else {
        return;
    };
    let report = report(editor, &mut dialog);
    let new_course = editor.is_welcome() && !editor.has_loaded_course();
    let library = editor.ui.theme_packs.library_available;
    let installed = dialog.installed.clone();
    let why_not = blocked(editor).map(|r| tl!(r));
    let nothing = matches!(&report, Ok(r) if r["changed"] == false);
    let can_apply = why_not.is_none() && report.is_ok() && !(nothing && !new_course);
    let mut open = true;
    let mut apply = false;
    let mut cancel = false;
    let mut add = None;
    Dialog::new(tl!("Theme pack"))
        .id(Id::unique("theme_pack_dialog"))
        .width(780.0)
        .close_on_escape(top == Some(EscapeWindow::Pack))
        .open(&mut open)
        .show_with_footer(ctx, |d| {
            d.body(|ui| {
                let p = palette(ui.ctx());
                pack_info(ui, &dialog.loaded.pack.description);
                ui.add_space(coursecraft_render::SPACE_SM);
                let width = ui.available_width();
                let side = (width * 0.42).clamp(220.0, 320.0);
                let gap = coursecraft_render::SPACE_LG;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.vertical(|ui| {
                        ui.set_width((width - side - gap).max(120.0));
                        design_grid(ui, &mut dialog);
                        pack_credits(ui, &dialog.loaded.pack.description);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(side);
                        choices(ui, &mut dialog);
                        heading(ui, &p, tl!("What will happen"));
                        match &report {
                            Ok(report) => show_report(ui, &editor.session.course, report),
                            Err(reason) => {
                                ui.add(
                                    egui::Label::new(RichText::new(reason).color(p.danger)).wrap(),
                                );
                            }
                        }
                        if let Some(reason) = why_not {
                            ui.add(egui::Label::new(RichText::new(reason).color(p.warning)).wrap());
                        }
                        if !dialog.loaded.warnings.is_empty() {
                            heading(ui, &p, tl!("Warnings about this pack"));
                            bullet_list(ui, &p, &dialog.loaded.warnings);
                        }
                    });
                });
            });
            d.footer(|ui| {
                ui.horizontal(|ui| {
                    if library && dialog.from_file {
                        match &installed {
                            Some((_, true)) => {
                                ui.add_enabled(false, egui::Button::new(tl!("In my theme packs")))
                                    .on_disabled_hover_text(tl!(
                                        "This pack is already in your theme packs"
                                    ));
                            }
                            Some((key, false)) => {
                                if ui.button(tl!("Replace my copy")).clicked() {
                                    add = Some(Some(key.clone()));
                                }
                            }
                            None => {
                                if ui.button(tl!("Add to my theme packs")).clicked() {
                                    add = Some(None);
                                }
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if new_course {
                            tl!("New course with this pack")
                        } else {
                            tl!("Apply")
                        };
                        if crate::primary_button_enabled(
                            ui,
                            label,
                            can_apply,
                            why_not.unwrap_or(""),
                        )
                        .clicked()
                        {
                            apply = true;
                        }
                        if ui.button(tl!("Cancel")).clicked() {
                            cancel = true;
                        }
                    });
                });
            });
        });
    if let Some(replace) = add {
        match write_theme_pack(&dialog.loaded.pack) {
            Ok(bytes) => requests.push(EditorRequest::SaveThemePack {
                file_name: pack_file_name(&dialog.loaded.pack.description.name),
                bytes,
                target: PackTarget::AddToLibrary { replace },
            }),
            Err(e) => editor.ui.theme_packs.error = Some(pack_error_words(&e)),
        }
    }
    if cancel || !open {
        return;
    }
    editor.ui.theme_packs.dialog = Some(dialog);
    if apply {
        if new_course {
            requests.push(EditorRequest::NewCourseWithThemePack);
        } else {
            editor.apply_open_theme_pack();
        }
    }
}

fn show_error(editor: &mut Editor, ctx: &egui::Context) {
    let top = editor.escape_window();
    let Some(reason) = editor.ui.theme_packs.error.clone() else {
        return;
    };
    let mut open = true;
    let mut close = false;
    Dialog::new(tl!("Theme pack problem"))
        .id(Id::unique("theme_pack_error"))
        .width(420.0)
        .close_on_escape(top == Some(EscapeWindow::PackError))
        .open(&mut open)
        .show_with_footer(ctx, |d| {
            d.body(|ui| {
                let p = palette(ui.ctx());
                line(
                    ui,
                    tl!("CourseCraft could not use this theme pack. Nothing was changed."),
                );
                secondary(ui, &p, reason.clone());
            });
            d.footer(|ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = crate::primary_button(ui, tl!("Close")).clicked();
                    });
                });
            });
        });
    if close || !open {
        editor.ui.theme_packs.error = None;
    }
}

// ---------------------------------------------------------------- save theme as pack

/// Open "Save theme as pack" with everything included.
pub(crate) fn open_save(editor: &mut Editor) {
    editor.flush_pending_edits();
    let course = &editor.session.course;
    editor.ui.theme_packs.save = Some(SaveDialog {
        name: course.title.chars().take(80).collect(),
        author: editor.ui.prefs.author_name.chars().take(120).collect(),
        masters: course.masters.iter().map(|m| m.id.clone()).collect(),
        templates: course.templates.iter().map(|t| t.id.clone()).collect(),
        ..SaveDialog::default()
    });
}

/// The library file of a pack with this name.
fn same_name<'a>(library: &'a [ThemePackEntry], name: &str) -> Option<&'a ThemePackEntry> {
    let name = name.trim().to_lowercase();
    library
        .iter()
        .find(|e| e.damaged.is_none() && e.name.trim().to_lowercase() == name)
}

fn choice_of(save: &SaveDialog, id: String) -> PackChoice {
    PackChoice {
        description: PackDescription {
            format_version: coursecraft_course::PACK_FORMAT_VERSION,
            id,
            name: save.name.trim().to_owned(),
            author: save.author.trim().to_owned(),
            description: save.description.trim().to_owned(),
            licence: save.licence.trim().to_owned(),
            credits: save
                .credits
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect(),
            variants: save
                .variants
                .iter()
                .map(|v| PackVariant {
                    name: v.name.trim().to_owned(),
                    colors: v.colors.clone(),
                })
                .collect(),
            made_with: env!("CARGO_PKG_VERSION").to_owned(),
        },
        masters: save.masters.clone(),
        templates: save.templates.clone(),
    }
}

fn build(editor: &Editor, save: &SaveDialog, id: String) -> Result<BuiltPack, String> {
    build_theme_pack(
        &editor.session.course,
        editor.media.iter().map(|(n, b)| (n.as_str(), &b[..])),
        &choice_of(save, id),
    )
    .map_err(|e| e.to_string())
}

fn errors_of(pack: &ThemePack) -> Vec<String> {
    let mut out = Vec::new();
    for issue in check_theme_pack(pack)
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
    {
        let text = if issue.path == "/masters" && issue.message.contains("at most") {
            translate_with(
                "A pack holds at most {n} slide masters and designs.",
                &[("n", &coursecraft_course::MAX_PACK_MASTERS.to_string())],
            )
        } else if issue.path == "/masters" && issue.message.contains("needs a slide master") {
            tl!("Choose at least one slide master or design.").to_owned()
        } else if issue.path == "/templates" && issue.message.contains("at most") {
            translate_with(
                "A pack holds at most {n} slide templates.",
                &[("n", &coursecraft_course::MAX_PACK_TEMPLATES.to_string())],
            )
        } else if issue.path.starts_with("/masters/") && issue.path.ends_with("/master") {
            tl!("A slide design points to a missing slide master.").to_owned()
        } else {
            tl!("This look has a problem that stops it being saved as a pack.").to_owned()
        };
        if !out.contains(&text) {
            out.push(text);
        }
    }
    out
}

/// What would be left out, and whether the look can be a pack, for the current selection.
fn checked(editor: &Editor, save: &mut SaveDialog) -> Checked {
    let key = CheckKey {
        revision: editor.session.revision,
        masters: save.masters.clone(),
        templates: save.templates.clone(),
    };
    if let Some((held, found)) = &save.checked
        && *held == key
    {
        return found.clone();
    }
    // The description is checked at save time; a stand-in keeps it out of this list.
    let stand_in = SaveDialog {
        name: "pack".to_owned(),
        masters: save.masters.clone(),
        templates: save.templates.clone(),
        ..SaveDialog::default()
    };
    let found = match build(editor, &stand_in, "pack".to_owned()) {
        Ok(built) => Checked {
            errors: errors_of(&built.pack),
            left_out: built.left_out,
            standard_designs: built.standard_designs,
        },
        Err(e) => Checked {
            left_out: Vec::new(),
            standard_designs: false,
            errors: vec![e],
        },
    };
    save.checked = Some((key, found.clone()));
    found
}

/// Make the pack of the dialog. `Err` holds why it cannot be written.
fn save_bytes(
    editor: &Editor,
    ctx: &egui::Context,
    save: &SaveDialog,
    replaced: Option<&ThemePackEntry>,
) -> Result<(String, Vec<u8>), String> {
    let id = replaced.and_then(|e| e.look.as_ref()).map_or_else(
        || {
            let time = ctx.input(|i| i.time).to_bits().to_le_bytes();
            let pass = ctx.cumulative_pass_nr().to_le_bytes();
            stable_uid(&[
                editor.session.course.id.as_bytes(),
                save.name.as_bytes(),
                &editor.session.revision.to_le_bytes(),
                &editor.ui.current_time.to_bits().to_le_bytes(),
                &time,
                &pass,
                &editor.theme_pack_seed().to_le_bytes(),
            ])
        },
        |look| look.description.id.clone(),
    );
    let built = build(editor, save, id)?;
    let bytes = write_theme_pack(&built.pack).map_err(|e| pack_error_words(&e))?;
    Ok((pack_file_name(&built.pack.description.name), bytes))
}

fn include_list(ui: &mut Ui, course: &Course, save: &mut SaveDialog) {
    let p = palette(ui.ctx());
    let tick = |ui: &mut Ui, set: &mut BTreeSet<String>, id: &str, label: &str| {
        let mut on = set.contains(id);
        if ui.checkbox(&mut on, label).changed() {
            if on {
                set.insert(id.to_owned());
            } else {
                set.remove(id);
            }
        }
    };
    let label = |title: &str, id: &str| {
        if title.trim().is_empty() {
            id.to_owned()
        } else {
            ltr(title)
        }
    };
    if !course.masters.is_empty() {
        heading(ui, &p, tl!("Slide masters and designs"));
        for master in &course.masters {
            let indent = course.layout_parent(master).is_some();
            ui.horizontal(|ui| {
                if indent {
                    ui.add_space(coursecraft_render::SPACE_LG);
                }
                tick(
                    ui,
                    &mut save.masters,
                    &master.id,
                    &label(&master.title, &master.id),
                );
            });
        }
    }
    if !course.templates.is_empty() {
        heading(ui, &p, tl!("Slide templates"));
        for template in &course.templates {
            tick(
                ui,
                &mut save.templates,
                &template.id,
                &label(&template.title, &template.id),
            );
        }
    }
}

fn variant_list(ui: &mut Ui, theme: &Theme, save: &mut SaveDialog) {
    let p = palette(ui.ctx());
    heading(ui, &p, tl!("Colour variants"));
    secondary(
        ui,
        &p,
        tl!(
            "The course's colours are the pack's own. A variant keeps the colours the course has when you add it."
        ),
    );
    let count = save.variants.len();
    let mut remove = None;
    let mut swap = None;
    for (i, variant) in save.variants.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            swatches(ui, &variant.colors);
            let field = ui.add(
                egui::TextEdit::singleline(&mut variant.name)
                    .char_limit(80)
                    // Room for the three buttons after the name.
                    .desired_width((ui.available_width() - 3.0 * 40.0).max(80.0)),
            );
            field.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::TextInput, true, tl!("Variant name"))
            });
            if crate::widgets::icon_button_enabled(
                ui,
                coursecraft_render::Icon::ArrowUp,
                i > 0,
                tl!("Move up"),
            )
            .clicked()
            {
                swap = Some((i, i.saturating_sub(1)));
            }
            if crate::widgets::icon_button_enabled(
                ui,
                coursecraft_render::Icon::ArrowDown,
                i.saturating_add(1) < count,
                tl!("Move down"),
            )
            .clicked()
            {
                swap = Some((i, i.saturating_add(1)));
            }
            if crate::widgets::icon_button_enabled(
                ui,
                coursecraft_render::Icon::Trash,
                true,
                tl!("Remove"),
            )
            .clicked()
            {
                remove = Some(i);
            }
        });
    }
    if let Some((a, b)) = swap
        && a < save.variants.len()
        && b < save.variants.len()
    {
        save.variants.swap(a, b);
    }
    if let Some(i) = remove
        && i < save.variants.len()
    {
        save.variants.remove(i);
    }
    let full = save.variants.len() >= MAX_PACK_VARIANTS;
    if ui
        .add_enabled(
            !full,
            egui::Button::new(tl!("Add current colours as a variant")),
        )
        .on_disabled_hover_text(tl!("A pack holds at most six variants"))
        .clicked()
        && let Some(colors) = pack_colors(theme)
    {
        let name = (1u32..)
            .map(|n| translate_with("Variant {n}", &[("n", &n.to_string())]))
            .find(|name| save.variants.iter().all(|v| v.name != *name))
            .unwrap_or_default();
        save.variants.push(VariantDraft { name, colors });
    }
}

/// Why the pack cannot be saved yet.
fn save_blocker(save: &SaveDialog, checked: &Checked) -> Option<&'static str> {
    let mut names = BTreeSet::new();
    let credit_lines: Vec<&str> = save
        .credits
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if save.name.trim().is_empty() {
        Some("Give the pack a name")
    } else if save
        .variants
        .iter()
        .any(|v| v.name.trim().is_empty() || !names.insert(v.name.trim().to_lowercase()))
    {
        Some("Each variant needs its own name")
    } else if credit_lines.len() > MAX_SAVE_CREDITS {
        Some("Use at most 50 credit lines")
    } else if credit_lines
        .iter()
        .any(|line| line.chars().count() > MAX_SAVE_CREDIT_CHARS)
    {
        Some("Keep each credit line under 200 characters")
    } else if !checked.errors.is_empty() {
        Some("Fix the problems listed above first")
    } else {
        None
    }
}

fn show_save_dialog(editor: &mut Editor, ctx: &egui::Context, requests: &mut Vec<EditorRequest>) {
    let top = editor.escape_window();
    let Some(mut save) = editor.ui.theme_packs.save.take() else {
        return;
    };
    let found = checked(editor, &mut save);
    let library = editor.ui.theme_packs.library_available;
    let existing = same_name(&editor.ui.theme_packs.library, &save.name).cloned();
    let blocker = save_blocker(&save, &found);
    let mut open = true;
    let mut cancel = false;
    let mut target = None;
    Dialog::new(tl!("Save theme as pack"))
        .id(Id::unique("theme_pack_save"))
        .width(720.0)
        .close_on_escape(top == Some(EscapeWindow::PackSave))
        .open(&mut open)
        .show_with_footer(ctx, |d| {
            d.body(|ui| {
                let p = palette(ui.ctx());
                let width = ui.available_width();
                let gap = coursecraft_render::SPACE_LG;
                let column = ((width - gap - 8.0) / 2.0).floor().max(160.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.x = coursecraft_render::SPACE_SM;
                        ui.set_width(column);
                        outline_fields(ui);
                        for (label, text, limit, rows) in [
                            (tl!("Name"), &mut save.name, 80, 1),
                            (tl!("Author"), &mut save.author, 120, 1),
                            (tl!("Description"), &mut save.description, 1000, 3),
                            (tl!("Licence"), &mut save.licence, 200, 1),
                            (tl!("Credits, one on each line"), &mut save.credits, 4000, 2),
                        ] {
                            let id = ui.label(label).id;
                            let edit = if rows > 1 {
                                egui::TextEdit::multiline(text).desired_rows(rows)
                            } else {
                                egui::TextEdit::singleline(text)
                            };
                            ui.add(edit.char_limit(limit).desired_width(f32::INFINITY))
                                .labelled_by(id);
                        }
                        variant_list(ui, &editor.session.course.theme, &mut save);
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.x = coursecraft_render::SPACE_SM;
                        ui.set_width(column);
                        outline_fields(ui);
                        if library && let Some(entry) = &existing {
                            heading(
                                ui,
                                &p,
                                &translate_with(
                                    "You already have a pack named “{name}”",
                                    &[("name", &ltr(&entry.name))],
                                ),
                            );
                            ui.scope(|ui| {
                                coursecraft_render::outline_toggles(ui.visuals_mut());
                                ui.radio_value(&mut save.replace, false, tl!("Keep both"));
                                ui.radio_value(&mut save.replace, true, tl!("Replace it"));
                            });
                        }
                        if !found.left_out.is_empty() {
                            heading(ui, &p, tl!("Left out of the pack"));
                            for item in &found.left_out {
                                secondary(ui, &p, format!("• {}", left_out_text(item)));
                            }
                            secondary(ui, &p, tl!("The course itself is not changed."));
                        }
                        for error in &found.errors {
                            ui.add(egui::Label::new(RichText::new(error).color(p.danger)).wrap());
                        }
                        if let Some(error) = &save.error {
                            ui.add(egui::Label::new(RichText::new(error).color(p.danger)).wrap());
                        }
                        if found.standard_designs {
                            secondary(
                                ui,
                                &p,
                                tl!("The course has no slide master of its own, so the pack gets the standard slide designs in the course's colours."),
                            );
                        }
                        include_list(ui, &editor.session.course, &mut save);
                    });
                });
            });
            d.footer(|ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let primary = if library {
                            tl!("Save to my theme packs")
                        } else {
                            tl!("Download file")
                        };
                        let response =
                            crate::primary_button_enabled(
                            ui,
                            primary,
                            blocker.is_none(),
                            blocker.map_or("", |reason| tl!(reason)),
                        );
                        if response.clicked() {
                            target = Some(if library {
                                PackTarget::Library {
                                    replace: existing
                                        .as_ref()
                                        .filter(|_| save.replace)
                                        .map(|e| e.key.clone()),
                                }
                            } else {
                                PackTarget::File
                            });
                        }
                        if library
                            && ui
                                .add_enabled(
                                    blocker.is_none(),
                                    egui::Button::new(tl!("Export file…")),
                                )
                                .on_disabled_hover_text(blocker.map_or("", |reason| tl!(reason)))
                                .clicked()
                        {
                            target = Some(PackTarget::File);
                        }
                        cancel = ui.button(tl!("Cancel")).clicked();
                        if let Some(reason) = blocker {
                            let p = palette(ui.ctx());
                            ui.label(RichText::new(tl!(reason)).color(p.text_secondary));
                        }
                    });
                });
            });
        });
    if cancel || !open {
        return;
    }
    if let Some(target) = target {
        let replaced = match &target {
            PackTarget::Library { replace: Some(_) } => existing.as_ref(),
            _ => None,
        };
        match save_bytes(editor, ctx, &save, replaced) {
            Ok((file_name, bytes)) => {
                save.error = None;
                save.saving = true;
                requests.push(EditorRequest::SaveThemePack {
                    file_name,
                    bytes,
                    target,
                });
            }
            Err(e) => save.error = Some(e),
        }
    }
    editor.ui.theme_packs.save = Some(save);
}

// ---------------------------------------------------------------- manage theme packs

fn show_manager(editor: &mut Editor, ctx: &egui::Context, requests: &mut Vec<EditorRequest>) {
    if !editor.ui.theme_packs.manager_open {
        return;
    }
    let mut open = true;
    let mut close = false;
    let mut import = false;
    let on_top = editor.escape_window() == Some(EscapeWindow::PackManager);
    let state = &mut editor.ui.theme_packs;
    let library = state.library.clone();
    let builtin = state.builtin();
    let mut export = None;
    Dialog::new(tl!("Manage theme packs"))
        .id(Id::unique("theme_pack_manager"))
        .width(640.0)
        // Escape belongs to what is on top.
        .close_on_escape(on_top && state.rename.is_none())
        .open(&mut open)
        .show_with_footer(ctx, |d| {
            d.body(|ui| {
                let p = palette(ui.ctx());
                for entry in builtin.iter() {
                    manager_row(ui, state, entry, requests, &mut export, on_top);
                    ui.separator();
                }
                if library.is_empty() {
                    secondary(
                        ui,
                        &p,
                        tl!("You have no theme packs yet. Open a pack file, or save the course's theme as a pack."),
                    );
                }
                for (i, entry) in library.iter().enumerate() {
                    if i > 0 {
                        ui.separator();
                    }
                    manager_row(ui, state, entry, requests, &mut export, on_top);
                }
            });
            d.footer(|ui| {
                ui.horizontal(|ui| {
                    import = ui.button(tl!("Open theme pack…")).clicked();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = crate::primary_button(ui, tl!("Close")).clicked();
                    });
                });
            });
        });
    if import {
        requests.push(EditorRequest::PickThemePack);
    }
    if let Some((key, apply)) = export {
        if apply {
            run_action(editor, &Action::Apply(key), requests);
        } else {
            export_builtin(editor, &key, requests);
        }
    }
    if close || !open {
        let state = &mut editor.ui.theme_packs;
        state.manager_open = false;
        state.rename = None;
        state.rename_focus = false;
        state.return_rename_focus = None;
        state.confirm_delete = None;
        state.manager_pictures.clear();
    }
}

fn manager_row(
    ui: &mut Ui,
    state: &mut ThemePacksState,
    entry: &ThemePackEntry,
    requests: &mut Vec<EditorRequest>,
    // A built-in pack to apply (`true`) or export.
    asked: &mut Option<(String, bool)>,
    // Whether Escape belongs to the manager.
    on_top: bool,
) {
    let p = palette(ui.ctx());
    let fixed = is_builtin(&entry.key);
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(112.0, 63.0), Sense::hover());
        let first = entry.look.as_ref().and_then(|look| {
            designs_of(&look.course)
                .first()
                .map(|d| (look, d.0.clone()))
        });
        if let Some((look, layout)) = first {
            if ui.is_rect_visible(rect) {
                let pictures = state
                    .manager_pictures
                    .entry(entry.key.clone())
                    .or_insert_with(|| Pictures {
                        media: pack_media_store(look),
                        ..Pictures::default()
                    });
                paint_picture(
                    ui,
                    rect,
                    look,
                    None,
                    &layout,
                    pictures,
                    &mut state.manager_budget,
                );
            }
        } else {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(2), p.hover);
        }
        ui.vertical(|ui| {
            match &state.rename {
                Some((key, name)) if *key == entry.key => {
                    let mut name = name.clone();
                    let mut done = None;
                    ui.horizontal(|ui| {
                        outline_fields(ui);
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut name)
                                .char_limit(80)
                                .desired_width(220.0),
                        );
                        field.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::TextInput, true, tl!("Name"))
                        });
                        if state.rename_focus {
                            field.request_focus();
                            state.rename_focus = false;
                        }
                        let enter =
                            field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let named = !name.trim().is_empty();
                        if enter && !named {
                            field.request_focus();
                        }
                        let ok = ui
                            .add_enabled(named, egui::Button::new(tl!("OK")))
                            .on_disabled_hover_text(tl!("Give the pack a name"));
                        if (ok.clicked() || enter) && named {
                            done = Some(true);
                        }
                        if ui.button(tl!("Cancel")).clicked()
                            || (on_top && ui.input(|i| i.key_pressed(egui::Key::Escape)))
                        {
                            done = Some(false);
                        }
                    });
                    match done {
                        Some(true) => {
                            requests.push(EditorRequest::RenameThemePack {
                                key: entry.key.clone(),
                                name: name.trim().to_owned(),
                            });
                            state.rename = None;
                            state.rename_focus = false;
                            state.return_rename_focus = Some(entry.key.clone());
                        }
                        Some(false) => {
                            state.rename = None;
                            state.rename_focus = false;
                            state.return_rename_focus = Some(entry.key.clone());
                        }
                        None => state.rename = Some((entry.key.clone(), name)),
                    }
                }
                _ => {
                    ui.label(RichText::new(pack_word(fixed, &entry.name)).strong());
                }
            }
            match &entry.damaged {
                Some(reason) => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(translate_with(
                                "Damaged: {reason}",
                                &[("reason", reason)],
                            ))
                            .color(p.warning),
                        )
                        .wrap(),
                    );
                }
                None if fixed => secondary(ui, &p, tl!("Built in")),
                None if !entry.author.is_empty() => secondary(ui, &p, ltr(&entry.author)),
                None => {}
            }
            ui.horizontal_wrapped(|ui| {
                let shown_name = pack_word(fixed, &entry.name);
                let button_resp = |ui: &mut Ui, label: &str| {
                    let response = ui.button(label);
                    // Which pack the button acts on.
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            true,
                            format!("{label} {shown_name}"),
                        )
                    });
                    response
                };
                if fixed {
                    if button_resp(ui, tl!("Apply")).clicked() {
                        *asked = Some((entry.key.clone(), true));
                    }
                    if button_resp(ui, tl!("Export…")).clicked() {
                        *asked = Some((entry.key.clone(), false));
                    }
                    return;
                }
                if entry.damaged.is_none() {
                    if button_resp(ui, tl!("Apply")).clicked() {
                        requests.push(EditorRequest::LoadThemePack {
                            key: entry.key.clone(),
                        });
                    }
                    if button_resp(ui, tl!("Export…")).clicked() {
                        requests.push(EditorRequest::ExportThemePack {
                            key: entry.key.clone(),
                        });
                    }
                    let rename_resp = button_resp(ui, tl!("Rename"));
                    if state.return_rename_focus.as_deref() == Some(entry.key.as_str()) {
                        rename_resp.request_focus();
                        state.return_rename_focus = None;
                    }
                    if rename_resp.clicked() {
                        state.rename = Some((entry.key.clone(), entry.name.clone()));
                        state.rename_focus = true;
                    }
                }
                if button_resp(ui, tl!("Delete")).clicked() {
                    state.confirm_delete = Some(entry.key.clone());
                }
                if button_resp(ui, tl!("Show in folder")).clicked() {
                    requests.push(EditorRequest::ShowThemePack {
                        key: entry.key.clone(),
                    });
                }
            });
        });
    });
}

fn show_delete_confirm(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    let top = editor.escape_window();
    let Some(key) = editor.ui.theme_packs.confirm_delete.clone() else {
        return;
    };
    let Some(name) = editor
        .ui
        .theme_packs
        .library
        .iter()
        .find(|e| e.key == key)
        .map(|e| e.name.clone())
    else {
        editor.ui.theme_packs.confirm_delete = None;
        return;
    };
    let mut open = true;
    let mut done = None;
    Dialog::new(tl!("Delete theme pack"))
        .id(Id::unique("theme_pack_delete"))
        .width(380.0)
        .close_on_escape(top == Some(EscapeWindow::PackDelete))
        .open(&mut open)
        .show_with_footer(ctx, |d| {
            d.body(|ui| {
                line(
                    ui,
                    translate_with(
                        "Delete “{name}” from your theme packs? The file is removed. Courses that use this look keep it.",
                        &[("name", &ltr(&name))],
                    ),
                );
            });
            d.footer(|ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tl!("Delete")).clicked() {
                            done = Some(true);
                        }
                        if ui.button(tl!("Cancel")).clicked() {
                            done = Some(false);
                        }
                    });
                });
            });
        });
    if done == Some(true) {
        requests.push(EditorRequest::DeleteThemePack { key });
    }
    if done.is_some() || !open {
        editor.ui.theme_packs.confirm_delete = None;
    }
}

/// Every theme pack window.
pub(crate) fn show(editor: &mut Editor, ctx: &egui::Context, requests: &mut Vec<EditorRequest>) {
    show_manager(editor, ctx, requests);
    show_delete_confirm(editor, ctx, requests);
    show_save_dialog(editor, ctx, requests);
    show_pack_dialog(editor, ctx, requests);
    show_error(editor, ctx);
}

// ---------------------------------------------------------------- the Themes list

/// The size of a pack's tile: as wide as a theme's, with room for two lines of name.
const PACK_TILE: egui::Vec2 = vec2(58.0, 70.0);

/// The name a pack's heading font is registered under for the tiles.
fn tile_face_name(face: &Arc<[u8]>) -> String {
    format!("pack-face-{}", stable_uid(&[face.as_ref()]))
}

/// The pack's heading font, once the text renderer has it.
fn tile_font(ctx: &egui::Context, face: &Arc<[u8]>) -> Option<egui::FontFamily> {
    let family = egui::FontFamily::Name(tile_face_name(face).into());
    ctx.fonts(|f| f.definitions().families.contains_key(&family))
        .then_some(family)
}

/// A pack in the Themes list: its colours and heading font, with its name under them.
fn pack_tile(ui: &mut Ui, p: &Palette, entry: &ThemePackEntry) -> egui::Response {
    let name = pack_word(is_builtin(&entry.key), &entry.name);
    let (rect, mut response) = ui.allocate_exact_size(PACK_TILE, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    let radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    if response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, radius, p.pressed);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, radius, crate::widgets::hover_fill(ui, p));
    }
    crate::widgets::paint_focus_ring(ui, rect, radius, &response);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let art = Rect::from_center_size(pos2(rect.center().x, rect.min.y + 20.0), vec2(48.0, 32.0));
    if let Some(look) = &entry.look {
        let theme = &look.course.theme;
        let color = |slot| {
            let hex = theme.effective_slot(slot);
            coursecraft_course::parse_color(&hex)
                .map_or(p.hover, |c| Color32::from_rgb(c.r, c.g, c.b))
        };
        use coursecraft_course::ThemeColorSlot as Slot;
        let painter = ui.painter();
        painter.rect_filled(art, CornerRadius::same(3), color(Slot::Background));
        let bar = |from: f32, width: f32, slot| {
            painter.rect_filled(
                Rect::from_min_size(pos2(art.min.x + from, art.max.y - 6.0), vec2(width, 6.0)),
                CornerRadius::ZERO,
                color(slot),
            );
        };
        bar(0.0, 26.0, Slot::Accent);
        bar(26.0, 13.0, Slot::Accent2);
        bar(39.0, 9.0, Slot::Accent3);
        painter.rect_stroke(
            art,
            CornerRadius::same(3),
            Stroke::new(1.0, p.border),
            StrokeKind::Inside,
        );
        let family = entry
            .face
            .as_ref()
            .and_then(|face| tile_font(ui.ctx(), face))
            .unwrap_or(egui::FontFamily::Proportional);
        ui.painter().text(
            art.center() - vec2(0.0, 3.0),
            egui::Align2::CENTER_CENTER,
            "Aa",
            egui::FontId::new(15.0, family),
            color(Slot::Text),
        );
    }
    let mut job = egui::text::LayoutJob::simple(
        name.clone(),
        egui::FontId::proportional(10.0),
        p.text,
        PACK_TILE.x - 2.0,
    );
    job.halign = egui::Align::Center;
    job.wrap.max_rows = 2;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    let elided = galley.elided;
    ui.painter()
        .galley(pos2(rect.center().x, art.max.y + 3.0), galley, p.text);
    if elided {
        response = response.on_hover_text(name);
    }
    response
}

/// The "Theme packs" part under the themes in the opened Themes list: the installed
/// packs and the actions.
pub(crate) fn list_section(editor: &mut Editor, ui: &mut Ui) {
    let mut requests = Vec::new();
    let mut chosen = None;
    let mut hovered = None;
    let library: Vec<ThemePackEntry> = editor
        .ui
        .theme_packs
        .library
        .iter()
        .filter(|e| e.damaged.is_none())
        .cloned()
        .collect();
    let p = palette(ui.ctx());
    let files = editor.ui.theme_packs.files_available;
    let has_library = editor.ui.theme_packs.library_available;
    let builtin = editor.ui.theme_packs.builtin();
    // The tiles' heading fonts, all handed over at once; drawn from the next frame on.
    let faces: Vec<(String, Arc<[u8]>)> = builtin
        .iter()
        .chain(&library)
        .filter_map(|e| e.face.as_ref())
        .map(|face| (tile_face_name(face), Arc::clone(face)))
        .collect();
    coursecraft_render::ensure_interface_faces(ui.ctx(), &faces);
    heading(ui, &p, tl!("Theme packs"));
    egui::ScrollArea::vertical()
        .id_salt("theme_pack_list")
        .max_height(230.0)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                for entry in builtin.iter().chain(&library) {
                    let response = pack_tile(ui, &p, entry);
                    if response.clicked() {
                        chosen = Some(Action::Apply(entry.key.clone()));
                        ui.close();
                    }
                    if response.hovered() {
                        hovered = Some(entry.clone());
                    }
                }
            });
        });
    ui.separator();
    let mut action = |ui: &mut Ui, label: &str, action: Action, enabled: bool| {
        let button = egui::Button::new(label)
            .frame_when_inactive(false)
            .min_size(vec2(ui.available_width(), 24.0));
        let response = ui
            .add_enabled(enabled, button)
            .on_disabled_hover_text(tl!("Theme pack files cannot be opened or saved here"));
        if response.clicked() {
            chosen = Some(action);
            ui.close();
        }
    };
    action(ui, tl!("Open theme pack…"), Action::Open, files);
    action(ui, tl!("Save theme as pack…"), Action::Save, files);
    if has_library || files {
        action(ui, tl!("Manage theme packs…"), Action::Manage, true);
    }
    if let Some(action) = chosen {
        editor.ui.hover_preview.clear();
        run_action(editor, &action, &mut requests);
    } else if editor.ui.editing_state.is_none()
        // On the web the tile's own picture is the preview.
        && !cfg!(target_arch = "wasm32")
        && let Some(entry) = hovered
        && let Some(look) = entry.look
    {
        let mut theme = editor.session.course.theme.clone();
        let pack = &look.course.theme;
        for slot in coursecraft_course::ALL_THEME_COLOR_SLOTS {
            theme.set_slot(slot, pack.slot(slot).cloned());
        }
        theme.font.clone_from(&pack.font);
        theme.heading_font.clone_from(&pack.heading_font);
        theme.font_weight = pack.font_weight;
        theme.heading_font_weight = pack.heading_font_weight;
        let revision = editor.session.revision;
        let slide = editor.selection.slide.clone();
        editor.ui.hover_preview.hover(
            ui.ctx(),
            crate::hover_preview::HoverTarget::PackTheme {
                key: entry.key,
                theme: Box::new(theme),
            },
            revision,
            &slide,
        );
    }
    editor.pending_requests.append(&mut requests);
}

// ---------------------------------------------------------------- fixtures

/// A pack made from the editor's course in the colour `accent`, for snapshots and layout
/// checks. It has a slide template when the course has a slide.
#[must_use]
pub(crate) fn sample_pack(editor: &mut Editor, name: &str, accent: &str) -> Option<LoadedPack> {
    let mut theme = editor.session.course.theme.clone();
    theme.accent = Color(accent.to_owned());
    let night = PackColors {
        accent: Color("#FFCC66".to_owned()),
        background: Color("#14161C".to_owned()),
        text: Color("#F4F4F6".to_owned()),
        ..pack_colors(&theme)?
    };
    let (mut course, _) = coursecraft_engine::apply_theme(&editor.session.course, &theme).ok()?;
    let first = course.slides().next().cloned();
    if let Some(mut template) = first {
        template.id = "sample-template".to_owned();
        template.title = "Opening slide".to_owned();
        template.objects.clear();
        template.triggers.clear();
        template.layers.clear();
        course.templates.push(template);
    }
    let save = SaveDialog {
        name: name.to_owned(),
        author: "Sample author".to_owned(),
        description: "A calm look for short courses.".to_owned(),
        licence: "CC BY 4.0".to_owned(),
        credits: "Shapes drawn for this pack".to_owned(),
        templates: course.templates.iter().map(|t| t.id.clone()).collect(),
        variants: vec![VariantDraft {
            name: "Night".to_owned(),
            colors: night,
        }],
        ..SaveDialog::default()
    };
    let built = build_theme_pack(
        &course,
        [],
        &choice_of(&save, stable_uid(&[name.as_bytes()])),
    )
    .ok()?;
    Some(LoadedPack {
        pack: Arc::new(built.pack),
        warnings: Vec::new(),
    })
}

/// A library of packs, one of them damaged, for snapshots and layout checks.
fn sample_library(editor: &mut Editor) -> Vec<ThemePackEntry> {
    let mut out: Vec<ThemePackEntry> = [
        ("harbour.cctheme", "Harbour", "#0B5FA5"),
        ("field-notes.cctheme", "Field notes", "#2F7D4F"),
        (
            "quiet-studio.cctheme",
            "Quiet studio for long compliance courses",
            "#8A3FA0",
        ),
    ]
    .into_iter()
    .filter_map(|(key, name, accent)| {
        sample_pack(editor, name, accent).map(|p| ThemePackEntry::new(key.to_owned(), Ok(p)))
    })
    .collect();
    out.push(ThemePackEntry::new(
        "old-look.cctheme".to_owned(),
        Err(pack_error_words(&PackError::NotAThemePack)),
    ));
    out
}

/// What a snapshot of a theme pack window shows.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Sample {
    List,
    Pack,
    Long,
    MissingFont,
    Error,
    Save,
    Manager,
    Delete,
}

/// Open one of the theme pack windows with made-up content.
pub(crate) fn open_sample(editor: &mut Editor, which: Sample) {
    editor.set_theme_pack_support(true);
    let library = sample_library(editor);
    editor.set_theme_pack_library(library);
    match which {
        Sample::List => {
            editor.set_layout_prefs(&crate::dock::LayoutPrefs {
                ribbon: true,
                ..crate::dock::LayoutPrefs::default()
            });
            editor.ui.ribbon.tab = "design";
            editor.ui.theme_packs.open_list = true;
        }
        Sample::Pack | Sample::MissingFont => {
            // A pack that is not in the library yet.
            let Some(mut loaded) = sample_pack(editor, "Orchard", "#B4531F") else {
                return;
            };
            if matches!(which, Sample::MissingFont) {
                Arc::make_mut(&mut loaded.pack).course.theme.font = "Made Up Grotesk".to_owned();
            }
            editor.open_theme_pack(Ok(loaded), true);
        }
        Sample::Long => open_long_sample(editor),
        Sample::Error => {
            editor.open_theme_pack(Err(pack_error_words(&PackError::NotAThemePack)), true)
        }
        Sample::Save => {
            sample_own_look(editor);
            open_save(editor);
            if let Some(save) = &mut editor.ui.theme_packs.save {
                "Harbour".clone_into(&mut save.name);
            }
            let theme = editor.session.course.theme.clone();
            if let (Some(save), Some(colors)) =
                (editor.ui.theme_packs.save.as_mut(), pack_colors(&theme))
            {
                save.variants.push(VariantDraft {
                    name: "Variant 1".to_owned(),
                    colors,
                });
            }
        }
        Sample::Manager => editor.ui.theme_packs.manager_open = true,
        Sample::Delete => {
            editor.ui.theme_packs.manager_open = true;
            editor.ui.theme_packs.confirm_delete = Some("harbour.cctheme".to_owned());
        }
    }
}

/// Give the course masters, designs and a template, with things a pack may not hold.
pub(crate) fn sample_own_look(editor: &mut Editor) {
    let Some(loaded) = sample_pack(editor, "Harbour", "#0B5FA5") else {
        return;
    };
    editor.open_theme_pack(Ok(loaded), true);
    editor.apply_open_theme_pack();
    let trigger = serde_json::from_value(json!({
        "when": { "event": "click", "object": "sample-web" },
        "action": { "action": "jump_to_slide", "target": "next" }
    }));
    let web = serde_json::from_value(json!({
        "id": "sample-web",
        "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
        "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } }
    }));
    if let (Ok(trigger), Ok(web), Some(master)) =
        (trigger, web, editor.session.course.masters.first_mut())
    {
        master.triggers.push(trigger);
        master.objects.push(web);
    }
}

/// A report with everything in it: a course that already uses an older copy of the pack,
/// with an edited design and slides on a master of its own.
fn open_long_sample(editor: &mut Editor) {
    let Some(mut loaded) = sample_pack(editor, "Harbour", "#0B5FA5") else {
        return;
    };
    editor.open_theme_pack(Ok(loaded.clone()), true);
    editor.apply_open_theme_pack();
    let course = &mut editor.session.course;
    let first = course.slides().next().cloned();
    if let Some(mut master) = first {
        master.id = "sample-own-master".to_owned();
        master.title = "Our own master".to_owned();
        master.master = None;
        master.objects.clear();
        master.triggers.clear();
        master.layers.clear();
        master.pack.clear();
        course.masters.push(master);
        for scene in &mut course.scenes {
            for slide in scene.slides.iter_mut().take(8) {
                slide.master = Some("sample-own-master".to_owned());
            }
        }
    }
    if let Some(design) = course.masters.iter_mut().find(|m| !m.pack.is_empty()) {
        design.title = "Cover, our way".to_owned();
    }
    let pack = Arc::make_mut(&mut loaded.pack);
    pack.description.credits = (1..=8)
        .map(|n| format!("Artwork part {n}, drawn for this pack"))
        .collect();
    pack.description.description = "A calm look for long courses. ".repeat(8).trim().to_owned();
    loaded.warnings = vec!["text is hard to read on the background".to_owned()];
    editor.open_theme_pack(Ok(loaded), true);
    if let Some(dialog) = &mut editor.ui.theme_packs.dialog {
        dialog.variant = Some("Night".to_owned());
    }
}
