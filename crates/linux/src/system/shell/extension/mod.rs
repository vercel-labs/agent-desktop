//! The agent-desktop GNOME Shell extension. It runs inside the compositor,
//! places native Wayland windows and draws the agent cursor, which no Wayland
//! client can read or draw. Its source is
//! `crates/linux/assets/gnome-shell-extension/`.
//!
//! A placement or cursor call is believed only from the unique bus name that
//! the process serving this Wayland desktop owns, that answered this build's
//! protocol version, and that accepts the session token this user wrote.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use agent_desktop_core::{AdapterError, CURSOR_ARRIVAL_TIMEOUT_MS, Deadline};
use zbus::zvariant::OwnedValue;

use crate::input::clipboard::owner::owner_files;
use crate::system::app::app_names;
use crate::system::bus::session_bus::SessionBus;
use crate::system::context::service_owner::PeerLocality;
use crate::system::display::session_capabilities::SessionCapabilities;
use crate::system::process::protected::is_display_owner;
use crate::system::{owner_process_id, within};

pub(crate) mod cursor_request;
pub(crate) mod shell_window;

pub(crate) use shell_window::{PlaceQuery, StagePlace};

const BUS_NAME: &str = "dev.agentbrowser.AgentDesktop";
const OBJECT_PATH: &str = "/dev/agentbrowser/AgentDesktop";
const INTERFACE: &str = "dev.agentbrowser.AgentDesktop.Shell";
const BUS_DAEMON: &str = "org.freedesktop.DBus";
const INVALID_ARGS: &str = "org.freedesktop.DBus.Error.InvalidArgs";
const PROTOCOL_VERSION: u32 = 3;
const SHELL_DIR: &str = "agent-desktop-shell";
const TOKEN_FILE: &str = "token";
const MISMATCH: [&str; 2] = ["org.freedesktop.DBus.Error.UnknownProperty", INVALID_ARGS];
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
    /// The extension is absent, not on Wayland, or was not proven for this call.
    Unavailable,
    /// The process serving the desktop owns the name and speaks this build's
    /// protocol.
    Connected,
    /// The name is owned, but not by a proven desktop owner, or its owner
    /// answers another protocol. Callers read as if it were absent.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Desktop,
    Other,
    Unproven,
}

fn owner_of(locality: PeerLocality, inspect: impl FnOnce() -> Option<bool>) -> Owner {
    match locality {
        PeerLocality::Local(_) => match inspect() {
            Some(true) => Owner::Desktop,
            Some(false) => Owner::Other,
            None => Owner::Unproven,
        },
        PeerLocality::Namespaced => Owner::Other,
        PeerLocality::Unavailable => Owner::Unproven,
    }
}

fn version_state(reply: Result<OwnedValue, zbus::Error>) -> ExtensionState {
    match reply {
        Ok(value) => match value.downcast_ref::<u32>() {
            Ok(PROTOCOL_VERSION) => ExtensionState::Connected,
            _ => ExtensionState::Degraded,
        },
        Err(zbus::Error::MethodError(name, _, _)) if MISMATCH.contains(&name.as_str()) => {
            ExtensionState::Degraded
        }
        Err(_) => ExtensionState::Unavailable,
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

fn read_version(connection: &zbus::Connection, owner: &str, deadline: Deadline) -> ExtensionState {
    let get = (OBJECT_PATH, "org.freedesktop.DBus.Properties", "Get");
    match within(deadline, async {
        Ok(call::<OwnedValue>(connection, owner, get, &(INTERFACE, "Version")).await)
    }) {
        Ok(reply) => version_state(reply),
        Err(_) => ExtensionState::Unavailable,
    }
}

fn probe(caps: &SessionCapabilities, deadline: Deadline) -> (ExtensionState, String) {
    let Ok(connection) = SessionBus::get(deadline) else {
        return (ExtensionState::Unavailable, String::new());
    };
    let daemon = ("/org/freedesktop/DBus", BUS_DAEMON, "GetNameOwner");
    let owner = match within(deadline, async {
        Ok(call::<String>(&connection, BUS_DAEMON, daemon, &(BUS_NAME,)).await)
    }) {
        Ok(Ok(owner)) => owner,
        _ => return (ExtensionState::Unavailable, String::new()),
    };
    let locality = match within(deadline, async { Ok(PeerLocality::of(&connection).await) }) {
        Ok(locality) => locality,
        Err(_) => return (ExtensionState::Unavailable, String::new()),
    };
    let relation = owner_of(locality, || {
        let pid = within(deadline, async {
            Ok(owner_process_id(&connection, &owner).await)
        })
        .ok()?
        .ok()?;
        is_display_owner(caps, pid, deadline).ok()
    });
    match relation {
        Owner::Desktop => match read_version(&connection, &owner, deadline) {
            ExtensionState::Connected => (ExtensionState::Connected, owner),
            state => (state, String::new()),
        },
        Owner::Other => (ExtensionState::Degraded, String::new()),
        Owner::Unproven => (ExtensionState::Unavailable, String::new()),
    }
}

/// Probes the extension fresh for this use; off Wayland it is never asked.
pub(crate) fn state(caps: &SessionCapabilities, deadline: Deadline) -> ExtensionState {
    if !caps.wayland_desktop() {
        return ExtensionState::Unavailable;
    }
    probe(caps, deadline.capped(READ_SLICE)).0
}

fn read_token() -> Option<String> {
    let dir = app_names::runtime_subdir(SHELL_DIR)?;
    let bytes = owner_files::read_private_named(&dir, TOKEN_FILE).ok()?;
    let token = String::from_utf8(bytes).ok()?;
    shell_window::valid_token(&token).then_some(token)
}

fn read_places(
    connection: &zbus::Connection,
    owner: &str,
    token: &str,
    queries: &str,
    count: usize,
    deadline: Deadline,
) -> Option<Vec<Option<StagePlace>>> {
    let place = (OBJECT_PATH, INTERFACE, "PlaceWindows");
    let reply = within(deadline, async {
        Ok(call::<String>(connection, owner, place, &(token, queries)).await)
    })
    .ok()?
    .ok()?;
    shell_window::parse_places(&reply, count)
}

fn connected_extension(
    caps: &SessionCapabilities,
    deadline: Deadline,
) -> Result<(zbus::Connection, String, String), ExtensionState> {
    if !caps.wayland_desktop() {
        return Err(ExtensionState::Unavailable);
    }
    let (state, owner) = probe(caps, deadline.capped(READ_SLICE));
    if state != ExtensionState::Connected {
        return Err(state);
    }
    let token = read_token().ok_or(ExtensionState::Connected)?;
    let connection = SessionBus::get(deadline).map_err(|_| ExtensionState::Connected)?;
    Ok((connection, owner, token))
}

/// Places the native Wayland queries through the connected extension.
pub(crate) fn place_windows(
    caps: &SessionCapabilities,
    queries: &[PlaceQuery],
    deadline: Deadline,
) -> Option<Vec<Option<StagePlace>>> {
    if !caps.wayland_desktop() {
        return None;
    }
    if queries.is_empty() {
        return Some(Vec::new());
    }
    let count = queries.len();
    let queries = shell_window::queries_json(queries)?;
    let deadline = deadline.capped(READ_SLICE);
    let (connection, owner, token) = connected_extension(caps, deadline).ok()?;
    read_places(&connection, &owner, &token, &queries, count, deadline)
}

/// The extension as one display sees it; off Wayland it is never asked.
pub(crate) struct Extension<'a> {
    caps: &'a SessionCapabilities,
}

impl<'a> Extension<'a> {
    pub(crate) fn new(caps: &'a SessionCapabilities) -> Self {
        Self { caps }
    }

    /// The extension's current state, probed fresh for this use.
    pub(crate) fn state(&self, deadline: Deadline) -> ExtensionState {
        state(self.caps, deadline)
    }

    /// Plays one cursor request through the extension and reports its delivery.
    /// A malformed request is an error; other failures are not retried here.
    pub(crate) fn update_cursor(
        &self,
        request: &str,
        deadline: Deadline,
    ) -> Result<CursorDelivery, AdapterError> {
        let deadline = deadline.capped(CURSOR_SLICE);
        let (connection, owner, token) = match connected_extension(self.caps, deadline) {
            Ok(connected) => connected,
            Err(ExtensionState::Connected) => return Ok(CursorDelivery::Failed),
            Err(_) => return Ok(CursorDelivery::NotConnected),
        };
        let update = (OBJECT_PATH, INTERFACE, "UpdateCursor");
        let reply = within(deadline, async {
            Ok(call::<()>(&connection, &owner, update, &(token, request)).await)
        });
        match reply {
            Ok(Ok(())) => Ok(CursorDelivery::Delivered),
            Ok(Err(zbus::Error::MethodError(name, detail, _))) if name.as_str() == INVALID_ARGS => {
                Err(AdapterError::internal(
                    "The agent-desktop GNOME Shell extension refused the cursor request",
                )
                .with_platform_detail(detail.unwrap_or_default()))
            }
            _ => Ok(CursorDelivery::Failed),
        }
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
