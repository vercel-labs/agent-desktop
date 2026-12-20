use crate::{KeyCombo, Modifier};

#[test]
fn to_shortcut_orders_modifiers_and_uses_the_platform_meta_name() {
    let combo = KeyCombo {
        key: "s".into(),
        modifiers: vec![
            Modifier::Meta,
            Modifier::Shift,
            Modifier::Alt,
            Modifier::Ctrl,
        ],
    };
    assert_eq!(combo.to_shortcut("cmd"), "ctrl+alt+shift+cmd+s");
    assert_eq!(combo.to_shortcut("win"), "ctrl+alt+shift+win+s");
    assert_eq!(combo.to_shortcut("super"), "ctrl+alt+shift+super+s");
    let sides = KeyCombo {
        key: "a".into(),
        modifiers: vec![Modifier::LeftMeta, Modifier::RightShift],
    };
    assert_eq!(sides.to_shortcut("cmd"), "shift+cmd+a");
}

#[test]
fn parse_combo_single_modifier_and_key() {
    let combo = KeyCombo::parse("cmd+k").expect("cmd+k is valid");
    assert_eq!(combo.key, "k");
    assert_eq!(combo.modifiers, vec![Modifier::Meta]);
}

#[test]
fn parse_combo_two_modifiers_preserved_in_declaration_order() {
    let combo = KeyCombo::parse("cmd+shift+t").expect("cmd+shift+t is valid");
    assert_eq!(combo.key, "t");
    assert_eq!(combo.modifiers, vec![Modifier::Meta, Modifier::Shift]);
}

#[test]
fn parse_combo_bare_key_yields_empty_modifier_list() {
    let combo = KeyCombo::parse("return").expect("bare key is valid");
    assert_eq!(combo.key, "return");
    assert!(combo.modifiers.is_empty());
}

#[test]
fn parse_combo_accepts_long_form_modifier_aliases() {
    let cmd = KeyCombo::parse("command+a").expect("command alias");
    assert_eq!(cmd.modifiers, vec![Modifier::Meta]);

    let meta = KeyCombo::parse("meta+a").expect("portable meta name");
    assert_eq!(meta.modifiers, vec![Modifier::Meta]);

    let alt = KeyCombo::parse("option+x").expect("option alias");
    assert_eq!(alt.modifiers, vec![Modifier::Alt]);

    let ctrl = KeyCombo::parse("control+y").expect("control alias");
    assert_eq!(ctrl.modifiers, vec![Modifier::Ctrl]);
}

#[test]
fn parse_combo_rejects_unknown_modifier_with_invalid_args_code() {
    let err = KeyCombo::parse("hyper+k").expect_err("unknown modifier must fail");
    assert_eq!(err.code(), "INVALID_ARGS");
    assert!(
        err.to_string().contains("hyper"),
        "error must name the unknown modifier, got: {}",
        err
    );
}

#[test]
fn parse_combo_rejects_empty_trailing_key() {
    let err = KeyCombo::parse("cmd+").expect_err("trailing + with no key must fail");
    assert_eq!(err.code(), "INVALID_ARGS");
}

#[test]
fn parse_combo_key_is_preserved_verbatim_without_lowercasing() {
    let combo = KeyCombo::parse("cmd+K").expect("uppercase key is valid after lowercase modifier");
    assert_eq!(
        combo.key, "K",
        "parse_combo must NOT lowercase the key — normalization is the caller's responsibility"
    );
    assert_eq!(combo.modifiers, vec![Modifier::Meta]);
}

#[test]
fn parse_combo_accepts_super_and_win_as_meta() {
    for raw in ["super+e", "win+e"] {
        let combo = KeyCombo::parse(raw).expect("platform name for the meta key");
        assert_eq!(combo.modifiers, vec![Modifier::Meta], "{raw}");
    }
}

#[test]
fn bare_uppercase_letter_means_the_shifted_key() {
    let combo = KeyCombo::parse_normalized("H").expect("H is valid");
    assert_eq!(combo.key, "h");
    assert_eq!(combo.modifiers, vec![Modifier::Shift]);
    let explicit = KeyCombo::parse_normalized("shift+H").expect("shift+H is valid");
    assert_eq!(explicit.modifiers, vec![Modifier::Shift]);
    let chord = KeyCombo::parse_normalized("Ctrl+A").expect("Ctrl+A is valid");
    assert_eq!(chord.key, "a");
    assert_eq!(chord.modifiers, vec![Modifier::Ctrl]);
    assert!(
        KeyCombo::parse_normalized("h")
            .unwrap()
            .modifiers
            .is_empty()
    );
    assert!(
        KeyCombo::parse_normalized("Return")
            .unwrap()
            .modifiers
            .is_empty()
    );
}

#[test]
fn parse_combo_names_all_eight_side_modifiers() {
    let names = [
        ("lcmd", Modifier::LeftMeta, Modifier::Meta),
        ("rcmd", Modifier::RightMeta, Modifier::Meta),
        ("lopt", Modifier::LeftAlt, Modifier::Alt),
        ("ropt", Modifier::RightAlt, Modifier::Alt),
        ("lctrl", Modifier::LeftCtrl, Modifier::Ctrl),
        ("rctrl", Modifier::RightCtrl, Modifier::Ctrl),
        ("lshift", Modifier::LeftShift, Modifier::Shift),
        ("rshift", Modifier::RightShift, Modifier::Shift),
    ];
    for (name, side, generic) in names {
        let combo = KeyCombo::parse(&format!("{name}+a")).expect(name);
        assert_eq!(combo.modifiers, vec![side.clone()], "{name}");
        assert_eq!(side.generic(), generic, "{name}");
        assert!(side.is_side_specific(), "{name}");
        let only = KeyCombo::parse(&format!("lcmd+{name}")).expect(name);
        assert_eq!(only.key, name);
        assert_eq!(only.modifiers, vec![Modifier::LeftMeta]);
    }
}

#[test]
fn parse_combo_normalized_lowercases_side_modifier_names() {
    let combo = KeyCombo::parse_normalized("RCmd + A").expect("mixed case");
    assert_eq!(combo.modifiers, vec![Modifier::RightMeta]);
    assert_eq!(combo.key, "a");
}

#[test]
fn side_modifier_names_take_any_platform_neutral_alias() {
    for (raw, expected) in [
        ("lwin+a", Modifier::LeftMeta),
        ("rwin+a", Modifier::RightMeta),
        ("lalt+f4", Modifier::LeftAlt),
        ("ralt+tab", Modifier::RightAlt),
        ("lsuper+l", Modifier::LeftMeta),
        ("lcontrol+c", Modifier::LeftCtrl),
        ("roption+x", Modifier::RightAlt),
        ("lcommand+k", Modifier::LeftMeta),
    ] {
        let combo = KeyCombo::parse(raw).expect(raw);
        assert_eq!(combo.modifiers, vec![expected], "{raw}");
    }
    assert_eq!(
        Modifier::side_from_name("LWin"),
        Some(Modifier::LeftMeta),
        "side names ignore ASCII case"
    );
    assert_eq!(
        Modifier::side_from_name("RShift"),
        Some(Modifier::RightShift)
    );
    assert_eq!(Modifier::side_from_name("win"), None);
}
