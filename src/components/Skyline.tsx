import { useMemo } from "react";
import { mulberry32, range } from "../utils/random";

const W = 1920;
const H = 420;

type Roof = "flat" | "tank" | "antenna" | "step";

interface Building {
  x: number;
  w: number;
  h: number;
  roof: Roof;
}

interface LayerCfg {
  seed: number;
  minW: number;
  maxW: number;
  minH: number;
  maxH: number;
  gap: [number, number];
  pitchX: number;
  pitchY: number;
  winW: number;
  winH: number;
  lit: number;
  dim: number;
  /** минимальный множитель высоты в центре кадра (под заголовком) */
  valley: number;
}

interface FlickerWin {
  x: number;
  y: number;
  w: number;
  h: number;
  color: string;
  d: number;
  dl: number;
}

interface Sign {
  x: number;
  y: number;
  chars: string[];
  color: string;
  d: number;
  dl: number;
  flicker: boolean;
}

interface LayerData {
  body: string;
  roofLine: string;
  dim: string;
  lit: Record<string, string>;
  flicker: FlickerWin[];
  blinks: { x: number; y: number; d: number; dl: number }[];
  signs: Sign[];
}

const LIT_COLORS = [
  { c: "#ffdb8e", w: 0.58 },
  { c: "#ffb45e", w: 0.14 },
  { c: "#ff7fb6", w: 0.14 },
  { c: "#8fe6ff", w: 0.14 },
];

const SIGN_WORDS = ["ラーメン", "居酒屋", "カラオケ", "BAR", "夜", "酒場", "珈琲", "喫茶"];
const SIGN_COLORS = ["#ff4fa3", "#4de6ff", "#ffb347", "#ff4b5c", "#b98cff"];

function pickLit(r: number) {
  let acc = 0;
  for (const l of LIT_COLORS) {
    acc += l.w;
    if (r <= acc) return l.c;
  }
  return LIT_COLORS[0].c;
}

function generate(cfg: LayerCfg, withSigns = false): LayerData {
  const rand = mulberry32(cfg.seed);
  const buildings: Building[] = [];
  let x = -30;
  while (x < W + 30) {
    const w = Math.round(range(rand, cfg.minW, cfg.maxW));
    let h = range(rand, cfg.minH, cfg.maxH);
    if (rand() < 0.14) h = Math.min(cfg.maxH * 1.12, h * 1.35);
    const dist = Math.min(1, Math.abs(x + w / 2 - W / 2) / 780);
    h *= cfg.valley + (1 - cfg.valley) * Math.pow(dist, 1.2);
    const rr = rand();
    const roof: Roof = rr < 0.18 ? "antenna" : rr < 0.38 ? "tank" : rr < 0.6 ? "step" : "flat";
    buildings.push({ x, w, h: Math.round(h), roof });
    x += w + Math.round(range(rand, cfg.gap[0], cfg.gap[1]));
  }

  let body = "";
  let roofLine = "";
  let dim = "";
  const lit: Record<string, string> = {};
  const flicker: FlickerWin[] = [];
  const blinks: LayerData["blinks"] = [];
  const signs: Sign[] = [];

  buildings.forEach((b, bi) => {
    const top = H - b.h;
    body += `M${b.x} ${H}V${top}h${b.w}V${H}z`;
    roofLine += `M${b.x} ${top}h${b.w}v1.4h${-b.w}z`;

    if (b.roof === "step") {
      const sw = Math.round(b.w * 0.55);
      const sx = b.x + Math.round((b.w - sw) / 2);
      body += `M${sx} ${top}V${top - 9}h${sw}V${top}z`;
      roofLine += `M${sx} ${top - 9}h${sw}v1.2h${-sw}z`;
    } else if (b.roof === "tank") {
      const tw = Math.round(b.w * 0.26);
      const tx = b.x + Math.round(range(rand, 3, b.w - tw - 3));
      body += `M${tx} ${top}V${top - 10}h${tw}V${top}z`;
      body += `M${tx + 2} ${top - 10}V${top - 13}h${tw - 4}V${top - 10}z`;
    } else if (b.roof === "antenna") {
      const ax = b.x + Math.round(b.w / 2);
      const ah = Math.round(range(rand, 22, 52));
      body += `M${ax - 0.7} ${top}V${top - ah}h1.4V${top}z`;
      body += `M${ax - 4} ${top - ah * 0.55}h8v1h-8z`;
      blinks.push({ x: ax, y: top - ah, d: range(rand, 2.4, 4.2), dl: -range(rand, 0, 4) });
    }

    // окна
    const cols = Math.floor((b.w - 6 + (cfg.pitchX - cfg.winW)) / cfg.pitchX);
    const rows = Math.floor((b.h - 14) / cfg.pitchY);
    if (cols < 1 || rows < 1) return;
    const used = cols * cfg.pitchX - (cfg.pitchX - cfg.winW);
    const ox = b.x + (b.w - used) / 2;
    const bias = range(rand, 0.3, 1.9);
    for (let r = 0; r < rows; r++) {
      const wy = top + 9 + r * cfg.pitchY;
      for (let c = 0; c < cols; c++) {
        const wx = ox + c * cfg.pitchX;
        const roll = rand();
        if (roll < cfg.lit * bias) {
          const color = pickLit(rand());
          if (rand() < 0.05) {
            flicker.push({
              x: wx,
              y: wy,
              w: cfg.winW,
              h: cfg.winH,
              color,
              d: range(rand, 5, 13),
              dl: -range(rand, 0, 10),
            });
          } else {
            lit[color] = (lit[color] ?? "") + `M${wx.toFixed(1)} ${wy}h${cfg.winW}v${cfg.winH}h${-cfg.winW}z`;
          }
        } else if (roll < cfg.lit * bias + cfg.dim) {
          dim += `M${wx.toFixed(1)} ${wy}h${cfg.winW}v${cfg.winH}h${-cfg.winW}z`;
        }
      }
    }

    // неоновые вывески на боку зданий
    if (withSigns && b.w >= 58 && b.h >= 84 && bi % 4 === 1) {
      const word = SIGN_WORDS[Math.floor(rand() * SIGN_WORDS.length)];
      const chars = Array.from(word);
      const sh = chars.length * 13 + 8;
      const maxY = top + b.h - sh - 36;
      const minY = top + 24;
      if (maxY > minY) {
        signs.push({
          x: b.x + b.w - 1,
          y: range(rand, minY, maxY),
          chars,
          color: SIGN_COLORS[Math.floor(rand() * SIGN_COLORS.length)],
          d: range(rand, 7, 14),
          dl: -range(rand, 0, 9),
          flicker: rand() < 0.5,
        });
      }
    }
  });

  return { body, roofLine, dim, lit, flicker, blinks, signs };
}

/* ───────── Башни ───────── */

function tokyoTower(cx: number) {
  const base = H;
  const deck1 = H - 166;
  const deck2 = H - 274;
  const top = H - 384;

  const hw = (y: number) => {
    if (y >= deck1) {
      const t = (base - y) / (base - deck1);
      return 20 + (74 - 20) * Math.pow(1 - t, 1.8);
    }
    const t = (deck1 - y) / (deck1 - deck2);
    return 16 - (16 - 5.5) * Math.pow(t, 1.15);
  };

  const ys: number[] = [];
  for (let i = 0; i <= 12; i++) ys.push(base - ((base - deck1) * i) / 12);
  for (let i = 1; i <= 8; i++) ys.push(deck1 - ((deck1 - deck2) * i) / 8);

  let lattice = "";
  let left = "";
  let right = "";
  ys.forEach((y, i) => {
    const l = [cx - hw(y), y];
    const r = [cx + hw(y), y];
    left += `${i ? "L" : "M"}${l[0].toFixed(1)} ${l[1].toFixed(1)}`;
    right += `${i ? "L" : "M"}${r[0].toFixed(1)} ${r[1].toFixed(1)}`;
    lattice += `M${l[0].toFixed(1)} ${y.toFixed(1)}L${r[0].toFixed(1)} ${y.toFixed(1)}`;
    if (i < ys.length - 1) {
      const y2 = ys[i + 1];
      const l2 = cx - hw(y2);
      const r2 = cx + hw(y2);
      lattice += `M${l[0].toFixed(1)} ${y.toFixed(1)}L${r2.toFixed(1)} ${y2.toFixed(1)}`;
      lattice += `M${r[0].toFixed(1)} ${y.toFixed(1)}L${l2.toFixed(1)} ${y2.toFixed(1)}`;
    }
  });

  const antenna = `M${cx} ${deck2}V${top}`;
  return { outline: left + right, lattice, antenna, deck1, deck2, top, cx, hw1: hw(deck1), hw2: hw(deck2) };
}

/* ───────── Компонент ───────── */

const FAR: LayerCfg = {
  seed: 11, minW: 34, maxW: 80, minH: 50, maxH: 215, gap: [0, 4],
  pitchX: 9, pitchY: 12, winW: 3, winH: 4, lit: 0.07, dim: 0.0, valley: 0.62,
};
const MID: LayerCfg = {
  seed: 23, minW: 40, maxW: 92, minH: 70, maxH: 268, gap: [0, 6],
  pitchX: 10, pitchY: 13, winW: 3.5, winH: 5, lit: 0.1, dim: 0.22, valley: 0.5,
};
const NEAR: LayerCfg = {
  seed: 37, minW: 46, maxW: 112, minH: 42, maxH: 190, gap: [2, 14],
  pitchX: 11, pitchY: 14, winW: 4, winH: 6, lit: 0.16, dim: 0.3, valley: 0.72,
};

function Windows({ data, opacity = 1, dimColor, dimOpacity = 0.4 }: { data: LayerData; opacity?: number; dimColor: string; dimOpacity?: number }) {
  return (
    <g>
      <path d={data.dim} fill={dimColor} opacity={dimOpacity} />
      <g opacity={opacity}>
        {Object.entries(data.lit).map(([c, d]) => (
          <path key={c} d={d} fill={c} />
        ))}
        {data.flicker.map((f, i) => (
          <rect
            key={i}
            x={f.x}
            y={f.y}
            width={f.w}
            height={f.h}
            fill={f.color}
            className="win-flicker"
            style={{ ["--d" as string]: `${f.d.toFixed(1)}s`, ["--dl" as string]: `${f.dl.toFixed(1)}s` }}
          />
        ))}
      </g>
    </g>
  );
}

function Blinks({ data }: { data: LayerData }) {
  return (
    <g>
      {data.blinks.map((b, i) => (
        <g key={i} className="blink-light" style={{ ["--d" as string]: `${b.d.toFixed(1)}s`, ["--dl" as string]: `${b.dl.toFixed(1)}s` }}>
          <circle cx={b.x} cy={b.y} r="4.5" fill="#ff2e45" opacity="0.28" />
          <circle cx={b.x} cy={b.y} r="1.5" fill="#ff5160" />
        </g>
      ))}
    </g>
  );
}

export default function Skyline() {
  const far = useMemo(() => generate(FAR), []);
  const mid = useMemo(() => generate(MID), []);
  const near = useMemo(() => generate(NEAR, true), []);
  const tt = useMemo(() => tokyoTower(1490), []);

  const skytreeX = 540;

  return (
    <svg
      viewBox={`0 0 ${W} ${H}`}
      preserveAspectRatio="xMidYMax slice"
      className="absolute bottom-[-2vh] left-[-2vw] h-[46vh] w-[104vw]"
      aria-hidden
    >
      <defs>
        <linearGradient id="farFill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#3b2b8c" />
          <stop offset="1" stopColor="#2a1f70" />
        </linearGradient>
        <linearGradient id="midFill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#1d1355" />
          <stop offset="1" stopColor="#120c3a" />
        </linearGradient>
        <linearGradient id="nearFill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#0d0928" />
          <stop offset="1" stopColor="#060416" />
        </linearGradient>
        <linearGradient id="hazeA" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0.35" stopColor="#c8509c" stopOpacity="0" />
          <stop offset="1" stopColor="#e0609f" stopOpacity="0.42" />
        </linearGradient>
        <linearGradient id="hazeB" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0.45" stopColor="#a84aa0" stopOpacity="0" />
          <stop offset="1" stopColor="#c8509c" stopOpacity="0.32" />
        </linearGradient>
        <linearGradient id="skytreeFill" x1="0" y1="1" x2="0" y2="0">
          <stop offset="0" stopColor="#1c2468" />
          <stop offset="0.6" stopColor="#2f4fb0" />
          <stop offset="1" stopColor="#7fd4ff" />
        </linearGradient>
        <filter id="glow" x="-60%" y="-60%" width="220%" height="220%">
          <feGaussianBlur stdDeviation="2.2" result="b" />
          <feMerge>
            <feMergeNode in="b" />
            <feMergeNode in="b" />
            <feMergeNode in="SourceGraphic" />
          </feMerge>
        </filter>
        <filter id="bigGlow" x="-100%" y="-30%" width="300%" height="160%">
          <feGaussianBlur stdDeviation="5" />
        </filter>
      </defs>

      {/* ── дальний план ── */}
      <path d={far.body} fill="url(#farFill)" />
      <path d={far.roofLine} fill="#d28cff" opacity="0.28" />
      <Windows data={far} opacity={0.4} dimColor="#5a45b0" dimOpacity={0} />

      {/* Токийская башня */}
      <g>
        <g filter="url(#bigGlow)" opacity="0.55">
          <path d={tt.outline + tt.lattice + tt.antenna} stroke="#ff7a3c" strokeWidth="3" fill="none" />
        </g>
        <path d={tt.lattice} stroke="#ff9658" strokeWidth="0.7" fill="none" opacity="0.8" />
        <path d={tt.outline} stroke="#ffa468" strokeWidth="1.4" fill="none" opacity="0.95" />
        <path d={tt.antenna} stroke="#ffb27d" strokeWidth="1.4" fill="none" />
        <rect x={tt.cx - tt.hw1 - 5} y={tt.deck1 - 3} width={(tt.hw1 + 5) * 2} height="6" rx="1" fill="#ffb27d" />
        <rect x={tt.cx - tt.hw2 - 4} y={tt.deck2 - 2} width={(tt.hw2 + 4) * 2} height="4.5" rx="1" fill="#ffb27d" />
        <g className="blink-light" style={{ ["--d" as string]: "3.2s" }}>
          <circle cx={tt.cx} cy={tt.top} r="5" fill="#ff2e45" opacity="0.3" />
          <circle cx={tt.cx} cy={tt.top} r="1.6" fill="#ff6070" />
        </g>
      </g>

      {/* Токийское Скайтри */}
      <g>
        <g filter="url(#bigGlow)" opacity="0.45">
          <path
            d={`M${skytreeX - 15} ${H}L${skytreeX - 6} ${H - 110}L${skytreeX - 3} ${H - 300}L${skytreeX} ${H - 400}L${skytreeX + 3} ${H - 300}L${skytreeX + 6} ${H - 110}L${skytreeX + 15} ${H}Z`}
            fill="#5ec8ff"
          />
        </g>
        <path
          d={`M${skytreeX - 15} ${H}L${skytreeX - 6.5} ${H - 110}L${skytreeX - 4} ${H - 250}L${skytreeX - 2.6} ${H - 300}L${skytreeX - 1.1} ${H - 402}L${skytreeX + 1.1} ${H - 402}L${skytreeX + 2.6} ${H - 300}L${skytreeX + 4} ${H - 250}L${skytreeX + 6.5} ${H - 110}L${skytreeX + 15} ${H}Z`}
          fill="url(#skytreeFill)"
          stroke="#a8e8ff"
          strokeOpacity="0.55"
          strokeWidth="0.6"
        />
        <path
          d={`M${skytreeX} ${H - 20}V${H - 395}`}
          stroke="#c8f2ff"
          strokeWidth="0.8"
          strokeDasharray="1.2 5"
          opacity="0.8"
        />
        <rect x={skytreeX - 11} y={H - 286} width="22" height="8" rx="3.5" fill="#bdeeff" opacity="0.95" />
        <rect x={skytreeX - 7.5} y={H - 313} width="15" height="5.5" rx="2.5" fill="#bdeeff" opacity="0.95" />
        <g className="blink-light" style={{ ["--d" as string]: "3.8s" }}>
          <circle cx={skytreeX} cy={H - 402} r="4.5" fill="#ff2e45" opacity="0.3" />
          <circle cx={skytreeX} cy={H - 402} r="1.4" fill="#ff6070" />
        </g>
      </g>

      <rect width={W} height={H} fill="url(#hazeA)" />

      {/* ── средний план ── */}
      <path d={mid.body} fill="url(#midFill)" />
      <path d={mid.roofLine} fill="#ff8fd0" opacity="0.2" />
      <Windows data={mid} opacity={0.78} dimColor="#3a2c88" dimOpacity={0.4} />
      <Blinks data={mid} />

      <rect width={W} height={H} fill="url(#hazeB)" />

      {/* ── ближний план ── */}
      <path d={near.body} fill="url(#nearFill)" />
      <path d={near.roofLine} fill="#ff9bd8" opacity="0.14" />
      <Windows data={near} opacity={0.95} dimColor="#2a1f6e" dimOpacity={0.42} />
      <Blinks data={near} />

      {/* неоновые вывески */}
      <g fontFamily="'Shippori Mincho','Yu Mincho',serif" fontSize="11" textAnchor="middle">
        {near.signs.map((s, i) => {
          const hgt = s.chars.length * 13 + 8;
          return (
            <g
              key={i}
              filter="url(#glow)"
              className={s.flicker ? "sign-flicker" : undefined}
              style={{ ["--d" as string]: `${s.d.toFixed(1)}s`, ["--dl" as string]: `${s.dl.toFixed(1)}s` }}
            >
              <rect
                x={s.x - 2}
                y={s.y - 4}
                width="17"
                height={hgt}
                rx="2"
                fill="rgba(5,3,20,0.55)"
                stroke={s.color}
                strokeWidth="1.1"
              />
              <text x={s.x + 6.5} y={s.y + 7} fill={s.color}>
                {s.chars.map((ch, k) => (
                  <tspan key={k} x={s.x + 6.5} dy={k === 0 ? 0 : 13}>
                    {ch}
                  </tspan>
                ))}
              </text>
            </g>
          );
        })}
      </g>

      {/* нижний мрак у земли */}
      <rect y={H - 40} width={W} height="40" fill="#03020c" opacity="0.55" />
    </svg>
  );
}
