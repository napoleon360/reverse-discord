import assert from "node:assert/strict";
import { test } from "node:test";
import { railEntries, readFolders } from "../src/lib/guildFolders.ts";
import {
  dissolveFolder,
  dropped,
  editFolder,
  folderColor,
  folderLabel,
  moveFolder,
  moveGuild,
  moveIntoFolder,
  nextFolderId,
  placeAround,
} from "../src/lib/guildFolderOps.ts";
import {
  DEFAULT_FILTER,
  activityLabel,
  comparePosts,
  matchesFilter,
  mergePost,
  postDraftIssue,
  postsQuery,
  readLayout,
  tagDraftIssue,
  toggleTag,
} from "../src/lib/forumView.ts";
import type { ForumPost } from "../src/lib/forumView.ts";
import { DUCK_LEVEL, DUCK_RAMP_MS, duckTargets, stepToward } from "../src/lib/ducking.ts";
import { draftIssue, draftOf, emptyDraft, ruleBody, ruleSummary } from "../src/lib/automodRules.ts";
import type { AutomodRule } from "../src/lib/automodRules.ts";

const GUILDS = ["1", "2", "3", "4"];

test("the rail places folders and loose guilds in order and appends unknown guilds", () => {
  const folders = readFolders([
    { id: 7, name: "Jeux", color: 0x3ba55c, guild_ids: ["2", "9", "3"] },
    { id: null, guild_ids: ["1"] },
    { id: 8, guild_ids: [] },
    "junk",
    { id: 9, name: "", guild_ids: ["2", 5] },
  ]);
  assert.equal(folders.length, 3);
  assert.equal(folders[2].name, undefined);
  const entries = railEntries(GUILDS, folders);
  assert.deepEqual(
    entries.map((entry) => (entry.kind === "guild" ? entry.guildId : `folder:${entry.guildIds.join("+")}`)),
    ["folder:2+3", "1", "4"],
  );
  assert.deepEqual(readFolders(null), []);
});

test("dropping a guild on another creates a folder, then reorders inside and outside it", () => {
  const merged = moveGuild(GUILDS, [], "3", "1", "merge");
  assert.deepEqual(merged[0], { id: 1, guild_ids: ["1", "3"] });
  assert.deepEqual(
    merged.slice(1).map((folder) => folder.guild_ids),
    [["2"], ["4"]],
  );
  const inside = moveGuild(GUILDS, merged, "4", "1", "before");
  assert.deepEqual(inside[0].guild_ids, ["4", "1", "3"]);
  const out = moveGuild(GUILDS, inside, "3", "2", "after");
  assert.deepEqual(
    out.map((folder) => folder.guild_ids),
    [["4", "1"], ["2"], ["3"]],
  );
  const into = moveIntoFolder(GUILDS, out, "2", 1);
  assert.deepEqual(into[0].guild_ids, ["4", "1", "2"]);
  const beside = placeAround(GUILDS, into, { kind: "guild", id: "1" }, 1, "after");
  assert.deepEqual(
    beside.map((folder) => folder.guild_ids),
    [["4", "2"], ["1"], ["3"]],
  );
  const moved = moveFolder(GUILDS, beside, 1, "3", "after");
  assert.deepEqual(
    moved.map((folder) => folder.guild_ids),
    [["1"], ["3"], ["4", "2"]],
  );
  assert.deepEqual(dropped(GUILDS, moved, { kind: "guild", id: "1" }, { kind: "folder", id: 1 }, "merge")[1], {
    id: 1,
    guild_ids: ["4", "2", "1"],
  });
  const emptied = moveGuild(GUILDS, [{ id: 3, guild_ids: ["2"] }], "2", "4", "after");
  assert.ok(emptied.every((folder) => folder.id === null));
  assert.equal(nextFolderId([{ id: 4, guild_ids: ["1"] }, { id: null, guild_ids: ["2"] }]), 5);
});

test("folder settings rename, recolour and dissolve without losing guilds", () => {
  const folders = [{ id: 2, guild_ids: ["1", "2"] }, { id: null, guild_ids: ["3"] }];
  const edited = editFolder(folders, 2, "  Équipe  ", 0xed4245);
  assert.deepEqual(edited[0], { id: 2, name: "Équipe", color: 0xed4245, guild_ids: ["1", "2"] });
  assert.equal(folderColor(edited[0]), "#ed4245");
  assert.equal(folderColor(folders[0]), "#5865f2");
  assert.equal(folderLabel(folders[0], (id) => `Serveur ${id}`), "Serveur 1, Serveur 2");
  assert.equal(folderLabel(edited[0], () => "x"), "Équipe");
  assert.deepEqual(dissolveFolder(edited, 2), [
    { id: null, guild_ids: ["1"] },
    { id: null, guild_ids: ["2"] },
    { id: null, guild_ids: ["3"] },
  ]);
});

function post(id: string, patch: Partial<ForumPost> = {}): ForumPost {
  return {
    thread: {
      id,
      guild_id: "1",
      parent_channel_id: "20",
      starter_message_id: id,
      creator_id: "7",
      name: `Post ${id}`,
      archived: false,
      message_count: 0,
      last_message_id: null,
      created_at: 1,
    },
    tag_ids: [],
    pinned: false,
    locked: false,
    last_activity_at: 100,
    preview: "",
    attachment_count: 0,
    ...patch,
  };
}

test("forum queries, filters and ordering keep pinned posts first", () => {
  assert.equal(
    postsQuery({ tags: ["5", "6"], search: "  guide ", sort: "created", archived: false }, 25),
    "tags=5%2C6&q=guide&sort=created&archived=false&limit=25&offset=25",
  );
  assert.equal(postsQuery(DEFAULT_FILTER, 0), "sort=activity&archived=false&limit=25");
  assert.deepEqual(toggleTag(["1"], "2"), ["1", "2"]);
  assert.deepEqual(toggleTag(["1", "2"], "1"), ["2"]);
  const tagged = post("10", { tag_ids: ["5"] });
  assert.ok(matchesFilter(tagged, { ...DEFAULT_FILTER, tags: ["5"] }));
  assert.ok(!matchesFilter(tagged, { ...DEFAULT_FILTER, tags: ["6"] }));
  assert.ok(!matchesFilter(tagged, { ...DEFAULT_FILTER, archived: true }));
  assert.ok(matchesFilter(tagged, { ...DEFAULT_FILTER, search: "POST 1" }));
  const listed = [post("10", { last_activity_at: 50 }), post("11", { last_activity_at: 200 }), post("12", { pinned: true, last_activity_at: 1 })];
  assert.deepEqual(
    [...listed].sort(comparePosts("activity")).map((entry) => entry.thread.id),
    ["12", "11", "10"],
  );
  assert.deepEqual(
    [...listed].sort(comparePosts("created")).map((entry) => entry.thread.id),
    ["12", "11", "10"],
  );
  const merged = mergePost(listed, post("10", { last_activity_at: 300 }), DEFAULT_FILTER);
  assert.deepEqual(merged.map((entry) => entry.thread.id), ["12", "10", "11"]);
  const dropped = mergePost(merged, post("11", { thread: { ...post("11").thread, archived: true } }), DEFAULT_FILTER);
  assert.deepEqual(dropped.map((entry) => entry.thread.id), ["12", "10"]);
});

test("forum drafts, tags and labels are checked before reaching the server", () => {
  assert.equal(postDraftIssue("", "texte", 0, 0), "Donnez un titre au post");
  assert.equal(postDraftIssue("Titre", " ", 0, 0), "Écrivez un premier message ou joignez un fichier");
  assert.equal(postDraftIssue("Titre", "", 1, 0), null);
  assert.match(postDraftIssue("x".repeat(101), "a", 0, 0) ?? "", /100/);
  assert.match(postDraftIssue("Titre", "a", 0, 6) ?? "", /5 tags/);
  const tags = [{ id: "1", channel_id: "2", name: "Bug", moderated: false, position: 0 }];
  assert.equal(tagDraftIssue("Bug", tags, null), "Un autre tag porte déjà ce nom");
  assert.equal(tagDraftIssue("Bug", tags, "1"), null);
  assert.match(tagDraftIssue("", tags, null) ?? "", /entre 1 et 20/);
  const now = 1_000_000_000;
  assert.equal(activityLabel(now / 1000 - 30, now), "à l'instant");
  assert.equal(activityLabel(now / 1000 - 600, now), "il y a 10 min");
  assert.equal(activityLabel(now / 1000 - 7_200, now), "il y a 2 h");
  assert.equal(activityLabel(now / 1000 - 172_800, now), "il y a 2 jours");
  assert.equal(readLayout("list"), "list");
  assert.equal(readLayout(null), "cards");
});

test("a speaking priority speaker ducks everyone else to a quarter, never themselves", () => {
  const states = {
    a: { channelId: "c", priority: true, muted: false, serverMuted: false },
    b: { channelId: "c", muted: false, serverMuted: false },
    me: { channelId: "c", muted: false, serverMuted: false },
    far: { channelId: "other", muted: false, serverMuted: false },
  };
  assert.equal(duckTargets(states, {}, "me", "c").size, 0);
  const ducked = duckTargets(states, { a: true, b: true }, "me", "c");
  assert.deepEqual([...ducked.entries()], [["b", DUCK_LEVEL]]);
  assert.equal(duckTargets({ ...states, a: { ...states.a, serverMuted: true } }, { a: true }, "me", "c").size, 0);
  assert.equal(duckTargets(states, { a: true }, "a", "c").size, 0);
  const two = duckTargets({ ...states, b: { ...states.b, priority: true } }, { a: true, b: true }, "me", "c");
  assert.equal(two.size, 0);
  assert.equal(stepToward(1, DUCK_LEVEL, DUCK_RAMP_MS / 2), 1 - (1 - DUCK_LEVEL) / 2);
  assert.equal(stepToward(1, DUCK_LEVEL, DUCK_RAMP_MS * 2), DUCK_LEVEL);
  assert.equal(stepToward(DUCK_LEVEL, 1, DUCK_RAMP_MS), 1);
});

test("automod drafts turn into rule bodies and back", () => {
  const draft = { ...emptyDraft("keyword"), words: "arnaque\n, carte bleue ,", alertChannel: "9", timeout: 60 };
  assert.equal(draftIssue({ ...draft, words: " " }), "Ajoutez au moins un mot ou une expression");
  assert.equal(draftIssue({ ...draft, block: false, alertChannel: null, timeout: null }), "Choisissez au moins une action");
  assert.equal(draftIssue(draft), null);
  const body = ruleBody(draft);
  assert.deepEqual(body.trigger_metadata, { keywords: ["arnaque", "carte bleue"] });
  assert.deepEqual(body.actions, [
    { type: "block_message" },
    { type: "send_alert", channel_id: "9" },
    { type: "timeout", duration_secs: 60 },
  ]);
  const rule: AutomodRule = {
    id: "3",
    guild_id: "1",
    name: "Mots",
    enabled: true,
    trigger_type: "keyword",
    trigger_metadata: { keywords: ["arnaque"] },
    actions: body.actions as AutomodRule["actions"],
    exempt_role_ids: ["4"],
    exempt_channel_ids: [],
  };
  assert.equal(draftOf(rule).alertChannel, "9");
  assert.equal(draftOf(rule).timeout, 60);
  assert.equal(ruleSummary(rule), "bloque, alerte, exclut 1 minute");
  const spam = ruleBody({ ...emptyDraft("mention_spam"), mentionLimit: 3.4 });
  assert.deepEqual(spam.trigger_metadata, { mention_limit: 3 });
  assert.equal(draftIssue({ ...emptyDraft("mention_spam"), mentionLimit: 0 }), "Le seuil de mentions va de 1 à 50");
});
