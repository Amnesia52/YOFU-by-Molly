const R = 150;
const C = 200;

/** Путь освещённой части диска. phase: 0 — новолуние, 0.5 — полнолуние (растущая — свет справа). */
export function phasePath(phase: number, r = R, cx = C, cy = C) {
  const angle = phase * 2 * Math.PI;
  const k = Math.cos(angle);
  const rx = Math.abs(k) * r;
  const waxing = phase <= 0.5;
  const gibbous = k < 0;
  const limb = waxing ? 1 : 0;
  // Терминатор: у серпа выгибается наружу света, у «полной» части — внутрь тени
  const term = waxing ? (gibbous ? 1 : 0) : gibbous ? 0 : 1;
  return `M${cx} ${cy - r} A${r} ${r} 0 0 ${limb} ${cx} ${cy + r} A${rx.toFixed(2)} ${r} 0 0 ${term} ${cx} ${cy - r} Z`;
}

const CRATERS: [number, number, number, number, number][] = [
  [150, 150, 34, 26, 0.3],
  [236, 128, 24, 20, 0.22],
  [262, 214, 40, 32, 0.28],
  [180, 250, 30, 24, 0.24],
  [130, 220, 18, 14, 0.2],
  [300, 150, 16, 13, 0.18],
  [215, 300, 22, 16, 0.2],
  [215, 190, 12, 10, 0.16],
];

export default function Moon() {
  return (
    <div
      className="absolute left-1/2 top-[25vh] -translate-x-1/2 -translate-y-1/2"
      style={{ width: "min(32vh, 54vw)", aspectRatio: "1" }}
    >
      {/* внешнее мягкое гало */}
      <div
        className="absolute -inset-[140%] rounded-full mix-blend-screen"
        style={{
          background:
            "radial-gradient(closest-side, rgba(255,226,160,0.22), rgba(200,120,255,0.13) 36%, rgba(80,50,180,0.08) 62%, transparent 100%)",
          animation: "breathe 10s ease-in-out infinite",
        }}
      />
      {/* ближнее сияние */}
      <div
        className="absolute -inset-[38%] rounded-full mix-blend-screen"
        style={{
          background:
            "radial-gradient(closest-side, rgba(255,238,190,0.5), rgba(255,200,160,0.16) 58%, transparent 100%)",
        }}
      />
      {/* дымка-кольца вокруг луны */}
      <div
        className="absolute -inset-[24%] rounded-full border border-[#ffe9c0]/10"
        style={{ animation: "halo-ring 9s ease-in-out infinite" }}
      />
      <div
        className="absolute -inset-[54%] rounded-full border border-[#e9c0ff]/[0.06]"
        style={{ animation: "halo-ring 12s ease-in-out infinite", animationDelay: "-4s" }}
      />

      <svg viewBox="0 0 400 400" className="relative h-full w-full" aria-hidden>
        <defs>
          <radialGradient id="moonBody" cx="62%" cy="40%" r="75%">
            <stop offset="0" stopColor="#fffdf0" />
            <stop offset="0.5" stopColor="#fff0c4" />
            <stop offset="0.85" stopColor="#f0cfb8" />
            <stop offset="1" stopColor="#d6a6c2" />
          </radialGradient>
          <filter id="moonSoft" x="-10%" y="-10%" width="120%" height="120%">
            <feGaussianBlur stdDeviation="2.4" />
          </filter>
          <filter id="maria" x="-30%" y="-30%" width="160%" height="160%">
            <feGaussianBlur stdDeviation="5" />
          </filter>
          <mask id="moonPhase">
            <rect width="400" height="400" fill="black" />
            <path d={phasePath(0.385)} fill="white" filter="url(#moonSoft)" />
          </mask>
          <clipPath id="moonDisc">
            <circle cx={C} cy={C} r={R} />
          </clipPath>
        </defs>

        {/* пепельный свет на тёмной стороне */}
        <circle cx={C} cy={C} r={R} fill="#2a2275" opacity="0.32" />
        <circle cx={C} cy={C} r={R} fill="none" stroke="#b8a6ff" strokeOpacity="0.1" />

        <g mask="url(#moonPhase)">
          <circle cx={C} cy={C} r={R} fill="url(#moonBody)" />
          <g clipPath="url(#moonDisc)" filter="url(#maria)">
            {CRATERS.map(([x, y, rx, ry, o], i) => (
              <ellipse key={i} cx={x} cy={y} rx={rx} ry={ry} fill="#c99a6b" opacity={o} />
            ))}
          </g>
          {/* лёгкая «зернистость» поверхности */}
          <g clipPath="url(#moonDisc)" opacity="0.5">
            {CRATERS.map(([x, y, rx, ry], i) => (
              <ellipse
                key={i}
                cx={x + 6}
                cy={y + 6}
                rx={rx * 0.28}
                ry={ry * 0.28}
                fill="none"
                stroke="#b9855a"
                strokeOpacity="0.35"
                strokeWidth="1.2"
              />
            ))}
          </g>
        </g>
      </svg>
    </div>
  );
}
