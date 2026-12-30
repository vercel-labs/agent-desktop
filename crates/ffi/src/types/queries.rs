use std::os::raw::c_char;

use crate::types::{AdOptionalU64, AdOptionalUsize};

#[repr(C)]
pub struct AdFindControl {
    pub version: u32,
    pub selection: AdFindSelection,
    pub timeout_ms: u64,
}

pub const AD_FIND_CONTROL_SIZE: usize = 24;

const _: () = assert!(std::mem::size_of::<AdFindControl>() == AD_FIND_CONTROL_SIZE);

#[repr(C)]
pub struct AdFindFilter {
    pub identity: AdFindIdentity,
    pub has_text: *const c_char,
    pub states: AdFindStateSlice,
    pub has: *const AdFindQuery,
    pub has_not: *const AdFindQuery,
    pub exact: bool,
}

pub const AD_FIND_FILTER_SIZE: usize = 88;

const _: () = assert!(std::mem::size_of::<AdFindFilter>() == AD_FIND_FILTER_SIZE);

#[repr(C)]
pub struct AdFindIdentity {
    pub role: *const c_char,
    pub name: *const c_char,
    pub description: *const c_char,
    pub native_id: *const c_char,
    pub value: *const c_char,
}

pub const AD_FIND_IDENTITY_SIZE: usize = 40;

const _: () = assert!(std::mem::size_of::<AdFindIdentity>() == AD_FIND_IDENTITY_SIZE);

#[repr(C)]
pub struct AdFindQuery {
    pub control: AdFindControl,
    pub filter: AdFindFilter,
}

pub const AD_FIND_QUERY_VERSION: u32 = 1;
pub const AD_FIND_QUERY_SIZE: usize = 112;

const _: () = assert!(std::mem::size_of::<AdFindQuery>() == AD_FIND_QUERY_SIZE);

#[repr(C)]
pub struct AdFindSelection {
    pub kind: i32,
    pub nth: u32,
}

pub const AD_FIND_SELECTION_SIZE: usize = 8;

const _: () = assert!(std::mem::size_of::<AdFindSelection>() == AD_FIND_SELECTION_SIZE);

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdFindSelectionKind {
    Strict = 0,
    First = 1,
    Last = 2,
    Nth = 3,
}

impl AdFindSelectionKind {
    pub(crate) fn from_c(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Strict),
            1 => Some(Self::First),
            2 => Some(Self::Last),
            3 => Some(Self::Nth),
            _ => None,
        }
    }
}

#[repr(C)]
pub struct AdFindStatePredicate {
    pub token: *const c_char,
    pub expected: i32,
}

pub const AD_FIND_STATE_PREDICATE_SIZE: usize = 16;

const _: () = assert!(std::mem::size_of::<AdFindStatePredicate>() == AD_FIND_STATE_PREDICATE_SIZE);

#[repr(C)]
pub struct AdFindStateSlice {
    pub items: *const AdFindStatePredicate,
    pub count: usize,
}

pub const AD_FIND_STATE_SLICE_SIZE: usize = 16;

const _: () = assert!(std::mem::size_of::<AdFindStateSlice>() == AD_FIND_STATE_SLICE_SIZE);

/// Arguments for `ad_wait`, mirroring `core::commands::wait::WaitArgs` for
/// the pause/element/text/surface wait modes and predicates.
///
/// The core event-wait mode (`--event` / `--window-id`) is intentionally not
/// exposed over FFI in this release; `wait_args_from_ffi` always forwards
/// `event: None` and `window_id: None` to core. `mode.window` here is a
/// title-appearance wait (poll until a window with the given title exists),
/// which is a distinct semantic from the deferred event-wait mode.
///
/// Mode, predicate, and scope fields are grouped into named PODs. Optional
/// numbers use `AdOptional*`; optional strings are nullable pointers.
///
/// Callers must zero-initialize before use and verify layout via
/// `AD_WAIT_ARGS_SIZE` / `ad_wait_args_size()`.
#[repr(C)]
pub struct AdWaitArgs {
    pub mode: AdWaitMode,
    pub predicate: AdWaitPredicate,
    pub scope: AdWaitScope,
}

/// Pinned size of `AdWaitArgs` on 64-bit targets. The compile-time
/// assert below and the `ad_wait_args_size()` runtime getter form the
/// 3-layer pin: Rust const assert, C `_Static_assert` in the header,
/// and the test in `c_abi_layout.rs`.
pub const AD_WAIT_ARGS_SIZE: usize = 104;

const _: () = assert!(std::mem::size_of::<AdWaitArgs>() == AD_WAIT_ARGS_SIZE);

/// Returns the size of `AdWaitArgs` as compiled. Ctypes and other
/// foreign bindings must call this and compare against their own
/// `sizeof` before passing args to `ad_wait`.
#[unsafe(no_mangle)]
pub extern "C" fn ad_wait_args_size() -> usize {
    std::mem::size_of::<AdWaitArgs>()
}

#[repr(C)]
pub struct AdWaitMode {
    pub pause: AdOptionalU64,
    pub element: *const c_char,
    pub window: *const c_char,
    pub text: *const c_char,
    pub surfaces: AdWaitSurfaceModes,
}

pub const AD_WAIT_MODE_SIZE: usize = 48;

const _: () = assert!(std::mem::size_of::<AdWaitMode>() == AD_WAIT_MODE_SIZE);

#[repr(C)]
pub struct AdWaitPredicate {
    pub predicate: *const c_char,
    pub value: *const c_char,
    pub action: *const c_char,
    pub count: AdOptionalUsize,
}

pub const AD_WAIT_PREDICATE_SIZE: usize = 40;

const _: () = assert!(std::mem::size_of::<AdWaitPredicate>() == AD_WAIT_PREDICATE_SIZE);

#[repr(C)]
pub struct AdWaitScope {
    pub timeout_ms: u64,
    pub app: *const c_char,
}

pub const AD_WAIT_SCOPE_SIZE: usize = 16;

const _: () = assert!(std::mem::size_of::<AdWaitScope>() == AD_WAIT_SCOPE_SIZE);

#[repr(C)]
pub struct AdWaitSurfaceModes {
    pub menu: bool,
    pub menu_closed: bool,
    pub notification: bool,
}

pub const AD_WAIT_SURFACE_MODES_SIZE: usize = 3;

const _: () = assert!(std::mem::size_of::<AdWaitSurfaceModes>() == AD_WAIT_SURFACE_MODES_SIZE);
