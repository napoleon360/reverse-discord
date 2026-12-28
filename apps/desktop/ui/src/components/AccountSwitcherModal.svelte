<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import { ACCOUNTS_MAX, canAdd } from "../lib/accountVault";
  import type { SavedAccount } from "../lib/accountVault";
  import { addAccount, forget, savedAccounts, switchTo } from "../lib/accounts";
  import { accentColor, avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { onclose: () => void };

  let { onclose }: Props = $props();

  let accounts = $state<SavedAccount[]>(savedAccounts());
  let busy = $state<string | null>(null);
  let failure = $state<string | null>(null);

  const current = $derived($app.user);
  const others = $derived(accounts.filter((entry) => entry.id !== current?.id));
  const addable = $derived(canAdd(accounts, accounts[0]?.server ?? "", current?.id ?? null) || accounts.length === 0);

  function label(entry: { display_name: string | null; username: string }): string {
    return entry.display_name ?? entry.username;
  }

  async function choose(entry: SavedAccount): Promise<void> {
    if (busy !== null) {
      return;
    }
    busy = entry.id;
    failure = null;
    const outcome = await switchTo(entry);
    busy = null;
    accounts = savedAccounts();
    if (outcome === null) {
      onclose();
    } else {
      failure = outcome;
    }
  }

  async function add(): Promise<void> {
    if (busy !== null) {
      return;
    }
    busy = "add";
    failure = null;
    const outcome = await addAccount();
    busy = null;
    if (outcome === null) {
      onclose();
    } else {
      failure = outcome;
    }
  }

  async function drop(entry: SavedAccount): Promise<void> {
    if (busy !== null) {
      return;
    }
    busy = `forget:${entry.id}`;
    await forget(entry);
    busy = null;
    accounts = savedAccounts();
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet avatar(id: string, name: string, url: string | null)}
  {@const picture = avatarPicture(url, { motion: $motion })}
  <span class="avatar" style:background={picture === null ? accentColor(id) : undefined} aria-hidden="true">
    {#if picture}
      <img src={picture} alt="" referrerpolicy="no-referrer" />
    {:else}
      {initials(name)}
    {/if}
  </span>
{/snippet}

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer le sélecteur de comptes" onclick={onclose}></button>
  <div
    class="ui-dialog switcher"
    role="dialog"
    aria-modal="true"
    aria-labelledby="account-switcher-title"
    data-testid="account-switcher"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="users" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="account-switcher-title">Changer de compte</h2>
        <p class="ui-dialog-subtitle">Jusqu'à {ACCOUNTS_MAX} comptes sur cet appareil, chacun avec sa propre session</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body">
      <ul class="accounts">
        {#if current !== null}
          <li class="account active" data-testid="account-current">
            {@render avatar(current.id, label(current), current.avatar_url)}
            <span class="names">
              <strong>{label(current)}</strong>
              <span class="muted">@{current.username}</span>
            </span>
            <span class="ui-badge success">Actif</span>
          </li>
        {/if}
        {#each others as entry (entry.id)}
          <li class="account" data-testid="account-entry" data-username={entry.username}>
            {@render avatar(entry.id, label(entry), entry.avatar_url)}
            <span class="names">
              <strong>{label(entry)}</strong>
              <span class="muted">@{entry.username}</span>
            </span>
            <button
              type="button"
              class="button-primary ui-compact"
              disabled={busy !== null}
              data-testid="account-switch"
              onclick={() => void choose(entry)}
            >
              {busy === entry.id ? "Connexion…" : current === null ? "Se connecter" : "Basculer"}
            </button>
            <button
              type="button"
              class="icon-button"
              title={`Retirer ${label(entry)} de cet appareil`}
              aria-label={`Retirer ${label(entry)} de cet appareil`}
              disabled={busy !== null}
              data-testid="account-forget"
              onclick={() => void drop(entry)}
            >
              <Icon name="trash" size={16} />
            </button>
          </li>
        {:else}
          {#if current !== null}
            <li class="ui-empty">Aucun autre compte enregistré sur cet appareil.</li>
          {/if}
        {/each}
      </ul>
      {#if failure}
        <p class="ui-alert danger" role="alert" data-testid="account-switch-error">{failure}</p>
      {/if}
      <p class="ui-hint">
        Basculer ferme proprement la connexion en temps réel du compte actif et ouvre celle du compte choisi, sans
        vous déconnecter de l'autre. Chaque compte garde sa personnalisation. Retirer un compte ferme sa session et
        efface sa personnalisation de cet appareil : apparence, thèmes, image de fond, sons et mods.
      </p>
    </div>
    {#if current !== null}
      <footer class="ui-dialog-foot">
        <button
          type="button"
          class="button-secondary"
          disabled={busy !== null || !addable}
          data-testid="account-add"
          onclick={() => void add()}
        >
          <Icon name="user-plus" size={16} />
          Ajouter un compte
        </button>
      </footer>
    {/if}
  </div>
</div>

<style>
  .switcher {
    width: min(440px, 100%);
  }
  .accounts {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .account {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary-alt, transparent);
  }
  .account.active {
    border-color: color-mix(in srgb, var(--text-accent) 45%, transparent);
  }
  .avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    overflow: hidden;
    border-radius: 50%;
    color: #fff;
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .names {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .names strong,
  .names .muted {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .muted {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
</style>
