//! `element-at`: the element under a screen point, as a ref an agent can act
//! on semantically instead of synthesizing a pointer click at the point.
//!
//! A snapshot of the target window supplies every ref with its screen
//! rectangle. Refs whose rectangle contains the point are probed from the
//! smallest up under one deadline. Only a candidate the point is intercepted
//! at is ruled out; the first other outcome is the answer, so the caller
//! chooses between a ref action on it and physical input.

use crate::{
    AccessibilityNode, AdapterError, AppError, HitTestResult, Point, Rect,
    adapter::{PlatformAdapter, TreeOptions},
    context::CommandContext,
    snapshot,
    tree::state,
};
use serde_json::{Value, json};

/// How many candidates are hit-tested before the walk gives up.
const MAX_HIT_TESTS: usize = 8;

pub struct ElementAtArgs {
    pub app: Option<String>,
    pub window_id: Option<String>,
    pub point: Point,
    pub max_depth: u8,
    pub timeout_ms: Option<u64>,
}

/// What one candidate says about the point. `Hit` is the platform's answer
/// for a ref that landed, and `Unknown` in it means the platform cannot tell.
/// `CannotLand` means the ref could not be resolved to a live element, so a ref
/// action on it fails whatever the hit test would say.
#[derive(Debug)]
pub(crate) enum Verdict {
    Hit(HitTestResult),
    CannotLand(AdapterError),
}

impl Verdict {
    fn is_intercepted(&self) -> bool {
        matches!(self, Self::Hit(HitTestResult::InterceptedBy { .. }))
    }
}

pub fn execute(
    args: ElementAtArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    validate_point(&args.point)?;
    let opts = TreeOptions {
        max_depth: args.max_depth,
        include_bounds: true,
        interactive_only: true,
        compact: true,
        ..TreeOptions::default()
    };
    let deadline = crate::Deadline::after(
        args.timeout_ms
            .unwrap_or(snapshot::DEFAULT_SNAPSHOT_TIMEOUT_MS),
    )?;
    let result = snapshot::run_within(
        adapter,
        &opts,
        &snapshot::SnapshotTarget {
            app_name: args.app.as_deref(),
            window_id: args.window_id.as_deref(),
            since: None,
        },
        context,
        deadline,
    )?;
    deadline.ensure_remaining()?;
    let candidates = scan_candidates(&result.tree, &args.point, deadline)?;
    let chosen = settle(&candidates, |node| {
        probe(adapter, &result, node, &args.point, deadline)
    })?;
    Ok(response(&result, &args.point, &candidates, chosen))
}

/// Lands the candidate's ref and hit-tests it under the shared deadline. A probe
/// that answers once the budget is spent times out; otherwise a landing error is
/// `cannot_land`, an unsupported hit test is `unknown`, and any other hit-test
/// error is preserved.
fn probe(
    adapter: &dyn PlatformAdapter,
    result: &snapshot::SnapshotResult,
    node: &AccessibilityNode,
    point: &Point,
    deadline: crate::Deadline,
) -> Result<Verdict, AppError> {
    deadline.ensure_remaining()?;
    let handle = match land(adapter, result, node, deadline) {
        Ok(handle) => handle,
        Err(error) => {
            deadline.ensure_remaining()?;
            return Ok(Verdict::CannotLand(error));
        }
    };
    let hit = adapter.hit_test(&handle, point.clone(), deadline);
    deadline.ensure_remaining()?;
    match hit {
        Ok(hit) => Ok(Verdict::Hit(hit)),
        Err(error) if error.code == crate::ErrorCode::PlatformNotSupported => {
            Ok(Verdict::Hit(HitTestResult::Unknown))
        }
        Err(error) => Err(error.into()),
    }
}

fn land(
    adapter: &dyn PlatformAdapter,
    result: &snapshot::SnapshotResult,
    node: &AccessibilityNode,
    deadline: crate::Deadline,
) -> Result<crate::NativeHandle, AdapterError> {
    let local_ref = local_ref_of(node)?;
    let entry = result.refmap.get(&local_ref).ok_or_else(|| {
        AdapterError::new(crate::ErrorCode::StaleRef, "Ref is not in the snapshot")
    })?;
    crate::refs::resolve_saved_ref::resolve_saved_ref(adapter, entry, deadline, None)
}

/// Candidates holding point in tree, failing with the timeout once the scan
/// outlives deadline.
fn scan_candidates<'a>(
    tree: &'a AccessibilityNode,
    point: &Point,
    deadline: crate::Deadline,
) -> Result<Vec<(&'a AccessibilityNode, Rect)>, AppError> {
    let candidates = candidates_at(tree, point);
    deadline.ensure_remaining()?;
    Ok(candidates)
}

fn validate_point(point: &Point) -> Result<(), AppError> {
    if point.x.is_finite() && point.y.is_finite() {
        return Ok(());
    }
    Err(AppError::invalid_input(
        "Coordinates must be finite numbers",
    ))
}

fn local_ref_of(node: &AccessibilityNode) -> Result<String, AdapterError> {
    let ref_id = node.ref_id.as_deref().ok_or_else(|| {
        AdapterError::new(crate::ErrorCode::ElementNotFound, "Candidate has no ref")
    })?;
    crate::refs::ref_token::resolve_ref_target(ref_id)
        .map(|(_, local_ref)| local_ref)
        .map_err(|error| AdapterError::new(crate::ErrorCode::StaleRef, error.to_string()))
}

/// Refs whose screen rectangle contains `point`, smallest first, leaving out
/// any the snapshot marks hidden or offscreen: such an element is not on the
/// screen, whatever bounds it reports. Among equal
/// areas the deeper element comes first, since a child drawn over its parent
/// is what the point lands on.
pub(crate) fn candidates_at<'a>(
    tree: &'a AccessibilityNode,
    point: &Point,
) -> Vec<(&'a AccessibilityNode, Rect)> {
    let mut found = Vec::new();
    collect(tree, point, 0, &mut found);
    found.reverse();
    found.sort_by(|(_, a, depth_a), (_, b, depth_b)| {
        area(a)
            .total_cmp(&area(b))
            .then_with(|| depth_b.cmp(depth_a))
    });
    found
        .into_iter()
        .map(|(node, bounds, _)| (node, bounds))
        .collect()
}

fn collect<'a>(
    node: &'a AccessibilityNode,
    point: &Point,
    depth: usize,
    found: &mut Vec<(&'a AccessibilityNode, Rect, usize)>,
) {
    if node.ref_id.is_some()
        && !is_unseen(node)
        && let Some(bounds) = node.presentation.bounds
        && bounds.contains(point)
    {
        found.push((node, bounds, depth));
    }
    for child in &node.children {
        collect(child, point, depth + 1, found);
    }
}

fn is_unseen(node: &AccessibilityNode) -> bool {
    [state::HIDDEN, state::OFFSCREEN]
        .into_iter()
        .any(|token| state::has_state(&node.presentation.states, token))
}

fn area(bounds: &Rect) -> f64 {
    bounds.width * bounds.height
}

/// Walks the candidates smallest first. Only an intercepted candidate is ruled
/// out, so the walk moves on past it. The first candidate that reaches, is
/// unknown or cannot land is the answer, since an ancestor that reaches proves
/// nothing more specific than the child that was not probed, and a ref action on the ancestor's centre can land on another element. When every
/// candidate probed is intercepted, the smallest one is the answer.
pub(crate) fn settle(
    candidates: &[(&AccessibilityNode, Rect)],
    mut probe: impl FnMut(&AccessibilityNode) -> Result<Verdict, AppError>,
) -> Result<Option<(usize, Verdict)>, AppError> {
    let mut smallest_intercepted = None;
    for (index, (node, _)) in candidates.iter().enumerate().take(MAX_HIT_TESTS) {
        let verdict = probe(node)?;
        if !verdict.is_intercepted() {
            return Ok(Some((index, verdict)));
        }
        smallest_intercepted.get_or_insert((index, verdict));
    }
    Ok(smallest_intercepted)
}

fn response(
    result: &snapshot::SnapshotResult,
    point: &Point,
    candidates: &[(&AccessibilityNode, Rect)],
    chosen: Option<(usize, Verdict)>,
) -> Value {
    let mut response = json!({
        "snapshot_id": result.snapshot_id,
        "app": result.owner.app_name(),
        "point": { "x": point.x, "y": point.y },
        "candidates": candidates.len(),
        "match": Value::Null,
    });
    if let Some(window) = result.owner.window() {
        response["window_id"] = json!(window.id);
    }
    attach_completeness(&mut response, result.complete, result.nodes_observed);
    let Some((index, verdict)) = chosen else {
        return response;
    };
    let (node, bounds) = candidates[index];
    response["match"] = json!({
        "ref_id": node.ref_id,
        "role": node.role,
        "name": node.identity.name,
        "bounds": bounds,
        "available_actions": node.presentation.available_actions,
    });
    attach_verdict(&mut response, verdict);
    response
}

fn attach_verdict(response: &mut Value, verdict: Verdict) {
    match verdict {
        Verdict::Hit(HitTestResult::ReachesTarget) => response["hit"] = json!("reaches_target"),
        Verdict::Hit(HitTestResult::Unknown) => response["hit"] = json!("unknown"),
        Verdict::Hit(HitTestResult::InterceptedBy { role, name, bounds }) => {
            response["hit"] = json!("intercepted");
            response["intercepted_by"] = json!({ "role": role, "name": name, "bounds": bounds });
        }
        Verdict::CannotLand(error) => {
            response["hit"] = json!("cannot_land");
            response["ref_error"] = json!({
                "code": error.code.as_str(),
                "kind": error.details.as_ref().and_then(|details| details.get("kind")),
                "message": error.message,
            });
        }
    }
}

/// Reports whether the snapshot behind the candidates saw the whole window,
/// with the same fields `snapshot` uses. A partial snapshot can miss the
/// element under the point, so a null match or an ancestor match from it is
/// not evidence that nothing more specific is there.
pub(crate) fn attach_completeness(response: &mut Value, complete: bool, nodes_observed: usize) {
    response["complete"] = json!(complete);
    if !complete {
        response["truncated"] = json!(true);
        response["nodes_observed"] = json!(nodes_observed);
    }
}

#[cfg(test)]
#[path = "element_at_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "element_at_probe_tests.rs"]
mod probe_tests;
