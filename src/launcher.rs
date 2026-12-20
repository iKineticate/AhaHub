//! Launching the external programs the HUD offers, and opening web links.

use std::os::windows::process::CommandExt;
use std::process::Command;

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

/// Give the new process its own console window instead of attaching it to the
/// HUD's (debug builds have one, release builds do not).
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// Opens Alacritty with its default configuration.
pub fn launch_alacritty() -> Result<(), String> {
    if spawn("alacritty", &[]).is_ok() {
        return Ok(());
    }

    // Some installers do not put it on PATH.
    let fallback = r"C:\Program Files\Alacritty\alacritty.exe";
    spawn(fallback, &[]).map_err(|e| format!("alacritty: {e}"))
}

/// Opens a terminal running PowerShell.
///
/// Windows Terminal is preferred when present because it is the modern host;
/// the classic console host is the fallback. `wt.exe` starts successfully even
/// when the shell it was asked to run does not exist, so the shell is chosen
/// by checking it is actually installed instead of relying on `wt.exe`'s exit.
pub fn launch_powershell() -> Result<(), String> {
    let shell = if program_exists("pwsh.exe") {
        "pwsh.exe"
    } else if program_exists("powershell.exe") {
        "powershell.exe"
    } else {
        return Err("neither pwsh.exe nor powershell.exe was found".into());
    };

    if spawn("wt.exe", &[shell]).is_ok() {
        return Ok(());
    }

    spawn(shell, &[]).map_err(|e| format!("powershell: {e}"))
}

/// Whether `program` can be found on `PATH` (also trying the `.exe` suffix).
fn program_exists(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    let candidates: Vec<String> = if program
        .rsplit('.')
        .next()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        vec![program.to_string()]
    } else {
        vec![program.to_string(), format!("{program}.exe")]
    };
    std::env::split_paths(&path)
        .any(|directory| candidates.iter().any(|name| directory.join(name).exists()))
}

/// Opens File Explorer at its default view.
pub fn launch_explorer() -> Result<(), String> {
    spawn("explorer.exe", &[]).map_err(|e| format!("explorer: {e}"))
}

/// Opens `url` in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW returns a value greater than 32 on success.
    if result.0 as usize <= 32 {
        Err(format!("cannot open {url}"))
    } else {
        Ok(())
    }
}

/// Starts `program` detached, in its own console window.
fn spawn(program: &str, args: &[&str]) -> std::io::Result<()> {
    Command::new(program)
        .args(args)
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .map(|_| ())
}
