// The row of preset cards, the last one being "Custom".

import { Star } from "@phosphor-icons/react";
import { useApp } from "../../app/AppContext";
import { CUSTOM_PRESET } from "../../data";
import { useI18n } from "../../i18n";
import { PRESET_ART, PRESET_GLYPH } from "../../lib/presets";
import { Mark } from "../../ui";

export default function PresetCards({ recommendedId }: { recommendedId?: string }) {
  const { t, loc } = useI18n();
  const { snap, sel } = useApp();
  const cards = [
    ...snap.presets.map((p) => ({
      id: p.id,
      label: loc(p.title),
      count: p.tweaks.length as number | null,
    })),
    {
      id: CUSTOM_PRESET,
      label: t("preset.custom"),
      count: null,
    },
  ];
  return (
    <div className="mb-8 grid grid-cols-5 gap-2 px-2">
      {cards.map((p) => {
        const active = sel.preset === p.id;
        const art = PRESET_ART[p.id];
        const Glyph = PRESET_GLYPH[p.id];
        // A card with its own banner keeps the picture readable when
        // chosen: a lime frame instead of a lime fill.
        const filled = active && !art;
        return (
          <button
            key={p.id}
            type="button"
            onClick={() => sel.choosePreset(p.id)}
            aria-pressed={active}
            className={`group skew relative h-[88px] overflow-hidden text-left transition-colors min-[1500px]:h-[104px] ${
              filled
                ? "bg-lime text-onlime"
                : art
                  ? "bg-panel text-fg"
                  : "bg-panel text-fg hover:bg-raised"
            }`}
          >
            {art ? (
              <>
                <span className="unskew absolute -inset-x-4 inset-y-0">
                  <img
                    src={art}
                    alt=""
                    draggable={false}
                    className={`preset-art absolute right-0 top-1/2 h-[118%] w-auto max-w-none -translate-y-1/2 transition-opacity ${
                      active
                        ? "opacity-100"
                        : "opacity-70 group-hover:opacity-100"
                    }`}
                  />
                </span>
                {active && (
                  <span className="absolute inset-0 border-2 border-lime" />
                )}
              </>
            ) : Glyph ? (
              <Glyph
                weight="duotone"
                className={`unskew absolute -right-1 top-1/2 h-[78px] w-[78px] -translate-y-1/2 ${
                  active ? "opacity-30" : "opacity-[0.12]"
                }`}
              />
            ) : (
              <Mark
                className={`absolute -right-1 top-1/2 h-[92px] w-[92px] -translate-y-1/2 ${
                  active ? "opacity-15" : "opacity-[0.06]"
                }`}
              />
            )}
            <span className="unskew relative block px-5">
              <span
                className={`display block text-[17px] leading-tight min-[1500px]:text-[19px] ${art && active ? "text-lime" : ""}`}
              >
                {p.label}
              </span>
              {p.count !== null && (
                <span
                  className={`flex items-center gap-1 whitespace-nowrap text-[11px] font-medium ${
                    filled
                      ? "opacity-70"
                      : art
                        ? "text-fg/70"
                        : "text-mute"
                  }`}
                >
                  {recommendedId === p.id && (
                    <span
                      title={t("preset.recommended")}
                      className={filled ? "" : "text-lime"}
                    >
                      <Star
                        size={12}
                        weight="fill"
                        aria-label={t("preset.recommended")}
                      />
                    </span>
                  )}
                  {t("preset.count", { n: p.count })}
                </span>
              )}
            </span>
          </button>
        );
      })}
    </div>
  );
}
