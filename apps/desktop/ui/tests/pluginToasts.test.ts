import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { documentOf, parseMarkup } from "./support/markup.ts";
import { settle } from "./support/modTab.ts";
import { onDevice } from "./support/pluginPage.ts";

const CLOCK = "test.horloge";

test("a plugin shows no notification over a secret field nor over a labelled screen, whichever of the two is shown", async () => {
  await onDevice(
    [CLOCK],
    async (device) => {
      const page = await device.newTab().visit({ navigation: "navigate" });
      const frame = page.frame(CLOCK);
      frame.say('m{"ready":1}');
      await settle();
      const screens: ReadonlyArray<readonly [html: string, told: boolean]> = [
        ['<p>Salon</p><input type="text">', true],
        ['<input type="password">', false],
        ['<input type="text" autocomplete="current-password">', false],
        ['<label>Code <input autocomplete="one-time-code"></label>', false],
        ['<div hidden=""><input type="password"></div>', true],
        ['<div data-rcord-protected="bot-token"><code>jeton</code></div>', false],
        ['<div data-rcord-protected="market-trial">Essai</div>', false],
        ['<div hidden=""><div data-rcord-protected="bot-token"></div></div>', true],
      ];
      for (const [index, [html, told]] of screens.entries()) {
        Object.assign(page.page.document, documentOf(parseMarkup(html)));
        const before = page.shown.length;
        const heard = page.answers(CLOCK).length;
        frame.say(`m{"id":${index + 1},"method":"notify.toast","params":{"text":"Rappel ${index + 1}"}}`);
        await settle();
        assert.deepEqual(page.shown.slice(before).map((toast) => toast.body), told ? [`Rappel ${index + 1}`] : [], html);
        assert.deepEqual(page.answers(CLOCK).slice(heard), [{ type: "response", id: index + 1, ok: true, result: null }], "the plugin learns nothing of the screen shown");
        mock.timers.tick(20_000);
      }
    },
    "chrome",
    ["notifications:toast"],
  );
});
