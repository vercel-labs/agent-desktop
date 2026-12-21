#[cfg(target_os = "windows")]
use agent_desktop_core::{Deadline, refs::ref_alloc::is_ref_able_role_actions};
use agent_desktop_core::{
    LocatorEvidence, ObservedRelations, RelationIds, RelationKind, RelationReadPolicy,
    tree::roles::is_interactive_role,
};
#[cfg(target_os = "windows")]
use windows::Win32::{
    System::{
        Com::SAFEARRAY,
        Ole::{
            SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
            SafeArrayUnaccessData,
        },
    },
    UI::Accessibility::IUIAutomationElement,
};

use super::walker::{NodeKey, TreeSource, WalkBudget};
#[cfg(target_os = "windows")]
use crate::tree::element::UIAElement;

#[cfg(target_os = "windows")]
const MAX_TARGETS_PER_KIND: i32 = 64;

/// How one Windows UIA node reads `DescribedBy` and `ControllerFor` relations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsRelationReadMode {
    Skip,
    Cached,
    Live,
}

/// Selects the relation read mode from policy, cache state, and node role/actions.
pub fn relation_read_mode(
    policy: RelationReadPolicy,
    cached: bool,
    role: Option<&str>,
    has_primary_action: bool,
) -> WindowsRelationReadMode {
    use RelationReadPolicy::{Full, None, Selective};
    use WindowsRelationReadMode::{Cached, Live, Skip};
    let interactive = role.is_some_and(is_interactive_role) || has_primary_action;
    match (policy, cached, interactive) {
        (None, _, _) | (Selective, false, false) => Skip,
        (_, true, _) => Cached,
        (Full, false, _) | (Selective, false, true) => Live,
    }
}

#[cfg(target_os = "windows")]
struct OwnedSafeArray(*mut SAFEARRAY);

#[cfg(target_os = "windows")]
impl Drop for OwnedSafeArray {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let _ = unsafe { SafeArrayDestroy(self.0) };
        }
    }
}

#[cfg(target_os = "windows")]
pub(super) fn target_runtime_id(target: &IUIAutomationElement) -> NodeKey {
    let Ok(ptr) = (unsafe { target.GetRuntimeId() }) else {
        return NodeKey::Unavailable;
    };
    if ptr.is_null() {
        return NodeKey::Unavailable;
    }
    let guard = OwnedSafeArray(ptr);
    let (Ok(lo), Ok(hi)) = (unsafe { SafeArrayGetLBound(guard.0, 1) }, unsafe {
        SafeArrayGetUBound(guard.0, 1)
    }) else {
        return NodeKey::Unavailable;
    };
    if hi < lo {
        return NodeKey::Unavailable;
    }
    let len = (hi - lo + 1) as usize;
    let mut data = std::ptr::null_mut();
    if unsafe { SafeArrayAccessData(guard.0, &mut data) }.is_err() || data.is_null() {
        return NodeKey::Unavailable;
    }
    let ids = unsafe { std::slice::from_raw_parts(data.cast::<i32>(), len) }.to_vec();
    let _ = unsafe { SafeArrayUnaccessData(guard.0) };
    if ids.is_empty() {
        NodeKey::Unavailable
    } else {
        NodeKey::Runtime(ids)
    }
}

/// Reads `DescribedBy` and `ControllerFor` targets for one live or cached element.
#[cfg(target_os = "windows")]
pub(super) fn read_for_evidence(
    element: &UIAElement,
    policy: RelationReadPolicy,
    cached: bool,
    evidence: &LocatorEvidence,
    deadline: Deadline,
) -> Vec<(RelationKind, NodeKey)> {
    use WindowsRelationReadMode::{Cached, Live, Skip};
    let acts = evidence.ref_evidence.available_actions.known();
    let primary = acts.is_some_and(|actions| is_ref_able_role_actions("", actions));
    let role = evidence.role.known().map(String::as_str);
    let mode = relation_read_mode(policy, cached, role, primary);
    if mode == Skip {
        return Vec::new();
    }
    let raw = element.0.as_ref();
    let mut edges = Vec::new();
    for kind in [RelationKind::DescribedBy, RelationKind::Controls] {
        if deadline.is_expired() {
            break;
        }
        let array = match (mode, kind) {
            (Cached, RelationKind::DescribedBy) => unsafe { raw.CachedDescribedBy() },
            (Live, RelationKind::DescribedBy) => unsafe { raw.CurrentDescribedBy() },
            (Cached, RelationKind::Controls) => unsafe { raw.CachedControllerFor() },
            _ => unsafe { raw.CurrentControllerFor() },
        };
        let Ok(array) = array else { continue };
        let count = unsafe { array.Length() }
            .unwrap_or(0)
            .clamp(0, MAX_TARGETS_PER_KIND);
        for index in (0..count).take_while(|_| !deadline.is_expired()) {
            if let Ok(target) = unsafe { array.GetElement(index) } {
                let key = target_runtime_id(&target);
                if key != NodeKey::Unavailable {
                    edges.push((kind, key));
                }
            }
        }
    }
    edges
}

/// Captures one visited node's relations into the walk's shared `RelationIds` table.
pub(super) fn capture_node<S: TreeSource>(
    ids: Option<&mut RelationIds<Vec<i32>>>,
    source: &S,
    node: &S::Node,
    refreshed: Option<&S::Node>,
    ancestor_key: Option<&NodeKey>,
    evidence: &LocatorEvidence,
    budget: WalkBudget,
) -> ObservedRelations {
    let Some(ids) = ids else {
        return ObservedRelations::default();
    };
    if budget.deadline.is_expired() {
        return ObservedRelations::default();
    }
    let fallback;
    let own_id = match ancestor_key {
        Some(NodeKey::Runtime(id)) => id,
        _ => {
            fallback = refreshed.map(|item| source.identity(item));
            match fallback.as_ref() {
                Some(NodeKey::Runtime(id)) => id,
                _ => return ObservedRelations::default(),
            }
        }
    };
    let active = refreshed.unwrap_or(node);
    let edges = source.relations(active, evidence, budget.relations, budget.deadline);
    ids.observe(
        own_id.clone(),
        edges.into_iter().filter_map(|(kind, target)| match target {
            NodeKey::Runtime(target_id) => Some((kind, target_id)),
            NodeKey::Unavailable => None,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::walk::walker_fake::*;
    use agent_desktop_core::RelationNodeId;

    #[test]
    fn read_mode_gates_uncached_reads_and_keeps_cached_reads_enabled() {
        use RelationReadPolicy::{Full, None, Selective};
        use WindowsRelationReadMode::{Cached, Live, Skip};
        for (policy, cached, role, primary, expected) in [
            (None, true, Some("button"), true, Skip),
            (Selective, true, Some("group"), false, Cached),
            (Full, false, Some("group"), false, Live),
            (Selective, false, Some("button"), false, Live),
            (Selective, false, Some("group"), true, Live),
            (Selective, false, Some("group"), false, Skip),
        ] {
            assert_eq!(relation_read_mode(policy, cached, role, primary), expected);
        }
    }

    #[test]
    fn fake_walk_records_runtime_keys_and_skips_unavailable_nodes() {
        use RelationKind::{Controls, DescribedBy};
        let mut fake = FakeTree::default().with_children(1, &[2, 3, 4]).unkeyed(4);
        fake.reads.relations = [
            (1, vec![(DescribedBy, 3), (Controls, 4)]),
            (3, vec![(Controls, 2)]),
        ]
        .into();
        let mut ids = RelationIds::default();
        let evidence = fake.evidence(&1).1;
        let active = budget(4).with_relations(RelationReadPolicy::Selective);
        let cap = |slot: Option<&mut RelationIds<Vec<i32>>>, node| {
            let key = fake.identity(&node);
            capture_node(slot, &fake, &node, None, Some(&key), &evidence, active)
        };
        let root_rel = cap(Some(&mut ids), 1);
        let child_rel = cap(Some(&mut ids), 3);
        assert_eq!(root_rel.node_id, Some(RelationNodeId(1)));
        assert_eq!(root_rel.edges, [(DescribedBy, RelationNodeId(2))]);
        assert_eq!(child_rel.node_id, Some(RelationNodeId(2)));
        assert_eq!(child_rel.edges, [(Controls, RelationNodeId(3))]);
        assert!(cap(Some(&mut ids), 4).node_id.is_none());
        assert!(cap(None, 1).node_id.is_none());
        assert!(walk(&fake, active).tree.into_accessibility_tree().is_ok());
    }
}
