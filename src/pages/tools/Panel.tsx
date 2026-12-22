import type { ReactNode } from "react";
import type { Broom } from "@phosphor-icons/react";

/** One card of the Tools page: an icon, a title, a line under it, and the body. */
export default function Panel({
  icon: Icon,
  title,
  sub,
  children,
  wide = false,
  aside,
}: {
  icon: typeof Broom;
  title: string;
  sub?: string;
  children: ReactNode;
  wide?: boolean;
  aside?: ReactNode;
}) {
  return (
    <div className={`bg-panel p-5 ${wide ? "tools-wide" : ""}`}>
      <div className="mb-4 flex items-start gap-3">
        <Icon size={24} className="mt-0.5 shrink-0 text-lime" />
        <div className="min-w-0 flex-1">
          <h2 className="display text-[17px]">{title}</h2>
          {sub && <p className="mt-0.5 text-[13px] text-mute">{sub}</p>}
        </div>
        {aside}
      </div>
      {children}
    </div>
  );
}
