//! Compute device selection: CPU everywhere, Metal on macOS when asked.
//!
//! One policy for every speech model (see [`SpeechDevicePolicy`]): on macOS
//! Metal is used when it starts, otherwise the CPU. When loading or the
//! first run of a model on Metal fails, that model falls back to the CPU and
//! the failure is remembered for the rest of the session
//! ([`remember_metal_failure`]), so later loads of the same model go
//! straight to the CPU instead of failing the same way again. Windows and
//! Linux always use the CPU.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use candle_core::Device;

pub(crate) fn strict_device(use_metal: bool) -> Result<Device, crate::TranscribeError> {
    let device = select_device(use_metal);
    if device.is_metal() == use_metal {
        Ok(device)
    } else {
        Err(crate::TranscribeError::Model(
            "Metal unavailable".to_owned(),
        ))
    }
}

pub(crate) trait MetalLayout {
    fn contiguous_on_metal(self) -> candle_core::Result<Self>
    where
        Self: Sized;
}

impl MetalLayout for candle_core::Tensor {
    fn contiguous_on_metal(self) -> candle_core::Result<Self> {
        if self.device().is_metal() {
            self.contiguous()
        } else {
            Ok(self)
        }
    }
}

#[test]
fn transpose_keeps_cpu_storage_and_packs_metal() {
    use candle_core::Tensor;
    for device in [Device::Cpu, select_device(true)] {
        let base = Tensor::arange(0u32, 6, &device)
            .unwrap()
            .reshape((2, 3))
            .unwrap();
        let view = base.t().unwrap().contiguous_on_metal().unwrap();
        if device.is_metal() {
            assert!(view.is_contiguous());
        } else {
            assert_eq!(view.stride(), &[1, 3]);
            assert!(std::ptr::eq(
                &*base.storage_and_layout().0,
                &*view.storage_and_layout().0
            ));
        }
    }
}

/// Whether speech models may use Metal, or must stay on the CPU.
///
/// `Automatic` (the default) uses Metal on macOS when it initialises and
/// the CPU otherwise; `CpuOnly` is the author's force-CPU setting. Both
/// behave identically off macOS, where there is no Metal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpeechDevicePolicy {
    /// Use Metal on macOS when it works, CPU otherwise.
    #[default]
    Automatic,
    /// Always run speech models on the CPU.
    CpuOnly,
}

impl SpeechDevicePolicy {
    /// Whether this policy allows trying Metal at all (still subject to the
    /// per-model session memory and to Metal actually starting).
    #[must_use]
    pub const fn allows_metal(self) -> bool {
        matches!(self, Self::Automatic)
    }

    /// The `use_metal` switch the loaders take for this policy.
    #[must_use]
    pub const fn use_metal(self) -> bool {
        self.allows_metal()
    }
}

/// Models whose Metal load or first Metal run failed this session. Keyed by
/// registry slug, so one model falling back never disables Metal for the
/// others.
fn metal_disabled_models() -> &'static Mutex<HashSet<String>> {
    static DISABLED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    DISABLED.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Whether Metal already failed for `model` this session.
#[must_use]
pub fn metal_disabled_for(model: &str) -> bool {
    metal_disabled_models()
        .lock()
        .is_ok_and(|set| set.contains(model))
}

/// Remember that Metal failed for `model` this session: later loads of the
/// same model go straight to the CPU.
pub fn remember_metal_failure(model: &str) {
    if let Ok(mut set) = metal_disabled_models().lock() {
        set.insert(model.to_owned());
    }
}

/// Picks the compute device. Windows and Linux always use the CPU. On macOS,
/// `use_metal` tries Metal first and falls back to the CPU if it fails to
/// start, so a broken GPU stack never blocks transcription.
#[must_use]
pub fn select_device(use_metal: bool) -> Device {
    #[cfg(target_os = "macos")]
    {
        if use_metal && let Ok(Ok(device)) = std::panic::catch_unwind(|| Device::new_metal(0)) {
            return device;
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = use_metal;
    }
    Device::Cpu
}

/// Whether a load with this `use_metal` switch for `model` will actually
/// land on Metal: the switch is on, the model has not failed on Metal this
/// session, and Metal starts on this machine.
#[must_use]
pub fn metal_will_be_used(use_metal: bool, model: &str) -> bool {
    use_metal && !metal_disabled_for(model) && metal_available()
}

/// Total-memory ceiling for the low-memory settings: machines with at most
/// 8 GiB of memory get the smaller working set (step s9).
pub(crate) const LOW_MEMORY_THRESHOLD_BYTES: u64 = 8 * 1024 * 1024 * 1024;

/// Whether `total` counts as a low-memory machine: at most 8 GiB. An
/// unreadable total (`None`) is treated as more than 8 GiB, so a failed
/// reading never shrinks the working set.
#[must_use]
pub(crate) fn is_low_memory(total: Option<u64>) -> bool {
    matches!(total, Some(bytes) if bytes <= LOW_MEMORY_THRESHOLD_BYTES)
}

/// Parses `MemTotal: 16384000 kB` out of Linux `/proc/meminfo`.
#[allow(dead_code)]
pub(crate) fn parse_memtotal_bytes(meminfo: &str) -> Option<u64> {
    for line in meminfo.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            if kb == 0 {
                return None;
            }
            return kb.checked_mul(1024);
        }
    }
    None
}

/// Parses the bare byte count printed by macOS `sysctl -n hw.memsize`.
#[allow(dead_code)]
pub(crate) fn parse_sysctl_memsize(text: &str) -> Option<u64> {
    parse_plain_byte_count(text)
}

/// Parses a bare byte count such as `17179869184` (the Windows PowerShell
/// reading of total physical memory, and the macOS `sysctl` reading).
///
/// The count is plain digits only: no label, unit or thousands grouping is
/// parsed, because any of those is locale text. A sign, a decimal point,
/// an empty string or zero is rejected (`None`), never read as a positive
/// total.
#[allow(dead_code)]
pub(crate) fn parse_plain_byte_count(text: &str) -> Option<u64> {
    let trimmed = text.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match trimmed.parse::<u64>() {
        Ok(bytes) if bytes > 0 => Some(bytes),
        _ => None,
    }
}

/// Reading total physical memory once per process: `sysctl` on macOS,
/// `/proc/meminfo` on Linux and a plain PowerShell byte count on Windows.
/// Any failure is `None`, which callers treat as more than 8 GiB
/// (see [`is_low_memory`]).
fn read_total_memory_bytes() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()?;
        if output.status.success() {
            return parse_sysctl_memsize(&String::from_utf8_lossy(&output.stdout));
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
            return parse_memtotal_bytes(&meminfo);
        }
    }
    #[cfg(windows)]
    {
        read_windows_total_memory()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        // No safe reading on this platform.
    }
    #[cfg(not(windows))]
    None
}

/// Windows reading: a plain byte count from PowerShell, no localized
/// label or grouped number to parse, read without a window and with a
/// timeout so a slow PowerShell start can never hang the caller.
#[cfg(windows)]
fn read_windows_total_memory() -> Option<u64> {
    use std::io::Read as _;
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
    let mut child = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut text = String::new();
                child.stdout.take()?.read_to_string(&mut text).ok()?;
                return parse_plain_byte_count(&text);
            }
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    }
}

/// The one cached reading for the process. Kept at module level so a
/// caller that must never block (the editor's UI thread) can ask what is
/// already known without starting or waiting for the reading.
static TOTAL_MEMORY: OnceLock<Option<u64>> = OnceLock::new();
static TOTAL_MEMORY_STARTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Start the one total-memory reading on a background thread, if it has
/// not been started yet. Worker threads call this before model work so
/// the reading is under way (and usually ready) by the time a job ends,
/// without any thread waiting on it here.
pub fn warm_total_memory() {
    use std::sync::atomic::Ordering;
    if TOTAL_MEMORY.get().is_some() {
        return;
    }
    if TOTAL_MEMORY_STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new().spawn(|| {
        let _ = total_memory_bytes();
    });
}

/// The total already read this process, without starting or waiting for
/// a reading: `None` when nothing is known yet (or the reading failed),
/// which callers treat as a normal machine.
#[must_use]
pub(crate) fn known_total_memory_bytes() -> Option<u64> {
    TOTAL_MEMORY.get().copied().flatten()
}

/// Whether this machine counts as low-memory (at most 8 GiB), for callers
/// outside this crate (the editor unloads speech models right after each
/// job there; see step s12). An unreadable total is not low-memory.
/// This can wait for the one reading, so UI-thread callers must use
/// [`is_low_memory_machine_if_known`] instead.
#[must_use]
pub fn is_low_memory_machine() -> bool {
    is_low_memory(total_memory_bytes())
}

/// Whether this machine counts as low-memory based only on a reading
/// already taken: an unknown total is not low-memory. Never starts a
/// reading and never waits, so it is safe on the UI thread.
#[must_use]
pub fn is_low_memory_machine_if_known() -> bool {
    is_low_memory(known_total_memory_bytes())
}

/// Total physical memory in bytes, read once and cached for the process.
/// `None` when this platform has no safe way to read it. The first
/// caller may wait for the reading; call it from a worker thread.
#[must_use]
pub(crate) fn total_memory_bytes() -> Option<u64> {
    use std::sync::atomic::Ordering;
    TOTAL_MEMORY_STARTED.store(true, Ordering::Relaxed);
    *TOTAL_MEMORY.get_or_init(read_total_memory_bytes)
}

/// Whether Metal can start on this machine (always false off macOS).
#[must_use]
pub fn metal_available() -> bool {
    #[cfg(target_os = "macos")]
    {
        select_device(true).is_metal()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{
        SpeechDevicePolicy, metal_available, metal_disabled_for, metal_will_be_used,
        remember_metal_failure,
    };

    #[test]
    fn m107_s1_metal_availability_is_false_off_macos() {
        #[cfg(not(target_os = "macos"))]
        assert!(!metal_available());
        #[cfg(target_os = "macos")]
        let _ = metal_available();
    }

    #[test]
    fn m107_s4_policy_default_is_automatic_and_cpu_only_disallows_metal() {
        assert_eq!(SpeechDevicePolicy::default(), SpeechDevicePolicy::Automatic);
        assert!(SpeechDevicePolicy::Automatic.allows_metal());
        assert!(SpeechDevicePolicy::Automatic.use_metal());
        assert!(!SpeechDevicePolicy::CpuOnly.allows_metal());
        assert!(!SpeechDevicePolicy::CpuOnly.use_metal());
    }

    #[test]
    fn m107_s4_metal_failure_is_remembered_per_model_only() {
        // A slug no other test uses, so the shared session set stays isolated.
        let model = "m107-s4-probe-model";
        assert!(!metal_disabled_for(model));
        remember_metal_failure(model);
        assert!(metal_disabled_for(model));
        assert!(!metal_disabled_for("m107-s4-other-model"));
        assert!(!metal_will_be_used(true, model));
    }

    #[test]
    fn m107_s4_metal_will_be_used_needs_the_switch_on() {
        assert!(!metal_will_be_used(false, "m107-s4-any-model"));
    }

    #[test]
    fn m107_s9_total_memory_parsers_and_low_memory_decision() {
        use super::{
            LOW_MEMORY_THRESHOLD_BYTES, is_low_memory, parse_memtotal_bytes, parse_sysctl_memsize,
        };

        // Linux /proc/meminfo (kB) and macOS sysctl (bare bytes) read as
        // 8 GiB here; the Windows plain byte count is covered by the
        // rel0190_f7 test below.
        let meminfo = "MemTotal:        8388608 kB\nMemFree: 1 kB\n";
        assert_eq!(
            parse_memtotal_bytes(meminfo),
            Some(LOW_MEMORY_THRESHOLD_BYTES)
        );
        assert_eq!(parse_memtotal_bytes("MemFree: 1 kB\n"), None);
        assert_eq!(parse_memtotal_bytes("MemTotal: 0 kB\n"), None);
        assert_eq!(
            parse_sysctl_memsize("8589934592\n"),
            Some(LOW_MEMORY_THRESHOLD_BYTES)
        );
        assert_eq!(parse_sysctl_memsize("0\n"), None);
        assert_eq!(parse_sysctl_memsize("nonsense"), None);

        // At most 8 GiB is low memory; anything above, and an unreadable
        // total, is not.
        assert!(is_low_memory(Some(LOW_MEMORY_THRESHOLD_BYTES)));
        assert!(is_low_memory(Some(LOW_MEMORY_THRESHOLD_BYTES / 2)));
        assert!(!is_low_memory(Some(LOW_MEMORY_THRESHOLD_BYTES + 1)));
        assert!(!is_low_memory(Some(24 * LOW_MEMORY_THRESHOLD_BYTES / 8)));
        assert!(!is_low_memory(None));
    }

    #[test]
    fn m107_s12_low_memory_machine_agrees_with_the_total_memory_decision() {
        use super::{is_low_memory, is_low_memory_machine, total_memory_bytes};
        assert_eq!(is_low_memory_machine(), is_low_memory(total_memory_bytes()));
    }

    #[test]
    fn rel0190_f7_plain_memory_count_reads_bytes_and_rejects_bad_counts() {
        use super::parse_plain_byte_count;
        assert_eq!(
            parse_plain_byte_count("17179869184\n"),
            Some(17_179_869_184)
        );
        assert_eq!(parse_plain_byte_count(" 8589934592 "), Some(8_589_934_592));
        for bad in ["", "0", "-1", "+8", "8.5", "16,384", "abc"] {
            assert_eq!(parse_plain_byte_count(bad), None, "{bad:?}");
        }
        // The known-only reading never blocks or starts a read: unknown
        // counts as a normal (not low-memory) machine.
        assert!(!super::is_low_memory(super::known_total_memory_bytes()));
    }

    #[test]
    fn hunt0190s_c_systeminfo_negative_total_is_rejected() {
        // The localized `systeminfo` parser is gone (release 0.19.0 fix):
        // Windows now reads a plain byte count, so a negative or grouped
        // figure is rejected by the same rule, never read as positive.
        use super::parse_plain_byte_count;
        assert_eq!(
            parse_plain_byte_count("-1\n"),
            None,
            "a hostile negative total must not be read as a positive low-memory value"
        );
        assert_eq!(parse_plain_byte_count("999999999999999999999\n"), None);
    }
}
