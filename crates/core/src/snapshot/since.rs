//! A compact per-node record saved beside each plain snapshot, so a later
//! snapshot of the same target can be compared against it.
//!
//! A node is keyed by child-index path plus role, so a moved node is one
//! removal and one addition. The digest covers the printed fields, except a
//! `secure` node's value, which is neither stored nor compared.

use crate::{
    AccessibilityNode, NodeIdentity, ProcessId, SnapshotSurface, adapter::TreeOptions,
    refs::MAX_REFMAP_BYTES, snapshot::SnapshotResult, tree::state,
};
use serde::Serialize;

pub(crate) const BASELINE_FILE: &str = "baseline.json";

#[derive(Serialize)]
pub(crate) struct Baseline {
    scope: SnapshotScope,
    complete: bool,
    nodes: Vec<BaselineNode>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct SnapshotScope {
    app_name: String,
    pid: ProcessId,
    process_instance: Option<String>,
    window_id: Option<String>,
    surface: SnapshotSurface,
    max_depth: u8,
    interactive_only: bool,
    compact: bool,
    include_bounds: bool,
    skeleton: bool,
}

#[derive(Serialize)]
struct BaselineNode {
    #[serde(rename = "p")]
    path: String,
    #[serde(rename = "r")]
    role: String,
    #[serde(rename = "e", default, skip_serializing_if = "Option::is_none")]
    local_ref: Option<String>,
    #[serde(rename = "d")]
    digest: u64,
}

struct Fnv(u64);

impl std::io::Write for Fnv {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn digest(node: &AccessibilityNode) -> u64 {
    let secure = node.presentation.states.iter().any(|s| s == state::SECURE);
    let redacted;
    let identity = if secure {
        redacted = NodeIdentity {
            value: None,
            ..node.identity.clone()
        };
        &redacted
    } else {
        &node.identity
    };
    let mut hasher = Fnv(0xcbf2_9ce4_8422_2325);
    let shown = (
        &node.role,
        identity,
        &node.presentation,
        node.children_count,
        node.subtree_truncated,
    );
    let _ = serde_json::to_writer(&mut hasher, &shown);
    hasher.0
}

fn scope_of(result: &SnapshotResult, opts: &TreeOptions) -> SnapshotScope {
    let source = result.owner.ref_source(opts.surface);
    SnapshotScope {
        app_name: result.owner.app_name().to_owned(),
        pid: source.pid,
        process_instance: source.process_instance.map(str::to_owned),
        window_id: source.window_id.map(str::to_owned),
        surface: opts.surface,
        max_depth: opts.max_depth,
        interactive_only: opts.interactive_only,
        compact: opts.compact,
        include_bounds: opts.include_bounds,
        skeleton: opts.skeleton,
    }
}

const NODE_OVERHEAD: u64 = 40;

/// The records of `node` and its subtree, or `None` as soon as their running
/// size passes `budget`, so an oversized tree is never fully recorded.
fn nodes_of(
    node: &AccessibilityNode,
    path: &str,
    budget: &mut u64,
    out: &mut Vec<BaselineNode>,
) -> Option<()> {
    let cost = NODE_OVERHEAD
        + (path.len() + node.role.len() + node.ref_id.as_ref().map_or(0, String::len)) as u64;
    *budget = budget.checked_sub(cost)?;
    out.push(BaselineNode {
        path: path.to_string(),
        role: node.role.clone(),
        local_ref: node.ref_id.clone(),
        digest: digest(node),
    });
    for (index, child) in node.children.iter().enumerate() {
        nodes_of(child, &format!("{path}.{index}"), budget, out)?;
    }
    Some(())
}

impl Baseline {
    /// The record saved with a plain snapshot, or `None` when it would pass
    /// the refmap size cap. Such a snapshot cannot be a `--since` baseline.
    pub(crate) fn capture(result: &SnapshotResult, opts: &TreeOptions) -> Option<Vec<u8>> {
        let (mut nodes, mut budget) = (Vec::new(), MAX_REFMAP_BYTES);
        nodes_of(&result.tree, "0", &mut budget, &mut nodes)?;
        let baseline = Self {
            scope: scope_of(result, opts),
            complete: result.complete && result.identity_unproven.is_none(),
            nodes,
        };
        let bytes = serde_json::to_vec(&baseline).ok()?;
        (bytes.len() as u64 <= MAX_REFMAP_BYTES).then_some(bytes)
    }
}

#[cfg(test)]
#[path = "since_tests.rs"]
mod tests;
