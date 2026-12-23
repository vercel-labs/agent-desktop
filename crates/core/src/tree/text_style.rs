use crate::{AdapterError, ErrorCode};
use serde::Serialize;
use std::ops::Range;

pub const DEFAULT_TEXT_STYLE_CHARS: usize = 4_096;
pub const MAX_TEXT_STYLE_CHARS: usize = 16_384;
pub const MAX_TEXT_STYLE_RUNS: usize = 256;

/// The formatting the platform reported for one run. A field the platform did
/// not report is `None` and left out of the output, never filled with a default.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TextStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size_pt: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strikethrough: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_hex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_style: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alignment: Option<&'static str>,
}

/// Consecutive text in one style. Offsets count the platform's own characters.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextStyleRun {
    pub start: usize,
    pub end: usize,
    pub text: String,
    #[serde(flatten)]
    pub style: TextStyle,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextStyleRead {
    pub runs: Vec<TextStyleRun>,
    pub total_chars: usize,
    pub truncated: bool,
}

/// Collects one window of runs for every adapter: merges equal neighbours,
/// stops at the run cap, and reports whether text is left after the last run.
pub struct TextStyleCollector {
    runs: Vec<TextStyleRun>,
    unread: Range<usize>,
    total_chars: usize,
}

impl TextStyleCollector {
    pub fn new(offset: usize, max_chars: usize, total_chars: usize) -> Self {
        let start = offset.min(total_chars);
        Self {
            runs: Vec::new(),
            unread: start..start.saturating_add(max_chars).min(total_chars),
            total_chars,
        }
    }

    /// The part of the window still to read, or `None` once the read is over.
    pub fn unread(&self) -> Option<Range<usize>> {
        (!self.unread.is_empty()).then(|| self.unread.clone())
    }

    /// Records the run from the start of the unread window to `end`.
    pub fn push(&mut self, end: usize, text: String, style: TextStyle) {
        let start = self.unread.start;
        let full = self.runs.len() == MAX_TEXT_STYLE_RUNS;
        match self.runs.last_mut() {
            Some(last) if last.style == style => {
                last.end = end;
                last.text.push_str(&text);
            }
            _ if full => {
                self.unread.end = start;
                return;
            }
            _ => self.runs.push(TextStyleRun {
                start,
                end,
                text,
                style,
            }),
        }
        self.unread.start = end;
    }

    pub fn finish(self) -> TextStyleRead {
        TextStyleRead {
            truncated: self.unread.start < self.total_chars,
            runs: self.runs,
            total_chars: self.total_chars,
        }
    }

    /// Ends the read on a failed step. A spent deadline keeps the runs already
    /// read as a truncated result; any other failure is the command's error.
    pub fn stop(self, error: AdapterError) -> Result<TextStyleRead, AdapterError> {
        if error.code == ErrorCode::Timeout && !self.runs.is_empty() {
            return Ok(self.finish());
        }
        Err(error)
    }
}

/// The refusal for a control that reports no text formatting.
pub fn text_styles_unavailable() -> AdapterError {
    AdapterError::new(
        ErrorCode::ActionNotSupported,
        "This element does not report text formatting",
    )
    .with_suggestion("Read the plain content with 'get --property text', or use 'screenshot'.")
}

#[cfg(test)]
#[path = "text_style_tests.rs"]
mod tests;
