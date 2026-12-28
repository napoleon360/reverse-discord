import { COMPOSE_SELECTOR } from "./protectedScreen";

export type Bench = {
  worn: () => CSSStyleSheet | null;
  settle: () => void;
  swap: (from: CSSStyleSheet | null, to: CSSStyleSheet | null) => void;
  blame: () => void;
};

export type Look = { shown: boolean; width: number; height: number; cut: number; aside: number; legible: boolean; hits: boolean[] };

const BARE_MARK = "data-rcord-protected-bare";
const COLUMNS = 9;
const LINES = 4;
const COVERED_SHARE = 0.2;
const CUT_SHARE = 0.2;
const ASIDE_SHARE = 0.03;
const TINY_WIDTH = 160;
const TINY_HEIGHT = 28;
const MIN_CONTRAST = 1.6;
const CHECK_MS = 1000;
const FIELDS = "textarea, input:not([type]), input[type='text']";
const LOOK_DELAY_MS = 100;

const spots: ReadonlyArray<[number, number]> = Array.from({ length: COLUMNS * LINES }, (_, index) => [
  ((index % COLUMNS) + Math.random()) / COLUMNS,
  (Math.floor(index / COLUMNS) + Math.random()) / LINES,
]);

let ink: CanvasRenderingContext2D | null = null;

function throughEverything<T>(measure: () => T): T {
  document.documentElement.setAttribute(BARE_MARK, "");
  try {
    return measure();
  } finally {
    document.documentElement.removeAttribute(BARE_MARK);
  }
}

function pixel(colors: readonly string[], base = "#808080"): [number, number, number] {
  ink ??= Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
  if (ink === null) {
    return [0, 0, 0];
  }
  ink.fillStyle = base;
  ink.fillRect(0, 0, 1, 1);
  for (const color of colors) {
    ink.fillStyle = color;
    ink.fillRect(0, 0, 1, 1);
  }
  const { data } = ink.getImageData(0, 0, 1, 1);
  return [data[0], data[1], data[2]];
}

function light(rgb: readonly number[]): number {
  const [red, green, blue] = rgb.map((channel) => {
    const share = channel / 255;
    return share <= 0.04045 ? share / 12.92 : ((share + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

export function contrastOf(one: readonly number[], other: readonly number[]): number {
  const [high, low] = [light(one), light(other)].sort((left, right) => right - left);
  return (high + 0.05) / (low + 0.05);
}

function opaque(zone: HTMLElement): boolean {
  const { backgroundColor } = getComputedStyle(zone);
  return contrastOf(pixel([backgroundColor], "#000000"), pixel([backgroundColor], "#ffffff")) < 1.05;
}

function legible(zone: HTMLElement): boolean {
  if (!opaque(zone)) {
    return false;
  }
  const field = zone.matches(FIELDS) ? zone : zone.querySelector<HTMLElement>(FIELDS);
  if (field === null || field.matches(":disabled")) {
    return true;
  }
  const layers: string[] = [];
  for (let node: Element | null = field; node !== null; node = node === zone ? null : node.parentElement) {
    layers.unshift(getComputedStyle(node).backgroundColor);
  }
  const style = getComputedStyle(field);
  return contrastOf(pixel(layers), pixel([...layers, style.webkitTextFillColor || style.color])) >= MIN_CONTRAST;
}

function hidden(seen: number, whole: number): number {
  return whole > 0 ? Math.round((1 - seen / whole) * 1000) / 1000 : 0;
}

export function onScreen(box: { left: number; top: number; right: number; bottom: number }, width: number, height: number): { left: number; top: number; width: number; height: number; cut: number; aside: number } {
  const left = Math.max(box.left, 0);
  const top = Math.max(box.top, 0);
  const seen = { left, top, width: Math.max(Math.min(box.right, width) - left, 0), height: Math.max(Math.min(box.bottom, height) - top, 0) };
  return { ...seen, cut: hidden(seen.height, box.bottom - box.top), aside: hidden(seen.width, box.right - box.left) };
}

function lookAt(zone: HTMLElement): Look {
  const box = zone.getBoundingClientRect();
  const seen = onScreen(box, document.documentElement.clientWidth, document.documentElement.clientHeight);
  const own = getComputedStyle(zone);
  let shown = box.width > 0 && box.height > 0 && own.visibility === "visible";
  let opacity = 1;
  for (let node: Element | null = zone; node !== null && shown; node = node.parentElement) {
    const style = getComputedStyle(node);
    opacity *= Number(style.opacity);
    shown = opacity >= 0.9 && style.clipPath === "none" && (style.maskImage === "none" || style.maskImage === "");
  }
  return {
    shown,
    width: Math.round(box.width),
    height: Math.round(box.height),
    cut: seen.cut,
    aside: seen.aside,
    legible: legible(zone),
    hits: spots.map(([x, y]) => zone.contains(document.elementFromPoint(seen.left + seen.width * x, seen.top + seen.height * y))),
  };
}

function missing(look: Look): number {
  return look.hits.filter((hit) => !hit).length;
}

export function doubtful(look: Look): boolean {
  return !look.shown || !look.legible || look.width < TINY_WIDTH || look.height < TINY_HEIGHT || look.cut > CUT_SHARE || look.aside > ASIDE_SHARE || missing(look) > look.hits.length * COVERED_SHARE;
}

export function guilty(plain: Look, themed: Look): boolean {
  if (!plain.shown) {
    return false;
  }
  const lost = plain.hits.filter((hit, index) => hit && !themed.hits[index]).length;
  return (
    !themed.shown ||
    (plain.legible && !themed.legible) ||
    themed.width * themed.height < plain.width * plain.height * 0.5 ||
    (themed.cut > CUT_SHARE && themed.cut > plain.cut) ||
    (themed.aside > ASIDE_SHARE && themed.aside > plain.aside) ||
    lost > (plain.hits.length - missing(plain)) * COVERED_SHARE
  );
}

function keepScroll<T>(measure: () => T): T {
  const scrolled = Array.from(document.querySelectorAll("*"))
    .filter((node) => node.scrollTop !== 0 || node.scrollLeft !== 0)
    .map((node) => ({ node, top: node.scrollTop, left: node.scrollLeft }));
  try {
    return measure();
  } finally {
    for (const { node, top, left } of scrolled) {
      if (node.scrollTop !== top || node.scrollLeft !== left) {
        node.scrollTo({ top, left, behavior: "instant" });
      }
    }
  }
}

function zoneOf(target: EventTarget | null): HTMLElement | null {
  return target instanceof Element ? target.closest<HTMLElement>(COMPOSE_SELECTOR) : null;
}

export function guardCompose(bench: Bench): { stop: () => void } {
  let zone: HTMLElement | null = null;
  let clear = false;
  let cleared = "";

  const check = (): void => {
    const sheet = bench.worn();
    if (zone === null || sheet === null || !zone.isConnected) {
      return;
    }
    const watched = zone;
    bench.settle();
    const themed = throughEverything(() => lookAt(watched));
    const signature = JSON.stringify(themed);
    if (!doubtful(themed) || signature === cleared) {
      return;
    }
    const plain = keepScroll(() => {
      bench.swap(sheet, null);
      const seen = throughEverything(() => lookAt(watched));
      bench.swap(null, sheet);
      return seen;
    });
    if (guilty(plain, themed)) {
      bench.blame();
    } else {
      cleared = signature;
    }
  };

  const eyes = new IntersectionObserver(
    (entries) => {
      const last = entries[entries.length - 1];
      clear = "isVisible" in last && last.isVisible === true;
      if (!clear) {
        check();
      }
    },
    { threshold: [0, 0.5, 1], trackVisibility: true, delay: LOOK_DELAY_MS } as IntersectionObserverInit,
  );

  const follow = (next: HTMLElement | null): void => {
    if (next === zone) {
      return;
    }
    eyes.disconnect();
    zone = next;
    clear = false;
    cleared = "";
    if (zone !== null) {
      eyes.observe(zone);
      check();
    }
  };

  const onFocusIn = (event: FocusEvent): void => follow(zoneOf(event.target));
  const onFocusOut = (event: FocusEvent): void => {
    if (event.relatedTarget === null) {
      follow(null);
    }
  };
  const timer = setInterval(() => {
    if (!clear && document.visibilityState === "visible") {
      check();
    }
  }, CHECK_MS);
  document.addEventListener("focusin", onFocusIn, true);
  document.addEventListener("focusout", onFocusOut, true);
  follow(zoneOf(document.activeElement));

  return {
    stop: () => {
      clearInterval(timer);
      eyes.disconnect();
      document.removeEventListener("focusin", onFocusIn, true);
      document.removeEventListener("focusout", onFocusOut, true);
      zone = null;
    },
  };
}
