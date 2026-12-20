export type SecretVaultStatus =
  | "loading"
  | "ready"
  | "missing"
  | "needs-recovery"
  | "needs-upgrade"
  | "revoked"
  | "devices-full"
  | "conflict"
  | "error";

export type PeerTrust = { keyId: string; verified: boolean; signingKeyId?: string | null; devices?: string[] };

export type PeerIdentity = { keyId: string; signingKeyId: string | null };

export const LOCKED_MESSAGE = "🔒 Clé absente de cet appareil : importez votre clé de récupération pour lire ce message.";
export const UNENCRYPTED_BADGE = "Non chiffré";

export function secretSendBlock(status: SecretVaultStatus, keyChanged: boolean, peerName: string): string | null {
  if (status === "missing") {
    return "Créez votre clé de chiffrement dans le panneau ci-dessus pour écrire dans cette conversation secrète.";
  }
  if (status === "needs-recovery") {
    return "Votre clé est sur un autre appareil : importez votre clé de récupération (panneau ci-dessus) pour écrire ici.";
  }
  if (status === "needs-upgrade") {
    return "Activez la confidentialité persistante (panneau ci-dessus) pour écrire dans cette conversation secrète.";
  }
  if (status === "revoked") {
    return "Cet appareil a été retiré de votre liste d'appareils : ajoutez-le de nouveau (panneau ci-dessus) pour écrire ici.";
  }
  if (status === "devices-full") {
    return "Votre compte a déjà 5 appareils : retirez-en un depuis un appareil autorisé (Paramètres, Chiffrement) pour écrire ici.";
  }
  if (status === "conflict") {
    return "Une autre clé a été publiée pour votre compte : choisissez la clé à garder (panneau ci-dessus) avant d'écrire.";
  }
  if (status === "error") {
    return "Votre clé de chiffrement est indisponible sur cet appareil : rechargez la page ou importez votre clé de récupération.";
  }
  if (keyChanged) {
    return `La clé de sécurité de ${peerName} a changé : comparez le code de sécurité puis confirmez la nouvelle clé (panneau ci-dessus) avant d'écrire.`;
  }
  return null;
}

export function lockedOut(status: SecretVaultStatus): boolean {
  return status === "missing" || status === "needs-recovery" || status === "conflict" || status === "error";
}

export function peerKeyChanged(trust: PeerTrust | null, rememberedKeyId: string | null, currentKeyId: string): boolean {
  if (trust !== null) {
    return trust.keyId !== currentKeyId;
  }
  return rememberedKeyId !== null && rememberedKeyId !== currentKeyId;
}

export function identityChanged(trust: PeerTrust | null, rememberedKeyId: string | null, current: PeerIdentity): boolean {
  if (peerKeyChanged(trust, rememberedKeyId, current.keyId)) {
    return true;
  }
  if (trust === null) {
    return false;
  }
  const known = trust.signingKeyId ?? null;
  if (known === null) {
    return current.signingKeyId !== null && trust.verified;
  }
  return known !== current.signingKeyId;
}

export function adoptedTrust(trust: PeerTrust | null, current: PeerIdentity, devices: string[] | null): PeerTrust | null {
  if (trust === null || trust.keyId !== current.keyId) {
    return null;
  }
  const known = trust.signingKeyId ?? null;
  if (known === null && current.signingKeyId !== null && !trust.verified) {
    return { ...trust, signingKeyId: current.signingKeyId, devices: devices ?? [] };
  }
  if (known !== null && known === current.signingKeyId && trust.devices === undefined && devices !== null) {
    return { ...trust, devices };
  }
  return null;
}

export function deviceChanges(acknowledged: string[] | undefined, current: string[]): { added: string[]; removed: string[] } {
  if (acknowledged === undefined) {
    return { added: [], removed: [] };
  }
  return {
    added: current.filter((id) => !acknowledged.includes(id)),
    removed: acknowledged.filter((id) => !current.includes(id)),
  };
}

export function deviceAlert(peerName: string, changes: { added: string[]; removed: string[] }): string | null {
  if (changes.added.length > 0 && changes.removed.length > 0) {
    return `Nouvel appareil pour ${peerName}, et un appareil retiré : vérifiez la liste ci-dessous.`;
  }
  if (changes.added.length > 0) {
    return changes.added.length === 1 ? `Nouvel appareil pour ${peerName}` : `${changes.added.length} nouveaux appareils pour ${peerName}`;
  }
  if (changes.removed.length > 0) {
    return changes.removed.length === 1 ? `Un appareil de ${peerName} a été retiré` : `${changes.removed.length} appareils de ${peerName} ont été retirés`;
  }
  return null;
}

export function unencryptedInSecret(
  message: { encrypted?: unknown; system_notice_kind?: unknown; system_card?: unknown },
  secret: boolean,
): boolean {
  return (
    secret &&
    (message.encrypted === null || message.encrypted === undefined) &&
    message.system_notice_kind === undefined &&
    message.system_card === undefined
  );
}

export type V3Reading = "predates" | "elsewhere" | "replayed" | "unreadable";

const V3_PLACEHOLDERS: Record<V3Reading, string> = {
  predates: "🔒 Les messages antérieurs à cet appareil ne peuvent pas être déchiffrés ici.",
  elsewhere: "🔒 Ce message n'a pas été chiffré pour cet appareil.",
  replayed: "🔒 Message rejoué refusé : ce message avait déjà été reçu.",
  unreadable: "🔒 Message illisible.",
};

const RCORD_EPOCH_MS = 1_767_225_600_000n;

export function messageTimeMs(messageId: string): number {
  try {
    return Number((BigInt(messageId) >> 22n) + RCORD_EPOCH_MS);
  } catch {
    return 0;
  }
}

export function describeV3(outcome: "absent" | "failed" | "replayed", messageId: string, deviceAddedAtSecs: number): V3Reading {
  if (outcome === "replayed") {
    return "replayed";
  }
  if (outcome === "absent") {
    return messageTimeMs(messageId) < deviceAddedAtSecs * 1000 ? "predates" : "elsewhere";
  }
  return "unreadable";
}

export function v3Placeholder(reading: V3Reading): string {
  return V3_PLACEHOLDERS[reading];
}
