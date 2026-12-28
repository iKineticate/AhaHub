//! The Terminal row: which terminals exist on this machine, which one the
//! settings select (`hud.terminal`), and how that choice is launched.

use std::path::PathBuf;

use super::{program_exists, spawn};

/// Third-party terminals: (config id, display name, executable name on PATH,
/// other usual install locations). They are tried in this order when
/// launching automatically, and listed in this order in the Settings window
/// when installed. All are started without arguments so they open their
/// default shell.
const THIRD_PARTY_TERMINALS: &[(&str, &str, &str, &[&str])] = &[
    (
        "alacritty",
        "Alacritty",
        "alacritty.exe",
        &[
            r"C:\Program Files\Alacritty\alacritty.exe",
            r"%LOCALAPPDATA%\Programs\Alacritty\alacritty.exe",
        ],
    ),
    (
        "rio",
        "Rio",
        "rio.exe",
        &[
            r"C:\Program Files\Rio\rio.exe",
            r"%LOCALAPPDATA%\Programs\Rio\rio.exe",
        ],
    ),
    (
        "warp",
        "Warp",
        "warp.exe",
        &[
            r"C:\Program Files\Warp\warp.exe",
            r"%LOCALAPPDATA%\Programs\Warp\warp.exe",
        ],
    ),
    (
        "hyper",
        "Hyper",
        "hyper.exe",
        &[
            r"C:\Program Files\Hyper\hyper.exe",
            r"%LOCALAPPDATA%\Programs\hyper\hyper.exe",
        ],
    ),
    (
        "wezterm",
        "WezTerm",
        "wezterm-gui.exe",
        &[
            r"C:\Program Files\WezTerm\wezterm-gui.exe",
            r"%LOCALAPPDATA%\Programs\wezterm\wezterm-gui.exe",
        ],
    ),
    (
        "tabby",
        "Tabby",
        "tabby.exe",
        &[
            r"C:\Program Files\Tabby\tabby.exe",
            r"%LOCALAPPDATA%\Programs\Tabby\tabby.exe",
        ],
    ),
    (
        "terminus",
        "Terminus",
        "Terminus.exe",
        &[
            r"C:\Program Files\Terminus\Terminus.exe",
            r"%LOCALAPPDATA%\Programs\Terminus\Terminus.exe",
        ],
    ),
    (
        "conemu",
        "ConEmu",
        "ConEmu64.exe",
        &[
            r"C:\Program Files\ConEmu\ConEmu64.exe",
            r"C:\Program Files (x86)\ConEmu\ConEmu64.exe",
            r"%LOCALAPPDATA%\Programs\ConEmu\ConEmu64.exe",
        ],
    ),
    (
        "cmder",
        "Cmder",
        "Cmder.exe",
        &[
            r"C:\cmder\Cmder.exe",
            r"%LOCALAPPDATA%\Programs\Cmder\Cmder.exe",
        ],
    ),
    (
        "mobaxterm",
        "MobaXterm",
        "MobaXterm.exe",
        &[
            r"C:\Program Files (x86)\MobaXterm\MobaXterm.exe",
            r"C:\Program Files\MobaXterm\MobaXterm.exe",
            r"%LOCALAPPDATA%\Programs\MobaXterm\MobaXterm.exe",
        ],
    ),
    (
        "gitbash",
        "Git Bash",
        "mintty.exe",
        &[
            r"C:\Program Files\Git\usr\bin\mintty.exe",
            r"%LOCALAPPDATA%\Programs\Git\usr\bin\mintty.exe",
        ],
    ),
];

/// The terminals offered in the Settings window, in display order: the
/// automatic preference, the terminals actually installed on this machine, and
/// the classic system console (always available). Each entry is (config id,
/// display name).
pub fn terminal_choices() -> Vec<(&'static str, String)> {
    let mut choices = vec![("auto", rust_i18n::t!("settings.terminal.auto").to_string())];
    if program_exists("wt.exe") {
        choices.push(("wt", "Windows Terminal".to_string()));
    }
    for (id, name, program, locations) in THIRD_PARTY_TERMINALS {
        if terminal_path(program, locations).is_some() {
            choices.push((id, (*name).to_string()));
        }
    }
    choices.push((
        "system",
        rust_i18n::t!("settings.terminal.system").to_string(),
    ));
    choices
}

/// Whether `id` is a terminal id the config may store.
pub fn is_known_terminal(id: &str) -> bool {
    id == "auto"
        || id == "wt"
        || id == "system"
        || THIRD_PARTY_TERMINALS
            .iter()
            .any(|(candidate, ..)| *candidate == id)
}

/// The executable of the third-party terminal with this `id`, if installed.
fn terminal_path_by_id(id: &str) -> Option<String> {
    THIRD_PARTY_TERMINALS
        .iter()
        .find(|(candidate, ..)| *candidate == id)
        .and_then(|(_, _, program, locations)| terminal_path(program, locations))
}

/// Opens a terminal. `selected` is the config id (`hud.terminal`): `"auto"`
/// prefers Windows Terminal, then an installed third-party terminal, then the
/// classic console; any other id opens that terminal, and falls back to the
/// automatic choice when it is not installed.
pub fn launch_terminal(selected: &str) -> Result<(), String> {
    match selected {
        "system" => return launch_system_console(),
        "auto" => {}
        "wt" => {
            if spawn("wt.exe", &[]).is_ok() {
                return Ok(());
            }
        }
        id => {
            if let Some(path) = terminal_path_by_id(id)
                && spawn(&path, &[]).is_ok()
            {
                return Ok(());
            }
        }
    }

    // Automatic: Windows Terminal, then any installed third-party terminal,
    // then the classic console.
    if spawn("wt.exe", &[]).is_ok() {
        return Ok(());
    }
    for (_, _, program, locations) in THIRD_PARTY_TERMINALS {
        if let Some(path) = terminal_path(program, locations)
            && spawn(&path, &[]).is_ok()
        {
            return Ok(());
        }
    }
    launch_system_console()
}

/// PowerShell in a classic console window (its default host), or `cmd.exe`
/// when no PowerShell is found.
fn launch_system_console() -> Result<(), String> {
    let shell = if program_exists("pwsh.exe") {
        "pwsh.exe"
    } else if program_exists("powershell.exe") {
        "powershell.exe"
    } else {
        "cmd.exe"
    };
    spawn(shell, &[]).map_err(|e| format!("system terminal: {e}"))
}

/// The path of a third-party terminal: `program` when it is on PATH,
/// otherwise the first existing install location (`%LOCALAPPDATA%` is
/// expanded).
fn terminal_path(program: &str, locations: &[&str]) -> Option<String> {
    if program_exists(program) {
        return Some(program.to_string());
    }
    for location in locations {
        let path = if let Some(rest) = location.strip_prefix(r"%LOCALAPPDATA%\") {
            match std::env::var_os("LOCALAPPDATA") {
                Some(base) => PathBuf::from(base).join(rest),
                None => continue,
            }
        } else {
            PathBuf::from(location)
        };
        if path.is_file() {
            return Some(path.to_string_lossy().into_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_path_finds_an_installed_location() {
        let dir = std::env::temp_dir().join(format!("ahahub-terminal-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("fake-terminal.exe");
        std::fs::write(&exe, b"").unwrap();
        let exe_string = exe.to_string_lossy().into_owned();
        assert_eq!(
            terminal_path("no-such-terminal-exe", &[&exe_string]),
            Some(exe_string)
        );
        assert_eq!(
            terminal_path("no-such-terminal-exe", &[r"C:\does\not\exist.exe"]),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn known_terminal_ids_cover_every_choice() {
        for id in [
            "auto",
            "wt",
            "system",
            "alacritty",
            "rio",
            "warp",
            "hyper",
            "wezterm",
            "tabby",
            "terminus",
            "conemu",
            "cmder",
            "mobaxterm",
            "gitbash",
        ] {
            assert!(is_known_terminal(id), "{id} should be a known terminal id");
        }
        assert!(!is_known_terminal("definitely-not-a-terminal"));
    }
}
