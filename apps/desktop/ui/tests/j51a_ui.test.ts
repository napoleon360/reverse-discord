import assert from "node:assert/strict";
import test from "node:test";
import type { EntitySelectComponent, RichEmbed, SelectComponent } from "../src/lib/appTypes.ts";
import { channelChoices, embedMentionIds, embedTexts, selectDefaults } from "../src/lib/botKit.ts";
import { PLAIN_CONTEXT, parseMessage } from "../src/lib/markdown.ts";

test("embed texts gather the title, description and every field in order", () => {
  const embed: RichEmbed = {
    title: "Cas n° 4",
    description: "Avertissement de <@11>",
    fields: [
      { name: "Modérateur", value: "<@12>", inline: true },
      { name: "Rôle", value: "<@&30> et <@!13>" },
    ],
    footer: { text: "<@99> n'est pas lu" },
  };
  assert.deepEqual(embedTexts(embed), ["Cas n° 4", "Avertissement de <@11>", "Modérateur", "<@12>", "Rôle", "<@&30> et <@!13>"]);
  assert.deepEqual(embedTexts({}), []);
  assert.deepEqual(embedMentionIds(embedTexts(embed)), { users: ["11", "12", "13"], roles: ["30"] });
  assert.deepEqual(embedMentionIds(["<@11> <@11> <@&30> <@&30>"]), { users: ["11"], roles: ["30"] });
});

test("embed markdown turns mentions into labels and never leaks the raw tokens", () => {
  const context = {
    ...PLAIN_CONTEXT,
    users: new Map([["11", { label: "Alice", color: null }]]),
    roles: new Map([["30", { label: "Modération", color: "#e11d48" }]]),
    channels: new Map([["40", "journal"]]),
  };
  const parsed = parseMessage("**Membre** <@11> · <@&30> dans <#40>", context);
  const flat = JSON.stringify(parsed.blocks);
  assert.ok(!flat.includes("<@11>") && !flat.includes("<@&30>") && !flat.includes("<#40>"));
  assert.ok(flat.includes('"label":"Alice"') && flat.includes('"label":"Modération"') && flat.includes('"name":"journal"'));
  assert.ok(flat.includes('"kind":"bold"'));
  assert.equal(parsed.mentionsSelf, false);
});

test("select defaults honour the default flags and default_values within max_values", () => {
  const menu: SelectComponent = {
    type: "select",
    custom_id: "categorie",
    options: [
      { label: "Journal", value: "logs", emoji: "📋" },
      { label: "Langue", value: "langue", default: true },
    ],
  };
  assert.deepEqual(selectDefaults(menu), ["langue"]);
  assert.deepEqual(selectDefaults({ ...menu, options: menu.options.map((option) => ({ ...option, default: false })) }), []);
  const wide: SelectComponent = {
    ...menu,
    max_values: 1,
    options: [
      { label: "A", value: "a", default: true },
      { label: "B", value: "b", default: true },
    ],
  };
  assert.deepEqual(selectDefaults(wide), ["a"]);
  const roles: EntitySelectComponent = { type: "role_select", custom_id: "roles", max_values: 2, default_values: ["5", "6", "5"] };
  assert.deepEqual(selectDefaults(roles), ["5", "6"]);
  assert.deepEqual(selectDefaults({ type: "user_select", custom_id: "who" }), []);
});

test("channel menus keep only the requested channel types and hide categories otherwise", () => {
  const channels = [
    { id: "1", name: "général", kind: "text" as const },
    { id: "2", name: "Vocal", kind: "voice" as const },
    { id: "3", name: "Salons", kind: "category" as const },
    { id: "4", name: "annonces", kind: "forum" as const },
  ];
  const any: EntitySelectComponent = { type: "channel_select", custom_id: "c" };
  assert.deepEqual(channelChoices(channels, any).map((channel) => channel.id), ["1", "2", "4"]);
  assert.deepEqual(channelChoices(channels, { ...any, channel_types: ["text"] }).map((channel) => channel.id), ["1"]);
  assert.deepEqual(channelChoices(channels, { ...any, channel_types: ["category", "voice"] }).map((channel) => channel.id), ["2", "3"]);
});
