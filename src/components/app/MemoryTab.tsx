import { Binary, ChevronLeft, ChevronRight, Plus, RefreshCw, Star } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { VALUE_TYPES, fmtAddr, type ValueType } from "../../engine/memory";
import { useI18n } from "../../i18n/I18nProvider";
import type { MessageKey } from "../../i18n/messages";
import { localizeBackendError } from "../../i18n/backend";
import { readMemory, type MemoryDumpDto } from "../../native/bridge";
import { Btn, field } from "./ui";

interface Props {
  initialAddr?: string | null;
  onAddFavorite: (addr: string, type: ValueType) => void;
  onToast: (t: string) => void;
}

function normalizeAddr(raw: string) {
  const t = raw.trim();
  if (!t) return "0x0";
  return t.startsWith("0x") || t.startsWith("0X") ? t : `0x${t}`;
}

/** Просмотрщик памяти в стиле YOFU — аналог Memory View из CE. */
export default function MemoryTab({ initialAddr, onAddFavorite, onToast }: Props) {
  const { t } = useI18n();
  const [addrInput, setAddrInput] = useState(initialAddr ?? "0x0");
  const [dump, setDump] = useState<MemoryDumpDto | null>(null);
  const [busy, setBusy] = useState(false);
  const [manualType, setManualType] = useState<ValueType>("int");
  const [manualLabelReady, setManualLabelReady] = useState(false);

  useEffect(() => {
    if (initialAddr) setAddrInput(initialAddr);
  }, [initialAddr]);

  const load = useCallback(
    async (addr = addrInput) => {
      const a = normalizeAddr(addr);
      setBusy(true);
      try {
        const d = await readMemory(a, 256);
        setDump(d);
        setAddrInput(d.addr);
      } catch (e) {
        setDump(null);
        onToast(localizeBackendError(t, e, "memory.readFail"));
      } finally {
        setBusy(false);
      }
    },
    [addrInput, onToast, t],
  );

  useEffect(() => {
    if (initialAddr) void load(initialAddr);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialAddr]);

  const step = (delta: number) => {
    const n = Number.parseInt(normalizeAddr(addrInput).slice(2), 16);
    if (!Number.isFinite(n)) return;
    const next = Math.max(0, n + delta);
    const a = `0x${next.toString(16).toUpperCase()}`;
    setAddrInput(a);
    void load(a);
  };

  const rows =
    dump?.hex
      .split(" ")
      .reduce<string[][]>((acc, byte, i) => {
        if (i % 16 === 0) acc.push([]);
        acc[acc.length - 1].push(byte);
        return acc;
      }, []) ?? [];

  const asciiRows =
    dump?.ascii.match(/.{1,16}/g) ??
    [];

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="border-b border-white/[0.06] p-4">
        <div className="flex flex-wrap items-end gap-2">
          <div className="min-w-[180px] flex-1">
            <p className="mb-1.5 text-[10px] font-light uppercase text-[#cfc4ff]/55" style={{ letterSpacing: "0.26em" }}>
              {t("memory.addr")}
            </p>
            <input
              value={addrInput}
              onChange={(e) => setAddrInput(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && void load()}
              spellCheck={false}
              className={`${field} w-full font-mono`}
              placeholder="0x..."
            />
          </div>
          <Btn icon={<RefreshCw size={14} className={busy ? "animate-spin" : undefined} />} onClick={() => void load()} disabled={busy}>
            {t("memory.read")}
          </Btn>
          <Btn icon={<ChevronLeft size={14} />} onClick={() => step(-256)} disabled={busy} title="-256" />
          <Btn icon={<ChevronRight size={14} />} onClick={() => step(256)} disabled={busy} title="+256" />
        </div>

        <div className="mt-3 flex flex-wrap items-end gap-2 rounded-xl border border-white/[0.06] bg-black/20 p-3">
          <div className="min-w-[140px]">
            <p className="mb-1.5 text-[10px] font-light uppercase text-[#cfc4ff]/55" style={{ letterSpacing: "0.26em" }}>
              {t("memory.manual")}
            </p>
            <select
              value={manualType}
              onChange={(e) => setManualType(e.target.value as ValueType)}
              className={`${field} w-full cursor-pointer`}
            >
              {VALUE_TYPES.map((vt) => (
                <option key={vt.id} value={vt.id}>
                  {t(`scan.type.${vt.id}` as MessageKey)}
                </option>
              ))}
            </select>
          </div>
          <Btn
            variant="primary"
            icon={<Plus size={14} />}
            onClick={() => {
              onAddFavorite(normalizeAddr(addrInput), manualType);
              setManualLabelReady(true);
            }}
          >
            {t("memory.toFav")}
          </Btn>
          {manualLabelReady && (
            <span className="flex items-center gap-1 text-[11px] text-[#ffd04d]/80">
              <Star size={12} /> {t("memory.setLabel")}
            </span>
          )}
        </div>
      </div>

      <div className="scroll-thin min-h-0 flex-1 overflow-auto p-4">
        {!dump && (
          <div className="mx-auto mt-10 max-w-[360px] text-center text-[13px] font-light leading-relaxed text-[#cfc4ff]/55">
            <Binary size={30} className="mx-auto mb-3 text-[#8fe3ff]/60" />
            {t("memory.help")}
          </div>
        )}
        {dump && (
          <div className="overflow-hidden rounded-xl border border-white/[0.07] bg-[#06041a]/70">
            <div className="flex items-center justify-between border-b border-white/[0.06] px-3 py-2 text-[10px] font-light uppercase text-[#cfc4ff]/45" style={{ letterSpacing: "0.22em" }}>
              <span>{fmtAddr(dump.addr)}</span>
              <span>{t("memory.bytes", { n: dump.length })}</span>
            </div>
            <div className="font-mono text-[12px] leading-6 text-[#d9ceff]/85">
              {rows.map((bytes, row) => {
                const base = Number.parseInt(dump.addr.slice(2), 16) + row * 16;
                return (
                  <div
                    key={row}
                    className="grid grid-cols-[88px_1fr_120px] gap-3 border-b border-white/[0.03] px-3 py-0.5 hover:bg-white/[0.03]"
                  >
                    <button
                      type="button"
                      className="cursor-pointer text-left text-[#ff9bd0]/75 hover:text-[#ffd7ec]"
                      onClick={() => {
                        const a = `0x${base.toString(16).toUpperCase()}`;
                        setAddrInput(a);
                        void load(a);
                      }}
                    >
                      {`0x${base.toString(16).toUpperCase()}`}
                    </button>
                    <div className="tracking-[0.12em] text-[#e4dcff]/80">{bytes.join(" ")}</div>
                    <div className="truncate text-[#8fe3ff]/55">{asciiRows[row] ?? ""}</div>
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
