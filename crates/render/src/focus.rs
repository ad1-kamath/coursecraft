//! Keyboard focus order and activation for the learner player.
//!
//! The manager only reports what the learner does: it turns keys into the same
//! [`Input`]s the pointer path sends and draws the focus ring. Every play-time
//! decision still belongs to `coursecraft-logic`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use coursecraft_course::{Link, ObjectKind, QuestionKind, RadioOption, Slide, Value};
use coursecraft_logic::{Input, MenuTarget, Player};
use egui::{Color32, Event, Id, Key, Modifiers, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::chrome::{play_pause_inputs, player_nav_limits, replay_inputs};
use crate::color::parse_color;
use crate::compose::{DrawItem, Hit, Visual, validate_frame};
use crate::design::relative_luminance;
use crate::drawer::{DrawerTab, DrawerView, available_tabs, visible_glossary, visible_menu_rows};
use crate::layout::SlideTransform;
use crate::phone::PhoneStage;
use crate::phone_order::{Planned, Plans};
pub use crate::video_controls::VideoControlKind;

/// Distance the hotspot keyboard cursor moves per arrow press, in slide pixels.
pub const HOTSPOT_STEP: f32 = 16.0;
/// Distance when Shift is held, in slide pixels.
pub const HOTSPOT_STEP_FINE: f32 = 4.0;

const DARK_RING: Color32 = Color32::from_rgb(0x1F, 0x1F, 0x1F);
const LIGHT_RING: Color32 = Color32::from_rgb(0xF2, 0xF2, 0xF5);

/// The keys that scroll a focused text or panel.
const SCROLL_KEYS: [Key; 6] = [
    Key::ArrowUp,
    Key::ArrowDown,
    Key::PageUp,
    Key::PageDown,
    Key::Home,
    Key::End,
];

/// One player-chrome button in the focus order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ChromeButton {
    /// The notice banner's dismiss button.
    DismissNotice,
    /// The review banner's Exit review button.
    ExitReview,
    /// Play the slide, or pause it while running. At the end it replays.
    PlayPause,
    /// Seek the current slide back to the start.
    Replay,
    /// The current slide's seek bar.
    Seek,
    /// Mute or unmute the player.
    Mute,
    /// The player volume slider.
    Volume,
    /// Open or close the outline drawer.
    Outline,
    /// Turn captions on or off.
    Captions,
    /// Open the learner's caption size and background menu.
    CaptionStyle,
    /// One row of the open caption menu, from the top.
    CaptionRow(usize),
    /// Open the menu of the languages the course is in.
    Language,
    /// One language of the open menu, from the top.
    LanguageRow(usize),
    /// Open the learner's own settings.
    Settings,
    /// One row of the open settings.
    Setting(LearnerSetting),
    /// Change the playback speed.
    Speed,
    Previous,
    Next,
    /// Submit the slide's question.
    Submit,
    /// Toggle full screen.
    Fullscreen,
    /// The drawer's close button.
    DrawerClose,
    /// One slide row in the open drawer.
    DrawerRow(String),
    /// One slide or link of the author's own menu, by its row's key.
    MenuRow(String),
    /// The search field of the author's own menu.
    MenuSearch,
    /// A tab on the bar, in the top bar layout.
    BarTab(DrawerTab),
    /// One of the author's own player buttons, by its id.
    Custom(String),
    /// Open the list of the author's own buttons, where the bar has no room for them.
    MoreButtons,
    /// A tab button in the drawer.
    DrawerTab(DrawerTab),
    /// One resource in the drawer's Resources tab.
    ResourceRow(String),
    /// The glossary search field.
    GlossarySearch,
    /// One term in the drawer's Glossary tab.
    GlossaryTerm(String),
    /// The transcript text in the drawer's Transcript tab.
    TranscriptText,
    /// Start the course over from the beginning.
    StartOver,
    /// The × button at the top-right of an open lightbox.
    CloseLightbox,
    /// The × button on an enlarged picture.
    CloseZoom,
    /// The × button on a video opened in a new window.
    CloseVideoWindow,
    /// Do not restart: the safe answer to the question.
    KeepGoing,
    /// Restart the course.
    ConfirmRestart,
}

/// One row of the learner's own settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LearnerSetting {
    /// The size of the player's texts and the captions.
    TextSize,
    HighContrast,
    LessMotion,
    /// The list of keys, folded in or out.
    Shortcuts,
}

impl LearnerSetting {
    /// The rows, from the top.
    pub const ALL: [Self; 4] = [
        Self::TextSize,
        Self::HighContrast,
        Self::LessMotion,
        Self::Shortcuts,
    ];

    /// The player label of the row.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::TextSize => "textSize",
            Self::HighContrast => "highContrast",
            Self::LessMotion => "lessMotion",
            Self::Shortcuts => "keyboardShortcuts",
        }
    }
}

/// A chrome preference change that the frame applies after the focus update.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChromeRequest {
    /// Mute when audible, otherwise restore the last audible level.
    ToggleMute,
    /// Move the volume by `delta`, clamped to `0.0..=1.0`.
    NudgeVolume(f32),
    /// Set the volume outright, clamped to `0.0..=1.0`.
    SetVolume(f32),
    /// Ask the host to toggle full screen.
    ToggleFullscreen,
    /// Ask the host to clear saved progress and restart.
    StartOver,
    /// Move keyboard focus into the search field of the open tab.
    FocusGlossarySearch,
    /// Open or close the caption size and background menu.
    ToggleCaptionMenu,
    /// Pick one row of the open caption menu, and close it.
    PickCaption(usize),
    /// Open or close the menu of the course's languages.
    ToggleLanguageMenu,
    /// Pick one language of the open menu, and close it.
    PickLanguage(usize),
    /// Open or close the list of the author's own buttons.
    ToggleMoreButtons,
    /// Open or close the learner's own settings.
    ToggleSettings,
    /// Press one row of the open settings.
    PressSetting(LearnerSetting),
}

/// Which transport controls the strip laid out this frame.
///
/// Narrow widths drop controls in a fixed order, and the focus list and access
/// tree must never offer a control that is not on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChromeVisibility {
    pub play: bool,
    pub replay: bool,
    pub seek: bool,
    pub volume: bool,
    pub volume_slider: bool,
    pub captions: bool,
    /// The caption style button beside the captions button.
    pub caption_style: bool,
    /// The rows of the open caption menu, 0 while it is closed: they follow the button.
    pub caption_rows: usize,
    /// The language button of a course in several languages.
    pub language: bool,
    /// The languages of the open menu, 0 while it is closed: their rows follow the button.
    pub language_rows: usize,
    pub outline: bool,
    /// The tabs of the top bar layout, in place of the menu button.
    pub tabs: bool,
    /// The button of the learner's own settings.
    pub settings: bool,
    /// The settings are open: their rows follow the button.
    pub settings_open: bool,
    /// The author's own buttons on the bar.
    pub custom: bool,
    /// The More button that takes their place.
    pub more: bool,
    /// The list of the More button is open: its rows follow the button.
    pub more_open: bool,
    pub previous: bool,
    pub next: bool,
    /// The Submit button, on a slide whose question is still open.
    pub submit: bool,
    pub speed: bool,
    pub fullscreen: bool,
    pub can_restart: bool,
    /// The slide menu stays open in a column beside the slide (the sidebar
    /// layout): its rows follow the strip in the focus order, with no close button.
    pub docked_menu: bool,
}

impl ChromeVisibility {
    /// Nothing is on screen.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            play: false,
            replay: false,
            seek: false,
            volume: false,
            volume_slider: false,
            captions: false,
            caption_style: false,
            caption_rows: 0,
            language: false,
            language_rows: 0,
            outline: false,
            tabs: false,
            settings: false,
            settings_open: false,
            custom: false,
            more: false,
            more_open: false,
            previous: false,
            next: false,
            submit: false,
            speed: false,
            fullscreen: false,
            can_restart: false,
            docked_menu: false,
        }
    }
}

impl Default for ChromeVisibility {
    fn default() -> Self {
        Self {
            play: true,
            replay: true,
            seek: true,
            volume: true,
            volume_slider: true,
            captions: true,
            // Opt-in like speed: only a layout that placed it turns this on.
            caption_style: false,
            caption_rows: 0,
            language: false,
            language_rows: 0,
            outline: true,
            tabs: false,
            settings: false,
            settings_open: false,
            custom: false,
            more: false,
            more_open: false,
            previous: true,
            next: true,
            submit: true,
            // Opt-in controls: only a layout that placed them turns these on.
            speed: false,
            fullscreen: false,
            can_restart: false,
            docked_menu: false,
        }
    }
}

/// A focusable identity that survives list rebuilds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FocusTarget {
    Object(String),
    /// A link inside `object`. `index` is its run order within the object.
    Link {
        object: String,
        index: usize,
        link: Link,
    },
    Choice(String),
    SequenceMove {
        choice: String,
        up: bool,
    },
    FillIn,
    /// The plus (`up`) or minus button of a "how many" question.
    CountStep {
        up: bool,
    },
    MatchRow(String),
    /// A word bank blank, by its index in the sentence.
    WordBankBlank(usize),
    /// A word bank word, by its index in the authored bank.
    WordBankWord(usize),
    Hotspot,
    HotspotChoice(String),
    DragItem(String),
    VideoControl {
        object: String,
        control: VideoControlKind,
    },
    /// A dialog layer with no focusable objects of its own; focus sits on the
    /// layer container so Tab and Shift+Tab stay inside it.
    DialogLayer(String),
    Chrome(ChromeButton),
}

impl FocusTarget {
    /// Is this target one of the player-chrome controls?
    #[must_use]
    pub fn is_chrome(&self) -> bool {
        matches!(self, Self::Chrome(_))
    }
}

/// A focus change reported by the web DOM layer rather than by egui's canvas.
///
/// The browser owns native `Tab` and screen-reader navigation, so these events
/// feed the same manager the keyboard does without a second implementation of
/// any action.
#[derive(Debug, Clone, PartialEq)]
pub enum ExternalFocus {
    /// DOM focus landed on one of our elements.
    Focused(FocusTarget),
    /// A button, radio or checkbox was clicked.
    Activated(FocusTarget),
    /// A radio option was chosen in a radio group object. Unlike
    /// [`ExternalFocus::Activated`], which steps to the next option, this picks
    /// the exact option the learner chose.
    RadioSelect { object: String, value: String },
    /// A key pressed on one of our elements. `repeat`: the key was already down.
    Key { key: Key, shift: bool, repeat: bool },
    /// The text of the focused field: an answer, a text input or a search of the menu.
    Text(String),
    /// A matching row was chosen.
    Match { left: String, right: Option<String> },
    /// DOM focus left the layer.
    Blurred,
}

/// The id of the fill-in text field, so focus can move into and out of it.
#[must_use]
pub fn fill_in_id() -> Id {
    Id::unique("coursecraft-fill-in")
}

/// The id of a text-entry input's field, so focus can move into and out of it.
#[must_use]
pub fn input_text_id(object: &str) -> Id {
    Id::unique(("coursecraft-input-text", object))
}

/// The text entry on the current slide that takes typing now, when a focus
/// trigger listens for it.
pub(crate) fn typing_in_watched_entry(ui: &Ui, player: &Player<'_>) -> Option<String> {
    let slide = player.current_slide()?;
    slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
        .filter(|object| matches!(object.kind, ObjectKind::TextEntry { .. }))
        .find(|object| {
            ui.memory(|m| m.has_focus(input_text_id(&object.id)))
                && player.listens_for_focus(&object.id)
        })
        .map(|object| object.id.clone())
}

/// How the keyboard drag gesture should be painted by the slide view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardDragVisual {
    pub item: String,
    /// `None` means "back to start".
    pub target: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct KeyboardDrag {
    item: String,
    targets: Vec<String>,
    index: usize,
    is_draggable_object: bool,
}

impl KeyboardDrag {
    fn current_target(&self) -> Option<&str> {
        self.targets.get(self.index).map(String::as_str)
    }
}

/// Build the focus order for the current player state.
///
/// Order: author `focus_order` objects, question controls, the base-layer
/// objects a click reaches, objects on visible layers, then player chrome.
/// `decorative` objects are never included.
#[must_use]
pub fn build_list(
    player: &Player<'_>,
    show_nav: bool,
    show_menu: bool,
    drawer_open: bool,
) -> Vec<FocusTarget> {
    build_list_with_visibility(
        player,
        show_nav,
        show_menu,
        drawer_open,
        ChromeVisibility::default(),
        &DrawerView::default(),
    )
}

/// One object or interactive group that can take keyboard focus on a slide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusCandidate {
    /// The object id, or the interactive group id when [`FocusCandidate::is_group`].
    pub id: String,
    pub is_group: bool,
    /// The owning layer, or `None` for the base layer.
    pub layer: Option<String>,
    /// The author's `focus_order`, when set.
    pub order: Option<u32>,
}

/// Every object and interactive group that can take keyboard focus on `slide`,
/// in the order the learner's Tab key visits them.
///
/// This is the static form of the rules in [`build_list`]: it does not depend on
/// player state. Items with an author `focus_order` come first, sorted by that
/// number (equal numbers keep their reading order); the rest follow in reading
/// order, the base layer first, then each layer in slide order. An interactive
/// group stands for its members. Decorative objects and the controls of a
/// hotspot or drag-and-drop question are never listed.
#[must_use]
pub fn focus_order_candidates(slide: &Slide) -> Vec<FocusCandidate> {
    let mut pointer: BTreeSet<&str> = BTreeSet::new();
    for trigger in slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.triggers.iter()))
    {
        if trigger.disabled {
            continue;
        }
        match &trigger.when {
            coursecraft_course::Event::Click { object }
            | coursecraft_course::Event::DoubleClick { object }
            | coursecraft_course::Event::RightClick { object }
            | coursecraft_course::Event::HoverStart { object, .. }
            | coursecraft_course::Event::HoverEnd { object } => {
                pointer.insert(object.as_str());
            }
            _ => {}
        }
    }
    let is_candidate = |object: &coursecraft_course::Object| {
        object.kind.input_kind().is_some()
            || object.drag.is_some()
            || matches!(
                object.kind,
                ObjectKind::Button { .. }
                    | ObjectKind::Hotspot { .. }
                    | ObjectKind::Marker { .. }
                    | ObjectKind::ScrollPanel { .. }
                    | ObjectKind::Video { .. }
            )
            || object.scrolls_text()
            || pointer.contains(object.id.as_str())
    };
    let is_control = |id: &str| {
        slide
            .question
            .as_ref()
            .is_some_and(|question| match question.kind {
                QuestionKind::Hotspot => question.hotspot_image.as_deref() == Some(id),
                QuestionKind::DragDrop => question.drag_items.iter().any(|d| d.item == id),
                _ => false,
            })
    };
    let mut all: Vec<FocusCandidate> = Vec::new();
    let mut seen_groups: BTreeSet<String> = BTreeSet::new();
    let mut consider = |object: &coursecraft_course::Object, layer: Option<&str>| {
        if let Some((group, _)) = slide.interactive_group_of_object(&object.id) {
            if seen_groups.insert(group.id.clone()) {
                all.push(FocusCandidate {
                    id: group.id.clone(),
                    is_group: true,
                    layer: layer.map(str::to_owned),
                    order: group.focus_order,
                });
            }
            return;
        }
        if object.decorative || is_control(&object.id) || !is_candidate(object) {
            return;
        }
        all.push(FocusCandidate {
            id: object.id.clone(),
            is_group: false,
            layer: layer.map(str::to_owned),
            order: object.focus_order,
        });
    };
    for object in &slide.objects {
        consider(object, None);
    }
    for layer in &slide.layers {
        for object in &layer.objects {
            consider(object, Some(layer.id.as_str()));
        }
    }
    let (mut ordered, default): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|candidate| candidate.order.is_some());
    // Stable: equal numbers keep their reading order.
    ordered.sort_by_key(|candidate| candidate.order);
    ordered.extend(default);
    ordered
}

/// The author's own buttons that are on the bar, or with `panel` in the drawer.
fn push_own_buttons(list: &mut Vec<FocusTarget>, player: &Player<'_>, panel: bool) {
    list.extend(
        crate::player_frame::custom_buttons::placed(player, panel)
            .into_iter()
            .map(|button| FocusTarget::Chrome(ChromeButton::Custom(button.id.clone()))),
    );
}

/// The open drawer's focus order: close, the tabs, the author's own buttons, then the chosen tab's items.
fn drawer_targets(player: &Player<'_>, drawer: &DrawerView, can_restart: bool) -> Vec<FocusTarget> {
    let course = player.course();
    let mut list = vec![FocusTarget::Chrome(ChromeButton::DrawerClose)];
    let tabs = available_tabs(course);
    if tabs.len() > 1 {
        list.extend(
            tabs.iter()
                .map(|tab| FocusTarget::Chrome(ChromeButton::DrawerTab(*tab))),
        );
    }
    push_own_buttons(&mut list, player, true);
    match drawer.effective_tab(course) {
        DrawerTab::Menu => {
            if let Some(rows) = visible_menu_rows(player, &drawer.menu_query) {
                if course.menu.as_ref().is_some_and(|menu| menu.search) {
                    list.push(FocusTarget::Chrome(ChromeButton::MenuSearch));
                }
                list.extend(
                    rows.into_iter()
                        .filter(|row| row.target != MenuTarget::Heading)
                        .map(|row| FocusTarget::Chrome(ChromeButton::MenuRow(row.key))),
                );
            } else {
                for slide in player.play_order() {
                    list.push(FocusTarget::Chrome(ChromeButton::DrawerRow(
                        slide.id.clone(),
                    )));
                }
            }
            if can_restart {
                list.push(FocusTarget::Chrome(ChromeButton::StartOver));
            }
        }
        DrawerTab::Resources => {
            for resource in &course.resources {
                list.push(FocusTarget::Chrome(ChromeButton::ResourceRow(
                    resource.id.clone(),
                )));
            }
        }
        DrawerTab::Glossary => {
            list.push(FocusTarget::Chrome(ChromeButton::GlossarySearch));
            for entry in visible_glossary(course, &drawer.query) {
                list.push(FocusTarget::Chrome(ChromeButton::GlossaryTerm(
                    entry.id.clone(),
                )));
            }
        }
        DrawerTab::Transcript => list.push(FocusTarget::Chrome(ChromeButton::TranscriptText)),
    }
    list
}

/// The transport strip's controls, in reading order, for those that were laid out.
fn push_strip_targets(
    list: &mut Vec<FocusTarget>,
    player: &Player<'_>,
    slide: &coursecraft_course::Slide,
    visibility: ChromeVisibility,
    show_menu: bool,
    show_nav: bool,
) {
    let started = player.state().started;
    if visibility.tabs && show_menu {
        list.extend(
            available_tabs(player.course())
                .into_iter()
                .map(|tab| FocusTarget::Chrome(ChromeButton::BarTab(tab))),
        );
    }
    if started && visibility.play {
        list.push(FocusTarget::Chrome(ChromeButton::PlayPause));
    }
    if started && visibility.replay {
        list.push(FocusTarget::Chrome(ChromeButton::Replay));
    }
    if started && visibility.seek && player.effective_player().seekbar_available() {
        list.push(FocusTarget::Chrome(ChromeButton::Seek));
    }
    if started && visibility.volume {
        list.push(FocusTarget::Chrome(ChromeButton::Mute));
    }
    if started && visibility.volume_slider {
        list.push(FocusTarget::Chrome(ChromeButton::Volume));
    }
    if visibility.captions && crate::media_driver::slide_has_captions(slide) {
        if visibility.caption_style {
            list.push(FocusTarget::Chrome(ChromeButton::CaptionStyle));
            list.extend(
                (0..visibility.caption_rows)
                    .map(|row| FocusTarget::Chrome(ChromeButton::CaptionRow(row))),
            );
        }
        list.push(FocusTarget::Chrome(ChromeButton::Captions));
    }
    if visibility.language {
        list.push(FocusTarget::Chrome(ChromeButton::Language));
        list.extend(
            (0..visibility.language_rows)
                .map(|row| FocusTarget::Chrome(ChromeButton::LanguageRow(row))),
        );
    }
    if visibility.settings {
        list.push(FocusTarget::Chrome(ChromeButton::Settings));
        if visibility.settings_open {
            list.extend(
                LearnerSetting::ALL
                    .map(|setting| FocusTarget::Chrome(ChromeButton::Setting(setting))),
            );
        }
    }
    if started && visibility.speed && player.course().player.show_speed {
        list.push(FocusTarget::Chrome(ChromeButton::Speed));
    }
    if visibility.outline && show_menu {
        list.push(FocusTarget::Chrome(ChromeButton::Outline));
    }
    if visibility.more {
        list.push(FocusTarget::Chrome(ChromeButton::MoreButtons));
    }
    if visibility.custom || visibility.more_open {
        push_own_buttons(list, player, false);
    }
    if visibility.previous && show_nav {
        let (is_first, _) = player_nav_limits(player, slide.id.as_str());
        if !is_first {
            list.push(FocusTarget::Chrome(ChromeButton::Previous));
        }
    }
    if visibility.next && show_nav {
        let (_, is_last) = player_nav_limits(player, slide.id.as_str());
        if !is_last {
            list.push(FocusTarget::Chrome(ChromeButton::Next));
        }
    }
    if visibility.submit && player.can_submit() {
        list.push(FocusTarget::Chrome(ChromeButton::Submit));
    }
    if started && visibility.fullscreen && player.course().player.show_fullscreen {
        list.push(FocusTarget::Chrome(ChromeButton::Fullscreen));
    }
}

/// The only stops while a card, an enlarged picture or a video window covers the course.
fn modal_targets(player: &Player<'_>) -> Option<Vec<FocusTarget>> {
    // The question whether to restart is modal over everything else.
    if player.restart_asked() {
        return Some(vec![
            FocusTarget::Chrome(ChromeButton::KeepGoing),
            FocusTarget::Chrome(ChromeButton::ConfirmRestart),
        ]);
    }
    // An enlarged picture is modal: the close button is the only stop.
    if player.zoomed_object().is_some() {
        return Some(vec![FocusTarget::Chrome(ChromeButton::CloseZoom)]);
    }
    // A video opened in a new window is modal: its controls (if any) and close button.
    if let Some(vid_id) = player.video_window_object() {
        let mut targets = Vec::new();
        if let Some((obj, _)) = player.current_slide().and_then(|s| s.object(vid_id))
            && matches!(
                obj.kind,
                ObjectKind::Video { controls, .. }
                    if controls != coursecraft_course::VideoControls::None
            )
        {
            targets.push(FocusTarget::VideoControl {
                object: vid_id.to_owned(),
                control: VideoControlKind::PlayPause,
            });
            targets.push(FocusTarget::VideoControl {
                object: vid_id.to_owned(),
                control: VideoControlKind::Seek,
            });
            targets.push(FocusTarget::VideoControl {
                object: vid_id.to_owned(),
                control: VideoControlKind::Mute,
            });
        }
        targets.push(FocusTarget::Chrome(ChromeButton::CloseVideoWindow));
        return Some(targets);
    }
    None
}

/// Build the focus order with only the chrome controls that were laid out.
#[must_use]
pub(crate) fn build_list_with_visibility(
    player: &Player<'_>,
    show_nav: bool,
    show_menu: bool,
    drawer_open: bool,
    visibility: ChromeVisibility,
    drawer: &DrawerView,
) -> Vec<FocusTarget> {
    if let Some(targets) = modal_targets(player) {
        return targets;
    }
    if drawer_open && !player.lightbox_open() && !player.dialog_layer_open() {
        return drawer_targets(player, drawer, visibility.can_restart);
    }
    let Some(slide) = player.current_slide() else {
        return Vec::new();
    };

    let mut ordered = Vec::new();
    let mut default = Vec::new();
    let link_targets = player.link_objects();
    let mut linked = Vec::new();
    let links_for = |id: &str| -> Vec<FocusTarget> {
        link_targets
            .iter()
            .find(|(object, _)| object == id)
            .map(|(object, links)| {
                links
                    .iter()
                    .enumerate()
                    .map(|(index, link)| FocusTarget::Link {
                        object: object.clone(),
                        index,
                        link: link.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    for id in player.keyboard_objects() {
        let focus_order = if let Some((obj, _layer)) = slide.object(&id) {
            if obj.decorative
                || is_control_object(player, slide, &id)
                || is_choice_object(slide, &id)
            {
                continue;
            }
            obj.focus_order
        } else if let Some((group, _layer)) = slide.interactive_group(&id) {
            group.focus_order
        } else {
            continue;
        };
        let target = FocusTarget::Object(id.clone());
        let video_controls = slide.object(&id).and_then(|(obj, _)| match &obj.kind {
            ObjectKind::Video {
                controls,
                new_window: false,
                ..
            } if *controls != coursecraft_course::VideoControls::None => Some(vec![
                FocusTarget::VideoControl {
                    object: id.clone(),
                    control: VideoControlKind::PlayPause,
                },
                FocusTarget::VideoControl {
                    object: id.clone(),
                    control: VideoControlKind::Seek,
                },
                FocusTarget::VideoControl {
                    object: id.clone(),
                    control: VideoControlKind::Mute,
                },
            ]),
            _ => None,
        });
        let links = links_for(&id);
        if !links.is_empty() {
            linked.push(id.clone());
        }
        match focus_order {
            Some(order) => {
                ordered.push((order, target));
                for link in links {
                    ordered.push((order, link));
                }
                if let Some(ctrls) = video_controls {
                    for ctrl in ctrls {
                        ordered.push((order, ctrl));
                    }
                }
            }
            None => {
                default.push(target);
                default.extend(links);
                if let Some(ctrls) = video_controls {
                    default.extend(ctrls);
                }
            }
        }
    }
    // Links on text that has no click trigger of its own still reach the
    // keyboard. They sit beside their object's place in the reading order.
    for (id, links) in &link_targets {
        if linked.iter().any(|linked| linked == id) {
            continue;
        }
        let focus_order = if let Some((obj, _)) = slide.object(id) {
            if obj.decorative
                || is_control_object(player, slide, id)
                || is_choice_object(slide, id)
                || slide.interactive_group_of_object(id).is_some()
            {
                continue;
            }
            obj.focus_order
        } else if let Some((group, _)) = slide.interactive_group(id) {
            group.focus_order
        } else {
            continue;
        };
        let targets: Vec<FocusTarget> = links
            .iter()
            .enumerate()
            .map(|(index, link)| FocusTarget::Link {
                object: id.clone(),
                index,
                link: link.clone(),
            })
            .collect();
        match focus_order {
            Some(order) => {
                for target in targets {
                    ordered.push((order, target));
                }
            }
            None => default.extend(targets),
        }
    }
    // Stable: equal focus_order values keep their default reading order.
    ordered.sort_by_key(|(order, _)| *order);

    let mut list: Vec<FocusTarget> = ordered.into_iter().map(|(_, target)| target).collect();
    if !player.base_objects_hidden() && !player.base_clicks_prevented() {
        list.extend(question_controls(player, slide));
    }
    list.extend(default);

    // An open dialog layer traps focus inside it: its slide's controls only,
    // with no transport chrome or other layers.
    if trap_dialog_focus(player, &mut list) {
        return list;
    }

    // An open lightbox traps focus inside the box: its slide's controls and
    // the close button, with no transport chrome.
    if player.lightbox_open() {
        list.push(FocusTarget::Chrome(ChromeButton::CloseLightbox));
        return list;
    }

    push_strip_targets(&mut list, player, slide, visibility, show_menu, show_nav);
    if visibility.docked_menu {
        list.extend(
            drawer_targets(player, drawer, visibility.can_restart)
                .into_iter()
                .filter(|t| *t != FocusTarget::Chrome(ChromeButton::DrawerClose)),
        );
    }
    list
}

/// Keep the focus list inside an open dialog layer, adding its container when
/// it has no focusable objects. Returns whether a dialog layer is open.
fn trap_dialog_focus(player: &Player<'_>, list: &mut Vec<FocusTarget>) -> bool {
    let Some(dialog) = player.active_dialog_layer() else {
        return false;
    };
    if list.is_empty() {
        list.push(FocusTarget::DialogLayer(dialog.id.clone()));
    }
    true
}

/// [`build_list`] with the notice banner's dismiss button first while a notice
/// is showing, so every caller agrees on the notice's place in the order.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_list_with_notice(
    player: &Player<'_>,
    show_nav: bool,
    show_menu: bool,
    drawer_open: bool,
    notice_showing: bool,
    review_showing: bool,
    visibility: ChromeVisibility,
    drawer: &DrawerView,
) -> Vec<FocusTarget> {
    let mut list =
        build_list_with_visibility(player, show_nav, show_menu, drawer_open, visibility, drawer);
    // A paused quiz with a time limit covers its question, so only the player's own
    // controls are left.
    if player.quiz_question_covered() {
        list.retain(|target| matches!(target, FocusTarget::Chrome(_)));
    }
    if player.dialog_layer_open() || player.restart_asked() {
        return list;
    }
    if review_showing {
        list.insert(0, FocusTarget::Chrome(ChromeButton::ExitReview));
    }
    if notice_showing {
        list.insert(0, FocusTarget::Chrome(ChromeButton::DismissNotice));
    }
    list
}

/// Objects that the hotspot or drag-and-drop question turns into controls.
/// Whether `id` draws one of the question's answer texts. A click on it picks the answer,
/// and the answer is the one focus stop, so the object is never a stop of its own.
fn is_choice_object(slide: &Slide, id: &str) -> bool {
    slide
        .question
        .as_ref()
        .is_some_and(|q| q.choices.iter().any(|c| c.object.as_deref() == Some(id)))
}

fn is_control_object(player: &Player<'_>, slide: &Slide, id: &str) -> bool {
    let Some(question) = slide.question.as_ref() else {
        return false;
    };
    if player.question_locked() {
        // While reviewing, the question still offers its own stops (`question_controls`),
        // so the hotspot image or a drag item must not be a second one.
        if !player.is_reviewing() {
            return false;
        }
    }
    match question.kind {
        QuestionKind::Hotspot => question.hotspot_image.as_deref() == Some(id),
        QuestionKind::DragDrop => question.drag_items.iter().any(|d| d.item == id),
        _ => false,
    }
}

/// The items of a sequence with drop-downs in the order of their rows on screen.
fn list_row_order(question: &coursecraft_course::Question, player: &Player<'_>) -> Vec<String> {
    let authored: Vec<String> = question.choices.iter().map(|c| c.id.clone()).collect();
    if is_permutation(player.sequence_order(), &authored) {
        player.sequence_order().to_vec()
    } else {
        authored
    }
}

fn question_controls(player: &Player<'_>, slide: &Slide) -> Vec<FocusTarget> {
    if player.question_locked() && !player.is_reviewing() {
        return Vec::new();
    }
    answer_targets(player, slide)
}

/// Includes submitted answers for the accessibility tree, outside the tab order.
pub(crate) fn answer_targets(player: &Player<'_>, slide: &Slide) -> Vec<FocusTarget> {
    let Some(question) = slide.question.as_ref() else {
        return Vec::new();
    };
    match question.kind {
        QuestionKind::MultipleChoice
        | QuestionKind::MultipleResponse
        | QuestionKind::TrueFalse
        | QuestionKind::Likert => {
            let authored: Vec<String> = question.choices.iter().map(|c| c.id.clone()).collect();
            let order = player.choice_order();
            let order = if is_permutation(&order, &authored) {
                order
            } else {
                authored
            };
            order.into_iter().map(FocusTarget::Choice).collect()
        }
        QuestionKind::FillIn
        | QuestionKind::Numeric
        | QuestionKind::ShortAnswer
        | QuestionKind::Essay => {
            // A fill-in bound to a text entry object is typed into through
            // that object's own stop; there is no fill-in row to stop on.
            if question.kind == QuestionKind::FillIn && question.input_object.is_some() {
                Vec::new()
            } else {
                let mut controls = vec![FocusTarget::FillIn];
                // A field too narrow for the buttons has none to stop on.
                let buttons = question.asks_how_many()
                    && !player.is_reviewing()
                    && crate::compose::typed_field_rect(player, slide)
                        .and_then(|field| crate::count_field::button_rect(field, true))
                        .is_some();
                if buttons {
                    controls.extend([false, true].map(|up| FocusTarget::CountStep { up }));
                }
                controls
            }
        }
        QuestionKind::Sequence if question.drop_downs => list_row_order(question, player)
            .into_iter()
            .map(FocusTarget::MatchRow)
            .collect(),
        QuestionKind::Sequence => {
            if player.is_reviewing() {
                // The sequence buttons are not composed while reviewing.
                return Vec::new();
            }
            let authored: Vec<String> = question.choices.iter().map(|c| c.id.clone()).collect();
            let order: Vec<String> = if is_permutation(player.sequence_order(), &authored) {
                player.sequence_order().to_vec()
            } else {
                authored
            };
            let last = order.len().saturating_sub(1);
            let mut controls = Vec::new();
            for (i, id) in order.iter().enumerate() {
                if i > 0 {
                    controls.push(FocusTarget::SequenceMove {
                        choice: id.clone(),
                        up: true,
                    });
                }
                if i < last {
                    controls.push(FocusTarget::SequenceMove {
                        choice: id.clone(),
                        up: false,
                    });
                }
            }
            controls
        }
        QuestionKind::Matching => question
            .pairs
            .iter()
            .map(|p| FocusTarget::MatchRow(p.id.clone()))
            .collect(),
        QuestionKind::WordBank => {
            // Blanks first (sentence order), then the bank words in display
            // order. A used word leaves the bank unless words may be reused.
            let mut controls: Vec<FocusTarget> = (0..question.word_bank_blanks().len())
                .map(FocusTarget::WordBankBlank)
                .collect();
            let bank_len = question.word_bank_words().len();
            let authored: Vec<usize> = (0..bank_len).collect();
            let shown = player.word_bank_order();
            let order: &[usize] =
                if shown.len() == bank_len && authored.iter().all(|idx| shown.contains(idx)) {
                    shown
                } else {
                    &authored
                };
            let used: std::collections::BTreeSet<usize> =
                player.word_bank_fills().iter().copied().flatten().collect();
            if player.is_reviewing() {
                // The words left over cannot be picked up any more.
                return controls;
            }
            controls.extend(
                order
                    .iter()
                    .copied()
                    .filter(|idx| question.word_bank_reuse || !used.contains(idx))
                    .map(FocusTarget::WordBankWord),
            );
            controls
        }
        QuestionKind::Hotspot => {
            let labelled: Vec<FocusTarget> = question
                .regions
                .iter()
                .filter(|r| !r.label.trim().is_empty())
                .map(|r| FocusTarget::HotspotChoice(r.id.clone()))
                .collect();
            if labelled.is_empty() {
                vec![FocusTarget::Hotspot]
            } else {
                labelled
            }
        }
        QuestionKind::DragDrop => question
            .drag_items
            .iter()
            .filter(|d| !is_decorative(slide, &d.item))
            // A hidden, finished-exit or disabled item cannot be dragged, so Tab skips it.
            .filter(|d| player.object_is_live(&d.item))
            .filter(|d| player.object_state(&d.item) != Some("disabled"))
            .map(|d| FocusTarget::DragItem(d.item.clone()))
            .collect(),
        QuestionKind::Freeform => player
            .final_options()
            .into_iter()
            .map(FocusTarget::Object)
            .collect(),
    }
}

fn is_decorative(slide: &Slide, id: &str) -> bool {
    if slide.interactive_group(id).is_some() {
        return false;
    }
    slide.object(id).is_some_and(|(obj, _)| obj.decorative)
}

fn is_permutation(order: &[String], authored: &[String]) -> bool {
    order.len() == authored.len()
        && authored.iter().all(|id| order.contains(id))
        && order.iter().all(|id| authored.contains(id))
}

fn first_target_on_layer(player: &Player<'_>, layer: &str) -> Option<FocusTarget> {
    let slide = player.current_slide()?;
    for id in player.keyboard_objects() {
        if let Some((obj, owner)) = slide.object(&id) {
            if owner != Some(layer) || obj.decorative || is_control_object(player, slide, &id) {
                continue;
            }
            return Some(FocusTarget::Object(id));
        }
        if let Some((_group, owner)) = slide.interactive_group(&id)
            && owner == Some(layer)
        {
            return Some(FocusTarget::Object(id));
        }
    }
    None
}

/// The first of `list` that stands on `layer`.
fn first_of_layer(player: &Player<'_>, layer: &str, list: &[FocusTarget]) -> Option<FocusTarget> {
    let slide = player.current_slide()?;
    list.iter()
        .find(|target| {
            let (FocusTarget::Object(id) | FocusTarget::Link { object: id, .. }) = target else {
                return false;
            };
            let owner = match slide.object(id) {
                Some((_, owner)) => owner,
                None => slide.interactive_group(id).and_then(|(_, owner)| owner),
            };
            owner == Some(layer)
        })
        .cloned()
}

/// Whether `object` is a text-entry input on the current slide.
fn focused_is_text_entry(player: &Player<'_>, object: &str) -> bool {
    player
        .current_slide()
        .and_then(|slide| slide.object(object))
        .is_some_and(|(obj, _)| matches!(obj.kind, ObjectKind::TextEntry { .. }))
}

/// The current open drop targets for the drag-and-drop question.
fn open_targets(player: &Player<'_>) -> Vec<String> {
    if player.question_locked() {
        return Vec::new();
    }
    player
        .current_slide()
        .and_then(|s| s.question.as_ref())
        .filter(|q| q.kind == QuestionKind::DragDrop)
        .map(|q| {
            q.drop_targets
                .iter()
                .filter(|id| player.object_is_live(id))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// Owns the keyboard focus list and the keyboard-only interaction state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FocusManager {
    focused: Option<FocusTarget>,
    list: Vec<FocusTarget>,
    prev_slide: Option<String>,
    prev_layers: Vec<String>,
    prev_drawer: bool,
    /// The column the slide was last drawn as on a phone. Items are already in it.
    column: Option<Arc<PhoneStage>>,
    /// Whether the slide shows as a column in this frame.
    in_column: bool,
    /// What the column shows, in its order.
    plans: Plans,
    /// What was last brought into view in the column.
    revealed: Option<FocusTarget>,
    /// The learner hasn't moved focus on this slide yet, so it tracks the first
    /// item: an earlier object can appear later through its timing window.
    auto_first: bool,
    /// A layer that opened with nothing to focus yet. Its first item takes the focus when it
    /// appears, unless the learner has moved the focus meanwhile.
    awaiting_layer: Option<String>,
    keyboard_mode: bool,
    hovered: Option<String>,
    drag: Option<KeyboardDrag>,
    /// Last `(item, target)` reported via `Input::DragOver` for keyboard drag.
    last_drag_over: Option<(String, Option<String>)>,
    hotspot_cursor: Option<(f32, f32)>,
    last_ring: Option<Rect>,
    last_ring_cutouts: Vec<Rect>,
    /// Events pushed by the web DOM layer, processed on the next update.
    external: Vec<ExternalFocus>,
    /// The DOM owns typing in the fill-in, so egui must not request focus for it.
    dom_focus_owner: bool,
    /// The notice banner's dismiss button is showing, so it leads the focus list.
    notice_visible: bool,
    /// Which transport controls the strip laid out this frame.
    chrome: ChromeVisibility,
    /// A volume change requested by keyboard or the DOM layer.
    chrome_request: Option<ChromeRequest>,
    /// Input objects whose arrow keys belong to the control, not slide nav.
    input_arrows: BTreeSet<String>,
    /// Scrolling texts: only Up and Down belong to them.
    text_arrows: BTreeSet<String>,
    /// The link that had the focus last, so that a scrolling text moves to it only once.
    last_link: Option<(String, usize)>,
    /// DOM text-entry buffers, committed on Enter or when focus leaves.
    text_buffers: BTreeMap<String, String>,
    /// What the learner chose inside the open drawer.
    drawer: DrawerView,
    /// Whether a lightbox was open on the last rebuild.
    lightbox_open: bool,
    /// The target focus should return to when the lightbox closes.
    lightbox_return: Option<FocusTarget>,
    /// The active dialog layer on the last rebuild.
    active_dialog: Option<String>,
    /// Return targets for the open dialog layers, bottom to top.
    dialog_returns: Vec<(String, Option<FocusTarget>)>,
    /// The underlying slide keeps its own stack while a lightbox is open.
    lightbox_dialog_returns: Vec<(String, Option<FocusTarget>)>,
    /// The slide id that was active when the lightbox opened, so a jump out of
    /// the lightbox does not restore the old slide's dialog return stack.
    lightbox_base_slide: Option<String>,
    /// Slide entry sequence of the previous rebuild, and of the lightbox's base
    /// slide, so jumping from a lightbox to its own base slide resets focus.
    prev_slide_entry_seq: u64,
    lightbox_base_entry_seq: Option<u64>,
    /// An opener remembered between the frame that saw a new dialog and the
    /// next rebuild.
    pending_dialog_opener: Option<(String, FocusTarget)>,
    /// Dialog layer id that newly opened during the most recent rebuild.
    opened_dialog_this_frame: Option<String>,
    /// Whether the question about a restart showed on the last rebuild.
    restart_asked: bool,
    /// What had the focus before the question.
    restart_return: Option<FocusTarget>,
    /// The slide entry the question showed on.
    restart_entry: u64,
    /// Whether a picture was enlarged on the last rebuild.
    zoom_open: bool,
    /// The picture focus returns to when the enlarged view closes.
    zoom_return: Option<FocusTarget>,
    /// Whether a video window was open on the last rebuild.
    video_window_open: bool,
    /// The video object focus returns to when the video window closes.
    video_window_return: Option<FocusTarget>,
    /// One-shot announcement queued by keyboard activation (e.g. marker cap reached).
    pending_announcement: Option<String>,
    /// The count of the last focus request of a trigger that was carried out.
    focus_request_seen: u64,
    /// Word bank: a bank word picked up with Enter/Space, waiting for a blank.
    word_bank_pick: Option<usize>,
    /// Word bank: the blank focused most recently, waiting for a bank word.
    word_bank_blank: Option<usize>,
    /// Per-video control bars visible in the most recent frame.
    video_bars: Vec<crate::video_controls::VideoBarView>,
}

/// Which chrome controls the caller allows this frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChromeOptions {
    pub show_nav: bool,
    pub show_menu: bool,
}

impl FocusManager {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue a focus change reported by the web DOM layer.
    pub fn external(&mut self, event: ExternalFocus) {
        self.external.push(event);
    }

    /// Take and clear any pending one-shot screen-reader announcement.
    pub fn take_announcement(&mut self) -> Option<String> {
        self.pending_announcement.take()
    }

    /// Tell the manager whether a DOM element owns typing on the current frame.
    ///
    /// When true, the egui fill-in never requests focus, so the DOM input keeps
    /// the learner's keystrokes and caret.
    pub fn set_dom_focus_owner(&mut self, owns: bool) {
        self.dom_focus_owner = owns;
    }

    /// Whether a DOM element owns typing (see [`FocusManager::set_dom_focus_owner`]).
    #[must_use]
    pub fn dom_focus_owner(&self) -> bool {
        self.dom_focus_owner
    }

    /// Replace what the learner chose inside the drawer. The frame calls this
    /// before every update from the state it paints.
    pub fn set_drawer_view(&mut self, view: DrawerView) {
        self.drawer = view;
    }

    /// Update the per-video control bars visible in the most recent frame.
    pub fn set_video_bars(&mut self, bars: Vec<crate::video_controls::VideoBarView>) {
        self.video_bars = bars;
    }

    /// Per-video control bars from the most recent frame.
    #[must_use]
    pub(crate) fn video_bars(&self) -> &[crate::video_controls::VideoBarView] {
        &self.video_bars
    }

    /// The drawer tab, search text and open term as keyboard activation left them.
    #[must_use]
    pub fn drawer_view(&self) -> &DrawerView {
        &self.drawer
    }

    /// Whether the focus list is currently trapped inside a lightbox.
    #[must_use]
    pub fn lightbox_open(&self) -> bool {
        self.lightbox_open
    }

    /// Remember what to focus again when the lightbox closes. The player frame
    /// calls this with the object whose click opened the box.
    pub fn remember_lightbox_opener(&mut self, target: Option<FocusTarget>) {
        if let Some(target) = target {
            self.lightbox_return = Some(target);
        }
    }

    /// The active dialog layer id on the last rebuild.
    #[must_use]
    pub fn active_dialog(&self) -> Option<&str> {
        self.active_dialog.as_deref()
    }

    /// The dialog layer id that newly opened on the most recent rebuild, if any.
    #[must_use]
    pub fn dialog_opened_this_frame(&self) -> Option<&str> {
        self.opened_dialog_this_frame.as_deref()
    }

    /// Remember what to focus again when `dialog_id` closes. The player frame
    /// calls this with the object whose click opened the dialog layer.
    pub fn remember_dialog_opener(&mut self, dialog_id: &str, target: Option<FocusTarget>) {
        let Some(target) = target else {
            return;
        };
        if let Some((_, slot)) = self
            .dialog_returns
            .iter_mut()
            .rev()
            .find(|(id, _)| id == dialog_id)
        {
            *slot = Some(target);
        } else {
            self.pending_dialog_opener = Some((dialog_id.to_owned(), target));
        }
    }

    /// Tell the manager whether the notice banner's dismiss button is showing.
    ///
    /// The player frame calls this every frame from the same state that draws
    /// the banner, so the focus list and the banner can never disagree.
    pub fn set_notice_visible(&mut self, visible: bool) {
        self.notice_visible = visible;
    }

    /// Tell the manager which transport controls the strip has room for.
    pub fn set_chrome_visibility(&mut self, visibility: ChromeVisibility) {
        self.chrome = visibility;
    }

    /// The visibility last reported by the strip.
    #[must_use]
    pub fn chrome_visibility(&self) -> ChromeVisibility {
        self.chrome
    }

    /// Take the pending volume request, if any.
    #[must_use]
    pub fn take_chrome_request(&mut self) -> Option<ChromeRequest> {
        self.chrome_request.take()
    }

    /// Consume a queued DOM activation for [`ChromeButton::StartOver`] while
    /// the ended card is shown (when normal focus updates are skipped).
    pub fn take_external_start_over(&mut self) -> bool {
        let mut activated = false;
        self.external.retain(|event| {
            if matches!(
                event,
                ExternalFocus::Activated(FocusTarget::Chrome(ChromeButton::StartOver))
            ) {
                activated = true;
                false
            } else {
                true
            }
        });
        activated
    }

    /// Push queued external key presses into egui's input.
    ///
    /// They then travel through the ordinary [`FocusManager::handle_keys`] and
    /// chrome paths, so an external key behaves exactly like a canvas key.
    pub fn flush_external_keys(&mut self, ui: &Ui) {
        let mut keys = Vec::new();
        self.external.retain(|event| match event {
            ExternalFocus::Key { key, shift, repeat } => {
                keys.push((*key, *shift, *repeat));
                false
            }
            _ => true,
        });
        if keys.is_empty() {
            return;
        }
        let mut any_shift = false;
        ui.input_mut(|input| {
            for (key, shift, repeat) in keys {
                any_shift |= shift;
                input.events.push(Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat,
                    modifiers: if shift {
                        Modifiers::SHIFT
                    } else {
                        Modifiers::NONE
                    },
                });
            }
            if any_shift {
                input.modifiers.shift = true;
            }
        });
    }

    /// Apply the queued non-key external events.
    #[cfg(test)]
    pub(crate) fn process_external(
        &mut self,
        player: &Player<'_>,
        drawer_open: &mut bool,
        inputs: &mut Vec<Input>,
    ) {
        let mut captions_on = false;
        let mut notice_dismissed = false;
        self.process_external_with_captions(
            player,
            drawer_open,
            inputs,
            &mut captions_on,
            &mut notice_dismissed,
        );
    }

    fn process_external_with_captions(
        &mut self,
        player: &Player<'_>,
        drawer_open: &mut bool,
        inputs: &mut Vec<Input>,
        captions_on: &mut bool,
        notice_dismissed: &mut bool,
    ) {
        // Text typed before the question about a restart stays until the learner goes on.
        let hold_text = player.restart_asked();
        for event in std::mem::take(&mut self.external) {
            match event {
                ExternalFocus::Focused(target) => {
                    if !hold_text && self.focused.as_ref() != Some(&target) {
                        self.commit_text_buffer(inputs);
                    }
                    self.focus_external(target, player);
                }
                ExternalFocus::Activated(target) => {
                    if !hold_text && self.focused.as_ref() != Some(&target) {
                        self.commit_text_buffer(inputs);
                    }
                    if self.focus_external(target, player) {
                        self.activate(player, drawer_open, inputs, captions_on, notice_dismissed);
                    }
                }
                ExternalFocus::RadioSelect { object, value } => {
                    self.radio_select(player, object, value, inputs);
                }
                // Keys were turned into ordinary egui events by `flush_external_keys`.
                ExternalFocus::Key { .. } => {}
                ExternalFocus::Text(text) => self.take_external_text(player, text, inputs),
                ExternalFocus::Match { left, right } => {
                    inputs.push(Input::MatchSelected { left, right });
                }
                ExternalFocus::Blurred => {
                    if !hold_text {
                        self.commit_text_buffer(inputs);
                    }
                    self.keyboard_mode = false;
                }
            }
        }
    }

    /// Put a text typed outside the canvas where the focus is. Only the question's own
    /// field answers the question.
    fn take_external_text(&mut self, player: &Player<'_>, text: String, inputs: &mut Vec<Input>) {
        match &self.focused {
            Some(FocusTarget::Object(id)) if focused_is_text_entry(player, id) => {
                self.text_buffers.insert(id.clone(), text);
            }
            Some(FocusTarget::Chrome(ChromeButton::MenuSearch)) => self.drawer.menu_query = text,
            Some(FocusTarget::Chrome(ChromeButton::GlossarySearch)) => self.drawer.query = text,
            Some(FocusTarget::FillIn) => inputs.push(Input::TextEntered { text }),
            _ => {}
        }
    }

    /// Focus a radio group object and pick the option the learner chose. An
    /// unknown option or a group that is not in the focus list does nothing.
    fn radio_select(
        &mut self,
        player: &Player<'_>,
        object: String,
        value: String,
        inputs: &mut Vec<Input>,
    ) {
        let target = FocusTarget::Object(object.clone());
        let is_option = player
            .current_slide()
            .and_then(|slide| slide.object(&object))
            .is_some_and(|(obj, _)| {
                matches!(
                    &obj.kind,
                    ObjectKind::RadioGroup { options, .. }
                        if options.iter().any(|option| option.value == value)
                )
            });
        if !is_option {
            return;
        }
        if self.focused.as_ref() != Some(&target) {
            self.commit_text_buffer(inputs);
        }
        if self.focus_external(target, player) {
            inputs.push(Input::SetInputValue {
                object,
                value: Value::Text(value),
            });
        }
    }

    /// Commit the screen-reader text typed into the focused text entry, if any.
    fn commit_text_buffer(&mut self, inputs: &mut Vec<Input>) {
        if let Some(FocusTarget::Object(id)) = self.focused.clone()
            && let Some(text) = self.text_buffers.remove(&id)
        {
            inputs.push(Input::SetInputValue {
                object: id,
                value: Value::Text(text),
            });
        }
    }

    /// Take the text typed outside the canvas into the focused entry, for an act of the
    /// learner that `keeps` does not name as the entry's own.
    pub(crate) fn take_pending_text(&mut self, keeps: impl Fn(&str) -> bool) -> Vec<Input> {
        let mut inputs = Vec::new();
        if let Some(FocusTarget::Object(id)) = &self.focused
            && !keeps(id)
        {
            self.commit_text_buffer(&mut inputs);
        }
        inputs
    }

    /// Give the focus to the object a `set_focus` action named, once per request. An
    /// object that cannot take the focus now is left alone.
    fn follow_focus_request(&mut self, player: &Player<'_>, inputs: &mut Vec<Input>) {
        let request = player.focus_request();
        let count = request.map_or(0, |(count, _)| count);
        if count == self.focus_request_seen {
            return;
        }
        self.focus_request_seen = count;
        let Some((_, object)) = request else {
            return;
        };
        let target = self
            .list
            .iter()
            .find(|target| match target {
                FocusTarget::Object(id) | FocusTarget::DragItem(id) => id == object,
                _ => false,
            })
            .or_else(|| {
                self.list.iter().find(|target| match target {
                    FocusTarget::Link { object: id, .. }
                    | FocusTarget::VideoControl { object: id, .. } => id == object,
                    _ => false,
                })
            })
            .cloned();
        if let Some(target) = target {
            if self.focused.as_ref() != Some(&target) {
                self.commit_text_buffer(inputs);
            }
            self.focus_external(target, player);
        }
    }

    fn focus_external(&mut self, target: FocusTarget, player: &Player<'_>) -> bool {
        if !self.list.contains(&target) {
            return false;
        }
        let keeps_drag = matches!(
            (&self.drag, &target),
            (Some(drag), FocusTarget::DragItem(id) | FocusTarget::Object(id)) if &drag.item == id
        );
        if !keeps_drag {
            self.drag = None;
        }
        self.focused = Some(target);
        self.keyboard_mode = true;
        self.auto_first = false;
        self.awaiting_layer = None;
        if matches!(self.focused, Some(FocusTarget::Hotspot)) {
            self.reset_hotspot(player);
        } else {
            self.hotspot_cursor = None;
        }
        true
    }

    /// Move keyboard focus to a row of a menu on the bar, which joins the focus order with
    /// the visibility the frame reports.
    pub(crate) fn focus_menu_row(&mut self, row: ChromeButton) {
        self.drag = None;
        self.hotspot_cursor = None;
        self.focused = Some(FocusTarget::Chrome(row));
        self.keyboard_mode = true;
        self.auto_first = false;
    }

    /// Current focus target. `None` when the list is empty.
    #[must_use]
    pub fn focused(&self) -> Option<&FocusTarget> {
        self.focused.as_ref()
    }

    /// The focus list built on the most recent update.
    #[must_use]
    pub fn list(&self) -> &[FocusTarget] {
        &self.list
    }

    /// Whether the focus ring is showing.
    #[must_use]
    pub fn keyboard_mode(&self) -> bool {
        self.keyboard_mode
    }

    /// The object whose hover the keyboard focus is holding, if any.
    #[must_use]
    pub fn hovered_object(&self) -> Option<&str> {
        self.hovered.as_deref()
    }

    /// The screen-space ring rect from the most recent paint. Test hook.
    #[must_use]
    pub fn ring_rect(&self) -> Option<Rect> {
        self.last_ring
    }

    /// The word bank word picked up by keyboard, if any, so the slide view
    /// can paint it picked up like a pointer-picked word.
    #[must_use]
    pub fn word_bank_pick(&self) -> Option<usize> {
        self.word_bank_pick
    }

    /// The keyboard drag gesture to paint, if one is held.
    #[must_use]
    pub fn drag_visual(&self) -> Option<KeyboardDragVisual> {
        let drag = self.drag.as_ref()?;
        Some(KeyboardDragVisual {
            item: drag.item.clone(),
            target: drag.current_target().map(str::to_owned),
        })
    }

    /// Whether this key belongs to the focused slide control rather than chrome.
    #[must_use]
    pub fn captures_arrow(&self, key: Key) -> bool {
        if self.drag.is_some() {
            return matches!(
                key,
                Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
            );
        }
        if let Some(FocusTarget::Object(id)) = &self.focused
            && self.input_arrows.contains(id)
        {
            return matches!(
                key,
                Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
            );
        }
        if let Some(FocusTarget::Object(id)) = &self.focused
            && self.text_arrows.contains(id)
        {
            return matches!(key, Key::ArrowUp | Key::ArrowDown);
        }
        match self.focused {
            Some(FocusTarget::Hotspot | FocusTarget::FillIn) => matches!(
                key,
                Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
            ),
            Some(FocusTarget::MatchRow(_)) => {
                matches!(key, Key::ArrowUp | Key::ArrowDown)
            }
            Some(FocusTarget::WordBankWord(_)) => matches!(
                key,
                Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
            ),
            Some(FocusTarget::DragItem(_)) => matches!(
                key,
                Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
            ),
            Some(FocusTarget::Chrome(ChromeButton::Seek | ChromeButton::Volume)) => matches!(
                key,
                Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
            ),
            Some(FocusTarget::VideoControl {
                control: VideoControlKind::Seek,
                ..
            }) => matches!(key, Key::ArrowLeft | Key::ArrowRight),
            _ => false,
        }
    }

    /// Rebuild focus and turn this frame's keys into runtime inputs.
    pub fn update(
        &mut self,
        ui: &Ui,
        player: &Player<'_>,
        show_nav: bool,
        show_menu: bool,
        drawer_open: &mut bool,
        pointer_hovered: Option<&str>,
    ) -> Vec<Input> {
        let mut captions_on = false;
        let mut notice_dismissed = false;
        self.update_with_captions(
            ui,
            player,
            ChromeOptions {
                show_nav,
                show_menu,
            },
            drawer_open,
            pointer_hovered,
            &mut captions_on,
            &mut notice_dismissed,
        )
    }

    /// Like [`FocusManager::update`], and lets the captions button toggle
    /// [`crate::PlayerFrame::captions_on`] and a notice activation dismiss it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_with_captions(
        &mut self,
        ui: &Ui,
        player: &Player<'_>,
        chrome: ChromeOptions,
        drawer_open: &mut bool,
        pointer_hovered: Option<&str>,
        captions_on: &mut bool,
        notice_dismissed: &mut bool,
    ) -> Vec<Input> {
        let show_nav = chrome.show_nav;
        let show_menu = chrome.show_menu;
        let mut inputs = Vec::new();
        self.flush_external_keys(ui);
        let before_focus = self.focused.clone();
        let before_mode = self.keyboard_mode;
        let focus_key = any_focus_key(ui);

        if ui.input(|i| i.pointer.any_pressed()) {
            self.keyboard_mode = false;
        }
        // The ring is off, so the learner can't see what has focus. The first
        // key only shows it: it neither moves focus nor activates anything.
        let ring_key = reveal_key(ui);

        let slide_changed = self.rebuild(player, show_nav, show_menu, *drawer_open);
        // With nothing focusable (a slide with no bar and no controls) the keys
        // reveal nothing, so they stay free for the slide's own key triggers.
        let ring_key = ring_key && !self.list.is_empty();

        let searches = |view: &DrawerView| (view.query.clone(), view.menu_query.clone());
        let searched = searches(&self.drawer);
        self.process_external_with_captions(
            player,
            drawer_open,
            &mut inputs,
            captions_on,
            notice_dismissed,
        );
        if searches(&self.drawer) != searched {
            // The rows to focus and to read follow the search in the next frame.
            ui.ctx().request_repaint();
        }

        self.follow_focus_request(player, &mut inputs);

        let reveal = !self.keyboard_mode && ring_key;
        if ring_key && !reveal {
            self.auto_first = false;
        }
        if ring_key {
            self.keyboard_mode = true;
        }

        if matches!(self.focused, Some(FocusTarget::Hotspot)) && self.hotspot_cursor.is_none() {
            self.reset_hotspot(player);
        }
        if self.focused.is_some()
            && !matches!(self.focused, Some(FocusTarget::Hotspot))
            && self.hotspot_cursor.is_some()
        {
            self.hotspot_cursor = None;
        }

        let popup_open = egui::Popup::is_any_open(ui.ctx());
        if !popup_open {
            if reveal {
                consume_reveal_keys(ui);
                // Revealing the ring after clicking into the field (which
                // left keyboard focus on another control) hands egui focus
                // back, so later Enter/Space act on the ring's control
                // instead of the field the learner has tabbed away from.
                if !matches!(self.focused, Some(FocusTarget::FillIn))
                    && ui.memory(|m| m.has_focus(fill_in_id()))
                {
                    ui.memory_mut(|m| m.surrender_focus(fill_in_id()));
                }
            } else if self.drag.is_some() {
                self.update_drag_targets(player);
                if self.drag.is_none() {
                    // The question stopped accepting drops; fall through to keys.
                    self.handle_keys(
                        ui,
                        player,
                        drawer_open,
                        &mut inputs,
                        captions_on,
                        notice_dismissed,
                    );
                } else {
                    self.handle_drag_keys(ui, player, &mut inputs);
                }
            } else {
                self.handle_keys(
                    ui,
                    player,
                    drawer_open,
                    &mut inputs,
                    captions_on,
                    notice_dismissed,
                );
            }
            // Slide key triggers sit behind the modal drawer, so they hear nothing.
            if self.drag.is_none() && !*drawer_open {
                self.forward_unconsumed_key_pressed(ui, player, &mut inputs);
            }
        }

        // A pointer press ends keyboard mode without moving focus, and that must
        // still release the hover the keyboard was holding.
        if before_focus != self.focused || before_mode != self.keyboard_mode {
            let emit_start = self.keyboard_mode;
            self.emit_hover(
                player,
                pointer_hovered,
                !slide_changed,
                emit_start,
                &mut inputs,
            );
        }
        if focus_key && !popup_open {
            // Consume egui's own Tab/arrow focus pass so there is one focus order.
            ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
        }
        self.scroll_focused_into_view(player, &mut inputs);
        self.scroll_link_into_view(ui.ctx(), player, &mut inputs);
        self.sync_drag_over(&mut inputs);
        inputs
    }

    fn sync_drag_over(&mut self, inputs: &mut Vec<Input>) {
        if inputs.iter().any(|input| {
            matches!(
                input,
                Input::DragDropped { .. } | Input::ObjectDropped { .. }
            )
        }) {
            self.last_drag_over = None;
            return;
        }
        let now = self
            .drag
            .as_ref()
            .map(|d| (d.item.clone(), d.current_target().map(str::to_owned)));
        if now != self.last_drag_over {
            if let Some((item, target)) = &now {
                inputs.push(Input::DragOver {
                    item: item.clone(),
                    target: target.clone(),
                });
            } else if let Some((old_item, Some(_))) = &self.last_drag_over {
                inputs.push(Input::DragOver {
                    item: old_item.clone(),
                    target: None,
                });
            }
            self.last_drag_over = now;
        }
    }

    /// If focus lands on a child that is only partly inside its scrolling
    /// panel, scroll the panel just enough to show it.
    fn scroll_focused_into_view(&self, player: &Player<'_>, inputs: &mut Vec<Input>) {
        let Some(FocusTarget::Object(id)) = &self.focused else {
            return;
        };
        let Some(slide) = player.current_slide() else {
            return;
        };
        let (panel_id, target_top, target_bottom) = if let Some((object, _)) = slide.object(id) {
            let Some(panel_id) = object.panel.as_deref() else {
                return;
            };
            let frame = resolved_object_frame(player, object);
            (panel_id, frame.y, frame.y + frame.h)
        } else if slide.interactive_group(id).is_some() {
            let members = slide.group_members(id);
            let Some(panel_id) = members.iter().find_map(|m| m.panel.as_deref()) else {
                return;
            };
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for member in members {
                if member.panel.as_deref() == Some(panel_id) {
                    let frame = resolved_object_frame(player, member);
                    if frame.y.is_finite() && frame.h.is_finite() {
                        min_y = min_y.min(frame.y);
                        max_y = max_y.max(frame.y + frame.h);
                    }
                }
            }
            if !min_y.is_finite() || !max_y.is_finite() {
                return;
            }
            (panel_id, min_y, max_y)
        } else {
            return;
        };
        let Some((panel, _)) = slide.object(panel_id) else {
            return;
        };
        let ObjectKind::ScrollPanel { content_height, .. } = panel.kind else {
            return;
        };
        let panel_frame = resolved_object_frame(player, panel);
        let viewport = panel_frame.h;
        let target_h = target_bottom - target_top;
        if !viewport.is_finite()
            || viewport <= 0.0
            || !target_top.is_finite()
            || !target_bottom.is_finite()
            || target_h >= viewport
        {
            return;
        }
        let current = player.panel_offset(panel_id);
        let top = target_top - current;
        let bottom = target_bottom - current;
        let panel_top = panel_frame.y;
        let panel_bottom = panel_top + viewport;
        let mut offset = current;
        if top < panel_top {
            offset -= panel_top - top;
        } else if bottom > panel_bottom {
            offset += bottom - panel_bottom;
        }
        let offset = coursecraft_course::clamp_panel_offset(content_height, viewport, offset);
        if (offset - current).abs() > 0.01 {
            inputs.push(Input::PanelScrolled {
                object: panel_id.to_owned(),
                offset,
            });
        }
    }

    /// If focus lands on a link of a scrolling text that is not in sight, scroll to it.
    fn scroll_link_into_view(
        &mut self,
        ctx: &egui::Context,
        player: &Player<'_>,
        inputs: &mut Vec<Input>,
    ) {
        let link = match &self.focused {
            Some(FocusTarget::Link { object, index, .. }) => Some((object.clone(), *index)),
            _ => None,
        };
        if self.last_link == link {
            return;
        }
        self.last_link.clone_from(&link);
        let Some((object, index)) = link else {
            return;
        };
        let scrolls = player
            .current_slide()
            .and_then(|slide| slide.object(&object))
            .is_some_and(|(object, _)| object.scrolls_text());
        if scrolls
            && let Some(offset) = crate::text_scroll::offset_for_link(ctx, player, &object, index)
        {
            inputs.push(Input::PanelScrolled { object, offset });
        }
    }

    /// Move the focus to the question about a restart when it opens, and back when it closes.
    /// Whether the question decides the focus on this rebuild.
    fn follow_restart_question(
        &mut self,
        player: &Player<'_>,
        list: &[FocusTarget],
        slide_changed: bool,
    ) -> bool {
        let asked = player.restart_asked();
        let was_asked = std::mem::replace(&mut self.restart_asked, asked);
        if asked {
            if !was_asked {
                self.restart_return = self.focused.clone();
                self.restart_entry = player.state().epoch;
                self.focused = list.first().cloned();
            }
            return true;
        }
        let back = self.restart_return.take();
        if was_asked && self.restart_entry != player.state().epoch {
            // The course started again: what was typed belongs to the run before.
            self.text_buffers.clear();
        }
        if !was_asked || slide_changed {
            return false;
        }
        self.focused = back.filter(|target| list.contains(target));
        true
    }

    /// What can have the focus now, in the order of the slide or of its column.
    fn current_list(
        &mut self,
        player: &Player<'_>,
        show_nav: bool,
        show_menu: bool,
        drawer_open: bool,
    ) -> Vec<FocusTarget> {
        let mut list = build_list_with_notice(
            player,
            show_nav,
            show_menu,
            drawer_open,
            self.notice_visible,
            player.is_reviewing(),
            self.chrome,
            &self.drawer,
        );
        if self.in_column
            && let Some(planned) = self.plans.get(player)
        {
            planned.order.arrange_targets(player, &mut list);
        }
        list
    }

    /// What gets the focus when `layer` opens.
    fn first_on(
        &self,
        player: &Player<'_>,
        layer: &str,
        list: &[FocusTarget],
    ) -> Option<FocusTarget> {
        if self.in_column {
            first_of_layer(player, layer, list)
        } else {
            first_target_on_layer(player, layer)
        }
    }

    /// Focus the first item of the layer that opened with nothing to focus, once it is there.
    fn focus_awaited_layer(
        &mut self,
        player: &Player<'_>,
        layers: &[String],
        list: &[FocusTarget],
    ) {
        if let Some(layer) = self.awaiting_layer.take()
            && layers.contains(&layer)
        {
            match self.first_on(player, &layer, list) {
                Some(target) if list.contains(&target) => self.focused = Some(target),
                _ => self.awaiting_layer = Some(layer),
            }
        }
    }

    /// Rebuild the list and move focus after a slide, layer or drawer change.
    ///
    /// Returns whether the slide changed this frame.
    pub(crate) fn rebuild(
        &mut self,
        player: &Player<'_>,
        show_nav: bool,
        show_menu: bool,
        drawer_open: bool,
    ) -> bool {
        self.opened_dialog_this_frame = None;
        let slide_id = player.current_slide().map(|s| s.id.clone());
        let layers = player.state().visible_layers.clone();
        let lightbox = player.lightbox_open();
        let lightbox_opened = lightbox && !self.lightbox_open;
        let lightbox_closed = !lightbox && self.lightbox_open;
        let zoomed = player.zoomed_object().map(str::to_owned);
        let zoom_opened = zoomed.is_some() && !self.zoom_open;
        let zoom_closed = zoomed.is_none() && self.zoom_open;
        let video_window = player.video_window_object().map(str::to_owned);
        let video_window_opened = video_window.is_some() && !self.video_window_open;
        let video_window_closed = video_window.is_none() && self.video_window_open;
        let active_dialog = player.active_dialog_layer_id().map(str::to_owned);
        let new_list = self.current_list(player, show_nav, show_menu, drawer_open);
        let slide_changed = slide_id != self.prev_slide;
        let drawer_changed = drawer_open != self.prev_drawer;
        let new_layers: Vec<String> = layers
            .iter()
            .filter(|layer| !self.prev_layers.contains(layer))
            .cloned()
            .collect();
        let hidden_layers: Vec<String> = self
            .prev_layers
            .iter()
            .filter(|layer| !layers.contains(layer))
            .cloned()
            .collect();

        if self.follow_restart_question(player, &new_list, slide_changed) {
            self.auto_first = false;
            self.drag = None;
            self.hotspot_cursor = None;
        } else if zoom_opened {
            self.zoom_return = zoomed.clone().map(FocusTarget::Object);
            self.focused = new_list.first().cloned();
            self.auto_first = false;
            self.drag = None;
            self.hotspot_cursor = None;
        } else if zoom_closed {
            let restored = self
                .zoom_return
                .take()
                .filter(|target| new_list.contains(target))
                .or_else(|| new_list.first().cloned());
            self.focused = restored;
            self.auto_first = false;
            self.drag = None;
            self.hotspot_cursor = None;
            self.hovered = None;
        } else if video_window_opened {
            self.video_window_return = video_window.clone().map(FocusTarget::Object);
            self.focused = new_list.first().cloned();
            self.auto_first = false;
            self.drag = None;
            self.hotspot_cursor = None;
        } else if video_window_closed {
            let restored = self
                .video_window_return
                .take()
                .filter(|target| new_list.contains(target))
                .or_else(|| new_list.first().cloned());
            self.focused = restored;
            self.auto_first = false;
            self.drag = None;
            self.hotspot_cursor = None;
            self.hovered = None;
        } else if lightbox_opened {
            self.lightbox_base_slide = self.prev_slide.clone();
            self.lightbox_base_entry_seq = Some(self.prev_slide_entry_seq);
            self.lightbox_dialog_returns = std::mem::take(&mut self.dialog_returns);
            self.pending_dialog_opener = None;
            self.lightbox_return = self.lightbox_return.take().or_else(|| self.focused.clone());
            self.focused = new_list.first().cloned();
            self.auto_first = false;
            self.drag = None;
            self.word_bank_pick = None;
            self.word_bank_blank = None;
            self.hotspot_cursor = None;
            self.hovered = None;
        } else if lightbox_closed {
            let same_base = self.lightbox_base_slide.take() == slide_id
                && self.lightbox_base_entry_seq.take() == Some(player.slide_entry_seq());
            self.pending_dialog_opener = None;
            if same_base {
                self.dialog_returns = std::mem::take(&mut self.lightbox_dialog_returns);
                self.dialog_returns.retain(|(id, _)| layers.contains(id));
                let restored = self
                    .lightbox_return
                    .take()
                    .filter(|target| new_list.contains(target))
                    .or_else(|| new_list.first().cloned());
                self.focused = restored;
                self.auto_first = false;
            } else {
                self.lightbox_dialog_returns.clear();
                self.dialog_returns.clear();
                self.lightbox_return = None;
                self.focused = new_list.first().cloned();
                self.auto_first = true;
            }
            self.drag = None;
            self.word_bank_pick = None;
            self.word_bank_blank = None;
            self.hotspot_cursor = None;
            self.hovered = None;
        } else if slide_changed {
            self.dialog_returns.clear();
            if !lightbox {
                self.lightbox_dialog_returns.clear();
                self.lightbox_base_slide = None;
                self.lightbox_base_entry_seq = None;
            }
            self.pending_dialog_opener = None;
            self.focused = new_list.first().cloned();
            self.auto_first = true;
            self.word_bank_pick = None;
            self.word_bank_blank = None;
            self.drag = None;
            self.hotspot_cursor = None;
            self.hovered = None;
        } else if active_dialog != self.active_dialog {
            let closed_return = self
                .active_dialog
                .clone()
                .filter(|id| !layers.contains(id))
                .and_then(|closed_id| {
                    self.dialog_returns
                        .iter()
                        .find(|(id, _)| *id == closed_id)
                        .and_then(|(_, target)| target.clone())
                });
            self.dialog_returns.retain(|(id, _)| layers.contains(id));
            let pending = self.pending_dialog_opener.take();
            if let Some(ref new_id) = active_dialog {
                if !self.dialog_returns.iter().any(|(id, _)| id == new_id) {
                    let opener = pending
                        .filter(|(id, _)| id == new_id)
                        .map(|(_, target)| target)
                        .or_else(|| self.focused.clone());
                    self.dialog_returns.push((new_id.clone(), opener));
                    self.opened_dialog_this_frame = Some(new_id.clone());
                    if matches!(new_list.first(), None | Some(FocusTarget::DialogLayer(_))) {
                        self.awaiting_layer = Some(new_id.clone());
                    }
                    self.focused = new_list.first().cloned();
                } else {
                    self.focused = closed_return
                        .filter(|target| new_list.contains(target))
                        .or_else(|| new_list.first().cloned());
                }
            } else {
                self.focused = closed_return
                    .filter(|target| new_list.contains(target))
                    .or_else(|| new_list.first().cloned());
            }
            self.auto_first = false;
            self.drag = None;
            self.word_bank_pick = None;
            self.word_bank_blank = None;
            self.hotspot_cursor = None;
        } else if drawer_changed {
            self.auto_first = false;
            if drawer_open {
                self.focused = new_list.first().cloned();
            } else {
                let tab = self.drawer.effective_tab(player.course());
                self.focused = [ChromeButton::Outline, ChromeButton::BarTab(tab)]
                    .into_iter()
                    .map(FocusTarget::Chrome)
                    .find(|target| new_list.contains(target))
                    .or_else(|| new_list.first().cloned());
            }
        } else if !new_layers.is_empty() {
            self.auto_first = false;
            // With nothing to focus yet, the layer gets it below, when its first item appears.
            self.awaiting_layer = new_layers.last().cloned();
        } else if !hidden_layers.is_empty() {
            self.auto_first = false;
            self.focused = new_list.first().cloned();
        } else if let Some(focused) = self.focused.clone()
            && !new_list.contains(&focused)
        {
            self.focused = self.fallback_target(&focused, &new_list);
        }
        if slide_changed || drawer_changed {
            self.awaiting_layer = None;
        }
        self.focus_awaited_layer(player, &layers, &new_list);
        if self.focused.is_none() && !new_list.is_empty() {
            self.focused = new_list.first().cloned();
        }
        if self.auto_first {
            self.focused = new_list.first().cloned();
        }

        self.note_arrow_owners(player, &new_list);
        self.list = new_list;
        self.prev_slide = slide_id;
        self.prev_slide_entry_seq = player.slide_entry_seq();
        self.prev_layers = layers;
        self.prev_drawer = drawer_open;
        self.lightbox_open = lightbox;
        self.zoom_open = zoomed.is_some();
        self.video_window_open = video_window.is_some();
        self.active_dialog = active_dialog;
        slide_changed
    }

    /// Note which objects of `list` take the arrow keys, and which only Up and Down.
    fn note_arrow_owners(&mut self, player: &Player<'_>, list: &[FocusTarget]) {
        self.input_arrows.clear();
        self.text_arrows.clear();
        let Some(slide) = player.current_slide() else {
            return;
        };
        for target in list {
            let FocusTarget::Object(id) = target else {
                continue;
            };
            let Some((obj, _)) = slide.object(id) else {
                continue;
            };
            if obj.scrolls_text() {
                self.text_arrows.insert(id.clone());
            } else if matches!(
                obj.kind,
                ObjectKind::TextEntry { .. }
                    | ObjectKind::Slider { .. }
                    | ObjectKind::Dial { .. }
                    | ObjectKind::RadioGroup { .. }
                    | ObjectKind::ScrollPanel { .. }
            ) {
                self.input_arrows.insert(id.clone());
            }
        }
    }

    fn fallback_target(
        &self,
        focused: &FocusTarget,
        new_list: &[FocusTarget],
    ) -> Option<FocusTarget> {
        // The learner's settings closed under one of their rows.
        let settings = FocusTarget::Chrome(ChromeButton::Settings);
        if matches!(focused, FocusTarget::Chrome(ChromeButton::Setting(_)))
            && new_list.contains(&settings)
        {
            return Some(settings);
        }
        // The caption menu closed under one of its rows.
        let captions = FocusTarget::Chrome(ChromeButton::CaptionStyle);
        if matches!(focused, FocusTarget::Chrome(ChromeButton::CaptionRow(_)))
            && new_list.contains(&captions)
        {
            return Some(captions);
        }
        // The languages closed under one of their rows.
        let language = FocusTarget::Chrome(ChromeButton::Language);
        if matches!(focused, FocusTarget::Chrome(ChromeButton::LanguageRow(_)))
            && new_list.contains(&language)
        {
            return Some(language);
        }
        // The list of the More button closed under one of its rows.
        let more = FocusTarget::Chrome(ChromeButton::MoreButtons);
        if matches!(focused, FocusTarget::Chrome(ChromeButton::Custom(_)))
            && new_list.contains(&more)
        {
            return Some(more);
        }
        if let FocusTarget::SequenceMove { choice, up } = focused {
            let other = FocusTarget::SequenceMove {
                choice: choice.clone(),
                up: !up,
            };
            if new_list.contains(&other) {
                return Some(other);
            }
        }
        if new_list.is_empty() {
            return None;
        }
        match self.list.iter().position(|t| t == focused) {
            Some(index) => new_list.get(index).or_else(|| new_list.last()).cloned(),
            None => new_list.last().cloned(),
        }
    }

    fn emit_hover(
        &mut self,
        player: &Player<'_>,
        pointer_hovered: Option<&str>,
        allow_end: bool,
        emit_start: bool,
        inputs: &mut Vec<Input>,
    ) {
        let desired = if emit_start {
            match &self.focused {
                Some(FocusTarget::Object(id)) => Some(id.clone()),
                _ => None,
            }
        } else {
            None
        };
        if desired == self.hovered {
            return;
        }
        if let Some(old) = self.hovered.take() {
            let still_reachable = player.keyboard_objects().iter().any(|id| id == &old);
            if allow_end
                && (still_reachable || player.has_pending_hover_restore(&old))
                && pointer_hovered != Some(old.as_str())
            {
                inputs.push(Input::HoverEnd { object: old });
            }
        }
        if let Some(new) = desired {
            if pointer_hovered != Some(new.as_str()) {
                inputs.push(Input::HoverStart {
                    object: new.clone(),
                });
            }
            self.hovered = Some(new);
        }
    }

    fn move_focus(&mut self, backwards: bool, player: &Player<'_>) {
        self.auto_first = false;
        self.awaiting_layer = None;
        if self.list.is_empty() {
            self.focused = None;
            return;
        }
        let next = match self
            .focused
            .as_ref()
            .and_then(|f| self.list.iter().position(|t| t == f))
        {
            Some(index) if backwards => (index + self.list.len() - 1) % self.list.len(),
            Some(index) => (index + 1) % self.list.len(),
            None if backwards => self.list.len() - 1,
            None => 0,
        };
        self.focused = self.list.get(next).cloned();
        if matches!(self.focused, Some(FocusTarget::Hotspot)) {
            self.reset_hotspot(player);
        }
        if !matches!(self.focused, Some(FocusTarget::Hotspot)) {
            self.hotspot_cursor = None;
        }
    }

    #[allow(clippy::cognitive_complexity)]
    fn handle_keys(
        &mut self,
        ui: &Ui,
        player: &Player<'_>,
        drawer_open: &mut bool,
        inputs: &mut Vec<Input>,
        captions_on: &mut bool,
        notice_dismissed: &mut bool,
    ) {
        if player.marker_open().is_some() && consume(ui, Key::Escape) {
            inputs.push(Input::MarkersClosed);
            return;
        }
        // Count presses: on a slow frame several can arrive at once.
        let (forwards, backwards) = ui.input_mut(|i| {
            (
                i.count_and_consume_key(Modifiers::NONE, Key::Tab),
                i.count_and_consume_key(Modifiers::SHIFT, Key::Tab),
            )
        });
        if forwards + backwards > 0 {
            // Surrender the field whenever it holds egui focus, not only
            // when keyboard focus sits on it: a pointer click into the
            // field leaves keyboard focus on another control, and Tab must
            // still hand the field's focus back as focus moves away.
            if matches!(self.focused, Some(FocusTarget::FillIn))
                || ui.memory(|m| m.has_focus(fill_in_id()))
            {
                ui.memory_mut(|m| m.surrender_focus(fill_in_id()));
            }
            if let Some(FocusTarget::Object(id)) = self.focused.clone()
                && matches!(
                    player
                        .current_slide()
                        .and_then(|s| s.object(&id))
                        .map(|(obj, _)| &obj.kind),
                    Some(ObjectKind::TextEntry { .. })
                )
            {
                ui.memory_mut(|m| m.surrender_focus(input_text_id(&id)));
            }
            // Leaving a text entry keeps what the learner typed in the screen-reader field.
            self.commit_text_buffer(inputs);
            for _ in 0..forwards {
                self.move_focus(false, player);
            }
            for _ in 0..backwards {
                self.move_focus(true, player);
            }
            return;
        }

        // Shift+F10 is the keyboard's right click.
        if self.keyboard_mode
            && let Some(FocusTarget::Object(id) | FocusTarget::DragItem(id)) = self.focused.clone()
            && player.listens_for_right_click(&id)
            && ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F10))
        {
            inputs.push(Input::RightClick { object: id });
            return;
        }

        // The fill-in field (fill-in, numeric and short answer; an essay is
        // a text area) owns Enter while it holds egui focus — including a
        // pointer click into it, which leaves keyboard focus on whatever
        // control had it before. In a numeric field Enter then submits the
        // question instead of activating that other control. The list
        // check keeps the guards that remove the field from the list (a
        // modal layer over the base slide, hidden base objects, a locked
        // question).
        // The keyboard-focus arm needs keyboard mode: after a pointer click
        // into a separate text entry, keyboard focus may still sit on
        // FillIn while the learner is typing elsewhere, and Enter there
        // belongs to that entry, not to the question. The egui-focus arm
        // covers a pointer click into the field itself.
        let fill_in_focused = ((self.keyboard_mode
            && matches!(self.focused, Some(FocusTarget::FillIn)))
            || ui.memory(|m| m.has_focus(fill_in_id())))
            && self.list.contains(&FocusTarget::FillIn);
        if fill_in_focused {
            crate::count_field::keys(ui, player, inputs);
            // Enter does nothing in the fill-in field; Space is typing, so leave it.
            // In an essay, Enter adds a new line: leave it for the text box.
            // In a numeric field, Enter submits the question.
            let (essay, numeric) = player
                .current_slide()
                .and_then(|slide| {
                    slide.question.as_ref().map(|question| {
                        (
                            question.kind == QuestionKind::Essay,
                            question.kind == QuestionKind::Numeric,
                        )
                    })
                })
                .unwrap_or_default();
            if numeric {
                if consume(ui, Key::Enter)
                    && !player.question_locked()
                    && !player.is_reviewing()
                    && let Some(slide) = player.current_slide()
                {
                    // Only a submit control on the base slide or a visible
                    // layer can be pressed; a hidden layer's trigger would
                    // click an object the runtime cannot reach.
                    let submit_object = slide
                        .triggers
                        .iter()
                        .chain(
                            slide
                                .layers
                                .iter()
                                .filter(|layer| player.state().visible_layers.contains(&layer.id))
                                .flat_map(|layer| layer.triggers.iter()),
                        )
                        .find_map(|trigger| {
                            if trigger.disabled
                                || trigger.action != coursecraft_course::Action::SubmitQuestion
                            {
                                return None;
                            }
                            match &trigger.when {
                                coursecraft_course::Event::Click { object } => Some(object.clone()),
                                _ => None,
                            }
                        });
                    match submit_object {
                        Some(object) => inputs.push(Input::Click { object }),
                        None => inputs.push(Input::Submit),
                    }
                }
            } else if !essay {
                let _ = consume(ui, Key::Enter);
            }
            if self.keyboard_mode && !self.dom_focus_owner && !ui.ctx().text_edit_focused() {
                ui.memory_mut(|m| m.request_focus(fill_in_id()));
            }
            return;
        }

        if let Some(FocusTarget::VideoControl {
            object,
            control: VideoControlKind::Seek,
        }) = self.focused.clone()
        {
            self.handle_video_seek_keys(ui, player, &object, inputs);
            return;
        }

        if let Some(FocusTarget::Object(id)) = self.focused.clone()
            && let Some((obj, _)) = player.current_slide().and_then(|s| s.object(&id))
        {
            match &obj.kind {
                ObjectKind::Marker { .. } => {
                    if consume(ui, Key::Space) || consume(ui, Key::Enter) {
                        inputs.push(Input::MarkerToggled { object: id });
                    }
                    return;
                }
                ObjectKind::Text { .. } if obj.scrolls_text() => {
                    if ui.input(|i| SCROLL_KEYS.iter().any(|key| i.key_pressed(*key))) {
                        // A box whose text fits takes the keys and stays where it is.
                        let (content, viewport) =
                            crate::text_scroll::extent(ui.ctx(), player, obj).unwrap_or_default();
                        self.handle_scroll_panel_keys(ui, player, &id, viewport, content, inputs);
                        return;
                    }
                    if !player.listens_for_pointer(&id) {
                        return;
                    }
                }
                ObjectKind::ScrollPanel { content_height, .. } => {
                    self.handle_scroll_panel_keys(
                        ui,
                        player,
                        &id,
                        resolved_object_frame(player, obj).h,
                        *content_height,
                        inputs,
                    );
                    return;
                }
                ObjectKind::TextEntry { multiline, .. } => {
                    // Only the screen-reader field fills this buffer. Otherwise the
                    // live text box owns the text and must see Enter itself.
                    let enter = !*multiline
                        && self.text_buffers.contains_key(&id)
                        && consume(ui, Key::Enter);
                    if enter && let Some(text) = self.text_buffers.remove(&id) {
                        inputs.push(Input::SetInputValue {
                            object: id.clone(),
                            value: Value::Text(text),
                        });
                    }
                    if self.keyboard_mode && !self.dom_focus_owner {
                        ui.memory_mut(|m| m.request_focus(input_text_id(&id)));
                    }
                    return;
                }
                ObjectKind::Slider { .. } | ObjectKind::Dial { .. } => {
                    self.handle_number_input(ui, player, &id, &obj.kind, inputs);
                    return;
                }
                ObjectKind::Checkbox { variable, .. } => {
                    if consume(ui, Key::Space) || consume(ui, Key::Enter) {
                        let checked = matches!(player.variable(variable), Some(Value::Bool(true)));
                        inputs.push(Input::SetInputValue {
                            object: id,
                            value: Value::Bool(!checked),
                        });
                    }
                    return;
                }
                ObjectKind::RadioGroup { options, variable } => {
                    self.handle_radio_keys(ui, player, &id, variable, options, inputs);
                    // Space selects the next option (spec: radio group keys).
                    if consume(ui, Key::Space) {
                        self.activate(player, drawer_open, inputs, captions_on, notice_dismissed);
                    }
                    return;
                }
                _ => {}
            }
        }

        if let Some(FocusTarget::MatchRow(left)) = self.focused.clone() {
            let up = consume(ui, Key::ArrowUp);
            let down = consume(ui, Key::ArrowDown);
            // A reviewed answer is read-only.
            if (up || down) && !player.is_reviewing() {
                self.cycle_match(player, &left, down, inputs);
            }
            return;
        }

        if let Some(FocusTarget::WordBankBlank(blank)) = self.focused.clone() {
            if (consume(ui, Key::Enter) || consume(ui, Key::Space)) && !player.is_reviewing() {
                self.activate_word_bank_blank(player, blank, inputs);
            }
            return;
        }

        if let Some(FocusTarget::WordBankWord(bank)) = self.focused.clone() {
            let forwards = consume(ui, Key::ArrowDown) || consume(ui, Key::ArrowRight);
            let backwards = consume(ui, Key::ArrowUp) || consume(ui, Key::ArrowLeft);
            if forwards || backwards {
                self.move_among_word_bank_words(forwards);
            } else if (consume(ui, Key::Enter) || consume(ui, Key::Space)) && !player.is_reviewing()
            {
                self.activate_word_bank_word(player, bank, inputs);
            }
            return;
        }

        if matches!(self.focused, Some(FocusTarget::Hotspot)) {
            let fine = ui.input(|i| i.modifiers.shift);
            let step = if fine {
                HOTSPOT_STEP_FINE
            } else {
                HOTSPOT_STEP
            };
            let mut moved = false;
            if let Some(cursor) = self.hotspot_cursor.as_mut() {
                let (left, right, up, down) = ui.input_mut(|i| {
                    let modifiers = i.modifiers;
                    (
                        i.count_and_consume_key(modifiers, Key::ArrowLeft),
                        i.count_and_consume_key(modifiers, Key::ArrowRight),
                        i.count_and_consume_key(modifiers, Key::ArrowUp),
                        i.count_and_consume_key(modifiers, Key::ArrowDown),
                    )
                });
                // Counts stay small: they are key presses within one frame.
                let steps = |back: usize, forward: usize| (forward as f32 - back as f32) * step;
                cursor.0 += steps(left, right);
                cursor.1 += steps(up, down);
                moved = left + right + up + down > 0;
            }
            if moved {
                self.clamp_hotspot(player);
            }
            if (consume(ui, Key::Enter) || consume(ui, Key::Space))
                && !player.is_reviewing()
                && let Some((x, y)) = self.hotspot_cursor
            {
                inputs.push(Input::HotspotClicked { x, y });
            }
            return;
        }

        if let Some(FocusTarget::DragItem(id)) = self.focused.clone() {
            if (consume(ui, Key::Enter) || consume(ui, Key::Space)) && !player.is_reviewing() {
                let targets = open_targets(player);
                self.drag = Some(KeyboardDrag {
                    item: id,
                    index: 0,
                    targets,
                    is_draggable_object: false,
                });
            }
            return;
        }

        if let Some(FocusTarget::Object(id)) = self.focused.clone()
            && let Some((obj, _)) = player.current_slide().and_then(|s| s.object(&id))
            && let Some(drag_spec) = &obj.drag
            && (consume(ui, Key::Enter) || consume(ui, Key::Space))
        {
            let targets = drag_spec
                .targets
                .iter()
                .filter(|target| target.as_str() != id.as_str())
                .cloned()
                .collect();
            self.drag = Some(KeyboardDrag {
                item: id,
                index: 0,
                targets,
                is_draggable_object: true,
            });
            return;
        }

        if matches!(self.focused, Some(FocusTarget::Chrome(ChromeButton::Seek))) {
            self.handle_seek_keys(ui, player, inputs);
            return;
        }

        if matches!(
            self.focused,
            Some(FocusTarget::Chrome(ChromeButton::Volume))
        ) {
            self.handle_volume_keys(ui);
            return;
        }

        // Nothing focused: Enter and Space belong to the slide's key triggers.
        // A pointer click into a text field (keyboard mode off, some other
        // control still holding keyboard focus) leaves Enter/Space with
        // that field instead: activating here would steal the keystroke
        // from the learner's typing.
        // A key held down presses a button of the player once.
        let held = self.focused.as_ref().is_some_and(presses_once)
            && ui.input(|i| !newly_pressed(i, Key::Enter) && !newly_pressed(i, Key::Space));
        if self.focused.is_some()
            && !(!self.keyboard_mode && ui.ctx().text_edit_focused())
            && (consume(ui, Key::Enter) || consume(ui, Key::Space))
            && !held
        {
            self.activate(player, drawer_open, inputs, captions_on, notice_dismissed);
        }
    }

    fn forward_unconsumed_key_pressed(
        &self,
        ui: &Ui,
        player: &Player<'_>,
        inputs: &mut Vec<Input>,
    ) {
        if ui.ctx().text_edit_focused() || matches!(self.focused, Some(FocusTarget::FillIn)) {
            return;
        }
        if !player.state().started {
            return;
        }
        if let Some(FocusTarget::Object(id)) = &self.focused
            && focused_is_text_entry(player, id)
        {
            return;
        }
        const KEYS: [(Key, &str); 42] = [
            (Key::A, "a"),
            (Key::B, "b"),
            (Key::C, "c"),
            (Key::D, "d"),
            (Key::E, "e"),
            (Key::F, "f"),
            (Key::G, "g"),
            (Key::H, "h"),
            (Key::I, "i"),
            (Key::J, "j"),
            (Key::K, "k"),
            (Key::L, "l"),
            (Key::M, "m"),
            (Key::N, "n"),
            (Key::O, "o"),
            (Key::P, "p"),
            (Key::Q, "q"),
            (Key::R, "r"),
            (Key::S, "s"),
            (Key::T, "t"),
            (Key::U, "u"),
            (Key::V, "v"),
            (Key::W, "w"),
            (Key::X, "x"),
            (Key::Y, "y"),
            (Key::Z, "z"),
            (Key::Num0, "0"),
            (Key::Num1, "1"),
            (Key::Num2, "2"),
            (Key::Num3, "3"),
            (Key::Num4, "4"),
            (Key::Num5, "5"),
            (Key::Num6, "6"),
            (Key::Num7, "7"),
            (Key::Num8, "8"),
            (Key::Num9, "9"),
            (Key::ArrowUp, "arrow_up"),
            (Key::ArrowDown, "arrow_down"),
            (Key::ArrowLeft, "arrow_left"),
            (Key::ArrowRight, "arrow_right"),
            (Key::Enter, "enter"),
            (Key::Space, "space"),
        ];

        ui.input_mut(|i| {
            for (key, name) in KEYS {
                // Arrows belong to navigation and to the focused control.
                if matches!(
                    key,
                    Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
                ) {
                    continue;
                }
                let count = i.count_and_consume_key(Modifiers::NONE, key);
                for _ in 0..count {
                    inputs.push(Input::KeyPressed {
                        key: (*name).to_owned(),
                    });
                }
            }
        });
        // Escape is shared with the host (the editor preview closes on it) and
        // with controls (markers, drags). Only claim it when a trigger listens.
        if player.has_key_trigger("escape") {
            let count = ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, Key::Escape));
            for _ in 0..count {
                inputs.push(Input::KeyPressed {
                    key: "escape".to_owned(),
                });
            }
        }
    }

    /// Arrow keys scroll one line, PageUp/PageDown one viewport, and Home/End
    /// the ends of the panel's content.
    fn handle_scroll_panel_keys(
        &mut self,
        ui: &Ui,
        player: &Player<'_>,
        object: &str,
        viewport: f32,
        content_height: f32,
        inputs: &mut Vec<Input>,
    ) {
        let (up, down, page_up, page_down, home, end) = ui.input_mut(|i| {
            let modifiers = i.modifiers;
            (
                i.count_and_consume_key(modifiers, Key::ArrowUp),
                i.count_and_consume_key(modifiers, Key::ArrowDown),
                i.count_and_consume_key(modifiers, Key::PageUp),
                i.count_and_consume_key(modifiers, Key::PageDown),
                i.count_and_consume_key(modifiers, Key::Home),
                i.count_and_consume_key(modifiers, Key::End),
            )
        });
        if up + down + page_up + page_down + home + end == 0 {
            return;
        }
        let current = player.panel_offset(object);
        let line = 40.0f32;
        let page = (viewport.max(0.0) * 0.9).max(line);
        #[allow(clippy::cast_precision_loss)]
        let mut offset = current + down as f32 * line + page_down as f32 * page
            - up as f32 * line
            - page_up as f32 * page;
        if home > 0 {
            offset = 0.0;
        }
        if end > 0 {
            offset = f32::MAX;
        }
        let offset = coursecraft_course::clamp_panel_offset(content_height, viewport, offset);
        if (offset - current).abs() > 0.01 {
            inputs.push(Input::PanelScrolled {
                object: object.to_owned(),
                offset,
            });
        }
    }

    /// Arrow keys step a slider or dial; Shift takes ten steps. Home and End
    /// jump to the range ends.
    fn handle_number_input(
        &mut self,
        ui: &Ui,
        player: &Player<'_>,
        object: &str,
        kind: &ObjectKind,
        inputs: &mut Vec<Input>,
    ) {
        let (variable, min, max, step) = match kind {
            ObjectKind::Slider {
                variable,
                min,
                max,
                step,
                ..
            }
            | ObjectKind::Dial {
                variable,
                min,
                max,
                step,
                ..
            } => (variable, *min, *max, *step),
            _ => return,
        };
        let shift = ui.input(|i| {
            i.modifiers.shift
                || i.events.iter().any(|event| {
                    matches!(
                        event,
                        Event::Key {
                            pressed: true,
                            modifiers,
                            ..
                        } if modifiers.shift
                    )
                })
        });
        let (left, right, down, up, home, end) = ui.input_mut(|i| {
            let modifiers = i.modifiers;
            (
                i.count_and_consume_key(modifiers, Key::ArrowLeft),
                i.count_and_consume_key(modifiers, Key::ArrowRight),
                i.count_and_consume_key(modifiers, Key::ArrowDown),
                i.count_and_consume_key(modifiers, Key::ArrowUp),
                i.count_and_consume_key(modifiers, Key::Home),
                i.count_and_consume_key(modifiers, Key::End),
            )
        });
        if left + right + down + up + home + end == 0 {
            return;
        }
        let current = match player.variable(variable) {
            Some(Value::Number(number)) => *number,
            _ => min,
        };
        let unit = if step > 0.0 {
            step
        } else if max > min {
            (max - min) / 100.0
        } else {
            0.0
        };
        let multiplier = if shift { 10.0 } else { 1.0 };
        #[allow(clippy::cast_precision_loss)]
        let increase = (right as f64 + up as f64) * unit * multiplier;
        #[allow(clippy::cast_precision_loss)]
        let decrease = (left as f64 + down as f64) * unit * multiplier;
        let mut value = current + increase - decrease;
        if home > 0 {
            value = min;
        }
        if end > 0 {
            value = max;
        }
        let value = coursecraft_course::snap_to_step(min, max, step, value);
        if (value - current).abs() > f64::EPSILON {
            inputs.push(Input::SetInputValue {
                object: object.to_owned(),
                value: Value::Number(value),
            });
            if player.listens_for_release(object) {
                inputs.push(Input::InputReleased {
                    object: object.to_owned(),
                });
            }
        }
    }

    /// Arrows move the radio selection within the group.
    fn handle_radio_keys(
        &mut self,
        ui: &Ui,
        player: &Player<'_>,
        object: &str,
        variable: &str,
        options: &[RadioOption],
        inputs: &mut Vec<Input>,
    ) {
        if options.is_empty() {
            return;
        }
        let (left, right, down, up) = ui.input_mut(|i| {
            let modifiers = i.modifiers;
            (
                i.count_and_consume_key(modifiers, Key::ArrowLeft),
                i.count_and_consume_key(modifiers, Key::ArrowRight),
                i.count_and_consume_key(modifiers, Key::ArrowDown),
                i.count_and_consume_key(modifiers, Key::ArrowUp),
            )
        });
        let backwards = left + up;
        let forwards = right + down;
        if backwards + forwards == 0 {
            return;
        }
        let current = match player.variable(variable) {
            Some(Value::Text(text)) => options.iter().position(|option| &option.value == text),
            _ => None,
        };
        let mut index = current.unwrap_or(0);
        let count = options.len();
        for _ in 0..forwards {
            index = (index + 1) % count;
        }
        for _ in 0..backwards {
            index = (index + count - 1) % count;
        }
        if let Some(option) = options.get(index)
            && current != Some(index)
        {
            inputs.push(Input::SetInputValue {
                object: object.to_owned(),
                value: Value::Text(option.value.clone()),
            });
        }
    }

    /// Left/Right step a per-video seek slider (±5 s, or ±1 s with Shift); Home/End jump to clip bounds.
    fn handle_video_seek_keys(
        &mut self,
        ui: &Ui,
        player: &Player<'_>,
        object: &str,
        inputs: &mut Vec<Input>,
    ) {
        let (left, right, fine, home, end) = ui.input_mut(|i| {
            let shift_left = i.consume_key(Modifiers::SHIFT, Key::ArrowLeft);
            let shift_right = i.consume_key(Modifiers::SHIFT, Key::ArrowRight);
            let plain_left = !shift_left && i.consume_key(Modifiers::NONE, Key::ArrowLeft);
            let plain_right = !shift_right && i.consume_key(Modifiers::NONE, Key::ArrowRight);
            let home = i.consume_key(Modifiers::NONE, Key::Home);
            let end = i.consume_key(Modifiers::NONE, Key::End);
            (
                shift_left || plain_left,
                shift_right || plain_right,
                shift_left || shift_right,
                home,
                end,
            )
        });
        if !left && !right && !home && !end {
            return;
        }
        let step: u64 = if fine { 1_000 } else { 5_000 };
        let bar = self.video_bars.iter().find(|b| b.object == object);
        // Steps run in clip time (removed parts take no time); the seek
        // sent to the runtime is file time, converted through the map.
        let map = bar.map_or_else(
            || {
                player
                    .current_slide()
                    .and_then(|s| s.object(object))
                    .and_then(|(obj, _)| obj.clip_map(None))
                    .unwrap_or_else(|| coursecraft_course::ClipMap::new(None, &[], None))
            },
            |b| b.clip_map.clone(),
        );
        let clip_end_ms = bar
            .and_then(|b| b.clip_end_ms)
            .or_else(|| map.effective_end_ms());
        let current_clip_ms = bar.map_or(0, |b| b.elapsed_ms);

        let target_clip_ms = if home {
            0
        } else if end {
            let Some(length) = map.clip_length_ms() else {
                return;
            };
            length
        } else if left {
            current_clip_ms.saturating_sub(step)
        } else {
            let sum = current_clip_ms.saturating_add(step);
            map.clip_length_ms().map_or(sum, |len| sum.min(len))
        };
        let target_ms = map
            .clip_to_file_ms(target_clip_ms)
            .or_else(|| map.effective_end_ms())
            .unwrap_or_else(|| map.effective_start_ms());
        inputs.push(Input::VideoSeek {
            object: object.to_owned(),
            ms: target_ms,
            duration_ms: clip_end_ms,
        });
    }

    /// Left/Right step the seek slider by one second; Home/End jump to an end.
    fn handle_seek_keys(&mut self, ui: &Ui, player: &Player<'_>, inputs: &mut Vec<Input>) {
        let left = consume(ui, Key::ArrowLeft);
        let right = consume(ui, Key::ArrowRight);
        let home = consume(ui, Key::Home);
        let end = consume(ui, Key::End);
        if !left && !right && !home && !end {
            return;
        }
        let info = player.seek_info();
        if !info.seek_allowed || info.duration_ms == 0 {
            return;
        }
        let mut target = info.elapsed_ms;
        if left {
            target = target.saturating_sub(1_000);
        }
        if right {
            target = target.saturating_add(1_000).min(info.duration_ms);
        }
        if home {
            target = 0;
        }
        if end {
            target = info.duration_ms;
        }
        if target != info.elapsed_ms {
            inputs.push(Input::PlayerSeek {
                ms: u64::from(target),
            });
        }
    }

    /// Arrows nudge the volume; Home and End go to silence and full.
    fn handle_volume_keys(&mut self, ui: &Ui) {
        let left = consume(ui, Key::ArrowLeft);
        let down = consume(ui, Key::ArrowDown);
        let right = consume(ui, Key::ArrowRight);
        let up = consume(ui, Key::ArrowUp);
        let home = consume(ui, Key::Home);
        let end = consume(ui, Key::End);
        const STEP: f32 = 0.05;
        let delta = (right as i8 + up as i8 - left as i8 - down as i8) as f32 * STEP;
        if home {
            self.chrome_request = Some(ChromeRequest::SetVolume(0.0));
        } else if end {
            self.chrome_request = Some(ChromeRequest::SetVolume(1.0));
        } else if delta != 0.0 {
            self.chrome_request = Some(ChromeRequest::NudgeVolume(delta));
        }
    }

    fn activate(
        &mut self,
        player: &Player<'_>,
        drawer_open: &mut bool,
        inputs: &mut Vec<Input>,
        captions_on: &mut bool,
        notice_dismissed: &mut bool,
    ) {
        if player.is_reviewing()
            && matches!(
                self.focused.as_ref(),
                Some(
                    FocusTarget::Choice(_)
                        | FocusTarget::SequenceMove { .. }
                        | FocusTarget::FillIn
                        | FocusTarget::CountStep { .. }
                        | FocusTarget::MatchRow(_)
                        | FocusTarget::WordBankBlank(_)
                        | FocusTarget::WordBankWord(_)
                        | FocusTarget::Hotspot
                        | FocusTarget::HotspotChoice(_)
                        | FocusTarget::DragItem(_)
                )
            )
        {
            return;
        }
        match self.focused.clone() {
            Some(FocusTarget::Object(id)) => {
                let kind = player
                    .current_slide()
                    .and_then(|slide| slide.object(&id))
                    .map(|(obj, _)| &obj.kind);
                match kind {
                    Some(ObjectKind::Marker { .. }) => {
                        inputs.push(Input::MarkerToggled { object: id });
                    }
                    Some(ObjectKind::Checkbox { variable, .. }) => {
                        let checked = matches!(player.variable(variable), Some(Value::Bool(true)));
                        inputs.push(Input::SetInputValue {
                            object: id,
                            value: Value::Bool(!checked),
                        });
                    }
                    Some(ObjectKind::RadioGroup { options, variable }) => {
                        let current = match player.variable(variable) {
                            Some(Value::Text(text)) => {
                                options.iter().position(|option| &option.value == text)
                            }
                            _ => None,
                        };
                        let next = current.map_or(0, |index| (index + 1) % options.len().max(1));
                        if let Some(option) = options.get(next) {
                            inputs.push(Input::SetInputValue {
                                object: id,
                                value: Value::Text(option.value.clone()),
                            });
                        }
                    }
                    Some(
                        ObjectKind::TextEntry { .. }
                        | ObjectKind::Slider { .. }
                        | ObjectKind::Dial { .. },
                    ) => {}
                    _ => inputs.push(Input::Click { object: id }),
                }
            }
            Some(FocusTarget::Link { object, link, .. }) => {
                inputs.push(Input::LinkClicked { object, link })
            }
            Some(FocusTarget::Choice(id)) => inputs.push(Input::SelectChoice { choice: id }),
            Some(FocusTarget::HotspotChoice(region_id)) => {
                if let Some(question) = player
                    .current_slide()
                    .and_then(|slide| slide.question.as_ref())
                    .filter(|q| q.kind == QuestionKind::Hotspot)
                    && let Some(region) = question.regions.iter().find(|r| r.id == region_id)
                {
                    let existing = player
                        .state()
                        .hotspot_markers
                        .iter()
                        .position(|(x, y)| region.contains_point(*x, *y));
                    if question.markers <= 1 {
                        if let Some((x, y)) = hotspot_choice_point(player, question, region) {
                            inputs.push(Input::HotspotClicked { x, y });
                        }
                    } else if let Some(index) = existing {
                        inputs.push(Input::HotspotMarkerRemoved { index });
                    } else if player.state().hotspot_markers.len()
                        >= usize::try_from(question.markers).unwrap_or(usize::MAX)
                    {
                        self.pending_announcement = Some(coursecraft_course::fill(
                            player.course().chrome_string("markerLimit"),
                            &[("n", &question.markers.to_string())],
                        ));
                    } else if let Some((x, y)) = hotspot_choice_point(player, question, region) {
                        inputs.push(Input::HotspotClicked { x, y });
                    }
                }
            }
            Some(FocusTarget::SequenceMove { choice, up }) => {
                if let Some(to) = sequence_destination(player, &choice, up) {
                    inputs.push(Input::SequenceMoved { choice, to });
                }
            }
            Some(FocusTarget::CountStep { up }) => {
                if !player.question_locked()
                    && let Some(text) = crate::count_field::step(player.text_entry(), up)
                {
                    inputs.push(Input::TextEntered { text });
                }
            }
            Some(FocusTarget::Chrome(ChromeButton::DismissNotice)) => *notice_dismissed = true,
            Some(FocusTarget::Chrome(ChromeButton::ExitReview)) => {
                inputs.push(Input::ExitReview);
            }
            Some(FocusTarget::Chrome(ChromeButton::PlayPause)) => {
                inputs.extend(play_pause_inputs(player));
            }
            Some(FocusTarget::Chrome(ChromeButton::Replay)) => {
                inputs.extend(replay_inputs(player));
            }
            Some(FocusTarget::Chrome(ChromeButton::Mute)) => {
                self.chrome_request = Some(ChromeRequest::ToggleMute);
            }
            Some(FocusTarget::Chrome(ChromeButton::Seek | ChromeButton::Volume)) => {}
            Some(FocusTarget::Chrome(ChromeButton::Outline)) => {
                *drawer_open = !*drawer_open;
            }
            Some(FocusTarget::Chrome(ChromeButton::BarTab(tab))) => {
                let current = self.drawer.effective_tab(player.course());
                crate::player_frame::press_bar_tab(tab, current, drawer_open, &mut self.drawer);
            }
            Some(FocusTarget::Chrome(ChromeButton::Captions)) => {
                *captions_on = !*captions_on;
            }
            Some(FocusTarget::Chrome(ChromeButton::CaptionStyle)) => {
                self.chrome_request = Some(ChromeRequest::ToggleCaptionMenu);
            }
            Some(FocusTarget::Chrome(ChromeButton::CaptionRow(row))) => {
                self.chrome_request = Some(ChromeRequest::PickCaption(row));
            }
            Some(FocusTarget::Chrome(ChromeButton::Language)) => {
                self.chrome_request = Some(ChromeRequest::ToggleLanguageMenu);
            }
            Some(FocusTarget::Chrome(ChromeButton::LanguageRow(row))) => {
                self.chrome_request = Some(ChromeRequest::PickLanguage(row));
            }
            Some(FocusTarget::Chrome(ChromeButton::Custom(button))) => {
                inputs.push(Input::CustomButton { button });
            }
            Some(FocusTarget::Chrome(ChromeButton::MoreButtons)) => {
                self.chrome_request = Some(ChromeRequest::ToggleMoreButtons);
            }
            Some(FocusTarget::Chrome(ChromeButton::Settings)) => {
                self.chrome_request = Some(ChromeRequest::ToggleSettings);
            }
            Some(FocusTarget::Chrome(ChromeButton::Setting(setting))) => {
                self.chrome_request = Some(ChromeRequest::PressSetting(setting));
            }
            Some(FocusTarget::Chrome(ChromeButton::Speed)) => {
                inputs.push(Input::SetSpeed {
                    rate: next_rate(player.speed()),
                });
            }
            Some(FocusTarget::Chrome(ChromeButton::Fullscreen)) => {
                self.chrome_request = Some(ChromeRequest::ToggleFullscreen);
            }
            Some(FocusTarget::Chrome(ChromeButton::Previous)) => inputs.push(Input::Previous),
            Some(FocusTarget::Chrome(ChromeButton::Next)) => {
                if player.can_next() {
                    inputs.push(Input::Next);
                }
            }
            Some(FocusTarget::Chrome(ChromeButton::Submit)) => {
                if player.can_submit() {
                    inputs.push(Input::Submit);
                }
            }
            Some(FocusTarget::Chrome(ChromeButton::DrawerClose)) => *drawer_open = false,
            Some(FocusTarget::Chrome(ChromeButton::DrawerTab(tab))) => {
                self.drawer.tab = tab;
                self.drawer.selected = None;
            }
            Some(FocusTarget::Chrome(ChromeButton::ResourceRow(resource))) => {
                inputs.push(Input::OpenResource { resource });
            }
            Some(FocusTarget::Chrome(ChromeButton::GlossaryTerm(term))) => {
                self.drawer.selected = Some(term);
            }
            Some(FocusTarget::Chrome(ChromeButton::GlossarySearch | ChromeButton::MenuSearch)) => {
                self.chrome_request = Some(ChromeRequest::FocusGlossarySearch);
            }
            Some(FocusTarget::Chrome(ChromeButton::TranscriptText)) => {}
            Some(FocusTarget::Chrome(ChromeButton::MenuRow(key))) => {
                let rows = player.menu_rows().unwrap_or_default();
                let row = rows.iter().find(|row| row.key == key);
                if let Some(row) = row.filter(|row| row.open && !row.current) {
                    inputs.extend(crate::player_frame::menu_row_input(row));
                }
            }
            Some(FocusTarget::Chrome(ChromeButton::DrawerRow(slide))) => {
                let current = player.current_slide().is_some_and(|s| s.id == slide);
                if !current && player.can_go_to(&slide) {
                    inputs.push(Input::GoTo { slide });
                }
            }
            Some(FocusTarget::Chrome(ChromeButton::StartOver)) => {
                self.chrome_request = Some(ChromeRequest::StartOver);
            }
            Some(FocusTarget::Chrome(ChromeButton::CloseLightbox)) => {
                inputs.push(Input::CloseLightbox);
            }
            Some(FocusTarget::Chrome(ChromeButton::CloseZoom)) => {
                inputs.push(Input::CloseZoom);
            }
            Some(FocusTarget::Chrome(ChromeButton::CloseVideoWindow)) => {
                inputs.push(Input::CloseVideoWindow);
            }
            Some(FocusTarget::Chrome(ChromeButton::KeepGoing)) => {
                inputs.push(Input::AnswerRestart { restart: false });
            }
            Some(FocusTarget::Chrome(ChromeButton::ConfirmRestart)) => {
                inputs.push(Input::AnswerRestart { restart: true });
            }
            Some(FocusTarget::VideoControl { object, control }) => match control {
                VideoControlKind::PlayPause => inputs.push(Input::VideoPlayPause { object }),
                VideoControlKind::Mute => inputs.push(Input::VideoToggleMute { object }),
                VideoControlKind::Seek => {}
            },
            Some(FocusTarget::WordBankBlank(blank)) => {
                self.activate_word_bank_blank(player, blank, inputs);
            }
            Some(FocusTarget::WordBankWord(bank)) => {
                self.activate_word_bank_word(player, bank, inputs);
            }
            Some(FocusTarget::FillIn)
            | Some(FocusTarget::MatchRow(_))
            | Some(FocusTarget::Hotspot)
            | Some(FocusTarget::DragItem(_))
            | Some(FocusTarget::DialogLayer(_))
            | None => {}
        }
    }

    /// Enter/Space on a word bank blank: place the picked-up word when there
    /// is one, clear a filled blank (its word goes back to the bank), or
    /// remember this blank as the target for the next bank word picked.
    fn activate_word_bank_blank(
        &mut self,
        player: &Player<'_>,
        blank: usize,
        inputs: &mut Vec<Input>,
    ) {
        if let Some(word) = self.word_bank_pick.take() {
            self.word_bank_blank = None;
            inputs.push(Input::WordBankPlaced {
                blank,
                word: Some(word),
            });
        } else if player.word_bank_fill(blank).is_some() {
            inputs.push(Input::WordBankPlaced { blank, word: None });
        } else {
            self.word_bank_blank = Some(blank);
        }
    }

    /// Enter/Space on a bank word: place it in the remembered blank when
    /// there is one, put it down again when it is already picked up, or pick
    /// it up for the next blank the learner activates.
    fn activate_word_bank_word(
        &mut self,
        _player: &Player<'_>,
        bank: usize,
        inputs: &mut Vec<Input>,
    ) {
        if let Some(blank) = self.word_bank_blank.take() {
            inputs.push(Input::WordBankPlaced {
                blank,
                word: Some(bank),
            });
        } else if self.word_bank_pick == Some(bank) {
            self.word_bank_pick = None;
        } else {
            self.word_bank_pick = Some(bank);
        }
    }

    fn move_among_word_bank_words(&mut self, forwards: bool) {
        let words: Vec<usize> = self
            .list
            .iter()
            .filter_map(|target| match target {
                FocusTarget::WordBankWord(bank) => Some(*bank),
                _ => None,
            })
            .collect();
        if words.len() < 2 {
            return;
        }
        let Some(FocusTarget::WordBankWord(current)) = self.focused else {
            return;
        };
        let Some(index) = words.iter().position(|bank| *bank == current) else {
            return;
        };
        let next = if forwards {
            (index + 1) % words.len()
        } else {
            (index + words.len() - 1) % words.len()
        };
        if let Some(bank) = words.get(next).copied() {
            self.focused = Some(FocusTarget::WordBankWord(bank));
        }
    }

    fn cycle_match(
        &self,
        player: &Player<'_>,
        left: &str,
        forwards: bool,
        inputs: &mut Vec<Input>,
    ) {
        let options = player.matching_options();
        if options.is_empty() {
            return;
        }
        let current = player.match_for(left);
        let index = match current {
            None => 0,
            Some(right) => options
                .iter()
                .position(|id| id == right)
                .map_or(0, |i| i + 1),
        };
        let count = options.len() + 1;
        let next = if forwards {
            (index + 1) % count
        } else {
            (index + count - 1) % count
        };
        let right = if next == 0 {
            None
        } else {
            options.get(next - 1).cloned()
        };
        inputs.push(Input::MatchSelected {
            left: left.to_owned(),
            right,
        });
    }

    fn reset_hotspot(&mut self, player: &Player<'_>) {
        let Some(rect) = hotspot_rect(player) else {
            self.hotspot_cursor = None;
            return;
        };
        let point = player
            .state()
            .hotspot_markers
            .last()
            .copied()
            .unwrap_or_else(|| (rect.center().x, rect.center().y));
        self.hotspot_cursor = Some(clamp_point(rect, point.0, point.1));
    }

    fn clamp_hotspot(&mut self, player: &Player<'_>) {
        let Some(rect) = hotspot_rect(player) else {
            return;
        };
        if let Some((x, y)) = self.hotspot_cursor {
            self.hotspot_cursor = Some(clamp_point(rect, x, y));
        }
    }

    fn update_drag_targets(&mut self, player: &Player<'_>) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let still_focused = if drag.is_draggable_object {
            matches!(
                &self.focused,
                Some(FocusTarget::Object(id)) if id == &drag.item
            )
        } else {
            matches!(
                &self.focused,
                Some(FocusTarget::DragItem(id)) if id == &drag.item
            )
        };
        if !still_focused {
            self.drag = None;
            return;
        }
        if drag.is_draggable_object {
            let targets: Vec<String> = player
                .current_slide()
                .and_then(|s| s.object(&drag.item))
                .and_then(|(o, _)| o.drag.as_ref())
                .map(|d| {
                    d.targets
                        .iter()
                        .filter(|target| target.as_str() != drag.item.as_str())
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            if targets != drag.targets {
                let old = drag.current_target().map(str::to_owned);
                drag.index = old
                    .and_then(|id| targets.iter().position(|t| *t == id))
                    .unwrap_or_else(|| drag.index.min(targets.len()));
                drag.targets = targets;
            }
            return;
        }
        if player.question_locked() {
            self.drag = None;
            return;
        }
        let targets = open_targets(player);
        if targets.is_empty()
            && player
                .current_slide()
                .and_then(|s| s.question.as_ref())
                .is_none_or(|q| q.kind != QuestionKind::DragDrop)
        {
            self.drag = None;
            return;
        }
        if targets != drag.targets {
            let old = drag.current_target().map(str::to_owned);
            drag.index = old
                .and_then(|id| targets.iter().position(|t| *t == id))
                .unwrap_or_else(|| drag.index.min(targets.len()));
            drag.targets = targets;
        }
    }

    fn handle_drag_keys(&mut self, ui: &Ui, player: &Player<'_>, inputs: &mut Vec<Input>) {
        if consume(ui, Key::Escape) {
            self.drag = None;
            return;
        }
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let tab = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab));
        let shift_tab = !tab && ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab));
        let backwards =
            shift_tab || (!tab && (consume(ui, Key::ArrowUp) || consume(ui, Key::ArrowLeft)));
        let forwards = tab || consume(ui, Key::ArrowDown) || consume(ui, Key::ArrowRight);
        if backwards || forwards {
            let count = drag.targets.len() + 1;
            drag.index = if backwards {
                (drag.index + count - 1) % count
            } else {
                (drag.index + 1) % count
            };
            return;
        }
        if consume(ui, Key::Enter) || consume(ui, Key::Space) {
            let item = drag.item.clone();
            let target = drag.current_target().map(str::to_owned);
            if drag.is_draggable_object {
                if let Some((x, y)) = drop_position(player, &item, target.as_deref()) {
                    inputs.push(Input::ObjectDropped { object: item, x, y });
                }
            } else {
                if let Some((x, y)) = drop_position(player, &item, target.as_deref()) {
                    inputs.push(Input::DragDropped { item, target, x, y });
                }
            }
            self.drag = None;
        }
    }

    /// Paint the focus ring, hotspot cursor or keyboard drag overlay.
    pub fn paint(
        &mut self,
        ui: &Ui,
        player: &Player<'_>,
        items: &[DrawItem],
        transform: Option<&SlideTransform>,
    ) {
        self.last_ring = None;
        self.last_ring_cutouts.clear();
        if !self.keyboard_mode {
            return;
        }
        let Some(transform) = transform else {
            return;
        };
        let accent = crate::player_frame::look::accent_for(player);
        let contrast = ring_contrast(player);
        let slide_rect = transform.slide_rect();
        let painter = ui.painter().with_clip_rect(slide_rect);
        let scale = transform.scale();
        let inner = (2.0 * scale).max(1.0);
        let outer = (1.0 * scale).max(1.0);
        let ring_outside = inner + outer + 1.0;
        let corners_inside = (inner + outer * 2.0) * 0.5 + 1.0;

        if matches!(self.focused, Some(FocusTarget::Hotspot))
            && let Some((x, y)) = self.hotspot_cursor
        {
            let at = pos2(x, y);
            let drawn = self
                .column
                .as_ref()
                .and_then(|column| column.hotspot_rect(player, Rect::from_min_max(at, at)));
            let center = transform.to_screen_pos(drawn.map_or(at, |rect| rect.min));
            let radius = (12.0 * scale).max(6.0);
            painter.circle_stroke(center, radius + 1.0, Stroke::new(1.0, contrast));
            painter.circle_stroke(center, radius, Stroke::new(2.0, accent));
            let ring_rect = Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0));
            self.last_ring = Some(ring_rect);
            let clipped = ring_rect.expand(2.0).intersect(slide_rect);
            if clipped.is_finite() && clipped.is_positive() {
                self.last_ring_cutouts.push(clipped);
            }
            return;
        }

        let Some(target) = self.focused.as_ref() else {
            return;
        };
        if matches!(target, FocusTarget::DialogLayer(_)) {
            if slide_rect.is_finite() && slide_rect.is_positive() {
                let inset = (4.0 * scale).max(2.0);
                let rect = slide_rect.shrink(inset);
                if rect.is_finite() && rect.is_positive() {
                    draw_ring(&painter, rect, accent, contrast, scale);
                    self.last_ring = Some(rect);
                    push_ring_cutout_strips(
                        &mut self.last_ring_cutouts,
                        rect,
                        0.0,
                        ring_outside,
                        slide_rect,
                    );
                }
            }
            return;
        }
        // Objects (including rotated and flipped ones) get a ring on their
        // exact frame. Interactive groups and question chrome keep an
        // axis-aligned rect (union of all primary members for groups).
        let focused_item = match target {
            FocusTarget::Object(id) if player.is_interactive_group(id) => None,
            FocusTarget::Object(id) | FocusTarget::DragItem(id) => {
                items.iter().rev().find(|item| {
                    if item.is_state_extra {
                        return false;
                    }
                    match &item.hit {
                        Hit::Object(hit) | Hit::DragItem(hit) => hit == id,
                        Hit::HotspotImage => {
                            player
                                .current_slide()
                                .and_then(|s| s.question.as_ref())
                                .and_then(|q| q.hotspot_image.as_deref())
                                == Some(id.as_str())
                        }
                        _ => false,
                    }
                })
            }
            _ => None,
        };
        if let Some(item) = focused_item {
            // If the fallback card covers the dot, keep the marker's keyboard focus visible.
            if let Some(card) = item.marker_card_rect()
                && crate::paint::marker_dot_bounds(item)
                    .is_some_and(|dot| card.intersect(dot).is_positive())
            {
                let rect = transform.to_screen_rect(card);
                draw_ring(&painter, rect, accent, contrast, scale);
                self.last_ring = Some(rect);
                push_ring_cutout_strips(
                    &mut self.last_ring_cutouts,
                    rect,
                    0.0,
                    ring_outside,
                    slide_rect,
                );
                return;
            }
            let corners = crate::compose::item_content_corners(item)
                .map(|point| transform.to_screen_pos(point));
            draw_ring_corners(&painter, corners, accent, contrast, scale);
            let bounds = transform.to_screen_rect(crate::compose::item_content_bounds(item));
            self.last_ring = Some(bounds);
            push_ring_cutout_strips(
                &mut self.last_ring_cutouts,
                bounds,
                corners_inside,
                ring_outside,
                slide_rect,
            );
            return;
        }
        if let FocusTarget::VideoControl { object, control } = target
            && let Some(bar) = self.video_bars.iter().find(|b| b.object == *object)
            && let Some(rect) = bar.control_rect(*control)
        {
            draw_ring(&painter, rect, accent, contrast, scale);
            self.last_ring = Some(rect);
            push_ring_cutout_strips(
                &mut self.last_ring_cutouts,
                rect,
                0.0,
                ring_outside,
                slide_rect,
            );
            return;
        }
        if let FocusTarget::Link { object, index, .. } = target
            && let Some(item) = items.iter().rev().find(|item| {
                !item.is_state_extra && matches!(&item.hit, Hit::Object(hit) if hit == object)
            })
            && let Some(corners) = crate::compose::link_group_corners(item, *index)
        {
            let corners = corners.map(|point| transform.to_screen_pos(point));
            draw_ring_corners(&painter, corners, accent, contrast, scale);
            let bounds = crate::compose::link_group_bounds(item, *index)
                .map(|bounds| transform.to_screen_rect(bounds));
            self.last_ring = bounds;
            if let Some(b) = bounds {
                push_ring_cutout_strips(
                    &mut self.last_ring_cutouts,
                    b,
                    corners_inside,
                    ring_outside,
                    slide_rect,
                );
            }
            return;
        }
        let Some(rect) = self.drawn_target(player, target, items) else {
            return;
        };
        let screen = transform.to_screen_rect(rect);
        draw_ring(&painter, screen, accent, contrast, scale);
        self.last_ring = Some(screen);
        push_ring_cutout_strips(
            &mut self.last_ring_cutouts,
            screen,
            0.0,
            ring_outside,
            slide_rect,
        );
        if let FocusTarget::HotspotChoice(region_id) = target
            && let Some(region) = player
                .current_slide()
                .and_then(|slide| slide.question.as_ref())
                .filter(|q| q.kind == QuestionKind::Hotspot)
                .and_then(|q| q.regions.iter().find(|r| r.id == *region_id))
        {
            let label = player.display_text(&region.label);
            if !label.trim().is_empty() {
                let colors = player.course().theme.player_colors();
                let (pill_bg, pill_fg) =
                    match (parse_color(colors.bar), parse_color(colors.bar_text)) {
                        (Some(bg), Some(fg)) if crate::design::contrast_ratio(fg, bg) >= 4.5 => {
                            (bg, fg)
                        }
                        _ => (
                            crate::chrome::DEFAULT_BAR_COLOR,
                            crate::chrome::DEFAULT_BAR_TEXT_COLOR,
                        ),
                    };
                let scale = transform.scale();
                let slide_rect = transform.slide_rect();
                if scale.is_finite() && scale > 0.0 && slide_rect.is_finite() {
                    let font = egui::FontId::proportional((13.0 * scale).clamp(10.0, 18.0));
                    let pad = vec2(8.0 * scale, 4.0 * scale);
                    let max_text_w = (slide_rect.width() - pad.x * 2.0).max(40.0);
                    let galley = crate::text_layout::in_slides_language(
                        painter.ctx(),
                        player.course(),
                        || {
                            crate::text_layout::layout_with_text_language(
                                &painter, label, font, pill_fg, max_text_w,
                            )
                        },
                    );
                    let size = galley.size() + pad * 2.0;
                    let gap = 6.0 * scale;
                    let min_x = (screen.center().x - size.x * 0.5).clamp(
                        slide_rect.min.x,
                        (slide_rect.max.x - size.x).max(slide_rect.min.x),
                    );
                    let min_y = (screen.max.y + gap).clamp(
                        slide_rect.min.y,
                        (slide_rect.max.y - size.y).max(slide_rect.min.y),
                    );
                    let pill_rect = Rect::from_min_size(pos2(min_x, min_y), size);
                    painter.rect_filled(pill_rect, 4.0 * scale, pill_bg);
                    painter.galley(pill_rect.min + pad, galley, pill_fg);
                    let clipped = pill_rect.intersect(slide_rect);
                    if clipped.is_finite() && clipped.is_positive() {
                        self.last_ring_cutouts.push(clipped);
                    }
                }
            }
        }
    }

    /// Screen-space cutout rectangles for the focus ring (4 hollow border strips)
    /// and any hotspot caption pill painted this frame.
    #[must_use]
    pub fn ring_cutout_rects(&self) -> &[Rect] {
        &self.last_ring_cutouts
    }

    /// Paint the ring around one chrome button when it owns focus.
    pub fn paint_chrome(
        &self,
        ui: &Ui,
        rect: Rect,
        button: &ChromeButton,
        accent: Color32,
        background: Color32,
    ) {
        if !self.keyboard_mode
            || self.focused.as_ref() != Some(&FocusTarget::Chrome(button.clone()))
        {
            return;
        }
        let contrast = contrast_for(background);
        draw_ring(ui.painter(), rect.shrink(1.0), accent, contrast, 1.0);
    }

    /// Whether the keyboard focus, kept by the host's own page, is on a field to type in.
    pub(crate) fn host_types(&self, player: &Player<'_>) -> bool {
        self.dom_focus_owner
            && self.keyboard_mode
            && match &self.focused {
                Some(FocusTarget::FillIn) => true,
                Some(FocusTarget::Object(id)) => player
                    .current_slide()
                    .and_then(|slide| slide.object(id))
                    .is_some_and(|(object, _)| matches!(object.kind, ObjectKind::TextEntry { .. })),
                _ => false,
            }
    }

    /// Say how the slide was drawn: as a column, or whole (`None`).
    pub(crate) fn set_column(&mut self, column: Option<Arc<PhoneStage>>) {
        if column.is_none() {
            self.revealed = None;
        }
        self.column = column;
    }

    /// Say before a frame whether the slide shows as a column in it.
    pub(crate) fn set_in_column(&mut self, in_column: bool) {
        self.in_column = in_column;
    }

    /// The column the slide was last drawn as.
    pub(crate) fn column(&self) -> Option<&PhoneStage> {
        self.column.as_deref()
    }

    /// What the column shows now, when the slide is one.
    pub(crate) fn planned(&self, player: &Player<'_>) -> Option<Arc<Planned>> {
        if !self.in_column {
            return None;
        }
        self.plans.clone().get(player)
    }

    /// Where `target` stands in the items as drawn.
    fn drawn_target(
        &self,
        player: &Player<'_>,
        target: &FocusTarget,
        items: &[DrawItem],
    ) -> Option<Rect> {
        let rect = target_rect(player, target, items)?;
        match (target, &self.column) {
            (FocusTarget::Hotspot | FocusTarget::HotspotChoice(_), Some(column)) => {
                column.hotspot_rect(player, rect)
            }
            _ => Some(rect),
        }
    }

    /// The place to bring into view because the keyboard focus moved there, once for each
    /// move, with the object that stands there.
    pub(crate) fn take_reveal(
        &mut self,
        player: &Player<'_>,
        items: &[DrawItem],
    ) -> Option<(Rect, Option<String>)> {
        self.column.as_ref()?;
        // A slide starts at its top until the learner moves the focus.
        if !self.keyboard_mode || self.auto_first {
            self.revealed = None;
            return None;
        }
        let target = self.focused.clone()?;
        if self.revealed.as_ref() == Some(&target) {
            return None;
        }
        let object = match &target {
            // The column knows the members of a group, not the group.
            FocusTarget::Object(id) if player.is_interactive_group(id) => player
                .current_slide()
                .and_then(|slide| {
                    let column = self.column.as_ref()?;
                    crate::phone_order::members(slide, id)
                        .find(|member| column.block_of(&member.id).is_some())
                })
                .map(|member| member.id.clone()),
            FocusTarget::Object(id) | FocusTarget::DragItem(id) => Some(id.clone()),
            FocusTarget::Link { object, .. } | FocusTarget::VideoControl { object, .. } => {
                Some(object.clone())
            }
            _ => None,
        };
        // The controls of a video are drawn over it, not as items of the slide.
        let rect = match (&target, object.as_deref(), &self.column) {
            (FocusTarget::VideoControl { .. }, Some(video), Some(column)) => {
                column.block_of(video)?
            }
            _ => self.drawn_target(player, &target, items)?,
        };
        self.revealed = Some(target);
        Some((rect, object))
    }

    /// The chrome button that currently owns focus.
    #[must_use]
    pub fn chrome_focused(&self) -> Option<&ChromeButton> {
        match self.focused.as_ref() {
            Some(FocusTarget::Chrome(button)) => Some(button),
            _ => None,
        }
    }
}

/// The rate after `current` in the speed list, wrapping to the slowest.
pub(crate) fn next_rate(current: f32) -> f32 {
    let rates = coursecraft_logic::PLAYBACK_RATES;
    rates
        .iter()
        .copied()
        .find(|rate| *rate > current + 1e-3)
        .unwrap_or(rates[0])
}

fn ring_contrast(player: &Player<'_>) -> Color32 {
    let background = player
        .current_slide()
        .map(|s| player.course().slide_background(s))
        .unwrap_or(&player.course().theme.background);
    contrast_for(parse_color(background).unwrap_or(Color32::WHITE))
}

fn contrast_for(background: Color32) -> Color32 {
    if relative_luminance(background) > 0.5 {
        DARK_RING
    } else {
        LIGHT_RING
    }
}

/// Four thin border strips (top, bottom, left, right) around `rect`,
/// spanning from `rect.shrink(inside)` out to `rect.expand(outside)`.
#[must_use]
pub fn ring_border_rects(rect: Rect, inside: f32, outside: f32) -> [Rect; 4] {
    if !rect.is_finite() || !rect.is_positive() {
        return [Rect::NOTHING; 4];
    }
    let inside = if inside.is_finite() {
        inside.max(0.0)
    } else {
        0.0
    };
    let outside = if outside.is_finite() {
        outside.max(0.0)
    } else {
        0.0
    };
    let outer = rect.expand(outside);
    if !outer.is_finite() || !outer.is_positive() {
        return [Rect::NOTHING; 4];
    }
    let inner = rect.shrink(inside);
    let inner_min_y = coursecraft_course::safe_clamp(inner.min.y, outer.min.y, outer.max.y);
    let inner_max_y = coursecraft_course::safe_clamp(inner.max.y, inner_min_y, outer.max.y);
    let inner_min_x = coursecraft_course::safe_clamp(inner.min.x, outer.min.x, outer.max.x);
    let inner_max_x = coursecraft_course::safe_clamp(inner.max.x, inner_min_x, outer.max.x);
    let top = Rect::from_min_max(outer.min, pos2(outer.max.x, inner_min_y));
    let bottom = Rect::from_min_max(pos2(outer.min.x, inner_max_y), outer.max);
    let left = Rect::from_min_max(
        pos2(outer.min.x, inner_min_y),
        pos2(inner_min_x, inner_max_y),
    );
    let right = Rect::from_min_max(
        pos2(inner_max_x, inner_min_y),
        pos2(outer.max.x, inner_max_y),
    );
    [top, bottom, left, right]
}

fn push_ring_cutout_strips(
    out: &mut Vec<Rect>,
    rect: Rect,
    inside: f32,
    outside: f32,
    clip_rect: Rect,
) {
    if !rect.is_finite() || !rect.is_positive() {
        return;
    }
    for strip in ring_border_rects(rect, inside, outside) {
        let clipped = strip.intersect(clip_rect);
        if clipped.is_finite() && clipped.is_positive() {
            out.push(clipped);
        }
    }
}

fn draw_ring(painter: &egui::Painter, rect: Rect, accent: Color32, contrast: Color32, scale: f32) {
    let inner = (2.0 * scale).max(1.0);
    let outer = (1.0 * scale).max(1.0);
    painter.rect_stroke(
        rect.expand(inner),
        egui::CornerRadius::ZERO,
        Stroke::new(outer, contrast),
        StrokeKind::Outside,
    );
    painter.rect_stroke(
        rect,
        egui::CornerRadius::ZERO,
        Stroke::new(inner, accent),
        StrokeKind::Outside,
    );
}

fn draw_ring_corners(
    painter: &egui::Painter,
    corners: [egui::Pos2; 4],
    accent: Color32,
    contrast: Color32,
    scale: f32,
) {
    let inner = (2.0 * scale).max(1.0);
    let outer = (1.0 * scale).max(1.0);
    painter.add(egui::Shape::closed_line(
        corners.to_vec(),
        Stroke::new(inner + outer * 2.0, contrast),
    ));
    painter.add(egui::Shape::closed_line(
        corners.to_vec(),
        Stroke::new(inner, accent),
    ));
}

fn interactive_group_union_rect(items: &[DrawItem], group_id: &str) -> Option<Rect> {
    let mut union: Option<Rect> = None;
    for item in items {
        if item.is_state_extra {
            continue;
        }
        if matches!(&item.hit, Hit::Object(hit) if hit == group_id) {
            let bounds = crate::compose::item_bounds(item);
            if bounds.is_finite() {
                union = Some(match union {
                    Some(acc) => acc.union(bounds),
                    None => bounds,
                });
            }
        }
    }
    union
}

/// The answer field of a typed question.
pub(crate) fn fill_in_rect(items: &[DrawItem]) -> Option<Rect> {
    items.iter().find_map(|item| match &item.hit {
        Hit::QuestionChrome(id) if id == "fill-in" => Some(item.rect),
        _ => None,
    })
}

fn target_rect(player: &Player<'_>, target: &FocusTarget, items: &[DrawItem]) -> Option<Rect> {
    match target {
        FocusTarget::Object(id) if player.is_interactive_group(id) => {
            interactive_group_union_rect(items, id)
        }
        FocusTarget::Object(id) | FocusTarget::DragItem(id) => {
            // The parent's own item, not a small state badge drawn after it.
            items.iter().rev().find_map(|item| match &item.hit {
                _ if item.is_state_extra => None,
                Hit::Object(hit) | Hit::DragItem(hit) if hit == id => {
                    Some(crate::compose::item_content_rect(item))
                }
                Hit::HotspotImage
                    if player
                        .current_slide()
                        .and_then(|s| s.question.as_ref())
                        .and_then(|q| q.hotspot_image.as_deref())
                        == Some(id.as_str()) =>
                {
                    Some(crate::compose::item_content_rect(item))
                }
                _ => None,
            })
        }
        FocusTarget::Link { object, index, .. } => items.iter().rev().find_map(|item| {
            if item.is_state_extra || !matches!(&item.hit, Hit::Object(hit) if hit == object) {
                return None;
            }
            crate::compose::link_group_bounds(item, *index)
        }),
        FocusTarget::Choice(id) => items.iter().rev().find_map(|item| match &item.hit {
            Hit::Choice(hit) if hit == id => Some(item.rect),
            _ => None,
        }),
        FocusTarget::SequenceMove { choice, up } => {
            let to = sequence_destination(player, choice, *up)?;
            items.iter().rev().find_map(|item| match &item.hit {
                Hit::SequenceMove { choice: c, to: t } if c == choice && *t == to => {
                    Some(item.rect)
                }
                _ => None,
            })
        }
        FocusTarget::FillIn => fill_in_rect(items),
        FocusTarget::CountStep { up } => crate::count_field::button_rect(fill_in_rect(items)?, *up),
        FocusTarget::MatchRow(left) => items.iter().find_map(|item| match &item.hit {
            Hit::QuestionChrome(id) if id == left => Some(item.rect),
            _ => None,
        }),
        FocusTarget::WordBankBlank(blank) => items.iter().find_map(|item| match &item.visual {
            Visual::WordBankBlank {
                blank: hit_blank, ..
            } if *hit_blank == *blank => Some(item.rect),
            _ => None,
        }),
        FocusTarget::WordBankWord(bank) => items.iter().find_map(|item| match &item.visual {
            Visual::WordBankWord { bank: hit_bank, .. } if *hit_bank == *bank => Some(item.rect),
            _ => None,
        }),
        FocusTarget::Hotspot | FocusTarget::HotspotChoice(_) => hotspot_rect(player),
        FocusTarget::Chrome(_) | FocusTarget::VideoControl { .. } | FocusTarget::DialogLayer(_) => {
            None
        }
    }
}

fn sequence_destination(player: &Player<'_>, choice: &str, up: bool) -> Option<usize> {
    let order = player.sequence_order();
    let index = order.iter().position(|id| id == choice)?;
    if up {
        index.checked_sub(1)
    } else {
        let next = index.checked_add(1)?;
        (next < order.len()).then_some(next)
    }
}

/// Pick a slide-coordinate point inside `region` that lies on the hotspot image
/// and avoids every other region when an interior non-overlapping point exists.
#[must_use]
pub fn hotspot_choice_point(
    player: &Player<'_>,
    question: &coursecraft_course::Question,
    region: &coursecraft_course::HotspotRegion,
) -> Option<(f32, f32)> {
    let image_rect = hotspot_rect(player)?;
    let mut candidates = Vec::with_capacity(26);
    candidates.push(region.center());
    const STEPS: [f32; 5] = [0.2, 0.35, 0.5, 0.65, 0.8];
    for v in STEPS {
        for u in STEPS {
            candidates.push((region.x + region.w * u, region.y + region.h * v));
        }
    }
    candidates.retain(|&(x, y)| region.contains_point(x, y));
    if let Some(&pt) = candidates.iter().find(|&&(x, y)| {
        image_rect.contains(pos2(x, y))
            && question
                .regions
                .iter()
                .all(|other| other.id == region.id || !other.contains_point(x, y))
    }) {
        return Some(pt);
    }
    if let Some(&pt) = candidates
        .iter()
        .find(|&&(x, y)| image_rect.contains(pos2(x, y)))
    {
        return Some(pt);
    }
    Some(region.center())
}

fn resolved_object_frame(
    player: &Player<'_>,
    object: &coursecraft_course::Object,
) -> coursecraft_course::Rect {
    let state = player
        .object_state(&object.id)
        .unwrap_or_else(|| object.start_state());
    object.resolved_frame(state)
}

fn hotspot_rect(player: &Player<'_>) -> Option<Rect> {
    let slide = player.current_slide()?;
    let question = slide.question.as_ref()?;
    if question.kind != QuestionKind::Hotspot {
        return None;
    }
    let id = question.hotspot_image.as_deref()?;
    let (object, _) = slide.object(id)?;
    let mut rect = validate_frame(&resolved_object_frame(player, object))?;
    if let Some(sample) = player.sample_object(id) {
        if sample.opacity <= 0.0 {
            return None;
        }
        rect = rect.translate(vec2(sample.offset.0, sample.offset.1));
        let center = rect.center();
        let half = rect.size() * 0.5 * vec2(sample.scale.0, sample.scale.1);
        rect = Rect::from_min_max(center - half, center + half);
    }
    Some(rect)
}

fn clamp_point(rect: Rect, x: f32, y: f32) -> (f32, f32) {
    let x = if x.is_finite() {
        coursecraft_course::safe_clamp(x, rect.left(), rect.right())
    } else {
        rect.center().x
    };
    let y = if y.is_finite() {
        coursecraft_course::safe_clamp(y, rect.top(), rect.bottom())
    } else {
        rect.center().y
    };
    (x, y)
}

fn drop_position(player: &Player<'_>, item: &str, target: Option<&str>) -> Option<(f32, f32)> {
    let slide = player.current_slide()?;
    let (object, _) = slide.object(item)?;
    let frame = resolved_object_frame(player, object);
    if !frame.x.is_finite() || !frame.y.is_finite() || !frame.w.is_finite() || !frame.h.is_finite()
    {
        return None;
    }
    match target {
        Some(id) => {
            let bounds = player.object_current_bounds(id)?;
            if !bounds.x.is_finite()
                || !bounds.y.is_finite()
                || !bounds.w.is_finite()
                || !bounds.h.is_finite()
            {
                return None;
            }
            Some((
                bounds.x + bounds.w * 0.5 - frame.w * 0.5,
                bounds.y + bounds.h * 0.5 - frame.h * 0.5,
            ))
        }
        None => Some((frame.x, frame.y)),
    }
}

fn any_focus_key(ui: &Ui) -> bool {
    ui.input(|i| {
        i.events.iter().any(|event| {
            matches!(
                event,
                Event::Key {
                    pressed: true,
                    key: Key::Tab
                        | Key::Enter
                        | Key::Space
                        | Key::ArrowUp
                        | Key::ArrowDown
                        | Key::ArrowLeft
                        | Key::ArrowRight,
                    ..
                }
            )
        })
    })
}

/// Does this frame hold a key that turns on the focus ring?
///
/// Arrows don't count: they already navigate slides with no focus shown. Enter
/// and Space don't count while a text field is taking the learner's typing.
fn reveal_key(ui: &Ui) -> bool {
    let typing = ui.ctx().text_edit_focused();
    ui.input(|i| {
        i.events.iter().any(|event| {
            matches!(event, Event::Key { pressed: true, key, .. }
                if *key == Key::Tab || (!typing && matches!(key, Key::Enter | Key::Space)))
        })
    })
}

fn consume_reveal_keys(ui: &Ui) {
    ui.input_mut(|i| {
        i.consume_key(Modifiers::NONE, Key::Tab);
        i.consume_key(Modifiers::SHIFT, Key::Tab);
        i.consume_key(Modifiers::NONE, Key::Enter);
        i.consume_key(Modifiers::NONE, Key::Space);
    });
}

fn consume(ui: &Ui, key: Key) -> bool {
    ui.input_mut(|i| i.consume_key(Modifiers::NONE, key))
}

/// Whether a key held down on `target` presses it only once: the buttons that leave the
/// slide, answer the question, open a menu, switch a setting or answer whether to restart.
pub(crate) fn presses_once(target: &FocusTarget) -> bool {
    matches!(
        target,
        FocusTarget::Chrome(
            ChromeButton::Previous
                | ChromeButton::Next
                | ChromeButton::Submit
                | ChromeButton::Outline
                | ChromeButton::BarTab(_)
                | ChromeButton::Custom(_)
                | ChromeButton::MoreButtons
                | ChromeButton::CaptionStyle
                | ChromeButton::CaptionRow(_)
                | ChromeButton::Language
                | ChromeButton::LanguageRow(_)
                | ChromeButton::Settings
                | ChromeButton::Setting(_)
                | ChromeButton::KeepGoing
                | ChromeButton::ConfirmRestart
        )
    )
}

/// Whether `key` went down on this frame. A key held down repeats: `key_pressed` is
/// true for the repeats too, this is not.
pub(crate) fn newly_pressed(input: &egui::InputState, key: Key) -> bool {
    input.events.iter().any(|event| {
        matches!(event, Event::Key { key: k, pressed: true, repeat: false, .. } if *k == key)
    })
}

/// The image frame rect helper used by keyboard focus tests.
#[must_use]
pub fn hotspot_frame(player: &Player<'_>) -> Option<Rect> {
    hotspot_rect(player)
}

#[cfg(test)]
mod tests;
