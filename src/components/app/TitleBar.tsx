import { Layers2, Maximize2, Minimize2, X } from "lucide-react";
import { useEffect, useState } from "react";
import type { Game } from "../../engine/games";
import { useI18n } from "../../i18n/I18nProvider";
import { isTauri } from "../../native/bridge";
import { IconBtn } from "./ui";

/** Заголовок окна программы: название, статус подключения и управление окном. */
export default function TitleBar({
  game,
  overlay,
  onClose,
  onOverlay,
}: {
  game: Game | null;
  overlay: boolean;
  onClose: () => void;
  onOverlay: () => void;
}) {
  const { t } = useI18n();
  const [fs, setFs] = useState(false);

  useEffect(() => {
    const h = () => setFs(!!document.fullscreenElement);
    document.addEventListener("fullscreenchange", h);
    return () => document.removeEventListener("fullscreenchange", h);
  }, []);

  const toggleFs = () => {
    if (document.fullscreenElement) void document.exitFullscreen();
    else void document.documentElement.requestFullscreen().catch(() => undefined);
  };

  return (
    <header
      className="absolute inset-x-0 top-0 z-30 flex h-11 items-center justify-between pl-5 pr-2"
      style={{
        background: "linear-gradient(180deg, rgba(3,2,16,0.78), rgba(3,2,16,0))",
        animation: "fade-in 0.8s both",
      }}
      data-tauri-drag-region
    >
      <div className="flex items-center gap-3" data-tauri-drag-region>
        <svg viewBox="0 0 100 100" className="h-[18px] w-[18px]" aria-hidden>
          <defs>
            <mask id="tbCrescent">
              <rect width="100" height="100" fill="white" />
              <circle cx="60" cy="40" r="31" fill="black" />
            </mask>
          </defs>
          <circle cx="50" cy="50" r="44" fill="none" stroke="#ffd7ec" strokeWidth="6" />
          <circle cx="50" cy="50" r="31" fill="#fff3c9" mask="url(#tbCrescent)" />
        </svg>
        <span className="text-[12px] font-normal text-[#efe4ff]/90" style={{ letterSpacing: "0.55em" }}>
          YOFU
        </span>
        <span className="text-[10px] font-light text-[#cfc4ff]/40" style={{ letterSpacing: "0.2em" }}>
          desktop 0.1.15
        </span>
      </div>

      <div className="flex items-center gap-2">
        <div className="mr-2 flex items-center gap-2.5 rounded-full border border-white/10 bg-white/[0.04] px-3.5 py-1">
          <span
            className="h-1.5 w-1.5 rounded-full"
            style={{
              background: game ? game.accent : "#7d73b8",
              boxShadow: game ? `0 0 10px 2px ${game.accent}99` : "none",
              animation: game ? "pulse-dot 2.4s ease-in-out infinite" : undefined,
            }}
          />
          <span className="text-[11px] font-light text-[#e4dcff]/80" style={{ letterSpacing: "0.16em" }}>
            {game
              ? game.pid != null
                ? `${game.name} · PID ${game.pid}`
                : `${game.name} · ${t("title.file")}`
              : t("title.noTarget")}
          </span>
        </div>
        {isTauri && (
          <IconBtn onClick={onOverlay} title={overlay ? t("title.studio") : t("title.overlay")}>
            <Layers2 size={15} className={overlay ? "text-[#ff9bd0]" : undefined} />
          </IconBtn>
        )}
        <IconBtn onClick={toggleFs} title={fs ? t("title.windowed") : t("title.fullscreen")}>
          {fs ? <Minimize2 size={15} /> : <Maximize2 size={15} />}
        </IconBtn>
        <IconBtn onClick={onClose} title={t("title.close")} className="hover:!bg-[#ff4b5c]/25 hover:!text-white">
          <X size={17} />
        </IconBtn>
      </div>
    </header>
  );
}
