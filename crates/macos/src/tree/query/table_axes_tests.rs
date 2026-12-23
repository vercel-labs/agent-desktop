use super::*;

fn read(count: usize, total: usize) -> ChildRead {
    let mut read = ChildRead::empty(true);
    read.elements = (0..count)
        .map(|_| AXElement(std::ptr::null_mut()))
        .collect();
    read.total_count = total;
    read
}

fn dropping(positions: &[usize]) -> impl FnMut(&AXElement) -> bool + '_ {
    let mut position = 0;
    move |_| {
        position += 1;
        positions.contains(&(position - 1))
    }
}

fn indices(read: &ChildRead) -> Vec<usize> {
    (0..read.elements.len())
        .map(|position| read.source_indices.index_of(position))
        .collect()
}

#[test]
fn the_rows_that_stay_keep_the_index_a_ref_descends_by() {
    let kept = without(read(6, 6), dropping(&[0, 3, 5]));

    assert_eq!(indices(&kept), [1, 2, 4]);
    assert_eq!(kept.total_count, 3);
    assert!(kept.complete);
    assert!(!kept.truncated());
}

#[test]
fn a_table_cut_by_the_budget_still_reports_the_rows_it_left_out() {
    let kept = without(read(4, 10), dropping(&[3]));

    assert_eq!(kept.elements.len(), 3);
    assert_eq!(kept.total_count, 9);
    assert!(kept.truncated());
}

#[test]
fn a_table_that_repeats_nothing_is_read_as_it_was() {
    let kept = without(read(3, 3), |_| false);

    assert_eq!(indices(&kept), [0, 1, 2]);
    assert_eq!(kept.total_count, 3);
}

#[test]
fn only_a_table_or_an_outline_has_two_axes() {
    assert!(is_table(Some("AXTable")));
    assert!(is_table(Some("AXOutline")));
    for role in ["AXBrowser", "AXList", "AXRow", "AXGroup"] {
        assert!(!is_table(Some(role)), "{role}");
    }
    assert!(!is_table(None));
}
