//! CHYSTO's tasks in Task Scheduler, all under `\CHYSTO\`.
//!
//! The watch at sign-in: a task that starts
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
    task_exists(TASK)
}

fn task_exists(task: &str) -> bool {
    quiet("schtasks.exe", &["/query", "/tn", task]).is_ok_and(|output| output.status.success())
}

/// The weekly cleanup: `CHYSTO.exe clean --scheduled` on Sunday at noon, or
/// at the next start of the computer when it was off then. Not on battery.
const CLEANUP_TASK: &str = r"\CHYSTO\Cleanup";
const REGISTER_CLEANUP: &str = "$ErrorActionPreference = 'Stop'; \
    $user = \"$env:USERDOMAIN\\$env:USERNAME\"; \
    $action = New-ScheduledTaskAction -Execute $env:CHYSTO_EXE -Argument 'clean --scheduled'; \
    $trigger = New-ScheduledTaskTrigger -Weekly -DaysOfWeek Sunday -At 12:00; \
    $principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Highest; \
    $settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -ExecutionTimeLimit (New-TimeSpan -Hours 1); \
    Register-ScheduledTask -TaskPath '\\CHYSTO\\' -TaskName 'Cleanup' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null";

pub fn cleanup_exists() -> bool {
    task_exists(CLEANUP_TASK)
}

/// Turns the weekly cleanup for `exe` on, or off.
pub fn set_cleanup(on: bool, exe: &std::path::Path) -> Result<(), String> {
    register_or_delete(on, exe, REGISTER_CLEANUP, CLEANUP_TASK)
}

fn register_or_delete(on: bool, exe: &std::path::Path, register: &str, task: &str) -> Result<(), String> {
    let output = if on {
        Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", register])
            .env("CHYSTO_EXE", exe)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
    } else {
        if !task_exists(task) {
            return Ok(());
        }
        quiet("schtasks.exe", &["/delete", "/tn", task, "/f"])
    }
    .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

/// CHYSTO in the tray after sign-in: `CHYSTO.exe --tray`, with the rights it
/// needs to change Windows, so no prompt appears later. It stays running, so
/// the task has no time limit; and it draws a window, so it runs at normal
/// priority instead of the low one tasks get.
pub const TRAY_ARG: &str = "--tray";
const TRAY_TASK: &str = r"\CHYSTO\Tray";
const REGISTER_TRAY: &str = "$ErrorActionPreference = 'Stop'; \
    $user = \"$env:USERDOMAIN\\$env:USERNAME\"; \
    $action = New-ScheduledTaskAction -Execute $env:CHYSTO_EXE -Argument '--tray'; \
    $trigger = New-ScheduledTaskTrigger -AtLogOn -User $user; $trigger.Delay = 'PT15S'; \
    $principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Highest; \
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -Priority 5; \
    Register-ScheduledTask -TaskPath '\\CHYSTO\\' -TaskName 'Tray' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null";

pub fn tray_exists() -> bool {
    task_exists(TRAY_TASK)
}

/// Turns the start in the tray at sign-in on for `exe`, or off.
pub fn set_tray(on: bool, exe: &std::path::Path) -> Result<(), String> {
    register_or_delete(on, exe, REGISTER_TRAY, TRAY_TASK)
}

/// Turns the watch at sign-in on for `exe`, or off.
pub fn set(on: bool, exe: &std::path::Path) -> Result<(), String> {
    register_or_delete(on, exe, REGISTER, TASK)
}

/// Points the tasks that exist at `exe`, where CHYSTO has just been installed.
/// The copy they were made from is often a download that gets deleted.
pub fn move_to(exe: &std::path::Path) -> Result<(), String> {
    for (task, register) in [(TASK, REGISTER), (CLEANUP_TASK, REGISTER_CLEANUP), (TRAY_TASK, REGISTER_TRAY)] {
        if task_exists(task) {
            register_or_delete(true, exe, register, task)?;
        }
    }
    Ok(())
}

/// Removes the sign-in tasks and the guarded copy they run while CHYSTO is
/// being uninstalled. Both are changed only with administrator rights; without
/// them Windows asks once for this one command.
pub fn remove_on_uninstall(elevated: bool, guarded: Option<std::path::PathBuf>) {
    let tasks: Vec<&str> = [TASK, CLEANUP_TASK, TRAY_TASK].into_iter().filter(|task| task_exists(task)).collect();
    let guarded = guarded.filter(|exe| exe.exists());
    if tasks.is_empty() && guarded.is_none() {
        return;
    }
    if elevated {
        for task in tasks {
            let _ = quiet("schtasks.exe", &["/delete", "/tn", task, "/f"]);
        }
        if let Some(exe) = guarded {
            let _ = std::fs::remove_file(exe);
        }
        return;
    }
    use windows::core::HSTRING;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    // One prompt for rights: the tasks and the guarded copy go in one command.
    let mut steps: Vec<String> = tasks.iter().map(|task| format!("schtasks /delete /tn {task} /f")).collect();
    if let Some(exe) = guarded.as_ref().and_then(|exe| exe.to_str()).filter(|exe| !exe.contains('"')) {
        steps.push(format!("del /f /q \"{exe}\""));
    }
    let command = steps.join(" & ");
    unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from("runas"),
            &HSTRING::from("cmd.exe"),
            &HSTRING::from(format!("/c {command}")),
            windows::core::PCWSTR::null(),
            SW_HIDE,
        );
    }
}