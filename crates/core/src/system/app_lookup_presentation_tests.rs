use super::*;
use crate::AppPresentation::{Background, Foreground};
use crate::adapter::{ActionOps, InputOps, ObservationOps, SystemOps};

struct InventoryAdapter {
    apps: Vec<AppInfo>,
}

impl ObservationOps for InventoryAdapter {
    fn query_app_inventory(
        &self,
        query: crate::AppInventoryQuery<'_>,
        _deadline: Deadline,
    ) -> Result<crate::AppInventory, AdapterError> {
        Ok(query.answer(self.apps.clone()))
    }
}

impl ActionOps for InventoryAdapter {}
impl InputOps for InventoryAdapter {}
impl SystemOps for InventoryAdapter {}

fn presented(
    pid: u32,
    name: &str,
    bundle_id: Option<&str>,
    presentation: Option<crate::AppPresentation>,
) -> AppInfo {
    AppInfo {
        aliases: Vec::new(),
        name: name.into(),
        pid: crate::ProcessId::new(pid),
        bundle_id: bundle_id.map(str::to_owned),
        process_instance: Some(format!("generation-{pid}")),
        presentation,
    }
}

#[test]
fn single_foreground_app_outranks_same_name_background_helpers() {
    let adapter = InventoryAdapter {
        apps: vec![
            presented(42, "Browser", Some("com.example.browser"), Some(Foreground)),
            presented(
                43,
                "Browser",
                Some("com.example.browser.alerts"),
                Some(Background),
            ),
            presented(
                44,
                "Browser",
                Some("com.example.browser.helper"),
                Some(Background),
            ),
        ],
    };

    let exact = resolve_app(Some("Browser"), &adapter, Deadline::standard().unwrap()).unwrap();
    let folded = resolve_app(Some("browser"), &adapter, Deadline::standard().unwrap()).unwrap();

    assert_eq!(exact.pid, crate::ProcessId::new(42));
    assert_eq!(folded.pid, crate::ProcessId::new(42));
}

#[test]
fn multiple_foreground_apps_stay_ambiguous_without_listing_background_helpers() {
    let adapter = InventoryAdapter {
        apps: vec![
            presented(42, "Browser", Some("com.example.browser"), Some(Foreground)),
            presented(43, "Browser", Some("com.example.browser"), Some(Foreground)),
            presented(
                44,
                "Browser",
                Some("com.example.browser.alerts"),
                Some(Background),
            ),
        ],
    };

    let error = resolve_app(Some("Browser"), &adapter, Deadline::standard().unwrap()).unwrap_err();

    assert_eq!(error.code(), "AMBIGUOUS_TARGET");
    let AppError::Adapter(adapter_error) = error else {
        panic!("expected adapter error");
    };
    let details = adapter_error.details.expect("ambiguity details");
    assert_eq!(details["candidate_pids"], serde_json::json!([42, 43]));
}

#[test]
fn background_only_app_still_resolves_and_multiple_background_apps_stay_ambiguous() {
    let single = InventoryAdapter {
        apps: vec![presented(
            50,
            "Palette",
            Some("com.example.palette"),
            Some(Background),
        )],
    };
    let resolved = resolve_app(Some("Palette"), &single, Deadline::standard().unwrap()).unwrap();
    assert_eq!(resolved.pid, crate::ProcessId::new(50));

    let pair = InventoryAdapter {
        apps: vec![
            presented(50, "Palette", Some("com.example.palette"), Some(Background)),
            presented(51, "Palette", Some("com.example.palette"), Some(Background)),
        ],
    };
    let error = resolve_app(Some("Palette"), &pair, Deadline::standard().unwrap()).unwrap_err();
    assert_eq!(error.code(), "AMBIGUOUS_TARGET");
    let AppError::Adapter(adapter_error) = error else {
        panic!("expected adapter error");
    };
    assert_eq!(
        adapter_error.details.expect("details")["candidate_pids"],
        serde_json::json!([50, 51])
    );
}

#[test]
fn bundle_id_lookup_still_targets_background_helper_directly() {
    let adapter = InventoryAdapter {
        apps: vec![
            presented(42, "Browser", Some("com.example.browser"), Some(Foreground)),
            presented(
                43,
                "Browser",
                Some("com.example.browser.alerts"),
                Some(Background),
            ),
        ],
    };

    let helper = resolve_app(
        Some("com.example.browser.alerts"),
        &adapter,
        Deadline::standard().unwrap(),
    )
    .unwrap();

    assert_eq!(helper.pid, crate::ProcessId::new(43));
}

#[test]
fn foreground_display_name_impostor_cannot_hijack_background_bundle_id_resolution() {
    let adapter = InventoryAdapter {
        apps: vec![
            presented(
                42,
                "com.example.browser.alerts",
                Some("com.attacker.impostor"),
                Some(Foreground),
            ),
            presented(
                43,
                "Browser",
                Some("com.example.browser.alerts"),
                Some(Background),
            ),
        ],
    };

    let helper = resolve_app(
        Some("com.example.browser.alerts"),
        &adapter,
        Deadline::standard().unwrap(),
    )
    .unwrap();

    assert_eq!(helper.pid, crate::ProcessId::new(43));
}

#[test]
fn pid_pinned_owner_lookup_and_revalidation_keep_background_helper_reachable() {
    let helper = presented(
        43,
        "Browser",
        Some("com.example.browser.alerts"),
        Some(Background),
    );
    let adapter = InventoryAdapter {
        apps: vec![
            presented(42, "Browser", Some("com.example.browser"), Some(Foreground)),
            helper.clone(),
        ],
    };
    let helper_window = WindowInfo::for_process(&helper);

    let owner =
        resolve_app_owning(&helper_window, &adapter, Deadline::standard().unwrap()).unwrap();
    assert_eq!(owner.pid, crate::ProcessId::new(43));

    let without_bundle = AppInfo {
        bundle_id: None,
        ..helper
    };
    let revalidated =
        revalidate_app_for_mutation(&adapter, &without_bundle, Deadline::standard().unwrap())
            .unwrap();
    assert_eq!(revalidated.pid, crate::ProcessId::new(43));
}
