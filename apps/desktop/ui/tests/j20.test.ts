import assert from "node:assert/strict";
import { test } from "node:test";
import {
  HAS_CHOICES,
  TOKEN_ORDER,
  addToken,
  dateBound,
  describe,
  draftAt,
  filtersOf,
  fold,
  formatDate,
  parseDate,
  parseTyped,
  resolveToken,
  suggest,
  tokenKind,
  tokenOf,
} from "../src/lib/searchTokens.ts";
import type { SearchToken, TokenContext } from "../src/lib/searchTokens.ts";
import {
  EVENT_OPEN_ENDED_SECS,
  GROUP_MAX_MEMBERS,
  NOTE_MAX,
  canRemoveRecipient,
  defaultThreadName,
  eventDraftIssue,
  eventStatus,
  eventWhen,
  eventsLabel,
  fromLocalInput,
  groupCandidates,
  groupFull,
  interestLabel,
  mutualTabLabel,
  noteIssue,
  replyLabel,
  sortThreads,
  toLocalInput,
  upcomingEvents,
} from "../src/lib/socialView.ts";
import type { GuildEvent } from "../src/lib/socialView.ts";

const NOW = new Date(2026, 10, 22, 15, 30).getTime();
const NOW_SECS = Math.floor(NOW / 1000);
const CONTEXT: TokenContext = {
  members: [
    { id: "1", username: "alice", name: "Alice Léa" },
    { id: "2", username: "bob", name: "Bob" },
    { id: "3", username: "albert", name: "Albert" },
  ],
  channels: [
    { id: "10", name: "général" },
    { id: "11", name: "annonces" },
  ],
  now: NOW,
};

function user(id: string, username: string) {
  return { id, username, display_name: null, avatar_url: null };
}

function thread(id: string, archived: boolean, last: string | null) {
  return {
    id,
    guild_id: "1",
    parent_channel_id: "10",
    starter_message_id: null,
    creator_id: "1",
    name: `fil ${id}`,
    archived,
    message_count: 0,
    last_message_id: last,
    created_at: 0,
  };
}

function event(patch: Partial<GuildEvent>): GuildEvent {
  return {
    id: "70",
    guild_id: "1",
    channel_id: "30",
    creator_id: "1",
    name: "Soirée jeux",
    description: "",
    starts_at: NOW_SECS + 3600,
    ends_at: NOW_SECS + 7200,
    status: "scheduled",
    interested_count: 0,
    interested: false,
    ...patch,
  };
}

test("token names are recognised in French and in English, with or without accents", () => {
  assert.equal(fold("Après-Midi"), "apres-midi");
  assert.equal(tokenKind("de"), "de");
  assert.equal(tokenKind("FROM"), "de");
  assert.equal(tokenKind("dans"), "dans");
  assert.equal(tokenKind("contient"), "contient");
  assert.equal(tokenKind("has"), "contient");
  assert.equal(tokenKind("avant"), "avant");
  assert.equal(tokenKind("après"), "après");
  assert.equal(tokenKind("apres"), "après");
  assert.equal(tokenKind("after"), "après");
  assert.equal(tokenKind("pendant"), null);
  assert.deepEqual(TOKEN_ORDER, ["de", "dans", "contient", "avant", "après"]);
});

test("the word being typed decides which suggestions are offered", () => {
  assert.equal(draftAt(""), null);
  assert.equal(draftAt("bonjour "), null);
  assert.equal(draftAt("bonjour le monde"), null);
  assert.deepEqual(draftAt("projet co"), { kind: null, partial: "co", start: 7 });
  assert.deepEqual(draftAt("de:ali"), { kind: "de", partial: "ali", start: 0 });
  assert.deepEqual(draftAt("plan dans:"), { kind: "dans", partial: "", start: 5 });
  assert.deepEqual(draftAt("apres:2026"), { kind: "après", partial: "2026", start: 0 });
  assert.equal(draftAt("http://exemple"), null);

  const kinds = suggest({ kind: null, partial: "", start: 0 }, CONTEXT);
  assert.deepEqual(
    kinds.map((entry) => entry.label),
    ["de:", "dans:", "contient:", "avant:", "après:"],
  );
  assert.ok(kinds.every((entry) => entry.kind === null && entry.hint !== ""));
  assert.deepEqual(
    suggest({ kind: null, partial: "a", start: 0 }, CONTEXT).map((entry) => entry.value),
    ["avant", "après"],
  );
  assert.deepEqual(
    suggest({ kind: "de", partial: "al", start: 0 }, CONTEXT).map((entry) => entry.value),
    ["1", "3"],
  );
  assert.deepEqual(
    suggest({ kind: "de", partial: "LÉA", start: 0 }, CONTEXT).map((entry) => entry.label),
    ["Alice Léa"],
  );
  assert.deepEqual(
    suggest({ kind: "dans", partial: "gene", start: 0 }, CONTEXT).map((entry) => entry.value),
    ["10"],
  );
  assert.deepEqual(
    suggest({ kind: "contient", partial: "", start: 0 }, CONTEXT).map((entry) => entry.value),
    HAS_CHOICES.map((choice) => choice.value),
  );
  assert.deepEqual(
    suggest({ kind: "contient", partial: "int", start: 0 }, CONTEXT).map((entry) => entry.value),
    ["embed"],
  );
  const dates = suggest({ kind: "avant", partial: "", start: 0 }, CONTEXT);
  assert.deepEqual(
    dates.map((entry) => [entry.label, entry.value]),
    [
      ["aujourd'hui", "2026-11-22"],
      ["hier", "2026-11-21"],
      ["il y a 7 jours", "2026-11-15"],
      ["il y a 30 jours", "2026-10-23"],
    ],
  );
  const typed = suggest({ kind: "après", partial: "2026-11-01", start: 0 }, CONTEXT);
  assert.deepEqual(typed.map((entry) => entry.value), ["2026-11-01"]);
  assert.equal(typed[0]?.label, "01/11/2026");
  assert.equal(tokenOf(kinds[0]!), null);
  assert.deepEqual(tokenOf(dates[1]!), { kind: "avant", value: "2026-11-21", label: "hier" });
});

test("dates are read in both notations and become day bounds", () => {
  assert.equal(parseDate("2026-11-20", NOW), "2026-11-20");
  assert.equal(parseDate("5/3/2026", NOW), "2026-03-05");
  assert.equal(parseDate("Hier", NOW), "2026-11-21");
  assert.equal(parseDate("aujourd'hui", NOW), "2026-11-22");
  assert.equal(parseDate("2026-02-30", NOW), null);
  assert.equal(parseDate("demain", NOW), null);
  assert.equal(formatDate("2026-11-20"), "20/11/2026");
  assert.equal(dateBound("avant", "2026-11-20"), String(new Date(2026, 10, 20).getTime()));
  assert.equal(dateBound("après", "2026-11-20"), String(new Date(2026, 10, 21).getTime()));
  assert.equal(dateBound("après", "2026-12-31"), String(new Date(2027, 0, 1).getTime()));
  assert.equal(dateBound("avant", "pas une date"), null);
});

test("typed tokens resolve to pills and pills to query filters", () => {
  assert.deepEqual(resolveToken("de", "ALICE", CONTEXT), { kind: "de", value: "1", label: "Alice Léa" });
  assert.deepEqual(resolveToken("de", "bob", CONTEXT), { kind: "de", value: "2", label: "Bob" });
  assert.equal(resolveToken("de", "zoé", CONTEXT), null);
  assert.equal(resolveToken("de", " ", CONTEXT), null);
  assert.deepEqual(resolveToken("dans", "#General", CONTEXT), {
    kind: "dans",
    value: "10",
    label: "général",
  });
  assert.deepEqual(resolveToken("contient", "Intégration", CONTEXT), {
    kind: "contient",
    value: "embed",
    label: "intégration",
  });
  assert.equal(resolveToken("contient", "vidéo", CONTEXT), null);
  assert.deepEqual(resolveToken("avant", "hier", CONTEXT), {
    kind: "avant",
    value: "2026-11-21",
    label: "21/11/2026",
  });

  const first: SearchToken = { kind: "contient", value: "image", label: "image" };
  const second: SearchToken = { kind: "de", value: "1", label: "Alice Léa" };
  const replaced: SearchToken = { kind: "contient", value: "link", label: "lien" };
  const tokens = addToken(addToken(addToken([], first), second), replaced);
  assert.deepEqual(tokens, [second, replaced]);

  const parsed = parseTyped("plan de:alice contient:image avant:2026-11-20 de:inconnu  budget", CONTEXT);
  assert.equal(parsed.text, "plan de:inconnu budget");
  assert.deepEqual(
    parsed.tokens.map((token) => [token.kind, token.value]),
    [
      ["de", "1"],
      ["contient", "image"],
      ["avant", "2026-11-20"],
    ],
  );
  assert.deepEqual(filtersOf(parsed.tokens), {
    author_id: "1",
    has: "image",
    before: String(new Date(2026, 10, 20).getTime()),
  });
  assert.deepEqual(
    filtersOf([
      { kind: "dans", value: "10", label: "général" },
      { kind: "après", value: "2026-11-20", label: "20/11/2026" },
    ]),
    { channel_id: "10", after: String(new Date(2026, 10, 21).getTime()) },
  );
  assert.deepEqual(filtersOf([]), {});
  assert.equal(describe(parsed.tokens, " plan "), "de: Alice Léa · contient: image · avant: 20/11/2026 · « plan »");
  assert.equal(describe([], "plan"), "« plan »");
  assert.equal(describe([second], ""), "de: Alice Léa");
});

test("threads get a default name, a reply count and an order", () => {
  assert.equal(defaultThreadName("  Qui vient\nsamedi ?  "), "Qui vient samedi ?");
  assert.equal(defaultThreadName(""), "Nouveau fil");
  assert.equal(defaultThreadName("La fin ||il meurt\nseul|| du film"), "La fin du film");
  assert.equal(defaultThreadName("||il meurt||"), "Nouveau fil");
  assert.equal(Array.from(defaultThreadName("é".repeat(80))).length, 40);
  assert.equal(replyLabel(0), "Aucune réponse");
  assert.equal(replyLabel(1), "1 réponse");
  assert.equal(replyLabel(12), "12 réponses");
  const sorted = sortThreads([
    thread("5", true, "900"),
    thread("6", false, null),
    thread("4", false, "50"),
    thread("7", false, "1000"),
  ]);
  assert.deepEqual(
    sorted.map((entry) => entry.id),
    ["7", "4", "6", "5"],
  );
});

test("events follow the clock the same way as the server", () => {
  assert.equal(eventStatus(event({}), NOW_SECS), "scheduled");
  assert.equal(eventStatus(event({}), NOW_SECS + 3600), "active");
  assert.equal(eventStatus(event({}), NOW_SECS + 7200), "completed");
  assert.equal(eventStatus(event({ status: "active" }), NOW_SECS), "active");
  assert.equal(eventStatus(event({ status: "canceled" }), NOW_SECS + 4000), "canceled");
  assert.equal(
    eventStatus(event({ ends_at: null }), NOW_SECS + 3600 + EVENT_OPEN_ENDED_SECS - 1),
    "active",
  );
  assert.equal(
    eventStatus(event({ ends_at: null }), NOW_SECS + 3600 + EVENT_OPEN_ENDED_SECS),
    "completed",
  );
  const listed = upcomingEvents(
    [
      event({ id: "3", starts_at: NOW_SECS + 500 }),
      event({ id: "2", status: "canceled" }),
      event({ id: "1", starts_at: NOW_SECS + 100, ends_at: null }),
      event({ id: "4", starts_at: NOW_SECS - 9000, ends_at: NOW_SECS - 10 }),
    ],
    NOW_SECS,
  );
  assert.deepEqual(
    listed.map((entry) => entry.id),
    ["1", "3"],
  );
  assert.equal(eventsLabel(1), "1 événement");
  assert.equal(eventsLabel(3), "3 événements");
  assert.equal(interestLabel(0), "Personne n'est encore intéressé");
  assert.equal(interestLabel(1), "1 personne intéressée");
  assert.equal(interestLabel(4), "4 personnes intéressées");
  assert.equal(eventWhen(event({}), NOW_SECS), "Aujourd'hui à 16:30");
  assert.equal(eventWhen(event({ starts_at: NOW_SECS + 86_400 }), NOW_SECS), "Demain à 15:30");
  assert.equal(
    eventWhen(event({ starts_at: Math.floor(new Date(2026, 11, 5, 9, 5).getTime() / 1000) }), NOW_SECS),
    "Le 05/12/2026 à 09:05",
  );
  assert.equal(eventWhen(event({ status: "active" }), NOW_SECS), "En cours");
  assert.equal(eventWhen(event({ status: "completed" }), NOW_SECS), "Terminé");
  assert.equal(eventWhen(event({ status: "canceled" }), NOW_SECS), "Annulé");
});

test("event drafts convert local dates and report what is missing", () => {
  const local = toLocalInput(NOW_SECS);
  assert.equal(local, "2026-11-22T15:30");
  assert.equal(fromLocalInput(local), NOW_SECS);
  assert.equal(fromLocalInput(""), null);
  assert.equal(fromLocalInput("demain"), null);
  assert.equal(eventDraftIssue("Soirée", NOW_SECS + 60, null, NOW_SECS), null);
  assert.equal(eventDraftIssue("Soirée", NOW_SECS + 60, NOW_SECS + 120, NOW_SECS), null);
  assert.match(eventDraftIssue("  ", NOW_SECS + 60, null, NOW_SECS) ?? "", /nom/);
  assert.match(eventDraftIssue("x".repeat(101), NOW_SECS + 60, null, NOW_SECS) ?? "", /nom/);
  assert.match(eventDraftIssue("Soirée", null, null, NOW_SECS) ?? "", /début/);
  assert.match(eventDraftIssue("Soirée", NOW_SECS - 3600, null, NOW_SECS) ?? "", /futur/);
  assert.match(eventDraftIssue("Soirée", NOW_SECS + 60, NOW_SECS + 60, NOW_SECS) ?? "", /fin/);
});

test("groups list the friends who can still join and who may be removed", () => {
  const group = {
    id: "20",
    is_group: true,
    name: "Projet",
    recipients: [user("1", "alice"), user("2", "bob")],
    owner_id: "1",
    icon_url: null,
  };
  const relationships = [
    { user: user("2", "bob"), kind: "friend" as const },
    { user: user("3", "carol"), kind: "friend" as const },
    { user: user("4", "dave"), kind: "pending_out" as const },
    { user: user("5", "erin"), kind: "blocked" as const },
  ];
  assert.deepEqual(
    groupCandidates(relationships, group).map((entry) => entry.id),
    ["3"],
  );
  assert.equal(groupFull(group), false);
  const crowded = {
    ...group,
    recipients: Array.from({ length: GROUP_MAX_MEMBERS }, (_, index) => user(String(index + 1), `u${index}`)),
  };
  assert.equal(groupFull(crowded), true);
  assert.equal(canRemoveRecipient(group, "1", "2"), true);
  assert.equal(canRemoveRecipient(group, "1", "1"), false);
  assert.equal(canRemoveRecipient(group, "2", "1"), false);
  assert.equal(canRemoveRecipient(group, null, "2"), false);
  assert.equal(canRemoveRecipient({ ...group, owner_id: null }, "1", "2"), false);
  assert.equal(canRemoveRecipient({ ...group, is_group: false }, "1", "2"), false);
});

test("profile tabs and notes have bounded labels", () => {
  assert.equal(mutualTabLabel("guilds", 0), "Serveurs en commun");
  assert.equal(mutualTabLabel("guilds", 2), "Serveurs en commun (2)");
  assert.equal(mutualTabLabel("friends", 1), "Amis en commun (1)");
  assert.equal(noteIssue("é".repeat(NOTE_MAX)), null);
  assert.match(noteIssue("é".repeat(NOTE_MAX + 1)) ?? "", /256/);
});
