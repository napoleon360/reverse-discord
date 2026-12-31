import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  BIO_MARKS,
  INLINE_MARKS,
  MARK_INFO,
  TITLE_MARKS,
  cleanLinkLabel,
  cleanLinkUrl,
  linkEdit,
  literalEdit,
  literalText,
  markActive,
  pastedLink,
  toggleMark,
} from "../src/lib/formatMarks.ts";
import type { MarkId, TextEdit } from "../src/lib/formatMarks.ts";
import { formatShortcut, literalPastePress } from "../src/lib/formatKeys.ts";
import { shownKeys } from "../src/lib/modKeys.ts";
import type { FormatPress } from "../src/lib/formatKeys.ts";
import { clampNumber, placeBar } from "../src/lib/formatGeometry.ts";
import { PLAIN_CONTEXT, parseMessage, plainExcerpt } from "../src/lib/markdown.ts";
import type { InlineNode } from "../src/lib/markdown.ts";
import { bioSegments, clipBioSegments } from "../src/lib/profileView.ts";
import { chipKey, holdsReaction, kindsOf, reactionChips, withReactionKind } from "../src/lib/superReactions.ts";
import { withoutReactor } from "../src/lib/reactorList.ts";
import type { ReactionSummary, ReactionUsers } from "../src/lib/api.ts";
import { limitText, quotaLine, superDisabled } from "../src/lib/superQuotaText.ts";
import type { SuperReactionQuota } from "../src/lib/apiExtra.ts";
import { dominantColor, fallbackColor } from "../src/lib/superColor.ts";
import { GIF_REFUSALS, gifChoice, gifTileTitle, tileKeyAction } from "../src/lib/gifAttach.ts";
import { htmlMessages, markdownMessages } from "../src/lib/archiveExport.ts";
import type { ArchiveMessage } from "../src/lib/archiveExport.ts";

function apply(value: string, edit: TextEdit): { value: string; start: number; end: number } {
  return {
    value: value.slice(0, edit.from) + edit.insert + value.slice(edit.to),
    start: edit.selectStart,
    end: edit.selectEnd,
  };
}

function run(value: string, start: number, end: number, mark: MarkId): { value: string; start: number; end: number } {
  return apply(value, toggleMark(value, start, end, mark));
}

function press(key: string, extra: Partial<FormatPress> = {}): FormatPress {
  return { key, code: "", ctrl: true, shift: false, alt: false, ...extra };
}

function firstInline(content: string): InlineNode | undefined {
  const block = parseMessage(content, PLAIN_CONTEXT).blocks[0];
  return block !== undefined && block.kind !== "codeblock" ? block.children[0] : undefined;
}

const INLINE: ReadonlyArray<[MarkId, string, InlineNode["kind"]]> = [
  ["bold", "**mot**", "bold"],
  ["italic", "*mot*", "italic"],
  ["underline", "__mot__", "underline"],
  ["strike", "~~mot~~", "strike"],
  ["code", "`mot`", "code"],
  ["spoiler", "||mot||", "spoiler"],
];

test("each inline mark wraps the selection, keeps it selected and is undone by a second press", () => {
  for (const [mark, wrapped, kind] of INLINE) {
    const once = run("un mot ici", 3, 6, mark);
    assert.equal(once.value, `un ${wrapped} ici`, mark);
    assert.equal(once.value.slice(once.start, once.end), "mot", mark);
    assert.equal(markActive(once.value, once.start, once.end, mark), true, mark);
    assert.equal(firstInline(wrapped)?.kind, kind, mark);
    const twice = run(once.value, once.start, once.end, mark);
    assert.deepEqual(twice, { value: "un mot ici", start: 3, end: 6 }, mark);
  }
});

test("a selection that already holds its markers is unwrapped from inside", () => {
  const inside = run("un **mot** ici", 3, 10, "bold");
  assert.equal(inside.value, "un mot ici");
  assert.equal(inside.value.slice(inside.start, inside.end), "mot");
  const spaced = run("un  mot  ici", 2, 9, "italic");
  assert.equal(spaced.value, "un  *mot*  ici");
});

test("bold and italic stack without eating each other", () => {
  const bold = run("mot", 0, 3, "bold");
  const both = run(bold.value, bold.start, bold.end, "italic");
  assert.equal(both.value, "***mot***");
  assert.equal(markActive(both.value, both.start, both.end, "bold"), true);
  assert.equal(markActive(both.value, both.start, both.end, "italic"), true);
  const noBold = run(both.value, both.start, both.end, "bold");
  assert.equal(noBold.value, "*mot*");
  assert.equal(markActive(noBold.value, noBold.start, noBold.end, "italic"), true);
  assert.equal(markActive(noBold.value, noBold.start, noBold.end, "bold"), false);
});

test("a mark that ends with the bold around it renders inside it, announcement titles included", () => {
  const stacked = firstInline("***mot***");
  assert.equal(stacked?.kind, "bold");
  assert.equal(stacked !== undefined && stacked.kind === "bold" ? stacked.children[0]?.kind : null, "italic");
  const nested = run("**un mot**", 5, 8, "italic");
  assert.equal(nested.value, "**un *mot***");
  const outer = firstInline(nested.value);
  assert.ok(outer !== undefined && outer.kind === "bold");
  assert.deepEqual(
    outer.kind === "bold" ? outer.children.map((child) => child.kind) : [],
    ["text", "italic"],
  );
  const title = run("un mot", 3, 6, "italic");
  const announced = firstInline(`**[Info] ${title.value}**`);
  assert.ok(announced !== undefined && announced.kind === "bold");
  assert.equal(announced.kind === "bold" ? announced.children.at(-1)?.kind : null, "italic");
  const pair = parseMessage("**gras** et **encore**", PLAIN_CONTEXT).blocks[0];
  assert.deepEqual(pair !== undefined && pair.kind === "paragraph" ? pair.children.map((child) => child.kind) : [], ["bold", "text", "bold"]);
});

function outline(node: InlineNode): string {
  if (node.kind === "text") {
    return node.text;
  }
  if (node.kind === "code") {
    return `code(${node.text})`;
  }
  return "children" in node ? `${node.kind}(${node.children.map(outline).join("")})` : node.kind;
}

function shape(content: string): string {
  const block = parseMessage(content, PLAIN_CONTEXT).blocks[0];
  return block !== undefined && block.kind === "paragraph" ? block.children.map(outline).join("") : "";
}

test("strings whose markers all rendered before keep exactly their rendering", () => {
  const plain = (text: string) => [{ kind: "paragraph", children: [{ kind: "text", text }] }];
  for (const run of ["*****", "f*****", "**********", "__________", "~~~~~", "|||||", "|".repeat(4000), "*".repeat(4000)]) {
    const parsed = parseMessage(run, PLAIN_CONTEXT);
    assert.deepEqual(parsed.blocks, plain(run), run.slice(0, 12));
    assert.equal(parsed.spoilers, 0);
  }
  const kept: ReadonlyArray<[string, string]> = [
    ["**a****b**", "bold(a)bold(b)"],
    ["**gras***", "bold(gras)*"],
    ["**2 * 3***", "bold(2 * 3)*"],
    ["**a \\* b***", "bold(a * b)*"],
    ["**`*` x***", "bold(code(*) x)*"],
    ["***a* ***a*", "bold(italic(a) )italic(a)"],
    ["***a*a***a*", "bold(italic(a)a)italic(a)"],
    ["*a**b**c*", "italic(a)italic(b)italic(c)"],
    ["*a **b* c**", "*a bold(b* c)"],
    ["*a* **b**", "italic(a) bold(b)"],
  ];
  for (const [content, expected] of kept) {
    assert.equal(shape(content), expected, content);
  }
});

test("an italic around a bold and a bold around an italic both render, wherever the inner mark sits", () => {
  assert.equal(shape("*un **mot** ici*"), "italic(un bold(mot) ici)");
  assert.equal(shape("*un mot **ici***"), "italic(un mot bold(ici))");
  assert.equal(shape("***un** mot ici*"), "italic(bold(un) mot ici)");
  assert.equal(shape("**un *mot***"), "bold(un italic(mot))");
  assert.equal(shape("***un*** mot ici"), "bold(italic(un)) mot ici");
  const wrapping: readonly MarkId[] = ["bold", "italic", "underline", "strike", "spoiler"];
  const inner: readonly MarkId[] = [...wrapping, "code"];
  const leaked = (content: string) => /[*_~|`]/.test(shape(content).replace(/code\([^)]*\)/g, "").replace(/[a-z]+\(/g, "(").replace(/[()]/g, ""));
  for (const outer of wrapping) {
    for (const mark of inner) {
      if (mark === outer) {
        continue;
      }
      for (const [start, end] of [[0, 2], [3, 6], [7, 10]]) {
        const first = run("un mot ici", start, end, mark);
        const inside = run(first.value, 0, first.value.length, outer);
        const kept = run(first.value, first.start, first.end, outer);
        const wide = run("un mot ici", 0, 10, outer);
        const offset = wide.start;
        const later = run(wide.value, start + offset, end + offset, mark);
        const cases = mark === "code" ? [inside.value, later.value] : [inside.value, kept.value, later.value];
        for (const content of cases) {
          const drawn = shape(content);
          assert.ok(drawn.includes(`${outer}(`) && drawn.includes(`${mark}(`), `${content} => ${drawn}`);
          assert.equal(leaked(content), false, `${content} => ${drawn}`);
        }
      }
    }
  }
});

test("plain excerpts drop every nested mark the bar can produce, announcement titles included", () => {
  assert.equal(plainExcerpt("**[Information] Coupure *prévue***"), "[Information] Coupure prévue");
  assert.equal(plainExcerpt("**[Avertissement] Maintenance __ce soir__ ~~demain~~**"), "[Avertissement] Maintenance ce soir demain");
  assert.equal(plainExcerpt("*un **mot** ici*"), "un mot ici");
  assert.equal(plainExcerpt("__un ~~mot **fort**~~__"), "un mot fort");
  assert.equal(plainExcerpt("salut ux_alice et __bob__"), "salut ux_alice et bob");
});

test("an empty selection inserts a pair of markers with the caret between them", () => {
  const edit = toggleMark("abc", 3, 3, "spoiler");
  assert.deepEqual(apply("abc", edit), { value: "abc||||", start: 5, end: 5 });
});

test("line marks toggle prefixes on every selected line and the renderer reads them", () => {
  const quoted = run("un\ndeux\n\ntrois", 0, 13, "quote");
  assert.equal(quoted.value, "> un\n> deux\n\n> trois");
  assert.equal(parseMessage(quoted.value, PLAIN_CONTEXT).blocks[0]?.kind, "quote");
  assert.equal(run(quoted.value, quoted.start, quoted.end, "quote").value, "un\ndeux\n\ntrois");
  const heading = run("# déjà titre", 3, 5, "heading2");
  assert.equal(heading.value, "## déjà titre");
  const block = parseMessage(heading.value, PLAIN_CONTEXT).blocks[0];
  assert.equal(block?.kind === "heading" ? block.level : 0, 2);
  const small = run("petit", 0, 5, "subtext");
  assert.equal(small.value, "-# petit");
  assert.equal(parseMessage(small.value, PLAIN_CONTEXT).blocks[0]?.kind, "subtext");
});

test("the code block mark fences the selected lines and removes the fence again", () => {
  const fenced = run("a\nlet x = 1;\nb", 2, 12, "codeblock");
  assert.equal(fenced.value, "a\n```\nlet x = 1;\n```\nb");
  assert.equal(fenced.value.slice(fenced.start, fenced.end), "let x = 1;");
  assert.ok(parseMessage(fenced.value, PLAIN_CONTEXT).blocks.some((block) => block.kind === "codeblock"));
  assert.equal(markActive(fenced.value, 2, fenced.value.length - 2, "codeblock"), true);
  assert.equal(run(fenced.value, 2, fenced.value.length - 2, "codeblock").value, "a\nlet x = 1;\nb");
});

test("every mark has a French label, bios keep the marks their renderer draws", () => {
  for (const info of Object.values(MARK_INFO)) {
    assert.ok(info.label.length > 0);
  }
  assert.deepEqual([...BIO_MARKS], ["bold", "italic", "underline", "strike", "code"]);
  assert.deepEqual(bioSegments("__souligné__ **gras**").slice(0, 3), [
    { kind: "underline", text: "souligné" },
    { kind: "text", text: " " },
    { kind: "bold", text: "gras" },
  ]);
});

test("bios are clipped on segments without breaking a mark", () => {
  const long = bioSegments(`**${"a".repeat(20)}** suite`);
  const clipped = clipBioSegments(long, 10);
  assert.equal(clipped.clipped, true);
  assert.deepEqual(clipped.segments, [{ kind: "bold", text: `${"a".repeat(9)}…` }]);
  assert.deepEqual(clipBioSegments(bioSegments("court"), 10), { segments: [{ kind: "text", text: "court" }], clipped: false });
  const linked = clipBioSegments(bioSegments("voir https://rcord.example.org/une-page-longue"), 8);
  assert.equal(linked.segments.at(-1)?.kind, "text");
});

test("masked links follow the renderer rules and are refused otherwise", () => {
  assert.equal(cleanLinkUrl(" https://rcord.example.org/a?b=1 "), "https://rcord.example.org/a?b=1");
  for (const bad of ["http://rcord.example.org", "javascript:alert(1)", "https://a b", "https://x/(y)", `https://x/${"a".repeat(2050)}`, ""]) {
    assert.equal(cleanLinkUrl(bad), null, bad);
  }
  assert.equal(cleanLinkLabel("  la   page  "), "la page");
  assert.equal(cleanLinkLabel("[x]"), null);
  assert.equal(cleanLinkLabel("é".repeat(257)), null);
  const edit = linkEdit(0, 3, "la page", "https://rcord.example.org/doc");
  assert.ok(edit !== null);
  const node = firstInline(edit.insert);
  assert.deepEqual(node, { kind: "link", url: "https://rcord.example.org/doc", text: "la page", masked: true });
  assert.equal(linkEdit(0, 0, "x", "http://insecure.example.org"), null);
});

test("pasting an address over a selection makes a masked link, other pastes stay plain", () => {
  const value = "lisez la doc demain";
  const edit = pastedLink(value, 9, 12, "https://rcord.example.org/doc");
  assert.ok(edit !== null);
  const after = apply(value, edit);
  assert.equal(after.value, "lisez la [doc](https://rcord.example.org/doc) demain");
  assert.equal(after.start, after.end);
  assert.equal(pastedLink(value, 9, 9, "https://rcord.example.org/doc"), null);
  assert.equal(pastedLink(value, 9, 12, "pas une adresse"), null);
  assert.equal(pastedLink("https://a.example.org", 0, 21, "https://b.example.org"), null);
  assert.equal(pastedLink("un\ndeux", 0, 7, "https://b.example.org"), null);
});

test("each toggle, link and pasted address is one history step that undoes and redoes exactly", () => {
  const states: string[] = ["lisez la doc demain"];
  const steps: Array<{ edit: TextEdit; removed: string }> = [];
  const record = (edit: TextEdit | null): void => {
    assert.ok(edit !== null);
    const current = states[states.length - 1];
    steps.push({ edit, removed: current.slice(edit.from, edit.to) });
    states.push(apply(current, edit).value);
  };
  record(toggleMark(states[0], 9, 12, "bold"));
  record(toggleMark(states[1], 11, 14, "italic"));
  record(linkEdit(12, 15, "doc", "https://rcord.example.org/doc"));
  const fourth = states[3];
  record(pastedLink(fourth, fourth.indexOf("demain"), fourth.indexOf("demain") + 6, "https://rcord.example.org/demain"));
  record(toggleMark(states[4], 0, 5, "code"));
  assert.equal(
    states[5],
    "`lisez` la ***[doc](https://rcord.example.org/doc)*** [demain](https://rcord.example.org/demain)",
  );
  let value = states[5];
  for (let index = steps.length - 1; index >= 0; index -= 1) {
    const { edit, removed } = steps[index];
    value = value.slice(0, edit.from) + removed + value.slice(edit.from + edit.insert.length);
    assert.equal(value, states[index]);
  }
  for (let index = 0; index < steps.length; index += 1) {
    value = apply(value, steps[index].edit).value;
    assert.equal(value, states[index + 1]);
  }
});

const READ = (content: string) => parseMessage(content, PLAIN_CONTEXT);

test("pasting as plain text escapes every mark the renderer would read", () => {
  const raw = "**gras** _it_ ~~b~~ ||s|| `c` [l](https://x.example.org)\n> cite\n# titre\n-# sous\n@everyone <@1>";
  const literal = literalText(raw, READ);
  const parsed = parseMessage(literal, PLAIN_CONTEXT);
  assert.equal(parsed.spoilers, 0);
  assert.ok(parsed.blocks.every((block) => block.kind === "paragraph"));
  for (const block of parsed.blocks) {
    if (block.kind === "paragraph") {
      assert.ok(
        block.children.every((node) => node.kind === "text" || (node.kind === "link" && node.masked !== true)),
        JSON.stringify(block.children),
      );
    }
  }
  assert.equal(literalText("voir https://x.example.org/a_b_c", READ), "voir https://x.example.org/a_b_c");
  assert.equal(literalText("a\r\nb", READ), "a\nb");
  const edit = literalEdit(2, 4, "*x*", READ);
  assert.deepEqual(edit, { from: 2, to: 4, insert: "\\*x\\*", selectStart: 7, selectEnd: 7 });
});

test("a mention token pasted as plain text reads as text and leaves nothing the server would resolve", () => {
  for (const raw of ["<@123>", "<@&456>", "salut <@&1> et <@7>", "\\<@7>", "<@everyone>", "@here", "\\@everyone"]) {
    const literal = literalText(raw, READ);
    assert.ok(!literal.includes("<@"), literal);
    assert.ok(!/(^|[^\\])@/.test(literal), literal);
    const parsed = parseMessage(literal, PLAIN_CONTEXT);
    const shown = parsed.blocks
      .map((block) => (block.kind === "codeblock" ? block.text : block.children.map((node) => (node.kind === "text" ? node.text : `[${node.kind}]`)).join("")))
      .join("\n");
    assert.equal(shown, raw, literal);
    assert.equal(parsed.mentionsSelf, false);
  }
  assert.equal(literalText("<@123>", READ), "<\\@123>");
  assert.equal(literalText("@everyone", READ), "\\@everyone");
});

test("shortcuts map to marks, bios and one-line fields only get the marks they render, Ctrl+Maj+V is plain paste", () => {
  assert.equal(formatShortcut(press("b"), "message"), "bold");
  assert.equal(formatShortcut(press("I"), "message"), "italic");
  assert.equal(formatShortcut(press("u"), "message"), "underline");
  assert.equal(formatShortcut(press("e"), "message"), "code");
  assert.equal(formatShortcut(press("k"), "message"), "link");
  assert.equal(formatShortcut(press("X", { shift: true }), "message"), "strike");
  assert.equal(formatShortcut(press("S", { shift: true }), "message"), "spoiler");
  assert.equal(formatShortcut(press("E", { shift: true }), "message"), "codeblock");
  assert.equal(formatShortcut(press(">", { shift: true, code: "Period" }), "message"), "quote");
  assert.equal(formatShortcut(press(".", { shift: true }), "message"), "quote");
  assert.equal(formatShortcut(press("b", { alt: true }), "message"), null);
  assert.equal(formatShortcut(press("b", { ctrl: false }), "message"), null);
  assert.equal(formatShortcut(press("k"), "bio"), null);
  assert.equal(formatShortcut(press("S", { shift: true }), "bio"), null);
  assert.equal(formatShortcut(press("X", { shift: true }), "bio"), "strike");
  assert.equal(formatShortcut(press("k"), "inline"), "link");
  assert.equal(formatShortcut(press("S", { shift: true }), "inline"), "spoiler");
  assert.equal(formatShortcut(press("E", { shift: true }), "inline"), null);
  assert.equal(formatShortcut(press(".", { shift: true }), "inline"), null);
  assert.deepEqual([...INLINE_MARKS], ["bold", "italic", "underline", "strike", "code", "spoiler"]);
  assert.equal(formatShortcut(press("b"), "title"), null);
  assert.equal(formatShortcut(press("i"), "title"), "italic");
  assert.equal(formatShortcut(press("k"), "title"), "link");
  assert.equal(formatShortcut(press("E", { shift: true }), "title"), null);
  assert.deepEqual([...TITLE_MARKS], ["italic", "underline", "strike", "code", "spoiler"]);
  assert.equal(literalPastePress(press("V", { shift: true })), true);
  assert.equal(literalPastePress(press("v")), false);
  assert.equal(shownKeys("Ctrl+Maj+X", true), "Cmd+Maj+X");
  assert.equal(shownKeys("Ctrl+B", false), "Ctrl+B");
});

test("the bar stays inside the screen, above a selection on desktop and below it on touch", () => {
  const field = { left: 0, top: 600, right: 390, bottom: 700, width: 390, height: 100, x: 0, y: 600 } as DOMRect;
  const caret = { x: 380, y: 620, height: 20 };
  const bar = { width: 300, height: 44 };
  const desktop = placeBar(field, caret, caret, bar, { width: 390, height: 844 }, false);
  assert.equal(desktop.below, false);
  assert.ok(desktop.left >= 16 && desktop.left + bar.width <= 390 - 16);
  assert.ok(desktop.top + bar.height <= 620);
  const touch = placeBar(field, caret, caret, bar, { width: 390, height: 844 }, true);
  assert.equal(touch.below, true);
  assert.ok(touch.top >= 640);
  const cramped = placeBar(field, { x: 10, y: 5, height: 20 }, { x: 10, y: 5, height: 20 }, bar, { width: 1280, height: 720 }, false);
  assert.ok(cramped.top >= 8);
  assert.equal(clampNumber(5, 10, 3), 10);
});

function summary(emoji: string, normal: number, burst: number, me = false, meBurst = false): ReactionSummary {
  return { emoji, count: normal + burst, count_details: { normal, burst }, me, me_burst: meBurst };
}

test("normal and super reactions of one emoji coexist and count apart", () => {
  const list = [summary("🔥", 2, 1, true, false)];
  assert.deepEqual(reactionChips(list), [
    { emoji: "🔥", burst: true, count: 1, mine: false },
    { emoji: "🔥", burst: false, count: 2, mine: true },
  ]);
  const added = withReactionKind(list, "🔥", true, true, true);
  assert.deepEqual(added[0], summary("🔥", 2, 2, true, true));
  assert.equal(holdsReaction(added, "🔥", true), true);
  assert.deepEqual(withReactionKind(added, "🔥", true, true, true), added);
  const removed = withReactionKind(added, "🔥", false, false, true);
  assert.deepEqual(removed[0], summary("🔥", 1, 2, false, true));
  const gone = withReactionKind([summary("👍", 0, 1, false, true)], "👍", true, false, true);
  assert.deepEqual(gone, []);
  const fresh = withReactionKind(undefined, "🎉", true, true, false);
  assert.deepEqual(fresh, [summary("🎉", 0, 1, false, false)]);
  assert.deepEqual(kindsOf({ emoji: "a", count: 4, me: false }), { normal: 4, burst: 0 });
  assert.notEqual(chipKey("🔥", true), chipKey("🔥", false));
});

function quota(extra: Partial<SuperReactionQuota>): SuperReactionQuota {
  return { limit: 20, used: 3, remaining: 17, scope: "instance", reset_at: null, instance_limit: 20, guild_limit: null, ...extra };
}

test("the super reaction quota is spelled out, including the cap and a disabled server", () => {
  assert.equal(quotaLine(quota({}), null), "17 restantes sur 20 cette heure");
  assert.equal(quotaLine(quota({ remaining: 1 }), null), "1 restante sur 20 cette heure");
  assert.equal(quotaLine(quota({ remaining: 0, used: 20 }), "14:05"), "Limite atteinte, prochaine vers 14:05");
  assert.equal(quotaLine(quota({ limit: 0, remaining: 0, scope: "guild", guild_limit: 0 }), null), "Désactivées sur ce serveur");
  assert.equal(superDisabled(quota({ limit: 0 })), true);
  assert.equal(
    limitText(quota({ limit: 2, remaining: 0, scope: "guild" }), "09:30"),
    "Vous avez atteint la limite de 2 Super Réactions par heure sur ce serveur. Prochaine possible vers 09:30.",
  );
  assert.match(limitText(null, null), /limite horaire de Super Réactions/);
});

test("the accent colour comes from the emoji pixels with a stable fallback", () => {
  assert.equal(fallbackColor("🔥"), fallbackColor("🔥"));
  assert.match(fallbackColor("🔥"), /^#[0-9a-f]{6}$/);
  const red = new Uint8ClampedArray([230, 20, 20, 255, 230, 20, 20, 255, 0, 0, 0, 0]);
  const color = dominantColor(red);
  assert.ok(color !== null);
  assert.ok(Number.parseInt(color.slice(1, 3), 16) > Number.parseInt(color.slice(3, 5), 16));
  assert.equal(dominantColor(new Uint8ClampedArray([0, 0, 0, 0])), null);
});

test("a shift-clicked GIF joins the message instead of leaving at once", () => {
  assert.equal(gifChoice(false, true, true), "send");
  assert.equal(gifChoice(true, true, true), "attach");
  assert.equal(gifChoice(true, true, false), "full");
  assert.equal(gifChoice(true, false, true), "unsupported");
  assert.match(GIF_REFUSALS.full, /nombre maximal de pièces jointes/);
  assert.equal(tileKeyAction({ key: "Enter", shift: true }), "attach");
  assert.equal(tileKeyAction({ key: "Enter", shift: false }), null);
  assert.equal(tileKeyAction({ key: "ContextMenu", shift: false }), "menu");
  assert.equal(tileKeyAction({ key: "F10", shift: true }), "menu");
  assert.match(gifTileTitle("Chat", true, false), /Maj\+clic pour l'ajouter au message/);
  assert.match(gifTileTitle("Chat", true, true), /appui long/);
  assert.equal(gifTileTitle("Chat", false, false), "Chat");
});

test("the composer hands a shift-clicked GIF to its pending uploads and every Markdown field gets the bar", () => {
  const read = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");
  const composer = read("../src/components/Composer.svelte");
  assert.match(composer, /onattach=\{\(file: File\) => \{\s*addFiles\(\[file\]\);/);
  assert.match(composer, /canQueue=\{uploads\.length < ATTACHMENTS_PER_MESSAGE\}/);
  const fields: ReadonlyArray<[string, string]> = [
    ["../src/components/Composer.svelte", "use:formatField\n"],
    ["../src/components/MessageEditor.svelte", "use:formatField\n"],
    ["../src/components/ScheduledDrawer.svelte", "use:formatField\n"],
    ["../src/components/ForumView.svelte", "use:formatField\n"],
    ["../src/components/MediaGalleryView.svelte", "use:formatField\n"],
    ["../src/components/admin/SystemAnnouncements.svelte", "use:formatField "],
    ["../src/components/admin/SystemAnnouncements.svelte", '<input use:formatField={{ title: true }} class="ui-field" type="text" maxlength={TITLE_MAX + 20} bind:value={title} data-testid="announce-title" />'],
    ["../src/components/admin/SystemAnnouncements.svelte", "<EmbedMarkdown text={entry.title} context={PLAIN_CONTEXT} inline />"],
    ["../src/components/settings/ProfilesSettings.svelte", "use:formatField={{ bio: true }}"],
    ["../src/components/GuildProfileSettings.svelte", "use:formatField={{ bio: true }}"],
    ["../src/components/MemberPopout.svelte", "use:formatField={{ inline: true }}\n          class=\"dm-field\""],
  ];
  for (const [path, marker] of fields) {
    assert.ok(read(path).replace(/\r\n/g, "\n").includes(marker), path);
  }
  const composerSource = read("../src/components/Composer.svelte").replace(/\r\n/g, "\n");
  assert.ok(composerSource.includes('const PHONE_QUERY = "(max-width: 767px)";') && composerSource.includes("const COMPACT_WIDTH = 660;"));
  assert.ok(composerSource.includes("const narrow = phone.matches || width <= COMPACT_WIDTH;\n      compact = narrow;") && composerSource.includes("class:compact"));
  assert.ok(composerSource.includes(".compact .more {\n    display: inline-flex;") && composerSource.includes(".compact .extras.open {\n    display: flex;"));
  assert.ok(!composerSource.includes("container-type") && !composerSource.includes("container: composer"));
  const automations = read("../src/components/guild/GuildAutomations.svelte");
  assert.equal(automations.match(/use:formatField /g)?.length, 2);
  assert.equal(automations.match(/<input use:formatField=\{\{ inline: true \}\}[^>]*automation-action-title-/g)?.length, 1);
});

test("Escape in the scheduled message editor cancels the edit, not the drawer, and focus comes back", () => {
  const drawer = readFileSync(new URL("../src/components/ScheduledDrawer.svelte", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  assert.ok(drawer.includes("use:escapeLayer={dismiss}"));
  assert.ok(drawer.includes("if (editing !== null && editField !== undefined && document.activeElement === editField) {\n      void endEdit(editing);"));
  assert.ok(drawer.includes("bind:this={editField}") && drawer.includes("await tick();\n    editField?.focus();"));
  assert.ok(drawer.includes('[data-entry="${id}"] [data-testid="scheduled-edit"]'));
  assert.ok(!/function onEditKey[\s\S]*?"Escape"[\s\S]*?\n  \}/.test(drawer));
});

test("the bar follows its field when the field moves, and the server limit text agrees in number", () => {
  const bar = readFileSync(new URL("../src/components/FormatBar.svelte", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  assert.ok(bar.includes("if (box.top !== anchor.top || box.left !== anchor.left || box.width !== anchor.width) {\n        anchor = box;\n        void place();"));
  assert.ok(bar.includes("frame = requestAnimationFrame(follow);") && bar.includes("cancelAnimationFrame(frame);"));
  const setting = readFileSync(new URL("../src/components/GuildSuperReactions.svelte", import.meta.url), "utf8");
  assert.ok(setting.includes('{setting.instance_limit} Super Réaction{setting.instance_limit > 1 ? "s" : ""} par heure'));
});

test("the reactions window lets you remove your own reaction of the shown kind, and names its kinds with their totals", () => {
  const alice = { id: "10", username: "alice" } as ReactionUsers["users"][number];
  const bob = { id: "11", username: "bob" } as ReactionUsers["users"][number];
  const listed: ReactionUsers[] = [
    { emoji: "🔥", count: 2, users: [alice, bob], burst: false },
    { emoji: "🔥", count: 1, users: [bob], burst: true },
    { emoji: "🎉", count: 1, users: [bob], burst: false },
  ];
  assert.deepEqual(withoutReactor(listed, "🔥", true, "11"), [listed[0], listed[2]]);
  assert.deepEqual(withoutReactor(listed, "🔥", false, "11"), [{ emoji: "🔥", count: 1, users: [alice], burst: false }, listed[1], listed[2]]);
  assert.deepEqual(withoutReactor(listed, "🎉", false, "10"), listed);
  const modal = readFileSync(new URL("../src/components/ReactionDetailsModal.svelte", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  assert.match(modal, /\{#if user\.id === selfId && current !== null\}/);
  assert.match(modal, /data-testid="reaction-remove-mine"/);
  assert.match(modal, /removeOwnReaction\(place, messageId, emoji, burst\)/);
  assert.match(modal, /\{#if superTotal > 0 \|\| superKind\}/);
  assert.match(modal, /Super Réactions\s*<span class="count">\{superTotal\}<\/span>/);
  const actions = readFileSync(new URL("../src/lib/chatActions.ts", import.meta.url), "utf8");
  assert.match(actions, /reactions\/\$\{encodeURIComponent\(emoji\)\}\$\{burst \? "\?burst=true" : ""\}/);
});

test("archives say which reactions were super reactions", () => {
  const message: ArchiveMessage = {
    id: "4194304002",
    author: "alice",
    content: "bravo",
    edited: false,
    pinned: false,
    reply: null,
    replyMissing: false,
    attachments: [],
    reactions: [
      { emoji: "🔥", count: 2, burst: true },
      { emoji: "🔥", count: 1 },
    ],
    spoiler: false,
  };
  assert.match(markdownMessages([message]), /Réactions : 🔥 2 en Super Réactions · 🔥 1/);
  assert.match(htmlMessages([message]), /<span class="super" title="Super Réaction">🔥 2 en Super Réactions<\/span>/);
});
