//! Manual Save, Save As and Save as folder on a worker thread (M69 S15).
//!
//! The person presses Save, the write starts on a `coursecraft-save` thread
//! with a clone of the course, and a blocking "Saving…" dialog takes all input
//! until the thread reports back. Nothing can edit the course in between, so
//! the saved revision is always the one that was cloned. Autosave is separate
//! and unchanged; it is paused while a save runs.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use coursecraft_course::Course;
use coursecraft_format::FolderRecord;

use crate::control_adapter::{SaveKind, save_kind};
use crate::desktop_app::PendingAction;
use crate::{EditorApp, autosave, files, prefs, versions};

/// What to put back when a Save As does not finish.
pub(crate) struct SaveRollback {
    path: Option<PathBuf>,
    disk_stamp: Option<files::DiskStamp>,
    folder: Option<FolderRecord>,
}

/// A save running on the worker thread.
pub(crate) struct ActiveSave {
    rx: mpsc::Receiver<SaveOutcome>,
    path: PathBuf,
    /// Course revision that was cloned for the worker.
    revision: u64,
    /// The work this save was part of (leaving, opening), resumed when it succeeds.
    pub(crate) then: Option<PendingAction>,
    rollback: Option<SaveRollback>,
}

struct SaveJob {
    kind: SaveKind,
    path: PathBuf,
    course: Course,
    media: Vec<(String, std::sync::Arc<[u8]>)>,
    folder: Option<FolderRecord>,
    config_dir: Option<PathBuf>,
    keep_versions: u32,
}

struct SaveOutcome {
    result: Result<(), String>,
    /// The folder record after the write, for a folder project.
    folder: Option<FolderRecord>,
    /// `false` only when a version copy was due and failed.
    version_kept: bool,
}

/// Copy the file about to be replaced into the version history. A failure is
/// logged and reported through the outcome but never stops the save.
fn keep_version(job: &SaveJob) -> bool {
    let Some(dir) = job.config_dir.as_deref() else {
        return true;
    };
    match versions::snapshot_before_save(dir, &job.path, job.keep_versions, &job.course.title) {
        Ok(_) => true,
        Err(e) => {
            eprintln!("Couldn't keep a version of {}: {e}", job.path.display());
            false
        }
    }
}

fn run_save_job(mut job: SaveJob) -> SaveOutcome {
    let mut version_kept = true;
    let mut folder = None;
    let result = match job.kind {
        SaveKind::Folder => {
            // A folder is kept in git, so there is no version history for it.
            let mut record = job.folder.take().unwrap_or_default();
            let result = files::save_folder_to_arc(&job.path, &job.course, &job.media, &mut record);
            folder = Some(record);
            result.map(|_| ())
        }
        SaveKind::Json => {
            version_kept = keep_version(&job);
            job.course
                .to_json()
                .map_err(|e| format!("Save failed: {e}"))
                .and_then(|json| {
                    coursecraft_format::write_sibling_checks(&job.path, &job.course)
                        .map_err(|e| format!("Failed to write file: {e}"))?;
                    files::write_atomic(&job.path, format!("{json}\n").as_bytes())
                        .map_err(|e| format!("Failed to write file: {e}"))
                })
        }
        SaveKind::Ccraft => {
            version_kept = keep_version(&job);
            files::save_to_arc(&job.path, &job.course, &job.media)
        }
        SaveKind::JsonNeedsSaveAs => Err("Save failed: this file type needs Save As.".to_owned()),
    };
    SaveOutcome {
        result,
        folder,
        version_kept,
    }
}

impl EditorApp {
    /// Whether a save is running; the "Saving…" dialog is shown meanwhile.
    pub(crate) fn is_saving(&self) -> bool {
        self.active_save.is_some()
    }

    /// Save to the project's path (or ask for one), then resume `then`.
    /// Returns `true` when a save started.
    pub(crate) fn begin_save(&mut self, then: Option<PendingAction>) -> bool {
        self.editor.flush_pending_edits();
        self.start_save(false, then, None)
    }

    /// Close the window once the running save succeeds. The close is never
    /// allowed to cut a save short.
    pub(crate) fn close_after_save(&mut self) {
        if let Some(active) = self.active_save.as_mut() {
            active.then = Some(PendingAction::CloseRequested);
        }
    }

    fn rollback_point(&self) -> SaveRollback {
        SaveRollback {
            path: self.project.path.clone(),
            disk_stamp: self.project.disk_stamp,
            folder: self.project.folder.clone(),
        }
    }

    fn apply_rollback(&mut self, rollback: SaveRollback) {
        self.project.path = rollback.path;
        self.project.disk_stamp = rollback.disk_stamp;
        self.project.folder = rollback.folder;
    }

    /// Start a save to the project's path. Unless `overwrite`, a file that
    /// changed on disk since it was opened or saved is not touched: the person
    /// is asked first, and the work Save was part of waits for the answer.
    /// When this returns `false` nothing was started, and `rollback` (if any)
    /// has been applied.
    pub(crate) fn start_save(
        &mut self,
        overwrite: bool,
        then: Option<PendingAction>,
        rollback: Option<SaveRollback>,
    ) -> bool {
        if self.active_save.is_some() {
            if let Some(rb) = rollback {
                self.apply_rollback(rb);
            }
            return false;
        }
        let Some(path) = self.project.path.clone() else {
            return self.begin_save_as(then, rollback);
        };
        if !overwrite && self.project.changed_on_disk() {
            self.conflict_prompt = Some(crate::desktop_app::ConflictPrompt {
                then: self.pending_action.take().or(then),
                files: self.project.changed_files(),
            });
            if let Some(rb) = rollback {
                self.apply_rollback(rb);
            }
            return false;
        }
        let media = self.editor.used_media();
        let kind = save_kind(&path, self.project.folder.is_some(), !media.is_empty());
        if kind == SaveKind::JsonNeedsSaveAs {
            self.editor.set_status(coursecraft_ui_egui::tl!(
                "Plain JSON files cannot store imported media; save as a .ccraft project instead."
            ));
            return self.begin_save_as(then, rollback);
        }
        self.bump_save_epoch();
        let job = SaveJob {
            kind,
            path: path.clone(),
            course: self.editor.session.course.clone(),
            media,
            folder: self.project.folder.clone(),
            config_dir: self.config_dir.clone(),
            keep_versions: self.prefs.versions_to_keep_clamped(),
        };
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("coursecraft-save".to_owned())
            .spawn(move || {
                let _ = tx.send(run_save_job(job));
            });
        if let Err(e) = spawned {
            self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                "Failed to start the save: {error}",
                &[("error", &e.to_string())],
            ));
            if let Some(rb) = rollback {
                self.apply_rollback(rb);
            }
            return false;
        }
        self.active_save = Some(ActiveSave {
            rx,
            path,
            revision: self.editor.session.revision,
            then,
            rollback,
        });
        true
    }

    /// Finish a running save when its thread has reported. Returns the work to
    /// resume when the save succeeded.
    pub(crate) fn poll_save(&mut self) -> Option<PendingAction> {
        let active = self.active_save.take()?;
        match active.rx.try_recv() {
            Ok(outcome) => self.finish_save(active, outcome).1,
            Err(mpsc::TryRecvError::Empty) => {
                self.active_save = Some(active);
                None
            }
            Err(mpsc::TryRecvError::Disconnected) => self.finish_save(active, lost_outcome()).1,
        }
    }

    /// Apply the result of a save: on success the project is clean at the cloned
    /// revision; on failure the target is rolled back and the error is shown.
    /// Returns whether it succeeded and the work to resume.
    fn finish_save(
        &mut self,
        active: ActiveSave,
        outcome: SaveOutcome,
    ) -> (bool, Option<PendingAction>) {
        if let Some(record) = outcome.folder {
            self.project.folder = Some(record);
        }
        let ActiveSave {
            path,
            revision,
            then,
            rollback,
            ..
        } = active;
        match outcome.result {
            Ok(()) => {
                self.project.saved_revision = revision;
                if !self.project.is_folder() {
                    self.project.record_disk_stamp();
                }
                let auto_path = autosave::autosave_path_for_project(Some(&path), Path::new(""));
                autosave::delete_autosave(&auto_path);
                if let Some(ref dir) = self.config_dir {
                    let untitled_path = autosave::autosave_path_for_project(None, dir);
                    autosave::delete_untitled_autosave(&untitled_path);
                    self.prefs.add_recent(&path);
                    let _ = prefs::save_prefs(dir, &self.prefs);
                }
                self.editor.set_recent(self.prefs.recent.clone());
                if outcome.version_kept {
                    self.editor.set_status(coursecraft_ui_egui::tl!("Saved"));
                } else {
                    self.editor.set_status(coursecraft_ui_egui::tl!(
                        "Couldn't keep a version of this file"
                    ));
                }
                (true, then)
            }
            Err(err) => {
                if let Some(rb) = rollback {
                    self.apply_rollback(rb);
                }
                self.error_modal = Some(err);
                // Back to the question the save was part of.
                self.pending_action = then;
                (false, None)
            }
        }
    }

    /// Save As a new file. Returns `true` when a save started.
    pub(crate) fn begin_save_as(
        &mut self,
        then: Option<PendingAction>,
        inherited: Option<SaveRollback>,
    ) -> bool {
        self.editor.flush_pending_edits();
        let title = self.editor.session.course.title.clone();
        let Some(path) = self.pick_save_file_path(&title) else {
            if let Some(rb) = inherited {
                self.apply_rollback(rb);
            }
            return false;
        };
        let rollback = inherited.unwrap_or_else(|| self.rollback_point());
        self.project.folder = None;
        self.project.path = Some(path);
        // A new path has no earlier stamp; the file dialog already confirmed
        // replacing a file that is there.
        self.project.disk_stamp = None;
        self.start_save(false, then, Some(rollback))
    }

    /// Save As a project folder (for git): a new folder named by the person.
    /// It must be new, empty, or an earlier project folder the dialog already
    /// confirmed replacing, so nothing else is ever written over.
    pub(crate) fn begin_save_as_folder(&mut self, then: Option<PendingAction>) -> bool {
        self.editor.flush_pending_edits();
        let title = self.editor.session.course.title.clone();
        let Some(path) = self.pick_save_folder_path(&title) else {
            return false;
        };
        let occupied = std::fs::read_dir(&path).is_ok_and(|mut e| e.next().is_some());
        if (path.exists() && !path.is_dir())
            || (occupied && !coursecraft_format::is_project_folder(&path))
        {
            self.error_modal = Some(format!(
                "{} already exists and is not an empty folder or a CourseCraft project folder. \
                 Choose a new name.",
                path.display()
            ));
            return false;
        }
        let rollback = self.rollback_point();
        self.project.path = Some(path);
        self.project.disk_stamp = None;
        self.project.folder = Some(FolderRecord::new());
        self.start_save(false, then, Some(rollback))
    }

    /// Wait for the running save and finish it (tests only; the app polls).
    #[cfg(test)]
    pub(crate) fn wait_for_save(&mut self) -> bool {
        let Some(active) = self.active_save.take() else {
            return true;
        };
        let outcome = active.rx.recv().unwrap_or_else(|_| lost_outcome());
        self.finish_save(active, outcome).0
    }

    /// Save and wait (tests only).
    #[cfg(test)]
    pub(crate) fn perform_save(&mut self) -> bool {
        self.begin_save(None) && self.wait_for_save()
    }

    /// Save, optionally overwriting a changed file, and wait (tests only).
    #[cfg(test)]
    pub(crate) fn save_project_file(&mut self, overwrite: bool) -> bool {
        self.editor.flush_pending_edits();
        self.start_save(overwrite, None, None) && self.wait_for_save()
    }

    /// Save As and wait (tests only).
    #[cfg(test)]
    pub(crate) fn perform_save_as(&mut self) -> bool {
        self.begin_save_as(None, None) && self.wait_for_save()
    }

    /// Save as a folder and wait (tests only).
    #[cfg(test)]
    pub(crate) fn perform_save_as_folder(&mut self) -> bool {
        self.begin_save_as_folder(None) && self.wait_for_save()
    }
}

/// The worker ended without a report, for example after a panic.
fn lost_outcome() -> SaveOutcome {
    SaveOutcome {
        result: Err(
            coursecraft_ui_egui::tl!("Save failed: the save stopped unexpectedly.").to_string(),
        ),
        folder: None,
        version_kept: true,
    }
}
