use agent_desktop_core::ShortcutState;

use crate::tree::Field;
use crate::tree::properties::field::{AttributeRead, non_blank};

/// The shortcut state a node publishes. The accessible `keyshortcuts`
/// attribute wins when present; otherwise the toolkit's `Action.GetKeyBinding`
/// answer is normalized. GTK's `<Primary>` spelling means Control on this
/// platform, and its menu-item binding is `A;B;C` with the accelerator last.
pub(crate) fn shortcut(attributes: &AttributeRead, key_binding: &Field<String>) -> ShortcutState {
    if let Some(text) = non_blank(attributes, "keyshortcuts") {
        return normalize(text);
    }
    match key_binding.non_blank() {
        Some(text) => normalize(text),
        None => ShortcutState::Absent,
    }
}

fn normalize(raw: &str) -> ShortcutState {
    let text = raw.trim();
    if text.is_empty() {
        return ShortcutState::Absent;
    }
    let (candidate, raw_fallback) = match gtk_keybinding(text) {
        Some(accelerator) => {
            let accelerator = accelerator.trim();
            if accelerator.is_empty() {
                return ShortcutState::Raw(text.to_owned());
            }
            (accelerator, accelerator)
        }
        None => (text, text),
    };
    let candidate = gtk_accelerator(candidate).unwrap_or_else(|| candidate.to_owned());
    ShortcutState::resolve(
        &candidate,
        Some(raw_fallback),
        "super",
        |key| crate::input::keyboard::key_names::keysym_for_key(key).is_ok(),
        crate::input::blocked_combo::is_blocked,
    )
}

/// GTK's menu-item action keybinding is `widget;menubar_path;accelerator`.
fn gtk_keybinding(text: &str) -> Option<&str> {
    let mut fields = text.split(';');
    let _widget = fields.next()?;
    let _path = fields.next()?;
    let accelerator = fields.next()?;
    fields.next().is_none().then_some(accelerator)
}

fn gtk_accelerator(text: &str) -> Option<String> {
    if !text.starts_with('<') {
        return None;
    }
    let mut rest = text;
    let mut modifiers = Vec::new();
    while let Some(after) = rest.strip_prefix('<') {
        let (name, tail) = after.split_once('>')?;
        modifiers.push(gtk_modifier(name)?);
        rest = tail;
    }
    if modifiers.is_empty() || rest.is_empty() {
        return None;
    }
    Some(format!("{}+{rest}", modifiers.join("+")))
}

fn gtk_modifier(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "primary" | "control" | "ctrl" => Some("ctrl"),
        "shift" => Some("shift"),
        "alt" | "mod1" => Some("alt"),
        "meta" | "super" | "mod4" => Some("super"),
        _ => None,
    }
}

#[cfg(test)]
#[path = "shortcut_tests.rs"]
mod tests;
