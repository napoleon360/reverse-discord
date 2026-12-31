<script lang="ts">
  import { onMount } from "svelte";
  import { motion } from "../../lib/avatarMotion";
  import { avatarPicture, formatDate, initials } from "../../lib/format";
  import { OAUTH_AUTHORIZATIONS_UPDATE, rightLabel } from "../../lib/oauth";
  import type { AuthorizedApp } from "../../lib/oauth";
  import { authorizedApps, revokeApp } from "../../lib/oauthApi";
  import { onDispatch } from "../../lib/panels";
  import Icon from "../Icon.svelte";

  let apps = $state<AuthorizedApp[] | null>(null);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let confirming = $state<string | null>(null);
  let busy = $state(false);
  let turn = 0;

  async function load(): Promise<void> {
    const mine = ++turn;
    const read = await authorizedApps();
    if (mine !== turn) {
      return;
    }
    if (read.ok) {
      apps = read.value;
      failure = null;
    } else {
      failure = read.error;
    }
  }

  async function revoke(app: AuthorizedApp): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    notice = null;
    const mine = ++turn;
    const left = await revokeApp(app.application_id);
    busy = false;
    confirming = null;
    if (!left.ok) {
      failure = left.error;
      return;
    }
    failure = null;
    notice = `${app.name} n'a plus accès à votre compte.`;
    if (mine === turn) {
      apps = left.value;
    }
  }

  onMount(() => {
    void load();
    return onDispatch((event) => {
      if (event === OAUTH_AUTHORIZATIONS_UPDATE || event === "USER_SAFETY_UPDATE" || event === "RESUMED" || event === "READY") {
        void load();
      }
    });
  });
</script>

<section class="ui-section" id="settings-anchor-authorized-apps" data-testid="authorized-apps">
  <h3 class="ui-section-title">Applications autorisées</h3>
  <p class="ui-hint">
    Les sites et logiciels où vous vous êtes connecté avec rcord. Aucun de ces accès ne permet de lire vos messages. Changer
    votre mot de passe les retire tous.
  </p>
  {#if notice !== null}
    <p class="ui-alert success" role="status" data-testid="authorized-apps-notice">{notice}</p>
  {/if}
  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="authorized-apps-error">{failure}</p>
    <button type="button" class="button-ghost ui-compact" onclick={() => void load()}>Réessayer</button>
  {/if}
  {#if apps === null}
    {#if failure === null}
      <p class="ui-hint" role="status">Chargement…</p>
    {/if}
  {:else if apps.length === 0}
    <p class="ui-empty" data-testid="connections-apps-empty">Aucune application n'a accès à votre compte.</p>
  {:else}
    <ul class="list">
      {#each apps as app (app.application_id)}
        {@const icon = avatarPicture(app.icon_url, { motion: $motion, always: false })}
        <li class="app" data-testid={`authorized-app-${app.application_id}`}>
          <div class="head">
            <span class="avatar" aria-hidden="true">
              {#if icon !== null}<img src={icon} alt="" />{:else}{initials(app.name)}{/if}
            </span>
            <span class="name">
              <strong>{app.name}</strong>
              {#if app.verified}<span class="ui-badge success"><Icon name="verified" size={12} />Vérifiée</span>{/if}
              <span class="ui-hint">
                Autorisée le {formatDate(app.created_at)} · {app.last_used_at === undefined
                  ? "jamais utilisée"
                  : `dernière utilisation le ${formatDate(app.last_used_at)}`}
              </span>
            </span>
            {#if confirming !== app.application_id}
              <button
                type="button"
                class="button-ghost ui-compact"
                disabled={busy}
                aria-label={`Révoquer l'accès de ${app.name}`}
                onclick={() => (confirming = app.application_id)}
                data-testid={`authorized-app-revoke-${app.application_id}`}
              >
                Révoquer l'accès
              </button>
            {/if}
          </div>
          <ul class="rights">
            {#each app.scopes as scope (scope)}
              <li><Icon name="check" size={14} />{rightLabel(scope)}</li>
            {/each}
          </ul>
          {#if confirming === app.application_id}
            <div class="confirm" role="alertdialog" aria-labelledby={`revoke-${app.application_id}`} data-testid="authorized-app-confirm">
              <p class="ui-alert warning" id={`revoke-${app.application_id}`}>
                {app.name} perdra l'accès à votre compte aussitôt. Ce qu'elle a déjà lu reste chez elle.
              </p>
              <span class="row">
                <button type="button" class="button-danger" disabled={busy} onclick={() => void revoke(app)} data-testid="authorized-app-confirm-revoke">
                  Révoquer l'accès
                </button>
                <button type="button" class="button-quiet" disabled={busy} onclick={() => (confirming = null)}>Annuler</button>
              </span>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .list,
  .rights {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .list {
    gap: 12px;
  }
  .app,
  .confirm {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .app {
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }
  .head,
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .name {
    display: flex;
    flex: 1 1 180px;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .avatar {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    overflow: hidden;
    border-radius: 50%;
    background-color: var(--rcord-accent, var(--accent));
    color: var(--text-on-accent, #fff);
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .rights li {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-normal);
    font-size: 0.875rem;
  }
</style>
