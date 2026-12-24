use super::*;
use crate::adapter::{ActionOps, InputOps, ObservationOps, SystemOps};
use crate::{AdapterError, DeliverySemantics, ProcessId, WindowInfo, WindowState};

struct IdentityFocusAdapter {
    windows: Vec<WindowInfo>,
}

impl ObservationOps for IdentityFocusAdapter {
    fn list_windows(
        &self,
        filter: &WindowFilter,
        _deadline: crate::Deadline,
    ) -> Result<Vec<WindowInfo>, AdapterError> {
        if filter.focused_only {
            return Ok(Vec::new());
        }
        Ok(self.windows.clone())
    }
}

impl ActionOps for IdentityFocusAdapter {}

impl InputOps for IdentityFocusAdapter {}

impl SystemOps for IdentityFocusAdapter {
    crate::adapter::guarded_interaction_lease!();

    fn focus_window(
        &self,
        _win: &WindowInfo,
        _lease: &crate::InteractionLease,
    ) -> Result<DeliverySemantics, AdapterError> {
        Ok(DeliverySemantics::delivered_unverified())
    }

    fn focused_window(
        &self,
        _deadline: crate::Deadline,
    ) -> Result<Option<WindowInfo>, AdapterError> {
        Ok(self.windows.iter().find(|w| w.state.is_focused).cloned())
    }
}

fn candidate(id: &str, pid: u32, instance: Option<&str>, focused: bool) -> WindowInfo {
    WindowInfo {
        id: id.into(),
        title: "Editor".into(),
        app: "editor".into(),
        pid: ProcessId::new(pid),
        process_instance: instance.map(str::to_string),
        bounds: None,
        state: WindowState {
            is_focused: focused,
            visible: Some(true),
            accessible: true,
            ..Default::default()
        },
    }
}

#[test]
fn pid_selects_one_instance_when_two_windows_share_the_same_app() {
    let adapter = IdentityFocusAdapter {
        windows: vec![
            candidate("w1", 101, Some("inst-101"), false),
            candidate("w2", 202, Some("inst-202"), true),
        ],
    };

    let value = execute(
        FocusWindowArgs {
            window_id: None,
            app: Some("editor".into()),
            title: None,
            pid: Some(202),
            process_instance: None,
        },
        &adapter,
        crate::InteractionPolicy::headed(),
    )
    .unwrap();

    assert_eq!(value["focused"]["id"], "w2");
    assert_eq!(value["disposition"]["delivery"], "not_delivered");
}

#[test]
fn process_instance_selects_the_exact_window_instance() {
    let adapter = IdentityFocusAdapter {
        windows: vec![
            candidate("w1", 101, Some("inst-old"), false),
            candidate("w2", 101, Some("inst-new"), true),
        ],
    };

    let value = execute(
        FocusWindowArgs {
            window_id: None,
            app: None,
            title: None,
            pid: Some(101),
            process_instance: Some("inst-new".into()),
        },
        &adapter,
        crate::InteractionPolicy::headed(),
    )
    .unwrap();

    assert_eq!(value["focused"]["id"], "w2");
}

#[test]
fn empty_process_instance_is_rejected_before_listing_windows() {
    let adapter = IdentityFocusAdapter {
        windows: vec![candidate("w1", 101, Some("inst-101"), false)],
    };

    let err = execute(
        FocusWindowArgs {
            window_id: None,
            app: None,
            title: None,
            pid: None,
            process_instance: Some(String::new()),
        },
        &adapter,
        crate::InteractionPolicy::headed(),
    )
    .unwrap_err();

    assert_eq!(err.code(), "INVALID_ARGS");
}

#[test]
fn missing_identity_fails_closed_when_process_instance_is_requested() {
    let adapter = IdentityFocusAdapter {
        windows: vec![
            candidate("w1", 101, Some("inst-101"), false),
            candidate("w2", 202, None, false),
        ],
    };

    let err = execute(
        FocusWindowArgs {
            window_id: None,
            app: None,
            title: None,
            pid: None,
            process_instance: Some("inst-101".into()),
        },
        &adapter,
        crate::InteractionPolicy::headed(),
    )
    .unwrap_err();

    assert_eq!(err.code(), "ACTION_NOT_SUPPORTED");
}

#[test]
fn unmatched_pid_returns_window_not_found() {
    let adapter = IdentityFocusAdapter {
        windows: vec![candidate("w1", 101, Some("inst-101"), false)],
    };

    let err = execute(
        FocusWindowArgs {
            window_id: None,
            app: Some("editor".into()),
            title: None,
            pid: Some(999),
            process_instance: None,
        },
        &adapter,
        crate::InteractionPolicy::headed(),
    )
    .unwrap_err();

    assert_eq!(err.code(), "WINDOW_NOT_FOUND");
}

#[test]
fn missing_all_selectors_returns_invalid_args() {
    let adapter = IdentityFocusAdapter {
        windows: Vec::new(),
    };

    let err = execute(
        FocusWindowArgs {
            window_id: None,
            app: None,
            title: None,
            pid: None,
            process_instance: None,
        },
        &adapter,
        crate::InteractionPolicy::headed(),
    )
    .unwrap_err();

    assert_eq!(err.code(), "INVALID_ARGS");
}
