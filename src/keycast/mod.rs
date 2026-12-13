//! The keycast window: shows which keys are being pressed.
//!
//! Window properties are the same as the HUD's — tool window, never activated,
//! always on top, no taskbar entry, hidden from capture in release builds — so
//! it will start with [`crate::window::make_overlay`].
//!
//! The difference is placement: this window is **not** docked to the right edge.
//! It sits at a fixed default position (or wherever it was last dragged), which
//! means it will not reuse `hud::dock_right` / `hud::ensure_docked`.

// Nothing is implemented yet: the button exists, the window comes later.
