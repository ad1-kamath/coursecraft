//! Help › Copy System Info: plain text a tester can paste into a bug report.
//!
//! [`format_system_info`] is a pure function of the facts; [`collect_text`] gathers
//! the facts from this computer. Nothing here is sent anywhere.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// What the graphics library reported about the adapter in use.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GpuFacts {
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub driver: String,
    pub driver_info: String,
    pub vendor_id: u32,
    pub device_id: u32,
}

/// Everything the text shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SystemFacts {
    pub version: String,
    pub os: String,
    pub os_version: String,
    /// CPU architecture this build was made for.
    pub build_arch: String,
    /// Windows only: the `PROCESSOR_ARCHITECTURE`, `PROCESSOR_ARCHITEW6432` and
    /// `PROCESSOR_IDENTIFIER` values, as read.
    pub windows_processor: Option<[Option<String>; 3]>,
    /// Windows only: what PowerShell (which runs natively) says the OS architecture is.
    pub os_arch_probe: Option<String>,
    /// Windows: the probe has not answered yet.
    pub os_arch_pending: bool,
    pub gpu: Option<GpuFacts>,
    /// The renderer choice in effect for this run (`auto`, `gl`, ...).
    pub renderer: String,
}

static GPU: OnceLock<GpuFacts> = OnceLock::new();
static OS_ARCH: OnceLock<Option<String>> = OnceLock::new();
static RENDERER: OnceLock<String> = OnceLock::new();

/// Remember the adapter the window opened with (called once at start).
pub fn record_gpu(info: &eframe::wgpu::AdapterInfo) {
    let _ = GPU.set(GpuFacts {
        name: info.name.clone(),
        backend: format!("{:?}", info.backend),
        device_type: format!("{:?}", info.device_type),
        driver: info.driver.clone(),
        driver_info: info.driver_info.clone(),
        vendor_id: info.vendor,
        device_id: info.device,
    });
}

static PROBE_STARTED: AtomicBool = AtomicBool::new(false);

/// True the first time it is called with `flag`, false after: the single-run guard.
fn claim_once(flag: &AtomicBool) -> bool {
    !flag.swap(true, Ordering::SeqCst)
}

/// Whether the OS-architecture answer is still on its way (Windows only).
#[must_use]
pub fn probe_pending() -> bool {
    cfg!(target_os = "windows") && OS_ARCH.get().is_none()
}

/// Windows: ask PowerShell, in a background thread, which architecture the OS has.
/// Called by the first Copy System Info click, never at launch, and runs at most once.
/// PowerShell runs natively, so on Windows on Arm it says `Arm64` even when this
/// build is x64. Does nothing on other systems.
pub fn start_os_arch_probe() {
    if claim_once(&PROBE_STARTED) {
        #[cfg(target_os = "windows")]
        {
            let _ = std::thread::Builder::new()
                .name("os-arch-probe".into())
                .spawn(|| {
                    let _ = OS_ARCH.set(run_os_arch_probe());
                });
        }
    }
}

#[cfg(target_os = "windows")]
fn run_os_arch_probe() -> Option<String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                break;
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut text = String::new();
    child
        .stdout
        .take()?
        .take(64)
        .read_to_string(&mut text)
        .ok()?;
    let text = text.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Remember which renderer choice this run started with.
pub fn record_renderer(code: &str) {
    let _ = RENDERER.set(code.to_owned());
}

/// The operating system's architecture as the probe reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsArch {
    X64,
    Arm64,
    Other,
}

/// Read the probe's output (`X64`, `Arm64`, ...). `None` for empty or unusable output.
#[must_use]
pub fn parse_os_arch(output: &str) -> Option<OsArch> {
    let word = output.trim();
    if word.is_empty() || word.len() > 16 || !word.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(match word.to_ascii_lowercase().as_str() {
        "x64" => OsArch::X64,
        "arm64" => OsArch::Arm64,
        _ => OsArch::Other,
    })
}

/// The "running under emulation" line from the build architecture and the probe output.
/// An x64 process on Windows on Arm still sees `PROCESSOR_ARCHITECTURE=AMD64`, so only
/// the operating system's own answer tells.
#[must_use]
pub fn emulation_verdict(build_arch: &str, probe: Option<&str>) -> &'static str {
    match (build_arch, probe.and_then(parse_os_arch)) {
        ("x86_64", Some(OsArch::Arm64)) => "Yes (x64 build running under emulation on ARM64)",
        (_, Some(_)) => "No",
        (_, None) => "Unknown",
    }
}

fn line(out: &mut String, label: &str, value: &str) {
    let value = if value.trim().is_empty() {
        "unknown"
    } else {
        value.trim()
    };
    out.push_str(label);
    out.push_str(": ");
    out.push_str(value);
    out.push('\n');
}

/// The text copied to the clipboard.
#[must_use]
pub fn format_system_info(facts: &SystemFacts) -> String {
    let mut out = String::new();
    line(&mut out, "CourseCraft", &facts.version);
    line(
        &mut out,
        "OS",
        &format!("{} {}", facts.os, facts.os_version),
    );
    line(&mut out, "Build architecture", &facts.build_arch);
    if let Some(processor) = &facts.windows_processor {
        let show = |v: &Option<String>| v.clone().unwrap_or_else(|| "not set".to_owned());
        let verdict = if facts.os_arch_pending {
            "checking… (click again in a moment)"
        } else {
            emulation_verdict(&facts.build_arch, facts.os_arch_probe.as_deref())
        };
        line(&mut out, "Running under emulation", verdict);
        line(
            &mut out,
            "OS architecture",
            facts.os_arch_probe.as_deref().unwrap_or("unknown").trim(),
        );
        line(&mut out, "PROCESSOR_ARCHITECTURE", &show(&processor[0]));
        line(&mut out, "PROCESSOR_ARCHITEW6432", &show(&processor[1]));
        line(&mut out, "PROCESSOR_IDENTIFIER", &show(&processor[2]));
    }
    line(&mut out, "Renderer setting", &facts.renderer);
    match &facts.gpu {
        Some(gpu) => {
            line(&mut out, "GPU", &gpu.name);
            line(&mut out, "Graphics backend", &gpu.backend);
            line(&mut out, "GPU type", &gpu.device_type);
            line(&mut out, "Driver", &gpu.driver);
            line(&mut out, "Driver info", &gpu.driver_info);
            line(
                &mut out,
                "GPU ids",
                &format!(
                    "vendor 0x{:04x}, device 0x{:04x}",
                    gpu.vendor_id, gpu.device_id
                ),
            );
        }
        None => line(&mut out, "GPU", "not available"),
    }
    out
}

fn os_version() -> String {
    fn run(program: &str, args: &[&str]) -> Option<String> {
        let output = std::process::Command::new(program)
            .args(args)
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (output.status.success() && !text.is_empty()).then_some(text)
    }
    #[cfg(target_os = "macos")]
    {
        run("sw_vers", &["-productVersion"]).unwrap_or_default()
    }
    #[cfg(target_os = "windows")]
    {
        run("cmd", &["/C", "ver"]).unwrap_or_default()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = run;
        std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|text| {
                text.lines()
                    .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                    .map(|v| v.trim_matches('"').to_owned())
            })
            .unwrap_or_default()
    }
}

/// Gather the facts from this computer.
#[must_use]
pub fn collect() -> SystemFacts {
    let env = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    SystemFacts {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        os: std::env::consts::OS.to_owned(),
        os_version: os_version(),
        build_arch: std::env::consts::ARCH.to_owned(),
        windows_processor: cfg!(target_os = "windows").then(|| {
            [
                env("PROCESSOR_ARCHITECTURE"),
                env("PROCESSOR_ARCHITEW6432"),
                env("PROCESSOR_IDENTIFIER"),
            ]
        }),
        os_arch_pending: probe_pending(),
        os_arch_probe: OS_ARCH.get().cloned().flatten(),
        gpu: GPU.get().cloned(),
        renderer: RENDERER.get().cloned().unwrap_or_else(|| "auto".to_owned()),
    }
}

/// The text for the clipboard, gathered now.
#[must_use]
pub fn collect_text() -> String {
    format_system_info(&collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu() -> GpuFacts {
        GpuFacts {
            name: "Test GPU".into(),
            backend: "Dx12".into(),
            device_type: "IntegratedGpu".into(),
            driver: "drv".into(),
            driver_info: "1.2.3".into(),
            vendor_id: 0x10de,
            device_id: 0x1c8d,
        }
    }

    #[test]
    fn formats_every_fact() {
        let text = format_system_info(&SystemFacts {
            version: "0.8.9".into(),
            os: "windows".into(),
            os_version: "Microsoft Windows [Version 10.0.22631.1]".into(),
            build_arch: "x86_64".into(),
            windows_processor: Some([Some("AMD64".into()), None, Some("Intel64".into())]),
            os_arch_probe: Some("Arm64".into()),
            os_arch_pending: false,
            gpu: Some(gpu()),
            renderer: "gl".into(),
        });
        assert!(text.starts_with("CourseCraft: 0.8.9\n"));
        assert!(text.contains("OS: windows Microsoft Windows [Version 10.0.22631.1]"));
        assert!(text.contains("Build architecture: x86_64"));
        assert!(text.contains("Running under emulation: Yes"));
        assert!(text.contains("PROCESSOR_ARCHITEW6432: not set"));
        assert!(text.contains("Renderer setting: gl"));
        assert!(text.contains("GPU: Test GPU"));
        assert!(text.contains("Graphics backend: Dx12"));
        assert!(text.contains("Driver info: 1.2.3"));
        assert!(text.contains("vendor 0x10de, device 0x1c8d"));
    }

    #[test]
    fn missing_pieces_say_unknown_not_blank() {
        let text = format_system_info(&SystemFacts::default());
        assert!(text.contains("CourseCraft: unknown"));
        assert!(text.contains("GPU: not available"));
        assert!(!text.contains("PROCESSOR_"));
    }

    #[test]
    fn emulation_verdict_uses_the_os_answer() {
        assert!(emulation_verdict("x86_64", Some("Arm64\r\n")).starts_with("Yes"));
        assert_eq!(emulation_verdict("aarch64", Some("Arm64")), "No");
        assert_eq!(emulation_verdict("x86_64", Some("X64")), "No");
        assert_eq!(
            emulation_verdict("x86_64", Some("garbage output!")),
            "Unknown"
        );
        assert_eq!(emulation_verdict("x86_64", Some("")), "Unknown");
        assert_eq!(emulation_verdict("x86_64", None), "Unknown");
        assert_eq!(parse_os_arch("X86"), Some(OsArch::Other));
    }

    #[test]
    fn the_probe_guard_lets_one_start_through() {
        let flag = AtomicBool::new(false);
        assert!(claim_once(&flag));
        assert!(!claim_once(&flag));
        assert!(!claim_once(&flag));
    }

    #[test]
    fn collecting_facts_does_not_start_the_probe() {
        let _ = collect_text();
        assert!(!PROBE_STARTED.load(Ordering::SeqCst));
    }

    #[test]
    fn a_pending_probe_says_checking() {
        let text = format_system_info(&SystemFacts {
            windows_processor: Some([None, None, None]),
            os_arch_pending: true,
            ..SystemFacts::default()
        });
        assert!(text.contains("Running under emulation: checking… (click again in a moment)"));
    }

    #[test]
    fn collect_text_has_the_version() {
        assert!(collect_text().contains(env!("CARGO_PKG_VERSION")));
    }
}
