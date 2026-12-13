//! Who has the focus, and how to give it back.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

/// The window that has the focus right now.
///
/// Showing a window activates it once (the HUD's no-activate style is applied a
/// moment later), so the shell remembers what had the focus and hands it back
/// with [`restore`].
pub fn foreground_window() -> HWND {
    unsafe { GetForegroundWindow() }
}

/// Gives the focus back to `window` (no-op when it already has it).
pub fn restore_foreground(window: HWND) {
    if window.is_invalid() {
        return;
    }
    unsafe {
        if GetForegroundWindow() != window {
            let _ = SetForegroundWindow(window);
        }
    }
}
