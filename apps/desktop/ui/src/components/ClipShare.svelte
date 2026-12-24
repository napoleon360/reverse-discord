<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { AskedPermit, Permit } from "../lib/clips/render";
  import { clipTargets, shareClip } from "../lib/clips/share";
  import type { ClipFile, ClipTarget } from "../lib/clips/share";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = {
    prepare: () => Promise<{ file: ClipFile; permit: Permit; ask: AskedPermit }>;
    refusal: string | null;
    busy: boolean;
    onback: () => void;
  };

  type Stage = "choosing" | "preparing" | "sending" | "sent";

  let { prepare, refusal, busy = $bindable(), onback }: Props = $props();

  let targets = $state<ClipTarget[] | null>(null);
  let query = $state("");
  let chosen = $state<string | null>(null);
  let stage = $state<Stage>("choosing");
  let progress = $state(0);
  let failure = $state<string | null>(null);
  let sentTo = $state<string | null>(null);
  let cancelled = false;
  let abort: (() => void) | null = null;

  const keyOf = (target: ClipTarget): string => `${target.kind}:${target.id}`;
  const shown = $derived.by(() => {
    const needle = query.trim().toLowerCase();
    return (targets ?? []).filter((target) => needle === "" || `${target.name} ${target.place ?? ""}`.toLowerCase().includes(needle));
  });
  const picked = $derived((targets ?? []).find((target) => keyOf(target) === chosen) ?? null);
  const online = $derived($app.gatewayStatus === "online");
  const working = $derived(stage === "preparing" || stage === "sending");

  $effect(() => {
    busy = working;
  });

  onMount(load);

  onDestroy(cancel);

  function load(): void {
    failure = null;
    targets = null;
    clipTargets().then(
      (found) => {
        targets = found;
      },
      () => {
        targets = [];
        failure = "Les destinations n'ont pas pu être chargées.";
      },
    );
  }

  function cancel(): void {
    cancelled = true;
    abort?.();
  }

  async function send(): Promise<void> {
    if (picked === null || working) {
      return;
    }
    const target = picked;
    cancelled = false;
    failure = null;
    progress = 0;
    stage = "preparing";
    try {
      const { file, permit, ask } = await prepare();
      if (cancelled) {
        throw new Error("Envoi annulé.");
      }
      stage = "sending";
      const running = shareClip(file, target, permit, ask, (fraction) => (progress = fraction));
      abort = running.abort;
      await running.done;
      sentTo = target.name;
      stage = "sent";
    } catch (caught) {
      stage = "choosing";
      failure = caught instanceof Error && caught.message !== "" ? caught.message : "Le clip n'a pas pu être envoyé.";
    } finally {
      abort = null;
    }
  }
</script>

<div class="share" data-testid="clip-share">
  {#if stage === "sent"}
    <p class="ui-alert success" role="status" data-testid="clip-shared">Clip envoyé dans {sentTo}.</p>
    <button type="button" class="button-secondary" onclick={onback}>Revenir au clip</button>
  {:else}
    <label class="ui-form-label" for="clip-target-search">Où envoyer ce clip ?</label>
    <input
      id="clip-target-search"
      class="ui-field"
      type="search"
      placeholder="Rechercher un salon, un serveur ou une personne"
      data-testid="clip-target-search"
      disabled={working}
      bind:value={query}
    />
    {#if targets === null}
      <p class="ui-hint" role="status">Chargement des destinations…</p>
    {:else if shown.length === 0}
      <p class="ui-empty">Aucune destination où vous pouvez joindre un fichier.</p>
    {:else}
      <ul class="targets" role="listbox" aria-label="Destinations">
        {#each shown as target (keyOf(target))}
          <li role="presentation">
            <button
              type="button"
              role="option"
              class="target"
              class:active={chosen === keyOf(target)}
              aria-selected={chosen === keyOf(target)}
              data-testid="clip-target"
              data-kind={target.kind}
              data-target={target.id}
              disabled={working}
              onclick={() => (chosen = keyOf(target))}
            >
              <Icon name={target.kind === "secret" ? "lock" : target.kind === "dm" ? "at" : "hash"} size={16} />
              <span class="name">{target.name.replace(/^#/, "")}</span>
              {#if target.place !== null}
                <span class="place">{target.place}</span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if working}
      <div class="sending" role="status">
        <span>{stage === "preparing" ? "Préparation du clip sur cet appareil…" : `Envoi… ${Math.round(progress * 100)} %`}</span>
        <progress max="100" value={stage === "preparing" ? undefined : Math.round(progress * 100)} aria-label="Avancement de l'envoi"></progress>
      </div>
    {/if}
    {#if failure !== null}
      <p class="ui-alert danger" role="alert" data-testid="clip-share-error">{failure}</p>
    {:else if refusal !== null}
      <p class="ui-alert warning" role="status">{refusal}</p>
    {:else if !online}
      <p class="ui-alert warning" role="status">Vous êtes hors ligne : vous pourrez envoyer ce clip quand la connexion sera revenue.</p>
    {/if}
    <div class="actions">
      {#if working}
        <button type="button" class="button-quiet" data-testid="clip-share-cancel" onclick={cancel}>Annuler l'envoi</button>
      {:else}
        <button type="button" class="button-quiet" data-testid="clip-share-back" onclick={onback}>Retour</button>
      {/if}
      <button
        type="button"
        class="button-primary"
        data-testid="clip-share-send"
        disabled={picked === null || working || refusal !== null || !online}
        onclick={() => void send()}
      >
        <Icon name="send" size={16} />
        <span>Envoyer le clip</span>
      </button>
    </div>
  {/if}
</div>

<style>
  .share {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .targets {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 240px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .target {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-width: 0;
    padding: 8px 10px;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background: none;
    color: var(--rcord-text-normal);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .target:hover:not(:disabled) {
    background-color: var(--rcord-bg-hover);
  }
  .target.active {
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .place {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 55%;
    overflow: hidden;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sending {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  progress {
    width: 100%;
    height: 6px;
    accent-color: var(--rcord-brand);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
