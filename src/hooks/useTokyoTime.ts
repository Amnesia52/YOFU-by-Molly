import { useEffect, useState } from "react";

export interface TokyoTime {
  hh: string;
  mm: string;
  ss: string;
  weekdayJa: string;
  weekdayEn: string;
  day: string;
  monthEn: string;
  /** секунд до «рассвета» (05:30 JST) */
  untilDawn: number;
  moonAge: number;
  moonPhase: number; // 0..1
  moonNameEn: string;
}

const tz = "Asia/Tokyo";

const timeFmt = new Intl.DateTimeFormat("en-GB", {
  timeZone: tz,
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hourCycle: "h23",
});
const jaWeek = new Intl.DateTimeFormat("ja-JP", { timeZone: tz, weekday: "long" });
const enWeek = new Intl.DateTimeFormat("en-GB", { timeZone: tz, weekday: "short" });
const dayFmt = new Intl.DateTimeFormat("en-GB", { timeZone: tz, day: "2-digit" });
const monthFmt = new Intl.DateTimeFormat("en-GB", { timeZone: tz, month: "short" });

const SYNODIC = 29.530588853;
const KNOWN_NEW_MOON = Date.UTC(2000, 0, 6, 18, 14);

function moonName(age: number) {
  if (age < 1.85) return "New Moon";
  if (age < 5.54) return "Waxing Crescent";
  if (age < 9.22) return "First Quarter";
  if (age < 12.91) return "Waxing Gibbous";
  if (age < 16.61) return "Full Moon";
  if (age < 20.3) return "Waning Gibbous";
  if (age < 23.99) return "Last Quarter";
  if (age < 27.68) return "Waning Crescent";
  return "New Moon";
}

function compute(d: Date): TokyoTime {
  const [hh, mm, ss] = timeFmt.format(d).split(":");
  const secOfDay = Number(hh) * 3600 + Number(mm) * 60 + Number(ss);
  const dawn = 5 * 3600 + 30 * 60;
  const untilDawn = (dawn - secOfDay + 86400) % 86400;

  const days = (d.getTime() - KNOWN_NEW_MOON) / 86400000;
  const moonAge = ((days % SYNODIC) + SYNODIC) % SYNODIC;

  return {
    hh,
    mm,
    ss,
    weekdayJa: jaWeek.format(d),
    weekdayEn: enWeek.format(d),
    day: dayFmt.format(d),
    monthEn: monthFmt.format(d),
    untilDawn,
    moonAge,
    moonPhase: moonAge / SYNODIC,
    moonNameEn: moonName(moonAge),
  };
}

export function useTokyoTime(): TokyoTime {
  const [t, setT] = useState(() => compute(new Date()));
  useEffect(() => {
    const id = window.setInterval(() => setT(compute(new Date())), 1000);
    return () => window.clearInterval(id);
  }, []);
  return t;
}

export const pad2 = (n: number) => String(n).padStart(2, "0");

export function formatCountdown(sec: number) {
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  return `${pad2(h)}:${pad2(m)}:${pad2(s)}`;
}
