// The DNS servers of every adapter, one shared choice, and encryption (DoH).

import { useEffect, useState } from "react";
import { Globe, LockKey } from "@phosphor-icons/react";
import type { DnsChoice, DnsView } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { Toggle } from "../../ui";
import Panel from "./Panel";

const CHOICES: DnsChoice[] = ["automatic", "cloudflare", "quad9", "adguard"];
const DNS_SHOWN: Record<DnsChoice, string> = {
  automatic: "DHCP",
  cloudflare: "1.1.1.1 · 1.0.0.1",
  quad9: "9.9.9.9 · 149.112.112.112",
  adguard: "94.140.14.14 · 94.140.15.15",
};

export default function DnsPanel() {
  const { t, why } = useI18n();
  const { api, say, setJournal } = useApp();
  const [views, setViews] = useState<DnsView[] | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  const load = () =>
    api.dnsState().then(
      (found) => {
        setViews(found);
        setError(null);
      },
      (e) => setError(e),
    );
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api]);

  // Every adapter gets the same servers, so one shared choice is shown.
  const choices = new Set(views?.map((v) => v.choice));
  const current = choices.size === 1 ? [...choices][0] : null;
  const encrypted = !!views?.length && views.every((v) => v.encrypted);
  const canEncrypt = current !== null && current !== "automatic";

  const choose = async (choice: DnsChoice) => {
    if (choice === current) return;
    setBusy(true);
    try {
      // A new provider keeps the encryption as it was.
      const recorded = await api.setDns(choice, choice !== "automatic" && encrypted);
      setJournal(recorded.journal);
      await load();
      say(t("dns.done", { name: t(`dns.${choice}`) }));
    } catch (e) {
      say(t("dns.failed", { error: why(e) }));
    } finally {
      setBusy(false);
    }
  };

  const encrypt = async (on: boolean) => {
    if (!current) return;
    setBusy(true);
    try {
      const recorded = await api.setDns(current, on);
      setJournal(recorded.journal);
      await load();
      say(t(on ? "dns.encryptOn" : "dns.encryptOff"));
    } catch (e) {
      say(t("dns.failed", { error: why(e) }));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Panel
      icon={Globe}
      title={t("dns.title")}
      sub={
        views
          ? views.length === 0
            ? t("dns.noAdapters")
            : views.map((v) => v.interface.name).join(" · ")
          : error
            ? t("dns.loadFailed", { error: why(error) })
            : t("common.loading")
      }
    >
      <p className="mb-3 text-[12px] leading-relaxed text-mute">{t("dns.note")}</p>
      <div className="grid grid-cols-2 gap-2">
        {CHOICES.map((choice) => {
          const active = current === choice;
          return (
            <button
              key={choice}
              type="button"
              disabled={busy || !views || views.length === 0}
              onClick={() => void choose(choice)}
              aria-pressed={active}
              className={`skew px-4 py-2.5 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${
                active ? "bg-lime text-onlime" : "bg-raised hover:bg-[#2a2a2a]"
              }`}
            >
              <span className="unskew block">
                <span className="display block text-[14px]">{t(`dns.${choice}`)}</span>
                <span className={`block text-[11px] ${active ? "opacity-70" : "text-mute"}`}>
                  {choice === "adguard" ? t("dns.adguardNote") : DNS_SHOWN[choice]}
                </span>
              </span>
            </button>
          );
        })}
      </div>
      <div className="mt-3 flex items-start gap-4 border-t border-line pt-3">
        <LockKey size={20} className={`mt-0.5 shrink-0 ${encrypted ? "text-lime" : "text-mute"}`} />
        <div className="min-w-0 flex-1">
          <div className="text-[14px] font-medium">{t("dns.encrypt")}</div>
          <div className="text-[12px] leading-relaxed text-mute">
            {t(canEncrypt ? "dns.encryptNote" : "dns.encryptNeedsChoice")}
          </div>
        </div>
        <Toggle
          on={encrypted}
          disabled={busy || !canEncrypt}
          onChange={(on) => void encrypt(on)}
          label={t("dns.encrypt")}
        />
      </div>
      {views && current === null && views.length > 0 && (
        <p className="mt-3 text-[12px] text-warn">
          {t("dns.custom", {
            list: views
              .flatMap((v) => v.servers.flatMap(([, s]) => s ?? []))
              .join(", "),
          })}
        </p>
      )}
    </Panel>
  );
}
