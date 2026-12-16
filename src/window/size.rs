//! Classifies a window by how much of its monitor it occupies.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsZoomed};

/// How much of its monitor a window occupies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowSize {
    /// Ordinary window that leaves part of the monitor uncovered.
    Normal,
    /// Maximised: fills the work area, so the taskbar stays visible.
    Maximized,
    /// Borderless fullscreen: fills the whole monitor, taskbar included.
    /// Browser video fullscreen and games in "windowed fullscreen" look like
    /// this — they do *not* have `WS_MAXIMIZE` set, so `IsZoomed` alone would
    /// report them as normal.
    Fullscreen,
}

impl WindowSize {
    /// Classifies `window`. Geometry comes first: a borderless fullscreen window
    /// is not maximised, so `IsZoomed` cannot be the primary check.
    pub fn from_window(window: HWND) -> Self {
        let Some(monitor) = MonitorBounds::of(window) else {
            return Self::Normal;
        };
        let visible_rect = visible_window_rect(window);

        if rects_almost_equal(visible_rect, monitor.full) {
            Self::Fullscreen
        } else if rects_almost_equal(visible_rect, monitor.work_area)
            || unsafe { IsZoomed(window) }.as_bool()
        {
            Self::Maximized
        } else {
            Self::Normal
        }
    }

    /// Whether the window fills the screen (maximised or fullscreen). Such a
    /// window has nothing left to be raised above, so pinning it adds nothing.
    pub fn fills_screen(self) -> bool {
        !matches!(self, Self::Normal)
    }
}

/// The two rects of the monitor a window sits on.
struct MonitorBounds {
    /// The whole monitor, taskbar included.
    full: RECT,
    /// The part the taskbar leaves to applications.
    work_area: RECT,
}

impl MonitorBounds {
    fn of(window: HWND) -> Option<Self> {
        let monitor_handle = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
        if monitor_handle.is_invalid() {
            return None;
        }

        let mut monitor_info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !unsafe { GetMonitorInfoW(monitor_handle, &mut monitor_info) }.as_bool() {
            return None;
        }

        Some(Self {
            full: monitor_info.rcMonitor,
            work_area: monitor_info.rcWork,
        })
    }
}

/// The work area of the monitor `window` sits on (the monitor minus the
/// taskbar): the rectangle a maximised window fills.
pub(super) fn work_area_rect(window: HWND) -> Option<RECT> {
    MonitorBounds::of(window).map(|monitor| monitor.work_area)
}

/// The window rect the user actually sees.
///
/// `GetWindowRect` includes the invisible resize border Windows adds to
/// maximised windows (a maximised 3840x2160 screen reports -11,-11 3862x2110),
/// so comparing it against the monitor rect never matches. DWM reports the
/// visible frame; the raw rect is only a fallback for when composition is off.
pub(super) fn visible_window_rect(window: HWND) -> RECT {
    let mut visible_rect = RECT::default();
    let dwm_result = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut visible_rect as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
    };
    if dwm_result.is_ok()
        && visible_rect.right > visible_rect.left
        && visible_rect.bottom > visible_rect.top
    {
        return visible_rect;
    }

    let mut raw_rect = RECT::default();
    let _ = unsafe { GetWindowRect(window, &mut raw_rect) };
    raw_rect
}

/// Compares two rects, tolerating the rounding a few drivers add.
fn rects_almost_equal(first: RECT, second: RECT) -> bool {
    const TOLERANCE: i32 = 2;
    (first.left - second.left).abs() <= TOLERANCE
        && (first.top - second.top).abs() <= TOLERANCE
        && (first.right - second.right).abs() <= TOLERANCE
        && (first.bottom - second.bottom).abs() <= TOLERANCE
}
