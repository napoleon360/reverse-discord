import type { InstanceInfo } from "./api";
import type {
  AuthenticationCredential,
  Ceremony,
  CreationOptions,
  RegistrationCredential,
  RequestOptions,
} from "./accountApi";
import { coversHost, hostOf, toBytes, toText } from "./passkeyCodec";
import { DESKTOP } from "./platform";

function windowsDesktop(): boolean {
  return DESKTOP && typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent);
}

export { coversHost, hostOf };

export function passkeysUsable(info: InstanceInfo | null, server: string): boolean {
  const rpId = info?.webauthn_rp_id ?? null;
  if (info?.passkeys_enabled !== true || rpId === null || rpId === "") {
    return false;
  }
  if (DESKTOP) {
    return windowsDesktop() && coversHost(rpId, hostOf(server));
  }
  return (
    typeof window !== "undefined" &&
    window.isSecureContext &&
    typeof window.PublicKeyCredential === "function" &&
    coversHost(rpId, window.location.hostname.toLowerCase())
  );
}

function descriptors(list: { type: string; id: string; transports?: string[] }[]): PublicKeyCredentialDescriptor[] {
  return list.map((item) => ({
    type: "public-key",
    id: toBytes(item.id),
    transports: (item.transports ?? []) as AuthenticatorTransport[],
  }));
}

async function webCreate(options: CreationOptions): Promise<RegistrationCredential> {
  const publicKey: PublicKeyCredentialCreationOptions = {
    rp: options.rp,
    user: { id: toBytes(options.user.id), name: options.user.name, displayName: options.user.displayName },
    challenge: toBytes(options.challenge),
    pubKeyCredParams: options.pubKeyCredParams.map((param) => ({ type: "public-key", alg: param.alg })),
    timeout: options.timeout,
    excludeCredentials: descriptors(options.excludeCredentials),
    authenticatorSelection: {
      residentKey: options.authenticatorSelection.residentKey as ResidentKeyRequirement,
      requireResidentKey: options.authenticatorSelection.requireResidentKey,
      userVerification: options.authenticatorSelection.userVerification as UserVerificationRequirement,
    },
    attestation: "none",
  };
  const credential = (await navigator.credentials.create({ publicKey })) as PublicKeyCredential | null;
  if (credential === null) {
    throw new DOMException("cancelled", "NotAllowedError");
  }
  const response = credential.response as AuthenticatorAttestationResponse;
  return {
    id: credential.id,
    rawId: toText(credential.rawId),
    type: credential.type,
    response: {
      clientDataJSON: toText(response.clientDataJSON),
      attestationObject: toText(response.attestationObject),
      transports: typeof response.getTransports === "function" ? response.getTransports() : [],
    },
  };
}

async function webGet(options: RequestOptions): Promise<AuthenticationCredential> {
  const publicKey: PublicKeyCredentialRequestOptions = {
    challenge: toBytes(options.challenge),
    timeout: options.timeout,
    rpId: options.rpId,
    allowCredentials: descriptors(options.allowCredentials),
    userVerification: options.userVerification as UserVerificationRequirement,
  };
  const credential = (await navigator.credentials.get({ publicKey })) as PublicKeyCredential | null;
  if (credential === null) {
    throw new DOMException("cancelled", "NotAllowedError");
  }
  const response = credential.response as AuthenticatorAssertionResponse;
  return {
    id: credential.id,
    rawId: toText(credential.rawId),
    type: credential.type,
    response: {
      clientDataJSON: toText(response.clientDataJSON),
      authenticatorData: toText(response.authenticatorData),
      signature: toText(response.signature),
      userHandle: response.userHandle === null ? null : toText(response.userHandle),
    },
  };
}

async function nativeCall<T>(command: string, ceremony: Ceremony<unknown>, server: string): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(command, {
    request: { options: JSON.stringify(ceremony.publicKey), origin: ceremony.origin, server },
  });
}

export function createPasskey(ceremony: Ceremony<CreationOptions>, server: string): Promise<RegistrationCredential> {
  return DESKTOP
    ? nativeCall<RegistrationCredential>("webauthn_register", ceremony, server)
    : webCreate(ceremony.publicKey);
}

export function usePasskey(ceremony: Ceremony<RequestOptions>, server: string): Promise<AuthenticationCredential> {
  return DESKTOP
    ? nativeCall<AuthenticationCredential>("webauthn_authenticate", ceremony, server)
    : webGet(ceremony.publicKey);
}

export function passkeyFailure(failure: unknown): string | null {
  const name =
    failure instanceof DOMException
      ? failure.name
      : typeof failure === "string"
        ? failure
        : failure instanceof Error
          ? failure.message
          : "";
  if (/NotAllowed|cancelled/i.test(name)) {
    return "Opération annulée ou délai dépassé.";
  }
  if (/InvalidState|already/i.test(name)) {
    return "Cette passkey est déjà enregistrée sur votre compte.";
  }
  if (/unsupported_platform|NotSupported/i.test(name)) {
    return "Les passkeys ne sont pas disponibles sur ce système.";
  }
  if (/rp_mismatch|Security/i.test(name)) {
    return "Cette instance ne correspond pas à l'adresse de connexion : passkey refusée.";
  }
  return null;
}
