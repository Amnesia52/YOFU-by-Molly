import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import mollyOrb from "../../assets/molly-orb.png";

const SIZE = 96;

/** Fallback Orb (webview). Основной — native layered. */
export default function OrbOverlay() {
  const [pressed, setPressed] = useState(false);

  return (
    <div
      className="flex h-screen w-screen items-center justify-center"
      style={{ backgroundColor: "transparent", background: "none" }}
    >
      <button
        type="button"
        aria-label="Открыть YOFU"
        className="relative touch-none select-none border-0 bg-transparent p-0"
        style={{ width: SIZE, height: SIZE }}
        onPointerDown={() => setPressed(true)}
        onPointerUp={() => setPressed(false)}
        onPointerLeave={() => setPressed(false)}
        onClick={() => {
          void invoke("orb_open_panel").catch(() => undefined);
        }}
      >
        <img
          src={mollyOrb}
          alt=""
          draggable={false}
          className={`pointer-events-none h-full w-full object-contain transition-transform ${
            pressed ? "scale-95" : "hover:scale-105"
          }`}
          style={{
            imageRendering: "auto",
            filter: "drop-shadow(0 8px 14px rgba(0,0,0,0.55))",
          }}
        />
      </button>
    </div>
  );
}
