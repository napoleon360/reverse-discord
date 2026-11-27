<script lang="ts">
  import { ApiError } from "../lib/api";
  import type { HealthReport, Id, SystemCard } from "../lib/api";
  import { bytesLabel } from "../lib/companion";
  import { localeTag } from "../lib/format";
  import { display } from "../lib/displayPrefs";
  import { adoptSystemCard } from "../lib/store";
  import { acknowledgeLogin, fetchChangelog, revokeLoginSession } from "../lib/systemApi";
  import type { Changelog } from "../lib/systemApi";
  import Icon from "./Icon.svelte";

  type Props = { card: SystemCard; messageId: Id };

  let { card, messageId }: Props = $props();

  let busy = $state(false);
  let failure = $state<string | null>(null);
  let changelog = $state<Changelog | null>(null);
  let opened = $state(false);

  const locale = $derived(localeTag($display.locale));

  async function act(revoke: boolean): Promise<void> {
    busy = true;
    failure = null;
    try {
      const outcome = revoke ? await revokeLoginSession(messageId) : await acknowledgeLogin(messageId);
      adoptSystemCard(messageId, outcome.card);
    } catch (error) {
      failure = error instanceof ApiError && error.status === 403
        ? "Cette alerte ne vous appartient pas."
        : "Action impossible pour le moment : réessayez.";
    } finally {
      busy = false;
    }
  }

  async function toggleChangelog(previous: string | null): Promise<void> {
    opened = !opened;
    if (!opened || changelog !== null) {
      return;
    }
    busy = true;
    failure = null;
    try {
      changelog = await fetchChangelog(previous);
    } catch {
      failure = "Notes de version indisponibles.";
      opened = false;
    } finally {
      busy = false;
    }
  }

  function disk(report: HealthReport): string {
    if (report.disk_free_bytes === null) {
      return "inconnu";
    }
    const total = report.disk_total_bytes ?? 0;
    return total > 0
      ? `${bytesLabel(report.disk_free_bytes)} libres sur ${bytesLabel(total)}`
      : `${bytesLabel(report.disk_free_bytes)} libres`;
  }

  function when(seconds: number): string {
    return new Date(seconds * 1000).toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" });
  }
</script>

<div class="card" data-kind={card.kind} data-testid="system-card">
  {#if card.kind === "login_alert"}
    {#if card.state === "pending"}
      <div class="actions">
        <button type="button" class="confirm" disabled={busy} data-testid="login-alert-ack" onclick={() => void act(false)}>
          <Icon name="check" size={14} />C'était moi
        </button>
        <button type="button" class="danger" disabled={busy} data-testid="login-alert-revoke" onclick={() => void act(true)}>
          <Icon name="logout" size={14} />Révoquer cette session
        </button>
      </div>
    {:else if card.state === "acknowledged"}
      <div class="actions">
        <span class="state ok" data-testid="login-alert-state">
          <Icon name="shield-check" size={14} />Connexion confirmée
        </span>
        <button type="button" class="quiet" disabled={busy} data-testid="login-alert-revoke" onclick={() => void act(true)}>
          Révoquer quand même
        </button>
      </div>
    {:else}
      <span class="state revoked" data-testid="login-alert-state">
        <Icon name="lock" size={14} />Session révoquée
      </span>
    {/if}
  {:else if card.kind === "health_report"}
    <dl class="fields" data-testid="health-report-card">
      <div><dt>Disque</dt><dd>{disk(card.report)}</dd></div>
      <div><dt>Base SQLite</dt><dd>{bytesLabel(card.report.database_bytes)}</dd></div>
      <div><dt>Médias</dt><dd>{bytesLabel(card.report.media_bytes)}</dd></div>
      <div><dt>Nouveaux comptes ({card.report.window_days} j)</dt><dd>{card.report.new_accounts}</dd></div>
      <div><dt>Sessions actives</dt><dd>{card.report.active_sessions}</dd></div>
      <div><dt>Erreurs 5xx</dt><dd>{card.report.server_errors}</dd></div>
    </dl>
    <p class="note">
      Établi le {when(card.report.generated_at)}{card.report.since === null ? "" : `, depuis le rapport du ${when(card.report.since)}`}.
    </p>
  {:else}
    <button
      type="button"
      class="confirm"
      disabled={busy}
      aria-expanded={opened}
      data-testid="changelog-open"
      onclick={() => void toggleChangelog(card.kind === "changelog" ? card.previous_version : null)}
    >
      <Icon name="sparkle" size={14} />{opened ? "Masquer les nouveautés" : "Voir ce qui a changé"}
    </button>
    {#if opened && changelog !== null}
      <div class="changelog" data-testid="changelog-details">
        {#each changelog.entries as entry (entry.version)}
          <section>
            <h4>v{entry.version} <span>{entry.date}</span></h4>
            <ul>
              {#each entry.highlights as line, index (index)}
                <li>{line}</li>
              {/each}
            </ul>
          </section>
        {:else}
          <p class="note">Aucune note détaillée pour cette version.</p>
        {/each}
      </div>
    {/if}
  {/if}
  {#if failure}
    <p class="failure" role="alert">{failure}</p>
  {/if}
</div>

<style>
  .card {
    margin-top: 8px;
    padding: 10px 12px;
    border: 1px solid var(--rcord-border-subtle, rgba(255, 255, 255, 0.08));
    border-radius: var(--rcord-radius-md, 8px);
    background-color: var(--rcord-surface-raised, var(--bg-secondary));
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border: 0;
    border-radius: var(--rcord-radius-sm, 6px);
    font-weight: 600;
    cursor: pointer;
  }
  button:disabled {
    opacity: var(--rcord-state-disabled-opacity, 0.45);
    cursor: progress;
  }
  .confirm {
    background-color: var(--rcord-brand, #6366f1);
    color: #fff;
  }
  .danger {
    background-color: var(--rcord-danger, #e11d48);
    color: #fff;
  }
  .quiet {
    background: none;
    color: var(--rcord-text-link, #38bdf8);
  }
  .state {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 10px;
    border-radius: var(--rcord-radius-pill, 999px);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .state.ok {
    background-color: var(--rcord-bg-success-tint, rgba(16, 185, 129, 0.18));
    color: var(--rcord-text-success, #22c55e);
  }
  .state.revoked {
    background-color: var(--rcord-bg-danger-tint, rgba(244, 63, 94, 0.18));
    color: var(--rcord-text-danger, #fb7185);
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
    gap: 8px 16px;
    margin: 0;
  }
  dt {
    color: var(--rcord-text-muted, var(--text-muted));
    font-size: 0.6875rem;
    font-weight: 700;
    text-transform: uppercase;
  }
  dd {
    margin: 2px 0 0;
    font-variant-numeric: tabular-nums;
  }
  .note {
    margin: 8px 0 0;
    color: var(--rcord-text-muted, var(--text-muted));
    font-size: 0.75rem;
  }
  .changelog {
    margin-top: 10px;
  }
  h4 {
    margin: 8px 0 4px;
    font-size: 0.875rem;
  }
  h4 span {
    color: var(--rcord-text-muted, var(--text-muted));
    font-weight: 400;
  }
  ul {
    margin: 0;
    padding-left: 18px;
  }
  .failure {
    margin: 8px 0 0;
    color: var(--rcord-text-danger, #fb7185);
    font-size: 0.8125rem;
  }
  @media (max-width: 767px) {
    button {
      min-height: 44px;
    }
  }
</style>
