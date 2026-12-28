//! Button catalogue and action dispatch for the overlay hub.
//!
//! Each button is a **main label** (rendered with the flowing gradient) plus an
//! optional **badge** (a secondary text with a fixed color), shown on the right.
//!
//! `strum` derives iteration and the code<->variant mapping from the enum
//! itself, so there is no `ALL` array to keep in sync with [`ButtonId`].
//!
//! To add a new button:
//!   1. Add a variant to [`ButtonId`] (next unused discriminant).
//!   2. Give it a main label in [`ButtonId::label`].
//!   3. Optionally give it a badge (text + fixed color) in [`ButtonId::badge`].
//!   4. Give it an action in [`ButtonId::run`].
//!
//! The final on-screen order is sorted by the **measured** pixel width of each
//! row (main + badge), reported back from the UI. See `src/main.rs`.

use strum::{EnumIter, EnumProperty, EnumString, IntoEnumIterator, IntoStaticStr};

/// Stable id for every button; its variant name is the string the UI sends back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, EnumString, IntoStaticStr, EnumProperty)]
pub enum ButtonId {
    #[strum(props(BadgeColor = "Red"))]
    WindowMaximize,
    #[strum(props(BadgeColor = "Red"))]
    WindowsOverlay,
    #[strum(props(BadgeColor = "Orange"))]
    WindowFocus,
    #[strum(props(BadgeColor = "Orange"))]
    WindowsTransparent,
    #[strum(props(BadgeColor = "Orange"))]
    WindowsTop,
    Terminal,
    Explorer,
    TaskManager,
    RemoteDesktop,
    Settings,
    Keycast,
    Hide,
    Exit,
}

/// Fixed badge colors.
#[derive(EnumString, EnumProperty)]
enum BadgeColor {
    #[strum(props(Red = "255", Green = "92", Blue = "92"))]
    Red,
    #[strum(props(Red = "255", Green = "138", Blue = "61"))]
    Orange,
    #[strum(props(Red = "77", Green = "255", Blue = "157"))]
    Green,
    #[strum(props(Red = "138", Green = "92", Blue = "255"))]
    Purple,
    #[strum(props(Red = "255", Green = "105", Blue = "180"))]
    Pink,
}

/// An optional secondary text with a fixed color, shown on the right.
#[derive(Debug, Clone)]
pub struct Badge {
    pub text: String,
    pub color: (u8, u8, u8),
}

/// A button's definition.
#[derive(Debug, Clone)]
pub struct ButtonDef {
    pub id: ButtonId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The action was handled; keep the overlay running.
    Continue,
    /// Shut the overlay down.
    Quit,
    /// Toggle always-on-top on the focused window.
    ToggleTopmost,
    /// Maximise the focused window (or shrink a maximised one to 80%, centred).
    ToggleMaximize,
    /// Cycle the focused window's opacity (100% → 80% → 50% → 100%).
    CycleTransparency,
    /// Toggle overlay mode on the focused window (click-through, 80% opaque,
    /// topmost without a border).
    ToggleOverlay,
    /// Open a terminal: Windows Terminal first, then any installed
    /// third-party terminal, then the classic Windows console.
    LaunchTerminal,
    /// Open File Explorer.
    LaunchExplorer,
    /// Open Task Manager.
    LaunchTaskManager,
    /// Open Remote Desktop Connection (connecting to the last saved computer
    /// when `hud.remote_auto_connect` is on).
    LaunchRemoteDesktop,
    /// Open the settings window.
    OpenSettings,
}

impl ButtonId {
    /// All buttons, in declaration order (strum `EnumIter`).
    pub fn all() -> impl Iterator<Item = ButtonId> {
        ButtonId::iter()
    }

    /// The string id sent to the UI: the variant name.
    pub fn code(self) -> &'static str {
        self.into()
    }

    /// Parses the id coming back from the UI.
    pub fn from_code(code: &str) -> Option<Self> {
        code.parse().ok()
    }

    /// Translation key for the main label.
    fn label_key(self) -> &'static str {
        match self {
            ButtonId::WindowsTransparent
            | ButtonId::WindowMaximize
            | ButtonId::WindowsOverlay
            | ButtonId::WindowFocus
            | ButtonId::WindowsTop => "button.window.label",
            ButtonId::Terminal => "button.terminal.label",
            ButtonId::Explorer => "button.explorer.label",
            ButtonId::TaskManager => "button.taskmanager.label",
            ButtonId::RemoteDesktop => "button.remote.label",
            ButtonId::Settings => "button.settings.label",
            ButtonId::Keycast => "button.keycast.label",
            ButtonId::Hide => "button.hide.label",
            ButtonId::Exit => "button.exit.label",
        }
    }

    /// Translation key for the badge, if the button has one.
    fn badge_key(self) -> Option<&'static str> {
        match self {
            ButtonId::WindowsTransparent => Some("button.transparent.badge"),
            ButtonId::WindowMaximize => Some("button.maximize.badge"),
            ButtonId::WindowsOverlay => Some("button.overlay.badge"),
            ButtonId::WindowFocus => Some("button.focus.badge"),
            ButtonId::WindowsTop => Some("button.top.badge"),
            _ => None,
        }
    }

    /// Main text (gradient-colored), in the current language.
    pub fn label(self) -> String {
        rust_i18n::t!(self.label_key()).to_string()
    }

    /// Optional fixed-color secondary text shown on the right of the button.
    pub fn badge(self) -> Option<Badge> {
        let key = self.badge_key()?;
        let badge_color = self.get_str("BadgeColor")?.parse::<BadgeColor>().ok()?;
        let r = badge_color.get_str("Red")?.parse::<u8>().ok()?;
        let g = badge_color.get_str("Green")?.parse::<u8>().ok()?;
        let b = badge_color.get_str("Blue")?.parse::<u8>().ok()?;
        let color = (r, g, b);
        Some(Badge {
            text: rust_i18n::t!(key).to_string(),
            color,
        })
    }

    /// Runs the button's action. Wire the real feature for each id here.
    pub fn run(self) -> Action {
        match self {
            ButtonId::WindowsTop => return Action::ToggleTopmost,
            ButtonId::WindowMaximize => return Action::ToggleMaximize,
            ButtonId::WindowsTransparent => return Action::CycleTransparency,
            ButtonId::WindowsOverlay => return Action::ToggleOverlay,
            ButtonId::Exit => return Action::Quit,
            ButtonId::Terminal => return Action::LaunchTerminal,
            ButtonId::Explorer => return Action::LaunchExplorer,
            ButtonId::TaskManager => return Action::LaunchTaskManager,
            ButtonId::RemoteDesktop => return Action::LaunchRemoteDesktop,
            ButtonId::Settings => return Action::OpenSettings,
            _ => log::info!("[action] {:?}", self),
        }
        Action::Continue
    }
}

/// Visual width weight of a string. CJK and other wide glyphs count as 2,
/// everything else as 1 — a close-enough proxy for rendered width.
fn visual_weight(text: &str) -> usize {
    text.chars()
        .map(|character| if character.is_ascii() { 1 } else { 2 })
        .sum()
}

/// A cheap initial guess used before the real measured widths arrive.
pub fn sorted_buttons() -> Vec<ButtonDef> {
    let mut defs: Vec<ButtonDef> = ButtonId::all().map(|id| ButtonDef { id }).collect();
    defs.sort_by_key(|button| {
        let total = visual_weight(&button.id.label())
            + button
                .id
                .badge()
                .as_ref()
                .map_or(0, |badge| visual_weight(&badge.text));
        std::cmp::Reverse(total)
    });
    defs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_round_trips_through_its_code() {
        for id in ButtonId::all() {
            assert_eq!(ButtonId::from_code(id.code()), Some(id));
        }
        assert_eq!(ButtonId::from_code("nope"), None);
    }
}
