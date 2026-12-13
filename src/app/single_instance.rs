use anyhow::{Context, Result, anyhow};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::Threading::{CreateMutexW, ReleaseMutex},
    },
    core::PCWSTR,
};

use crate::APP_NAME;

pub struct SingleInstance {
    handle: Option<HANDLE>,
}

impl SingleInstance {
    /// Creates a new system-wide mutex to ensure that only one instance of
    /// the application is running.
    pub fn new() -> Result<Self> {
        let name = to_wide(&format!("Global\\{APP_NAME}"));

        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }
            .context("Failed to create single instance mutex.")?;

        if handle.is_invalid() {
            return Err(anyhow!(
                "Failed to create single instance mutex: {:?}",
                unsafe { GetLastError() }
            ));
        }

        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            return Err(anyhow!(
                "{APP_NAME} already running, exit the new process: {:?}",
                unsafe { GetLastError() }
            ));
        }

        Ok(SingleInstance {
            handle: Some(handle),
        })
    }

    /// Releases the mutex early, e.g. right before the app relaunches itself
    /// through the UIAccess path (the child must be able to create it again).
    pub fn release(&mut self) {
        if let Some(handle) = self.handle.take() {
            unsafe {
                let _ = ReleaseMutex(handle);
                let _ = CloseHandle(handle);
            }
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        self.release();
    }
}

/// NUL-terminated UTF-16 buffer for Win32 APIs.
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
