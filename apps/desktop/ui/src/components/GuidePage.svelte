<script lang="ts">
  import { onMount } from "svelte";
  import { ackChannel, listMessages } from "../lib/api";
  import type { Id, Message } from "../lib/api";
  import { accentColor, compareIds, displayName } from "../lib/format";
  import { onDispatch } from "../lib/panels";
  import { app, describe, mentionContext } from "../lib/store";
  import RichMessage from "./RichMessage.svelte";

  type Props = { channelId: Id; adult?: boolean };

  let { channelId, adult = false }: Props = $props();

  const PAGE = 50;

  let messages = $state<Message[] | null>(null);
  let failure = $state<string | null>(null);
  let more = $state(false);
  let busy = $state(false);

  function ordered(list: readonly Message[]): Message[] {
    return [...new Map(list.map((message) => [message.id, message])).values()].sort((left, right) => compareIds(left.id, right.id));
  }

  async function load(before: Id | null): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    try {
      const fetched = await listMessages(channelId, before === null ? {} : { before }, PAGE);
      messages = ordered(before === null ? fetched : [...fetched, ...(messages ?? [])]);
      more = fetched.length === PAGE;
      failure = null;
      const last = messages.at(-1);
      if (before === null && last !== undefined) {
        await ackChannel(channelId, last.id);
      }
    } catch (error) {
      failure = describe(error);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    void load(null);
    return onDispatch((event, payload) => {
      if (event.startsWith("MESSAGE_") && payload.channel_id === channelId && !event.includes("REACTION")) {
        void load(null);
      }
    });
  });

  function authorOf(message: Message): string {
    const profile = $app.memberProfiles[message.author_id];
    const member = $app.members.find((entry) => entry.id === message.author_id) ?? null;
    return message.app?.author_name ?? profile?.nick ?? displayName(member, message.author_id);
  }

  function pictureOf(message: Message): string | null {
    const member = $app.members.find((entry) => entry.id === message.author_id);
    return message.app?.author_avatar_url ?? $app.memberProfiles[message.author_id]?.avatar_url ?? member?.avatar_url ?? null;
  }
</script>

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
      <RichMessage
        id={message.id}
        content={message.content}
        edited={message.edited}
        veiled={message.spoiler === true}
        attachments={message.attachments ?? []}
        authorId={message.app === undefined ? message.author_id : null}
        {adult}
        authorName={authorOf(message)}
        avatarUrl={pictureOf(message)}
        accent={accentColor(message.author_id)}
        context={mentionContext($app, message)}
        stickers={message.stickers ?? []}
        embeds={message.embeds}
        embedsSuppressed={message.embeds_suppressed === true}
        linkPreviews={$app.showEmbeds}
        canReact={false}
      />
    {/each}
  {/if}
</div>
