import { surfacesWorn } from "./appearance";
import { NAME_TOKENS, inkFrom, shadeOf } from "./nameShade";
import type { NameInk, Shade } from "./nameShade";

let brush: CanvasRenderingContext2D | null | undefined;

function painted(raw: string): Shade | null {
  if (brush === undefined) {
    const canvas = document.createElement("canvas");
    canvas.width = 1;
    canvas.height = 1;
    brush = canvas.getContext?.("2d", { willReadFrequently: true }) ?? null;
  }
  if (brush === null || !CSS.supports("color", raw)) {
    return null;
  }
  brush.clearRect(0, 0, 1, 1);
  brush.fillStyle = raw;
  brush.fillRect(0, 0, 1, 1);
  const [red, green, blue, alpha] = brush.getImageData(0, 0, 1, 1).data;
  return [red, green, blue, alpha / 255];
}

function worn(): Map<string, string> {
  const style = getComputedStyle(document.documentElement);
  return new Map(NAME_TOKENS.map((name) => [name, style.getPropertyValue(`--rcord-${name}`).trim()]));
}

function inkOf(values: ReadonlyMap<string, string>): NameInk {
  return inkFrom((name) => {
    const raw = values.get(name) ?? "";
    return raw === "" ? null : (shadeOf(raw) ?? painted(raw));
  });
}

export function followSurfaces(set: (ink: NameInk) => void): () => void {
  let signature = "";
  const refresh = (): void => {
    const values = worn();
    const next = [...values.values()].join("|");
    if (next !== signature) {
      signature = next;
      set(inkOf(values));
    }
  };
  const stop = surfacesWorn.subscribe(refresh);
  window.addEventListener("resize", refresh);
  return () => {
    stop();
    window.removeEventListener("resize", refresh);
  };
}
