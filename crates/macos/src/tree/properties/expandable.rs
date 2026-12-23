//! Whether a `false` for `AXExpanded` or `AXDisclosing` means the element is
//! collapsed.
//!
//! Chromium answers both with `false` on every node of a page, static text
//! included, and names the attribute only on a node that can expand. A `false`
//! is therefore not believed on its own: a role that never expands drops it,
//! and any other role is asked for its attribute names, once for both. Groups
//! and lists are asked too: a web application, a `<details>` and a listbox can
//! be collapsed under those roles.

use agent_desktop_core::Deadline;

use super::node_attrs::parse_bool_attr;
use crate::tree::AXElement;

const NEVER_EXPANDS: [&str; 10] = [
    "AXHeading",
    "AXImage",
    "AXProgressIndicator",
    "AXScrollArea",
    "AXSlider",
    "AXStaticText",
    "AXTable",
    "AXTextArea",
    "AXToolbar",
    "AXWebArea",
];

/// The states that `element` reports of its own, from the texts of its
/// `AXExpanded` and `AXDisclosing`. A `false` the element does not name among
/// its attributes is no state; a name list that could not be read keeps the
/// reported answer.
pub(crate) fn reported(
    element: &AXElement,
    role: Option<&str>,
    [expanded, disclosing]: [Option<String>; 2],
    deadline: Deadline,
) -> (Option<bool>, Option<bool>) {
    let mut names = None;
    let mut named = |attribute: &str| {
        names
            .get_or_insert_with(|| super::ax_ipc::attribute_names(element, deadline))
            .as_ref()
            .map(|names: &Vec<String>| names.iter().any(|name| name == attribute))
    };
    (
        settle(role, parse_bool_attr(expanded), || named("AXExpanded")),
        settle(role, parse_bool_attr(disclosing), || named("AXDisclosing")),
    )
}

fn settle(
    role: Option<&str>,
    expanded: Option<bool>,
    named: impl FnOnce() -> Option<bool>,
) -> Option<bool> {
    if expanded != Some(false) {
        return expanded;
    }
    if role.is_some_and(|role| NEVER_EXPANDS.contains(&role)) {
        return None;
    }
    (named() != Some(false)).then_some(false)
}

#[cfg(test)]
mod tests {
    use super::settle;

    fn unasked() -> Option<bool> {
        panic!("the attribute names must not be read")
    }

    #[test]
    fn an_expanded_or_absent_answer_is_kept_without_another_read() {
        for role in [None, Some("AXGroup"), Some("AXButton")] {
            assert_eq!(settle(role, Some(true), unasked), Some(true));
            assert_eq!(settle(role, None, unasked), None);
        }
    }

    #[test]
    fn a_role_that_never_expands_is_not_collapsed() {
        for role in ["AXStaticText", "AXImage", "AXWebArea", "AXHeading"] {
            assert_eq!(settle(Some(role), Some(false), unasked), None, "{role}");
        }
    }

    #[test]
    fn a_control_is_collapsed_only_when_it_names_the_attribute() {
        for role in [
            Some("AXButton"),
            Some("AXComboBox"),
            Some("AXGroup"),
            Some("AXList"),
            Some("AXRow"),
            None,
        ] {
            assert_eq!(settle(role, Some(false), || Some(true)), Some(false));
            assert_eq!(settle(role, Some(false), || Some(false)), None);
            assert_eq!(settle(role, Some(false), || None), Some(false));
        }
    }
}
