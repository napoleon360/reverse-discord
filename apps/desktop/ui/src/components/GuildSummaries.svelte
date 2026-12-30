<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { ApiError } from "../lib/api";
  import type { Id } from "../lib/api";
  import { placeBadge, placeLine, readAiPlace } from "../lib/automodAi";
  import type { AiPlace } from "../lib/automodAi";
  import { PAUSE_NOTES } from "../lib/socialText";
  import type { AiPause } from "../lib/socialText";
  import { app, describe, replaceGuild } from "../lib/store";
  import { guildSummarySettings, setAdultSummaries, setGuildSummaries } from "../lib/summaries";
  import type { GuildSummarySettings } from "../lib/summaries";
  import { instanceStatus } from "../lib/systemApi";
  import Icon from "./Icon.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  const SETTINGS_CHANGED = 40183;

  let available = $state<boolean | null>(null);
  let probeFailed = $state(false);
  let place = $state<AiPlace | null>(null);
  let pause = $state<AiPause | null>(null);
  let busy = $state(false);
  let confirmingOff = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let adult = $state<GuildSummarySettings | null>(null);
  let adultFailed = $state(false);
  let confirmingAdult = $state(false);
  let readings = 0;

  const guild = $derived($app.guilds.find((entry) => entry.id === guildId) ?? null);
  const enabled = $derived(guild?.summaries_enabled === true);
  const shielded = $derived($app.safety?.protected === true);

  $effect(() => {
    if (guild?.summaries_enabled === true) {
      untrack(() => void readAdult());
    }
  });

  async function readAdult(): Promise<void> {
    const reading = ++readings;
    try {
      const read = await guildSummarySettings(guildId);
      if (reading === readings) {
        adult = read;
        adultFailed = false;
        confirmingAdult &&= read.adult_rooms;
      }
    } catch {
      if (reading === readings) {
        adultFailed = adult === null;
      }
    }
  }

  async function applyAdult(next: boolean): Promise<void> {
    if (busy || adult === null || next === adult.adult_rooms) {
      return;
    }
    if (!next && !confirmingAdult) {
      confirmingAdult = true;
      notice = null;
      return;
    }
    busy = true;
    error = null;
    notice = null;
    try {
      readings += 1;
      adult = await setAdultSummaries(guildId, next, adult.updated_at);
      notice = next
        ? "Les salons 18+ seront résumés à partir de leurs prochains messages."
        : "Les salons 18+ ne sont plus résumés : leurs résumés ont été supprimés.";
    } catch (failure) {
      error =
        failure instanceof ApiError && failure.code === SETTINGS_CHANGED
          ? "Quelqu'un d'autre a modifié ce réglage entre-temps : il vient d'être relu, vérifiez-le."
          : describe(failure);
      await readAdult();
    } finally {
      busy = false;
      confirmingAdult = false;
    }
  }

  async function probe(): Promise<void> {
    probeFailed = false;
    try {
      const status = await instanceStatus();
      const ready = status.ask_enabled;
      pause = status.ai_pause ?? null;
      if (ready) {
        const engine = await readAiPlace(guildId);
        place = engine.ok ? (engine.value.place ?? null) : null;
      }
      available = ready;
    } catch {
      probeFailed = true;
    }
  }

  async function apply(next: boolean): Promise<void> {
    if (busy || guild === null) {
      return;
    }
    if (!next && !confirmingOff) {
      confirmingOff = true;
      return;
    }
    busy = true;
    error = null;
    notice = null;
    try {
      const updated = await setGuildSummaries(guildId, next);
      replaceGuild({ ...guild, summaries_enabled: updated.summaries_enabled === true });
      notice = next
        ? "Résumés activés : les prochaines conversations animées seront résumées."
        : "Résumés désactivés : les résumés existants ont été supprimés.";
    } catch (failure) {
      error = describe(failure);
    } finally {
      busy = false;
      confirmingOff = false;
    }
  }

  onMount(() => {
    void probe();
  });
</script>

<fieldset class="ui-section summaries" data-testid="guild-summaries">
  <legend>Résumés de conversations</legend>
  <p class="ui-hint">
    L'IA de l'instance résume les conversations animées des salons textuels en sujets, consultables par les membres
    dans « Sujets récents » en haut du salon. Les salons spoiler, les fils, les forums et les messages privés ne sont
    jamais résumés ; chaque salon peut être exclu dans ses paramètres.
  </p>
  <p class="status" data-testid="guild-summaries-state">
    <Icon name="sparkle" size={14} />
    {enabled ? "Activés sur ce serveur" : "Désactivés sur ce serveur"}
  </p>
  {#if pause !== null}
    <p class="ui-alert warning" role="note" data-testid="guild-summaries-pause" data-pause={pause}>
      {PAUSE_NOTES[pause]}{enabled ? " Les résumés déjà écrits restent lisibles, et tout reprend ensuite." : ""}
    </p>
  {:else if available === false && !enabled}
    <p class="ui-alert warning" role="note" data-testid="guild-summaries-unavailable">
      Indisponible : l'IA de l'instance n'est pas configurée. Un administrateur de l'instance doit la configurer dans
      le Panneau Admin avant de pouvoir activer les résumés.
    </p>
  {:else if available === false}
    <p class="ui-alert warning" role="note">
      L'IA de l'instance n'est plus configurée : aucun nouveau résumé n'est produit en attendant.
    </p>
  {:else if probeFailed}
    <p class="ui-hint" role="status">
      La disponibilité de l'IA de l'instance n'a pas pu être vérifiée.
      <button type="button" class="button-quiet ui-compact" onclick={() => void probe()}>Réessayer</button>
    </p>
  {/if}
  {#if available === true && pause === null}
    <p class="ui-alert" class:danger={place === "external"} class:warning={place === null || place === "unverified"} data-testid="guild-summaries-place" data-place={place}>
      {place === null
        ? "Impossible de savoir pour l'instant où l'IA lit les conversations : elles peuvent partir vers un service extérieur."
        : `${placeBadge(place)} : ${placeLine(place)}`}
    </p>
  {/if}
  {#if confirmingOff}
    <p class="ui-alert danger" role="alert" data-testid="guild-summaries-confirm">
      Désactiver supprime tous les résumés existants de ce serveur.
    </p>
  {/if}
  <div class="ui-actions">
    {#if enabled}
      {#if confirmingOff}
        <button type="button" class="button-secondary" disabled={busy} onclick={() => (confirmingOff = false)}>
          Annuler
        </button>
      {/if}
      <button
        type="button"
        class="button-danger"
        disabled={busy}
        data-testid="guild-summaries-toggle"
        onclick={() => void apply(false)}
      >
        {confirmingOff ? "Confirmer : désactiver et supprimer les résumés" : "Désactiver les résumés"}
      </button>
    {:else}
      <button
        type="button"
        class="button-primary"
        disabled={busy || available !== true}
        aria-describedby={available === false ? "guild-summaries-why" : undefined}
        data-testid="guild-summaries-toggle"
        onclick={() => void apply(true)}
      >
        Activer les résumés
      </button>
      {#if available === false}
        <span class="sr-only" id="guild-summaries-why">
          {pause === null ? "L'IA de l'instance n'est pas configurée." : "L'IA de l'instance est en pause."}
        </span>
      {/if}
    {/if}
  </div>
  {#if enabled && adult !== null}
    <RcordSwitch
      bind:checked={() => adult?.adult_rooms === true, (next) => void applyAdult(next)}
      label="Résumer aussi les salons 18+"
      hint={adult.adult_rooms
        ? "Le texte des salons 18+ est envoyé à l'IA de l'instance."
        : "Les salons 18+ ne sont pas résumés, et leur texte n'est pas envoyé à l'IA."}
      disabled={busy || (shielded && !adult.adult_rooms)}
      testid="guild-summaries-adult"
    />
    {#if shielded && !adult.adult_rooms}
      <p class="ui-hint">Votre compte est protégé : il ne peut pas activer ce réglage.</p>
    {/if}
    {#if confirmingAdult}
      <p class="ui-alert danger" role="alert" data-testid="guild-summaries-adult-confirm">
        Décocher supprime tous les résumés existants des salons 18+ de ce serveur.
      </p>
      <div class="ui-actions">
        <button type="button" class="button-secondary" disabled={busy} onclick={() => (confirmingAdult = false)}>Annuler</button>
        <button
          type="button"
          class="button-danger"
          disabled={busy}
          data-testid="guild-summaries-adult-off"
          onclick={() => void applyAdult(false)}
        >
          Confirmer : ne plus résumer les salons 18+
        </button>
      </div>
    {/if}
  {:else if enabled && adultFailed}
    <p class="ui-hint" role="status">
      Le réglage des salons 18+ n'a pas pu être lu.
      <button type="button" class="button-quiet ui-compact" onclick={() => void readAdult()}>Réessayer</button>
    </p>
  {/if}
  {#if notice !== null}
    <p class="ui-alert success" role="status">{notice}</p>
  {/if}
  {#if error !== null}
    <p class="ui-alert danger" role="alert">{error}</p>
  {/if}
</fieldset>

<style>
  .summaries {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 600;
  }
  .summaries .ui-hint,
  .summaries .ui-alert {
    margin: 0;
  }
</style>
