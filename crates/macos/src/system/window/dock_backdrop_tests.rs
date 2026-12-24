use super::*;
use accessibility_sys::{kAXErrorCannotComplete, kAXErrorSuccess};
use std::cell::Cell;

const DOCK: i32 = 20;

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// Measured on macOS 26.6.2: the Dock's window spans the display, its bar's
/// list is 922x52 at (819, 1378), and WindowServer gives the Dock clicks at
/// x 820..=1741 from y 1384 down to the last row, 1439.
const DISPLAY: fn() -> Rect = || rect(0.0, 0.0, 2560.0, 1440.0);
const BAR: fn() -> Rect = || rect(819.0, 1378.0, 922.0, 52.0);

/// What the live reads answer; the default is the measured, unobstructed Dock.
struct Reads {
    window: StackWindow,
    displays: Option<Vec<Rect>>,
    dock_pid: Option<i32>,
    error_at_point: i32,
    children: Option<Vec<DockChild>>,
}

impl Default for Reads {
    fn default() -> Self {
        Self {
            window: StackWindow {
                pid: DOCK,
                window_number: 23,
                layer: 20,
                bounds: DISPLAY(),
                visible: true,
                alpha: 1.0,
            },
            displays: Some(vec![DISPLAY(), rect(2560.0, 51.0, 1512.0, 982.0)]),
            dock_pid: Some(DOCK),
            error_at_point: kAXErrorNoValue,
            children: Some(vec![list(BAR())]),
        }
    }
}

fn list(bounds: Rect) -> DockChild {
    (Some("AXList".into()), Some(bounds))
}

impl Reads {
    fn with_bar(bar: Rect) -> Self {
        Self {
            children: Some(vec![list(bar)]),
            ..Self::default()
        }
    }

    fn clear_at(self, x: f64, y: f64) -> bool {
        proves_clear(
            &self.window,
            &Point { x, y },
            || self.displays,
            || self.dock_pid,
            || self.error_at_point,
            || self.children,
        )
    }

    fn clear(self) -> bool {
        self.clear_at(1280.0, 700.0)
    }
}

#[test]
fn a_point_away_from_the_bar_is_clear() {
    for (x, y) in [(1280.0, 700.0), (300.0, 300.0), (5.0, 1435.0)] {
        assert!(Reads::default().clear_at(x, y), "{x},{y}");
    }
}

#[test]
fn every_point_the_bar_takes_clicks_at_is_covered_down_to_the_screen_edge() {
    for (x, y) in [
        (1280.0, 1384.0),
        (1280.0, 1432.0),
        (1280.0, 1439.0),
        (820.0, 1439.0),
        (1741.0, 1404.0),
    ] {
        assert!(!Reads::default().clear_at(x, y), "{x},{y}");
    }
}

#[test]
fn a_window_that_is_not_shaped_like_the_backdrop_is_covering() {
    for layer in [0, 19, 21, 25, 101] {
        let mut reads = Reads::default();
        reads.window.layer = layer;
        assert!(!reads.clear(), "layer {layer}");
    }
    for bounds in [
        rect(0.0, 0.0, 2560.0, 1439.0),
        rect(0.0, 0.0, 4072.0, 1440.0),
    ] {
        let mut reads = Reads::default();
        reads.window.bounds = bounds;
        assert!(!reads.clear(), "{bounds:?}");
    }
}

#[test]
fn two_displays_with_the_same_frame_leave_the_backdrop_unproven() {
    let reads = Reads {
        displays: Some(vec![DISPLAY(), DISPLAY()]),
        ..Reads::default()
    };
    assert!(!reads.clear());
}

#[test]
fn an_ordinary_window_is_judged_without_any_read() {
    let mut window = Reads::default().window;
    window.layer = 0;
    let reads = Cell::new(0);
    let read = || reads.set(reads.get() + 1);
    let clear = proves_clear(
        &window,
        &Point { x: 1.0, y: 1.0 },
        || {
            read();
            None
        },
        || {
            read();
            None
        },
        || {
            read();
            kAXErrorNoValue
        },
        || {
            read();
            None
        },
    );
    assert!(!clear);
    assert_eq!(reads.get(), 0);
}

#[test]
fn another_process_or_an_unknown_dock_is_covering() {
    for dock_pid in [Some(DOCK + 1), None] {
        let reads = Reads {
            dock_pid,
            ..Reads::default()
        };
        assert!(!reads.clear(), "{dock_pid:?}");
    }
}

#[test]
fn a_hit_or_a_failed_hit_test_is_covering() {
    for error_at_point in [kAXErrorSuccess, kAXErrorCannotComplete] {
        let reads = Reads {
            error_at_point,
            ..Reads::default()
        };
        assert!(!reads.clear(), "{error_at_point}");
    }
}

#[test]
fn a_dock_that_cannot_be_read_or_shows_more_than_a_bar_is_covering() {
    let unread_displays = Reads {
        displays: None,
        ..Reads::default()
    };
    assert!(!unread_displays.clear());
    for children in [
        None,
        Some(vec![]),
        Some(vec![(None, Some(BAR()))]),
        Some(vec![(Some("AXList".into()), None)]),
        Some(vec![list(BAR()), (Some("AXGroup".into()), Some(BAR()))]),
    ] {
        let label = format!("{children:?}");
        let reads = Reads {
            children,
            ..Reads::default()
        };
        assert!(!reads.clear(), "{label}");
    }
}

#[test]
fn a_bar_that_is_not_inside_this_display_is_covering() {
    for bar in [
        rect(3000.0, 970.0, 600.0, 52.0),
        rect(819.0, 1445.0, 922.0, 52.0),
        rect(819.0, 1420.0, 922.0, 52.0),
    ] {
        assert!(!Reads::with_bar(bar).clear(), "{bar:?}");
    }
}

#[test]
fn a_full_width_bar_still_covers_the_strip_below_it() {
    let bar = rect(2.0, 1378.0, 2556.0, 52.0);
    assert!(!Reads::with_bar(bar).clear_at(1280.0, 1439.0));
}

#[test]
fn a_bar_on_either_side_covers_the_strip_to_its_own_edge() {
    let left = rect(10.0, 300.0, 52.0, 800.0);
    let right = rect(2498.0, 300.0, 52.0, 800.0);
    assert!(!Reads::with_bar(left).clear_at(0.0, 700.0));
    assert!(Reads::with_bar(left).clear_at(100.0, 700.0));
    assert!(!Reads::with_bar(right).clear_at(2559.0, 700.0));
    assert!(Reads::with_bar(right).clear_at(2400.0, 700.0));
}
