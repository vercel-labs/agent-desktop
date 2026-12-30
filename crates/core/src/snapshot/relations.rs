use std::collections::{HashMap, HashSet};

use crate::{
    AccessibilityNode, NodeRelations, ObservedTree, RelationEntry, RelationKind, RelationNodeId,
    tree::state,
};

const MAX_INLINE_TEXT_CHARS: usize = 120;
type EdgeMap = HashMap<RelationNodeId, Vec<(RelationKind, RelationNodeId)>>;

/// What a relation target offers once snapshot refs have been allocated.
enum Target<'a> {
    Ref(&'a str),
    Text(&'a str),
    Nothing,
}

fn render(kind: RelationKind, target: Target<'_>) -> Option<RelationEntry> {
    use RelationKind::{Controls, DescribedBy, ErrorMessage};
    match (kind, target) {
        (_, Target::Ref(id)) => Some(RelationEntry::Ref(id.to_owned())),
        (ErrorMessage | DescribedBy, Target::Text(t)) => Some(RelationEntry::Text(t.to_owned())),
        (Controls, Target::Text(_)) | (_, Target::Nothing) => None,
    }
}

/// Whether `index` or any ancestor in `observed` carries the `secure` state.
pub(crate) fn has_secure_ancestor(observed: &ObservedTree, index: usize) -> bool {
    observed.nodes.get(index).is_some_and(|target| {
        observed.nodes.iter().any(|n| {
            let sec = n
                .evidence
                .states
                .known()
                .is_some_and(|s| state::has_state(s, state::SECURE));
            sec && target.path.starts_with(&n.path)
        })
    })
}

/// Pre-allocation relation plan collected from the observed and projected trees.
pub(crate) struct RelationPlan {
    edges_by_source: EdgeMap,
    target_text: HashMap<RelationNodeId, Option<String>>,
}

#[derive(Default)]
struct Scan {
    wanted: HashSet<RelationNodeId>,
    present: HashSet<RelationNodeId>,
    text: HashMap<RelationNodeId, Option<String>>,
}

impl RelationPlan {
    /// Collects edges and safe fallback text from `presented`; returns `None` when unlinked.
    pub(crate) fn before_allocation(
        observed: &ObservedTree,
        presented: &AccessibilityNode,
        root_in_secure: bool,
    ) -> Option<Self> {
        let (mut edges_by_source, mut scan) = (EdgeMap::new(), Scan::default());
        for node in &observed.nodes {
            if let Some(src) = node
                .relations
                .node_id
                .filter(|_| !node.relations.edges.is_empty())
            {
                let list = edges_by_source.entry(src).or_default();
                for &edge in &node.relations.edges {
                    if !list.contains(&edge) {
                        list.push(edge);
                        scan.wanted.insert(edge.1);
                    }
                }
            }
        }
        if edges_by_source.is_empty() {
            return None;
        }
        collect_presented(presented, root_in_secure, &mut scan);
        edges_by_source.retain(|src, edges| {
            edges.retain(|(_, target)| scan.present.contains(target));
            scan.present.contains(src) && !edges.is_empty()
        });
        (!edges_by_source.is_empty()).then_some(Self {
            edges_by_source,
            target_text: scan.text,
        })
    }

    /// Whether any planned `error_message` or `described_by` edge has inline text to publish.
    pub(crate) fn has_inline_text_candidate(&self) -> bool {
        self.edges_by_source
            .values()
            .flatten()
            .any(|(kind, target)| {
                matches!(kind, RelationKind::ErrorMessage | RelationKind::DescribedBy)
                    && self
                        .target_text
                        .get(target)
                        .and_then(Option::as_deref)
                        .is_some()
            })
    }

    /// Resolves planned edges onto the post-allocation snapshot tree.
    pub(crate) fn publish(self, tree: &mut AccessibilityNode) {
        let mut refs = HashMap::new();
        collect_refs(tree, &mut refs);
        self.apply(tree, &refs);
    }

    fn apply(&self, node: &mut AccessibilityNode, refs: &HashMap<RelationNodeId, String>) {
        let mut relations = NodeRelations::default();
        let edges = node
            .presentation
            .relation_node
            .and_then(|id| self.edges_by_source.get(&id));
        for &(kind, target_id) in edges.into_iter().flatten() {
            let text = self.target_text.get(&target_id).and_then(Option::as_deref);
            let target = match (refs.get(&target_id), text) {
                (Some(ref_id), _) => Target::Ref(ref_id),
                (None, Some(t)) => Target::Text(t),
                (None, None) => Target::Nothing,
            };
            if let Some(entry) = render(kind, target) {
                relations.push(kind, entry);
            }
        }
        if !relations.is_empty() {
            node.presentation.relations = Some(relations);
        }
        node.children.iter_mut().for_each(|c| self.apply(c, refs));
    }
}

fn collect_presented(node: &AccessibilityNode, in_secure: bool, scan: &mut Scan) -> bool {
    let self_secure = state::has_state(&node.presentation.states, state::SECURE);
    let subtree_secure = node.children.iter().fold(self_secure, |sec, c| {
        sec | collect_presented(c, in_secure || self_secure, scan)
    });
    if let Some(id) = node.presentation.relation_node {
        scan.present.insert(id);
        if in_secure || subtree_secure {
            scan.text.insert(id, None);
        } else if scan.wanted.contains(&id)
            && !scan.text.contains_key(&id)
            && let Some(text) = extract_node_text(node)
        {
            scan.text.insert(id, Some(text));
        }
    }
    subtree_secure
}

fn collect_refs(node: &AccessibilityNode, refs: &mut HashMap<RelationNodeId, String>) {
    if let (Some(id), Some(ref_id)) = (node.presentation.relation_node, node.ref_id.as_ref()) {
        refs.entry(id).or_insert_with(|| ref_id.clone());
    }
    node.children.iter().for_each(|c| collect_refs(c, refs));
}

fn extract_node_text(node: &AccessibilityNode) -> Option<String> {
    let (mut out, mut seen) = (String::new(), HashSet::new());
    collect_text(node, &mut out, &mut seen);
    if out.is_empty() {
        None
    } else if out.chars().count() <= MAX_INLINE_TEXT_CHARS {
        Some(out)
    } else {
        let prefix: String = out.chars().take(MAX_INLINE_TEXT_CHARS - 3).collect();
        Some(format!("{}...", prefix.trim_end()))
    }
}

fn collect_text(node: &AccessibilityNode, out: &mut String, seen: &mut HashSet<RelationNodeId>) {
    if node
        .presentation
        .relation_node
        .is_some_and(|id| !seen.insert(id))
    {
        return;
    }
    let id = &node.identity;
    let own = [&id.name, &id.value, &id.description]
        .into_iter()
        .filter_map(|f| f.as_deref())
        .find(|s| !s.trim().is_empty());
    let before = out.len();
    for word in own.into_iter().flat_map(str::split_whitespace) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
        if out.chars().count() > MAX_INLINE_TEXT_CHARS {
            return;
        }
    }
    if out.len() == before {
        for child in &node.children {
            if out.chars().count() <= MAX_INLINE_TEXT_CHARS {
                collect_text(child, out, seen);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locator::live_locator::test_support as obs;
    use crate::{NodeIdentity, NodePresentation, ObservedRelations};
    use RelationEntry::{Ref, Text};
    use RelationKind::{Controls, DescribedBy, ErrorMessage};

    fn mk(id: u32, name: Option<&str>, ref_id: Option<&str>) -> AccessibilityNode {
        AccessibilityNode {
            ref_id: ref_id.map(str::to_owned),
            role: "group".into(),
            identity: NodeIdentity {
                name: name.map(str::to_owned),
                ..Default::default()
            },
            presentation: NodePresentation {
                relation_node: Some(RelationNodeId(id)),
                ..Default::default()
            },
            children_count: None,
            subtree_truncated: false,
            children: Vec::new(),
        }
    }

    #[test]
    fn resolves_refs_inlines_capped_text_dedups_tables_and_redacts_secure() {
        let mut src = obs::node(0, obs::evidence("group", None), vec![], &[]);
        let edges = [
            (ErrorMessage, 2),
            (DescribedBy, 3),
            (Controls, 4),
            (Controls, 5),
            (ErrorMessage, 6),
            (DescribedBy, 8),
        ];
        src.relations = ObservedRelations {
            node_id: Some(RelationNodeId(1)),
            edges: edges.map(|(k, id)| (k, RelationNodeId(id))).into(),
        };
        let observed = obs::tree(vec![src], vec![0], true);
        let mut sec = mk(7, Some("secret"), None);
        sec.presentation.states = vec![state::SECURE.into()];
        let mut blank = mk(2, Some("   "), None);
        blank.identity.value = Some("  Invalid   email ".into());
        let (mut sec_box, mut tbl, mut pre, long) = (
            mk(6, None, None),
            mk(8, None, None),
            mk(10, None, None),
            "word ".repeat(30),
        );
        sec_box.children.push(sec);
        tbl.children
            .extend([mk(11, Some("Cell"), None), mk(11, Some("Cell"), None)]);
        pre.children.extend([
            mk(1, None, None),
            blank,
            mk(3, Some(&long), None),
            mk(4, None, None),
            mk(5, Some("Panel"), None),
            sec_box,
            tbl,
            mk(1, None, None),
        ]);
        let mut post = mk(10, None, None);
        post.children.extend([
            mk(1, None, Some("@e1")),
            mk(4, None, Some("@e2")),
            mk(1, None, Some("@e3")),
        ]);
        RelationPlan::before_allocation(&observed, &pre, false)
            .unwrap()
            .publish(&mut post);
        let rel = post.children[0].presentation.relations.as_ref().unwrap();
        assert_eq!(rel.error_message, [Text("Invalid email".into())]);
        assert_eq!(rel.controls, [Ref("@e2".into())]);
        assert!(
            matches!(&rel.described_by[0], Text(t) if t.ends_with("...") && t.chars().count() <= MAX_INLINE_TEXT_CHARS)
        );
        assert_eq!(rel.described_by[1], Text("Cell".into()));
        assert_eq!(
            post.children[2]
                .presentation
                .relations
                .as_ref()
                .unwrap()
                .error_message,
            rel.error_message
        );
        let mut red = mk(10, None, None);
        red.children.push(mk(1, None, Some("@e1")));
        RelationPlan::before_allocation(&observed, &pre, true)
            .unwrap()
            .publish(&mut red);
        assert!(red.children[0].presentation.relations.is_none());
    }
}
