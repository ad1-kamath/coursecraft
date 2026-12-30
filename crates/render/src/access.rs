//! A screen-reader description of the current player frame.
//!
//! egui paints to a canvas, which assistive technology cannot read. This module
//! turns the same composition the canvas draws from into a neutral tree of
//! headings, text, images and controls. It makes no play-time decisions and is
//! pure so the reading order and announcements can be tested without a browser.

mod chart;
mod lang;
mod menu;

use std::collections::{BTreeSet, HashMap};

use coursecraft_course::{
    Course, Group, Layer, Link, Object, ObjectKind, QuestionKind, Slide, Value, fill,
};
use coursecraft_logic::Player;
use egui::{Pos2, Rect, vec2};

use crate::compose::{DrawItem, Hit, ReviewMark, Visual, validate_frame};
use crate::drawer::{DrawerTab, visible_menu_rows};
use crate::focus::{ChromeButton, FocusTarget, LearnerSetting, build_list_with_notice};
use crate::player_frame::{PlayerFrame, review_banner_text};
use crate::video_controls::VideoControlKind;

/// What the live region says when the learner submits an unanswered question.
///
/// `answer_required` is a runtime effect rather than player state, so the web
/// layer announces it directly instead of deriving it from a tree change.
pub const ANSWER_REQUIRED_ANNOUNCEMENT: &str = "Please answer the question";

/// What a screen reader should call a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessRole {
    Heading,
    Text,
    Image,
    Button,
    Radio,
    Checkbox,
    TextBox,
    /// A multiline text-entry field.
    TextArea,
    Select,
    /// A group of radio buttons.
    RadioGroup,
    /// The hotspot question's marker control, announced as a slider.
    Slider,
    /// Text that opens a URL or jumps to another slide.
    Link,
    /// A table container. Rows and cells follow it in reading order.
    Table,
    /// One table row.
    Row,
    /// One table cell.
    Cell,
    /// A table cell in the header row, announced as a column header.
    ColumnHeader,
    /// A table cell that names its row, announced as a row header.
    RowHeader,
    /// The lightbox container, announced as a modal dialog.
    Dialog,
    /// A countdown timer, announced with its current value.
    Timer,
    /// A progress meter, announced as a progress bar with min/max/now.
    ProgressBar,
    /// A tablist container (`role="tablist"`) wrapping drawer tabs.
    TabList,
    /// A tab button in the drawer; `pressed` marks the selected tab.
    Tab,
    /// One row of a list, such as a glossary term.
    ListItem,
    /// A non-interactive group container (`role="group"`).
    Group,
    /// A non-interactive radio group container (`role="radiogroup"`), distinct
    /// from [`AccessRole::RadioGroup`] which is a standalone input widget.
    ChoiceRadioGroup,
}

/// One item in the accessible reading order.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessNode {
    /// Stable across rebuilds, so a DOM layer can reconcile instead of replacing.
    pub key: String,
    pub role: AccessRole,
    pub label: String,
    /// Fill-in text or the selected matching value.
    pub value: Option<String>,
    /// Select options as `(value, label)`; an empty value is "Choose…".
    pub options: Vec<(String, String)>,
    pub checked: Option<bool>,
    /// A held drag item.
    pub pressed: Option<bool>,
    /// `aria-expanded`, for a marker's label.
    pub expanded: Option<bool>,
    /// `aria-description` text.
    pub hint: Option<String>,
    /// Explicit parent node key for DOM nesting.
    pub parent: Option<String>,
    /// HTML `id` referenced by `aria-labelledby`.
    pub labelled_by: Option<String>,
    /// HTML `id` referenced by `aria-describedby`.
    pub described_by: Option<String>,
    /// Shared HTML `name` attribute for `<input type="radio">`.
    pub radio_group: Option<String>,
    /// `aria-disabled="true"` for non-input controls (e.g. locked Next or menu rows)
    /// that stay tabbable.
    pub disabled: bool,
    /// `aria-current="page"` for the current slide's menu row.
    pub current: bool,
    /// The keyboard target, or `None` for non-interactive content.
    pub target: Option<FocusTarget>,
    /// Slide coordinates, or screen coordinates when [`AccessNode::screen`].
    pub rect: Rect,
    pub screen: bool,
    /// The language of the node's words (a BCP 47 tag) when it is not the player's, which is
    /// the page's. A node of the player inside one that has a language names the player's.
    pub lang: Option<String>,
}

/// A part of what the live region says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnouncementPiece {
    pub text: String,
    /// As [`AccessNode::lang`].
    pub lang: Option<String>,
}

impl AnnouncementPiece {
    fn players(text: String) -> Self {
        Self { text, lang: None }
    }
}

/// Summary of the current graded question's latest submission, used by
/// [`announcement`] to detect a new Submit attempt and announce the result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionAnswerSummary {
    pub slide_id: String,
    pub attempts: u32,
    pub correct: bool,
    pub still_open: bool,
}

/// Everything a screen reader needs to describe the current frame.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessTree {
    pub title: String,
    pub nodes: Vec<AccessNode>,
    pub question_answer: Option<QuestionAnswerSummary>,
}

impl AccessNode {
    /// An input control the learner cannot use right now (disabled, behind a
    /// modal layer, scrolled away). It has no keyboard target, so a DOM layer
    /// must draw it disabled instead of as a live, focusable control.
    #[must_use]
    pub fn is_disabled_input(&self) -> bool {
        self.target.is_none()
            && (matches!(
                self.role,
                AccessRole::TextBox
                    | AccessRole::TextArea
                    | AccessRole::Slider
                    | AccessRole::Checkbox
                    | AccessRole::Radio
                    | AccessRole::RadioGroup
                    | AccessRole::Select
            ) || (self.disabled && self.role == AccessRole::Button))
    }

    /// Does this node pick up and carry a draggable item (a drag question item
    /// or a draggable object)?
    #[must_use]
    pub fn is_drag_control(&self) -> bool {
        self.key.starts_with("drag:")
    }
}

/// Is a drag item currently held? Only drag controls count: other nodes use
/// `pressed` for toggles such as captions, mute or a drawer tab.
#[must_use]
pub fn drag_is_held(tree: &AccessTree) -> bool {
    tree.nodes
        .iter()
        .any(|node| node.is_drag_control() && node.pressed == Some(true))
}

/// Stable, valid HTML `id` for nodes referenced by `aria-labelledby`.
#[must_use]
pub fn dom_element_id(key: &str) -> Option<String> {
    let (prefix, rest) = if let Some(rest) = key.strip_prefix("prompt:") {
        ("cc-prompt-", rest)
    } else if let Some(rest) = key.strip_prefix("object:") {
        ("cc-obj-", rest)
    } else if let Some(rest) = key.strip_prefix("text:") {
        ("cc-text-", rest)
    } else {
        ("cc-layer-", key.strip_prefix("layer:")?)
    };
    let sanitized: String = rest
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    Some(format!("{prefix}{sanitized}"))
}

/// Stable, valid, collision-free HTML `id` for a node's hidden
/// `aria-describedby` element.
#[must_use]
pub fn dom_description_id(key: &str) -> String {
    let mut out = String::from("cc-desc-");
    for ch in key.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            out.push(ch);
        } else if ch == '_' {
            out.push_str("__");
        } else if ch == ':' {
            out.push_str("_c");
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "_x{:x}_", ch as u32);
        }
    }
    out
}

/// Whether a slider node should be rendered as a native `<input type="range">`
/// (slide input sliders/dials) rather than a `<button role="slider">` (player
/// chrome Seek and Volume sliders).
#[must_use]
pub fn is_range_slider(node: &AccessNode) -> bool {
    node.role == AccessRole::Slider
        && !node.screen
        && node.options.iter().any(|(name, _)| name == "min")
}

/// Whether `role` is a non-interactive container whose DOM box fills its parent
/// (`left: 0; top: 0; width: 100%; height: 100%`) so child coordinates are not
/// double-offset.
#[must_use]
pub fn is_container_role(role: AccessRole) -> bool {
    matches!(
        role,
        AccessRole::Group | AccessRole::ChoiceRadioGroup | AccessRole::TabList
    )
}

/// Resolve the DOM parent key for `node` inside `tree`: honours `node.parent`
/// first, then falls back to `Table -> Row -> Cell/ColumnHeader/RowHeader` and `Dialog`
/// nesting rules.
#[must_use]
pub fn dom_parent_key<'a>(tree: &'a AccessTree, node: &'a AccessNode) -> Option<&'a str> {
    if let Some(parent) = node.parent.as_deref() {
        return Some(parent);
    }
    let before = tree
        .nodes
        .iter()
        .position(|candidate| candidate.key == node.key)
        .unwrap_or(tree.nodes.len());
    let earlier = tree.nodes.get(..before).unwrap_or(&[]);
    match node.role {
        AccessRole::Dialog => None,
        AccessRole::Row => earlier
            .iter()
            .rev()
            .find(|candidate| candidate.role == AccessRole::Table)
            .map(|candidate| candidate.key.as_str()),
        AccessRole::Cell | AccessRole::ColumnHeader | AccessRole::RowHeader => earlier
            .iter()
            .rev()
            .find(|candidate| candidate.role == AccessRole::Row)
            .map(|candidate| candidate.key.as_str()),
        _ => earlier
            .iter()
            .rev()
            .find(|candidate| candidate.role == AccessRole::Dialog)
            .map(|candidate| candidate.key.as_str()),
    }
}

/// What the DOM layer does with a `keydown` on one of its elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DomKeyAction {
    /// Leave the key to the browser.
    Ignore,
    /// Cancel the browser default and hand the key to the focus manager.
    Forward,
    /// Cancel the browser default and activate the element's target, for
    /// roles with no native activation (a link without `href`, a list item).
    Activate,
    /// Cancel the browser default and do nothing.
    Swallow,
}

/// How the key of a "how many" field starts; Up and Down change its number.
const COUNT_KEY: &str = "count:";

const LETTER_KEYS: [egui::Key; 36] = [
    egui::Key::A,
    egui::Key::B,
    egui::Key::C,
    egui::Key::D,
    egui::Key::E,
    egui::Key::F,
    egui::Key::G,
    egui::Key::H,
    egui::Key::I,
    egui::Key::J,
    egui::Key::K,
    egui::Key::L,
    egui::Key::M,
    egui::Key::N,
    egui::Key::O,
    egui::Key::P,
    egui::Key::Q,
    egui::Key::R,
    egui::Key::S,
    egui::Key::T,
    egui::Key::U,
    egui::Key::V,
    egui::Key::W,
    egui::Key::X,
    egui::Key::Y,
    egui::Key::Z,
    egui::Key::Num0,
    egui::Key::Num1,
    egui::Key::Num2,
    egui::Key::Num3,
    egui::Key::Num4,
    egui::Key::Num5,
    egui::Key::Num6,
    egui::Key::Num7,
    egui::Key::Num8,
    egui::Key::Num9,
];

/// Map a DOM `KeyboardEvent.key` to the egui key the focus manager reads.
#[must_use]
pub fn map_dom_key(key: &str) -> Option<egui::Key> {
    use egui::Key;
    match key {
        "ArrowUp" => return Some(Key::ArrowUp),
        "ArrowDown" => return Some(Key::ArrowDown),
        "ArrowLeft" => return Some(Key::ArrowLeft),
        "ArrowRight" => return Some(Key::ArrowRight),
        "Home" => return Some(Key::Home),
        "End" => return Some(Key::End),
        "PageUp" => return Some(Key::PageUp),
        "PageDown" => return Some(Key::PageDown),
        "Enter" => return Some(Key::Enter),
        " " | "Spacebar" => return Some(Key::Space),
        "Escape" | "Esc" => return Some(Key::Escape),
        "Tab" => return Some(Key::Tab),
        _ => {}
    }
    let mut chars = key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return None;
    };
    let c = c.to_ascii_lowercase();
    let index = match c {
        'a'..='z' => usize::from(u8::try_from(c).ok()? - b'a'),
        '0'..='9' => 26 + usize::from(u8::try_from(c).ok()? - b'0'),
        _ => return None,
    };
    LETTER_KEYS.get(index).copied()
}

/// Decide what a `keydown` does on the element for node `node_key` with
/// `role` and `target`. `drag_held` is [`drag_is_held`]; `command` is true when
/// Ctrl, Alt or Meta is down (browser and assistive shortcuts, never forwarded).
/// A held Enter is swallowed on a player button: the browser would click it again
/// and again.
#[must_use]
pub fn dom_key_action(
    role: AccessRole,
    node_key: &str,
    target: &FocusTarget,
    key: egui::Key,
    drag_held: bool,
    command: bool,
    repeat: bool,
) -> DomKeyAction {
    use egui::Key;
    if command {
        return DomKeyAction::Ignore;
    }
    if repeat && key == Key::Enter && crate::focus::presses_once(target) {
        return DomKeyAction::Swallow;
    }
    let arrow = matches!(
        key,
        Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
    );
    // Roles with no native activation get Enter (and Space for list items).
    match role {
        AccessRole::Link if key == Key::Enter => return DomKeyAction::Activate,
        AccessRole::ListItem if matches!(key, Key::Enter | Key::Space) => {
            return DomKeyAction::Activate;
        }
        _ => {}
    }
    let text_like = matches!(
        role,
        AccessRole::TextBox | AccessRole::TextArea | AccessRole::Select
    );
    let drag_control = node_key.starts_with("drag:")
        || matches!(target, FocusTarget::Hotspot | FocusTarget::DragItem(_));
    let control_key = arrow
        || matches!(key, Key::Enter | Key::Space | Key::Escape)
        || (key == Key::Tab && drag_held);
    let match_key = (matches!(target, FocusTarget::MatchRow(_))
        && matches!(key, Key::ArrowUp | Key::ArrowDown))
        || (matches!(target, FocusTarget::WordBankWord(_)) && arrow);
    let scroll_key = node_key.starts_with("scroll:")
        && matches!(
            key,
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown | Key::Home | Key::End
        );
    // Arrows, Home, End and Escape on a control that is not a text field are
    // slide navigation, sliders and drawers. Letters and digits reach the
    // slide's key triggers, which the canvas would otherwise never hear.
    // Radio buttons keep Left/Right arrows for native radio group selection.
    let slide_arrow = role != AccessRole::Radio && matches!(key, Key::ArrowLeft | Key::ArrowRight);
    let chrome_key = !text_like
        && (slide_arrow
            || matches!(key, Key::Home | Key::End | Key::Escape)
            || LETTER_KEYS.contains(&key));
    // A menu's rows are walked with Up and Down from its button.
    let caption_menu_key = matches!(
        target,
        FocusTarget::Chrome(
            ChromeButton::CaptionStyle
                | ChromeButton::CaptionRow(_)
                | ChromeButton::Language
                | ChromeButton::LanguageRow(_)
                | ChromeButton::Setting(LearnerSetting::Shortcuts)
        )
    ) && matches!(key, Key::ArrowUp | Key::ArrowDown);
    let text_key = role == AccessRole::TextBox && key == Key::Enter
        || (node_key.starts_with(COUNT_KEY) && matches!(key, Key::ArrowUp | Key::ArrowDown));
    let input_key = matches!(
        role,
        AccessRole::Slider | AccessRole::Checkbox | AccessRole::RadioGroup
    ) && (arrow || matches!(key, Key::Home | Key::End | Key::Enter | Key::Space));
    if (drag_control && control_key)
        || match_key
        || scroll_key
        || chrome_key
        || text_key
        || input_key
        || caption_menu_key
    {
        DomKeyAction::Forward
    } else {
        DomKeyAction::Ignore
    }
}

/// Combine a node's `value` and `hint` into one `aria-description` string for
/// roles that expose extra context there (`ListItem` glossary definitions,
/// `Button` speed/lock/review labels, and `Radio`/`Checkbox` review marks).
#[must_use]
pub fn access_aria_description(
    role: AccessRole,
    value: Option<&str>,
    hint: Option<&str>,
) -> Option<String> {
    let include_value = matches!(
        role,
        AccessRole::ListItem | AccessRole::Button | AccessRole::Radio | AccessRole::Checkbox
    );
    let value = if include_value {
        value.map(str::trim).filter(|s| !s.is_empty())
    } else {
        None
    };
    let hint = hint.map(str::trim).filter(|s| !s.is_empty());
    match (value, hint) {
        (Some(v), Some(h)) => Some(format!("{v}. {h}")),
        (Some(v), None) => Some(v.to_owned()),
        (None, Some(h)) => Some(h.to_owned()),
        (None, None) => None,
    }
}

/// Effective `aria-pressed` state for a node: `<button>` elements expose
/// `pressed`, falling back to `checked` for selectable objects and groups
/// because `<button>` supports `aria-pressed` (not `aria-checked`).
#[must_use]
pub fn access_aria_pressed(
    role: AccessRole,
    pressed: Option<bool>,
    checked: Option<bool>,
) -> Option<bool> {
    match role {
        AccessRole::Button => pressed.or(checked),
        AccessRole::Tab => None,
        _ => pressed,
    }
}

/// Build the reading order for the current player frame.
///
/// Interactive nodes appear in exactly the order of
/// [`crate::focus::build_list`], which is what the keyboard focus manager uses.
#[must_use]
pub fn build_access_tree(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    show_nav: bool,
    show_menu: bool,
) -> AccessTree {
    let mut tree = build_tree_on_slide(player, frame, items, show_nav, show_menu);
    if let Some(column) = frame.focus().column()
        && let Some(slide) = player.current_slide()
        && let Some(planned) = frame.focus().planned(player)
    {
        planned.order.arrange_nodes(player, &mut tree.nodes);
        place_in_column(column, slide, items, &mut tree.nodes);
    }
    lang::mark(player, frame, &mut tree.nodes);
    tree
}

/// Give the nodes whose rects come from the slide's own frames, and not from a drawn item,
/// their places in a phone's column.
fn place_in_column(
    column: &crate::phone::PhoneStage,
    slide: &Slide,
    items: &[DrawItem],
    nodes: &mut [AccessNode],
) {
    let mut objects: HashMap<String, &str> = HashMap::new();
    for object in &slide.objects {
        for kind in ["object", "drag"] {
            objects.insert(format!("{kind}:{}:{}", slide.id, object.id), &object.id);
        }
    }
    for layer in &slide.layers {
        for object in &layer.objects {
            let key = format!("layer:{}:{}:{}", slide.id, layer.id, object.id);
            objects.insert(key, &object.id);
            for kind in ["object", "drag"] {
                objects.insert(format!("{kind}:{}:{}", slide.id, object.id), &object.id);
            }
        }
    }
    if let Some(prompt) = slide
        .question
        .as_ref()
        .and_then(|question| question.prompt_object.as_deref())
    {
        objects.insert(format!("prompt:{}", slide.id), prompt);
    }
    for node in nodes.iter_mut().filter(|node| !node.screen) {
        if node.key.starts_with("dialog:layer:") {
            node.rect = crate::phone_view::window_rect(column.size());
        } else if node.key.starts_with("master:") {
            node.rect = column.master_rect(&node.key).unwrap_or(Rect::NOTHING);
        } else if let Some(id) = objects.get(&node.key) {
            let drawn = items.iter().find(|item| {
                !item.is_state_extra
                    && matches!(&item.owner, crate::compose::ItemOwner::Object(owner) if owner == id)
            });
            node.rect = drawn
                .map(|item| item.rect)
                .or_else(|| column.drawn_rect(id, node.rect))
                .unwrap_or(Rect::NOTHING);
        }
    }
}

#[allow(clippy::cognitive_complexity)]
fn build_tree_on_slide(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    show_nav: bool,
    show_menu: bool,
) -> AccessTree {
    let mut nodes = Vec::new();
    let Some(slide) = player.current_slide() else {
        return AccessTree {
            title: String::new(),
            nodes,
            question_answer: None,
        };
    };
    let list = if frame.ended {
        Vec::new()
    } else {
        build_list_with_notice(
            player,
            show_nav,
            show_menu,
            frame.drawer_open(),
            frame.showing_notice().is_some(),
            player.is_reviewing(),
            frame.focus().chrome_visibility(),
            frame.focus().drawer_view(),
        )
    };
    let title = player.display_text(&slide.title);
    let base_hidden = player.base_objects_hidden();

    // The notice banner's text, when it is showing, is read before everything,
    // with its dismiss button first in the focus order right beside it.
    notice_nodes(player, frame, items, slide, &list, &mut nodes);

    // The ended card covers the slide: it is all a screen reader gets, and no
    // slide control stays reachable behind it.
    if frame.ended {
        let course = player.course();
        for (suffix, string_key) in [("title", "courseComplete"), ("hint", "closeWindow")] {
            nodes.push(AccessNode {
                key: format!("ended:{suffix}"),
                role: if suffix == "title" {
                    AccessRole::Heading
                } else {
                    AccessRole::Text
                },
                label: course.chrome_string(string_key).to_owned(),
                value: None,
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: None,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: false,
                current: false,
                target: None,
                rect: Rect::NOTHING,
                screen: false,
                lang: None,
            });
        }
        if frame.can_restart {
            nodes.push(AccessNode {
                key: "chrome:start-over".to_owned(),
                role: AccessRole::Button,
                label: course.chrome_string("startOver").to_owned(),
                value: None,
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: None,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: false,
                current: false,
                target: Some(FocusTarget::Chrome(ChromeButton::StartOver)),
                rect: frame
                    .chrome_rect(&ChromeButton::StartOver)
                    .unwrap_or(Rect::NOTHING),
                screen: true,
                lang: None,
            });
        }
        return AccessTree {
            title,
            nodes,
            question_answer: None,
        };
    }

    // A paused quiz with a time limit keeps its question to itself: the notice and the
    // player's own controls are all there is.
    if player.quiz_question_covered() {
        nodes.push(crate::quiz_time::paused_node(player, frame.slide_rect()));
        for target in &list {
            if let Some(node) = target_node(player, frame, items, slide, target)
                && !nodes.iter().any(|other| other.key == node.key)
            {
                nodes.push(node);
            }
        }
        return AccessTree {
            title,
            nodes,
            question_answer: None,
        };
    }

    // A lightbox is a modal dialog named by its slide's title. Everything that
    // follows belongs to it in the reading order.
    if player.lightbox_open() {
        nodes.push(AccessNode {
            key: format!("dialog:{}", slide.id),
            role: AccessRole::Dialog,
            label: if title.trim().is_empty() {
                player.course().chrome_string("lightbox").to_owned()
            } else {
                title.clone()
            },
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: None,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: None,
            rect: Rect::NOTHING,
            screen: false,
            lang: None,
        });
    }

    let prompt_heading = slide.question.as_ref().and_then(|q| {
        let label = displayed_prompt(player, slide, q);
        let normalized = coursecraft_course::normalize_slide_title_from_text;
        (normalized(&label).is_some() && normalized(&label) == normalized(&title))
            .then(|| (label, question_prompt_rect(player, slide, q, items)))
    });
    let (key, label, rect) = match prompt_heading {
        Some((label, rect)) => (format!("prompt:{}", slide.id), label, rect),
        None => (
            format!("heading:{}", slide.id),
            title.clone(),
            Rect::NOTHING,
        ),
    };
    nodes.push(AccessNode {
        key,
        role: AccessRole::Heading,
        label,
        value: None,
        options: Vec::new(),
        checked: None,
        pressed: None,
        expanded: None,
        hint: None,
        parent: None,
        labelled_by: None,
        described_by: None,
        radio_group: None,
        disabled: false,
        current: false,
        target: None,
        rect,
        screen: false,
        lang: None,
    });

    // The question whether to restart is a modal dialog named by the question.
    if player.restart_asked() {
        nodes.push(AccessNode {
            key: "dialog:restart".to_owned(),
            role: AccessRole::Dialog,
            label: player.course().chrome_string("restartPrompt").to_owned(),
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: None,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: None,
            rect: Rect::NOTHING,
            screen: false,
            lang: None,
        });
        push_chrome_nodes(player, frame, items, slide, &list, &mut nodes);
        return AccessTree {
            title,
            nodes,
            question_answer: question_answer_summary(player, slide),
        };
    }

    // An enlarged picture is a modal dialog named by the picture's alt text. Only its
    // close button follows; the slide behind it is not read.
    if let Some(zoomed) = player.zoomed_object() {
        nodes.push(AccessNode {
            key: format!("dialog:zoom:{zoomed}"),
            role: AccessRole::Dialog,
            label: object_label(player, slide, zoomed)
                .unwrap_or_else(|| player.course().chrome_string("zoomedPicture").to_owned()),
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: None,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: None,
            rect: Rect::NOTHING,
            screen: false,
            lang: None,
        });
        push_chrome_nodes(player, frame, items, slide, &list, &mut nodes);
        return AccessTree {
            title,
            nodes,
            question_answer: question_answer_summary(player, slide),
        };
    }

    // A video opened in a new window is a modal dialog named by the video's
    // alt text or name. Only its close button follows; the slide behind it is not read.
    if let Some(vid) = player.video_window_object() {
        nodes.push(AccessNode {
            key: format!("dialog:video:{vid}"),
            role: AccessRole::Dialog,
            label: object_label(player, slide, vid)
                .unwrap_or_else(|| player.course().chrome_string("videoWindow").to_owned()),
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: None,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: None,
            rect: Rect::NOTHING,
            screen: false,
            lang: None,
        });
        push_video_control_nodes(player, frame, items, slide, &list, vid, &mut nodes);
        push_chrome_nodes(player, frame, items, slide, &list, &mut nodes);
        return AccessTree {
            title,
            nodes,
            question_answer: question_answer_summary(player, slide),
        };
    }

    // An open dialog layer is modal: only its own content is read, nested
    // under a dialog container named by its chosen objects or layer name.
    if let Some(dialog) = player.active_dialog_layer() {
        let mut dialog_nodes = Vec::new();
        push_dialog_layer_nodes(
            player,
            frame,
            items,
            slide,
            dialog,
            &list,
            &mut dialog_nodes,
        );
        let labelled_by =
            dialog_object_dom_id(slide, dialog, &dialog_nodes, dialog.dialog_label.as_deref());
        let described_by = dialog_object_dom_id(
            slide,
            dialog,
            &dialog_nodes,
            dialog.dialog_description.as_deref(),
        );
        let label = if dialog.name.trim().is_empty() {
            player.course().chrome_string("dialogUnnamed").to_owned()
        } else {
            dialog.name.clone()
        };
        let target = list
            .contains(&FocusTarget::DialogLayer(dialog.id.clone()))
            .then(|| FocusTarget::DialogLayer(dialog.id.clone()));
        let slide_size = player.course().slide_size;
        nodes.push(AccessNode {
            key: format!("dialog:layer:{}:{}", slide.id, dialog.id),
            role: AccessRole::Dialog,
            label,
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by,
            described_by,
            radio_group: None,
            disabled: false,
            current: false,
            target,
            rect: Rect::from_min_size(Pos2::ZERO, vec2(slide_size.w as f32, slide_size.h as f32)),
            screen: false,
            lang: None,
        });
        nodes.extend(dialog_nodes);
        return AccessTree {
            title,
            nodes,
            question_answer: question_answer_summary(player, slide),
        };
    }

    // The open outline drawer is modal: nothing behind it may be read or
    // reached, so only its own controls (the chrome, in focus order) follow.
    // Keep `question_answer` so closing the drawer on an already-answered
    // question slide does not look like a new Submit attempt.
    if frame.drawer_open() && !player.lightbox_open() {
        push_chrome_nodes(player, frame, items, slide, &list, &mut nodes);
        return AccessTree {
            title,
            nodes,
            question_answer: question_answer_summary(player, slide),
        };
    }

    // Master text and image alternatives are read before the slide's own.
    // Master objects are never in the keyboard focus list.
    push_master_nodes(player, slide, &mut nodes);

    // 2. Objects and interactive groups with an author focus order, in the order the manager uses.
    for target in &list {
        if let FocusTarget::Link { object, index, .. } = target {
            push_ordered_link(
                player,
                frame,
                items,
                slide,
                target,
                (object, *index),
                &mut nodes,
            );
            continue;
        }
        let FocusTarget::Object(id) = target else {
            continue;
        };
        if let Some((object, _)) = slide.object(id) {
            if object.focus_order.is_none() {
                continue;
            }
            if let Some(node) = target_node(player, frame, items, slide, target) {
                nodes.push(node);
            }
            let key = format!("object:{}:{}", slide.id, id);
            chart::push_chart_nodes(player, items, object, &key, &mut nodes);
            push_marker_card(player, slide, items, object, &mut nodes);
            push_link_nodes(player, slide, items, id, &key, &mut nodes);
            push_video_control_nodes(player, frame, items, slide, &list, id, &mut nodes);
        } else if let Some((group, _)) = slide.interactive_group(id) {
            if group.focus_order.is_none() {
                continue;
            }
            if let Some(node) = target_node(player, frame, items, slide, target) {
                nodes.push(node);
            }
        }
    }

    // 3-5. Base content, the question and interactive base objects, unless a
    // visible layer hides the base.
    push_base_nodes(player, frame, items, slide, &list, base_hidden, &mut nodes);

    // 6. Visible layers, bottom to top, each in composition order.
    push_layer_nodes(player, frame, items, slide, &list, &mut nodes);

    // 6b. Links on text with no focus order of its own, where the focus
    // manager places them: after the interactive objects.
    for target in &list {
        if let FocusTarget::Link { object, index, .. } = target
            && !link_emitted(&nodes, object, *index)
            && let Some(node) = target_node(player, frame, items, slide, target)
        {
            nodes.push(node);
        }
    }

    // 7. Chrome, in focus order.
    push_chrome_nodes(player, frame, items, slide, &list, &mut nodes);

    AccessTree {
        title,
        nodes,
        question_answer: question_answer_summary(player, slide),
    }
}

/// Whether `nodes` already holds the link node for link `index` on `object`.
fn link_emitted(nodes: &[AccessNode], object: &str, index: usize) -> bool {
    nodes.iter().any(|node| {
        matches!(
            &node.target,
            Some(FocusTarget::Link { object: o, index: i, .. }) if o == object && *i == index
        )
    })
}

/// Step 2 for one link target: a link on text with an author focus order is
/// read where the focus manager places it, not beside its text.
fn push_ordered_link(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    target: &FocusTarget,
    (object, index): (&str, usize),
    nodes: &mut Vec<AccessNode>,
) {
    let ordered = slide
        .object(object)
        .map(|(obj, _)| obj.focus_order.is_some())
        .or_else(|| {
            slide
                .interactive_group(object)
                .map(|(group, _)| group.focus_order.is_some())
        })
        .unwrap_or(false);
    if ordered
        && !link_emitted(nodes, object, index)
        && let Some(node) = target_node(player, frame, items, slide, target)
    {
        nodes.push(node);
    }
}

fn question_answer_summary(player: &Player<'_>, slide: &Slide) -> Option<QuestionAnswerSummary> {
    slide
        .question
        .as_ref()
        .filter(|q| !q.is_survey())
        .and_then(|_| player.state().answers.get(&slide.id))
        .map(|answer| QuestionAnswerSummary {
            slide_id: slide.id.clone(),
            attempts: answer.attempts,
            correct: answer.correct,
            still_open: !player.question_locked(),
        })
}

/// Chrome nodes in focus order. The notice's dismiss button and the review
/// exit were read with their banners instead, first in the focus order.
fn push_chrome_nodes(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    list: &[FocusTarget],
    nodes: &mut Vec<AccessNode>,
) {
    let mut emitted_tablist = false;
    // The rows of the author's own menu, once for the whole list. Headings are no focus
    // targets, so a menu on screen is read also when it holds nothing else. Under an enlarged
    // picture, a video window, a lightbox or a dialog it does nothing, and is not read.
    let covered = player.restart_asked()
        || player.zoomed_object().is_some()
        || player.video_window_object().is_some()
        || player.lightbox_open()
        || player.dialog_layer_open();
    let menu_on_screen = !covered
        && frame.drawer_rect().is_some()
        && frame.focus().drawer_view().effective_tab(player.course()) == DrawerTab::Menu;
    let menu_rows = (menu_on_screen
        || list
            .iter()
            .any(|target| matches!(target, FocusTarget::Chrome(ChromeButton::MenuRow(_)))))
    .then(|| visible_menu_rows(player, &frame.focus().drawer_view().menu_query))
    .flatten()
    .unwrap_or_default();
    let mut menu_rows = menu_rows.iter();
    for target in list {
        if let FocusTarget::Chrome(ChromeButton::MenuRow(key)) = target {
            menu::push_through(player, frame, &mut menu_rows, key, nodes);
            continue;
        }
        if target.is_chrome()
            && target != &FocusTarget::Chrome(ChromeButton::DismissNotice)
            && target != &FocusTarget::Chrome(ChromeButton::ExitReview)
            && let Some(mut node) = target_node(player, frame, items, slide, target)
        {
            if matches!(target, FocusTarget::Chrome(ChromeButton::DrawerTab(_))) {
                if !emitted_tablist {
                    emitted_tablist = true;
                    nodes.push(AccessNode {
                        key: "chrome:drawer-tablist".to_owned(),
                        role: AccessRole::TabList,
                        label: String::new(),
                        value: None,
                        options: Vec::new(),
                        checked: None,
                        pressed: None,
                        expanded: None,
                        hint: None,
                        parent: None,
                        labelled_by: None,
                        described_by: None,
                        radio_group: None,
                        disabled: false,
                        current: false,
                        target: None,
                        rect: frame.drawer_rect().unwrap_or(Rect::NOTHING),
                        screen: true,
                        lang: None,
                    });
                }
                node.parent = Some("chrome:drawer-tablist".to_owned());
            }
            nodes.push(node);
            let search = matches!(
                target,
                FocusTarget::Chrome(ChromeButton::MenuSearch | ChromeButton::GlossarySearch)
            );
            if search && crate::drawer::nothing_found(player, frame.focus().drawer_view()) {
                nodes.push(menu::nothing_found_node(player, frame));
            }
        }
    }
    // Headings after the last slide or link.
    nodes.extend(
        menu_rows
            .filter(|row| row.target == coursecraft_logic::MenuTarget::Heading)
            .map(|row| menu::row_node(player, frame, row)),
    );
}

fn displayed_prompt(
    player: &Player<'_>,
    slide: &Slide,
    q: &coursecraft_course::Question,
) -> String {
    let raw = q
        .prompt_object
        .as_ref()
        .and_then(|id| slide.objects.iter().find(|o| &o.id == id))
        .and_then(|o| coursecraft_course::object_text_plain(&o.kind));
    player.display_text(raw.as_deref().unwrap_or(&q.prompt))
}

fn push_question_nodes(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    question: &coursecraft_course::Question,
    list: &[FocusTarget],
    nodes: &mut Vec<AccessNode>,
) {
    let prompt_key = format!("prompt:{}", slide.id);
    let prompt_dom_id = dom_element_id(&prompt_key);
    if !nodes.iter().any(|n| n.key == prompt_key) {
        nodes.push(AccessNode {
            key: prompt_key,
            role: AccessRole::Text,
            label: displayed_prompt(player, slide, question),
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: None,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: None,
            rect: question_prompt_rect(player, slide, question, items),
            screen: false,
            lang: None,
        });
    }
    let grouped_choice = matches!(
        question.kind,
        QuestionKind::MultipleChoice
            | QuestionKind::TrueFalse
            | QuestionKind::Likert
            | QuestionKind::MultipleResponse
    ) && list
        .iter()
        .any(|target| matches!(target, FocusTarget::Choice(_)));
    let grouped_hotspot = question.kind == QuestionKind::Hotspot
        && list
            .iter()
            .any(|target| matches!(target, FocusTarget::HotspotChoice(_)));
    let group_key =
        (grouped_choice || grouped_hotspot).then(|| format!("choice-group:{}", slide.id));
    if let Some(ref group_key) = group_key {
        let group_role = if question.kind == QuestionKind::MultipleResponse
            || (question.kind == QuestionKind::Hotspot && question.markers > 1)
        {
            AccessRole::Group
        } else {
            AccessRole::ChoiceRadioGroup
        };
        nodes.push(AccessNode {
            key: group_key.clone(),
            role: group_role,
            label: String::new(),
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: prompt_dom_id,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: None,
            rect: Rect::NOTHING,
            screen: false,
            lang: None,
        });
    }
    // Submitted answers are readable but no longer form an interactive group.
    let submitted;
    let locked_submitted = player.question_locked() && !player.is_reviewing();
    let list = if locked_submitted {
        submitted = crate::focus::answer_targets(player, slide)
            .into_iter()
            .filter(|target| {
                // Words that were not used are no answer.
                !matches!(target, FocusTarget::WordBankWord(_))
            })
            .collect::<Vec<_>>();
        submitted.as_slice()
    } else {
        list
    };
    let first_answer = nodes.len();
    // A word bank's sentence is read as text interleaved with its blanks,
    // in sentence order, before the bank words below.
    let mut emitted: Vec<FocusTarget> = Vec::new();
    if question.kind == QuestionKind::WordBank {
        push_word_bank_sentence_nodes(player, frame, items, slide, list, nodes, &mut emitted);
    }
    for target in list {
        if !is_question_control(target) || emitted.contains(target) {
            continue;
        }
        if let Some(mut node) = target_node(player, frame, items, slide, target) {
            if matches!(target, FocusTarget::Choice(_)) {
                if let Some(ref group_key) = group_key {
                    node.parent = Some(group_key.clone());
                }
                if node.role == AccessRole::Radio {
                    node.radio_group = Some(format!("choice:{}", slide.id));
                }
            }
            nodes.push(node);
            if let FocusTarget::DragItem(id) = target
                && let Some((object, _)) = slide.object(id)
            {
                let key = format!("object:{}:{}", slide.id, object.id);
                chart::push_chart_nodes(player, items, object, &key, nodes);
            }
        }
    }
    if locked_submitted {
        for node in nodes.iter_mut().skip(first_answer) {
            if node.target.take().is_some() {
                node.disabled = true;
            }
        }
    }
    if player.is_reviewing() {
        push_review_text_nodes(player, slide, items, nodes);
    }
}

/// In answer review: the rows of a sequence, which have no controls then, in the order the
/// learner left them, and each line that gives the right answer.
fn push_review_text_nodes(
    player: &Player<'_>,
    slide: &Slide,
    items: &[DrawItem],
    nodes: &mut Vec<AccessNode>,
) {
    let mut row = 0usize;
    let mut line = 0usize;
    for item in items {
        let (key, label, value) = match &item.visual {
            Visual::SequenceRow { id, text, mark, .. } => {
                row = row.saturating_add(1);
                (
                    format!("sequence-row:{}:{id}", slide.id),
                    format!("{row}. {text}"),
                    mark_value(player, *mark),
                )
            }
            Visual::CorrectAnswer { text } => {
                line = line.saturating_add(1);
                (
                    format!("correct-answer:{}:{line}", slide.id),
                    text.clone(),
                    None,
                )
            }
            _ => continue,
        };
        nodes.push(AccessNode {
            key,
            role: AccessRole::Text,
            label,
            value,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: None,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: None,
            rect: item.rect,
            screen: false,
            lang: None,
        });
    }
}

/// The word bank sentence as text nodes interleaved with its blanks, in
/// sentence order: the plain `Visual::WordBankText` runs (one item per
/// word as composed) grouped between blanks, each blank emitted at its
/// sentence position. Blank targets emitted here are recorded in
/// `emitted` so the caller's control loop does not repeat them; the bank
/// words follow in the caller, in focus order.
#[allow(clippy::too_many_arguments)]
fn push_word_bank_sentence_nodes(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    list: &[FocusTarget],
    nodes: &mut Vec<AccessNode>,
    emitted: &mut Vec<FocusTarget>,
) {
    // (text, rect, blank): exactly one of text/blank is set per segment.
    let mut segments: Vec<(Option<String>, Option<Rect>, Option<usize>)> = Vec::new();
    let mut pending_words: Vec<String> = Vec::new();
    // The composed items are one per word with the spaces lost, so a run
    // rejoins its words with single spaces — except before closing
    // punctuation, which hugs the previous word ("dog.").
    let join_words = |words: &[String]| -> String {
        let mut out = String::new();
        for word in words {
            let hugs = word
                .chars()
                .next()
                .is_some_and(|c| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '%'));
            if !out.is_empty() && !hugs {
                out.push(' ');
            }
            out.push_str(word);
        }
        out
    };
    let mut pending_rect: Option<Rect> = None;
    for item in items {
        match &item.visual {
            Visual::WordBankText { text, .. } => {
                pending_words.push(text.clone());
                pending_rect = Some(pending_rect.map_or(item.rect, |rect| rect.union(item.rect)));
            }
            Visual::WordBankBlank { blank, .. } => {
                if !pending_words.is_empty() {
                    segments.push((Some(join_words(&pending_words)), pending_rect.take(), None));
                    pending_words.clear();
                }
                segments.push((None, None, Some(*blank)));
            }
            Visual::WordBankWord { .. } => break,
            _ => {}
        }
    }
    if !pending_words.is_empty() {
        segments.push((Some(join_words(&pending_words)), pending_rect, None));
    }

    let mut text_index = 0usize;
    for (text, rect, blank) in segments {
        if let Some(text) = text
            && !text.trim().is_empty()
        {
            nodes.push(AccessNode {
                key: format!("word-bank-text:{}:{text_index}", slide.id),
                role: AccessRole::Text,
                label: player.display_text(&text),
                value: None,
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: None,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: false,
                current: false,
                target: None,
                rect: rect.unwrap_or(Rect::NOTHING),
                screen: false,
                lang: None,
            });
            text_index = text_index.saturating_add(1);
        }
        if let Some(blank) = blank {
            let target = FocusTarget::WordBankBlank(blank);
            if list.contains(&target)
                && let Some(node) = target_node(player, frame, items, slide, &target)
            {
                nodes.push(node);
                emitted.push(target);
            }
        }
    }
}

/// Read visible slide layers from bottom to top, each in composition order.
fn push_layer_nodes(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    list: &[FocusTarget],
    nodes: &mut Vec<AccessNode>,
) {
    for layer_id in &player.state().visible_layers {
        let Some(layer) = slide.layer(layer_id) else {
            continue;
        };
        push_layer_object_nodes(player, frame, items, slide, layer_id, layer, list, nodes);
    }
}

/// Read one layer's own objects in composition order.
#[allow(clippy::too_many_arguments)]
fn push_layer_object_nodes(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    layer_id: &str,
    layer: &Layer,
    list: &[FocusTarget],
    nodes: &mut Vec<AccessNode>,
) {
    let mut seen_groups = BTreeSet::new();
    let final_options = player.final_options();
    for object in &layer.objects {
        if let Some((group, _)) = slide.interactive_group_of_object(&object.id) {
            if seen_groups.insert(group.id.as_str()) {
                let target = FocusTarget::Object(group.id.clone());
                if group.focus_order.is_none()
                    && list.contains(&target)
                    && let Some(node) = target_node(player, frame, items, slide, &target)
                {
                    nodes.push(node);
                }
            }
            continue;
        }
        if !player.object_in_panel_viewport(&object.id) {
            continue;
        }
        let target = FocusTarget::Object(object.id.clone());
        if object.focus_order.is_some() && list.contains(&target) {
            continue;
        }
        if list.contains(&target) {
            let key = format!("layer:{}:{}:{}", slide.id, layer_id, object.id);
            if let Some(node) = target_node(player, frame, items, slide, &target) {
                nodes.push(node);
            }
            chart::push_chart_nodes(player, items, object, &key, nodes);
            push_marker_card(player, slide, items, object, nodes);
            push_link_nodes(player, slide, items, &object.id, &key, nodes);
            push_video_control_nodes(player, frame, items, slide, list, &object.id, nodes);
        } else if content_object(slide, list, object) && !final_options.contains(&object.id) {
            let key = format!("layer:{}:{}:{}", slide.id, layer_id, object.id);
            if matches!(object.kind, ObjectKind::Table { .. }) {
                push_table_nodes(player, slide, items, object, &key, nodes);
            } else if matches!(object.kind, ObjectKind::Chart { .. }) {
                chart::push_chart_nodes(player, items, object, &key, nodes);
            } else if let Some(node) = content_node(player, slide, items, object, key.clone()) {
                nodes.push(node);
            }
        }
    }
}

/// The layer that owns `id` on `slide`, or `None` for the base layer.
fn owner_layer<'a>(slide: &'a Slide, id: &str) -> Option<&'a str> {
    if let Some((_, layer)) = slide.object(id) {
        layer
    } else if let Some((_, layer)) = slide.interactive_group(id) {
        layer
    } else {
        None
    }
}

/// Read an active dialog layer's content in the same order as the slide tree:
/// focus-ordered objects and links, the layer's own objects, then the remaining
/// links.
#[allow(clippy::too_many_arguments)]
fn push_dialog_layer_nodes(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    dialog: &Layer,
    list: &[FocusTarget],
    nodes: &mut Vec<AccessNode>,
) {
    for target in list {
        if let FocusTarget::Link { object, index, .. } = target {
            if owner_layer(slide, object) == Some(dialog.id.as_str()) {
                push_ordered_link(player, frame, items, slide, target, (object, *index), nodes);
            }
            continue;
        }
        let FocusTarget::Object(id) = target else {
            continue;
        };
        if owner_layer(slide, id) != Some(dialog.id.as_str()) {
            continue;
        }
        if let Some((object, _)) = slide.object(id) {
            if object.focus_order.is_none() {
                continue;
            }
            let key = format!("layer:{}:{}:{}", slide.id, dialog.id, id);
            if let Some(node) = target_node(player, frame, items, slide, target) {
                nodes.push(node);
            }
            chart::push_chart_nodes(player, items, object, &key, nodes);
            push_marker_card(player, slide, items, object, nodes);
            push_link_nodes(player, slide, items, id, &key, nodes);
            push_video_control_nodes(player, frame, items, slide, list, id, nodes);
        } else if let Some((group, _)) = slide.interactive_group(id) {
            if group.focus_order.is_none() {
                continue;
            }
            if let Some(node) = target_node(player, frame, items, slide, target) {
                nodes.push(node);
            }
        }
    }
    push_layer_object_nodes(
        player,
        frame,
        items,
        slide,
        dialog.id.as_str(),
        dialog,
        list,
        nodes,
    );
    for target in list {
        if let FocusTarget::Link { object, index, .. } = target
            && owner_layer(slide, object) == Some(dialog.id.as_str())
            && !link_emitted(nodes, object, *index)
            && let Some(node) = target_node(player, frame, items, slide, target)
        {
            nodes.push(node);
        }
    }
}

/// The stable DOM id of the dialog child node for `object_id`, when that id
/// names an object on the dialog layer and the object emitted a node.
fn dialog_object_dom_id(
    slide: &Slide,
    dialog: &Layer,
    nodes: &[AccessNode],
    object_id: Option<&str>,
) -> Option<String> {
    let object_id = object_id?;
    if !dialog.objects.iter().any(|object| object.id == object_id) {
        return None;
    }
    let layer_key = format!("layer:{}:{}:{}", slide.id, dialog.id, object_id);
    let object_key = format!("object:{}:{}", slide.id, object_id);
    nodes
        .iter()
        .find(|node| {
            node.key == layer_key
                || node.key == object_key
                || node.key.starts_with(&format!("{layer_key}:"))
                || node.key.starts_with(&format!("{object_key}:"))
        })
        .and_then(|node| dom_element_id(&node.key))
}

/// Read the slide's base content, question and interactive base objects.
///
/// Split from [`build_access_tree`] so the reading order stays a simple list of
/// steps. When `base_hidden` is set a visible layer has hidden the base, so none
/// of these nodes are read; master nodes are added separately and still read.
fn push_base_nodes(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    list: &[FocusTarget],
    base_hidden: bool,
    nodes: &mut Vec<AccessNode>,
) {
    if base_hidden {
        return;
    }

    // Non-interactive base objects, bottom to top.
    let final_options = player.final_options();
    for object in &slide.objects {
        if player.base_object_hidden(&object.id) {
            continue;
        }
        if !player.object_in_panel_viewport(&object.id) {
            continue;
        }
        if content_object(slide, list, object) && !final_options.contains(&object.id) {
            let key = format!("object:{}:{}", slide.id, object.id);
            if matches!(object.kind, ObjectKind::Table { .. }) {
                push_table_nodes(player, slide, items, object, &key, nodes);
            } else if matches!(object.kind, ObjectKind::Chart { .. }) {
                chart::push_chart_nodes(player, items, object, &key, nodes);
            } else if let Some(node) = content_node(player, slide, items, object, key.clone()) {
                nodes.push(node);
            }
        }
    }

    // The question prompt, then its controls in focus order.
    if let Some(question) = slide.question.as_ref() {
        push_question_nodes(player, frame, items, slide, question, list, nodes);
    }

    // Interactive base objects and interactive groups without an author focus order.
    let mut seen_groups = BTreeSet::new();
    for object in &slide.objects {
        if let Some((group, _)) = slide.interactive_group_of_object(&object.id) {
            if seen_groups.insert(group.id.as_str()) {
                let target = FocusTarget::Object(group.id.clone());
                if group.focus_order.is_none()
                    && list.contains(&target)
                    && let Some(node) = target_node(player, frame, items, slide, &target)
                {
                    nodes.push(node);
                }
            }
            continue;
        }
        if !player.object_in_panel_viewport(&object.id) {
            continue;
        }
        let target = FocusTarget::Object(object.id.clone());
        if object.focus_order.is_some() || !list.contains(&target) {
            continue;
        }
        let key = format!("object:{}:{}", slide.id, object.id);
        if let Some(node) = target_node(player, frame, items, slide, &target) {
            nodes.push(node);
        }
        chart::push_chart_nodes(player, items, object, &key, nodes);
        push_marker_card(player, slide, items, object, nodes);
        push_link_nodes(player, slide, items, &object.id, &key, nodes);
        push_video_control_nodes(player, frame, items, slide, list, &object.id, nodes);
    }
}

fn push_video_control_nodes(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    list: &[FocusTarget],
    object_id: &str,
    nodes: &mut Vec<AccessNode>,
) {
    for target in list {
        if let FocusTarget::VideoControl { object, .. } = target
            && object == object_id
            && let Some(node) = target_node(player, frame, items, slide, target)
        {
            nodes.push(node);
        }
    }
}

/// Read the notice banner first, when it is showing: its text, then its
/// dismiss button, first in the focus order beside it.
fn notice_nodes(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    list: &[FocusTarget],
    nodes: &mut Vec<AccessNode>,
) {
    if let Some(text) = frame.showing_notice() {
        nodes.push(AccessNode {
            key: "notice".to_owned(),
            role: AccessRole::Text,
            label: text.to_owned(),
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: None,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: None,
            rect: frame.notice_rect().unwrap_or(Rect::NOTHING),
            screen: true,
            lang: None,
        });
        if let Some(target) = list.first()
            && target == &FocusTarget::Chrome(ChromeButton::DismissNotice)
            && let Some(node) = target_node(player, frame, items, slide, target)
        {
            nodes.push(node);
        }
    }
    if let Some(text_key) = slide_notice(player) {
        let label = player.course().chrome_string(text_key).to_owned();
        if !label.is_empty() {
            nodes.push(AccessNode {
                key: if text_key == "answerRequired" {
                    "answer-required".to_owned()
                } else {
                    "retry-refused".to_owned()
                },
                role: AccessRole::Text,
                label,
                value: None,
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: None,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: false,
                current: false,
                target: None,
                rect: frame.answer_required_rect().unwrap_or(Rect::NOTHING),
                screen: true,
                lang: None,
            });
        }
    }
    nodes.extend(crate::quiz_time::nodes(player, frame.quiz_time_rect()));
    if let Some(text) = review_banner_text(player) {
        nodes.push(AccessNode {
            key: "review".to_owned(),
            role: AccessRole::Text,
            label: text,
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: None,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: None,
            rect: frame.review_rect().unwrap_or(Rect::NOTHING),
            screen: true,
            lang: None,
        });
        if let Some(target) = list
            .iter()
            .find(|target| target == &&FocusTarget::Chrome(ChromeButton::ExitReview))
            && let Some(node) = target_node(player, frame, items, slide, target)
        {
            nodes.push(node);
        }
    }
}

/// Which text says why the quiz can not be taken again.
fn refused_retry(player: &Player<'_>) -> &'static str {
    if player.no_quiz_attempts_left() {
        "noQuizAttempts"
    } else {
        "retryRefused"
    }
}

/// The text shown over the slide for what the learner just tried in vain: Submit without an
/// answer, or a retry that would leave the questions closed.
pub(crate) fn slide_notice(player: &Player<'_>) -> Option<&'static str> {
    if player.dialog_layer_open() {
        None
    } else if player.answer_required() {
        Some("answerRequired")
    } else if player.retry_refused() {
        Some(refused_retry(player))
    } else {
        None
    }
}

/// The live-region text for a tree change, if anything should be announced.
#[must_use]
pub fn announcement(
    previous: Option<&AccessTree>,
    current: &AccessTree,
    player: &Player<'_>,
) -> Option<String> {
    let pieces = announcement_pieces(previous, current, player);
    (!pieces.is_empty()).then(|| pieces.into_iter().map(|piece| piece.text).collect())
}

/// [`announcement`] in the parts that are in one language each, in the order they are said.
/// Empty when nothing is said.
#[must_use]
pub fn announcement_pieces(
    previous: Option<&AccessTree>,
    current: &AccessTree,
    player: &Player<'_>,
) -> Vec<AnnouncementPiece> {
    let time = crate::quiz_time::announcement(previous, current);
    let event = event_announcement(previous, current, player);
    match time {
        Some(time) if event.is_empty() => vec![AnnouncementPiece::players(time)],
        Some(time) => after_sentence(&time, event),
        None => event,
    }
}

/// `pieces` after a sentence of the player's.
fn after_sentence(first: &str, mut pieces: Vec<AnnouncementPiece>) -> Vec<AnnouncementPiece> {
    if let Some(next) = pieces.first_mut() {
        next.text = next.text.trim_start().to_owned();
    }
    let first = AnnouncementPiece::players(crate::quiz_time::sentence_before(first));
    pieces.insert(0, first);
    pieces
}

/// What to announce for the change itself, apart from the time left in a quiz.
fn event_announcement(
    previous: Option<&AccessTree>,
    current: &AccessTree,
    player: &Player<'_>,
) -> Vec<AnnouncementPiece> {
    let players = |text: String| vec![AnnouncementPiece::players(text)];
    if let Some(node) = current
        .nodes
        .iter()
        .find(|n| crate::quiz_time::is_paused(n))
    {
        let known = previous.is_some_and(|tree| tree.nodes.iter().any(crate::quiz_time::is_paused));
        return if known || node.label.is_empty() {
            Vec::new()
        } else {
            players(node.label.clone())
        };
    }
    if let Some(text) = review_announcement(previous, current, player) {
        return players(text);
    }
    if let Some(text) = notice_announcement(previous, current) {
        return players(text);
    }
    let Some(previous) = previous.filter(|p| heading_key(p) == heading_key(current)) else {
        return players(slide_announcement(current, player));
    };
    if let Some(pieces) = question_result_announcement(previous, current, player) {
        return pieces;
    }
    if let Some(piece) = newly_visible_layer(previous, current, player, None)
        && !piece.text.is_empty()
    {
        return vec![piece];
    }
    if let Some(text) = menu::nothing_found_announcement(previous, current)
        .or_else(|| drag_announcement(previous, current, player))
    {
        return players(text);
    }
    timer_announcement(previous, current).into_iter().collect()
}

/// Announce the result of a newly graded question submission, merged with any
/// newly visible feedback layer text so both are spoken in one turn.
fn question_result_announcement(
    previous: &AccessTree,
    current: &AccessTree,
    player: &Player<'_>,
) -> Option<Vec<AnnouncementPiece>> {
    let ans = current.question_answer.as_ref()?;
    let prev_attempts = previous
        .question_answer
        .as_ref()
        .filter(|prev| prev.slide_id == ans.slide_id)
        .map_or(0, |prev| prev.attempts);
    if ans.attempts <= prev_attempts {
        return None;
    }
    let course = player.course();
    let result = if ans.correct {
        course.chrome_string("answerCorrect")
    } else if ans.still_open {
        course.chrome_string("answerTryAgain")
    } else {
        course.chrome_string("answerIncorrect")
    };
    // The result prefix already supplies the status. Keep the heading as
    // the dialog's accessible name, but speak the message only once.
    let heading = player.active_dialog_layer().and_then(|layer| {
        let label = layer.dialog_label.as_deref()?;
        (layer.dialog_description.as_deref()? != label)
            .then(|| format!("layer:{}:{}:{}", ans.slide_id, layer.id, label))
    });
    let layer_text = newly_visible_layer(previous, current, player, heading.as_deref())
        .filter(|piece| !piece.text.trim().is_empty());
    let Some(piece) = layer_text else {
        return Some(vec![AnnouncementPiece::players(result.to_owned())]);
    };
    if starts_with_result_prefix(&piece.text, result) {
        return Some(vec![piece]);
    }
    Some(after_sentence(result, vec![piece]))
}

fn starts_with_result_prefix(text: &str, result: &str) -> bool {
    let prefix = result.trim().trim_end_matches(['.', '!', '?']);
    if prefix.is_empty() {
        return false;
    }
    let lower_text = text.trim_start().to_lowercase();
    let lower_prefix = prefix.to_lowercase();
    lower_text
        .strip_prefix(&lower_prefix)
        .is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_alphanumeric()))
}

/// Live-region text when a dragged item or draggable object snaps back to its
/// starting position because of `return_if_wrong` or `return_on_miss`.
///
/// Returns `None` on deliberate drop-home (`DragDropped { target: None }`,
/// including Escape) and when a free-drag object lands on a target.
#[must_use]
pub fn returned_item_announcement(
    player: &Player<'_>,
    input: &coursecraft_logic::Input,
    effects: &[coursecraft_logic::Effect],
) -> Option<String> {
    let slide = player.current_slide()?;
    let item_id = match input {
        coursecraft_logic::Input::DragDropped {
            item,
            target: Some(_),
            ..
        } => {
            let returned = effects.iter().any(|effect| {
                matches!(
                    effect,
                    coursecraft_logic::Effect::ItemDropped {
                        item: e_item,
                        target: None,
                        ..
                    } if e_item == item
                )
            });
            returned.then_some(item.as_str())
        }
        coursecraft_logic::Input::ObjectDropped { object, .. } => {
            let (obj, _) = slide.object(object)?;
            if !obj.drag.as_ref().is_some_and(|d| d.return_on_miss) {
                return None;
            }
            let moved = effects.iter().any(|effect| {
                matches!(
                    effect,
                    coursecraft_logic::Effect::ObjectMoved { object: e_obj, .. } if e_obj == object
                )
            });
            let landed = effects.iter().any(|effect| {
                matches!(
                    effect,
                    coursecraft_logic::Effect::ObjectDropped { object: d_obj, .. } if d_obj == object
                )
            });
            (moved && !landed).then_some(object.as_str())
        }
        _ => None,
    }?;
    let label = object_label(player, slide, item_id)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| player.course().chrome_string("item").to_owned());
    Some(fill(
        player.course().chrome_string("itemReturned"),
        &[("item", &label)],
    ))
}

/// Announce a timer's value only at each whole minute and in the last 10
/// seconds, not on every tick.
fn timer_announcement(previous: &AccessTree, current: &AccessTree) -> Option<AnnouncementPiece> {
    for node in &current.nodes {
        if node.role != AccessRole::Timer || crate::quiz_time::is_node(node) {
            continue;
        }
        let before = previous.nodes.iter().find(|n| n.key == node.key);
        let before_value = before.and_then(|n| n.value.as_deref());
        if before_value == node.value.as_deref() {
            continue;
        }
        let seconds: u64 = node
            .options
            .iter()
            .find(|(name, _)| name == "seconds")
            .and_then(|(_, text)| text.parse().ok())
            .unwrap_or(0);
        if seconds.is_multiple_of(60) || seconds <= 10 {
            let value = node.value.as_deref().unwrap_or_default();
            if value.is_empty() {
                continue;
            }
            return Some(AnnouncementPiece {
                text: format!("{}: {}", node.label, value),
                lang: node.lang.clone(),
            });
        }
    }
    None
}

/// The review banner text when review starts, and again whenever the reviewed
/// slide changes.
fn review_announcement(
    previous: Option<&AccessTree>,
    current: &AccessTree,
    player: &Player<'_>,
) -> Option<String> {
    if !player.is_reviewing() {
        return None;
    }
    let text = review_banner_text(player)?;
    let was_reviewing =
        previous.is_some_and(|tree| tree.nodes.iter().any(|node| node.key == "review"));
    let slide_changed = previous.is_none_or(|tree| heading_key(tree) != heading_key(current));
    (!was_reviewing || slide_changed).then_some(text)
}

/// The notice text the first time it appears in the tree, so the learner hears
/// it once when the banner or `answerRequired` notice appears and not again on later frames.
fn notice_announcement(previous: Option<&AccessTree>, current: &AccessTree) -> Option<String> {
    for key in ["notice", "answer-required", "retry-refused"] {
        if let Some(node) = current.nodes.iter().find(|n| n.key == key)
            && !previous.is_some_and(|prev| prev.nodes.iter().any(|n| n.key == key))
            && !node.label.is_empty()
        {
            return Some(node.label.clone());
        }
    }
    None
}

fn heading_key(tree: &AccessTree) -> Option<&str> {
    tree.nodes
        .iter()
        .find(|n| n.role == AccessRole::Heading)
        .map(|n| n.key.as_str())
}

fn slide_announcement(current: &AccessTree, player: &Player<'_>) -> String {
    let Some((index, total)) = player.slide_number() else {
        return current.title.clone(); // it is not counted
    };
    fill(
        player.course().chrome_string("slideAnnouncement"),
        &[
            ("n", &index.to_string()),
            ("m", &total.to_string()),
            ("title", &current.title),
        ],
    )
}

fn newly_visible_layer(
    previous: &AccessTree,
    current: &AccessTree,
    player: &Player<'_>,
    skip_key: Option<&str>,
) -> Option<AnnouncementPiece> {
    let mut lines = Vec::new();
    let mut lang = None;
    let slide_id = player
        .current_slide()
        .map(|slide| slide.id.as_str())
        .unwrap_or_default();
    for layer_id in &player.state().visible_layers {
        let prefix = format!("layer:{slide_id}:{layer_id}:");
        let was_visible = previous.nodes.iter().any(|n| n.key.starts_with(&prefix));
        if was_visible {
            continue;
        }
        for node in &current.nodes {
            if node.key.starts_with(&prefix)
                && Some(node.key.as_str()) != skip_key
                && node.role == AccessRole::Text
                && !node.label.is_empty()
            {
                lines.push(node.label.clone());
                lang = lang.or_else(|| node.lang.clone());
            }
        }
    }
    (!lines.is_empty()).then(|| AnnouncementPiece {
        text: lines.join("\n"),
        lang,
    })
}

fn drag_announcement(
    previous: &AccessTree,
    current: &AccessTree,
    player: &Player<'_>,
) -> Option<String> {
    let course = player.course();
    let template = course.chrome_string("dragOnTarget");
    for node in &current.nodes {
        if !node.key.starts_with("drag:") {
            continue;
        }
        let before = previous.nodes.iter().find(|n| n.key == node.key);
        let now_pressed = node.pressed == Some(true);
        let was_pressed = before.and_then(|n| n.pressed) == Some(true);
        let (base, target) = split_on_label(&node.label, template);
        if now_pressed && !was_pressed {
            return Some(fill(course.chrome_string("pickedUp"), &[("item", base)]));
        }
        if now_pressed && was_pressed {
            let previous_target = before
                .map(|n| split_on_label(&n.label, template).1)
                .unwrap_or_default();
            if let Some(target) = target
                && previous_target != Some(target)
            {
                return Some(fill(
                    course.chrome_string("itemOver"),
                    &[("item", base), ("target", target)],
                ));
            }
        }
        if !now_pressed
            && was_pressed
            && let Some(target) = target
        {
            return Some(fill(
                course.chrome_string("itemDropped"),
                &[("item", base), ("target", target)],
            ));
        }
    }
    None
}

/// Split a drag label built from the `{label}, on {target}` template back into
/// its parts. A translated template may move the placeholders but not reorder
/// them, so the literal text between them is the separator.
fn split_on_label<'a>(label: &'a str, template: &str) -> (&'a str, Option<&'a str>) {
    let Some(label_at) = template.find("{label}") else {
        return (label, None);
    };
    let Some(after_label) = template.get(label_at.saturating_add(7)..) else {
        return (label, None);
    };
    let Some(target_at) = after_label.find("{target}") else {
        return (label, None);
    };
    let prefix = template.get(..label_at).unwrap_or_default();
    let middle = after_label.get(..target_at).unwrap_or_default();
    let suffix = after_label
        .get(target_at.saturating_add(8)..)
        .unwrap_or_default();
    let Some(rest) = label
        .strip_prefix(prefix)
        .and_then(|s| s.strip_suffix(suffix))
    else {
        return (label, None);
    };
    match rest.split_once(middle) {
        Some((base, target)) if !target.is_empty() => (base, Some(target)),
        _ => (label, None),
    }
}

fn is_question_control(target: &FocusTarget) -> bool {
    matches!(
        target,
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
}

/// Is this object non-interactive content on this frame?
fn content_object(slide: &Slide, list: &[FocusTarget], object: &Object) -> bool {
    if object.decorative
        || slide
            .question
            .as_ref()
            .and_then(|q| q.prompt_object.as_ref())
            == Some(&object.id)
        || is_choice_object(slide, &object.id)
        || slide.interactive_group_of_object(&object.id).is_some()
    {
        return false;
    }
    let target = FocusTarget::Object(object.id.clone());
    !list.contains(&target) && !list.contains(&FocusTarget::DragItem(object.id.clone()))
}

/// Whether `id` is the object that draws one of the slide's answer texts. It is read as
/// part of that answer, never on its own.
fn is_choice_object(slide: &Slide, id: &str) -> bool {
    slide
        .question
        .as_ref()
        .is_some_and(|q| q.choices.iter().any(|c| c.object.as_deref() == Some(id)))
}

fn content_node(
    player: &Player<'_>,
    slide: &Slide,
    items: &[DrawItem],
    object: &Object,
    key: String,
) -> Option<AccessNode> {
    if object.decorative
        || is_choice_object(slide, &object.id)
        || slide.interactive_group_of_object(&object.id).is_some()
    {
        return None;
    }
    if matches!(object.kind, ObjectKind::Audio { .. }) {
        if player
            .object_state(&object.id)
            .unwrap_or(object.start_state())
            == "hidden"
            || player.sample_object(&object.id).is_none()
        {
            return None;
        }
        let label = shown_description(player, object)
            .filter(|s| !s.trim().is_empty())
            .map(|s| player.display_text(s))?;
        return Some(AccessNode {
            key,
            role: AccessRole::Text,
            label,
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: None,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: None,
            rect: object_rect(player, object),
            screen: false,
            lang: None,
        });
    }
    let item = object_item(items, object).or_else(|| {
        slide
            .question
            .as_ref()
            .and_then(|q| q.hotspot_image.as_deref())
            .filter(|id| *id == object.id)
            .and_then(|id| hotspot_item(items, id))
    })?;
    let (role, label) = match &object.kind {
        ObjectKind::Text { .. } => {
            let text = item_text(item).unwrap_or_default();
            if text.is_empty() {
                return None;
            }
            (AccessRole::Text, text)
        }
        // A spotlight is a visual veil with no reading-order node.
        ObjectKind::Spotlight { .. } => return None,
        ObjectKind::Image { .. } | ObjectKind::Lottie { .. } | ObjectKind::Web { .. } => {
            let label = shown_description(player, object)
                .filter(|s| !s.is_empty())
                .map(|s| player.display_text(s))
                .or_else(|| {
                    item_alt(item)
                        .filter(|s| !s.is_empty())
                        .map(|s| player.display_text(&s))
                })
                .unwrap_or_default();
            (AccessRole::Image, label)
        }
        ObjectKind::Shape { .. } => {
            let text = shown_description(player, object)
                .map(|s| player.display_text(s))
                .or_else(|| item_text(item))
                .filter(|s| !s.is_empty());
            (AccessRole::Text, text?)
        }
        ObjectKind::Button { .. } => {
            let text = item_text(item)
                .filter(|s| !s.is_empty())
                .or_else(|| shown_description(player, object).map(|s| player.display_text(s)))
                .filter(|s| !s.is_empty());
            (AccessRole::Text, text?)
        }
        // A path is a shape in the reading order: its description is its only
        // name, and with none it is decorative like an unnamed shape.
        ObjectKind::Path { .. } | ObjectKind::Icon { .. } => {
            let text = shown_description(player, object)
                .map(|s| player.display_text(s))
                .filter(|s| !s.is_empty());
            (AccessRole::Text, text?)
        }
        ObjectKind::Table { .. } => {
            let label = shown_description(player, object)
                .filter(|text| !text.trim().is_empty())
                .map(|text| player.display_text(text))
                .or_else(|| (!object.name.trim().is_empty()).then(|| object.name.clone()))
                .unwrap_or_else(|| player.course().chrome_string("table").to_owned());
            (AccessRole::Table, label)
        }
        ObjectKind::TextEntry { .. } => {
            let label =
                input_node_label(player, object, player.course().chrome_string("textField"));
            (
                if matches!(
                    &object.kind,
                    ObjectKind::TextEntry {
                        multiline: true,
                        ..
                    }
                ) {
                    AccessRole::TextArea
                } else {
                    AccessRole::TextBox
                },
                label,
            )
        }
        ObjectKind::Slider { .. } | ObjectKind::Dial { .. } => (
            AccessRole::Slider,
            input_node_label(player, object, player.course().chrome_string("slider")),
        ),
        ObjectKind::Checkbox { .. } => (
            AccessRole::Checkbox,
            input_node_label(player, object, player.course().chrome_string("checkbox")),
        ),
        ObjectKind::RadioGroup { .. } => (
            AccessRole::RadioGroup,
            input_node_label(player, object, player.course().chrome_string("radioGroup")),
        ),
        ObjectKind::Timer { .. } => (
            AccessRole::Timer,
            input_node_label(player, object, player.course().chrome_string("timer")),
        ),
        ObjectKind::ProgressMeter { .. } => (
            AccessRole::ProgressBar,
            input_node_label(
                player,
                object,
                player.course().chrome_string("progressMeter"),
            ),
        ),
        // Non-interactive or disabled hotspots emit no reading-order node.
        ObjectKind::Hotspot { .. }
        | ObjectKind::Marker { .. }
        | ObjectKind::ScrollPanel { .. }
        | ObjectKind::Audio { .. }
        | ObjectKind::Chart { .. } => {
            return None;
        }
        ObjectKind::Video { .. } => {
            let label = shown_description(player, object)
                .filter(|s| !s.trim().is_empty())
                .map(|s| player.display_text(s))
                .unwrap_or_else(|| player.course().chrome_string("video").to_owned());
            (AccessRole::Image, label)
        }
    };
    let (value, options) = match &object.kind {
        ObjectKind::Timer { format, .. } => {
            let remaining = player.timer_remaining_ms(&object.id).unwrap_or(0);
            let seconds = coursecraft_course::timer_remaining_seconds(remaining);
            (
                Some(coursecraft_course::format_timer_text(remaining, *format)),
                vec![("seconds".to_owned(), seconds.to_string())],
            )
        }
        ObjectKind::ProgressMeter {
            variable, min, max, ..
        } => {
            let raw = player
                .variable(variable)
                .and_then(|value| match value {
                    Value::Number(number) => Some(*number),
                    _ => None,
                })
                .unwrap_or(*min);
            let now = if raw.is_finite() && min.is_finite() && max.is_finite() {
                raw.clamp(min.min(*max), min.max(*max))
            } else {
                *min
            };
            let percent = if max > min {
                ((now - min) / (max - min) * 100.0)
                    .round()
                    .clamp(0.0, 100.0)
            } else {
                0.0
            };
            (
                Some(format!("{percent:.0}%")),
                vec![
                    ("min".to_owned(), format_input_number(*min)),
                    ("max".to_owned(), format_input_number(*max)),
                    ("now".to_owned(), format_input_number(now)),
                ],
            )
        }
        // What was typed in a box that takes no more text.
        ObjectKind::TextEntry { variable, .. } => (
            player
                .reviewed_input_text(&object.id)
                .map(str::to_owned)
                .or_else(|| match player.variable(variable) {
                    Some(Value::Text(text)) => Some(text.clone()),
                    _ => None,
                }),
            Vec::new(),
        ),
        // A disabled radio group still lists its options, so a screen reader
        // finds them as disabled radios and not as an empty group.
        ObjectKind::RadioGroup { variable, options } => (
            match player.variable(variable) {
                Some(Value::Text(text)) => Some(text.clone()),
                _ => None,
            },
            options
                .iter()
                .map(|option| (option.value.clone(), player.display_text(&option.label)))
                .collect(),
        ),
        _ => (None, Vec::new()),
    };
    let mut label = label;
    append_extra_labels(player, items, object, &mut label);
    let hint = matches!(object.kind, ObjectKind::TextEntry { .. })
        .then(|| mark_value(player, item.mark))
        .flatten();
    Some(AccessNode {
        key,
        role,
        label,
        value,
        options,
        checked: None,
        pressed: None,
        expanded: None,
        hint,
        parent: None,
        labelled_by: None,
        described_by: None,
        radio_group: None,
        disabled: player.input_locked(&object.id),
        current: false,
        target: None,
        rect: item.rect,
        screen: false,
        lang: None,
    })
}

/// Emit a table node, then its rows and cells in reading order.
fn push_table_nodes(
    player: &Player<'_>,
    slide: &Slide,
    items: &[DrawItem],
    object: &Object,
    key: &str,
    nodes: &mut Vec<AccessNode>,
) {
    let ObjectKind::Table {
        columns,
        rows,
        header_row,
        ..
    } = &object.kind
    else {
        return;
    };
    let Some(item) = object_item(items, object) else {
        return;
    };
    let label = shown_description(player, object)
        .filter(|text| !text.trim().is_empty())
        .map(|text| player.display_text(text))
        .or_else(|| (!object.name.trim().is_empty()).then(|| object.name.clone()))
        .unwrap_or_else(|| player.course().chrome_string("table").to_owned());
    nodes.push(AccessNode {
        key: format!("{key}:table"),
        role: AccessRole::Table,
        label,
        value: None,
        options: Vec::new(),
        checked: None,
        pressed: None,
        expanded: None,
        hint: None,
        parent: None,
        labelled_by: None,
        described_by: None,
        radio_group: None,
        disabled: false,
        current: false,
        target: None,
        rect: item.rect,
        screen: false,
        lang: None,
    });
    let col_offsets = coursecraft_course::table_fraction_offsets(columns);
    let heights: Vec<f32> = rows.iter().map(|row| row.height).collect();
    let row_offsets = coursecraft_course::table_fraction_offsets(&heights);
    let owners = coursecraft_course::table_cell_owners(rows, columns.len());
    for (row_index, row) in rows.iter().enumerate() {
        nodes.push(AccessNode {
            key: format!("{key}:row:{row_index}"),
            role: AccessRole::Row,
            label: String::new(),
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: None,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: None,
            rect: row_rect(item.rect, &row_offsets, row_index),
            screen: false,
            lang: None,
        });
        for (column, cell) in row.cells.iter().enumerate() {
            let owner = owners
                .get(row_index)
                .and_then(|line| line.get(column))
                .copied()
                .flatten();
            if owner != Some((row_index, column)) {
                continue;
            }
            let text = if cell.runs.is_empty() {
                cell.text.clone()
            } else {
                cell.runs.iter().map(|run| run.text.as_str()).collect()
            };
            let role = if *header_row && row_index == 0 {
                AccessRole::ColumnHeader
            } else {
                AccessRole::Cell
            };
            nodes.push(AccessNode {
                key: format!("{key}:cell:{row_index}:{column}"),
                role,
                label: player.display_text(&text),
                value: None,
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: None,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: false,
                current: false,
                target: None,
                rect: cell_rect(
                    item.rect,
                    &col_offsets,
                    &row_offsets,
                    row_index,
                    column,
                    usize::from(cell.row_span.max(1)),
                    usize::from(cell.col_span.max(1)),
                ),
                screen: false,
                lang: None,
            });
        }
    }
    let _ = slide;
}

fn cell_rect(
    frame: Rect,
    columns: &[(f32, f32)],
    rows: &[(f32, f32)],
    row: usize,
    column: usize,
    row_span: usize,
    col_span: usize,
) -> Rect {
    let Some((left, _)) = columns.get(column) else {
        return frame;
    };
    let Some((top, _)) = rows.get(row) else {
        return frame;
    };
    // A merged cell covers its whole span, not just its anchor column or row.
    let last_column = column
        .saturating_add(col_span.max(1).saturating_sub(1))
        .min(columns.len().saturating_sub(1));
    let last_row = row
        .saturating_add(row_span.max(1).saturating_sub(1))
        .min(rows.len().saturating_sub(1));
    let right = columns.get(last_column).map_or(*left, |o| o.1);
    let bottom = rows.get(last_row).map_or(*top, |o| o.1);
    Rect::from_min_max(
        egui::pos2(
            frame.left() + left * frame.width(),
            frame.top() + top * frame.height(),
        ),
        egui::pos2(
            frame.left() + right * frame.width(),
            frame.top() + bottom * frame.height(),
        ),
    )
}

fn row_rect(frame: Rect, rows: &[(f32, f32)], row: usize) -> Rect {
    let Some((top, bottom)) = rows.get(row) else {
        return frame;
    };
    Rect::from_min_max(
        egui::pos2(frame.left(), frame.top() + top * frame.height()),
        egui::pos2(frame.right(), frame.top() + bottom * frame.height()),
    )
}

fn format_input_number(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_owned();
    }
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        let text = format!("{value:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

/// The accessible node for an input object. Options carry the slider's range as
/// `("min"|"max"|"now", value)` so the web layer can write `aria-value*`.
fn input_access_node(
    player: &Player<'_>,
    slide: &Slide,
    items: &[DrawItem],
    object: &Object,
    target: &FocusTarget,
) -> Option<AccessNode> {
    let item = object_item(items, object);
    let rect = item.map_or_else(|| object_rect(player, object), |i| i.rect);
    let mut node = AccessNode {
        key: format!("object:{}:{}", slide.id, object.id),
        role: AccessRole::Button,
        label: input_node_label(player, object, player.course().chrome_string("input")),
        value: None,
        options: Vec::new(),
        checked: None,
        pressed: None,
        expanded: None,
        hint: None,
        parent: None,
        labelled_by: None,
        described_by: None,
        radio_group: None,
        disabled: false,
        current: false,
        target: Some(target.clone()),
        rect,
        screen: false,
        lang: None,
    };
    append_extra_labels(player, items, object, &mut node.label);
    match &object.kind {
        ObjectKind::TextEntry {
            variable,
            multiline,
            ..
        } => {
            node.role = if *multiline {
                AccessRole::TextArea
            } else {
                AccessRole::TextBox
            };
            node.value = match (
                player.reviewed_input_text(&object.id),
                player.variable(variable),
            ) {
                (Some(submitted), _) => Some(submitted.to_owned()),
                (None, Some(Value::Text(text))) => Some(text.clone()),
                _ => Some(String::new()),
            };
            node.hint = item.and_then(|i| mark_value(player, i.mark));
        }
        ObjectKind::Slider {
            variable, min, max, ..
        }
        | ObjectKind::Dial {
            variable, min, max, ..
        } => {
            node.role = AccessRole::Slider;
            let now = match player.variable(variable) {
                Some(Value::Number(number)) => *number,
                _ => *min,
            };
            node.value = Some(format_input_number(now));
            node.options = vec![
                ("min".to_owned(), format_input_number(*min)),
                ("max".to_owned(), format_input_number(*max)),
                ("now".to_owned(), format_input_number(now)),
            ];
        }
        ObjectKind::Checkbox { variable, .. } => {
            node.role = AccessRole::Checkbox;
            node.checked = Some(matches!(player.variable(variable), Some(Value::Bool(true))));
        }
        ObjectKind::RadioGroup { variable, options } => {
            node.role = AccessRole::RadioGroup;
            node.options = options
                .iter()
                .map(|option| (option.value.clone(), player.display_text(&option.label)))
                .collect();
            node.value = match player.variable(variable) {
                Some(Value::Text(text)) => Some(text.clone()),
                _ => None,
            };
        }
        _ => return None,
    }
    Some(node)
}

/// The card text an open marker exposes: its title, then its body.
fn marker_card_text(object: &Object) -> Option<String> {
    let ObjectKind::Marker {
        title, body, runs, ..
    } = &object.kind
    else {
        return None;
    };
    let body = if runs.is_empty() {
        body.clone()
    } else {
        runs.iter().map(|run| run.text.as_str()).collect()
    };
    let mut lines = Vec::new();
    if !title.trim().is_empty() {
        lines.push(title.clone());
    }
    if !body.trim().is_empty() {
        lines.push(body);
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn push_marker_card(
    player: &Player<'_>,
    slide: &Slide,
    items: &[DrawItem],
    object: &Object,
    nodes: &mut Vec<AccessNode>,
) {
    if player.marker_open() != Some(object.id.as_str()) {
        return;
    }
    let Some(text) = marker_card_text(object) else {
        return;
    };
    let item = object_item(items, object);
    if item.is_some_and(|item| crate::paint::marker_dot_bounds(item).is_none()) {
        return;
    }
    let card_rect = item.and_then(DrawItem::marker_card_rect);
    let key = format!("marker-card:{}:{}", slide.id, object.id);
    if nodes.iter().any(|node| node.key == key) {
        return;
    }
    nodes.push(AccessNode {
        key,
        role: AccessRole::Text,
        label: player.display_text(&text),
        value: None,
        options: Vec::new(),
        checked: None,
        pressed: None,
        expanded: None,
        hint: None,
        parent: None,
        labelled_by: None,
        described_by: None,
        radio_group: None,
        disabled: false,
        current: false,
        target: None,
        rect: card_rect.unwrap_or_else(|| object_rect(player, object)),
        screen: false,
        lang: None,
    });
}

fn target_node(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    target: &FocusTarget,
) -> Option<AccessNode> {
    let mut node = live_target_node(player, frame, items, slide, target)?;
    // An answer that is final can be read, not changed.
    let final_option = matches!(target, FocusTarget::Object(id)
        if player.final_options().iter().any(|option| option == id));
    if final_option || (is_question_control(target) && player.question_locked()) {
        node.disabled = true;
        node.hint = None;
    }
    Some(node)
}

#[allow(clippy::cognitive_complexity)]
fn live_target_node(
    player: &Player<'_>,
    frame: &PlayerFrame,
    items: &[DrawItem],
    slide: &Slide,
    target: &FocusTarget,
) -> Option<AccessNode> {
    match target {
        FocusTarget::Link {
            object,
            index,
            link,
        } => {
            let item = slide
                .object(object)
                .and_then(|(obj, _)| object_item(items, obj));
            let rect = if let Some(item) = item {
                crate::compose::link_group_bounds(item, *index).unwrap_or(item.rect)
            } else {
                slide
                    .object(object)
                    .map(|(obj, _)| object_rect(player, obj))
                    .or_else(|| {
                        slide
                            .interactive_group(object)
                            .and_then(|_| interactive_group_rect(player, items, slide, object))
                    })?
            };
            Some(AccessNode {
                key: format!("link:{}:{}:{}", slide.id, object, index),
                role: AccessRole::Link,
                label: link_label(player, link),
                value: None,
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: None,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: false,
                current: false,
                target: Some(target.clone()),
                rect,
                screen: false,
                lang: None,
            })
        }
        FocusTarget::Object(id) => {
            if let Some((group, _)) = slide.interactive_group(id) {
                let has_selected = slide
                    .group_members(&group.id)
                    .into_iter()
                    .any(|member| member.states.iter().any(|s| s.name == "selected"));
                let checked = has_selected.then(|| {
                    player
                        .object_state(&group.id)
                        .unwrap_or_else(|| slide.group_start_state(group))
                        == "selected"
                });
                return Some(AccessNode {
                    key: format!("group:{}:{}", slide.id, group.id),
                    role: AccessRole::Button,
                    label: interactive_group_label(player, slide, group),
                    value: None,
                    options: Vec::new(),
                    checked,
                    pressed: None,
                    expanded: None,
                    hint: None,
                    parent: None,
                    labelled_by: None,
                    described_by: None,
                    radio_group: None,
                    disabled: false,
                    current: false,
                    target: Some(FocusTarget::Object(group.id.clone())),
                    rect: interactive_group_rect(player, items, slide, &group.id)
                        .unwrap_or(Rect::NOTHING),
                    screen: false,
                    lang: None,
                });
            }
            let (object, _) = slide.object(id)?;
            if object.kind.input_kind().is_some() {
                return input_access_node(player, slide, items, object, target);
            }
            if matches!(object.kind, ObjectKind::Marker { .. }) {
                let mut label = shown_description(player, object)
                    .filter(|text| !text.trim().is_empty())
                    .map(|text| player.display_text(text))
                    .or_else(|| object_label(player, slide, id).filter(|label| !label.is_empty()))
                    .unwrap_or_else(|| player.course().chrome_string("marker").to_owned());
                append_extra_labels(player, items, object, &mut label);
                let item = object_item(items, object);
                return Some(AccessNode {
                    key: format!("object:{}:{}", slide.id, object.id),
                    role: AccessRole::Button,
                    label,
                    value: None,
                    options: Vec::new(),
                    checked: None,
                    pressed: None,
                    expanded: Some(player.marker_open() == Some(object.id.as_str())),
                    hint: None,
                    parent: None,
                    labelled_by: None,
                    described_by: None,
                    radio_group: None,
                    disabled: false,
                    current: false,
                    target: Some(target.clone()),
                    rect: item.map_or_else(|| object_rect(player, object), |i| i.rect),
                    screen: false,
                    lang: None,
                });
            }
            let item = object_item(items, object);
            let mut label = item
                .and_then(item_text)
                .filter(|s| !s.is_empty())
                .or_else(|| shown_state_description(player, object))
                .or_else(|| {
                    item.and_then(item_alt)
                        .filter(|s| !s.is_empty())
                        .map(|s| player.display_text(&s))
                })
                .or_else(|| {
                    shown_description(player, object)
                        .filter(|s| !s.is_empty())
                        .map(|s| player.display_text(s))
                })
                .or_else(|| (!object.name.is_empty()).then(|| player.display_text(&object.name)))
                .unwrap_or_else(|| object_role_word(player.course(), &object.kind).to_owned());
            append_extra_labels(player, items, object, &mut label);
            let checked = object
                .states
                .iter()
                .any(|s| s.name == "selected")
                .then(|| player.object_state(id).unwrap_or(object.start_state()) == "selected");
            let drag = frame.focus().drag_visual();
            let held = drag.as_ref().is_some_and(|d| &d.item == id);
            let target_id = if object.drag.is_some() {
                if held {
                    drag.as_ref().and_then(|drag| drag.target.clone())
                } else {
                    player.dropped_target(id)
                }
            } else {
                None
            };
            if let Some(target) = target_id
                && let Some(target_label) = object_label(player, slide, &target)
            {
                label = fill(
                    player.course().chrome_string("dragOnTarget"),
                    &[("label", &label), ("target", &target_label)],
                );
            }
            let retry_unavailable = player.retry_unavailable(id);
            let hint = if object.drag.is_some() {
                Some(player.course().chrome_string("dragHint").to_owned())
            } else if retry_unavailable {
                Some(
                    player
                        .course()
                        .chrome_string(refused_retry(player))
                        .to_owned(),
                )
            } else {
                None
            };
            Some(AccessNode {
                key: if object.drag.is_some() {
                    format!("drag:{}:{}", slide.id, object.id)
                } else if matches!(object.kind, ObjectKind::ScrollPanel { .. })
                    || object.scrolls_text()
                {
                    format!("scroll:{}:{}", slide.id, object.id)
                } else {
                    format!("object:{}:{}", slide.id, object.id)
                },
                // Text that only scrolls is read as text, and takes the focus for its keys.
                role: if object.scrolls_text() && !player.listens_for_pointer(id) {
                    AccessRole::Text
                } else {
                    AccessRole::Button
                },
                label,
                value: None,
                options: Vec::new(),
                checked,
                pressed: if object.drag.is_some() {
                    Some(held)
                } else {
                    None
                },
                expanded: None,
                hint,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: retry_unavailable,
                current: false,
                target: Some(target.clone()),
                rect: item.map_or_else(|| object_rect(player, object), |i| i.rect),
                screen: false,
                lang: None,
            })
        }
        FocusTarget::Choice(id) => {
            let question = slide.question.as_ref()?;
            let choice = question.choices.iter().find(|c| &c.id == id)?;
            let role = if question.kind == QuestionKind::MultipleResponse {
                AccessRole::Checkbox
            } else {
                AccessRole::Radio
            };
            let item = items.iter().rev().find(|item| match &item.hit {
                Hit::Choice(hit) | Hit::QuestionChrome(hit) => hit == id,
                _ => false,
            });
            let mark = item.and_then(|item| match &item.visual {
                Visual::ChoiceRow { mark, .. } => *mark,
                _ => None,
            });
            Some(AccessNode {
                key: format!("choice:{}:{}", slide.id, choice.id),
                role,
                label: choice_label(player, items, choice),
                value: mark_value(player, mark),
                options: Vec::new(),
                checked: Some(player.state().selected.contains(&choice.id)),
                pressed: None,
                expanded: None,
                hint: None,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: player.question_locked(),
                current: false,
                target: Some(target.clone()),
                rect: item.map_or(Rect::NOTHING, |i| i.rect),
                screen: false,
                lang: None,
            })
        }
        FocusTarget::SequenceMove { choice, up } => {
            let question = slide.question.as_ref()?;
            let order = sequence_order(player, question);
            let index = order.iter().position(|id| id == choice)?;
            let text = question
                .choices
                .iter()
                .find(|c| &c.id == choice)
                .map(|c| player.display_text(&c.text))
                .unwrap_or_else(|| player.course().chrome_string("item").to_owned());
            let direction = if *up {
                player.course().chrome_string("directionUp")
            } else {
                player.course().chrome_string("directionDown")
            };
            let to = if *up {
                index.checked_sub(1)?
            } else {
                index.checked_add(1).filter(|i| *i < order.len())?
            };
            let item = items.iter().rev().find(|item| match &item.hit {
                Hit::SequenceMove {
                    choice: hit_choice,
                    to: hit_to,
                } => hit_choice == choice && *hit_to == to,
                Hit::QuestionChrome(id) => id == choice && matches!(item.visual, Visual::SequenceButton {up: direction, enabled:true,..} if direction == *up),
                _ => false,
            });
            Some(AccessNode {
                key: format!(
                    "sequence:{}:{}:{}",
                    slide.id,
                    choice,
                    if *up { "up" } else { "down" }
                ),
                role: AccessRole::Button,
                label: fill(
                    player.course().chrome_string("sequenceMove"),
                    &[
                        ("text", &text),
                        ("direction", direction),
                        ("n", &index.saturating_add(1).to_string()),
                        ("m", &order.len().to_string()),
                    ],
                ),
                value: None,
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: None,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: player.question_locked(),
                current: false,
                target: Some(target.clone()),
                rect: item.map_or(Rect::NOTHING, |i| i.rect),
                screen: false,
                lang: None,
            })
        }
        FocusTarget::FillIn => {
            let question = slide.question.as_ref()?;
            let item = items.iter().find(|item| match &item.hit {
                Hit::QuestionChrome(id) => id == "fill-in",
                _ => false,
            });
            let mark = item.and_then(|item| match &item.visual {
                Visual::FillIn { mark, .. } => *mark,
                _ => None,
            });
            Some(AccessNode {
                key: if question.asks_how_many() {
                    format!("{COUNT_KEY}{}", slide.id)
                } else {
                    format!("fill-in:{}", slide.id)
                },
                role: if question.kind == QuestionKind::Essay {
                    AccessRole::TextArea
                } else {
                    AccessRole::TextBox
                },
                label: displayed_prompt(player, slide, question),
                // The mark is a description: the answer stays the value.
                value: Some(player.text_entry().to_owned()),
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: mark_value(player, mark).or_else(|| {
                    question
                        .asks_how_many()
                        .then(|| player.course().chrome_string("countHint").to_owned())
                }),
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: false,
                current: false,
                target: Some(target.clone()),
                rect: item.map_or(Rect::NOTHING, |i| i.rect),
                screen: false,
                lang: None,
            })
        }
        FocusTarget::CountStep { up } => {
            let field = crate::focus::fill_in_rect(items)?;
            let rect = crate::count_field::button_rect(field, *up)?;
            let end = crate::count_field::step(player.text_entry(), *up).is_none();
            Some(AccessNode {
                key: format!(
                    "count-step:{}:{}",
                    slide.id,
                    if *up { "more" } else { "fewer" }
                ),
                role: AccessRole::Button,
                label: player
                    .course()
                    .chrome_string(if *up { "countMore" } else { "countFewer" })
                    .to_owned(),
                value: None,
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: None,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: player.question_locked() || end,
                current: false,
                target: Some(target.clone()),
                rect,
                screen: false,
                lang: None,
            })
        }
        FocusTarget::MatchRow(left) => {
            let question = slide.question.as_ref()?;
            let rows = question.list_rows();
            let pair = rows.iter().find(|p| &p.id == left)?;
            let mut options = vec![(
                String::new(),
                player
                    .course()
                    .chrome_string("choosePlaceholder")
                    .to_owned(),
            )];
            for option in player.matching_options() {
                let label = rows
                    .iter()
                    .find(|p| p.id == option)
                    .map(|p| player.display_text(&p.right))
                    .unwrap_or_default();
                options.push((option, label));
            }
            let item = items.iter().find(|item| match &item.hit {
                Hit::QuestionChrome(id) => id == left,
                _ => false,
            });
            let mark = item.and_then(|item| match &item.visual {
                Visual::MatchRow { mark, .. } => *mark,
                _ => None,
            });
            Some(AccessNode {
                key: format!("match:{}:{}", slide.id, pair.id),
                role: AccessRole::Select,
                label: player.display_text(&pair.left),
                value: Some(player.match_for(left).unwrap_or_default().to_owned()),
                options,
                checked: None,
                pressed: None,
                expanded: None,
                hint: mark_value(player, mark),
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: player.question_locked() && !player.is_reviewing(),
                current: false,
                target: Some(target.clone()),
                rect: item.map_or(Rect::NOTHING, |i| i.rect),
                screen: false,
                lang: None,
            })
        }
        FocusTarget::WordBankBlank(blank) => {
            let question = slide.question.as_ref()?;
            let item = items.iter().find(|item| match &item.visual {
                Visual::WordBankBlank {
                    blank: hit_blank, ..
                } => *hit_blank == *blank,
                _ => false,
            });
            let filled = item.and_then(|item| match &item.visual {
                Visual::WordBankBlank { word, .. } => word.clone(),
                _ => None,
            });
            let mark = item.and_then(|item| match &item.visual {
                Visual::WordBankBlank { mark, .. } => *mark,
                _ => None,
            });
            let label = match &filled {
                Some(word) => fill(
                    player.course().chrome_string("wordBankBlankContains"),
                    &[("n", &blank.saturating_add(1).to_string()), ("word", word)],
                ),
                None => fill(
                    player.course().chrome_string("wordBankBlankEmpty"),
                    &[("n", &blank.saturating_add(1).to_string())],
                ),
            };
            let _ = question;
            Some(AccessNode {
                key: format!("word-bank-blank:{}:{blank}", slide.id),
                role: AccessRole::Button,
                label,
                value: Some(filled.clone().unwrap_or_default()),
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: mark_value(player, mark),
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: false,
                current: false,
                target: Some(target.clone()),
                rect: item.map_or(Rect::NOTHING, |i| i.rect),
                screen: false,
                lang: None,
            })
        }
        FocusTarget::WordBankWord(bank) => {
            let question = slide.question.as_ref()?;
            let item = items.iter().find(|item| match &item.visual {
                Visual::WordBankWord { bank: hit_bank, .. } => *hit_bank == *bank,
                _ => false,
            });
            let word = item
                .and_then(|item| match &item.visual {
                    Visual::WordBankWord { word, .. } => Some(word.clone()),
                    _ => None,
                })
                .or_else(|| question.word_bank_words().get(*bank).cloned())
                .unwrap_or_default();
            Some(AccessNode {
                key: format!("word-bank-word:{}:{bank}", slide.id),
                role: AccessRole::Button,
                label: player.display_text(&word),
                value: None,
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: None,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: false,
                current: false,
                target: Some(target.clone()),
                rect: item.map_or(Rect::NOTHING, |i| i.rect),
                screen: false,
                lang: None,
            })
        }
        FocusTarget::VideoControl { object, control } => {
            let course = player.course();
            let bar = frame.video_bars().iter().find(|b| b.object == *object);
            let rect = bar
                .and_then(|b| b.control_rect(*control))
                .unwrap_or(Rect::NOTHING);
            match control {
                VideoControlKind::PlayPause => {
                    let playing =
                        bar.map_or_else(|| player.is_media_playing(object), |b| b.playing);
                    Some(AccessNode {
                        key: format!("vidctrl:{object}:play"),
                        role: AccessRole::Button,
                        label: course
                            .chrome_string(if playing { "videoPause" } else { "videoPlay" })
                            .to_owned(),
                        value: None,
                        options: Vec::new(),
                        checked: None,
                        pressed: None,
                        expanded: None,
                        hint: None,
                        parent: None,
                        labelled_by: None,
                        described_by: None,
                        radio_group: None,
                        disabled: false,
                        current: false,
                        target: Some(target.clone()),
                        rect,
                        screen: true,
                        lang: None,
                    })
                }
                VideoControlKind::Seek => {
                    let elapsed = bar.map_or(0, |b| b.elapsed_ms);
                    let dur = bar.and_then(|b| b.duration_ms).unwrap_or(0);
                    let time_text = bar.map_or_else(|| "0:00".to_owned(), |b| b.time_text.clone());
                    Some(AccessNode {
                        key: format!("vidctrl:{object}:seek"),
                        role: AccessRole::Slider,
                        label: course.chrome_string("videoPosition").to_owned(),
                        value: Some(time_text),
                        options: vec![
                            ("min".to_owned(), "0".to_owned()),
                            ("max".to_owned(), dur.to_string()),
                            ("now".to_owned(), elapsed.to_string()),
                        ],
                        checked: None,
                        pressed: None,
                        expanded: None,
                        hint: None,
                        parent: None,
                        labelled_by: None,
                        described_by: None,
                        radio_group: None,
                        disabled: false,
                        current: false,
                        target: Some(target.clone()),
                        rect,
                        screen: true,
                        lang: None,
                    })
                }
                VideoControlKind::Mute => {
                    let muted = bar.map_or_else(|| player.is_video_muted(object), |b| b.muted);
                    Some(AccessNode {
                        key: format!("vidctrl:{object}:mute"),
                        role: AccessRole::Button,
                        label: course
                            .chrome_string(if muted { "videoUnmute" } else { "videoMute" })
                            .to_owned(),
                        value: None,
                        options: Vec::new(),
                        checked: None,
                        pressed: Some(muted),
                        expanded: None,
                        hint: None,
                        parent: None,
                        labelled_by: None,
                        described_by: None,
                        radio_group: None,
                        disabled: false,
                        current: false,
                        target: Some(target.clone()),
                        rect,
                        screen: true,
                        lang: None,
                    })
                }
            }
        }
        FocusTarget::Hotspot => {
            let question = slide.question.as_ref()?;
            let item = question
                .hotspot_image
                .as_deref()
                .and_then(|id| hotspot_item(items, id));
            Some(AccessNode {
                key: format!("hotspot:{}", slide.id),
                role: AccessRole::Slider,
                label: player.course().chrome_string("placeMarker").to_owned(),
                value: Some(fill(
                    player.course().chrome_string("markersPlaced"),
                    &[("n", &player.state().hotspot_markers.len().to_string())],
                )),
                options: Vec::new(),
                checked: None,
                pressed: None,
                expanded: None,
                hint: Some(player.course().chrome_string("placeMarkerHint").to_owned()),
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: false,
                current: false,
                target: Some(target.clone()),
                rect: item.map_or(Rect::NOTHING, |i| i.rect),
                screen: false,
                lang: None,
            })
        }
        FocusTarget::HotspotChoice(region_id) => {
            let question = slide.question.as_ref()?;
            let region = question.regions.iter().find(|r| r.id == *region_id)?;
            let item = question
                .hotspot_image
                .as_deref()
                .and_then(|id| hotspot_item(items, id));
            let marked = player
                .state()
                .hotspot_markers
                .iter()
                .any(|(x, y)| region.contains_point(*x, *y));
            let mark = if player.is_reviewing() && player.state().answers.contains_key(&slide.id) {
                if region.correct && marked {
                    Some(ReviewMark::Correct)
                } else if !region.correct && marked {
                    Some(ReviewMark::Incorrect)
                } else if region.correct && !marked && player.review_shows_correct() {
                    Some(ReviewMark::MissedCorrect)
                } else {
                    None
                }
            } else {
                None
            };
            let single = question.markers <= 1;
            Some(AccessNode {
                key: format!("hotspot-choice:{}:{}", slide.id, region.id),
                role: if single {
                    AccessRole::Radio
                } else {
                    AccessRole::Checkbox
                },
                label: player.display_text(&region.label),
                value: mark_value(player, mark),
                options: Vec::new(),
                checked: Some(marked),
                pressed: None,
                expanded: None,
                hint: None,
                parent: Some(format!("choice-group:{}", slide.id)),
                labelled_by: None,
                described_by: None,
                radio_group: single.then(|| format!("choice:{}", slide.id)),
                disabled: false,
                current: false,
                target: Some(target.clone()),
                rect: item.map_or(Rect::NOTHING, |i| i.rect),
                screen: false,
                lang: None,
            })
        }
        FocusTarget::DragItem(id) => {
            let (object, _) = slide.object(id)?;
            let item = object_item(items, object);
            let mut label = item
                .and_then(item_text)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    shown_description(player, object)
                        .filter(|s| !s.is_empty())
                        .map(|s| player.display_text(s))
                })
                .or_else(|| (!object.name.is_empty()).then(|| player.display_text(&object.name)))
                .unwrap_or_else(|| object_role_word(player.course(), &object.kind).to_owned());
            append_extra_labels(player, items, object, &mut label);
            let drag = frame.focus().drag_visual();
            let held = drag.as_ref().is_some_and(|drag| &drag.item == id);
            let target_id = if held {
                drag.as_ref().and_then(|drag| drag.target.as_deref())
            } else {
                player.state().drops.get(id).map(String::as_str)
            };
            if let Some(target) = target_id
                && let Some(target_label) = object_label(player, slide, target)
            {
                label = fill(
                    player.course().chrome_string("dragOnTarget"),
                    &[("label", &label), ("target", &target_label)],
                );
            }
            let mark = item.and_then(|item| item.mark);
            Some(AccessNode {
                key: format!("drag:{}:{}", slide.id, object.id),
                role: AccessRole::Button,
                label,
                value: mark_value(player, mark),
                options: Vec::new(),
                checked: None,
                pressed: Some(held),
                expanded: None,
                hint: Some(player.course().chrome_string("dragHint").to_owned()),
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled: false,
                current: false,
                target: Some(target.clone()),
                rect: item.map_or_else(|| object_rect(player, object), |i| i.rect),
                screen: false,
                lang: None,
            })
        }
        FocusTarget::DialogLayer(_) => None,
        FocusTarget::Chrome(button) => {
            let course = player.course();
            let mut options = Vec::new();
            let mut disabled = false;
            let mut current = false;
            let (label, rect, role, value, pressed, hint) = match button {
                ChromeButton::DismissNotice => (
                    course.chrome_string("dismissNotice").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.notice_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::ExitReview => (
                    course.chrome_string("exitReview").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.review_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::PlayPause => {
                    let label = if crate::chrome::at_slide_end(player) || player.player_paused() {
                        course.chrome_string("play")
                    } else {
                        course.chrome_string("pause")
                    };
                    (
                        label.to_owned(),
                        frame.chrome_rect(button).unwrap_or(Rect::NOTHING),
                        AccessRole::Button,
                        None,
                        None,
                        None,
                    )
                }
                ChromeButton::Replay => (
                    course.chrome_string("replaySlide").to_owned(),
                    frame.chrome_rect(button).unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::Seek => {
                    let info = player.seek_info();
                    options = vec![
                        ("min".to_owned(), "0".to_owned()),
                        ("max".to_owned(), info.duration_ms.to_string()),
                        ("now".to_owned(), info.elapsed_ms.to_string()),
                    ];
                    (
                        course.chrome_string("slidePosition").to_owned(),
                        frame.chrome_rect(button).unwrap_or(Rect::NOTHING),
                        AccessRole::Slider,
                        Some(format!(
                            "{} / {}",
                            crate::chrome::format_ms(info.elapsed_ms),
                            crate::chrome::format_ms(info.duration_ms)
                        )),
                        None,
                        None,
                    )
                }
                ChromeButton::Mute => {
                    let muted = frame.volume() <= 0.0;
                    (
                        if muted {
                            course.chrome_string("unmute").to_owned()
                        } else {
                            course.chrome_string("mute").to_owned()
                        },
                        frame.chrome_rect(button).unwrap_or(Rect::NOTHING),
                        AccessRole::Button,
                        None,
                        Some(muted),
                        None,
                    )
                }
                ChromeButton::Volume => {
                    let now = ((frame.volume() * 100.0).round() as i32).clamp(0, 100);
                    options = vec![
                        ("min".to_owned(), "0".to_owned()),
                        ("max".to_owned(), "100".to_owned()),
                        ("now".to_owned(), now.to_string()),
                    ];
                    (
                        course.chrome_string("volume").to_owned(),
                        frame.chrome_rect(button).unwrap_or(Rect::NOTHING),
                        AccessRole::Slider,
                        Some(format!("{now}%")),
                        None,
                        None,
                    )
                }
                ChromeButton::Captions => (
                    course.chrome_string("captions").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    Some(frame.captions_on()),
                    None,
                ),
                ChromeButton::CaptionStyle => (
                    course.chrome_string("captionStyle").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    Some({
                        let prefs = frame.caption_prefs();
                        let mut chosen = format!(
                            "{}, {}",
                            course.chrome_string(prefs.size.label_key()),
                            course.chrome_string(prefs.background.label_key()),
                        );
                        if let Some(language) = frame.caption_language_name() {
                            chosen.push_str(", ");
                            chosen.push_str(language);
                        }
                        chosen
                    }),
                    None,
                    None,
                ),
                ChromeButton::CaptionRow(row) => {
                    let (name, header, selected) = frame.caption_menu_row(course, *row)?;
                    (
                        name.to_owned(),
                        frame
                            .chrome_rect(button)
                            .or_else(|| frame.strip_rect())
                            .unwrap_or(Rect::NOTHING),
                        AccessRole::Button,
                        None,
                        Some(selected),
                        Some(header.to_owned()),
                    )
                }
                ChromeButton::Language => (
                    course.chrome_string("courseLanguage").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    Some(frame.languages.shown_name().to_owned()),
                    None,
                    None,
                ),
                ChromeButton::LanguageRow(row) => (
                    frame.languages.choices.get(*row)?.name.clone(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    Some(*row == frame.languages.current),
                    None,
                ),
                ChromeButton::Outline => (
                    course.chrome_string("courseOutline").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::Previous => (
                    course.chrome_string("previousSlide").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::Next => {
                    disabled = !player.can_next();
                    let (value, hint) = if disabled {
                        let tooltip_key = match player.next_locked_reason() {
                            Some(coursecraft_logic::NextLockedReason::VideosWatched) => {
                                "nextLockedVideosTooltip"
                            }
                            _ => "nextLockedTooltip",
                        };
                        (None, Some(course.chrome_string(tooltip_key).to_owned()))
                    } else {
                        (None, None)
                    };
                    (
                        course.chrome_string("nextSlide").to_owned(),
                        frame
                            .chrome_rect(button)
                            .or_else(|| frame.strip_rect())
                            .unwrap_or(Rect::NOTHING),
                        AccessRole::Button,
                        value,
                        None,
                        hint,
                    )
                }
                ChromeButton::Submit => {
                    disabled = !player.can_submit();
                    (
                        course.chrome_string("submit").to_owned(),
                        frame
                            .chrome_rect(button)
                            .or_else(|| frame.strip_rect())
                            .unwrap_or(Rect::NOTHING),
                        AccessRole::Button,
                        None,
                        None,
                        None,
                    )
                }
                ChromeButton::Speed => (
                    course.chrome_string("playbackSpeed").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    Some(coursecraft_course::fill(
                        course.chrome_string("speedValue"),
                        &[("n", &format!("{}", player.speed()))],
                    )),
                    None,
                    None,
                ),
                ChromeButton::Fullscreen => (
                    course.chrome_string("fullScreen").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    Some(frame.fullscreen),
                    None,
                ),
                ChromeButton::DrawerClose => (
                    course.chrome_string("closeOutline").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.drawer_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::StartOver => (
                    course.chrome_string("startOver").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.drawer_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::DrawerRow(slide_id) => {
                    let label = player
                        .play_order()
                        .iter()
                        .find(|s| &s.id == slide_id)
                        .map(|s| player.display_text(&s.title))
                        .unwrap_or_else(|| course.chrome_string("slide").to_owned());
                    let rect = frame
                        .chrome_rect(button)
                        .or_else(|| frame.drawer_rect())
                        .unwrap_or(Rect::NOTHING);
                    let is_current = player.current_slide().is_some_and(|s| &s.id == slide_id);
                    let locked = !is_current && !player.can_go_to(slide_id);
                    current = is_current;
                    disabled = locked;
                    (label, rect, AccessRole::Button, None, None, None)
                }
                ChromeButton::MenuRow(key) => {
                    let rows = player.menu_rows()?;
                    let row = rows.iter().find(|row| row.key == *key)?;
                    return Some(menu::row_node(player, frame, row));
                }
                ChromeButton::MenuSearch => (
                    course.chrome_string("menuSearch").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.drawer_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::TextBox,
                    Some(frame.focus().drawer_view().menu_query.clone()),
                    None,
                    None,
                ),
                ChromeButton::BarTab(tab) => (
                    course.chrome_string(tab.label_key()).to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::Custom(id) => (
                    course
                        .player
                        .buttons
                        .iter()
                        .find(|own| &own.id == id)
                        .map(|own| player.display_text(&own.label))
                        .unwrap_or_default(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::MoreButtons => (
                    course.chrome_string("moreButtons").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::DrawerTab(tab) => (
                    course.chrome_string(tab.label_key()).to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.drawer_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Tab,
                    None,
                    Some(frame.focus().drawer_view().effective_tab(course) == *tab),
                    None,
                ),
                ChromeButton::ResourceRow(id) => (
                    course.resources.iter().find(|r| &r.id == id).map_or_else(
                        || course.chrome_string("link").to_owned(),
                        |r| r.title.clone(),
                    ),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.drawer_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Link,
                    None,
                    None,
                    None,
                ),
                ChromeButton::GlossarySearch => (
                    course.chrome_string("glossarySearch").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.drawer_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::TextBox,
                    Some(frame.focus().drawer_view().query.clone()),
                    None,
                    None,
                ),
                ChromeButton::GlossaryTerm(id) => {
                    let entry = course.glossary.iter().find(|g| &g.id == id);
                    let open = frame.focus().drawer_view().selected.as_deref() == Some(id.as_str());
                    (
                        entry.map_or_else(
                            || course.chrome_string("item").to_owned(),
                            |g| g.term.clone(),
                        ),
                        frame
                            .chrome_rect(button)
                            .or_else(|| frame.drawer_rect())
                            .unwrap_or(Rect::NOTHING),
                        AccessRole::ListItem,
                        open.then(|| entry.map(|g| g.definition.clone())).flatten(),
                        None,
                        None,
                    )
                }
                ChromeButton::TranscriptText => (
                    player
                        .current_slide()
                        .map(|slide| slide.notes.clone())
                        .filter(|notes| !notes.trim().is_empty())
                        .unwrap_or_else(|| course.chrome_string("transcriptEmpty").to_owned()),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.drawer_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Text,
                    None,
                    None,
                    None,
                ),
                ChromeButton::CloseZoom => (
                    course.chrome_string("closeZoom").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.zoom_close_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::KeepGoing | ChromeButton::ConfirmRestart => (
                    course
                        .chrome_string(if *button == ChromeButton::KeepGoing {
                            "restartKeepGoing"
                        } else {
                            "startOver"
                        })
                        .to_owned(),
                    frame.chrome_rect(button).unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::CloseVideoWindow => (
                    course.chrome_string("closeVideoWindow").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.video_window_close_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::Settings => (
                    course.chrome_string("learnerSettings").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.strip_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
                ChromeButton::Setting(setting) => {
                    let (value, pressed, hint) = setting_state(player, frame, *setting);
                    (
                        course.chrome_string(setting.label_key()).to_owned(),
                        frame
                            .chrome_rect(button)
                            .or_else(|| frame.strip_rect())
                            .unwrap_or(Rect::NOTHING),
                        AccessRole::Button,
                        value,
                        pressed,
                        hint,
                    )
                }
                ChromeButton::CloseLightbox => (
                    course.chrome_string("closeLightbox").to_owned(),
                    frame
                        .chrome_rect(button)
                        .or_else(|| frame.lightbox_close_rect())
                        .unwrap_or(Rect::NOTHING),
                    AccessRole::Button,
                    None,
                    None,
                    None,
                ),
            };
            Some(AccessNode {
                key: format!("chrome:{}", chrome_key(button)),
                role,
                label,
                value,
                options,
                checked: None,
                pressed,
                expanded: match button {
                    ChromeButton::CaptionStyle => Some(frame.caption_menu_open()),
                    ChromeButton::Language => Some(frame.languages.is_open()),
                    ChromeButton::MoreButtons => Some(frame.more_buttons_open()),
                    ChromeButton::Settings => Some(frame.settings_open()),
                    ChromeButton::Setting(LearnerSetting::Shortcuts) => {
                        Some(frame.shortcuts_open())
                    }
                    ChromeButton::BarTab(tab) => Some(
                        frame.drawer_open()
                            && frame.focus().drawer_view().effective_tab(course) == *tab,
                    ),
                    _ => None,
                },
                hint,
                parent: None,
                labelled_by: None,
                described_by: None,
                radio_group: None,
                disabled,
                current,
                target: Some(target.clone()),
                rect,
                screen: true,
                lang: None,
            })
        }
    }
}

/// What a row of the learner's settings says: its value, whether it is on, and for the keys
/// their list while it is open.
fn setting_state(
    player: &Player<'_>,
    frame: &PlayerFrame,
    setting: LearnerSetting,
) -> (Option<String>, Option<bool>, Option<String>) {
    let prefs = frame.learner_prefs();
    match setting {
        LearnerSetting::TextSize => (Some(format!("{}%", prefs.text.percent())), None, None),
        LearnerSetting::HighContrast => (None, Some(prefs.high_contrast), None),
        LearnerSetting::LessMotion => (None, Some(frame.less_motion()), None),
        LearnerSetting::Shortcuts => (
            None,
            None,
            frame
                .shortcuts_open()
                .then(|| frame.shortcut_lines(player).join(". ")),
        ),
    }
}

fn chrome_key(button: &ChromeButton) -> String {
    match button {
        ChromeButton::Settings => "learner-settings".to_owned(),
        ChromeButton::Setting(setting) => format!("learner-setting:{}", setting.label_key()),
        ChromeButton::DismissNotice => "dismiss-notice".to_owned(),
        ChromeButton::ExitReview => "exit-review".to_owned(),
        ChromeButton::PlayPause => "play-pause".to_owned(),
        ChromeButton::Replay => "replay".to_owned(),
        ChromeButton::Seek => "seek".to_owned(),
        ChromeButton::Mute => "mute".to_owned(),
        ChromeButton::Volume => "volume".to_owned(),
        ChromeButton::Captions => "captions".to_owned(),
        ChromeButton::CaptionStyle => "caption-style".to_owned(),
        ChromeButton::Language => "language".to_owned(),
        ChromeButton::CaptionRow(row) => format!("caption-style:{row}"),
        ChromeButton::LanguageRow(row) => format!("language:{row}"),
        ChromeButton::Outline => "outline".to_owned(),
        ChromeButton::Previous => "previous".to_owned(),
        ChromeButton::Next => "next".to_owned(),
        ChromeButton::Submit => "submit".to_owned(),
        ChromeButton::Speed => "speed".to_owned(),
        ChromeButton::BarTab(tab) => format!("bar-tab:{}", tab.label_key()),
        ChromeButton::Custom(id) => format!("own-button:{id}"),
        ChromeButton::MoreButtons => "more-buttons".to_owned(),
        ChromeButton::DrawerTab(tab) => format!("drawer-tab:{}", tab.label_key()),
        ChromeButton::ResourceRow(id) => format!("resource:{id}"),
        ChromeButton::GlossarySearch => "glossary-search".to_owned(),
        ChromeButton::GlossaryTerm(id) => format!("glossary-term:{id}"),
        ChromeButton::TranscriptText => "transcript".to_owned(),
        ChromeButton::Fullscreen => "fullscreen".to_owned(),
        ChromeButton::DrawerClose => "drawer-close".to_owned(),
        ChromeButton::DrawerRow(id) => format!("drawer-row:{id}"),
        ChromeButton::MenuRow(key) => format!("menu-row:{key}"),
        ChromeButton::MenuSearch => "menu-search".to_owned(),
        ChromeButton::StartOver => "start-over".to_owned(),
        ChromeButton::CloseLightbox => "close-lightbox".to_owned(),
        ChromeButton::CloseZoom => "close-zoom".to_owned(),
        ChromeButton::CloseVideoWindow => "close-video-window".to_owned(),
        ChromeButton::KeepGoing => "restart-keep-going".to_owned(),
        ChromeButton::ConfirmRestart => "restart-confirm".to_owned(),
    }
}

fn mark_value(player: &Player<'_>, mark: Option<ReviewMark>) -> Option<String> {
    mark.map(|mark| {
        player
            .course()
            .chrome_string(match mark {
                ReviewMark::Correct => "markCorrect",
                ReviewMark::Incorrect => "markIncorrect",
                ReviewMark::MissedCorrect => "markMissed",
            })
            .to_owned()
    })
}

fn object_item<'a>(items: &'a [DrawItem], object: &Object) -> Option<&'a DrawItem> {
    items.iter().rev().find(|item| {
        !item.is_state_extra
            && match &item.hit {
                Hit::Object(id) | Hit::DragItem(id) | Hit::QuestionChrome(id) => id == &object.id,
                _ => false,
            }
    })
}

fn append_extra_labels(
    player: &Player<'_>,
    items: &[DrawItem],
    object: &Object,
    label: &mut String,
) {
    if object.decorative {
        return;
    }
    for item in items {
        if !item.is_state_extra {
            continue;
        }
        let matches = match &item.hit {
            Hit::Object(id) | Hit::DragItem(id) | Hit::QuestionChrome(id) => id == &object.id,
            _ => false,
        };
        if !matches {
            continue;
        }
        let extra_text = item_text(item)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                item_alt(item)
                    .map(|s| player.display_text(s.trim()))
                    .filter(|s| !s.trim().is_empty())
            });
        if let Some(extra) = extra_text {
            if label.is_empty() {
                *label = extra;
            } else {
                label.push_str(", ");
                label.push_str(&extra);
            }
        }
    }
}

fn hotspot_item<'a>(items: &'a [DrawItem], id: &str) -> Option<&'a DrawItem> {
    items.iter().rev().find(|item| {
        !item.is_state_extra
            && match &item.hit {
                Hit::HotspotImage => true,
                Hit::QuestionChrome(hit) => hit == "hotspot" || hit == id,
                Hit::Object(hit) | Hit::DragItem(hit) => hit == id,
                _ => false,
            }
    })
}

/// What a screen reader says for an answer: the text of the object that draws it, when it
/// has one with text, else the answer's own text.
fn choice_label(
    player: &Player<'_>,
    items: &[DrawItem],
    choice: &coursecraft_course::Choice,
) -> String {
    let own = choice.object.as_ref().and_then(|_| {
        // The object's own draw item took the choice's hit (see `retarget_choice_object_hits`).
        let item = items.iter().rev().find(|item| {
            !item.is_state_extra
                && !matches!(item.visual, Visual::ChoiceRow { .. })
                && matches!(
                    &item.hit,
                    Hit::Choice(hit) | Hit::QuestionChrome(hit) if hit == &choice.id
                )
        })?;
        item_text(item).filter(|text| !text.trim().is_empty())
    });
    let label = own.map_or_else(
        || player.display_text(&choice.text),
        |text| player.display_text(&text),
    );
    // A picture beside the answer's own text is read with it.
    match choice
        .picture
        .as_ref()
        .filter(|_| choice.object.is_none())
        .map(|picture| picture.alt.trim())
        .filter(|alt| !alt.is_empty())
    {
        Some(alt) if label.trim().is_empty() => alt.to_owned(),
        Some(alt) => format!("{label}, {alt}"),
        None => label,
    }
}

fn item_text(item: &DrawItem) -> Option<String> {
    match &item.visual {
        Visual::Text { runs, .. } => Some(runs.iter().map(|r| r.text.as_str()).collect()),
        Visual::Button { label, .. } => Some(label.clone()),
        Visual::Prompt { text, .. } | Visual::ChoiceRow { text, .. } => Some(text.clone()),
        Visual::SequenceRow { text, .. } => Some(text.clone()),
        Visual::MatchRow { left, .. } => Some(left.clone()),
        Visual::CorrectAnswer { text } => Some(text.clone()),
        Visual::Table(table) => {
            let mut lines = Vec::new();
            for row in &table.rows {
                for cell in &row.cells {
                    let text: String = cell.text.runs.iter().map(|run| run.text.as_str()).collect();
                    if !text.is_empty() {
                        lines.push(text);
                    }
                }
            }
            (!lines.is_empty()).then(|| lines.join("\n"))
        }
        Visual::Chart(chart) => chart
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        Visual::WordBankText { text, .. } => Some(text.clone()),
        Visual::WordBankWord { word, .. } => Some(word.clone()),
        Visual::WordBankBlank { word, .. } => word.clone(),
        Visual::TextEntry { text, .. } => (!text.is_empty()).then(|| text.clone()),
        Visual::Checkbox { label, .. } => (!label.is_empty()).then(|| label.clone()),
        Visual::RadioGroup { options } => {
            let labels: Vec<&str> = options
                .iter()
                .map(|(label, _, _)| label.as_str())
                .filter(|label| !label.is_empty())
                .collect();
            (!labels.is_empty()).then(|| labels.join("\n"))
        }
        Visual::Slider { .. } | Visual::Dial { .. } => None,
        Visual::Timer { runs, .. } => {
            let text: String = runs.iter().map(|r| r.text.as_str()).collect();
            (!text.is_empty()).then_some(text)
        }
        Visual::ProgressMeter { percent, .. } => Some(format!("{percent}%")),
        Visual::Marker { title, .. } => (!title.is_empty()).then(|| title.clone()),
        Visual::Hotspot { label, .. } => (!label.is_empty()).then(|| label.clone()),
        Visual::DrawCard { text } => (!text.is_empty()).then(|| text.clone()),
        Visual::Image { .. }
        | Visual::ImagePlaceholder { .. }
        | Visual::Video { .. }
        | Visual::Web { .. }
        | Visual::Audio { .. }
        | Visual::Lottie { .. }
        | Visual::FillIn { .. }
        | Visual::SequenceButton { .. }
        | Visual::ScrollPanel { .. }
        | Visual::HotspotMarker
        | Visual::Spotlight { .. }
        | Visual::DialogScrim { .. }
        | Visual::RegionOutline { .. }
        | Visual::Path(_)
        | Visual::Icon(_) => None,
        Visual::Shape { text, .. } => text
            .as_ref()
            .map(|text| text.runs.iter().map(|run| run.text.as_str()).collect()),
    }
}

/// The runtime state whose text alternative is read. Hover and press only change the
/// look, so they never change what a screen reader says.
fn described_state<'a>(player: &'a Player<'_>, object: &'a Object) -> &'a str {
    player
        .object_state(&object.id)
        .unwrap_or_else(|| object.start_state())
}

/// The text alternative of `object` in the state it shows now, else its own.
fn shown_description<'a>(player: &Player<'_>, object: &'a Object) -> Option<&'a str> {
    object.description_in(described_state(player, object))
}

/// The text alternative written for the state `object` shows now, if there is one.
fn shown_state_description(player: &Player<'_>, object: &Object) -> Option<String> {
    object
        .state_description(described_state(player, object))
        .map(|text| player.display_text(text))
}

fn item_alt(item: &DrawItem) -> Option<String> {
    match &item.visual {
        Visual::Image { alt, .. } => Some(alt.clone()),
        Visual::Web { label } => Some(label.clone()),
        _ => None,
    }
}

fn object_rect(player: &Player<'_>, object: &Object) -> Rect {
    let state = player
        .object_state(&object.id)
        .unwrap_or_else(|| object.start_state());
    validate_frame(&object.resolved_frame(state)).unwrap_or(Rect::NOTHING)
}

/// Add one accessible link node for every link on `object`, right after it.
fn push_link_nodes(
    player: &Player<'_>,
    slide: &Slide,
    items: &[DrawItem],
    object_id: &str,
    key_prefix: &str,
    nodes: &mut Vec<AccessNode>,
) {
    let links = player.object_links(object_id);
    if links.is_empty() {
        return;
    }
    let item = slide
        .object(object_id)
        .and_then(|(obj, _)| object_item(items, obj));
    // An object that is not composed (hidden, outside its timing window, on a
    // hidden layer) offers no links, exactly as it offers no other node.
    if item.is_none() {
        return;
    }
    let fallback = item
        .map(|item| item.rect)
        .or_else(|| {
            slide
                .object(object_id)
                .map(|(obj, _)| object_rect(player, obj))
        })
        .or_else(|| {
            slide
                .interactive_group(object_id)
                .and_then(|_| interactive_group_rect(player, items, slide, object_id))
        })
        .unwrap_or(Rect::NOTHING);
    for (index, link) in links.into_iter().enumerate() {
        if link_emitted(nodes, object_id, index) {
            continue;
        }
        let rect = item
            .and_then(|item| crate::compose::link_group_bounds(item, index))
            .unwrap_or(fallback);
        nodes.push(AccessNode {
            key: format!("{key_prefix}:link:{index}"),
            role: AccessRole::Link,
            label: link_label(player, &link),
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: None,
            described_by: None,
            radio_group: None,
            disabled: false,
            current: false,
            target: Some(FocusTarget::Link {
                object: object_id.to_owned(),
                index,
                link,
            }),
            rect,
            screen: false,
            lang: None,
        });
    }
}

fn link_label(player: &Player<'_>, link: &Link) -> String {
    match link {
        Link::Url { url } => url.clone(),
        Link::Slide { slide } => player
            .play_order()
            .iter()
            .find(|s| &s.id == slide)
            .map(|s| player.display_text(&s.title))
            .unwrap_or_else(|| player.course().chrome_string("slide").to_owned()),
    }
}

/// A master's text or image alternative, read before the slide's own content.
fn push_master_nodes(player: &Player<'_>, slide: &Slide, nodes: &mut Vec<AccessNode>) {
    for master in player.course().slide_masters(slide) {
        push_one_master_nodes(player, master, nodes);
    }
}

fn push_one_master_nodes(player: &Player<'_>, master: &Slide, nodes: &mut Vec<AccessNode>) {
    for object in &master.objects {
        // Placeholders are authoring hints: never an accessibility node.
        if object.is_placeholder() || object.start_state() == "hidden" {
            continue;
        }
        if player
            .sample_master_object(&object.id)
            .is_none_or(|sample| {
                sample.opacity <= 0.0 && !crate::compose::has_custom_paragraph_starts(object)
            })
        {
            continue;
        }
        if let Some((group, _)) = master.group_of_object(&object.id)
            && group.has_animation()
            && player
                .sample_master_group(&group.id)
                .is_none_or(|sample| sample.opacity <= 0.0)
        {
            continue;
        }
        if let Some(node) = master_content_node(player, master, object) {
            nodes.push(node);
        }
    }
}

fn master_content_node(player: &Player<'_>, master: &Slide, object: &Object) -> Option<AccessNode> {
    if object.decorative {
        return None;
    }
    let (role, label) = match &object.kind {
        ObjectKind::Text { text, runs, .. } => {
            let joined: String = if runs.is_empty() {
                text.clone()
            } else {
                runs.iter().map(|run| run.text.as_str()).collect()
            };
            if joined.trim().is_empty() {
                return None;
            }
            (AccessRole::Text, player.display_text(&joined))
        }
        ObjectKind::Image { alt, .. } => {
            let label = shown_description(player, object)
                .filter(|s| !s.trim().is_empty())
                .or(Some(alt.as_str()))
                .filter(|s| !s.trim().is_empty())
                .map(|s| player.display_text(s))
                .unwrap_or_default();
            (AccessRole::Image, label)
        }
        ObjectKind::Shape {
            text: Some(text), ..
        } => {
            let joined: String = if text.runs.is_empty() {
                text.text.clone()
            } else {
                text.runs.iter().map(|run| run.text.as_str()).collect()
            };
            let label = shown_description(player, object)
                .filter(|s| !s.trim().is_empty())
                .map(|s| player.display_text(s))
                .unwrap_or_else(|| player.display_text(&joined));
            if label.trim().is_empty() {
                return None;
            }
            (AccessRole::Text, label)
        }
        ObjectKind::Video { .. } => {
            let label = shown_description(player, object)
                .filter(|s| !s.trim().is_empty())
                .map(|s| player.display_text(s))
                .unwrap_or_else(|| player.course().chrome_string("video").to_owned());
            (AccessRole::Image, label)
        }
        ObjectKind::Audio { .. } => {
            let label = shown_description(player, object)
                .filter(|s| !s.trim().is_empty())
                .map(|s| player.display_text(s))?;
            (AccessRole::Text, label)
        }
        _ => return None,
    };
    Some(AccessNode {
        key: format!("master:{}:{}", master.id, object.id),
        role,
        label,
        value: None,
        options: Vec::new(),
        checked: None,
        pressed: None,
        expanded: None,
        hint: None,
        parent: None,
        labelled_by: None,
        described_by: None,
        radio_group: None,
        disabled: false,
        current: false,
        target: None,
        rect: object_rect(player, object),
        screen: false,
        lang: None,
    })
}

fn question_prompt_rect(
    player: &Player<'_>,
    slide: &Slide,
    question: &coursecraft_course::Question,
    items: &[DrawItem],
) -> Rect {
    if let Some(id) = &question.prompt_object
        && let Some(o) = slide.objects.iter().find(|o| &o.id == id)
        && let Some(rect) = crate::compose::validate_frame(&o.frame)
    {
        return rect;
    }
    if let Some(prompt) = items
        .iter()
        .find(|item| matches!(item.visual, Visual::Prompt { .. }))
    {
        return prompt.rect;
    }
    let size = player.course().slide_size;
    match coursecraft_course::question_layout::question_layout(
        slide,
        size.w as f32,
        size.h as f32,
        &[],
    ) {
        Some(layout) => Rect::from_min_size(
            egui::pos2(layout.prompt.x, layout.prompt.y),
            egui::vec2(layout.prompt.w, layout.prompt.h),
        ),
        None => crate::compose::question_prompt_rect_in(
            size.w as f32,
            size.h as f32,
            question.frame.as_ref(),
        ),
    }
}

fn sequence_order(player: &Player<'_>, question: &coursecraft_course::Question) -> Vec<String> {
    let authored: Vec<String> = question.choices.iter().map(|c| c.id.clone()).collect();
    let order = player.sequence_order();
    if order.len() == authored.len()
        && authored.iter().all(|id| order.contains(id))
        && order.iter().all(|id| authored.contains(id))
    {
        order.to_vec()
    } else {
        authored
    }
}

/// An input's accessible name: its author description, its object name, then
/// the label or placeholder it draws.
fn input_node_label(player: &Player<'_>, object: &Object, fallback: &str) -> String {
    shown_description(player, object)
        .filter(|text| !text.trim().is_empty())
        .map(|text| player.display_text(text))
        .or_else(|| (!object.name.trim().is_empty()).then(|| player.display_text(&object.name)))
        .or_else(|| {
            object
                .kind
                .input_label()
                .filter(|text| !text.trim().is_empty())
                .map(|text| player.display_text(text))
        })
        .unwrap_or_else(|| fallback.to_owned())
}

fn interactive_group_rect(
    player: &Player<'_>,
    items: &[DrawItem],
    slide: &Slide,
    group_id: &str,
) -> Option<Rect> {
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
    if union.is_some() {
        return union;
    }
    for member in slide.group_members(group_id) {
        let state = player
            .object_state(&member.id)
            .unwrap_or_else(|| member.start_state());
        if let Some(bounds) = validate_frame(&member.resolved_frame(state)) {
            union = Some(match union {
                Some(acc) => acc.union(bounds),
                None => bounds,
            });
        }
    }
    union
}

fn interactive_group_label(player: &Player<'_>, slide: &Slide, group: &Group) -> String {
    if let Some(desc) = group.description.as_deref() {
        let resolved = player.display_text(desc);
        let trimmed = resolved.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    let name = player.display_text(&group.name);
    let name = name.trim();
    if !name.is_empty() {
        return name.to_owned();
    }
    let state_name = player
        .object_state(&group.id)
        .unwrap_or_else(|| slide.group_start_state(group));
    let mut parts = Vec::new();
    for member in slide.group_members(&group.id) {
        if member.decorative {
            continue;
        }
        if let Some(part) = member_text_or_alt(player, member, state_name) {
            parts.push(part);
        }
    }
    if !parts.is_empty() {
        return parts.join(" ");
    }
    player.course().chrome_string("button").to_owned()
}

fn member_text_or_alt(player: &Player<'_>, member: &Object, state_name: &str) -> Option<String> {
    let state_override_text = (state_name != "normal")
        .then(|| member.states.iter().find(|s| s.name == state_name))
        .flatten()
        .and_then(|s| {
            s.runs
                .as_ref()
                .filter(|runs| !runs.is_empty())
                .map(|runs| runs.iter().map(|r| r.text.as_str()).collect::<String>())
                .or_else(|| s.text.clone())
        });
    let raw = match &member.kind {
        ObjectKind::Text { text, runs, .. } => state_override_text
            .or_else(|| {
                let joined: String = if runs.is_empty() {
                    text.clone()
                } else {
                    runs.iter().map(|r| r.text.as_str()).collect()
                };
                (!joined.trim().is_empty()).then_some(joined)
            })
            .or_else(|| {
                member
                    .description_in(state_name)
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
            }),
        ObjectKind::Button { label, .. } | ObjectKind::Hotspot { label, .. } => state_override_text
            .or_else(|| (!label.trim().is_empty()).then(|| label.clone()))
            .or_else(|| {
                member
                    .description_in(state_name)
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
            }),
        ObjectKind::Image { alt, .. } => member
            .description_in(state_name)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .or_else(|| (!alt.trim().is_empty()).then(|| alt.clone())),
        ObjectKind::Shape { text, .. } => member
            .description_in(state_name)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .or(state_override_text)
            .or_else(|| {
                let shape_text = text.as_ref()?;
                let joined: String = if shape_text.runs.is_empty() {
                    shape_text.text.clone()
                } else {
                    shape_text.runs.iter().map(|r| r.text.as_str()).collect()
                };
                (!joined.trim().is_empty()).then_some(joined)
            }),
        ObjectKind::Table { rows, .. } => {
            let mut cells = Vec::new();
            for row in rows {
                for cell in &row.cells {
                    let text: String = if cell.runs.is_empty() {
                        cell.text.clone()
                    } else {
                        cell.runs.iter().map(|r| r.text.as_str()).collect()
                    };
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        cells.push(trimmed.to_owned());
                    }
                }
            }
            (!cells.is_empty()).then(|| cells.join(" "))
        }
        ObjectKind::Checkbox { label, .. } => (!label.trim().is_empty()).then(|| label.clone()),
        ObjectKind::Marker { title, .. } => (!title.trim().is_empty()).then(|| title.clone()),
        ObjectKind::TextEntry { placeholder, .. } => {
            (!placeholder.trim().is_empty()).then(|| placeholder.clone())
        }
        ObjectKind::Path { .. }
        | ObjectKind::Icon { .. }
        | ObjectKind::RadioGroup { .. }
        | ObjectKind::Slider { .. }
        | ObjectKind::Dial { .. }
        | ObjectKind::Timer { .. }
        | ObjectKind::ProgressMeter { .. }
        | ObjectKind::Audio { .. }
        | ObjectKind::Video { .. }
        | ObjectKind::ScrollPanel { .. }
        | ObjectKind::Web { .. }
        | ObjectKind::Spotlight { .. }
        | ObjectKind::Lottie { .. } => member
            .description_in(state_name)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned),
        ObjectKind::Chart { title, .. } => member
            .description_in(state_name)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| title.as_deref().filter(|s| !s.trim().is_empty()))
            .map(str::to_owned),
    }?;
    let resolved = player.display_text(&raw);
    let trimmed = resolved.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn object_label(player: &Player<'_>, slide: &Slide, id: &str) -> Option<String> {
    if let Some((group, _)) = slide.interactive_group(id) {
        return Some(interactive_group_label(player, slide, group));
    }
    let (object, _) = slide.object(id)?;
    let text = match &object.kind {
        ObjectKind::Text { text, runs, .. } => {
            let joined: String = if runs.is_empty() {
                text.clone()
            } else {
                runs.iter().map(|r| r.text.as_str()).collect()
            };
            (!joined.is_empty()).then(|| player.display_text(&joined))
        }
        ObjectKind::Button { label, .. } | ObjectKind::Hotspot { label, .. } => (!label.is_empty())
            .then(|| player.display_text(label))
            .filter(|s| !s.is_empty()),
        ObjectKind::Image { alt, .. } => shown_state_description(player, object)
            .or_else(|| (!alt.is_empty()).then(|| player.display_text(alt))),
        ObjectKind::Path { .. } | ObjectKind::Icon { .. } => shown_description(player, object)
            .filter(|s| !s.is_empty())
            .map(|s| player.display_text(s)),
        ObjectKind::Shape {
            text: Some(text), ..
        } => {
            let joined: String = if text.runs.is_empty() {
                text.text.clone()
            } else {
                text.runs.iter().map(|run| run.text.as_str()).collect()
            };
            (!joined.is_empty()).then(|| player.display_text(&joined))
        }
        ObjectKind::Table { rows, .. } => {
            let mut lines = Vec::new();
            for row in rows {
                for cell in &row.cells {
                    let text: String = if cell.runs.is_empty() {
                        cell.text.clone()
                    } else {
                        cell.runs.iter().map(|run| run.text.as_str()).collect()
                    };
                    if !text.is_empty() {
                        lines.push(player.display_text(&text));
                    }
                }
            }
            (!lines.is_empty()).then(|| lines.join("\n"))
        }
        ObjectKind::TextEntry { placeholder, .. } => {
            (!placeholder.is_empty()).then(|| player.display_text(placeholder))
        }
        ObjectKind::Checkbox { label, .. } => {
            (!label.is_empty()).then(|| player.display_text(label))
        }
        ObjectKind::RadioGroup { .. } | ObjectKind::Slider { .. } | ObjectKind::Dial { .. } => None,
        ObjectKind::Marker { title, .. } => (!title.is_empty()).then(|| player.display_text(title)),
        ObjectKind::Timer { .. } | ObjectKind::ProgressMeter { .. } => None,
        ObjectKind::Chart { title, .. } => title
            .as_deref()
            .map(|s| player.display_text(s))
            .filter(|s| !s.trim().is_empty()),
        ObjectKind::Shape { text: None, .. }
        | ObjectKind::Audio { .. }
        | ObjectKind::Video { .. }
        | ObjectKind::ScrollPanel { .. }
        | ObjectKind::Web { .. }
        | ObjectKind::Spotlight { .. }
        | ObjectKind::Lottie { .. } => None,
    };
    text.or_else(|| {
        shown_description(player, object)
            .filter(|s| !s.is_empty())
            .map(|s| player.display_text(s))
    })
    .or_else(|| (!object.name.is_empty()).then(|| player.display_text(&object.name)))
    .or_else(|| Some(object_role_word(player.course(), &object.kind).to_owned()))
}

fn object_role_word<'a>(course: &'a Course, kind: &ObjectKind) -> &'a str {
    let key = match kind {
        ObjectKind::Video { .. } => "video",
        ObjectKind::Audio { .. } => "audio",
        ObjectKind::Image { .. } => "image",
        ObjectKind::Shape { .. } | ObjectKind::Path { .. } | ObjectKind::Icon { .. } => "shape",
        ObjectKind::Button { .. } | ObjectKind::Hotspot { .. } => "button",
        ObjectKind::Table { .. } => "table",
        ObjectKind::Chart { .. } => "chart",
        ObjectKind::TextEntry { .. } => "textField",
        ObjectKind::Slider { .. } | ObjectKind::Dial { .. } => "slider",
        ObjectKind::Checkbox { .. } => "checkbox",
        ObjectKind::RadioGroup { .. } => "radioGroup",
        ObjectKind::Timer { .. } => "timer",
        ObjectKind::ProgressMeter { .. } => "progressMeter",
        ObjectKind::Marker { .. } => "marker",
        ObjectKind::ScrollPanel { .. } => "scrollPanel",
        ObjectKind::Web { .. } => "webObject",
        ObjectKind::Lottie { .. } => "animation",
        // A spotlight has no node; the word is never spoken.
        ObjectKind::Spotlight { .. } => "shape",
        ObjectKind::Text { .. } => "item",
    };
    course.chrome_string(key)
}

#[cfg(test)]
mod tests;
