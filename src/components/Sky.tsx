/** Ночное небо: от чернильно-синего к пурпурно-розовому зареву над городом. */
export default function Sky() {
  return (
    <div className="absolute inset-0">
      <div
        className="absolute inset-0"
        style={{
          background:
            "linear-gradient(180deg, #03041a 0%, #070a2e 22%, #100f45 42%, #221463 60%, #44196f 74%, #7a2a7c 87%, #b13d80 100%)",
        }}
      />
      {/* зарево города на горизонте */}
      <div
        className="absolute inset-x-0 bottom-0 h-[70vh]"
        style={{
          background:
            "radial-gradient(ellipse 75% 60% at 50% 100%, rgba(255,92,170,0.38), rgba(190,60,170,0.16) 45%, transparent 75%)",
        }}
      />
      {/* холодное пятно слева, тёплое справа — как свет разных кварталов */}
      <div
        className="absolute bottom-0 left-0 h-[60vh] w-[50vw]"
        style={{
          background:
            "radial-gradient(ellipse 70% 70% at 20% 100%, rgba(80,170,255,0.16), transparent 70%)",
        }}
      />
      <div
        className="absolute bottom-0 right-0 h-[60vh] w-[50vw]"
        style={{
          background:
            "radial-gradient(ellipse 70% 70% at 85% 100%, rgba(255,140,90,0.15), transparent 70%)",
        }}
      />
    </div>
  );
}

/** Низкий туман между небоскрёбами. */
export function Mist() {
  return (
    <div className="pointer-events-none absolute inset-x-[-6vw] bottom-0 h-[50vh]">
      <div
        className="absolute inset-0"
        style={{
          background:
            "linear-gradient(180deg, transparent 0%, rgba(150,70,170,0.10) 45%, rgba(220,90,160,0.20) 100%)",
          animation: "fog-drift 26s ease-in-out infinite",
        }}
      />
    </div>
  );
}
