use agent_desktop_core::{NodeDescriptor, ShortcutState};

use super::shortcut;
use crate::tree::Field;
use crate::tree::test_support::helpers::attributes;

fn fields(state: ShortcutState) -> (Option<String>, Option<String>) {
    let mut descriptor = NodeDescriptor::default();
    state.apply_to(&mut descriptor);
    (descriptor.shortcut, descriptor.shortcut_raw)
}

fn from_binding(value: &str) -> ShortcutState {
    shortcut(&attributes(&[]), &Field::Present(value.to_owned()))
}

#[test]
fn aria_gtk_and_qt_bindings_normalize_to_the_press_vocabulary() {
    for (text, expected) in [
        ("Control+Shift+S", "ctrl+shift+s"),
        ("<Primary>b", "ctrl+b"),
        ("<Super>S", "super+s"),
        (";;<Primary><Shift>s", "ctrl+shift+s"),
        (";;<Primary>Delete", "ctrl+forwarddelete"),
    ] {
        assert_eq!(
            fields(from_binding(text)),
            (Some(expected.into()), None),
            "{text}"
        );
    }
}

#[test]
fn raw_and_blocked_states_are_explicit() {
    for (text, raw) in [
        ("Ctrl+K Ctrl+S", "Ctrl+K Ctrl+S"),
        ("Ctrl+OemPlus", "Ctrl+OemPlus"),
        (";;<Control><Shift>", "<Control><Shift>"),
    ] {
        assert_eq!(
            fields(from_binding(text)),
            (None, Some(raw.into())),
            "{text}"
        );
    }
    for text in ["SUPER+L", ";;<Alt>F4"] {
        assert_eq!(fields(from_binding(text)), (None, None), "{text}");
    }
    assert_eq!(from_binding(""), ShortcutState::Absent);
    assert_eq!(
        shortcut(
            &attributes(&[("keyshortcuts", "Ctrl+K")]),
            &Field::Present("<Primary>j".to_owned())
        ),
        ShortcutState::Chord("ctrl+k".into())
    );
}
