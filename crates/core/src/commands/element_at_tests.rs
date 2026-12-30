use serde_json::json;

use super::{Verdict, attach_verdict, candidates_at, scan_candidates, settle};
use crate::{
    AccessibilityNode, AdapterError, Deadline, ErrorCode, HitTestResult, Point, Rect,
    wait::deadline::VirtualClock,
};

pub(super) fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn node(
    ref_id: Option<&str>,
    bounds: Option<Rect>,
    children: Vec<AccessibilityNode>,
) -> AccessibilityNode {
    AccessibilityNode {
        ref_id: ref_id.map(str::to_string),
        role: "button".into(),
        identity: Default::default(),
        presentation: crate::NodePresentation {
            bounds,
            ..Default::default()
        },
        children_count: None,
        subtree_truncated: false,
        children,
    }
}

pub(super) fn named(
    name: &str,
    bounds: Rect,
    children: Vec<AccessibilityNode>,
) -> AccessibilityNode {
    let mut named = node(None, Some(bounds), children);
    named.identity.name = Some(name.into());
    named
}

fn window() -> AccessibilityNode {
    let inner = node(Some("@s1:e2"), Some(rect(120.0, 120.0, 80.0, 30.0)), vec![]);
    let hidden = node(None, Some(rect(120.0, 120.0, 10.0, 10.0)), vec![]);
    let outer = node(
        Some("@s1:e1"),
        Some(rect(100.0, 100.0, 400.0, 300.0)),
        vec![inner, hidden],
    );
    let far = node(Some("@s1:e3"), Some(rect(600.0, 100.0, 50.0, 50.0)), vec![]);
    let boundless = node(Some("@s1:e4"), None, vec![]);
    node(None, None, vec![outer, far, boundless])
}

fn same_area() -> AccessibilityNode {
    let child = node(Some("@s1:e2"), Some(rect(0.0, 0.0, 50.0, 50.0)), vec![]);
    let parent = node(
        Some("@s1:e1"),
        Some(rect(0.0, 0.0, 50.0, 50.0)),
        vec![child],
    );
    node(None, None, vec![parent])
}

fn unseen_child(state: &str) -> AccessibilityNode {
    let mut hidden = node(Some("@s1:e9"), Some(rect(0.0, 0.0, 5.0, 5.0)), vec![]);
    hidden.presentation.states = vec![state.into()];
    let parent = node(
        Some("@s1:e1"),
        Some(rect(0.0, 0.0, 50.0, 50.0)),
        vec![hidden],
    );
    node(None, None, vec![parent])
}

fn stacked(depth: usize) -> AccessibilityNode {
    let mut children = Vec::new();
    for index in (0..depth).rev() {
        let size = 10.0 + index as f64;
        let ref_id = format!("@s1:e{index}");
        let bounds = Some(rect(0.0, 0.0, size, size));
        children = vec![node(Some(&ref_id), bounds, children)];
    }
    node(None, None, children)
}

fn refs(tree: &AccessibilityNode, x: f64, y: f64) -> Vec<String> {
    candidates_at(tree, &Point { x, y })
        .iter()
        .filter_map(|(node, _)| node.ref_id.clone())
        .collect()
}

#[test]
fn candidates_are_the_refs_holding_the_point_smallest_first_with_a_half_open_edge() {
    let cases = [
        (window(), 130.0, 130.0, vec!["@s1:e2", "@s1:e1"]),
        (window(), 650.0, 120.0, vec![]),
        (window(), 649.0, 120.0, vec!["@s1:e3"]),
        (same_area(), 10.0, 10.0, vec!["@s1:e2", "@s1:e1"]),
        (unseen_child("hidden"), 1.0, 1.0, vec!["@s1:e1"]),
        (unseen_child("offscreen"), 1.0, 1.0, vec!["@s1:e1"]),
        (unseen_child("focused"), 1.0, 1.0, vec!["@s1:e9", "@s1:e1"]),
    ];
    for (tree, x, y, expected) in cases {
        assert_eq!(refs(&tree, x, y), expected, "{x},{y}");
    }
}

#[test]
fn an_equal_area_deeper_candidate_precedes_a_later_shallower_sibling() {
    let deep = node(Some("@s1:e2"), Some(rect(0.0, 0.0, 50.0, 50.0)), vec![]);
    let branch = node(None, None, vec![deep]);
    let later = node(Some("@s1:e3"), Some(rect(0.0, 0.0, 50.0, 50.0)), vec![]);
    let tree = node(None, None, vec![branch, later]);
    assert_eq!(refs(&tree, 10.0, 10.0), vec!["@s1:e2", "@s1:e3"]);
}

pub(super) fn occluder() -> HitTestResult {
    HitTestResult::InterceptedBy {
        role: Some("window".into()),
        name: Some("Other".into()),
        bounds: None,
    }
}

fn verdict(kind: usize) -> Verdict {
    match kind {
        0 => Verdict::Hit(HitTestResult::ReachesTarget),
        1 => Verdict::Hit(occluder()),
        2 => Verdict::Hit(HitTestResult::Unknown),
        _ => Verdict::CannotLand(
            AdapterError::new(ErrorCode::AmbiguousTarget, "twins")
                .with_details(json!({ "kind": "identity_unproven" })),
        ),
    }
}

fn kind_of(verdict: &Verdict) -> usize {
    match verdict {
        Verdict::Hit(HitTestResult::ReachesTarget) => 0,
        Verdict::Hit(HitTestResult::InterceptedBy { .. }) => 1,
        Verdict::Hit(HitTestResult::Unknown) => 2,
        Verdict::CannotLand(_) => 3,
    }
}

#[test]
fn every_outcome_at_every_position_settles_on_the_first_candidate_not_ruled_out() {
    for count in 0..=3usize {
        let tree = stacked(count);
        let candidates = candidates_at(&tree, &Point { x: 1.0, y: 1.0 });
        assert_eq!(candidates.len(), count);
        for code in 0..4usize.pow(count as u32) {
            let kinds: Vec<usize> = (0..count)
                .map(|slot| code / 4usize.pow(slot as u32) % 4)
                .collect();
            let mut probes = 0;
            let chosen = settle(&candidates, |_| {
                probes += 1;
                Ok(verdict(kinds[probes - 1]))
            })
            .expect("no probe fails");
            let first_open = kinds.iter().position(|kind| *kind != 1);
            let expected = first_open.or((count > 0).then_some(0));
            assert_eq!(chosen.as_ref().map(|(index, _)| *index), expected);
            if let Some((index, found)) = &chosen {
                assert_eq!(kind_of(found), kinds[*index], "{kinds:?}");
            }
            assert_eq!(probes, first_open.map_or(count, |at| at + 1), "{kinds:?}");
        }
    }
}

#[test]
fn only_the_smallest_eight_candidates_are_probed() {
    let tree = stacked(10);
    let candidates = candidates_at(&tree, &Point { x: 1.0, y: 1.0 });
    let mut probes = 0;
    let chosen = settle(&candidates, |_| {
        probes += 1;
        Ok(verdict(1))
    })
    .expect("no probe fails");
    assert_eq!(probes, 8);
    assert_eq!(chosen.map(|(index, _)| index), Some(0));
}

#[test]
fn the_response_carries_one_label_and_its_evidence_per_outcome() {
    let cases = [
        (0, json!({ "hit": "reaches_target" })),
        (2, json!({ "hit": "unknown" })),
        (
            1,
            json!({ "hit": "intercepted", "intercepted_by": { "role": "window", "name": "Other", "bounds": null } }),
        ),
        (
            3,
            json!({ "hit": "cannot_land", "ref_error": { "code": "AMBIGUOUS_TARGET", "kind": "identity_unproven", "message": "twins" } }),
        ),
    ];
    for (kind, expected) in cases {
        let mut response = json!({});
        attach_verdict(&mut response, verdict(kind));
        assert_eq!(response, expected);
    }
}

#[test]
fn an_empty_scan_past_the_budget_fails_with_timeout() {
    let clock = VirtualClock::freeze();
    let deadline = Deadline::after(10).expect("a deadline");
    let tree = stacked(0);
    let point = Point { x: 1.0, y: 1.0 };
    assert!(
        scan_candidates(&tree, &point, deadline)
            .expect("a live scan")
            .is_empty()
    );
    clock.advance(std::time::Duration::from_millis(10));
    let error = scan_candidates(&tree, &point, deadline).expect_err("an expired scan fails");
    assert_eq!(error.code(), "TIMEOUT");
}
