# ahahub

**English** | [中文](README-zh.md)

A visual-effects Windows HUD with window management and more.

![The HUD](screenshots/overlay-glow-idle.png)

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
| Window | Maximize | Maximises the focused window; a maximised window shrinks to 80% of its size, centred, and a window that fills the screen is left alone |
| Window | Transparent | Cycles the window's opacity: 100% → 80% → 50% → 100% |
| Window | Overlay | Puts the focused window into overlay mode: click-through, 80% opacity, always-on-top without a border. At most one window at a time; clicking the row again restores the overlay window whatever has the focus |
| Terminal | — | Opens Windows Terminal running PowerShell (falls back to `powershell.exe`) |
| Alacritty | — | Opens Alacritty with its default configuration |
| Explorer | — | Opens File Explorer |
| Gradient | — | Cycles the gradient scheme |
| Keycast | — | *placeholder — on-screen key display* |
| Hide | — | *placeholder* |
| Settings | — | *placeholder* |
| Exit | — | Quits the HUD |

Placeholders log an `[action]` line and do nothing else.

## Project layout

```
src/
├─ main.rs              app wiring: UI setup, timers, click dispatch
├─ slint_window.rs      Slint window → HWND
├─ launcher.rs          opening external programs (Alacritty / terminal / Explorer)
├─ app/                 process startup
│  ├─ mod.rs            single instance + UIAccess, in the right order
│  ├─ single_instance.rs global mutex
│  └─ uiaccess.rs       elevated relaunch for "super always-on-top"
├─ hud/                 the HUD window
│  ├─ mod.rs            docking to the right edge
│  ├─ buttons.rs        button catalogue and action dispatch
│  ├─ glow.rs           per-row glow masks
│  └─ rows.rs           button definition → row data
├─ keycast/             on-screen key window (placeholder)
├─ settings/            settings window (placeholder)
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
   ├─ overlay.rs        our own window: styles, staying on top
   ├─ overlay_mode.rs   the one overlay window: click-through, 80%, topmost
   ├─ target.rs         which window has the focus
   ├─ size.rs           Normal / Maximized / Fullscreen classification
   ├─ topmost.rs        always-on-top state
   └─ transparent.rs    opacity cycle

ui/                     Slint UI sources
├─ main.slint           window layout, timers, width measurement
├─ button.slint         one row: glow, label, badge, hover
└─ theme.slint          OKLCH gradient engine and the five schemes
```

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
  `EVENT_OBJECT_LOCATIONCHANGE` and is redrawn at 30 Hz; the colours are a
  fixed-lightness OKLCH hue wheel. The border disappears when the window is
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
