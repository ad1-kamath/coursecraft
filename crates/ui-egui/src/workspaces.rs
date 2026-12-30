//! What the panels show without being asked (`docs/ui/panels.md`): the Course Map's own
//! workspace, and the Question tab that comes with a question slide.

use craft_ui::docking::{Action, Layout, Node, Workspace};
use craft_ui::layout::{SplitAxis, SplitSize};

use crate::Editor;
use crate::dock::{self, CollapsedEdges, DockState, Panel};

/// The author's panels while the Course Map is the active view.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SetAside {
    workspace: Workspace<Panel>,
    collapsed: CollapsedEdges,
}

impl DockState {
    /// The author's own panel arrangement: the one to save, also while the Course Map
    /// shows its own.
    #[must_use]
    pub fn own_workspace(&self) -> &Workspace<Panel> {
        self.aside
            .as_ref()
            .map_or(&self.workspace, |aside| &aside.workspace)
    }

    /// The edges the author collapsed, as [`DockState::own_workspace`].
    #[must_use]
    pub fn own_collapsed(&self) -> &CollapsedEdges {
        self.aside
            .as_ref()
            .map_or(&self.collapsed, |aside| &aside.collapsed)
    }
}

/// The Course Map's workspace: the map, with the slide's properties at the right.
fn map_layout() -> Layout<Panel> {
    let tab = |panel| {
        Box::new(Node::Tabs {
            panels: vec![panel],
            active: 0,
        })
    };
    Layout {
        root: Some(Node::Split {
            axis: SplitAxis::Horizontal,
            size: SplitSize::FixedSecond(crate::PROPERTIES_PANEL_WIDTH),
            first: tab(Panel::Canvas),
            second: tab(Panel::Properties),
        }),
        floating: Vec::new(),
    }
}

/// Set the author's panels aside when the Course Map opens, and put them back exactly
/// when it closes. Every way to open a panel calls this first, so a panel asked for on
/// the way out of the map opens in the author's workspace.
pub(crate) fn follow_course_map(editor: &mut Editor) {
    let in_map = editor.ui.story_view && editor.ui.dock.enabled;
    let dock = &mut editor.ui.dock;
    if in_map && dock.aside.is_none() {
        dock.aside = Some(Box::new(SetAside {
            workspace: std::mem::replace(&mut dock.workspace, Workspace::new(map_layout())),
            collapsed: std::mem::take(&mut dock.collapsed),
        }));
    } else if !in_map && let Some(aside) = dock.aside.take() {
        dock.workspace = aside.workspace;
        dock.collapsed = aside.collapsed;
    }
}

/// A window lower than this gives its room to the slide first.
const COMPACT_BELOW: f32 = 850.0;

/// Give the slide more room in a low window: the bottom panel and the slide list take their
/// smaller default size there and the usual one in a taller window. Only a size that is still
/// a default changes; one the author dragged stays.
pub(crate) fn follow_window(editor: &mut Editor, height: f32) {
    if !height.is_finite() || height <= 0.0 {
        return;
    }
    let compact = height < COMPACT_BELOW;
    editor.ui.dock.compact = compact;
    if editor.ui.dock.aside.is_some() {
        return;
    }
    let Some(mut root) = editor.ui.dock.workspace.layout.root.clone() else {
        return;
    };
    if !set_default_sizes(&mut root, compact) {
        return;
    }
    // The window made this change, not the author: it is not a reason to save the layout.
    let saved = editor.saved_layout.3 == editor.ui.dock.workspace;
    editor.ui.dock.workspace.layout.root = Some(root);
    if saved {
        editor.saved_layout.3 = editor.ui.dock.workspace.clone();
    }
}

/// Swap the default sizes under `node` for those of a low or a tall window. Returns whether
/// one changed.
fn set_default_sizes(node: &mut Node<Panel>, compact: bool) -> bool {
    let Node::Split {
        size,
        first,
        second,
        ..
    } = node
    else {
        return false;
    };
    let holds = |node: &Node<Panel>, panel| matches!(node, Node::Tabs { panels, .. } if panels.contains(&panel));
    let pick = |now: f32, tall: f32, low: f32| {
        let (from, to) = if compact { (tall, low) } else { (low, tall) };
        ((now - from).abs() < f32::EPSILON).then_some(to)
    };
    let new = match *size {
        SplitSize::FixedFirst(now) if holds(first, Panel::Slides) => {
            pick(now, dock::SLIDES_WIDTH, dock::SLIDES_WIDTH_COMPACT).map(SplitSize::FixedFirst)
        }
        SplitSize::FixedSecond(now) if holds(second, Panel::Timeline) => {
            pick(now, dock::BOTTOM_HEIGHT, dock::BOTTOM_HEIGHT_COMPACT).map(SplitSize::FixedSecond)
        }
        _ => None,
    };
    if let Some(new) = new {
        *size = new;
    }
    let first = set_default_sizes(first, compact);
    let second = set_default_sizes(second, compact);
    new.is_some() || first || second
}

/// How the Question tab came to be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuestionTab {
    /// It follows the slide: shown on a question slide, gone on the next one without a
    /// question. Off while the author asked for it on a slide without one.
    follows: bool,
    /// The author closed it: it stays closed until asked for.
    closed: bool,
}

impl Default for QuestionTab {
    fn default() -> Self {
        Self {
            follows: true,
            closed: false,
        }
    }
}

fn slide_has_question(editor: &Editor) -> bool {
    !editor.ui.master_view
        && (editor
            .session
            .course
            .slide(&editor.selection.slide)
            .is_some_and(|slide| slide.question.is_some())
            || crate::question::has_multi_question_selection(editor))
}

/// The author (or the work in hand) opened or closed the Question tab.
pub(crate) fn question_asked(editor: &mut Editor, open: bool) {
    if open && dock::is_open(editor, Panel::Question) {
        return;
    }
    editor.ui.dock.question = QuestionTab {
        follows: !open || slide_has_question(editor),
        closed: !open,
    };
}

/// Show the Question tab while the slide has a question. It joins its group without coming
/// to the front, so moving from slide to slide never leaves the tab the author works in.
pub(crate) fn follow_question(editor: &mut Editor) {
    let dock = &editor.ui.dock;
    if dock.aside.is_some() || dock.collapsed.right {
        return;
    }
    let has_question = slide_has_question(editor);
    let open = dock::is_open(editor, Panel::Question);
    let QuestionTab { follows, closed } = editor.ui.dock.question;
    let show = has_question && !open && !closed;
    let hide = !has_question && open && follows;
    if !show && !hide {
        return;
    }
    // This is not a change the author made: it is not a reason to save the layout.
    let saved = editor.saved_layout.3 == editor.ui.dock.workspace;
    if show {
        let in_front: Vec<Panel> = Panel::ALL
            .into_iter()
            .filter(|panel| dock::is_visible(editor, *panel))
            .collect();
        dock::set_open_raw(editor, Panel::Question, true);
        for panel in in_front {
            if !dock::is_visible(editor, panel) {
                dock::apply(editor, vec![Action::Activate { panel }]);
            }
        }
        editor.ui.dock.question.follows = true;
    } else {
        // The panel goes with the text typed in it.
        editor.flush_panel_edits();
        dock::set_open_raw(editor, Panel::Question, false);
    }
    if saved {
        editor.saved_layout.3 = editor.ui.dock.workspace.clone();
    }
}
