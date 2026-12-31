import { PERMISSION_FLAGS } from "./permissionFlags";
import type { PermissionFlag } from "./permissionFlags";

export type OauthScope = "identify" | "email" | "guilds" | "guilds.members.read" | "bot" | "applications.commands";

export type AuthorizationQuery = {
  client_id: string;
  redirect_uri?: string;
  response_type?: string;
  scope: string;
  code_challenge?: string;
  code_challenge_method?: string;
};

export type AuthorizationFault = "invalid_request" | "invalid_scope" | "unsupported_response_type";

export type AuthorizationPreview = {
  account_id: string;
  application_id: string;
  name: string;
  description: string;
  icon_url: string | null;
  verified: boolean;
  scopes: OauthScope[];
  returns_to?: { uri: string; host: string; local: boolean };
  fault?: AuthorizationFault;
  email?: string;
  sheltered: boolean;
  personal?: { account_id: string; verified: boolean; installed?: boolean };
};

export type AuthorizationOutcome = { location?: string; installed_in?: string; installed_for_you?: boolean };

export type AuthorizedApp = {
  application_id: string;
  name: string;
  icon_url: string | null;
  verified: boolean;
  scopes: OauthScope[];
  created_at: number;
  last_used_at?: number;
};

export type AppOauthSettings = {
  application_id: string;
  redirect_uris: string[];
  public_client: boolean;
  has_secret: boolean;
  version: number;
};

export type SignInRequest = {
  query: AuthorizationQuery;
  state: string | null;
  guildId: string | null;
  onlyThatGuild: boolean;
  permissions: number;
};

export type LinkChoices = {
  clientId: string;
  redirectUri: string | null;
  scopes: readonly OauthScope[];
  permissions: number;
  publicClient: boolean;
};

export const REDIRECTS_MAX = 10;
export const REDIRECT_CHARS = 512;
export const OAUTH_AUTHORIZATIONS_UPDATE = "OAUTH_AUTHORIZATIONS_UPDATE";
export const CHALLENGE_PLACEHOLDER = "DEFI_PKCE_DE_VOTRE_SITE";
export const STATE_PLACEHOLDER = "VALEUR_ALEATOIRE_DE_VOTRE_SITE";

const STATE_CHARS = 1_024;
const NAMED_PERMISSIONS = BigInt(PERMISSION_FLAGS.reduce((all, flag) => all | flag.bit, 0));
const READ_ONCE = [
  "client_id",
  "redirect_uri",
  "response_type",
  "scope",
  "state",
  "code_challenge",
  "code_challenge_method",
  "guild_id",
  "disable_guild_select",
  "permissions",
] as const;

export const SCOPES: ReadonlyArray<{ id: OauthScope; label: string; hint: string }> = [
  { id: "identify", label: "Identité", hint: "Identifiant, nom d'utilisateur, nom d'affichage, avatar et bannière." },
  { id: "email", label: "Adresse e-mail", hint: "Seulement si elle est vérifiée et si la personne l'accepte." },
  { id: "guilds", label: "Liste des serveurs", hint: "Nom et image de chaque serveur, propriétaire ou non, permissions." },
  {
    id: "guilds.members.read",
    label: "Fiche de membre",
    hint: "Pseudo, rôles et date d'arrivée de la personne dans un de ses serveurs.",
  },
  { id: "bot", label: "Robot", hint: "Ajoute le robot de l'application à un serveur que la personne gère." },
  {
    id: "applications.commands",
    label: "Commandes",
    hint: "Avec « Robot » : ses commandes arrivent dans le serveur. Sans « Robot » : l'application s'installe pour la personne.",
  },
];

const RIGHTS: Readonly<Record<OauthScope, string>> = {
  identify: "Voir votre identifiant, vos noms, votre avatar et votre bannière",
  email: "Voir votre adresse e-mail",
  guilds: "Voir la liste de vos serveurs",
  "guilds.members.read": "Voir votre pseudo et vos rôles dans vos serveurs",
  bot: "A ajouté un robot à un de vos serveurs",
  "applications.commands": "Propose ses commandes",
};

const FORBIDDEN: readonly string[] = [
  "Lire ou envoyer des messages en votre nom, privés compris",
  "Ouvrir vos conversations secrètes",
  "Connaître ou changer votre mot de passe",
  "Utiliser l'administration de rcord",
];

const FORBIDDEN_TO_PERSONAL: readonly string[] = [
  "Lire un message que vous ne lui envoyez pas, même privé",
  "Écrire sans une commande de votre part",
  ...FORBIDDEN.slice(1),
];

export function forbiddenTo(personal: boolean): readonly string[] {
  return personal ? FORBIDDEN_TO_PERSONAL : FORBIDDEN;
}

export const FAULTS: Readonly<Record<AuthorizationFault, string>> = {
  invalid_request: "Il manque une information à la demande de ce site, ou elle est mal écrite.",
  invalid_scope: "Ce site demande un droit que rcord ne donne pas, ou des droits qui ne vont pas ensemble.",
  unsupported_response_type: "Ce site utilise une façon de se connecter que rcord n'accepte pas.",
};

export function rightLabel(scope: OauthScope): string {
  return RIGHTS[scope] ?? scope;
}

function written(text: string): boolean {
  return [...text].length <= STATE_CHARS && !/\p{Cc}/u.test(text);
}

export function readRequest(search: string): SignInRequest | null {
  const params = new URLSearchParams(search);
  const read = (name: (typeof READ_ONCE)[number]): string | null => params.get(name);
  const state = read("state");
  const clientId = read("client_id") ?? "";
  if (
    READ_ONCE.some((name) => params.getAll(name).length > 1) ||
    !/^\d{1,20}$/.test(clientId) ||
    (state !== null && !written(state))
  ) {
    return null;
  }
  const query: AuthorizationQuery = { client_id: clientId, scope: read("scope") ?? "" };
  for (const name of ["redirect_uri", "response_type", "code_challenge", "code_challenge_method"] as const) {
    const value = read(name);
    if (value !== null) {
      query[name] = value;
    }
  }
  const asked = read("guild_id") ?? "";
  const guildId = /^\d{1,20}$/.test(asked) ? asked : null;
  const permissions = read("permissions") ?? "";
  return {
    query,
    state,
    guildId,
    onlyThatGuild: guildId !== null && read("disable_guild_select") === "true",
    permissions: /^\d{1,20}$/.test(permissions) ? Number(BigInt(permissions) & NAMED_PERMISSIONS) : 0,
  };
}

export function requestedFlags(permissions: number): PermissionFlag[] {
  return PERMISSION_FLAGS.filter((flag) => (permissions & flag.bit) !== 0);
}

export function neededScopes(scopes: readonly OauthScope[]): OauthScope[] {
  const wanted = new Set(scopes);
  if (wanted.has("email") || wanted.has("guilds") || wanted.has("guilds.members.read")) {
    wanted.add("identify");
  }
  return SCOPES.map((scope) => scope.id).filter((scope) => wanted.has(scope));
}

export function signsIn(scopes: readonly OauthScope[]): boolean {
  return scopes.some((scope) => scope !== "bot" && scope !== "applications.commands");
}

export function authorizeLink(origin: string, choices: LinkChoices): string {
  const scopes = neededScopes(choices.scopes);
  const params: Array<[string, string]> = [["client_id", choices.clientId]];
  if (signsIn(scopes)) {
    params.push(["response_type", "code"], ["redirect_uri", choices.redirectUri ?? ""]);
  }
  params.push(["scope", scopes.join(" ")]);
  if (scopes.includes("bot")) {
    params.push(["permissions", String(choices.permissions)]);
  }
  if (signsIn(scopes)) {
    params.push(["state", STATE_PLACEHOLDER]);
    if (choices.publicClient) {
      params.push(["code_challenge", CHALLENGE_PLACEHOLDER], ["code_challenge_method", "S256"]);
    }
  }
  const text = params.map(([name, value]) => `${name}=${encodeURIComponent(value)}`).join("&");
  return `${origin.replace(/\/+$/, "")}/oauth2/authorize?${text}`;
}

export function redirectProblem(address: string): string | null {
  if ([...address].length > REDIRECT_CHARS) {
    return `Cette adresse dépasse ${REDIRECT_CHARS} caractères.`;
  }
  let read: URL;
  try {
    read = new URL(address);
  } catch {
    return "Écrivez l'adresse complète, par exemple https://site.example/retour.";
  }
  if (address.includes("#")) {
    return "Une adresse de retour ne contient pas de « # ».";
  }
  if (read.username !== "" || read.password !== "") {
    return "Une adresse de retour ne contient ni nom ni mot de passe.";
  }
  const local = read.hostname === "localhost" || read.hostname === "[::1]" || /^127(?:\.\d{1,3}){3}$/.test(read.hostname);
  if (read.protocol !== "https:" && !(read.protocol === "http:" && local)) {
    return "Une adresse de retour commence par https:// (http:// seulement vers votre propre appareil).";
  }
  if (read.href !== address) {
    return `Écrivez-la exactement ainsi : ${read.href}`;
  }
  return null;
}
