//! The pure part of the web player's dialog layer markup.
//!
//! An open dialog layer is a modal WAI-ARIA dialog: the layer container gets
//! `role="dialog"` and `aria-modal="true"`, named by its chosen title object or
//! falling back to its layer name, and described by its chosen description
//! object. Content outside the dialog is marked inert and hidden from assistive
//! tech. The DOM code in `a11y.rs` applies these decisions, so native tests can
//! cover them without a browser.

use coursecraft_logic::Player;
use coursecraft_render::{AccessNode, AccessRole, AccessTree};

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
}
