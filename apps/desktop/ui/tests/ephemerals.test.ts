import assert from "node:assert/strict";
import { test } from "node:test";
import {
  EPHEMERALS_PER_CONVERSATION,
  EPHEMERALS_TOTAL,
  dropEphemeral,
  dropEphemeralConversation,
  dropEphemeralScope,
  emptyEphemerals,
  ephemeralCount,
  isEphemeral,
  keepEphemeral,
  keptEphemerals,
  patchEphemeral,
  shownEphemerals,
  weaveEphemerals,
  withoutEphemerals,
} from "../src/lib/ephemerals.ts";
import type { EphemeralBook } from "../src/lib/ephemerals.ts";

type Note = { id: string; text: string; app?: { ephemeral?: boolean } };

const CHANNEL = "500";
const OTHER = "501";
const GUILD = "900";
const PRESENT = { fromStart: true, toPresent: true };

function stored(id: number): Note {
  return { id: String(id), text: `message ${id}` };
}

function fleeting(id: number, text = `réponse ${id}`): Note {
  return { id: String(id), text, app: { ephemeral: true } };
}

function ids(notes: readonly Note[]): string[] {
  return notes.map((note) => note.id);
}

function filled(count: number, conversation: (index: number) => string, limits = { perConversation: EPHEMERALS_PER_CONVERSATION, total: EPHEMERALS_TOTAL }): EphemeralBook<Note> {
  let book = emptyEphemerals<Note>();
  for (let index = 0; index < count; index += 1) {
    book = keepEphemeral(book, conversation(index), GUILD, fleeting(1000 + index), limits);
  }
  return book;
}

test("an ephemeral answer is kept per conversation and comes back in the order of its identifier", () => {
  let book = emptyEphemerals<Note>();
  book = keepEphemeral(book, CHANNEL, GUILD, fleeting(120));
  book = keepEphemeral(book, CHANNEL, GUILD, fleeting(110));
  book = keepEphemeral(book, OTHER, null, fleeting(115));
  assert.deepEqual(ids(keptEphemerals(book, CHANNEL)), ["110", "120"]);
  assert.deepEqual(ids(keptEphemerals(book, OTHER)), ["115"]);
  assert.deepEqual(keptEphemerals(book, "777"), []);
  assert.equal(ephemeralCount(book), 3);
  const again = keepEphemeral(book, CHANNEL, GUILD, fleeting(110, "remplacée"));
  assert.equal(ephemeralCount(again), 3);
  assert.equal(keptEphemerals(again, CHANNEL)[0]?.text, "remplacée");
  assert.equal(keptEphemerals(book, CHANNEL)[0]?.text, "réponse 110");
});

test("a conversation never keeps more than its cap and forgets its oldest answers first", () => {
  const book = filled(EPHEMERALS_PER_CONVERSATION + 7, () => CHANNEL);
  const kept = keptEphemerals(book, CHANNEL);
  assert.equal(kept.length, EPHEMERALS_PER_CONVERSATION);
  assert.equal(kept[0]?.id, "1007");
  assert.equal(kept[kept.length - 1]?.id, String(1000 + EPHEMERALS_PER_CONVERSATION + 6));
});

test("the whole memory is capped and the oldest answer of any conversation leaves first", () => {
  const book = filled(EPHEMERALS_TOTAL + 30, (index) => String(600 + (index % 10)));
  assert.equal(ephemeralCount(book), EPHEMERALS_TOTAL);
  const everything = [...book.values()].flatMap((shelf) => ids(shelf.messages)).map(Number);
  assert.equal(Math.min(...everything), 1030);
  const tight = filled(5, (index) => String(600 + index), { perConversation: 2, total: 3 });
  assert.equal(ephemeralCount(tight), 3);
  assert.equal(tight.has("600"), false);
  assert.equal(tight.has("601"), false);
  const floor = filled(4, () => CHANNEL, { perConversation: 0, total: 0 });
  assert.equal(ephemeralCount(floor), 1);
});

test("an update in place reaches a kept answer wherever its conversation is", () => {
  let book = emptyEphemerals<Note>();
  book = keepEphemeral(book, CHANNEL, GUILD, fleeting(110));
  book = keepEphemeral(book, OTHER, null, fleeting(115));
  const patched = patchEphemeral(book, "115", (note) => ({ ...note, text: "page 2" }));
  assert.equal(keptEphemerals(patched, OTHER)[0]?.text, "page 2");
  assert.equal(keptEphemerals(patched, CHANNEL)[0]?.text, "réponse 110");
  assert.equal(patchEphemeral(book, "999", (note) => ({ ...note, text: "x" })), book);
  assert.equal(patchEphemeral(emptyEphemerals<Note>(), "1", (note) => note).size, 0);
});

test("dismissing, deleting a channel or leaving a server forgets the matching answers only", () => {
  let book = emptyEphemerals<Note>();
  book = keepEphemeral(book, CHANNEL, GUILD, fleeting(110));
  book = keepEphemeral(book, CHANNEL, GUILD, fleeting(111));
  book = keepEphemeral(book, OTHER, "901", fleeting(112));
  book = keepEphemeral(book, "700", null, fleeting(113));
  const dismissed = dropEphemeral(book, "110");
  assert.deepEqual(ids(keptEphemerals(dismissed, CHANNEL)), ["111"]);
  assert.equal(dropEphemeral(dismissed, "111").has(CHANNEL), false);
  assert.equal(dropEphemeral(book, "999"), book);
  const closed = dropEphemeralConversation(book, "700");
  assert.equal(closed.has("700"), false);
  assert.equal(ephemeralCount(closed), 3);
  assert.equal(dropEphemeralConversation(book, "999"), book);
  const left = dropEphemeralScope(book, GUILD);
  assert.deepEqual([...left.keys()], [OTHER, "700"]);
  assert.equal(dropEphemeralScope(book, "999"), book);
});

test("a kept answer is woven back at its place in a window that reaches the present", () => {
  const listed = [stored(100), stored(105), stored(130)];
  const kept = [fleeting(120), fleeting(140), fleeting(90)];
  assert.deepEqual(ids(weaveEphemerals(listed, kept, PRESENT)), ["90", "100", "105", "120", "130", "140"]);
  assert.deepEqual(ids(weaveEphemerals([], kept, PRESENT)), ["90", "120", "140"]);
  assert.deepEqual(ids(weaveEphemerals(listed, [], PRESENT)), ["100", "105", "130"]);
  assert.deepEqual(ids(listed), ["100", "105", "130"]);
});

test("a window detached from the present or from the start only takes the answers inside it", () => {
  const listed = [stored(100), stored(105), stored(130)];
  const kept = [fleeting(90), fleeting(120), fleeting(140)];
  assert.deepEqual(ids(weaveEphemerals(listed, kept, { fromStart: false, toPresent: false })), ["100", "105", "120", "130"]);
  assert.deepEqual(ids(weaveEphemerals(listed, kept, { fromStart: true, toPresent: false })), ["90", "100", "105", "120", "130"]);
  assert.deepEqual(ids(weaveEphemerals(listed, kept, { fromStart: false, toPresent: true })), ["100", "105", "120", "130", "140"]);
  assert.deepEqual(ids(weaveEphemerals([], kept, { fromStart: true, toPresent: false })), []);
  assert.deepEqual(ids(weaveEphemerals([], kept, { fromStart: false, toPresent: true })), []);
});

test("an answer already on screen stays on screen while older or newer pages load", () => {
  const listed = [stored(100), stored(105), stored(130)];
  const kept = [fleeting(90), fleeting(140)];
  const shown = new Set(["140"]);
  assert.deepEqual(ids(weaveEphemerals(listed, kept, { fromStart: false, toPresent: false }, shown)), ["100", "105", "130", "140"]);
});

test("a kept answer is never duplicated nor used as a paging cursor", () => {
  const screen = [stored(100), fleeting(120), stored(130), fleeting(140)];
  assert.deepEqual(ids(weaveEphemerals(screen, [fleeting(120), fleeting(140)], PRESENT)), ["100", "120", "130", "140"]);
  const real = withoutEphemerals(screen);
  assert.deepEqual(ids(real), ["100", "130"]);
  assert.equal(real[real.length - 1]?.id, "130");
  assert.deepEqual([...shownEphemerals(screen)], ["120", "140"]);
  assert.equal(isEphemeral(stored(1)), false);
  assert.equal(isEphemeral({ app: {} }), false);
  assert.equal(isEphemeral(fleeting(1)), true);
});

test("identifiers of different lengths are ordered as numbers", () => {
  const listed = [stored(999), stored(1001)];
  assert.deepEqual(ids(weaveEphemerals(listed, [fleeting(1000)], PRESENT)), ["999", "1000", "1001"]);
  let book = emptyEphemerals<Note>();
  book = keepEphemeral(book, CHANNEL, GUILD, fleeting(1000));
  book = keepEphemeral(book, CHANNEL, GUILD, fleeting(999));
  assert.deepEqual(ids(keptEphemerals(book, CHANNEL)), ["999", "1000"]);
});

test("a JSON copy of the state carries no kept answer", () => {
  const book = keepEphemeral(emptyEphemerals<Note>(), CHANNEL, GUILD, fleeting(110));
  assert.equal(JSON.stringify(book), "{}");
  assert.equal(emptyEphemerals<Note>().size, 0);
});
