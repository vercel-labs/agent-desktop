use crate::{
    AppError,
    adapter::{PlatformAdapter, WindowFilter},
};
use serde_json::{Value, json};
pub struct FocusWindowArgs {
    pub window_id: Option<String>,
    pub app: Option<String>,
    pub title: Option<String>,
}

pub fn execute(
    args: FocusWindowArgs,
    adapter: &dyn PlatformAdapter,
    policy: crate::InteractionPolicy,
) -> Result<Value, AppError> {
    policy.require(crate::Effect::FocusSteal, "focus-window")?;
    let deadline = crate::Deadline::standard()?;
    let filter = WindowFilter {
        focused_only: false,
        app: args.app.clone(),
    };
    let windows = adapter.list_windows(&filter, deadline)?;

    let candidates = if let Some(id) = &args.window_id {
        windows
            .into_iter()
            .filter(|window| &window.id == id)
            .collect()
    } else if let Some(title) = &args.title {
        windows
            .into_iter()
            .filter(|window| window.title.contains(title.as_str()))
            .collect()
    } else if args.app.is_some() {
        windows
    } else {
        return Err(AppError::invalid_input(
            "Provide --window-id, --app, or --title to identify the window",
        ));
    };
    let candidates = if args.window_id.is_none()
        && let Some(app) = args.app.as_deref()
        && (args.title.is_none() || crate::system::window_lookup::has_multiple_pids(&candidates))
    {
        crate::system::window_lookup::narrow_windows_to_preferred_app(
            candidates, app, adapter, deadline,
        )?
    } else {
        candidates
    };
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
#[path = "focus_window_presentation_tests.rs"]
mod presentation_tests;
