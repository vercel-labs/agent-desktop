use serde_json::Value;

use crate::tree::Extents;

const MAX_WINDOWS: usize = 4096;
const MAX_TITLE_BYTES: usize = 4096;
const MAX_COORDINATE: i64 = 1 << 20;

/// One window as GNOME Shell manages it, in the stage's logical coordinates.
/// `frame` is the edge of the window without any client-side shadow;
/// `buffer` is the whole surface the client draws, shadow included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShellWindow {
    pub(crate) pid: u32,
    pub(crate) title: String,
    pub(crate) wayland: bool,
    pub(crate) minimized: bool,
    pub(crate) frame: Extents,
    pub(crate) buffer: Extents,
}

fn coordinate(rect: &Value, name: &str) -> Option<i32> {
    let value = rect.get(name)?.as_i64()?;
    i32::try_from(value)
        .ok()
        .filter(|_| value.abs() <= MAX_COORDINATE)
}

fn rect_of(rect: &Value) -> Option<Extents> {
    Some(Extents {
        x: coordinate(rect, "x")?,
        y: coordinate(rect, "y")?,
        width: coordinate(rect, "width").filter(|size| *size >= 0)?,
        height: coordinate(rect, "height").filter(|size| *size >= 0)?,
    })
}

/// `None` when the window's fields are the wrong shape or type; `Some(None)`
/// when it is well formed but out of bounds, which drops that window only.
fn window_of(window: &Value) -> Option<Option<ShellWindow>> {
    let pid = window.get("pid")?.as_u64().filter(|pid| *pid > 0)?;
    let title = window.get("title")?.as_str()?;
    let shell_window = ShellWindow {
        pid: u32::try_from(pid).ok()?,
        title: title.to_owned(),
        wayland: window.get("wayland")?.as_bool()?,
        minimized: window.get("minimized")?.as_bool()?,
        frame: rect_of(window.get("frame")?)?,
        buffer: rect_of(window.get("buffer")?)?,
    };
    Some((title.len() <= MAX_TITLE_BYTES).then_some(shell_window))
}

/// The extension's `ListWindows` reply, rebuilt from validated fields only.
/// A reply that is not a bounded list of windows with a positive process id,
/// a title, whole-number rectangles of non-negative size within the stage's
/// range and the right type for every field is refused whole, so no field of
/// a malformed reply places anything. A window whose title is over the limit,
/// which any process can set, is dropped alone and never vetoes the others.
pub(crate) fn parse_windows(json: &str) -> Option<Vec<ShellWindow>> {
    let Value::Array(windows) = serde_json::from_str::<Value>(json).ok()? else {
        return None;
    };
    if windows.len() > MAX_WINDOWS {
        return None;
    }
    let parsed = windows.iter().map(window_of).collect::<Option<Vec<_>>>()?;
    Some(parsed.into_iter().flatten().collect())
}

/// Where the compositor put a native Wayland window: its visible frame, and
/// the rectangle its client's window coordinates start at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StagePlace {
    pub(crate) frame: Extents,
    pub(crate) space: Extents,
}

impl StagePlace {
    /// The client-side shadow around the visible frame inside the rectangle
    /// the window coordinates start at: left, top, right, bottom. A frame
    /// that starts at its own edge has none.
    pub(crate) fn shadow(self) -> Option<(i32, i32, i32, i32)> {
        let end = |origin: i32, size: i32| origin.checked_add(size);
        Some((
            self.frame.x.checked_sub(self.space.x)?,
            self.frame.y.checked_sub(self.space.y)?,
            end(self.space.x, self.space.width)?
                .checked_sub(end(self.frame.x, self.frame.width)?)?,
            end(self.space.y, self.space.height)?
                .checked_sub(end(self.frame.y, self.frame.height)?)?,
        ))
    }
}

/// The place of the one native Wayland window of process `pid` titled
/// `title` whose frame or buffer has `size`.
///
/// A toolkit measures window coordinates from the visible frame (GTK 4) or
/// from its whole surface, client-side shadow included (GTK 3, Qt,
/// Chromium), and the accessible frame's own size says which: the rectangle
/// of the same size is the one its coordinates start from. Several matching
/// windows, or none, give `None`, so a frame is never placed on a guess. A
/// minimized window still counts as a match, so a visible window's place is
/// never lent to a minimized twin; the match itself is then refused.
/// Xwayland windows are never matched: their clients report X11
/// coordinates, which the X11 reads place.
pub(crate) fn stage_place(
    windows: &[ShellWindow],
    pid: u32,
    title: &str,
    size: (i32, i32),
) -> Option<StagePlace> {
    if size.0 <= 0 || size.1 <= 0 {
        return None;
    }
    let mut found = windows
        .iter()
        .filter(|window| window.wayland && window.pid == pid && window.title == title)
        .filter_map(|window| {
            [window.frame, window.buffer]
                .into_iter()
                .find(|space| (space.width, space.height) == size)
                .map(|space| (window, space))
        });
    let (window, space) = found.next()?;
    let place = StagePlace {
        frame: window.frame,
        space,
    };
    let inside = place
        .shadow()
        .is_some_and(|(left, top, right, bottom)| left.min(top).min(right).min(bottom) >= 0);
    (found.next().is_none() && !window.minimized && inside).then_some(place)
}

#[cfg(test)]
#[path = "shell_window_tests.rs"]
mod tests;
