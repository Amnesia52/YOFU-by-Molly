import type { CSSProperties, ReactNode } from "react";
import { cn } from "../utils/cn";

interface Props {
  /** смещение в пикселях при крайнем положении мыши */
  x?: number;
  y?: number;
  className?: string;
  style?: CSSProperties;
  children: ReactNode;
}

/** Обёртка, двигающая слой в зависимости от --px / --py корня. */
export default function Parallax({ x = 0, y = 0, className = "", style, children }: Props) {
  return (
    <div
      className={cn("pointer-events-none absolute inset-0 will-change-transform", className)}
      style={{
        transform: `translate3d(calc(var(--px, 0) * ${x}px), calc(var(--py, 0) * ${y}px), 0)`,
        ...style,
      }}
    >
      {children}
    </div>
  );
}
