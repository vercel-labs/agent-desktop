//! Whether pressing an element can stand in for a click at a point.
//!
//! `AXPress` carries no point. A native element runs its own action, so nothing
//! is lost. A web engine answers the press by sending the page a click at a
//! fixed position, so a canvas, an image map or a seek bar acts on a point the
//! caller never asked for while the press still reports success. In web content
//! only a control that does one thing wherever it is clicked is pressed, and
//! only when the point is on the control itself or on its text.

use accessibility_sys::{kAXErrorAttributeUnsupported, kAXErrorCannotComplete, kAXErrorSuccess};
use agent_desktop_core::{AdapterError, Deadline, soft};
use core_foundation::{
    base::{CFType, TCFType},
    string::CFString,
};

use crate::tree::properties::ax_ipc;
use crate::tree::roles::ax_role_and_subrole_to_str;
use crate::tree::{AXElement, same_element, surface_read};

/// Web engines answer this attribute on every element, with an empty string
/// when the node has no id.
const WEB_ELEMENT_ATTRIBUTE: &str = "AXDOMIdentifier";

/// Whether pressing `pressed` does what a click on `hit`, the element under the
/// point, would. `pressed` is `hit` or an ancestor of it.
pub(super) fn stands_in_for_click(
    hit: &AXElement,
    pressed: &AXElement,
    deadline: Deadline,
) -> Result<bool, AdapterError> {
    decide(
        web_attribute_error(hit, deadline),
        same_element(hit, pressed),
        || role(hit, deadline),
        || role(pressed, deadline),
    )
}

/// `web_error` is the raw answer to [`WEB_ELEMENT_ATTRIBUTE`]. Only an element
/// that does not support the attribute is native. Every other failure leaves
/// the question open, and then the click that carries the point is the safe one.
fn decide(
    web_error: i32,
    hit_is_pressed: bool,
    hit_role: impl FnOnce() -> Result<Option<&'static str>, AdapterError>,
    pressed_role: impl FnOnce() -> Result<Option<&'static str>, AdapterError>,
) -> Result<bool, AdapterError> {
    if web_error == kAXErrorAttributeUnsupported {
        return Ok(true);
    }
    if web_error == kAXErrorCannotComplete {
        return Err(surface_read::map_error(WEB_ELEMENT_ATTRIBUTE, web_error));
    }
    Ok(web_error == kAXErrorSuccess
        && (hit_is_pressed || hit_role()? == Some("statictext"))
        && pressed_role()?.is_some_and(ignores_click_position))
}

/// The shared string readers report every kind of absence as one, so this reads
/// the error itself.
fn web_attribute_error(element: &AXElement, deadline: Deadline) -> i32 {
    let attribute = CFString::new(WEB_ELEMENT_ATTRIBUTE);
    let (error, value) =
        ax_ipc::copy_attribute_value(element, attribute.as_concrete_TypeRef(), deadline);
    if !value.is_null() {
        drop(unsafe { CFType::wrap_under_create_rule(value) });
    }
    error
}

fn role(element: &AXElement, deadline: Deadline) -> Result<Option<&'static str>, AdapterError> {
    let read = |attribute| soft(surface_read::string(element, attribute, deadline));
    let Some(role) = read("AXRole")?.flatten() else {
        return Ok(None);
    };
    let subrole = read("AXSubrole")?.flatten();
    Ok(Some(ax_role_and_subrole_to_str(&role, subrole.as_deref())))
}

/// Roles that do one thing wherever they are clicked. A text field is not one:
/// the point places its caret.
fn ignores_click_position(role: &str) -> bool {
    matches!(
        role,
        "button"
            | "checkbox"
            | "combobox"
            | "disclosure"
            | "link"
            | "menubutton"
            | "menuitem"
            | "radiobutton"
            | "switch"
            | "tab"
    )
}

#[cfg(test)]
#[path = "point_press_tests.rs"]
mod tests;
