// What starts with Windows, each item with its switch, through the journal.

import { useEffect, useState } from "react";
import { RocketLaunch } from "@phosphor-icons/react";
import type { StartupItem } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { shortName } from "../../lib/format";
import { Toggle } from "../../ui";
import Panel from "./Panel";

export default function StartupPanel() {
  const { t, why } = useI18n();
  const { api, say, setJournal } = useApp();
  const [items, setItems] = useState<StartupItem[] | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const load = () =>
    api.startupItems().then(
      (found) => {
        setItems(found);
        setError(null);
      },
      (e) => setError(e),
    );
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api]);

  const key = (item: StartupItem) => `${item.hive}/${item.list}/${item.name}`;
  const flip = async (item: StartupItem, enabled: boolean) => {
    setBusy(key(item));
    try {
      const recorded = await api.setStartup(item, enabled);
      setJournal(recorded.journal);
      await load();
      say(t(enabled ? "startup.onToast" : "startup.offToast", { name: shortName(item.name) }));
    } catch (e) {
      say(t("startup.failed", { error: why(e) }));
    } finally {
      setBusy(null);
    }
  };

  const running = items?.filter((i) => i.enabled).length ?? 0;
  return (
    <Panel
      icon={RocketLaunch}
      title={t("startup.title")}
      sub={
        items
          ? t("startup.count", { on: running, n: items.length })
          : error
            ? t("startup.loadFailed", { error: why(error) })
            : t("common.loading")
      }
    >
      <p className="mb-3 text-[12px] leading-relaxed text-mute">{t("startup.note")}</p>
      {items?.length === 0 && (
        <p className="text-[13px] text-mute">{t("startup.empty")}</p>
      )}
      <ul>
        {items?.map((item) => (
          <li
            key={key(item)}
            className="flex items-center gap-4 border-t border-line py-2.5"
          >
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2 text-[14px] font-medium">
                <span className={`truncate ${item.enabled ? "" : "text-mute"}`}>
                  {shortName(item.name)}
                </span>
                {item.hive === "HKLM" && (
                  <span className="shrink-0 rounded-[3px] border border-line px-1.5 py-px text-[11px] font-normal text-mute">
                    {t("startup.allUsers")}
                  </span>
                )}
                {item.list === "folder" && (
                  <span className="shrink-0 rounded-[3px] border border-line px-1.5 py-px text-[11px] font-normal text-mute">
                    {t("startup.folder")}
                  </span>
                )}
              </div>
              <div className="truncate text-[12px] text-mute" title={item.command}>
                {item.command}
              </div>
            </div>
            <Toggle
              on={item.enabled}
              onChange={(next) => void flip(item, next)}
              disabled={busy !== null}
              label={t("startup.toggle", { name: shortName(item.name) })}
            />
          </li>
        ))}
      </ul>
    </Panel>
  );
}
