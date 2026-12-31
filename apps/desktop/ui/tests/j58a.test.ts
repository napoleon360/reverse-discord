import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { spoilerHidden } from "../src/lib/displayPrefs.ts";
import {
  PLAIN_CONTEXT,
  filesExcerpt,
  forwardPreview,
  parseMessage,
  plainExcerpt,
  veiledBlocks,
  veiledExcerpt,
} from "../src/lib/markdown.ts";
import { htmlMessages, markdownMessages } from "../src/lib/archiveExport.ts";
import type { ArchiveMessage } from "../src/lib/archiveExport.ts";
import type { ForwardedMessage } from "../src/lib/api.ts";
import {
  MEDIA_FILES_MAX,
  TAG_REQUIRED,
  adjacentPost,
  badgeLabel,
  featured,
  isGalleryKey,
  isMediaType,
  mediaBadges,
  mediaDraftIssue,
  neighbour,
  replyWord,
} from "../src/lib/forumView.ts";
import type { ForumPost } from "../src/lib/forumView.ts";
import {
  SCHEDULE_MAX_LEAD_SECS,
  SCHEDULE_MIN_LEAD_SECS,
  draftRefusal,
  failureLabel,
  scheduleIssue,
  schedulePresets,
  zoneLabel,
} from "../src/lib/scheduleTimes.ts";
import { ordered, waiting, waitingIn } from "../src/lib/scheduledState.ts";
import type { ScheduledMessage, ScheduledStatus } from "../src/lib/scheduledState.ts";

const source = (path: string): string =>
  readFileSync(new URL(path, import.meta.url), "utf8").replace(/\r\n/g, "\n");

const at = (year: number, month: number, day: number, hour: number, minute = 0): number =>
  new Date(year, month - 1, day, hour, minute, 0, 0).getTime();

const local = (epochSecs: number): Date => new Date(epochSecs * 1000);

function preset(nowMs: number, key: string): { label: string; at: number } {
  const found = schedulePresets(nowMs).find((entry) => entry.key === key);
  assert.ok(found, `preset ${key}`);
  return found;
}

function entry(id: string, status: ScheduledStatus, sendAt: number, updatedAt: number, place: Partial<ScheduledMessage> = {}): ScheduledMessage {
  return { id, content: "", status, send_at: sendAt, created_at: 0, updated_at: updatedAt, channel_id: "10", ...place };
}

function post(id: string, extra: Partial<ForumPost> = {}): ForumPost {
  return {
    thread: {
      id,
      guild_id: "1",
      parent_channel_id: "2",
      starter_message_id: `${id}0`,
      creator_id: "3",
      name: `Publication ${id}`,
      archived: false,
      message_count: 0,
      last_message_id: null,
      created_at: 0,
    },
    tag_ids: [],
    pinned: false,
    locked: false,
    last_activity_at: 0,
    preview: "",
    attachment_count: 0,
    ...extra,
  } as ForumPost;
}

test("the schedule shortcuts land on local wall-clock hours", () => {
  const saturday = at(2026, 12, 12, 14, 7);
  const hour = preset(saturday, "hour");
  assert.equal(hour.label, "Dans 1 h");
  assert.equal(hour.at, Math.floor(at(2026, 12, 12, 15, 7) / 1000));
  const evening = preset(saturday, "evening");
  assert.equal(evening.label, "Ce soir");
  assert.equal(local(evening.at).getHours(), 20);
  assert.equal(local(evening.at).getDate(), 12);
  const morning = preset(saturday, "morning");
  assert.equal(local(morning.at).getDate(), 13);
  assert.equal(local(morning.at).getHours(), 9);
  const monday = preset(saturday, "monday");
  assert.equal(local(monday.at).getDay(), 1);
  assert.equal(local(monday.at).getDate(), 14);
  assert.equal(local(monday.at).getHours(), 9);
});

test("after eight in the evening the evening shortcut moves to tomorrow", () => {
  const late = at(2026, 12, 12, 21, 30);
  const evening = preset(late, "evening");
  assert.equal(evening.label, "Demain soir");
  assert.equal(local(evening.at).getDate(), 13);
  assert.equal(local(evening.at).getHours(), 20);
  assert.equal(preset(at(2026, 12, 12, 19, 59), "evening").label, "Ce soir");
  assert.equal(preset(at(2026, 12, 12, 20, 0), "evening").label, "Demain soir");
});

test("Monday morning keeps today only while nine o'clock is still ahead", () => {
  const early = preset(at(2026, 12, 14, 7, 0), "monday");
  assert.equal(local(early.at).getDate(), 14);
  const after = preset(at(2026, 12, 14, 10, 0), "monday");
  assert.equal(local(after.at).getDate(), 21);
  assert.equal(local(after.at).getDay(), 1);
});

test("shortcuts survive a daylight saving change and stay inside the window", () => {
  for (const start of [at(2026, 3, 28, 22, 0), at(2026, 10, 24, 22, 0), at(2026, 12, 31, 23, 30)]) {
    const now = Math.floor(start / 1000);
    for (const entry of schedulePresets(start)) {
      assert.equal(scheduleIssue(entry.at, now), null, entry.key);
    }
    assert.equal(local(preset(start, "morning").at).getHours(), 9);
    assert.equal(local(preset(start, "evening").at).getHours(), 20);
  }
});

test("the picker refuses moments outside one minute to thirty days", () => {
  const now = 1_800_000_000;
  assert.equal(scheduleIssue(now + SCHEDULE_MIN_LEAD_SECS, now), null);
  assert.equal(scheduleIssue(now + SCHEDULE_MAX_LEAD_SECS, now), null);
  assert.match(scheduleIssue(now + 30, now) ?? "", /au moins une minute/);
  assert.match(scheduleIssue(now + SCHEDULE_MAX_LEAD_SECS + 1, now) ?? "", /30 jours/);
  assert.match(scheduleIssue(null, now) ?? "", /date et une heure valides/);
  assert.match(scheduleIssue(Number.NaN, now) ?? "", /date et une heure valides/);
});

test("the timezone label names the zone and its UTC offset", () => {
  const label = zoneLabel(at(2026, 12, 12, 12), "Europe/Paris");
  assert.match(label, /^Europe\/Paris \(UTC[+−]\d{2}:\d{2}\)$/);
  assert.match(zoneLabel(at(2026, 12, 12, 12), undefined), /^UTC[+−]\d{2}:\d{2}$/);
});

test("a draft is refused for scheduling with the first blocking reason", () => {
  const clean = { ephemeral: false, command: false, uploading: false, overLimit: false, empty: false };
  assert.equal(draftRefusal(clean), null);
  assert.match(draftRefusal({ ...clean, ephemeral: true, empty: true }) ?? "", /éphémère/);
  assert.match(draftRefusal({ ...clean, command: true }) ?? "", /commande/);
  assert.match(draftRefusal({ ...clean, uploading: true }) ?? "", /fin de l'envoi des fichiers/);
  assert.match(draftRefusal({ ...clean, overLimit: true }) ?? "", /longueur maximale/);
  assert.match(draftRefusal({ ...clean, empty: true }) ?? "", /Écrivez un message/);
});

test("every failure reason of the server has a French explanation", () => {
  const reasons = ["missed", "interrupted", "unavailable", "permission", "timed_out", "screening", "dm_refused", "slowmode", "automod", "secret", "invalid", "internal", "suspended"];
  for (const reason of reasons) {
    assert.notEqual(failureLabel(reason), "");
  }
  assert.equal(new Set(reasons.map((reason) => failureLabel(reason))).size, reasons.length);
  assert.match(failureLabel("missed"), /Échéance manquée/);
  assert.match(failureLabel("suspended"), /suspendu/);
  assert.equal(failureLabel("unknown"), failureLabel("internal"));
  assert.equal(failureLabel(undefined), failureLabel("internal"));
});

test("the drawer lists waiting messages by deadline before settled ones by recency", () => {
  const list = ordered([
    entry("1", "sent", 100, 500),
    entry("2", "pending", 300, 10),
    entry("3", "failed", 100, 900),
    entry("4", "sending", 200, 20),
    entry("5", "canceled", 100, 100),
  ]);
  assert.deepEqual(list.map((item) => item.id), ["4", "2", "3", "1", "5"]);
  assert.equal(waiting(entry("6", "sending", 0, 0)), true);
  assert.equal(waiting(entry("7", "failed", 0, 0)), false);
});

test("the composer indicator counts only waiting messages of the open conversation", () => {
  const list = [
    entry("1", "pending", 100, 0, { channel_id: "10" }),
    entry("2", "sending", 100, 0, { channel_id: "10" }),
    entry("3", "failed", 100, 0, { channel_id: "10" }),
    entry("4", "pending", 100, 0, { channel_id: undefined, dm_id: "20" }),
  ];
  assert.equal(waitingIn(list, "10"), 2);
  assert.equal(waitingIn(list, "20"), 1);
  assert.equal(waitingIn(list, null), 0);
});

test("a spoiler message stays veiled until revealed, unless the reader always shows spoilers", () => {
  assert.equal(spoilerHidden(true, false, "click"), true);
  assert.equal(spoilerHidden(true, true, "click"), false);
  assert.equal(spoilerHidden(true, true, "hover"), false);
  assert.equal(spoilerHidden(true, true, "never"), true);
  assert.equal(spoilerHidden(true, false, "always"), false);
  assert.equal(spoilerHidden(false, false, "never"), false);
});

test("previews of spoiler messages read Spoiler in excerpts, inbox and notifications", () => {
  const store = source("../src/lib/store.ts");
  assert.match(store, /if \("spoiler" in message && message\.spoiler === true\) \{\n    return "Spoiler";\n  \}/);
  const guildMessage = source("../src/components/GuildMessage.svelte");
  assert.match(guildMessage, /veiled=\{message\.spoiler === true\}/);
  const app = source("../src/App.svelte");
  assert.match(app, /Salon spoiler : les messages sont masqués par défaut/);
});

test("a forum or media channel survives a reload and a direct link", () => {
  const store = source("../src/lib/store.ts");
  assert.match(store, /function opensInPlace\(kind: ChannelKind\): boolean \{\s*return kind === "text" \|\| kind === "forum" \|\| kind === "media";/);
  assert.match(store, /channel\.id === preferredChannelId && opensInPlace\(channel\.kind\)/);
  assert.match(store, /channel !== undefined && opensInPlace\(channel\.kind\) && opened\.activeChannelId !== channel\.id/);
});

test("the scheduled drawer mounts the global layers on its own", () => {
  const app = source("../src/App.svelte");
  assert.match(app, /layersWanted = \$derived\([\s\S]*?\$scheduledPanel !== null/);
  const layers = source("../src/components/GlobalLayers.svelte");
  assert.match(layers, /import\("\.\/ScheduledDrawer\.svelte"\)/);
});

test("the inbox header opens the scheduled drawer for every conversation", () => {
  const inbox = source("../src/components/InboxPopover.svelte");
  const entry = inbox.slice(inbox.indexOf('data-testid="inbox-scheduled-drawer"') - 400, inbox.indexOf('data-testid="inbox-scheduled-drawer"') + 400);
  assert.match(entry, /scheduledPanel\.set\(\{ placeId: null \}\)/);
  assert.match(entry, /`Messages programmés, \$\{pendingSchedules\} en attente`/);
  assert.match(inbox, /const pendingSchedules = \$derived\(\$scheduledMessages\.filter\(waiting\)\.length\);/);
});

test("gallery tiles carry video, GIF and multi-media badges and take their name from their visible text", () => {
  const video = post("1", { cover: { content_type: "video/mp4" } as ForumPost["cover"], media_count: 1 });
  assert.deepEqual(mediaBadges(video), ["video"]);
  const gif = post("2", { cover: { content_type: "image/gif" } as ForumPost["cover"], media_count: 3 });
  assert.deepEqual(mediaBadges(gif), ["gif", "multiple"]);
  assert.equal(badgeLabel("multiple", 3), "3 médias");
  const still = post("3", { cover: { content_type: "image/png" } as ForumPost["cover"], media_count: 1, spoiler: true, pinned: true });
  assert.deepEqual(mediaBadges(still), []);
  assert.equal(replyWord(0), "réponse");
  assert.equal(replyWord(1), "réponse");
  assert.equal(replyWord(2), "réponses");
  const gallery = source("../src/components/MediaGalleryView.svelte");
  const tile = gallery.slice(gallery.indexOf('data-testid="media-tile"'), gallery.indexOf("</button>", gallery.indexOf('data-testid="media-tile"')));
  assert.doesNotMatch(tile, /aria-label=/);
  assert.doesNotMatch(tile, /aria-hidden="true">\s*\{#if post\.pinned\}/);
  assert.match(tile, /<span class="sr-only">\s*\{replyWord\(post\.thread\.message_count\)\}<\/span/);
});

test("arrow keys move through the gallery grid and stop at its edges", () => {
  assert.equal(isGalleryKey("ArrowDown"), true);
  assert.equal(isGalleryKey("Enter"), false);
  assert.equal(neighbour(1, "ArrowDown", 3, 7), 4);
  assert.equal(neighbour(5, "ArrowDown", 3, 7), 6);
  assert.equal(neighbour(1, "ArrowUp", 3, 7), 0);
  assert.equal(neighbour(0, "ArrowLeft", 3, 7), 0);
  assert.equal(neighbour(6, "ArrowRight", 3, 7), 6);
  assert.equal(neighbour(3, "Home", 3, 7), 0);
  assert.equal(neighbour(3, "End", 3, 7), 6);
  assert.equal(neighbour(0, "End", 3, 0), -1);
});

test("pinned posts lead the gallery and the viewer steps between neighbours", () => {
  const posts = [post("1"), post("2", { pinned: true }), post("3")];
  const sections = featured(posts);
  assert.deepEqual(sections.pinned.map((item) => item.thread.id), ["2"]);
  assert.deepEqual(sections.rest.map((item) => item.thread.id), ["1", "3"]);
  const order = [...sections.pinned, ...sections.rest];
  assert.equal(adjacentPost(order, "1", 1)?.thread.id, "3");
  assert.equal(adjacentPost(order, "1", -1)?.thread.id, "2");
  assert.equal(adjacentPost(order, "3", 1), null);
  assert.equal(adjacentPost(order, "9", 1), null);
});

test("a media post needs an image or a video and respects the channel limits", () => {
  const image = { type: "image/png" };
  const text = { type: "text/plain" };
  assert.equal(isMediaType("video/webm"), true);
  assert.equal(isMediaType("application/pdf"), false);
  assert.match(mediaDraftIssue([text], "", 0, false) ?? "", /image ou une vidéo/);
  assert.equal(mediaDraftIssue([image, text], "", 0, false), null);
  assert.match(mediaDraftIssue(Array.from({ length: MEDIA_FILES_MAX + 1 }, () => image), "", 0, false) ?? "", /au plus/);
  assert.match(mediaDraftIssue([image], "x".repeat(101), 0, false) ?? "", /titre/i);
  assert.equal(mediaDraftIssue([image], "", 0, true), TAG_REQUIRED);
  assert.equal(mediaDraftIssue([image], "", 1, true), null);
});

test("the forward dialog masks a spoiler it previews", () => {
  const dialog = source("../src/components/ForwardMessageModal.svelte");
  assert.match(
    dialog,
    /forwardPreview\(message\.content, "spoiler" in message && message\.spoiler === true, message\.forwarded, 160, names\) \?\? messageExcerpt\(\$app, message, 160\)/,
  );
  assert.doesNotMatch(dialog, /message\.forwarded\.content/);
  assert.doesNotMatch(dialog, /plainExcerpt/);
  assert.doesNotMatch(plainExcerpt("||La fin du film|| et la suite", 160), /La fin du film/);
  const snapshot = (content: string, spoiler?: boolean): ForwardedMessage => ({
    kind: "channel",
    channel_id: "2",
    message_id: "3",
    author_name: "alice",
    content,
    attachment_count: 0,
    ...(spoiler === undefined ? {} : { spoiler }),
  });
  for (const content of HOSTILE) {
    assert.equal(forwardPreview("", false, snapshot(content, true)), "Spoiler");
    assert.equal(forwardPreview("", true, snapshot(content, true)), null);
    assert.equal(forwardPreview("", true, snapshot(content)), null);
    assert.equal(forwardPreview("un commentaire", false, snapshot(content, true)), null);
    assert.equal(forwardPreview("", false, snapshot("voir <#7> et <#8>"), 160, new Map([["7", "général"]])), "voir #général et #salon inaccessible");
    assert.equal(forwardPreview("", false, snapshot("voir <#7>")), "voir #salon inaccessible");
  }
  assert.equal(forwardPreview("", false, snapshot("La fin du film")), "La fin du film");
  assert.equal(forwardPreview("", false, snapshot("La fin du film", false)), "La fin du film");
  assert.equal(forwardPreview("", false, null), null);
  assert.equal(forwardPreview("", false, undefined), null);
});

const HOSTILE: readonly string[] = [
  "```\nle héros meurt\n``` ||| la fin",
  "Intro\n# Le héros meurt\n-# Paul trahit\n> tout le monde\n>\n- fin",
  "le héros meurt ||||",
  "le héros meurt |",
  "|",
  "# le héros meurt |",
  "a\r# le héros meurt\r\n> c",
  "\\| \\` \\# le héros meurt \\\\",
  "||à moitié|| voilé `||` le héros meurt ||",
  "**le héros meurt** __x__ ~~y~~ *z* _w_",
  "<@1> <#2> <@&3> @everyone https://example.org/le-heros-meurt [le héros meurt](https://example.org)",
  "  le héros meurt  ",
  "> le héros meurt\n```",
  "||",
  ":fin: <:fin:123> le héros meurt",
];

function fragments(seed: number, count: number): string[] {
  const pieces = ["|", "||", "`", "```", "\\", "\n", "# ", "-# ", "> ", "- ", "*", "_", "~~", "<@1>", "[x](https://example.org)", " ", "é"];
  const made: string[] = [];
  let state = seed;
  for (let index = 0; index < count; index += 1) {
    let text = "";
    const length = 1 + (state % 9);
    for (let step = 0; step < length; step += 1) {
      state = (state * 1103515245 + 12345) % 2147483648;
      text += pieces[state % pieces.length];
      if (state % 3 === 0) {
        text += "canari";
      }
    }
    made.push(`${text}canari`);
  }
  return made;
}

test("a forwarded spoiler is veiled by its flag: no text of it is parsed or rendered while hidden", () => {
  const inputs = [...HOSTILE, ...fragments(58, 400)];
  for (const content of inputs) {
    assert.deepEqual(veiledBlocks(content, true), [], JSON.stringify(content));
    assert.equal(veiledExcerpt(content, true, 300), "Spoiler");
    assert.deepEqual(
      JSON.parse(JSON.stringify(veiledBlocks(content, false))),
      JSON.parse(JSON.stringify(parseMessage(content, PLAIN_CONTEXT).blocks)),
    );
  }
  assert.deepEqual(veiledBlocks("", false), []);
  assert.equal(veiledExcerpt("la fin", false, 300), "la fin");
  const rich = source("../src/components/RichMessage.svelte");
  assert.match(
    rich,
    /const forwardHidden = \$derived\(\s*spoilerHidden\(!veiled && forwarded\?\.spoiler === true, forwardUnveiled, \$display\.chat\.spoilers\),\s*\);/,
  );
  assert.match(rich, /const forwardedBlocks = \$derived\(forwarded === null \? \[\] : veiledBlocks\(forwarded\.content, forwardHidden, context\.channels\)\);/);
  assert.equal(rich.match(/forwarded\.content/g)?.length, 1);
  assert.match(
    rich,
    /\{#if forwardHidden\}\s*\{@render veil\("forward-veil", "Spoiler : afficher le message transféré", \(shown\) => \(forwardUnveiled = shown\)\)\}\s*\{:else if forwardedBlocks\.length > 0\}/,
  );
  assert.match(rich, /\{#if forwarded && !hidden\}/);
  assert.match(rich, /disabled=\{\$display\.chat\.spoilers === "never"\}\s*onclick=\{\(\) => reveal\(true\)\}\s*onpointerenter=\{\(\) => reveal\(\$display\.chat\.spoilers === "hover"\)\}/);
});

test("nothing a veiled message carries is drawn beside its veil", () => {
  const rich = source("../src/components/RichMessage.svelte");
  assert.match(rich, /\{#if extra && !hidden\}\s*\{@render extra\(absent\)\}/);
  assert.match(rich, /\{#if activityIds\.length > 0 && !hidden\}/);
  assert.match(rich, /\{#if gameResultIds\.length > 0 && !hidden\}/);
  assert.doesNotMatch(rich, /\{#if extra\}/);
});

test("text to speech, thread names and moderation cards keep a spoiler veiled", () => {
  const reader = source("../src/lib/tts.ts");
  assert.match(reader, /const hidden = spoilerHidden\(message\.spoiler === true, false, displayNow\(\)\.chat\.spoilers\);/);
  assert.match(reader, /const content = veiledExcerpt\(message\.content, hidden, SPOKEN_LIMIT\)\.trim\(\);/);
  assert.doesNotMatch(reader, /plainExcerpt/);
  assert.match(
    source("../src/components/ThreadPanel.svelte"),
    /defaultThreadName\(starter\.spoiler === true \? "" : starter\.content\)/,
  );
  const quote = source("../src/components/SpoilerQuote.svelte");
  assert.match(quote, /const hidden = \$derived\(spoilerHidden\(veiled, revealed, \$display\.chat\.spoilers\)\);/);
  assert.match(quote, /\{#if hidden\}\s*<button[\s\S]*?\{:else if content !== ""\}\s*<blockquote data-testid=\{testid\}>\{content\}<\/blockquote>\s*\{\/if\}/);
  assert.equal(quote.match(/\{content\}/g)?.length, 1);
  const alert = source("../src/components/AutomodAlertCard.svelte");
  assert.match(
    alert,
    /\{#if content !== "" \|\| \(veiled && matched !== null\)\}\s*<SpoilerQuote \{content\} \{veiled\} bind:revealed testid="automod-alert-excerpt" \/>/,
  );
  assert.match(alert, /const hidden = \$derived\(spoilerHidden\(veiled, revealed, \$display\.chat\.spoilers\)\);/);
  assert.match(alert, /\{matched === null \|\| hidden \? "" : ` · \$\{matched\}`\}/);
  assert.equal(alert.match(/alert\.matched/g)?.length, 1);
  assert.doesNotMatch(alert, /<blockquote>/);
  assert.match(source("../src/components/GuildMessage.svelte"), /import\("\.\/AutomodAlertCard\.svelte"\) then loaded\}\s*<loaded\.default\s+alert=\{message\.automod\}[^>]*?veiled=\{message\.spoiler === true\}\s*\/>/);
  const reports = source("../src/components/GuildReports.svelte");
  assert.match(
    reports,
    /<SpoilerQuote content=\{report\.message_content\} veiled=\{report\.message_spoiler === true\} testid="report-excerpt" \/>/,
  );
  assert.doesNotMatch(reports, /<blockquote>/);
  const admin = source("../src/components/AdminPanel.svelte");
  assert.match(
    admin,
    /<SpoilerQuote content=\{report\.message_content\} veiled=\{report\.message_spoiler === true\} testid="admin-report-excerpt" \/>/,
  );
  assert.doesNotMatch(admin, /<blockquote>/);
});

test("a channel archive keeps a spoiler message folded and never quotes it in a reply", () => {
  const message: ArchiveMessage = {
    id: "4194304000",
    author: "alice",
    content: "# Le héros meurt\n||| fin",
    edited: false,
    pinned: false,
    reply: null,
    replyMissing: false,
    attachments: [
      { id: "9", filename: "fin.png", contentType: "image/png", size: 2048, reference: "https://rcord.example/api/v1/attachments/9", spoiler: true, dataUri: null },
    ],
    reactions: [{ emoji: "👍", count: 1 }],
    spoiler: true,
  };
  const html = htmlMessages([message]);
  const folded = html.slice(html.indexOf('<details class="veil">'), html.indexOf("</details>"));
  assert.match(folded, /^<details class="veil"><summary>Spoiler : afficher le message<\/summary><div class="body">/);
  assert.match(folded, /Le héros meurt/);
  assert.match(folded, /fin\.png/);
  assert.doesNotMatch(html.replace(folded, ""), /héros|fin\.png/);
  assert.match(html, /<\/details><p class="reactions">/);
  const markdown = markdownMessages([message]);
  const start = markdown.indexOf("<details><summary>Spoiler</summary>\n\n");
  const end = markdown.indexOf("\n\n</details>");
  assert.ok(start > 0 && end > start, markdown);
  assert.doesNotMatch(markdown.slice(0, start) + markdown.slice(end), /héros|fin\.png/);
  assert.match(markdown.slice(start, end), /# Le héros meurt\n\|\|\| fin\n- 📎 \[fin\.png\]/);
  const open = { ...message, spoiler: false, attachments: message.attachments.map((file) => ({ ...file, spoiler: false })) };
  assert.doesNotMatch(htmlMessages([open]), /<details/);
  assert.doesNotMatch(markdownMessages([open]), /<details/);
  assert.doesNotMatch(htmlMessages([{ ...message, content: "", attachments: [] }]), /<details/);
  const dialog = source("../src/components/ExportModal.svelte");
  assert.match(dialog, /excerpt: "spoiler" in raw && raw\.spoiler === true \? "Spoiler" : archiveExcerpt\(editableContent\(\$app, raw\)\),/);
  assert.match(dialog, /spoiler: "spoiler" in raw && raw\.spoiler === true,\n    \};/);
  const json = source("../src/components/guild/GuildExport.svelte");
  assert.match(json, /spoiler: message\.spoiler === true,/);
  assert.match(json, /spoiler: attachment\.spoiler === true,/);
});

test("a file marked spoiler keeps its name folded in the archive of a plain message", () => {
  const message: ArchiveMessage = {
    id: "4194304001",
    author: "bob",
    content: "",
    edited: false,
    pinned: false,
    reply: null,
    replyMissing: false,
    attachments: [
      { id: "11", filename: "mort-du-heros.png", contentType: "image/png", size: 2048, reference: "https://rcord.example/api/v1/attachments/11", spoiler: true, dataUri: "data:image/png;base64,iVBORw0KGgo=" },
      { id: "12", filename: "plan.pdf", contentType: "application/pdf", size: 1024, reference: "https://rcord.example/api/v1/attachments/12", spoiler: false, dataUri: null },
      { id: "13", filename: "fin-cachee.txt", contentType: "text/plain", size: 10, reference: "https://rcord.example/api/v1/attachments/13", spoiler: true, dataUri: null },
    ],
    reactions: [],
    spoiler: false,
  };
  const html = htmlMessages([message]);
  const htmlFolds = html.match(/<details class="veil"><summary>Spoiler : afficher le fichier<\/summary>[\s\S]*?<\/details>/g) ?? [];
  assert.equal(htmlFolds.length, 2, html);
  assert.ok(htmlFolds[0].includes("mort-du-heros.png") && htmlFolds[1].includes("fin-cachee.txt"), html);
  const htmlOutside = htmlFolds.reduce((rest, fold) => rest.replace(fold, ""), html);
  assert.doesNotMatch(htmlOutside, /mort-du-heros|fin-cachee/);
  assert.match(htmlOutside, /plan\.pdf/);
  const markdown = markdownMessages([message]);
  const markdownFolds = markdown.match(/<details><summary>Spoiler : afficher le fichier<\/summary>\n\n[\s\S]*?\n\n<\/details>/g) ?? [];
  assert.equal(markdownFolds.length, 2, markdown);
  const markdownOutside = markdownFolds.reduce((rest, fold) => rest.replace(fold, ""), markdown);
  assert.doesNotMatch(markdownOutside, /mort-du-heros|fin-cachee/);
  assert.match(markdownOutside, /plan\.pdf/);
  const veiled = { ...message, spoiler: true };
  assert.doesNotMatch(htmlMessages([veiled]), /afficher le fichier/);
  assert.doesNotMatch(markdownMessages([veiled]), /afficher le fichier/);
});

test("a forwarded spoiler snapshot stays under one veil despite code fences and pipes", () => {
  const snapshot = "||\\`\\`\\`\nle héros meurt\n\\`\\`\\` \\|\\|\\| la fin||";
  const parsed = JSON.parse(JSON.stringify(parseMessage(snapshot, PLAIN_CONTEXT).blocks));
  assert.deepEqual(parsed, [
    {
      kind: "paragraph",
      children: [{ kind: "spoiler", id: 1, children: [{ kind: "text", text: "```\nle héros meurt\n``` ||| la fin" }] }],
    },
  ]);
  assert.doesNotMatch(plainExcerpt(snapshot, 160), /héros|la fin/);
  const tail = JSON.parse(JSON.stringify(parseMessage("||le héros meurt\\||", PLAIN_CONTEXT).blocks));
  assert.deepEqual(tail, [{ kind: "paragraph", children: [{ kind: "spoiler", id: 1, children: [{ kind: "text", text: "le héros meurt\\" }] }] }]);
  const piped = JSON.parse(JSON.stringify(parseMessage("||la fin \\|\\| ||", PLAIN_CONTEXT).blocks));
  assert.deepEqual(piped, [{ kind: "paragraph", children: [{ kind: "spoiler", id: 1, children: [{ kind: "text", text: "la fin || " }] }] }]);
  assert.equal(plainExcerpt("||la fin \\|\\| ||", 160), "[spoiler]");
});

test("a failed or canceled entry gives back its whole text so the author can schedule it again", () => {
  const drawer = source("../src/components/ScheduledDrawer.svelte");
  const copier = drawer.slice(drawer.indexOf("async function copyText("), drawer.indexOf("function jump("));
  assert.match(copier, /navigator\.clipboard\.writeText\(scheduledText\(\$app, entry\)\)/);
  assert.match(copier, /catch \{\s*errors = \{ \.\.\.rest, \[entry\.id\]: "Copie refusée par le navigateur\." \};/);
  const settled = drawer.slice(drawer.indexOf('{:else if entry.status !== "sending"}'), drawer.indexOf('data-testid="scheduled-remove"'));
  assert.match(
    settled,
    /\{#if entry\.status !== "sent" && entry\.content\.trim\(\) !== ""\}\s*<button type="button" class="button-quiet small" data-testid="scheduled-copy" onclick=\{\(\) => void copyText\(entry\)\}>/,
  );
  assert.doesNotMatch(settled, /disabled=\{[^}]*\}\s*data-testid="scheduled-copy"/);
});

function savedViewKeepsSpoilers(saved: string): void {
  assert.match(saved, /\{@const spoiled = "spoiler" in message && message\.spoiler === true\}/);
  assert.match(saved, /\{@const hiddenFile = file !== null && \(spoiled \|\| file\.spoiler === true\)\}/);
  assert.match(saved, /\{hiddenFile \? "Fichier masqué" : file\.filename\}/);
  assert.match(saved, /file === null \? "ce message" : hiddenFile \? "ce fichier" : file\.filename/);
  const start = saved.indexOf("<RichMessage");
  assert.match(saved.slice(start, saved.indexOf("/>", start)), /veiled=\{spoiled\}/);
  assert.doesNotMatch(saved, /\{file\.filename\}<\/span>/);
}

test("a bookmarked spoiler stays veiled in the saved view and its file is not named", () => {
  savedViewKeepsSpoilers(source("../src/components/SavedMessages.svelte"));
  const attachments = source("../src/components/MessageAttachments.svelte");
  assert.match(attachments, /`Retirer \$\{veiled\(attachment\) \? "le fichier masqué" : attachment\.filename\} des signets`/);
  assert.match(attachments, /`Ajouter le fichier \$\{veiled\(attachment\) \? "masqué" : attachment\.filename\} aux signets`/);
});

test("an excerpt never names a lone spoiler file, as the message itself hides it", () => {
  assert.equal(filesExcerpt([{ filename: "fin-du-film.png", spoiler: true }]), "📎 Spoiler");
  assert.equal(filesExcerpt([{ filename: "affiche.png", spoiler: false }]), "📎 affiche.png");
  assert.equal(filesExcerpt([{ filename: "affiche.png" }]), "📎 affiche.png");
  assert.equal(filesExcerpt([{ filename: "a.png", spoiler: true }, { filename: "b.png" }]), "📎 2 fichiers");
  assert.equal(filesExcerpt([]), "");
  const store = source("../src/lib/store.ts");
  const excerpt = store.slice(store.indexOf("export function messageExcerpt("), store.indexOf("export function editableContent("));
  assert.match(excerpt, /return filesExcerpt\(files\);\s*\}/);
  assert.doesNotMatch(excerpt, /files\[0\]\.filename/);
});

test("refusals of scheduling and media posts are explained by their own code, and slowmode by its delay", () => {
  const store = source("../src/lib/store.ts");
  const explainer = store.slice(store.indexOf("export function explain("), store.indexOf("export async function run<T>("));
  assert.match(explainer, /CODE_FAILURES\[failure\.code \?\? 0\] \?\?\s*overrides\[failure\.code \?\? 0\] \?\?\s*overrides\[failure\.status\] \?\?/);
  assert.match(explainer, /failure\.retryAfter === null \? STATUS_MESSAGES\[failure\.status\] : undefined/);
  assert.match(source("../src/lib/scheduled.ts"), /attempt\(task, SCHEDULE_REFUSALS\)/);
  assert.match(source("../src/lib/forum.ts"), /\}, FORUM_REFUSALS\);/);
});

test("an empty gallery announces its state outside the list of posts", () => {
  const gallery = source("../src/components/MediaGalleryView.svelte");
  assert.match(gallery, /role=\{ordered\.length > 0 \? "list" : undefined\}/);
  const after = gallery.indexOf("{#if $forum.failed && !$forum.loading}");
  assert.ok(after > gallery.indexOf('data-testid="media-grid"'));
  const list = gallery.slice(gallery.indexOf('data-testid="media-grid"'), after);
  assert.doesNotMatch(list, /role="status"/);
  assert.doesNotMatch(list, /role="alert"/);
  assert.match(gallery, /\{:else if ordered\.length === 0\}\s*<p class="empty" role="status" data-testid="media-empty">/);
});

test("a gallery that fails to load says so and offers a retry instead of claiming to be empty", () => {
  const gallery = source("../src/components/MediaGalleryView.svelte");
  assert.match(
    gallery,
    /\{#if \$forum\.failed && !\$forum\.loading\}\s*<div class="ui-alert danger load-failed" role="alert" data-testid="media-load-error">/,
  );
  assert.match(gallery, /data-testid="media-retry" onclick=\{retry\}>Réessayer<\/button>/);
  const forum = source("../src/lib/forum.ts");
  const loader = forum.slice(forum.indexOf("export async function loadPosts("), forum.indexOf("export function setFilter("));
  assert.match(
    loader,
    /if \(page === undefined\) \{\s*return append\s*\? \{ \.\.\.value, loading: false, failed: true \}\s*: \{ \.\.\.value, posts: \[\], total: 0, hasMore: false, loading: false, failed: true \};/,
  );
  assert.match(loader, /loading: false,\s*failed: false,\s*\};/);
});

test("each picked media can be marked spoiler and the flag reaches its upload", () => {
  const gallery = source("../src/components/MediaGalleryView.svelte");
  assert.match(gallery, /\{#if drafts\.length > 0\}\s*<div class="picked-list" role="list" aria-label="Fichiers choisis">/);
  assert.match(gallery, /\{\/each\}\s*<\/div>\s*\{\/if\}\s*\{#if drafts\.length < MEDIA_FILES_MAX\}\s*<button type="button" class="add-media"/);
  assert.match(gallery, /class:veiled=\{draft\.spoiler \|\| spoilerChannel\}/);
  assert.match(gallery, /aria-label=\{`Marquer \$\{draft\.file\.name\} comme spoiler`\}\s*data-testid="media-draft-spoiler"/);
  assert.match(gallery, /drafts\.map\(\(draft\) => draft\.file\),\s*drafts\.map\(\(draft\) => draft\.spoiler\),/);
  const forum = source("../src/lib/forum.ts");
  assert.match(forum, /uploadFile\(\{ channelId \}, file, \(\) => undefined, null, spoilers\[index\] === true\)/);
});

test("forum and media channels take a slowmode from Modifier le salon", () => {
  const edit = source("../src/components/ChannelEdit.svelte");
  assert.match(edit, /const takesSlowmode = \$derived\(kind === "text" \|\| kind === "forum" \|\| kind === "media"\);/);
  assert.match(edit, /if \(takesSlowmode\) \{\s*const seconds = boundedSetting\(slowmode, SLOWMODE_MAX\);/);
  assert.match(edit, /\{#if takesSlowmode\}\s*<label class="entry">\s*Mode lent/);
  assert.match(edit, /Délai minimal entre deux publications ou réponses d'un même membre\./);
});

test("a spoiler message received live stays veiled", () => {
  const store = source("../src/lib/store.ts");
  const reader = store.slice(store.indexOf("function readMessage("), store.indexOf("function chatExtras("));
  assert.match(reader, /spoiler: payload\.spoiler === true \|\| undefined,/);
  assert.match(source("../src/components/GuildMessage.svelte"), /veiled=\{message\.spoiler === true\}/);
});

test("a veiled attachment is named from its visible Spoiler pill first", () => {
  const files = source("../src/components/MessageAttachments.svelte");
  assert.match(files, /"Spoiler : pièce jointe masquée par vos réglages"/);
  assert.match(files, /"Spoiler : afficher la pièce jointe masquée"/);
  assert.doesNotMatch(files, /\(spoiler\)"/);
});
