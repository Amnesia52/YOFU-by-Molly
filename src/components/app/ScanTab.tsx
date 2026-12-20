import { RotateCcw, ScanSearch, Star } from "lucide-react";
import {
  emptyScan,
  fmtAddr,
  fmtValue,
  VALUE_TYPES,
  type ScanMode,
  type ScanState,
  type ValueType,
} from "../../engine/memory";
import type { LiveMap } from "../../hooks/useLiveMap";
import { useI18n } from "../../i18n/I18nProvider";
import type { MessageKey } from "../../i18n/messages";
import { localizeBackendError, localizeBackendMessage } from "../../i18n/backend";
import { firstScan, nextScan } from "../../native/bridge";
import LiveValue from "./LiveValue";
import { Btn, IconBtn, field } from "./ui";

interface Props {
  scan: ScanState;
  setScan: (s: ScanState | ((prev: ScanState) => ScanState)) => void;
  live: LiveMap;
  isFav: (addr: string) => boolean;
  onStar: (addr: string, type: ValueType) => void;
  onBrowseMemory: (addr: string) => void;
  onToast: (t: string) => void;
  bumpLive: () => void;
}

const MODES_FIRST: ScanMode[] = ["exact", "bigger", "smaller", "between", "unknown"];
const MODES_NEXT: ScanMode[] = [
  "exact",
  "bigger",
  "smaller",
  "between",
  "increased",
  "decreased",
  "changed",
  "unchanged",
];

function needsPrimary(mode: ScanMode) {
  return mode === "exact" || mode === "bigger" || mode === "smaller" || mode === "between";
}

function needsSecondary(mode: ScanMode) {
  return mode === "between";
}

export default function ScanTab({
  scan,
  setScan,
  live,
  isFav,
  onStar,
  onBrowseMemory,
  onToast,
  bumpLive,
}: Props) {
  const { t } = useI18n();
  const modes = scan.scanned ? MODES_NEXT : MODES_FIRST;
  const need1 = needsPrimary(scan.mode);
  const need2 = needsSecondary(scan.mode);
  const parsed = parseFloat(scan.value.replace(",", "."));
  const parsed2 = parseFloat(scan.value2.replace(",", "."));
  const canScan =
    (!need1 || Number.isFinite(parsed)) && (!need2 || Number.isFinite(parsed2)) && !scan.busy;

  const run = async () => {
    if (!canScan) return;
    const wasFirst = !scan.scanned;
    const prevMode = scan.mode;
    setScan({ ...scan, busy: true, error: null });
    try {
      const value = need1 ? parsed : undefined;
      const value2 = need2 ? parsed2 : undefined;
      const result = wasFirst
        ? await firstScan(scan.type, scan.mode, value, value2)
        : await nextScan(scan.type, scan.mode, value, value2);

      // Unknown → «Изменилось». Exact оставляем Exact — вводишь НОВОЕ число после фарма.
      const nextMode = wasFirst && prevMode === "unknown" ? "changed" : prevMode;

      setScan((s) => ({
        ...s,
        busy: false,
        scanned: true,
        hits: result.hits,
        count: result.count,
        bytesScanned: result.bytesScanned,
        regions: result.regions,
        mode: nextMode,
        // очищаем поле, чтобы ввести новое значение из игры (не старое)
        value: wasFirst && nextMode === "exact" ? "" : s.value,
        error: null,
      }));

      if (result.note) {
        onToast(localizeBackendMessage(t, result.note));
      } else if (result.truncated) {
        onToast(t("scan.tooMany", { count: result.count, shown: result.hits.length }));
      } else if (wasFirst && nextMode === "exact") {
        onToast(t("scan.foundExact", { count: result.count }));
      } else if (wasFirst) {
        onToast(t("scan.foundNext", { count: result.count }));
      }
    } catch (e) {
      setScan((s) => ({
        ...s,
        busy: false,
        error: localizeBackendError(t, e, "scan.error"),
      }));
      onToast(localizeBackendError(t, e, "scan.error"));
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="border-b border-white/[0.06] p-4">
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
          <div>
            <p className="mb-1.5 text-[10px] font-light uppercase text-[#cfc4ff]/55" style={{ letterSpacing: "0.26em" }}>
              {t("scan.value")}
            </p>
            <input
              value={scan.value}
              onChange={(e) => setScan({ ...scan, value: e.target.value })}
              onKeyDown={(e) => e.key === "Enter" && void run()}
              disabled={!need1 || scan.busy}
              placeholder={
                need1
                  ? scan.scanned
                    ? t("scan.placeholderNew")
                    : t("scan.placeholderNum")
                  : t("scan.placeholderNone")
              }
              inputMode="decimal"
              autoComplete="off"
              className={`${field} w-full font-mono`}
            />
          </div>
          <div>
            <p className="mb-1.5 text-[10px] font-light uppercase text-[#cfc4ff]/55" style={{ letterSpacing: "0.26em" }}>
              {t("scan.to")}
            </p>
            <input
              value={scan.value2}
              onChange={(e) => setScan({ ...scan, value2: e.target.value })}
              disabled={!need2 || scan.busy}
              placeholder={need2 ? t("scan.upper") : "—"}
              inputMode="decimal"
              className={`${field} w-full font-mono`}
            />
          </div>
          <div>
            <p className="mb-1.5 text-[10px] font-light uppercase text-[#cfc4ff]/55" style={{ letterSpacing: "0.26em" }}>
              {t("scan.type")}
            </p>
            <select
              value={scan.type}
              disabled={scan.scanned || scan.busy}
              onChange={(e) => setScan({ ...scan, type: e.target.value as ValueType })}
              className={`${field} w-full cursor-pointer`}
            >
              {VALUE_TYPES.map((vt) => (
                <option key={vt.id} value={vt.id} className="bg-[#12102a] text-[#f1eaff]">
                  {t(`scan.type.${vt.id}` as MessageKey)}
                </option>
              ))}
            </select>
          </div>
          <div>
            <p className="mb-1.5 text-[10px] font-light uppercase text-[#cfc4ff]/55" style={{ letterSpacing: "0.26em" }}>
              {t("scan.mode")}
            </p>
            <select
              value={scan.mode}
              disabled={scan.busy}
              onChange={(e) => setScan({ ...scan, mode: e.target.value as ScanMode })}
              className={`${field} w-full cursor-pointer`}
            >
              {modes.map((mode) => (
                <option key={mode} value={mode} className="bg-[#12102a] text-[#f1eaff]">
                  {t(`scan.mode.${mode}` as MessageKey)}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div className="mt-3 flex flex-wrap items-center gap-2">
          <Btn variant="primary" icon={<ScanSearch size={15} />} onClick={() => void run()} disabled={!canScan}>
            {scan.busy ? t("scan.scanning") : scan.scanned ? t("scan.next") : t("scan.first")}
          </Btn>
          {scan.scanned && (
            <Btn icon={<RotateCcw size={14} />} onClick={() => setScan(emptyScan)} disabled={scan.busy}>
              {t("scan.new")}
            </Btn>
          )}
          <p className="ml-auto text-[11px] font-light text-[#cfc4ff]/45" style={{ letterSpacing: "0.12em" }}>
            {t("scan.hint")}
          </p>
        </div>
      </div>

      <div className="flex items-center justify-between px-4 pb-1.5 pt-3 text-[11px] font-light text-[#cfc4ff]/55" style={{ letterSpacing: "0.12em" }}>
        <span>
          {scan.scanned ? (
            <>
              {t("scan.found")} <b className="font-normal text-[#ffd7ec]">{scan.count}</b>
              {scan.hits.length < scan.count && t("scan.onScreen", { n: scan.hits.length })}
              {scan.regions > 0 && t("scan.regions", { n: scan.regions })}
            </>
          ) : (
            t("scan.noResults")
          )}
        </span>
        {scan.error && <span className="text-[#ff9aa6]/90">{localizeBackendMessage(t, scan.error)}</span>}
      </div>

      <div className="grid grid-cols-[1.1fr_1.1fr_1fr_44px] gap-2 border-b border-white/[0.06] px-4 pb-2 text-[10px] font-light uppercase text-[#cfc4ff]/40" style={{ letterSpacing: "0.26em" }}>
        <span>{t("scan.addr")}</span>
        <span>{t("scan.valueLive")}</span>
        <span>{t("scan.prev")}</span>
        <span />
      </div>

      <div className="scroll-thin min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        {!scan.scanned && (
          <div className="mx-auto mt-8 max-w-[400px] text-center text-[13px] font-light leading-relaxed text-[#cfc4ff]/55">
            <ScanSearch size={30} className="mx-auto mb-3 text-[#ff9bd0]/60" />
            {t("scan.help")}
          </div>
        )}
        {scan.scanned && scan.count === 0 && (
          <p className="mt-10 text-center text-[13px] font-light text-[#ff9aa6]/80">
            {t("scan.empty")}
          </p>
        )}
        {scan.hits.map((h) => {
          const fav = isFav(h.addr);
          return (
            <div
              key={h.addr}
              className="grid grid-cols-[1.1fr_1.1fr_1fr_44px] items-center gap-2 rounded-lg px-2 py-0.5 transition hover:bg-white/[0.04]"
            >
              <button
                type="button"
                onClick={() => onBrowseMemory(h.addr)}
                className="cursor-pointer truncate text-left font-mono text-[12px] text-[#d9ceff]/75 transition hover:text-[#ffd7ec]"
                title={t("scan.openMem")}
              >
                {fmtAddr(h.addr)}
              </button>
              <LiveValue addr={h.addr} type={scan.type} live={live[h.addr]} onWritten={bumpLive} onError={onToast} />
              <span className="px-2 font-mono text-[12px] tabular-nums text-[#cfc4ff]/40">{fmtValue(h.prev, scan.type)}</span>
              <IconBtn
                onClick={() => onStar(h.addr, scan.type)}
                title={fav ? t("scan.alreadyFav") : t("scan.addFav")}
                className={fav ? "!text-[#ffd04d]" : "hover:!text-[#ffd04d]"}
              >
                <Star size={16} fill={fav ? "currentColor" : "none"} />
              </IconBtn>
            </div>
          );
        })}
      </div>
    </div>
  );
}
