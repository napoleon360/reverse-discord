<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError, ackChannel, listMessages } from "../lib/api";
  import type { Id, Message } from "../lib/api";
  import { compareIds } from "../lib/format";
  import { mergedPage } from "../lib/guide";
  import { windowIsActive } from "../lib/notify";
  import { onDispatch } from "../lib/panels";
  import { describe } from "../lib/store";
  import GuildMessage from "./GuildMessage.svelte";

  type Props = { channelId: Id };

  let { channelId }: Props = $props();

  const PAGE = 50;
  const SETTLE_MS = 800;

  let messages = $state.raw<Message[] | null>(null);
  let failure = $state<string | null>(null);
  let more = $state(false);
  let busy = $state(false);
  let stale = false;
  let read: Id | null = null;

  async function acknowledge(): Promise<void> {
    const last = messages?.at(-1)?.id;
    if (last === undefined || last === read || !windowIsActive()) {
      return;
    }
    read = last;
    await ackChannel(channelId, last).catch(() => {
      read = null;
    });
  }

  async function load(before: Id | null): Promise<void> {
    if (busy) {
      stale ||= before === null;
      return;
    }
    busy = true;
    try {
      const fetched = [...(await listMessages(channelId, before === null ? {} : { before }, PAGE))].sort((left, right) =>
        compareIds(left.id, right.id),
      );
      const full = fetched.length === PAGE;
      const known = messages ?? [];
      const next = before === null ? mergedPage(known, fetched, full) : [...fetched, ...known];
      more = before === null && next.length > fetched.length ? more : full;
      messages = next;
      failure = null;
    } catch (error) {
      if (error instanceof ApiError && (error.status === 403 || error.status === 404)) {
        messages = null;
      }
      failure = describe(error);
    } finally {
      busy = false;
    }
    if (stale) {
      stale = false;
      await load(null);
    } else if (before === null) {
      await acknowledge();
    }
  }

  onMount(() => {
    void load(null);
    let timer: ReturnType<typeof setTimeout> | null = null;
    const stop = onDispatch((event, payload) => {
      const mine = event.startsWith("MESSAGE_") && payload.channel_id === channelId;
      if (!mine && event !== "READY" && event !== "RESUMED") {
        return;
      }
      if (event === "MESSAGE_DELETE" || event === "MESSAGE_DELETE_BULK") {
        const gone = new Set([payload.id, ...(Array.isArray(payload.ids) ? payload.ids : [])]);
        messages = messages?.filter((message) => !gone.has(message.id)) ?? null;
      }
      timer ??= setTimeout(() => {
        timer = null;
        void load(null);
      }, SETTLE_MS);
    });
    return () => {
      stop();
      if (timer !== null) {
        clearTimeout(timer);
      }
    };
  });
</script>

<svelte:window onfocus={() => void acknowledge()} />

<div data-testid="guide-page">
  {#if failure}
    <p class="ui-alert danger" role="alert">{failure}</p>
    <div class="ui-actions">
      <button type="button" class="button-quiet" onclick={() => void load(null)}>Réessayer</button>
    </div>
  {/if}
  {#if messages === null && failure === null}
    <p class="ui-hint" role="status">Chargement de la page…</p>
  {:else if messages !== null && messages.length === 0}
    <p class="ui-empty">Cette page est encore vide.</p>
  {:else if messages !== null}
    {#if more}
      <div class="ui-actions">
        <button type="button" class="button-quiet" disabled={busy} onclick={() => void load(messages?.[0]?.id ?? null)}>
          Afficher le début de la page
        </button>
      </div>
    {/if}
    {#each messages as message (message.id)}
      <GuildMessage {message} interactive={false} />
    {/each}
  {/if}
</div>
