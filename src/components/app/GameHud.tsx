import { useEffect, useState } from "react";
import type { Game } from "../../engine/games";
import { useI18n } from "../../i18n/I18nProvider";
import { memoryStats, type StatsInfo } from "../../native/bridge";

/** Реальная сводка по подключённой цели. */
export default function GameHud({ game, hitCount, favCount }: { game: Game; hitCount: number; favCount: number }) {
  const { t } = useI18n();
  const [stats, setStats] = useState<StatsInfo | null>(null);

  useEffect(() => {
    let cancelled = false;
    const tick = async () => {
      try {
        const s = await memoryStats();
        if (!cancelled) setStats(s);
      } catch {
        if (!cancelled) setStats(null);
      }
    };
    void tick();
    const id = window.setInterval(() => void tick(), 1200);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [game.id, hitCount, favCount]);

  const mb = stats ? (stats.bytesScanned / 1048576).toFixed(1) : "—";

  return (
    <aside className="scroll-thin hidden w-[200px] shrink-0 flex-col overflow-y-auto border-r border-white/[0.08] bg-[#16181D] p-3 lg:flex">
      <p className="text-[10px] font-medium uppercase tracking-[0.28em] text-[#9AA0A6]">{t("hud.target")}</p>
      <p className="mt-2 truncate text-[14px] font-medium tracking-[-0.01em] text-[#E8EAED]">{game.name}</p>
      <p className="mt-1 font-mono text-[11px] text-[#9AA0A6]">{game.exe}</p>

      <div className="mt-5 flex flex-col gap-3 text-[12px] text-[#E8EAED]/90">
        <Row label={t("hud.type")} value={game.kind === "process" ? t("hud.process") : t("hud.file")} />
        <Row label="PID" value={game.pid != null ? String(game.pid) : "—"} />
        <Row label={t("hud.memory")} value={game.mem} />
        <Row label={t("hud.regions")} value={stats ? String(stats.regions) : "—"} />
        <Row label={t("hud.scan")} value={`${mb} MB`} />
        <Row label={t("hud.hits")} value={String(hitCount)} accent="#A78BFA" />
        <Row label={t("hud.freeze")} value={String(stats?.frozenCount ?? 0)} />
        <Row label="★" value={String(favCount)} />
      </div>

      <div className="mt-auto rounded-xl border border-white/[0.08] bg-[#1E2028] p-3 text-[11px] leading-relaxed text-[#9AA0A6]">
        <span className="text-[#E8EAED]">{t("hud.workflowLabel")}</span>
        <br />
        {t("hud.workflow")}
        <br />
        {t("hud.hex")}
        <br />
        {t("hud.table")}
      </div>
    </aside>
  );
}

function Row({ label, value, accent }: { label: string; value: string; accent?: string }) {
  return (
    <div className="flex items-baseline justify-between gap-2">
      <span className="text-[#9AA0A6]">{label}</span>
      <span className="font-mono tabular-nums" style={{ color: accent ?? "#E8EAED" }}>
        {value}
      </span>
    </div>
  );
}
