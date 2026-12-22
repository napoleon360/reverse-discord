import assert from "node:assert/strict";
import { test } from "node:test";
import { installPage } from "./support/dom.ts";
import type { FakePage } from "./support/dom.ts";
import { renderComponent } from "./support/render.ts";

const nothing = (): void => undefined;

function overlayOf(html: string): string {
  const overlay = /<div class="ui-overlay[^>]*>/.exec(html)?.[0];
  assert.ok(overlay, html.slice(0, 200));
  return overlay;
}

function openSecret(page: FakePage, open: boolean): void {
  Object.assign(page.document, { querySelector: (selector: string) => (open && selector === '[data-rcord-protected="secret"]' ? {} : null) });
}

test("the dialog that shows the security digits of a contact is a protected screen, the other voice dialogs are not", async () => {
  installPage();
  const zone = async (view: Record<string, unknown>): Promise<string | undefined> => {
    const html = await renderComponent("VoiceToolsLayer", { view, onclose: nothing });
    assert.match(html, new RegExp(`data-testid="voice-tools-${String(view.kind)}"`));
    return /data-rcord-protected="([^"]*)"/.exec(overlayOf(html))?.[1];
  };
  assert.equal(await zone({ kind: "verify", userId: "2" }), "verification");
  assert.equal(await zone({ kind: "nick", guildId: "1", userId: "2" }), undefined);
  assert.equal(await zone({ kind: "debug" }), undefined);
});

test("the customisation page says that a secret conversation behind it keeps the theme in pause, and only then", async () => {
  const page = installPage();
  for (const open of [true, false]) {
    openSecret(page, open);
    const html = await renderComponent("settings/CustomCssSettings", {});
    assert.match(html, /data-testid="mods-tabs"/);
    assert.equal(/data-testid="theme-paused"/.test(html), open);
    assert.equal(/Une conversation secrète est ouverte derrière les paramètres/.test(html), open);
  }
});
