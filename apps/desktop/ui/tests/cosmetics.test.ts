import assert from "node:assert/strict";
import { test } from "node:test";
import {
  ACCENT_PROPERTIES,
  READABLE_CONTRAST,
  accentTokens,
  contrast,
  hexOf,
  isAccent,
  parseColor,
  parseHex,
  readableOn,
  rgbOf,
  solidFill,
  textOn,
} from "../src/lib/accent.ts";
import { downsample, decodeWaveform, encodeWaveform, formatClock } from "../src/lib/voiceNote.ts";
import { DRAFTS_MAX, loadDraft, readBook, saveDraft, withDraft } from "../src/lib/drafts.ts";
import type { DraftStore } from "../src/lib/drafts.ts";
import { customToken, emojiQuery, findCustom, searchCustom, usableEmojis } from "../src/lib/emoji.ts";
import { searchStandard, standardEmoji } from "../src/lib/emojiCatalog.ts";
import { PLAIN_CONTEXT, parseMessage, plainExcerpt, tokenizeEmojis } from "../src/lib/markdown.ts";

const SURFACES = [
  [29, 33, 42],
  [18, 18, 25],
  [9, 28, 39],
  [30, 15, 21],
  [13, 30, 22],
  [255, 255, 255],
] as const;

function rgb(css: string): readonly [number, number, number] {
  const parsed = parseColor(css);
  assert.ok(parsed !== null, css);
  return parsed;
}

test("custom accent colours always keep readable text and buttons", () => {
  for (const value of [0x000000, 0xffffff, 0xffff00, 0x6366f1, 0x10b981, 0x0000ff, 0x808080, 0xff00ff]) {
    for (const surface of SURFACES) {
      const tokens = accentTokens(value, surface);
      assert.deepEqual(Object.keys(tokens), ACCENT_PROPERTIES);
      assert.ok(contrast(rgb(tokens["--rcord-text-accent"]), surface) >= READABLE_CONTRAST, `${hexOf(value)} text`);
      assert.ok(
        contrast(rgb(tokens["--rcord-text-on-accent"]), rgb(tokens["--rcord-accent"])) >= READABLE_CONTRAST,
        `${hexOf(value)} button`,
      );
    }
  }
  assert.equal(hexOf(0x0a0b0c), "#0a0b0c");
  assert.equal(parseHex("#7C3AED"), 0x7c3aed);
  assert.equal(parseHex("7c3aed"), 0x7c3aed);
  assert.equal(parseHex("#7c3ae"), null);
  assert.deepEqual(rgbOf(0x102030), [16, 32, 48]);
  assert.deepEqual(parseColor(" rgb(1, 2, 3) "), [1, 2, 3]);
  assert.equal(parseColor("bleu"), null);
  assert.ok(isAccent(0xffffff) && !isAccent(0x1000000) && !isAccent(1.5) && !isAccent("1"));
  assert.ok(contrast(readableOn([99, 102, 241], [29, 33, 42]), [29, 33, 42]) >= READABLE_CONTRAST);
  assert.deepEqual(textOn([255, 255, 0]), [17, 19, 24]);
  assert.deepEqual(solidFill([79, 70, 229]), [79, 70, 229]);
});

test("waveforms round-trip through base64 and are downsampled to their peaks", () => {
  const levels = [0, 0.25, 0.5, 1, 0.1];
  const encoded = encodeWaveform(levels);
  assert.equal(encoded, Buffer.from([0, 64, 128, 255, 26]).toString("base64"));
  const decoded = decodeWaveform(encoded);
  assert.equal(decoded.length, levels.length);
  decoded.forEach((value, index) => assert.ok(Math.abs(value - levels[index]) < 0.01));
  assert.deepEqual(decodeWaveform("pas du base64"), []);
  assert.deepEqual(decodeWaveform(null), []);
  assert.deepEqual(downsample([0.1, 0.9, 0.2, 0.3, 0.8, 0.4], 3), [0.9, 0.3, 0.8]);
  assert.deepEqual(downsample([0.5], 4), [0.5, 0.5, 0.5, 0.5]);
  assert.deepEqual(downsample([], 4), []);
  assert.ok(encodeWaveform(downsample(Array.from({ length: 900 }, () => 0.5), 64)).length <= 344);
  assert.equal(formatClock(65_400), "1:05");
  assert.equal(formatClock(0), "0:00");
});

test("drafts are kept per user and conversation, trimmed and bounded", () => {
  const memory = new Map<string, string>();
  const store: DraftStore = {
    getItem: (key) => memory.get(key) ?? null,
    setItem: (key, value) => void memory.set(key, value),
    removeItem: (key) => void memory.delete(key),
  };
  saveDraft("1", "channel:5", "bonjour", store);
  saveDraft("1", "dm:9", "salut", store);
  saveDraft("2", "channel:5", "autre compte", store);
  assert.equal(loadDraft("1", "channel:5", store), "bonjour");
  assert.equal(loadDraft("1", "dm:9", store), "salut");
  assert.equal(loadDraft("2", "channel:5", store), "autre compte");
  assert.equal(loadDraft("1", "channel:6", store), "");
  saveDraft("1", "channel:5", "   ", store);
  assert.equal(loadDraft("1", "channel:5", store), "");
  saveDraft("1", "dm:9", "", store);
  assert.equal(memory.has("rcord.drafts.1"), false);
  let book = {};
  for (let index = 0; index <= DRAFTS_MAX; index += 1) {
    book = withDraft(book, `channel:${index}`, "x", index);
  }
  assert.equal(Object.keys(book).length, DRAFTS_MAX);
  assert.equal("channel:0" in book, false);
  assert.deepEqual(readBook("{cassé"), {});
  assert.deepEqual(readBook(JSON.stringify({ a: { text: 3, at: 1 }, b: { text: "ok", at: 2 } })), {
    b: { text: "ok", at: 2 },
  });
  assert.equal(loadDraft("1", "x", null), "");
});

test("emoji shortcodes are found, ranked and turned into tokens outside code", () => {
  const guild = { id: "10", name: "HQ", owner_id: "1" };
  const annex = { id: "20", name: "Annexe", owner_id: "2" };
  const wave = { id: "100", guild_id: "10", name: "wave", creator_id: "1", animated: false, created_at: 1 };
  const dance = { id: "200", guild_id: "20", name: "dance", creator_id: "2", animated: true, created_at: 1 };
  const groups = usableEmojis({ "10": [wave], "20": [dance] }, [guild, annex], "20");
  assert.deepEqual(
    groups.map((group) => group.guild.id),
    ["20", "10"],
  );
  assert.equal(customToken(wave), "<:wave:100>");
  assert.equal(customToken(dance), "<a:dance:200>");
  assert.equal(findCustom(groups, "wave")?.id, "100");
  assert.equal(findCustom(groups, "nope"), null);
  assert.deepEqual(
    searchCustom(groups, "a", 5).map((hit) => hit.emoji.name),
    ["dance", "wave"],
  );
  assert.deepEqual(emojiQuery("salut :wa", 9), { start: 6, query: "wa" });
  assert.equal(emojiQuery("salut :w", 8), null);
  assert.equal(emojiQuery("12:30", 5), null);
  assert.equal(emojiQuery("mot:wa", 6), null);
  assert.equal(emojiQuery(":wa ve", 6), null);
  assert.equal(standardEmoji("thumbsup"), "👍");
  assert.equal(standardEmoji("+1"), "👍");
  assert.equal(standardEmoji("inconnu"), null);
  assert.equal(searchStandard("thumbs", 3)[0]?.char, "👍");
  const resolve = (name: string): string | null => {
    const custom = findCustom(groups, name);
    return custom === null ? standardEmoji(name) : customToken(custom);
  };
  assert.equal(
    tokenizeEmojis("coucou :wave: :fire: `:wave:` <:wave:100> :inconnu: 12:30:45", resolve),
    "coucou <:wave:100> 🔥 `:wave:` <:wave:100> :inconnu: 12:30:45",
  );
});

test("custom emoji tokens render as images and emoji-only messages become jumbo", () => {
  const parsed = parseMessage("salut <:wave:100> et <a:dance:200>", PLAIN_CONTEXT);
  const nodes = parsed.blocks[0]?.kind === "paragraph" ? parsed.blocks[0].children : [];
  assert.deepEqual(
    nodes.filter((node) => node.kind === "emoji"),
    [
      { kind: "emoji", id: "100", name: "wave", animated: false },
      { kind: "emoji", id: "200", name: "dance", animated: true },
    ],
  );
  assert.equal(parsed.emojiOnly, false);
  assert.equal(parseMessage("<:wave:100> <a:dance:200>", PLAIN_CONTEXT).emojiOnly, true);
  assert.equal(parseMessage("🔥 👍🏽 🇫🇷", PLAIN_CONTEXT).emojiOnly, true);
  assert.equal(parseMessage("🔥 ok", PLAIN_CONTEXT).emojiOnly, false);
  assert.equal(parseMessage("<:x:1>", PLAIN_CONTEXT).emojiOnly, false);
  assert.equal(parseMessage("`<:wave:100>`", PLAIN_CONTEXT).emojiOnly, false);
  assert.equal(plainExcerpt("regarde <a:dance:200> !"), "regarde :dance: !");
});
