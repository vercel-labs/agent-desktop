use super::*;

/// Settles on scripted answers, given as process ids, and returns the element
/// chosen with the number of reads it took.
fn settle_on(answers: &[Option<i32>]) -> (Option<AXElement>, usize) {
    let mut reads = 0;
    let hit = settle(
        || {
            reads += 1;
            answers[reads - 1].map(element_for_pid)
        },
        || {},
    );
    (hit, reads)
}

fn is(hit: &Option<AXElement>, pid: i32) -> bool {
    hit.as_ref()
        .is_some_and(|hit| same_element(hit, &element_for_pid(pid)))
}

#[test]
fn a_steady_answer_takes_two_reads() {
    let (hit, reads) = settle_on(&[Some(1), Some(1)]);
    assert!(is(&hit, 1));
    assert_eq!(reads, 2);
}

#[test]
fn a_first_answer_that_is_replaced_is_not_used() {
    let (hit, reads) = settle_on(&[Some(1), Some(2), Some(2)]);
    assert!(is(&hit, 2));
    assert_eq!(reads, 3);

    let (hit, _) = settle_on(&[None, Some(2), Some(2)]);
    assert!(is(&hit, 2));
}

#[test]
fn an_answer_that_never_settles_ends_with_the_last_one() {
    let (hit, reads) = settle_on(&[Some(1), Some(2), Some(1), Some(2)]);
    assert!(is(&hit, 2));
    assert_eq!(reads, MAX_READS);
}

#[test]
fn a_point_with_no_element_stays_empty() {
    let (hit, reads) = settle_on(&[None, None]);
    assert!(hit.is_none());
    assert_eq!(reads, 2);
}
