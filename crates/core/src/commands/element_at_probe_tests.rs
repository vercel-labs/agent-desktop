use std::sync::Mutex;

use serde_json::{Value, json};

use super::{
    ElementAtArgs, execute,
    tests::{named, occluder, rect},
};
use crate::{
    AccessibilityNode, AdapterError, AppError, Deadline, ErrorCode, HitTestResult, NativeHandle,
    Point, ProcessId, RefEntry, WindowInfo,
    adapter::{ActionOps, InputOps, ObservationOps, SystemOps, WindowFilter},
    context::CommandContext,
    locator::live_locator::{ObservationRequest, ObservationRoot, ObservedTree},
    refs::refs_test_support::HomeGuard,
};

fn fixture() -> AccessibilityNode {
    let inner = named("Inner", rect(120.0, 120.0, 80.0, 40.0), vec![]);
    let outer = named("Outer", rect(100.0, 100.0, 200.0, 120.0), vec![inner]);
    named("Fixture", rect(0.0, 0.0, 800.0, 600.0), vec![outer])
}

fn twinned_fixture() -> AccessibilityNode {
    let inner = named("Inner", rect(120.0, 120.0, 80.0, 40.0), vec![]);
    let twin = named("Inner", rect(300.0, 300.0, 80.0, 40.0), vec![]);
    let outer = named("Outer", rect(100.0, 100.0, 200.0, 120.0), vec![inner]);
    named("Fixture", rect(0.0, 0.0, 800.0, 600.0), vec![outer, twin])
}

#[derive(Clone)]
enum Observation {
    Tree(Box<AccessibilityNode>),
    Fail(AdapterError),
}

struct StubAdapter {
    observed: Mutex<Vec<Observation>>,
    hit: Hit,
    tested: Mutex<Vec<String>>,
    delay_ms: u64,
}

impl ObservationOps for StubAdapter {
    fn list_windows(
        &self,
        _filter: &WindowFilter,
        _deadline: Deadline,
    ) -> Result<Vec<WindowInfo>, AdapterError> {
        Ok(vec![WindowInfo {
            id: "w-1".into(),
            title: "Fixture".into(),
            app: "Fixture".into(),
            pid: ProcessId::new(1),
            process_instance: Some("inst-1".into()),
            bounds: Some(rect(0.0, 0.0, 800.0, 600.0)),
            state: crate::WindowState::default(),
        }])
    }

    fn observe_tree(
        &self,
        root: ObservationRoot<'_>,
        _request: &ObservationRequest,
    ) -> Result<ObservedTree, AdapterError> {
        std::thread::sleep(std::time::Duration::from_millis(self.delay_ms));
        match root {
            ObservationRoot::Element { .. } => crate::adapter::saved_ref_element_tree(root),
            _ => {
                let mut observed = self.observed.lock().expect("the observations lock");
                let next = if observed.len() > 1 {
                    observed.remove(0)
                } else {
                    observed[0].clone()
                };
                match next {
                    Observation::Tree(tree) => crate::adapter::observed_tree(&root, *tree),
                    Observation::Fail(error) => Err(error),
                }
            }
        }
    }

    fn resolve_locator_anchor(
        &self,
        entry: &RefEntry,
        _base: Option<&NativeHandle>,
        _deadline: Deadline,
    ) -> Result<NativeHandle, AdapterError> {
        Ok(NativeHandle::new(
            entry.identity.name.clone().unwrap_or_default(),
        ))
    }

    fn hit_test(
        &self,
        handle: &NativeHandle,
        _point: Point,
        _deadline: Deadline,
    ) -> Result<HitTestResult, AdapterError> {
        let name = handle.downcast_ref::<String>().cloned().unwrap_or_default();
        self.tested
            .lock()
            .expect("the log locks")
            .push(name.clone());
        (self.hit)(&name)
    }
}

impl ActionOps for StubAdapter {}
impl InputOps for StubAdapter {}
impl SystemOps for StubAdapter {}

type Hit = fn(&str) -> Result<HitTestResult, AdapterError>;

fn run_observations(
    observations: Vec<Observation>,
    point: Point,
    delay_ms: u64,
    hit: Hit,
    timeout_ms: u64,
) -> (Result<Value, AppError>, Vec<String>) {
    let _home = HomeGuard::new();
    let adapter = StubAdapter {
        observed: Mutex::new(observations),
        hit,
        tested: Mutex::new(Vec::new()),
        delay_ms,
    };
    let args = ElementAtArgs {
        app: Some("Fixture".into()),
        window_id: None,
        point,
        max_depth: 50,
        timeout_ms: Some(timeout_ms),
    };
    let response = execute(args, &adapter, &CommandContext::default());
    let tested = adapter.tested.lock().expect("the log locks").clone();
    (response, tested)
}

fn run_at(
    tree: AccessibilityNode,
    point: Point,
    delay_ms: u64,
    hit: Hit,
    timeout_ms: u64,
) -> (Result<Value, AppError>, Vec<String>) {
    run_observations(
        vec![Observation::Tree(Box::new(tree))],
        point,
        delay_ms,
        hit,
        timeout_ms,
    )
}

fn run_within(hit: Hit, timeout_ms: u64) -> (Result<Value, AppError>, Vec<String>) {
    run_at(fixture(), Point { x: 130.0, y: 130.0 }, 0, hit, timeout_ms)
}

fn run(hit: Hit) -> (Result<Value, AppError>, Vec<String>) {
    run_within(hit, 5_000)
}

#[test]
fn an_intercepted_child_is_skipped_and_the_parent_that_reaches_is_chosen() {
    let (response, tested) = run(|name| {
        Ok(if name == "Outer" {
            HitTestResult::ReachesTarget
        } else {
            occluder()
        })
    });
    let response = response.expect("element-at succeeds");
    assert_eq!(response["match"]["name"], "Outer");
    assert_eq!(response["hit"], "reaches_target");
    assert_eq!(tested, ["Inner", "Outer"]);
}

#[test]
fn an_unsupported_hit_test_makes_the_smallest_candidate_unknown() {
    let (response, tested) = run(|_| Err(AdapterError::not_supported("hit_test")));
    let response = response.expect("element-at succeeds");
    assert_eq!(response["match"]["name"], "Inner");
    assert_eq!(response["hit"], "unknown");
    assert_eq!(tested, ["Inner"]);
}

#[test]
fn a_hit_test_probe_error_is_preserved() {
    let (response, tested) = run(|_| Err(AdapterError::internal("probe failed")));
    let error = response.expect_err("the command fails");
    assert_eq!(error.code(), "INTERNAL");
    assert_eq!(tested, ["Inner"]);
}

#[test]
fn a_timeout_coded_landing_error_with_budget_left_is_cannot_land_with_its_kind() {
    let landing = AdapterError::new(ErrorCode::Timeout, "identity unknown")
        .with_details(json!({ "kind": "resolution_identity_unknown" }));
    let (response, tested) = run_observations(
        vec![
            Observation::Tree(Box::new(fixture())),
            Observation::Fail(landing),
        ],
        Point { x: 130.0, y: 130.0 },
        0,
        |_| unreachable!(),
        5_000,
    );
    let response = response.expect("element-at succeeds");
    assert_eq!(response["hit"], "cannot_land");
    assert_eq!(response["ref_error"]["code"], "TIMEOUT");
    assert_eq!(response["ref_error"]["kind"], "resolution_identity_unknown");
    assert!(tested.is_empty());
}

#[test]
fn a_captured_ref_that_gained_a_twin_cannot_land() {
    let (response, tested) = run_observations(
        vec![
            Observation::Tree(Box::new(fixture())),
            Observation::Tree(Box::new(twinned_fixture())),
        ],
        Point { x: 130.0, y: 130.0 },
        0,
        |_| Ok(HitTestResult::ReachesTarget),
        5_000,
    );
    let response = response.expect("element-at succeeds");
    assert_eq!(response["match"]["name"], "Inner");
    assert_eq!(response["hit"], "cannot_land");
    assert_eq!(response["ref_error"]["code"], "AMBIGUOUS_TARGET");
    assert_eq!(response["ref_error"]["kind"], "saved_ref_ambiguous");
    assert!(tested.is_empty());
}

#[test]
fn an_error_after_the_budget_is_spent_fails_the_command_with_timeout() {
    let (response, _) = run_within(
        |_| {
            std::thread::sleep(std::time::Duration::from_millis(250));
            Err(AdapterError::new(ErrorCode::AppUnresponsive, "stuck"))
        },
        200,
    );
    assert_eq!(response.expect_err("the command fails").code(), "TIMEOUT");
}

#[test]
fn a_reaching_hit_after_the_budget_is_spent_fails_the_command_with_timeout() {
    let (response, tested) = run_within(
        |_| {
            std::thread::sleep(std::time::Duration::from_millis(250));
            Ok(HitTestResult::ReachesTarget)
        },
        200,
    );
    assert_eq!(tested, ["Inner"]);
    assert_eq!(response.expect_err("the command fails").code(), "TIMEOUT");
}

#[test]
fn a_partial_snapshot_with_no_candidate_times_out_only_once_the_budget_is_spent() {
    let mut tree = named("Fixture", rect(0.0, 0.0, 400.0, 300.0), vec![]);
    tree.subtree_truncated = true;
    let quiet = Point { x: 500.0, y: 500.0 };
    let partial = run_at(tree.clone(), quiet.clone(), 0, |_| unreachable!(), 5_000);
    let partial = partial.0.expect("element-at succeeds");
    assert_eq!(partial["match"], Value::Null);
    assert_eq!(partial["complete"], false);
    assert_eq!(partial["truncated"], true);
    assert_eq!(partial["nodes_observed"], 1);
    let expired = run_at(tree, quiet, 250, |_| unreachable!(), 200).0;
    assert_eq!(expired.expect_err("the command fails").code(), "TIMEOUT");
}
