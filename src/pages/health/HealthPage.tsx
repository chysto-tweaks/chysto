// The PC health page: battery wear, disks and devices Windows could not
// start. It only reads; nothing on this page changes the system.

import { useEffect, useState } from "react";
import {
  ArrowsClockwise,
  BatteryHigh,
  CheckCircle,
  Cpu,
  HardDrives,
  Warning,
} from "@phosphor-icons/react";
import type { Disk, Health as HealthData } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { SkewButton } from "../../ui";

export default function HealthPage() {
  const { t, why } = useI18n();
  const { api } = useApp();
  const [health, setHealth] = useState<HealthData | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [loading, setLoading] = useState(false);

  const load = async () => {
    setLoading(true);
    try {
      setHealth(await api.pcHealth());
      setError(null);
    } catch (e) {
      setError(e);
    } finally {
      setLoading(false);
    }
  };
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api]);

  return (
    <section className="scroll-area flex-1 px-8 py-7">
      <div className="mb-2 flex items-center gap-4">
        <h1 className="display text-[26px]">{t("health.title")}</h1>
        <div className="ml-auto px-2">
          <SkewButton tone="ghost" onClick={() => void load()} disabled={loading}>
            <ArrowsClockwise size={15} weight="bold" className={loading ? "animate-spin" : ""} />{" "}
            {t("health.refresh")}
          </SkewButton>
        </div>
      </div>
      <p className="mb-6 max-w-[680px] text-[13px] leading-relaxed text-mute">{t("health.intro")}</p>
      {error !== null && (
        <p className="mb-4 text-[13px] text-warn">{t("health.failed", { error: why(error) })}</p>
      )}
      {!health ? (
        <p className="text-[13px] text-mute">{loading ? t("health.reading") : ""}</p>
      ) : (
        <div className="tools-grid grid gap-3">
          <BatteryPanel health={health} />
          <DevicesPanel health={health} />
          <div className="tools-wide bg-panel p-5">
            <div className="mb-4 flex items-start gap-3">
              <HardDrives size={24} className="mt-0.5 shrink-0 text-lime" />
              <div>
                <h2 className="display text-[17px]">{t("health.disks")}</h2>
                <p className="mt-0.5 text-[13px] text-mute">{t("health.disksNote")}</p>
              </div>
            </div>
            <div className="grid gap-3 md:grid-cols-2">
              {health.disks.map((disk, i) => (
                <DiskCard key={`${disk.name}-${i}`} disk={disk} />
              ))}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}

/** A bar of how much is left, lime when fine, amber and red as it wears. */
function Meter({ pct, warnBelow, badBelow }: { pct: number; warnBelow: number; badBelow: number }) {
  const tone = pct < badBelow ? "bg-danger" : pct < warnBelow ? "bg-warn" : "bg-lime";
  return (
    <div className="h-2.5 w-full overflow-hidden rounded-full bg-raised">
      <div className={`h-full rounded-full ${tone}`} style={{ width: `${Math.max(2, Math.min(100, pct))}%` }} />
    </div>
  );
}

function BatteryPanel({ health }: { health: HealthData }) {
  const { t } = useI18n();
  const battery = health.battery;
  return (
    <div className="bg-panel p-5">
      <div className="mb-4 flex items-start gap-3">
        <BatteryHigh size={24} className="mt-0.5 shrink-0 text-lime" />
        <div className="min-w-0">
          <h2 className="display text-[17px]">{t("health.battery")}</h2>
          <p className="mt-0.5 text-[13px] text-mute">{battery ? battery.name : t("health.noBattery")}</p>
        </div>
      </div>
      {battery && (
        <>
          <div className="mb-2 flex items-baseline gap-2">
            <span className="display text-[34px] leading-none">{battery.health_pct}%</span>
            <span className="text-[13px] text-mute">{t("health.batteryLeft")}</span>
          </div>
          <Meter pct={battery.health_pct} warnBelow={80} badBelow={60} />
          <dl className="mt-4 grid grid-cols-3 gap-3 text-[12px]">
            <Fact label={t("health.design")} value={t("health.wh", { n: (battery.design_mwh / 1000).toFixed(1) })} />
            <Fact label={t("health.full")} value={t("health.wh", { n: (battery.full_mwh / 1000).toFixed(1) })} />
            <Fact label={t("health.cycles")} value={battery.cycles === null ? "—" : String(battery.cycles)} />
          </dl>
          <p className="mt-4 text-[12px] leading-relaxed text-mute">
            {t(battery.health_pct < 60 ? "health.batteryBad" : battery.health_pct < 80 ? "health.batteryWorn" : "health.batteryGood")}
          </p>
        </>
      )}
    </div>
  );
}

function DevicesPanel({ health }: { health: HealthData }) {
  const { t } = useI18n();
  const ok = health.devices.length === 0;
  return (
    <div className="bg-panel p-5">
      <div className="mb-4 flex items-start gap-3">
        <Cpu size={24} className="mt-0.5 shrink-0 text-lime" />
        <div className="min-w-0">
          <h2 className="display text-[17px]">{t("health.devices")}</h2>
          <p className="mt-0.5 text-[13px] text-mute">{t("health.devicesNote")}</p>
        </div>
      </div>
      {ok ? (
        <p className="flex items-center gap-2 text-[14px] font-medium text-lime">
          <CheckCircle size={20} weight="fill" /> {t("health.devicesOk")}
        </p>
      ) : (
        <ul className="scroll-area max-h-[220px] pr-2">
          {health.devices.map((device, i) => (
            <li key={`${device.name}-${i}`} className="flex items-start gap-3 border-t border-line py-2.5">
              <Warning size={18} weight="fill" className={`mt-0.5 shrink-0 ${device.no_driver ? "text-warn" : "text-danger"}`} />
              <div className="min-w-0 flex-1">
                <div className="truncate text-[14px] font-medium" title={device.name}>{device.name}</div>
                <div className="text-[12px] text-mute">
                  {device.no_driver ? t("health.noDriver") : t("health.problem", { code: device.code })}
                  {device.class ? ` · ${device.class}` : ""}
                </div>
              </div>
            </li>
          ))}
        </ul>
      )}
      {!ok && <p className="mt-3 text-[12px] leading-relaxed text-mute">{t("health.devicesHint")}</p>}
    </div>
  );
}

function DiskCard({ disk }: { disk: Disk }) {
  const { t } = useI18n();
  const left = disk.wear_pct === null ? null : 100 - disk.wear_pct;
  const badge =
    disk.health === "healthy"
      ? "border-lime/50 text-lime"
      : disk.health === "warning"
        ? "border-warn/60 text-warn"
        : disk.health === "unhealthy"
          ? "border-danger/60 text-danger"
          : "border-line text-mute";
  return (
    <div className="border border-line p-4">
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <div className="truncate text-[14px] font-medium" title={disk.name}>{disk.name}</div>
          <div className="text-[12px] text-mute">
            {[disk.kind === "unknown" ? null : disk.kind.toUpperCase(), disk.bus || null, t("health.gb", { n: disk.size_gb })]
              .filter(Boolean)
              .join(" · ")}
          </div>
        </div>
        <span className={`shrink-0 rounded-[3px] border px-2 py-0.5 text-[11px] font-medium ${badge}`}>
          {t(`health.disk.${disk.health}`)}
        </span>
      </div>
      {left !== null && (
        <div className="mt-3">
          <div className="mb-1.5 flex justify-between text-[12px]">
            <span className="text-mute">{t("health.ssdLeft")}</span>
            <span className="font-medium">{left}%</span>
          </div>
          <Meter pct={left} warnBelow={30} badBelow={10} />
        </div>
      )}
      <dl className="mt-3 grid grid-cols-2 gap-3 text-[12px]">
        <Fact label={t("health.temperature")} value={disk.temperature_c === null ? "—" : `${disk.temperature_c} °C`} />
        <Fact label={t("health.hours")} value={disk.hours === null ? "—" : t("health.hoursValue", { n: disk.hours })} />
      </dl>
      {left === null && disk.kind === "ssd" && (
        <p className="mt-3 text-[12px] text-mute">{t("health.wearUnknown")}</p>
      )}
    </div>
  );
}

function Fact({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <dt className="text-mute">{label}</dt>
      <dd className="mt-0.5 text-[14px] font-medium text-fg">{value}</dd>
    </div>
  );
}
