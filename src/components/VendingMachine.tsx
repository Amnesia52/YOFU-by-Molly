const CANS = ["#ff5e7a", "#ffd04d", "#4de0c1", "#6c8cff", "#f6f6ff", "#ff9f45"];

/** Светящийся торговый автомат — маяк одинокой ночной улицы. */
export default function VendingMachine() {
  return (
    <div
      className="pointer-events-none absolute left-[11vw] bottom-[calc(max(5vh,34px)-1px)]"
      style={{ height: "22vh", aspectRatio: "120 / 220" }}
    >
      {/* свет на землю и в воздух */}
      <div
        className="absolute left-1/2 top-[88%] h-[18%] w-[300%] -translate-x-1/2 rounded-full"
        style={{
          background: "radial-gradient(closest-side, rgba(150,230,255,0.42), rgba(120,190,255,0.14) 60%, transparent 100%)",
          animation: "vm-flicker 8s steps(1, end) infinite",
        }}
      />
      <div
        className="absolute left-1/2 top-1/2 h-[170%] w-[320%] -translate-x-1/2 -translate-y-1/2 rounded-full mix-blend-screen"
        style={{
          background: "radial-gradient(closest-side, rgba(140,225,255,0.20), rgba(140,200,255,0.06) 55%, transparent 100%)",
          animation: "vm-flicker 8s steps(1, end) infinite",
        }}
      />

      <svg viewBox="0 0 120 220" className="relative h-full w-full" aria-hidden>
        <defs>
          <linearGradient id="vmPanel" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#f2fdff" />
            <stop offset="1" stopColor="#8fdcff" />
          </linearGradient>
          <linearGradient id="vmBody" x1="0" y1="0" x2="1" y2="0">
            <stop offset="0" stopColor="#14123a" />
            <stop offset="0.5" stopColor="#0c0a24" />
            <stop offset="1" stopColor="#07061a" />
          </linearGradient>
        </defs>

        {/* корпус */}
        <rect x="8" y="4" width="104" height="212" rx="5" fill="url(#vmBody)" stroke="#9fe6ff" strokeOpacity="0.25" />

        <g style={{ animation: "vm-flicker 8s steps(1, end) infinite" }}>
          {/* верхняя вывеска */}
          <rect x="15" y="11" width="90" height="17" rx="2" fill="#d9f6ff" />
          <text
            x="60"
            y="23.5"
            textAnchor="middle"
            fontSize="9"
            fontFamily="'Zen Kaku Gothic New','Jost',sans-serif"
            fontWeight="500"
            fill="#1a1a5a"
            textLength="78"
            lengthAdjust="spacingAndGlyphs"
          >
            つめたい・あたたかい
          </text>

          {/* витрина */}
          <rect x="15" y="34" width="90" height="118" rx="2" fill="url(#vmPanel)" />
          {[0, 1, 2].map((row) => {
            const y = 42 + row * 36;
            return (
              <g key={row}>
                {CANS.map((c, i) => (
                  <g key={i}>
                    <rect x={19 + i * 14.4} y={y} width="11" height="24" rx="2.6" fill={c} />
                    <rect x={19 + i * 14.4} y={y} width="3" height="24" rx="1.5" fill="#fff" opacity="0.35" />
                    <rect x={19 + i * 14.4} y={y + 17} width="11" height="7" rx="2.4" fill="#000" opacity="0.14" />
                    <rect x={20.5 + i * 14.4} y={y + 28} width="8" height="3" rx="0.6" fill="#ff3b4a" opacity="0.9" />
                  </g>
                ))}
                <rect x="15" y={y + 33.2} width="90" height="1.2" fill="#0d0b30" opacity="0.25" />
              </g>
            );
          })}
        </g>

        {/* окно выдачи и монетоприёмник */}
        <rect x="19" y="162" width="62" height="38" rx="3" fill="#04030f" stroke="#9fe6ff" strokeOpacity="0.18" />
        <rect x="22" y="165" width="56" height="4" rx="2" fill="#9fe6ff" opacity="0.08" />
        <rect x="87" y="160" width="19" height="42" rx="2" fill="#141240" />
        <rect x="90" y="165" width="13" height="5" rx="1" fill="#05040f" />
        <circle cx="96.5" cy="180" r="2.2" fill="#6bffb0" />
        <circle cx="96.5" cy="188" r="2.2" fill="#ff4b5c" opacity="0.8" />
      </svg>
    </div>
  );
}
