//! Control channel host trait and headless host implementation.

use std::path::{Path, PathBuf};

use coursecraft_course::Course;
use coursecraft_engine::{EngineError, Session, registry};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

/// Information about a registered engine command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandInfo {
    pub id: String,
    pub label: String,
    pub menu: String,
    pub params: String,
    pub mutates: bool,
}

/// Current selection in the editor or headless session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Selection {
    pub slide: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
}

/// Metadata and dirty/undo state for the current session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub dirty: bool,
    pub revision: u64,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// Errors produced by [`ControlHost`] operations.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum HostError {
    #[error("{0}")]
    Engine(String),
    #[error("unsaved changes")]
    UnsavedChanges,
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    BadParams(String),
    #[error("{0}")]
    Io(String),
}

impl From<EngineError> for HostError {
    fn from(err: EngineError) -> Self {
        Self::Engine(err.to_string())
    }
}

/// The default write roots for a project at `project_path`: its folder (the
/// folder itself when the project is a folder), the current working folder and
/// the temp folder. Entries that cannot be resolved are dropped later, when
/// the paths are compared.
#[must_use]
pub fn default_write_roots(project_path: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(path) = project_path {
        if path.is_dir() {
            roots.push(path.to_path_buf());
        } else if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            roots.push(parent.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    roots.push(std::env::temp_dir());
    roots
}

/// The write roots for the running desktop app: the open project's folder (the
/// folder itself when the project is a folder), the app's own data folder and
/// the temp folder. The app's current working folder is left out on purpose:
/// a program started from a launcher has an arbitrary one (often the user's
/// home or `/`), so it is no sign of where the author wants files written.
#[must_use]
pub fn scoped_write_roots(project_path: Option<&Path>, data_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(path) = project_path {
        if path.is_dir() {
            roots.push(path.to_path_buf());
        } else if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            roots.push(parent.to_path_buf());
        } else if let Ok(cwd) = std::env::current_dir() {
            // A bare file name (`deck.ccraft`) is in the working folder, which is then
            // the project's own folder.
            roots.push(cwd);
        }
    }
    if let Some(dir) = data_dir {
        roots.push(dir.to_path_buf());
    }
    roots.push(std::env::temp_dir());
    roots
}

/// Backend interface for driving editing and inspection.
pub trait ControlHost {
    /// List all registered commands.
    fn commands(&self) -> Vec<CommandInfo> {
        registry()
            .iter()
            .map(|c| CommandInfo {
                id: c.id.to_string(),
                label: c.label.to_string(),
                menu: c.menu.to_string(),
                params: c.params.to_string(),
                mutates: c.mutates,
            })
            .collect()
    }

    /// Run a command by id with parameters.
    fn run(&mut self, id: &str, params: &Json) -> Result<Json, HostError>;

    /// Run a batch of commands atomically.
    fn batch(&mut self, steps: &[(String, Json)]) -> Result<Vec<Json>, HostError>;

    /// Access the current course document model.
    fn course(&self) -> &Course;

    /// Add media files the course gained, such as a theme pack's fonts, so that they
    /// are saved with it. A name already held keeps its file.
    fn add_media(&mut self, files: Vec<(String, Vec<u8>)>);

    /// Get the active slide, layer, and object selection.
    fn selection(&self) -> Selection;

    /// Update the selection, validating that referenced IDs exist in the course.
    fn set_selection(
        &mut self,
        slide: Option<String>,
        layer: Option<Option<String>>,
        object: Option<Option<String>>,
    ) -> Result<Selection, HostError>;

    /// Save the course to a `.ccraft` package or `course.json` folder.
    fn save(&mut self, path: Option<&Path>) -> Result<PathBuf, HostError>;

    /// Open a `.ccraft` package or `course.json` file.
    fn open(&mut self, path: &Path, force: bool) -> Result<String, HostError>;

    /// Retrieve session status.
    fn info(&self) -> SessionInfo;

    /// Folders the control channel may write into with `file.save` and
    /// `render.slide`: the open project's folder, the current working folder
    /// and the temp folder.
    fn allowed_write_roots(&self) -> Vec<PathBuf> {
        default_write_roots(self.info().path.as_deref().map(Path::new))
    }

    /// CourseCraft's own data/settings folder, if the host exposes it as a write root.
    /// Application files and subfolders are protected inside this folder only.
    fn app_data_dir(&self) -> Option<PathBuf> {
        None
    }

    /// Revert the last mutating command.
    fn undo(&mut self) -> Result<u64, HostError>;

    /// Redo the last undone command.
    fn redo(&mut self) -> Result<u64, HostError>;

    /// Abstract provider for media assets referenced by objects in the course.
    fn media(&self) -> &dyn coursecraft_render::MediaSource;

    /// Run player inputs on a fresh player instance and return emitted effects.
    fn preview_inputs(
        &self,
        inputs: &[coursecraft_logic::Input],
        start_slide: Option<&str>,
    ) -> Result<Vec<coursecraft_logic::Effect>, HostError> {
        self.preview_inputs_with_seed(inputs, start_slide, None)
    }

    /// Run player inputs on a fresh player instance with an optional question-bank draw seed.
    fn preview_inputs_with_seed(
        &self,
        inputs: &[coursecraft_logic::Input],
        start_slide: Option<&str>,
        seed: Option<u64>,
    ) -> Result<Vec<coursecraft_logic::Effect>, HostError> {
        let mut course = self.course().clone();
        if let Some(ss) = start_slide {
            course.start_slide = Some(ss.to_string());
        }
        let course = course.for_play();
        let player_res = match seed {
            Some(s) => {
                let seed_u32 = u32::try_from(s)
                    .map_err(|_| HostError::BadParams("seed must fit in u32".into()))?;
                coursecraft_logic::Player::with_draw_seed(&course, seed_u32)
            }
            None => coursecraft_logic::Player::new(&course),
        };
        let mut player = player_res.map_err(|errs| {
            let msg = errs
                .iter()
                .map(|i| format!("{}: {}", i.path, i.message))
                .collect::<Vec<_>>()
                .join("\n");
            HostError::Engine(msg)
        })?;
        let mut effects = Vec::new();
        for input in inputs {
            effects.extend(player.handle(input));
        }
        Ok(effects)
    }
}

/// Shared in-memory media entries (`(key, bytes)`), cloned without copying bytes.
type ArcMediaEntries = Vec<(String, std::sync::Arc<[u8]>)>;

/// Synchronous media source for headless sessions.
///
/// Resolves assets from in-memory packages (e.g. `.ccraft`) or disk `<course_dir>/media/<src>`.
pub struct HeadlessMediaSource {
    course_path: Option<PathBuf>,
    in_memory: std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<[u8]>>>,
}

impl HeadlessMediaSource {
    /// Create a new headless media source with an optional course file/folder path.
    #[must_use]
    pub fn new(course_path: Option<PathBuf>) -> Self {
        Self {
            course_path,
            in_memory: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// Load or replace in-memory media entries from package pairs.
    pub fn set_in_memory(&self, media: &[(String, Vec<u8>)]) {
        let mut map = self.in_memory.lock().unwrap_or_else(|p| p.into_inner());
        map.clear();
        for (name, bytes) in media {
            map.insert(name.clone(), std::sync::Arc::from(bytes.as_slice()));
        }
    }

    /// Return a snapshot of all in-memory media entries as `(name, bytes)` pairs.
    #[must_use]
    pub fn snapshot_in_memory(&self) -> Vec<(String, Vec<u8>)> {
        let map = self.in_memory.lock().unwrap_or_else(|p| p.into_inner());
        let mut items: Vec<(String, Vec<u8>)> =
            map.iter().map(|(k, v)| (k.clone(), v.to_vec())).collect();
        items.sort_by(|a, b| a.0.cmp(&b.0));
        items
    }

    /// Add entries that are not already in memory; existing entries stay.
    ///
    /// A save uses this so pruned media stays available to `edit.undo`.
    pub fn merge_in_memory(&self, media: &[(String, Vec<u8>)]) {
        let mut map = self.in_memory.lock().unwrap_or_else(|p| p.into_inner());
        for (name, bytes) in media {
            map.entry(name.clone())
                .or_insert_with(|| std::sync::Arc::from(bytes.as_slice()));
        }
    }

    /// The in-memory entries whose name starts with `prefix`, sorted by name.
    #[must_use]
    pub fn in_memory_with_prefix(&self, prefix: &str) -> Vec<(String, Vec<u8>)> {
        let map = self.in_memory.lock().unwrap_or_else(|p| p.into_inner());
        let mut items: Vec<(String, Vec<u8>)> = map
            .iter()
            .filter(|(k, _)| k.starts_with(prefix))
            .map(|(k, v)| (k.clone(), v.to_vec()))
            .collect();
        items.sort_by(|a, b| a.0.cmp(&b.0));
        items
    }

    /// The in-memory entries whose name starts with `prefix`, sorted by name, sharing `Arc<[u8]>`.
    fn in_memory_arc_with_prefix(&self, prefix: &str) -> ArcMediaEntries {
        let map = self.in_memory.lock().unwrap_or_else(|p| p.into_inner());
        let mut items: ArcMediaEntries = map
            .iter()
            .filter(|(k, _)| k.starts_with(prefix))
            .map(|(k, v)| (k.clone(), std::sync::Arc::clone(v)))
            .collect();
        items.sort_by(|a, b| a.0.cmp(&b.0));
        items
    }

    /// Add `Arc<[u8]>` entries that are not already in memory; existing entries stay.
    fn merge_in_memory_arc(&self, media: &[(String, std::sync::Arc<[u8]>)]) {
        let mut map = self.in_memory.lock().unwrap_or_else(|p| p.into_inner());
        for (name, bytes) in media {
            map.entry(name.clone())
                .or_insert_with(|| std::sync::Arc::clone(bytes));
        }
    }

    /// Update the current course path.
    pub fn set_path(&mut self, path: Option<PathBuf>) {
        self.course_path = path;
    }
}

impl coursecraft_render::MediaSource for HeadlessMediaSource {
    fn get(&self, src: &str) -> coursecraft_render::MediaFetch {
        if !coursecraft_format::is_safe_relative_path(src) {
            return coursecraft_render::MediaFetch::Missing;
        }

        let map = self.in_memory.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(bytes) = map.get(src) {
            return coursecraft_render::MediaFetch::Ready(std::sync::Arc::clone(bytes));
        }
        drop(map);

        if let Some(ref p) = self.course_path
            && let Some(media_dir) = coursecraft_format::media_dir_of(p)
            && let Some(bytes) = coursecraft_format::read_contained_media(
                &media_dir,
                src,
                coursecraft_format::Limits::default().max_entry_bytes,
            )
        {
            return coursecraft_render::MediaFetch::Ready(bytes.into());
        }

        coursecraft_render::MediaFetch::Missing
    }
}

/// Headless host wrapping an in-memory [`Session`] and optional project file path.
pub struct HeadlessHost {
    pub session: Session,
    pub path: Option<PathBuf>,
    pub saved_revision: u64,
    pub selection: Selection,
    pub media_source: HeadlessMediaSource,
    /// The project folder last opened or saved, with what is known to be in it,
    /// so a folder save writes only what changed and deletes dropped media.
    folder: Option<(PathBuf, coursecraft_format::FolderRecord)>,
    /// Replaces the default write roots when set.
    write_roots: Option<Vec<PathBuf>>,
    /// CourseCraft's own data/settings folder, when protected under `write_roots`.
    app_data_dir: Option<PathBuf>,
}

impl HeadlessHost {
    /// Create a new headless host for the given session.
    #[must_use]
    pub fn new(session: Session, path: Option<PathBuf>) -> Self {
        let saved_revision = session.revision;
        let slide = session
            .course
            .start_index()
            .and_then(|idx| session.course.slides().nth(idx))
            .map(|s| s.id.clone())
            .unwrap_or_default();
        let media_source = HeadlessMediaSource::new(path.clone());
        Self {
            session,
            path,
            saved_revision,
            selection: Selection {
                slide,
                layer: None,
                object: None,
            },
            media_source,
            folder: None,
            write_roots: None,
            app_data_dir: None,
        }
    }

    /// Limit control-channel writes to these folders instead of the defaults
    /// (see [`ControlHost::allowed_write_roots`]).
    #[must_use]
    pub fn with_allowed_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.write_roots = Some(roots);
        self
    }

    /// Identify CourseCraft's own data/settings folder so its internal files and
    /// subfolders are protected from control-channel overwrites.
    #[must_use]
    pub fn with_app_data_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.app_data_dir = dir;
        self
    }

    /// Open a course file (`.ccraft`, `.ccraft-folder`, or `course.json`) into a new headless host.
    pub fn open_path(path: &Path) -> Result<Self, HostError> {
        let mut host = Self::new(Session::blank(""), None);
        ControlHost::open(&mut host, path, true)?;
        Ok(host)
    }

    /// The media a save writes: only what the course references, taken from
    /// memory first and then from the media folder on disk.
    pub(crate) fn collect_media_for_save(&self) -> Result<ArcMediaEntries, HostError> {
        use coursecraft_render::{MediaFetch, MediaSource};

        let (files, web_prefixes) = coursecraft_course::referenced_media_keys(&self.session.course);
        let mut media: ArcMediaEntries = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

        // An open font's licence is kept with its faces when the media hold it.
        let licences = coursecraft_course::font_licence_keys(&self.session.course);
        let sidecars = coursecraft_course::transcript_sidecar_keys(&self.session.course);
        for key in files.into_iter().chain(licences).chain(sidecars) {
            if let MediaFetch::Ready(bytes) = self.media_source.get(&key)
                && seen.insert(key.clone())
            {
                media.push((key, bytes));
            }
        }

        let media_dir = self
            .path
            .as_deref()
            .and_then(coursecraft_format::media_dir_of);
        for prefix in web_prefixes {
            // A web folder: every file under `media/<folder>/` goes with it,
            // from memory (a `.ccraft` archive has no folder on disk) and disk.
            for (name, bytes) in self.media_source.in_memory_arc_with_prefix(&prefix) {
                if seen.insert(name.clone()) {
                    media.push((name, bytes));
                }
            }
            let folder = prefix.trim_end_matches('/');
            let Some(dir) = media_dir.as_deref().filter(|d| d.join(folder).is_dir()) else {
                continue;
            };
            let files = coursecraft_format::read_media_folder(
                dir,
                folder,
                coursecraft_course::WEB_MAX_FILES,
                coursecraft_course::WEB_MAX_BYTES,
            )
            .map_err(|e| HostError::Io(format!("web folder {folder}: {e}")))?;
            for (name, bytes) in files {
                if seen.insert(name.clone()) {
                    media.push((name, std::sync::Arc::<[u8]>::from(bytes)));
                }
            }
        }

        media.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(media)
    }

    fn select_created(&mut self, command: &str, result: &Json) {
        let Some(new_id) = result.get("id").and_then(Json::as_str) else {
            return;
        };
        match command {
            "slide.add" => {
                self.selection.slide = new_id.to_owned();
                self.selection.layer = None;
                self.selection.object = None;
            }
            "layer.add" => {
                self.selection.layer = Some(new_id.to_owned());
                self.selection.object = None;
            }
            "object.add" | "object.duplicate" => {
                self.selection.object = Some(new_id.to_owned());
            }
            _ => {}
        }
    }

    fn repair_selection(&mut self) {
        if self.selection.slide.is_empty()
            || self.session.course.slide(&self.selection.slide).is_none()
        {
            self.selection.slide = self
                .session
                .course
                .start_index()
                .and_then(|i| self.session.course.slides().nth(i))
                .map(|s| s.id.clone())
                .unwrap_or_default();
            self.selection.layer = None;
            self.selection.object = None;
            return;
        }

        let Some(slide) = self.session.course.slide(&self.selection.slide) else {
            return;
        };

        if let Some(ref lid) = self.selection.layer
            && slide.layer(lid).is_none()
        {
            self.selection.layer = None;
            self.selection.object = None;
        }

        if let Some(ref oid) = self.selection.object {
            let exists = match self.selection.layer.as_deref() {
                Some(lid) => slide
                    .layer(lid)
                    .is_some_and(|l| l.objects.iter().any(|o| &o.id == oid)),
                None => slide.objects.iter().any(|o| &o.id == oid),
            };
            if !exists {
                self.selection.object = None;
            }
        }
    }
}

/// Validate and compute the next [`Selection`] against `course` and `current`.
pub fn resolve_selection(
    course: &Course,
    current: &Selection,
    slide: Option<String>,
    layer: Option<Option<String>>,
    object: Option<Option<String>>,
) -> Result<Selection, HostError> {
    let target_slide = slide.unwrap_or_else(|| current.slide.clone());
    if target_slide.is_empty() {
        return Err(HostError::NotFound("no slide selected".into()));
    }
    let slide_ref = course
        .slide(&target_slide)
        .ok_or_else(|| HostError::NotFound(format!("slide {target_slide:?} not found")))?;

    let target_layer = match layer {
        None => current.layer.clone(),
        Some(None) => None,
        Some(Some(lid)) => {
            if slide_ref.layer(&lid).is_none() {
                return Err(HostError::NotFound(format!("layer {lid:?} not found")));
            }
            Some(lid)
        }
    };

    let target_object = match object {
        None => current.object.clone(),
        Some(None) => None,
        Some(Some(oid)) => {
            let exists = match target_layer.as_deref() {
                Some(lid) => slide_ref
                    .layer(lid)
                    .is_some_and(|l| l.objects.iter().any(|o| o.id == oid)),
                None => slide_ref.objects.iter().any(|o| o.id == oid),
            };
            if !exists {
                return Err(HostError::NotFound(format!("object {oid:?} not found")));
            }
            Some(oid)
        }
    };

    Ok(Selection {
        slide: target_slide,
        layer: target_layer,
        object: target_object,
    })
}

impl ControlHost for HeadlessHost {
    fn run(&mut self, id: &str, params: &Json) -> Result<Json, HostError> {
        let result = self.session.execute(id, params)?;
        self.select_created(id, &result);
        self.repair_selection();
        Ok(result)
    }

    fn batch(&mut self, steps: &[(String, Json)]) -> Result<Vec<Json>, HostError> {
        let results = self.session.execute_batch(steps)?;
        for (step, res) in steps.iter().zip(&results) {
            self.select_created(&step.0, res);
        }
        self.repair_selection();
        Ok(results)
    }

    fn course(&self) -> &Course {
        &self.session.course
    }

    fn add_media(&mut self, files: Vec<(String, Vec<u8>)>) {
        self.media_source.merge_in_memory(&files);
    }

    fn selection(&self) -> Selection {
        self.selection.clone()
    }

    fn set_selection(
        &mut self,
        slide: Option<String>,
        layer: Option<Option<String>>,
        object: Option<Option<String>>,
    ) -> Result<Selection, HostError> {
        self.selection =
            resolve_selection(&self.session.course, &self.selection, slide, layer, object)?;
        Ok(self.selection.clone())
    }

    fn save(&mut self, path: Option<&Path>) -> Result<PathBuf, HostError> {
        let target = match path {
            Some(p) => p.to_path_buf(),
            None => self.path.clone().ok_or_else(|| {
                HostError::BadParams("no path specified for untitled course".into())
            })?,
        };

        if coursecraft_format::is_ccraft_path(&target) {
            let media = self.collect_media_for_save()?;
            coursecraft_format::save_ccraft_atomic(&target, &self.session.course, &media).map_err(
                |e| match e {
                    coursecraft_format::SaveCcraftError::Io(io_err) => {
                        HostError::Io(io_err.to_string())
                    }
                    coursecraft_format::SaveCcraftError::Save(fmt_err) => {
                        HostError::Engine(format!("save failed: {fmt_err}"))
                    }
                    coursecraft_format::SaveCcraftError::Verify(fmt_err) => {
                        HostError::Engine(format!("save verification failed: {fmt_err}"))
                    }
                },
            )?;
            self.media_source.merge_in_memory_arc(&media);
        } else {
            let is_dir = target.is_dir()
                || target
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_none_or(|e| !e.eq_ignore_ascii_case("json"));
            if is_dir {
                let media = self.collect_media_for_save()?;
                // Keep the record of the folder this host last opened or saved,
                // so media the course dropped is deleted and unchanged files
                // are not written again. Another folder starts with no record.
                let mut record = match self.folder.take() {
                    Some((dir, record)) if dir == target => record,
                    _ => coursecraft_format::FolderRecord::default(),
                };
                let saved = coursecraft_format::save_project_folder(
                    &target,
                    &self.session.course,
                    &media,
                    &mut record,
                )
                .map_err(|e| HostError::Engine(format!("save failed: {e}")));
                self.folder = Some((target.clone(), record));
                saved?;
                self.media_source.merge_in_memory_arc(&media);
            } else {
                // A bare `.json` keeps its pictures and sounds in a sibling
                // `media/` folder. Write them first; if one fails, return the
                // error before the course file or the clean mark changes.
                let media = self.collect_media_for_save()?;
                coursecraft_format::write_course_json_atomic(&target, &self.session.course, &media)
                    .map_err(|e| match e {
                        coursecraft_format::FormatError::CourseJson(msg) => HostError::Engine(msg),
                        coursecraft_format::FormatError::UnsafePath(msg)
                            if msg.ends_with(": refusing to write through a link") =>
                        {
                            HostError::Io(msg)
                        }
                        coursecraft_format::FormatError::UnsafePath(msg) => HostError::Io(format!(
                            "media name {msg:?} is not a safe path, nothing was marked saved"
                        )),
                        coursecraft_format::FormatError::Zip(msg) => HostError::Io(msg),
                        other => HostError::Io(other.to_string()),
                    })?;
                self.media_source.merge_in_memory_arc(&media);
            }
        }

        self.path = Some(target.clone());
        self.media_source.set_path(Some(target.clone()));
        self.saved_revision = self.session.revision;
        Ok(target)
    }

    fn open(&mut self, path: &Path, force: bool) -> Result<String, HostError> {
        if self.session.revision != self.saved_revision && !force {
            return Err(HostError::UnsavedChanges);
        }

        // Read and parse first. The session media changes only when the open worked.
        let new_media: Vec<(String, Vec<u8>)>;
        let mut new_folder = None;
        let course = if coursecraft_format::is_ccraft_path(path) {
            std::fs::metadata(path).map_err(|e| HostError::Io(e.to_string()))?;
            let proj = coursecraft_format::open_ccraft_file(path)
                .map_err(|e| HostError::Engine(e.to_string()))?;
            new_media = proj.media;
            proj.course
        } else if path.is_dir() {
            let opened = coursecraft_format::open_project_folder(path)
                .map_err(|e| HostError::Engine(e.to_string()))?;
            new_media = opened.project.media;
            new_folder = Some((path.to_path_buf(), opened.record));
            opened.project.course
        } else {
            let text = std::fs::read_to_string(path).map_err(|e| HostError::Io(e.to_string()))?;
            let mut course =
                Course::from_json(&text).map_err(|e| HostError::Engine(e.to_string()))?;
            course.accepted_checks = coursecraft_format::read_sibling_checks(path);
            new_media = coursecraft_format::read_sibling_media(path, &course)
                .map_err(|e| HostError::Io(e.to_string()))?;
            course
        };
        self.media_source.set_in_memory(&new_media);

        self.media_source.set_path(Some(path.to_path_buf()));
        self.folder = new_folder;

        let title = course.title.clone();
        self.session = Session::new(course);
        self.path = Some(path.to_path_buf());
        self.saved_revision = self.session.revision;
        self.repair_selection();
        Ok(title)
    }

    fn info(&self) -> SessionInfo {
        SessionInfo {
            title: self.session.course.title.clone(),
            path: self.path.as_ref().map(|p| p.to_string_lossy().to_string()),
            dirty: self.session.revision != self.saved_revision,
            revision: self.session.revision,
            can_undo: self.session.can_undo(),
            can_redo: self.session.can_redo(),
        }
    }

    fn allowed_write_roots(&self) -> Vec<PathBuf> {
        self.write_roots
            .clone()
            .unwrap_or_else(|| default_write_roots(self.path.as_deref()))
    }

    fn app_data_dir(&self) -> Option<PathBuf> {
        self.app_data_dir.clone()
    }

    fn undo(&mut self) -> Result<u64, HostError> {
        self.session.undo()?;
        self.repair_selection();
        Ok(self.session.revision)
    }

    fn redo(&mut self) -> Result<u64, HostError> {
        self.session.redo()?;
        self.repair_selection();
        Ok(self.session.revision)
    }

    fn media(&self) -> &dyn coursecraft_render::MediaSource {
        &self.media_source
    }
}
