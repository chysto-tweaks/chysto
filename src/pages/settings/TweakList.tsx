// Settings grouped as the catalog groups them, each with its switch.

import { ArrowsClockwise } from "@phosphor-icons/react";
import type { Tweak } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { groupBy } from "../../lib/format";
import { Chip, RevBadge, Toggle } from "../../ui";

export default function TweakList({ tweaks, searching }: { tweaks: Tweak[]; searching: boolean }) {
  const i18n = useI18n();
  const { t } = i18n;
  return (
    <>
      {groupBy(tweaks, (x) => {
        const group = i18n.maybe(`group.${x.group}`) ?? x.group;
        return searching ? `${t(`tab.${x.category}`)} · ${group}` : group;
      }).map(([group, items]) => (
        <div key={group} className="mb-7">
          <h2 className="display mb-1 text-[13px] text-mute">
            {group}
          </h2>
          <div className="columns-grid">
            {items.map((x) => (
              <TweakRow key={x.id} tweak={x} />
            ))}
          </div>
        </div>
      ))}
    </>
  );
}

function TweakRow({ tweak: x }: { tweak: Tweak }) {
  const { t, loc } = useI18n();
  const { sel } = useApp();
  return (
    <div className="flex items-center gap-5 border-b border-line py-3">
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[15px] font-medium">
            {loc(x.title)}
          </span>
          {sel.wantedIds.has(x.id) && (
            <span
              className="h-1.5 w-1.5 rounded-full bg-lime"
              title={t("tweak.changed")}
            />
          )}
          <RevBadge rev={x.reversibility} />
          {x.risk === "advanced" && (
            <Chip title={t("tweak.carefulHint")}>
              {t("tweak.careful")}
            </Chip>
          )}
          {x.state === "partial" && (
            <Chip title={t("tweak.partialHint")}>
              {t("tweak.partial")}
            </Chip>
          )}
          {x.reboot && (
            <span
              className="flex items-center gap-1 text-[11px] text-mute"
              title={t("tweak.rebootHint")}
            >
              <ArrowsClockwise size={13} />{" "}
              {t("tweak.reboot")}
            </span>
          )}
        </div>
        <p className="mt-0.5 text-[13px] text-mute">
          {x.error
            ? t("tweak.readError", { error: x.error })
            : x.supported
              ? loc(x.description)
              : `${t(`tweak.unavailable.${x.unavailable ?? "build"}`)} ${loc(x.description)}`}
        </p>
      </div>
      <Toggle
        on={sel.isOn(x)}
        onChange={(next) => sel.requestTweak(x, next)}
        label={loc(x.title)}
        danger={x.risk === "danger"}
        disabled={!x.supported || x.error !== null}
      />
    </div>
  );
}
