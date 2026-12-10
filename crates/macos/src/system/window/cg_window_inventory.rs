use agent_desktop_core::{AdapterError, Deadline};

use super::cg_window::{
    WindowRecord, WindowRecordScope, ensure_before_deadline, inventory_error,
    records_from_dictionaries, stabilize_records_until, window_dictionaries,
};

/// Every window the desktop lists, leaving out a window whose owner belongs to
/// another user. The inventory reports what is on screen, so an owner the
/// caller did not name cannot take the whole list down with it: its windows are
/// dropped and every readable window is still reported. A read that names one
/// window still answers with that window's denial, through
/// `cg_window::window_records_until`.
pub(crate) fn inventory_window_records_until(
    deadline: Deadline,
    scope: WindowRecordScope<'_>,
) -> Result<Vec<WindowRecord>, AdapterError> {
    stabilize_records_until(deadline, || {
        ensure_before_deadline(deadline)?;
        let mut records = records_from_dictionaries(window_dictionaries()?, scope)?;
        capture_process_instances_tolerating_cross_uid(&mut records, deadline)?;
        ensure_before_deadline(deadline)?;
        Ok(records)
    })
}

/// Identity for every record's owner, dropping the windows of an owner whose
/// identity cannot be read across users instead of failing the whole read. An
/// owner that has genuinely exited is not that case and still fails, so a
/// window that vanished mid-inventory is not reported as absent.
fn capture_process_instances_tolerating_cross_uid(
    records: &mut Vec<WindowRecord>,
    deadline: Deadline,
) -> Result<(), AdapterError> {
    capture_process_instances_tolerating_cross_uid_with(records, deadline, |pid| {
        crate::system::process::process_identity::token_for_pid(pid)
    })
}

fn capture_process_instances_tolerating_cross_uid_with(
    records: &mut Vec<WindowRecord>,
    deadline: Deadline,
    mut resolve: impl FnMut(i32) -> Result<Option<String>, AdapterError>,
) -> Result<(), AdapterError> {
    let mut instances = std::collections::HashMap::<i32, String>::new();
    let mut unreadable = rustc_hash::FxHashSet::default();
    for record in records.iter_mut() {
        ensure_before_deadline(deadline)?;
        if unreadable.contains(&record.pid) {
            continue;
        }
        let instance = match instances.entry(record.pid) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.get().clone(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let instance = match resolve(record.pid) {
                    Ok(Some(instance)) => instance,
                    Ok(None) => {
                        return Err(inventory_error("Window owner exited during inventory"));
                    }
                    Err(error)
                        if crate::system::process::process_apps::is_cross_uid_identity_error(
                            &error,
                        ) =>
                    {
                        unreadable.insert(record.pid);
                        continue;
                    }
                    Err(error) => return Err(error),
                };
                entry.insert(instance).clone()
            }
        };
        record.process_instance = Some(instance);
    }
    records.retain(|record| !unreadable.contains(&record.pid));
    Ok(())
}

#[cfg(test)]
#[path = "cg_window_inventory_tests.rs"]
mod tests;
