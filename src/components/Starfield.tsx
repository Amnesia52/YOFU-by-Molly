import { useEffect, useRef } from "react";

interface Star {
  x: number;
  y: number;
  r: number;
  phase: number;
  speed: number;
  base: number;
  color: string;
  flare: boolean;
}

interface Dust {
  x: number;
  y: number;
  r: number;
  vy: number;
  sway: number;
  phase: number;
  alpha: number;
  color: string;
}

interface Meteor {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  max: number;
}

const STAR_COLORS = ["255,255,255", "255,255,255", "200,220,255", "255,215,235", "255,240,200"];
const DUST_COLORS = ["255,140,200", "140,220,255", "200,170,255", "255,220,150"];

/** Звёзды, плывущие огоньки-пылинки и редкие падающие звёзды. */
export default function Starfield() {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    let w = 0;
    let h = 0;
    let raf = 0;
    let stars: Star[] = [];
    let dust: Dust[] = [];
    let meteor: Meteor | null = null;
    let nextMeteor = performance.now() + 5000;
    let last = performance.now();

    const init = () => {
      const count = Math.floor((w * h) / 4800);
      stars = Array.from({ length: count }, () => {
        const big = Math.random() < 0.06;
        return {
          x: Math.random() * w,
          y: Math.pow(Math.random(), 1.5) * h * 0.8,
          r: big ? 1.1 + Math.random() * 0.9 : 0.25 + Math.random() * 0.85,
          phase: Math.random() * Math.PI * 2,
          speed: 0.5 + Math.random() * 1.8,
          base: 0.35 + Math.random() * 0.65,
          color: STAR_COLORS[Math.floor(Math.random() * STAR_COLORS.length)],
          flare: big,
        };
      });
      dust = Array.from({ length: 46 }, () => ({
        x: Math.random() * w,
        y: h * (0.25 + Math.random() * 0.75),
        r: 0.8 + Math.random() * 2,
        vy: 3 + Math.random() * 9,
        sway: 6 + Math.random() * 16,
        phase: Math.random() * Math.PI * 2,
        alpha: 0.18 + Math.random() * 0.4,
        color: DUST_COLORS[Math.floor(Math.random() * DUST_COLORS.length)],
      }));
    };

    const resize = () => {
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      w = canvas.clientWidth;
      h = canvas.clientHeight;
      canvas.width = Math.floor(w * dpr);
      canvas.height = Math.floor(h * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      init();
    };

    const draw = (now: number) => {
      const dt = Math.min((now - last) / 1000, 0.05);
      last = now;
      const t = now / 1000;
      ctx.clearRect(0, 0, w, h);

      // звёзды
      for (const s of stars) {
        const tw = reduce ? 1 : 0.55 + 0.45 * Math.sin(t * s.speed + s.phase);
        const a = s.base * tw;
        ctx.fillStyle = `rgba(${s.color},${a.toFixed(3)})`;
        ctx.beginPath();
        ctx.arc(s.x, s.y, s.r, 0, Math.PI * 2);
        ctx.fill();
        if (s.flare) {
          const len = s.r * 5 * tw;
          ctx.strokeStyle = `rgba(${s.color},${(a * 0.55).toFixed(3)})`;
          ctx.lineWidth = 0.6;
          ctx.beginPath();
          ctx.moveTo(s.x - len, s.y);
          ctx.lineTo(s.x + len, s.y);
          ctx.moveTo(s.x, s.y - len);
          ctx.lineTo(s.x, s.y + len);
          ctx.stroke();
        }
      }

      // пылинки / светлячки
      for (const d of dust) {
        if (!reduce) {
          d.y -= d.vy * dt;
          if (d.y < h * 0.15) {
            d.y = h * 1.02;
            d.x = Math.random() * w;
          }
        }
        const x = d.x + Math.sin(t * 0.4 + d.phase) * d.sway;
        const fade = Math.min(1, Math.max(0, (d.y - h * 0.15) / (h * 0.2)));
        const a = d.alpha * fade * (0.7 + 0.3 * Math.sin(t * 1.3 + d.phase));
        ctx.fillStyle = `rgba(${d.color},${(a * 0.18).toFixed(3)})`;
        ctx.beginPath();
        ctx.arc(x, d.y, d.r * 4, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = `rgba(${d.color},${a.toFixed(3)})`;
        ctx.beginPath();
        ctx.arc(x, d.y, d.r, 0, Math.PI * 2);
        ctx.fill();
      }

      // падающая звезда
      if (!reduce) {
        if (!meteor && now > nextMeteor) {
          const angle = (18 + Math.random() * 14) * (Math.PI / 180);
          const speed = 620 + Math.random() * 300;
          meteor = {
            x: w * (0.45 + Math.random() * 0.5),
            y: h * (0.04 + Math.random() * 0.22),
            vx: -Math.cos(angle) * speed,
            vy: Math.sin(angle) * speed,
            life: 0,
            max: 0.9 + Math.random() * 0.4,
          };
        }
        if (meteor) {
          meteor.life += dt;
          meteor.x += meteor.vx * dt;
          meteor.y += meteor.vy * dt;
          const p = meteor.life / meteor.max;
          const alpha = Math.sin(Math.min(1, p) * Math.PI);
          const len = 150;
          const mag = Math.hypot(meteor.vx, meteor.vy);
          const tx = meteor.x - (meteor.vx / mag) * len;
          const ty = meteor.y - (meteor.vy / mag) * len;
          const g = ctx.createLinearGradient(meteor.x, meteor.y, tx, ty);
          g.addColorStop(0, `rgba(255,245,230,${alpha.toFixed(3)})`);
          g.addColorStop(0.3, `rgba(255,170,220,${(alpha * 0.45).toFixed(3)})`);
          g.addColorStop(1, "rgba(150,120,255,0)");
          ctx.strokeStyle = g;
          ctx.lineWidth = 1.6;
          ctx.lineCap = "round";
          ctx.beginPath();
          ctx.moveTo(meteor.x, meteor.y);
          ctx.lineTo(tx, ty);
          ctx.stroke();
          if (meteor.life >= meteor.max) {
            meteor = null;
            nextMeteor = now + 9000 + Math.random() * 11000;
          }
        }
      }

      raf = requestAnimationFrame(draw);
    };

    resize();
    window.addEventListener("resize", resize);
    raf = requestAnimationFrame(draw);
    return () => {
      window.removeEventListener("resize", resize);
      cancelAnimationFrame(raf);
    };
  }, []);

  return <canvas ref={ref} className="absolute inset-0 h-full w-full" />;
}
