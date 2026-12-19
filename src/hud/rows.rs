//! Converts a button definition into the data the Slint rows render.

use slint::Color;

use crate::{ButtonData, hud::ButtonDef};

/// Turns a button definition into the struct the Slint UI renders.
///
/// The label and badge are looked up now, not cached on [`ButtonDef`], so
/// rebuilding the rows after a language switch picks up the new translation.
pub fn to_row(button: &ButtonDef) -> ButtonData {
    let label = button.id.label();
    let badge = button.id.badge();
    ButtonData {
        code: button.id.code().into(),
        label: label.into(),
        // The badge is a small-caps style label: uppercased here so the UI gets
        // final text (and measures the right width).
        badge_text: badge
            .as_ref()
            .map(|badge| badge.text.to_uppercase())
            .unwrap_or_default()
            .into(),
        badge_color: badge
            .as_ref()
            .map(|badge| Color::from_rgb_u8(badge.color.0, badge.color.1, badge.color.2))
            .unwrap_or(Color::from_rgb_u8(0xff, 0x8a, 0x3d)),
    }
}
