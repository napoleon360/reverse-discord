import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { before, test } from "node:test";
import { sensitiveScreenShown } from "../src/lib/protectedScreen.ts";
import { installPage } from "./support/dom.ts";
import { lineageOf, onDocument, parseMarkup } from "./support/markup.ts";
import type { MarkupNode } from "./support/markup.ts";
import { Code, renderComponent, sharedModule } from "./support/render.ts";
import { secretTypes, sourceFiles, sweep } from "./support/secretSweep.ts";
import type { Exemption } from "./support/secretSweep.ts";

type Store = typeof import("../src/lib/store.ts");
type Screen = { path: string; props?: Record<string, unknown>; state?: Record<string, unknown>; testid: string };

const LABEL = "data-rcord-protected";
const COMPONENTS = sourceFiles(".svelte");
const CARRIERS = secretTypes(sourceFiles(".ts").map((entry) => entry.source));

const NOT_SECRET: readonly Exemption[] = [
  ["components/AccountLinkDialog.svelte", "problem", "what is wrong with the new password"],
  ["components/BotModalDialog.svelte", "minutes", "how long a form stays open"],
  ["components/CodeBlock.svelte", "token.text", "a word of the source code being coloured"],
  ["components/SearchBar.svelte", "token.kind", "a word of the search being typed"],
  ["components/SearchBar.svelte", "token.label", "a word of the search being typed"],
  ["components/SearchBar.svelte", "`Retirer le filtre ${token.kind}: ${token.label}`", "a word of the search being typed"],
  ["components/DmConversation.svelte", "secretLock", "the reason why nothing can be sent"],
  ["components/activities/Connect4Board.svelte", "names[board.strikes[0] > 0 ? 0 : 1]", "the piece of a game"],
  ["components/activities/GarticRoom.svelte", "play.ready", "a number of players"],
  ["components/activities/GarticRoom.svelte", "play.total", "a number of players"],
  ["components/activities/PokerRoom.svelte", "board.handsPlayed", "a number of hands"],
  ["components/activities/PokerRoom.svelte", "chips(board.total)", "the chips of a game"],
  ["components/guild/GuildAutomations.svelte", "variable.token", "the name of a template variable"],
  ["components/settings/ConnectionsSettings.svelte", "providerInfo(codeFor).label", "the name of a provider, in the label of a field the rule sees"],
  ["components/settings/ConnectionsSettings.svelte", "target.name", "the public name of a linked account"],
  ["components/settings/DeveloperPortal.svelte", "selected.name", "the name of an application"],
  ["components/settings/DeveloperSettings.svelte", "endpoint.value", "public addresses and the user id, masked for streamers only"],
];

const COPIED: Record<string, string> = {
  "components/guild/GuildPublicWeb.svelte": "the address of a page that anyone may already read",
  "components/CodeBlock.svelte": "the source code of a message",
  "components/GuildMenu.svelte": "the id of a server",
  "components/InviteModal.svelte": "an invitation, meant to be sent",
  "components/MemberPopout.svelte": "the id of a person",
  "components/ProfileConnections.svelte": "the public name of a linked account",
  "components/ScheduledDrawer.svelte": "a message one has written",
  "components/activities/ChessBoard.svelte": "the moves or the position of a game",
  "components/activities/GameResultCard.svelte": "the moves of a game",
  "components/activities/TriviaLobby.svelte": "the model of a quiz file",
  "components/guild/GuildAccess.svelte": "the chosen address of a server, meant to be sent",
  "components/settings/AdvancedSettings.svelte": "a description of the device, without its account",
  "components/settings/DeveloperSettings.svelte": "public addresses and the user id",
  "components/settings/EngineCapabilities.svelte": "yes or no for each function of the web engine, and its version",
  "lib/games/chessReviewView.ts": "the moves or the position of a game",
  "lib/menus.ts": "ids, links and the text of a message",
};

const MEASURE = /\b(?:getBoundingClientRect|getClientRects|getComputedStyle)\(|\.(?:client|offset|scroll)(?:Width|Height)\b|\.offset(?:Top|Left)\b/;
const GESTURE = "measured again at each gesture";
const FOLLOWED = "measured again by a ResizeObserver";
const REVEALED = "used at once to bring a line into view";
const PLACED = "the place of a card, read when it opens";

const MEASURED: Record<string, string> = {
  "components/ChannelHeader.svelte": FOLLOWED,
  "components/ClipTimeline.svelte": GESTURE,
  "components/DmConversation.svelte": FOLLOWED,
  "components/MediaGalleryView.svelte": GESTURE,
  "components/MessageList.svelte": FOLLOWED,
  "components/ServerList.svelte": GESTURE,
  "components/StreamPreviewCard.svelte": PLACED,
  "components/ThreadPanel.svelte": REVEALED,
  "components/VoiceConnectionTab.svelte": GESTURE,
  "components/VoiceNotePlayer.svelte": GESTURE,
  "components/WhiteboardStage.svelte": GESTURE,
  "components/activities/ChessBoard.svelte": GESTURE,
  "components/activities/PetitBacLobby.svelte": GESTURE,
  "components/activities/SketchCanvas.svelte": GESTURE,
  "components/activities/SketchRoom.svelte": REVEALED,
  "components/activities/review/EvalCurve.svelte": GESTURE,
  "components/activities/review/ReviewBoard.svelte": GESTURE,
  "components/activities/review/ReviewMoves.svelte": REVEALED,
  "components/guild/InsightsChart.svelte": GESTURE,
  "lib/a11y.ts": "asked again for each key",
  "lib/appearance.ts": "computed again with each change of theme",
  "lib/channelDrag.ts": GESTURE,
  "lib/composeGuard.ts": "the place where one writes, measured again when it is covered and each second",
  "lib/contextMenu.ts": PLACED,
  "lib/formatGeometry.ts": "read for the format bar, which measures again",
  "lib/popout.ts": PLACED,
  "lib/scrollFocus.ts": FOLLOWED,
  "lib/store.ts": PLACED,
  "lib/tagCard.ts": PLACED,
  "lib/themeStudio.ts": "a colour of the theme itself, which leaves with it",
  "lib/tooltip.ts": PLACED,
  "overlay/main.ts": "a window of its own, which wears no theme",
};

const LABELS: Record<string, readonly string[]> = {
  "components/AccountLinkDialog.svelte": ['{link.kind === "reset" ? "password-reset" : undefined}'],
  "components/AccountSettings.svelte": ["{screen}"],
  "components/AdminPanel.svelte": ['"admin-accounts"'],
  "components/AuthAlternatives.svelte": ['"passkeys"'],
  "components/BotInvite.svelte": ['"bot-invite"'],
  "components/CallProof.svelte": ['"voice-code"', '"voice-code"'],
  "components/DmConversation.svelte": ['{secret ? "secret" : undefined}'],
  "components/EmbeddedActivityFrame.svelte": ['"activity-consent"'],
  "components/LinkConfirmModal.svelte": ['"link"'],
  "components/LoginScreen.svelte": ['"login"'],
  "components/OAuth2AuthorizeView.svelte": ['"oauth-consent"'],
  "components/NativeDialog.svelte": ['{dialog.kind === "password" ? "generated-password" : undefined}'],
  "components/SecretPanel.svelte": ['"secret"'],
  "components/SecuritySettings.svelte": ['"backup-codes"', '"totp-key"'],
  "components/SudoPrompt.svelte": ['"sudo"'],
  "components/VoiceMlsStatus.svelte": ['"voice-mls"'],
  "components/VoicePrivacyTab.svelte": ['"voice-code"'],
  "components/VoiceToolsLayer.svelte": ['{view.kind === "verify" ? "verification" : undefined}'],
  "components/guild/GuildIntegrations.svelte": ['"webhook-url"'],
  "components/mods/ModConsentModal.svelte": ['"mod-consent"'],
  "components/mods/SafeModeBanner.svelte": ['"safe-mode-banner"'],
  "components/plugins/PluginConsentModal.svelte": ['"plugin-consent"'],
  "components/plugins/PluginDialog.svelte": ['"plugin-dialog"'],
  "components/settings/AccountIdentitySettings.svelte": ['"passkeys"'],
  "components/settings/AppOauthSettings.svelte": ['"oauth-secret"'],
  "components/settings/DeveloperPortal.svelte": ['"bot-token"'],
  "components/settings/DomainVerifyDialog.svelte": ['"domain-token"'],
  "components/settings/E2eeBackupSettings.svelte": ['"encryption"'],
  "components/settings/FamilySettings.svelte": ['"family"'],
  "components/settings/QrApprovalSettings.svelte": ['"qr-code"'],
};

const WRITING: Record<string, number> = {
  "components/BotModalDialog.svelte": 1,
  "components/ChannelEdit.svelte": 1,
  "components/ClipTrimmerModal.svelte": 1,
  "components/Composer.svelte": 1,
  "components/ForumView.svelte": 1,
  "components/GuildEvents.svelte": 1,
  "components/MediaGalleryView.svelte": 1,
  "components/MessageEditor.svelte": 1,
  "components/PollComposer.svelte": 1,
  "components/ReportDialog.svelte": 1,
  "components/RequestReport.svelte": 1,
  "components/ScheduledDrawer.svelte": 1,
  "components/StatusEditor.svelte": 1,
  "components/ThreadPanel.svelte": 2,
  "components/VoiceStatusLine.svelte": 1,
  "components/WhiteboardStage.svelte": 1,
  "components/activities/CodenamesRoom.svelte": 1,
  "components/activities/GarticRoom.svelte": 1,
  "components/activities/PetitBacRoom.svelte": 1,
  "components/activities/SketchRoom.svelte": 1,
  "components/admin/SystemAnnouncements.svelte": 1,
  "components/mods/MarketDetail.svelte": 2,
};

const SETUP = '<script lang="ts">\n  import type { TotpSetup } from "../lib/api";\n  let pending = $state<TotpSetup | null>(null);\n  let codes = $state<string[]>([]);\n  let word = $state("");\n  let open = $state(false);\n  let page = $state("");\n</script>\n';

const FORGOTTEN: ReadonlyArray<readonly [what: string, forgotten: string, corrected: string]> = [
  ["a password that a button shows", '<input type={open ? "text" : "password"} autocomplete="off" bind:value={word} />', '<input type={open ? "text" : "password"} autocomplete="current-password" bind:value={word} />'],
  ["a one-time code", "<label>Code de connexion <input autocomplete=\"off\" bind:value={word} /></label>", "<label>Code de connexion <input autocomplete=\"one-time-code\" bind:value={word} /></label>"],
  ["a code named by a label placed elsewhere", '<label for="c">Code à 6 chiffres</label><p><input id="c" bind:value={word} /></p>', '<label for="c">Code à 6 chiffres</label><p><input id="c" autocomplete="one-time-code" bind:value={word} /></p>'],
  ["a recovery phrase in a large field", '<textarea aria-label="Phrase de récupération" bind:value={word}></textarea>', `<section ${LABEL}="phrase"><textarea aria-label="Phrase de récupération" bind:value={word}></textarea></section>`],
  ["a restoration key", '<input type="text" placeholder="Clé de restauration" bind:value={word} />', '<input type="password" placeholder="Clé de restauration" bind:value={word} />'],
  ["backup codes", "<ol>{#each codes as code}<li>{code}</li>{/each}</ol><p>Codes de secours : {codes.join(\" \")}</p>", `<div ${LABEL}="codes"><ol>{#each codes as code}<li>{code}</li>{/each}</ol><p>Codes de secours : {codes.join(" ")}</p></div>`],
  ["a key under a neutral name", "{#if pending !== null}<p>{pending.uri}</p>{/if}", `{#if pending !== null}<p ${LABEL}="key">{pending.uri}</p>{/if}`],
  ["a key kept in an attribute", "<p title={pending?.secret}>Clé</p>", `<p ${LABEL}="key" title={pending?.secret}>Clé</p>`],
  ["a key inside the place where one writes to somebody", `<form ${LABEL}="compose"><p>{pending?.secret}</p></form>`, `<form ${LABEL}="key"><p>{pending?.secret}</p></form>`],
  ["a key drawn by a script", "<canvas use:draw={pending?.uri}></canvas>", `<canvas ${LABEL}="key" use:draw={pending?.uri}></canvas>`],
  ["a stream key under a neutral name", "<p>Clé de diffusion</p><code>{page}</code>", `<div ${LABEL}="stream"><p>Clé de diffusion</p><code>{page}</code></div>`],
  ["a pairing code under a neutral name", "<p>Code d'appairage : <b>{page}</b></p>", `<p ${LABEL}="pairing">Code d'appairage : <b>{page}</b></p>`],
  ["a code to type on another device", "{#if open}<p>Saisissez ce code sur votre téléphone</p><output>{page}</output>{/if}", `{#if open}<div ${LABEL}="code"><p>Saisissez ce code sur votre téléphone</p><output>{page}</output></div>{/if}`],
  ["a value nobody else should see", "<p>Ne la communiquez à personne : <b>{page}</b></p>", `<p ${LABEL}="value">Ne la communiquez à personne : <b>{page}</b></p>`],
  ["a code received by mail", "<label>Code reçu par e-mail <input bind:value={page} /></label>", '<label>Code reçu par e-mail <input autocomplete="one-time-code" bind:value={page} /></label>'],
  ["a value announced as shown only once", "<p>Copiez-la : elle ne sera plus jamais affichée. <b>{page}</b></p>", `<p ${LABEL}="once">Copiez-la : elle ne sera plus jamais affichée. <b>{page}</b></p>`],
  ["a secret given to another component", "<Panel codes={pending?.secret} />", `<div ${LABEL}="key"><Panel codes={pending?.secret} /></div>`],
  ["a label given to a component instead of an element", `<Panel ${LABEL}="key"><p>{pending?.secret}</p></Panel>`, `<Panel><p ${LABEL}="key">{pending?.secret}</p></Panel>`],
  ["a label that depends on something else", `<div ${LABEL}={open ? "key" : undefined}>{#if pending !== null}<p>{pending.secret}</p>{/if}</div>`, `<div ${LABEL}={open ? "key" : undefined}>{#if open && pending !== null}<p>{pending.secret}</p>{/if}</div>`],
  ["a snippet shown twice, once outside the label", `{#snippet key()}<p>{pending?.secret}</p>{/snippet}<div ${LABEL}="key">{@render key()}</div>{@render key()}`, `{#snippet key()}<p>{pending?.secret}</p>{/snippet}<div ${LABEL}="key">{@render key()}</div>`],
];

const UNREADABLE: ReadonlyArray<readonly [what: string, source: string]> = [
  ["raw HTML", "<p>{@html page}</p>"],
  ["spread attributes", "<input {...{ type: page }} />"],
  ["an element chosen while running", "<svelte:element this={page} />"],
  ["a computed type", "<input type={page} bind:value={word} />"],
  ["an editable block", '<div contenteditable="true"></div>'],
  ["written text", "<p bind:textContent={page} contenteditable></p>"],
];

const USER = { id: "1", username: "nora", display_name: "Nora", avatar_url: null };
const ACCOUNT = { totp_enabled: false, backup_codes_outdated: false, email: null, pending_email: null, storage_used_bytes: 0, storage_quota_bytes: 100, max_file_bytes: 10, passkey_count: 0 };
const TOTP = { secret: "JBSWY3DPEHPK3PXP", uri: "otpauth://totp/rcord:nora?secret=JBSWY3DPEHPK3PXP&issuer=rcord" };
const ROBOT = { id: "5", name: "Robot", description: "", intents: 0, icon_url: null, created_at: 1, guild_count: 1, bot: { id: "6", username: "robot", display_name: "Robot" } };
const nothing = (): void => undefined;

const SHOWN_SECRETS: ReadonlyArray<Screen & { says: string }> = [
  { path: "SecuritySettings", props: { part: "totp" }, state: { pending: TOTP }, testid: "totp-secret", says: "JBSW Y3DP EHPK 3PXP" },
  { path: "SecuritySettings", props: { part: "totp" }, state: { pending: TOTP }, testid: "totp-qr", says: "" },
  { path: "SecuritySettings", props: { part: "totp" }, state: { backupCodes: ["abcd-efgh-ijkl-mnop"] }, testid: "totp-backup-code", says: "abcd-efgh-ijkl-mnop" },
  { path: "settings/DeveloperPortal", state: { applications: [ROBOT], selectedId: "5", tab: "bot", loading: false, token: { applicationId: "5", value: "robot-token" } }, testid: "portal-token-value", says: "robot-token" },
  { path: "settings/AppOauthSettings", props: { applicationId: "5", name: "Site" }, state: { settings: { application_id: "5", redirect_uris: [], public_client: false, has_secret: true, version: 2 }, secret: "client-secret" }, testid: "portal-oauth-secret-value", says: "client-secret" },
  { path: "guild/GuildIntegrations", props: { guildId: "7" }, state: { loaded: true, revealed: { id: "9", url: "https://rcord.test/hooks/9/token" } }, testid: "webhook-url", says: "https://rcord.test/hooks/9/token" },
  { path: "VoiceMlsStatus", testid: "voice-mls-authenticator", says: "a1b2" },
  { path: "NativeDialog", props: { onclose: nothing, dialog: { kind: "password", secret: "made-here", length: 9, symbols: false } }, testid: "native-password-value", says: "made-here" },
  { path: "settings/DomainVerifyDialog", props: { onclose: nothing, onverified: nothing }, state: { challenge: { domain: "exemple.fr", record_name: "_rcord.exemple.fr", record_value: "rcord-verify=token", well_known_url: "https://exemple.fr/rcord.txt", expires_at: 9 } }, testid: "domain-record-value", says: "rcord-verify=token" },
  { path: "settings/E2eeBackupSettings", state: { status: "ready", keyId: "0123456789abcdef0123456789abcdef" }, testid: "e2ee-backup-key", says: "0123" },
  { path: "SecretPanel", props: { channel: { id: "900", is_encrypted: true, recipients: [USER] }, title: "Nora" }, state: { open: true, code: { digits: "12345 67890", groups: ["12345", "67890"], emojis: ["🌊"] } }, testid: "secret-safety-digits", says: "12345 67890" },
  { path: "AuthAlternatives", props: { server: "" }, state: { panel: "qr", challenge: { challenge_id: "3", qr_token: "t", qr_uri: "rcord://qr-login/3/t", poll_secret: "p", expires_at: 9 } }, testid: "login-qr-code", says: "" },
  { path: "settings/FamilySettings", state: { links: [], code: { code: "ab".repeat(32), qr_text: "rcord-famille:ab", expires_at: 9 } }, testid: "family-code", says: "abababab abababab" },
  { path: "settings/FamilySettings", state: { links: [], code: { code: "ab".repeat(32), qr_text: "rcord-famille:ab", expires_at: 9 } }, testid: "family-qr", says: "" },
  { path: "settings/QrApprovalSettings", state: { pending: { challenge_id: "3", requester: { ip_addr: null, user_agent: null, browser: "Firefox" }, expires_at: 9 } }, testid: "qr-request-browser", says: "Firefox" },
  { path: "settings/AccountIdentitySettings", state: { passkeysLoaded: true, passkeys: [{ id: "2", label: "Portable", created_at: 1, last_used_at: null }] }, testid: "passkey-label", says: "Portable" },
  { path: "settings/AccountIdentitySettings", state: { passkeysLoaded: true }, testid: "passkeys-empty", says: "Aucune passkey" },
  { path: "settings/AccountIdentitySettings", state: { passkeyError: "Injoignable" }, testid: "passkeys-error", says: "Injoignable" },
];

const TYPED_SECRETS: readonly Screen[] = [
  ...["password-current", "password-new", "delete-password"].map((testid) => ({ path: "AccountSettings", props: { onclose: nothing }, testid })),
  { path: "SecuritySettings", props: { part: "totp" }, testid: "totp-password" },
  { path: "SecuritySettings", props: { part: "totp" }, state: { pending: TOTP }, testid: "totp-code" },
  { path: "LoginScreen", testid: "login-password" },
  { path: "LoginScreen", state: { revealed: true }, testid: "login-password" },
  { path: "LoginScreen", state: { revealed: true, mode: "register" }, testid: "login-password" },
  { path: "SudoPrompt", props: { settle: nothing }, testid: "sudo-secret" },
  { path: "SudoPrompt", props: { settle: nothing }, state: { useCode: true }, testid: "sudo-secret" },
  { path: "settings/ConnectionsSettings", state: { loaded: true, codeFor: "github" }, testid: "connection-claim-code" },
  { path: "settings/E2eeBackupSettings", testid: "e2ee-restore-passphrase" },
];

let app: Store["app"];

before(async () => {
  installPage();
  const define = (name: string, value: unknown): void => void Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  define("navigator", { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" });
  onPhone(false);
  ({ app } = await sharedModule<Store>("lib/store"));
  signIn({});
  const { mlsView } = await sharedModule<typeof import("../src/lib/voiceMlsStatus.ts")>("lib/voiceMlsStatus");
  mlsView.set({ phase: "synced", channelId: "1", epoch: 3, members: ["1", "2"], confirmed: true, retrying: false, authenticator: "a1b2c3d4e5f60718293a4b5c6d7e8f90", detail: null });
});

function onPhone(phone: boolean): void {
  const query = { matches: phone, addEventListener: nothing, removeEventListener: nothing };
  Object.defineProperty(globalThis, "matchMedia", { configurable: true, writable: true, value: (text: string) => (text === "(max-width: 767px)" ? query : { ...query, matches: false }) });
}

function signIn(account: Record<string, unknown>): void {
  app.update((state) => ({ ...state, user: USER, account: { ...ACCOUNT, ...account }, activeGuildId: "7", guilds: [{ id: "7", owner_id: "1", name: "Atelier" }], instance: { qr_login_enabled: true } }) as never);
}

async function render({ path, props = {}, state = {} }: Omit<Screen, "testid">): Promise<MarkupNode> {
  return parseMarkup(await renderComponent(path, props, state));
}

function themeStops(root: MarkupNode): boolean {
  return onDocument(root, sensitiveScreenShown);
}

function judged(source: string): string[] {
  return sweep([{ file: "components/Trial.svelte", source: `${SETUP}${source}` }], CARRIERS).findings.map((finding) => finding.why);
}

test("no component takes or shows a secret where the rule that stops the themes would not see it", () => {
  const report = sweep(COMPONENTS, CARRIERS, NOT_SECRET);
  assert.deepEqual(report.findings, []);
  assert.deepEqual(NOT_SECRET.filter((entry) => !report.spent.has(entry)), [], "an exemption that serves no more is removed");
  assert.ok(report.secretFields > 0 && report.secretDisplays > NOT_SECRET.length, "the sweep still recognises the known screens");
});

test("a sensitive screen that forgets the rule is refused, and accepted once it follows it", () => {
  for (const [what, forgotten, corrected] of FORGOTTEN) {
    assert.notDeepEqual(judged(forgotten), [], what);
    assert.deepEqual(judged(corrected), [], what);
  }
  for (const [what, source] of UNREADABLE) {
    assert.notDeepEqual(judged(source), [], what);
  }
});

test("no script of the interface builds a field or writes markup, which the sweep would not read", () => {
  const written = /\.(?:inner|outer)HTML\b|insertAdjacentHTML|document\.write|DOMParser|createContextualFragment|setHTML|createElement(?:NS)?\((?:[^)]*,\s*)?["'`](?:input|textarea)["'`]/;
  for (const { file, source } of [...COMPONENTS, ...sourceFiles(".ts")]) {
    assert.doesNotMatch(source, written, file);
  }
});

test("the list of labelled screens is complete, and a label neither comes nor goes unnoticed", () => {
  const found = COMPONENTS.map(({ file, source }) => [file, [...source.matchAll(/\bdata-rcord-protected=("[^"]*"|\{[^}]*\})/g)].map(([, value]) => value).sort()] as const);
  const kept = found.map(([file, labels]) => [file, labels.filter((label) => label !== '"compose"')] as const);
  assert.deepEqual(Object.fromEntries(kept.filter(([, labels]) => labels.length > 0)), LABELS);
  const writing = found.map(([file, labels]) => [file, labels.filter((label) => label === '"compose"').length] as const);
  assert.deepEqual(Object.fromEntries(writing.filter(([, count]) => count > 0)), WRITING);
});

test("whatever a button copies comes from a labelled screen or is known not to be a secret", () => {
  const copying = [...COMPONENTS, ...sourceFiles(".ts")].filter(({ source }) => /\bwriteText\(/.test(source)).map(({ file }) => file);
  assert.deepEqual(copying.filter((file) => !(file in LABELS)).sort(), Object.keys(COPIED).sort());
});

test("a script that measures the page measures it again when a theme leaves, or is known to keep nothing a secret needs", () => {
  const measuring = [...COMPONENTS, ...sourceFiles(".ts")].filter(({ source }) => MEASURE.test(source));
  const deaf = measuring.filter(({ source }) => !source.includes('addEventListener("resize"')).map(({ file }) => file);
  assert.deepEqual(deaf.sort(), Object.keys(MEASURED).sort());
});

test("each secret shown without a field sits on a screen whose label alone stops the themes", async () => {
  for (const { says, testid, ...screen } of SHOWN_SECRETS) {
    const root = await render(screen);
    const node = root.all(`[data-testid="${testid}"]`)[0];
    assert.ok(node?.words().startsWith(says), `${testid}: ${node?.words()}`);
    assert.equal(themeStops(lineageOf(node)), true, testid);
    assert.equal(themeStops(lineageOf(node, [LABEL])), false, `${testid}: nothing but the label protects it`);
  }
});

test("the four screens where one decides on what is written stop the themes, whole, for as long as they ask", async () => {
  const session = { activity_id: "9", name: "Quiz", session_id: "1", channel_id: "2", guild_id: "7", seq: 0 };
  const link = { path: "LinkConfirmModal", props: { url: "https://vrai.example/x", label: "https://banque.example", onclose: nothing } };
  const robot = { path: "BotInvite", props: { onclose: nothing } };
  const preview = { id: "5", name: "Robot", description: null, icon_url: null, guilds: [{ id: "7", name: "Atelier" }] };
  const site = { path: "OAuth2AuthorizeView", props: { onclose: nothing } };
  const signIn = { account_id: "1", application_id: "5", name: "Site", description: "", icon_url: null, verified: false, scopes: ["identify", "email"], returns_to: { uri: "https://site.example/retour", host: "site.example", local: false }, email: "nora@example.org", sheltered: false };
  const identity = { path: "EmbeddedActivityFrame", props: { session } };
  const mounted = new Code('{ status: "mounted", key: 1, src: "about:blank", entry: "about:blank", host: { emit: () => undefined } }');
  const address = window.location;
  const asked: ReadonlyArray<Omit<Screen, "testid"> & { needs: Record<string, string>; search?: string }> = [
    { ...link, needs: { "link-confirm-host": "vrai.example", "link-confirm-mismatch": "Attention", "link-confirm-go": "Continuer" } },
    { ...robot, state: { preview }, search: "?permissions=2048", needs: { "bot-invite-permissions": "Administrateur", "bot-invite-authorize": "Autoriser" } },
    { ...robot, state: { preview }, search: "?permissions=0", needs: { "bot-invite-authorize": "Autoriser" } },
    { ...site, state: { preview: signIn }, search: "?client_id=5&scope=identify%20email", needs: { "oauth-host": "site.example", "oauth-email": "nora@example.org", "oauth-accept": "Autoriser", "oauth-refuse": "Refuser" } },
    { ...identity, state: { view: mounted, consent: new Code("{ settle: () => undefined }") }, needs: { "activity-consent": "", "activity-consent-allow": "Autoriser", "activity-consent-deny": "Refuser" } },
  ];
  for (const { needs, search = "", ...screen } of asked) {
    Object.defineProperty(window, "location", { configurable: true, writable: true, value: { ...address, pathname: "/bot-invite/5", search } });
    const root = await render(screen);
    for (const [testid, says] of Object.entries(needs)) {
      const node = root.one(testid);
      assert.ok(node.words().includes(says), `${testid}: ${node.words()}`);
      assert.equal(themeStops(lineageOf(node)), true, testid);
      assert.equal(themeStops(lineageOf(node, [LABEL])), false, `${testid}: only the label stops the themes`);
    }
  }
  Object.defineProperty(window, "location", { configurable: true, writable: true, value: address });
  assert.equal(themeStops(await render({ ...identity, state: { view: mounted } })), false, "the theme comes back once the person has answered");
});

test("each secret field stops the themes by itself, without a label, even while the password can be read", async () => {
  for (const { testid, ...screen } of TYPED_SECRETS) {
    const node = (await render(screen)).one(testid);
    assert.equal(themeStops(lineageOf(node, [LABEL])), true, `${testid} ${JSON.stringify(screen.state ?? {})}`);
    assert.equal(themeStops(lineageOf(node, [LABEL, "type", "autocomplete"])), false, testid);
  }
  assert.equal((await render({ path: "LoginScreen", state: { revealed: true } })).one("login-password").getAttribute("type"), "text");
  signIn({ totp_enabled: true });
  for (const testid of ["totp-disable-password", "totp-disable-code", "totp-renew-password", "totp-renew-code"]) {
    const node = (await render({ path: "SecuritySettings", props: { part: "totp" } })).one(testid);
    assert.equal(themeStops(lineageOf(node, [LABEL])), true, testid);
  }
  const users = [{ user: USER, is_instance_admin: false, is_disabled: false, deleted: false, storage_used_bytes: 0, storage_quota_bytes: null, guilds_owned: 0, active_sessions: 1, created_at: 1 }];
  const admin = await render({ path: "AdminPanel", props: { onclose: nothing, onsecurity: nothing }, state: { users } });
  assert.equal(themeStops(lineageOf(admin.one("admin-user-password-1"), [LABEL])), true);
  assert.equal(themeStops(lineageOf(admin.one("admin-user-search"))), true, "the list keeps one appearance while it loads and when no account matches");
  signIn({});
});

test("among the settings, only the account, the devices and the encryption keep the appearance of rcord", async () => {
  const { SETTINGS_TREE } = await sharedModule<typeof import("../src/lib/settingsTree.ts")>("lib/settingsTree");
  const stopped: string[] = [];
  for (const { id } of SETTINGS_TREE) {
    const root = await render({ path: "AccountSettings", props: { onclose: nothing, initialTab: id } });
    if (root.one("account-panel").getAttribute("data-section") === id && themeStops(root)) {
      stopped.push(id);
    }
    assert.equal(root.all('[type="password"]').length > 0, true, `${id}: the fields of the account stay in the page, hidden`);
  }
  assert.deepEqual(stopped, ["account", "devices", "encryption"]);
  const account = await render({ path: "AccountSettings", props: { onclose: nothing } });
  assert.equal(account.all(`[${LABEL}]`).length, 0, "the passkeys are still loading, or could not be loaded");
  assert.equal(themeStops(account), true);
});

test("on a phone, the list of settings keeps the theme and the page behind it does not count", async () => {
  const seen = (page: MarkupNode) => [page.one("account-panel").getAttribute("data-pane"), page.one("settings-sidebar").getAttribute("hidden") !== null, themeStops(page)];
  const opened = { path: "AccountSettings", props: { onclose: nothing, initialTab: "encryption" } };
  assert.deepEqual(seen(await render(opened)), ["page", false, true], "a wide window shows the list next to the page");
  onPhone(true);
  try {
    assert.deepEqual(seen(await render({ path: "AccountSettings", props: { onclose: nothing } })), ["list", false, false]);
    assert.deepEqual(seen(await render(opened)), ["page", true, true]);
  } finally {
    onPhone(false);
  }
});

test("what is marked hidden is never drawn, whatever display its own class asks for", () => {
  const sheets = [readFileSync(new URL("../src/theme.css", import.meta.url), "utf8"), ...COMPONENTS.map((entry) => entry.source)];
  const forced = sheets.flatMap((source) => [...source.matchAll(/([^{}]+)\{[^{}]*display:\s*([\w-]+)\s*!important/g)].map((rule) => `${rule[1].trim()} { ${rule[2]} }`));
  assert.deepEqual(forced, ["[hidden] { none }"]);
});

test("no theme can scroll a page by itself: the refusal is in a layer without a name, which no theme can open again", () => {
  const sheet = readFileSync(new URL("../src/theme.css", import.meta.url), "utf8");
  const layers = [...sheet.matchAll(/@layer\s*([\w-]*)\s*\{\s*([^{}]*?)\s*\{([^{}]*)\}/g)].map(([, name, target, body]) => [name, target, ...body.split(";").map((line) => line.trim()).filter((line) => line !== "")]);
  const bare = ["", " *", " *::before", " *::after", " *::backdrop"].map((part) => `:root[data-rcord-protected-bare]${part}`).join(",\n  ");
  assert.deepEqual(layers, [
    ["", "*", "scroll-snap-type: none !important", "scroll-initial-target: none !important"],
    ["", bare, "interactivity: auto !important", "pointer-events: auto !important"],
  ]);
});

test("on a labelled screen, no word takes the colour of a filled danger button, too dark to be read on a panel", () => {
  const dim = COMPONENTS.filter(({ file, source }) => file in LABELS && /[\s;{]color:\s*var\(--(?:rcord-)?danger\b/.test(source));
  assert.deepEqual(dim.map(({ file }) => file), []);
});

test("an empty private conversation can be reached with the keyboard when its text overflows", () => {
  const conversation = COMPONENTS.find(({ file }) => file === "components/DmConversation.svelte")?.source ?? "";
  assert.match(conversation, /const empty = \$derived\(\$app\.dmMessages\.length === 0\);/);
  assert.match(conversation, /const list = viewport;\s+if \(list === null \|\| !empty\) \{\s+return;\s+\}\s+list\.tabIndex = 0;\s+return \(\) => list\.removeAttribute\("tabindex"\);/);
});
