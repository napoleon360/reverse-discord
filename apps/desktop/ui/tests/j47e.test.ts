import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { animatedAvatarUrl, pickPicture } from "../src/lib/avatarPick.ts";
import { kindLabel, ofArticle } from "../src/lib/channelView.ts";
import { maskedLinkMismatch } from "../src/lib/chatV2.ts";
import { echoSegments, failureCard } from "../src/lib/companion.ts";
import { bindIssue, globalComboAllowed, normalizeCustomKeybinds } from "../src/lib/customKeybinds.ts";
import { friendRequestFailure } from "../src/lib/friendErrors.ts";
import { imageRefusal } from "../src/lib/imageRefusal.ts";
import { plainExcerpt, stripMarkdown } from "../src/lib/markdown.ts";
import { isChunkFailure } from "../src/lib/pwa.ts";
import {
  placeOfPath,
  placeOfState,
  placePath,
  preferredGuild,
  readStoredPlace,
  samePlace,
  shouldWritePath,
} from "../src/lib/place.ts";
import { distinctHint } from "../src/lib/searchTokens.ts";
import {
  LOCKED_MESSAGE,
  lockedOut,
  peerKeyChanged,
  secretSendBlock,
  unencryptedInSecret,
} from "../src/lib/secretGate.ts";
import { guildGroups } from "../src/lib/settingsTree.ts";
import { formatTimestamp } from "../src/lib/timestamps.ts";

const source = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");

const STILL = "https://chat.example/api/v1/avatars/a_42_token";
const PLAIN = "https://chat.example/api/v1/avatars/42_token";
const HOVER = { pref: "hover" as const, reduced: false };
const ALWAYS = { pref: "always" as const, reduced: false };
const REDUCED = { pref: "always" as const, reduced: true };

test("avatarPicture animates own surfaces, hovered rows and the always preference, never under reduced motion", () => {
  assert.equal(animatedAvatarUrl(STILL), `${STILL}_gif`);
  assert.equal(animatedAvatarUrl(PLAIN), null);
  assert.equal(animatedAvatarUrl("https://elsewhere.example/a_1"), null);
  assert.equal(pickPicture(STILL, { motion: HOVER }), STILL);
  assert.equal(pickPicture(STILL, { motion: HOVER, hovering: true }), `${STILL}_gif`);
  assert.equal(pickPicture(STILL, { motion: HOVER, always: true }), `${STILL}_gif`);
  assert.equal(pickPicture(STILL, { motion: ALWAYS }), `${STILL}_gif`);
  assert.equal(pickPicture(STILL, { motion: REDUCED, always: true, hovering: true }), STILL);
  assert.equal(pickPicture(PLAIN, { motion: ALWAYS, always: true }), PLAIN);
  assert.equal(pickPicture(null, { motion: ALWAYS }), null);
});

test("every surface of the audit goes through avatarPicture", () => {
  const surfaces = [
    "UserBar", "AccountSettings", "GuildProfileSettings", "RailGuild", "RailFolder", "ChannelList", "GuildSettings",
    "DmView", "GroupSettings", "CallBanner", "AccountSwitcherModal", "InviteCard", "InviteLanding", "DiscoverView",
    "DiscoverDetails", "StageView", "StageParticipants", "StreamViewer", "ReactionDetailsModal", "CloseFriendsSettings",
    "guild/GuildMembers", "VoiceInviteToast", "BotInvite", "InviteModal", "settings/OverlaySettings",
  ];
  for (const name of surfaces) {
    const code = source(`../src/components/${name}.svelte`);
    assert.ok(code.includes("avatarPicture("), `${name} uses avatarPicture`);
    assert.ok(!/avatarSource\(/.test(code), `${name} no longer renders a still-only picture`);
  }
  assert.ok(source("../src/components/UserBar.svelte").includes("always: true"));
});

test("image refusals name the real limit for each slot", () => {
  assert.match(imageRefusal("banner", 40098, 400, 10 * 1024 * 1024) ?? "", /460 images au plus en 960 × 540/);
  assert.match(imageRefusal("avatar", 40098, 400, 8 * 1024 * 1024) ?? "", /2 000 images/);
  assert.match(imageRefusal("icon", 40099, 400, 8 * 1024 * 1024) ?? "", /16 384 pixels/);
  assert.match(imageRefusal("avatar", 40100, 400, 8 * 1024 * 1024) ?? "", /illisible/);
  assert.equal(imageRefusal("avatar", null, 413, 8 * 1024 * 1024), "Image trop volumineuse : 8 Mio au plus.");
  assert.match(imageRefusal("guild-banner", 40000, 400, 10 * 1024 * 1024) ?? "", /Format refusé/);
  assert.equal(imageRefusal("avatar", null, 429, 8 * 1024 * 1024), null);
});

test("the current place is written as a channel path and read back after a reload", () => {
  const guild = placeOfState({ mode: "guild", activeGuildId: "10", activeChannelId: "20", activeDmId: null });
  assert.deepEqual(guild, { kind: "guild", guildId: "10", channelId: "20" });
  assert.equal(placePath(guild!), "/channels/10/20");
  const dm = placeOfState({ mode: "home", activeGuildId: "10", activeChannelId: "20", activeDmId: "30" });
  assert.equal(placePath(dm!), "/channels/@me/30");
  assert.equal(placePath(placeOfState({ mode: "home", activeGuildId: null, activeChannelId: null, activeDmId: null })!), "/channels/@me");
  assert.equal(placeOfState({ mode: "discover", activeGuildId: "1", activeChannelId: "2", activeDmId: null }), null);
  assert.deepEqual(placeOfPath("/channels/10/20"), guild);
  assert.deepEqual(placeOfPath("/channels/10"), { kind: "guild", guildId: "10", channelId: null });
  assert.deepEqual(placeOfPath("/channels/@me/30/"), { kind: "dm", dmId: "30" });
  assert.deepEqual(placeOfPath("/channels/@me"), { kind: "home" });
  assert.equal(placeOfPath("/channels/10/20/30"), null);
  assert.equal(placeOfPath("/invite/AbC123"), null);
  assert.ok(samePlace(placeOfPath("/channels/10/20/"), guild));
  assert.deepEqual(readStoredPlace(JSON.stringify(guild)), guild);
  assert.equal(readStoredPlace('{"kind":"guild","guildId":"x"}'), null);
  assert.equal(readStoredPlace("pas du json"), null);
  assert.equal(preferredGuild(guild, ["5", "10"]), "10");
  assert.equal(preferredGuild(guild, ["5"]), null, "a server left since then falls back to the first one");
  assert.equal(preferredGuild(dm, ["10"]), null);
  assert.ok(shouldWritePath("/") && shouldWritePath("/channels/1/2"));
  assert.ok(!shouldWritePath("/invite/AbC123") && !shouldWritePath("/bot-invite/1"));
});

test("global custom keybinds need Ctrl, Alt or Win except on function and keypad keys", () => {
  const bind = (combo: string, global: boolean) => ({ id: "k", action: "toggle-mute" as const, combo, enabled: true, global });
  assert.equal(bindIssue(bind("Shift+E", true)), "needs-modifier");
  assert.equal(bindIssue(bind("ScrollLock", true)), "global-needs-modifier");
  assert.equal(bindIssue(bind("Pause", true)), "global-needs-modifier");
  assert.equal(bindIssue(bind("Pause", false)), null, "a bare Pause stays allowed inside the window");
  assert.equal(bindIssue(bind("Ctrl+E", true)), null);
  assert.equal(bindIssue(bind("F13", true)), null);
  assert.ok(globalComboAllowed("Alt+Shift+K") && globalComboAllowed("Numpad5") && globalComboAllowed("Meta+K"));
  assert.ok(!globalComboAllowed("E") && !globalComboAllowed("Shift+1"));
  const pushed = normalizeCustomKeybinds([
    { id: "a", action: "soundboard", combo: "E", global: true, sound: "airhorn" },
    { id: "b", action: "toggle-mute", combo: "Ctrl+M", global: true },
  ]);
  assert.equal(pushed.find((entry) => entry.id === "a")?.global, false, "a server push cannot hook a bare key globally");
  assert.equal(pushed.find((entry) => entry.id === "b")?.global, true);
});

test("embed links go through the masked-link guard", () => {
  const parts = source("../src/components/AppMessageParts.svelte");
  for (const testid of ["embed-author-link", "embed-title-link", "component-link"]) {
    const at = parts.indexOf(`data-testid="${testid}"`);
    assert.ok(at > 0, testid);
    assert.ok(parts.slice(at, at + 400).includes("guardMaskedLink(event"), `${testid} is guarded`);
  }
  assert.ok(maskedLinkMismatch("https://accounts.google.com/signin", "https://evil.example/login"));
  assert.ok(!maskedLinkMismatch("Documentation", "https://docs.example/start"));
});

test("a secret conversation refuses to send to a changed key until it is confirmed", () => {
  assert.match(secretSendBlock("needs-recovery", false, "Bob") ?? "", /importez votre clé de récupération/);
  assert.match(secretSendBlock("conflict", false, "Bob") ?? "", /choisissez la clé à garder/);
  assert.match(secretSendBlock("missing", false, "Bob") ?? "", /Créez votre clé/);
  assert.match(secretSendBlock("ready", true, "Bob") ?? "", /La clé de sécurité de Bob a changé/);
  assert.equal(secretSendBlock("ready", false, "Bob"), null);
  assert.equal(secretSendBlock("loading", false, "Bob"), null);
  assert.ok(lockedOut("needs-recovery") && !lockedOut("ready") && !lockedOut("loading"));
  assert.ok(LOCKED_MESSAGE.includes("Clé absente"));
  assert.equal(peerKeyChanged(null, null, "k1"), false, "a first key is trusted on first use");
  assert.equal(peerKeyChanged(null, "k1", "k2"), true, "a key remembered before the trust store still raises the alert");
  assert.equal(peerKeyChanged({ keyId: "k1", verified: true }, "k2", "k2"), true, "the alert survives a reload until confirmed");
  assert.equal(peerKeyChanged({ keyId: "k2", verified: false }, "k2", "k2"), false);
});

test("a plain message inside a secret conversation is flagged as unencrypted", () => {
  assert.ok(unencryptedInSecret({ encrypted: null }, true));
  assert.ok(unencryptedInSecret({}, true));
  assert.ok(!unencryptedInSecret({ encrypted: { v: 1 } }, true));
  assert.ok(!unencryptedInSecret({ system_notice_kind: "security" }, true));
  assert.ok(!unencryptedInSecret({ encrypted: null }, false));
  const conversation = source("../src/components/DmConversation.svelte");
  assert.ok(conversation.includes("unencryptedInSecret(message, secret) ? UNENCRYPTED_BADGE"));
  assert.ok(conversation.includes('data-testid="secret-send-locked"'));
});

test("Echo cards render timestamp tokens instead of the raw markup", () => {
  const moment = 1_796_063_401;
  const stamp = (seconds: number, style: string) =>
    formatTimestamp(seconds, style as "R", (moment - 300) * 1000, { locale: "fr-FR" });
  const segments = echoSegments(`Echo vous le rappellera **lundi** (<t:${moment}:R>) : relire`, stamp);
  assert.deepEqual(segments.map((segment) => segment.kind), ["text", "bold", "text", "stamp", "text"]);
  assert.equal(segments[3].text, "dans 5 minutes");
  assert.ok(!segments.some((segment) => segment.text.includes("<t:")));
  assert.equal(echoSegments(`<t:${moment}:R>`)[0].text, `<t:${moment}:R>`, "without a formatter the token stays readable");
});

test("inbox and reply excerpts drop Markdown markers but keep identifiers", () => {
  assert.equal(stripMarkdown("**Nouvelle connexion** à votre compte"), "Nouvelle connexion à votre compte");
  assert.equal(stripMarkdown("salut ux_alice et __bob__ ~~vite~~"), "salut ux_alice et bob vite");
  assert.equal(stripMarkdown("> *cité* avec `code` et [lien](https://ex.example/a)"), "cité avec code et lien");
  assert.equal(plainExcerpt("**Nouvelle connexion à votre compte** depuis Chrome", 30), "Nouvelle connexion à votre com…");
});

test("friend requests and blocked calls are explained in French", () => {
  assert.match(friendRequestFailure(404, 40004, "not found"), /Aucun utilisateur ne porte ce nom/);
  assert.equal(friendRequestFailure(400, 40000, "you cannot send a friend request to yourself"), "Vous ne pouvez pas vous ajouter vous-même.");
  assert.match(friendRequestFailure(400, 40000, "unblock this user before sending a friend request"), /débloquez-le/);
  assert.match(friendRequestFailure(403, null, "missing permission"), /n'accepte pas/);
  const call = failureCard({
    status: 403, code: null, message: "missing permission", retryAfter: null, place: "call",
    blockedByMe: false, peerName: "Bob", maxFileBytes: null, now: 0,
  });
  assert.equal(call.title, "Appel impossible");
  assert.ok(call.body.includes("**Bob** n'accepte pas vos appels"));
});

test("labels, hints and member rights read naturally", () => {
  assert.equal(ofArticle(kindLabel({ kind: "voice" } as never)), "du salon vocal");
  assert.equal(ofArticle("la conférence"), "de la conférence");
  assert.ok(!distinctHint("ux_alice", "ux_alice") && !distinctHint("Alice", " alice "));
  assert.ok(distinctHint("Alice", "ux_alice"));
  const member = guildGroups("Pi", { manage: false, ban: false, audit: false, moderate: false, webhooks: false, follows: false });
  const ids = member.flatMap((group) => group.entries.map((entry) => entry.id));
  for (const hidden of ["roles", "emojis", "stickers", "soundboard", "integrations", "automations", "rules"]) {
    assert.ok(!ids.includes(hidden as never), `${hidden} is hidden from a plain member`);
  }
  const login = source("../src/components/LoginScreen.svelte");
  assert.ok(!/\b(ton|tu|toi)\b/.test(login), "the login screen speaks formally");
  for (const file of ["CreateGuildModal", "DiscoverView", "guild/GuildDiscovery", "VoiceToolsLayer", "AdminPanel"]) {
    const text = source(`../src/components/${file}.svelte`);
    assert.ok(!/\b(Choisis|Crée ton|Tu as|ton serveur|par toi|Vérifie l'orthographe|Active d'abord)\b/.test(text), file);
  }
});

test("lazy panels never throw offline and the service worker is registered at the root", () => {
  const composer = source("../src/components/Composer.svelte");
  const picker = composer.indexOf('import("./EmojiPicker.svelte")');
  assert.ok(picker > 0 && composer.slice(picker, picker + 700).includes("{:catch}"));
  assert.ok(composer.includes('data-testid="composer-more"') && composer.includes('aria-controls={extrasId}'));
  const pwa = source("../src/lib/pwa.ts");
  assert.ok(pwa.includes('"/sw.js"') && pwa.includes('scope: "/"'));
  assert.ok(!pwa.includes("document.baseURI"));
  assert.ok(isChunkFailure(new TypeError("Failed to fetch dynamically imported module: http://h/assets/emojiCatalog-x.js")));
  assert.ok(isChunkFailure(new Error("Unable to preload CSS for /assets/EmojiPicker-x.css")));
  assert.ok(!isChunkFailure(new Error("Cannot read properties of undefined")));
  assert.ok(source("../src/components/Composer.svelte").includes('import("../lib/emojiCatalog").catch(() => null)'));
});
