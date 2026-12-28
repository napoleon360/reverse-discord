import { ApiError } from "./api";
import { describe } from "./store";

export const PROTECTED_ACCOUNT = 40170;

const REFUSALS: Readonly<Record<number, string>> = {
  [PROTECTED_ACCOUNT]: "Votre compte est protégé : les salons 18+ lui sont fermés.",
  40171: "Un parent lié a verrouillé la protection de votre compte : rompez le lien dans Espace Famille pour la retirer.",
  40172: "Ce code famille n'est pas valable : il a expiré, il a déjà servi, ou il a été mal recopié.",
  40173: "Ce lien famille n'est pas possible avec ce compte.",
};

export function describeSafety(failure: unknown): string {
  return (failure instanceof ApiError ? REFUSALS[failure.code ?? 0] : undefined) ?? describe(failure);
}
