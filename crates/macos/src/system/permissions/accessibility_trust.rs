use std::sync::OnceLock;

/// Permission settings layout and grant interaction model for a macOS release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum PermissionFlow {
    Accessibility = 0,
    DeviceControl = 1,
    ProtectionOverride = 2,
}

const ACCESSIBILITY_SUGGESTION: &str = "Run agent-desktop permissions --guide. It opens System Settings > Privacy & Security > Accessibility with a guide that shows which app to drag into the list: the app that launches agent-desktop, such as Terminal, iTerm, or Codex. If macOS lists the built binary separately, add that binary too.";
const DEVICE_CONTROL_SUGGESTION: &str = "Run agent-desktop permissions --guide. It opens System Settings > Privacy & Security > Device Control and Data Access with a guide that shows which app to drag into the list: the app that launches agent-desktop, such as Terminal, iTerm, or Codex. If macOS lists the built binary separately, add that binary too.";
const PROTECTION_OVERRIDE_SUGGESTION: &str = "Run agent-desktop permissions --guide. It registers the launching app and opens System Settings > Privacy & Security > System & App Protection Override. Click +, pick the launching app under Recently Requested (or Choose App...), and choose Override System Protections.";
const SCREEN_RECORDING_SUGGESTION: &str = "Run agent-desktop permissions --guide. It opens System Settings > Privacy & Security > Screen Recording with a guide that shows which app to drag into the list: the app that launches agent-desktop, such as Terminal, iTerm, or Codex. If macOS lists the built binary separately, add that binary too.";
const PROTECTION_OVERRIDE_SCREEN_RECORDING_SUGGESTION: &str = "Run agent-desktop permissions --guide. It opens System Settings > Privacy & Security > Screen & System Audio Recording. Turn on the launching app or click the top + button to add it.";

impl PermissionFlow {
    /// Selects the settings layout and grant model for `(major, minor)`.
    pub(crate) const fn for_version(version: Option<(u32, u32)>) -> Self {
        match version {
            Some((major, minor)) if major > 27 || (major == 27 && minor >= 3) => {
                Self::ProtectionOverride
            }
            Some((27, _)) => Self::DeviceControl,
            _ => Self::Accessibility,
        }
    }

    pub(crate) const fn accessibility_denied_suggestion(self) -> &'static str {
        match self {
            Self::Accessibility => ACCESSIBILITY_SUGGESTION,
            Self::DeviceControl => DEVICE_CONTROL_SUGGESTION,
            Self::ProtectionOverride => PROTECTION_OVERRIDE_SUGGESTION,
        }
    }

    pub(crate) const fn screen_recording_denied_suggestion(self) -> &'static str {
        match self {
            Self::ProtectionOverride => PROTECTION_OVERRIDE_SCREEN_RECORDING_SUGGESTION,
            Self::Accessibility | Self::DeviceControl => SCREEN_RECORDING_SUGGESTION,
        }
    }
}

/// Parses a macOS `kern.osproductversion` string into `(major, minor)`.
pub(crate) fn parse_product_version(raw: &str) -> Option<(u32, u32)> {
    let mut parts = raw.trim().split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = match parts.next() {
        Some(part) => part.parse::<u32>().ok()?,
        None => 0,
    };
    if let Some(patch) = parts.next() {
        patch.parse::<u32>().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor))
}

/// Returns the cached `PermissionFlow` for the running macOS release.
pub(crate) fn current_flow() -> PermissionFlow {
    static FLOW: OnceLock<PermissionFlow> = OnceLock::new();
    *FLOW.get_or_init(|| PermissionFlow::for_version(read_product_version()))
}

fn read_product_version() -> Option<(u32, u32)> {
    let mut size: libc::size_t = 0;
    let name = c"kern.osproductversion".as_ptr();
    let queried = unsafe {
        libc::sysctlbyname(
            name,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if queried != 0 || size == 0 || size > 64 {
        return None;
    }
    let mut buffer = vec![0_u8; size];
    let read = unsafe {
        libc::sysctlbyname(
            name,
            buffer.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if read != 0 {
        return None;
    }
    let end = buffer.iter().position(|&byte| byte == 0).unwrap_or(size);
    parse_product_version(std::str::from_utf8(&buffer[..end]).ok()?)
}

#[cfg(test)]
#[path = "accessibility_trust_tests.rs"]
mod tests;
