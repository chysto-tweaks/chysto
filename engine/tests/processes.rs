//! The rules for the list of processes, on made-up looks at a computer. The
//! cases come from a real one: what a naive rule called hung or dead there.

use chysto_engine::app::StartupView;
use chysto_engine::model::{Hive, StartupItem, StartupList};
use chysto_engine::processes::{base64, starts, Facts, Group, Kind, Look, ProcessId, Processes, Raw, Reason, Watcher};

const START: u64 = 1_800_000_000_000;
const HOUR: u64 = 3_600_000;
/// All cores together do 100 of these units each millisecond in these tests.
const CORES: u64 = 100;

fn process(pid: u32, parent: u32, path: &str) -> Raw {
    Raw {
        pid,
        parent,
        name: path.rsplit('\\').next().unwrap().to_string(),
        path: Some(path.to_string()),
        session: 1,
        started: START - 5 * HOUR + u64::from(pid),
        ram: 10 << 20,
        ..Raw::default()
    }
}

fn look(at: u64, processes: Vec<Raw>) -> Look {
    Look {
        at: START + at,
        own: 900,
        session: 1,
        windows: r"C:\Windows".into(),
        cpu_all: (START + at) * CORES,
        cpu_busy: at * CORES / 4,
        processes,
    }
}

fn sort(watcher: &mut Watcher, look: &Look) -> Processes {
    watcher.sort(look, |_| Facts::default(), &[])
}

fn group<'a>(processes: &'a Processes, exe: &str) -> &'a Group {
    processes.groups.iter().find(|g| g.exe == exe).unwrap_or_else(|| panic!("{exe} is listed"))
}

/// Watches the same processes for longer than it takes to call one left over.
fn watched(processes: impl Fn(u64) -> Vec<Raw>) -> Processes {
    let mut watcher = Watcher::default();
    for at in (0..=70_000).step_by(2000) {
        sort(&mut watcher, &look(at, processes(at)));
    }
    sort(&mut watcher, &look(72_000, processes(72_000)))
}

#[test]
fn parts_of_windows_cannot_be_ended_and_a_name_alone_protects_nothing() {
    let mut service = process(10, 4, r"C:\Program Files\Updater\service.exe");
    service.session = 0;
    let mut critical = process(11, 4, r"C:\Tools\critical.exe");
    critical.critical = true;
    let mut unread = process(12, 4, r"C:\x\unread.exe");
    unread.path = None;
    let list = look(
        0,
        vec![
            service,
            critical,
            unread,
            process(13, 4, r"C:\Windows\System32\dwm.exe"),
            process(14, 4, r"C:\WINDOWS\system32\WinLogon.exe"),
            process(15, 4, r"C:\Windows\explorer.exe"),
            process(16, 4, r"C:\Users\me\AppData\svchost.exe"),
            process(17, 4, r"C:\WindowsTools\dwm.exe"),
            process(18, 4, r"C:\Windows\System32\cmd.exe"),
            process(900, 4, r"C:\Users\me\AppData\Local\Programs\Chysto\CHYSTO.exe"),
            process(901, 900, r"C:\Program Files (x86)\Microsoft\EdgeWebView\msedgewebview2.exe"),
            process(902, 901, r"C:\Program Files (x86)\Microsoft\EdgeWebView\msedgewebview2.exe"),
            process(903, 900, r"C:\Program Files\Google\Chrome\chrome.exe"),
            process(904, 18, r"C:\Program Files (x86)\Microsoft\EdgeWebView\msedgewebview2.exe"),
        ],
    );
    let kinds = list.kinds();
    for (pid, kind) in [
        (10, Kind::System),
        (11, Kind::System),
        (12, Kind::System),
        (13, Kind::System),
        (14, Kind::System),
        (15, Kind::Explorer),
        (16, Kind::App),
        (17, Kind::App),
        (18, Kind::App),
        (900, Kind::System),
        (901, Kind::System),
        (902, Kind::System),
        // The browser opened from CHYSTO, and another program's web view.
        (903, Kind::App),
        (904, Kind::App),
    ] {
        assert_eq!(kinds[&pid], kind, "process {pid}");
    }
}

#[test]
fn only_the_very_process_that_was_named_is_ended() {
    let chrome = process(20, 4, r"C:\Chrome\chrome.exe");
    let explorer = process(21, 4, r"C:\Windows\explorer.exe");
    let mut timeless = process(22, 4, r"C:\Tools\tool.exe");
    timeless.started = 0;
    let list = look(0, vec![chrome.clone(), explorer.clone(), timeless.clone()]);

    let (allowed, refused) = list.allowed(&[chrome.id(), explorer.id(), timeless.id()]);
    assert_eq!(allowed, vec![&chrome]);
    assert_eq!(refused.iter().map(|l| (l.id.pid, l.reason)).collect::<Vec<_>>(), vec![(21, Reason::Protected), (22, Reason::Protected)]);

    // The same id with another start time is another program by now.
    let (allowed, refused) = list.allowed(&[ProcessId { pid: 20, started: chrome.started - 1 }]);
    assert!(allowed.is_empty() && refused.is_empty());
}

#[test]
fn a_program_is_one_line_with_all_its_processes() {
    let mut main = process(30, 4, r"C:\Chrome\chrome.exe");
    main.visible = true;
    main.ram = 100 << 20;
    let mut tab = process(31, 30, r"C:\CHROME\chrome.exe");
    tab.ram = 300 << 20;
    let other = process(32, 4, r"D:\Portable\chrome.exe");
    let sorted = sort(&mut Watcher::default(), &look(0, vec![main, tab, other]));

    assert_eq!((sorted.count, sorted.groups.len()), (3, 2));
    let chrome = &sorted.groups[0];
    assert_eq!((chrome.ram, chrome.windowed), (400 << 20, true));
    assert_eq!(chrome.processes.iter().map(|p| p.id.pid).collect::<Vec<_>>(), vec![31, 30]);
    assert_eq!(chrome.name, "chrome.exe", "a file that says nothing goes by its file name");
}

#[test]
fn load_is_the_share_of_the_whole_processor_between_two_looks() {
    let at = |at: u64, cpu: u64| {
        let mut busy = process(40, 4, r"C:\Game\game.exe");
        busy.cpu = cpu;
        look(at, vec![busy])
    };
    let mut watcher = Watcher::default();
    let first = sort(&mut watcher, &at(0, 5_000));
    assert_eq!((first.cpu_pct, first.groups[0].cpu_pct), (None, None), "one look says nothing about load");

    let second = sort(&mut watcher, &at(2000, 5_000 + 2000 * CORES / 2));
    assert_eq!((second.cpu_pct, second.groups[0].cpu_pct), (Some(25.0), Some(50.0)));

    let late = sort(&mut watcher, &at(60_000, 900_000));
    assert_eq!((late.cpu_pct, late.groups[0].cpu_pct), (None, None), "an old look says nothing about now");
}

#[test]
fn a_window_must_stay_silent_for_two_looks_to_count_as_hung() {
    let at = |at: u64, silent: bool| {
        let mut editor = process(50, 4, r"C:\Editor\editor.exe");
        (editor.window, editor.visible, editor.silent) = (true, true, silent);
        let mut dwm = process(51, 4, r"C:\Windows\System32\dwm.exe");
        dwm.silent = silent;
        look(at, vec![editor, dwm])
    };
    let mut watcher = Watcher::default();
    let hung = |p: &Processes, exe: &str| group(p, exe).processes[0].hung;
    assert!(!hung(&sort(&mut watcher, &at(0, true)), "editor.exe"));
    let second = sort(&mut watcher, &at(2000, true));
    assert!(hung(&second, "editor.exe"));
    assert!(!hung(&second, "dwm.exe"), "a part of Windows is never offered for ending");
    assert!(!hung(&sort(&mut watcher, &at(4000, false)), "editor.exe"), "it recovered");
}

#[test]
fn left_over_needs_every_sign_at_once() {
    let sorted = watched(|at| {
        let console = process(60, 59, r"C:\Windows\System32\conhost.exe");
        // Steam runs without its launcher too, but it has windows, hidden ones included.
        let mut steam = process(61, 59, r"C:\Steam\steam.exe");
        steam.window = true;
        // A build with no window whose launcher is closed is hard at work.
        let mut build = process(62, 59, r"C:\UE\UnrealEditor-Cmd.exe");
        build.cpu = at;
        // Waits for its child, which works.
        let shell = process(63, 59, r"C:\Windows\System32\cmd.exe");
        let mut child = process(64, 63, r"C:\Python\python.exe");
        child.cpu = at;
        let mut young = process(65, 59, r"C:\New\new.exe");
        young.started = START - 60_000;
        let mut winlogon = process(66, 59, r"C:\Windows\System32\winlogon.exe");
        winlogon.critical = true;
        vec![console, steam, build, shell, child, young, winlogon]
    });
    let left: Vec<&str> =
        sorted.groups.iter().filter(|g| g.processes.iter().any(|p| p.leftover)).map(|g| g.exe.as_str()).collect();
    assert_eq!(left, ["conhost.exe"]);
    assert_eq!(sorted.leftovers_in, 0);
}

#[test]
fn a_parent_id_taken_over_by_a_younger_process_is_not_the_parent() {
    let sorted = watched(|_| {
        let orphan = process(70, 71, r"C:\Tools\orphan.exe");
        let mut younger = process(71, 4, r"C:\Tools\younger.exe");
        younger.started = orphan.started + HOUR;
        younger.window = true;
        vec![orphan, younger]
    });
    assert!(group(&sorted, "orphan.exe").processes[0].leftover);
}

#[test]
fn nothing_is_left_over_before_it_was_watched_for_a_minute() {
    let list = |at| look(at, vec![process(80, 79, r"C:\Windows\System32\conhost.exe")]);
    let mut watcher = Watcher::default();
    let first = sort(&mut watcher, &list(0));
    assert!(!first.groups[0].processes[0].leftover);
    assert_eq!(first.leftovers_in, 60);
    let soon = sort(&mut watcher, &list(59_500));
    assert!(!soon.groups[0].processes[0].leftover);
    assert_eq!(soon.leftovers_in, 1);
    assert!(sort(&mut watcher, &list(60_000)).groups[0].processes[0].leftover);
}

#[test]
fn a_startup_command_is_matched_to_the_program_it_starts() {
    let variable = |name: &str| (name == "LOCALAPPDATA").then(|| r"C:\Users\me\AppData\Local".to_string());
    let is = |command: &str, path: &str| starts(command, path, variable);
    assert!(is(r#""C:\Program Files (x86)\Steam\steam.exe" -silent"#, r"C:\Program Files (x86)\Steam\Steam.exe"));
    assert!(is(r"C:\Program Files\Tool Box\tool.exe -background", r"C:\Program Files\Tool Box\tool.exe"));
    assert!(is(r"%LOCALAPPDATA%\App\app.exe", r"C:\Users\me\AppData\Local\App\app.exe"));
    let discord = r"C:\Users\me\AppData\Local\Discord\Update.exe --processStart Discord.exe";
    assert!(is(discord, r"C:\Users\me\AppData\Local\Discord\app-1.0.9200\Discord.exe"));
    assert!(!is(discord, r"D:\Other\Discord.exe"), "another copy elsewhere");
    assert!(!is(r"cmd.exe /c start C:\x\y.exe", "cmd.exe"));
    assert!(!is(r#""C:\Windows\System32\cmd.exe" /c x"#, r"C:\Windows\System32\cmd.exe"), "any console would match");
    assert!(!is(r"C:\Startup\Ollama.lnk", r"C:\Ollama\ollama.exe"));
    assert!(!is("", r"C:\x.exe"));
    assert!(!is("100% \"", r"C:\x.exe"));
}

#[test]
fn a_program_carries_the_startup_item_that_starts_it() {
    let steam = StartupView {
        item: StartupItem {
            hive: Hive::Hkcu,
            list: StartupList::Run,
            name: "Steam".into(),
            command: r#""C:\Steam\steam.exe" -silent"#.into(),
        },
        enabled: false,
    };
    let list = look(0, vec![process(90, 4, r"C:\Steam\steam.exe"), process(91, 4, r"C:\Other\other.exe")]);
    let sorted = Watcher::default().sort(&list, |_| Facts::default(), std::slice::from_ref(&steam));
    assert_eq!(group(&sorted, "steam.exe").startup, Some(steam));
    assert_eq!(group(&sorted, "other.exe").startup, None);
}

#[test]
fn pictures_are_written_as_base64() {
    for (bytes, text) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
        assert_eq!(base64(bytes.as_bytes()), text);
    }
    assert_eq!(base64(&[0xff, 0xef, 0xbe]), "/+++");
}
