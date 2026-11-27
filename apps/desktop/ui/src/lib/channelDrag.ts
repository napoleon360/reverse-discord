import { tick } from "svelte";
import type { Channel, ChannelPlacement, Id } from "./api";
import { applyPlacements, categoriesOf, groups, nudge, planMove, spotOf } from "./channelLayout";
import type { DropSpot } from "./channelLayout";

export type DropMark = { id: string; after: boolean };

export type DragHost = {
  channels(): Channel[];
  canManage(): boolean;
  busy(): boolean;
  setBusy(value: boolean): void;
  dragId(): Id | null;
  setDragId(value: Id | null): void;
  mark(): DropMark | null;
  setMark(value: DropMark | null): void;
  grabbed(): Id | null;
  setGrabbed(value: Id | null): void;
  preview(): Channel[] | null;
  setPreview(value: Channel[] | null): void;
  announce(text: string): void;
  arrange(placements: ChannelPlacement[]): Promise<boolean>;
};

export type DragController = ReturnType<typeof createDrag>;

const NO_CATEGORY = "";

export function createDrag(host: DragHost) {
  let moving = false;

  function place(channels: Channel[], channelId: Id): string {
    const spot = spotOf(channels, channelId);
    const moved = channels.find((entry) => entry.id === channelId);
    if (spot === null || moved === undefined) {
      return "";
    }
    if (moved.kind === "category") {
      return `position ${spot.index + 1} sur ${categoriesOf(channels).length} parmi les catégories`;
    }
    const group = groups(channels).find((entry) => entry.parentId === spot.parentId);
    const name =
      spot.parentId === null
        ? "Salons"
        : (channels.find((entry) => entry.id === spot.parentId)?.name ?? "catégorie");
    return `position ${spot.index + 1} sur ${group?.channels.length ?? 1} dans ${name}`;
  }

  async function commit(channelId: Id, spot: DropSpot): Promise<boolean> {
    const placements = planMove(host.channels(), channelId, spot);
    if (placements.length === 0) {
      return true;
    }
    host.setBusy(true);
    const done = await host.arrange(placements);
    host.setBusy(false);
    return done;
  }

  function dropSpot(target: Channel | null, parentId: Id | null, after: boolean): DropSpot | null {
    const channels = host.channels();
    const moved = channels.find((entry) => entry.id === host.dragId());
    if (moved === undefined) {
      return null;
    }
    if (moved.kind === "category") {
      if (target === null || target.kind !== "category") {
        return null;
      }
      const others = categoriesOf(channels).filter((entry) => entry.id !== moved.id);
      const index = others.findIndex((entry) => entry.id === target.id);
      return index < 0 ? null : { parentId: null, index: index + Number(after) };
    }
    if (target === null || target.kind === "category") {
      return { parentId: target?.id ?? null, index: 0 };
    }
    const group = groups(channels).find((entry) => entry.parentId === parentId);
    const others = (group?.channels ?? []).filter((entry) => entry.id !== moved.id);
    const index = others.findIndex((entry) => entry.id === target.id);
    return index < 0 ? null : { parentId, index: index + Number(after) };
  }

  function below(event: DragEvent): boolean {
    const element = event.currentTarget as HTMLElement;
    const box = (element.querySelector(":scope > .row") ?? element).getBoundingClientRect();
    return event.clientY > box.top + box.height / 2;
  }

  function start(event: DragEvent, channel: Channel): void {
    const origin = event.target instanceof Element ? event.target : null;
    if (
      !host.canManage() ||
      host.busy() ||
      host.grabbed() !== null ||
      origin?.closest(".row, .category") === null
    ) {
      event.preventDefault();
      return;
    }
    host.setDragId(channel.id);
    event.dataTransfer?.setData("text/plain", channel.id);
    if (event.dataTransfer !== null) {
      event.dataTransfer.effectAllowed = "move";
    }
  }

  function over(event: DragEvent, target: Channel | null, parentId: Id | null): void {
    if (host.dragId() === null) {
      return;
    }
    const after = below(event);
    if (dropSpot(target, parentId, after) === null) {
      return;
    }
    event.preventDefault();
    if (event.dataTransfer !== null) {
      event.dataTransfer.dropEffect = "move";
    }
    const id = target?.id ?? NO_CATEGORY;
    const mark = host.mark();
    if (mark?.id !== id || mark.after !== after) {
      host.setMark({ id, after });
    }
  }

  function end(): void {
    host.setDragId(null);
    host.setMark(null);
  }

  async function drop(event: DragEvent, target: Channel | null, parentId: Id | null): Promise<void> {
    const moved = host.dragId();
    const spot = dropSpot(target, parentId, below(event));
    end();
    if (moved === null || spot === null) {
      return;
    }
    event.preventDefault();
    if (await commit(moved, spot)) {
      host.announce(`Déplacé : ${place(host.channels(), moved)}.`);
    }
  }

  async function refocus(channelId: Id): Promise<void> {
    await tick();
    document.querySelector<HTMLButtonElement>(`[data-grip="${channelId}"]`)?.focus();
    moving = false;
  }

  function grab(channel: Channel): void {
    const channels = host.channels();
    host.setGrabbed(channel.id);
    host.setPreview(channels);
    host.announce(
      `${channel.name} saisi, ${place(channels, channel.id)}. Flèches haut et bas pour déplacer, Espace pour déposer, Échap pour annuler.`,
    );
  }

  async function release(channel: Channel, keep: boolean): Promise<void> {
    const arranged = host.preview();
    host.setGrabbed(null);
    host.setPreview(null);
    if (!keep || arranged === null) {
      host.announce(`Déplacement de ${channel.name} annulé.`);
      return;
    }
    const spot = spotOf(arranged, channel.id);
    const done = spot === null || (await commit(channel.id, spot));
    host.announce(
      done
        ? `${channel.name} déposé, ${place(host.channels(), channel.id)}.`
        : `Déplacement de ${channel.name} refusé.`,
    );
    moving = true;
    void refocus(channel.id);
  }

  function toggle(channel: Channel): void {
    if (host.grabbed() === channel.id) {
      void release(channel, true);
    } else if (host.grabbed() === null && !host.busy()) {
      grab(channel);
    }
  }

  function key(event: KeyboardEvent, channel: Channel): void {
    if (host.grabbed() !== channel.id) {
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      void release(channel, false);
    } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      const current = host.preview() ?? host.channels();
      const spot = nudge(current, channel.id, event.key === "ArrowUp" ? -1 : 1);
      if (spot === null) {
        host.announce(`${channel.name} ne peut pas aller plus loin.`);
        return;
      }
      moving = true;
      const next = applyPlacements(current, planMove(current, channel.id, spot));
      host.setPreview(next);
      host.announce(`${channel.name}, ${place(next, channel.id)}.`);
      void refocus(channel.id);
    }
  }

  function blur(channel: Channel): void {
    if (host.grabbed() === channel.id && !moving) {
      void release(channel, false);
    }
  }

  return { start, over, end, drop, toggle, key, blur };
}
