import { Session } from "node:inspector";
import type { Profiler } from "node:inspector";

type Native = (...args: never[]) => unknown;

type Owner = Record<string, Native>;

const TEXT_SCANS = ["indexOf", "includes", "split", "replace", "trim"] as const;

const UNBOUNDED = /[*+]|\{\d+,\}/;

const COPIED_SLICE = 12;

export type WorkMeter<Module> = { module: Module; steps: (run: (module: Module) => void) => number; close: () => void };

function reach(pattern: RegExp): number {
  let bound = pattern.source.length;
  for (const [, most] of pattern.source.matchAll(/\{\d+,(\d+)\}/g)) {
    bound += Number(most);
  }
  return bound;
}

function countNatives(run: () => void): number {
  const text = String.prototype as unknown as Owner;
  const expression = RegExp.prototype as unknown as Owner;
  const kept: [Owner, string, Native][] = [];
  let work = 0;
  const wrap = (owner: Owner, name: string, make: (original: Native) => (...args: never[]) => unknown): void => {
    const original = owner[name];
    kept.push([owner, name, original]);
    owner[name] = make(original);
  };
  for (const name of TEXT_SCANS) {
    wrap(text, name, (original) =>
      function scan(this: string, ...args: never[]): unknown {
        const outcome = Reflect.apply(original, this, args);
        const from = typeof args[1] === "number" ? args[1] : 0;
        const end = name === "indexOf" && typeof outcome === "number" && outcome >= 0 ? outcome : this.length;
        work += 1 + Math.max(0, end - from);
        return outcome;
      },
    );
  }
  wrap(text, "slice", (original) =>
    function slice(this: string, ...args: never[]): unknown {
      const outcome = Reflect.apply(original, this, args) as string;
      work += 1 + Math.min(outcome.length, COPIED_SLICE);
      return outcome;
    },
  );
  wrap(expression, "exec", (original) =>
    function exec(this: RegExp, ...args: never[]): unknown {
      const from = this.sticky || this.global ? this.lastIndex : 0;
      const rest = String(args[0]).length - from;
      const outcome = Reflect.apply(original, this, args) as RegExpExecArray | null;
      if (outcome !== null) {
        work += 1 + outcome.index + outcome[0].length - from;
      } else {
        work += 1 + (this.sticky && !UNBOUNDED.test(this.source) ? Math.min(rest, reach(this)) : rest);
      }
      return outcome;
    },
  );
  const address = globalThis.URL;
  globalThis.URL = new Proxy(address, {
    construct(target, args: [string | URL, (string | URL)?], self) {
      work += 1 + String(args[0]).length;
      return Reflect.construct(target, args, self) as URL;
    },
  });
  try {
    run();
  } finally {
    globalThis.URL = address;
    for (const [owner, name, original] of kept.reverse()) {
      owner[name] = original;
    }
  }
  return work;
}

export async function meterOf<Module>(address: URL): Promise<WorkMeter<Module>> {
  const session = new Session();
  session.connect();
  const post = <Result>(method: string, params?: object): Result => {
    let answer: Result | undefined;
    let refused: Error | null = null;
    session.post(method, params, (failure, result) => {
      refused = failure;
      answer = result as Result;
    });
    if (refused !== null || answer === undefined) {
      throw refused ?? new Error(`${method} did not answer`);
    }
    return answer;
  };
  post("Profiler.enable");
  post("Profiler.startPreciseCoverage", { callCount: true, detailed: true });
  const own = new URL(address);
  own.searchParams.set("work", "1");
  const module = (await import(own.href)) as Module;
  const taken = (): Profiler.ScriptCoverage | undefined =>
    post<Profiler.TakePreciseCoverageReturnType>("Profiler.takePreciseCoverage").result.find((entry) => entry.url === own.href);
  return {
    module,
    steps(run) {
      taken();
      const native = countNatives(() => run(module));
      const script = taken();
      if (script === undefined) {
        throw new Error(`no step of ${own.pathname} was counted`);
      }
      return script.functions.flatMap((entry) => entry.ranges).reduce((total, range) => total + range.count, native);
    },
    close() {
      post("Profiler.stopPreciseCoverage");
      post("Profiler.disable");
      session.disconnect();
    },
  };
}
