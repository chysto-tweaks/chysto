//! The watch at sign-in: a task in Task Scheduler that starts
//! `CHYSTO.exe --watch` when this user signs in. That run only reads; it
//! opens the window only when Windows has turned back something CHYSTO set.

use std::os::windows::process::CommandExt;
use std::process::Command;

pub const WATCH_ARG: &str = "--watch";
const TASK: &str = r"\CHYSTO\Watch";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Registers the task for the current user, a minute after sign-in, with the
/// rights to read everything. Inputs travel in environment variables.
const REGISTER: &str = "$ErrorActionPreference = 'Stop'; \
    $user = \"$env:USERDOMAIN\\$env:USERNAME\"; \
    $action = New-ScheduledTaskAction -Execute $env:CHYSTO_EXE -Argument '--watch'; \
    $trigger = New-ScheduledTaskTrigger -AtLogOn -User $user; $trigger.Delay = 'PT1M'; \
    $principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Highest; \
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Minutes 30); \
    Register-ScheduledTask -TaskPath '\\CHYSTO\\' -TaskName 'Watch' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null";

fn quiet(program: &str, args: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new(program).args(args).creation_flags(CREATE_NO_WINDOW).output()
}

pub fn exists() -> bool {
    quiet("schtasks.exe", &["/query", "/tn", TASK]).is_ok_and(|output| output.status.success())
}

/// Turns the watch at sign-in on for `exe`, or off.
pub fn set(on: bool, exe: &std::path::Path) -> Result<(), String> {
    let output = if on {
        Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", REGISTER])
            .env("CHYSTO_EXE", exe)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
    } else {
        if !exists() {
            return Ok(());
        }
        quiet("schtasks.exe", &["/delete", "/tn", TASK, "/f"])
    }
    .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

/// Removes the task while CHYSTO is being uninstalled. Without administrator
/// rights Windows asks for them for this one command.
pub fn remove_on_uninstall(elevated: bool) {
    if !exists() {
        return;
    }
    if elevated {
        let _ = set(false, std::path::Path::new(""));
        return;
    }
    use windows::core::HSTRING;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from("runas"),
            &HSTRING::from("schtasks.exe"),
            &HSTRING::from(format!("/delete /tn {TASK} /f")),
            windows::core::PCWSTR::null(),
            SW_HIDE,
        );
    }
}