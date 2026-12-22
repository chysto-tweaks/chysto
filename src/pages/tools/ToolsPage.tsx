// The Tools page: startup items, DNS, disk cleanup, programs and CHYSTO itself.
// Startup and DNS switches go through the journal like tweaks; cleanup and
// removing a program cannot be undone, and they say so.

import { useI18n } from "../../i18n";
import AboutPanel from "./AboutPanel";
import CleanupPanel from "./CleanupPanel";
import DnsPanel from "./DnsPanel";
import ProgramsPanel from "./ProgramsPanel";
import StartupPanel from "./StartupPanel";

export default function ToolsPage() {
  const { t } = useI18n();
  return (
    <section className="scroll-area flex-1 px-8 py-7">
      <h1 className="display mb-2 text-[26px]">{t("tools.title")}</h1>
      <p className="mb-6 max-w-[680px] text-[13px] leading-relaxed text-mute">
        {t("tools.intro")}
      </p>
      <div className="tools-grid grid gap-3">
        <StartupPanel />
        <div className="flex flex-col gap-3">
          <DnsPanel />
          <AboutPanel />
        </div>
        <CleanupPanel />
        <ProgramsPanel />
      </div>
    </section>
  );
}
