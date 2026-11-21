import assert from "node:assert/strict";
import { test } from "node:test";
import type { Embed } from "../src/lib/api.ts";
import { EMBEDS_KEY, EMBEDS_OFF, EMBEDS_ON, embedsWanted } from "../src/lib/embedPrefs.ts";
import { MAX_LINK_CARDS, linkCards, readEmbeds } from "../src/lib/embeds.ts";
import {
  PLAYER_ALLOW,
  PLAYER_ORIGIN,
  PLAYER_REFERRER,
  PLAYER_SANDBOX,
  accentOf,
  imageBox,
  playerUrl,
} from "../src/lib/embedView.ts";
import { ZOOM_MAX, ZOOM_MIN, clampZoom, stepIndex } from "../src/lib/lightbox.ts";

const THUMB = "/api/v1/embeds/thumb/0123456789abcdef0123456789abcdef_jpg?sig=00112233445566778899aabbccddeeff";

function video(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    url: "https://youtu.be/dQw4w9WgXcQ?si=abc",
    kind: "video",
    provider: "youtube",
    site_name: "YouTube",
    author_name: "Rick Astley",
    title: "Never Gonna Give You Up",
    description: null,
    theme_color: "#FF0000",
    video_id: "dQw4w9WgXcQ",
    thumbnail: { url: THUMB, width: 480, height: 360 },
    ...overrides,
  };
}

test("embeds read from the server keep only what the interface can show safely", () => {
  const [embed] = readEmbeds([video()]);
  assert.deepEqual(embed, {
    url: "https://youtu.be/dQw4w9WgXcQ?si=abc",
    kind: "video",
    provider: "youtube",
    site_name: "YouTube",
    author_name: "Rick Astley",
    title: "Never Gonna Give You Up",
    description: null,
    theme_color: "#ff0000",
    video_id: "dQw4w9WgXcQ",
    thumbnail: { url: THUMB, width: 480, height: 360 },
  });
  assert.deepEqual(readEmbeds(undefined), []);
  assert.deepEqual(readEmbeds("https://example.org/"), []);
  assert.deepEqual(readEmbeds([null, 3, "x", {}, { url: 7 }, { url: "pas une adresse" }]), []);
  assert.deepEqual(readEmbeds([{ url: "http://example.org/" }, { url: "javascript:alert(1)" }]), []);
  const [bare] = readEmbeds([{ url: "https://example.org" }]);
  assert.equal(bare.url, "https://example.org/");
  assert.equal(bare.kind, "link");
  assert.equal(bare.provider, "generic");
  assert.equal(bare.title, null);
  assert.equal(bare.thumbnail, null);
  const [odd] = readEmbeds([
    video({
      kind: "rich",
      provider: "vimeo",
      title: "   ",
      theme_color: "red; background: url(https://evil.example)",
      video_id: "dQw4w9WgXcQ\"><script>",
    }),
  ]);
  assert.equal(odd.kind, "link");
  assert.equal(odd.provider, "generic");
  assert.equal(odd.title, null);
  assert.equal(odd.theme_color, null);
  assert.equal(odd.video_id, null);
});

test("thumbnails only come from the signed route of the rcord server", () => {
  const thumb = (thumbnail: unknown): unknown => readEmbeds([video({ thumbnail })])[0].thumbnail;
  assert.deepEqual(thumb({ url: THUMB, width: 800, height: 450 }), {
    url: THUMB,
    width: 800,
    height: 450,
  });
  assert.equal(thumb({ url: THUMB.replace("_jpg", ""), width: 10, height: 10 }) !== null, true);
  for (const refused of [
    "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg",
    "//i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg",
    "/api/v1/embeds/thumb/0123456789abcdef0123456789abcdef_jpg",
    "/api/v1/embeds/thumb/../avatars/1_ab?sig=00112233445566778899aabbccddeeff",
    "/api/v1/attachments/9/download?sig=00112233445566778899aabbccddeeff",
    `${THUMB}&next=https://evil.example`,
    `https://evil.example${THUMB}`,
  ]) {
    assert.equal(thumb({ url: refused, width: 480, height: 360 }), null, refused);
  }
  assert.equal(thumb({ url: THUMB, width: 0, height: 360 }), null);
  assert.equal(thumb({ url: THUMB, width: 480.5, height: 360 }), null);
  assert.equal(thumb({ url: THUMB, width: 480, height: 99_999 }), null);
  assert.equal(thumb({ url: THUMB, width: "480", height: 360 }), null);
  assert.equal(thumb(null), null);
  assert.equal(thumb("x"), null);
});

test("server embeds come first and plain links fill the remaining cards", () => {
  const embeds = readEmbeds([video(), { url: "https://example.org/a?b=1#c", title: "Article" }]);
  const links = [
    { url: "https://youtu.be/dQw4w9WgXcQ?si=abc", host: "youtu.be", path: "/dQw4w9WgXcQ?si=abc" },
    { url: "https://example.org/a?b=1#c", host: "example.org", path: "/a?b=1" },
    { url: "https://sans-apercu.example/", host: "sans-apercu.example", path: "" },
    { url: "https://autre.example/x", host: "autre.example", path: "/x" },
    { url: "https://de-trop.example/", host: "de-trop.example", path: "" },
  ];
  const cards = linkCards(embeds, links);
  assert.equal(cards.length, MAX_LINK_CARDS);
  assert.deepEqual(
    cards.map((card) => [card.url, card.embed === null]),
    [
      ["https://youtu.be/dQw4w9WgXcQ?si=abc", false],
      ["https://example.org/a?b=1#c", false],
      ["https://sans-apercu.example/", true],
      ["https://autre.example/x", true],
    ],
  );
  assert.equal(cards[0].host, "youtu.be");
  assert.equal(cards[1].path, "/a?b=1");
  assert.deepEqual(linkCards([], []), []);
  assert.deepEqual(linkCards([], links.slice(2, 3)), [{ ...links[2], embed: null }]);
  const many = readEmbeds(
    Array.from({ length: 6 }, (_, index) => ({ url: `https://example.org/${index}` })),
  );
  assert.equal(many.length, MAX_LINK_CARDS);
  assert.equal(readEmbeds([video(), video()]).length, 1);
});

test("the player address is built from a validated identifier and nothing else", () => {
  const [embed] = readEmbeds([video()]);
  assert.equal(
    playerUrl(embed),
    "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?autoplay=1&rel=0",
  );
  assert.equal(PLAYER_ORIGIN, "https://www.youtube-nocookie.com");
  assert.equal(
    PLAYER_ALLOW,
    "accelerometer; autoplay; clipboard-write; encrypted-media; picture-in-picture; fullscreen",
  );
  assert.equal(PLAYER_REFERRER, "strict-origin-when-cross-origin");
  assert.equal(PLAYER_SANDBOX.includes("allow-top-navigation"), false);
  assert.deepEqual(PLAYER_SANDBOX.split(" ").slice(0, 2), ["allow-scripts", "allow-same-origin"]);
  assert.equal(playerUrl(null), null);
  const unsafe: Embed = { ...embed, video_id: "../../watch?v=x" };
  assert.equal(playerUrl(unsafe), null);
  assert.equal(playerUrl({ ...embed, provider: "generic" }), null);
  assert.equal(playerUrl({ ...embed, video_id: null }), null);
  assert.equal(accentOf(embed), "#ff0000");
  assert.equal(accentOf({ ...embed, theme_color: "red" }), null);
  assert.equal(accentOf({ ...embed, theme_color: null }), null);
  assert.equal(accentOf(null), null);
});

test("card images are scaled down, never up", () => {
  assert.deepEqual(imageBox(800, 450), { width: 400, height: 225 });
  assert.deepEqual(imageBox(200, 100), { width: 200, height: 100 });
  assert.deepEqual(imageBox(150, 450), { width: 100, height: 300 });
  assert.deepEqual(imageBox(4000, 1), { width: 400, height: 1 });
});

test("link previews are shown unless this device turned them off", () => {
  assert.equal(EMBEDS_KEY, "rcord.embeds");
  assert.equal(embedsWanted(null), true);
  assert.equal(embedsWanted(EMBEDS_ON), true);
  assert.equal(embedsWanted("autre"), true);
  assert.equal(embedsWanted(EMBEDS_OFF), false);
});

test("the lightbox wraps around its images and bounds its zoom", () => {
  assert.equal(stepIndex(0, 3, 1), 1);
  assert.equal(stepIndex(2, 3, 1), 0);
  assert.equal(stepIndex(0, 3, -1), 2);
  assert.equal(stepIndex(0, 1, 1), 0);
  assert.equal(stepIndex(4, 0, 1), 0);
  assert.equal(clampZoom(0.2), ZOOM_MIN);
  assert.equal(clampZoom(9), ZOOM_MAX);
  assert.equal(clampZoom(1.2500001), 1.25);
  assert.equal(clampZoom(2.5), 2.5);
});
