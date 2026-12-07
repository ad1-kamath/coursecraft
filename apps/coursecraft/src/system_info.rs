//! Help › Copy System Info: plain text a tester can paste into a bug report.
//!
//! [`format_system_info`] is a pure function of the facts; [`collect_text`] gathers
//! the facts from this computer. Nothing here is sent anywhere.

use std::sync::OnceLock;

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
    pub gpu: Option<GpuFacts>,
    /// The renderer choice in effect for this run (`auto`, `gl`, ...).
    pub renderer: String,
}

static GPU: OnceLock<GpuFacts> = OnceLock::new();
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

/// Remember which renderer choice this run started with.
pub fn record_renderer(code: &str) {
    let _ = RENDERER.set(code.to_owned());
}

/// True when the build is for x64 but the machine looks like Arm, so the build
/// runs under emulation. `None` when the values do not say.
#[must_use]
pub fn looks_emulated(build_arch: &str, processor: &[Option<String>; 3]) -> Option<bool> {
    let native_arm = |text: &Option<String>| {
        text.as_deref()
            .is_some_and(|t| t.to_ascii_uppercase().contains("ARM"))
    };
    if build_arch != "x86_64" {
        return Some(false);
    }
    if native_arm(&processor[1]) || native_arm(&processor[2]) {
        return Some(true);
    }
    if processor.iter().all(Option::is_none) {
        return None;
    }
    // An x64 process on an Arm PC may still say AMD64 here; the raw values are printed too.
    None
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
        let emulated = match looks_emulated(&facts.build_arch, processor) {
            Some(true) => "yes (x64 build on an Arm PC)",
            Some(false) => "no",
            None => "not detected",
        };
        line(&mut out, "Running under emulation", emulated);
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
            windows_processor: Some([
                Some("AMD64".into()),
                None,
                Some("ARMv8 (64-bit) Family 8 Model 1".into()),
            ]),
            gpu: Some(gpu()),
            renderer: "gl".into(),
        });
        assert!(text.starts_with("CourseCraft: 0.8.9\n"));
        assert!(text.contains("OS: windows Microsoft Windows [Version 10.0.22631.1]"));
        assert!(text.contains("Build architecture: x86_64"));
        assert!(text.contains("Running under emulation: yes"));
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
    fn emulation_needs_an_x64_build_and_an_arm_machine() {
        let arm = [None, None, Some("ARMv8".to_owned())];
        assert_eq!(looks_emulated("x86_64", &arm), Some(true));
        assert_eq!(looks_emulated("aarch64", &arm), Some(false));
        let intel = [Some("AMD64".to_owned()), None, Some("Intel64".to_owned())];
        assert_eq!(looks_emulated("x86_64", &intel), None);
    }

    #[test]
    fn collect_text_has_the_version() {
        assert!(collect_text().contains(env!("CARGO_PKG_VERSION")));
    }
}
