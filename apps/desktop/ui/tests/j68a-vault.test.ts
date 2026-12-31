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

test("the only cut that asks to sign in again falls between the answer of the server and the vault, as it did with the page", () => {
  assert.equal(refreshed.power.trace.filter((step) => step === "present").length, 1);
  assert.equal(refreshed.power.trace.at(refreshed.power.trace.indexOf("present") + 1), "store");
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
  assert.equal(vault.holds, false);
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
