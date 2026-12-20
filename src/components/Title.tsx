import type { ReactNode } from "react";
import { useI18n } from "../i18n/I18nProvider";

/** O — кольцо с вложенным серпом. */
function MoonO() {
  return (
    <svg
      viewBox="0 0 100 100"
      className="logo-letter"
      style={{
        width: "0.74em",
        height: "0.74em",
        background: "none",
        WebkitTextFillColor: "initial",
        marginRight: "0.32em",
        animationDelay: "1.15s",
        overflow: "visible",
      }}
      aria-label="O"
    >
      <defs>
        <linearGradient id="oRing" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#fffaf0" />
          <stop offset="0.45" stopColor="#ffe0f0" />
          <stop offset="1" stopColor="#b79bff" />
        </linearGradient>
        <mask id="oCrescent">
          <rect width="100" height="100" fill="white" />
          <circle cx="60" cy="40" r="31" fill="black" />
        </mask>
      </defs>
      <circle cx="50" cy="50" r="46" fill="none" stroke="url(#oRing)" strokeWidth="5" />
      <circle cx="50" cy="50" r="33" fill="#fff3c9" mask="url(#oCrescent)" />
    </svg>
  );
}

const LETTER_STYLE = (i: number) => ({ animationDelay: `${0.9 + i * 0.16}s`, marginRight: "0.32em" });

/** Логотип YOFU по центру экрана + слот под контент. */
export default function Title({ children }: { children?: ReactNode }) {
  const { t } = useI18n();
  return (
    <div className="pointer-events-none absolute left-1/2 top-[43vh] flex w-[min(92vw,900px)] -translate-x-1/2 flex-col items-center text-center">
      <p
        className="text-[clamp(9px,1.25vh,12px)] font-light text-[#ffb7da]/80"
        style={{ letterSpacing: "0.28em", marginRight: "-0.28em", animation: "rise-in 2s 0.5s both" }}
      >
        {t("splash.greet")}
      </p>

      <div className="mt-[1.4vh]" style={{ filter: "drop-shadow(0 0 18px rgba(255,255,255,0.12))" }}>
        <h1
          className="flex items-baseline font-extralight leading-[0.95]"
          style={{ fontSize: "min(15vh, 20vw)", marginRight: "-0.32em" }}
          aria-label="YOFU"
        >
          <span className="logo-letter" style={LETTER_STYLE(0)}>
            Y
          </span>
          <MoonO />
          <span className="logo-letter" style={LETTER_STYLE(2)}>
            F
          </span>
          <span className="logo-letter" style={LETTER_STYLE(3)}>
            U
          </span>
        </h1>
      </div>

      {children}
    </div>
  );
}
