import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { PLAIN_CONTEXT, plainExcerpt } from "../src/lib/markdown.ts";
import { installPage } from "./support/dom.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

type Streamer = typeof import("../src/lib/streamerMode.ts");

const CODE = "AbCd2345";
const INVITE = `https://rcord.test/invite/${CODE}`;
const nothing = (): void => undefined;

test("the streamer mode shows no invitation: neither its card, nor the address behind a link", async () => {
  installPage("https://rcord.test/");
  const { setStreamerPrefs } = await sharedModule<Streamer>("lib/streamerMode");
  const card = (): Promise<string> => renderComponent("InviteCard", { code: CODE });
  const message = (): Promise<string> => renderComponent("RichMessage", { id: "1", authorName: "Ana", content: `[venez](${INVITE}) [site](https://exemple.fr/page)` });
  for (const hidden of [false, true]) {
    setStreamerPrefs({ enabled: hidden });
    const shown = await card();
    assert.equal(shown.includes(CODE), !hidden);
    assert.equal(shown.includes("Invitation masquée pendant le mode streamer."), hidden);
    const written = await message();
    assert.equal(written.includes(`title="${INVITE}"`), !hidden);
    assert.ok(written.includes('title="https://exemple.fr/page"'));
    const embed = { title: "Venez", url: INVITE, author: { name: "Ana", url: INVITE } };
    const row = { components: [{ type: "button", style: "link", label: "Rejoindre", url: INVITE }] };
    for (const [place, props] of [
      ["RichMessage", { id: "1", authorName: "Ana", content: `[venez](${INVITE}) ou ${INVITE}` }],
      ["EmbedMarkdown", { text: `[venez](${INVITE})`, context: PLAIN_CONTEXT }],
      ["AppMessageParts", { message: { id: "1", channel_id: "2", author_id: "3", app: { embeds: [embed], components: [row] } } }],
      ["BioText", { segments: [{ kind: "link", text: "venez", href: INVITE }] }],
      ["EmbedList", { embeds: [], links: [{ url: INVITE, host: "rcord.test", path: `/invite/${CODE}` }] }],
      ["LinkConfirmModal", { url: INVITE, label: "venez", onclose: nothing }],
      ["LinkConfirmModal", { url: "https://exemple.fr/", label: INVITE, onclose: nothing }],
    ] as Array<[string, Record<string, unknown>]>) {
      const attributes = [...(await renderComponent(place, props)).matchAll(/<p[^>]*>[^<]*|<[^>]*>/g)].join("");
      assert.equal(attributes.includes(CODE), !hidden, `${place} ${hidden}`);
    }
  }
  setStreamerPrefs({ enabled: false });
});

test("the excerpt of a message says that there is an invitation, never its address", () => {
  for (const [written, shown] of [
    [`Venez : ${INVITE}.`, "Venez : Invitation à un serveur."],
    [`[venez](${INVITE}) ou rcord://invite/${CODE}`, "venez ou Invitation à un serveur"],
    [`http://10.0.0.2:8080/invite/a_b-c/?de=ana et \`${INVITE}\``, "Invitation à un serveur et Invitation à un serveur"],
    ["rcord://invite/a%20b", "Invitation à un serveur"],
    ["https://exemple.fr/invite/abc/aide", "https://exemple.fr/invite/abc/aide"],
    ["https://exemple.fr/page", "https://exemple.fr/page"],
  ]) {
    assert.equal(plainExcerpt(written), shown);
  }
});

test("the streamer mode replaces what it hides by dots, a blurred text can be guessed", () => {
  const css = readFileSync(new URL("../src/theme.css", import.meta.url), "utf8");
  const rules = [...css.matchAll(/[^{}]*\[data-rcord-sensitive[^{}]*\{([^}]*)\}/g)];
  assert.equal(rules.length, 3);
  assert.match(rules[0][0], /="invite"\][\s\S]*="personal"\]/);
  assert.match(rules[0][1], /-webkit-text-security: disc;/);
  for (const [, body] of rules) {
    assert.doesNotMatch(body, /blur/);
  }
});

test("adding a robot says whether it reads every message, and that its author can ask for it later", async () => {
  installPage("https://rcord.test/bot-invite/1?permissions=0");
  const preview = { id: "1", name: "Echo", description: "", bot: { id: "2" }, guilds: [] };
  const page = (reads: boolean | undefined): Promise<string> => renderComponent("BotInvite", { onclose: nothing }, { preview: { ...preview, reads_messages: reads } });
  assert.match(await page(true), /data-reads="true">\s*Ce robot lit le texte et les fichiers de tous les messages des salons qu'il voit\./);
  assert.match(await page(false), /data-reads="false">\s*Dans un salon, ce robot ne lit que les messages qui le mentionnent\. Son auteur peut demander à tout lire plus tard/);
  assert.doesNotMatch(await page(undefined), /bot-invite-reading/);
});
