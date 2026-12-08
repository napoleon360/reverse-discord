export type AnchorRect = { left: number; top: number; right: number; bottom: number };

export type Placement = { left: number; top: number; side: "right" | "left" | "inside" };

export const POPOUT_WIDTH = 340;
export const SHEET_BREAKPOINT = 768;
const MARGIN = 8;
const GAP = 12;

export function anchorOf(element: Element | null): AnchorRect | null {
  if (element === null) {
    return null;
  }
  const rect = element.getBoundingClientRect();
  if (rect.width === 0 && rect.height === 0) {
    return null;
  }
  return { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom };
}

export function placePopout(
  anchor: AnchorRect | null,
  point: { x: number; y: number },
  card: { width: number; height: number },
  viewport: { width: number; height: number },
): Placement {
  const height = Math.min(card.height, viewport.height - 2 * MARGIN);
  const maxLeft = Math.max(MARGIN, viewport.width - card.width - MARGIN);
  const maxTop = Math.max(MARGIN, viewport.height - height - MARGIN);
  const clampTop = (value: number) => Math.min(maxTop, Math.max(MARGIN, value));
  if (anchor === null) {
    return {
      left: Math.min(maxLeft, Math.max(MARGIN, point.x)),
      top: clampTop(point.y),
      side: "inside",
    };
  }
  const top = clampTop(anchor.top);
  if (anchor.right + GAP + card.width + MARGIN <= viewport.width) {
    return { left: anchor.right + GAP, top, side: "right" };
  }
  if (anchor.left - GAP - card.width >= MARGIN) {
    return { left: anchor.left - GAP - card.width, top, side: "left" };
  }
  return { left: Math.min(maxLeft, Math.max(MARGIN, anchor.left)), top: clampTop(anchor.bottom + GAP), side: "inside" };
}

export function sheetMode(viewportWidth: number): boolean {
  return viewportWidth < SHEET_BREAKPOINT;
}

export type MutualStack<T> = { shown: T[]; extra: number };

export function stackOf<T>(items: readonly T[], limit = 3): MutualStack<T> {
  return { shown: items.slice(0, limit), extra: Math.max(0, items.length - limit) };
}

export function mutualSummary(friends: number, guilds: number): string[] {
  const parts: string[] = [];
  if (friends > 0) {
    parts.push(`${friends} ami${friends > 1 ? "s" : ""} en commun`);
  }
  if (guilds > 0) {
    parts.push(`${guilds} serveur${guilds > 1 ? "s" : ""} en commun`);
  }
  return parts;
}

export function quickDmReady(content: string, composing: boolean): boolean {
  return !composing && content.trim().length > 0 && content.length <= 2000;
}

export function clippedBio(bio: string, limit = 190): { text: string; clipped: boolean } {
  const chars = Array.from(bio.trim());
  if (chars.length <= limit) {
    return { text: chars.join(""), clipped: false };
  }
  return { text: `${chars.slice(0, limit - 1).join("").trimEnd()}…`, clipped: true };
}

export type DmPeer = { self: boolean; system: boolean; bot: boolean; official: boolean; blocked: boolean };

export function quickDmAllowed(peer: DmPeer): boolean {
  return !peer.self && !peer.system && !peer.blocked && (!peer.bot || peer.official);
}

export type ModAction = "kick" | "ban" | "timeout" | "untimeout";
