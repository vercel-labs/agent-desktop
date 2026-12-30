use agent_desktop_core::{ObservedRelations, RelationIds, RelationKind};
use core_foundation::{
    array::CFArray,
    base::{CFType, TCFType},
    boolean::CFBoolean,
    string::CFString,
};

use crate::tree::{AXElement, properties::ax_value, resolve::retained};

const MAX_TARGETS_PER_KIND: usize = 64;
const MAX_INVALID_STR_LEN: isize = 32;

/// Tokenized relation targets extracted from one node's attribute batch.
#[derive(Debug, Default)]
pub(crate) struct RawNodeRelations {
    pub(crate) error_message: Vec<Vec<u8>>,
    pub(crate) linked: Vec<Vec<u8>>,
}

/// Decodes `AXInvalid` from a `CFBoolean` or short `CFString`, returning `None` on errors or absence.
pub(crate) fn decode_invalid(item: &CFType) -> Option<bool> {
    if let Some(flag) = item.downcast::<CFBoolean>() {
        return Some(bool::from(flag));
    }
    let raw = item.downcast::<CFString>()?;
    if raw.char_len() > MAX_INVALID_STR_LEN {
        return None;
    }
    let text = raw.to_string();
    let trimmed = text.trim();
    Some(!(trimmed.is_empty() || trimmed.eq_ignore_ascii_case("false")))
}

/// Decodes an `AXUIElement` `CFArray` slot into raw element tokens without retaining handles.
pub(crate) fn decode_target_tokens(item: &CFType) -> Vec<Vec<u8>> {
    let Some(array) = item.downcast::<CFArray>() else {
        return Vec::new();
    };
    array
        .iter()
        .take(MAX_TARGETS_PER_KIND)
        .filter_map(|entry| {
            let cf_item = unsafe { CFType::wrap_under_get_rule(*entry) };
            let target = ax_value::retained_ax_element(&cf_item)?;
            retained::raw_token_bytes(&target)
        })
        .collect()
}

/// Decodes optional relation-array batch slots without tainting `NodeAttributeStatus`.
pub(crate) fn decode_relation_slot(
    index: usize,
    item: &CFType,
    raw: &mut RawNodeRelations,
) -> bool {
    use super::node_attribute_status::{ERROR_MESSAGE_ELEMENTS, LINKED_UI_ELEMENTS};
    match index {
        ERROR_MESSAGE_ELEMENTS => raw.error_message = decode_target_tokens(item),
        LINKED_UI_ELEMENTS => raw.linked = decode_target_tokens(item),
        _ => return false,
    }
    true
}

/// Whether `AXLinkedUIElements` on `(role, subrole)` represents a semantic `controls` link.
pub(crate) fn allows_linked_controls(role: &str, subrole: Option<&str>) -> bool {
    role != "link" && !(role == "radiobutton" && subrole != Some("AXTabButton"))
}

/// Records `element` and its decoded relation targets in `ids`.
pub(crate) fn observe_node(
    ids: &mut RelationIds<Vec<u8>>,
    element: &AXElement,
    raw_token: Option<&[u8]>,
    role: &str,
    subrole: Option<&str>,
    raw: &RawNodeRelations,
) -> ObservedRelations {
    let Some(self_token) = raw_token
        .map(ToOwned::to_owned)
        .or_else(|| retained::raw_token_bytes(element))
    else {
        return ObservedRelations::default();
    };
    let mut edges = Vec::with_capacity(raw.error_message.len() + raw.linked.len());
    for target in &raw.error_message {
        edges.push((RelationKind::ErrorMessage, target.clone()));
    }
    if allows_linked_controls(role, subrole) {
        for target in &raw.linked {
            edges.push((RelationKind::Controls, target.clone()));
        }
    }
    ids.observe(self_token, edges)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_foundation::number::CFNumber;

    #[test]
    fn decode_invalid_and_target_slots_handle_valid_and_malformed_values() {
        assert_eq!(
            decode_invalid(&CFBoolean::true_value().as_CFType()),
            Some(true)
        );
        assert_eq!(
            decode_invalid(&CFBoolean::false_value().as_CFType()),
            Some(false)
        );
        for (raw, want) in [
            ("true", true),
            ("grammar", true),
            ("false", false),
            ("", false),
        ] {
            assert_eq!(decode_invalid(&CFString::new(raw).as_CFType()), Some(want));
        }
        assert_eq!(
            decode_invalid(&CFString::new(&"a".repeat(40)).as_CFType()),
            None
        );
        assert_eq!(decode_invalid(&CFNumber::from(1).as_CFType()), None);
        assert!(decode_target_tokens(&CFNumber::from(0).as_CFType()).is_empty());
        assert!(decode_target_tokens(&CFString::new("err").as_CFType()).is_empty());
        assert!(!allows_linked_controls("link", None));
        assert!(!allows_linked_controls("radiobutton", None));
        assert!(allows_linked_controls("radiobutton", Some("AXTabButton")));
        assert!(allows_linked_controls("button", None));
    }
}
