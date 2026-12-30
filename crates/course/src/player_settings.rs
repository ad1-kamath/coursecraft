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
use serde_json::{Map, Value as Json, json};

use crate::{
    Action, Course, Event, PlayerButton, PlayerSettings, PlayerTheme, Slide, SlidePlayerOverrides,
};

/// Current schema version for `.ccplayer.json` player preset files.
/// Version 2 writes the expanded player and theme fields; import accepts 1 and 2.
pub const PLAYER_PRESET_VERSION: u32 = 2;

/// Maximum accepted byte size for a `.ccplayer.json` player preset file.
pub const MAX_PLAYER_PRESET_BYTES: usize = 512 * 1024;

/// How the author's own menu looks, without its entries: they name slides of one course.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PresetMenu {
    /// The entries are numbered by their place.
    pub numbered: bool,
    /// A search field stands over the menu.
    pub search: bool,
}

/// A portable player preset (`.ccplayer.json`) capturing player layout,
/// chrome theme colours/mode, and chrome text overrides. Cover and logo
/// are stored by project-relative path reference only. Write it with
/// [`PlayerPreset::to_json`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerPreset {
    pub version: u32,
    pub player: PlayerSettings,
    pub theme: PlayerTheme,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub strings: BTreeMap<String, String>,
    /// Omitted where the course has no menu of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu: Option<PresetMenu>,
}

impl PlayerPreset {
    /// Build a [`PlayerPreset`] from a course's current player
    /// settings, player chrome theme, and chrome string overrides.
    ///
    /// [`PlayerSettings::english_labels`] stays behind: it speaks of the fonts
    /// in one package.
    #[must_use]
    pub fn from_course(course: &Course) -> Self {
        Self {
            version: PLAYER_PRESET_VERSION,
            player: PlayerSettings {
                english_labels: false,
                ..course.player.clone()
            },
            theme: course.theme.player.clone(),
            strings: course.strings.clone(),
            menu: course.menu.as_ref().map(|menu| PresetMenu {
                numbered: menu.numbered,
                search: menu.search,
            }),
        }
    }

    /// The preset as it is written to a file: with every part, also those at their default,
    /// which a course file leaves out. A part that is not there is one the preset does not
    /// know, and importing it leaves that part of the course alone.
    ///
    /// # Errors
    /// When a value cannot be written as JSON.
    pub fn to_json(&self) -> serde_json::Result<Json> {
        let mut preset = serde_json::to_value(self)?;
        if let Some(map) = preset.as_object_mut() {
            map.insert("player".to_owned(), every_player_part(&self.player));
            map.insert("theme".to_owned(), every_theme_part(&self.theme));
        }
        Ok(preset)
    }

    /// Give the parts that presets did not have from the start, and that `json` says nothing
    /// about, the value they have in `course`. `json` is what this preset was read from. The
    /// parts of the first presets were left out at their default, so there a missing one
    /// means the default.
    pub fn keep_unknown_parts(&mut self, json: &Json, course: &Course) {
        let known = |part: &str, key: &str| json.get(part).is_some_and(|p| p.get(key).is_some());
        let (to, from) = (&mut self.player, &course.player);
        let player = |key: &str| known("player", key);
        keep(
            player("show_submit"),
            &mut to.show_submit,
            &from.show_submit,
        );
        keep(
            player("learner_settings"),
            &mut to.learner_settings,
            &from.learner_settings,
        );
        keep(player("backdrop"), &mut to.backdrop, &from.backdrop);
        keep(player("size"), &mut to.size, &from.size);
        keep(
            player("phone_layout"),
            &mut to.phone_layout,
            &from.phone_layout,
        );
        keep(player("resume"), &mut to.resume, &from.resume);
        keep(player("swipe_prev"), &mut to.swipe_prev, &from.swipe_prev);
        keep(player("swipe_next"), &mut to.swipe_next, &from.swipe_next);
        keep(
            player("keyboard_shortcuts"),
            &mut to.keyboard_shortcuts,
            &from.keyboard_shortcuts,
        );
        keep(
            player("caption_style"),
            &mut to.caption_style,
            &from.caption_style,
        );
        keep(player("buttons"), &mut to.buttons, &from.buttons);
        let (to, from) = (&mut self.theme, &course.theme.player);
        let theme = |key: &str| known("theme", key);
        keep(theme("colors"), &mut to.colors, &from.colors);
        keep(theme("ground"), &mut to.ground, &from.ground);
        keep(theme("panel"), &mut to.panel, &from.panel);
        keep(theme("panel_text"), &mut to.panel_text, &from.panel_text);
        keep(theme("accent"), &mut to.accent, &from.accent);
        keep(theme("radius"), &mut to.radius, &from.radius);
        keep(theme("font"), &mut to.font, &from.font);
        keep(theme("theme_font"), &mut to.theme_font, &from.theme_font);
    }
}

fn keep<T: Clone>(known: bool, to: &mut T, from: &T) {
    if !known {
        to.clone_from(from);
    }
}

fn object<const N: usize>(parts: [(&str, Json); N]) -> Json {
    let parts = parts
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value));
    Json::Object(parts.collect::<Map<String, Json>>())
}

/// Every setting but [`PlayerSettings::english_labels`]. A new field does not compile here
/// until it is written, or left out on purpose; one that is written also belongs in
/// [`PlayerPreset::keep_unknown_parts`].
fn every_player_part(player: &PlayerSettings) -> Json {
    let PlayerSettings {
        show_bar,
        show_nav,
        show_submit,
        show_menu,
        show_seekbar,
        show_speed,
        show_fullscreen,
        learner_settings,
        logo,
        cover,
        backdrop,
        size,
        phone_layout,
        layout,
        show_title,
        show_volume,
        show_captions,
        show_transcript,
        navigation,
        next_requires,
        seekbar,
        resume,
        swipe_prev,
        swipe_next,
        keyboard_shortcuts,
        caption_style,
        buttons,
        english_labels: _,
    } = player;
    object([
        ("show_bar", json!(show_bar)),
        ("show_nav", json!(show_nav)),
        ("show_submit", json!(show_submit)),
        ("show_menu", json!(show_menu)),
        ("show_seekbar", json!(show_seekbar)),
        ("show_speed", json!(show_speed)),
        ("show_fullscreen", json!(show_fullscreen)),
        ("learner_settings", json!(learner_settings)),
        ("logo", json!(logo)),
        ("cover", json!(cover)),
        ("backdrop", json!(backdrop)),
        ("size", json!(size)),
        ("phone_layout", json!(phone_layout)),
        ("layout", json!(layout)),
        ("show_title", json!(show_title)),
        ("show_volume", json!(show_volume)),
        ("show_captions", json!(show_captions)),
        ("show_transcript", json!(show_transcript)),
        ("navigation", json!(navigation)),
        ("next_requires", json!(next_requires)),
        ("seekbar", json!(seekbar)),
        ("resume", json!(resume)),
        ("swipe_prev", json!(swipe_prev)),
        ("swipe_next", json!(swipe_next)),
        ("keyboard_shortcuts", json!(keyboard_shortcuts)),
        ("caption_style", json!(caption_style)),
        ("buttons", json!(buttons)),
    ])
}

/// Every part of the player's look, as [`every_player_part`].
fn every_theme_part(theme: &PlayerTheme) -> Json {
    let PlayerTheme {
        bar,
        bar_text,
        mode,
        colors,
        ground,
        panel,
        panel_text,
        accent,
        radius,
        font,
        theme_font,
    } = theme;
    object([
        ("bar", json!(bar)),
        ("bar_text", json!(bar_text)),
        ("mode", json!(mode)),
        ("colors", json!(colors)),
        ("ground", json!(ground)),
        ("panel", json!(panel)),
        ("panel_text", json!(panel_text)),
        ("accent", json!(accent)),
        ("radius", json!(radius)),
        ("font", json!(font)),
        ("theme_font", json!(theme_font)),
    ])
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
    PhoneLayout,
}

impl PlayerOverrideField {
    /// Every override, in inspector order.
    pub const ALL: [Self; 9] = [
        Self::NextRequires,
        Self::ShowBar,
        Self::ShowNav,
        Self::ShowSubmit,
        Self::ShowSeekbar,
        Self::ShowMenu,
        Self::SwipePrev,
        Self::SwipeNext,
        Self::PhoneLayout,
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
            Self::PhoneLayout => "phone_layout",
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
            phone_layout,
            // Rules of the slide alone: no course setting stands behind them.
            auto_advance: _,
            next_when: _,
            previous_when: _,
            uncounted: _,
            skip_in_review: _,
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
        if let Some(value) = phone_layout {
            settings.phone_layout = *value;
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
            PlayerOverrideField::PhoneLayout => self.phone_layout.is_some(),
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
            PlayerOverrideField::PhoneLayout => self.phone_layout = None,
        }
    }

    /// Whether nothing is set: no override and no rule of the slide's own.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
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
            phone_layout,
            auto_advance: _,
            next_when: _,
            previous_when: _,
            uncounted: _,
            skip_in_review: _,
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
        if phone_layout.is_some_and(|value| value != course.phone_layout) {
            out.push(PlayerOverrideField::PhoneLayout);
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

    /// Whether the learner's own settings are offered.
    #[must_use]
    pub const fn learner_settings_available(&self) -> bool {
        self.show_bar && self.learner_settings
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

    /// Whether the learner can reach the settings of their own on any slide. Hosts keep and
    /// use the learner's choices then, also on a slide without the player bar.
    #[must_use]
    pub fn offers_learner_settings(&self) -> bool {
        self.player.learner_settings
            && self
                .slides()
                .chain(self.banks.iter().flat_map(|bank| &bank.slides))
                .any(|slide| {
                    let own = slide.player.as_ref().and_then(|own| own.show_bar);
                    own.unwrap_or(self.player.show_bar)
                })
    }

    /// Whether the settings let the player bar's Submit button grade `slide`'s question. The
    /// player leaves the button out while the slide has one of its own
    /// ([`Slide::has_own_submit`]).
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

impl Slide {
    /// The slide's own Submit buttons: base-layer objects that show from the start and whose
    /// click always submits the question.
    pub fn own_submit_buttons(&self) -> impl Iterator<Item = &crate::Object> {
        self.objects.iter().filter(|o| {
            !o.editor_hidden
                && o.initial_state != "hidden"
                && self.triggers.iter().any(|t| {
                    !t.disabled
                        && t.action == Action::SubmitQuestion
                        && t.condition.is_none()
                        && matches!(&t.when, Event::Click { object } if *object == o.id)
                })
        })
    }

    /// Whether the slide has a button of its own that always submits its question, so the
    /// player bar does not add a second one. A slide with other work on the bar's Submit
    /// button keeps that button: nothing else would run those triggers.
    #[must_use]
    pub fn has_own_submit(&self) -> bool {
        let enabled = || self.triggers.iter().filter(|t| !t.disabled);
        let own = self.own_submit_buttons().next().is_some();
        own && !enabled().any(|t| {
            t.action != Action::SubmitQuestion
                && matches!(
                    t.when,
                    Event::Submit
                        | Event::PlayerButtonPressed {
                            button: PlayerButton::Submit,
                            ..
                        }
                )
        })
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
            background_layers: Vec::new(),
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
            component_copies: Vec::new(),
            preserve: false,
            text_levels: Vec::new(),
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
