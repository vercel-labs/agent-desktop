use super::*;
use crate::{AccessibilityNode, NodeIdentity, NodePresentation};

fn node(role: &str, name: Option<&str>) -> AccessibilityNode {
    AccessibilityNode {
        ref_id: None,
        role: role.into(),
        identity: NodeIdentity {
            name: name.map(str::to_owned),
            ..Default::default()
        },
        presentation: NodePresentation::default(),
        children_count: None,
        subtree_truncated: false,
        children: Vec::new(),
    }
}

#[test]
fn a_node_line_carries_its_identity_and_ref() {
    let mut button = node("button", Some("Save"));
    button.ref_id = Some("@s1:e2".into());
    button.identity.description = Some("Save the note".into());
    button.presentation.hint = Some("saves the file".into());
    button.presentation.states = vec!["disabled".into()];
    button.presentation.available_actions = vec!["Press".into()];
    let mut root = node("window", Some("Notes"));
    root.children = vec![button];

    assert_eq!(
        render(&root),
        "window \"Notes\"\n  button \"Save\" [disabled] desc \"Save the note\" hint \"saves the file\" @s1:e2\n"
    );
}

#[test]
fn a_value_equal_to_the_name_is_written_once() {
    let mut field = node("textfield", Some("Title"));
    field.identity.value = Some("Title".into());

    assert_eq!(render(&field), "textfield \"Title\"\n");
}

#[test]
fn a_typed_field_with_no_name_reads_its_value_as_the_phrase() {
    let mut field = node("textfield", None);
    field.identity.value = Some("Meeting notes".into());
    let mut text = node("statictext", None);
    text.identity.value = Some("Last edited today".into());
    let mut group = node("group", None);
    group.identity.value = Some("row-3".into());

    assert_eq!(render(&field), "textfield \"Meeting notes\"\n");
    assert_eq!(render(&text), "statictext = \"Last edited today\"\n");
    assert_eq!(render(&group), "group = \"row-3\"\n");
}

#[test]
fn quotes_control_characters_and_backslashes_in_a_phrase() {
    let mut label = node("button", Some("Say \"hi\"\nnow\t\\"));

    label.identity.value = Some("line1\r\nline2".into());

    assert_eq!(
        render(&label),
        "button \"Say \\\"hi\\\"\\nnow\\t\\\\\" = \"line1\\r\\nline2\"\n"
    );
}

#[test]
fn a_secure_value_is_never_written_out() {
    let mut field = node("textfield", Some("Password"));
    field.identity.value = Some("hunter2".into());
    field.presentation.states = vec!["secure".into()];
    let mut unnamed = node("textfield", None);
    unnamed.identity.value = Some("hunter2".into());
    unnamed.presentation.states = vec!["secure".into()];
    for (node, expected) in [
        (field, "textfield \"Password\" = <secure> [secure]\n"),
        (unnamed, "textfield = <secure> [secure]\n"),
    ] {
        let rendered = render(&node);
        assert_eq!(rendered, expected);
        assert!(!rendered.contains("hunter2"));
    }
}

#[test]
fn a_cut_container_shows_its_child_count_and_truncation() {
    let mut skeleton = node("group", Some("Sidebar"));
    skeleton.children_count = Some(26);
    let mut cut = node("list", Some("Rows"));
    cut.children_count = Some(3);
    cut.children = vec![node("row", Some("One"))];
    cut.subtree_truncated = true;
    let mut complete = node("group", Some("Toolbar"));
    complete.children = vec![node("button", Some("Send"))];

    assert_eq!(render(&skeleton), "group \"Sidebar\" (26 children)\n");
    assert_eq!(
        render(&cut),
        "list \"Rows\" (3 children) (truncated)\n  row \"One\"\n"
    );
    assert_eq!(render(&complete), "group \"Toolbar\"\n  button \"Send\"\n");
}

#[test]
fn a_blank_name_is_left_out() {
    let mut blank = node("group", Some("  "));
    blank.identity.value = Some(String::new());

    assert_eq!(render(&blank), "group\n");
}
