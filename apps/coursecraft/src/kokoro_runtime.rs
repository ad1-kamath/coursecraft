//! What the desktop app does for the Kokoro voice: where the files live, the
//! download worker, and the status handed to the Narration from Text window.
//! The download itself is in [`crate::kokoro_download`]; nothing starts unless
//! the author clicked Download.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError};

use coursecraft_ui_egui::{Editor, KokoroInstall, KokoroVoiceChoice};

use crate::kokoro_download::{
    self as dl, DownloadError, Fetch, Paths, Progress, SharedProgress, UreqFetch,
};

/// The folder under the app's config folder that holds downloaded voices.
pub const VOICES_FOLDER: &str = "voices";

struct Job {
    progress: SharedProgress,
    rx: Receiver<Result<(), DownloadError>>,
}

/// The Kokoro state of the app.
#[derive(Default)]
pub struct Runtime {
    paths: Option<Paths>,
    job: Option<Job>,
}

impl Runtime {
    /// Files go under `<config_dir>/voices/`. Without a config folder there is
    /// nowhere to keep them, and the voice is unavailable.
    #[must_use]
    pub fn new(config_dir: Option<&Path>) -> Self {
        Self {
            paths: config_dir.map(|dir| Paths::new(&dir.join(VOICES_FOLDER))),
            job: None,
        }
    }

    /// True while a download runs.
    #[must_use]
    pub fn is_downloading(&self) -> bool {
        self.job.is_some()
    }

    /// The folder to load the model from, when a complete install is in place.
    #[must_use]
    pub fn model_dir(&self) -> Option<PathBuf> {
        dl::installed_dir(self.paths.as_ref()?)
    }

    /// The install state and, when ready, the voices.
    #[must_use]
    pub fn status(&self) -> (KokoroInstall, Vec<KokoroVoiceChoice>) {
        if let Some(job) = &self.job {
            return (
                KokoroInstall::Downloading {
                    done: job.progress.done.load(Ordering::Relaxed),
                    total: dl::total_bytes(),
                },
                Vec::new(),
            );
        }
        if let Some(dir) = self.model_dir() {
            let voices = coursecraft_kokoro::offered_voices_in(&dir)
                .into_iter()
                .map(|v| KokoroVoiceChoice {
                    id: v.id,
                    label: v.label,
                    grade: v.grade,
                })
                .collect();
            return (KokoroInstall::Ready, voices);
        }
        let partial = self.paths.as_ref().map_or(0, dl::partial_bytes);
        (KokoroInstall::Missing { partial }, Vec::new())
    }

    /// Start downloading with the real network. Does nothing when a download
    /// already runs or there is no folder.
    pub fn start_download(&mut self, repaint: Arc<dyn Fn() + Send + Sync>) -> Result<(), String> {
        self.start_download_with(Arc::new(UreqFetch), repaint)
    }

    /// Start downloading with the given transport (tests use memory).
    pub fn start_download_with(
        &mut self,
        fetch: Arc<dyn Fetch>,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<(), String> {
        if self.job.is_some() {
            return Ok(());
        }
        let Some(paths) = self.paths.clone() else {
            return Err("There is no folder to keep the voice in.".to_string());
        };
        let progress: SharedProgress = Arc::new(Progress::default());
        let (tx, rx) = std::sync::mpsc::channel();
        let worker_progress = Arc::clone(&progress);
        std::thread::spawn(move || {
            let tick = Arc::clone(&repaint);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                dl::download(&paths, fetch.as_ref(), &worker_progress, &move || tick())
            }))
            .unwrap_or_else(|_| {
                Err(DownloadError::Failed(
                    "The download stopped unexpectedly. Try again.".to_string(),
                ))
            });
            let _ = tx.send(result);
            repaint();
        });
        self.job = Some(Job { progress, rx });
        Ok(())
    }

    /// Ask the running download to stop.
    pub fn cancel_download(&self) {
        if let Some(job) = &self.job {
            job.progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Delete the files. Refused while a download runs.
    ///
    /// # Errors
    /// A plain sentence.
    pub fn remove(&mut self) -> Result<(), String> {
        if self.job.is_some() {
            return Err("Wait for the download to stop first.".to_string());
        }
        crate::kokoro_speech::evict_cached_model();
        match &self.paths {
            Some(paths) => dl::remove(paths),
            None => Ok(()),
        }
    }

    /// Once a frame: move the bar, and finish a download that ended.
    pub fn poll(&mut self, editor: &mut Editor) {
        let Some(job) = self.job.take() else {
            return;
        };
        match job.rx.try_recv() {
            Err(TryRecvError::Empty) => {
                editor.set_kokoro_download_progress(
                    job.progress.done.load(Ordering::Relaxed),
                    dl::total_bytes(),
                );
                self.job = Some(job);
            }
            Ok(result) => self.finish(editor, result),
            Err(TryRecvError::Disconnected) => self.finish(
                editor,
                Err(DownloadError::Failed(
                    "The download stopped unexpectedly. Try again.".to_string(),
                )),
            ),
        }
    }

    fn finish(&self, editor: &mut Editor, result: Result<(), DownloadError>) {
        let (install, voices) = self.status();
        editor.set_kokoro_status(install, voices);
        match result {
            Ok(()) | Err(DownloadError::Cancelled) => editor.set_kokoro_error(None),
            Err(error) => editor.set_kokoro_error(Some(error.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_config_folder_the_voice_is_missing_and_cannot_start() {
        let mut runtime = Runtime::new(None);
        assert_eq!(runtime.status().0, KokoroInstall::Missing { partial: 0 });
        assert!(runtime.model_dir().is_none());
        assert!(runtime.start_download(Arc::new(|| {})).is_err());
        assert!(!runtime.is_downloading());
        assert!(runtime.remove().is_ok());
    }

    #[test]
    fn a_failed_download_reports_a_sentence_and_installs_nothing() {
        struct Nope;
        impl Fetch for Nope {
            fn open(&self, _: &str, _: u64) -> Result<dl::Opened, String> {
                Err("Couldn't reach the download server.".to_string())
            }
        }
        let dir = std::env::temp_dir().join(format!("cc-kokoro-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let mut runtime = Runtime::new(Some(&dir));
        runtime
            .start_download_with(Arc::new(Nope), Arc::new(|| {}))
            .expect("start");
        assert!(runtime.is_downloading());
        let mut editor = Editor::new(
            coursecraft_course::Course::from_json(
                &serde_json::json!({"schema_version":1,"id":"k","title":"K","scenes":[{"id":"sc","title":"S","slides":[{"id":"s","title":"One","objects":[]}]}]}).to_string(),
            )
            .expect("course"),
        );
        for _ in 0..200 {
            runtime.poll(&mut editor);
            if !runtime.is_downloading() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!runtime.is_downloading());
        assert!(editor.ui.kokoro.error.is_some());
        assert_eq!(
            editor.ui.kokoro.install,
            KokoroInstall::Missing { partial: 0 }
        );
        assert!(runtime.model_dir().is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The real thing, by hand: a real download into `COURSECRAFT_KOKORO_LIVE`
    /// (an empty folder), stopped part way and resumed, then a real narration.
    /// Run with `cargo test --release -p coursecraft -- --ignored --nocapture live_`.
    #[test]
    #[ignore = "downloads about 330 MB from huggingface.co"]
    fn live_download_resume_and_speak() {
        let Ok(root) = std::env::var("COURSECRAFT_KOKORO_LIVE") else {
            return;
        };
        let root = PathBuf::from(root);
        let paths = Paths::new(&root);
        let _ = dl::remove(&paths);
        std::fs::create_dir_all(&root).expect("root");
        // Round 1: cancel after about 50 MB.
        let progress = Arc::new(Progress::default());
        let watcher = Arc::clone(&progress);
        let stopper = std::thread::spawn(move || {
            while watcher.done.load(Ordering::Relaxed) < 50_000_000 {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            watcher.cancel.store(true, Ordering::Relaxed);
        });
        let started = std::time::Instant::now();
        let first = dl::download(&paths, &UreqFetch, &progress, &|| {});
        stopper.join().expect("stopper");
        assert_eq!(first, Err(DownloadError::Cancelled));
        let kept = dl::partial_bytes(&paths);
        println!("cancelled after {kept} bytes in {:?}", started.elapsed());
        assert!(kept >= 50_000_000);
        assert!(dl::installed_dir(&paths).is_none());
        // Round 2: resume to the end.
        let second = Progress::default();
        dl::download(&paths, &UreqFetch, &second, &|| {}).expect("resume and finish");
        println!("finished in {:?}", started.elapsed());
        let dir = dl::installed_dir(&paths).expect("installed");
        for file in dl::FILES {
            assert_eq!(
                dl::sha256_file(&dir.join(file.path)).expect("hash"),
                file.sha256
            );
        }
        // Narrate from the installed copy.
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let wav = crate::kokoro_speech::synthesize_wav(
            &dir,
            "Welcome to this course. In this lesson, you will learn how to complete the safety checklist before every shift.",
            "af_bella",
            1.0,
            &cancel,
            &mut |done, total| println!("part {done} of {total}"),
        )
        .expect("narration");
        println!("wav bytes: {}", wav.len());
        assert!(wav.len() > 100_000);
        std::fs::write(root.join("live-narration.wav"), wav).expect("write");
    }
}
