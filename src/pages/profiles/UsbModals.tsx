// The clean-install drive: its options, and the question when the drive
// already holds an answer file.

import { Usb, Warning } from "@phosphor-icons/react";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { Modal, SkewButton } from "../../ui";

export function UsbModal() {
  const { t } = useI18n();
  const { snap, sel, apps, profiles } = useApp();
  const { usb, setUsb, usbBusy, makeUsb } = profiles;
  return (
    <Modal
      open={usb !== null}
      title={t("usb.title")}
      onClose={() => !usbBusy && setUsb(null)}
      footer={
        <>
          <button type="button" onClick={() => setUsb(null)} disabled={usbBusy} className="text-[13px] text-mute hover:text-fg">
            {t("common.cancel")}
          </button>
          <SkewButton onClick={() => void makeUsb(null, false)} disabled={usbBusy || !usb?.user.trim()}>
            <Usb size={16} weight="bold" /> {t(usbBusy ? "usb.writing" : "usb.write")}
          </SkewButton>
        </>
      }
    >
      {usb && (
        <div className="text-[13px]">
          <ol className="mb-5 list-decimal space-y-1.5 pl-5 leading-relaxed text-mute">
            <li>{t("usb.step1")}</li>
            <li>{t("usb.step2")}</li>
            <li>{t("usb.step3")}</li>
          </ol>
          <p className="mb-4 text-mute">
            {t("usb.carries", { tweaks: snap.tweaks.filter(sel.isOn).length, apps: apps.saved.length })}
          </p>
          <div className="mb-4 grid grid-cols-2 gap-2" role="radiogroup" aria-label={t("usb.region")}>
            {(["ukraine", "united_states"] as const).map((region) => (
              <button
                key={region}
                type="button"
                role="radio"
                aria-checked={usb.region === region}
                onClick={() => setUsb({ ...usb, region })}
                className={`skew h-10 px-4 transition-colors ${usb.region === region ? "bg-lime text-onlime" : "bg-raised hover:bg-[#2a2a2a]"}`}
              >
                <span className="unskew display block text-[13px]">{t(`usb.region.${region}`)}</span>
              </button>
            ))}
          </div>
          <label className="mb-1 block text-mute">{t("usb.user")}</label>
          <label className="field field-ink mb-4 flex h-9 items-center px-3">
            <input
              value={usb.user}
              onChange={(e) => setUsb({ ...usb, user: e.target.value })}
              maxLength={20}
              aria-label={t("usb.user")}
              className="w-full bg-transparent text-[14px] text-fg"
            />
          </label>
          <label className="mb-1 block text-mute">{t("usb.password")}</label>
          <label className="field field-ink flex h-9 items-center px-3">
            <input
              type="password"
              value={usb.password}
              onChange={(e) => setUsb({ ...usb, password: e.target.value })}
              aria-label={t("usb.password")}
              autoComplete="new-password"
              className="w-full bg-transparent text-[14px] text-fg"
            />
          </label>
          <p className="mt-2 flex gap-2 text-[12px] text-warn">
            <Warning size={16} weight="fill" className="shrink-0" /> {t("usb.passwordNote")}
          </p>
          <label className="mt-4 flex items-center gap-3">
            <input
              type="checkbox"
              checked={usb.apps}
              onChange={(e) => setUsb({ ...usb, apps: e.target.checked })}
              className="h-4 w-4 accent-[#C6F432]"
            />
            <span>{t("usb.apps")}</span>
          </label>
        </div>
      )}
    </Modal>
  );
}

export function UsbReplaceModal() {
  const { t } = useI18n();
  const { usbReplace, setUsbReplace, makeUsb } = useApp().profiles;
  return (
    <Modal
      open={usbReplace !== null}
      title={t("usb.replaceTitle")}
      onClose={() => setUsbReplace(null)}
      footer={
        <>
          <button type="button" onClick={() => setUsbReplace(null)} className="text-[13px] text-mute hover:text-fg">
            {t("common.cancel")}
          </button>
          <SkewButton onClick={() => void makeUsb(usbReplace, true)}>{t("usb.replace")}</SkewButton>
        </>
      }
    >
      <p className="text-[14px] leading-relaxed">{t("usb.replaceText", { path: usbReplace ?? "" })}</p>
    </Modal>
  );
}
