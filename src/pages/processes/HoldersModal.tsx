// Which programs have a file open, so that it cannot be deleted or renamed.

import type { FileHolders } from "../../api";
import { useI18n } from "../../i18n";
import { Modal, SkewButton } from "../../ui";
import { RowButton } from "./ProcessRow";

export default function HoldersModal({
  file,
  locked,
  onEnd,
  onAgain,
  onClose,
}: {
  file: FileHolders | null;
  locked: boolean;
  onEnd: (holder: FileHolders["holders"][number]) => void;
  onAgain: () => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  return (
    <Modal
      open={file !== null}
      title={t("holders.title")}
      onClose={onClose}
      footer={
        <>
          <button type="button" onClick={onClose} className="text-[13px] text-mute hover:text-fg">
            {t("common.close")}
          </button>
          <SkewButton tone="ghost" onClick={onAgain}>
            {t("holders.again")}
          </SkewButton>
        </>
      }
    >
      <p className="mb-4 break-all text-[13px] text-mute">{file?.path}</p>
      {file?.holders.length === 0 ? (
        <p className="text-[14px] leading-relaxed">{t("holders.none")}</p>
      ) : (
        <ul>
          {file?.holders.map((holder) => (
            <li key={`${holder.pid}/${holder.started}`} className="flex items-center gap-3 border-t border-line py-2.5">
              <div className="min-w-0 flex-1">
                <div className="truncate text-[14px] font-medium">{holder.name}</div>
                <div className="text-[12px] text-mute">{t("proc.pid", { pid: holder.pid })}</div>
              </div>
              {holder.kind === "app" ? (
                <RowButton label={t("proc.end")} onClick={() => onEnd(holder)} disabled={locked} />
              ) : (
                <span className="px-2 text-[12px] text-mute/70">{t("proc.protected")}</span>
              )}
            </li>
          ))}
        </ul>
      )}
    </Modal>
  );
}
