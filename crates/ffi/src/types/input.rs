use std::os::raw::c_char;

use agent_desktop_core::{DragParams as CoreDragParams, Point as CorePoint};

use crate::types::AdPoint;

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdDirection {
    Up = 0,
    Down = 1,
    Left = 2,
    Right = 3,
}

/// Caller-allocated drag parameters. Callers must zero-initialize the whole
/// struct before setting fields so unset numeric fields read as the `0`
/// adapter-default sentinel rather than stack garbage. Verify layout against
/// `AD_DRAG_PARAMS_SIZE` / `ad_drag_params_size()` when binding from a language
/// whose struct layout may diverge.
#[repr(C)]
pub struct AdDragParams {
    pub from: AdPoint,
    pub to: AdPoint,
    pub duration_ms: u64,
    pub drop_delay_ms: u64,
}

pub const AD_DRAG_PARAMS_SIZE: usize = 48;

const _: () = assert!(std::mem::size_of::<AdDragParams>() == AD_DRAG_PARAMS_SIZE);

#[unsafe(no_mangle)]
pub extern "C" fn ad_drag_params_size() -> usize {
    std::mem::size_of::<AdDragParams>()
}

impl AdDragParams {
    /// Converts the C drag params into the core type. `duration_ms` and
    /// `drop_delay_ms` use `0` as the "adapter default" sentinel because the
    /// C ABI has no `Option`; any non-zero value is passed through.
    pub(crate) fn to_core(&self) -> CoreDragParams {
        CoreDragParams {
            from: CorePoint {
                x: self.from.x,
                y: self.from.y,
            },
            to: CorePoint {
                x: self.to.x,
                y: self.to.y,
            },
            duration_ms: zero_as_default(self.duration_ms),
            drop_delay_ms: zero_as_default(self.drop_delay_ms),
        }
    }
}

fn zero_as_default(value: u64) -> Option<u64> {
    (value != 0).then_some(value)
}

/// Key combination: a named key plus optional modifier list.
///
/// `modifiers` points to an array of `int32_t` values (not a typed Rust
/// enum array) so the C boundary cannot be tricked into writing an
/// out-of-range discriminant into a Rust enum slot. Each entry is
/// validated against `AdModifier` before use; an invalid discriminant
/// returns `AD_RESULT_ERR_INVALID_ARGS`.
#[repr(C)]
pub struct AdKeyCombo {
    pub key: *const c_char,
    pub modifiers: *const i32,
    pub modifier_count: u32,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdModifier {
    Meta = 0,
    Ctrl = 1,
    Alt = 2,
    Shift = 3,
}

pub const AD_MODIFIER_CMD: i32 = 0;

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdMouseButton {
    Left = 0,
    Right = 1,
    Middle = 2,
}

/// Mouse event dispatched by `ad_mouse_event`.
///
/// `kind` and `button` are stored as `int32_t` for the same reason
/// `AdAction.kind` is — foreign callers cannot place invalid
/// discriminants into Rust enum slots. Valid values are the
/// discriminants of `AdMouseEventKind` and `AdMouseButton`.
#[repr(C)]
pub struct AdMouseEvent {
    pub kind: i32,
    pub point: AdPoint,
    pub button: i32,
    pub click_count: u32,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdMouseEventKind {
    Move = 0,
    Down = 1,
    Up = 2,
    Click = 3,
}

/// Scroll parameters embedded in `AdAction` when `kind == SCROLL`.
///
/// `direction` is stored as `int32_t` for the same boundary-safety
/// reason `AdAction.kind` is. Valid values are the discriminants of
/// `AdDirection`.
#[repr(C)]
pub struct AdScrollParams {
    pub direction: i32,
    pub amount: u32,
}
