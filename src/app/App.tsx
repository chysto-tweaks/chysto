// The window: it builds the shared state once and lays out the shell around
// the current page. Each page and dialog lives in its own file under pages/.

import { useEffect, useMemo, useState } from "react";
import type { Category } from "../api";
import { I18nProvider, initialLang, makeI18n, rememberLang, type Lang } from "../i18n";
import { Toast } from "../ui";
import AppsPage from "../pages/apps/AppsPage";
import { InstallConfirmModal, InstallProgressModal, UpdatesModal } from "../pages/apps/AppsModals";
import { useApps } from "../pages/apps/useApps";
import HealthPage from "../pages/health/HealthPage";
import JournalPage from "../pages/journal/JournalPage";
import ProfilesPage from "../pages/profiles/ProfilesPage";
import { UsbModal, UsbReplaceModal } from "../pages/profiles/UsbModals";
import { useProfiles } from "../pages/profiles/useProfiles";
import SettingsPage from "../pages/settings/SettingsPage";
import SettingsTabs from "../pages/settings/SettingsTabs";
import { ConfirmDangerModal, ReviewModal } from "../pages/settings/SettingsModals";
import ToolsPage from "../pages/tools/ToolsPage";
import { AppProvider, type AppContextValue } from "./AppContext";
import ApplyBar from "./ApplyBar";
import { DriftBanner, UpdateBanner } from "./Banners";
import Header from "./Header";
import type { Page } from "./page";
import { FatalScreen, LoadingScreen } from "./Splash";
import { useAppUpdate } from "./useAppUpdate";
import { useSelection } from "./useSelection";
import { useSnapshot } from "./useSnapshot";
import { useTitles } from "./useTitles";
import { useToast } from "./useToast";

/**
 * `onInstall` is given when this copy runs without being installed, `onElevate`
 * when it can start again as administrator to leave trial mode.
 */
export default function App({
  onInstall,
  onElevate,
  journalProblem,
}: {
  onInstall?: () => void;
  onElevate?: () => Promise<void>;
  journalProblem?: string | null;
}) {
  const [lang, setLang] = useState<Lang>(initialLang);
  const i18n = useMemo(() => makeI18n(lang), [lang]);
  useEffect(() => rememberLang(lang), [lang]);

  const [page, setPage] = useState<Page>("settings");
  const [tab, setTab] = useState<Category>("junk");
  const [query, setQuery] = useState("");

  const { toast, say } = useToast();
  const { api, snap, setSnap, usage, fatal } = useSnapshot();
  const titles = useTitles(snap?.tweaks ?? [], i18n);
  const sel = useSelection({ api, snap, setSnap, say, i18n, titles });
  const apps = useApps({ api, snap, say, i18n });
  const profiles = useProfiles({ api, snap, setSnap, say, i18n, sel, apps, setPage });
  const update = useAppUpdate(api, i18n);

  if (fatal) return <FatalScreen message={i18n.why(fatal)} />;
  if (!api || !snap) return <LoadingScreen text={i18n.t("app.loading")} />;

  const shared: AppContextValue = {
    api,
    snap,
    setSnap,
    setJournal: (journal) => setSnap((now) => now && { ...now, journal }),
    usage,
    say,
    lang,
    setLang,
    page,
    setPage,
    titles,
    sel,
    apps,
    profiles,
    update,
    onInstall,
    onElevate,
    journalProblem,
  };

  return (
    <I18nProvider value={i18n}>
      <AppProvider value={shared}>
        <div className="flex h-full flex-col">
          <Header />
          <UpdateBanner />
          <DriftBanner />

          {page === "settings" ? (
            <SettingsTabs tab={tab} setTab={setTab} query={query} setQuery={setQuery} />
          ) : (
            <div className="h-px shrink-0 bg-line" />
          )}

          <main className="flex min-h-0 flex-1">
            {page === "settings" && <SettingsPage tab={tab} query={query} />}
            {page === "apps" && <AppsPage />}
            {page === "profiles" && <ProfilesPage />}
            {page === "tools" && <ToolsPage />}
            {page === "health" && <HealthPage />}
            {page === "journal" && <JournalPage />}
          </main>

          <ApplyBar />

          <ReviewModal />
          <ConfirmDangerModal />
          <InstallConfirmModal />
          <UpdatesModal />
          <InstallProgressModal />
          <UsbModal />
          <UsbReplaceModal />
          <Toast text={toast} />
        </div>
      </AppProvider>
    </I18nProvider>
  );
}
