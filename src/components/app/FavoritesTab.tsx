import { Snowflake, Star, Trash2 } from "lucide-react";
import { fmtAddr, type ValueType } from "../../engine/memory";
import type { Favorite } from "../../hooks/useStore";
import type { LiveMap } from "../../hooks/useLiveMap";
import { localizeBackendError } from "../../i18n/backend";
import { useI18n } from "../../i18n/I18nProvider";
import type { MessageKey } from "../../i18n/messages";
import { setFrozen } from "../../native/bridge";
import LiveValue from "./LiveValue";
import { IconBtn, field } from "./ui";

interface Props {
  items: Favorite[];
  live: LiveMap;
  onRename: (id: string, label: string) => void;
  onRemove: (id: string) => void;
  onToast: (t: string) => void;
  bumpLive: () => void;
  onBrowseMemory?: (addr: string) => void;
}

const COLS = "grid-cols-[minmax(0,1.5fr)_minmax(0,1fr)_70px_minmax(0,1fr)_40px_40px]";

export default function FavoritesTab({ items, live, onRename, onRemove, onToast, bumpLive, onBrowseMemory }: Props) {
  const { t } = useI18n();
  const typeName = (type: ValueType) => t(`scan.type.${type}` as MessageKey);
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center justify-between px-4 pb-2 pt-4 text-[11px] font-light text-[#cfc4ff]/55" style={{ letterSpacing: "0.12em" }}>
        <span>
          {t("fav.saved")} <b className="font-normal text-[#ffd7ec]">{items.length}</b>
        </span>
        <span>{t("fav.hint")}</span>
      </div>

      <div className={`grid ${COLS} gap-2 border-b border-white/[0.06] px-4 pb-2 text-[10px] font-light uppercase text-[#cfc4ff]/40`} style={{ letterSpacing: "0.26em" }}>
        <span>{t("fav.label")}</span>
        <span>{t("fav.addr")}</span>
        <span>{t("fav.type")}</span>
        <span>{t("fav.valueLive")}</span>
        <span />
        <span />
      </div>

      <div className="scroll-thin min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        {items.length === 0 && (
          <div className="mx-auto mt-10 max-w-[360px] text-center text-[13px] font-light leading-relaxed text-[#cfc4ff]/55">
            <Star size={30} className="mx-auto mb-3 text-[#ffd04d]/60" />
            {t("fav.empty")}
          </div>
        )}
        {items.map((f) => {
          const row = live[f.addr];
          return (
            <div key={f.id} className={`grid ${COLS} items-center gap-2 rounded-lg px-2 py-1 transition hover:bg-white/[0.04]`}>
              <input
                defaultValue={f.label}
                onBlur={(e) => {
                  const v = e.target.value.trim() || t("fav.untitled");
                  e.target.value = v;
                  if (v !== f.label) {
                    onRename(f.id, v);
                    onToast(t("fav.updated"));
                  }
                }}
                onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
                maxLength={48}
                spellCheck={false}
                className={`${field} h-8 w-full border-transparent bg-transparent hover:border-white/10`}
              />
              <button
                type="button"
                className="cursor-pointer truncate text-left font-mono text-[12px] text-[#d9ceff]/65 hover:text-[#ffd7ec]"
                onClick={() => onBrowseMemory?.(f.addr)}
                title={t("fav.openMem")}
              >
                {fmtAddr(f.addr)}
              </button>
              <span className="w-fit rounded bg-white/[0.07] px-1.5 py-0.5 text-[10px] uppercase text-[#cfc4ff]/65" style={{ letterSpacing: "0.1em" }}>
                {typeName(f.type)}
              </span>
              <LiveValue addr={f.addr} type={f.type} live={row} onWritten={bumpLive} onError={onToast} />
              <IconBtn
                active={!!row?.frozen}
                onClick={() => {
                  void (async () => {
                    try {
                      const next = !row?.frozen;
                      await setFrozen(f.addr, next, row?.value, f.type);
                      onToast(next ? t("fav.frozen", { label: f.label }) : t("fav.unfrozen", { label: f.label }));
                      bumpLive();
                    } catch (e) {
                      onToast(localizeBackendError(t, e, "fav.freezeErr"));
                    }
                  })();
                }}
                title={row?.frozen ? t("fav.unfreeze") : t("fav.freeze")}
              >
                <Snowflake size={15} />
              </IconBtn>
              <IconBtn
                onClick={() => {
                  void (async () => {
                    try {
                      await setFrozen(f.addr, false);
                    } catch {
                      /* ignore */
                    }
                    onRemove(f.id);
                    onToast(t("fav.removed"));
                  })();
                }}
                title={t("fav.delete")}
                className="hover:!text-[#ff8fa3]"
              >
                <Trash2 size={15} />
              </IconBtn>
            </div>
          );
        })}
      </div>
    </div>
  );
}
