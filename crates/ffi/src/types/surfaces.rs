use std::os::raw::c_char;

use crate::types::AdRect;

#[repr(C)]
pub struct AdAppInfo {
    pub name: *const c_char,
    pub pid: u32,
    pub bundle_id: *const c_char,
}

/// Opaque list handle emitted by `ad_list_apps`.
pub struct AdAppList {
    pub(crate) items: Box<[AdAppInfo]>,
}

pub const AD_DISPLAY_INFO_VERSION: u32 = 1;
pub const AD_DISPLAY_INFO_SIZE: usize = 64;

#[repr(C)]
pub struct AdDisplayInfo {
    pub version: u32,
    pub size: u32,
    pub id: *const c_char,
    pub bounds: AdRect,
    pub is_primary: bool,
    pub scale: f64,
}

const _: () = assert!(std::mem::size_of::<AdDisplayInfo>() == AD_DISPLAY_INFO_SIZE);

#[unsafe(no_mangle)]
pub extern "C" fn ad_display_info_size() -> usize {
    std::mem::size_of::<AdDisplayInfo>()
}

/// Opaque list handle emitted by `ad_list_displays`.
pub struct AdDisplayList {
    pub(crate) items: Box<[AdDisplayInfo]>,
}

pub const AD_EXACT_SURFACE_INFO_VERSION: u32 = 2;
pub const AD_EXACT_SURFACE_INFO_SIZE: usize = 48;

/// Additive surface observation that preserves the core surface ID.
#[repr(C)]
pub struct AdExactSurfaceInfo {
    pub version: u32,
    pub size: u32,
    pub id: *const c_char,
    pub surface: AdSurfaceInfo,
    /// Comma-separated surface kinds that could not be read for this window
    /// (for example `sheet,menu`), or null when every kind was read. A
    /// missing `sheet` or `menu` entry next to a listed kind is unknown, not
    /// absent. Present from version 2.
    pub unclassified: *const c_char,
}

const _: () = assert!(std::mem::size_of::<AdExactSurfaceInfo>() == AD_EXACT_SURFACE_INFO_SIZE);

#[unsafe(no_mangle)]
pub extern "C" fn ad_exact_surface_info_size() -> usize {
    std::mem::size_of::<AdExactSurfaceInfo>()
}

/// Opaque list handle emitted by `ad_list_surfaces_exact`.
pub struct AdExactSurfaceList {
    pub(crate) items: Box<[AdExactSurfaceInfo]>,
}

pub const AD_EXACT_WINDOW_INFO_VERSION: u32 = 2;
pub const AD_EXACT_WINDOW_INFO_SIZE: usize = 96;

/// Additive generation-pinned window identity for operations that target a
/// previously observed live window.
#[repr(C)]
pub struct AdExactWindowInfo {
    pub version: u32,
    pub size: u32,
    pub window: AdWindowInfo,
    pub process_instance: *const c_char,
    /// False only when observation confirmed no matching accessibility element.
    pub accessible: bool,
}

const _: () = assert!(std::mem::size_of::<AdExactWindowInfo>() == AD_EXACT_WINDOW_INFO_SIZE);

#[unsafe(no_mangle)]
pub extern "C" fn ad_exact_window_info_size() -> usize {
    std::mem::size_of::<AdExactWindowInfo>()
}

/// Opaque list handle emitted by ad_list_windows_exact.
pub struct AdExactWindowList {
    pub(crate) items: Box<[AdExactWindowInfo]>,
}

/// Opaque image-buffer handle returned by `ad_screenshot`. The backing
/// byte buffer and its length live inside the Rust-owned struct — a
/// consumer cannot accidentally desynchronize the pair and trigger a
/// heap-corruption double-free. Walk it through `ad_image_buffer_*`
/// accessors and free it with `ad_image_buffer_free`.
pub struct AdImageBuffer {
    pub(crate) data: Box<[u8]>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) format: AdImageFormat,
    pub(crate) scale_factor: f64,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdImageFormat {
    Png = 0,
    Jpg = 1,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdScreenshotKind {
    Screen = 0,
    FullScreen = 2,
}

/// Screenshot target for `ad_screenshot`.
///
/// `kind` is stored as `int32_t` to keep the enum-discriminant check
/// at the boundary. Valid values are the discriminants of
/// `AdScreenshotKind`. `screen_index` is only consulted when kind is
/// `SCREEN`. Window capture goes through `ad_screenshot_window_exact`.
#[repr(C)]
pub struct AdScreenshotTarget {
    pub kind: i32,
    pub screen_index: u64,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdSnapshotSurface {
    Window = 0,
    Focused = 1,
    Menu = 2,
    Menubar = 3,
    Sheet = 4,
    Popover = 5,
    Alert = 6,
    Desktop = 7,
    Taskbar = 8,
    SystemTray = 9,
    QuickSettings = 10,
    NotificationCenter = 11,
    Toolbar = 12,
    Dock = 13,
    Spotlight = 14,
    MenuBarExtras = 15,
    SystemTrayOverflow = 16,
    StartMenu = 17,
    ActionCenter = 18,
}

/// Surface fields embedded in `AdExactSurfaceInfo`, which adds the surface ID.
#[repr(C)]
pub struct AdSurfaceInfo {
    pub kind: *const c_char,
    pub title: *const c_char,
    pub item_count: i64,
}

/// Window fields embedded in `AdExactWindowInfo`, which adds the process
/// generation token every targeting API requires.
#[repr(C)]
pub struct AdWindowInfo {
    pub id: *const c_char,
    pub title: *const c_char,
    pub app_name: *const c_char,
    pub pid: u32,
    pub bounds: AdRect,
    pub has_bounds: bool,
    pub is_focused: bool,
}

/// Window-manager operation dispatched by `ad_window_op_exact`.
///
/// `kind` is stored as `int32_t` to keep the enum-discriminant check at
/// the boundary — out-of-range values return
/// `AD_RESULT_ERR_INVALID_ARGS`. Valid values are the discriminants of
/// `AdWindowOpKind`. `width`/`height`/`x`/`y` are only consulted for
/// the variants that use them.
#[repr(C)]
pub struct AdWindowOp {
    pub kind: i32,
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdWindowOpKind {
    Resize = 0,
    Move = 1,
    Minimize = 2,
    Maximize = 3,
    Restore = 4,
}
