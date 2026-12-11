export type ConnectionProvider =
  | "github"
  | "spotify"
  | "twitch"
  | "steam"
  | "riot"
  | "youtube"
  | "bluesky"
  | "reddit"
  | "epic"
  | "battlenet"
  | "roblox"
  | "x"
  | "tiktok"
  | "anilist"
  | "domain";

export type ProviderMethod = "oauth2" | "openid" | "atproto" | "domain";

export type ProviderCategory = "gaming" | "social" | "open";

export type CategoryFilter = "all" | ProviderCategory;

export type CreatorTier = "partner" | "affiliate";

export type ConnectionMetadata = {
  member_since: number | null;
  followers: number | null;
  repositories: number | null;
  premium: boolean | null;
  creator: CreatorTier | null;
  verified_at: number | null;
};

export type UserConnection = {
  id: string;
  provider: ConnectionProvider;
  external_id: string;
  name: string;
  profile_url: string | null;
  verified: boolean;
  metadata: ConnectionMetadata;
  show_on_profile: boolean;
  show_metadata: boolean;
  show_activity: boolean;
  refreshable: boolean;
  created_at: number;
  refreshed_at: number;
};

export type PublicConnection = {
  id: string;
  provider: ConnectionProvider;
  name: string;
  profile_url: string | null;
  verified: boolean;
  metadata: ConnectionMetadata | null;
};

export type ProviderAvailability = {
  provider: ConnectionProvider;
  method: ProviderMethod;
  category: ProviderCategory;
  available: boolean;
  refreshable: boolean;
  activity: boolean;
};

export type DomainChallenge = {
  domain: string;
  token: string;
  record_name: string;
  record_value: string;
  well_known_url: string;
  expires_at: number;
};

export type ProviderInfo = {
  id: ConnectionProvider;
  label: string;
  category: ProviderCategory;
  color: string | null;
  paths: readonly string[];
  hosts: readonly string[] | null;
};

export type DetailRow = { label: string; value: string };

export type RiotIdParts = { game: string; tag: string };

export type ConnectionSwitches = {
  show_on_profile?: boolean;
  show_metadata?: boolean;
  show_activity?: boolean;
};

export const USER_CONNECTIONS_UPDATE = "USER_CONNECTIONS_UPDATE";
export const CONNECTIONS_MAX = 20;
export const DOMAIN_MAX = 253;
export const CLAIM_CODE_LENGTH = 24;
export const HANDLE_MAX = 253;
export const POPOUT_CONNECTIONS = 5;

export const CATEGORY_FILTERS: ReadonlyArray<{ id: CategoryFilter; label: string }> = [
  { id: "all", label: "Tous" },
  { id: "gaming", label: "Gaming" },
  { id: "social", label: "Réseaux & Création" },
  { id: "open", label: "Ouvert / Anime" },
];

const CLAIM_ALPHABET = /^[ABCDEFGHJKLMNPQRSTUVWXYZ23456789]+$/;

const RING = "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z";

export const PROVIDERS: readonly ProviderInfo[] = [
  {
    id: "github",
    label: "GitHub",
    color: "#24292f",
    paths: [
      "M9 19c-4 1.3-4-2-6-2.5",
      "M15 21v-3.5c0-1 .1-1.4-.5-2 2.8-.3 5.5-1.4 5.5-6a4.6 4.6 0 0 0-1.3-3.2 4.2 4.2 0 0 0-.1-3.2s-1-.3-3.4 1.3a11.6 11.6 0 0 0-6.2 0C6.6 2.8 5.6 3.1 5.6 3.1a4.2 4.2 0 0 0-.1 3.2A4.6 4.6 0 0 0 4.2 9.5c0 4.6 2.7 5.7 5.5 6-.6.6-.6 1.2-.5 2V21",
    ],
    category: "open",
    hosts: ["github.com"],
  },
  {
    id: "spotify",
    label: "Spotify",
    color: "#1db954",
    paths: [RING, "M7 9.6c3.6-1.1 7.4-.8 10.4.9", "M7.6 12.7c2.9-.8 6-.6 8.5.8", "M8.2 15.6c2.2-.6 4.5-.4 6.4.6"],
    category: "social",
    hosts: ["open.spotify.com"],
  },
  {
    id: "twitch",
    label: "Twitch",
    color: "#9146ff",
    paths: ["M5 3h15v10l-4 4h-4l-3 3v-3H5z", "M11 7v4", "M15 7v4"],
    category: "social",
    hosts: ["www.twitch.tv"],
  },
  {
    id: "steam",
    label: "Steam",
    color: "#1b2838",
    paths: [
      RING,
      "M15.5 6.8a2.6 2.6 0 1 1 0 5.2 2.6 2.6 0 0 1 0-5.2z",
      "M13.4 11.2l-3.1 3",
      "M3.4 13.6l4.6 1.9",
      "M8.6 17.6a2.1 2.1 0 1 0 1-3.9",
    ],
    category: "gaming",
    hosts: ["steamcommunity.com"],
  },
  {
    id: "riot",
    label: "Riot Games",
    color: "#eb0029",
    paths: [
      "M6 11.5V8a1.5 1.5 0 0 1 3 0v3",
      "M9 10.5V7a1.5 1.5 0 0 1 3 0v3.5",
      "M12 10.5V7.2a1.5 1.5 0 0 1 3 0v3.3",
      "M15 10.5V8.5a1.5 1.5 0 0 1 3 0V13a4 4 0 0 1-4 4h-4.5A3.5 3.5 0 0 1 6 13.5v-2",
      "M8.5 11.5h4a1.5 1.5 0 0 1 0 3H10",
      "M7.5 20.5h9",
    ],
    category: "gaming",
    hosts: [],
  },
  {
    id: "youtube",
    label: "YouTube",
    color: "#e00030",
    paths: [
      "M3.5 8.2c.1-1.7 1.4-3 3.1-3.1C8.4 5 10.2 5 12 5s3.6 0 5.4.1c1.7.1 3 1.4 3.1 3.1.1 1.3.1 2.5.1 3.8s0 2.5-.1 3.8c-.1 1.7-1.4 3-3.1 3.1-1.8.1-3.6.1-5.4.1s-3.6 0-5.4-.1c-1.7-.1-3-1.4-3.1-3.1-.1-1.3-.1-2.5-.1-3.8s0-2.5.1-3.8z",
      "M10 9.2v5.6l4.8-2.8z",
    ],
    category: "social",
    hosts: ["www.youtube.com"],
  },
  {
    id: "bluesky",
    label: "Bluesky",
    color: "#0a6fd8",
    paths: [
      "M12 11.2C10.6 8.4 7 4.6 4.6 4.3 3.3 4.1 3 5.2 3 6.1c0 .9.6 4.4 1 5 .9 1.6 3 1.9 4.9 1.5-3.2.7-4.4 2.6-2.4 4.6 2.6 2.6 4.4-.9 5.5-3.6z",
      "M12 11.2c1.4-2.8 5-6.6 7.4-6.9 1.3-.2 1.6.9 1.6 1.8 0 .9-.6 4.4-1 5-.9 1.6-3 1.9-4.9 1.5 3.2.7 4.4 2.6 2.4 4.6-2.6 2.6-4.4-.9-5.5-3.6z",
    ],
    category: "open",
    hosts: ["bsky.app"],
  },
  {
    id: "reddit",
    label: "Reddit",
    color: "#d93a00",
    paths: [
      "M4 13.5c0-2.8 3.6-5 8-5s8 2.2 8 5-3.6 5-8 5-8-2.2-8-5z",
      "M12 8.5l1-4.5 3.6.8",
      "M17.6 3.6a1.2 1.2 0 1 1 0 2.4 1.2 1.2 0 0 1 0-2.4z",
      "M9.2 12.4v.2",
      "M14.8 12.4v.2",
      "M9.5 15.2c1.5.9 3.5.9 5 0",
    ],
    category: "social",
    hosts: ["www.reddit.com"],
  },
  {
    id: "epic",
    label: "Epic Games",
    color: null,
    paths: ["M5 3h14v14.5L12 21l-7-3.5z", "M14.5 7h-5v8h5", "M9.5 11h4"],
    category: "gaming",
    hosts: [],
  },
  {
    id: "battlenet",
    label: "Battle.net",
    color: "#0b6fd0",
    paths: [
      "M5.5 7.5C8 3.5 13.5 3 16 5.5",
      "M18.5 9c1.8 4.3-1.2 9-5.5 9.5",
      "M9 19c-4-1-6-5.5-4-9.5",
      "M12 9.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5z",
    ],
    category: "gaming",
    hosts: [],
  },
  {
    id: "roblox",
    label: "Roblox",
    color: null,
    paths: ["M7.2 3.5l13.3 3.7-3.7 13.3-13.3-3.7z", "M11.1 10.1l2.8.8-.8 2.8-2.8-.8z"],
    category: "gaming",
    hosts: ["www.roblox.com"],
  },
  {
    id: "x",
    label: "X",
    color: null,
    paths: ["M4.5 4H9l10.5 16H15z", "M19 4l-6.1 6.9", "M5 20l6.2-7.1"],
    category: "social",
    hosts: ["x.com"],
  },
  {
    id: "tiktok",
    label: "TikTok",
    color: null,
    paths: ["M14 4c.4 2.6 2.2 4.4 5 4.6", "M14 4v11.2a3.8 3.8 0 1 1-3.8-3.8"],
    category: "social",
    hosts: [],
  },
  {
    id: "anilist",
    label: "AniList",
    color: "#0277b5",
    paths: ["M3.5 19 8 5h3l4.5 14", "M5.6 14h7.8", "M17.5 5v14h3"],
    category: "open",
    hosts: ["anilist.co"],
  },
  {
    id: "domain",
    label: "Domaine",
    color: "#4e5d94",
    paths: [RING, "M3 12h18", "M12 3c2.5 2.6 3.8 5.6 3.8 9s-1.3 6.4-3.8 9", "M12 3c-2.5 2.6-3.8 5.6-3.8 9s1.3 6.4 3.8 9"],
    category: "open",
    hosts: null,
  },
];

export const CONNECTION_ERRORS: Readonly<Record<number, string>> = {
  40091: "Votre compte a atteint le nombre maximal de connexions.",
  40092: "Indiquez un nom de domaine public, par exemple exemple.fr (sans https:// ni chemin).",
  40093: "Le jeton de vérification est introuvable sur ce domaine. Publiez-le puis réessayez (la propagation DNS peut prendre quelques minutes).",
  40094: "Ce domaine est injoignable, ne pointe pas vers une adresse publique ou redirige hors de https vers un nom non public : la vérification est refusée.",
  40095: "Le service a refusé l'autorisation enregistrée. Déconnectez puis reconnectez ce compte.",
  40096: "Demandez d'abord un jeton de vérification pour ce domaine.",
  40131: "Indiquez un pseudo Bluesky valide, par exemple vous.bsky.social, ou un identifiant did:plc ou did:web.",
  40132: "Ce compte Bluesky est introuvable ou son serveur n'est pas public : vérifiez le pseudo puis réessayez.",
  40133: "Ce code est invalide, expiré ou déjà utilisé. Relancez la connexion pour en obtenir un nouveau.",
};

const PROVIDER_IDS = new Set<string>(PROVIDERS.map((provider) => provider.id));
const METHODS = new Set<string>(["oauth2", "openid", "atproto", "domain"]);
const CATEGORIES = new Set<string>(["gaming", "social", "open"]);
const RESERVED_SUFFIXES = new Set<string>([
  "localhost",
  "local",
  "internal",
  "intranet",
  "lan",
  "home",
  "corp",
  "test",
  "example",
  "invalid",
  "onion",
  "arpa",
]);

export function providerInfo(id: ConnectionProvider): ProviderInfo {
  return PROVIDERS.find((provider) => provider.id === id) ?? PROVIDERS[PROVIDERS.length - 1];
}

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function text(value: unknown): string | null {
  return typeof value === "string" && value !== "" ? value : null;
}

function count(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function flag(value: unknown): boolean | null {
  return typeof value === "boolean" ? value : null;
}

function providerOf(value: unknown): ConnectionProvider | null {
  const raw = text(value);
  return raw !== null && PROVIDER_IDS.has(raw) ? (raw as ConnectionProvider) : null;
}

export function safeProfileUrl(raw: unknown, provider: ConnectionProvider): string | null {
  const candidate = text(raw);
  if (candidate === null) {
    return null;
  }
  let url: URL;
  try {
    url = new URL(candidate);
  } catch {
    return null;
  }
  if (url.protocol !== "https:" || url.username !== "" || url.password !== "" || url.port !== "") {
    return null;
  }
  const hosts = providerInfo(provider).hosts;
  if (hosts !== null && !hosts.includes(url.hostname)) {
    return null;
  }
  return url.href;
}

export function readMetadata(raw: unknown): ConnectionMetadata {
  const entry = record(raw) ?? {};
  const creator = text(entry.creator);
  return {
    member_since: count(entry.member_since),
    followers: count(entry.followers),
    repositories: count(entry.repositories),
    premium: flag(entry.premium),
    creator: creator === "partner" || creator === "affiliate" ? creator : null,
    verified_at: count(entry.verified_at),
  };
}

export function hasMetadata(metadata: ConnectionMetadata | null): boolean {
  return (
    metadata !== null &&
    (metadata.member_since !== null ||
      metadata.followers !== null ||
      metadata.repositories !== null ||
      metadata.premium !== null ||
      metadata.creator !== null ||
      metadata.verified_at !== null)
  );
}

export function readUserConnection(raw: unknown): UserConnection | null {
  const entry = record(raw);
  const id = text(entry?.id);
  const provider = providerOf(entry?.provider);
  const name = text(entry?.name);
  if (entry === null || id === null || provider === null || name === null || entry.verified !== true) {
    return null;
  }
  return {
    id,
    provider,
    external_id: text(entry.external_id) ?? "",
    name,
    profile_url: safeProfileUrl(entry.profile_url, provider),
    verified: true,
    metadata: readMetadata(entry.metadata),
    show_on_profile: entry.show_on_profile !== false,
    show_metadata: entry.show_metadata !== false,
    show_activity: entry.show_activity === true,
    refreshable: entry.refreshable === true,
    created_at: count(entry.created_at) ?? 0,
    refreshed_at: count(entry.refreshed_at) ?? 0,
  };
}

export function readPublicConnection(raw: unknown): PublicConnection | null {
  const entry = record(raw);
  const id = text(entry?.id);
  const provider = providerOf(entry?.provider);
  const name = text(entry?.name);
  if (entry === null || id === null || provider === null || name === null || entry.verified !== true) {
    return null;
  }
  const metadata = record(entry.metadata) === null ? null : readMetadata(entry.metadata);
  return {
    id,
    provider,
    name,
    profile_url: safeProfileUrl(entry.profile_url, provider),
    verified: true,
    metadata: hasMetadata(metadata) ? metadata : null,
  };
}

function listOf<T>(raw: unknown, read: (item: unknown) => T | null): T[] {
  return Array.isArray(raw)
    ? raw.flatMap((item) => {
        const value = read(item);
        return value === null ? [] : [value];
      })
    : [];
}

export function readConnections(raw: unknown): UserConnection[] {
  return listOf(raw, readUserConnection);
}

export function readPublicConnections(raw: unknown): PublicConnection[] {
  return listOf(raw, readPublicConnection);
}

export function readProviders(raw: unknown): ProviderAvailability[] {
  return listOf(raw, (item) => {
    const entry = record(item);
    const provider = providerOf(entry?.provider);
    const method = text(entry?.method);
    if (entry === null || provider === null || method === null || !METHODS.has(method)) {
      return null;
    }
    const category = text(entry.category);
    return {
      provider,
      method: method as ProviderMethod,
      category: category !== null && CATEGORIES.has(category) ? (category as ProviderCategory) : providerInfo(provider).category,
      available: entry.available === true,
      refreshable: entry.refreshable === true,
      activity: entry.activity === true,
    };
  });
}

export function readChallenge(raw: unknown): DomainChallenge | null {
  const entry = record(raw);
  const domain = text(entry?.domain);
  const token = text(entry?.token);
  const name = text(entry?.record_name);
  const value = text(entry?.record_value);
  const wellKnown = text(entry?.well_known_url);
  if (entry === null || domain === null || token === null || name === null || value === null || wellKnown === null) {
    return null;
  }
  return {
    domain,
    token,
    record_name: name,
    record_value: value,
    well_known_url: wellKnown,
    expires_at: count(entry.expires_at) ?? 0,
  };
}

export function readConnectionsUpdate(payload: Record<string, unknown>): UserConnection[] | null {
  return Array.isArray(payload.connections) ? readConnections(payload.connections) : null;
}

export function normalizedDomain(raw: string): string | null {
  const domain = raw.trim().replace(/\.+$/, "").toLowerCase();
  if (domain === "" || domain.length > DOMAIN_MAX) {
    return null;
  }
  const labels = domain.split(".");
  if (labels.length < 2) {
    return null;
  }
  const wellFormed = labels.every(
    (label) => /^[a-z0-9-]{1,63}$/.test(label) && !label.startsWith("-") && !label.endsWith("-"),
  );
  const top = labels[labels.length - 1];
  if (!wellFormed || /^[0-9]+$/.test(top) || top.length < 2 || RESERVED_SUFFIXES.has(top)) {
    return null;
  }
  return domain;
}

function dateLabel(seconds: number, locale: string, timeZone: string | undefined): string {
  return new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", year: "numeric", timeZone }).format(
    new Date(seconds * 1000),
  );
}

function amount(value: number, singular: string, plural: string, locale: string): string {
  return `${new Intl.NumberFormat(locale).format(value)} ${value > 1 ? plural : singular}`;
}

export function metadataLine(
  provider: ConnectionProvider,
  metadata: ConnectionMetadata | null,
  locale = "fr-FR",
  timeZone?: string,
): string | null {
  if (metadata === null || !hasMetadata(metadata)) {
    return null;
  }
  const parts: string[] = [];
  if (metadata.creator !== null) {
    parts.push(metadata.creator === "partner" ? "Partenaire Twitch" : "Affilié Twitch");
  }
  if (metadata.premium === true) {
    parts.push("Spotify Premium");
  }
  if (metadata.member_since !== null) {
    parts.push(`Membre depuis ${dateLabel(metadata.member_since, locale, timeZone)}`);
  }
  if (provider === "domain" && metadata.verified_at !== null) {
    parts.push(`Vérifié le ${dateLabel(metadata.verified_at, locale, timeZone)}`);
  }
  if (metadata.followers !== null) {
    parts.push(amount(metadata.followers, "abonné", "abonnés", locale));
  }
  if (metadata.repositories !== null) {
    parts.push(amount(metadata.repositories, "dépôt public", "dépôts publics", locale));
  }
  return parts.length === 0 ? null : parts.join(" · ");
}

export function countLabel(total: number): string {
  if (total === 0) {
    return "Aucune connexion";
  }
  return `${total} connexion${total > 1 ? "s" : ""}`;
}

export function unavailableHint(provider: ConnectionProvider): string {
  const label = providerInfo(provider).label;
  if (provider === "domain") {
    return "La vérification de domaine n'est pas configurée sur ce serveur (aucun résolveur DNS).";
  }
  if (provider === "riot") {
    return "Riot Games n'est pas configuré sur ce serveur rcord : l'administrateur doit y déclarer une application Riot Sign On approuvée par Riot.";
  }
  if (provider === "bluesky") {
    return "Bluesky n'est pas activé sur ce serveur rcord : l'administrateur doit l'activer et publier le serveur en https.";
  }
  return `${label} n'est pas configuré sur ce serveur rcord : l'administrateur doit renseigner ses identifiants OAuth.`;
}

export function riotIdParts(name: string): RiotIdParts | null {
  const separator = name.lastIndexOf("#");
  if (separator <= 0 || separator === name.length - 1) {
    return null;
  }
  return { game: name.slice(0, separator), tag: name.slice(separator + 1) };
}

export function taggedLabel(provider: ConnectionProvider): string | null {
  if (provider === "riot") {
    return "Riot ID";
  }
  return provider === "battlenet" ? "BattleTag" : null;
}

export function quietLine(provider: ConnectionProvider): string {
  if (provider === "riot") {
    return "Riot ID vérifié par Riot Games. Après un changement de Riot ID, cliquez sur « Actualiser ».";
  }
  if (provider === "battlenet") {
    return "BattleTag vérifié par Battle.net. Après un changement de BattleTag, cliquez sur « Actualiser ».";
  }
  return "Aucun détail public pour ce compte.";
}

export function offeredProviders(
  availability: readonly ProviderAvailability[],
  filter: CategoryFilter,
): ProviderInfo[] {
  return PROVIDERS.filter((provider) =>
    availability.some(
      (entry) =>
        entry.provider === provider.id && entry.available && (filter === "all" || entry.category === filter),
    ),
  );
}

export function filterCount(availability: readonly ProviderAvailability[], filter: CategoryFilter): number {
  return offeredProviders(availability, filter).length;
}

export function normalizedHandle(raw: string): string | null {
  const handle = raw.trim().replace(/^@/, "").replace(/\.+$/, "").toLowerCase();
  if (handle === "" || handle.length > HANDLE_MAX) {
    return null;
  }
  if (handle.startsWith("did:plc:")) {
    return /^did:plc:[a-z2-7]{24}$/.test(handle) ? handle : null;
  }
  if (handle.startsWith("did:web:")) {
    const host = normalizedDomain(handle.slice("did:web:".length));
    return host === null ? null : `did:web:${host}`;
  }
  return handle.startsWith("did:") ? null : normalizedDomain(handle);
}

export function claimCode(raw: string): string | null {
  const code = raw.replace(/[\s-]+/g, "").toUpperCase();
  return code.length === CLAIM_CODE_LENGTH && CLAIM_ALPHABET.test(code) ? code : null;
}

export function codeFlowNeeded(desktop: boolean, base: string, origin: string): boolean {
  if (desktop) {
    return true;
  }
  if (base === "") {
    return false;
  }
  try {
    return new URL(base).origin !== origin;
  } catch {
    return true;
  }
}

export function detailRows(
  connection: UserConnection,
  locale = "fr-FR",
  timeZone?: string,
): DetailRow[] {
  const rows: DetailRow[] = [{ label: "Service", value: providerInfo(connection.provider).label }];
  if (connection.provider === "bluesky" && connection.external_id !== "") {
    rows.push({ label: "Identifiant", value: connection.external_id });
  }
  if (connection.created_at > 0) {
    rows.push({ label: "Relié le", value: dateLabel(connection.created_at, locale, timeZone) });
  }
  if (connection.refreshed_at > 0) {
    rows.push({ label: "Dernière vérification", value: dateLabel(connection.refreshed_at, locale, timeZone) });
  }
  return rows;
}

export function replaceConnection(list: readonly UserConnection[], updated: UserConnection): UserConnection[] {
  const found = list.some((entry) => entry.id === updated.id);
  return found ? list.map((entry) => (entry.id === updated.id ? updated : entry)) : [...list, updated];
}

export function connectionError(code: number | null, status: number): string {
  if (code !== null && CONNECTION_ERRORS[code] !== undefined) {
    return CONNECTION_ERRORS[code];
  }
  if (status === 429) {
    return "Trop de tentatives : patientez une minute avant de recommencer.";
  }
  if (status === 503) {
    return "Ce service n'est pas disponible sur ce serveur pour le moment.";
  }
  return "L'opération n'a pas abouti. Réessayez dans un instant.";
}
