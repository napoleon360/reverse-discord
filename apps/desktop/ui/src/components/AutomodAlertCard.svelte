<script lang="ts">
  import type { AutomodAlert, Id } from "../lib/api";
  import { alertVerb, markFalsePositive } from "../lib/automodAi";
  import { TRIGGER_LABELS, matchedLabel } from "../lib/automodRules";
  import { display, spoilerHidden } from "../lib/displayPrefs";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";
  import SpoilerQuote from "./SpoilerQuote.svelte";

  type Props = {
    alert: AutomodAlert;
    content: string;
    authorName: string;
    veiled?: boolean;
    place?: { channelId: Id; messageId: Id };
    reviews?: boolean;
    onopen?: () => void;
  };

  let { alert, content, authorName, veiled = false, place, reviews = false, onopen }: Props = $props();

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
  let busy = $state(false);
  let failure = $state<string | null>(null);
  const hidden = $derived(spoilerHidden(veiled, revealed, $display.chat.spoilers));
  const reason = $derived(alert.reason === undefined || alert.reason === "" ? null : alert.reason);

  async function review(): Promise<void> {
    if (busy || place === undefined) {
      return;
    }
    busy = true;
    const marked = await markFalsePositive(place.channelId, place.messageId, alert.false_positive !== true);
    busy = false;
    failure = marked.ok ? null : marked.error;
  }
</script>

<article class="alert" data-testid="automod-alert" data-rule={alert.rule_name}>
  <header>
    <span class="mark" aria-hidden="true"><Icon name="shield" size={16} /></span>
    <strong>AutoMod</strong>
    <span>
      {alertVerb(alert)} un message de <strong>{authorName}</strong> dans # {where}
    </span>
  </header>
  {#if content !== "" || (veiled && matched !== null)}
    <SpoilerQuote {content} {veiled} bind:revealed testid="automod-alert-excerpt" />
  {:else if veiled && reason !== null}
    <SpoilerQuote {content} {veiled} bind:revealed testid="automod-alert-reveal" />
  {/if}
  <p class="meta">
    Règle « {alert.rule_name} » · {TRIGGER_LABELS[alert.trigger_type]}{matched === null || hidden ? "" : ` · ${matched}`}{alert.confidence === undefined ? "" : ` · certitude de l'IA : ${alert.confidence} %`}{timeout === null ? "" : ` · exclusion de ${timeout}`}
  </p>
  {#if reason !== null && !hidden}
    <p class="reason" data-testid="automod-alert-reason">Raison donnée par l'IA : « {reason} »</p>
  {/if}
  {#if alert.trigger_type === "ai_policy"}
    <div class="review">
      {#if alert.false_positive === true}
        <span class="ui-badge" data-testid="automod-alert-wrong">Faux positif</span>
      {/if}
      {#if alert.message_id !== undefined && onopen !== undefined}
        <button type="button" class="button-quiet ui-compact" data-testid="automod-alert-open" onclick={onopen}>Aller au message</button>
      {/if}
      {#if reviews && place !== undefined}
        <button type="button" class="button-quiet ui-compact" disabled={busy} data-testid="automod-alert-review" onclick={() => void review()}>
          {alert.false_positive === true ? "Ce n'est pas un faux positif" : "Noter un faux positif"}
        </button>
      {/if}
    </div>
    {#if failure !== null}
      <p class="meta" role="alert">{failure}</p>
    {/if}
  {/if}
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
  .reason {
    margin: 0;
    font-size: 0.875rem;
    overflow-wrap: anywhere;
  }
  .review {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .meta {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
</style>
