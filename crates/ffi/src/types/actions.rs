use std::os::raw::c_char;

use crate::types::AdElementState;
use crate::types::input::{AdDragParams, AdKeyCombo, AdScrollParams};

/// Action dispatched by `ad_execute_action`.
///
/// `kind` is stored as `int32_t` so a buggy or malicious C caller
/// cannot write an out-of-range discriminant into a Rust enum slot —
/// an out-of-range value is rejected with
/// `AD_RESULT_ERR_INVALID_ARGS` at the boundary. Valid values are the
/// discriminants of `AdActionKind`.
///
/// `AdDragParams` is embedded by value, so any growth there grows this
/// struct too. Callers must zero-initialize the whole struct and verify
/// layout against `AD_ACTION_SIZE` / `ad_action_size()` when binding from
/// a language whose struct layout may diverge — an under-allocated action
/// makes the library read past the caller's buffer.
#[repr(C)]
pub struct AdAction {
    pub kind: i32,
    pub text: *const c_char,
    pub scroll: AdScrollParams,
    pub key: AdKeyCombo,
    pub drag: AdDragParams,
}

pub const AD_ACTION_SIZE: usize = 96;

const _: () = assert!(std::mem::size_of::<AdAction>() == AD_ACTION_SIZE);

#[unsafe(no_mangle)]
pub extern "C" fn ad_action_size() -> usize {
    std::mem::size_of::<AdAction>()
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdActionKind {
    Click = 0,
    DoubleClick = 1,
    RightClick = 2,
    TripleClick = 3,
    SetValue = 4,
    SetFocus = 5,
    Expand = 6,
    Collapse = 7,
    Select = 8,
    Toggle = 9,
    Check = 10,
    Uncheck = 11,
    Scroll = 12,
    ScrollTo = 13,
    PressKey = 14,
    KeyDown = 15,
    KeyUp = 16,
    TypeText = 17,
    Clear = 18,
    Hover = 19,
    Drag = 20,
}

#[repr(C)]
pub struct AdActionResult {
    pub action: *const c_char,
    pub ref_id: *const c_char,
    pub post_state: *mut AdElementState,
    pub steps: *mut AdActionStep,
    pub step_count: u32,
    pub details_json: *const c_char,
    pub disposition: AdDeliverySemantics,
}

pub const AD_ACTION_RESULT_SIZE: usize = 56;

const _: () = assert!(std::mem::size_of::<AdActionResult>() == AD_ACTION_RESULT_SIZE);

#[unsafe(no_mangle)]
pub extern "C" fn ad_action_result_size() -> usize {
    std::mem::size_of::<AdActionResult>()
}

#[repr(C)]
pub struct AdActionStep {
    pub label: *const c_char,
    pub outcome: *const c_char,
    pub mechanism: i32,
    pub has_mechanism: bool,
    pub verified: bool,
    pub has_verified: bool,
    pub _reserved: u64,
}

pub const AD_ACTION_STEP_SIZE: usize = 32;

const _: () = assert!(std::mem::size_of::<AdActionStep>() == AD_ACTION_STEP_SIZE);

#[unsafe(no_mangle)]
pub extern "C" fn ad_action_step_size() -> usize {
    std::mem::size_of::<AdActionStep>()
}

#[cfg(test)]
mod action_step_tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn layout_matches_published_abi() {
        assert_eq!(size_of::<AdActionStep>(), AD_ACTION_STEP_SIZE);
        assert_eq!(offset_of!(AdActionStep, label), 0);
        assert_eq!(offset_of!(AdActionStep, outcome), 8);
        assert_eq!(offset_of!(AdActionStep, mechanism), 16);
        assert_eq!(offset_of!(AdActionStep, has_mechanism), 20);
        assert_eq!(offset_of!(AdActionStep, verified), 21);
        assert_eq!(offset_of!(AdActionStep, has_verified), 22);
        assert_eq!(offset_of!(AdActionStep, _reserved), 24);
    }
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdDeliveryDisposition {
    Unknown = 0,
    NotDelivered = 1,
    DeliveryUncertain = 2,
    DeliveredUnverified = 3,
    DeliveredVerified = 4,
}

impl From<agent_desktop_core::DeliveryDisposition> for AdDeliveryDisposition {
    fn from(value: agent_desktop_core::DeliveryDisposition) -> Self {
        match value {
            agent_desktop_core::DeliveryDisposition::Unknown => Self::Unknown,
            agent_desktop_core::DeliveryDisposition::NotDelivered => Self::NotDelivered,
            agent_desktop_core::DeliveryDisposition::DeliveryUncertain => Self::DeliveryUncertain,
            agent_desktop_core::DeliveryDisposition::DeliveredUnverified => {
                Self::DeliveredUnverified
            }
            agent_desktop_core::DeliveryDisposition::DeliveredVerified => Self::DeliveredVerified,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdDeliverySemantics {
    pub delivery: i32,
    pub retry: i32,
}

pub const AD_DELIVERY_SEMANTICS_SIZE: usize = 8;

impl AdDeliverySemantics {
    pub(crate) fn from_core(value: agent_desktop_core::DeliverySemantics) -> Self {
        Self {
            delivery: AdDeliveryDisposition::from(value.delivery()) as i32,
            retry: AdRetryDisposition::from(value.retry()) as i32,
        }
    }

    pub(crate) const fn unknown() -> Self {
        Self {
            delivery: AdDeliveryDisposition::Unknown as i32,
            retry: AdRetryDisposition::Unknown as i32,
        }
    }
}

const _: () = assert!(std::mem::size_of::<AdDeliverySemantics>() == AD_DELIVERY_SEMANTICS_SIZE);

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdRetryDisposition {
    Unknown = 0,
    Safe = 1,
    Unsafe = 2,
}

impl From<agent_desktop_core::RetryDisposition> for AdRetryDisposition {
    fn from(value: agent_desktop_core::RetryDisposition) -> Self {
        match value {
            agent_desktop_core::RetryDisposition::Unknown => Self::Unknown,
            agent_desktop_core::RetryDisposition::Safe => Self::Safe,
            agent_desktop_core::RetryDisposition::Unsafe => Self::Unsafe,
        }
    }
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdStepMechanism {
    SemanticApi = 1,
    PhysicalSynthetic = 2,
}

#[cfg(test)]
mod step_mechanism_tests {
    use super::AdStepMechanism;

    #[test]
    fn discriminants_are_abi_stable() {
        assert_eq!(AdStepMechanism::SemanticApi as i32, 1);
        assert_eq!(AdStepMechanism::PhysicalSynthetic as i32, 2);
    }
}
