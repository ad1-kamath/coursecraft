//! Hidden ARIA DOM layer for the web player.
//!
//! A canvas is invisible to a screen reader. This layer keeps a real HTML
//! element for every item in the pure [`AccessTree`], positioned over the same
//! place the canvas paints it. It is visually transparent and never takes a
//! pointer, but it owns native focus so `Tab`, `Shift+Tab` and screen-reader
//! navigation work as they do on any other page.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::a11y_dialog;
use crate::a11y_radio::{radio_children, radio_children_need_rebuild, radio_key_stays_native};
use coursecraft_logic::Player;
use coursecraft_render::{
    AccessNode, AccessRole, AccessTree, DrawItem, ExternalFocus, FocusManager, FocusTarget,
    PlayerFrame, SlideTransform, access_aria_description, access_aria_pressed, announcement,
    build_access_tree, dom_description_id, dom_element_id, dom_parent_key, is_range_slider,
};
use coursecraft_render::{DomKeyAction, dom_key_action, drag_is_held, map_dom_key};
use eframe::wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
use web_sys::{
    Element, Event, FocusEvent, HtmlCanvasElement, HtmlElement, HtmlInputElement,
    HtmlOptionElement, HtmlSelectElement, KeyboardEvent,
};

const LAYER_ID: &str = "coursecraft_a11y";
const TRANSPARENT_IMAGE: &str =
    "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==";
const CANVAS_ID: &str = "coursecraft_canvas";
/// Marks a radio option inside a radio group's fieldset, with its option value.
const RADIO_VALUE_ATTR: &str = "data-cc-radio-value";

type RoleMap = BTreeMap<String, (AccessRole, Option<FocusTarget>)>;

/// The hidden DOM layer that mirrors the player's canvas.
pub struct AccessLayer {
    ctx: egui::Context,
    document: web_sys::Document,
    root: HtmlElement,
    /// Managed children live here, below the live region.
    items: Element,
    /// An open dialog layer's container lives here, as a sibling of `items`,
    /// so all non-dialog content can be made inert while it is open.
    dialog_host: Element,
    live: Element,
    review_host: Element,
    review_dialog: Option<Element>,
    review_dialog_seen: bool,
    review_nodes: BTreeMap<String, Element>,
    review_seen: BTreeSet<String>,
    review_entered: bool,
    review_keys: Rc<RefCell<Vec<(egui::Key, bool)>>>,
    /// Visually-hidden container for `aria-describedby` `<span>`s, outside
    /// `items` so `reorder()` never sees it and browse mode never double-reads hints.
    descriptions: Element,
    canvas: Option<HtmlCanvasElement>,
    text_agent: Option<HtmlInputElement>,
    elements: BTreeMap<String, Element>,
    desc_elements: BTreeMap<String, Element>,
    roles: Rc<RefCell<RoleMap>>,
    events: Rc<RefCell<Vec<ExternalFocus>>>,
    drag_held: Rc<Cell<bool>>,
    previous: Option<AccessTree>,
    last_focused: Option<FocusTarget>,
    /// Our own sync removed the focused element. Put focus back once the new
    /// target is known, or a keyboard or screen-reader learner lands on `body`.
    restore_focus: bool,
    /// True while `reconcile` runs, so removing a focused element isn't read as
    /// the learner leaving the course.
    reconciling: Rc<Cell<bool>>,
    /// Set by a radio change event: the next frame re-syncs `checked` even when
    /// the access tree is unchanged (the runtime may have refused the value).
    force_sync: Rc<Cell<bool>>,
    last_transform: Option<SlideTransform>,
    listeners: Vec<Closure<dyn FnMut(Event)>>,
    /// The start gate's real Play button, while the gate is showing.
    start_button: Option<HtmlElement>,
    /// Set by the Play button's click handler, read by the app each frame.
    start_requested: Rc<Cell<bool>>,
    /// Remember that `take_start_request()` fired this frame so
    /// `sync_start_gate(None)` still knows the gate was closed via the DOM.
    started_from_dom: Cell<bool>,
    /// Move focus to the slide's `<h1>` heading once the start gate closes.
    focus_heading_after_gate: bool,
}

impl AccessLayer {
    /// Create and attach the layer, if a document is available.
    #[must_use]
    pub fn new(ctx: egui::Context, title: &str) -> Option<Self> {
        let window = web_sys::window()?;
        let document = window.document()?;
        let body = document.body()?;
        let root = document
            .create_element("main")
            .ok()?
            .dyn_into::<HtmlElement>()
            .ok()?;
        let _ = root.set_attribute("id", LAYER_ID);
        let _ = root.set_attribute("aria-label", title);
        let style = root.style();
        let _ = style.set_property("position", "absolute");
        let _ = style.set_property("left", "0");
        let _ = style.set_property("top", "0");
        let _ = style.set_property("width", "100%");
        let _ = style.set_property("height", "100%");
        let _ = style.set_property("overflow", "hidden");
        // `clip` (where supported) also forbids scrolling, so focusing an
        // element below the fold cannot shift the whole layer off the canvas.
        let _ = style.set_property("overflow", "clip");
        let _ = style.set_property("opacity", "0");
        let _ = style.set_property("pointer-events", "none");
        let _ = style.set_property("z-index", "5");

        let items = document.create_element("div").ok()?;
        if let Some(item_style) = element_style(&items) {
            let _ = item_style.set_property("position", "absolute");
            let _ = item_style.set_property("left", "0");
            let _ = item_style.set_property("top", "0");
            let _ = item_style.set_property("width", "100%");
            let _ = item_style.set_property("height", "100%");
            let _ = item_style.set_property("pointer-events", "none");
        }

        let dialog_host = document.create_element("div").ok()?;
        if let Some(host_style) = element_style(&dialog_host) {
            let _ = host_style.set_property("position", "absolute");
            let _ = host_style.set_property("left", "0");
            let _ = host_style.set_property("top", "0");
            let _ = host_style.set_property("width", "100%");
            let _ = host_style.set_property("height", "100%");
            let _ = host_style.set_property("pointer-events", "none");
        }

        let live = document.create_element("div").ok()?;
        let _ = live.set_attribute("aria-live", "polite");
        let _ = live.set_attribute("aria-atomic", "true");
        if let Some(live_style) = element_style(&live) {
            let _ = live_style.set_property("position", "absolute");
            let _ = live_style.set_property("left", "0");
            let _ = live_style.set_property("top", "0");
            let _ = live_style.set_property("width", "1px");
            let _ = live_style.set_property("height", "1px");
            let _ = live_style.set_property("overflow", "hidden");
        }

        let descriptions = document.create_element("div").ok()?;
        let _ = descriptions.set_attribute("aria-hidden", "true");
        if let Some(desc_style) = element_style(&descriptions) {
            let _ = desc_style.set_property("position", "absolute");
            let _ = desc_style.set_property("left", "0");
            let _ = desc_style.set_property("top", "0");
            let _ = desc_style.set_property("width", "1px");
            let _ = desc_style.set_property("height", "1px");
            let _ = desc_style.set_property("overflow", "hidden");
            let _ = desc_style.set_property("pointer-events", "none");
        }

        root.append_child(&live).ok()?;
        root.append_child(&descriptions).ok()?;
        let review_host = document.create_element("section").ok()?;
        review_host.set_attribute("id", "coursecraft_review").ok()?;
        root.append_child(&review_host).ok()?;
        root.append_child(&items).ok()?;
        root.append_child(&dialog_host).ok()?;
        body.append_child(&root).ok()?;

        document.set_title(title);
        if let Some(html) = document.document_element() {
            let (lang, dir) = crate::initial_page_language(
                html.get_attribute("lang").as_deref(),
                html.get_attribute("dir").as_deref(),
            );
            if let Some(lang) = lang {
                let _ = html.set_attribute("lang", &lang);
            }
            if let Some(dir) = dir {
                let _ = html.set_attribute("dir", dir);
            }
        }

        let canvas = document
            .get_element_by_id(CANVAS_ID)
            .and_then(|element| element.dyn_into::<HtmlCanvasElement>().ok());
        if let Some(canvas) = &canvas {
            hide_from_assistive_tech(canvas);
        }

        let roles = Rc::new(RefCell::new(BTreeMap::new()));
        let events = Rc::new(RefCell::new(Vec::new()));
        let drag_held = Rc::new(Cell::new(false));
        let mut layer = Self {
            ctx,
            document,
            root,
            items,
            dialog_host,
            live,
            review_host,
            review_dialog: None,
            review_dialog_seen: false,
            review_nodes: BTreeMap::new(),
            review_seen: BTreeSet::new(),
            review_entered: false,
            review_keys: Rc::default(),
            descriptions,
            canvas,
            text_agent: None,
            elements: BTreeMap::new(),
            desc_elements: BTreeMap::new(),
            roles,
            events,
            drag_held,
            previous: None,
            last_focused: None,
            restore_focus: false,
            reconciling: Rc::new(Cell::new(false)),
            force_sync: Rc::new(Cell::new(false)),
            last_transform: None,
            listeners: Vec::new(),
            start_button: None,
            start_requested: Rc::new(Cell::new(false)),
            started_from_dom: Cell::new(false),
            focus_heading_after_gate: false,
        };
        layer.install_listeners();
        layer.install_review_listeners();
        layer.keep_eframe_text_agent_out();
        Some(layer)
    }

    /// Drain DOM events into the focus manager before the frame runs.
    pub fn before_frame(&self, focus: &mut FocusManager) {
        let drained = match self.events.try_borrow_mut() {
            Ok(mut queue) => std::mem::take(&mut *queue),
            Err(_) => return,
        };
        if drained.is_empty() {
            return;
        }
        for event in drained {
            focus.external(event);
        }
        self.ctx.request_repaint();
    }

    /// True once since the learner activated the start gate's Play button
    /// through the DOM (keyboard or screen reader).
    pub fn take_start_request(&self) -> bool {
        let requested = self.start_requested.replace(false);
        if requested {
            self.started_from_dom.set(true);
        }
        requested
    }

    /// Show the start gate's Play button as a real, focused `<button>` over
    /// `rect` while `gate` is set, and hide the slide's items behind it, so a
    /// keyboard or screen-reader learner lands on it first. Remove it after.
    fn sync_start_gate(&mut self, gate: Option<(egui::Rect, &str)>) {
        let Some((rect, label)) = gate else {
            let started_from_dom = self.started_from_dom.replace(false);
            if let Some(button) = self.start_button.take() {
                let gate_focused = self
                    .document
                    .active_element()
                    .is_some_and(|el| el.is_same_node(Some(button.as_ref())));
                if gate_focused || started_from_dom || self.start_requested.get() {
                    self.focus_heading_after_gate = true;
                }
                button.remove();
            }
            return;
        };
        if self.start_button.is_none() {
            self.started_from_dom.set(false);
            let Some(button) = self
                .document
                .create_element("button")
                .ok()
                .and_then(|element| element.dyn_into::<HtmlElement>().ok())
            else {
                return;
            };
            let _ = button.set_attribute("type", "button");
            let requested = Rc::clone(&self.start_requested);
            let ctx = self.ctx.clone();
            let click = Closure::<dyn FnMut(Event)>::new(move |_event: Event| {
                requested.set(true);
                ctx.request_repaint();
            });
            add(
                button.unchecked_ref::<web_sys::EventTarget>(),
                "click",
                click,
                &mut self.listeners,
            );
            if self.root.append_child(&button).is_err() {
                return;
            }
            focus_without_scroll(&button);
            self.start_button = Some(button);
        }
        if let Some(button) = &self.start_button {
            if button.text_content().as_deref() != Some(label) {
                button.set_text_content(Some(label));
            }
            if let Some(style) = element_style(button) {
                let _ = style.set_property("position", "absolute");
                let _ = style.set_property("margin", "0");
                let _ = style.set_property("left", &format!("{}px", rect.min.x));
                let _ = style.set_property("top", &format!("{}px", rect.min.y));
                let _ = style.set_property("width", &format!("{}px", rect.width()));
                let _ = style.set_property("height", &format!("{}px", rect.height()));
            }
        }
    }

    /// Announce a message that is not derived from a tree change.
    pub fn announce(&self, text: &str) {
        self.set_live(text);
    }

    /// Synchronise the DOM with the frame that was just painted.
    ///
    /// Returns `true` when a tree-derived live-region announcement was emitted.
    pub fn after_frame(
        &mut self,
        player: &Player<'_>,
        frame: &PlayerFrame,
        items: &[DrawItem],
        transform: Option<SlideTransform>,
        show_nav: bool,
        show_menu: bool,
    ) -> bool {
        self.keep_eframe_text_agent_out();
        let gate = frame
            .start_button_rect()
            .filter(|_| frame.awaiting_start)
            .map(|rect| (rect, player.course().chrome_string("startCourse")));
        self.sync_start_gate(gate);
        if let Some(html) = self.document.document_element() {
            let (lang, dir) = crate::page_language(player.course().language.as_deref());
            let lang = lang.as_str();
            if html.get_attribute("lang").as_deref() != Some(lang) {
                let _ = html.set_attribute("lang", lang);
            }
            if html.get_attribute("dir").as_deref() != Some(dir) {
                let _ = html.set_attribute("dir", dir);
            }
        }
        let tree = build_access_tree(player, frame, items, show_nav, show_menu);
        let dom_owned = self.dom_owns_focus();
        let in_layer = self.focus_in_layer();
        let changed = self.previous.as_ref() != Some(&tree);
        let layout_changed = self.last_transform != transform;
        let forced = self.force_sync.replace(false);
        if changed || layout_changed || forced {
            self.reconciling.set(true);
            self.reconcile(&tree, transform);
            self.reconciling.set(false);
            self.last_transform = transform;
        }
        let inert = a11y_dialog::host_inert_state(self.start_button.is_some(), &tree);
        set_host_inert(&self.items, inert.items_inert);
        set_host_inert(&self.dialog_host, inert.dialog_host_inert);
        if in_layer && !self.focus_in_layer() {
            self.restore_focus = true;
        }
        if self.focus_heading_after_gate {
            self.focus_heading_after_gate = false;
            if let Some(heading_node) = tree.nodes.iter().find(|n| n.role == AccessRole::Heading)
                && let Some(el) = self.elements.get(&heading_node.key)
                && let Some(heading) = el.dyn_ref::<HtmlElement>()
            {
                focus_without_scroll(heading);
            }
        }
        let mut announced = false;
        if changed {
            if let Some(text) = announcement(self.previous.as_ref(), &tree, player) {
                self.set_live(&text);
                announced = true;
            }
            self.previous = Some(tree);
        }
        self.review_nodes.retain(|key, node| {
            if self.review_seen.contains(key) {
                return true;
            }
            node.remove();
            false
        });
        self.review_seen.clear();
        if !self.review_dialog_seen
            && let Some(dialog) = self.review_dialog.take()
        {
            dialog.remove();
        }
        self.review_dialog_seen = false;
        if !self
            .document
            .active_element()
            .is_some_and(|el| self.review_host.contains(Some(&el)))
        {
            self.push_focus(frame.focus(), dom_owned);
        }
        // The layer clips its overflow, and the browser scrolls it to show a
        // focused element past the bottom (a drawer row below the fold, say).
        // Every overlay element would then sit off its painted control, so
        // keep the layer unscrolled.
        if self.root.scroll_top() != 0 || self.root.scroll_left() != 0 {
            self.root.set_scroll_top(0);
            self.root.set_scroll_left(0);
        }
        announced
    }

    fn focus_in_layer(&self) -> bool {
        self.document
            .active_element()
            .is_some_and(|active| self.root.contains(Some(&active)))
    }

    fn dom_owns_focus(&self) -> bool {
        let active = self.document.active_element();
        let in_layer = active
            .as_ref()
            .is_some_and(|active| self.root.contains(Some(active)));
        let on_canvas = active.as_ref().is_some_and(|active| {
            self.canvas
                .as_ref()
                .is_some_and(|canvas| canvas.is_same_node(Some(active)))
                || self
                    .text_agent
                    .as_ref()
                    .is_some_and(|input| input.is_same_node(Some(active)))
        });
        in_layer || on_canvas
    }

    fn set_live(&self, text: &str) {
        self.live.set_text_content(None);
        self.live.set_text_content(Some(text));
    }

    // Review buttons and fields are siblings of the course tree. Delegate
    // events once, keeping native Tab and text editing inside the browser.
    fn install_review_listeners(&mut self) {
        for kind in ["focusin", "click", "input", "keydown", "keyup"] {
            let ctx = self.ctx.clone();
            let host = self.review_host.clone();
            let keys = self.review_keys.clone();
            let handler = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
                event.stop_propagation();
                let Some(node) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                    return;
                };
                match kind {
                    "keydown"
                        if host.has_attribute("data-placing")
                            && node.get_attribute("data-review").as_deref() == Some("add") =>
                    {
                        let Some(key) = event.dyn_ref::<KeyboardEvent>() else {
                            return;
                        };
                        let key_code = match key.key().as_str() {
                            "ArrowLeft" => egui::Key::ArrowLeft,
                            "ArrowRight" => egui::Key::ArrowRight,
                            "ArrowUp" => egui::Key::ArrowUp,
                            "ArrowDown" => egui::Key::ArrowDown,
                            "Enter" => egui::Key::Enter,
                            "Escape" => egui::Key::Escape,
                            _ => return,
                        };
                        event.prevent_default();
                        if let Ok(mut queue) = keys.try_borrow_mut() {
                            queue.push((key_code, key.shift_key()));
                        }
                    }
                    // Enter in the single-line name field asks to save the
                    // name (the field's own review_control reports it);
                    // Escape anywhere in the review layer (including inside
                    // the name input) asks the app to close the active box.
                    "keydown" => {
                        let Some(key) = event.dyn_ref::<KeyboardEvent>() else {
                            return;
                        };
                        match crate::review::review_control_keydown(
                            node.get_attribute("data-review").as_deref(),
                            &key.key(),
                        ) {
                            crate::review::ReviewControlKeyAction::SubmitName => {
                                event.prevent_default();
                                let _ = node.set_attribute("enter", "");
                            }
                            crate::review::ReviewControlKeyAction::Escape => {
                                event.prevent_default();
                                if let Ok(mut queue) = keys.try_borrow_mut() {
                                    queue.push((egui::Key::Escape, false));
                                }
                            }
                            crate::review::ReviewControlKeyAction::None => return,
                        }
                    }
                    "click" | "input" | "focusin" => {
                        let _ = node.set_attribute(kind, "");
                    }
                    _ => return,
                }
                ctx.request_repaint();
            });
            add(
                self.review_host.unchecked_ref(),
                kind,
                handler,
                &mut self.listeners,
            );
        }
    }

    pub fn review_keys(&self) -> Vec<(egui::Key, bool)> {
        self.review_keys
            .try_borrow_mut()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }

    pub fn review_mode(&self, title: &str, placing: bool) {
        let _ = self.review_host.set_attribute("aria-label", title);
        if placing {
            let _ = self.review_host.set_attribute("data-placing", "");
        } else {
            let _ = self.review_host.remove_attribute("data-placing");
        }
    }

    pub fn review_control(
        &mut self,
        key: &str,
        label: &str,
        response: &egui::Response,
        value: Option<&mut String>,
        focus: bool,
    ) -> bool {
        self.review_control_inner(key, label, response, value, focus, None, None)
    }

    /// A review checkbox: reports activation like [`Self::review_control`]
    /// and carries its checked state to assistive technology.
    pub fn review_control_checked(
        &mut self,
        key: &str,
        label: &str,
        response: &egui::Response,
        checked: bool,
    ) -> bool {
        self.review_control_inner(
            key,
            label,
            response,
            None,
            false,
            Some(("checkbox", checked)),
            None,
        )
    }

    /// A review radio choice: as [`Self::review_control_checked`] with the
    /// radio role.
    pub fn review_control_radio(
        &mut self,
        key: &str,
        label: &str,
        response: &egui::Response,
        checked: bool,
    ) -> bool {
        self.review_control_inner(
            key,
            label,
            response,
            None,
            false,
            Some(("radio", checked)),
            None,
        )
    }

    /// A review field or button inside a modal dialog (the name prompt):
    /// its node lives inside a `<div role="dialog" aria-modal="true">`
    /// container so assistive technology treats the prompt as modal while
    /// the `<input>` keeps its native `textbox` role.
    pub fn review_control_dialog(
        &mut self,
        key: &str,
        dialog_label: &str,
        label: &str,
        response: &egui::Response,
        value: Option<&mut String>,
        focus: bool,
    ) -> bool {
        self.review_control_inner(key, label, response, value, focus, None, Some(dialog_label))
    }

    #[allow(clippy::too_many_arguments)]
    fn review_control_inner(
        &mut self,
        key: &str,
        label: &str,
        response: &egui::Response,
        value: Option<&mut String>,
        focus: bool,
        checked: Option<(&'static str, bool)>,
        dialog: Option<&str>,
    ) -> bool {
        let spec = crate::review::review_control_spec(
            key,
            value.is_some(),
            checked.map(|(role, _)| role),
            dialog.is_some(),
        );
        let parent: Element = if let Some(dialog_label) = dialog {
            let container = if let Some(el) = self.review_dialog.clone() {
                el
            } else {
                let Ok(el) = self.document.create_element("div") else {
                    return false;
                };
                let _ = el.set_attribute("role", "dialog");
                let _ = el.set_attribute("aria-modal", "true");
                let _ = el.set_attribute("data-review-dialog", "name");
                let _ = self.review_host.append_child(&el);
                self.review_dialog = Some(el.clone());
                el
            };
            let _ = container.set_attribute("aria-label", dialog_label);
            self.review_dialog_seen = true;
            container
        } else {
            self.review_host.clone()
        };
        let node = if let Some(node) = self.review_nodes.get(key) {
            if node.parent_element().as_ref() != Some(&parent) {
                let _ = parent.append_child(node);
            }
            node.clone()
        } else {
            let Ok(node) = self.document.create_element(spec.tag) else {
                return false;
            };
            let _ = node.set_attribute("data-review", key);
            if spec.tag == "article" {
                let _ = node.set_attribute("tabindex", "0");
            }
            let _ = parent.append_child(&node);
            self.review_nodes.insert(key.to_owned(), node.clone());
            node
        };
        self.review_seen.insert(key.to_owned());
        if spec.tag == "span" && node.text_content().as_deref() != Some(label) {
            node.set_text_content(Some(label));
        }
        let _ = node.set_attribute("aria-label", label);
        if let Some((role, state)) = checked {
            let _ = node.set_attribute("role", role);
            let _ = node.set_attribute("aria-checked", crate::review::checked_attr(state));
        }
        let entered = node.has_attribute("enter");
        if entered {
            let _ = node.remove_attribute("enter");
        }
        let rect = response.rect;
        let _ = node.set_attribute(
            "style",
            &format!(
                "position:absolute;left:{}px;top:{}px;width:{}px;height:{}px",
                rect.left(),
                rect.top(),
                rect.width(),
                rect.height()
            ),
        );
        if response.enabled() {
            let _ = node.remove_attribute("disabled");
        } else {
            let _ = node.set_attribute("disabled", "");
        }
        if let Some(text) = value {
            if node.has_attribute("input") {
                let _ = node.remove_attribute("input");
                if let Some(new) = element_value(&node) {
                    *text = new;
                    self.ctx.request_repaint();
                }
            } else if element_value(&node).as_deref() != Some(text.as_str()) {
                set_element_value(&node, text);
            }
        }
        // A disabled node (egui's first sizing pass) cannot take focus;
        // the app keeps asking on later frames until it can.
        if focus
            && response.enabled()
            && let Some(el) = node.dyn_ref::<HtmlElement>()
        {
            focus_without_scroll(el);
        }
        if node.has_attribute("focusin") {
            let _ = node.remove_attribute("focusin");
            response.scroll_to_me(None);
        }
        if self.document.active_element().as_ref() == Some(&node) {
            response.ctx.layer_painter(response.layer_id).rect_stroke(
                rect.expand(2.0),
                3.0,
                egui::Stroke::new(2.0, egui::Color32::LIGHT_BLUE),
                egui::StrokeKind::Outside,
            );
        }
        let clicked = node.has_attribute("click");
        if clicked {
            let _ = node.remove_attribute("click");
            self.ctx.request_repaint();
        }
        // Enter in the name field is reported on its own (see
        // `take_review_entered`): a mouse click into the field also sets
        // the click attribute, and the app must not save on that.
        if entered {
            self.review_entered = true;
        }
        clicked && response.enabled()
    }

    /// Whether Enter was pressed in the name field since the last call.
    pub fn take_review_entered(&mut self) -> bool {
        std::mem::replace(&mut self.review_entered, false)
    }

    fn install_listeners(&mut self) {
        let Some(target) = self.root.clone().dyn_into::<web_sys::EventTarget>().ok() else {
            return;
        };

        let events = Rc::clone(&self.events);
        let roles = Rc::clone(&self.roles);
        let ctx = self.ctx.clone();
        let focus_in = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            let Some(element) = event
                .target()
                .and_then(|target| target.dyn_into::<Element>().ok())
            else {
                return;
            };
            let key = element.get_attribute("data-cc-key").unwrap_or_default();
            let target = roles
                .try_borrow()
                .ok()
                .and_then(|map| map.get(&key).cloned())
                .and_then(|(_, target)| target);
            if let Some(target) = target
                && let Ok(mut queue) = events.try_borrow_mut()
            {
                queue.push(ExternalFocus::Focused(target));
                ctx.request_repaint();
            }
        });
        add(&target, "focusin", focus_in, &mut self.listeners);

        let events = Rc::clone(&self.events);
        let root = self.root.clone();
        let reconciling = Rc::clone(&self.reconciling);
        let ctx = self.ctx.clone();
        let focus_out = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            if reconciling.get() {
                return;
            }
            let related = event
                .dyn_into::<FocusEvent>()
                .ok()
                .and_then(|event| event.related_target())
                .and_then(|target| target.dyn_into::<web_sys::Node>().ok());
            let stays_inside = related
                .as_ref()
                .is_some_and(|node| root.contains(Some(node)));
            if !stays_inside && let Ok(mut queue) = events.try_borrow_mut() {
                queue.push(ExternalFocus::Blurred);
                ctx.request_repaint();
            }
        });
        add(&target, "focusout", focus_out, &mut self.listeners);

        let events = Rc::clone(&self.events);
        let roles = Rc::clone(&self.roles);
        let ctx = self.ctx.clone();
        let click = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            let Some(element) = event
                .target()
                .and_then(|target| target.dyn_into::<Element>().ok())
            else {
                return;
            };
            // A radio option reports through `change`, with its exact value.
            if element.has_attribute(RADIO_VALUE_ATTR) {
                return;
            }
            let key = element.get_attribute("data-cc-key").unwrap_or_default();
            let Some((role, target)) = roles
                .try_borrow()
                .ok()
                .and_then(|map| map.get(&key).cloned())
            else {
                return;
            };
            if matches!(
                role,
                AccessRole::Button
                    | AccessRole::Radio
                    | AccessRole::Checkbox
                    | AccessRole::RadioGroup
                    | AccessRole::Link
                    | AccessRole::Tab
                    | AccessRole::ListItem
            ) && let Some(target) = target
                && let Ok(mut queue) = events.try_borrow_mut()
            {
                // Keep checkbox state driven by `AccessTree` so refused toggles
                // (e.g. hotspot marker cap or review mode) cannot leave the DOM
                // checked when the tree is unchanged.
                if role == AccessRole::Checkbox {
                    event.prevent_default();
                }
                queue.push(ExternalFocus::Activated(target));
                ctx.request_repaint();
            }
        });
        add(&target, "click", click, &mut self.listeners);

        let events = Rc::clone(&self.events);
        let roles = Rc::clone(&self.roles);
        let ctx = self.ctx.clone();
        let input = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            let Some(element) = event
                .target()
                .and_then(|target| target.dyn_into::<Element>().ok())
            else {
                return;
            };
            let key = element.get_attribute("data-cc-key").unwrap_or_default();
            let role = roles
                .try_borrow()
                .ok()
                .and_then(|map| map.get(&key).map(|(role, _)| *role));
            let value = match role {
                Some(AccessRole::TextBox) => element
                    .clone()
                    .dyn_into::<HtmlInputElement>()
                    .ok()
                    .map(|input| input.value()),
                Some(AccessRole::TextArea) => element_value(&element),
                _ => None,
            };
            if let Some(value) = value
                && let Ok(mut queue) = events.try_borrow_mut()
            {
                queue.push(ExternalFocus::Text(value));
                ctx.request_repaint();
            }
        });
        add(&target, "input", input, &mut self.listeners);

        let events = Rc::clone(&self.events);
        let roles = Rc::clone(&self.roles);
        let force_sync = Rc::clone(&self.force_sync);
        let ctx = self.ctx.clone();
        let change = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            let Some(element) = event
                .target()
                .and_then(|target| target.dyn_into::<Element>().ok())
            else {
                return;
            };
            let key = element.get_attribute("data-cc-key").unwrap_or_default();
            let Some((role, target)) = roles
                .try_borrow()
                .ok()
                .and_then(|map| map.get(&key).cloned())
            else {
                return;
            };
            if role == AccessRole::RadioGroup {
                force_sync.set(true);
                let checked = element
                    .dyn_ref::<HtmlInputElement>()
                    .is_some_and(|input| input.checked());
                if checked
                    && let Some(value) = element.get_attribute(RADIO_VALUE_ATTR)
                    && let Some(FocusTarget::Object(object)) = target
                    && let Ok(mut queue) = events.try_borrow_mut()
                {
                    queue.push(ExternalFocus::RadioSelect { object, value });
                    ctx.request_repaint();
                }
                return;
            }
            if role == AccessRole::Radio {
                let checked = element
                    .dyn_ref::<HtmlInputElement>()
                    .is_none_or(|input| input.checked());
                if checked
                    && let Some(target) = target
                    && let Ok(mut queue) = events.try_borrow_mut()
                {
                    let event = ExternalFocus::Activated(target);
                    if !queue.contains(&event) {
                        queue.push(event);
                        ctx.request_repaint();
                    }
                }
                return;
            }
            if role != AccessRole::Select {
                return;
            }
            let Some(target) = target else {
                return;
            };
            let FocusTarget::MatchRow(left) = target else {
                return;
            };
            let Some(select) = element.dyn_into::<HtmlSelectElement>().ok() else {
                return;
            };
            let value = select.value();
            let right = (!value.is_empty()).then_some(value);
            if let Ok(mut queue) = events.try_borrow_mut() {
                queue.push(ExternalFocus::Match { left, right });
                ctx.request_repaint();
            }
        });
        add(&target, "change", change, &mut self.listeners);

        let events = Rc::clone(&self.events);
        let roles = Rc::clone(&self.roles);
        let drag_held = Rc::clone(&self.drag_held);
        let ctx = self.ctx.clone();
        let keydown = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            let Some(keyboard) = event.dyn_into::<KeyboardEvent>().ok() else {
                return;
            };
            let Some(element) = keyboard
                .target()
                .and_then(|target| target.dyn_into::<Element>().ok())
            else {
                return;
            };
            let key = element.get_attribute("data-cc-key").unwrap_or_default();
            let Some((role, target)) = roles
                .try_borrow()
                .ok()
                .and_then(|map| map.get(&key).cloned())
            else {
                return;
            };
            let Some(target) = target else {
                return;
            };
            let Some(mapped) = map_dom_key(&keyboard.key()) else {
                return;
            };
            // The browser owns every radio key (arrows, Space, Enter, Home, End);
            // forwarding them would move the selection but not DOM focus.
            if element.has_attribute(RADIO_VALUE_ATTR) && radio_key_stays_native(mapped) {
                return;
            }
            let command = keyboard.ctrl_key() || keyboard.alt_key() || keyboard.meta_key();
            match dom_key_action(role, &key, &target, mapped, drag_held.get(), command) {
                DomKeyAction::Ignore => {}
                DomKeyAction::Forward => {
                    keyboard.prevent_default();
                    if let Ok(mut queue) = events.try_borrow_mut() {
                        queue.push(ExternalFocus::Key {
                            key: mapped,
                            shift: keyboard.shift_key(),
                        });
                        ctx.request_repaint();
                    }
                }
                DomKeyAction::Activate => {
                    keyboard.prevent_default();
                    if let Ok(mut queue) = events.try_borrow_mut() {
                        queue.push(ExternalFocus::Activated(target));
                        ctx.request_repaint();
                    }
                }
            }
        });
        add(&target, "keydown", keydown, &mut self.listeners);
    }

    fn keep_eframe_text_agent_out(&mut self) {
        if let Some(canvas) = &self.canvas {
            hide_from_assistive_tech(canvas);
        }
        self.text_agent = self.canvas.as_ref().and_then(find_text_agent).or_else(|| {
            self.document
                .query_selector("input[autocapitalize='off']")
                .ok()
                .flatten()
                .and_then(|element| element.dyn_into::<HtmlInputElement>().ok())
        });
        if let Some(input) = &self.text_agent {
            hide_from_assistive_tech(input);
        }
    }

    fn reconcile(&mut self, tree: &AccessTree, transform: Option<SlideTransform>) {
        let mut roles = BTreeMap::new();
        let mut desired = BTreeSet::new();
        for node in &tree.nodes {
            desired.insert(node.key.clone());
            let element = match self.elements.get(&node.key).cloned() {
                Some(element) => element,
                None => {
                    let Some(element) = self.create_element(node) else {
                        continue;
                    };
                    let parent = self.parent_element(tree, node);
                    let _ = parent.append_child(&element);
                    self.elements.insert(node.key.clone(), element.clone());
                    element
                }
            };
            let _ = element.set_attribute("data-cc-key", &node.key);
            self.update_element(&element, node);
            apply_rect(&element, node, transform);
            roles.insert(node.key.clone(), (node.role, node.target.clone()));
        }

        self.reorder(tree);
        self.remove_extra(&desired);
        self.elements.retain(|key, _| desired.contains(key));
        if let Ok(mut map) = self.roles.try_borrow_mut() {
            *map = roles;
        }
        self.drag_held.set(drag_is_held(tree));
    }

    /// The parent a new node belongs under, resolved by [`dom_parent_key`].
    fn parent_element(&self, tree: &AccessTree, node: &AccessNode) -> Element {
        if let Some(element) = dom_parent_key(tree, node).and_then(|key| self.elements.get(key)) {
            return element.clone();
        }
        if node.role == AccessRole::Dialog {
            self.dialog_host.clone()
        } else {
            self.items.clone()
        }
    }

    fn create_element(&self, node: &AccessNode) -> Option<Element> {
        let name = match node.role {
            AccessRole::Heading => "h1",
            AccessRole::Text => "p",
            AccessRole::Image => "img",
            AccessRole::Button | AccessRole::Tab => "button",
            // Input sliders and dials get a native range control; the player's
            // own seek and volume sliders stay buttons.
            AccessRole::Slider => {
                if is_range_slider(node) {
                    "input"
                } else {
                    "button"
                }
            }
            AccessRole::Link => "a",
            AccessRole::Radio | AccessRole::Checkbox | AccessRole::TextBox => "input",
            AccessRole::TextArea => "textarea",
            AccessRole::RadioGroup => "fieldset",
            AccessRole::Select => "select",
            AccessRole::Table => "table",
            AccessRole::Row => "tr",
            AccessRole::Cell => "td",
            AccessRole::ColumnHeader => "th",
            AccessRole::Dialog
            | AccessRole::ListItem
            | AccessRole::Group
            | AccessRole::ChoiceRadioGroup
            | AccessRole::TabList => "div",
            AccessRole::Timer => "div",
            AccessRole::ProgressBar => "div",
        };
        let element = self.document.create_element(name).ok()?;
        match node.role {
            AccessRole::Image => {
                let _ = element.set_attribute("src", TRANSPARENT_IMAGE);
            }
            AccessRole::Dialog => {
                let _ = element.set_attribute("role", "dialog");
                let _ = element.set_attribute("aria-modal", "true");
                apply_dialog_attrs(&element, node);
            }
            AccessRole::Timer => {
                let _ = element.set_attribute("role", "timer");
                let _ = element.set_attribute("aria-label", &node.label);
            }
            AccessRole::ProgressBar => {
                let _ = element.set_attribute("role", "progressbar");
                let _ = element.set_attribute("aria-label", &node.label);
            }
            AccessRole::Link => {
                // An anchor without `href` is not in the tab order by itself.
                let _ = element.set_attribute("role", "link");
                let _ = element.set_attribute("tabindex", "0");
            }
            AccessRole::Button => {
                let _ = element.set_attribute("type", "button");
            }
            AccessRole::Tab => {
                let _ = element.set_attribute("type", "button");
                let _ = element.set_attribute("role", "tab");
            }
            AccessRole::ListItem => {
                let _ = element.set_attribute("role", "listitem");
                let _ = element.set_attribute("tabindex", "0");
            }
            AccessRole::Group => {
                let _ = element.set_attribute("role", "group");
            }
            AccessRole::ChoiceRadioGroup => {
                let _ = element.set_attribute("role", "radiogroup");
            }
            AccessRole::TabList => {
                let _ = element.set_attribute("role", "tablist");
            }
            AccessRole::Slider => {
                let _ = element.set_attribute("role", "slider");
                if is_range_slider(node) {
                    let _ = element.set_attribute("type", "range");
                } else {
                    let _ = element.set_attribute("type", "button");
                }
            }
            AccessRole::Radio => {
                let _ = element.set_attribute("type", "radio");
            }
            AccessRole::Checkbox => {
                let _ = element.set_attribute("type", "checkbox");
            }
            AccessRole::TextBox => {
                let _ = element.set_attribute("type", "text");
            }
            AccessRole::TextArea => {}
            AccessRole::RadioGroup => {
                // The child radio inputs are the Tab stops, not the fieldset.
                let _ = element.set_attribute("role", "radiogroup");
            }
            AccessRole::Table => {
                let _ = element.set_attribute("role", "table");
            }
            AccessRole::Row => {
                let _ = element.set_attribute("role", "row");
            }
            AccessRole::ColumnHeader => {
                let _ = element.set_attribute("scope", "col");
            }
            AccessRole::Heading => {
                let _ = element.set_attribute("tabindex", "-1");
            }
            AccessRole::Text | AccessRole::Select | AccessRole::Cell => {}
        }
        Some(element)
    }

    fn update_element(&mut self, element: &Element, node: &AccessNode) {
        match node.role {
            AccessRole::Heading | AccessRole::Text | AccessRole::Button | AccessRole::Link => {
                element.set_text_content(Some(&node.label));
            }
            AccessRole::Tab => {
                element.set_text_content(Some(&node.label));
                let selected = if node.pressed == Some(true) {
                    "true"
                } else {
                    "false"
                };
                let _ = element.set_attribute("aria-selected", selected);
            }
            AccessRole::ListItem => {
                element.set_text_content(Some(&node.label));
            }
            AccessRole::Slider => {
                let is_range = element.dyn_ref::<HtmlInputElement>().is_some();
                if is_range {
                    let _ = element.set_attribute("aria-label", &node.label);
                } else {
                    element.set_text_content(Some(&node.label));
                }
                if let Some(value) = &node.value {
                    let _ = element.set_attribute("aria-valuetext", value);
                    for (name, number) in &node.options {
                        let attribute = match name.as_str() {
                            "min" => "aria-valuemin",
                            "max" => "aria-valuemax",
                            "now" => "aria-valuenow",
                            _ => continue,
                        };
                        let _ = element.set_attribute(attribute, number);
                    }
                    if is_range {
                        let number = |wanted: &str| {
                            node.options
                                .iter()
                                .find(|(name, _)| name == wanted)
                                .map(|(_, number)| number.as_str())
                        };
                        let _ = element.set_attribute("step", "any");
                        for (attribute, wanted) in [("min", "min"), ("max", "max")] {
                            if let Some(number) = number(wanted) {
                                let _ = element.set_attribute(attribute, number);
                            }
                        }
                        if let Some(now) = number("now") {
                            set_element_value(element, now);
                        }
                    }
                }
            }
            AccessRole::Image => {
                if let Some(image) = element.dyn_ref::<web_sys::HtmlImageElement>() {
                    image.set_alt(&node.label);
                } else {
                    let _ = element.set_attribute("alt", &node.label);
                }
            }
            AccessRole::Radio | AccessRole::Checkbox => {
                let _ = element.set_attribute("aria-label", &node.label);
                if node.role == AccessRole::Radio {
                    match &node.radio_group {
                        Some(name) => {
                            let _ = element.set_attribute("name", name);
                        }
                        None => {
                            let _ = element.remove_attribute("name");
                        }
                    }
                }
                if let Some(input) = element.dyn_ref::<HtmlInputElement>() {
                    input.set_checked(node.checked.unwrap_or(false));
                }
            }
            AccessRole::TextBox => {
                let _ = element.set_attribute("aria-label", &node.label);
                if let Some(input) = element.dyn_ref::<HtmlInputElement>() {
                    let value = node.value.as_deref().unwrap_or_default();
                    if input.value() != value {
                        input.set_value(value);
                    }
                }
            }
            AccessRole::TextArea => {
                let _ = element.set_attribute("aria-label", &node.label);
                let value = node.value.as_deref().unwrap_or_default();
                if element_value(element).as_deref() != Some(value) {
                    set_element_value(element, value);
                }
            }
            AccessRole::RadioGroup => {
                let _ = element.set_attribute("aria-label", &node.label);
                if let Some(value) = &node.value {
                    let _ = element.set_attribute("data-cc-value", value);
                } else {
                    let _ = element.remove_attribute("data-cc-value");
                }
                self.sync_radio_children(element, node);
            }
            AccessRole::Select => {
                let _ = element.set_attribute("aria-label", &node.label);
                self.update_select(element, node);
            }
            AccessRole::Cell | AccessRole::ColumnHeader => {
                element.set_text_content(Some(&node.label));
            }
            AccessRole::Dialog => {
                let _ = element.set_attribute("role", "dialog");
                let _ = element.set_attribute("aria-modal", "true");
                apply_dialog_attrs(element, node);
            }
            AccessRole::Timer => {
                element.set_text_content(Some(node.value.as_deref().unwrap_or_default()));
            }
            AccessRole::ProgressBar => {
                let _ = element.set_attribute("aria-label", &node.label);
                if let Some(value) = &node.value {
                    let _ = element.set_attribute("aria-valuetext", value);
                }
                for (name, number) in &node.options {
                    let attribute = match name.as_str() {
                        "min" => "aria-valuemin",
                        "max" => "aria-valuemax",
                        "now" => "aria-valuenow",
                        _ => continue,
                    };
                    let _ = element.set_attribute(attribute, number);
                }
            }
            AccessRole::Table
            | AccessRole::Row
            | AccessRole::Group
            | AccessRole::ChoiceRadioGroup
            | AccessRole::TabList => {}
        }
        update_common_attributes(element, node);
        self.update_description(element, node);
    }

    fn update_description(&mut self, element: &Element, node: &AccessNode) {
        let _ = element.remove_attribute("aria-description");
        if let Some(ref id) = node.described_by {
            let _ = element.set_attribute("aria-describedby", id);
            if let Some(span) = self.desc_elements.remove(&node.key) {
                span.remove();
            }
            return;
        }
        match access_aria_description(node.role, node.value.as_deref(), node.hint.as_deref()) {
            Some(description) => {
                let id = dom_description_id(&node.key);
                let span = match self.desc_elements.get(&node.key).cloned() {
                    Some(span) => span,
                    None => {
                        let Ok(span) = self.document.create_element("span") else {
                            return;
                        };
                        let _ = span.set_attribute("id", &id);
                        let _ = self.descriptions.append_child(&span);
                        self.desc_elements.insert(node.key.clone(), span.clone());
                        span
                    }
                };
                if span.text_content().as_deref() != Some(description.as_str()) {
                    span.set_text_content(Some(&description));
                }
                let _ = element.set_attribute("aria-describedby", &id);
            }
            None => {
                let _ = element.remove_attribute("aria-describedby");
                if let Some(span) = self.desc_elements.remove(&node.key) {
                    span.remove();
                }
            }
        }
    }

    /// Keep one `<input type="radio">` per option inside the group's fieldset.
    fn sync_radio_children(&self, element: &Element, node: &AccessNode) {
        let desired = radio_children(node);
        let existing = existing_radio_pairs(element);
        if radio_children_need_rebuild(&existing, &desired) {
            while let Some(child) = element.first_child() {
                let _ = element.remove_child(&child);
            }
            for child in &desired {
                if let Ok(input) = self.document.create_element("input") {
                    let _ = input.set_attribute("type", "radio");
                    let _ = input.set_attribute("value", &child.value);
                    let _ = input.set_attribute(RADIO_VALUE_ATTR, &child.value);
                    let _ = element.append_child(&input);
                }
            }
        }
        let inputs = element.children();
        for (index, child) in desired.iter().enumerate() {
            let Some(input) = u32::try_from(index).ok().and_then(|i| inputs.item(i)) else {
                continue;
            };
            let _ = input.set_attribute("data-cc-key", &node.key);
            let _ = input.set_attribute("name", &child.name);
            let _ = input.set_attribute("aria-label", &child.label);
            if child.disabled {
                let _ = input.set_attribute("disabled", "");
            } else {
                let _ = input.remove_attribute("disabled");
            }
            if let Some(radio) = input.dyn_ref::<HtmlInputElement>()
                && radio.checked() != child.checked
            {
                radio.set_checked(child.checked);
            }
            if let Some(style) = element_style(&input) {
                let _ = style.set_property("position", "absolute");
                let _ = style.set_property("margin", "0");
                let _ = style.set_property("left", "0");
                let _ = style.set_property("width", "100%");
                let _ = style.set_property("top", &format!("{}%", child.top_percent));
                let _ = style.set_property("height", &format!("{}%", child.height_percent));
            }
        }
    }

    fn update_select(&self, element: &Element, node: &AccessNode) {
        let Some(select) = element.dyn_ref::<HtmlSelectElement>() else {
            return;
        };
        let current = option_pairs(select);
        if current != node.options {
            while let Some(child) = select.first_child() {
                let _ = select.remove_child(&child);
            }
            for (value, label) in &node.options {
                if let Ok(option) = self.document.create_element("option") {
                    let _ = option.set_attribute("value", value);
                    option.set_text_content(Some(label));
                    if let Some(option) = option.dyn_ref::<HtmlOptionElement>() {
                        option.set_value(value);
                    }
                    let _ = select.append_child(&option);
                }
            }
        }
        let value = node.value.as_deref().unwrap_or_default();
        if select.value() != value {
            select.set_value(value);
        }
    }

    fn reorder(&self, tree: &AccessTree) {
        let mut anchors: BTreeMap<(u8, String), Option<web_sys::Node>> = BTreeMap::new();
        for node in &tree.nodes {
            let Some(element) = self.elements.get(&node.key) else {
                continue;
            };
            let top_bucket = if node.role == AccessRole::Dialog {
                2
            } else {
                0
            };
            let (parent, anchor_key) = match dom_parent_key(tree, node) {
                Some(key) => match self.elements.get(key) {
                    Some(parent) => (parent.clone(), (1, key.to_owned())),
                    None => (self.top_level_parent(node), (top_bucket, String::new())),
                },
                None => (self.top_level_parent(node), (top_bucket, String::new())),
            };
            let anchor = anchors
                .entry(anchor_key)
                .or_insert_with(|| parent.first_child());
            let same = anchor
                .as_ref()
                .is_some_and(|current| current.is_same_node(Some(element)));
            if same {
                *anchor = element.next_sibling();
            } else {
                let _ = parent.insert_before(element, anchor.as_ref());
                *anchor = element.next_sibling();
            }
        }
    }

    fn top_level_parent(&self, node: &AccessNode) -> Element {
        if node.role == AccessRole::Dialog {
            self.dialog_host.clone()
        } else {
            self.items.clone()
        }
    }

    fn remove_extra(&mut self, desired: &BTreeSet<String>) {
        let mut extra = Vec::new();
        for (key, element) in &self.elements {
            if !desired.contains(key) {
                extra.push(element.clone());
            }
        }
        for element in extra {
            if let Some(parent) = element.parent_node() {
                let _ = parent.remove_child(&element);
            }
        }
        self.desc_elements.retain(|key, span| {
            if desired.contains(key) {
                true
            } else {
                span.remove();
                false
            }
        });
    }

    fn push_focus(&mut self, focus: &FocusManager, dom_owned: bool) {
        let focused = focus.focused().cloned();
        if !focus.keyboard_mode() {
            self.last_focused = focused;
            self.restore_focus = false;
            return;
        }
        if focused == self.last_focused && !self.restore_focus {
            return;
        }
        if !dom_owned && !self.restore_focus {
            self.last_focused = focused;
            return;
        }
        if let Some(target) = &focused
            && let Some(tree) = &self.previous
            && let Some(node) = tree
                .nodes
                .iter()
                .find(|node| node.target.as_ref() == Some(target))
            && let Some(element) = self.elements.get(&node.key)
        {
            // A radio group's fieldset is not focusable: focus its checked
            // option, or the first one when none is checked.
            let element = if node.role == AccessRole::RadioGroup {
                element
                    .query_selector("input:checked")
                    .ok()
                    .flatten()
                    .or_else(|| element.query_selector("input").ok().flatten())
                    .unwrap_or_else(|| element.clone())
            } else {
                element.clone()
            };
            if let Some(element) = element.dyn_ref::<HtmlElement>() {
                focus_without_scroll(element);
            }
            self.restore_focus = false;
        }
        self.last_focused = focused;
    }
}

fn apply_dialog_attrs(element: &Element, node: &AccessNode) {
    let attrs = a11y_dialog::dialog_dom_attrs(node);
    match &attrs.aria_labelledby {
        Some(id) => {
            let _ = element.set_attribute("aria-labelledby", id);
            let _ = element.remove_attribute("aria-label");
        }
        None => {
            let _ = element.remove_attribute("aria-labelledby");
            if let Some(label) = &attrs.aria_label {
                let _ = element.set_attribute("aria-label", label);
            } else {
                let _ = element.remove_attribute("aria-label");
            }
        }
    }
    match &attrs.aria_describedby {
        Some(id) => {
            let _ = element.set_attribute("aria-describedby", id);
        }
        None => {
            let _ = element.remove_attribute("aria-describedby");
        }
    }
    match attrs.tabindex {
        Some(tabindex) => {
            let _ = element.set_attribute("tabindex", tabindex);
        }
        None => {
            let _ = element.remove_attribute("tabindex");
        }
    }
}

fn update_common_attributes(element: &Element, node: &AccessNode) {
    match dom_element_id(&node.key) {
        Some(id) => {
            let _ = element.set_attribute("id", &id);
        }
        None => {
            let _ = element.remove_attribute("id");
        }
    }
    match &node.labelled_by {
        Some(id) => {
            let _ = element.set_attribute("aria-labelledby", id);
        }
        None => {
            let _ = element.remove_attribute("aria-labelledby");
        }
    }
    // An input with no keyboard target is disabled, behind a modal layer or
    // out of reach: draw it disabled instead of live and focusable.
    if node.is_disabled_input() {
        let _ = element.set_attribute("disabled", "");
        let _ = element.set_attribute("aria-disabled", "true");
        let _ = element.set_attribute("tabindex", "-1");
    } else {
        let _ = element.remove_attribute("disabled");
        if node.disabled {
            let _ = element.set_attribute("aria-disabled", "true");
        } else {
            let _ = element.remove_attribute("aria-disabled");
        }
        if node.role == AccessRole::Heading {
            let _ = element.set_attribute("tabindex", "-1");
        } else if element.get_attribute("tabindex").as_deref() == Some("-1") {
            let _ = element.remove_attribute("tabindex");
        }
    }
    if node.current {
        let _ = element.set_attribute("aria-current", "page");
    } else {
        let _ = element.remove_attribute("aria-current");
    }
    if let Some(pressed) = access_aria_pressed(node.role, node.pressed, node.checked) {
        let _ = element.set_attribute("aria-pressed", if pressed { "true" } else { "false" });
    } else {
        let _ = element.remove_attribute("aria-pressed");
    }
    if let Some(expanded) = node.expanded {
        let _ = element.set_attribute("aria-expanded", if expanded { "true" } else { "false" });
    } else {
        let _ = element.remove_attribute("aria-expanded");
    }
}

fn add(
    target: &web_sys::EventTarget,
    name: &str,
    closure: Closure<dyn FnMut(Event)>,
    listeners: &mut Vec<Closure<dyn FnMut(Event)>>,
) {
    let function: &js_sys::Function = closure.as_ref().unchecked_ref();
    if target
        .add_event_listener_with_callback(name, function)
        .is_ok()
    {
        listeners.push(closure);
    }
}

fn hide_from_assistive_tech(element: &Element) {
    let _ = element.set_attribute("aria-hidden", "true");
    let _ = element.set_attribute("tabindex", "-1");
}

fn element_style(element: &Element) -> Option<web_sys::CssStyleDeclaration> {
    element.dyn_ref::<HtmlElement>().map(HtmlElement::style)
}

fn find_text_agent(canvas: &HtmlCanvasElement) -> Option<HtmlInputElement> {
    let mut node = canvas.next_sibling();
    while let Some(current) = node {
        if let Ok(input) = current.clone().dyn_into::<HtmlInputElement>()
            && input.type_() == "text"
        {
            return Some(input);
        }
        node = current.next_sibling();
    }
    let parent = canvas.parent_node()?;
    let children = parent.child_nodes();
    for index in 0..children.length() {
        if let Some(child) = children.item(index)
            && let Ok(input) = child.dyn_into::<HtmlInputElement>()
            && input.type_() == "text"
        {
            return Some(input);
        }
    }
    None
}

/// The `(value, label)` of each radio input already inside a group's fieldset.
fn existing_radio_pairs(element: &Element) -> Vec<(String, String)> {
    let children = element.children();
    let mut pairs = Vec::new();
    for index in 0..children.length() {
        if let Some(child) = children.item(index) {
            pairs.push((
                child.get_attribute("value").unwrap_or_default(),
                child.get_attribute("aria-label").unwrap_or_default(),
            ));
        }
    }
    pairs
}

fn option_pairs(select: &HtmlSelectElement) -> Vec<(String, String)> {
    let children = select.children();
    let mut options = Vec::new();
    for index in 0..children.length() {
        let Some(child) = children.item(index) else {
            continue;
        };
        let Some(option) = child.dyn_ref::<HtmlOptionElement>() else {
            continue;
        };
        let label = option.text_content().unwrap_or_default();
        options.push((option.value(), label));
    }
    options
}

fn set_host_inert(element: &Element, inert: bool) {
    if inert {
        if !element.has_attribute("inert") {
            let _ = element.set_attribute("inert", "");
        }
        if element.get_attribute("aria-hidden").as_deref() != Some("true") {
            let _ = element.set_attribute("aria-hidden", "true");
        }
    } else {
        if element.has_attribute("inert") {
            let _ = element.remove_attribute("inert");
        }
        if element.has_attribute("aria-hidden") {
            let _ = element.remove_attribute("aria-hidden");
        }
    }
}

fn apply_rect(element: &Element, node: &AccessNode, transform: Option<SlideTransform>) {
    let style = element_style(element);
    let Some(style) = style else {
        return;
    };
    let _ = style.set_property("position", "absolute");
    let _ = style.set_property("box-sizing", "border-box");
    let _ = style.set_property("margin", "0");
    let _ = style.set_property("padding", "0");
    if a11y_dialog::is_overlay_container_role(node.role) {
        let _ = style.set_property("left", "0");
        let _ = style.set_property("top", "0");
        let _ = style.set_property("width", "100%");
        let _ = style.set_property("height", "100%");
        let _ = style.set_property("pointer-events", "none");
        return;
    }
    let rect = if node.screen {
        node.rect
    } else {
        transform.map_or(node.rect, |transform| transform.to_screen_rect(node.rect))
    };
    let rect = if rect.min.x.is_finite()
        && rect.min.y.is_finite()
        && rect.width().is_finite()
        && rect.height().is_finite()
        && rect.width() >= 0.0
        && rect.height() >= 0.0
    {
        rect
    } else {
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1.0, 1.0))
    };
    let _ = style.set_property("left", &format!("{}px", rect.min.x));
    let _ = style.set_property("top", &format!("{}px", rect.min.y));
    let _ = style.set_property("width", &format!("{}px", rect.width()));
    let _ = style.set_property("height", &format!("{}px", rect.height()));
}

/// Read an `<input>`/`<textarea>`'s `value` without the textarea web-sys type.
fn element_value(element: &Element) -> Option<String> {
    js_sys::Reflect::get(element.as_ref(), &JsValue::from_str("value"))
        .ok()
        .and_then(|value| value.as_string())
}

/// Write an `<input>`/`<textarea>`'s `value`.
fn set_element_value(element: &Element, value: &str) {
    let _ = js_sys::Reflect::set(
        element.as_ref(),
        &JsValue::from_str("value"),
        &JsValue::from_str(value),
    );
}

fn focus_without_scroll(element: &HtmlElement) {
    let options = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &options,
        &JsValue::from_str("preventScroll"),
        &JsValue::from_bool(true),
    );
    let Some(function) = js_sys::Reflect::get(element.as_ref(), &JsValue::from_str("focus"))
        .ok()
        .and_then(|value| value.dyn_into::<js_sys::Function>().ok())
    else {
        return;
    };
    let _ = function.call1(element.as_ref(), options.as_ref());
}

impl Drop for AccessLayer {
    fn drop(&mut self) {
        self.root.remove();
    }
}
