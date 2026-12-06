<script lang="ts">
  import { onMount } from "svelte";
  import { reviewActivity, reviewableActivities } from "../../lib/activityApps";
  import type { ReviewableApp, ReviewableApps } from "../../lib/activityApps";
  import { ApiError } from "../../lib/api";
  import type { Id } from "../../lib/api";
  import type { ActivityApproval } from "../../lib/appTypes";
  import { displayName } from "../../lib/format";

  const APPROVALS: Record<ActivityApproval, { label: string; tone: string }> = {
    none: { label: "Non soumise", tone: "" },
    pending: { label: "En attente", tone: "warning" },
    approved: { label: "Approuvée", tone: "success" },
    rejected: { label: "Refusée", tone: "danger" },
  };

  let listing = $state<ReviewableApps | null>(null);
  let loading = $state(true);
  let busy = $state<Id | null>(null);
  let failure = $state<string | null>(null);
  let saved = $state<string | null>(null);

  function explain(error: unknown, fallback: string): string {
    if (error instanceof ApiError && error.status === 429) {
      return "Trop de demandes d'un coup : patientez quelques secondes.";
    }
    return fallback;
  }

  async function load(): Promise<void> {
    loading = true;
    failure = null;
    try {
      listing = await reviewableActivities();
    } catch (error) {
      failure = explain(error, "Liste des applications indisponible.");
    } finally {
      loading = false;
    }
  }

  async function review(entry: ReviewableApp, approved: boolean): Promise<void> {
    if (busy !== null) {
      return;
    }
    busy = entry.application_id;
    failure = null;
    saved = null;
    try {
      listing = await reviewActivity(entry.application_id, approved);
      saved = approved
        ? `${entry.name} est approuvée : son origine est autorisée au prochain chargement des pages.`
        : `${entry.name} n'est plus autorisée : ses sessions en cours ont été fermées.`;
    } catch (error) {
      failure = explain(error, "Décision non enregistrée : l'adresse a peut-être changé entre-temps. Actualisez la liste.");
    } finally {
      busy = null;
    }
  }

  onMount(() => {
    void load();
  });
</script>

<div class="review" data-testid="admin-activity-apps">
  <p class="ui-hint">
    Approuver une application autorise son origine exacte à s'afficher dans une iframe isolée chez tous les membres, uniquement dans
    le client web. Elle n'accède ni au jeton des utilisateurs, ni à leurs messages. Les pages déjà ouvertes appliquent la nouvelle
    liste après un rechargement ; une révocation ferme aussitôt les sessions en cours.
  </p>

  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="admin-activity-error">{failure}</p>
  {/if}
  {#if saved !== null}
    <p class="ui-alert success" role="status" data-testid="admin-activity-saved">{saved}</p>
  {/if}

  {#if loading && listing === null}
    <p class="ui-empty" role="status">Chargement des applications…</p>
  {:else if listing !== null && listing.applications.length === 0}
    <p class="ui-empty" data-testid="admin-activity-empty">Aucune application n'a demandé à être proposée comme activité.</p>
  {:else if listing !== null}
    <ul class="apps">
      {#each listing.applications as entry (entry.application_id)}
        {@const approval = entry.activity.approval ?? "none"}
        <li data-testid="admin-activity-app" data-application={entry.application_id} data-approval={approval}>
          <div class="what">
            <p class="name">
              <strong>{entry.name}</strong>
              <span class={`ui-badge ${APPROVALS[approval].tone}`}>{APPROVALS[approval].label}</span>
              {#if entry.activity.enabled !== true}
                <span class="ui-badge">Désactivée par son auteur</span>
              {/if}
            </p>
            <p class="ui-hint">
              Par {displayName(entry.owner)} · {entry.activity.max_players} joueur{entry.activity.max_players > 1 ? "s" : ""} au plus
            </p>
            <p class="url" data-testid="admin-activity-url">{entry.activity.entry_url ?? "Aucune adresse"}</p>
            {#if entry.activity.description}
              <p class="ui-hint">{entry.activity.description}</p>
            {/if}
          </div>
          <div class="ui-actions">
            {#if approval === "approved"}
              <button
                type="button"
                class="button-danger ui-compact"
                disabled={busy !== null}
                data-testid="admin-activity-revoke"
                onclick={() => void review(entry, false)}
              >
                Révoquer
              </button>
            {:else}
              {#if approval === "pending"}
                <button
                  type="button"
                  class="button-quiet ui-compact"
                  disabled={busy !== null}
                  data-testid="admin-activity-reject"
                  onclick={() => void review(entry, false)}
                >
                  Refuser
                </button>
              {/if}
              <button
                type="button"
                class="button-primary ui-compact"
                disabled={busy !== null || !entry.activity.entry_url}
                data-testid="admin-activity-approve"
                onclick={() => void review(entry, true)}
              >
                Approuver
              </button>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}

  {#if listing !== null}
    <p class="ui-hint" data-testid="admin-activity-origins">
      Origines autorisées dans la politique de sécurité (frame-src) :
      {#if listing.frame_origins.length === 0}
        aucune application tierce.
      {:else}
        {#each listing.frame_origins as origin, index (origin)}{index > 0 ? ", " : ""}<code>{origin}</code>{/each}.
      {/if}
    </p>
  {/if}
  <div class="ui-actions">
    <button type="button" class="button-quiet ui-compact" disabled={loading} data-testid="admin-activity-refresh" onclick={() => void load()}>
      Actualiser
    </button>
  </div>
</div>

<style>
  .review {
    display: grid;
    gap: 10px;
  }
  .apps {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .apps li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 10px 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .what {
    display: flex;
    flex: 1 1 260px;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .what p {
    margin: 0;
  }
  .name {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    color: var(--rcord-text-strong);
  }
  .url {
    overflow-wrap: anywhere;
    color: var(--rcord-text-normal);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
  }
</style>
