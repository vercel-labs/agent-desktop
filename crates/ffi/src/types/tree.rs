use std::os::raw::c_char;

use crate::types::AdRect;

#[repr(C)]
pub struct AdElementState {
    pub role: *const c_char,
    pub states: *mut *mut c_char,
    pub state_count: u32,
    pub value: *const c_char,
}

pub const AD_ELEMENT_STATE_SIZE: usize = 32;

const _: () = assert!(std::mem::size_of::<AdElementState>() == AD_ELEMENT_STATE_SIZE);

#[unsafe(no_mangle)]
pub extern "C" fn ad_element_state_size() -> usize {
    std::mem::size_of::<AdElementState>()
}

#[repr(C)]
pub struct AdNode {
    pub content: AdNodeContent,
    pub presentation: AdNodePresentation,
    pub relation: AdNodeRelation,
}

pub const AD_NODE_SIZE: usize = 112;

const _: () = assert!(std::mem::size_of::<AdNode>() == AD_NODE_SIZE);

#[repr(C)]
pub struct AdNodeContent {
    pub ref_id: *const c_char,
    pub role: *const c_char,
    pub name: *const c_char,
    pub value: *const c_char,
    pub description: *const c_char,
    pub hint: *const c_char,
}

pub const AD_NODE_CONTENT_SIZE: usize = 48;

const _: () = assert!(std::mem::size_of::<AdNodeContent>() == AD_NODE_CONTENT_SIZE);

#[repr(C)]
pub struct AdNodePresentation {
    pub states: *mut *mut c_char,
    pub bounds: AdRect,
    pub state_count: u32,
    pub has_bounds: bool,
}

pub const AD_NODE_PRESENTATION_SIZE: usize = 48;

const _: () = assert!(std::mem::size_of::<AdNodePresentation>() == AD_NODE_PRESENTATION_SIZE);

#[repr(C)]
pub struct AdNodeRelation {
    pub parent_index: i32,
    pub child_start: u32,
    pub child_count: u32,
}

pub const AD_NODE_RELATION_SIZE: usize = 12;

const _: () = assert!(std::mem::size_of::<AdNodeRelation>() == AD_NODE_RELATION_SIZE);

#[repr(C)]
pub struct AdNodeTree {
    pub nodes: *mut AdNode,
    pub count: u32,
}

/// Options for `ad_get_tree_exact`.
///
/// `surface` is stored as `int32_t` so foreign callers cannot write
/// an invalid discriminant into a Rust enum slot. Valid values are the
/// discriminants of `AdSnapshotSurface`; out-of-range values return
/// `AD_RESULT_ERR_INVALID_ARGS`.
#[repr(C)]
pub struct AdTreeOptions {
    pub max_depth: u8,
    pub include_bounds: bool,
    pub interactive_only: bool,
    pub compact: bool,
    pub surface: i32,
}
