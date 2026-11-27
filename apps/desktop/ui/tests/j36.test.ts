import assert from "node:assert/strict";
import test from "node:test";
import {
  ACCOUNTS_MAX,
  accountsOn,
  canAdd,
  readVault,
  removeAccount,
  upsertAccount,
} from "../src/lib/accountVault.ts";
import type { SavedAccount } from "../src/lib/accountVault.ts";
import { activeNow, activityLine, voiceGroups } from "../src/lib/activeNow.ts";
import {
  BADGE_LABELS,
  PROVIDERS,
  bioSegments,
  cleanGames,
  colorValue,
  durationLabel,
  hexColor,
  httpsUrl,
  readDetails,
  readableText,
  sinceLabel,
  themeGradient,
} from "../src/lib/profileView.ts";

const SERVER = "https://chat.example.org";

function account(id: string, refresh: string | null = null, server = SERVER): SavedAccount {
  return { server, id, username: `user${id}`, display_name: null, avatar_url: null, refresh, saved_at: 1 };
}

test("linked account addresses must be https with a public host", () => {
  assert.equal(httpsUrl(" HTTPS://GitHub.com/rcord?tab=repos "), "https://github.com/rcord?tab=repos");
  assert.equal(httpsUrl("https://open.spotify.com:443/user/x"), "https://open.spotify.com:443/user/x");
  for (const refused of [
    "http://github.com/rcord",
    "javascript:alert(1)",
    "//github.com/rcord",
    "https://",
    "https://localhost/x",
    "https://user:pass@github.com/",
    "https://github.com:/x",
    "https://github.com/a b",
    "https://127.0.0.1/x",
    "",
  ]) {
    assert.equal(httpsUrl(refused), null, refused);
  }
  assert.equal(httpsUrl(`https://github.com/${"a".repeat(600)}`), null);
  assert.equal(PROVIDERS.length, 8);
  assert.deepEqual(
    PROVIDERS.map((provider) => provider.id),
    ["spotify", "steam", "github", "twitch", "playstation", "xbox", "youtube", "riot"],
  );
});

test("profile themes round-trip colors and pick readable text", () => {
  assert.equal(hexColor(0x5865f2), "#5865f2");
  assert.equal(hexColor(-4), "#000000");
  assert.equal(colorValue("#EB459E"), 0xeb459e);
  assert.equal(colorValue("eb459e"), 0xeb459e);
  assert.equal(colorValue("#12345"), null);
  assert.equal(readableText(0xffffff), "#111214");
  assert.equal(readableText(0x000000), "#ffffff");
  assert.equal(readableText(0x5865f2), "#ffffff");
  assert.equal(readableText(0xfde68a), "#111214");
  assert.equal(themeGradient(null), null);
  assert.equal(
    themeGradient({ primary: 0x5865f2, accent: 0xeb459e }),
    "linear-gradient(180deg, #5865f2 0%, #eb459e 100%)",
  );
});

test("durations and recency read like Discord", () => {
  assert.equal(durationLabel(42), "42 s");
  assert.equal(durationLabel(125), "2 min");
  assert.equal(durationLabel(3_725), "1 h 02");
  assert.equal(durationLabel(93_600), "1 j 2 h");
  assert.equal(durationLabel(-5), "0 s");
  assert.equal(sinceLabel(1_000, 1_030), "à l'instant");
  assert.equal(sinceLabel(1_000, 1_000 + 7_200), "il y a 2 h 00");
});

test("showcase games are trimmed, deduplicated and capped at five", () => {
  assert.deepEqual(cleanGames([" Hades ", "", "hades", "Celeste"]), ["Hades", "Celeste"]);
  assert.equal(cleanGames(["a", "b", "c", "d", "e", "f"]).length, 5);
});

test("profile details are read defensively from the server payload", () => {
  const details = readDetails({
    pronouns: "elle",
    theme: { primary: 1, accent: 2 },
    avatar_decoration: "neon",
    showcase_games: ["Hades", 3],
    connections: [
      { provider: "github", display_name: "alice", url: "https://github.com/alice", visible: true },
      { provider: "myspace", display_name: "x" },
      { provider: "steam", display_name: "" },
    ],
    badges: ["bot", "unknown", "long_time_member"],
    created_at: 1_700_000_000,
    guild_joined_at: 1_710_000_000,
    recent_activities: [
      { kind: "playing", name: "Hades", started_at: 10, ended_at: 70 },
      { kind: "custom", name: "humeur", started_at: 1, ended_at: 2 },
    ],
    friend_nickname: "Bibou",
  });
  assert.ok(details !== null);
  assert.equal(details.pronouns, "elle");
  assert.deepEqual(details.theme, { primary: 1, accent: 2 });
  assert.deepEqual(details.showcase_games, ["Hades"]);
  assert.deepEqual(details.connections.map((linked) => linked.provider), ["github"]);
  assert.deepEqual(details.badges, ["bot", "long_time_member"]);
  assert.equal(details.recent_activities.length, 1);
  assert.equal(details.friend_nickname, "Bibou");
  assert.equal(readDetails(null), null);
  assert.equal(readDetails({})?.theme, null);
  assert.equal(BADGE_LABELS.companion, "Compagnon");
});

test("the light bio markdown keeps text, styles and https links only", () => {
  assert.deepEqual(bioSegments("**Salut** _toi_\n`code` ~~non~~ https://rcord.example.org/a."), [
    { kind: "bold", text: "Salut" },
    { kind: "text", text: " " },
    { kind: "italic", text: "toi" },
    { kind: "break" },
    { kind: "code", text: "code" },
    { kind: "text", text: " " },
    { kind: "strike", text: "non" },
    { kind: "text", text: " " },
    { kind: "link", text: "https://rcord.example.org/a", href: "https://rcord.example.org/a" },
    { kind: "text", text: "." },
  ]);
  assert.deepEqual(bioSegments("javascript:alert(1) http://x.example.org"), [
    { kind: "text", text: "javascript:alert(1) http://x.example.org" },
  ]);
});

test("the account vault keeps five accounts per device, deduplicated", () => {
  const raw = JSON.stringify([
    account("1", "a".repeat(64)),
    account("1"),
    account("2", "not-a-token"),
    { server: SERVER, id: "abc", username: "x" },
    account("3", null, "https://other.example.org"),
  ]);
  const vault = readVault(raw);
  assert.deepEqual(
    vault.map((entry) => entry.id),
    ["1", "2", "3"],
  );
  assert.equal(vault[0].refresh, "a".repeat(64));
  assert.equal(vault[1].refresh, null);
  assert.deepEqual(accountsOn(vault, SERVER).map((entry) => entry.id), ["1", "2"]);
  assert.deepEqual(readVault("not json"), []);
  assert.deepEqual(readVault(null), []);
  let list: SavedAccount[] = [];
  for (let index = 1; index <= ACCOUNTS_MAX; index += 1) {
    list = upsertAccount(list, account(String(index))) ?? list;
  }
  assert.equal(list.length, ACCOUNTS_MAX);
  assert.equal(upsertAccount(list, account("9")), null, "a sixth account is refused");
  const refreshed = upsertAccount(list, { ...account("2", "b".repeat(64)), saved_at: 99 });
  assert.equal(refreshed?.find((entry) => entry.id === "2")?.refresh, "b".repeat(64));
  assert.equal(refreshed?.find((entry) => entry.id === "2")?.saved_at, 1);
  assert.equal(removeAccount(list, SERVER, "2").length, ACCOUNTS_MAX - 1);
  assert.equal(canAdd([], SERVER, "1"), true);
  assert.equal(canAdd(list.slice(0, 4), SERVER, "1"), true);
  assert.equal(canAdd(list, SERVER, "1"), false);
  assert.equal(canAdd(list.slice(0, 4), SERVER, "8"), false);
  assert.equal(canAdd(list.slice(0, 3), SERVER, "8"), true);
});

test("active now lists playing, listening and voice friends, voice first", () => {
  const entries = activeNow({
    friendIds: ["1", "2", "3", "4", "5"],
    rich: {
      "1": { activities: [{ kind: "playing", name: "Hades", started_at: 500 }] },
      "2": { activities: [{ kind: "listening", name: "Spotify", details: "Song 2", started_at: 100 }] },
      "3": { activities: [{ kind: "custom", name: "humeur" }] },
      "5": { activities: [{ kind: "playing", name: "Celeste", started_at: 50 }] },
    },
    voiceStates: {
      "4": { guildId: "900", channelId: "901", since: 700 },
      "3": { guildId: null, channelId: "902", since: 10 },
    },
    presences: { "1": "online", "2": "dnd", "3": "online", "4": "online", "5": "offline" },
  });
  assert.deepEqual(
    entries.map((entry) => entry.userId),
    ["4", "2", "1"],
  );
  assert.deepEqual(entries[0].voice, { guildId: "900", channelId: "901", since: 700 });
  assert.equal(activityLine(entries[1].activities[0]), "Écoute Spotify");
  assert.equal(activityLine({ kind: "playing", name: "Hades" }), "Joue à Hades");
  assert.deepEqual([...voiceGroups(entries).entries()], [["901", ["4"]]]);
});
