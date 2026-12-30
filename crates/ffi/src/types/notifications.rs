use std::os::raw::c_char;

#[repr(C)]
pub struct AdNotificationActionRequest {
    pub index: u32,
    pub policy: i32,
    pub action_name: *const c_char,
    pub identity: AdNotificationIdentity,
}

pub const AD_NOTIFICATION_ACTION_REQUEST_SIZE: usize = 32;

const _: () = assert!(
    std::mem::size_of::<AdNotificationActionRequest>() == AD_NOTIFICATION_ACTION_REQUEST_SIZE
);

#[repr(C)]
pub struct AdNotificationFilter {
    pub app: *const c_char,
    pub text: *const c_char,
    pub limit: u32,
    pub has_limit: bool,
}

#[repr(C)]
pub struct AdNotificationIdentity {
    pub app: *const c_char,
    pub title: *const c_char,
}

pub const AD_NOTIFICATION_IDENTITY_SIZE: usize = 16;

const _: () =
    assert!(std::mem::size_of::<AdNotificationIdentity>() == AD_NOTIFICATION_IDENTITY_SIZE);

#[repr(C)]
pub struct AdNotificationInfo {
    pub index: u32,
    pub app_name: *const c_char,
    pub title: *const c_char,
    pub body: *const c_char,
    pub actions: *mut *mut c_char,
    pub action_count: u32,
}

/// Opaque notification list returned by `ad_list_notifications`.
pub struct AdNotificationList {
    #[allow(dead_code)]
    pub(crate) items: Box<[AdNotificationInfo]>,
}
