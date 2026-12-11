import { mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { DECORATION_ITEMS, EFFECT_ITEMS, NAMEPLATE_ITEMS, TAG_BADGE_ITEMS } from "../src/lib/cosmetics.ts";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "public", "assets", "cosmetics");
const C = 60;
const FACE = 48;
const SAFE = 57.5;
const TAU = Math.PI * 2;

function seeded(seed) {
  let state = seed >>> 0;
  return () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 4294967296;
  };
}

function r2(value) {
  return Math.round(value * 100) / 100;
}

function rad(degrees) {
  return (degrees * Math.PI) / 180;
}

function P(radius, degrees) {
  return [r2(C + radius * Math.cos(rad(degrees))), r2(C + radius * Math.sin(rad(degrees)))];
}

function pt([x, y]) {
  return `${x} ${y}`;
}

function poly(points) {
  return `M${points.map(pt).join("L")}Z`;
}

function svgDoc(viewBox, body, extra = "") {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${viewBox}"${extra}>${body}</svg>\n`;
}

function stops(colors, opacities = []) {
  return colors
    .map((color, index) => {
      const opacity = opacities[index] === undefined ? "" : ` stop-opacity="${opacities[index]}"`;
      return `<stop offset="${r2(index / Math.max(1, colors.length - 1))}" stop-color="${color}"${opacity}/>`;
    })
    .join("");
}

function linear(id, colors, x1 = 0, y1 = 0, x2 = 1, y2 = 1, opacities = []) {
  return `<linearGradient id="${id}" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}">${stops(colors, opacities)}</linearGradient>`;
}

function radialGrad(id, colors, opacities = []) {
  return `<radialGradient id="${id}">${stops(colors, opacities)}</radialGradient>`;
}

function blur(id, deviation) {
  return `<filter id="${id}" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="${deviation}"/></filter>`;
}

function spin(still, seconds, reverse = false) {
  if (still) {
    return "";
  }
  return `<animateTransform attributeName="transform" type="rotate" from="0 ${C} ${C}" to="${reverse ? -360 : 360} ${C} ${C}" dur="${seconds}s" repeatCount="indefinite"/>`;
}

function sway(still, degrees, seconds, cx = C, cy = C) {
  if (still) {
    return "";
  }
  return `<animateTransform attributeName="transform" type="rotate" values="${-degrees} ${cx} ${cy};${degrees} ${cx} ${cy};${-degrees} ${cx} ${cy}" dur="${seconds}s" repeatCount="indefinite"/>`;
}

function pulse(still, values, seconds, begin = 0) {
  if (still) {
    return "";
  }
  return `<animate attributeName="opacity" values="${values}" dur="${seconds}s" begin="${r2(begin)}s" repeatCount="indefinite"/>`;
}

function annulus(inner, outer) {
  return `M${C + outer} ${C}A${outer} ${outer} 0 1 0 ${C - outer} ${C}A${outer} ${outer} 0 1 0 ${C + outer} ${C}ZM${C + inner} ${C}A${inner} ${inner} 0 1 1 ${C - inner} ${C}A${inner} ${inner} 0 1 1 ${C + inner} ${C}Z`;
}

function arc(radius, from, to) {
  const [x1, y1] = P(radius, from);
  const [x2, y2] = P(radius, to);
  const large = Math.abs(to - from) > 180 ? 1 : 0;
  const sweep = to > from ? 1 : 0;
  return `M${x1} ${y1}A${radius} ${radius} 0 ${large} ${sweep} ${x2} ${y2}`;
}

function sector(inner, outer, from, to) {
  const [ax, ay] = P(outer, from);
  const [bx, by] = P(outer, to);
  const [cx, cy] = P(inner, to);
  const [dx, dy] = P(inner, from);
  const large = Math.abs(to - from) > 180 ? 1 : 0;
  return `M${ax} ${ay}A${outer} ${outer} 0 ${large} 1 ${bx} ${by}L${cx} ${cy}A${inner} ${inner} 0 ${large} 0 ${dx} ${dy}Z`;
}

function radialShape(points) {
  return poly(points.map(([radius, degrees]) => P(radius, degrees)));
}

function sparkle(x, y, size, fill, extra = "") {
  const k = size * 0.22;
  return `<path d="M${r2(x)} ${r2(y - size)}Q${r2(x + k)} ${r2(y - k)} ${r2(x + size)} ${r2(y)}Q${r2(x + k)} ${r2(y + k)} ${r2(x)} ${r2(y + size)}Q${r2(x - k)} ${r2(y + k)} ${r2(x - size)} ${r2(y)}Q${r2(x - k)} ${r2(y - k)} ${r2(x)} ${r2(y - size)}Z" fill="${fill}"${extra}/>`;
}

function star5(x, y, outer, inner, fill, extra = "") {
  const points = [];
  for (let index = 0; index < 10; index += 1) {
    const radius = index % 2 === 0 ? outer : inner;
    const angle = rad(index * 36 - 90);
    points.push([r2(x + radius * Math.cos(angle)), r2(y + radius * Math.sin(angle))]);
  }
  return `<path d="${poly(points)}" fill="${fill}"${extra}/>`;
}

function along(radius, degrees, local, transformExtra = "") {
  const [x, y] = P(radius, degrees);
  return `<g transform="translate(${x} ${y}) rotate(${r2(degrees + 90)})${transformExtra}">${local}</g>`;
}

function featherPath(length, width) {
  const w = width / 2;
  return `M0 0C${r2(-w)} ${r2(-length * 0.25)} ${r2(-w * 0.9)} ${r2(-length * 0.75)} 0 ${r2(-length)}C${r2(w * 0.9)} ${r2(-length * 0.75)} ${r2(w)} ${r2(-length * 0.25)} 0 0Z`;
}

function leafPath(length, width) {
  const w = width / 2;
  return `M0 0C${r2(w)} ${r2(-length * 0.2)} ${r2(w)} ${r2(-length * 0.7)} 0 ${r2(-length)}C${r2(-w)} ${r2(-length * 0.7)} ${r2(-w)} ${r2(-length * 0.2)} 0 0Z`;
}

function flamePath(height, width, lean = 0) {
  const w = width / 2;
  return `M${r2(-w)} 0C${r2(-w)} ${r2(-height * 0.45)} ${r2(-w * 0.2 + lean)} ${r2(-height * 0.6)} ${r2(lean)} ${r2(-height)}C${r2(w * 0.35 + lean)} ${r2(-height * 0.62)} ${r2(w)} ${r2(-height * 0.4)} ${r2(w)} 0Z`;
}

function petalShape(length, width) {
  const w = width / 2;
  return `M0 0C${r2(w * 1.1)} ${r2(-length * 0.3)} ${r2(w)} ${r2(-length * 0.9)} ${r2(w * 0.3)} ${r2(-length)}L0 ${r2(-length * 0.86)}L${r2(-w * 0.3)} ${r2(-length)}C${r2(-w)} ${r2(-length * 0.9)} ${r2(-w * 1.1)} ${r2(-length * 0.3)} 0 0Z`;
}

function flower(x, y, size, petals, fill, heart, turn = 0) {
  let out = "";
  for (let index = 0; index < petals; index += 1) {
    out += `<path d="${petalShape(size, size * 0.85)}" fill="${fill}" transform="translate(${r2(x)} ${r2(y)}) rotate(${r2(turn + (index * 360) / petals)})"/>`;
  }
  return `${out}<circle cx="${r2(x)}" cy="${r2(y)}" r="${r2(size * 0.3)}" fill="${heart}"/>`;
}

function ivyLeaf(size, fill, vein) {
  const s = size;
  const d = `M0 0C${r2(-s * 0.2)} ${r2(-s * 0.25)} ${r2(-s * 0.75)} ${r2(-s * 0.2)} ${r2(-s * 0.62)} ${r2(-s * 0.55)}C${r2(-s * 0.9)} ${r2(-s * 0.7)} ${r2(-s * 0.4)} ${r2(-s * 0.85)} ${r2(-s * 0.28)} ${r2(-s * 0.78)}C${r2(-s * 0.2)} ${r2(-s * 1.05)} ${r2(s * 0.2)} ${r2(-s * 1.05)} ${r2(s * 0.28)} ${r2(-s * 0.78)}C${r2(s * 0.4)} ${r2(-s * 0.85)} ${r2(s * 0.9)} ${r2(-s * 0.7)} ${r2(s * 0.62)} ${r2(-s * 0.55)}C${r2(s * 0.75)} ${r2(-s * 0.2)} ${r2(s * 0.2)} ${r2(-s * 0.25)} 0 0Z`;
  return `<path d="${d}" fill="${fill}"/><path d="M0 0L0 ${r2(-s * 0.82)}M0 ${r2(-s * 0.35)}L${r2(-s * 0.4)} ${r2(-s * 0.55)}M0 ${r2(-s * 0.35)}L${r2(s * 0.4)} ${r2(-s * 0.55)}" stroke="${vein}" stroke-width="0.5" fill="none" stroke-linecap="round"/>`;
}

function crystal(length, width, light, mid, dark) {
  const w = width / 2;
  const body = `M${r2(-w)} 0L${r2(-w)} ${r2(-length * 0.62)}L0 ${r2(-length)}L${r2(w)} ${r2(-length * 0.62)}L${r2(w)} 0Z`;
  const left = `M${r2(-w)} 0L${r2(-w)} ${r2(-length * 0.62)}L0 ${r2(-length)}L0 0Z`;
  const tip = `M${r2(-w)} ${r2(-length * 0.62)}L0 ${r2(-length)}L${r2(w)} ${r2(-length * 0.62)}L0 ${r2(-length * 0.5)}Z`;
  return `<path d="${body}" fill="${mid}"/><path d="${left}" fill="${light}" opacity="0.85"/><path d="${tip}" fill="${dark}" opacity="0.35"/><path d="M${r2(-w * 0.45)} ${r2(-length * 0.15)}L${r2(-w * 0.45)} ${r2(-length * 0.55)}" stroke="#ffffff" stroke-width="0.6" stroke-linecap="round" opacity="0.7"/>`;
}

function bolt(length, width) {
  const w = width;
  return `M${r2(-w * 0.35)} 0L${r2(w * 0.55)} ${r2(-length * 0.42)}L${r2(-w * 0.05)} ${r2(-length * 0.46)}L${r2(w * 0.45)} ${r2(-length)}L${r2(-w * 0.6)} ${r2(-length * 0.5)}L${r2(w * 0.02)} ${r2(-length * 0.46)}L${r2(-w * 0.55)} ${r2(-length * 0.06)}Z`;
}

function featherWing(side, rows, colors, outline) {
  let out = "";
  rows.forEach((row, rowIndex) => {
    row.angles.forEach((angle, index) => {
      const degrees = side < 0 ? 180 - angle : angle;
      const [x, y] = P(row.base, degrees);
      const tilt = degrees + 90 + side * row.tilt;
      out += `<path d="${featherPath(row.length - index * row.shrink, row.width)}" fill="${colors[rowIndex % colors.length]}" stroke="${outline}" stroke-width="0.45" transform="translate(${x} ${y}) rotate(${r2(tilt)})"/>`;
    });
  });
  return out;
}

const shard = crystal;

const DECORATIONS = {
  gold(still, [light, mid, deep, glow]) {
    const rays = Array.from({ length: 24 }, (_, index) => {
      const angle = index * 15;
      const tip = index % 2 === 0 ? 57.2 : 55.2;
      return radialShape([
        [51.6, angle - 3.4],
        [tip, angle],
        [51.6, angle + 3.4],
      ]);
    }).join("");
    const gems = [45, 135, 225, 315]
      .map((angle) => along(49.9, angle, `<path d="M0 -2.6L2 0L0 2.6L-2 0Z" fill="${light}" stroke="${deep}" stroke-width="0.6"/>`))
      .join("");
    const glints = [-62, 148]
      .map((angle, index) => {
        const [x, y] = P(54.2, angle);
        return `<g>${sparkle(x, y, 3, glow)}${pulse(still, "0.2;1;0.2", 2.6, index * 1.3)}</g>`;
      })
      .join("");
    return `<defs>${linear("gb", [light, mid, deep, mid, light])}${linear("gr", [glow, light, mid], 0, 0, 0, 1)}</defs><g><path d="${rays}" fill="url(#gr)" stroke="${deep}" stroke-width="0.5" stroke-linejoin="round"/>${spin(still, 48)}</g><path d="${annulus(46.6, 52.4)}" fill="url(#gb)" fill-rule="evenodd"/><circle cx="${C}" cy="${C}" r="47.2" fill="none" stroke="${deep}" stroke-width="1"/><circle cx="${C}" cy="${C}" r="51.9" fill="none" stroke="${glow}" stroke-width="0.7" opacity="0.9"/>${gems}${glints}`;
  },
  aurora(still, [first, second, third, light]) {
    const shards = Array.from({ length: 12 }, (_, index) => {
      const angle = index * 30 + 8;
      const color = [first, second, third][index % 3];
      return `<path d="${radialShape([
        [52.6, angle - 4],
        [index % 2 === 0 ? 57.2 : 55.8, angle],
        [52.6, angle + 4],
      ])}" fill="${color}" stroke="${light}" stroke-width="0.4" opacity="0.95"/>`;
    }).join("");
    return `<defs>${linear("pa", [first, second, third, first])}${linear("pb", [third, first, second], 1, 0, 0, 1)}</defs><g>${shards}${spin(still, 22)}</g><path d="${annulus(46.8, 53)}" fill="url(#pa)" fill-rule="evenodd"/><path d="${annulus(48.4, 51.4)}" fill="url(#pb)" fill-rule="evenodd" opacity="0.55"/><path d="${arc(48.4, 200, 300)}" fill="none" stroke="${light}" stroke-width="1.3" stroke-linecap="round" opacity="0.85"/><path d="${arc(51.9, 20, 80)}" fill="none" stroke="${light}" stroke-width="0.9" stroke-linecap="round" opacity="0.7"/>`;
  },
  sakura(still, [blossom, heart, leafColor, bark]) {
    const branch = `<path d="${arc(51.2, 118, 282)}" fill="none" stroke="${bark}" stroke-width="3" stroke-linecap="round"/>`;
    const twigs = [150, 205, 255]
      .map((angle) => {
        const [x1, y1] = P(51.2, angle);
        const [x2, y2] = P(55.6, angle + 6);
        return `<path d="M${x1} ${y1}L${x2} ${y2}" stroke="${bark}" stroke-width="1.6" stroke-linecap="round"/>`;
      })
      .join("");
    const leaves = [128, 168, 196, 232, 268, 276]
      .map((angle, index) => along(index % 2 === 0 ? 52.4 : 50.2, angle, `<path d="${leafPath(6.4, 3.6)}" fill="${leafColor}" transform="rotate(${index % 2 === 0 ? 40 : -140})"/>`))
      .join("");
    const blooms = [
      [140, 51, 3.4],
      [178, 51.4, 3.9],
      [218, 51, 3.4],
      [250, 51.6, 3],
      [-38, 51.4, 3.6],
    ]
      .map(([angle, radius, size], index) => {
        const [x, y] = P(radius, angle);
        return flower(x, y, size, 5, blossom, heart, index * 17);
      })
      .join("");
    const falling = [160, 236]
      .map((angle, index) => {
        const [x, y] = P(54.6, angle + 14);
        return `<g><path d="${petalShape(2.6, 2.2)}" fill="${blossom}" transform="translate(${x} ${y}) rotate(${angle})"/>${pulse(still, "0;1;0", 4.2, index * 2.1)}</g>`;
      })
      .join("");
    const extra = flower(...P(51.4, -62), 2.6, 5, blossom, heart, 9);
    return `<circle cx="${C}" cy="${C}" r="47.6" fill="none" stroke="${heart}" stroke-width="1.2" opacity="0.6"/><g>${branch}${twigs}${leaves}${blooms}${extra}${sway(still, 2.5, 7)}</g>${falling}`;
  },
  frost(still, [ice, sky, lilac, deep]) {
    const shards = [
      [-80, 6.4, 3.6],
      [-62, 7.8, 4.6],
      [-44, 7.4, 4.4],
      [-26, 6, 3.8],
      [-8, 4.6, 3.2],
      [112, 4.8, 3.2],
      [130, 7, 4.2],
      [148, 7.8, 4.6],
      [166, 5.8, 3.6],
      [210, 4.6, 3],
      [62, 4.2, 3],
      [84, 4.8, 3.2],
    ]
      .map(([angle, length, width]) => along(49.4, angle, crystal(length, width, ice, sky, deep)))
      .join("");
    const glints = [-52, 140]
      .map((angle, index) => {
        const [x, y] = P(53.2, angle);
        return `<g>${sparkle(x, y, 2.4, "#ffffff")}${pulse(still, "0;1;0", 3, index * 1.5)}</g>`;
      })
      .join("");
    return `<defs>${linear("fr", [ice, sky, lilac])}</defs><path d="${annulus(46.6, 51.8)}" fill="url(#fr)" fill-rule="evenodd"/><circle cx="${C}" cy="${C}" r="47.3" fill="none" stroke="${deep}" stroke-width="0.9" opacity="0.7"/><path d="${arc(50.6, 190, 330)}" fill="none" stroke="#ffffff" stroke-width="0.8" stroke-linecap="round" opacity="0.8"/>${shards}${glints}`;
  },
  neon(still, [cyan, lime, pink, night]) {
    const traces = Array.from({ length: 8 }, (_, index) => {
      const angle = index * 45 + 12;
      const [x1, y1] = P(51.4, angle);
      const [x2, y2] = P(54.6, angle);
      const [x3, y3] = P(54.6, angle + 9);
      const [nx, ny] = P(54.6, angle + 9);
      return `<path d="M${x1} ${y1}L${x2} ${y2}A54.6 54.6 0 0 1 ${x3} ${y3}" fill="none" stroke="${lime}" stroke-width="1.2" stroke-linecap="round"/><circle cx="${nx}" cy="${ny}" r="1.7" fill="${pink}" stroke="${night}" stroke-width="0.5"/>`;
    }).join("");
    const chips = [30, 120, 210, 300]
      .map((angle) => along(53.6, angle, `<rect x="-2.6" y="-1.8" width="5.2" height="3.6" rx="0.6" fill="${night}" stroke="${cyan}" stroke-width="0.7"/><path d="M-1.6 -1.8V-2.8M0 -1.8V-2.8M1.6 -1.8V-2.8M-1.6 1.8V2.8M0 1.8V2.8M1.6 1.8V2.8" stroke="${cyan}" stroke-width="0.5"/>`))
      .join("");
    const dash = still ? "" : `<animate attributeName="stroke-dashoffset" from="0" to="-64" dur="3.6s" repeatCount="indefinite"/>`;
    return `<defs>${blur("nb", 1.1)}</defs><path d="${annulus(46.6, 52.2)}" fill="${night}" fill-rule="evenodd" opacity="0.85"/><circle cx="${C}" cy="${C}" r="49.4" fill="none" stroke="${cyan}" stroke-width="2.6" filter="url(#nb)"/><circle cx="${C}" cy="${C}" r="49.4" fill="none" stroke="${cyan}" stroke-width="1.6"/><circle cx="${C}" cy="${C}" r="51.6" fill="none" stroke="${pink}" stroke-width="1.1" stroke-dasharray="9 5">${dash}</circle>${traces}${chips}`;
  },
  stellar(still, [pale, periwinkle, gold, deep]) {
    const planet = (() => {
      const [x, y] = P(52, -38);
      return `<g transform="translate(${x} ${y}) rotate(-24)"><ellipse rx="5" ry="1.6" fill="none" stroke="${pale}" stroke-width="0.9"/><circle r="3.6" fill="url(#sp)"/><path d="M-5 0A5 1.6 0 0 0 5 0" fill="none" stroke="${pale}" stroke-width="0.9"/></g>`;
    })();
    const stars = [
      [150, 53, 4.4, gold],
      [200, 52.6, 3.2, pale],
      [84, 53.2, 3.4, pale],
      [244, 54, 2.4, gold],
    ]
      .map(([angle, radius, size, color]) => {
        const [x, y] = P(radius, angle);
        return sparkle(x, y, size, color, ` stroke="${deep}" stroke-width="0.4"`);
      })
      .join("");
    const dust = Array.from({ length: 14 }, (_, index) => {
      const [x, y] = P(index % 2 === 0 ? 55.6 : 53.4, index * 25.7 + 6);
      return `<circle cx="${x}" cy="${y}" r="${index % 3 === 0 ? 0.9 : 0.6}" fill="${pale}"/>`;
    }).join("");
    return `<defs>${linear("sr", [pale, periwinkle, deep])}${linear("sp", [gold, "#f97316"], 0, 0, 1, 1)}</defs><path d="${annulus(46.8, 51)}" fill="url(#sr)" fill-rule="evenodd"/><circle cx="${C}" cy="${C}" r="53.6" fill="none" stroke="${periwinkle}" stroke-width="0.9" stroke-dasharray="1.5 3" opacity="0.85"/><g>${dust}${stars}${planet}${spin(still, 36)}</g>`;
  },
  ember(still, [glow, flame, ash, core]) {
    const tongues = Array.from({ length: 16 }, (_, index) => {
      const angle = index * 22.5 + 11;
      const bottom = Math.max(0, Math.sin(rad(angle)));
      const height = 6.2 + 3.2 * bottom;
      const lean = index % 2 === 0 ? 1.2 : -1.2;
      const outer = along(47.6, angle, `<path d="${flamePath(height, 6.4, lean)}" fill="url(#ef)"/><path d="${flamePath(height * 0.6, 3.4, lean * 0.6)}" fill="${glow}"/>`);
      return `<g>${outer}${pulse(still, "0.85;1;0.85", 1.4 + (index % 3) * 0.35, index * 0.17)}</g>`;
    }).join("");
    const sparks = Array.from({ length: 6 }, (_, index) => {
      const angle = 40 + index * 20;
      const [x1, y1] = P(52, angle);
      const [x2, y2] = P(56.4, angle - 4);
      const motion = still
        ? ""
        : `<animate attributeName="cx" values="${x1};${x2}" dur="2.4s" begin="${r2(index * 0.4)}s" repeatCount="indefinite"/><animate attributeName="cy" values="${y1};${y2}" dur="2.4s" begin="${r2(index * 0.4)}s" repeatCount="indefinite"/><animate attributeName="opacity" values="1;0" dur="2.4s" begin="${r2(index * 0.4)}s" repeatCount="indefinite"/>`;
      return `<circle cx="${x1}" cy="${y1}" r="0.9" fill="${glow}">${motion}</circle>`;
    }).join("");
    return `<defs>${linear("ef", [ash, flame, core], 0, 0, 0, 1)}</defs><path d="${annulus(46.4, 50.4)}" fill="${ash}" fill-rule="evenodd"/>${tongues}<circle cx="${C}" cy="${C}" r="47.4" fill="none" stroke="${glow}" stroke-width="1.1"/>${sparks}`;
  },
  ocean(still, [foam, sea, deep, light]) {
    const crest = (phase, base, amp) => {
      const points = [];
      for (let step = 0; step <= 180; step += 1) {
        const theta = (step / 180) * 360;
        points.push(P(base + amp * Math.sin(rad(theta * 7) + phase), theta));
      }
      return poly(points);
    };
    const curls = Array.from({ length: 7 }, (_, index) => {
      const angle = index * (360 / 7) + 6;
      const [x1, y1] = P(53.6, angle - 5);
      const [x2, y2] = P(54.8, angle + 1);
      const [x3, y3] = P(52.6, angle + 4);
      return `<path d="M${x1} ${y1}Q${x2} ${y2} ${x3} ${y3}" fill="none" stroke="${light}" stroke-width="1.2" stroke-linecap="round"/>`;
    }).join("");
    const bubbles = [20, 110, 175, 250, 320]
      .map((angle, index) => {
        const [x, y] = P(55, angle);
        return `<circle cx="${x}" cy="${y}" r="${0.8 + (index % 3) * 0.35}" fill="none" stroke="${light}" stroke-width="0.6"/>`;
      })
      .join("");
    const hole = `M${C + 46.4} ${C}A46.4 46.4 0 1 1 ${C - 46.4} ${C}A46.4 46.4 0 1 1 ${C + 46.4} ${C}Z`;
    return `<defs>${linear("oc", [foam, sea, deep])}</defs><g><path d="${crest(0, 51.6, 2.6)}${hole}" fill="url(#oc)" fill-rule="evenodd"/>${curls}${spin(still, 40)}</g><path d="${annulus(46.6, 50.2)}" fill="${deep}" fill-rule="evenodd"/><g><path d="${crest(Math.PI, 49.6, 1.2)}" fill="none" stroke="${foam}" stroke-width="0.9" opacity="0.7"/>${spin(still, 52, true)}</g><circle cx="${C}" cy="${C}" r="47.2" fill="none" stroke="${light}" stroke-width="0.8" opacity="0.8"/>${bubbles}`;
  },
  wings(still, [light, gold, bronze, outline]) {
    const rows = [
      { base: 47.6, angles: [168, 180, 192, 204, 216], length: 9.2, width: 4.6, shrink: 0.7, tilt: -38 },
      { base: 47.2, angles: [172, 186, 200, 214], length: 7.2, width: 4.2, shrink: 0.5, tilt: -30 },
      { base: 46.8, angles: [176, 192, 208], length: 5.2, width: 3.8, shrink: 0.3, tilt: -22 },
    ];
    const left = featherWing(-1, rows, [gold, light, bronze], outline);
    const right = featherWing(1, rows, [gold, light, bronze], outline);
    const [lx, ly] = P(47, 180);
    const [rx, ry] = P(47, 0);
    return `<defs>${linear("wr", [light, gold, bronze], 0, 0, 0, 1)}</defs><g>${left}${sway(still, 3, 3.2, lx, ly)}</g><g>${right}${sway(still, 3, 3.2, rx, ry)}</g><path d="${annulus(46.8, 50.4)}" fill="url(#wr)" fill-rule="evenodd"/><circle cx="${C}" cy="${C}" r="50.1" fill="none" stroke="${outline}" stroke-width="0.6"/>`;
  },
  ivy(still, [green, rust, bark, lime]) {
    const vine = [];
    for (let step = 0; step <= 120; step += 1) {
      const angle = 20 + (step / 120) * 236;
      vine.push(P(51 + 1.2 * Math.sin(rad(angle * 6)), angle));
    }
    const colors = [green, lime, rust, "#f59e0b"];
    const leaves = Array.from({ length: 13 }, (_, index) => {
      const angle = 26 + index * 18.4;
      const outside = index % 2 === 0;
      return along(outside ? 52 : 50.2, angle, ivyLeaf(outside ? 5.4 : 4.6, colors[index % colors.length], bark), ` rotate(${outside ? 0 : 180})`);
    }).join("");
    const berries = [64, 170, 238]
      .map((angle) => {
        const [x, y] = P(53.4, angle);
        return `<circle cx="${x}" cy="${y}" r="1.2" fill="#7f1d1d"/><circle cx="${r2(x + 1.6)}" cy="${r2(y + 0.8)}" r="1.05" fill="#991b1b"/><circle cx="${r2(x + 0.4)}" cy="${r2(y + 1.9)}" r="1" fill="#b91c1c"/>`;
      })
      .join("");
    return `<circle cx="${C}" cy="${C}" r="47.4" fill="none" stroke="${bark}" stroke-width="1" opacity="0.55"/><g><path d="M${vine.map(pt).join("L")}" fill="none" stroke="${bark}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>${leaves}${berries}${sway(still, 2, 8)}</g>`;
  },
  nebula(still, [violet, indigo, rose, night]) {
    const clouds = [
      [0, violet],
      [72, rose],
      [144, indigo],
      [216, violet],
      [288, rose],
    ]
      .map(([angle, color]) => along(50.6, angle, `<ellipse rx="11" ry="2.4" fill="${color}" opacity="0.8" filter="url(#nf)"/>`))
      .join("");
    const random = seeded(17);
    const stars = Array.from({ length: 16 }, (_, index) => {
      const [x, y] = P(48.6 + random() * 6.2, random() * 360);
      const size = 0.4 + random() * 0.6;
      return `<circle cx="${x}" cy="${y}" r="${r2(size)}" fill="#ffffff">${pulse(still, "0.3;1;0.3", 2 + random() * 2, random() * 2)}</circle>`;
    }).join("");
    const glints = [30, 200]
      .map((angle) => {
        const [x, y] = P(53.4, angle);
        return sparkle(x, y, 2.6, "#ffffff");
      })
      .join("");
    return `<defs>${linear("nm", [violet, indigo, rose])}${blur("nf", 1.4)}</defs><path d="${annulus(46.6, 53)}" fill="${night}" fill-rule="evenodd"/><path d="${annulus(47.4, 52.2)}" fill="url(#nm)" fill-rule="evenodd" opacity="0.55"/><g>${clouds}${spin(still, 30)}</g>${stars}${glints}`;
  },
  crest(still, [gold, royal, crimson, cream]) {
    const laurel = (side) =>
      Array.from({ length: 7 }, (_, index) => {
        const angle = side < 0 ? 168 - index * 13 : 12 + index * 13;
        return along(52.6, angle, `<path d="${leafPath(5, 2.6)}" fill="${gold}" stroke="#a16207" stroke-width="0.35" transform="rotate(${side < 0 ? -55 : 55})"/>`);
      }).join("");
    const crown = (() => {
      const [x, y] = P(49, -90);
      return `<g transform="translate(${x} ${y})"><path d="M-8 0L-8.8 -5.6L-4.4 -2.6L0 -6.9L4.4 -2.6L8.8 -5.6L8 0Z" fill="${gold}" stroke="#a16207" stroke-width="0.5" stroke-linejoin="round"/><circle cx="0" cy="-6.6" r="1" fill="${crimson}"/><circle cx="-8.6" cy="-5.6" r="0.8" fill="${royal}"/><circle cx="8.6" cy="-5.6" r="0.8" fill="${royal}"/><rect x="-8" y="-1.2" width="16" height="1.4" fill="${crimson}"/></g>`;
    })();
    const shield = (() => {
      const [x, y] = P(48, 90);
      return `<g transform="translate(${x} ${y})"><path d="M-6 -0.6H6V3.6C6 6 3.4 7.6 0 8.4C-3.4 7.6 -6 6 -6 3.6Z" fill="${royal}" stroke="${gold}" stroke-width="1"/><path d="M0 0.6V7.2M-4.6 3.2H4.6" stroke="${crimson}" stroke-width="1.6"/></g>`;
    })();
    const shine = still ? "" : `<animate attributeName="stroke-dashoffset" values="300;0" dur="4.2s" repeatCount="indefinite"/>`;
    return `<defs>${linear("cg", [cream, gold, "#a16207", gold])}</defs><path d="${annulus(46.6, 52.2)}" fill="url(#cg)" fill-rule="evenodd"/><circle cx="${C}" cy="${C}" r="48.3" fill="none" stroke="${royal}" stroke-width="1.8"/><circle cx="${C}" cy="${C}" r="49.4" fill="none" stroke="${cream}" stroke-width="1.6" stroke-dasharray="18 282" opacity="0.8">${shine}</circle>${laurel(-1)}${laurel(1)}${crown}${shield}`;
  },
  dragon(still, [jade, emerald, deep, amber]) {
    const from = -36;
    const sweep = 262;
    const steps = 90;
    const outerSide = [];
    const innerSide = [];
    const spineAt = [];
    for (let step = 0; step <= steps; step += 1) {
      const t = step / steps;
      const angle = from + t * sweep;
      const center = 51.4 + 1.1 * Math.sin(t * Math.PI * 5);
      const half = 0.8 + 3.6 * Math.pow(1 - t, 0.7);
      outerSide.push(P(center + half, angle));
      innerSide.push(P(center - half, angle));
      spineAt.push([angle, center, half]);
    }
    const body = poly([...outerSide, ...innerSide.reverse()]);
    const belly = [];
    for (const [angle, center, half] of spineAt) {
      belly.push(P(center - half * 0.45, angle));
    }
    const scales = spineAt
      .filter((_, index) => index % 6 === 3 && index < steps - 8)
      .map(([angle, center, half]) => {
        const [x, y] = P(center + half * 0.3, angle);
        return `<path d="M${r2(x - 1.2)} ${y}q1.2 1.4 2.4 0" fill="none" stroke="${deep}" stroke-width="0.6" transform="rotate(${r2(angle + 90)} ${x} ${y})"/>`;
      })
      .join("");
    const fins = spineAt
      .filter((_, index) => index % 10 === 5 && index > 8 && index < steps - 12)
      .map(([angle, center, half]) =>
        `<path d="${radialShape([
          [center + half - 0.2, angle - 2.4],
          [Math.min(SAFE - 1.2, center + half + 2.2), angle + 1.4],
          [center + half - 0.2, angle + 2.2],
        ])}" fill="${emerald}" stroke="${deep}" stroke-width="0.4"/>`,
      )
      .join("");
    const [hx, hy] = P(50.6, from - 4);
    const head = `<g transform="translate(${hx} ${hy}) rotate(${from - 4 + 90}) scale(0.8)"><path d="M-4.6 2.6C-5.6 -0.6 -4.2 -5.8 0 -7.4C3.2 -6.8 4.8 -3.4 4.6 0.4C4.4 2.6 2.6 3.8 0 3.8C-2.2 3.8 -3.8 3.6 -4.6 2.6Z" fill="url(#dj)" stroke="${deep}" stroke-width="0.6"/><path d="M3.4 -3.2L6 -5.8L4.6 -2.2Z" fill="${amber}" stroke="${deep}" stroke-width="0.4"/><path d="M-3.6 -2.4L-5.4 -5.6L-2.4 -3.6Z" fill="${amber}" stroke="${deep}" stroke-width="0.4"/><ellipse cx="1.4" cy="-1.6" rx="1.1" ry="0.8" fill="${amber}">${pulse(still, "1;1;0.1;1", 5)}</ellipse><path d="M-1.8 3.4C-3.6 5.6 -5.8 5.8 -7 5.2M1.6 3.6C2.6 5.4 4.4 5.8 5.6 5.4" fill="none" stroke="${amber}" stroke-width="0.6" stroke-linecap="round"/></g>`;
    return `<defs>${linear("dj", [jade, emerald, deep], 0, 0, 1, 1)}</defs><circle cx="${C}" cy="${C}" r="47.2" fill="none" stroke="${deep}" stroke-width="1.2" opacity="0.7"/>${fins}<path d="${body}" fill="url(#dj)" stroke="${deep}" stroke-width="0.7" stroke-linejoin="round"/><path d="M${belly.slice(0, steps - 6).map(pt).join("L")}" fill="none" stroke="${jade}" stroke-width="1.1" stroke-linecap="round" opacity="0.85"/>${scales}${head}`;
  },
  seraph(still, [white, ice, sky, halo]) {
    const rows = [
      { base: 47.4, angles: [200, 212, 224, 236, 248], length: 9.6, width: 4.4, shrink: 0.9, tilt: 34 },
      { base: 47, angles: [204, 218, 232, 246], length: 7.4, width: 4, shrink: 0.6, tilt: 26 },
      { base: 46.6, angles: [208, 224, 240], length: 5.2, width: 3.6, shrink: 0.3, tilt: 18 },
    ];
    const outline = "#7dd3fc";
    const left = featherWing(1, rows, [white, ice, sky], outline);
    const right = featherWing(-1, rows, [white, ice, sky], outline);
    const [lx, ly] = P(47, 224);
    const [rx, ry] = P(47, -44);
    return `<defs>${blur("sh", 1)}</defs><path d="${arc(54.4, -128, -52)}" fill="none" stroke="${halo}" stroke-width="3.4" stroke-linecap="round" filter="url(#sh)" opacity="0.75"/><path d="${arc(54.4, -128, -52)}" fill="none" stroke="${halo}" stroke-width="2" stroke-linecap="round"/><g>${left}${sway(still, 2, 3.6, lx, ly)}</g><g>${right}${sway(still, 2, 3.6, rx, ry)}</g><circle cx="${C}" cy="${C}" r="47.4" fill="none" stroke="${ice}" stroke-width="1.6"/><circle cx="${C}" cy="${C}" r="48.6" fill="none" stroke="${white}" stroke-width="0.6" opacity="0.8"/>`;
  },
  amethyst(still, [light, mid, deep, sparkleColor]) {
    const random = seeded(29);
    const rock = [];
    for (let step = 0; step < 72; step += 1) {
      rock.push(P(52 + (random() - 0.5) * 2, step * 5));
    }
    const cluster = [
      [108, 5.4, 4],
      [122, 7, 5],
      [136, 7.6, 5.4],
      [150, 6.4, 4.6],
      [164, 4.8, 3.6],
      [-72, 5.2, 4],
      [-58, 7, 5],
      [-44, 7.6, 5.4],
      [-30, 6.2, 4.6],
      [-16, 4.6, 3.6],
      [30, 4.4, 3.6],
      [46, 3.8, 3.2],
      [222, 4.2, 3.4],
      [238, 3.6, 3],
    ]
      .map(([angle, length, width]) => along(49.8, angle, crystal(length, width, light, mid, deep)))
      .join("");
    const glints = [-46, 132]
      .map((angle, index) => {
        const [x, y] = P(55.4, angle);
        return `<g>${sparkle(x, y, 2.2, sparkleColor)}${pulse(still, "0;1;0", 2.8, index * 1.4)}</g>`;
      })
      .join("");
    return `<path d="${poly(rock)}M${C + 46.6} ${C}A46.6 46.6 0 1 1 ${C - 46.6} ${C}A46.6 46.6 0 1 1 ${C + 46.6} ${C}Z" fill="${deep}" fill-rule="evenodd"/><circle cx="${C}" cy="${C}" r="48.6" fill="none" stroke="${mid}" stroke-width="1.6"/>${cluster}${glints}`;
  },
  blaze(still, [core, blue, violet, white]) {
    const tongues = Array.from({ length: 12 }, (_, index) => {
      const angle = index * 30 + 15;
      const bottom = Math.max(0, Math.sin(rad(angle)));
      const height = 7 + 2.4 * bottom;
      const lean = index % 2 === 0 ? 1.8 : -1.8;
      const layers = `<path d="${flamePath(height, 8.4, lean)}" fill="${violet}"/><path d="${flamePath(height * 0.78, 5.8, lean * 0.8)}" fill="${blue}"/><path d="${flamePath(height * 0.5, 3.2, lean * 0.5)}" fill="${core}"/>`;
      return `<g>${along(47.4, angle, layers)}${pulse(still, "0.9;1;0.9", 1.2 + (index % 4) * 0.25, index * 0.13)}</g>`;
    }).join("");
    return `<path d="${annulus(46.6, 50)}" fill="${violet}" fill-rule="evenodd"/><g>${tongues}${sway(still, 3, 2.6)}</g><circle cx="${C}" cy="${C}" r="47.4" fill="none" stroke="${white}" stroke-width="0.9" opacity="0.85"/>`;
  },
  storm(still, [bright, yellow, cyan, slate]) {
    const bolts = [-62, 28, 148, 232]
      .map((angle) => along(47, angle, `<path d="${bolt(9.6, 4.8)}" fill="${yellow}" stroke="${slate}" stroke-width="0.8" stroke-linejoin="round"/><path d="${bolt(7, 2.4)}" fill="${bright}"/>`))
      .join("");
    const random = seeded(41);
    const arcs = [
      [-40, 8],
      [60, 128],
      [170, 212],
      [254, 300],
    ]
      .map(([from, to], index) => {
        const points = [];
        for (let step = 0; step <= 10; step += 1) {
          points.push(P(53.2 + (random() - 0.5) * 3, from + ((to - from) * step) / 10));
        }
        return `<path d="M${points.map(pt).join("L")}" fill="none" stroke="${cyan}" stroke-width="1" stroke-linejoin="round">${pulse(still, "1;0.15;1;0.6;1", 0.9 + index * 0.2, index * 0.3)}</path>`;
      })
      .join("");
    return `<defs>${linear("st", ["#475569", slate])}${blur("sg", 1.2)}</defs><path d="${annulus(46.6, 51.6)}" fill="url(#st)" fill-rule="evenodd"/><circle cx="${C}" cy="${C}" r="49.2" fill="none" stroke="${cyan}" stroke-width="1.6" filter="url(#sg)" opacity="0.8"/>${arcs}${bolts}`;
  },
  bloom(still, [pink, rose, leafColor, heart]) {
    const vine = `<path d="${arc(50.8, 200, 340)}" fill="none" stroke="#15803d" stroke-width="2" stroke-linecap="round" transform="rotate(180 ${C} ${C})"/>`;
    const leaves = [20, 44, 70, 110, 136, 160]
      .map((angle, index) => along(index % 2 === 0 ? 52 : 50, angle, `<path d="${leafPath(5.4, 3)}" fill="${leafColor}" transform="rotate(${index % 2 === 0 ? 50 : -130})"/>`))
      .join("");
    const rose3 = (x, y, size) =>
      `<circle cx="${x}" cy="${y}" r="${size}" fill="${rose}"/>${flower(x, y, size * 0.92, 6, pink, rose, 15)}${flower(x, y, size * 0.55, 5, rose, heart, 40)}`;
    const blooms = [
      [-150, 51.2, 4.6],
      [-118, 51.6, 5.4],
      [-90, 51.4, 5.8],
      [-62, 51.6, 5.4],
      [-30, 51.2, 4.6],
    ]
      .map(([angle, radius, size]) => {
        const [x, y] = P(radius, angle);
        return rose3(x, y, size);
      })
      .join("");
    const buds = [-170, -10, 100]
      .map((angle) => {
        const [x, y] = P(52.4, angle);
        return `<circle cx="${x}" cy="${y}" r="1.8" fill="${pink}" stroke="${rose}" stroke-width="0.5"/>`;
      })
      .join("");
    const crownLeaves = [-134, -104, -76, -46]
      .map((angle) => along(49.2, angle, `<path d="${leafPath(4.6, 2.6)}" fill="${leafColor}"/>`))
      .join("");
    return `<g>${vine}${leaves}${buds}${sway(still, 1.5, 6)}</g>${crownLeaves}${blooms}`;
  },
  kitsune(still, [orange, ember, cream, dark]) {
    const ear = (angle, flip) => {
      const [x, y] = P(46.2, angle);
      const sideways = flip ? -1 : 1;
      return `<g transform="translate(${x} ${y}) rotate(${r2(angle + 90)})"><path d="M-6.4 1.2L${r2(1.2 * sideways)} -10.6L6.4 1.2Z" fill="${orange}" stroke="${dark}" stroke-width="0.8" stroke-linejoin="round"/><path d="M-3.6 0.6L${r2(0.8 * sideways)} -7L3.6 0.6Z" fill="${cream}"/><path d="M${r2(-0.6 * sideways)} -9L${r2(1.2 * sideways)} -10.6L${r2(2.4 * sideways)} -8.4Z" fill="${dark}"/></g>`;
    };
    const [ex, ey] = P(46.2, -56);
    const twitch = still
      ? ""
      : `<animateTransform attributeName="transform" type="rotate" values="0 ${ex} ${ey};0 ${ex} ${ey};-7 ${ex} ${ey};0 ${ex} ${ey}" keyTimes="0;0.8;0.88;1" dur="4s" repeatCount="indefinite"/>`;
    const tail = [];
    for (let step = 0; step <= 40; step += 1) {
      const angle = 18 + step * 3.2;
      const fluff = 1 + 0.7 * Math.abs(Math.sin(step * 0.9));
      tail.push(P(Math.min(SAFE - 0.8, 52.2 + 2.6 * fluff), angle));
    }
    for (let step = 40; step >= 0; step -= 1) {
      tail.push(P(48.4, 18 + step * 3.2));
    }
    const tip = [];
    for (let step = 30; step <= 40; step += 1) {
      tip.push(P(Math.min(SAFE - 0.8, 52.2 + 2.6 * (1 + 0.7 * Math.abs(Math.sin(step * 0.9)))) - 0.4, 18 + step * 3.2));
    }
    for (let step = 40; step >= 30; step -= 1) {
      tip.push(P(48.8, 18 + step * 3.2));
    }
    return `<defs>${linear("kt", [orange, ember], 0, 0, 1, 1)}</defs><circle cx="${C}" cy="${C}" r="47.4" fill="none" stroke="${ember}" stroke-width="1.6"/><g><path d="${poly(tail)}" fill="url(#kt)" stroke="${dark}" stroke-width="0.6" stroke-linejoin="round"/><path d="${poly(tip)}" fill="${cream}"/>${sway(still, 2.5, 3)}</g>${ear(-124, true)}<g>${ear(-56, false)}${twitch}</g>`;
  },
  arcade(still, [magenta, cyan, violet, night]) {
    const pixels = [];
    for (let index = 0; index < 64; index += 1) {
      const angle = index * 5.625;
      const [x, y] = P(index % 2 === 0 ? 50.8 : 53.2, angle);
      const color = [magenta, cyan, violet][index % 3];
      pixels.push(`<rect x="${r2(x - 1.5)}" y="${r2(y - 1.5)}" width="3" height="3" fill="${color}"/>`);
    }
    const sprite = (grid, unit, x, y, color, blink) => {
      const cells = [];
      grid.forEach((row, rowIndex) => {
        [...row].forEach((cell, columnIndex) => {
          if (cell === "#") {
            cells.push(`<rect x="${r2(x + columnIndex * unit)}" y="${r2(y + rowIndex * unit)}" width="${unit}" height="${unit}" fill="${color}"/>`);
          }
        });
      });
      return `<g>${cells.join("")}${blink}</g>`;
    };
    const heart = [".#.#.", "#####", "#####", ".###.", "..#.."];
    const coin = [".###.", "##.##", "##.##", "##.##", ".###."];
    const [hx, hy] = P(52.2, -45);
    const [cx, cy] = P(52.2, 135);
    return `<path d="${annulus(46.6, 50)}" fill="${night}" fill-rule="evenodd"/><circle cx="${C}" cy="${C}" r="48.3" fill="none" stroke="${cyan}" stroke-width="0.8" stroke-dasharray="2 2">${still ? "" : `<animate attributeName="stroke-dashoffset" from="0" to="8" dur="1s" repeatCount="indefinite"/>`}</circle>${pixels.join("")}${sprite(heart, 1.4, hx - 3.5, hy - 3.5, "#fb7185", pulse(still, "1;1;0.2;1", 1.6))}${sprite(coin, 1.4, cx - 3.5, cy - 3.5, "#facc15", pulse(still, "1;0.3;1", 2.2))}`;
  },
  orbit(still, [ring, first, second, glow]) {
    const planet = (radius, angle, size, color, seconds, reverse) =>
      `<g transform="rotate(${angle} ${C} ${C})"><g><circle cx="${C + radius}" cy="${C}" r="${size}" fill="${color}" stroke="${glow}" stroke-width="0.5"/>${spin(still, seconds, reverse)}</g></g>`;
    return `<defs>${linear("ob", [ring, glow, ring])}</defs><circle cx="${C}" cy="${C}" r="50.5" fill="none" stroke="url(#ob)" stroke-width="2.4"/><ellipse cx="${C}" cy="${C}" rx="55" ry="53" fill="none" stroke="${ring}" stroke-width="0.7" stroke-dasharray="1.5 3" opacity="0.8"/>${planet(50.5, -30, 3.6, first, 14, false)}${planet(50.5, 150, 2.6, second, 9, true)}${planet(54, 70, 1.8, glow, 20, false)}`;
  },
  laurel(still, [leaf, deep, berry, ribbon]) {
    const branch = (from, to, left) =>
      Array.from({ length: 9 }, (_, index) => {
        const angle = from + ((to - from) * index) / 8;
        const outer = index % 2 === 0;
        const [x, y] = P(outer ? 52.4 : 48.8, angle);
        const base = left ? angle + 180 : angle;
        const tilt = base + (outer ? 1 : -1) * 35 * (left ? -1 : 1);
        return `<path d="${leafPath(6.4 - index * 0.2, 3.4)}" fill="${index % 3 === 0 ? deep : leaf}" stroke="${deep}" stroke-width="0.35" transform="translate(${x} ${y}) rotate(${r2(tilt)})"/>`;
      }).join("");
    const berries = [118, 172, 226, 62, 8, -46]
      .map((angle, index) => {
        const [x, y] = P(50.6, angle);
        return `<circle cx="${x}" cy="${y}" r="1.3" fill="${berry}">${pulse(still, "0.6;1;0.6", 3, index * 0.5)}</circle>`;
      })
      .join("");
    const bow = `<path d="M${C - 6} ${C + 52}L${C} ${C + 49}L${C + 6} ${C + 52}L${C + 6} ${C + 56}L${C} ${C + 53}L${C - 6} ${C + 56}Z" fill="${ribbon}" stroke="${deep}" stroke-width="0.4"/>`;
    return `<g>${branch(100, 250, true)}${branch(80, -70, false)}${berries}${sway(still, 2, 6)}</g>${bow}`;
  },
  pixel(still, [first, second, third, night]) {
    const unit = 3.2;
    const seen = new Set();
    const cells = [];
    for (let index = 0; index < 96; index += 1) {
      const [x, y] = P(51.2, index * 3.75);
      const gx = r2(Math.round(x / unit) * unit);
      const gy = r2(Math.round(y / unit) * unit);
      const key = `${gx}:${gy}`;
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      const color = [first, second, third][Math.floor(cells.length / 5) % 3];
      const blink = cells.length % 6 === 0 ? pulse(still, "1;0.25;1", 1.8, (cells.length / 6) * 0.15) : "";
      cells.push(`<rect x="${r2(gx - unit / 2)}" y="${r2(gy - unit / 2)}" width="${unit}" height="${unit}" fill="${color}" stroke="${night}" stroke-width="0.3">${blink}</rect>`);
    }
    return `<circle cx="${C}" cy="${C}" r="48.2" fill="none" stroke="${night}" stroke-width="1.4"/>${cells.join("")}`;
  },
  crystal(still, [light, mid, dark, glint]) {
    const shards = Array.from({ length: 12 }, (_, index) => {
      const angle = index * 30 - 90;
      const length = index % 2 === 0 ? 8.4 : 5.6;
      return along(47.6, angle, shard(length, index % 2 === 0 ? 4.2 : 3.2, light, mid, dark));
    }).join("");
    const glints = [-90, 30, 150]
      .map((angle, index) => {
        const [x, y] = P(55.2, angle);
        return `<g>${sparkle(x, y, 2.2, glint)}${pulse(still, "0;1;0", 2.4, index * 0.8)}</g>`;
      })
      .join("");
    return `<circle cx="${C}" cy="${C}" r="48" fill="none" stroke="${mid}" stroke-width="1.6"/><g>${shards}${spin(still, 60)}</g>${glints}`;
  },
  cat(still, [fur, inner, nose, line]) {
    const ear = (angle) =>
      `<path d="${poly([P(47.5, angle - 13), P(57, angle), P(47.5, angle + 13)])}" fill="${fur}" stroke="${line}" stroke-width="0.8" stroke-linejoin="round"/><path d="${poly([P(49, angle - 7), P(54.4, angle), P(49, angle + 7)])}" fill="${inner}"/>`;
    const whiskers = [
      [176, 168],
      [184, 192],
      [4, 12],
      [-4, -12],
    ]
      .map(([start, end]) => {
        const [x1, y1] = P(48.6, start);
        const [x2, y2] = P(56.4, end);
        return `<path d="M${x1} ${y1}L${x2} ${y2}" stroke="${line}" stroke-width="0.8" stroke-linecap="round"/>`;
      })
      .join("");
    const [t1x, t1y] = P(50, 38);
    const [t2x, t2y] = P(55.6, 56);
    const [t3x, t3y] = P(52.6, 72);
    const tail = `<path d="M${t1x} ${t1y}Q${t2x} ${t2y} ${t3x} ${t3y}" fill="none" stroke="${fur}" stroke-width="2.4" stroke-linecap="round"/>`;
    const [nx, ny] = P(52.4, 90);
    return `<circle cx="${C}" cy="${C}" r="48.6" fill="none" stroke="${fur}" stroke-width="2"/><g>${ear(-125)}${sway(still, 4, 3.2, ...P(47.5, -125))}</g>${ear(-55)}${whiskers}${tail}<circle cx="${nx}" cy="${ny}" r="1.6" fill="${nose}"/>`;
  },
  constellation(still, [star, line, glow, night]) {
    const points = [
      [52, -150],
      [55, -118],
      [50.5, -92],
      [54.5, -60],
      [51, -28],
      [55.5, 4],
      [50.5, 38],
      [54, 74],
      [51.5, 112],
      [55, 146],
    ].map(([radius, angle]) => P(radius, angle));
    const path = `M${points.map(pt).join("L")}`;
    const stars = points
      .map(([x, y], index) => `<g>${sparkle(x, y, index % 3 === 0 ? 2.4 : 1.6, index % 2 === 0 ? star : glow)}${pulse(still, "0.35;1;0.35", 2.2 + (index % 3) * 0.6, index * 0.3)}</g>`)
      .join("");
    return `<circle cx="${C}" cy="${C}" r="48.4" fill="none" stroke="${night}" stroke-width="1.2" opacity="0.8"/><path d="${path}" fill="none" stroke="${line}" stroke-width="0.6" stroke-dasharray="1.6 1.4" opacity="0.85"/>${stars}`;
  },
};

const FIELD = "0 0 300 520";

function drift(still, values, seconds, begin) {
  if (still) {
    return "";
  }
  return `<animateTransform attributeName="transform" type="translate" values="${values}" dur="${r2(seconds)}s" begin="${r2(begin)}s" repeatCount="indefinite"/>`;
}

const EFFECTS = {
  borealis(still, [green, cyan, violet, white]) {
    const ribbons = [green, cyan, violet]
      .map((color, index) => {
        const top = 30 + index * 46;
        const path = `M-40 ${top + 30}C40 ${top - 14} 110 ${top + 64} 180 ${top + 18}S300 ${top - 10} 340 ${top + 26}L340 ${top + 88}C260 ${top + 66} 190 ${top + 110} 110 ${top + 76}S-10 ${top + 78} -40 ${top + 96}Z`;
        const curtains = Array.from({ length: 14 }, (_, stripe) => `<path d="M${-20 + stripe * 26} ${top + 10}L${-14 + stripe * 26} ${top + 96}" stroke="${white}" stroke-width="1.4" opacity="0.18"/>`).join("");
        return `<g><path d="${path}" fill="${color}" opacity="0.5" filter="url(#bb)"/>${curtains}${drift(still, `0 0;${index % 2 === 0 ? 22 : -22} 6;0 0`, 11 + index * 3, -index * 2)}</g>`;
      })
      .join("");
    const random = seeded(3);
    const stars = Array.from({ length: 26 }, () => `<circle cx="${r2(random() * 300)}" cy="${r2(random() * 520)}" r="${r2(0.6 + random() * 0.9)}" fill="${white}" opacity="${r2(0.4 + random() * 0.5)}"/>`).join("");
    return `<defs>${blur("bb", 7)}</defs>${stars}${ribbons}`;
  },
  starfall(still, [white, periwinkle, gold]) {
    const random = seeded(11);
    const field = Array.from({ length: 34 }, () => {
      const x = r2(random() * 300);
      const y = r2(random() * 520);
      return `<circle cx="${x}" cy="${y}" r="${r2(0.5 + random() * 1)}" fill="${random() > 0.5 ? white : periwinkle}">${pulse(still, "0.3;1;0.3", 2 + random() * 3, -random() * 3)}</circle>`;
    }).join("");
    const meteors = Array.from({ length: 9 }, (_, index) => {
      const x = r2(40 + random() * 260);
      const y = r2(random() * 360);
      const length = r2(26 + random() * 24);
      const color = index % 3 === 0 ? gold : white;
      const fall = drift(still, `0 -120;140 620`, 6 + random() * 5, -random() * 10);
      return `<g><path d="M${x} ${y}L${r2(x - length * 0.55)} ${r2(y - length)}" stroke="url(#mt)" stroke-width="1.8" stroke-linecap="round"/><circle cx="${x}" cy="${y}" r="2.2" fill="${color}"/>${sparkle(x, y, 5, color, ' opacity="0.8"')}${fall}</g>`;
    }).join("");
    return `<defs><linearGradient id="mt" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${white}" stop-opacity="0"/><stop offset="1" stop-color="${white}" stop-opacity="0.95"/></linearGradient></defs>${field}${meteors}`;
  },
  embers(still, [glow, flame, red]) {
    const random = seeded(23);
    const sparks = Array.from({ length: 26 }, (_, index) => {
      const x = r2(10 + random() * 280);
      const y = r2(360 + random() * 160);
      const size = r2(1.4 + random() * 2);
      const duration = r2(5 + random() * 4);
      const begin = r2(-random() * 8);
      const color = [glow, flame, red][index % 3];
      const motion = still
        ? ""
        : `<animateTransform attributeName="transform" type="translate" values="0 0;${r2((random() - 0.5) * 40)} -320" dur="${duration}s" begin="${begin}s" repeatCount="indefinite"/><animate attributeName="opacity" values="0;1;0" dur="${duration}s" begin="${begin}s" repeatCount="indefinite"/>`;
      return `<g><circle cx="${x}" cy="${y}" r="${r2(size * 3)}" fill="url(#eh)"/><circle cx="${x}" cy="${y}" r="${size}" fill="${color}"/>${motion}</g>`;
    }).join("");
    return `<defs>${radialGrad("eh", [glow, flame], [0.7, 0])}${radialGrad("eg", [flame, red], [0.55, 0])}</defs><ellipse cx="150" cy="560" rx="260" ry="190" fill="url(#eg)"/>${sparks}`;
  },
  crystals(still, [ice, lilac, pink, white]) {
    const random = seeded(31);
    return Array.from({ length: 13 }, (_, index) => {
      const x = r2(20 + random() * 260);
      const y = r2(30 + random() * 460);
      const size = r2(7 + random() * 9);
      const angle = r2(random() * 50 - 25);
      const color = [ice, lilac, pink][index % 3];
      const gem = `<path d="M0 ${-size}L${r2(size * 0.6)} 0L0 ${size}L${r2(-size * 0.6)} 0Z" fill="${color}" opacity="0.8"/><path d="M0 ${-size}L0 ${size}L${r2(-size * 0.6)} 0Z" fill="${white}" opacity="0.35"/><path d="M${r2(-size * 0.6)} 0L${r2(size * 0.6)} 0" stroke="${white}" stroke-width="0.6" opacity="0.6"/>`;
      return `<g transform="translate(${x} ${y}) rotate(${angle})"><g>${gem}${drift(still, `0 0;0 -16;0 0`, 6 + random() * 4, -random() * 6)}</g></g>${index % 3 === 0 ? `<g>${sparkle(x + 10, y - 12, 3.4, white)}${pulse(still, "0;1;0", 2.4, -random() * 2)}</g>` : ""}`;
    }).join("");
  },
  spectral(still, [pink, indigo, teal]) {
    const colors = [pink, indigo, teal, pink];
    return colors
      .map((color, index) => {
        const base = 80 + index * 112;
        const top = `M-20 ${base}C40 ${base - 34} 90 ${base + 34} 150 ${base}S260 ${base - 34} 320 ${base}`;
        const band = `${top}L320 ${base + 22}C260 ${base - 10} 210 ${base + 56} 150 ${base + 22}S40 ${base - 12} -20 ${base + 22}Z`;
        const motion = still
          ? ""
          : `<animate attributeName="stroke-dashoffset" from="0" to="${index % 2 === 0 ? -60 : 60}" dur="${4 + index}s" repeatCount="indefinite"/>`;
        return `<g><path d="${band}" fill="${color}" opacity="0.32"/><path d="${top}" fill="none" stroke="${color}" stroke-width="2.2" stroke-dasharray="14 10" opacity="0.8">${motion}</path>${drift(still, `0 0;0 ${index % 2 === 0 ? 10 : -10};0 0`, 9 + index * 2, -index)}</g>`;
      })
      .join("");
  },
  golden_mist(still, [cream, gold, amber]) {
    const random = seeded(43);
    const clouds = Array.from({ length: 7 }, (_, index) => {
      const x = r2(random() * 300);
      const y = r2(60 + random() * 420);
      return `<g><ellipse cx="${x}" cy="${y}" rx="${r2(60 + random() * 40)}" ry="${r2(20 + random() * 14)}" fill="${[cream, gold, amber][index % 3]}" opacity="0.42"/>${drift(still, `0 0;${index % 2 === 0 ? 30 : -30} 0;0 0`, 14 + random() * 6, -random() * 10)}</g>`;
    }).join("");
    const dust = Array.from({ length: 30 }, () => {
      const x = r2(random() * 300);
      const y = r2(random() * 520);
      return `<g><circle cx="${x}" cy="${y}" r="${r2(0.8 + random() * 1.2)}" fill="${gold}"/>${drift(still, `0 0;${r2((random() - 0.5) * 20)} -40;0 0`, 8 + random() * 6, -random() * 8)}${pulse(still, "0.3;1;0.3", 2 + random() * 2, -random() * 2)}</g>`;
    }).join("");
    return `<defs>${blur("gm", 12)}</defs><g filter="url(#gm)">${clouds}</g>${dust}`;
  },
  petals(still, [pale, pink, deep]) {
    const random = seeded(53);
    return Array.from({ length: 22 }, (_, index) => {
      const x = r2(random() * 300);
      const y = r2(random() * 520);
      const size = r2(9 + random() * 7);
      const turn = r2(random() * 360);
      const fill = index % 3 === 0 ? pale : index % 3 === 1 ? pink : deep;
      const fall = drift(still, `0 -60;${r2(40 + random() * 40)} 600`, 9 + random() * 6, -random() * 14);
      const roll = still
        ? ""
        : `<animateTransform attributeName="transform" type="rotate" values="${turn};${turn + 360}" dur="${r2(5 + random() * 4)}s" repeatCount="indefinite" additive="sum"/>`;
      return `<g transform="translate(${x} ${y})"><g>${fall}<g transform="rotate(${turn})"><path d="${petalShape(size, size * 0.8)}" fill="${fill}" opacity="0.9"/><path d="M0 0L0 ${r2(-size * 0.7)}" stroke="${deep}" stroke-width="0.5" opacity="0.5"/>${roll}</g></g></g>`;
    }).join("");
  },
  bubbles(still, [aqua, lilac, white]) {
    const random = seeded(61);
    return Array.from({ length: 18 }, (_, index) => {
      const x = r2(random() * 300);
      const y = r2(40 + random() * 480);
      const size = r2(5 + random() * 12);
      const rise = drift(still, `0 0;${r2((random() - 0.5) * 30)} -560`, 10 + random() * 8, -random() * 16);
      return `<g><circle cx="${x}" cy="${y}" r="${size}" fill="${index % 2 === 0 ? aqua : lilac}" fill-opacity="0.16" stroke="${index % 2 === 0 ? aqua : lilac}" stroke-width="1.2" stroke-opacity="0.85"/><path d="M${r2(x - size * 0.55)} ${r2(y - size * 0.1)}A${r2(size * 0.6)} ${r2(size * 0.6)} 0 0 1 ${r2(x - size * 0.1)} ${r2(y - size * 0.58)}" fill="none" stroke="${white}" stroke-width="1.2" stroke-linecap="round" opacity="0.9"/>${rise}</g>`;
    }).join("");
  },
  fireflies(still, [lime, yellow, amber]) {
    const random = seeded(71);
    return `<defs>${radialGrad("fh", [yellow, lime], [0.85, 0])}</defs>${Array.from({ length: 22 }, (_, index) => {
      const x = r2(random() * 300);
      const y = r2(random() * 520);
      const size = r2(1.4 + random() * 1.4);
      const path = `0 0;${r2((random() - 0.5) * 50)} ${r2((random() - 0.5) * 50)};${r2((random() - 0.5) * 50)} ${r2((random() - 0.5) * 50)};0 0`;
      return `<g><circle cx="${x}" cy="${y}" r="${r2(size * 5)}" fill="url(#fh)"/><circle cx="${x}" cy="${y}" r="${size}" fill="${index % 4 === 0 ? amber : yellow}"/>${drift(still, path, 9 + random() * 8, -random() * 10)}${pulse(still, "0.2;1;0.2", 2.4 + random() * 2.4, -random() * 3)}</g>`;
    }).join("")}`;
  },
  drizzle(still, [light, mid, deep]) {
    const random = seeded(83);
    const drops = Array.from({ length: 40 }, (_, index) => {
      const x = r2(random() * 320 - 10);
      const y = r2(random() * 520);
      const length = r2(10 + random() * 14);
      return `<g><path d="M${x} ${y}l${r2(-length * 0.25)} ${length}" stroke="${index % 3 === 0 ? light : mid}" stroke-width="1.2" stroke-linecap="round" opacity="0.7"/>${drift(still, "0 -80;-40 600", 2.4 + random() * 1.6, -random() * 4)}</g>`;
    }).join("");
    const ripples = Array.from({ length: 5 }, () => {
      const x = r2(30 + random() * 240);
      const y = r2(470 + random() * 40);
      const begin = r2(-random() * 2);
      const motion = still
        ? ""
        : `<animate attributeName="rx" values="2;16" dur="2s" begin="${begin}s" repeatCount="indefinite"/><animate attributeName="opacity" values="0.8;0" dur="2s" begin="${begin}s" repeatCount="indefinite"/>`;
      return `<ellipse cx="${x}" cy="${y}" rx="10" ry="3" fill="none" stroke="${deep}" stroke-width="1" opacity="0.6">${motion}</ellipse>`;
    }).join("");
    return `${drops}${ripples}`;
  },
  confetti(still, [pink, yellow, green, blue]) {
    const random = seeded(97);
    return Array.from({ length: 36 }, (_, index) => {
      const x = r2(random() * 300);
      const y = r2(random() * 520);
      const color = [pink, yellow, green, blue][index % 4];
      const turn = r2(random() * 360);
      const piece = index % 3 === 0
        ? `<circle r="2.4" fill="${color}"/>`
        : `<rect x="-2" y="-4" width="4" height="8" rx="0.8" fill="${color}"/>`;
      const fall = drift(still, `0 -60;${r2((random() - 0.5) * 60)} 600`, 7 + random() * 5, -random() * 12);
      const roll = still
        ? ""
        : `<animateTransform attributeName="transform" type="rotate" values="${turn};${turn + 360}" dur="${r2(2 + random() * 2)}s" repeatCount="indefinite"/>`;
      return `<g transform="translate(${x} ${y})"><g>${fall}<g transform="rotate(${turn})">${piece}${roll}</g></g></g>`;
    }).join("");
  },
  retro_grid(still, [line, sun, glow, night]) {
    const horizon = 330;
    const verticals = Array.from({ length: 13 }, (_, index) => `<path d="M150 ${horizon}L${-150 + index * 50} 540" stroke="${line}" stroke-width="1.2" opacity="0.7"/>`).join("");
    const rows = Array.from({ length: 9 }, (_, index) => `<path d="M-20 ${horizon + index * index * 3 + index * 6}H320" stroke="${line}" stroke-width="1" opacity="0.6"/>`).join("");
    const stripes = Array.from({ length: 5 }, (_, index) => `<rect x="60" y="${horizon - 34 + index * 7}" width="180" height="${2 + index * 0.6}" fill="#000"/>`).join("");
    return `<defs>${linear("rs", [sun, glow], 0, 0, 0, 1)}<mask id="rm"><rect width="300" height="${horizon}" fill="#fff"/>${stripes}</mask></defs><rect y="${horizon}" width="300" height="${520 - horizon}" fill="${night}" opacity="0.45"/><circle cx="150" cy="${horizon}" r="72" fill="url(#rs)" opacity="0.8" mask="url(#rm)"/>${verticals}<g>${rows}${drift(still, "0 0;0 15", 1.6, 0)}</g>`;
  },
};

const PLATES = {
  dusk([sun, rose, violet, night]) {
    const stripes = [0, 1, 2, 3].map((index) => `<rect x="160" y="${26 + index * 4.2}" width="64" height="${1.6 + index * 0.3}" fill="${rose}" opacity="0.9"/>`).join("");
    const skyline = "M120 48V36h8v-6h6v10h6V28h7v8h5v-12h9v16h6v-9h7v5h5V22h8v26z";
    return `<circle cx="192" cy="30" r="18" fill="${sun}" opacity="0.95"/>${stripes}<path d="${skyline}" fill="${night}"/><path d="M150 14l3 2l3-2M168 10l2.4 1.6l2.4-1.6" stroke="${night}" stroke-width="1.1" fill="none" stroke-linecap="round"/>`;
  },
  lagoon([aqua, sea, deep, foam]) {
    const waves = [18, 28, 38]
      .map((y, index) => `<path d="M100 ${y}q12 -6 24 0t24 0t24 0t24 0t24 0t24 0V48H100Z" fill="${[aqua, sea, deep][index]}" opacity="0.9"/>`)
      .join("");
    return `${waves}<circle cx="212" cy="12" r="7" fill="${foam}" opacity="0.9"/><path d="M190 30c4-10 10-16 18-18M190 30c-2-8-8-12-14-12M190 30c6-4 14-4 18 0" stroke="${deep}" stroke-width="2.2" fill="none" stroke-linecap="round"/><path d="M190 30v18" stroke="${deep}" stroke-width="2.4"/>`;
  },
  forest([mint, green, pine, mist]) {
    const tree = (x, height, color) => `<path d="M${x} ${48 - height}l${height * 0.32} ${height * 0.45}h-${height * 0.12}l${height * 0.2} ${height * 0.3}h-${height * 0.12}l${height * 0.22} ${height * 0.25}h-${height * 1.32}l${height * 0.22} -${height * 0.25}h-${height * 0.12}l${height * 0.2} -${height * 0.3}h-${height * 0.12}Z" fill="${color}"/>`;
    const back = [110, 134, 158, 182, 206, 230].map((x) => tree(x, 30, mint)).join("");
    const front = [122, 150, 178, 204, 228].map((x, index) => tree(x, index % 2 === 0 ? 40 : 34, pine)).join("");
    return `${back}<rect x="100" y="30" width="140" height="8" fill="${mist}" opacity="0.35"/>${front}<path d="M100 46h140v2H100z" fill="${green}"/>`;
  },
  ember([gold, orange, red, dark]) {
    const flames = [118, 140, 160, 182, 204, 226]
      .map((x, index) => `<path d="M${x} 48c-7 0 -9 -10 -4 -16c0 6 3 8 4 8c-2 -8 2 -14 8 -20c-2 8 4 10 4 18c0 6 -4 10 -12 10z" fill="${index % 2 === 0 ? orange : red}"/><path d="M${x + 3} 48c-3 0 -4 -5 -1 -9c1 3 3 4 4 4c0 2 0 5 -3 5z" fill="${gold}"/>`)
      .join("");
    const random = seeded(5);
    const sparks = Array.from({ length: 12 }, () => `<circle cx="${r2(110 + random() * 125)}" cy="${r2(4 + random() * 26)}" r="${r2(0.8 + random() * 1.2)}" fill="${gold}"/>`).join("");
    return `<rect x="100" y="40" width="140" height="8" fill="${dark}" opacity="0.6"/>${flames}${sparks}`;
  },
  aurora([cyan, violet, pink, night, white]) {
    const random = seeded(9);
    const stars = Array.from({ length: 12 }, () => `<circle cx="${r2(110 + random() * 125)}" cy="${r2(3 + random() * 16)}" r="${r2(0.6 + random() * 0.7)}" fill="${white}"/>`).join("");
    return `${stars}<path d="M90 30C120 6 150 40 180 14S230 18 244 6V26C220 36 190 24 160 38S110 36 90 42Z" fill="${cyan}" opacity="0.6"/><path d="M110 26C140 12 170 34 200 18S236 20 244 14V30C222 34 196 28 170 40S126 36 110 40Z" fill="${violet}" opacity="0.6"/><path d="M100 48L130 30L148 40L176 22L204 40L222 30L244 44V48Z" fill="${night}"/><path d="M176 22l-6 6h12z" fill="${pink}" opacity="0.8"/>`;
  },
  sakura([blossom, pink, deep, bark]) {
    const branch = `<path d="M240 4C214 12 196 10 176 22S142 34 118 46" stroke="${bark}" stroke-width="2.6" fill="none" stroke-linecap="round"/><path d="M196 14c-4 -6 -10 -8 -16 -8M164 28c-2 6 0 12 4 16" stroke="${bark}" stroke-width="1.6" fill="none" stroke-linecap="round"/>`;
    const blooms = [
      [226, 8, 4],
      [204, 16, 4.6],
      [182, 8, 3.4],
      [176, 26, 4.2],
      [150, 34, 3.8],
      [168, 42, 3],
      [130, 42, 3.2],
    ]
      .map(([x, y, size], index) => flower(x, y, size, 5, index % 2 === 0 ? blossom : pink, deep, index * 13))
      .join("");
    return `${branch}${blooms}`;
  },
  cosmos([indigo, violet, magenta, white]) {
    const random = seeded(29);
    const stars = Array.from({ length: 18 }, () => `<circle cx="${r2(96 + random() * 140)}" cy="${r2(3 + random() * 42)}" r="${r2(0.5 + random() * 0.9)}" fill="${white}" opacity="0.9"/>`).join("");
    return `<ellipse cx="170" cy="24" rx="60" ry="16" fill="${magenta}" opacity="0.35"/>${stars}<circle cx="206" cy="24" r="11" fill="${violet}"/><path d="M195 20a11 11 0 0 1 22 0" fill="${magenta}" opacity="0.6"/><ellipse cx="206" cy="24" rx="19" ry="4.4" fill="none" stroke="${white}" stroke-width="1.4" transform="rotate(-16 206 24)"/><circle cx="150" cy="12" r="3.4" fill="${indigo}" stroke="${white}" stroke-width="0.8"/>${sparkle(130, 30, 4, white)}`;
  },
  slate([light, mid, dark, ice]) {
    const shards = [
      "M120 48L146 10L162 48Z",
      "M146 10L178 0L162 48Z",
      "M162 48L178 0L200 36Z",
      "M178 0L220 0L200 36Z",
      "M200 36L220 0L240 24V48H190Z",
    ];
    const fills = [mid, light, dark, mid, light];
    return `${shards.map((d, index) => `<path d="${d}" fill="${fills[index]}" opacity="0.9"/>`).join("")}<path d="M146 10L162 48M178 0L200 36" stroke="${ice}" stroke-width="1" opacity="0.7"/>`;
  },
  circuit([navy, teal, cyan, magenta]) {
    const traces = [
      "M100 14H150L160 24H200L208 16H240",
      "M110 34H140L150 42H190L200 32H240",
      "M170 24V8H226",
      "M150 42V48M214 32V48",
    ];
    const nodes = [
      [150, 14],
      [200, 24],
      [226, 8],
      [140, 34],
      [190, 42],
      [214, 32],
    ];
    return `<rect x="100" y="0" width="140" height="48" fill="${navy}" opacity="0.5"/>${traces.map((d, index) => `<path d="${d}" fill="none" stroke="${index % 2 === 0 ? cyan : teal}" stroke-width="1.6" stroke-linejoin="round"/>`).join("")}${nodes.map(([x, y], index) => `<circle cx="${x}" cy="${y}" r="2.4" fill="${index % 2 === 0 ? magenta : cyan}" stroke="${navy}" stroke-width="0.8"/>`).join("")}<rect x="176" y="2" width="10" height="8" rx="1" fill="${navy}" stroke="${cyan}" stroke-width="1"/>`;
  },
  koi([water, sea, deep, coral, cream]) {
    const fish = (x, y, turn, body, spot) =>
      `<g transform="translate(${x} ${y}) rotate(${turn})"><path d="M-12 0C-8 -5 4 -6 10 0C4 6 -8 5 -12 0Z" fill="${body}"/><path d="M-12 0L-18 -4L-16 0L-18 4Z" fill="${body}"/><circle cx="2" cy="-1" r="2.2" fill="${spot}"/><circle cx="7" cy="-1.2" r="0.8" fill="${deep}"/></g>`;
    const ripples = [
      [140, 34, 10],
      [208, 12, 8],
      [226, 38, 6],
    ]
      .map(([x, y, size]) => `<ellipse cx="${x}" cy="${y}" rx="${size}" ry="${size * 0.4}" fill="none" stroke="${cream}" stroke-width="1.2" opacity="0.8"/>`)
      .join("");
    return `${ripples}${fish(176, 24, -12, coral, cream)}${fish(214, 30, 160, cream, coral)}<circle cx="122" cy="14" r="6" fill="${sea}" opacity="0.8"/><path d="M116 14h12M122 8v12" stroke="${deep}" stroke-width="0.8" opacity="0.7"/>`;
  },
  peaks([pale, mid, shadow, snow, ridge]) {
    return `<circle cx="220" cy="12" r="7" fill="${snow}"/><path d="M100 48L136 18L156 32L182 6L212 34L228 22L240 32V48Z" fill="${ridge}"/><path d="M182 6L190 14L184 13L178 18L176 12Z" fill="${snow}"/><path d="M136 18L142 23L137 22L132 26L130 23Z" fill="${snow}"/><path d="M100 48L130 34L160 44L194 28L240 42V48Z" fill="${shadow}"/>`;
  },
  meadow([sky, light, grass, deep, petal]) {
    const flowers = [
      [130, 36],
      [152, 40],
      [176, 34],
      [198, 42],
      [222, 36],
      [234, 44],
    ]
      .map(([x, y], index) => `<path d="M${x} ${y + 8}V${y}" stroke="${deep}" stroke-width="1"/>${flower(x, y, 2.6, 5, index % 2 === 0 ? petal : sky, index % 2 === 0 ? deep : petal, index * 20)}`)
      .join("");
    return `<circle cx="214" cy="12" r="7" fill="${petal}" opacity="0.9"/><path d="M100 48C130 30 170 30 200 38S232 34 240 30V48Z" fill="${grass}"/><path d="M100 48C140 38 190 42 240 40V48Z" fill="${deep}"/>${flowers}<path d="M110 14c6 -4 12 -4 16 0M150 10c6 -4 12 -4 16 0" stroke="${light}" stroke-width="1.4" fill="none" stroke-linecap="round"/>`;
  },
};


const TAG_BADGES = {
  shield: "M12 2L20 5V11C20 16.2 16.6 20.4 12 22C7.4 20.4 4 16.2 4 11V5Z",
  flame: "M12 2C13 6 17 8 17 13.5C17 17.6 14.8 21 12 21S7 17.6 7 13.5C7 10.8 8.4 9.2 9.6 8C9.6 10.4 10.6 11.6 11.8 12C11 8.6 11.4 5 12 2Z",
  bolt: "M13.5 2L5 13.5H11L9.5 22L19 9.5H13L13.5 2Z",
  star: (() => {
    const points = [];
    for (let index = 0; index < 10; index += 1) {
      const radius = index % 2 === 0 ? 10.5 : 4.4;
      const angle = rad(index * 36 - 90);
      points.push([r2(12 + radius * Math.cos(angle)), r2(12.6 + radius * Math.sin(angle))]);
    }
    return poly(points);
  })(),
  gamepad: "M7 7H17C19.8 7 21.5 9.5 21.8 13L22 16.5C22.2 18.4 20.2 19.4 18.8 18L16.5 15.5H7.5L5.2 18C3.8 19.4 1.8 18.4 2 16.5L2.2 13C2.5 9.5 4.2 7 7 7ZM6.5 10V12H4.8V13.6H6.5V15.3H8.1V13.6H9.8V12H8.1V10ZM15 11.5A1 1 0 1 0 17 11.5A1 1 0 1 0 15 11.5ZM17 13.6A1 1 0 1 0 19 13.6A1 1 0 1 0 17 13.6Z",
  crown: "M3 18L2 7L7.5 11L12 4L16.5 11L22 7L21 18ZM3 19.5H21V21.5H3Z",
  leaf: "M20 3C20 3 9 3 6 9C3.6 13.8 5.5 18 5.5 18L4 21L5.6 21.6L7 18.8C7 18.8 11.8 20.2 16 17C20.6 13.4 20 3 20 3Z",
  code: "M8.6 6.4L3 12L8.6 17.6L10 16.2L5.8 12L10 7.8ZM15.4 6.4L21 12L15.4 17.6L14 16.2L18.2 12L14 7.8ZM13.2 4L15 4.5L10.8 20L9 19.5Z",
  heart: "M12 21L10.6 19.7C5.4 15 2 11.9 2 8.1C2 5 4.4 2.6 7.5 2.6C9.2 2.6 10.9 3.4 12 4.7C13.1 3.4 14.8 2.6 16.5 2.6C19.6 2.6 22 5 22 8.1C22 11.9 18.6 15 13.4 19.7Z",
  moon: "M20 15.5A8.5 8.5 0 0 1 8.5 4A8.5 8.5 0 1 0 20 15.5Z",
  sun: (() => {
    const rays = Array.from({ length: 8 }, (_, index) => {
      const angle = index * 45;
      const at = (radius, offset) => {
        const value = rad(angle + offset);
        return [r2(12 + radius * Math.cos(value)), r2(12 + radius * Math.sin(value))];
      };
      return poly([at(7, -9), at(10.8, 0), at(7, 9)]);
    }).join("");
    return `M7.5 12A4.5 4.5 0 1 0 16.5 12A4.5 4.5 0 1 0 7.5 12Z${rays}`;
  })(),
  diamond: "M7 3H17L22 9L12 21L2 9Z",
  anchor: "M12 2A2.5 2.5 0 0 1 13 6.8V8.5H16V10.5H13V19.4C15.9 19 18.2 17 18.8 14.3H16.8L20 10.5L22 15C21.2 18.9 17.1 21.9 12 22C6.9 21.9 2.8 18.9 2 15L4 10.5L7.2 14.3H5.2C5.8 17 8.1 19 11 19.4V10.5H8V8.5H11V6.8A2.5 2.5 0 0 1 12 2ZM12 3.6A0.9 0.9 0 1 0 12 5.4A0.9 0.9 0 1 0 12 3.6Z",
  rocket: "M12 2C15.5 4.5 17 8.5 16.5 13.5L19 16.5V20L15.5 18H8.5L5 20V16.5L7.5 13.5C7 8.5 8.5 4.5 12 2ZM12 7.5A1.8 1.8 0 1 0 12 11.1A1.8 1.8 0 1 0 12 7.5ZM10.5 19H13.5L12 22.5Z",
  music: "M9 18.5A3 3 0 1 1 7 15.7V4.5L20 2V15.5A3 3 0 1 1 18 12.7V6.6L9 8.3Z",
  paw: "M12 12C15 12 18 15.5 18 18C18 20 16.5 21 15 21C13.8 21 13 20.4 12 20.4C11 20.4 10.2 21 9 21C7.5 21 6 20 6 18C6 15.5 9 12 12 12ZM3 10.5A2 2 0 1 0 7 10.5A2 2 0 1 0 3 10.5ZM6.8 6A2.2 2.2 0 1 0 11.2 6A2.2 2.2 0 1 0 6.8 6ZM12.8 6A2.2 2.2 0 1 0 17.2 6A2.2 2.2 0 1 0 12.8 6ZM17 10.5A2 2 0 1 0 21 10.5A2 2 0 1 0 17 10.5Z",
  flower: (() => {
    const petals = Array.from({ length: 5 }, (_, index) => {
      const angle = rad(index * 72 - 90);
      const x = r2(12 + 5 * Math.cos(angle));
      const y = r2(12 + 5 * Math.sin(angle));
      return `M${r2(x - 3.8)} ${y}A3.8 3.8 0 1 0 ${r2(x + 3.8)} ${y}A3.8 3.8 0 1 0 ${r2(x - 3.8)} ${y}Z`;
    }).join("");
    return `${petals}M9.4 12A2.6 2.6 0 1 0 14.6 12A2.6 2.6 0 1 0 9.4 12Z`;
  })(),
  wave: "M2 9C4.5 9 5.5 5 8.5 5S12.5 9 15.5 9S19.5 5 22 5V8C19.5 8 18.5 12 15.5 12S11.5 8 8.5 8S4.5 12 2 12ZM2 16C4.5 16 5.5 12 8.5 12S12.5 16 15.5 16S19.5 12 22 12V15C19.5 15 18.5 19 15.5 19S11.5 15 8.5 15S4.5 19 2 19Z",
  mountain: "M2 20L9 7L13 14L15.5 10.5L22 20Z",
  hexagon: poly(Array.from({ length: 6 }, (_, index) => {
    const angle = rad(index * 60 + 30);
    return [r2(12 + 10 * Math.cos(angle)), r2(12 + 10 * Math.sin(angle))];
  })),
};

function write(folder, name, content) {
  const directory = join(ROOT, folder);
  mkdirSync(directory, { recursive: true });
  writeFileSync(join(directory, name), content);
}

function clear(folder) {
  const directory = join(ROOT, folder);
  mkdirSync(directory, { recursive: true });
  for (const name of readdirSync(directory)) {
    rmSync(join(directory, name));
  }
}

for (const folder of ["decorations", "effects", "nameplates", "tags"]) {
  clear(folder);
}

for (const item of DECORATION_ITEMS) {
  const draw = DECORATIONS[item.id];
  if (draw === undefined) {
    throw new Error(`missing decoration ${item.id}`);
  }
  const frame = ' width="120" height="120"';
  write("decorations", `${item.id}.svg`, svgDoc("0 0 120 120", draw(false, item.colors), frame));
  write("decorations", `${item.id}.still.svg`, svgDoc("0 0 120 120", draw(true, item.colors), frame));
}

for (const item of EFFECT_ITEMS) {
  const draw = EFFECTS[item.id];
  if (draw === undefined) {
    throw new Error(`missing effect ${item.id}`);
  }
  const frame = ' width="300" height="520" preserveAspectRatio="xMidYMid slice"';
  write("effects", `${item.id}.svg`, svgDoc(FIELD, draw(false, item.colors), frame));
  write("effects", `${item.id}.still.svg`, svgDoc(FIELD, draw(true, item.colors), frame));
}

for (const item of NAMEPLATE_ITEMS) {
  const pattern = PLATES[item.id];
  if (pattern === undefined) {
    throw new Error(`missing nameplate ${item.id}`);
  }
  const body = `<defs>${linear("n", item.colors.slice(0, 3), 0, 0, 1, 0)}</defs><rect width="240" height="48" fill="url(#n)" opacity="0.85"/>${pattern(item.colors)}`;
  write("nameplates", `${item.id}.svg`, svgDoc("0 0 240 48", body, ' width="240" height="48" preserveAspectRatio="xMaxYMid slice"'));
}

for (const item of TAG_BADGE_ITEMS) {
  const path = TAG_BADGES[item.id];
  if (path === undefined) {
    throw new Error(`missing tag badge ${item.id}`);
  }
  write("tags", `${item.id}.svg`, svgDoc("0 0 24 24", `<path d="${path}" fill="#000" fill-rule="evenodd"/>`, ' width="24" height="24"'));
}

process.stdout.write(`${TAG_BADGE_ITEMS.length} badges de tag, ${DECORATION_ITEMS.length} décorations, ${EFFECT_ITEMS.length} effets, ${NAMEPLATE_ITEMS.length} plaques (rayon ${FACE}, marge ${SAFE})\n`);
