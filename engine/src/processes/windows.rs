//! The Windows calls behind the list of processes.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_MORE_DATA, FILETIME, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_OBJECT_0,
};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::RestartManager::{
    RmEndSession, RmForceShutdown, RmGetList, RmRegisterResources, RmRestart, RmShutdown, RmStartSession, CCH_RM_SESSION_KEY,
    RM_PROCESS_INFO, RM_UNIQUE_PROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetProcessTimes, GetSystemTimes, IsProcessCritical, OpenProcess, QueryFullProcessImageNameW,
    TerminateProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, GetClassNameW, GetIconInfo, GetShellWindow, GetWindowThreadProcessId, IsHungAppWindow,
    IsWindowVisible, PostMessageW, PrivateExtractIconsW, HICON, ICONINFO, WM_CLOSE,
};

use super::{base64, Ended, Facts, Holder, Kind, Left, Look, ProcessId, Processes, Raw, Reason, Watcher};
use crate::app::StartupView;
use crate::Error;

/// How long a program asked to close gets before it counts as still running.
const PATIENCE: Duration = Duration::from_secs(3);
/// Between 1601, where Windows starts counting, and 1970, in units of 100 ns.
const EPOCH: u64 = 116_444_736_000_000_000;
const ICON: usize = 32;

/// A handle that closes itself.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by this module and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

fn open(pid: u32, access: u32) -> Option<Handle> {
    // SAFETY: no pointers are passed; a failure is a null handle.
    let handle = unsafe { OpenProcess(access, 0, pid) };
    (!handle.is_null()).then_some(Handle(handle))
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn narrow(text: &[u16]) -> String {
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// A Windows time as milliseconds since the Unix epoch.
fn unix_ms(time: FILETIME) -> u64 {
    ticks(time).saturating_sub(EPOCH) / 10_000
}

/// When the process started and the processor time it has used.
fn times(process: &Handle) -> Option<(FILETIME, u64)> {
    // SAFETY: a FILETIME is two integers, valid when zeroed; the call fills the four it is given.
    unsafe {
        let (mut start, mut end, mut kernel, mut user) = std::mem::zeroed();
        (GetProcessTimes(process.0, &mut start, &mut end, &mut kernel, &mut user) != 0)
            .then(|| (start, ticks(kernel) + ticks(user)))
    }
}

fn path_of(process: &Handle) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = buffer.len() as u32;
    // SAFETY: `size` holds the length of the buffer.
    let read = unsafe { QueryFullProcessImageNameW(process.0, 0, buffer.as_mut_ptr(), &mut size) } != 0;
    read.then(|| String::from_utf16_lossy(&buffer[..size as usize]))
}

/// Memory only this process uses; older Windows reports the shared part with it.
fn ram_of(process: &Handle) -> u64 {
    // SAFETY: both structs are plain integers, valid when zeroed, and `cb` says which one is passed.
    unsafe {
        let mut memory: PROCESS_MEMORY_COUNTERS_EX2 = std::mem::zeroed();
        memory.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        if K32GetProcessMemoryInfo(process.0, (&raw mut memory).cast(), memory.cb) != 0 {
            return memory.PrivateWorkingSetSize as u64;
        }
        let mut memory: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        memory.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if K32GetProcessMemoryInfo(process.0, &mut memory, memory.cb) != 0 {
            return memory.WorkingSetSize as u64;
        }
    }
    0
}

fn session_of(pid: u32) -> u32 {
    let mut session = 0;
    // SAFETY: the function writes one u32. A process it cannot read counts as a service.
    unsafe { ProcessIdToSessionId(pid, &mut session) };
    session
}

/// Which processes have windows.
#[derive(Default)]
struct Windows {
    any: HashSet<u32>,
    visible: HashSet<u32>,
    silent: HashSet<u32>,
    /// Windows on screen by process, to ask them to close.
    on_screen: Vec<(u32, usize)>,
}

unsafe extern "system" fn see(window: HWND, found: LPARAM) -> i32 {
    // SAFETY: `found` is the `Windows` that `windows()` passes and waits on.
    let found = unsafe { &mut *(found as *mut Windows) };
    let mut pid = 0;
    // SAFETY: `window` comes from EnumWindows; each call only reads it.
    unsafe {
        GetWindowThreadProcessId(window, &mut pid);
        found.any.insert(pid);
        if IsWindowVisible(window) == 0 {
            // Hidden helper windows never answer, in healthy programs too.
            return 1;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), size_of::<u32>() as u32);
        if cloaked != 0 {
            // A Store app Windows has put to sleep.
            return 1;
        }
        found.visible.insert(pid);
        found.on_screen.push((pid, window as usize));
        if IsHungAppWindow(window) != 0 {
            let mut class = [0u16; 16];
            GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
            // The faded copy Windows draws over a hung window belongs to Windows.
            if narrow(&class) != "Ghost" {
                found.silent.insert(pid);
            }
        }
    }
    1
}

fn windows() -> Windows {
    let mut found = Windows::default();
    // SAFETY: the callback gets the pointer only while this call runs.
    unsafe { EnumWindows(Some(see), &raw mut found as LPARAM) };
    found
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Reads everything that is running. Changes nothing.
fn read() -> Result<Look, Error> {
    // SAFETY: no pointers are passed.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error().into());
    }
    let snapshot = Handle(snapshot);
    let windows = windows();
    let mut processes = Vec::with_capacity(512);
    // SAFETY: plain integers and an array, valid when zeroed.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    // SAFETY: `entry` is valid and says its size.
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while more {
        let pid = entry.th32ProcessID;
        // Process 0 is the processor's idle time, not a process.
        if pid != 0 {
            let mut process = Raw {
                pid,
                parent: entry.th32ParentProcessID,
                name: narrow(&entry.szExeFile),
                session: session_of(pid),
                window: windows.any.contains(&pid),
                visible: windows.visible.contains(&pid),
                silent: windows.silent.contains(&pid),
                ..Raw::default()
            };
            if let Some(handle) = open(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
                process.path = path_of(&handle);
                process.ram = ram_of(&handle);
                if let Some((started, cpu)) = times(&handle) {
                    process.started = unix_ms(started);
                    process.cpu = cpu;
                }
                let mut critical = 0;
                // SAFETY: the function writes one BOOL. What cannot be read counts as critical.
                process.critical = unsafe { IsProcessCritical(handle.0, &mut critical) } == 0 || critical != 0;
            }
            processes.push(process);
        }
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    // SAFETY: the call fills the three FILETIMEs it is given.
    let (idle, kernel, user) = unsafe {
        let (mut idle, mut kernel, mut user) = std::mem::zeroed();
        GetSystemTimes(&mut idle, &mut kernel, &mut user);
        (ticks(idle), ticks(kernel), ticks(user))
    };
    // SAFETY: takes nothing and cannot fail.
    let own = unsafe { GetCurrentProcessId() };
    Ok(Look {
        at: now_ms(),
        own,
        session: session_of(own),
        windows: std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string()),
        // Kernel time includes the idle time.
        cpu_all: kernel + user,
        cpu_busy: (kernel + user).saturating_sub(idle),
        processes,
    })
}

/// Everything running now, by program, compared with the look before.
pub fn look(watcher: &mut Watcher, startup: &[StartupView]) -> Result<Processes, Error> {
    Ok(watcher.sort(&read()?, facts, startup))
}

/// The programs with a window on screen that does not answer right now. One
/// look is not enough to call them hung; the caller compares two.
pub fn silent() -> Result<HashSet<ProcessId>, Error> {
    // Asking the windows is cheap, and almost always the answer is nobody.
    if windows().silent.is_empty() {
        return Ok(HashSet::new());
    }
    let look = read()?;
    let kinds = look.kinds();
    Ok(look.processes.iter().filter(|p| p.silent && kinds[&p.pid] == Kind::App).map(Raw::id).collect())
}

/// The programs that use the most memory, with the bytes they use.
pub fn largest(count: usize) -> Result<Vec<(String, u64)>, Error> {
    let found = look(&mut Watcher::default(), &[])?;
    Ok(found.groups.into_iter().filter(|g| g.kind == Kind::App).take(count).map(|g| (g.name, g.ram)).collect())
}

/// The name and the publisher a program file states, remembered by path.
fn facts(path: &str) -> Facts {
    static KNOWN: OnceLock<Mutex<HashMap<String, Facts>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Mutex::default);
    if let Some(facts) = known.lock().ok().and_then(|known| known.get(path).cloned()) {
        return facts;
    }
    let facts = read_facts(path).unwrap_or_default();
    if let Ok(mut known) = known.lock() {
        known.insert(path.to_string(), facts.clone());
    }
    facts
}

fn read_facts(path: &str) -> Option<Facts> {
    let file = wide(path);
    // SAFETY: the buffer has the size Windows asked for. The pointers VerQueryValueW
    // returns lead into it; what is read through them ends with the buffer at the latest.
    unsafe {
        let size = GetFileVersionInfoSizeW(file.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        // Whole 32-bit words, because the values inside are aligned to them.
        let mut block = vec![0u32; (size as usize).div_ceil(4)];
        if GetFileVersionInfoW(file.as_ptr(), 0, size, block.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let end = block.as_ptr() as usize + size as usize;
        let find = |key: &str| {
            let (mut value, mut length) = (std::ptr::null_mut::<c_void>(), 0u32);
            let found = VerQueryValueW(block.as_ptr().cast(), wide(key).as_ptr(), &mut value, &mut length) != 0;
            // The length is what the file claims, and a broken file claims anything.
            let room = end.saturating_sub(value as usize) / 2;
            (found && !value.is_null())
                .then(|| std::slice::from_raw_parts(value.cast::<u16>(), (length as usize).min(room)))
        };
        let [language, page, ..] = find(r"\VarFileInfo\Translation")? else { return None };
        let text = |name: &str| {
            let text = narrow(find(&format!(r"\StringFileInfo\{language:04x}{page:04x}\{name}"))?);
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_string())
        };
        Some(Facts { name: text("FileDescription"), publisher: text("CompanyName") })
    }
}

/// Asks programs to close, or with `force` ends them at once. What Windows
/// needs is refused here, whatever the caller says.
pub fn end(asked: &[ProcessId], force: bool) -> Result<Ended, Error> {
    let look = read()?;
    let (allowed, mut left) = look.allowed(asked);

    // The handles are opened before anything is asked, so an id cannot change hands meanwhile.
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | if force { PROCESS_TERMINATE } else { 0 };
    let mut waiting = Vec::new();
    for process in &allowed {
        let still = |reason| Left { id: process.id(), name: process.name.clone(), reason };
        match open(process.pid, access) {
            Some(handle) => {
                if times(&handle).is_some_and(|(started, _)| unix_ms(started) == process.started) {
                    waiting.push((handle, still(Reason::Running)));
                }
            }
            // It ended in between, or Windows keeps it from us.
            None if open(process.pid, PROCESS_QUERY_LIMITED_INFORMATION).is_some() => left.push(still(Reason::Denied)),
            None => {}
        }
    }

    let mut asked_any = force;
    if force {
        waiting.retain(|(handle, still)| {
            // SAFETY: the handle was opened for ending this very process.
            let done = unsafe { TerminateProcess(handle.0, 1) } != 0 || ended(handle, Duration::ZERO);
            if !done {
                left.push(Left { reason: Reason::Denied, ..still.clone() });
            }
            done
        });
    } else {
        let pids: HashSet<u32> = waiting.iter().map(|(_, still)| still.id.pid).collect();
        for (_, window) in windows().on_screen.iter().filter(|(pid, _)| pids.contains(pid)) {
            // SAFETY: posting to a window that is gone fails and does nothing.
            asked_any |= unsafe { PostMessageW(*window as HWND, WM_CLOSE, 0, 0) } != 0;
        }
    }

    // One deadline for all of them.
    let until = Instant::now() + if asked_any { PATIENCE } else { Duration::ZERO };
    left.extend(
        waiting
            .into_iter()
            .filter(|(handle, _)| !ended(handle, until.saturating_duration_since(Instant::now())))
            .map(|(_, still)| still),
    );
    // What was gone already counts as ended too.
    Ok(Ended { ended: asked.len() - left.len(), left })
}

fn ended(process: &Handle, patience: Duration) -> bool {
    // SAFETY: the handle allows waiting.
    unsafe { WaitForSingleObject(process.0, patience.as_millis() as u32) == WAIT_OBJECT_0 }
}

/// A Restart Manager session that ends itself.
struct Restarts(u32);

impl Restarts {
    fn start() -> Result<Self, Error> {
        let mut session = 0;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        // SAFETY: the key buffer has the length the function documents.
        done(unsafe { RmStartSession(&mut session, 0, key.as_mut_ptr()) })?;
        Ok(Restarts(session))
    }
}

impl Drop for Restarts {
    fn drop(&mut self) {
        // SAFETY: the session was started by `start` and is ended once.
        unsafe { RmEndSession(self.0) };
    }
}

fn done(code: u32) -> Result<(), Error> {
    if code == 0 {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(code as i32).into())
    }
}

/// The programs that have a file open. Reads only.
pub fn holders(path: &Path) -> Result<Vec<Holder>, Error> {
    let session = Restarts::start()?;
    let file = wide(&path.display().to_string());
    // SAFETY: one file name is passed and the count says so.
    done(unsafe { RmRegisterResources(session.0, 1, &file.as_ptr(), 0, std::ptr::null(), 0, std::ptr::null()) })?;
    let mut list: Vec<RM_PROCESS_INFO> = Vec::new();
    // Programs may open the file between the two calls, so the list may have to grow again.
    for _ in 0..5 {
        let (mut needed, mut count, mut reasons) = (0u32, list.len() as u32, 0u32);
        // SAFETY: `count` is the length of the list the pointer leads to.
        let code = unsafe { RmGetList(session.0, &mut needed, &mut count, list.as_mut_ptr(), &mut reasons) };
        if code == ERROR_MORE_DATA {
            list = vec![RM_PROCESS_INFO::default(); needed as usize + 4];
            continue;
        }
        done(code)?;
        list.truncate(count as usize);
        break;
    }
    let look = read()?;
    let kinds = look.kinds();
    Ok(list
        .iter()
        .filter_map(|info| {
            let started = unix_ms(info.Process.ProcessStartTime);
            let process = look.processes.iter().find(|p| p.pid == info.Process.dwProcessId && p.started == started)?;
            let name = narrow(&info.strAppName);
            Some(Holder {
                id: process.id(),
                name: if name.trim().is_empty() { process.name.clone() } else { name },
                kind: kinds[&process.pid],
            })
        })
        .collect())
}

/// The process that draws the taskbar.
fn shell() -> Option<u32> {
    let mut pid = 0;
    // SAFETY: a null window gives thread 0 and leaves `pid` alone.
    unsafe { GetWindowThreadProcessId(GetShellWindow(), &mut pid) };
    (pid != 0).then_some(pid)
}

/// Closes Explorer and opens it again through the Restart Manager, the way
/// installers do. `Ok(false)` when there is no taskbar to restart.
pub fn restart_explorer() -> Result<bool, Error> {
    let Some(pid) = shell() else { return Ok(false) };
    let started = open(pid, PROCESS_QUERY_LIMITED_INFORMATION).as_ref().and_then(times);
    let Some((started, _)) = started else { return Ok(false) };
    let session = Restarts::start()?;
    let explorer = RM_UNIQUE_PROCESS { dwProcessId: pid, ProcessStartTime: started };
    // SAFETY: one process is passed and the count says so.
    done(unsafe { RmRegisterResources(session.0, 0, std::ptr::null(), 1, &explorer, 0, std::ptr::null()) })?;
    // SAFETY: no callback is passed.
    let closed = unsafe { RmShutdown(session.0, RmForceShutdown as u32, None) };
    // Whatever became of closing it, the user must not be left without a taskbar.
    // SAFETY: as above.
    let opened = unsafe { RmRestart(session.0, 0, None) };
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until {
        if shell().is_some_and(|now| now != pid || closed != 0) {
            return done(closed).map(|()| true);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if shell().is_none() {
        let explorer = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string()) + r"\explorer.exe";
        std::process::Command::new(explorer).spawn()?;
        return Ok(true);
    }
    done(closed)?;
    done(opened)?;
    Ok(true)
}

/// A program file's own icon as a `data:` address, or `None` when it has none.
pub fn icon(path: &str) -> Option<String> {
    let file = wide(path);
    let mut icon: HICON = std::ptr::null_mut();
    // SAFETY: room for one icon is passed and the count says so.
    let found = unsafe {
        PrivateExtractIconsW(file.as_ptr(), 0, ICON as i32, ICON as i32, &mut icon, std::ptr::null_mut(), 1, 0)
    };
    if found == 0 || found == u32::MAX || icon.is_null() {
        return None;
    }
    let picture = pixels(icon);
    // SAFETY: the icon was made for us by the call above.
    unsafe { DestroyIcon(icon) };
    Some(format!("data:image/x-icon;base64,{}", base64(&ico(&picture?))))
}

/// The icon as 32-bit pixels, bottom row first, as an .ico file keeps them.
fn pixels(icon: HICON) -> Option<Vec<u8>> {
    // SAFETY: the struct is plain integers and pointers, valid when zeroed; the
    // two bitmaps GetIconInfo hands over are deleted below.
    unsafe {
        let mut info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(icon, &mut info) == 0 {
            return None;
        }
        let color = bitmap(info.hbmColor);
        let mask = bitmap(info.hbmMask);
        DeleteObject(info.hbmColor);
        DeleteObject(info.hbmMask);
        let mut color = color?;
        // An old icon has no transparency of its own: the mask is white where nothing is drawn.
        if color.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
            let mask = mask?;
            for (pixel, mask) in color.as_chunks_mut::<4>().0.iter_mut().zip(mask.as_chunks::<4>().0) {
                pixel[3] = if mask[0] == 0 { 255 } else { 0 };
            }
        }
        Some(color)
    }
}

fn bitmap(bitmap: HBITMAP) -> Option<Vec<u8>> {
    if bitmap.is_null() {
        return None;
    }
    let mut out = vec![0u8; ICON * ICON * 4];
    // SAFETY: the header describes exactly the buffer that is passed.
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ICON as i32,
            biHeight: ICON as i32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let screen = GetDC(std::ptr::null_mut());
        let rows = GetDIBits(screen, bitmap, 0, ICON as u32, out.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
        ReleaseDC(std::ptr::null_mut(), screen);
        (rows as usize == ICON).then_some(out)
    }
}

/// Wraps pixels in the smallest .ico file: one 32-bit picture and an empty mask.
fn ico(pixels: &[u8]) -> Vec<u8> {
    let mask = ICON * ICON / 8;
    let size = 40 + pixels.len() + mask;
    let mut out = Vec::with_capacity(22 + size);
    for word in [0u16, 1, 1] {
        out.extend(word.to_le_bytes());
    }
    out.extend([ICON as u8, ICON as u8, 0, 0]);
    for word in [1u16, 32] {
        out.extend(word.to_le_bytes());
    }
    for long in [size as u32, 22, 40, ICON as u32, 2 * ICON as u32] {
        out.extend(long.to_le_bytes());
    }
    for word in [1u16, 32] {
        out.extend(word.to_le_bytes());
    }
    out.extend([0u8; 24]);
    out.extend(pixels);
    out.resize(22 + size, 0);
    out
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    /// On the real system, but the only process it ends is the one it has started.
    #[test]
    fn a_process_started_here_is_ended_and_this_one_is_refused() {
        let mut child = Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
        let seen = read().unwrap();
        let id = |pid| seen.processes.iter().find(|p| p.pid == pid).expect("it runs").id();
        let (own, started) = (id(std::process::id()), id(child.id()));

        let asked = end(&[started], false).unwrap();
        assert_eq!((asked.ended, asked.left[0].reason), (0, Reason::Running), "it has no window to ask");
        let earlier = ProcessId { started: started.started - 1, ..started };
        assert_eq!(end(&[earlier], true).unwrap().left, vec![], "an earlier process with this id is long gone");
        assert!(child.try_wait().unwrap().is_none(), "and the one that has the id now is left alone");

        let forced = end(&[own, started], true).unwrap();
        assert_eq!((forced.ended, forced.left.len()), (1, 1));
        assert_eq!((forced.left[0].id, forced.left[0].reason), (own, Reason::Protected));
        assert_eq!(child.wait().unwrap().code(), Some(1));
    }

    #[test]
    fn a_program_file_says_its_name_and_shows_its_picture() {
        let windows = std::env::var("SystemRoot").unwrap();
        let explorer = format!(r"{windows}\explorer.exe");
        let facts = read_facts(&explorer).expect("Explorer has a version");
        assert_eq!(facts.publisher.as_deref(), Some("Microsoft Corporation"));
        assert!(facts.name.is_some_and(|name| !name.contains('\0')));
        assert!(icon(&explorer).is_some_and(|picture| picture.starts_with("data:image/x-icon;base64,AAABAAEAICA")));

        // A text file has neither, and a missing one is no reason to fail.
        assert_eq!(read_facts(&format!(r"{windows}\win.ini")), None);
        assert_eq!((read_facts(r"C:\no\such.exe"), icon(r"C:\no\such.exe")), (None, None));
    }

    #[test]
    fn who_has_a_file_open_is_found() {
        let path = std::env::temp_dir().join(format!("chysto-held-{}.txt", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        let held = holders(&path).unwrap();
        assert_eq!(held.iter().map(|holder| holder.id.pid).collect::<Vec<_>>(), [std::process::id()]);
        assert_eq!(held[0].kind, Kind::System, "CHYSTO does not offer to end itself");
        drop(file);
        assert_eq!(holders(&path).unwrap(), vec![]);
        std::fs::remove_file(&path).unwrap();
    }
}
