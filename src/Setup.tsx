import { useEffect, useMemo, useState } from "react";
import { FolderSimple } from "@phosphor-icons/react";
import { version } from "../package.json";
import broom from "./assets/presets/minimal.webp";
import { I18nProvider, initialLang, makeI18n, rememberLang, type Lang } from "./i18n";
import type { SetupApi, SetupState, Stage } from "./install";
import { Mark, SkewButton, Toggle, WindowButtons } from "./ui";

const LANGS: { id: Lang; label: string }[] = [
  { id: "uk", label: "УКР" },
  { id: "en", label: "ENG" },
];

/** CHYSTO's own setup and removal screens: the program installs and removes itself. */
export default function Setup({
  api,
  state,
  stage,
  onSkip,
}: {
  api: SetupApi;
  state: SetupState;
  stage: Stage;
  onSkip: () => void;
}) {
  const [lang, setLang] = useState<Lang>(initialLang);
  const i18n = useMemo(() => makeI18n(lang), [lang]);
  const { t, why } = i18n;
  const [desktop, setDesktop] = useState(true);
  const [startMenu, setStartMenu] = useState(true);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<unknown>(null);
  const removing = stage === "uninstall";
  const native = "__TAURI_INTERNALS__" in window;

  useEffect(() => rememberLang(lang), [lang]);

  const run = (work: () => Promise<void>, after?: () => void) => {
    setBusy(true);
    setFailed(null);
    work().then(
      () => {
        setBusy(false);
        after?.();
      },
      (error) => {
        setBusy(false);
        setFailed(error);
      },
    );
  };

  return (
    <I18nProvider value={i18n}>
      <div className="relative flex h-full overflow-hidden bg-ink">
        <div data-tauri-drag-region className="absolute inset-x-0 top-0 z-10 flex h-12 items-center justify-end pr-[112px]">
          <div className="flex gap-1" role="group" aria-label={t("lang.label")}>
            {LANGS.map((l) => (
              <button
                key={l.id}
                type="button"
                onClick={() => setLang(l.id)}
                aria-pressed={lang === l.id}
                className={`display px-2 py-1 text-[12px] transition-colors ${lang === l.id ? "text-lime" : "text-mute hover:text-fg"}`}
              >
                {l.label}
              </button>
            ))}
          </div>
          {native && <WindowButtons maximize={false} />}
        </div>

        <aside className="setup-art relative w-[392px] shrink-0 bg-panel">
          <Mark className="pointer-events-none absolute -bottom-24 -left-20 h-[440px] w-[440px] text-lime opacity-[0.05]" />
          <img src={broom} alt="" draggable={false} className="setup-broom pointer-events-none absolute -right-2 top-[150px] h-[250px] w-auto max-w-none" />
          <div className="pointer-events-none relative flex h-full flex-col justify-between py-10 pl-10 pr-20">
            <div className="flex items-center gap-2.5 text-lime">
              <Mark className="h-9 w-9" />
              <span className="display text-[24px] text-fg">Chysto</span>
            </div>
            <div>
              <p className="display text-[30px] leading-[1.08]">
                {t("setup.tagline.a")} <span className="text-lime">{t("setup.tagline.b")}</span>
              </p>
              <p className="mt-3 text-[12px] text-mute">v{version}</p>
            </div>
          </div>
        </aside>

        <main className="flex min-w-0 flex-1 flex-col justify-center py-12 pl-6 pr-12">
          <h1 className={`display text-[30px] ${removing ? "text-danger" : ""}`}>
            {t(removing ? "uninstall.title" : state.installed ? "setup.titleUpdate" : "setup.title")}
          </h1>
          <p className="mt-3 text-[14px] leading-relaxed text-mute">
            {t(removing ? "uninstall.what" : state.installed ? "setup.updateNote" : "setup.what")}
          </p>

          <div className="mt-6 flex items-center gap-3 bg-panel px-4 py-3">
            <FolderSimple size={20} className="shrink-0 text-lime" />
            <div className="min-w-0">
              <div className="text-[11px] uppercase tracking-wider text-mute">{t("setup.where")}</div>
              <div className="truncate text-[13px]" title={state.dir}>
                {state.dir}
              </div>
            </div>
          </div>

          {removing ? (
            <p className="mt-5 border-l-2 border-warn pl-4 text-[13px] leading-relaxed text-mute">{t("uninstall.keeps")}</p>
          ) : (
            <div className="mt-5 flex flex-col gap-3.5">
              {(
                [
                  ["setup.desktop", desktop, setDesktop],
                  ["setup.startMenu", startMenu, setStartMenu],
                ] as const
              ).map(([key, on, set]) => (
                <div key={key} className="flex items-center justify-between gap-4 pr-2">
                  <span className="text-[14px]">{t(key)}</span>
                  <Toggle on={on} onChange={set} label={t(key)} disabled={busy} />
                </div>
              ))}
            </div>
          )}

          <p className="mt-4 min-h-[38px] text-[13px] leading-snug text-danger" role="alert">
            {failed !== null && why(failed)}
          </p>

          <div className="mt-2 flex items-center gap-6 pl-2">
            {removing ? (
              <>
                <SkewButton tone="danger" size="lg" disabled={busy} onClick={() => run(api.uninstall)}>
                  {t(busy ? "uninstall.removing" : "uninstall.remove")}
                </SkewButton>
                <button type="button" disabled={busy} onClick={api.close} className="text-[13px] text-mute transition-colors hover:text-fg">
                  {t("common.cancel")}
                </button>
              </>
            ) : (
              <>
                <SkewButton size="lg" disabled={busy} onClick={() => run(() => api.install(desktop, startMenu))}>
                  {t(busy ? "setup.installing" : state.installed ? "setup.update" : "setup.install")}
                </SkewButton>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => run(api.skip, onSkip)}
                  className="text-[13px] text-mute transition-colors hover:text-fg"
                >
                  {t("setup.portable")}
                </button>
              </>
            )}
          </div>
        </main>
      </div>
    </I18nProvider>
  );
}
