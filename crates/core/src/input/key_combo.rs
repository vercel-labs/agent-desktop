use serde::{Deserialize, Serialize};

use crate::{AppError, Modifier};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyCombo {
    pub key: String,
    pub modifiers: Vec<Modifier>,
}

impl KeyCombo {
    pub fn side_modifier_key(&self) -> Option<Modifier> {
        Modifier::side_from_name(&self.key)
    }

    /// Parses a `+`-joined chord, keeping the key's spelling and matching
    /// modifier names exactly.
    pub fn parse(raw: &str) -> Result<Self, AppError> {
        let parts: Vec<&str> = raw.split('+').collect();
        let key = parts
            .last()
            .copied()
            .filter(|key| !key.is_empty())
            .ok_or_else(|| AppError::invalid_input("Empty key combo"))?
            .to_string();
        let mut modifiers = Vec::new();
        for &part in &parts[..parts.len() - 1] {
            let modifier = Modifier::from_name(part)
                .ok_or_else(|| AppError::invalid_input(format!("Unknown modifier: '{part}'")))?;
            modifiers.push(modifier);
        }
        Ok(KeyCombo { key, modifiers })
    }

    /// Parses a chord the way a command does: spaces are dropped and names are
    /// lowercased, and a bare uppercase letter means the shifted key.
    pub fn parse_normalized(raw: &str) -> Result<Self, AppError> {
        let compact = raw.replace(' ', "");
        let mut combo = Self::parse(&compact.to_lowercase())?;
        if combo.modifiers.is_empty() && is_single_uppercase_letter(&compact) {
            combo.modifiers.push(Modifier::Shift);
        }
        Ok(combo)
    }

    /// Formats the chord in the vocabulary `press` accepts: `ctrl`, `alt`,
    /// `shift`, then the platform's Meta name, then the key.
    pub fn to_shortcut(&self, meta_name: &'static str) -> String {
        let mut parts: Vec<&str> = [Modifier::Ctrl, Modifier::Alt, Modifier::Shift]
            .iter()
            .filter(|modifier| {
                self.modifiers
                    .iter()
                    .any(|held| held.generic() == **modifier)
            })
            .map(|modifier| modifier.canonical_name(meta_name))
            .collect();
        if self
            .modifiers
            .iter()
            .any(|held| held.generic() == Modifier::Meta)
        {
            parts.push(meta_name);
        }
        parts.push(&self.key);
        parts.join("+")
    }
}

fn is_single_uppercase_letter(key: &str) -> bool {
    let mut characters = key.chars();
    matches!(
        (characters.next(), characters.next()),
        (Some(only), None) if only.is_ascii_uppercase()
    )
}

#[cfg(test)]
#[path = "key_combo_tests.rs"]
mod tests;
