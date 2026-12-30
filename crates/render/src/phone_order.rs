//! What the column of a phone shows, in the order it is read. Drawing, the keyboard focus and
//! the access tree all take it from the one plan kept here, so that none of them reaches what
//! the others leave out.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use coursecraft_course::{
    Object, ObjectKind, PhoneBlock, PhoneBlockKind, PhoneLayout, PhonePlan, Slide, is_phone_window,
    phone_beside_slide, phone_fallback, phone_plan,
};
use coursecraft_logic::Player;
use egui::Vec2;

use crate::access::{AccessNode, AccessRole};
use crate::compose::takes_room;
use crate::focus::FocusTarget;

/// The slide a decision was made for, and the entry of it.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    number: u64,
    slide: String,
    /// Where the slide is in memory: another course, such as another language, is elsewhere.
    address: usize,
}

impl Entry {
    fn of(player: &Player<'_>, slide: &Slide) -> Self {
        Self {
            number: player.slide_entry_seq(),
            slide: slide.id.clone(),
            address: std::ptr::from_ref(slide).addr(),
        }
    }
}

/// Decides whether the slide the player is on becomes a column.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ColumnChoice {
    /// The last slide looked at, and whether it can become one.
    slide: Option<(Entry, bool)>,
    /// Whether the window was a phone's in the last frame.
    upright: Option<bool>,
}

impl ColumnChoice {
    /// Whether the slide shows as a column in a window of `window` points. While the learner
    /// is `typing` the window keeps the shape it had: the keyboard on the screen takes room.
    pub(crate) fn decide(&mut self, player: &Player<'_>, window: Vec2, typing: bool) -> bool {
        let upright = self
            .upright
            .filter(|_| typing)
            .unwrap_or_else(|| is_phone_window(window.x, window.y));
        self.upright = Some(upright);
        if !upright
            || player.lightbox_open()
            || player.effective_player().phone_layout != PhoneLayout::Column
        {
            return false;
        }
        let Some(slide) = player.current_slide() else {
            return false;
        };
        let entry = Entry::of(player, slide);
        if let Some((known, can)) = &self.slide
            && *known == entry
        {
            return *can;
        }
        let can = phone_fallback(player.course(), slide).is_none();
        self.slide = Some((entry, can));
        can
    }
}

/// The places of what the column shows, from the first.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PhoneOrder {
    objects: HashMap<String, usize>,
    question: Option<usize>,
    /// The master's objects that are drawn.
    masters: HashSet<String>,
    /// Objects parked beside the slide: they have no place, and are read all the same.
    pub(crate) beside: HashSet<String>,
}

impl PhoneOrder {
    fn of(plan: &PhonePlan) -> Self {
        let mut order = Self::default();
        let mut next = 0;
        order.add(&plan.background, &plan.blocks, &mut next);
        for sheet in &plan.sheets {
            order.add(&sheet.background, &sheet.blocks, &mut next);
        }
        order.masters.extend(plan.master_background.iter().cloned());
        order
            .masters
            .extend(plan.blocks.iter().filter_map(|block| block.ground.clone()));
        order
    }

    fn add(&mut self, background: &[String], blocks: &[PhoneBlock], next: &mut usize) {
        for id in background {
            self.objects.insert(id.clone(), *next);
            *next += 1;
        }
        for block in blocks {
            if block.kind == PhoneBlockKind::Question {
                self.question = Some(*next);
            }
            for id in &block.objects {
                self.objects.insert(id.clone(), *next);
            }
            *next += 1;
            self.add(&[], &block.inner, next);
        }
    }

    /// The place of an object or of a group of `slide`; `None` when the column leaves it out.
    fn object(&self, slide: &Slide, id: &str) -> Option<usize> {
        if let Some(place) = self.objects.get(id) {
            return Some(*place);
        }
        if let Some((object, _)) = slide.object(id) {
            // A sound has no place, and is heard all the same.
            let heard = matches!(object.kind, ObjectKind::Audio { .. })
                && !object.phone.is_some_and(|phone| phone.hide);
            return (heard || self.beside.contains(id)).then_some(usize::MAX);
        }
        members(slide, id)
            .filter_map(|object| self.objects.get(&object.id))
            .min()
            .copied()
    }

    /// The place of the answer `choice`, which an object of the slide may show.
    fn choice(&self, slide: &Slide, choice: &str) -> Option<usize> {
        let shown_by = slide
            .question
            .iter()
            .flat_map(|question| &question.choices)
            .find(|c| c.id == choice)
            .and_then(|c| c.object.as_deref());
        match shown_by {
            Some(object) => self.object(slide, object),
            None => Some(self.question()),
        }
    }

    /// The place of what the question draws itself.
    fn question(&self) -> usize {
        self.question.unwrap_or(usize::MAX)
    }

    fn hotspots(&self, slide: &Slide) -> Option<usize> {
        let picture = slide.question.as_ref()?.hotspot_image.as_deref()?;
        self.object(slide, picture)
    }

    /// The place of something of the slide that can have the focus.
    fn target(&self, slide: &Slide, target: &FocusTarget) -> Option<usize> {
        match target {
            FocusTarget::Object(id)
            | FocusTarget::DragItem(id)
            | FocusTarget::Link { object: id, .. }
            | FocusTarget::VideoControl { object: id, .. } => self.object(slide, id),
            FocusTarget::Choice(id) => self.choice(slide, id),
            FocusTarget::Hotspot | FocusTarget::HotspotChoice(_) => self.hotspots(slide),
            _ => Some(self.question()),
        }
    }

    /// Bring the slide's own targets of `list` in the order of the column, without those it
    /// leaves out.
    pub(crate) fn arrange_targets(&self, player: &Player<'_>, list: &mut Vec<FocusTarget>) {
        let Some(slide) = player.current_slide().filter(|_| shows_slide(player)) else {
            return;
        };
        let mut at = None;
        let mut own: Vec<(usize, FocusTarget)> = Vec::new();
        let mut rest: Vec<FocusTarget> = Vec::with_capacity(list.len());
        for target in std::mem::take(list) {
            if matches!(target, FocusTarget::Chrome(_) | FocusTarget::DialogLayer(_)) {
                rest.push(target);
                continue;
            }
            if at.is_none() {
                at = Some(rest.len());
            }
            if let Some(place) = self.target(slide, &target) {
                own.push((place, target));
            }
        }
        // Stable: what is in one block keeps the order it has on the whole slide.
        own.sort_by_key(|(place, _)| *place);
        let at = at.unwrap_or(0);
        drop(rest.splice(at..at, own.into_iter().map(|(_, target)| target)));
        if rest.is_empty()
            && let Some(dialog) = player.active_dialog_layer()
        {
            rest.push(FocusTarget::DialogLayer(dialog.id.clone()));
        }
        *list = rest;
    }

    /// The same for the nodes of the access tree, which have to follow the focus.
    pub(crate) fn arrange_nodes(&self, player: &Player<'_>, nodes: &mut Vec<AccessNode>) {
        let Some(slide) = player.current_slide().filter(|_| shows_slide(player)) else {
            return;
        };
        let owners = node_owners(slide);
        let mut own: Vec<(usize, AccessNode)> = Vec::new();
        // Where a node of the slide stood is a gap that the sorted nodes fill again.
        let mut kept: Vec<Option<AccessNode>> = Vec::with_capacity(nodes.len());
        for node in std::mem::take(nodes) {
            match self.node(slide, &owners, &node) {
                Belongs::Elsewhere => kept.push(Some(node)),
                Belongs::At(place) => {
                    kept.push(None);
                    own.push((place, node));
                }
                Belongs::Nowhere => {}
            }
        }
        own.sort_by_key(|(place, _)| *place);
        let mut own = own.into_iter().map(|(_, node)| node);
        nodes.extend(
            kept.into_iter()
                .filter_map(|node| node.or_else(|| own.next())),
        );

        // A dialog without anything to focus takes the focus itself.
        if let Some(dialog) = player.active_dialog_layer()
            && !nodes.iter().any(|node| node.target.is_some())
        {
            let key = format!("dialog:layer:{}:{}", slide.id, dialog.id);
            if let Some(node) = nodes.iter_mut().find(|node| node.key == key) {
                node.target = Some(FocusTarget::DialogLayer(dialog.id.clone()));
            }
        }
    }

    fn node(
        &self,
        slide: &Slide,
        owners: &HashMap<String, Owner<'_>>,
        node: &AccessNode,
    ) -> Belongs {
        // The slide's title is read first, also when it is the question's prompt.
        let title = node.role == AccessRole::Heading && node.key.starts_with("prompt:");
        if node.screen || title {
            return Belongs::Elsewhere;
        }
        let place = match &node.target {
            Some(FocusTarget::Chrome(_) | FocusTarget::DialogLayer(_)) => {
                return Belongs::Elsewhere;
            }
            Some(target) => self.target(slide, target),
            None => {
                if let Some(rest) = node.key.strip_prefix("master:") {
                    let drawn = self.masters.iter().any(|id| {
                        rest.strip_suffix(id.as_str())
                            .is_some_and(|r| r.ends_with(':'))
                    });
                    return if drawn {
                        Belongs::Elsewhere
                    } else {
                        Belongs::Nowhere
                    };
                }
                match owner_of(owners, &node.key) {
                    Some(Owner::Object(id)) => self.object(slide, id),
                    Some(Owner::Hotspots) => self.hotspots(slide),
                    Some(Owner::Question) => Some(self.question()),
                    Some(Owner::Answers) => slide.question.as_ref().and_then(|question| {
                        if question.hotspot_image.is_some() {
                            return self.hotspots(slide);
                        }
                        question
                            .choices
                            .iter()
                            .filter_map(|choice| self.choice(slide, &choice.id))
                            .min()
                    }),
                    None => return Belongs::Elsewhere,
                }
            }
        };
        place.map_or(Belongs::Nowhere, Belongs::At)
    }
}

/// Where a node of the access tree goes.
enum Belongs {
    /// It is not one of the slide's: it stays where it is.
    Elsewhere,
    At(usize),
    /// The column leaves it out.
    Nowhere,
}

/// What a node without a focus target tells about.
#[derive(Clone, Copy)]
enum Owner<'a> {
    Object(&'a str),
    Hotspots,
    Question,
    /// The group around the answers.
    Answers,
}

/// Whether what has the focus is the slide itself, and not something open over it.
fn shows_slide(player: &Player<'_>) -> bool {
    !player.lightbox_open()
        && !player.restart_asked()
        && player.zoomed_object().is_none()
        && player.video_window_object().is_none()
}

/// The objects of the group `id`.
pub(crate) fn members<'s>(slide: &'s Slide, id: &str) -> impl Iterator<Item = &'s Object> {
    slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| &layer.objects))
        .filter(move |object| object.group.as_deref() == Some(id))
}

/// The keys of the access tree's nodes that belong to something of `slide`.
fn node_owners(slide: &Slide) -> HashMap<String, Owner<'_>> {
    let mut owners: HashMap<String, Owner<'_>> = HashMap::new();
    for object in slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| &layer.objects))
    {
        let owner = Owner::Object(&object.id);
        for kind in ["object", "drag", "scroll", "marker-card", "link"] {
            owners.insert(format!("{kind}:{}:{}", slide.id, object.id), owner);
        }
        owners.insert(format!("vidctrl:{}", object.id), owner);
        if let Some(group) = object.group.as_deref() {
            owners.insert(format!("group:{}:{group}", slide.id), Owner::Object(group));
        }
    }
    for layer in &slide.layers {
        for object in &layer.objects {
            let key = format!("layer:{}:{}:{}", slide.id, layer.id, object.id);
            owners.insert(key, Owner::Object(&object.id));
        }
    }
    if let Some(question) = &slide.question {
        let prompt = question
            .prompt_object
            .as_deref()
            .map_or(Owner::Question, Owner::Object);
        owners.insert(format!("prompt:{}", slide.id), prompt);
        owners.insert(format!("choice-group:{}", slide.id), Owner::Answers);
        for kind in ["hotspot", "hotspot-choice"] {
            owners.insert(format!("{kind}:{}", slide.id), Owner::Hotspots);
        }
        for kind in [
            "choice",
            "fill-in",
            "count",
            "count-step",
            "sequence",
            "sequence-row",
            "match",
            "word-bank-text",
            "word-bank-blank",
            "word-bank-word",
        ] {
            owners.insert(format!("{kind}:{}", slide.id), Owner::Question);
        }
        let correct_owner = question
            .input_object
            .as_deref()
            .map_or(Owner::Question, Owner::Object);
        owners.insert(format!("correct-answer:{}", slide.id), correct_owner);
        for choice in &question.choices {
            if let Some(object) = choice.object.as_deref() {
                let key = format!("choice:{}:{}", slide.id, choice.id);
                owners.insert(key, Owner::Object(object));
            }
        }
    }
    owners
}

/// The owner of `key`, or of the node it is a part of.
fn owner_of<'a>(owners: &HashMap<String, Owner<'a>>, key: &str) -> Option<Owner<'a>> {
    let mut key = key;
    loop {
        if let Some(owner) = owners.get(key) {
            return Some(*owner);
        }
        key = key.get(..key.rfind(':')?)?;
    }
}

/// The plan of what shows now, with its order.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Planned {
    pub(crate) plan: PhonePlan,
    pub(crate) order: PhoneOrder,
}

/// Everything a plan depends on.
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    entry: Entry,
    layers: Vec<String>,
    objects: Vec<bool>,
}

/// The last plan made, kept until something else shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Plans(Option<(Shown, Arc<Planned>)>);

impl Plans {
    /// The plan last made, kept for questions about where its blocks stand.
    pub(crate) fn latest(&self) -> Option<&Planned> {
        self.0.as_ref().map(|(_, planned)| planned.as_ref())
    }

    /// The plan of what the player shows, made anew only when it changed.
    pub(crate) fn get(&mut self, player: &Player<'_>) -> Option<Arc<Planned>> {
        let slide = player.current_slide()?;
        let shown = Shown {
            entry: Entry::of(player, slide),
            layers: player.state().visible_layers.clone(),
            objects: slide
                .objects
                .iter()
                .chain(slide.layers.iter().flat_map(|layer| &layer.objects))
                .map(|object| takes_room(player, object))
                .collect(),
        };
        if let Some((known, planned)) = &self.0
            && *known == shown
        {
            return Some(planned.clone());
        }
        let layers: Vec<&str> = shown.layers.iter().map(String::as_str).collect();
        let plan = phone_plan(player.course(), slide, &layers, &|object| {
            takes_room(player, object)
        });
        let mut order = PhoneOrder::of(&plan);
        order.beside = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| &layer.objects))
            .filter(|object| {
                takes_room(player, object)
                    && !object.phone.is_some_and(|phone| phone.hide)
                    && phone_beside_slide(player.course(), object)
            })
            .map(|object| object.id.clone())
            .collect();
        let planned = Arc::new(Planned { order, plan });
        self.0 = Some((shown, planned.clone()));
        Some(planned)
    }
}
