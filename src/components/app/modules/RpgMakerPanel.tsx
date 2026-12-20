import { useMemo, useState } from "react";
import { pickFile, isTauri } from "../../../native/bridge";
import { localizeBackendError } from "../../../i18n/backend";
import { useI18n } from "../../../i18n/I18nProvider";
import { Btn, field } from "../ui";

type VarRow = { key: string; value: string };

/** Этап 2: RPG Maker MV/MZ — JSON переменные. */
export default function RpgMakerPanel({ notify }: { notify: (t: string) => void }) {
  const { t } = useI18n();
  const [path, setPath] = useState<string | null>(null);
  const [raw, setRaw] = useState<unknown>(null);
  const [filter, setFilter] = useState("");

  const rows: VarRow[] = useMemo(() => {
    if (!raw || typeof raw !== "object") return [];
    const out: VarRow[] = [];
    const walk = (obj: unknown, prefix: string, depth: number) => {
      if (depth > 4 || out.length > 400) return;
      if (obj == null) return;
      if (typeof obj !== "object") {
        out.push({ key: prefix || "(root)", value: String(obj) });
        return;
      }
      if (Array.isArray(obj)) {
        obj.slice(0, 80).forEach((v, i) => walk(v, `${prefix}[${i}]`, depth + 1));
        return;
      }
      for (const [k, v] of Object.entries(obj as Record<string, unknown>)) {
        const p = prefix ? `${prefix}.${k}` : k;
        if (v != null && typeof v === "object") walk(v, p, depth + 1);
        else out.push({ key: p, value: String(v) });
      }
    };
    walk(raw, "", 0);
    const q = filter.trim().toLowerCase();
    return q ? out.filter((r) => r.key.toLowerCase().includes(q) || r.value.toLowerCase().includes(q)) : out;
  }, [raw, filter]);

  const browse = async () => {
    if (!isTauri) {
      notify(t("rpg.needDesktop"));
      return;
    }
    const p = await pickFile([
      { name: t("files.rpg"), extensions: ["json", "rpgsave", "save"] },
      { name: t("files.all"), extensions: ["*"] },
    ]);
    if (!p) return;
    setPath(p);
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const text = await invoke<string>("read_text_file", { path: p });
      const json = JSON.parse(text) as unknown;
      setRaw(json);
      notify(t("rpg.opened", { name: p.split(/[/\\]/).pop() ?? p }));
    } catch (e) {
      setRaw(null);
      notify(localizeBackendError(t, e, "rpg.badJson"));
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden p-5">
      <p className="text-[10px] uppercase text-[#ffb7da]/75" style={{ letterSpacing: "0.3em" }}>
        {t("rpg.stage")}
      </p>
      <h2 className="mt-1 text-[20px] text-[#fbf5ff]">{t("rpg.title")}</h2>
      <p className="mt-2 max-w-2xl text-[13px] font-light text-[#cfc4ff]/55">{t("rpg.blurb")}</p>

      <div className="mt-4 flex flex-wrap items-center gap-2">
        <Btn variant="primary" onClick={() => void browse()}>
          {t("rpg.open")}
        </Btn>
        <input
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder={t("rpg.filter")}
          className={`${field} min-w-[180px] flex-1`}
        />
      </div>

      {path && <p className="mt-3 truncate font-mono text-[11px] text-[#cfc4ff]/45">{path}</p>}

      <div className="scroll-thin mt-3 min-h-0 flex-1 overflow-y-auto rounded-xl border border-white/[0.07] bg-black/25">
        {rows.length === 0 ? (
          <p className="p-6 text-center text-[13px] text-[#cfc4ff]/45">{t("rpg.empty")}</p>
        ) : (
          rows.map((r) => (
            <div
              key={r.key}
              className="grid grid-cols-[1.4fr_1fr] gap-2 border-b border-white/[0.04] px-3 py-1.5 font-mono text-[11px]"
            >
              <span className="truncate text-[#d9ceff]/70">{r.key}</span>
              <span className="truncate text-[#ffd7ec]/85">{r.value}</span>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
