//! The agent-desktop GNOME Shell extension. It runs inside the compositor,
//! reports where windows sit, which no Wayland client can read, and draws the
//! agent cursor above every window, which no Wayland client can either. Its
//! source is `crates/linux/assets/gnome-shell-extension/`.
//!
//! Property: a window list is believed, and a cursor request sent, only to
//! the unique bus name that the process serving this Wayland desktop owns and
//! that answered the protocol version this build speaks. Anything else leaves
//! every caller on what it does without the extension.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use agent_desktop_core::{AdapterError, CURSOR_ARRIVAL_TIMEOUT_MS, Deadline};
use zbus::export::serde::Serialize;
use zbus::message::Message;
use zbus::zvariant::{DynamicType, OwnedValue};

use crate::system::bus::session_bus::SessionBus;
use crate::system::display::session_capabilities::SessionCapabilities;
use crate::system::process::protected::is_display_owner;
use crate::system::{NAME_HAS_NO_OWNER, SERVICE_UNKNOWN, owner_process_id, within};

pub(crate) mod cursor_request;
pub(crate) mod shell_window;

pub(crate) use shell_window::ShellWindow;

const BUS_NAME: &str = "dev.agentbrowser.AgentDesktop";
const OBJECT_PATH: &str = "/dev/agentbrowser/AgentDesktop";
const INTERFACE: &str = "dev.agentbrowser.AgentDesktop.Shell";
const BUS_DAEMON: &str = "org.freedesktop.DBus";
const INVALID_ARGS: &str = "org.freedesktop.DBus.Error.InvalidArgs";
const PROTOCOL_VERSION: u32 = 1;
const GONE: [&str; 5] = [
    SERVICE_UNKNOWN,
    NAME_HAS_NO_OWNER,
    "org.freedesktop.DBus.Error.UnknownMethod",
    "org.freedesktop.DBus.Error.UnknownObject",
    "org.freedesktop.DBus.Error.UnknownInterface",
];
/// The share of a caller's budget one extension read may take, so a shell
/// that stops answering leaves geometry unknown for that call instead of
/// spending the command.
const READ_SLICE: Duration = Duration::from_millis(500);
/// How long a cursor request may take: a travel is answered once the cursor
/// arrives, and the action dispatches anyway after the arrival timeout.
const CURSOR_SLICE: Duration = Duration::from_millis(CURSOR_ARRIVAL_TIMEOUT_MS);
/// The longest a capture may hold the cursors off the stage before the
/// extension shows them again by itself.
const MAX_HOLD: Duration = Duration::from_secs(30);
static NEXT_HOLD_ID: AtomicU64 = AtomicU64::new(0);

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CursorDelivery {
    Delivered,
    NotConnected,
    Failed,
}

/// What one use of the extension saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    /// The owner of the name gave an answer, and it was judged.
    Probed(ExtensionState),
    /// The name or the method no longer exists.
    Gone,
    /// The bus gave no answer in time or failed. That says nothing about the
    /// owner, so the state stays as it was.
    Transient,
}

/// The state an epoch keeps after `seen`. Only `Connected` and `Degraded` are
/// kept, and only from a real answer: an unavailable extension is asked again
/// on the next use, so one enabled later is seen, an owner that left is
/// judged afresh, and a late answer or a failed call changes nothing.
pub(crate) fn settle(kept: Option<ExtensionState>, seen: Seen) -> Option<ExtensionState> {
    match seen {
        Seen::Probed(ExtensionState::Unavailable) | Seen::Gone => None,
        Seen::Probed(state) => Some(state),
        Seen::Transient => kept,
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

/// One call on the session bus within `deadline`: the reply or the bus's
/// own error, or `None` when no session bus or no answer came in time.
fn call<B>(
    destination: &str,
    member: (&str, &str, &str),
    body: &B,
    deadline: Deadline,
) -> Option<Result<Message, zbus::Error>>
where
    B: Serialize + DynamicType,
{
    let connection = SessionBus::get(deadline).ok()?;
    within(deadline, async {
        let (path, interface, method) = member;
        Ok(connection
            .call_method(Some(destination), path, Some(interface), method, body)
            .await)
    })
    .ok()
}

fn on_extension(method: &str) -> (&str, &str, &str) {
    (OBJECT_PATH, INTERFACE, method)
}

/// The `Version` property of the owner. An owner that replied without a
/// supported version has a wrong answer (`Ok(None)`); a late or failed call
/// proves nothing and is `Err`.
fn read_version(owner: &str, deadline: Deadline) -> Result<Option<u32>, Seen> {
    let properties = (OBJECT_PATH, "org.freedesktop.DBus.Properties", "Get");
    match call(owner, properties, &(INTERFACE, "Version"), deadline) {
        Some(Ok(reply)) => Ok(reply
            .body()
            .deserialize::<OwnedValue>()
            .ok()
            .and_then(|value| value.downcast_ref::<u32>().ok())),
        Some(Err(error @ zbus::Error::MethodError(..))) if seen_after(&error) != Seen::Gone => {
            Ok(None)
        }
        Some(Err(error)) => Err(seen_after(&error)),
        None => Err(Seen::Transient),
    }
}

/// Asks who owns the extension's name before anything else, so a desktop
/// without it pays one bus call, then whether that owner serves the desktop,
/// then its protocol version. A connected probe also names the owner every
/// later call goes to. A bus that fails or is late is `Seen::Transient`.
fn probe(caps: &SessionCapabilities, deadline: Deadline) -> (Seen, String) {
    let daemon = ("/org/freedesktop/DBus", BUS_DAEMON, "GetNameOwner");
    let owner = match call(BUS_DAEMON, daemon, &(BUS_NAME,), deadline) {
        Some(Ok(reply)) => reply.body().deserialize::<String>().ok(),
        Some(Err(error)) => return (seen_after(&error), String::new()),
        None => None,
    };
    let (Some(owner), Ok(connection)) = (owner, SessionBus::get(deadline)) else {
        return (Seen::Transient, String::new());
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
        match read_version(&owner, deadline) {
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
        let kept = slot.as_ref().map(|(state, _)| *state);
        *slot = settle(kept, seen).map(|state| (state, owner));
    }

    fn kept(&self) -> Option<(ExtensionState, String)> {
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}

/// The extension as one epoch of the session sees it. Every read and request
/// goes through the state its memo settled, and off Wayland nothing is asked.
pub(crate) struct Extension<'a> {
    caps: &'a SessionCapabilities,
    memo: &'a ExtensionMemo,
}

impl<'a> Extension<'a> {
    pub(crate) fn new(caps: &'a SessionCapabilities, memo: &'a ExtensionMemo) -> Self {
        Self { caps, memo }
    }

    fn current(&self, deadline: Deadline) -> (ExtensionState, String) {
        if !self.caps.wayland_desktop() {
            return (ExtensionState::Unavailable, String::new());
        }
        if let Some(kept) = self.memo.kept() {
            return kept;
        }
        let (seen, owner) = probe(self.caps, deadline.capped(READ_SLICE));
        self.memo.keep(seen, owner.clone());
        match seen {
            Seen::Probed(state) => (state, owner),
            Seen::Gone | Seen::Transient => (ExtensionState::Unavailable, String::new()),
        }
    }

    /// The extension's current state, with degradation sticky for the epoch.
    pub(crate) fn state(&self, deadline: Deadline) -> ExtensionState {
        if !self.caps.wayland_desktop() {
            return ExtensionState::Unavailable;
        }
        let kept = self.memo.kept();
        if matches!(kept, Some((ExtensionState::Degraded, _))) {
            return ExtensionState::Degraded;
        }
        let (seen, owner) = probe(self.caps, deadline.capped(READ_SLICE));
        self.memo.keep(seen, owner);
        reported_state(seen)
    }

    /// Every window GNOME Shell manages, or `None` where the extension is not
    /// connected or its answer fails or is late, which leaves the kept state
    /// as it was and asks again on the next use.
    pub(crate) fn windows(&self, deadline: Deadline) -> Option<Vec<ShellWindow>> {
        let (ExtensionState::Connected, owner) = self.current(deadline) else {
            return None;
        };
        let reply = call(
            &owner,
            on_extension("ListWindows"),
            &(),
            deadline.capped(READ_SLICE),
        );
        let windows = match reply {
            Some(Ok(reply)) => reply
                .body()
                .deserialize::<String>()
                .ok()
                .and_then(|json| shell_window::parse_windows(&json))
                .ok_or(Seen::Probed(ExtensionState::Degraded)),
            Some(Err(error)) => Err(seen_after(&error)),
            None => Err(Seen::Transient),
        };
        windows.map_err(|seen| self.memo.keep(seen, owner)).ok()
    }

    /// Plays one cursor request through the extension and reports its delivery.
    /// A malformed request is an error and leaves the extension state alone.
    pub(crate) fn update_cursor(
        &self,
        request: &str,
        deadline: Deadline,
    ) -> Result<CursorDelivery, AdapterError> {
        let (ExtensionState::Connected, owner) = self.current(deadline) else {
            return Ok(CursorDelivery::NotConnected);
        };
        let slice = deadline.capped(CURSOR_SLICE);
        let seen = match call(&owner, on_extension("UpdateCursor"), &(request,), slice) {
            Some(Ok(_)) => return Ok(CursorDelivery::Delivered),
            Some(Err(zbus::Error::MethodError(name, detail, _)))
                if name.as_str() == INVALID_ARGS =>
            {
                return Err(AdapterError::internal(
                    "The agent-desktop GNOME Shell extension refused the cursor request",
                )
                .with_platform_detail(detail.unwrap_or_default()));
            }
            Some(Err(error)) => seen_after(&error),
            None => Seen::Transient,
        };
        self.memo.keep(seen, owner);
        Ok(CursorDelivery::Failed)
    }

    /// Runs `capture` with every drawn cursor held off the stage, so a
    /// screenshot never shows them. The hold ends when the capture returns,
    /// or at the extension's own bound if the release is lost.
    pub(crate) fn while_held<T>(&self, deadline: Deadline, capture: impl FnOnce() -> T) -> T {
        let bound = deadline.remaining().min(MAX_HOLD).as_millis();
        let hold_id = format!(
            "{}-{}",
            std::process::id(),
            NEXT_HOLD_ID.fetch_add(1, Ordering::Relaxed)
        );
        let held = matches!(
            self.update_cursor(&cursor_request::hold(&hold_id, bound), deadline),
            Ok(CursorDelivery::Delivered)
        );
        let result = capture();
        if held && let Ok(release) = Deadline::detached_after(1_000) {
            let _ = self.update_cursor(&cursor_request::release(&hold_id), release);
        }
        result
    }
}

#[cfg(test)]
#[path = "extension_tests.rs"]
mod tests;
