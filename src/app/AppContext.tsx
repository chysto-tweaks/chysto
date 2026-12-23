// What every page of the window shares: the engine, the system's state, the
// user's picks and a way to say something. Built once in App.

import { createContext, useContext, type Dispatch, type SetStateAction } from "react";
import type { Api, Session, Snapshot, Usage } from "../api";
import type { Lang } from "../i18n";
import type { Apps } from "../pages/apps/useApps";
import type { Profiles } from "../pages/profiles/useProfiles";
import type { Page, ProcessTab } from "./page";
import type { AppUpdate } from "./useAppUpdate";
import type { Selection } from "./useSelection";
import type { Titles } from "./useTitles";

export interface AppContextValue {
  api: Api;
  snap: Snapshot;
  setSnap: Dispatch<SetStateAction<Snapshot | null>>;
  /** Puts a newer journal in place, after a switch on the Tools page. */
  setJournal: (journal: Session[]) => void;
  usage: Usage | null;
  say: (text: string) => void;
  lang: Lang;
  setLang: (lang: Lang) => void;
  page: Page;
  setPage: (page: Page) => void;
  processTab: ProcessTab;
  setProcessTab: (tab: ProcessTab) => void;
  titles: Titles;
  sel: Selection;
  apps: Apps;
  profiles: Profiles;
  update: AppUpdate;
  /** Given when this copy runs without being installed. */
  onInstall?: () => void;
  /** Given when this copy can start again as administrator to leave trial mode. */
  onElevate?: () => Promise<void>;
  journalProblem?: string | null;
}

const AppContext = createContext<AppContextValue | null>(null);

export const AppProvider = AppContext.Provider;

export function useApp() {
  const value = useContext(AppContext);
  if (!value) throw new Error("useApp is used outside AppProvider");
  return value;
}
