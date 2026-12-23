//! The formatting of a text node's content, read run by run.

use super::action_read::read_node_view;
use super::text_selection::{BusText, TextSource, readable};
use crate::system::SharedBus;
use agent_desktop_core::{
    AdapterError, Deadline, NativeHandle, TextStyle, TextStyleCollector, TextStyleRead,
    text_styles_unavailable,
};
use std::collections::HashMap;

type Attributes = HashMap<String, String>;

/// Reads up to `max_chars` code points from `offset`: the window's text in one
/// call, then one call for each run of formatting.
pub(crate) fn read_text_styles(
    bus: &SharedBus,
    handle: &NativeHandle,
    (offset, max_chars): (usize, usize),
    deadline: Deadline,
) -> Result<TextStyleRead, AdapterError> {
    let view = read_node_view(bus, handle, deadline)?;
    if !readable(view.secure(), view.interfaces()) {
        return Err(text_styles_unavailable());
    }
    let connection = bus.get(deadline)?.inner().clone();
    let mut source = BusText {
        connection: &connection,
        element: crate::tree::atspi_element(handle)?,
        deadline,
    };
    let total = source.character_count()?;
    let mut collector = TextStyleCollector::new(
        offset,
        max_chars,
        total.ok_or_else(text_styles_unavailable)?,
    );
    let Some(window) = collector.unread() else {
        return Ok(collector.finish());
    };
    let text: Vec<char> = source
        .call_text::<String>("GetText", (wire(window.start), wire(window.end)))?
        .ok_or_else(text_styles_unavailable)?
        .chars()
        .collect();
    while let Some(unread) = collector.unread() {
        let run = source
            .call_text::<(Attributes, i32, i32)>("GetAttributeRun", (wire(unread.start), true))
            .and_then(|run| run.ok_or_else(text_styles_unavailable));
        let (attributes, _, end) = match run {
            Ok(run) => run,
            Err(error) => return collector.stop(error),
        };
        let end = usize::try_from(end)
            .unwrap_or(unread.end)
            .clamp(unread.start + 1, unread.end);
        let run_text = text
            .iter()
            .skip(unread.start - window.start)
            .take(end - unread.start)
            .collect();
        collector.push(end, run_text, style(&attributes));
    }
    Ok(collector.finish())
}

fn wire(offset: usize) -> i32 {
    i32::try_from(offset).unwrap_or(i32::MAX)
}

fn style(attributes: &Attributes) -> TextStyle {
    let get = |key: &str| attributes.get(key).map(|value| value.trim());
    TextStyle {
        font_family: get("family-name").map(str::to_owned),
        font_size_pt: get("size").and_then(points),
        bold: get("weight").and_then(|weight| match weight {
            "bold" => Some(true),
            "normal" => Some(false),
            number => number.parse::<f64>().ok().map(|weight| weight >= 600.0),
        }),
        italic: get("style").and_then(|style| match style {
            "italic" | "oblique" => Some(true),
            "normal" => Some(false),
            _ => None,
        }),
        underline: get("underline").and_then(|line| match line {
            "none" => Some(false),
            "single" | "double" | "low" => Some(true),
            _ => None,
        }),
        strikethrough: get("strikethrough").and_then(|line| match line {
            "false" | "none" => Some(false),
            "true" | "single" | "double" | "bold" | "with /" | "with X" => Some(true),
            _ => None,
        }),
        color_hex: get("fg-color").and_then(color_hex),
        list_style: None,
        alignment: get("justification").and_then(|side| match side {
            "left" => Some("left"),
            "right" => Some("right"),
            "center" => Some("center"),
            "fill" => Some("justified"),
            _ => None,
        }),
    }
}

/// A size in points. GTK sends a size set by a text tag in Pango units, 1024 to
/// the point, and its default size in points; no font is 1024 points tall.
fn points(size: &str) -> Option<f64> {
    let size: f64 = size.trim_end_matches("pt").parse().ok()?;
    Some(if size >= 1024.0 { size / 1024.0 } else { size })
}

/// `r,g,b` as `#RRGGBB`. GTK sends 16-bit channels and other toolkits 8-bit
/// ones; an 8-bit color widened to 16 bits is always 0 or above 255, so the
/// largest channel tells the two apart.
fn color_hex(color: &str) -> Option<String> {
    let channels = color
        .split(',')
        .map(|channel| channel.trim().parse::<u16>().ok())
        .collect::<Option<Vec<_>>>()?;
    let [red, green, blue] = channels[..] else {
        return None;
    };
    let wide = red.max(green).max(blue) > 255;
    let byte = |channel: u16| if wide { channel / 257 } else { channel };
    Some(format!(
        "#{:02X}{:02X}{:02X}",
        byte(red),
        byte(green),
        byte(blue)
    ))
}

#[cfg(test)]
#[path = "text_styles_tests.rs"]
mod tests;
