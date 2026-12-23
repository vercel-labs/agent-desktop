use super::*;
use crate::{TextStyle, TextStyleCollector, TextStyleRead};

struct Styled;

impl ObservationOps for Styled {
    fn resolve_element_strict(
        &self,
        _entry: &RefEntry,
        _deadline: crate::Deadline,
    ) -> Result<NativeHandle, AdapterError> {
        Ok(NativeHandle::null())
    }

    fn get_text_style_runs(
        &self,
        _handle: &NativeHandle,
        offset: usize,
        max_chars: usize,
        _deadline: crate::Deadline,
    ) -> Result<TextStyleRead, AdapterError> {
        let mut collector = TextStyleCollector::new(offset, max_chars, 9);
        let style = TextStyle {
            font_size_pt: Some(24.0),
            bold: Some(true),
            ..TextStyle::default()
        };
        collector.push(offset + max_chars, "ab".into(), style);
        Ok(collector.finish())
    }

    crate::adapter::saved_ref_scope!(nodes: &[("textfield", Some("text-input"), None)]);
}

impl ActionOps for Styled {}
impl InputOps for Styled {}
impl SystemOps for Styled {}

#[test]
fn text_styles_read_the_requested_window_and_omit_what_was_not_reported() {
    let _guard = HomeGuard::new();
    let snapshot_id = save_entry(entry_with_bounds(None));
    let read = |limit| {
        execute(
            GetArgs {
                timeout_ms: None,
                ref_id: format!("@{snapshot_id}:e1"),
                property: GetProperty::TextStyles { offset: 3, limit },
            },
            &Styled,
            &CommandContext::default(),
        )
    };

    let result = read(2).unwrap();
    assert_eq!(result["property"], "text-styles");
    assert_eq!(
        result["value"],
        json!({
            "runs": [{ "start": 3, "end": 5, "text": "ab", "font_size_pt": 24.0, "bold": true }],
            "total_chars": 9,
            "truncated": true,
        })
    );

    for limit in [0, MAX_TEXT_STYLE_CHARS + 1] {
        assert_eq!(read(limit).unwrap_err().code(), "INVALID_ARGS");
    }
}
