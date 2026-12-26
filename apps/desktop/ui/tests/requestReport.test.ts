import assert from "node:assert/strict";
import { test } from "node:test";
import type * as Store from "../src/lib/store.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

const { app } = await sharedModule<typeof Store>("lib/store");
const CAROL = { id: "3", username: "carol", display_name: "Carol", avatar_url: null };
const ATELIER = { id: "7", name: "Atelier" };
const JARDIN = { id: "8", name: "Jardin" };
const REQUEST = { dm_id: "70", sender: CAROL, is_encrypted: false, message_count: 1, last_message_id: "700", excerpt: "Un propos privé" };

const plain = (html: string): string => html.replace(/<!--.*?-->/gs, "").replace(/\s+/g, " ");

async function windowFor(found: unknown[], state: Record<string, unknown> = {}): Promise<string> {
  return plain(await renderComponent("RequestReport", { sender: CAROL, onclose: () => undefined }, { phase: "ready", found, ...state }));
}

function sending(html: string): string | null {
  return /<button[^>]*data-testid="request-report-send"[^>]*>/.exec(html)?.[0] ?? null;
}

test("a request can be reported whether a shared server is known or not", async () => {
  app.update((state) => ({ ...state, messageRequests: [REQUEST] as never }));
  for (const commons of [{}, { "3": "failed" }, { "3": [] }, { "3": [ATELIER] }]) {
    const html = plain(await renderComponent("MessageRequests", {}, { phase: "ready", commons }));
    assert.match(html, /data-testid="message-request-report"/);
    assert.equal(/Aucun serveur en commun/.test(html), Array.isArray(commons["3"]) && commons["3"].length === 0);
  }
});

test("the report names its server, or asks for one, and says that nothing of the message leaves", async () => {
  app.update((state) => ({ ...state, guilds: [ATELIER, JARDIN] as never }));
  const single = await windowFor([ATELIER], { reason: "Insistance" });
  assert.match(single, /le serveur <strong[^>]*>Atelier<\/strong>/);
  assert.doesNotMatch(single, /type="radio"/);
  assert.match(single, /Rien du message privé n'est transmis/);
  assert.match(single, /les modérateurs du serveur « Atelier »/);
  assert.doesNotMatch(sending(single) ?? "disabled", /disabled/);

  const several = await windowFor([ATELIER, JARDIN], { reason: "Insistance", choosing: true });
  assert.equal(several.match(/type="radio"/g)?.length, 2);
  assert.doesNotMatch(several, / checked/);
  assert.match(sending(several) ?? "", /disabled/);
  assert.doesNotMatch(sending(await windowFor([ATELIER, JARDIN], { reason: "Insistance", choosing: true, chosen: "8" })) ?? "disabled", /disabled/);
  assert.match(sending(await windowFor([ATELIER], { reason: "  " })) ?? "", /disabled/);
  const left = await windowFor([JARDIN], { reason: "Insistance", choosing: true, chosen: "7" });
  assert.equal(left.match(/type="radio"/g)?.length, 1);
  assert.match(sending(left) ?? "", /disabled/);
});

test("without a shared server left, the window explains itself and sends nothing", async () => {
  app.update((state) => ({ ...state, guilds: [JARDIN] as never }));
  for (const found of [[], [ATELIER]]) {
    const html = await windowFor(found, { reason: "Insistance" });
    assert.match(html, /Vous n'avez aucun serveur en commun avec Carol/);
    assert.equal(sending(html), null);
  }
  const failed = await windowFor([], { phase: "failed" });
  assert.match(failed, /Réessayer/);
  assert.equal(sending(failed), null);
});
