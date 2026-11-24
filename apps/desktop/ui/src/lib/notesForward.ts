import type { Attachment } from "./api";

export const FORWARD_FILE_MAX_BYTES = 25 * 1024 * 1024;
export const FORWARD_TOTAL_MAX_BYTES = 50 * 1024 * 1024;
export const FORWARD_CONTENT_MAX = 4000;
export const FORWARD_FILES_MAX = 10;

export type ForwardSource = {
  author: string;
  place: string;
  link: string | null;
  content: string;
};

export type ForwardPlan = { copy: Attachment[]; skipped: Attachment[] };

const MARKDOWN_SPECIALS = /[\\*_~|`>[\]#<@]/g;

export function escapeMarkdown(text: string): string {
  return text.replace(/\s+/g, " ").trim().replace(MARKDOWN_SPECIALS, (found) => `\\${found}`);
}

export function planForward(
  attachments: readonly Attachment[],
  perFile = FORWARD_FILE_MAX_BYTES,
  total = FORWARD_TOTAL_MAX_BYTES,
): ForwardPlan {
  const copy: Attachment[] = [];
  const skipped: Attachment[] = [];
  let used = 0;
  for (const attachment of attachments) {
    const size = Math.max(attachment.size_bytes, 0);
    if (copy.length < FORWARD_FILES_MAX && size <= perFile && used + size <= total) {
      copy.push(attachment);
      used += size;
    } else {
      skipped.push(attachment);
    }
  }
  return { copy, skipped };
}

function clip(text: string, limit: number): string {
  const characters = Array.from(text);
  if (characters.length <= limit) {
    return text;
  }
  return `${characters.slice(0, Math.max(limit - 1, 0)).join("")}…`;
}

export function forwardContent(
  source: ForwardSource,
  skipped: readonly string[] = [],
  limit = FORWARD_CONTENT_MAX,
): string {
  const where = escapeMarkdown(source.place);
  const header = clip(
    `> ↪ Transféré de **${escapeMarkdown(source.author) || "?"}**${where === "" ? "" : ` · ${where}`}${
      source.link === null ? "" : ` · ${source.link}`
    }`,
    Math.floor(limit / 4),
  );
  const footer =
    skipped.length === 0
      ? ""
      : `\n${clip(
          `📎 Non copié${skipped.length > 1 ? "s" : ""} : ${skipped.map((name) => escapeMarkdown(name)).join(", ")}`,
          Math.floor(limit / 4),
        )}`;
  const room = limit - Array.from(header).length - Array.from(footer).length - 1;
  const body = source.content.trim() === "" ? "" : clip(source.content.trim(), Math.max(room, 0));
  return `${header}${body === "" ? "" : `\n${body}`}${footer}`;
}
