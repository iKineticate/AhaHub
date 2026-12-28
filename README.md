# AhaHub

**English** | [中文](README-zh.md)

A visual-effects Windows HUD with window management and more.

![The HUD](screenshots/ahahub.png)

## Requirements

- Windows 10 or 11
- Rust 1.85+ (the crate uses edition 2024)
- An **elevated** session if you want UIAccess: on start the app tries to
  relaunch itself with a UIAccess token, which is what lets the HUD sit on top
  of fullscreen games. Without it the HUD still works, but fullscreen apps can
  cover it.

## Build and run

```powershell
cargo run              # debug: console logs, window stays capturable
cargo build --release  # optimized binary
```

Debug builds are deliberately capturable so the UI can be inspected while
working on it; release builds hide themselves from screen capture.

## Buttons

The on-screen order is by measured width, so this list is not the visual order.

| Row | Badge | What it does |
| --- | --- | --- |
| Window | Top | Toggles always-on-top on the focused window; the pinned window gets a gradient border |
| Window | Focus | *placeholder* |
| Window | Maximize | Maximises the focused window; a maximised window shrinks to 80% of its size (configurable), centred, and a window that fills the screen is left alone |
| Window | Transparent | Cycles the window's opacity: 100% → 80% → 50% → 100% (both steps are configurable) |
| Window | Overlay | Puts the focused window into overlay mode: click-through, 80% opacity (configurable), always-on-top without a border. At most one window at a time; clicking the row again restores the overlay window whatever has the focus |
| Terminal | — | Opens the terminal chosen in Settings → Terminal: Automatic prefers Windows Terminal, then an installed third-party terminal (Alacritty, Rio, Warp, Hyper, WezTerm, Tabby, Terminus, ConEmu, Cmder, MobaXterm, Git Bash), then the classic Windows console with PowerShell (or `cmd.exe`) |
| Explorer | — | Opens File Explorer |
| TaskMgr | — | Opens Task Manager |
| Remote Desktop Client | — | Opens Remote Desktop Connection; by default it connects straight to the most recently saved computer (`mstsc /v:<host>`); the auto-connect can be turned off in the settings. Clicking again while that window is open brings it to the front instead of opening another connection |
| Keycast | — | *placeholder — on-screen key display* |
| Hide | — | *placeholder* |
| Settings | — | Opens the settings window for the border, window-action and HUD settings; its About section shows the name, version and license |
| Exit | — | Quits the HUD |

Placeholders log an `[action]` line and do nothing else.

The HUD window is shaped to the rows plus their glow: the empty parts of the
window (the padding, the empty left side of short rows) let the mouse through
to whatever is underneath, so only the buttons and their halo take clicks.

## Project layout

```
src/
├─ main.rs              app wiring: UI setup, callback wiring, click dispatch
├─ slint_window.rs      Slint window → HWND
├─ launcher/            opening external programs (terminal / Explorer / Task Manager / Remote Desktop)
├─ i18n.rs              language list and the rust-i18n glue (English by default)
├─ app/                 process startup
│  ├─ mod.rs            single instance + UIAccess, in the right order
│  ├─ single_instance.rs global mutex
│  └─ uiaccess.rs       elevated relaunch for "super always-on-top"
├─ hud/                 the HUD window
│  ├─ mod.rs            docking to the right edge
│  ├─ actions.rs        what a clicked button does (window actions, launcher)
│  ├─ buttons.rs        button catalogue and action mapping
│  ├─ flow.rs           animation clocks and gradient/fluid timers
│  ├─ glow.rs           per-row glow masks
│  ├─ region.rs         window region: only the rows + glow halo take the mouse
│  ├─ wiring.rs         Slint layout → width sorting, glow masks and window region
│  └─ rows.rs           button definition → row data
├─ keycast/             on-screen key window (placeholder)
├─ settings/            settings window
│  ├─ mod.rs            creating, filling and wiring the window
│  └─ config.rs         TOML config: load, defaults, clamping, one global accessor
└─ window/              everything that talks to Windows about windows
   ├─ mod.rs            running an action on the focused window
   ├─ border/           gradient border around pinned windows
   │  ├─ mod.rs         thread, band windows, tracking, z-order
   │  ├─ window.rs      layered click-through band windows and their regions
   │  ├─ render.rs      Direct2D ring into a DIB (per-pixel alpha)
   │  └─ colors.rs      OKLCH hue wheel
   ├─ click_through.rs  WS_EX_LAYERED | WS_EX_TRANSPARENT styles
   ├─ focus.rs          who has the focus, and giving it back
   ├─ layered.rs        WS_EX_LAYERED bookkeeping for Transparent and Overlay
   ├─ maximize.rs       maximise / shrink to 80% and centre
   ├─ overlay_window.rs our own window: styles, staying on top
   ├─ overlay_mode.rs   the one overlay window: click-through, 80%, topmost
   ├─ target.rs         which window has the focus
   ├─ size.rs           Normal / Maximized / Fullscreen classification
   ├─ topmost.rs        always-on-top state
   └─ transparent.rs    opacity cycle

ui/                     Slint UI sources
├─ main.slint           window layout, timers, width measurement
├─ button.slint         one row: glow, label, badge, hover
├─ settings.slint       settings window: navigation column, one page per button, About
└─ theme.slint          OKLCH gradient engine and the five schemes

locales/                rust-i18n translation tables
├─ en.yml               English (source language, fallback)
└─ zh-CN.yml            Simplified Chinese

assets/                 packaging resources
├─ logo.ico             application / window icon
└─ logo.png             256px icon used inside the UI (extracted from logo.ico)
```

> Detailed architecture, startup/click data flows, design decisions and gotchas: [ARCHITECTURE.md](ARCHITECTURE.md) (Chinese).

## Settings

The **Settings** row opens a settings window. Its left side is a navigation column; every page belongs to one button or feature:

| Page | Contents |
| --- | --- |
| Window · Top | Pinned-window border: thickness, corner radius, hue speed, OKLCH lightness/chroma, redraw interval |
| Window · Maximize | Percentage a maximised window shrinks to on the next Maximize press |
| Window · Transparent | The two opacity steps of the Transparent row |
| Window · Overlay | Opacity of the overlay window |
| Remote Desktop | Whether the Remote Desktop row connects to the last saved computer automatically (off: only open the connection window) |
| Terminal | Which terminal the Terminal row opens: Automatic (Windows Terminal first), the terminals installed on this computer, or the system console |
| Language | Interface language (English / 简体中文), applies immediately |
| Hub | Three sub-sections: Theme (background material, gradient scheme/noise style, live gradient preview strip), Flow (gradient/fluid frame rate, speed), Layout (HUD distance from the right edge) |
| About | Application name, description, version, MIT license, author, plus links to the repository (AhaHub) and Slint |

Every change applies immediately and is written to `%APPDATA%\ahahub\config.toml`; missing keys fall back to the defaults, so the file can also be edited by hand (out-of-range values are clamped).

| Section | Key | Default | Meaning |
| --- | --- | --- | --- |
| root | `language` | `en` | interface language: `en`, `zh-CN` |
| border | `thickness` | 4.0 | visible border thickness (logical px, scaled by the target's DPI) |
| border | `radius` | 10.0 | outer corner radius (logical px) |
| border | `hue_speed` | 90.0 | hue wheel speed (degrees per second) |
| border | `lightness` | 0.82 | OKLCH lightness (0.50–0.95) |
| border | `chroma` | 0.19 | OKLCH chroma (0–0.30) |
| border | `frame_ms` | 33 | redraw interval (ms, 8–200) |
| window | `maximize_shrink` | 80 | percentage a maximised window shrinks to on the next Maximize press |
| window | `transparency_high` | 80 | first Transparent step (%) |
| window | `transparency_low` | 50 | second Transparent step (%) |
| window | `overlay_opacity` | 80 | overlay window opacity (%) |
| hud | `flow_fps` | 30 | frames per second of the flowing gradient (1–120) |
| hud | `fluid_fps` | 10 | frames per second of the Gilded fluid texture (1–30), independent of `flow_fps` |
| hud | `flow_speed` | 1.0 | flow speed multiplier (0.1–5.0) |
| hud | `screen_margin` | 16 | distance from the right screen edge (logical px, scaled by the HUD window's DPI) |
| hud | `scheme` | `aurora` | gradient scheme id: `aurora`, `candy`, `rosy-celestial`, `prism`, `pulse` (chosen on the Hub page of the settings; old numeric values are migrated on load) |
| hud | `material` | `gradient` | background material: `gradient` (flowing Slint gradient with the selected scheme and noise style) or `gilded` (CPU-rendered per-pixel jade/gold fluid at a configurable frame rate (`fluid_fps`, default 10), with its own built-in 7-color gradient); a legacy `noise_style = "gilded"` is migrated to `material = "gilded"` on load |
| hud | `noise_style` | `liquid` | noise style of the flowing gradient (used when `material = "gradient"`): `none`, `liquid` (liquid flow), `aurora` (soft light veils), `grain` (tiled fine grain overlay), `marble` (swirl), `wind` (wind over grass: directional gust waves with turbulence); the old boolean `gradient_noise` is migrated on load (`false` → `none`, `true` → `liquid`) |
| hud | `remote_auto_connect` | `true` | Remote Desktop row connects to the most recently saved computer (the last `mstsc` entry); `false` only opens the connection window |
| hud | `terminal` | `auto` | Terminal row: `auto`, `wt`, `alacritty`, `rio`, `warp`, `hyper`, `wezterm`, `tabby`, `terminus`, `conemu`, `cmder`, `mobaxterm`, `gitbash`, `system`; `auto` and an uninstalled choice fall back to Windows Terminal → installed third-party terminal → system console |

There is one live copy per process — a global `LazyLock<RwLock<Config>>` in `config.rs`: readers take a snapshot (the border thread once per tick), and the settings window writes through one `update()` that clamps, saves and hands back the snapshot. That avoids threading a handle through the border thread, the window actions and every Slint callback, and changes need no restart.

## Languages

Translations use [`rust-i18n`](https://github.com/longbridge/rust-i18n): the tables live in `locales/en.yml` (source language and fallback) and `locales/zh-CN.yml`, and are embedded at compile time by `rust_i18n::i18n!("locales", fallback = "en")` in `src/main.rs`, so no translation files are needed at runtime.

English is the default. Switching on the **Language** page of the settings window applies immediately — HUD button labels, the settings window itself and the About page all change, and the choice is saved to the `language` key of `config.toml`. The HUD measures its rows' widths to sort them, so it re-measures and re-sorts after a language switch.

To add a language, add `locales/<locale>.yml` and register it in `LANGUAGES` in `src/i18n.rs` (the locale id must match the file name; the display name is written in the language itself).

## Notes

- Window actions always target the window that has the focus when a row is
  clicked. The HUD never takes that focus, so clicking a row leaves the desktop
  exactly as it was — focus included.
- "Fullscreen" is detected geometrically (the visible frame equals the monitor
  rect, via `DwmGetWindowAttribute`), because borderless fullscreen windows are
  not marked as maximized.
- Colours are computed in OKLCH inside Slint, which keeps the gradient from
  passing through grey.
- The border around a pinned window lives on its own thread and is made of four
  thin, layered, click-through band windows (top, bottom, left, right) placed
  directly below the window. It follows moves immediately via
  `EVENT_OBJECT_LOCATIONCHANGE` and is redrawn at the configured interval
  (33 ms by default); the colours are an OKLCH hue wheel whose lightness,
  chroma and speed are configurable. The border disappears when the window is
  minimized, closed, or loses its topmost state.
- The border is drawn with Direct2D into a 32-bit DIB and uploaded with
  `UpdateLayeredWindow` for real per-pixel alpha. Splitting it into four bands
  keeps DWM's per-frame compositing to the thin ring instead of the window's
  whole area.
- Transparent and Overlay add `WS_EX_LAYERED` to windows that lack it, and the
  last effect to release it removes it again. Click-through is the pair
  `WS_EX_LAYERED | WS_EX_TRANSPARENT`; the HUD remembers the overlay window
  itself, so it can be restored even though clicks no longer reach it. Overlay
  mode is limited to one window: while a
  window is in overlay mode, the next press restores that window whatever has
  the focus (click-through, opacity and topmost back to what they were), so
  the HUD can never produce two click-through windows. Overlay mode makes the
  window topmost without the border; the Top row refuses to toggle an overlay
  window until it leaves overlay mode. Quitting the HUD leaves overlay mode and
  restores the window.

## License

MIT — see [LICENSE](LICENSE). UI built with [Slint](https://slint.dev) under the Slint Royalty-free License.

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)
