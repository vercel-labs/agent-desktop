use agent_desktop_core::{AdapterError, Deadline, ErrorCode, Rect, WindowInfo};
use core_foundation::{base::CFType, dictionary::CFDictionary, string::CFString};

use super::cg_window_listing::dictionary_listing;

pub(in crate::system) type WindowDictionary = CFDictionary<CFString, CFType>;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WindowRecord {
    pub(crate) app_name: String,
    pub(crate) pid: i32,
    pub(crate) title: Option<String>,
    pub(crate) window_number: i64,
    pub(crate) bounds: Rect,
    pub(crate) visible: bool,
    pub(crate) process_instance: Option<String>,
}

impl WindowRecord {
    pub(crate) fn display_title(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.app_name)
    }

    pub(crate) fn into_window_info(
        self,
        is_focused: bool,
        minimized: Option<bool>,
        accessible: bool,
    ) -> Result<WindowInfo, AdapterError> {
        let title = self.title.unwrap_or_else(|| self.app_name.clone());
        Ok(WindowInfo {
            id: format!("w-{}", self.window_number),
            title,
            app: self.app_name,
            pid: crate::system::process::process_identity::from_pid_t(self.pid)?,
            process_instance: self.process_instance,
            bounds: Some(self.bounds),
            state: agent_desktop_core::WindowState {
                is_focused,
                accessible,
                minimized,
                visible: Some(self.visible),
            },
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum WindowRecordScope<'a> {
    Pid(i32),
    Pids(&'a rustc_hash::FxHashSet<i32>),
    Window(i64),
}

impl WindowRecordScope<'_> {
    pub(super) fn names_one_owner(self) -> bool {
        !matches!(self, Self::Pids(_))
    }

    /// Whether a window this pid owns can be in scope, decided before the
    /// window's number, owner name, layer and bounds are read at all.
    fn admits_owner(self, pid: i32) -> bool {
        match self {
            Self::Pid(expected) => pid == expected,
            Self::Pids(expected) => expected.contains(&pid),
            Self::Window(_) => true,
        }
    }

    fn matches(self, pid: i32, window_number: i64) -> bool {
        match self {
            Self::Pid(expected) => pid == expected,
            Self::Pids(expected) => expected.contains(&pid),
            Self::Window(expected) => window_number == expected,
        }
    }
}

pub(crate) fn window_records_until(
    deadline: Deadline,
    scope: WindowRecordScope<'_>,
) -> Result<Vec<WindowRecord>, AdapterError> {
    capture_retrying_until(deadline, || capture_once(deadline, scope))
}

/// One read of the window list with no wait for two equal captures, for a
/// caller that needs one pid's owner names and not a settled desktop.
pub(crate) fn capture_once(
    deadline: Deadline,
    scope: WindowRecordScope<'_>,
) -> Result<Vec<WindowRecord>, AdapterError> {
    ensure_before_deadline(deadline)?;
    let mut records = records_from_dictionaries(window_dictionaries()?, scope)?;
    super::cg_window_owner::capture_process_instances(&mut records, deadline, scope)?;
    ensure_before_deadline(deadline)?;
    Ok(records)
}

/// Repeats a read only while the inventory itself fails. A successful read is
/// returned at once: CoreGraphics answers with one atomic inventory of the
/// window server's state, and every caller pairs the read with an owner check
/// of its own, so a second full read to compare against costs a window-server
/// round trip and a wait on every call while proving nothing about the
/// accessibility reads that follow it.
fn capture_retrying_until(
    deadline: Deadline,
    mut capture: impl FnMut() -> Result<Vec<WindowRecord>, AdapterError>,
) -> Result<Vec<WindowRecord>, AdapterError> {
    let mut attempts = 0_u64;
    let mut last_failure: Option<AdapterError> = None;
    loop {
        if deadline.is_expired() {
            return Err(expired_deadline_error(attempts, last_failure.as_ref()));
        }
        attempts += 1;
        match capture() {
            Ok(records) => return Ok(records),
            Err(error) if retryable_inventory_error(&error) => last_failure = Some(error),
            Err(error) => return Err(error),
        }
        let remaining = deadline.remaining();
        if !remaining.is_zero() {
            std::thread::sleep(remaining.min(std::time::Duration::from_millis(5)));
        }
    }
}

pub(crate) fn records_from_dictionaries(
    dictionaries: Vec<WindowDictionary>,
    scope: WindowRecordScope<'_>,
) -> Result<Vec<WindowRecord>, AdapterError> {
    let mut records = Vec::new();
    for dictionary in dictionaries {
        let pid = i32::try_from(required_int_field(&dictionary, "kCGWindowOwnerPID")?)
            .map_err(|_| invalid_field_error("kCGWindowOwnerPID"))?;
        if pid <= 0 {
            continue;
        }
        if !scope.admits_owner(pid) {
            continue;
        }
        let (listed, visible) = dictionary_listing(&dictionary)?;
        if !listed {
            continue;
        }
        if let Some(record) = record_from_dictionary(&dictionary, scope, visible)? {
            records.push(record);
        }
    }
    Ok(records)
}

/// One window record from a CoreGraphics dictionary, or `None` when the scope skips it.
pub(super) fn record_from_dictionary(
    dictionary: &WindowDictionary,
    scope: WindowRecordScope<'_>,
    visible: bool,
) -> Result<Option<WindowRecord>, AdapterError> {
    let pid = i32::try_from(required_int_field(dictionary, "kCGWindowOwnerPID")?)
        .map_err(|_| invalid_field_error("kCGWindowOwnerPID"))?;
    let window_number = required_int_field(dictionary, "kCGWindowNumber")?;
    if pid <= 0 || !scope.matches(pid, window_number) {
        return Ok(None);
    }
    let owner = CFString::new("kCGWindowOwnerName");
    if dictionary.find(&owner).is_none() {
        return Ok(None);
    }
    let app_name = required_string_field(dictionary, "kCGWindowOwnerName")?;
    if app_name.is_empty() {
        return Ok(None);
    }
    let bounds = rect_field(dictionary, "kCGWindowBounds")
        .ok_or_else(|| missing_field_error("kCGWindowBounds"))?;
    Ok(Some(WindowRecord {
        app_name,
        pid,
        title: string_field(dictionary, "kCGWindowName").filter(|title| !title.is_empty()),
        window_number,
        bounds,
        visible,
        process_instance: None,
    }))
}

pub(super) fn window_dictionaries() -> Result<Vec<WindowDictionary>, AdapterError> {
    dictionaries_with(window_list_options())
}

pub(super) fn dictionaries_with(
    options: core_graphics::window::CGWindowListOption,
) -> Result<Vec<WindowDictionary>, AdapterError> {
    use crate::tree::properties::cf_type::borrowed_cf_dictionary;
    use core_graphics::display::CGDisplay;
    let array = CGDisplay::window_list_info(options, None).ok_or_else(|| {
        inventory_error("CGWindowListCopyWindowInfo returned null instead of a window inventory")
    })?;

    let values = array.get_all_values();
    let mut dictionaries = Vec::with_capacity(values.len());
    for raw in values {
        let dictionary = borrowed_cf_dictionary(raw as core_foundation::base::CFTypeRef)
            .ok_or_else(|| inventory_error("CoreGraphics returned a non-dictionary window"))?;
        dictionaries.push(dictionary);
    }
    Ok(dictionaries)
}

fn window_list_options() -> core_graphics::window::CGWindowListOption {
    core_graphics::window::kCGWindowListOptionAll
        | core_graphics::window::kCGWindowListExcludeDesktopElements
}

pub(crate) fn ensure_before_deadline(deadline: Deadline) -> Result<(), AdapterError> {
    if deadline.is_expired() {
        return Err(AdapterError::timeout(
            "CoreGraphics window inventory timed out",
        ));
    }
    Ok(())
}

pub(crate) fn inventory_error(message: &str) -> AdapterError {
    AdapterError::new(ErrorCode::AppUnresponsive, message)
        .with_suggestion("Retry after WindowServer finishes updating the window inventory")
        .with_details(serde_json::json!({
            "kind": "inventory_source",
            "source": "core_graphics_windows",
            "retryable": true,
        }))
}

fn retryable_inventory_error(error: &AdapterError) -> bool {
    error.code == ErrorCode::AppUnresponsive && error.is_explicitly_retryable()
}

fn expired_deadline_error(attempts: u64, last_failure: Option<&AdapterError>) -> AdapterError {
    if attempts == 0 {
        return AdapterError::timeout(
            "CoreGraphics window inventory deadline elapsed before any capture attempt",
        );
    }
    unstable_inventory_error(attempts, last_failure)
}

fn unstable_inventory_error(attempts: u64, last_failure: Option<&AdapterError>) -> AdapterError {
    let mut details = serde_json::json!({
        "kind": "core_graphics_window_inventory_unstable",
        "attempts": attempts,
        "retryable": true,
    });
    if let Some(error) = last_failure {
        details["last_failure"] = serde_json::json!(error.message);
        if let Some(failure_details) = &error.details {
            details["last_failure_details"] = failure_details.clone();
        }
    }
    AdapterError::timeout("CoreGraphics window inventory did not answer before the deadline")
        .with_suggestion("Retry after WindowServer answers the window inventory again")
        .with_details(details)
}

fn missing_field_error(field: &str) -> AdapterError {
    inventory_error(&format!(
        "CoreGraphics window inventory omitted required field {field}"
    ))
}

fn invalid_field_error(field: &str) -> AdapterError {
    inventory_error(&format!(
        "CoreGraphics window inventory returned invalid field {field}"
    ))
}

pub(crate) fn required_int_field(dict: &WindowDictionary, key: &str) -> Result<i64, AdapterError> {
    int_field(dict, key).ok_or_else(|| missing_field_error(key))
}

fn required_string_field(dict: &WindowDictionary, key: &str) -> Result<String, AdapterError> {
    string_field(dict, key).ok_or_else(|| missing_field_error(key))
}

pub(super) fn int_field(dict: &WindowDictionary, key: &str) -> Option<i64> {
    use crate::tree::properties::cf_type::borrowed_cf_number;
    use core_foundation::base::TCFType;

    let key = CFString::new(key);
    dict.find(&key)
        .and_then(|value| borrowed_cf_number(value.as_concrete_TypeRef()))
        .and_then(|number| number.to_i64())
}

fn string_field(dict: &WindowDictionary, key: &str) -> Option<String> {
    use crate::tree::properties::cf_type::borrowed_cf_string;
    use core_foundation::base::TCFType;

    let key = CFString::new(key);
    dict.find(&key)
        .and_then(|value| borrowed_cf_string(value.as_concrete_TypeRef()))
        .map(|value| value.to_string())
}

pub(crate) fn bool_field(dict: &WindowDictionary, key: &str) -> Result<bool, AdapterError> {
    use core_foundation::boolean::CFBoolean;

    let cf_key = CFString::new(key);
    let Some(value) = dict.find(&cf_key) else {
        return Ok(false);
    };
    value
        .downcast::<CFBoolean>()
        .map(bool::from)
        .ok_or_else(|| invalid_field_error(key))
}

pub(super) fn rect_field(dict: &WindowDictionary, key: &str) -> Option<Rect> {
    use crate::tree::properties::cf_type::borrowed_cf_dictionary;
    use core_foundation::base::TCFType;

    let bounds = dict
        .find(CFString::new(key))
        .and_then(|value| borrowed_cf_dictionary(value.as_concrete_TypeRef()))?;
    Some(Rect {
        x: int_or_float_field(&bounds, "X")?,
        y: int_or_float_field(&bounds, "Y")?,
        width: int_or_float_field(&bounds, "Width")?,
        height: int_or_float_field(&bounds, "Height")?,
    })
}

pub(super) fn int_or_float_field(dict: &WindowDictionary, key: &str) -> Option<f64> {
    use crate::tree::properties::cf_type::borrowed_cf_number;
    use core_foundation::base::TCFType;

    let key = CFString::new(key);
    dict.find(&key)
        .and_then(|value| borrowed_cf_number(value.as_concrete_TypeRef()))
        .and_then(|number| number.to_f64())
}

#[cfg(test)]
#[path = "cg_window_tests.rs"]
pub(in crate::system::window) mod tests;
