import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  CATEGORY_FILTERS,
  CONNECTION_ERRORS,
  PROVIDERS,
  claimCode,
  codeFlowNeeded,
  connectionError,
  detailRows,
  filterCount,
  metadataLine,
  normalizedHandle,
  offeredProviders,
  providerInfo,
  quietLine,
  readProviders,
  readPublicConnection,
  readUserConnection,
  safeProfileUrl,
  taggedLabel,
  unavailableHint,
} from "../src/lib/connections.ts";
import type { ProviderAvailability } from "../src/lib/connections.ts";

const source = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");
const RUST = source("../../../../crates/rcord-proto/src/connections.rs");

function available(ids: string[]): ProviderAvailability[] {
  return readProviders(
    PROVIDERS.map((provider) => ({
      provider: provider.id,
      method: provider.id === "bluesky" ? "atproto" : provider.id === "domain" ? "domain" : "oauth2",
      category: provider.category,
      available: ids.includes(provider.id),
      refreshable: true,
      activity: false,
    })),
  );
}

test("the catalogue follows the server order and categories", () => {
  const all = RUST.slice(RUST.indexOf("pub const ALL"), RUST.indexOf("];", RUST.indexOf("pub const ALL")));
  const order = [...all.matchAll(/Self::(\w+)/g)].map((found) => found[1].toLowerCase());
  assert.deepEqual(
    PROVIDERS.map((provider) => provider.id),
    order,
  );
  const start = RUST.indexOf("pub const fn category");
  const block = RUST.slice(start, RUST.indexOf("pub const fn pkce", start));
  const expected = new Map<string, string>();
  for (const arm of block.matchAll(/((?:\|?\s*Self::\w+\s*)+)=>\s*\{?\s*ProviderCategory::(\w+)/g)) {
    for (const name of arm[1].matchAll(/Self::(\w+)/g)) {
      expected.set(name[1].toLowerCase(), arm[2].toLowerCase());
    }
  }
  assert.equal(expected.size, PROVIDERS.length);
  for (const provider of PROVIDERS) {
    assert.equal(provider.category, expected.get(provider.id), provider.id);
  }
  assert.deepEqual(
    CATEGORY_FILTERS.map((entry) => entry.label),
    ["Tous", "Gaming", "Réseaux & Création", "Ouvert / Anime"],
  );
  for (const absent of ["instagram", "crunchyroll"]) {
    assert.equal(
      PROVIDERS.some((provider) => provider.id === absent),
      false,
      absent,
    );
  }
});

test("profile links stay on the provider host and unlinked providers show no link", () => {
  const accepted: Array<[string, Parameters<typeof safeProfileUrl>[1]]> = [
    ["https://www.youtube.com/channel/UC_x5XG1OV2P6uZZ5FSM9Ttw", "youtube"],
    ["https://bsky.app/profile/alice.bsky.social", "bluesky"],
    ["https://www.reddit.com/user/spez_fan", "reddit"],
    ["https://www.roblox.com/users/1516563360/profile", "roblox"],
    ["https://x.com/xdev_alice", "x"],
    ["https://anilist.co/user/AliceAni", "anilist"],
  ];
  for (const [url, provider] of accepted) {
    assert.equal(safeProfileUrl(url, provider), url, provider);
  }
  assert.equal(safeProfileUrl("https://twitter.com/xdev_alice", "x"), null);
  assert.equal(safeProfileUrl("https://bsky.app.evil.net/profile/a", "bluesky"), null);
  assert.equal(safeProfileUrl("http://www.youtube.com/channel/UC", "youtube"), null);
  for (const provider of ["epic", "battlenet", "tiktok"] as const) {
    assert.equal(safeProfileUrl("https://www.epicgames.com/id/x", provider), null, provider);
  }
  const battle = readPublicConnection({
    id: "7",
    provider: "battlenet",
    name: "Gamer#1234",
    profile_url: "https://example.org/x",
    verified: true,
    metadata: null,
  });
  assert.equal(battle?.profile_url, null);
  assert.equal(battle?.name, "Gamer#1234");
  assert.match(quietLine("battlenet"), /BattleTag vérifié/);
});

test("the grid only offers active providers, filtered by category", () => {
  const list = available(["youtube", "bluesky", "epic", "battlenet", "anilist", "x"]);
  assert.equal(list.find((entry) => entry.provider === "bluesky")?.method, "atproto");
  assert.deepEqual(
    offeredProviders(list, "all").map((provider) => provider.id),
    ["youtube", "bluesky", "epic", "battlenet", "x", "anilist"],
  );
  assert.deepEqual(
    offeredProviders(list, "gaming").map((provider) => provider.id),
    ["epic", "battlenet"],
  );
  assert.deepEqual(
    offeredProviders(list, "social").map((provider) => provider.id),
    ["youtube", "x"],
  );
  assert.deepEqual(
    offeredProviders(list, "open").map((provider) => provider.id),
    ["bluesky", "anilist"],
  );
  assert.equal(filterCount(available([]), "all"), 0);
  const fallback = readProviders([{ provider: "roblox", method: "oauth2", category: "mystery", available: true }]);
  assert.equal(fallback[0]?.category, "gaming");
  assert.match(unavailableHint("bluesky"), /https/);
});

test("Bluesky handles and DIDs are normalised before reaching the server", () => {
  assert.equal(normalizedHandle(" @Alice.Bsky.Social "), "alice.bsky.social");
  assert.equal(normalizedHandle("carol.web-handle.net."), "carol.web-handle.net");
  assert.equal(normalizedHandle("did:plc:ewvi7nxzyoun6zhxrhs64oiz"), "did:plc:ewvi7nxzyoun6zhxrhs64oiz");
  assert.equal(normalizedHandle("DID:WEB:Dave.Web-Did.net"), "did:web:dave.web-did.net");
  for (const refused of [
    "",
    "alice",
    "10.0.0.1",
    "alice.local",
    "localhost",
    "did:key:z6Mk",
    "did:plc:SHORT",
    "did:web:10.0.0.1",
    "al ice.bsky.social",
    `${"a".repeat(64)}.bsky.social`,
  ]) {
    assert.equal(normalizedHandle(refused), null, refused);
  }
});

test("desktop codes are typed loosely and checked strictly", () => {
  assert.equal(claimCode("ABCD-EFGH-JKLM-NPQR-STUV-WXYZ"), "ABCDEFGHJKLMNPQRSTUVWXYZ");
  assert.equal(claimCode(" abcd efgh jklm npqr stuv wx23 "), "ABCDEFGHJKLMNPQRSTUVWX23");
  for (const refused of ["", "ABCD", "ABCD-EFGH-JKLM-NPQR-STUV-WXY0", "ABCD-EFGH-JKLM-NPQR-STUV-WXYZ-A", "not-a-code"]) {
    assert.equal(claimCode(refused), null, refused);
  }
  assert.equal(codeFlowNeeded(true, "", "https://chat.example.org"), true);
  assert.equal(codeFlowNeeded(false, "", "https://chat.example.org"), false);
  assert.equal(codeFlowNeeded(false, "https://chat.example.org", "https://chat.example.org"), false);
  assert.equal(codeFlowNeeded(false, "https://other.example.org", "https://chat.example.org"), true);
  assert.equal(codeFlowNeeded(false, "not a url", "https://chat.example.org"), true);
});

test("new errors read in formal French and details list only safe facts", () => {
  for (const code of [40131, 40132, 40133]) {
    assert.ok(RUST.includes(`${code}`), String(code));
    const message = connectionError(code, 400);
    assert.equal(message, CONNECTION_ERRORS[code]);
    assert.doesNotMatch(message, /(?<!\p{L})(tu|ton|ta|tes|toi)(?!\p{L})/u);
  }
  const own = readUserConnection({
    id: "9",
    provider: "bluesky",
    external_id: "did:plc:ewvi7nxzyoun6zhxrhs64oiz",
    name: "@alice.bsky.social",
    profile_url: "https://bsky.app/profile/alice.bsky.social",
    verified: true,
    metadata: { followers: 42, member_since: 1_681_275_237 },
    show_on_profile: true,
    show_metadata: true,
    refreshable: true,
    created_at: 1_765_000_000,
    refreshed_at: 1_765_100_000,
  });
  assert.ok(own !== null);
  const rows = detailRows(own, "fr-FR", "UTC");
  assert.deepEqual(
    rows.map((row) => row.label),
    ["Service", "Identifiant", "Relié le", "Dernière vérification"],
  );
  assert.equal(rows[1].value, "did:plc:ewvi7nxzyoun6zhxrhs64oiz");
  assert.ok(rows.every((row) => !/undefined|NaN|enc2|token/.test(row.value)));
  const reddit = readUserConnection({ ...own, provider: "reddit", external_id: "1w72", name: "u/spez_fan" });
  assert.ok(reddit !== null);
  assert.equal(
    detailRows(reddit, "fr-FR", "UTC").some((row) => row.label === "Identifiant"),
    false,
  );
  assert.equal(metadataLine("bluesky", own.metadata, "fr-FR", "UTC"), "Membre depuis 12 avr. 2023 · 42 abonnés");
  assert.equal(providerInfo("x").color, null, "near-black marks follow the theme");
  assert.equal(taggedLabel("battlenet"), "BattleTag");
  assert.equal(taggedLabel("riot"), "Riot ID");
  assert.equal(taggedLabel("x"), null);
});

test("profile surfaces load the shared panel on demand and guard every link", () => {
  const panel = source("../src/components/ProfileConnections.svelte");
  const settings = source("../src/components/settings/ConnectionsSettings.svelte");
  for (const [name, text] of [
    ["panel", panel],
    ["settings", settings],
  ]) {
    assert.match(text, /guardMaskedLink\(event, url, connection\.name\)/, name);
    assert.doesNotMatch(text, /\{@html|innerHTML|style="/, name);
    assert.doesNotMatch(text.replace(/<style>[\s\S]*<\/style>/, ""), /#[0-9a-fA-F]{6}\b/, name);
    assert.doesNotMatch(text, /(?<!\p{L})(tu|ton|toi|tes)(?!\p{L})/u, name);
  }
  assert.match(panel, /aria-expanded=\{expanded\}/);
  assert.match(panel, /copyTagged\(connection, kind\)/);
  assert.match(settings, /aria-expanded=\{expanded\}/);
  assert.match(settings, /data-testid="connections-none"/);
  for (const file of ["MemberPopout", "FullProfileModal"]) {
    const text = source(`../src/components/${file}.svelte`);
    assert.match(text, /\{#await import\("\.\/ProfileConnections\.svelte"\) then loaded\}/, file);
    assert.match(text, /connections-offline/, file);
    assert.doesNotMatch(text, /import ProfileConnections from/, file);
  }
  const confirm = source("../src/components/LinkConfirmModal.svelte");
  assert.match(confirm, /use:escapeLayer=\{close\}/);
  assert.match(confirm, /z-index: calc\(var\(--z-modal\) \+ 40\)/);
  assert.doesNotMatch(confirm, /svelte:window/);
});
