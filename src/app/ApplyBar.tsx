// The bar at the bottom: the version, what is ready, and Apply or Install.

import { DownloadSimple, Play } from "@phosphor-icons/react";
import { version } from "../../package.json";
import { useI18n } from "../i18n";
import { SkewButton } from "../ui";
import { useApp } from "./AppContext";

export default function ApplyBar() {
  const { t } = useI18n();
  const { api, snap, page, sel, apps, onInstall } = useApp();
  const onApps = page === "apps";
  const tweaks = snap.tweaks;
  const { steps, summary } = sel;
  const modeLabel = t(
    api.mode === "browser"
      ? "mode.browser"
      : snap.trial
        ? "mode.trial"
        : "mode.windows",
  );

  const status = onApps
    ? apps.picked.length === 0
      ? {
          title: t("status.noApps"),
          sub: apps.installed
            ? t("status.installedCount", {
                here: apps.installedHere,
                total: snap.apps.length,
              })
            : apps.installedError
              ? t("status.listFailed")
              : t("status.listLoading"),
        }
      : {
          title: t("status.readyInstall"),
          sub: `${t("profiles.apps", { n: apps.picked.length })} · ${t("status.viaWinget")}`,
        }
    : sel.wanted.length === 0
      ? {
          title: t("status.noChanges"),
          sub: t("status.onOf", {
            on: tweaks.filter((x) => x.state === "on").length,
            n: tweaks.length,
          }),
        }
      : {
          title: t("status.readyApply"),
          sub: [
            t("preset.count", { n: steps.length }),
            summary && t("status.systemWrites", { n: summary.changes }),
            summary?.reinstallable &&
              t("status.reinstall", { n: summary.reinstallable }),
            summary?.irreversible &&
              t("status.noRollback", { n: summary.irreversible }),
          ]
            .filter(Boolean)
            .join(" · "),
        };

  return (
    <footer className="flex h-[84px] shrink-0 items-center gap-8 border-t border-line px-8">
      <div className="bg-panel px-4 py-2.5">
        <div className="display text-[13px]">v{version}</div>
        <div className="text-[12px] text-mute">
          {modeLabel}
          {onInstall && (
            <>
              {" · "}
              <button
                type="button"
                onClick={onInstall}
                className="text-lime hover:underline"
              >
                {t("app.install")}
              </button>
            </>
          )}
        </div>
      </div>
      <div className="min-w-0 flex-1">
        <div className="display text-[16px]">{status.title}</div>
        <div className="truncate text-[13px] text-mute">{status.sub}</div>
      </div>
      <div className="pr-3">
        {onApps ? (
          <SkewButton
            size="lg"
            disabled={apps.picked.length === 0 || apps.installing}
            onClick={() => apps.setInstallConfirm(true)}
          >
            <DownloadSimple size={20} weight="bold" /> {t("action.install")}
          </SkewButton>
        ) : (
          <SkewButton
            size="lg"
            disabled={steps.length === 0}
            onClick={() => sel.setReview(true)}
          >
            <Play size={20} weight="fill" /> {t("action.apply")}
          </SkewButton>
        )}
      </div>
    </footer>
  );
}
