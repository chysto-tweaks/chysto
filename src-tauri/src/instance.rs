//! One CHYSTO at a time in a Windows session.
//!
//! The copy that runs holds two named events: one shows its window, the other
//! asks it to quit. A second copy signals the first and closes, before Windows
//! would ask it for administrator rights. The first copy usually has those
//! rights and the second does not, so the events say explicitly who may signal
//! them; a window message would be stopped on the way up.

use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{CloseHandle, GetLastError, LocalFree, ERROR_ALREADY_EXISTS, HANDLE, HLOCAL, WAIT_OBJECT_0};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Threading::{
    CreateEventW, OpenEventW, SetEvent, WaitForMultipleObjects, EVENT_MODIFY_STATE, INFINITE, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

use crate::elevation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Open the window, or bring it to the front.
    Show,
    /// Close for good, unless something is being written.
    Quit,
}

/// An event, closed when dropped.
struct Event(HANDLE);

// SAFETY: a kernel handle may be used from any thread.
unsafe impl Send for Event {}

impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Claim {
    stop: Event,
    listener: JoinHandle<()>,
}

static CLAIM: Mutex<Option<Claim>> = Mutex::new(None);

/// The event's name in this Windows session. A trial copy has its own names,
/// so it can run next to the real one.
fn name(signal: Signal) -> HSTRING {
    let trial = if elevation::wants_trial() { ".Trial" } else { "" };
    HSTRING::from(format!(r"Local\CHYSTO.{signal:?}{trial}"))
}

/// Creates the event so that the person signed in may signal it from a copy
/// without administrator rights. `None` when another copy already holds it.
fn create(signal: Signal) -> Option<Event> {
    unsafe {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // Administrators: everything. The interactive user: signal and wait. Medium integrity is enough.
        let rules = w!("D:P(A;;GA;;;BA)(A;;GA;;;SY)(A;;0x100002;;;IU)S:(ML;;NW;;;ME)");
        ConvertStringSecurityDescriptorToSecurityDescriptorW(rules, SDDL_REVISION_1, &mut descriptor, None).ok()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let event = CreateEventW(Some(&attributes), false, false, &name(signal));
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        LocalFree(Some(HLOCAL(descriptor.0)));
        let event = Event(event.ok()?);
        (!taken).then_some(event)
    }
}

/// Makes this copy the one that runs, and listens. `false` when another copy is.
pub fn claim(on: impl Fn(Signal) + Send + 'static) -> bool {
    let Ok(mut held) = CLAIM.lock() else { return true };
    if held.is_some() {
        return true;
    }
    let (Some(show), Some(quit)) = (create(Signal::Show), create(Signal::Quit)) else { return false };
    let Ok(stop) = (unsafe { CreateEventW(None, true, false, None) }).map(Event) else { return true };
    // The claim keeps `stop` open until the thread has ended.
    let stopping = stop.0.0 as usize;
    let listener = std::thread::spawn(move || {
        // Moved in whole: both events live exactly as long as this thread.
        let events = (show, quit);
        let all = [events.0.0, events.1.0, HANDLE(stopping as *mut _)];
        loop {
            let woken = unsafe { WaitForMultipleObjects(&all, false, INFINITE) };
            match woken.0.wrapping_sub(WAIT_OBJECT_0.0) {
                0 => on(Signal::Show),
                1 => on(Signal::Quit),
                _ => return,
            }
        }
    });
    *held = Some(Claim { stop, listener });
    true
}

/// Steps aside before a new copy is started in place of this one. Otherwise
/// the new copy would find this one running and close.
pub fn release() {
    let Some(claim) = CLAIM.lock().ok().and_then(|mut held| held.take()) else { return };
    let _ = unsafe { SetEvent(claim.stop.0) };
    let _ = claim.listener.join();
}

/// Signals the copy that runs. `false` when there is none.
pub fn call(signal: Signal) -> bool {
    unsafe {
        let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, &name(signal)) else { return false };
        let event = Event(event);
        // The user has just started this copy, so it may hand the front over.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        SetEvent(event.0).is_ok()
    }
}

/// Whether a copy runs in this session, this one included.
pub fn running() -> bool {
    unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &name(Signal::Show)) }.map(Event).is_ok()
}

/// Asks the copy that runs to quit and waits for it. `false` when it is still there.
pub fn quit_other(patience: Duration) -> bool {
    if !call(Signal::Quit) {
        return true;
    }
    let until = Instant::now() + patience;
    while running() {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // The event goes with the process; its file is free a moment later.
    std::thread::sleep(Duration::from_millis(400));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    // One test, because the names belong to the whole session.
    #[test]
    fn the_running_copy_is_found_hears_its_signals_and_steps_aside() {
        assert!(!running() && !call(Signal::Show));
        assert!(quit_other(Duration::ZERO), "nobody to wait for");

        let (heard, signals) = mpsc::channel();
        assert!(claim(move |signal| heard.send(signal).unwrap()));
        assert!(running());
        assert!(create(Signal::Show).is_none(), "another copy finds the name taken");
        assert!(call(Signal::Show));
        assert_eq!(signals.recv_timeout(Duration::from_secs(5)), Ok(Signal::Show));
        assert!(!quit_other(Duration::from_millis(300)), "this one hears it but does not quit");
        assert_eq!(signals.recv_timeout(Duration::from_secs(5)), Ok(Signal::Quit));

        release();
        assert!(!running(), "a new copy can take over at once");
        assert!(claim(|_| {}), "and this one can come back if it did not");
        release();
    }
}
