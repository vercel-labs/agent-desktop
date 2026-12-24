//! The Dock's full-display window, which the covering check must see through.
//!
//! The Dock draws its bar inside one window that spans the whole display, on
//! the Dock level. That window has alpha 1 and lets a click through everywhere
//! except at the bar, and the window list says none of that. Counting it whole
//! refuses every point of the display; skipping it whole would admit a point
//! under the bar. So the bar is located through the Dock's accessibility tree.
//!
//! A point counts as covered unless every read proves otherwise: the window is
//! on the Dock level, spans exactly one display and belongs to the process that
//! presents the Dock surface; the Dock answers that no element of it is at the
//! point; its tree holds only bar lists inside this display; and the point is
//! clear of the bar and of the strip between the bar and the screen edge, which
//! takes clicks although no element is there.

use std::cell::OnceCell;

use accessibility_sys::kAXErrorNoValue;
use agent_desktop_core::{Deadline, Point, Rect, SnapshotSurface};

use super::cg_window_listing::DOCK_WINDOW_LEVEL;
use super::stack_window::StackWindow;
use crate::system::display::list_displays_impl;
use crate::system::process::process_identity::to_pid_t;
use crate::tree::element_bounds::read_bounds_with_deadline;
use crate::tree::properties::ax_ipc;
use crate::tree::shell_surface::resolve_surface;
use crate::tree::{AXElement, element_for_pid, surface_read};

/// Answers for one click. The Dock's process is looked up at most once, and
/// only when a window has the shape of the Dock's; the bar is read every time.
pub(crate) struct DockBackdrop {
    deadline: Deadline,
    pid: OnceCell<Option<i32>>,
}

/// The role and frame of one top-level element of the Dock.
type DockChild = (Option<String>, Option<Rect>);

impl DockBackdrop {
    pub(crate) fn new(deadline: Deadline) -> Self {
        Self {
            deadline,
            pid: OnceCell::new(),
        }
    }

    /// Whether `window` is proven to be the Dock's backdrop letting a click at
    /// `point` through.
    pub(crate) fn lets_through(&self, window: &StackWindow, point: &Point) -> bool {
        proves_clear(
            window,
            point,
            || self.displays(),
            || self.dock_pid(),
            || self.error_at(window.pid, point),
            || self.children(window.pid),
        )
    }

    fn displays(&self) -> Option<Vec<Rect>> {
        let displays = list_displays_impl(self.deadline).ok()?;
        Some(displays.iter().map(|display| display.bounds).collect())
    }

    fn dock_pid(&self) -> Option<i32> {
        *self.pid.get_or_init(|| {
            let dock = resolve_surface(SnapshotSurface::Dock, self.deadline).ok()?;
            to_pid_t(dock.pid).ok()
        })
    }

    fn error_at(&self, pid: i32, point: &Point) -> i32 {
        let (error, hit) = ax_ipc::element_at_position(
            &element_for_pid(pid),
            (point.x as f32, point.y as f32),
            self.deadline,
        );
        drop(AXElement(hit));
        error
    }

    fn children(&self, pid: i32) -> Option<Vec<DockChild>> {
        let dock = element_for_pid(pid);
        let children = surface_read::elements(&dock, "AXChildren", self.deadline).ok()?;
        Some(
            children
                .iter()
                .map(|child| {
                    let role = surface_read::string(child, "AXRole", self.deadline);
                    let bounds = read_bounds_with_deadline(child, self.deadline);
                    (role.ok().flatten(), bounds.ok().flatten())
                })
                .collect(),
        )
    }
}

/// The whole decision. Reads run in this order and only while the answer is
/// open, and a read that failed proves nothing. Of the errors for the point,
/// only `kAXErrorNoValue` says the Dock looked and found no element.
fn proves_clear(
    window: &StackWindow,
    point: &Point,
    displays: impl FnOnce() -> Option<Vec<Rect>>,
    dock_pid: impl FnOnce() -> Option<i32>,
    error_at_point: impl FnOnce() -> i32,
    children: impl FnOnce() -> Option<Vec<DockChild>>,
) -> bool {
    window.layer == DOCK_WINDOW_LEVEL
        && displays().is_some_and(|displays| {
            let spanned = displays.iter().filter(|display| **display == window.bounds);
            spanned.count() == 1
        })
        && dock_pid() == Some(window.pid)
        && error_at_point() == kAXErrorNoValue
        && children().is_some_and(|children| {
            !children.is_empty()
                && children
                    .iter()
                    .all(|child| is_bar_clear_of(child, &window.bounds, point))
        })
}

/// Whether `child` is a bar inside `display` that does not reach `point`, with
/// the bar grown on every side by its distance to the edge it is attached to:
/// the bottom for a horizontal bar, the nearer side for a vertical one.
fn is_bar_clear_of(child: &DockChild, display: &Rect, point: &Point) -> bool {
    let (Some("AXList"), Some(bar)) = (child.0.as_deref(), child.1) else {
        return false;
    };
    let left = bar.x - display.x;
    let top = bar.y - display.y;
    let right = display.width - left - bar.width;
    let bottom = display.height - top - bar.height;
    let gap = if bar.width >= bar.height {
        bottom
    } else {
        left.min(right)
    };
    let grown = Rect {
        x: bar.x - gap,
        y: bar.y - gap,
        width: bar.width + 2.0 * gap,
        height: bar.height + 2.0 * gap,
    };
    [left, top, right, bottom].iter().all(|gap| *gap >= 0.0) && !grown.contains(point)
}

#[cfg(test)]
#[path = "dock_backdrop_tests.rs"]
mod tests;
