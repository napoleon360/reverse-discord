<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { callSealed, sealChosen } from "../lib/callSeal";
  import { app, dmTitle } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { roomId: Id; settle: (entering: boolean) => void };

  let { roomId, settle }: Props = $props();

  let stay = $state<HTMLButtonElement | null>(null);

  const channel = $derived($app.channels.find((entry) => entry.id === roomId) ?? null);
  const dm = $derived($app.dms.find((entry) => entry.id === roomId) ?? null);
  const place = $derived(channel !== null ? channel.name : dm !== null ? dmTitle($app, dm) : "Ce vocal");
  const talk = $derived(channel === null && dm !== null);
  const begun = $derived(sealChosen($app, roomId));

  $effect(() => {
    if ($app.user === null || callSealed($app, roomId)) {
      settle(false);
    }
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      settle(false);
    }
  }
</script>

<svelte:window onkeydowncapture={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Ne pas entrer" tabindex="-1" onclick={() => settle(false)}></button>
  <div
    class="ui-dialog panel"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="unsealed-title"
    aria-describedby="unsealed-body"
    data-testid="unsealed-dialog"
    use:focusTrap={{ initial: () => stay }}
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark warning" aria-hidden="true"><Icon name="alert" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="unsealed-title">Cet appel n'est {begun ? "pas" : "plus"} annoncé chiffré</h2>
        <p class="ui-dialog-subtitle">{place}</p>
      </div>
    </header>
    <div class="ui-dialog-body fields" id="unsealed-body">
      {#if begun}
        <p>
          Les appels {talk ? "de cette conversation" : "de ce salon"} sont réglés sur « Chiffré (expérimental) », mais le serveur
          annonce l'appel en cours non chiffré. Un appel garde l'état qu'il avait à son début : le réglage a pu changer depuis.
        </p>
        <p>
          Un serveur modifié peut aussi l'annoncer ainsi pour entendre l'appel. Pour le savoir, demandez à une personne déjà dans
          l'appel, ailleurs que dans rcord.
        </p>
      {:else}
        <p>
          Cet appareil a déjà vu {talk ? "les appels de cette conversation chiffrés" : "les appels de ce salon chiffrés"}. Le
          serveur les annonce maintenant non chiffrés.
        </p>
        <p>
          {talk
            ? "Une personne de la conversation a pu changer ce choix."
            : "Une personne qui gère le salon a pu changer ce réglage."}
          Un serveur modifié peut aussi l'annoncer ainsi pour entendre l'appel. Pour le savoir, demandez à {talk
            ? "votre correspondant"
            : "la personne qui gère le salon"}, ailleurs que dans rcord.
        </p>
      {/if}
      <p class="ui-alert warning">
        <Icon name="alert" size={16} />
        <span>Si vous entrez, le serveur peut entendre votre voix et voir votre écran ou votre caméra.</span>
      </p>
      <p class="ui-hint">
        Rien n'est envoyé tant que vous n'avez pas choisi. {begun
          ? `${talk ? "Le choix de la conversation" : "Le réglage du salon"} vaut pour le prochain appel.`
          : "Si vous entrez, cet appareil ne posera plus la question ici, sauf si les appels redeviennent chiffrés."}
      </p>
    </div>
    <footer class="ui-dialog-foot">
      <button type="button" class="button-quiet" onclick={() => settle(true)} data-testid="unsealed-enter">
        Entrer sans chiffrement
      </button>
      <button type="button" class="button-primary" bind:this={stay} onclick={() => settle(false)} data-testid="unsealed-stay">
        Ne pas entrer
      </button>
    </footer>
  </div>
</div>

<style>
  .panel {
    width: min(480px, 100%);
  }
  .fields {
    gap: 12px;
  }
  .fields p {
    margin: 0;
    line-height: 1.5;
  }
</style>
