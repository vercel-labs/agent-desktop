use super::{is_linked_popup_role, linked_popup_visible, menu_visibility};

#[test]
fn menu_verification_requires_visible_nonempty_geometry() {
    let bounds = agent_desktop_core::Rect {
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 100.0,
    };
    assert_eq!(menu_visibility(None, Some(false), Some(bounds)), Some(true));
    assert_eq!(menu_visibility(Some(true), None, Some(bounds)), Some(true));
    assert_eq!(menu_visibility(None, None, Some(bounds)), None);
    assert_eq!(menu_visibility(Some(true), None, None), None);
    assert_eq!(
        menu_visibility(Some(false), Some(false), Some(bounds)),
        Some(false)
    );
    assert_eq!(
        menu_visibility(Some(true), Some(true), Some(bounds)),
        Some(false)
    );
    assert_eq!(
        menu_visibility(
            Some(true),
            Some(false),
            Some(agent_desktop_core::Rect {
                width: 0.0,
                ..bounds
            })
        ),
        Some(false)
    );
}

#[test]
fn linked_popup_roles_accept_option_containers_and_reject_static_content() {
    for role in ["AXMenu", "AXList", "AXOutline", "AXTable", "AXGrid"] {
        assert!(is_linked_popup_role(role), "{role} should be a popup role");
    }
    for role in ["AXGroup", "AXStaticText", "AXButton", "AXTextField"] {
        assert!(
            !is_linked_popup_role(role),
            "{role} should not be a popup role"
        );
    }
}

#[test]
fn linked_popup_visibility_requires_uncollapsed_nonempty_visible_bounds() {
    let bounds = agent_desktop_core::Rect {
        x: 10.0,
        y: 20.0,
        width: 200.0,
        height: 120.0,
    };
    assert!(linked_popup_visible(Some(true), None, None, Some(bounds)));
    assert!(linked_popup_visible(
        Some(true),
        None,
        Some(false),
        Some(bounds)
    ));
    assert!(linked_popup_visible(None, None, None, Some(bounds)));
    assert!(!linked_popup_visible(
        Some(false),
        Some(true),
        Some(false),
        Some(bounds)
    ));
    assert!(!linked_popup_visible(
        Some(true),
        Some(false),
        Some(false),
        Some(bounds)
    ));
    assert!(!linked_popup_visible(
        Some(true),
        None,
        Some(true),
        Some(bounds)
    ));
    assert!(!linked_popup_visible(Some(true), None, None, None));
    assert!(!linked_popup_visible(
        Some(true),
        None,
        None,
        Some(agent_desktop_core::Rect {
            height: 0.0,
            ..bounds
        })
    ));
}
