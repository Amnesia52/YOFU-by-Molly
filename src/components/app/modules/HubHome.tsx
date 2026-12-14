import { BookOpen, Boxes, Gamepad2, Globe2, ScanSearch, Settings } from "lucide-react";
import type { EngineDetectDto } from "../../../native/bridge";

export type HubModule = "yofu" | "renpy" | "rpgmaker" | "webjson" | "unity" | "settings";

const MODULES: {
  id: Exclude<HubModule, "settings">;
  title: string;
  blurb: string;
  stage: string;
  icon: React.ReactNode;
}[] = [
  {
    id: "yofu",
    title: "YOFU",
    blurb: "Поиск · Память · Избранное — классический CE-скан процесса и файлов",
    stage: "Ядро",
    icon: <ScanSearch size={20} />,
  },
  {
    id: "renpy",
    title: "Ren'Py",
    blurb: "Bridge → renpy.store по именам, без RAM-скана",
    stage: "Этап 1",
    icon: <BookOpen size={20} />,
  },
  {
    id: "rpgmaker",
    title: "RPG Maker",
    blurb: "JSON / сейвы MV·MZ (файл) — рядом Web Inspector для live",
    stage: "Этап 2",
    icon: <Gamepad2 size={20} />,
  },
  {
    id: "webjson",
    title: "Web / JSON",
    blurb: "CDP · NW.js · Electron · Twine · RPG Maker live",
    stage: "Этап 2b",
    icon: <Globe2 size={20} />,
  },
  {
    id: "unity",
    title: "Unity",
    blurb: "Mono / IL2CPP — имена классов и полей",
    stage: "Этап 3",
    icon: <Boxes size={20} />,
  },
];

interface Props {
  onOpen: (id: HubModule) => void;
  detect?: EngineDetectDto | null;
  autoDetect?: boolean;
}

export default function HubHome({ onOpen, detect, autoDetect }: Props) {
  const suggested = detect?.hubModule as HubModule | undefined;

  return (
    <div className="scroll-thin flex min-h-0 flex-1 flex-col overflow-y-auto p-5">
      <div className="mb-5 flex items-start justify-between gap-3">
        <div>
          <p className="text-[10px] font-medium uppercase tracking-[0.28em] text-[#9AA0A6]">Разделы</p>
          <h2 className="mt-1 text-[22px] font-medium tracking-[-0.02em] text-[#E8EAED]">Выберите инструмент</h2>
          <p className="mt-1 max-w-xl text-[13px] text-[#9AA0A6]">
            {autoDetect
              ? "Автодетект включён — при подключении откроется подходящий модуль."
              : "Автодетект выключен — выбирайте раздел вручную."}
          </p>
        </div>
        <button
          type="button"
          onClick={() => onOpen("settings")}
          className="inline-flex items-center gap-2 rounded-lg border border-white/[0.08] px-3 py-2 text-[12px] text-[#9AA0A6] transition hover:border-white/[0.14] hover:text-white"
        >
          <Settings size={14} />
          Настройки
        </button>
      </div>

      {detect && (
        <div className="mb-4 rounded-xl border border-white/[0.08] bg-[#1E2028] px-4 py-3">
          <p className="text-[11px] uppercase tracking-[0.2em] text-[#9AA0A6]">Движок</p>
          <p className="mt-1 text-[15px] font-medium text-[#E8EAED]">
            {detect.label}
            <span className="ml-2 font-mono text-[12px] text-[#A78BFA]">{detect.tool}</span>
          </p>
          <p className="mt-1 text-[12px] text-[#9AA0A6]">
            {detect.source} · {detect.confidence}
            {detect.markers.length ? ` · ${detect.markers.join(", ")}` : ""}
          </p>
          {suggested && suggested !== "settings" && (
            <button
              type="button"
              onClick={() => onOpen(suggested)}
              className="mt-3 rounded-lg bg-[#A78BFA] px-3 py-1.5 text-[12px] font-medium text-[#121316]"
            >
              Открыть {detect.tool}
            </button>
          )}
        </div>
      )}

      <div className="grid gap-3 sm:grid-cols-2">
        {MODULES.map((m) => {
          const rec = suggested === m.id;
          return (
            <button
              key={m.id}
              type="button"
              onClick={() => onOpen(m.id)}
              className={`group flex flex-col rounded-xl border p-4 text-left transition ${
                rec
                  ? "border-[#A78BFA]/40 bg-[#A78BFA]/10"
                  : "border-white/[0.08] bg-[#1E2028] hover:border-white/[0.14] hover:bg-[#22252E]"
              }`}
            >
              <div className="flex items-start justify-between gap-3">
                <span className="grid h-10 w-10 place-items-center rounded-lg border border-white/[0.08] bg-[#16181D] text-[#E8EAED]">
                  {m.icon}
                </span>
                <span className="rounded px-2 py-0.5 text-[10px] uppercase tracking-[0.14em] text-[#9AA0A6]">
                  {rec ? "рекоменд." : m.stage}
                </span>
              </div>
              <p className="mt-3 text-[15px] font-medium tracking-[-0.01em] text-[#E8EAED]">{m.title}</p>
              <p className="mt-1 text-[12px] leading-relaxed text-[#9AA0A6]">{m.blurb}</p>
            </button>
          );
        })}
      </div>
    </div>
  );
}
