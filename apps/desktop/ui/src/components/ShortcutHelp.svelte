<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import { keyLabel } from "../lib/pushToTalk";
  import { app } from "../lib/store";

  type Props = { onclose: () => void };

  type Shortcut = { keys: string[]; action: string };

  let { onclose }: Props = $props();

  const pushToTalk = $derived(keyLabel($app.settings.ui.ptt_key));

  const groups = $derived<ReadonlyArray<{ title: string; items: Shortcut[] }>>([
    {
      title: "Partout",
      items: [
        { keys: ["Ctrl", "K"], action: "Ouvrir la palette : aller à un salon, un serveur ou un message privé" },
        { keys: ["?"], action: "Afficher cette aide (hors d'un champ de saisie)" },
        { keys: ["Ctrl", "/"], action: "Afficher cette aide, même depuis un champ de saisie" },
        { keys: ["Échap"], action: "Fermer la fenêtre ouverte ; sinon marquer le salon ou la conversation comme lu" },
        { keys: ["Tab"], action: "Passer à l'élément suivant (Maj+Tab : au précédent)" },
      ],
    },
    {
      title: "Composeur de messages",
      items: [
        { keys: ["Entrée"], action: "Envoyer le message" },
        { keys: ["Maj", "Entrée"], action: "Aller à la ligne" },
        { keys: ["Flèche haut"], action: "Composeur vide : modifier votre dernier message du salon" },
        { keys: ["@"], action: "Mentionner un membre ou un rôle (Flèches puis Entrée ou Tab pour choisir)" },
        { keys: ["#"], action: "Citer un salon" },
      ],
    },
    {
      title: "Modification d'un message",
      items: [
        { keys: ["Entrée"], action: "Enregistrer la modification" },
        { keys: ["Échap"], action: "Annuler la modification" },
      ],
    },
    {
      title: "Palette de navigation",
      items: [
        { keys: ["Flèche haut", "Flèche bas"], action: "Choisir une destination" },
        { keys: ["Entrée"], action: "Y aller" },
        { keys: ["Échap"], action: "Fermer la palette" },
      ],
    },
    {
      title: "Salon vocal",
      items: [
        {
          keys: [pushToTalk],
          action: $app.settings.ui.ptt_enabled
            ? "Maintenir pour parler (mode « Appuyer pour parler »)"
            : "Maintenir pour parler, une fois le mode « Appuyer pour parler » choisi dans Mon compte, onglet Voix",
        },
      ],
    },
  ]);

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="overlay">
  <button type="button" class="backdrop" aria-label="Fermer l'aide des raccourcis" onclick={onclose}
  ></button>
  <div
    class="panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="shortcut-help-title"
    data-testid="shortcut-help"
    use:focusTrap
  >
    <header>
      <h2 id="shortcut-help-title">Raccourcis clavier</h2>
      <button type="button" class="ghost" onclick={onclose}>Fermer</button>
    </header>
    <div class="body">
      {#each groups as group (group.title)}
        <section>
          <h3>{group.title}</h3>
          <dl>
            {#each group.items as item (item.action)}
              <div class="row" data-testid="shortcut-row">
                <dt>
                  {#each item.keys as key, index (index)}
                    {#if index > 0}<span class="plus">+</span>{/if}<kbd>{key}</kbd>
                  {/each}
                </dt>
                <dd>{item.action}</dd>
              </div>
            {/each}
          </dl>
        </section>
      {/each}
    </div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: var(--overlay);
    cursor: default;
  }
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(620px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    border-radius: 10px;
    background: var(--bg-primary);
    box-shadow: 0 16px 48px var(--shadow-high);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 18px;
    border-bottom: 1px solid var(--border-subtle);
  }
  h2 {
    margin: 0;
    font-size: 1.0625rem;
  }
  .ghost {
    flex: none;
    padding: 8px 14px;
    border: 0;
    border-radius: 6px;
    background: var(--button-secondary-bg);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 16px;
    overflow-y: auto;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  h3 {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-transform: uppercase;
  }
  dl {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(130px, auto) 1fr;
    gap: 12px;
    align-items: baseline;
  }
  dt {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px;
  }
  dd {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
  }
  kbd {
    padding: 2px 6px;
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    background: var(--bg-secondary);
    color: var(--text-strong);
    font-family: inherit;
    font-size: 0.8125rem;
  }
  .plus {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  @media (max-width: 767px) {
    .row {
      grid-template-columns: 1fr;
      gap: 2px;
    }
  }
</style>
