import { asked } from "./admission";
import type { Outcome } from "./admission";
import { AccountChanged, ApiError, idSegment, request, sameAccount } from "./api";
import type {
  AppOauthSettings,
  AuthorizationOutcome,
  AuthorizationPreview,
  AuthorizationQuery,
  AuthorizedApp,
  SignInRequest,
} from "./oauth";
import { installRefusal } from "./personalApps";
import { describe } from "./store";

export type RefusalKind = "unknown-site" | "unknown-address" | "account" | "request" | "other";

export type Decision = {
  accepted: boolean;
  shareEmail: boolean;
  shareGuilds: boolean;
  guildId: string | null;
  permissions: number | null;
};

const REFUSALS: Readonly<Record<number, string>> = {
  404: "Cette application n'existe plus.",
  40183: "Ces réglages ont changé dans un autre onglet. Rien n'a été enregistré : la liste vient d'être relue.",
  40193: "rcord refuse une de ces adresses de retour : vérifiez-les une par une.",
};

export function refusalKind(failure: unknown): RefusalKind {
  if (failure instanceof AccountChanged) {
    return "account";
  }
  if (!(failure instanceof ApiError)) {
    return "other";
  }
  if (failure.code === 40194) {
    return "account";
  }
  if (failure.code === 40183) {
    return "request";
  }
  if (failure.code === 40193) {
    return "unknown-address";
  }
  return failure.status === 404 ? "unknown-site" : "other";
}

export function refusalText(failure: unknown, robot: boolean): string {
  if (failure instanceof ApiError) {
    if (failure.code === 40195) {
      return "Vous avez déjà autorisé 100 applications : retirez-en une dans Paramètres, Connexions & Applications autorisées.";
    }
    if (failure.code === 40197 || failure.code === 40198) {
      return installRefusal(failure).text;
    }
    if (robot && failure.status === 403 && failure.code === 40003) {
      return "Il faut la permission « Gérer le serveur » pour ajouter un robot, et le robot ne doit pas y être banni.";
    }
  }
  return describe(failure);
}

export async function previewSignIn(query: AuthorizationQuery): Promise<AuthorizationPreview> {
  const same = sameAccount();
  const preview = await request<AuthorizationPreview>("POST", "/oauth2/authorize/preview", query);
  same();
  return preview;
}

export async function answerSignIn(
  asking: SignInRequest,
  shown: AuthorizationPreview,
  decision: Decision,
): Promise<AuthorizationOutcome> {
  const same = sameAccount();
  const outcome = await request<AuthorizationOutcome>("POST", "/oauth2/authorize", {
    ...asking.query,
    ...(asking.state === null ? {} : { state: asking.state }),
    account_id: shown.account_id,
    shown: { name: shown.name, icon_url: shown.icon_url, verified: shown.verified },
    accepted: decision.accepted,
    share_email: decision.shareEmail,
    share_guilds: decision.shareGuilds,
    ...(decision.guildId === null ? {} : { guild_id: decision.guildId }),
    ...(decision.permissions === null ? {} : { permissions: decision.permissions }),
  });
  same();
  return outcome;
}

export function authorizedApps(): Promise<Outcome<AuthorizedApp[]>> {
  return asked(() => request<AuthorizedApp[]>("GET", "/oauth2/authorizations"));
}

export function revokeApp(applicationId: string): Promise<Outcome<AuthorizedApp[]>> {
  return asked(() => request<AuthorizedApp[]>("DELETE", `/oauth2/authorizations/${idSegment(applicationId)}`));
}

export function oauthSettings(applicationId: string): Promise<Outcome<AppOauthSettings>> {
  return asked(() => request<AppOauthSettings>("GET", `/applications/${idSegment(applicationId)}/oauth2`), REFUSALS);
}

export function saveOauthSettings(
  known: AppOauthSettings,
  redirectUris: readonly string[],
  publicClient: boolean,
): Promise<Outcome<AppOauthSettings>> {
  return asked(
    () =>
      request<AppOauthSettings>("PUT", `/applications/${idSegment(known.application_id)}/oauth2`, {
        redirect_uris: redirectUris,
        public_client: publicClient,
        version: known.version,
      }),
    REFUSALS,
  );
}

export function resetOauthSecret(
  known: AppOauthSettings,
): Promise<Outcome<{ client_secret: string; settings: AppOauthSettings }>> {
  return asked(
    () => request("POST", `/applications/${idSegment(known.application_id)}/oauth2/reset-secret`, { version: known.version }),
    REFUSALS,
  );
}
