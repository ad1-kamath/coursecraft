//! The one place where course player settings meet per-slide overrides.
//!
//! Every reader (runtime, renderer, validation, course map, editor) asks
//! [`Course::player_for`] or [`PlayerSettings::for_slide`] for the settings in
//! effect on a slide. Nothing else reads `Slide.player` field by field, so a
//! setting cannot mean one thing in the editor and another in the player.
//! Adding a field to [`SlidePlayerOverrides`] fails to compile here until it is
//! resolved, compared and listed.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Course, PlayerSettings, PlayerTheme, Slide, SlidePlayerOverrides};

/// Current schema version for `.ccplayer.json` player preset files.
pub const PLAYER_PRESET_VERSION: u32 = 1;

/// Maximum accepted byte size for a `.ccplayer.json` player preset file.
pub const MAX_PLAYER_PRESET_BYTES: usize = 512 * 1024;

/// A portable player preset (`.ccplayer.json`) capturing player layout,
/// chrome theme colours/mode, and chrome text overrides. Cover and logo
/// are stored by project-relative path reference only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerPreset {
    pub version: u32,
    pub player: PlayerSettings,
    pub theme: PlayerTheme,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub strings: BTreeMap<String, String>,
}

impl PlayerPreset {
    /// Build a version 1 [`PlayerPreset`] from a course's current player
    /// settings, player chrome theme, and chrome string overrides.
    #[must_use]
    pub fn from_course(course: &Course) -> Self {
        Self {
            version: PLAYER_PRESET_VERSION,
            player: course.player.clone(),
            theme: course.theme.player.clone(),
            strings: course.strings.clone(),
        }
    }
}

/// One per-slide player override, as named in `Slide.player`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerOverrideField {
    ShowBar,
    ShowNav,
    ShowSubmit,
    ShowSeekbar,
    ShowMenu,
    NextRequires,
    SwipePrev,
    SwipeNext,
}

impl PlayerOverrideField {
    /// Every override, in inspector order.
    pub const ALL: [Self; 8] = [
        Self::NextRequires,
        Self::ShowBar,
        Self::ShowNav,
        Self::ShowSubmit,
        Self::ShowSeekbar,
        Self::ShowMenu,
        Self::SwipePrev,
        Self::SwipeNext,
    ];

    /// The JSON key, the same in `player` and `Slide.player`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::ShowBar => "show_bar",
            Self::ShowNav => "show_nav",
            Self::ShowSubmit => "show_submit",
            Self::ShowSeekbar => "show_seekbar",
            Self::ShowMenu => "show_menu",
            Self::NextRequires => "next_requires",
            Self::SwipePrev => "swipe_prev",
            Self::SwipeNext => "swipe_next",
        }
    }

    /// Parse a JSON key.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|field| field.key() == key)
    }
}

impl SlidePlayerOverrides {
    /// Write every set override over `settings`.
    pub fn apply_to(&self, settings: &mut PlayerSettings) {
        let Self {
            show_bar,
            next_requires,
            show_nav,
            show_submit,
            show_seekbar,
            show_menu,
            swipe_prev,
            swipe_next,
        } = self;
        if let Some(value) = show_bar {
            settings.show_bar = *value;
        }
        if let Some(rule) = next_requires {
            settings.next_requires = rule.clone();
        }
        if let Some(value) = show_nav {
            settings.show_nav = *value;
        }
        if let Some(value) = show_submit {
            settings.show_submit = *value;
        }
        if let Some(value) = show_seekbar {
            settings.show_seekbar = *value;
        }
        if let Some(value) = show_menu {
            settings.show_menu = *value;
        }
        if let Some(value) = swipe_prev {
            settings.swipe_prev = *value;
        }
        if let Some(value) = swipe_next {
            settings.swipe_next = *value;
        }
    }

    /// Whether `field` is set on this slide.
    #[must_use]
    pub fn is_set(&self, field: PlayerOverrideField) -> bool {
        match field {
            PlayerOverrideField::ShowBar => self.show_bar.is_some(),
            PlayerOverrideField::ShowNav => self.show_nav.is_some(),
            PlayerOverrideField::ShowSubmit => self.show_submit.is_some(),
            PlayerOverrideField::ShowSeekbar => self.show_seekbar.is_some(),
            PlayerOverrideField::ShowMenu => self.show_menu.is_some(),
            PlayerOverrideField::NextRequires => self.next_requires.is_some(),
            PlayerOverrideField::SwipePrev => self.swipe_prev.is_some(),
            PlayerOverrideField::SwipeNext => self.swipe_next.is_some(),
        }
    }

    /// Clear `field`, so the slide follows the course again.
    pub fn clear(&mut self, field: PlayerOverrideField) {
        match field {
            PlayerOverrideField::ShowBar => self.show_bar = None,
            PlayerOverrideField::ShowNav => self.show_nav = None,
            PlayerOverrideField::ShowSubmit => self.show_submit = None,
            PlayerOverrideField::ShowSeekbar => self.show_seekbar = None,
            PlayerOverrideField::ShowMenu => self.show_menu = None,
            PlayerOverrideField::NextRequires => self.next_requires = None,
            PlayerOverrideField::SwipePrev => self.swipe_prev = None,
            PlayerOverrideField::SwipeNext => self.swipe_next = None,
        }
    }

    /// Whether no override is set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        PlayerOverrideField::ALL
            .into_iter()
            .all(|field| !self.is_set(field))
    }

    /// The overrides that change the outcome on this slide: set, and different
    /// from what `course` says.
    #[must_use]
    pub fn differing_from(&self, course: &PlayerSettings) -> Vec<PlayerOverrideField> {
        let Self {
            show_bar,
            next_requires,
            show_nav,
            show_submit,
            show_seekbar,
            show_menu,
            swipe_prev,
            swipe_next,
        } = self;
        let mut out = Vec::new();
        if next_requires
            .as_ref()
            .is_some_and(|rule| *rule != course.next_requires)
        {
            out.push(PlayerOverrideField::NextRequires);
        }
        for (field, value, base) in [
            (PlayerOverrideField::ShowBar, show_bar, course.show_bar),
            (PlayerOverrideField::ShowNav, show_nav, course.show_nav),
            (
                PlayerOverrideField::ShowSubmit,
                show_submit,
                course.show_submit,
            ),
            (
                PlayerOverrideField::ShowSeekbar,
                show_seekbar,
                course.show_seekbar,
            ),
            (PlayerOverrideField::ShowMenu, show_menu, course.show_menu),
            (
                PlayerOverrideField::SwipePrev,
                swipe_prev,
                course.swipe_prev,
            ),
            (
                PlayerOverrideField::SwipeNext,
                swipe_next,
                course.swipe_next,
            ),
        ] {
            if value.is_some_and(|value| value != base) {
                out.push(field);
            }
        }
        out
    }
}

impl PlayerSettings {
    /// These course settings with `slide`'s overrides applied. `None` (no
    /// slide yet) returns the course settings.
    #[must_use]
    pub fn for_slide(&self, slide: Option<&Slide>) -> Self {
        let mut settings = self.clone();
        if let Some(overrides) = slide.and_then(|slide| slide.player.as_ref()) {
            overrides.apply_to(&mut settings);
        }
        settings
    }

    /// Whether the learner's Previous / Next controls (buttons and `←`/`→`)
    /// are available: they live on the player bar.
    #[must_use]
    pub const fn nav_available(&self) -> bool {
        self.show_bar && self.show_nav
    }

    /// Whether the player bar's Submit button is available: it lives on the
    /// player bar and only a slide with a question has something to submit.
    #[must_use]
    pub const fn submit_available(&self) -> bool {
        self.show_bar && self.show_submit
    }

    /// Whether the slide menu (outline button, `M`, drawer) is available.
    #[must_use]
    pub const fn menu_available(&self) -> bool {
        self.show_bar && self.show_menu
    }

    /// Whether the seekbar is on screen.
    #[must_use]
    pub const fn seekbar_available(&self) -> bool {
        self.show_bar && self.show_seekbar
    }

    /// Whether swipe-right to the previous slide is on: the direction's
    /// swipe switch and the Previous button's availability. The Next rule
    /// (`next_requires`) is a separate gate the runtime checks for Next.
    #[must_use]
    pub const fn swipe_prev_available(&self) -> bool {
        self.swipe_prev && self.nav_available()
    }

    /// Whether swipe-left to the next slide is on: the direction's swipe
    /// switch and the Next button's availability. The Next rule
    /// (`next_requires`) is a separate gate the runtime checks for Next.
    #[must_use]
    pub const fn swipe_next_available(&self) -> bool {
        self.swipe_next && self.nav_available()
    }
}

/// A slide whose own player settings change a course setting.
#[derive(Debug, Clone)]
pub struct PlayerOverrideUse<'c> {
    pub slide: &'c Slide,
    pub fields: Vec<PlayerOverrideField>,
}

impl Course {
    /// The player settings in effect on `slide`.
    #[must_use]
    pub fn player_for(&self, slide: &Slide) -> PlayerSettings {
        self.player.for_slide(Some(slide))
    }

    /// Whether the player bar's Submit button grades `slide`'s question.
    ///
    /// A question drawn from a bank takes its settings from the draw slide
    /// first, then its own (as at play time): when a slide draws from the
    /// bank, the question is gradable by the bar if any draw slide's
    /// effective settings leave Submit on. A bank slide no draw slide
    /// references, and every ordinary slide, reads its own settings.
    #[must_use]
    pub fn bar_submits(&self, slide: &Slide) -> bool {
        if slide.question.is_none() {
            return false;
        }
        let Some(bank) = self
            .banks
            .iter()
            .find(|bank| bank.slides.iter().any(|s| s.id == slide.id))
        else {
            return self.player_for(slide).submit_available();
        };
        let mut draws = self
            .slides()
            .filter(|s| s.draw.as_ref().is_some_and(|d| d.bank == bank.id))
            .peekable();
        if draws.peek().is_none() {
            return self.player_for(slide).submit_available();
        }
        draws.any(|draw| {
            self.player
                .for_slide(Some(draw))
                .for_slide(Some(slide))
                .submit_available()
        })
    }

    /// Slides whose overrides change a course player setting, in course order.
    /// The editor shows these next to the course settings they beat.
    #[must_use]
    pub fn player_overrides_in_effect(&self) -> Vec<PlayerOverrideUse<'_>> {
        self.slides()
            .filter_map(|slide| {
                let fields = slide.player.as_ref()?.differing_from(&self.player);
                (!fields.is_empty()).then_some(PlayerOverrideUse { slide, fields })
            })
            .collect()
    }

    /// Slides that override `field` with a value different from the course's.
    #[must_use]
    pub fn slides_overriding(&self, field: PlayerOverrideField) -> Vec<&Slide> {
        self.player_overrides_in_effect()
            .into_iter()
            .filter(|usage| usage.fields.contains(&field))
            .map(|usage| usage.slide)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slide_with(id: &str, overrides: SlidePlayerOverrides) -> Slide {
        Slide {
            id: id.to_owned(),
            title: id.to_owned(),
            duration_ms: 5000,
            background: None,
            background_fill: None,
            objects: Vec::new(),
            layers: Vec::new(),
            groups: Vec::new(),
            triggers: Vec::new(),
            cue_points: Vec::new(),
            question: None,
            draw: None,
            transition: None,
            notes: String::new(),
            master: None,
            revisit: crate::RevisitMode::Auto,
            player: Some(overrides),
            hide_from_menu: false,
            hide_master_graphics: false,
            hidden_placeholders: Vec::new(),
            preserve: false,
            cursor: None,
            title_from_slide: None,
            uid: String::new(),
            pack: String::new(),
        }
    }

    #[test]
    fn swipe_defaults_on_and_old_json_stays_unchanged() {
        let settings = PlayerSettings::default();
        assert!(settings.swipe_prev && settings.swipe_next);
        assert!(settings.swipe_prev_available() && settings.swipe_next_available());
        let json = serde_json::to_string(&settings).expect("serializes");
        assert!(!json.contains("swipe"), "{json}");
        let back: PlayerSettings =
            serde_json::from_str(r#"{"show_bar":true}"#).expect("old player JSON loads");
        assert!(back.swipe_prev && back.swipe_next, "old files default on");
    }

    #[test]
    fn swipe_flags_serialize_when_off() {
        let settings = PlayerSettings {
            swipe_next: false,
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).expect("serializes");
        assert!(json.contains(r#""swipe_next":false"#), "{json}");
        assert!(!json.contains("swipe_prev"), "{json}");
        let back: PlayerSettings = serde_json::from_str(&json).expect("round-trips");
        assert_eq!(back, settings);
    }

    #[test]
    fn slide_swipe_overrides_resolve_clear_and_differ() {
        let course_settings = PlayerSettings {
            swipe_next: false,
            ..Default::default()
        };
        let slide = slide_with(
            "s1",
            SlidePlayerOverrides {
                swipe_prev: Some(false),
                swipe_next: Some(true),
                ..Default::default()
            },
        );
        let resolved = course_settings.for_slide(Some(&slide));
        assert!(!resolved.swipe_prev, "slide turns swipe-back off");
        assert!(resolved.swipe_next, "slide turns swipe-on back on");
        assert!(resolved.swipe_next_available());
        assert_eq!(
            slide
                .player
                .as_ref()
                .expect("overrides")
                .differing_from(&course_settings),
            vec![
                PlayerOverrideField::SwipePrev,
                PlayerOverrideField::SwipeNext
            ]
        );
        // An override equal to the course does not differ.
        let same = slide_with(
            "s2",
            SlidePlayerOverrides {
                swipe_next: Some(false),
                ..Default::default()
            },
        );
        assert!(
            same.player
                .as_ref()
                .expect("overrides")
                .differing_from(&course_settings)
                .is_empty()
        );
        // Clearing one direction leaves the other.
        let mut overrides = slide.player.clone().expect("overrides");
        overrides.clear(PlayerOverrideField::SwipePrev);
        assert!(!overrides.is_set(PlayerOverrideField::SwipePrev));
        assert!(overrides.is_set(PlayerOverrideField::SwipeNext));
        assert!(!overrides.is_empty());
        assert_eq!(PlayerOverrideField::SwipePrev.key(), "swipe_prev");
        assert_eq!(
            PlayerOverrideField::from_key("swipe_next"),
            Some(PlayerOverrideField::SwipeNext)
        );
    }

    #[test]
    fn swipe_availability_follows_the_navigation_buttons() {
        let settings = PlayerSettings {
            show_nav: false,
            ..Default::default()
        };
        assert!(!settings.swipe_prev_available());
        assert!(!settings.swipe_next_available());
        let settings = PlayerSettings {
            show_bar: false,
            ..Default::default()
        };
        assert!(!settings.swipe_prev_available());
        assert!(!settings.swipe_next_available());
    }
}
