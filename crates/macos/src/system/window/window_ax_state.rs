use agent_desktop_core::{AdapterError, Deadline, ErrorCode, WindowInfo};
use rustc_hash::{FxHashMap, FxHashSet};

type AxWindowIdentity = (Option<String>, Option<i64>);

#[derive(Clone, Debug, Default)]
pub(crate) struct WindowAxState {
    pub(crate) focused: Option<AxWindowIdentity>,
    pub(crate) minimized_by_id: FxHashMap<i64, bool>,
    pub(crate) accessible_window_ids: FxHashSet<i64>,
    /// Each window's own accessibility title, the name a window has when the
    /// window server withholds it from a caller without Screen Recording access.
    pub(crate) titles_by_id: FxHashMap<i64, String>,
}

/// What one pass over an app's accessibility windows learned about them.
#[derive(Debug, Default)]
pub(crate) struct WindowLabels {
    pub(crate) accessible: FxHashSet<i64>,
    pub(crate) titles: FxHashMap<i64, String>,
}

pub(crate) fn read_until(
    pid: i32,
    hidden: &[i64],
    deadline: Deadline,
) -> Result<WindowAxState, AdapterError> {
    let app = crate::tree::element_for_pid(pid);
    let focused = focused_identity(&app, pid, deadline)?;
    let mut minimized_by_id = FxHashMap::default();
    let mut accessible_window_ids = FxHashSet::default();
    let mut titles_by_id = FxHashMap::default();
    for_each_window(pid, hidden, (deadline, deadline), |window, window_id| {
        accessible_window_ids.insert(window_id);
        if let Some(minimized) =
            crate::tree::surface_read::boolean(window, "AXMinimized", deadline)?
        {
            minimized_by_id.insert(window_id, minimized);
        }
        if let Some(title) = ax_title(window, deadline) {
            titles_by_id.insert(window_id, title);
        }
        Ok(())
    })?;
    Ok(WindowAxState {
        focused,
        minimized_by_id,
        accessible_window_ids,
        titles_by_id,
    })
}

/// A window's nonempty accessibility title. A failed read is no title, never a
/// failed inventory: the window keeps the name the window server gave it.
fn ax_title(window: &crate::tree::AXElement, deadline: Deadline) -> Option<String> {
    crate::tree::surface_read::string(window, "AXTitle", deadline)
        .ok()
        .flatten()
        .filter(|title| !title.trim().is_empty())
}

pub(crate) fn read_frontmost_until(
    pid: i32,
    deadline: Deadline,
) -> Result<WindowAxState, AdapterError> {
    let app = crate::tree::element_for_pid(pid);
    Ok(WindowAxState {
        focused: focused_identity(&app, pid, deadline)?,
        ..WindowAxState::default()
    })
}

pub(crate) fn window_labels_until(
    pid: i32,
    hidden: &[i64],
    deadline: Deadline,
) -> Result<WindowLabels, AdapterError> {
    let mut labels = WindowLabels::default();
    let reads = deadline.capped(LABEL_READ_BUDGET);
    for_each_window(pid, hidden, (reads, deadline), |window, id| {
        labels.accessible.insert(id);
        if let Some(title) = ax_title(window, reads) {
            labels.titles.insert(id, title);
        }
        Ok(())
    })?;
    Ok(labels)
}

/// Visits the windows an app lists. A number in `hidden` that the list lacks is
/// looked for further only when the window server puts that window on another
/// Space, so a hidden helper window costs no more reads. Only a permission
/// failure ends the further look: it can fail without the list being wrong.
fn for_each_window(
    pid: i32,
    hidden: &[i64],
    (reads, scan): (Deadline, Deadline),
    mut visit: impl FnMut(&crate::tree::AXElement, i64) -> Result<(), AdapterError>,
) -> Result<(), AdapterError> {
    let app = crate::tree::element_for_pid(pid);
    let listed = crate::tree::application_windows::read(&app, reads)?;
    let mut seen = FxHashSet::default();
    if !visit_numbered(&listed, &mut seen, reads, &mut visit)? {
        return Ok(());
    }
    let off_space =
        crate::system::window::window_spaces::on_another_space(&unaccounted(hidden, &seen));
    if off_space.is_empty() {
        return Ok(());
    }
    let current = crate::tree::application_windows::read_current(&app, &listed, reads)
        .and_then(|current| visit_numbered(&current, &mut seen, reads, &mut visit))
        .map(|_| ());
    tolerate(current)?;
    let missing = unaccounted(&off_space, &seen);
    for (id, window) in crate::tree::off_space_windows::recover(pid, &missing, scan) {
        visit(&window, id)?;
    }
    Ok(())
}

fn tolerate(read: Result<(), AdapterError>) -> Result<(), AdapterError> {
    match read {
        Err(error) if error.code == ErrorCode::PermDenied => Err(error),
        _ => Ok(()),
    }
}

fn unaccounted(hidden: &[i64], seen: &FxHashSet<i64>) -> Vec<i64> {
    hidden
        .iter()
        .copied()
        .filter(|number| !seen.contains(number))
        .collect()
}

/// Visits each window that has a window number. False when the window number
/// bridge is unavailable, so no later read can name a window either.
fn visit_numbered(
    windows: &[crate::tree::AXElement],
    seen: &mut FxHashSet<i64>,
    deadline: Deadline,
    visit: &mut impl FnMut(&crate::tree::AXElement, i64) -> Result<(), AdapterError>,
) -> Result<bool, AdapterError> {
    for window in windows {
        match crate::system::window::window_resolve::ax_window_id_with_deadline(window, deadline) {
            Ok(Some(id)) => {
                seen.insert(id);
                visit(window, id)?;
            }
            Ok(None) => {}
            Err(error) if crate::system::window::window_bridge::is_unavailable(&error) => {
                return Ok(false);
            }
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

const LABEL_READ_BUDGET: std::time::Duration = std::time::Duration::from_millis(50);

pub(crate) fn label_accessibility_until(windows: &mut [WindowInfo], deadline: Deadline) {
    label_accessibility(windows, |pid, hidden| {
        window_labels_until(pid, hidden, deadline)
    });
}

fn hidden_numbers(windows: &[WindowInfo], pid: agent_desktop_core::ProcessId) -> Vec<i64> {
    windows
        .iter()
        .filter(|window| window.pid == pid && window.state.visible != Some(true))
        .filter_map(|window| crate::system::window::window_resolve::parse_window_number(&window.id))
        .collect()
}

/// Marks which windows the owner lists and names the windows the window server
/// left unnamed. An unnamed window carries its owner's name, so only a window
/// titled exactly like its app takes the title the window itself publishes.
pub(crate) fn label_accessibility(
    windows: &mut [WindowInfo],
    mut read: impl FnMut(i32, &[i64]) -> Result<WindowLabels, AdapterError>,
) {
    let mut pids = windows.iter().map(|window| window.pid).collect::<Vec<_>>();
    pids.sort_unstable();
    pids.dedup();
    for pid in pids {
        let Some(labels) = crate::system::process::process_identity::to_pid_t(pid)
            .ok()
            .and_then(|owner| read(owner, &hidden_numbers(windows, pid)).ok())
        else {
            continue;
        };
        for window in windows.iter_mut().filter(|window| window.pid == pid) {
            let number = crate::system::window::window_resolve::parse_window_number(&window.id);
            window.state.accessible = number.is_some_and(|id| labels.accessible.contains(&id));
            if let Some(title) = number.and_then(|id| labels.titles.get(&id))
                && window.title == window.app
            {
                window.title.clone_from(title);
            }
        }
    }
}

/// Frontmost-ness only selects whether a focused window is reported, and a busy
/// application answering "unknown" is not a reason to fail the command that
/// asked. Permission and API failures still propagate, because those describe
/// the caller's access rather than the application's state.
fn is_frontmost(app: &crate::tree::AXElement, deadline: Deadline) -> Result<bool, AdapterError> {
    match crate::tree::surface_read::boolean(app, "AXFrontmost", deadline) {
        Ok(frontmost) => Ok(frontmost == Some(true)),
        Err(error) if error.code == ErrorCode::PermDenied => Err(error),
        Err(_) => Ok(false),
    }
}

fn focused_identity(
    app: &crate::tree::AXElement,
    pid: i32,
    deadline: Deadline,
) -> Result<Option<AxWindowIdentity>, AdapterError> {
    if !is_frontmost(app, deadline)? {
        return Ok(None);
    }
    let Some(focused) = crate::tree::surface_read::element(app, "AXFocusedWindow", deadline)?
    else {
        return Ok(None);
    };
    let role = crate::tree::surface_read::string(&focused, "AXRole", deadline)?;
    let window = match focused_role_kind(role.as_deref()) {
        FocusedRoleKind::Window => focused,
        FocusedRoleKind::TransientSurface => {
            let Some(window) = crate::tree::surface_read::element(&focused, "AXWindow", deadline)?
            else {
                return Ok(None);
            };
            if crate::tree::surface_read::string(&window, "AXRole", deadline)?.as_deref()
                != Some("AXWindow")
            {
                return Ok(None);
            }
            window
        }
        FocusedRoleKind::NotAWindow => {
            tracing::debug!(pid, ?role, "focused accessibility object is not a window");
            return Ok(None);
        }
    };
    let title = crate::tree::surface_read::string(&window, "AXTitle", deadline)?;
    let number = match crate::system::window::window_resolve::ax_window_id_with_deadline(
        &window, deadline,
    ) {
        Ok(number) => number,
        Err(error) if crate::system::window::window_bridge::is_unavailable(&error) => None,
        Err(error) => return Err(error),
    };
    if let Some(number) = number
        && !window_is_listed(number)
    {
        tracing::debug!(pid, number, "focused window is not in the window inventory");
        return Ok(None);
    }
    Ok(Some((title, number)))
}

fn window_is_listed(number: i64) -> bool {
    crate::system::window::cg_window_exact::window_is_listed(number)
        .ok()
        .flatten()
        .unwrap_or(true)
}

fn is_transient_surface_role(role: &str) -> bool {
    matches!(role, "AXSheet" | "AXDialog" | "AXAlert" | "AXPopover")
}

#[derive(Debug, PartialEq)]
enum FocusedRoleKind {
    Window,
    TransientSurface,
    NotAWindow,
}

fn focused_role_kind(role: Option<&str>) -> FocusedRoleKind {
    match role {
        Some("AXWindow") => FocusedRoleKind::Window,
        Some(role) if is_transient_surface_role(role) => FocusedRoleKind::TransientSurface,
        _ => FocusedRoleKind::NotAWindow,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        FocusedRoleKind, focused_role_kind, is_transient_surface_role, label_accessibility,
    };
    use agent_desktop_core::{ProcessId, WindowInfo, WindowState};
    use rustc_hash::FxHashSet;

    #[test]
    fn modal_surfaces_can_temporarily_own_focused_window() {
        for role in ["AXSheet", "AXDialog", "AXAlert", "AXPopover"] {
            assert!(is_transient_surface_role(role));
        }
        assert!(!is_transient_surface_role("AXButton"));
    }

    #[test]
    fn a_focused_desktop_is_no_focused_window_rather_than_an_error() {
        assert_eq!(focused_role_kind(Some("AXWindow")), FocusedRoleKind::Window);
        assert_eq!(
            focused_role_kind(Some("AXSheet")),
            FocusedRoleKind::TransientSurface
        );
        assert_eq!(
            focused_role_kind(Some("AXScrollArea")),
            FocusedRoleKind::NotAWindow
        );
        assert_eq!(focused_role_kind(None), FocusedRoleKind::NotAWindow);
    }

    #[test]
    fn only_windows_off_the_screen_are_named_to_the_accessibility_read() {
        let mut shown = window(10, "w-1");
        shown.state.visible = Some(true);
        let mut hidden = window(10, "w-2");
        hidden.state.visible = Some(false);
        let mut unknown = window(10, "w-3");
        unknown.state.visible = None;
        let mut other_app = window(20, "w-4");
        other_app.state.visible = Some(false);
        let windows = [shown, hidden, unknown, other_app];

        assert_eq!(
            super::hidden_numbers(&windows, agent_desktop_core::ProcessId::new(10)),
            vec![2, 3]
        );
    }

    #[test]
    fn failed_pid_probe_keeps_unknown_window_selectable() {
        let mut windows = vec![window(10, "w-1"), window(20, "w-2")];

        label_accessibility(&mut windows, |pid, _| {
            if pid == 10 {
                Ok(super::WindowLabels::default())
            } else {
                Err(agent_desktop_core::AdapterError::timeout("busy"))
            }
        });

        assert!(!windows[0].state.accessible);
        assert!(windows[1].state.accessible);
    }

    #[test]
    fn only_a_window_named_after_its_app_takes_its_accessibility_title() {
        let mut unnamed = window(10, "w-1");
        unnamed.title = "Fixture".into();
        let mut no_title = window(10, "w-3");
        no_title.title = "Fixture".into();
        let mut windows = vec![unnamed, window(10, "w-2"), no_title];

        label_accessibility(&mut windows, |_, _| {
            Ok(super::WindowLabels {
                accessible: FxHashSet::from_iter([1, 2, 3]),
                titles: [(1, "Report.txt".into()), (2, "Other".into())]
                    .into_iter()
                    .collect(),
            })
        });

        let titles: Vec<&str> = windows.iter().map(|w| w.title.as_str()).collect();
        assert_eq!(titles, ["Report.txt", "Main", "Fixture"]);
    }

    fn window(pid: u32, id: &str) -> WindowInfo {
        WindowInfo {
            id: id.into(),
            title: "Main".into(),
            app: "Fixture".into(),
            pid: ProcessId::new(pid),
            process_instance: Some(format!("{pid}:100")),
            bounds: None,
            state: WindowState::default(),
        }
    }
}
