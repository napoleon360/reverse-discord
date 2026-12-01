<script lang="ts">
  import type { AutomodAlert } from "../lib/api";
  import { TRIGGER_LABELS, matchedLabel } from "../lib/automodRules";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { alert: AutomodAlert; content: string; authorName: string };

  let { alert, content, authorName }: Props = $props();

  const where = $derived($app.channels.find((channel) => channel.id === alert.channel_id)?.name ?? "salon inconnu");
  const timeout = $derived(
    alert.timeout_secs === undefined
      ? null
      : alert.timeout_secs >= 3_600
        ? `${Math.round(alert.timeout_secs / 3_600)} h`
        : `${Math.round(alert.timeout_secs / 60)} min`,
  );
</script>

<article class="alert" data-testid="automod-alert" data-rule={alert.rule_name}>
  <header>
    <span class="mark" aria-hidden="true"><Icon name="shield" size={16} /></span>
    <strong>AutoMod</strong>
    <span>
      {alert.blocked ? "a bloqué" : "a signalé"} un message de <strong>{authorName}</strong> dans # {where}
    </span>
  </header>
  {#if content !== ""}
    <blockquote>{content}</blockquote>
  {/if}
  <p class="meta">
    Règle « {alert.rule_name} » · {TRIGGER_LABELS[alert.trigger_type]}{matchedLabel(alert.trigger_type, alert.matched) === null ? "" : ` · ${matchedLabel(alert.trigger_type, alert.matched)}`}{timeout === null ? "" : ` · exclusion de ${timeout}`}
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
  blockquote {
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
