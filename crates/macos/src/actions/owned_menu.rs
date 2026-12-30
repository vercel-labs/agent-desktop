use agent_desktop_core::{AdapterError, Deadline};

use crate::tree::AXElement;

const POPUP_LINK_ATTRIBUTES: [&str; 2] = ["AXLinkedUIElements", "AXOwns"];

/// Reads whether a menu control's own menu or linked popup is open: a visible
/// `AXMenu` child or a visible popup surface reached through
/// `AXLinkedUIElements` / `AXOwns` with nonempty bounds. `None` when the
/// element is not a menu control or a read could not complete.
pub(crate) fn owned_menu_open(element: &AXElement, deadline: Deadline) -> Option<bool> {
    let role = crate::tree::surface_read::string(element, "AXRole", deadline).ok()??;
    if !is_menu_control(&role) {
        return None;
    }
    match menu_open(element, deadline) {
        Some(true) => Some(true),
        other => match linked_popup(element, deadline) {
            Ok(Some(_)) => Some(true),
            Ok(None) => other,
            Err(_) => None,
        },
    }
}

/// Whether `element` advertises an associated popup surface via `AXHasPopup`.
pub(crate) fn has_popup(element: &AXElement, deadline: Deadline) -> bool {
    crate::tree::surface_read::boolean(element, "AXHasPopup", deadline).ok() == Some(Some(true))
}

/// Whether an element of `role` owns a menu of its own.
pub(crate) fn is_menu_control(role: &str) -> bool {
    matches!(
        role,
        "AXMenuButton" | "AXPopUpButton" | "AXComboBox" | "AXMenuBarItem" | "AXMenuItem"
    )
}

/// Roles that can serve as a popup options container linked from a combobox or
/// menu control (for example a controlled listbox, menu, tree, or grid).
pub(crate) fn is_linked_popup_role(role: &str) -> bool {
    matches!(
        role,
        "AXMenu" | "AXList" | "AXOutline" | "AXTable" | "AXGrid"
    )
}

/// Returns the visible popup container linked from `element` through
/// `AXLinkedUIElements` or `AXOwns`, or a direct selectable popup child of an
/// explicitly expanded `AXComboBox`.
pub(crate) fn linked_popup(
    element: &AXElement,
    deadline: Deadline,
) -> Result<Option<AXElement>, AdapterError> {
    use crate::tree::surface_read;
    let Some(role) = surface_read::string(element, "AXRole", deadline)? else {
        return Ok(None);
    };
    if !is_menu_control(&role) {
        return Ok(None);
    }
    let expanded = surface_read::boolean(element, "AXExpanded", deadline)?;
    if expanded == Some(false) {
        return Ok(None);
    }
    for attribute in POPUP_LINK_ATTRIBUTES {
        for candidate in surface_read::elements(element, attribute, deadline)? {
            if is_visible_linked_popup(&candidate, expanded, deadline)? {
                return Ok(Some(candidate));
            }
        }
    }
    if role == "AXComboBox" && expanded == Some(true) {
        for child in surface_read::elements(element, "AXChildren", deadline)? {
            if is_visible_linked_popup(&child, expanded, deadline)? {
                return Ok(Some(child));
            }
        }
    }
    Ok(None)
}

fn is_visible_linked_popup(
    candidate: &AXElement,
    expanded: Option<bool>,
    deadline: Deadline,
) -> Result<bool, AdapterError> {
    use crate::tree::surface_read;
    let Some(role) = surface_read::string(candidate, "AXRole", deadline)? else {
        return Ok(false);
    };
    if !is_linked_popup_role(&role) {
        return Ok(false);
    }
    let visible = surface_read::boolean(candidate, "AXVisible", deadline)?;
    let hidden = surface_read::boolean(candidate, "AXHidden", deadline)?;
    let bounds = crate::tree::element_bounds::read_bounds_with_deadline(candidate, deadline)?;
    Ok(linked_popup_visible(expanded, visible, hidden, bounds))
}

fn linked_popup_visible(
    expanded: Option<bool>,
    visible: Option<bool>,
    hidden: Option<bool>,
    bounds: Option<agent_desktop_core::Rect>,
) -> bool {
    expanded != Some(false)
        && visible != Some(false)
        && hidden != Some(true)
        && bounds.is_some_and(|bounds| bounds.width > 0.0 && bounds.height > 0.0)
}

/// Whether a menu control's menu is open, `None` when a child could not be
/// read.
pub(crate) fn menu_open(element: &AXElement, deadline: Deadline) -> Option<bool> {
    use crate::tree::surface_read;
    let end = deadline;
    let mut complete = true;
    for child in surface_read::elements(element, "AXChildren", end).ok()? {
        if surface_read::string(&child, "AXRole", end).ok()?? != "AXMenu" {
            continue;
        }
        let visible = surface_read::boolean(&child, "AXVisible", end).ok()?;
        let hidden = surface_read::boolean(&child, "AXHidden", end).ok()?;
        let bounds = crate::tree::element_bounds::read_bounds_with_deadline(&child, end).ok()?;
        match menu_visibility(visible, hidden, bounds) {
            Some(true) => return Some(true),
            Some(false) => {}
            None => complete = false,
        }
    }
    complete.then_some(false)
}

fn menu_visibility(
    visible: Option<bool>,
    hidden: Option<bool>,
    bounds: Option<agent_desktop_core::Rect>,
) -> Option<bool> {
    if visible == Some(false) || hidden == Some(true) {
        return Some(false);
    }
    let bounds = bounds?;
    if bounds.width <= 0.0 || bounds.height <= 0.0 {
        return Some(false);
    }
    (visible == Some(true) || hidden == Some(false)).then_some(true)
}

#[cfg(test)]
#[path = "owned_menu_tests.rs"]
mod tests;
