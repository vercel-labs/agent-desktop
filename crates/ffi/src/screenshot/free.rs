use crate::ffi_try::trap_panic_void;
use crate::types::AdImageBuffer;

/// Frees an image buffer returned by `ad_screenshot` or
/// `ad_screenshot_window_exact`.
///
/// # Safety
/// `buf` must be null or a pointer previously returned by `ad_screenshot` or
/// `ad_screenshot_window_exact`. After a successful free the pointer is
/// invalid and must not be used.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ad_image_buffer_free(buf: *mut AdImageBuffer) {
    trap_panic_void(|| unsafe {
        if crate::resource::take_allocation(crate::resource::AllocationKind::ImageBuffer, buf)
            == Some(1)
        {
            drop(Box::from_raw(buf));
        }
    })
}

#[cfg(test)]
#[path = "free_tests.rs"]
mod tests;
