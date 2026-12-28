import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { before, test } from "node:test";
import { guildGroups } from "../src/lib/settingsTree.ts";
import { installPage } from "./support/dom.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

type Lib = typeof import("../src/lib/insights.ts");
type Call = { method: string; path: string; query: URLSearchParams; body: unknown };

let lib: Lib;
const calls: Call[] = [];
let reply: { status: number; body: unknown } = { status: 200, body: {} };

const source = (file: string): string => readFileSync(new URL(`../src/${file}`, import.meta.url), "utf8");
const words = (html: string): string => html.replace(/<!--.*?-->/gs, "").replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();
const NOTHING = { manage: false, ban: false, kick: false, audit: false, moderate: false, webhooks: false, follows: false };

const day = (label: string, messages: number, patch: Record<string, unknown> = {}) => ({
  day: label,
  members: 10,
  arrivals: 2,
  departures: 1,
  messages,
  active_authors: null,
  voice_minutes: 90,
  voice_users: null,
  ...patch,
});

before(async () => {
  installPage();
  const define = (name: string, value: unknown): void => void Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  define("navigator", { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" });
  define("matchMedia", () => ({ matches: false, addEventListener: () => undefined, removeEventListener: () => undefined }));
  define("fetch", async (url: string, init: { method?: string; body?: string } = {}) => {
    const asked = new URL(url);
    calls.push({ method: init.method ?? "GET", path: asked.pathname, query: asked.searchParams, body: init.body === undefined ? null : JSON.parse(init.body) });
    return new Response(JSON.stringify(reply.body), { status: reply.status, headers: { "content-type": "application/json" } });
  });
  lib = await sharedModule<Lib>("lib/insights");
});

test("the statistics open for whoever manages the server or reads its journal, and for nobody else", () => {
  const opened = (grants: Partial<typeof NOTHING>): boolean =>
    guildGroups("Atelier", { ...NOTHING, ...grants }).some((group) => group.entries.some((entry) => entry.id === "insights"));
  assert.equal(opened({}), false);
  assert.equal(opened({ manage: true }), true);
  assert.equal(opened({ audit: true }), true);
  assert.equal(opened({ ban: true, kick: true, moderate: true, webhooks: true, follows: true }), false);
});

test("the clock of the reader is told with the minute it changes", () => {
  const change = Date.UTC(2026, 9, 25, 1);
  const paris = (at: number): number => (at < change ? 120 : 60);
  assert.equal(lib.readerOffsets("7d", Date.UTC(2026, 11, 28), () => 60), "60");
  assert.equal(lib.readerOffsets("90d", Date.UTC(2026, 11, 28), paris), `120,${change / 1000}:60`);
  assert.equal(lib.readerOffsets("7d", change + 60_000, paris), `120,${change / 1000}:60`);
  assert.equal(lib.readerOffsets("30d", Date.UTC(2026, 11, 28), () => -210), "-210");
});

test("a day without a measure stays a hole and never becomes a zero", () => {
  const read = { from: "2026-12-26", to: "2026-12-29", days: [day("2026-12-27", 0), day("2026-12-29", 12)] };
  assert.deepEqual(
    lib.slotsOf(read).map((slot) => [slot.day, slot.counted?.messages ?? null]),
    [["2026-12-26", null], ["2026-12-27", 0], ["2026-12-28", null], ["2026-12-29", 12]],
  );
  assert.equal(lib.perFinishedDay(read, "messages"), 0, "the day in progress is not averaged");
  assert.equal(lib.perFinishedDay({ to: "2026-12-29", days: [day("2026-12-29", 12)] }, "messages"), null);
  assert.equal(lib.slotsOf({ from: "2026-09-30", to: "2026-12-28", days: [] }).length, 90);
  assert.equal(lib.missingDays(read), 1, "the days before the count began are not missing");
  assert.equal(lib.missingDays({ ...read, to: "2026-12-30" }), 1, "a day that has just begun is not missing yet");
  assert.equal(lib.missingDays({ ...read, days: [] }), 0);
});

test("figures are written in words a person reads", () => {
  assert.equal(lib.signed(3), "+3");
  assert.equal(lib.signed(-3), "−3");
  assert.equal(lib.signed(0), "0");
  assert.equal(lib.fewer(null, 5), "moins de 5");
  assert.equal(lib.fewer(5, 5), "5");
  assert.deepEqual([null, 0, 6].map((value) => lib.people(value, 5, "auteur", "auteurs")), ["moins de 5 auteurs", "0 auteur", "6 auteurs"]);
  assert.deepEqual([null, 0, 5, 10].map((value) => lib.atLeast(value, 5)), ["moins de 5", "0", "5 ou plus", "10 ou plus"]);
  assert.deepEqual(
    [null, 0, 5].map((value) => lib.crowd(value, 5, "auteur", "auteurs")),
    ["moins de 5 auteurs", "0 auteur", "5 auteurs ou plus"],
  );
  assert.equal(lib.voiceTime(59), "59 min");
  assert.equal(lib.voiceTime(90), "1,5 h");
  assert.equal(lib.plural(1, "arrivée", "arrivées"), "1 arrivée");
  assert.equal(lib.plural(0, "arrivée", "arrivées"), "0 arrivée");
  assert.equal(lib.hourCount(0, 5), "moins de 5 messages");
  assert.equal(lib.hourCount(10, 5), "10 à 14 messages");
  assert.equal(lib.hourName(0), "Lundi, 0 h à 1 h");
  assert.equal(lib.hourName(167), "Dimanche, 23 h à 0 h");
  assert.deepEqual([0, 1, 5, 6, 12, 21, 26, 60, 101].map(lib.niceTop), [1, 1, 5, 10, 20, 25, 50, 100, 200]);
});

test("the week grid is walked with the arrows and never leaves its edges", () => {
  assert.equal(lib.cellAfter(0, "ArrowRight"), 1);
  assert.equal(lib.cellAfter(23, "ArrowRight"), 23);
  assert.equal(lib.cellAfter(24, "ArrowLeft"), 24);
  assert.equal(lib.cellAfter(5, "ArrowDown"), 29);
  assert.equal(lib.cellAfter(5, "ArrowUp"), 5);
  assert.equal(lib.cellAfter(167, "ArrowDown"), 167);
  assert.equal(lib.cellAfter(30, "Home"), 24);
  assert.equal(lib.cellAfter(30, "End"), 47);
  assert.equal(lib.cellAfter(30, "Enter"), null);
  assert.deepEqual([0, 5, 50, 100].map((value) => lib.heat(value, 100)), [0, 1, 2, 4]);
  assert.equal(lib.heat(0, 0), 0);
});

test("codes are numbered for whoever may not read them", () => {
  const invite = (vanity: boolean, code?: string) => ({ vanity, code, arrivals: 6, kept_week_percent: null });
  assert.deepEqual(lib.inviteNames([invite(false), invite(true), invite(false)]).map((entry) => [entry.name, entry.code]), [
    ["Invitation 1", null],
    ["Adresse personnalisée", null],
    ["Invitation 2", null],
  ]);
  assert.deepEqual(lib.inviteNames([invite(false, "abc")]), [{ name: "Invitation", code: "abc" }]);
});

test("a lost right closes the figures and a lost network keeps them", async () => {
  calls.length = 0;
  reply = { status: 403, body: { code: 40003, message: "no" } };
  const lost = await lib.readInsights("10", "7d");
  assert.ok(!lost.ok && lost.closed);
  assert.equal(calls[0].path, "/api/v1/guilds/10/insights");
  assert.equal(calls[0].query.get("range"), "7d");
  assert.match(calls[0].query.get("offsets") ?? "", /^-?\d+/);
  reply = { status: 500, body: { code: 50000, message: "no" } };
  const broken = await lib.readInsights("10", "7d");
  assert.ok(!broken.ok && !broken.closed);
  reply = { status: 403, body: { code: 40183, message: "changed" } };
  const known = { guild_id: "10", enabled: true, keep_days: 180, updated_at: 7 };
  const stale = await lib.saveInsights(known, true, 90);
  assert.ok(!stale.ok);
  assert.match(stale.error, /Rien n'a été changé/);
  assert.deepEqual(calls.at(-1)?.body, { enabled: true, keep_days: 90, updated_at: 7 });
});

test("any member reads that the server counts, for how long, and nothing when it does not", async () => {
  calls.length = 0;
  reply = { status: 200, body: { enabled: true, keep_days: 90 } };
  assert.equal(
    lib.noticeWords(await lib.readNotice("10")),
    "Ce serveur compte son activité : des nombres, jamais de noms. Ils sont gardés 90 jours.",
  );
  assert.equal(calls[0].path, "/api/v1/guilds/10/insights/notice");
  reply = { status: 200, body: { enabled: false } };
  assert.equal(lib.noticeWords(await lib.readNotice("10")), null);
  reply = { status: 500, body: { code: 50000, message: "no" } };
  assert.match(lib.noticeWords(await lib.readNotice("10")) ?? "", /^Impossible de savoir/, "a failure is never read as a no");
  const settings = source("components/GuildSettings.svelte");
  assert.match(settings, /\{#if openedFor !== null\}\s*\{#await import\("\.\/guild\/InsightsNotice\.svelte"\)/);
});

test("a chart says its figures to a keyboard and to a screen reader", async () => {
  const html = await renderComponent("guild/InsightsChart", {
    title: "Messages par jour",
    kind: "columns",
    testid: "chart",
    points: [
      { day: "2026-12-27", up: 4, said: "4 messages" },
      { day: "2026-12-28", up: null, said: "aucune mesure ce jour-là" },
    ],
  });
  assert.match(html, /<input type="range" min="0" max="1"/);
  assert.match(html, /aria-valuetext="lundi 28 décembre : aucune mesure ce jour-là"/);
  assert.equal(html.match(/<rect class="up/g)?.length, 1, "a day without a measure draws nothing");
  const week = await renderComponent("guild/InsightsWeek", { hours: Array.from({ length: 168 }, (_, cell) => (cell === 30 ? 40 : 0)), step: 5 });
  assert.equal(week.match(/role="gridcell"/g)?.length, 168);
  assert.equal(week.match(/tabindex="0"/g)?.length, 1);
  assert.match(week, /aria-label="Mardi, 6 h à 7 h : 40 à 44 messages"/);
});

test("the screen loads by itself, masks the codes and waits for a second click before erasing", async () => {
  assert.match(source("components/GuildSettings.svelte"), /import\("\.\/guild\/GuildInsights\.svelte"\)/);
  const pane = source("components/guild/GuildInsights.svelte");
  assert.match(pane, /<code data-rcord-sensitive="invite">/);
  assert.match(pane, /insights-stop-confirm/);
  assert.match(pane, /insights-keep-confirm/);
  assert.doesNotMatch(`${pane}${source("lib/insights.ts")}`, /localStorage|readOwn|writeOwn/);
  assert.match(source("components/AuditLog.svelte"), /insights_update: "[^"]+"/);
  assert.equal(words(await renderComponent("guild/GuildInsights", { guildId: "10" })), "Chargement…");
});
