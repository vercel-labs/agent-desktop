use agent_desktop_core::{KeyCombo, Modifier};

use super::imp::{char_key_name, format_shortcut, special_virtual_key_name};

#[test]
fn command_only_letter_uses_lowercase_char() {
    assert_eq!(
        format_shortcut("c", Some(0), None).as_deref(),
        Some("cmd+c")
    );
}

#[test]
fn modifier_bits_map_to_words_in_fixed_order() {
    let ctrl_option_shift_cmd = 4 | 2 | 1;
    assert_eq!(
        format_shortcut("p", Some(ctrl_option_shift_cmd), None).as_deref(),
        Some("ctrl+alt+shift+cmd+p")
    );
}

#[test]
fn no_command_bit_suppresses_the_command_word() {
    assert_eq!(format_shortcut("1", Some(8), None).as_deref(), Some("1"));
    assert_eq!(
        format_shortcut("1", Some(8 | 2), None).as_deref(),
        Some("alt+1")
    );
}

/// `commands::combo::parse_combo` accepts exactly these four words as
/// modifiers; `option` and `control` are their long-form aliases.
#[test]
fn every_emitted_modifier_is_one_press_accepts() {
    const PRESS_MODIFIERS: [&str; 4] = ["ctrl", "alt", "shift", "cmd"];
    let chords = [
        format_shortcut("p", Some(4 | 2 | 1), None),
        format_shortcut("1", Some(8 | 2), None),
        format_shortcut("n", Some(2), None),
        format_shortcut("x", Some(8 | 4), None),
        format_shortcut("", Some(0), Some(36)),
        format_shortcut("c", Some(0), None),
    ];
    for chord in chords.into_iter().flatten() {
        let Some((modifiers, _key)) = chord.rsplit_once('+') else {
            continue;
        };
        for word in modifiers.split('+') {
            assert!(
                PRESS_MODIFIERS.contains(&word),
                "{chord} uses `{word}`, which press does not parse"
            );
        }
    }
}

#[test]
fn layout_independent_special_virtual_key_wins_over_glyph_or_placeholder_char() {
    assert_eq!(
        format_shortcut("", Some(0), Some(36)).as_deref(),
        Some("cmd+return")
    );
    assert_eq!(
        format_shortcut("x", Some(0), Some(121)).as_deref(),
        Some("cmd+pagedown")
    );
    assert_eq!(
        format_shortcut("⎋", Some(2), Some(53)).as_deref(),
        Some("alt+cmd+escape")
    );
    assert_eq!(
        format_shortcut("\u{08}", Some(0), Some(51)).as_deref(),
        Some("cmd+delete")
    );
    assert_eq!(
        format_shortcut("\u{F700}", Some(0), Some(126)).as_deref(),
        Some("cmd+up")
    );
    assert_eq!(
        format_shortcut("\t", Some(8 | 4), Some(48)).as_deref(),
        Some("ctrl+tab")
    );
}

/// On non-US keyboard layouts (such as German QWERTZ where code 6 is `Y`,
/// French AZERTY where code 0 is `Q`, or Japanese JIS where code 30 is `[`),
/// the provider's character must win over a layout-dependent virtual key code,
/// and a bare layout-dependent code with no character must be omitted rather
/// than guessed from US ANSI.
#[test]
fn non_us_layout_character_is_not_overwritten_by_ansi_virtual_key() {
    assert_eq!(
        format_shortcut("Y", Some(0), Some(6)).as_deref(),
        Some("cmd+y")
    );
    assert_eq!(
        format_shortcut("Q", Some(0), Some(0)).as_deref(),
        Some("cmd+q")
    );
    assert_eq!(
        format_shortcut("[", Some(0), Some(30)).as_deref(),
        Some("cmd+[")
    );
    assert_eq!(format_shortcut("", Some(0), Some(6)), None);
    assert_eq!(format_shortcut("", Some(0), Some(0)), None);
    assert_eq!(format_shortcut("", Some(0), Some(30)), None);
}

/// Modifier bits outside shift/option/control/no-command (such as bit `1 << 4`
/// for Fn/Globe, yielding `24` with no-command on macOS Emoji & Symbols and
/// Full Screen menu items) cannot be sent by `press` and are omitted.
#[test]
fn unsupported_modifier_bits_are_omitted() {
    assert_eq!(format_shortcut("E", Some(24), None), None);
    assert_eq!(format_shortcut("F", Some(16), None), None);
    assert_eq!(format_shortcut("C", Some(-1), None), None);
}

/// Emoji (such as Dictation's microphone with virtual key 128), `+` (which
/// breaks `+`-joined combo parsing), non-ASCII letters, and `f13`-`f15` are
/// outside `press`'s accepted key vocabulary and are omitted.
#[test]
fn unpressable_characters_and_unsupported_function_keys_are_omitted() {
    assert_eq!(format_shortcut("🎤", Some(8), Some(128)), None);
    assert_eq!(format_shortcut("+", Some(0), None), None);
    assert_eq!(format_shortcut("ü", Some(0), None), None);
    assert_eq!(format_shortcut("", Some(0), Some(105)), None);
    assert_eq!(format_shortcut("", Some(0), Some(107)), None);
    assert_eq!(format_shortcut("", Some(0), Some(113)), None);
}

#[test]
fn control_and_space_chars_map_to_named_keys_without_virtual_key() {
    assert_eq!(
        format_shortcut(" ", Some(0), None).as_deref(),
        Some("cmd+space")
    );
    assert_eq!(
        format_shortcut("\t", Some(8 | 4), None).as_deref(),
        Some("ctrl+tab")
    );
    assert_eq!(
        format_shortcut("\r", Some(0), None).as_deref(),
        Some("cmd+return")
    );
    assert_eq!(
        format_shortcut("\u{08}", Some(0), None).as_deref(),
        Some("cmd+delete")
    );
    assert_eq!(
        format_shortcut("\u{1b}", Some(0), None).as_deref(),
        Some("cmd+escape")
    );
}

#[test]
fn uppercase_char_is_lowered() {
    assert_eq!(
        format_shortcut("Z", Some(0), None).as_deref(),
        Some("cmd+z")
    );
}

#[test]
fn nothing_bound_yields_none() {
    assert_eq!(format_shortcut("", None, None), None);
    assert_eq!(format_shortcut("", Some(0), None), None);
    assert_eq!(format_shortcut("", None, Some(200)), None);
}

fn assert_pressable_chord(chord: &str, expected_key: &str) {
    assert!(!chord.contains(' '), "{chord} must not contain spaces");
    let parts: Vec<&str> = chord.split('+').collect();
    let key = parts
        .last()
        .copied()
        .filter(|k| !k.is_empty())
        .expect("chord must end with a non-empty key token");
    assert_eq!(key, expected_key);
    for &part in &parts[..parts.len() - 1] {
        assert!(
            Modifier::from_name(part).is_some(),
            "{chord} uses `{part}`, which Modifier::from_name rejects"
        );
    }
    if crate::input::keyboard::keyboard_map::punctuation(key).is_none() {
        assert!(
            crate::input::keyboard::keyboard_map::key_code(&KeyCombo {
                key: key.to_owned(),
                modifiers: Vec::new(),
            })
            .is_ok(),
            "keyboard_map must accept key `{key}` from chord `{chord}`"
        );
    }
}

#[test]
fn every_emitted_special_and_character_key_is_accepted_by_press() {
    for code in 0..=127_i64 {
        if let Some(name) = special_virtual_key_name(code) {
            let chord = format_shortcut("", Some(0), Some(code)).unwrap();
            assert_pressable_chord(&chord, name);
        }
    }

    for ch in ('a'..='z')
        .chain('A'..='Z')
        .chain('0'..='9')
        .chain([',', '.', '/', ';', '\'', '[', ']', '\\', '-', '=', '`', ' '])
    {
        let raw = ch.to_string();
        let key = char_key_name(&raw).expect("supported ASCII char must map");
        let chord = format_shortcut(&raw, Some(0), None).unwrap();
        assert_pressable_chord(&chord, &key);
    }
}

#[test]
fn special_virtual_key_table_excludes_layout_dependent_codes() {
    assert_eq!(special_virtual_key_name(0), None);
    assert_eq!(special_virtual_key_name(6), None);
    assert_eq!(special_virtual_key_name(30), None);
    assert_eq!(special_virtual_key_name(36), Some("return"));
    assert_eq!(special_virtual_key_name(48), Some("tab"));
    assert_eq!(special_virtual_key_name(49), Some("space"));
    assert_eq!(special_virtual_key_name(51), Some("delete"));
    assert_eq!(special_virtual_key_name(53), Some("escape"));
    assert_eq!(special_virtual_key_name(117), Some("forwarddelete"));
    assert_eq!(special_virtual_key_name(121), Some("pagedown"));
    assert_eq!(special_virtual_key_name(122), Some("f1"));
    assert_eq!(special_virtual_key_name(123), Some("left"));
    assert_eq!(special_virtual_key_name(127), None);
}
