use agent_desktop_core::{AdapterError, DeliveryOutcome, DeliverySemantics, ErrorCode};

use super::*;

fn verdict(
    plan: Plan,
    reply: WriteReply,
    before: Option<f64>,
    after: Option<f64>,
) -> Result<DeliveryOutcome, AdapterError> {
    numeric_verdict(
        plan,
        reply,
        before,
        Deadline::standard().expect("deadline"),
        |_| after,
    )
}

fn planned(request: &str, spin: bool, step: Option<f64>) -> Plan {
    plan(request, spin, step).expect("a valid plan")
}

#[test]
fn a_value_above_the_range_reads_back_clamped_and_is_a_mismatch() {
    let outcome = verdict(
        planned("500", false, None),
        WriteReply::Done,
        Some(0.0),
        Some(100.0),
    )
    .expect("written");
    assert_eq!(
        outcome,
        DeliveryOutcome::Delivered(DeliveryObservation::Unverified)
    );
}

#[test]
fn a_whole_step_spin_button_can_commit_a_fraction() {
    let outcome = verdict(
        planned("7.5", true, Some(1.0)),
        WriteReply::Done,
        Some(0.0),
        Some(7.5),
    )
    .expect("written");
    assert_eq!(
        outcome,
        DeliveryOutcome::Delivered(DeliveryObservation::Verified)
    );
}

#[test]
fn a_fraction_on_a_spin_button_with_an_unreadable_step_is_not_proved_by_the_read_back() {
    let plan = planned("7.5", true, None);
    assert!(!plan.readback_proves_commit);
    let outcome = verdict(plan, WriteReply::Done, Some(0.0), Some(7.5)).expect("written");
    assert_eq!(
        outcome,
        DeliveryOutcome::Delivered(DeliveryObservation::Unread)
    );
}

#[test]
fn a_non_numeric_or_non_finite_request_is_invalid_args() {
    for request in ["abc", "", "NaN", "inf", "-inf", "1e999", "7,5"] {
        let error = plan(request, false, None).expect_err(request);
        assert_eq!(error.code, ErrorCode::InvalidArgs, "{request}");
        assert_eq!(error.disposition, DeliverySemantics::not_delivered());
    }
}

#[test]
fn a_read_only_answer_is_action_not_supported_and_not_delivered() {
    let error = verdict(
        planned("5", false, None),
        WriteReply::Absent,
        Some(0.0),
        None,
    )
    .expect_err("refused");
    assert_eq!(error.code, ErrorCode::ActionNotSupported);
    assert_eq!(error.disposition, DeliverySemantics::not_delivered());
}

#[test]
fn an_unreadable_value_after_the_write_is_unobserved() {
    let outcome =
        verdict(planned("5", false, None), WriteReply::Done, None, None).expect("written");
    assert_eq!(
        outcome,
        DeliveryOutcome::Delivered(DeliveryObservation::Unread)
    );
}

#[test]
fn a_value_that_stays_at_its_old_reading_is_effect_not_observed_and_delivered_unverified() {
    let error = verdict(
        planned("5", false, None),
        WriteReply::Done,
        Some(0.0),
        Some(0.0),
    )
    .expect_err("ignored");
    assert_eq!(error.code, ErrorCode::ActionFailed);
    assert_eq!(error.disposition, DeliverySemantics::delivered_unverified());
    let cause = error.details.as_ref().and_then(|d| d.get("cause"));
    assert_eq!(cause.and_then(|c| c.as_str()), Some("write_ignored"));
}

#[test]
fn a_large_clamped_change_is_delivered_even_when_it_is_close_to_the_old_value() {
    let outcome = verdict(
        planned("2000000000", false, None),
        WriteReply::Done,
        Some(1_000_000_000.0),
        Some(1_000_000_001.0),
    )
    .expect("the value changed");
    assert_eq!(
        outcome,
        DeliveryOutcome::Delivered(DeliveryObservation::Unverified)
    );
}

#[test]
fn a_numeric_write_can_be_visible_only_on_a_later_read() {
    let mut readings = [Some(50.0), Some(25.0)].into_iter();
    let outcome = numeric_verdict(
        planned("25", false, None),
        WriteReply::Done,
        Some(50.0),
        Deadline::standard().expect("deadline"),
        |_| readings.next().expect("no read after the match"),
    )
    .expect("the second read confirms the write");
    assert_eq!(
        outcome,
        DeliveryOutcome::Delivered(DeliveryObservation::Verified)
    );
}

#[test]
fn an_immediate_match_or_clamp_needs_only_one_read() {
    for (value, expected) in [
        (25.0, DeliveryObservation::Verified),
        (20.0, DeliveryObservation::Unverified),
    ] {
        let mut readings = [Some(value)].into_iter();
        let outcome = numeric_verdict(
            planned("25", false, None),
            WriteReply::Done,
            Some(50.0),
            Deadline::standard().expect("deadline"),
            |_| readings.next().expect("no read after a change"),
        )
        .expect("the value changed");
        assert_eq!(outcome, DeliveryOutcome::Delivered(expected));
    }
}

#[test]
fn an_unreadable_reread_cannot_erase_an_unchanged_value() {
    let mut readings = [50.0].into_iter();
    let error = numeric_verdict(
        planned("25", false, None),
        WriteReply::Done,
        Some(50.0),
        Deadline::standard().expect("deadline"),
        |_| readings.next(),
    )
    .expect_err("the last readable value was unchanged");
    assert_eq!(error.code, ErrorCode::ActionFailed);
    assert_eq!(error.disposition, DeliverySemantics::delivered_unverified());
}

#[test]
fn a_spent_deadline_after_a_numeric_write_is_uncertain() {
    let error = numeric_verdict(
        planned("25", false, None),
        WriteReply::Done,
        Some(50.0),
        Deadline::after(0).expect("expired deadline"),
        |_| panic!("no read past the deadline"),
    )
    .expect_err("the deadline expired after the write");
    assert_eq!(error.code, ErrorCode::Timeout);
    assert_eq!(error.disposition, DeliverySemantics::uncertain());
}
