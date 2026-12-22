//! Speech made by the voices already installed in the operating system.
//!
//! This is the desktop half of the Narration from Text "This computer"
//! source. The editor crate only asks (`ListSystemVoices`,
//! `SpeakWithSystemVoice`); this module runs a separate program per platform:
//!
//! - macOS: the built-in `/usr/bin/say`.
//! - Windows: `powershell.exe` with `System.Speech`.
//! - Linux: `espeak-ng`, only ever run as its own program (never linked).
//!
//! The text always goes through a temporary file, and the voice and paths go
//! as separate argv elements or environment variables, never through a shell
//! and never spliced into a script. Everything the programs print or write is
//! hostile: lists skip lines that do not parse, the produced WAV file is
//! checked before it is used, and every failure is a plain sentence.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use coursecraft_ui_egui::SystemVoice;

/// How long one narration may take before the program is killed.
pub const SPEECH_TIMEOUT: Duration = Duration::from_secs(60);

/// How long listing the voices may take.
pub const LIST_TIMEOUT: Duration = Duration::from_secs(20);

/// Largest WAV file accepted (32 MiB; 4,000 characters is about 12 MB).
pub const MAX_WAV_BYTES: u64 = 32 * 1024 * 1024;

/// Most bytes of a voice list read from a program.
const MAX_LIST_BYTES: usize = 1024 * 1024;

/// Longest voice id accepted.
const MAX_VOICE_ID_CHARS: usize = 200;

/// The text limit, the same one the AI provider source uses.
const MAX_TEXT_CHARS: usize = coursecraft_ai::MAX_SPEECH_CHARS;

const MSG_MISSING_ESPEAK: &str = "Install espeak-ng to use this computer's voice";
const MSG_NO_VOICES: &str = "Couldn't read the voices on this computer.";
const MSG_SPEAK_FAILED: &str = "This computer's voice couldn't make the audio. Try another voice.";
const MSG_TIMEOUT: &str = "This computer's voice took too long and was stopped. Try shorter text.";
const MSG_CANCELLED: &str = "Cancelled.";
const MSG_TOO_BIG: &str = "The audio came out too large. Try shorter text.";

/// Which speech program this platform uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// macOS `say`.
    Say,
    /// Windows PowerShell with `System.Speech`.
    PowerShell,
    /// Linux `espeak-ng`.
    Espeak,
}

impl Backend {
    /// The program for the platform this build runs on.
    #[must_use]
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Say
        } else if cfg!(target_os = "windows") {
            Self::PowerShell
        } else {
            Self::Espeak
        }
    }
}

/// A program to run: no shell, text never in the arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeechCommand {
    /// The program to start.
    pub program: String,
    /// Its arguments, one element each.
    pub args: Vec<OsString>,
    /// Extra environment variables.
    pub envs: Vec<(String, OsString)>,
}

/// The Windows script that lists voices. It has no input from the author.
pub const POWERSHELL_LIST_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Speech
$s = New-Object System.Speech.Synthesis.SpeechSynthesizer
foreach ($v in $s.GetInstalledVoices()) {
  if ($v.Enabled) {
    $i = $v.VoiceInfo
    Write-Output ($i.Name + [char]9 + $i.Culture.Name)
  }
}
$s.Dispose()
";

/// The Windows script that makes the audio. The voice, the text file and the
/// output file arrive in environment variables, so no author text is ever part
/// of the script.
pub const POWERSHELL_SPEAK_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
$s = New-Object System.Speech.Synthesis.SpeechSynthesizer
try {
  $s.SelectVoice($env:CC_VOICE)
  $s.SetOutputToWaveFile($env:CC_OUT)
  $text = [System.IO.File]::ReadAllText($env:CC_TEXT, [System.Text.Encoding]::UTF8)
  $s.Speak($text)
} finally {
  $s.Dispose()
}
";

fn powershell_args(script: &str) -> Vec<OsString> {
    ["-NoProfile", "-NonInteractive", "-Command", script]
        .iter()
        .map(OsString::from)
        .collect()
}

/// The command that lists the installed voices.
#[must_use]
pub fn list_command(backend: Backend) -> SpeechCommand {
    match backend {
        Backend::Say => SpeechCommand {
            program: "/usr/bin/say".to_string(),
            args: vec![OsString::from("-v"), OsString::from("?")],
            envs: Vec::new(),
        },
        Backend::PowerShell => SpeechCommand {
            program: "powershell.exe".to_string(),
            args: powershell_args(POWERSHELL_LIST_SCRIPT),
            envs: Vec::new(),
        },
        Backend::Espeak => SpeechCommand {
            program: "espeak-ng".to_string(),
            args: vec![OsString::from("--voices")],
            envs: Vec::new(),
        },
    }
}

/// The command that writes `wav` from the text in `text_file`.
#[must_use]
pub fn speak_command(backend: Backend, voice: &str, text_file: &Path, wav: &Path) -> SpeechCommand {
    match backend {
        Backend::Say => SpeechCommand {
            program: "/usr/bin/say".to_string(),
            args: vec![
                OsString::from("-v"),
                OsString::from(voice),
                OsString::from("-o"),
                wav.as_os_str().to_owned(),
                OsString::from("--file-format=WAVE"),
                OsString::from("--data-format=LEI16@22050"),
                OsString::from("-f"),
                text_file.as_os_str().to_owned(),
            ],
            envs: Vec::new(),
        },
        Backend::PowerShell => SpeechCommand {
            program: "powershell.exe".to_string(),
            args: powershell_args(POWERSHELL_SPEAK_SCRIPT),
            envs: vec![
                ("CC_VOICE".to_string(), OsString::from(voice)),
                ("CC_TEXT".to_string(), text_file.as_os_str().to_owned()),
                ("CC_OUT".to_string(), wav.as_os_str().to_owned()),
            ],
        },
        Backend::Espeak => SpeechCommand {
            program: "espeak-ng".to_string(),
            args: vec![
                OsString::from("-v"),
                OsString::from(voice),
                OsString::from("-w"),
                wav.as_os_str().to_owned(),
                OsString::from("-f"),
                text_file.as_os_str().to_owned(),
            ],
            envs: Vec::new(),
        },
    }
}

/// Reject a voice id that could be taken for an option or that holds control
/// characters. Ids come from the list, but the preference file is hostile too.
///
/// # Errors
/// Returns a plain sentence when the id is unusable.
pub fn check_voice_id(voice: &str) -> Result<&str, String> {
    let voice = voice.trim();
    if voice.is_empty()
        || voice.starts_with('-')
        || voice.chars().count() > MAX_VOICE_ID_CHARS
        || voice.chars().any(char::is_control)
    {
        return Err("Choose a voice.".to_string());
    }
    Ok(voice)
}

fn push_voice(voices: &mut Vec<SystemVoice>, id: &str, label: &str, locale: &str) {
    let id = id.trim();
    let label = label.trim();
    if id.is_empty()
        || label.is_empty()
        || check_voice_id(id).is_err()
        || label.chars().any(char::is_control)
        || voices.len() >= coursecraft_ui_egui::system_voice::MAX_SYSTEM_VOICES
        || voices.iter().any(|known| known.id == id)
    {
        return;
    }
    let locale: String = locale
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(16)
        .collect();
    voices.push(SystemVoice {
        id: id.to_string(),
        label: label.to_string(),
        locale,
    });
}

/// True for `en_US`, `kn_IN`, `zh-Hans_CN` style locale tokens.
fn looks_like_locale(token: &str) -> bool {
    let Some((language, region)) = token.split_once('_') else {
        return false;
    };
    (2..=3).contains(&language.len())
        && language.chars().all(|c| c.is_ascii_lowercase())
        && !region.is_empty()
        && region.len() <= 8
        && region
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Parse `say -v '?'`. A line is `Name   locale   # sample sentence`; the name
/// may hold spaces and parentheses (`Eddy (English (US))`). Bad lines are skipped.
#[must_use]
pub fn parse_say_voices(output: &str) -> Vec<SystemVoice> {
    let mut voices = Vec::new();
    for line in output.lines() {
        let before_sample = line.split('#').next().unwrap_or("");
        let mut parts = before_sample.trim_end().rsplitn(2, char::is_whitespace);
        let Some(locale) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        if !looks_like_locale(locale) {
            continue;
        }
        push_voice(&mut voices, name, name, locale);
    }
    voices
}

/// Parse `espeak-ng --voices`: a header row, then
/// `Pty Language Age/Gender VoiceName File Other`. The language code selects
/// the voice; the name has `_` for spaces.
#[must_use]
pub fn parse_espeak_voices(output: &str) -> Vec<SystemVoice> {
    let mut voices = Vec::new();
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 4 || !tokens[0].chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let language = tokens[1];
        if !language
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '+')
        {
            continue;
        }
        let name = tokens[3].replace('_', " ");
        push_voice(&mut voices, language, &name, language);
    }
    voices
}

/// Parse the PowerShell list: one `Name<TAB>Culture` line per voice.
#[must_use]
pub fn parse_powershell_voices(output: &str) -> Vec<SystemVoice> {
    let mut voices = Vec::new();
    for line in output.trim_start_matches('\u{feff}').lines() {
        let line = line.trim_end_matches('\r');
        let Some((name, culture)) = line.split_once('\t') else {
            continue;
        };
        push_voice(&mut voices, name, name, &culture.replace('-', "_"));
    }
    voices
}

fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let slice = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Check a WAV file: RIFF/WAVE, a PCM 8 or 16-bit `fmt ` chunk, and a
/// non-empty `data` chunk. Other chunks (such as the `FLLR` padding macOS
/// writes) are skipped, with every offset bounds-checked.
///
/// # Errors
/// Returns a plain sentence when the file is not usable audio.
pub fn validate_wav(bytes: &[u8]) -> Result<(), String> {
    let bad = || "The voice didn't produce usable audio.".to_string();
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad());
    }
    let mut pos = 12_usize;
    let mut format_ok = false;
    while pos.saturating_add(8) <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = read_u32(bytes, pos + 4).ok_or_else(bad)? as usize;
        let body = pos + 8;
        if id == b"fmt " {
            let tag = read_u16(bytes, body).ok_or_else(bad)?;
            let channels = read_u16(bytes, body + 2).ok_or_else(bad)?;
            let rate = read_u32(bytes, body + 4).ok_or_else(bad)?;
            let bits = read_u16(bytes, body + 14).ok_or_else(bad)?;
            format_ok = tag == 1
                && (1..=2).contains(&channels)
                && (8_000..=96_000).contains(&rate)
                && (bits == 8 || bits == 16);
        } else if id == b"data" {
            // Some writers leave the size at 0 or too big while streaming;
            // what matters is that real samples follow.
            let available = bytes.len().saturating_sub(body);
            return if format_ok && size > 0 && available > 0 {
                Ok(())
            } else {
                Err(bad())
            };
        }
        // Chunks are padded to an even length.
        let step = size.checked_add(size & 1).ok_or_else(bad)?;
        pos = body.checked_add(step).ok_or_else(bad)?;
    }
    Err(bad())
}

/// Why a program run did not give a normal result.
#[derive(Debug, PartialEq, Eq)]
enum RunError {
    /// The program is not installed.
    NotFound,
    /// It was killed after the timeout.
    Timeout,
    /// The author cancelled.
    Cancelled,
    /// It wrote more than allowed.
    TooBig,
    /// It could not start, or exited with an error.
    Failed,
}

/// Run `command` to completion with a timeout, watching `cancel`. Standard
/// output is captured (up to `MAX_LIST_BYTES`) when `capture` is set. When
/// `watch_file` is given, the run is killed if that file grows past
/// `MAX_WAV_BYTES`.
fn run(
    command: &SpeechCommand,
    capture: bool,
    timeout: Duration,
    cancel: &AtomicBool,
    watch_file: Option<&Path>,
) -> Result<Vec<u8>, RunError> {
    let mut process = Command::new(&command.program);
    process
        .args(&command.args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(if capture {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    for (key, value) in &command.envs {
        process.env(key, value);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console flashes up behind the editor.
        process.creation_flags(0x0800_0000);
    }
    let mut child = process.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            RunError::NotFound
        } else {
            RunError::Failed
        }
    })?;
    let reader = child.stdout.take().map(|stdout| {
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = stdout.take(MAX_LIST_BYTES as u64 + 1).read_to_end(&mut out);
            out
        })
    });
    let deadline = Instant::now() + timeout;
    let outcome = loop {
        if cancel.load(Ordering::Relaxed) {
            break Err(RunError::Cancelled);
        }
        if Instant::now() >= deadline {
            break Err(RunError::Timeout);
        }
        if let Some(file) = watch_file
            && std::fs::metadata(file).is_ok_and(|meta| meta.len() > MAX_WAV_BYTES)
        {
            break Err(RunError::TooBig);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                break if status.success() {
                    Ok(())
                } else {
                    Err(RunError::Failed)
                };
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
            Err(_) => break Err(RunError::Failed),
        }
    };
    if outcome.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let out = reader
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    outcome.map(|()| out)
}

/// List the installed voices, or say plainly why there are none.
///
/// # Errors
/// Returns a sentence for the window: a missing program, or no voices.
pub fn list_voices(backend: Backend) -> Result<Vec<SystemVoice>, String> {
    let never = AtomicBool::new(false);
    let command = list_command(backend);
    let out = run(&command, true, LIST_TIMEOUT, &never, None).map_err(|error| match error {
        RunError::NotFound if backend == Backend::Espeak => MSG_MISSING_ESPEAK.to_string(),
        _ => MSG_NO_VOICES.to_string(),
    })?;
    if out.len() > MAX_LIST_BYTES {
        return Err(MSG_NO_VOICES.to_string());
    }
    let text = String::from_utf8_lossy(&out);
    let voices = match backend {
        Backend::Say => parse_say_voices(&text),
        Backend::PowerShell => parse_powershell_voices(&text),
        Backend::Espeak => parse_espeak_voices(&text),
    };
    if voices.is_empty() {
        return Err("No voices are installed on this computer.".to_string());
    }
    Ok(voices)
}

/// A private temporary folder, removed (with everything in it) on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<Self, String> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "coursecraft-speech-{}-{nanos}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        // `mut` is needed only where the unix mode below is set.
        #[allow(unused_mut)]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&path)
            .map_err(|_| MSG_SPEAK_FAILED.to_string())?;
        Ok(Self(path))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Make a WAV file of `text` with `voice`. Runs on a worker thread; `cancel`
/// stops it and kills the program.
///
/// # Errors
/// Returns a plain sentence for the window on any failure.
pub fn synthesize(
    backend: Backend,
    text: &str,
    voice: &str,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let voice = check_voice_id(voice)?;
    if text.trim().is_empty() {
        return Err("Type the words to speak.".to_string());
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err("Shorten the text to fit the character limit".to_string());
    }
    let dir = TempDir::new()?;
    let text_file = dir.0.join("text.txt");
    let wav = dir.0.join("speech.wav");
    std::fs::write(&text_file, text).map_err(|_| MSG_SPEAK_FAILED.to_string())?;
    let command = speak_command(backend, voice, &text_file, &wav);
    run(&command, false, SPEECH_TIMEOUT, cancel, Some(&wav)).map_err(|error| match error {
        RunError::NotFound if backend == Backend::Espeak => MSG_MISSING_ESPEAK.to_string(),
        RunError::Timeout => MSG_TIMEOUT.to_string(),
        RunError::Cancelled => MSG_CANCELLED.to_string(),
        RunError::TooBig => MSG_TOO_BIG.to_string(),
        RunError::NotFound | RunError::Failed => MSG_SPEAK_FAILED.to_string(),
    })?;
    let size = std::fs::metadata(&wav)
        .map_err(|_| MSG_SPEAK_FAILED.to_string())?
        .len();
    if size > MAX_WAV_BYTES {
        return Err(MSG_TOO_BIG.to_string());
    }
    let bytes = std::fs::read(&wav).map_err(|_| MSG_SPEAK_FAILED.to_string())?;
    validate_wav(&bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    const SAY_SAMPLE: &str = "\
Albert              en_US    # Hello! My name is Albert.
Eddy (English (US)) en_US    # Hello! My name is Eddy.
Carmit              he_IL    # שלום, שמי כרמית.
Bad News            en_US    # Hello! My name is Bad News.
this line is junk

Nolocale            #
-Evil               en_US    # leading dash
Albert              en_US    # duplicate
";

    #[test]
    fn say_list_parses_names_with_spaces_and_skips_junk() {
        let voices = parse_say_voices(SAY_SAMPLE);
        let names: Vec<&str> = voices.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(
            names,
            ["Albert", "Eddy (English (US))", "Carmit", "Bad News"]
        );
        assert_eq!(voices[1].locale, "en_US");
        assert_eq!(voices[1].label, "Eddy (English (US))");
    }

    const ESPEAK_SAMPLE: &str = "\
Pty Language       Age/Gender VoiceName          File                 Other Languages
 5  af              --/M      Afrikaans          gmw/af
 5  en-gb           --/M      English_(Great_Britain) gmw/en-GB-x-rp  (en 2)
 2  zh-yue          --/M      Chinese_(Cantonese) sit/yue
junk
 x  bad             --/M      Nope               a/b
";

    #[test]
    fn espeak_list_skips_the_header_and_junk() {
        let voices = parse_espeak_voices(ESPEAK_SAMPLE);
        assert_eq!(voices.len(), 3);
        assert_eq!(voices[0].id, "af");
        assert_eq!(voices[0].label, "Afrikaans");
        assert_eq!(voices[1].id, "en-gb");
        assert_eq!(voices[1].label, "English (Great Britain)");
    }

    #[test]
    fn powershell_list_reads_tab_lines_and_a_byte_order_mark() {
        let sample = "\u{feff}Microsoft David Desktop\ten-US\r\nMicrosoft Zira Desktop\ten-US\r\nnoise\r\n\ten-US\r\n";
        let voices = parse_powershell_voices(sample);
        assert_eq!(voices.len(), 2);
        assert_eq!(voices[0].id, "Microsoft David Desktop");
        assert_eq!(voices[0].locale, "en_US");
    }

    #[test]
    fn hostile_voice_ids_are_rejected() {
        for bad in ["", "  ", "-v", "a\nb", "a\u{0}b", &"x".repeat(500)] {
            assert!(check_voice_id(bad).is_err(), "{bad:?}");
        }
        assert_eq!(check_voice_id(" Samantha ").unwrap(), "Samantha");
    }

    #[test]
    fn commands_never_carry_the_text_or_use_a_shell() {
        let text_file = Path::new("/tmp/x/text.txt");
        let wav = Path::new("/tmp/x/speech.wav");
        let secret = "SECRET WORDS; rm -rf /";
        for backend in [Backend::Say, Backend::PowerShell, Backend::Espeak] {
            let command = speak_command(backend, "Some Voice", text_file, wav);
            let all: Vec<String> = command
                .args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .chain(
                    command
                        .envs
                        .iter()
                        .map(|(_, v)| v.to_string_lossy().into_owned()),
                )
                .collect();
            assert!(all.iter().all(|a| !a.contains(secret)));
            for shell in ["sh", "/bin/sh", "bash", "cmd.exe", "cmd"] {
                assert_ne!(command.program, shell);
            }
        }
        let say = speak_command(Backend::Say, "Some Voice", text_file, wav);
        assert_eq!(say.program, "/usr/bin/say");
        assert_eq!(say.args[0], "-v");
        assert_eq!(say.args[1], "Some Voice");
        assert!(say.args.iter().any(|a| a == "--data-format=LEI16@22050"));
        assert!(say.args.iter().any(|a| a == text_file.as_os_str()));
        let espeak = speak_command(Backend::Espeak, "en-gb", text_file, wav);
        assert_eq!(espeak.program, "espeak-ng");
        assert_eq!(espeak.args[1], "en-gb");
    }

    #[test]
    fn powershell_scripts_read_author_data_only_from_the_environment() {
        let command = speak_command(
            Backend::PowerShell,
            "Microsoft David Desktop",
            Path::new("C:\\t\\text.txt"),
            Path::new("C:\\t\\speech.wav"),
        );
        assert_eq!(command.program, "powershell.exe");
        assert_eq!(command.args[0], "-NoProfile");
        assert_eq!(command.args[1], "-NonInteractive");
        assert_eq!(command.args[2], "-Command");
        let script = command.args[3].to_string_lossy().into_owned();
        assert_eq!(script, POWERSHELL_SPEAK_SCRIPT);
        assert!(!script.contains("Microsoft David"));
        assert!(script.contains("$env:CC_VOICE"));
        assert!(script.contains("SetOutputToWaveFile($env:CC_OUT)"));
        assert_eq!(command.envs.len(), 3);
    }

    fn wav(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut body = b"WAVE".to_vec();
        for (id, data) in chunks {
            body.extend_from_slice(*id);
            body.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
            body.extend_from_slice(data);
            if data.len() % 2 == 1 {
                body.push(0);
            }
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    fn fmt16() -> Vec<u8> {
        let mut f = Vec::new();
        f.extend_from_slice(&1_u16.to_le_bytes());
        f.extend_from_slice(&1_u16.to_le_bytes());
        f.extend_from_slice(&22_050_u32.to_le_bytes());
        f.extend_from_slice(&44_100_u32.to_le_bytes());
        f.extend_from_slice(&2_u16.to_le_bytes());
        f.extend_from_slice(&16_u16.to_le_bytes());
        f
    }

    #[test]
    fn wav_with_a_filler_chunk_is_accepted() {
        let good = wav(&[
            (b"fmt ", fmt16()),
            (b"FLLR", vec![0; 4044]),
            (b"data", vec![1; 100]),
        ]);
        assert!(validate_wav(&good).is_ok());
    }

    #[test]
    fn broken_wav_files_are_rejected() {
        assert!(validate_wav(b"").is_err());
        assert!(validate_wav(b"RIFFxxxxWAVE").is_err());
        assert!(validate_wav(b"ID3 this is an mp3").is_err());
        // No data chunk.
        assert!(validate_wav(&wav(&[(b"fmt ", fmt16())])).is_err());
        // Empty data.
        assert!(validate_wav(&wav(&[(b"fmt ", fmt16()), (b"data", vec![])])).is_err());
        // Data before fmt.
        assert!(validate_wav(&wav(&[(b"data", vec![1; 10]), (b"fmt ", fmt16())])).is_err());
        // A chunk size that runs past the end.
        let mut truncated = wav(&[(b"fmt ", fmt16()), (b"data", vec![1; 100])]);
        truncated.truncate(truncated.len() - 50);
        assert!(validate_wav(&truncated).is_ok());
        let mut huge = wav(&[(b"fmt ", fmt16()), (b"JUNK", vec![0; 4])]);
        let at = huge.len() - 8;
        huge[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(validate_wav(&huge).is_err());
        // Not PCM.
        let mut float = fmt16();
        float[0] = 3;
        assert!(validate_wav(&wav(&[(b"fmt ", float), (b"data", vec![1; 10])])).is_err());
    }

    #[test]
    fn synthesize_rejects_bad_input_before_running_anything() {
        let never = AtomicBool::new(false);
        assert!(synthesize(Backend::Say, "hi", "-x", &never).is_err());
        assert!(synthesize(Backend::Say, "   ", "Samantha", &never).is_err());
        let long = "a".repeat(MAX_TEXT_CHARS + 1);
        assert!(synthesize(Backend::Say, &long, "Samantha", &never).is_err());
    }

    #[test]
    fn a_missing_program_is_a_plain_sentence() {
        let never = AtomicBool::new(false);
        let command = SpeechCommand {
            program: "coursecraft-no-such-program".to_string(),
            args: Vec::new(),
            envs: Vec::new(),
        };
        assert_eq!(
            run(&command, true, Duration::from_secs(2), &never, None),
            Err(RunError::NotFound)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_slow_program_is_killed_on_timeout_and_on_cancel() {
        let command = SpeechCommand {
            program: "/bin/sleep".to_string(),
            args: vec![OsString::from("30")],
            envs: Vec::new(),
        };
        let never = AtomicBool::new(false);
        let started = Instant::now();
        assert_eq!(
            run(&command, false, Duration::from_millis(200), &never, None),
            Err(RunError::Timeout)
        );
        assert!(started.elapsed() < Duration::from_secs(5));
        let cancelled = AtomicBool::new(true);
        assert_eq!(
            run(&command, false, Duration::from_secs(30), &cancelled, None),
            Err(RunError::Cancelled)
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_real_say_list_parses() {
        let voices = list_voices(Backend::Say).unwrap();
        assert!(!voices.is_empty());
    }

    /// Makes real audio with the macOS voices. Run by hand:
    /// `cargo test -p coursecraft real_say -- --ignored`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "plays a real system voice; macOS only"]
    fn real_say_synthesis_makes_a_valid_wav() {
        let voices = list_voices(Backend::Say).unwrap();
        let voice = voices
            .iter()
            .find(|v| v.id == "Samantha")
            .or_else(|| voices.first())
            .unwrap();
        let never = AtomicBool::new(false);
        let bytes = synthesize(Backend::Say, "Hello from CourseCraft.", &voice.id, &never).unwrap();
        assert!(bytes.len() > 1000);
        validate_wav(&bytes).unwrap();
    }
}
