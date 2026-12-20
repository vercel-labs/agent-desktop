use serde_json::{Value, json};

use crate::tree::Extents;

pub(crate) const MAX_QUERIES: usize = 4096;
const MAX_TITLE_BYTES: usize = 4096;
const MAX_COORDINATE: i64 = 1 << 20;
const TOKEN_HEX_BYTES: usize = 64;

/// One native Wayland window the CLI asks the extension to place, as observed
/// from AT-SPI: the process, the title and the frame's size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlaceQuery {
    pub(crate) pid: u32,
    pub(crate) title: String,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

impl PlaceQuery {
    pub(crate) fn new(pid: u32, title: String, width: i32, height: i32) -> Option<Self> {
        (pid > 0
            && width > 0
            && height > 0
            && i64::from(width) <= MAX_COORDINATE
            && i64::from(height) <= MAX_COORDINATE
            && title.len() <= MAX_TITLE_BYTES)
            .then_some(Self {
                pid,
                title,
                width,
                height,
            })
    }
}

/// The bounded JSON request the extension accepts for its `PlaceWindows`
/// method.
pub(crate) fn queries_json(queries: &[PlaceQuery]) -> Option<String> {
    if queries.len() > MAX_QUERIES {
        return None;
    }
    let values: Vec<Value> = queries
        .iter()
        .map(|query| {
            json!({
                "pid": query.pid,
                "title": query.title,
                "width": query.width,
                "height": query.height,
            })
        })
        .collect();
    Some(Value::Array(values).to_string())
}

/// Whether `token` is a 32-byte secret written as lowercase hexadecimal.
pub(crate) fn valid_token(token: &str) -> bool {
    token.len() == TOKEN_HEX_BYTES
        && token
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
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
    /// the window coordinates start at: left, top, right, bottom, or `None`
    /// when the frame extends outside it.
    pub(crate) fn shadow(self) -> Option<(i32, i32, i32, i32)> {
        let end = |origin: i32, size: i32| origin.checked_add(size);
        let shadow = (
            self.frame.x.checked_sub(self.space.x)?,
            self.frame.y.checked_sub(self.space.y)?,
            end(self.space.x, self.space.width)?
                .checked_sub(end(self.frame.x, self.frame.width)?)?,
            end(self.space.y, self.space.height)?
                .checked_sub(end(self.frame.y, self.frame.height)?)?,
        );
        (shadow.0.min(shadow.1).min(shadow.2).min(shadow.3) >= 0).then_some(shadow)
    }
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

fn place_of(value: &Value) -> Option<Option<StagePlace>> {
    if value.is_null() {
        return Some(None);
    }
    let place = StagePlace {
        frame: rect_of(value.get("frame")?)?,
        space: rect_of(value.get("space")?)?,
    };
    Some(place.shadow().map(|_| place))
}

/// The extension's `PlaceWindows` reply, rebuilt from validated fields only.
/// The reply must hold exactly one entry per query; a malformed entry refuses
/// the whole reply, while a valid frame outside its buffer places nothing.
pub(crate) fn parse_places(json: &str, expected: usize) -> Option<Vec<Option<StagePlace>>> {
    let Value::Array(places) = serde_json::from_str::<Value>(json).ok()? else {
        return None;
    };
    if expected > MAX_QUERIES || places.len() != expected {
        return None;
    }
    places.iter().map(place_of).collect()
}

#[cfg(test)]
#[path = "shell_window_tests.rs"]
mod tests;
