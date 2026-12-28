//! Launching the external programs the HUD offers, and opening web links.
//!
//! The entries are split by concern:
//! - [`terminal`]: which terminals exist on this machine, the setting that
//!   selects one (`hud.terminal`) and the launch chain;
//! - [`remote_desktop`]: Remote Desktop Connection, its saved-computer lookup
//!   and the reuse of the window this app already opened;
//! - this file: the remaining launchers, opening URLs and the process helpers
//!   shared with the submodules.

mod remote_desktop;
mod terminal;

pub use remote_desktop::launch_remote_desktop;
pub use terminal::{is_known_terminal, launch_terminal, terminal_choices};

use std::os::windows::process::CommandExt;
use std::process::{Child, Command};

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

/// Give the new process its own console window instead of attaching it to the
/// HUD's (debug builds have one, release builds do not).
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// Opens File Explorer at its default view.
pub fn launch_explorer() -> Result<(), String> {
    spawn("explorer.exe", &[]).map_err(|e| format!("explorer: {e}"))
}

/// Opens Task Manager.
pub fn launch_task_manager() -> Result<(), String> {
    spawn("taskmgr.exe", &[]).map_err(|e| format!("taskmgr: {e}"))
}

/// Opens `url` in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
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
pub(super) fn spawn(program: &str, args: &[&str]) -> std::io::Result<()> {
    spawn_child(program, args).map(|_| ())
}

/// Like [`spawn`], but keeps the child handle so the caller can tell later
/// whether the program is still running.
pub(super) fn spawn_child(program: &str, args: &[&str]) -> std::io::Result<Child> {
    Command::new(program)
        .args(args)
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
}

/// Whether `program` can be found on `PATH` (also trying the `.exe` suffix).
pub(super) fn program_exists(program: &str) -> bool {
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
