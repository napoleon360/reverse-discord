import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { fileURLToPath } from "node:url";
import { compile, parse } from "svelte/compiler";

type Rendered = { body: string };
type Called = { callee?: { name?: string }; arguments?: Array<{ start: number; end: number }>; end: number };
type Declared = { declarations?: Array<{ id: { name?: string }; init: Called | null }> };

export class Code {
  readonly text: string;

  constructor(text: string) {
    this.text = text;
  }
}

const server = import.meta.resolve("svelte/server");
const states: Array<Record<string, unknown>> = [{}];
let ready = false;

function startedWith(source: string, state: Record<string, unknown>): string {
  const body = (parse(source, { modern: true }).instance?.content.body ?? []) as unknown as Declared[];
  const cuts = Object.entries(state).map(([name, value]) => {
    const init = body.flatMap((entry) => entry.declarations ?? []).find((entry) => entry.id.name === name)?.init;
    if (init?.callee?.name !== "$state" || init.arguments === undefined) {
      throw new Error(`no state named ${name}`);
    }
    const [first] = init.arguments;
    return { start: first?.start ?? init.end - 1, end: first?.end ?? init.end - 1, text: value instanceof Code ? value.text : JSON.stringify(value) };
  });
  return cuts.sort((left, right) => right.start - left.start).reduce((text, cut) => `${text.slice(0, cut.start)}${cut.text}${text.slice(cut.end)}`, source);
}

function hookComponents(): void {
  if (ready) {
    return;
  }
  ready = true;
  registerHooks({
    resolve(specifier, context, nextResolve) {
      const local = specifier.startsWith(".") && (context.parentURL ?? "").includes("/src/");
      return nextResolve(local && !/\.[a-z]+$/.test(specifier) ? `${specifier}.ts` : specifier, context);
    },
    load(url, context, nextLoad) {
      if (!new URL(url).pathname.endsWith(".svelte")) {
        return nextLoad(url, context);
      }
      const filename = fileURLToPath(url);
      const state = states[Number(new URL(url).searchParams.get("state") ?? "0")];
      const { js } = compile(startedWith(readFileSync(filename, "utf8"), state), { filename, generate: "server", dev: false });
      return { format: "module", source: js.code, shortCircuit: true };
    },
  });
}

export function sharedModule<T>(path: string): Promise<T> {
  hookComponents();
  return import(new URL(`../../src/${path}.ts`, import.meta.url).href) as Promise<T>;
}

export async function renderComponent(path: string, props: Record<string, unknown>, state: Record<string, unknown> = {}): Promise<string> {
  hookComponents();
  const known = Object.keys(state).length === 0 ? "" : `?state=${states.push(state) - 1}`;
  const [{ render }, component] = (await Promise.all([
    import(server),
    import(new URL(`../../src/components/${path}.svelte${known}`, import.meta.url).href),
  ])) as [{ render: (component: unknown, options: { props: Record<string, unknown> }) => Rendered }, { default: unknown }];
  return render(component.default, { props }).body;
}
