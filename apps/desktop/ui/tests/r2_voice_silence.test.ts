import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { get } from "svelte/store";
import { connections, decide, enter, hold, link, openVoiceRig, server, turns } from "./support/voiceRig.ts";

const HERE = "20";
const { store, session, shared } = await openVoiceRig();
const { app } = store;

async function polls(count: number): Promise<void> {
  for (let poll = 0; poll < count; poll += 1) {
    mock.timers.tick(2_000);
    await turns(3);
  }
}

test("un micro ne reste pas ouvert quand ni le serveur ni personne ne répond, et le retour se fait seul", async () => {
  const outcomes: Record<string, boolean> = {};
  for (const [status, gateway] of [["connected", false], ["failed", true], ["failed", false]] as const) {
    Object.assign(link, { status, gateway });
    await enter(store, HERE);
    const seated = connections.at(-1);
    await polls(session.UNHEARD_POLLS);
    assert.equal(seated?.closed, false, `${status}, ${gateway}: too early`);
    await polls(6);
    outcomes[`${status}, ${gateway}`] = seated?.closed === true;
    assert.equal(get(app).voice.suspended === true, seated?.closed === true);
    if (seated?.closed === true) {
      assert.equal(get(app).voice.channelId, HERE);
      Object.assign(link, { status: "connected", gateway: true });
      await polls(20);
      assert.equal(get(app).voice.connected, true);
      assert.equal(connections.at(-1)?.closed, false);
    }
    shared.disconnectVoice();
    await turns();
  }
  assert.deepEqual(outcomes, { "connected, false": false, "failed, true": false, "failed, false": true });
});

test("un salon refusé laisse au salon où l'on est sa reprise automatique, et son message part à l'entrée suivante", async () => {
  await enter(store, HERE);
  const seated = connections.at(-1);
  server.closes = "30";
  await enter(store, "30");
  assert.equal(get(app).voice.channelId, HERE);
  assert.equal(connections.at(-1), seated);
  assert.notEqual(get(app).error, null);
  seated?.fail(new Error("the relay went away"));
  await turns();
  assert.notEqual(connections.at(-1), seated, "the relay is asked again");
  assert.equal(connections.at(-1)?.closed, false);
  server.closes = null;
  await enter(store, "30");
  assert.equal(get(app).voice.channelId, "30");
  assert.equal(get(app).error, null);
  shared.disconnectVoice();
  await turns();
});

test("raccrocher pendant que le vocal s'ouvre n'affiche aucune erreur", async () => {
  for (const step of ["seat", "joining"] as const) {
    const point = hold(step);
    const entered = enter(store, HERE);
    await point.reached;
    shared.disconnectVoice();
    server.closes = HERE;
    decide(null);
    point.release();
    await entered;
    await turns();
    assert.equal(get(app).error, null, step);
    assert.equal(get(app).voice.connected, false, step);
    server.closes = null;
  }
});

test("un module réparé plusieurs fois à plus d'une minute d'écart ne fait jamais quitter l'appel", async (context) => {
  let now = 1_000_000;
  context.mock.method(Date, "now", () => now);
  link.status = "connecting";
  context.after(() => (link.status = "connected"));
  await enter(store, HERE);
  for (let loss = 0; loss < 6; loss += 1) {
    now += 61_000;
    connections.at(-1)?.fail(new Error("the worker stopped"));
    await turns();
    assert.equal(get(app).voice.connected, true, String(loss));
  }
  for (let loss = 0; loss < 4; loss += 1) {
    connections.at(-1)?.fail(new Error("the worker stopped"));
    await turns();
  }
  assert.equal(get(app).voice.connected, false, "losses that follow each other still end the call");
  shared.disconnectVoice();
  await turns();
});
