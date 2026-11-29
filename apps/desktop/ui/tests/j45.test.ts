import assert from "node:assert/strict";
import test from "node:test";
import type { AvailableCommand, CommandOption, TextInput } from "../src/lib/appTypes.ts";
import {
  DEFERRED_WAIT_MS,
  branchInsert,
  branchSuggestions,
  choiceInsert,
  choiceSuggestions,
  commandBranch,
  commandOptions,
  deferredStale,
  embedTimestamp,
  focusedOption,
  modalPayload,
  modalProblems,
  optionHint,
  optionLabel,
} from "../src/lib/botKit.ts";

function command(name: string, options: CommandOption[]): AvailableCommand {
  return {
    id: `id-${name}`,
    application_id: "7",
    guild_id: null,
    name,
    description: `Commande ${name}`,
    options,
    application_name: "Guichet",
  };
}

const ticket = command("ticket", [
  {
    name: "open",
    description: "Ouvrir",
    type: "subcommand",
    options: [
      {
        name: "topic",
        description: "Sujet",
        type: "string",
        required: true,
        choices: [
          { name: "Aide", value: "aide" },
          { name: "Signalement", value: "report" },
        ],
      },
      { name: "urgent", description: "Urgent", type: "boolean" },
    ],
  },
  {
    name: "admin",
    description: "Administration",
    type: "subcommand_group",
    options: [
      {
        name: "assign",
        description: "Attribuer",
        type: "subcommand",
        options: [
          { name: "role", description: "Rôle", type: "role", required: true },
          { name: "who", description: "Cible", type: "mentionable" },
        ],
      },
    ],
  },
  { name: "close", description: "Fermer", type: "subcommand" },
]);

const play = command("play", [
  { name: "song", description: "Titre", type: "string", required: true, autocomplete: true, max_length: 20 },
  { name: "volume", description: "Volume", type: "number", min_value: 0, max_value: 1.5 },
  { name: "repeat", description: "Répétitions", type: "integer", min_value: 1, max_value: 5 },
]);

test("subcommands and groups nest the parsed options like the server expects", () => {
  assert.deepEqual(commandOptions(ticket, " open topic:Signalement urgent:oui"), {
    ok: true,
    options: [
      {
        name: "open",
        options: [
          { name: "topic", value: "report" },
          { name: "urgent", value: true },
        ],
      },
    ],
  });
  assert.deepEqual(commandOptions(ticket, " admin assign role:<@&55> who:<@!66>"), {
    ok: true,
    options: [
      {
        name: "admin",
        options: [
          {
            name: "assign",
            options: [
              { name: "role", value: "55" },
              { name: "who", value: "66" },
            ],
          },
        ],
      },
    ],
  });
  assert.deepEqual(commandOptions(ticket, " close"), { ok: true, options: [{ name: "close", options: [] }] });
  const unknown = commandOptions(ticket, " rename x");
  assert.equal(unknown.ok, false);
  assert.match(unknown.ok ? "" : unknown.error, /open, admin, close/);
  const wrongChoice = commandOptions(ticket, " open topic:autre");
  assert.equal(wrongChoice.ok, false);
  assert.match(wrongChoice.ok ? "" : wrongChoice.error, /Aide, Signalement/);
  assert.equal(commandBranch(ticket, " admin").complete, false);
  assert.deepEqual(
    commandBranch(ticket, " admin assign role:1").path.map((option) => option.name),
    ["admin", "assign"],
  );
});

test("numbers, integers and texts respect their declared bounds", () => {
  assert.deepEqual(commandOptions(play, "song:Help! volume:1,25 repeat:3"), {
    ok: true,
    options: [
      { name: "song", value: "Help!" },
      { name: "volume", value: 1.25 },
      { name: "repeat", value: 3 },
    ],
  });
  assert.equal(commandOptions(play, "song:Help! volume:2").ok, false);
  assert.equal(commandOptions(play, "song:Help! repeat:0").ok, false);
  assert.equal(commandOptions(play, `song:${"x".repeat(21)}`).ok, false);
  assert.equal(optionLabel("number"), "nombre");
  assert.equal(optionLabel("role"), "rôle");
  assert.equal(optionLabel("subcommand"), "sous-commande");
  assert.equal(optionHint(play.options?.[1] as CommandOption), "nombre entre 0 et 1.5");
});

test("the focused option drives autocomplete and choice suggestions", () => {
  const typing = focusedOption(play, "/play bea");
  assert.ok(typing !== null);
  assert.equal(typing.option.name, "song");
  assert.equal(typing.partial, "bea");
  assert.equal(typing.start, "/play ".length);
  assert.deepEqual(typing.options, [{ name: "song", value: "bea" }]);
  const later = focusedOption(play, "/play volume:1 song:kok");
  assert.ok(later !== null);
  assert.equal(later.option.name, "song");
  assert.deepEqual(later.options, [
    { name: "volume", value: "1" },
    { name: "song", value: "kok" },
  ]);
  assert.equal(focusedOption(play, "/play song:x volume:"), null);
  const choosing = focusedOption(ticket, "/ticket open topic:si");
  assert.ok(choosing !== null);
  assert.deepEqual(choosing.options, [{ name: "open", options: [{ name: "topic", value: "si" }] }]);
  const choices = choiceSuggestions(choosing.option, choosing.partial);
  assert.deepEqual(
    choices.map((choice) => choice.value),
    ["report"],
  );
  assert.equal(choiceInsert("/ticket open topic:si", choosing, choices[0]), "/ticket open topic:report ");
  assert.deepEqual(
    branchSuggestions(ticket, "/ticket ").map((option) => option.name),
    ["open", "admin", "close"],
  );
  assert.deepEqual(
    branchSuggestions(ticket, "/ticket ad").map((option) => option.name),
    ["admin"],
  );
  assert.deepEqual(branchSuggestions(ticket, "/ticket open "), []);
  assert.equal(branchInsert("/ticket ad", ticket.options?.[1] as CommandOption), "/ticket admin ");
});

test("modal fields are validated before the submission reaches the server", () => {
  const fields: TextInput[] = [
    { custom_id: "subject", label: "Sujet", style: "short", min_length: 3, max_length: 10 },
    { custom_id: "details", label: "Détails", style: "paragraph", required: false, max_length: 30 },
  ];
  assert.deepEqual(modalProblems(fields, { subject: "Aide" }), {});
  assert.deepEqual(Object.keys(modalProblems(fields, {})), ["subject"]);
  assert.match(modalProblems(fields, { subject: "ab" }).subject ?? "", /Au moins 3/);
  assert.match(modalProblems(fields, { subject: "x".repeat(11) }).subject ?? "", /Au plus 10/);
  assert.match(modalProblems(fields, { subject: "un\ndeux" }).subject ?? "", /seule ligne/);
  assert.deepEqual(modalProblems(fields, { subject: "Aide", details: "a\nb" }), {});
  assert.deepEqual(modalPayload(fields, { subject: "Aide" }), [
    { custom_id: "subject", value: "Aide" },
    { custom_id: "details", value: "" },
  ]);
});

test("embed timestamps follow Intl and a deferred reply gives up after fifteen minutes", () => {
  const at = Date.UTC(2026, 10, 29, 17, 30);
  assert.equal(
    embedTimestamp(at, "fr-FR", "UTC"),
    new Intl.DateTimeFormat("fr-FR", { dateStyle: "short", timeStyle: "short", timeZone: "UTC" }).format(at),
  );
  assert.equal(deferredStale(null, at), false);
  assert.equal(deferredStale(at, at + DEFERRED_WAIT_MS), false);
  assert.equal(deferredStale(at, at + DEFERRED_WAIT_MS + 1), true);
});
