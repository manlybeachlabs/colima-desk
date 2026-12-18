// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Start at login on the Mac (settings-S70 to S72): the app's own login item through `SMAppService.mainAppService` (macOS 13 and
//! later; the app needs macOS 14), as the Swift app's `LaunchAtLogin`. `SMAppService` is not in the `objc2` crates this build has, so its
//! three calls go through `msg_send!` on the class looked up by name; the ServiceManagement framework is linked below. A program that
//! does not run from an `.app` bundle (a development build) says so instead of registering a bare binary.

use crate::apple::{self, LoginStatus};
use crate::host::StartAtLogin;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_foundation::NSError;

#[link(name = "ServiceManagement", kind = "framework")]
extern "C" {}

/// The app's own login item.
pub struct MacLoginItem;

fn main_app_service() -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"SMAppService")?;
    // SAFETY: `+[SMAppService mainAppService]` takes nothing and returns the app's service object (never nil on macOS 13+).
    unsafe { msg_send![class, mainAppService] }
}

fn status() -> LoginStatus {
    let Some(service) = main_app_service() else {
        return LoginStatus::Unknown;
    };
    // SAFETY: `-[SMAppService status]` returns an `SMAppServiceStatus` (NSInteger).
    let raw: isize = unsafe { msg_send![&*service, status] };
    LoginStatus::of(raw)
}

fn running_from_bundle() -> bool {
    std::env::current_exe()
        .map(|p| apple::in_app_bundle(&p))
        .unwrap_or(false)
}

impl StartAtLogin for MacLoginItem {
    fn is_enabled(&self) -> Option<bool> {
        status().switch()
    }

    fn set_enabled(&self, on: bool) -> Result<(), String> {
        if on && !running_from_bundle() {
            return Err(apple::LOGIN_NEEDS_BUNDLE.into());
        }
        let now = status();
        if now.switch() == Some(on) {
            return if now == LoginStatus::NeedsApproval {
                Err(apple::LOGIN_NEEDS_APPROVAL.into())
            } else {
                Ok(())
            };
        }
        let service = main_app_service().ok_or_else(|| apple::login_refused(on, ""))?;
        let mut error: *mut NSError = std::ptr::null_mut();
        // SAFETY: `registerAndReturnError:` and `unregisterAndReturnError:` take an `NSError **` and return a BOOL; on NO the error is
        // set (autoreleased), read at once below.
        let ok: Bool = unsafe {
            if on {
                msg_send![&*service, registerAndReturnError: &mut error as *mut *mut NSError]
            } else {
                msg_send![&*service, unregisterAndReturnError: &mut error as *mut *mut NSError]
            }
        };
        if ok.as_bool() {
            if on && status() == LoginStatus::NeedsApproval {
                return Err(apple::LOGIN_NEEDS_APPROVAL.into());
            }
            return Ok(());
        }
        // SAFETY: on NO the framework set `error` to a valid NSError or left it null.
        let reason = unsafe { error.as_ref() }
            .map(|e| e.localizedDescription().to_string())
            .unwrap_or_default();
        Err(apple::login_refused(on, &reason))
    }
}
