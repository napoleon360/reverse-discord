import { readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const target = resolve(root, "src/lib/plugins/lookalikes.ts");
const source = process.argv[2];

if (source === undefined) {
  console.error("Usage : node scripts/lookalikes.mjs <confusables.txt de https://www.unicode.org/Public/18.0.0/security/>");
  process.exit(2);
}

const EXTRA = [
  ["к", "k"],
  ["κ", "k"],
  ["χ", "x"],
  ["ƅ", "b"],
  ["ꓼ", ";"],
];
const INKLESS = /[\p{M}\p{C}\p{Z}\p{White_Space}\p{Default_Ignorable_Code_Point}\u2800]/gu;

const bare = (text) => text.normalize("NFKD").replace(INKLESS, "");
const listed = new Map();
for (const line of readFileSync(source, "utf8").split("\n")) {
  const entry = /^([0-9A-F]+) ;\t([0-9A-F ]+) ;\tMA\t/.exec(line);
  if (entry !== null) {
    const form = String.fromCodePoint(Number.parseInt(entry[1], 16));
    const letters = entry[2].split(" ").map((hex) => String.fromCodePoint(Number.parseInt(hex, 16))).join("");
    listed.set(form, bare(letters) || letters);
  }
}

const table = new Map(listed);
for (const [form, letters] of EXTRA) {
  const model = listed.get(form) ?? form;
  for (const twin of [model, ...[...listed].filter(([, like]) => like === model).map(([like]) => like)]) {
    table.set(twin, letters);
  }
}

const glyphs = (text) => Array.from(text, (char) => table.get(char) ?? char).join("");
const skeleton = (text) => glyphs(bare(glyphs(text))).toLowerCase().replace(/i/g, "l").replace(/rn/g, "m").replace(/vv/g, "w");

for (const [form, letters] of [...table]) {
  table.delete(form);
  if (skeleton(form) !== skeleton(letters)) {
    table.set(form, letters);
  }
}
const lost = [...listed].filter(([form, letters]) => skeleton(form) !== skeleton(letters));
if (lost.length > 0) {
  console.error(`${lost.length} formes d'Unicode ne sont plus ramenées à leur modèle : ${lost.map(([form]) => form.codePointAt(0).toString(16)).join(" ")}`);
  process.exit(1);
}

const groups = Map.groupBy(table, ([, letters]) => letters);
const escape = (text) =>
  Array.from(text, (char) => {
    const point = char.codePointAt(0);
    if (char === '"' || char === "\\") {
      return `\\${char}`;
    }
    return point < 0x7f ? char : point > 0xffff ? `\\u{${point.toString(16)}}` : `\\u${point.toString(16).padStart(4, "0")}`;
  }).join("");
const rows = [...groups]
  .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
  .map(([letters, forms]) => `  ["${escape(letters)}", "${escape(forms.map(([form]) => form).sort((a, b) => a.codePointAt(0) - b.codePointAt(0)).join(""))}"],`);

writeFileSync(
  target,
  [
    "const FORMS: readonly (readonly [string, string])[] = [",
    ...rows,
    "];",
    "",
    "export const LOOKALIKES: ReadonlyMap<string, string> = new Map(FORMS.flatMap(([letters, forms]) => Array.from(forms, (form) => [form, letters] as const)));",
    "",
  ].join("\n"),
);
console.log(`${table.size} formes écrites dans src/lib/plugins/lookalikes.ts, pour ${listed.size} formes d'Unicode`);
