#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! # agent-desktop FFI
//!
//! C-ABI surface over `PlatformAdapter`. Exposes
//! `libagent_desktop_ffi.{dylib,so,dll}` to Python / Swift / Go / Node /
//! C++ consumers.
//!
//! ## Thread safety
//!
//! Adapters are safe to call from multiple host threads. Native element handles
//! are thread-affine registry capabilities and must be used and released on the
//! thread that resolved them. Desktop mutations are serialized by the adapter's
//! cross-process interaction lease.
//!
//! ## Build profile
//!
//! The cdylib must be built with the workspace's `release-ffi` profile:
//!
//! ```text
//! cargo build --profile release-ffi -p agent-desktop-ffi
//! ```
//!
//! The workspace `release` profile keeps `panic = "abort"` to hold the
//! CLI under its size budget; the cdylib needs `panic = "unwind"` so the
//! `trap_panic` boundary actually catches. Both profiles coexist.
//!
//! ## Error model
//!
//! Every `AdResult`-returning fn sets thread-local last-error details on
//! failure. The pointer returned by `ad_last_error_message()` survives
//! any number of subsequent successful calls on the same thread; only
//! the next *failing* call rotates it. Matches POSIX `errno` semantics.

#[cfg(panic = "abort")]
compile_error!(
    "agent-desktop-ffi requires panic=unwind; build with --profile release-ffi, not --release"
);

pub(crate) mod abi_version;
pub(crate) mod actions;
pub(crate) mod adapter;
pub(crate) mod apps;
pub(crate) mod commands;
pub(crate) mod convert;
pub(crate) mod displays;
pub(crate) mod enum_validation;
pub mod error;
pub(crate) mod ffi_try;
pub(crate) mod input;
pub(crate) mod log_callback;
pub(crate) mod notifications;
pub(crate) mod observation;
pub(crate) mod opaque_id;
pub(crate) mod operation;
#[cfg(feature = "panic-injection")]
pub(crate) mod panic_injection;
pub(crate) mod pointer_guard;
pub(crate) mod resource;
pub(crate) mod screenshot;
pub(crate) mod session_lease;
pub(crate) mod surfaces;
pub(crate) mod tree;
pub(crate) mod types;
pub(crate) mod windows;

pub use abi_version::AD_ABI_VERSION_MAJOR;
pub use adapter::AdAdapter;
pub use error::AdResult;
pub use types::actions::AdActionKind;
pub use types::actions::AdDeliveryDisposition;
pub use types::actions::AdRetryDisposition;
pub use types::actions::AdStepMechanism;
pub use types::actions::{AD_ACTION_RESULT_SIZE, AdActionResult, ad_action_result_size};
pub use types::actions::{AD_ACTION_SIZE, AdAction, ad_action_size};
pub use types::actions::{AD_ACTION_STEP_SIZE, AdActionStep, ad_action_step_size};
pub use types::actions::{AD_DELIVERY_SEMANTICS_SIZE, AdDeliverySemantics};
pub use types::geometry::AdNativeHandle;
pub use types::geometry::AdPoint;
pub use types::geometry::AdRect;
pub use types::geometry::{AD_OPTIONAL_U64_SIZE, AdOptionalU64};
pub use types::geometry::{AD_OPTIONAL_USIZE_SIZE, AdOptionalUsize};
pub use types::geometry::{AD_STRING_SLICE_SIZE, AdStringSlice};
pub use types::input::AdDirection;
pub use types::input::AdKeyCombo;
pub use types::input::AdMouseButton;
pub use types::input::AdMouseEvent;
pub use types::input::AdMouseEventKind;
pub use types::input::AdScrollParams;
pub use types::input::{AD_DRAG_PARAMS_SIZE, AdDragParams, ad_drag_params_size};
pub use types::input::{AD_MODIFIER_CMD, AdModifier};
pub use types::notifications::AdNotificationFilter;
pub use types::notifications::AdNotificationInfo;
pub use types::notifications::AdNotificationList;
pub use types::notifications::{AD_NOTIFICATION_ACTION_REQUEST_SIZE, AdNotificationActionRequest};
pub use types::notifications::{AD_NOTIFICATION_IDENTITY_SIZE, AdNotificationIdentity};
pub use types::policy_kind::AdPolicyKind;
pub use types::queries::AdFindSelectionKind;
pub use types::queries::{AD_FIND_CONTROL_SIZE, AdFindControl};
pub use types::queries::{AD_FIND_FILTER_SIZE, AdFindFilter};
pub use types::queries::{AD_FIND_IDENTITY_SIZE, AdFindIdentity};
pub use types::queries::{AD_FIND_QUERY_SIZE, AD_FIND_QUERY_VERSION, AdFindQuery};
pub use types::queries::{AD_FIND_SELECTION_SIZE, AdFindSelection};
pub use types::queries::{AD_FIND_STATE_PREDICATE_SIZE, AdFindStatePredicate};
pub use types::queries::{AD_FIND_STATE_SLICE_SIZE, AdFindStateSlice};
pub use types::queries::{AD_WAIT_ARGS_SIZE, AdWaitArgs, ad_wait_args_size};
pub use types::queries::{AD_WAIT_MODE_SIZE, AdWaitMode};
pub use types::queries::{AD_WAIT_PREDICATE_SIZE, AdWaitPredicate};
pub use types::queries::{AD_WAIT_SCOPE_SIZE, AdWaitScope};
pub use types::queries::{AD_WAIT_SURFACE_MODES_SIZE, AdWaitSurfaceModes};
pub use types::refs::AdIdentifierKind;
pub use types::refs::{
    AD_BOUNDS_SPACE_SCREEN, AD_BOUNDS_SPACE_UNKNOWN, AD_BOUNDS_SPACE_WINDOW, AD_REF_GEOMETRY_SIZE,
    AdRefGeometry,
};
pub use types::refs::{
    AD_EXACT_REF_ENTRY_SIZE, AD_EXACT_REF_ENTRY_VERSION, AdExactRefEntry, ad_exact_ref_entry_size,
};
pub use types::refs::{
    AD_MAX_REF_ACTIONS, AD_MAX_REF_PATH_DEPTH, AD_MAX_REF_STATES, AD_REF_ENTRY_SIZE, AdRefEntry,
    ad_ref_entry_size,
};
pub use types::refs::{AD_REF_CAPABILITIES_SIZE, AdRefCapabilities};
pub use types::refs::{AD_REF_IDENTITY_SIZE, AdRefIdentity};
pub use types::refs::{AD_REF_PROCESS_SIZE, AdRefProcess};
pub use types::refs::{AD_REF_SCOPE_SIZE, AdRefScope};
pub use types::refs::{AD_REF_SOURCE_SIZE, AdRefSource};
pub use types::surfaces::AdAppInfo;
pub use types::surfaces::AdAppList;
pub use types::surfaces::AdDisplayList;
pub use types::surfaces::AdExactSurfaceList;
pub use types::surfaces::AdExactWindowList;
pub use types::surfaces::AdImageBuffer;
pub use types::surfaces::AdImageFormat;
pub use types::surfaces::AdScreenshotKind;
pub use types::surfaces::AdScreenshotTarget;
pub use types::surfaces::AdSnapshotSurface;
pub use types::surfaces::AdSurfaceInfo;
pub use types::surfaces::AdWindowInfo;
pub use types::surfaces::AdWindowOp;
pub use types::surfaces::AdWindowOpKind;
pub use types::surfaces::{
    AD_DISPLAY_INFO_SIZE, AD_DISPLAY_INFO_VERSION, AdDisplayInfo, ad_display_info_size,
};
pub use types::surfaces::{
    AD_EXACT_SURFACE_INFO_SIZE, AD_EXACT_SURFACE_INFO_VERSION, AdExactSurfaceInfo,
    ad_exact_surface_info_size,
};
pub use types::surfaces::{
    AD_EXACT_WINDOW_INFO_SIZE, AD_EXACT_WINDOW_INFO_VERSION, AdExactWindowInfo,
    ad_exact_window_info_size,
};
pub use types::tree::AdNodeTree;
pub use types::tree::AdTreeOptions;
pub use types::tree::{AD_ELEMENT_STATE_SIZE, AdElementState, ad_element_state_size};
pub use types::tree::{AD_NODE_CONTENT_SIZE, AdNodeContent};
pub use types::tree::{AD_NODE_PRESENTATION_SIZE, AdNodePresentation};
pub use types::tree::{AD_NODE_RELATION_SIZE, AdNodeRelation};
pub use types::tree::{AD_NODE_SIZE, AdNode};
