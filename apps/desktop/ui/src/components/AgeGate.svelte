<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { get } from "svelte/store";
  import type { Id } from "../lib/api";
  import { changeSafety, emptyGatedRoom, enterRoom, leaveRoom } from "../lib/safetyActions";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { channelId: Id };

  let props: Props = $props();

  const channelId = untrack(() => props.channelId);

  let busy = $state(false);
  let error = $state<string | null>(null);

  const name = $derived($app.channels.find((entry) => entry.id === channelId)?.name ?? "");
  const known = $derived($app.safety !== null);

  onMount(() => {
    const timer = setTimeout(emptyGatedRoom);
    return () => clearTimeout(timer);
  });

  onDestroy(() => {
    if (get(app).safety?.age_confirmed !== true) {
      void enterRoom(channelId);
    }
  });

  async function confirm(): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    error = await changeSafety({ age_confirmed: true });
    busy = false;
  }

  async function back(): Promise<void> {
    if (!(await leaveRoom())) {
      error = "Aucun autre salon textuel n'est ouvert ici : choisissez un autre serveur dans la colonne de gauche.";
    }
  }
</script>

<section class="gate" aria-labelledby="age-gate-title" data-testid="age-gate">
  <div class="inner">
    <span class="mark" aria-hidden="true"><Icon name="adult" size={28} /></span>
    <h3 id="age-gate-title">Salon réservé aux adultes</h3>
    {#if known}
      <p>
        « {name} » est marqué 18+ par ce serveur : son contenu peut ne pas convenir à des mineurs. Rien n'en est
        chargé tant que vous n'avez pas répondu.
      </p>
      <p class="muted">
        rcord ne vérifie pas votre âge. Seule votre réponse est enregistrée sur votre compte, pour tous vos appareils,
        jamais une date de naissance. Vous pouvez la retirer à tout moment dans Paramètres, Confidentialité.
      </p>
      {#if error !== null}
        <p class="ui-alert danger" role="alert" data-testid="age-gate-error">{error}</p>
      {/if}
      <div class="actions">
        <button type="button" class="button-quiet" data-testid="age-gate-back" onclick={() => void back()}>Revenir</button>
        <button type="button" class="button-primary" disabled={busy} data-testid="age-gate-confirm" onclick={() => void confirm()}>
          {busy ? "Enregistrement…" : "J'ai 18 ans ou plus"}
        </button>
      </div>
    {:else}
      <p class="muted" role="status">Chargement de vos réglages…</p>
    {/if}
  </div>
</section>

<style>
  .gate {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    min-height: 0;
    padding: 24px 16px;
    overflow-y: auto;
  }
  .inner {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: min(460px, 100%);
    margin: auto;
    text-align: center;
  }
  .mark {
    display: inline-flex;
    align-self: center;
    color: var(--text-warning, var(--text-normal));
  }
  h3 {
    margin: 0;
    color: var(--text-strong, var(--text-normal));
    font-size: 1.25rem;
  }
  p {
    margin: 0;
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  .muted {
    color: var(--text-muted);
    font-size: 0.875rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    margin-top: 4px;
  }
</style>
