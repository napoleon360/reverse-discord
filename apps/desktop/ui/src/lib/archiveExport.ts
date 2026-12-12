import type { Id } from "./api";

export type ArchiveFormat = "markdown" | "html";

export type ArchiveKind = "channel" | "thread" | "dm";

export type ArchiveAttachment = {
  id: Id;
  filename: string;
  contentType: string | null;
  size: number;
  reference: string;
  spoiler: boolean;
  dataUri: string | null;
};

export type ArchiveReaction = { emoji: string; count: number; burst?: boolean };

function reactionText(reaction: ArchiveReaction): string {
  const burst = reaction.burst === true ? ` en Super Réaction${reaction.count > 1 ? "s" : ""}` : "";
  return `${reaction.emoji} ${reaction.count}${burst}`;
}

export type ArchiveReply = { author: string; excerpt: string };

export type ArchiveMessage = {
  id: Id;
  author: string;
  content: string;
  edited: boolean;
  pinned: boolean;
  reply: ArchiveReply | null;
  replyMissing: boolean;
  attachments: ArchiveAttachment[];
  reactions: ArchiveReaction[];
  spoiler?: boolean;
};

export type ArchiveMeta = {
  title: string;
  kind: ArchiveKind;
  guild: string | null;
  place: string;
  topic: string | null;
  exportedAt: number;
  exportedBy: string;
  server: string;
  count: number;
  truncated: boolean;
};

export type ArchiveOptions = { formatTime?: (ms: number) => string };

export type EmbedBudget = {
  admits: (contentType: string | null, size: number) => boolean;
  used: () => number;
};

export const ARCHIVE_PAGE = 100;
export const ARCHIVE_LIMITS: readonly number[] = [500, 2000, 10_000];
export const EMBED_IMAGE_MAX_BYTES = 4 * 1024 * 1024;
export const EMBED_TOTAL_MAX_BYTES = 40 * 1024 * 1024;
export const EMBEDDABLE_TYPES: readonly string[] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

const RCORD_EPOCH_MS = 1_767_225_600_000n;
const DATA_URI = /^data:image\/(?:png|jpeg|gif|webp);base64,[A-Za-z0-9+/]+=*$/;
const PLACEHOLDER = /\uE000(\d+)\uE001/g;
const URL_IN_TEXT = /https?:\/\/[^\s<\uE000]+/g;
const TRAILING = /[.,;:!?)\]'"]+$/;
const FENCE = /```([A-Za-z0-9_+#.-]{1,24})?\n?([\s\S]*?)```/g;
const KIND_LABELS: Readonly<Record<ArchiveKind, string>> = {
  channel: "Salon",
  thread: "Fil",
  dm: "Conversation",
};

export function snowflakeTime(id: Id): number {
  try {
    return Number((BigInt(id) >> 22n) + RCORD_EPOCH_MS);
  } catch {
    return 0;
  }
}

function pad(value: number): string {
  return String(value).padStart(2, "0");
}

export function utcStamp(ms: number): string {
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) {
    return "?";
  }
  return `${date.getUTCFullYear()}-${pad(date.getUTCMonth() + 1)}-${pad(date.getUTCDate())} ${pad(
    date.getUTCHours(),
  )}:${pad(date.getUTCMinutes())} UTC`;
}

export function sizeLabel(bytes: number): string {
  if (bytes < 1024) {
    return `${Math.max(bytes, 0)} o`;
  }
  if (bytes < 1024 * 1024) {
    return `${Math.round(bytes / 1024)} Ko`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1).replace(".", ",")} Mo`;
}

export function slug(value: string): string {
  return value
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40);
}

export function archiveFilename(meta: ArchiveMeta, format: ArchiveFormat): string {
  const stamp = new Date(meta.exportedAt);
  const day = Number.isNaN(stamp.getTime())
    ? "archive"
    : `${stamp.getUTCFullYear()}${pad(stamp.getUTCMonth() + 1)}${pad(stamp.getUTCDate())}`;
  const parts = ["rcord", meta.guild === null ? "" : slug(meta.guild), slug(meta.place), day].filter(
    (part) => part !== "",
  );
  return `${parts.join("-")}.${format === "markdown" ? "md" : "html"}`;
}

export function attachmentReference(server: string, id: Id): string {
  return `${server.replace(/\/+$/, "")}/api/v1/attachments/${encodeURIComponent(id)}`;
}

export function createEmbedBudget(
  total = EMBED_TOTAL_MAX_BYTES,
  perFile = EMBED_IMAGE_MAX_BYTES,
): EmbedBudget {
  let spent = 0;
  return {
    admits(contentType, size) {
      if (contentType === null || !EMBEDDABLE_TYPES.includes(contentType)) {
        return false;
      }
      if (size <= 0 || size > perFile || spent + size > total) {
        return false;
      }
      spent += size;
      return true;
    },
    used: () => spent,
  };
}

export function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function markdownText(text: string): string {
  return text.replace(/\s+/g, " ").trim().replace(/[\\*_~|`[\]<>#]/g, (found) => `\\${found}`);
}

function stampOf(id: Id, options: ArchiveOptions): string {
  return (options.formatTime ?? utcStamp)(snowflakeTime(id));
}

function linkLabel(text: string): string {
  return text.replace(/[[\]\\]/g, (found) => `\\${found}`);
}

export function markdownHeader(meta: ArchiveMeta, options: ArchiveOptions = {}): string {
  const lines = [`# Archive rcord — ${markdownText(meta.title)}`, ""];
  if (meta.guild !== null) {
    lines.push(`- Serveur : ${markdownText(meta.guild)}`);
  }
  lines.push(`- ${KIND_LABELS[meta.kind]} : ${markdownText(meta.place)}`);
  if (meta.topic !== null && meta.topic.trim() !== "") {
    lines.push(`- Sujet : ${markdownText(meta.topic)}`);
  }
  lines.push(
    `- Exporté le : ${(options.formatTime ?? utcStamp)(meta.exportedAt)}`,
    `- Exporté par : ${markdownText(meta.exportedBy)}`,
    `- Messages : ${meta.count}${meta.truncated ? " (limite atteinte : les plus anciens manquent)" : ""}`,
    `- Instance : ${meta.server}`,
    "",
    "---",
    "",
  );
  return `${lines.join("\n")}\n`;
}

const FILE_VEIL = "Spoiler : afficher le fichier";

export function markdownMessages(messages: readonly ArchiveMessage[], options: ArchiveOptions = {}): string {
  const blocks: string[] = [];
  for (const message of messages) {
    const lines: string[] = [];
    const flags = `${message.edited ? " (modifié)" : ""}${message.pinned ? " 📌" : ""}`;
    lines.push(`**${markdownText(message.author)}** · _${stampOf(message.id, options)}_${flags}`);
    if (message.reply !== null) {
      lines.push(`> ↩ En réponse à **${markdownText(message.reply.author)}** : ${markdownText(message.reply.excerpt)}`);
    } else if (message.replyMissing) {
      lines.push("> ↩ En réponse à un message absent de l'archive");
    }
    const body: string[] = [];
    if (message.content.trim() !== "") {
      body.push(message.content.replace(/\r\n?/g, "\n").trim());
    }
    for (const file of message.attachments) {
      const line = `- 📎 [${linkLabel(file.filename)}](${file.reference}) — ${sizeLabel(file.size)}${file.spoiler ? " · spoiler" : ""}`;
      body.push(
        file.spoiler && message.spoiler !== true
          ? `<details><summary>${FILE_VEIL}</summary>\n\n${line}\n\n</details>`
          : line,
      );
    }
    if (message.spoiler === true && body.length > 0) {
      lines.push("<details><summary>Spoiler</summary>", "", ...body, "", "</details>");
    } else {
      lines.push(...body);
    }
    if (message.reactions.length > 0) {
      lines.push(`Réactions : ${message.reactions.map(reactionText).join(" · ")}`);
    }
    blocks.push(lines.join("\n"));
  }
  return blocks.length === 0 ? "" : `${blocks.join("\n\n")}\n\n`;
}

export function markdownArchive(
  meta: ArchiveMeta,
  messages: readonly ArchiveMessage[],
  options: ArchiveOptions = {},
): string {
  return markdownHeader(meta, options) + markdownMessages(messages, options);
}

function protect(stash: string[], html: string): string {
  stash.push(html);
  return `\uE000${stash.length - 1}\uE001`;
}

function restore(stash: readonly string[], text: string): string {
  let output = text;
  for (let pass = 0; pass < 3; pass += 1) {
    const next = output.replace(PLACEHOLDER, (_found, index: string) => stash[Number(index)] ?? "");
    if (next === output) {
      break;
    }
    output = next;
  }
  return output;
}

function inlineHtml(raw: string): string {
  const stash: string[] = [];
  let text = escapeHtml(raw.replace(/[\uE000\uE001]/g, ""));
  text = text.replace(/`([^`\n]+)`/g, (_found, code: string) => protect(stash, `<code>${code}</code>`));
  text = text.replace(URL_IN_TEXT, (found: string) => {
    const trailing = TRAILING.exec(found)?.[0] ?? "";
    const url = found.slice(0, found.length - trailing.length);
    if (url === "") {
      return found;
    }
    return `${protect(stash, `<a href="${url}" rel="noopener noreferrer nofollow">${url}</a>`)}${trailing}`;
  });
  text = text
    .replace(/\|\|([\s\S]+?)\|\|/g, '<span class="spoiler" tabindex="0">$1</span>')
    .replace(/\*\*([\s\S]+?)\*\*/g, "<strong>$1</strong>")
    .replace(/__([\s\S]+?)__/g, "<u>$1</u>")
    .replace(/~~([\s\S]+?)~~/g, "<s>$1</s>")
    .replace(/(^|[^\w*])\*(?!\s)([^*\n]+?)\*(?!\w)/g, "$1<em>$2</em>")
    .replace(/(^|[^\w])_(?!\s)([^_\n]+?)_(?!\w)/g, "$1<em>$2</em>")
    .replace(/\n/g, "<br>");
  return restore(stash, text);
}

function textBlocksHtml(text: string): string {
  const lines = text.replace(/^\n+|\n+$/g, "").split("\n");
  const blocks: string[] = [];
  let quote: boolean | null = null;
  let pending: string[] = [];
  const flush = (): void => {
    if (pending.length > 0 && pending.join("").trim() !== "") {
      const inner = inlineHtml(pending.join("\n"));
      blocks.push(quote === true ? `<blockquote>${inner}</blockquote>` : `<p>${inner}</p>`);
    }
    pending = [];
  };
  for (const line of lines) {
    const quoted = line === ">" ? "" : line.startsWith("> ") ? line.slice(2) : null;
    const isQuote = quoted !== null;
    if (quote !== null && isQuote !== quote) {
      flush();
    }
    quote = isQuote;
    pending.push(quoted ?? line);
  }
  flush();
  return blocks.join("");
}

export function contentHtml(content: string): string {
  const normalized = content.replace(/\r\n?/g, "\n");
  const parts: string[] = [];
  let cursor = 0;
  for (const fence of normalized.matchAll(FENCE)) {
    const start = fence.index ?? 0;
    if (start > cursor) {
      parts.push(textBlocksHtml(normalized.slice(cursor, start)));
    }
    const language = fence[1] === undefined ? "" : ` data-language="${escapeHtml(fence[1])}"`;
    const code = (fence[2] ?? "").replace(/\n$/, "");
    parts.push(`<pre class="code"${language}><code>${escapeHtml(code)}</code></pre>`);
    cursor = start + fence[0].length;
  }
  if (cursor < normalized.length) {
    parts.push(textBlocksHtml(normalized.slice(cursor)));
  }
  return parts.join("");
}

function attachmentHtml(file: ArchiveAttachment, folded: boolean): string {
  const name = escapeHtml(file.filename);
  const href = escapeHtml(file.reference);
  const meta = `<span class="size">${sizeLabel(file.size)}${file.spoiler ? " · spoiler" : ""}</span>`;
  const veiled = (inner: string) =>
    file.spoiler && !folded ? `<details class="veil"><summary>${FILE_VEIL}</summary>${inner}</details>` : inner;
  if (file.dataUri !== null && DATA_URI.test(file.dataUri)) {
    const image = `<img src="${file.dataUri}" alt="${name}" loading="lazy">`;
    const shown = file.spoiler ? `<span class="spoiler-media" tabindex="0">${image}</span>` : image;
    return `<li class="image">${veiled(`<figure>${shown}<figcaption><a href="${href}" rel="noopener noreferrer nofollow">${name}</a> ${meta}</figcaption></figure>`)}</li>`;
  }
  return `<li>${veiled(`<a href="${href}" rel="noopener noreferrer nofollow">📎 ${name}</a> ${meta}`)}</li>`;
}

export function htmlMessages(messages: readonly ArchiveMessage[], options: ArchiveOptions = {}): string {
  const chunks: string[] = [];
  for (const message of messages) {
    const stamp = escapeHtml(stampOf(message.id, options));
    const iso = new Date(snowflakeTime(message.id)).toISOString();
    const flags = `${message.edited ? '<span class="flag">(modifié)</span>' : ""}${
      message.pinned ? '<span class="flag">📌 épinglé</span>' : ""
    }`;
    const reply =
      message.reply !== null
        ? `<p class="reply">↩ <strong>${escapeHtml(message.reply.author)}</strong> ${escapeHtml(message.reply.excerpt)}</p>`
        : message.replyMissing
          ? '<p class="reply">↩ message absent de l\'archive</p>'
          : "";
    const files =
      message.attachments.length === 0
        ? ""
        : `<ul class="files">${message.attachments.map((file) => attachmentHtml(file, message.spoiler === true)).join("")}</ul>`;
    const reactions =
      message.reactions.length === 0
        ? ""
        : `<p class="reactions">${message.reactions
            .map((reaction) =>
              reaction.burst === true
                ? `<span class="super" title="Super Réaction">${escapeHtml(reactionText(reaction))}</span>`
                : `<span>${escapeHtml(reactionText(reaction))}</span>`,
            )
            .join("")}</p>`;
    const body = `<div class="body">${contentHtml(message.content)}</div>${files}`;
    const shown =
      message.spoiler === true && (message.content.trim() !== "" || files !== "")
        ? `<details class="veil"><summary>Spoiler : afficher le message</summary>${body}</details>`
        : body;
    chunks.push(
      `<article class="msg" id="m-${escapeHtml(message.id)}"><header><strong class="author">${escapeHtml(
        message.author,
      )}</strong><time datetime="${iso}">${stamp}</time>${flags}</header>${reply}${shown}${reactions}</article>\n`,
    );
  }
  return chunks.join("");
}

const STYLE = `:root{color-scheme:dark;--bg:#0f1117;--panel:#171a23;--line:#262b38;--text:#dbdee1;--muted:#949ba4;--accent:#7c6cf2;--link:#8ab4ff;--code:#11131a}
@media (prefers-color-scheme:light){:root{color-scheme:light;--bg:#f6f7fb;--panel:#fff;--line:#e3e5ec;--text:#1f2330;--muted:#5d6475;--accent:#5b4ee0;--link:#2754c5;--code:#f0f2f7}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--text);font:15px/1.5 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
.top{padding:28px 32px 20px;background:linear-gradient(135deg,#4f46e5,#7c3aed);color:#fff}.top h1{margin:0 0 10px;font-size:22px}
.top dl{display:grid;grid-template-columns:max-content 1fr;gap:4px 14px;margin:0;font-size:13px}.top dt{opacity:.75}.top dd{margin:0;overflow-wrap:anywhere}
main{max-width:920px;margin:0 auto;padding:16px 20px 48px}.msg{padding:10px 14px;border-bottom:1px solid var(--line)}
.msg header{display:flex;flex-wrap:wrap;align-items:baseline;gap:8px}.author{color:var(--accent)}time,.flag,.size{color:var(--muted);font-size:12px}
.body p,.body blockquote{margin:4px 0;overflow-wrap:anywhere}blockquote{padding-left:10px;border-left:3px solid var(--line);color:var(--muted)}
.reply{margin:2px 0;color:var(--muted);font-size:13px}a{color:var(--link)}
code{padding:1px 5px;border-radius:4px;background:var(--code);font:13px/1.45 ui-monospace,Consolas,monospace}
pre.code{margin:6px 0;padding:10px 12px;overflow-x:auto;border:1px solid var(--line);border-radius:8px;background:var(--code)}pre.code code{padding:0;background:none}
.spoiler{border-radius:4px;background:#000;color:transparent;cursor:pointer}.spoiler:hover,.spoiler:focus{background:var(--code);color:inherit}
.files{margin:6px 0 0;padding:0;list-style:none}.files li{margin:4px 0}figure{margin:0}figure img{display:block;max-width:min(420px,100%);max-height:320px;border-radius:8px}
.veil>summary{display:inline-block;margin:4px 0;padding:4px 12px;border-radius:6px;background:var(--code);color:var(--muted);cursor:pointer}.veil[open]>summary{margin-bottom:6px}
.spoiler-media{display:inline-block;overflow:hidden;border-radius:8px}.spoiler-media img{filter:blur(28px)}.spoiler-media:hover img,.spoiler-media:focus img{filter:none}
.reactions{display:flex;flex-wrap:wrap;gap:6px;margin:6px 0 0}.reactions span{padding:1px 8px;border:1px solid var(--line);border-radius:999px;font-size:13px}.reactions .super{border-width:2px;border-color:var(--accent);font-weight:600}
footer{padding:20px;color:var(--muted);font-size:12px;text-align:center}`;

export function htmlHeader(meta: ArchiveMeta, options: ArchiveOptions = {}): string {
  const rows: Array<[string, string]> = [];
  if (meta.guild !== null) {
    rows.push(["Serveur", meta.guild]);
  }
  rows.push([KIND_LABELS[meta.kind], meta.place]);
  if (meta.topic !== null && meta.topic.trim() !== "") {
    rows.push(["Sujet", meta.topic]);
  }
  rows.push(
    ["Exporté le", (options.formatTime ?? utcStamp)(meta.exportedAt)],
    ["Exporté par", meta.exportedBy],
    ["Messages", `${meta.count}${meta.truncated ? " (limite atteinte : les plus anciens manquent)" : ""}`],
    ["Instance", meta.server],
  );
  const details = rows.map(([label, value]) => `<dt>${escapeHtml(label)}</dt><dd>${escapeHtml(value)}</dd>`).join("");
  return `<!DOCTYPE html>
<html lang="fr">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">
<meta name="referrer" content="no-referrer">
<title>${escapeHtml(`Archive rcord — ${meta.title}`)}</title>
<style>${STYLE}</style>
</head>
<body>
<header class="top"><h1>${escapeHtml(`Archive rcord — ${meta.title}`)}</h1><dl>${details}</dl></header>
<main>
`;
}

export function htmlFooter(): string {
  return `</main>
<footer>Archive autonome générée par rcord : aucun script, aucune ressource externe.</footer>
</body>
</html>
`;
}

export function htmlArchive(
  meta: ArchiveMeta,
  messages: readonly ArchiveMessage[],
  options: ArchiveOptions = {},
): string {
  return htmlHeader(meta, options) + htmlMessages(messages, options) + htmlFooter();
}

export function archiveExcerpt(content: string, limit = 90): string {
  const flat = content
    .replace(/```[\s\S]*?```/g, " [code] ")
    .replace(/\|\|[\s\S]*?\|\|/g, " [spoiler] ")
    .replace(/\s+/g, " ")
    .trim();
  const characters = Array.from(flat);
  return characters.length > limit ? `${characters.slice(0, limit).join("")}…` : flat;
}
