import { withFlag } from "./permissions";

export type OverwriteChoice = "inherit" | "allow" | "deny";

export function overwriteChoice(allow: number, deny: number, bit: number): OverwriteChoice {
  if ((allow & bit) !== 0) {
    return "allow";
  }
  return (deny & bit) !== 0 ? "deny" : "inherit";
}

export function withChoice(
  masks: { allow: number; deny: number },
  bit: number,
  choice: OverwriteChoice,
): { allow: number; deny: number } {
  return {
    allow: withFlag(masks.allow, bit, choice === "allow"),
    deny: withFlag(masks.deny, bit, choice === "deny"),
  };
}
