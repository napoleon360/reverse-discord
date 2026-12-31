<script lang="ts">
  import { onMount } from "svelte";
  import type { PersonalApplication } from "../../lib/appTypes";
  import { motion } from "../../lib/avatarMotion";
  import { avatarPicture, formatDate, initials } from "../../lib/format";
  import { onDispatch } from "../../lib/panels";
  import { PERSONAL_APPS_MAX, USER_APPLICATIONS_UPDATE, personalApps, removeForMe } from "../../lib/personalApps";
  import Icon from "../Icon.svelte";

  let apps = $state<PersonalApplication[] | null>(null);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let confirming = $state<string | null>(null);
  let busy = $state(false);
  let turn = 0;

  async function load(): Promise<void> {
    const mine = ++turn;
    const read = await personalApps();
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

  async function remove(app: PersonalApplication): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    notice = null;
    const mine = ++turn;
    const left = await removeForMe(app.application_id);
    busy = false;
    confirming = null;
    if (!left.ok) {
      failure = left.error;
      return;
    }
    failure = null;
    notice = `${app.name} n'est plus installée pour vous.`;
    if (mine === turn) {
      apps = left.value;
    }
  }

  onMount(() => {
    void load();
    return onDispatch((event) => {
      if (event === USER_APPLICATIONS_UPDATE || event === "RESUMED" || event === "READY") {
        void load();
      }
    });
  });
</script>

<section class="ui-section" id="settings-anchor-personal-apps" data-testid="personal-apps">
  <h3 class="ui-section-title">Applications personnelles</h3>
  <p class="ui-hint">
    Installées pour vous seul : leurs commandes vous suivent partout, sauf dans les conversations secrètes. Une application ne
    voit que la commande que vous lui envoyez.
  </p>
  {#if notice !== null}
    <p class="ui-alert success" role="status" data-testid="personal-apps-notice">{notice}</p>
  {/if}
  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="personal-apps-error">{failure}</p>
    <button type="button" class="button-ghost ui-compact" onclick={() => void load()}>Réessayer</button>
  {/if}
  {#if apps === null}
    {#if failure === null}
      <p class="ui-hint" role="status">Chargement…</p>
    {/if}
  {:else if apps.length === 0}
    <p class="ui-empty" data-testid="personal-apps-empty">
      Aucune application installée pour vous. Vous en trouverez dans Découvrir, onglet Applications.
    </p>
  {:else}
    <ul class="list">
      {#each apps as app (app.application_id)}
        {@const icon = avatarPicture(app.icon_url ?? null, { motion: $motion, always: false })}
        <li class="app" data-testid={`personal-app-${app.application_id}`}>
          <div class="head">
            <span class="avatar" aria-hidden="true">
              {#if icon !== null}<img src={icon} alt="" />{:else}{initials(app.name)}{/if}
            </span>
            <span class="name">
              <strong>{app.name}</strong>
              {#if app.verified}<span class="ui-badge success"><Icon name="verified" size={12} />Vérifiée</span>{/if}
              <span class="ui-hint">
                Installée le {formatDate(app.installed_at)} · {app.command_count} commande{app.command_count > 1 ? "s" : ""}
              </span>
            </span>
            {#if confirming !== app.application_id}
              <button
                type="button"
                class="button-ghost ui-compact"
                disabled={busy}
                aria-label={`Désinstaller ${app.name}`}
                onclick={() => (confirming = app.application_id)}
                data-testid={`personal-app-remove-${app.application_id}`}
              >
                Désinstaller
              </button>
            {/if}
          </div>
          {#if confirming === app.application_id}
            <div class="confirm" role="alertdialog" aria-labelledby={`remove-${app.application_id}`} data-testid="personal-app-confirm">
              <p class="ui-alert warning" id={`remove-${app.application_id}`}>
                Ses commandes disparaissent de tous vos appareils et une réponse en attente n'arrivera plus. Ce qu'elle a déjà reçu
                reste chez elle.
              </p>
              <span class="row">
                <button type="button" class="button-danger" disabled={busy} onclick={() => void remove(app)} data-testid="personal-app-confirm-remove">
                  Désinstaller
                </button>
                <button type="button" class="button-quiet" disabled={busy} onclick={() => (confirming = null)}>Annuler</button>
              </span>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
    <p class="ui-hint">{apps.length} sur {PERSONAL_APPS_MAX}</p>
  {/if}
</section>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 0;
    padding: 0;
    list-style: none;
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
</style>
