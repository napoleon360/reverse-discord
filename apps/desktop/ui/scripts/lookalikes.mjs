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
];
const INKLESS = /[\p{M}\p{C}\p{Z}\p{White_Space}\p{Default_Ignorable_Code_Point}⠀]/gu;
const bare = (text) => text.normalize("NFKD").replace(INKLESS, "");
const final = (text) => text.toLowerCase().replace(/rn/g, "m").replace(/vv/g, "w");

const full = new Map(EXTRA);
for (const line of readFileSync(source, "utf8").split("\n")) {
  const entry = /^([0-9A-F]+) ;\t([0-9A-F ]+) ;\tMA\t/.exec(line);
  if (entry === null) {
    continue;
  }
  const form = String.fromCodePoint(Number.parseInt(entry[1], 16));
  const letters = entry[2].split(" ").map((hex) => String.fromCodePoint(Number.parseInt(hex, 16))).join("");
  if (!/^[A-Za-z0-9]+$/.test(letters) || (/^[A-Za-z0-9]$/.test(form) && letters.length !== 1) || full.has(form)) {
    continue;
  }
  full.set(form, letters);
}

const groups = new Map();
for (const [form, letters] of full) {
  const plain = bare(form);
  const resolved = [...plain].length === 1 && plain !== form && full.has(plain) && final(full.get(plain)) === final(letters);
  if (final(plain) === final(letters) || resolved) {
    continue;
  }
  groups.set(letters, [...(groups.get(letters) ?? []), form]);
}

const escape = (char) => {
  const point = char.codePointAt(0);
  return point < 0x80 ? char : point > 0xffff ? `\\u{${point.toString(16)}}` : `\\u${point.toString(16).padStart(4, "0")}`;
};
const rows = [...groups]
  .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
  .map(([letters, forms]) => `  ["${letters}", "${forms.sort((a, b) => a.codePointAt(0) - b.codePointAt(0)).map(escape).join("")}"],`);
const count = [...groups.values()].reduce((sum, forms) => sum + forms.length, 0);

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
console.log(`${count} formes écrites dans src/lib/plugins/lookalikes.ts`);
