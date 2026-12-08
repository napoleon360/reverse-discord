<script lang="ts">
  import { onDestroy } from "svelte";
  import { metadataLine, providerInfo, readPublicConnections, riotIdParts } from "../lib/connections";
  import type { PublicConnection } from "../lib/connections";
  import ConnectionMark from "./ConnectionMark.svelte";
  import Icon from "./Icon.svelte";

  type Props = {
    raw: unknown[];
    self?: boolean;
    onadd?: () => void;
    testid?: string;
  };

  let { raw, self = false, onadd, testid = "profile-connections" }: Props = $props();

  const connections = $derived(readPublicConnections(raw));
  const COPIED_MS = 2000;

  let copied = $state<string | null>(null);
  let copyFailed = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;

  onDestroy(() => {
    if (copyTimer !== null) {
      clearTimeout(copyTimer);
    }
  });

  async function copyRiotId(connection: PublicConnection): Promise<void> {
    if (copyTimer !== null) {
      clearTimeout(copyTimer);
    }
    try {
      await navigator.clipboard.writeText(connection.name);
      copied = connection.id;
      copyFailed = false;
    } catch {
      copied = null;
      copyFailed = true;
    }
    copyTimer = setTimeout(() => {
      copied = null;
      copyFailed = false;
      copyTimer = null;
    }, COPIED_MS);
  }
</script>

{#if connections.length > 0 || (self && onadd !== undefined)}
  <section class="connections" data-testid={testid} aria-labelledby={`${testid}-title`}>
    <h3 id={`${testid}-title`}>Connexions</h3>
    {#if connections.length > 0}
      <ul class="list">
        {#each connections as connection (connection.id)}
          {@const info = providerInfo(connection.provider)}
          {@const line = metadataLine(connection.provider, connection.metadata)}
          {@const riot = connection.provider === "riot" ? riotIdParts(connection.name) : null}
          <li class="item" data-testid="profile-connection" data-provider={connection.provider}>
            <ConnectionMark provider={connection.provider} size={16} />
            <span class="text">
              {#if connection.profile_url}
                <a
                  class="name"
                  href={connection.profile_url}
                  target="_blank"
                  rel="noopener noreferrer"
                  aria-label={`${connection.name}, compte ${info.label} vérifié (nouvel onglet)`}
                  data-testid="profile-connection-link"
                >
                  <span class="label">{connection.name}</span>
                  <span class="badge" title="Compte vérifié"><Icon name="verified" size={14} /></span>
                  <span class="arrow" aria-hidden="true"><Icon name="external" size={14} /></span>
                </a>
              {:else}
                <span class="name">
                  {#if riot}
                    <span class="label" data-testid="profile-connection-name">{riot.game}<span class="tag">#{riot.tag}</span></span>
                  {:else}
                    <span class="label" data-testid="profile-connection-name">{connection.name}</span>
                  {/if}
                  <span class="badge" title="Compte vérifié"><Icon name="verified" size={14} /></span>
                </span>
              {/if}
              {#if line}
                <span class="meta" data-testid="profile-connection-meta">{line}</span>
              {:else if riot}
                <span class="meta">{info.label}</span>
              {/if}
            </span>
            {#if riot}
              <button
                type="button"
                class="copy"
                aria-label={`Copier le Riot ID ${connection.name}`}
                title="Copier le Riot ID"
                data-testid="profile-connection-copy"
                onclick={() => void copyRiotId(connection)}
              >
                <Icon name={copied === connection.id ? "check" : "copy"} size={14} />
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
    <span class="sr-only" aria-live="polite" data-testid="profile-connection-copied">
      {copied !== null ? "Riot ID copié dans le presse-papiers." : copyFailed ? "Copie impossible : sélectionnez le Riot ID à la main." : ""}
    </span>
    {#if self && onadd !== undefined}
      <button type="button" class="add" data-testid="profile-add-connection" onclick={onadd}>
        <span aria-hidden="true">+</span> Ajouter une connexion
      </button>
    {/if}
  </section>
{/if}

<style>
  .connections {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  h3 {
    margin: 0;
    color: var(--rcord-text-strong, var(--text-normal));
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .name {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    color: var(--rcord-text-strong, var(--text-normal));
    font-size: 0.875rem;
    font-weight: 600;
    text-decoration: none;
  }
  a.name:hover .label,
  a.name:focus-visible .label {
    text-decoration: underline;
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    color: var(--text-muted);
    font-weight: 500;
  }
  .copy {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--rcord-radius-sm, 6px);
    background: none;
    color: var(--text-muted);
    cursor: pointer;
    transition:
      background-color var(--rcord-transition),
      color var(--rcord-transition);
  }
  .copy:hover,
  .copy:focus-visible {
    background-color: var(--rcord-bg-hover);
    color: var(--rcord-text-strong, var(--text-normal));
  }
  .badge {
    display: inline-flex;
    flex: none;
    color: var(--rcord-brand, #5865f2);
  }
  .arrow {
    flex: none;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .meta {
    color: var(--text-muted);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .add {
    align-self: flex-start;
    padding: 4px 0;
    border: 0;
    background: none;
    color: var(--text-link, var(--rcord-brand, #5865f2));
    font: inherit;
    font-size: 0.8125rem;
    font-weight: 600;
    cursor: pointer;
  }
  .add:hover,
  .add:focus-visible {
    text-decoration: underline;
  }
  @media (max-width: 767px) {
    .add,
    .name {
      min-height: 44px;
    }
    .copy {
      width: 44px;
      height: 44px;
    }
  }
</style>
