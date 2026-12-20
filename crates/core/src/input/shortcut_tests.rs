use super::ShortcutState;
use crate::{KeyCombo, Modifier, NodeDescriptor};

fn sendable(key: &str) -> bool {
    matches!(
        key,
        "s" | "b" | "q" | "return" | "escape" | "forwarddelete" | "delete" | "leftbracket"
    )
}

fn blocked(combo: &KeyCombo) -> bool {
    combo.key == "q" && combo.modifiers.contains(&Modifier::Meta)
}

fn normalize(text: &str) -> ShortcutState {
    ShortcutState::resolve(text, Some(text), "cmd", sendable, blocked)
}

#[test]
fn platform_text_resolves_chord_alias_raw_and_blocked_states() {
    for (text, expected) in [
        ("Ctrl+Shift+S", ShortcutState::Chord("ctrl+shift+s".into())),
        ("Super+B", ShortcutState::Chord("cmd+b".into())),
        (
            "Ctrl+Delete",
            ShortcutState::Chord("ctrl+forwarddelete".into()),
        ),
        ("Ctrl+Backspace", ShortcutState::Chord("ctrl+delete".into())),
        ("Esc", ShortcutState::Chord("escape".into())),
        ("bracketleft", ShortcutState::Chord("leftbracket".into())),
        ("Ctrl+K Ctrl+S", ShortcutState::Raw("Ctrl+K Ctrl+S".into())),
        ("Ctrl+OemPlus", ShortcutState::Raw("Ctrl+OemPlus".into())),
        ("Cmd+Q", ShortcutState::Blocked),
        ("  ", ShortcutState::Absent),
    ] {
        assert_eq!(normalize(text), expected, "{text}");
    }
}

#[test]
fn press_chords_and_descriptor_fields_follow_the_state() {
    assert_eq!(
        ShortcutState::resolve("cmd+delete", None, "cmd", sendable, blocked),
        ShortcutState::Chord("cmd+delete".into())
    );
    assert_eq!(
        ShortcutState::resolve("cmd+q", None, "cmd", sendable, blocked),
        ShortcutState::Blocked
    );
    let mut descriptor = NodeDescriptor::default();
    ShortcutState::Chord("ctrl+s".into()).apply_to(&mut descriptor);
    assert_eq!(descriptor.shortcut.as_deref(), Some("ctrl+s"));
    assert_eq!(descriptor.shortcut_raw, None);
    let mut descriptor = NodeDescriptor::default();
    ShortcutState::Raw("Ctrl+K Ctrl+S".into()).apply_to(&mut descriptor);
    assert_eq!(descriptor.shortcut, None);
    assert_eq!(descriptor.shortcut_raw.as_deref(), Some("Ctrl+K Ctrl+S"));
    let mut descriptor = NodeDescriptor::default();
    ShortcutState::Blocked.apply_to(&mut descriptor);
    assert_eq!((descriptor.shortcut, descriptor.shortcut_raw), (None, None));
}

#[test]
fn every_modifier_subset_normalizes_in_canonical_and_reverse_order() {
    let modifiers = [
        ("ctrl", Modifier::Ctrl),
        ("alt", Modifier::Alt),
        ("shift", Modifier::Shift),
        ("cmd", Modifier::Meta),
    ];
    for subset in 0u8..16 {
        let selected: Vec<(&str, Modifier)> = (0..4)
            .filter(|bit| subset & (1 << bit) != 0)
            .map(|bit| modifiers[bit].clone())
            .collect();
        let expected = ["ctrl", "alt", "shift"]
            .into_iter()
            .filter(|name| selected.iter().any(|(selected, _)| selected == name))
            .chain(
                selected
                    .iter()
                    .any(|(_, m)| *m == Modifier::Meta)
                    .then_some("cmd"),
            )
            .chain(std::iter::once("s"))
            .collect::<Vec<_>>()
            .join("+");
        let forward = selected
            .iter()
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
            .join("+");
        let reverse = selected
            .iter()
            .rev()
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
            .join("+");
        for order in [forward, reverse] {
            let text = if order.is_empty() {
                "S".to_owned()
            } else {
                format!("{order}+S")
            };
            assert_eq!(
                normalize(&text),
                ShortcutState::Chord(expected.clone()),
                "{text}"
            );
        }
    }
}
