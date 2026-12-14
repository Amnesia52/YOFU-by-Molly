import type { ButtonHTMLAttributes, ReactNode } from "react";
import { cn } from "../../utils/cn";

/** 60% фон / 30% панели / 10% акцент — строгий pro chrome */
export const glass =
  "bg-[rgba(30,32,40,0.92)] backdrop-blur-xl border border-white/[0.08] shadow-[0_20px_60px_-24px_rgba(0,0,0,0.75)]";

export const panelCard =
  "rounded-xl border border-white/[0.08] bg-[#1E2028]";

export const field =
  "h-9 rounded-lg bg-[#16181D] border border-white/[0.08] px-3 text-[13px] text-[#E8EAED] placeholder:text-white/30 outline-none transition focus:border-[#A78BFA]/55 focus:bg-[#1A1C22] focus:shadow-[0_0_0_3px_rgba(167,139,250,0.12)] disabled:opacity-40 [color-scheme:dark] font-sans";

export const monoField =
  `${field} font-mono tabular-nums tracking-normal`;

type Variant = "primary" | "ghost" | "danger" | "plain";
type Size = "sm" | "md" | "lg";

const variants: Record<Variant, string> = {
  primary:
    "bg-[#A78BFA] text-[#121316] hover:bg-[#B8A1FF] border border-transparent",
  ghost:
    "bg-transparent border border-white/[0.08] text-[#E8EAED] hover:bg-white/[0.06] hover:border-white/[0.14]",
  danger: "border border-[#ff4b5c]/35 text-[#ff9aa6] bg-[#ff4b5c]/[0.06] hover:bg-[#ff4b5c]/15",
  plain: "text-[#9AA0A6] hover:text-white hover:bg-white/[0.06]",
};

const sizes: Record<Size, string> = {
  sm: "h-8 px-3 text-[12px] gap-1.5",
  md: "h-9 px-4 text-[13px] gap-2",
  lg: "h-11 px-6 text-[14px] gap-2.5",
};

interface BtnProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  size?: Size;
  icon?: ReactNode;
}

export function Btn({ variant = "ghost", size = "md", icon, className, children, ...rest }: BtnProps) {
  return (
    <button
      {...rest}
      className={cn(
        "inline-flex cursor-pointer items-center justify-center whitespace-nowrap rounded-lg font-medium tracking-[-0.01em] transition duration-150 active:scale-[0.98] disabled:pointer-events-none disabled:opacity-40",
        variants[variant],
        sizes[size],
        className,
      )}
    >
      {icon}
      {children}
    </button>
  );
}

export function IconBtn({
  className,
  children,
  active,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { active?: boolean }) {
  return (
    <button
      {...rest}
      className={cn(
        "grid h-8 w-8 cursor-pointer place-items-center rounded-lg text-[#9AA0A6] transition hover:bg-white/[0.06] hover:text-white active:scale-95 disabled:opacity-30",
        active && "bg-[#A78BFA]/15 text-[#A78BFA]",
        className,
      )}
    >
      {children}
    </button>
  );
}
