use super::*;

fn sized(points: usize) -> TextStyle {
    TextStyle {
        font_size_pt: Some(points as f64),
        ..TextStyle::default()
    }
}

#[test]
fn equal_neighbours_merge_and_the_next_offset_continues_the_read() {
    let mut first = TextStyleCollector::new(0, 4, 6);
    first.push(2, "ab".into(), sized(12));
    first.push(4, "cd".into(), sized(12));
    assert_eq!(first.unread(), None);
    let first = first.finish();
    assert_eq!(first.runs.len(), 1);
    assert_eq!(
        (first.runs[0].end, first.runs[0].text.as_str()),
        (4, "abcd")
    );
    assert!(first.truncated);

    let mut rest = TextStyleCollector::new(4, 4, 6);
    assert_eq!(rest.unread(), Some(4..6));
    rest.push(6, "ef".into(), sized(12));
    assert!(!rest.finish().truncated);

    let past_end = TextStyleCollector::new(9, 4, 6);
    assert_eq!(past_end.unread(), None);
    assert!(!past_end.finish().truncated);
}

#[test]
fn the_run_cap_ends_the_read_before_the_run_that_does_not_fit() {
    let total = MAX_TEXT_STYLE_RUNS + 5;
    let mut collector = TextStyleCollector::new(0, total, total);
    while let Some(unread) = collector.unread() {
        collector.push(unread.start + 1, "x".into(), sized(unread.start));
    }
    let read = collector.finish();
    assert_eq!(read.runs.len(), MAX_TEXT_STYLE_RUNS);
    assert_eq!(read.runs.last().unwrap().end, MAX_TEXT_STYLE_RUNS);
    assert!(read.truncated);
}

#[test]
fn only_a_deadline_with_runs_already_read_returns_a_partial_result() {
    let partial = || {
        let mut collector = TextStyleCollector::new(0, 4, 4);
        collector.push(2, "ab".into(), sized(12));
        collector
    };
    assert!(
        partial()
            .stop(AdapterError::timeout("spent"))
            .unwrap()
            .truncated
    );
    assert!(
        partial()
            .stop(AdapterError::stale_ref_because("gone"))
            .is_err()
    );
    let empty = TextStyleCollector::new(0, 4, 4);
    assert!(empty.stop(AdapterError::timeout("spent")).is_err());
}
