//! Compute device selection: CPU everywhere, Metal on macOS when asked.

use candle_core::Device;

/// Picks the compute device. Windows and Linux always use the CPU. On macOS,
/// `use_metal` tries Metal first and falls back to the CPU if it fails to
/// start, so a broken GPU stack never blocks transcription.
#[must_use]
pub fn select_device(use_metal: bool) -> Device {
    #[cfg(target_os = "macos")]
    {
        if use_metal && let Ok(device) = Device::new_metal(0) {
            return device;
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = use_metal;
    }
    Device::Cpu
}
