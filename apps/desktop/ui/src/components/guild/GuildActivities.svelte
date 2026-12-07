<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { ApiError } from "../../lib/api";
  import type { Id } from "../../lib/api";
  import { fetchStatsEnabled, resetStats, setStatsEnabled } from "../../lib/activityStats";
  import { RANKED_GAMES, STATS_UPDATE_EVENT } from "../../lib/activityStatsView";
  import { onDispatch } from "../../lib/panels";
  import { app } from "../../lib/store";
  import RcordSwitch from "../RcordSwitch.svelte";
  import TwoStepButton from "../activities/TwoStepButton.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  let enabled = $state<boolean | null>(null);
  let failed = $state(false);
  let busy = $state(false);
  let target = $state("");
  let notice = $state<string | null>(null);
  let failure = $state<string | null>(null);

  const online = $derived($app.gatewayStatus === "online");
  const targetName = $derived(target === "" ? "tous les jeux" : (RANKED_GAMES.find((game) => game.id === target)?.name ?? "ce jeu"));

  function describe(error: unknown): string {
    if (error instanceof ApiError && error.status === 403) {
      return "Vous n'avez plus la permission de gérer ce serveur.";
    }
    if (error instanceof ApiError && error.status === 429) {
      return "Trop de demandes d'un coup : patientez quelques secondes.";
    }
    return online ? "L'opération a échoué. Réessayez dans un instant." : "Vous êtes hors ligne : réessayez après la reconnexion.";
  }

  async function load(): Promise<void> {
    failed = false;
    try {
      enabled = await fetchStatsEnabled(guildId);
    } catch {
      failed = true;
    }
  }

  async function toggle(next: boolean): Promise<void> {
    busy = true;
    failure = null;
    notice = null;
    enabled = next;
    try {
      enabled = await setStatsEnabled(guildId, next);
      notice = enabled ? "Classements activés : les prochaines parties seront comptées." : "Classements désactivés : plus aucune partie n'est enregistrée.";
    } catch (error) {
      enabled = !next;
      failure = describe(error);
    }
    busy = false;
  }

  async function reset(): Promise<void> {
    busy = true;
    failure = null;
    notice = null;
    try {
      const removed = await resetStats(guildId, target === "" ? null : target);
      notice = removed === 0 ? `Rien à effacer pour ${targetName}.` : `Classement remis à zéro pour ${targetName} (${removed} ligne${removed > 1 ? "s" : ""} effacée${removed > 1 ? "s" : ""}).`;
    } catch (error) {
      failure = describe(error);
    }
    busy = false;
  }

  $effect(() => {
    void guildId;
    untrack(() => void load());
  });

  onMount(() =>
    onDispatch((event, payload) => {
      if (event === STATS_UPDATE_EVENT && payload.guild_id === guildId && typeof payload.enabled === "boolean" && !busy) {
        enabled = payload.enabled;
      }
    }),
  );
</script>

<section class="section" aria-label="Activités et classements" data-testid="guild-activities">
  <p class="ui-hint">
    Les jeux intégrés (Puissance 4, Échecs, Sketch & Guess, Quiz, Poker, Mots Codés, Téléphone Arabe Dessiné, Petit Bac) peuvent tenir un classement propre à ce serveur.
    Seules les parties à deux joueurs humains ou plus, lancées dans un salon du serveur, sont comptées : jamais les messages privés, les parties en solo ni celles contre un robot.
  </p>

  {#if failed}
    <div class="ui-alert danger" role="alert" data-testid="guild-activities-failed">
      <span>Impossible de lire le réglage des classements.</span>
      <button type="button" class="button-quiet ui-compact" onclick={() => void load()}>Réessayer</button>
    </div>
  {:else if enabled === null}
    <p class="ui-hint" role="status">Chargement…</p>
  {:else}
    <RcordSwitch
      checked={enabled}
      label="Classements des jeux"
      hint="Désactivé, aucune partie n'est enregistrée et l'onglet « Classement » disparaît des salons d'attente."
      testid="guild-activities-stats"
      disabled={busy || !online}
      onchange={(value) => void toggle(value)}
    />

    <div class="reset" role="group" aria-labelledby="guild-activities-reset">
      <h3 id="guild-activities-reset" class="ui-label">Remettre à zéro</h3>
      <p class="ui-hint">Efface définitivement les victoires, parties et records enregistrés. Cette action est inscrite au journal d'audit.</p>
      <div class="row">
        <label class="sr-only" for="guild-activities-game">Jeu à remettre à zéro</label>
        <select id="guild-activities-game" bind:value={target} disabled={busy} data-testid="guild-activities-game">
          <option value="">Tous les jeux</option>
          {#each RANKED_GAMES as game (game.id)}
            <option value={game.id}>{game.name}</option>
          {/each}
        </select>
        <TwoStepButton
          label="Remettre à zéro"
          confirmLabel={`Effacer ${targetName}`}
          testid="guild-activities-reset"
          disabled={busy || !online}
          onconfirm={() => void reset()}
        />
      </div>
    </div>
  {/if}

  {#if !online}
    <p class="ui-alert warning" role="status">Vous êtes hors ligne : les réglages reviendront à la reconnexion.</p>
  {/if}
  {#if notice !== null}
    <p class="ui-alert success" role="status" data-testid="guild-activities-notice">{notice}</p>
  {/if}
  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="guild-activities-error">{failure}</p>
  {/if}
</section>

<style>
  .section {
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 720px;
  }
  .section > .ui-hint {
    margin: 0;
  }
  .reset {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 16px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .reset h3 {
    margin: 0;
  }
  .reset .ui-hint {
    margin: 0;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .ui-alert {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
  }
</style>
