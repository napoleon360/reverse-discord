<script lang="ts">
  import type { Relationship } from "../lib/api";
  import { accentColor, avatarPicture, displayName, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { app } from "../lib/store";
  import { setFriendOnlineAlerts, setMissedDigest, setOnlineAlert } from "../lib/onlineAlerts";
  import { ONLINE_ALERTS_MAX } from "../lib/socialText";
  import Icon from "./Icon.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";

  let filter = $state("");
  let busy = $state<string | null>(null);
  let hoveredRow = $state<string | null>(null);

  const enabled = $derived($app.settings.ui.friend_online_alerts !== false);
  const digest = $derived($app.settings.ui.missed_digest !== false);
  const friends = $derived($app.relationships.filter((entry) => entry.kind === "friend"));
  const watched = $derived(
    $app.onlineAlerts.flatMap((id) => friends.filter((entry) => entry.user.id === id)),
  );
  const full = $derived($app.onlineAlerts.length >= ONLINE_ALERTS_MAX);
  const candidates = $derived.by((): Relationship[] => {
    const wanted = filter.trim().toLocaleLowerCase("fr");
    return friends.filter(
      (entry) =>
        !$app.onlineAlerts.includes(entry.user.id) &&
        (wanted === "" ||
          displayName(entry.user).toLocaleLowerCase("fr").includes(wanted) ||
          entry.user.username.toLocaleLowerCase("fr").includes(wanted)),
    );
  });

  async function change(entry: Relationship, on: boolean): Promise<void> {
    busy = entry.user.id;
    try {
      await setOnlineAlert(entry.user.id, on);
    } finally {
      busy = null;
    }
  }
</script>

{#snippet person(entry: Relationship)}
  {@const picture = avatarPicture(entry.user.avatar_url, { motion: $motion, hovering: hoveredRow === entry.user.id })}
  <span class="avatar" style:background={picture === null ? accentColor(entry.user.id) : undefined} aria-hidden="true">
    {#if picture}
      <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
    {:else}
      {initials(displayName(entry.user))}
    {/if}
  </span>
  <span class="name">
    <strong>{displayName(entry.user)}</strong>
    <span>{entry.user.username}</span>
  </span>
{/snippet}

<fieldset class="ui-section online-alerts" id="settings-anchor-online-alerts" data-testid="online-alerts-settings">
  <legend>Alertes de connexion des amis</legend>
  <div data-setting="Alertes de connexion des amis">
    <RcordSwitch
      label="M'avertir quand un ami suivi se connecte"
      hint="Au plus une alerte par ami toutes les 10 minutes, jamais en « Ne pas déranger », en sourdine ni pour une personne invisible. Vos amis ne savent pas que vous les suivez. Le réglage est enregistré sur le serveur et suit vos appareils."
      checked={enabled}
      testid="friend-online-alerts"
      onchange={(on) => setFriendOnlineAlerts(on)}
    />
  </div>

  <p class="group-title">
    <Icon name="bell" size={12} />
    Amis suivis — <span data-testid="online-alerts-count">{watched.length}</span> / {ONLINE_ALERTS_MAX}
  </p>
  <ul class="people" class:paused={!enabled} data-testid="online-alerts-list">
    {#each watched as entry (entry.user.id)}
      <li
        data-testid="online-alert-row"
        data-user-id={entry.user.id}
        onpointerenter={() => (hoveredRow = entry.user.id)}
        onpointerleave={() => (hoveredRow = null)}
      >
        {@render person(entry)}
        <button
          type="button"
          class="button-quiet ui-compact"
          disabled={busy !== null}
          aria-label={`Ne plus suivre ${displayName(entry.user)} : ne plus être averti de sa connexion`}
          data-testid="online-alert-remove"
          onclick={() => void change(entry, false)}
        >
          <Icon name="bell-off" size={14} />
          Ne plus suivre
        </button>
      </li>
    {:else}
      <li class="empty">
        Aucun ami suivi. Faites un clic droit sur un ami puis « M'avertir quand cette personne se connecte », ou
        choisissez-le ci-dessous.
      </li>
    {/each}
  </ul>

  <label class="filter">
    <span class="group-title">Suivre un ami</span>
    <input
      type="search"
      placeholder="Filtrer vos amis"
      autocomplete="off"
      bind:value={filter}
      data-testid="online-alert-filter"
    />
  </label>
  {#if full}
    <p class="ui-hint" role="status">Vous suivez déjà {ONLINE_ALERTS_MAX} amis : retirez-en un pour en suivre un autre.</p>
  {/if}
  <ul class="people candidates" data-testid="online-alert-candidates">
    {#each candidates as entry (entry.user.id)}
      <li
        data-testid="online-alert-candidate"
        data-user-id={entry.user.id}
        onpointerenter={() => (hoveredRow = entry.user.id)}
        onpointerleave={() => (hoveredRow = null)}
      >
        {@render person(entry)}
        <button
          type="button"
          class="button-quiet ui-compact"
          disabled={busy !== null || full}
          aria-label={`Suivre ${displayName(entry.user)} : m'avertir quand cette personne se connecte`}
          data-testid="online-alert-add"
          onclick={() => void change(entry, true)}
        >
          <Icon name="bell" size={14} />
          Suivre
        </button>
      </li>
    {:else}
      <li class="empty">
        {friends.length === 0 ? "Ajoutez d'abord des amis." : "Aucun autre ami ne correspond."}
      </li>
    {/each}
  </ul>
</fieldset>

<fieldset class="ui-section" id="settings-anchor-missed-digest" data-testid="missed-digest-settings">
  <legend>Ce que vous avez manqué</legend>
  <div data-setting="Ce que vous avez manqué">
    <RcordSwitch
      label="Proposer les sujets manqués à l'ouverture d'un salon"
      hint="Dans un salon résumé par l'IA de l'instance, un bandeau liste les sujets abordés depuis votre dernière lecture et ouvre « Sujets récents » sur eux. Désactivez-le pour ne jamais voir ce bandeau."
      checked={digest}
      testid="missed-digest"
      onchange={(on) => setMissedDigest(on)}
    />
  </div>
</fieldset>

<style>
  .online-alerts {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .group-title {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    font-variant-numeric: tabular-nums;
  }
  .people {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 260px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .people.paused {
    opacity: 0.7;
  }
  .people li {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 6px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .people li.empty {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .avatar {
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 28px;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .name {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .name strong {
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.875rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .people button {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
  }
  .filter {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .filter input {
    width: 100%;
  }
  @media (max-width: 767px) {
    .people button {
      min-height: 44px;
    }
  }
</style>
