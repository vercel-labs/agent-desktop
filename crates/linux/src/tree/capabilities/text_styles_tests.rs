use super::*;

fn styled(pairs: &[(&str, &str)]) -> TextStyle {
    style(
        &pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect(),
    )
}

#[test]
fn each_toolkit_spelling_of_a_heading_reads_the_same() {
    let expected = TextStyle {
        font_size_pt: Some(24.0),
        bold: Some(true),
        italic: Some(false),
        strikethrough: Some(true),
        color_hex: Some("#336699".into()),
        ..TextStyle::default()
    };
    for (size, weight, strikethrough, color) in [
        ("24576", "700", "true", "13107,26214,39321"),
        ("24", "600", "single", "51,102,153"),
        ("24pt", "bold", "true", "51,102,153"),
    ] {
        let read = styled(&[
            ("size", size),
            ("weight", weight),
            ("style", "normal"),
            ("strikethrough", strikethrough),
            ("fg-color", color),
        ]);
        assert_eq!(read, expected);
    }
}

#[test]
fn a_value_that_is_not_understood_is_left_out() {
    let read = styled(&[
        ("size", "large"),
        ("weight", "heavy"),
        ("underline", "error"),
        ("fg-color", "1,2"),
        ("justification", "start"),
    ]);
    assert_eq!(read, TextStyle::default());
}
