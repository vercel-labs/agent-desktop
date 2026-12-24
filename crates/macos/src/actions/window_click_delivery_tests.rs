use super::*;
use crate::tree::element_for_pid;
use agent_desktop_core::DeliverySemantics;
use std::cell::{Cell, RefCell};

fn unsent(code: ErrorCode) -> AdapterError {
    AdapterError::new(code, "refused").unsent()
}

/// Runs a click whose `recheck` fails at its `fail_at`th call, and returns the
/// result with everything that was posted.
fn click(count: u32, fail_at: u32) -> (Result<(), AdapterError>, Vec<Post>) {
    let posted = RefCell::new(Vec::new());
    let calls = Cell::new(0);
    let result = sequence(
        count,
        Deadline::standard().unwrap(),
        || {
            calls.set(calls.get() + 1);
            if calls.get() == fail_at {
                return Err(unsent(ErrorCode::StaleRef));
            }
            Ok(())
        },
        || Ok(()),
        |post| {
            posted.borrow_mut().push(post);
            Ok(())
        },
    );
    (result, posted.into_inner())
}

#[test]
fn a_target_that_stays_put_gets_every_click() {
    let (result, posted) = click(2, 0);
    assert!(result.is_ok());
    assert_eq!(posted, [Post::Move, Post::Click(1), Post::Click(2)]);
}

#[test]
fn a_target_that_changes_on_hover_is_not_pressed_and_the_move_is_reported() {
    let (result, posted) = click(1, 1);
    let error = result.unwrap_err();
    assert_eq!(posted, [Post::Move]);
    assert_eq!(error.disposition, DeliverySemantics::delivered_unverified());
    let details = error.details.unwrap();
    assert_eq!(details["pointer_move_delivered"], true);
    assert_eq!(details["clicks_delivered"], 0);
}

#[test]
fn a_first_click_that_changes_the_target_stops_the_second_and_says_so() {
    let (result, posted) = click(2, 2);
    let error = result.unwrap_err();
    assert_eq!(posted, [Post::Move, Post::Click(1)]);
    assert_eq!(error.disposition, DeliverySemantics::delivered_unverified());
    let details = error.details.unwrap();
    assert_eq!(details["clicks_delivered"], 1);
    assert_eq!(details["clicks_requested"], 2);
}

#[test]
fn a_point_covered_from_the_start_sends_nothing() {
    let posts = Cell::new(0);
    let error = sequence(
        1,
        Deadline::standard().unwrap(),
        || Ok(()),
        || Err(unsent(ErrorCode::ActionFailed)),
        |_| {
            posts.set(posts.get() + 1);
            Ok(())
        },
    )
    .unwrap_err();
    assert_eq!(posts.get(), 0);
    assert_eq!(error.disposition, DeliverySemantics::not_delivered());
    assert!(error.details.is_none());
}

#[test]
fn the_same_element_is_pressed_only_after_the_policy_is_asked_again() {
    let approved = element_for_pid(1);
    let asked = Cell::new(0);
    let allow = || {
        asked.set(asked.get() + 1);
        Ok(())
    };
    assert!(recheck_target(&approved, || Some(element_for_pid(1)), allow).is_ok());
    assert_eq!(asked.get(), 1);

    let denied = recheck_target(
        &approved,
        || Some(element_for_pid(1)),
        || Err(unsent(ErrorCode::PolicyDenied)),
    );
    assert_eq!(denied.unwrap_err().code, ErrorCode::PolicyDenied);
}

#[test]
fn another_element_or_an_unreadable_point_is_refused_before_the_policy() {
    let approved = element_for_pid(1);
    for other in [Some(2), None] {
        let error = recheck_target(
            &approved,
            || other.map(element_for_pid),
            || panic!("the policy is asked about the approved element only"),
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::StaleRef);
        assert_eq!(error.details.unwrap()["kind"], "target_changed");
    }
}
