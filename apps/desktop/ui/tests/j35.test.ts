import assert from "node:assert/strict";
import test from "node:test";
import {
  AXIS_LOCK_PX,
  DRAWER_TRIGGER_PX,
  EDGE_ZONE_PX,
  REPLY_MAX_PX,
  REPLY_TRIGGER_PX,
  drawerIntent,
  lockAxis,
  messageIdOf,
  replyOffset,
  replyProgress,
  replyTriggered,
  settleAxis,
} from "../src/lib/mobileGestures.ts";
import { LIGHT_IMAGE_BYTES, embedsHeld, heldBack, loadLabel, megabytes } from "../src/lib/dataSaver.ts";
import { SAVER_FLOOR_BPS, scaledBitrate } from "../src/lib/videoSaver.ts";
import {
  TEMPLATE_MAX_BYTES,
  channelGlyph,
  readTemplate,
  templateFileName,
} from "../src/lib/templatePreview.ts";
import { feedSource, feedStatus } from "../src/lib/feedSources.ts";

test("a horizontal swipe is told apart from a vertical scroll before it counts", () => {
  const start = { x: 100, y: 300 };
  assert.equal(lockAxis(start, { x: 100 + AXIS_LOCK_PX - 1, y: 302 }), "pending");
  assert.equal(lockAxis(start, { x: 140, y: 310 }), "horizontal");
  assert.equal(lockAxis(start, { x: 120, y: 330 }), "vertical");
  assert.equal(lockAxis(start, { x: 130, y: 320 }), "vertical", "a diagonal scroll stays a scroll");
  assert.equal(settleAxis("vertical", start, { x: 400, y: 300 }), "vertical", "the first lock wins");
  assert.equal(settleAxis("pending", start, { x: 160, y: 300 }), "horizontal");
});

test("swipe to reply follows the finger, resists past the threshold and only fires when crossed", () => {
  assert.equal(replyOffset("vertical", 200), 0);
  assert.equal(replyOffset("horizontal", -50), 0);
  assert.equal(replyOffset("horizontal", 40), 40);
  assert.ok(replyOffset("horizontal", 400) <= REPLY_MAX_PX);
  assert.ok(replyOffset("horizontal", REPLY_TRIGGER_PX + 20) < REPLY_TRIGGER_PX + 20);
  assert.equal(replyProgress("horizontal", REPLY_TRIGGER_PX / 2), 0.5);
  assert.equal(replyProgress("horizontal", REPLY_TRIGGER_PX * 3), 1);
  assert.equal(replyTriggered("horizontal", REPLY_TRIGGER_PX - 1), false);
  assert.equal(replyTriggered("horizontal", REPLY_TRIGGER_PX), true);
  assert.equal(replyTriggered("vertical", REPLY_TRIGGER_PX * 2), false);
  assert.equal(messageIdOf("message-123456"), "123456");
  assert.equal(messageIdOf("message-abc"), null);
});

test("the channel drawer opens from the left edge and closes with a swipe to the left", () => {
  const edge = { x: EDGE_ZONE_PX - 4, y: 400 };
  assert.equal(drawerIntent(false, edge, { x: edge.x + DRAWER_TRIGGER_PX, y: 410 }, "horizontal"), "open");
  assert.equal(drawerIntent(false, { x: 200, y: 400 }, { x: 400, y: 400 }, "horizontal"), null);
  assert.equal(drawerIntent(false, edge, { x: edge.x + DRAWER_TRIGGER_PX, y: 400 }, "vertical"), null);
  assert.equal(drawerIntent(false, edge, { x: edge.x + 20, y: 400 }, "horizontal"), null);
  assert.equal(drawerIntent(true, { x: 260, y: 300 }, { x: 260 - DRAWER_TRIGGER_PX, y: 300 }, "horizontal"), "close");
  assert.equal(drawerIntent(true, { x: 260, y: 300 }, { x: 250, y: 300 }, "horizontal"), null);
});

test("data saver holds back heavy media, GIFs and previews but keeps light images", () => {
  assert.equal(heldBack(false, "video", "video/mp4", 50_000_000), false);
  assert.equal(heldBack(true, "video", "video/mp4", 10), true);
  assert.equal(heldBack(true, "image", "image/gif", 10), true);
  assert.equal(heldBack(true, "image", "image/png", LIGHT_IMAGE_BYTES), false);
  assert.equal(heldBack(true, "image", "image/png", LIGHT_IMAGE_BYTES + 1), true);
  assert.equal(heldBack(true, "file", "application/pdf", 9_999_999), false);
  assert.equal(megabytes(1_572_864), "1,5 Mo");
  assert.equal(megabytes(10), "< 0,1 Mo");
  assert.equal(megabytes(Number.NaN), "< 0,1 Mo");
  assert.equal(loadLabel(3 * 1024 * 1024), "Cliquer pour charger · 3,0 Mo");
  assert.equal(embedsHeld(true, false), true);
  assert.equal(embedsHeld(true, true), false);
  assert.equal(embedsHeld(false, false), false);
  assert.equal(scaledBitrate(2_500_000, true), 1_000_000);
  assert.equal(scaledBitrate(300_000, true), SAVER_FLOOR_BPS);
  assert.equal(scaledBitrate(2_500_000, false), 2_500_000);
});

function template(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    format: "rcord_template_v1",
    guild: { name: "Club", description: "Un club" },
    roles: [{ id: "2", name: "Modo", color: 3447003, permissions: 0 }],
    channels: [
      { id: "10", name: "Infos", kind: "category", position: 0 },
      { id: "11", name: "général", kind: "text", parent_id: "10", position: 1 },
      { id: "12", name: "Scène", kind: "stage", parent_id: "10", position: 2 },
      { id: "13", name: "accueil", kind: "text", position: 0 },
    ],
    automod_rules: [{ name: "a" }],
    automations: [],
    ...overrides,
  };
}

test("a template preview groups channels by category and counts what will be created", () => {
  const reading = readTemplate(JSON.stringify(template()));
  assert.ok("preview" in reading);
  const { preview } = reading;
  assert.equal(preview.name, "Club");
  assert.equal(preview.categories.length, 2);
  assert.equal(preview.categories[0].name, null);
  assert.deepEqual(preview.categories[0].channels.map((channel) => channel.name), ["accueil"]);
  assert.equal(preview.categories[1].name, "Infos");
  assert.deepEqual(preview.categories[1].channels.map((channel) => channel.kind), ["text", "stage"]);
  assert.deepEqual(preview.counts, { channels: 3, roles: 1, automod: 1, automations: 0 });
  assert.equal(channelGlyph("stage"), "radio");
  assert.equal(channelGlyph("text"), "hash");
});

test("a template preview refuses foreign, broken or oversized files", () => {
  assert.ok("error" in readTemplate("{"));
  assert.ok("error" in readTemplate(JSON.stringify({ format: "other", guild: { name: "x" } })));
  assert.ok("error" in readTemplate(JSON.stringify(template({ guild: { name: "" } }))));
  const dangling = template();
  (dangling.channels as Record<string, unknown>[])[1].parent_id = "99";
  assert.ok("error" in readTemplate(JSON.stringify(dangling)));
  const unknownKind = template();
  (unknownKind.channels as Record<string, unknown>[])[1].kind = "announcement";
  assert.ok("error" in readTemplate(JSON.stringify(unknownKind)));
  const twins = template();
  (twins.channels as Record<string, unknown>[])[2].id = "11";
  assert.ok("error" in readTemplate(JSON.stringify(twins)));
  const huge = JSON.stringify(template({ guild: { name: "X", description: "y".repeat(TEMPLATE_MAX_BYTES) } }));
  const refused = readTemplate(huge);
  assert.ok("error" in refused && refused.error.includes("512"));
  assert.equal(
    templateFileName("Club des Élèves !", new Date("2026-11-27T10:00:00Z")),
    "club-des-eleves-2026-11-27.rcord-template.json",
  );
  assert.equal(templateFileName("***", new Date("2026-11-27T10:00:00Z")), "serveur-2026-11-27.rcord-template.json");
});

test("a GitHub repository becomes its official Atom feed and only https feeds are accepted", () => {
  assert.deepEqual(feedSource("https://github.com/rust-lang/rust", "releases"), {
    kind: "github",
    url: "https://github.com/rust-lang/rust/releases.atom",
    repository: "rust-lang/rust",
  });
  assert.equal(
    feedSource("https://github.com/o/r.git/tree/main", "commits").kind === "github" &&
      (feedSource("https://github.com/o/r.git/tree/main", "commits") as { url: string }).url,
    "https://github.com/o/r/commits.atom",
  );
  assert.equal(feedSource("https://blog.example/feed.xml#top", "releases").kind, "rss");
  assert.equal(feedSource("http://127.0.0.1/feed", "releases").kind, "invalid");
  assert.equal(feedSource("https://github.com/solo", "releases").kind, "invalid");
  assert.equal(feedSource("", "releases").kind, "invalid");
  assert.equal(feedStatus({ disabled: false, error_count: 0 }), "Actif");
  assert.equal(feedStatus({ disabled: false, error_count: 2 }), "2 échecs récents");
  assert.equal(feedStatus({ disabled: true, error_count: 10, last_error: "500" }), "Désactivé : 500");
});
