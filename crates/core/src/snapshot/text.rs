//! The text view of a snapshot: one indented line per presented node, ending
//! with the qualified ref of every actionable node, for a caller that reads a
//! window instead of parsing its JSON tree.

use crate::AccessibilityNode;
use crate::tree::{role_text, state};

/// Renders `root` as an outline with two spaces of indent per depth. A line
/// reads `role "name" = "value" [states] desc "..." hint "..." (N children) @ref`;
/// an empty field is left out and a secure value is written `<secure>`.
pub fn render(root: &AccessibilityNode) -> String {
    let mut out = String::new();
    write_node(root, 0, &mut out);
    out
}

fn write_node(node: &AccessibilityNode, depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("  ");
    }
    out.push_str(&node.role);

    let name = non_empty(node.identity.name.as_deref());
    let value = non_empty(node.identity.value.as_deref());
    let secure = node.presentation.states.iter().any(|s| s == state::SECURE);
    let primary = match (name, value) {
        (Some(name), _) => Some(name),
        (None, Some(value)) if !secure && role_text::value_is_the_readable_text(&node.role) => {
            Some(value)
        }
        _ => None,
    };
    if let Some(primary) = primary {
        out.push(' ');
        push_quoted(out, primary);
    }
    if let Some(value) = value.filter(|value| Some(*value) != primary) {
        out.push_str(" = ");
        if secure {
            out.push_str("<secure>");
        } else {
            push_quoted(out, value);
        }
    }
    if !node.presentation.states.is_empty() {
        out.push_str(" [");
        out.push_str(&node.presentation.states.join(", "));
        out.push(']');
    }
    if let Some(description) = non_empty(node.identity.description.as_deref()) {
        out.push_str(" desc ");
        push_quoted(out, description);
    }
    if let Some(hint) = non_empty(node.presentation.hint.as_deref()) {
        out.push_str(" hint ");
        push_quoted(out, hint);
    }
    if let Some(count) = node
        .children_count
        .filter(|count| *count as usize != node.children.len())
    {
        out.push_str(&format!(" ({count} children)"));
    }
    if node.subtree_truncated {
        out.push_str(" (truncated)");
    }
    if let Some(ref_id) = non_empty(node.ref_id.as_deref()) {
        out.push(' ');
        out.push_str(ref_id);
    }
    out.push('\n');

    for child in &node.children {
        write_node(child, depth + 1, out);
    }
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.trim().is_empty())
}

fn push_quoted(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out.push('"');
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
