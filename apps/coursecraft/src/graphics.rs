//! Choosing the graphics backend before the window opens.
//!
//! The choice comes from `--renderer`, `COURSECRAFT_RENDERER` or the saved
//! preference (in that order, see [`coursecraft_ui_egui::renderer::resolve_renderer`]).
//! Automatic leaves wgpu's own choice (and its `WGPU_BACKEND` variable) alone.

use coursecraft_ui_egui::renderer::RendererPref;

/// The value after `--renderer` (or in `--renderer=value`), if the flag is given.
/// The last one wins.
#[must_use]
pub fn renderer_flag<I, S>(args: I) -> Option<String>
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString>,
{
    let mut found = None;
    let mut args = args.into_iter().skip(1).map(Into::into);
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy();
        if text == "--renderer" {
            found = args
                .next()
                .map(|v: std::ffi::OsString| v.to_string_lossy().into_owned());
        } else if let Some(value) = text.strip_prefix("--renderer=") {
            found = Some(value.to_owned());
        }
    }
    found
}

/// The wgpu backends for a choice, `None` for Automatic.
#[must_use]
pub fn backends_for(choice: RendererPref) -> Option<eframe::wgpu::Backends> {
    use eframe::wgpu::Backends;
    match choice {
        RendererPref::Automatic => None,
        RendererPref::Dx12 => Some(Backends::DX12),
        RendererPref::Vulkan => Some(Backends::VULKAN),
        RendererPref::Metal => Some(Backends::METAL),
        RendererPref::OpenGl => Some(Backends::GL),
    }
}

/// The wgpu settings for a choice.
#[must_use]
pub fn wgpu_options_for(choice: RendererPref) -> eframe::egui_wgpu::WgpuConfiguration {
    let mut options = eframe::egui_wgpu::WgpuConfiguration::default();
    if let Some(backends) = backends_for(choice)
        && let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup
    {
        setup.instance_descriptor.backends = backends;
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_forms_and_last_wins() {
        assert_eq!(renderer_flag(["cc", "--renderer", "gl"]), Some("gl".into()));
        assert_eq!(
            renderer_flag(["cc", "--renderer=vulkan"]),
            Some("vulkan".into())
        );
        assert_eq!(
            renderer_flag(["cc", "--renderer", "gl", "--renderer=auto"]),
            Some("auto".into())
        );
        assert_eq!(renderer_flag(["cc", "--renderer"]), None);
        assert_eq!(renderer_flag(["cc", "a.ccraft"]), None);
    }

    #[test]
    fn automatic_keeps_the_default_and_others_filter_backends() {
        assert!(backends_for(RendererPref::Automatic).is_none());
        let options = wgpu_options_for(RendererPref::OpenGl);
        match options.wgpu_setup {
            eframe::egui_wgpu::WgpuSetup::CreateNew(setup) => {
                assert_eq!(
                    setup.instance_descriptor.backends,
                    eframe::wgpu::Backends::GL
                );
            }
            _ => panic!("expected CreateNew"),
        }
    }
}
