//! The formatting of a `TextPattern` control's content, read run by run.
//!
//! Offsets count the provider's own `TextUnit_Character` units. A provider's
//! endpoint comparison is not a character count, so an offset is measured as
//! the number of units an endpoint moves back to reach the document start.

fn hex_color(colorref: i32) -> Option<String> {
    let color = u32::try_from(colorref)
        .ok()
        .filter(|color| *color <= 0xFF_FFFF)?;
    let [red, green, blue, _] = color.to_le_bytes();
    Some(format!("#{red:02X}{green:02X}{blue:02X}"))
}

fn alignment(value: i32) -> Option<&'static str> {
    match value {
        0 => Some("left"),
        1 => Some("center"),
        2 => Some("right"),
        3 => Some("justified"),
        _ => None,
    }
}

mod imp {
    use super::{alignment, hex_color};
    use crate::tree::automation::uia_error;
    use crate::tree::element::uia_element;
    use crate::tree::live_read::corroborate_verified_process;
    use crate::tree::name_evidence::is_secure;
    use agent_desktop_core::{
        AdapterError, Deadline, NativeHandle, TextStyle, TextStyleCollector, TextStyleRead,
        text_styles_unavailable,
    };
    use std::ops::Range;
    use uiautomation::patterns::{UITextPattern, UITextRange};
    use uiautomation::types::{TextAttribute, TextPatternRangeEndpoint, TextUnit};
    use uiautomation::variants::Variant;

    const BOLD_WEIGHT: i32 = 600;

    /// Reads up to `max_chars` characters from `offset`, one format run at a time.
    pub(crate) fn read(
        handle: &NativeHandle,
        offset: usize,
        max_chars: usize,
        deadline: Deadline,
    ) -> Result<TextStyleRead, AdapterError> {
        deadline.ensure_remaining()?;
        let element = uia_element(handle)?;
        corroborate_verified_process(element)?;
        if is_secure(&element.0) {
            return Err(text_styles_unavailable());
        }
        let pattern = element
            .0
            .get_pattern::<UITextPattern>()
            .map_err(|_| text_styles_unavailable())?;
        let total = offset_of_end(&document(&pattern)?)?;
        let mut collector = TextStyleCollector::new(offset, max_chars, total);
        if let Some(window) = collector.unread() {
            let mut cursor = RunCursor::over(&pattern, window, total)?;
            while let Some(unread) = collector.unread() {
                let run = deadline
                    .ensure_remaining()
                    .and_then(|_| cursor.next(unread));
                match run {
                    Ok((end, text, style)) => collector.push(end, text, style),
                    Err(error) => return collector.stop(error),
                }
            }
        }
        corroborate_verified_process(element)?;
        Ok(collector.finish())
    }

    /// The text ranges one read moves: the run being read, the window it must
    /// stay inside, and a scratch range that measures offsets.
    struct RunCursor {
        run: UITextRange,
        window: UITextRange,
        measure: UITextRange,
    }

    impl RunCursor {
        fn over(
            pattern: &UITextPattern,
            window: Range<usize>,
            total: usize,
        ) -> Result<Self, AdapterError> {
            let cursor = Self {
                run: document(pattern)?,
                window: document(pattern)?,
                measure: document(pattern)?,
            };
            let after = total - window.end;
            move_by(&cursor.window, TextPatternRangeEndpoint::End, -units(after))?;
            move_by(
                &cursor.run,
                TextPatternRangeEndpoint::Start,
                units(window.start),
            )?;
            Ok(cursor)
        }

        /// Reads the run at the start of `unread` and steps past it.
        fn next(
            &mut self,
            unread: Range<usize>,
        ) -> Result<(usize, String, TextStyle), AdapterError> {
            use TextPatternRangeEndpoint::{End, Start};
            align(&self.run, End, &self.run, Start)?;
            self.run
                .move_endpoint_by_unit(End, TextUnit::Format, 1)
                .map_err(range_error)?;
            let past = self
                .run
                .compare_endpoints(End, &self.window, End)
                .map_err(range_error)?;
            let mut end = unread.end;
            if past < 0 {
                align(&self.measure, End, &self.run, End)?;
                end = offset_of_end(&self.measure)?;
            }
            if past >= 0 || !(unread.start + 1..unread.end).contains(&end) {
                align(&self.run, End, &self.window, End)?;
                end = unread.end;
            }
            let style = style(&self.run);
            let text = self.run.get_text(-1).map_err(range_error)?;
            align(&self.run, Start, &self.run, End)?;
            Ok((end, text, style))
        }
    }

    fn document(pattern: &UITextPattern) -> Result<UITextRange, AdapterError> {
        pattern.get_document_range().map_err(range_error)
    }

    /// How many characters lie before the end of `range`. The end moves to the
    /// document start, so the caller realigns the range before using it again.
    fn offset_of_end(range: &UITextRange) -> Result<usize, AdapterError> {
        let moved = move_by(range, TextPatternRangeEndpoint::End, -i32::MAX)?;
        Ok(usize::try_from(moved.unsigned_abs()).unwrap_or(0))
    }

    fn move_by(
        range: &UITextRange,
        endpoint: TextPatternRangeEndpoint,
        count: i32,
    ) -> Result<i32, AdapterError> {
        range
            .move_endpoint_by_unit(endpoint, TextUnit::Character, count)
            .map_err(range_error)
    }

    fn align(
        range: &UITextRange,
        endpoint: TextPatternRangeEndpoint,
        target: &UITextRange,
        target_endpoint: TextPatternRangeEndpoint,
    ) -> Result<(), AdapterError> {
        range
            .move_endpoint_by_range(endpoint, target, target_endpoint)
            .map_err(range_error)
    }

    fn range_error(error: uiautomation::Error) -> AdapterError {
        uia_error(&error, "read the formatting of a text range")
    }

    fn units(count: usize) -> i32 {
        i32::try_from(count).unwrap_or(i32::MAX)
    }

    /// The run's formatting. UI Automation answers an attribute the provider
    /// does not support, or one that varies inside the run, with an object
    /// that converts to no value, so both stay unset.
    fn style(run: &UITextRange) -> TextStyle {
        let read = |attribute| run.get_attribute_value(attribute).ok();
        let number = |attribute| -> Option<i32> { (&read(attribute)?).try_into().ok() };
        let decorated = |attribute| number(attribute).map(|line| line != 0);
        TextStyle {
            font_family: read(TextAttribute::FontName)
                .filter(Variant::is_string)
                .and_then(|name| name.get_string().ok())
                .filter(|name| !name.is_empty()),
            font_size_pt: read(TextAttribute::FontSize).and_then(|size| (&size).try_into().ok()),
            bold: number(TextAttribute::FontWeight).map(|weight| weight >= BOLD_WEIGHT),
            italic: read(TextAttribute::IsItalic).and_then(|italic| (&italic).try_into().ok()),
            underline: decorated(TextAttribute::UnderlineStyle),
            strikethrough: decorated(TextAttribute::StrikethroughStyle),
            color_hex: number(TextAttribute::ForegroundColor).and_then(hex_color),
            list_style: number(TextAttribute::BulletStyle).map(|bullet| match bullet {
                0 => "none",
                _ => "bullet",
            }),
            alignment: number(TextAttribute::HorizontalTextAlignment).and_then(alignment),
        }
    }
}

pub(crate) use imp::read;

#[cfg(test)]
#[path = "text_styles_tests.rs"]
mod tests;
