//! The settings window: a normal window, unlike the two overlays.
//!
//! It differs from [`crate::hud`] and [`crate::keycast`] on purpose:
//!
//! - it keeps its **taskbar button** and Alt-Tab entry, so it can be found;
//! - it **can be activated**, so text fields and buttons work normally;
//! - it is resizable and does not stay on top.
//!
//! In other words: do **not** call `window::make_overlay` on it.
//!
//! [`config`] holds the settings themselves (a TOML file in `%APPDATA%`); this
//! module only builds the window, fills it from the settings and from the
//! current language, and forwards edits to the config.

pub mod config;

use std::rc::Rc;

use rust_i18n::t;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_MENU, keybd_event,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
};

use crate::i18n;
use crate::{SettingsWindow, Theme};

/// Where the "Built with" link on the About page points.
const SLINT_URL: &str = "https://slint.dev";

/// Creates and shows the settings window, filled from the current settings.
///
/// `on_changed` runs after every edit and after a reset, so the caller can
/// re-apply the settings that live outside this module (the HUD's flow timer,
/// its gradient scheme, its docked position and its translated button labels).
///
/// `on_closed` runs when the Close button hides the window, so the caller can
/// drop its `SettingsWindow` handle and release the window's memory. (A window
/// closed through its title bar is only hidden by Slint; the caller notices
/// that through `Window::is_visible`.)
pub fn open(
    on_changed: Rc<dyn Fn()>,
    on_closed: Rc<dyn Fn()>,
) -> Result<SettingsWindow, slint::PlatformError> {
    let window = SettingsWindow::new()?;
    fill(&window, &config::get());

    let weak = window.as_weak();
    window.on_setting_changed({
        let on_changed = on_changed.clone();
        move |name, value| {
            let updated = config::set(&name, value);
            if name == "language" {
                i18n::set_language(&updated.language);
            }
            // Reflect clamped values (e.g. a second transparency step above
            // the first one) and a changed language back into the controls.
            if let Some(window) = weak.upgrade() {
                fill(&window, &updated);
            }
            on_changed();
        }
    });

    window.on_reset_requested({
        let weak = window.as_weak();
        move || {
            let updated = config::reset();
            i18n::set_language(&updated.language);
            if let Some(window) = weak.upgrade() {
                fill(&window, &updated);
            }
            on_changed();
        }
    });

    window.on_close_requested({
        let weak = window.as_weak();
        move || {
            if let Some(window) = weak.upgrade() {
                let _ = window.hide();
            }
            on_closed();
        }
    });

    window.on_open_link(|index| {
        let url = match index {
            // About rows: 0 version, 1 license, 2 author, 3 repository, 4 built with.
            3 => env!("CARGO_PKG_REPOSITORY"),
            4 => SLINT_URL,
            _ => return,
        };
        if let Err(error) = crate::launcher::open_url(url) {
            log::warn!("cannot open {url}: {error}");
        }
    });

    window.show()?;
    // The Slint window only gets its native handle once the event loop has
    // processed the show request, so activate it on the next turn.
    let weak = window.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(60), move || {
        if let Some(window) = weak.upgrade() {
            activate(&window);
        }
    });
    Ok(window)
}

/// Brings the freshly shown window to the front and gives it the focus.
///
/// Slint does not activate a new window by itself, and Windows only lets the
/// foreground process — or one whose input queue is attached to it — call
/// `SetForegroundWindow`. Attach to the current foreground thread's queue for
/// the call so the window really becomes the active one.
fn activate(window: &SettingsWindow) {
    let Ok(hwnd) = crate::slint_window::to_hwnd(window) else {
        return;
    };
    unsafe {
        let foreground = GetForegroundWindow();
        let foreground_thread = GetWindowThreadProcessId(foreground, None);
        let current_thread = GetCurrentThreadId();
        let _ = AttachThreadInput(current_thread, foreground_thread, true);
        let _ = SetForegroundWindow(hwnd);
        let _ = AttachThreadInput(current_thread, foreground_thread, false);

        if GetForegroundWindow() == hwnd {
            return;
        }

        // The foreground lock can still refuse the switch when another
        // application holds it. Tapping Alt lifts the lock for the next
        // SetForegroundWindow call, which is the usual way around it.
        keybd_event(VK_MENU.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
    }
    // Give the system a moment to process the tap before the switch. This
    // runs on the UI thread (called from a Slint timer), so wait on another
    // timer instead of sleeping: a sleep would freeze the HUD animation.
    let weak = window.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(80), move || {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let Ok(hwnd) = crate::slint_window::to_hwnd(&window) else {
            return;
        };
        unsafe {
            let _ = SetForegroundWindow(hwnd);
            if GetForegroundWindow() != hwnd {
                log::warn!("settings window could not take the foreground");
            }
        }
    });
}

/// A translated string for a Slint property.
fn tr(key: &str) -> SharedString {
    t!(key).to_string().into()
}

fn strings(labels: Vec<SharedString>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(labels))
}

/// Copies the settings and every label (in the current language) into the
/// window. The controls work in whole numbers, so fractions like lightness
/// (0..1) and the flow multiplier are shown as percentages.
fn fill(window: &SettingsWindow, config: &config::Config) {
    window.set_window_title(tr("settings.title"));
    window.set_heading(tr("settings.heading"));
    window.set_reset_text(tr("settings.reset"));
    window.set_close_text(tr("settings.close"));

    window.set_section_titles(strings(vec![
        tr("settings.section.top"),
        tr("settings.section.maximize"),
        tr("settings.section.transparent"),
        tr("settings.section.overlay"),
        tr("settings.section.remote"),
        tr("settings.section.terminal"),
        tr("settings.section.language"),
        tr("settings.section.hub"),
        tr("settings.section.about"),
    ]));
    window.set_top_labels(strings(vec![
        tr("settings.top.thickness"),
        tr("settings.top.radius"),
        tr("settings.top.hue-speed"),
        tr("settings.top.lightness"),
        tr("settings.top.chroma"),
        tr("settings.top.frame-ms"),
    ]));
    window.set_maximize_labels(strings(vec![tr("settings.maximize.shrink")]));
    window.set_transparent_labels(strings(vec![
        tr("settings.transparent.high"),
        tr("settings.transparent.low"),
    ]));
    window.set_overlay_labels(strings(vec![tr("settings.overlay.opacity")]));
    window.set_hub_subsections(strings(vec![
        tr("settings.hub.theme"),
        tr("settings.hub.flow"),
        tr("settings.hub.layout"),
    ]));
    window.set_theme_labels(strings(vec![
        tr("settings.theme.scheme"),
        tr("settings.theme.flow-fps"),
        tr("settings.theme.flow-speed"),
    ]));
    window.set_fluid_fps_label(tr("settings.theme.fluid-fps"));
    window.set_hud_labels(strings(vec![tr("settings.hud.margin")]));
    window.set_noise_label(tr("settings.hud.noise_style"));
    window.set_material_label(tr("settings.hud.material"));
    window.set_material_names(strings(
        crate::theme::material_names()
            .map(SharedString::from)
            .collect(),
    ));
    window.set_material_index(crate::theme::material_index(&config.hud.material));
    window.set_noise_style_names(strings(
        crate::theme::noise_style_names()
            .map(SharedString::from)
            .collect(),
    ));
    window.set_noise_style_index(crate::theme::noise_style_index(&config.hud.noise_style));
    window.set_remote_auto_label(tr("settings.remote.auto"));
    window.set_remote_hint(tr("settings.remote.hint"));
    window.set_language_hint(tr("settings.language.hint"));

    window.set_app_name("AhaHub".into());
    window.set_app_description(tr("app.description"));
    window.set_about_labels(strings(vec![
        tr("settings.about.version"),
        tr("settings.about.license"),
        tr("settings.about.author"),
        tr("settings.about.repository"),
        tr("settings.about.built-with"),
    ]));
    window.set_about_values(strings(vec![
        env!("CARGO_PKG_VERSION").into(),
        env!("CARGO_PKG_LICENSE").into(),
        env!("CARGO_PKG_AUTHORS").into(),
        "AhaHub".into(),
        "Slint".into(),
    ]));

    window.set_border_thickness(config.border.thickness.round() as i32);
    window.set_border_radius(config.border.radius.round() as i32);
    window.set_border_hue_speed(config.border.hue_speed.round() as i32);
    window.set_border_lightness((config.border.lightness * 100.0).round() as i32);
    window.set_border_chroma((config.border.chroma * 100.0).round() as i32);
    window.set_border_frame_ms(config.border.frame_ms);
    window.set_maximize_shrink(config.window.maximize_shrink);
    window.set_transparency_high(config.window.transparency_high);
    window.set_transparency_low(config.window.transparency_low);
    window.set_overlay_opacity(config.window.overlay_opacity);
    window.set_scheme_names(strings(
        crate::theme::names().map(SharedString::from).collect(),
    ));
    window.set_scheme_index(crate::theme::index(crate::theme::resolve(
        &config.hud.scheme,
    )));
    let terminal_choices = crate::launcher::terminal_choices();
    window.set_terminal_names(strings(
        terminal_choices
            .iter()
            .map(|(_, name)| SharedString::from(name.as_str()))
            .collect(),
    ));
    window.set_terminal_index(
        terminal_choices
            .iter()
            .position(|(id, _)| *id == config.hud.terminal)
            .map_or(0, |index| index as i32),
    );
    window.set_terminal_hint(tr("settings.terminal.hint"));
    // Slint globals are per window, so the settings window has its own
    // `Theme`; point it at the same scheme as the HUD so its accents follow it.
    window
        .global::<Theme>()
        .set_scheme(crate::theme::resolve(&config.hud.scheme));
    window
        .global::<Theme>()
        .set_gilded(config.hud.material == "gilded");
    window.set_theme_flow_fps(config.hud.flow_fps);
    window.set_fluid_fps(config.hud.fluid_fps);
    window.set_theme_flow_speed((config.hud.flow_speed * 100.0).round() as i32);
    window.set_hud_screen_margin(config.hud.screen_margin);
    window.set_hud_remote_auto_connect(i32::from(config.hud.remote_auto_connect));
    window.set_language(i18n::language_index(&config.language));
}
