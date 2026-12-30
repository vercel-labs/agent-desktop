use crate::{AccessibilityNode, AppError, refs::validate_snapshot_id};

pub(crate) fn qualify_ref_id(snapshot_id: &str, local_ref: &str) -> String {
    format!(
        "@{snapshot_id}:{}",
        local_ref.strip_prefix('@').unwrap_or(local_ref)
    )
}

pub(crate) fn qualify_tree_refs(tree: &mut AccessibilityNode, snapshot_id: &str) {
    if let Some(local_ref) = tree.ref_id.as_deref() {
        tree.ref_id = Some(qualify_ref_id(snapshot_id, local_ref));
    }
    for child in &mut tree.children {
        qualify_tree_refs(child, snapshot_id);
    }
}

pub(crate) fn resolve_ref_target(ref_id: &str) -> Result<(String, String), AppError> {
    parse_ref(ref_id).ok_or_else(|| invalid_ref(ref_id))
}

fn parse_ref(ref_id: &str) -> Option<(String, String)> {
    let without_at = ref_id.strip_prefix('@')?;
    let (snapshot_id, element_number) = without_at.rsplit_once(":e")?;
    validate_snapshot_id(snapshot_id).ok()?;
    let local_ref = format!("@e{element_number}");
    is_local_ref(&local_ref).then(|| (snapshot_id.to_string(), local_ref))
}

#[cfg(test)]
pub(crate) fn qualify_for_test(ref_id: &str, snapshot_id: Option<&str>) -> String {
    match snapshot_id {
        Some(snapshot_id) if is_local_ref(ref_id) => qualify_ref_id(snapshot_id, ref_id),
        _ => ref_id.to_string(),
    }
}

pub(crate) fn validate_ref_token(ref_id: &str) -> Result<(), AppError> {
    resolve_ref_target(ref_id).map(|_| ())
}

fn is_local_ref(ref_id: &str) -> bool {
    ref_id.strip_prefix("@e").is_some_and(|digits| {
        !digits.is_empty()
            && digits.len() <= 10
            && digits.chars().all(|character| character.is_ascii_digit())
            && digits.parse::<u32>().is_ok_and(|number| number > 0)
    })
}

const REF_SUGGESTION: &str = "Use the snapshot-qualified ref that snapshot prints, for example @s8f3k2p9:e1. A bare @eN ref is not accepted. Pass ref_id as printed: it already holds the snapshot id. In zsh write \"@${SID}:e1\", because an unbraced @$SID:e1 reads :e as a modifier.";

const EMPTY_REF_SUGGESTION: &str = "The ref is empty: the variable meant to hold it was unset or empty, usually because the find, snapshot, or jq step that fills it matched nothing or failed. Check that step printed a ref_id such as @s8f3k2p9:e1 before acting, and run find or snapshot again if it did not.";

const TEXT_REF_SUGGESTION: &str = "This is not a ref. A ref comes from snapshot or find and starts with @, for example @s8f3k2p9:e1. To act on an element by its name, find it first, for example find --app <app> --name \"Save\" --first, and pass the ref_id it prints.";

fn invalid_ref(ref_id: &str) -> AppError {
    AppError::invalid_input_with_suggestion(
        format!("Invalid ref_id '{ref_id}': expected @<snapshot_id>:e<N>"),
        ref_shape_suggestion(ref_id),
    )
}

/// The suggestion for the shape the invalid value has: empty, padded with
/// whitespace, several values at once, missing its `@`, or plain text
/// instead of a ref.
fn ref_shape_suggestion(ref_id: &str) -> String {
    let trimmed = ref_id.trim();
    if trimmed.is_empty() {
        return EMPTY_REF_SUGGESTION.to_string();
    }
    if trimmed != ref_id && parse_ref(trimmed).is_some() {
        return format!(
            "This ref has spaces or a line break around it. Pass it without them, as {trimmed}."
        );
    }
    if trimmed.contains(char::is_whitespace) {
        if let Some(one) = trimmed
            .split_whitespace()
            .find(|token| parse_ref(token).is_some())
        {
            return format!(
                "This value holds more than one ref, or text around the ref, often because a find or jq step printed several matches. Pass exactly one ref, for example {one}."
            );
        }
    }
    if !trimmed.starts_with('@') {
        let with_at = format!("@{trimmed}");
        if parse_ref(&with_at).is_some() {
            return format!(
                "This ref is missing its leading @. Pass it as {with_at}, exactly as snapshot prints it."
            );
        }
        if !is_local_ref(&with_at) {
            return TEXT_REF_SUGGESTION.to_string();
        }
    }
    REF_SUGGESTION.to_string()
}

#[cfg(test)]
#[path = "ref_token_tests.rs"]
mod tests;
