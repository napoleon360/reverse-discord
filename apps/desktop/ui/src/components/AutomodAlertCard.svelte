<script lang="ts">
  import type { AutomodAlert } from "../lib/api";
  import { TRIGGER_LABELS, matchedLabel } from "../lib/automodRules";
  import { display, spoilerHidden } from "../lib/displayPrefs";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";
  import SpoilerQuote from "./SpoilerQuote.svelte";

  type Props = { alert: AutomodAlert; content: string; authorName: string; veiled?: boolean };

  let { alert, content, authorName, veiled = false }: Props = $props();

  const where = $derived($app.channels.find((channel) => channel.id === alert.channel_id)?.name ?? "salon inconnu");
  const timeout = $derived(
    alert.timeout_secs === undefined
      ? null
      : alert.timeout_secs >= 3_600
        ? `${Math.round(alert.timeout_secs / 3_600)} h`
        : `${Math.round(alert.timeout_secs / 60)} min`,
  );
  const matched = $derived(matchedLabel(alert.trigger_type, alert.matched));
  let revealed = $state(false);
  const hidden = $derived(spoilerHidden(veiled, revealed, $display.chat.spoilers));
</script>

<article class="alert" data-testid="automod-alert" data-rule={alert.rule_name}>
  <header>
    <span class="mark" aria-hidden="true"><Icon name="shield" size={16} /></span>
    <strong>AutoMod</strong>
    <span>
      {alert.blocked ? "a bloqué" : "a signalé"} un message de <strong>{authorName}</strong> dans # {where}
    </span>
  </header>
  {#if content !== "" || (veiled && matched !== null)}
    <SpoilerQuote {content} {veiled} bind:revealed testid="automod-alert-excerpt" />
  {/if}
  <p class="meta">
    Règle « {alert.rule_name} » · {TRIGGER_LABELS[alert.trigger_type]}{matched === null || hidden ? "" : ` · ${matched}`}{timeout === null ? "" : ` · exclusion de ${timeout}`}
  </p>
</article>

<style>
  .alert {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 4px 16px;
    padding: 10px 12px;
    border-left: 3px solid var(--danger);
    border-radius: var(--radius-sm);
    background-color: var(--bg-danger-soft);
    color: var(--text-normal);
  }
  header {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .mark {
    display: inline-flex;
    color: var(--danger);
  }
  .alert :global(blockquote) {
    margin: 0;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background-color: var(--surface-inset);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .meta {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
</style>
