import { useEffect, useRef, useState } from "react";
import { fmtValue, type ValueType } from "../../engine/memory";
import { localizeBackendError } from "../../i18n/backend";
import { useI18n } from "../../i18n/I18nProvider";
import type { LiveValueDto } from "../../native/bridge";
import { writeValue } from "../../native/bridge";

interface Props {
  addr: string;
  type: ValueType;
  live?: LiveValueDto;
  onWritten?: () => void;
  onError?: (msg: string) => void;
  className?: string;
}

/** Живое значение из процесса/файла. Enter — реальная запись. */
export default function LiveValue({ addr, type, live, onWritten, onError, className = "" }: Props) {
  const { t } = useI18n();
  const [draft, setDraft] = useState<string | null>(null);
  const [flash, setFlash] = useState<"up" | "down" | null>(null);
  const last = useRef(live?.value ?? 0);
  const cancel = useRef(false);

  const value = live?.value ?? 0;
  const ok = live?.ok ?? false;
  const frozen = live?.frozen ?? false;

  useEffect(() => {
    if (!ok || value === last.current) return;
    setFlash(value > last.current ? "up" : "down");
    last.current = value;
    const t = window.setTimeout(() => setFlash(null), 650);
    return () => window.clearTimeout(t);
  }, [value, ok]);

  if (!live) return <span className="text-white/30">…</span>;
  if (!ok) return <span className="text-[#ff9aa6]/70">{t("live.err")}</span>;

  const commit = async () => {
    if (!cancel.current && draft !== null) {
      const n = parseFloat(draft.replace(",", "."));
      if (Number.isFinite(n)) {
        try {
          await writeValue(addr, n, type);
          onWritten?.();
          onError?.(t("live.writeHint"));
        } catch (e) {
          onError?.(localizeBackendError(t, e, "live.writeErr"));
        }
      }
    }
    cancel.current = false;
    setDraft(null);
  };

  const color =
    draft !== null ? "#ffffff" : flash === "up" ? "#8bffb8" : flash === "down" ? "#ff8fa3" : frozen ? "#8fe3ff" : "#f1eaff";

  return (
    <input
      value={draft ?? fmtValue(value, type)}
      onFocus={(e) => {
        setDraft(fmtValue(value, type));
        e.target.select();
      }}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => void commit()}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
        if (e.key === "Escape") {
          cancel.current = true;
          e.currentTarget.blur();
        }
      }}
      inputMode="decimal"
      spellCheck={false}
      title={t("live.enter")}
      className={`h-8 w-full rounded-md border border-transparent bg-transparent px-2 font-mono text-[13px] tabular-nums outline-none transition-colors duration-300 hover:border-white/[0.08] hover:bg-white/[0.04] focus:border-[#A78BFA]/55 focus:bg-white/[0.06] ${className}`}
      style={{ color }}
    />
  );
}
