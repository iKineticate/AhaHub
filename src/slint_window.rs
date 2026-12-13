//! The one place where a Slint window becomes a Win32 handle.
//!
//! Every window in the app (HUD, keycast, settings) gets its `HWND` from here,
//! so `crate::window` and the per-window modules never touch Slint.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::ComponentHandle;
use windows::Win32::Foundation::HWND;

/// The Win32 handle behind a Slint window.
pub fn to_hwnd(ui: &impl ComponentHandle) -> Result<HWND, String> {
    let persistent_handle = ui.window().window_handle();

    let borrowed_handle = persistent_handle
        .window_handle()
        .map_err(|e| format!("Get window handle failed: {e}"))?;

    match borrowed_handle.as_raw() {
        RawWindowHandle::Win32(handle) => Ok(HWND(handle.hwnd.get() as *mut _)),
        _ => Err("Unsupported window handle".into()),
    }
}
