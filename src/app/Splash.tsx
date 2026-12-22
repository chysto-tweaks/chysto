// What the window shows before the engine answers, or when it cannot start.

import { Mark, WindowButtons } from "../ui";

export function FatalScreen({ message }: { message: string }) {
  return (
    <div
      data-tauri-drag-region
      className="relative flex h-full flex-col items-center justify-center gap-4 px-8 text-center"
    >
      {"__TAURI_INTERNALS__" in window && <WindowButtons />}
      <Mark className="pointer-events-none h-16 w-16 text-danger" />
      <p className="max-w-[520px] text-[14px] text-mute">{message}</p>
    </div>
  );
}

export function LoadingScreen({ text }: { text: string }) {
  return (
    <div
      data-tauri-drag-region
      className="relative flex h-full flex-col items-center justify-center gap-4"
    >
      {"__TAURI_INTERNALS__" in window && <WindowButtons />}
      <Mark className="pointer-events-none h-16 w-16 animate-pulse text-lime" />
      <p className="pointer-events-none text-[14px] text-mute">{text}</p>
    </div>
  );
}
