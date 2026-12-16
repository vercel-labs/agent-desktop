use std::os::raw::c_char;

#[repr(C)]
pub struct AdNativeHandle {
    /// Opaque thread-affine registry token, never an allocation or OS pointer.
    pub ptr: *const std::ffi::c_void,
}

#[repr(C)]
pub struct AdOptionalU64 {
    pub value: u64,
    pub present: bool,
}

pub const AD_OPTIONAL_U64_SIZE: usize = 16;

const _: () = assert!(std::mem::size_of::<AdOptionalU64>() == AD_OPTIONAL_U64_SIZE);

#[repr(C)]
pub struct AdOptionalUsize {
    pub value: usize,
    pub present: bool,
}

pub const AD_OPTIONAL_USIZE_SIZE: usize = 16;

const _: () = assert!(std::mem::size_of::<AdOptionalUsize>() == AD_OPTIONAL_USIZE_SIZE);

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AdPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AdRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
pub struct AdStringSlice {
    pub items: *const *const c_char,
    pub count: usize,
}

pub const AD_STRING_SLICE_SIZE: usize = 16;

const _: () = assert!(std::mem::size_of::<AdStringSlice>() == AD_STRING_SLICE_SIZE);
