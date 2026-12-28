<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../../lib/api";
  import { boostProgress, boostsLabel, gainOf, guildBoosts, placeBoosts } from "../../lib/community";
  import type { GuildBoosts } from "../../lib/community";
  import { formatDate } from "../../lib/format";
  import { onDispatch } from "../../lib/panels";
  import Icon from "../Icon.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  let boosts = $state<GuildBoosts | null>(null);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);
  let withdrawing = $state(false);

  const progress = $derived(boosts === null ? null : boostProgress(boosts));
  const crowded = $derived(
    boosts !== null &&
      (boosts.used.emojis > boosts.limits.emojis ||
        boosts.used.stickers > boosts.limits.stickers ||
        boosts.used.sounds > boosts.limits.sounds),
  );

  async function load(): Promise<void> {
    const loaded = await guildBoosts(guildId);
    if (loaded.ok) {
      boosts = loaded.value;
      failure = null;
    } else {
      failure = loaded.error;
    }
  }

  onMount(() => {
    void load();
    return onDispatch((event, payload) => {
      if ((event === "GUILD_BOOSTS_UPDATE" && payload.guild_id === guildId) || event === "READY" || event === "RESUMED") {
        void load();
      }
    });
  });

  async function place(slots: number): Promise<void> {
    if (busy || boosts === null) {
      return;
    }
    const before = boosts.own.placed;
    if (slots < before && !withdrawing) {
      withdrawing = true;
      return;
    }
    withdrawing = false;
    busy = true;
    notice = null;
    const placed = await placeBoosts(guildId, slots);
    busy = false;
    if (!placed.ok) {
      failure = placed.error;
      return;
    }
    failure = null;
    boosts = placed.value;
    notice =
      slots > before
        ? "Merci : votre soutien compte dès maintenant."
        : "Soutien retiré. Ce que le serveur a déjà ajouté reste en place.";
  }
</script>

<div class="pane" data-testid="guild-boosts">
  {#if boosts === null || progress === null}
    {#if failure}
      <p class="ui-alert danger" role="alert">{failure}</p>
      <div class="ui-actions"><button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button></div>
    {:else}
      <p class="ui-hint" role="status">Chargement…</p>
    {/if}
  {:else}
    {@const own = boosts.own}
    <section class="banner" aria-labelledby="boosts-title">
      <div class="headline">
        <h3 id="boosts-title"><Icon name="rocket" size={18} />{boostsLabel(boosts.count)}</h3>
        <span class="ui-badge" data-testid="boost-tier">
          {boosts.everything_open ? "Tout est ouvert" : boosts.tier === 0 ? "Aucun palier" : `Palier ${boosts.tier}`}
        </span>
      </div>
      <div
        class="track"
        role="progressbar"
        aria-label="Progression vers le prochain palier"
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={Math.round(progress.share * 100)}
      >
        <span style:width={`${progress.share * 100}%`}></span>
      </div>
      <p class="ui-hint">
        {#if boosts.everything_open}
          Cette instance ouvre tous les emplacements sans condition.
        {:else if progress.next === null}
          Le dernier palier est atteint.
        {:else}
          Encore {boostsLabel(progress.missing)} pour le palier {boosts.tier + 1}.
        {/if}
      </p>
    </section>

    <fieldset class="ui-section">
      <legend>Votre soutien</legend>
      <p class="ui-hint">
        Gratuit : chaque compte dispose de {boostsLabel(own.per_user)}, à placer sur les serveurs de son choix. Il vous en reste
        {own.available} pour ce serveur{own.placed > 0 ? `, et ${own.placed} ${own.placed > 1 ? "y sont" : "y est"} déjà` : ""}.
        Les membres ne voient que le nombre total ; le journal d'audit garde qui a placé ou retiré un soutien. Votre profil porte
        ici un badge discret, que vous pouvez masquer.
      </p>
      {#if own.account_ready_at !== null}
        <p class="ui-hint" role="status" data-testid="boost-young">
          Votre compte pourra soutenir un serveur à partir du {formatDate(own.account_ready_at)}.
        </p>
      {:else if own.available === 0 && own.placed < own.per_user}
        <p class="ui-hint" role="status">
          {own.next_at === null
            ? "Vos soutiens sont tous placés sur d'autres serveurs : retirez-en un là-bas pour le déplacer."
            : `Un soutien retiré ailleurs se repose 7 jours : le prochain sera libre le ${formatDate(own.next_at)}.`}
        </p>
      {/if}
      <div class="ui-actions">
        <button
          type="button"
          class="button-primary"
          disabled={busy || own.available === 0 || own.account_ready_at !== null}
          data-testid="boost-add"
          onclick={() => void place(own.placed + 1)}
        >
          Soutenir ce serveur
        </button>
        {#if own.placed > 0}
          <button type="button" class="button-quiet" disabled={busy} data-testid="boost-remove" onclick={() => void place(own.placed - 1)}>
            {withdrawing ? "Confirmer le retrait" : "Retirer un soutien"}
          </button>
        {/if}
      </div>
      {#if withdrawing}
        <p class="ui-hint" role="status">
          {own.movable_at === null
            ? "Le soutien sera libre tout de suite."
            : `Placé récemment, il ne pourra aller sur un autre serveur qu'à partir du ${formatDate(own.movable_at)}. Vous pourrez le remettre ici quand vous voulez.`}
        </p>
      {/if}
      {#if failure}
        <p class="ui-alert danger" role="alert">{failure}</p>
      {:else if notice}
        <p class="ui-alert success" role="status" data-testid="boost-notice">{notice}</p>
      {/if}
    </fieldset>

    <fieldset class="ui-section">
      <legend>Paliers</legend>
      <ul class="tiers">
        {#each boosts.tiers as _, tier (tier)}
          <li class:reached={tier <= boosts.tier}>
            <strong>{tier === 0 ? "Départ" : `Palier ${tier}`}</strong>
            <span>{gainOf(boosts, tier)}</span>
            <span class="ui-hint">
              {tier === 0 ? "Pour tous les serveurs" : boosts.everything_open ? "Ouvert par l'instance" : `À partir de ${boostsLabel(boosts.thresholds[tier - 1])}`}
            </span>
          </li>
        {/each}
      </ul>
      <p class="ui-hint" data-testid="boost-used">
        Utilisés : {boosts.used.emojis} emojis sur {boosts.limits.emojis}, {boosts.used.stickers} autocollants sur {boosts.limits.stickers},
        {boosts.used.sounds} sons sur {boosts.limits.sounds}.
        {#if crowded}
          Rien n'est supprimé au-dessus de la limite : seul l'ajout attend qu'une place se libère.
        {/if}
      </p>
    </fieldset>
  {/if}
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .banner {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 16px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: 8px;
    background-color: var(--rcord-surface-inset);
  }
  .headline {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: 1rem;
    font-variant-numeric: tabular-nums;
  }
  .track {
    height: 8px;
    overflow: hidden;
    border-radius: 4px;
    background-color: var(--rcord-bg-selected);
  }
  .track span {
    display: block;
    height: 100%;
    border-radius: 4px;
    background-color: var(--rcord-accent);
    transition: width 150ms ease;
  }
  .tiers {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tiers li {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: 8px;
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }
  .tiers li.reached {
    border-color: var(--rcord-accent);
  }
  @media (prefers-reduced-motion: reduce) {
    .track span {
      transition: none;
    }
  }
</style>
