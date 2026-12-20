import { Star } from "lucide-react";
import { useState } from "react";
import type { Game } from "../../engine/games";
import { fmtAddr, fmtValue, type ValueType } from "../../engine/memory";
import { useI18n } from "../../i18n/I18nProvider";
import type { MessageKey } from "../../i18n/messages";
import type { LiveValueDto } from "../../native/bridge";
import { Btn, field, glass } from "./ui";

const CHIP_KEYS: MessageKey[] = [
  "favDlg.health",
  "favDlg.mana",
  "favDlg.gold",
  "favDlg.ammo",
  "favDlg.xp",
  "favDlg.level",
  "favDlg.saveChip",
];

interface Props {
  game: Game;
  addr: string;
  type: ValueType;
  live?: LiveValueDto;
  onSave: (label: string) => void;
  onCancel: () => void;
}

export default function AddFavoriteDialog({ game, addr, type, live, onSave, onCancel }: Props) {
  const { t } = useI18n();
  const [label, setLabel] = useState("");

  return (
    <div
      className="absolute inset-0 z-20 grid place-items-center rounded-2xl bg-[#02010c]/65 p-4 backdrop-blur-[2px]"
      style={{ animation: "fade-in 0.2s both" }}
      onMouseDown={(e) => e.target === e.currentTarget && onCancel()}
    >
      <div className={`${glass} w-[min(420px,100%)] rounded-2xl p-5`} style={{ animation: "modal-in 0.3s cubic-bezier(.2,.8,.2,1) both" }}>
        <div className="flex items-center gap-2.5">
          <span className="grid h-8 w-8 place-items-center rounded-full bg-[#ffd04d]/15 text-[#ffd04d]">
            <Star size={16} fill="currentColor" />
          </span>
          <div>
            <h3 className="font-mincho text-[16px] text-[#fdf3ff]" style={{ letterSpacing: "0.18em" }}>
              {t("favDlg.title")}
            </h3>
            <p className="font-mono text-[11px] text-[#cfc4ff]/55">
              {fmtAddr(addr)}
              {live?.ok ? ` · ${fmtValue(live.value, type)}` : ""} · {game.name}
            </p>
          </div>
        </div>

        <label className="mt-4 block text-[11px] font-light uppercase text-[#cfc4ff]/60" style={{ letterSpacing: "0.26em" }}>
          {t("favDlg.label")}
        </label>
        <input
          autoFocus
          value={label}
          onChange={(e) => setLabel(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") onSave(label);
            if (e.key === "Escape") onCancel();
          }}
          placeholder={t("favDlg.placeholder")}
          className={`${field} mt-1.5 w-full`}
          maxLength={48}
        />

        <div className="mt-3 flex flex-wrap gap-1.5">
          {CHIP_KEYS.map((key) => {
            const c = t(key);
            return (
            <button
              key={key}
              onClick={() => setLabel(c)}
              className="cursor-pointer rounded-full border border-white/10 bg-white/[0.04] px-2.5 py-1 text-[11px] font-light text-[#e4dcff]/80 transition hover:border-[#ff9bd0]/40 hover:bg-white/10"
            >
              {c}
            </button>
            );
          })}
        </div>

        <div className="mt-5 flex justify-end gap-2.5">
          <Btn onClick={onCancel}>{t("favDlg.cancel")}</Btn>
          <Btn variant="primary" onClick={() => onSave(label)} icon={<Star size={14} />}>
            {t("favDlg.save")}
          </Btn>
        </div>
      </div>
    </div>
  );
}
