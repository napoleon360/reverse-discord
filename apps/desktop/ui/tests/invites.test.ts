import assert from "node:assert/strict";
import { test } from "node:test";
import type { DmChannel, InviteInfo, Relationship, User } from "../src/lib/api.ts";
import {
  DEFAULT_INVITE,
  EXPIRY_CHOICES,
  NO_LIMIT,
  USE_CHOICES,
  counted,
  filterTargets,
  inviteNotice,
  inviteTargets,
  reusableInvite,
} from "../src/lib/inviteOptions.ts";
import {
  MAX_INVITE_CARDS,
  inviteCodeFrom,
  inviteCodeOf,
  inviteCodesIn,
  inviteLink,
  invitePathCode,
  isInviteCode,
} from "../src/lib/invites.ts";

const SERVER = "https://pi.tailnet.ts.net";
const CODE = "0123456789abcdef";

function user(id: string, username: string, displayName: string | null = null): User {
  return { id, username, display_name: displayName, avatar_url: null };
}

function invite(patch: Partial<InviteInfo>): InviteInfo {
  return {
    code: "aaaa",
    guild_id: "9",
    inviter_id: "1",
    max_uses: null,
    uses: 0,
    expires_at: null,
    created_at: 1_000,
    ...patch,
  };
}

test("an invitation link is the server address followed by /invite/<code>", () => {
  assert.equal(inviteLink(SERVER, "AbC12345"), "https://pi.tailnet.ts.net/invite/AbC12345");
  assert.equal(inviteLink(`${SERVER}/`, CODE), `${SERVER}/invite/${CODE}`);
  assert.equal(inviteLink("http://127.0.0.1:8080", CODE), `http://127.0.0.1:8080/invite/${CODE}`);
  assert.equal(invitePathCode(`/invite/${CODE}`), CODE);
  assert.equal(invitePathCode(`/invite/${CODE}/`), CODE);
  assert.equal(invitePathCode("/invite/"), null);
  assert.equal(invitePathCode("/invite/a/b"), null);
  assert.equal(invitePathCode("/invites/abc"), null);
  assert.equal(invitePathCode("/"), null);
  assert.ok(isInviteCode("A-b_9"));
  assert.ok(!isInviteCode(""));
  assert.ok(!isInviteCode("a b"));
  assert.ok(!isInviteCode("a".repeat(65)));
});

test("only links to the current server and rcord:// links carry an invitation", () => {
  assert.equal(inviteCodeOf(`${SERVER}/invite/${CODE}`, SERVER), CODE);
  assert.equal(inviteCodeOf(`${SERVER}/invite/${CODE}/?x=1#y`, SERVER), CODE);
  assert.equal(inviteCodeOf(`https://PI.tailnet.ts.net/invite/${CODE}`, SERVER), CODE);
  assert.equal(inviteCodeOf(`https://ailleurs.example/invite/${CODE}`, SERVER), null);
  assert.equal(inviteCodeOf(`http://pi.tailnet.ts.net/invite/${CODE}`, SERVER), null);
  assert.equal(inviteCodeOf(`${SERVER}:8443/invite/${CODE}`, SERVER), null);
  assert.equal(inviteCodeOf(`${SERVER}/invite/${CODE}/suite`, SERVER), null);
  assert.equal(inviteCodeOf(`${SERVER}/api/v1/invites/${CODE}`, SERVER), null);
  assert.equal(inviteCodeOf(`rcord://invite/${CODE}`, SERVER), CODE);
  assert.equal(inviteCodeOf(`RCORD://Invite/${CODE}/`, SERVER), CODE);
  assert.equal(inviteCodeOf(`rcord://invite/${CODE}`, ""), CODE);
  assert.equal(inviteCodeOf(`rcord://settings/${CODE}`, SERVER), null);
  assert.equal(inviteCodeOf("rcord://invite/", SERVER), null);
  assert.equal(inviteCodeOf("rcord://invite/a/b", SERVER), null);
  assert.equal(inviteCodeOf("rcord://invite/a%20b", SERVER), null);
  assert.equal(inviteCodeOf(`javascript:alert(1)//invite/${CODE}`, SERVER), null);
  assert.equal(inviteCodeOf(`${SERVER}/invite/${CODE}`, ""), null);
  assert.equal(inviteCodeOf("pas un lien", SERVER), null);
  assert.equal(inviteCodeOf(`https://ailleurs.example/invite/${CODE}`, null), CODE);
});

test("the join field takes a full link, a link without scheme or a bare code", () => {
  assert.equal(inviteCodeFrom(`  ${CODE} `), CODE);
  assert.equal(inviteCodeFrom(`${SERVER}/invite/${CODE}`), CODE);
  assert.equal(inviteCodeFrom(`http://127.0.0.1:8080/invite/${CODE}`), CODE);
  assert.equal(inviteCodeFrom(`pi.tailnet.ts.net/invite/${CODE}`), CODE);
  assert.equal(inviteCodeFrom(`rcord://invite/${CODE}`), CODE);
  assert.equal(inviteCodeFrom(""), null);
  assert.equal(inviteCodeFrom("deux mots"), null);
  assert.equal(inviteCodeFrom(`${SERVER}/channels/${CODE}`), null);
  assert.equal(inviteCodeFrom(`ftp://pi.tailnet.ts.net/invite/${CODE}`), null);
});

test("messages reveal the invitations they link to, once each, outside code and spoilers", () => {
  assert.deepEqual(inviteCodesIn("bonjour", SERVER), []);
  assert.deepEqual(inviteCodesIn(`Viens : ${SERVER}/invite/${CODE}.`, SERVER), [CODE]);
  assert.deepEqual(inviteCodesIn(`(${SERVER}/invite/${CODE})`, SERVER), [CODE]);
  assert.deepEqual(
    inviteCodesIn(`${SERVER}/invite/aaa rcord://invite/bbb ${SERVER}/invite/aaa`, SERVER),
    ["aaa", "bbb"],
  );
  assert.deepEqual(inviteCodesIn(`https://ailleurs.example/invite/${CODE}`, SERVER), []);
  assert.deepEqual(inviteCodesIn(`\`${SERVER}/invite/${CODE}\``, SERVER), []);
  assert.deepEqual(inviteCodesIn(`\`\`\`\n${SERVER}/invite/${CODE}\n\`\`\``, SERVER), []);
  assert.deepEqual(inviteCodesIn(`||${SERVER}/invite/${CODE}||`, SERVER), []);
  assert.deepEqual(inviteCodesIn(`<${SERVER}/invite/${CODE}>`, SERVER), [CODE]);
  const many = ["a1", "b2", "c3", "d4", "e5"].map((code) => `${SERVER}/invite/${code}`).join(" ");
  assert.equal(inviteCodesIn(many, SERVER).length, MAX_INVITE_CARDS);
  assert.deepEqual(inviteCodesIn(many, SERVER), ["a1", "b2", "c3"]);
});

test("the link settings offer the requested durations and use counts", () => {
  assert.deepEqual(
    EXPIRY_CHOICES.map((choice) => choice.value),
    [1800, 3600, 21_600, 43_200, 86_400, 604_800, NO_LIMIT],
  );
  assert.deepEqual(
    EXPIRY_CHOICES.map((choice) => choice.label),
    ["30 minutes", "1 heure", "6 heures", "12 heures", "1 jour", "7 jours", "Jamais"],
  );
  assert.deepEqual(
    USE_CHOICES.map((choice) => choice.value),
    [NO_LIMIT, 1, 5, 10, 25, 50, 100],
  );
  assert.equal(USE_CHOICES[0].label, "Illimité");
  assert.deepEqual(DEFAULT_INVITE, { ttlSecs: 604_800, maxUses: NO_LIMIT });
  assert.equal(inviteNotice(DEFAULT_INVITE), "Votre lien d'invitation expire dans 7 jours.");
  assert.equal(
    inviteNotice({ ttlSecs: NO_LIMIT, maxUses: NO_LIMIT }),
    "Votre lien d'invitation n'expire jamais.",
  );
  assert.equal(
    inviteNotice({ ttlSecs: 3600, maxUses: 5 }),
    "Votre lien d'invitation expire dans 1 heure, ou après 5 utilisations.",
  );
  assert.equal(
    inviteNotice({ ttlSecs: NO_LIMIT, maxUses: 1 }),
    "Votre lien d'invitation n'expire jamais, ou après 1 utilisation.",
  );
  assert.equal(counted(0, "membre"), "0 membre");
  assert.equal(counted(1, "membre"), "1 membre");
  assert.equal(counted(12, "membre"), "12 membres");
});

test("an existing invitation is reused only with the same settings and enough time left", () => {
  const week = 604_800;
  const now = 10_000;
  const mine = invite({ code: "mine", expires_at: 1_000 + week });
  assert.equal(reusableInvite([mine], "1", DEFAULT_INVITE, now)?.code, "mine");
  assert.equal(reusableInvite([mine], "2", DEFAULT_INVITE, now), null);
  assert.equal(reusableInvite([mine], "1", { ttlSecs: 3600, maxUses: NO_LIMIT }, now), null);
  assert.equal(reusableInvite([mine], "1", { ttlSecs: week, maxUses: 5 }, now), null);
  assert.equal(reusableInvite([mine], "1", { ttlSecs: NO_LIMIT, maxUses: NO_LIMIT }, now), null);
  assert.equal(reusableInvite([mine], "1", DEFAULT_INVITE, 1_000 + week / 2 + 1), null);
  assert.equal(reusableInvite([mine], "1", DEFAULT_INVITE, 1_000 + week / 2)?.code, "mine");

  const forever = invite({ code: "forever" });
  const unlimited = { ttlSecs: NO_LIMIT, maxUses: NO_LIMIT };
  assert.equal(reusableInvite([mine, forever], "1", unlimited, now)?.code, "forever");
  assert.equal(reusableInvite([forever], "1", DEFAULT_INVITE, now), null);

  const single = invite({ code: "single", max_uses: 1 });
  const once = { ttlSecs: NO_LIMIT, maxUses: 1 };
  assert.equal(reusableInvite([single], "1", once, now)?.code, "single");
  assert.equal(reusableInvite([{ ...single, uses: 1 }], "1", once, now), null);
  const used = invite({ code: "used", uses: 4 });
  assert.equal(reusableInvite([used], "1", unlimited, now)?.code, "used");
  const recent = invite({ code: "recent", expires_at: 2_000 + week, created_at: 2_000 });
  assert.equal(reusableInvite([recent, mine], "1", DEFAULT_INVITE, now)?.code, "recent");
  assert.equal(reusableInvite([], "1", DEFAULT_INVITE, now), null);
});

test("friends and conversations are listed once, without members, blocked users or oneself", () => {
  const me = user("1", "moi");
  const alice = user("2", "alice", "Alice L.");
  const bob = user("3", "bob");
  const carol = user("4", "carol");
  const dave = user("5", "dave");
  const erin = user("6", "erin", "Érin");
  const dms: DmChannel[] = [
    { id: "50", is_group: false, name: null, recipients: [me, alice] },
    { id: "51", is_group: true, name: "Projet", recipients: [me, alice, bob] },
    { id: "52", is_group: true, name: null, recipients: [me, bob, carol] },
    { id: "53", is_group: false, name: null, recipients: [me, dave] },
    { id: "54", is_group: false, name: null, recipients: [me, carol] },
    { id: "55", is_group: false, name: null, recipients: [me] },
  ];
  const relationships: Relationship[] = [
    { user: alice, kind: "friend" },
    { user: bob, kind: "friend" },
    { user: dave, kind: "blocked" },
    { user: erin, kind: "friend" },
    { user: user("7", "frank"), kind: "pending_out" },
    { user: user("8", "gina"), kind: "friend" },
  ];
  const targets = inviteTargets(dms, relationships, "1", new Set(["4", "8"]));
  assert.deepEqual(
    targets.map((target) => target.key),
    ["user:2", "dm:51", "dm:52", "user:3", "user:6"],
  );
  assert.deepEqual(targets[0], {
    key: "user:2",
    dmId: "50",
    userId: "2",
    title: "Alice L.",
    subtitle: "@alice",
    avatarUrl: null,
    group: false,
  });
  assert.equal(targets[1].title, "Projet");
  assert.equal(targets[1].subtitle, "Groupe · 3 membres");
  assert.equal(targets[1].userId, null);
  assert.equal(targets[2].title, "bob, carol");
  assert.deepEqual(
    { dmId: targets[3].dmId, userId: targets[3].userId, title: targets[3].title },
    { dmId: null, userId: "3", title: "bob" },
  );

  assert.equal(filterTargets(targets, "").length, 5);
  assert.deepEqual(
    filterTargets(targets, "  ALICE ").map((target) => target.key),
    ["user:2"],
  );
  assert.deepEqual(
    filterTargets(targets, "erin").map((target) => target.key),
    ["user:6"],
  );
  assert.deepEqual(
    filterTargets(targets, "groupe pro").map((target) => target.key),
    ["dm:51"],
  );
  assert.deepEqual(filterTargets(targets, "personne"), []);
  assert.deepEqual(inviteTargets([], [], null, new Set()), []);
});
