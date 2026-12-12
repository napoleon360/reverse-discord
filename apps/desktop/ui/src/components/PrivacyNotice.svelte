<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { InstancePrivacy } from "../lib/api";
  import { formatDate } from "../lib/format";
  import { fetchInstancePrivacy } from "../lib/lateActions";
  import Icon from "./Icon.svelte";

  type Props = {
    serverUrl: string;
    signedIn: boolean;
    onclose: () => void;
    onexport?: () => void;
    ondelete?: () => void;
  };

  type Topic = { title: string; text: string };

  const DEFAULT_TOPICS: readonly Topic[] = [
    {
      title: "Compte",
      text: "votre nom d'utilisateur, l'empreinte de votre mot de passe (jamais le mot de passe lui-même), votre profil (nom affiché, biographie, statut, avatar), vos préférences et, si vous l'activez, le secret de la double authentification.",
    },
    {
      title: "Messages",
      text: "les messages que vous envoyez dans les salons et en privé, avec leurs réactions, leurs épingles et vos repères de lecture, pour les afficher aux personnes qui ont accès à la conversation.",
    },
    {
      title: "Fichiers",
      text: "les fichiers que vous joignez à un message et votre avatar ; les images sont réenregistrées sans leurs métadonnées.",
    },
    {
      title: "Sessions",
      text: "pour chaque connexion, le navigateur annoncé, une adresse réseau approximative (tronquée) et la date de dernière activité ; le jeton de session n'est gardé que sous forme d'empreinte.",
    },
    {
      title: "Journal d'audit",
      text: "les actions de modération et de gestion des serveurs de discussion (auteur, cible, date et motif), consultables par les membres autorisés.",
    },
  ];

  let { serverUrl, signedIn, onclose, onexport, ondelete }: Props = $props();

  let notice = $state<InstancePrivacy | null>(null);
  let failure = $state<string | null>(null);
  let loading = $state(true);
  let epoch = 0;

  const paragraphs = $derived(notice === null ? [] : splitParagraphs(notice.policy));
  const custom = $derived(paragraphs.length > 0);

  onMount(() => {
    void load();
  });

  function splitParagraphs(policy: string): string[] {
    return policy
      .replace(/\r\n?/g, "\n")
      .split(/\n[ \t]*\n/)
      .map((block) => block.replace(/^\n+|\s+$/g, ""))
      .filter((block) => block.trim() !== "");
  }

  function days(value: number | null): string {
    if (value === null) {
      return "illimitée";
    }
    return value === 1 ? "1 jour" : `${value} jours`;
  }

  function hours(value: number): string {
    return value === 1 ? "1 heure" : `${value} heures`;
  }

  async function load(): Promise<void> {
    epoch += 1;
    const current = epoch;
    loading = true;
    failure = null;
    const outcome = await fetchInstancePrivacy(serverUrl);
    if (current !== epoch) {
      return;
    }
    loading = false;
    if (outcome.ok) {
      notice = outcome.value;
    } else {
      notice = null;
      failure = outcome.error;
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay top">
  <button
    type="button"
    class="ui-backdrop"
    tabindex="-1"
    aria-label="Fermer la fenêtre Confidentialité et Données"
    onclick={onclose}
  ></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="privacy-title"
    data-testid="privacy-notice"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="shield-check" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="privacy-title">Confidentialité &amp; Données</h2>
        <p class="ui-dialog-subtitle server" data-testid="privacy-server">Instance : {serverUrl}</p>
      </div>
      <button
        type="button"
        class="icon-button close"
        title="Fermer"
        aria-label="Fermer"
        data-testid="privacy-close"
        onclick={onclose}
      >
        <Icon name="close" size={18} />
      </button>
    </header>

    <div class="ui-dialog-body body">

      {#if loading}
        <p class="ui-hint" role="status" data-testid="privacy-loading">Chargement…</p>
      {:else if notice === null}
        <p class="ui-alert danger" role="alert" data-testid="privacy-error">
          {failure ?? "Page de confidentialité indisponible."}
        </p>
        <div class="ui-actions">
          <button type="button" class="button-quiet" data-testid="privacy-retry" onclick={() => void load()}>Réessayer</button>
        </div>
      {:else}
        <section class="ui-section" aria-labelledby="privacy-policy-title">
          <h3 class="ui-section-title" id="privacy-policy-title">Ce que cette instance enregistre</h3>
          <div class="policy" data-testid="privacy-policy" data-source={custom ? "admin" : "default"}>
            {#if custom}
              <p class="ui-hint">Texte rédigé par l'administrateur de cette instance.</p>
              {#each paragraphs as paragraph, index (index)}
                <p class="paragraph" data-testid="privacy-paragraph">{paragraph}</p>
              {/each}
            {:else}
              <p class="ui-hint">
                L'administrateur de cette instance n'a pas rédigé de texte : voici ce que le logiciel
                enregistre.
              </p>
              <ul class="topics">
                {#each DEFAULT_TOPICS as topic (topic.title)}
                  <li><strong>{topic.title}</strong> : {topic.text}</li>
                {/each}
              </ul>
              <p class="text">
                Aucune donnée n'est envoyée à un tiers par défaut : tout reste sur la machine qui
                héberge cette instance, sous la responsabilité de son administrateur.
              </p>
            {/if}
          </div>
        </section>

        <section class="ui-section" aria-labelledby="privacy-retention-title">
          <h3 class="ui-section-title" id="privacy-retention-title">Durées de conservation</h3>
          <dl class="retention" data-testid="privacy-retention">
            <div>
              <dt>Messages</dt>
              <dd data-testid="privacy-retention-messages">{days(notice.message_retention_days)}</dd>
            </div>
            <div>
              <dt>Fichiers joints</dt>
              <dd data-testid="privacy-retention-attachments">{days(notice.attachment_retention_days)}</dd>
            </div>
            <div>
              <dt>Journal d'audit</dt>
              <dd data-testid="privacy-retention-audit">{days(notice.audit_log_retention_days)}</dd>
            </div>
            <div>
              <dt>Fichiers envoyés mais jamais rattachés à un message</dt>
              <dd data-testid="privacy-retention-pending">{hours(notice.pending_upload_retention_hours)}</dd>
            </div>
          </dl>
          <p class="ui-hint">
            Passé ces durées, les éléments concernés sont supprimés définitivement de l'instance.
          </p>
        </section>

        <p class="ui-hint" data-testid="privacy-updated">
          {notice.updated_at === null
            ? "Dernière mise à jour : jamais."
            : `Dernière mise à jour : ${formatDate(notice.updated_at)}.`}
        </p>
      {/if}

      <section class="ui-section" aria-labelledby="privacy-rights-title">
        <h3 class="ui-section-title" id="privacy-rights-title">Vos données</h3>
        {#if signedIn}
          <p class="text">
            L'export de vos données et la suppression de votre compte se font dans les paramètres
            utilisateur.
          </p>
          <div class="ui-actions">
            <button type="button" class="button-primary" data-testid="privacy-export" onclick={() => onexport?.()}>
              Aller à l'export de mes données
            </button>
            <button type="button" class="button-quiet" data-testid="privacy-delete" onclick={() => ondelete?.()}>
              Aller à la suppression de mon compte
            </button>
          </div>
          <p class="ui-hint">
            Export : section « Sécurité &amp; Confidentialité ». Suppression : section « Compte ».
          </p>
        {:else}
          <p class="text" data-testid="privacy-signed-out">
            Une fois connecté, vous pouvez exporter vos données (paramètres utilisateur, section
            « Sécurité &amp; Confidentialité ») et supprimer votre compte (section « Compte »).
          </p>
        {/if}
      </section>
    </div>
  </div>
</div>

<style>
  .top {
    z-index: calc(var(--z-modal) + 20);
  }
  .panel {
    width: min(620px, 100%);
    max-height: min(780px, 100%);
    overflow-y: auto;
  }
  .body {
    flex: none;
    overflow: visible;
  }
  .server {
    font-family: var(--font-mono);
  }
  .policy {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .paragraph,
  .text {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
    line-height: 1.55;
    overflow-wrap: anywhere;
  }
  .paragraph {
    white-space: pre-wrap;
  }
  .topics {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0 0 0 18px;
    color: var(--text-normal);
    font-size: 0.8125rem;
    line-height: 1.5;
  }
  .topics strong {
    color: var(--text-strong);
  }
  .retention {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 8px;
    margin: 0;
  }
  .retention div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  dt {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  dd {
    margin: 0;
    color: var(--text-strong);
    font-size: 0.9375rem;
    font-weight: 700;
  }
  @media (max-width: 767px) {
    .panel {
      max-height: 100%;
    }
    .close {
      width: 44px;
      height: 44px;
    }
  }
</style>
