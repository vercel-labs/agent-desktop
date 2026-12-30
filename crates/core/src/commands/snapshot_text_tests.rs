use super::*;
use crate::adapter::{ActionOps, InputOps, ObservationOps, SystemOps, WindowFilter};
use crate::context::{CommandContext, WaitSelector};
use crate::refs::refs_test_support::HomeGuard;
use crate::{AccessibilityNode, AdapterError, WindowInfo};

fn text_args() -> SnapshotArgs {
    SnapshotArgs {
        app: None,
        window_id: None,
        max_depth: 8,
        include_bounds: false,
        interactive_only: false,
        compact: false,
        surface: SnapshotSurface::Window,
        skeleton: false,
        root_ref: None,
        timeout_ms: None,
        force_electron_a11y: false,
        since: None,
        text: true,
    }
}

fn node(role: &str, name: Option<&str>, value: Option<&str>) -> AccessibilityNode {
    AccessibilityNode {
        ref_id: None,
        role: role.into(),
        identity: crate::NodeIdentity {
            name: name.map(str::to_owned),
            value: value.map(str::to_owned),
            ..Default::default()
        },
        presentation: Default::default(),
        children_count: None,
        subtree_truncated: false,
        children: vec![],
    }
}

fn notes_window() -> AccessibilityNode {
    let mut submit = node("button", Some("Submit"), None);
    submit.presentation.available_actions = vec!["Press".into()];
    let mut window = node("window", Some("Notes"), None);
    window.children = vec![
        submit,
        node("textfield", Some("Title"), Some("Draft")),
        node("statictext", Some("Last saved today"), None),
    ];
    window
}

fn observed(
    root: AccessibilityNode,
) -> Result<crate::locator::live_locator::ObservedTree, AdapterError> {
    crate::adapter::observed_tree(
        &crate::locator::live_locator::ObservationRoot::Window(&WindowInfo {
            id: "w-1".into(),
            title: "Notes".into(),
            app: "Notes".into(),
            pid: crate::ProcessId::new(1),
            process_instance: Some("test-instance".into()),
            bounds: None,
            state: crate::WindowState::default(),
        }),
        root,
    )
}

struct TextSnapshotAdapter;

impl ObservationOps for TextSnapshotAdapter {
    fn observe_tree(
        &self,
        _root: crate::locator::live_locator::ObservationRoot<'_>,
        _request: &crate::locator::live_locator::ObservationRequest,
    ) -> Result<crate::locator::live_locator::ObservedTree, AdapterError> {
        observed(notes_window())
    }

    fn list_windows(
        &self,
        _filter: &WindowFilter,
        _deadline: crate::Deadline,
    ) -> Result<Vec<WindowInfo>, AdapterError> {
        Ok(vec![WindowInfo {
            id: "w-1".into(),
            title: "Notes".into(),
            app: "Notes".into(),
            pid: crate::ProcessId::new(1),
            process_instance: Some("test-instance".into()),
            bounds: None,
            state: crate::WindowState {
                is_focused: true,
                ..Default::default()
            },
        }])
    }
}

impl ActionOps for TextSnapshotAdapter {}

impl InputOps for TextSnapshotAdapter {}

impl SystemOps for TextSnapshotAdapter {
    fn supported_surfaces(&self) -> Vec<SnapshotSurface> {
        vec![SnapshotSurface::Window]
    }
}

struct WaitTextSnapshotAdapter;

impl ObservationOps for WaitTextSnapshotAdapter {
    fn list_windows(
        &self,
        filter: &WindowFilter,
        deadline: crate::Deadline,
    ) -> Result<Vec<WindowInfo>, AdapterError> {
        TextSnapshotAdapter.list_windows(filter, deadline)
    }

    fn observe_tree(
        &self,
        _root: crate::locator::live_locator::ObservationRoot<'_>,
        _request: &crate::locator::live_locator::ObservationRequest,
    ) -> Result<crate::locator::live_locator::ObservedTree, AdapterError> {
        observed(notes_window())
    }
}

impl ActionOps for WaitTextSnapshotAdapter {}

impl InputOps for WaitTextSnapshotAdapter {}

impl SystemOps for WaitTextSnapshotAdapter {
    fn supported_surfaces(&self) -> Vec<SnapshotSurface> {
        vec![SnapshotSurface::Window]
    }
}

#[test]
fn text_snapshot_presents_the_tree_as_an_outline_with_its_saved_refs() {
    let _guard = HomeGuard::new();
    let mut args = text_args();
    args.app = Some("Notes".into());
    let context = CommandContext::default();

    let value = execute(args, &TextSnapshotAdapter, &context).unwrap();

    assert_eq!(value["format"], "text");
    assert!(value.get("tree").is_none());
    let snapshot_id = value["snapshot_id"].as_str().expect("a snapshot id");
    let text = value["text"].as_str().expect("a text view");
    assert!(text.starts_with("window \"Notes\"\n"), "{text}");
    assert!(text.contains("  button \"Submit\" @"), "{text}");
    assert!(
        text.contains("  textfield \"Title\" = \"Draft\" @"),
        "{text}"
    );
    assert!(
        text.contains("  statictext \"Last saved today\"\n"),
        "{text}"
    );

    let refmap = crate::refs::refs_store::RefStore::for_session(context.session_id())
        .unwrap()
        .load_snapshot(snapshot_id)
        .unwrap();
    let refs: Vec<&str> = text
        .split_whitespace()
        .filter(|word| word.starts_with('@'))
        .collect();
    assert_eq!(refs.len(), 2, "{text}");
    assert_eq!(value["ref_count"], 2);
    for ref_id in refs {
        let (target, local) = crate::refs::ref_token::resolve_ref_target(ref_id).unwrap();
        assert_eq!(target, snapshot_id);
        assert!(
            refmap.get(&local).is_some(),
            "{ref_id} is not in the refmap"
        );
    }
}

#[test]
fn text_snapshot_with_since_is_rejected() {
    let mut args = text_args();
    args.since = Some("s8f3k2p9".into());

    let err = execute(args, &TextSnapshotAdapter, &CommandContext::default())
        .expect_err("--text with --since must fail");

    assert_eq!(err.code(), "INVALID_ARGS");
    assert!(
        err.to_string()
            .contains("--text cannot be combined with --since")
    );
}

#[test]
fn a_text_wait_for_snapshot_returns_its_matched_outline() {
    let _guard = HomeGuard::new();
    let mut args = text_args();
    args.app = Some("Notes".into());
    let context = CommandContext::default().with_wait_selector(Some(WaitSelector {
        query_raw: "button:Submit".into(),
        gone: false,
        timeout_ms: 5_000,
    }));

    let value = execute(args, &WaitTextSnapshotAdapter, &context).unwrap();

    assert_eq!(value["format"], "text");
    assert_eq!(value["matched_selector"], "button:Submit");
    assert!(value.get("tree").is_none());
    let text = value["text"].as_str().expect("a text view");
    assert!(text.contains("button \"Submit\" @"), "{text}");
}
