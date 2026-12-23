// CHYSTO itself: its version, the update check, the watch at sign-in and the tray.

import { useEffect, useState } from "react";
import { ArrowsClockwise, Eye, Info, RocketLaunch, Tray } from "@phosphor-icons/react";
import type { About } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { Toggle } from "../../ui";
import Panel from "./Panel";

export default function AboutPanel() {
  const { t, why } = useI18n();
  const { api, say, snap } = useApp();
  const trial = snap.trial;
  const [about, setAbout] = useState<About | null>(null);

  useEffect(() => {
    api.about().then(setAbout, () => {});
  }, [api]);

  const setUpdates = async (on: boolean) => {
    try {
      await api.setCheckUpdates(on);
      setAbout((a) => a && { ...a, check_updates: on });
    } catch (e) {
      say(why(e));
    }
  };
  const setWatch = async (on: boolean) => {
    try {
      await api.setWatchAtLogon(on);
      setAbout((a) => a && { ...a, watch_at_logon: on });
      say(t(on ? "about.watchOn" : "about.watchOff"));
    } catch (e) {
      say(t("about.watchFailed", { error: why(e) }));
    }
  };

  const setTray = async (on: boolean) => {
    try {
      await api.setTray(on);
      // Leaving the tray also stops the start in it.
      setAbout((a) => a && { ...a, tray: on, tray_at_logon: on && a.tray_at_logon });
    } catch (e) {
      say(why(e));
    }
  };
  const setTrayLogon = async (on: boolean) => {
    try {
      await api.setTrayAtLogon(on);
      setAbout((a) => a && { ...a, tray_at_logon: on });
    } catch (e) {
      say(t("about.trayLogonFailed", { error: why(e) }));
    }
  };

  return (
    <Panel
      icon={Info}
      title={t("about.title")}
      sub={about ? t("about.version", { version: about.version }) : t("common.loading")}
    >
      <div className="flex items-start gap-4 border-t border-line py-3">
        <ArrowsClockwise size={20} className="mt-0.5 shrink-0 text-mute" />
        <div className="min-w-0 flex-1">
          <div className="text-[14px] font-medium">{t("about.updates")}</div>
          <div className="text-[12px] leading-relaxed text-mute">
            {t(about?.managed ? "about.updatesManaged" : about?.installed === false ? "about.updatesPortable" : "about.updatesNote")}
          </div>
        </div>
        <Toggle
          on={about?.check_updates ?? false}
          disabled={!about}
          onChange={(on) => void setUpdates(on)}
          label={t("about.updates")}
        />
      </div>
      <div className="flex items-start gap-4 border-t border-line py-3">
        <Eye size={20} className="mt-0.5 shrink-0 text-mute" />
        <div className="min-w-0 flex-1">
          <div className="text-[14px] font-medium">{t("about.watch")}</div>
          <div className="text-[12px] leading-relaxed text-mute">
            {t(trial ? "about.watchTrial" : "about.watchNote")}
          </div>
        </div>
        <Toggle
          on={about?.watch_at_logon ?? false}
          disabled={!about || trial}
          onChange={(on) => void setWatch(on)}
          label={t("about.watch")}
        />
      </div>
      <div className="flex items-start gap-4 border-t border-line py-3">
        <Tray size={20} className="mt-0.5 shrink-0 text-mute" />
        <div className="min-w-0 flex-1">
          <div className="text-[14px] font-medium">{t("about.tray")}</div>
          <div className="text-[12px] leading-relaxed text-mute">{t("about.trayNote")}</div>
        </div>
        <Toggle
          on={about?.tray ?? false}
          disabled={!about}
          onChange={(on) => void setTray(on)}
          label={t("about.tray")}
        />
      </div>
      <div className="flex items-start gap-4 border-t border-line py-3">
        <RocketLaunch size={20} className="mt-0.5 shrink-0 text-mute" />
        <div className="min-w-0 flex-1">
          <div className="text-[14px] font-medium">{t("about.trayLogon")}</div>
          <div className="text-[12px] leading-relaxed text-mute">
            {t(trial ? "about.watchTrial" : "about.trayLogonNote")}
          </div>
        </div>
        <Toggle
          on={about?.tray_at_logon ?? false}
          disabled={!about?.tray || trial}
          onChange={(on) => void setTrayLogon(on)}
          label={t("about.trayLogon")}
        />
      </div>
    </Panel>
  );
}
