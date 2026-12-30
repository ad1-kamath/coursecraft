//! Desktop control-channel host adapter (`coursecraft_control::ControlHost`)
//! and save-format helpers.

use std::path::{Path, PathBuf};

use coursecraft_course::Course;
use coursecraft_ui_egui::Editor;

use crate::files::Project;
use crate::prefs::Prefs;
use crate::{autosave, files, into_arc_media, prefs, versions};

/// Format chosen when saving an already-open project path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveKind {
    Folder,
    Json,
    JsonNeedsSaveAs,
    Ccraft,
}

pub(crate) fn has_extension_ignore_ascii_case(path: &Path, ext: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

pub(crate) fn save_kind(path: &Path, is_open_folder: bool, has_media: bool) -> SaveKind {
    if is_open_folder {
        SaveKind::Folder
    } else if has_extension_ignore_ascii_case(path, "json") {
        if has_media {
            SaveKind::JsonNeedsSaveAs
        } else {
            SaveKind::Json
        }
    } else {
        SaveKind::Ccraft
    }
}

pub(crate) fn control_save_is_folder(target: &Path, project: &Project) -> bool {
    if has_extension_ignore_ascii_case(target, "ccraft") {
        return false;
    }
    let is_open_folder = project.folder.is_some() && project.path.as_deref() == Some(target);
    is_open_folder
        || target.is_dir()
        || target
            .extension()
            .and_then(|ext| ext.to_str())
            .is_none_or(|e| !e.eq_ignore_ascii_case("json"))
}

pub(crate) struct EditorHostAdapter<'a> {
    pub(crate) editor: &'a mut Editor,
    pub(crate) project: &'a mut Project,
    pub(crate) config_dir: Option<&'a Path>,
    pub(crate) prefs: &'a mut Prefs,
    pub(crate) save_epoch: &'a std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl<'a> coursecraft_control::ControlHost for EditorHostAdapter<'a> {
    fn run(
        &mut self,
        id: &str,
        params: &serde_json::Value,
    ) -> Result<serde_json::Value, coursecraft_control::HostError> {
        match self.editor.run(id, params.clone()) {
            Some(v) => Ok(v),
            None => {
                let msg = self
                    .editor
                    .ui
                    .last_error
                    .as_ref()
                    .map(|(m, _)| m.clone())
                    .unwrap_or_else(|| "command failed".to_string());
                Err(coursecraft_control::HostError::Engine(msg))
            }
        }
    }

    fn batch(
        &mut self,
        steps: &[(String, serde_json::Value)],
    ) -> Result<Vec<serde_json::Value>, coursecraft_control::HostError> {
        match self.editor.run_batch(steps) {
            Some(v) => Ok(v),
            None => {
                let msg = self
                    .editor
                    .ui
                    .last_error
                    .as_ref()
                    .map(|(m, _)| m.clone())
                    .unwrap_or_else(|| "batch failed".to_string());
                Err(coursecraft_control::HostError::Engine(msg))
            }
        }
    }

    fn course(&self) -> &Course {
        &self.editor.session.course
    }

    fn add_media(&mut self, files: Vec<(String, Vec<u8>)>) {
        use coursecraft_ui_egui::coursecraft_render::{MediaFetch, MediaSource as _};
        for (name, bytes) in files {
            if !matches!(self.editor.get(&name), MediaFetch::Ready(_)) {
                self.editor.add_raw_media(name, std::sync::Arc::from(bytes));
            }
        }
    }

    fn selection(&self) -> coursecraft_control::Selection {
        coursecraft_control::Selection {
            slide: self.editor.selection.slide.clone(),
            layer: self.editor.selection.layer.clone(),
            object: self.editor.selection.object.clone(),
        }
    }

    fn set_selection(
        &mut self,
        slide: Option<String>,
        layer: Option<Option<String>>,
        object: Option<Option<String>>,
    ) -> Result<coursecraft_control::Selection, coursecraft_control::HostError> {
        let next = coursecraft_control::resolve_selection(
            &self.editor.session.course,
            &self.selection(),
            slide,
            layer,
            object,
        )?;
        self.editor.selection.slide = next.slide;
        self.editor.selection.layer = next.layer;
        self.editor.selection.object = next.object;
        Ok(self.selection())
    }

    fn save(&mut self, path: Option<&Path>) -> Result<PathBuf, coursecraft_control::HostError> {
        let target = match path {
            Some(p) => p.to_path_buf(),
            None => self.project.path.clone().ok_or_else(|| {
                coursecraft_control::HostError::BadParams(
                    "no path specified for untitled course".into(),
                )
            })?,
        };

        let media = self.editor.used_media();
        let is_ccraft = has_extension_ignore_ascii_case(&target, "ccraft");
        let is_project_folder = control_save_is_folder(&target, self.project);
        self.save_epoch
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);

        if is_ccraft {
            if let Some(dir) = self.config_dir {
                let keep = self.prefs.versions_to_keep_clamped();
                let title = &self.editor.session.course.title;
                if let Err(e) = versions::snapshot_before_save(dir, &target, keep, title) {
                    eprintln!("Couldn't keep a version of {}: {e}", target.display());
                    self.editor.set_status(coursecraft_ui_egui::tl!(
                        "Couldn't keep a version of this file"
                    ));
                }
            }
            files::save_to_arc(&target, &self.editor.session.course, &media)
                .map_err(coursecraft_control::HostError::Engine)?;
        } else if is_project_folder {
            // Keep the record when saving over the folder that is already open.
            let same = self.project.path.as_deref() == Some(target.as_path());
            if same {
                let mut record = self.project.folder.take().unwrap_or_default();
                let result = files::save_folder_to_arc(
                    &target,
                    &self.editor.session.course,
                    &media,
                    &mut record,
                );
                self.project.folder = Some(record);
                result.map_err(coursecraft_control::HostError::Engine)?;
            } else {
                let mut record = coursecraft_format::FolderRecord::default();
                files::save_folder_to_arc(
                    &target,
                    &self.editor.session.course,
                    &media,
                    &mut record,
                )
                .map_err(coursecraft_control::HostError::Engine)?;
                self.project.folder = Some(record);
            }
        } else {
            let json = self
                .editor
                .session
                .course
                .to_json()
                .map_err(|e| coursecraft_control::HostError::Engine(e.to_string()))?;
            if let Some(parent) = target.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent)
                    .map_err(|e| coursecraft_control::HostError::Io(e.to_string()))?;
            }
            if !media.is_empty() {
                let media_dir = target
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."))
                    .join("media");
                for (name, bytes) in &media {
                    if !coursecraft_format::is_safe_relative_path(name) {
                        return Err(coursecraft_control::HostError::Io(format!(
                            "media name {name:?} is not a safe path, nothing was marked saved"
                        )));
                    }
                    let file = media_dir.join(name);
                    if std::fs::read(&file).is_ok_and(|old| old == bytes.as_ref()) {
                        continue;
                    }
                    if let Some(parent) = file.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| coursecraft_control::HostError::Io(e.to_string()))?;
                    }
                    files::write_atomic(&file, bytes.as_ref())
                        .map_err(|e| coursecraft_control::HostError::Io(e.to_string()))?;
                }
            }
            coursecraft_format::write_sibling_checks(&target, &self.editor.session.course)
                .map_err(|e| coursecraft_control::HostError::Io(e.to_string()))?;
            files::write_atomic(&target, format!("{json}\n").as_bytes())
                .map_err(|e| coursecraft_control::HostError::Io(e.to_string()))?;
        }

        if !is_project_folder {
            self.project.folder = None;
        }
        self.project.path = Some(target.clone());
        self.project.saved_revision = self.editor.session.revision;
        self.project.record_disk_stamp();
        let auto_path = autosave::autosave_path_for_project(Some(&target), Path::new(""));
        autosave::delete_autosave(&auto_path);
        if let Some(dir) = self.config_dir {
            let untitled_path = autosave::autosave_path_for_project(None, dir);
            autosave::delete_untitled_autosave(&untitled_path);
            self.prefs.add_recent(&target);
            let _ = prefs::save_prefs(dir, self.prefs);
        }
        self.editor.set_recent(self.prefs.recent.clone());
        Ok(target)
    }

    fn open(&mut self, path: &Path, force: bool) -> Result<String, coursecraft_control::HostError> {
        if self.project.is_dirty(&self.editor.session) && !force {
            return Err(coursecraft_control::HostError::UnsavedChanges);
        }

        let opened = if path.is_dir() {
            files::open_folder_from(path).map(|(loaded, record)| (loaded, Some(record)))
        } else {
            files::open_from(path).map(|loaded| (loaded, None))
        };
        match opened {
            Ok(((course, media), record)) => {
                let title = course.title.clone();
                let media_arc = into_arc_media(media);
                self.editor.replace_course(course);
                self.editor.set_project_media(media_arc);
                self.project.path = Some(path.to_path_buf());
                self.project.folder = record;
                self.project.saved_revision = self.editor.session.revision;
                self.project.record_disk_stamp();
                self.prefs.add_recent(path);
                if let Some(dir) = self.config_dir {
                    let _ = prefs::save_prefs(dir, self.prefs);
                }
                self.editor.set_recent(self.prefs.recent.clone());
                self.save_epoch
                    .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                Ok(title)
            }
            Err(e) => Err(coursecraft_control::HostError::Engine(e)),
        }
    }

    fn allowed_write_roots(&self) -> Vec<PathBuf> {
        coursecraft_control::scoped_write_roots(self.project.path.as_deref(), self.config_dir)
    }

    fn app_data_dir(&self) -> Option<PathBuf> {
        self.config_dir.map(Path::to_path_buf)
    }

    fn info(&self) -> coursecraft_control::SessionInfo {
        coursecraft_control::SessionInfo {
            title: self.editor.session.course.title.clone(),
            path: self
                .project
                .path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            dirty: self.project.is_dirty(&self.editor.session),
            revision: self.editor.session.revision,
            can_undo: self.editor.session.can_undo(),
            can_redo: self.editor.session.can_redo(),
        }
    }

    fn undo(&mut self) -> Result<u64, coursecraft_control::HostError> {
        match self.editor.run("edit.undo", serde_json::json!({})) {
            Some(_) => Ok(self.editor.session.revision),
            None => Err(coursecraft_control::HostError::Engine(
                "nothing to undo".into(),
            )),
        }
    }

    fn redo(&mut self) -> Result<u64, coursecraft_control::HostError> {
        match self.editor.run("edit.redo", serde_json::json!({})) {
            Some(_) => Ok(self.editor.session.revision),
            None => Err(coursecraft_control::HostError::Engine(
                "nothing to redo".into(),
            )),
        }
    }

    fn media(&self) -> &dyn coursecraft_control::MediaSource {
        self.editor
    }
}
