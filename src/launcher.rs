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
/// the classic console host is the fallback.
pub fn launch_powershell() -> Result<(), String> {
    if spawn("wt.exe", &["pwsh.exe"]).is_ok() {
        return Ok(());
    }

    if spawn("wt.exe", &["powershell.exe"]).is_ok() {
        return Ok(());
    }

    spawn("powershell.exe", &[]).map_err(|e| format!("powershell: {e}"))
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
