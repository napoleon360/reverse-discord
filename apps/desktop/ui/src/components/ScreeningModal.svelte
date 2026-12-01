<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { acceptScreening, loadScreening } from "../lib/channelTools";
  import { onboardingPanel } from "../lib/panels";
  import type { Screening } from "../lib/channelTools";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { guildId: Id; onclose: () => void };

  let { guildId, onclose }: Props = $props();

  let screening = $state<Screening | null>(null);
  let failure = $state<string | null>(null);
  let agreed = $state(false);
  let busy = $state(false);

  const guild = $derived($app.guilds.find((entry) => entry.id === guildId) ?? null);

  onMount(() => {
    void loadScreening(guildId).then((loaded) => {
      if (loaded.ok) {
        screening = loaded.value;
      } else {
        failure = loaded.error;
      }
    });
  });

  async function accept(): Promise<void> {
    if (!agreed || busy) {
      return;
    }
    busy = true;
    const accepted = await acceptScreening(guildId);
    busy = false;
    if (accepted.ok) {
      onboardingPanel.set({ guildId, mode: "welcome" });
      onclose();
    } else {
      failure = accepted.error;
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer le règlement" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="screening-title"
    data-testid="screening-dialog"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="shield-check" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="screening-title">Règlement de {guild?.name ?? "ce serveur"}</h2>
        <p class="ui-dialog-subtitle">À lire avant de participer</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body">
      {#if screening === null && failure === null}
        <p class="ui-hint">Chargement du règlement…</p>
      {:else if screening !== null}
        {#if screening.description}
          <p class="description">{screening.description}</p>
        {/if}
        <ol class="rules">
          {#each screening.rules as rule, index (index)}
            <li data-testid="screening-rule">
              <span class="number" aria-hidden="true">{index + 1}</span>
              <span>{rule}</span>
            </li>
          {/each}
        </ol>
        <label class="agree">
          <input type="checkbox" bind:checked={agreed} data-testid="screening-agree" />
          <span>J'ai lu et j'accepte les règles</span>
        </label>
      {/if}
      {#if failure}
        <p class="ui-alert danger" role="alert">{failure}</p>
      {/if}
    </div>
    <footer class="ui-dialog-foot">
      <button type="button" class="button-quiet" onclick={onclose}>Plus tard</button>
      <button
        type="button"
        class="button-primary"
        disabled={!agreed || busy || screening === null}
        data-testid="screening-accept"
        onclick={() => void accept()}
      >
        J'ai lu et j'accepte les règles
      </button>
    </footer>
  </div>
</div>

<style>
  .panel {
    width: min(520px, 100%);
  }
  .description {
    margin: 0 0 12px;
    color: var(--text-normal);
    line-height: 1.5;
  }
  .rules {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0 0 14px;
    padding: 0;
    list-style: none;
  }
  .rules li {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-normal);
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  .number {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.5rem;
    height: 1.5rem;
    border-radius: 50%;
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .agree {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-strong);
    font-weight: 600;
    cursor: pointer;
  }
</style>
