export type AccountLinkKind = "verify" | "reset";

export type AccountLink = { kind: AccountLinkKind; token: string };

const PATHS: Readonly<Record<string, AccountLinkKind>> = {
  "/verify-email": "verify",
  "/reset-password": "reset",
};

const TOKEN = /^[0-9a-f]{64}$/i;

export function parseAccountLink(pathname: string, hash: string): AccountLink | null {
  const kind = PATHS[pathname.replace(/\/+$/, "")];
  if (kind === undefined) {
    return null;
  }
  const token = new URLSearchParams(hash.replace(/^#/, "")).get("token")?.trim() ?? "";
  return { kind, token: TOKEN.test(token) ? token.toLowerCase() : "" };
}

export function takeAccountLink(where: Pick<Location, "pathname" | "hash">, history: Pick<History, "replaceState" | "state">): AccountLink | null {
  const link = parseAccountLink(where.pathname, where.hash);
  if (link !== null) {
    history.replaceState(history.state, "", "/");
  }
  return link;
}
