import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { before, test } from "node:test";
import type { AutomodAlert } from "../src/lib/api.ts";
import type { AutomodRule } from "../src/lib/automodRules.ts";
import { FIXED_TRIGGERS, TRIGGER_LABELS } from "../src/lib/automodRules.ts";
import { failureNotice } from "../src/lib/failureNotice.ts";
import { installPage } from "./support/dom.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

type Lib = typeof import("../src/lib/automodAi.ts");
type Call = { method: string; path: string; body: unknown };

let lib: Lib;
const calls: Call[] = [];
let reply: { status: number; body: unknown } = { status: 200, body: {} };

const source = (file: string): string => readFileSync(new URL(`../src/${file}`, import.meta.url), "utf8").replaceAll("\r\n", "\n");
const words = (html: string): string => html.replace(/<!--.*?-->/gs, "").replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();

const rule: AutomodRule = {
  id: "7",
  guild_id: "10",
  name: "Arnaques",
  enabled: true,
  trigger_type: "ai_policy",
  trigger_metadata: { policy: "Repérer les arnaques.", min_confidence: 90, fallback: "allow", adult_channels: false },
  actions: [{ type: "delete_message" }, { type: "send_alert", channel_id: "30" }, { type: "timeout", duration_secs: 600 }],
  exempt_role_ids: ["40"],
  exempt_channel_ids: [],
  updated_at: 12,
};

const alert: AutomodAlert = {
  rule_id: "7",
  rule_name: "Arnaques",
  trigger_type: "ai_policy",
  channel_id: "20",
  blocked: false,
  confidence: 93,
  reason: "Promesse de gain facile",
  message_id: "55",
};

before(async () => {
  installPage();
  const define = (name: string, value: unknown): void => void Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  define("navigator", { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" });
  define("matchMedia", () => ({ matches: false, addEventListener: () => undefined, removeEventListener: () => undefined }));
  define("fetch", async (url: string, init: { method?: string; body?: string } = {}) => {
    calls.push({ method: init.method ?? "GET", path: new URL(url).pathname, body: init.body === undefined ? null : JSON.parse(init.body) });
    return new Response(JSON.stringify(reply.body), { status: reply.status, headers: { "content-type": "application/json" } });
  });
  lib = await sharedModule<Lib>("lib/automodAi");
});

test("a policy is written on its own screen and never among the fixed rules", () => {
  assert.equal("ai_policy" in TRIGGER_LABELS, true);
  assert.equal(FIXED_TRIGGERS.includes("ai_policy"), false);
  assert.equal(FIXED_TRIGGERS.length, Object.keys(TRIGGER_LABELS).length - 1);
  assert.match(source("components/guild/GuildAutoMod.svelte"), /filter\(\(rule\) => rule\.trigger_type !== "ai_policy"\)/);
});

test("a new rule only warns the team, is created off and says so", async () => {
  const draft = lib.newAiDraft();
  assert.equal(draft.action, "alert");
  assert.equal(lib.aiDraftIssue(draft), "Donnez un nom à la règle.");
  draft.name = "Arnaques";
  assert.equal(lib.aiDraftIssue(draft), "Écrivez ce que l'IA doit repérer.");
  draft.policy = "é".repeat(lib.POLICY_MAX + 1);
  assert.match(lib.aiDraftIssue(draft) ?? "", /400 caractères/);
  draft.policy = "🙂".repeat(lib.POLICY_MAX);
  assert.match(lib.aiDraftIssue(draft) ?? "", /salon où l'équipe est prévenue/);
  draft.alertChannel = "30";
  assert.equal(lib.aiDraftIssue(draft), null);
  calls.length = 0;
  reply = { status: 200, body: { ...rule, enabled: false } };
  assert.ok((await lib.createAiRule("10", draft)).ok);
  const sent = calls[0].body as { enabled: boolean; trigger_type: string; actions: unknown };
  assert.deepEqual([sent.enabled, sent.trigger_type], [false, "ai_policy"]);
  assert.deepEqual(sent.actions, [{ type: "send_alert", channel_id: "30" }]);
  for (const model of lib.POLICY_MODELS) {
    assert.ok(lib.letters(model.policy) <= lib.POLICY_MAX, model.name);
  }
});

test("a rule comes back from its editor as it went in", () => {
  const body = lib.aiRuleBody(lib.aiDraftOf(rule));
  assert.deepEqual(body, {
    name: rule.name,
    trigger_metadata: rule.trigger_metadata,
    actions: rule.actions,
    exempt_role_ids: ["40"],
    exempt_channel_ids: [],
  });
  const held = lib.aiDraftOf({ ...rule, actions: [{ type: "block_message" }], trigger_metadata: { ...rule.trigger_metadata, fallback: "hold" } });
  assert.deepEqual([held.action, held.holdWithoutAnswer], ["hold", true]);
  assert.equal((lib.aiRuleBody({ ...held, action: "delete" }).trigger_metadata as { fallback: string }).fallback, "allow");
  assert.equal(lib.aiSummary(rule), "Supprimer le message et prévenir l'équipe · exclusion de 10 minutes · dès 90 % de certitude");
});

test("a change names the version it was read from and keeps the refusal of the server", async () => {
  calls.length = 0;
  reply = { status: 403, body: { code: 40189, message: "outside" } };
  const refused = await lib.changeAiRule("10", rule, { enabled: true });
  assert.deepEqual(calls[0], { method: "PATCH", path: "/api/v1/guilds/10/automod/rules/7", body: { enabled: true, updated_at: 12 } });
  assert.ok(!refused.ok);
  assert.equal(refused.code, lib.EXTERNAL_NEEDED);
  assert.match(refused.error, /service extérieur/);
  reply = { status: 403, body: { code: 40183, message: "changed" } };
  const stale = await lib.changeAiRule("10", rule, { name: "x" });
  assert.ok(!stale.ok && stale.code === lib.RULE_CHANGED);
  assert.match(stale.error, /Ce que vous avez écrit est gardé/);
});

test("where the messages go is said in words, and never guessed", () => {
  assert.match(lib.placeLine("external"), /quittent cette instance/);
  assert.match(lib.placeLine("unverified"), /ne sait pas où/);
  for (const place of ["machine", "network"] as const) {
    assert.match(lib.placeLine(place), /pas ce que cette machine fait ensuite des textes/, "a relay behind a private address is never ruled out");
  }
  assert.equal(lib.gateLine("open"), null);
  assert.match(lib.gateLine("not_allowed") ?? "", /éteint par défaut/);
  assert.match(lib.gateLine("awaiting_admin") ?? "", /Aucun message n'est lu/);
});

test("the figures of a rule say what the AI did not answer", () => {
  const quiet = { rule_id: "7", awaiting_team: false, read: 1, matched: 0, silences: { slow: 0, absent: 0, busy: 0, invalid: 0 }, waits: 0, false_positives: 0 };
  assert.equal(lib.stateLine(quiet), "1 message lu · 0 signalé");
  assert.equal(
    lib.stateLine({
      ...quiet,
      read: 12,
      matched: 2,
      silences: { slow: 1, absent: 2, busy: 0, invalid: 0 },
      last_silence: "absent",
      wait_p95_ms: 1_240,
      waits: 12,
      false_positives: 1,
    }),
    "12 messages lus · 2 signalés · 3 sans réponse (le moteur d'IA est injoignable) · attente avant publication : 1,2 s au plus pour 95 % des messages · 1 faux positif noté",
  );
});

test("a trial says whether the rule would act", () => {
  const tried = { matched: true, triggers: true, confidence: 93, min_confidence: 85, reason: "x", duration_ms: 420 };
  assert.match(lib.testLine(tried), /^La règle agirait \(certitude : 93 %, réponse en 0,4 s\)/);
  assert.match(lib.testLine({ ...tried, triggers: false, confidence: 80 }), /sous votre seuil de 85 %/);
  assert.match(lib.testLine({ ...tried, matched: false, triggers: false, confidence: 2 }), /^Rien à signaler/);
  assert.match(lib.testLine({ ...tried, silence: "slow" }), /^Pas de verdict/);
});

test("any member reads which rooms an AI reads, where it is, and a failure is never read as a no", async () => {
  const name = (id: string): string | null => ({ "20": lib.roomLabel({ name: "général", kind: "text" }), "21": lib.roomLabel({ name: "Salon vocal", kind: "voice" }) })[id] ?? null;
  assert.deepEqual(lib.noticeText({ automod_channel_ids: [], summaries: false }, name), []);
  const told = lib.noticeText({ place: "external", automod_channel_ids: ["20", "21", "22"], summaries: true }, name).join(" ");
  assert.match(told, /3 salons que vous voyez : # général, Salon vocal et 1 autre\./);
  assert.match(told, /résumer par une IA/);
  assert.match(told, /service extérieur/);
  assert.match(told, /Ni la modération ni les résumés ne lisent vos messages privés, de groupe ou secrets/);
  reply = { status: 500, body: { code: 50000, message: "no" } };
  assert.equal((await lib.readAiNotice("10")).ok, false);
  assert.match(source("components/guild/AiNotice.svelte"), /known\.notice === null\}\s*<p[^>]*>\{NOTICE_UNKNOWN\}/);
});

test("a pause is told the same way to the administrator, the team and the members", () => {
  const waiting = lib.noticeText({ place: "external", ai_pause: "awaiting_admin", automod_channel_ids: [], summaries: false }, () => null).join(" ");
  assert.match(waiting, /tout est en pause/);
  assert.match(waiting, /l'administrateur de l'instance ne l'a pas encore accepté/);
  assert.match(waiting, /Rien ne lui est envoyé/);
  const silent = lib.noticeText({ place: "unverified", ai_pause: "unverified", automod_channel_ids: ["20"], summaries: false }, () => "# général").join(" ");
  assert.match(silent, /le moteur d'IA ne répond pas/i);
  assert.match(silent, /rien ne lui est envoyé\./);
  const screen = source("components/admin/InstanceAiSettings.svelte");
  assert.match(screen, /data-testid="instance-ai-pause"/);
  assert.match(screen, /Les réponses de \/ask, les résumés par l'IA \(\/recap et sujets des salons\) et l'AutoMod par l'IA attendent votre accord/);
  assert.doesNotMatch(screen, /continuent|échouent/);
  const team = source("components/GuildSummaries.svelte");
  assert.match(team, /\{#if pause !== null\}/);
  assert.match(team, /PAUSE_NOTES\[pause\]/);
  const topics = source("components/TopicsPanel.svelte");
  assert.match(topics, /PAUSE_NOTES\[loaded\.ai_pause\]/);
  assert.match(topics, /Les sujets déjà écrits restent lisibles/);
  assert.match(source("components/guild/AutoModAi.svelte"), /une personne peut y arriver exprès/);
});

test("an alert keeps its card when it arrives live, and when it is reviewed", () => {
  const store = source("lib/store.ts");
  const live = store.slice(store.indexOf("function readMessage("), store.indexOf("function chatExtras("));
  const changed = store.slice(store.indexOf("function applyMessageUpdate("));
  for (const read of [live, changed.slice(0, changed.indexOf("\n}\n"))]) {
    assert.match(read, /automod: \(record\(payload\.automod\) as Message\["automod"\] \| null\) \?\? /);
  }
});

test("the warnings are shown before their screens are loaded, and when they cannot be", () => {
  assert.match(source("components/GuildSettings.svelte"), /import\("\.\/guild\/AiNotice\.svelte"\)\}\s*<p[^>]*>\{AI_READS\}<\/p>\s*\{:then loaded\}/);
  assert.match(source("components/guild/GuildSafety.svelte"), /import\("\.\/AutoModAi\.svelte"\)\}\s*<p[^>]*>Chargement… Une règle active fait lire à une IA/);
  assert.match(source("components/AdminPanel.svelte"), /import\("\.\/admin\/InstanceAiSettings\.svelte"\)\}\s*<p[^>]*>Chargement… Tout ce que lit l'IA part/);
  assert.match(source("components/GuildSettings.svelte"), /Impossible de savoir hors ligne si une IA lit des messages/);
});

test("an alert shows the reason of the AI as plain text, and only to whoever sees the message", async () => {
  const shown = await renderComponent("AutomodAlertCard", { alert, content: "Gagnez <b>vite</b>", authorName: "Léa", place: { channelId: "30", messageId: "60" }, reviews: true, onopen: () => undefined });
  assert.match(words(shown), /a signalé un message de Léa/);
  assert.match(words(shown), /certitude de l'IA : 93 %/);
  assert.match(words(shown), /Raison donnée par l'IA : « Promesse de gain facile »/);
  assert.match(shown, /automod-alert-review/);
  assert.match(shown, /automod-alert-open/);
  const veiled = await renderComponent("AutomodAlertCard", { alert, content: "secret", authorName: "Léa", veiled: true });
  assert.doesNotMatch(veiled, /Promesse/);
  assert.doesNotMatch(veiled, /automod-alert-review/);
  const marked = await renderComponent("AutomodAlertCard", { alert: { ...alert, deleted: true, message_id: undefined, reason: "<img src=x>", false_positive: true }, content: "x", authorName: "Léa", reviews: false });
  assert.match(words(marked), /a supprimé un message/);
  assert.match(marked, /&lt;img src=x/);
  assert.match(words(marked), /Faux positif/);
  assert.doesNotMatch(marked, /automod-alert-open/);
  const fixed = await renderComponent("AutomodAlertCard", { alert: { ...alert, trigger_type: "keyword", matched: "x", confidence: undefined, reason: undefined }, content: "x", authorName: "Léa", reviews: true, place: { channelId: "30", messageId: "60" } });
  assert.doesNotMatch(fixed, /automod-alert-review/);
});

test("a message cut while the AI reads it is looked for before it is sent again", async () => {
  const outbox = await sharedModule<typeof import("../src/lib/outbox.ts")>("lib/outbox");
  const item = { key: "a", uncertain: true, createdAt: 10_000 } as never;
  assert.equal(outbox.settlesIn(item, 10_000), 4_000);
  assert.equal(outbox.settlesIn(item, 13_500), 500);
  assert.equal(outbox.settlesIn(item, 60_000), 0);
  assert.equal(outbox.settlesIn(item, 1_000), 4_000, "a clock that went back never holds it longer");
  assert.equal(outbox.settlesIn({ ...(item as object), triedAt: 12_000 } as never, 13_000), 3_000);
  assert.equal(outbox.settlesIn({ ...(item as object), uncertain: false } as never, 10_000), 0);
  const store = source("lib/store.ts");
  assert.match(store, /if \(item\.uncertain\) \{\s*await new Promise\(\(done\) => setTimeout\(done, settlesIn\(item, Date\.now\(\)\)\)\);\s*const found = \(await api\.listMessages/);
  assert.match(store, /status: "sending", error: null, triedAt: Date\.now\(\)/);
});

test("a message held back says why and keeps the text", () => {
  const notice = failureNotice({ status: 403, code: 40191, message: "", retryAfter: null, place: "channel", blockedByMe: false, peerName: null, maxFileLabel: null, now: 0 });
  assert.equal(notice.title, "Message non publié");
  assert.match(notice.body, /Votre texte n'est pas perdu/);
});
