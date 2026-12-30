use super::*;
use crate::resource::{AllocationKind, take_allocation};
use crate::screenshot::accessors::{ad_image_buffer_size, ad_image_buffer_width};
use crate::screenshot::capture::publish_image_buffer;
use crate::types::AdImageFormat;
use std::ptr;

fn image() -> AdImageBuffer {
    AdImageBuffer {
        data: vec![1, 2, 3, 4].into_boxed_slice(),
        width: 2,
        height: 2,
        format: AdImageFormat::Png,
        scale_factor: 1.0,
    }
}

#[test]
fn frees_a_published_buffer_and_drops_its_registration() {
    let buffer = publish_image_buffer(image());
    assert_eq!(unsafe { ad_image_buffer_size(buffer) }, 4);
    assert_eq!(unsafe { ad_image_buffer_width(buffer) }, 2);

    unsafe { ad_image_buffer_free(buffer) };

    assert!(take_allocation(AllocationKind::ImageBuffer, buffer).is_none());
}

#[test]
fn freeing_the_same_buffer_twice_is_a_no_op() {
    let buffer = publish_image_buffer(image());

    unsafe {
        ad_image_buffer_free(buffer);
        ad_image_buffer_free(buffer);
    }

    assert!(take_allocation(AllocationKind::ImageBuffer, buffer).is_none());
}

#[test]
fn foreign_pointers_are_ignored() {
    let mut stack = image();
    unsafe { ad_image_buffer_free(&mut stack as *mut AdImageBuffer) };
    assert_eq!(stack.height, 2);

    let heap = Box::into_raw(Box::new(image()));
    unsafe { ad_image_buffer_free(heap) };
    let recovered = unsafe { Box::from_raw(heap) };
    assert_eq!(recovered.data.len(), 4);
}

#[test]
fn null_is_ignored() {
    unsafe { ad_image_buffer_free(ptr::null_mut()) };
}
