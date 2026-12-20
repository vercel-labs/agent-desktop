use agent_desktop_core::{CursorOverlayControl, CursorPhase, Point, Rect};
use serde_json::{Value, json};

/// The most characters of a label the extension is sent; it refuses a longer
/// one whole.
const LABEL_CHARS: usize = 120;

fn point(at: &Point) -> Value {
    json!({"x": at.x, "y": at.y})
}

fn rect(at: &Rect) -> Value {
    json!({"x": at.x, "y": at.y, "width": at.width, "height": at.height})
}

fn phase(phase: CursorPhase) -> &'static str {
    match phase {
        CursorPhase::Travel => "travel",
        CursorPhase::Drag => "drag",
        CursorPhase::Effect => "effect",
        CursorPhase::Caret => "caret",
        CursorPhase::CaretFollow => "caret_follow",
    }
}

fn action(control: &CursorOverlayControl) -> &'static str {
    match control {
        CursorOverlayControl::Enable { .. } => "enable",
        CursorOverlayControl::Present { .. } => "present",
        CursorOverlayControl::Hide { .. } => "hide",
        CursorOverlayControl::Show { .. } => "show",
        CursorOverlayControl::Disable { .. } => "disable",
    }
}

/// The request the extension plays for `control`, built from typed fields
/// only: colours go as three fractions and never as text a style sheet would
/// parse, points and rectangles as numbers, the travel and dwell as whole
/// milliseconds and a label cut to [`LABEL_CHARS`].
pub(crate) fn cursor_request(control: &CursorOverlayControl) -> String {
    let mut request = json!({"action": action(control), "session": control.session_id()});
    if !control.is_disable() {
        request["agent"] = json!(control.agent_id());
    }
    if let Some(style) = control.style() {
        request["style"] = json!({
            "fill": style.fill_rgb(),
            "rim": style.rim_rgb(),
            "accent": style.accent_rgb(),
            "size": style.size(),
        });
    }
    if let Some(label) = control.label().filter(|label| !label.is_empty()) {
        request["label"] = json!(label.chars().take(LABEL_CHARS).collect::<String>());
    }
    if let CursorOverlayControl::Present {
        instruction,
        motion,
        ..
    } = control
    {
        request["phase"] = json!(phase(instruction.phase()));
        request["to"] = point(instruction.destination());
        if let Some(from) = instruction.drag_from() {
            request["from"] = point(from);
        }
        if let Some(target) = instruction.target() {
            request["target"] = rect(target);
        }
        request["travel_ms"] = json!(motion.travel_ms().1);
        request["dwell_ms"] = json!(motion.dwell_ms());
    }
    request.to_string()
}

/// Holds every drawn cursor off the stage for at most `bound_ms`.
pub(crate) fn hold(hold_id: &str, bound_ms: u128) -> String {
    json!({"action": "hold", "holdId": hold_id, "hold_ms": bound_ms}).to_string()
}

/// Ends a hold.
pub(crate) fn release(hold_id: &str) -> String {
    json!({"action": "release", "holdId": hold_id}).to_string()
}

#[cfg(test)]
#[path = "cursor_request_tests.rs"]
mod tests;
