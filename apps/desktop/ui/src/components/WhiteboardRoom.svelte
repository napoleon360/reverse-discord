<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { get } from "svelte/store";
  import * as api from "../lib/api";
  import type { Id } from "../lib/api";
  import { displayName } from "../lib/format";
  import { onDispatch, whiteboardPanel } from "../lib/panels";
  import type { BoardTarget } from "../lib/panels";
  import { app, findUser } from "../lib/store";
  import { sendGatewayOp } from "../lib/sharedActions";
  import {
    BoardModel,
    CURSOR_MS,
    FLUSH_MS,
    StrokeBatcher,
    cursorColor,
    itemOps,
    readBoardOp,
  } from "../lib/whiteboardModel";
  import type { BoardItem, BoardOp, DrawPhase, DrawnOp, Point, RemoteCursor, StrokeOp } from "../lib/whiteboardModel";
  import Icon from "./Icon.svelte";
  import WhiteboardStage from "./WhiteboardStage.svelte";

  type Props = { target: BoardTarget; embedded?: boolean; compact?: boolean; seat?: string | null };

  type Snapshot = {
    channel_id: Id;
    opened_by: Id;
    items: Array<{ author_id: Id; op: unknown }>;
    viewers: Id[];
    can_draw: boolean;
    can_moderate: boolean;
  };

  const OP_WHITEBOARD = 14;
  const CURSOR_TTL_MS = 4000;
  const REASONS: Record<string, string> = {
    rate_limited: "Trop de traits d'un coup : le tableau a été resynchronisé.",
    read_only: "Vous pouvez regarder ce tableau mais pas y dessiner.",
    forbidden: "Seul l'auteur ou un modérateur peut retirer cet élément.",
    board_full: "Le tableau est plein : effacez-le ou exportez-le.",
    not_joined: "Connexion au tableau perdue : nouvelle jonction.",
  };

  let { target, embedded = false, compact = false, seat = null }: Props = $props();

  const board = new BoardModel();
  let version = $state(0);
  let viewers = $state<Id[]>([]);
  let canDraw = $state(false);
  let canModerate = $state(false);
  let joined = $state(false);
  let notice = $state<string | null>(null);
  let exporting = $state(false);
  let cursors = $state<Record<Id, RemoteCursor & { at: number }>>({});
  let stage = $state<WhiteboardStage | undefined>(undefined);
  let seq = 0;
  let presenceSinceJoin = false;
  let batcher: StrokeBatcher | null = null;
  let streaming: StrokeOp | null = null;
  let flusher: ReturnType<typeof setInterval> | null = null;
  let pendingShape: DrawnOp | null = null;
  let shapeTimer: ReturnType<typeof setTimeout> | null = null;
  let lastCursorSent = 0;
  let sweeper: ReturnType<typeof setInterval> | null = null;
  let stopListening: (() => void) | null = null;

  const selfId = $derived($app.user?.id ?? "");
  const path = $derived(target.dmId === null ? `/channels/${target.channelId}/whiteboard` : `/dms/${target.dmId}/whiteboard`);
  const shownCursors = $derived(
    Object.fromEntries(Object.entries(cursors).map(([id, cursor]) => [id, { x: cursor.x, y: cursor.y, color: cursor.color, name: cursor.name }])),
  );

  function toItems(snapshot: Snapshot): BoardItem[] {
    const items: BoardItem[] = [];
    for (const entry of snapshot.items) {
      const op = readBoardOp(entry.op);
      if (op !== null && (op.kind === "stroke" || op.kind === "shape" || op.kind === "text")) {
        items.push({ author: entry.author_id, op });
      }
    }
    return items;
  }

  function adopt(snapshot: Snapshot): void {
    board.load(toItems(snapshot));
    if (!presenceSinceJoin) {
      viewers = snapshot.viewers;
    }
    canDraw = snapshot.can_draw;
    canModerate = snapshot.can_moderate;
    joined = true;
    version += 1;
  }

  async function join(): Promise<void> {
    presenceSinceJoin = false;
    try {
      adopt(await api.request<Snapshot>("POST", path));
      notice = null;
    } catch (failure) {
      joined = false;
      notice = failure instanceof Error ? failure.message : "Tableau indisponible.";
    }
  }

  async function resync(): Promise<void> {
    try {
      adopt(await api.request<Snapshot>("GET", path));
    } catch {
      await join();
    }
  }

  function send(op: BoardOp): boolean {
    seq += 1;
    return sendGatewayOp(OP_WHITEBOARD, { channel_id: target.channelId, op, seq });
  }

  function flushStroke(done: boolean): void {
    if (streaming === null || batcher === null) {
      return;
    }
    const points = batcher.take();
    if (points.length === 0 && !done) {
      return;
    }
    send({ ...streaming, points, done });
  }

  function stopStreaming(): void {
    if (flusher !== null) {
      clearInterval(flusher);
      flusher = null;
    }
    streaming = null;
    batcher = null;
  }

  function sendShapeSoon(op: DrawnOp): void {
    pendingShape = op;
    if (shapeTimer !== null) {
      return;
    }
    shapeTimer = setTimeout(() => {
      shapeTimer = null;
      if (pendingShape !== null) {
        send(pendingShape);
        pendingShape = null;
      }
    }, FLUSH_MS);
  }

  function ondraw(op: DrawnOp, phase: DrawPhase, delta: Point[]): void {
    if (!canDraw) {
      return;
    }
    if (op.kind === "stroke") {
      if (phase === "start") {
        stopStreaming();
        streaming = { ...op, points: [] };
        batcher = new StrokeBatcher();
        flusher = setInterval(() => flushStroke(false), FLUSH_MS);
      }
      for (const point of delta) {
        batcher?.add(point);
      }
      if (phase === "end") {
        flushStroke(true);
        stopStreaming();
        board.apply(selfId, op);
        version += 1;
      }
      return;
    }
    if (op.kind === "shape" && phase !== "end") {
      sendShapeSoon(op);
      return;
    }
    if (shapeTimer !== null) {
      clearTimeout(shapeTimer);
      shapeTimer = null;
    }
    pendingShape = null;
    for (const part of itemOps({ author: selfId, op })) {
      send(part);
    }
    board.apply(selfId, op);
    version += 1;
  }

  function oncursor(point: Point): void {
    const now = Date.now();
    if (!joined || now - lastCursorSent < CURSOR_MS) {
      return;
    }
    lastCursorSent = now;
    send({ kind: "cursor", x: point[0], y: point[1] });
  }

  function undoMine(): void {
    const mine = board.ownedBy(selfId);
    const last = mine[mine.length - 1];
    if (last === undefined) {
      return;
    }
    const op: BoardOp = { kind: "remove", id: last.op.id };
    send(op);
    board.apply(selfId, op);
    version += 1;
  }

  function clearAll(): void {
    send({ kind: "clear" });
    board.apply(selfId, { kind: "clear" });
    version += 1;
  }

  function textChannel(): { kind: "channel" | "dm"; id: Id; name: string } | null {
    if (target.dmId !== null) {
      return { kind: "dm", id: target.dmId, name: target.title };
    }
    const state = get(app);
    const own = state.channels.find((channel) => channel.id === target.channelId);
    if (own !== undefined && own.kind === "text") {
      return { kind: "channel", id: own.id, name: own.name };
    }
    const texts = state.channels
      .filter((channel) => channel.guild_id === target.guildId && channel.kind === "text")
      .sort((left, right) => left.position - right.position);
    const chosen = texts.find((channel) => channel.id === state.activeChannelId) ?? texts[0];
    return chosen === undefined ? null : { kind: "channel", id: chosen.id, name: chosen.name };
  }

  async function exportToChat(): Promise<void> {
    const destination = textChannel();
    if (stage === undefined || destination === null || exporting) {
      notice = destination === null ? "Aucun salon texte où publier le tableau." : notice;
      return;
    }
    exporting = true;
    try {
      const blob = await stage.exportPng();
      const file = new File([blob], `tableau-blanc-${new Date().toISOString().slice(0, 10)}.png`, { type: "image/png" });
      const handle = api.uploadFile(destination.kind === "dm" ? { dmId: destination.id } : { channelId: destination.id }, file, () => undefined);
      const attachment = await handle.done;
      const caption = `🖌️ Tableau blanc de ${target.title}`;
      if (destination.kind === "dm") {
        await api.sendDmMessage(destination.id, caption, null, [attachment.id]);
      } else {
        await api.sendMessage(destination.id, caption, null, [attachment.id]);
      }
      notice = destination.kind === "dm" ? "Tableau exporté dans la conversation." : `Tableau exporté dans #${destination.name}.`;
    } catch (failure) {
      notice = failure instanceof Error ? failure.message : "Export impossible.";
    } finally {
      exporting = false;
    }
  }

  function close(): void {
    whiteboardPanel.set(null);
  }

  function onEvent(event: string, payload: Record<string, unknown>): void {
    if (event === "READY" || event === "RESUMED") {
      void join();
      return;
    }
    if (payload.channel_id !== target.channelId) {
      return;
    }
    if (event === "WHITEBOARD_OP") {
      const author = typeof payload.user_id === "string" ? payload.user_id : null;
      const op = readBoardOp(payload.op);
      if (author === null || op === null) {
        return;
      }
      if (op.kind === "cursor") {
        cursors = {
          ...cursors,
          [author]: { x: op.x, y: op.y, color: cursorColor(author), name: displayName(findUser(get(app), author), author), at: Date.now() },
        };
        return;
      }
      if (board.apply(author, op)) {
        version += 1;
      }
    } else if (event === "WHITEBOARD_PRESENCE") {
      presenceSinceJoin = true;
      viewers = Array.isArray(payload.viewers) ? payload.viewers.filter((entry): entry is Id => typeof entry === "string") : viewers;
      const present = new Set(viewers);
      cursors = Object.fromEntries(Object.entries(cursors).filter(([id]) => present.has(id)));
      if (!present.has(selfId)) {
        void join();
      }
    } else if (event === "WHITEBOARD_REJECTED") {
      const reason = typeof payload.reason === "string" ? payload.reason : "";
      notice = REASONS[reason] ?? "Opération refusée : le tableau a été resynchronisé.";
      void resync();
    }
  }

  let seated = untrack(() => seat);

  $effect(() => {
    if (seat !== seated) {
      seated = seat;
      if (joined) {
        void resync();
      }
    }
  });

  onMount(() => {
    stopListening = onDispatch(onEvent);
    void join();
    sweeper = setInterval(() => {
      const now = Date.now();
      const kept = Object.entries(cursors).filter(([, cursor]) => now - cursor.at < CURSOR_TTL_MS);
      if (kept.length !== Object.keys(cursors).length) {
        cursors = Object.fromEntries(kept);
      }
    }, 1000);
  });

  onDestroy(() => {
    stopListening?.();
    stopStreaming();
    if (shapeTimer !== null) {
      clearTimeout(shapeTimer);
    }
    if (sweeper !== null) {
      clearInterval(sweeper);
    }
    void api.request("DELETE", path).catch(() => undefined);
  });
</script>

{#snippet room()}
  <section class="room" class:ui-glass={!embedded} class:embedded class:compact aria-label={`Tableau blanc : ${target.title}`} data-testid="whiteboard-room" data-items={version >= 0 ? board.items.length : 0} data-viewers={viewers.length}>
    <header>
      <Icon name="pencil" size={18} />
      <h2>Tableau blanc · {target.title}</h2>
      <ul class="viewers" aria-label="Participants du tableau" data-testid="whiteboard-viewers">
        {#each viewers as viewer (viewer)}
          <li style:--dot={cursorColor(viewer)}>{displayName(findUser($app, viewer), viewer)}</li>
        {/each}
      </ul>
      <button type="button" class="icon-button" title="Annuler mon dernier élément" aria-label="Annuler mon dernier élément" disabled={!canDraw} data-testid="whiteboard-undo" onclick={undoMine}>
        <Icon name="arrow-left" size={16} />
      </button>
      {#if canModerate}
        <button type="button" class="icon-button" title="Tout effacer" aria-label="Effacer tout le tableau" data-testid="whiteboard-clear" onclick={clearAll}>
          <Icon name="trash" size={16} />
        </button>
      {/if}
      <button type="button" class="button-primary" disabled={exporting || !joined} data-testid="whiteboard-export" onclick={() => void exportToChat()}>
        <Icon name="image" size={14} />
        <span>{exporting ? "Export…" : "Exporter en PNG dans le salon"}</span>
      </button>
      {#if !embedded}
        <button type="button" class="icon-button" title="Fermer" aria-label="Fermer le tableau blanc" data-testid="whiteboard-close" onclick={close}>
          <Icon name="close" size={16} />
        </button>
      {/if}
    </header>
    {#if !canDraw && joined}
      <p class="muted">Lecture seule : vous ne pouvez pas dessiner dans ce salon.</p>
    {/if}
    <WhiteboardStage bind:this={stage} items={version >= 0 ? board.items : []} {version} author={selfId} {canDraw} cursors={shownCursors} {ondraw} {oncursor} />
    {#if notice}
      <p class="notice" role="status" data-testid="whiteboard-notice">{notice}</p>
    {/if}
  </section>
{/snippet}

{#if embedded}
  {@render room()}
{:else}
  <div class="backdrop" role="presentation">
    {@render room()}
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-modal) + 40);
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.55);
  }
  .room {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: min(1180px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    overflow: auto;
    padding: 14px;
    border-radius: var(--radius-lg, 14px);
  }
  .room.embedded {
    flex: 1;
    width: auto;
    max-height: none;
    border-radius: 0;
  }
  .room.compact {
    padding: 6px;
    overflow: hidden;
  }
  .room.compact > header,
  .room.compact > .muted,
  .room.compact :global(.toolbar) {
    display: none;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  header h2 {
    margin: 0;
    font-size: 1rem;
  }
  .viewers {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 0.75rem;
  }
  .viewers li {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .viewers li::before {
    content: "";
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--dot);
  }
  .muted,
  .notice {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.85rem;
  }
</style>
