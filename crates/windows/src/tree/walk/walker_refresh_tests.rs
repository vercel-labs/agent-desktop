use crate::tree::properties::property_ids::TreeProperty;
use crate::tree::test_support::text;
use crate::tree::walk::walker_fake::{FakeTree, budget, walk};

const STALE: &str = "lsass.exe";
const FRESH: &str = "conhost.exe";

fn named(
    node: i32,
    name: &str,
) -> (
    i32,
    [(TreeProperty, crate::tree::properties::PropertyOutcome); 1],
) {
    (node, [(TreeProperty::Name, text(name))])
}

fn walked_names(fake: &FakeTree) -> Vec<Option<String>> {
    let root = walk(fake, budget(10))
        .tree
        .into_accessibility_tree()
        .expect("a complete walk projects");
    root.children
        .iter()
        .map(|child| child.identity.name.clone())
        .collect()
}

fn list_of_rows() -> FakeTree {
    let (row, stale) = named(2, STALE);
    let (leaf, leaf_reads) = named(3, "leaf");
    let (fresh_row, fresh) = named(12, FRESH);
    let (_, fresh_leaf) = named(13, FRESH);
    FakeTree::default()
        .with_children(1, &[row, leaf])
        .with_children(row, &[4])
        .reading(row, &stale)
        .reading(leaf, &leaf_reads)
        .reading(fresh_row, &fresh)
        .reading(13, &fresh_leaf)
        .refreshing_to(row, fresh_row)
        .refreshing_to(leaf, 13)
}

/// The identity a row publishes comes from the read made right after its cells
/// were read, not from the earlier sibling enumeration that found it.
#[test]
fn a_row_with_cells_publishes_the_read_made_beside_its_cells() {
    let names = walked_names(&list_of_rows());
    assert_eq!(names[0].as_deref(), Some(FRESH));
}

#[test]
fn a_leaf_keeps_the_read_its_enumeration_made() {
    let names = walked_names(&list_of_rows());
    assert_eq!(names[1].as_deref(), Some("leaf"));
}

/// A node at a depth boundary publishes a count of the children it did not
/// walk, never the children themselves, so there is no row and cell pair for a
/// second read to keep in step: the re-read is skipped rather than paid for and,
/// when it would fault, allowed to discard a subtree that was never published.
#[test]
fn a_boundary_node_is_not_read_again() {
    let (row, stale) = named(2, STALE);
    let fake = FakeTree::default()
        .with_children(1, &[row])
        .reading(1, &stale)
        .failing_to_refresh(1);

    let outcome = walk(&fake, budget(0));

    assert!(
        outcome.failures.is_empty(),
        "the boundary node's children are never published, so its second read has nothing to keep in step"
    );
    let (root, complete, _) = outcome
        .tree
        .into_accessibility_tree_partial()
        .expect("a boundary walk projects");
    assert!(complete);
    assert!(root.children.is_empty());
    assert_eq!(root.children_count, Some(1));
}

#[test]
fn a_row_that_cannot_be_read_again_reports_the_fault_and_omits_stale_identity() {
    let (row, stale) = named(2, STALE);
    let fake = FakeTree::default()
        .with_children(1, &[row])
        .with_children(row, &[3])
        .reading(row, &stale)
        .failing_to_refresh(row);
    let outcome = walk(&fake, budget(10));
    let failure = outcome
        .failures
        .first()
        .expect("refresh failure must be recorded");
    assert_eq!(failure.details.as_ref().unwrap()["axis"], "refresh");
    let (root, complete, _) = outcome
        .tree
        .into_accessibility_tree_partial()
        .expect("partial walk projects");
    assert!(!complete);
    assert!(
        root.children
            .iter()
            .all(|child| child.identity.name.as_deref() != Some(STALE))
    );
}

#[test]
fn a_boundary_node_counts_children_without_prefetching_cache() {
    use std::cell::Cell;

    struct CountingSource {
        inner: FakeTree,
        cached_first: Cell<usize>,
        cached_next: Cell<usize>,
        uncached_first: Cell<usize>,
        uncached_next: Cell<usize>,
    }

    impl crate::tree::walk::walker::TreeSource for CountingSource {
        type Node = i32;

        fn first_child(&self, node: &i32) -> Result<i32, crate::tree::automation::UiaFailure> {
            self.cached_first.set(self.cached_first.get() + 1);
            self.inner.first_child(node)
        }

        fn next_sibling(&self, node: &i32) -> Result<i32, crate::tree::automation::UiaFailure> {
            self.cached_next.set(self.cached_next.get() + 1);
            self.inner.next_sibling(node)
        }

        fn first_child_uncached(
            &self,
            node: &i32,
        ) -> Result<i32, crate::tree::automation::UiaFailure> {
            self.uncached_first.set(self.uncached_first.get() + 1);
            self.inner.first_child(node)
        }

        fn next_sibling_uncached(
            &self,
            node: &i32,
        ) -> Result<i32, crate::tree::automation::UiaFailure> {
            self.uncached_next.set(self.uncached_next.get() + 1);
            self.inner.next_sibling(node)
        }

        fn refreshed(&self, node: &i32) -> Result<i32, crate::tree::automation::UiaFailure> {
            self.inner.refreshed(node)
        }

        fn identity(&self, node: &i32) -> crate::tree::walk::walker::NodeKey {
            self.inner.identity(node)
        }

        fn same_element(&self, left: &i32, right: &i32) -> bool {
            self.inner.same_element(left, right)
        }

        fn evidence(
            &self,
            node: &i32,
        ) -> (
            crate::tree::properties::ElementProperties,
            agent_desktop_core::LocatorEvidence,
            u64,
        ) {
            self.inner.evidence(node)
        }

        fn is_web_wrapper(
            &self,
            node: &i32,
            properties: &crate::tree::properties::ElementProperties,
        ) -> bool {
            self.inner.is_web_wrapper(node, properties)
        }
    }

    let source = CountingSource {
        inner: FakeTree::default().with_children(1, &[2, 3]),
        cached_first: Cell::new(0),
        cached_next: Cell::new(0),
        uncached_first: Cell::new(0),
        uncached_next: Cell::new(0),
    };
    let window = crate::tree::walk::walker_fake::window();
    let outcome = crate::tree::walk::walker::walk_from_root(
        &source,
        &1,
        &agent_desktop_core::ObservationRoot::Window(&window),
        agent_desktop_core::SnapshotSurface::Window,
        budget(0),
    )
    .expect("boundary walk succeeds");

    let (root, complete, _) = outcome
        .tree
        .into_accessibility_tree_partial()
        .expect("boundary walk projects");
    assert!(complete);
    assert!(root.children.is_empty());
    assert_eq!(root.children_count, Some(2));
    assert_eq!(source.cached_first.get(), 0);
    assert_eq!(source.cached_next.get(), 0);
    assert_eq!(source.uncached_first.get(), 1);
    assert_eq!(source.uncached_next.get(), 2);
}
