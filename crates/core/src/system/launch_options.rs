use std::collections::BTreeMap;
use std::path::PathBuf;

/// Options accepted by `launch_app`. `attach_if_running` defaults to `true`,
/// which preserves the behavior of attaching to an already-running instance
/// instead of failing. Set it to `false` to
/// require a fresh launch: the adapter then fails with a structured error
/// naming the running pid instead of attaching.
#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: Option<PathBuf>,
    pub timeout_ms: u64,
    pub attach_if_running: bool,
    /// Brings the application forward so it presents a window. A document-based
    /// application creates its first window in response to activation, so a
    /// caller that needs a window has to ask for one; waiting without asking
    /// waits for an event that never fires.
    pub activate: bool,
    /// The resolved, concrete DevTools protocol port. Core resolves a
    /// requested `0` to a real free port before the adapter ever sees it, so
    /// by the time `launch_app` runs, this is either absent or one exact port.
    pub cdp_port: Option<u16>,
    /// Optional running process ID to attach to instead of guessing or spawning.
    pub pid: Option<crate::ProcessId>,
    /// Optional exact process instance token to attach to instead of guessing or spawning.
    pub process_instance: Option<String>,
}

impl LaunchOptions {
    pub fn has_instance_selector(&self) -> bool {
        self.pid.is_some() || self.process_instance.is_some()
    }

    pub fn validate_instance_selector(&self) -> Result<(), crate::AdapterError> {
        if !self.has_instance_selector() {
            return Ok(());
        }
        if self.process_instance.as_deref().is_some_and(str::is_empty) {
            return Err(crate::AdapterError::new(
                crate::ErrorCode::InvalidArgs,
                "--process-instance must not be empty",
            )
            .with_disposition(crate::DeliverySemantics::not_delivered()));
        }
        if !self.attach_if_running {
            return Err(crate::AdapterError::new(
                crate::ErrorCode::InvalidArgs,
                "--pid and --process-instance cannot be combined with --no-attach",
            )
            .with_disposition(crate::DeliverySemantics::not_delivered()));
        }
        if self.cdp_port.is_some() {
            return Err(crate::AdapterError::new(
                crate::ErrorCode::InvalidArgs,
                "--pid and --process-instance cannot be combined with --cdp",
            )
            .with_disposition(crate::DeliverySemantics::not_delivered()));
        }
        if !self.args.is_empty() || !self.env.is_empty() || self.cwd.is_some() {
            return Err(crate::AdapterError::new(
                crate::ErrorCode::InvalidArgs,
                "--pid and --process-instance cannot be combined with --arg, --env, or --cwd",
            )
            .with_disposition(crate::DeliverySemantics::not_delivered()));
        }
        Ok(())
    }

    pub fn matches_instance(&self, pid: crate::ProcessId, instance: Option<&str>) -> bool {
        self.pid.is_none_or(|wanted| pid == wanted)
            && self
                .process_instance
                .as_deref()
                .is_none_or(|wanted| instance == Some(wanted))
    }

    pub fn select_instances<T>(
        &self,
        app_name: &str,
        items: Vec<T>,
        identity: impl Fn(&T) -> (crate::ProcessId, Option<&str>),
    ) -> Result<Vec<T>, crate::AdapterError> {
        if !self.has_instance_selector() {
            return Ok(items);
        }
        let filtered: Vec<T> = items
            .into_iter()
            .filter(|item| {
                let (pid, instance) = identity(item);
                self.matches_instance(pid, instance)
            })
            .collect();
        if filtered.is_empty() {
            return Err(self.unmatched_instance_error(app_name));
        }
        Ok(filtered)
    }

    pub fn unmatched_instance_error(&self, app_name: &str) -> crate::AdapterError {
        crate::AdapterError::new(
            crate::ErrorCode::AppNotFound,
            "No running application instance matches the requested --pid or --process-instance",
        )
        .with_details(serde_json::json!({
            "app_name": app_name,
            "pid": self.pid,
            "process_instance": self.process_instance,
        }))
        .with_suggestion(
            "Run 'list-apps' or 'list-windows' to inspect running instances and retry.",
        )
        .with_disposition(crate::DeliverySemantics::not_delivered())
    }
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            args: Vec::new(),
            env: BTreeMap::new(),
            cwd: None,
            timeout_ms: 5_000,
            attach_if_running: true,
            activate: false,
            cdp_port: None,
            pid: None,
            process_instance: None,
        }
    }
}

#[cfg(test)]
#[path = "launch_options_tests.rs"]
mod tests;
