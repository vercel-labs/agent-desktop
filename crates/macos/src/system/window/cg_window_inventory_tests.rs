use super::*;
use agent_desktop_core::{ErrorCode, Rect};

fn record(app_name: &str, pid: i32, window_number: i64, visible: bool) -> WindowRecord {
    WindowRecord {
        app_name: app_name.into(),
        pid,
        title: Some("Window".into()),
        window_number,
        bounds: Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        },
        visible,
        process_instance: Some(format!("instance-{pid}")),
    }
}

/// The denial `PROC_PIDTBSDINFO` raises for a process of another user, built by
/// the same constructor the adapter uses, so these tests key on the real shape
/// and not on a copy of it.
fn cross_uid_denial(pid: i32) -> AdapterError {
    crate::system::process::process_identity::process_identity_permission_error(
        pid,
        std::io::Error::from_raw_os_error(libc::EPERM),
    )
}

#[test]
fn a_window_whose_owner_is_unreadable_is_left_out() {
    let mut records = vec![record("Target", 10, 7, true), record("Other", 418, 8, true)];

    capture_process_instances_tolerating_cross_uid_with(
        &mut records,
        Deadline::after(1000).unwrap(),
        |pid| {
            if pid == 418 {
                Err(cross_uid_denial(418))
            } else {
                Ok(Some(format!("instance-{pid}")))
            }
        },
    )
    .unwrap();

    assert_eq!(records.len(), 1);
    assert_eq!(records[0].pid, 10);
    assert_eq!(records[0].process_instance.as_deref(), Some("instance-10"));
}

#[test]
fn every_window_of_one_unreadable_owner_is_left_out() {
    let mut records = vec![
        record("Target", 10, 7, true),
        record("Other", 418, 8, true),
        record("Other", 418, 9, true),
    ];

    capture_process_instances_tolerating_cross_uid_with(
        &mut records,
        Deadline::after(1000).unwrap(),
        |pid| {
            if pid == 418 {
                Err(cross_uid_denial(418))
            } else {
                Ok(Some(format!("instance-{pid}")))
            }
        },
    )
    .unwrap();

    assert_eq!(records.len(), 1);
    assert_eq!(records[0].pid, 10);
}

#[test]
fn an_owner_that_exited_is_still_an_error() {
    let mut records = vec![record("Target", 10, 7, true)];
    let error = capture_process_instances_tolerating_cross_uid_with(
        &mut records,
        Deadline::after(1000).unwrap(),
        |_| Ok(None),
    )
    .unwrap_err();

    assert_eq!(error.code, ErrorCode::AppUnresponsive);
}

#[test]
fn a_denial_that_is_not_cross_uid_is_still_an_error() {
    let mut records = vec![record("Target", 10, 7, true)];
    let error = capture_process_instances_tolerating_cross_uid_with(
        &mut records,
        Deadline::after(1000).unwrap(),
        |_| Err(AdapterError::permission_denied()),
    )
    .unwrap_err();

    assert_eq!(error.code, ErrorCode::PermDenied);
}
