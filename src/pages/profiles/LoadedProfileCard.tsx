// A profile opened from a file: what is in it, before it is taken.

import { Warning } from "@phosphor-icons/react";
import type { LoadedProfile } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { shortName } from "../../lib/format";
import { SkewButton } from "../../ui";

export default function LoadedProfileCard({ profile: loaded }: { profile: LoadedProfile }) {
  const i18n = useI18n();
  const { t } = i18n;
  const { titles, apps, profiles } = useApp();
  const { titleOf } = titles;
  return (
    <div className="max-w-[760px] border border-lime/40 p-5">
      <h2 className="display text-[19px]">
        {loaded.name || t("profiles.unnamed")}
      </h2>
      <p className="mt-1 text-[13px] text-mute">
        {t("profiles.saved", { date: i18n.date(loaded.created) })} ·{" "}
        {t("profiles.tweaks", { n: loaded.tweaks.length })} ·{" "}
        {t("profiles.apps", { n: loaded.apps.length })}
      </p>
      {loaded.apps.length > 0 && (
        <p className="mt-3 text-[13px] text-mute">
          <span className="text-fg">{t("profiles.appsLabel")}</span>{" "}
          {loaded.apps.map(apps.appName).join(", ")}
        </p>
      )}
      {loaded.dns && (
        <p className="mt-3 text-[13px] text-mute">
          {t(loaded.dns.encrypted ? "profiles.dnsEncrypted" : "profiles.dns", {
            name: t(`dns.${loaded.dns.choice}`),
          })}
        </p>
      )}
      {loaded.startup_off.length > 0 && (
        <p className="mt-3 text-[13px] text-mute">
          {t("profiles.startupOff", {
            list: loaded.startup_off.map(shortName).join(", "),
          })}
        </p>
      )}
      {loaded.danger.length > 0 && (
        <p className="mt-3 flex gap-2 text-[13px] text-danger">
          <Warning size={18} weight="fill" className="shrink-0" />
          <span>
            {t("profiles.danger", {
              list: loaded.danger.map(titleOf).join(", "),
            })}
          </span>
        </p>
      )}
      {loaded.unsupported.length > 0 && (
        <p className="mt-3 text-[13px] text-mute">
          {t("profiles.unsupported", {
            list: loaded.unsupported.map(titleOf).join(", "),
          })}
        </p>
      )}
      {loaded.unknown_tweaks.length + loaded.unknown_apps.length >
        0 && (
        <p className="mt-3 text-[13px] text-mute">
          {t("profiles.unknown", {
            list: [
              ...loaded.unknown_tweaks,
              ...loaded.unknown_apps,
            ].join(", "),
          })}
        </p>
      )}
      <div className="mt-5 flex items-center gap-5 px-2">
        <SkewButton onClick={() => profiles.takeProfile(loaded)}>
          {t("profiles.take")}
        </SkewButton>
        <button
          type="button"
          onClick={() => profiles.setLoaded(null)}
          className="text-[13px] text-mute hover:text-fg"
        >
          {t("common.cancel")}
        </button>
      </div>
    </div>
  );
}
