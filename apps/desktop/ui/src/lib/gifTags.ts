export const GIF_TAGS_MAX = 8;
export const GIF_TAG_MAX_CHARS = 24;
export const GIF_LIBRARY_MAX_BYTES = 8 * 1024 * 1024;
export const GIF_LIBRARY_TYPES = "image/gif,image/webp";

export type ParsedTags = { tags: string[]; error: string | null };

export function parseGifTags(raw: string): ParsedTags {
  const tags: string[] = [];
  for (const entry of raw.split(/[,\s]+/)) {
    const tag = entry.trim().replace(/^#+/, "").toLowerCase();
    if (tag === "") {
      continue;
    }
    if (Array.from(tag).length > GIF_TAG_MAX_CHARS || !/^[\p{L}\p{N}_-]+$/u.test(tag)) {
      return { tags, error: `Un tag compte 1 à ${GIF_TAG_MAX_CHARS} lettres, chiffres, tirets ou soulignés.` };
    }
    if (!tags.includes(tag)) {
      tags.push(tag);
    }
  }
  if (tags.length > GIF_TAGS_MAX) {
    return { tags: tags.slice(0, GIF_TAGS_MAX), error: `Un GIF porte au plus ${GIF_TAGS_MAX} tags.` };
  }
  return { tags, error: null };
}

export function importIssue(file: { size: number; type: string } | null): string | null {
  if (file === null) {
    return "Choisissez un GIF ou un WebP animé.";
  }
  if (file.type !== "" && file.type !== "image/gif" && file.type !== "image/webp") {
    return "La bibliothèque accepte les GIF et les WebP animés.";
  }
  if (file.size === 0) {
    return "Fichier vide.";
  }
  if (file.size > GIF_LIBRARY_MAX_BYTES) {
    return "Un GIF de la bibliothèque pèse au plus 8 Mio.";
  }
  return null;
}

export function providerCredit(provider: string | null): string {
  if (provider === null) {
    return "Recherche dans la bibliothèque et les GIF partagés sur l'instance (aucune source externe configurée).";
  }
  const name = provider === "giphy" ? "GIPHY" : provider;
  return `Résultats de ${name} relayés par votre serveur : votre adresse IP n'est pas transmise.`;
}
