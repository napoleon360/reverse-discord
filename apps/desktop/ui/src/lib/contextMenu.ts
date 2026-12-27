import { writable } from "svelte/store";
import type { Id } from "./api";
import type { IconName } from "./icons";
import type { UserSection } from "./settingsTree";

export type MenuTarget =
  | { kind: "member"; userId: Id }
  | { kind: "voice-member"; userId: Id; channelId: Id }
  | { kind: "channel"; channelId: Id }
  | { kind: "message"; messageId: Id; dm: boolean }
  | { kind: "guild"; guildId: Id }
  | { kind: "folder"; folderId: number }
  | { kind: "thread"; channelId: Id; threadId: Id }
  | { kind: "dm"; dmId: Id };

export type MenuAction = {
  kind: "action";
  id: string;
  label: string;
  icon?: IconName;
  danger?: boolean;
  confirm?: boolean;
  disabled?: boolean;
  hint?: string;
  run: () => void;
};

export type MenuCheck = {
  kind: "check";
  id: string;
  label: string;
  icon?: IconName;
  checked: boolean;
  danger?: boolean;
  hint?: string;
  run: (checked: boolean) => void;
};

export type MenuSlider = {
  kind: "slider";
  id: string;
  label: string;
  min: number;
  max: number;
  step: number;
  value: number;
  unit: string;
  run: (value: number) => void;
};

export type MenuBranch = { kind: "submenu"; id: string; label: string; icon?: IconName; items: MenuItem[] };

export type MenuSeparator = { kind: "separator"; id: string };

export type MenuNote = { kind: "note"; id: string; label: string; icon?: IconName };

export type MenuItem = MenuAction | MenuCheck | MenuSlider | MenuBranch | MenuSeparator | MenuNote;

export type MenuView = {
  x: number;
  y: number;
  label: string;
  scope: MenuTarget["kind"];
  build: () => MenuItem[];
};

export type UiIntent =
  | { kind: "invite" }
  | { kind: "guild-settings"; section: "overview" | "profile" }
  | { kind: "notifications"; scope: "guild" | "channel"; id: Id }
  | { kind: "channel-edit"; channelId: Id }
  | { kind: "folder-settings"; folderId: number }
  | { kind: "account"; section: UserSection };

const NATIVE = "a[href],input,textarea,select,[contenteditable]";
const MEDIA = "img,video,audio";

export const contextMenu = writable<MenuView | null>(null);

export const menuFailure = writable<(() => void) | null>(null);

export const uiIntent = writable<UiIntent | null>(null);

export const menuRefresh = writable(0);

export function closeContextMenu(): void {
  contextMenu.set(null);
  menuFailure.set(null);
}

export async function showMenu(load: () => Promise<MenuView | null>): Promise<void> {
  menuFailure.set(null);
  try {
    contextMenu.set(await load());
  } catch {
    menuFailure.set(() => void showMenu(load));
  }
}

export function closeOnResize(event: Event): void {
  if (event.isTrusted) {
    closeContextMenu();
  }
}

export function openContextMenu(event: MouseEvent, target: MenuTarget): void {
  const origin = event.target;
  const holder = event.currentTarget;
  if (event.shiftKey || !(holder instanceof Element)) {
    return;
  }
  if (origin instanceof Element) {
    const media = target.kind === "message" ? origin.closest(MEDIA) : null;
    if (origin.closest(NATIVE) !== null || (media !== null && media.closest("button") === null)) {
      return;
    }
  }
  const picked = window.getSelection();
  if (picked !== null && !picked.isCollapsed && picked.containsNode(holder, true)) {
    return;
  }
  event.preventDefault();
  event.stopPropagation();
  const box = holder.getBoundingClientRect();
  const keyboard = event.clientX === 0 && event.clientY === 0;
  const x = keyboard ? box.left + Math.min(24, box.width / 2) : event.clientX;
  const y = keyboard ? box.top + box.height / 2 : event.clientY;
  void showMenu(async () => (await import("./menus")).buildMenu(target, x, y));
}
