<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../../lib/api";
  import { NOTICE_UNKNOWN, noticeText, readAiNotice, roomLabel } from "../../lib/automodAi";
  import type { GuildAiNotice } from "../../lib/automodAi";
  import { onDispatch } from "../../lib/panels";
  import { app } from "../../lib/store";

  type Props = { guildId: Id; waiting: string };

  let { guildId, waiting }: Props = $props();

  let read = $state.raw<{ guildId: Id; notice: GuildAiNotice | null } | null>(null);
  let turn = 0;

  const known = $derived(read !== null && read.guildId === guildId ? read : null);
  const lines = $derived(
    known === null || known.notice === null
      ? []
      : noticeText(known.notice, (id) => {
          const room = $app.channels.find((channel) => channel.id === id);
          return room === undefined ? null : roomLabel(room);
        }),
  );

  async function load(asked: Id): Promise<void> {
    turn += 1;
    const mine = turn;
    const answer = await readAiNotice(asked);
    if (mine === turn) {
      read = { guildId: asked, notice: answer.ok ? answer.value : null };
    }
  }

  $effect(() => {
    void load(guildId);
  });

  onMount(() =>
    onDispatch((event, payload) => {
      if ((event === "GUILD_AUTOMOD_UPDATE" && payload.guild_id === guildId) || event === "READY" || event === "RESUMED") {
        void load(guildId);
      }
    }),
  );
</script>

{#if known === null}
  <p class="ui-hint" role="status">{waiting}</p>
{:else if known.notice === null}
  <p class="ui-hint" role="status" data-testid="ai-notice">{NOTICE_UNKNOWN}</p>
{:else if lines.length > 0}
  <div class="ui-alert notice" class:danger={known.notice.place === "external"} role="note" data-testid="ai-notice" data-place={known.notice.place}>
    {#each lines as line (line)}
      <p>{line}</p>
    {/each}
  </div>
{/if}

<style>
  .notice {
    flex-direction: column;
    gap: 4px;
  }
  .notice p {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
