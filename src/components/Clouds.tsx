interface CloudCfg {
  top: number; // vh
  w: number; // vw
  h: number; // vh
  dur: number; // s
  phase: number; // 0..1 — где в цикле стартует
  color: string;
  blur: number;
}

const wisp = (c: string) =>
  [
    `radial-gradient(ellipse 28% 52% at 20% 58%, ${c}, transparent 72%)`,
    `radial-gradient(ellipse 38% 70% at 50% 42%, ${c}, transparent 72%)`,
    `radial-gradient(ellipse 26% 44% at 80% 60%, ${c}, transparent 72%)`,
  ].join(",");

const BACK: CloudCfg[] = [
  { top: 6, w: 60, h: 14, dur: 220, phase: 0.2, color: "rgba(110,90,220,0.20)", blur: 16 },
  { top: 33, w: 70, h: 12, dur: 280, phase: 0.62, color: "rgba(170,100,210,0.15)", blur: 20 },
  { top: 50, w: 55, h: 10, dur: 240, phase: 0.9, color: "rgba(235,110,170,0.12)", blur: 18 },
];

const FRONT: CloudCfg[] = [
  { top: 19, w: 46, h: 9, dur: 170, phase: 0.45, color: "rgba(34,20,92,0.50)", blur: 12 },
  { top: 40, w: 62, h: 11, dur: 210, phase: 0.05, color: "rgba(40,22,96,0.38)", blur: 16 },
];

export default function Clouds({ layer }: { layer: "back" | "front" }) {
  const list = layer === "back" ? BACK : FRONT;
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      {list.map((c, i) => (
        <div
          key={i}
          className="absolute left-0"
          style={{
            top: `${c.top}vh`,
            width: `${c.w}vw`,
            height: `${c.h}vh`,
            background: wisp(c.color),
            filter: `blur(${c.blur}px)`,
            animation: `cloud-drift ${c.dur}s linear infinite`,
            animationDelay: `-${(c.dur * c.phase).toFixed(1)}s`,
          }}
        />
      ))}
    </div>
  );
}
