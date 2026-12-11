#[cfg(target_os = "macos")]
mod imp {
    use crate::tree::AXElement;
    use crate::tree::properties::ax_ipc;
    use crate::tree::properties::cf_type::{
        borrowed_cf_number, borrowed_cf_string, created_cf_array,
    };
    use accessibility_sys::kAXErrorSuccess;
    use agent_desktop_core::Deadline;
    use core_foundation::{array::CFArray, base::TCFType, string::CFString};

    const MENU_ITEM_CMD_CHAR: &str = "AXMenuItemCmdChar";
    const MENU_ITEM_CMD_MODIFIERS: &str = "AXMenuItemCmdModifiers";
    const MENU_ITEM_CMD_VIRTUAL_KEY: &str = "AXMenuItemCmdVirtualKey";

    const MODIFIER_SHIFT: i64 = 1 << 0;
    const MODIFIER_OPTION: i64 = 1 << 1;
    const MODIFIER_CONTROL: i64 = 1 << 2;
    const MODIFIER_NO_COMMAND: i64 = 1 << 3;
    const SUPPORTED_MODIFIERS: i64 =
        MODIFIER_SHIFT | MODIFIER_OPTION | MODIFIER_CONTROL | MODIFIER_NO_COMMAND;

    /// Reads a menu item's bound key chord from the three `AXMenuItemCmd*`
    /// attributes in one batched accessibility call.
    ///
    /// A failed or partial read contributes nothing: the caller keeps the node
    /// and simply omits `shortcut`. Reading is one round trip regardless of how
    /// many of the three attributes resolve.
    pub(crate) fn read_menu_shortcut(element: &AXElement, deadline: Deadline) -> Option<String> {
        let names = [
            CFString::new(MENU_ITEM_CMD_CHAR),
            CFString::new(MENU_ITEM_CMD_MODIFIERS),
            CFString::new(MENU_ITEM_CMD_VIRTUAL_KEY),
        ];
        let refs = names
            .iter()
            .map(|name| name.as_concrete_TypeRef())
            .collect::<Vec<_>>();
        let array = CFArray::from_copyable(&refs);
        let (error, values) =
            ax_ipc::copy_multiple_attribute_values(element, array.as_concrete_TypeRef(), deadline);
        if error != kAXErrorSuccess {
            return None;
        }
        let values = created_cf_array(values)?;
        let mut items = values.into_iter();
        let char = items
            .next()
            .and_then(|item| borrowed_cf_string(item.as_concrete_TypeRef()))
            .map(|value| value.to_string())
            .unwrap_or_default();
        let modifiers = items
            .next()
            .and_then(|item| borrowed_cf_number(item.as_concrete_TypeRef()))
            .and_then(|value| value.to_i64());
        let virtual_key = items
            .next()
            .and_then(|item| borrowed_cf_number(item.as_concrete_TypeRef()))
            .and_then(|value| value.to_i64());
        format_shortcut(&char, modifiers, virtual_key)
    }

    /// Formats the raw `AXMenuItemCmd*` values into the `+`-joined chord the
    /// `press` command accepts, or `None` when nothing pressable is bound.
    ///
    /// The modifier word order is `ctrl`, `alt`, `shift`, then `cmd`, so the
    /// string reads the same way a person says the chord. Option is spelled
    /// `alt` because that is the name `press` parses; AppKit's own `opt` is
    /// rejected as an unknown modifier. Bit `1 << 3` means "no command key";
    /// without it `cmd` is implicit, which is how macOS reports the common
    /// case of a command-only shortcut. Any modifier bit outside those four
    /// (such as bit `1 << 4` for Fn/Globe) cannot be sent by `press`, so the
    /// shortcut is omitted rather than misreported with dropped modifiers.
    ///
    /// Layout-independent special virtual keys (`return`, `escape`, `delete`,
    /// arrows, `f1`-`f12`, etc.) take priority over `AXMenuItemCmdChar` because
    /// macOS often reports control, glyph, or Private Use Area characters next
    /// to them. Layout-dependent character keys come only from
    /// `AXMenuItemCmdChar` so non-US keyboard layouts (QWERTZ, AZERTY, JIS)
    /// are never overwritten with a US-ANSI virtual key name that `press`
    /// would resolve to a different physical key.
    pub(crate) fn format_shortcut(
        char: &str,
        modifiers: Option<i64>,
        virtual_key: Option<i64>,
    ) -> Option<String> {
        if char.is_empty() && virtual_key.is_none() {
            return None;
        }
        let modifiers = modifiers.unwrap_or(0);
        if modifiers < 0 || (modifiers & !SUPPORTED_MODIFIERS) != 0 {
            return None;
        }
        let key = virtual_key
            .and_then(special_virtual_key_name)
            .map(str::to_owned)
            .or_else(|| char_key_name(char))?;
        let mut parts: Vec<String> = Vec::new();
        if modifiers & MODIFIER_CONTROL != 0 {
            parts.push("ctrl".to_owned());
        }
        if modifiers & MODIFIER_OPTION != 0 {
            parts.push("alt".to_owned());
        }
        if modifiers & MODIFIER_SHIFT != 0 {
            parts.push("shift".to_owned());
        }
        if modifiers & MODIFIER_NO_COMMAND == 0 {
            parts.push("cmd".to_owned());
        }
        parts.push(key);
        Some(parts.join("+"))
    }

    /// Maps a single `AXMenuItemCmdChar` value into a key token `press`
    /// accepts, returning `None` for characters `press` cannot parse or send
    /// (such as emoji, Private Use Area glyphs, or `+`).
    pub(crate) fn char_key_name(char: &str) -> Option<String> {
        let mut chars = char.chars();
        let ch = match (chars.next(), chars.next()) {
            (Some(ch), None) => ch,
            _ => return None,
        };
        match ch {
            'a'..='z' | 'A'..='Z' => Some(ch.to_ascii_lowercase().to_string()),
            '0'..='9' => Some(ch.to_string()),
            ',' | '.' | '/' | ';' | '\'' | '[' | ']' | '\\' | '-' | '=' | '`' => {
                Some(ch.to_string())
            }
            ' ' => Some("space".to_owned()),
            '\t' => Some("tab".to_owned()),
            '\r' => Some("return".to_owned()),
            '\u{08}' | '\u{7f}' => Some("delete".to_owned()),
            '\u{1b}' => Some("escape".to_owned()),
            _ => None,
        }
    }

    /// Maps layout-independent macOS virtual key codes to the key names
    /// `press` parses back. Layout-dependent character key codes (such as
    /// ANSI letter or punctuation codes) are excluded so non-US keyboard
    /// layouts never emit a US-ANSI key name that diverges from the active
    /// layout.
    pub(crate) fn special_virtual_key_name(code: i64) -> Option<&'static str> {
        let name = match code {
            36 => "return",
            48 => "tab",
            49 => "space",
            51 => "delete",
            53 => "escape",
            96 => "f5",
            97 => "f6",
            98 => "f7",
            99 => "f3",
            100 => "f8",
            101 => "f9",
            103 => "f11",
            109 => "f10",
            111 => "f12",
            115 => "home",
            116 => "pageup",
            117 => "forwarddelete",
            118 => "f4",
            119 => "end",
            120 => "f2",
            121 => "pagedown",
            122 => "f1",
            123 => "left",
            124 => "right",
            125 => "down",
            126 => "up",
            _ => return None,
        };
        Some(name)
    }
}

#[cfg(target_os = "macos")]
pub(crate) use imp::read_menu_shortcut;

#[cfg(all(test, target_os = "macos"))]
#[path = "menu_shortcut_tests.rs"]
mod tests;
