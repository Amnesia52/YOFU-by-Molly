import { useEffect, type RefObject } from "react";

/**
 * Пишет сглаженные --px / --py (от -1 до 1) в корневой элемент.
 * Пока мышь не двигалась — сцена слегка «дышит» сама.
 */
export function useParallax(ref: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const el = ref.current;
    if (!el) return;

    let tx = 0;
    let ty = 0;
    let x = 0;
    let y = 0;
    let raf = 0;
    let lastMove = -Infinity;

    const onMove = (e: PointerEvent) => {
      tx = (e.clientX / window.innerWidth - 0.5) * 2;
      ty = (e.clientY / window.innerHeight - 0.5) * 2;
      lastMove = performance.now();
    };

    const tick = (now: number) => {
      if (now - lastMove > 4000) {
        tx = Math.sin(now / 9000) * 0.35;
        ty = Math.cos(now / 12000) * 0.18;
      }
      x += (tx - x) * 0.045;
      y += (ty - y) * 0.045;
      el.style.setProperty("--px", x.toFixed(4));
      el.style.setProperty("--py", y.toFixed(4));
      raf = requestAnimationFrame(tick);
    };

    window.addEventListener("pointermove", onMove, { passive: true });
    raf = requestAnimationFrame(tick);
    return () => {
      window.removeEventListener("pointermove", onMove);
      cancelAnimationFrame(raf);
    };
  }, [ref]);
}
