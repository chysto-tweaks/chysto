// The interface's only door to the engine. Types mirror the JSON the Rust
// side sends (engine/src/app.rs and engine/src/model.rs).

import { Channel, invoke } from "@tauri-apps/api/core";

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
  | { program: boolean };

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
    };
  }
  if (import.meta.env.DEV) {
    return (await import("./dev/mock")).mockApi();
  }
  throw new Error("CHYSTO runs only as a Windows app. / CHYSTO працює лише як програма для Windows.");
}
