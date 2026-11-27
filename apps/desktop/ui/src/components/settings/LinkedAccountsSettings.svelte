<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError, request } from "../../lib/api";
  import {
    CONNECTION_NAME_MAX,
    CONNECTION_URL_MAX,
    PROVIDERS,
    httpsUrl,
    readConnection,
  } from "../../lib/profileView";
  import type { ConnectionProvider, LinkedAccount } from "../../lib/profileView";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Draft = { name: string; url: string; visible: boolean };

  let linked = $state<Partial<Record<ConnectionProvider, LinkedAccount>>>({});
  let drafts = $state<Record<ConnectionProvider, Draft>>(
    Object.fromEntries(PROVIDERS.map((provider) => [provider.id, { name: "", url: "", visible: true }])) as Record<
      ConnectionProvider,
      Draft
    >,
  );
  let errors = $state<Partial<Record<ConnectionProvider, string>>>({});
  let saved = $state<ConnectionProvider | null>(null);
  let busy = $state<ConnectionProvider | null>(null);
  let failure = $state<string | null>(null);

  function adopt(account: LinkedAccount): void {
    linked = { ...linked, [account.provider]: account };
    drafts[account.provider] = { name: account.display_name, url: account.url ?? "", visible: account.visible };
  }

  onMount(() => {
    void request<unknown[]>("GET", "/users/@me/connections")
      .then((list) => {
        for (const raw of list) {
          const account = readConnection(raw);
          if (account !== null) {
            adopt(account);
          }
        }
      })
      .catch(() => {
        failure = "Les comptes liés n'ont pas pu être chargés.";
      });
  });

  async function link(provider: ConnectionProvider): Promise<void> {
    const draft = drafts[provider];
    const name = draft.name.trim();
    const url = draft.url.trim();
    if (name === "") {
      errors = { ...errors, [provider]: "Indiquez le nom affiché du compte." };
      return;
    }
    if (url !== "" && httpsUrl(url) === null) {
      errors = { ...errors, [provider]: "L'adresse doit commencer par https:// et viser un site public." };
      return;
    }
    busy = provider;
    errors = { ...errors, [provider]: undefined };
    try {
      const raw = await request<unknown>("PUT", `/users/@me/connections/${provider}`, {
        display_name: name,
        url: url === "" ? null : url,
        visible: draft.visible,
      });
      const account = readConnection(raw);
      if (account !== null) {
        adopt(account);
        saved = provider;
      }
    } catch (error) {
      errors = {
        ...errors,
        [provider]:
          error instanceof ApiError && error.status === 400
            ? "Adresse ou nom refusé par le serveur (https:// uniquement)."
            : "Le compte n'a pas pu être enregistré.",
      };
    } finally {
      busy = null;
    }
  }

  async function unlink(provider: ConnectionProvider): Promise<void> {
    busy = provider;
    try {
      await request<void>("DELETE", `/users/@me/connections/${provider}`);
      const next = { ...linked };
      delete next[provider];
      linked = next;
      drafts[provider] = { name: "", url: "", visible: true };
      saved = null;
    } catch {
      errors = { ...errors, [provider]: "Le compte n'a pas pu être retiré." };
    } finally {
      busy = null;
    }
  }
</script>

<fieldset class="ui-section" id="settings-anchor-linked-accounts" data-testid="linked-accounts">
  <legend>Comptes liés</legend>
  <p class="ui-hint">
    Affichez vos comptes d'autres services sur votre profil complet. Le lien est facultatif et n'accepte que des
    adresses https:// ; rcord ne se connecte jamais à ces services.
  </p>
  {#if failure}
    <p class="ui-alert danger" role="alert">{failure}</p>
  {/if}
  <ul class="providers">
    {#each PROVIDERS as provider (provider.id)}
      {@const draft = drafts[provider.id]}
      <li class="provider" data-testid={`linked-${provider.id}`} data-linked={linked[provider.id] !== undefined}>
        <span class="mark" style:background-color={provider.color} aria-hidden="true">
          <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <path d={provider.glyph} />
          </svg>
        </span>
        <div class="fields">
          <strong>{provider.label}</strong>
          <div class="row">
            <input
              class="ui-field"
              type="text"
              maxlength={CONNECTION_NAME_MAX}
              placeholder="Nom affiché"
              aria-label={`Nom affiché sur ${provider.label}`}
              bind:value={draft.name}
              data-testid={`linked-${provider.id}-name`}
            />
            <input
              class="ui-field"
              type="url"
              maxlength={CONNECTION_URL_MAX}
              placeholder="https://… (facultatif)"
              aria-label={`Adresse du profil ${provider.label}`}
              bind:value={draft.url}
              data-testid={`linked-${provider.id}-url`}
            />
          </div>
          <div class="row">
            <RcordSwitch bind:checked={draft.visible} label="Afficher sur le profil" testid={`linked-${provider.id}-visible`} />
            <button
              type="button"
              class="button-primary ui-compact"
              disabled={busy !== null}
              data-testid={`linked-${provider.id}-save`}
              onclick={() => void link(provider.id)}
            >
              {linked[provider.id] === undefined ? "Lier" : "Mettre à jour"}
            </button>
            {#if linked[provider.id] !== undefined}
              <button
                type="button"
                class="button-secondary ui-compact"
                disabled={busy !== null}
                data-testid={`linked-${provider.id}-remove`}
                onclick={() => void unlink(provider.id)}
              >
                Retirer
              </button>
            {/if}
            {#if saved === provider.id}
              <span class="ui-hint" role="status">Enregistré</span>
            {/if}
          </div>
          {#if errors[provider.id]}
            <p class="ui-alert danger" role="alert" data-testid={`linked-${provider.id}-error`}>{errors[provider.id]}</p>
          {/if}
        </div>
      </li>
    {/each}
  </ul>
</fieldset>

<style>
  .providers {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .provider {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-lg);
  }
  .provider[data-linked="true"] {
    border-color: color-mix(in srgb, var(--rcord-brand) 45%, transparent);
  }
  .mark {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    border-radius: var(--rcord-radius-md);
    color: #fff;
  }
  .fields {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .row .ui-field {
    flex: 1;
    min-width: 160px;
  }
</style>
