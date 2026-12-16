//! The pure part of the web player's dialog layer markup.
//!
//! An open dialog layer is a modal WAI-ARIA dialog: the layer container gets
//! `role="dialog"` and `aria-modal="true"`, named by its chosen title object or
//! falling back to its layer name, and described by its chosen description
//! object. Content outside the dialog is marked inert and hidden from assistive
//! tech. The DOM code in `a11y.rs` applies these decisions, so native tests can
//! cover them without a browser.

use coursecraft_logic::Player;
use coursecraft_render::{
    AccessNode, AccessRole, AccessTree, FocusTarget, PlayerFrame, is_container_role,
};

/// The ARIA attributes a dialog layer container carries on the web.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DialogDomAttrs {
    pub aria_label: Option<String>,
    pub aria_labelledby: Option<String>,
    pub aria_describedby: Option<String>,
    pub tabindex: Option<&'static str>,
}

/// The ARIA naming, description and tab stop attributes for a dialog node.
pub(crate) fn dialog_dom_attrs(node: &AccessNode) -> DialogDomAttrs {
    let (aria_label, aria_labelledby) = match &node.labelled_by {
        Some(id) => (None, Some(id.clone())),
        None => (Some(node.label.clone()), None),
    };
    DialogDomAttrs {
        aria_label,
        aria_labelledby,
        aria_describedby: node.described_by.clone(),
        tabindex: node.target.is_some().then_some("0"),
    }
}

/// Whether the access tree contains a modal dialog container.
pub(crate) fn tree_has_dialog(tree: &AccessTree) -> bool {
    tree.nodes
        .iter()
        .any(|node| node.role == AccessRole::Dialog)
}

/// Inertness for the two sibling DOM hosts (`items` and `dialog_host`) inside
/// the hidden accessibility root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HostInertState {
    pub items_inert: bool,
    pub dialog_host_inert: bool,
}

/// Decide which DOM hosts should carry `inert` and `aria-hidden="true"`.
///
/// While the start gate is open, both hosts are hidden behind the gate so a
/// resumed session with an already-open dialog cannot stay focusable behind it.
/// Once the gate is gone, only `items` is inert while a modal dialog is open.
pub(crate) fn host_inert_state(start_gate_open: bool, tree: &AccessTree) -> HostInertState {
    if start_gate_open {
        HostInertState {
            items_inert: true,
            dialog_host_inert: true,
        }
    } else {
        HostInertState {
            items_inert: tree_has_dialog(tree),
            dialog_host_inert: false,
        }
    }
}

/// Whether a DOM element for `role` fills its overlay host (`left: 0; top: 0;
/// width: 100%; height: 100%`) rather than taking a slide-transformed box.
///
/// Dialog containers wrap descendants whose own coordinates are already in
/// viewport screen space; offsetting `<div role="dialog">` by the slide rect
/// would double-shift every child when the slide does not start at `(0, 0)`.
pub(crate) fn is_overlay_container_role(role: AccessRole) -> bool {
    is_container_role(role) || role == AccessRole::Dialog
}

/// Synchronise focus and pointer opener tracking after inputs are dispatched at
/// the end of a frame.
///
/// Running `sync_focus` before checking `dialog_opened_this_frame()` ensures a
/// pointer click that closes an upper stacked dialog does not overwrite the
/// lower dialog's saved return target.
pub(crate) fn sync_post_dispatch_focus(
    frame: &mut PlayerFrame,
    player: &Player<'_>,
    last_clicked_object: Option<&str>,
    show_nav: bool,
    show_menu: bool,
) {
    if player.lightbox_open() && !frame.focus().lightbox_open() && !frame.focus().keyboard_mode() {
        let opener = last_clicked_object.map(|id| FocusTarget::Object(id.to_owned()));
        frame.focus_mut().remember_lightbox_opener(opener);
    }
    frame.sync_focus(player, show_nav, show_menu);
    if let Some(new_id) = player.active_dialog_layer_id()
        && !frame.focus().keyboard_mode()
        && frame.focus().dialog_opened_this_frame() == Some(new_id)
    {
        let opener = player
            .dialog_click_opener()
            .map(|id| FocusTarget::Object(id.to_owned()));
        frame.focus_mut().remember_dialog_opener(new_id, opener);
    }
}

/// Whether `object_id` lies outside the active dialog layer. False when no
/// dialog layer is open.
pub(crate) fn object_outside_dialog(player: &Player<'_>, object_id: &str) -> bool {
    let Some(dialog_id) = player.active_dialog_layer_id() else {
        return false;
    };
    player
        .current_slide()
        .and_then(|slide| slide.object(object_id))
        .and_then(|(_, layer)| layer)
        != Some(dialog_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_course::Course;
    use coursecraft_logic::Input;
    use coursecraft_render::FocusTarget;
    use serde_json::json;

    fn node(
        labelled_by: Option<&str>,
        described_by: Option<&str>,
        target: Option<FocusTarget>,
    ) -> AccessNode {
        AccessNode {
            key: "dialog:layer:s1:dlg".to_owned(),
            role: AccessRole::Dialog,
            label: "Confirm action".to_owned(),
            value: None,
            options: Vec::new(),
            checked: None,
            pressed: None,
            expanded: None,
            hint: None,
            parent: None,
            labelled_by: labelled_by.map(str::to_owned),
            described_by: described_by.map(str::to_owned),
            radio_group: None,
            disabled: false,
            current: false,
            target,
            rect: egui::Rect::NOTHING,
            screen: false,
        }
    }

    #[test]
    fn m97_t1_dialog_dom_attrs_uses_labelledby_describedby_and_falls_back_to_aria_label() {
        let labelled = dialog_dom_attrs(&node(
            Some("cc-title"),
            Some("cc-desc"),
            Some(FocusTarget::DialogLayer("dlg".to_owned())),
        ));
        assert_eq!(labelled.aria_labelledby.as_deref(), Some("cc-title"));
        assert_eq!(labelled.aria_label, None);
        assert_eq!(labelled.aria_describedby.as_deref(), Some("cc-desc"));
        assert_eq!(labelled.tabindex, Some("0"));

        let fallback = dialog_dom_attrs(&node(None, None, None));
        assert_eq!(fallback.aria_labelledby, None);
        assert_eq!(fallback.aria_label.as_deref(), Some("Confirm action"));
        assert_eq!(fallback.aria_describedby, None);
        assert_eq!(fallback.tabindex, None);

        let with_desc = dialog_dom_attrs(&node(None, Some("cc-desc"), None));
        assert_eq!(with_desc.aria_label.as_deref(), Some("Confirm action"));
        assert_eq!(with_desc.aria_describedby.as_deref(), Some("cc-desc"));
        assert_eq!(with_desc.tabindex, None);

        let focusable =
            dialog_dom_attrs(&node(None, None, Some(FocusTarget::Object("btn".into()))));
        assert_eq!(focusable.tabindex, Some("0"));
    }

    #[test]
    fn m97_t1_outside_content_marked_inert_and_web_objects_filtered() {
        let raw = json!({
            "schema_version": 1,
            "id": "m97-t1-a11y-dialog",
            "title": "M97 T1 A11y Dialog",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 10000,
                    "objects": [
                        {
                            "id": "base_obj",
                            "kind": { "type": "button", "label": "Open" },
                            "frame": { "x": 20.0, "y": 20.0, "w": 100.0, "h": 40.0 }
                        }
                    ],
                    "layers": [
                        {
                            "id": "other",
                            "name": "Other",
                            "hide_other_layers": false,
                            "objects": [{
                                "id": "other_obj",
                                "kind": { "type": "button", "label": "Other" },
                                "frame": { "x": 20.0, "y": 80.0, "w": 100.0, "h": 40.0 }
                            }]
                        },
                        {
                            "id": "dlg",
                            "name": "Confirm action",
                            "presentation": "dialog",
                            "hide_other_layers": false,
                            "objects": [{
                                "id": "dlg_obj",
                                "kind": { "type": "button", "label": "OK" },
                                "frame": { "x": 400.0, "y": 80.0, "w": 100.0, "h": 40.0 }
                            }]
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "timeline_starts" },
                            "action": { "action": "show_layer", "layer": "other" }
                        },
                        {
                            "when": { "event": "click", "object": "base_obj" },
                            "action": { "action": "show_layer", "layer": "dlg" }
                        }
                    ]
                }]
            }]
        });
        let course = Course::from_json(&raw.to_string()).expect("valid course");
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);
        let access_tree = AccessTree {
            title: String::new(),
            nodes: vec![node(None, None, None)],
            question_answer: None,
        };
        assert!(tree_has_dialog(&access_tree));
        let plain_tree = AccessTree {
            title: String::new(),
            nodes: vec![node(None, None, None)]
                .into_iter()
                .map(|mut n| {
                    n.role = AccessRole::Button;
                    n
                })
                .collect(),
            question_answer: None,
        };
        assert!(!tree_has_dialog(&plain_tree));

        // Before any dialog is open nothing is outside it.
        assert!(!object_outside_dialog(&player, "base_obj"));
        assert!(!object_outside_dialog(&player, "dlg_obj"));

        player.handle(&Input::Click {
            object: "base_obj".into(),
        });
        assert_eq!(player.active_dialog_layer_id(), Some("dlg"));
        assert!(object_outside_dialog(&player, "base_obj"));
        assert!(object_outside_dialog(&player, "other_obj"));
        assert!(!object_outside_dialog(&player, "dlg_obj"));
        assert!(
            object_outside_dialog(&player, "missing"),
            "an unknown object is outside the dialog"
        );
    }

    #[test]
    fn m97_t1_host_inert_state_covers_start_gate_and_dialog_combinations() {
        let dialog_tree = AccessTree {
            title: String::new(),
            nodes: vec![node(None, None, None)],
            question_answer: None,
        };
        let plain_tree = AccessTree {
            title: String::new(),
            nodes: Vec::new(),
            question_answer: None,
        };
        assert_eq!(
            host_inert_state(true, &plain_tree),
            HostInertState {
                items_inert: true,
                dialog_host_inert: true,
            }
        );
        assert_eq!(
            host_inert_state(true, &dialog_tree),
            HostInertState {
                items_inert: true,
                dialog_host_inert: true,
            }
        );
        assert_eq!(
            host_inert_state(false, &dialog_tree),
            HostInertState {
                items_inert: true,
                dialog_host_inert: false,
            }
        );
        assert_eq!(
            host_inert_state(false, &plain_tree),
            HostInertState {
                items_inert: false,
                dialog_host_inert: false,
            }
        );
    }

    #[test]
    fn m97_t1_overlay_container_role_includes_dialog() {
        assert!(is_overlay_container_role(AccessRole::Dialog));
        assert!(is_overlay_container_role(AccessRole::Group));
        assert!(is_overlay_container_role(AccessRole::ChoiceRadioGroup));
        assert!(is_overlay_container_role(AccessRole::TabList));
        assert!(!is_overlay_container_role(AccessRole::Button));
        assert!(!is_overlay_container_role(AccessRole::Text));
    }

    #[test]
    fn m97_t1_sync_post_dispatch_focus_preserves_lower_dialog_opener_on_pointer_close() {
        let raw = json!({
            "schema_version": 1,
            "id": "m97-t1-stacked-pointer-close",
            "title": "M97 T1 Stacked Pointer Close",
            "slide_size": { "w": 960, "h": 540 },
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 10000,
                    "objects": [
                        {
                            "id": "base_first",
                            "kind": { "type": "button", "label": "First" },
                            "frame": { "x": 20.0, "y": 20.0, "w": 100.0, "h": 40.0 }
                        },
                        {
                            "id": "open",
                            "kind": { "type": "button", "label": "Open" },
                            "frame": { "x": 20.0, "y": 80.0, "w": 100.0, "h": 40.0 }
                        }
                    ],
                    "layers": [
                        {
                            "id": "dlg1",
                            "name": "First dialog",
                            "presentation": "dialog",
                            "hide_other_layers": false,
                            "objects": [
                                {
                                    "id": "dlg1_first",
                                    "kind": { "type": "button", "label": "Other" },
                                    "frame": { "x": 200.0, "y": 80.0, "w": 100.0, "h": 40.0 }
                                },
                                {
                                    "id": "dlg1_more",
                                    "kind": { "type": "button", "label": "More" },
                                    "frame": { "x": 320.0, "y": 80.0, "w": 100.0, "h": 40.0 }
                                },
                                {
                                    "id": "dlg1_close",
                                    "kind": { "type": "button", "label": "Close 1" },
                                    "frame": { "x": 440.0, "y": 80.0, "w": 100.0, "h": 40.0 }
                                }
                            ]
                        },
                        {
                            "id": "dlg2",
                            "name": "Second dialog",
                            "presentation": "dialog",
                            "hide_other_layers": false,
                            "objects": [
                                {
                                    "id": "dlg2_close",
                                    "kind": { "type": "button", "label": "Close 2" },
                                    "frame": { "x": 320.0, "y": 200.0, "w": 100.0, "h": 40.0 }
                                }
                            ]
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "open" },
                            "action": { "action": "show_layer", "layer": "dlg1" }
                        },
                        {
                            "when": { "event": "click", "object": "dlg1_more" },
                            "action": { "action": "show_layer", "layer": "dlg2" }
                        },
                        {
                            "when": { "event": "click", "object": "dlg2_close" },
                            "action": { "action": "hide_layer", "layer": "dlg2" }
                        },
                        {
                            "when": { "event": "click", "object": "dlg1_close" },
                            "action": { "action": "hide_layer", "layer": "dlg1" }
                        }
                    ]
                }]
            }]
        });
        let course = Course::from_json(&raw.to_string()).expect("valid course");
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);
        let mut frame = PlayerFrame::new();
        sync_post_dispatch_focus(&mut frame, &player, None, false, false);
        assert_eq!(
            frame.focus().focused(),
            Some(&FocusTarget::Object("base_first".into()))
        );

        // Pointer-click non-first base button "open" -> opens dlg1.
        player.handle(&Input::Click {
            object: "open".into(),
        });
        sync_post_dispatch_focus(&mut frame, &player, Some("open"), false, false);
        assert_eq!(player.active_dialog_layer_id(), Some("dlg1"));
        assert_eq!(
            frame.focus().focused(),
            Some(&FocusTarget::Object("dlg1_first".into()))
        );

        // Pointer-click non-first dlg1 button "dlg1_more" -> opens dlg2.
        player.handle(&Input::Click {
            object: "dlg1_more".into(),
        });
        sync_post_dispatch_focus(&mut frame, &player, Some("dlg1_more"), false, false);
        assert_eq!(player.active_dialog_layer_id(), Some("dlg2"));
        assert_eq!(
            frame.focus().focused(),
            Some(&FocusTarget::Object("dlg2_close".into()))
        );

        // Pointer-click "dlg2_close" -> closes dlg2; must return focus to
        // "dlg1_more" and must not overwrite dlg1's saved opener ("open").
        player.handle(&Input::Click {
            object: "dlg2_close".into(),
        });
        sync_post_dispatch_focus(&mut frame, &player, Some("dlg2_close"), false, false);
        assert_eq!(player.active_dialog_layer_id(), Some("dlg1"));
        assert_eq!(
            frame.focus().focused(),
            Some(&FocusTarget::Object("dlg1_more".into()))
        );

        // Pointer-click "dlg1_close" -> closes dlg1; focus must return to the
        // original base opener "open", not fall back to "base_first".
        player.handle(&Input::Click {
            object: "dlg1_close".into(),
        });
        sync_post_dispatch_focus(&mut frame, &player, Some("dlg1_close"), false, false);
        assert_eq!(player.active_dialog_layer_id(), None);
        assert_eq!(
            frame.focus().focused(),
            Some(&FocusTarget::Object("open".into()))
        );
    }

    #[test]
    fn mlowa_l10_sync_post_dispatch_focus_ignores_stale_last_clicked_for_timed_dialog() {
        let raw = json!({
            "schema_version": 1,
            "id": "mlowa-l10-timed-dialog-sync",
            "title": "Mlowa L10 Timed Dialog Sync",
            "slide_size": { "w": 960, "h": 540 },
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 10000,
                    "objects": [
                        {
                            "id": "base_first",
                            "kind": { "type": "button", "label": "First" },
                            "frame": { "x": 20.0, "y": 20.0, "w": 100.0, "h": 40.0 }
                        },
                        {
                            "id": "unrelated",
                            "kind": { "type": "button", "label": "Unrelated" },
                            "frame": { "x": 20.0, "y": 80.0, "w": 100.0, "h": 40.0 }
                        }
                    ],
                    "layers": [{
                        "id": "dlg",
                        "name": "Timed dialog",
                        "presentation": "dialog",
                        "objects": [{
                            "id": "dlg_btn",
                            "kind": { "type": "button", "label": "OK" },
                            "frame": { "x": 200.0, "y": 80.0, "w": 100.0, "h": 40.0 }
                        }]
                    }],
                    "triggers": [{
                        "when": { "event": "timeline_reaches", "ms": 1000 },
                        "action": { "action": "show_layer", "layer": "dlg" }
                    }]
                }]
            }]
        });
        let course = Course::from_json(&raw.to_string()).expect("valid course");
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);
        let mut frame = PlayerFrame::new();
        sync_post_dispatch_focus(&mut frame, &player, None, false, false);
        assert_eq!(
            frame.focus().focused(),
            Some(&FocusTarget::Object("base_first".into()))
        );

        // Click an unrelated button first; focus remains on base_first.
        player.handle(&Input::Click {
            object: "unrelated".into(),
        });
        sync_post_dispatch_focus(&mut frame, &player, Some("unrelated"), false, false);
        assert_eq!(
            frame.focus().focused(),
            Some(&FocusTarget::Object("base_first".into()))
        );

        // Advance timeline so the timed dialog opens while last_clicked_object is still "unrelated".
        player.handle(&Input::Tick { ms: 1000 });
        assert_eq!(player.active_dialog_layer_id(), Some("dlg"));
        assert_eq!(player.dialog_click_opener(), None);
        sync_post_dispatch_focus(&mut frame, &player, Some("unrelated"), false, false);
        assert_eq!(
            frame.focus().focused(),
            Some(&FocusTarget::Object("dlg_btn".into()))
        );

        // Closing the dialog with Escape must return focus to base_first, not "unrelated".
        player.handle(&Input::KeyPressed {
            key: "escape".into(),
        });
        assert_eq!(player.active_dialog_layer_id(), None);
        sync_post_dispatch_focus(&mut frame, &player, Some("unrelated"), false, false);
        assert_eq!(
            frame.focus().focused(),
            Some(&FocusTarget::Object("base_first".into()))
        );
    }
}
