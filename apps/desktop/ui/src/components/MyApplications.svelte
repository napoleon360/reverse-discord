<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { ownApplications, withdrawApplication } from "../lib/admission";
  import { STATUS_LABELS, answerText } from "../lib/admissionModel";
  import type { OwnApplication } from "../lib/admissionModel";
  import { formatDate } from "../lib/format";
  import { onDispatch } from "../lib/panels";
  import Icon from "./Icon.svelte";

  type Props = { onclose: () => void };

  let { onclose }: Props = $props();

  let listed = $state<OwnApplication[] | null>(null);
  let failure = $state<string | null>(null);
  let busy = $state<string | null>(null);

  async function load(): Promise<void> {
    const loaded = await ownApplications();
    if (loaded.ok) {
      listed = loaded.value;
      failure = null;
    } else {
      failure = loaded.error;
    }
  }

  onMount(() => {
    void load();
    return onDispatch((event) => {
      if (event === "MEMBER_APPLICATION_UPDATE") {
        void load();
      }
    });
  });

  async function withdraw(application: OwnApplication): Promise<void> {
    if (busy !== null) {
      return;
    }
    busy = application.id;
    const outcome = await withdrawApplication(application.id);
    busy = null;
    await load();
    if (!outcome.ok) {
      failure = outcome.error;
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" tabindex="-1" aria-label="Fermer vos candidatures" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="my-applications-title"
    data-testid="my-applications"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="user-plus" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="my-applications-title">Mes candidatures</h2>
        <p class="ui-dialog-subtitle">Les serveurs que vous avez demandé à rejoindre</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body">
      {#if failure}
        <p class="ui-alert danger" role="alert">{failure}</p>
        <div class="ui-actions">
          <button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button>
        </div>
      {/if}
      {#if listed === null && failure === null}
        <p class="ui-hint" role="status">Chargement…</p>
      {:else if listed !== null && listed.length === 0}
        <p class="ui-empty">
          Aucune candidature. Un serveur qui examine les candidatures vous propose de postuler quand vous suivez son invitation.
        </p>
      {:else if listed !== null}
        <ul>
          {#each listed as application (application.id)}
            <li data-testid="my-application" data-status={application.status}>
              <div class="line">
                <strong>{application.guild_name}</strong>
                <span
                  class="ui-badge"
                  class:success={application.status === "approved"}
                  class:danger={application.status === "rejected"}
                  class:warning={application.status === "pending"}
                >
                  {STATUS_LABELS[application.status]}
                </span>
              </div>
              <p class="ui-hint">
                Envoyée le {formatDate(application.created_at)}{application.status === "pending"
                  ? `, expire le ${formatDate(application.expires_at)}`
                  : ""}{application.reapply_at === undefined
                  ? ""
                  : `. Nouvelle candidature possible à partir du ${formatDate(application.reapply_at)}`}
              </p>
              {#if application.note}
                <p class="note"><strong>Motif :</strong> {application.note}</p>
              {/if}
              {#if (application.answers ?? []).length > 0}
                <details>
                  <summary>Mes réponses</summary>
                  <dl>
                    {#each application.answers ?? [] as answer, index (index)}
                      <dt>{answer.question}</dt>
                      <dd>{answerText(answer)}</dd>
                    {/each}
                  </dl>
                </details>
              {/if}
              {#if application.status === "pending"}
                <button
                  type="button"
                  class="button-quiet ui-compact"
                  disabled={busy !== null}
                  data-testid="my-application-withdraw"
                  aria-label={`Retirer ma candidature pour ${application.guild_name}`}
                  onclick={() => void withdraw(application)}
                >
                  Retirer
                </button>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </div>
</div>

<style>
  .panel {
    width: min(520px, 100%);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    min-width: 0;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-width: 0;
  }
  .line strong {
    min-width: 0;
    overflow: hidden;
    color: var(--text-strong);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .note,
  dd {
    margin: 0;
    color: var(--text-normal);
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  dl {
    margin: 6px 0 0;
  }
  dt {
    margin-top: 6px;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  summary {
    color: var(--text-normal);
    cursor: pointer;
  }
  @media (max-width: 767px) {
    summary {
      min-height: 44px;
      line-height: 44px;
    }
  }
</style>
