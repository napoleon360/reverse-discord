import assert from "node:assert/strict";
import test from "node:test";
import { PLAIN_CONTEXT, parseMessage, plainExcerpt, stampText } from "../src/lib/markdown.ts";
import type { InlineNode } from "../src/lib/markdown.ts";
import {
  TIMESTAMP_STYLES,
  formatTimestamp,
  fullTimestamp,
  isoTimestamp,
  readTimestampToken,
  relativeTimestamp,
  timestampToken,
  validUnix,
} from "../src/lib/timestamps.ts";

const MOMENT = 1_782_923_400;
const NOW = MOMENT * 1000;
const UTC = { locale: "fr-FR", timeZone: "UTC" };

function intl(options: Intl.DateTimeFormatOptions, locale = "fr-FR", timeZone = "UTC"): string {
  return new Intl.DateTimeFormat(locale, { ...options, timeZone }).format(new Date(MOMENT * 1000));
}

test("each Discord timestamp style is rendered with Intl in the reader's language and zone", () => {
  assert.deepEqual([...TIMESTAMP_STYLES], ["t", "T", "d", "D", "f", "F", "R"]);
  assert.equal(formatTimestamp(MOMENT, "t", NOW, UTC), intl({ hour: "2-digit", minute: "2-digit" }));
  assert.equal(formatTimestamp(MOMENT, "t", NOW, UTC), "16:30");
  assert.equal(formatTimestamp(MOMENT, "T", NOW, UTC), "16:30:00");
  assert.equal(formatTimestamp(MOMENT, "d", NOW, UTC), "01/07/2026");
  assert.equal(formatTimestamp(MOMENT, "D", NOW, UTC), intl({ day: "numeric", month: "long", year: "numeric" }));
  assert.ok(formatTimestamp(MOMENT, "D", NOW, UTC).includes("juillet 2026"));
  assert.equal(
    formatTimestamp(MOMENT, "f", NOW, UTC),
    intl({ day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit" }),
  );
  const full = formatTimestamp(MOMENT, "F", NOW, UTC);
  assert.ok(full.startsWith("mercredi"), full);
  assert.ok(full.includes("16:30"), full);
  const paris = formatTimestamp(MOMENT, "t", NOW, { locale: "fr-FR", timeZone: "Europe/Paris" });
  assert.equal(paris, "18:30");
  const tokyo = formatTimestamp(MOMENT, "f", NOW, { locale: "en-US", timeZone: "Asia/Tokyo", hour12: true });
  assert.equal(tokyo, intl({ day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit", hour12: true }, "en-US", "Asia/Tokyo"));
  assert.ok(/AM|PM/.test(tokyo), tokyo);
  const tooltip = fullTimestamp(MOMENT, { locale: "fr-FR", timeZone: "Europe/Paris" });
  assert.ok(tooltip.includes("mercredi") && tooltip.includes("18:30:00"), tooltip);
  assert.equal(isoTimestamp(MOMENT), "2026-07-01T16:30:00.000Z");
});

test("relative timestamps speak like Discord and follow the clock", () => {
  assert.equal(relativeTimestamp(MOMENT + 2 * 3_600, NOW, "fr-FR"), "dans 2 heures");
  assert.equal(relativeTimestamp(MOMENT - 5 * 60, NOW, "fr-FR"), "il y a 5 minutes");
  assert.equal(relativeTimestamp(MOMENT - 5 * 60, NOW, "en-US"), "5 minutes ago");
  assert.equal(relativeTimestamp(MOMENT + 3 * 86_400, NOW, "fr-FR"), "dans 3 jours");
  assert.equal(relativeTimestamp(MOMENT - 630, NOW, "fr-FR"), "il y a 11 minutes");
  assert.equal(relativeTimestamp(MOMENT + 630, NOW, "fr-FR"), "dans 11 minutes");
  assert.equal(relativeTimestamp(MOMENT - 50 * 60, NOW, "fr-FR"), "il y a 1 heure");
  assert.equal(relativeTimestamp(MOMENT - 400 * 86_400, NOW, "fr-FR"), "il y a 1 an");
  assert.equal(relativeTimestamp(MOMENT, NOW, "fr-FR"), new Intl.RelativeTimeFormat("fr-FR", { numeric: "auto" }).format(0, "second"));
  const later = NOW + 4 * 60_000;
  assert.equal(formatTimestamp(MOMENT - 60, "R", later, UTC), "il y a 5 minutes");
  assert.equal(formatTimestamp(MOMENT - 60, "R", NOW, UTC), "il y a 1 minute");
});

test("timestamp tokens are bounded and invalid dates never throw", () => {
  assert.equal(timestampToken(MOMENT), `<t:${MOMENT}>`);
  assert.equal(timestampToken(MOMENT, "R"), `<t:${MOMENT}:R>`);
  assert.deepEqual(readTimestampToken(`<t:${MOMENT}:F>`), { seconds: MOMENT, style: "F" });
  assert.deepEqual(readTimestampToken(`<t:${MOMENT}>`), { seconds: MOMENT, style: "f" });
  assert.equal(readTimestampToken(`<t:${MOMENT}:x>`), null);
  assert.equal(readTimestampToken("<t:9999999999999>"), null);
  assert.ok(validUnix(-1));
  assert.ok(!validUnix(1.5));
  assert.equal(formatTimestamp(9_999_999_999_999, "F", NOW, UTC), "date invalide");
  assert.equal(fullTimestamp(Number.NaN, UTC), "date invalide");
  assert.equal(formatTimestamp(MOMENT, "f", NOW, { locale: "fr-FR", timeZone: "Mars/Olympus" }), new Date(MOMENT * 1000).toISOString());
});

test("markdown turns timestamp tokens into nodes outside code and keeps a readable excerpt", () => {
  const parsed = parseMessage(`Rendez-vous <t:${MOMENT}:R> puis \`<t:${MOMENT}>\` et <t:${MOMENT}:Q>`, PLAIN_CONTEXT);
  const block = parsed.blocks[0];
  assert.equal(block.kind, "paragraph");
  const nodes = block.kind === "paragraph" ? block.children : [];
  const stamps = nodes.filter((node): node is Extract<InlineNode, { kind: "timestamp" }> => node.kind === "timestamp");
  assert.equal(stamps.length, 1);
  assert.deepEqual(stamps[0], { kind: "timestamp", seconds: MOMENT, style: "R" });
  assert.ok(nodes.some((node) => node.kind === "code" && node.text === `<t:${MOMENT}>`));
  assert.ok(nodes.some((node) => node.kind === "text" && node.text.includes(`<t:${MOMENT}:Q>`)));
  const huge = parseMessage("<t:9999999999999>", PLAIN_CONTEXT).blocks[0];
  assert.ok(huge.kind === "paragraph" && huge.children.every((node) => node.kind === "text"));
  const escaped = parseMessage(`\\<t:${MOMENT}>`, PLAIN_CONTEXT).blocks[0];
  assert.ok(escaped.kind === "paragraph" && escaped.children.every((node) => node.kind === "text"));
  const excerpt = plainExcerpt(`Départ <t:${MOMENT}:F>`);
  assert.ok(!excerpt.includes("<t:"), excerpt);
  assert.ok(excerpt.includes(stampText(MOMENT, "F")), excerpt);
});
