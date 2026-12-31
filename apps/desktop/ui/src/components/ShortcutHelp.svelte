<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import { keybinds } from "../lib/keybinds";
  import { comboLabel } from "../lib/keyCombos";
  import { shownKeys } from "../lib/modKeys";
  import { keyLabel } from "../lib/pushToTalk";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { onclose?: () => void; embedded?: boolean };

  type Shortcut = { keys: string[]; action: string };

  let { onclose, embedded = false }: Props = $props();

  const pushToTalk = $derived(keyLabel($app.settings.ui.ptt_key));
  const bound = (binding: string | null): string[] => comboLabel(binding, (key) => key).split(" + ");

  const groups = $derived<ReadonlyArray<{ title: string; items: Shortcut[] }>>([
    {
      title: "Partout",
      items: [
        { keys: bound($keybinds.local.palette), action: "Ouvrir la palette : aller à un salon, un serveur ou un message privé" },
        { keys: bound($keybinds.local.search), action: "Rechercher dans les messages du serveur ouvert" },
        { keys: bound($keybinds.local.inbox), action: "Ouvrir ou fermer la boîte de réception (non-lus, mentions, rappels)" },
        { keys: ["?"], action: "Afficher cette aide (hors d'un champ de saisie)" },
        { keys: bound($keybinds.local.help), action: "Afficher cette aide, même depuis un champ de saisie" },
        { keys: ["Ctrl", "Maj", "F12"], action: "Mode sans échec : désactiver tout le CSS personnalisé" },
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
      title: "Mise en forme (avec du texte sélectionné)",
      items: [
        { keys: ["Ctrl", "B"], action: "Gras" },
        { keys: ["Ctrl", "I"], action: "Italique" },
        { keys: ["Ctrl", "U"], action: "Souligné" },
        { keys: ["Ctrl", "Maj", "X"], action: "Barré" },
        { keys: ["Ctrl", "E"], action: "Code en ligne" },
        { keys: ["Ctrl", "Maj", "E"], action: "Bloc de code" },
        { keys: ["Ctrl", "Maj", "."], action: "Citation" },
        { keys: ["Ctrl", "Maj", "S"], action: "Spoiler" },
        { keys: ["Ctrl", "K"], action: "Lien masqué avec texte et adresse" },
        { keys: ["Alt", "F10"], action: "Aller dans la barre de mise en forme ; Échap pour revenir au texte" },
        { keys: ["Ctrl", "Z"], action: `Annuler la dernière mise en forme (${shownKeys("Ctrl+Y")} pour la rétablir)` },
        { keys: ["Ctrl", "Maj", "V"], action: "Coller tel quel : les caractères Markdown collés restent du texte" },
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
            : "Maintenir pour parler, une fois l'appuyer-pour-parler activé dans Paramètres utilisateur, Voix & Vidéo, profil « Personnalisés »",
        },
        { keys: bound($keybinds.local["toggle-mute"]), action: "Couper ou rétablir le micro" },
        { keys: bound($keybinds.local["toggle-deafen"]), action: "Activer ou couper la sourdine" },
      ],
    },
  ]);

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !embedded) {
      event.preventDefault();
      onclose?.();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet list()}
  {#each groups as group (group.title)}
    <section>
      <h3>{group.title}</h3>
      <dl>
        {#each group.items as item (item.action)}
          <div class="row" data-testid="shortcut-row">
            <dt>
              {#each item.keys as key, index (index)}
                {#if index > 0}<span class="plus">+</span>{/if}<kbd>{shownKeys(key)}</kbd>
              {/each}
            </dt>
            <dd>{item.action}</dd>
          </div>
        {/each}
      </dl>
    </section>
  {/each}
{/snippet}

{#if embedded}
  <div class="embedded" data-testid="shortcut-list">
    {@render list()}
  </div>
{:else}
  <div class="ui-overlay top">
    <button
      type="button"
      class="ui-backdrop"
      aria-label="Fermer l'aide des raccourcis"
      onclick={() => onclose?.()}
    ></button>
    <div
      class="ui-dialog panel"
      role="dialog"
      aria-modal="true"
      aria-labelledby="shortcut-help-title"
      data-testid="shortcut-help"
      use:focusTrap
    >
      <header class="ui-dialog-head">
        <span class="ui-dialog-mark" aria-hidden="true"><Icon name="keyboard" size={20} /></span>
        <div class="ui-dialog-titles">
          <h2 class="ui-dialog-title" id="shortcut-help-title">Raccourcis clavier</h2>
        </div>
        <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={() => onclose?.()}>
          <Icon name="close" size={18} />
        </button>
      </header>
      <div class="ui-dialog-body body">
        {@render list()}
      </div>
    </div>
  </div>
{/if}

<style>
  .panel {
    width: min(660px, 100%);
    overflow-y: auto;
  }
  .body {
    flex: none;
    overflow: visible;
  }
  .embedded {
    display: flex;
    flex-direction: column;
    gap: 16px;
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
  .top {
    z-index: calc(var(--z-modal) + 10);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  h3 {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  dl {
    gap: 2px;
  }
  .row {
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    transition: background-color var(--transition);
  }
  .row:hover {
    background-color: var(--bg-hover);
  }
  kbd {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 1.5rem;
    padding: 2px 7px;
    border: 1px solid var(--border-muted);
    border-bottom-width: 2px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-hover);
    color: var(--text-strong);
    font-family: var(--font-sans);
    font-size: 0.75rem;
    font-weight: 700;
  }
</style>
