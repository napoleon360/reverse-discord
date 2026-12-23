import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { compile } from "svelte/compiler";

export const THEMES = ["dark", "light", "midnight_obsidian", "abyssal_cyan", "crimson_eclipse", "emerald_forest"] as const;

export type Theme = (typeof THEMES)[number];
export type Rule = { selector: string; declarations: Record<string, string> };

const sheet = readFileSync(new URL("../../src/theme.css", import.meta.url), "utf8");

function declarationsOf(block: string): Record<string, string> {
  return Object.fromEntries([...block.matchAll(/([a-z-]+):\s*([^;]+);/g)].map((match) => [match[1], match[2].trim()]));
}

function blockAt(selector: string): Record<string, string> {
  const start = sheet.indexOf(selector);
  if (start === -1) {
    throw new Error(`no rule ${selector} in theme.css`);
  }
  return declarationsOf(sheet.slice(sheet.indexOf("{", start) + 1, sheet.indexOf("}", start)));
}

const aliases = Object.fromEntries([...sheet.matchAll(/^\s*(--[a-z0-9-]+):\s*(var\(--rcord-[a-z0-9-]+\));/gm)].map((match) => [match[1], match[2]]));
const dark = blockAt(':where(:root, :root[data-theme="dark"])');

export function colorIn(theme: Theme, value: string): number {
  const tokens = { ...aliases, ...dark, ...(theme === "dark" ? {} : blockAt(`:where(:root[data-theme="${theme}"])`)) };
  let current = value.trim();
  for (let step = 0; step < 8; step += 1) {
    const hex = /^#([0-9a-f]{6})$/i.exec(current);
    if (hex !== null) {
      return Number.parseInt(hex[1], 16);
    }
    const name = /^var\((--[a-z0-9-]+)\)$/.exec(current)?.[1];
    if (name === undefined || tokens[name] === undefined) {
      break;
    }
    current = tokens[name];
  }
  throw new Error(`${value} is not a plain colour in ${theme}`);
}

export function rulesOf(component: string): Rule[] {
  const filename = fileURLToPath(new URL(`../../src/components/${component}.svelte`, import.meta.url));
  const { css } = compile(readFileSync(filename, "utf8"), { filename, generate: "client", dev: false });
  const plain = (css?.code ?? "").replace(/\.svelte-[a-z0-9]+|:where\(\.svelte-[a-z0-9]+\)/g, "");
  return [...plain.matchAll(/([^{}]+)\{([^{}]*)\}/g)].flatMap((match) =>
    match[1].split(",").map((selector) => ({ selector: selector.replace(/\s+/g, " ").trim(), declarations: declarationsOf(match[2]) })),
  );
}

export function styled(rules: readonly Rule[], selector: string): Record<string, string> {
  return Object.assign({}, ...rules.filter((rule) => rule.selector === selector).map((rule) => rule.declarations)) as Record<string, string>;
}
