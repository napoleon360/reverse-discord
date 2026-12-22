import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { fileURLToPath } from "node:url";
import { compile } from "svelte/compiler";

type Rendered = { body: string };

const server = import.meta.resolve("svelte/server");
let ready = false;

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
      const { js } = compile(readFileSync(filename, "utf8"), { filename, generate: "server", dev: false });
      return { format: "module", source: js.code, shortCircuit: true };
    },
  });
}

export async function renderComponent(path: string, props: Record<string, unknown>): Promise<string> {
  hookComponents();
  const [{ render }, component] = (await Promise.all([
    import(server),
    import(new URL(`../../src/components/${path}.svelte`, import.meta.url).href),
  ])) as [{ render: (component: unknown, options: { props: Record<string, unknown> }) => Rendered }, { default: unknown }];
  return render(component.default, { props }).body;
}
