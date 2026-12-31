import assert from "node:assert/strict";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { blockModule, importsOf, moduleOf } from "./support/modules.ts";
import { get } from "svelte/store";
import * as current from "../src/lib/markdown.ts";
import * as before from "./fixtures/markdownBefore.ts";
import type { MarkdownContext, MentionLabel, TokenLabels } from "../src/lib/markdown.ts";
import { messageLoads } from "../src/lib/activityState.ts";
import type { InviteRules } from "../src/lib/activityState.ts";
import { inviteCodeOf, inviteCodesIn } from "../src/lib/invites.ts";
import { literalText } from "../src/lib/formatMarks.ts";
import { chatText } from "../src/lib/natives.ts";
import { DEFAULT_STREAMER } from "../src/lib/streamerMode.ts";
import { readStreamerSync, streamerSync, syncedPrefs } from "../src/lib/streamerSync.ts";
import { meterOf } from "./support/parserWork.ts";

const HOSTILE_FAMILIES: Record<string, string> = {
  "unclosed bold": "**a ",
  "unclosed underline": "__a ",
  "unclosed strike": "~~a ",
  "unclosed spoiler": "||a ",
  "unclosed star italic": "*a ",
  "unclosed underscore italic": "_a ",
  "single mark alternation": "*_~|",
  "double mark alternation": "**__~~||*_",
  "nested marks": "***a**_*",
  "bold chains under italic": "* **a** ",
  "mixed hostile marks": "** *** ||*_*",
  backslashes: "\\*\\_\\",
  backticks: "`a``",
  "link brackets": "[a](https://x",
  "address brackets": "(https://[",
  "bare addresses": "https://x.y/*a_ ",
};

function repeated(unit: string, length: number): string {
  return unit.repeat(Math.ceil(length / unit.length)).slice(0, length);
}

const LINEAR_LIMIT = 5;

async function growth(address: string, small: number, large: number): Promise<{ family: string; ratio: number }[]> {
  const meter = await meterOf<typeof current>(new URL(address, import.meta.url));
  try {
    return Object.entries(HOSTILE_FAMILIES).map(([family, unit]) => {
      const work = (length: number): number => {
        const text = repeated(unit, length);
        return meter.steps((markdown) => void markdown.parseMessage(text, markdown.PLAIN_CONTEXT));
      };
      return { family, ratio: Math.round((work(large) / work(small)) * 10) / 10 };
    });
  } finally {
    meter.close();
  }
}

const superlinear = (ratios: { family: string; ratio: number }[]): string[] =>
  ratios.filter((entry) => entry.ratio >= LINEAR_LIMIT).map((entry) => entry.family);

test("hostile markdown grows linearly from 16 000 to 64 000 characters", async () => {
  const ratios = await growth("../src/lib/markdown.ts", 16_000, 64_000);
  assert.deepEqual(superlinear(ratios), [], ratios.map((entry) => `${entry.family}: ${entry.ratio}`).join(", "));
  assert.ok(ratios.every((entry) => entry.ratio > 3), "four times the text costs about four times the work");
});

test("the same count of steps still catches the former parser on its three quadratic families", async () => {
  const ratios = await growth("./fixtures/markdownBefore.ts", 2_000, 8_000);
  assert.deepEqual(superlinear(ratios), ["mixed hostile marks", "link brackets", "address brackets"]);
});

function fastest(text: string): number {
  let best = Number.POSITIVE_INFINITY;
  for (let round = 0; round < 2; round += 1) {
    const started = performance.now();
    current.parseMessage(text, current.PLAIN_CONTEXT);
    best = Math.min(best, performance.now() - started);
  }
  return Math.max(best, 0.05);
}

test("no single search of the parser hides a quadratic cost from the count of steps", () => {
  const texts: Record<string, (length: number) => string> = {
    ...Object.fromEntries(Object.entries(HOSTILE_FAMILIES).map(([family, unit]) => [family, (length: number) => repeated(unit, length)])),
    "line breaks before a last letter": (length) => `a${"\n".repeat(length)}b`,
    "line breaks alone": (length) => "\n".repeat(length),
  };
  const slow = Object.entries(texts).flatMap(([family, text]) => {
    let ratio = Number.POSITIVE_INFINITY;
    for (let attempt = 0; attempt < 8 && ratio >= 64; attempt += 1) {
      ratio = Math.min(ratio, fastest(text(32_000)) / fastest(text(2_000)));
    }
    return ratio >= 64 ? [`${family}: ${Math.round(ratio)}`] : [];
  });
  assert.deepEqual(slow, [], "sixteen times the text costs about sixteen times the time, a quadratic search about two hundred and fifty");
});

test("line breaks around a text are dropped and those inside it are kept", () => {
  const written = (content: string): string => JSON.stringify(current.parseMessage(content, current.PLAIN_CONTEXT));
  assert.equal(written("\n\nun mot simple\n\n\n"), written("un mot simple"));
  assert.notEqual(written("un\n\nmot simple"), written("un mot simple"));
  assert.deepEqual(current.parseMessage("\n\n\n", current.PLAIN_CONTEXT), current.parseMessage("", current.PLAIN_CONTEXT));
});

const LABELS: ReadonlyMap<string, MentionLabel> = new Map([
  ["1", { label: "alice", color: null }],
  ["2", { label: "modération", color: "#ff0000" }],
  ["3", { label: "bob", color: null }],
]);

const RICH_CONTEXT: MarkdownContext = {
  users: LABELS,
  roles: LABELS,
  channels: new Map([["5", "général"]]),
  everyone: true,
  selfId: "1",
  selfRoleIds: new Set(["2"]),
};

const TOKEN_LABELS: TokenLabels = {
  user: (id) => LABELS.get(id)?.label ?? null,
  role: (id) => LABELS.get(id)?.label ?? null,
  channel: (id) => (id === "5" ? "général" : null),
};

function rendered(module: typeof current, text: string): string {
  return JSON.stringify([
    module.parseMessage(text, module.PLAIN_CONTEXT),
    module.parseMessage(text, RICH_CONTEXT),
    module.readableText(text, TOKEN_LABELS),
    module.veiledBlocks(text, true),
    module.veiledBlocks(text, false),
  ]);
}

function excerpts(text: string): [now: string, then: string] {
  return [current.plainExcerpt(text, 120, TOKEN_LABELS), before.plainExcerpt(text, 120, TOKEN_LABELS)];
}

function exhaustive(alphabet: readonly string[], longest: number): string[] {
  const out: string[] = [""];
  let layer = [""];
  for (let length = 1; length <= longest; length += 1) {
    layer = layer.flatMap((prefix) => alphabet.map((piece) => prefix + piece));
    out.push(...layer);
  }
  return out;
}

function seeded(seed: number): (bound: number) => number {
  let value = seed;
  return (bound) => {
    value = (value * 1_103_515_245 + 12_345) & 0x7fffffff;
    return value % bound;
  };
}

function generated(atoms: readonly string[], count: number, longest: number, seed: number): string[] {
  const next = seeded(seed);
  return Array.from({ length: count }, () => {
    let text = "";
    const pieces = 1 + next(longest);
    for (let piece = 0; piece < pieces; piece += 1) {
      text += atoms[next(atoms.length)];
    }
    return text;
  });
}

const MARK_ATOMS = [
  "**", "*", "***", "_", "__", "~~", "||", "`", "``", "```", "\\", " ", "a", "b", "é", "\n", "> ", "# ", "-# ",
  " ", " ", "　", "﻿", "\u{1d49c}", "\t", "<@1>", "<@&2>", "<#5>", "<:e:3>", "<t:10:R>",
  "@everyone", "@here", "\\*", "\\`", "\\\\", "\r\n", "*a*", "**a**", "_a_", "||a||", "~~a~~",
];

const LINK_ATOMS = [
  "https://", "http://", "https://[", "https://a:b", "https://\u0001x", "\u0001", "https://x\\y", "https:///x",
  "http://a@b", "((", "))", "(", ")", "https://x)", "https://x(a)", "https://x)).", ".", "?", "#", "/", "\\", "x",
  "[", "]", "](https://", "[a](https://x.y)", "<https://x.y>", "|", "`", "*", "_", " ", "%", "%zz", ":80",
  ":999999", "@", "<", ">", "xn--", "a.b", "é", " ", "﻿", "!", ",", "'", "\"",
];

function testFileStrings(): string[] {
  const directory = new URL("./", import.meta.url);
  const found: string[] = [];
  for (const name of readdirSync(directory).filter((file) => file.endsWith(".test.ts"))) {
    const source = readFileSync(new URL(name, directory), "utf8");
    for (const literal of source.matchAll(/"(?:[^"\\\n]|\\.)*"/g)) {
      try {
        found.push(JSON.parse(literal[0]) as string);
      } catch {
        continue;
      }
    }
  }
  return found;
}

test("the linear parser renders every corpus string exactly as the parser it replaces", () => {
  const corpus = [
    ...exhaustive(["*", "_", "~", "|", "`", "\\", "a", " "], 5),
    ...exhaustive(["*", "[", "]", "(", ")", "h", "<", "@", ">", "\n", "`", "\\"], 3),
    ...generated(MARK_ATOMS, 30_000, 40, 58),
    ...generated(MARK_ATOMS, 2_000, 160, 59),
    ...generated(LINK_ATOMS, 20_000, 14, 60),
    ...testFileStrings(),
  ];
  const differences = corpus.filter((text) => rendered(current, text) !== rendered(before, text));
  assert.ok(corpus.length > 90_000, `corpus of ${corpus.length} strings`);
  assert.deepEqual(differences.slice(0, 10), []);
  const reworded = corpus.filter((text) => excerpts(text)[0] !== excerpts(text)[1]);
  const unexplained = reworded.filter((text) => {
    const [now, then] = excerpts(text);
    return !/\/invite\//i.test(then) || !now.includes("Invitation à un serveur");
  });
  assert.deepEqual(unexplained.slice(0, 10), [], "an excerpt only changes where it held an invitation");
});

type MentionCase = {
  name: string;
  typed: string;
  allowed: boolean;
  composer: string;
  stored: string;
  users: string[];
  roles: string[];
  everyone: boolean;
  here: boolean;
  live: string[];
  shown: string[];
  pasted: string;
  me: string;
  me_composer: string;
  spoiler: string;
  spoiler_composer: string;
};

type MentionTable = {
  directory: {
    users: { id: string; username: string }[];
    roles: { id: string; name: string; mentionable: boolean }[];
    everyone_role: string;
    channels: { id: string; name: string }[];
  };
  cases: MentionCase[];
};

const PROTOCOL = new URL("../../../../docs/protocol/", import.meta.url);
const READ = (content: string) => current.parseMessage(content, current.PLAIN_CONTEXT);
const TABLE = JSON.parse(readFileSync(new URL("mentions-cases.json", PROTOCOL), "utf8")) as MentionTable;

function shownMentions(nodes: readonly current.InlineNode[], into: string[]): string[] {
  for (const node of nodes) {
    if (node.kind === "mention") {
      into.push(node.target === "everyone" ? node.label : `${node.target}:${node.id}`);
    } else if (node.kind === "channel") {
      into.push(`channel:${node.id}`);
    } else if ("children" in node) {
      shownMentions(node.children, into);
    }
  }
  return into;
}

function shownIn(text: string, context: MarkdownContext): string[] {
  const shown: string[] = [];
  for (const block of current.parseMessage(text, context).blocks) {
    if ("children" in block) {
      shownMentions(block.children, shown);
    }
  }
  return shown;
}

test("the composer converts names exactly as the shared mention table expects", () => {
  const { directory } = TABLE;
  for (const entry of TABLE.cases) {
    const converted = current.tokenizeMentions(entry.typed, {
      users: directory.users.map((user) => ({ ...user, label: user.username })),
      roles: directory.roles
        .filter((role) => entry.allowed || role.mentionable)
        .map((role) => ({ id: role.id, name: role.name, color: null })),
      channels: directory.channels,
      everyone: entry.allowed,
    });
    assert.equal(converted, entry.composer, entry.name);
  }
});

test("what the server notifies is exactly what the message shows as a mention", () => {
  const { directory } = TABLE;
  const label = (id: string): MentionLabel => ({ label: id, color: null });
  for (const entry of TABLE.cases) {
    const broadcast = entry.everyone || entry.here;
    const roles = [...entry.roles, ...(broadcast ? [directory.everyone_role] : [])];
    const context: MarkdownContext = {
      users: new Map(entry.users.map((id) => [id, label(id)])),
      roles: new Map(roles.map((id) => [id, label(id)])),
      channels: new Map(directory.channels.map((channel) => [channel.id, channel.name])),
      everyone: broadcast,
      selfId: null,
      selfRoleIds: new Set(),
    };
    assert.deepEqual(shownIn(entry.stored, context), entry.shown, entry.name);
  }
});

const EVERY_ID: ReadonlyMap<string, MentionLabel> = {
  get: (id: string) => ({ label: id, color: null }),
} as unknown as ReadonlyMap<string, MentionLabel>;

const EVERYTHING_KNOWN: MarkdownContext = {
  users: EVERY_ID,
  roles: EVERY_ID,
  channels: { get: (id: string) => id } as unknown as ReadonlyMap<string, string>,
  everyone: true,
  selfId: null,
  selfRoleIds: new Set(),
};

const CORPUS_ATOMS = [
  "<@U>", "<@&U>", "<#U>", "@everyone", "@here", "@everyonex", "\\", "\\\\", "`", "``", "```", "```js\n", "*", "**", "***",
  "_", "__", "~~", "||", " ", "a", "é", "\n", "\n\n", "> ", ">", "# ", "-# ", "[", "]", "](https://x.y)", "](https://[)",
  "https://x.y/", "https://[/", "http://a.b/(c)", "<https://x.y/", "<https://x.y>", ">", "(", ")", ".", "<", "@", "x",
  "<t:1:R>", "<t:99999999999999>", "<:ee:3>", "<a:ee:4>", "\u00a0", "\u{1d49c}", "\r\n", "\u2028",
];

function corpusText(next: (bound: number) => number): string {
  let text = "";
  let id = 1000;
  const pieces = 1 + next(28);
  for (let piece = 0; piece < pieces; piece += 1) {
    text += CORPUS_ATOMS[next(CORPUS_ATOMS.length)].replace("U", () => String((id += 1)));
  }
  return text;
}

function liveLabels(text: string): string[] {
  return shownIn(text, EVERYTHING_KNOWN).map((shown) =>
    shown.replace(/^user:/, "u:").replace(/^role:/, "r:").replace(/^channel:/, "c:"),
  );
}

function mentionCorpus(): { text: string; live: string[] }[] {
  const next = seeded(2026);
  return Array.from({ length: 1500 }, () => {
    const text = corpusText(next);
    return { text, live: liveLabels(text) };
  });
}

test("the shared mention corpus is what the renderer shows today", () => {
  const corpusFile = new URL("mentions-corpus.json", PROTOCOL);
  const expected = mentionCorpus();
  if (process.env.RCORD_WRITE_MENTION_CORPUS === "1") {
    writeFileSync(corpusFile, `${JSON.stringify(expected, null, 1)}\n`);
  }
  const stored = JSON.parse(readFileSync(corpusFile, "utf8")) as { text: string; live: string[] }[];
  assert.deepEqual(stored, expected);
  assert.ok(expected.filter((entry) => entry.live.length > 0).length > 500);
});

test("text pasted as is shows no mention whatever the backslashes before it", () => {
  const pasted = [
    ...TABLE.cases.flatMap((entry) => [entry.typed, entry.stored]),
    ...[0, 1, 2, 3, 4, 5].flatMap((slashes) =>
      ["@everyone", "@here", "<@11>", "<@&20>", "<@&1>", "<#5>", "<@everyone>"].map((tail) => "\\".repeat(slashes) + tail),
    ),
  ];
  for (const raw of pasted) {
    const literal = literalText(raw, READ);
    assert.deepEqual(shownIn(literal, EVERYTHING_KNOWN), [], `${JSON.stringify(raw)} -> ${JSON.stringify(literal)}`);
  }
});

test("a named mention pasted as is behind backslashes stays text the server will not resolve", () => {
  for (const slashes of [1, 2, 3, 4, 5]) {
    for (const name of ["@Alice", "@moderation", "@bob_fixa", "@everyone", "@here"]) {
      const raw = `voir ${"\\".repeat(slashes)}${name} ici`;
      const literal = literalText(raw, READ);
      assert.doesNotMatch(literal, /(?<!\\)(?:\\\\)*@/, `${JSON.stringify(raw)} -> ${JSON.stringify(literal)}`);
      const shown = current
        .parseMessage(literal, current.PLAIN_CONTEXT)
        .blocks.map((block) => ("children" in block ? block.children.map((node) => (node.kind === "text" ? node.text : `[${node.kind}]`)).join("") : ""))
        .join("\n");
      assert.equal(shown, raw, literal);
    }
  }
});

test("/me and /spoiler keep a backslash typed before a mention as it was typed", () => {
  for (const slashes of [0, 1, 2, 3, 4, 5]) {
    for (const tail of ["@everyone", "@here", "<@11>", "<@&20>", "<#5>", "<@everyone>"]) {
      const raw = `salut ${"\\".repeat(slashes)}${tail} !`;
      for (const name of ["me", "spoiler"] as const) {
        const sent = chatText(name, raw, READ);
        assert.ok(sent.ok, raw);
        assert.deepEqual(shownIn(sent.content, EVERYTHING_KNOWN), shownIn(raw, EVERYTHING_KNOWN), `/${name} ${JSON.stringify(raw)} -> ${JSON.stringify(sent.content)}`);
      }
    }
  }
  assert.deepEqual(chatText("me", "lève *la* main", READ), { ok: true, content: "_lève \\*la\\* main_" });
});

function composerDirectory(entry: MentionCase) {
  const { directory } = TABLE;
  return {
    users: directory.users.map((user) => ({ ...user, label: user.username })),
    roles: directory.roles
      .filter((role) => entry.allowed || role.mentionable)
      .map((role) => ({ id: role.id, name: role.name, color: null })),
    channels: directory.channels,
    everyone: entry.allowed,
  };
}

test("paste as is, /me and /spoiler send exactly what the shared mention table holds", () => {
  for (const entry of TABLE.cases) {
    const directory = composerDirectory(entry);
    assert.equal(literalText(entry.typed, READ), entry.pasted, `${entry.name} (pasted)`);
    assert.equal(current.tokenizeMentions(entry.pasted, directory), entry.pasted, `${entry.name} (pasted, composer)`);
    for (const name of ["me", "spoiler"] as const) {
      const sent = chatText(name, entry.typed, READ);
      assert.ok(sent.ok, entry.name);
      assert.equal(sent.content, entry[name], `${entry.name} (${name})`);
      assert.equal(current.tokenizeMentions(sent.content, directory), entry[`${name}_composer`], `${entry.name} (${name}, composer)`);
    }
  }
});

const MARKER = "\u{e000}";
const OPEN_AT = /(?<!\\)((?:\\\\)*)@/g;

function markerPlaces(nodes: readonly current.InlineNode[], into: string[]): string[] {
  const note = (text: string, place: string) => {
    for (const character of text) {
      if (character === MARKER) {
        into.push(place);
      }
    }
  };
  for (const node of nodes) {
    if (node.kind === "text" || node.kind === "code") {
      note(node.text, node.kind);
    } else if (node.kind === "link") {
      note(node.text, "link");
      if (node.masked === true) {
        note(node.url.split(encodeURIComponent(MARKER)).join(MARKER), "link");
      }
    } else if ("children" in node) {
      markerPlaces(node.children, into);
    }
  }
  return into;
}

function openAts(text: string): { free: number; text: number } {
  const glued = [...text.matchAll(OPEN_AT)].map((found) => {
    const at = (found.index ?? 0) + found[1].length;
    return found[1] === "" && at > 0 && /[\p{L}\p{N}_]/u.test(text[at - 1]);
  });
  const places: string[] = [];
  for (const block of current.parseMessage(text.replace(OPEN_AT, `$1${MARKER}@`), current.PLAIN_CONTEXT).blocks) {
    if (block.kind === "codeblock") {
      markerPlaces([{ kind: "code", text: block.text }], places);
    } else {
      markerPlaces(block.children, places);
    }
  }
  return {
    free: places.filter((place, index) => place === "text" && !glued[index]).length,
    text: places.filter((place) => place === "text").length,
  };
}

function multisetMissing(found: readonly string[], allowed: readonly string[]): string[] {
  const left = [...allowed];
  return found.filter((item) => {
    const index = left.indexOf(item);
    if (index === -1) {
      return true;
    }
    left.splice(index, 1);
    return false;
  });
}

const ADDRESS_CASES = [
  "https://exemple.fr/a_b/@here",
  "https://exemple.fr/a*b*/@here",
  "https://exemple.fr/~a~/@everyone",
  "https://exemple.fr/a`b`/@here",
  "https://exemple.fr/a\\b/@here",
  "https://exemple.fr/a|b|/@here",
  "https://[/@everyone",
  "https://a:b/@everyone",
  "https://exemple.fr:99999/@here",
  "https://1.2.3.999/@everyone",
  "https://a@/@everyone",
  "https://u@exemple.fr/@here",
].flatMap((address) => [
  address,
  `voir ${address} fin`,
  `<${address}>`,
  `[lien](${address})`,
  `[@here ${address}](https://x.y)`,
  `_${address}_`,
  `**${address}**`,
  `@bob_ ${address}`,
  `@bob_fixa ${address} @alice`,
  `@bob~~ ${address}`,
  `\\${address}`,
  `\`${address}\``,
  `x${address}`,
]);

test("text pasted as is leaves no mention and no open @ in its text, whatever its marks or addresses", () => {
  const inputs = [
    ...TABLE.cases.flatMap((entry) => [entry.typed, entry.stored]),
    ...mentionCorpus().map((entry) => entry.text),
    ...ADDRESS_CASES,
    ...[0, 1, 2, 3, 4, 5].flatMap((slashes) => ["@alice", "@bob_", "@bob_fixa", "@Chefs de projet"].map((tail) => `${"\\".repeat(slashes)}${tail}`)),
  ];
  for (const raw of inputs) {
    const literal = literalText(raw, READ);
    assert.deepEqual(shownIn(literal, EVERYTHING_KNOWN), [], `${JSON.stringify(raw)} -> ${JSON.stringify(literal)}`);
    assert.equal(openAts(literal).text, 0, `${JSON.stringify(raw)} -> ${JSON.stringify(literal)}`);
  }
});

test("/me and /spoiler never add a mention or an open @ that the typed text did not have", () => {
  const inputs = [...TABLE.cases.map((entry) => entry.typed), ...mentionCorpus().map((entry) => entry.text), ...ADDRESS_CASES];
  for (const raw of inputs.filter((text) => text.trim() !== "")) {
    for (const name of ["me", "spoiler"] as const) {
      const typed = name === "me" ? raw.trim().replace(/\s+/g, " ") : raw.trim();
      const sent = chatText(name, raw, READ);
      assert.ok(sent.ok, raw);
      const label = `/${name} ${JSON.stringify(typed)} -> ${JSON.stringify(sent.content)}`;
      assert.deepEqual(multisetMissing(shownIn(sent.content, EVERYTHING_KNOWN), shownIn(typed, EVERYTHING_KNOWN)), [], label);
      assert.ok(openAts(sent.content).free <= openAts(typed).free, label);
    }
  }
});

const SERVER = "https://chat.exemple.fr";
const RULES: InviteRules = {
  codesIn: (text) => inviteCodesIn(text, SERVER),
  codeOf: (url) => inviteCodeOf(url, SERVER),
};

function loadsOf(content: string, secret: boolean) {
  const parsed = current.parseMessage(content, current.PLAIN_CONTEXT);
  return messageLoads(content, parsed.links, parsed.spoilers, secret, RULES);
}

function component(path: string): string {
  return readFileSync(new URL(path, import.meta.url), "utf8");
}

const SECRET_CASES: { name: string; content: string; open: (loads: ReturnType<typeof loadsOf>) => unknown[] }[] = [
  { name: "invite card", content: `Rejoignez-nous ${SERVER}/invite/fete2026`, open: (loads) => loads.invites },
  { name: "activity card", content: "On joue ? rcord://activity/912345678901234567", open: (loads) => loads.activities },
  { name: "game result card", content: "rcord://game/812345678901234567", open: (loads) => loads.results },
  { name: "review card", content: "Mon bilan rcord://review/712345678901234567", open: (loads) => loads.reviews },
  { name: "link preview", content: "Lisez https://exemple.fr/article-prive", open: (loads) => loads.previews },
  { name: "GIF link", content: "https://media.tenor.com/abc/anniversaire.gif", open: (loads) => loads.previews },
  { name: "masked link", content: "[le plan](https://exemple.fr/plan-secret)", open: (loads) => loads.previews },
];

for (const entry of SECRET_CASES) {
  test(`a secret message mounts no ${entry.name} while a normal one does`, () => {
    assert.ok(entry.open(loadsOf(entry.content, false)).length > 0, "the case would load outside a secret conversation");
    const sealed = loadsOf(entry.content, true);
    assert.deepEqual(sealed, { invites: [], activities: [], results: [], reviews: [], previews: [], remote: false });
    const shown = current.plainExcerpt(entry.content, 500);
    assert.ok(shown.length > 0, "the text stays readable");
  });
}

test("a secret custom emoji is shown as its local :name: label instead of an image", () => {
  const parsed = current.parseMessage("Bravo <:fete:612345678901234567> !", current.PLAIN_CONTEXT);
  const emoji = parsed.blocks.flatMap((block) => ("children" in block ? block.children : [])).find((node) => node.kind === "emoji");
  assert.ok(emoji !== undefined && emoji.kind === "emoji" && emoji.name === "fete");
  assert.equal(loadsOf("<:fete:612345678901234567>", false).remote, true);
  assert.equal(loadsOf("<:fete:612345678901234567>", true).remote, false);
  const rich = component("../src/components/RichMessage.svelte");
  const branch = rich.indexOf('{:else if node.kind === "emoji" && !loads.remote}:{node.name}:');
  assert.ok(branch > 0, "the sealed branch renders the label");
  assert.ok(branch < rich.indexOf("src={customImage(node.id, node.animated)}"), "the label comes before any image");
});

test("every card, preview and inline image of a message goes through the sealed view", () => {
  const rich = component("../src/components/RichMessage.svelte");
  assert.match(rich, /messageLoads\(content, parsed\.links, parsed\.spoilers, secret,/);
  for (const name of ["inviteCodes", "activityIds", "gameResultIds", "reviewIds", "cardLinks"]) {
    assert.match(rich, new RegExp(`const ${name} = \\$derived\\(loads\\.`), name);
  }
  assert.match(rich, /const showCards = \$derived\(\s*loads\.remote && linkPreviews/);
  assert.doesNotMatch(rich, /inviteCodesIn\(content|activityIdsIn\(content|gameResultIdsIn\(content|reviewIdsIn\(content/);
  assert.match(rich, /<span class="reply-excerpt">\{plainExcerpt\(reply\.content\)\}<\/span>/, "a quoted reply is plain text");
  assert.match(rich, /\{@render blockList\(forwardedBlocks\)\}/, "a forward goes through the same inline renderer");
  const dm = component("../src/components/DmConversation.svelte");
  assert.match(dm, /\{@render row\(message, false\)\}/, "pinned messages reuse the conversation row");
  assert.match(dm, /\n {4}\{secret\}\n/, "the row passes the secret flag to the message");
  assert.match(dm, /\{#if opaque\}\n\s*\{#await import\("\.\/SecretAttachments\.svelte"\) then loaded\}/, "encrypted attachments still mount");
  const files = component("../src/components/SecretAttachments.svelte");
  assert.match(files, /untrack\(\(\) => void open\(file, attachment\)\)/, "encrypted attachments are still downloaded and decrypted");
  const store = component("../src/lib/store.ts");
  assert.match(store, /if \("encrypted" in message && message\.encrypted\) \{\n {4}return "🔒 Message chiffré";/, "local notifications and excerpts never read the decrypted text");
});

test("a secret conversation loads the code block view when it opens, never because of a decrypted code block", () => {
  const rich = component("../src/components/RichMessage.svelte");
  const sealed = rich.indexOf('{#if block.kind === "codeblock" && secret}');
  const open = rich.indexOf('{:else if block.kind === "codeblock"}');
  assert.ok(sealed > 0 && open > sealed, "the secret branch comes first");
  const branch = rich.slice(sealed, open);
  assert.match(branch, /\{@const View = \$codeBlockView\}/, "a secret code block only uses a view already loaded");
  assert.doesNotMatch(branch, /import\(/, "a secret code block never starts a download");
  const reactions = component("../src/components/MessageReactions.svelte");
  assert.deepEqual([...reactions.matchAll(/import\("(\.[^"]+)"\)/g)].map((found) => found[1]), ["../lib/superColor"], "the reactions only bring their colours");
  const lazy = [...rich.matchAll(/import\("(\.[^"]+)"\)/g)].map((found) => found[1]).sort();
  assert.deepEqual(
    lazy,
    [
      "../lib/linkNav",
      "./ActivityInviteCard.svelte",
      "./CodeBlock.svelte",
      "./EmbedList.svelte",
      "./EphemeralTag.svelte",
      "./InviteCard.svelte",
      "./MessageAttachments.svelte",
      "./MessageEditor.svelte",
      "./MessageReactions.svelte",
      "./MessageToolbar.svelte",
      "./PollView.svelte",
      "./activities/GameResultCard.svelte",
      "./activities/review/ReviewShareCard.svelte",
    ],
    "a new lazy module of a message is reviewed for secret conversations",
  );
  const dm = component("../src/components/DmConversation.svelte");
  assert.match(dm, /\$effect\(\(\) => \{\n\s*if \(codeViewTurn !== null\) \{\n\s*void loadCodeBlockView\(\);/, "the conversation loads the view as it opens");
  assert.match(
    dm,
    /const codeViewTurn = \$derived\(secret \? `\$\{channel\.id\} \$\{\$app\.gatewayStatus === "online"\}` : null\);/,
    "a failed view is asked again in another conversation and when the network is back, and nothing it depends on comes from a decrypted text",
  );
  const loader = component("../src/lib/codeBlockView.ts");
  assert.match(loader, /pending \?\?= import\("\.\.\/components\/CodeBlock\.svelte"\)/);
});

test("the code block view loaded by a secret conversation reaches every secret code block", async () => {
  registerHooks({
    load(url, context, nextLoad) {
      if (url.endsWith("/src/components/CodeBlock.svelte")) {
        return { format: "module", source: "export default function CodeBlock() {}", shortCircuit: true };
      }
      return nextLoad(url, context);
    },
  });
  const { codeBlockView, loadCodeBlockView } = await import("../src/lib/codeBlockView.ts");
  assert.equal(get(codeBlockView), null, "no view before a secret conversation opens");
  await Promise.all([loadCodeBlockView(), loadCodeBlockView()]);
  const view = get(codeBlockView);
  assert.equal(typeof view, "function", "the loaded view is handed to the secret code blocks");
  assert.equal(view?.name, "CodeBlock");
  await loadCodeBlockView();
  assert.equal(get(codeBlockView), view, "opening another secret conversation keeps the same view");
});

test("a code block view that could not be loaded is asked again, once per call", async () => {
  blockModule("CodeBlock.svelte", true);
  const { codeBlockView, loadCodeBlockView } = await moduleOf<typeof import("../src/lib/codeBlockView.ts")>("codeBlockView", "offline");
  const asked = importsOf("CodeBlock.svelte");
  await loadCodeBlockView();
  await loadCodeBlockView();
  assert.equal(get(codeBlockView), null);
  assert.equal(importsOf("CodeBlock.svelte"), asked + 2, "no attempt but the ones that were asked for");
  blockModule("CodeBlock.svelte", false);
  await loadCodeBlockView();
  assert.equal(typeof get(codeBlockView), "function");
});

test("a quoted secret reply shows the lock excerpt as plain text and loads nothing", () => {
  const conversation = component("../src/components/DmConversation.svelte");
  assert.match(conversation, /content: messageExcerpt\(\$app, target\),/, "the quoted message goes through messageExcerpt, which answers « 🔒 Message chiffré » for a secret message");
  assert.match(conversation, /\n {4}\{reply\}\n/, "the excerpt reaches the message as its reply");
  const message = component("../src/components/RichMessage.svelte");
  assert.match(message, /<span class="reply-excerpt">\{plainExcerpt\(reply\.content\)\}<\/span>/, "the quoted excerpt is shown as text, never rendered");
  const quoted = current.plainExcerpt("<:fete:612345678901234567> rcord://review/712345678901234567 https://exemple.fr/x");
  assert.ok(quoted.includes(":fete:") && quoted.includes("rcord://review/712345678901234567"), quoted);
  assert.equal(current.plainExcerpt("🔒 Message chiffré"), "🔒 Message chiffré");
});

test("the personal review cap is explained in French and lets you relaunch", () => {
  const review = component("../src/components/activities/review/ChessReview.svelte");
  assert.match(review, /const PERSONAL_QUEUE_FULL = "Vous avez déjà 4 bilans en attente ou en cours : attendez qu'un de vos bilans se termine, puis relancez celui-ci\.";/);
  assert.match(review, /failureValue\.code === 40146\) \{\n {8}return \{ text: PERSONAL_QUEUE_FULL, action: "launch" \};/);
});

test("the streamer mode syncs its activation and effects but keeps detection on the device", () => {
  const prefs = { ...DEFAULT_STREAMER, enabled: true, autoScreenShare: false, autoObs: false, hideInvites: false };
  const synced = streamerSync(prefs);
  assert.deepEqual(synced, {
    enabled: true,
    hide_invites: false,
    hide_personal: true,
    mute_notifications: true,
    mute_sounds: true,
  });
  assert.deepEqual(readStreamerSync(JSON.parse(JSON.stringify(synced))), synced);
  const back = syncedPrefs(synced);
  assert.equal("autoScreenShare" in back || "autoObs" in back, false);
  assert.deepEqual({ ...DEFAULT_STREAMER, ...back }, { ...prefs, autoScreenShare: true, autoObs: true });
  for (const refused of [null, "on", 1, [], { enabled: true }, { ...synced, enabled: "oui" }]) {
    assert.equal(readStreamerSync(refused), null, JSON.stringify(refused));
  }
});

test("the settings send synced choices to the account and keep detection local", () => {
  const settings = component("../src/components/settings/StreamerSettings.svelte");
  for (const key of ["enabled", "hideInvites", "hidePersonal", "muteNotifications", "muteSounds"]) {
    assert.match(settings, new RegExp(`onchange=\\{\\(on\\) => chooseSynced\\(\\{ ${key}: on \\}\\)\\}`), key);
  }
  for (const key of ["autoScreenShare", "autoObs"]) {
    assert.match(settings, new RegExp(`onchange=\\{\\(on\\) => setStreamerPrefs\\(\\{ ${key}: on \\}\\)\\}`), key);
  }
  assert.match(settings, /updateSettings\(\{ ui: \{ streamer_mode: streamerSync\(get\(streamerPrefs\)\) \} \}\)/);
  const store = component("../src/lib/store.ts");
  assert.match(store, /sync\.readStreamerSync\(settings\.ui\.streamer_mode\)/, "each settings update adopts the synced state");
  const worker = component("../public/sw.js");
  assert.match(worker, /silent: payload\.silent === true,/, "a push muted by the streamer mode rings no sound");
});
