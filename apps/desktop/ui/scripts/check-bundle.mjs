import { existsSync, readFileSync, statSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const UI_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const LIMIT_KB = 465;

function option(name, fallback) {
  const index = process.argv.indexOf(name);
  return index === -1 ? fallback : process.argv[index + 1];
}

const dist = resolve(UI_ROOT, option("--dist", "dist"));
const limit = Number(option("--max-kb", String(LIMIT_KB)));

function fail(message) {
  console.error(message);
  process.exit(1);
}

if (!Number.isFinite(limit) || limit <= 0 || limit > LIMIT_KB) fail(`Plafond invalide : ${option("--max-kb", "")} (entre 0 et ${LIMIT_KB} kB, jamais au-dessus).`);
const page = resolve(dist, "index.html");
if (!existsSync(page)) fail(`${page} absent : lancez « npx vite build » avant ce contrôle.`);

const html = readFileSync(page, "utf8");
const entries = [...html.matchAll(/<script\b[^>]*\btype="module"[^>]*\bsrc="\/([^"]+\.js)"/g)].map((match) => match[1]);
const preloads = [...html.matchAll(/<link\b[^>]*\brel="modulepreload"[^>]*\bhref="\/([^"]+\.js)"/g)].map((match) => match[1]);
if (entries.length !== 1) fail(`index.html doit charger un seul script module, trouvé : ${entries.length}.`);

const STATIC_IMPORT = /(?:^|[;}\n])\s*(?:import|export)\s*(?:[\w$*{][^"'`()]*?\bfrom\s*)?["'](\.{1,2}\/[^"']+\.js)["']/g;
const startup = new Set();
const pending = [entries[0], ...preloads];
while (pending.length > 0) {
  const file = pending.pop();
  if (startup.has(file)) continue;
  const path = resolve(dist, file);
  if (!existsSync(path)) fail(`Morceau introuvable : ${file}`);
  startup.add(file);
  const code = readFileSync(path, "utf8");
  for (const match of code.matchAll(STATIC_IMPORT)) {
    pending.push(resolve(dirname(path), match[1]).slice(dist.length + 1).replaceAll("\\", "/"));
  }
}

const sizes = [...startup].map((file) => ({ file, bytes: statSync(resolve(dist, file)).size }));
const total = sizes.reduce((sum, entry) => sum + entry.bytes, 0);
const kb = (bytes) => (bytes / 1000).toFixed(2).replace(".", ",");
for (const entry of sizes) console.log(`${entry.file} : ${kb(entry.bytes)} kB`);
console.log(`Paquet de démarrage : ${kb(total)} kB (${sizes.length} morceau${sizes.length > 1 ? "x" : ""}), plafond ${String(limit).replace(".", ",")} kB.`);
if (total > limit * 1000) fail(`Le paquet de démarrage dépasse le plafond de ${kb(total - limit * 1000)} kB : chargez par import() ce qui n'est pas utile au premier affichage.`);
