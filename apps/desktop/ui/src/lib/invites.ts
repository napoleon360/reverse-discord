export const PENDING_INVITE_KEY = "rcord.pendingInvite";
export const MAX_INVITE_CARDS = 3;

const CODE = /^[A-Za-z0-9_-]{1,64}$/;
const PAGE_PATH = /^\/invite\/([A-Za-z0-9_-]{1,64})\/?$/;
const DEEP_PATH = /^\/([A-Za-z0-9_-]{1,64})\/?$/;
const HIDDEN_SPANS = /```[\s\S]*?```|`[^`\n]+`|\|\|[\s\S]+?\|\|/g;
const CANDIDATE = /(?:https?|rcord):\/\/[^\s<>"'`|]+/gi;
const TRAILING_PUNCTUATION = /[.,;:!?'")\]]+$/;
const SCHEME = /^[a-z][a-z0-9+.-]*:/i;

export function isInviteCode(value: string): boolean {
  return CODE.test(value);
}

export function invitePathCode(pathname: string): string | null {
  return PAGE_PATH.exec(pathname)?.[1] ?? null;
}

function webOrigin(address: string): string | null {
  try {
    const url = new URL(address);
    return url.protocol === "http:" || url.protocol === "https:" ? url.origin : null;
  } catch {
    return null;
  }
}

export function inviteLink(server: string, code: string): string {
  return `${server.replace(/\/+$/, "")}/invite/${code}`;
}

export function inviteCodeOf(link: string, server: string | null): string | null {
  let url: URL;
  try {
    url = new URL(link.trim());
  } catch {
    return null;
  }
  if (url.protocol === "rcord:") {
    return url.host.toLowerCase() === "invite" ? (DEEP_PATH.exec(url.pathname)?.[1] ?? null) : null;
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    return null;
  }
  if (server !== null && url.origin !== webOrigin(server)) {
    return null;
  }
  return invitePathCode(url.pathname);
}

export function inviteCodeFrom(input: string): string | null {
  const text = input.trim();
  if (CODE.test(text)) {
    return text;
  }
  if (SCHEME.test(text)) {
    return inviteCodeOf(text, null);
  }
  return text.includes("/invite/") ? inviteCodeOf(`https://${text}`, null) : null;
}

export function inviteCodesIn(content: string, server: string): string[] {
  if (!content.includes("/invite/")) {
    return [];
  }
  const codes: string[] = [];
  for (const candidate of content.replace(HIDDEN_SPANS, " ").matchAll(CANDIDATE)) {
    const code = inviteCodeOf(candidate[0].replace(TRAILING_PUNCTUATION, ""), server);
    if (code !== null && !codes.includes(code)) {
      codes.push(code);
      if (codes.length === MAX_INVITE_CARDS) {
        break;
      }
    }
  }
  return codes;
}
