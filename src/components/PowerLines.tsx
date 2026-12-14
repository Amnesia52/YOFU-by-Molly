/** Опоры и провода в переднем плане — классика ночного Токио. */

const POLE_L = 64;
const POLE_R = 1856;

interface Wire {
  ax: number;
  bx: number;
  y: number;
  dip: number;
}

const WIRES: Wire[] = [
  { ax: 14, bx: 1806, y: 216, dip: 158 },
  { ax: 64, bx: 1856, y: 216, dip: 168 },
  { ax: 114, bx: 1906, y: 216, dip: 178 },
  { ax: 34, bx: 1826, y: 304, dip: 120 },
  { ax: 94, bx: 1886, y: 304, dip: 130 },
];

function Pole({ x, flip = false }: { x: number; flip?: boolean }) {
  const s = flip ? -1 : 1;
  return (
    <g>
      {/* ствол */}
      <path d={`M${x - 7} 1100V140l2 -10h10l2 10V1100z`} fill="#05040f" />
      <path d={`M${x + 6} 1100V150`} stroke="#ff7cc4" strokeOpacity="0.22" strokeWidth="1.2" />
      {/* траверсы */}
      <rect x={x - 66} y="209" width="132" height="8" rx="1" fill="#05040f" />
      <rect x={x - 46} y="298" width="92" height="7" rx="1" fill="#05040f" />
      {/* изоляторы */}
      {[-50, 0, 50].map((o) => (
        <rect key={o} x={x + o - 3} y="199" width="6" height="11" rx="2" fill="#07061a" />
      ))}
      {[-30, 30].map((o) => (
        <rect key={o} x={x + o - 3} y="289" width="6" height="10" rx="2" fill="#07061a" />
      ))}
      {/* трансформатор */}
      <g transform={`translate(${x + s * 18} 372)`}>
        <rect x="0" y="0" width="30" height="66" rx="6" fill="#05040f" />
        <rect x="2" y="2" width="3" height="62" rx="1.5" fill="#ff7cc4" opacity="0.14" />
        <rect x="-4" y="12" width="38" height="3" fill="#05040f" />
        <rect x="-4" y="50" width="38" height="3" fill="#05040f" />
      </g>
      {/* таблички и провода вниз */}
      <rect x={x - 22} y="520" width="14" height="24" rx="1" fill="#05040f" />
      <path d={`M${x - 15} 305V520`} stroke="#05040f" strokeWidth="1.4" />
    </g>
  );
}

export default function PowerLines() {
  return (
    <svg
      viewBox="0 0 1920 1080"
      preserveAspectRatio="xMidYMax slice"
      className="absolute inset-0 h-full w-full"
      aria-hidden
    >
      <g style={{ animation: "wire-sway 9s ease-in-out infinite" }}>
        {WIRES.map((w, i) => (
          <path
            key={i}
            d={`M${w.ax} ${w.y}Q${(w.ax + w.bx) / 2} ${w.y + w.dip * 2} ${w.bx} ${w.y}`}
            fill="none"
            stroke="#05040f"
            strokeWidth={i < 3 ? 1.6 : 1.3}
            strokeLinecap="round"
          />
        ))}

      </g>
      <Pole x={POLE_L} />
      <Pole x={POLE_R} flip />
    </svg>
  );
}
