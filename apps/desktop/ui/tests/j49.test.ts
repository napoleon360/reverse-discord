import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  COMMON_PASSWORDS,
  KEYBOARD_ROWS,
  PASSWORD_MAX_CHARS,
  backupCode,
  issueMessage,
  loginPasswordIssue,
  passwordChecks,
  passwordIssue,
  passwordStrength,
  pastedCode,
  serverLabel,
  totpDigits,
  usernameIssue,
} from "../src/lib/authForm.ts";
import {
  PROVIDERS,
  metadataLine,
  providerInfo,
  quietLine,
  readPublicConnection,
  readUserConnection,
  riotIdParts,
  taggedLabel,
  safeProfileUrl,
  unavailableHint,
} from "../src/lib/connections.ts";

const source = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");

type Vector = { password: string; username: string; issue: string | null };

const PUUID = "rG7mX2-kq_Lw9vT4bN8cJ1yH5zP0sD3fA6eU2iO7uY4tR1wQ9xC5vB8nM3lK6jZ0hG2pE7aS";

test("the interface applies exactly the server password rules", () => {
  const vectors = JSON.parse(source("../../../../crates/rcord-proto/src/password_vectors.json")) as Vector[];
  assert.ok(vectors.length >= 20);
  for (const vector of vectors) {
    assert.equal(passwordIssue(vector.password, vector.username), vector.issue, JSON.stringify(vector));
  }
  const rust = source("../../../../crates/rcord-proto/src/hardening.rs");
  const block = (name: string): string[] => {
    const start = rust.indexOf(`const ${name}`);
    const end = rust.indexOf("];", start);
    return [...rust.slice(start, end).matchAll(/"([^"]*)"/g)].map((found) => found[1]);
  };
  assert.deepEqual([...COMMON_PASSWORDS], block("COMMON_PASSWORDS"));
  assert.deepEqual([...KEYBOARD_ROWS], block("KEYBOARD_ROWS"));
  assert.match(rust, /PASSWORD_MIN_CHARS: usize = 12;/);
  assert.match(rust, new RegExp(`PASSWORD_MAX_CHARS: usize = ${PASSWORD_MAX_CHARS};`));
});

test("criteria, gauge and messages follow the typed password", () => {
  assert.deepEqual(passwordChecks("", "alice"), { length: false, distinct: false, uncommon: false, varied: false });
  assert.deepEqual(passwordChecks("aaaaaaaaaaaa", "alice"), {
    length: true,
    distinct: true,
    uncommon: true,
    varied: false,
  });
  assert.equal(passwordChecks("alice12345!!", "alice").distinct, false);
  assert.equal(passwordChecks("Passw0rd2024", "bob").uncommon, false);
  assert.equal(passwordChecks("😀😁😂🤣😃😄", "bob").length, false, "code points, not UTF-16 units");
  assert.deepEqual(passwordStrength("", "bob"), { score: 0, label: "" });
  assert.equal(passwordStrength("azertyuiopqsd", "bob").score, 1);
  assert.equal(passwordStrength("lunecerisebo", "bob").score, 2);
  assert.equal(passwordStrength("Trombone-lune", "bob").score, 3);
  assert.equal(passwordStrength("Le chat dort sur le radiateur", "bob").score, 4);
  for (const issue of ["too_short", "too_long", "matches_username", "common", "repetitive"] as const) {
    const message = issueMessage(issue);
    assert.ok(message.length > 20 && !/password|undefined/.test(message), message);
  }
  assert.equal(loginPasswordIssue(""), "Indiquez votre mot de passe.");
  assert.equal(loginPasswordIssue("x"), null);
});

test("usernames are checked as the server does, only when registering", () => {
  assert.equal(usernameIssue("   ", "login"), "Indiquez votre nom d'utilisateur.");
  assert.equal(usernameIssue("a b", "login"), null);
  assert.equal(usernameIssue("a b", "register")?.includes("sans espace"), true);
  assert.equal(usernameIssue("x", "register") !== null, true);
  assert.equal(usernameIssue("Zoé_42.dev", "register"), null);
  assert.equal(usernameIssue("a".repeat(33), "register") !== null, true);
  assert.equal(usernameIssue(" alice ", "register"), null);
});

test("two-factor codes are cleaned when typed or pasted", () => {
  assert.equal(totpDigits("12 34-56 78"), "123456");
  assert.deepEqual(pastedCode(" 123 456 "), { kind: "totp", value: "123456" });
  assert.deepEqual(pastedCode("123-456"), { kind: "totp", value: "123456" });
  assert.deepEqual(pastedCode("ABCD-EFGH-IJKL-MN23"), { kind: "backup", value: "abcd-efgh-ijkl-mn23" });
  assert.deepEqual(pastedCode("abcdefghijklmn23"), { kind: "backup", value: "abcd-efgh-ijkl-mn23" });
  assert.equal(pastedCode("12345"), null);
  assert.equal(pastedCode("abcd-efgh-ijkl-mn01"), null, "0 and 1 are not in the backup alphabet");
  assert.equal(backupCode("abcd efgh ijkl mnop"), "abcd-efgh-ijkl-mnop");
  assert.equal(serverLabel("https://pi.tailnet.ts.net/"), "pi.tailnet.ts.net");
  assert.equal(serverLabel("127.0.0.1:8080"), "127.0.0.1:8080");
  assert.equal(serverLabel(""), null);
});

test("Riot Games is offered, never linked and shown as gameName#tagLine", () => {
  const riot = providerInfo("riot");
  assert.equal(riot.label, "Riot Games");
  assert.equal(riot.color, "#eb0029");
  assert.deepEqual(riot.hosts, []);
  assert.ok(riot.paths.length >= 3);
  assert.equal(PROVIDERS[PROVIDERS.length - 1].id, "domain");
  assert.equal(safeProfileUrl("https://www.leagueoflegends.com/", "riot"), null);
  assert.equal(safeProfileUrl("https://alice.dev", "domain"), "https://alice.dev/");
  assert.match(unavailableHint("riot"), /approuvée par Riot/);
  assert.deepEqual(riotIdParts("Hide on bush#KR1"), { game: "Hide on bush", tag: "KR1" });
  assert.equal(riotIdParts("sans-tag"), null);
  assert.equal(riotIdParts("#KR1"), null);
  assert.equal(riotIdParts("Faker#"), null);
  const own = readUserConnection({
    id: "7",
    provider: "riot",
    external_id: PUUID,
    name: "Faker#KR1",
    profile_url: "https://evil.example/",
    verified: true,
    metadata: {},
    show_on_profile: true,
    show_metadata: true,
    show_activity: false,
    refreshable: true,
    created_at: 1,
    refreshed_at: 2,
  });
  assert.ok(own !== null);
  assert.equal(own.provider, "riot");
  assert.equal(own.profile_url, null);
  assert.equal(metadataLine("riot", own.metadata), null);
  assert.match(quietLine("riot"), /Actualiser/);
  assert.equal(quietLine("github"), "Aucun détail public pour ce compte.");
  const shown = readPublicConnection({ id: "7", provider: "riot", name: "Faker#KR1", verified: true });
  assert.equal(shown?.name, "Faker#KR1");
});

test("the redesigned sign-in screen keeps its contracts", () => {
  const screen = source("../src/components/LoginScreen.svelte");
  for (const id of [
    "login-server",
    "login-username",
    "login-password",
    "login-submit",
    "register-submit",
    "register-invite",
    "login-totp",
    "login-totp-hint",
    "login-saved-accounts",
    "open-privacy",
    "registration-closed",
    "auth-error",
    "password-toggle",
    "password-strength",
    "password-policy",
    "caps-lock",
    "auth-offline",
  ]) {
    assert.ok(screen.includes(`data-testid="${id}"`) || screen.includes(`"${id}"`), id);
  }
  assert.ok(screen.includes('aria-live="polite"'));
  assert.ok(!screen.includes('role="alert"'), "polite announcements only");
  assert.ok(screen.includes('autocomplete="one-time-code"'));
  assert.ok(screen.includes('registering ? "new-password" : "current-password"'));
  assert.ok(screen.includes("prefers-reduced-motion"));
  assert.ok(!/\{@html|innerHTML|style="/.test(screen));
  assert.ok(!/#[0-9a-fA-F]{3,6}\b(?!\s*30%)/.test(screen.replace(/#000 30%/, "")), "colours come from tokens");
  assert.ok(!/(?<!\p{L})(ton|tu|toi|tes)(?!\p{L})/u.test(screen), "the screen speaks formally");
  const profile = source("../src/components/ProfileConnections.svelte");
  assert.ok(profile.includes('data-testid="profile-connection-copy"'));
  assert.ok(profile.includes("Copier le ${kind}"));
  assert.equal(taggedLabel("riot"), "Riot ID");
});
