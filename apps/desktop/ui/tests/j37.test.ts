import assert from "node:assert/strict";
import test from "node:test";
import {
  PLAYBACK_RATES,
  QUICK_DEFAULTS,
  dropLabel,
  galleryPosition,
  linkHost,
  maskedLinkMismatch,
  nextRate,
  previewExcerpt,
  rankQuick,
  rateLabel,
  textPreviewLanguage,
  waveformPeaks,
  wheelZoom,
} from "../src/lib/chatV2.ts";
import { editable, lastEditable } from "../src/lib/editable.ts";
import { PLAIN_CONTEXT, parseMessage } from "../src/lib/markdown.ts";
import type { BlockNode, InlineNode } from "../src/lib/markdown.ts";
import { ZOOM_MAX, ZOOM_MIN, stepIndex } from "../src/lib/lightbox.ts";

function texts(nodes: InlineNode[]): string {
  return nodes
    .map((node) =>
      node.kind === "text" || node.kind === "code" || node.kind === "link"
        ? node.text
        : "children" in node
          ? texts(node.children)
          : "",
    )
    .join("");
}

function kinds(blocks: BlockNode[]): string[] {
  return blocks.map((block) => (block.kind === "heading" ? `h${block.level}` : block.kind));
}

test("headings and subtext become their own blocks and keep inline markdown", () => {
  const parsed = parseMessage("# Grand titre\n## Moyen **gras**\n### Petit\n-# discret\ntexte\n#pas un titre", PLAIN_CONTEXT);
  assert.deepEqual(kinds(parsed.blocks), ["h1", "h2", "h3", "subtext", "paragraph"]);
  const [h1, h2, , subtext, paragraph] = parsed.blocks;
  assert.equal(h1.kind === "heading" ? texts(h1.children) : "", "Grand titre");
  assert.ok(h2.kind === "heading" && h2.children.some((node) => node.kind === "bold"));
  assert.equal(subtext.kind === "subtext" ? texts(subtext.children) : "", "discret");
  assert.equal(paragraph.kind === "paragraph" ? texts(paragraph.children) : "", "texte\n#pas un titre");
  assert.deepEqual(kinds(parseMessage("#### quatre", PLAIN_CONTEXT).blocks), ["paragraph"]);
  assert.deepEqual(kinds(parseMessage("# ", PLAIN_CONTEXT).blocks), ["paragraph"]);
  assert.deepEqual(kinds(parseMessage("\\-# échappé", PLAIN_CONTEXT).blocks), ["paragraph"]);
  assert.deepEqual(kinds(parseMessage("> # cité", PLAIN_CONTEXT).blocks), ["quote"]);
});

test("masked links accept https only, keep their label and register a preview", () => {
  const parsed = parseMessage("voir [la doc](https://docs.example.org/guide?x=1) ou [piège](http://evil.example)", PLAIN_CONTEXT);
  const block = parsed.blocks[0];
  assert.ok(block.kind === "paragraph");
  const links = block.children.filter((node) => node.kind === "link");
  assert.equal(links.length, 2);
  const [masked, plain] = links;
  assert.ok(masked.kind === "link" && plain.kind === "link");
  assert.equal(masked.text, "la doc");
  assert.equal(masked.masked, true);
  assert.equal(masked.url, "https://docs.example.org/guide?x=1");
  assert.equal(plain.masked, undefined);
  assert.equal(plain.text, "http://evil.example");
  assert.ok(texts(block.children).includes("[piège]("));
  assert.deepEqual(
    parsed.links.map((link) => link.url),
    ["https://docs.example.org/guide?x=1", "http://evil.example/"],
  );
  assert.equal(parseMessage("[](https://a.example)", PLAIN_CONTEXT).links.length, 1);
  const escaped = parseMessage("\\[pas](https://a.example)", PLAIN_CONTEXT).blocks[0];
  assert.ok(escaped.kind === "paragraph");
  assert.equal(escaped.children.some((node) => node.kind === "link" && node.masked === true), false);
});

test("angle brackets keep a clickable link without brackets and without a preview", () => {
  const parsed = parseMessage("silence <https://quiet.example/page> mais https://loud.example", PLAIN_CONTEXT);
  const block = parsed.blocks[0];
  assert.ok(block.kind === "paragraph");
  const links = block.children.filter((node) => node.kind === "link");
  assert.equal(links.length, 2);
  assert.ok(links[0].kind === "link" && links[0].text === "https://quiet.example/page" && links[0].masked !== true);
  assert.equal(texts(block.children).includes("<"), false);
  assert.deepEqual(parsed.links.map((link) => link.url), ["https://loud.example/"]);
  assert.equal(parseMessage("<https://only.example>", PLAIN_CONTEXT).links.length, 0);
});

test("a masked link that shows another domain is flagged before it opens", () => {
  assert.equal(maskedLinkMismatch("paypal.com", "https://paypa1.example/login"), true);
  assert.equal(maskedLinkMismatch("https://www.rcord.example/a", "https://rcord.example/b"), false);
  assert.equal(maskedLinkMismatch("la documentation", "https://docs.example"), false);
  assert.equal(maskedLinkMismatch("Docs.Example", "https://docs.example/x"), false);
  assert.equal(linkHost("https://docs.example:8443/x"), "docs.example:8443");
});

test("arrow up edits the last message the user can still edit", () => {
  const messages = [
    { id: "1", author_id: "me", content: "premier" },
    { id: "2", author_id: "me", content: "", attachments: [{}] },
    { id: "3", author_id: "bob", content: "réponse" },
    { id: "4", author_id: "me", content: "", forwarded: { content: "x" } },
    { id: "5", author_id: "me", content: "", stickers: [{}] },
  ];
  assert.equal(lastEditable(messages, "me")?.id, "2");
  assert.equal(lastEditable(messages.slice(0, 1), "me")?.id, "1");
  assert.equal(lastEditable(messages, "nobody"), null);
  assert.equal(editable({ author_id: "me", content: "ok", app: {} }, "me"), false);
  assert.equal(editable({ author_id: "me", content: "   " }, "me"), false);
  assert.equal(editable({ author_id: "me", content: "texte" }, "me"), true);
});

test("the quick reaction bar shows the three most used emojis and fills with defaults", () => {
  assert.deepEqual(rankQuick([], {}), [...QUICK_DEFAULTS]);
  assert.deepEqual(rankQuick(["🔥", "🎉"], {}), ["🔥", "🎉", "👍"]);
  assert.deepEqual(rankQuick(["🔥", "🎉", "✅"], { "✅": 3 }), ["✅", "🔥", "🎉"]);
  assert.deepEqual(rankQuick(["🔥"], { "🚀": 1 }), ["🔥", "🚀", "👍"]);
  assert.equal(rankQuick(["a", "b", "c", "d"], {}).length, 3);
});

test("the gallery steps around, zooms with the wheel within bounds and counts its images", () => {
  assert.equal(stepIndex(0, 3, -1), 2);
  assert.equal(stepIndex(2, 3, 1), 0);
  assert.equal(wheelZoom(ZOOM_MIN, -100, ZOOM_MIN, ZOOM_MAX), 1.25);
  assert.equal(wheelZoom(ZOOM_MIN, 100, ZOOM_MIN, ZOOM_MAX), ZOOM_MIN);
  assert.equal(wheelZoom(ZOOM_MAX, -100, ZOOM_MIN, ZOOM_MAX), ZOOM_MAX);
  assert.equal(galleryPosition(1, 4), "2 / 4");
  assert.equal(galleryPosition(0, 1), "");
});

test("audio speed cycles 1x, 1.5x, 2x and waveforms are normalised peaks", () => {
  assert.deepEqual(PLAYBACK_RATES.map(rateLabel), ["1x", "1.5x", "2x"]);
  assert.equal(nextRate(1), 1.5);
  assert.equal(nextRate(1.5), 2);
  assert.equal(nextRate(2), 1);
  assert.equal(nextRate(3), 1);
  const peaks = waveformPeaks([0, 0.5, -1, 0.25, 0, 0, 0.1, -0.2], 4);
  assert.equal(peaks.length, 4);
  assert.equal(peaks[1], 1);
  assert.equal(peaks[0], 0.5);
  assert.ok(peaks.every((peak) => peak >= 0.08 && peak <= 1));
  assert.deepEqual(waveformPeaks([0, 0, 0], 2), [0.08, 0.08]);
});

test("text and code attachments up to 256 KB get a folded preview", () => {
  assert.equal(textPreviewLanguage("main.rs", 1200), "rust");
  assert.equal(textPreviewLanguage("NOTES.TXT", 10), null);
  assert.equal(textPreviewLanguage("config.yml", 10), "yaml");
  assert.equal(textPreviewLanguage("photo.png", 10), undefined);
  assert.equal(textPreviewLanguage("huge.log", 300 * 1024), undefined);
  assert.equal(textPreviewLanguage("constructor", 10), undefined);
  const excerpt = previewExcerpt(Array.from({ length: 20 }, (_, index) => `ligne ${index}`).join("\r\n"), 12);
  assert.equal(excerpt.shown.split("\n").length, 12);
  assert.equal(excerpt.hidden, 8);
  assert.equal(previewExcerpt("a\nb\n").hidden, 0);
});

test("the drop overlay names the conversation", () => {
  assert.equal(dropLabel("#général"), "Déposez pour envoyer dans #général");
  assert.equal(dropLabel(null), "Déposez pour envoyer");
});
