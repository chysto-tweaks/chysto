import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** Which screen the window opens with. */
export type Stage = "app" | "setup" | "uninstall";

export interface SetupState {
  stage: Stage;
  /** The folder CHYSTO installs into. */
  dir: string;
  /** A copy is already installed there. */
  installed: boolean;
  /** This copy runs from somewhere else than the install folder. */
  portable: boolean;
  /** The journal on disk could not be read, so this run stays in trial mode. */
  journal_problem?: string | null;
}

export interface SetupApi {
  state(): Promise<SetupState>;
  /** Gives the window the size of a screen. */
  show(stage: Stage): Promise<void>;
  /** Remembers that the user runs CHYSTO without installing, and opens the app. */
  skip(): Promise<void>;
  /** Installs for this user, starts the installed copy and closes this one. */
  install(desktop: boolean, startMenu: boolean): Promise<void>;
  /** Removes the installed copy and closes the window. */
  uninstall(): Promise<void>;
  /** Starts CHYSTO again as administrator, which leaves trial mode. Rejects when Windows was told no. */
  elevate(): Promise<void>;
  close(): void;
}

/** `null` outside the Windows app, except for the development preview at `?stage=setup`. */
export function setupApi(): SetupApi | null {
  if ("__TAURI_INTERNALS__" in window) {
    return {
      state: () => invoke("setup_state"),
      show: (stage) => invoke("setup_show", { stage }),
      skip: () => invoke("setup_skip"),
      install: (desktop, startMenu) => invoke("setup_install", { desktop, startMenu }),
      uninstall: () => invoke("setup_uninstall"),
      elevate: () => invoke("elevate"),
      close: () => void getCurrentWindow().close(),
    };
  }
  const stage = new URLSearchParams(location.search).get("stage");
  if (import.meta.env.DEV && (stage === "setup" || stage === "uninstall")) {
    const later = () => new Promise<void>((done) => setTimeout(done, 900));
    return {
      state: async () => ({ stage, dir: "C:\\Users\\you\\AppData\\Local\\Programs\\Chysto", installed: false, portable: true }),
      show: async () => {},
      skip: async () => {},
      install: later,
      uninstall: later,
      elevate: later,
      close: () => {},
    };
  }
  return null;
}
