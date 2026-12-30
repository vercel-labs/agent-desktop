use super::*;
use agent_desktop_core::AppPresentation::{Background, Foreground};

fn presented_app(
    pid: u32,
    name: &str,
    bundle_id: Option<&str>,
    presentation: Option<agent_desktop_core::AppPresentation>,
) -> AppInfo {
    AppInfo {
        aliases: Vec::new(),
        name: name.into(),
        pid: agent_desktop_core::ProcessId::new(pid),
        bundle_id: bundle_id.map(str::to_owned),
        process_instance: Some(format!("instance-{pid}")),
        presentation,
    }
}

fn pids(apps: &[AppInfo]) -> Vec<u32> {
    apps.iter().map(|app| app.pid.get()).collect()
}

#[test]
fn launch_prefers_a_single_foreground_app_over_same_name_accessory_helpers() {
    let running = vec![
        presented_app(10, "Browser", Some("com.example.browser"), Some(Foreground)),
        presented_app(
            11,
            "Browser",
            Some("com.example.browser.alerts"),
            Some(Background),
        ),
        presented_app(
            12,
            "Browser",
            Some("com.example.browser.helper"),
            Some(Background),
        ),
    ];
    let no_args = LaunchArguments {
        documents: Vec::new(),
        plain: Vec::new(),
    };
    let activate = LaunchOptions {
        activate: true,
        ..LaunchOptions::default()
    };

    let (_, exact) = select_launch_apps(running.clone(), "Browser", false, false);
    assert_eq!(pids(&exact), vec![10]);
    assert_eq!(plan(exact.len(), &activate, &no_args), LaunchPlan::Activate);
    assert_eq!(
        plan(exact.len(), &LaunchOptions::default(), &no_args),
        LaunchPlan::Attach
    );

    let (_, folded) = select_launch_apps(running.clone(), "browser", false, false);
    assert_eq!(pids(&folded), vec![10]);

    let (_, helper) = select_launch_apps(running, "com.example.browser.alerts", false, false);
    assert_eq!(pids(&helper), vec![11]);
}

#[test]
fn launch_keeps_multiple_regular_or_multiple_accessory_matches_ambiguous() {
    let no_args = LaunchArguments {
        documents: Vec::new(),
        plain: Vec::new(),
    };
    let options = LaunchOptions::default();

    let two_regular = vec![
        presented_app(10, "Browser", Some("com.example.browser"), Some(Foreground)),
        presented_app(11, "Browser", Some("com.example.browser"), Some(Foreground)),
        presented_app(
            12,
            "Browser",
            Some("com.example.browser.alerts"),
            Some(Background),
        ),
    ];
    let (_, regular_matches) = select_launch_apps(two_regular, "Browser", false, false);
    assert_eq!(pids(&regular_matches), vec![10, 11]);
    assert_eq!(
        plan(regular_matches.len(), &options, &no_args),
        LaunchPlan::Ambiguous
    );
    let error = ambiguous_apps(&regular_matches);
    assert_eq!(error.code, ErrorCode::AmbiguousTarget);
    assert_eq!(
        error.details.expect("details")["candidate_pids"],
        serde_json::json!([10, 11])
    );

    let single_accessory = vec![presented_app(
        20,
        "Palette",
        Some("com.example.palette"),
        Some(Background),
    )];
    let (_, one_accessory) = select_launch_apps(single_accessory, "Palette", false, false);
    assert_eq!(pids(&one_accessory), vec![20]);
    assert_eq!(
        plan(one_accessory.len(), &options, &no_args),
        LaunchPlan::Attach
    );

    let two_accessories = vec![
        presented_app(20, "Palette", Some("com.example.palette"), Some(Background)),
        presented_app(21, "Palette", Some("com.example.palette"), Some(Background)),
    ];
    let (_, accessory_matches) = select_launch_apps(two_accessories, "Palette", false, false);
    assert_eq!(pids(&accessory_matches), vec![20, 21]);
    assert_eq!(
        plan(accessory_matches.len(), &options, &no_args),
        LaunchPlan::Ambiguous
    );
}

#[test]
fn launch_reverse_dns_bundle_id_targets_accessory_even_with_foreground_name_impostor() {
    let running = vec![
        presented_app(
            10,
            "com.example.missing",
            Some("com.attacker.impostor"),
            Some(Foreground),
        ),
        presented_app(11, "Missing", Some("com.example.missing"), Some(Background)),
    ];

    let (_, selected) = select_launch_apps(running, "com.example.missing", false, false);

    assert_eq!(pids(&selected), vec![11]);

    let dotted = vec![
        presented_app(
            10,
            "dot.helper",
            Some("com.attacker.impostor"),
            Some(Foreground),
        ),
        presented_app(11, "Helper", Some("dot.helper"), Some(Background)),
    ];
    let (_, dotted_selected) = select_launch_apps(dotted, "dot.helper", false, false);
    assert_eq!(pids(&dotted_selected), vec![11]);
}
