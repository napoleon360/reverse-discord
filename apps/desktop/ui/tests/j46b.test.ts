import assert from "node:assert/strict";
import test from "node:test";
import {
  CONNECTION_ERRORS,
  PROVIDERS,
  connectionError,
  countLabel,
  hasMetadata,
  metadataLine,
  normalizedDomain,
  readChallenge,
  readConnections,
  readConnectionsUpdate,
  readMetadata,
  readProviders,
  readPublicConnections,
  readUserConnection,
  replaceConnection,
  safeProfileUrl,
  unavailableHint,
} from "../src/lib/connections.ts";

const OWN = {
  id: "100",
  provider: "github",
  external_id: "583231",
  name: "octocat",
  profile_url: "https://github.com/octocat",
  verified: true,
  metadata: { member_since: 1_586_131_200, followers: 12, repositories: 1 },
  show_on_profile: true,
  show_metadata: false,
  show_activity: false,
  refreshable: true,
  created_at: 1,
  refreshed_at: 2,
};

test("the verified providers are offered in the server order, manual ones are gone", () => {
  assert.deepEqual(
    PROVIDERS.map((provider) => provider.id),
    [
      "github",
      "spotify",
      "twitch",
      "steam",
      "riot",
      "youtube",
      "bluesky",
      "reddit",
      "epic",
      "battlenet",
      "roblox",
      "x",
      "tiktok",
      "anilist",
      "domain",
    ],
  );
  for (const provider of PROVIDERS) {
    assert.ok(provider.paths.length > 0, provider.id);
    assert.ok(provider.color === null || /^#[0-9a-f]{6}$/.test(provider.color), provider.id);
  }
  assert.match(unavailableHint("github"), /pas configuré sur ce serveur/);
  assert.match(unavailableHint("domain"), /résolveur DNS/);
});

test("own connections are read defensively and only when verified", () => {
  const read = readUserConnection(OWN);
  assert.ok(read !== null);
  assert.equal(read.name, "octocat");
  assert.equal(read.profile_url, "https://github.com/octocat");
  assert.equal(read.show_metadata, false);
  assert.equal(read.metadata.premium, null);
  assert.equal(readUserConnection({ ...OWN, verified: false }), null);
  assert.equal(readUserConnection({ ...OWN, provider: "myspace" }), null);
  assert.equal(readUserConnection({ ...OWN, name: "" }), null);
  assert.equal(readUserConnection(null), null);
  assert.deepEqual(
    readConnections([OWN, { provider: "youtube" }, "x"]).map((entry) => entry.id),
    ["100"],
  );
  assert.deepEqual(readConnections("nope"), []);
  assert.deepEqual(readConnectionsUpdate({ connections: [OWN] })?.length, 1);
  assert.equal(readConnectionsUpdate({}), null);
});

test("profile links are https on the provider's own host only", () => {
  assert.equal(safeProfileUrl("https://github.com/octocat", "github"), "https://github.com/octocat");
  assert.equal(safeProfileUrl("https://evil.example/octocat", "github"), null);
  assert.equal(safeProfileUrl("http://github.com/octocat", "github"), null);
  assert.equal(safeProfileUrl("javascript:alert(1)", "github"), null);
  assert.equal(safeProfileUrl("https://user:pw@github.com/", "github"), null);
  assert.equal(safeProfileUrl("https://github.com:8443/x", "github"), null);
  assert.equal(safeProfileUrl("https://alice.dev", "domain"), "https://alice.dev/");
  assert.equal(safeProfileUrl("https://www.twitch.tv/rcordlive", "twitch"), "https://www.twitch.tv/rcordlive");
  assert.equal(safeProfileUrl("https://steamcommunity.com/profiles/76561197960287930", "steam")?.startsWith("https://"), true);
  assert.equal(readUserConnection({ ...OWN, profile_url: "https://evil.example/" })?.profile_url, null);
});

test("public connections drop empty metadata and keep the shown order", () => {
  const list = readPublicConnections([
    { id: "1", provider: "steam", name: "Gaben", verified: true, metadata: { member_since: 1_586_131_200 } },
    { id: "2", provider: "domain", name: "alice.dev", verified: true, profile_url: "https://alice.dev" },
    { id: "3", provider: "spotify", name: "Wiz", verified: true, metadata: {} },
    { id: "4", provider: "github", name: "x", verified: false },
  ]);
  assert.deepEqual(
    list.map((entry) => entry.provider),
    ["steam", "domain", "spotify"],
  );
  assert.ok(list[0].metadata !== null);
  assert.equal(list[2].metadata, null);
  assert.equal(hasMetadata(readMetadata({ creator: "superstar" })), false);
  assert.equal(readMetadata({ creator: "partner" }).creator, "partner");
});

test("metadata lines read like Discord's profile details", () => {
  assert.equal(
    metadataLine("steam", readMetadata({ member_since: 1_586_131_200 }), "fr-FR", "UTC"),
    `Membre depuis ${new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" }).format(new Date(1_586_131_200_000))}`,
  );
  assert.match(metadataLine("steam", readMetadata({ member_since: 1_586_131_200 }), "fr-FR", "UTC") ?? "", /6 avr\. 2020/);
  assert.equal(
    metadataLine("github", readMetadata({ followers: 1, repositories: 8 }), "fr-FR", "UTC"),
    "1 abonné · 8 dépôts publics",
  );
  assert.equal(
    metadataLine("spotify", readMetadata({ premium: true, followers: 42 }), "fr-FR", "UTC"),
    "Spotify Premium · 42 abonnés",
  );
  assert.match(
    metadataLine("twitch", readMetadata({ creator: "affiliate", member_since: 1_481_747_548 }), "fr-FR", "UTC") ?? "",
    /^Affilié Twitch · Membre depuis 14 déc\. 2016$/,
  );
  assert.match(
    metadataLine("domain", readMetadata({ verified_at: 1_796_000_000 }), "fr-FR", "UTC") ?? "",
    /^Vérifié le /,
  );
  assert.equal(metadataLine("github", readMetadata({}), "fr-FR", "UTC"), null);
  assert.equal(metadataLine("github", null), null);
});

test("domains are checked like the server before asking for a token", () => {
  assert.equal(normalizedDomain(" Alice.Dev. "), "alice.dev");
  assert.equal(normalizedDomain("xn--caf-dma.fr"), "xn--caf-dma.fr");
  for (const refused of [
    "",
    "localhost",
    "127.0.0.1",
    "169.254.169.254",
    "[::1]",
    "printer.local",
    "db.internal",
    "site.test",
    "https://alice.dev",
    "alice.dev/x",
    "alice.dev:8443",
    "-alice.dev",
    "al ice.dev",
    "alice..dev",
    `${"a".repeat(64)}.org`,
  ]) {
    assert.equal(normalizedDomain(refused), null, refused);
  }
});

test("providers, challenges, counters and errors are read for the settings screen", () => {
  const providers = readProviders([
    { provider: "github", method: "oauth2", available: true, refreshable: true, activity: false },
    { provider: "spotify", method: "oauth2", available: false, refreshable: false, activity: false },
    { provider: "domain", method: "magic", available: true },
    { provider: "myspace", method: "oauth2", available: true },
  ]);
  assert.deepEqual(
    providers.map((entry) => [entry.provider, entry.available]),
    [
      ["github", true],
      ["spotify", false],
    ],
  );
  const token = "T".repeat(43);
  const challenge = readChallenge({
    domain: "alice.dev",
    token,
    record_name: "_rcord.alice.dev",
    record_value: `rcord-verification=${token}`,
    well_known_url: "https://alice.dev/.well-known/rcord-verification.txt",
    expires_at: 5,
  });
  assert.equal(challenge?.record_name, "_rcord.alice.dev");
  assert.equal(readChallenge({ domain: "alice.dev" }), null);
  assert.equal(countLabel(0), "Aucune connexion");
  assert.equal(countLabel(1), "1 connexion");
  assert.equal(countLabel(3), "3 connexions");
  const first = readUserConnection(OWN);
  assert.ok(first !== null);
  const renamed = { ...first, name: "octo-renamed" };
  assert.deepEqual(replaceConnection([first], renamed).map((entry) => entry.name), ["octo-renamed"]);
  assert.equal(replaceConnection([first], { ...first, id: "101" }).length, 2);
  for (const code of [40091, 40092, 40093, 40094, 40095, 40096]) {
    assert.equal(connectionError(code, 400), CONNECTION_ERRORS[code]);
  }
  assert.match(connectionError(null, 429), /Trop de tentatives/);
  assert.match(connectionError(null, 503), /pas disponible/);
  assert.match(connectionError(40000, 400), /n'a pas abouti/);
});
