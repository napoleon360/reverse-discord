import type { CameraEffect } from "./audioPrefs";

export type PresetEffect = "office" | "studio" | "gradient" | "library" | "lounge" | "dawn";

export type Painter2D = {
  fillStyle: string | CanvasGradient | CanvasPattern;
  filter: string;
  globalAlpha: number;
  fillRect: (x: number, y: number, width: number, height: number) => void;
  beginPath: () => void;
  arc: (x: number, y: number, radius: number, start: number, end: number) => void;
  ellipse: (x: number, y: number, rx: number, ry: number, rotation: number, start: number, end: number) => void;
  fill: () => void;
  createLinearGradient: (x0: number, y0: number, x1: number, y1: number) => CanvasGradient;
  createRadialGradient: (x0: number, y0: number, r0: number, x1: number, y1: number, r1: number) => CanvasGradient;
  save: () => void;
  restore: () => void;
};

export const PRESET_EFFECTS: readonly PresetEffect[] = ["office", "studio", "gradient", "library", "lounge", "dawn"];

export const PRESET_WIDTH = 640;
export const PRESET_HEIGHT = 360;

export const EFFECT_GROUPS: ReadonlyArray<{ label: string; effects: readonly CameraEffect[] }> = [
  { label: "Effets", effects: ["none", "blur", "blur-strong", "color", "image"] },
  { label: "Fonds prédéfinis", effects: PRESET_EFFECTS },
];

export function isPreset(effect: CameraEffect): effect is PresetEffect {
  return (PRESET_EFFECTS as readonly string[]).includes(effect);
}

export function seeded(seed: number): () => number {
  let state = seed >>> 0 || 1;
  return () => {
    state ^= state << 13;
    state ^= state >>> 17;
    state ^= state << 5;
    return (state >>> 0) / 4_294_967_296;
  };
}

function vertical(draw: Painter2D, stops: readonly string[], height: number): CanvasGradient {
  const gradient = draw.createLinearGradient(0, 0, 0, height);
  stops.forEach((color, index) => gradient.addColorStop(index / Math.max(1, stops.length - 1), color));
  return gradient;
}

function office(draw: Painter2D, width: number, height: number): void {
  draw.fillStyle = vertical(draw, ["#e9e2d6", "#d8cdbb"], height);
  draw.fillRect(0, 0, width, height);
  draw.fillStyle = vertical(draw, ["#cfe3f2", "#eaf3f8"], height);
  draw.fillRect(width * 0.58, height * 0.12, width * 0.3, height * 0.46);
  draw.fillStyle = "#f6f2ea";
  draw.fillRect(width * 0.725, height * 0.12, width * 0.012, height * 0.46);
  draw.fillRect(width * 0.58, height * 0.34, width * 0.3, height * 0.012);
  draw.fillStyle = "#b89f7f";
  draw.fillRect(width * 0.08, height * 0.3, width * 0.3, height * 0.02);
  draw.fillRect(width * 0.08, height * 0.46, width * 0.3, height * 0.02);
  const random = seeded(7);
  for (let shelf = 0; shelf < 2; shelf += 1) {
    let x = width * 0.09;
    while (x < width * 0.36) {
      const wide = width * (0.012 + random() * 0.012);
      const tall = height * (0.08 + random() * 0.05);
      draw.fillStyle = ["#7d8f86", "#c9a66b", "#8c6f5a", "#a7b4c2"][Math.floor(random() * 4)];
      draw.fillRect(x, height * (0.3 + shelf * 0.16) - tall, wide, tall);
      x += wide + width * 0.004;
    }
  }
  draw.fillStyle = vertical(draw, ["#8a6a4f", "#6f533d"], height);
  draw.fillRect(0, height * 0.78, width, height * 0.22);
}

function studio(draw: Painter2D, width: number, height: number): void {
  draw.fillStyle = "#121418";
  draw.fillRect(0, 0, width, height);
  const spot = draw.createRadialGradient(width * 0.5, height * 0.42, 0, width * 0.5, height * 0.42, width * 0.6);
  spot.addColorStop(0, "#3a3f4a");
  spot.addColorStop(0.55, "#1c1f26");
  spot.addColorStop(1, "#0b0c0f");
  draw.fillStyle = spot;
  draw.fillRect(0, 0, width, height);
}

function gradient(draw: Painter2D, width: number, height: number): void {
  const soft = draw.createLinearGradient(0, 0, width, height);
  soft.addColorStop(0, "#c9d6ff");
  soft.addColorStop(0.5, "#e2c9f2");
  soft.addColorStop(1, "#f7d9c4");
  draw.fillStyle = soft;
  draw.fillRect(0, 0, width, height);
}

function library(draw: Painter2D, width: number, height: number): void {
  draw.fillStyle = "#3b2a20";
  draw.fillRect(0, 0, width, height);
  const random = seeded(19);
  const rows = 5;
  const palette = ["#7a2e2e", "#2e4a7a", "#3d6b4a", "#8a6d3b", "#5a3d6b", "#b08f5e", "#2f2f2f"];
  draw.save();
  draw.filter = "blur(6px)";
  for (let row = 0; row < rows; row += 1) {
    const top = (height / rows) * row;
    draw.fillStyle = "#5c4130";
    draw.fillRect(0, top + height / rows - height * 0.025, width, height * 0.025);
    let x = 0;
    while (x < width) {
      const wide = width * (0.012 + random() * 0.02);
      const tall = (height / rows) * (0.6 + random() * 0.3);
      draw.fillStyle = palette[Math.floor(random() * palette.length)];
      draw.fillRect(x, top + height / rows - height * 0.025 - tall, wide, tall);
      x += wide + 1;
    }
  }
  draw.restore();
}

function lounge(draw: Painter2D, width: number, height: number): void {
  draw.fillStyle = vertical(draw, ["#f4efe6", "#e6ddcf"], height);
  draw.fillRect(0, 0, width, height);
  draw.save();
  draw.filter = "blur(5px)";
  draw.fillStyle = "#9fb3a3";
  draw.fillRect(width * 0.1, height * 0.55, width * 0.8, height * 0.25);
  draw.fillStyle = "#8aa08f";
  draw.fillRect(width * 0.1, height * 0.48, width * 0.8, height * 0.1);
  draw.fillStyle = "#5d7d55";
  draw.beginPath();
  draw.ellipse(width * 0.9, height * 0.42, width * 0.05, height * 0.16, 0, 0, Math.PI * 2);
  draw.fill();
  draw.fillStyle = "#c4a27a";
  draw.fillRect(width * 0.88, height * 0.55, width * 0.04, height * 0.1);
  draw.globalAlpha = 0.6;
  draw.fillStyle = "#fff8e8";
  draw.fillRect(width * 0.2, height * 0.1, width * 0.18, height * 0.26);
  draw.restore();
}

function dawn(draw: Painter2D, width: number, height: number): void {
  draw.fillStyle = vertical(draw, ["#2f3b6b", "#a86f8f", "#f2b48a"], height);
  draw.fillRect(0, 0, width, height);
  const sun = draw.createRadialGradient(width * 0.7, height * 0.68, 0, width * 0.7, height * 0.68, height * 0.3);
  sun.addColorStop(0, "rgba(255, 236, 196, 0.95)");
  sun.addColorStop(1, "rgba(255, 236, 196, 0)");
  draw.fillStyle = sun;
  draw.fillRect(0, 0, width, height);
  draw.fillStyle = "#3d3550";
  draw.beginPath();
  draw.ellipse(width * 0.25, height * 1.05, width * 0.45, height * 0.3, 0, 0, Math.PI * 2);
  draw.fill();
  draw.fillStyle = "#2a2540";
  draw.beginPath();
  draw.ellipse(width * 0.85, height * 1.1, width * 0.5, height * 0.3, 0, 0, Math.PI * 2);
  draw.fill();
}

const PAINTERS: Readonly<Record<PresetEffect, (draw: Painter2D, width: number, height: number) => void>> = {
  office,
  studio,
  gradient,
  library,
  lounge,
  dawn,
};

export function paintPreset(draw: Painter2D, effect: PresetEffect, width: number, height: number): void {
  draw.save();
  draw.filter = "none";
  draw.globalAlpha = 1;
  PAINTERS[effect](draw, width, height);
  draw.restore();
}
