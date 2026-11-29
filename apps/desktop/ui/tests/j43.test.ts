import assert from "node:assert/strict";
import { test } from "node:test";
import {
  anonymizedReport,
  diagnosticsDocument,
  encryptionStatus,
  linkSecurity,
  outboundLoss,
  readCounters,
  securedLink,
  sessionCode,
  sessionDigest,
} from "../src/lib/voiceStats.ts";
import type { EncryptionInput, LinkSecurity } from "../src/lib/voiceStats.ts";
import {
  DEFAULT_LOCK_SHORTCUT,
  lockShortcutIssue,
  readNotice,
  readSnapshot,
  readVoice,
  shortcutLabel,
  visibleRows,
} from "../src/overlay/view.ts";
import type { OverlayRow } from "../src/overlay/view.ts";
import { describeDevice } from "../src/lib/useragent.ts";

const SECURE: LinkSecurity = {
  dtlsState: "connected",
  srtpCipher: "AES_CM_128_HMAC_SHA1_80",
  dtlsCipher: "TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256",
  tlsVersion: "FEFD",
  algorithm: "sha-256",
  localFingerprint: "AA:BB:CC",
  remoteFingerprint: "DD:EE:FF",
};

const BASE: EncryptionInput = {
  mode: "p2p",
  transport: "direct",
  relayedPeers: 0,
  videoRelayed: false,
  relaySecure: true,
  links: [SECURE],
};

const REPORT: Record<string, unknown>[] = [
  { type: "transport", id: "T01", dtlsState: "connected", srtpCipher: "AES_CM_128_HMAC_SHA1_80", localCertificateId: "CL", remoteCertificateId: "CR", iceLocalUsernameFragment: "ufragSecret" },
  { type: "certificate", id: "CL", fingerprint: "AA:BB:CC", fingerprintAlgorithm: "sha-256", base64Certificate: "MIIBsecretcert" },
  { type: "certificate", id: "CR", fingerprint: "DD:EE:FF", fingerprintAlgorithm: "sha-256", base64Certificate: "MIIBothercert" },
  { type: "local-candidate", id: "L1", address: "192.168.1.20", ip: "192.168.1.20", port: 51000, candidateType: "host", protocol: "udp", usernameFragment: "ufragSecret", url: "turn:user:pass@turn.example" },
  { type: "remote-candidate", id: "R1", address: "203.0.113.9", port: 52000, candidateType: "srflx", protocol: "udp", relatedAddress: "10.0.0.2" },
  { type: "candidate-pair", id: "P1", state: "succeeded", nominated: true, currentRoundTripTime: 0.012, localCandidateId: "L1" },
  { type: "outbound-rtp", id: "O1", kind: "audio", packetsSent: 1_000, bytesSent: 80_000, ssrc: 123456, mid: "0" },
  { type: "remote-inbound-rtp", id: "RI1", kind: "audio", packetsLost: 12, fractionLost: 0.01, roundTripTime: 0.02, ssrc: 123456 },
  { type: "media-playout", id: "MP", totalSamplesCount: 4 },
];

test("the encryption badge never claims more than the real path gives", () => {
  assert.deepEqual(
    [encryptionStatus(BASE).tone, encryptionStatus(BASE).peerToPeer, encryptionStatus(BASE).label],
    ["ok", true, "Chiffré DTLS-SRTP de pair à pair"],
  );
  const table: Array<[Partial<EncryptionInput>, string, string]> = [
    [{ mode: "sfu" }, "ok", "Chiffré DTLS-SRTP jusqu'au serveur vocal"],
    [{ transport: "relay" }, "warn", "Chiffré en transit (TLS) jusqu'au serveur"],
    [{ transport: "relay", relaySecure: false }, "bad", "Non chiffré : relais du serveur en clair"],
    [{ relayedPeers: 1 }, "warn", "Chiffrement mixte"],
    [{ videoRelayed: true, relaySecure: false }, "bad", "Chiffrement mixte"],
    [{ mode: "sfu", videoRelayed: true }, "warn", "Chiffrement mixte"],
    [{ mode: "sfu", relayedPeers: 1, relaySecure: false }, "bad", "Chiffrement mixte"],
    [{ links: [] }, "pending", "Chiffrement en cours de vérification"],
    [{ links: [{ ...SECURE, dtlsState: "connecting" }] }, "pending", "Chiffrement en cours de vérification"],
    [{ links: [{ ...SECURE, srtpCipher: null }] }, "pending", "Chiffrement en cours de vérification"],
    [{ transport: "pending" }, "pending", "Chiffrement en cours de vérification"],
    [{ mode: null }, "pending", "Chiffrement en cours de vérification"],
  ];
  for (const [patch, tone, label] of table) {
    const status = encryptionStatus({ ...BASE, ...patch });
    assert.equal(status.tone, tone, JSON.stringify(patch));
    assert.equal(status.label, label, JSON.stringify(patch));
    assert.equal(status.peerToPeer, false, JSON.stringify(patch));
    assert.ok(!/bout en bout/.test(status.label), "no state claims end-to-end encryption in its label");
  }
  assert.match(encryptionStatus({ ...BASE, mode: "sfu" }).detail, /pas un chiffrement de bout en bout/);
  assert.match(encryptionStatus({ ...BASE, relayedPeers: 2, videoRelayed: true }).detail, /2 participants et la vidéo passent/);
  assert.match(encryptionStatus({ ...BASE, mode: "sfu", videoRelayed: true }).detail, /^La voix part chiffrée .* jusqu'au serveur vocal, mais la vidéo passe par le relais du serveur/);
});

test("link security is read from the transport and both certificates", () => {
  const read = linkSecurity(REPORT);
  assert.ok(read !== null);
  assert.equal(read.dtlsState, "connected");
  assert.equal(read.localFingerprint, "AA:BB:CC");
  assert.equal(read.remoteFingerprint, "DD:EE:FF");
  assert.equal(read.algorithm, "sha-256");
  assert.equal(securedLink(read), true);
  assert.equal(linkSecurity([{ type: "codec", id: "c" }]), null);
  assert.equal(securedLink(null), false);
});

test("the diagnostics export keeps measures and drops addresses, fragments, certificates and identifiers", () => {
  const kept = anonymizedReport(REPORT);
  const text = JSON.stringify(kept);
  for (const secret of ["192.168.1.20", "203.0.113.9", "10.0.0.2", "ufragSecret", "MIIB", "turn:user", "123456", "AA:BB:CC", "\"id\"", "localCandidateId"]) {
    assert.ok(!text.includes(secret), secret);
  }
  assert.ok(!kept.some((entry) => entry.type === "certificate" || entry.type === "media-playout"));
  assert.deepEqual(kept.find((entry) => entry.type === "local-candidate"), { type: "local-candidate", candidateType: "host", protocol: "udp" });
  assert.equal(kept.find((entry) => entry.type === "remote-inbound-rtp")?.fractionLost, 0.01);
  const document = diagnosticsDocument({
    exportedAt: 1_800_000_010_000,
    mode: "p2p",
    transport: "direct",
    link: null,
    participants: 2,
    relayedPeers: 0,
    quality: { rttMs: 12.34, lossPercent: 0.5, jitterMs: 3, level: "good" },
    outboundLossPercent: 1.2345,
    latency: [{ at: 1_800_000_000_000, ms: 11.96 }],
    encryption: encryptionStatus(BASE),
    links: [{ sfu: false, state: "connected", stats: REPORT }],
  });
  const exported = JSON.stringify(document);
  assert.equal(document.format, "rcord-voice-diagnostics");
  assert.deepEqual(document.latency_ms, [{ seconds_ago: 10, ms: 12 }]);
  assert.deepEqual((document.quality as Record<string, unknown>).outbound_loss_percent, 1.2);
  for (const secret of ["192.168.1.20", "ufragSecret", "MIIB", "DD:EE:FF", "user_id", "token", "guild", "channel"]) {
    assert.ok(!exported.includes(secret), secret);
  }
});

test("outbound loss compares what the far end reports lost with what was sent", () => {
  const first = readCounters([REPORT], 0);
  assert.equal(first.audioPacketsSent, 1_000);
  assert.equal(first.audioRemoteLost, 12);
  const later = readCounters(
    [
      [
        { type: "outbound-rtp", kind: "audio", packetsSent: 1_500, bytesSent: 120_000 },
        { type: "remote-inbound-rtp", kind: "audio", packetsLost: 37 },
      ],
    ],
    5_000,
  );
  assert.equal(outboundLoss(first, later), 5);
  assert.equal(outboundLoss(later, later), null, "nothing sent, nothing to measure");
  const reset = readCounters([[{ type: "outbound-rtp", kind: "audio", packetsSent: 2_000 }, { type: "remote-inbound-rtp", kind: "audio", packetsLost: 0 }]], 9_000);
  assert.equal(outboundLoss(later, reset), 0);
});

test("the session code is the same on both sides and changes with either fingerprint", async () => {
  const mine = sessionCode(await sessionDigest("aa:bb:cc", "DD:EE:FF"));
  const theirs = sessionCode(await sessionDigest("DD:EE:FF", "AA:BB:CC"));
  assert.equal(mine, theirs);
  assert.match(mine, /^\d{5} \d{5} \d{5}$/);
  const other = sessionCode(await sessionDigest("AA:BB:CC", "DD:EE:00"));
  assert.notEqual(mine, other);
  assert.equal(sessionCode(new Uint8Array([0, 0, 0, 1, 255, 255, 255, 255, 0, 1, 134, 160])), "00001 67295 00000");
});

function row(id: string, speaking: boolean): OverlayRow {
  return { id, name: `membre ${id}`, avatar: null, speaking, muted: false, deafened: false, whispering: false, streaming: false, video: false };
}

test("the voice widget filters, names and caps its rows like its settings say", () => {
  const rows = [row("1", false), row("2", true), row("3", false), row("4", true)];
  const all = visibleRows(rows, { avatar_size: "large", names: "always", users: "always", max_users: 0 });
  assert.equal(all.shown.length, 4);
  assert.equal(all.hidden, 0);
  assert.ok(all.shown.every((entry) => entry.showName));
  const talkers = visibleRows(rows, { avatar_size: "small", names: "speaking", users: "speaking", max_users: 0 });
  assert.deepEqual(talkers.shown.map((entry) => entry.id), ["2", "4"]);
  assert.ok(talkers.shown.every((entry) => entry.showName));
  const quiet = visibleRows(rows, { avatar_size: "large", names: "speaking", users: "always", max_users: 0 });
  assert.deepEqual(quiet.shown.map((entry) => entry.showName), [false, true, false, true]);
  const capped = visibleRows(rows, { avatar_size: "large", names: "never", users: "always", max_users: 2 });
  assert.deepEqual(capped.shown.map((entry) => entry.id), ["1", "2"]);
  assert.equal(capped.hidden, 2);
  assert.ok(capped.shown.every((entry) => !entry.showName));
  assert.deepEqual(readVoice({ avatar_size: "huge", names: "sometimes", max_users: 99 }), {
    avatar_size: "large",
    names: "always",
    users: "always",
    max_users: 25,
  });
  assert.equal(readVoice({ max_users: -3 }).max_users, 0);
});

test("the lock shortcut warns about a lone modifier and reads naturally", () => {
  assert.equal(lockShortcutIssue("Shift"), "modifier-only");
  assert.equal(lockShortcutIssue("Ctrl+Alt"), "modifier-only");
  assert.equal(lockShortcutIssue("Shift+Backquote"), "needs-modifier");
  assert.equal(lockShortcutIssue("A"), "needs-modifier");
  assert.equal(lockShortcutIssue("Tab"), "reserved");
  assert.equal(lockShortcutIssue("Ctrl+Ctrl+A"), "invalid");
  assert.equal(lockShortcutIssue(DEFAULT_LOCK_SHORTCUT), null);
  assert.equal(lockShortcutIssue("F9"), null);
  assert.equal(lockShortcutIssue(null), null);
  assert.equal(shortcutLabel("Alt+Backquote"), "Alt + `");
  assert.equal(shortcutLabel("Ctrl+Shift+O"), "Ctrl + Maj + O");
  assert.equal(shortcutLabel(null), "Aucun");
});

test("the overlay page reads widgets and notices defensively", () => {
  const snapshot = readSnapshot({
    locked: false,
    clickable: false,
    shortcut: "Alt+Backquote",
    widgets: { video: true, voice: "oui" },
    voice: { avatar_size: "small", names: "never", users: "speaking", max_users: 4 },
    channel: "Général",
    self_muted: true,
    activity: "Joue à Celeste",
    participants: [{ id: "7", name: "Bob", streaming: true, video: true }],
  });
  assert.equal(snapshot.clickable, false);
  assert.equal(snapshot.widgets.video, true);
  assert.equal(snapshot.widgets.voice, true, "a malformed switch keeps its default");
  assert.equal(snapshot.voice.max_users, 4);
  assert.equal(snapshot.selfMuted, true);
  assert.equal(snapshot.selfDeafened, false);
  assert.equal(snapshot.participants[0].streaming, true);
  assert.deepEqual(readNotice({ kind: "go_live", title: "Bob est en direct" }), {
    kind: "go_live",
    title: "Bob est en direct",
    body: "",
    avatar: null,
  });
  assert.equal(readNotice({ kind: "spam", title: "x" }), null);
  assert.equal(readNotice({ kind: "message", title: "   " }), null);
});

test("sessions name the desktop app before its Edge engine", () => {
  const desktop =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0 rcord-desktop/1.0.0";
  assert.equal(describeDevice(desktop), "rcord Desktop · Windows");
  assert.equal(describeDevice(desktop.replace(" rcord-desktop/1.0.0", "")), "Edge · Windows");
  assert.equal(describeDevice("rcord-cli/1.0"), "rcord CLI");
  assert.equal(describeDevice(""), "Inconnu");
});
