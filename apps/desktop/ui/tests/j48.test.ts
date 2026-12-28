import assert from "node:assert/strict";
import { test } from "node:test";
import {
  BACKUP_ITERATIONS,
  associatedData,
  deriveConversationKey,
  encodeBase64url,
  envelopeData,
  exportKeyring,
  generateIdentity,
  importKeyring,
  inlineMedia,
  keyIdOf,
  mergeTrust,
  privateJwkOf,
  openFile,
  openText,
  readBackupFile,
  readEnvelope,
  safeFileName,
  sealEnvelope,
  sealFile,
  sealText,
} from "../src/lib/e2ee.ts";
import type { BackupFile, SecretEnvelope } from "../src/lib/e2ee.ts";
import {
  channelsOf,
  draftIssue,
  freshId,
  selfAssignable,
  toggleAnswer,
  unanswered,
  usedIds,
  veiledOption,
} from "../src/lib/onboarding.ts";
import type { OnboardingPrompt } from "../src/lib/onboarding.ts";
import { importIssue, parseGifTags, providerCredit } from "../src/lib/gifTags.ts";
import {
  draftIssue as ruleIssue,
  emptyDraft,
  matchedLabel,
  ruleBody,
  ruleSummary,
} from "../src/lib/automodRules.ts";
import type { AutomodRule } from "../src/lib/automodRules.ts";
import { turnRoute } from "../src/lib/voiceStats.ts";

const ALICE = "1001";
const BOB = "1002";
const DM = "5000";

async function pair() {
  const alice = await generateIdentity(true);
  const bob = await generateIdentity(true);
  const aliceKey = await deriveConversationKey(alice.privateKey, alice.publicJwk, bob.publicJwk, DM);
  const bobKey = await deriveConversationKey(bob.privateKey, bob.publicJwk, alice.publicJwk, DM);
  return { alice, bob, aliceKey, bobKey };
}

test("sealed files round-trip in memory and refuse a swapped or altered blob", async () => {
  const plain = new TextEncoder().encode("contenu confidentiel du fichier").buffer;
  const sealed = await sealFile(plain, DM, "C:\\Users\\moi\\rapport final.pdf", "application/pdf");
  assert.equal(sealed.meta.name, "rapport final.pdf");
  assert.equal(sealed.meta.size, plain.byteLength);
  assert.equal(sealed.bytes.length, plain.byteLength + 16);
  assert.ok(!new TextDecoder().decode(sealed.bytes).includes("confidentiel"));
  const file = { id: "42", ...sealed.meta };
  const opened = await openFile(sealed.bytes.buffer, file, DM);
  assert.equal(new TextDecoder().decode(opened), "contenu confidentiel du fichier");
  await assert.rejects(openFile(sealed.bytes.buffer, file, "9999"), /altéré/);
  const tampered = new Uint8Array(sealed.bytes);
  tampered[3] ^= 0xff;
  await assert.rejects(openFile(tampered.buffer, file, DM), /altéré/);
  const other = await sealFile(plain, DM, "autre.pdf", "application/pdf");
  await assert.rejects(openFile(other.bytes.buffer, file, DM), /altéré/, "a blob swapped by the server never opens");
  await assert.rejects(openFile(sealed.bytes.slice(0, 20).buffer, file, DM), /altéré/);
  assert.equal(safeFileName("  ../../\u0007 "), "fichier");
  assert.equal(Array.from(safeFileName("é".repeat(400))).length, 120);
});

test("the envelope carries text and files and only opens with the v2 binding", async () => {
  const { aliceKey, bobKey, alice } = await pair();
  const sealed = await sealFile(new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10, 0, 0]).buffer, DM, "photo.png", "image/png");
  const envelope: SecretEnvelope = { v: 2, text: "regarde ça", files: [{ id: "77", ...sealed.meta }] };
  const payload = await sealEnvelope(aliceKey, envelope, envelopeData(DM, ALICE, alice.keyId), alice.keyId);
  const opened = readEnvelope(await openText(bobKey, payload, envelopeData(DM, ALICE, alice.keyId)));
  assert.deepEqual(opened, { ...envelope, files: [{ ...envelope.files[0], spoiler: false }] });
  await assert.rejects(openText(bobKey, payload, associatedData(DM, ALICE, alice.keyId)), "a v1 reader never mistakes it for text");
  const legacy = await sealText(aliceKey, "{\"v\":2,\"text\":\"x\",\"files\":[]}", associatedData(DM, ALICE, alice.keyId), alice.keyId);
  await assert.rejects(openText(bobKey, legacy, envelopeData(DM, ALICE, alice.keyId)), "typed JSON in v1 never becomes an envelope");
  assert.equal(readEnvelope("pas du json"), null);
  assert.equal(readEnvelope(JSON.stringify({ v: 1, text: "", files: [] })), null);
  assert.equal(readEnvelope(JSON.stringify({ v: 2, text: "", files: [{ id: "../x" }] })), null);
  const twice = { v: 2, text: "", files: [envelope.files[0], envelope.files[0]] };
  assert.equal(readEnvelope(JSON.stringify(twice)), null, "a file id appears once");
  const many = { v: 2, text: "", files: Array.from({ length: 11 }, (_, index) => ({ ...envelope.files[0], id: String(index + 1) })) };
  assert.equal(readEnvelope(JSON.stringify(many)), null);
  await assert.rejects(sealEnvelope(aliceKey, { v: 2, text: "x".repeat(4001), files: [] }, envelopeData(DM, ALICE, alice.keyId), alice.keyId));
});

test("only recognised media are shown inline, everything else is a download", () => {
  const bytes = (values: number[]) => Uint8Array.from(values);
  assert.equal(inlineMedia(bytes([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])), "image/png");
  assert.equal(inlineMedia(bytes([0xff, 0xd8, 0xff, 0xe0])), "image/jpeg");
  assert.equal(inlineMedia(bytes([0x47, 0x49, 0x46, 0x38, 0x39, 0x61])), "image/gif");
  assert.equal(inlineMedia(bytes([0x52, 0x49, 0x46, 0x46, 0, 0, 0, 0, 0x57, 0x45, 0x42, 0x50])), "image/webp");
  assert.equal(inlineMedia(bytes([0x4f, 0x67, 0x67, 0x53])), "audio/ogg");
  assert.equal(inlineMedia(new TextEncoder().encode("<svg onload=alert(1)>")), null);
  assert.equal(inlineMedia(new TextEncoder().encode("<html><script>")), null);
});

test("the keyring backup needs 600 000 iterations, restores peers and trust and checks its integrity", async () => {
  const { alice, bob } = await pair();
  const carol = await generateIdentity(true);
  const secret = privateJwkOf(await globalThis.crypto.subtle.exportKey("jwk", alice.privateKey));
  assert.ok(secret !== null);
  const keyring = {
    userId: ALICE,
    secrets: { dh: secret, sig: null },
    peers: [
      { peer: BOB, keyId: bob.keyId, publicJwk: bob.publicJwk, seenAt: 10 },
      { peer: "1003", keyId: carol.keyId, publicJwk: carol.publicJwk, seenAt: 20 },
    ],
    trust: [{ peer: BOB, keyId: bob.keyId, verified: true, decidedAt: 30 }],
    createdAt: 1_900_000_000,
  };
  await assert.rejects(exportKeyring(keyring, "une phrase assez longue", 1000), /600 000/);
  await assert.rejects(exportKeyring(keyring, "court"));
  const file = await exportKeyring(keyring, "une phrase assez longue");
  assert.equal(file.iterations, BACKUP_ITERATIONS);
  const text = JSON.stringify(file);
  assert.ok(!text.includes(alice.publicJwk.x) && !text.includes(bob.publicJwk.x));
  const read = readBackupFile(text);
  assert.ok(read !== null && read.v === 3);
  const restored = await importKeyring(read as BackupFile, "une phrase assez longue", ALICE);
  assert.equal(restored.identity.keyId, alice.keyId);
  assert.deepEqual(restored.peers, keyring.peers);
  assert.deepEqual(restored.trust, keyring.trust);
  const restoredKey = await deriveConversationKey(restored.identity.privateKey, restored.identity.publicJwk, bob.publicJwk, DM);
  const bobKey = await deriveConversationKey(bob.privateKey, bob.publicJwk, alice.publicJwk, DM);
  const sealed = await sealText(bobKey, "toujours lisible", associatedData(DM, BOB, bob.keyId), bob.keyId);
  assert.equal(await openText(restoredKey, sealed, associatedData(DM, BOB, bob.keyId)), "toujours lisible");
  await assert.rejects(importKeyring(read as BackupFile, "une phrase assez longuE", ALICE), /incorrecte/);
  await assert.rejects(importKeyring(read as BackupFile, "une phrase assez longue", BOB), /autre compte/);
  await assert.rejects(importKeyring({ ...(read as BackupFile), key_id: carol.keyId }, "une phrase assez longue", ALICE), /incorrecte|altérée/);
  assert.equal(readBackupFile(JSON.stringify({ ...file, iterations: 310_000 })), null, "a weak header is refused before any work");
  assert.equal(readBackupFile(JSON.stringify({ ...file, user_id: "../1" })), null);
  assert.equal(await keyIdOf(carol.publicJwk), carol.keyId);
  const local = { peer: BOB, keyId: bob.keyId, verified: false, decidedAt: 50 };
  assert.equal(mergeTrust(local, keyring.trust[0]), local, "a newer local decision wins");
  assert.equal(mergeTrust(null, keyring.trust[0]), keyring.trust[0]);
  assert.equal(mergeTrust({ ...local, decidedAt: 1 }, keyring.trust[0]), keyring.trust[0]);
  assert.equal(encodeBase64url(new Uint8Array([251, 255])), "-_8");
});

const prompts: OnboardingPrompt[] = [
  {
    id: "langue",
    title: "Langue",
    single_select: true,
    required: true,
    options: [
      { id: "fr", label: "Français", role_ids: ["10"], channel_ids: ["70"] },
      { id: "en", label: "English", role_ids: ["11"], channel_ids: ["71"] },
    ],
  },
  {
    id: "jeux",
    title: "Jeux",
    options: [
      { id: "fps", label: "FPS", role_ids: [], channel_ids: ["72", "70"] },
      { id: "mmo", label: "MMO", role_ids: ["12"], channel_ids: [] },
    ],
  },
];

test("onboarding answers follow single choice, required questions and recommended channels", () => {
  let chosen: string[] = [];
  assert.equal(unanswered(prompts, chosen)?.id, "langue");
  chosen = toggleAnswer(prompts, chosen, "fr");
  chosen = toggleAnswer(prompts, chosen, "en");
  assert.deepEqual(chosen, ["en"], "a single-choice question keeps one answer");
  chosen = toggleAnswer(prompts, chosen, "fps");
  chosen = toggleAnswer(prompts, chosen, "mmo");
  assert.deepEqual(chosen, ["en", "fps", "mmo"]);
  chosen = toggleAnswer(prompts, chosen, "mmo");
  assert.deepEqual(chosen, ["en", "fps"]);
  assert.equal(unanswered(prompts, chosen), null);
  assert.deepEqual(
    channelsOf({ guild_id: "1", enabled: true, prompts, default_channel_ids: ["69"] }, chosen),
    ["69", "71", "72", "70"],
  );
  assert.deepEqual(toggleAnswer(prompts, chosen, "inconnu"), chosen);
  assert.equal(draftIssue(true, prompts, []), null);
  assert.match(draftIssue(true, [], []) ?? "", /question ou recommande/);
  const empty = [{ ...prompts[1], options: [{ id: "x", label: "Vide", role_ids: [], channel_ids: [] }] }];
  assert.match(draftIssue(false, empty, []) ?? "", /un rôle ou un salon/);
  assert.match(draftIssue(false, [{ ...prompts[0], title: " " }], []) ?? "", /question/);
  const kept = { id: "x", label: "", role_ids: [], channel_ids: [], hidden_channels: 1 };
  assert.ok(veiledOption(kept) && !veiledOption({ ...kept, hidden_channels: 0 }) && !veiledOption({ ...kept, label: "Jouer" }));
  assert.equal(draftIssue(true, [{ ...prompts[1], options: [kept, { ...kept, id: "y", label: "Jouer" }] }], []), null);
  assert.match(
    draftIssue(true, [{ ...prompts[1], options: [{ ...kept, label: "Jouer", channel_ids: ["1", "2", "3", "4", "5"] }] }], []) ?? "",
    /5 salons/,
  );
  assert.match(draftIssue(false, [], ["1"], 10) ?? "", /10 salons/);
  assert.equal(draftIssue(true, [], [], 1), null);
  const taken = usedIds(prompts);
  assert.equal(freshId("q", taken), "q1");
  assert.equal(freshId("fr", new Set(["fr1", "fr2"])), "fr3");
  assert.ok(selfAssignable(0) && selfAssignable(1 | 2 | (1 << 14)));
  assert.ok(!selfAssignable(1 << 2) && !selfAssignable(1 << 11) && !selfAssignable(1 << 15));
});

test("GIF tags, imports and the credit line are explained in plain French", () => {
  assert.deepEqual(parseGifTags("#Chat, danse  fun,,chat"), { tags: ["chat", "danse", "fun"], error: null });
  assert.match(parseGifTags("a b c d e f g h i").error ?? "", /au plus 8/);
  assert.match(parseGifTags("chat<script>").error ?? "", /lettres/);
  assert.equal(importIssue(null), "Choisissez un GIF ou un WebP animé.");
  assert.match(importIssue({ size: 10, type: "image/png" }) ?? "", /GIF et les WebP/);
  assert.match(importIssue({ size: 9 * 1024 * 1024, type: "image/gif" }) ?? "", /8 Mio/);
  assert.equal(importIssue({ size: 1_000, type: "image/webp" }), null);
  assert.match(providerCredit(null), /aucune source externe/);
  assert.match(providerCredit("giphy"), /GIPHY/);
  assert.match(providerCredit("gifs.example.org"), /gifs\.example\.org/);
});

test("spam and raid rules build bounded bodies with the right actions", () => {
  const spam = emptyDraft("spam");
  assert.equal(ruleIssue(spam), null);
  assert.deepEqual(ruleBody(spam).trigger_metadata, { spam_count: 4, spam_window_secs: 30, similarity: 85 });
  assert.deepEqual(ruleBody(spam).actions, [{ type: "block_message" }]);
  assert.match(ruleIssue({ ...spam, spamCount: 1 }) ?? "", /2 à 20/);
  assert.match(ruleIssue({ ...spam, similarity: 30 }) ?? "", /50 à 100/);
  const raid = emptyDraft("raid");
  assert.equal(raid.block, false);
  assert.equal(ruleIssue(raid), null);
  const body = ruleBody({ ...raid, alertChannel: "9", timeout: 60, exemptRoles: ["3"] });
  assert.deepEqual(body.actions, [{ type: "send_alert", channel_id: "9" }, { type: "pause_invites" }, { type: "hold_newcomers" }]);
  assert.deepEqual(body.trigger_metadata, { join_threshold: 10, join_window_secs: 60, lockdown_secs: 900 });
  assert.deepEqual(body.exempt_role_ids, []);
  assert.match(ruleIssue({ ...raid, pauseInvites: false, holdNewcomers: false }) ?? "", /réaction/);
  assert.match(ruleIssue({ ...raid, joinThreshold: 2 }) ?? "", /3 à 500/);
  const rule = { actions: [{ type: "pause_invites" }, { type: "hold_newcomers" }] } as AutomodRule;
  assert.equal(ruleSummary(rule), "suspend les invitations, met les arrivants en attente");
  assert.equal(matchedLabel("spam", "4x/30s"), "4 messages similaires en 30 s");
  assert.equal(matchedLabel("raid", "12/60s"), "12 arrivées en 60 s");
  assert.equal(matchedLabel("keyword", "arnaque"), "« arnaque »");
  assert.equal(matchedLabel("raid", null), null);
});

test("a call relayed by TURN is named with its transport", () => {
  const stats = [
    { type: "transport", id: "T", selectedCandidatePairId: "P" },
    { type: "candidate-pair", id: "P", localCandidateId: "L", remoteCandidateId: "R", nominated: true, state: "succeeded" },
    { type: "local-candidate", id: "L", candidateType: "relay", relayProtocol: "tls" },
  ];
  assert.equal(turnRoute(stats), "TURN (TLS)");
  assert.equal(turnRoute([{ ...stats[0] }, stats[1], { ...stats[2], candidateType: "host" }]), null);
  assert.equal(turnRoute([stats[1], { ...stats[2], relayProtocol: "" }]), "TURN");
  assert.equal(turnRoute([]), null);
});
