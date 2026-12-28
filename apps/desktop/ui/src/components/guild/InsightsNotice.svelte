<script lang="ts">
  import type { Id } from "../../lib/api";
  import { noticeWords, readNotice } from "../../lib/insights";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  const words = $derived(readNotice(guildId).then(noticeWords));
</script>

{#await words then said}
  {#if said !== null}
    <p class="ui-hint" data-testid="insights-notice-line">{said}</p>
  {/if}
{/await}
