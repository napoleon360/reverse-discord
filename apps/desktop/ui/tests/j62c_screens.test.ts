import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { installPage } from "./support/dom.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

installPage();
const { app } = await sharedModule<typeof import("../src/lib/store.ts")>("lib/store");
const { sealState } = await sharedModule<typeof import("../src/lib/sealView.ts")>("lib/sealView");
const { IDLE_SEAL } = await sharedModule<typeof import("../src/lib/mediaCipher.ts")>("lib/mediaCipher");

const nothing = (): void => undefined;
const person = (id: string, display_name: string) => ({ id, username: `compte${id}`, display_name });
const holder = (leaf: number, user: string) => ({ leaf, user, key: new Uint8Array(32).fill(leaf), own: user === "1" });

app.update((state) => ({
  ...state,
  user: person("1", "Alice") as never,
  members: [person("2", "Bob"), person("3", "Bob"), person("4", "Mallory")] as never,
  voice: { ...state.voice, encrypted: true, connected: true },
}));

const texts = (body: string): string => body.replace(/<!--.*?-->/g, "").replace(/<[^>]+>/g, " ").replace(/\s+/g, " ");

test("while the keys are changing the tab shows who holds them, without a code, without a fingerprint and without a button to copy", async () => {
  sealState.set({ ...IDLE_SEAL, sending: true, agreed: true, holders: [holder(0, "1"), holder(1, "2")], proof: null });
  const body = await renderComponent("CallProof", {});
  assert.match(body, /data-testid="call-code-hidden"/);
  for (const absent of ["call-code", "call-code-copy", "call-print", "call-reading-start"]) {
    assert.doesNotMatch(body, new RegExp(`data-testid="${absent}"`), absent);
  }
  assert.equal(body.match(/data-testid="call-holder"/g)?.length, 2);
  assert.match(texts(body), /Le code s'affichera quand tous les appareils utiliseront la même clé/);
  assert.match(texts(body), /Il change à chaque arrivée et à chaque départ/);
  assert.match(texts(body), /Il ne prouve pas qui se trouve derrière un nom/);
  assert.match(texts(body), /Le code seul ne montre pas une personne en trop/);
  assert.match(texts(body), /tous lisent encore le même code\. Comptez aussi les personnes de la liste ci-dessous et comparez leurs empreintes/);
  assert.match(texts(body), /2 présences, la vôtre comprise/);
});

test("the list shows every presence of the group, flags the ones the channel does not show and never adds one the group does not hold", async () => {
  sealState.set({
    ...IDLE_SEAL,
    agreed: true,
    holders: [holder(0, "1"), holder(1, "2"), holder(2, "3"), holder(3, "4"), holder(4, "2")],
    strangers: ["4"],
    doubled: ["2"],
    outside: ["3"],
  });
  const early = await renderComponent("CallProof", {});
  assert.doesNotMatch(early, /call-holder-stranger/, "somebody who has just left is not called a stranger at once");
  const body = await renderComponent("CallProof", {}, { lasting: "4" });
  const rows = body.split('data-testid="call-holder"').slice(1);
  assert.deepEqual(rows.map((row) => /data-user-id="(\d+)"/.exec(row)?.[1]), ["1", "2", "3", "4", "2"]);
  assert.deepEqual(rows.map((row) => row.includes("call-holder-stranger")), [false, false, false, true, false]);
  assert.deepEqual(rows.map((row) => row.includes("call-holder-doubled")), [false, true, false, false, true]);
  assert.deepEqual(rows.map((row) => row.includes("call-holder-namesake")), [false, true, true, false, true], "a name carried by two accounts is not enough to know who it is");
  assert.match(texts(rows[3]), /Mallory @compte4/);
  sealState.set({ ...IDLE_SEAL, outside: ["2", "3"] });
  const without = await renderComponent("CallProof", {});
  assert.match(without, /data-testid="call-holders-empty"/);
  assert.doesNotMatch(without, /call-holders-outside/, "a device without keys does not blame the others");
});

test("a hostile name neither turns the line around nor hides that it looks like another one", async () => {
  const { members } = get(app);
  app.update((state) => ({ ...state, members: [person("2", "Bob"), person("4", "B\u200bob\u202e")] as never }));
  sealState.set({ ...IDLE_SEAL, agreed: true, holders: [holder(0, "1"), holder(1, "2"), holder(2, "4")] });
  const body = await renderComponent("CallProof", {});
  const rows = body.split('data-testid="call-holder"').slice(1);
  assert.deepEqual(rows.map((row) => row.includes("call-holder-namesake")), [false, true, true]);
  assert.doesNotMatch(body, /\u202e/);
  assert.equal(body.match(/<bdi>/g)?.length, 6, "each name and each account keeps its own reading direction");
  app.update((state) => ({ ...state, members }));
});

test("the call line turns to an alert when an account holds the keys twice", async () => {
  sealState.set({ ...IDLE_SEAL, sending: true, reason: null, agreed: true, holders: [holder(0, "1"), holder(1, "2"), holder(2, "2")], doubled: ["2"], proof: { authenticator: new Uint8Array(32), holders: [] } });
  const body = await renderComponent("CallSeal", {});
  assert.match(body, /data-phase="suspect"/);
  assert.match(texts(body), /Appel à vérifier : présence en double/);
  assert.match(texts(body), /Présence en double dans les clés de l'appel : Bob/);
  sealState.set({ ...IDLE_SEAL, sending: true, reason: null, agreed: true, holders: [holder(0, "1"), holder(1, "2")], proof: { authenticator: new Uint8Array(32), holders: [] } });
  assert.match(await renderComponent("CallSeal", {}), /data-phase="ready"/);
});

test("the privacy tab says what the server still sees in an encrypted call, and only there", async () => {
  sealState.set(IDLE_SEAL);
  const props = { samples: [], encryption: { tone: "ok", label: "Chiffré (expérimental)", detail: "" }, onvoicesettings: nothing };
  const sealed = await renderComponent("VoicePrivacyTab", props);
  assert.match(sealed, /data-testid="call-proof"/);
  assert.doesNotMatch(sealed, /privacy-prints/);
  for (const named of [/qui parle/, /table de sons/, /tableau blanc/, /visionnage commun/, /robots/]) {
    assert.match(texts(sealed.slice(sealed.indexOf('data-testid="privacy-seen"'))), named);
  }
  app.update((state) => ({ ...state, voice: { ...state.voice, encrypted: false } }));
  const clear = await renderComponent("VoicePrivacyTab", props);
  assert.doesNotMatch(clear, /call-proof|privacy-seen/);
  assert.match(clear, /privacy-prints/);
});

test("the verification window of a member shows the code of an encrypted call shared with that member, and the direct link otherwise", async () => {
  const window = (): Promise<string> => renderComponent("VoiceToolsLayer", { view: { kind: "verify", userId: "2" }, onclose: nothing }, { checking: false });
  const seat = (channelId: string) => ({ "2": { channelId } }) as never;
  app.update((state) => ({ ...state, voice: { ...state.voice, encrypted: true, channelId: "70" }, voiceStates: seat("70") }));
  const together = await window();
  assert.match(together, /data-testid="call-proof"/);
  assert.doesNotMatch(together, /rien à comparer/);
  app.update((state) => ({ ...state, voiceStates: seat("80") }));
  assert.doesNotMatch(await window(), /data-testid="call-proof"/);
  app.update((state) => ({ ...state, voice: { ...state.voice, encrypted: false }, voiceStates: seat("70") }));
  assert.match(await window(), /data-testid="verify-voice-none"/);
});

test("the reading goes block by block, and says what to do when one differs", async () => {
  const code = ["06099", "48638", "34905", "76571", "89282", "23282"];
  const step = await renderComponent("CallReading", { code, onclose: nothing }, { place: 1 });
  assert.match(texts(step), /Bloc 2 sur 6 48638 4 8 6 3 8/);
  assert.doesNotMatch(step, /34905|06099/, "one block at a time");
  const other = texts(await renderComponent("CallReading", { code, onclose: nothing }, { place: 1, differs: true }));
  assert.match(other, /Le bloc 2 est différent\..*ne dites rien de confidentiel et quittez l'appel/);
  const done = await renderComponent("CallReading", { code, onclose: nothing }, { place: 6 });
  assert.match(texts(done), /Les 6 blocs sont les mêmes au moment de cette lecture\. rcord n'en garde aucune trace/);
  assert.match(texts(done), /Un même code ne montre pas une personne en trop : comptez maintenant les personnes .* et comparez leurs empreintes/);
  assert.doesNotMatch(done, /call-reading-same/);
  assert.doesNotMatch(texts(done), /vérifié/i);
});

test("the question names the room and what the server could hear, and offers to stay out first", async () => {
  app.update((state) => ({
    ...state,
    channels: [{ id: "70", guild_id: "7", name: "Atelier", kind: "voice" }] as never,
    dms: [{ id: "90", is_group: false, recipients: [person("2", "Bob")] }] as never,
  }));
  const room = texts(await renderComponent("UnsealedDialog", { roomId: "70", settle: nothing }));
  assert.match(room, /Cet appel n'est plus annoncé chiffré Atelier .* les appels de ce salon chiffrés/);
  assert.match(room, /le serveur peut entendre votre voix et voir votre écran ou votre caméra/);
  assert.match(room, /Entrer sans chiffrement Ne pas entrer/);
  assert.match(texts(await renderComponent("UnsealedDialog", { roomId: "90", settle: nothing })), /les appels de cette conversation chiffrés/);
  assert.match(texts(await renderComponent("UnsealedDialog", { roomId: "99", settle: nothing })), /annoncé chiffré Ce vocal/, "a room that is not on screen any more");
  app.update((state) => ({ ...state, channels: [{ id: "70", guild_id: "7", name: "Atelier", kind: "voice", voice_encrypted: true }] as never }));
  const begun = texts(await renderComponent("UnsealedDialog", { roomId: "70", settle: nothing }));
  assert.match(begun, /Cet appel n'est pas annoncé chiffré Atelier .*Un appel garde l'état qu'il avait à son début/);
  assert.doesNotMatch(begun, /a déjà vu|ne posera plus la question/, "only the setting was seen encrypted");
});
