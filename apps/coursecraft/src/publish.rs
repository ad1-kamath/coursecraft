//! Publishing from the editor: no egui, so the package logic stays testable.

use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::Arc;

use coursecraft_course::Course;
#[cfg(not(target_arch = "wasm32"))]
use coursecraft_course::{FontFace, FontStyle};
#[cfg(not(target_arch = "wasm32"))]
use coursecraft_publish::{
    CachedTranscoder, PublishCoveringFont, PublishCoveringLookup, PublishFontLookup,
    PublishFontProvider, default_cache_dir, write_package_file,
};
use coursecraft_publish::{
    FontWarning, MediaTranscoder, PackageFile, PackageInput, PackageStandard, PublishError,
    PublishProgress, WebFolderFiles, auto_embed_fonts_with_media,
    build_package_standard_with_folders, zip_package,
};
use coursecraft_scorm::Standard;
use coursecraft_ui_egui::PublishStandard;
#[cfg(not(target_arch = "wasm32"))]
use coursecraft_ui_egui::coursecraft_media::{
    FontFileStyle,
    system_fonts::{SystemFontFace, SystemFontIndex},
};
use coursecraft_xapi::Flavor;

/// Everything a background publish needs. It owns the course and media, so a
/// publish never borrows the live session while the window keeps drawing.
#[cfg(not(target_arch = "wasm32"))]
pub struct PublishJob {
    pub course: Course,
    pub media: Vec<(String, Arc<[u8]>)>,
    pub standard: PackageStandard,
    pub player: Vec<PackageFile>,
    pub out: PathBuf,
}

/// The written file, its size in bytes, and any auto-embedded font details.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishOutcome {
    pub path: PathBuf,
    pub bytes: u64,
    pub embedded_fonts: Vec<String>,
    pub font_warnings: Vec<coursecraft_publish::FontWarning>,
    pub pending_save_fonts: Vec<(FontFace, Arc<[u8]>)>,
}

/// Map the UI's small standard enum onto the publishing crate's type.
#[must_use]
pub fn package_standard(standard: PublishStandard) -> PackageStandard {
    match standard {
        PublishStandard::Scorm12 => PackageStandard::Scorm(Standard::Scorm12),
        PublishStandard::Scorm2004 => PackageStandard::Scorm(Standard::Scorm2004),
        PublishStandard::Cmi5 => PackageStandard::Xapi(Flavor::Cmi5),
        PublishStandard::Xapi => PackageStandard::Xapi(Flavor::Xapi),
        PublishStandard::Lti => PackageStandard::Lti,
        PublishStandard::Review => PackageStandard::Review,
        PublishStandard::Web => PackageStandard::Web,
        PublishStandard::Cartridge => PackageStandard::Cartridge,
    }
}

/// Build the package files using shared `Arc<[u8]>` media buffers without
/// copying media bytes, and compact published `course.json`. The font step runs
/// with the course's own fonts only: a browser gives no access to installed
/// ones. What it could not cover is returned beside the files.
///
/// # Errors
/// Returns a plain sentence naming the object and file when media is missing,
/// or describing another package problem.
pub(crate) fn package_files_from(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
    standard: PackageStandard,
    player: &[PackageFile],
) -> Result<(Vec<PackageFile>, Vec<FontWarning>), String> {
    let auto = auto_embed_fonts_with_media(course, media, None);
    let mut media = media.to_vec();
    media.extend(
        auto.fallback_files
            .into_iter()
            .map(|(face, bytes)| (face.src, Arc::from(bytes))),
    );
    let files = with_package_input(
        &auto.course,
        &media,
        player,
        None,
        None,
        None,
        |input, folder| build_package_standard_with_folders(input, standard, folder),
    )?
    .map_err(readable_error)?;
    Ok((files, auto.warning_details))
}

/// Hand `f` the package input for `course` and its media, with an optional transcoder,
/// progress callback and cancel flag.
fn with_package_input<R>(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
    player: &[PackageFile],
    transcoder: Option<&dyn MediaTranscoder>,
    progress: Option<&dyn Fn(&PublishProgress)>,
    cancel: Option<&dyn Fn() -> bool>,
    f: impl FnOnce(&PackageInput<'_>, &WebFolderFiles<'_>) -> R,
) -> Result<R, String> {
    let course_json = course
        .to_json_compact()
        .map_err(|e| format!("Couldn't prepare the course for publishing: {e}"))?;

    let media_map: HashMap<&str, &Arc<[u8]>> = media
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes))
        .collect();
    let resolve = |src: &str| media_map.get(src).map(|bytes| Arc::clone(bytes));
    let folder = |path: &str| {
        let prefix = format!("{path}/");
        let files: Vec<(String, Arc<[u8]>)> = media
            .iter()
            .filter(|(name, _)| name.starts_with(&prefix))
            .map(|(name, bytes)| (name.clone(), Arc::clone(bytes)))
            .collect();
        (!files.is_empty()).then_some(files)
    };

    let input = PackageInput {
        course,
        course_json: &course_json,
        player_files: player,
        media: &resolve,
        transcoder,
        progress,
        cancel,
    };
    Ok(f(&input, &folder))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn package_files(job: &PublishJob) -> Result<Vec<PackageFile>, String> {
    package_files_from(&job.course, &job.media, job.standard, &job.player).map(|(files, _)| files)
}

/// Build a published package zip in memory (used by the web editor).
///
/// # Errors
/// Returns a plain sentence an author can act on.
pub fn run_publish_bytes(
    course: &Course,
    media: &[(String, Arc<[u8]>)],
    standard: PackageStandard,
    player: &[PackageFile],
) -> Result<Vec<u8>, String> {
    let (files, _) = package_files_from(course, media, standard, player)?;
    zip_package(&files).map_err(|e| format!("Couldn't create the zip file: {e}"))
}

#[cfg(not(target_arch = "wasm32"))]
struct DesktopFontProvider<'a>(&'a SystemFontIndex);

#[cfg(not(target_arch = "wasm32"))]
impl PublishFontProvider for DesktopFontProvider<'_> {
    fn lookup_font(&self, family: &str, style: FontStyle) -> PublishFontLookup {
        let media_style = match style {
            FontStyle::Regular => FontFileStyle::Regular,
            FontStyle::Bold => FontFileStyle::Bold,
            FontStyle::Italic => FontFileStyle::Italic,
            FontStyle::BoldItalic => FontFileStyle::BoldItalic,
        };
        let Some((_, face)) = self.0.resolve_face(family, media_style) else {
            return PublishFontLookup::Missing;
        };
        found_face(self.0, face)
    }

    fn lookup_font_weighted(&self, family: &str, weight: u16, italic: bool) -> PublishFontLookup {
        let Some((_, face)) = self.0.resolve_weighted(family, weight, italic) else {
            return PublishFontLookup::Missing;
        };
        found_face(self.0, face)
    }

    fn lookup_covering(&self, ch: char, prefer: Option<&str>) -> PublishCoveringLookup {
        self.lookup_covering_weighted(ch, prefer, 400, false)
    }

    fn lookup_covering_weighted(
        &self,
        ch: char,
        prefer: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> PublishCoveringLookup {
        let Some((family, face)) = self.0.covering_face_styled(ch, prefer, weight, italic) else {
            return PublishCoveringLookup::Missing;
        };
        found_covering_face(self.0, family, face)
    }

    fn lookup_covering_all_weighted(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> PublishCoveringLookup {
        self.lookup_covering_all_weighted_for_lang(chars, prefer, None, weight, italic)
    }

    fn lookup_covering_all_weighted_for_lang(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        lang: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> PublishCoveringLookup {
        let Some((family, face)) = self
            .0
            .face_covering_chars_styled_with_lang(chars, prefer, lang, weight, italic)
        else {
            return PublishCoveringLookup::Missing;
        };
        found_covering_face(self.0, family, face)
    }
}

/// The publish covering lookup result for one installed face.
#[cfg(not(target_arch = "wasm32"))]
fn found_covering_face(
    index: &SystemFontIndex,
    family: &coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontFamily,
    face: &SystemFontFace,
) -> PublishCoveringLookup {
    if face.embedding_restricted {
        return PublishCoveringLookup::Restricted {
            family: family.name.clone(),
        };
    }
    let Some(bytes) = index.load_face_bytes(face) else {
        return PublishCoveringLookup::Unreadable {
            family: family.name.clone(),
        };
    };
    let style = match face.style {
        FontFileStyle::Regular => FontStyle::Regular,
        FontFileStyle::Bold => FontStyle::Bold,
        FontFileStyle::Italic => FontStyle::Italic,
        FontFileStyle::BoldItalic => FontStyle::BoldItalic,
    };
    let extension = if bytes.starts_with(b"OTTO") {
        "otf"
    } else if bytes.starts_with(b"ttcf") {
        "ttc"
    } else {
        "ttf"
    };
    PublishCoveringLookup::Found(PublishCoveringFont {
        family: family.name.clone(),
        style,
        weight: Some(face.weight),
        bytes,
        extension,
        face_index: face.face_index,
    })
}

/// The publish lookup result for one installed face.
#[cfg(not(target_arch = "wasm32"))]
fn found_face(index: &SystemFontIndex, face: &SystemFontFace) -> PublishFontLookup {
    if face.embedding_restricted {
        return PublishFontLookup::Restricted;
    }
    let Some(bytes) = index.load_face_bytes(face) else {
        return PublishFontLookup::Unreadable;
    };
    let actual_style = match face.style {
        FontFileStyle::Regular => FontStyle::Regular,
        FontFileStyle::Bold => FontStyle::Bold,
        FontFileStyle::Italic => FontStyle::Italic,
        FontFileStyle::BoldItalic => FontStyle::BoldItalic,
    };
    let extension = if bytes.starts_with(b"OTTO") {
        "otf"
    } else if bytes.starts_with(b"ttcf") {
        "ttc"
    } else {
        "ttf"
    };
    PublishFontLookup::Found {
        style: actual_style,
        weight: Some(face.weight),
        bytes: bytes.to_vec(),
        extension,
    }
}

/// Build the package and write it to the job's output path atomically.
///
/// # Errors
/// Returns a plain sentence an author can act on.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_publish_job(job: PublishJob) -> Result<PublishOutcome, String> {
    run_publish_job_with_fonts(job, None)
}

/// Build the package with optional system font auto-embedding and write it atomically.
///
/// # Errors
/// Returns a plain sentence an author can act on.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_publish_job_with_fonts(
    job: PublishJob,
    font_index: Option<&SystemFontIndex>,
) -> Result<PublishOutcome, String> {
    run_publish_job_with_progress(job, font_index, &|_| {}, &|| false)
}

#[cfg(not(target_arch = "wasm32"))]
fn native_transcoder(cache_dir: Option<PathBuf>) -> CachedTranscoder {
    CachedTranscoder::new(
        cache_dir.unwrap_or_else(|| std::env::temp_dir().join("coursecraft-transcode")),
    )
}

/// [`run_publish_job_with_fonts`] reporting progress and polling `cancel`. Media is re-encoded
/// at the course's output quality, video included, through the user cache
/// (`<cache>/coursecraft/transcode`). The zip goes to a temporary file renamed into place, so a
/// failed or cancelled publish leaves nothing at `job.out`. Runs on the calling thread: the
/// editor calls it from its publish worker thread.
///
/// # Errors
/// Returns a plain sentence an author can act on.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_publish_job_with_progress(
    mut job: PublishJob,
    font_index: Option<&SystemFontIndex>,
    progress: &dyn Fn(&PublishProgress),
    cancel: &dyn Fn() -> bool,
) -> Result<PublishOutcome, String> {
    let provider = font_index.map(DesktopFontProvider);
    let auto = auto_embed_fonts_with_media(
        &job.course,
        &job.media,
        provider.as_ref().map(|p| p as &dyn PublishFontProvider),
    );
    let mut pending_save_fonts = Vec::with_capacity(auto.embedded_files.len());
    job.course = auto.course;
    for (face, bytes) in auto.embedded_files {
        let arc: Arc<[u8]> = Arc::from(bytes);
        if !job.media.iter().any(|(name, _)| name == &face.src) {
            job.media.push((face.src.clone(), Arc::clone(&arc)));
        }
        pending_save_fonts.push((face, arc));
    }
    // Fallback subsets ship in the package (they are registered in the
    // published course) but are never offered to save into the project.
    for (face, bytes) in auto.fallback_files {
        if !job.media.iter().any(|(name, _)| name == &face.src) {
            job.media.push((face.src.clone(), Arc::from(bytes)));
        }
    }

    let cached = native_transcoder(default_cache_dir());
    let transcoder: Option<&dyn MediaTranscoder> = Some(&cached);
    let (_, bytes) = with_package_input(
        &job.course,
        &job.media,
        &job.player,
        transcoder,
        Some(progress),
        Some(cancel),
        |input, folder| write_package_file(input, job.standard, folder, &job.out),
    )?
    .map_err(|e| match e {
        PublishError::Zip(e) => format!("Couldn't write {}: {e}", job.out.display()),
        other => readable_error(other),
    })?;

    Ok(PublishOutcome {
        path: job.out,
        bytes,
        embedded_fonts: auto.embedded_families,
        font_warnings: auto.warning_details,
        pending_save_fonts,
    })
}

/// How a background publish ended.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub(crate) enum PublishFinish {
    /// The package was written.
    Done(PublishOutcome),
    /// The publish failed; a plain sentence for the author.
    Failed(String),
    /// The author cancelled; nothing was written.
    Cancelled,
}

/// Fewest milliseconds between two repaint requests from the worker (about 20 a second).
#[cfg(not(target_arch = "wasm32"))]
const PROGRESS_REPAINT_MS: u64 = 50;

/// A publish running on its own thread: its result, its latest progress and its cancel flag.
/// The UI thread polls it each frame and never waits on it.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct PublishWorker {
    rx: std::sync::mpsc::Receiver<PublishFinish>,
    progress: Arc<std::sync::Mutex<Option<PublishProgress>>>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

#[cfg(not(target_arch = "wasm32"))]
impl PublishWorker {
    /// Start `job` on a worker thread. `repaint` is called (at most about 20 times a second)
    /// when there is new progress, and once when the job ends.
    pub(crate) fn spawn(
        job: PublishJob,
        font_index: Option<Arc<SystemFontIndex>>,
        repaint: impl Fn() + Send + 'static,
    ) -> Self {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (tx, rx) = std::sync::mpsc::channel();
        let progress = Arc::new(std::sync::Mutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_progress = Arc::clone(&progress);
        let worker_cancel = Arc::clone(&cancel);
        let spawned = std::thread::Builder::new()
            .name("coursecraft-publish".to_owned())
            .spawn(move || {
                let last_repaint = std::cell::Cell::new(None::<std::time::Instant>);
                let on_progress = |report: &PublishProgress| {
                    if let Ok(mut slot) = worker_progress.lock() {
                        *slot = Some(report.clone());
                    }
                    let now = std::time::Instant::now();
                    let due = last_repaint.get().is_none_or(|last| {
                        now.duration_since(last)
                            >= std::time::Duration::from_millis(PROGRESS_REPAINT_MS)
                    });
                    if due {
                        last_repaint.set(Some(now));
                        repaint();
                    }
                };
                let is_cancelled = || worker_cancel.load(Ordering::Relaxed);
                let result = run_publish_job_with_progress(
                    job,
                    font_index.as_deref(),
                    &on_progress,
                    &is_cancelled,
                );
                let finish = match result {
                    Ok(outcome) => PublishFinish::Done(outcome),
                    // Only a cancel the job itself reported; a real error raised after the
                    // author pressed Cancel still shows as an error.
                    Err(message) if message == CANCELLED_MESSAGE => PublishFinish::Cancelled,
                    Err(message) => PublishFinish::Failed(message),
                };
                let _ = tx.send(finish);
                repaint();
            });
        // If the thread could not start, `tx` is gone and `try_finish` reports the failure.
        drop(spawned);
        Self {
            rx,
            progress,
            cancel,
        }
    }

    /// Ask the job to stop at its next check (between files, or between video frames).
    pub(crate) fn cancel(&self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// The latest progress report, if any.
    pub(crate) fn latest_progress(&self) -> Option<PublishProgress> {
        self.progress.lock().ok().and_then(|slot| slot.clone())
    }

    /// The result once the job has ended; `None` while it runs.
    pub(crate) fn try_finish(&self) -> Option<PublishFinish> {
        match self.rx.try_recv() {
            Ok(finish) => Some(finish),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(PublishFinish::Failed(
                "Publishing stopped unexpectedly. Try again.".to_string(),
            )),
        }
    }
}

/// The editor's view of one progress report.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub(crate) fn progress_info(report: &PublishProgress) -> coursecraft_ui_egui::PublishProgressInfo {
    use coursecraft_publish::PublishPhase;
    use coursecraft_ui_egui::PublishStep;
    let step = match report.phase {
        PublishPhase::Collecting => PublishStep::Preparing,
        PublishPhase::Transcoding => PublishStep::Encoding,
        PublishPhase::Writing | PublishPhase::Done => PublishStep::Writing,
    };
    coursecraft_ui_egui::PublishProgressInfo {
        fraction: report.fraction,
        step,
        done_files: report.done_files,
        total_files: report.total_files,
        current: report.current.clone(),
    }
}

/// The message a cancelled publish returns, which the worker tells apart from real errors.
const CANCELLED_MESSAGE: &str = "Publishing was cancelled.";

fn readable_error(error: PublishError) -> String {
    match error {
        PublishError::MissingMedia { object, src } => format!(
            "Couldn't find the media file '{src}' used by object {object}. It may have been moved or deleted."
        ),
        PublishError::MissingIndexHtml => {
            "The bundled player is missing its index.html. Run `cargo xtask build-player` and rebuild the editor.".to_string()
        }
        PublishError::OtherPlayer => {
            "The web player in this program is from another version, so the course may not open. Run `cargo xtask build-player`, then build the editor again.".to_string()
        }
        PublishError::UnsafePath { object, src } => format!(
            "The path '{src}' used by object {object} can't be included in a published package."
        ),
        PublishError::Cancelled => CANCELLED_MESSAGE.to_string(),
        PublishError::CutEncode { src, slide, reason } => {
            coursecraft_ui_egui::i18n::translate_with(
                "Couldn't remove the cut parts from '{src}' on {slide}: {reason}. Remove the cuts from that clip or replace its file, then publish again.",
                &[
                    ("src", &coursecraft_ui_egui::i18n::ltr(&src)),
                    ("slide", &slide),
                    ("reason", &reason),
                ],
            )
        }
        other => format!("Couldn't build the package: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_engine::Session;

    #[test]
    fn m109_s5_cut_error_names_the_clip_the_slide_and_what_to_do() {
        let message = readable_error(PublishError::CutEncode {
            src: "clip.mp4".to_owned(),
            slide: "slide 2, 'Welcome'".to_owned(),
            reason: "the encoder could not decode it".to_owned(),
        });
        assert!(message.contains("clip.mp4"), "{message}");
        assert!(message.contains("slide 2, 'Welcome'"), "{message}");
        assert!(
            message.contains("the encoder could not decode it"),
            "{message}"
        );
        assert!(
            message.contains("Remove the cuts from that clip"),
            "{message}"
        );
        assert!(message.contains("publish again"), "{message}");

        // With an RTL slide title, `translate_with` preserves the `ltr`
        // isolate around `src`, proving the message routes through i18n.
        let rtl_message = readable_error(PublishError::CutEncode {
            src: "clip.mp4".to_owned(),
            slide: "slide 2, 'مرحبا'".to_owned(),
            reason: "the encoder could not decode it".to_owned(),
        });
        assert!(
            rtl_message.contains(&coursecraft_ui_egui::i18n::ltr("clip.mp4")),
            "expected ltr-isolated clip name through i18n: {rtl_message}"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn m109_s5_native_transcoder_falls_back_to_temp_cache_when_default_is_none() {
        let transcoder = native_transcoder(None);
        assert_eq!(
            transcoder.cache_dir(),
            std::env::temp_dir().join("coursecraft-transcode")
        );
    }

    #[test]
    fn run_publish_bytes_builds_valid_scorm12_zip_in_memory() {
        let course = Session::blank("Web Publish Test").course;
        let player = vec![PackageFile {
            path: "index.html".to_string(),
            bytes: Arc::from(b"<!doctype html><html></html>".as_slice()),
        }];
        let (files, font_warnings) = package_files_from(
            &course,
            &[],
            PackageStandard::Scorm(Standard::Scorm12),
            &player,
        )
        .expect("package files succeed");
        let names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert!(names.contains(&"imsmanifest.xml"));
        assert!(names.contains(&"course.json"));
        assert!(names.contains(&"index.html"));
        assert!(
            !font_warnings
                .iter()
                .any(|w| matches!(w, FontWarning::UncoveredLabels(_))),
            "{font_warnings:?}"
        );

        let zip_bytes = run_publish_bytes(
            &course,
            &[],
            PackageStandard::Scorm(Standard::Scorm12),
            &player,
        )
        .expect("in-memory publish succeeds");
        assert!(zip_bytes.starts_with(b"PK\x03\x04"));
        assert!(!zip_bytes.is_empty());
    }

    #[test]
    fn the_web_path_publishes_labels_no_font_draws_in_english() {
        let mut course = Session::blank("Web labels").course;
        course.language = Some("ja".into());
        let player = vec![PackageFile {
            path: "index.html".to_string(),
            bytes: Arc::from(b"<!doctype html><html></html>".as_slice()),
        }];
        let (files, warnings) =
            package_files_from(&course, &[], PackageStandard::Web, &player).expect("package files");
        assert!(
            warnings.contains(&FontWarning::UncoveredLabels("ja".into())),
            "{warnings:?}"
        );
        let json = files
            .iter()
            .find(|f| f.path == "course.json")
            .expect("json");
        let published = Course::from_json(std::str::from_utf8(&json.bytes).expect("utf-8"))
            .expect("published course");
        assert_eq!(published.chrome_string("submit"), "Submit");
        assert!(published.strings.is_empty());
        assert_ne!(
            course.chrome_string("submit"),
            "Submit",
            "saved course unchanged"
        );
    }

    fn worker_job(name: &str) -> PublishJob {
        let dir =
            std::env::temp_dir().join(format!("cc_publish_worker_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        PublishJob {
            course: Session::blank("Worker Test").course,
            media: Vec::new(),
            standard: PackageStandard::Scorm(Standard::Scorm12),
            player: vec![PackageFile {
                path: "index.html".to_string(),
                bytes: Arc::from(b"<!doctype html><html></html>".as_slice()),
            }],
            out: dir.join("course.zip"),
        }
    }

    fn wait(worker: &PublishWorker) -> PublishFinish {
        for _ in 0..2_000 {
            if let Some(finish) = worker.try_finish() {
                return finish;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("publish worker did not finish");
    }

    #[test]
    fn publish_worker_reports_progress_and_writes_the_package() {
        let job = worker_job("ok");
        let out = job.out.clone();
        let repaints = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&repaints);
        let worker = PublishWorker::spawn(job, None, move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        let PublishFinish::Done(outcome) = wait(&worker) else {
            panic!("publish should succeed");
        };
        assert_eq!(outcome.path, out);
        assert!(out.is_file());
        let last = worker.latest_progress().expect("progress reported");
        assert!((last.fraction - 1.0).abs() < f32::EPSILON);
        let info = progress_info(&last);
        assert_eq!(info.step, coursecraft_ui_egui::PublishStep::Writing);
        assert!(repaints.load(std::sync::atomic::Ordering::Relaxed) >= 1);
        let _ = std::fs::remove_dir_all(out.parent().expect("parent"));
    }

    #[test]
    fn publish_worker_cancel_reports_cancelled_and_leaves_no_file() {
        let job = worker_job("cancel");
        let out = job.out.clone();
        // Hold the worker before it starts: cancel is raised before its first check.
        let gate = Arc::new(std::sync::Barrier::new(2));
        let worker_gate = Arc::clone(&gate);
        let first = std::sync::atomic::AtomicBool::new(true);
        let worker = PublishWorker::spawn(job, None, move || {
            if first.swap(false, std::sync::atomic::Ordering::Relaxed) {
                worker_gate.wait();
            }
        });
        worker.cancel();
        gate.wait();
        let finish = wait(&worker);
        assert!(
            matches!(finish, PublishFinish::Cancelled),
            "expected Cancelled, got {finish:?}"
        );
        assert!(!out.exists(), "a cancelled publish leaves no file");
        let _ = std::fs::remove_dir_all(out.parent().expect("parent"));
    }
}
