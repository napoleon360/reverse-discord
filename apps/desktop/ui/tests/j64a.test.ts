import assert from "node:assert/strict";
import { before, test } from "node:test";
import {
  answerText,
  cleanedQuestions,
  freshQuestionId,
  givenAnswers,
  hasWritten,
  keptDrafts,
  mayApply,
  missingAnswer,
  moved,
  personName,
  questionsIssue,
  sampleQuestions,
} from "../src/lib/admissionModel.ts";
import type { ApplicationQuestion, OwnApplication } from "../src/lib/admissionModel.ts";
import type { GuideDraft, MemberGuide } from "../src/lib/guide.ts";
import { inviteCodeFrom, inviteCodeOf, inviteCodesIn } from "../src/lib/invites.ts";
import { guildGroups } from "../src/lib/settingsTree.ts";
import { installPage } from "./support/dom.ts";
import { parseMarkup } from "./support/markup.ts";
import type { MarkupNode } from "./support/markup.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

const QUESTIONS: ApplicationQuestion[] = [
  { id: "q1", title: "Pourquoi ici ?", kind: "paragraph", required: true },
  { id: "q2", title: "Votre jeu", kind: "choice", required: false, multiple: true, options: ["Échecs", "Poker"] },
];

const OWN: OwnApplication = {
  id: "7",
  guild_id: "5",
  guild_name: "Atelier",
  guild_icon_url: null,
  status: "pending",
  created_at: 100,
  expires_at: 200,
};

let admission: typeof import("../src/lib/admission.ts");
let guide: typeof import("../src/lib/guide.ts");
let onboardingApi: typeof import("../src/lib/onboardingApi.ts");
let api: typeof import("../src/lib/api.ts");
let discover: typeof import("../src/lib/discover.ts");
let store: typeof import("../src/lib/store.ts");
const answered: { method: string; path: string; body: unknown }[] = [];
let reply: { status: number; body: unknown } = { status: 200, body: {} };

before(async () => {
  installPage();
  const define = (name: string, value: unknown): void => void Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  define("navigator", { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" });
  define("matchMedia", () => ({ matches: false, addEventListener: () => undefined, removeEventListener: () => undefined }));
  define("fetch", async (url: string, init: { method?: string; body?: string } = {}) => {
    const place = new URL(url);
    answered.push({ method: init.method ?? "GET", path: `${place.pathname}${place.search}`, body: init.body === undefined ? null : JSON.parse(init.body) });
    return new Response(JSON.stringify(reply.body), { status: reply.status, headers: { "content-type": "application/json" } });
  });
  admission = await sharedModule("lib/admission");
  guide = await sharedModule("lib/guide");
  onboardingApi = await sharedModule("lib/onboardingApi");
  api = await sharedModule("lib/api");
  discover = await sharedModule("lib/discover");
  store = await sharedModule("lib/store");
});

test("a form names the first problem of its questions and sends only what counts", () => {
  assert.equal(questionsIssue(QUESTIONS), null);
  assert.equal(questionsIssue([{ id: "q1", title: "  ", kind: "short" }]), "Question 1 : écrivez son intitulé.");
  assert.equal(questionsIssue([{ id: "q1", title: "Un", kind: "choice", options: ["a", " "] }]), "Question 1 : proposez au moins 2 choix.");
  assert.equal(questionsIssue([{ id: "q1", title: "Un", kind: "choice", options: ["a", " a "] }]), "Question 1 : deux choix portent le même texte.");
  assert.deepEqual(cleanedQuestions([{ id: "q1", title: " Un ", kind: "short", multiple: true, options: ["reste"] }]), [
    { id: "q1", title: "Un", kind: "short", required: false },
  ]);
  assert.deepEqual(cleanedQuestions([{ id: "q3", title: "Deux", kind: "choice", options: [" a ", "", "b"] }])[0]?.options, ["a", "b"]);
  assert.equal(freshQuestionId([{ id: "q1", title: "", kind: "short" }, { id: "q3", title: "", kind: "short" }]), "q2");
  assert.deepEqual(moved(["a", "b", "c"], 2, -1), ["a", "c", "b"]);
  assert.deepEqual(moved(["a", "b"], 0, -1), ["a", "b"]);
  assert.equal(questionsIssue(sampleQuestions()), null);
});

test("a required question holds the form back, an optional one is left out when empty", () => {
  const empty = { q1: { text: "  ", choices: [] }, q2: { text: "", choices: [] } };
  assert.equal(missingAnswer(QUESTIONS, empty), "Répondez à « Pourquoi ici ? » pour envoyer votre candidature.");
  const filled = { q1: { text: " Pour jouer ", choices: [] }, q2: { text: "", choices: [] } };
  assert.equal(missingAnswer(QUESTIONS, filled), null);
  assert.deepEqual(givenAnswers(QUESTIONS, filled), [{ question_id: "q1", question: "Pourquoi ici ?", text: "Pour jouer" }]);
  assert.deepEqual(givenAnswers(QUESTIONS, { ...filled, q2: { text: "", choices: ["Poker"] } })[1], { question_id: "q2", question: "Votre jeu", choices: ["Poker"] });
  assert.equal(answerText({ question: "Votre jeu", choices: ["Échecs", "Poker"] }), "Échecs, Poker");
  assert.equal(answerText({ question: "Votre jeu" }), "Sans réponse");
});

test("a form that changes keeps what was written and drops only a choice that left", () => {
  const drafts = { q1: { text: "Un long paragraphe", choices: [] }, q2: { text: "", choices: ["Poker", "Échecs"] } };
  const changed: ApplicationQuestion[] = [
    { id: "q1", title: "Et maintenant ?", kind: "paragraph", required: true },
    { id: "q2", title: "Votre jeu", kind: "choice", options: ["Échecs", "Tarot"] },
    { id: "q3", title: "Nouvelle", kind: "short" },
  ];
  assert.deepEqual(keptDrafts(changed, drafts), {
    q1: { text: "Un long paragraphe", choices: [] },
    q2: { text: "", choices: ["Échecs"] },
    q3: { text: "", choices: [] },
  });
  assert.equal(hasWritten(drafts), true);
  assert.equal(hasWritten({ q1: { text: "  ", choices: [] } }), false);
  assert.equal(hasWritten({}), false);
});

test("a waiting application cannot be doubled, and a refusal opens the form again after its delay", () => {
  assert.equal(mayApply(undefined, 0), true);
  assert.equal(mayApply(OWN, 1_000), false);
  assert.equal(mayApply({ ...OWN, status: "rejected", reapply_at: 500 }, 499), false);
  assert.equal(mayApply({ ...OWN, status: "rejected", reapply_at: 500 }, 500), true);
  assert.equal(mayApply({ ...OWN, status: "withdrawn" }, 0), true);
  assert.equal(personName(undefined), "un ancien membre");
  assert.equal(personName({ id: "1", username: "ada", display_name: " " }), "ada");
});

test("every refusal of the server becomes a French sentence, without the raw text", async () => {
  for (const [status, code] of [[403, 40174], [403, 40175], [403, 40176], [403, 40177], [403, 40178], [403, 40179], [403, 40180], [403, 40181], [403, 40182], [403, 40101], [429, 0]] as const) {
    const said = admission.admissionRefusal(new api.ApiError(status, code, "raw server text"));
    assert.match(said, /\.$/u, `${code}`);
    assert.doesNotMatch(said, /raw|undefined/u);
  }
  assert.equal(admission.needsApplication(new api.ApiError(403, 40174, "")), true);
  assert.equal(admission.needsApplication(new api.ApiError(403, 40009, "")), false);
  reply = { status: 403, body: { code: 40177, message: "settled" } };
  const outcome = await admission.approveApplication("5", "7");
  assert.equal(outcome.ok, false);
  assert.match(outcome.ok ? "" : outcome.error, /déjà été traitée/u);
});

test("a candidate uses the door they came by, and the team only its own server", async () => {
  answered.length = 0;
  reply = { status: 200, body: OWN };
  await admission.sendApplication({ kind: "invite", code: "Atelier-Nord" }, [{ question_id: "q1", question: "Pourquoi ici ?", text: "Oui" }]);
  await admission.sendApplication({ kind: "discover", guildId: "5" }, []);
  reply = { status: 200, body: { applications: [], pending: 0 } };
  await admission.memberApplications("5", "rejected", "90");
  await admission.memberApplications("5", null, null);
  assert.deepEqual(
    answered.map((entry) => [entry.method, entry.path.replace(/^.*\/api\/v1/u, "")]),
    [
      ["POST", "/invites/Atelier-Nord/application"],
      ["POST", "/guilds/5/discover-application"],
      ["GET", "/guilds/5/member-applications?status=rejected&before=90"],
      ["GET", "/guilds/5/member-applications"],
    ],
  );
  assert.deepEqual(answered[0]?.body, { answers: [{ question_id: "q1", question: "Pourquoi ici ?", text: "Oui" }] });
});

test("a chosen address is read everywhere a code is read", () => {
  for (const slug of ["abc", "mon-serveur", "a1-b2-c3", "x".repeat(32)]) {
    assert.equal(inviteCodeFrom(slug), slug);
    assert.equal(inviteCodeOf(`rcord://invite/${slug}`, null), slug);
    assert.deepEqual(inviteCodesIn(`Venez : https://chat.example.org/invite/${slug}.`, "https://chat.example.org"), [slug]);
  }
});

test("Découvrir knows which servers read applications", () => {
  const [open, reviewed] = discover.readDiscoverable([
    { id: "1", name: "Ouvert" },
    { id: "2", name: "Lu", applications: true },
  ]);
  assert.equal(open?.applications, false);
  assert.equal(reviewed?.applications, true);
});

test("the settings show applications to whoever may expel, and the rest to whoever manages the server", () => {
  const none = { manage: false, ban: false, audit: false, moderate: false, webhooks: false, follows: false };
  const ids = (grants: Parameters<typeof guildGroups>[1]): string[] => guildGroups("Pi", grants).flatMap((group) => group.entries.map((entry) => entry.id));
  assert.ok(ids({ ...none, kick: true }).includes("applications"));
  assert.ok(!ids({ ...none, kick: true }).includes("access"));
  assert.ok(!ids({ ...none, kick: true }).includes("guide"));
  assert.ok(!ids(none).includes("applications"));
  assert.deepEqual(["access", "applications", "guide"].filter((id) => !ids({ ...none, manage: true }).includes(id)), []);
});

const DRAFT: GuideDraft = {
  enabled: true,
  welcome: " Bienvenue ",
  author_id: "1",
  tasks: [
    { id: "t1", title: " Lire ", kind: "read_channel", channel_id: "10" },
    { id: "t2", title: "Écrire", kind: "post_message", channel_id: "11" },
    { id: "t3", title: "Règles", kind: "accept_rules", channel_id: "10" },
  ],
  resources: [{ channel_id: "10", title: " FAQ ", description: " Tout " }],
  updated_at: 40,
};

test("a guide says what it lacks before it is sent, and drops what does not belong to a task", () => {
  const known = new Set(["10", "11"]);
  assert.equal(guide.guideIssue(DRAFT, known), null);
  assert.match(guide.guideIssue({ ...DRAFT, welcome: " " }, known) ?? "", /message de bienvenue/u);
  assert.match(guide.guideIssue({ ...DRAFT, tasks: DRAFT.tasks.slice(0, 2) }, known) ?? "", /au moins 3 étapes/u);
  assert.equal(guide.guideIssue({ ...DRAFT, enabled: false, welcome: "", tasks: [] }, known), null);
  assert.match(guide.guideIssue(DRAFT, new Set(["10"])) ?? "", /Étape 2 : choisissez un salon/u);
  assert.match(guide.guideIssue({ ...DRAFT, resources: [...DRAFT.resources, ...DRAFT.resources] }, known) ?? "", /même salon/u);
  const cleaned = guide.cleanedDraft(DRAFT);
  assert.equal(cleaned.welcome, "Bienvenue");
  assert.deepEqual(cleaned.tasks[2], { id: "t3", title: "Règles", kind: "accept_rules" });
  assert.deepEqual(cleaned.resources[0], { channel_id: "10", title: "FAQ", description: "Tout" });
  assert.equal(guide.freshTaskId(DRAFT.tasks), "t4");
});

test("a step or a page kept from a manager goes back as it came and never shows in the preview", () => {
  const draft: GuideDraft = {
    ...DRAFT,
    tasks: [...DRAFT.tasks.slice(0, 2), { id: "t9", title: "", kind: "read_channel", hidden: true }],
    resources: [...DRAFT.resources, { channel_id: "0", title: "", kept: 1 }, { channel_id: "0", title: "", kept: 2 }],
  };
  const known = new Set(["10", "11"]);
  assert.equal(guide.guideIssue(draft, known), null);
  const cleaned = guide.cleanedDraft(draft);
  assert.deepEqual(cleaned.tasks[2], { id: "t9", title: "", kind: "read_channel", hidden: true });
  assert.deepEqual(cleaned.resources[2], { channel_id: "0", title: "", description: "", kept: 2 });
  assert.equal(cleaned.updated_at, 40);
  const preview = guide.previewOf("5", draft, undefined);
  assert.equal(preview.tasks.length, 2);
  assert.equal(preview.resources.length, 1);
});

test("a guide or a welcome changed by someone else is told as such, and never as a broken channel", async () => {
  reply = { status: 403, body: { code: 40183, message: "raw server text" } };
  const saved = await guide.saveGuide("5", DRAFT);
  assert.equal(saved.ok ? "" : saved.error, guide.GUIDE_CHANGED);
  assert.match(guide.GUIDE_CHANGED, /relisez-le/u);
  const welcome = await onboardingApi.saveOnboarding("5", {
    enabled: false,
    prompts: [],
    default_channel_ids: ["10"],
    hidden_default_channels: 0,
    updated_at: 40,
  });
  assert.equal(welcome.ok ? "" : welcome.error, onboardingApi.ONBOARDING_CHANGED);
  reply = { status: 400, body: { code: 40000, message: "raw server text" } };
  const refused = await guide.saveGuide("5", DRAFT);
  assert.match(refused.ok ? "" : refused.error, /chaque salon existe encore/u);
});

test("a new message joins a page without losing what was already opened above", () => {
  const list = (from: number, to: number): { id: string }[] =>
    Array.from({ length: to - from + 1 }, (_, index) => ({ id: String(from + index) }));
  const ids = (entries: readonly { id: string }[]): string[] => entries.map((entry) => entry.id);
  assert.deepEqual(ids(guide.mergedPage(list(10, 59), list(30, 60), true)), ids(list(10, 60)));
  assert.deepEqual(ids(guide.mergedPage(list(10, 59), list(90, 139), true)), ids(list(90, 139)));
  assert.deepEqual(ids(guide.mergedPage(list(10, 14), list(11, 14), false)), ids(list(11, 14)));
  assert.deepEqual(guide.mergedPage([], [], false), []);
});

const MEMBER_GUIDE: MemberGuide = {
  guild_id: "5",
  enabled: true,
  welcome: "Bienvenue <b>ici</b>",
  author: { id: "1", username: "ada", display_name: "Ada" },
  tasks: [
    { id: "t1", title: "Lire les annonces", kind: "read_channel", channel_id: "10", done: true },
    { id: "t2", title: "Se présenter", kind: "post_message", channel_id: "11", done: false },
    { id: "t3", title: "Salon parti", kind: "read_channel", channel_id: "99", done: false },
  ],
  resources: [{ channel_id: "10", title: "Questions fréquentes" }, { channel_id: "98", title: "Page partie" }],
  key_channel_ids: ["11", "97"],
  finished: false,
  hidden: false,
};

const CHANNELS = [
  { id: "10", guild_id: "5", name: "annonces", kind: "text", position: 0 },
  { id: "11", guild_id: "5", name: "presentations", kind: "text", position: 1 },
];

async function drawn(path: string, props: Record<string, unknown>, state: Record<string, unknown> = {}): Promise<MarkupNode> {
  return parseMarkup(await renderComponent(path, props, state));
}

function spoken(node: MarkupNode): string {
  return node.words();
}

test("the guide shows no trace of a channel that left, and never the progress of anyone in a preview", async () => {
  store.app.update((state) => ({ ...state, channels: CHANNELS }) as never);
  const view = await drawn("ServerGuideView", { guide: MEMBER_GUIDE, guildName: "Atelier" });
  const text = spoken(view);
  assert.match(text, /vous accueille sur Atelier Ada/u);
  assert.match(text, /1 étape sur 2/u);
  assert.match(text, /Ouvrir #presentations/u);
  assert.match(text, /Bienvenue <b>ici<\/b>|Bienvenue &lt;b&gt;ici&lt;\/b&gt;/u);
  assert.doesNotMatch(text, /Salon parti|Page partie|9[789]|undefined/u);
  const preview = guide.previewOf("5", DRAFT, { id: "1", username: "ada" });
  assert.ok(preview.tasks.every((task) => !task.done));
  const shown = await drawn("ServerGuideView", { guide: preview, guildName: "Atelier", preview: true });
  assert.match(spoken(shown), /0 étape sur 3/u);
  assert.ok(shown.all("button").every((button) => button.getAttribute("disabled") !== null));
  const orphan = await drawn("ServerGuideView", { guide: { ...MEMBER_GUIDE, author: undefined }, guildName: "Atelier" });
  assert.match(spoken(orphan), /vous accueille sur Atelier L'équipe du serveur/u);
});
