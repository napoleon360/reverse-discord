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

function zoneOf(html: string, name: string): string {
  const open = html.search(new RegExp(`<[a-z]+[^>]*data-rcord-protected="${name}"`));
  assert.notEqual(open, -1, `no protected screen named ${name}`);
  const tag = /^<([a-z]+)/.exec(html.slice(open))?.[1] ?? "";
  let depth = 0;
  for (const found of html.slice(open).matchAll(new RegExp(`<(/?)${tag}\\b`, "g"))) {
    depth += found[1] === "/" ? -1 : 1;
    if (depth === 0) {
      return html.slice(open, open + found.index);
    }
  }
  return "";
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

test("the call privacy tab and the encryption settings show their codes and take the recovery phrase on a protected screen", async () => {
  installPage();
  const call = await renderComponent("VoicePrivacyTab", {
    samples: [{ userId: "2", security: { algorithm: "sha-256", localFingerprint: "AA:BB:CC", remoteFingerprint: "DD:EE:FF" } }],
    encryption: { tone: "ok", label: "Chiffré", detail: "Entre vous deux." },
    onvoicesettings: nothing,
  });
  const codes = zoneOf(call, "voice-code");
  assert.match(codes, /data-testid="privacy-code-2"/);
  assert.match(codes, /title="DD:EE:FF"/);
  const keys = zoneOf(await renderComponent("settings/E2eeBackupSettings", {}), "encryption");
  for (const part of ["e2ee-backup-status", "e2ee-restore-passphrase"]) {
    assert.match(keys, new RegExp(`data-testid="${part}"`));
  }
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
