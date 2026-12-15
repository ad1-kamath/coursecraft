//! The pure part of the web player's radio group markup.
//!
//! A `RadioGroup` object is one `<fieldset role="radiogroup">` holding a real
//! `<input type="radio">` per option, so a screen reader announces each option
//! and the browser handles Tab and arrow keys natively. This module decides
//! what children a node needs and where each one sits. The DOM code in
//! `a11y.rs` only applies the result, so native tests cover this logic.

use coursecraft_render::AccessNode;

/// True when the browser handles this key natively on a radio option, so the
/// layer must not forward it to the focus manager. Forwarding would move the
/// selection but leave DOM focus on the old radio.
pub(crate) fn radio_key_stays_native(key: egui::Key) -> bool {
    matches!(
        key,
        egui::Key::ArrowUp
            | egui::Key::ArrowDown
            | egui::Key::ArrowLeft
            | egui::Key::ArrowRight
            | egui::Key::Space
            | egui::Key::Enter
            | egui::Key::Home
            | egui::Key::End
    )
}

/// One option's radio input.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RadioChild {
    /// Shared HTML `name`, unique per radio group node.
    pub name: String,
    pub value: String,
    pub label: String,
    pub checked: bool,
    pub disabled: bool,
    /// Top edge inside the fieldset, as a percentage of its height.
    pub top_percent: f32,
    /// Height inside the fieldset, as a percentage of its height.
    pub height_percent: f32,
}

/// A small count as `f32`, without a lossy cast. Option lists are tiny.
fn small_f32(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

/// The HTML `name` for a radio group node. The node key holds the slide and
/// object ids (and the layer, for a layer object), so it is unique.
pub(crate) fn radio_name(node_key: &str) -> String {
    format!("cc-radio:{node_key}")
}

/// The radio inputs `node` needs, one per option, each in its own horizontal
/// band of the group, as the canvas paints them.
pub(crate) fn radio_children(node: &AccessNode) -> Vec<RadioChild> {
    let name = radio_name(&node.key);
    let disabled = node.is_disabled_input();
    let count = node.options.len();
    let height = if count == 0 {
        0.0
    } else {
        100.0 / small_f32(count)
    };
    node.options
        .iter()
        .enumerate()
        .map(|(index, (value, label))| RadioChild {
            name: name.clone(),
            value: value.clone(),
            label: label.clone(),
            checked: node.value.as_deref() == Some(value.as_str()),
            disabled,
            top_percent: height * small_f32(index),
            height_percent: height,
        })
        .collect()
}

/// Whether the existing DOM children, as `(value, label)` pairs, must be
/// rebuilt to match `desired`. Equal option lists only need their state
/// updated in place, so focus stays on the child the learner is using.
pub(crate) fn radio_children_need_rebuild(
    existing: &[(String, String)],
    desired: &[RadioChild],
) -> bool {
    existing.len() != desired.len()
        || existing
            .iter()
            .zip(desired)
            .any(|((value, label), want)| value != &want.value || label != &want.label)
}

#[cfg(test)]
mod tests {
    #[test]
    fn radio_keys_stay_with_the_browser() {
        use super::radio_key_stays_native;
        for key in [
            egui::Key::ArrowUp,
            egui::Key::ArrowDown,
            egui::Key::ArrowLeft,
            egui::Key::ArrowRight,
            egui::Key::Space,
            egui::Key::Enter,
            egui::Key::Home,
            egui::Key::End,
        ] {
            assert!(radio_key_stays_native(key), "{key:?}");
        }
        assert!(!radio_key_stays_native(egui::Key::Tab));
        assert!(!radio_key_stays_native(egui::Key::A));
    }

    use super::*;
    use coursecraft_render::{AccessRole, FocusTarget};

    fn node(options: &[(&str, &str)], value: Option<&str>, target: bool) -> AccessNode {
        AccessNode {
            key: "object:s1:rg".to_owned(),
            role: AccessRole::RadioGroup,
            label: "Pick".to_owned(),
            value: value.map(str::to_owned),
            options: options
                .iter()
                .map(|(v, l)| ((*v).to_owned(), (*l).to_owned()))
                .collect(),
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
            target: target.then(|| FocusTarget::Object("rg".to_owned())),
            rect: egui::Rect::NOTHING,
            screen: false,
        }
    }

    #[test]
    fn one_child_per_option_with_a_unique_shared_name_and_the_checked_state() {
        let children = radio_children(&node(&[("a", "A"), ("b", "B")], Some("b"), true));
        assert_eq!(children.len(), 2);
        assert!(
            children
                .iter()
                .all(|c| c.name == "cc-radio:object:s1:rg" && !c.disabled)
        );
        assert!(!children[0].checked);
        assert!(children[1].checked);
        assert_eq!(children[1].label, "B");
        assert_ne!(radio_name("object:s1:rg"), radio_name("object:s1:other"));
        assert_ne!(
            radio_name("object:s1:rg"),
            radio_name("layer:s1:l1:rg"),
            "a layer object with the same id has its own group"
        );
    }

    #[test]
    fn children_fill_equal_bands_of_the_group() {
        let children = radio_children(&node(
            &[("a", "A"), ("b", "B"), ("c", "C"), ("d", "D")],
            None,
            true,
        ));
        for (index, child) in children.iter().enumerate() {
            assert!((child.height_percent - 25.0).abs() < 1e-4);
            assert!((child.top_percent - 25.0 * small_f32(index)).abs() < 1e-4);
            assert!(!child.checked);
        }
    }

    #[test]
    fn a_disabled_group_disables_every_child_and_an_empty_group_has_none() {
        let children = radio_children(&node(&[("a", "A"), ("b", "B")], Some("a"), false));
        assert!(children.iter().all(|c| c.disabled));
        assert!(children[0].checked);
        assert!(radio_children(&node(&[], None, true)).is_empty());
    }

    #[test]
    fn rebuild_only_when_the_options_change() {
        let desired = radio_children(&node(&[("a", "A"), ("b", "B")], Some("a"), true));
        let same = vec![
            ("a".to_owned(), "A".to_owned()),
            ("b".to_owned(), "B".to_owned()),
        ];
        assert!(!radio_children_need_rebuild(&same, &desired));
        assert!(radio_children_need_rebuild(&same[..1], &desired));
        let relabelled = vec![
            ("a".to_owned(), "A".to_owned()),
            ("b".to_owned(), "Bee".to_owned()),
        ];
        assert!(radio_children_need_rebuild(&relabelled, &desired));
        assert!(radio_children_need_rebuild(&[], &desired));
        assert!(!radio_children_need_rebuild(&[], &[]));
    }
}
