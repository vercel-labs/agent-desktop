use super::*;
use crate::{
    ProcessId, RefMap, SnapshotOwner, WindowInfo, WindowState,
    adapter::minimal_accessibility_node,
    refs::{refs_store::RefStore, refs_test_support::HomeGuard},
};
use serde_json::Value;

fn node(
    role: &str,
    name: &str,
    ref_id: Option<&str>,
    kids: Vec<AccessibilityNode>,
) -> AccessibilityNode {
    let mut node = minimal_accessibility_node(role, name);
    node.ref_id = ref_id.map(str::to_owned);
    node.children = kids;
    node
}

fn result(tree: AccessibilityNode, window_id: &str) -> SnapshotResult {
    SnapshotResult {
        tree,
        refmap: RefMap::new(),
        owner: SnapshotOwner::Window(WindowInfo {
            id: window_id.into(),
            title: "Doc".into(),
            app: "Fixture".into(),
            pid: ProcessId::new(1),
            process_instance: None,
            bounds: None,
            state: WindowState::default(),
        }),
        snapshot_id: None,
        complete: true,
        nodes_observed: 0,
        identity_unproven: None,
    }
}

fn opts() -> TreeOptions {
    TreeOptions::default()
}

fn form(value: &str) -> AccessibilityNode {
    let mut field = node("textfield", "Name", Some("@e2"), vec![]);
    field.identity.value = Some(value.into());
    node(
        "window",
        "Doc",
        None,
        vec![node("button", "OK", Some("@e1"), vec![]), field],
    )
}

fn captured(result: &SnapshotResult) -> Value {
    let bytes = Baseline::capture(result, &opts()).expect("baseline fits");
    serde_json::from_slice(&bytes).expect("baseline parses")
}

#[test]
fn capture_records_one_node_per_tree_node_with_path_role_and_ref() {
    let record = captured(&result(form("a"), "w1"));
    let nodes = record["nodes"].as_array().unwrap();
    let keys: Vec<(&str, &str, Option<&str>)> = nodes
        .iter()
        .map(|n| {
            (
                n["p"].as_str().unwrap(),
                n["r"].as_str().unwrap(),
                n["e"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        keys,
        [
            ("0", "window", None),
            ("0.0", "button", Some("@e1")),
            ("0.1", "textfield", Some("@e2")),
        ]
    );
    assert_eq!(record["complete"], true);
}

#[test]
fn the_digest_follows_a_printed_field_and_the_scope_follows_the_target() {
    let a = captured(&result(form("a"), "w1"));
    let b = captured(&result(form("b"), "w1"));
    assert_eq!(a["nodes"][1]["d"], b["nodes"][1]["d"]);
    assert_ne!(a["nodes"][2]["d"], b["nodes"][2]["d"]);
    let other_window = captured(&result(form("a"), "w2"));
    assert_ne!(a["scope"], other_window["scope"]);
    let mut narrowed = opts();
    narrowed.interactive_only = true;
    let live = result(form("a"), "w1");
    assert_ne!(scope_of(&live, &opts()), scope_of(&live, &narrowed));
}

#[test]
fn an_incomplete_read_is_recorded_as_incomplete() {
    let mut partial = result(form("a"), "w1");
    partial.complete = false;
    assert_eq!(captured(&partial)["complete"], false);
}

#[test]
fn a_secure_value_is_never_stored_and_never_changes_the_digest() {
    let secure_field = |value: &str| {
        let mut field = node("textfield", "Password", None, vec![]);
        field.identity.value = Some(value.into());
        field.presentation.states.push(state::SECURE.into());
        node("window", "Doc", None, vec![field])
    };
    let old = result(secure_field("hunter2-secret"), "w1");
    let bytes = Baseline::capture(&old, &opts()).unwrap();
    assert!(!String::from_utf8(bytes).unwrap().contains("hunter2"));
    let changed = result(secure_field("changed"), "w1");
    assert_eq!(captured(&old)["nodes"], captured(&changed)["nodes"]);
}

#[test]
fn an_oversized_tree_saves_no_baseline() {
    let kids = (0..40_000)
        .map(|i| node("button", &format!("b{i}"), Some("@e1"), vec![]))
        .collect();
    let big = result(node("window", "Doc", None, kids), "w1");
    assert!(Baseline::capture(&big, &opts()).is_none());
}

#[test]
fn the_record_is_saved_inside_its_snapshot_directory_only_when_given() {
    let _home = HomeGuard::new();
    let store = RefStore::new().unwrap();
    let live = result(form("a"), "w1");
    let bytes = Baseline::capture(&live, &opts());
    let with = store
        .save_new_snapshot_with_baseline(&live.refmap, bytes.as_deref(), false)
        .unwrap();
    let without = store.save_new_snapshot(&live.refmap).unwrap();
    let file = |id: &str| store.active_snapshot_dir(id).unwrap().join(BASELINE_FILE);
    assert_eq!(std::fs::read(file(&with)).unwrap(), bytes.unwrap());
    assert!(!file(&without).exists());
}

struct FailingCacheWrite;

impl crate::PrivateFileOps for FailingCacheWrite {
    fn write_cache_atomic(&self, _path: &std::path::Path, _bytes: &[u8]) -> std::io::Result<()> {
        Err(std::io::Error::other("disk full"))
    }
}

#[test]
fn a_failed_baseline_write_still_saves_the_snapshot_without_a_baseline() {
    let _home = HomeGuard::new();
    let store = RefStore::new().unwrap();
    let live = result(form("a"), "w1");
    let bytes = Baseline::capture(&live, &opts());
    let saved = crate::storage::private_file_ops::with_test_ops_override(
        std::rc::Rc::new(FailingCacheWrite),
        || store.save_new_snapshot_with_baseline(&live.refmap, bytes.as_deref(), false),
    )
    .unwrap();
    assert!(store.active_snapshot_dir(&saved).is_ok());
    assert_eq!(
        store.latest_snapshot_id().unwrap().as_deref(),
        Some(&*saved)
    );
    assert!(
        !store
            .active_snapshot_dir(&saved)
            .unwrap()
            .join(BASELINE_FILE)
            .exists()
    );
}

#[test]
fn capture_stops_recording_nodes_once_the_budget_is_spent() {
    let kids = (0..100)
        .map(|i| node("button", &format!("b{i}"), None, vec![]))
        .collect();
    let tree = node("window", "Doc", None, kids);
    let (mut nodes, mut budget) = (Vec::new(), 5 * NODE_OVERHEAD);
    assert!(nodes_of(&tree, "0", &mut budget, &mut nodes).is_none());
    assert!(nodes.len() < 6);
}
