// The Apps page's dialogs: confirm the installation, follow it, and update
// what winget can update.

import { ArrowsClockwise, Check, DownloadSimple, Warning } from "@phosphor-icons/react";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { Modal, SkewButton } from "../../ui";

export function InstallConfirmModal() {
  const { t } = useI18n();
  const { snap, apps } = useApp();
  const { installConfirm, setInstallConfirm, picked } = apps;
  return (
    <Modal
      open={installConfirm}
      title={t("install.confirmTitle")}
      onClose={() => setInstallConfirm(false)}
      footer={
        <>
          <button
            type="button"
            onClick={() => setInstallConfirm(false)}
            className="text-[13px] text-mute hover:text-fg"
          >
            {t("common.cancel")}
          </button>
          <SkewButton onClick={apps.startInstall}>
            <DownloadSimple size={15} weight="bold" />{" "}
            {t("install.count", { n: picked.length })}
          </SkewButton>
        </>
      }
    >
      <div className="space-y-4">
        <div className="flex flex-wrap gap-1.5">
          {picked.map((a) => (
            <span key={a.id} className="bg-raised px-2.5 py-1 text-[13px]">
              {a.name}
            </span>
          ))}
        </div>
        <p className="text-[13px] leading-relaxed text-mute">
          {t("install.terms")}
        </p>
        {snap.trial && (
          <p className="flex gap-2 border border-warn/40 p-3 text-[13px] text-warn">
            <Warning size={18} weight="fill" className="shrink-0" />
            {t("install.real")}
          </p>
        )}
      </div>
    </Modal>
  );
}

export function UpdatesModal() {
  const { t, why } = useI18n();
  const { updates, setUpdates, updatingApps, runUpdates } = useApp().apps;
  return (
    <Modal
      open={updates !== null}
      title={t("updates.title")}
      onClose={() => !updatingApps && setUpdates(null)}
      footer={
        updates?.phase === "list" && updates.items.length > 0 ? (
          <>
            <button type="button" onClick={() => setUpdates(null)} className="text-[13px] text-mute hover:text-fg">
              {t("common.cancel")}
            </button>
            <SkewButton onClick={() => runUpdates(updates.items)}>
              <ArrowsClockwise size={15} weight="bold" /> {t("updates.run", { n: updates.items.length })}
            </SkewButton>
          </>
        ) : (
          <SkewButton tone="ghost" disabled={updatingApps} onClick={() => setUpdates(null)}>
            {t(updatingApps ? "install.wait" : "common.close")}
          </SkewButton>
        )
      }
    >
      {updates?.phase === "loading" && <p className="text-[14px] text-mute">{t("updates.loading")}</p>}
      {updates?.phase === "list" &&
        (updates.items.length === 0 ? (
          <p className="text-[14px]">{t("updates.none")}</p>
        ) : (
          <div className="space-y-4">
            <ul>
              {updates.items.map((u) => (
                <li key={u.id} className="flex items-baseline gap-4 border-b border-line py-2 text-[13px]">
                  <span className="min-w-0 flex-1 truncate" title={u.id}>
                    {u.name}
                  </span>
                  <span className="shrink-0 whitespace-nowrap text-mute">
                    {u.from} <span className="text-lime">→</span> <span className="text-fg">{u.to}</span>
                  </span>
                </li>
              ))}
            </ul>
            <p className="text-[13px] leading-relaxed text-mute">{t("updates.terms")}</p>
          </div>
        ))}
      {updates?.phase === "running" && (
        <div className="space-y-3">
          <p className="text-[14px]">{t("updates.running", { n: updates.count })}</p>
          <p className="min-h-[20px] break-words text-[13px] text-mute">{updates.line}</p>
        </div>
      )}
      {updates?.phase === "done" && (
        <div className="space-y-3">
          <p className="text-[14px] text-lime">{t("updates.done")}</p>
          {updates.message && <p className="break-words text-[13px] text-mute">{updates.message}</p>}
        </div>
      )}
      {updates?.phase === "failed" && <p className="text-[14px] text-danger">{t("updates.failed", { error: why(updates.error) })}</p>}
    </Modal>
  );
}

export function InstallProgressModal() {
  const { t } = useI18n();
  const { install, setInstall, installing, appName } = useApp().apps;
  return (
    <Modal
      open={install !== null}
      title={t(installing ? "install.running" : "install.finished")}
      onClose={() => !installing && setInstall(null)}
      footer={
        <SkewButton
          tone="ghost"
          disabled={installing}
          onClick={() => setInstall(null)}
        >
          {t(installing ? "install.wait" : "common.close")}
        </SkewButton>
      }
    >
      {install && (
        <div className="space-y-4">
          <ul>
            {install.ids.map((id) => {
              const state = install.status[id];
              return (
                <li
                  key={id}
                  className="border-b border-line py-2 last:border-0"
                >
                  <div className="flex items-center gap-3 text-[14px]">
                    <span className="flex-1">{appName(id)}</span>
                    <span
                      className={`flex items-center gap-1.5 text-[12px] ${
                        state === "failed"
                          ? "text-danger"
                          : state === "waiting"
                            ? "text-mute"
                            : "text-lime"
                      }`}
                    >
                      {state === "started" && (
                        <ArrowsClockwise
                          size={14}
                          className="animate-spin"
                        />
                      )}
                      {(state === "installed" ||
                        state === "already_installed") && (
                        <Check size={14} weight="bold" />
                      )}
                      {state === "failed" && (
                        <Warning size={14} weight="fill" />
                      )}
                      {t(`appStatus.${state}`)}
                    </span>
                  </div>
                  {install.messages[id] && (
                    <p className="mt-1 break-words text-[12px] text-mute">
                      {install.messages[id]}
                    </p>
                  )}
                </li>
              );
            })}
          </ul>
          <p className="text-[13px] leading-relaxed text-mute">
            {t(
              installing
                ? "install.keepOpen"
                : Object.values(install.status).includes("failed")
                  ? "install.someFailed"
                  : "install.allDone",
            )}
          </p>
        </div>
      )}
    </Modal>
  );
}
