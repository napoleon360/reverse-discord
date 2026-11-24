import assert from "node:assert/strict";
import { test } from "node:test";
import { PLAIN_CONTEXT, parseMessage, plainExcerpt } from "../src/lib/markdown.ts";
import type { InlineNode } from "../src/lib/markdown.ts";
import {
  LANGUAGE_ALIASES,
  LANGUAGE_LABELS,
  highlight,
  languageLabel,
  resolveLanguage,
} from "../src/lib/highlight.ts";
import type { CodeLanguage, CodeToken } from "../src/lib/highlight.ts";
import {
  EMBED_IMAGE_MAX_BYTES,
  archiveExcerpt,
  archiveFilename,
  attachmentReference,
  contentHtml,
  createEmbedBudget,
  escapeHtml,
  htmlArchive,
  markdownArchive,
  sizeLabel,
  slug,
  snowflakeTime,
  utcStamp,
} from "../src/lib/archiveExport.ts";
import type { ArchiveMessage, ArchiveMeta } from "../src/lib/archiveExport.ts";
import {
  FORWARD_CONTENT_MAX,
  FORWARD_FILES_MAX,
  escapeMarkdown,
  forwardContent,
  planForward,
} from "../src/lib/notesForward.ts";
import {
  EVENT_REMINDER_LEAD_SECS,
  eventReminderAt,
  readEventReminder,
  reminderHeadline,
  startsInLabel,
} from "../src/lib/socialView.ts";
import type { GuildEvent } from "../src/lib/socialView.ts";
import { normalizeChat } from "../src/lib/displayPrefs.ts";
import type { Attachment } from "../src/lib/api.ts";

function joined(tokens: readonly CodeToken[]): string {
  return tokens.map((token) => token.text).join("");
}

function kinds(tokens: readonly CodeToken[], kind: CodeToken["kind"]): string[] {
  return tokens.filter((token) => token.kind === kind).map((token) => token.text.trim());
}

function spoilers(nodes: readonly InlineNode[]): InlineNode[] {
  return nodes.flatMap((node) =>
    node.kind === "spoiler" ? [node] : "children" in node ? spoilers(node.children) : [],
  );
}

const SAMPLES: Readonly<Record<CodeLanguage, string>> = {
  rust: `#[derive(Debug)]\nstruct Note<'a> { text: &'a str }\nfn main() {\n    let n = 0x1F_u8; // compteur\n    println!("{}", 'x');\n}`,
  ts: `@Component\ninterface User { id: string }\nconst f = async (u: User): Promise<void> => { await save(\`id \${u.id}\`); };`,
  js: `/* bloc */\nconst total = items.reduce((a, b) => a + b, 0) ?? null;\nconsole.log('ok', 3.14e2);`,
  python: `@decorator\ndef greet(name: str) -> None:\n    """doc"""\n    print(f"bonjour {name}")  # salut\n    return None`,
  html: `<!DOCTYPE html>\n<!-- commentaire -->\n<div class="card" data-id='4'>Texte &amp; plus</div>`,
  css: `/* thème */\n.card:hover > a { color: #5865f2; margin: 4px 0.5rem !important; --accent: red; }\n@media (max-width: 600px) { .card { display: none } }`,
  json: `{ "name": "rcord", "version": 28, "tags": ["chat", true, null], "ratio": -1.5e3 }`,
  sql: `-- requête\nSELECT id, COUNT(*) FROM messages WHERE content LIKE '%l''été%' AND id > ? GROUP BY id;`,
  bash: `#!/bin/bash\nexport NAME="rcord" # nom\nif [ -n "$NAME" ]; then echo \${NAME} --verbose; fi`,
  c: `#include <stdio.h>\nint main(void) {\n  printf("%d\\n", 42); /* fin */\n  return 0;\n}`,
  cpp: `#include <vector>\ntemplate <typename T> class Box { public: std::vector<T> items; };\nauto value = nullptr;`,
  markdown: `# Titre\n> citation\n- élément **gras** et *italique*\n1. \`code\` [lien](https://rcord.example)\n\`\`\`rust`,
};

test("spoilers are parsed as their own nodes, counted, kept out of excerpts and hide link previews", () => {
  const parsed = parseMessage("début ||fin du film|| et ||**caché** aussi|| https://example.org", PLAIN_CONTEXT);
  const found = spoilers(parsed.blocks.flatMap((block) => (block.kind === "codeblock" ? [] : block.children)));
  assert.equal(parsed.spoilers, 2);
  assert.equal(found.length, 2);
  assert.deepEqual(
    found.map((node) => (node.kind === "spoiler" ? node.id : -1)),
    [1, 2],
  );
  assert.equal(plainExcerpt("voici ||le secret|| final"), "voici [spoiler] final");
  const code = parseMessage("```\n||pas un spoiler||\n```", PLAIN_CONTEXT);
  assert.equal(code.spoilers, 0);
  assert.equal(code.blocks[0].kind, "codeblock");
  assert.equal(parseMessage("|| ||", PLAIN_CONTEXT).spoilers, 0);
  assert.equal(parseMessage("\\||pas caché||", PLAIN_CONTEXT).spoilers, 0);
});

test("the spoiler display setting accepts click, hover, never and always only", () => {
  assert.equal(normalizeChat({ spoilers: "never" }).spoilers, "never");
  assert.equal(normalizeChat({ spoilers: "always" }).spoilers, "always");
  assert.equal(normalizeChat({ spoilers: "hover" }).spoilers, "hover");
  assert.equal(normalizeChat({ spoilers: "parfois" }).spoilers, "click");
  assert.equal(normalizeChat({}).spoilers, "click");
});

test("languages resolve through their aliases and unknown fences keep their own label", () => {
  assert.equal(resolveLanguage("RS"), "rust");
  assert.equal(resolveLanguage(" typescript "), "ts");
  assert.equal(resolveLanguage("c++"), "cpp");
  assert.equal(resolveLanguage("sh"), "bash");
  assert.equal(resolveLanguage("md"), "markdown");
  assert.equal(resolveLanguage("brainfuck"), null);
  assert.equal(resolveLanguage(null), null);
  assert.equal(languageLabel("py"), "Python");
  assert.equal(languageLabel("brainfuck"), "brainfuck");
  assert.equal(languageLabel(null), "Texte");
  assert.equal(languageLabel("  "), "Texte");
  for (const language of Object.values(LANGUAGE_ALIASES)) {
    assert.ok(LANGUAGE_LABELS[language] !== undefined, language);
  }
});

test("highlighting never changes the code: tokens concatenate back to the input for every language and alias", () => {
  for (const [alias, language] of Object.entries(LANGUAGE_ALIASES)) {
    const sample = SAMPLES[language];
    const tokens = highlight(sample, resolveLanguage(alias));
    assert.equal(joined(tokens), sample, alias);
    assert.ok(tokens.every((token) => token.text !== ""), alias);
    for (let index = 1; index < tokens.length; index += 1) {
      assert.notEqual(tokens[index].kind, tokens[index - 1].kind, `${alias} merges neighbours`);
    }
  }
  const odd = "ünïcodé 😀 \u0000 \t\r\n`'\"\\";
  for (const language of Object.keys(LANGUAGE_LABELS) as CodeLanguage[]) {
    assert.equal(joined(highlight(odd, language)), odd, language);
    assert.equal(joined(highlight(SAMPLES[language].slice(0, 7), language)), SAMPLES[language].slice(0, 7));
  }
  assert.deepEqual(highlight("let x = 1;", null), [{ kind: "plain", text: "let x = 1;" }]);
  assert.deepEqual(highlight("", "rust"), []);
  const huge = "a".repeat(20_001);
  assert.deepEqual(highlight(huge, "js"), [{ kind: "plain", text: huge }]);
});

test("each grammar recognises its keywords, strings, comments, numbers and calls", () => {
  const rust = highlight(SAMPLES.rust, "rust");
  assert.ok(kinds(rust, "keyword").includes("struct"));
  assert.ok(kinds(rust, "keyword").some((text) => text.includes("fn")));
  assert.ok(kinds(rust, "builtin").includes("println!"));
  assert.ok(kinds(rust, "meta").includes("#[derive(Debug)]"));
  assert.ok(kinds(rust, "comment").includes("// compteur"));
  assert.ok(kinds(rust, "number").includes("0x1F_u8"));
  assert.ok(kinds(rust, "string").includes("\"{}\""));
  assert.ok(kinds(rust, "type").includes("Note"));
  const ts = highlight(SAMPLES.ts, "ts");
  assert.ok(kinds(ts, "keyword").includes("interface"));
  assert.ok(kinds(ts, "meta").includes("@Component"));
  assert.ok(kinds(ts, "string").some((text) => text.startsWith("`id")));
  assert.ok(kinds(ts, "function").includes("save"));
  const python = highlight(SAMPLES.python, "python");
  assert.ok(kinds(python, "keyword").includes("def"));
  assert.ok(kinds(python, "string").includes('"""doc"""'));
  assert.ok(kinds(python, "string").includes('f"bonjour {name}"'));
  assert.ok(kinds(python, "comment").includes("# salut"));
  const sql = highlight(SAMPLES.sql, "sql");
  assert.ok(kinds(sql, "keyword").includes("SELECT"));
  assert.ok(kinds(sql, "string").includes("'%l''été%'"));
  assert.ok(kinds(sql, "comment").includes("-- requête"));
  const json = highlight(SAMPLES.json, "json");
  assert.ok(kinds(json, "property").includes('"name"'));
  assert.ok(kinds(json, "string").includes('"rcord"'));
  assert.ok(kinds(json, "number").includes("-1.5e3"));
  const bash = highlight(SAMPLES.bash, "bash");
  assert.ok(kinds(bash, "variable").includes("${NAME}"));
  assert.ok(kinds(bash, "attr").includes("--verbose"));
  assert.ok(kinds(bash, "comment").includes("# nom"));
  assert.ok(kinds(bash, "builtin").includes("echo"));
  const html = highlight(SAMPLES.html, "html");
  assert.ok(kinds(html, "tag").includes("<div"));
  assert.ok(kinds(html, "attr").includes("class"));
  assert.ok(kinds(html, "builtin").includes("&amp;"));
  const css = highlight(SAMPLES.css, "css");
  assert.ok(kinds(css, "number").includes("#5865f2"));
  assert.ok(kinds(css, "keyword").includes("!important"));
  assert.ok(kinds(css, "variable").includes("--accent"));
  const c = highlight(SAMPLES.c, "c");
  assert.ok(kinds(c, "meta").includes("#include <stdio.h>"));
  assert.ok(kinds(c, "function").includes("printf") || kinds(c, "builtin").includes("printf"));
  const cpp = highlight(SAMPLES.cpp, "cpp");
  assert.ok(kinds(cpp, "keyword").includes("template"));
  assert.ok(kinds(cpp, "builtin").includes("nullptr"));
  const markdown = highlight(SAMPLES.markdown, "markdown");
  assert.ok(kinds(markdown, "heading").includes("# Titre"));
  assert.ok(kinds(markdown, "keyword").includes("**gras**"));
  assert.ok(kinds(markdown, "function").includes("[lien](https://rcord.example)"));
});

const META: ArchiveMeta = {
  title: "#général",
  kind: "channel",
  guild: "Atelier <b>",
  place: "#général",
  topic: "Sujet & co",
  exportedAt: Date.UTC(2026, 10, 24, 13, 5),
  exportedBy: "alice",
  server: "https://rcord.example",
  count: 2,
  truncated: true,
};

function archived(partial: Partial<ArchiveMessage>): ArchiveMessage {
  return {
    id: "4194304000",
    author: "alice",
    content: "",
    edited: false,
    pinned: false,
    reply: null,
    replyMissing: false,
    attachments: [],
    reactions: [],
    ...partial,
  };
}

const MESSAGES: ArchiveMessage[] = [
  archived({
    content: "Bonjour **tous** ||fin|| `code` https://rcord.example/a_b_c?x=1&y=2.",
    edited: true,
    reactions: [{ emoji: "👍", count: 2 }],
    attachments: [
      {
        id: "9",
        filename: "plan [v2].png",
        contentType: "image/png",
        size: 2048,
        reference: attachmentReference("https://rcord.example/", "9"),
        spoiler: true,
        dataUri: "data:image/png;base64,iVBORw0KGgo=",
      },
    ],
  }),
  archived({
    id: "8388608000",
    author: "<script>alert(1)</script>",
    content: "```rust\nfn main() { println!(\"<x>\"); }\n```\n> cité\njavascript:alert(1) <img src=x onerror=alert(1)>",
    reply: { author: "alice", excerpt: "Bonjour tous" },
    pinned: true,
    attachments: [
      {
        id: "10",
        filename: "\"><svg onload=alert(1)>.txt",
        contentType: "text/plain",
        size: 3 * 1024 * 1024,
        reference: "https://rcord.example/api/v1/attachments/10",
        spoiler: false,
        dataUri: "javascript:alert(1)",
      },
    ],
  }),
];

test("archive helpers decode snowflake times, slugs, sizes, file names and stable attachment references", () => {
  assert.equal(snowflakeTime("0"), 1_767_225_600_000);
  assert.equal(snowflakeTime((5n << 22n).toString()), 1_767_225_600_005);
  assert.equal(snowflakeTime("pas un id"), 0);
  assert.equal(utcStamp(Date.UTC(2026, 10, 24, 9, 7)), "2026-11-24 09:07 UTC");
  assert.equal(slug("Salon Général — Été !"), "salon-general-ete");
  assert.equal(sizeLabel(512), "512 o");
  assert.equal(sizeLabel(2048), "2 Ko");
  assert.equal(sizeLabel(3 * 1024 * 1024 + 300_000), "3,3 Mo");
  assert.equal(archiveFilename(META, "markdown"), "rcord-atelier-b-general-20261124.md");
  assert.equal(archiveFilename({ ...META, guild: null, kind: "dm", place: "Bob" }, "html"), "rcord-bob-20261124.html");
  assert.equal(attachmentReference("https://rcord.example//", "42"), "https://rcord.example/api/v1/attachments/42");
  assert.equal(archiveExcerpt("a ||secret|| ```x``` b"), "a [spoiler] [code] b");
  assert.equal(escapeHtml(`<a href="x">'&'</a>`), "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;");
});

test("the embed budget admits only images within the per-file and total caps", () => {
  const budget = createEmbedBudget(10_000, 4_000);
  assert.equal(budget.admits("image/png", 3_000), true);
  assert.equal(budget.admits("image/svg+xml", 100), false);
  assert.equal(budget.admits(null, 100), false);
  assert.equal(budget.admits("image/jpeg", 4_001), false);
  assert.equal(budget.admits("image/webp", 0), false);
  assert.equal(budget.admits("image/gif", 4_000), true);
  assert.equal(budget.admits("image/png", 3_500), false);
  assert.equal(budget.admits("image/png", 3_000), true);
  assert.equal(budget.used(), 10_000);
  assert.equal(createEmbedBudget().admits("image/png", EMBED_IMAGE_MAX_BYTES + 1), false);
});

test("the markdown archive carries metadata, stamps, authors, replies, files and reactions without signed links", () => {
  const markdown = markdownArchive(META, MESSAGES);
  assert.ok(markdown.startsWith("# Archive rcord — \\#général\n"));
  assert.ok(markdown.includes("- Serveur : Atelier \\<b\\>"));
  assert.ok(markdown.includes("- Salon : \\#général"));
  assert.ok(markdown.includes("- Sujet : Sujet & co"));
  assert.ok(markdown.includes("- Exporté le : 2026-11-24 13:05 UTC"));
  assert.ok(markdown.includes("- Messages : 2 (limite atteinte : les plus anciens manquent)"));
  assert.ok(markdown.includes("**alice** · _2026-01-01 00:00 UTC_ (modifié)"));
  assert.ok(markdown.includes("Bonjour **tous** ||fin|| `code`"));
  assert.ok(markdown.includes("- 📎 [plan \\[v2\\].png](https://rcord.example/api/v1/attachments/9) — 2 Ko · spoiler"));
  assert.ok(markdown.includes("Réactions : 👍 2"));
  assert.ok(markdown.includes("> ↩ En réponse à **alice** : Bonjour tous"));
  assert.ok(markdown.includes("**\\<script\\>alert(1)\\</script\\>** · _2026-01-01 00:00 UTC_ 📌"));
  assert.ok(!markdown.includes("sig="));
  assert.ok(!markdown.includes("data:image"));
  const custom = markdownArchive(META, MESSAGES.slice(0, 1), { formatTime: () => "hier" });
  assert.ok(custom.includes("_hier_"));
  assert.ok(custom.includes("- Exporté le : hier"));
});

test("the html archive is standalone, styled, escaped everywhere and only embeds validated image data", () => {
  const html = htmlArchive(META, MESSAGES);
  assert.ok(html.startsWith("<!DOCTYPE html>"));
  assert.ok(html.includes("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">"));
  assert.ok(!/<script/i.test(html));
  assert.ok(!/<link\b/i.test(html));
  assert.ok(!/ on[a-z]+=/i.test(html.replace(/&lt;[^]*?&gt;/g, "")));
  assert.ok(!html.includes("<svg"));
  assert.ok(!html.includes("<img src=x"));
  assert.ok(html.includes("&lt;script&gt;alert(1)&lt;/script&gt;"));
  assert.ok(html.includes("<dt>Serveur</dt><dd>Atelier &lt;b&gt;</dd>"));
  assert.ok(html.includes('<span class="spoiler-media" tabindex="0"><img src="data:image/png;base64,iVBORw0KGgo=" alt="plan [v2].png" loading="lazy"></span>'));
  assert.ok(!html.includes('src="javascript:'));
  assert.ok(html.includes("&quot;&gt;&lt;svg onload=alert(1)&gt;.txt"));
  assert.ok(html.includes('<pre class="code" data-language="rust"><code>fn main() { println!(&quot;&lt;x&gt;&quot;); }</code></pre>'));
  assert.ok(html.includes("<blockquote>cité</blockquote>"));
  assert.ok(html.includes("javascript:alert(1) &lt;img src=x onerror=alert(1)&gt;"));
  assert.ok(html.includes('<p class="reply">↩ <strong>alice</strong> Bonjour tous</p>'));
  assert.ok(html.includes('<span class="flag">(modifié)</span>'));
  assert.ok(html.includes('<span class="flag">📌 épinglé</span>'));
  assert.ok(html.includes("<span>👍 2</span>"));
  assert.ok(html.trimEnd().endsWith("</html>"));
});

test("message content renders the rcord markdown subset as safe html", () => {
  assert.equal(
    contentHtml("**gras** __souligné__ ~~barré~~ *it* _al_ ||chut|| `<b>`"),
    '<p><strong>gras</strong> <u>souligné</u> <s>barré</s> <em>it</em> <em>al</em> <span class="spoiler" tabindex="0">chut</span> <code>&lt;b&gt;</code></p>',
  );
  assert.equal(
    contentHtml("voir https://rcord.example/x_y_z?a=1&b=2."),
    '<p>voir <a href="https://rcord.example/x_y_z?a=1&amp;b=2" rel="noopener noreferrer nofollow">https://rcord.example/x_y_z?a=1&amp;b=2</a>.</p>',
  );
  assert.equal(contentHtml("ligne 1\nligne 2"), "<p>ligne 1<br>ligne 2</p>");
  assert.equal(contentHtml("snake_case_name"), "<p>snake_case_name</p>");
  assert.equal(contentHtml("\uE0000\uE001 fantôme"), "<p>0 fantôme</p>");
  assert.equal(contentHtml("```\n<i>\n```"), '<pre class="code"><code>&lt;i&gt;</code></pre>');
  assert.equal(contentHtml(""), "");
});

function file(id: string, size: number): Attachment {
  return {
    id,
    message_id: "1",
    filename: `${id}.bin`,
    content_type: "application/octet-stream",
    size_bytes: size,
    width: null,
    height: null,
    url: `/api/v1/attachments/${id}/download?exp=1&sig=x`,
    thumb_url: null,
  };
}

test("forwarding to saved messages copies files within the caps and writes a bounded escaped header", () => {
  const plan = planForward([file("a", 10), file("b", 30), file("c", 25), file("d", 5)], 26, 40);
  assert.deepEqual(plan.copy.map((entry) => entry.id), ["a", "c", "d"]);
  assert.deepEqual(plan.skipped.map((entry) => entry.id), ["b"]);
  const many = planForward(Array.from({ length: FORWARD_FILES_MAX + 2 }, (_, index) => file(String(index), 1)));
  assert.equal(many.copy.length, FORWARD_FILES_MAX);
  assert.equal(many.skipped.length, 2);
  assert.equal(escapeMarkdown("  *a*_b_\n#c "), "\\*a\\*\\_b\\_ \\#c");
  const content = forwardContent(
    {
      author: "Bob *le* bricoleur",
      place: "#général (Atelier)",
      link: "https://rcord.example/channels/1/2/3",
      content: "  le **plan** ||secret||  ",
    },
    ["gros.zip"],
  );
  assert.equal(
    content,
    "> ↪ Transféré de **Bob \\*le\\* bricoleur** · \\#général (Atelier) · https://rcord.example/channels/1/2/3\nle **plan** ||secret||\n📎 Non copié : gros.zip",
  );
  assert.equal(
    forwardContent({ author: "", place: "", link: null, content: "" }),
    "> ↪ Transféré de **?**",
  );
  const long = forwardContent(
    { author: "a".repeat(5_000), place: "p", link: null, content: "x".repeat(10_000) },
    Array.from({ length: 400 }, (_, index) => `fichier-${index}.txt`),
  );
  assert.ok(Array.from(long).length <= FORWARD_CONTENT_MAX, String(Array.from(long).length));
  assert.ok(long.includes("x…"));
});

const EVENT: GuildEvent = {
  id: "70",
  guild_id: "1",
  channel_id: "30",
  creator_id: "7",
  name: "Soirée jeux",
  description: "",
  starts_at: 10_000,
  ends_at: null,
  status: "scheduled",
  interested_count: 2,
  interested: true,
};

test("event reminders are armed 15 minutes before a scheduled start and read back from the gateway", () => {
  assert.equal(EVENT_REMINDER_LEAD_SECS, 900);
  assert.equal(eventReminderAt(EVENT, 5_000), 9_100);
  assert.equal(eventReminderAt(EVENT, 9_100), null);
  assert.equal(eventReminderAt({ ...EVENT, interested: false }, 5_000), null);
  assert.equal(eventReminderAt({ ...EVENT, status: "canceled" }, 5_000), null);
  const reminder = readEventReminder({ guild_id: "1", starts_in_secs: 599.6, event: { ...EVENT, interested: false } });
  assert.ok(reminder !== null);
  assert.equal(reminder.guildId, "1");
  assert.equal(reminder.startsInSecs, 600);
  assert.equal(reminder.event.channel_id, "30");
  assert.equal(reminder.event.interested, true);
  assert.equal(readEventReminder({ guild_id: "1", event: { id: "70" } }), null);
  assert.equal(readEventReminder({ event: EVENT }), null);
  const external = readEventReminder({ guild_id: "1", event: { ...EVENT, channel_id: null } });
  assert.equal(external?.event.channel_id, null);
  assert.equal(startsInLabel(600), "dans 10 minutes");
  assert.equal(startsInLabel(70), "dans 1 minute");
  assert.equal(startsInLabel(10), "maintenant");
  assert.equal(reminderHeadline(reminder, "Atelier"), "« Soirée jeux » commence dans 10 minutes sur Atelier.");
  assert.equal(reminderHeadline(reminder, null), "« Soirée jeux » commence dans 10 minutes.");
});
