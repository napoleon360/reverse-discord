export const SYSTEM_ACCOUNT_LOCKED_CODE = 40054;
export const BOT_PEER_REFUSED_CODE = 40048;

export function friendRequestFailure(status: number, code: number | null, message: string): string {
  if (status === 404) {
    return "Aucun utilisateur ne porte ce nom : vérifiez l'orthographe exacte du nom d'utilisateur.";
  }
  if (code === SYSTEM_ACCOUNT_LOCKED_CODE) {
    return "Le compte officiel de l'instance ne peut pas devenir votre ami.";
  }
  if (code === BOT_PEER_REFUSED_CODE) {
    return "Un robot ne peut pas devenir votre ami.";
  }
  if (status === 400 && /yourself/i.test(message)) {
    return "Vous ne pouvez pas vous ajouter vous-même.";
  }
  if (status === 400 && /unblock/i.test(message)) {
    return "Vous avez bloqué cet utilisateur : débloquez-le (onglet Bloqués) avant de l'ajouter.";
  }
  if (status === 400 && /limit/i.test(message)) {
    return "Limite de relations atteinte pour l'un de vous deux.";
  }
  if (status === 403) {
    return "Cet utilisateur n'accepte pas de demande d'ami de votre part.";
  }
  if (status === 429) {
    return "Trop de demandes d'ami envoyées : réessayez dans quelques minutes.";
  }
  return "La demande d'ami n'a pas pu être envoyée.";
}
