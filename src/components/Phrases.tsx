import { useEffect, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import type { MessageKey } from "../i18n/messages";

const PHRASE_KEYS: MessageKey[] = [
  "splash.phrase0",
  "splash.phrase1",
  "splash.phrase2",
  "splash.phrase3",
];

/** Заставочный блок под логотипом: разделитель, меняющиеся фразы и подсказка «кликните». */
export default function Phrases() {
  const { t } = useI18n();
  const [idx, setIdx] = useState(0);
  const [shown, setShown] = useState(true);

  useEffect(() => {
    let t2: number | undefined;
    const id = window.setInterval(() => {
      setShown(false);
      t2 = window.setTimeout(() => {
        setIdx((i) => (i + 1) % PHRASE_KEYS.length);
        setShown(true);
      }, 1100);
    }, 7500);
    return () => {
      window.clearInterval(id);
      if (t2) window.clearTimeout(t2);
    };
  }, []);

  const phrase = t(PHRASE_KEYS[idx]);

  return (
    <>
      <div
        className="relative mt-[2.6vh] h-px w-[min(240px,50vw)] overflow-hidden bg-gradient-to-r from-transparent via-[#ff9bd0]/45 to-transparent"
        style={{ animation: "rise-in 2s 2.2s both" }}
      >
        <div
          className="absolute inset-y-0 left-0 w-1/4 bg-gradient-to-r from-transparent via-white to-transparent"
          style={{ animation: "shimmer 4.6s ease-in-out infinite" }}
        />
      </div>

      <div className="mt-[2.6vh] flex min-h-[8vh] flex-col items-center" style={{ animation: "rise-in 2s 2.5s both" }}>
        <div
          className="flex flex-col items-center gap-[0.8vh] transition-all duration-1000 ease-out"
          style={{
            opacity: shown ? 1 : 0,
            filter: shown ? "blur(0)" : "blur(6px)",
            transform: shown ? "translateY(0)" : "translateY(5px)",
          }}
        >
          <p
            className="text-[clamp(12px,2vh,18px)] font-light italic text-[#fdf3ff]"
            style={{ letterSpacing: "0.12em", textShadow: "0 1px 12px rgba(0,0,0,0.85)" }}
          >
            {phrase}
          </p>
        </div>
      </div>

      <p
        className="mt-[1.6vh] text-[clamp(10px,1.5vh,14px)] font-normal text-[#ffd0e8]"
        style={{
          letterSpacing: "0.28em",
          marginRight: "-0.28em",
          animation: "rise-in 2s 3.2s both, hint-pulse 3.4s 5.2s ease-in-out infinite",
        }}
      >
        {t("splash.click")}
      </p>
      <p
        className="mt-[1vh] text-[clamp(9px,1.2vh,12px)] font-normal text-[#ff9bd0]/70"
        style={{ letterSpacing: "0.2em", marginRight: "-0.2em" }}
      >
        build 0.1.15
      </p>
    </>
  );
}
