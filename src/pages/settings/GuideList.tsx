// Walkthroughs: steps the user takes by hand, each with a link to the right
// page of Windows.

import { ArrowSquareOut } from "@phosphor-icons/react";
import type { Guide } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { Chip } from "../../ui";

export default function GuideList({ guides }: { guides: Guide[] }) {
  const { t, loc, why } = useI18n();
  const { api, say } = useApp();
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
