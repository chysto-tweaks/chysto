// Profiles: save the current state to a file, open one, or write it to a
// clean-install drive.

import { DownloadSimple, UploadSimple, Usb } from "@phosphor-icons/react";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { SkewButton } from "../../ui";
import LoadedProfileCard from "./LoadedProfileCard";

export default function ProfilesPage() {
  const { t } = useI18n();
  const { snap, sel, apps, profiles } = useApp();
  const savedNames = apps.saved.map((a) => a.name);
  return (
    <section className="scroll-area flex-1 px-8 py-7">
      <h1 className="display mb-2 text-[26px]">
        {t("profiles.title")}
      </h1>
      <p className="mb-6 max-w-[640px] text-[13px] leading-relaxed text-mute">
        {t("profiles.intro")}
      </p>
      <div className="mb-3 grid max-w-[760px] grid-cols-2 gap-3">
        <div className="bg-panel p-5">
          <h2 className="display flex items-center gap-2.5 text-[16px]">
            <DownloadSimple size={22} className="text-lime" />{" "}
            {t("profiles.save")}
          </h2>
          <p className="mt-1.5 text-[13px] text-mute">
            {t("profiles.tweaks", { n: snap.tweaks.filter(sel.isOn).length })} ·{" "}
            {t("profiles.apps", { n: apps.saved.length })}{" "}
            {t("profiles.appsNote")}
          </p>
          {apps.saved.length > 0 && (
            <p className="mt-1 line-clamp-2 text-[12px] text-mute" title={savedNames.join(", ")}>
              {savedNames.join(", ")}
            </p>
          )}
          <p className="mt-1 text-[12px] text-mute">{t("profiles.extrasNote")}</p>
          <label className="field field-ink mt-4 flex h-9 items-center px-3">
            <input
              value={profiles.profileName}
              onChange={(e) => profiles.setProfileName(e.target.value)}
              maxLength={60}
              aria-label={t("profiles.name")}
              className="w-full bg-transparent text-[14px] text-fg"
            />
          </label>
          <div className="mt-4 px-2">
            <SkewButton onClick={profiles.saveProfile}>
              {t("profiles.saveButton")}
            </SkewButton>
          </div>
        </div>
        <div className="bg-panel p-5">
          <h2 className="display flex items-center gap-2.5 text-[16px]">
            <UploadSimple size={22} className="text-lime" />{" "}
            {t("profiles.open")}
          </h2>
          <p className="mt-1.5 text-[13px] leading-relaxed text-mute">
            {t("profiles.openIntro")}
          </p>
          <div className="mt-4 px-2">
            <SkewButton tone="ghost" onClick={profiles.openProfile}>
              {t("profiles.pick")}
            </SkewButton>
          </div>
        </div>
      </div>
      <div className="mb-8 flex max-w-[760px] items-center gap-5 bg-panel p-5">
        <Usb size={26} className="shrink-0 text-lime" />
        <div className="min-w-0 flex-1">
          <h2 className="display text-[16px]">{t("usb.title")}</h2>
          <p className="mt-1 text-[13px] leading-relaxed text-mute">{t("usb.intro")}</p>
        </div>
        <div className="px-2">
          <SkewButton tone="ghost" onClick={profiles.startUsb}>
            {t("usb.open")}
          </SkewButton>
        </div>
      </div>

      {profiles.loaded && <LoadedProfileCard profile={profiles.loaded} />}
    </section>
  );
}
