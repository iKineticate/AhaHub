//! Bookkeeping for the `WS_EX_LAYERED` style the HUD adds to windows.
//!
//! Both the Transparent and the Overlay button need `WS_EX_LAYERED` on windows
//! that lack it. Recording which windows the HUD layered lets the last user of
//! the style remove it again, so a temporary effect leaves no lasting change
//! to the window's style.

use std::sync::Mutex;

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetLayeredWindowAttributes, GetWindowLongPtrW, IsWindow,
    LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WS_EX_LAYERED,
};

/// Windows the HUD added `WS_EX_LAYERED` to (they did not have it before),
/// with the process that owned each one: a handle value is reused once its
/// window is destroyed, so ownership is only matched again for the same
/// process.
struct LayeredWindow {
    address: isize,
    process_id: Option<u32>,
}

impl LayeredWindow {
    fn is_current(&self) -> bool {
        let window = HWND(self.address as *mut core::ffi::c_void);
        let alive = unsafe { IsWindow(Some(window)).as_bool() };
        alive && super::process_id(window) == self.process_id
    }
}

static ADDED: Mutex<Vec<LayeredWindow>> = Mutex::new(Vec::new());

/// Adds `WS_EX_LAYERED` when the window does not have it. Returns whether the
/// HUD added it (and therefore owns it).
pub fn add_if_missing(window: HWND) -> bool {
    if has(window) {
        return false;
    }
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        SetWindowLongPtrW(window, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
    }
    remember(window);
    true
}

/// Whether the window has `WS_EX_LAYERED`.
pub fn has(window: HWND) -> bool {
    unsafe { (GetWindowLongPtrW(window, GWL_EXSTYLE) as u32) & WS_EX_LAYERED.0 != 0 }
}

/// Removes `WS_EX_LAYERED` again when the HUD added it and nothing needs it
/// any more: the window must not be in HUD overlay mode, and it must not be
/// translucent either (alpha below 255). The caller resets the attribute it
/// changed before calling this.
///
/// The click-through flag itself is deliberately not checked: a window can
/// have had `WS_EX_TRANSPARENT` before the HUD ever touched it, so its presence
/// does not mean the HUD still needs the layered style.
pub fn release_if_unused(window: HWND) {
    if super::overlay_mode::is_active(window) {
        return;
    }
    unsafe {
        let mut color_key = COLORREF(0);
        let mut alpha = 255u8;
        let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
        if GetLayeredWindowAttributes(
            window,
            Some(&mut color_key),
            Some(&mut alpha),
            Some(&mut flags),
        )
        .is_ok()
            && flags.0 & LWA_ALPHA.0 != 0
            && alpha < 255
        {
            return;
        }
        if !take(window) {
            return;
        }
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        SetWindowLongPtrW(window, GWL_EXSTYLE, style & !(WS_EX_LAYERED.0 as isize));
        let _ = SetWindowPos(
            window,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

fn remember(window: HWND) {
    if let Ok(mut added) = ADDED.lock() {
        added.retain(|tracked| tracked.is_current());
        let address = window.0 as isize;
        if !added.iter().any(|tracked| tracked.address == address) {
            added.push(LayeredWindow {
                address,
                process_id: super::process_id(window),
            });
        }
    }
}

fn take(window: HWND) -> bool {
    let process_id = super::process_id(window);
    ADDED
        .lock()
        .map(|mut added| {
            let address = window.0 as isize;
            if let Some(index) = added
                .iter()
                .position(|tracked| tracked.address == address && tracked.process_id == process_id)
            {
                added.swap_remove(index);
                true
            } else {
                false
            }
        })
        .unwrap_or(false)
}
