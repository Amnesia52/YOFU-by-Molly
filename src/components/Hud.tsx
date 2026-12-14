import { formatCountdown, useTokyoTime } from "../hooks/useTokyoTime";
import { phasePath } from "./Moon";

function MoonGlyph({ phase }: { phase: number }) {
  return (
    <svg viewBox="0 0 400 400" className="h-[18px] w-[18px] shrink-0" aria-hidden>
      <circle cx="200" cy="200" r="150" fill="#2a2275" />
      <circle cx="200" cy="200" r="150" fill="none" stroke="#c9b8ff" strokeOpacity="0.5" strokeWidth="14" />
      <path d={phasePath(phase)} fill="#fff0c2" />
    </svg>
  );
}

/** Маленькая эмблема — кольцо с серпом, как буква O в логотипе. */
function Mark() {
  return (
    <svg viewBox="0 0 100 100" className="h-[18px] w-[18px]" aria-hidden>
      <defs>
        <mask id="markCrescent">
          <rect width="100" height="100" fill="white" />
          <circle cx="60" cy="40" r="31" fill="black" />
        </mask>
      </defs>
      <circle cx="50" cy="50" r="44" fill="none" stroke="#ffd7ec" strokeWidth="6" />
      <circle cx="50" cy="50" r="31" fill="#fff3c9" mask="url(#markCrescent)" />
    </svg>
  );
}

const label = "text-[clamp(9px,1.2vh,11px)] font-light uppercase text-[#b9aef0]/60";

export default function Hud() {
  const t = useTokyoTime();

  return (
    <>
      {/* верхняя строка (без элементов управления — только состояние) */}
      <header
        className="pointer-events-none absolute inset-x-0 top-0 flex items-center justify-between px-[7vw] pt-[2.2vh]"
        style={{ animation: "rise-in 2s 1.2s both" }}
      >
        <div className="flex items-center gap-3">
          <Mark />
          <span className="text-[clamp(10px,1.35vh,12px)] font-normal text-[#efe4ff]/85" style={{ letterSpacing: "0.55em" }}>
            YOFU
          </span>
        </div>
        <div className="flex items-center gap-2.5">
          <span
            className="h-1.5 w-1.5 rounded-full bg-[#ff6fb5] shadow-[0_0_10px_2px_rgba(255,111,181,0.7)]"
            style={{ animation: "pulse-dot 3.2s ease-in-out infinite" }}
          />
          <span className="text-[clamp(9px,1.25vh,11px)] font-light uppercase text-[#ffc6e3]/75" style={{ letterSpacing: "0.38em" }}>
            Connected to the night
          </span>
        </div>
      </header>

      {/* левый блок: время в Токио */}
      <section
        className="pointer-events-none absolute left-[7vw] top-[7.6vh] border-l border-[#ff9bd0]/25 pl-[1.6vw]"
        style={{ animation: "rise-in 2s 1.5s both" }}
      >
        <p className={label} style={{ letterSpacing: "0.4em" }}>
          東京 · Tokyo
        </p>
        <p className="mt-[0.8vh] flex items-baseline font-extralight leading-none text-[#f4eeff] text-[clamp(40px,7.4vh,84px)]">
          <span>{t.hh}</span>
          <span className="mx-[0.06em] text-[#ff9bd0]/80" style={{ animation: "colon 2s steps(1,end) infinite" }}>
            :
          </span>
          <span>{t.mm}</span>
          <span className="ml-[0.35em] text-[0.3em] font-light text-[#ff9bd0]/70" style={{ letterSpacing: "0.12em" }}>
            {t.ss}
          </span>
        </p>
        <p className="mt-[1.1vh] text-[clamp(10px,1.4vh,13px)] font-light text-[#d9ceff]/70" style={{ letterSpacing: "0.22em" }}>
          {t.weekdayJa} · {t.weekdayEn} {t.day} {t.monthEn}
        </p>
      </section>

      {/* правый блок: до рассвета и луна */}
      <section
        className="pointer-events-none absolute right-[7vw] top-[7.6vh] border-r border-[#ff9bd0]/25 pr-[1.6vw] text-right"
        style={{ animation: "rise-in 2s 1.7s both" }}
      >
        <p className={label} style={{ letterSpacing: "0.4em", marginRight: "-0.4em" }}>
          夜明けまで · Until dawn
        </p>
        <p
          className="mt-[0.8vh] font-extralight leading-none tabular-nums text-[#f4eeff] text-[clamp(28px,5vh,56px)]"
          style={{ letterSpacing: "0.06em" }}
        >
          {formatCountdown(t.untilDawn)}
        </p>
        <p className="mt-[1.1vh] flex items-center justify-end gap-2.5 text-[clamp(10px,1.4vh,13px)] font-light text-[#d9ceff]/70" style={{ letterSpacing: "0.18em" }}>
          <MoonGlyph phase={t.moonPhase} />
          <span>
            月齢 {t.moonAge.toFixed(1)} · {t.moonNameEn}
          </span>
        </p>
        <p className="mt-[0.6vh] text-[clamp(10px,1.4vh,13px)] font-light text-[#d9ceff]/45" style={{ letterSpacing: "0.18em" }}>
          19°C · 晴れ · 62%
        </p>
      </section>

      {/* нижняя строка на «асфальте» */}
      <footer
        className="pointer-events-none absolute inset-x-0 bottom-0 flex h-[max(5vh,34px)] items-center justify-between px-[7vw]"
        style={{
          background: "linear-gradient(180deg, rgba(3,2,12,0.88), #03020a 60%)",
          borderTop: "1px solid rgba(255,155,208,0.12)",
          animation: "rise-in 2s 2.4s both",
        }}
      >
        <span className="text-[clamp(8px,1.15vh,10px)] font-light uppercase text-[#cfc4ff]/65" style={{ letterSpacing: "0.32em" }}>
          YOFU · v1.0.0
        </span>
        <span className="hidden text-[clamp(8px,1.15vh,10px)] font-light text-[#cfc4ff]/55 sm:block" style={{ letterSpacing: "0.32em" }}>
          静かな時間 · Quiet hours
        </span>
        <span className="text-[clamp(8px,1.15vh,10px)] font-light uppercase text-[#cfc4ff]/65" style={{ letterSpacing: "0.32em" }}>
          Stay up a little longer
        </span>
      </footer>
    </>
  );
}
