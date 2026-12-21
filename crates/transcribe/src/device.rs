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
}
