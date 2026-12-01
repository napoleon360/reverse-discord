export type SecretVaultStatus = "loading" | "ready" | "missing" | "needs-recovery" | "conflict" | "error";

export type PeerTrust = { keyId: string; verified: boolean };

export const LOCKED_MESSAGE = "🔒 Clé absente de cet appareil : importez votre clé de récupération pour lire ce message.";
export const UNENCRYPTED_BADGE = "Non chiffré";

export function secretSendBlock(status: SecretVaultStatus, keyChanged: boolean, peerName: string): string | null {
  if (status === "missing") {
    return "Créez votre clé de chiffrement dans le panneau ci-dessus pour écrire dans cette conversation secrète.";
  }
  if (status === "needs-recovery") {
    return "Votre clé est sur un autre appareil : importez votre clé de récupération (panneau ci-dessus) pour écrire ici.";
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
