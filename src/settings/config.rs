//! User settings, stored as TOML in `%APPDATA%\ahahub\config.toml`.
//!
//! The live values live behind a global [`RwLock`] (see [`CONFIG`]): the
//! Settings window writes through [`update`], while the border thread, the
//! window actions and the HUD take snapshots with [`get`]. Every field has a
//! default and unknown keys are ignored, so the file only needs to contain
//! what the user changed.

use std::path::PathBuf;
use std::sync::{LazyLock, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Settings for the border around pinned windows.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BorderSettings {
    /// Visible border thickness, in logical pixels.
    pub thickness: f64,
    /// Corner radius of the border's outer edge, in logical pixels.
    pub radius: f64,
    /// How fast the hue wheel turns, in degrees per second.
    pub hue_speed: f64,
    /// OKLCH lightness of the flowing colours (0.5 .. 0.95).
    pub lightness: f64,
    /// OKLCH chroma of the flowing colours (0 .. 0.3).
    pub chroma: f64,
    /// Redraw interval of the border thread, in milliseconds.
    pub frame_ms: i32,
}

impl Default for BorderSettings {
    fn default() -> Self {
        Self {
            thickness: 4.0,
            radius: 10.0,
            hue_speed: 90.0,
            lightness: 0.82,
            chroma: 0.19,
            frame_ms: 33,
        }
    }
}

/// Settings for the window actions (Maximize, Transparent, Overlay).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    /// A maximised window shrinks to this percentage when Maximize is pressed
    /// again.
    pub maximize_shrink: i32,
    /// First transparency step: 100% → this → `transparency_low` → 100%.
    pub transparency_high: i32,
    /// Second transparency step.
    pub transparency_low: i32,
    /// Opacity of a window in overlay mode.
    pub overlay_opacity: i32,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            maximize_shrink: 80,
            transparency_high: 80,
            transparency_low: 50,
            overlay_opacity: 80,
        }
    }
}

/// Settings for the HUD itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HudSettings {
    /// Frames per second of the flowing gradient.
    pub flow_fps: i32,
    /// Frames per second of the CPU-rendered Gilded fluid. Kept separate from
    /// `flow_fps`: the fluid is much more expensive per frame (1–30, default 10).
    pub fluid_fps: i32,
    /// Speed multiplier of the flow (1.0 = normal).
    pub flow_speed: f64,
    /// Distance from the right screen edge, in logical pixels (scaled by the
    /// HUD's DPI when docking).
    pub screen_margin: i32,
    /// Selected gradient colour scheme, by its stable id (see `crate::theme`).
    pub scheme: String,
    /// Remote Desktop row: connect to the most recently saved computer
    /// automatically (off = just open the mstsc connection window). On by
    /// default.
    pub remote_auto_connect: bool,
    /// Terminal row: which terminal to open. `"auto"` prefers Windows Terminal,
    /// then an installed third-party terminal, then the system console;
    /// otherwise one of the ids from `crate::launcher::terminal_choices`.
    pub terminal: String,
    /// Background material: `"gradient"` (flowing Slint gradients with the
    /// chosen noise style) or `"gilded"` (CPU-rendered jade/gold fluid; see
    /// `crate::theme::MATERIALS`).
    pub material: String,
    /// Noise style of the flowing gradient (`"none"`, `"liquid"`, `"aurora"`,
    /// `"grain"`, `"marble"`, `"wind"`; see `crate::theme::NOISE_STYLES`).
    /// Ignored while `material` is `"gilded"`.
    pub noise_style: String,
}

impl Default for HudSettings {
    fn default() -> Self {
        Self {
            flow_fps: 30,
            fluid_fps: 10,
            flow_speed: 1.0,
            screen_margin: 16,
            scheme: crate::theme::id(crate::theme::DEFAULT).into(),
            remote_auto_connect: true,
            terminal: "auto".into(),
            material: crate::theme::DEFAULT_MATERIAL.into(),
            noise_style: crate::theme::DEFAULT_NOISE_STYLE.into(),
        }
    }
}

/// Everything the user can customise.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Locale id, matching a file in `locales/` (English by default).
    pub language: String,
    pub border: BorderSettings,
    pub window: WindowSettings,
    pub hud: HudSettings,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: crate::i18n::DEFAULT_LANGUAGE.into(),
            border: BorderSettings::default(),
            window: WindowSettings::default(),
            hud: HudSettings::default(),
        }
    }
}

impl Config {
    /// Keeps every value inside the range the Settings window offers, so a
    /// hand-edited file cannot make the border or the HUD unusable.
    pub fn sanitized(mut self) -> Self {
        if !crate::i18n::is_supported(&self.language) {
            self.language = crate::i18n::DEFAULT_LANGUAGE.into();
        }
        if crate::theme::from_id(&self.hud.scheme).is_none() {
            self.hud.scheme = crate::theme::id(crate::theme::DEFAULT).into();
        }
        if !crate::theme::is_known_noise_style(&self.hud.noise_style) {
            self.hud.noise_style = crate::theme::DEFAULT_NOISE_STYLE.into();
        }
        if !crate::theme::is_known_material(&self.hud.material) {
            self.hud.material = crate::theme::DEFAULT_MATERIAL.into();
        }
        let defaults = Config::default();
        if !crate::launcher::is_known_terminal(&self.hud.terminal) {
            self.hud.terminal = defaults.hud.terminal.clone();
        }
        // `f64::clamp` keeps NaN as NaN, and TOML accepts `nan` / `inf`, so
        // check finiteness before clamping anything.
        self.border.thickness = finite(self.border.thickness, defaults.border.thickness, 1.0, 12.0);
        self.border.radius = finite(self.border.radius, defaults.border.radius, 0.0, 30.0);
        self.border.hue_speed =
            finite(self.border.hue_speed, defaults.border.hue_speed, 0.0, 360.0);
        self.border.lightness = finite(self.border.lightness, defaults.border.lightness, 0.5, 0.95);
        self.border.chroma = finite(self.border.chroma, defaults.border.chroma, 0.0, 0.3);
        self.border.frame_ms = self.border.frame_ms.clamp(8, 200);

        self.window.maximize_shrink = self.window.maximize_shrink.clamp(10, 100);
        self.window.transparency_high = self.window.transparency_high.clamp(2, 99);
        self.window.transparency_low = self.window.transparency_low.clamp(1, 98);
        if self.window.transparency_low >= self.window.transparency_high {
            self.window.transparency_low = self.window.transparency_high - 1;
        }
        self.window.overlay_opacity = self.window.overlay_opacity.clamp(1, 100);

        self.hud.flow_fps = self.hud.flow_fps.clamp(1, 120);
        self.hud.fluid_fps = self.hud.fluid_fps.clamp(1, 30);
        self.hud.flow_speed = finite(self.hud.flow_speed, defaults.hud.flow_speed, 0.1, 5.0);
        self.hud.screen_margin = self.hud.screen_margin.clamp(0, 400);
        self
    }
}

/// A finite value clamped to `min..=max`; NaN and infinities fall back to
/// `fallback` (the default for the field).
fn finite(value: f64, fallback: f64, min: f64, max: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

/// Where the settings file lives: `%APPDATA%\ahahub\config.toml`.
pub fn path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("ahahub").join("config.toml")
}

/// The live settings, loaded on first use.
///
/// A `LazyLock` of an immutable `Config` would force a restart for every
/// change; a plain `Arc<Config>` passed down the call tree would have to be
/// plumbed through the border thread, the window actions and every Slint
/// callback. One process-wide `RwLock` keeps reads cheap (the border thread
/// takes a snapshot per tick) and gives the Settings window a single place to
/// write through.
pub static CONFIG: LazyLock<RwLock<Config>> = LazyLock::new(|| RwLock::new(load()));

/// A snapshot of the current settings.
pub fn get() -> Config {
    CONFIG
        .read()
        .map(|config| config.clone())
        .unwrap_or_default()
}

/// Applies `change` to the live settings, saves them, and returns the new
/// snapshot.
pub fn update(change: impl FnOnce(&mut Config)) -> Config {
    let mut config = match CONFIG.write() {
        Ok(config) => config,
        Err(poisoned) => poisoned.into_inner(),
    };
    change(&mut config);
    *config = config.clone().sanitized();
    let snapshot = config.clone();
    drop(config);
    if let Err(error) = save(&snapshot) {
        log::warn!("cannot save settings: {error}");
    }
    snapshot
}

/// Puts every setting back to its default and saves.
pub fn reset() -> Config {
    update(|config| *config = Config::default())
}

/// Applies one value from the Settings window by name. The window's controls
/// work in whole numbers; `set` converts them to the config's units (e.g.
/// lightness percent → 0..1).
pub fn set(name: &str, value: i32) -> Config {
    update(|config| {
        let float = value as f64;
        match name {
            "language" => config.language = crate::i18n::locale_at(value).into(),
            "border.thickness" => config.border.thickness = float,
            "border.radius" => config.border.radius = float,
            "border.hue_speed" => config.border.hue_speed = float,
            "border.lightness" => config.border.lightness = float / 100.0,
            "border.chroma" => config.border.chroma = float / 100.0,
            "border.frame_ms" => config.border.frame_ms = value,
            "window.maximize_shrink" => config.window.maximize_shrink = value,
            "window.transparency_high" => config.window.transparency_high = value,
            "window.transparency_low" => config.window.transparency_low = value,
            "window.overlay_opacity" => config.window.overlay_opacity = value,
            "hud.flow_fps" => config.hud.flow_fps = value,
            "hud.fluid_fps" => config.hud.fluid_fps = value,
            "hud.flow_speed" => config.hud.flow_speed = float / 100.0,
            "hud.remote_auto_connect" => config.hud.remote_auto_connect = value != 0,
            "hud.terminal" => {
                let choices = crate::launcher::terminal_choices();
                config.hud.terminal = usize::try_from(value)
                    .ok()
                    .and_then(|index| choices.get(index).map(|(id, _)| (*id).to_string()))
                    .unwrap_or_else(|| "auto".into());
            }
            // The settings window's noise-style list reports the list index.
            "hud.noise_style" => {
                config.hud.noise_style = crate::theme::noise_style_id_at(value).into()
            }
            // The settings window's material list reports the list index.
            "hud.material" => config.hud.material = crate::theme::material_id_at(value).into(),
            "hud.screen_margin" => config.hud.screen_margin = value,
            // The settings window's scheme list reports the list index.
            "hud.scheme" => config.hud.scheme = crate::theme::id_at(value).into(),
            other => log::warn!("unknown setting {other}"),
        }
    })
}

/// A percentage (0..100) in the alpha units layered windows use.
pub fn alpha_from_percent(percent: i32) -> u8 {
    ((percent.clamp(0, 100) as f32 / 100.0) * 255.0).round() as u8
}

impl HudSettings {
    /// How often the flow gradient redraws. Nanosecond resolution, so a
    /// setting of 30 fps really is 30 fps (whole-millisecond rounding turned
    /// 1000/60 into 16 ms, i.e. 62.5 fps).
    pub fn flow_interval(&self) -> Duration {
        let fps = self.flow_fps.clamp(1, 120).max(1) as u64;
        Duration::from_nanos(1_000_000_000 / fps)
    }

    /// How often the Gilded fluid texture regenerates. Separate from
    /// [`Self::flow_interval`] because per-pixel generation is far heavier than
    /// the Slint gradient clock.
    pub fn fluid_interval(&self) -> Duration {
        let fps = self.fluid_fps.clamp(1, 30).max(1) as u64;
        Duration::from_nanos(1_000_000_000 / fps)
    }
}

fn load() -> Config {
    let path = path();
    match std::fs::read_to_string(&path) {
        Ok(text) => match toml::from_str::<toml::Table>(&text) {
            Ok(mut table) => {
                migrate_legacy_scheme(&mut table);
                migrate_legacy_noise(&mut table);
                migrate_gilded_noise(&mut table);
                match table.try_into::<Config>() {
                    Ok(config) => config.sanitized(),
                    Err(error) => {
                        log::warn!("cannot parse {}: {error}; using defaults", path.display());
                        Config::default()
                    }
                }
            }
            Err(error) => {
                log::warn!("cannot parse {}: {error}; using defaults", path.display());
                Config::default()
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(error) => {
            log::warn!("cannot read {}: {error}; using defaults", path.display());
            Config::default()
        }
    }
}

/// Older versions stored the gradient scheme as a number (0..4). Turn it into
/// the scheme's id before parsing, so the rest of an old file still loads.
fn migrate_legacy_scheme(table: &mut toml::Table) {
    let Some(hud) = table.get_mut("hud").and_then(toml::Value::as_table_mut) else {
        return;
    };
    let Some(index) = hud.get("scheme").and_then(toml::Value::as_integer) else {
        return;
    };
    // Out-of-range numbers become the default scheme (see `theme::id_at`); a
    // bad legacy value must not make the whole file fail to parse.
    let index = i32::try_from(index).unwrap_or(-1);
    hud.insert(
        "scheme".into(),
        toml::Value::String(crate::theme::id_at(index).into()),
    );
}

/// Older versions had a boolean `gradient_noise` switch. Map it onto the new
/// `noise_style` choice: off -> "none", on -> "liquid".
fn migrate_legacy_noise(table: &mut toml::Table) {
    let Some(hud) = table.get_mut("hud").and_then(toml::Value::as_table_mut) else {
        return;
    };
    if hud.contains_key("noise_style") {
        return;
    }
    let Some(enabled) = hud.get("gradient_noise").and_then(toml::Value::as_bool) else {
        return;
    };
    hud.insert(
        "noise_style".into(),
        toml::Value::String(if enabled { "liquid" } else { "none" }.into()),
    );
    hud.remove("gradient_noise");
}

/// Gilded used to be the last `noise_style` choice. It is now its own
/// background material, so move an existing `noise_style = "gilded"` over and
/// leave a valid gradient noise style behind for when the user switches back.
fn migrate_gilded_noise(table: &mut toml::Table) {
    let Some(hud) = table.get_mut("hud").and_then(toml::Value::as_table_mut) else {
        return;
    };
    if hud.get("noise_style").and_then(toml::Value::as_str) != Some("gilded") {
        return;
    }
    if !hud.contains_key("material") {
        hud.insert("material".into(), toml::Value::String("gilded".into()));
    }
    hud.insert(
        "noise_style".into(),
        toml::Value::String(crate::theme::DEFAULT_NOISE_STYLE.into()),
    );
}

fn save(config: &Config) -> std::io::Result<()> {
    let path = path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body =
        toml::to_string_pretty(config).map_err(|error| std::io::Error::other(error.to_string()))?;
    let text = format!(
        "# ahahub settings — written by the Settings window.\n\
         # Delete this file, or any line, to go back to the defaults.\n\n{body}"
    );
    // Write to a temporary file first so a crash cannot leave a half-written
    // config behind.
    let temporary = path.with_extension("toml.tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, &path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_interval_is_an_exact_frame_time() {
        let mut hud = HudSettings::default();
        hud.flow_fps = 30;
        assert_eq!(hud.flow_interval(), Duration::from_nanos(33_333_333));
        hud.flow_fps = 60;
        assert_eq!(hud.flow_interval(), Duration::from_nanos(16_666_666));
        hud.flow_fps = 120;
        assert_eq!(hud.flow_interval(), Duration::from_nanos(8_333_333));
    }

    #[test]
    fn fluid_fps_is_separate_from_flow_fps_and_clamped() {
        let mut hud = HudSettings::default();
        assert_eq!(hud.flow_fps, 30);
        assert_eq!(hud.fluid_fps, 10);
        assert_eq!(hud.fluid_interval(), Duration::from_millis(100));
        hud.fluid_fps = 30;
        assert_eq!(hud.fluid_interval(), Duration::from_nanos(33_333_333));
        // Changing the gradient frame rate must not move the fluid timer.
        hud.flow_fps = 60;
        assert_eq!(hud.fluid_interval(), Duration::from_nanos(33_333_333));

        let mut config = Config::default();
        config.hud.fluid_fps = 0;
        assert_eq!(config.clone().sanitized().hud.fluid_fps, 1);
        config.hud.fluid_fps = 999;
        assert_eq!(config.sanitized().hud.fluid_fps, 30);
    }

    #[test]
    fn terminal_defaults_to_auto_and_rejects_unknown_ids() {
        assert_eq!(HudSettings::default().terminal, "auto");
        let mut config = Config::default();
        config.hud.terminal = "definitely-not-a-terminal".into();
        assert_eq!(config.clone().sanitized().hud.terminal, "auto");
        config.hud.terminal = "alacritty".into();
        assert_eq!(config.sanitized().hud.terminal, "alacritty");
    }

    #[test]
    fn noise_style_defaults_to_liquid_and_rejects_unknown_ids() {
        assert_eq!(HudSettings::default().noise_style, "liquid");
        let mut config = Config::default();
        config.hud.noise_style = "definitely-not-a-noise".into();
        assert_eq!(config.clone().sanitized().hud.noise_style, "liquid");
        config.hud.noise_style = "aurora".into();
        assert_eq!(config.sanitized().hud.noise_style, "aurora");
    }

    #[test]
    fn material_defaults_to_gradient_and_rejects_unknown_ids() {
        assert_eq!(HudSettings::default().material, "gradient");
        let mut config = Config::default();
        config.hud.material = "definitely-not-a-material".into();
        assert_eq!(config.clone().sanitized().hud.material, "gradient");
        config.hud.material = "gilded".into();
        assert_eq!(config.sanitized().hud.material, "gilded");
    }

    #[test]
    fn legacy_gilded_noise_style_migrates_to_the_gilded_material() {
        let mut table: toml::Table = toml::from_str("[hud]\nnoise_style = \"gilded\"\n").unwrap();
        migrate_gilded_noise(&mut table);
        let config: Config = table.try_into().unwrap();
        assert_eq!(config.hud.material, "gilded");
        assert_eq!(config.hud.noise_style, "liquid");

        // An explicit material always wins; only the invalid noise value is
        // replaced with the default.
        let mut table: toml::Table =
            toml::from_str("[hud]\nmaterial = \"gradient\"\nnoise_style = \"gilded\"\n").unwrap();
        migrate_gilded_noise(&mut table);
        let config: Config = table.try_into().unwrap();
        assert_eq!(config.hud.material, "gradient");
        assert_eq!(config.hud.noise_style, "liquid");
    }

    #[test]
    fn legacy_gradient_noise_switch_migrates_to_a_style() {
        let mut table: toml::Table = toml::from_str("[hud]\ngradient_noise = false\n").unwrap();
        migrate_legacy_noise(&mut table);
        let config: Config = table.try_into().unwrap();
        assert_eq!(config.hud.noise_style, "none");

        let mut table: toml::Table = toml::from_str("[hud]\ngradient_noise = true\n").unwrap();
        migrate_legacy_noise(&mut table);
        let config: Config = table.try_into().unwrap();
        assert_eq!(config.hud.noise_style, "liquid");

        // A new-style value wins over the legacy switch.
        let mut table: toml::Table =
            toml::from_str("[hud]\ngradient_noise = true\nnoise_style = \"marble\"\n").unwrap();
        migrate_legacy_noise(&mut table);
        let config: Config = table.try_into().unwrap();
        assert_eq!(config.hud.noise_style, "marble");
    }

    #[test]
    fn sanitize_falls_back_to_defaults_for_non_finite_values() {
        let defaults = Config::default();
        let mut config = Config::default();
        config.border.thickness = f64::NAN;
        config.border.radius = f64::INFINITY;
        config.border.hue_speed = f64::NEG_INFINITY;
        config.border.lightness = f64::NAN;
        config.border.chroma = f64::INFINITY;
        config.hud.flow_speed = f64::NAN;

        let sanitized = config.sanitized();
        assert_eq!(sanitized.border.thickness, defaults.border.thickness);
        assert_eq!(sanitized.border.radius, defaults.border.radius);
        assert_eq!(sanitized.border.hue_speed, defaults.border.hue_speed);
        assert_eq!(sanitized.border.lightness, defaults.border.lightness);
        assert_eq!(sanitized.border.chroma, defaults.border.chroma);
        assert_eq!(sanitized.hud.flow_speed, defaults.hud.flow_speed);
    }

    #[test]
    fn sanitize_clamps_out_of_range_values() {
        let mut config = Config::default();
        config.border.thickness = 99.0;
        config.border.radius = -5.0;
        config.border.hue_speed = 9999.0;
        config.border.lightness = 0.1;
        config.border.chroma = 2.0;
        config.border.frame_ms = 0;
        config.window.maximize_shrink = 500;
        config.window.transparency_high = 1000;
        config.window.transparency_low = 1000;
        config.window.overlay_opacity = 0;
        config.hud.flow_fps = 1000;
        config.hud.flow_speed = 50.0;
        config.hud.screen_margin = 99999;

        let sanitized = config.sanitized();
        assert_eq!(sanitized.border.thickness, 12.0);
        assert_eq!(sanitized.border.radius, 0.0);
        assert_eq!(sanitized.border.hue_speed, 360.0);
        assert_eq!(sanitized.border.lightness, 0.5);
        assert_eq!(sanitized.border.chroma, 0.3);
        assert_eq!(sanitized.border.frame_ms, 8);
        assert_eq!(sanitized.window.maximize_shrink, 100);
        assert_eq!(sanitized.window.transparency_high, 99);
        assert_eq!(sanitized.window.transparency_low, 98);
        assert_eq!(sanitized.window.overlay_opacity, 1);
        assert_eq!(sanitized.hud.flow_fps, 120);
        assert_eq!(sanitized.hud.flow_speed, 5.0);
        assert_eq!(sanitized.hud.screen_margin, 400);
    }

    #[test]
    fn sanitize_keeps_the_two_transparency_steps_ordered() {
        let mut config = Config::default();
        config.window.transparency_high = 10;
        config.window.transparency_low = 90;

        let sanitized = config.sanitized();
        assert_eq!(sanitized.window.transparency_high, 10);
        assert_eq!(sanitized.window.transparency_low, 9);
    }

    #[test]
    fn sanitize_falls_back_to_english_for_unknown_languages() {
        let mut config = Config::default();
        config.language = "xx".into();
        assert_eq!(config.sanitized().language, "en");

        let mut config = Config::default();
        config.language = "zh-CN".into();
        assert_eq!(config.sanitized().language, "zh-CN");
    }

    #[test]
    fn sanitize_falls_back_to_the_default_scheme_for_unknown_ids() {
        let mut config = Config::default();
        config.hud.scheme = "rainbow".into();
        assert_eq!(config.sanitized().hud.scheme, "aurora");

        let mut config = Config::default();
        config.hud.scheme = "candy".into();
        assert_eq!(config.sanitized().hud.scheme, "candy");
    }

    #[test]
    fn legacy_numeric_scheme_is_migrated_to_its_id() {
        let mut table: toml::Table = toml::from_str("[hud]\nscheme = 2\n").unwrap();
        migrate_legacy_scheme(&mut table);
        let config: Config = table.try_into().unwrap();
        assert_eq!(config.hud.scheme, "rosy-celestial");
    }

    #[test]
    fn scheme_names_are_left_alone_by_the_migration() {
        let mut table: toml::Table = toml::from_str("[hud]\nscheme = \"prism\"\n").unwrap();
        migrate_legacy_scheme(&mut table);
        let config: Config = table.try_into().unwrap();
        assert_eq!(config.hud.scheme, "prism");
    }

    #[test]
    fn alpha_converts_percent_with_clamping() {
        assert_eq!(alpha_from_percent(0), 0);
        assert_eq!(alpha_from_percent(50), 128);
        assert_eq!(alpha_from_percent(80), 204);
        assert_eq!(alpha_from_percent(100), 255);
        assert_eq!(alpha_from_percent(200), 255);
        assert_eq!(alpha_from_percent(-10), 0);
    }
}
