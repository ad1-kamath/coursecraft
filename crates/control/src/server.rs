//! Control channel TCP server and discovery file management.

use std::io::{BufRead, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use serde_json::Value as Json;

use crate::dispatch;
use crate::host::ControlHost;

const MAX_CONNECTIONS: usize = 8;
const MAX_LINE_BYTES: usize = 16 * 1024 * 1024; // 16 MiB
const PRE_AUTH_READ_TIMEOUT: Duration = Duration::from_secs(5);
const READ_TIMEOUT: Duration = Duration::from_secs(600); // 10 min
const WRITE_TIMEOUT: Duration = Duration::from_secs(60);

static DISCOVERY_TMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Server errors.
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to bind loopback address")]
    NotLoopback,
    #[error("failed to write discovery file: {0}")]
    Discovery(String),
}

/// Request forwarded from a client connection thread to the main thread.
pub struct ServerRequest {
    pub raw_json: Json,
    pub reply_tx: Sender<Json>,
}

/// Called from a connection thread after it queues a request, so an idle owner
/// (e.g. an egui app that only draws on input) wakes up and calls [`ControlServer::poll`].
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Control server that binds loopback and answers requests through [`poll`].
pub struct ControlServer {
    local_addr: SocketAddr,
    port: u16,
    token: String,
    pid: u32,
    config_dir: Option<PathBuf>,
    request_rx: Receiver<ServerRequest>,
    active_connections: Arc<AtomicUsize>,
    shutdown: Arc<AtomicBool>,
}

impl ControlServer {
    /// Bind an ephemeral port on `127.0.0.1` and start listening for control clients.
    ///
    /// # Errors
    /// Returns an error if socket binding or discovery file creation fails.
    pub fn start(config_dir: Option<&Path>) -> Result<Self, ServerError> {
        Self::start_with_waker(config_dir, None)
    }

    /// Like [`ControlServer::start`], calling `waker` whenever a request is queued.
    ///
    /// # Errors
    /// Returns an error if socket binding or discovery file creation fails.
    pub fn start_with_waker(
        config_dir: Option<&Path>,
        waker: Option<Waker>,
    ) -> Result<Self, ServerError> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        if !addr.ip().is_loopback() {
            return Err(ServerError::NotLoopback);
        }
        let port = addr.port();
        let token = generate_token()?;
        let pid = std::process::id();

        if let Some(dir) = config_dir {
            write_discovery_file(dir, port, &token, pid)
                .map_err(|e| ServerError::Discovery(e.to_string()))?;
        }

        let (request_tx, request_rx) = channel::<ServerRequest>();
        let active_connections = Arc::new(AtomicUsize::new(0));
        let shutdown = Arc::new(AtomicBool::new(false));

        let shutdown_accept = shutdown.clone();
        let active_accept = active_connections.clone();

        std::thread::spawn(move || {
            accept_loop(listener, request_tx, active_accept, shutdown_accept, waker);
        });

        Ok(Self {
            local_addr: addr,
            port,
            token,
            pid,
            config_dir: config_dir.map(Path::to_path_buf),
            request_rx,
            active_connections,
            shutdown,
        })
    }

    /// Bound socket address.
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Bound port number.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Number of active client connections.
    #[must_use]
    pub fn active_connections(&self) -> usize {
        self.active_connections.load(Ordering::SeqCst)
    }

    /// Authentication token required in request params.
    #[must_use]
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Process all pending client requests on the current thread using `host`.
    ///
    /// Returns the number of requests answered.
    pub fn poll(&self, host: &mut dyn ControlHost) -> usize {
        let mut count = 0;
        while let Ok(req) = self.request_rx.try_recv() {
            let response = dispatch(host, &req.raw_json, &self.token);
            let _ = req.reply_tx.send(response);
            count += 1;
        }
        count
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        // Wake up accept thread by connecting
        let _ = TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], self.port)));

        // Remove discovery file if it contains our pid
        if let Some(ref dir) = self.config_dir {
            let path = dir.join("control.json");
            if let Ok(text) = std::fs::read_to_string(&path)
                && let Ok(val) = serde_json::from_str::<Json>(&text)
                && val.get("pid").and_then(Json::as_u64) == Some(u64::from(self.pid))
            {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

fn accept_loop(
    listener: TcpListener,
    request_tx: Sender<ServerRequest>,
    active_connections: Arc<AtomicUsize>,
    shutdown: Arc<AtomicBool>,
    waker: Option<Waker>,
) {
    for stream_res in listener.incoming() {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream_res else {
            continue;
        };
        if active_connections.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
            // Drop connection when limit is reached
            continue;
        }

        active_connections.fetch_add(1, Ordering::SeqCst);
        let active = active_connections.clone();
        let tx = request_tx.clone();
        let waker = waker.clone();

        std::thread::spawn(move || {
            handle_connection(stream, tx, waker);
            active.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

fn handle_connection(
    mut stream: TcpStream,
    request_tx: Sender<ServerRequest>,
    waker: Option<Waker>,
) {
    let _ = stream.set_read_timeout(Some(PRE_AUTH_READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
    let _ = stream.set_nodelay(true);

    let reader_stream = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let mut reader = std::io::BufReader::new(reader_stream);
    let mut line_buf = String::new();
    let mut authenticated = false;

    loop {
        match read_line_capped(&mut reader, &mut line_buf) {
            Ok(Some(())) => {
                let trimmed = line_buf.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let raw_json: Json = match serde_json::from_str(trimmed) {
                    Ok(j) => j,
                    Err(e) => {
                        let err_resp = serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": Json::Null,
                            "error": {
                                "code": crate::dispatch::CODE_PARSE_ERROR,
                                "message": format!("parse error: {e}")
                            }
                        });
                        let mut out = serde_json::to_string(&err_resp).unwrap_or_default();
                        out.push('\n');
                        let _ = stream.write_all(out.as_bytes());
                        let _ = stream.flush();
                        continue;
                    }
                };

                let (reply_tx, reply_rx) = channel::<Json>();
                if request_tx
                    .send(ServerRequest { raw_json, reply_tx })
                    .is_err()
                {
                    break;
                }
                if let Some(wake) = &waker {
                    wake();
                }

                match reply_rx.recv() {
                    Ok(reply) => {
                        if !authenticated {
                            let err_code = reply
                                .get("error")
                                .and_then(|e| e.get("code"))
                                .and_then(Json::as_i64);
                            let pre_auth_rejected = matches!(
                                err_code,
                                Some(c)
                                    if c == i64::from(crate::dispatch::CODE_UNAUTHORIZED)
                                        || c == i64::from(crate::dispatch::CODE_INVALID_REQUEST)
                            );
                            if !pre_auth_rejected {
                                authenticated = true;
                                let _ = reader.get_ref().set_read_timeout(Some(READ_TIMEOUT));
                            }
                        }
                        let mut out = match serde_json::to_string(&reply) {
                            Ok(s) => s,
                            Err(_) => break,
                        };
                        out.push('\n');
                        if stream.write_all(out.as_bytes()).is_err() || stream.flush().is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            Ok(None) => break, // Clean EOF
            Err(e) => {
                // Only report the 16 MiB error when the line actually exceeded the cap;
                // read timeouts and other I/O errors close cleanly.
                let is_oversized =
                    e.kind() == std::io::ErrorKind::InvalidData && e.to_string().contains("16 MiB");
                if is_oversized {
                    let err_resp = serde_json::json!({
                        "jsonrpc": "2.0",
                        "id": Json::Null,
                        "error": {
                            "code": crate::dispatch::CODE_PARSE_ERROR,
                            "message": "line exceeded 16 MiB limit"
                        }
                    });
                    let mut out = serde_json::to_string(&err_resp).unwrap_or_default();
                    out.push('\n');
                    let _ = stream.write_all(out.as_bytes());
                    let _ = stream.flush();
                }
                break;
            }
        }
    }
}

/// Read a single `\n`-terminated line into `buf`, capping at 16 MiB.
///
/// Returns `Ok(None)` on clean EOF with no buffered bytes.
///
/// # Errors
/// Returns [`std::io::Error`] on I/O failure, invalid UTF-8, or if the line exceeds 16 MiB.
pub fn read_line_capped<R: BufRead>(
    reader: &mut R,
    buf: &mut String,
) -> std::io::Result<Option<()>> {
    buf.clear();
    let mut raw = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if raw.is_empty() {
                return Ok(None);
            }
            let s = String::from_utf8(raw)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            *buf = s;
            return Ok(Some(()));
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let consume_len = pos + 1;
            if raw.len() + consume_len > MAX_LINE_BYTES {
                reader.consume(consume_len);
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "line exceeded 16 MiB limit",
                ));
            }
            raw.extend_from_slice(&available[..consume_len]);
            reader.consume(consume_len);
            let s = String::from_utf8(raw)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            *buf = s;
            return Ok(Some(()));
        }
        let len = available.len();
        if raw.len() + len > MAX_LINE_BYTES {
            reader.consume(len);
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "line exceeded 16 MiB limit",
            ));
        }
        raw.extend_from_slice(available);
        reader.consume(len);
    }
}

fn generate_token() -> Result<String, ServerError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| {
        ServerError::Io(std::io::Error::other(format!(
            "failed to generate control token: {e}"
        )))
    })?;
    let mut s = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    Ok(s)
}

fn write_discovery_file(
    config_dir: &Path,
    port: u16,
    token: &str,
    pid: u32,
) -> Result<(), std::io::Error> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(config_dir)?;
        std::fs::set_permissions(config_dir, std::fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(config_dir)?;
    }

    let counter = DISCOVERY_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let target = config_dir.join("control.json");
    let tmp = config_dir.join(format!("control.json.tmp-{pid}-{counter}"));

    let data = serde_json::json!({
        "port": port,
        "token": token,
        "pid": pid,
        "version": env!("CARGO_PKG_VERSION"),
    });
    let text = serde_json::to_string_pretty(&data)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp)?;
    let res = (|| -> Result<(), std::io::Error> {
        file.write_all(text.as_bytes())?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, &target)?;
        Ok(())
    })();

    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// File that, placed beside the executable, turns on portable mode.
pub const PORTABLE_MARKER: &str = "portable.txt";

/// Folder beside the executable that holds settings and autosaves in portable mode.
pub const PORTABLE_DATA_DIR: &str = "CourseCraftData";

/// Where this run keeps its settings, recent files, templates and crash-recovery autosaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigLocation {
    /// The folder to use, or `None` when no folder could be found.
    pub dir: Option<PathBuf>,
    /// Plain-language notice for the status bar (portable folder not writable).
    pub notice: Option<String>,
}

/// Whether `exe` has the portable marker beside it.
#[must_use]
pub fn is_portable_exe(exe: &Path) -> bool {
    exe.parent()
        .is_some_and(|dir| dir.join(PORTABLE_MARKER).is_file())
}

/// Whether `dir` exists (or can be created) and accepts a new file.
fn dir_is_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".coursecraft-write-check");
    let ok = std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Determine the default application configuration directory from environment variables.
#[must_use]
pub fn config_dir_from_env() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Library/Application Support/CourseCraft"))
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("CourseCraft"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(|xdg| PathBuf::from(xdg).join("coursecraft"))
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config/coursecraft"))
            })
    }
}

/// Choose the settings folder for a run of `exe`.
///
/// With `portable.txt` beside the executable, settings live in `CourseCraftData` beside it,
/// so the whole folder can be moved with its settings. When that folder can't be written
/// (for example on a read-only drive), the normal per-user folder is used and a notice says so.
/// Without the marker, the normal per-user folder (`normal`) is used.
#[must_use]
pub fn resolve_config_location(exe: Option<&Path>, normal: Option<PathBuf>) -> ConfigLocation {
    let Some(exe) = exe.filter(|exe| is_portable_exe(exe)) else {
        return ConfigLocation {
            dir: normal,
            notice: None,
        };
    };
    let Some(portable) = exe.parent().map(|dir| dir.join(PORTABLE_DATA_DIR)) else {
        return ConfigLocation {
            dir: normal,
            notice: None,
        };
    };
    if dir_is_writable(&portable) {
        ConfigLocation {
            dir: Some(portable),
            notice: None,
        }
    } else {
        ConfigLocation {
            dir: normal,
            notice: Some(format!(
                "Portable mode: couldn't write to {}, so settings are kept in your user folder instead.",
                portable.display()
            )),
        }
    }
}

/// The settings folder for this run: portable when `portable.txt` sits beside the program,
/// otherwise the normal per-user folder from [`config_dir_from_env`].
#[must_use]
pub fn config_location() -> ConfigLocation {
    let exe = std::env::current_exe().ok();
    resolve_config_location(exe.as_deref(), config_dir_from_env())
}

/// Standard configuration directory resolution for CourseCraft.
#[must_use]
pub fn default_config_dir() -> Option<PathBuf> {
    config_location().dir
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use std::io::BufReader;

    #[test]
    fn read_line_capped_handles_multibyte_char_across_8kib_boundary() {
        let mut raw = vec![b'a'; 8191];
        raw.extend_from_slice("é".as_bytes());
        raw.push(b'\n');

        let mut reader = BufReader::with_capacity(8192, raw.as_slice());
        let mut line = String::new();
        let res = read_line_capped(&mut reader, &mut line).expect("should read line");
        assert_eq!(res, Some(()));
        assert_eq!(line.len(), 8194);
        assert!(line.ends_with("é\n"));
    }

    #[test]
    fn m52_b17_portable_marker_resolves_to_coursecraft_data_dir() {
        let dir = std::env::temp_dir().join(format!(
            "coursecraft-control-portable-on-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let exe = dir.join("coursecraft.exe");
        std::fs::write(dir.join(PORTABLE_MARKER), "portable").expect("marker");
        let normal = dir.join("appdata");
        let loc = resolve_config_location(Some(&exe), Some(normal));
        assert_eq!(loc.dir, Some(dir.join(PORTABLE_DATA_DIR)));
        assert_eq!(loc.notice, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m52_b17_without_portable_marker_uses_normal_config_dir() {
        let dir = std::env::temp_dir().join(format!(
            "coursecraft-control-portable-off-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let exe = dir.join("coursecraft.exe");
        let normal = dir.join("appdata");
        let loc = resolve_config_location(Some(&exe), Some(normal.clone()));
        assert_eq!(loc.dir, Some(normal));
        assert_eq!(loc.notice, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m53_b43_discovery_file_is_0600_and_pre_auth_idle_times_out() {
        use std::io::Read;

        let dir = std::env::temp_dir().join(format!(
            "coursecraft-control-b43-server-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);

        let server = ControlServer::start(Some(&dir)).expect("start server");
        let control_path = dir.join("control.json");
        assert!(control_path.is_file());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = std::fs::metadata(&dir)
                .expect("dir metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dir_mode, 0o700, "config_dir must be 0o700");

            let file_mode = std::fs::metadata(&control_path)
                .expect("control.json metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(file_mode, 0o600, "control.json must be 0o600");
        }

        // Connect and stay idle without authenticating; server should close after PRE_AUTH_READ_TIMEOUT (5s).
        let mut idle_stream =
            TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], server.port()))).expect("connect");
        idle_stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .expect("set read timeout");

        // Also verify an unauthenticated invalid JSON-RPC request (-32600, checked before token
        // verification) does NOT upgrade the connection to the 600s authenticated timeout.
        let mut invalid_req_stream =
            TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], server.port())))
                .expect("connect invalid_req");
        invalid_req_stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("set invalid_req read timeout");
        invalid_req_stream
            .write_all(b"{}\n")
            .expect("write invalid request");
        invalid_req_stream.flush().expect("flush invalid request");

        let mut host = crate::HeadlessHost::new(coursecraft_engine::Session::blank("Auth"), None);
        let poll_deadline = std::time::Instant::now() + Duration::from_secs(2);
        while server.poll(&mut host) == 0 {
            assert!(
                std::time::Instant::now() < poll_deadline,
                "timed out waiting for server to receive invalid request"
            );
            std::thread::sleep(Duration::from_millis(10));
        }

        let mut invalid_reader = BufReader::new(invalid_req_stream);
        let mut err_line = String::new();
        invalid_reader
            .read_line(&mut err_line)
            .expect("read invalid request reply");
        let err_json: Json = serde_json::from_str(&err_line).expect("parse reply");
        assert_eq!(
            err_json["error"]["code"],
            i64::from(crate::dispatch::CODE_INVALID_REQUEST)
        );

        let start = std::time::Instant::now();
        let mut response = String::new();
        let bytes_read = idle_stream
            .read_to_string(&mut response)
            .expect("idle pre-auth connection should close cleanly");
        let mut invalid_tail = String::new();
        let tail_bytes = invalid_reader
            .read_to_string(&mut invalid_tail)
            .expect("unauthenticated invalid-request connection should still time out after 5s");
        let elapsed = start.elapsed();

        assert_eq!(bytes_read, 0, "unexpected error payload: {response:?}");
        assert_eq!(
            tail_bytes, 0,
            "unexpected trailing payload after invalid request timeout: {invalid_tail:?}"
        );
        // The server closes idle pre-auth connections after 5 s (measured
        // about that here); this is a wide hang guard around that timeout.
        assert!(
            elapsed < Duration::from_secs(60),
            "pre-auth idle connection took too long to close: {elapsed:?}"
        );

        drop(server);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
