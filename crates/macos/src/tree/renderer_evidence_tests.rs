use super::*;

#[test]
fn content_containers_prove_a_native_tree() {
    for role in [
        "scrollarea",
        "table",
        "outline",
        "list",
        "row",
        "cell",
        "grid",
    ] {
        assert!(is_native_content_role(role), "{role}");
    }
}

#[test]
fn window_chrome_and_generic_groups_prove_nothing() {
    for role in [
        "window",
        "button",
        "group",
        "toolbar",
        "statictext",
        "textfield",
        "webarea",
    ] {
        assert!(!is_native_content_role(role), "{role}");
    }
}

#[test]
fn a_tab_strip_scroll_area_is_chrome_but_what_it_scrolls_is_not() {
    assert!(!proves_native_content("scrollarea", true));
    assert!(proves_native_content("scrollarea", false));
    for role in ["table", "outline", "list", "row", "cell", "grid"] {
        assert!(proves_native_content(role, true), "{role}");
    }
    assert!(!proves_native_content("group", false));
}
