const HIDDEN = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\u034f\u115f\u1160\u17b4\u17b5\u2800\u3164\uffa0]/gu;

const DISORDER = /[\p{Cc}\p{Zl}\p{Zp}\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/gu;

function folded(name: string): string {
  return name.normalize("NFKC").replace(HIDDEN, "").replace(/\s+/gu, " ").trim();
}

export function plainName(name: string, fallback: string): string {
  return folded(name) === "" ? fallback : name.replace(DISORDER, "").trim();
}

export function sameName(left: string, right: string): boolean {
  return folded(left).toLowerCase() === folded(right).toLowerCase();
}
