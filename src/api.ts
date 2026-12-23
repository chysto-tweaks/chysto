// The interface's only door to the engine. Types mirror the JSON the Rust
// side sends (engine/src/app.rs and engine/src/model.rs).

import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Category = "junk" | "privacy" | "ui" | "perf" | "expert";
export type Risk = "safe" | "advanced" | "danger";
export type Reversibility = "reversible" | "reinstallable" | "irreversible";
export type TweakState = "on" | "off" | "partial";
export type StartType = "automatic" | "manual" | "disabled";
export type Hive = "HKCU" | "HKLM";

export interface Localized {
  uk: string;
  en: string;
}

export type RegValue = { dword: number } | { string: string };

export type Target =
  | { registry: { hive: Hive; key: string; name: string } }
  | { registry_key: { hive: Hive; key: string } }
  | { service: { name: string } }
  /** With `image` it is also the copy new user accounts are given. */
  | { appx: { package: string; image: boolean; store?: string } }
  | { task: { path: string } }
  | { program: { id: string; key: string } }
  | { startup: { hive: Hive; list: StartupList; name: string } }
  | { dns: { interface: string; family: Family } }
  | { doh: { server: string } }
  | "power_plan";

/** `null` means the value, service or task does not exist. */
export type Value =
  | { reg: RegValue | null }
  | { key: boolean }
  | { service: StartType | null }
  | { appx: boolean }
  /** `true` when the task is enabled. */
  | { task: boolean | null }
  /** The id of the active plan. */
  | { power_plan: string }
  /** `true` when the program is installed. */
  | { program: boolean }
  /** `true` when the startup item may run at sign-in. */
  | { startup: boolean }
  /** Servers set by hand; `null` means the network hands them out. */
  | { dns: string[] | null }
  /** `null` when Windows has no DNS over HTTPS entry for the server. */
  | { doh: { template: string; auto_upgrade: boolean; fallback: boolean } | null };

/** Which list a startup item comes from. */
export type StartupList = "run" | "run32" | "folder";
export type Family = "v4" | "v6";
export type DnsChoice = "automatic" | "cloudflare" | "quad9" | "adguard";

/** A program Windows starts at sign-in. */
export interface StartupItem {
  hive: Hive;
  list: StartupList;
  /** The value name in the Run key, or the shortcut's file name. */
  name: string;
  command: string;
  enabled: boolean;
}

/** One connected adapter's DNS servers. */
export interface DnsView {
  interface: { id: string; name: string; description: string; families: Family[] };
  servers: [Family, string[] | null][];
  /** `null` when set by hand to servers CHYSTO does not offer. */
  choice: DnsChoice | null;
  /** Windows sends the lookups to these servers over HTTPS. */
  encrypted: boolean;
}

/** The DNS a profile carries. */
export interface ProfileDns {
  choice: DnsChoice;
  encrypted: boolean;
}

/** A place the cleanup can empty. */
export type Spot =
  | "temp"
  | "update_cache"
  | "delivery_optimization"
  | "thumbnails"
  | "crash_reports"
  | "recycle_bin"
  | "windows_old";

export interface Found {
  spot: Spot;
  bytes: number;
  files: number;
}

export interface Cleaned {
  spot: Spot;
  freed: number;
  skipped: number;
  error: string | null;
}

/** How the computer is doing. Read only. */
export interface Health {
  battery: { name: string; design_mwh: number; full_mwh: number; cycles: number | null; health_pct: number } | null;
  disks: Disk[];
  devices: { name: string; class: string; code: number; no_driver: boolean }[];
}

export interface Disk {
  name: string;
  kind: "ssd" | "hdd" | "unknown";
  bus: string;
  size_gb: number;
  health: "healthy" | "warning" | "unhealthy" | "unknown";
  /** Read with administrator rights only. */
  wear_pct: number | null;
  temperature_c: number | null;
  hours: number | null;
}

/** Where a program registered its uninstaller. */
export type ProgramRoot = "user" | "machine" | "machine32";

/** A program on this computer, as Settings lists it under Installed apps. */
export interface InstalledProgram {
  root: ProgramRoot;
  key: string;
  name: string;
  publisher: string | null;
  version: string | null;
  size_kb: number | null;
}

/** What may be done to a process: end it, restart it (Explorer), or nothing. */
export type ProcessKind = "app" | "explorer" | "system";

/** One running process. `pid` and `started` together name it: Windows hands a pid out again. */
export interface ProcessId {
  pid: number;
  /** Milliseconds since the Unix epoch. */
  started: number;
}

export interface ProcessView extends ProcessId {
  /** Bytes of memory only this process uses. */
  ram: number;
  /** Share of the whole processor; `null` until it was seen twice. */
  cpu_pct: number | null;
  /** Its window does not answer. */
  hung: boolean;
  /** What started it is gone, it has no window and does nothing. A hint, not a verdict. */
  leftover: boolean;
}

/** The processes of one program file. */
export interface ProcessGroup {
  id: string;
  name: string;
  /** The program's file name. */
  exe: string;
  path: string | null;
  publisher: string | null;
  kind: ProcessKind;
  /** It has a window on screen, so it can be asked to close. */
  windowed: boolean;
  ram: number;
  cpu_pct: number | null;
  /** The startup item that starts it at sign-in. */
  startup: StartupItem | null;
  /** The largest first. */
  processes: ProcessView[];
}

export interface Processes {
  cpu_pct: number | null;
  count: number;
  groups: ProcessGroup[];
  /** Seconds of watching left before a process can be called left over. */
  leftovers_in: number;
}

/** What became of the processes asked to end. */
export interface Ended {
  ended: number;
  left: (ProcessId & { name: string; reason: "running" | "protected" | "denied" })[];
}

/** The programs that have a file open. */
export interface FileHolders {
  path: string;
  holders: (ProcessId & { name: string; kind: ProcessKind })[];
}

/** Where the tray icon asks the window to open. */
export type Place = "processes" | "hung" | "tools";

/** What a switch outside the catalog wrote, and the journal after it. */
export interface Recorded {
  outcome: Applied["outcome"];
  /** Newest first. */
  journal: Session[];
}

export interface About {
  version: string;
  /** The installed copy, which can update itself. */
  installed: boolean;
  /** Installed for the whole computer from the MSI package; the administrator updates it. */
  managed: boolean;
  check_updates: boolean;
  watch_at_logon: boolean;
  /** The safe spots are emptied every week. */
  cleanup_weekly: boolean;
  /** Closing the window leaves CHYSTO in the tray. */
  tray: boolean;
  /** CHYSTO starts in the tray at sign-in. */
  tray_at_logon: boolean;
}

/** A newer release on GitHub. */
export interface UpdateInfo {
  version: string;
  notes: string;
}

export type Region = "ukraine" | "united_states";

/** What the clean-install drive sets up. */
export interface UsbOptions {
  region: Region;
  user: string;
  /** May be empty; it is stored in plain text on the drive. */
  password: string;
  apps: boolean;
}

export type Edition = "home" | "pro" | "enterprise" | "education" | "other";
/** Why a tweak cannot be turned on here. */
export type Unavailable = "build" | "edition" | "computer";
/** Whether Windows can make restore points on this computer. */
export type Protection = "on" | "off" | "unknown";
/** What became of the restore point asked for before the first write. */
export type RestorePoint = "created" | "trial" | { failed: string };

export type Action =
  | { type: "registry"; hive: Hive; key: string; name: string; on: RegValue; off: RegValue | null }
  | { type: "service"; name: string; on: StartType; off: StartType }
  | { type: "appx"; package: string; image: boolean; store?: string }
  | { type: "registry_key"; hive: Hive; key: string }
  | { type: "task"; path: string }
  | { type: "power_plan"; on: string; off: string }
  | { type: "program"; id: string; key: string };

export interface Tweak {
  id: string;
  category: Category;
  group: string;
  risk: Risk;
  reversibility: Reversibility;
  verified: boolean;
  reboot: boolean;
  min_build: number | null;
  max_build: number | null;
  /** Empty means every edition of Windows. */
  editions: Edition[];
  title: Localized;
  description: Localized;
  action: Action[];
  /** Read from the system when the snapshot was taken. */
  state: TweakState;
  supported: boolean;
  unavailable: Unavailable | null;
  error: string | null;
}

export interface Preset {
  id: string;
  title: Localized;
  description: Localized;
  reversible_only: boolean;
  tweaks: string[];
}

/** What the computer was using at one moment. */
export interface Usage {
  processes: number;
  /** Memory in use, in megabytes. */
  ram_mb: number;
  /** Space taken on the system drive, in megabytes. */
  disk_mb: number;
  /** Zero when the total is not known. */
  ram_total_mb: number;
  disk_total_mb: number;
}

export type AppCategory =
  | "craft"
  | "browsers"
  | "chat"
  | "games"
  | "media"
  | "creative"
  | "tools"
  | "hardware"
  | "docs"
  | "dev"
  | "runtimes"
  | "cloud"
  | "security";

/** A program the engine can install through winget. */
export interface AppEntry {
  /** The winget package id. */
  id: string;
  name: string;
  category: AppCategory;
  note: Localized;
}

/** What happened to one program during an installation, as it happens. */
export type Progress =
  | { status: "started" | "installed" | "already_installed"; id: string }
  | { status: "failed"; id: string; message: string };

/** A program winget can update. */
export interface Upgrade {
  name: string;
  id: string;
  from: string;
  to: string;
}

export interface InstallReport {
  installed: string[];
  already_installed: string[];
  failed: { id: string; message: string }[];
}

/** A profile file sorted against the catalog and this Windows build. */
export interface LoadedProfile {
  name: string;
  created: number;
  /** Tweaks that can be turned on here. */
  tweaks: string[];
  /** Danger tweaks: listed, never turned on from a file. */
  danger: string[];
  unsupported: string[];
  unknown_tweaks: string[];
  apps: string[];
  unknown_apps: string[];
  dns: ProfileDns | null;
  /** Startup items to switch off where this computer has them. */
  startup_off: string[];
}

export interface Hardware {
  cpu: string;
  ram_gb: number;
  gpus: { name: string; memory_gb: number | null; discrete: boolean }[];
  laptop: boolean;
}

/** A walkthrough for something the engine will not do by itself. */
export interface Guide {
  id: string;
  group: string;
  title: Localized;
  summary: Localized;
  step: { text: Localized; link: { label: Localized; uri: string } | null }[];
}

/** What Microsoft Defender reports about itself; a field is `null` when unread. */
export interface DefenderState {
  tamper_protection: boolean | null;
  real_time: boolean | null;
}

export interface Change {
  target: Target;
  before: Value;
  after: Value;
}

export interface Step {
  tweak: string;
  on: boolean;
  changes: Change[];
}

export interface Session {
  id: number;
  /** Seconds since the Unix epoch. */
  time: number;
  reverted: boolean;
  restore_point: RestorePoint | null;
  /** Measured right before the first write and right after the last; absent for trial runs. */
  usage_before?: Usage | null;
  usage_after?: Usage | null;
  /** Measured after the first restart that followed. */
  usage_settled?: Usage | null;
  entries: Step[];
}

export interface Snapshot {
  build: number;
  edition: Edition;
  protection: Protection;
  /** `true` when writes do not reach the real system. */
  trial: boolean;
  /** What the computer is made of; `null` when it could not be read. */
  hardware: Hardware | null;
  /** The preset that suits this hardware. */
  recommended: { preset: string; reason: "low_memory" | "discrete_gpu" | "general" } | null;
  tweaks: Tweak[];
  presets: Preset[];
  apps: AppEntry[];
  guides: Guide[];
  /** Newest first. */
  journal: Session[];
  /** Tweaks the journal says are on that Windows has turned back. */
  drifted: string[];
}

export interface Summary {
  changes: number;
  reversible: number;
  reinstallable: number;
  irreversible: number;
  reboot: boolean;
}

export interface Preview {
  plan: { steps: Step[]; skipped: string[] };
  summary: Summary;
}

export interface Applied {
  outcome: {
    session: number | null;
    restore_point: RestorePoint | null;
    applied: string[];
    failure: { tweak: string; target: Target; message: string } | null;
  };
  snapshot: Snapshot;
}

export interface RolledBack {
  reverted: { restored: number; skipped: Target[]; failed: { target: Target; message: string }[] };
  snapshot: Snapshot;
}

/** Tweak id and the state it should end up in. */
export type Wanted = [id: string, on: boolean][];

export interface Api {
  /** "browser" is the development preview, which runs on a stand-in for the engine. */
  mode: "engine" | "browser";
  snapshot(): Promise<Snapshot>;
  preview(wanted: Wanted): Promise<Preview>;
  apply(wanted: Wanted): Promise<Applied>;
  revert(session: number): Promise<RolledBack>;
  /** What the computer is using now; `settled` says the journal has a new measurement. */
  usage(): Promise<{ usage: Usage | null; settled: boolean }>;
  /** Lowercase winget ids of the installed programs. Takes about a second. */
  installedApps(): Promise<string[]>;
  /** Really installs programs, also in trial mode. */
  installApps(ids: string[], onProgress: (progress: Progress) => void): Promise<InstallReport>;
  /** What winget can update. Reads only; takes a few seconds. */
  appUpdates(): Promise<Upgrade[]>;
  /** Really updates every program winget has a newer version of. Resolves to winget's last words. */
  updateApps(onLine: (line: string) => void): Promise<string>;
  /** Asks where to save. Resolves to the path, or `null` when cancelled. */
  saveProfile(name: string, tweaks: string[], apps: string[]): Promise<string | null>;
  /** Asks for a file. Resolves to `null` when cancelled. */
  openProfile(): Promise<LoadedProfile | null>;
  /** Opens a page of Windows from a guide step. Any other address is refused. */
  openLink(uri: string): Promise<void>;
  /** Opens the project's donation page in the default browser. */
  openSupport(): Promise<void>;

  startupItems(): Promise<StartupItem[]>;
  setStartup(item: StartupItem, enabled: boolean): Promise<Recorded>;
  dnsState(): Promise<DnsView[]>;
  setDns(choice: DnsChoice, encrypted: boolean): Promise<Recorded>;
  /** Sets a profile's DNS and switches off its startup items, as one journal run. */
  applyProfileExtras(dns: ProfileDns | null, startupOff: string[]): Promise<Recorded>;
  /** Battery, disks and problem devices. Reads only; takes a few seconds. */
  pcHealth(): Promise<Health>;
  /** The programs a person can remove. Reads only. */
  installedPrograms(): Promise<InstalledProgram[]>;
  /** Runs the program's own uninstaller. Cannot be undone; refused in trial mode. */
  uninstallProgram(program: InstalledProgram): Promise<void>;
  /** Microsoft Defender's own status, for the walkthrough to show. Reads only. */
  defenderState(): Promise<DefenderState>;
  /** How much each place holds. Reads only; takes a few seconds. */
  cleanupScan(): Promise<Found[]>;
  /** Deletes for good. Refused in trial mode. */
  cleanupRun(spots: Spot[]): Promise<Cleaned[]>;
  /**
   * Writes the clean-install drive. Asks for the folder unless one is given.
   * Resolves to where it was written, or `null` when the dialog was cancelled.
   */
  makeUsb(
    name: string,
    tweaks: string[],
    apps: string[],
    options: UsbOptions,
    folder: string | null,
    replace: boolean,
  ): Promise<string | null>;
  about(): Promise<About>;
  setCheckUpdates(on: boolean): Promise<void>;
  setWatchAtLogon(on: boolean): Promise<void>;
  setCleanupWeekly(on: boolean): Promise<void>;
  setTray(on: boolean): Promise<void>;
  setTrayAtLogon(on: boolean): Promise<void>;
  /** Tells the tray icon which language to speak. */
  setLang(lang: "uk" | "en"): Promise<void>;
  /** Where the tray icon wanted this window to open, if it did. */
  openingPlace(): Promise<Place | null>;
  /** Calls back when the tray icon sends an open window somewhere. Resolves to a way to stop. */
  onPlace(go: (place: Place) => void): Promise<() => void>;
  /** What is running right now. Reads only. */
  processes(): Promise<Processes>;
  /** Asks to close, or with `force` ends at once. Refused in trial mode and for parts of Windows. */
  endProcesses(ids: ProcessId[], force: boolean): Promise<Ended>;
  /** A program's own icon as a data address, or `null`. */
  processIcon(path: string): Promise<string | null>;
  /** Asks for a file and says who has it open. Resolves to `null` when cancelled. */
  fileHolders(): Promise<FileHolders | null>;
  /** Closes the taskbar and the folders and opens the taskbar again. Refused in trial mode. */
  restartExplorer(): Promise<void>;
  /** A newer release, or `null`. Never fails loudly: no network means nothing new. */
  checkUpdate(): Promise<UpdateInfo | null>;
  /** Updates the installed copy and restarts it; a portable copy opens the release page. */
  installUpdate(): Promise<void>;
}

export async function connect(): Promise<Api> {
  if ("__TAURI_INTERNALS__" in window) {
    return {
      mode: "engine",
      snapshot: () => invoke("snapshot"),
      preview: (wanted) => invoke("preview", { wanted }),
      apply: (wanted) => invoke("apply", { wanted }),
      revert: (session) => invoke("revert", { session }),
      usage: () => invoke("usage"),
      installedApps: () => invoke("installed_apps"),
      installApps: (ids, onProgress) => {
        const channel = new Channel<Progress>();
        channel.onmessage = onProgress;
        return invoke("install_apps", { ids, onProgress: channel });
      },
      appUpdates: () => invoke("app_updates"),
      updateApps: (onLine) => {
        const channel = new Channel<string>();
        channel.onmessage = onLine;
        return invoke("update_apps", { onLine: channel });
      },
      saveProfile: (name, tweaks, apps) => invoke("save_profile", { name, tweaks, apps }),
      openProfile: () => invoke("open_profile"),
      openLink: (uri) => invoke("open_link", { uri }),
      openSupport: () => invoke("open_support"),
      startupItems: () => invoke("startup_items"),
      setStartup: (item, enabled) =>
        invoke("set_startup", { hive: item.hive, list: item.list, name: item.name, enabled }),
      dnsState: () => invoke("dns_state"),
      setDns: (choice, encrypted) => invoke("set_dns", { choice, encrypted }),
      applyProfileExtras: (dns, startupOff) => invoke("apply_profile_extras", { dns, startupOff }),
      pcHealth: () => invoke("pc_health"),
      installedPrograms: () => invoke("installed_programs"),
      uninstallProgram: (program) => invoke("uninstall_program", { root: program.root, key: program.key }),
      defenderState: () => invoke("defender_state"),
      cleanupScan: () => invoke("cleanup_scan"),
      cleanupRun: (spots) => invoke("cleanup_run", { spots }),
      makeUsb: (name, tweaks, apps, options, folder, replace) =>
        invoke("make_usb", { name, tweaks, apps, options, folder, replace }),
      about: () => invoke("about"),
      setCheckUpdates: (on) => invoke("set_check_updates", { on }),
      setWatchAtLogon: (on) => invoke("set_watch_at_logon", { on }),
      setCleanupWeekly: (on) => invoke("set_cleanup_weekly", { on }),
      setTray: (on) => invoke("set_tray", { on }),
      setTrayAtLogon: (on) => invoke("set_tray_at_logon", { on }),
      setLang: (lang) => invoke("set_lang", { lang }),
      openingPlace: () => invoke("opening_place"),
      onPlace: (go) => listen<Place>("place", (event) => go(event.payload)),
      processes: () => invoke("processes"),
      endProcesses: (ids, force) => invoke("end_processes", { ids, force }),
      processIcon: (path) => invoke("process_icon", { path }),
      fileHolders: () => invoke("file_holders"),
      restartExplorer: () => invoke("restart_explorer"),
      checkUpdate: () => invoke("check_update"),
      installUpdate: () => invoke("install_update"),
    };
  }
  if (import.meta.env.DEV) {
    return (await import("./dev/mock")).mockApi();
  }
  throw new Error("CHYSTO runs only as a Windows app. / CHYSTO працює лише як програма для Windows.");
}
