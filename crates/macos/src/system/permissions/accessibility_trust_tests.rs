use super::*;

#[test]
fn product_version_parser_handles_release_strings_and_rejects_malformed_input() {
    assert_eq!(parse_product_version("27.3"), Some((27, 3)));
    assert_eq!(parse_product_version("27.3.1\n"), Some((27, 3)));
    assert_eq!(parse_product_version("27"), Some((27, 0)));
    assert_eq!(parse_product_version("15.4.1"), Some((15, 4)));
    assert_eq!(parse_product_version(""), None);
    assert_eq!(parse_product_version("27.3.0.1"), None);
    assert_eq!(parse_product_version("27.beta"), None);
}

#[test]
fn permission_flow_switches_at_27_0_and_27_3_boundaries() {
    assert_eq!(
        PermissionFlow::for_version(Some((26, 9))),
        PermissionFlow::Accessibility
    );
    assert_eq!(
        PermissionFlow::for_version(Some((27, 0))),
        PermissionFlow::DeviceControl
    );
    assert_eq!(
        PermissionFlow::for_version(Some((27, 2))),
        PermissionFlow::DeviceControl
    );
    assert_eq!(
        PermissionFlow::for_version(Some((27, 3))),
        PermissionFlow::ProtectionOverride
    );
    assert_eq!(
        PermissionFlow::for_version(Some((28, 0))),
        PermissionFlow::ProtectionOverride
    );
    assert_eq!(
        PermissionFlow::for_version(None),
        PermissionFlow::Accessibility
    );
}

#[test]
fn suggestions_match_each_os_regime() {
    assert!(
        PermissionFlow::Accessibility
            .accessibility_denied_suggestion()
            .contains("drag into the list")
    );
    assert!(
        PermissionFlow::DeviceControl
            .accessibility_denied_suggestion()
            .contains("Device Control and Data Access")
    );
    let ax_27_3 = PermissionFlow::ProtectionOverride.accessibility_denied_suggestion();
    assert!(ax_27_3.contains("System & App Protection Override"));
    assert!(ax_27_3.contains("Recently Requested"));
    assert!(!ax_27_3.contains("drag"));

    let sr_27_3 = PermissionFlow::ProtectionOverride.screen_recording_denied_suggestion();
    assert!(sr_27_3.contains("Screen & System Audio Recording"));
    assert!(!sr_27_3.contains("drag"));
}

#[test]
fn accessibility_trust_fails_closed_when_scoped_or_missing_wildcard_on_27_3() {
    let legacy = PermissionFlow::Accessibility;
    let override_flow = PermissionFlow::ProtectionOverride;

    assert_eq!(
        AccessibilityTrust::classify(false, Some(true), override_flow),
        AccessibilityTrust::Denied
    );
    assert_eq!(
        AccessibilityTrust::classify(true, None, legacy),
        AccessibilityTrust::Full
    );
    assert_eq!(
        AccessibilityTrust::classify(true, None, override_flow),
        AccessibilityTrust::ScopedToSelectedApps
    );
    assert_eq!(
        AccessibilityTrust::classify(true, Some(false), override_flow),
        AccessibilityTrust::ScopedToSelectedApps
    );
    assert_eq!(
        AccessibilityTrust::classify(true, Some(true), override_flow),
        AccessibilityTrust::Full
    );
}
