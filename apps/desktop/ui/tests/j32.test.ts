import assert from "node:assert/strict";
import test from "node:test";
import {
  ALLOWED_ACTIONS,
  AUTOMATIONS_MAX,
  REACTION_EMOJI,
  TEMPLATES,
  actionSummary,
  bodyOf,
  cooldownLabel,
  draftIssue,
  draftOf,
  emptyAction,
  emptyDraft,
  parseMessageRef,
  previewText,
  reactionPrompt,
  reactionRolesTemplate,
  rulesTemplate,
  triggerSummary,
  welcomeTemplate,
} from "../src/lib/automationRules.ts";
import type { Automation } from "../src/lib/automationRules.ts";
import {
  CLOSE_CODES,
  DOC_SHELLS,
  GATEWAY_OPCODES,
  QUICKSTART_STEPS,
  REST_ROUTES,
  TOKEN_PLACEHOLDER,
  installCommand,
  instanceOrigin,
  quickstart,
  runCommand,
} from "../src/lib/devDocs.ts";

const sample = { userId: "42", username: "Bob @everyone", server: "Atelier", memberCount: 7 };

test("the three one-click templates build rules the server accepts", () => {
  assert.deepEqual(
    TEMPLATES.map((template) => template.id),
    ["welcome", "rules", "reaction_roles"],
  );
  const welcome = welcomeTemplate("200", "300");
  assert.equal(welcome.trigger.type, "member_join");
  assert.deepEqual(
    welcome.actions.map((action) => action.type),
    ["assign_role", "send_message", "send_welcome_dm"],
  );
  assert.equal(welcome.cooldown_secs, 0);
  const rules = rulesTemplate();
  assert.deepEqual(rules.trigger, { type: "slash_command", name: "regles", description: "Affiche les règles du serveur" });
  assert.equal(rules.actions[0]?.type, "reply_ephemeral");
  const roles = reactionRolesTemplate("200", "500", "300");
  assert.deepEqual(roles.trigger, {
    type: "reaction_add",
    channel_id: "200",
    message_id: "500",
    emoji: REACTION_EMOJI,
    remove_on_unreact: true,
  });
  assert.match(reactionPrompt("Abonné"), /✅ pour obtenir le rôle « Abonné »/);
  assert.equal(AUTOMATIONS_MAX, 25);
  for (const kind of ["member_join", "slash_command", "keyword_match", "reaction_add"] as const) {
    assert.equal(draftIssue({ ...emptyDraft(kind), name: "x" }) === null, false, kind);
  }
});

test("previews substitute the four safe variables like the server", () => {
  assert.equal(
    previewText("Bienvenue {user} ({username}) sur {server}, n°{member_count} {inconnu}", sample),
    "Bienvenue @Bob everyone (Bob everyone) sur Atelier, n°7 {inconnu}",
  );
  assert.equal(previewText("  {server}  ", sample), "Atelier");
});

test("drafts round-trip through the editor and are checked before sending", () => {
  const stored: Automation = {
    id: "9",
    guild_id: "1",
    name: "Aide",
    enabled: true,
    trigger: { type: "keyword_match", channel_id: "200", keywords: ["aide", "mot de passe"] },
    actions: [
      { type: "send_embed", title: "Besoin d'aide ?", description: "Un modérateur arrive.", color: 0x57f287 },
      { type: "assign_role", role_id: "300" },
    ],
    cooldown_secs: 30,
    created_at: 1,
  };
  const draft = draftOf(stored);
  assert.equal(draft.keywords, "aide\nmot de passe");
  assert.equal(draft.actions[0]?.color, "#57f287");
  assert.deepEqual(bodyOf(draft), {
    name: "Aide",
    enabled: true,
    trigger: stored.trigger,
    actions: stored.actions,
    cooldown_secs: 30,
  });
  assert.equal(draftIssue(draft), null);
  assert.match(draftIssue({ ...draft, cooldown: 2 }) ?? "", /au moins 5 secondes/);
  assert.match(draftIssue({ ...draft, actions: [] }) ?? "", /1 à 5 actions/);
  const welcome = emptyDraft("member_join");
  welcome.name = "Bienvenue";
  welcome.actions = [{ ...emptyAction("send_message"), content: "Salut {user}" }];
  assert.match(draftIssue(welcome) ?? "", /salon où publier/);
  welcome.actions = [{ ...emptyAction("reply_ephemeral"), content: "x" }];
  assert.match(draftIssue(welcome) ?? "", /n'est pas disponible/);
  const command = emptyDraft("slash_command");
  command.name = "Règles";
  command.commandName = "Règles";
  command.commandDescription = "Affiche les règles";
  command.actions = [{ ...emptyAction("reply_ephemeral"), content: "Soyez courtois." }];
  assert.match(draftIssue(command) ?? "", /minuscules/);
  command.commandName = "regles";
  assert.equal(draftIssue(command), null);
  command.actions = [{ ...emptyAction("assign_role"), roleId: "300" }];
  assert.match(draftIssue(command) ?? "", /doit répondre/);
  assert.ok(!ALLOWED_ACTIONS.keyword_match.includes("reply_ephemeral"));
  assert.ok(ALLOWED_ACTIONS.member_join.includes("send_welcome_dm"));
});

test("reaction targets accept a message link or an identifier", () => {
  assert.deepEqual(parseMessageRef(" 118714975392538624 "), { channelId: null, messageId: "118714975392538624" });
  assert.deepEqual(parseMessageRef("https://pi.local/channels/1/200/500"), { channelId: "200", messageId: "500" });
  assert.equal(parseMessageRef("pas un lien"), null);
  const draft = emptyDraft("reaction_add");
  draft.name = "Rôles";
  draft.reactionChannel = "111";
  draft.reactionMessage = "https://pi.local/channels/1/200/500";
  draft.actions = [{ ...emptyAction("assign_role"), roleId: "300" }];
  assert.deepEqual(bodyOf(draft).trigger, {
    type: "reaction_add",
    channel_id: "200",
    message_id: "500",
    emoji: REACTION_EMOJI,
    remove_on_unreact: true,
  });
});

test("summaries describe triggers, actions and cooldowns in French", () => {
  const names = (id: string) => (id === "200" ? "général" : id === "300" ? "Membre" : "?");
  assert.equal(triggerSummary({ type: "member_join" }, names), "À chaque nouveau membre");
  assert.equal(
    triggerSummary({ type: "keyword_match", keywords: ["aide"] }, names),
    "« aide » dans tous les salons",
  );
  assert.equal(
    triggerSummary({ type: "reaction_add", channel_id: "200", message_id: "5", emoji: "✅" }, names),
    "✅ sur un message de #général, retiré avec la réaction",
  );
  assert.equal(actionSummary({ type: "assign_role", role_id: "300" }, names, names), "donne @Membre");
  assert.equal(actionSummary({ type: "send_message", channel_id: "200", content: "x" }, names, names), "écrit dans #général");
  assert.equal(cooldownLabel(0), "sans délai");
  assert.equal(cooldownLabel(30), "30 s entre deux déclenchements");
  assert.equal(cooldownLabel(600), "10 min entre deux déclenchements");
});

test("the developer docs carry the real instance address and the protocol tables", () => {
  assert.equal(instanceOrigin("https://pi.local/api/v1/"), "https://pi.local");
  const ts = quickstart("ts", "https://pi.local/");
  assert.match(ts, /from "rcord-bot"/);
  assert.match(ts, /process\.env\.RCORD_URL \?\? "https:\/\/pi\.local"/);
  assert.match(ts, /registerCommands\(\[\{ name: "ping"/);
  assert.match(ts, /ButtonBuilder\.primary\("ping:again", "Relancer"\)/);
  const python = quickstart("python", "http://192.168.1.20:8080");
  assert.match(python, /from rcord_bot import/);
  assert.match(python, /"http:\/\/192\.168\.1\.20:8080"/);
  assert.match(python, /reply_ephemeral/);
  assert.match(installCommand("ts"), /npm run build/);
  assert.match(installCommand("python"), /pip install/);
  assert.equal(
    runCommand("python", "https://pi.local/", "bash"),
    'RCORD_URL="https://pi.local" RCORD_BOT_TOKEN="votre-jeton" python bot.py',
  );
  assert.equal(
    runCommand("ts", "https://pi.local/api/v1", "powershell"),
    '$env:RCORD_URL = "https://pi.local"; $env:RCORD_BOT_TOKEN = "votre-jeton"; node bot.ts',
  );
  for (const language of ["ts", "python"] as const) {
    for (const shell of DOC_SHELLS) {
      const command = runCommand(language, "http://192.168.1.20:8080", shell.id);
      assert.doesNotMatch(command, /[<>|&]/);
      assert.match(command, new RegExp(`RCORD_BOT_TOKEN( = |=)"${TOKEN_PLACEHOLDER}"`));
    }
  }
  assert.equal(QUICKSTART_STEPS.length, 5);
  assert.ok(REST_ROUTES.some((route) => route.path === "/interactions/{id}/{token}/callback"));
  assert.deepEqual(
    GATEWAY_OPCODES.map((row) => Number(row.name.split(" ")[0])),
    [0, 1, 2, 4, 6, 7, 9, 10, 11],
  );
  assert.deepEqual(
    CLOSE_CODES.map((row) => row.name),
    ["4008", "4009", "4010", "4013", "4014", "4015", "4016", "4017"],
  );
});
