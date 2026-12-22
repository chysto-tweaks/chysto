// Plain functions that turn engine data into text, shared by every page.

import type { Target, Value } from "../api";
import type { I18n } from "../i18n";

/** Items grouped by a key, in the order the keys first appear. */
export function groupBy<T>(items: T[], key: (item: T) => string) {
  const groups = new Map<string, T[]>();
  for (const item of items)
    groups.set(key(item), [...(groups.get(key(item)) ?? []), item]);
  return [...groups];
}

/** The power plans every Windows knows by id. */
const POWER_PLANS: Record<
  string,
  "plan.balanced" | "plan.high" | "plan.saver"
> = {
  "381b4222-f694-41f0-9685-ff5bb260df2e": "plan.balanced",
  "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c": "plan.high",
  "a1841308-3541-4fab-bc81-f71556f20b4a": "plan.saver",
};

/** What a write touches: a registry value, a service, an app, ... */
export function targetText(t: I18n["t"], target: Target) {
  if (target === "power_plan") return t("target.powerPlan");
  if ("registry" in target) {
    const { hive, key, name } = target.registry;
    return `${hive}\\${key}\\${name || t("target.default")}`;
  }
  if ("registry_key" in target)
    return t("target.key", {
      path: `${target.registry_key.hive}\\${target.registry_key.key}`,
    });
  if ("service" in target)
    return t("target.service", { name: target.service.name });
  if ("task" in target) return t("target.task", { name: target.task.path });
  if ("program" in target)
    return t("target.program", { name: target.program.id });
  if ("startup" in target)
    return t("target.startup", { name: target.startup.name });
  if ("dns" in target)
    return t("target.dns", { family: target.dns.family === "v4" ? "IPv4" : "IPv6" });
  if ("doh" in target) return t("target.doh", { server: target.doh.server });
  return t(target.appx.image ? "target.appxImage" : "target.appx", {
    name: target.appx.package,
  });
}

/** A value before or after a write, in words. */
export function valueText(t: I18n["t"], value: Value) {
  if ("reg" in value) {
    if (value.reg === null) return t("value.none");
    return "dword" in value.reg
      ? String(value.reg.dword)
      : `"${value.reg.string}"`;
  }
  if ("key" in value) return value.key ? t("value.exists") : t("value.none");
  if ("service" in value)
    return value.service === null
      ? t("value.none")
      : t(`start.${value.service}`);
  if ("task" in value)
    return value.task === null
      ? t("value.none")
      : t(value.task ? "value.enabled" : "value.disabled");
  if ("power_plan" in value)
    return value.power_plan in POWER_PLANS
      ? t(POWER_PLANS[value.power_plan])
      : value.power_plan;
  if ("program" in value)
    return value.program ? t("value.installed") : t("value.removed");
  if ("startup" in value)
    return t(value.startup ? "value.enabled" : "value.disabled");
  if ("dns" in value)
    return value.dns === null ? t("value.dhcp") : value.dns.join(", ");
  if ("doh" in value)
    return value.doh === null
      ? t("value.none")
      : t(value.doh.auto_upgrade ? "value.encrypted" : "value.notEncrypted");
  return value.appx ? t("value.installed") : t("value.removed");
}

/** Megabytes as gigabytes with one decimal. */
export const gb = (mb: number) => (mb / 1024).toFixed(1);

/** A difference with its sign: a true minus, a plus, or a bare zero. */
export const signed = (n: number) => (n < 0 ? `−${-n}` : n > 0 ? `+${n}` : "0");

/** Bytes as megabytes, or gigabytes from one up. */
export function size(t: I18n["t"], bytes: number) {
  const gb = bytes / 1024 ** 3;
  if (gb >= 1) return t("size.gb", { n: gb.toFixed(gb >= 10 ? 0 : 1) });
  return t("size.mb", { n: Math.round(bytes / 1024 ** 2) });
}

/** A shortcut shows without its `.lnk`. */
export const shortName = (name: string) => name.replace(/\.lnk$/i, "");
