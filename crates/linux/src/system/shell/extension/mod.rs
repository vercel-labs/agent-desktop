//! The agent-desktop GNOME Shell extension. It runs inside the compositor.
//! Its source is `crates/linux/assets/gnome-shell-extension/`.
//!
//! Property: the extension is `Connected` only when the unique bus name that
//! the process serving this Wayland desktop owns answered the protocol
//! version this build speaks. Anything else is `Degraded` or `Unavailable`.

use std::sync::Mutex;
use std::time::Duration;

use agent_desktop_core::Deadline;
use zbus::zvariant::OwnedValue;

use crate::system::bus::session_bus::SessionBus;
use crate::system::display::session_capabilities::SessionCapabilities;
use crate::system::process::protected::is_display_owner;
use crate::system::{NAME_HAS_NO_OWNER, SERVICE_UNKNOWN, owner_process_id, within};

const BUS_NAME: &str = "dev.agentbrowser.AgentDesktop";
const OBJECT_PATH: &str = "/dev/agentbrowser/AgentDesktop";
const INTERFACE: &str = "dev.agentbrowser.AgentDesktop.Shell";
const BUS_DAEMON: &str = "org.freedesktop.DBus";
const PROTOCOL_VERSION: u32 = 1;
const GONE: [&str; 5] = [
    SERVICE_UNKNOWN,
    NAME_HAS_NO_OWNER,
    "org.freedesktop.DBus.Error.UnknownMethod",
    "org.freedesktop.DBus.Error.UnknownObject",
    "org.freedesktop.DBus.Error.UnknownInterface",
];
/// The share of a caller's budget one extension probe may take, so a shell
/// that stops answering leaves the extension unavailable for that call
/// instead of spending the command.
const READ_SLICE: Duration = Duration::from_millis(500);

/// What this desktop's agent-desktop GNOME Shell extension can answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExtensionState {
    /// Nothing owns the extension's bus name, or the desktop is not Wayland.
    Unavailable,
    /// The process serving the desktop owns the name and speaks this build's
    /// protocol.
    Connected,
    /// The name is owned, but by another process, or its owner answers
    /// another protocol. Callers read as if it were absent.
    Degraded,
}

impl ExtensionState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::Connected => "connected",
            Self::Degraded => "degraded",
        }
    }
}

/// What one use of the extension saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    /// The owner of the name was judged from what it answered.
    Probed(ExtensionState),
    /// The name or the method no longer exists.
    Gone,
    /// The bus gave no answer in time or failed. That says nothing about the
    /// owner, so nothing is kept.
    Transient,
}

/// The state an epoch keeps after `seen`. Only `Connected` and `Degraded` are
/// kept, and only from a real answer: an unavailable extension, a late
/// answer and a failed call are asked again on the next use, so one enabled
/// later is seen, and an owner that left is judged afresh.
pub(crate) fn settle(seen: Seen) -> Option<ExtensionState> {
    match seen {
        Seen::Probed(ExtensionState::Unavailable) | Seen::Gone | Seen::Transient => None,
        Seen::Probed(state) => Some(state),
    }
}

/// The state a probe proves from the process that owns the name, whether
/// that process serves the desktop, and the protocol version it answered.
pub(crate) fn judge(
    owner: Option<u32>,
    serves_desktop: bool,
    version: Option<u32>,
) -> ExtensionState {
    match (owner, serves_desktop, version) {
        (None, _, _) => ExtensionState::Unavailable,
        (Some(_), true, Some(PROTOCOL_VERSION)) => ExtensionState::Connected,
        (Some(_), _, _) => ExtensionState::Degraded,
    }
}

fn seen_after(error: &zbus::Error) -> Seen {
    match error {
        zbus::Error::MethodError(name, _, _) if GONE.contains(&name.as_str()) => Seen::Gone,
        _ => Seen::Transient,
    }
}

async fn call<T>(
    connection: &zbus::Connection,
    to: &str,
    (path, interface, method): (&str, &str, &str),
    body: &(impl zbus::export::serde::Serialize + zbus::zvariant::DynamicType),
) -> Result<T, zbus::Error>
where
    T: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
{
    connection
        .call_method(Some(to), path, Some(interface), method, body)
        .await?
        .body()
        .deserialize::<T>()
}

/// The `Version` property of the owner. An owner that replied without a
/// supported version has a wrong answer (`Ok(None)`); a late or failed call
/// proves nothing and is `Err`.
fn read_version(
    connection: &zbus::Connection,
    owner: &str,
    deadline: Deadline,
) -> Result<Option<u32>, Seen> {
    let get = (OBJECT_PATH, "org.freedesktop.DBus.Properties", "Get");
    let reply = within(deadline, async {
        Ok(call::<OwnedValue>(connection, owner, get, &(INTERFACE, "Version")).await)
    })
    .map_err(|_| Seen::Transient)?;
    match reply {
        Ok(value) => Ok(value.downcast_ref::<u32>().ok()),
        Err(error @ zbus::Error::MethodError(..)) if seen_after(&error) != Seen::Gone => Ok(None),
        Err(error) => Err(seen_after(&error)),
    }
}

/// Asks who owns the extension's name before anything else, so a desktop
/// without it pays one bus call, then whether that owner serves the desktop,
/// then its protocol version. A connected probe also names the owner every
/// later call goes to. A bus that fails or is late is `Seen::Transient`.
fn probe(caps: &SessionCapabilities, deadline: Deadline) -> (Seen, String) {
    let gone = (Seen::Gone, String::new());
    let Ok(connection) = SessionBus::get(deadline) else {
        return (Seen::Transient, String::new());
    };
    let daemon = ("/org/freedesktop/DBus", BUS_DAEMON, "GetNameOwner");
    let owner = match within(deadline, async {
        Ok(call::<String>(&connection, BUS_DAEMON, daemon, &(BUS_NAME,)).await)
    }) {
        Ok(Ok(owner)) => owner,
        Ok(Err(error)) if seen_after(&error) == Seen::Gone => return gone,
        Ok(Err(_)) | Err(_) => return (Seen::Transient, String::new()),
    };
    let pid = match within(deadline, async {
        Ok(owner_process_id(&connection, &owner).await)
    }) {
        Ok(Ok(pid)) => pid,
        Ok(Err(error)) => return (seen_after(&error), String::new()),
        Err(_) => return (Seen::Transient, String::new()),
    };
    let Ok(serves) = is_display_owner(caps, pid, deadline) else {
        return (Seen::Transient, String::new());
    };
    let version = if serves {
        match read_version(&connection, &owner, deadline) {
            Ok(version) => version,
            Err(seen) => return (seen, String::new()),
        }
    } else {
        None
    };
    (Seen::Probed(judge(Some(pid), serves, version)), owner)
}

/// The extension's state for one epoch of the session's endpoints, settled
/// by [`settle`], with the unique bus name that answered while it is
/// connected.
fn reported_state(seen: Seen) -> ExtensionState {
    match seen {
        Seen::Probed(state) => state,
        Seen::Gone | Seen::Transient => ExtensionState::Unavailable,
    }
}

pub(crate) struct ExtensionMemo(Mutex<Option<(ExtensionState, String)>>);

impl ExtensionMemo {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(None))
    }

    fn keep(&self, seen: Seen, owner: String) {
        if seen == Seen::Transient {
            return;
        }
        let mut slot = self.0.lock().unwrap_or_else(|error| error.into_inner());
        *slot = settle(seen).map(|state| (state, owner));
    }

    /// The extension's current state, with degradation sticky for the epoch.
    pub(crate) fn state(&self, caps: &SessionCapabilities, deadline: Deadline) -> ExtensionState {
        if !caps.wayland_desktop() {
            return ExtensionState::Unavailable;
        }
        let kept = self
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        if matches!(kept, Some((ExtensionState::Degraded, _))) {
            return ExtensionState::Degraded;
        }
        let (seen, owner) = probe(caps, deadline.capped(READ_SLICE));
        self.keep(seen, owner);
        reported_state(seen)
    }
}

#[cfg(test)]
#[path = "extension_tests.rs"]
mod tests;
