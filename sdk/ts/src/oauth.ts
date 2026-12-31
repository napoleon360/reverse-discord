import { API_PREFIX, normalizeBaseUrl, requireSecureTransport } from "./constants.ts";
import { BuilderError } from "./errors.ts";
import type { FetchLike } from "./rest.ts";
import type { Snowflake } from "./types.ts";

export type OAuthScope = "identify" | "email" | "guilds" | "guilds.members.read" | "bot" | "applications.commands";

export interface PkcePair {
  verifier: string;
  challenge: string;
  method: "S256";
}

export interface OAuthClientOptions {
  baseUrl: string;
  clientId: Snowflake;
  clientSecret?: string;
  redirectUri?: string;
  fetch?: FetchLike;
  timeoutMs?: number;
  allowInsecure?: boolean;
}

export interface AuthorizeUrlOptions {
  scopes: readonly OAuthScope[];
  state?: string;
  codeChallenge?: string;
  codeChallengeMethod?: "S256";
  guildId?: Snowflake;
  lockGuild?: boolean;
  permissions?: number;
}

export interface SignInStart {
  url: string;
  state: string;
  codeVerifier: string;
}

export interface OAuthTokens {
  accessToken: string;
  refreshToken: string;
  expiresAt: number;
  scopes: string[];
}

export interface OAuthUser {
  id: Snowflake;
  username: string;
  display_name: string | null;
  avatar_url: string | null;
  banner_url: string | null;
  email?: string;
  verified?: boolean;
}

export interface OAuthGuild {
  id: Snowflake;
  name: string;
  icon_url: string | null;
  banner_url: string | null;
  owner: boolean;
  permissions: number;
}

export interface OAuthMember {
  guild_id: Snowflake;
  user_id: Snowflake;
  nick: string | null;
  role_ids: Snowflake[];
  joined_at: number;
}

export class OAuthError extends Error {
  readonly status: number;
  readonly error: string;
  readonly retryAfterMs: number | null;

  constructor(status: number, error: string, description: string, retryAfterMs: number | null = null) {
    super(description === "" ? `rcord refused the OAuth request: ${error}` : `rcord refused the OAuth request: ${error} (${description})`);
    this.name = "OAuthError";
    this.status = status;
    this.error = error;
    this.retryAfterMs = retryAfterMs;
  }
}

export const OAUTH_SCOPES: readonly OAuthScope[] = ["identify", "email", "guilds", "guilds.members.read", "bot", "applications.commands"];

const VERIFIER = /^[A-Za-z0-9\-._~]{43,128}$/;
const CHALLENGE = /^[A-Za-z0-9\-_]{43}$/;
const CLIENT_ID = /^\d{1,20}$/;
const TIMEOUT_MS = 10_000;
const HIDDEN = Symbol.for("nodejs.util.inspect.custom");

function base64url(bytes: Uint8Array): string {
  return btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

export function randomToken(bytes = 32): string {
  return base64url(crypto.getRandomValues(new Uint8Array(bytes)));
}

export async function pkcePair(verifier: string = randomToken(48)): Promise<PkcePair> {
  if (!VERIFIER.test(verifier)) {
    throw new BuilderError("a PKCE code verifier holds 43 to 128 letters, digits, '-', '.', '_' or '~'");
  }
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier));
  return { verifier, challenge: base64url(new Uint8Array(digest)), method: "S256" };
}

export function sameSecret(left: string, right: string): boolean {
  const encoder = new TextEncoder();
  const a = encoder.encode(left);
  const b = encoder.encode(right);
  let gap = a.length ^ b.length;
  for (let index = 0; index < a.length; index += 1) {
    gap |= (a[index] ?? 0) ^ (b[index % Math.max(b.length, 1)] ?? 0);
  }
  return gap === 0;
}

function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}

export class OAuthClient {
  readonly baseUrl: string;
  readonly clientId: Snowflake;
  readonly redirectUri: string | null;
  #secret: string | null;
  #fetch: FetchLike;
  #timeoutMs: number;

  constructor(options: OAuthClientOptions) {
    this.baseUrl = normalizeBaseUrl(options.baseUrl);
    requireSecureTransport(this.baseUrl, options.allowInsecure === true);
    if (!CLIENT_ID.test(options.clientId)) {
      throw new BuilderError("clientId is the identifier of the application, digits only");
    }
    this.clientId = options.clientId;
    this.redirectUri = options.redirectUri ?? null;
    this.#secret = options.clientSecret === undefined || options.clientSecret === "" ? null : options.clientSecret;
    this.#fetch = options.fetch ?? ((input, init) => fetch(input, init));
    this.#timeoutMs = options.timeoutMs ?? TIMEOUT_MS;
  }

  get isPublic(): boolean {
    return this.#secret === null;
  }

  toJSON(): { baseUrl: string; clientId: Snowflake; redirectUri: string | null } {
    return { baseUrl: this.baseUrl, clientId: this.clientId, redirectUri: this.redirectUri };
  }

  [HIDDEN](): string {
    return `OAuthClient ${JSON.stringify(this)}`;
  }

  authorizeUrl(options: AuthorizeUrlOptions): string {
    const scopes = [...new Set(options.scopes)];
    const unknown = scopes.find((scope) => !OAUTH_SCOPES.includes(scope));
    if (scopes.length === 0 || unknown !== undefined) {
      throw new BuilderError(unknown === undefined ? "an authorization asks for at least one scope" : `rcord knows no scope ${JSON.stringify(unknown)}`);
    }
    if (options.codeChallengeMethod !== undefined && options.codeChallengeMethod !== "S256") {
      throw new BuilderError("rcord only accepts the S256 PKCE method, never plain");
    }
    const signsIn = scopes.some((scope) => scope !== "bot" && scope !== "applications.commands");
    const query = new URLSearchParams({ client_id: this.clientId, scope: scopes.join(" ") });
    if (signsIn) {
      if (this.redirectUri === null) {
        throw new BuilderError("signing in needs the redirectUri registered for the application");
      }
      if (options.state === undefined || options.state === "") {
        throw new BuilderError("signing in needs a state: use start(), or an unpredictable value of your own");
      }
      if (this.isPublic && options.codeChallenge === undefined) {
        throw new BuilderError("a public application signs in with PKCE: use start(), or give codeChallenge");
      }
      query.set("response_type", "code");
      query.set("redirect_uri", this.redirectUri);
    }
    if (options.state !== undefined) {
      query.set("state", options.state);
    }
    if (options.codeChallenge !== undefined) {
      if (!CHALLENGE.test(options.codeChallenge)) {
        throw new BuilderError("codeChallenge is the base64url SHA-256 of the verifier, 43 characters");
      }
      query.set("code_challenge", options.codeChallenge);
      query.set("code_challenge_method", "S256");
    }
    if (options.guildId !== undefined) {
      query.set("guild_id", options.guildId);
      if (options.lockGuild === true) {
        query.set("disable_guild_select", "true");
      }
    }
    if (options.permissions !== undefined) {
      query.set("permissions", String(options.permissions));
    }
    return `${this.baseUrl}/oauth2/authorize?${query.toString()}`;
  }

  async start(options: Omit<AuthorizeUrlOptions, "state" | "codeChallenge" | "codeChallengeMethod">): Promise<SignInStart> {
    if (options.scopes.every((scope) => scope === "bot" || scope === "applications.commands")) {
      throw new BuilderError("start() is for signing in: an installation alone is a plain authorizeUrl()");
    }
    const state = randomToken();
    const pair = await pkcePair();
    return { url: this.authorizeUrl({ ...options, state, codeChallenge: pair.challenge }), state, codeVerifier: pair.verifier };
  }

  readCallback(url: string, expectedState: string): string {
    const query = new URL(url, this.redirectUri ?? this.baseUrl).searchParams;
    const state = query.get("state");
    if (expectedState === "" || state === null || !sameSecret(state, expectedState)) {
      throw new OAuthError(400, "invalid_state", "this answer does not belong to the request that was started here");
    }
    const error = query.get("error");
    if (error !== null) {
      throw new OAuthError(400, error, query.get("error_description") ?? "");
    }
    const code = query.get("code");
    if (code === null || code === "") {
      throw new OAuthError(400, "invalid_request", "the answer carries no code");
    }
    return code;
  }

  exchangeCode(code: string, codeVerifier?: string): Promise<OAuthTokens> {
    if (this.redirectUri === null) {
      throw new BuilderError("exchanging a code needs the redirectUri of the request");
    }
    return this.#tokens({
      grant_type: "authorization_code",
      code,
      redirect_uri: this.redirectUri,
      ...(codeVerifier === undefined ? {} : { code_verifier: codeVerifier }),
    });
  }

  refresh(refreshToken: string, scopes?: readonly OAuthScope[]): Promise<OAuthTokens> {
    return this.#tokens({
      grant_type: "refresh_token",
      refresh_token: refreshToken,
      ...(scopes === undefined ? {} : { scope: scopes.join(" ") }),
    });
  }

  async revoke(token: string): Promise<void> {
    await this.#form("/oauth2/token/revoke", { token });
  }

  user(accessToken: string): Promise<OAuthUser> {
    return this.#read<OAuthUser>("/oauth2/users/@me", accessToken);
  }

  guilds(accessToken: string): Promise<OAuthGuild[]> {
    return this.#read<OAuthGuild[]>("/oauth2/users/@me/guilds", accessToken);
  }

  member(accessToken: string, guildId: Snowflake): Promise<OAuthMember> {
    if (!CLIENT_ID.test(guildId)) {
      throw new BuilderError("guildId holds digits only");
    }
    return this.#read<OAuthMember>(`/oauth2/users/@me/guilds/${guildId}/member`, accessToken);
  }

  async #tokens(fields: Record<string, string>): Promise<OAuthTokens> {
    const asked = Date.now();
    const answer = (await this.#form("/oauth2/token", fields)) as Record<string, unknown> | null;
    const accessToken = text(answer?.access_token);
    const refreshToken = text(answer?.refresh_token);
    const lasts = answer?.expires_in;
    if (accessToken === "" || refreshToken === "" || typeof lasts !== "number") {
      throw new OAuthError(502, "invalid_response", "rcord did not answer with tokens");
    }
    return { accessToken, refreshToken, expiresAt: asked + lasts * 1000, scopes: text(answer?.scope).split(" ").filter((scope) => scope !== "") };
  }

  #form(path: string, fields: Record<string, string>): Promise<unknown> {
    const secret = this.#secret;
    const body = new URLSearchParams(secret === null ? { client_id: this.clientId, ...fields } : fields);
    return this.#send(path, [secret, ...Object.values(fields)], {
      method: "POST",
      headers: {
        "Content-Type": "application/x-www-form-urlencoded",
        ...(secret === null ? {} : { Authorization: `Basic ${btoa(`${this.clientId}:${secret}`)}` }),
      },
      body: body.toString(),
    });
  }

  async #read<T>(path: string, accessToken: string): Promise<T> {
    return (await this.#send(path, [accessToken], { method: "GET", headers: { Authorization: `Bearer ${accessToken}` } })) as T;
  }

  async #send(path: string, secrets: ReadonlyArray<string | null>, init: RequestInit): Promise<unknown> {
    let response: Response;
    let received: string;
    try {
      response = await this.#fetch(`${this.baseUrl}${API_PREFIX}${path}`, { ...init, redirect: "error", signal: AbortSignal.timeout(this.#timeoutMs) });
      received = await response.text();
    } catch (cause) {
      throw new OAuthError(0, "unreachable", this.#cleaned(String(cause), secrets));
    }
    let parsed: unknown = null;
    try {
      parsed = received === "" ? null : JSON.parse(received);
    } catch {
      parsed = null;
    }
    if (response.ok) {
      return parsed;
    }
    const refused = (typeof parsed === "object" && parsed !== null ? parsed : {}) as Record<string, unknown>;
    const wait = Number(response.headers.get("Retry-After") ?? "");
    throw new OAuthError(
      response.status,
      text(refused.error) || "server_error",
      this.#cleaned(text(refused.error_description) || text(refused.message), secrets),
      Number.isFinite(wait) && wait > 0 ? wait * 1000 : null,
    );
  }

  #cleaned(message: string, secrets: ReadonlyArray<string | null>): string {
    return secrets.reduce<string>((left, secret) => (secret === null || secret.length < 8 ? left : left.split(secret).join("***")), message);
  }
}
