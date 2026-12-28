<script lang="ts">
  import { untrack } from "svelte";
  import type { Id } from "../../lib/api";
  import { SETTING_LABELS, SHARED_PACE, callsLine, familyChange, familyOverview, formatDay } from "../../lib/family";
  import type { FamilyOverview } from "../../lib/family";
  import { formatDate } from "../../lib/format";
  import { describeSafety } from "../../lib/safetyTexts";
  import { app } from "../../lib/store";

  type Props = { linkId: Id };

  let { linkId }: Props = $props();

  let view = $state<FamilyOverview | null>(null);
  let error = $state<string | null>(null);
  let turn = 0;
  let connected = true;

  const online = $derived($app.gatewayStatus === "online");

  async function load(): Promise<void> {
    turn += 1;
    const mine = turn;
    error = null;
    try {
      const loaded = await familyOverview(linkId);
      if (mine === turn) {
        view = loaded;
      }
    } catch (failure) {
      if (mine === turn) {
        view = null;
        error = describeSafety(failure);
      }
    }
  }

  $effect(() => {
    void $familyChange.turn;
    untrack(() => {
      if ($familyChange.linkId === linkId && $familyChange.ended) {
        turn += 1;
        view = null;
        return;
      }
      void load();
    });
  });

  $effect(() => {
    if (online && !connected) {
      void load();
    }
    connected = online;
  });
</script>

{#snippet newcomers(title: string, empty: string, listed: FamilyOverview["new_friends"], testid: string)}
  <section aria-label={title}>
    <h5>{title}</h5>
    {#if listed.length === 0}
      <p class="ui-hint">{empty}</p>
    {:else}
      <ul data-testid={testid}>
        {#each listed as entry, index (index)}
          <li><span class="name">{entry.name}</span><time datetime={entry.day}>{formatDay(entry.day)}</time></li>
        {/each}
      </ul>
    {/if}
  </section>
{/snippet}

<div class="view" data-testid="family-overview" aria-busy={view === null && error === null}>
  {#if error !== null}
    <p class="ui-alert danger" role="alert" data-testid="family-overview-error">{error}</p>
    <button type="button" class="button-quiet ui-compact" onclick={() => void load()}>Réessayer</button>
  {:else if view === null}
    <p class="ui-hint" role="status">Chargement du résumé…</p>
  {:else}
    <p class="ui-hint">
      Aujourd'hui et les {view.days} jours d'avant, jamais avant l'accord du {formatDate(view.accepted_at)}. Le parent et l'adolescent lisent exactement ce résumé.
    </p>
    <p class="ui-hint" data-testid="family-pace">{SHARED_PACE}</p>
    <section aria-label="Protection du compte">
      <h5>Protection du compte</h5>
      <p data-testid="family-protection">
        {view.protected ? (view.locked ? "Compte protégé, protection verrouillée." : "Compte protégé.") : "Compte non protégé."}
      </p>
    </section>
    {@render newcomers("Nouveaux amis", "Aucun nouvel ami.", view.new_friends, "family-friends")}
    {@render newcomers("Serveurs rejoints", "Aucun nouveau serveur.", view.new_guilds, "family-guilds")}
    <section aria-label="Appels privés">
      <h5>Appels privés</h5>
      <p data-testid="family-calls">{callsLine(view.voice_calls, view.video_calls)}</p>
      <p class="ui-hint">Jusqu'à hier : les appels d'aujourd'hui sont comptés demain.</p>
    </section>
    <section aria-label="Réglages de sécurité">
      <h5>Réglages de sécurité</h5>
      {#if view.setting_changes.length === 0}
        <p class="ui-hint">Aucun changement.</p>
      {:else}
        <ul data-testid="family-settings">
          {#each view.setting_changes as change, index (index)}
            <li><span class="name">{SETTING_LABELS[change.setting]}</span><time datetime={change.day}>{formatDay(change.day)}</time></li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
</div>

<style>
  .view {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  h5 {
    margin: 0 0 4px;
    color: var(--text-strong);
    font-size: 0.8125rem;
  }
  p {
    margin: 0;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 2px 12px;
  }
  .name {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  time {
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }
</style>
