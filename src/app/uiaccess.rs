// obtain useraccess privileges from system applications
// cf: https://github.com/killtimer0/uiaccess/
// https://github.com/fkunn1326/azooKey-Windows/blob/master/crates/ui/src/uiaccess.rs

use std::ffi::c_void;
use std::{mem::size_of, ptr::addr_of_mut};

use anyhow::Result;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
        Security::{
            DuplicateTokenEx, GetTokenInformation, LookupPrivilegeValueW, PRIVILEGE_SET,
            PrivilegeCheck, SE_TCB_NAME, SecurityAnonymous, SecurityImpersonation,
            SetTokenInformation, TOKEN_ACCESS_MASK, TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY,
            TOKEN_DUPLICATE, TOKEN_IMPERSONATE, TOKEN_QUERY, TokenImpersonation, TokenPrimary,
            TokenSessionId, TokenUIAccess,
        },
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32, Process32First, Process32Next,
                TH32CS_SNAPPROCESS,
            },
            Environment::GetCommandLineW,
            SystemServices::PRIVILEGE_SET_ALL_NECESSARY,
            Threading::{
                CreateProcessAsUserW, ExitProcess, GetCurrentProcess, GetStartupInfoW, OpenProcess,
                OpenProcessToken, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION,
                PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW, SetThreadToken,
            },
        },
    },
    core::{BOOL, PWSTR},
};

/// A Win32 handle closed when it goes out of scope; an invalid handle is
/// ignored.
struct OwnedHandle(HANDLE);

impl OwnedHandle {
    fn new(handle: HANDLE) -> Self {
        Self(handle)
    }

    fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Reverts the thread's Winlogon impersonation when dropped.
///
/// It is created right after `SetThreadToken` and lives until the replacement
/// process has been created (or until a failure returns), so no error path can
/// leave the main thread running under the impersonated system identity. A
/// failed revert is fatal: continuing to run as Winlogon is worse than exiting.
struct ImpersonationGuard;

impl Drop for ImpersonationGuard {
    fn drop(&mut self) {
        unsafe {
            if let Err(error) = SetThreadToken(None, None) {
                log::error!("cannot revert the thread impersonation: {error}; aborting");
                std::process::abort();
            }
        }
    }
}

/// The token of the current process (closed on drop).
fn open_current_process_token() -> Result<OwnedHandle> {
    let mut token = HANDLE::default();
    unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_DUPLICATE | TOKEN_QUERY,
            &mut token,
        )
        .map_err(|error| anyhow::anyhow!("OpenProcessToken failed: {error}"))?;
    }
    Ok(OwnedHandle::new(token))
}

/// check for ui access
pub fn check_for_ui_access() -> Result<bool> {
    let mut token_ui_access: BOOL = false.into();
    let mut token_len: u32 = 0;

    let token = open_current_process_token()?;
    unsafe {
        GetTokenInformation(
            token.raw(),
            TokenUIAccess,
            Some(&mut token_ui_access as *mut _ as *mut _),
            size_of::<BOOL>() as u32,
            &mut token_len,
        )
        .map_err(|error| anyhow::anyhow!("GetTokenInformation failed: {error}"))?;
    }
    Ok(token_ui_access.as_bool())
}

/// The process image name of a toolhelp entry.
fn exe_name(entry: &PROCESSENTRY32) -> String {
    let bytes: Vec<u8> = entry.szExeFile.iter().map(|&unit| unit as u8).collect();
    String::from_utf8_lossy(&bytes)
        .trim_end_matches('\0')
        .to_string()
}

/// Duplicates the token of the Winlogon process in `session_id`, but only when
/// it has `SeTcbPrivilege` and actually belongs to that session.
///
/// There can be several Winlogon processes (one per session), so a candidate
/// from another session — or one we cannot open or inspect — is skipped rather
/// than failing the whole search.
fn duplicate_winlogon_token(
    session_id: u32,
    desired_access: TOKEN_ACCESS_MASK,
    privilege_set: &mut PRIVILEGE_SET,
) -> Option<OwnedHandle> {
    unsafe {
        let snapshot = OwnedHandle::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        if snapshot.raw() == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut process_entry = PROCESSENTRY32 {
            dwSize: size_of::<PROCESSENTRY32>() as u32,
            ..Default::default()
        };
        if Process32First(snapshot.raw(), &mut process_entry).is_err() {
            return None;
        }
        loop {
            if let Some(token) =
                winlogon_candidate(&process_entry, session_id, desired_access, privilege_set)
            {
                return Some(token);
            }
            if Process32Next(snapshot.raw(), &mut process_entry).is_err() {
                return None;
            }
        }
    }
}

/// The duplicated token for one Winlogon `entry`, when it is in `session_id`
/// and has the privilege we need. Any per-candidate failure is `None`, so the
/// caller moves on to the next process.
fn winlogon_candidate(
    entry: &PROCESSENTRY32,
    session_id: u32,
    desired_access: TOKEN_ACCESS_MASK,
    privilege_set: &mut PRIVILEGE_SET,
) -> Option<OwnedHandle> {
    if !exe_name(entry).to_lowercase().contains("winlogon") {
        return None;
    }
    unsafe {
        let process = OwnedHandle::new(
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                entry.th32ProcessID,
            )
            .ok()?,
        );
        let mut token = HANDLE::default();
        OpenProcessToken(process.raw(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut token).ok()?;
        let token = OwnedHandle::new(token);

        let mut is_privileged = false.into();
        PrivilegeCheck(token.raw(), privilege_set as *mut _, &mut is_privileged).ok()?;
        if !is_privileged.as_bool() {
            return None;
        }

        let mut token_session_id: u32 = 0;
        let mut token_info_length: u32 = 0;
        GetTokenInformation(
            token.raw(),
            TokenSessionId,
            Some(addr_of_mut!(token_session_id) as *mut c_void),
            size_of::<u32>() as u32,
            &mut token_info_length,
        )
        .ok()?;
        if token_session_id != session_id {
            return None;
        }

        let mut duplicated = HANDLE::default();
        DuplicateTokenEx(
            token.raw(),
            desired_access,
            None,
            SecurityImpersonation,
            TokenImpersonation,
            &mut duplicated,
        )
        .ok()?;
        Some(OwnedHandle::new(duplicated))
    }
}

/// Builds a token for this process with the UIAccess flag set. Returns that
/// token together with the guard that keeps (and later reverts) the Winlogon
/// thread impersonation needed to set the flag and create the child process.
fn create_uiaccess_token() -> Result<(OwnedHandle, ImpersonationGuard)> {
    let token_self = open_current_process_token()?;

    let mut session_id = 0;
    let mut token_info_length = 0;
    unsafe {
        GetTokenInformation(
            token_self.raw(),
            TokenSessionId,
            Some(addr_of_mut!(session_id) as *mut c_void),
            size_of::<u32>() as u32,
            &mut token_info_length,
        )?;
    }

    let mut privilege_set = PRIVILEGE_SET {
        PrivilegeCount: 1,
        Control: PRIVILEGE_SET_ALL_NECESSARY,
        ..Default::default()
    };
    unsafe {
        LookupPrivilegeValueW(None, SE_TCB_NAME, &mut privilege_set.Privilege[0].Luid)?;
    }
    let system_token = duplicate_winlogon_token(session_id, TOKEN_IMPERSONATE, &mut privilege_set)
        .ok_or_else(|| anyhow::anyhow!("no usable Winlogon token in session {session_id}"))?;

    unsafe {
        SetThreadToken(None, Some(system_token.raw()))?;
    }
    // From here on the thread impersonates Winlogon: the guard reverts that on
    // every exit from this function (including the `?` failures below).
    let guard = ImpersonationGuard;

    let mut token_handle = HANDLE::default();
    unsafe {
        DuplicateTokenEx(
            token_self.raw(),
            TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT,
            None,
            SecurityAnonymous,
            TokenPrimary,
            &mut token_handle,
        )?;

        let ui_access: BOOL = true.into();
        SetTokenInformation(
            token_handle,
            TokenUIAccess,
            &ui_access as *const _ as *mut _,
            size_of::<BOOL>() as u32,
        )?;
    }

    Ok((OwnedHandle::new(token_handle), guard))
}

/// Relaunches the application with a UIAccess token when the current process
/// does not have one yet. Returns after the replacement process has started
/// (this process exits) or when UIAccess is already active; on failure the
/// thread identity is restored and the process keeps running without it.
pub fn prepare_uiaccess_token() -> Result<()> {
    let ui_access = check_for_ui_access()?;
    if ui_access {
        log::info!("UIAccess is already enabled");
        return Ok(());
    }

    let (token_handle, _impersonation) = create_uiaccess_token()?;
    // `_impersonation` has to stay alive until the child process exists: the
    // Winlogon impersonation is what allows `CreateProcessAsUserW`.

    // `CreateProcessAsUserW` may modify the command line buffer in place, while
    // the buffer returned by `GetCommandLineW` must never be modified: give it
    // a private, writable copy.
    let mut command_line: Vec<u16> = unsafe { GetCommandLineW().to_string()? }
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let mut startup_info = STARTUPINFOW::default();
    let mut process_info = PROCESS_INFORMATION::default();

    unsafe {
        GetStartupInfoW(&mut startup_info);
        CreateProcessAsUserW(
            Some(token_handle.raw()),
            None,
            Some(PWSTR(command_line.as_mut_ptr())),
            None,
            None,
            false,
            PROCESS_CREATION_FLAGS::default(),
            None,
            None,
            &startup_info,
            &mut process_info,
        )?;

        let _ = CloseHandle(process_info.hProcess);
        let _ = CloseHandle(process_info.hThread);
        ExitProcess(0);
    }
}
