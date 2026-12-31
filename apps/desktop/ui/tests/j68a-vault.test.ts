import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { hookModules } from "./support/modules.ts";
import { Coffer, Cut, Disk, HOME, Instance, Power, WORK } from "./support/vaultRig.ts";
import type { Granted, Seat } from "./support/vaultRig.ts";

hookModules();
const { RECORD_KEY, SessionVault, readHeld } = await import("../src/lib/sessionVault.ts");
type Vault = InstanceType<typeof SessionVault>;

const SEATS: Seat[] = [
  { server: HOME, id: "1" },
  { server: HOME, id: "2" },
  { server: HOME, id: "3" },
  { server: WORK, id: "1" },
  { server: WORK, id: "4" },
];
const EXPIRED = SEATS[2];
const ACTIVE = SEATS[0];
const LIVING = SEATS.filter((seat) => seat !== EXPIRED);
const nameOf = ({ server, id }: Seat): string => `${server} ${id}`;

type World = { disk: Disk; coffer: Coffer; server: Instance };

function saved(seats: readonly Seat[], tokens: Map<Seat, string>): string {
  return JSON.stringify(
    seats.map(({ server, id }, index) => ({
      server,
      id,
      username: `compte${index}`,
      display_name: null,
      avatar_url: null,
      refresh: tokens.get(seats[index]) ?? null,
      saved_at: index,
    })),
  );
}

function world(): World {
  const [disk, coffer, server] = [new Disk(), new Coffer(), new Instance()];
  const tokens = new Map(SEATS.map((seat) => [seat, server.signIn(seat)] as const));
  server.expire(tokens.get(EXPIRED) ?? "");
  const stale = tokens.get(ACTIVE) ?? "";
  const granted = server.present(ACTIVE, stale) as Granted;
  disk.entries.set("rcord.baseUrl", ACTIVE.server);
  disk.entries.set("rcord.activeAccount", ACTIVE.id);
  disk.entries.set("rcord.token", "access");
  disk.entries.set("rcord.refresh", granted.refresh_token);
  disk.entries.set("rcord.accounts", saved(SEATS, tokens));
  return { disk, coffer, server };
}

function launch({ disk, coffer }: World, power = new Power(), tell: () => void = () => undefined): Vault {
  return new SessionVault(coffer.bridge(power), disk.shelf(power), tell);
}

function renew(vault: Vault, { server }: World, seat: Seat, power?: Power): Promise<Granted | "refused" | "unavailable"> {
  return vault.renew<Granted>(seat.server, seat.id, null, async (token) => {
    power?.check("present");
    const answer = server.present(seat, token);
    power?.use("present");
    return answer;
  });
}

async function everyoneIsStillSignedIn(place: World, context: string, lost: readonly Seat[] = []): Promise<void> {
  const vault = launch(place);
  await vault.ready();
  for (const seat of LIVING) {
    for (let round = 0; round < 2; round += 1) {
      const answer = await renew(vault, place, seat);
      assert.equal(typeof answer === "string", lost.includes(seat), `${context}: ${nameOf(seat)} ${round}`);
    }
  }
  assert.equal(await renew(vault, place, EXPIRED), "refused", context);
  assert.deepEqual(place.server.thefts, lost.map(nameOf), context);
}

function tokensOnThePage({ disk }: World): string[] {
  return [...disk.entries.values()].flatMap((value) => value.match(/\b[0-9a-f]{64}\b/g) ?? []);
}

test("the first start moves the five sessions of two servers, then leaves no session in the page", async () => {
  const place = world();
  const vault = launch(place);
  assert.equal(get(vault.place), "opening");
  await vault.ready();
  assert.equal(get(vault.place), "vault");
  assert.deepEqual([...place.coffer.entries.keys()].sort(), SEATS.map(nameOf).sort());
  assert.deepEqual(tokensOnThePage(place), []);
  assert.equal(place.disk.entries.get("rcord.token"), "access");
  assert.equal(JSON.parse(place.disk.entries.get("rcord.accounts") ?? "[]").length, 5);
  await everyoneIsStillSignedIn(place, "whole move");
  assert.deepEqual(tokensOnThePage(place), []);
});

test("the steps of the move follow one another in the order that loses nothing", async () => {
  const place = world();
  const power = new Power();
  await launch(place, power).ready();
  assert.deepEqual(power.trace.slice(0, 5), ["adopt", "read", `note ${RECORD_KEY}`, "note rcord.accounts", "wipe rcord.refresh"]);
  assert.deepEqual(power.trace.slice(5, 9), ["adopt", "read", `note ${RECORD_KEY}`, "note rcord.accounts"]);
});

async function cutAfter(steps: number, refreshed: boolean): Promise<{ place: World; power: Power }> {
  const place = world();
  const power = new Power();
  power.left = steps;
  const vault = launch(place, power);
  const flight = refreshed ? renew(vault, place, ACTIVE, power).catch(() => "cut") : Promise.resolve("none");
  await vault.ready().catch((failure: unknown) => assert.ok(failure instanceof Cut));
  await flight;
  return { place, power };
}

const whole = await cutAfter(Number.POSITIVE_INFINITY, false);
for (let steps = 0; steps <= whole.power.spent; steps += 1) {
  test(`a brutal stop after step ${steps} of the move (${whole.power.trace[steps - 1] ?? "before it starts"}) signs nobody out`, async () => {
    const { place } = await cutAfter(steps, false);
    await everyoneIsStillSignedIn(place, `cut ${steps}`);
  });

  test(`an older rcord used after a stop at step ${steps}, then this one again, signs nobody out`, async () => {
    const { place } = await cutAfter(steps, false);
    const old = place.disk.entries.get("rcord.refresh");
    if (old !== undefined) {
      const granted = place.server.present(ACTIVE, old) as Granted;
      place.disk.entries.set("rcord.refresh", granted.refresh_token);
    }
    await everyoneIsStillSignedIn(place, `older after ${steps}`);
  });

  test(`a stop after step ${steps} that also loses the last writes of the page signs nobody out`, async () => {
    const { place } = await cutAfter(steps, false);
    for (const earlier of place.disk.history) {
      const [disk, coffer] = [new Disk(), new Coffer()];
      disk.entries = new Map(earlier);
      place.coffer.entries.forEach((copy, name) => coffer.entries.set(name, copy));
      const again = world();
      const twin: World = { disk, coffer, server: again.server };
      await everyoneIsStillSignedIn(twin, `rollback after ${steps}`);
    }
  });
}

const refreshed = await cutAfter(Number.POSITIVE_INFINITY, true);
for (let steps = 0; steps <= refreshed.power.spent; steps += 1) {
  const step = refreshed.power.trace[steps - 1] ?? "before it starts";
  test(`a brutal stop after step ${steps} (${step}) while a renewal falls during the move keeps every session it can`, async () => {
    const { place } = await cutAfter(steps, true);
    await everyoneIsStillSignedIn(place, `cut ${steps}`, step === "present" ? [ACTIVE] : []);
  });
}

test("the only cut that asks to sign in again falls between the answer of the server and the first note, as it did with the page", () => {
  const { trace } = refreshed.power;
  const answered = trace.indexOf("present");
  assert.equal(trace.filter((step) => step === "present").length, 1);
  assert.deepEqual(trace.slice(answered + 1, answered + 3), [`note ${RECORD_KEY}`, "store"]);
});

test("a vault that already moved on is never set back by an older page", async () => {
  const place = world();
  const before = new Map(place.disk.entries);
  const vault = launch(place);
  assert.notEqual(typeof (await renew(vault, place, ACTIVE)), "string");
  place.disk.entries = before;
  await everyoneIsStillSignedIn(place, "page set back");
});

test("both copies are tried before anyone is signed out", async () => {
  const place = world();
  const vault = launch(place);
  await renew(vault, place, ACTIVE);
  const inside = place.coffer.entries.get(nameOf(ACTIVE)) ?? { turn: 0, token: "" };
  place.server.expire(inside.token);
  const other = place.server.signIn(ACTIVE);
  place.disk.entries.set("rcord.refresh", other);
  const next = launch(place);
  await next.ready();
  assert.equal(place.coffer.entries.get(nameOf(ACTIVE))?.token, inside.token);
  assert.equal(place.disk.entries.get("rcord.refresh"), other);
  place.server.presented.length = 0;
  assert.notEqual(typeof (await renew(next, place, ACTIVE)), "string");
  assert.deepEqual(place.server.presented, [inside.token, other]);
  assert.equal(place.disk.entries.get("rcord.refresh"), undefined);
});

test("a renewed session reaches the vault before it is used", async () => {
  const place = world();
  const vault = launch(place);
  const answer = (await renew(vault, place, ACTIVE)) as Granted;
  assert.equal(place.coffer.entries.get(nameOf(ACTIVE))?.token, answer.refresh_token);
});

test("a vault that refuses a renewal keeps the session elsewhere, says so once and takes it back later", async () => {
  const place = world();
  let told = 0;
  const vault = launch(place, new Power(), () => {
    told += 1;
  });
  await vault.ready();
  place.coffer.full = true;
  for (let round = 0; round < 3; round += 1) {
    assert.notEqual(typeof (await renew(vault, place, ACTIVE)), "string");
  }
  assert.equal(told, 1);
  assert.equal(get(vault.place), "mixed");
  const restarted = launch(place);
  assert.notEqual(typeof (await renew(restarted, place, ACTIVE)), "string");
  place.coffer.full = false;
  await everyoneIsStillSignedIn(place, "vault full then free");
  assert.deepEqual(tokensOnThePage(place), []);
  assert.deepEqual(place.server.thefts, []);
});

test("without a vault everything stays where it was", async () => {
  const place = world();
  place.coffer.absent = true;
  const before = new Map(place.disk.entries);
  const vault = launch(place);
  await vault.ready();
  assert.equal(get(vault.place), "page");
  assert.equal(vault.holds(ACTIVE.server, ACTIVE.id), false);
  assert.deepEqual(place.disk.entries, before);
  const answer = (await renew(vault, place, ACTIVE)) as Granted;
  assert.equal(place.disk.entries.has(RECORD_KEY), false);
  place.disk.entries.set("rcord.refresh", answer.refresh_token);
  assert.notEqual(typeof (await renew(vault, place, ACTIVE)), "string");
  assert.equal(place.coffer.entries.size, 0);
  assert.deepEqual(place.server.thefts, []);
});

test("a vault that comes and goes never brings back a session already renewed elsewhere", async () => {
  const place = world();
  await launch(place).ready();
  const first = launch(place);
  await renew(first, place, ACTIVE);
  place.coffer.full = true;
  await renew(first, place, ACTIVE);
  place.coffer.full = false;
  place.coffer.absent = true;
  const without = launch(place);
  assert.notEqual(typeof (await renew(without, place, ACTIVE)), "string");
  assert.notEqual(typeof (await renew(without, place, ACTIVE)), "string");
  place.coffer.absent = false;
  await everyoneIsStillSignedIn(place, "vault back");
});

test("a vault that stops answering never makes an old copy count", async () => {
  const place = world();
  const vault = launch(place);
  await renew(vault, place, ACTIVE);
  place.coffer.mute = true;
  await assert.rejects(renew(vault, place, ACTIVE), { name: "VaultUnreadable" });
  place.coffer.mute = false;
  await everyoneIsStillSignedIn(place, "vault answers again");
});

test("a server address the vault cannot name keeps its session in the page", async () => {
  const seat = { server: "https://chat.example.org/Rcord", id: "9" };
  const place = world();
  place.disk.entries.set("rcord.baseUrl", seat.server);
  place.disk.entries.set("rcord.activeAccount", seat.id);
  place.disk.entries.set("rcord.refresh", place.server.signIn(seat));
  const vault = launch(place);
  await vault.ready();
  assert.equal(get(vault.place), "mixed");
  for (let round = 0; round < 3; round += 1) {
    assert.notEqual(typeof (await renew(vault, place, seat)), "string");
  }
  await vault.release(seat.server, seat.id);
  assert.equal(await renew(vault, place, seat), "refused");
  assert.equal(readHeld(place.disk.entries.get(RECORD_KEY) ?? null).owed.length, 0);
});

test("signing out takes the session out of the vault, even when it has to wait for the next start", async () => {
  const place = world();
  const vault = launch(place);
  await vault.ready();
  await vault.release(ACTIVE.server, ACTIVE.id);
  assert.equal(place.coffer.entries.has(nameOf(ACTIVE)), false);
  assert.equal(place.coffer.entries.size, 4);
  place.coffer.mute = true;
  await vault.release(SEATS[3].server, SEATS[3].id);
  assert.equal(place.coffer.entries.has(nameOf(SEATS[3])), true);
  place.coffer.mute = false;
  await launch(place).ready();
  assert.equal(place.coffer.entries.has(nameOf(SEATS[3])), false);
  assert.equal(place.coffer.entries.size, 3);
});

test("a renewal that ends after the sign-out never brings the session back", async () => {
  const place = world();
  const vault = launch(place);
  await vault.ready();
  let answer: (granted: Granted) => void = () => undefined;
  const flight = vault.renew<Granted>(
    ACTIVE.server,
    ACTIVE.id,
    null,
    () =>
      new Promise((resolve) => {
        answer = resolve;
      }),
  );
  await new Promise((resolve) => setTimeout(resolve, 5));
  await vault.release(ACTIVE.server, ACTIVE.id);
  answer({ token: "late", refresh_token: "a".repeat(64), user: { id: ACTIVE.id } });
  await flight;
  assert.equal(place.coffer.entries.has(nameOf(ACTIVE)), false);
  assert.deepEqual(tokensOnThePage(place), []);
});

test("signing in again right after signing out keeps the new session", async () => {
  const place = world();
  const vault = launch(place);
  await vault.ready();
  const leaving = vault.release(ACTIVE.server, ACTIVE.id);
  const fresh = place.server.signIn(ACTIVE);
  await vault.arrive(ACTIVE.server, ACTIVE.id, fresh);
  await leaving;
  assert.equal(place.coffer.entries.get(nameOf(ACTIVE))?.token, fresh);
  await launch(place).ready();
  assert.equal(place.coffer.entries.get(nameOf(ACTIVE))?.token, fresh);
});

test("an account that left the list without its entry is cleaned at the next start", async () => {
  const place = world();
  await launch(place).ready();
  place.disk.entries.set("rcord.accounts", saved(SEATS.slice(0, 2), new Map()));
  await launch(place).ready();
  assert.deepEqual([...place.coffer.entries.keys()].sort(), SEATS.slice(0, 2).map(nameOf).sort());
  place.disk.entries.delete("rcord.token");
  place.disk.entries.delete("rcord.accounts");
  await launch(place).ready();
  assert.equal(place.coffer.entries.size, 0);
  assert.equal(place.disk.entries.has(RECORD_KEY), false);
});

test("a server out of reach leaves the copies untouched", async () => {
  const place = world();
  const vault = launch(place);
  place.server.down = true;
  assert.equal(await renew(vault, place, ACTIVE), "unavailable");
  place.server.down = false;
  await everyoneIsStillSignedIn(place, "back in reach");
});

const QUICK = { answer: 25, gap: 0, patience: 80, lost: 5_000 };
const pause = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

function quick({ disk, coffer }: World, tell: (trouble: string) => void = () => undefined, times = QUICK): Vault {
  return new SessionVault(coffer.bridge(new Power()), disk.shelf(new Power()), tell, times);
}

async function moved(): Promise<World> {
  const place = world();
  const vault = launch(place);
  for (const seat of LIVING) {
    assert.notEqual(typeof (await renew(vault, place, seat)), "string");
  }
  place.server.presented.length = 0;
  return place;
}

const SILENCES: [string, (coffer: Coffer, on: boolean) => void][] = [
  ["never answers", (coffer, on) => (on ? (coffer.hung = true) : coffer.wake())],
  ["says it is ready then fails at every call", (coffer, on) => (coffer.mute = on)],
  ["says it is not there and fails", (coffer, on) => (coffer.mute = coffer.absent = on)],
];

for (const [name, silence] of SILENCES) {
  test(`a vault that ${name} at the start signs nobody out, erases nothing and is asked again without a new start`, async () => {
    const place = await moved();
    silence(place.coffer, true);
    const told: string[] = [];
    const vault = quick(place, (trouble) => told.push(trouble));
    for (let round = 0; round < 2; round += 1) {
      for (const seat of LIVING) {
        await assert.rejects(renew(vault, place, seat), { name: "VaultUnreadable" });
        await vault.release(seat.server, seat.id, false);
      }
    }
    assert.equal(get(vault.place), "silent");
    assert.match(vault.issue?.message ?? "", /rien n'a été effacé/);
    assert.deepEqual(told, ["silent"]);
    assert.deepEqual(place.server.presented, []);
    assert.deepEqual(readHeld(place.disk.entries.get(RECORD_KEY) ?? null).owed, []);
    assert.equal(place.coffer.entries.size, 5);
    silence(place.coffer, false);
    await pause(1);
    for (const seat of LIVING) {
      assert.notEqual(typeof (await renew(vault, place, seat)), "string", nameOf(seat));
    }
    assert.equal(get(vault.place), "vault");
    assert.equal(vault.issue, null);
    await everyoneIsStillSignedIn(place, name);
  });
}

test("five accounts in front of a silent vault wait once, not once each", async () => {
  const place = world();
  const slow = { ...QUICK, answer: 700 };
  const vault = quick(place, undefined, slow);
  place.coffer.hung = true;
  await vault.ready();
  assert.equal(place.coffer.calls, 1);
  const started = performance.now();
  for (const seat of SEATS) {
    await renew(vault, place, seat).catch(() => undefined);
  }
  assert.ok(performance.now() - started < slow.answer);
  assert.equal(place.coffer.calls, 1);
});

test("a vault that stops in the middle of the move leaves every copy in place", async () => {
  const place = world();
  const bridge = place.coffer.bridge(new Power());
  const adopt = bridge.adopt;
  let adopted = 0;
  bridge.adopt = (...input) => {
    adopted += 1;
    place.coffer.hung = adopted > 2;
    return adopt(...input);
  };
  const vault = new SessionVault(bridge, place.disk.shelf(new Power()), () => undefined, QUICK);
  await vault.ready();
  assert.equal(adopted, 3);
  assert.equal(get(vault.place), "silent");
  bridge.adopt = adopt;
  place.coffer.wake();
  await pause(1);
  await vault.ready();
  assert.equal(get(vault.place), "vault");
  assert.deepEqual(tokensOnThePage(place), []);
  await everyoneIsStillSignedIn(place, "move resumed");
});

test("a vault that fails once at a reading only delays the renewal", async () => {
  const place = await moved();
  const vault = quick(place);
  await vault.ready();
  place.coffer.mute = true;
  await assert.rejects(renew(vault, place, ACTIVE), { name: "VaultUnreadable" });
  place.coffer.mute = false;
  assert.notEqual(typeof (await renew(vault, place, ACTIVE)), "string");
  assert.equal(get(vault.place), "vault");
});

test("a session renewed in this run goes on without the vault, which takes it back later", async () => {
  const place = await moved();
  const vault = quick(place);
  let latest = ((await renew(vault, place, ACTIVE)) as Granted).refresh_token;
  const again = (): Promise<Granted | "refused" | "unavailable"> =>
    vault.renew<Granted>(ACTIVE.server, ACTIVE.id, latest, async (token) => place.server.present(ACTIVE, token));
  place.coffer.hung = true;
  for (let round = 0; round < 3; round += 1) {
    latest = ((await again()) as Granted).refresh_token;
  }
  assert.equal(vault.holds(ACTIVE.server, ACTIVE.id), true);
  assert.ok(tokensOnThePage(place).includes(latest));
  place.coffer.wake();
  await pause(1);
  await vault.ready();
  assert.deepEqual(tokensOnThePage(place), []);
  assert.equal(place.coffer.entries.get(nameOf(ACTIVE))?.token, latest);
  await everyoneIsStillSignedIn(place, "taken back");
});

test("a write that ends after its delay never covers the session renewed since", async () => {
  const place = await moved();
  const vault = quick(place, undefined, { ...QUICK, lost: 0 });
  const first = (await renew(vault, place, ACTIVE)) as Granted;
  place.coffer.hung = true;
  const second = (await vault.renew<Granted>(ACTIVE.server, ACTIVE.id, first.refresh_token, async (token) =>
    place.server.present(ACTIVE, token),
  )) as Granted;
  const third = (await vault.renew<Granted>(ACTIVE.server, ACTIVE.id, second.refresh_token, async (token) =>
    place.server.present(ACTIVE, token),
  )) as Granted;
  place.coffer.wake();
  await pause(1);
  place.server.presented.length = 0;
  await everyoneIsStillSignedIn(place, "late write");
  assert.equal(place.server.presented[0], third.refresh_token);
});

test("an old copy that came back to the page waits for a silent vault before it is presented", async () => {
  const place = world();
  const before = new Map(place.disk.entries);
  await renew(launch(place), place, ACTIVE);
  place.disk.entries = before;
  place.coffer.hung = true;
  place.server.presented.length = 0;
  const vault = quick(place);
  await assert.rejects(renew(vault, place, ACTIVE), { name: "VaultUnreadable" });
  assert.deepEqual(place.server.presented, []);
  place.coffer.wake();
  await pause(1);
  assert.notEqual(typeof (await renew(vault, place, ACTIVE)), "string");
  await everyoneIsStillSignedIn(place, "old copy kept waiting");
});

test("a session never moved is used from the page once a silent vault has had its time", async () => {
  const place = world();
  place.coffer.hung = true;
  const vault = quick(place);
  await assert.rejects(renew(vault, place, ACTIVE), { name: "VaultUnreadable" });
  assert.equal(get(vault.place), "page");
  await pause(QUICK.patience + 5);
  assert.notEqual(typeof (await renew(vault, place, ACTIVE)), "string");
  assert.deepEqual(place.server.thefts, []);
});

test("a copy already used in this run is never presented again", async () => {
  const place = await moved();
  const vault = quick(place);
  const first = (await renew(vault, place, ACTIVE)) as Granted;
  const stale = first.refresh_token;
  assert.notEqual(typeof (await renew(vault, place, ACTIVE)), "string");
  const answer = await vault.renew<Granted>(ACTIVE.server, ACTIVE.id, stale, async (token) => place.server.present(ACTIVE, token));
  assert.notEqual(typeof answer, "string");
  assert.deepEqual(place.server.thefts, []);
});

test("only a decision erases an entry: a doubt keeps it, a refusal of the server or the person removes it", async () => {
  const place = await moved();
  const vault = quick(place);
  await vault.release(ACTIVE.server, ACTIVE.id, false);
  assert.equal(place.coffer.entries.size, 5);
  assert.equal(await renew(vault, place, EXPIRED), "refused");
  await vault.release(EXPIRED.server, EXPIRED.id, false);
  assert.equal(place.coffer.entries.has(nameOf(EXPIRED)), false);
  await vault.release(ACTIVE.server, ACTIVE.id);
  assert.deepEqual([...place.coffer.entries.keys()].sort(), [SEATS[1], SEATS[3], SEATS[4]].map(nameOf).sort());
});

test("a list of accounts that cannot be read erases nothing", async () => {
  for (const damaged of ["{", "{}", '[{"server":"x"}]']) {
    const place = await moved();
    place.disk.entries.set("rcord.accounts", damaged);
    await quick(place).ready();
    assert.equal(place.coffer.entries.size, 5, damaged);
  }
});

test("signing out in front of a silent vault erases the entry when it answers, even if the note of the move was lost", async () => {
  for (const noted of [true, false]) {
    const place = await moved();
    if (!noted) {
      place.disk.entries.delete(RECORD_KEY);
    }
    place.coffer.hung = true;
    const vault = quick(place);
    await vault.release(ACTIVE.server, ACTIVE.id);
    assert.equal(place.coffer.entries.size, 5);
    place.coffer.wake();
    await pause(1);
    await quick(place).ready();
    assert.equal(place.coffer.entries.has(nameOf(ACTIVE)), false);
    assert.equal(place.coffer.entries.has(`${WORK} ${ACTIVE.id}`), true);
  }
});

test("signing in again in front of a silent vault keeps the new session and never the old one", async () => {
  const place = await moved();
  place.coffer.hung = true;
  const vault = quick(place);
  await vault.release(ACTIVE.server, ACTIVE.id);
  const fresh = place.server.signIn(ACTIVE);
  await vault.arrive(ACTIVE.server, ACTIVE.id, fresh);
  place.coffer.wake();
  await pause(1);
  await vault.ready();
  assert.equal(place.coffer.entries.get(nameOf(ACTIVE))?.token, fresh);
  await everyoneIsStillSignedIn(place, "signed in again");
});

test("an entry ahead of the clock of this computer is replaced, not kept", async () => {
  const place = await moved();
  const inside = place.coffer.entries.get(nameOf(ACTIVE)) ?? { turn: 0, token: "" };
  place.coffer.entries.set(nameOf(ACTIVE), { ...inside, turn: Date.now() + 86_400_000 });
  const vault = quick(place);
  const answer = (await renew(vault, place, ACTIVE)) as Granted;
  assert.equal(place.coffer.entries.get(nameOf(ACTIVE))?.token, answer.refresh_token);
  assert.equal(get(vault.place), "vault");
});

test("a vault that starts to refuse every reading leaves the copy of the page in use", async () => {
  const place = await moved();
  const bridge = place.coffer.bridge(new Power());
  bridge.read = bridge.store = () => Promise.reject("refused");
  const vault = new SessionVault(bridge, place.disk.shelf(new Power()), () => undefined, QUICK);
  await vault.arrive(ACTIVE.server, ACTIVE.id, place.server.signIn(ACTIVE));
  await assert.rejects(renew(vault, place, ACTIVE), { name: "VaultUnreadable" });
  await pause(QUICK.patience + 5);
  assert.notEqual(typeof (await renew(vault, place, ACTIVE)), "string");
  assert.deepEqual(place.server.thefts, []);
});

test("the first renewal after a silence goes to the vault, without waiting for the next look at it", async () => {
  const place = await moved();
  place.coffer.hung = true;
  const vault = quick(place, undefined, { ...QUICK, gap: 60_000 });
  await assert.rejects(renew(vault, place, ACTIVE), { name: "VaultUnreadable" });
  place.coffer.wake();
  await pause(1);
  const answer = (await renew(vault, place, ACTIVE)) as Granted;
  assert.deepEqual(tokensOnThePage(place), []);
  assert.equal(place.coffer.entries.get(nameOf(ACTIVE))?.token, answer.refresh_token);
  assert.equal(get(vault.place), "vault");
});

test("a refusal obtained without the vault is a doubt: nothing is erased, noted to erase or presented again", async () => {
  const place = world();
  const before = new Map(place.disk.entries);
  await renew(launch(place), place, ACTIVE);
  place.disk.entries = before;
  place.coffer.hung = true;
  const vault = quick(place);
  await assert.rejects(renew(vault, place, ACTIVE), { name: "VaultUnreadable" });
  await pause(QUICK.patience + 5);
  place.server.presented.length = 0;
  for (let round = 0; round < 3; round += 1) {
    await assert.rejects(renew(vault, place, ACTIVE), { name: "VaultUnreadable" });
    await vault.release(ACTIVE.server, ACTIVE.id, false);
  }
  assert.equal(place.server.presented.length, 1);
  assert.deepEqual(readHeld(place.disk.entries.get(RECORD_KEY) ?? null).owed, []);
  assert.equal(place.coffer.entries.has(nameOf(ACTIVE)), true);
  place.coffer.wake();
  await pause(1);
  assert.equal(await renew(vault, place, ACTIVE), "refused");
  await vault.release(ACTIVE.server, ACTIVE.id, false);
  assert.equal(place.coffer.entries.has(nameOf(ACTIVE)), false);
});

test("an old copy of an account noted as moved never replaces a silent vault, however long it lasts", async () => {
  const place = await moved();
  const inside = place.coffer.entries.get(nameOf(ACTIVE));
  await renew(launch(place), place, ACTIVE);
  place.disk.entries.set("rcord.refresh", inside?.token ?? "");
  place.server.presented.length = 0;
  place.coffer.hung = true;
  const vault = quick(place);
  for (let round = 0; round < 3; round += 1) {
    await assert.rejects(renew(vault, place, ACTIVE), { name: "VaultUnreadable" });
    await pause(QUICK.patience + 5);
  }
  assert.deepEqual(place.server.presented, []);
  place.coffer.wake();
  await pause(1);
  assert.notEqual(typeof (await renew(vault, place, ACTIVE)), "string");
  await everyoneIsStillSignedIn(place, "old copy never presented");
});

function closedNow({ disk, coffer, server }: World): World {
  const later: World = { disk: new Disk(), coffer: new Coffer(), server };
  later.disk.entries = new Map(disk.entries);
  coffer.entries.forEach((copy, name) => later.coffer.entries.set(name, copy));
  return later;
}

test("a window closed while the vault holds back a renewal finds its session again", async () => {
  for (const open of [true, false]) {
    const place = await moved();
    const vault = quick(place, undefined, { ...QUICK, answer: 200 });
    const first = (await renew(vault, place, ACTIVE)) as Granted;
    place.coffer.hung = true;
    if (!open) {
      await vault.renew<Granted>(ACTIVE.server, ACTIVE.id, null, async () => "unavailable").catch(() => undefined);
    }
    let answered: Granted | null = null;
    const flight = vault.renew<Granted>(ACTIVE.server, ACTIVE.id, first.refresh_token, async (token) => {
      answered = place.server.present(ACTIVE, token) as Granted;
      return answered;
    });
    await pause(5);
    assert.ok(tokensOnThePage(place).includes((answered as Granted | null)?.refresh_token ?? "nothing"), `open ${open}`);
    const later = closedNow(place);
    await flight;
    place.coffer.wake();
    await everyoneIsStillSignedIn(later, `closed, open ${open}`);
    assert.deepEqual(tokensOnThePage(later), []);
  }
});

test("a session that never reached the vault finds its renewal in the page, whatever the page does next", async () => {
  const cases = [ACTIVE, SEATS[1]].flatMap((seat) => [true, false].map((waiting) => ({ seat, waiting })));
  for (const { seat, waiting } of cases) {
    const place = world();
    place.coffer.hung = true;
    const vault = quick(place, undefined, { ...QUICK, answer: 200 });
    const saved = JSON.parse(place.disk.entries.get("rcord.accounts") ?? "[]") as { refresh: string }[];
    const old = seat === ACTIVE ? place.disk.entries.get("rcord.refresh") : saved[1].refresh;
    const flight = vault.renew<Granted>(seat.server, seat.id, old ?? null, async (token) => place.server.present(seat, token));
    await (waiting ? pause(5) : flight);
    const later = closedNow(place);
    assert.equal(later.disk.entries.has(RECORD_KEY), false);
    await everyoneIsStillSignedIn(later, `never moved ${nameOf(seat)}, still waiting ${waiting}`);
    place.coffer.wake();
    await flight;
  }
});

async function oneAnswer(coffer: Coffer): Promise<void> {
  const { calls } = coffer;
  coffer.wake();
  coffer.hung = true;
  for (let wait = 0; wait < 4 && coffer.calls === calls; wait += 1) {
    await pause(1);
  }
}

test("a renewal that falls while the vault takes an older copy never loses the newer one, wherever the window closes", async () => {
  const cases = [true, false].flatMap((known) => [1, 2, 3].flatMap((before) => [0, 1, 2, 3, null].map((after) => ({ known, before, after }))));
  for (const { known, before, after } of cases) {
    const place = known ? await moved() : world();
    const times = { ...QUICK, answer: 1_000 };
    let latest = place.disk.entries.get("rcord.refresh") ?? "";
    if (known) {
      place.coffer.full = true;
      latest = ((await renew(quick(place, undefined, times), place, ACTIVE)) as Granted).refresh_token;
      place.coffer.full = false;
    }
    place.coffer.hung = true;
    const vault = quick(place, undefined, times);
    const opening = vault.ready();
    await pause(1);
    for (let answer = 1; answer < before; answer += 1) {
      await oneAnswer(place.coffer);
    }
    const flight = vault.renew<Granted>(ACTIVE.server, ACTIVE.id, latest, async (token) => place.server.present(ACTIVE, token));
    await pause(1);
    for (let answer = 0; answer < (after ?? 0); answer += 1) {
      await oneAnswer(place.coffer);
    }
    const early = closedNow(place);
    place.coffer.wake();
    await Promise.all([opening, flight]);
    const later = after === null ? place : early;
    await everyoneIsStillSignedIn(later, `known ${known}, renewed after ${before}, closed after ${after}`);
    assert.deepEqual(tokensOnThePage(later), []);
  }
});
