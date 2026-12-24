use crate::{
    AppError,
    adapter::{PlatformAdapter, WindowFilter},
};
use serde_json::{Value, json};
pub struct FocusWindowArgs {
    pub window_id: Option<String>,
    pub app: Option<String>,
    pub title: Option<String>,
    pub pid: Option<u32>,
    pub process_instance: Option<String>,
}

pub fn execute(
    args: FocusWindowArgs,
    adapter: &dyn PlatformAdapter,
    policy: crate::InteractionPolicy,
) -> Result<Value, AppError> {
    policy.require(crate::Effect::FocusSteal, "focus-window")?;
    if args
        .process_instance
        .as_deref()
        .is_some_and(|instance| instance.is_empty())
    {
        return Err(AppError::invalid_input(
            "--process-instance must not be empty",
        ));
    }
    if args.window_id.is_none()
        && args.app.is_none()
        && args.title.is_none()
        && args.pid.is_none()
        && args.process_instance.is_none()
    {
        return Err(AppError::invalid_input(
            "Provide --window-id, --app, --title, --pid, or --process-instance to identify the window",
        ));
    }
    let deadline = crate::Deadline::standard()?;
    let filter = WindowFilter {
        focused_only: false,
        app: args.app.clone(),
    };
    let mut candidates = adapter.list_windows(&filter, deadline)?;

    if let Some(id) = &args.window_id {
        candidates.retain(|window| &window.id == id);
    }
    if let Some(title) = &args.title {
        candidates.retain(|window| window.title.contains(title.as_str()));
    }
    if let Some(pid) = args.pid {
        candidates.retain(|window| window.pid.get() == pid);
    }
    if let Some(instance) = &args.process_instance {
        let incomplete_count = candidates
            .iter()
            .filter(|window| window.process_instance.as_deref().is_none_or(str::is_empty))
            .count();
        if incomplete_count > 0 {
            return Err(crate::AdapterError::new(
                crate::ErrorCode::ActionNotSupported,
                "Window inventory has incomplete process identity",
            )
            .with_details(json!({
                "candidate_count": candidates.len(),
                "incomplete_identity_count": incomplete_count,
            }))
            .into());
        }
        candidates.retain(|window| window.process_instance.as_deref() == Some(instance.as_str()));
    }
    let window = crate::system::window_lookup::select_window(
        candidates,
        crate::AdapterError::new(crate::ErrorCode::WindowNotFound, "No matching window found")
            .with_suggestion("Run 'list-windows' to see available windows and their IDs."),
        "More than one window matches the focus target",
    )?;

    if let Some(focused) = crate::system::window_focus::already_focused(adapter, &window, deadline)
    {
        return Ok(json!({
            "disposition": crate::DeliverySemantics::not_delivered(),
            "focused": focused,
        }));
    }
    let window_id = window.id.clone();
    let lease = adapter.acquire_interaction_lease(deadline)?;
    let (focused, disposition) =
        crate::system::window_focus::focus_and_confirm(adapter, &window, &lease)?;
    debug_assert_eq!(focused.id, window_id);
    Ok(json!({
        "disposition": disposition,
        "focused": focused,
    }))
}

#[cfg(test)]
#[path = "focus_window_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "focus_window_identity_tests.rs"]
mod identity_tests;
