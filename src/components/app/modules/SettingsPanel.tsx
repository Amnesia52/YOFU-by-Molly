import { Btn } from "../ui";
import type { YofuSettings } from "../../../hooks/useStore";

export default function SettingsPanel({
  settings,
  onChange,
  notify,
}: {
  settings: YofuSettings;
  onChange: (patch: Partial<YofuSettings>) => void;
  notify: (t: string) => void;
}) {
  return (
    <div className="scroll-thin flex min-h-0 flex-1 flex-col overflow-y-auto p-5">
      <p className="text-[10px] uppercase tracking-[0.28em] text-[#9AA0A6]">Настройки</p>
      <h2 className="mt-1 text-[20px] font-medium tracking-[-0.02em] text-[#E8EAED]">YOFU</h2>
      <p className="mt-2 max-w-xl text-[13px] leading-relaxed text-[#9AA0A6]">
        Автодетект смотрит только корень exe и фиксированные маркеры, затем DLL процесса — без полного обхода диска.
      </p>

      <div className="mt-6 max-w-lg space-y-3">
        <label className="flex cursor-pointer items-center justify-between gap-4 rounded-xl border border-white/[0.08] bg-[#1E2028] px-4 py-3">
          <div>
            <p className="text-[14px] font-medium text-[#E8EAED]">Автовыбор инструмента</p>
            <p className="mt-0.5 text-[12px] text-[#9AA0A6]">
              При подключении игры открывать Ren&apos;Py / Web / Unity / сканер по сигнатурам
            </p>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={settings.autoDetectEngine}
            onClick={() => {
              const next = !settings.autoDetectEngine;
              onChange({ autoDetectEngine: next });
              notify(next ? "Автодетект включён" : "Автодетект выключен — выбирайте вручную");
            }}
            className={`relative h-7 w-12 shrink-0 rounded-full transition ${
              settings.autoDetectEngine ? "bg-[#A78BFA]" : "bg-white/15"
            }`}
          >
            <span
              className={`absolute top-0.5 h-6 w-6 rounded-full bg-white transition ${
                settings.autoDetectEngine ? "left-5" : "left-0.5"
              }`}
            />
          </button>
        </label>

        <div className="rounded-xl border border-white/[0.08] bg-[#1E2028] px-4 py-3 text-[12px] text-[#9AA0A6]">
          <p className="font-medium text-[#E8EAED]">Маркеры (корень)</p>
          <ul className="mt-2 list-inside list-disc space-y-1">
            <li>Ren&apos;Py → renpy/ + game/</li>
            <li>RPG Maker → rpg_core.js / rmmz_core.js</li>
            <li>Web → nw.dll / app.asar / www/</li>
            <li>Unity → UnityPlayer.dll / *_Data/</li>
            <li>Unreal → Engine/Binaries/Win64</li>
            <li>Godot → *.pck</li>
          </ul>
        </div>

        <Btn
          variant="ghost"
          onClick={() => {
            onChange({ autoDetectEngine: true });
            notify("Сброшено к умолчанию");
          }}
        >
          Сбросить настройки
        </Btn>
      </div>
    </div>
  );
}
