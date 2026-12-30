use crate::{
    AppError, ErrorCode, ProcessIdentity, WindowInfo,
    adapter::{PlatformAdapter, WindowFilter},
};
use serde_json::json;

pub(crate) fn find_window_for_process(
    process: ProcessIdentity,
    app: Option<&str>,
    adapter: &dyn PlatformAdapter,
    deadline: crate::Deadline,
) -> Result<WindowInfo, AppError> {
    let scoped_app = app.filter(|name| !name.is_empty());
    let filter = WindowFilter {
        focused_only: false,
        app: scoped_app.map(str::to_string),
    };
    let same_pid: Vec<_> = adapter
        .list_windows(&filter, deadline)?
        .into_iter()
        .filter(|window| window.pid == process.pid)
        .collect();
    let incomplete_count = same_pid
        .iter()
        .filter(|window| window.process_instance.as_deref().is_none_or(str::is_empty))
        .count();
    if incomplete_count > 0 {
        return Err(crate::AdapterError::new(
            ErrorCode::ActionNotSupported,
            "Window inventory has incomplete process identity",
        )
        .with_details(json!({
            "candidate_count": same_pid.len(),
            "incomplete_identity_count": incomplete_count,
        }))
        .into());
    }
    let candidates: Vec<_> = same_pid
        .into_iter()
        .filter(|window| window.process_instance.as_deref() == Some(process.instance.as_str()))
        .collect();
    let empty_error = match scoped_app {
        Some(name) => crate::AdapterError::app_has_no_window(name),
        None => crate::AdapterError::new(
            ErrorCode::WindowNotFound,
            "No window found for the selected process instance",
        )
        .with_suggestion("Run 'list-windows' to see available windows."),
    };
    select_window(
        candidates,
        empty_error,
        "Multiple windows matched the selected process instance",
    )
}

/// Whether `windows` spans more than one owning process.
pub(crate) fn has_multiple_pids(windows: &[WindowInfo]) -> bool {
    let Some(first) = windows.first() else {
        return false;
    };
    windows[1..].iter().any(|window| window.pid != first.pid)
}

/// Narrows `windows` to the preferred application owners for `app` when
/// `query_app_inventory` distinguishes them (for example, preferring a regular
/// foreground app over an accessory helper sharing its display name, or a
/// genuine bundle-ID owner over a display-name impostor). Leaves `windows`
/// unchanged when the adapter lacks an app inventory or no candidate outranks
/// another.
pub(crate) fn narrow_windows_to_preferred_app(
    mut windows: Vec<WindowInfo>,
    app: &str,
    adapter: &dyn PlatformAdapter,
    deadline: crate::Deadline,
) -> Result<Vec<WindowInfo>, AppError> {
    if windows.is_empty() {
        return Ok(windows);
    }
    let apps = match crate::system::app_lookup::exact_apps(adapter, app, None, deadline) {
        Ok(apps) => apps,
        Err(AppError::Adapter(error)) if error.code == ErrorCode::PlatformNotSupported => {
            return Ok(windows);
        }
        Err(error) => return Err(error),
    };
    let query = crate::AppInventoryQuery::Exact {
        name: app,
        bundle_id: None,
    };
    let preferred = query.prefer_foreground(apps.clone());
    if preferred.len() == apps.len() {
        return Ok(windows);
    }
    windows.retain(|window| {
        preferred.iter().any(|owner| {
            window.pid == owner.pid
                && (window.process_instance.is_none()
                    || owner.process_instance.is_none()
                    || window.process_instance == owner.process_instance)
        })
    });
    Ok(windows)
}

/// Selects a single window for `app`, narrowing across owning processes via
/// [`narrow_windows_to_preferred_app`] only when multiple processes make
/// selection ambiguous.
pub(crate) fn select_window_for_app(
    windows: Vec<WindowInfo>,
    app: &str,
    adapter: &dyn PlatformAdapter,
    deadline: crate::Deadline,
) -> Result<WindowInfo, AppError> {
    let pick = |candidates| {
        select_window(
            candidates,
            crate::AdapterError::app_has_no_window(app),
            "More than one window matches the target",
        )
    };
    if !has_multiple_pids(&windows) {
        return pick(windows);
    }
    match pick(windows.clone()) {
        Err(AppError::Adapter(error)) if error.code == ErrorCode::AmbiguousTarget => pick(
            narrow_windows_to_preferred_app(windows, app, adapter, deadline)?,
        ),
        other => other,
    }
}

/// A menu bar, menu, or alert belongs to the application, not to one of its
/// windows, so several open windows are not an ambiguity for those surfaces —
/// any window of the app names the same process. Prefers a focused or visible
/// window so the caller still gets the most relevant identity.
pub(crate) fn select_surface_owner(
    candidates: Vec<WindowInfo>,
    empty_error: crate::AdapterError,
) -> Result<WindowInfo, AppError> {
    if candidates.is_empty() {
        return Err(empty_error.unsent().into());
    }
    let best = candidates
        .iter()
        .position(|window| window.state.is_focused)
        .or_else(|| {
            candidates
                .iter()
                .position(|window| window.state.visible == Some(true))
        })
        .unwrap_or(0);
    let mut candidates = candidates;
    Ok(candidates.swap_remove(best))
}

/// Orders an app's windows the way a surface owner is chosen: focused first,
/// then visible, then the rest, each group in the order the platform listed.
pub(crate) fn surface_owner_order(mut candidates: Vec<WindowInfo>) -> Vec<WindowInfo> {
    candidates.sort_by_key(|window| (!window.state.is_focused, window.state.visible != Some(true)));
    candidates
}

pub(crate) fn select_window(
    mut candidates: Vec<WindowInfo>,
    empty_error: crate::AdapterError,
    ambiguous_message: &str,
) -> Result<WindowInfo, AppError> {
    if candidates.is_empty() {
        return Err(empty_error.unsent().into());
    }
    if candidates.len() == 1 {
        return Ok(candidates.swap_remove(0));
    }
    if candidates
        .iter()
        .any(|window| window.state.visible == Some(true))
    {
        candidates.retain(|window| window.state.visible == Some(true));
        if candidates.len() == 1 {
            return Ok(candidates.swap_remove(0));
        }
    }
    let focused = candidates
        .iter()
        .position(|window| window.state.is_focused)
        .filter(|first| {
            !candidates[*first + 1..]
                .iter()
                .any(|window| window.state.is_focused)
        });
    if let Some(index) = focused {
        return Ok(candidates.swap_remove(index));
    }
    if candidates.iter().any(|window| window.state.accessible) {
        candidates.retain(|window| window.state.accessible);
        if candidates.len() == 1 {
            return Ok(candidates.swap_remove(0));
        }
    }
    let summaries = candidates
        .iter()
        .take(10)
        .map(|window| {
            json!({
                "id": window.id,
                "title": window.title,
                "is_focused": window.state.is_focused,
                "visible": window.state.visible,
            })
        })
        .collect::<Vec<_>>();
    Err(crate::AdapterError::ambiguous_target(ambiguous_message)
        .with_suggestion(
            "Retry with --window-id <id>, using an id from error.details.candidates and no --app.",
        )
        .with_details(json!({
            "candidate_count": candidates.len(),
            "candidate_summaries_truncated": candidates.len() > summaries.len(),
            "candidates": summaries,
        }))
        .into())
}

#[cfg(test)]
#[path = "window_lookup_tests.rs"]
mod tests;
