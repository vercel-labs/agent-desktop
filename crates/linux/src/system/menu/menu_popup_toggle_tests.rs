use super::in_window;
use crate::system::menu::menu_fixture::*;

fn top_levels(found: &[super::Found<'_>]) -> Vec<bool> {
    found.iter().map(|popup| popup.top_level).collect()
}

#[test]
fn a_pressed_toggle_that_advertises_the_popup_opens_the_menu_button() {
    use crate::tree::vocabulary::states::{EXPANDED, PRESSED};
    let panel = node(
        PANEL,
        "",
        &[SHOWING],
        vec![node(BUTTON, "Browse", &[SHOWING], vec![])],
    );
    let inner = node(TOGGLE, "Open", &[SHOWING, PRESSED, HAS_POPUP], vec![]);
    let opener = node(BUTTON, "Open", &[SHOWING, EXPANDED], vec![inner, panel]);
    let found = in_window(&opener);
    assert_eq!(top_levels(&found), [false]);
    assert_eq!(
        found[0].root.payload.node.traits.role.present(),
        Some(&PANEL)
    );
    assert_eq!(found[0].items, 1);
}

#[test]
fn a_popup_flag_on_an_unpressed_toggle_does_not_open_the_menu_button() {
    use crate::tree::vocabulary::states::{EXPANDED, PRESSED};
    let panel = node(
        PANEL,
        "",
        &[SHOWING],
        vec![node(BUTTON, "Browse", &[SHOWING], vec![])],
    );
    let inner = node(TOGGLE, "Open", &[SHOWING, PRESSED], vec![]);
    let split = node(TOGGLE, "More", &[SHOWING, HAS_POPUP], vec![]);
    let opener = node(
        BUTTON,
        "Open",
        &[SHOWING, EXPANDED],
        vec![inner, panel, split],
    );
    assert!(in_window(&opener).is_empty());
}
