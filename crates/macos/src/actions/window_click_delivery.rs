//! Posts the PID-targeted click: one pointer move, then each button press,
//! asking again before every press whether it still lands where it was approved.

use agent_desktop_core::{AdapterError, Deadline, ErrorCode, MouseEvent, MouseEventKind};
use core_graphics::event::{CGEventType, EventField};
use std::time::Duration;

use super::DeliveryTracker;
use crate::input::mouse::window_click_pid::WindowClickRoute;
use crate::input::mouse::{
    create_event_with_source, down_type, ensure_budget, event_flags, event_source, sleep_bounded,
    to_cg_button, up_type,
};
use crate::tree::{AXElement, same_element};

const PRESS_HOLD: Duration = Duration::from_millis(10);
const REPEAT_GAP: Duration = Duration::from_millis(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Post {
    Move,
    /// The press and release of the click with this one-based count.
    Click(u32),
}

pub(super) fn deliver(
    route: &WindowClickRoute,
    event: &MouseEvent,
    deadline: Deadline,
    recheck: impl FnMut() -> Result<(), AdapterError>,
    admit: impl FnMut() -> Result<(), AdapterError>,
) -> Result<(), AdapterError> {
    let MouseEventKind::Click { count } = event.kind else {
        return Err(AdapterError::new(
            ErrorCode::InvalidArgs,
            "Window input requires a mouse click",
        )
        .unsent());
    };
    let source = event_source()?;
    let cg_button = to_cg_button(&event.button);
    let (down_type, up_type) = (down_type(&event.button), up_type(&event.button));
    let flags = event_flags(&event.modifiers);
    let make = |event_type| {
        create_event_with_source(&source, event_type, route.screen(), cg_button, flags)
    };
    sequence(count, deadline, recheck, admit, |post| {
        let Post::Click(state) = post else {
            let moved = make(CGEventType::MouseMoved)?;
            route.stamp(&moved);
            moved.post_to_pid(route.pid());
            return Ok(());
        };
        let (down, up) = (make(down_type)?, make(up_type)?);
        for half in [&down, &up] {
            half.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, i64::from(state));
        }
        route.stamp(&down);
        down.post_to_pid(route.pid());
        std::thread::sleep(PRESS_HOLD.min(deadline.remaining()));
        route.stamp(&up);
        up.post_to_pid(route.pid());
        Ok(())
    })
}

/// The order of the checks and posts. The move lets the page react to a hover,
/// and each click lets it react to the one before, so `recheck` runs after that
/// wait and `admit` last. `post` fails only before it has sent anything. Once
/// the move is out, an error says so and counts the clicks that were sent.
pub(super) fn sequence(
    count: u32,
    deadline: Deadline,
    mut recheck: impl FnMut() -> Result<(), AdapterError>,
    mut admit: impl FnMut() -> Result<(), AdapterError>,
    mut post: impl FnMut(Post) -> Result<(), AdapterError>,
) -> Result<(), AdapterError> {
    let mut delivery = DeliveryTracker::default();
    admit()?;
    post(Post::Move)?;
    delivery.mark_delivered();
    let partial = |error: AdapterError, delivery: DeliveryTracker, clicks: u32| {
        delivery.annotate(error.with_details(serde_json::json!({
            "pointer_move_delivered": true,
            "clicks_delivered": clicks,
            "clicks_requested": count,
        })))
    };
    for state in 1..=count {
        sleep_bounded(deadline, REPEAT_GAP, delivery)
            .and_then(|()| recheck())
            .and_then(|()| admit())
            .and_then(|()| ensure_budget(deadline, delivery))
            .and_then(|()| post(Post::Click(state)))
            .map_err(|error| partial(error, delivery, state - 1))?;
        delivery.mark_delivered();
    }
    ensure_budget(deadline, delivery).map_err(|error| partial(error, delivery, count))
}

/// Refuses a press when the element under the point is no longer the one the
/// click was approved for, then asks the foreground policy again, because the
/// same element can have become one that shows a menu or opens a dialog. An
/// element equal to the approved one is in the same window and process.
pub(super) fn recheck_target(
    approved: &AXElement,
    hit_again: impl FnOnce() -> Option<AXElement>,
    refuse_foreground: impl FnOnce() -> Result<(), AdapterError>,
) -> Result<(), AdapterError> {
    if !hit_again().is_some_and(|hit| same_element(&hit, approved)) {
        return Err(AdapterError::new(
            ErrorCode::StaleRef,
            "The element under the point changed or could not be read before the click",
        )
        .with_suggestion("Read the window again before retrying")
        .with_details(serde_json::json!({ "kind": "target_changed" })));
    }
    refuse_foreground()
}

#[cfg(test)]
#[path = "window_click_delivery_tests.rs"]
mod tests;
