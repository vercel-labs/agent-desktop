use crate::refs::ref_token::{qualify_ref_id, resolve_ref_target, validate_ref_token};

#[test]
fn qualified_ref_selects_its_own_snapshot() {
    assert_eq!(
        resolve_ref_target("@sabc:e7").unwrap(),
        ("sabc".into(), "@e7".into())
    );
    assert_eq!(qualify_ref_id("sabc", "@e7"), "@sabc:e7");
}

#[test]
fn bare_ref_is_rejected_with_a_qualified_ref_suggestion() {
    for bare in ["@e1", "@e14", "@e999"] {
        let error = resolve_ref_target(bare).unwrap_err();
        assert_eq!(error.code(), "INVALID_ARGS");
        assert!(
            error
                .suggestion()
                .is_some_and(|s| s.contains("@s8f3k2p9:e1")),
            "{bare}: suggestion must name the qualified form"
        );
    }
}

#[test]
fn syntax_validation_accepts_only_the_qualified_form() {
    assert!(validate_ref_token("@sabc:e1").is_ok());
    assert!(validate_ref_token("@e1").is_err());
    assert!(validate_ref_token("@latest:e0").is_err());
    assert!(validate_ref_token("@sabc:e").is_err());
    assert!(validate_ref_token("sabc:e1").is_err());
}

#[test]
fn a_ref_prefixed_twice_is_named_as_a_ref_with_the_same_suggestion() {
    let error = resolve_ref_target("@sabc:@sabc:e7").unwrap_err();

    assert_eq!(error.code(), "INVALID_ARGS");
    assert!(
        error
            .to_string()
            .contains("Invalid ref_id '@sabc:@sabc:e7'")
    );
    assert!(
        error
            .suggestion()
            .is_some_and(|s| s.contains("already holds"))
    );
}

#[test]
fn an_empty_ref_names_the_unset_variable_not_the_ref_syntax() {
    for empty in ["", " ", "\t"] {
        let error = resolve_ref_target(empty).unwrap_err();
        assert_eq!(error.code(), "INVALID_ARGS");
        assert!(
            error
                .suggestion()
                .is_some_and(|s| s.contains("The ref is empty")),
            "{empty:?}: suggestion must say the ref was empty"
        );
    }
    assert!(
        resolve_ref_target("@e5")
            .unwrap_err()
            .suggestion()
            .is_some_and(|s| !s.contains("The ref is empty"))
    );
}

#[test]
fn plain_text_in_place_of_a_ref_points_at_find() {
    for text in ["Save", "Aceptar", "OK button"] {
        let suggestion = resolve_ref_target(text)
            .unwrap_err()
            .suggestion()
            .map(str::to_owned);
        assert!(
            suggestion
                .as_deref()
                .is_some_and(|s| s.contains("This is not a ref") && s.contains("find --app")),
            "{text:?}: suggestion must say to find the element first, got {suggestion:?}"
        );
    }
}

#[test]
fn a_ref_without_its_at_sign_is_given_back_with_it() {
    let error = resolve_ref_target("sabc:e7").unwrap_err();
    assert!(
        error
            .suggestion()
            .is_some_and(|s| s.contains("missing its leading @") && s.contains("@sabc:e7"))
    );
    assert!(
        resolve_ref_target("e5")
            .unwrap_err()
            .suggestion()
            .is_some_and(|s| s.contains("A bare @eN ref is not accepted")),
        "a bare local ref keeps the qualified-ref suggestion"
    );
}

#[test]
fn several_values_in_one_ref_name_the_one_to_pass() {
    for several in [
        "@sabc:e7\n@sabc:e8",
        "@sabc:e7 extra",
        " @sabc:e7  @sdef:e2 ",
    ] {
        let error = resolve_ref_target(several).unwrap_err();
        assert!(
            error
                .suggestion()
                .is_some_and(|s| s.contains("more than one ref") && s.contains("@sabc:e7")),
            "{several:?}: suggestion must name one ref to pass"
        );
    }
}

#[test]
fn a_ref_padded_with_whitespace_is_given_back_trimmed() {
    for padded in ["@sabc:e7\n", " @sabc:e7", "\t@sabc:e7 "] {
        let error = resolve_ref_target(padded).unwrap_err();
        assert!(
            error
                .suggestion()
                .is_some_and(|s| s.contains("line break around it") && s.ends_with("as @sabc:e7.")),
            "{padded:?}: suggestion must give the trimmed ref"
        );
    }
}
