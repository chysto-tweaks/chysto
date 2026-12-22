// Settings: the presets, every setting of the chosen section (or what the
// search found), the walkthroughs, and the summary on the right.

import { useMemo } from "react";
import { Warning } from "@phosphor-icons/react";
import type { Category } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import GuideList from "./GuideList";
import PresetCards from "./PresetCards";
import SidePanel from "./SidePanel";
import TweakList from "./TweakList";

export default function SettingsPage({ tab, query }: { tab: Category; query: string }) {
  const { t, loc } = useI18n();
  const { snap } = useApp();
  const tweaks = snap.tweaks;

  // Search looks through both languages, so "defender" finds it in either one.
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return q
      ? tweaks.filter((x) =>
          (x.title.uk + x.title.en + x.description.uk + x.description.en)
            .toLowerCase()
            .includes(q),
        )
      : tweaks.filter((x) => x.category === tab);
  }, [tweaks, query, tab]);

  // Walkthroughs live in the expert tab and can be found by search like tweaks.
  const shownGuides = useMemo(() => {
    const guides = snap.guides;
    const q = query.trim().toLowerCase();
    if (!q) return tab === "expert" ? guides : [];
    return guides.filter((g) =>
      [g.title, g.summary, ...g.step.map((s) => s.text)]
        .map((text) => text.uk + text.en)
        .join("")
        .toLowerCase()
        .includes(q),
    );
  }, [snap, query, tab]);

  const recommended =
    snap.recommended &&
    snap.presets.find((p) => p.id === snap.recommended!.preset);
  const gpu = snap.hardware?.gpus[0];
  const hardwareParts = snap.hardware
    ? [
        snap.hardware.cpu,
        gpu &&
          (gpu.memory_gb
            ? t("hw.gpuMemory", { name: gpu.name, n: gpu.memory_gb })
            : gpu.name),
        snap.hardware.ram_gb > 0 && t("hw.ram", { n: snap.hardware.ram_gb }),
        snap.hardware.laptop && t("hw.laptop"),
      ].filter((part): part is string => Boolean(part))
    : [];

  return (
    <>
      <section className="scroll-area flex-1 px-8 py-7">
        {query ? (
          <h1 className="display mb-6 text-[26px]">
            {t("search.found", {
              n: shown.length + shownGuides.length,
            })}
          </h1>
        ) : tab === "expert" ? (
          <div className="mb-7 flex gap-4 border border-danger/40 bg-danger/5 p-5">
            <Warning
              size={28}
              className="shrink-0 text-danger"
              weight="fill"
            />
            <div>
              <h1 className="display text-[22px] text-danger">
                {t("expert.title")}
              </h1>
              <p className="mt-1 max-w-[640px] text-[13px] leading-relaxed text-mute">
                {t("expert.body")}
              </p>
            </div>
          </div>
        ) : (
          <>
            <div className="mb-5 flex flex-wrap items-center gap-x-4 gap-y-2">
              <h1 className="display text-[26px]">{t("sets.title")}</h1>
              <div className="flex gap-1.5">
                <span className="bg-panel px-2.5 py-1 text-[12px] text-mute">
                  {t("sets.build", {
                    edition: t(`edition.${snap.edition}`),
                    build: snap.build,
                  })}
                </span>
                <span className="bg-panel px-2.5 py-1 text-[12px] text-mute">
                  {t("sets.onCount", {
                    on: tweaks.filter((x) => x.state === "on").length,
                    total: tweaks.length,
                  })}
                </span>
              </div>
            </div>
            {hardwareParts.length > 0 && (
              <p className="mb-5 text-[13px] leading-relaxed text-mute">
                <span className="text-fg">{t("hw.label")}</span>{" "}
                {hardwareParts.join(" · ")}.
                {recommended && (
                  <>
                    {" "}
                    {t("hw.recommend")}{" "}
                    <span className="text-lime">
                      {t("common.quote", {
                        text: loc(recommended.title),
                      })}
                    </span>
                    : {t(`reason.${snap.recommended!.reason}`)}.
                  </>
                )}
              </p>
            )}
            <PresetCards recommendedId={recommended ? recommended.id : undefined} />
          </>
        )}

        {shown.length === 0 && shownGuides.length === 0 && (
          <p className="text-mute">{t("search.empty")}</p>
        )}
        <TweakList tweaks={shown} searching={query !== ""} />
        <GuideList guides={shownGuides} />
      </section>

      <SidePanel />
    </>
  );
}
