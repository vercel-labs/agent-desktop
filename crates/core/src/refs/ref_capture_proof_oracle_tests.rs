//! Bounded proofs for the capture proof: that its Euler interval is exactly the
//! scope members, and that its scoped verdict equals a three-valued walk of them.

use std::collections::HashMap;

use super::{CaptureProof, ref_tree_index::TreeIndex};
use crate::locator::LocatorQuery;
use crate::locator::live_locator::{
    IdentifierEvidence, LocatorEvidence, LocatorField, LocatorRefEvidence, LocatorStats,
    ObservationSource, ObservedSubtree, ObservedTree, materialize_ref_entry,
};
use crate::refs::{
    ref_alloc::allocate_refs,
    ref_alloc_config::{RefAllocConfig, RefAllocOptions, RefAllocScope, RefAllocSource},
    ref_full_predicate::FullPredicate,
    ref_live_predicate::LivePredicate,
    ref_scope_resolve::{Miss, match_in_scope, members},
    refs_validate::MAX_PATH_DEPTH,
};
use crate::{
    ElementIdentifier, IdentifierKind, IdentityMatch, IdentityProof, ProcessId, RefEntry, RefMap,
    SnapshotSurface, WindowInfo,
};

fn window_source() -> ObservationSource {
    ObservationSource::Window {
        window: WindowInfo {
            id: "w-1".into(),
            title: "Fixture".into(),
            app: "Fixture".into(),
            pid: ProcessId::new(1),
            process_instance: Some("test-instance".into()),
            bounds: None,
            state: crate::WindowState::default(),
        },
        surface: SnapshotSurface::Window,
        renderer_accessibility_forced: false,
    }
}

fn evidence_of(role: &str, name: &str) -> LocatorEvidence {
    LocatorEvidence {
        role: LocatorField::Known(role.into()),
        name: LocatorField::Known(name.into()),
        description: LocatorField::Absent,
        value: LocatorField::Absent,
        identifiers: IdentifierEvidence::typed(Vec::new(), None, true),
        states: LocatorField::Known(Vec::new()),
        ref_evidence: LocatorRefEvidence {
            bounds: LocatorField::Absent,
            window_bounds: LocatorField::Absent,
            available_actions: LocatorField::Known(Vec::new()),
            descriptors: Default::default(),
        },
    }
}

fn identifier(value: &str) -> ElementIdentifier {
    ElementIdentifier {
        kind: IdentifierKind::AxIdentifier,
        value: value.into(),
    }
}

fn subtree(evidence: LocatorEvidence, children: Vec<ObservedSubtree>) -> ObservedSubtree {
    ObservedSubtree::new(evidence, children, true, None)
}

fn observed(roots: Vec<ObservedSubtree>) -> ObservedTree {
    ObservedTree::from_roots(roots, window_source(), LocatorStats::default(), true)
        .expect("the fixture observes")
}

fn entry_at(tree: &ObservedTree, index: usize) -> RefEntry {
    materialize_ref_entry(&tree.nodes[index], &tree.source, &LocatorQuery::default())
}

fn position(tree: &ObservedTree, name: &str) -> usize {
    tree.nodes
        .iter()
        .position(|node| node.evidence.name.known().map(String::as_str) == Some(name))
        .expect("the fixture holds the named node")
}

fn parent_arrays(size: usize) -> Vec<Vec<usize>> {
    let mut generated = vec![vec![usize::MAX; size]];
    for child in 1..size {
        let mut next = Vec::new();
        for parents in &generated {
            for parent in 0..child {
                let mut candidate = parents.clone();
                candidate[child] = parent;
                next.push(candidate);
            }
        }
        generated = next;
    }
    generated
}

fn subtree_from_parents(
    index: usize,
    parents: &[usize],
    evidence: &dyn Fn(usize) -> LocatorEvidence,
) -> ObservedSubtree {
    let children = (1..parents.len())
        .filter(|child| parents[*child] == index)
        .map(|child| subtree_from_parents(child, parents, evidence))
        .collect();
    subtree(evidence(index), children)
}

#[test]
fn every_tree_index_interval_is_exactly_the_scope_members() {
    let mut checked = 0;
    for size in 1..=6 {
        for parents in parent_arrays(size) {
            let named = |index| evidence_of("group", &format!("n{index}"));
            let tree = observed(vec![subtree_from_parents(0, &parents, &named)]);
            let index = TreeIndex::build(&tree);
            assert_eq!(members(&tree, None).len(), tree.nodes.len());
            for scope in 0..tree.nodes.len() {
                let interval = index.tin[scope] + 1..=index.tout[scope];
                let mut inside: Vec<usize> = (0..tree.nodes.len())
                    .filter(|node| interval.contains(&index.tin[*node]))
                    .collect();
                let mut expected = members(&tree, Some(scope));
                expected.sort_unstable();
                inside.sort_unstable();
                assert_eq!(inside, expected, "tree {parents:?} scope {scope}");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 873, "every ordered tree up to six nodes");
}

#[test]
fn a_unique_panel_scopes_a_save_button_a_sibling_panel_left_unread() {
    let mut unread = evidence_of("button", "");
    unread.name = LocatorField::Unknown;
    let tree = observed(vec![subtree(
        evidence_of("window", "Fixture"),
        vec![
            subtree(
                evidence_of("panel", "Panel A"),
                vec![subtree(evidence_of("button", "Save"), Vec::new())],
            ),
            subtree(
                evidence_of("panel", "Panel B"),
                vec![subtree(unread, Vec::new())],
            ),
        ],
    )]);
    let proof = CaptureProof::new(&tree);
    let save = position(&tree, "Save");
    let panel_a = position(&tree, "Panel A");
    let mut entry = entry_at(&tree, save);
    proof.prove_node(&mut entry, save);
    let predicate = FullPredicate::of_entry(&entry);

    assert_eq!(
        proof.proof_in(None, &predicate, save),
        IdentityProof::Unproven
    );
    assert_eq!(entry.identity.proof, IdentityProof::Unique);
    assert_eq!(entry.scope.chain.len(), 1);
    assert_eq!(entry.scope.chain[0].name.as_deref(), Some("Panel A"));
    assert_eq!(match_in_scope(&tree, Some(panel_a), &predicate), Ok(save));
    assert_eq!(match_in_scope(&tree, None, &predicate), Err(Miss::Unknown));
}

fn oracle_proof_in(
    tree: &ObservedTree,
    scope: Option<usize>,
    predicate: &FullPredicate<'_>,
    index: usize,
) -> IdentityProof {
    let exhaustive = matches!(
        tree.source,
        ObservationSource::Window { .. } | ObservationSource::Application { .. }
    ) && tree.is_exhaustive();
    if !exhaustive {
        return IdentityProof::Unproven;
    }
    let mut found = None;
    let mut unread = false;
    for member in members(tree, scope) {
        let live = LivePredicate::observed(&tree.nodes[member].evidence);
        match predicate.compare(&live) {
            IdentityMatch::Match if found.is_some() => return IdentityProof::Twins,
            IdentityMatch::Match => found = Some(member),
            IdentityMatch::Unknown => unread = true,
            IdentityMatch::NoMatch => {}
        }
    }
    match found {
        _ if unread => IdentityProof::Unproven,
        Some(member) if member == index => IdentityProof::Unique,
        _ => IdentityProof::Unproven,
    }
}

fn assert_agrees(tree: &ObservedTree, context: &str) {
    let proof = CaptureProof::new(tree);
    let mut all: Vec<Option<usize>> = (0..tree.nodes.len()).map(Some).collect();
    all.insert(0, None);
    for index in 0..tree.nodes.len() {
        let origin = entry_at(tree, index);
        let predicate = FullPredicate::of_entry(&origin);
        for &scope in &all {
            let verdict = proof.proof_in(scope, &predicate, index);
            let walked = oracle_proof_in(tree, scope, &predicate, index);
            assert_eq!(verdict, walked, "{context} index {index} scope {scope:?}");
        }
    }
}

fn pooled(roles: &[&str], names: &[&str], masks: &[usize], index: usize) -> LocatorEvidence {
    let mut built = evidence_of(roles[index], names[index]);
    match masks[index] {
        0 => built.name = LocatorField::Unknown,
        1 => built.description = LocatorField::Unknown,
        2 => built.identifiers = IdentifierEvidence::typed([identifier("shared")], None, false),
        3 => built.identifiers = IdentifierEvidence::typed([identifier("shared")], None, true),
        4 => built.value = LocatorField::Known(names[index].into()),
        5 => built.description = LocatorField::Known("hint".into()),
        _ => built.role = LocatorField::Unknown,
    }
    built
}

#[test]
fn small_trees_agree_with_a_three_valued_walk_of_every_scope() {
    let roles = ["button", "textfield", "panel"];
    let names = ["", "Save", "Save", "9"];
    for size in 3..=5 {
        for parents in parent_arrays(size) {
            for variant in 0..4 {
                let drawn: Vec<&str> = (0..size)
                    .map(|index| roles[(index + variant) % roles.len()])
                    .collect();
                let called: Vec<&str> = (0..size)
                    .map(|index| names[(index * 3 + variant) % names.len()])
                    .collect();
                let masks: Vec<usize> = (0..size).map(|index| (index * 5 + variant) % 7).collect();
                let labelled = |index| pooled(&drawn, &called, &masks, index);
                let tree = observed(vec![subtree_from_parents(0, &parents, &labelled)]);
                assert_agrees(&tree, &format!("{parents:?} variant {variant}"));
            }
        }
    }
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
}

#[test]
fn four_hundred_seeded_trees_agree_with_the_walk_of_every_scope() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let roles = ["button", "textfield", "panel", "list"];
    let names = ["", "Save", "Save", "9", "Panel"];
    for round in 0..400 {
        let size = 1 + rng.below(35);
        let mut parents = vec![usize::MAX];
        for child in 1..size {
            parents.push(rng.below(child));
        }
        let drawn: Vec<&str> = (0..size).map(|_| roles[rng.below(roles.len())]).collect();
        let called: Vec<&str> = (0..size).map(|_| names[rng.below(names.len())]).collect();
        let masks: Vec<usize> = (0..size).map(|_| rng.below(7)).collect();
        let labelled = |index| pooled(&drawn, &called, &masks, index);
        let tree = observed(vec![subtree_from_parents(0, &parents, &labelled)]);
        assert_agrees(&tree, &format!("round {round} parents {parents:?}"));
    }
}

fn config<'a>(
    capture: Option<&'a CaptureProof<'a>>,
    scope: RefAllocScope<'a>,
) -> RefAllocConfig<'a> {
    RefAllocConfig {
        options: RefAllocOptions::default(),
        source: RefAllocSource {
            pid: ProcessId::new(1),
            app: Some("Test"),
            window_id: None,
            window_title: Some("Test Window"),
            window_bounds_hash: None,
            process_instance: Some("test-instance"),
            surface: SnapshotSurface::Window,
        },
        scope,
        capture,
    }
}

#[test]
fn a_skeleton_anchor_never_records_the_name_of_its_unread_value() {
    let mut read = evidence_of("scrollbar", "Position");
    read.value = LocatorField::Unknown;
    read.identifiers = IdentifierEvidence::absent().with_element_token("axtok1:beef");
    let truncated = ObservedSubtree::new(read, Vec::new(), true, Some(12));
    let mut tree = observed(vec![subtree(
        evidence_of("window", "Fixture"),
        vec![truncated],
    )]);
    let (root, _, _) = tree.project_partial().expect("the fixture projects");
    let proof = CaptureProof::new(&tree);
    let mut refmap = RefMap::new();
    let scope = RefAllocScope {
        root_ref_id: None,
        path_prefix: &[],
    };
    allocate_refs(root, &mut refmap, &config(Some(&proof), scope)).expect("the fixture allocates");

    let entry = refmap
        .get("@e1")
        .expect("the truncated scrollbar anchors a skeleton");
    assert_eq!(entry.identity.role, "scrollbar");
    assert_eq!(entry.identity.name, None);
}

#[test]
fn a_drill_past_the_path_depth_limit_fails_instead_of_dropping_refs() {
    let mut root = crate::adapter::minimal_accessibility_node("panel", "Deep");
    root.children = vec![crate::adapter::minimal_accessibility_node("button", "Save")];
    let prefix = vec![0_usize; MAX_PATH_DEPTH];
    let scope = RefAllocScope {
        root_ref_id: Some("@e1"),
        path_prefix: &prefix,
    };
    let mut refmap = RefMap::new();
    let error = allocate_refs(root, &mut refmap, &config(None, scope)).expect_err("a deep drill");

    assert_eq!(error.code(), "INVALID_ARGS");
    assert_eq!(error.to_string(), "RefEntry path is too deep");
    assert!(refmap.is_empty(), "a refused drill must allocate nothing");
}

fn plain_entry(owner: Option<String>, path: Vec<usize>) -> RefEntry {
    let mut entry = crate::adapter::minimal_ref_entry("button", Some("Target"));
    entry.scope.root_ref = owner;
    entry.scope.path = path.into_iter().collect();
    entry
}

#[test]
fn a_drill_removes_every_owned_ref_through_a_deep_ownership_chain() {
    let mut inner = HashMap::new();
    for id in 1..=600_u32 {
        let owner = (id > 1).then(|| format!("@e{}", id - 1));
        inner.insert(format!("@e{id}"), plain_entry(owner, vec![id as usize]));
    }
    let mut map = RefMap::new();
    map.inner = inner;
    map.counter = 600;
    map.validate().expect("the chain is canonical");
    map.remove_by_root_ref("@e1");
    assert_eq!(map.len(), 1);
    assert!(map.get("@e1").is_some());
}

fn validate_key(key: &str) -> String {
    let mut map = RefMap::new();
    let entry = plain_entry(None, vec![0]);
    map.inner.insert(key.to_string(), entry);
    map.counter = 1;
    map.validate().expect_err(key).to_string()
}

#[test]
fn validate_keeps_the_two_ref_key_verdicts_it_reports() {
    let invalid = "RefMap contains an invalid ref key";
    for key in ["@e0", "@e00", "@e4294967296", "@e1a", "@e", "@", "@e 1"] {
        assert_eq!(validate_key(key), invalid, "{key}");
    }
    let non_canonical = "RefMap contains a non-canonical ref key";
    for key in ["@e01", "@e+1", "@e0001"] {
        assert_eq!(validate_key(key), non_canonical, "{key}");
    }
    let mut canonical = RefMap::new();
    let entry = plain_entry(None, vec![0]);
    canonical.inner.insert("@e7".into(), entry);
    canonical.counter = 7;
    canonical.validate().expect("a canonical key validates");
}
