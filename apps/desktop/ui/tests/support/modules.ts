import { registerHooks } from "node:module";

const blocked = new Set<string>();
const requested: string[] = [];
let ready = false;

export function blockModule(name: string, on: boolean): void {
  if (on) {
    blocked.add(name);
  } else {
    blocked.delete(name);
  }
}

export function importsOf(name: string): number {
  return requested.filter((entry) => entry === name).length;
}

export function hookModules(): void {
  if (ready) {
    return;
  }
  ready = true;
  registerHooks({
    resolve(specifier, context, nextResolve) {
      const parent = context.parentURL ?? "";
      if (!specifier.startsWith(".") || !parent.includes("/src/")) {
        return nextResolve(specifier, context);
      }
      const name = specifier.slice(specifier.lastIndexOf("/") + 1);
      requested.push(name);
      if (blocked.has(name)) {
        throw new TypeError(`Failed to fetch dynamically imported module: ${name}`);
      }
      const found = nextResolve(/\.[a-z]+$/.test(specifier) ? specifier : `${specifier}.ts`, context);
      const tab = new URL(parent).searchParams.get("tab");
      return tab === null ? found : { ...found, url: `${found.url}?tab=${tab}` };
    },
    load(url, context, nextLoad) {
      return new URL(url).pathname.endsWith(".svelte")
        ? { format: "module", source: "export default function component() { return undefined; }", shortCircuit: true }
        : nextLoad(url, context);
    },
  });
}

export function moduleOf<T>(path: string, tab: string): Promise<T> {
  hookModules();
  return import(new URL(`../../src/lib/${path}.ts?tab=${tab}`, import.meta.url).href) as Promise<T>;
}
