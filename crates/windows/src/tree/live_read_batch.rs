//! Batched single-element property read using `CachePolicy` and a per-thread
//! `UICacheRequest`, falling back to the bounded live read when caching is
//! skipped or unavailable.

use crate::tree::automation::{automation_client, failure_of, uia_failure_error};
use crate::tree::document_text::{
    document_text, read_live_with_document_text, settle_document_text, wants_document_text,
};
use crate::tree::element::UIAElement;
use crate::tree::properties::ElementProperties;
use crate::tree::properties::property_ids::TreeProperty;
use crate::tree::walk::cache::{CachePolicy, build_walk_cache_request, policy_for_root};
use agent_desktop_core::{AdapterError, Deadline};
use std::cell::RefCell;
use uiautomation::core::UICacheRequest;

thread_local! {
    /// The cache request for a single-element live read, built once per thread.
    static LIVE_READ_CACHE: RefCell<Option<UICacheRequest>> = const { RefCell::new(None) };
}

/// Reads the walk property set for one element, batching via
/// `build_updated_cache` when `policy_for_root` returns `Batch` and
/// falling back to the bounded live read when it returns `Skip` or when
/// cache request creation fails. Returns the cached element handle so
/// `read_label` can read `LabeledBy` from the same batch.
pub(crate) fn read_properties(
    element: &UIAElement,
    deadline: Deadline,
    want_value: bool,
) -> (ElementProperties, Vec<AdapterError>, Option<UIAElement>) {
    if policy_for_root(element) == CachePolicy::Batch {
        if let Some(cache) = live_read_cache_request() {
            if deadline.is_expired() {
                return (
                    ElementProperties::from_reads(Vec::new()),
                    vec![deadline.timeout_error()],
                    None,
                );
            }
            return match element.0.build_updated_cache(&cache) {
                Ok(updated) => {
                    let updated = UIAElement::from(updated);
                    let (mut properties, errors) =
                        crate::tree::properties::read_cached(&updated, &TreeProperty::WALK_SET);
                    if want_value && wants_document_text(&properties) {
                        settle_document_text(&mut properties, document_text(element, deadline));
                    }
                    (properties, errors, Some(updated))
                }
                Err(error) => {
                    let mapped = uia_failure_error(
                        failure_of(&error),
                        "read an element's live properties",
                    );
                    (
                        ElementProperties::from_reads(Vec::new()),
                        vec![mapped],
                        None,
                    )
                }
            };
        }
    }
    let (properties, errors) = if want_value {
        read_live_with_document_text(element, deadline)
    } else {
        crate::tree::properties::read_live_bounded(element, deadline)
    };
    (properties, errors, None)
}

fn live_read_cache_request() -> Option<UICacheRequest> {
    let client = automation_client().ok()?;
    LIVE_READ_CACHE.with(|cell| {
        if cell.borrow().is_none() {
            *cell.borrow_mut() =
                build_walk_cache_request(&client, &TreeProperty::WALK_SET).ok();
        }
        cell.borrow().clone()
    })
}
