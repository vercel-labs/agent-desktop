use super::*;
use crate::system::process::process_identity::PidOwnership;
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Clone)]
struct ScopedOwners(FxHashMap<i32, f64>);

impl crate::system::window::window_inventory_global::OwnerSnapshotView for ScopedOwners {
    fn eligible_pids(&self) -> FxHashSet<i32> {
        self.0.keys().copied().collect()
    }

    fn generation(
        &self,
        pid: i32,
    ) -> Option<crate::system::window::window_inventory_global::OwnerGeneration> {
        self.0
            .get(&pid)
            .copied()
            .map(crate::system::window::window_inventory_global::OwnerGeneration::LaunchTime)
    }

    fn frontmost_pid(&self) -> Option<i32> {
        None
    }

    fn same_generation(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

fn live_owner() -> (i32, String, f64) {
    let pid = i32::try_from(std::process::id()).expect("test pid fits macOS pid_t");
    let token = crate::system::process::process_identity::token_for_pid(pid)
        .unwrap()
        .expect("current process token");
    let launch = token
        .split(':')
        .nth(1)
        .and_then(|seconds| seconds.parse::<u64>().ok())
        .expect("token names its start second");
    (pid, token, launch as f64)
}

/// The global list behind `screenshot --window-id` and the `snapshot
/// --window-id` fallback: one eligible owner is a process with a denied identity whose
/// identity libproc refuses. The readable window must still be listed.
#[test]
fn global_list_keeps_readable_windows_beside_a_foreign_owner() {
    let owners = owners(&[(10, 100.0), (418, 200.0)], Some(10));
    let all = [record(10, 1, "Target"), record(418, 2, "VM")];
    let tokens: FxHashMap<i32, String> = all
        .iter()
        .map(|r| (r.pid, r.process_instance.clone().unwrap()))
        .collect();

    let windows = capture_global_with(
        false,
        || Ok(owners.clone()),
        |pids| {
            let mut records: Vec<_> = all
                .iter()
                .filter(|r| pids.contains(&r.pid))
                .cloned()
                .collect();
            crate::system::window::cg_window_owner::capture_process_instances_with(
                &mut records,
                Deadline::after(1000).unwrap(),
                |pid| {
                    Ok(if pid == 418 {
                        PidOwnership::Denied
                    } else {
                        PidOwnership::Owned(tokens[&pid].clone())
                    })
                },
            )?;
            Ok(records)
        },
        |_| Ok(ax_state(Some((Some("Target".into()), Some(1))))),
    )
    .unwrap();

    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].id, "w-1");
}

#[test]
fn scoped_validation_ignores_unrelated_owner_churn() {
    let before = ScopedOwners(FxHashMap::from_iter([(10, 100.0), (20, 200.0)]));
    let after = ScopedOwners(FxHashMap::from_iter([(10, 100.0), (30, 300.0)]));
    let selected = FxHashSet::from_iter([10]);

    validate_scoped_snapshot_pair(&before, &after, &selected, &selected, &[]).unwrap();
}

#[test]
fn scoped_validation_rejects_selected_owner_replacement() {
    let before = ScopedOwners(FxHashMap::from_iter([(10, 100.0)]));
    let after = ScopedOwners(FxHashMap::from_iter([(10, 101.0)]));
    let selected = FxHashSet::from_iter([10]);

    let error =
        validate_scoped_snapshot_pair(&before, &after, &selected, &selected, &[]).unwrap_err();

    assert_eq!(
        error.details.unwrap()["phase"],
        "selected_appkit_snapshot_changed"
    );
}

#[test]
fn scoped_validation_rejects_a_matching_instance_added_after_the_window_read() {
    let before = ScopedOwners(FxHashMap::from_iter([(10, 100.0)]));
    let after = ScopedOwners(FxHashMap::from_iter([(10, 100.0), (11, 101.0)]));
    let before_pids = FxHashSet::from_iter([10]);
    let after_pids = FxHashSet::from_iter([10, 11]);

    let error =
        validate_scoped_snapshot_pair(&before, &after, &before_pids, &after_pids, &[]).unwrap_err();

    assert_eq!(
        error.details.unwrap()["phase"],
        "selected_appkit_snapshot_changed"
    );
}

#[test]
fn scoped_validation_binds_every_record_to_the_live_instance() {
    let (pid, token, launch) = live_owner();
    let owners = ScopedOwners(FxHashMap::from_iter([(pid, launch), (pid + 1, 1.0)]));
    let selected = FxHashSet::from_iter([pid]);
    let mut source = record(pid, 7, "Window");
    source.process_instance = Some(token.clone());

    validate_scoped_snapshot_pair(&owners, &owners, &selected, &selected, &[source.clone()])
        .unwrap();

    let mut parts = token.split(':');
    let stale = format!(
        "{}:{}:{}",
        parts.next().unwrap(),
        parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap() + 60,
        parts.next().unwrap()
    );
    let mut stale_record = source;
    stale_record.process_instance = Some(stale);

    let error =
        validate_scoped_snapshot_pair(&owners, &owners, &selected, &selected, &[stale_record])
            .unwrap_err();

    assert_eq!(
        error.details.unwrap()["phase"],
        "process_generation_changed"
    );
}

#[test]
fn a_matching_owner_added_during_accessibility_is_retryable_churn() {
    let snapshots = std::cell::RefCell::new(std::collections::VecDeque::from([
        owners(&[(10, 100.0)], Some(10)),
        owners(&[(10, 100.0), (11, 200.0)], Some(10)),
    ]));
    let events = std::cell::RefCell::new(Vec::new());

    let error = capture_validated_with(
        || {
            events.borrow_mut().push("appkit");
            Ok(snapshots.borrow_mut().pop_front().unwrap())
        },
        |_| FxHashSet::from_iter([10]),
        |selected| {
            events.borrow_mut().push("core_graphics");
            assert_eq!(selected, &FxHashSet::from_iter([10]));
            Ok(vec![record(10, 1, "Front")])
        },
        |_, _| {
            events.borrow_mut().push("accessibility");
            Ok(Vec::new())
        },
        |before, after, before_pids, records| {
            events.borrow_mut().push("membership");
            let after_pids = after.eligible_pids();
            validate_scoped_snapshot_pair(before, after, before_pids, &after_pids, records)
        },
    )
    .unwrap_err();

    assert_eq!(
        &*events.borrow(),
        &[
            "appkit",
            "core_graphics",
            "accessibility",
            "appkit",
            "membership"
        ]
    );
    assert_eq!(
        error.details.unwrap()["phase"],
        "selected_appkit_snapshot_changed"
    );
}
