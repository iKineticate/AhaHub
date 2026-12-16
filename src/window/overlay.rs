//! Window properties shared by the two overlay windows (HUD and keycast).
//!
//! Both are "desktop overlays": no taskbar button, no Alt-Tab entry, never
//! activated by clicks, always on top, fixed size, and hidden from screen
//! capture in release builds. Where each window *goes* is up to the window
//! itself — the HUD docks to the right edge, the keycast window does not.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GetWindow, GetWindowLongW, GetWindowRect, HWND_TOPMOST,
    IsIconic, IsWindowVisible, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetWindowDisplayAffinity, SetWindowLongW, SetWindowPos, WDA_EXCLUDEFROMCAPTURE,
    WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_THICKFRAME,
};

/// Turns the window into a desktop overlay: no taskbar button, no Alt-Tab
/// entry, never activated by clicks, always top-most, fixed size, and (release
/// builds only) hidden from screen capture.
///
/// Transparency is not handled here: the Slint window sets
/// `background: transparent`, which the winit backend turns into a transparent
/// (blur-behind) window.
pub fn make_overlay(window: HWND) -> Result<(), String> {
    unsafe {
        // Extended styles: tool window (keeps it out of Alt-Tab and the
        // taskbar) and no activation (clicks must not pull focus away from the
        // game/app). The windowing backend sets WS_EX_APPWINDOW to force a
        // taskbar button, so drop that flag — otherwise the tool-window style
        // is overridden.
        let ex_style = GetWindowLongW(window, GWL_EXSTYLE);
        SetWindowLongW(
            window,
            GWL_EXSTYLE,
            (ex_style & !(WS_EX_APPWINDOW.0 as i32))
                | WS_EX_TOOLWINDOW.0 as i32
                | WS_EX_NOACTIVATE.0 as i32,
        );

        // Plain styles: no resize frame, no maximize box.
        let style = GetWindowLongW(window, GWL_STYLE);
        SetWindowLongW(
            window,
            GWL_STYLE,
            style & !(WS_THICKFRAME.0 as i32 | WS_MAXIMIZEBOX.0 as i32),
        );

        // Flush the style changes, keep it top-most, don't activate it.
        SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
        .map_err(|e| format!("SetWindowPos failed: {e}"))?;

        // WS_EX_TOOLWINDOW does not remove a taskbar button that the window
        // already created when it was shown, so delete the entry explicitly.
        if let Err(e) = remove_taskbar_button(window) {
            log::warn!("taskbar entry removal failed: {e}");
        }

        // Keep the overlay out of screenshots and screen recordings. Only in
        // release builds: a debug build stays capturable so the UI can be
        // inspected while iterating on it.
        if !cfg!(debug_assertions)
            && let Err(e) = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE)
        {
            log::warn!("content protection unavailable: {e}");
        }
    }

    log::info!("Overlay window properties applied (skip-taskbar, fixed size).");
    Ok(())
}

/// Keeps `window` on top: raises it back to the top of the topmost band when
/// something covers it.
///
/// Another window can be raised above an overlay at any time (a game going
/// fullscreen, a window that was just pinned), which would make it unusable.
/// Probing first matters: SetWindowPos costs ~250 us because it re-orders the
/// window, while the probe is ~3 us.
pub fn keep_on_top(window: HWND) -> Result<(), String> {
    if is_covered(window)? {
        super::topmost::make_topmost(window)?;
    }
    Ok(())
}

/// Whether any window sits above `window` at its own centre.
///
/// Walks the z-order instead of using `WindowFromPoint`: `WindowFromPoint`
/// skips `WS_EX_TRANSPARENT` windows, so a click-through overlay window placed
/// above the HUD would be invisible to it and the HUD would stay covered.
fn is_covered(window: HWND) -> Result<bool, String> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect) }
        .map_err(|e| format!("GetWindowRect failed: {e}"))?;

    let centre = POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.top + (rect.bottom - rect.top) / 2,
    };

    let mut above = unsafe { GetWindow(window, GW_HWNDPREV) };
    while let Ok(candidate) = above {
        if shows_over(candidate, centre) {
            return Ok(true);
        }
        above = unsafe { GetWindow(candidate, GW_HWNDPREV) };
    }
    Ok(false)
}

/// Whether `candidate` is on screen (visible, not minimised, not cloaked) and
/// its rectangle contains `point`.
fn shows_over(candidate: HWND, point: POINT) -> bool {
    if !unsafe { IsWindowVisible(candidate) }.as_bool() || unsafe { IsIconic(candidate) }.as_bool()
    {
        return false;
    }
    let mut cloaked: u32 = 0;
    if unsafe {
        DwmGetWindowAttribute(
            candidate,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
    }
    .is_ok()
        && cloaked != 0
    {
        return false;
    }

    let mut rect = RECT::default();
    if unsafe { GetWindowRect(candidate, &mut rect) }.is_err() {
        return false;
    }
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

/// Removes the window's taskbar button via `ITaskbarList::DeleteTab`.
fn remove_taskbar_button(window: HWND) -> windows::core::Result<()> {
    unsafe {
        // The windowing backend usually initialises COM already; S_FALSE and
        // RPC_E_CHANGED_MODE are both harmless for a TaskbarList instance.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let taskbar: ITaskbarList = CoCreateInstance(&TaskbarList, None, CLSCTX_ALL)?;
        taskbar.HrInit()?;
        taskbar.DeleteTab(window)
    }
}
