import assert from "node:assert/strict";
import { before, mock, test } from "node:test";
import type { Automation } from "../src/lib/automationRules.ts";
import { draftOf as automationDraft } from "../src/lib/automationRules.ts";
import type { AutomodRule } from "../src/lib/automodRules.ts";
import { draftOf as ruleDraft, ruleBody } from "../src/lib/automodRules.ts";
import { UNSEEN_ROOM, unseenChoice, usesUnseenRoom } from "../src/lib/unseenRoom.ts";
import { installPage } from "./support/dom.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

const words = (html: string): string => html.replace(/<!--.*?-->/gs, "").replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();
const UNSEEN = /salon hors de votre vue/i;

const watch: Automation = {
  id: "9",
  guild_id: "10",
  name: "Guet",
  enabled: true,
  trigger: { type: "keyword_match", channel_id: UNSEEN_ROOM, keywords: ["vote"] },
  actions: [{ type: "send_message", content: "noté" }],
  cooldown_secs: 10,
  created_at: 1,
};

const rule: AutomodRule = {
  id: "7",
  guild_id: "10",
  name: "Mots",
  enabled: true,
  trigger_type: "keyword",
  trigger_metadata: { keywords: ["interdit"] },
  actions: [{ type: "block_message" }, { type: "send_alert", channel_id: UNSEEN_ROOM }],
  exempt_role_ids: [],
  exempt_channel_ids: ["20", UNSEEN_ROOM],
  updated_at: 1,
};

before(() => {
  installPage();
  mock.timers.enable({ apis: ["setInterval"] });
});

test("a feed says that its room is out of sight instead of calling it deleted", async () => {
  const feed = {
    id: "1",
    guild_id: "10",
    channel_id: UNSEEN_ROOM,
    kind: "rss",
    source_url: "https://feeds.example.test/a.xml",
    normalized_url: "https://feeds.example.test/a.xml",
    title: "Journal",
    error_count: 0,
    disabled: false,
    created_at: 1,
  };
  const shown = words(await renderComponent("guild/FeedIntegrations", { guildId: "10" }, { feeds: [feed, { ...feed, id: "2", channel_id: "77" }] }));
  assert.match(shown, /RSS\/Atom · Salon hors de votre vue ·/);
  assert.match(shown, /RSS\/Atom · #salon supprimé ·/);
});

test("an automation of a room out of sight shows only what its editor may change", async () => {
  assert.equal(usesUnseenRoom(watch), true);
  assert.equal(usesUnseenRoom({ trigger: { type: "member_join" }, actions: [{ type: "send_message", channel_id: UNSEEN_ROOM, content: "x" }] }), true);
  assert.equal(usesUnseenRoom({ trigger: { type: "member_join" }, actions: [{ type: "send_message", channel_id: "20", content: "x" }] }), false);
  const editor = async (held: boolean): Promise<string> =>
    renderComponent("guild/GuildAutomations", { guildId: "10" }, { automations: [watch], draft: automationDraft(watch), editing: watch.id, held });
  const kept = await editor(true);
  assert.match(words(kept), /dans #salon hors de votre vue/);
  assert.match(kept, /data-testid="automation-unseen"/);
  assert.match(kept, /data-testid="automation-name"/);
  assert.match(kept, /data-testid="automation-cooldown"/);
  assert.doesNotMatch(kept, /automation-keyword-channel|automation-add-action|automation-action-/);
  const free = await editor(false);
  assert.doesNotMatch(free, /data-testid="automation-unseen"/);
  assert.match(free, /automation-add-action/);
});

test("a rule sends back the rooms out of sight as they came", async () => {
  const draft = ruleDraft(rule);
  const body = ruleBody(draft);
  assert.deepEqual(body.actions, rule.actions);
  assert.deepEqual(body.exempt_channel_ids, rule.exempt_channel_ids);
  assert.deepEqual(unseenChoice(UNSEEN_ROOM).map((choice) => choice.label), ["Salon hors de votre vue"]);
  assert.deepEqual([unseenChoice("20"), unseenChoice(null)], [[], []]);

  const fixed = await renderComponent("guild/GuildAutoMod", { guildId: "10" }, { rules: [rule], draft, editing: rule.id });
  assert.match(words(fixed), UNSEEN);
  assert.match(fixed, /data-testid="automod-unseen-exempt"/);
  const seen = await renderComponent("guild/GuildAutoMod", { guildId: "10" }, { rules: [rule], draft: { ...draft, alertChannel: null, exemptChannels: ["20"] }, editing: rule.id });
  assert.doesNotMatch(words(seen), UNSEEN);
  assert.doesNotMatch(seen, /automod-unseen-exempt/);
});

test("an ai rule keeps the rooms out of sight and says so", async () => {
  const lib = await sharedModule<typeof import("../src/lib/automodAi.ts")>("lib/automodAi");
  const asked: AutomodRule = {
    ...rule,
    trigger_type: "ai_policy",
    trigger_metadata: { policy: "Pas d'arnaque", min_confidence: 80 },
    actions: [{ type: "send_alert", channel_id: UNSEEN_ROOM }],
  };
  const draft = lib.aiDraftOf(asked);
  const body = lib.aiRuleBody(draft);
  assert.deepEqual(body.actions, asked.actions);
  assert.deepEqual(body.exempt_channel_ids, asked.exempt_channel_ids);
  const shown = await renderComponent("guild/AutoModAi", { guildId: "10" }, { draft });
  assert.match(words(shown), UNSEEN);
  assert.match(shown, /data-testid="automod-ai-unseen-exempt"/);
});
