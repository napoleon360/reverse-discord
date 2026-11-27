import assert from "node:assert/strict";
import test from "node:test";
import {
  SCREENING_RULES_MAX,
  VOICE_STATUS_MAX,
  cleanRules,
  crosspostLabel,
  followGroups,
  movedRule,
  pendingHiddenMuted,
  screeningIssue,
  topicSegments,
  voiceStatusIssue,
} from "../src/lib/channelTexts.ts";
import { channelGlyph, kindLabel, mayEditVoiceStatus, previewHides } from "../src/lib/channelView.ts";
import { channelShown } from "../src/lib/channelFilter.ts";

test("channel glyphs follow the kind, the stage flag and announcements", () => {
  assert.equal(channelGlyph({ kind: "text" }), "hash");
  assert.equal(channelGlyph({ kind: "text", is_announcement: true }), "megaphone");
  assert.equal(channelGlyph({ kind: "voice" }), "volume");
  assert.equal(channelGlyph({ kind: "voice", stage: true }), "radio");
  assert.equal(channelGlyph({ kind: "forum" }), "forum");
  assert.equal(kindLabel({ kind: "voice", is_temp_voice_generator: true }), "le salon « Rejoindre pour créer »");
  assert.equal(kindLabel({ kind: "text", is_announcement: true }), "le salon d'annonces");
  assert.equal(kindLabel({ kind: "category" }), "la catégorie");
  assert.equal(kindLabel({ kind: "voice", stage: true }), "la conférence");
});

test("role previews hide channels the inspected role cannot view", () => {
  assert.equal(previewHides(null, "1"), false);
  assert.equal(previewHides({ "1": 1 | 2 }, "1"), false);
  assert.equal(previewHides({ "1": 2 }, "1"), true);
  assert.equal(previewHides({}, "9"), true);
});

test("the voice status belongs to seated speakers, managers and temporary owners, never to stages", () => {
  const base = { stage: false, seated: false, speaks: true, manages: false, owner: false };
  assert.equal(mayEditVoiceStatus(base), false);
  assert.equal(mayEditVoiceStatus({ ...base, seated: true }), true);
  assert.equal(mayEditVoiceStatus({ ...base, seated: true, speaks: false }), false);
  assert.equal(mayEditVoiceStatus({ ...base, manages: true }), true);
  assert.equal(mayEditVoiceStatus({ ...base, owner: true }), true);
  assert.equal(mayEditVoiceStatus({ ...base, manages: true, stage: true }), false);
  assert.equal(voiceStatusIssue("  En ranked "), null);
  assert.equal(voiceStatusIssue("é".repeat(VOICE_STATUS_MAX)), null);
  assert.match(voiceStatusIssue("a".repeat(VOICE_STATUS_MAX + 1)) ?? "", /80/);
  assert.match(voiceStatusIssue("Chill\nmusique") ?? "", /ligne/);
});

test("topics turn http and https links into safe segments and keep the rest as text", () => {
  const segments = topicSegments("Docs : https://rcord.example/guide?x=1). Contact mailto:a@b.c et http://pi.local.");
  assert.deepEqual(
    segments.map((segment) => [segment.text, segment.href]),
    [
      ["Docs : ", null],
      ["https://rcord.example/guide?x=1", "https://rcord.example/guide?x=1"],
      ["). Contact mailto:a@b.c et ", null],
      ["http://pi.local", "http://pi.local/"],
      [".", null],
    ],
  );
  assert.equal(segments.map((segment) => segment.text).join(""), "Docs : https://rcord.example/guide?x=1). Contact mailto:a@b.c et http://pi.local.");
  assert.deepEqual(topicSegments("javascript:alert(1)"), [{ text: "javascript:alert(1)", href: null }]);
  assert.deepEqual(topicSegments(""), []);
});

test("screening drafts are cleaned, bounded and need a rule once enabled", () => {
  assert.deepEqual(cleanRules(["  Soyez courtois ", "", "   ", "Pas de spam"]), ["Soyez courtois", "Pas de spam"]);
  assert.equal(screeningIssue({ enabled: false, description: "", rules: [] }), null);
  assert.match(screeningIssue({ enabled: true, description: "", rules: [" "] }) ?? "", /au moins une règle/);
  assert.match(
    screeningIssue({ enabled: true, description: "", rules: Array.from({ length: SCREENING_RULES_MAX + 1 }, (_, i) => `r${i}`) }) ?? "",
    /16/,
  );
  assert.match(screeningIssue({ enabled: true, description: "", rules: ["a".repeat(301)] }) ?? "", /300/);
  assert.match(screeningIssue({ enabled: false, description: "d".repeat(301), rules: [] }) ?? "", /description/);
  assert.deepEqual(movedRule(["a", "b", "c"], 0, 1), ["b", "a", "c"]);
  assert.deepEqual(movedRule(["a", "b", "c"], 2, 1), ["a", "b", "c"]);
  assert.deepEqual(movedRule(["a", "b"], 1, -1), ["b", "a"]);
});

test("follow targets are grouped by server in their listed order", () => {
  const groups = followGroups([
    { guild_id: "2", guild_name: "Communauté", channel_id: "20", channel_name: "relais" },
    { guild_id: "3", guild_name: "Atelier", channel_id: "30", channel_name: "veille", followed: true },
    { guild_id: "2", guild_name: "Communauté", channel_id: "21", channel_name: "nouvelles" },
  ]);
  assert.deepEqual(
    groups.map((group) => [group.guildName, group.options.map((option) => option.channel_name)]),
    [
      ["Communauté", ["relais", "nouvelles"]],
      ["Atelier", ["veille"]],
    ],
  );
  assert.equal(crosspostLabel(0), "Publié : aucun serveur ne suit encore ce salon");
  assert.equal(crosspostLabel(1), "Publié vers 1 serveur");
  assert.equal(crosspostLabel(3), "Publié vers 3 serveurs");
});

test("hidden muted channels migrate from the browser once and keep forum channels in scope", () => {
  assert.deepEqual(pendingHiddenMuted(["1", "2", "3"], ["2"]), ["1", "3"]);
  assert.deepEqual(pendingHiddenMuted([], ["2"]), []);
  const muted = { kind: "forum", muted: true, mentions: 0, active: false, hideMuted: true };
  assert.equal(channelShown(muted), false);
  assert.equal(channelShown({ ...muted, mentions: 1 }), true);
  assert.equal(channelShown({ ...muted, kind: "voice" }), true);
});
