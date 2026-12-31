import assert from "node:assert/strict";
import test from "node:test";
import * as sdk from "../src/index.ts";
import { Permissions } from "../src/index.ts";
import { runExample } from "./documented.ts";
import { Harness } from "./harness.ts";
import type { Json } from "./harness.ts";

const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGP4z8AARAwQCgAf7gP9i18U1AAAAABJRU5ErkJggg==", "base64");

test("J67a: the documented layout against rcord-server", { timeout: 300_000 }, async () => {
  const harness = new Harness("j67a-sdk", false);
  let bot: sdk.RcordBot | null = null;
  try {
    await harness.start();
    const owner = await harness.register("sdk5chef");
    const home = await harness.guild(owner, "SDK 0.5");
    const app = await harness.application(owner, home.id, "Cantine", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES);
    bot = new sdk.RcordBot({ token: app.token, baseUrl: harness.base, logger: sdk.silentLogger });
    await bot.start();
    const files = {
      pizza: new sdk.AttachmentBuilder(PNG, { name: "pizza.png" }),
      dessert: new sdk.AttachmentBuilder(PNG, { name: "dessert.png" }),
      recipe: new sdk.AttachmentBuilder(new TextEncoder().encode("Farine, eau, sel."), { name: "recette.txt" }),
    };
    await runExample("layout", { bot, channelId: home.text, ...files });
    const [sent] = (await harness.ok("GET", `/channels/${home.text}/messages`, owner.auth)) as Json[];
    assert.ok(sent !== undefined);
    assert.equal(sent.flags, sdk.MessageFlags.IS_COMPONENTS_V2);
    assert.equal(sent.app.layout[0].type, "container");
    assert.match(sent.content, /Menu du soir/);
    assert.deepEqual(sent.attachments.map((file: Json) => [file.filename, file.spoiler === true]), [["pizza.png", false], ["dessert.png", true], ["recette.txt", false]]);
    await harness.interact(owner, { type: "component", channel_id: home.text, message_id: sent.id, custom_id: "menu:part", values: [] });
    const changed = await owner.watcher.seek("MESSAGE_UPDATE", (data) => data.id === sent.id);
    assert.equal(changed.content, `Part réservée par **${owner.name}**.`);
    const after = (await harness.ok("GET", `/channels/${home.text}/messages`, owner.auth)) as Json[];
    assert.deepEqual([after[0]?.flags, after[0]?.attachments ?? []], [sdk.MessageFlags.IS_COMPONENTS_V2, []]);
    await assert.rejects(bot.editMessage(home.text, sent.id, "du texte"), (error) => error instanceof sdk.RcordApiError && error.code === sdk.ErrorCodes.LAYOUT_LOCKED);
    await assert.rejects(bot.sendMessage(home.text, { components: [new sdk.FileBuilder("attachment://absent.txt")] }), (error) => error instanceof sdk.RcordApiError && error.code === sdk.ErrorCodes.LAYOUT_MEDIA_REFUSED);
  } catch (error) {
    console.error(harness.output.join(""));
    throw error;
  } finally {
    bot?.stop();
    await harness.stop();
  }
});
