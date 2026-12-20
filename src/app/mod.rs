//! Process-level startup: one HUD per session, plus the UIAccess token.

mod single_instance;
mod uiaccess;

use anyhow::Result;

use self::single_instance::SingleInstance;
use self::uiaccess::{check_for_ui_access, prepare_uiaccess_token};

/// Claims the single-instance guard, relaunching with a UIAccess token if needed.
///
/// Order matters: the mutex comes first, then the relaunch. The relaunched
/// child must be able to create the mutex itself, so the guard is released
/// while it is spawned and re-taken only if the relaunch did not happen (e.g.
/// it failed and we keep running in this process).
pub fn claim_single_instance() -> Result<SingleInstance> {
    let mut guard = SingleInstance::new()?;
    let needs_relaunch = !check_for_ui_access().unwrap_or(false);
    if needs_relaunch {
        guard.release();
    }

    // Windows "super always-on-top": with a UIAccess token the HUD can stay
    // above full-screen and other topmost windows. It is optional: when the
    // acquisition fails the thread identity has already been restored and the
    // HUD simply runs without it.
    if let Err(error) = prepare_uiaccess_token() {
        log::warn!("UIAccess unavailable, running without it: {error:#}");
    }

    if needs_relaunch {
        Ok(SingleInstance::new()?)
    } else {
        Ok(guard)
    }
}
