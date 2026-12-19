<script lang="ts">
  import {
    cancelTransfer,
    openPlace,
    pausable,
    pauseTransfer,
    percentOf,
    releaseTransfer,
    resumeTransfer,
    resumeWith,
    transferStatus,
    transfers,
  } from "../lib/transfers";
  import type { Transfer } from "../lib/transfers";
  import { discardUpload } from "../lib/store";
  import Icon from "./Icon.svelte";

  let open = $state(!matchMedia("(max-width: 767px)").matches);
  let picker = $state<HTMLInputElement>();
  let resumeFor = $state<number | null>(null);
  let notice = $state<string | null>(null);

  const listed = $derived($transfers.filter((entry) => !entry.claimed));
  const running = $derived(listed.filter((entry) => entry.state !== "done" && entry.state !== "failed"));
  const overall = $derived.by(() => {
    const size = running.reduce((sum, entry) => sum + entry.size, 0);
    const sent = running.reduce((sum, entry) => sum + entry.sent, 0);
    return size === 0 ? 100 : Math.floor((sent / size) * 100);
  });
  const summary = $derived.by(() => {
    if (running.length > 0) {
      return `${running.length} transfert${running.length > 1 ? "s" : ""} en cours`;
    }
    const failed = listed.filter((entry) => entry.state === "failed").length;
    const ready = listed.length - failed;
    return [ready > 0 ? `${ready} prêt${ready > 1 ? "s" : ""} à envoyer` : "", failed > 0 ? `${failed} en échec` : ""]
      .filter((part) => part !== "")
      .join(" · ");
  });

  function chooseAgain(key: number): void {
    resumeFor = key;
    notice = null;
    picker?.click();
  }

  async function picked(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    const key = resumeFor;
    resumeFor = null;
    if (file !== null && key !== null) {
      notice = await resumeWith(key, file);
    }
  }

  function forget(entry: Transfer): void {
    if (entry.state === "done" && !entry.claimed && entry.attachment !== null) {
      discardUpload(entry.attachment.id);
    }
    if (entry.state === "done" || entry.state === "failed") {
      releaseTransfer(entry.key);
    } else {
      cancelTransfer(entry.key);
    }
  }
</script>

<section class="transfers" aria-labelledby="transfers-title" data-testid="transfers-panel">
  <header>
    <button
      type="button"
      class="toggle"
      aria-expanded={open}
      aria-controls="transfers-list"
      data-testid="transfers-toggle"
      onclick={() => (open = !open)}
    >
      <Icon name="upload" size={16} />
      <span class="title" id="transfers-title">Transferts</span>
      <span class="summary"><span aria-live="polite">{summary}</span>{running.length > 0 ? ` · ${overall} %` : ""}</span>
      <Icon name={open ? "chevron-down" : "chevron-up"} size={14} />
    </button>
  </header>
  {#if open}
    {#if notice !== null}
      <p class="notice" role="alert">{notice}</p>
    {/if}
    <ul class="list" id="transfers-list" aria-label="Fichiers en cours de transfert">
      {#each listed as entry (entry.key)}
        <li class="item" class:failed={entry.state === "failed"} data-testid="transfer-item" data-state={entry.state}>
          <span class="text">
            <span class="name">{entry.name}</span>
            <span class="place">{entry.sealed ? "Chiffré · " : ""}{entry.place}</span>
            <span class="status" data-testid="transfer-status">{transferStatus(entry)}</span>
            {#if entry.state !== "done" && entry.state !== "failed"}
              <progress
                max="100"
                value={entry.state === "hashing" ? Math.floor(entry.hashed * 100) : percentOf(entry)}
                aria-label={`Progression de ${entry.name}`}
              ></progress>
            {/if}
          </span>
          <span class="actions">
            {#if pausable(entry)}
              <button
                type="button"
                class="icon-button"
                title="Mettre en pause"
                aria-label={`Mettre en pause ${entry.name}`}
                data-testid="transfer-pause"
                onclick={() => pauseTransfer(entry.key)}
              >
                <Icon name="pause" size={14} />
              </button>
            {:else if entry.state === "paused"}
              <button
                type="button"
                class="icon-button"
                title="Reprendre"
                aria-label={`Reprendre ${entry.name}`}
                data-testid="transfer-resume"
                onclick={() => resumeTransfer(entry.key)}
              >
                <Icon name="play" size={14} />
              </button>
            {:else if entry.state === "interrupted"}
              <button
                type="button"
                class="icon-button"
                title="Choisir de nouveau le fichier"
                aria-label={`Choisir de nouveau le fichier ${entry.name}`}
                data-testid="transfer-choose"
                onclick={() => chooseAgain(entry.key)}
              >
                <Icon name="folder" size={14} />
              </button>
            {/if}
            <button
              type="button"
              class="icon-button"
              title="Ouvrir la conversation"
              aria-label={`Ouvrir ${entry.place}`}
              data-testid="transfer-open"
              onclick={() => void openPlace(entry.key)}
            >
              <Icon name="external" size={14} />
            </button>
            <button
              type="button"
              class="icon-button"
              title={entry.state === "done" || entry.state === "failed" ? "Retirer de la liste" : "Annuler le transfert"}
              aria-label={entry.state === "done" || entry.state === "failed" ? `Retirer ${entry.name} de la liste` : `Annuler le transfert de ${entry.name}`}
              data-testid="transfer-cancel"
              onclick={() => forget(entry)}
            >
              <Icon name="close" size={14} />
            </button>
          </span>
        </li>
      {/each}
    </ul>
  {/if}
  <input bind:this={picker} type="file" class="picker" tabindex="-1" aria-hidden="true" onchange={picked} />
</section>

<style>
  .transfers {
    position: fixed;
    top: 56px;
    right: 16px;
    z-index: var(--z-toast);
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    width: min(360px, calc(100vw - 32px));
    max-height: min(420px, calc(100dvh - 160px));
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-floating);
    color: var(--text-normal);
    box-shadow: var(--shadow-lg);
  }
  header {
    display: flex;
  }
  .toggle {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
    min-height: 40px;
    padding: 8px 12px;
    border: 0;
    border-radius: var(--radius-lg);
    background: none;
    color: var(--text-strong);
    font: inherit;
    font-size: 0.8125rem;
    text-align: left;
    cursor: pointer;
  }
  .toggle:hover {
    background-color: var(--bg-hover);
  }
  .toggle:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
  }
  .title {
    font-weight: 700;
  }
  .summary {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .notice {
    margin: 0 12px 8px;
    color: var(--text-danger);
    font-size: 0.75rem;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0 8px 8px;
    overflow-y: auto;
    list-style: none;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px;
    border-top: 1px solid var(--border-subtle);
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.8125rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .place,
  .status {
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.6875rem;
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .item.failed .status {
    color: var(--text-danger);
  }
  progress {
    width: 100%;
    height: 4px;
    accent-color: var(--brand);
  }
  .actions {
    display: flex;
    flex: none;
    gap: 2px;
  }
  .actions .icon-button {
    width: 1.75rem;
    height: 1.75rem;
    border-radius: var(--radius-md);
  }
  .picker {
    display: none;
  }
  @media (max-width: 767px) {
    .transfers {
      top: auto;
      right: 8px;
      bottom: 84px;
      left: 8px;
      width: auto;
      max-height: 50dvh;
    }
    .actions .icon-button {
      width: 44px;
      height: 44px;
    }
    .toggle {
      min-height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .toggle {
      transition: none;
    }
  }
</style>
