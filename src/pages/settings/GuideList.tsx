// Walkthroughs: steps the user takes by hand, each with a link to the right
// page of Windows. The Defender walkthrough also shows Defender's live state.

import { useEffect, useState } from "react";
import { ArrowSquareOut, ShieldCheck, ShieldWarning } from "@phosphor-icons/react";
import type { DefenderState, Edition, Guide } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { Chip } from "../../ui";

export default function GuideList({ guides }: { guides: Guide[] }) {
  const { t, loc, why } = useI18n();
  const { api, say, snap } = useApp();
  const [defender, setDefender] = useState<DefenderState | null>(null);

  const hasDefender = guides.some((g) => g.id === "defender-guide");
  useEffect(() => {
    if (!hasDefender) return;
    let live = true;
    api
      .defenderState()
      .then((state) => live && setDefender(state))
      .catch(() => live && setDefender(null));
    return () => {
      live = false;
    };
  }, [api, hasDefender]);

  if (guides.length === 0) return null;

  const openLink = (uri: string) => {
    if (api.mode === "browser") say(t("guides.demo"));
    else
      api
        .openLink(uri)
        .catch((error) => say(t("guides.openFailed", { error: why(error) })));
  };

  return (
    <div className="mb-7">
      <h2 className="display mb-3 text-[13px] text-mute">
        {t("guides.title")}
      </h2>
      <div className="columns-grid items-start gap-y-3">
        {guides.map((g) => (
          <article key={g.id} className="bg-panel p-5">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="text-[15px] font-medium">
                {loc(g.title)}
              </h3>
              <Chip title={t("guides.manualHint")}>
                {t("guides.manual")}
              </Chip>
            </div>
            <p className="mt-1 max-w-[720px] text-[13px] leading-relaxed text-mute">
              {loc(g.summary)}
            </p>
            {g.id === "defender-guide" && (
              <DefenderNow edition={snap.edition} state={defender} />
            )}
            <ol className="mt-4 space-y-3">
              {g.step.map((s, i) => (
                <li key={i} className="flex gap-3">
                  <span className="display w-5 shrink-0 text-[15px] text-lime">
                    {i + 1}
                  </span>
                  <div className="min-w-0">
                    <p className="max-w-[680px] text-[13px] leading-relaxed">
                      {loc(s.text)}
                    </p>
                    {s.link && (
                      <button
                        type="button"
                        onClick={() => openLink(s.link!.uri)}
                        className="mt-1.5 inline-flex items-center gap-1.5 text-[13px] font-medium text-lime hover:underline"
                      >
                        <ArrowSquareOut size={15} />{" "}
                        {loc(s.link.label)}
                      </button>
                    )}
                  </div>
                </li>
              ))}
            </ol>
          </article>
        ))}
      </div>
    </div>
  );
}

/** Defender's current state, read live, above the walkthrough steps. */
function DefenderNow({ edition, state }: { edition: Edition; state: DefenderState | null }) {
  const { t } = useI18n();
  if (!state || (state.tamper_protection === null && state.real_time === null)) {
    return (
      <p className="mt-3 border border-line px-3 py-2 text-[12px] text-mute">
        {t("defender.now")}: {t(`edition.${edition}`)} · {t("defender.unread")}
      </p>
    );
  }
  const flag = (on: boolean | null, onText: string, offText: string) =>
    on === null ? (
      <span className="text-mute">{t("defender.unread")}</span>
    ) : on ? (
      <span className="inline-flex items-center gap-1 text-fg">
        <ShieldCheck size={14} className="text-lime" weight="fill" /> {onText}
      </span>
    ) : (
      <span className="inline-flex items-center gap-1 text-warn">
        <ShieldWarning size={14} weight="fill" /> {offText}
      </span>
    );
  return (
    <p className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1 border border-line px-3 py-2 text-[12px]">
      <span className="text-mute">{t("defender.now")}:</span>
      <span className="text-fg">{t(`edition.${edition}`)}</span>
      {flag(state.tamper_protection, t("defender.tamperOn"), t("defender.tamperOff"))}
      {flag(state.real_time, t("defender.realtimeOn"), t("defender.realtimeOff"))}
    </p>
  );
}
