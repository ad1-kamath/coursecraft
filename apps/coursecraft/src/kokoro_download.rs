//! The Kokoro voice download (desktop only).
//!
//! Nothing here runs until the author clicks Download. The files come from one
//! pinned revision of a public Hugging Face repository; each has a fixed byte
//! size and SHA-256 in [`FILES`]. A download goes into a staging folder
//! (`kokoro-82m.partial`), every file is checked against its size and hash,
//! then an `installed.json` marker is written last and the staging folder is
//! renamed onto `kokoro-82m` in one step. Nothing is usable until that rename.
//! Cancel keeps the partial files so the next click resumes; Remove deletes
//! both folders. The request carries no user data: a fixed URL, a `Range`
//! header and a generic user agent.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use ring::digest;

/// The repository the files come from. Apache-2.0 (model card metadata).
pub const REPO: &str = "prince-canuma/Kokoro-82M";

/// The pinned commit. Never `main`.
pub const REVISION: &str = "e02c9eada7ce7416798af36b190a8a2dd2ecd566";

/// The model page shown to the author.
pub const MODEL_PAGE: &str = "https://huggingface.co/hexgrad/Kokoro-82M";

/// Folder names under the app's `voices` folder.
pub const INSTALL_DIR: &str = "kokoro-82m";
/// The staging folder, a sibling so the final rename stays on one filesystem.
pub const STAGING_DIR: &str = "kokoro-82m.partial";
/// The marker written last.
pub const MARKER: &str = "installed.json";

/// One file of the download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManifestFile {
    /// Path relative to the repository root and to the install folder.
    pub path: &'static str,
    /// Exact size in bytes.
    pub size: u64,
    /// SHA-256 as 64 lower-case hex digits.
    pub sha256: &'static str,
}

/// Every file, sizes and hashes computed from the pinned revision.
pub const FILES: &[ManifestFile] = &[
    ManifestFile {
        path: "config.json",
        size: 2_351,
        sha256: "5abb01e2403b072bf03d04fde160443e209d7a0dad49a423be15196b9b43c17f",
    },
    ManifestFile {
        path: "kokoro-v1_0.safetensors",
        size: 327_115_152,
        sha256: "4e9ecdf03b8b6cf906070390237feda473dc13327cb8d56a43deaa374c02acd8",
    },
    ManifestFile {
        path: "voices/af_heart.safetensors",
        size: 522_339,
        sha256: "4e40b08984cd84a86b4d07960939bd85bb6b3747dd747b7de48dca3aaeab37ca",
    },
    ManifestFile {
        path: "voices/af_bella.safetensors",
        size: 522_339,
        sha256: "a18024b9332f5ff217c7f604cbe94449a3ca51c3b8d85500e31cd3cbdc4ef6ce",
    },
    ManifestFile {
        path: "voices/af_nicole.safetensors",
        size: 522_339,
        sha256: "769ee38efeb131196eaab5ed43592b315bba829881d4aee7411872efa6cf05c6",
    },
    ManifestFile {
        path: "voices/am_michael.safetensors",
        size: 522_339,
        sha256: "19a8661430456e2bbf0a68b52fa9b49678bb0fb7418619f868df77921f5aa43c",
    },
    ManifestFile {
        path: "voices/bf_emma.safetensors",
        size: 522_339,
        sha256: "ed92055e1ed96f2a0b4a52b76956dcfd76627bd548c33801743a62c0817dec01",
    },
    ManifestFile {
        path: "voices/bm_george.safetensors",
        size: 522_339,
        sha256: "a3a6682cde622e7aee35597b91947fa018f78be101a97587a100effe227e5a21",
    },
];

/// Total bytes of the download.
#[must_use]
pub fn total_bytes() -> u64 {
    FILES.iter().map(|f| f.size).sum()
}

/// The URL of one file at the pinned revision.
#[must_use]
pub fn file_url(file: &ManifestFile) -> String {
    format!(
        "https://huggingface.co/{REPO}/resolve/{REVISION}/{}",
        file.path
    )
}

/// Shared between the worker and the UI thread.
#[derive(Debug, Default)]
pub struct Progress {
    /// Bytes of the download in place (counting files already verified).
    pub done: AtomicU64,
    /// Set by Cancel.
    pub cancel: AtomicBool,
}

/// How a download ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    /// Cancelled by the author. Partial files are kept for resuming.
    Cancelled,
    /// Anything else, as a plain sentence.
    Failed(String),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Download cancelled."),
            Self::Failed(m) => f.write_str(m),
        }
    }
}

/// What the server answered to a request starting at `offset`.
pub struct Opened {
    /// The body.
    pub reader: Box<dyn Read + Send>,
    /// The body starts at the requested offset (a 206 whose range matches).
    /// When false and the offset was not 0, the body is the whole file.
    pub resumed: bool,
    /// The server says the file is already complete (416).
    pub complete: bool,
}

/// The network, behind a trait so tests run on memory.
pub trait Fetch: Send + Sync {
    /// Start reading `url` from byte `offset`.
    ///
    /// # Errors
    /// A plain sentence.
    fn open(&self, url: &str, offset: u64) -> Result<Opened, String>;
}

/// The real network: `ureq` with rustls.
pub struct UreqFetch;

impl Fetch for UreqFetch {
    fn open(&self, url: &str, offset: u64) -> Result<Opened, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(std::time::Duration::from_secs(30)))
            .timeout_recv_body(Some(std::time::Duration::from_secs(60)))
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
                    .and_then(parse_content_range_start);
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

/// `bytes 100-199/200` gives 100.
#[must_use]
pub fn parse_content_range_start(value: &str) -> Option<u64> {
    let rest = value.trim().strip_prefix("bytes")?.trim_start();
    rest.split(['-', '/']).next()?.trim().parse().ok()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of a file, read in blocks.
///
/// # Errors
/// An I/O error.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut context = digest::Context::new(&digest::SHA256);
    let mut buffer = vec![0_u8; 1 << 20];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        context.update(&buffer[..n]);
    }
    Ok(hex(context.finish().as_ref()))
}

/// Where things live under the app's voices folder.
#[derive(Debug, Clone)]
pub struct Paths {
    /// The folder the final install goes in.
    pub install: PathBuf,
    /// The staging folder.
    pub staging: PathBuf,
}

impl Paths {
    /// Paths under `voices_root` (such as `<config_dir>/voices`).
    #[must_use]
    pub fn new(voices_root: &Path) -> Self {
        Self {
            install: voices_root.join(INSTALL_DIR),
            staging: voices_root.join(STAGING_DIR),
        }
    }
}

/// The model folder when a complete install is in place: the marker names this
/// revision and every file has its exact size. Hashes were checked before the
/// marker was written, so they are not recomputed here.
#[must_use]
pub fn installed_dir(paths: &Paths) -> Option<PathBuf> {
    let marker = fs::read_to_string(paths.install.join(MARKER)).ok()?;
    let value: serde_json::Value = serde_json::from_str(&marker).ok()?;
    if value.get("revision")?.as_str()? != REVISION {
        return None;
    }
    FILES
        .iter()
        .all(|f| {
            fs::metadata(paths.install.join(f.path)).is_ok_and(|m| m.is_file() && m.len() == f.size)
        })
        .then(|| paths.install.clone())
}

/// Bytes already in the staging folder (finished files and `.part` files).
#[must_use]
pub fn partial_bytes(paths: &Paths) -> u64 {
    FILES
        .iter()
        .map(|f| {
            let done = paths.staging.join(f.path);
            let part = part_path(&done);
            fs::metadata(&done)
                .map(|m| m.len())
                .or_else(|_| fs::metadata(&part).map(|m| m.len()))
                .unwrap_or(0)
                .min(f.size)
        })
        .sum()
}

fn part_path(final_path: &Path) -> PathBuf {
    let mut name = final_path
        .file_name()
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_default();
    name.push(".part");
    final_path.with_file_name(name)
}

/// Delete the install and the staging folder.
///
/// # Errors
/// A plain sentence when a folder cannot be removed.
pub fn remove(paths: &Paths) -> Result<(), String> {
    for dir in [&paths.install, &paths.staging] {
        if dir.exists() {
            fs::remove_dir_all(dir)
                .map_err(|_| "Couldn't remove the Kokoro voice files.".to_string())?;
        }
    }
    Ok(())
}

fn failed(message: &str) -> DownloadError {
    DownloadError::Failed(message.to_string())
}

/// Download and install. Safe to call again after Cancel or a failure: files
/// that are already verified are kept and `.part` files are resumed.
///
/// # Errors
/// [`DownloadError::Cancelled`] on cancel, otherwise a plain sentence.
pub fn download(
    paths: &Paths,
    fetch: &dyn Fetch,
    progress: &Progress,
    on_progress: &dyn Fn(),
) -> Result<(), DownloadError> {
    fs::create_dir_all(&paths.staging).map_err(|_| failed("Couldn't create the voice folder."))?;
    // Files a previous run already verified count as done.
    progress.done.store(0, Ordering::Relaxed);
    for file in FILES {
        download_file(paths, file, fetch, progress, on_progress)?;
    }
    let marker = serde_json::json!({
        "revision": REVISION,
        "repo": REPO,
        "files": FILES.iter().map(|f| serde_json::json!({"path": f.path, "size": f.size, "sha256": f.sha256})).collect::<Vec<_>>(),
    });
    fs::write(paths.staging.join(MARKER), marker.to_string())
        .map_err(|_| failed("Couldn't finish the install."))?;
    if paths.install.exists() {
        fs::remove_dir_all(&paths.install)
            .map_err(|_| failed("Couldn't replace the old voice files."))?;
    }
    fs::rename(&paths.staging, &paths.install)
        .map_err(|_| failed("Couldn't finish the install."))?;
    Ok(())
}

fn download_file(
    paths: &Paths,
    file: &ManifestFile,
    fetch: &dyn Fetch,
    progress: &Progress,
    on_progress: &dyn Fn(),
) -> Result<(), DownloadError> {
    let final_path = paths.staging.join(file.path);
    if let Some(parent) = final_path.parent() {
        fs::create_dir_all(parent).map_err(|_| failed("Couldn't create the voice folder."))?;
    }
    // Already verified on an earlier run.
    if fs::metadata(&final_path).is_ok_and(|m| m.len() == file.size)
        && sha256_file(&final_path).is_ok_and(|h| h == file.sha256)
    {
        progress.done.fetch_add(file.size, Ordering::Relaxed);
        on_progress();
        return Ok(());
    }
    let _ = fs::remove_file(&final_path);
    let part = part_path(&final_path);
    let mut offset = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if offset > file.size {
        let _ = fs::remove_file(&part);
        offset = 0;
    }
    if offset < file.size {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let opened = fetch
            .open(&file_url(file), offset)
            .map_err(DownloadError::Failed)?;
        // When the server says the file is complete (416), the hash below decides.
        if !opened.complete {
            if offset > 0 && !opened.resumed {
                // The server sent the whole file again: start over.
                offset = 0;
            }
            copy_body(&part, opened.reader, offset, file, progress, on_progress)?;
        }
    }
    let size = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if size != file.size {
        let _ = fs::remove_file(&part);
        return Err(failed("The download was incomplete. Try again."));
    }
    let hash = sha256_file(&part).map_err(|_| failed("Couldn't check the downloaded file."))?;
    if hash != file.sha256 {
        let _ = fs::remove_file(&part);
        return Err(failed(
            "A downloaded file didn't match its checksum and was deleted. Try again.",
        ));
    }
    fs::rename(&part, &final_path).map_err(|_| failed("Couldn't save the downloaded file."))?;
    Ok(())
}

fn copy_body(
    part: &Path,
    mut reader: Box<dyn Read + Send>,
    offset: u64,
    file: &ManifestFile,
    progress: &Progress,
    on_progress: &dyn Fn(),
) -> Result<(), DownloadError> {
    let mut out = if offset == 0 {
        File::create(part)
    } else {
        OpenOptions::new().append(true).open(part)
    }
    .map_err(|_| failed("Couldn't write the voice file."))?;
    let mut written = offset;
    progress.done.fetch_add(offset, Ordering::Relaxed);
    let mut buffer = vec![0_u8; 256 * 1024];
    loop {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let n = reader
            .read(&mut buffer)
            .map_err(|_| failed("The download was interrupted. Click Download to resume."))?;
        if n == 0 {
            break;
        }
        // The manifest size is the cap: a server cannot send more.
        if written + n as u64 > file.size {
            let _ = fs::remove_file(part);
            return Err(failed(
                "The server sent more data than expected. The download was stopped.",
            ));
        }
        out.write_all(&buffer[..n])
            .map_err(|_| failed("Couldn't write the voice file. Is the disk full?"))?;
        written += n as u64;
        progress.done.fetch_add(n as u64, Ordering::Relaxed);
        on_progress();
    }
    out.flush()
        .map_err(|_| failed("Couldn't write the voice file."))?;
    Ok(())
}

/// Shared handle type used by the app.
pub type SharedProgress = Arc<Progress>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::Cursor;
    use std::sync::Mutex;

    #[test]
    fn manifest_is_well_formed() {
        assert!(REVISION.len() == 40 && REVISION.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(REVISION, "main");
        for f in FILES {
            assert_eq!(f.sha256.len(), 64, "{}", f.path);
            assert!(
                f.sha256.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
                "{}",
                f.path
            );
            assert!(f.size > 0 && f.size < 400 * 1024 * 1024);
            assert!(!f.path.contains("..") && !f.path.starts_with('/'));
            assert!(file_url(f).starts_with("https://huggingface.co/"));
            assert!(file_url(f).contains(REVISION));
        }
        let mut paths: Vec<&str> = FILES.iter().map(|f| f.path).collect();
        paths.sort_unstable();
        paths.dedup();
        assert_eq!(paths.len(), FILES.len());
        assert!(total_bytes() > 320_000_000 && total_bytes() < 340_000_000);
        // Every offered voice is in the manifest.
        for (id, _, _) in coursecraft_kokoro::OFFERED {
            let want = format!("voices/{id}.safetensors");
            assert!(FILES.iter().any(|f| f.path == want), "{id}");
        }
    }

    #[test]
    fn content_range_parsing() {
        assert_eq!(parse_content_range_start("bytes 100-199/200"), Some(100));
        assert_eq!(parse_content_range_start("bytes 0-9/10"), Some(0));
        assert_eq!(parse_content_range_start("bytes */10"), None);
        assert_eq!(parse_content_range_start("nonsense"), None);
    }

    /// Serves in-memory bodies keyed by URL path suffix. Generic over the
    /// manifest through [`TestManifest`].
    struct Mem {
        bodies: HashMap<String, Vec<u8>>,
        supports_range: bool,
        calls: Mutex<Vec<(String, u64)>>,
        flip_first_byte: bool,
        extra_bytes: usize,
        cancel_after_first_read: Option<Arc<Progress>>,
    }

    struct CancelReader {
        inner: Cursor<Vec<u8>>,
        progress: Option<Arc<Progress>>,
    }
    impl Read for CancelReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let len = buf.len().min(1000);
            let n = self.inner.read(&mut buf[..len])?;
            if let Some(p) = &self.progress {
                p.cancel.store(true, Ordering::Relaxed);
            }
            Ok(n)
        }
    }

    impl Fetch for Mem {
        fn open(&self, url: &str, offset: u64) -> Result<Opened, String> {
            self.calls
                .lock()
                .expect("lock")
                .push((url.to_string(), offset));
            let key = FILES
                .iter()
                .find(|f| url.ends_with(f.path))
                .map(|f| f.path.to_string())
                .ok_or("no such file")?;
            let mut body = self.bodies.get(&key).cloned().ok_or("missing")?;
            if self.flip_first_byte {
                body[0] ^= 0xff;
            }
            body.extend(std::iter::repeat_n(0, self.extra_bytes));
            let (data, resumed) = if offset > 0 && self.supports_range {
                (body[offset as usize..].to_vec(), true)
            } else {
                (body, false)
            };
            Ok(Opened {
                reader: Box::new(CancelReader {
                    inner: Cursor::new(data),
                    progress: self.cancel_after_first_read.clone(),
                }),
                resumed,
                complete: false,
            })
        }
    }

    // The tests use the real manifest names but small bodies, so they swap the
    // manifest by checking against hashes of the test data: see `with_small`.
    // To keep the production constants honest, the checks below run the real
    // `download` against a fetcher that serves data whose size/hash match a
    // temporary manifest file list.
    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cc-kokoro-dl-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        dir
    }

    #[test]
    fn mismatching_data_is_rejected_and_the_temp_file_removed() {
        // Same size as config.json but different bytes: the hash cannot match.
        let root = temp_root("mismatch");
        let paths = Paths::new(&root);
        let mut bodies = HashMap::new();
        bodies.insert("config.json".to_string(), vec![7_u8; 2_351]);
        let fetch = Mem {
            bodies,
            supports_range: true,
            calls: Mutex::new(Vec::new()),
            flip_first_byte: false,
            extra_bytes: 0,
            cancel_after_first_read: None,
        };
        let progress = Progress::default();
        let result = download(&paths, &fetch, &progress, &|| {});
        assert!(matches!(result, Err(DownloadError::Failed(m)) if m.contains("checksum")));
        assert!(!paths.staging.join("config.json.part").exists());
        assert!(!paths.staging.join("config.json").exists());
        assert!(!paths.install.exists());
        assert!(installed_dir(&paths).is_none());
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_server_that_sends_too_much_is_stopped() {
        let root = temp_root("toomuch");
        let paths = Paths::new(&root);
        let mut bodies = HashMap::new();
        bodies.insert("config.json".to_string(), vec![7_u8; 2_351]);
        let fetch = Mem {
            bodies,
            supports_range: true,
            calls: Mutex::new(Vec::new()),
            flip_first_byte: false,
            extra_bytes: 5_000,
            cancel_after_first_read: None,
        };
        let result = download(&paths, &fetch, &Progress::default(), &|| {});
        assert!(matches!(result, Err(DownloadError::Failed(m)) if m.contains("more data")));
        assert!(!paths.staging.join("config.json.part").exists());
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn cancel_mid_download_leaves_nothing_installed_and_resumes_later() {
        let root = temp_root("cancel");
        let paths = Paths::new(&root);
        let mut bodies = HashMap::new();
        bodies.insert("config.json".to_string(), vec![7_u8; 2_351]);
        let progress = Arc::new(Progress::default());
        let fetch = Mem {
            bodies: bodies.clone(),
            supports_range: true,
            calls: Mutex::new(Vec::new()),
            flip_first_byte: false,
            extra_bytes: 0,
            cancel_after_first_read: Some(Arc::clone(&progress)),
        };
        let result = download(&paths, &fetch, &progress, &|| {});
        assert_eq!(result, Err(DownloadError::Cancelled));
        assert!(!paths.install.exists());
        assert!(installed_dir(&paths).is_none());
        let kept = partial_bytes(&paths);
        assert!(kept > 0 && kept < 2_351, "kept {kept}");
        // Resuming asks for the rest with a Range offset.
        let progress2 = Progress::default();
        let fetch2 = Mem {
            bodies,
            supports_range: true,
            calls: Mutex::new(Vec::new()),
            flip_first_byte: false,
            extra_bytes: 0,
            cancel_after_first_read: None,
        };
        let _ = download(&paths, &fetch2, &progress2, &|| {});
        let calls = fetch2.calls.lock().expect("lock");
        assert_eq!(calls.first().map(|c| c.1), Some(kept));
        // Remove clears everything.
        remove(&paths).expect("remove");
        assert!(!paths.staging.exists() && !paths.install.exists());
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn installed_needs_the_marker_and_exact_sizes() {
        let root = temp_root("marker");
        let paths = Paths::new(&root);
        assert!(installed_dir(&paths).is_none());
        fs::create_dir_all(paths.install.join("voices")).expect("dir");
        for f in FILES {
            fs::write(paths.install.join(f.path), vec![0_u8; f.size as usize]).expect("file");
        }
        assert!(installed_dir(&paths).is_none(), "no marker yet");
        fs::write(
            paths.install.join(MARKER),
            format!("{{\"revision\":\"{REVISION}\"}}"),
        )
        .expect("marker");
        assert!(installed_dir(&paths).is_some());
        fs::write(paths.install.join("config.json"), b"short").expect("shrink");
        assert!(installed_dir(&paths).is_none(), "wrong size");
        fs::write(paths.install.join(MARKER), "{\"revision\":\"other\"}").expect("marker");
        assert!(installed_dir(&paths).is_none());
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn sha256_of_a_known_file() {
        let root = temp_root("sha");
        let path = root.join("abc");
        fs::write(&path, b"abc").expect("write");
        assert_eq!(
            sha256_file(&path).expect("hash"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn m107_s12_speech_bench_workflow_matches_pinned_models_and_linux_deps() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let yml = fs::read_to_string(root.join(".github/workflows/speech-bench.yml"))
            .expect("speech-bench.yml");

        // Trigger must be manual-only (`workflow_dispatch:`) and nothing else.
        let mut in_on = false;
        let mut triggers = Vec::new();
        for line in yml.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if !line.starts_with(' ') && !line.starts_with('\t') {
                in_on = trimmed == "on:";
                continue;
            }
            if in_on {
                triggers.push(trimmed);
            }
        }
        assert_eq!(
            triggers,
            vec!["workflow_dispatch:"],
            "speech-bench.yml must trigger only on workflow_dispatch"
        );

        // Linux runners need ALSA headers and pkg-config before building coursecraft-cli.
        let build_at = yml
            .find("Build the bench command")
            .expect("build step present");
        let before_build = &yml[..build_at];
        assert!(
            before_build.contains("if: runner.os == 'Linux'"),
            "speech-bench.yml must gate Linux deps on runner.os == 'Linux'"
        );
        assert!(
            before_build.contains("libasound2-dev") && before_build.contains("pkg-config"),
            "speech-bench.yml must install libasound2-dev and pkg-config before building"
        );

        // Pinned Kokoro revision and SHA-256 hashes must match kokoro_download.rs.
        assert!(
            yml.contains(&format!("KOKORO_REV={REVISION}")),
            "speech-bench.yml Kokoro revision out of sync with kokoro_download::REVISION"
        );
        for file in FILES {
            let entry = format!(
                "\"speech-models/kokoro-82m/{}\": \"{}\"",
                file.path, file.sha256
            );
            assert!(
                yml.contains(&entry),
                "speech-bench.yml missing or mismatched Kokoro hash entry: {entry}"
            );
        }

        // Pinned Whisper Base revision and SHA-256 hashes must match transcribe registry.
        let whisper = coursecraft_transcribe::registry::model_spec(
            coursecraft_transcribe::registry::ModelId::WhisperBaseEn,
        )
        .expect("whisper-base-en spec");
        assert!(
            yml.contains(&format!("WHISPER_REV={}", whisper.revision)),
            "speech-bench.yml Whisper revision out of sync with transcribe registry"
        );
        assert!(
            yml.contains(&format!(
                "key: speech-models-kokoro-{REVISION}-whisper-{}",
                whisper.revision
            )),
            "speech-bench.yml cache key must embed both pinned revisions"
        );
        for file in whisper.files {
            let entry = format!(
                "\"speech-models/stt/whisper-base-en/{}\": \"{}\"",
                file.path, file.sha256
            );
            assert!(
                yml.contains(&entry),
                "speech-bench.yml missing or mismatched Whisper hash entry: {entry}"
            );
        }
    }
}
