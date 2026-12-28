//! Remote Desktop Connection: auto-connect to the most recently saved
//! computer, and reuse the window this app already opened for that target.

use std::path::PathBuf;
use std::process::Child;
use std::sync::{LazyLock, Mutex};

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE,
    SetForegroundWindow, ShowWindow,
};
use windows::core::{BOOL, w};

use super::spawn_child;

/// Opens Remote Desktop Connection. With `auto_connect` the most recently
/// saved computer is passed as `/v:<host>`, so mstsc connects straight away;
/// without it (or when no saved computer is known) mstsc opens its normal
/// connection window. A window this launcher already opened for the same
/// target is brought to the front instead of starting a second connection:
/// clicking the row again while Remote Desktop is open must not pile up
/// connection windows (which would also fight over the server's session).
pub fn launch_remote_desktop(auto_connect: bool) -> Result<(), String> {
    let computer = if auto_connect {
        last_remote_desktop_computer()
    } else {
        None
    };
    let target = computer.clone().unwrap_or_default();
    let mut last = LAST_RDP_LAUNCH
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    if let Some(existing) = last.as_mut()
        && existing.target == target
        && matches!(existing.child.try_wait(), Ok(None))
    {
        if let Some(window) = visible_window_of(existing.child.id()) {
            focus_window(window);
            log::info!("Remote Desktop is already open; brought its window to the front");
        }
        return Ok(());
    }

    let child = match computer.as_deref() {
        Some(computer) => {
            let target_argument = format!("/v:{computer}");
            spawn_child("mstsc.exe", &[&target_argument])
        }
        None => spawn_child("mstsc.exe", &[]),
    }
    .map_err(|e| format!("mstsc: {e}"))?;
    *last = Some(RdpLaunch { child, target });
    Ok(())
}

/// The Remote Desktop window this process launched last, so another click can
/// reuse it. Held only while the launcher is deciding; no window handle is
/// stored (the child process id finds the window).
struct RdpLaunch {
    child: Child,
    /// The target the window was opened for (`""` = the connection window).
    target: String,
}

static LAST_RDP_LAUNCH: LazyLock<Mutex<Option<RdpLaunch>>> = LazyLock::new(|| Mutex::new(None));

/// The first visible top-level window belonging to `pid`.
fn visible_window_of(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        window: Option<HWND>,
    }

    unsafe extern "system" fn callback(window: HWND, lparam: LPARAM) -> BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
        if owner == search.pid && unsafe { IsWindowVisible(window).as_bool() } {
            search.window = Some(window);
            return BOOL(0);
        }
        BOOL(1)
    }

    let mut search = Search { pid, window: None };
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut search as *mut Search as isize));
    }
    search.window
}

/// Brings an existing window to the front, restoring it first when minimised.
fn focus_window(window: HWND) {
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        if !SetForegroundWindow(window).as_bool() {
            log::warn!("cannot bring the existing Remote Desktop window to the front");
        }
    }
}

/// The computer most recently saved by Remote Desktop Connection: the first
/// entry of mstsc's "Computer" history (`MRU0` under the current user's
/// `Terminal Server Client\Default` key), falling back to the address in
/// `Documents\Default.rdp` when the history is empty.
fn last_remote_desktop_computer() -> Option<String> {
    recent_mstsc_computer().or_else(default_rdp_computer)
}

fn recent_mstsc_computer() -> Option<String> {
    unsafe {
        let subkey = w!("Software\\Microsoft\\Terminal Server Client\\Default");
        let name = w!("MRU0");
        let mut size = 0u32;
        let result = RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            name,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        );
        if result.0 != 0 || size == 0 {
            return None;
        }
        let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
        let mut written = size;
        let result = RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut written),
        );
        if result.0 != 0 {
            return None;
        }
        let length = buffer
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(buffer.len());
        sanitized_computer(String::from_utf16_lossy(&buffer[..length]))
    }
}

/// Reads `full address:s:<host>` from `Documents\Default.rdp` (written as
/// UTF-16 LE with a BOM on current Windows versions).
fn default_rdp_computer() -> Option<String> {
    let path = PathBuf::from(std::env::var_os("USERPROFILE")?)
        .join("Documents")
        .join("Default.rdp");
    let bytes = std::fs::read(path).ok()?;
    let text = if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let host = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("full address:s:"))?
        .trim()
        .to_string();
    sanitized_computer(host)
}

/// trims the value and rejects whitespace or control characters: mstsc takes
/// the host as a `/v:` argument, and a computer name can contain neither.
fn sanitized_computer(host: String) -> Option<String> {
    let host = host.trim();
    if host.is_empty() || host.chars().any(|c| c.is_control() || c.is_whitespace()) {
        None
    } else {
        Some(host.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_computer_is_trimmed_and_validated() {
        assert_eq!(
            sanitized_computer("  host.example:3389 ".into()).as_deref(),
            Some("host.example:3389")
        );
        assert_eq!(sanitized_computer("".into()), None);
        assert_eq!(sanitized_computer("bad host".into()), None);
        assert_eq!(sanitized_computer("bad\nhost".into()), None);
    }
}
