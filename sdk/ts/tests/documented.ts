import { sdkExample } from "../../../apps/desktop/ui/src/lib/devDocs.ts";
import * as sdk from "../src/index.ts";

const AsyncFunction = Object.getPrototypeOf(async () => undefined).constructor as new (...args: string[]) => (...values: unknown[]) => Promise<unknown>;
const SDK_NAMES = Object.keys(sdk).filter((name) => /^[A-Za-z_$][\w$]*$/.test(name));

export async function runExample(id: string, context: Record<string, unknown>): Promise<string[]> {
  const code = sdkExample(id, "ts");
  const run = new AsyncFunction("context", "sdk", `const { ${Object.keys(context).join(", ")} } = context;\nconst { ${SDK_NAMES.join(", ")} } = sdk;\n${code}`);
  const logged: string[] = [];
  const original = console.log;
  console.log = (...values: unknown[]) => {
    logged.push(values.map((value) => String(value)).join(" "));
  };
  try {
    await run(context, sdk);
  } finally {
    console.log = original;
  }
  return logged;
}
