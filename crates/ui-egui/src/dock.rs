//! The editor's panels in a `craft_ui::docking` workspace (M37 step 1).
//!
//! On by default (Preferences › Appearance › Docked panels): the slides panel, the
//! canvas, the timeline and the Properties panel are dock panels the user can move, stack,
//! tab, float, close and reopen (View › Panels). The canvas is protected: it stays
//! docked and open. The arrangement is saved in the app's preferences through
//! [`crate::EditorRequest::SaveLayout`]; the fixed egui panels remain when docking
//! is turned off.
//!
//! Docking rather than `craft_ui::panes`: CourseCraft stacks panels (Properties over
//! Slide Layers) and tabs them (Timeline, States, Notes), which panes don't do.
//!
//! The Course Map has a workspace of its own (`workspaces.rs`): the map and Properties.

use craft_ui::docking::{
    Action, DockArea, DockContent, DockStyle, Group, Layout, Node, PanelLimits, Permissions, Side,
    Workspace,
};
use craft_ui::layout::{SplitAxis, SplitSize};
use egui::{Rect, Ui, vec2};
use serde::{Deserialize, Serialize};

use crate::{BottomTab, Editor, PropertiesTab};

/// One dockable part of the editor window. Stable ids, saved in the preferences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Panel {
    Slides,
    Canvas,
    Timeline,
    /// The Properties panel: the selection's settings, first tab of the right column.
    Properties,
    /// The object states, a tab of the Timeline's group.
    States,
    /// Triggers, Variables and Question are tabs beside Properties.
    Triggers,
    Variables,
    Question,
    /// Slide Layers, under the right column's tab group.
    Layers,
    /// The slide's notes, a tab of the Timeline's group.
    Notes,
    /// The Grid and Guides panel (View › Show ↘).
    #[serde(rename = "grid_guides")]
    GridGuides,
    /// The dockable AI chat panel (AI › Agents › AI Panel).
    Ai,
    /// The review Comments panel (View › Comments).
    Comments,
    /// The Phone view panel (View › Panels › Phone view).
    Phone,
}

impl Panel {
    pub const ALL: [Panel; 14] = [
        Panel::Slides,
        Panel::Canvas,
        Panel::Timeline,
        Panel::States,
        Panel::Triggers,
        Panel::Variables,
        Panel::Question,
        Panel::Notes,
        Panel::Layers,
        Panel::Properties,
        Panel::GridGuides,
        Panel::Ai,
        Panel::Comments,
        Panel::Phone,
    ];

    /// The panels that open in the bottom group, in their tab order (Notes
    /// follows them in the default layout).
    pub const BOTTOM: [Panel; 2] = [Panel::Timeline, Panel::States];

    /// The panels of the Inspectors family (View › Panels › Properties).
    pub const INSPECTORS: [Panel; 1] = [Panel::Properties];

    /// The bottom tab this panel draws, if it is one.
    ///
    /// Docked, only Timeline and States are bottom tabs; Triggers, Variables
    /// and Question sit in the right column. With docking off all five are
    /// tabs of the fixed bottom area.
    #[must_use]
    pub fn bottom_tab(self, docked: bool) -> Option<BottomTab> {
        match self {
            Panel::Timeline => Some(BottomTab::Timeline),
            Panel::States => Some(BottomTab::States),
            Panel::Triggers if !docked => Some(BottomTab::Triggers),
            Panel::Variables if !docked => Some(BottomTab::Variables),
            Panel::Question if !docked => Some(BottomTab::Question),
            Panel::Triggers | Panel::Variables | Panel::Question => None,
            Panel::Slides
            | Panel::Canvas
            | Panel::Properties
            | Panel::Layers
            | Panel::Notes
            | Panel::GridGuides
            | Panel::Ai
            | Panel::Comments
            | Panel::Phone => None,
        }
    }

    /// The panel that draws `tab`.
    #[must_use]
    pub fn for_bottom_tab(tab: BottomTab) -> Panel {
        match tab {
            BottomTab::Timeline => Panel::Timeline,
            BottomTab::States => Panel::States,
            BottomTab::Triggers => Panel::Triggers,
            BottomTab::Variables => Panel::Variables,
            BottomTab::Question => Panel::Question,
        }
    }

    /// English tab label, looked up through `tl!` when drawn.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Panel::Slides => "Slides",
            Panel::Canvas => "Canvas",
            Panel::Timeline => "Timeline",
            Panel::Properties => "Properties",
            Panel::States => "States",
            Panel::Triggers => "Triggers",
            Panel::Variables => "Variables",
            Panel::Question => "Question",
            Panel::Layers => "Slide Layers",
            Panel::Notes => "Notes",
            Panel::GridGuides => "Grid and Guides",
            Panel::Ai => "AI",
            Panel::Comments => "Comments",
            Panel::Phone => "Phone view",
        }
    }

    #[must_use]
    pub fn permissions(self) -> Permissions {
        match self {
            // The canvas stays docked and open; panels may split beside it.
            Panel::Canvas => Permissions {
                accepts_splits: true,
                ..Permissions::PROTECTED
            },
            // View › Panels reopens them.
            Panel::Slides
            | Panel::Timeline
            | Panel::Properties
            | Panel::States
            | Panel::Triggers
            | Panel::Variables
            | Panel::Question
            | Panel::Layers
            | Panel::Notes
            | Panel::GridGuides
            | Panel::Ai
            | Panel::Comments
            | Panel::Phone => Permissions::default(),
        }
    }

    fn limits(self) -> PanelLimits {
        let min = match self {
            Panel::Slides => vec2(180.0, 160.0),
            Panel::Canvas => vec2(320.0, 200.0),
            Panel::Timeline | Panel::States | Panel::Notes => {
                vec2(320.0, crate::timeline::TIMELINE_PANEL_MIN_HEIGHT)
            }
            Panel::Layers => vec2(160.0, 120.0),
            // One minimum for the tabs of the right column: switching tabs never moves its edge.
            Panel::Properties
            | Panel::Triggers
            | Panel::Variables
            | Panel::Question
            | Panel::GridGuides
            | Panel::Ai
            | Panel::Comments
            | Panel::Phone => vec2(260.0, 200.0),
        };
        PanelLimits {
            min,
            ..PanelLimits::default()
        }
    }
}

/// Which outer edges of the editor shell are collapsed to slim rails / a one-line bar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollapsedEdges {
    #[serde(default)]
    pub left: bool,
    #[serde(default)]
    pub right: bool,
    #[serde(default)]
    pub bottom: bool,
}

impl CollapsedEdges {
    /// Whether `edge` is collapsed.
    #[must_use]
    pub fn is(&self, edge: CollapseEdge) -> bool {
        match edge {
            CollapseEdge::Left => self.left,
            CollapseEdge::Right => self.right,
            CollapseEdge::Bottom => self.bottom,
        }
    }

    /// Set whether `edge` is collapsed.
    pub fn set(&mut self, edge: CollapseEdge, collapsed: bool) {
        match edge {
            CollapseEdge::Left => self.left = collapsed,
            CollapseEdge::Right => self.right = collapsed,
            CollapseEdge::Bottom => self.bottom = collapsed,
        }
    }
}

/// One collapsible outer edge of the editor shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollapseEdge {
    Left,
    Right,
    Bottom,
}

/// Docking on or off, and the arrangement.
#[derive(Debug, Clone, PartialEq)]
pub struct DockState {
    /// Preferences › Appearance › Docked panels (also View › Docked Panels).
    pub enabled: bool,
    pub workspace: Workspace<Panel>,
    /// Where each panel's body was drawn last frame.
    pub rects: Vec<(Panel, Rect)>,
    /// The inspector last brought forward: when `ui.properties_tab` moves away
    /// from it through an explicit request (a ribbon button, a launcher), that
    /// panel is opened and activated; a passive selection sync only updates this.
    pub shown_inspector: PropertiesTab,
    /// An explicit inspector request is waiting: bring Properties forward on
    /// the next frame even if another of its tabs (Comments, AI, …) is showing.
    pub reveal_inspector_requested: bool,
    /// The bottom tab last brought forward, as `shown_inspector` for
    /// `ui.bottom_tab`.
    pub shown_bottom: BottomTab,
    /// Keys, text and clipboard events typed in a panel's own OS window that no
    /// widget there used: replayed into the main window's next frame so the
    /// editor's shortcuts work from a detached panel too.
    pub forwarded: Vec<egui::Event>,
    /// Which edges are collapsed to slim bars/rails.
    pub collapsed: CollapsedEdges,
    collapsed_left_panels: Vec<Panel>,
    collapsed_right_panels: Vec<Panel>,
    collapsed_bottom_panels: Vec<Panel>,
    /// The panels that were in front of their group when their edge collapsed:
    /// they come back in front.
    collapsed_in_front: Vec<Panel>,
    /// The window is low: panels start smaller and the slide gets the room
    /// (see [`crate::workspaces::follow_window`]).
    pub(crate) compact: bool,
    /// The author's workspace, set aside while the Course Map has its own.
    pub(crate) aside: Option<Box<crate::workspaces::SetAside>>,
    /// How the Question tab came to be shown (see [`crate::workspaces::follow_question`]).
    pub(crate) question: crate::workspaces::QuestionTab,
}

impl Default for DockState {
    fn default() -> Self {
        Self {
            enabled: true,
            workspace: Workspace::new(default_layout()),
            rects: Vec::new(),
            shown_inspector: PropertiesTab::default(),
            reveal_inspector_requested: false,
            shown_bottom: BottomTab::default(),
            forwarded: Vec::new(),
            collapsed: CollapsedEdges::default(),
            collapsed_left_panels: Vec::new(),
            collapsed_right_panels: Vec::new(),
            collapsed_bottom_panels: Vec::new(),
            collapsed_in_front: Vec::new(),
            compact: false,
            aside: None,
            question: crate::workspaces::QuestionTab::default(),
        }
    }
}

impl DockState {
    /// Where `panel`'s body was drawn last frame.
    #[must_use]
    pub fn rect(&self, panel: Panel) -> Option<Rect> {
        self.rects
            .iter()
            .find(|(p, _)| *p == panel)
            .map(|(_, r)| *r)
    }

    /// Where the Properties panel was drawn last frame.
    #[must_use]
    pub fn inspector_rect(&self) -> Option<Rect> {
        self.rect(Panel::Properties)
    }
}

/// The ribbon and docking settings and the panel arrangement, as the app saves them.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutPrefs {
    /// The ribbon replaces the flat toolbar.
    pub ribbon: bool,
    /// The panels are docked (else the fixed panels).
    pub docked: bool,
    /// The saved `craft_ui::docking::Workspace`; `None` for the default.
    pub workspace: Option<serde_json::Value>,
    /// Which outer edges are collapsed to slim bars/rails.
    pub collapsed: CollapsedEdges,
    /// Pinned ribbon item ids on the Quick Access Toolbar (empty = built-in defaults only).
    pub quick_access: Vec<String>,
    /// The layout generation `workspace` was saved by (0 when absent, which counts as 1).
    /// A layout saved below [`LAYOUT_GENERATION`] is replaced by the default once.
    pub layout_generation: u32,
    /// Collapsed Properties sections and open More… links.
    pub sections: crate::properties::SectionPrefs,
}

impl Default for LayoutPrefs {
    fn default() -> Self {
        Self {
            ribbon: true,
            docked: true,
            workspace: None,
            collapsed: CollapsedEdges::default(),
            quick_access: Vec::new(),
            layout_generation: LAYOUT_GENERATION,
            sections: crate::properties::SectionPrefs::default(),
        }
    }
}

/// The layout generation this build saves. Generation 2 brought the Properties panel and
/// the scoped layout; generation 3 one full-height tab group at the right with Slide Layers
/// under it. A layout saved by an older build is replaced by the default once.
pub const LAYOUT_GENERATION: u32 = 3;

/// The status message shown once when an older saved layout is replaced by the default.
pub const LAYOUT_RESET_TOAST: &str =
    "Panel layout updated to the new arrangement. View › Reset Panel Layout restores it any time.";

/// A saved workspace and the generation it was saved by, fitted to today's panels. Returns
/// the workspace and whether a saved layout older than [`LAYOUT_GENERATION`] was replaced
/// by the default (rule 9's one-time exception).
#[must_use]
pub fn load_saved_workspace(
    saved: Option<&serde_json::Value>,
    generation: u32,
) -> (Workspace<Panel>, bool) {
    match saved {
        Some(_) if generation.max(1) < LAYOUT_GENERATION => {
            (Workspace::new(default_layout()), true)
        }
        _ => (load_workspace(saved), false),
    }
}

/// A saved workspace fitted to today's panels, or the default when it is
/// missing, does not parse or does not validate.
#[must_use]
pub fn load_workspace(saved: Option<&serde_json::Value>) -> Workspace<Panel> {
    let default = Workspace::new(default_layout());
    let Some(value) = saved else {
        return default;
    };
    let mut value = value.clone();
    forget_unknown_panels(&mut value);
    match serde_json::from_value::<Workspace<Panel>>(value) {
        Ok(mut workspace) if workspace.version <= Workspace::<Panel>::VERSION => {
            undock(&mut workspace.layout);
            if workspace.layout.validate().is_err() {
                log::warn!("saved panel layout ignored: its dock columns don't convert");
                return default;
            }
            workspace.reconcile(|_| true, |p: &Panel| p.permissions(), &default);
            workspace
        }
        Ok(_) | Err(_) => {
            log::warn!("saved panel layout ignored: it does not load in this version");
            default
        }
    }
}

/// Turn the dock columns of a layout saved by an older build into plain
/// splits of the same widths, so the outer edges take full-width drops.
pub fn undock(layout: &mut Layout<Panel>) {
    if let Some(root) = layout.root.take() {
        layout.root = undock_node(root);
    }
}

fn undock_node(node: Node<Panel>) -> Option<Node<Panel>> {
    match node {
        Node::Split {
            axis,
            size,
            first,
            second,
        } => match (undock_node(*first), undock_node(*second)) {
            (Some(first), Some(second)) => Some(Node::Split {
                axis,
                size,
                first: Box::new(first),
                second: Box::new(second),
            }),
            (Some(only), None) | (None, Some(only)) => Some(only),
            (None, None) => None,
        },
        Node::Dock { side, columns } => {
            // Columns run from the window edge inwards.
            let mut built: Option<Node<Panel>> = None;
            for column in columns.into_iter().rev() {
                let width = column.width;
                let Some(col) = column_node(column.groups) else {
                    continue;
                };
                built = Some(match (built, side) {
                    (None, _) => col,
                    (Some(inner), Side::Start) => Node::Split {
                        axis: SplitAxis::Horizontal,
                        size: SplitSize::FixedFirst(width),
                        first: Box::new(col),
                        second: Box::new(inner),
                    },
                    (Some(inner), _) => Node::Split {
                        axis: SplitAxis::Horizontal,
                        size: SplitSize::FixedSecond(width),
                        first: Box::new(inner),
                        second: Box::new(col),
                    },
                });
            }
            built
        }
        leaf => Some(leaf),
    }
}

/// A dock column's groups, top to bottom, as even vertical splits.
fn column_node(groups: Vec<Group<Panel>>) -> Option<Node<Panel>> {
    let mut nodes: Vec<Node<Panel>> = groups
        .into_iter()
        .map(|g| Node::Tabs {
            panels: g.panels,
            active: g.active,
        })
        .collect();
    let mut built = nodes.pop()?;
    let mut below = 1usize;
    while let Some(node) = nodes.pop() {
        below += 1;
        built = Node::Split {
            axis: SplitAxis::Vertical,
            size: SplitSize::Ratio(1.0 / below as f32),
            first: Box::new(node),
            second: Box::new(built),
        };
    }
    Some(built)
}

/// The docking profile: plain splits, with drop zones on each group's sides
/// and a band along every outer edge of the window, where a drop adds a
/// full-width row (top, bottom) or a full-height column (left, right).
#[cfg(test)]
pub(crate) fn dock_style(ui: &Ui) -> DockStyle {
    style(ui)
}

fn style(ui: &Ui) -> DockStyle {
    let mut style = DockStyle::from_ui(ui);
    if coursecraft_render::theme_mode(ui.ctx()) == coursecraft_render::ThemeMode::Light {
        let p = coursecraft_render::palette(ui.ctx());
        style.tab_background = p.app;
        style.active_background = p.raised;
    }
    style.side_edge_zones = true;
    style.new_dock_zones = false;
    style.right_to_left = crate::i18n::is_rtl();
    // craft-ui shrinks tabs that do not fit to a common width and cuts their names ("Pro…").
    // No tab narrower than the Properties panel's name: the tabs that still do not fit go to
    // craft-ui's "…" overflow menu, where every name is whole.
    let widest = Panel::INSPECTORS
        .iter()
        .map(|panel| {
            ui.painter()
                .layout_no_wrap(
                    tl!(panel.label()).to_owned(),
                    style.font.clone(),
                    style.text,
                )
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    style.min_tab_width = style.min_tab_width.max(widest + TAB_PADDING);
    style
}

/// craft-ui's horizontal padding inside every tab (its `TAB_PADDING`).
const TAB_PADDING: f32 = 24.0;

/// The saved id of every panel this build knows.
fn known_ids() -> Vec<serde_json::Value> {
    Panel::ALL
        .iter()
        .filter_map(|p| serde_json::to_value(p).ok())
        .collect()
}

/// Drop the panels this build does not know (a layout saved by a newer
/// version, or naming a panel this build removed) so the rest of the layout
/// still loads: they leave their tab groups and stacks, a closed one is
/// forgotten, and a place recorded against one is dropped. A group left empty
/// goes too: its split gives the space to its sibling and a floating window
/// holding nothing else closes.
pub fn forget_unknown_panels(value: &mut serde_json::Value) {
    use serde_json::Value;
    let known = known_ids();
    // Panel ids are snake_case; craft-ui's own enums (sides, placements) are
    // PascalCase, so a lowercase string that is not a known id is a panel.
    let unknown = |v: &Value| {
        v.as_str().is_some_and(|s| {
            s.chars().next().is_some_and(|c| c.is_ascii_lowercase())
                && s.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        }) && !known.contains(v)
    };
    fn mentions(v: &Value, unknown: &dyn Fn(&Value) -> bool) -> bool {
        match v {
            Value::Object(map) => map.values().any(|v| mentions(v, unknown)),
            Value::Array(items) => items.iter().any(|v| mentions(v, unknown)),
            other => unknown(other),
        }
    }
    fn walk(v: &mut Value, unknown: &dyn Fn(&Value) -> bool) {
        match v {
            Value::Object(map) => {
                if let Some(Value::Array(panels)) = map.get_mut("panels") {
                    panels.retain(|p| !unknown(p));
                    let last = panels.len().saturating_sub(1);
                    if let Some(active) = map.get_mut("active")
                        && active.as_u64().is_some_and(|a| a as usize > last)
                    {
                        *active = Value::from(last);
                    }
                }
                // A stack has no active index to repair: each entry keeps its own
                // `open` flag, and a stack left empty is pruned below.
                if let Some(Value::Array(entries)) = map.get_mut("entries") {
                    entries.retain(|entry| entry.get("panel").is_none_or(|p| !unknown(p)));
                }
                if let Some(Value::Array(hidden)) = map.get_mut("hidden") {
                    hidden.retain(|entry| !mentions(entry, unknown));
                }
                for (_, child) in map.iter_mut() {
                    walk(child, unknown);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|v| walk(v, unknown)),
            _ => {}
        }
    }
    walk(value, &unknown);
    if let Some(layout) = value.get_mut("layout") {
        prune_empty_groups(layout);
    }
}

/// Whether a saved node or floating window holds no panel: a tab group or
/// stack left empty, or a split of two of them.
fn is_empty_node(v: &serde_json::Value) -> bool {
    use serde_json::Value;
    let empty = |key: &str, node: &Value| {
        node.get(key)
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
    };
    if let Some(tabs) = v.get("Tabs") {
        return empty("panels", tabs);
    }
    if let Some(stack) = v.get("Stack") {
        return empty("entries", stack);
    }
    if let Some(split) = v.get("Split") {
        return [split.get("first"), split.get("second")]
            .into_iter()
            .all(|child| child.is_some_and(is_empty_node));
    }
    // A floating window: one group (`panels`), a stack of groups (`groups`) or a tree (`root`).
    if v.get("panels").is_some() {
        return empty("panels", v);
    }
    if let Some(Value::Array(groups)) = v.get("groups") {
        return groups.iter().all(|g| empty("panels", g));
    }
    v.get("root").is_some_and(is_empty_node)
}

/// Replace a split with an empty side by its other side, recursively.
fn prune_node(v: &mut serde_json::Value) {
    let Some(split) = v.get_mut("Split") else {
        return;
    };
    for key in ["first", "second"] {
        if let Some(child) = split.get_mut(key) {
            prune_node(child);
        }
    }
    let first_empty = split.get("first").is_some_and(is_empty_node);
    let second_empty = split.get("second").is_some_and(is_empty_node);
    let keep = match (first_empty, second_empty) {
        (true, false) => "second",
        (false, true) => "first",
        _ => return,
    };
    if let Some(kept) = split.get_mut(keep).map(serde_json::Value::take) {
        *v = kept;
    }
}

/// Drop the empty groups `forget_unknown_panels` left in a saved layout.
fn prune_empty_groups(layout: &mut serde_json::Value) {
    use serde_json::Value;
    if let Some(root) = layout.get_mut("root") {
        prune_node(root);
    }
    if let Some(Value::Array(floating)) = layout.get_mut("floating") {
        floating.retain(|window| !is_empty_node(window));
        for window in floating.iter_mut() {
            if let Some(root) = window.get_mut("root") {
                prune_node(root);
            }
            if let Some(Value::Array(groups)) = window.get_mut("groups") {
                groups.retain(|g| {
                    !g.get("panels")
                        .and_then(Value::as_array)
                        .is_some_and(Vec::is_empty)
                });
            }
        }
    }
}

/// Whether `panel` is shown in the workspace.
#[must_use]
pub fn is_open(editor: &Editor, panel: Panel) -> bool {
    editor.ui.dock.workspace.layout.contains(&panel)
}

/// Whether `panel`'s body is actually on screen: the active tab of its
/// group (or an open stack entry), not merely a tab sitting in a group
/// behind another panel. A minimized floating window shows no body.
#[must_use]
pub fn is_visible(editor: &Editor, panel: Panel) -> bool {
    let layout = &editor.ui.dock.workspace.layout;
    layout
        .root
        .as_ref()
        .is_some_and(|root| node_shows(root, panel))
        || layout
            .floating
            .iter()
            .any(|window| !window.minimized && node_shows(&window.root, panel))
}

fn node_shows(node: &Node<Panel>, panel: Panel) -> bool {
    match node {
        Node::Split { first, second, .. } => node_shows(first, panel) || node_shows(second, panel),
        Node::Tabs { panels, active } => panels.get(*active) == Some(&panel),
        Node::Stack { entries } => entries.iter().any(|e| e.open && e.panel == panel),
        Node::Dock { columns, .. } => columns.iter().any(|column| {
            !column.iconic
                && column
                    .groups
                    .iter()
                    .any(|g| !g.minimized && g.panels.get(g.active) == Some(&panel))
        }),
        _ => false,
    }
}

const BOTTOM_EDGE_PANELS: [Panel; 3] = [Panel::Timeline, Panel::States, Panel::Notes];

const RIGHT_EDGE_PANELS: [Panel; 7] = [
    Panel::Properties,
    Panel::Triggers,
    Panel::Question,
    Panel::Variables,
    Panel::Comments,
    Panel::Phone,
    Panel::Layers,
];

/// The panels of `edge` that close when it collapses.
fn edge_candidates(edge: CollapseEdge) -> &'static [Panel] {
    match edge {
        CollapseEdge::Left => &[Panel::Slides],
        CollapseEdge::Right => &RIGHT_EDGE_PANELS,
        CollapseEdge::Bottom => &BOTTOM_EDGE_PANELS,
    }
}

/// The panels that open when `edge` expands and none were recorded: the
/// default layout's, so Variables and Question stay closed.
fn edge_defaults(edge: CollapseEdge) -> &'static [Panel] {
    match edge {
        CollapseEdge::Left => &[Panel::Slides],
        CollapseEdge::Right => &[Panel::Properties, Panel::Triggers, Panel::Layers],
        CollapseEdge::Bottom => &BOTTOM_EDGE_PANELS,
    }
}

fn edge_for_panel(panel: Panel) -> Option<CollapseEdge> {
    match panel {
        Panel::Slides => Some(CollapseEdge::Left),
        Panel::Properties
        | Panel::Comments
        | Panel::Phone
        | Panel::Triggers
        | Panel::Variables
        | Panel::Question
        | Panel::Layers => Some(CollapseEdge::Right),
        Panel::Timeline | Panel::States | Panel::Notes => Some(CollapseEdge::Bottom),
        _ => None,
    }
}

fn edge_saved_panels_mut(dock: &mut DockState, edge: CollapseEdge) -> &mut Vec<Panel> {
    match edge {
        CollapseEdge::Left => &mut dock.collapsed_left_panels,
        CollapseEdge::Right => &mut dock.collapsed_right_panels,
        CollapseEdge::Bottom => &mut dock.collapsed_bottom_panels,
    }
}

/// Show or hide `panel` and nothing else: no edge, tab or saved choice follows.
pub(crate) fn set_open_raw(editor: &mut Editor, panel: Panel, open: bool) -> bool {
    let fallback = default_anchor(editor, panel);
    if let Err(err) = editor
        .ui
        .dock
        .workspace
        .set_visible(panel, open, fallback, |p: &Panel| p.permissions())
    {
        log::debug!("panel {panel:?} not changed: {err:?}");
    }
    is_open(editor, panel) == open
}

/// Collapse or expand `edge` (left, right, or bottom).
///
/// Always updates `workspace` (even when fixed panels are active) so toggling between
/// docked and fixed layouts never desynchronizes `dock.collapsed` from open dock panels.
/// Collapsing remembers which panels were open in `edge` and hides them through
/// `workspace.set_visible` so their split/tab positions are preserved; expanding
/// restores those panels (or the edge's default panel set if none were recorded).
pub fn set_edge_collapsed(editor: &mut Editor, edge: CollapseEdge, collapsed: bool) {
    crate::workspaces::follow_course_map(editor);
    if editor.ui.dock.collapsed.is(edge) == collapsed {
        return;
    }
    editor.ui.dock.collapsed.set(edge, collapsed);
    if collapsed {
        let open_panels: Vec<Panel> = edge_candidates(edge)
            .iter()
            .copied()
            .filter(|p| is_open(editor, *p))
            .collect();
        let in_front: Vec<Panel> = open_panels
            .iter()
            .copied()
            .filter(|p| is_visible(editor, *p))
            .collect();
        for panel in &open_panels {
            set_open_raw(editor, *panel, false);
        }
        editor
            .ui
            .dock
            .collapsed_in_front
            .retain(|p| edge_for_panel(*p) != Some(edge));
        editor.ui.dock.collapsed_in_front.extend(in_front);
        *edge_saved_panels_mut(&mut editor.ui.dock, edge) = open_panels;
    } else {
        let saved = std::mem::take(edge_saved_panels_mut(&mut editor.ui.dock, edge));
        let panels = if saved.is_empty() {
            edge_defaults(edge).to_vec()
        } else {
            saved
        };
        for panel in panels {
            set_open_raw(editor, panel, true);
        }
        let (mut in_front, rest): (Vec<Panel>, Vec<Panel>) =
            std::mem::take(&mut editor.ui.dock.collapsed_in_front)
                .into_iter()
                .partition(|p| edge_for_panel(*p) == Some(edge));
        editor.ui.dock.collapsed_in_front = rest;
        if in_front.is_empty() {
            // Nothing recorded (a saved layout loaded with the edge collapsed).
            in_front.push(match edge {
                CollapseEdge::Left => Panel::Slides,
                CollapseEdge::Right => Panel::Properties,
                CollapseEdge::Bottom => match Panel::for_bottom_tab(editor.ui.bottom_tab) {
                    Panel::States => Panel::States,
                    _ => Panel::Timeline,
                },
            });
        }
        for panel in in_front {
            if is_open(editor, panel) {
                apply(editor, vec![Action::Activate { panel }]);
            }
        }
    }
}

/// Reconcile `dock.workspace` against `dock.collapsed` after loading saved preferences.
///
/// Clears any stale saved panel lists and hides panels belonging to edges marked collapsed
/// (for example when `prefs.workspace` fell back to `default_layout()` while `prefs.collapsed`
/// has collapsed edges).
pub fn reconcile_collapsed(editor: &mut Editor) {
    editor.ui.dock.collapsed_left_panels.clear();
    editor.ui.dock.collapsed_right_panels.clear();
    editor.ui.dock.collapsed_bottom_panels.clear();
    editor.ui.dock.collapsed_in_front.clear();
    for edge in [
        CollapseEdge::Left,
        CollapseEdge::Right,
        CollapseEdge::Bottom,
    ] {
        if !editor.ui.dock.collapsed.is(edge) {
            continue;
        }
        let open_panels: Vec<Panel> = edge_candidates(edge)
            .iter()
            .copied()
            .filter(|p| is_open(editor, *p))
            .collect();
        for panel in &open_panels {
            set_open_raw(editor, *panel, false);
        }
        *edge_saved_panels_mut(&mut editor.ui.dock, edge) = open_panels;
    }
}

/// Toggle whether `edge` is collapsed.
pub fn toggle_edge_collapsed(editor: &mut Editor, edge: CollapseEdge) {
    let next = !editor.ui.dock.collapsed.is(edge);
    set_edge_collapsed(editor, edge, next);
}

/// Show or hide one panel (View › Panels). Shown panels come back where they
/// were closed; the canvas can't be hidden.
pub fn set_open(editor: &mut Editor, panel: Panel, open: bool) {
    crate::workspaces::follow_course_map(editor);
    if panel == Panel::Question {
        crate::workspaces::question_asked(editor, open);
    }
    if open {
        // Only un-collapse the edge (and forget its saved panels) once the
        // panel really opened; a refused open keeps the collapsed state intact.
        if set_open_raw(editor, panel, true)
            && let Some(edge) = edge_for_panel(panel)
        {
            editor.ui.dock.collapsed.set(edge, false);
            edge_saved_panels_mut(&mut editor.ui.dock, edge).clear();
        }
    } else {
        set_open_raw(editor, panel, false);
    }
}

/// Where a panel with no recorded place opens: the tabs of the right column
/// (Properties, Triggers, Question, Variables, Comments) and the tools panels join
/// each other as tabs. With none of them open the panel opens as a new split on the
/// right edge (`None`).
fn default_anchor(editor: &Editor, panel: Panel) -> Option<Panel> {
    let order: &[Panel] = match panel {
        Panel::Triggers | Panel::Question | Panel::Variables => {
            &[Panel::Triggers, Panel::Properties, Panel::Question]
        }
        Panel::Properties | Panel::Comments | Panel::Phone | Panel::GridGuides | Panel::Ai => {
            &[Panel::Properties, Panel::Triggers, Panel::Question]
        }
        // No anchor: the canvas accepts no tabs, so naming it would refuse the
        // open. `None` opens a new split on the right edge of the workspace.
        _ => &[],
    };
    order
        .iter()
        .copied()
        .find(|p| *p != panel && is_open(editor, *p))
}

/// Open `panel` if it is closed, then make it the active tab of its group.
pub fn reveal(editor: &mut Editor, panel: Panel) {
    crate::workspaces::follow_course_map(editor);
    if let Some(edge) = edge_for_panel(panel)
        && editor.ui.dock.collapsed.is(edge)
    {
        set_edge_collapsed(editor, edge, false);
    }
    if is_open(editor, panel) {
        apply(editor, vec![Action::Activate { panel }]);
    } else {
        set_open(editor, panel, true);
    }
}

/// View › Reset Panel Layout: the default arrangement, every panel open.
pub fn reset(editor: &mut Editor) {
    // In the Course Map this resets the workspace set aside and the map's own.
    editor.ui.dock.aside = None;
    editor.ui.dock.question = crate::workspaces::QuestionTab::default();
    editor.ui.dock.collapsed_in_front.clear();
    editor.ui.dock.workspace = Workspace::new(default_layout());
    editor.ui.dock.collapsed = CollapsedEdges::default();
    editor.ui.dock.collapsed_left_panels.clear();
    editor.ui.dock.collapsed_right_panels.clear();
    editor.ui.dock.collapsed_bottom_panels.clear();
}

/// Today's arrangement: slides at the left; the canvas over Timeline, States and Notes,
/// which take the whole width under it; at the right one tab group (Properties, Triggers,
/// and Question on a question slide) over Slide Layers. Variables starts closed. Every part
/// is a plain split (no dock columns), so a panel dropped on an outer edge of the window
/// takes the whole width or height there (`style`).
#[must_use]
pub fn default_layout() -> Layout<Panel> {
    let tabs = |panels: Vec<Panel>| Box::new(Node::Tabs { panels, active: 0 });
    let right = Node::Split {
        axis: SplitAxis::Vertical,
        size: SplitSize::FixedSecond(LAYERS_HEIGHT),
        first: tabs(vec![Panel::Properties, Panel::Triggers]),
        second: tabs(vec![Panel::Layers]),
    };
    let centre = Node::Split {
        axis: SplitAxis::Vertical,
        size: SplitSize::FixedSecond(BOTTOM_HEIGHT),
        first: tabs(vec![Panel::Canvas]),
        second: tabs(BOTTOM_EDGE_PANELS.to_vec()),
    };
    Layout {
        root: Some(Node::Split {
            axis: SplitAxis::Horizontal,
            size: SplitSize::FixedFirst(SLIDES_WIDTH),
            first: tabs(vec![Panel::Slides]),
            second: Box::new(Node::Split {
                axis: SplitAxis::Horizontal,
                size: SplitSize::FixedSecond(crate::PROPERTIES_PANEL_WIDTH),
                first: Box::new(centre),
                second: Box::new(right),
            }),
        }),
        floating: Vec::new(),
    }
}

/// The default height of the bottom panel and width of the slide list, and what they are in
/// a low window.
pub(crate) const BOTTOM_HEIGHT: f32 = 220.0;
pub(crate) const BOTTOM_HEIGHT_COMPACT: f32 = 188.0;
pub(crate) const SLIDES_WIDTH: f32 = 220.0;
pub(crate) const SLIDES_WIDTH_COMPACT: f32 = 180.0;

/// Height of Slide Layers under the right column's tabs: its tab, four rows and the footer.
const LAYERS_HEIGHT: f32 = 196.0;

/// The button that folds the bottom panel to one line. Docked, it stands at the end of the
/// group's tab strip ([`Content::group_header`]), one place for every tab, so the panels
/// draw it only with docking off.
pub(crate) fn show_bottom_collapse_button(editor: &mut Editor, ui: &mut Ui) {
    if !editor.ui.dock.enabled {
        bottom_collapse_button(editor, ui);
    }
}

fn bottom_collapse_button(editor: &mut Editor, ui: &mut Ui) {
    if crate::widgets::icon_button(
        ui,
        coursecraft_render::Icon::CaretDown,
        tl!("Collapse bottom panel"),
    )
    .clicked()
    {
        set_edge_collapsed(editor, CollapseEdge::Bottom, true);
    }
}

/// Room for the tab strip's collapse button.
const STRIP_BUTTON_WIDTH: f32 = 32.0;

/// Header strip of a bottom panel without a header of its own: the collapse button with
/// docking off, nothing when docked.
pub(crate) fn show_bottom_collapse_header(editor: &mut Editor, ui: &mut Ui) {
    if editor.ui.dock.enabled {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    egui::Frame::NONE
        .fill(p.panel)
        .inner_margin(egui::Margin::symmetric(
            coursecraft_render::PANEL_MARGIN as i8,
            2,
        ))
        .show(ui, |ui| {
            ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                show_bottom_collapse_button(editor, ui);
            });
        });
}

/// The margin at the left and right of a docked panel body (DESIGN.md, Well spaced).
fn side_margin() -> egui::Frame {
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(
        coursecraft_render::PANEL_MARGIN as i8,
        0,
    ))
}

/// A panel that has nothing to show here says why.
fn panel_note(ui: &mut Ui, text: &str) {
    let p = coursecraft_render::palette(ui.ctx());
    egui::Frame::NONE
        .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
        .show(ui, |ui| {
            ui.add(egui::Label::new(egui::RichText::new(text).color(p.text_secondary)).wrap());
        });
}

/// How many triggers the Triggers panel lists: those of the selected layer, else the slide's.
pub(crate) fn trigger_count(editor: &Editor) -> usize {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return 0;
    };
    match &editor.selection.layer {
        Some(id) => slide.layer(id).map_or(0, |layer| layer.triggers.len()),
        None => slide.triggers.len(),
    }
}

struct Content<'a> {
    editor: &'a mut Editor,
    rects: Vec<(Panel, Rect)>,
}

/// The text `panel`'s tab hands to the tab strip.
#[cfg(test)]
pub(crate) fn tab_text(editor: &mut Editor, ui: &Ui, panel: Panel) -> egui::WidgetText {
    let mut content = Content {
        editor,
        rects: Vec::new(),
    };
    let logical = content.logical_label(&panel);
    let font = style(ui).font;
    content.label(ui, &panel, &logical, &font, egui::Color32::PLACEHOLDER)
}

impl DockContent<Panel> for Content<'_> {
    fn body(&mut self, ui: &mut Ui, panel: &Panel) {
        if *panel == Panel::Canvas && self.editor.ui.dock.collapsed.bottom {
            // The folded bottom panel is one line under the canvas, as wide as the panel was.
            show_collapsed_bottom_bar(self.editor, ui);
        }
        self.rects.push((*panel, ui.available_rect_before_wrap()));
        // A detached panel is a window of its own, with a focus of its own.
        self.editor.panel_field_focused |= ui.ctx().egui_wants_keyboard_input();
        // Canvas and Timeline keep left-to-right content geometry.
        if matches!(panel, Panel::Canvas | Panel::Timeline) {
            match panel {
                Panel::Canvas => self.editor.canvas_body(ui),
                Panel::Timeline => {
                    side_margin().show(ui, |ui| self.editor.timeline_body(ui));
                }
                _ => {}
            }
            return;
        }
        crate::i18n::column(ui, |ui| match panel {
            Panel::Slides => self.editor.slides_body(ui),
            Panel::Canvas | Panel::Timeline => {}
            Panel::Properties => self.editor.inspector_body(ui, true),
            Panel::GridGuides | Panel::Ai => {
                crate::panels::body(self.editor, ui, *panel);
            }
            Panel::Layers => {
                if self.editor.is_component_view() {
                    panel_note(ui, tl!("Components have no layers."));
                } else if self.editor.ui.master_view {
                    panel_note(ui, tl!("Slide masters have no layers."));
                } else {
                    self.editor.layers_body(ui);
                }
            }
            Panel::Notes => crate::properties::show_notes_panel(self.editor, ui),
            Panel::Comments => crate::comments_panel::show(self.editor, ui),
            Panel::Phone => crate::phone_view::show(self.editor, ui),
            Panel::States => {
                if let Some(tab) = panel.bottom_tab(true) {
                    self.editor.bottom_tab_body(ui, tab);
                }
            }
            // The right column: no bottom collapse button.
            Panel::Triggers | Panel::Variables | Panel::Question => {
                if let Some(tab) = panel.bottom_tab(false) {
                    self.editor.bottom_tab_body(ui, tab);
                }
            }
        });
    }

    fn logical_label(&self, panel: &Panel) -> String {
        tl!(panel.label()).to_owned()
    }

    /// The Triggers tab says how many triggers the slide (or layer) has.
    fn label(
        &mut self,
        ui: &Ui,
        panel: &Panel,
        logical: &str,
        font: &egui::FontId,
        _color: egui::Color32,
    ) -> egui::WidgetText {
        let text = match (panel, trigger_count(self.editor)) {
            (Panel::Triggers, n) if n > 0 => crate::i18n::translate_with(
                "Triggers {n}",
                &[("n", &crate::i18n::format_integer(n))],
            ),
            _ => logical.to_owned(),
        };
        // Laid out here: craft-ui then cuts it only when it is really wider than its tab. Plain
        // text is cut again at the exact width it was measured at, and a rounding difference at
        // some screen scales would shorten a name that fits.
        ui.painter()
            .layout_no_wrap(text, font.clone(), egui::Color32::PLACEHOLDER)
            .into()
    }

    fn group_header_width(&self, panels: &[Panel], _: &Panel, floating: bool, _: f32) -> f32 {
        let folds = !floating && panels.iter().any(|p| BOTTOM_EDGE_PANELS.contains(p));
        if folds { STRIP_BUTTON_WIDTH } else { 0.0 }
    }

    fn group_header(&mut self, ui: &mut Ui, _: &[Panel], _: &Panel, _: bool) {
        ui.with_layout(crate::i18n::trailing_layout(), |ui| {
            ui.add_space(2.0);
            bottom_collapse_button(self.editor, ui);
        });
    }

    fn permissions(&self, panel: &Panel) -> Permissions {
        panel.permissions()
    }

    fn limits(&self, panel: &Panel) -> PanelLimits {
        panel.limits()
    }
}

/// Flip a horizontal [`SplitSize`] when mirroring a split between LTR and RTL.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn mirror_split_size(size: SplitSize) -> SplitSize {
    match size {
        SplitSize::Ratio(r) => SplitSize::Ratio((1.0 - r).clamp(0.05, 0.95)),
        SplitSize::FixedFirst(px) => SplitSize::FixedSecond(px),
        SplitSize::FixedSecond(px) => SplitSize::FixedFirst(px),
    }
}

/// Mirror horizontal splits in a dock tree so `Slides` moves to the right and
/// `Properties` / `Triggers` move to the left in RTL, while leaving the saved
/// canonical layout untouched.
fn mirror_node(node: &Node<Panel>) -> Node<Panel> {
    match node {
        Node::Split {
            axis: SplitAxis::Horizontal,
            size,
            first,
            second,
        } => Node::Split {
            axis: SplitAxis::Horizontal,
            size: mirror_split_size(*size),
            first: Box::new(mirror_node(second)),
            second: Box::new(mirror_node(first)),
        },
        Node::Split {
            axis: SplitAxis::Vertical,
            size,
            first,
            second,
        } => Node::Split {
            axis: SplitAxis::Vertical,
            size: *size,
            first: Box::new(mirror_node(first)),
            second: Box::new(mirror_node(second)),
        },
        other => other.clone(),
    }
}

pub(crate) fn mirror_layout(layout: &Layout<Panel>) -> Layout<Panel> {
    Layout {
        root: layout.root.as_ref().map(mirror_node),
        floating: layout.floating.clone(),
    }
}

fn mirror_zone(zone: craft_ui::docking::Zone) -> craft_ui::docking::Zone {
    use craft_ui::docking::Zone;
    match zone {
        Zone::Left => Zone::Right,
        Zone::Right => Zone::Left,
        other => other,
    }
}

fn mirror_placement(
    placement: craft_ui::docking::Placement<Panel>,
) -> craft_ui::docking::Placement<Panel> {
    use craft_ui::docking::Placement;
    match placement {
        Placement::Split(zone) => Placement::Split(mirror_zone(zone)),
        Placement::SplitSized { zone, size, outer } => Placement::SplitSized {
            zone: mirror_zone(zone),
            size: mirror_split_size(size),
            outer: mirror_split_size(outer),
        },
        Placement::Edge(zone) => Placement::Edge(mirror_zone(zone)),
        other => other,
    }
}

/// Translate `ResizeSplit` paths and horizontal `Zone`s back from the mirrored
/// RTL view to the canonical saved layout.
pub(crate) fn unmirror_actions(
    actions: Vec<Action<Panel>>,
    canonical: &Layout<Panel>,
) -> Vec<Action<Panel>> {
    actions
        .into_iter()
        .map(|action| match action {
            Action::ResizeSplit { path, size } => {
                let mut unmirrored_path = Vec::with_capacity(path.len());
                let mut node = canonical.root.as_ref();
                for step in path {
                    match node {
                        Some(Node::Split {
                            axis,
                            first,
                            second,
                            ..
                        }) => {
                            let is_h = *axis == SplitAxis::Horizontal;
                            let real_step = if is_h { !step } else { step };
                            unmirrored_path.push(real_step);
                            node = Some(if real_step { second } else { first });
                        }
                        _ => {
                            unmirrored_path.push(step);
                            node = None;
                        }
                    }
                }
                let size = if matches!(
                    node,
                    Some(Node::Split {
                        axis: SplitAxis::Horizontal,
                        ..
                    })
                ) {
                    mirror_split_size(size)
                } else {
                    size
                };
                Action::ResizeSplit {
                    path: unmirrored_path,
                    size,
                }
            }
            Action::Move {
                panel,
                anchor,
                placement,
            } => Action::Move {
                panel,
                anchor,
                placement: mirror_placement(placement),
            },
            Action::OpenAt {
                panel,
                anchor,
                placement,
            } => Action::OpenAt {
                panel,
                anchor,
                placement: mirror_placement(placement),
            },
            other => other,
        })
        .collect()
}

/// Draw the docked panels into `ui` (the space between the top and bottom bars)
/// and apply the user's layout changes.
pub fn show(editor: &mut Editor, ui: &mut Ui) {
    crate::workspaces::follow_course_map(editor);
    crate::workspaces::follow_window(editor, ui.ctx().content_rect().height());
    crate::workspaces::follow_question(editor);
    reveal_inspector(editor);
    reveal_bottom_tab(editor);
    crate::panels::follow_work(editor);
    let style = style(ui);
    let canonical = &editor.ui.dock.workspace.layout;
    let layout = if style.right_to_left {
        mirror_layout(canonical)
    } else {
        canonical.clone()
    };
    let canonical_for_actions = style.right_to_left.then(|| canonical.clone());
    let mut content = Content {
        editor,
        rects: Vec::new(),
    };
    let output = DockArea::new(egui::Id::unique("coursecraft_dock")).show_content(
        ui,
        &layout,
        &style,
        &mut content,
    );
    let Content { editor, rects } = content;
    editor.ui.dock.rects = rects;
    editor.ui.dock.forwarded.extend(output.forwarded_events);
    let actions = match canonical_for_actions {
        Some(ref canon) => unmirror_actions(output.actions, canon),
        None => output.actions,
    };
    if actions
        .iter()
        .any(|a| matches!(a, Action::Activate { .. } | Action::Close { .. }))
    {
        editor.flush_pending_edits();
    }
    follow_activated_bottom_tab(editor, &actions);
    let question_open = is_open(editor, Panel::Question);
    apply(editor, actions);
    if question_open && !is_open(editor, Panel::Question) {
        crate::workspaces::question_asked(editor, false);
    }
    if let Some(err) = output.error {
        log::debug!("dock gesture refused: {err:?}");
    }
    record_timeline(editor, ui);
}

/// Replay the keys a detached panel's OS window passed on (see
/// [`DockState::forwarded`]) into this frame's input, before the shortcuts read it.
pub fn replay_forwarded(editor: &mut Editor, ctx: &egui::Context) {
    if editor.ui.dock.forwarded.is_empty() {
        return;
    }
    let events = std::mem::take(&mut editor.ui.dock.forwarded);
    ctx.input_mut(|i| i.events.extend(events));
}

/// Apply layout changes through the workspace, all or none.
pub fn apply(editor: &mut Editor, actions: Vec<Action<Panel>>) {
    if actions.is_empty() {
        return;
    }
    if actions
        .iter()
        .any(|a| matches!(a, Action::Activate { .. } | Action::Close { .. }))
    {
        editor.flush_panel_edits();
    }
    if let Err(err) = editor
        .ui
        .dock
        .workspace
        .apply_all(actions, |p: &Panel| p.permissions())
    {
        log::debug!("dock change refused: {err:?}");
    }
}

/// Keep the timeline's rect and focus up to date, as its fixed panel does.
fn record_timeline(editor: &mut Editor, ui: &Ui) {
    let rect = editor.ui.dock.rect(Panel::Timeline);
    editor.ui.timeline.panel_rect = rect;
    if let Some(rect) = rect {
        editor.ui.timeline.panel_height = rect.height();
        // A floating timeline sets its own focus from its body (its pointer is in
        // that window's coordinates, not the main window's). A press in the main
        // window can only mean the timeline in its own OS window lost focus.
        let floating = editor
            .ui
            .dock
            .workspace
            .layout
            .floating
            .iter()
            .find(|w| w.contains(&Panel::Timeline));
        match floating {
            None => {
                if ui.input(|i| i.pointer.primary_pressed())
                    && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
                {
                    editor.ui.timeline.focused = rect.contains(pos);
                }
            }
            Some(window) if window.native.is_some() => {
                if ui.input(|i| i.pointer.primary_pressed()) {
                    editor.ui.timeline.focused = false;
                }
            }
            Some(_) => {}
        }
    }
}

/// Bring the Properties panel forward when `ui.properties_tab` changed since
/// the last frame: opened if closed, then made the active tab of its group.
/// Passive tab syncs (selection auto-sync, comment jumps) update
/// `shown_inspector` directly so they never reopen a closed Properties panel
/// or bury a sibling tab (Comments, AI, …). Any other unrequested tab change
/// also skips activating while Properties sits open behind a sibling tab.
pub fn reveal_inspector(editor: &mut Editor) {
    let tab = editor.ui.properties_tab;
    let requested = editor.ui.dock.reveal_inspector_requested;
    if editor.ui.dock.shown_inspector == tab && !requested {
        return;
    }
    editor.ui.dock.reveal_inspector_requested = false;
    editor.ui.dock.shown_inspector = tab;
    if !requested && is_open(editor, Panel::Properties) {
        return;
    }
    if editor.ui.dock.collapsed.right {
        set_edge_collapsed(editor, CollapseEdge::Right, false);
    }
    let panel = Panel::Properties;
    if !is_open(editor, panel) {
        set_open(editor, panel, true);
    }
    apply(editor, vec![Action::Activate { panel }]);
}

/// Ask for the inspector `tab`: it becomes the current one and, with docking on, comes forward
/// at the start of the next frame even when it was already current but closed or behind
/// another panel's tab (`N98`). The reveal waits for the next frame, as the panels are being
/// drawn now.
pub fn request_properties_tab(editor: &mut Editor, tab: PropertiesTab) {
    crate::workspaces::follow_course_map(editor);
    if editor.ui.dock.collapsed.right {
        set_edge_collapsed(editor, CollapseEdge::Right, false);
    }
    editor.ui.properties_tab = tab;
    editor.ui.dock.reveal_inspector_requested = true;
    if editor.ui.dock.shown_inspector == tab {
        // Forget what was brought forward, so that `reveal_inspector` acts again.
        editor.ui.dock.shown_inspector = if tab == PropertiesTab::Slide {
            PropertiesTab::Object
        } else {
            PropertiesTab::Slide
        };
    }
}

/// Ask for the bottom `tab`: as [`request_properties_tab`], for the bottom panels (`N98`).
pub fn request_bottom_tab(editor: &mut Editor, tab: BottomTab) {
    crate::workspaces::follow_course_map(editor);
    // Docked, Triggers, Variables and Question live in the right column; with
    // docking off every bottom tab lives in the fixed bottom area.
    let panel = Panel::for_bottom_tab(tab);
    let edge = if panel.bottom_tab(editor.ui.dock.enabled).is_some() {
        CollapseEdge::Bottom
    } else {
        edge_for_panel(panel).unwrap_or(CollapseEdge::Bottom)
    };
    if editor.ui.dock.collapsed.is(edge) {
        set_edge_collapsed(editor, edge, false);
    }
    editor.ui.bottom_tab = tab;
    if editor.ui.dock.shown_bottom == tab {
        // Forget what was brought forward, so that `reveal_bottom_tab` acts
        // again next frame (opening the panel when it was closed).
        editor.ui.dock.shown_bottom = if tab == BottomTab::Timeline {
            BottomTab::States
        } else {
            BottomTab::Timeline
        };
    }
}

/// Bring the bottom panel `ui.bottom_tab` names forward when it changed since
/// the last frame (a menu item, Find, a states shortcut): opened if closed,
/// then made the active tab of its group.
pub fn reveal_bottom_tab(editor: &mut Editor) {
    let tab = editor.ui.bottom_tab;
    if editor.ui.dock.shown_bottom == tab {
        return;
    }
    editor.ui.dock.shown_bottom = tab;
    reveal(editor, Panel::for_bottom_tab(tab));
}

/// A click on a bottom panel's dock tab makes it the current bottom tab, so
/// the shortcuts that act on one tab (C adds a cue point on the timeline)
/// follow the user's choice.
fn follow_activated_bottom_tab(editor: &mut Editor, actions: &[Action<Panel>]) {
    // `bottom_tab(false)`: Triggers, Variables and Question also set the current tab when docked.
    for action in actions {
        if let Action::Activate { panel } = action
            && let Some(tab) = panel.bottom_tab(false)
        {
            editor.ui.bottom_tab = tab;
            editor.ui.dock.shown_bottom = tab;
        }
    }
}

/// Height of the collapsed bottom one-line bar and width of the collapsed side rails.
pub const COLLAPSED_BAR_SIZE: f32 = 28.0;

/// Draw the collapsed bottom one-line bar with an expand button and clickable tab chips.
pub fn show_collapsed_bottom_bar(editor: &mut Editor, ui: &mut Ui) -> Rect {
    let p = coursecraft_render::palette(ui.ctx());
    egui::Panel::bottom("editor_collapsed_bottom")
        .exact_size(COLLAPSED_BAR_SIZE)
        .resizable(false)
        .frame(
            egui::Frame::NONE
                .fill(p.panel)
                .inner_margin(egui::Margin::symmetric(6, 1)),
        )
        .show_separator_line(true)
        .show(ui, |ui| {
            ui.with_layout(crate::i18n::row_layout(), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if crate::widgets::icon_button(
                    ui,
                    coursecraft_render::Icon::CaretUp,
                    tl!("Expand bottom panel"),
                )
                .clicked()
                {
                    set_edge_collapsed(editor, CollapseEdge::Bottom, false);
                }
                for panel in BOTTOM_EDGE_PANELS {
                    if folded_tab(ui, tl!(panel.label())).clicked() {
                        set_edge_collapsed(editor, CollapseEdge::Bottom, false);
                        match panel.bottom_tab(editor.ui.dock.enabled) {
                            Some(tab) => request_bottom_tab(editor, tab),
                            None if editor.ui.dock.enabled => reveal(editor, panel),
                            // Docking off, the notes are in Properties › Slide.
                            None => request_properties_tab(editor, PropertiesTab::Slide),
                        }
                    }
                }
                if editor.ui.dock.enabled {
                    return;
                }
                // The fixed bottom area holds these tabs too.
                let mut tabs = vec![BottomTab::Triggers, BottomTab::Variables];
                if !editor.ui.master_view {
                    tabs.push(BottomTab::Question);
                }
                for tab in tabs {
                    if folded_tab(ui, tl!(tab.name())).clicked() {
                        set_edge_collapsed(editor, CollapseEdge::Bottom, false);
                        request_bottom_tab(editor, tab);
                    }
                }
                if !editor.ui.master_view && folded_tab(ui, tl!("Layers")).clicked() {
                    set_edge_collapsed(editor, CollapseEdge::Bottom, false);
                }
            });
        })
        .response
        .rect
}

/// A tab name on the folded bottom panel's line.
fn folded_tab(ui: &mut Ui, label: &str) -> egui::Response {
    let p = coursecraft_render::palette(ui.ctx());
    let resp = ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .size(coursecraft_render::SIZE_CAPTION)
                .color(p.text_secondary),
        )
        .fill(egui::Color32::TRANSPARENT)
        .min_size(vec2(24.0, 24.0)),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    resp
}

/// Draw the collapsed left slim rail with an expand chevron and Scenes button (mirrors to right in RTL).
pub fn show_collapsed_left_rail(editor: &mut Editor, ui: &mut Ui) -> Rect {
    let p = coursecraft_render::palette(ui.ctx());
    craft_ui::direction::start_panel(ui, "editor_collapsed_left")
        .exact_size(COLLAPSED_BAR_SIZE)
        .resizable(false)
        .frame(
            egui::Frame::NONE
                .fill(p.panel)
                .inner_margin(egui::Margin::symmetric(1, 4)),
        )
        .show_separator_line(true)
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if crate::widgets::icon_button(
                    ui,
                    crate::i18n::mirror_icon(coursecraft_render::Icon::CaretRight),
                    tl!("Expand Scenes panel"),
                )
                .clicked()
                {
                    set_edge_collapsed(editor, CollapseEdge::Left, false);
                }
                if crate::widgets::icon_button(
                    ui,
                    coursecraft_render::Icon::Stack,
                    tl!("Expand Scenes panel"),
                )
                .clicked()
                {
                    set_edge_collapsed(editor, CollapseEdge::Left, false);
                }
            });
        })
        .response
        .rect
}

/// Draw the collapsed right slim rail with an expand chevron and Properties tab buttons (mirrors to left in RTL).
pub fn show_collapsed_right_rail(editor: &mut Editor, ui: &mut Ui) -> Rect {
    let p = coursecraft_render::palette(ui.ctx());
    craft_ui::direction::end_panel(ui, "editor_collapsed_right")
        .exact_size(COLLAPSED_BAR_SIZE)
        .resizable(false)
        .frame(
            egui::Frame::NONE
                .fill(p.panel)
                .inner_margin(egui::Margin::symmetric(1, 4)),
        )
        .show_separator_line(true)
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if crate::widgets::icon_button(
                    ui,
                    crate::i18n::mirror_icon(coursecraft_render::Icon::CaretLeft),
                    tl!("Expand Properties panel"),
                )
                .clicked()
                {
                    set_edge_collapsed(editor, CollapseEdge::Right, false);
                }
                ui.add_space(4.0);
                let tabs = [
                    (
                        PropertiesTab::Object,
                        coursecraft_render::Icon::SlidersHorizontal,
                    ),
                    (PropertiesTab::Animations, coursecraft_render::Icon::Sparkle),
                    (PropertiesTab::Slide, coursecraft_render::Icon::Presentation),
                ];
                for (tab, icon) in tabs {
                    let tip = crate::i18n::mirror_breadcrumbs(&craft_i18n::fmt(
                        tl!("Properties › {tab}"),
                        &[("tab", tl!(tab.name()))],
                    ));
                    if crate::widgets::icon_button(ui, icon, &tip).clicked() {
                        set_edge_collapsed(editor, CollapseEdge::Right, false);
                        request_properties_tab(editor, tab);
                    }
                }
                // With docking off the triggers and layers are in the bottom area.
                if !editor.ui.dock.enabled {
                    return;
                }
                for (panel, icon) in [
                    (Panel::Triggers, coursecraft_render::Icon::Lightning),
                    (Panel::Layers, coursecraft_render::Icon::Stack),
                ] {
                    if crate::widgets::icon_button(ui, icon, tl!(panel.label())).clicked() {
                        set_edge_collapsed(editor, CollapseEdge::Right, false);
                        reveal(editor, panel);
                    }
                }
            });
        })
        .response
        .rect
}
