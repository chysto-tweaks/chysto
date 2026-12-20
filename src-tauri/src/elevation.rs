//! Administrator rights: whether this run has them, and starting again with them.
//!
//! CHYSTO changes Windows only when it runs as administrator. Without the
//! rights it stays in trial mode, so declining the Windows prompt is safe.

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Starts CHYSTO with this argument to keep it in trial mode whatever its rights.
pub const TRIAL_ARG: &str = "--trial";

/// `true` when this run asked for trial mode. A development build always does.
pub fn wants_trial() -> bool {
    cfg!(debug_assertions) || std::env::args().any(|arg| arg == TRIAL_ARG)
}

pub fn is_elevated() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

/// Starts this program again as administrator; Windows asks the user first.
/// `false` when the user said no or the program could not be started.
pub fn relaunch_elevated() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let started = unsafe {
        ShellExecuteW(None, &HSTRING::from("runas"), &HSTRING::from(exe.as_os_str()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
    };
    // ShellExecute reports success as a value above 32.
    started.0 as usize > 32
}