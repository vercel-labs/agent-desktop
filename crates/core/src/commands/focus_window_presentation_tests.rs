use super::*;
use crate::AppPresentation::{Background, Foreground};
use crate::adapter::{ActionOps, InputOps, ObservationOps, SystemOps};
use crate::{AdapterError, AppInfo, DeliverySemantics, ProcessId, WindowInfo};
use std::sync::Mutex;

struct PresentationFocusAdapter {
    apps: Vec<AppInfo>,
    windows: Vec<WindowInfo>,
    focused: Mutex<Option<WindowInfo>>,
}

impl PresentationFocusAdapter {
    fn new(apps: Vec<AppInfo>, windows: Vec<WindowInfo>) -> Self {
        Self {
            apps,
            windows,
            focused: Mutex::new(None),
        }
    }
}

impl ObservationOps for PresentationFocusAdapter {
    fn query_app_inventory(
        &self,
        query: crate::AppInventoryQuery<'_>,
        _deadline: crate::Deadline,
    ) -> Result<crate::AppInventory, AdapterError> {
        Ok(query.answer(self.apps.clone()))
    }

    fn list_windows(
        &self,
        filter: &WindowFilter,
        _deadline: crate::Deadline,
    ) -> Result<Vec<WindowInfo>, AdapterError> {
        if filter.focused_only {
            return Ok(self.focused.lock().unwrap().clone().into_iter().collect());
        }
        let Some(app_name) = filter.app.as_deref() else {
            return Ok(self.windows.clone());
        };
        let matched_pids = crate::AppInventoryQuery::Exact {
            name: app_name,
            bundle_id: None,
        }
        .select(self.apps.clone())
        .into_iter()
        .map(|app| app.pid)
        .collect::<Vec<_>>();
        Ok(self
            .windows
            .iter()
            .filter(|window| matched_pids.contains(&window.pid))
            .cloned()
            .collect())
    }
}

impl ActionOps for PresentationFocusAdapter {}
impl InputOps for PresentationFocusAdapter {}

impl SystemOps for PresentationFocusAdapter {
    crate::adapter::guarded_interaction_lease!();

    fn focus_window(
        &self,
        win: &WindowInfo,
        _lease: &crate::InteractionLease,
    ) -> Result<DeliverySemantics, AdapterError> {
        let mut focused = win.clone();
        focused.state.is_focused = true;
        *self.focused.lock().unwrap() = Some(focused);
        Ok(DeliverySemantics::delivered_unverified())
    }

    fn focused_window(
        &self,
        _deadline: crate::Deadline,
    ) -> Result<Option<WindowInfo>, AdapterError> {
        Ok(self.focused.lock().unwrap().clone())
    }
}

fn app_info(
    pid: u32,
    name: &str,
    bundle_id: &str,
    presentation: crate::AppPresentation,
) -> AppInfo {
    AppInfo {
        aliases: Vec::new(),
        name: name.into(),
        pid: ProcessId::new(pid),
        bundle_id: Some(bundle_id.into()),
        process_instance: Some(format!("instance-{pid}")),
        presentation: Some(presentation),
    }
}

fn win(id: &str, pid: u32, app: &str, title: &str) -> WindowInfo {
    WindowInfo {
        id: id.into(),
        title: title.into(),
        app: app.into(),
        pid: ProcessId::new(pid),
        process_instance: Some(format!("instance-{pid}")),
        bounds: None,
        state: crate::WindowState {
            visible: Some(true),
            accessible: true,
            ..Default::default()
        },
    }
}

#[test]
fn focus_window_by_app_prefers_regular_app_over_same_name_accessory_helper() {
    let adapter = PresentationFocusAdapter::new(
        vec![
            app_info(10, "Browser", "com.example.browser", Foreground),
            app_info(11, "Browser", "com.example.browser.alerts", Background),
        ],
        vec![
            win("w-10", 10, "Browser", "Main"),
            win("w-11", 11, "Browser", "Notification"),
        ],
    );

    let value = execute(
        FocusWindowArgs {
            window_id: None,
            app: Some("Browser".into()),
            title: None,
        },
        &adapter,
        crate::InteractionPolicy::headed(),
    )
    .unwrap();

    assert_eq!(value["focused"]["id"], "w-10");
}

#[test]
fn focus_window_with_explicit_window_id_still_reaches_accessory_window_under_shared_app_name() {
    let adapter = PresentationFocusAdapter::new(
        vec![
            app_info(10, "Browser", "com.example.browser", Foreground),
            app_info(11, "Browser", "com.example.browser.alerts", Background),
        ],
        vec![
            win("w-10", 10, "Browser", "Main"),
            win("w-11", 11, "Browser", "Notification"),
        ],
    );

    let value = execute(
        FocusWindowArgs {
            window_id: Some("w-11".into()),
            app: Some("Browser".into()),
            title: None,
        },
        &adapter,
        crate::InteractionPolicy::headed(),
    )
    .unwrap();

    assert_eq!(value["focused"]["id"], "w-11");
}

#[test]
fn focus_window_by_bundle_id_prefers_genuine_background_owner_over_foreground_impostor() {
    let adapter = PresentationFocusAdapter::new(
        vec![
            app_info(
                10,
                "com.example.browser.alerts",
                "com.attacker.impostor",
                Foreground,
            ),
            app_info(11, "Browser", "com.example.browser.alerts", Background),
        ],
        vec![
            win("w-10", 10, "com.example.browser.alerts", "Impostor"),
            win("w-11", 11, "Browser", "Notification"),
        ],
    );

    let value = execute(
        FocusWindowArgs {
            window_id: None,
            app: Some("com.example.browser.alerts".into()),
            title: None,
        },
        &adapter,
        crate::InteractionPolicy::headed(),
    )
    .unwrap();

    assert_eq!(value["focused"]["id"], "w-11");
}

#[test]
fn focus_window_keeps_multiple_regular_windows_ambiguous_without_accessory_helper() {
    let adapter = PresentationFocusAdapter::new(
        vec![
            app_info(10, "Browser", "com.example.browser", Foreground),
            app_info(12, "Browser", "com.example.browser", Foreground),
            app_info(11, "Browser", "com.example.browser.alerts", Background),
        ],
        vec![
            win("w-10", 10, "Browser", "Window A"),
            win("w-12", 12, "Browser", "Window B"),
            win("w-11", 11, "Browser", "Notification"),
        ],
    );

    let err = execute(
        FocusWindowArgs {
            window_id: None,
            app: Some("Browser".into()),
            title: None,
        },
        &adapter,
        crate::InteractionPolicy::headed(),
    )
    .unwrap_err();

    assert_eq!(err.code(), "AMBIGUOUS_TARGET");
    let AppError::Adapter(adapter_err) = err else {
        panic!("expected adapter error");
    };
    let details = adapter_err.details.expect("details");
    let ids = details["candidates"]
        .as_array()
        .expect("candidates")
        .iter()
        .map(|candidate| candidate["id"].as_str().expect("id"))
        .collect::<Vec<_>>();
    assert_eq!(ids, vec!["w-10", "w-12"]);
}

#[test]
fn focus_window_still_focuses_accessory_only_app_and_rejects_windowless_regular_app() {
    let accessory_only = PresentationFocusAdapter::new(
        vec![app_info(20, "Palette", "com.example.palette", Background)],
        vec![win("w-20", 20, "Palette", "Palette")],
    );
    let focused = execute(
        FocusWindowArgs {
            window_id: None,
            app: Some("Palette".into()),
            title: None,
        },
        &accessory_only,
        crate::InteractionPolicy::headed(),
    )
    .unwrap();
    assert_eq!(focused["focused"]["id"], "w-20");

    let windowless_regular = PresentationFocusAdapter::new(
        vec![
            app_info(10, "Browser", "com.example.browser", Foreground),
            app_info(11, "Browser", "com.example.browser.alerts", Background),
        ],
        vec![win("w-11", 11, "Browser", "Notification")],
    );
    let err = execute(
        FocusWindowArgs {
            window_id: None,
            app: Some("Browser".into()),
            title: None,
        },
        &windowless_regular,
        crate::InteractionPolicy::headed(),
    )
    .unwrap_err();
    assert_eq!(err.code(), "WINDOW_NOT_FOUND");
}
