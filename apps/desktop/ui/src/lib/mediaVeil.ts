import type { Id } from "./api";
import type { SafetySettings } from "./safety";

export type MediaVeil = "none" | "wait" | "hide";

type Circle = {
  user: { id: Id } | null;
  relationships: readonly { kind: string; user: { id: Id } }[];
};

export function stranger(circle: Circle, authorId: Id | null): boolean {
  return (
    authorId === null ||
    (authorId !== circle.user?.id &&
      !circle.relationships.some((relation) => relation.kind === "friend" && relation.user.id === authorId))
  );
}

export function mediaVeil(
  safety: SafetySettings | null,
  media: { flagged: boolean; own: boolean; stranger: boolean },
): MediaVeil {
  if (safety === null) {
    return "wait";
  }
  const choice = safety.sensitive_media;
  if (choice === "show") {
    return "none";
  }
  if (media.flagged || (choice === "all" && !media.own) || (choice === "strangers" && media.stranger)) {
    return "hide";
  }
  return "none";
}
