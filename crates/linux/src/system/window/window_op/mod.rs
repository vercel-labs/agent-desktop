use std::time::Duration;

use agent_desktop_core::{
    AdapterError, Deadline, DeliverySemantics, ErrorCode, InteractionLease, InteractionPolicy,
    OperationReport, OperationTarget, Rect, WindowInfo, WindowOp,
};
use serde_json::Value;

use self::hold::{confirm_rectangle, holds_place, is_resize, move_client, remember_place};
use self::live::Live;
use self::owner::{ensure_owned_after, ensure_owned_before};
use self::refuse::{no_client, unsupported_session, write_failed};
use super::window_client::{ClientWorld, client_of};
use super::window_op::window_op_shadow::{Shadow, to_client, to_visible, visible_of};
use super::window_op::window_op_verdict::{
    POLL, POSITION_TOLERANCE, SETTLE_BUDGET, Verdict, judge, observed_of, requested, unverified,
};
use crate::system::SharedBus;
use crate::system::focus::focus_cause::Cause;
use crate::system::focus::restore_minimized::Lifted;
use crate::system::process::process_lookup::Lookup;
use crate::system::x11::X11Client;
use crate::system::x11::control::ControlRead;
use crate::system::x11::control::allowed_actions::AllowedActions;
use crate::system::x11::control::control_error::ControlError;
use crate::system::x11::control::control_send::WindowWrite;
use crate::system::x11::control::window_facts::WindowFacts;
use crate::tree::Extents;

const CONFIRM_PAUSE: Duration = Duration::from_millis(120);
const NUDGE: i32 = 40;

/// What a window operation reads and writes, so the decision can be driven by
/// a fixed desktop.
trait OpWorld: ClientWorld {
    fn lookup(&self, pid: u32) -> Lookup;
    fn stopped(&self, pid: u32) -> bool;
    fn clients(&self) -> ControlRead<Vec<X11Client>>;
    /// The client the window manager reports active.
    fn active_client(&self) -> Option<u32>;
    fn facts(&self, client: u32) -> ControlRead<WindowFacts>;
    /// What the window manager lists as allowed for the window, unknown when
    /// it lists nothing or cannot be read.
    fn allowed(&self, client: u32) -> AllowedActions;
    fn write(&self, client: u32, write: &WindowWrite) -> Result<(), ControlError>;
    fn lift(&self, client: u32) -> Result<Lifted, AdapterError>;
    /// Whether GNOME Shell reports its Activities Overview open; read once,
    /// for a restore the manager refused.
    fn overview_open(&self) -> Option<bool>;
    fn displays(&self) -> Vec<Rect>;
    fn on_wayland(&self) -> bool;
    /// Applies the operation through the compositor's toplevel manager, or
    /// `None` when the session has no such manager.
    fn foreign_op(&self, win: &WindowInfo, op: &WindowOp) -> Option<Result<bool, AdapterError>>;
    fn remember(&self, win: &WindowInfo, client: u32, rectangle: Option<Extents>);
    fn remembered(&self, win: &WindowInfo, client: u32) -> Option<Extents>;
}

fn locate(world: &impl OpWorld, win: &WindowInfo) -> Result<(u32, Shadow), AdapterError> {
    let read = world.clients();
    let ControlRead::Ready(clients) = &read else {
        if world.on_wayland() {
            return Err(unsupported_session(&ControlRead::NotX11));
        }
        return Err(unsupported_session(&read));
    };
    let id = client_of(world, win, clients, || world.active_client()).map_err(|cause| {
        if cause == Cause::WindowNotMapped && world.on_wayland() {
            unsupported_session(&ControlRead::NotX11)
        } else {
            no_client(cause)
        }
    })?;
    let shadow = clients
        .iter()
        .find(|client| client.id == id)
        .map_or((0, 0, 0, 0), |client| client.shadow);
    Ok((id, shadow))
}

fn is_wayland_session(error: &AdapterError) -> bool {
    error
        .details
        .as_ref()
        .and_then(|details| details["cause"].as_str())
        == Some(Cause::WaylandSession.as_str())
}

fn settle(
    world: &impl OpWorld,
    client: u32,
    write: &WindowWrite,
    deadline: Deadline,
) -> (Verdict, Option<WindowFacts>) {
    let limit = deadline.capped(SETTLE_BUDGET);
    loop {
        let mut observed = world.facts(client).ready();
        let at_limit = limit.is_expired();
        let verdict = match observed {
            Some(facts) => judge(write, &facts, at_limit),
            None if at_limit => Verdict::Mismatch,
            None => Verdict::Pending,
        };
        match verdict {
            Verdict::Satisfied if matches!(write, WindowWrite::MoveResize { .. }) => {
                if limit.remaining() < CONFIRM_PAUSE {
                    return (Verdict::Mismatch, observed);
                }
                let Some(first) = observed else {
                    return (Verdict::Mismatch, None);
                };
                let (stable, latest) = confirm_rectangle(world, client, first, limit);
                observed = latest;
                match observed {
                    Some(facts) if stable && judge(write, &facts, true) == Verdict::Satisfied => {
                        return (Verdict::Satisfied, Some(facts));
                    }
                    _ if limit.is_expired() => return (Verdict::Mismatch, observed),
                    _ => {}
                }
            }
            Verdict::Pending => {}
            _ => return (verdict, observed),
        }
        std::thread::sleep(POLL.min(limit.remaining()));
    }
}

fn apply(
    world: &impl OpWorld,
    win: &WindowInfo,
    client: u32,
    write: &WindowWrite,
    deadline: Deadline,
) -> Result<(), AdapterError> {
    if *write == WindowWrite::SetMaximized(true) {
        remember_place(world, win, client);
    }
    let before = if is_resize(write) {
        world.facts(client).ready().map(|facts| facts.client)
    } else {
        None
    };
    world.write(client, write).map_err(write_failed)?;
    let (verdict, observed) = settle(world, client, write, deadline);
    ensure_owned_after(world, win, client)?;
    let outcome = match verdict {
        Verdict::Satisfied => Ok(()),
        Verdict::Pending | Verdict::Mismatch => {
            let displays = world.displays();
            Err(unverified(write, observed.as_ref(), &displays))
        }
    };
    if let (Some(place), Some(facts)) = (before, observed)
        && holds_place(&place, &facts.client, &world.displays())
        && ((facts.client.x - place.x).abs() > POSITION_TOLERANCE
            || (facts.client.y - place.y).abs() > POSITION_TOLERANCE)
    {
        let _ = move_client(world, win, client, place, deadline);
    }
    outcome.map_err(|error| reobserve(world, client, error))
}

fn reobserve(world: &impl OpWorld, client: u32, mut error: AdapterError) -> AdapterError {
    let (ControlRead::Ready(facts), Some(observed)) = (
        world.facts(client),
        error
            .details
            .as_mut()
            .and_then(|details| details.get_mut("observed"))
            .filter(|observed| observed.is_object()),
    ) else {
        return error;
    };
    *observed = observed_of(Some(&facts));
    error
}

fn dispatch(
    world: &impl OpWorld,
    win: &WindowInfo,
    op: &WindowOp,
    policy: InteractionPolicy,
    deadline: Deadline,
) -> Result<(Option<Value>, bool), AdapterError> {
    let write = requested(op)?;
    ensure_owned_before(world, win)?;
    if world.stopped(win.pid.get()) {
        return Err(AdapterError::app_unresponsive(&win.app)
            .with_disposition(DeliverySemantics::not_delivered()));
    }
    let (client, shadow) = match locate(world, win) {
        Ok(located) => located,
        Err(error) if is_wayland_session(&error) => {
            return match world.foreign_op(win, op) {
                Some(done) => done.map(|sent| (None, sent)),
                None => Err(error),
            };
        }
        Err(error) => return Err(error),
    };
    if deadline.is_expired() {
        return Err(deadline
            .timeout_error()
            .with_disposition(DeliverySemantics::not_delivered()));
    }
    if matches!(op, WindowOp::Maximize | WindowOp::Resize { .. }) {
        capability::ensure_window_capability(world.allowed(client), op)?;
    }
    let done = match write {
        Some(write) => apply(world, win, client, &to_client(write, shadow), deadline),
        None => restoring::restore(world, win, client, policy, deadline),
    };
    done.map(|()| {
        (
            match op {
                WindowOp::Resize { .. } => world
                    .facts(client)
                    .ready()
                    .map(|facts| visible_of(observed_of(Some(&facts)), shadow)),
                _ => None,
            },
            true,
        )
    })
    .map_err(|error| to_visible(error, shadow))
}

fn run(
    world: &impl OpWorld,
    win: &WindowInfo,
    op: &WindowOp,
    policy: InteractionPolicy,
    deadline: Deadline,
) -> Result<OperationReport, AdapterError> {
    let dispatched = dispatch(world, win, op, policy, deadline);
    let observed = dispatched
        .as_ref()
        .ok()
        .and_then(|(value, _)| value.clone());
    let satisfied = dispatched.as_ref().is_ok_and(|(_, sent)| !sent);
    let mut report = OperationReport::from_window_dispatch(
        win,
        op,
        super::window_report::window_readback(op),
        dispatched.map(drop),
    )?;
    if satisfied {
        return Ok(OperationReport::satisfied_without_delivery(
            report.result.action,
            report.target,
        ));
    }
    if let (Some(observed), Some(Value::Object(details))) =
        (observed, report.result.details.as_mut())
    {
        details.insert("observed".to_owned(), observed);
    }
    Ok(report)
}

pub(crate) fn window_op(
    bus: &SharedBus,
    win: &WindowInfo,
    op: WindowOp,
    policy: InteractionPolicy,
    lease: &InteractionLease,
) -> Result<OperationReport, AdapterError> {
    OperationTarget::for_window(win)?;
    let deadline = lease.deadline();
    run(&Live::new(bus, win, deadline)?, win, &op, policy, deadline)
}

#[path = "window_op_capability.rs"]
mod capability;
#[path = "window_op_hold.rs"]
mod hold;
#[path = "window_op_live.rs"]
mod live;
#[path = "window_op_owner.rs"]
mod owner;
#[path = "window_op_refuse.rs"]
mod refuse;
#[path = "window_op_restore.rs"]
mod restoring;
pub(in crate::system) mod window_op_shadow;
pub(in crate::system) mod window_op_verdict;
#[path = "window_place.rs"]
mod window_place;

#[cfg(test)]
#[path = "window_op_tests.rs"]
mod tests;
