use super::*;
use agent_desktop_core::Deadline;

#[test]
fn missing_optional_owner_name_does_not_block_scoped_windows() {
    use core_foundation::{base::TCFType, number::CFNumber};

    let unnamed = CFDictionary::from_CFType_pairs(&[
        (
            CFString::new("kCGWindowLayer"),
            CFNumber::from(0).as_CFType(),
        ),
        (
            CFString::new("kCGWindowOwnerPID"),
            CFNumber::from(418).as_CFType(),
        ),
        (
            CFString::new("kCGWindowNumber"),
            CFNumber::from(8).as_CFType(),
        ),
    ]);
    let bounds = CFDictionary::from_CFType_pairs(&[
        (CFString::new("X"), CFNumber::from(0).as_CFType()),
        (CFString::new("Y"), CFNumber::from(0).as_CFType()),
        (CFString::new("Width"), CFNumber::from(100).as_CFType()),
        (CFString::new("Height"), CFNumber::from(100).as_CFType()),
    ]);
    let named = CFDictionary::from_CFType_pairs(&[
        (
            CFString::new("kCGWindowLayer"),
            CFNumber::from(0).as_CFType(),
        ),
        (
            CFString::new("kCGWindowOwnerPID"),
            CFNumber::from(10).as_CFType(),
        ),
        (
            CFString::new("kCGWindowNumber"),
            CFNumber::from(7).as_CFType(),
        ),
        (
            CFString::new("kCGWindowOwnerName"),
            CFString::new("Target").as_CFType(),
        ),
        (CFString::new("kCGWindowBounds"), bounds.as_CFType()),
    ]);

    let records =
        records_from_dictionaries(vec![unnamed.clone(), named], WindowRecordScope::Pid(10))
            .unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].app_name, "Target");
    assert!(
        records_from_dictionaries(vec![unnamed], WindowRecordScope::Pid(418))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn expired_cg_window_deadline_is_rejected_before_native_reads() {
    let error =
        window_records_until(Deadline::after(0).unwrap(), WindowRecordScope::Pid(1)).unwrap_err();

    assert_eq!(error.code.as_str(), "TIMEOUT");
}

#[test]
fn deadline_expired_before_any_capture_omits_the_unstable_inventory_kind() {
    let error =
        window_records_until(Deadline::after(0).unwrap(), WindowRecordScope::Pid(1)).unwrap_err();

    assert!(error.details.is_none());
}

#[test]
fn expired_deadline_before_any_attempt_is_a_plain_timeout() {
    let error = expired_deadline_error(0, None);

    assert_eq!(error.code, ErrorCode::Timeout);
    assert!(error.details.is_none());
}

#[test]
fn expired_deadline_after_attempts_still_reports_unstable_inventory() {
    let error = expired_deadline_error(3, None);

    let details = error.details.unwrap();
    assert_eq!(details["kind"], "core_graphics_window_inventory_unstable");
    assert_eq!(details["attempts"], 3);
    assert!(details.get("churn_events").is_none());
}

#[test]
fn malformed_cg_window_data_is_a_retryable_source_failure() {
    let error = missing_field_error("kCGWindowNumber");

    assert_eq!(error.code, ErrorCode::AppUnresponsive);
    let details = error.details.unwrap();
    assert_eq!(details["source"], "core_graphics_windows");
    assert_eq!(details["retryable"], true);
}

#[test]
fn inventory_includes_offscreen_and_minimized_windows() {
    let options = window_list_options();

    assert_eq!(
        options & core_graphics::window::kCGWindowListOptionOnScreenOnly,
        0
    );
}

#[test]
fn a_successful_read_is_not_repeated_on_a_volatile_desktop() {
    let mut reads = 0;
    let records = capture_retrying_until(Deadline::after(1000).unwrap(), || {
        reads += 1;
        Ok(records_fixture(reads % 2 == 1))
    })
    .unwrap();

    assert_eq!(reads, 1);
    assert_eq!(records, records_fixture(true));
}

#[test]
fn a_failing_read_retries_until_the_deadline_and_reports_its_attempts() {
    let mut attempts = 0_u64;
    let error = capture_retrying_until(Deadline::after(150).unwrap(), || {
        attempts += 1;
        Err(inventory_error("unavailable"))
    })
    .unwrap_err();
    let details = error.details.unwrap();
    assert_eq!(details["attempts"].as_u64(), Some(attempts));
    assert!(attempts > 1);
    assert_eq!(
        details["last_failure_details"]["source"],
        "core_graphics_windows"
    );
}

#[test]
fn pid_set_scope_keeps_selected_owners_and_drops_a_same_name_owner() {
    let eligible = rustc_hash::FxHashSet::from_iter([10, 11]);
    let records = scoped_records(
        vec![
            window_dictionary("Target", 10, 7, true),
            window_dictionary("Target", 20, 8, true),
            window_dictionary("Other", 21, 9, true),
            window_dictionary("Target", 11, 10, true),
        ],
        WindowRecordScope::Pids(&eligible),
    );

    let pids = records.iter().map(|record| record.pid).collect::<Vec<_>>();
    assert_eq!(pids, [10, 11]);
}

#[test]
fn a_scoped_read_skips_a_dictionary_it_cannot_use_for_another_owner() {
    use core_foundation::{base::TCFType, number::CFNumber};

    let unusable = CFDictionary::from_CFType_pairs(&[
        (
            CFString::new("kCGWindowOwnerPID"),
            CFNumber::from(20).as_CFType(),
        ),
        (
            CFString::new("kCGWindowNumber"),
            CFNumber::from(8).as_CFType(),
        ),
    ]);
    let records = records_from_dictionaries(
        vec![unusable, window_dictionary("Target", 10, 7, true)],
        WindowRecordScope::Pid(10),
    )
    .unwrap();

    assert_eq!(records.len(), 1);
    assert_eq!(records[0].window_number, 7);
}

#[test]
fn a_scoped_read_still_fails_on_a_dictionary_it_cannot_use_for_the_target() {
    use core_foundation::{base::TCFType, number::CFNumber};

    let unusable = CFDictionary::from_CFType_pairs(&[
        (
            CFString::new("kCGWindowOwnerPID"),
            CFNumber::from(10).as_CFType(),
        ),
        (
            CFString::new("kCGWindowNumber"),
            CFNumber::from(7).as_CFType(),
        ),
    ]);
    let error = records_from_dictionaries(vec![unusable], WindowRecordScope::Pid(10)).unwrap_err();

    assert_eq!(error.code, ErrorCode::AppUnresponsive);
    assert_eq!(error.details.unwrap()["source"], "core_graphics_windows");
}

fn records_fixture(visible: bool) -> Vec<WindowRecord> {
    vec![record("Fixture", 1, 7, visible)]
}

pub(in crate::system::window) fn scoped_records(
    dictionaries: Vec<WindowDictionary>,
    scope: WindowRecordScope<'_>,
) -> Vec<WindowRecord> {
    records_from_dictionaries(dictionaries, scope).unwrap()
}

pub(in crate::system::window) fn window_dictionary(
    app_name: &str,
    pid: i32,
    window_number: i64,
    visible: bool,
) -> WindowDictionary {
    use core_foundation::{base::TCFType, boolean::CFBoolean, number::CFNumber};

    let bounds = CFDictionary::from_CFType_pairs(&[
        (CFString::new("X"), CFNumber::from(0).as_CFType()),
        (CFString::new("Y"), CFNumber::from(0).as_CFType()),
        (CFString::new("Width"), CFNumber::from(100).as_CFType()),
        (CFString::new("Height"), CFNumber::from(100).as_CFType()),
    ]);
    CFDictionary::from_CFType_pairs(&[
        (
            CFString::new("kCGWindowLayer"),
            CFNumber::from(0).as_CFType(),
        ),
        (
            CFString::new("kCGWindowOwnerPID"),
            CFNumber::from(pid).as_CFType(),
        ),
        (
            CFString::new("kCGWindowNumber"),
            CFNumber::from(window_number).as_CFType(),
        ),
        (
            CFString::new("kCGWindowOwnerName"),
            CFString::new(app_name).as_CFType(),
        ),
        (
            CFString::new("kCGWindowIsOnscreen"),
            CFBoolean::from(visible).as_CFType(),
        ),
        (CFString::new("kCGWindowBounds"), bounds.as_CFType()),
    ])
}

pub(in crate::system::window) fn record(
    app_name: &str,
    pid: i32,
    window_number: i64,
    visible: bool,
) -> WindowRecord {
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

#[test]
fn persistent_capture_failure_names_its_last_failure() {
    let mut attempts = 0;
    let error = capture_retrying_until(Deadline::after(20).unwrap(), || {
        attempts += 1;
        Err(inventory_error("unavailable"))
    })
    .unwrap_err();
    let details = error.details.unwrap();
    assert_eq!(details["attempts"].as_u64(), Some(attempts));
    assert_eq!(details["last_failure"], "unavailable");
    assert_eq!(
        details["last_failure_details"]["source"],
        "core_graphics_windows"
    );
}
