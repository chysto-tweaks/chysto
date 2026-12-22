// The bars under the header: a newer CHYSTO, and settings Windows turned back.

import { useState } from "react";
import { ArrowsClockwise, Warning, X } from "@phosphor-icons/react";
import { useI18n } from "../i18n";
import { SkewButton } from "../ui";
import { useApp } from "./AppContext";

export function UpdateBanner() {
  const { t } = useI18n();
  const { newer, error, updating, install, close } = useApp().update;
  if (!newer) return null;
  return (
    <div className="flex shrink-0 items-center gap-4 bg-lime px-8 py-2.5 text-onlime">
      <ArrowsClockwise size={18} weight="bold" />
      <span className="display text-[14px]">{t("update.available", { version: newer.version })}</span>
      {error ? (
        <span className="flex min-w-0 flex-1 items-center gap-2 text-[13px] font-medium" role="alert" title={error}>
          <Warning size={16} weight="fill" className="shrink-0" />
          <span className="truncate">{error}</span>
        </span>
      ) : newer.notes && (
        <span className="min-w-0 flex-1 truncate text-[13px] opacity-75" title={newer.notes}>
          {newer.notes.split("\n").find((line) => line.trim() && !line.startsWith("#"))}
        </span>
      )}
      <button
        type="button"
        onClick={() => void install()}
        disabled={updating}
        className="skew ml-auto h-8 bg-ink px-4 text-fg transition hover:brightness-125 disabled:opacity-50"
      >
        <span className="unskew display inline-flex text-[13px]">
          {t(updating ? "update.working" : "update.install")}
        </span>
      </button>
      <button type="button" aria-label={t("common.close")} onClick={close} className="opacity-70 hover:opacity-100">
        <X size={18} weight="bold" />
      </button>
    </div>
  );
}

/** The watch's bar, until applied again or closed. */
export function DriftBanner() {
  const { t } = useI18n();
  const { snap, titles, sel } = useApp();
  const [closed, setClosed] = useState(false);
  if (snap.drifted.length === 0 || closed) return null;
  return (
    <div className="flex shrink-0 items-center gap-4 border-b border-warn/40 bg-warn/10 px-8 py-2.5">
      <Warning size={18} weight="fill" className="shrink-0 text-warn" />
      <span className="min-w-0 flex-1 truncate text-[13px]">
        <span className="font-medium text-warn">{t("drift.title", { n: snap.drifted.length })}</span>{" "}
        <span className="text-mute">{snap.drifted.map(titles.titleOf).join(", ")}</span>
      </span>
      <SkewButton onClick={() => void sel.reapply()} disabled={sel.busy}>
        {t("drift.apply")}
      </SkewButton>
      <button type="button" aria-label={t("common.close")} onClick={() => setClosed(true)} className="text-mute hover:text-fg">
        <X size={18} weight="bold" />
      </button>
    </div>
  );
}
