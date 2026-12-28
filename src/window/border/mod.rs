//! A gradient border around the window the HUD pinned.
//!
//! The border runs on its own thread with its own message pump and Direct2D
//! render targets. It is split into four thin *band* windows (top, bottom, left,
//! right) instead of one window the size of the target: DWM re-composites a
//! window whenever its content changes, so a full-size transparent window
//! repainting at 30 Hz costs DWM several percent of GPU time even though only a
//! thin ring is visible. Four bands keep the repainted area proportional to the
//! ring.
//!
//! Z-order: each band is placed directly *below* its target with
//! `SetWindowPos(band, target, ...)`. Because the target is topmost, the band
//! ends up in the topmost band too — above other topmost windows, right under
//! its own window. `detach` hides the bands before the window is unpinned, so
//! they never linger above it.

mod colors;
mod render;
mod window;

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::ID2D1Factory;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DestroyWindow, DispatchMessageW, EVENT_OBJECT_LOCATIONCHANGE, GetSystemMetrics,
    IsIconic, IsWindow, IsWindowVisible, MSG, MsgWaitForMultipleObjects, OBJID_WINDOW, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_HIDE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SetWindowPos, ShowWindow,
    TranslateMessage, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

/// Extra room, in logical pixels, that each band window has beyond the ring on
/// the sides it touches the ring's outer edge: the antialiased edge must not
/// be clipped by the window itself (the region still clips to the ring).
const BAND_MARGIN: f32 = 4.0;

/// A window the HUD has pinned: its raw address (an HWND is not Send) plus the
/// process that owns it. A handle value is reused once its window is destroyed,
/// so the process id is checked again before the window is touched.
#[derive(Clone, Copy)]
struct TrackedWindow {
    address: isize,
    process_id: Option<u32>,
}

impl TrackedWindow {
    /// Whether the window still exists and still belongs to that process.
    fn is_current(&self) -> bool {
        let target = to_hwnd(self.address);
        let alive = unsafe { IsWindow(Some(target)).as_bool() };
        alive && super::process_id(target) == self.process_id
    }
}

/// Windows the HUD has pinned.
static TRACKED_WINDOWS: Mutex<Vec<TrackedWindow>> = Mutex::new(Vec::new());

/// The border thread's lifecycle: spawned on demand, and allowed to restart
/// when a spawn or an early initialisation failed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BorderThreadState {
    Stopped,
    Running,
}

static BORDER_THREAD: Mutex<BorderThreadState> = Mutex::new(BorderThreadState::Stopped);

/// Band windows by target address (HWND is not Send), so `detach` can hide a
/// border at once — before the target loses its topmost state.
static BAND_WINDOWS: Mutex<Vec<(isize, [isize; 4])>> = Mutex::new(Vec::new());

/// Set by the position hook when a tracked window moved, so the bands can
/// follow before the next animation tick.
static POSITION_DIRTY: AtomicBool = AtomicBool::new(false);

/// `EVENT_OBJECT_LOCATIONCHANGE` for a tracked top-level window. It only marks
/// the position dirty; the loop repositions the bands on the next message pump,
/// without waiting for the 33 ms redraw tick.
unsafe extern "system" fn on_location_change(
    _hook: HWINEVENTHOOK,
    _event: u32,
    window: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 || window.0.is_null() {
        return;
    }
    let address = window.0 as isize;
    if let Ok(targets) = TRACKED_WINDOWS.lock() {
        if targets.iter().any(|tracked| tracked.address == address) {
            POSITION_DIRTY.store(true, Ordering::Release);
        }
    }
}

/// Starts tracking `target` and draws a border around it.
pub fn attach(target: HWND) {
    if let Ok(mut targets) = TRACKED_WINDOWS.lock() {
        let address = target.0 as isize;
        if !targets.iter().any(|tracked| tracked.address == address) {
            targets.push(TrackedWindow {
                address,
                process_id: super::process_id(target),
            });
        }
    }
    start_border_thread();
}

/// Spawns the border thread when it is not running. If the thread failed to
/// spawn or to initialise, its state goes back to `Stopped` so the next
/// `attach` retries instead of leaving borders disabled for the whole run.
fn start_border_thread() {
    let Ok(mut state) = BORDER_THREAD.lock() else {
        return;
    };
    if *state != BorderThreadState::Stopped {
        return;
    }
    *state = BorderThreadState::Running;
    drop(state);
    if let Err(error) = thread::Builder::new()
        .name("ahahub-border".into())
        .spawn(border_thread)
    {
        log::warn!("border thread failed to start: {error}");
        if let Ok(mut state) = BORDER_THREAD.lock() {
            *state = BorderThreadState::Stopped;
        }
    }
}

/// Stops tracking `target` and hides its border at once; the band windows are
/// destroyed on the next border tick.
pub fn detach(target: HWND) {
    let address = target.0 as isize;
    if let Ok(mut targets) = TRACKED_WINDOWS.lock() {
        targets.retain(|tracked| tracked.address != address);
    }
    let bands = BAND_WINDOWS.lock().ok().and_then(|mut open| {
        open.iter()
            .position(|(candidate, _)| *candidate == address)
            .map(|index| open.swap_remove(index).1)
    });
    if let Some(bands) = bands {
        for band in bands {
            unsafe {
                let _ = ShowWindow(to_hwnd(band), SW_HIDE);
            }
        }
    }
}

/// Marks the border thread as stopped when it returns (early initialisation
/// failure or a panic), so the next `attach` can start a new one.
struct BorderThreadExit {
    /// Cleared on a clean idle exit, where the state has already been set to
    /// `Stopped` and a concurrent `attach` may have started the next thread.
    active: bool,
}

impl Drop for BorderThreadExit {
    fn drop(&mut self) {
        if self.active
            && let Ok(mut state) = BORDER_THREAD.lock()
        {
            *state = BorderThreadState::Stopped;
        }
    }
}

fn border_thread() {
    let mut exit_guard = BorderThreadExit { active: true };
    if let Err(error) = window::register_class() {
        log::warn!("border window class registration failed: {error}");
        return;
    }
    let factory = match render::create_factory() {
        Ok(factory) => factory,
        Err(error) => {
            log::warn!("Direct2D factory creation failed: {error}");
            return;
        }
    };

    // Out-of-context hooks are delivered while this thread pumps its message
    // queue, which the loop below does.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            None,
            Some(on_location_change),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if hook.0.is_null() {
        log::warn!("border position hook failed; falling back to polling");
    }

    let start = Instant::now();
    let mut borders: HashMap<isize, Border> = HashMap::new();
    let mut creation_failed = false;
    let mut next_tick = Instant::now();

    loop {
        pump_messages();
        // One settings snapshot per loop iteration (a tick, a move event or a
        // message); everything below works from this copy.
        let border_settings = crate::settings::config::get().border;

        // A tracked window moved: follow it now. A move needs no redraw, only
        // a size change does, so this stays cheap even during a drag.
        if POSITION_DIRTY.swap(false, Ordering::AcqRel) {
            let tracked = TRACKED_WINDOWS
                .lock()
                .map(|targets| targets.clone())
                .unwrap_or_default();
            let corners = colors::corners(
                start.elapsed().as_secs_f32(),
                border_settings.lightness as f32,
                border_settings.chroma as f32,
                border_settings.hue_speed as f32,
            );
            for (address, border) in borders.iter_mut() {
                // An untracked border is destroyed on the next tick; don't put
                // its bands back above the (just unpinned) window in the meantime.
                if !tracked.iter().any(|tracked| tracked.address == *address) {
                    continue;
                }
                if border.position_bands(&border_settings) {
                    border.draw_bands(corners);
                }
            }
        }

        // The redraw interval comes from the settings; a changed value takes
        // effect on the next tick without restarting the thread.
        let tick = Duration::from_millis(border_settings.frame_ms.clamp(8, 200) as u64);
        let now = Instant::now();
        if now >= next_tick {
            // Advance from the scheduled time, not from `now`: the work below
            // takes time, and adding a full tick afterwards made the real
            // period tick + work (33 ms became ~35 ms). Clamp only when the
            // work overran a whole period.
            next_tick += tick;

            let targets = TRACKED_WINDOWS
                .lock()
                .map(|targets| targets.clone())
                .unwrap_or_default();

            // Drop borders whose target has closed, was unpinned, or lost its
            // always-on-top state outside the HUD (another app may clear it).
            borders.retain(|address, border| {
                let tracked = targets.iter().find(|tracked| tracked.address == *address);
                let current = tracked.is_some_and(|tracked| tracked.is_current());
                let still_topmost = current && super::topmost::is_topmost(to_hwnd(*address));
                let wanted = current && still_topmost;
                if !wanted {
                    // The window closed, its handle was reused by another
                    // process, or it stopped being topmost: stop tracking it.
                    if let Ok(mut tracked) = TRACKED_WINDOWS.lock() {
                        tracked.retain(|candidate| candidate.address != *address);
                    }
                    border.destroy();
                }
                wanted
            });

            // Create borders for newly pinned windows.
            for tracked in &targets {
                let address = tracked.address;
                if borders.contains_key(&address) || !tracked.is_current() {
                    continue;
                }
                let target = to_hwnd(address);
                match Border::create(&factory, target) {
                    Some(border) => {
                        borders.insert(address, border);
                    }
                    None if !creation_failed => {
                        creation_failed = true;
                        log::warn!("border window creation failed");
                    }
                    None => {}
                }
            }

            // Drop targets that are gone (or whose handle now belongs to another
            // process), so a stale address is never picked up again.
            if let Ok(mut tracked) = TRACKED_WINDOWS.lock() {
                tracked.retain(|tracked| tracked.is_current());
            }

            let corners = colors::corners(
                start.elapsed().as_secs_f32(),
                border_settings.lightness as f32,
                border_settings.chroma as f32,
                border_settings.hue_speed as f32,
            );
            for border in borders.values_mut() {
                border.position_bands(&border_settings);
                border.draw_bands(corners);
            }
        }

        let after = Instant::now();
        if after >= next_tick {
            next_tick = after + tick;
        }

        // Nothing pinned any more: release the thread, the D2D factory and the
        // position hook instead of polling for ever. The final check is made
        // while holding the lifecycle lock, so a concurrent `attach` either
        // appears in TRACKED_WINDOWS (and the thread keeps running) or sees
        // `Stopped` afterwards and starts a fresh thread.
        if borders.is_empty() {
            let exit = if let Ok(mut state) = BORDER_THREAD.lock() {
                if *state == BorderThreadState::Running
                    && TRACKED_WINDOWS
                        .lock()
                        .map(|targets| targets.is_empty())
                        .unwrap_or(false)
                {
                    *state = BorderThreadState::Stopped;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if exit {
                if !hook.0.is_null() {
                    unsafe {
                        let _ = UnhookWinEvent(hook);
                    }
                }
                exit_guard.active = false;
                log::debug!("border thread idle; exiting");
                return;
            }
        }

        wait_for_messages(next_tick.saturating_duration_since(Instant::now()));
    }
}

fn wait_for_messages(timeout: Duration) {
    unsafe {
        let _ = MsgWaitForMultipleObjects(None, false, timeout.as_millis() as u32, QS_ALLINPUT);
    }
}

fn pump_messages() {
    unsafe {
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn to_hwnd(address: isize) -> HWND {
    HWND(address as *mut core::ffi::c_void)
}

/// A thin rectangular piece of the ring, in full-ring coordinates.
#[derive(Clone, Copy, PartialEq, Eq)]
struct BandRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

struct Band {
    window: HWND,
    renderer: render::Renderer,
    rect: BandRect,
    visible: bool,
    /// Whether a drawing failure of this band was already logged, so a
    /// persistent failure is reported once instead of every tick. One flag per
    /// band: one band failing must not silence another band's first failure or
    /// its recovery message.
    failure_logged: bool,
}

struct Border {
    target: HWND,
    bands: Vec<Band>,
    /// Screen position of the ring's top-left corner.
    origin: (i32, i32),
    /// Present while the target is visible; the shape the bands redraw.
    ring: Option<render::RingShape>,
}

impl Border {
    fn create(factory: &ID2D1Factory, target: HWND) -> Option<Self> {
        let mut bands = Vec::new();
        for _ in 0..4 {
            let Ok(window) = window::create() else {
                break;
            };
            let Ok(renderer) = render::Renderer::new(factory, 1, 1) else {
                unsafe {
                    let _ = DestroyWindow(window);
                }
                break;
            };
            bands.push(Band {
                window,
                renderer,
                rect: BandRect {
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 0,
                },
                visible: false,
                failure_logged: false,
            });
        }
        if bands.len() < 4 {
            // A raw HWND has no destructor: release the ones already created.
            for band in &bands {
                unsafe {
                    let _ = DestroyWindow(band.window);
                }
            }
            return None;
        }
        if let Ok(mut open) = BAND_WINDOWS.lock() {
            open.push((
                target.0 as isize,
                [
                    bands[0].window.0 as isize,
                    bands[1].window.0 as isize,
                    bands[2].window.0 as isize,
                    bands[3].window.0 as isize,
                ],
            ));
        }
        Some(Self {
            target,
            bands,
            origin: (0, 0),
            ring: None,
        })
    }

    /// Moves the bands onto the target's current frame. Returns `true` when the
    /// ring's size changed, meaning the bitmaps must be redrawn.
    fn position_bands(&mut self, border: &crate::settings::config::BorderSettings) -> bool {
        let Some(geometry) = ring_geometry(self.target, border) else {
            self.hide_bands();
            return false;
        };

        // The ring's cross-section is exactly its visible thickness: the inner
        // edge sits on the target's visible frame, nothing reaches inside.
        let hole_inset = geometry.thickness;
        // The corner radius the ring is actually drawn with: a corner radius
        // larger than half the height is clamped. The band layout and the
        // per-band region have to use the same clamped value, or a very small
        // target ends up with bands and a region of different shapes.
        let radius = geometry.radius.min(geometry.height / 2).max(0);
        self.ring = Some(render::RingShape {
            width: geometry.width as f32,
            height: geometry.height as f32,
            radius: radius as f32,
            hole_inset: hole_inset as f32,
        });
        self.origin = (geometry.left, geometry.top);
        let band_rects = band_rects(
            geometry.width,
            geometry.height,
            hole_inset,
            radius.max(hole_inset) + 1,
            geometry.margin,
        );

        let mut resized = false;
        for (band, rect) in self.bands.iter_mut().zip(band_rects) {
            let changed = band.rect != rect;
            band.rect = rect;

            unsafe {
                let _ = SetWindowPos(
                    band.window,
                    Some(self.target),
                    geometry.left + rect.x,
                    geometry.top + rect.y,
                    rect.width,
                    rect.height,
                    SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            }
            if changed {
                if let Err(error) = window::apply_band_region(
                    band.window,
                    rect,
                    geometry.width,
                    geometry.height,
                    hole_inset,
                    radius,
                ) {
                    log::warn!("border band region failed: {error}");
                }
                band.renderer.resize(rect.width as u32, rect.height as u32);
                resized = true;
            }
        }
        resized
    }

    fn hide_bands(&mut self) {
        for band in &mut self.bands {
            if band.visible {
                unsafe {
                    let _ = ShowWindow(band.window, SW_HIDE);
                }
                band.visible = false;
            }
        }
        self.ring = None;
    }

    fn draw_bands(&mut self, corners: [[f32; 4]; 4]) {
        let Some(ring) = self.ring else {
            return;
        };
        let origin = self.origin;
        for band in &mut self.bands {
            let width = band.rect.width.max(1) as u32;
            let height = band.rect.height.max(1) as u32;
            let x = origin.0 + band.rect.x;
            let y = origin.1 + band.rect.y;

            // A resize that failed earlier left the renderer at size 0; build
            // a fresh one for the band's current size instead of drawing into
            // a bitmap that is not there.
            if band.renderer.size() != (width, height) {
                if let Err(error) = band.renderer.recreate(width, height) {
                    if !band.failure_logged {
                        log::warn!("border render target rebuild failed: {error}");
                        band.failure_logged = true;
                    }
                    continue;
                }
            }

            let mut result = band
                .renderer
                .draw(&ring, band.rect.x as f32, band.rect.y as f32, corners)
                .and_then(|()| band.renderer.present(band.window, x, y));

            // The device can be lost at any time (driver update, sleep/wake,
            // GPU switch). EndDraw reports it; the render target is dead until
            // it is rebuilt, so rebuild it and draw the frame again.
            if let Err(error) = &result {
                if render::is_device_lost(error) {
                    log::warn!("border device lost ({error}); rebuilding the render target");
                    result = band
                        .renderer
                        .recreate(width, height)
                        .and_then(|()| {
                            band.renderer.draw(
                                &ring,
                                band.rect.x as f32,
                                band.rect.y as f32,
                                corners,
                            )
                        })
                        .and_then(|()| band.renderer.present(band.window, x, y));
                }
            }

            match result {
                Ok(()) => {
                    if band.failure_logged {
                        log::info!("border drawing recovered");
                        band.failure_logged = false;
                    }
                    if !band.visible {
                        window::show(band.window);
                        band.visible = true;
                    }
                }
                Err(error) => {
                    if !band.failure_logged {
                        log::warn!("border draw failed: {error}");
                        band.failure_logged = true;
                    }
                }
            }
        }
    }

    fn destroy(&self) {
        if let Ok(mut open) = BAND_WINDOWS.lock() {
            let address = self.target.0 as isize;
            open.retain(|(candidate, _)| *candidate != address);
        }
        for band in &self.bands {
            unsafe {
                let _ = DestroyWindow(band.window);
            }
        }
    }
}

/// The four bands of the ring. The top and bottom bands carry the rounded
/// corners; the left and right bands fill the straight part between them. Each
/// band is as thick as the ring's whole cross-section (`hole_inset`), plus
/// `margin` on the sides that touch the ring's outer edge.
fn band_rects(width: i32, height: i32, hole_inset: i32, corner: i32, margin: i32) -> [BandRect; 4] {
    let corner = corner.min(height / 2).max(1);
    let band_thickness = hole_inset.min(width);

    let top = BandRect {
        x: -margin,
        y: -margin,
        width: width + 2 * margin,
        height: corner + margin,
    };
    let bottom = BandRect {
        x: -margin,
        y: height - corner,
        width: width + 2 * margin,
        height: corner + margin,
    };
    let side_height = (height - 2 * corner).max(1);
    let left = BandRect {
        x: -margin,
        y: corner,
        width: band_thickness + margin,
        height: side_height,
    };
    let right = BandRect {
        x: width - band_thickness,
        y: corner,
        width: band_thickness + margin,
        height: side_height,
    };
    [top, bottom, left, right]
}

struct Geometry {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    thickness: i32,
    radius: i32,
    margin: i32,
}

/// The border rectangle: the target's visible frame, expanded by the DPI-scaled
/// thickness and clipped to the virtual screen (so a maximised window still
/// shows its border along the screen edge).
fn ring_geometry(
    target: HWND,
    border: &crate::settings::config::BorderSettings,
) -> Option<Geometry> {
    unsafe {
        if !IsWindow(Some(target)).as_bool()
            || !IsWindowVisible(target).as_bool()
            || IsIconic(target).as_bool()
            || is_cloaked(target)
        {
            return None;
        }
    }

    let visible = super::size::visible_window_rect(target);
    if visible.right <= visible.left || visible.bottom <= visible.top {
        return None;
    }

    let dpi = unsafe { GetDpiForWindow(target) } as f32 / 96.0;
    let thickness = (border.thickness * dpi as f64).round() as i32;
    let radius = (border.radius * dpi as f64).round() as i32;
    let margin = (BAND_MARGIN * dpi).round() as i32;

    let virtual_left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let virtual_top = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let virtual_right = virtual_left + unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let virtual_bottom = virtual_top + unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };

    let left = (visible.left - thickness).max(virtual_left);
    let top = (visible.top - thickness).max(virtual_top);
    let right = (visible.right + thickness).min(virtual_right);
    let bottom = (visible.bottom + thickness).min(virtual_bottom);

    if right <= left || bottom <= top {
        return None;
    }

    Some(Geometry {
        left,
        top,
        width: right - left,
        height: bottom - top,
        thickness,
        radius,
        margin,
    })
}

/// Suspended UWP windows are "visible" but not on screen.
fn is_cloaked(target: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let result = unsafe {
        DwmGetWindowAttribute(
            target,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
    };
    result.is_ok() && cloaked != 0
}
