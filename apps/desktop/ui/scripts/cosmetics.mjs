import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { DECORATION_ITEMS, EFFECT_ITEMS, NAMEPLATE_ITEMS } from "../src/lib/cosmetics.ts";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "public", "assets", "cosmetics");
const CENTER = 60;
const TAU = Math.PI * 2;

function seeded(seed) {
  let state = seed >>> 0;
  return () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 4294967296;
  };
}

function round(value) {
  return Math.round(value * 100) / 100;
}

function polar(radius, degrees) {
  const angle = (degrees * Math.PI) / 180;
  return [round(CENTER + radius * Math.cos(angle)), round(CENTER + radius * Math.sin(angle))];
}

function document(viewBox, body, extra = "") {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${viewBox}"${extra}>${body}</svg>\n`;
}

function linear(id, colors, x2 = "1", y2 = "0") {
  const stops = colors
    .map((color, index) => `<stop offset="${round(index / Math.max(1, colors.length - 1))}" stop-color="${color}"/>`)
    .join("");
  return `<linearGradient id="${id}" x1="0" y1="0" x2="${x2}" y2="${y2}">${stops}</linearGradient>`;
}

function spin(still, seconds, reverse = false) {
  if (still) {
    return "";
  }
  const to = reverse ? -360 : 360;
  return `<animateTransform attributeName="transform" type="rotate" from="0 ${CENTER} ${CENTER}" to="${to} ${CENTER} ${CENTER}" dur="${seconds}s" repeatCount="indefinite"/>`;
}

function sway(still, degrees, seconds) {
  if (still) {
    return "";
  }
  return `<animateTransform attributeName="transform" type="rotate" values="${-degrees} ${CENTER} ${CENTER};${degrees} ${CENTER} ${CENTER};${-degrees} ${CENTER} ${CENTER}" dur="${seconds}s" repeatCount="indefinite"/>`;
}

function pulse(still, values, seconds, begin = 0) {
  if (still) {
    return "";
  }
  return `<animate attributeName="opacity" values="${values}" dur="${seconds}s" begin="${round(begin)}s" repeatCount="indefinite"/>`;
}

function ring(radius, stroke, width, extra = "") {
  return `<circle cx="${CENTER}" cy="${CENTER}" r="${radius}" fill="none" stroke="${stroke}" stroke-width="${width}"${extra}/>`;
}

function star(x, y, size, fill) {
  const inner = size * 0.32;
  const points = [];
  for (let index = 0; index < 8; index += 1) {
    const radius = index % 2 === 0 ? size : inner;
    const angle = (index * Math.PI) / 4 - Math.PI / 2;
    points.push(`${round(x + radius * Math.cos(angle))},${round(y + radius * Math.sin(angle))}`);
  }
  return `<polygon points="${points.join(" ")}" fill="${fill}"/>`;
}

function petal(x, y, angle, length, width, fill) {
  return `<ellipse cx="${round(x)}" cy="${round(y)}" rx="${width}" ry="${length}" fill="${fill}" transform="rotate(${round(angle)} ${round(x)} ${round(y)})"/>`;
}

function leaf(x, y, angle, size, fill) {
  const tip = size;
  const side = size * 0.5;
  return `<path d="M0 0 C ${side} ${-side} ${side} ${-tip * 0.9} 0 ${-tip} C ${-side} ${-tip * 0.9} ${-side} ${-side} 0 0 Z" fill="${fill}" transform="translate(${round(x)} ${round(y)}) rotate(${round(angle)})"/>`;
}

const DECORATIONS = {
  gold(still, [light, mid, deep]) {
    const rays = Array.from({ length: 16 }, (_, index) => {
      const [x1, y1] = polar(56.5, index * 22.5);
      const [x2, y2] = polar(index % 2 === 0 ? 59.5 : 58, index * 22.5);
      return `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="${index % 2 === 0 ? light : mid}" stroke-width="2" stroke-linecap="round"/>`;
    }).join("");
    return `<defs>${linear("g", [light, mid, deep, mid, light], "1", "1")}</defs>${ring(55, mid, 8, ' opacity="0.25"')}${ring(54, "url(#g)", 3.5)}<g>${rays}${spin(still, 28)}</g>`;
  },
  aurora(still, [first, second, third]) {
    return `<defs>${linear("p", [first, second, third, first], "1", "1")}</defs><g>${ring(54, "url(#p)", 5)}${ring(58.2, second, 1.2, ' stroke-dasharray="2 6" opacity="0.7"')}${spin(still, 12)}</g>`;
  },
  sakura(still, [blossom, heart, stem]) {
    const flowers = [200, 222, 244, 266, 288, 310, 332, 140, 40].map((angle) => {
      const [x, y] = polar(55, angle);
      const petals = Array.from({ length: 5 }, (_, index) => {
        const direction = index * 72 + angle;
        const [px, py] = [x + 2.6 * Math.cos((direction * Math.PI) / 180), y + 2.6 * Math.sin((direction * Math.PI) / 180)];
        return petal(px, py, direction + 90, 2.4, 1.6, blossom);
      }).join("");
      return `${petals}<circle cx="${x}" cy="${y}" r="1.2" fill="${heart}"/>`;
    });
    return `<g>${ring(55, stem, 1.8, ' opacity="0.85"')}${flowers.join("")}${sway(still, 4, 6)}</g>`;
  },
  frost(still, [ice, sky, lilac]) {
    const shards = Array.from({ length: 6 }, (_, index) => {
      const angle = index * 60 - 90;
      const [x, y] = polar(56, angle);
      return `<polygon points="0,-7 2.4,0 0,7 -2.4,0" fill="${index % 2 === 0 ? ice : lilac}" stroke="${sky}" stroke-width="0.6" transform="translate(${x} ${y}) rotate(${angle + 90})">${pulse(still, "0.55;1;0.55", 3, index * 0.5)}</polygon>`;
    }).join("");
    return `<defs>${linear("f", [ice, sky, lilac], "1", "1")}</defs>${ring(54, "url(#f)", 3)}${ring(57.5, ice, 0.8, ' opacity="0.6"')}${shards}`;
  },
  neon(still, [cyan, lime, pink]) {
    const nodes = Array.from({ length: 8 }, (_, index) => {
      const angle = index * 45 + 22.5;
      const [x1, y1] = polar(53, angle);
      const [x2, y2] = polar(57.5, angle);
      return `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="${lime}" stroke-width="1"/><circle cx="${x2}" cy="${y2}" r="1.6" fill="${pink}"/>`;
    }).join("");
    const dash = still
      ? ""
      : `<animate attributeName="stroke-dashoffset" from="0" to="-64" dur="4s" repeatCount="indefinite"/>`;
    return `${ring(53, cyan, 2.2)}<circle cx="${CENTER}" cy="${CENTER}" r="57.5" fill="none" stroke="${lime}" stroke-width="1.4" stroke-dasharray="10 6">${dash}</circle>${nodes}`;
  },
  stellar(still, [pale, periwinkle, gold]) {
    const stars = [0, 120, 240]
      .map((angle, index) => {
        const [x, y] = polar(56, angle);
        return star(x, y, index === 0 ? 5.6 : 4.2, index === 0 ? gold : pale);
      })
      .join("");
    return `${ring(52.5, periwinkle, 2.6)}<g>${ring(56.5, pale, 1.4, ' opacity="0.75"')}${stars}${spin(still, 18)}</g>`;
  },
  ember(still, [glow, flame, ash]) {
    const random = seeded(7);
    const sparks = Array.from({ length: 7 }, (_, index) => {
      const angle = 40 + index * 16 + random() * 6;
      const [x, y] = polar(56, angle);
      const motion = still
        ? ""
        : `<animate attributeName="cy" values="${y};${round(y - 9)}" dur="2.6s" begin="${round(index * 0.37)}s" repeatCount="indefinite"/><animate attributeName="opacity" values="1;0" dur="2.6s" begin="${round(index * 0.37)}s" repeatCount="indefinite"/>`;
      return `<circle cx="${x}" cy="${y}" r="${round(1 + random() * 0.8)}" fill="${index % 2 === 0 ? glow : flame}">${motion}</circle>`;
    }).join("");
    return `<defs>${linear("e", [glow, flame, ash], "0", "1")}</defs>${ring(54, flame, 7, ' opacity="0.22"')}${ring(54, "url(#e)", 3.5)}${sparks}`;
  },
  ocean(still, [foam, sea, deep]) {
    const wave = (phase) => {
      const points = [];
      for (let step = 0; step <= 144; step += 1) {
        const theta = (step / 144) * TAU;
        const radius = 55 + 2.2 * Math.sin(8 * theta + phase);
        points.push(`${round(CENTER + radius * Math.cos(theta))},${round(CENTER + radius * Math.sin(theta))}`);
      }
      return `M${points.join(" L")} Z`;
    };
    return `<defs>${linear("o", [foam, sea, deep], "1", "1")}</defs><g><path d="${wave(0)}" fill="none" stroke="url(#o)" stroke-width="3" stroke-linejoin="round"/>${spin(still, 20)}</g><g><path d="${wave(Math.PI)}" fill="none" stroke="${foam}" stroke-width="1.2" opacity="0.55"/>${spin(still, 26, true)}</g>`;
  },
  wings(still, [light, gold, bronze]) {
    const feathers = (mirror) => {
      const shapes = [0, 1, 2, 3]
        .map((index) => {
          const top = 38 + index * 8;
          return `<path d="M14 ${top + 6} C 6 ${top + 2} 2 ${top - 4} 1 ${top - 10} C 7 ${top - 6} 12 ${top - 2} 16 ${top + 2} Z" fill="${index % 2 === 0 ? gold : light}" stroke="${bronze}" stroke-width="0.5"/>`;
        })
        .join("");
      const flap = still
        ? ""
        : `<animateTransform attributeName="transform" type="rotate" values="0 16 60;${mirror ? 5 : -5} 16 60;0 16 60" dur="3s" repeatCount="indefinite"/>`;
      return `<g transform="${mirror ? "translate(120 0) scale(-1 1)" : ""}"><g>${shapes}${flap}</g></g>`;
    };
    return `<defs>${linear("w", [light, gold, bronze], "0", "1")}</defs>${ring(54, "url(#w)", 2.6)}${feathers(false)}${feathers(true)}`;
  },
  ivy(still, [green, rust, bark]) {
    const leaves = Array.from({ length: 15 }, (_, index) => {
      const angle = 18 + index * 10.3;
      const [x, y] = polar(55, angle);
      return leaf(x, y, angle + (index % 2 === 0 ? 50 : 130), 7.5, index % 3 === 0 ? green : rust);
    }).join("");
    const [sx, sy] = polar(55, 14);
    const [ex, ey] = polar(55, 166);
    return `<g><path d="M${sx} ${sy} A55 55 0 0 1 ${ex} ${ey}" fill="none" stroke="${bark}" stroke-width="2.4" stroke-linecap="round"/>${leaves}${sway(still, 3, 7)}</g>${ring(54, bark, 1, ' opacity="0.45"')}`;
  },
  nebula(still, [violet, indigo, rose]) {
    const blobs = [
      [0, violet],
      [130, indigo],
      [250, rose],
    ]
      .map(([angle, color]) => {
        const [x, y] = polar(55, angle);
        return `<circle cx="${x}" cy="${y}" r="7.5" fill="${color}" opacity="0.55" filter="url(#n)"/>`;
      })
      .join("");
    return `<defs>${linear("m", [violet, indigo, rose], "1", "1")}<filter id="n" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="2.6"/></filter></defs>${ring(54, "url(#m)", 4.5, ' opacity="0.95"')}<g>${blobs}${spin(still, 16)}</g>`;
  },
  crest(still, [gold, royal, crimson]) {
    const shine = still
      ? ""
      : `<animate attributeName="opacity" values="0;0.8;0" dur="3.2s" repeatCount="indefinite"/>`;
    return `${ring(54, gold, 3)}${ring(50.8, royal, 1.4)}<path d="M50 99 H70 V108 C70 114 64 118 60 119 C56 118 50 114 50 108 Z" fill="${royal}" stroke="${gold}" stroke-width="1.4"/><path d="M60 101 V117 M52 107 H68" stroke="${crimson}" stroke-width="2"/><path d="M54 102 L58 102 L54 114" stroke="#ffffff" stroke-width="1" fill="none" opacity="0">${shine}</path><path d="M50 9 L53 1 L57 6 L60 0 L63 6 L67 1 L70 9 Z" fill="${gold}" stroke="${royal}" stroke-width="0.8"/>`;
  },
};

const FIELD = "0 0 300 520";

function drift(still, values, seconds, begin) {
  if (still) {
    return "";
  }
  return `<animateTransform attributeName="transform" type="translate" values="${values}" dur="${seconds}s" begin="${round(begin)}s" repeatCount="indefinite"/>`;
}

const EFFECTS = {
  borealis(still, colors) {
    const bands = colors
      .map((color, index) => {
        const top = 20 + index * 38;
        return `<g><path d="M-40 ${top + 30} C 40 ${top - 10} 110 ${top + 60} 180 ${top + 18} S 300 ${top - 6} 340 ${top + 26} L 340 ${top + 80} C 260 ${top + 60} 190 ${top + 104} 110 ${top + 70} S -10 ${top + 70} -40 ${top + 90} Z" fill="${color}" opacity="0.32"/>${drift(still, `0 0;${index % 2 === 0 ? 24 : -24} 6;0 0`, 10 + index * 3, -index * 2)}</g>`;
      })
      .join("");
    return `<defs><filter id="b" x="-20%" y="-40%" width="140%" height="180%"><feGaussianBlur stdDeviation="9"/></filter></defs><g filter="url(#b)">${bands}</g>`;
  },
  starfall(still, colors) {
    const random = seeded(11);
    return Array.from({ length: 16 }, (_, index) => {
      const x = round(random() * 300);
      const y = round(random() * 520);
      const size = round(0.8 + random() * 1.1);
      const color = colors[index % colors.length];
      const fall = drift(still, `0 -80;70 600`, 7 + random() * 5, -random() * 10);
      return `<g><line x1="${x}" y1="${y}" x2="${round(x - 9)}" y2="${round(y - 14)}" stroke="${color}" stroke-width="${round(size * 0.6)}" stroke-linecap="round" opacity="0.45"/><circle cx="${x}" cy="${y}" r="${size}" fill="${color}" opacity="0.9"/>${fall}</g>`;
    }).join("");
  },
  embers(still, colors) {
    const random = seeded(23);
    return Array.from({ length: 18 }, (_, index) => {
      const x = round(10 + random() * 280);
      const y = round(380 + random() * 140);
      const size = round(1.2 + random() * 1.6);
      const duration = round(5 + random() * 4);
      const begin = round(-random() * 8);
      const motion = still
        ? ""
        : `<animate attributeName="cy" values="${y};${round(y - 300)}" dur="${duration}s" begin="${begin}s" repeatCount="indefinite"/><animate attributeName="opacity" values="0;0.95;0" dur="${duration}s" begin="${begin}s" repeatCount="indefinite"/>`;
      return `<circle cx="${x}" cy="${y}" r="${size}" fill="${colors[index % colors.length]}" opacity="0.8">${motion}</circle>`;
    }).join("");
  },
  crystals(still, colors) {
    const random = seeded(31);
    return Array.from({ length: 9 }, (_, index) => {
      const x = round(20 + random() * 260);
      const y = round(30 + random() * 460);
      const size = round(5 + random() * 7);
      const angle = round(random() * 40 - 20);
      return `<g><polygon points="${x},${round(y - size)} ${round(x + size * 0.55)},${y} ${x},${round(y + size)} ${round(x - size * 0.55)},${y}" fill="${colors[index % colors.length]}" opacity="0.5" stroke="#ffffff" stroke-opacity="0.5" stroke-width="0.6" transform="rotate(${angle} ${x} ${y})"/>${drift(still, `0 0;0 -14;0 0`, 6 + random() * 4, -random() * 6)}</g>`;
    }).join("");
  },
  spectral(still, colors) {
    return colors
      .concat(colors[0])
      .map((color, index) => {
        const base = 90 + index * 100;
        const path = `M-20 ${base} C 40 ${base - 30} 90 ${base + 30} 150 ${base} S 260 ${base - 30} 320 ${base}`;
        const motion = still
          ? ""
          : `<animate attributeName="stroke-dashoffset" from="0" to="${index % 2 === 0 ? -48 : 48}" dur="${4 + index}s" repeatCount="indefinite"/>`;
        return `<path d="${path}" fill="none" stroke="${color}" stroke-width="1.6" stroke-dasharray="10 14" opacity="0.5">${motion}</path>`;
      })
      .join("");
  },
  golden_mist(still, colors) {
    const random = seeded(43);
    const clouds = Array.from({ length: 6 }, (_, index) => {
      const x = round(random() * 300);
      const y = round(60 + random() * 420);
      return `<g><ellipse cx="${x}" cy="${y}" rx="${round(50 + random() * 40)}" ry="${round(18 + random() * 14)}" fill="${colors[index % colors.length]}" opacity="0.3"/>${drift(still, `0 0;${index % 2 === 0 ? 30 : -30} 0;0 0`, 14 + random() * 6, -random() * 10)}</g>`;
    }).join("");
    return `<defs><filter id="m" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="12"/></filter></defs><g filter="url(#m)">${clouds}</g>`;
  },
};

const PATTERNS = {
  dusk: (colors) => `<circle cx="196" cy="34" r="16" fill="${colors[0]}" opacity="0.55"/>`,
  lagoon: (colors) =>
    [12, 24, 36]
      .map((y) => `<path d="M90 ${y} q 15 -6 30 0 t 30 0 t 30 0 t 30 0 t 30 0" fill="none" stroke="${colors[0]}" stroke-width="1.4" opacity="0.5"/>`)
      .join(""),
  forest: (colors) =>
    [120, 150, 178, 206, 230]
      .map((x, index) => `<path d="M${x} 48 L${x + 10} ${18 + (index % 2) * 8} L${x + 20} 48 Z" fill="${colors[2]}" opacity="0.55"/>`)
      .join(""),
  ember: (colors) => {
    const random = seeded(5);
    return Array.from({ length: 10 }, () => `<circle cx="${round(110 + random() * 125)}" cy="${round(6 + random() * 36)}" r="${round(0.8 + random() * 1.4)}" fill="${colors[0]}" opacity="0.7"/>`).join("");
  },
  aurora: (colors) => `<path d="M80 30 C 120 6 160 40 200 16 S 240 20 250 10 L 250 34 C 220 44 180 28 140 42 S 90 40 80 44 Z" fill="${colors[0]}" opacity="0.35"/>`,
  sakura: (colors) => {
    const random = seeded(17);
    return Array.from({ length: 8 }, () => {
      const x = round(110 + random() * 120);
      const y = round(8 + random() * 32);
      return petal(x, y, random() * 180, 3.2, 1.8, colors[2]);
    }).join("");
  },
  cosmos: (colors) => {
    const random = seeded(29);
    return Array.from({ length: 14 }, () => `<circle cx="${round(90 + random() * 148)}" cy="${round(4 + random() * 40)}" r="${round(0.5 + random() * 0.9)}" fill="${colors[2]}" opacity="0.9"/>`).join("");
  },
  slate: (colors) =>
    Array.from({ length: 9 }, (_, index) => `<line x1="${120 + index * 14}" y1="48" x2="${140 + index * 14}" y2="0" stroke="${colors[0]}" stroke-width="1" opacity="0.4"/>`).join(""),
};

function write(folder, name, content) {
  const directory = join(ROOT, folder);
  mkdirSync(directory, { recursive: true });
  writeFileSync(join(directory, name), content);
}

for (const item of DECORATION_ITEMS) {
  const draw = DECORATIONS[item.id];
  if (draw === undefined) {
    throw new Error(`missing decoration ${item.id}`);
  }
  write("decorations", `${item.id}.svg`, document("0 0 120 120", draw(false, item.colors), ' width="120" height="120"'));
  write("decorations", `${item.id}.still.svg`, document("0 0 120 120", draw(true, item.colors), ' width="120" height="120"'));
}

for (const item of EFFECT_ITEMS) {
  const draw = EFFECTS[item.id];
  if (draw === undefined) {
    throw new Error(`missing effect ${item.id}`);
  }
  const frame = ' width="300" height="520" preserveAspectRatio="xMidYMid slice"';
  write("effects", `${item.id}.svg`, document(FIELD, draw(false, item.colors), frame));
  write("effects", `${item.id}.still.svg`, document(FIELD, draw(true, item.colors), frame));
}

for (const item of NAMEPLATE_ITEMS) {
  const pattern = PATTERNS[item.id];
  if (pattern === undefined) {
    throw new Error(`missing nameplate ${item.id}`);
  }
  const body = `<defs>${linear("n", item.colors)}</defs><rect width="240" height="48" fill="url(#n)"/>${pattern(item.colors)}`;
  write("nameplates", `${item.id}.svg`, document("0 0 240 48", body, ' width="240" height="48" preserveAspectRatio="none"'));
}
