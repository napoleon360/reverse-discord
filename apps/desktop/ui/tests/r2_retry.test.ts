import assert from "node:assert/strict";
import { test } from "node:test";
import { again, at } from "../src/lib/loadTurns.ts";
import { sourceFiles } from "./support/secretSweep.ts";

const SCREENS = ["App.svelte", "components/GlobalLayers.svelte", "components/AppModals.svelte"];

test("a screen that could not be loaded offers to try again, and the try is the one of that screen", () => {
  let told = 0;
  for (const { file, source } of sourceFiles(".svelte").filter((entry) => SCREENS.includes(entry.file))) {
    const lines = source.split("\n");
    lines.forEach((line, index) => {
      const shown = /\{@render (?:loadFailure|failure)\((.*)\)\}$/.exec(line.trim());
      if (shown === null || /window\.location\.reload|\$menuFailure/.test(shown[1])) {
        return;
      }
      told += 1;
      const name = /again\(turns, "(\w+)"\)$/.exec(shown[1])?.[1];
      assert.ok(name !== undefined, `${file}:${index + 1} closes without a second try`);
      const asked = lines.slice(0, index).findLast((entry) => entry.includes("{#await"));
      assert.ok(asked?.includes(`at(turns.${name},`), `${file}:${index + 1} asks for another screen again`);
    });
  }
  assert.equal(told, 34);
});

test("trying again asks for the file once more, for this screen only", async () => {
  const turns: Record<string, number> = {};
  again(turns, "Inbox")();
  again(turns, "Inbox")();
  assert.deepEqual(turns, { Inbox: 2 });
  let asked = 0;
  assert.equal(await at(turns.Inbox, async () => (asked += 1)), 1);
});
