import { useState, type Dispatch, type SetStateAction } from "react";
import type { Api, LoadedProfile, Snapshot, UsbOptions } from "../../api";
import { CUSTOM_PRESET } from "../../data";
import { initialLang, makeI18n, type I18n } from "../../i18n";
import type { Page } from "../../app/page";
import type { Selection } from "../../app/useSelection";
import type { Apps } from "../apps/useApps";

interface Deps {
  api: Api | null;
  snap: Snapshot | null;
  setSnap: Dispatch<SetStateAction<Snapshot | null>>;
  say: (text: string) => void;
  i18n: I18n;
  sel: Selection;
  apps: Apps;
  setPage: (page: Page) => void;
}

/** Saving and opening `.chysto` profiles, and writing one to a clean-install drive. */
export function useProfiles({ api, snap, setSnap, say, i18n, sel, apps, setPage }: Deps) {
  const { t, why } = i18n;
  const [profileName, setProfileName] = useState(() =>
    makeI18n(initialLang()).t("profiles.defaultName"),
  );
  /** A profile opened from a file, shown until taken or put away. */
  const [loaded, setLoaded] = useState<LoadedProfile | null>(null);
  const [usb, setUsb] = useState<UsbOptions | null>(null);
  const [usbBusy, setUsbBusy] = useState(false);
  /** The folder that already holds an answer file, while asking to replace it. */
  const [usbReplace, setUsbReplace] = useState<string | null>(null);

  /** What "Save profile" would write: the settings on and the programs picked or here. */
  const contents = () => ({
    name: profileName.trim() || t("profiles.defaultName"),
    tweakIds: (snap?.tweaks ?? []).filter(sel.isOn).map((x) => x.id),
    appIds: apps.saved.map((a) => a.id),
  });

  const saveProfile = async () => {
    if (!api || !snap) return;
    const { name, tweakIds, appIds } = contents();
    try {
      const path = await api.saveProfile(name, tweakIds, appIds);
      if (path) say(t("profiles.savedToast", { path }));
    } catch (error) {
      say(t("profiles.saveFailed", { error: why(error) }));
    }
  };

  const openProfile = async () => {
    if (!api) return;
    try {
      const profile = await api.openProfile();
      if (profile) setLoaded(profile);
    } catch (error) {
      say(t("profiles.openFailed", { error: why(error) }));
    }
  };

  // Puts a profile's settings and programs into the selection: nothing is
  // applied or installed yet. Its DNS and startup items are set at once,
  // through the journal, since they have no switches on the settings page.
  const takeProfile = (profile: LoadedProfile) => {
    if (api && (profile.dns || profile.startup_off.length > 0)) {
      api.applyProfileExtras(profile.dns, profile.startup_off).then(
        (recorded) => {
          setSnap((now) => now && { ...now, journal: recorded.journal });
          if (recorded.outcome.session !== null) say(t("profiles.extrasApplied"));
        },
        (error) => say(t("profiles.extrasFailed", { error: why(error) })),
      );
    }
    sel.setChoice(new Map(profile.tweaks.map((id) => [id, true])));
    const missing = profile.apps.filter((id) => !apps.isInstalled(id));
    apps.setApps(new Set(missing));
    sel.setPreset(CUSTOM_PRESET);
    setLoaded(null);
    setPage("settings");
    say(
      missing.length > 0
        ? t("profiles.takenApps", {
            name: profile.name,
            apps: t("profiles.appsWaiting", { n: missing.length }),
          })
        : t("profiles.taken", { name: profile.name }),
    );
  };

  /** Opens the drive dialog with the region that matches the interface's language. */
  const startUsb = () =>
    setUsb({ region: i18n.lang === "uk" ? "ukraine" : "united_states", user: "", password: "", apps: true });

  // The clean-install drive carries the same profile "Save profile" would write.
  const makeUsb = async (folder: string | null, replace: boolean) => {
    if (!api || !snap || !usb) return;
    setUsbBusy(true);
    setUsbReplace(null);
    const { name, tweakIds, appIds } = contents();
    try {
      const path = await api.makeUsb(name, tweakIds, appIds, usb, folder, replace);
      if (path) {
        setUsb(null);
        say(t("usb.done", { path }));
      }
    } catch (error) {
      const code = typeof error === "object" && error && "code" in error ? String((error as { code: unknown }).code) : "";
      if (code === "usb_exists") setUsbReplace(String((error as { detail?: unknown }).detail ?? ""));
      else say(t("usb.failed", { error: why(error) }));
    } finally {
      setUsbBusy(false);
    }
  };

  return {
    profileName,
    setProfileName,
    loaded,
    setLoaded,
    saveProfile,
    openProfile,
    takeProfile,
    usb,
    setUsb,
    usbBusy,
    usbReplace,
    setUsbReplace,
    startUsb,
    makeUsb,
  };
}

export type Profiles = ReturnType<typeof useProfiles>;
