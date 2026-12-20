use crate::NodeDescriptor;
use crate::input::key_combo::KeyCombo;

/// The explicit state of a node's shortcut: absent, one sendable chord, the
/// platform text when it is not one chord, or a blocked chord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortcutState {
    Absent,
    Raw(String),
    Blocked,
    Chord(String),
}

impl ShortcutState {
    /// Resolves one candidate. `raw` is the platform text for a platform
    /// candidate, or `None` for a chord already in the `press` vocabulary.
    pub fn resolve(
        text: &str,
        raw: Option<&str>,
        meta_name: &'static str,
        key_sendable: impl Fn(&str) -> bool,
        blocked: impl Fn(&KeyCombo) -> bool,
    ) -> Self {
        let raw = match raw {
            Some(raw) if raw.trim().is_empty() => return Self::Absent,
            Some(raw) => Some(raw.trim()),
            None => None,
        };
        let text = text.trim();
        if text.is_empty() {
            return Self::Absent;
        }
        let fallback =
            |raw: Option<&str>| raw.map_or(Self::Absent, |raw| Self::Raw(raw.to_owned()));
        if text.chars().any(|c| c.is_whitespace() || c == ',') {
            return fallback(raw);
        }
        let Some(mut combo) = parse(text) else {
            return fallback(raw);
        };
        if raw.is_some() {
            combo.key = key_name(&combo.key);
        }
        if !key_sendable(&combo.key) {
            return fallback(raw);
        }
        if blocked(&combo) {
            return Self::Blocked;
        }
        Self::Chord(combo.to_shortcut(meta_name))
    }

    /// Writes the published state to a node's descriptor.
    pub fn apply_to(self, descriptor: &mut NodeDescriptor) {
        match self {
            Self::Raw(raw) => descriptor.shortcut_raw = Some(raw),
            Self::Chord(chord) => descriptor.shortcut = Some(chord),
            Self::Absent | Self::Blocked => {}
        }
    }
}

fn parse(text: &str) -> Option<KeyCombo> {
    KeyCombo::parse(&text.to_lowercase()).ok()
}

fn key_name(key: &str) -> String {
    match key {
        "esc" => "escape",
        "enter" => "return",
        "del" | "delete" => "forwarddelete",
        "backspace" => "delete",
        "spacebar" => "space",
        "bracketleft" => "leftbracket",
        "bracketright" => "rightbracket",
        "page_up" | "prior" => "pageup",
        "page_down" | "next" => "pagedown",
        "apostrophe" => "quote",
        other => other,
    }
    .to_owned()
}

#[cfg(test)]
#[path = "shortcut_tests.rs"]
mod tests;
