use super::*;
use accessibility_sys::{
    kAXErrorAPIDisabled, kAXErrorFailure, kAXErrorInvalidUIElement, kAXErrorNoValue,
    kAXErrorNotImplemented,
};
use agent_desktop_core::ErrorCode;

fn pressed_itself(web_error: i32, role: &'static str) -> bool {
    decide(web_error, true, || Ok(Some(role)), || Ok(Some(role))).unwrap()
}

fn pressed_ancestor(hit: &'static str, ancestor: &'static str) -> bool {
    decide(
        kAXErrorSuccess,
        false,
        || Ok(Some(hit)),
        || Ok(Some(ancestor)),
    )
    .unwrap()
}

#[test]
fn a_native_element_keeps_its_press_whatever_its_role() {
    for role in ["button", "statictext", "group", "image"] {
        assert!(pressed_itself(kAXErrorAttributeUnsupported, role), "{role}");
    }
}

#[test]
fn an_answer_that_does_not_prove_a_native_element_never_presses() {
    for error in [
        kAXErrorNoValue,
        kAXErrorNotImplemented,
        kAXErrorFailure,
        kAXErrorInvalidUIElement,
        kAXErrorAPIDisabled,
    ] {
        for role in ["image", "button"] {
            assert!(!pressed_itself(error, role), "{error} {role}");
        }
    }
}

#[test]
fn a_read_that_runs_out_of_time_ends_the_click() {
    let error = decide(
        kAXErrorCannotComplete,
        true,
        || Ok(Some("button")),
        || Ok(Some("button")),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Timeout);
}

#[test]
fn a_web_element_that_reads_the_point_is_not_pressed() {
    for role in [
        "image",
        "slider",
        "group",
        "statictext",
        "textfield",
        "cell",
        "list",
        "webarea",
        "unknown",
    ] {
        assert!(!pressed_itself(kAXErrorSuccess, role), "{role}");
    }
}

#[test]
fn a_web_control_is_pressed_when_the_point_is_on_it_or_on_its_text() {
    for role in [
        "button",
        "checkbox",
        "combobox",
        "disclosure",
        "link",
        "menubutton",
        "menuitem",
        "radiobutton",
        "switch",
        "tab",
    ] {
        assert!(pressed_itself(kAXErrorSuccess, role), "{role}");
        assert!(pressed_ancestor("statictext", role), "text in {role}");
    }
}

#[test]
fn a_canvas_inside_a_control_is_not_replaced_by_a_press_on_the_control() {
    for hit in ["image", "group", "slider", "unknown"] {
        for ancestor in ["link", "button"] {
            assert!(!pressed_ancestor(hit, ancestor), "{hit} in {ancestor}");
        }
    }
}

#[test]
fn text_in_a_clickable_container_does_not_press_the_container() {
    assert!(!pressed_ancestor("statictext", "group"));
}

#[test]
fn an_unreadable_role_is_not_pressed() {
    let link = || Ok(Some("link"));
    assert!(!decide(kAXErrorSuccess, false, || Ok(None), link).unwrap());
    assert!(!decide(kAXErrorSuccess, true, link, || Ok(None)).unwrap());
}
