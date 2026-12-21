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

/// Whether Metal can start on this machine (always false off macOS).
#[must_use]
pub fn metal_available() -> bool {
    #[cfg(target_os = "macos")]
    {
        Device::new_metal(0).is_ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::metal_available;

    #[test]
    fn m107_s1_metal_availability_is_false_off_macos() {
        #[cfg(not(target_os = "macos"))]
        assert!(!metal_available());
        #[cfg(target_os = "macos")]
        let _ = metal_available();
    }
}
