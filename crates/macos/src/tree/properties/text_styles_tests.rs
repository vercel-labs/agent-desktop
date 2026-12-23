use super::*;

fn attributes(pairs: &[(&str, CFType)]) -> Attributes {
    let pairs: Vec<_> = pairs
        .iter()
        .map(|(key, value)| (CFString::new(key), value.clone()))
        .collect();
    CFDictionary::from_CFType_pairs(&pairs)
}

fn font(name: &str) -> CFType {
    let font = attributes(&[
        ("AXFontName", CFString::new(name).as_CFType()),
        ("AXFontSize", CFNumber::from(24).as_CFType()),
    ]);
    unsafe { CFType::wrap_under_get_rule(font.as_CFTypeRef()) }
}

#[test]
fn a_heading_run_reads_the_values_text_edit_sends() {
    let read = style(&attributes(&[
        ("AXFont", font("Helvetica-Bold")),
        (
            "AXForegroundColor",
            CGColor::rgb(0.2, 0.4, 0.6, 1.0).as_CFType(),
        ),
        ("AXATextAlignmentValue", CFNumber::from(2).as_CFType()),
        ("AXUnderline", CFNumber::from(1).as_CFType()),
        ("AXStrikethrough", CFBoolean::true_value().as_CFType()),
    ]));

    assert_eq!(
        read,
        TextStyle {
            font_size_pt: Some(24.0),
            bold: Some(true),
            italic: Some(false),
            underline: Some(true),
            strikethrough: Some(true),
            color_hex: Some("#336699".into()),
            alignment: Some("center"),
            ..TextStyle::default()
        }
    );
}

#[test]
fn weight_is_unknown_for_a_font_whose_name_does_not_settle_it() {
    for name in [".AppleSystemUIFont", "NoSuchFontInstalled-Bold"] {
        let read = style(&attributes(&[("AXFont", font(name))]));
        assert_eq!((read.bold, read.italic), (None, None), "{name}");
    }
    assert_eq!(style(&attributes(&[])), TextStyle::default());
}
