import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { parse } from "svelte/compiler";

type Css = { type: string; name?: string; property?: string; value?: string; prelude?: Css | string; block?: Css; children?: Css[]; selectors?: Css[] };

const sheet = parse(readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8"), { modern: true }).css as unknown as Css;
const phone = (sheet.children ?? []).filter((entry) => entry.type === "Atrule" && entry.prelude === "(max-width: 767px)").flatMap((entry) => entry.block?.children ?? []);

function classes(selector: Css): string[][] {
  return (selector.children ?? []).map((part) => (part.selectors ?? []).map((simple) => (simple.type === "ClassSelector" ? (simple.name ?? "") : "?")));
}

function shown(shell: string[], drawer: string[]): string | null {
  let best = { weight: 0, value: null as string | null };
  for (const rule of phone) {
    const value = rule.block?.children?.find((entry) => entry.property === "transform")?.value;
    for (const selector of value === undefined ? [] : ((rule.prelude as Css).children ?? [])) {
      const parts = classes(selector);
      const last = parts.at(-1) ?? [];
      const above = parts.slice(0, -1).flat();
      const weight = last.length + above.length;
      if (last.every((name) => drawer.includes(name)) && above.every((name) => shell.includes(name)) && weight >= best.weight) {
        best = { weight, value: value ?? null };
      }
    }
  }
  return best.value;
}

test("on a phone, both drawers open wherever the person is", () => {
  for (const place of [[], ["home"], ["discover"]]) {
    for (const drawer of ["nav", "side"]) {
      assert.match(shown(["shell", ...place], [drawer]) ?? "", /^translateX/, `${place} ${drawer} closed`);
      assert.equal(shown(["shell", ...place], [drawer, "open"]), "none", `${place} ${drawer} open`);
    }
  }
});
