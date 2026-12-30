//! The element under a point, read until the answer stops changing.
//!
//! A Chromium page answers a hit test from its last known result and works out
//! the exact element afterward, so the first answer for a new point can name
//! another element although the page did not change. Acting on that answer
//! reads the wrong element, and comparing it with a later one reports a change
//! that never happened.

use agent_desktop_core::{Deadline, Point};
use std::time::Duration;

use crate::tree::hit_test::hit_at_position;
use crate::tree::{AXElement, element_for_pid, same_element};

/// Long enough for the exact answer to replace the first one.
const SETTLE_GAP: Duration = Duration::from_millis(30);
const MAX_READS: usize = 4;

pub(super) fn settled_hit(pid: i32, screen: &Point, deadline: Deadline) -> Option<AXElement> {
    let app = element_for_pid(pid);
    settle(
        || hit_at_position(&app, screen, deadline),
        || std::thread::sleep(SETTLE_GAP.min(deadline.remaining())),
    )
}

/// Returns the first answer that two reads in a row agree on. A page that keeps
/// changing yields the last answer, and the check before each press compares
/// the target again.
fn settle(
    mut read: impl FnMut() -> Option<AXElement>,
    mut wait: impl FnMut(),
) -> Option<AXElement> {
    let mut last = read();
    for _ in 1..MAX_READS {
        wait();
        let next = read();
        let agrees = match (&last, &next) {
            (Some(last), Some(next)) => same_element(last, next),
            (None, None) => true,
            _ => false,
        };
        last = next;
        if agrees {
            break;
        }
    }
    last
}

#[cfg(test)]
#[path = "window_click_hit_tests.rs"]
mod tests;
