//! CHYSTO in the notification area: the memory in use, programs that stopped
//! responding, and a way back to the window.
//!
//! The icon needs no window. When the window is closed its web view goes with
//! it, and what stays is this program alone.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chysto_engine::model::Usage;
use chysto_engine::processes::{self, ProcessId};
use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItem, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{include_image, AppHandle, Manager};

use crate::settings::{self, Lang};
use crate::Place;

const ID: &str = "chysto";
const ICON: Image<'_> = include_image!("icons/tray.png");
const ICON_WARN: Image<'_> = include_image!("icons/tray-warn.png");
const EVERY: Duration = Duration::from_secs(5);
/// Windows shows no more of a tooltip, in UTF-16 units.
const TOOLTIP: usize = 127;

/// Set while the icon is there. Read on the main thread, so it is not behind a lock.
static ON: AtomicBool = AtomicBool::new(false);

/// The icon and the lines of its menu that change.
#[derive(Clone)]
struct Parts {
    icon: TrayIcon,
    memory: MenuItem<tauri::Wry>,
    open: MenuItem<tauri::Wry>,
    processes: MenuItem<tauri::Wry>,
    hung: MenuItem<tauri::Wry>,
    cleanup: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
    /// Cleared to stop the thread that keeps the icon up to date.
    alive: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Tray(Mutex<Option<Parts>>);

pub fn on() -> bool {
    ON.load(Ordering::SeqCst)
}

struct Words {
    memory: &'static str,
    of: &'static str,
    gb: &'static str,
    most: &'static str,
    open: &'static str,
    processes: &'static str,
    hung: &'static str,
    cleanup: &'static str,
    quit: &'static str,
}

fn words(lang: Lang) -> Words {
    match lang {
        Lang::Uk => Words {
            memory: "Пам'ять",
            of: "з",
            gb: "ГБ",
            most: "Найбільше",
            open: "Відкрити CHYSTO",
            processes: "Процеси",
            hung: "Завислі",
            cleanup: "Очищення диска",
            quit: "Вийти",
        },
        Lang::En => Words {
            memory: "Memory",
            of: "of",
            gb: "GB",
            most: "Most",
            open: "Open CHYSTO",
            processes: "Processes",
            hung: "Not responding",
            cleanup: "Disk cleanup",
            quit: "Quit",
        },
    }
}

/// Puts the icon up, if it is not there yet.
pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let state = app.state::<Tray>();
    let Ok(mut held) = state.0.lock() else { return Ok(()) };
    if held.is_some() {
        return Ok(());
    }
    let words = words(settings::load().lang);
    let item = |id: &str, text: &str| MenuItemBuilder::with_id(id, text).build(app);
    let memory = MenuItemBuilder::with_id("tray-memory", words.memory).enabled(false).build(app)?;
    let open = item("tray-open", words.open)?;
    let processes = item("tray-processes", words.processes)?;
    let hung = MenuItemBuilder::with_id("tray-hung", format!("{}: 0", words.hung)).enabled(false).build(app)?;
    let cleanup = item("tray-cleanup", words.cleanup)?;
    let quit = item("tray-quit", words.quit)?;
    let menu = MenuBuilder::new(app)
        .item(&memory)
        .separator()
        .items(&[&open, &processes, &hung, &cleanup])
        .separator()
        .item(&quit)
        .build()?;
    // The menu's events are heard in `lib.rs`: a listener given here would
    // stay behind when the icon is taken down and answer twice the next time.
    let icon = TrayIconBuilder::with_id(ID)
        .icon(ICON)
        .tooltip("CHYSTO")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|icon, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                crate::open_window(icon.app_handle(), None);
            }
        })
        .build(app)?;
    let parts = Parts { icon, memory, open, processes, hung, cleanup, quit, alive: Arc::new(AtomicBool::new(true)) };
    *held = Some(parts.clone());
    ON.store(true, Ordering::SeqCst);
    std::thread::spawn(move || keep(&parts));
    Ok(())
}

/// Takes the icon down. The window, if open, stays.
pub fn stop(app: &AppHandle) {
    ON.store(false, Ordering::SeqCst);
    let parts = app.state::<Tray>().0.lock().ok().and_then(|mut held| held.take());
    if let Some(parts) = parts {
        parts.alive.store(false, Ordering::SeqCst);
        app.remove_tray_by_id(ID);
    }
}

/// Gives the menu the window's language.
pub fn speak(app: &AppHandle, lang: Lang) {
    // The parts are copied out: changing a menu waits for the main thread,
    // which must never wait for this lock.
    let parts = app.state::<Tray>().0.lock().ok().and_then(|held| held.clone());
    let Some(parts) = parts else { return };
    let words = words(lang);
    for (item, text) in
        [(&parts.open, words.open), (&parts.processes, words.processes), (&parts.cleanup, words.cleanup), (&parts.quit, words.quit)]
    {
        let _ = item.set_text(text);
    }
}

/// What a line of the menu asks for. `None` for a line that is not this menu's.
pub fn chosen(id: &str) -> Option<Choice> {
    Some(match id {
        "tray-open" => Choice::Open(None),
        "tray-processes" => Choice::Open(Some(Place::Processes)),
        "tray-hung" => Choice::Open(Some(Place::Hung)),
        "tray-cleanup" => Choice::Open(Some(Place::Tools)),
        "tray-quit" => Choice::Quit,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Open(Option<Place>),
    Quit,
}

/// Keeps the icon up to date until it is taken down.
fn keep(parts: &Parts) {
    let mut alarm = Alarm::default();
    let mut silent = HashSet::new();
    let mut shown = (String::new(), String::new(), String::new(), false);
    let mut seconds = 0;
    let exe = std::env::current_exe().ok();
    let mut missing = 0;
    while parts.alive.load(Ordering::SeqCst) {
        // The MSI removes CHYSTO while it runs; an icon of a removed program must
        // not stay behind. During an upgrade the file is gone only for a moment.
        missing = if exe.as_ref().is_some_and(|exe| !exe.exists()) { missing + 1 } else { 0 };
        let app = parts.icon.app_handle();
        if missing >= 2 && app.get_webview_window("main").is_none() && !crate::busy(app) {
            app.exit(0);
            return;
        }
        let words = words(settings::load().lang);
        let hung = hung(&mut silent);
        if let Some(usage) = chysto_engine::windows::usage() {
            let high = alarm.step(seconds, share(&usage));
            let memory = memory(&words, &usage);
            // Names are looked up only when they are shown.
            let largest = if high { processes::largest(3).unwrap_or_default() } else { Vec::new() };
            let tooltip = tooltip(&words, &memory, hung, &largest);
            if shown.0 != tooltip {
                let _ = parts.icon.set_tooltip(Some(&tooltip));
            }
            if shown.1 != memory {
                let _ = parts.memory.set_text(&memory);
            }
            let count = format!("{}: {hung}", words.hung);
            if shown.2 != count {
                let _ = parts.hung.set_text(&count);
                let _ = parts.hung.set_enabled(hung > 0);
            }
            if shown.3 != high {
                let _ = parts.icon.set_icon(Some(if high { ICON_WARN } else { ICON }));
            }
            shown = (tooltip, memory, count, high);
        }
        // In short steps, so that taking the icon down does not leave the thread behind for long.
        for _ in 0..EVERY.as_millis() / 250 {
            if !parts.alive.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        seconds += EVERY.as_secs();
    }
}

fn hung(before: &mut HashSet<ProcessId>) -> usize {
    let silent = processes::silent().unwrap_or_default();
    let hung = silent.intersection(before).count();
    *before = silent;
    hung
}

fn share(usage: &Usage) -> f64 {
    if usage.ram_total_mb == 0 { 0.0 } else { usage.ram_mb as f64 / usage.ram_total_mb as f64 }
}

fn memory(words: &Words, usage: &Usage) -> String {
    let gb = |mb: u64| mb as f64 / 1024.0;
    format!(
        "{} {:.1} {} {:.1} {} ({:.0}%)",
        words.memory,
        gb(usage.ram_mb),
        words.of,
        gb(usage.ram_total_mb),
        words.gb,
        share(usage) * 100.0
    )
}

fn tooltip(words: &Words, memory: &str, hung: usize, largest: &[(String, u64)]) -> String {
    let mut text = memory.to_string();
    if hung > 0 {
        text += &format!("\n{}: {hung}", words.hung);
    }
    if !largest.is_empty() {
        let names: Vec<String> =
            largest.iter().map(|(name, ram)| format!("{} {:.1}", clip(name, 20), *ram as f64 / (1u64 << 30) as f64)).collect();
        text += &format!("\n{}: {}", words.most, names.join(", "));
    }
    clip(&text, TOOLTIP)
}

/// Cuts a text to so many UTF-16 units, with an ellipsis where it was cut.
fn clip(text: &str, units: usize) -> String {
    if text.encode_utf16().count() <= units {
        return text.to_string();
    }
    let mut used = 1;
    let mut out: String = text
        .chars()
        .take_while(|c| {
            used += c.len_utf16();
            used <= units
        })
        .collect();
    out.truncate(out.trim_end().len());
    out + "…"
}

/// Memory is short when more than 90% is in use for a minute, and until it is
/// back under 85%, so the icon does not flicker around one number.
#[derive(Debug, Default)]
struct Alarm {
    high_since: Option<u64>,
    on: bool,
}

impl Alarm {
    fn step(&mut self, seconds: u64, share: f64) -> bool {
        if self.on {
            self.on = share >= 0.85;
            self.high_since = None;
        } else if share > 0.90 {
            let since = *self.high_since.get_or_insert(seconds);
            self.on = seconds - since >= 60;
        } else {
            self.high_since = None;
        }
        self.on
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_warns_after_a_full_minute_and_calms_down_with_a_margin() {
        let mut alarm = Alarm::default();
        assert!(!alarm.step(0, 0.95));
        assert!(!alarm.step(55, 0.95));
        assert!(alarm.step(60, 0.91));
        assert!(alarm.step(65, 0.87), "still close to the edge");
        assert!(!alarm.step(70, 0.84));
        assert!(!alarm.step(75, 0.95));
        assert!(!alarm.step(130, 0.89), "a dip starts the minute again");
        assert!(!alarm.step(140, 0.95));
        assert!(!alarm.step(195, 0.95));
        assert!(alarm.step(200, 0.95));
    }

    #[test]
    fn a_tooltip_fits_what_windows_shows() {
        let usage = Usage { processes: 200, ram_mb: 15_200, disk_mb: 0, ram_total_mb: 16_384, disk_total_mb: 0 };
        let uk = words(Lang::Uk);
        let line = memory(&uk, &usage);
        assert_eq!(line, "Пам'ять 14.8 з 16.0 ГБ (93%)");
        assert_eq!(tooltip(&uk, &line, 0, &[]), line);
        let largest = [("Google Chrome".into(), 3 << 30), ("A program with a very long name".into(), 1 << 30), ("Cursor".into(), 1 << 29)];
        assert_eq!(
            tooltip(&words(Lang::En), "Memory", 2, &largest),
            "Memory\nNot responding: 2\nMost: Google Chrome 3.0, A program with a ve… 1.0, Cursor 0.5"
        );
        let long = tooltip(&uk, &"🙂".repeat(100), 0, &[]);
        assert!(long.encode_utf16().count() <= TOOLTIP && long.ends_with('…'));
    }

    #[test]
    fn every_line_of_the_menu_leads_somewhere() {
        assert_eq!(chosen("tray-open"), Some(Choice::Open(None)));
        assert_eq!(chosen("tray-hung"), Some(Choice::Open(Some(Place::Hung))));
        assert_eq!(chosen("tray-quit"), Some(Choice::Quit));
        assert_eq!(chosen("something-else"), None);
    }
}
