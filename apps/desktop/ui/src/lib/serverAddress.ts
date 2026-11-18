export const CLEAR_TEXT_HOSTS: readonly string[] = ["localhost", "127.0.0.1"];

export const CLEAR_TEXT_REFUSED =
  "Connexion non chiffrée refusée : saisissez une adresse en https:// (le http:// n'est accepté que pour localhost et 127.0.0.1).";

function parsed(raw: string): URL | null {
  try {
    return new URL(raw.trim());
  } catch {
    return null;
  }
}

export function serverAddressIssue(raw: string): string | null {
  if (raw.trim() === "") {
    return "Saisissez l'adresse du serveur, par exemple https://pi.tailnet.ts.net.";
  }
  const url = parsed(raw);
  if (url === null || (url.protocol !== "https:" && url.protocol !== "http:")) {
    return "Adresse invalide : elle doit commencer par https://.";
  }
  if (url.username !== "" || url.password !== "") {
    return "L'adresse du serveur ne doit contenir ni nom d'utilisateur ni mot de passe.";
  }
  if (url.search !== "" || url.hash !== "") {
    return "L'adresse du serveur ne doit contenir ni « ? » ni « # ».";
  }
  if (url.protocol === "http:" && !CLEAR_TEXT_HOSTS.includes(url.hostname)) {
    return CLEAR_TEXT_REFUSED;
  }
  return null;
}

export function normalizeServerAddress(raw: string): string {
  const issue = serverAddressIssue(raw);
  const url = parsed(raw);
  if (issue !== null || url === null) {
    throw new Error(issue ?? "Adresse invalide");
  }
  return `${url.origin}${url.pathname.replace(/\/+$/, "")}`;
}

export function socketAddress(base: string, path: string): string {
  const normalized = normalizeServerAddress(base);
  const secure = normalized.startsWith("https://");
  return `${secure ? "wss" : "ws"}://${normalized.slice(secure ? "https://".length : "http://".length)}${path}`;
}

export function sameServer(candidate: string, base: string): string | null {
  const url = parsed(candidate);
  const server = parsed(base);
  if (url === null || server === null || url.origin !== server.origin) {
    return null;
  }
  return url.href;
}
