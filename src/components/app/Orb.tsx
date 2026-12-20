import { useEffect, useRef, useState } from "react";

import mollyOrb from "../../assets/molly-orb.png";
import { useI18n } from "../../i18n/I18nProvider";

const SIZE = 96;
const KEY = "yofu:orb";

interface Pos {
  x: number;
  y: number;
}

function initial(): Pos {
  try {
    const raw = window.localStorage.getItem(KEY);
    if (raw) return JSON.parse(raw) as Pos;
  } catch {
    /* ignore */
  }
  return { x: Math.max(24, window.innerWidth - SIZE - 40), y: Math.round(window.innerHeight * 0.52) };
}

const clamp = (p: Pos): Pos => ({
  x: Math.min(Math.max(10, p.x), Math.max(10, window.innerWidth - SIZE - 10)),
  y: Math.min(Math.max(48, p.y), Math.max(48, window.innerHeight - SIZE - 10)),
});

interface Props {
  open: boolean;
  accent: string;
  onToggle: (center: Pos) => void;
}

/** Orb с белым неоном — заметнее поверх игры. */
export default function Orb({ open, accent, onToggle }: Props) {
  const { t } = useI18n();
  const [pos, setPos] = useState<Pos>(() => clamp(initial()));
  const drag = useRef<{ dx: number; dy: number; sx: number; sy: number; moved: boolean } | null>(null);
  const [dragging, setDragging] = useState(false);

  useEffect(() => {
    const onResize = () => setPos((p) => clamp(p));
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  return (
    <button
      type="button"
      aria-label={open ? t("orb.closeMenu") : t("orb.openMenu")}
      className="group fixed z-50 cursor-pointer touch-none select-none border-0 bg-transparent p-0"
      style={{ left: pos.x, top: pos.y, width: SIZE, height: SIZE, animation: "pop-in 0.55s cubic-bezier(.2,.9,.3,1.2) both" }}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = { dx: e.clientX - pos.x, dy: e.clientY - pos.y, sx: e.clientX, sy: e.clientY, moved: false };
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (!d) return;
        if (!d.moved && Math.hypot(e.clientX - d.sx, e.clientY - d.sy) > 5) {
          d.moved = true;
          setDragging(true);
        }
        if (d.moved) setPos(clamp({ x: e.clientX - d.dx, y: e.clientY - d.dy }));
      }}
      onPointerUp={() => {
        const d = drag.current;
        drag.current = null;
        setDragging(false);
        if (!d) return;
        if (d.moved) {
          try {
            window.localStorage.setItem(KEY, JSON.stringify(pos));
          } catch {
            /* ignore */
          }
        } else {
          onToggle({ x: pos.x + SIZE / 2, y: pos.y + SIZE / 2 });
        }
      }}
    >
      <img
        src={mollyOrb}
        alt=""
        draggable={false}
        className={`pointer-events-none absolute inset-0 h-full w-full object-contain transition-transform duration-200 ${
          dragging ? "scale-95" : "group-hover:scale-105"
        }`}
        style={{
          imageRendering: "auto",
          filter: open
            ? `drop-shadow(0 6px 10px rgba(0,0,0,0.45)) drop-shadow(0 0 12px ${accent}88)`
            : "drop-shadow(0 8px 14px rgba(0,0,0,0.55))",
        }}
      />
    </button>
  );
}
