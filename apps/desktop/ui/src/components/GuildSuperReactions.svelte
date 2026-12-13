<script lang="ts">
  import { onMount } from "svelte";
  import { guildSuperReactions, setGuildSuperReactions } from "../lib/apiExtra";
  import type { GuildSuperReactions } from "../lib/apiExtra";
  import type { Id } from "../lib/api";
  import { onDispatch } from "../lib/panels";
  import { describe } from "../lib/store";

  type Props = { guildId: Id; canManage: boolean };

  let { guildId, canManage }: Props = $props();

  let setting = $state<GuildSuperReactions | null>(null);
  let loadFailed = $state(false);
  let lowered = $state(false);
  let draft = $state(0);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);

  const ceiling = $derived(setting?.instance_limit ?? 0);
  const validDraft = $derived(Number.isInteger(draft) && draft >= 0 && draft <= ceiling);
  const changed = $derived(
    setting !== null && (lowered ? setting.per_hour !== draft : setting.per_hour !== null),
  );

  function adopt(next: GuildSuperReactions): void {
    setting = next;
    lowered = next.per_hour !== null;
    draft = next.per_hour ?? next.instance_limit;
  }

  async function load(): Promise<void> {
    loadFailed = false;
    try {
      adopt(await guildSuperReactions(guildId));
    } catch {
      loadFailed = true;
    }
  }

  onMount(() => {
    void load();
    return onDispatch((event, payload) => {
      if (event === "GUILD_SUPER_REACTIONS_UPDATE" && payload.guild_id === guildId && !busy) {
        const perHour = typeof payload.per_hour === "number" ? payload.per_hour : null;
        const instance = typeof payload.instance_limit === "number" ? payload.instance_limit : ceiling;
        const effective = typeof payload.effective === "number" ? payload.effective : instance;
        adopt({ guild_id: guildId, per_hour: perHour, instance_limit: instance, effective });
      }
    });
  });

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || !canManage || (lowered && !validDraft)) {
      return;
    }
    busy = true;
    error = null;
    notice = null;
    try {
      adopt(await setGuildSuperReactions(guildId, lowered ? draft : null));
      notice = lowered ? "Limite du serveur enregistrée." : "Le serveur suit de nouveau la limite de l'instance.";
    } catch (failure) {
      error = describe(failure);
    } finally {
      busy = false;
    }
  }
</script>

<section class="ui-section super" aria-labelledby="super-title" data-testid="guild-super-reactions">
  <h3 id="super-title">Super Réactions</h3>
  {#if loadFailed}
    <p class="ui-alert danger" role="alert">
      La limite des Super Réactions n'a pas pu être chargée.
      <button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button>
    </p>
  {:else if setting === null}
    <p class="ui-hint">Chargement…</p>
  {:else if setting.instance_limit === 0}
    <p class="ui-hint">L'hébergeur a désactivé les Super Réactions sur cette instance.</p>
  {:else}
    <p class="ui-hint">
      Chaque personne peut ajouter au plus {setting.instance_limit} Super Réaction{setting.instance_limit > 1 ? "s" : ""} par heure sur cette instance.
      Ce serveur peut abaisser cette limite pour ses salons, ou la mettre à 0 pour les désactiver.
      Limite appliquée ici : <strong data-testid="super-effective">{setting.effective}</strong> par heure.
    </p>
    {#if canManage}
      <form class="limit" onsubmit={save}>
        <fieldset disabled={busy}>
          <legend class="sr-only">Limite des Super Réactions de ce serveur</legend>
          <label class="ui-choice">
            <input type="checkbox" bind:checked={lowered} data-testid="super-lowered" />
            Abaisser la limite pour ce serveur
          </label>
          {#if lowered}
            <label class="ui-form-label">
              Super Réactions par personne et par heure (0 à {ceiling})
              <input
                class="ui-field"
                type="number"
                min="0"
                max={ceiling}
                step="1"
                inputmode="numeric"
                bind:value={draft}
                aria-invalid={!validDraft}
                data-testid="super-limit"
              />
            </label>
          {/if}
          <div class="ui-actions">
            <button class="button-primary" type="submit" disabled={!changed || (lowered && !validDraft)} data-testid="super-save">
              {busy ? "Enregistrement…" : "Enregistrer"}
            </button>
          </div>
        </fieldset>
      </form>
    {/if}
  {/if}
  {#if error}
    <p class="ui-alert danger" role="alert">{error}</p>
  {/if}
  {#if notice}
    <p class="ui-alert success" role="status">{notice}</p>
  {/if}
</section>

<style>
  .super {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .super h3 {
    margin: 0;
    color: var(--text-strong);
    font-size: 1rem;
  }
  .limit fieldset {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .limit .ui-field {
    max-width: 160px;
    font-variant-numeric: tabular-nums;
  }
</style>
