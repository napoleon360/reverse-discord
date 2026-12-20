import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { join } from "node:path";
import { test } from "node:test";

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith(".") && !/\.[a-z]+$/.test(specifier) && context.parentURL?.includes("/src/lib/")) {
      return nextResolve(`${specifier}.ts`, context);
    }
    return nextResolve(specifier, context);
  },
});

const memory = new Map<string, string>();
Object.defineProperty(globalThis, "localStorage", {
  configurable: true,
  value: {
    getItem: (key: string) => memory.get(key) ?? null,
    setItem: (key: string, value: string) => void memory.set(key, String(value)),
    removeItem: (key: string) => void memory.delete(key),
  },
});

const text = await import("../src/lib/mods/marketText.ts");
const registry = await import("../src/lib/mods/marketRegistry.ts");
const tabs = await import("../src/lib/mods/modsTab.ts");

const UI = join(import.meta.dirname, "..");
const ROOT = join(UI, "..", "..", "..");
const SHA_A = "a".repeat(64);
const SHA_B = "b".repeat(64);

function source(path: string): string {
  return readFileSync(join(UI, path), "utf8").replace(/\r\n/g, "\n");
}

function digest(bytes: Uint8Array): string {
  return createHash("sha256").update(bytes).digest("hex");
}

test("marketplace texts refuse empty, oversized, control and direction characters like the server", () => {
  assert.equal(text.textIssue("", 140, true, false), "Ce champ est obligatoire.");
  assert.equal(text.textIssue("   ", 140, false, false), null);
  assert.equal(text.textIssue("é".repeat(140), 140, true, false), null);
  assert.equal(text.textIssue("😀".repeat(141), 140, true, false), "140 caractères au plus.");
  assert.match(text.textIssue("Nom ‮inversé", 140, true, false) ?? "", /direction/);
  assert.match(text.textIssue("﻿Nom", 140, true, false) ?? "", /direction/);
  assert.match(text.textIssue("une\nligne", 140, true, false) ?? "", /Une seule ligne/);
  assert.equal(text.textIssue("deux\nlignes", 500, false, true), null);
  assert.equal(text.textIssue("deux\r\nlignes", 500, false, true), null);
  assert.match(text.textIssue("bip\u0007", 500, false, true) ?? "", /contrôle/);
  assert.equal(text.directionMark("⁧x"), true);
  assert.equal(text.directionMark("Thème sombre"), false);
});

test("the catalogue path carries every filter, trims the search and never sends a negative offset", () => {
  assert.equal(
    text.catalogPath({ q: "  néon ", kind: "theme", verifiedOnly: true, sort: "rating", offset: 24 }, 24),
    "/marketplace/mods?q=n%C3%A9on&kind=theme&verified_only=true&sort=rating&offset=24&limit=24",
  );
  assert.equal(text.catalogPath({ q: "", kind: null, verifiedOnly: false, sort: "popular", offset: -3.5 }, 12), "/marketplace/mods?sort=popular&offset=0&limit=12");
  const long = text.catalogPath({ q: "x".repeat(200), kind: null, verifiedOnly: false, sort: "recent", offset: 0 }, 24);
  assert.equal(new URL(`https://rcord.test${long}`).searchParams.get("q"), "x".repeat(64));
});

test("a downloaded archive is kept only when its header and its bytes both match the announced SHA-256", async () => {
  const bytes = new TextEncoder().encode("archive de test");
  const sha = digest(bytes);
  const good = new Response(bytes, { headers: { [text.SHA_HEADER]: sha } });
  assert.deepEqual(await text.verifiedBytes(good, sha, true), bytes);
  const wrongHeader = new Response(bytes, { headers: { [text.SHA_HEADER]: SHA_A } });
  await assert.rejects(text.verifiedBytes(wrongHeader, sha, true), text.IntegrityError);
  const missingHeader = new Response(bytes);
  await assert.rejects(text.verifiedBytes(missingHeader, sha, true), text.IntegrityError);
  const tampered = new Response(new TextEncoder().encode("archive modifiée"), { headers: { [text.SHA_HEADER]: sha } });
  await assert.rejects(text.verifiedBytes(tampered, sha, true), text.IntegrityError);
  const file = new Response(bytes);
  assert.deepEqual(await text.verifiedBytes(file, sha, false), bytes);
  await assert.rejects(text.verifiedBytes(new Response(new Uint8Array([1])), sha, false), text.IntegrityError);
});

test("a revocation reaches a local copy by its SHA-256 or by its marketplace install, never across classes", () => {
  const revoked = { id: "42", manifest_id: "rcord.test.clock", class: "plugin" as const, name: "Horloge", reason: "Code malveillant", revoked_at: 1, sha256: [SHA_A] };
  const byHash = { kind: "plugin" as const, localId: "rcord.test.clock", name: "Horloge", manifestId: "rcord.test.clock", sha256: SHA_A, active: true };
  assert.equal(text.revocationMatches(byHash, revoked, []), true);
  const other = { ...byHash, sha256: SHA_B };
  assert.equal(text.revocationMatches(other, revoked, []), false);
  const installed = [{ modId: "42", manifestId: "rcord.test.clock", kind: "plugin" as const, localId: "rcord.test.clock", versionId: "7", version: "1.0.0", sha256: SHA_B, name: "Horloge", installedAt: 1 }];
  assert.equal(text.revocationMatches(other, revoked, installed), true);
  assert.equal(text.revocationMatches({ ...byHash, kind: "theme" }, revoked, installed), false);
  assert.equal(text.revocationMatches({ ...byHash, sha256: null, localId: "autre" }, revoked, installed), false);
});

test("server refusals become French sentences and unknown failures keep the caller's fallback", () => {
  assert.equal(
    text.errorText(400, 40153, "css-script: styles/theme.css"),
    "Archive refusée par la vérification du serveur : Une feuille CSS contient javascript: ou vbscript:. (styles/theme.css)",
  );
  assert.match(text.errorText(400, 40158, "summary is empty, too long or holds control or direction characters") ?? "", /^Le résumé est obligatoire pour un premier envoi et tient en 140 caractères/);
  assert.match(text.errorText(400, 40158, "reason is empty, too long or holds control or direction characters") ?? "", /^Le motif est obligatoire et tient en 500 caractères/);
  assert.equal(text.errorText(400, 40158, "a text field is empty, too long or holds control or direction characters"), "Un texte est vide, trop long ou contient des caractères de contrôle ou de direction.");
  assert.equal(text.withoutOpen(JSON.stringify({ q: "x", open: "42" }), ["42"]), JSON.stringify({ q: "x", open: null }));
  assert.equal(text.withoutOpen(JSON.stringify({ q: "x", open: "7" }), ["42"]), null);
  assert.equal(text.withoutOpen("[1]", ["42"]), null);
  assert.equal(text.withoutOpen("{", ["42"]), null);
  assert.equal(text.withoutOpen(null, ["42"]), null);
  assert.equal(text.syncDelay(0, 1_000_000, false), 0);
  assert.equal(text.syncDelay(1_000_000, 1_030_000, false), 30_000);
  assert.equal(text.syncDelay(1_000_000, 1_030_000, true), 0);
  assert.equal(text.syncDelay(1_000_000, 1_004_000, true), 16_000);
  assert.equal(text.syncDelay(1_120_000, 1_000_000, true), 140_000, "a 429 backoff holds even a forced sync");
  assert.equal(text.readStamp("1000", 2000), 1000);
  assert.equal(text.readStamp("abc", 2000), 0);
  assert.equal(text.readStamp(null, 2000), 0);
  assert.equal(text.readStamp(String(2000 + 10 * 60_000), 2000), 0, "a stamp far in the future is ignored");
  assert.equal(text.errorText(400, 40153, "inconnu: x"), "Archive refusée par la vérification du serveur : elle ne respecte pas le format .rcordmod.");
  assert.doesNotMatch(text.errorText(400, 40153, "hash-mismatch: sounds/a.wav") ?? "", /hash-mismatch/);
  assert.match(text.errorText(403, 40154, "closed") ?? "", /désactivés/);
  assert.match(text.errorText(403, 40155, "quota") ?? "", /quota/);
  assert.match(text.errorText(400, 40156, "this mod id is already published by another account") ?? "", /autre compte/);
  assert.match(text.errorText(400, 40156, "the version must be greater than every version already sent") ?? "", /plus grand/);
  assert.match(text.errorText(400, 40156, "a new version keeps the class of the mod") ?? "", /type du mod/);
  assert.match(text.errorText(400, 40156, "the archive id differs from the id of this mod") ?? "", /ne correspond pas/);
  assert.match(text.errorText(400, 40156, "this version is not waiting for review") ?? "", /plus en attente/);
  assert.match(text.errorText(400, 40156, "this mod was withdrawn by its author and its id stays reserved for the administration") ?? "", /identifiant reste réservé/);
  assert.match(text.errorText(403, 40157, "revoked") ?? "", /révoqué/);
  assert.match(text.errorText(400, 40158, "text") ?? "", /caractères/);
  assert.match(text.errorText(429, 40029, "rate limited") ?? "", /patientez/);
  assert.match(text.errorText(404, null, "") ?? "", /plus disponible/);
  assert.match(text.errorText(413, null, "") ?? "", /16 Mo/);
  assert.equal(text.errorText(500, null, "boom"), null);
});

test("ratings and installs read naturally in French", () => {
  assert.equal(text.starsText(0, 0), "Pas encore noté");
  assert.equal(text.starsText(3.5, 2), "3,5 sur 5 · 2 avis");
  assert.equal(text.installsText(1), "1 installation");
  assert.match(text.installsText(1200), /^1\s?200 installations$/u);
});

test("the client limits and codes are the protocol's own", () => {
  const proto = readFileSync(join(ROOT, "crates", "rcord-proto", "src", "marketplace.rs"), "utf8");
  const constant = (name: string): string => new RegExp(`pub const ${name}: [^=]+= "?([^";]+)"?;`).exec(proto)?.[1] ?? "";
  assert.equal(Number(constant("SUMMARY_MAX_CHARS")), text.SUMMARY_MAX);
  assert.equal(Number(constant("RELEASE_NOTES_MAX_CHARS")), text.NOTES_MAX);
  assert.equal(Number(constant("REVIEW_MAX_CHARS")), text.REVIEW_MAX);
  assert.equal(Number(constant("REPORT_REASON_MAX_CHARS")), text.REASON_MAX);
  assert.equal(Number(constant("DECISION_REASON_MAX_CHARS")), text.REASON_MAX);
  assert.equal(constant("SHA256_HEADER"), text.SHA_HEADER);
  assert.equal(Number(constant("MOD_ARCHIVE_REFUSED_CODE")), text.ARCHIVE_REFUSED_CODE);
  assert.equal(Number(constant("MARKETPLACE_CLOSED_CODE")), text.CLOSED_CODE);
  assert.equal(Number(constant("MOD_QUOTA_CODE")), text.QUOTA_CODE);
  assert.equal(Number(constant("MOD_CONFLICT_CODE")), text.CONFLICT_CODE);
  assert.equal(Number(constant("MOD_REVOKED_CODE")), text.REVOKED_CODE);
  assert.equal(Number(constant("MOD_TEXT_CODE")), text.TEXT_CODE);
  assert.match(proto, /pub const MOD_REVOKED: &str = "MOD_REVOKED";/);
});

test("a device syncing at the client's fastest cadence uses at most half of the server's sync bucket", () => {
  const server = readFileSync(join(ROOT, "crates", "rcord-server", "src", "api", "marketplace.rs"), "utf8");
  const limit = Number(/const SYNC_LIMIT: u32 = (\d+);/.exec(server)?.[1]);
  const windowMs = Number(/const SYNC_WINDOW: Duration = Duration::from_secs\((\d+)\);/.exec(server)?.[1]) * 1000;
  assert.ok(limit > 0 && windowMs > 0);
  const fastest = Math.min(text.FORCED_SYNC_SPACING_MS, text.SYNC_SPACING_MS);
  assert.ok(2 * Math.ceil(windowMs / fastest) <= limit, `${limit} synchronisations par ${windowMs / 1000} s pour un rythme d'une toutes les ${fastest / 1000} s`);
  assert.ok(text.SYNC_BACKOFF_MS >= fastest);
});

test("the local registry keeps installs, blocks and revoked hashes across a reload, and forgets them cleanly", () => {
  const entry = { modId: "42", manifestId: "rcord.test.pack", kind: "soundpack" as const, localId: "pack-1", versionId: "7", version: "1.0.0", sha256: SHA_A, name: "Pack", installedAt: 1 };
  registry.recordInstalled(entry);
  assert.deepEqual(JSON.parse(memory.get(registry.MARKET_REGISTRY_KEY) ?? "{}").installed["42"], entry);
  assert.equal(registry.installedFor(registry.currentRegistry(), "42")?.localId, "pack-1");
  registry.storeSync([{ id: "42", version_id: "8", version: "1.0.1", sha256: SHA_B, permissions: [] }, { id: "99", version_id: "9", version: "2.0.0", sha256: SHA_B, permissions: [] }], ["42", "77"], [], 10);
  const synced = registry.currentRegistry();
  assert.deepEqual(Object.keys(synced.updates), ["42"]);
  assert.deepEqual(synced.withdrawn, ["42"]);
  assert.equal(synced.checkedAt, 10);
  registry.block("soundpack", "pack-1", { modId: "42", name: "Pack", reason: "Sons trompeurs", revokedAt: 5 });
  assert.equal(registry.blockedFor(registry.currentRegistry(), "soundpack", "pack-1")?.reason, "Sons trompeurs");
  assert.equal(registry.blockedFor(registry.currentRegistry(), "theme", "pack-1"), null);
  registry.rememberRevoked([SHA_A, SHA_A, "pas-un-hash", SHA_B]);
  assert.deepEqual(registry.currentRegistry().revokedHashes, [SHA_A, SHA_B]);
  assert.equal(registry.revokedHash(SHA_B), true);
  assert.equal(registry.revokedHash("c".repeat(64)), false);
  const stored = JSON.parse(memory.get(registry.MARKET_REGISTRY_KEY) ?? "{}");
  assert.deepEqual(stored.revokedHashes, [SHA_A, SHA_B]);
  assert.equal(stored.updates, undefined);
  assert.equal(registry.forgetLocal("theme", "pack-1"), null, "another class keeps its install");
  assert.ok(registry.blockedFor(registry.currentRegistry(), "soundpack", "pack-1") !== null);
  assert.equal(registry.forgetLocal("soundpack", "pack-1"), "42");
  assert.deepEqual(registry.currentRegistry().installed, {});
  assert.deepEqual(registry.currentRegistry().updates, {});
  assert.deepEqual(registry.currentRegistry().withdrawn, []);
  assert.equal(registry.blockedFor(registry.currentRegistry(), "soundpack", "pack-1"), null);
  assert.ok(memory.has(registry.MARKET_REGISTRY_KEY), "revoked hashes outlive the uninstall");
  assert.deepEqual(registry.parseStored("{corrompu"), { installed: {}, blocked: {}, revokedHashes: [] });
  assert.deepEqual(registry.parseStored(JSON.stringify({ revokedHashes: [SHA_A, 3, "x"] })).revokedHashes, [SHA_A]);
});

test("the marketplace and creations tabs answer their settings anchors", () => {
  assert.deepEqual(
    tabs.MODS_TABS.map((tab) => tab.id),
    ["appearance", "sounds", "plugins", "market", "creations"],
  );
  assert.equal(tabs.tabForAnchor("marketplace"), "market");
  assert.equal(tabs.tabForAnchor("my-creations"), "creations");
  assert.equal(tabs.tabForAnchor("plugins"), "plugins");
  assert.equal(tabs.tabForAnchor("themes"), "appearance");
  const tree = source("src/lib/settingsTree.ts");
  assert.match(tree, /anchor: "marketplace"/);
  assert.match(tree, /anchor: "my-creations"/);
});

test("nothing of the marketplace is pulled at startup and every screen loads on demand with an offline fallback", () => {
  for (const path of ["src/main.ts", "src/App.svelte", "src/lib/store.ts", "src/lib/api.ts", "src/lib/cssBoot.ts", "src/lib/panels.ts"]) {
    assert.doesNotMatch(source(path), /marketplace|marketGuard|marketRegistry|MarketplacePanel|MyCreations/, path);
  }
  const settings = source("src/components/settings/CustomCssSettings.svelte");
  assert.match(settings, /const loadMarket = \(\) => import\("\.\.\/mods\/MarketplacePanel\.svelte"\);/);
  assert.match(settings, /const loadCreations = \(\) => import\("\.\.\/mods\/MyCreations\.svelte"\);/);
  assert.match(settings, /Marketplace indisponible hors ligne/);
  assert.match(settings, /Vos créations sont indisponibles hors ligne/);
  const admin = source("src/components/AdminPanel.svelte");
  assert.match(admin, /import\("\.\/admin\/MarketplaceReview\.svelte"\)/);
  assert.match(admin, /Modération du Marketplace indisponible hors ligne/);
  const panel = source("src/components/mods/MarketplacePanel.svelte");
  assert.match(panel, /const loadDetail = \(\) => import\("\.\/MarketDetail\.svelte"\);/);
  for (const path of [
    "src/components/mods/MarketplacePanel.svelte",
    "src/components/mods/MarketDetail.svelte",
    "src/components/mods/MyCreations.svelte",
    "src/components/admin/MarketplaceReview.svelte",
  ]) {
    assert.doesNotMatch(source(path), /\{@html|innerHTML|outerHTML|eval\(|new Function/, path);
  }
});

test("the kill switch is armed by every module that runs a mod at startup and quarantines what it reaches", () => {
  assert.match(source("src/lib/plugins/runtime.ts"), /booted = true;\n  void import\("\.\.\/mods\/marketGuard"\)\.then\(\(guard\) => guard\.armMarketGuard\(\)\)/);
  assert.match(source("src/lib/mods/packLink.ts"), /if \(packsInstalled\(\)\) \{\n      void import\("\.\/marketGuard"\)/);
  const safe = source("src/lib/safeMode.ts");
  assert.match(safe, /if \(css !== ""\) \{\n    armMarket\(\);/);
  assert.match(safe, /function armMarket\(\): void \{\n  if \(marketArmed\) \{\n    return;\n  \}\n  marketArmed = true;\n  void import\("\.\/mods\/marketGuard"\)\.then\(\(guard\) => guard\.armMarketGuard\(\)\)\.catch\(\(\) => undefined\);\n\}/, "a theme imported from a file is checked even on a device that never opened the Marketplace");
  const guard = source("src/lib/mods/marketGuard.ts");
  assert.match(guard, /if \(event === MOD_REVOKED\)/);
  assert.match(guard, /\} else if \(event === "READY"\) \{\n    void syncNow\(\);/);
  assert.match(guard, /const urgent = force \|\| !started;\n  const wait = syncDelay\(lastSync, Date\.now\(\), urgent\);/, "the first check of a page load is spaced like a forced one, never skipped");
  assert.match(guard, /failure\.status === 429\) \{\n        stamp\(Date\.now\(\) \+ SYNC_BACKOFF_MS\);/);
  assert.match(guard, /deferred = setTimeout\(\(\) => \{\n      deferred = null;\n      void syncNow\(urgent\);/, "a spaced check is deferred, not dropped");
  assert.match(guard, /if \(deferred !== null && \(deferredUrgent \|\| !urgent\)\) \{/, "an urgent check replaces a slower deferred one");
  assert.match(guard, /store\.setStatus\(item\.localId, "quarantined", revocationReason\(reason\)\)/);
  assert.match(guard, /packs\.togglePack\(item\.localId, false\)/);
  assert.match(guard, /custom\.toggleTheme\(get\(studio\.studio\)\.themes, item\.localId, false\)/);
  assert.match(guard, /plugin: \{ name: item\.name, id: revoked\.manifest_id \}/);
  assert.match(source("src/lib/mods/soundPacks.ts"), /if \(revokedHash\(mod\.sha256\)\) \{/);
  assert.match(source("src/components/plugins/PluginsPanel.svelte"), /plugin\.status === "quarantined" && blockedFor\(\$marketRegistry, "plugin", plugin\.id\) !== null/);
  assert.match(source("src/components/mods/SoundPacksPanel.svelte"), /const block = blockedFor\(\$marketRegistry, "soundpack", pack\.id\);/);
  assert.match(source("src/components/settings/CustomCssSettings.svelte"), /const block = blockedFor\(\$marketRegistry, "theme", theme\.id\);/);
});

test("third-party names stay framed or isolated wherever rcord writes a sentence around them", () => {
  const packs = source("src/components/mods/SoundPacksPanel.svelte");
  assert.match(packs, /par <bdi class="mod-text" data-testid="sound-pack-author">\{pack\.author\}<\/bdi>/);
  assert.match(packs, /<h4 id=\{`sound-pack-about-\$\{pack\.id\}`\}>Description fournie par le mod<\/h4>/);
  assert.match(source("src/components/settings/CustomCssSettings.svelte"), /Édition en direct : « <bdi class="mod-text" data-testid="css-editing-name">\{editing\.name\}<\/bdi> »/);
  assert.match(source("src/components/mods/ModConsentModal.svelte"), /Ce mod remplace « <bdi class="mod-text" data-testid="mod-consent-replaced">\{replacing\}<\/bdi> »/);
  const detail = source("src/components/mods/MarketDetail.svelte");
  assert.match(detail, /par\n\s+<bdi class="mod-text" data-testid="market-detail-author">\{detail\.author\.username\}<\/bdi>/);
  assert.match(detail, /<h5 id="market-about">Description fournie par l'auteur<\/h5>/);
  assert.match(detail, /Signaler « <bdi class="mod-text">\{detail\.name\}<\/bdi> »/);
  assert.match(detail, /Essai de « <bdi class="mod-text">\{trial\.mod\.manifest\.name\}<\/bdi> »/);
  const panel = source("src/components/mods/MarketplacePanel.svelte");
  assert.match(panel, /par <bdi class="mod-text">\{mod\.author\.username\}<\/bdi>/);
  for (const path of ["src/components/mods/MyCreations.svelte", "src/components/admin/MarketplaceReview.svelte", "src/components/mods/MarketDetail.svelte"]) {
    assert.match(source(path), /\{notice\.lead\}<bdi class="mod-text">\{notice\.name\}<\/bdi>\{notice\.tail\}|\{saved\.lead\}<bdi class="mod-text">\{saved\.name\}<\/bdi>\{saved\.tail\}/, path);
  }
});

test("an archive is installed only after the client re-checks its digest, its manifest id and its class against the listing", () => {
  const detail = source("src/components/mods/MarketDetail.svelte");
  assert.match(detail, /const archive = await downloadMod\(detail\.id, detail\.version_id, detail\.sha256\);\n\s+const check = await checkModBytes\(archive, detail\.class === "plugin"\);/);
  assert.match(detail, /check\.mod\.manifest\.id !== detail\.manifest_id \|\| check\.mod\.manifest\.class !== detail\.class \|\| check\.mod\.sha256 !== detail\.sha256/);
  const api = source("src/lib/mods/marketplace.ts");
  assert.match(api, /return verifiedBytes\(response, expectedSha, true\);/);
  assert.match(api, /return verifiedBytes\(response, file\.sha256, false\);/);
});

test("a mod withdrawn by its author stays revocable in the administration, flagged and never featured", () => {
  const review = source("src/components/admin/MarketplaceReview.svelte");
  assert.match(review, /\{#if mod\.withdrawn === true && mod\.status !== "revoked"\}\s*<span class="ui-badge warning" data-testid="admin-market-withdrawn">Retiré par son auteur<\/span>/);
  assert.match(review, /\{#if mod\.withdrawn !== true\}\s*<button type="button" class="button-ghost ui-compact" data-testid="admin-market-feature"/);
  assert.match(review, /\{#if revoking !== mod\.id\}\s*<button type="button" class="button-ghost ui-compact danger" data-testid="admin-market-revoke"/);
  assert.match(source("src/lib/mods/marketplace.ts"), /updated_at: number;\s*withdrawn\?: boolean;\s*\};/);
});

test("a sentence that frames a mod name is one flex item, so the name never drifts away from its words", () => {
  const files: string[] = [];
  const walk = (directory: string): void => {
    for (const entry of readdirSync(join(UI, directory), { withFileTypes: true })) {
      const path = `${directory}/${entry.name}`;
      if (entry.isDirectory()) {
        walk(path);
      } else if (entry.name.endsWith(".svelte")) {
        files.push(path);
      }
    }
  };
  walk("src/components");
  const alerts = files.flatMap((path) =>
    [...source(path).matchAll(/<(p|div) class="ui-alert[^"]*"[^>]*>([\s\S]*?)<\/\1>/g)]
      .filter((match) => match[2].includes('class="mod-text"'))
      .map((match) => ({ path, body: match[2].trim() })),
  );
  assert.ok(alerts.length >= 6, `${alerts.length} alertes qui encadrent un nom`);
  for (const alert of alerts) {
    assert.match(alert.body, /^<span>[^<]*<bdi class="mod-text"[^>]*>[^<]*<\/bdi>[^<]*<\/span>$/, `${alert.path} : ${alert.body.slice(0, 120)}`);
  }
});

test("a quota refusal names the limit reached and says that a withdrawn public mod still counts", () => {
  const server = readFileSync(join(ROOT, "crates/rcord-server/src/api/marketplace.rs"), "utf8");
  for (const fragment of ["mods, the limit of this instance", "the maximum number of versions", "publications in the last 24 hours"]) {
    assert.ok(server.includes(fragment), `message du serveur : ${fragment}`);
  }
  assert.match(text.errorText(403, 40155, "you already publish 20 mods, the limit of this instance") ?? "", /nombre de mods permis par compte[^]*retirés restent comptés[^]*« Mes créations »/);
  assert.match(text.errorText(403, 40155, "this mod already holds the maximum number of versions") ?? "", /nombre de versions permis/);
  assert.match(text.errorText(403, 40155, "you already sent 10 publications in the last 24 hours") ?? "", /24 heures/);
  assert.match(text.errorText(403, 40155, "quota") ?? "", /pour le moment/);
});

test("the withdrawal confirmation says what becomes of a once public mod and of a never public one", () => {
  const creations = source("src/components/mods/MyCreations.svelte");
  assert.match(
    creations,
    /\{#if confirmId === mod\.id && mod\.status !== "revoked"\}\s*<p class="ui-hint" role="status" data-testid="creations-withdraw-hint">\s*\{mod\.version_id !== null\s*\? "[^"]*restera compté dans votre quota et son identifiant restera réservé[^"]*"\s*: "[^"]*jamais été public[^"]*libérera sa place[^"]*"\}\s*<\/p>\s*\{\/if\}\s*<div class="ui-actions">/,
  );
});
