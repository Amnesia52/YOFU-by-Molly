interface BatCfg {
  top: number; // vh
  size: number; // px
  dur: number; // s
  delay: number; // s (отрицательная — уже в полёте)
  reverse?: boolean;
  flap: number; // s
}

const BATS: BatCfg[] = [
  { top: 13, size: 44, dur: 30, delay: -6, flap: 0.55 },
  { top: 31, size: 28, dur: 40, delay: -22, reverse: true, flap: 0.42 },
  { top: 21, size: 20, dur: 46, delay: -37, flap: 0.36 },
];

function Bat({ flap }: { flap: number }) {
  return (
    <svg viewBox="0 0 64 32" className="h-auto w-full" aria-hidden>
      <g fill="#04030f">
        <g style={{ transformOrigin: "30px 15px", animation: `wing-l ${flap}s ease-in-out infinite` }}>
          <path d="M30 15 C22 5 12 5 1 10 C7 12 8 15 10 19 C13 16 16 17 18 21 C21 18 25 19 30 19 Z" />
        </g>
        <g style={{ transformOrigin: "34px 15px", animation: `wing-r ${flap}s ease-in-out infinite` }}>
          <path d="M34 15 C42 5 52 5 63 10 C57 12 56 15 54 19 C51 16 48 17 46 21 C43 18 39 19 34 19 Z" />
        </g>
        <ellipse cx="32" cy="17" rx="3.4" ry="5.4" />
        <circle cx="32" cy="11.5" r="3.1" />
        <path d="M29.4 10 L29.8 4.6 L32 8.4 Z" />
        <path d="M34.6 10 L34.2 4.6 L32 8.4 Z" />
      </g>
    </svg>
  );
}

/** Силуэты летучих мышей — привет ночным вампирам. */
export default function Bats() {
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      {BATS.map((b, i) => (
        <div
          key={i}
          className="absolute left-0"
          style={{
            top: `${b.top}vh`,
            width: b.size,
            animation: `${b.reverse ? "bat-fly-rev" : "bat-fly"} ${b.dur}s linear infinite`,
            animationDelay: `${b.delay}s`,
            opacity: 0.88,
          }}
        >
          <div style={{ animation: `bat-bob ${3.4 + i * 0.7}s ease-in-out infinite` }}>
            <div style={{ transform: b.reverse ? "scaleX(-1)" : undefined }}>
              <Bat flap={b.flap} />
            </div>
          </div>
        </div>
      ))}
    </div>
  );
}
