use crate::{
    ActionOps, AdapterError, AppInfo, AppInventory, AppInventoryQuery, Deadline, InputOps,
    ObservationOps, SystemOps,
};

struct FilteredInventory;

impl ObservationOps for FilteredInventory {
    fn query_app_inventory(
        &self,
        query: AppInventoryQuery<'_>,
        _deadline: Deadline,
    ) -> Result<AppInventory, AdapterError> {
        match query {
            AppInventoryQuery::NameOrAlias(name) => assert_eq!(name, "Example"),
            AppInventoryQuery::Exact { name, bundle_id } => {
                assert_eq!(name, "Example");
                assert!(bundle_id.is_none() || bundle_id == Some("org.example.editor"));
            }
            AppInventoryQuery::All => panic!("unrelated applications must not be enriched"),
        }
        Ok(AppInventory {
            apps: vec![app()],
            skipped: Vec::new(),
        })
    }
}

impl ActionOps for FilteredInventory {}
impl InputOps for FilteredInventory {}
impl SystemOps for FilteredInventory {}

fn app() -> AppInfo {
    AppInfo {
        aliases: Vec::new(),
        name: "Example".into(),
        pid: crate::ProcessId::new(42),
        bundle_id: Some("org.example.editor".into()),
        process_instance: Some("generation".into()),
        presentation: None,
    }
}

#[test]
fn filtered_inventory_serves_listing_lookup_and_mutation_without_global_discovery() {
    let listed = crate::commands::list_apps::execute(
        crate::commands::list_apps::ListAppsArgs {
            app: Some("Example".into()),
            timeout_ms: None,
        },
        &FilteredInventory,
    )
    .unwrap();
    assert_eq!(listed["apps"][0]["pid"], 42);
    let resolved = crate::system::app_lookup::resolve_app(
        Some("Example"),
        &FilteredInventory,
        Deadline::standard().unwrap(),
    )
    .unwrap();
    let live = crate::system::app_lookup::revalidate_app_for_mutation(
        &FilteredInventory,
        &resolved,
        Deadline::standard().unwrap(),
    )
    .unwrap();
    assert_eq!(live.process_instance.as_deref(), Some("generation"));
}

struct IncompleteAfterLease(std::sync::atomic::AtomicUsize);

impl ObservationOps for IncompleteAfterLease {
    fn query_app_inventory(
        &self,
        _query: AppInventoryQuery<'_>,
        _deadline: Deadline,
    ) -> Result<AppInventory, AdapterError> {
        let calls = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(AppInventory {
            apps: vec![app()],
            skipped: if calls == 0 {
                Vec::new()
            } else {
                vec![serde_json::json!({"field":"identity"})]
            },
        })
    }
}
impl ActionOps for IncompleteAfterLease {}
impl InputOps for IncompleteAfterLease {}
impl SystemOps for IncompleteAfterLease {
    crate::adapter::guarded_interaction_lease!();

    fn close_app(
        &self,
        _app: &AppInfo,
        _force: bool,
        _lease: &crate::InteractionLease,
        _policy: crate::InteractionPolicy,
    ) -> Result<crate::OperationReport, AdapterError> {
        panic!("incomplete post-lease inventory must not authorize mutation")
    }
}

#[test]
fn incomplete_post_lease_inventory_refuses_close_before_delivery() {
    let error = crate::commands::close_app::execute(
        crate::commands::close_app::CloseAppArgs {
            window_id: None,
            app: "Example".into(),
            force: false,
            policy: crate::InteractionPolicy::headless(),
        },
        &IncompleteAfterLease(std::sync::atomic::AtomicUsize::new(0)),
    )
    .unwrap_err();
    assert_eq!(error.code(), "APP_UNRESPONSIVE");
}
#[test]
fn adapters_can_share_the_display_name_query_contract() {
    use crate::AppInventoryQuery;
    let query = AppInventoryQuery::NameOrAlias("\u{2067}ÉDITOR\u{2069}   app");
    assert!(query.matches_display_name("My Éditor\nApp Helper"));
    assert!(!query.matches_display_name("Éditor Different App"));
    assert!(
        !AppInventoryQuery::Exact {
            name: "editor",
            bundle_id: None
        }
        .matches_display_name("editor-helper")
    );
}

fn record(pid: u32, name: &str, aliases: &[&str]) -> AppInfo {
    AppInfo {
        name: name.into(),
        pid: crate::ProcessId::new(pid),
        bundle_id: None,
        process_instance: None,
        presentation: None,
        aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
    }
}

fn pids(apps: &[AppInfo]) -> Vec<u32> {
    apps.iter().map(|app| app.pid.get()).collect()
}

#[test]
fn an_application_named_by_the_query_outranks_one_that_only_aliases_it() {
    let apps = vec![record(10, "code", &[]), record(20, "electron", &["code"])];
    let exact = AppInventoryQuery::Exact {
        name: "CODE",
        bundle_id: None,
    };

    assert_eq!(pids(&exact.select(apps.clone())), vec![10]);
    assert_eq!(
        pids(&AppInventoryQuery::NameOrAlias("code").select(apps)),
        vec![10, 20]
    );
}

#[test]
fn an_alias_answers_every_query_that_takes_an_identifier() {
    let apps = vec![
        record(10, "python3.12", &["Calculator"]),
        record(20, "bash", &[]),
    ];

    assert_eq!(
        pids(
            &AppInventoryQuery::Exact {
                name: "calculator",
                bundle_id: None
            }
            .select(apps.clone())
        ),
        vec![10]
    );
    assert_eq!(
        pids(&AppInventoryQuery::NameOrAlias("Calculator").select(apps.clone())),
        vec![10]
    );
    assert!(apps[0].matches_identifier("calculator"));
    assert!(!apps[0].is_named("calculator"));
}

fn presented(
    pid: u32,
    name: &str,
    bundle_id: Option<&str>,
    presentation: Option<crate::AppPresentation>,
) -> AppInfo {
    AppInfo {
        bundle_id: bundle_id.map(str::to_owned),
        presentation,
        ..record(pid, name, &[])
    }
}

#[test]
fn prefer_foreground_selects_regular_apps_over_background_and_unclassified_helpers() {
    use crate::AppPresentation::{Background, Foreground};

    let exact = AppInventoryQuery::Exact {
        name: "Browser",
        bundle_id: None,
    };
    let mixed = vec![
        presented(10, "Browser", Some("com.example.browser"), Some(Foreground)),
        presented(
            11,
            "Browser",
            Some("com.example.browser.alerts"),
            Some(Background),
        ),
        presented(
            12,
            "Browser",
            Some("com.example.browser.helper"),
            Some(Background),
        ),
        presented(13, "Browser", None, None),
    ];
    assert_eq!(pids(&exact.prefer_foreground(mixed)), vec![10]);

    let two_regular = vec![
        presented(10, "Browser", Some("com.example.browser"), Some(Foreground)),
        presented(11, "Browser", Some("com.example.browser"), Some(Foreground)),
        presented(
            12,
            "Browser",
            Some("com.example.browser.alerts"),
            Some(Background),
        ),
    ];
    assert_eq!(pids(&exact.prefer_foreground(two_regular)), vec![10, 11]);
}

#[test]
fn prefer_foreground_preserves_candidates_when_no_foreground_app_matches() {
    use crate::AppPresentation::Background;

    let palette = AppInventoryQuery::Exact {
        name: "Palette",
        bundle_id: None,
    };
    assert_eq!(
        pids(&palette.prefer_foreground(vec![presented(
            20,
            "Palette",
            Some("com.example.palette"),
            Some(Background),
        )])),
        vec![20]
    );
    assert_eq!(
        pids(&palette.prefer_foreground(vec![
            presented(20, "Palette", Some("com.example.palette"), Some(Background)),
            presented(21, "Palette", Some("com.example.palette"), Some(Background)),
        ])),
        vec![20, 21]
    );
    let tool = AppInventoryQuery::Exact {
        name: "Tool",
        bundle_id: None,
    };
    assert_eq!(
        pids(&tool.prefer_foreground(vec![
            presented(30, "Tool", None, None),
            presented(31, "Tool", None, None),
        ])),
        vec![30, 31]
    );
    assert!(tool.prefer_foreground(Vec::new()).is_empty());
}

#[test]
fn foreground_display_name_impostor_cannot_hijack_background_bundle_id_lookup() {
    use crate::AppPresentation::{Background, Foreground};

    let impostor = presented(
        10,
        "com.example.helper",
        Some("com.attacker.impostor"),
        Some(Foreground),
    );
    let genuine = presented(11, "Helper", Some("com.example.helper"), Some(Background));
    let query = AppInventoryQuery::Exact {
        name: "com.example.helper",
        bundle_id: None,
    };
    let folded_query = AppInventoryQuery::Exact {
        name: "COM.EXAMPLE.HELPER",
        bundle_id: None,
    };

    assert_eq!(
        pids(&query.prefer_foreground(query.select(vec![impostor.clone(), genuine.clone()]))),
        vec![11]
    );
    assert_eq!(
        pids(
            &folded_query
                .prefer_foreground(folded_query.select(vec![impostor.clone(), genuine.clone()]))
        ),
        vec![11]
    );

    let second_genuine = presented(12, "Helper", Some("com.example.helper"), Some(Background));
    assert_eq!(
        pids(&query.prefer_foreground(query.select(vec![impostor, genuine, second_genuine]))),
        vec![11, 12]
    );
}
