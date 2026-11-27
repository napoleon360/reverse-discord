<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { followChannel, followTargets } from "../lib/channelTools";
  import { followGroups } from "../lib/channelTexts";
  import type { FollowOption } from "../lib/channelTexts";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { channelId: Id; onclose: () => void };

  let { channelId, onclose }: Props = $props();

  let options = $state<FollowOption[] | null>(null);
  let chosen = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let done = $state<string | null>(null);
  let busy = $state(false);

  const source = $derived($app.channels.find((entry) => entry.id === channelId) ?? null);
  const grouped = $derived(followGroups(options ?? []));

  onMount(() => {
    void followTargets(channelId).then((loaded) => {
      if (loaded.ok) {
        options = loaded.value;
      } else {
        failure = loaded.error;
        options = [];
      }
    });
  });

  async function follow(): Promise<void> {
    const target = options?.find((option) => option.channel_id === chosen);
    if (target === undefined || busy) {
      return;
    }
    busy = true;
    const created = await followChannel(channelId, target.channel_id);
    busy = false;
    if (created.ok) {
      failure = null;
      done = `Les annonces de #${created.value.source_channel_name} seront relayées dans #${target.channel_name} (${target.guild_name}).`;
      options = (options ?? []).map((option) =>
        option.channel_id === target.channel_id ? { ...option, followed: true } : option,
      );
    } else {
      failure = created.error;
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
  <button type="button" class="ui-backdrop" aria-label="Fermer" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="follow-title"
    data-testid="follow-dialog"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="megaphone" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="follow-title">Suivre #{source?.name ?? "annonces"}</h2>
        <p class="ui-dialog-subtitle">Les messages publiés seront relayés dans le salon choisi</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body">
      {#if options === null}
        <p class="ui-hint">Recherche des salons où vous gérez les webhooks…</p>
      {:else if options.length === 0}
        <p class="ui-hint">Aucun salon disponible : il faut la permission « Gérer les webhooks » sur un serveur.</p>
      {:else}
        {#each grouped as group (group.guildId)}
          <fieldset class="group">
            <legend>{group.guildName}</legend>
            {#each group.options as option (option.channel_id)}
              <label class="target" class:followed={option.followed}>
                <input
                  type="radio"
                  name="follow-target"
                  value={option.channel_id}
                  bind:group={chosen}
                  disabled={option.followed}
                  data-testid="follow-target"
                />
                <Icon name="hash" size={16} />
                <span class="name">{option.channel_name}</span>
                {#if option.followed}
                  <span class="ui-badge">Déjà suivi</span>
                {/if}
              </label>
            {/each}
          </fieldset>
        {/each}
      {/if}
      {#if done}
        <p class="ui-alert success" role="status" data-testid="follow-done">{done}</p>
      {/if}
      {#if failure}
        <p class="ui-alert danger" role="alert">{failure}</p>
      {/if}
    </div>
    <footer class="ui-dialog-foot">
      <button type="button" class="button-quiet" onclick={onclose}>Fermer</button>
      <button
        type="button"
        class="button-primary"
        disabled={chosen === null || busy}
        data-testid="follow-confirm"
        onclick={() => void follow()}
      >
        Suivre
      </button>
    </footer>
  </div>
</div>

<style>
  .panel {
    width: min(480px, 100%);
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0 0 12px;
    padding: 0;
    border: 0;
  }
  legend {
    margin-bottom: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.02em;
  }
  .target {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-radius: var(--radius-md);
    color: var(--text-normal);
    cursor: pointer;
  }
  .target:hover {
    background-color: var(--bg-hover);
  }
  .target.followed {
    cursor: default;
    opacity: 0.7;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
