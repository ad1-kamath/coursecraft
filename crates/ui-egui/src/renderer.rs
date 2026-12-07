//! Which graphics backend the desktop editor draws with: a Preferences choice, a
//! `--renderer` launch flag and a `COURSECRAFT_RENDERER` variable.
//!
//! This module only names the choices and parses text. The desktop app turns a
//! choice into wgpu settings before the window opens (`apps/coursecraft`), so a
//! change made in Preferences takes effect the next time CourseCraft starts.

use serde::{Deserialize, Serialize};

/// A graphics backend choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RendererPref {
    /// Let the graphics library pick (the default).
    #[default]
    Automatic,
    /// DirectX 12 (Windows).
    Dx12,
    /// Vulkan (Windows, Linux).
    Vulkan,
    /// Metal (macOS).
    Metal,
    /// OpenGL.
    OpenGl,
}

impl RendererPref {
    /// The short name used by the launch flag and the environment variable.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Automatic => "auto",
            Self::Dx12 => "dx12",
            Self::Vulkan => "vulkan",
            Self::Metal => "metal",
            Self::OpenGl => "gl",
        }
    }

    /// The English name shown in Preferences (look it up with `tl!`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Dx12 => "DirectX 12",
            Self::Vulkan => "Vulkan",
            Self::Metal => "Metal",
            Self::OpenGl => "OpenGL",
        }
    }

    /// Read a launch flag or variable value. Case and spaces around it are ignored;
    /// `None` for anything that is not a known name.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "auto" | "automatic" | "default" => Some(Self::Automatic),
            "dx12" | "directx12" | "directx" | "d3d12" => Some(Self::Dx12),
            "vulkan" | "vk" => Some(Self::Vulkan),
            "metal" => Some(Self::Metal),
            "gl" | "opengl" | "gles" => Some(Self::OpenGl),
            _ => None,
        }
    }

    /// Whether this backend exists on the operating system the editor runs on.
    #[must_use]
    pub const fn is_offered(self) -> bool {
        match self {
            Self::Automatic | Self::OpenGl => true,
            Self::Dx12 => cfg!(target_os = "windows"),
            Self::Vulkan => cfg!(any(target_os = "windows", target_os = "linux")),
            Self::Metal => cfg!(target_os = "macos"),
        }
    }

    /// The choices Preferences lists on this operating system, Automatic first.
    #[must_use]
    pub fn offered() -> Vec<Self> {
        [
            Self::Automatic,
            Self::Dx12,
            Self::Vulkan,
            Self::Metal,
            Self::OpenGl,
        ]
        .into_iter()
        .filter(|choice| choice.is_offered())
        .collect()
    }
}

/// Pick the renderer for this start: the launch flag wins over the environment
/// variable, which wins over the saved preference. A value that is not a known
/// name, or is not available on this operating system, is ignored (the next
/// source is used) and described in the returned notice.
#[must_use]
pub fn resolve_renderer(
    flag: Option<&str>,
    env: Option<&str>,
    saved: RendererPref,
) -> (RendererPref, Option<String>) {
    let mut notice = None;
    for (source, value) in [("--renderer", flag), ("COURSECRAFT_RENDERER", env)] {
        let Some(value) = value else { continue };
        if value.trim().is_empty() {
            continue;
        }
        match RendererPref::parse(value) {
            Some(choice) if choice.is_offered() => return (choice, notice),
            Some(choice) => {
                notice.get_or_insert_with(|| {
                    format!(
                        "{source}: {} is not available on this computer, so it was ignored.",
                        choice.label()
                    )
                });
            }
            None => {
                let shown: String = value.chars().take(40).collect();
                notice.get_or_insert_with(|| {
                    format!(
                        "{source}: \"{shown}\" is not a renderer (use auto, dx12, vulkan, metal or gl), so it was ignored."
                    )
                });
            }
        }
    }
    if saved.is_offered() {
        (saved, notice)
    } else {
        (RendererPref::Automatic, notice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_and_ignores_case_and_spaces() {
        assert_eq!(RendererPref::parse(" GL "), Some(RendererPref::OpenGl));
        assert_eq!(RendererPref::parse("Vulkan"), Some(RendererPref::Vulkan));
        assert_eq!(RendererPref::parse("auto"), Some(RendererPref::Automatic));
        assert_eq!(RendererPref::parse("dx12"), Some(RendererPref::Dx12));
        assert_eq!(RendererPref::parse("metal"), Some(RendererPref::Metal));
        assert_eq!(RendererPref::parse("software"), None);
        assert_eq!(RendererPref::parse(""), None);
    }

    #[test]
    fn code_round_trips_through_parse() {
        for choice in [
            RendererPref::Automatic,
            RendererPref::Dx12,
            RendererPref::Vulkan,
            RendererPref::Metal,
            RendererPref::OpenGl,
        ] {
            assert_eq!(RendererPref::parse(choice.code()), Some(choice));
        }
    }

    #[test]
    fn offered_starts_with_automatic_and_has_opengl() {
        let offered = RendererPref::offered();
        assert_eq!(offered.first(), Some(&RendererPref::Automatic));
        assert!(offered.contains(&RendererPref::OpenGl));
        assert!(offered.iter().all(|choice| choice.is_offered()));
    }

    #[test]
    fn flag_beats_env_beats_saved() {
        let (choice, notice) = resolve_renderer(Some("gl"), Some("auto"), RendererPref::Automatic);
        assert_eq!((choice, notice), (RendererPref::OpenGl, None));
        let (choice, _) = resolve_renderer(None, Some("gl"), RendererPref::Automatic);
        assert_eq!(choice, RendererPref::OpenGl);
        let (choice, notice) = resolve_renderer(None, None, RendererPref::OpenGl);
        assert_eq!((choice, notice), (RendererPref::OpenGl, None));
    }

    #[test]
    fn invalid_flag_falls_through_with_a_notice() {
        let (choice, notice) = resolve_renderer(Some("banana"), None, RendererPref::OpenGl);
        assert_eq!(choice, RendererPref::OpenGl);
        assert!(notice.is_some_and(|n| n.contains("--renderer") && n.contains("banana")));
        let (choice, notice) =
            resolve_renderer(Some("banana"), Some("gl"), RendererPref::Automatic);
        assert_eq!(choice, RendererPref::OpenGl);
        assert!(notice.is_some());
    }

    #[test]
    fn empty_values_are_skipped_without_a_notice() {
        let (choice, notice) = resolve_renderer(Some(""), Some("  "), RendererPref::Automatic);
        assert_eq!((choice, notice), (RendererPref::Automatic, None));
    }

    #[test]
    fn a_backend_missing_on_this_os_is_ignored() {
        // Exactly one of Metal and DirectX 12 exists on any supported desktop at a time.
        let missing = if RendererPref::Metal.is_offered() {
            RendererPref::Dx12
        } else {
            RendererPref::Metal
        };
        let (choice, notice) =
            resolve_renderer(Some(missing.code()), None, RendererPref::Automatic);
        assert_eq!(choice, RendererPref::Automatic);
        assert!(notice.is_some_and(|n| n.contains("not available")));
        // A saved choice that this OS lacks (a prefs file copied across computers) is Automatic.
        let (choice, _) = resolve_renderer(None, None, missing);
        assert_eq!(choice, RendererPref::Automatic);
    }

    #[test]
    fn a_very_long_invalid_value_is_cut_in_the_notice() {
        let long = "x".repeat(500);
        let (_, notice) = resolve_renderer(Some(&long), None, RendererPref::Automatic);
        assert!(notice.is_some_and(|n| n.len() < 250));
    }
}
