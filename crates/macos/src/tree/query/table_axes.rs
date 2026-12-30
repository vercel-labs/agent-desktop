//! A web table publishes its cells twice over: once under each row, and again
//! under each column and a group of headers. Browsers list the rows, the
//! columns and that group side by side in `AXChildren`, so a plain walk meets
//! every cell and every control in it once per axis. A snapshot is twice its
//! size, one button carries two refs, and a locator that names one control
//! finds two.
//!
//! The rows are kept, because a row names the record its cells belong to. The
//! columns and the header group are left out only when the table answers for
//! its rows, only for elements the table itself reports as columns or header,
//! and only in web content: a native table draws its columns and header as
//! controls of their own. Every child kept retains the index it has in
//! `AXChildren`, which is the index a ref descends by.

use super::child_read::ChildRead;
use super::child_source::ChildIndices;
use crate::tree::AXElement;
use agent_desktop_core::Deadline;

const TABLE_ROLES: [&str; 2] = ["AXTable", "AXOutline"];
#[cfg(target_os = "macos")]
const MAX_PAGE_ANCESTRY: usize = 64;

fn is_table(role: Option<&str>) -> bool {
    role.is_some_and(|role| TABLE_ROLES.contains(&role))
}

/// The children left after removing each one `repeats` names, with the count
/// lowered by as many and the native indices untouched.
fn without(mut read: ChildRead, mut repeats: impl FnMut(&AXElement) -> bool) -> ChildRead {
    let loaded = read.elements.len();
    let mut indices = Vec::with_capacity(loaded);
    let mut kept = Vec::with_capacity(loaded);
    for (position, child) in read.elements.into_iter().enumerate() {
        if !repeats(&child) {
            indices.push(read.source_indices.index_of(position));
            kept.push(child);
        }
    }
    read.total_count = read.total_count.saturating_sub(loaded - kept.len());
    read.elements = kept;
    read.source_indices = ChildIndices::Explicit(indices);
    read
}

#[cfg(target_os = "macos")]
pub(crate) fn rows_only(
    element: &AXElement,
    role: Option<&str>,
    read: ChildRead,
    deadline: Deadline,
) -> ChildRead {
    use super::child_read_budget::ChildReadBudget;
    use crate::tree::same_element;

    if !is_table(role) || read.elements.len() < 2 {
        return read;
    }
    let listed = |attribute: &str, max_elements: usize| {
        let budget = ChildReadBudget {
            max_elements,
            boundary: false,
        };
        let read = super::child_read::read_attribute_children(element, attribute, budget, deadline);
        (read.complete && read.total_count > 0).then_some(read)
    };
    let Some(columns) = listed("AXColumns", read.elements.len()) else {
        return read;
    };
    if columns.truncated() || listed("AXRows", 0).is_none() || !in_web_page(element, deadline) {
        return read;
    }
    let header = crate::tree::properties::attributes::copy_element_attr_result(
        element, "AXHeader", deadline,
    )
    .ok()
    .flatten();
    without(read, |child| {
        columns
            .elements
            .iter()
            .chain(header.as_ref())
            .any(|repeated| same_element(child, repeated))
    })
}

/// Whether the table sits inside a page. A parent that cannot be read counts as
/// native, which leaves the children as they were.
#[cfg(target_os = "macos")]
fn in_web_page(table: &AXElement, deadline: Deadline) -> bool {
    use crate::tree::surface_read;

    let parent_of = |element: &AXElement| {
        surface_read::element(element, "AXParent", deadline)
            .ok()
            .flatten()
    };
    let mut current = parent_of(table);
    for _ in 0..MAX_PAGE_ANCESTRY {
        let Some(ancestor) = current else {
            return false;
        };
        let role = surface_read::string(&ancestor, "AXRole", deadline)
            .ok()
            .flatten();
        match role.as_deref() {
            Some("AXWebArea") => return true,
            None | Some("AXWindow" | "AXApplication") => return false,
            Some(_) => current = parent_of(&ancestor),
        }
    }
    false
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn rows_only(
    _element: &AXElement,
    _role: Option<&str>,
    read: ChildRead,
    _deadline: Deadline,
) -> ChildRead {
    read
}

#[cfg(test)]
#[path = "table_axes_tests.rs"]
mod tests;
