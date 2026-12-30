use std::os::raw::c_char;

use crate::types::{AdRect, AdStringSlice};

pub const AD_EXACT_REF_ENTRY_VERSION: u32 = 2;
pub const AD_EXACT_REF_ENTRY_SIZE: usize = 224;

/// Additive exact-identity payload for low-level struct-based ref actions.
///
/// Callers must set `version` to `AD_EXACT_REF_ENTRY_VERSION`, `size` to
/// `AD_EXACT_REF_ENTRY_SIZE`, and `process_instance` to the generation token
/// emitted by the snapshot. When `entry.identity.native_id` is non-null,
/// `identifier_kind` must name its exact platform identifier namespace.
#[repr(C)]
pub struct AdExactRefEntry {
    pub version: u32,
    pub size: u32,
    pub entry: AdRefEntry,
    pub process_instance: *const c_char,
    pub identifier_kind: i32,
}

const _: () = assert!(std::mem::size_of::<AdExactRefEntry>() == AD_EXACT_REF_ENTRY_SIZE);

#[unsafe(no_mangle)]
pub extern "C" fn ad_exact_ref_entry_size() -> usize {
    std::mem::size_of::<AdExactRefEntry>()
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdIdentifierKind {
    AxIdentifier = 0,
    AxDomIdentifier = 1,
    AutomationId = 2,
    RuntimeId = 3,
    AtspiObjectPath = 4,
    GridCell = 5,
}

impl AdIdentifierKind {
    pub(crate) fn from_c(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::AxIdentifier),
            1 => Some(Self::AxDomIdentifier),
            2 => Some(Self::AutomationId),
            3 => Some(Self::RuntimeId),
            4 => Some(Self::AtspiObjectPath),
            5 => Some(Self::GridCell),
            _ => None,
        }
    }

    pub(crate) fn to_core(self) -> agent_desktop_core::IdentifierKind {
        match self {
            Self::AxIdentifier => agent_desktop_core::IdentifierKind::AxIdentifier,
            Self::AxDomIdentifier => agent_desktop_core::IdentifierKind::AxDomIdentifier,
            Self::AutomationId => agent_desktop_core::IdentifierKind::AutomationId,
            Self::RuntimeId => agent_desktop_core::IdentifierKind::RuntimeId,
            Self::AtspiObjectPath => agent_desktop_core::IdentifierKind::AtspiObjectPath,
            Self::GridCell => agent_desktop_core::IdentifierKind::GridCell,
        }
    }
}

#[repr(C)]
pub struct AdRefCapabilities {
    pub states: AdStringSlice,
    pub available_actions: AdStringSlice,
}

pub const AD_REF_CAPABILITIES_SIZE: usize = 32;

const _: () = assert!(std::mem::size_of::<AdRefCapabilities>() == AD_REF_CAPABILITIES_SIZE);

#[repr(C)]
pub struct AdRefEntry {
    pub process: AdRefProcess,
    pub identity: AdRefIdentity,
    pub geometry: AdRefGeometry,
    pub capabilities: AdRefCapabilities,
    pub source: AdRefSource,
    pub scope: AdRefScope,
}

pub const AD_REF_ENTRY_SIZE: usize = 200;

/// Per-field input caps enforced when converting an `AdRefEntry` at the C
/// boundary, sized from what real accessibility trees produce (a handful of
/// states/actions, double-digit path depth) with generous headroom. Mirrored
/// in the header so callers can validate before calling.
pub const AD_MAX_REF_STATES: usize = 64;
pub const AD_MAX_REF_ACTIONS: usize = 32;
pub const AD_MAX_REF_PATH_DEPTH: usize = 128;

const _: () = assert!(std::mem::size_of::<AdRefEntry>() == AD_REF_ENTRY_SIZE);

#[unsafe(no_mangle)]
pub extern "C" fn ad_ref_entry_size() -> usize {
    std::mem::size_of::<AdRefEntry>()
}

#[repr(C)]
pub struct AdRefGeometry {
    pub bounds: AdRect,
    pub bounds_hash: u64,
    pub has_bounds: bool,
    pub has_bounds_hash: bool,
    /// Coordinate frame of `bounds`; use an `AD_BOUNDS_SPACE_*` constant.
    /// macOS and Windows geometry must be screen-relative. Linux geometry
    /// must be window-relative.
    pub bounds_space: i32,
}

pub const AD_BOUNDS_SPACE_UNKNOWN: i32 = 0;
pub const AD_BOUNDS_SPACE_SCREEN: i32 = 1;
pub const AD_BOUNDS_SPACE_WINDOW: i32 = 2;

pub const AD_REF_GEOMETRY_SIZE: usize = 48;

const _: () = assert!(std::mem::size_of::<AdRefGeometry>() == AD_REF_GEOMETRY_SIZE);

#[repr(C)]
pub struct AdRefIdentity {
    pub role: *const c_char,
    pub name: *const c_char,
    pub value: *const c_char,
    pub description: *const c_char,
    pub native_id: *const c_char,
}

pub const AD_REF_IDENTITY_SIZE: usize = 40;

const _: () = assert!(std::mem::size_of::<AdRefIdentity>() == AD_REF_IDENTITY_SIZE);

#[repr(C)]
pub struct AdRefProcess {
    pub pid: u32,
}

pub const AD_REF_PROCESS_SIZE: usize = 4;

const _: () = assert!(std::mem::size_of::<AdRefProcess>() == AD_REF_PROCESS_SIZE);

#[repr(C)]
pub struct AdRefScope {
    pub root_ref: *const c_char,
    pub path: *const u32,
    pub path_count: usize,
    pub path_is_absolute: bool,
}

pub const AD_REF_SCOPE_SIZE: usize = 32;

const _: () = assert!(std::mem::size_of::<AdRefScope>() == AD_REF_SCOPE_SIZE);

#[repr(C)]
pub struct AdRefSource {
    pub app: *const c_char,
    pub window_id: *const c_char,
    pub window_title: *const c_char,
    pub window_bounds_hash: u64,
    pub surface: i32,
    pub has_window_bounds_hash: bool,
}

pub const AD_REF_SOURCE_SIZE: usize = 40;

const _: () = assert!(std::mem::size_of::<AdRefSource>() == AD_REF_SOURCE_SIZE);
