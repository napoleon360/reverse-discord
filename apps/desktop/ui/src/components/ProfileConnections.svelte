<script lang="ts">
  import { metadataLine, providerInfo, readPublicConnections } from "../lib/connections";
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
</script>

{#if connections.length > 0 || (self && onadd !== undefined)}
  <section class="connections" data-testid={testid} aria-labelledby={`${testid}-title`}>
    <h3 id={`${testid}-title`}>Connexions</h3>
    {#if connections.length > 0}
      <ul class="list">
        {#each connections as connection (connection.id)}
          {@const info = providerInfo(connection.provider)}
          {@const line = metadataLine(connection.provider, connection.metadata)}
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
                  <span class="arrow" aria-hidden="true">↗</span>
                </a>
              {:else}
                <span class="name">
                  <span class="label">{connection.name}</span>
                  <span class="badge" title="Compte vérifié"><Icon name="verified" size={14} /></span>
                </span>
              {/if}
              {#if line}
                <span class="meta" data-testid="profile-connection-meta">{line}</span>
              {/if}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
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
  }
</style>
