//! A menu item's keyboard shortcut, read once for every consumer.
//!
//! `AXMenuItemCmdChar` is the character and `AXMenuItemCmdModifiers` the
//! `AXMenuItemModifiers` mask from HIServices `AXAttributeConstants.h`: zero
//! means Command alone, and bit 3 means no Command at all.

use agent_desktop_core::Deadline;

pub(crate) const MODIFIER_SHIFT: u32 = 1 << 0;
pub(crate) const MODIFIER_OPTION: u32 = 1 << 1;
pub(crate) const MODIFIER_CONTROL: u32 = 1 << 2;
pub(crate) const MODIFIER_NO_COMMAND: u32 = 1 << 3;

/// What one batched read of the shortcut attributes found, attribute by
/// attribute. Each field is the decoded value or the `AXError` that attribute
/// answered, and a failure of the whole batch is that error in every field.
/// The reader applies no policy: each consumer decides which errors mean
/// "absent".
#[derive(Debug, PartialEq)]
pub(crate) struct MenuShortcutRead {
    pub(crate) cmd_char: Result<String, i32>,
    /// `Ok(None)` is a value that is not an integer.
    pub(crate) modifiers: Result<Option<i64>, i32>,
}

/// The mask when it holds only the four documented bits.
pub(crate) fn known_modifiers(mask: i64) -> Option<u32> {
    let known = MODIFIER_SHIFT | MODIFIER_OPTION | MODIFIER_CONTROL | MODIFIER_NO_COMMAND;
    u32::try_from(mask).ok().filter(|mask| mask & !known == 0)
}

/// Reads the shortcut attributes in one batched accessibility call.
pub(crate) fn read_menu_shortcut(
    element: &crate::tree::AXElement,
    deadline: Deadline,
) -> MenuShortcutRead {
    use crate::tree::properties::cf_type::{borrowed_cf_number, created_cf_array};
    use crate::tree::properties::{ax_ipc, node_attribute_decode, text_attributes};
    use accessibility_sys::{kAXErrorFailure, kAXErrorNoValue, kAXErrorSuccess};
    use core_foundation::{base::TCFType, string::CFString};

    let names = [
        CFString::new("AXMenuItemCmdChar"),
        CFString::new("AXMenuItemCmdModifiers"),
    ];
    let refs: Vec<_> = names.iter().map(TCFType::as_concrete_TypeRef).collect();
    let array = core_foundation::array::CFArray::from_copyable(&refs);
    let (error, values) =
        ax_ipc::copy_multiple_attribute_values(element, array.as_concrete_TypeRef(), deadline);
    let failed = |error| MenuShortcutRead {
        cmd_char: Err(error),
        modifiers: Err(error),
    };
    if error != kAXErrorSuccess {
        return failed(error);
    }
    let Some(values) = created_cf_array(values).filter(|values| values.len() == 2) else {
        return failed(kAXErrorFailure);
    };
    let mut items = values.iter();
    let (Some(char_item), Some(modifier_item)) = (items.next(), items.next()) else {
        return failed(kAXErrorFailure);
    };
    let cmd_char = if node_attribute_decode::is_null(&char_item) {
        Err(kAXErrorNoValue)
    } else {
        match node_attribute_decode::slot_error(&char_item) {
            Some(error) => Err(error),
            None => text_attributes::decode_complete_string(&char_item),
        }
    };
    let modifiers = if node_attribute_decode::is_null(&modifier_item) {
        Err(kAXErrorNoValue)
    } else {
        match node_attribute_decode::slot_error(&modifier_item) {
            Some(error) => Err(error),
            None => Ok(borrowed_cf_number(modifier_item.as_CFTypeRef()).and_then(|n| n.to_i64())),
        }
    };
    MenuShortcutRead {
        cmd_char,
        modifiers,
    }
}

#[cfg(test)]
#[path = "menu_shortcut_tests.rs"]
mod tests;
