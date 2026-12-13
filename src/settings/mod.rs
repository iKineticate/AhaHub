//! The settings window: a normal window, unlike the two overlays.
//!
//! It differs from [`crate::hud`] and [`crate::keycast`] on purpose:
//!
//! - it keeps its **taskbar button** and Alt-Tab entry, so it can be found;
//! - it **can be activated**, so text fields and buttons work normally;
//! - it is resizable and does not stay on top;
//! - it probably wants a **custom title bar** (frameless window, dragged by its
//!   own header) instead of the Win32 caption.
//!
//! In other words: do **not** call `window::make_overlay` on it.

// Nothing is implemented yet.
