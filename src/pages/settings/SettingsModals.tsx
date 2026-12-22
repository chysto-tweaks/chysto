// The Settings page's dialogs: the exact changes before they are written,
// and the question a danger setting asks first.

import { Play, Warning } from "@phosphor-icons/react";
import type { Reversibility, Step } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { targetText, valueText } from "../../lib/format";
import { Modal, RevBadge, SkewButton } from "../../ui";

export function ReviewModal() {
  const { t } = useI18n();
  const { api, snap, sel, titles } = useApp();
  const { review, setReview, busy, steps, summary, turnOn, turnOff, skipped } = sel;
  const { titleOf, byId } = titles;
  return (
    <Modal
      open={review}
      title={t("review.title")}
      onClose={() => !busy && setReview(false)}
      footer={
        <>
          <button
            type="button"
            onClick={() => setReview(false)}
            className="text-[13px] text-mute hover:text-fg"
          >
            {t("common.cancel")}
          </button>
          <SkewButton disabled={busy || steps.length === 0} onClick={sel.apply}>
            <Play size={15} weight="fill" />{" "}
            {busy
              ? t("review.applying")
              : t("review.apply", { n: steps.length })}
          </SkewButton>
        </>
      }
    >
      <div className="space-y-5">
        <p className="text-[13px] leading-relaxed text-mute">
          {t("review.intro")}
        </p>
        <StepList
          title={t("side.on")}
          steps={turnOn}
          titleOf={titleOf}
          revOf={(id) => byId.get(id)?.reversibility}
        />
        <StepList title={t("side.off")} steps={turnOff} titleOf={titleOf} />
        {skipped.length > 0 && (
          <p className="text-[13px] text-mute">
            {t("review.skipped", { list: skipped.map(titleOf).join(", ") })}
          </p>
        )}
        {(summary?.irreversible ?? 0) > 0 && (
          <p className="flex gap-2 border border-danger/40 bg-danger/5 p-3 text-[13px] text-danger">
            <Warning size={18} weight="fill" className="shrink-0" />
            {t("review.irreversible", { n: summary?.irreversible ?? 0 })}
          </p>
        )}
        {snap.trial ? (
          <p className="border border-line p-3 text-[13px] text-mute">
            {t("review.trial")}
          </p>
        ) : (
          api.mode === "engine" && (
            <p className="border border-accent/40 p-3 text-[13px] text-fg">
              {t("review.real")}
            </p>
          )
        )}
        <p
          className={`text-[13px] ${snap.protection === "off" ? "text-warn" : "text-mute"}`}
        >
          {t(snap.trial ? "review.restoreTrial" : "review.restore")}{" "}
          {snap.protection !== "unknown" &&
            t(`review.protection.${snap.protection}`)}
        </p>
      </div>
    </Modal>
  );
}

export function ConfirmDangerModal() {
  const { t, loc } = useI18n();
  const { confirm, setConfirm, setTweak } = useApp().sel;
  return (
    <Modal
      open={confirm !== null}
      danger
      title={t("confirm.title")}
      onClose={() => setConfirm(null)}
      footer={
        <>
          <button
            type="button"
            onClick={() => setConfirm(null)}
            className="text-[13px] text-mute hover:text-fg"
          >
            {t("common.cancel")}
          </button>
          <SkewButton
            tone="danger"
            onClick={() => {
              if (confirm) setTweak(confirm, true);
              setConfirm(null);
            }}
          >
            {t("confirm.yes")}
          </SkewButton>
        </>
      }
    >
      {confirm && (
        <>
          <div className="mb-1 flex items-center gap-2">
            <span className="text-[16px] font-semibold">
              {loc(confirm.title)}
            </span>
            <RevBadge rev={confirm.reversibility} />
          </div>
          <p className="text-[13px] leading-relaxed text-mute">
            {loc(confirm.description)}
          </p>
        </>
      )}
    </Modal>
  );
}

/** The settings of one direction, each opening to its exact writes. */
function StepList({
  title,
  steps,
  titleOf,
  revOf,
}: {
  title: string;
  steps: Step[];
  titleOf: (id: string) => string;
  revOf?: (id: string) => Reversibility | undefined;
}) {
  const { t } = useI18n();
  if (steps.length === 0) return null;
  return (
    <div>
      <h3 className="display mb-1.5 text-[13px] text-mute">
        {title} <span className="text-lime">({steps.length})</span>
      </h3>
      <ul>
        {steps.map((step) => {
          const rev = revOf?.(step.tweak);
          return (
            <li key={step.tweak} className="border-b border-line last:border-0">
              <details>
                <summary className="flex cursor-pointer items-center gap-2 py-1.5 text-[14px] marker:content-none hover:text-lime">
                  <span className="flex-1">{titleOf(step.tweak)}</span>
                  {rev && <RevBadge rev={rev} />}
                  <span className="text-[12px] text-mute">
                    {t("journal.writes", { n: step.changes.length })}
                  </span>
                </summary>
                <ul className="mb-2 space-y-1.5 bg-ink p-3 font-mono text-[11px] leading-relaxed">
                  {step.changes.map((change) => (
                    <li key={targetText(t, change.target)}>
                      <span className="break-all text-mute">
                        {targetText(t, change.target)}
                      </span>
                      <br />
                      {valueText(t, change.before)}{" "}
                      <span className="text-lime">→</span>{" "}
                      {valueText(t, change.after)}
                    </li>
                  ))}
                </ul>
              </details>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
