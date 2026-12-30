//! Desktop transcription runtime (desktop only): the model download worker,
//! the background transcription worker with progress and Cancel, and the
//! short-lived warm model cache. Nothing here runs until the author clicks
//! Download or Transcribe. Model files live under
//! `<config_dir>/models/<model-id>/` and are fetched through
//! [`coursecraft_transcribe::download`]; this module supplies only the HTTP
//! transport and the thread plumbing.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{Duration, Instant};

use coursecraft_course::Transcript;
use coursecraft_transcribe::download::{self, DownloadError, Fetch, Opened, Progress};
use coursecraft_transcribe::registry::{MODELS, ModelFamily, ModelId, ModelRole, ModelSpec};
use coursecraft_transcribe::{ForcedAligner, Transcriber};
use coursecraft_ui_egui::Editor;
use coursecraft_ui_egui::transcription::{TranscribeModelInfo, TranscribeModelInstall};

/// The folder under the app's config folder that holds downloaded models.
pub const MODELS_FOLDER: &str = "models";

/// How long an idle loaded model stays warm in memory before eviction.
const IDLE_TTL: Duration = Duration::from_secs(300);

/// How long a loaded model stays warm: zero on machines with 8 GB or less
/// of memory, so their model is unloaded as soon as its job ends (step
/// s12); the five-minute idle rule everywhere else.
fn idle_ttl(low_memory: bool) -> Duration {
    if low_memory { Duration::ZERO } else { IDLE_TTL }
}

/// The real network: `ureq` with rustls, mirroring the Kokoro download.
pub struct UreqFetch;

impl Fetch for UreqFetch {
    fn open(&self, url: &str, offset: u64) -> Result<Opened, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_recv_body(Some(Duration::from_secs(60)))
            .user_agent("CourseCraft")
            .build()
            .into();
        let mut request = agent.get(url);
        if offset > 0 {
            request = request.header("Range", format!("bytes={offset}-"));
        }
        let response = request.call().map_err(|_| network_error())?;
        let status = response.status().as_u16();
        match status {
            200 => Ok(Opened {
                reader: Box::new(response.into_body().into_reader()),
                resumed: false,
                complete: false,
            }),
            206 => {
                let start = response
                    .headers()
                    .get("content-range")
                    .and_then(|v| v.to_str().ok())
                    .and_then(download::parse_content_range_start);
                Ok(Opened {
                    reader: Box::new(response.into_body().into_reader()),
                    resumed: start == Some(offset),
                    complete: false,
                })
            }
            416 => Ok(Opened {
                reader: Box::new(std::io::empty()),
                resumed: false,
                complete: true,
            }),
            _ => Err(format!(
                "The download server answered with an error ({status}). Try again later."
            )),
        }
    }
}

fn network_error() -> String {
    "Couldn't reach the download server. Check your internet connection and try again.".to_string()
}

struct WarmEntry<T> {
    use_metal: bool,
    dir: PathBuf,
    value: Arc<T>,
    last_used: Instant,
}

struct WarmCache<T>(Option<WarmEntry<T>>);

impl<T> WarmCache<T> {
    const fn new() -> Self {
        Self(None)
    }

    fn get(&mut self, dir: &Path, now: Instant) -> Option<Arc<T>> {
        let entry = self.0.as_mut()?;
        if entry.dir == dir {
            entry.last_used = now;
            Some(Arc::clone(&entry.value))
        } else {
            None
        }
    }

    fn get_or_evict(&mut self, dir: &Path, use_metal: bool, now: Instant) -> Option<Arc<T>> {
        if self
            .0
            .as_ref()
            .is_some_and(|entry| entry.use_metal != use_metal)
        {
            self.evict();
        }
        let hit = self.get(dir, now);
        if hit.is_none() {
            self.0 = None;
        }
        hit
    }

    fn put(&mut self, dir: PathBuf, use_metal: bool, value: Arc<T>, now: Instant) {
        self.0 = Some(WarmEntry {
            use_metal,
            dir,
            value,
            last_used: now,
        });
    }

    fn evict_if_idle(&mut self, now: Instant, ttl: Duration) -> Option<Duration> {
        let entry = self.0.as_ref()?;
        let elapsed = now.saturating_duration_since(entry.last_used);
        if elapsed >= ttl {
            self.0 = None;
            None
        } else {
            Some(ttl.saturating_sub(elapsed))
        }
    }

    fn evict_dir(&mut self, dir: &Path) {
        if self.0.as_ref().is_some_and(|entry| entry.dir == dir) {
            self.0 = None;
        }
    }

    fn touch(&mut self, dir: &Path, now: Instant) {
        if let Some(entry) = self.0.as_mut()
            && entry.dir == dir
        {
            entry.last_used = now;
        }
    }

    fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    fn evict(&mut self) {
        self.0 = None;
    }
}

/// At most one loaded transcriber and one loaded word-timing helper, each
/// evicted after five idle minutes (at once on low-memory machines).
struct WarmPair {
    transcriber: WarmCache<Box<dyn Transcriber>>,
    aligner: WarmCache<Box<dyn ForcedAligner>>,
}

impl WarmPair {
    fn new() -> Self {
        Self {
            transcriber: WarmCache::new(),
            aligner: WarmCache::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.transcriber.is_empty() && self.aligner.is_empty()
    }

    fn evict_if_idle_with(
        &mut self,
        now: Instant,
        ttl: impl FnOnce() -> Duration,
    ) -> Option<Duration> {
        if self.is_empty() {
            return None;
        }
        self.evict_if_idle(now, ttl())
    }

    fn evict_if_idle(&mut self, now: Instant, ttl: Duration) -> Option<Duration> {
        let transcriber = self.transcriber.evict_if_idle(now, ttl);
        let aligner = self.aligner.evict_if_idle(now, ttl);
        match (transcriber, aligner) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    fn evict_for_dir(&mut self, dir: &Path) {
        self.transcriber.evict_dir(dir);
        self.aligner.evict_dir(dir);
    }
}

struct DownloadJob {
    model_id: String,
    ids: Vec<String>,
    total: u64,
    progress: Arc<Progress>,
    rx: std::sync::mpsc::Receiver<Result<(), DownloadError>>,
}

struct TranscribeJob {
    slide: String,
    object: String,
    media_src: String,
    model_id: String,
    uses_aligner: bool,
    course_epoch: u64,
    cancel: Arc<AtomicBool>,
    progress: Arc<[AtomicUsize; 2]>,
    rx: std::sync::mpsc::Receiver<Result<Transcript, String>>,
}

/// The work of one transcription run, behind a closure so tests can supply a
/// fake run on a real background thread.
pub(crate) type TranscribeWork = Arc<
    dyn Fn(&[u8], &AtomicBool, &mut dyn FnMut(usize, usize)) -> Result<Transcript, String>
        + Send
        + Sync,
>;

/// The desktop app's transcription state: where models live, the running
/// download and transcription jobs, and the warm model cache.
pub struct TranscribeRuntime {
    models_root: Option<PathBuf>,
    download_job: Option<DownloadJob>,
    transcribe_job: Option<TranscribeJob>,
    warm: Arc<Mutex<WarmPair>>,
    /// True when the author forced speech models onto the CPU. Read when a
    /// model is loaded (and when a transcription starts), never cached in
    /// the warm entries themselves: changing it evicts the warm models.
    force_cpu_speech: Arc<AtomicBool>,
}

impl TranscribeRuntime {
    /// Models go under `<config_dir>/models/`. Without a config folder there
    /// is nowhere to keep them, and downloads are unavailable.
    #[must_use]
    pub fn new(config_dir: Option<&Path>) -> Self {
        Self {
            models_root: config_dir.map(|dir| dir.join(MODELS_FOLDER)),
            download_job: None,
            transcribe_job: None,
            warm: Arc::new(Mutex::new(WarmPair::new())),
            force_cpu_speech: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Force offline speech models onto the CPU (or back to automatic).
    /// Warm models loaded on the other device are evicted, so the next
    /// transcription loads its model with the new setting.
    pub fn set_force_cpu_speech(&self, force_cpu: bool) {
        let was = self.force_cpu_speech.swap(force_cpu, Ordering::Relaxed);
        if was != force_cpu {
            let mut warm = self.warm.lock().unwrap_or_else(|p| p.into_inner());
            warm.transcriber.evict();
            warm.aligner.evict();
        }
    }

    fn paths_for(&self, spec: &ModelSpec) -> Option<download::ModelPaths> {
        self.models_root
            .as_deref()
            .map(|root| download::ModelPaths::for_spec(root, spec))
    }

    fn is_installed(&self, spec: &ModelSpec) -> bool {
        let Some(root) = self.models_root.as_deref() else {
            return false;
        };
        download::is_installed(root, spec)
    }

    /// The full model list for the editor, with install state for each model.
    #[must_use]
    pub fn model_infos(&self) -> Vec<TranscribeModelInfo> {
        MODELS
            .iter()
            .map(|spec| {
                let install = if let Some(job) = &self.download_job
                    && job.ids.iter().any(|id| id == spec.id.as_str())
                {
                    TranscribeModelInstall::Downloading {
                        done: job.progress.done.load(Ordering::Relaxed),
                        total: job.total,
                    }
                } else if self.is_installed(spec) {
                    TranscribeModelInstall::Ready
                } else {
                    let partial = self
                        .paths_for(spec)
                        .map_or(0, |paths| download::partial_bytes(spec, &paths));
                    TranscribeModelInstall::Missing { partial }
                };
                TranscribeModelInfo {
                    id: spec.id.as_str().to_owned(),
                    display_name: spec.display_name.to_owned(),
                    family_label: family_label(spec.family).to_owned(),
                    is_aligner: spec.role == ModelRole::Aligner,
                    requires_aligner: spec.family == ModelFamily::Whisper,
                    several_languages: spec.id.several_languages(),
                    size_bytes: spec.total_bytes(),
                    licence: spec.licence.to_owned(),
                    credit: spec.credit.to_owned(),
                    model_page_url: spec.page_url(),
                    speed_accuracy_note: format!("{}\n{}", spec.speed_note, spec.accuracy_note),
                    install,
                }
            })
            .collect()
    }

    /// True while a model download runs.
    #[must_use]
    pub fn is_downloading(&self) -> bool {
        self.download_job.is_some()
    }

    /// True while a clip transcription runs.
    #[must_use]
    pub fn is_transcribing(&self) -> bool {
        self.transcribe_job.is_some()
    }

    /// Start downloading with the real network. Only ever called from the
    /// author's click.
    ///
    /// # Errors
    /// A plain sentence when there is no folder or the model is unknown.
    pub fn start_download(
        &mut self,
        model_id: &str,
        include_aligner: bool,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<(), String> {
        self.start_download_with(model_id, include_aligner, Arc::new(UreqFetch), repaint)
    }

    /// Start downloading with the given transport (tests use memory).
    ///
    /// # Errors
    /// A plain sentence when there is no folder or the model is unknown.
    pub fn start_download_with(
        &mut self,
        model_id: &str,
        include_aligner: bool,
        fetch: Arc<dyn Fetch>,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<(), String> {
        if let Some(job) = &self.download_job {
            if job.model_id == model_id || job.ids.iter().any(|id| id == model_id) {
                return Ok(());
            }
            return Err(
                "Another model is already downloading. Wait for it to finish or cancel it first."
                    .to_string(),
            );
        }
        let Some(root) = self.models_root.clone() else {
            return Err("There is no folder to keep the transcription models in.".to_string());
        };
        let Some(spec) = coursecraft_transcribe::registry::model_by_slug(model_id) else {
            return Err("That transcription model isn't available.".to_string());
        };
        let mut specs: Vec<&'static ModelSpec> = vec![spec];
        if include_aligner
            && spec.id != ModelId::Wav2vec2Base960h
            && let Some(aligner) =
                coursecraft_transcribe::registry::model_spec(ModelId::Wav2vec2Base960h)
            && !download::is_installed(&root, aligner)
        {
            specs.push(aligner);
        }
        let pending: Vec<ModelSpec> = specs
            .iter()
            .copied()
            .filter(|s| !download::is_installed(&root, s))
            .copied()
            .collect();
        if pending.is_empty() {
            return Ok(());
        }
        let total: u64 = pending.iter().map(ModelSpec::total_bytes).sum();
        let ids: Vec<String> = pending.iter().map(|s| s.id.as_str().to_owned()).collect();
        let progress = Arc::new(Progress::default());
        let (tx, rx) = std::sync::mpsc::channel();
        let worker_progress = Arc::clone(&progress);
        std::thread::spawn(move || {
            let tick = Arc::clone(&repaint);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                download_specs(&root, &pending, fetch.as_ref(), &worker_progress, &|| {
                    tick()
                })
            }))
            .unwrap_or_else(|_| {
                Err(DownloadError::Failed(
                    "The download stopped unexpectedly. Try again.".to_string(),
                ))
            });
            let _ = tx.send(result);
            repaint();
        });
        self.download_job = Some(DownloadJob {
            model_id: model_id.to_owned(),
            ids,
            total,
            progress,
            rx,
        });
        Ok(())
    }

    /// Ask the running download of `model_id` to stop. Partial files stay so
    /// the next click resumes.
    pub fn cancel_download(&self, model_id: &str) {
        if let Some(job) = &self.download_job
            && (job.model_id == model_id || job.ids.iter().any(|id| id == model_id))
        {
            job.progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Delete an installed model (and any partial download of it). Refused
    /// while that model is downloading or transcribing; a removed model is
    /// evicted from the warm cache at once.
    ///
    /// # Errors
    /// A plain sentence.
    pub fn remove_model(&mut self, model_id: &str) -> Result<(), String> {
        let Some(spec) = coursecraft_transcribe::registry::model_by_slug(model_id) else {
            return Err("That transcription model isn't available.".to_string());
        };
        if let Some(job) = &self.download_job
            && (job.model_id == model_id || job.ids.iter().any(|id| id == model_id))
        {
            return Err("That model is still downloading. Cancel the download first.".to_string());
        }
        if let Some(job) = &self.transcribe_job
            && (job.model_id == model_id
                || (job.uses_aligner && model_id == ModelId::Wav2vec2Base960h.as_str()))
        {
            return Err(
                "That model is still in use. Wait for transcription to finish first.".to_string(),
            );
        }
        let Some(paths) = self.paths_for(spec) else {
            return Ok(());
        };
        {
            let mut warm = self.warm.lock().unwrap_or_else(|p| p.into_inner());
            warm.evict_for_dir(&paths.install);
        }
        download::remove(&paths)
    }

    /// Evict warm models idle for five minutes (at once on low-memory
    /// machines). Returns how long until the next eviction is due, when a
    /// model is still warm.
    pub(crate) fn evict_warm_if_idle(&self, now: Instant) -> Option<Duration> {
        // UI thread: only a reading already taken may decide, never a
        // new (blocking) one; unknown counts as a normal machine.
        let ttl = || idle_ttl(coursecraft_transcribe::device::is_low_memory_machine_if_known());
        match self.warm.try_lock() {
            Ok(mut warm) => warm.evict_if_idle_with(now, ttl),
            Err(TryLockError::Poisoned(poisoned)) => {
                poisoned.into_inner().evict_if_idle_with(now, ttl)
            }
            Err(TryLockError::WouldBlock) => None,
        }
    }

    /// Start transcribing one clip with an installed model, on a worker
    /// thread. The editor is expected to have recorded the matching active
    /// job (the Transcribe dialog does); [`Self::poll`] delivers the result
    /// only to that job and only in the same course generation.
    ///
    /// # Errors
    /// A plain sentence. A failure inside the worker is delivered later as
    /// the job's error, never as a panic.
    #[allow(clippy::too_many_arguments)]
    pub fn start_transcribe(
        &mut self,
        slide: &str,
        object: &str,
        media_src: &str,
        model_id: &str,
        script_hint: Option<String>,
        language: &str,
        bytes: Arc<[u8]>,
        course_epoch: u64,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<(), String> {
        let root = self.models_root.clone();
        let warm = Arc::clone(&self.warm);
        let force_cpu_speech = Arc::clone(&self.force_cpu_speech);
        let model_id_owned = model_id.to_owned();
        let media_owned = media_src.to_owned();
        let language = language.to_owned();
        let has_script = script_hint
            .as_deref()
            .is_some_and(|script| !script.trim().is_empty());
        let uses_aligner = has_script
            || coursecraft_transcribe::registry::model_by_slug(model_id)
                .is_some_and(|spec| spec.family == ModelFamily::Whisper);
        let work: TranscribeWork = Arc::new(move |audio, cancel, progress| {
            let use_metal = !force_cpu_speech.load(Ordering::Relaxed);
            run_transcription(
                root.as_deref(),
                &warm,
                use_metal,
                &model_id_owned,
                &media_owned,
                script_hint.clone(),
                &language,
                audio,
                cancel,
                progress,
            )
        });
        self.start_transcribe_with(
            slide,
            object,
            media_src,
            model_id,
            uses_aligner,
            bytes,
            course_epoch,
            work,
            repaint,
        )
    }

    /// Start a transcription whose work is supplied by the caller (the real
    /// model run, or a fake in tests).
    ///
    /// # Errors
    /// A plain sentence when another transcription is already running.
    #[allow(clippy::too_many_arguments)]
    pub fn start_transcribe_with(
        &mut self,
        slide: &str,
        object: &str,
        media_src: &str,
        model_id: &str,
        uses_aligner: bool,
        bytes: Arc<[u8]>,
        course_epoch: u64,
        work: TranscribeWork,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<(), String> {
        if self.transcribe_job.is_some() {
            return Err("Another transcription is already running.".to_string());
        }
        if media_src.trim().is_empty() {
            return Err("That clip has no media file to transcribe.".to_string());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let progress: Arc<[AtomicUsize; 2]> = Arc::new([AtomicUsize::new(0), AtomicUsize::new(0)]);
        let (tx, rx) = std::sync::mpsc::channel();
        let worker_cancel = Arc::clone(&cancel);
        let worker_progress = Arc::clone(&progress);
        std::thread::spawn(move || {
            let repaint_tick = Arc::clone(&repaint);
            let mut report = |done: usize, total: usize| {
                worker_progress[0].store(done, Ordering::Relaxed);
                worker_progress[1].store(total, Ordering::Relaxed);
                repaint_tick();
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                work(&bytes, &worker_cancel, &mut report)
            }))
            .unwrap_or_else(|_| Err("Transcription stopped unexpectedly. Try again.".to_string()));
            let _ = tx.send(result);
            repaint();
        });
        self.transcribe_job = Some(TranscribeJob {
            slide: slide.to_owned(),
            object: object.to_owned(),
            media_src: media_src.to_owned(),
            model_id: model_id.to_owned(),
            uses_aligner,
            course_epoch,
            cancel,
            progress,
            rx,
        });
        Ok(())
    }

    /// Ask the running transcription to stop. Its late answer is dropped by
    /// the editor, which has already moved the job to its draining state.
    pub fn cancel_transcribe(&self) {
        if let Some(job) = &self.transcribe_job {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Once a frame: move the download bar and transcription progress,
    /// deliver finished downloads and transcripts (dropping answers from an
    /// older course generation), and evict idle warm models when no
    /// transcription is running. Returns how long until the next idle
    /// eviction is due so the caller can schedule a delayed repaint.
    pub fn poll(&mut self, editor: &mut Editor) -> Option<Duration> {
        self.poll_download(editor);
        self.poll_transcribe(editor);
        if self.is_transcribing() {
            None
        } else {
            self.evict_warm_if_idle(Instant::now())
        }
    }

    fn poll_download(&mut self, editor: &mut Editor) {
        let Some(job) = self.download_job.take() else {
            return;
        };
        match job.rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                let done = job.progress.done.load(Ordering::Relaxed);
                for id in &job.ids {
                    editor.set_transcribe_download_progress(id, done, job.total);
                }
                self.download_job = Some(job);
            }
            Ok(result) => self.finish_download(editor, result),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.finish_download(
                editor,
                Err(DownloadError::Failed(
                    "The download stopped unexpectedly. Try again.".to_string(),
                )),
            ),
        }
    }

    fn finish_download(&self, editor: &mut Editor, result: Result<(), DownloadError>) {
        let models = self.model_infos();
        editor.set_transcribe_models(models);
        match result {
            Ok(()) | Err(DownloadError::Cancelled) => editor.set_transcribe_error(None),
            Err(error) => editor.set_transcribe_error(Some(error.to_string())),
        }
    }

    fn poll_transcribe(&mut self, editor: &mut Editor) {
        let Some(job) = self.transcribe_job.take() else {
            return;
        };
        match job.rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                if job.course_epoch != editor.course_epoch() {
                    job.cancel.store(true, Ordering::Relaxed);
                } else {
                    editor.set_transcribe_progress(
                        job.progress[0].load(Ordering::Relaxed),
                        job.progress[1].load(Ordering::Relaxed),
                    );
                }
                self.transcribe_job = Some(job);
            }
            Ok(result) => self.finish_transcribe(editor, &job, result),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.finish_transcribe(
                editor,
                &job,
                Err("Transcription stopped unexpectedly. Try again.".to_string()),
            ),
        }
    }

    fn finish_transcribe(
        &self,
        editor: &mut Editor,
        job: &TranscribeJob,
        result: Result<Transcript, String>,
    ) {
        // The author switched courses while this ran: the answer belongs to
        // the old course and is dropped without touching the new one.
        if job.course_epoch != editor.course_epoch() {
            return;
        }
        editor.finish_transcribe_clip(
            &job.slide,
            &job.object,
            &job.media_src,
            job.course_epoch,
            result,
        );
    }
}

fn family_label(family: ModelFamily) -> &'static str {
    match family {
        ModelFamily::Whisper => "Whisper",
        ModelFamily::Parakeet => "Parakeet",
        ModelFamily::Cohere => "Cohere",
        ModelFamily::Aligner => "Word-timing helper",
    }
}

/// Download each pending spec in turn, reporting one combined `done / total`
/// through `combined`. Cancel is set on the combined progress and reaches
/// each per-model download through the same cancellation flag.
fn download_specs(
    root: &Path,
    specs: &[ModelSpec],
    fetch: &dyn Fetch,
    combined: &Progress,
    repaint: &dyn Fn(),
) -> Result<(), DownloadError> {
    let mut offset: u64 = 0;
    for spec in specs {
        if combined.cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let inner = Progress {
            cancel: Arc::clone(&combined.cancel),
            ..Progress::default()
        };
        let start_offset = offset;
        let result = download::download_files(
            spec.repo,
            spec.revision,
            spec.files,
            &download::ModelPaths::for_spec(root, spec),
            fetch,
            &inner,
            &|| {
                combined.done.store(
                    start_offset.saturating_add(inner.done.load(Ordering::Relaxed)),
                    Ordering::Relaxed,
                );
                repaint();
            },
        );
        match result {
            Ok(()) => {
                offset = offset.saturating_add(spec.total_bytes());
                combined.done.store(offset, Ordering::Relaxed);
                repaint();
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// The real transcription run: load (or reuse) the warm model and helper,
/// then transcribe the clip's bytes. Every failure is a plain sentence.
#[allow(clippy::too_many_arguments)]
fn run_transcription(
    models_root: Option<&Path>,
    warm: &Arc<Mutex<WarmPair>>,
    use_metal: bool,
    model_id: &str,
    media_src: &str,
    script_hint: Option<String>,
    language: &str,
    bytes: &[u8],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Transcript, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Transcription cancelled.".to_string());
    }
    // Worker thread: start the one total-memory reading in the background
    // so the UI thread never has to wait for it (see device::warm_total_memory).
    coursecraft_transcribe::device::warm_total_memory();
    let Some(root) = models_root else {
        return Err("There is no folder to keep the transcription models in.".to_string());
    };
    let has_script = script_hint
        .as_deref()
        .is_some_and(|script| !script.trim().is_empty());
    let aligner_spec = coursecraft_transcribe::registry::model_spec(ModelId::Wav2vec2Base960h);

    let (transcriber_dir, transcriber, aligner_dir) = if has_script {
        let aligner_dir = aligner_spec.and_then(|aligner| {
            download::installed_dir(aligner, &download::ModelPaths::for_spec(root, aligner))
        });
        if aligner_dir.is_none() {
            return Err(
                "Aligning a script needs the word-timing helper, which is not installed."
                    .to_string(),
            );
        }
        (None, None, aligner_dir)
    } else {
        let Some(spec) = coursecraft_transcribe::registry::model_by_slug(model_id) else {
            return Err("That transcription model isn't available.".to_string());
        };
        if spec.role == ModelRole::Aligner {
            return Err("Choose a transcription model, not the word-timing helper.".to_string());
        }
        let paths = download::ModelPaths::for_spec(root, spec);
        let Some(model_dir) = download::installed_dir(spec, &paths) else {
            return Err("Download that transcription model first.".to_string());
        };
        let aligner_dir = if spec.family == ModelFamily::Whisper {
            let dir = aligner_spec
                .and_then(|aligner| {
                    download::installed_dir(aligner, &download::ModelPaths::for_spec(root, aligner))
                })
                .ok_or_else(|| {
                    "Whisper needs the word-timing helper. Download it first.".to_owned()
                })?;
            Some(dir)
        } else {
            None
        };
        if cancel.load(Ordering::Relaxed) {
            return Err("Transcription cancelled.".to_string());
        }
        let loaded = load_cached_transcriber(warm, spec, &model_dir, use_metal)?;
        (Some(model_dir), Some(loaded), aligner_dir)
    };

    if cancel.load(Ordering::Relaxed) {
        return Err("Transcription cancelled.".to_string());
    }
    let aligner = match &aligner_dir {
        Some(dir) => Some(load_cached_aligner(warm, dir, use_metal)?),
        None => None,
    };
    if cancel.load(Ordering::Relaxed) {
        return Err("Transcription cancelled.".to_string());
    }
    let ext_hint = Path::new(media_src)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_owned);
    // A model that knows English only transcribes in English, whatever the course's language.
    let several = has_script
        || coursecraft_transcribe::registry::model_by_slug(model_id)
            .is_some_and(|spec| spec.id.several_languages());
    let options = coursecraft_transcribe::TranscribeOptions {
        language: Some(if several { language } else { "en" }.to_owned()),
        script_hint,
        chunk_secs: 30,
        // Zero: each model's measured registry overlap (step b2).
        overlap_secs: 0,
        use_metal,
    };
    let result = coursecraft_transcribe::transcribe_audio_bytes(
        bytes,
        ext_hint.as_deref(),
        transcriber.as_deref().map(|boxed| &**boxed),
        aligner.as_deref().map(|boxed| &**boxed),
        &options,
        cancel,
        progress,
    )
    .map_err(|error| error.to_string());
    // The job is over: on low-memory machines unload right away (step s12)
    // instead of just refreshing the idle timer, so the model memory is
    // freed before this worker returns. Drop the local copies first, or
    // they would keep the models alive past the eviction.
    let low_memory = coursecraft_transcribe::device::is_low_memory_machine();
    drop(transcriber);
    drop(aligner);
    let now = Instant::now();
    let mut cache = warm.lock().unwrap_or_else(|p| p.into_inner());
    if low_memory {
        cache.transcriber.evict();
        cache.aligner.evict();
    } else {
        if let Some(dir) = &transcriber_dir {
            cache.transcriber.touch(dir, now);
        }
        if let Some(dir) = &aligner_dir {
            cache.aligner.touch(dir, now);
        }
    }
    result
}

fn load_cached_transcriber(
    warm: &Arc<Mutex<WarmPair>>,
    spec: &ModelSpec,
    model_dir: &Path,
    use_metal: bool,
) -> Result<Arc<Box<dyn Transcriber>>, String> {
    {
        let mut cache = warm.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(hit) = cache
            .transcriber
            .get_or_evict(model_dir, use_metal, Instant::now())
        {
            return Ok(hit);
        }
    }
    let loaded = coursecraft_transcribe::load_transcriber(spec.id, model_dir, use_metal)
        .map_err(|error| error.to_string())?;
    let value = Arc::new(loaded);
    let mut cache = warm.lock().unwrap_or_else(|p| p.into_inner());
    cache.transcriber.put(
        model_dir.to_path_buf(),
        use_metal,
        Arc::clone(&value),
        Instant::now(),
    );
    Ok(value)
}

fn load_cached_aligner(
    warm: &Arc<Mutex<WarmPair>>,
    model_dir: &Path,
    use_metal: bool,
) -> Result<Arc<Box<dyn ForcedAligner>>, String> {
    {
        let mut cache = warm.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(hit) = cache
            .aligner
            .get_or_evict(model_dir, use_metal, Instant::now())
        {
            return Ok(hit);
        }
    }
    let loaded = coursecraft_transcribe::load_aligner(model_dir, use_metal)
        .map_err(|error| error.to_string())?;
    let value = Arc::new(loaded);
    let mut cache = warm.lock().unwrap_or_else(|p| p.into_inner());
    cache.aligner.put(
        model_dir.to_path_buf(),
        use_metal,
        Arc::clone(&value),
        Instant::now(),
    );
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::sync::Mutex as StdMutex;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "coursecraft-transcribe-rt-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn test_editor() -> Editor {
        Editor::new(
            coursecraft_course::Course::from_json(
                &serde_json::json!({"schema_version":1,"id":"t","title":"T","scenes":[{"id":"sc","title":"S","slides":[{"id":"s1","title":"One","objects":[{"id":"clip","name":"Narration clip","kind":{"type":"audio","src":"narration.wav","autoplay":false},"frame":{"x":80.0,"y":200.0,"w":48.0,"h":48.0},"timing":{"start_ms":0,"end_ms":4000}}]}]}]}).to_string(),
            )
            .expect("course"),
        )
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        for _ in 0..1000 {
            if done() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting for {what}");
    }

    fn poll_until_not_downloading(runtime: &mut TranscribeRuntime, editor: &mut Editor) {
        for _ in 0..1000 {
            runtime.poll(editor);
            if !runtime.is_downloading() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting for the download to stop");
    }

    fn poll_until_not_transcribing(runtime: &mut TranscribeRuntime, editor: &mut Editor) {
        for _ in 0..1000 {
            runtime.poll(editor);
            if !runtime.is_transcribing() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting for transcription to stop");
    }

    fn poll_until_progress_1_of_2(runtime: &mut TranscribeRuntime, editor: &mut Editor) {
        for _ in 0..1000 {
            runtime.poll(editor);
            let reached = editor
                .transcription
                .active_job
                .as_ref()
                .is_some_and(|job| job.done_chunks == 1 && job.total_chunks == 2);
            if reached {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting for transcription progress");
    }

    struct FailFetch;
    impl Fetch for FailFetch {
        fn open(&self, _: &str, _: u64) -> Result<Opened, String> {
            Err("Couldn't reach the download server.".to_string())
        }
    }

    struct BlockingReader {
        started: Arc<AtomicBool>,
        release: Arc<AtomicBool>,
    }
    impl Read for BlockingReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.started.store(true, Ordering::Relaxed);
            for _ in 0..500 {
                if self.release.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let n = buf.len().min(1000);
            buf[..n].fill(7);
            Ok(n)
        }
    }

    struct BlockingFetch {
        started: Arc<AtomicBool>,
        release: Arc<AtomicBool>,
        calls: Arc<StdMutex<Vec<(String, u64)>>>,
    }
    impl Fetch for BlockingFetch {
        fn open(&self, url: &str, offset: u64) -> Result<Opened, String> {
            self.calls
                .lock()
                .expect("lock")
                .push((url.to_string(), offset));
            Ok(Opened {
                reader: Box::new(BlockingReader {
                    started: Arc::clone(&self.started),
                    release: Arc::clone(&self.release),
                }),
                resumed: offset > 0,
                complete: false,
            })
        }
    }

    struct RecordingFailFetch {
        calls: Arc<StdMutex<Vec<(String, u64)>>>,
    }
    impl Fetch for RecordingFailFetch {
        fn open(&self, url: &str, offset: u64) -> Result<Opened, String> {
            self.calls
                .lock()
                .expect("lock")
                .push((url.to_string(), offset));
            Err("Still unreachable.".to_string())
        }
    }

    #[test]
    fn m101_t6b_runtime_download_cancel_resume_and_remove_in_memory() {
        let dir = temp_root("download");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let mut editor = test_editor();

        // A failed download reports a plain sentence and installs nothing.
        let mut runtime = TranscribeRuntime::new(Some(&config_dir));
        runtime
            .start_download_with(
                "whisper-tiny-en",
                false,
                Arc::new(FailFetch),
                Arc::new(|| {}),
            )
            .expect("start failed download");
        poll_until_not_downloading(&mut runtime, &mut editor);
        let error = editor.transcription.error.clone().expect("error shown");
        assert!(error.contains("Couldn't reach"), "{error}");
        let tiny = runtime
            .model_infos()
            .into_iter()
            .find(|m| m.id == "whisper-tiny-en")
            .expect("tiny listed");
        assert_eq!(tiny.install, TranscribeModelInstall::Missing { partial: 0 });

        // A cancelled download keeps its partial bytes, and the model cannot
        // be removed while the download is running.
        let started = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let calls = Arc::new(StdMutex::new(Vec::new()));
        runtime
            .start_download_with(
                "whisper-tiny-en",
                false,
                Arc::new(BlockingFetch {
                    started: Arc::clone(&started),
                    release: Arc::clone(&release),
                    calls: Arc::clone(&calls),
                }),
                Arc::new(|| {}),
            )
            .expect("start blocking download");
        wait_until("download reader to start", || {
            started.load(Ordering::Relaxed)
        });
        assert!(runtime.is_downloading());
        assert!(runtime.remove_model("whisper-tiny-en").is_err());
        runtime.cancel_download("whisper-tiny-en");
        release.store(true, Ordering::Relaxed);
        poll_until_not_downloading(&mut runtime, &mut editor);
        let tiny = runtime
            .model_infos()
            .into_iter()
            .find(|m| m.id == "whisper-tiny-en")
            .expect("tiny listed");
        let partial = match tiny.install {
            TranscribeModelInstall::Missing { partial } => partial,
            other => panic!("expected a partial download, got {other:?}"),
        };
        assert_eq!(partial, 1000, "the cancelled chunk stays on disk");

        // Resuming asks the server for the rest from the kept offset.
        let resume_calls = Arc::new(StdMutex::new(Vec::new()));
        runtime
            .start_download_with(
                "whisper-tiny-en",
                false,
                Arc::new(RecordingFailFetch {
                    calls: Arc::clone(&resume_calls),
                }),
                Arc::new(|| {}),
            )
            .expect("start resume");
        poll_until_not_downloading(&mut runtime, &mut editor);
        let recorded = resume_calls.lock().expect("lock").clone();
        assert_eq!(recorded.first().map(|c| c.1), Some(partial));

        // Once stopped, removal deletes the partial download.
        runtime
            .remove_model("whisper-tiny-en")
            .expect("remove after stop");
        let tiny = runtime
            .model_infos()
            .into_iter()
            .find(|m| m.id == "whisper-tiny-en")
            .expect("tiny listed");
        assert_eq!(tiny.install, TranscribeModelInstall::Missing { partial: 0 });
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct FakeTranscriber;
    impl Transcriber for FakeTranscriber {
        fn model_id(&self) -> ModelId {
            ModelId::WhisperTinyEn
        }
        fn transcribe_chunk(
            &self,
            _: &[f32],
            _: &AtomicBool,
        ) -> Result<Vec<coursecraft_course::TranscriptWord>, coursecraft_transcribe::TranscribeError>
        {
            Ok(Vec::new())
        }
    }

    impl ForcedAligner for FakeTranscriber {
        fn align(
            &self,
            _: &[f32],
            _: &[String],
            _: &AtomicBool,
        ) -> Result<Vec<coursecraft_course::TranscriptWord>, coursecraft_transcribe::TranscribeError>
        {
            Ok(Vec::new())
        }
    }

    #[test]
    fn late_load_cannot_supply_either_cpu_cache() {
        let runtime = TranscribeRuntime::new(None);
        let barrier = std::sync::Barrier::new(2);
        let dir = Path::new("model");
        let warm = &runtime.warm;
        let policy = &runtime.force_cpu_speech;
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let metal = !policy.load(Ordering::Relaxed);
                barrier.wait();
                barrier.wait();
                let mut pair = warm.lock().unwrap();
                pair.transcriber.put(
                    dir.to_owned(),
                    metal,
                    Arc::new(Box::new(FakeTranscriber)),
                    Instant::now(),
                );
                pair.aligner.put(
                    dir.to_owned(),
                    metal,
                    Arc::new(Box::new(FakeTranscriber)),
                    Instant::now(),
                );
            });
            barrier.wait();
            runtime.set_force_cpu_speech(true);
            barrier.wait();
        });
        // Missing files force a load error. A stale cache hit would succeed.
        assert!(load_cached_transcriber(warm, &MODELS[0], dir, false).is_err());
        assert!(load_cached_aligner(warm, dir, false).is_err());
    }

    #[test]
    fn m107_s4_force_cpu_speech_evicts_warm_models_on_change_only() {
        let dir = temp_root("force-cpu");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let runtime = TranscribeRuntime::new(Some(&config_dir));
        let spec = MODELS[0];
        let paths = download::ModelPaths::for_spec(&config_dir.join(MODELS_FOLDER), &spec);
        let fake: Arc<Box<dyn Transcriber>> = Arc::new(Box::new(FakeTranscriber));
        {
            let mut warm = runtime.warm.lock().expect("warm lock");
            warm.transcriber.put(
                paths.install.clone(),
                true,
                Arc::clone(&fake),
                Instant::now(),
            );
        }
        // Re-setting the same value keeps the warm model.
        runtime.set_force_cpu_speech(false);
        {
            let mut warm = runtime.warm.lock().expect("warm lock");
            assert!(
                warm.transcriber
                    .get(&paths.install, Instant::now())
                    .is_some(),
                "unchanged setting must not evict"
            );
        }
        // Changing it evicts, so the next load uses the new device.
        runtime.set_force_cpu_speech(true);
        assert!(runtime.force_cpu_speech.load(Ordering::Relaxed));
        {
            let mut warm = runtime.warm.lock().expect("warm lock");
            assert!(
                warm.transcriber
                    .get(&paths.install, Instant::now())
                    .is_none(),
                "changing the device setting evicts warm models"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m101_final_combined_cancel_preserves_completed_part() {
        use coursecraft_transcribe::registry::ManifestFile;
        let root = temp_root("combined-completed");
        let body = b"ready";
        let spec = ModelSpec {
            id: ModelId::WhisperTinyEn,
            display_name: "Test",
            family: ModelFamily::Whisper,
            role: ModelRole::Transcriber,
            cpu_weights: coursecraft_transcribe::registry::CpuWeights::Dense,
            chunk_overlap_secs: 2,
            repo: "test/test",
            revision: "test",
            licence: "test",
            credit: "",
            speed_note: "",
            accuracy_note: "",
            files: Box::leak(
                vec![ManifestFile {
                    path: "model.bin",
                    size: body.len() as u64,
                    sha256: Box::leak(
                        download::sha256_file(&{
                            let path = root.join("source");
                            std::fs::write(&path, body).unwrap();
                            path
                        })
                        .unwrap()
                        .into_boxed_str(),
                    ),
                }]
                .into_boxed_slice(),
            ),
        };
        let paths = download::ModelPaths::for_spec(&root, &spec);
        std::fs::create_dir_all(&paths.staging).unwrap();
        std::fs::write(paths.staging.join("model.bin.part"), body).unwrap();
        let progress = Progress::default();
        let result = download_specs(&root, &[spec], &FailFetch, &progress, &|| {
            progress.cancel.store(true, Ordering::Relaxed);
        });
        assert_eq!(result, Err(DownloadError::Cancelled));
        assert!(paths.staging.join("model.bin.part").exists());
        assert!(!paths.install.exists());
        progress.cancel.store(false, Ordering::Relaxed);
        download_specs(&root, &[spec], &FailFetch, &progress, &|| {}).unwrap();
        assert!(paths.install.join("installed.json").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn m101_final_warm_switch_drops_old_model_before_loading() {
        struct DropProbe(Arc<AtomicBool>);
        impl Drop for DropProbe {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        let dropped = Arc::new(AtomicBool::new(false));
        let mut cache = WarmCache::new();
        let a = PathBuf::from("a");
        let b = PathBuf::from("b");
        cache.put(
            a.clone(),
            true,
            Arc::new(DropProbe(Arc::clone(&dropped))),
            Instant::now(),
        );
        assert!(cache.get_or_evict(&a, true, Instant::now()).is_some());
        assert!(!dropped.load(Ordering::Relaxed));
        assert!(cache.get_or_evict(&b, true, Instant::now()).is_none());
        assert!(
            dropped.load(Ordering::Relaxed),
            "old allocation dropped before new loader runs"
        );
    }

    #[test]
    fn m101_t6b_runtime_warm_cache_reuses_and_evicts_after_ttl() {
        // The cache itself: same-dir hit, replacement on a model switch,
        // five-minute idle expiry, and immediate eviction.
        let mut cache: WarmCache<u32> = WarmCache::new();
        let t0 = Instant::now();
        let dir_a = PathBuf::from("/models/a");
        let dir_b = PathBuf::from("/models/b");
        let value_a = Arc::new(1_u32);
        cache.put(dir_a.clone(), true, Arc::clone(&value_a), t0);
        let hit = cache
            .get(&dir_a, t0 + Duration::from_secs(100))
            .expect("hit");
        assert!(Arc::ptr_eq(&hit, &value_a));
        let value_b = Arc::new(2_u32);
        cache.put(
            dir_b.clone(),
            true,
            Arc::clone(&value_b),
            t0 + Duration::from_secs(110),
        );
        assert!(cache.get(&dir_a, t0 + Duration::from_secs(110)).is_none());
        let t1 = t0 + Duration::from_secs(110);
        assert_eq!(
            cache.evict_if_idle(t1 + Duration::from_secs(250), IDLE_TTL),
            Some(Duration::from_secs(50))
        );
        assert_eq!(cache.evict_if_idle(t1 + IDLE_TTL, IDLE_TTL), None);
        assert!(cache.get(&dir_b, t1 + IDLE_TTL).is_none());
        cache.put(dir_a.clone(), true, value_a, t1);
        cache.evict_dir(&dir_a);
        assert!(cache.get(&dir_a, t1).is_none());

        // Through the runtime: a warm entry survives until its idle TTL and
        // is evicted at once when its model is removed.
        let dir = temp_root("warm");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let mut runtime = TranscribeRuntime::new(Some(&config_dir));
        let spec = MODELS[0];
        let paths = download::ModelPaths::for_spec(&config_dir.join(MODELS_FOLDER), &spec);
        let fake: Arc<Box<dyn Transcriber>> = Arc::new(Box::new(FakeTranscriber));
        {
            let mut warm = runtime.warm.lock().expect("warm lock");
            warm.transcriber.put(
                paths.install.clone(),
                true,
                Arc::clone(&fake),
                Instant::now(),
            );
        }
        assert!(
            runtime
                .evict_warm_if_idle(Instant::now())
                .is_some_and(|left| left > Duration::from_secs(200))
        );
        runtime.remove_model(spec.id.as_str()).expect("remove");
        let after = {
            let mut warm = runtime.warm.lock().expect("warm lock");
            warm.transcriber.get(&paths.install, Instant::now())
        };
        assert!(after.is_none(), "removal evicts the warm model at once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Current process resident memory in bytes, where the platform lets a
    /// program read its own (Linux `/proc/self/status`, Windows `tasklist`,
    /// `ps` elsewhere); `None` where it cannot.
    fn current_rss_bytes() -> Option<u64> {
        #[cfg(target_os = "linux")]
        {
            if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
                for line in status.lines() {
                    if let Some(rest) = line.strip_prefix("VmRSS:") {
                        let kb = rest
                            .split_whitespace()
                            .next()
                            .and_then(|value| value.parse::<u64>().ok())?;
                        return Some(kb.saturating_mul(1024));
                    }
                }
            }
        }
        #[cfg(windows)]
        {
            let pid = std::process::id().to_string();
            let filter = format!("PID eq {pid}");
            if let Ok(output) = std::process::Command::new("tasklist")
                .args(["/FI", &filter, "/FO", "CSV", "/NH"])
                .output()
                && output.status.success()
            {
                let text = String::from_utf8_lossy(&output.stdout);
                let quoted: Vec<&str> = text.split('"').skip(1).step_by(2).collect();
                if let Some(mem) = quoted.last() {
                    let cleaned: String = mem.chars().filter(|c| c.is_ascii_digit()).collect();
                    if let Ok(kb) = cleaned.parse::<u64>() {
                        return Some(kb.saturating_mul(1024));
                    }
                }
            }
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let pid = std::process::id().to_string();
            if let Ok(output) = std::process::Command::new("ps")
                .args(["-o", "rss=", "-p", &pid])
                .output()
                && output.status.success()
            {
                let text = String::from_utf8_lossy(&output.stdout);
                if let Ok(kb) = text.trim().parse::<u64>() {
                    return Some(kb.saturating_mul(1024));
                }
            }
        }
        None
    }

    #[test]
    fn m107_s12_transcribe_idle_ttl_is_zero_on_low_memory_machines() {
        assert_eq!(idle_ttl(true), Duration::ZERO);
        assert_eq!(idle_ttl(false), IDLE_TTL);

        // With the low-memory TTL a just-used pair evicts at once.
        let mut pair = WarmPair::new();
        let dir = PathBuf::from("/models/a");
        pair.transcriber.put(
            dir.clone(),
            true,
            Arc::new(Box::new(FakeTranscriber)),
            Instant::now(),
        );
        assert_eq!(pair.evict_if_idle(Instant::now(), idle_ttl(true)), None);
        assert!(pair.transcriber.get(&dir, Instant::now()).is_none());
    }

    /// Env var that turns this test into its own measuring child (below).
    const M107_S12_MEMCHILD_ENV: &str = "COURSECRAFT_M107_S12_MEMCHILD";

    #[test]
    fn m107_s12_low_memory_unload_returns_process_memory() {
        // The measurement runs in a fresh child process: this test binary's
        // own allocator cache is already warm from the other tests running
        // beside it, which would hide a 256 MiB stand-in completely. With
        // the env var set, this same test is the child: it loads a stand-in
        // "model" (one large touched allocation) into the warm cache,
        // unloads it the way a finished job does on a low-memory machine,
        // loads it again, and reports its own RSS at each stage. The
        // parent half (no env var) spawns it and checks the readings.
        if std::env::var_os(M107_S12_MEMCHILD_ENV).is_some() {
            const STAND_IN_BYTES: usize = 256 * 1024 * 1024;
            let dir = PathBuf::from("/models/stand-in");
            let mut cache: WarmCache<Vec<u8>> = WarmCache::new();
            let load_stand_in = |cache: &mut WarmCache<Vec<u8>>| {
                let mut bytes = vec![0u8; STAND_IN_BYTES];
                bytes.fill(1);
                let value = Arc::new(bytes);
                let probe = Arc::downgrade(&value);
                cache.put(dir.clone(), true, value, Instant::now());
                probe
            };
            let report = |stage: &str, probe: &std::sync::Weak<Vec<u8>>| {
                let rss = current_rss_bytes().unwrap_or(0);
                eprintln!(
                    "M107S12MEM {stage} rss={rss} freed={}",
                    probe.strong_count() == 0
                );
            };
            let before_probe = std::sync::Weak::new();
            report("before", &before_probe);
            let probe = load_stand_in(&mut cache);
            report("loaded", &probe);
            // The job ends: the low-memory TTL evicts at once.
            assert_eq!(cache.evict_if_idle(Instant::now(), idle_ttl(true)), None);
            assert!(cache.get(&dir, Instant::now()).is_none());
            report("after", &probe);
            let probe = load_stand_in(&mut cache);
            report("reloaded", &probe);
            assert_eq!(cache.evict_if_idle(Instant::now(), idle_ttl(true)), None);
            report("final", &probe);
            return;
        }

        if current_rss_bytes().filter(|bytes| *bytes > 0).is_none() {
            eprintln!("skipping m107_s12 memory check: own RSS cannot be read here");
            return;
        }
        let exe = std::env::current_exe().expect("test binary path");
        let output = std::process::Command::new(exe)
            .args([
                "transcribe_runtime::tests::m107_s12_low_memory_unload_returns_process_memory",
                "--exact",
                "--nocapture",
            ])
            .env(M107_S12_MEMCHILD_ENV, "1")
            .stdin(std::process::Stdio::null())
            .output();
        let Ok(output) = output else {
            eprintln!("skipping m107_s12 memory check: measuring child could not start");
            return;
        };
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stage = |name: &str| -> Option<(u64, bool)> {
            let line = text
                .lines()
                .find(|line| line.contains(&format!("M107S12MEM {name} ")))?;
            let rss = line
                .split("rss=")
                .nth(1)?
                .split_whitespace()
                .next()?
                .parse()
                .ok()?;
            let freed = line.contains("freed=true");
            Some((rss, freed))
        };
        let (
            Some((before, _)),
            Some((loaded, _)),
            Some((after, freed_after)),
            Some((reloaded, _)),
            Some((_, freed_final)),
        ) = (
            stage("before"),
            stage("loaded"),
            stage("after"),
            stage("reloaded"),
            stage("final"),
        )
        else {
            eprintln!(
                "skipping m107_s12 memory check: measuring child reported no readings:\n{text}"
            );
            return;
        };
        eprintln!(
            "m107_s12 memory (child): before {before}, loaded {loaded}, after unload {after}, reloaded {reloaded}"
        );
        const STAND_IN: u64 = 256 * 1024 * 1024;
        assert!(
            loaded > before + STAND_IN / 2,
            "stand-in should raise child RSS by about {STAND_IN} bytes (before {before}, loaded {loaded})"
        );
        assert!(
            freed_after && freed_final,
            "evicted stand-ins must really be freed"
        );
        #[cfg(any(target_os = "linux", windows))]
        {
            // Large allocations go straight back to the OS there, so RSS
            // falls again after unloading (allocator slack allowed).
            assert!(
                after < loaded.saturating_sub(64 * 1024 * 1024),
                "unloading should hand memory back (loaded {loaded}, after {after})"
            );
            assert!(
                after <= before + STAND_IN / 2,
                "RSS after unload ({after}) should be back near before ({before}) plus slack"
            );
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            // macOS malloc keeps freed pages in the process (measured: RSS
            // and footprint stay up after freeing even 2 GiB), so the
            // unload win there is that the pages are freed for reuse: the
            // second stand-in must not grow RSS by another stand-in's
            // worth, which it would if the first were still loaded.
            assert!(
                reloaded <= loaded + 64 * 1024 * 1024,
                "second stand-in should reuse the freed pages (loaded {loaded}, reloaded {reloaded})"
            );
        }
    }

    fn fake_transcript() -> Transcript {
        Transcript {
            schema_version: coursecraft_course::TRANSCRIPT_SCHEMA_VERSION,
            model: "whisper-tiny-en".to_string(),
            aligner: None,
            language: "en".to_string(),
            duration_ms: 1000,
            words: vec![coursecraft_course::TranscriptWord {
                text: "Hello".to_string(),
                start_ms: 0,
                end_ms: 500,
                confidence: Some(0.9),
            }],
        }
    }

    fn set_active_job(editor: &mut Editor, epoch: u64) {
        editor.transcription.active_job =
            Some(coursecraft_ui_egui::transcription::ActiveTranscribeJob {
                slide_id: "s1".to_string(),
                object_id: "clip".to_string(),
                media_src: "narration.wav".to_string(),
                model_id: "whisper-tiny-en".to_string(),
                course_epoch: epoch,
                done_chunks: 0,
                total_chunks: 0,
            });
    }

    #[test]
    fn m101_t6b_runtime_background_transcribe_progress_cancel_and_epoch_guard() {
        let dir = temp_root("transcribe");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let mut runtime = TranscribeRuntime::new(Some(&config_dir));
        let mut editor = test_editor();

        // Progress is polled while the worker runs, then the finished
        // transcript is saved beside its clip.
        let release = Arc::new(AtomicBool::new(false));
        let release_work = Arc::clone(&release);
        let work: TranscribeWork = Arc::new(move |_, _, progress| {
            progress(1, 2);
            for _ in 0..500 {
                if release_work.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            progress(2, 2);
            Ok(fake_transcript())
        });
        let epoch = editor.course_epoch();
        set_active_job(&mut editor, epoch);
        runtime
            .start_transcribe_with(
                "s1",
                "clip",
                "narration.wav",
                "whisper-tiny-en",
                true,
                Arc::from(vec![1_u8, 2, 3].as_slice()),
                epoch,
                work,
                Arc::new(|| {}),
            )
            .expect("start transcription");
        poll_until_progress_1_of_2(&mut runtime, &mut editor);
        assert!(runtime.is_transcribing());
        assert!(
            runtime.remove_model("whisper-tiny-en").is_err(),
            "model in use cannot be removed while transcribing"
        );
        assert!(
            runtime.remove_model("wav2vec2-base-960h").is_err(),
            "aligner in use cannot be removed while transcribing"
        );
        release.store(true, Ordering::Relaxed);
        poll_until_not_transcribing(&mut runtime, &mut editor);
        assert!(editor.transcription.active_job.is_none());
        let sidecar =
            coursecraft_course::transcript_sidecar_src("narration.wav").expect("sidecar key");
        let saved = editor.media_get(&sidecar).expect("sidecar saved in media");
        let parsed = coursecraft_course::parse_transcript(saved).expect("sidecar parses");
        assert_eq!(parsed.words.len(), 1);
        assert_eq!(parsed.words[0].text, "Hello");

        // Cancel stops the worker; no sidecar is saved for a cancelled run.
        let saw_cancel = Arc::new(AtomicBool::new(false));
        let saw_cancel_work = Arc::clone(&saw_cancel);
        let cancel_work: TranscribeWork = Arc::new(move |_, cancel, progress| {
            progress(0, 3);
            for _ in 0..500 {
                if cancel.load(Ordering::Relaxed) {
                    saw_cancel_work.store(true, Ordering::Relaxed);
                    return Err("Transcription cancelled.".to_string());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(fake_transcript())
        });
        let epoch = editor.course_epoch();
        set_active_job(&mut editor, epoch);
        runtime
            .start_transcribe_with(
                "s1",
                "clip",
                "other.wav",
                "whisper-tiny-en",
                true,
                Arc::from(vec![9_u8].as_slice()),
                epoch,
                cancel_work,
                Arc::new(|| {}),
            )
            .expect("start cancellable transcription");
        // Point the editor job at this run's clip, as the dialog would.
        if let Some(job) = &mut editor.transcription.active_job {
            job.media_src = "other.wav".to_string();
        }
        runtime.cancel_transcribe();
        poll_until_not_transcribing(&mut runtime, &mut editor);
        assert!(
            saw_cancel.load(Ordering::Relaxed),
            "cancel_transcribe must deliver cancellation to the worker"
        );
        let other_sidecar =
            coursecraft_course::transcript_sidecar_src("other.wav").expect("sidecar key");
        assert!(editor.media_get(&other_sidecar).is_none());

        // Switching courses mid-run cancels the stale worker and drops any late answer.
        let saw_stale_cancel = Arc::new(AtomicBool::new(false));
        let saw_stale_cancel_work = Arc::clone(&saw_stale_cancel);
        let stale_work: TranscribeWork = Arc::new(move |_, cancel, _progress| {
            for _ in 0..500 {
                if cancel.load(Ordering::Relaxed) {
                    saw_stale_cancel_work.store(true, Ordering::Relaxed);
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(fake_transcript())
        });
        let epoch = editor.course_epoch();
        set_active_job(&mut editor, epoch);
        if let Some(job) = &mut editor.transcription.active_job {
            job.media_src = "stale.wav".to_string();
        }
        runtime
            .start_transcribe_with(
                "s1",
                "clip",
                "stale.wav",
                "whisper-tiny-en",
                true,
                Arc::from(vec![5_u8].as_slice()),
                epoch,
                stale_work,
                Arc::new(|| {}),
            )
            .expect("start stale transcription");
        editor.replace_course(
            coursecraft_course::Course::from_json(
                &serde_json::json!({"schema_version":1,"id":"t2","title":"T2","scenes":[{"id":"sc","title":"S","slides":[{"id":"s1","title":"One","objects":[]}]}]}).to_string(),
            )
            .expect("second course"),
        );
        poll_until_not_transcribing(&mut runtime, &mut editor);
        assert!(
            saw_stale_cancel.load(Ordering::Relaxed),
            "poll() must cancel a worker from an older course epoch"
        );
        let stale_sidecar =
            coursecraft_course::transcript_sidecar_src("stale.wav").expect("sidecar key");
        assert!(editor.media_get(&stale_sidecar).is_none());
        assert!(editor.transcription.active_job.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct ChunkThenBlockReader {
        wrote_first: bool,
        chunk_written: Arc<AtomicBool>,
        release: Arc<AtomicBool>,
    }
    impl Read for ChunkThenBlockReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if !self.wrote_first {
                self.wrote_first = true;
                let n = buf.len().min(500);
                buf[..n].fill(3);
                return Ok(n);
            }
            self.chunk_written.store(true, Ordering::Relaxed);
            for _ in 0..500 {
                if self.release.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let n = buf.len().min(500);
            buf[..n].fill(4);
            Ok(n)
        }
    }

    struct ChunkThenBlockFetch {
        chunk_written: Arc<AtomicBool>,
        release: Arc<AtomicBool>,
    }
    impl Fetch for ChunkThenBlockFetch {
        fn open(&self, _: &str, offset: u64) -> Result<Opened, String> {
            Ok(Opened {
                reader: Box::new(ChunkThenBlockReader {
                    wrote_first: false,
                    chunk_written: Arc::clone(&self.chunk_written),
                    release: Arc::clone(&self.release),
                }),
                resumed: offset > 0,
                complete: false,
            })
        }
    }

    fn install_fake_model(models_root: &Path, spec: &ModelSpec) {
        let paths = download::ModelPaths::for_spec(models_root, spec);
        std::fs::create_dir_all(&paths.install).expect("create install dir");
        for file in spec.files {
            let dest = paths.install.join(file.path);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).expect("create file parent");
            }
            let handle = std::fs::File::create(&dest).expect("create file");
            handle.set_len(file.size).expect("set len");
        }
        std::fs::write(
            paths.install.join(download::MARKER),
            serde_json::json!({ "revision": spec.revision }).to_string(),
        )
        .expect("write marker");
    }

    #[test]
    fn m101_t6b_runtime_combined_download_progress_cancel_and_overlap() {
        let dir = temp_root("combined-download");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let mut editor = test_editor();
        let mut runtime = TranscribeRuntime::new(Some(&config_dir));

        let tiny_spec =
            coursecraft_transcribe::registry::model_spec(ModelId::WhisperTinyEn).expect("tiny");
        let aligner_spec = coursecraft_transcribe::registry::model_spec(ModelId::Wav2vec2Base960h)
            .expect("aligner");
        let expected_total = tiny_spec.total_bytes() + aligner_spec.total_bytes();

        let chunk_written = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        runtime
            .start_download_with(
                "whisper-tiny-en",
                true,
                Arc::new(ChunkThenBlockFetch {
                    chunk_written: Arc::clone(&chunk_written),
                    release: Arc::clone(&release),
                }),
                Arc::new(|| {}),
            )
            .expect("start combined download");
        editor.set_transcribe_models(runtime.model_infos());
        wait_until("first download chunk to flush", || {
            chunk_written.load(Ordering::Relaxed)
        });

        let _ = runtime.poll(&mut editor);
        let tiny_row = editor
            .transcription
            .models
            .iter()
            .find(|m| m.id == "whisper-tiny-en")
            .expect("tiny row");
        let aligner_row = editor
            .transcription
            .models
            .iter()
            .find(|m| m.id == "wav2vec2-base-960h")
            .expect("aligner row");
        assert_eq!(
            tiny_row.install,
            TranscribeModelInstall::Downloading {
                done: 500,
                total: expected_total,
            }
        );
        assert_eq!(
            aligner_row.install,
            TranscribeModelInstall::Downloading {
                done: 500,
                total: expected_total,
            }
        );

        assert!(runtime.remove_model("wav2vec2-base-960h").is_err());
        assert!(
            runtime
                .start_download_with(
                    "parakeet-tdt-0.6b-v2",
                    false,
                    Arc::new(FailFetch),
                    Arc::new(|| {}),
                )
                .is_err(),
            "overlapping download for a different model must return Err"
        );

        // Cancel from the aligner row must cancel the combined download cleanly.
        runtime.cancel_download("wav2vec2-base-960h");
        release.store(true, Ordering::Relaxed);
        poll_until_not_downloading(&mut runtime, &mut editor);
        assert!(editor.transcription.error.is_none());

        // When the main model is already installed and only the aligner is pending,
        // model_infos() must keep the main model Ready and mark only the aligner Downloading.
        install_fake_model(&config_dir.join(MODELS_FOLDER), tiny_spec);
        let chunk_written2 = Arc::new(AtomicBool::new(false));
        let release2 = Arc::new(AtomicBool::new(false));
        runtime
            .start_download_with(
                "whisper-tiny-en",
                true,
                Arc::new(ChunkThenBlockFetch {
                    chunk_written: Arc::clone(&chunk_written2),
                    release: Arc::clone(&release2),
                }),
                Arc::new(|| {}),
            )
            .expect("start aligner-only download");
        wait_until("aligner download chunk to flush", || {
            chunk_written2.load(Ordering::Relaxed)
        });
        let infos = runtime.model_infos();
        let tiny_info = infos
            .iter()
            .find(|m| m.id == "whisper-tiny-en")
            .expect("tiny info");
        let aligner_info = infos
            .iter()
            .find(|m| m.id == "wav2vec2-base-960h")
            .expect("aligner info");
        assert_eq!(tiny_info.install, TranscribeModelInstall::Ready);
        assert_eq!(
            aligner_info.install,
            TranscribeModelInstall::Downloading {
                done: 500,
                total: aligner_spec.total_bytes(),
            }
        );
        runtime.cancel_download("wav2vec2-base-960h");
        release2.store(true, Ordering::Relaxed);
        poll_until_not_downloading(&mut runtime, &mut editor);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m101_t6b_runtime_poll_returns_ttl_and_skips_eviction_while_transcribing() {
        let dir = temp_root("warm-poll");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let mut runtime = TranscribeRuntime::new(Some(&config_dir));
        let mut editor = test_editor();
        let spec = MODELS[0];
        let paths = download::ModelPaths::for_spec(&config_dir.join(MODELS_FOLDER), &spec);
        let fake: Arc<Box<dyn Transcriber>> = Arc::new(Box::new(FakeTranscriber));

        // Idle with a fresh warm entry: poll() returns the remaining TTL for repaint scheduling.
        {
            let mut warm = runtime.warm.lock().expect("warm lock");
            warm.transcriber.put(
                paths.install.clone(),
                true,
                Arc::clone(&fake),
                Instant::now(),
            );
        }
        let remaining = runtime.poll(&mut editor);
        assert!(
            remaining.is_some_and(|left| left > Duration::from_secs(200)),
            "poll() should return remaining idle TTL, got {remaining:?}"
        );

        // An expired warm entry must NOT be evicted while a transcription job is active.
        let expired_at = Instant::now()
            .checked_sub(IDLE_TTL + Duration::from_secs(10))
            .expect("instant sub");
        {
            let mut warm = runtime.warm.lock().expect("warm lock");
            warm.transcriber
                .put(paths.install.clone(), true, Arc::clone(&fake), expired_at);
        }
        let started = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let started_work = Arc::clone(&started);
        let release_work = Arc::clone(&release);
        let work: TranscribeWork = Arc::new(move |_, _, _| {
            started_work.store(true, Ordering::Relaxed);
            for _ in 0..500 {
                if release_work.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(fake_transcript())
        });
        let epoch = editor.course_epoch();
        set_active_job(&mut editor, epoch);
        runtime
            .start_transcribe_with(
                "s1",
                "clip",
                "narration.wav",
                "whisper-tiny-en",
                false,
                Arc::from(vec![1_u8].as_slice()),
                epoch,
                work,
                Arc::new(|| {}),
            )
            .expect("start transcription");
        wait_until("transcription worker to start", || {
            started.load(Ordering::Relaxed)
        });
        assert_eq!(runtime.poll(&mut editor), None);
        {
            let warm = runtime.warm.lock().expect("warm lock");
            assert!(
                warm.transcriber.0.is_some(),
                "warm model must stay loaded while a transcription is running"
            );
        }

        // Once the transcription completes, poll() evicts the expired entry.
        release.store(true, Ordering::Relaxed);
        poll_until_not_transcribing(&mut runtime, &mut editor);
        {
            let warm = runtime.warm.lock().expect("warm lock");
            assert!(
                warm.transcriber.0.is_none(),
                "expired warm model should be evicted after transcription ends"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m101_t6b_script_alignment_skips_transcriber_and_respects_cancel() {
        let dir = temp_root("script-align");
        let models_root = dir.join(MODELS_FOLDER);
        std::fs::create_dir_all(&models_root).expect("models root");
        let warm = Arc::new(Mutex::new(WarmPair::new()));
        let mut ignore = |_: usize, _: usize| {};

        // With a script hint and no models installed, run_transcription must fail immediately
        // asking for the word-timing helper rather than trying to load a transcriber.
        let not_cancelled = AtomicBool::new(false);
        let err = run_transcription(
            Some(&models_root),
            &warm,
            false,
            "whisper-tiny-en",
            "clip.wav",
            Some("Hello world".to_string()),
            "en",
            b"not-audio",
            &not_cancelled,
            &mut ignore,
        )
        .expect_err("missing aligner should fail");
        assert!(
            err.contains("word-timing helper"),
            "expected missing aligner error, got: {err}"
        );

        // Pre-set cancel flag short-circuits before checking or loading models.
        let cancelled = AtomicBool::new(true);
        let cancel_err = run_transcription(
            Some(&models_root),
            &warm,
            false,
            "whisper-tiny-en",
            "clip.wav",
            Some("Hello world".to_string()),
            "en",
            b"not-audio",
            &cancelled,
            &mut ignore,
        )
        .expect_err("cancelled run should fail");
        assert_eq!(cancel_err, "Transcription cancelled.");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m107_s12_empty_transcribe_cache_skips_ttl_lookup() {
        let mut pair = WarmPair::new();
        let now = Instant::now();
        let mut calls = 0_usize;
        assert_eq!(
            pair.evict_if_idle_with(now, || {
                calls += 1;
                IDLE_TTL
            }),
            None
        );
        assert_eq!(
            calls, 0,
            "empty warm cache must not invoke TTL/memory lookup"
        );

        let fake: Arc<Box<dyn Transcriber>> = Arc::new(Box::new(FakeTranscriber));
        pair.transcriber
            .put(PathBuf::from("/models/a"), false, fake, now);
        assert_eq!(
            pair.evict_if_idle_with(now, || {
                calls += 1;
                IDLE_TTL
            }),
            Some(IDLE_TTL)
        );
        assert_eq!(calls, 1, "non-empty warm cache must invoke TTL lookup");
    }
}
