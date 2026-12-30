//! Which language a node's words are in, when the slides, the captions or the player are in
//! different ones. See "Several languages" in `docs/spec/triggers.md`.

use std::collections::HashSet;

use coursecraft_course::{normalize_language_tag, same_language_tag};
use coursecraft_logic::Player;

use super::{AccessNode, AccessRole, chart};
use crate::focus::{ChromeButton, FocusTarget};
use crate::player_frame::PlayerFrame;

/// The player's own words that name an object the author gave no name, or a part of a chart.
const BUILT_IN_NAMES: [&str; 26] = [
    "animation",
    "audio",
    "button",
    "chart",
    "chartCategory",
    "chartNoData",
    "chartShare",
    "chartSharePercent",
    "checkbox",
    "dialogUnnamed",
    "image",
    "input",
    "item",
    "marker",
    "progressMeter",
    "radioGroup",
    "scrollPanel",
    "shape",
    "slider",
    "table",
    "textField",
    "timer",
    "video",
    "videoWindow",
    "webObject",
    "zoomedPicture",
];

/// The kinds of node, by the start of their key, that hold the slide's own words.
const SLIDE_KEYS: [&str; 17] = [
    "choice",
    "choice-group",
    "drag",
    "fill-in",
    "group",
    "hotspot-choice",
    "layer",
    "marker-card",
    "master",
    "match",
    "object",
    "prompt",
    "scroll",
    "sequence-row",
    "word-bank-text",
    "word-bank-word",
    "count",
];

/// Give every node whose words are not in the player's language that language, and the
/// player's to what stands inside an element that has one. Does nothing for a course shown in
/// one language.
pub(super) fn mark(player: &Player<'_>, frame: &PlayerFrame, nodes: &mut [AccessNode]) {
    mark_slides(player, frame, nodes);
    // Each language of the player's menus stands under its own name.
    for node in nodes {
        let tag = match &node.target {
            Some(FocusTarget::Chrome(ChromeButton::LanguageRow(row))) => frame
                .languages
                .choices
                .get(*row)
                .map(|choice| choice.tag.as_str()),
            Some(FocusTarget::Chrome(ChromeButton::CaptionRow(row))) => {
                frame.caption_menu_row_language(*row)
            }
            _ => None,
        };
        if tag.is_some() {
            node.lang = tag.map(str::to_owned);
        }
    }
}

fn mark_slides(player: &Player<'_>, frame: &PlayerFrame, nodes: &mut [AccessNode]) {
    let course = player.course();
    if course.shown.is_none() {
        return;
    }
    let players = normalize_language_tag(course.main_language()).unwrap_or_else(|| "en".to_owned());
    let other = |tag: Option<&str>| {
        tag.and_then(normalize_language_tag)
            .filter(|tag| !same_language_tag(tag, &players))
    };
    let slides = other(course.slides_language());
    let captions = other(course.captions_language());
    if slides.is_none() && captions.is_none() {
        return;
    }
    for node in nodes.iter_mut() {
        node.lang = if is_transcript(player, node) {
            captions.clone()
        } else if is_slide_text(player, frame, node) {
            slides.clone()
        } else {
            None
        };
    }
    name_players_inside(nodes, &players);
}

/// An element is read in the language of the one around it when it names none, so the
/// player's words inside one of the slide's name the player's. The parents are those of
/// [`super::dom_parent_key`], found in one walk.
fn name_players_inside(nodes: &mut [AccessNode], players: &str) {
    let mut others: HashSet<String> = HashSet::new();
    let (mut dialog, mut table, mut row) = (false, false, false);
    for node in nodes {
        let inside = match (&node.parent, node.role) {
            (Some(parent), _) => others.contains(parent),
            (None, AccessRole::Dialog) => false,
            (None, AccessRole::Row) => table,
            (None, AccessRole::Cell | AccessRole::ColumnHeader | AccessRole::RowHeader) => row,
            (None, _) => dialog,
        };
        let other = node.lang.is_some();
        if inside && !other {
            node.lang = Some(players.to_owned());
        }
        match node.role {
            AccessRole::Dialog => dialog = other,
            AccessRole::Table => table = other,
            AccessRole::Row => row = other,
            _ => {}
        }
        if other {
            others.insert(node.key.clone());
        }
    }
}

/// The notes of the slide, and not the player's words for a slide without.
fn is_transcript(player: &Player<'_>, node: &AccessNode) -> bool {
    node.target == Some(FocusTarget::Chrome(ChromeButton::TranscriptText))
        && player
            .current_slide()
            .is_some_and(|slide| !slide.notes.trim().is_empty())
}

/// Whether the node's words are the slide's. A sentence the player makes around a word of the
/// slide ("Move A up") is the player's.
fn is_slide_text(player: &Player<'_>, frame: &PlayerFrame, node: &AccessNode) -> bool {
    // A link is named by its address or by the title of a slide, which is the player's.
    if node.screen || node.role == AccessRole::Link {
        return false;
    }
    let kind = node.key.split(':').next().unwrap_or_default();
    let slide_dialog = node.role == AccessRole::Dialog
        && ["dialog:layer:", "dialog:zoom:", "dialog:video:"]
            .iter()
            .any(|start| node.key.starts_with(start));
    if !slide_dialog && !SLIDE_KEYS.contains(&kind) {
        return false;
    }
    // The options of a group of radio buttons are the slide's, whatever names the group.
    node.role == AccessRole::RadioGroup
        || !(is_built_in_name(player, &node.label)
            || lies_on_target(player, frame, node)
            || is_chart_summary(player, node))
}

/// Whether the node is a chart's table named by what the player says about the chart.
fn is_chart_summary(player: &Player<'_>, node: &AccessNode) -> bool {
    node.role == AccessRole::Table
        && node
            .key
            .strip_suffix(":table")
            .and_then(|key| key.rsplit(':').next())
            .zip(player.current_slide())
            .and_then(|(id, slide)| slide.object(id))
            .is_some_and(|(object, _)| chart::named_by_player(player, object))
}

fn is_built_in_name(player: &Player<'_>, label: &str) -> bool {
    !label.is_empty()
        && BUILT_IN_NAMES
            .iter()
            .any(|key| player.course().chrome_string(key) == label)
}

/// Whether a dragged item is named together with what it lies on, in the player's sentence.
fn lies_on_target(player: &Player<'_>, frame: &PlayerFrame, node: &AccessNode) -> bool {
    let Some(FocusTarget::Object(id) | FocusTarget::DragItem(id)) = &node.target else {
        return false;
    };
    if !node.is_drag_control() {
        return false;
    }
    match frame.focus().drag_visual().filter(|drag| &drag.item == id) {
        Some(held) => held.target.is_some(),
        None => player.dropped_target(id).is_some() || player.state().drops.contains_key(id),
    }
}
