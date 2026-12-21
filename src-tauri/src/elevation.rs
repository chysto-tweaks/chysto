//! Administrator rights: whether this run has them, and starting again with them.
//!
//! CHYSTO changes Windows only when it runs as administrator. Without the
//! rights it stays in trial mode, so declining the Windows prompt is safe.

use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TokenElevationType, TokenElevationTypeDefault, TOKEN_ELEVATION_TYPE, TOKEN_QUERY};
use windows::Win32::System::RemoteDesktop::{WTSFreeMemory, WTSQuerySessionInformationW, WTSUserName, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::WindowsProgramming::GetUserNameW;
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, SW_SHOWNORMAL};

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

/// `false` for a standard account: Windows would ask for another account's
/// password, and CHYSTO would then run as that account, not this one.
pub fn can_elevate() -> bool {
    if is_elevated() {
        return true;
    }
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return true;
        }
        let mut kind = TOKEN_ELEVATION_TYPE::default();
        let mut size = 0u32;
        let read = GetTokenInformation(token, TokenElevationType, Some(&mut kind as *mut _ as *mut _), size_of::<TOKEN_ELEVATION_TYPE>() as u32, &mut size);
        let _ = CloseHandle(token);
        // An administrator with UAC on holds a limited token that can be raised;
        // a standard account holds a default one.
        read.is_err() || kind != TokenElevationTypeDefault
    }
}

/// The account this run belongs to and the one signed in to this Windows
/// session, when they differ: someone typed another account's password into
/// the Windows prompt. Settings "for the current user" would then go to that
/// other account. `None` when they match or the session has no user.
pub fn other_account() -> Option<(String, String)> {
    let running = unsafe {
        let mut buffer = [0u16; 257];
        let mut size = buffer.len() as u32;
        GetUserNameW(Some(PWSTR(buffer.as_mut_ptr())), &mut size).ok()?;
        String::from_utf16_lossy(&buffer[..size.saturating_sub(1) as usize])
    };
    let signed_in = unsafe {
        let mut text = PWSTR::null();
        let mut bytes = 0u32;
        WTSQuerySessionInformationW(Some(WTS_CURRENT_SERVER_HANDLE), WTS_CURRENT_SESSION, WTSUserName, &mut text, &mut bytes).ok()?;
        let name = text.to_string().unwrap_or_default();
        WTSFreeMemory(text.0 as *mut _);
        name
    };
    differ(&running, &signed_in).then_some((running, signed_in))
}

fn differ(running: &str, signed_in: &str) -> bool {
    !signed_in.is_empty() && !running.eq_ignore_ascii_case(signed_in)
}

/// A plain Windows message box, for before the window exists.
pub fn tell(text: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from("CHYSTO"), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST);
    }
}

/// What to say when CHYSTO runs as another account than the one signed in.
pub fn other_account_text(running: &str, signed_in: &str) -> String {
    format!(
        "CHYSTO отримав права облікового запису «{running}», а в Windows зараз увійшов «{signed_in}». \
         Налаштування записалися б не в той обліковий запис, тому CHYSTO нічого не змінюватиме.\n\
         Увійди в Windows під обліковим записом адміністратора й запусти CHYSTO знову.\n\n\
         CHYSTO got the rights of the account \"{running}\", but \"{signed_in}\" is signed in to Windows. \
         Settings would go to the wrong account, so CHYSTO changes nothing.\n\
         Sign in to Windows with an administrator account and start CHYSTO again."
    )
}

#[cfg(test)]
mod tests {
    use super::differ;

    #[test]
    fn another_account_is_noticed_and_a_session_without_a_user_is_not() {
        assert!(differ("tester", "plain"));
        assert!(!differ("Tester", "tester"));
        assert!(!differ("tester", ""));
    }
}